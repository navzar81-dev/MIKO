use crate::config::{default_tool_policies, LLMConfig, PermissionsConfig};
use crate::hands;
use crate::llm::analyze_image;
use crate::mcp::McpManager;
use crate::memory::MemoryStore;
use crate::skills::SkillRegistry;
use base64::Engine;
use serde_json::{json, Value};
use std::fs;
use std::io::{Cursor, Read};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::System;

#[derive(Debug, Default, Clone)]
pub struct AppSessionContext {
    pub last_app_title: String,
    pub last_media_source: String,
    pub last_media_query: String,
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
            "description": "Play a song, artist, or playlist on YouTube, YouTube Music, or Spotify. Automatically reuses an open YouTube / YouTube Music tab or app in-place without opening duplicate tabs.",
            "parameters": {"type": "object", "properties": {"query": {"type": "string"}, "source": {"type": "string", "description": "youtube, youtube_music, or spotify"}}, "required": ["query"]}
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
            "name": "navigate_browser_tab",
            "description": "Reuse an existing browser tab matching title_contains and navigate it in-place to url (avoids opening duplicate tabs).",
            "parameters": {"type": "object", "properties": {"title_contains": {"type": "string"}, "url": {"type": "string"}}, "required": ["title_contains", "url"]}
        }),
        json!({
            "name": "close_browser_tab",
            "description": "Close an open browser tab matching title_contains.",
            "parameters": {"type": "object", "properties": {"title_contains": {"type": "string"}}, "required": ["title_contains"]}
        }),
        json!({
            "name": "ui_inspect",
            "description": "Inspect clickable UI controls and their center coordinates in a window. Pass optional query (e.g. 'Play' or 'Search') to filter large app windows.",
            "parameters": {"type": "object", "properties": {"window_title": {"type": "string"}, "query": {"type": "string"}}}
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
            "description": "Write a formatted document/report in Microsoft Word (left open for review unless save_path is specified). Set append=true to continue writing inside the currently open Word document.",
            "parameters": {"type": "object", "properties": {"title": {"type": "string"}, "content": {"type": "string"}, "save_path": {"type": "string"}, "append": {"type": "boolean"}}, "required": ["title", "content"]}
        }),
    ]
}

pub struct ToolActionPromptInfo {
    pub title: String,
    pub risk: String, // "safe" | "moderate" | "critical"
    pub message: String,
    pub details: String,
}

pub type PermissionAskFn = Arc<
    dyn Fn(String, Value) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send>>
        + Send
        + Sync,
>;

fn clip_detail(s: &str, max: usize) -> String {
    let clean = s.trim();
    if clean.chars().count() <= max {
        clean.to_string()
    } else {
        format!("{}...", clean.chars().take(max).collect::<String>())
    }
}

