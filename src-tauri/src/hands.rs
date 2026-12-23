use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, TRUE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    MoveWindow, SetForegroundWindow, ShowWindow, SwitchToThisWindow, SystemParametersInfoW,
    SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SPI_GETWORKAREA, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[link(name = "user32")]
extern "system" {
    fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
}

fn read_hwnd_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
}

unsafe extern "system" fn enum_win_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) == 0 {
        return TRUE;
    }
    let title = read_hwnd_title(hwnd);
    if title.is_empty() || title == "Program Manager" {
        return TRUE;
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    let list = &mut *(lparam as *mut Vec<WindowInfo>);
    list.push(WindowInfo {
        hwnd: hwnd as isize,
        pid,
        title,
    });
    TRUE
}

/// Lists visible top-level Windows with their PID and title.
pub fn list_windows() -> Vec<WindowInfo> {
    let mut list: Vec<WindowInfo> = Vec::new();
    unsafe {
        EnumWindows(Some(enum_win_cb), &mut list as *mut Vec<WindowInfo> as LPARAM);
    }
    list
}

/// Returns `(pid, title)` of the current foreground window.
pub fn foreground_pid_and_title() -> (u32, String) {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return (0, String::new());
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (pid, read_hwnd_title(hwnd))
    }
}

/// Finds the first visible window whose title contains `title_contains` (case-insensitive).
fn normalize_title_tokens(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn find_window_by_title(title_contains: &str) -> Option<WindowInfo> {
    let needle = title_contains.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    let wins = list_windows();
    if let Some(exact) = wins.iter().find(|w| w.title.to_ascii_lowercase().contains(&needle)) {
        return Some(exact.clone());
    }
    let norm_needle = normalize_title_tokens(&needle);
    if norm_needle.is_empty() {
        return None;
    }
    if let Some(norm_hit) = wins
        .iter()
        .find(|w| normalize_title_tokens(&w.title).contains(&norm_needle))
    {
        return Some(norm_hit.clone());
    }
    let q_toks: Vec<&str> = norm_needle.split_whitespace().collect();
    if q_toks.len() >= 2 {
        if let Some(tok_hit) = wins.iter().find(|w| {
            let wt = normalize_title_tokens(&w.title);
            let wt_toks: Vec<&str> = wt.split_whitespace().collect();
            q_toks.iter().all(|qt| wt_toks.iter().any(|t| t == qt || (qt.len() >= 4 && t.starts_with(qt))))
        }) {
            return Some(tok_hit.clone());
        }
    }
    None
}

fn bring_hwnd_to_foreground(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        if GetForegroundWindow() == hwnd {
            return true;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }
    std::thread::sleep(Duration::from_millis(50));
    if unsafe { GetForegroundWindow() == hwnd } {
        return true;
    }
    // Attach input thread to current foreground window + Alt tap so Windows releases foreground lock reliably
    let cur_tid = unsafe { GetCurrentThreadId() };
    let fg_now = unsafe { GetForegroundWindow() };
    let fg_tid = if !fg_now.is_null() {
        unsafe { GetWindowThreadProcessId(fg_now, std::ptr::null_mut()) }
    } else {
        0
    };
    let attached = fg_tid != 0 && fg_tid != cur_tid && unsafe { AttachThreadInput(cur_tid, fg_tid, 1) } != 0;
    let _ = send_inputs(&[
        key_input(0x12, 0, 0),
        key_input(0x12, 0, KEYEVENTF_KEYUP),
    ]);
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SwitchToThisWindow(hwnd, 1);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }
    if attached {
        unsafe {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(50));
        if unsafe { GetForegroundWindow() == hwnd } {
            return true;
        }
    }
    false
}

/// Restores and brings a window matching `title_contains` to the foreground.
pub fn focus_window(title_contains: &str) -> Result<(u32, String), String> {
    let win = find_window_by_title(title_contains)
        .ok_or_else(|| format!("No visible window matching '{}' was found.", title_contains))?;
    if !bring_hwnd_to_foreground(win.hwnd as HWND) {
        return Err(format!("Window '{}' could not be brought to foreground.", win.title));
    }
    Ok((win.pid, win.title))
}

/// Pauses execution between UI steps (`100..=5000` ms).
pub fn wait_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms.clamp(100, 5000)));
}

/// Failsafe corner check: returns true if the cursor is parked in top-left `(0..=2, 0..=2)`.
pub fn is_failsafe_corner() -> bool {
    let mut pt = POINT { x: 100, y: 100 };
    let ok = unsafe { GetCursorPos(&mut pt) };
    ok != 0 && pt.x <= 2 && pt.y <= 2
}

/// Global panic key check: returns true if `Esc` (`VK_ESCAPE`) is currently held down anywhere on Windows.
pub fn is_escape_pressed() -> bool {
    unsafe { (GetAsyncKeyState(0x1B) as u16 & 0x8000) != 0 }
}

/// Returns true if either the top-left failsafe corner or global `Esc` panic stop is triggered.
pub fn is_panic_triggered() -> bool {
    is_failsafe_corner() || is_escape_pressed()
}

// Physical User-Mouse Takeover Guard:
// Tracks where MIKO last intentionally moved the cursor during the active turn.
// If the user physically moves their mouse away before the next input step (or mid-drag),
// MIKO immediately yields control instead of fighting the user's hand.
static AI_CURSOR_ARMED: AtomicBool = AtomicBool::new(false);
static AI_CURSOR_X: AtomicI32 = AtomicI32::new(0);
static AI_CURSOR_Y: AtomicI32 = AtomicI32::new(0);
static AI_CURSOR_TS_MS: AtomicU64 = AtomicU64::new(0);

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Pure geometry helper: returns true if `actual` moved farther than `threshold_px` from `expected`.
pub fn cursor_deviated(expected: (i32, i32), actual: (i32, i32), threshold_px: i32) -> bool {
    let dx = (actual.0 - expected.0) as i64;
    let dy = (actual.1 - expected.1) as i64;
    let t = threshold_px.max(1) as i64;
    (dx * dx + dy * dy) > (t * t)
}

/// Clears AI cursor tracking at the start of a new user prompt turn.
pub fn reset_ai_control_session() {
    AI_CURSOR_ARMED.store(false, Ordering::SeqCst);
}

/// Records the physical screen position where MIKO just placed the cursor.
pub fn record_ai_cursor(x: i32, y: i32) {
    AI_CURSOR_X.store(x, Ordering::SeqCst);
    AI_CURSOR_Y.store(y, Ordering::SeqCst);
    AI_CURSOR_TS_MS.store(now_epoch_ms(), Ordering::SeqCst);
    AI_CURSOR_ARMED.store(true, Ordering::SeqCst);
}

/// Checks whether the user physically moved the mouse more than `threshold_px` away from MIKO's last cursor placement.
pub fn check_human_takeover(threshold_px: i32) -> Option<String> {
    if !AI_CURSOR_ARMED.load(Ordering::SeqCst) {
        return None;
    }
    let last_ms = AI_CURSOR_TS_MS.load(Ordering::SeqCst);
    if now_epoch_ms().saturating_sub(last_ms) > 2_500 {
        AI_CURSOR_ARMED.store(false, Ordering::SeqCst);
        return None;
    }
    let ex = AI_CURSOR_X.load(Ordering::SeqCst);
    let ey = AI_CURSOR_Y.load(Ordering::SeqCst);
    let mut pt = POINT { x: ex, y: ey };
    if unsafe { GetCursorPos(&mut pt) } == 0 {
        return None;
    }
    if cursor_deviated((ex, ey), (pt.x, pt.y), threshold_px) {
        AI_CURSOR_ARMED.store(false, Ordering::SeqCst);
        return Some(format!(
            "Paused — physical mouse movement detected ({}, {} vs expected {}, {}); yielded control to user.",
            pt.x, pt.y, ex, ey
        ));
    }
    None
}

/// Pure window snap/tiling rectangle calculator given monitor work area `(wx, wy, ww, wh)` and current size `(cw, ch)`.
pub fn compute_window_snap_rect(
    action: &str,
    work: (i32, i32, i32, i32),
    cur_size: (i32, i32),
) -> Option<(i32, i32, i32, i32)> {
    let (wx, wy, ww, wh) = work;
    let ww = ww.max(320);
    let wh = wh.max(240);
    let half_w = ww / 2;
    let half_h = wh / 2;
    match action.trim().to_ascii_lowercase().as_str() {
        "snap_left" | "left" | "tile_left" => Some((wx, wy, half_w, wh)),
        "snap_right" | "right" | "tile_right" => Some((wx + half_w, wy, ww - half_w, wh)),
        "snap_top_left" | "top_left" => Some((wx, wy, half_w, half_h)),
        "snap_top_right" | "top_right" => Some((wx + half_w, wy, ww - half_w, half_h)),
        "snap_bottom_left" | "bottom_left" => Some((wx, wy + half_h, half_w, wh - half_h)),
        "snap_bottom_right" | "bottom_right" => {
            Some((wx + half_w, wy + half_h, ww - half_w, wh - half_h))
        }
        "center" => {
            let tw = cur_size.0.clamp(480, ww.max(480));
            let th = cur_size.1.clamp(360, wh.max(360));
            Some((wx + (ww - tw) / 2, wy + (wh - th) / 2, tw, th))
        }
        _ => None,
    }
}

fn primary_work_area() -> (i32, i32, i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rc as *mut RECT as *mut _,
            0,
        )
    };
    if ok != 0 && rc.right > rc.left && rc.bottom > rc.top {
        (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)
    } else {
        let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(640);
        let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(480);
        (0, 0, w, (h - 48).max(400))
    }
}

/// Lists all connected Windows displays with physical origin, resolution, DPI scale, primary work area, and virtual desktop bounds.
pub fn list_displays() -> String {
    let mut lines = Vec::new();
    match xcap::Monitor::all() {
        Ok(monitors) if !monitors.is_empty() => {
            for (i, m) in monitors.iter().enumerate() {
                let primary = if m.is_primary() { " (Primary)" } else { "" };
                lines.push(format!(
                    "[Display {}] {}{} | origin=({}, {}) | size={}x{} | scale={:.2}x",
                    i,
                    m.name(),
                    primary,
                    m.x(),
                    m.y(),
                    m.width(),
                    m.height(),
                    m.scale_factor()
                ));
            }
        }
        _ => {
            let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
            let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
            lines.push(format!("[Display 0] Primary | origin=(0, 0) | size={}x{}", w, h));
        }
    }
    let (wx, wy, ww, wh) = primary_work_area();
    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    lines.push(format!(
        "Primary work area: origin=({}, {}) size={}x{} | Virtual desktop: origin=({}, {}) size={}x{}",
        wx, wy, ww, wh, vx, vy, vw, vh
    ));
    lines.join("\n")
}

/// Maximizes, minimizes, restores, snaps/tiles, centers, or moves/resizes a window natively via Win32.
pub fn manage_window(
    title_contains: Option<&str>,
    action: &str,
    x: Option<i32>,
    y: Option<i32>,
    width: Option<i32>,
    height: Option<i32>,
    monitor_idx: Option<usize>,
) -> Result<String, String> {
    let (hwnd, title) = if let Some(tc) = title_contains.filter(|s| !s.trim().is_empty()) {
        let win = find_window_by_title(tc).ok_or_else(|| {
            let open: Vec<String> = list_windows()
                .into_iter()
                .take(8)
                .map(|w| format!("\"{}\"", w.title))
                .collect();
            format!(
                "No visible window matching '{}' was found. Open windows: [{}]",
                tc,
                open.join(", ")
            )
        })?;
        (win.hwnd as HWND, win.title)
    } else {
        let h = non_miko_foreground_hwnd();
        if h == 0 {
            return Err("No active non-MIKO window found to arrange.".to_string());
        }
        (h as HWND, read_hwnd_title(h as HWND))
    };

    let act = action.trim().to_ascii_lowercase();
    match act.as_str() {
        "maximize" | "max" => {
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
            }
            let _ = bring_hwnd_to_foreground(hwnd);
            unsafe {
                ShowWindow(hwnd, SW_MAXIMIZE);
            }
            return Ok(format!("Maximized '{}'.", title));
        }
        "minimize" | "min" => {
            unsafe {
                ShowWindow(hwnd, SW_MINIMIZE);
            }
            return Ok(format!("Minimized '{}'.", title));
        }
        "restore" | "unmaximize" => {
            let _ = bring_hwnd_to_foreground(hwnd);
            unsafe {
                ShowWindow(hwnd, SW_RESTORE);
            }
            return Ok(format!("Restored '{}'.", title));
        }
        _ => {}
    }

    let work = if let Some(idx) = monitor_idx {
        if let Ok(mons) = xcap::Monitor::all() {
            if let Some(m) = mons.get(idx) {
                if m.is_primary() {
                    primary_work_area()
                } else {
                    (m.x(), m.y(), m.width() as i32, (m.height() as i32 - 48).max(320))
                }
            } else {
                return Err(format!("Display index {} not found (available: 0..{}).", idx, mons.len()));
            }
        } else {
            primary_work_area()
        }
    } else {
        primary_work_area()
    };

    let mut cur_rc = RECT {
        left: 0,
        top: 0,
        right: 960,
        bottom: 640,
    };
    let cur_size = if unsafe { GetWindowRect(hwnd, &mut cur_rc) } != 0 {
        ((cur_rc.right - cur_rc.left).max(320), (cur_rc.bottom - cur_rc.top).max(240))
    } else {
        (960, 640)
    };

    let (rx, ry, rw, rh) = if act == "move_resize" || act == "move" || act == "resize" {
        let nx = x.unwrap_or(cur_rc.left);
        let ny = y.unwrap_or(cur_rc.top);
        let nw = width.unwrap_or(cur_size.0).clamp(240, 7680);
        let nh = height.unwrap_or(cur_size.1).clamp(180, 4320);
        (nx, ny, nw, nh)
    } else if let Some(rect) = compute_window_snap_rect(&act, work, cur_size) {
        rect
    } else {
        return Err(format!(
            "Unsupported manage_window action '{}'. Use maximize, minimize, restore, snap_left, snap_right, snap_top_left, snap_top_right, snap_bottom_left, snap_bottom_right, center, or move_resize.",
            action
        ));
    };

    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        MoveWindow(hwnd, rx, ry, rw, rh, 1);
    }
    let _ = bring_hwnd_to_foreground(hwnd);
    Ok(format!(
        "Arranged '{}' ({}) to ({}, {}) {}x{}.",
        title, act, rx, ry, rw, rh
    ))
}

/// Converts pixel coordinates `(x, y)` on a `screen_w x screen_h` display into normalized `0..=65535` absolute coordinates.
pub fn normalize_coords(x: i32, y: i32, screen_w: i32, screen_h: i32) -> (i32, i32) {
    let w = screen_w.max(1) as f64;
    let h = screen_h.max(1) as f64;
    let nx = ((x.clamp(0, screen_w.max(1) - 1) as f64) * 65535.0 / (w - 1.0).max(1.0)).round() as i32;
    let ny = ((y.clamp(0, screen_h.max(1) - 1) as f64) * 65535.0 / (h - 1.0).max(1.0)).round() as i32;
    (nx.clamp(0, 65535), ny.clamp(0, 65535))
}

fn send_inputs(inputs: &[INPUT]) -> Result<(), String> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent == 0 {
        Err("Win32 SendInput was rejected (target may be elevated/UAC protected).".to_string())
    } else {
        Ok(())
    }
}

fn mouse_input(dx: i32, dy: i32, data: u32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Sends system media or volume keys via Win32 `SendInput`.
pub fn media_control(action: &str) -> Result<String, String> {
    let vk: u16 = match action.trim().to_ascii_lowercase().as_str() {
        "play_pause" | "play" | "pause" => 0xB3,
        "next" | "next_track" | "skip" => 0xB0,
        "prev" | "previous" | "prev_track" => 0xB1,
        "stop" => 0xB2,
        "volume_up" | "vol_up" => 0xAF,
        "volume_down" | "vol_down" => 0xAE,
        "mute" | "unmute" => 0xAD,
        other => return Err(format!("Unsupported media action '{}'.", other)),
    };
    send_inputs(&[key_input(vk, 0, 0), key_input(vk, 0, KEYEVENTF_KEYUP)])?;
    Ok(format!("Executed media action '{}'.", action))
}

fn foreground_hwnd_val() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

fn non_miko_foreground_hwnd() -> isize {
    let self_pid = std::process::id();
    let (fg_pid, fg_title) = foreground_pid_and_title();
    let fg = foreground_hwnd_val();
    if fg != 0 && fg_pid != self_pid && !fg_title.is_empty() {
        return fg;
    }
    list_windows()
        .into_iter()
        .find(|w| w.pid != self_pid && !w.title.trim().is_empty())
        .map(|w| w.hwnd)
        .unwrap_or(fg)
}

#[derive(Debug, Clone)]
pub struct OcrLine {
    pub text: String,
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
    pub cx: i32,
    pub cy: i32,
}

fn normalize_ocr_parts(raw: &str) -> (String, String) {
    let mut spaced = String::with_capacity(raw.len());
    let mut flat = String::with_capacity(raw.len());
    let mut last_space = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                spaced.push(lc);
                flat.push(lc);
            }
            last_space = false;
        } else if !last_space {
            spaced.push(' ');
            last_space = true;
        }
    }
    (spaced.trim().to_string(), flat)
}

fn has_ordered_whole_words(line_tokens: &[&str], query_tokens: &[&str]) -> bool {
    if query_tokens.is_empty() || query_tokens.len() > line_tokens.len() {
        return false;
    }
    line_tokens
        .windows(query_tokens.len())
        .any(|win| win == query_tokens)
}

/// Scores how well an OCR line matches a user's target text (`0..=100`, where `>= 75` is a reliable click target).
/// Strictly enforces whole-word boundaries, length tightness, and minimum prefix length so short fragments
/// (like `"D"`, `"C?"`, `"B"`, `"me"`, `"com"`) or substrings inside other words (`"sent"` in `"consent"`,
/// `"reply"` in `"noreply"`) never false-match.
pub fn score_ocr_match(line_text: &str, query: &str) -> u32 {
    let (norm_line, flat_line) = normalize_ocr_parts(line_text);
    let (norm_query, flat_query) = normalize_ocr_parts(query);
    if norm_line.is_empty() || norm_query.is_empty() {
        return 0;
    }
    // 1. Exact match
    if norm_line == norm_query || (!flat_query.is_empty() && flat_line == flat_query) {
        return 100;
    }

    let line_tokens: Vec<&str> = norm_line.split_whitespace().collect();
    let all_query_tokens: Vec<&str> = norm_query.split_whitespace().collect();

    // 2. Contiguous whole-word phrase match (never matches inside another word like "sent" in "consent")
    if !all_query_tokens.is_empty() && has_ordered_whole_words(&line_tokens, &all_query_tokens) {
        let tightness = norm_query.len() as f64 / norm_line.len().max(1) as f64;
        // Reject tiny 1-word labels buried inside long email rows/paragraphs
        if all_query_tokens.len() == 1
            && ((norm_query.len() <= 3 && norm_line.len() > 36)
                || (tightness < 0.12 && norm_line.len() > 45))
        {
            return 0;
        }
        if tightness >= 0.45 {
            return 94;
        }
        if tightness >= 0.20 {
            return 86;
        }
        if all_query_tokens.len() >= 3 {
            return 84;
        }
        return 74;
    }

    // 3. Spaceless compound-word match (e.g. "AI history time wheel" vs "AI History Timewheel Three.js Prototype")
    if flat_query.len() >= 6
        && flat_line.contains(&flat_query)
        && flat_line.len() <= flat_query.len() * 3
    {
        return 88;
    }

    // 4. Truncated sidebar/tab label prefix (requires >= 8 chars so 1-7 char garbage like "D"/"C?"/"me" never matches)
    if norm_line.len() >= 8
        && (norm_query.starts_with(&norm_line)
            || (flat_line.len() >= 8 && flat_query.starts_with(&flat_line)))
    {
        return 82;
    }

    // 5. Single-word OCR typo tolerance (e.g. "Gmai" <-> "Gmail", "Compos" <-> "Compose")
    // Require matching initial character (or >=7-char words) so dropped-prefix fragments like "mages" never match "Images"
    if all_query_tokens.len() == 1 && norm_query.len() >= 4 {
        let q_first = norm_query.as_bytes().first().copied();
        let typo_hit = line_tokens.iter().any(|&lt| {
            lt.len() >= 4
                && (lt.as_bytes().first().copied() == q_first || (norm_query.len() >= 7 && lt.len() >= 7))
                && crate::voice::levenshtein_distance(lt, &norm_query) <= 1
        });
        if typo_hit {
            return if norm_line.len() <= norm_query.len() + 14 {
                82
            } else {
                70
            };
        }
        return 0;
    }

    // 6. Multi-word token-overlap fuzzy match (requires >= 2 query tokens and >= 70% token match)
    let query_tokens: Vec<&str> = all_query_tokens
        .into_iter()
        .filter(|t| t.len() >= 2)
        .collect();
    if query_tokens.len() < 2 {
        return 0;
    }
    let mut matched = 0usize;
    for qt in &query_tokens {
        let hit = line_tokens.iter().any(|&lt| {
            lt == *qt
                || (lt.len() >= 4
                    && qt.len() >= 4
                    && lt.len() * 2 >= qt.len()
                    && (lt.starts_with(qt) || qt.starts_with(lt)))
                || (lt.len() >= 5
                    && qt.len() >= 5
                    && crate::voice::levenshtein_distance(lt, qt) <= 1)
        });
        if hit {
            matched += 1;
        }
    }
    let ratio = matched as f64 / query_tokens.len() as f64;
    if ratio >= 0.70 {
        (58.0 + ratio * 26.0).round() as u32
    } else {
        0
    }
}

