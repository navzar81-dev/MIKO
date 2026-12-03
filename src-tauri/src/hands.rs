use std::ffi::c_void;
use std::fs;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, TRUE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, ShowWindow, SM_CXSCREEN,
    SM_CYSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SW_RESTORE,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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
pub fn find_window_by_title(title_contains: &str) -> Option<WindowInfo> {
    let needle = title_contains.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    list_windows()
        .into_iter()
        .find(|w| w.title.to_ascii_lowercase().contains(&needle))
}

/// Restores and brings a window matching `title_contains` to the foreground.
pub fn focus_window(title_contains: &str) -> Result<(u32, String), String> {
    let win = find_window_by_title(title_contains)
        .ok_or_else(|| format!("No visible window matching '{}' was found.", title_contains))?;
    unsafe {
        let hwnd = win.hwnd as HWND;
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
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

/// Moves mouse to `(x, y)` (on `screen_w x screen_h`, or primary screen metrics if `<= 0`) and clicks.
pub fn mouse_click(x: i32, y: i32, button: &str, screen_w: i32, screen_h: i32) -> Result<String, String> {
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

    let btn = button.trim().to_ascii_lowercase();
    let mut seq = vec![mouse_input(nx, ny, 0, move_flags)];
    match btn.as_str() {
        "right" => {
            seq.push(mouse_input(nx, ny, 0, MOUSEEVENTF_RIGHTDOWN));
            seq.push(mouse_input(nx, ny, 0, MOUSEEVENTF_RIGHTUP));
        }
        "double" => {
            seq.push(mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTDOWN));
            seq.push(mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTUP));
            seq.push(mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTDOWN));
            seq.push(mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTUP));
        }
        _ => {
            seq.push(mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTDOWN));
            seq.push(mouse_input(nx, ny, 0, MOUSEEVENTF_LEFTUP));
        }
    }
    send_inputs(&seq)?;
    Ok(format!("Clicked ({}, {}) [{}].", x, y, if btn.is_empty() { "left" } else { &btn }))
}

/// Scrolls the mouse wheel vertically (`delta` > 0 scrolls up, < 0 scrolls down).
pub fn mouse_scroll(delta: i32) -> Result<String, String> {
    let notches = delta.clamp(-12, 12);
    let data = (notches * 120) as i32 as u32;
    send_inputs(&[mouse_input(0, 0, data, MOUSEEVENTF_WHEEL)])?;
    Ok(format!("Scrolled wheel by {} notches.", notches))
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
        let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {}", e))?;
        cb.set_text(text.to_string())
            .map_err(|e| format!("Clipboard set failed: {}", e))?;
        press_hotkey(&["ctrl".to_string(), "v".to_string()])?;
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

fn run_ps_hidden(script: &str) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!(
        "miko_hands_{}.ps1",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::write(&tmp, script.as_bytes());
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&tmp)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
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

/// Lists open tabs across running desktop browsers using Windows UI Automation.
pub fn list_browser_tabs(browser_hint: Option<&str>) -> String {
    let hint = browser_hint.unwrap_or("").replace('\'', "''");
    let script = format!(
        r#"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::RootElement
$winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
$tabCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::TabItem)
$hint = '{hint}'.ToLower()
$wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)
$out = @()
foreach ($w in $wins) {{
  $wt = $w.Current.Name
  if (-not $wt) {{ continue }}
  $wtLow = $wt.ToLower()
  $isBrowser = ($wtLow -match 'edge|chrome|brave|firefox|opera|vivaldi')
  if ($hint -and ($wtLow -notlike "*$hint*")) {{ continue }}
  if (-not $hint -and -not $isBrowser) {{ continue }}
  $tabs = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, $tabCond)
  if ($tabs.Count -gt 0) {{
    $out += "Window [PID $($w.Current.ProcessId)]: $wt"
    $i = 1
    foreach ($t in $tabs) {{
      $n = $t.Current.Name
      if ($n) {{
        $sel = ''
        try {{
          $pat = $t.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
          if ($pat.Current.IsSelected) {{ $sel = ' (Active)' }}
        }} catch {{}}
        $out += "  [$i] $n$sel"
        $i++
        if ($i -gt 40) {{ break }}
      }}
    }}
  }}
}}
if ($out.Count -eq 0) {{ 'No open browser tabs found via UI Automation.' }} else {{ $out -join "`n" }}
"#
    );
    run_ps_hidden(&script).unwrap_or_else(|e| format!("Failed to list browser tabs: {}", e))
}