pub fn describe_tool_action(name: &str, args: &Value) -> ToolActionPromptInfo {
    if let Some(rest) = name.strip_prefix("mcp_") {
        return ToolActionPromptInfo {
            title: "External Connector Action".to_string(),
            risk: "critical".to_string(),
            message: format!("MIKO wants to run an external connector tool ({}).", rest),
            details: clip_detail(&args.to_string(), 260),
        };
    }

    match name {
        "write_file" => {
            let p = args["path"].as_str().unwrap_or("(unknown path)");
            let len = args["content"].as_str().map(|s| s.chars().count()).unwrap_or(0);
            ToolActionPromptInfo {
                title: "Save or Overwrite a File".to_string(),
                risk: "critical".to_string(),
                message: "MIKO wants to create or overwrite a file on your PC.".to_string(),
                details: format!("File: {}\nSize: {} characters", p, len),
            }
        }
        "run_powershell" => {
            let cmd = args["command"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Run a System Command".to_string(),
                risk: "critical".to_string(),
                message: "MIKO wants to run a Windows PowerShell system command.".to_string(),
                details: format!("Command: {}", clip_detail(cmd, 260)),
            }
        }
        "open_app_or_url" => {
            let target = args["target"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Open an App or Website".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to launch an application, file, or website.".to_string(),
                details: format!("Target: {}", clip_detail(target, 220)),
            }
        }
        "clipboard_write" => {
            let txt = args["text"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Copy Text to Clipboard".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to replace your clipboard text.".to_string(),
                details: format!("Text: {}", clip_detail(txt, 200)),
            }
        }
        "focus_window" => {
            let wt = args["title_contains"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Switch to an App".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to bring a running app window to the front.".to_string(),
                details: format!("Window matching: {}", wt),
            }
        }
        "switch_browser_tab" => {
            let tc = args["title_contains"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Switch Browser Tab".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to switch to another open browser tab.".to_string(),
                details: format!("Tab matching: {}", tc),
            }
        }
        "navigate_browser_tab" => {
            let tc = args["title_contains"].as_str().unwrap_or("");
            let url = args["url"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Open Link in Existing Tab".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to navigate an already-open browser tab to a new address.".to_string(),
                details: format!("Tab: {}\nURL: {}", tc, clip_detail(url, 200)),
            }
        }
        "close_browser_tab" => {
            let tc = args["title_contains"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Close a Browser Tab".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to close an open browser tab.".to_string(),
                details: format!("Tab matching: {}", tc),
            }
        }
        "ui_click" => {
            let ctrl = args["control_name"].as_str().unwrap_or("");
            let win = args["window_title"].as_str().unwrap_or("current foreground window");
            ToolActionPromptInfo {
                title: "Click a Button in an App".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to click a named button or control inside an app.".to_string(),
                details: format!("Control: \"{}\"\nApp: {}", ctrl, if win.is_empty() { "foreground app" } else { win }),
            }
        }
        "mouse_click" => {
            let x = args["x"].as_i64().unwrap_or(0);
            let y = args["y"].as_i64().unwrap_or(0);
            let btn = args["button"].as_str().unwrap_or("left");
            ToolActionPromptInfo {
                title: "Click on Screen".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to move the mouse cursor and click on your screen.".to_string(),
                details: format!("Position: ({}, {}) · Button: {}", x, y, btn),
            }
        }
        "mouse_scroll" => {
            let delta = args["delta"].as_i64().unwrap_or(0);
            ToolActionPromptInfo {
                title: "Scroll on Screen".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to scroll the mouse wheel in the active window.".to_string(),
                details: format!("Scroll amount: {} ({})", delta, if delta >= 0 { "up" } else { "down" }),
            }
        }
        "type_text" => {
            let txt = args["text"].as_str().unwrap_or("");
            let win = args["window_title"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Type on Your Keyboard".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to type text into the active app.".to_string(),
                details: if win.is_empty() {
                    format!("Text: {}", clip_detail(txt, 200))
                } else {
                    format!("App: {}\nText: {}", win, clip_detail(txt, 180))
                },
            }
        }
        "press_hotkey" => {
            let keys: Vec<&str> = args["keys"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            let win = args["window_title"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Press a Keyboard Shortcut".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to press a keyboard shortcut.".to_string(),
                details: if win.is_empty() {
                    format!("Shortcut: {}", keys.join(" + "))
                } else {
                    format!("App: {}\nShortcut: {}", win, keys.join(" + "))
                },
            }
        }
        "word_write_draft" => {
            let title = args["title"].as_str().unwrap_or("(untitled)");
            let save_path = args["save_path"].as_str().unwrap_or("");
            let append = args["append"].as_bool().unwrap_or(false);
            let mode = if !save_path.trim().is_empty() {
                format!("Save to: {}", save_path)
            } else if append {
                "Mode: Append to currently open Word document".to_string()
            } else {
                "Mode: Leave open for your review (unsaved)".to_string()
            };
            ToolActionPromptInfo {
                title: "Write or Edit in Microsoft Word".to_string(),
                risk: "moderate".to_string(),
                message: if append {
                    "MIKO wants to add text to your currently open Microsoft Word document.".to_string()
                } else {
                    "MIKO wants to write a draft in Microsoft Word.".to_string()
                },
                details: format!("Title: {}\n{}", title, mode),
            }
        }
        "read_file" => ToolActionPromptInfo {
            title: "Read a File".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to read a text file from your PC.".to_string(),
            details: format!("File: {}", args["path"].as_str().unwrap_or("")),
        },
        "list_dir" => ToolActionPromptInfo {
            title: "Browse a Folder".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to list files inside a folder.".to_string(),
            details: format!("Folder: {}", args["path"].as_str().unwrap_or("")),
        },
        "get_system_info" => ToolActionPromptInfo {
            title: "Check PC Health".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to read CPU and memory usage.".to_string(),
            details: "Read-only system diagnostics".to_string(),
        },
        "search_web" => ToolActionPromptInfo {
            title: "Search the Web".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to look up information online.".to_string(),
            details: format!("Query: {}", args["query"].as_str().unwrap_or("")),
        },
        "clipboard_read" => ToolActionPromptInfo {
            title: "Read Clipboard".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to read the text currently on your clipboard.".to_string(),
            details: "Read-only clipboard check".to_string(),
        },
        "load_skill" => ToolActionPromptInfo {
            title: "Read a Skill Guide".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to read one of its instruction playbooks.".to_string(),
            details: format!("Skill: {}", args["name"].as_str().unwrap_or("")),
        },
        "save_memory" => ToolActionPromptInfo {
            title: "Remember a Fact".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to save a note to its memory.".to_string(),
            details: format!("Note: {}", clip_detail(args["note"].as_str().unwrap_or(""), 200)),
        },
        "search_memory" => ToolActionPromptInfo {
            title: "Recall Past Notes".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to search saved memory and past chats.".to_string(),
            details: format!("Query: {}", args["query"].as_str().unwrap_or("")),
        },
        "see_screen" => ToolActionPromptInfo {
            title: "Look at Your Screen".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to capture and inspect what is currently on your screen.".to_string(),
            details: format!("Question: {}", clip_detail(args["question"].as_str().unwrap_or(""), 180)),
        },
        "play_music" => ToolActionPromptInfo {
            title: "Play Music".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to play music or a video.".to_string(),
            details: format!(
                "Query: {} ({})",
                args["query"].as_str().unwrap_or(""),
                args["source"].as_str().unwrap_or("youtube")
            ),
        },
        "media_control" => ToolActionPromptInfo {
            title: "Control Music & Volume".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to control playback or volume.".to_string(),
            details: format!("Action: {}", args["action"].as_str().unwrap_or("")),
        },
        "list_windows" => ToolActionPromptInfo {
            title: "See Open Apps".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to list currently open desktop windows.".to_string(),
            details: "Read-only window list".to_string(),
        },
        "wait_ms" => ToolActionPromptInfo {
            title: "Wait Briefly".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to pause briefly while an app loads.".to_string(),
            details: format!("Duration: {} ms", args["ms"].as_u64().unwrap_or(500)),
        },
        "list_browser_tabs" => ToolActionPromptInfo {
            title: "See Open Browser Tabs".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to check which browser tabs are open.".to_string(),
            details: "Read-only tab list".to_string(),
        },
        "ui_inspect" => ToolActionPromptInfo {
            title: "Inspect App Buttons".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to inspect clickable buttons inside a window.".to_string(),
            details: format!(
                "App: {}",
                args["window_title"].as_str().filter(|s| !s.is_empty()).unwrap_or("foreground app")
            ),
        },
        _ => ToolActionPromptInfo {
            title: name.to_string(),
            risk: "moderate".to_string(),
            message: format!("MIKO wants to run '{}'.", name),
            details: clip_detail(&args.to_string(), 220),
        },
    }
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
                .unwrap_or_else(|| "ask".to_string())
        });
    if raw_explicit == "block" {
        return "block".to_string();
    }
    match perms.approval_mode.trim().to_ascii_lowercase().as_str() {
        "block_all" => "block".to_string(),
        "ask_always" => "ask".to_string(),
        "autonomous" => "allow".to_string(),
        _ => {
            if raw_explicit == "allow" {
                "allow".to_string()
            } else {
                "ask".to_string()
            }
        }
    }
}

