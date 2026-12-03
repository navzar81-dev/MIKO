use crate::config::{LLMConfig, PermissionsConfig};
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
            "description": "Ask user permission via a Windows popup, then capture and analyze the screen.",
            "parameters": {"type": "object", "properties": {"question": {"type": "string"}}, "required": ["question"]}
        }),
    ]
}

pub fn resolve_policy(name: &str, perms: &PermissionsConfig) -> String {
    let explicit = perms
        .tool_policies
        .get(name)
        .map(|s| s.as_str())
        .unwrap_or("ask");
    if explicit == "block" {
        return "block".to_string();
    }
    match perms.approval_mode.as_str() {
        "ask_always" => "ask".to_string(),
        "autonomous" => "allow".to_string(),
        _ => explicit.to_string(),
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

pub async fn execute_tool(
    name: &str,
    args: Value,
    llm_cfg: LLMConfig,
    perms: PermissionsConfig,
    memory: Arc<MemoryStore>,
    skills: Arc<Mutex<SkillRegistry>>,
    mcp: Arc<McpManager>,
) -> String {
    let args_summary = args.to_string();

    if matches!(name, "read_file" | "write_file" | "list_dir") {
        let p = args["path"].as_str().unwrap_or("");
        if !is_path_allowed(p, &perms.allowed_paths) {
            let msg = format!("Blocked: '{}' is outside allowed folder scope.", p);
            memory.log_audit(name, &args_summary, "blocked", &msg);
            return msg;
        }
    }

    let policy = resolve_policy(name, &perms);
    let mut execution_mode = "autonomous";
    if policy == "block" {
        let msg = format!("Action '{}' is blocked by user permission policy.", name);
        memory.log_audit(name, &args_summary, "blocked", &msg);
        return msg;
    }
    if policy == "ask" {
        let tool_owned = name.to_string();
        let args_owned: String = args_summary.chars().take(180).collect();
        let approved = tokio::task::spawn_blocking(move || {
            if tool_owned == "see_screen" {
                ask_screen_permission()
            } else {
                ask_tool_permission(&tool_owned, &args_owned)
            }
        })
        .await
        .unwrap_or(false);
        if !approved {
            let msg = format!("Action '{}' was declined by the user.", name);
            memory.log_audit(name, &args_summary, "user_denied", &msg);
            return msg;
        }
        execution_mode = "user_approved";
    }

    let result = execute_tool_inner(name, args, llm_cfg, memory.clone(), skills, mcp).await;
    memory.log_audit(name, &args_summary, execution_mode, &result);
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
            let b64 = match tokio::task::spawn_blocking(capture_screen_b64).await {
                Ok(Ok(s)) => s,
                Ok(Err(e)) => return format!("Screen capture failed: {}", e),
                Err(e) => return format!("Screen capture join error: {}", e),
            };
            analyze_image(&llm_cfg, &q, &b64)
                .await
                .unwrap_or_else(|e| format!("Vision error: {}", e))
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

fn ask_tool_permission(tool_name: &str, args_preview: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    };
    let msg = format!(
        "MIKO is requesting permission to run:\n\nTool: {}\nArgs: {}\n\nAllow this action?",
        tool_name, args_preview
    );
    let text: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    let caption: Vec<u16> = "MIKO — Action Permission\0".encode_utf16().collect();
    let res = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    res == IDYES
}

fn ask_screen_permission() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    };
    let text: Vec<u16> = "MIKO is requesting permission to capture and view your current screen.\n\nAllow this one-time screenshot?\0"
        .encode_utf16()
        .collect();
    let caption: Vec<u16> = "MIKO — Screen Vision Permission\0"
        .encode_utf16()
        .collect();
    let res = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    res == IDYES
}

fn capture_screen_b64() -> Result<String, String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let mon = monitors
        .into_iter()
        .next()
        .ok_or_else(|| "No monitor found".to_string())?;
    let rgba = mon.capture_image().map_err(|e| e.to_string())?;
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
    Ok(base64::engine::general_purpose::STANDARD.encode(buf.into_inner()))
}