/// Scores how well a Windows UIA control name matches a query (`0..=100`, `>= 75` is a reliable match).
/// Evaluates only the primary first line of multi-line accessible names so Chrome extension tooltips
/// like `"Ultimate Web Scraper\nHas access to this site"` never false-match short queries like `"To"`.
#[cfg(test)]
pub fn score_uia_control_match(control_name: &str, query: &str) -> u32 {
    let primary_raw = control_name.lines().next().unwrap_or("").trim();
    let norm_primary = primary_raw
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let norm_query = query
        .trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if norm_primary.is_empty() || norm_query.is_empty() {
        return 0;
    }
    if norm_primary == norm_query {
        return 100;
    }

    let tightness = norm_query.len() as f64 / norm_primary.len().max(1) as f64;

    // Prefix at a word boundary (e.g. "to recipients", "to:", "subject box")
    if norm_primary.starts_with(&norm_query) {
        let next_ch = norm_primary[norm_query.len()..].chars().next();
        let boundary_ok = match next_ch {
            None => true,
            Some(c) => !c.is_ascii_alphanumeric(),
        };
        if boundary_ok {
            if tightness >= 0.25 {
                return 92;
            }
            if norm_primary.len() <= 48 {
                return 86;
            }
            return 0;
        }
    }

    let primary_tokens: Vec<&str> = norm_primary
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let query_tokens: Vec<&str> = norm_query
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    if !query_tokens.is_empty() && has_ordered_whole_words(&primary_tokens, &query_tokens) {
        // Reject tiny 1-word queries ("to", "in", "ok") buried inside long sentences or inbox rows
        if query_tokens.len() == 1 && norm_query.len() <= 3 && norm_primary.len() > 24 {
            return 0;
        }
        if tightness < 0.15 && norm_primary.len() > 40 {
            return 0;
        }
        if tightness >= 0.45 {
            return 88;
        }
        if tightness >= 0.25 {
            return 80;
        }
        return 72;
    }

    // Substring fallback strictly for 4+ char queries with reasonable tightness
    if norm_query.len() >= 4 && norm_primary.contains(&norm_query) && tightness >= 0.30 {
        return 68;
    }
    0
}

/// Expands common email/form field names into ordered candidate UIA/OCR labels (exact query first).
/// Strips generic UI filler words (`box`, `field`, `bar`, `input`, etc.) so queries like
/// `"Search box"` or `"Google search field"` normalize cleanly to `"Search"`.
fn strip_field_filler_words(s: &str) -> String {
    const FILLERS: &[&str] = &[
        "box", "field", "bar", "input", "textbox", "area", "entry", "control", "text",
    ];
    let kept: Vec<&str> = s
        .split_whitespace()
        .filter(|w| {
            let lw = w.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase();
            !lw.is_empty() && !FILLERS.contains(&lw.as_str())
        })
        .collect();
    kept.join(" ")
}

/// Expands common input-field aliases (e.g. `"To"` -> `["To", "To recipients", "Recipients"]`,
/// `"Search box"` -> `["Search box", "Search", "Search Google", "Query", "Find"]`).
pub fn expand_field_aliases(field: &str) -> Vec<String> {
    let trimmed = field.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let low = trimmed.to_ascii_lowercase();
    let stripped = strip_field_filler_words(trimmed);
    let stripped_low = stripped.to_ascii_lowercase();

    let extras: &[&str] = match low.as_str() {
        "to" | "to field" | "to recipients" | "recipient" | "recipients" => {
            &["To recipients", "To", "Recipients", "Recipient"]
        }
        "cc" | "cc field" | "cc recipients" => &["Cc recipients", "Cc"],
        "bcc" | "bcc field" | "bcc recipients" => &["Bcc recipients", "Bcc"],
        "subject" | "subject line" | "subject field" => &["Subject", "Subject box"],
        "message body" | "body" | "email body" | "message" => &["Message Body", "Body", "Compose"],
        "search" | "search box" | "search field" | "search bar" | "search input"
        | "google search" | "google search box" | "google search bar" | "query" => {
            &["Search", "Search Google", "Query", "Find", "Search box"]
        }
        "filter" | "filter box" | "filter field" => &["Filter", "Search"],
        "find" | "find box" | "find field" => &["Find", "Search"],
        "comment" | "comment box" | "reply" | "reply box" => &["Comment", "Reply", "Message"],
        "prompt" | "chat" | "chat box" | "chat input" => &["Prompt", "Ask", "Message", "Chat"],
        _ => {
            if stripped_low == "search" || stripped_low.ends_with(" search") {
                &["Search", "Search Google", "Query", "Find"]
            } else {
                &[]
            }
        }
    };
    let mut out = vec![trimmed.to_string()];
    if !stripped.is_empty() && !out.iter().any(|e| e.eq_ignore_ascii_case(&stripped)) {
        out.push(stripped);
    }
    for &ex in extras {
        if !out.iter().any(|existing| existing.eq_ignore_ascii_case(ex)) {
            out.push(ex.to_string());
        }
    }
    out
}

const VERIFIED_TARGET_TTL_SECS: u64 = 300;
static VERIFIED_TARGET_CACHE: std::sync::OnceLock<
    Mutex<std::collections::HashMap<(String, String), (String, std::time::Instant)>>,
> = std::sync::OnceLock::new();

fn verified_target_cache(
) -> &'static Mutex<std::collections::HashMap<(String, String), (String, std::time::Instant)>> {
    VERIFIED_TARGET_CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn cache_window_key(window_title: &str) -> String {
    let norm = normalize_title_tokens(window_title);
    if let Some((_, app_tail)) = window_title.rsplit_once(" - ") {
        let tail_norm = normalize_title_tokens(app_tail);
        if !tail_norm.is_empty() {
            return tail_norm;
        }
    }
    if norm.is_empty() {
        "foreground".to_string()
    } else {
        norm
    }
}

fn cache_query_key(query: &str) -> String {
    let stripped = strip_field_filler_words(query);
    let base = if stripped.is_empty() { query } else { &stripped };
    normalize_title_tokens(base)
}

pub fn cache_verified_uia_target(window_title: &str, query: &str, verified_control: &str) {
    let vc = verified_control.trim();
    if vc.is_empty() || vc.eq_ignore_ascii_case("(unlabeled)") {
        return;
    }
    let wkey = cache_window_key(window_title);
    let qkey = cache_query_key(query);
    if qkey.is_empty() {
        return;
    }
    if let Ok(mut map) = verified_target_cache().lock() {
        let now = std::time::Instant::now();
        map.retain(|_, (_, ts)| now.saturating_duration_since(*ts).as_secs() <= VERIFIED_TARGET_TTL_SECS);
        if map.len() >= 64 {
            if let Some(oldest_k) = map.iter().min_by_key(|(_, (_, ts))| *ts).map(|(k, _)| k.clone()) {
                map.remove(&oldest_k);
            }
        }
        map.insert((wkey, qkey), (vc.to_string(), now));
    }
}

pub fn lookup_verified_uia_target(window_title: &str, query: &str) -> Option<String> {
    let wkey = cache_window_key(window_title);
    let qkey = cache_query_key(query);
    if qkey.is_empty() {
        return None;
    }
    let mut map = verified_target_cache().lock().ok()?;
    let now = std::time::Instant::now();
    if let Some((ctrl, ts)) = map.get(&(wkey.clone(), qkey.clone())) {
        if now.saturating_duration_since(*ts).as_secs() <= VERIFIED_TARGET_TTL_SECS {
            return Some(ctrl.clone());
        }
        map.remove(&(wkey, qkey));
    }
    None
}

pub fn evict_verified_uia_target(window_title: &str, query: &str) {
    let wkey = cache_window_key(window_title);
    let qkey = cache_query_key(query);
    if let Ok(mut map) = verified_target_cache().lock() {
        map.remove(&(wkey, qkey));
    }
}

/// Returns true if the query explicitly targets browser chrome / window frame UI rather than webpage content.
pub fn is_browser_chrome_query(query: &str) -> bool {
    let low = query.trim().to_ascii_lowercase();
    const CHROME_HINTS: &[&str] = &[
        "address",
        "url",
        "omnibox",
        "back",
        "forward",
        "reload",
        "refresh",
        "extension",
        "bookmark",
        "tab",
        "minimize",
        "maximize",
        "restore",
        "close",
        "downloads",
        "profile",
        "settings",
        "menu",
        "sidebar",
        "side panel",
    ];
    CHROME_HINTS.iter().any(|h| low.contains(h))
}

/// Returns true if the requested field explicitly targets the browser address/URL bar.
pub fn is_address_bar_query(field: &str) -> bool {
    let low = field.trim().to_ascii_lowercase();
    ["address", "url", "omnibox", "location bar"]
        .iter()
        .any(|h| low.contains(h))
}

/// Returns true if the field name refers to an email recipient input (`To`, `Cc`, `Bcc`, `Recipients`).
pub fn is_recipient_field(field: &str) -> bool {
    matches!(
        field.trim().to_ascii_lowercase().as_str(),
        "to" | "to field"
            | "to recipients"
            | "recipient"
            | "recipients"
            | "cc"
            | "cc recipients"
            | "bcc"
            | "bcc recipients"
    )
}

#[derive(Debug, Clone)]
pub struct FocusedElementInfo {
    pub control_type: String,
    pub name: String,
    pub is_editable: bool,
    pub value: Option<String>,
    pub rect: Option<(i32, i32, i32, i32)>,
}

/// Captures the primary monitor at full native physical resolution alongside its virtual-desktop origin `(mon_x, mon_y)`.
pub fn capture_primary_rgb() -> Result<(image::RgbImage, i32, i32, u32, u32), String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let mon = monitors
        .iter()
        .find(|m| m.is_primary())
        .or_else(|| monitors.first())
        .ok_or_else(|| "No monitor found".to_string())?;
    let mon_x = mon.x();
    let mon_y = mon.y();
    let rgba = mon.capture_image().map_err(|e| e.to_string())?;
    let w = rgba.width();
    let h = rgba.height();
    let rgb = image::DynamicImage::ImageRgba8(rgba).to_rgb8();
    Ok((rgb, mon_x, mon_y, w, h))
}

fn downsampled_luma_thumb(img: &image::RgbImage) -> Vec<u8> {
    let resized = image::imageops::resize(img, 128, 85, image::imageops::FilterType::Nearest);
    resized
        .pixels()
        .map(|p| {
            let r = p[0] as u32;
            let g = p[1] as u32;
            let b = p[2] as u32;
            ((r * 77 + g * 150 + b * 29) >> 8) as u8
        })
        .collect()
}

/// Computes the percentage (`0.0..=100.0`) of thumbnail luma samples that changed by more than a threshold.
pub fn frame_diff_percent(before: &[u8], after: &[u8]) -> f32 {
    let n = before.len().min(after.len());
    if n == 0 {
        return 0.0;
    }
    let changed = before
        .iter()
        .zip(after.iter())
        .filter(|(&a, &b)| a.abs_diff(b) > 18)
        .count();
    (changed as f32 * 100.0) / (n as f32)
}

/// Captures a downsampled luma thumbnail of a screen-space `(x, y, w, h)` rectangle on the primary monitor.
pub fn capture_rect_luma_thumb(rect: (i32, i32, i32, i32)) -> Option<Vec<u8>> {
    let (rgb, mon_x, mon_y, iw, ih) = capture_primary_rgb().ok()?;
    let (rx, ry, rw, rh) = rect;
    let pad = 4i32;
    let x0 = (rx - mon_x - pad).clamp(0, (iw as i32 - 1).max(0)) as u32;
    let y0 = (ry - mon_y - pad).clamp(0, (ih as i32 - 1).max(0)) as u32;
    let x1 = (rx - mon_x + rw.max(8) + pad).clamp((x0 as i32 + 1).min(iw as i32), iw as i32) as u32;
    let y1 = (ry - mon_y + rh.max(8) + pad).clamp((y0 as i32 + 1).min(ih as i32), ih as i32) as u32;
    let cw = x1.saturating_sub(x0);
    let ch = y1.saturating_sub(y0);
    if cw < 4 || ch < 4 {
        return None;
    }
    let cropped = image::imageops::crop_imm(&rgb, x0, y0, cw, ch).to_image();
    Some(downsampled_luma_thumb(&cropped))
}

fn draw_debug_crosshair(img: &mut image::RgbImage, cx: i32, cy: i32) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let red = image::Rgb([235, 55, 55]);
    for d in -22..=22 {
        let px = cx + d;
        if px >= 0 && px < w {
            for dy in -1..=1 {
                let py = cy + dy;
                if py >= 0 && py < h {
                    img.put_pixel(px as u32, py as u32, red);
                }
            }
        }
        let py = cy + d;
        if py >= 0 && py < h {
            for dx in -1..=1 {
                let px = cx + dx;
                if px >= 0 && px < w {
                    img.put_pixel(px as u32, py as u32, red);
                }
            }
        }
    }
    for d in -14..=14 {
        for &(px, py) in &[
            (cx + d, cy - 14),
            (cx + d, cy + 14),
            (cx - 14, cy + d),
            (cx + 14, cy + d),
        ] {
            if px >= 0 && px < w && py >= 0 && py < h {
                img.put_pixel(px as u32, py as u32, red);
            }
        }
    }
}

fn save_click_debug_snapshot(img: &image::RgbImage, x: i32, y: i32, mon_x: i32, mon_y: i32) {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let dir = std::path::PathBuf::from(home).join(".miko-rust");
    let _ = fs::create_dir_all(&dir);
    let out_path = dir.join("last_click_debug.jpg");

    let orig_w = img.width().max(1);
    let orig_h = img.height().max(1);
    let rx = (x - mon_x).clamp(0, orig_w as i32 - 1);
    let ry = (y - mon_y).clamp(0, orig_h as i32 - 1);

    let (mut canvas, scale) = if orig_w > 1280 {
        let ratio = 1280.0 / orig_w as f32;
        let new_h = (orig_h as f32 * ratio).round().max(1.0) as u32;
        (
            image::imageops::resize(img, 1280, new_h, image::imageops::FilterType::Triangle),
            ratio,
        )
    } else {
        (img.clone(), 1.0f32)
    };
    let dx = (rx as f32 * scale).round() as i32;
    let dy = (ry as f32 * scale).round() as i32;
    draw_debug_crosshair(&mut canvas, dx, dy);
    let _ = image::DynamicImage::ImageRgb8(canvas).save_with_format(out_path, image::ImageFormat::Jpeg);
}

fn coords_to_abs_mouse(x: i32, y: i32, screen_w: i32, screen_h: i32) -> (i32, i32, u32) {
    let (sw, sh) = unsafe {
        let w = if screen_w > 0 { screen_w } else { GetSystemMetrics(SM_CXSCREEN) };
        let h = if screen_h > 0 { screen_h } else { GetSystemMetrics(SM_CYSCREEN) };
        (w.max(1), h.max(1))
    };
    let (vx, vy, vw, vh) = unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        (vx, vy, vw, vh)
    };
    let (nx, ny) = if vw > 0 && vh > 0 && screen_w <= 0 && screen_h <= 0 {
        let px = (x - vx).clamp(0, vw - 1);
        let py = (y - vy).clamp(0, vh - 1);
        normalize_coords(px, py, vw, vh)
    } else {
        normalize_coords(x, y, sw, sh)
    };
    let move_flags = if vw > 0 && vh > 0 && screen_w <= 0 && screen_h <= 0 {
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK
    } else {
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE
    };
    (nx, ny, move_flags)
}

fn mouse_click_raw(x: i32, y: i32, button: &str, screen_w: i32, screen_h: i32) -> Result<(), String> {
    let (nx, ny, move_flags) = coords_to_abs_mouse(x, y, screen_w, screen_h);

    // Move cursor first and let Electron/Chromium/native UI hover hit-testing settle before clicking.
    send_inputs(&[mouse_input(nx, ny, 0, move_flags)])?;
    std::thread::sleep(Duration::from_millis(15));

    let btn = button.trim().to_ascii_lowercase();
    match btn.as_str() {
        "right" => {
            send_inputs(&[mouse_input(nx, ny, 0, MOUSEEVENTF_RIGHTDOWN)])?;
            std::thread::sleep(Duration::from_millis(12));
            send_inputs(&[mouse_input(nx, ny, 0, MOUSEEVENTF_RIGHTUP)])?;
        }
        "double" => {
            send_inputs(&[mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTDOWN)])?;
            std::thread::sleep(Duration::from_millis(12));
            send_inputs(&[mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTUP)])?;
            std::thread::sleep(Duration::from_millis(35));
            send_inputs(&[mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTDOWN)])?;
            std::thread::sleep(Duration::from_millis(12));
            send_inputs(&[mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTUP)])?;
        }
        _ => {
            send_inputs(&[mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTDOWN)])?;
            std::thread::sleep(Duration::from_millis(12));
            send_inputs(&[mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTUP)])?;
        }
    }
    let mut pt = POINT { x, y };
    if unsafe { GetCursorPos(&mut pt) } != 0 {
        record_ai_cursor(pt.x, pt.y);
    } else {
        record_ai_cursor(x, y);
    }
    Ok(())
}

/// Inspects the UI Automation element located at physical screen point `(x, y)`.
pub fn hit_test_point(x: i32, y: i32) -> Option<(String, String, String)> {
    let raw = run_warm_uia(json!({
        "op": "hit_test",
        "x": x,
        "y": y
    }))
    .ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let win = val["window"].as_str().unwrap_or("").trim().to_string();
    let tp = val["type"].as_str().unwrap_or("").trim().to_string();
    let name = val["name"].as_str().unwrap_or("").trim().to_string();
    Some((win, tp, name))
}

fn mouse_click_with_context(
    x: i32,
    y: i32,
    button: &str,
    screen_w: i32,
    screen_h: i32,
    pre_captured: Option<&(image::RgbImage, i32, i32, u32, u32)>,
    label_hint: Option<&str>,
) -> Result<String, String> {
    let owned_before = if pre_captured.is_none() {
        capture_primary_rgb().ok()
    } else {
        None
    };
    let before_ref = pre_captured.or(owned_before.as_ref());

    let (phys_x, phys_y) = if let Some((_rgb, mx, my, mw, mh)) = before_ref {
        if screen_w > 0 && screen_h > 0 && mw > &0 && mh > &0 {
            let px = mx + ((x as f64 / screen_w as f64) * (*mw as f64)).round() as i32;
            let py = my + ((y as f64 / screen_h as f64) * (*mh as f64)).round() as i32;
            (px, py)
        } else {
            (x, y)
        }
    } else {
        (x, y)
    };

    if let Some((rgb, mx, my, _, _)) = before_ref {
        let rgb_bg = rgb.clone();
        let bg_mx = *mx;
        let bg_my = *my;
        let _ = std::thread::Builder::new()
            .name("miko-click-debug".to_string())
            .spawn(move || {
                save_click_debug_snapshot(&rgb_bg, phys_x, phys_y, bg_mx, bg_my);
            });
    }
    let before_thumb = before_ref.map(|(rgb, _, _, _, _)| downsampled_luma_thumb(rgb));
    let hit = hit_test_point(phys_x, phys_y);

    mouse_click_raw(x, y, button, screen_w, screen_h)?;

    std::thread::sleep(Duration::from_millis(110));
    let diff_pct = if let Some(ref b_thumb) = before_thumb {
        capture_primary_rgb()
            .ok()
            .map(|(after_rgb, _, _, _, _)| {
                let a_thumb = downsampled_luma_thumb(&after_rgb);
                frame_diff_percent(b_thumb, &a_thumb)
            })
    } else {
        None
    };

    let (_, fg_title) = foreground_pid_and_title();
    let btn_label = if button.trim().is_empty() {
        "left"
    } else {
        button.trim()
    };
    let mut parts = vec![format!("Clicked ({}, {}) [{}]", phys_x, phys_y, btn_label)];

    if let Some((win, tp, name)) = hit {
        let mut desc = String::new();
        if !tp.is_empty() {
            desc.push_str(&tp);
        }
        if !name.is_empty() {
            if !desc.is_empty() {
                desc.push(' ');
            }
            desc.push_str(&format!("\"{}\"", name));
        } else if let Some(hint) = label_hint {
            if !desc.is_empty() {
                desc.push(' ');
            }
            desc.push_str(&format!("(OCR: \"{}\")", hint));
        }
        if !win.is_empty() {
            desc.push_str(&format!(" in \"{}\"", win));
        }
        if !desc.is_empty() {
            parts.push(format!("[under cursor: {}]", desc));
        }
    } else if let Some(hint) = label_hint {
        parts.push(format!("[OCR target: \"{}\"]", hint));
    }

    if !fg_title.is_empty() {
        parts.push(format!("Foreground: \"{}\"", fg_title));
    }
    if let Some(pct) = diff_pct {
        parts.push(format!("Screen changed: {:.1}%", pct));
        if pct < 0.5 {
            parts.push(format!(
                "WARNING: Screen barely changed ({:.1}%) — click may not have activated the target; verify before claiming success",
                pct
            ));
        }
    }
    Ok(format!("{}.", parts.join(" | ")))
}

/// Moves mouse to `(x, y)` (on `screen_w x screen_h`, or primary/virtual screen metrics if `<= 0`) and clicks with pre/post verification.
pub fn mouse_click(x: i32, y: i32, button: &str, screen_w: i32, screen_h: i32) -> Result<String, String> {
    mouse_click_with_context(x, y, button, screen_w, screen_h, None, None)
}

/// Resolves a window-relative point from normalized ratios (`rel_x`, `rel_y` in `0.0..=1.0`)
/// and/or exact pixel offsets (`offset_x`, `offset_y`, where negative values count inward from
/// the right/bottom edges of `win_rect`). Clamps safely inside the window frame.
pub fn resolve_window_relative_point(
    win_rect: (i32, i32, i32, i32),
    rel_x: Option<f64>,
    rel_y: Option<f64>,
    offset_x: Option<i32>,
    offset_y: Option<i32>,
) -> Result<(i32, i32), String> {
    let (wx1, wy1, wx2, wy2) = win_rect;
    let w = (wx2 - wx1).max(1);
    let h = (wy2 - wy1).max(1);
    if w < 10 || h < 10 {
        return Err("Target window bounds are too small for relative click.".to_string());
    }
    let px = if let Some(ox) = offset_x {
        if ox < 0 { wx2 + ox } else { wx1 + ox }
    } else if let Some(rx) = rel_x {
        wx1 + (rx.clamp(0.0, 1.0) * w as f64).round() as i32
    } else {
        wx1 + w / 2
    };
    let py = if let Some(oy) = offset_y {
        if oy < 0 { wy2 + oy } else { wy1 + oy }
    } else if let Some(ry) = rel_y {
        wy1 + (ry.clamp(0.0, 1.0) * h as f64).round() as i32
    } else {
        wy1 + h / 2
    };
    let cx = px.clamp(wx1 + 2, (wx2 - 2).max(wx1 + 2));
    let cy = py.clamp(wy1 + 2, (wy2 - 2).max(wy1 + 2));
    Ok((cx, cy))
}