fn strip_verbatim_prefix(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{}", rest))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p
    }
}

fn canonicalize_with_tail(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        if !existing.pop() {
            break;
        }
    }
    let mut base = if existing.exists() {
        fs::canonicalize(&existing)
            .map(strip_verbatim_prefix)
            .unwrap_or(existing)
    } else {
        existing
    };
    for part in tail.into_iter().rev() {
        base.push(part);
    }
    base
}

fn normalize_path_for_check(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let replaced = if cfg!(windows) {
        trimmed.replace('/', "\\")
    } else {
        trimmed.to_string()
    };
    let mut path = PathBuf::from(&replaced);
    if path.is_relative() {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        path = cwd.join(path);
    }
    let resolved = canonicalize_with_tail(&path);
    let mut out = PathBuf::new();
    for comp in resolved.components() {
        match comp {
            Component::Prefix(p) => {
                if cfg!(windows) {
                    out.push(p.as_os_str().to_string_lossy().to_ascii_lowercase());
                } else {
                    out.push(p.as_os_str());
                }
            }
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if let Some(Component::Normal(_)) = out.components().next_back() {
                    out.pop();
                }
            }
            Component::Normal(s) => {
                if cfg!(windows) {
                    out.push(s.to_string_lossy().to_ascii_lowercase());
                } else {
                    out.push(s);
                }
            }
        }
    }
    Some(out)
}