/// Switches to an open browser tab matching `title_contains` using Windows UI Automation.
/// If multiple tabs match and none is an exact title match, returns the numbered matches so the user can clarify.
pub fn switch_browser_tab(title_contains: &str) -> Result<String, String> {
    let needle = title_contains.trim().replace('\'', "''");
    if needle.is_empty() {
        return Err("Provide a non-empty tab title or keyword to switch to.".to_string());
    }
    let script = format!(
        r#"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::RootElement
$winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
$tabCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::TabItem)
$needle = '{needle}'.ToLower()
$wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)
$matches = @()
foreach ($w in $wins) {{
  $wt = $w.Current.Name
  if (-not $wt) {{ continue }}
  $wtLow = $wt.ToLower()
  if ($wtLow -notmatch 'edge|chrome|brave|firefox|opera|vivaldi') {{ continue }}
  $tabs = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, $tabCond)
  foreach ($t in $tabs) {{
    $n = $t.Current.Name
    if ($n -and $n.ToLower().Contains($needle)) {{
      $matches += [PSCustomObject]@{{ Tab = $t; Win = $w; Name = $n }}
    }}
  }}
}}
if ($matches.Count -eq 0) {{ Write-Output 'NOT_FOUND'; exit 0 }}
$exact = $matches | Where-Object {{ $_.Name.ToLower() -eq $needle }} | Select-Object -First 1
if (-not $exact -and $matches.Count -eq 1) {{ $exact = $matches[0] }}
if ($exact) {{
  try {{
    $pat = $exact.Tab.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
    $pat.Select()
  }} catch {{}}
  $hwnd = [IntPtr]$exact.Win.Current.NativeWindowHandle
  Write-Output "SELECTED|$($hwnd.ToInt64())|$($exact.Name)"
  exit 0
}}
$i = 1
$lines = @("MULTIPLE")
foreach ($m in ($matches | Select-Object -First 15)) {{
  $lines += "  [$i] $($m.Name)"
  $i++
}}
$lines -join "`n"
"#
    );
    let res = run_ps_hidden(&script)?;
    if let Some(rest) = res.strip_prefix("SELECTED|") {
        let mut parts = rest.splitn(2, '|');
        if let (Some(hwnd_str), Some(tab_name)) = (parts.next(), parts.next()) {
            if let Ok(hwnd_val) = hwnd_str.trim().parse::<isize>() {
                unsafe {
                    let hwnd = hwnd_val as *mut c_void;
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
            }
            return Ok(format!("Switched to browser tab '{}'.", tab_name));
        }
    }
    if let Some(rest) = res.strip_prefix("MULTIPLE\n") {
        return Ok(format!(
            "Multiple open browser tabs match '{}':\n{}\nAsk the user which tab to switch to.",
            title_contains, rest
        ));
    }
    Err(format!("No open browser tab matched '{}'.", title_contains))
}