/// Returns `(left, top, right, bottom)` in screen pixels for the window matching `window_title`,
/// or the active non-MIKO foreground window when `window_title` is empty/None.
pub fn window_bounds_by_title(window_title: Option<&str>) -> Option<(i32, i32, i32, i32)> {
    if let Some(wt) = window_title.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let _ = focus_window(wt);
        wait_ms(120);
    }
    foreground_window_bounds_px()
}

/// Clicks inside a target (or foreground) window using exact pixel offsets (`offset_x`/`offset_y`,
/// negative = inward from right/bottom edge) or normalized ratios (`rel_x`/`rel_y` in `0.0..=1.0`).
pub fn mouse_click_window_relative(
    window_title: Option<&str>,
    rel_x: Option<f64>,
    rel_y: Option<f64>,
    offset_x: Option<i32>,
    offset_y: Option<i32>,
    button: &str,
) -> Result<String, String> {
    let win_rect = window_bounds_by_title(window_title)
        .ok_or_else(|| "Could not determine target window bounds for relative click.".to_string())?;
    let (cx, cy) = resolve_window_relative_point(win_rect, rel_x, rel_y, offset_x, offset_y)?;
    let (wx1, wy1, wx2, wy2) = win_rect;
    let res = mouse_click_with_context(cx, cy, button, 0, 0, None, None)?;
    Ok(format!(
        "Window-relative click inside rect=({}, {}, {}x{}) at ({}, {}) -> {}",
        wx1,
        wy1,
        wx2 - wx1,
        wy2 - wy1,
        cx,
        cy,
        res
    ))
}

/// Splits CamelCase and separator-delimited identifiers (e.g. `CameraRollButton_0` -> `camera roll button 0`).
#[allow(dead_code)]
pub fn split_camel_case(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '-' || ch == '.' || ch == '/' {
            out.push(' ');
            continue;
        }
        if i > 0 && ch.is_ascii_uppercase() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).map(|c| c.is_ascii_lowercase()).unwrap_or(false);
            if prev.is_ascii_lowercase() || prev.is_ascii_digit() || (prev.is_ascii_uppercase() && next_lower) {
                out.push(' ');
            }
        }
        out.push(ch.to_ascii_lowercase());
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Pure-Rust mirror of the Warm UIA control matcher used for unit testing and consistency:
/// scores Name, CamelCase AutomationId, HelpText, `id:<AutomationId>`, and media/thumbnail synonyms.
#[allow(dead_code)]
pub fn score_uia_control_labels(name: &str, automation_id: &str, help_text: &str, query: &str) -> u32 {
    let q = query.trim();
    if q.is_empty() {
        return 0;
    }
    let q_low = q.to_ascii_lowercase();
    if let Some(wanted_id) = q_low.strip_prefix("id:").or_else(|| q_low.strip_prefix('#')) {
        let wid = wanted_id.trim();
        let aid = automation_id.trim().to_ascii_lowercase();
        if !wid.is_empty() && !aid.is_empty() {
            if aid == wid {
                return 105;
            }
            if aid.contains(wid) {
                return 90;
            }
        }
        return 0;
    }

    let split_aid = split_camel_case(automation_id);
    let mut best = 0u32;
    for cand in [name.trim(), split_aid.as_str(), help_text.trim()] {
        if cand.is_empty() {
            continue;
        }
        let s = score_ocr_match(cand, q);
        if s > best {
            best = s;
        }
    }
    if best >= 75 {
        return best;
    }

    // Semantic synonym matching for unlabeled/icon UI controls (e.g. "photo roll thumbnail" -> "CameraRollButton" / "Camera roll")
    let combined = format!(
        "{} {} {}",
        split_camel_case(name),
        split_aid,
        split_camel_case(help_text)
    );
    let c_toks: Vec<&str> = combined.split_whitespace().collect();
    if c_toks.is_empty() {
        return 0;
    }
    let q_split = split_camel_case(q);
    let q_toks: Vec<&str> = q_split.split_whitespace().collect();
    let has_any = |toks: &[&str], words: &[&str]| toks.iter().any(|t| words.contains(t));

    let roll_query_words = ["roll", "thumbnail", "thumb", "gallery", "review", "album", "recent"];
    let media_query_words = ["photo", "photos", "camera", "picture", "pictures", "image", "images", "media", "video"];
    let roll_ctrl_words = ["roll", "thumbnail", "thumb", "gallery", "review", "album", "recent", "viewer", "filmstrip"];
    let shutter_exclude = ["capture", "shutter", "take", "record", "switch", "change", "mode", "timer", "flash", "hdr", "brightness"];

    let query_wants_roll = has_any(&q_toks, &roll_query_words)
        || (has_any(&q_toks, &media_query_words) && has_any(&q_toks, &["preview", "last", "view", "open"]));
    if query_wants_roll {
        let ctrl_is_roll = has_any(&c_toks, &roll_ctrl_words);
        let ctrl_is_shutter = has_any(&c_toks, &shutter_exclude);
        if ctrl_is_roll && !ctrl_is_shutter {
            return 84;
        }
    }

    // Generic multi-token overlap for descriptive queries (ignoring filler words)
    let stop = ["the", "a", "an", "in", "on", "of", "to", "for", "button", "icon", "control", "element", "app", "window"];
    let sig_q: Vec<&str> = q_toks.iter().copied().filter(|t| t.len() >= 3 && !stop.contains(t)).collect();
    if sig_q.len() >= 2 {
        let matched = sig_q.iter().filter(|t| c_toks.contains(t)).count();
        if matched * 2 >= sig_q.len() && matched >= 2 {
            return 78;
        }
    }
    best
}

/// Smoothly drags the mouse from `(from_x, from_y)` to `(to_x, to_y)` with physical mouse takeover & panic abort safety.
pub fn mouse_drag(
    from_x: i32,
    from_y: i32,
    to_x: i32,
    to_y: i32,
    button: &str,
    duration_ms: u64,
    screen_w: i32,
    screen_h: i32,
    abort: &AtomicBool,
) -> Result<String, String> {
    let btn = if button.trim().eq_ignore_ascii_case("right") {
        "right"
    } else {
        "left"
    };
    let (down_flag, up_flag) = if btn == "right" {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };

    let (sx, sy, move_flags) = coords_to_abs_mouse(from_x, from_y, screen_w, screen_h);
    send_inputs(&[mouse_input(sx, sy, 0, move_flags)])?;
    std::thread::sleep(Duration::from_millis(20));
    let mut pt = POINT { x: from_x, y: from_y };
    if unsafe { GetCursorPos(&mut pt) } != 0 {
        record_ai_cursor(pt.x, pt.y);
    } else {
        record_ai_cursor(from_x, from_y);
    }

    send_inputs(&[mouse_input(sx, sy, 0, down_flag)])?;
    std::thread::sleep(Duration::from_millis(20));

    let dur = duration_ms.clamp(120, 2000);
    let steps = ((dur / 18) as usize).clamp(8, 50);
    let step_delay = Duration::from_millis((dur / steps as u64).max(8));

    for i in 1..=steps {
        if abort.load(Ordering::SeqCst) || is_panic_triggered() {
            let _ = send_inputs(&[mouse_input(0, 0, 0, up_flag)]);
            abort.store(true, Ordering::SeqCst);
            return Err("Drag aborted safely by user stop/panic.".to_string());
        }
        if let Some(reason) = check_human_takeover(60) {
            let _ = send_inputs(&[mouse_input(0, 0, 0, up_flag)]);
            abort.store(true, Ordering::SeqCst);
            return Err(reason);
        }
        let t = i as f64 / steps as f64;
        let cx = (from_x as f64 + (to_x - from_x) as f64 * t).round() as i32;
        let cy = (from_y as f64 + (to_y - from_y) as f64 * t).round() as i32;
        let (nx, ny, mf) = coords_to_abs_mouse(cx, cy, screen_w, screen_h);
        if let Err(e) = send_inputs(&[mouse_input(nx, ny, 0, mf)]) {
            let _ = send_inputs(&[mouse_input(0, 0, 0, up_flag)]);
            return Err(e);
        }
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            record_ai_cursor(pt.x, pt.y);
        } else {
            record_ai_cursor(cx, cy);
        }
        std::thread::sleep(step_delay);
    }

    std::thread::sleep(Duration::from_millis(20));
    let (ex, ey, _) = coords_to_abs_mouse(to_x, to_y, screen_w, screen_h);
    send_inputs(&[mouse_input(ex, ey, 0, up_flag)])?;
    if unsafe { GetCursorPos(&mut pt) } != 0 {
        record_ai_cursor(pt.x, pt.y);
    }
    Ok(format!(
        "Dragged from ({}, {}) to ({}, {}) [{}].",
        from_x, from_y, to_x, to_y, btn
    ))
}

/// Scrolls the mouse wheel vertically (`direction="vertical"`, default) or horizontally (`direction="horizontal"`).
pub fn mouse_scroll(delta: i32, direction: &str) -> Result<String, String> {
    let mut notches = delta.clamp(-12, 12);
    let dir = direction.trim().to_ascii_lowercase();
    let is_horiz = matches!(dir.as_str(), "horizontal" | "horiz" | "h" | "left" | "right");
    if is_horiz {
        if dir == "left" && notches > 0 {
            notches = -notches;
        } else if dir == "right" && notches < 0 {
            notches = -notches;
        }
        let data = (notches * 120) as i32 as u32;
        send_inputs(&[mouse_input(0, 0, data, MOUSEEVENTF_HWHEEL)])?;
        Ok(format!("Scrolled horizontally by {} notches.", notches))
    } else {
        let data = (notches * 120) as i32 as u32;
        send_inputs(&[mouse_input(0, 0, data, MOUSEEVENTF_WHEEL)])?;
        Ok(format!("Scrolled wheel by {} notches.", notches))
    }
}

/// Maps key names (`ctrl`, `alt`, `shift`, `win`, `enter`, `tab`, `esc`, `f1`..`f12`, `'a'`..`'z'`, `'0'`..`'9'`) to Win32 virtual keys.
pub fn parse_vk(key: &str) -> Option<u16> {
    let k = key.trim().to_ascii_lowercase();
    let code = match k.as_str() {
        "ctrl" | "control" => 0x11,
        "alt" | "menu" => 0x12,
        "shift" => 0x10,
        "win" | "meta" | "super" | "cmd" => 0x5B,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "esc" | "escape" => 0x1B,
        "space" => 0x20,
        "backspace" | "bksp" => 0x08,
        "delete" | "del" => 0x2E,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "f1" => 0x70,
        "f2" => 0x71,
        "f3" => 0x72,
        "f4" => 0x73,
        "f5" => 0x74,
        "f6" => 0x75,
        "f7" => 0x76,
        "f8" => 0x77,
        "f9" => 0x78,
        "f10" => 0x79,
        "f11" => 0x7A,
        "f12" => 0x7B,
        _ => {
            let mut chars = k.chars();
            if let (Some(ch), None) = (chars.next(), chars.next()) {
                match ch {
                    'a'..='z' => (ch as u8 - b'a' + 0x41) as u16,
                    '0'..='9' => ch as u16,
                    _ => return None,
                }
            } else {
                return None;
            }
        }
    };
    Some(code)
}

/// Presses a key combination (e.g. `["ctrl", "s"]`, `["alt", "tab"]`) and releases in reverse order.
pub fn press_hotkey(keys: &[String]) -> Result<String, String> {
    if keys.is_empty() {
        return Err("No keys provided.".to_string());
    }
    let mut vks = Vec::with_capacity(keys.len());
    for k in keys {
        let vk = parse_vk(k).ok_or_else(|| format!("Unknown key name '{}'.", k))?;
        vks.push(vk);
    }
    let downs: Vec<INPUT> = vks.iter().map(|&vk| key_input(vk, 0, 0)).collect();
    let ups: Vec<INPUT> = vks
        .iter()
        .rev()
        .map(|&vk| key_input(vk, 0, KEYEVENTF_KEYUP))
        .collect();
    send_inputs(&downs)?;
    std::thread::sleep(Duration::from_millis(25));
    send_inputs(&ups)?;
    Ok(format!("Pressed hotkey: {}", keys.join("+")))
}

/// Types text cleanly into the foreground window (uses clipboard paste for long strings > 80 chars, Unicode events otherwise).
pub fn type_text(text: &str, press_enter: bool) -> Result<String, String> {
    let char_count = text.chars().count();
    if char_count > 80 {
        return paste_text(text, press_enter);
    } else {
        let mut inputs = Vec::new();
        for unit in text.encode_utf16() {
            if unit == 0x0A {
                inputs.push(key_input(0x0D, 0, 0));
                inputs.push(key_input(0x0D, 0, KEYEVENTF_KEYUP));
            } else if unit != 0x0D {
                inputs.push(key_input(0, unit, KEYEVENTF_UNICODE));
                inputs.push(key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
        send_inputs(&inputs)?;
    }
    if press_enter {
        std::thread::sleep(Duration::from_millis(30));
        send_inputs(&[key_input(0x0D, 0, 0), key_input(0x0D, 0, KEYEVENTF_KEYUP)])?;
    }
    Ok(format!("Typed {} characters.", char_count))
}

/// Pastes text into the foreground window via the Windows clipboard with settle delays before/after Ctrl+V.
pub fn paste_text(text: &str, press_enter: bool) -> Result<String, String> {
    let char_count = text.chars().count();
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {}", e))?;
    cb.set_text(text.to_string())
        .map_err(|e| format!("Clipboard set failed: {}", e))?;
    std::thread::sleep(Duration::from_millis(40));
    press_hotkey(&["ctrl".to_string(), "v".to_string()])?;
    std::thread::sleep(Duration::from_millis(60));
    drop(cb);
    if press_enter {
        std::thread::sleep(Duration::from_millis(30));
        send_inputs(&[key_input(0x0D, 0, 0), key_input(0x0D, 0, KEYEVENTF_KEYUP)])?;
    }
    Ok(format!("Typed {} characters.", char_count))
}

fn run_ps_hidden_with_env(script: &str, envs: &[(&str, &str)]) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!(
        "miko_hands_{}.ps1",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::write(&tmp, script.as_bytes());
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&tmp)
        .creation_flags(CREATE_NO_WINDOW);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let output = cmd.output();
    let _ = fs::remove_file(&tmp);
    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if !out.status.success() && stdout.is_empty() {
                Err(if stderr.is_empty() { format!("PowerShell exited with {}", out.status) } else { stderr })
            } else if !stderr.is_empty() && stdout.is_empty() {
                Err(stderr)
            } else {
                Ok(stdout)
            }
        }
        Err(e) => Err(format!("Failed to start PowerShell: {}", e)),
    }
}

struct WarmUiaWorker {
    child: Child,
    stdin: ChildStdin,
    rx: mpsc::Receiver<String>,
    script_path: std::path::PathBuf,
}

impl Drop for WarmUiaWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = fs::remove_file(&self.script_path);
    }
}

impl WarmUiaWorker {
    fn spawn() -> Result<Self, String> {
        let loop_script = r#"
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
try {
  Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class MikoDpi { [DllImport("user32.dll")] public static extern IntPtr SetProcessDpiAwarenessContext(IntPtr value); }'
  [void][MikoDpi]::SetProcessDpiAwarenessContext([IntPtr](-4))
} catch {}
Add-Type -AssemblyName WindowsBase
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$root = [System.Windows.Automation.AutomationElement]::RootElement
$winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
$tabCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::TabItem)

$script:asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Mkp-Await($WinRtTask, $ResultType) {
  $asTask = $script:asTaskGeneric.MakeGenericMethod($ResultType)
  $netTask = $asTask.Invoke($null, @($WinRtTask))
  $netTask.Wait(-1) | Out-Null
  $netTask.Result
}

$script:ocrEngine = $null
function Mkp-GetOcrEngine {
  if ($null -eq $script:ocrEngine) {
    $null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime]
    $null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType=WindowsRuntime]
    $null = [Windows.Storage.StorageFile, Windows.Foundation, ContentType=WindowsRuntime]
    $script:ocrEngine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
  }
  return $script:ocrEngine
}

function Mkp-ResolveWin($target, $fgStr, $skipPid) {
  $skipVal = [int]0
  [void][int]::TryParse("$skipPid", [ref]$skipVal)
  if ($target) {
    $allowMiko = $target.Contains('miko')
    foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {
      if ($skipVal -gt 0 -and -not $allowMiko -and $w.Current.ProcessId -eq $skipVal) { continue }
      if ($w.Current.Name -and $w.Current.Name.ToLower().Contains($target)) { return $w }
    }
    # Fall through to active non-MIKO foreground window when target is an in-page dialog (e.g. "New Message")
  }
  $fgVal = [int64]0
  [void][int64]::TryParse("$fgStr", [ref]$fgVal)
  if ($fgVal -ne 0) {
    try {
      $cand = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$fgVal)
      if ($null -ne $cand -and $cand.Current.Name -and ($skipVal -le 0 -or $cand.Current.ProcessId -ne $skipVal)) {
        return $cand
      }
    } catch {}
  }
  foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {
    $wn = $w.Current.Name
    if (-not $wn -or $wn -eq 'Program Manager') { continue }
    if ($skipVal -gt 0 -and $w.Current.ProcessId -eq $skipVal) { continue }
    return $w
  }
  return $null
}

function Mkp-GetBrowserTabs($w) {
  $allTabs = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, $tabCond)
  $topStrip = @()
  $fallback = @()
  $winTop = 0.0
  try {
    $wr = $w.Current.BoundingRectangle
    if (-not [double]::IsInfinity($wr.Top) -and -not [double]::IsNaN($wr.Top)) { $winTop = $wr.Top }
  } catch {}
  foreach ($t in $allTabs) {
    $n = $t.Current.Name
    if (-not $n) { continue }
    $fallback += $t
    try {
      $tr = $t.Current.BoundingRectangle
      if (-not [double]::IsInfinity($tr.Top) -and -not [double]::IsNaN($tr.Top) -and $tr.Width -gt 4 -and $tr.Height -gt 4) {
        if ($tr.Top -le ($winTop + 125)) { $topStrip += $t }
      }
    } catch {}
  }
  if ($topStrip.Count -gt 0) { return $topStrip }
  return $fallback
}

function Mkp-SplitCamel($s) {
  if (-not $s) { return '' }
  $t = "$s" -replace '[_./-]+', ' '
  $t = [regex]::Replace($t, '([a-z0-9])([A-Z])', '$1 $2')
  $t = [regex]::Replace($t, '([A-Z]+)([A-Z][a-z])', '$1 $2')
  return ([regex]::Replace($t.ToLower(), '\s+', ' ')).Trim()
}

function Mkp-ControlPatternNames($c) {
  $pats = @()
  $p = $null
  try { if ($c.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $pats += 'Invoke' } } catch {}
  try { if ($c.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) { $pats += 'Select' } } catch {}
  try { if ($c.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$p)) { $pats += 'Toggle' } } catch {}
  try { if ($c.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) { $pats += 'Expand' } } catch {}
  return ($pats -join ',')
}

function Mkp-InvokeControl($best, $preferPhysicalClick) {
  $n = "$($best.Current.Name)".Trim()
  $aid = ''
  try { $aid = "$($best.Current.AutomationId)".Trim() } catch {}
  $lbl = if ($n) { $n } elseif ($aid) { "id:$aid" } else { '(unlabeled)' }
  if ($preferPhysicalClick) {
    $r = $best.Current.BoundingRectangle
    if (-not [double]::IsInfinity($r.X) -and $r.Width -gt 2 -and $r.Height -gt 2) {
      $cx = [int]($r.X + $r.Width / 2)
      $cy = [int]($r.Y + $r.Height / 2)
      return "CLICK|$cx|$cy|$lbl"
    }
  }
  $p = $null
  try {
    if ($best.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) {
      $p.Invoke()
      return "INVOKED|Invoke|$lbl"
    }
  } catch {}
  try {
    if ($best.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) {
      $p.Select()
      return "INVOKED|Select|$lbl"
    }
  } catch {}
  try {
    if ($best.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$p)) {
      $p.Toggle()
      return "INVOKED|Toggle|$lbl"
    }
  } catch {}
  try {
    if ($best.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) {
      if ($p.Current.ExpandCollapseState -eq [System.Windows.Automation.ExpandCollapseState]::Expanded) {
        $p.Collapse()
      } else {
        $p.Expand()
      }
      return "INVOKED|ExpandCollapse|$lbl"
    }
  } catch {}
  $r = $best.Current.BoundingRectangle
  if (-not [double]::IsInfinity($r.X) -and $r.Width -gt 2 -and $r.Height -gt 2) {
    $cx = [int]($r.X + $r.Width / 2)
    $cy = [int]($r.Y + $r.Height / 2)
    return "CLICK|$cx|$cy|$lbl"
  }
  return ''
}

