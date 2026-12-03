use crate::config::{default_tool_policies, LLMConfig, PermissionsConfig};
use crate::hands;
use crate::llm::analyze_image;
use crate::mcp::McpManager;
use crate::memory::MemoryStore;
use crate::skills::SkillRegistry;
use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use sysinfo::System;

#[derive(Debug, Clone, Serialize)]
pub struct ReminderItem {
    pub at: String,
    pub message: String,
}

pub fn tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "read_file",
            "description": "Read a text file from disk.",
            "parameters": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}
        }),
        json!({
            "name": "write_file",
            "description": "Write or overwrite a text file on disk.",
            "parameters": {"type": "object", "properties": {"path": {"type": "string"}, "content": {"type": "string"}}, "required": ["path", "content"]}
        }),
        json!({
            "name": "list_dir",
            "description": "List files and folders inside a directory.",
            "parameters": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}
        }),
        json!({
            "name": "run_powershell",
            "description": "Run a Windows PowerShell command and return output.",
            "parameters": {"type": "object", "properties": {"command": {"type": "string"}}, "required": ["command"]}
        }),
        json!({
            "name": "search_web",
            "description": "Search the web for live information.",
            "parameters": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}
        }),
        json!({
            "name": "open_app_or_url",
            "description": "Open a local Windows application, file, folder, or URL.",
            "parameters": {"type": "object", "properties": {"target": {"type": "string"}}, "required": ["target"]}
        }),
        json!({
            "name": "get_system_info",
            "description": "Get CPU usage, RAM, and system info.",
            "parameters": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "clipboard_read",
            "description": "Read current Windows clipboard text.",
            "parameters": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "clipboard_write",
            "description": "Write text to the Windows clipboard.",
            "parameters": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}
        }),
        json!({
            "name": "load_skill",
            "description": "Load full instructions of a skill by name.",
            "parameters": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}
        }),
        json!({
            "name": "save_memory",
            "description": "Save a long-term note or preference to persistent memory.",
            "parameters": {"type": "object", "properties": {"note": {"type": "string"}}, "required": ["note"]}
        }),
        json!({
            "name": "search_memory",
            "description": "Search past conversations and saved facts.",
            "parameters": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}
        }),
        json!({
            "name": "see_screen",
            "description": "Capture and analyze the current screen (returns primary monitor dimensions).",
            "parameters": {"type": "object", "properties": {"question": {"type": "string"}}, "required": ["question"]}
        }),
        json!({
            "name": "play_music",
            "description": "Play a song, artist, or playlist seamlessly on YouTube (default) or Spotify without clicking UI buttons.",
            "parameters": {"type": "object", "properties": {"query": {"type": "string"}, "source": {"type": "string", "description": "youtube or spotify"}}, "required": ["query"]}
        }),
        json!({
            "name": "media_control",
            "description": "Send native Windows media/volume keys (play_pause, next, prev, stop, volume_up, volume_down, mute).",
            "parameters": {"type": "object", "properties": {"action": {"type": "string"}}, "required": ["action"]}
        }),
        json!({
            "name": "list_windows",
            "description": "List currently visible Windows applications and titles.",
            "parameters": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "focus_window",
            "description": "Bring a running application window matching title_contains to the foreground.",
            "parameters": {"type": "object", "properties": {"title_contains": {"type": "string"}}, "required": ["title_contains"]}
        }),
        json!({
            "name": "wait_ms",
            "description": "Pause briefly (100 to 5000 ms) while an application launches or updates.",
            "parameters": {"type": "object", "properties": {"ms": {"type": "integer"}}, "required": ["ms"]}
        }),
        json!({
            "name": "list_browser_tabs",
            "description": "List open tabs across running desktop browsers (Edge, Chrome, Brave, Firefox).",
            "parameters": {"type": "object", "properties": {"browser_hint": {"type": "string"}}}
        }),
        json!({
            "name": "switch_browser_tab",
            "description": "Switch to an active browser tab matching title_contains and focus that browser window.",
            "parameters": {"type": "object", "properties": {"title_contains": {"type": "string"}}, "required": ["title_contains"]}
        }),
        json!({
            "name": "ui_inspect",
            "description": "Inspect clickable UI controls (Button, Edit, TabItem, MenuItem) and their center coordinates in a window.",
            "parameters": {"type": "object", "properties": {"window_title": {"type": "string"}}}
        }),
        json!({
            "name": "ui_click",
            "description": "Click or invoke a named UI control in window_title via Windows UI Automation.",
            "parameters": {"type": "object", "properties": {"window_title": {"type": "string"}, "control_name": {"type": "string"}}, "required": ["control_name"]}
        }),
        json!({
            "name": "mouse_click",
            "description": "Move mouse to pixel (x, y) on screen_w x screen_h (0 = auto) and click (left, right, double).",
            "parameters": {"type": "object", "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}, "button": {"type": "string"}, "screen_w": {"type": "integer"}, "screen_h": {"type": "integer"}}, "required": ["x", "y"]}
        }),
        json!({
            "name": "mouse_scroll",
            "description": "Scroll mouse wheel vertically (positive = up, negative = down).",
            "parameters": {"type": "object", "properties": {"delta": {"type": "integer"}}, "required": ["delta"]}
        }),
        json!({
            "name": "type_text",
            "description": "Type text into the active window and optionally press Enter.",
            "parameters": {"type": "object", "properties": {"text": {"type": "string"}, "press_enter": {"type": "boolean"}, "window_title": {"type": "string"}}, "required": ["text"]}
        }),
        json!({
            "name": "press_hotkey",
            "description": "Press a keyboard shortcut such as [\"ctrl\", \"s\"] or [\"alt\", \"tab\"].",
            "parameters": {"type": "object", "properties": {"keys": {"type": "array", "items": {"type": "string"}}, "window_title": {"type": "string"}}, "required": ["keys"]}
        }),
        json!({
            "name": "word_write_draft",
            "description": "Open Microsoft Word, write a formatted document/report, and leave it open (unsaved) for user review unless save_path is explicitly requested.",
            "parameters": {"type": "object", "properties": {"title": {"type": "string"}, "content": {"type": "string"}, "save_path": {"type": "string"}}, "required": ["title", "content"]}
        }),
    ]
}