/// Inspects interactive UI controls in a window (defaults to foreground if `window_title` is empty).
pub fn ui_inspect(window_title: Option<&str>) -> String {
    let target = window_title.unwrap_or("").trim().replace('\'', "''");
    let script = format!(
        r#"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class WinFG {{ [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); }}'
$target = '{target}'.ToLower()
$el = $null
if ($target) {{
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
  foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {{
    if ($w.Current.Name -and $w.Current.Name.ToLower().Contains($target)) {{ $el = $w; break }}
  }}
}} else {{
  $hwnd = [WinFG]::GetForegroundWindow()
  if ($hwnd -ne [IntPtr]::Zero) {{ $el = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd) }}
}}
if ($null -eq $el) {{ 'Target window not found.'; exit 0 }}
$out = @("Window [PID $($el.Current.ProcessId)]: $($el.Current.Name)")
$all = $el.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$cnt = 0
foreach ($c in $all) {{
  $name = $c.Current.Name
  $tp = $c.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
  if ($name -and ($tp -in @('Button','Edit','MenuItem','ListItem','TabItem','Hyperlink','ComboBox','CheckBox'))) {{
    $r = $c.Current.BoundingRectangle
    if (-not [double]::IsInfinity($r.X) -and $r.Width -gt 2 -and $r.Height -gt 2) {{
      $cx = [int]($r.X + $r.Width / 2)
      $cy = [int]($r.Y + $r.Height / 2)
      $out += "[$tp] `"$name`" @ ($cx, $cy)"
      $cnt++
      if ($cnt -ge 45) {{ break }}
    }}
  }}
}}
$out -join "`n"
"#
    );
    run_ps_hidden(&script).unwrap_or_else(|e| format!("UI inspection failed: {}", e))
}

/// Clicks or invokes a named control inside the specified (or foreground) window via Windows UI Automation.
pub fn ui_click(window_title: Option<&str>, control_name: &str) -> Result<String, String> {
    if let Some(wt) = window_title.filter(|s| !s.trim().is_empty()) {
        let _ = focus_window(wt);
        wait_ms(150);
    }
    let target = window_title.unwrap_or("").trim().replace('\'', "''");
    let ctrl = control_name.trim().replace('\'', "''");
    if ctrl.is_empty() {
        return Err("Provide a non-empty control_name.".to_string());
    }
    let script = format!(
        r#"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class WinFG2 {{ [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); }}'
$target = '{target}'.ToLower()
$ctrl = '{ctrl}'.ToLower()
$el = $null
if ($target) {{
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $winCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
  foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $winCond)) {{
    if ($w.Current.Name -and $w.Current.Name.ToLower().Contains($target)) {{ $el = $w; break }}
  }}
}} else {{
  $hwnd = [WinFG2]::GetForegroundWindow()
  if ($hwnd -ne [IntPtr]::Zero) {{ $el = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd) }}
}}
if ($null -eq $el) {{ Write-Output 'NO_WIN'; exit 0 }}
$all = $el.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$allowedTypes = @('Button','TabItem','MenuItem','Edit','Hyperlink','ListItem','CheckBox','ComboBox')
$escaped = [regex]::Escape($ctrl)
$best = $null
$bestScore = 99
foreach ($c in $all) {{
  $n = $c.Current.Name
  if (-not $n) {{ continue }}
  $tp = $c.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''
  if ($tp -notin $allowedTypes) {{ continue }}
  $nLow = $n.ToLower().Trim()
  $score = 99
  if ($nLow -eq $ctrl) {{ $score = 0 }}
  elseif ($nLow -match "(^|\b)$escaped(\b|$)") {{ $score = 1 }}
  elseif ($nLow.Contains($ctrl)) {{ $score = 2 }}
  if ($score -lt $bestScore) {{
    $best = $c
    $bestScore = $score
    if ($score -eq 0) {{ break }}
  }}
}}
if ($null -ne $best) {{
  $n = $best.Current.Name
  try {{
    $inv = $best.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $inv.Invoke()
    Write-Output "INVOKED|$n"
    exit 0
  }} catch {{}}
  try {{
    $sel = $best.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
    $sel.Select()
    Write-Output "INVOKED|$n"
    exit 0
  }} catch {{}}
  $r = $best.Current.BoundingRectangle
  if (-not [double]::IsInfinity($r.X) -and $r.Width -gt 2 -and $r.Height -gt 2) {{
    $cx = [int]($r.X + $r.Width / 2)
    $cy = [int]($r.Y + $r.Height / 2)
    Write-Output "CLICK|$cx|$cy|$n"
    exit 0
  }}
}}
Write-Output 'NOT_FOUND'
"#
    );
    let res = run_ps_hidden(&script)?;
    if let Some(name) = res.strip_prefix("INVOKED|") {
        return Ok(format!("Invoked UI control '{}'.", name));
    }
    if let Some(rest) = res.strip_prefix("CLICK|") {
        let parts: Vec<&str> = rest.splitn(3, '|').collect();
        if parts.len() == 3 {
            let cx = parts[0].parse::<i32>().unwrap_or(0);
            let cy = parts[1].parse::<i32>().unwrap_or(0);
            mouse_click(cx, cy, "left", 0, 0)?;
            return Ok(format!("Clicked UI control '{}' at ({}, {}).", parts[2], cx, cy));
        }
    }
    if res == "NO_WIN" {
        return Err("Target window was not found.".to_string());
    }
    Err(format!("Control matching '{}' was not found.", control_name))
}

/// Drafts a formatted document in Microsoft Word and leaves it open for user review/save unless `save_path` is specified.
pub fn word_write_draft(title: &str, content: &str, save_path: Option<&str>) -> Result<String, String> {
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

    let title_ps = title.trim().replace('\'', "''");
    let body_path_ps = body_file.to_string_lossy().replace('\'', "''");
    let save_ps = save_path.unwrap_or("").trim().replace('\'', "''");

    let script = format!(
        r#"
$title = '{title_ps}'
$bodyPath = '{body_path_ps}'
$savePath = '{save_ps}'
$raw = Get-Content -Path $bodyPath -Raw -Encoding UTF8
try {{
  $word = New-Object -ComObject Word.Application
  $word.Visible = $true
  $doc = $word.Documents.Add()
  $sel = $word.Selection
  if ($title) {{
    $sel.Font.Bold = 1
    $sel.Font.Size = 16
    $sel.TypeText($title)
    $sel.TypeParagraph()
    $sel.TypeParagraph()
    $sel.Font.Bold = 0
    $sel.Font.Size = 11
    $lines = $raw -split "\r?\n", 3
    if ($lines.Count -ge 3) {{ $sel.TypeText($lines[2]) }}
  }} else {{
    $sel.TypeText($raw)
  }}
  $word.Activate()
  if ($savePath) {{
    $doc.SaveAs2($savePath)
    Write-Output "SAVED|$savePath"
  }} else {{
    Write-Output 'OPEN_UNSAVED'
  }}
}} catch {{
  Start-Process notepad.exe -ArgumentList $bodyPath
  Write-Output "NOTEPAD|$bodyPath"
}}
"#
    );
    let res = run_ps_hidden(&script);
    if !matches!(&res, Ok(s) if s.starts_with("NOTEPAD|")) {
        let _ = fs::remove_file(&body_file);
    }
    match res? {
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
    let escaped = url.replace('\'', "''");
    run_ps_hidden(&format!("Start-Process '{}'", escaped)).map(|_| ())
}

/// Plays a song, artist, or playlist seamlessly on YouTube (default) or Spotify with zero UI clicking.
pub async fn play_music(query: &str, source: Option<&str>) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Provide a song, artist, or playlist name to play.".to_string());
    }
    let encoded = encode_query_component(q);
    let src = source.unwrap_or("youtube").trim().to_ascii_lowercase();

    if src == "spotify" {
        let uri = format!("spotify:search:{}", encoded.replace('+', "%20"));
        if open_url_hidden(&uri).is_ok() {
            return Ok(format!("Opened Spotify directly to '{}'.", q));
        }
    }

    let search_url = format!("https://www.youtube.com/results?search_query={}", encoded);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    if let Ok(resp) = client
        .get(&search_url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .send()
        .await
    {
        if let Ok(html) = resp.text().await {
            if let Some(vid) = extract_youtube_video_id(&html) {
                let watch_url = format!("https://www.youtube.com/watch?v={}&autoplay=1", vid);
                open_url_hidden(&watch_url)?;
                return Ok(format!("Playing '{}' on YouTube ({}).", q, watch_url));
            }
        }
    }

    open_url_hidden(&search_url)?;
    Ok(format!("Opened YouTube search results for '{}'.", q))
}