function Mkp-ScoreUiaMatch($name, $query) {
  if (-not $name -or -not $query) { return 0 }
  $firstLine = (("$name" -split "\r?\n")[0]).Trim()
  $np = ([regex]::Replace($firstLine.ToLower(), '\s+', ' ')).Trim()
  $nq = ([regex]::Replace("$query".Trim().ToLower(), '\s+', ' ')).Trim()
  if (-not $np -or -not $nq) { return 0 }
  if ($np -eq $nq) { return 100 }
  $tight = $nq.Length / [double][Math]::Max(1, $np.Length)
  if ($np.StartsWith($nq)) {
    if ($np.Length -eq $nq.Length -or $np[$nq.Length] -notmatch '[a-z0-9]') {
      if ($tight -ge 0.25) { return 92 }
      if ($np.Length -le 48) { return 86 }
      return 0
    }
  }
  $pToks = @([regex]::Split($np, '[^a-z0-9]+') | Where-Object { $_ })
  $qToks = @([regex]::Split($nq, '[^a-z0-9]+') | Where-Object { $_ })
  if ($qToks.Count -gt 0 -and $pToks.Count -ge $qToks.Count) {
    $matchedPhrase = $false
    for ($i = 0; $i -le ($pToks.Count - $qToks.Count); $i++) {
      $allEq = $true
      for ($j = 0; $j -lt $qToks.Count; $j++) {
        if ($pToks[$i + $j] -ne $qToks[$j]) { $allEq = $false; break }
      }
      if ($allEq) { $matchedPhrase = $true; break }
    }
    if ($matchedPhrase) {
      if ($qToks.Count -eq 1 -and $nq.Length -le 3 -and $np.Length -gt 24) { return 0 }
      if ($tight -lt 0.15 -and $np.Length -gt 40) { return 0 }
      if ($tight -ge 0.45) { return 88 }
      if ($tight -ge 0.25) { return 80 }
      return 72
    }
  }
  if ($nq.Length -ge 4 -and $np.Contains($nq) -and $tight -ge 0.30) { return 68 }
  return 0
}

function Mkp-ScoreControl($c, $query, $winRect) {
  $qRaw = "$query".Trim()
  if (-not $qRaw) { return 0 }
  $qLow = $qRaw.ToLower()
  $n = ''
  $aid = ''
  $help = ''
  try { $n = "$($c.Current.Name)".Trim() } catch {}
  try { $aid = "$($c.Current.AutomationId)".Trim() } catch {}
  try { $help = "$($c.Current.HelpText)".Trim() } catch {}

  if ($qLow.StartsWith('id:') -or $qLow.StartsWith('#')) {
    $wantId = ($qLow -replace '^(id:|#)', '').Trim()
    $aidLow = $aid.ToLower()
    if ($wantId -and $aidLow) {
      if ($aidLow -eq $wantId) { return 105 }
      if ($aidLow.Contains($wantId)) { return 90 }
    }
    return 0
  }

  $aidSplit = Mkp-SplitCamel $aid
  $best = 0
  foreach ($cand in @($n, $aidSplit, $help)) {
    if ($cand) {
      $sc = Mkp-ScoreUiaMatch $cand $qLow
      if ($sc -gt $best) { $best = $sc }
    }
  }
  if ($best -ge 75) { return $best }

  $combined = ((Mkp-SplitCamel $n) + ' ' + $aidSplit + ' ' + (Mkp-SplitCamel $help)).Trim()
  $cToks = @([regex]::Split($combined, '[^a-z0-9]+') | Where-Object { $_ })
  $qSplit = Mkp-SplitCamel $qRaw
  $qToks = @([regex]::Split($qSplit, '[^a-z0-9]+') | Where-Object { $_ })

  $rollQ = @('roll','thumbnail','thumb','gallery','review','album','recent')
  $mediaQ = @('photo','photos','camera','picture','pictures','image','images','media','video')
  $rollC = @('roll','thumbnail','thumb','gallery','review','album','recent','viewer','filmstrip')
  $shutterEx = @('capture','shutter','take','record','switch','change','mode','timer','flash','hdr','brightness')

  $qHasRoll = ($qToks | Where-Object { $_ -in $rollQ }).Count -gt 0
  $qHasMedia = ($qToks | Where-Object { $_ -in $mediaQ }).Count -gt 0
  $qHasView = ($qToks | Where-Object { $_ -in @('preview','last','view','open') }).Count -gt 0
  if ($qHasRoll -or ($qHasMedia -and $qHasView)) {
    $cHasRoll = ($cToks | Where-Object { $_ -in $rollC }).Count -gt 0
    $cHasEx = ($cToks | Where-Object { $_ -in $shutterEx }).Count -gt 0
    if ($cHasRoll -and -not $cHasEx) { return 84 }
  }

  $stop = @('the','a','an','in','on','of','to','for','button','icon','control','element','app','window')
  $sigQ = @($qToks | Where-Object { $_.Length -ge 3 -and $_ -notin $stop })
  if ($sigQ.Count -ge 2 -and $cToks.Count -gt 0) {
    $mCnt = @($sigQ | Where-Object { $_ -in $cToks }).Count
    if (($mCnt * 2) -ge $sigQ.Count -and $mCnt -ge 2) { return 78 }
  }

  # Spatial fallback for unlabeled corner icons/thumbnails when query includes quadrant hint (e.g. "bottom right thumbnail")
  if ($null -ne $winRect -and $winRect.Width -gt 80 -and $winRect.Height -gt 80) {
    $wantsBR = ($qLow -match 'bottom[\s-]*right|lower[\s-]*right')
    $wantsBL = ($qLow -match 'bottom[\s-]*left|lower[\s-]*left')
    $wantsTR = ($qLow -match 'top[\s-]*right|upper[\s-]*right')
    $wantsTL = ($qLow -match 'top[\s-]*left|upper[\s-]*left')
    if ($wantsBR -or $wantsBL -or $wantsTR -or $wantsTL) {
      $r = $c.Current.BoundingRectangle
      if (-not [double]::IsInfinity($r.X) -and $r.Width -ge 16 -and $r.Height -ge 16 -and $r.Width -le ($winRect.Width * 0.45) -and $r.Height -le ($winRect.Height * 0.45)) {
        $rx = (($r.X + $r.Width / 2.0) - $winRect.X) / $winRect.Width
        $ry = (($r.Y + $r.Height / 2.0) - $winRect.Y) / $winRect.Height
        $inQuad = ($wantsBR -and $rx -ge 0.72 -and $ry -ge 0.72) -or
                  ($wantsBL -and $rx -le 0.28 -and $ry -ge 0.72) -or
                  ($wantsTR -and $rx -ge 0.72 -and $ry -le 0.28) -or
                  ($wantsTL -and $rx -le 0.28 -and $ry -le 0.28)
        if ($inQuad) { return 76 }
      }
    }
  }
  return $best
}

function Mkp-IsBrowserWin($w) {
  try {
    $wn = "$($w.Current.Name)".ToLower()
    return ($wn -match 'edge|chrome|brave|firefox|opera|vivaldi')
  } catch { return $false }
}

function Mkp-GetPrimaryDoc($w) {
  try {
    $docCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Document)
    $docs = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, $docCond)
    $best = $null; $bestArea = 0.0
    foreach ($d in $docs) {
      try {
        if ($d.Current.IsOffscreen) { continue }
        $dr = $d.Current.BoundingRectangle
        if (-not [double]::IsInfinity($dr.X) -and $dr.Width -gt 100 -and $dr.Height -gt 100) {
          $area = $dr.Width * $dr.Height
          if ($area -gt $bestArea) { $bestArea = $area; $best = $d }
        }
      } catch {}
    }
    return $best
  } catch { return $null }
}

function Mkp-ReadFocusedElement {
  $res = @{ control_type = ''; name = ''; is_editable = $false; value = $null; has_rect = $false; x = 0; y = 0; w = 0; h = 0 }
  try {
    $foc = [System.Windows.Automation.AutomationElement]::FocusedElement
    if ($null -eq $foc) { return $res }
    $tp = "$($foc.Current.ControlType.ProgrammaticName)" -replace 'ControlType\.', ''
    $nm = (("$($foc.Current.Name)" -split "\r?\n")[0]).Trim()
    $isFocusable = $false
    try { $isFocusable = [bool]$foc.Current.IsKeyboardFocusable } catch {}
    $isReadOnly = $false
    $hasWritableVal = $false
    $valStr = $null
    $vp = $null
    try {
      if ($foc.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) {
        $isReadOnly = [bool]$vp.Current.IsReadOnly
        if (-not $isReadOnly) { $hasWritableVal = $true }
        $vRaw = "$($vp.Current.Value)"
        if ($vRaw.Length -gt 200) { $vRaw = $vRaw.Substring(0, 200) }
        $valStr = $vRaw
      }
    } catch {}
    $hasTextPat = $false
    $tpPat = $null
    try {
      if ($foc.TryGetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern, [ref]$tpPat)) {
        $hasTextPat = $true
        if ($null -eq $valStr) {
          try {
            $tRaw = "$($tpPat.DocumentRange.GetText(200))"
            $valStr = $tRaw
          } catch {}
        }
      }
    } catch {}
    $nonEditable = @('Button','TabItem','MenuItem','Window','Pane','ToolBar','ScrollBar','TitleBar','Header','Hyperlink','CheckBox','RadioButton','Slider','Image','ListItem','TreeItem')
    $isEditable = ($tp -notin $nonEditable) -and (($tp -in @('Edit','ComboBox','Document') -and -not $isReadOnly) -or $hasWritableVal -or ($hasTextPat -and $isFocusable))
    $res.control_type = $tp
    $res.name = $nm
    $res.is_editable = $isEditable
    $res.value = $valStr
    try {
      $r = $foc.Current.BoundingRectangle
      if (-not [double]::IsInfinity($r.X) -and -not [double]::IsNaN($r.X) -and $r.Width -ge 4 -and $r.Height -ge 4) {
        $res.has_rect = $true
        $res.x = [int]$r.X
        $res.y = [int]$r.Y
        $res.w = [int]$r.Width
        $res.h = [int]$r.Height
      }
    } catch {}
  } catch {}
  return $res
}