pub fn resolve_policy(name: &str, perms: &PermissionsConfig) -> String {
    let raw_explicit = perms
        .tool_policies
        .get(name)
        .cloned()
        .unwrap_or_else(|| {
            default_tool_policies()
                .get(name)
                .cloned()
                .unwrap_or_else(|| "block".to_string())
        });
    if raw_explicit == "block" {
        return "block".to_string();
    }
    match perms.approval_mode.trim().to_ascii_lowercase().as_str() {
        "block_all" | "ask_always" => "block".to_string(),
        "autonomous" => "allow".to_string(),
        _ => {
            if raw_explicit == "allow" {
                "allow".to_string()
            } else {
                "block".to_string()
            }
        }
    }
}

pub fn is_path_allowed(target: &str, allowed_paths: &[String]) -> bool {
    if allowed_paths.is_empty() {
        return true;
    }
    let norm_target = target.replace('/', "\\").to_ascii_lowercase();
    allowed_paths.iter().any(|p| {
        let norm_p = p.trim().replace('/', "\\").to_ascii_lowercase();
        !norm_p.is_empty() && norm_target.starts_with(&norm_p)
    })
}

fn is_abortable_gui_tool(name: &str) -> bool {
    matches!(
        name,
        "ui_click" | "mouse_click" | "mouse_scroll" | "type_text" | "press_hotkey" | "switch_browser_tab" | "word_write_draft"
    )
}