pub fn is_path_allowed(target: &str, allowed_paths: &[String]) -> bool {
    if allowed_paths.is_empty() {
        return true;
    }
    let Some(norm_target) = normalize_path_for_check(target) else {
        return false;
    };
    allowed_paths
        .iter()
        .filter_map(|p| normalize_path_for_check(p))
        .any(|norm_p| norm_target.starts_with(&norm_p))
}

pub fn kill_process_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    {
        let mut tk = Command::new("taskkill");
        tk.args(["/F", "/T", "/PID", &pid.to_string()]);
        tk.creation_flags(0x0800_0000);
        let _ = tk.output();
    }
}

fn record_session_context(session: &Option<Arc<Mutex<AppSessionContext>>>, name: &str, args: &Value) {
    let Some(sess_arc) = session else {
        return;
    };
    let Ok(mut s) = sess_arc.lock() else {
        return;
    };
    match name {
        "play_music" => {
            let q = args["query"].as_str().unwrap_or("").trim().to_string();
            let src = args["source"].as_str().unwrap_or("youtube").trim().to_string();
            s.last_media_query = q;
            s.last_media_source = src.clone();
            if src.contains("music") {
                s.last_app_title = "YouTube Music".to_string();
            } else if src == "spotify" {
                s.last_app_title = "Spotify".to_string();
            } else {
                s.last_app_title = "YouTube".to_string();
            }
        }
        "focus_window" | "switch_browser_tab" | "navigate_browser_tab" => {
            let t = args["title_contains"].as_str().unwrap_or("").trim();
            if !t.is_empty() {
                s.last_app_title = t.to_string();
            }
        }
        "ui_click" => {
            let wt = args["window_title"].as_str().unwrap_or("").trim();
            if !wt.is_empty() {
                s.last_app_title = wt.to_string();
            }
        }
        "word_write_draft" => {
            s.last_app_title = "Microsoft Word".to_string();
        }
        "open_app_or_url" => {
            let target = args["target"].as_str().unwrap_or("").trim();
            if !target.is_empty() {
                s.last_app_title = target.to_string();
            }
        }
        _ => {}
    }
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
    active_ps_pid: Arc<AtomicU32>,
    ask_permission: Option<PermissionAskFn>,
    session: Option<Arc<Mutex<AppSessionContext>>>,
) -> String {
    let args_summary = args.to_string();

    if abort_actions.load(Ordering::SeqCst) || hands::is_panic_triggered() {
        abort_actions.store(true, Ordering::SeqCst);
        let msg = "Action stopped by user.".to_string();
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
    let exec_mode = if policy == "block" {
        let msg = format!(
            "Action '{}' is blocked by Dashboard permissions. Change it in MIKO Dashboard -> Permissions & Safety.",
            name
        );
        memory.log_audit(name, &args_summary, "blocked", &msg);
        return msg;
    } else if policy == "ask" {
        let Some(ask_fn) = ask_permission else {
            let msg = format!("Action '{}' requires permission, but no prompt handler is available.", name);
            memory.log_audit(name, &args_summary, "blocked", &msg);
            return msg;
        };
        let approved = ask_fn(name.to_string(), args.clone()).await;
        if !approved {
            let msg = "Action cancelled by user.".to_string();
            memory.log_audit(name, &args_summary, "user_denied", &msg);
            return msg;
        }
        "user_approved"
    } else {
        "autonomous"
    };

    let result = execute_tool_inner(
        name,
        args.clone(),
        llm_cfg,
        memory.clone(),
        skills,
        mcp,
        abort_actions,
        active_ps_pid,
    )
    .await;
    record_session_context(&session, name, &args);
    memory.log_audit(name, &args_summary, exec_mode, &result);
    result
}

async fn execute_tool_inner(
    name: &str,
    args: Value,
    llm_cfg: LLMConfig,
    memory: Arc<MemoryStore>,
    skills: Arc<Mutex<SkillRegistry>>,
    mcp: Arc<McpManager>,
    abort_actions: Arc<AtomicBool>,
    active_ps_pid: Arc<AtomicU32>,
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
            tokio::task::spawn_blocking(move || run_ps_sync(&cmd, abort_actions, active_ps_pid, 25))
                .await
                .unwrap_or_else(|e| format!("Task join error: {}", e))
        }
        "search_web" => {
            let q = args["query"].as_str().unwrap_or("");
            duckduckgo_search(q).await
        }
        "open_app_or_url" => {
            let target = args["target"].as_str().unwrap_or("").trim().to_string();
            tokio::task::spawn_blocking(move || open_target_sync(&target))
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
        "navigate_browser_tab" => {
            let tc = args["title_contains"].as_str().unwrap_or("").to_string();
            let url = args["url"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || hands::navigate_browser_tab(&tc, &url))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        "close_browser_tab" => {
            let tc = args["title_contains"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || hands::close_browser_tab(&tc))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        "ui_inspect" => {
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let q = args["query"].as_str().map(|s| s.to_string());
            tokio::task::spawn_blocking(move || hands::ui_inspect(wt.as_deref(), q.as_deref()))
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
            let append = args["append"].as_bool().unwrap_or(false);
            tokio::task::spawn_blocking(move || hands::word_write_draft(&title, &content, sp.as_deref(), append))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(|e| e)
        }
        _ => format!("Unknown tool: {}", name),
    }
}

fn open_target_sync(target: &str) -> String {
    if target.is_empty() {
        return "Provide a target application, file, folder, or URL.".to_string();
    }
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", "Start-Process -FilePath $env:MIKO_TARGET"])
        .env("MIKO_TARGET", target);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    match cmd.output() {
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() && stderr.is_empty() {
                format!("Opened {}", target)
            } else if !stderr.is_empty() {
                stderr.chars().take(12000).collect()
            } else {
                format!("Exited with {}", out.status)
            }
        }
        Err(e) => format!("Failed to open '{}': {}", target, e),
    }
}

fn read_capped_pipe<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let Some(mut r) = pipe else {
            return String::new();
        };
        let mut buf = Vec::with_capacity(8192);
        let mut tmp = [0u8; 4096];
        while buf.len() < 65536 {
            match r.read(&mut tmp) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let take = n.min(65536 - buf.len());
                    buf.extend_from_slice(&tmp[..take]);
                }
            }
        }
        String::from_utf8_lossy(&buf).trim().to_string()
    })
}