while ($null -ne ($line = [Console]::In.ReadLine())) {
  if ([string]::IsNullOrWhiteSpace($line)) { continue }
  $resp = @{ ok = $false; out = '' }
  try {
    $req = $line | ConvertFrom-Json
    $op = "$($req.op)"
    if ($op -eq 'list_tabs') {
      $hint = "$($req.hint)".ToLower()
      $wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)
      $out = @()
      foreach ($w in $wins) {
        $wt = $w.Current.Name
        if (-not $wt) { continue }
        $wtLow = $wt.ToLower()
        $isBrowser = ($wtLow -match 'edge|chrome|brave|firefox|opera|vivaldi')
        if ($hint -and ($wtLow -notlike "*$hint*")) { continue }
        if (-not $hint -and -not $isBrowser) { continue }
        $tabs = Mkp-GetBrowserTabs $w
        if ($tabs.Count -gt 0) {
          $out += "Window [PID $($w.Current.ProcessId)]: $wt"
          $i = 1
          foreach ($t in $tabs) {
            $n = $t.Current.Name
            if ($n) {
              $sel = ''
              try {
                $pat = $t.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
                if ($pat.Current.IsSelected) { $sel = ' (Active)' }
              } catch {}
              $out += "  [$i] $n$sel"
              $i++
              if ($i -gt 40) { break }
            }
          }
        }
      }
      $resp.ok = $true
      $resp.out = if ($out.Count -eq 0) { 'No open browser tabs found via UI Automation.' } else { $out -join "`n" }
    } elseif ($op -eq 'switch_tab') {
      $needle = "$($req.needle)".ToLower()
      $wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)
      $matches = @()
      foreach ($w in $wins) {
        $wt = $w.Current.Name
        if (-not $wt) { continue }
        $wtLow = $wt.ToLower()
        if ($wtLow -notmatch 'edge|chrome|brave|firefox|opera|vivaldi') { continue }
        $tabs = Mkp-GetBrowserTabs $w
        foreach ($t in $tabs) {
          $n = $t.Current.Name
          if ($n -and $n.ToLower().Contains($needle)) {
            $matches += [PSCustomObject]@{ Tab = $t; Win = $w; Name = $n }
          }
        }
      }
      $resp.ok = $true
      if ($matches.Count -eq 0) {
        $resp.out = 'NOT_FOUND'
      } else {
        $exact = $matches | Where-Object { $_.Name.ToLower() -eq $needle } | Select-Object -First 1
        if (-not $exact -and $matches.Count -eq 1) { $exact = $matches[0] }
        if ($exact) {
          try {
            $pat = $exact.Tab.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
            $pat.Select()
          } catch {}
          $hwnd = [IntPtr]$exact.Win.Current.NativeWindowHandle
          $resp.out = "SELECTED|$($hwnd.ToInt64())|$($exact.Name)"
        } else {
          $i = 1
          $lines = @('MULTIPLE')
          foreach ($m in ($matches | Select-Object -First 15)) {
            $lines += "  [$i] $($m.Name)"
            $i++
          }
          $resp.out = $lines -join "`n"
        }
      }
    } elseif ($op -eq 'close_tab') {
      $needle = "$($req.needle)".Trim().ToLower()
      $fgHwnd = 0L
      try { $fgHwnd = [long]$req.fg_hwnd } catch {}
      $wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)
      $btnCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
      $isActiveMode = ($needle -eq '' -or $needle -in @('__active__', 'active', 'current', 'this', 'this tab', 'active tab', 'current tab'))
      $exact = $null
      $matches = @()
      if ($isActiveMode) {
        $browserWins = @()
        foreach ($w in $wins) {
          $wt = $w.Current.Name
          if (-not $wt) { continue }
          if ($wt.ToLower() -match 'edge|chrome|brave|firefox|opera|vivaldi') {
            $browserWins += $w
          }
        }
        $targetWin = $null
        if ($fgHwnd -ne 0) {
          foreach ($bw in $browserWins) {
            if (([IntPtr]$bw.Current.NativeWindowHandle).ToInt64() -eq $fgHwnd) {
              $targetWin = $bw; break
            }
          }
        }
        if (-not $targetWin) {
          foreach ($bw in $browserWins) {
            if (-not $bw.Current.IsOffscreen) { $targetWin = $bw; break }
          }
        }
        if (-not $targetWin -and $browserWins.Count -gt 0) { $targetWin = $browserWins[0] }
        if ($targetWin) {
          $tabs = Mkp-GetBrowserTabs $targetWin
          foreach ($t in $tabs) {
            $isSel = $false
            try {
              $pat = $t.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
              $isSel = [bool]$pat.Current.IsSelected
            } catch {}
            if ($isSel) {
              $exact = [PSCustomObject]@{ Tab = $t; Win = $targetWin; Name = $t.Current.Name }
              break
            }
          }
          if (-not $exact -and $tabs.Count -gt 0) {
            $exact = [PSCustomObject]@{ Tab = $tabs[0]; Win = $targetWin; Name = $tabs[0].Current.Name }
          }
        }
      } else {
        foreach ($w in $wins) {
          $wt = $w.Current.Name
          if (-not $wt) { continue }
          if ($wt.ToLower() -notmatch 'edge|chrome|brave|firefox|opera|vivaldi') { continue }
          $tabs = Mkp-GetBrowserTabs $w
          foreach ($t in $tabs) {
            $n = $t.Current.Name
            if ($n -and $n.ToLower().Contains($needle)) {
              $matches += [PSCustomObject]@{ Tab = $t; Win = $w; Name = $n }
            }
          }
        }
        if ($matches.Count -gt 0) {
          $exact = $matches | Where-Object { $_.Name.ToLower() -eq $needle } | Select-Object -First 1
          if (-not $exact -and $matches.Count -eq 1) { $exact = $matches[0] }
        }
      }
      $resp.ok = $true
      if ($exact) {
        $hwnd = [IntPtr]$exact.Win.Current.NativeWindowHandle
        $closedViaUia = $false
        try {
          $btns = $exact.Tab.FindAll([System.Windows.Automation.TreeScope]::Descendants, $btnCond)
          $closeBtn = $null
          foreach ($b in $btns) {
            $bn = "$($b.Current.Name)".ToLower()
            if ($bn -match 'close') { $closeBtn = $b; break }
          }
          if (-not $closeBtn -and $btns.Count -eq 1) { $closeBtn = $btns[0] }
          if ($closeBtn) {
            $inv = $closeBtn.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
            $inv.Invoke()
            $closedViaUia = $true
          }
        } catch {}
        if ($closedViaUia) {
          $resp.out = "CLOSED|$($hwnd.ToInt64())|$($exact.Name)"
        } else {
          $clickedClose = ''
          if ($closeBtn) {
            try {
              $cr = $closeBtn.Current.BoundingRectangle
              if (-not [double]::IsInfinity($cr.X) -and $cr.Width -ge 4 -and $cr.Height -ge 4) {
                $cx = [int]($cr.X + $cr.Width / 2)
                $cy = [int]($cr.Y + $cr.Height / 2)
                $clickedClose = "CLICK_CLOSE|$cx|$cy|$($hwnd.ToInt64())|$($exact.Name)"
              }
            } catch {}
          }
          if ($clickedClose) {
            $resp.out = $clickedClose
          } else {
            try {
              $pat = $exact.Tab.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
              $pat.Select()
            } catch {}
            $resp.out = "NEED_HOTKEY|$($hwnd.ToInt64())|$($exact.Name)"
          }
        }
      } elseif ($matches.Count -gt 1) {
        $i = 1
        $lines = @('MULTIPLE')
        foreach ($m in ($matches | Select-Object -First 15)) {
          $lines += "  [$i] $($m.Name)"
          $i++
        }
        $resp.out = $lines -join "`n"
      } else {
        $resp.out = 'NOT_FOUND'
      }
    } elseif ($op -eq 'ui_inspect') {
      $target = "$($req.target)".ToLower()
      $query = "$($req.query)".ToLower()
      $domOnly = [bool]$req.dom_only
      $el = Mkp-ResolveWin $target "$($req.fg_hwnd)" "$($req.skip_pid)"
      $resp.ok = $true
      if ($null -eq $el) {
        $resp.out = 'Target window not found.'
      } else {
        $searchRoot = $el
        $domNote = ''
        if ($domOnly) {
          $docCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Document)
          $docs = $el.FindAll([System.Windows.Automation.TreeScope]::Descendants, $docCond)
          foreach ($d in $docs) {
            $dr = $d.Current.BoundingRectangle
            if (-not [double]::IsInfinity($dr.X) -and $dr.Width -gt 100 -and $dr.Height -gt 100) {
              $searchRoot = $d
              $domNote = ' (DOM mode: web page content only)'
              break
            }
          }
        }
        $wr = $el.Current.BoundingRectangle
        $hasWr = (-not [double]::IsInfinity($wr.X) -and $wr.Width -gt 20 -and $wr.Height -gt 20)
        $rectHeader = if ($hasWr) { " rect=($([int]$wr.X), $([int]$wr.Y), $([int]$wr.Width)x$([int]$wr.Height))" } else { '' }
        $out = @("Window [PID $($el.Current.ProcessId)]: $($el.Current.Name)$rectHeader$domNote")
        $all = $searchRoot.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $allowedTypes = @('Button','Edit','MenuItem','ListItem','TabItem','Hyperlink','ComboBox','CheckBox','RadioButton','Slider','TreeItem','DataItem','Document','Image','Thumb')
        $unlabeledOkTypes = @('Button','MenuItem','ListItem','Hyperlink','CheckBox','RadioButton','Image','Thumb')
        $cnt = 0
        $scrollHints = @()
        foreach ($c in $all) {
          $name = ''
          $aid = ''
          $help = ''
          try { if ($c.Current.IsOffscreen) { continue } } catch {}
          try { $name = "$($c.Current.Name)".Trim() } catch {}
          try { $aid = "$($c.Current.AutomationId)".Trim() } catch {}
          try { $help = "$($c.Current.HelpText)".Trim() } catch {}
          $tp = $c.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
          if ($domOnly -and $scrollHints.Count -lt 3) {
            try {
              $sp = $c.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
              if ($sp.Current.VerticallyScrollable -or $sp.Current.HorizontallyScrollable) {
                $sr = $c.Current.BoundingRectangle
                if (-not [double]::IsInfinity($sr.X) -and $sr.Width -gt 80 -and $sr.Height -gt 80) {
                  $axes = @()
                  if ($sp.Current.VerticallyScrollable) { $axes += 'V' }
                  if ($sp.Current.HorizontallyScrollable) { $axes += 'H' }
                  $sn = if ($name) { $name } elseif ($aid) { "id:$aid" } else { $tp }
                  $scrollHints += "[Scrollable:$($axes -join '+')] `"$sn`" @ ($([int]($sr.X + $sr.Width/2)), $([int]($sr.Y + $sr.Height/2)))"
                }
              }
            } catch {}
          }
          $typeOk = ($tp -in $allowedTypes) -or ($query -and ($tp -in @('Text','Group','Custom')))
          if (-not $typeOk) { continue }
          $pats = Mkp-ControlPatternNames $c
          $hasIdentity = [bool]($name -or $aid -or $help)
          $isClickableUnlabeled = (-not $hasIdentity) -and (($tp -in $unlabeledOkTypes) -or [bool]$pats)
          if ($hasIdentity -or $isClickableUnlabeled) {
            if ($query -and ($tp.ToLower() -ne $query) -and ((Mkp-ScoreControl $c $query $wr) -lt 75)) { continue }
            $r = $c.Current.BoundingRectangle
            $minDim = if ($hasIdentity) { 2 } else { 14 }
            if (-not [double]::IsInfinity($r.X) -and $r.Width -gt $minDim -and $r.Height -gt $minDim) {
              $cx = [int]($r.X + $r.Width / 2)
              $cy = [int]($r.Y + $r.Height / 2)
              $disp = if ($name) { $name } else { '(unlabeled)' }
              $meta = ''
              if ($aid) { $meta += " [id=$aid]" }
              if ($help -and $help -ne $name) { $meta += " [help=$help]" }
              if ($pats) { $meta += " [patterns=$pats]" }
              $relStr = ''
              if ($hasWr) {
                $rx = [Math]::Round((($cx - $wr.X) / $wr.Width), 2)
                $ry = [Math]::Round((($cy - $wr.Y) / $wr.Height), 2)
                $relStr = " rel=($rx, $ry)"
              }
              $out += "[$tp] `"$disp`"$meta @ ($cx, $cy)$relStr"
              $cnt++
              if ($cnt -ge 55) { break }
            }
          }
        }
        if ($scrollHints.Count -gt 0) { $out += $scrollHints }
        if ($cnt -eq 0 -and $query) { $out += "No controls matched '$query'." }
        $resp.out = $out -join "`n"
      }
    } elseif ($op -eq 'ui_click') {
      $target = "$($req.target)".ToLower()
      $ctrl = "$($req.ctrl)".ToLower()
      $allowChrome = [bool]$req.allow_chrome
      $el = Mkp-ResolveWin $target "$($req.fg_hwnd)" "$($req.skip_pid)"
      $resp.ok = $true
      if ($null -eq $el) {
        $resp.out = 'NO_WIN'
      } else {
        $isBrowser = Mkp-IsBrowserWin $el
        $winTop = 0.0
        $wr = $null
        try {
          $wr = $el.Current.BoundingRectangle
          if (-not [double]::IsInfinity($wr.Top) -and -not [double]::IsNaN($wr.Top)) { $winTop = $wr.Top }
        } catch {}
        $all = $el.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $primaryTypes = @('Button','TabItem','MenuItem','Edit','Document','Hyperlink','ListItem','CheckBox','ComboBox','TreeItem','DataItem','Image','Thumb')
        $fallbackTypes = @('Text','Group','Custom')
        $best = $null
        $bestScore = -1
        $bestLen = 999999
        $bestFb = $null
        $bestFbScore = -1
        $bestFbLen = 999999
        foreach ($c in $all) {
          try { if ($c.Current.IsOffscreen) { continue } } catch {}
          $tp = $c.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
          $isPrimary = ($tp -in $primaryTypes)
          $isFb = (-not $isPrimary) -and ($tp -in $fallbackTypes)
          if (-not $isPrimary -and -not $isFb) { continue }
          $rawScore = Mkp-ScoreControl $c $ctrl $wr
          if ($rawScore -lt 75) { continue }
          $n = ''
          try { $n = "$($c.Current.Name)".Trim() } catch {}
          if (-not $n) { try { $n = "$($c.Current.AutomationId)".Trim() } catch {} }
          $firstLen = (("$n" -split "\r?\n")[0]).Trim().Length
          $adjScore = $rawScore
          $r = $c.Current.BoundingRectangle
          $hasRect = (-not [double]::IsInfinity($r.X) -and $r.Width -gt 2 -and $r.Height -gt 2)
          if ($isBrowser -and -not $allowChrome -and $hasRect) {
            if (($r.Y + $r.Height / 2.0) -ge ($winTop + 125)) { $adjScore += 15 }
          }
          if ($isPrimary) {
            if ($adjScore -gt $bestScore -or ($adjScore -eq $bestScore -and $firstLen -lt $bestLen)) {
              $best = $c
              $bestScore = $adjScore
              $bestLen = $firstLen
              if ($rawScore -ge 100 -and (-not $isBrowser -or $allowChrome -or $adjScore -ge 115)) { break }
            }
          } elseif ($hasRect) {
            if ($adjScore -gt $bestFbScore -or ($adjScore -eq $bestFbScore -and $firstLen -lt $bestFbLen)) {
              $bestFb = $c
              $bestFbScore = $adjScore
              $bestFbLen = $firstLen
            }
          }
        }
        if ($null -eq $best) { $best = $bestFb }
        $done = $false
        if ($null -ne $best) {
          $btp = $best.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
          $isTextInput = ($btp -in @('Edit','Document'))
          $resStr = Mkp-InvokeControl $best $isTextInput
          if ($resStr) {
            $resp.out = $resStr
            $done = $true
          }
        }
        if (-not $done) { $resp.out = 'NOT_FOUND' }
      }
    } elseif ($op -eq 'hit_test') {
      $pt = New-Object System.Windows.Point([double]$req.x, [double]$req.y)
      $hit = [System.Windows.Automation.AutomationElement]::FromPoint($pt)
      $name = ''; $tp = ''; $pid = 0; $winTitle = ''
      if ($null -ne $hit) {
        $name = "$($hit.Current.Name)".Trim()
        $tp = "$($hit.Current.ControlType.ProgrammaticName)" -replace 'ControlType\.', ''
        $pid = [int]$hit.Current.ProcessId
        $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
        $cur = $hit
        for ($step = 0; $step -lt 16; $step++) {
          if ($null -eq $cur) { break }
          $cn = "$($cur.Current.Name)".Trim()
          if (-not $name -and $step -le 4 -and $cn) { $name = $cn }
          $ctp = "$($cur.Current.ControlType.ProgrammaticName)"
          if ($ctp -eq 'ControlType.Window' -and $cn) { $winTitle = $cn; break }
          try { $cur = $walker.GetParent($cur) } catch { break }
        }
      }
      $resp.ok = $true
      $resp.out = (@{ name = $name; type = $tp; pid = $pid; window = $winTitle } | ConvertTo-Json -Compress)
    } elseif ($op -eq 'ocr_file') {
      $engine = Mkp-GetOcrEngine
      if ($null -eq $engine) { throw 'Windows OCR engine is unavailable for user profile languages.' }
      $imgPath = "$($req.path)"
      $stream = $null
      $bitmap = $null
      try {
        $file = Mkp-Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($imgPath)) ([Windows.Storage.StorageFile])
        $stream = Mkp-Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
        $decoder = Mkp-Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
        $bitmap = Mkp-Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
        $ocrRes = Mkp-Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
        $linesOut = @()
        foreach ($ln in @($ocrRes.Lines)) {
          $ws = @($ln.Words)
          if ($ws.Count -eq 0) { continue }
          $minX = 999999.0; $minY = 999999.0; $maxX = 0.0; $maxY = 0.0
          foreach ($w in $ws) {
            $r = $w.BoundingRect
            if ($r.X -lt $minX) { $minX = $r.X }
            if ($r.Y -lt $minY) { $minY = $r.Y }
            if (($r.X + $r.Width) -gt $maxX) { $maxX = $r.X + $r.Width }
            if (($r.Y + $r.Height) -gt $maxY) { $maxY = $r.Y + $r.Height }
          }
          $linesOut += [PSCustomObject]@{
            text = "$($ln.Text)"
            x1 = [int]$minX
            y1 = [int]$minY
            x2 = [int]$maxX
            y2 = [int]$maxY
            cx = [int](($minX + $maxX) / 2)
            cy = [int](($minY + $maxY) / 2)
          }
        }
        $resp.ok = $true
        if ($linesOut.Count -eq 0) {
          $resp.out = '[]'
        } elseif ($linesOut.Count -eq 1) {
          $resp.out = '[' + ($linesOut[0] | ConvertTo-Json -Compress) + ']'
        } else {
          $resp.out = ($linesOut | ConvertTo-Json -Compress)
        }
      } finally {
        if ($null -ne $bitmap) { try { $bitmap.Dispose() } catch {} }
        if ($null -ne $stream) { try { $stream.Dispose() } catch {} }
      }
    } elseif ($op -eq 'password_rects') {
      $focusedPwd = $false
      $focusedNoBounds = $false
      $rects = @()
      $seenKey = @{}
      try {
        $foc = [System.Windows.Automation.AutomationElement]::FocusedElement
        if ($null -ne $foc -and $foc.Current.IsPassword) {
          $focusedPwd = $true
          $r = $foc.Current.BoundingRectangle
          if ([double]::IsInfinity($r.X) -or [double]::IsNaN($r.X) -or $r.Width -lt 2 -or $r.Height -lt 2) {
            $focusedNoBounds = $true
          } else {
            $k = "$([int]$r.X),$([int]$r.Y),$([int]$r.Width),$([int]$r.Height)"
            $seenKey[$k] = $true
            $rects += ,@([int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height)
          }
        }
      } catch {}
      try {
        $fgHwnd = [int64]$req.fg_hwnd
        $winEl = $null
        if ($fgHwnd -ne 0) {
          $winEl = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$fgHwnd)
        }
        if ($null -ne $winEl) {
          $pwdCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::IsPasswordProperty, $true)
          $sw = [System.Diagnostics.Stopwatch]::StartNew()
          $found = $winEl.FindAll([System.Windows.Automation.TreeScope]::Descendants, $pwdCond)
          $cnt = 0
          foreach ($el in $found) {
            if ($cnt -ge 32 -or $sw.ElapsedMilliseconds -gt 180) { break }
            $cnt++
            try {
              if ($el.Current.IsOffscreen) { continue }
              $r = $el.Current.BoundingRectangle
              if (-not [double]::IsInfinity($r.X) -and -not [double]::IsNaN($r.X) -and $r.Width -ge 4 -and $r.Height -ge 4) {
                $k = "$([int]$r.X),$([int]$r.Y),$([int]$r.Width),$([int]$r.Height)"
                if (-not $seenKey.ContainsKey($k)) {
                  $seenKey[$k] = $true
                  $rects += ,@([int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height)
                }
              }
            } catch {}
          }
        }
      } catch {}
      $resp.ok = $true
      $resp.out = (@{ focused_password = $focusedPwd; focused_no_bounds = $focusedNoBounds; rects = $rects } | ConvertTo-Json -Compress -Depth 4)
    } elseif ($op -eq 'find_element_rect') {
      $target = "$($req.target)".Trim().ToLower()
      $winFilter = "$($req.window_title)".Trim().ToLower()
      $fgHwnd = [int64]$req.fg_hwnd
      $skipPid = [int]$req.skip_pid
      $winEl = $null
      $root = [System.Windows.Automation.AutomationElement]::RootElement
      $winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
      if ($winFilter) {
        foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {
          if ($skipPid -gt 0 -and $w.Current.ProcessId -eq $skipPid) { continue }
          if ($w.Current.Name -and $w.Current.Name.ToLower().Contains($winFilter)) { $winEl = $w; break }
        }
      } elseif ($fgHwnd -ne 0) {
        try { $winEl = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$fgHwnd) } catch {}
      }
      $foundObj = @{ found = $false; x = 0; y = 0; w = 0; h = 0; name = '' }
      if ($null -ne $winEl -and $target) {
        $best = $null; $bestScore = -1; $bestLen = 999999
        $wr = $null
        try { $wr = $winEl.Current.BoundingRectangle } catch {}
        $all = $winEl.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $checked = 0
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        foreach ($el in $all) {
          if ($checked -ge 3500 -or $sw.ElapsedMilliseconds -gt 1500) { break }
          $checked++
          try {
            if ($el.Current.IsOffscreen) { continue }
            $score = Mkp-ScoreControl $el $target $wr
            if ($score -lt 75) { continue }
            $n = "$($el.Current.Name)".Trim()
            if (-not $n) { $n = "$($el.Current.AutomationId)".Trim() }
            $firstLen = (("$n" -split "\r?\n")[0]).Trim().Length
            if ($score -gt $bestScore -or ($score -eq $bestScore -and $firstLen -lt $bestLen)) {
              $r = $el.Current.BoundingRectangle
              if (-not [double]::IsInfinity($r.X) -and $r.Width -ge 4 -and $r.Height -ge 4) {
                $bestScore = $score
                $bestLen = $firstLen
                $best = $el
                if ($score -ge 100) { break }
              }
            }
          } catch {}
        }
        if ($null -ne $best) {
          $r = $best.Current.BoundingRectangle
          $bn = "$($best.Current.Name)".Trim()
          if (-not $bn) { $bn = "$($best.Current.AutomationId)".Trim() }
          $foundObj = @{ found = $true; x = [int]$r.X; y = [int]$r.Y; w = [int]$r.Width; h = [int]$r.Height; name = $bn }
        }
      }
      $resp.ok = $true
      $resp.out = ($foundObj | ConvertTo-Json -Compress)
    } elseif ($op -eq 'invoke_only') {
      $target = "$($req.target)".Trim().ToLower()
      $winFilter = "$($req.window_title)".Trim().ToLower()
      $fgHwnd = [int64]$req.fg_hwnd
      $skipPid = [int]$req.skip_pid
      $winEl = $null
      $root = [System.Windows.Automation.AutomationElement]::RootElement
      $winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
      if ($winFilter) {
        foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {
          if ($skipPid -gt 0 -and $w.Current.ProcessId -eq $skipPid) { continue }
          if ($w.Current.Name -and $w.Current.Name.ToLower().Contains($winFilter)) { $winEl = $w; break }
        }
      } elseif ($fgHwnd -ne 0) {
        try { $winEl = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$fgHwnd) } catch {}
      }
      $invoked = ''
      if ($null -ne $winEl -and $target) {
        $all = $winEl.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $wr = $null
        try { $wr = $winEl.Current.BoundingRectangle } catch {}
        $best = $null; $bestScore = -1; $bestLen = 999999
        $checked = 0
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        foreach ($el in $all) {
          if ($checked -ge 3500 -or $sw.ElapsedMilliseconds -gt 1500) { break }
          $checked++
          try {
            $score = Mkp-ScoreControl $el $target $wr
            if ($score -lt 75) { continue }
            $n = "$($el.Current.Name)".Trim()
            if (-not $n) { $n = "$($el.Current.AutomationId)".Trim() }
            $firstLen = (("$n" -split "\r?\n")[0]).Trim().Length
            if ($score -gt $bestScore -or ($score -eq $bestScore -and $firstLen -lt $bestLen)) {
              $bestScore = $score; $bestLen = $firstLen; $best = $el
              if ($score -ge 100) { break }
            }
          } catch {}
        }
        if ($null -ne $best) {
          $bn = "$($best.Current.Name)".Trim()
          if (-not $bn) { try { $bn = "id:$($best.Current.AutomationId)" } catch {} }
          $p = $null
          if ($best.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) {
            $p.Invoke(); $invoked = "INVOKED|$bn"
          } elseif ($best.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) {
            $p.Select(); $invoked = "SELECTED|$bn"
          } elseif ($best.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$p)) {
            $p.Toggle(); $invoked = "TOGGLED|$bn"
          } elseif ($best.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) {
            $p.Expand(); $invoked = "EXPANDED|$bn"
          } else {
            $invoked = "NO_PATTERN|$bn"
          }
        }
      }
      $resp.ok = $true
      $resp.out = if ($invoked) { $invoked } else { 'NOT_FOUND' }
    } elseif ($op -eq 'focused_element') {
      $resp.ok = $true
      $resp.out = (Mkp-ReadFocusedElement | ConvertTo-Json -Compress)
    } elseif ($op -eq 'focus_field') {
      $target = "$($req.target)".ToLower()
      $allowAddr = [bool]$req.allow_address_bar
      $aliases = @()
      foreach ($a in @($req.aliases)) {
        $as = "$a".Trim()
        if ($as) { $aliases += $as }
      }
      $el = Mkp-ResolveWin $target "$($req.fg_hwnd)" "$($req.skip_pid)"
      $resp.ok = $true
      if ($null -eq $el -or $aliases.Count -eq 0) {
        $resp.out = if ($null -eq $el) { 'NO_WIN' } else { 'NOT_FOUND' }
      } else {
        $isBrowser = Mkp-IsBrowserWin $el
        $winTop = 0.0
        try {
          $wr = $el.Current.BoundingRectangle
          if (-not [double]::IsInfinity($wr.Top) -and -not [double]::IsNaN($wr.Top)) { $winTop = $wr.Top }
        } catch {}
        $searchRoot = $el
        if ($isBrowser -and -not $allowAddr) {
          $docEl = Mkp-GetPrimaryDoc $el
          if ($null -ne $docEl) { $searchRoot = $docEl }
        }
        $all = $searchRoot.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $editTypes = @('Edit','ComboBox','Document')
        $openerTypes = @('Text','Group','Custom','Button')
        $bestEdit = $null; $bestEditScore = -1; $bestEditLen = 999999
        $bestOpen = $null; $bestOpenScore = -1; $bestOpenLen = 999999
        foreach ($c in $all) {
          try { if ($c.Current.IsOffscreen) { continue } } catch {}
          $n = "$($c.Current.Name)".Trim()
          if (-not $n) { continue }
          $tp = $c.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
          $isEdit = ($tp -in $editTypes)
          $isOpener = (-not $isEdit) -and ($tp -in $openerTypes)
          if (-not $isEdit -and -not $isOpener) { continue }
          $r = $c.Current.BoundingRectangle
          if ([double]::IsInfinity($r.X) -or [double]::IsNaN($r.X) -or $r.Width -le 4 -or $r.Height -le 4) { continue }
          $cy = [int]($r.Y + $r.Height / 2)
          $firstLine = (("$n" -split "\r?\n")[0]).Trim()
          $firstLow = $firstLine.ToLower()
          if ($isBrowser -and -not $allowAddr) {
            if ($cy -lt ($winTop + 120)) { continue }
            if ($firstLow -match 'address and search bar|address bar|omnibox') { continue }
          }
          if ($isEdit) {
            $vp = $null
            try {
              if ($c.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) {
                if ($vp.Current.IsReadOnly) { continue }
              }
            } catch {}
          }
          $maxAliasScore = 0
          for ($ai = 0; $ai -lt $aliases.Count; $ai++) {
            $sc = Mkp-ScoreUiaMatch $n $aliases[$ai]
            if ($sc -gt $maxAliasScore) { $maxAliasScore = $sc }
          }
          if ($isEdit -and $maxAliasScore -ge 75) {
            if ($maxAliasScore -gt $bestEditScore -or ($maxAliasScore -eq $bestEditScore -and $firstLine.Length -lt $bestEditLen)) {
              $bestEdit = $c; $bestEditScore = $maxAliasScore; $bestEditLen = $firstLine.Length
            }
          } elseif ($isOpener -and $maxAliasScore -ge 88 -and $cy -ge ($winTop + 125)) {
            if ($maxAliasScore -gt $bestOpenScore -or ($maxAliasScore -eq $bestOpenScore -and $firstLine.Length -lt $bestOpenLen)) {
              $bestOpen = $c; $bestOpenScore = $maxAliasScore; $bestOpenLen = $firstLine.Length
            }
          }
        }
        $winner = if ($null -ne $bestEdit) { $bestEdit } else { $bestOpen }
        if ($null -ne $winner) {
          $wtp = $winner.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
          $wn = (("$($winner.Current.Name)" -split "\r?\n")[0]).Trim()
          if ($wtp -in $editTypes) {
            try { $winner.SetFocus() } catch {}
          }
          $r = $winner.Current.BoundingRectangle
          $cx = [int]($r.X + $r.Width / 2)
          $cy = [int]($r.Y + $r.Height / 2)
          $resp.out = "CLICK|$cx|$cy|$wtp|$wn"
        } else {
          $resp.out = 'NOT_FOUND'
        }
      }
    } elseif ($op -eq 'warmup') {
      $null = Mkp-GetOcrEngine
      $resp.ok = $true
      $resp.out = 'ready'
    }
  } catch {
    $resp.ok = $false
    $resp.out = "$($_.Exception.Message)"
  }
  [Console]::Out.WriteLine(($resp | ConvertTo-Json -Compress))
  [Console]::Out.Flush()
}
"#;
        let script_path = std::env::temp_dir().join(format!(
            "miko_warm_uia_worker_{}.ps1",
            std::process::id()
        ));
        fs::write(&script_path, loop_script.as_bytes())
            .map_err(|e| format!("Warm UIA script write failed: {}", e))?;
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
        let mut child = cmd.spawn().map_err(|e| format!("Warm UIA spawn failed: {}", e))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Warm UIA stdin unavailable".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Warm UIA stdout unavailable".to_string())?;

        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let trimmed = line.trim().to_string();
                        if !trimmed.is_empty() && tx.send(trimmed).is_err() {
                            break;
                        }
                    }
                }
            }
        });

        Ok(Self {
            child,
            stdin,
            rx,
            script_path,
        })
    }

    fn call(&mut self, req: &Value) -> Result<String, String> {
        let mut line = req.to_string();
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("Warm UIA write failed: {}", e))?;

        let raw = self
            .rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|e| format!("Warm UIA timeout/EOF: {}", e))?;
        let val: Value =
            serde_json::from_str(&raw).map_err(|e| format!("Warm UIA JSON error: {}", e))?;
        if val["ok"].as_bool().unwrap_or(false) {
            Ok(val["out"].as_str().unwrap_or("").to_string())
        } else {
            Err(val["out"].as_str().unwrap_or("Warm UIA error").to_string())
        }
    }
}

fn run_warm_uia(req: Value) -> Result<String, String> {
    static WORKER: OnceLock<Mutex<Option<WarmUiaWorker>>> = OnceLock::new();
    let mutex = WORKER.get_or_init(|| Mutex::new(None));
    let mut guard = mutex
        .lock()
        .map_err(|_| "Warm UIA mutex poisoned".to_string())?;

    if guard.is_none() {
        *guard = Some(WarmUiaWorker::spawn()?);
    }

    let res = match guard.as_mut() {
        Some(w) => w.call(&req),
        None => Err("Warm UIA worker missing".to_string()),
    };

    if res.is_err() {
        if let Some(mut old) = guard.take() {
            let _ = old.child.kill();
            let _ = old.child.wait();
        }
    }
    res
}

/// Spawns and warms the persistent UIA + WinRT OCR PowerShell worker in a background thread at app startup.
pub fn prewarm_worker() {
    let _ = std::thread::Builder::new()
        .name("miko-uia-prewarm".to_string())
        .spawn(|| {
            let _ = run_warm_uia(json!({"op": "warmup"}));
        });
}

/// Lists open tabs across running desktop browsers using Windows UI Automation.
pub fn list_browser_tabs(browser_hint: Option<&str>) -> String {
    if let Ok(out) = run_warm_uia(json!({
        "op": "list_tabs",
        "hint": browser_hint.unwrap_or("")
    })) {
        return out;
    }
    let script = r#"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::RootElement
$winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
$tabCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::TabItem)
$hint = "$env:MIKO_HINT".ToLower()
$wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)
$out = @()
foreach ($w in $wins) {
  $wt = $w.Current.Name
  if (-not $wt) { continue }
  $wtLow = $wt.ToLower()
  $isBrowser = ($wtLow -match 'edge|chrome|brave|firefox|opera|vivaldi')
  if ($hint -and ($wtLow -notlike "*$hint*")) { continue }
  if (-not $hint -and -not $isBrowser) { continue }
  $tabs = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, $tabCond)
  if ($tabs.Count -gt 0) {
    $out += "Window [PID $($w.Current.ProcessId)]: $wt"
    $i = 1
    foreach ($t in $tabs) {
      $n = $t.Current.Name
      if ($n) {
        $sel = ''
        try {
          $pat = $t.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
          if ($pat.Current.IsSelected) { $sel = ' (Active)' }
        } catch {}
        $out += "  [$i] $n$sel"
        $i++
        if ($i -gt 40) { break }
      }
    }
  }
}
if ($out.Count -eq 0) { 'No open browser tabs found via UI Automation.' } else { $out -join "`n" }
"#;
    run_ps_hidden_with_env(script, &[("MIKO_HINT", browser_hint.unwrap_or(""))])
        .unwrap_or_else(|e| format!("Failed to list browser tabs: {}", e))
}