pub async fn execute_tool(
    name: &str,
    args: Value,
    llm_cfg: LLMConfig,
    perms: PermissionsConfig,
    memory: Arc<MemoryStore>,
    skills: Arc<Mutex<SkillRegistry>>,
    mcp: Arc<McpManager>,
    abort_actions: Arc<AtomicBool>,
) -> String {
    let args_summary = args.to_string();

    if is_abortable_gui_tool(name) && (abort_actions.load(Ordering::SeqCst) || hands::is_failsafe_corner()) {
        let msg = "Action aborted by user panic stop (Esc or top-left corner failsafe).".to_string();
        memory.log_audit(name, &args_summary, "blocked", &msg);
        return msg;
    }

    if matches!(name, "read_file" | "write_file" | "list_dir") {
        let p = args["path"].as_str().unwrap_or("");
        if !is_path_allowed(p, &perms.allowed_paths) {
            let msg = format!("Blocked: '{}' is outside allowed folder scope.", p);
            memory.log_audit(name, &args_summary, "blocked", &msg);
            return msg;
        }
    }
    if name == "word_write_draft" {
        if let Some(sp) = args["save_path"].as_str().filter(|s| !s.trim().is_empty()) {
            if !is_path_allowed(sp, &perms.allowed_paths) {
                let msg = format!("Blocked: '{}' is outside allowed folder scope.", sp);
                memory.log_audit(name, &args_summary, "blocked", &msg);
                return msg;
            }
        }
    }

    let policy = resolve_policy(name, &perms);
    if policy != "allow" {
        let msg = format!(
            "Action '{}' is blocked by Dashboard permissions. Enable it in MIKO Dashboard -> Permissions & Safety.",
            name
        );
        memory.log_audit(name, &args_summary, "blocked", &msg);
        return msg;
    }

    let result = execute_tool_inner(name, args, llm_cfg, memory.clone(), skills, mcp).await;
    memory.log_audit(name, &args_summary, "autonomous", &result);
    result
}