pub fn run_ps_sync(
    cmd: &str,
    abort_actions: Arc<AtomicBool>,
    active_ps_pid: Arc<AtomicU32>,
    timeout_secs: u64,
) -> String {
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command", cmd])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);

    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => return format!("PowerShell failed: {}", e),
    };

    let pid = child.id();
    active_ps_pid.store(pid, Ordering::SeqCst);
    let out_handle = read_capped_pipe(child.stdout.take());
    let err_handle = read_capped_pipe(child.stderr.take());
    let started = Instant::now();
    let max_wait = Duration::from_secs(timeout_secs.max(1));

    let exit_status = loop {
        if abort_actions.load(Ordering::SeqCst) || hands::is_panic_triggered() {
            abort_actions.store(true, Ordering::SeqCst);
            kill_process_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
            active_ps_pid.store(0, Ordering::SeqCst);
            return "Action stopped by user.".to_string();
        }
        if started.elapsed() >= max_wait {
            kill_process_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
            active_ps_pid.store(0, Ordering::SeqCst);
            return format!(
                "Error: PowerShell command timed out after {}s and was terminated (possible endless loop).",
                timeout_secs
            );
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(_) => break None,
        }
    };

    active_ps_pid.store(0, Ordering::SeqCst);
    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    let combined = if stderr.is_empty() {
        stdout
    } else if stdout.is_empty() {
        format!("[stderr]\n{}", stderr)
    } else {
        format!("{}\n[stderr]\n{}", stdout, stderr)
    };
    if combined.is_empty() {
        match exit_status {
            Some(st) => format!("Exited with {}", st),
            None => "Exited cleanly".to_string(),
        }
    } else {
        combined.chars().take(12000).collect()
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