enum SwitchTabOutcome {
    Selected { hwnd: isize, tab_name: String },
    Multiple(String),
}

fn switch_browser_tab_inner(title_contains: &str) -> Result<SwitchTabOutcome, String> {
    let needle = title_contains.trim();
    if needle.is_empty() {
        return Err("Provide a non-empty tab title or keyword to switch to.".to_string());
    }
    let script = r#"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::RootElement
$winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
$tabCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::TabItem)
$needle = "$env:MIKO_NEEDLE".ToLower()
$wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)
$matches = @()
foreach ($w in $wins) {
  $wt = $w.Current.Name
  if (-not $wt) { continue }
  $wtLow = $wt.ToLower()
  if ($wtLow -notmatch 'edge|chrome|brave|firefox|opera|vivaldi') { continue }
  $tabs = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, $tabCond)
  foreach ($t in $tabs) {
    $n = $t.Current.Name
    if ($n -and $n.ToLower().Contains($needle)) {
      $matches += [PSCustomObject]@{ Tab = $t; Win = $w; Name = $n }
    }
  }
}
if ($matches.Count -eq 0) { Write-Output 'NOT_FOUND'; exit 0 }
$exact = $matches | Where-Object { $_.Name.ToLower() -eq $needle } | Select-Object -First 1
if (-not $exact -and $matches.Count -eq 1) { $exact = $matches[0] }
if ($exact) {
  try {
    $pat = $exact.Tab.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
    $pat.Select()
  } catch {}
  $hwnd = [IntPtr]$exact.Win.Current.NativeWindowHandle
  Write-Output "SELECTED|$($hwnd.ToInt64())|$($exact.Name)"
  exit 0
}
$i = 1
$lines = @("MULTIPLE")
foreach ($m in ($matches | Select-Object -First 15)) {
  $lines += "  [$i] $($m.Name)"
  $i++
}
$lines -join "`n"
"#;
    let res = match run_warm_uia(json!({
        "op": "switch_tab",
        "needle": needle
    })) {
        Ok(out) => out,
        Err(_) => run_ps_hidden_with_env(script, &[("MIKO_NEEDLE", needle)])?,
    };
    if let Some(rest) = res.strip_prefix("SELECTED|") {
        let mut parts = rest.splitn(2, '|');
        if let (Some(hwnd_str), Some(tab_name)) = (parts.next(), parts.next()) {
            let hwnd_val = hwnd_str.trim().parse::<isize>().unwrap_or(0);
            let _ = bring_hwnd_to_foreground(hwnd_val as HWND);
            return Ok(SwitchTabOutcome::Selected {
                hwnd: hwnd_val,
                tab_name: tab_name.to_string(),
            });
        }
    }
    if let Some(rest) = res.strip_prefix("MULTIPLE\n") {
        return Ok(SwitchTabOutcome::Multiple(format!(
            "Multiple open browser tabs match '{}':\n{}\nAsk the user which tab to switch to.",
            title_contains, rest
        )));
    }
    Err(format!("No open browser tab matched '{}'.", title_contains))
}

/// Switches to an open browser tab matching `title_contains` using Windows UI Automation.
/// If multiple tabs match and none is an exact title match, returns the numbered matches so the user can clarify.
pub fn switch_browser_tab(title_contains: &str) -> Result<String, String> {
    match switch_browser_tab_inner(title_contains)? {
        SwitchTabOutcome::Selected { hwnd, tab_name } => {
            if unsafe { GetForegroundWindow() as isize == hwnd } {
                Ok(format!("Switched to browser tab '{}'.", tab_name))
            } else {
                Ok(format!(
                    "Selected browser tab '{}', though Windows kept the current window focused.",
                    tab_name
                ))
            }
        }
        SwitchTabOutcome::Multiple(msg) => Ok(msg),
    }
}

/// Navigates an already-open browser tab matching `title_contains` to `url` in-place (without opening a duplicate tab).
pub fn navigate_browser_tab(title_contains: &str, url: &str) -> Result<String, String> {
    let target_url = url.trim();
    if target_url.is_empty() {
        return Err("Provide a non-empty URL to navigate to.".to_string());
    }
    let hwnd = match switch_browser_tab_inner(title_contains)? {
        SwitchTabOutcome::Selected { hwnd, .. } => hwnd,
        SwitchTabOutcome::Multiple(msg) => return Ok(msg),
    };
    if !bring_hwnd_to_foreground(hwnd as HWND)
        || unsafe { GetForegroundWindow() as isize != hwnd }
    {
        return Err("Browser window did not receive keyboard focus; aborted navigation to avoid pasting into the wrong window.".to_string());
    }
    wait_ms(120);
    press_hotkey(&["ctrl".to_string(), "l".to_string()])?;
    std::thread::sleep(Duration::from_millis(80));
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {}", e))?;
    let prev_clip = cb.get_text().ok();
    cb.set_text(target_url.to_string())
        .map_err(|e| format!("Clipboard set failed: {}", e))?;
    press_hotkey(&["ctrl".to_string(), "v".to_string()])?;
    std::thread::sleep(Duration::from_millis(50));
    press_hotkey(&["enter".to_string()])?;
    std::thread::sleep(Duration::from_millis(120));
    if let Some(prev) = prev_clip {
        let _ = cb.set_text(prev);
    }
    Ok(format!("Navigated existing '{}' tab to {}.", title_contains, target_url))
}