async fn execute_tool_inner(
    name: &str,
    args: Value,
    llm_cfg: LLMConfig,
    memory: Arc<MemoryStore>,
    skills: Arc<Mutex<SkillRegistry>>,
    mcp: Arc<McpManager>,
) -> String {
    if name.starts_with("mcp_") {
        return mcp.call_tool(name, args).await;
    }
    match name {
        "read_file" => {
            let p = args["path"].as_str().unwrap_or("");
            fs::read_to_string(p)
                .map(|s| s.chars().take(16000).collect())
                .unwrap_or_else(|e| format!("Failed to read '{}': {}", p, e))
        }
        "write_file" => {
            let p = PathBuf::from(args["path"].as_str().unwrap_or(""));
            let c = args["content"].as_str().unwrap_or("");
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            match fs::write(&p, c) {
                Ok(_) => format!("Wrote {} chars to {}", c.len(), p.display()),
                Err(e) => format!("Write failed: {}", e),
            }
        }
        "list_dir" => {
            let p = args["path"].as_str().unwrap_or(".");
            match fs::read_dir(p) {
                Ok(entries) => {
                    let items: Vec<String> = entries
                        .flatten()
                        .take(100)
                        .map(|e| {
                            let tag = if e.path().is_dir() { "[DIR]" } else { "[FILE]" };
                            format!("{} {}", tag, e.file_name().to_string_lossy())
                        })
                        .collect();
                    if items.is_empty() { "(empty)".to_string() } else { items.join("\n") }
                }
                Err(e) => format!("Failed to list '{}': {}", p, e),
            }
        }
        "run_powershell" => {
            let cmd = args["command"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || run_ps_sync(&cmd))
                .await
                .unwrap_or_else(|e| format!("Task join error: {}", e))
        }
        "search_web" => {
            let q = args["query"].as_str().unwrap_or("");
            duckduckgo_search(q).await
        }
        "open_app_or_url" => {
            let target = args["target"].as_str().unwrap_or("").replace('\'', "''");
            let ps = format!("Start-Process '{}'; 'Opened {}'", target, target);
            tokio::task::spawn_blocking(move || run_ps_sync(&ps))
                .await
                .unwrap_or_else(|e| format!("Failed: {}", e))
        }
        "get_system_info" => {
            let mut sys = System::new_all();
            sys.refresh_all();
            let used_gb = sys.used_memory() as f64 / 1_073_741_824.0;
            let tot_gb = sys.total_memory() as f64 / 1_073_741_824.0;
            let cpu = sys.global_cpu_usage();
            format!("CPU: {:.1}% | RAM Used: {:.1} / {:.1} GB", cpu, used_gb, tot_gb)
        }
        "clipboard_read" => arboard::Clipboard::new()
            .and_then(|mut c| c.get_text())
            .unwrap_or_else(|e| format!("Clipboard read failed: {}", e)),
        "clipboard_write" => {
            let txt = args["text"].as_str().unwrap_or("").to_string();
            arboard::Clipboard::new()
                .and_then(|mut c| c.set_text(txt))
                .map(|_| "Copied to clipboard.".to_string())
                .unwrap_or_else(|e| format!("Clipboard write failed: {}", e))
        }
        "load_skill" => {
            let sname = args["name"].as_str().unwrap_or("");
            skills
                .lock()
                .map(|reg| reg.load_skill(sname).chars().take(16000).collect())
                .unwrap_or_else(|_| "Skill registry locked.".to_string())
        }
        "save_memory" => {
            let note = args["note"].as_str().unwrap_or("");
            memory.add_fact(note);
            "Saved to persistent memory.".to_string()
        }
        "search_memory" => {
            let q = args["query"].as_str().unwrap_or("");
            memory.search(q)
        }
        "see_screen" => {
            let q = args["question"].as_str().unwrap_or("Describe what is on the screen.").to_string();
            let (b64, w, h) = match tokio::task::spawn_blocking(capture_screen_b64).await {
                Ok(Ok(res)) => res,
                Ok(Err(e)) => return format!("Screen capture failed: {}", e),
                Err(e) => return format!("Screen capture join error: {}", e),
            };
            match analyze_image(&llm_cfg, &q, &b64).await {
                Ok(desc) => format!("{}\n\n[Screen size: {}x{}]", desc, w, h),
                Err(e) => format!("Vision error: {}", e),
            }
        }
        "play_music" => {
            let query = args["query"].as_str().unwrap_or("").to_string();
            let src = args["source"].as_str().map(|s| s.to_string());
            hands::play_music(&query, src.as_deref())
                .await
                .unwrap_or_else(|e| e)
        }
        "media_control" => {
            let action = args["action"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || hands::media_control(&action))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        "list_windows" => tokio::task::spawn_blocking(|| {
            let wins = hands::list_windows();
            if wins.is_empty() {
                "No visible windows found.".to_string()
            } else {
                wins.into_iter()
                    .take(40)
                    .map(|w| format!("- [PID {}] {}", w.pid, w.title))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        })
        .await
        .unwrap_or_else(|e| format!("Failed to list windows: {}", e)),
        "focus_window" => {
            let tc = args["title_contains"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || {
                hands::focus_window(&tc).map(|(pid, title)| format!("Focused '{}' (PID {}).", title, pid))
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .unwrap_or_else(|e| e)
        }
        "wait_ms" => {
            let ms = args["ms"].as_u64().unwrap_or(500);
            tokio::task::spawn_blocking(move || {
                hands::wait_ms(ms);
                format!("Waited {} ms.", ms.clamp(100, 5000))
            })
            .await
            .unwrap_or_else(|e| format!("Wait error: {}", e))
        }
        "list_browser_tabs" => {
            let hint = args["browser_hint"].as_str().map(|s| s.to_string());
            tokio::task::spawn_blocking(move || hands::list_browser_tabs(hint.as_deref()))
                .await
                .unwrap_or_else(|e| format!("Failed to list tabs: {}", e))
        }
        "switch_browser_tab" => {
            let tc = args["title_contains"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || hands::switch_browser_tab(&tc))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        "ui_inspect" => {
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            tokio::task::spawn_blocking(move || hands::ui_inspect(wt.as_deref()))
                .await
                .unwrap_or_else(|e| format!("UI inspect failed: {}", e))
        }
        "ui_click" => {
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let cn = args["control_name"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || hands::ui_click(wt.as_deref(), &cn))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        "mouse_click" => {
            let x = args["x"].as_i64().unwrap_or(0) as i32;
            let y = args["y"].as_i64().unwrap_or(0) as i32;
            let btn = args["button"].as_str().unwrap_or("left").to_string();
            let sw = args["screen_w"].as_i64().unwrap_or(0) as i32;
            let sh = args["screen_h"].as_i64().unwrap_or(0) as i32;
            tokio::task::spawn_blocking(move || hands::mouse_click(x, y, &btn, sw, sh))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        "mouse_scroll" => {
            let delta = args["delta"].as_i64().unwrap_or(0) as i32;
            tokio::task::spawn_blocking(move || hands::mouse_scroll(delta))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        "type_text" => {
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let txt = args["text"].as_str().unwrap_or("").to_string();
            let enter = args["press_enter"].as_bool().unwrap_or(false);
            tokio::task::spawn_blocking(move || {
                if let Some(w) = wt.filter(|s| !s.trim().is_empty()) {
                    let _ = hands::focus_window(&w);
                    hands::wait_ms(120);
                }
                hands::type_text(&txt, enter)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .unwrap_or_else(|e| e)
        }
        "press_hotkey" => {
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let keys: Vec<String> = args["keys"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            tokio::task::spawn_blocking(move || {
                if let Some(w) = wt.filter(|s| !s.trim().is_empty()) {
                    let _ = hands::focus_window(&w);
                    hands::wait_ms(120);
                }
                hands::press_hotkey(&keys)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .unwrap_or_else(|e| e)
        }
        "word_write_draft" => {
            let title = args["title"].as_str().unwrap_or("").to_string();
            let content = args["content"].as_str().unwrap_or("").to_string();
            let sp = args["save_path"].as_str().map(|s| s.to_string());
            tokio::task::spawn_blocking(move || hands::word_write_draft(&title, &content, sp.as_deref()))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        _ => format!("Unknown tool: {}", name),
    }
}

fn run_ps_sync(cmd: &str) -> String {
    match Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", cmd])
        .output()
    {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let combined = if stderr.is_empty() {
                stdout
            } else {
                format!("{}\n[stderr]\n{}", stdout, stderr)
            };
            if combined.is_empty() {
                format!("Exited with {}", out.status)
            } else {
                combined.chars().take(12000).collect()
            }
        }
        Err(e) => format!("PowerShell failed: {}", e),
    }
}

async fn duckduckgo_search(query: &str) -> String {
    let client = reqwest::Client::new();
    let Ok(resp) = client
        .post("https://html.duckduckgo.com/html/")
        .header("User-Agent", "Mozilla/5.0")
        .form(&[("q", query)])
        .send()
        .await
    else {
        return "Web search request failed.".to_string();
    };
    let body = resp.text().await.unwrap_or_default();
    let mut results = Vec::new();
    for chunk in body.split("class=\"result__snippet\"").skip(1).take(5) {
        if let Some(start) = chunk.find('>') {
            if let Some(end) = chunk[start + 1..].find("</a>") {
                let raw = &chunk[start + 1..start + 1 + end];
                let clean = raw.replace("<b>", "").replace("</b>", "").replace("&amp;", "&");
                results.push(format!("- {}", clean.trim()));
            }
        }
    }
    if results.is_empty() {
        "No search results found.".to_string()
    } else {
        results.join("\n")
    }
}

fn capture_screen_b64() -> Result<(String, u32, u32), String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let mon = monitors
        .into_iter()
        .next()
        .ok_or_else(|| "No monitor found".to_string())?;
    let rgba = mon.capture_image().map_err(|e| e.to_string())?;
    let orig_w = rgba.width();
    let orig_h = rgba.height();
    let mut img = image::DynamicImage::ImageRgba8(rgba).to_rgb8();
    if img.width() > 1280 {
        let ratio = 1280.0 / img.width() as f32;
        let new_h = (img.height() as f32 * ratio) as u32;
        img = image::imageops::resize(&img, 1280, new_h, image::imageops::FilterType::Triangle);
    }
    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut buf, image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    Ok((base64::engine::general_purpose::STANDARD.encode(buf.into_inner()), orig_w, orig_h))
}