/// Closes an open browser tab matching `title_contains` (or the active browser tab when empty / `"active"` / `"__active__"`).
/// Uses zero-focus UIA Close-button Invoke first, falling back to foreground activation + Ctrl+W if needed.
pub fn close_browser_tab(title_contains: &str) -> Result<String, String> {
    let needle = title_contains.trim();
    let fg_hwnd = unsafe { GetForegroundWindow() as isize };
    if let Ok(res) = run_warm_uia(json!({
        "op": "close_tab",
        "needle": needle,
        "fg_hwnd": fg_hwnd
    })) {
        if let Some(rest) = res.strip_prefix("CLOSED|") {
            let mut parts = rest.splitn(2, '|');
            let _hwnd = parts.next();
            let tab_name = parts.next().unwrap_or(needle).trim();
            return Ok(format!("Closed browser tab '{}'.", tab_name));
        }
        if let Some(rest) = res.strip_prefix("CLICK_CLOSE|") {
            let mut parts = rest.splitn(4, '|');
            if let (Some(xs), Some(ys), Some(hs), Some(tab_name)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            {
                if let (Ok(cx), Ok(cy), Ok(hwnd_val)) = (
                    xs.trim().parse::<i32>(),
                    ys.trim().parse::<i32>(),
                    hs.trim().parse::<isize>(),
                ) {
                    if hwnd_val != 0 {
                        let _ = bring_hwnd_to_foreground(hwnd_val as HWND);
                        wait_ms(80);
                    }
                    let _ = mouse_click(cx, cy, "left", 0, 0)?;
                    return Ok(format!("Closed browser tab '{}'.", tab_name.trim()));
                }
            }
        }
        if let Some(rest) = res.strip_prefix("NEED_HOTKEY|") {
            let mut parts = rest.splitn(2, '|');
            let hwnd_val = parts.next().and_then(|s| s.trim().parse::<isize>().ok()).unwrap_or(0);
            let tab_name = parts.next().unwrap_or(needle).trim();
            if hwnd_val == 0
                || !bring_hwnd_to_foreground(hwnd_val as HWND)
                || unsafe { GetForegroundWindow() as isize != hwnd_val }
            {
                return Err("Error: Browser window did not receive keyboard focus; aborted closing tab to avoid closing the wrong window.".to_string());
            }
            wait_ms(90);
            press_hotkey(&["ctrl".to_string(), "w".to_string()])?;
            return Ok(format!("Closed browser tab '{}'.", tab_name));
        }
        if let Some(rest) = res.strip_prefix("MULTIPLE\n") {
            return Ok(format!(
                "Multiple open browser tabs match '{}':\n{}\nAsk the user which tab to close.",
                title_contains, rest
            ));
        }
        if res.trim() == "NOT_FOUND" {
            return Err(format!("Error: No open browser tab matched '{}'.", title_contains));
        }
    }

    // Fallback if warm UIA worker was unavailable
    let hwnd = match switch_browser_tab_inner(needle)? {
        SwitchTabOutcome::Selected { hwnd, .. } => hwnd,
        SwitchTabOutcome::Multiple(msg) => return Ok(msg),
    };
    if !bring_hwnd_to_foreground(hwnd as HWND)
        || unsafe { GetForegroundWindow() as isize != hwnd }
    {
        return Err("Error: Browser window did not receive keyboard focus; aborted closing tab to avoid closing the wrong window.".to_string());
    }
    wait_ms(90);
    press_hotkey(&["ctrl".to_string(), "w".to_string()])?;
    Ok(format!("Closed browser tab matching '{}'.", title_contains))
}

fn has_browser_tab_matching(needle: &str) -> bool {
    let n = needle.trim().to_ascii_lowercase();
    if n.is_empty() {
        return false;
    }
    list_browser_tabs(None).to_ascii_lowercase().contains(&n)
}

fn is_youtube_music_app_open() -> Option<WindowInfo> {
    find_window_by_title("youtube music")
}

/// Inspects interactive UI controls in a window (defaults to last active non-MIKO window if `window_title` is empty).
/// When `query` is provided, filters controls whose name or type matches `query` before applying the result limit.
/// When `dom_only` is true in a browser, narrows inspection to the web page `Document` (`RootWebArea`) and includes scrollable regions.
pub fn ui_inspect(window_title: Option<&str>, query: Option<&str>, dom_only: bool) -> String {
    let target = window_title.unwrap_or("").trim();
    let q = query.unwrap_or("").trim();
    let fg_hwnd = non_miko_foreground_hwnd().to_string();
    let skip_pid = std::process::id().to_string();
    let dom_flag = if dom_only { "1" } else { "0" };
    let script = r#"
try {
  Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class MikoDpi { [DllImport("user32.dll")] public static extern IntPtr SetProcessDpiAwarenessContext(IntPtr value); }'
  [void][MikoDpi]::SetProcessDpiAwarenessContext([IntPtr](-4))
} catch {}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$target = "$env:MIKO_TARGET".ToLower()
$query = "$env:MIKO_QUERY".ToLower()
$domOnly = ("$env:MIKO_DOM_ONLY" -eq '1')
$skipVal = [int]0
[void][int]::TryParse("$env:MIKO_SKIP_PID", [ref]$skipVal)
$el = $null
$root = [System.Windows.Automation.AutomationElement]::RootElement
$winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
if ($target) {
  $allowMiko = $target.Contains('miko')
  foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {
    if ($skipVal -gt 0 -and -not $allowMiko -and $w.Current.ProcessId -eq $skipVal) { continue }
    if ($w.Current.Name -and $w.Current.Name.ToLower().Contains($target)) { $el = $w; break }
  }
} else {
  $fgVal = [int64]0
  [void][int64]::TryParse("$env:MIKO_FG_HWND", [ref]$fgVal)
  if ($fgVal -ne 0) {
    try {
      $cand = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$fgVal)
      if ($null -ne $cand -and $cand.Current.Name -and ($skipVal -le 0 -or $cand.Current.ProcessId -ne $skipVal)) { $el = $cand }
    } catch {}
  }
  if ($null -eq $el) {
    foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {
      $wn = $w.Current.Name
      if (-not $wn -or $wn -eq 'Program Manager') { continue }
      if ($skipVal -gt 0 -and $w.Current.ProcessId -eq $skipVal) { continue }
      $el = $w; break
    }
  }
}
if ($null -eq $el) { 'Target window not found.'; exit 0 }
$searchRoot = $el
$domNote = ''
if ($domOnly) {
  $docCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Document)
  $docs = $el.FindAll([System.Windows.Automation.TreeScope]::Descendants, $docCond)
  foreach ($d in $docs) {
    $dr = $d.Current.BoundingRectangle
    if (-not [double]::IsInfinity($dr.X) -and $dr.Width -gt 100 -and $dr.Height -gt 100) {
      $searchRoot = $d
      $domNote = ' (DOM mode: web page content only)'
      break
    }
  }
}
$out = @("Window [PID $($el.Current.ProcessId)]: $($el.Current.Name)$domNote")
$all = $searchRoot.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$allowedTypes = @('Button','Edit','MenuItem','ListItem','TabItem','Hyperlink','ComboBox','CheckBox','RadioButton','Slider','TreeItem','DataItem','Document')
$cnt = 0
foreach ($c in $all) {
  $name = $c.Current.Name
  $tp = $c.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
  $typeOk = ($tp -in $allowedTypes) -or ($query -and ($tp -in @('Text','Group','Custom')))
  if ($name -and $typeOk) {
    if ($query -and (-not $name.ToLower().Contains($query)) -and (-not $tp.ToLower().Contains($query))) { continue }
    $r = $c.Current.BoundingRectangle
    if (-not [double]::IsInfinity($r.X) -and $r.Width -gt 2 -and $r.Height -gt 2) {
      $cx = [int]($r.X + $r.Width / 2)
      $cy = [int]($r.Y + $r.Height / 2)
      $out += "[$tp] `"$name`" @ ($cx, $cy)"
      $cnt++
      if ($cnt -ge 45) { break }
    }
  }
}
if ($cnt -eq 0 -and $query) { $out += "No controls matched '$query'." }
$out -join "`n"
"#;
    if let Ok(out) = run_warm_uia(json!({
        "op": "ui_inspect",
        "target": target,
        "query": q,
        "dom_only": dom_only,
        "fg_hwnd": fg_hwnd,
        "skip_pid": skip_pid
    })) {
        return out;
    }
    run_ps_hidden_with_env(
        script,
        &[
            ("MIKO_TARGET", target),
            ("MIKO_QUERY", q),
            ("MIKO_DOM_ONLY", dom_flag),
            ("MIKO_FG_HWND", &fg_hwnd),
            ("MIKO_SKIP_PID", &skip_pid),
        ],
    )
    .unwrap_or_else(|e| format!("UI inspection failed: {}", e))
}

/// Polls natively in a single tool call until a window, visible OCR text, or UIA control appears (or times out / aborts).
pub fn wait_for_ui(
    kind: &str,
    target: &str,
    window_title: Option<&str>,
    timeout_ms: u64,
    abort: &AtomicBool,
) -> Result<String, String> {
    let needle = target.trim();
    if needle.is_empty() {
        return Err("Provide a non-empty target to wait for.".to_string());
    }
    let k = kind.trim().to_ascii_lowercase();
    if !matches!(k.as_str(), "window" | "text" | "control") {
        return Err(format!("Unsupported wait_for_ui kind '{}'. Use 'window', 'text', or 'control'.", kind));
    }
    let budget = Duration::from_millis(timeout_ms.clamp(500, 15_000));
    let started = Instant::now();

    loop {
        if abort.load(Ordering::SeqCst) || is_panic_triggered() {
            abort.store(true, Ordering::SeqCst);
            return Err("Wait stopped by user.".to_string());
        }
        let elapsed = started.elapsed().as_millis();
        match k.as_str() {
            "window" => {
                if let Some(w) = find_window_by_title(needle) {
                    return Ok(format!(
                        "Window '{}' appeared (PID {}) after {}ms.",
                        w.title, w.pid, elapsed
                    ));
                }
            }
            "text" => {
                if let Ok(res) = find_text_on_screen(needle, None) {
                    if !res.to_ascii_lowercase().starts_with("no visible text") {
                        return Ok(format!(
                            "Text '{}' appeared on screen after {}ms:\n{}",
                            needle, elapsed, res
                        ));
                    }
                }
            }
            "control" => {
                let out = ui_inspect(window_title, Some(needle), false);
                if out.lines().any(|l| l.trim_start().starts_with('[')) {
                    return Ok(format!(
                        "Control '{}' appeared after {}ms:\n{}",
                        needle, elapsed, out
                    ));
                }
            }
            _ => unreachable!(),
        }

        if started.elapsed() >= budget {
            return Err(format!(
                "Timed out after {}ms waiting for {} '{}'.",
                budget.as_millis(),
                k,
                needle
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Clicks or invokes a named control inside the specified (or last active non-MIKO) window via Windows UI Automation.
pub fn ui_click(window_title: Option<&str>, control_name: &str) -> Result<String, String> {
    if let Some(wt) = window_title.filter(|s| !s.trim().is_empty()) {
        let _ = focus_window(wt);
        wait_ms(150);
    }
    let target = window_title.unwrap_or("").trim();
    let ctrl = control_name.trim();
    if ctrl.is_empty() {
        return Err("Provide a non-empty control_name.".to_string());
    }
    let fg_hwnd = non_miko_foreground_hwnd().to_string();
    let skip_pid = std::process::id().to_string();
    let script = r#"
try {
  Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class MikoDpi { [DllImport("user32.dll")] public static extern IntPtr SetProcessDpiAwarenessContext(IntPtr value); }'
  [void][MikoDpi]::SetProcessDpiAwarenessContext([IntPtr](-4))
} catch {}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$target = "$env:MIKO_TARGET".ToLower()
$ctrl = "$env:MIKO_CTRL".ToLower()
$skipVal = [int]0
[void][int]::TryParse("$env:MIKO_SKIP_PID", [ref]$skipVal)
$el = $null
$root = [System.Windows.Automation.AutomationElement]::RootElement
$winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
if ($target) {
  $allowMiko = $target.Contains('miko')
  foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {
    if ($skipVal -gt 0 -and -not $allowMiko -and $w.Current.ProcessId -eq $skipVal) { continue }
    if ($w.Current.Name -and $w.Current.Name.ToLower().Contains($target)) { $el = $w; break }
  }
} else {
  $fgVal = [int64]0
  [void][int64]::TryParse("$env:MIKO_FG_HWND", [ref]$fgVal)
  if ($fgVal -ne 0) {
    try {
      $cand = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$fgVal)
      if ($null -ne $cand -and $cand.Current.Name -and ($skipVal -le 0 -or $cand.Current.ProcessId -ne $skipVal)) { $el = $cand }
    } catch {}
  }
  if ($null -eq $el) {
    foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {
      $wn = $w.Current.Name
      if (-not $wn -or $wn -eq 'Program Manager') { continue }
      if ($skipVal -gt 0 -and $w.Current.ProcessId -eq $skipVal) { continue }
      $el = $w; break
    }
  }
}
if ($null -eq $el) { Write-Output 'NO_WIN'; exit 0 }
$all = $el.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$primaryTypes = @('Button','TabItem','MenuItem','Edit','Hyperlink','ListItem','CheckBox','ComboBox','TreeItem','DataItem')
$fallbackTypes = @('Text','Group','Custom')
$escaped = [regex]::Escape($ctrl)
$best = $null
$bestScore = 99
$bestFb = $null
$bestFbScore = 99
foreach ($c in $all) {
  $n = $c.Current.Name
  if (-not $n) { continue }
  $tp = $c.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
  $isPrimary = ($tp -in $primaryTypes)
  $isFb = (-not $isPrimary) -and ($tp -in $fallbackTypes)
  if (-not $isPrimary -and -not $isFb) { continue }
  $firstLine = (("$n" -split "\r?\n")[0]).Trim()
  $nLow = ([regex]::Replace($firstLine.ToLower(), '\s+', ' ')).Trim()
  $score = 99
  if ($nLow -eq $ctrl) { $score = 0 }
  elseif ($nLow.StartsWith($ctrl) -and ($nLow.Length -eq $ctrl.Length -or $nLow[$ctrl.Length] -notmatch '[a-z0-9]') -and $nLow.Length -le 48) { $score = 1 }
  elseif ($nLow -match "(^|\b)$escaped(\b|$)" -and -not ($ctrl.Length -le 3 -and $nLow.Length -gt 24) -and ($ctrl.Length / [double][Math]::Max(1, $nLow.Length)) -ge 0.25) { $score = 2 }
  elseif ($ctrl.Length -ge 4 -and $nLow.Contains($ctrl) -and ($ctrl.Length / [double][Math]::Max(1, $nLow.Length)) -ge 0.30) { $score = 3 }
  if ($score -ge 99) { continue }
  if ($isPrimary) {
    if ($score -lt $bestScore) {
      $best = $c
      $bestScore = $score
      if ($score -eq 0) { break }
    }
  } else {
    $r = $c.Current.BoundingRectangle
    if (-not [double]::IsInfinity($r.X) -and $r.Width -gt 2 -and $r.Height -gt 2) {
      if ($score -lt $bestFbScore) {
        $bestFb = $c
        $bestFbScore = $score
      }
    }
  }
}
if ($null -eq $best) { $best = $bestFb }
if ($null -ne $best) {
  $n = $best.Current.Name
  try {
    $inv = $best.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $inv.Invoke()
    Write-Output "INVOKED|$n"
    exit 0
  } catch {}
  try {
    $sel = $best.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
    $sel.Select()
    Write-Output "INVOKED|$n"
    exit 0
  } catch {}
  $r = $best.Current.BoundingRectangle
  if (-not [double]::IsInfinity($r.X) -and $r.Width -gt 2 -and $r.Height -gt 2) {
    $cx = [int]($r.X + $r.Width / 2)
    $cy = [int]($r.Y + $r.Height / 2)
    Write-Output "CLICK|$cx|$cy|$n"
    exit 0
  }
}
Write-Output 'NOT_FOUND'
"#;
    let allow_chrome = is_browser_chrome_query(ctrl);
    let (_, fg_title_now) = foreground_pid_and_title();
    let eff_win_key = if target.is_empty() { fg_title_now.as_str() } else { target };
    let cached_ctrl = lookup_verified_uia_target(eff_win_key, ctrl);
    if let Some(ref cached) = cached_ctrl {
        if !cached.eq_ignore_ascii_case(ctrl) {
            if let Ok(cached_res) = run_warm_uia(json!({
                "op": "ui_click",
                "target": target,
                "ctrl": cached,
                "allow_chrome": allow_chrome,
                "fg_hwnd": fg_hwnd,
                "skip_pid": skip_pid
            })) {
                if let Some(rest) = cached_res.strip_prefix("INVOKED|") {
                    let parts: Vec<&str> = rest.splitn(2, '|').collect();
                    if parts.len() == 2 && matches!(parts[0], "Invoke" | "Select" | "Toggle" | "ExpandCollapse") {
                        return Ok(format!("Invoked verified UI control '{}' via UIA {} pattern.", parts[1], parts[0]));
                    }
                    return Ok(format!("Invoked verified UI control '{}'.", rest));
                }
                if let Some(rest) = cached_res.strip_prefix("CLICK|") {
                    let parts: Vec<&str> = rest.splitn(3, '|').collect();
                    if parts.len() == 3 {
                        let cx = parts[0].parse::<i32>().unwrap_or(0);
                        let cy = parts[1].parse::<i32>().unwrap_or(0);
                        let click_msg = mouse_click_with_context(cx, cy, "left", 0, 0, None, Some(parts[2]))?;
                        return Ok(format!("Clicked verified UI control '{}' -> {}", parts[2], click_msg));
                    }
                }
                evict_verified_uia_target(eff_win_key, ctrl);
            }
        }
    }
    let res = match run_warm_uia(json!({
        "op": "ui_click",
        "target": target,
        "ctrl": ctrl,
        "allow_chrome": allow_chrome,
        "fg_hwnd": fg_hwnd,
        "skip_pid": skip_pid
    })) {
        Ok(out) => out,
        Err(_) => run_ps_hidden_with_env(
            script,
            &[
                ("MIKO_TARGET", target),
                ("MIKO_CTRL", ctrl),
                ("MIKO_FG_HWND", &fg_hwnd),
                ("MIKO_SKIP_PID", &skip_pid),
            ],
        )?,
    };
    if let Some(rest) = res.strip_prefix("INVOKED|") {
        let parts: Vec<&str> = rest.splitn(2, '|').collect();
        if parts.len() == 2 && matches!(parts[0], "Invoke" | "Select" | "Toggle" | "ExpandCollapse") {
            cache_verified_uia_target(eff_win_key, ctrl, parts[1]);
            return Ok(format!("Invoked UI control '{}' via UIA {} pattern.", parts[1], parts[0]));
        }
        cache_verified_uia_target(eff_win_key, ctrl, rest);
        return Ok(format!("Invoked UI control '{}'.", rest));
    }
    if let Some(rest) = res.strip_prefix("CLICK|") {
        let parts: Vec<&str> = rest.splitn(3, '|').collect();
        if parts.len() == 3 {
            let cx = parts[0].parse::<i32>().unwrap_or(0);
            let cy = parts[1].parse::<i32>().unwrap_or(0);
            let click_msg = mouse_click_with_context(cx, cy, "left", 0, 0, None, Some(parts[2]))?;
            cache_verified_uia_target(eff_win_key, ctrl, parts[2]);
            return Ok(format!("Clicked UI control '{}' -> {}", parts[2], click_msg));
        }
    }
    if res == "NO_WIN" {
        return Err("Target window was not found.".to_string());
    }
    Err(format!("Control matching '{}' was not found.", control_name))
}

/// Queries Windows UI Automation for the currently keyboard-focused element (control type, name, editability, value, bounds).
pub fn get_focused_element() -> Option<FocusedElementInfo> {
    let raw = run_warm_uia(json!({ "op": "focused_element" })).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let control_type = v["control_type"].as_str().unwrap_or("").to_string();
    let name = v["name"].as_str().unwrap_or("").to_string();
    let is_editable = v["is_editable"].as_bool().unwrap_or(false);
    let value = v["value"].as_str().map(|s| s.to_string());
    let rect = if v["has_rect"].as_bool().unwrap_or(false) {
        Some((
            v["x"].as_i64().unwrap_or(0) as i32,
            v["y"].as_i64().unwrap_or(0) as i32,
            v["w"].as_i64().unwrap_or(0) as i32,
            v["h"].as_i64().unwrap_or(0) as i32,
        ))
    } else {
        None
    };
    Some(FocusedElementInfo {
        control_type,
        name,
        is_editable,
        value,
        rect,
    })
}

/// Focuses an editable input field via UIA (`focus_field` with field-alias expansion & webpage DOM priority)
/// and verifies that keyboard focus actually landed on an editable control.
pub fn focus_input_field(
    window_title: Option<&str>,
    field: &str,
) -> Result<(String, FocusedElementInfo), String> {
    let f = field.trim();
    if f.is_empty() {
        return Err("Provide a non-empty field name.".to_string());
    }
    if let Some(wt) = window_title.filter(|s| !s.trim().is_empty()) {
        let _ = focus_window(wt);
        wait_ms(120);
    }
    let allow_addr = is_address_bar_query(f);
    let mut aliases = expand_field_aliases(f);
    let (_, fg_title_now) = foreground_pid_and_title();
    let eff_win_key = window_title
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(fg_title_now.as_str());
    if let Some(cached) = lookup_verified_uia_target(eff_win_key, f) {
        if !aliases.iter().any(|a| a.eq_ignore_ascii_case(&cached)) {
            aliases.insert(0, cached);
        }
    }
    let fg_hwnd = non_miko_foreground_hwnd().to_string();
    let skip_pid = std::process::id().to_string();
    let res = run_warm_uia(json!({
        "op": "focus_field",
        "target": window_title.unwrap_or("").trim(),
        "aliases": aliases,
        "allow_address_bar": allow_addr,
        "fg_hwnd": fg_hwnd,
        "skip_pid": skip_pid
    }))?;
    if res == "NO_WIN" {
        return Err("Target window was not found.".to_string());
    }
    let Some(rest) = res.strip_prefix("CLICK|") else {
        evict_verified_uia_target(eff_win_key, f);
        return Err(format!("No editable UIA field matching '{}' was found.", f));
    };
    let parts: Vec<&str> = rest.splitn(4, '|').collect();
    if parts.len() < 4 {
        return Err(format!("Unexpected UIA focus_field response for '{}'.", f));
    }
    let cx = parts[0].parse::<i32>().unwrap_or(0);
    let cy = parts[1].parse::<i32>().unwrap_or(0);
    let btp = parts[2];
    let name = parts[3];
    let _ = mouse_click_with_context(cx, cy, "left", 0, 0, None, Some(name))?;
    wait_ms(160);
    let focused = get_focused_element()
        .ok_or_else(|| format!("Clicked [{}] '{}' but could not read focused element.", btp, name))?;
    let name_low = focused.name.to_ascii_lowercase();
    let accidental_addr = !allow_addr
        && (name_low.contains("address and search bar") || name_low.contains("omnibox"));
    if !focused.is_editable || accidental_addr {
        evict_verified_uia_target(eff_win_key, f);
        return Err(format!(
            "Clicked [{}] '{}' but focus landed on non-editable [{}] '{}'.",
            btp, name, focused.control_type, focused.name
        ));
    }
    let verified_label = if !focused.name.trim().is_empty() {
        focused.name.trim()
    } else {
        name.trim()
    };
    cache_verified_uia_target(eff_win_key, f, verified_label);
    Ok((
        format!(
            "UIA: clicked [{}] '{}' -> focused [{}] '{}'",
            btp, name, focused.control_type, focused.name
        ),
        focused,
    ))
}

/// Runs Windows WinRT OCR on a captured RGB image and returns screen-space `OcrLine` entries.
pub fn ocr_screen_lines_from_image(
    img: &image::RgbImage,
    mon_x: i32,
    mon_y: i32,
) -> Result<Vec<OcrLine>, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("miko_ocr_{}.png", stamp));
    {
        let file = fs::File::create(&tmp).map_err(|e| format!("Failed to create OCR temp image: {}", e))?;
        let writer = std::io::BufWriter::new(file);
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            writer,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::NoFilter,
        );
        image::ImageEncoder::write_image(
            encoder,
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| format!("Failed to encode OCR temp image: {}", e))?;
    }
    let tmp_str = tmp.to_string_lossy().to_string();
    let res = run_warm_uia(json!({
        "op": "ocr_file",
        "path": tmp_str
    }));
    let _ = fs::remove_file(&tmp);
    let raw = res?;
    let val: Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid OCR JSON output: {}", e))?;
    let items: Vec<Value> = match val {
        Value::Array(arr) => arr,
        obj @ Value::Object(_) => vec![obj],
        _ => Vec::new(),
    };
    let mut lines = Vec::with_capacity(items.len());
    for item in items {
        let text = item["text"].as_str().unwrap_or("").trim().to_string();
        if text.is_empty() {
            continue;
        }
        let x1 = item["x1"].as_i64().unwrap_or(0) as i32 + mon_x;
        let y1 = item["y1"].as_i64().unwrap_or(0) as i32 + mon_y;
        let x2 = item["x2"].as_i64().unwrap_or(0) as i32 + mon_x;
        let y2 = item["y2"].as_i64().unwrap_or(0) as i32 + mon_y;
        let cx = item["cx"].as_i64().unwrap_or(0) as i32 + mon_x;
        let cy = item["cy"].as_i64().unwrap_or(0) as i32 + mon_y;
        lines.push(OcrLine {
            text,
            x1,
            y1,
            x2,
            y2,
            cx,
            cy,
        });
    }
    Ok(lines)
}

fn matches_ocr_region(
    line: &OcrLine,
    region: Option<&str>,
    mon_x: i32,
    mon_y: i32,
    w: u32,
    h: u32,
) -> bool {
    let reg = region.unwrap_or("").trim().to_ascii_lowercase();
    if reg.is_empty() || reg == "all" || reg == "full" {
        return true;
    }
    let rx = line.cx - mon_x;
    let ry = line.cy - mon_y;
    let wi = w as i32;
    let hi = h as i32;
    match reg.as_str() {
        "left" => rx <= (wi * 45) / 100,
        "right" => rx >= (wi * 55) / 100,
        "top" => ry <= (hi * 45) / 100,
        "bottom" => ry >= (hi * 55) / 100,
        "center" => {
            rx >= wi / 4 && rx <= (wi * 3) / 4 && ry >= hi / 4 && ry <= (hi * 3) / 4
        }
        "top-left" | "top_left" => rx <= (wi * 55) / 100 && ry <= (hi * 55) / 100,
        "top-right" | "top_right" => rx >= (wi * 45) / 100 && ry <= (hi * 55) / 100,
        "bottom-left" | "bottom_left" => rx <= (wi * 55) / 100 && ry >= (hi * 45) / 100,
        "bottom-right" | "bottom_right" => rx >= (wi * 45) / 100 && ry >= (hi * 45) / 100,
        _ => true,
    }
}

/// Finds exact or fuzzy-matching text lines on screen via offline Windows WinRT OCR with bounding boxes and center coordinates.
pub fn find_text_on_screen(query: &str, region: Option<&str>) -> Result<String, String> {
    let (rgb, mon_x, mon_y, w, h) = capture_primary_rgb()?;
    let lines = ocr_screen_lines_from_image(&rgb, mon_x, mon_y)?;
    let in_region: Vec<OcrLine> = lines
        .into_iter()
        .filter(|l| matches_ocr_region(l, region, mon_x, mon_y, w, h))
        .collect();
    let q = query.trim();
    if q.is_empty() {
        let mut sorted = in_region;
        sorted.sort_by_key(|l| (l.y1, l.x1));
        if sorted.is_empty() {
            return Ok(format!("No OCR text detected in region. [Screen size: {}x{}]", w, h));
        }
        let preview: Vec<String> = sorted
            .iter()
            .take(30)
            .map(|l| format!("\"{}\" @ ({}, {}) box=({},{})-({},{})", l.text, l.cx, l.cy, l.x1, l.y1, l.x2, l.y2))
            .collect();
        return Ok(format!("{}\n\n[Screen size: {}x{}]", preview.join("\n"), w, h));
    }

    let mut scored: Vec<(u32, OcrLine)> = in_region
        .into_iter()
        .filter_map(|l| {
            let s = score_ocr_match(&l.text, q);
            if s >= 70 { Some((s, l)) } else { None }
        })
        .collect();
    scored.sort_by(|(sa, la), (sb, lb)| {
        sb.cmp(sa)
            .then_with(|| la.text.len().cmp(&lb.text.len()))
            .then_with(|| la.y1.cmp(&lb.y1))
            .then_with(|| la.x1.cmp(&lb.x1))
    });
    if scored.is_empty() {
        return Ok(format!(
            "No OCR text matched '{}'. Try a shorter keyword or check region='{}'. [Screen size: {}x{}]",
            q,
            region.unwrap_or("all"),
            w,
            h
        ));
    }
    let out: Vec<String> = scored
        .iter()
        .take(8)
        .enumerate()
        .map(|(idx, (s, l))| {
            format!(
                "[{}] score={} \"{}\" @ center=({}, {}) box=({},{})-({},{})",
                idx + 1,
                s,
                l.text,
                l.cx,
                l.cy,
                l.x1,
                l.y1,
                l.x2,
                l.y2
            )
        })
        .collect();
    Ok(format!("{}\n\n[Screen size: {}x{}]", out.join("\n"), w, h))
}

pub fn is_ambiguous_numeric_ocr_target(query: &str, match_count: usize, region: Option<&str>, occurrence: usize) -> bool {
    let q = query.trim();
    let no_region = region.map(|r| r.trim().is_empty()).unwrap_or(true);
    no_region
        && occurrence <= 1
        && match_count > 1
        && !q.is_empty()
        && q.len() <= 2
        && q.chars().all(|c| c.is_ascii_digit())
}

pub fn foreground_window_bounds_px() -> Option<(i32, i32, i32, i32)> {
    let hwnd = non_miko_foreground_hwnd();
    if hwnd == 0 {
        return None;
    }
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd as HWND, &mut r) } == 0 {
        return None;
    }
    if r.right - r.left < 40 || r.bottom - r.top < 40 {
        return None;
    }
    Some((r.left, r.top, r.right, r.bottom))
}

/// Locates visible text on screen using offline Windows WinRT OCR and clicks its exact center with pre/post verification.
pub fn click_text(
    text: &str,
    button: &str,
    occurrence: usize,
    region: Option<&str>,
    window_title: Option<&str>,
) -> Result<String, String> {
    let q = text.trim();
    if q.is_empty() {
        return Err("Provide non-empty text to click.".to_string());
    }
    let mut win_bounds: Option<(i32, i32, i32, i32)> = None;
    if let Some(wt) = window_title.filter(|s| !s.trim().is_empty()) {
        let _ = focus_window(wt);
        wait_ms(180);
        win_bounds = foreground_window_bounds_px();
    } else if region.map(|r| r.trim().is_empty()).unwrap_or(true) {
        win_bounds = foreground_window_bounds_px();
    }
    let cap = capture_primary_rgb()?;
    let (ref rgb, mon_x, mon_y, w, h) = cap;
    let all_lines = ocr_screen_lines_from_image(rgb, mon_x, mon_y)?;
    let in_region: Vec<OcrLine> = all_lines
        .into_iter()
        .filter(|l| {
            if let Some((wx1, wy1, wx2, wy2)) = win_bounds {
                if l.cx < wx1 || l.cx > wx2 || l.cy < wy1 || l.cy > wy2 {
                    return false;
                }
            }
            matches_ocr_region(l, region, mon_x, mon_y, w, h)
        })
        .collect();

    let mut matches: Vec<(u32, OcrLine)> = in_region
        .iter()
        .filter_map(|l| {
            let s = score_ocr_match(&l.text, q);
            if s >= 75 {
                Some((s, l.clone()))
            } else {
                None
            }
        })
        .collect();
    matches.sort_by(|(sa, la), (sb, lb)| {
        sb.cmp(sa)
            .then_with(|| la.text.len().cmp(&lb.text.len()))
            .then_with(|| la.y1.cmp(&lb.y1))
            .then_with(|| la.x1.cmp(&lb.x1))
    });

    if matches.is_empty() {
        // Automatic UIA fallback for icon buttons, AutomationId/HelpText, and unlabeled corner controls
        if button.eq_ignore_ascii_case("left") && occurrence <= 1 {
            if let Ok(uia_res) = ui_click(window_title, q) {
                return Ok(format!(
                    "OCR had no high-confidence text match for '{}'; clicked via Windows UI Automation -> {}",
                    q, uia_res
                ));
            }
            if let Some(reg) = region.map(|r| r.trim()).filter(|r| !r.is_empty()) {
                let scoped_q = format!("{} {}", reg, q);
                if let Ok(uia_res) = ui_click(window_title, &scoped_q) {
                    return Ok(format!(
                        "OCR had no high-confidence text match for '{}' in '{}'; clicked via Windows UI Automation -> {}",
                        q, reg, uia_res
                    ));
                }
            }
        }
        let mut samples = in_region;
        samples.sort_by_key(|l| (l.y1, l.x1));
        let preview: Vec<String> = samples
            .iter()
            .take(12)
            .map(|l| format!("\"{}\" ({}, {})", l.text, l.cx, l.cy))
            .collect();
        return Err(format!(
            "Error: No visible text matched '{}' via Windows OCR{}. Visible lines sample: [{}]",
            q,
            region
                .filter(|r| !r.trim().is_empty())
                .map(|r| format!(" in region '{}'", r))
                .unwrap_or_default(),
            if preview.is_empty() {
                "none".to_string()
            } else {
                preview.join("; ")
            }
        ));
    }

    if is_ambiguous_numeric_ocr_target(q, matches.len(), region, occurrence) {
        return Err(format!(
            "Error: Ambiguous numeric target '{}' matched {} places on screen (such as a multi-month calendar). Do NOT click bare day numbers with click_text — use ui_inspect(dom_only=true, query='<Month Day>') + ui_click, or browser_inspect + browser_click, or pass an explicit region/occurrence.",
            q,
            matches.len()
        ));
    }

    let idx = occurrence.saturating_sub(1).min(matches.len() - 1);
    let (score, chosen) = &matches[idx];
    let click_res = mouse_click_with_context(
        chosen.cx,
        chosen.cy,
        button,
        0,
        0,
        Some(&cap),
        Some(&chosen.text),
    )?;
    Ok(format!(
        "Matched OCR text \"{}\" (score {}, match {} of {}) -> {}",
        chosen.text,
        score,
        idx + 1,
        matches.len(),
        click_res
    ))
}

/// Drafts or appends a formatted document in Microsoft Word and leaves it open for user review/save unless `save_path` is specified.
pub fn word_write_draft(
    title: &str,
    content: &str,
    save_path: Option<&str>,
    append: bool,
    allow_launch: bool,
) -> Result<String, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let body_file = std::env::temp_dir().join(format!("miko_draft_{}.txt", stamp));
    let full_text = if title.trim().is_empty() {
        content.to_string()
    } else {
        format!("{}\n\n{}", title.trim(), content)
    };
    fs::write(&body_file, full_text.as_bytes()).map_err(|e| format!("Draft write failed: {}", e))?;

    let body_path_str = body_file.to_string_lossy().to_string();
    let script = r#"
$title = "$env:MIKO_TITLE"
$bodyPath = "$env:MIKO_BODY_PATH"
$savePath = "$env:MIKO_SAVE_PATH"
$appendMode = ($env:MIKO_APPEND -eq '1')
$allowLaunch = ($env:MIKO_ALLOW_LAUNCH -eq '1')
$raw = Get-Content -Path $bodyPath -Raw -Encoding UTF8
try {
  $word = $null
  $doc = $null
  $appended = $false
  if ($appendMode -or -not $allowLaunch) {
    try {
      $word = [System.Runtime.InteropServices.Marshal]::GetActiveObject("Word.Application")
      if ($null -ne $word -and $word.Documents.Count -gt 0) {
        $doc = $word.ActiveDocument
        if ($appendMode) { $appended = $true }
      }
    } catch {}
  }
  if ($null -eq $word) {
    if (-not $allowLaunch) {
      Write-Output 'BLOCKED_LAUNCH'
      exit 0
    }
    $word = New-Object -ComObject Word.Application
  }
  $word.Visible = $true
  if ($null -eq $doc) {
    $doc = $word.Documents.Add()
  }
  $sel = $word.Selection
  if ($appended) {
    $null = $sel.EndKey(6)
    $sel.TypeParagraph()
    $sel.TypeParagraph()
  }
  if ($title) {
    $sel.Font.Bold = 1
    $sel.Font.Size = if ($appended) { 13 } else { 16 }
    $sel.TypeText($title)
    $sel.TypeParagraph()
    $sel.TypeParagraph()
    $sel.Font.Bold = 0
    $sel.Font.Size = 11
    $lines = $raw -split "\r?\n", 3
    if ($lines.Count -ge 3) { $sel.TypeText($lines[2]) }
  } else {
    $sel.Font.Bold = 0
    $sel.Font.Size = 11
    $sel.TypeText($raw)
  }
  $word.Activate()
  if ($savePath) {
    $doc.SaveAs2($savePath)
    Write-Output "SAVED|$savePath"
  } elseif ($appended) {
    Write-Output 'APPENDED_OPEN'
  } else {
    Write-Output 'OPEN_UNSAVED'
  }
} catch {
  if (-not $allowLaunch) {
    Write-Output 'BLOCKED_LAUNCH'
    exit 0
  }
  Start-Process notepad.exe -ArgumentList $bodyPath
  Write-Output "NOTEPAD|$bodyPath"
}
"#;
    let res = run_ps_hidden_with_env(
        script,
        &[
            ("MIKO_TITLE", title.trim()),
            ("MIKO_BODY_PATH", &body_path_str),
            ("MIKO_SAVE_PATH", save_path.unwrap_or("").trim()),
            ("MIKO_APPEND", if append { "1" } else { "0" }),
            ("MIKO_ALLOW_LAUNCH", if allow_launch { "1" } else { "0" }),
        ],
    );
    if !matches!(&res, Ok(s) if s.starts_with("NOTEPAD|")) {
        let _ = fs::remove_file(&body_file);
    }
    match res? {
        s if s == "BLOCKED_LAUNCH" => Err("[PERMISSION_BLOCKED] Microsoft Word is not currently open, and launching apps ('Open an App or Website') is set to Block in MIKO Dashboard -> Permissions & Safety. Do NOT try alternative tools or PowerShell workarounds.".to_string()),
        s if s == "APPENDED_OPEN" => {
            Ok("Added your continuation to the open Microsoft Word document and left it open for review.".to_string())
        }
        s if s == "OPEN_UNSAVED" => {
            Ok("Drafted document in Microsoft Word and left it open (unsaved) for your review.".to_string())
        }
        s if s.starts_with("SAVED|") => {
            Ok(format!("Drafted and saved Word document to {}.", s.trim_start_matches("SAVED|")))
        }
        s if s.starts_with("NOTEPAD|") => Ok(format!(
            "Microsoft Word COM is unavailable; opened draft in Notepad ({}) for review.",
            s.trim_start_matches("NOTEPAD|")
        )),
        other => Ok(other),
    }
}

fn encode_query_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Extracts the first valid 11-character YouTube videoId from YouTube search HTML.
pub fn extract_youtube_video_id(html: &str) -> Option<String> {
    let marker = "\"videoId\":\"";
    for part in html.split(marker).skip(1) {
        if let Some(end) = part.find('"') {
            let candidate = &part[..end];
            if candidate.len() == 11
                && candidate
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn open_url_hidden(url: &str) -> Result<(), String> {
    run_ps_hidden_with_env("Start-Process -FilePath $env:MIKO_URL", &[("MIKO_URL", url)]).map(|_| ())
}

/// Plays a song, artist, or playlist seamlessly on YouTube, YouTube Music, or Spotify, reusing any open player/tab in-place.
pub async fn play_music(query: &str, source: Option<&str>, allow_launch: bool) -> Result<String, String> {
    if !allow_launch {
        return Err("[PERMISSION_BLOCKED] Opening YouTube, YouTube Music, or Spotify is disabled because 'Open an App or Website' is set to Block in MIKO Dashboard -> Permissions & Safety. Do NOT try alternative tools or PowerShell workarounds.".to_string());
    }
    let q = query.trim().to_string();
    if q.is_empty() {
        return Err("Provide a song, artist, or playlist name to play.".to_string());
    }
    let encoded = encode_query_component(&q);
    let src_raw = source.unwrap_or("youtube").trim().to_ascii_lowercase();
    let norm_src = match src_raw.as_str() {
        "youtube_music" | "ytmusic" | "yt music" | "youtube music" => "youtube_music",
        "spotify" => "spotify",
        _ => "youtube",
    }
    .to_string();

    if norm_src == "spotify" {
        let uri = format!("spotify:search:{}", encoded.replace('+', "%20"));
        let res = tokio::task::spawn_blocking(move || open_url_hidden(&uri)).await;
        if matches!(res, Ok(Ok(()))) {
            return Ok(format!("Opened Spotify directly to '{}'.", q));
        }
    }

    let search_url = format!("https://www.youtube.com/results?search_query={}", encoded);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut video_id: Option<String> = None;
    if let Ok(resp) = client
        .get(&search_url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .send()
        .await
    {
        if let Ok(html) = resp.text().await {
            video_id = extract_youtube_video_id(&html);
        }
    }

    let q_clone = q.clone();
    let enc_clone = encoded.clone();
    tokio::task::spawn_blocking(move || -> Result<String, String> {
        let ytm_app = is_youtube_music_app_open();
        let want_ytm = norm_src == "youtube_music" || (norm_src == "youtube" && ytm_app.is_some());

        if want_ytm {
            let ytm_url = match &video_id {
                Some(vid) => format!("https://music.youtube.com/watch?v={}&autoplay=1", vid),
                None => format!("https://music.youtube.com/search?q={}", enc_clone),
            };
            if has_browser_tab_matching("youtube music") {
                if let Ok(msg) = navigate_browser_tab("YouTube Music", &ytm_url) {
                    if msg.starts_with("Navigated existing") {
                        return Ok(format!("Playing '{}' in your existing YouTube Music tab ({}).", q_clone, ytm_url));
                    }
                }
            }
            if let Some(ytm) = ytm_app {
                if bring_hwnd_to_foreground(ytm.hwnd as HWND)
                    && unsafe { GetForegroundWindow() as isize == ytm.hwnd }
                {
                    wait_ms(150);
                    // Focus YouTube Music's search input with '/', clear, and submit query in-place
                    let _ = type_text("/", false);
                    std::thread::sleep(Duration::from_millis(150));
                    let _ = press_hotkey(&["ctrl".to_string(), "a".to_string()]);
                    let _ = type_text(&q_clone, true);
                    wait_ms(1400);
                    if let Ok(click_msg) = ui_click(Some("YouTube Music"), "Play") {
                        return Ok(format!("Searched and started '{}' inside the YouTube Music app ({}).", q_clone, click_msg));
                    }
                    return Ok(format!(
                        "Searched '{}' inside the YouTube Music app. Use `ui_inspect(window_title=\"YouTube Music\", query=\"Play\")` then `ui_click` if playback hasn't started.",
                        q_clone
                    ));
                }
            }
            open_url_hidden(&ytm_url)?;
            return Ok(format!("Playing '{}' on YouTube Music ({}).", q_clone, ytm_url));
        }

        let yt_url = match &video_id {
            Some(vid) => format!("https://www.youtube.com/watch?v={}&autoplay=1", vid),
            None => format!("https://www.youtube.com/results?search_query={}", enc_clone),
        };
        if has_browser_tab_matching("youtube") {
            if let Ok(msg) = navigate_browser_tab("YouTube", &yt_url) {
                if msg.starts_with("Navigated existing") {
                    return Ok(format!("Replaced track in your existing YouTube tab with '{}' ({}).", q_clone, yt_url));
                }
            }
        }
        open_url_hidden(&yt_url)?;
        Ok(format!("Playing '{}' on YouTube ({}).", q_clone, yt_url))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Returns `(x, y, width, height)` of the primary monitor in physical pixels.
pub fn primary_monitor_bounds() -> (i32, i32, i32, i32) {
    if let Ok(mons) = xcap::Monitor::all() {
        if let Some(m) = mons.iter().find(|m| m.is_primary()).or_else(|| mons.first()) {
            let w = m.width() as i32;
            let h = m.height() as i32;
            if w > 0 && h > 0 {
                return (m.x(), m.y(), w, h);
            }
        }
    }
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1);
    (0, 0, w, h)
}

pub fn px_rect_to_norm1000(x: i32, y: i32, w: i32, h: i32, mon: (i32, i32, i32, i32)) -> [f32; 4] {
    let (mx, my, mw, mh) = mon;
    let nx = (((x - mx) as f32) * 1000.0 / (mw.max(1) as f32)).clamp(0.0, 1000.0);
    let ny = (((y - my) as f32) * 1000.0 / (mh.max(1) as f32)).clamp(0.0, 1000.0);
    let nw = ((w as f32) * 1000.0 / (mw.max(1) as f32)).clamp(1.0, 1000.0 - nx);
    let nh = ((h as f32) * 1000.0 / (mh.max(1) as f32)).clamp(1.0, 1000.0 - ny);
    [nx, ny, nw, nh]
}

/// Returns `[x, y, w, h]` in normalized `0..=1000` coordinates for an HWND on the primary monitor.
pub fn window_rect_norm1000(hwnd: isize) -> Option<[f32; 4]> {
    if hwnd == 0 {
        return None;
    }
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe { GetWindowRect(hwnd as HWND, &mut r) };
    if ok == 0 {
        return None;
    }
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    if w < 10 || h < 10 {
        return None;
    }
    let mon = primary_monitor_bounds();
    Some(px_rect_to_norm1000(r.left, r.top, w, h, mon))
}

/// Returns `(title, [x, y, w, h])` in normalized `0..=1000` coordinates for the current non-MIKO foreground window.
pub fn foreground_window_rect_norm1000() -> Option<(String, [f32; 4])> {
    let hwnd = non_miko_foreground_hwnd();
    if hwnd == 0 {
        return None;
    }
    let title = read_hwnd_title(hwnd as HWND);
    let rect = window_rect_norm1000(hwnd)?;
    Some((title, rect))
}

/// Returns physical pixel `(x, y, w, h)` rects of all visible non-minimized windows matching `app_filter`.
pub fn matching_window_rects_px(app_filter: &str) -> Vec<(i32, i32, i32, i32)> {
    let needle = app_filter.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let own_pid = std::process::id();
    let mut out = Vec::new();
    for win in list_windows() {
        if win.pid == own_pid && !needle.contains("miko") {
            continue;
        }
        if !win.title.to_ascii_lowercase().contains(&needle) {
            continue;
        }
        if unsafe { IsIconic(win.hwnd as HWND) } != 0 {
            continue;
        }
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetWindowRect(win.hwnd as HWND, &mut r) } != 0 {
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if w >= 20 && h >= 20 {
                out.push((r.left, r.top, w, h));
            }
        }
    }
    out
}

/// Returns deduplicated titles of visible non-MIKO running windows (for Dashboard Private Mode & Per-App Notes pickers).
pub fn list_running_app_names() -> Vec<String> {
    let own_pid = std::process::id();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for win in list_windows() {
        if win.pid == own_pid {
            continue;
        }
        let t = win.title.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("Windows Input Experience") {
            continue;
        }
        // Extract trailing app name if title has " - AppName" or " — AppName"
        let short = t
            .rsplit(" - ")
            .next()
            .or_else(|| t.rsplit(" — ").next())
            .unwrap_or(t)
            .trim();
        let label = if short.len() >= 2 && short.len() <= 48 {
            short.to_string()
        } else {
            t.chars().take(48).collect()
        };
        let key = label.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(label);
        }
    }
    out.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
    out
}

#[derive(Debug, Clone, Default)]
pub struct PasswordScanResult {
    pub focused_password: bool,
    pub focused_no_bounds: bool,
    pub rects_px: Vec<(i32, i32, i32, i32)>,
}

/// Queries Windows UIA for visible/focused password field rectangles (400ms cache for 1 FPS Live Vision).
pub fn query_password_rects_cached() -> PasswordScanResult {
    static CACHE: OnceLock<Mutex<Option<(Instant, PasswordScanResult)>>> = OnceLock::new();
    let m = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(g) = m.lock() {
        if let Some((at, ref res)) = *g {
            if at.elapsed() < Duration::from_millis(400) {
                return res.clone();
            }
        }
    }
    let fg = non_miko_foreground_hwnd();
    let mut result = PasswordScanResult::default();
    if let Ok(raw) = run_warm_uia(json!({ "op": "password_rects", "fg_hwnd": fg })) {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            result.focused_password = v["focused_password"].as_bool().unwrap_or(false);
            result.focused_no_bounds = v["focused_no_bounds"].as_bool().unwrap_or(false);
            if let Some(arr) = v["rects"].as_array() {
                for r in arr {
                    if let Some(nums) = r.as_array() {
                        if nums.len() == 4 {
                            let x = nums[0].as_i64().unwrap_or(0) as i32;
                            let y = nums[1].as_i64().unwrap_or(0) as i32;
                            let w = nums[2].as_i64().unwrap_or(0) as i32;
                            let h = nums[3].as_i64().unwrap_or(0) as i32;
                            if w >= 4 && h >= 4 {
                                result.rects_px.push((x, y, w, h));
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(mut g) = m.lock() {
        *g = Some((Instant::now(), result.clone()));
    }
    result
}

/// Finds visible text on screen via offline Windows WinRT OCR and returns its normalized `0..=1000`
/// `[x, y, w, h]` rectangle on the primary monitor (requires high-confidence `score >= 75`).
pub fn find_text_rect_norm1000(text: &str, region: Option<&str>) -> Option<[f32; 4]> {
    let q = text.trim();
    if q.is_empty() {
        return None;
    }
    let (rgb, mon_x, mon_y, w, h) = capture_primary_rgb().ok()?;
    let all_lines = ocr_screen_lines_from_image(&rgb, mon_x, mon_y).ok()?;
    let mut matches: Vec<(u32, OcrLine)> = all_lines
        .into_iter()
        .filter(|l| matches_ocr_region(l, region, mon_x, mon_y, w, h))
        .filter_map(|l| {
            let s = score_ocr_match(&l.text, q);
            if s >= 75 { Some((s, l)) } else { None }
        })
        .collect();
    matches.sort_by(|(sa, la), (sb, lb)| {
        sb.cmp(sa)
            .then_with(|| la.text.len().cmp(&lb.text.len()))
            .then_with(|| la.y1.cmp(&lb.y1))
            .then_with(|| la.x1.cmp(&lb.x1))
    });
    let (_, best) = matches.first()?;
    let mon = (mon_x, mon_y, w as i32, h as i32);
    Some(px_rect_to_norm1000(
        best.x1,
        best.y1,
        (best.x2 - best.x1).max(8),
        (best.y2 - best.y1).max(8),
        mon,
    ))
}

/// Finds visible text on screen via WinRT OCR with an optional `min_y_px` filter (e.g. to skip browser top chrome),
/// returning `(cx, cy, norm1000_rect, matched_text)`.
pub fn find_text_rect_norm1000_filtered(
    query: &str,
    min_y_px: Option<i32>,
) -> Option<(i32, i32, [f32; 4], String)> {
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    let (rgb, mon_x, mon_y, w, h) = capture_primary_rgb().ok()?;
    let all_lines = ocr_screen_lines_from_image(&rgb, mon_x, mon_y).ok()?;
    let mut matches: Vec<(u32, OcrLine)> = all_lines
        .into_iter()
        .filter(|l| min_y_px.map(|my| l.cy >= mon_y + my).unwrap_or(true))
        .filter_map(|l| {
            let s = score_ocr_match(&l.text, q);
            if s >= 75 { Some((s, l)) } else { None }
        })
        .collect();
    matches.sort_by(|(sa, la), (sb, lb)| {
        sb.cmp(sa)
            .then_with(|| la.text.len().cmp(&lb.text.len()))
            .then_with(|| la.y1.cmp(&lb.y1))
            .then_with(|| la.x1.cmp(&lb.x1))
    });
    let (_, best) = matches.first()?;
    let mon = (mon_x, mon_y, w as i32, h as i32);
    let norm = px_rect_to_norm1000(
        best.x1,
        best.y1,
        (best.x2 - best.x1).max(8),
        (best.y2 - best.y1).max(8),
        mon,
    );
    Some((best.cx, best.cy, norm, best.text.clone()))
}

/// Finds a UIA element by name and returns its normalized `0..=1000` `[x, y, w, h]` rectangle on the primary monitor.
pub fn find_element_rect_norm1000(target: &str, window_title: Option<&str>) -> Option<[f32; 4]> {
    let t = target.trim();
    if t.is_empty() {
        return None;
    }
    let fg = non_miko_foreground_hwnd();
    let raw = run_warm_uia(json!({
        "op": "find_element_rect",
        "target": t,
        "window_title": window_title.unwrap_or(""),
        "fg_hwnd": fg,
        "skip_pid": std::process::id(),
    }))
    .ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    if !v["found"].as_bool().unwrap_or(false) {
        return None;
    }
    let x = v["x"].as_i64()? as i32;
    let y = v["y"].as_i64()? as i32;
    let w = v["w"].as_i64()? as i32;
    let h = v["h"].as_i64()? as i32;
    let mon = primary_monitor_bounds();
    Some(px_rect_to_norm1000(x, y, w, h, mon))
}

/// Invokes a UIA control purely via Accessibility patterns (Invoke/Select/Toggle/Expand) without moving the physical mouse cursor.
pub fn ui_click_pointerless(window_title: Option<&str>, control_name: &str) -> Result<String, String> {
    let ctrl = control_name.trim();
    if ctrl.is_empty() {
        return Err("Provide a non-empty control_name.".to_string());
    }
    let fg = non_miko_foreground_hwnd();
    let out = run_warm_uia(json!({
        "op": "invoke_only",
        "target": ctrl,
        "window_title": window_title.unwrap_or(""),
        "fg_hwnd": fg,
        "skip_pid": std::process::id(),
    }))?;
    if let Some(rest) = out.strip_prefix("INVOKED|") {
        Ok(format!("Background-invoked '{}' (cursor stayed put).", rest))
    } else if let Some(rest) = out.strip_prefix("SELECTED|") {
        Ok(format!("Background-selected '{}' (cursor stayed put).", rest))
    } else if let Some(rest) = out.strip_prefix("TOGGLED|") {
        Ok(format!("Background-toggled '{}' (cursor stayed put).", rest))
    } else if let Some(rest) = out.strip_prefix("EXPANDED|") {
        Ok(format!("Background-expanded '{}' (cursor stayed put).", rest))
    } else if let Some(rest) = out.strip_prefix("NO_PATTERN|") {
        Err(format!(
            "Found '{}' but it does not expose a pointerless UIA pattern in Background Mode. Switch to Drive Mode to click it with the mouse.",
            rest
        ))
    } else {
        Err(format!(
            "Could not find UIA element '{}' in Background Mode.",
            ctrl
        ))
    }
}

/// Blacks out every pixel in `rgb` that falls OUTSIDE the union of `keep_rects` `(x, y, w, h)` (image-local pixels).
pub fn mask_rgb_outside_rects(
    rgb: &mut image::RgbImage,
    keep_rects: &[(i32, i32, i32, i32)],
    pad: i32,
) {
    let (iw, ih) = rgb.dimensions();
    let boxes: Vec<(i32, i32, i32, i32)> = keep_rects
        .iter()
        .map(|&(x, y, w, h)| (x - pad, y - pad, x + w + pad, y + h + pad))
        .collect();
    for py in 0..ih {
        let yi = py as i32;
        for px in 0..iw {
            let xi = px as i32;
            let inside = boxes
                .iter()
                .any(|&(x0, y0, x1, y1)| xi >= x0 && xi < x1 && yi >= y0 && yi < y1);
            if !inside {
                rgb.put_pixel(px, py, image::Rgb([0, 0, 0]));
            }
        }
    }
}

/// Blacks out every pixel in `rgb` that falls INSIDE any of `mask_rects` `(x, y, w, h)` (image-local pixels).
pub fn mask_rgb_inside_rects(
    rgb: &mut image::RgbImage,
    mask_rects: &[(i32, i32, i32, i32)],
    pad: i32,
) {
    let (iw, ih) = rgb.dimensions();
    for &(x, y, w, h) in mask_rects {
        let x0 = (x - pad).clamp(0, iw as i32) as u32;
        let y0 = (y - pad).clamp(0, ih as i32) as u32;
        let x1 = (x + w + pad).clamp(0, iw as i32) as u32;
        let y1 = (y + h + pad).clamp(0, ih as i32) as u32;
        for py in y0..y1 {
            for px in x0..x1 {
                rgb.put_pixel(px, py, image::Rgb([0, 0, 0]));
            }
        }
    }
}

pub struct ScreenPrivacyResult {
    pub rgb: image::RgbImage,
    pub mon_x: i32,
    pub mon_y: i32,
    pub orig_w: u32,
    pub orig_h: u32,
    pub masked_password_rects_norm: Vec<[f32; 4]>,
    pub private_app_rects_norm: Vec<[f32; 4]>,
    pub held_reason: Option<String>,
}

/// Captures the primary display and applies fail-closed Private Single-App Masking and Auto Password-Field Blackout.
pub fn capture_screen_with_privacy(
    privacy: &crate::config::PrivacyConfig,
) -> Result<ScreenPrivacyResult, String> {
    let (mut rgb, mon_x, mon_y, orig_w, orig_h) = capture_primary_rgb()?;
    let mon = (mon_x, mon_y, orig_w as i32, orig_h as i32);
    let mut masked_password_rects_norm = Vec::new();
    let mut private_app_rects_norm = Vec::new();

    if privacy.private_mode {
        let app_filter = privacy.private_app.trim();
        if app_filter.is_empty() {
            return Ok(ScreenPrivacyResult {
                rgb,
                mon_x,
                mon_y,
                orig_w,
                orig_h,
                masked_password_rects_norm,
                private_app_rects_norm,
                held_reason: Some(
                    "Private Mode is enabled, but no allowed app is selected. Pick an app in Dashboard -> Permissions & Safety."
                        .to_string(),
                ),
            });
        }
        let win_rects = matching_window_rects_px(app_filter);
        if win_rects.is_empty() {
            return Ok(ScreenPrivacyResult {
                rgb,
                mon_x,
                mon_y,
                orig_w,
                orig_h,
                masked_password_rects_norm,
                private_app_rects_norm,
                held_reason: Some(format!(
                    "Private Mode active: '{}' is not currently visible on screen. Bring its window into view to share it.",
                    app_filter
                )),
            });
        }
        let local_keep: Vec<(i32, i32, i32, i32)> = win_rects
            .iter()
            .map(|&(x, y, w, h)| (x - mon_x, y - mon_y, w, h))
            .collect();
        mask_rgb_outside_rects(&mut rgb, &local_keep, 4);
        for &(x, y, w, h) in &win_rects {
            private_app_rects_norm.push(px_rect_to_norm1000(x, y, w, h, mon));
        }
    }

    if privacy.mask_passwords {
        let scan = query_password_rects_cached();
        if scan.focused_no_bounds {
            return Ok(ScreenPrivacyResult {
                rgb,
                mon_x,
                mon_y,
                orig_w,
                orig_h,
                masked_password_rects_norm,
                private_app_rects_norm,
                held_reason: Some(
                    "Screen paused: a password field is focused and its bounds could not be verified."
                        .to_string(),
                ),
            });
        }
        if !scan.rects_px.is_empty() {
            let local_mask: Vec<(i32, i32, i32, i32)> = scan
                .rects_px
                .iter()
                .map(|&(x, y, w, h)| (x - mon_x, y - mon_y, w, h))
                .collect();
            mask_rgb_inside_rects(&mut rgb, &local_mask, 4);
            for &(x, y, w, h) in &scan.rects_px {
                masked_password_rects_norm.push(px_rect_to_norm1000(x, y, w, h, mon));
            }
        }
    }

    Ok(ScreenPrivacyResult {
        rgb,
        mon_x,
        mon_y,
        orig_w,
        orig_h,
        masked_password_rects_norm,
        private_app_rects_norm,
        held_reason: None,
    })
}
