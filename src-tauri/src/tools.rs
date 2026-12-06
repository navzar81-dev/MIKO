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
            "name": "fetch_webpage",
            "description": "Fetch and read clean text content from a public http/https webpage without opening a browser.",
            "parameters": {"type": "object", "properties": {"url": {"type": "string"}}, "required": ["url"]}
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
        "fetch_webpage" => ToolActionPromptInfo {
            title: "Read a Webpage".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to fetch text from a webpage without opening a browser.".to_string(),
            details: format!("URL: {}", clip_detail(args["url"].as_str().unwrap_or(""), 160)),
        },
        _ => ToolActionPromptInfo {
            title: name.to_string(),
            risk: "moderate".to_string(),
            message: format!("MIKO wants to run '{}'.", name),
            details: clip_detail(&args.to_string(), 220),
        },
    }
}

pub fn is_parallel_safe_read_tool(name: &str, perms: &PermissionsConfig) -> bool {
    if resolve_policy(name, perms) != "allow" {
        return false;
    }
    matches!(
        name,
        "read_file"
            | "list_dir"
            | "get_system_info"
            | "search_web"
            | "fetch_webpage"
            | "clipboard_read"
            | "load_skill"
            | "search_memory"
            | "list_windows"
            | "list_browser_tabs"
            | "ui_inspect"
    )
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
    let open_blocked = perms
        .tool_policies
        .get("open_app_or_url")
        .map(|v| v == "block")
        .unwrap_or(false)
        || perms.approval_mode.trim().eq_ignore_ascii_case("block_all");
    if open_blocked && matches!(name, "play_music" | "navigate_browser_tab") {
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

pub fn filter_schemas_by_policy(schemas: Vec<Value>, perms: &PermissionsConfig) -> Vec<Value> {
    schemas
        .into_iter()
        .filter(|s| {
            s["name"]
                .as_str()
                .map(|n| resolve_policy(n, perms) != "block")
                .unwrap_or(true)
        })
        .collect()
}

pub fn build_permissions_prompt_summary(perms: &PermissionsConfig) -> String {
    let mut names: Vec<String> = tool_schemas()
        .into_iter()
        .filter_map(|s| s["name"].as_str().map(|n| n.to_string()))
        .collect();
    for k in perms.tool_policies.keys() {
        if !names.iter().any(|n| n == k) {
            names.push(k.clone());
        }
    }

    let mut allowed_items: Vec<String> = Vec::new();
    let mut blocked_items: Vec<String> = Vec::new();
    for n in &names {
        let pol = resolve_policy(n, perms);
        let title = describe_tool_action(n, &json!({})).title;
        if pol == "block" {
            blocked_items.push(format!("- {} (`{}`)", title, n));
        } else {
            let tag = if pol == "allow" { "ALLOW" } else { "ASK" };
            allowed_items.push(format!("- {} (`{}`): {}", title, n, tag));
        }
    }

    let open_blocked = resolve_policy("open_app_or_url", perms) == "block";
    let write_blocked = resolve_policy("write_file", perms) == "block";
    let mut notes = Vec::new();
    if open_blocked {
        notes.push("- Because 'Open an App or Website' (`open_app_or_url`) is BLOCKED: you CANNOT open apps, programs, or URLs via `open_app_or_url`, `play_music`, `navigate_browser_tab`, `word_write_draft` (unless Microsoft Word is already open), or `run_powershell` (`Start-Process`, `Invoke-Item`, browser/Office executables, or URLs).".to_string());
    } else {
        notes.push("- Opening apps/websites (`open_app_or_url`) is CURRENTLY AVAILABLE. To open a fresh browser window or new browser tab (even if `press_hotkey` is Blocked), call `open_app_or_url` (e.g. `target=\"https://www.google.com\"` or `target=\"msedge\"`) instead of telling the user to press Ctrl+T.".to_string());
    }
    if write_blocked {
        notes.push("- Because 'Save or Overwrite a File' (`write_file`) is BLOCKED: you CANNOT write or save files via `write_file`, `run_powershell`, or `word_write_draft` (`save_path`).".to_string());
    }

    let allowed_block = if allowed_items.is_empty() {
        "- None (all actions are blocked).".to_string()
    } else {
        allowed_items.join("\n")
    };
    let blocked_block = if blocked_items.is_empty() {
        "- None (no tools are currently set to Block).".to_string()
    } else {
        blocked_items.join("\n")
    };
    let notes_block = format!("\nLive policy notes:\n{}", notes.join("\n"));

    format!(
        "Current approval mode: `{}`.\nAllowed / Available actions right now (YOU CAN CALL THESE):\n{}\n\nBlocked actions (STRICTLY FORBIDDEN right now):\n{}{}\n\nLIVE SYNC RULE: Dashboard permissions can change between turns. IGNORE any earlier chat messages where you previously said an action was blocked or allowed — THIS live section is the ONLY authoritative source. If a tool is listed under Allowed / Available above (such as `open_app_or_url`), you MUST call it when requested — never refuse based on earlier turns or claim permissions haven't synced.\nSTRICT ANTI-BYPASS RULE: Answer any user question about your permissions strictly from THIS live section (never assume permissions from earlier chat turns). When an action is BLOCKED above, refuse clearly and tell the user which setting to change in MIKO Dashboard -> Permissions & Safety. NEVER attempt workarounds via `run_powershell`, `play_music`, `navigate_browser_tab`, `word_write_draft`, or keyboard shortcuts.",
        perms.approval_mode, allowed_block, blocked_block, notes_block
    )
}

pub fn is_stale_permission_refusal(role: &str, content: &str) -> bool {
    if role != "assistant" {
        return false;
    }
    let lower = content.to_ascii_lowercase();
    if lower.contains("permissions & safety")
        || lower.contains("strictly blocked from")
        || lower.contains("actively blocking me")
        || lower.contains("until the state syncs up")
    {
        return true;
    }
    lower.contains("dashboard")
        && (lower.contains("currently blocked")
            || lower.contains("set to block")
            || lower.contains("set to **block**")
            || lower.contains("permission block")
            || lower.contains("action guardrails"))
}

fn extract_segment_heads(cmd: &str) -> Vec<String> {
    let mut heads = Vec::new();
    for seg in cmd.split([';', '\n', '\r', '|', '&']) {
        let mut s = seg.trim_start();
        while let Some(rest) = s.strip_prefix(['.', '&']) {
            s = rest.trim_start();
        }
        if s.is_empty() {
            continue;
        }
        let first_tok = if let Some(after_q) = s.strip_prefix('"') {
            after_q.split('"').next().unwrap_or("")
        } else if let Some(after_q) = s.strip_prefix('\'') {
            after_q.split('\'').next().unwrap_or("")
        } else {
            s.split_whitespace().next().unwrap_or("")
        };
        let leaf = first_tok
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let stem = leaf
            .strip_suffix(".exe")
            .or_else(|| leaf.strip_suffix(".cmd"))
            .or_else(|| leaf.strip_suffix(".bat"))
            .or_else(|| leaf.strip_suffix(".ps1"))
            .unwrap_or(&leaf);
        if !stem.is_empty() {
            heads.push(stem.to_string());
        }
    }
    heads
}

fn has_file_redirection(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'>' {
            let after = lower[i + 1..].trim_start_matches('>').trim_start();
            if after.is_empty()
                || after.starts_with("$null")
                || after.starts_with("null")
                || after.starts_with('&')
            {
                continue;
            }
            return true;
        }
    }
    false
}

pub fn check_powershell_policy_bypass(cmd: &str, perms: &PermissionsConfig) -> Option<String> {
    let lower = cmd.to_ascii_lowercase();
    let heads = extract_segment_heads(cmd);

    if resolve_policy("open_app_or_url", perms) == "block" {
        let launch_patterns = [
            "start-process",
            "invoke-item",
            "shellexecute",
            "shell.application",
            "wscript.shell",
            "diagnostics.process]::start",
            "-comobject",
            "rundll32",
            "mshta",
            "cmd /c start",
            "cmd.exe /c start",
            "http://",
            "https://",
            "microsoft-edge:",
            "spotify:",
            "ms-settings:",
            "mailto:",
            "file://",
        ];
        let launch_heads = [
            "start", "saps", "ii", "explorer", "winword", "excel", "powerpnt", "msedge", "chrome",
            "firefox", "brave", "opera", "vivaldi", "notepad", "wordpad", "calc", "mspaint",
            "spotify", "outlook", "onenote", "teams", "discord", "slack", "code", "vlc",
            "wmplayer",
        ];
        if launch_patterns.iter().any(|p| lower.contains(p))
            || heads.iter().any(|h| launch_heads.contains(&h.as_str()))
        {
            return Some(
                "[PERMISSION_BLOCKED] Action 'run_powershell' blocked: launching apps or websites is disabled because 'Open an App or Website' is set to Block in MIKO Dashboard -> Permissions & Safety. Do NOT try alternative tools or workarounds."
                    .to_string(),
            );
        }
    }

    if resolve_policy("write_file", perms) == "block" {
        let write_patterns = [
            "set-content",
            "add-content",
            "out-file",
            "new-item",
            "::writealltext",
            "::writeallbytes",
            "::writealllines",
            "streamwriter",
            "export-csv",
            "export-clixml",
        ];
        if write_patterns.iter().any(|p| lower.contains(p)) || has_file_redirection(&lower) {
            return Some(
                "[PERMISSION_BLOCKED] Action 'run_powershell' blocked: writing files is disabled because 'Save or Overwrite a File' is set to Block in MIKO Dashboard -> Permissions & Safety. Do NOT try alternative tools or workarounds."
                    .to_string(),
            );
        }
    }

    if resolve_policy("press_hotkey", perms) == "block" {
        let key_patterns = ["sendkeys", "keybd_event", "sendinput"];
        if key_patterns.iter().any(|p| lower.contains(p)) {
            return Some(
                "[PERMISSION_BLOCKED] Action 'run_powershell' blocked: sending keyboard shortcuts is disabled because 'Press a Keyboard Shortcut' is set to Block in MIKO Dashboard -> Permissions & Safety. Do NOT try alternative tools or workarounds."
                    .to_string(),
            );
        }
    }

    None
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
    if policy == "block" {
        let msg = format!(
            "[PERMISSION_BLOCKED] Action '{}' is blocked by Dashboard permissions. Do NOT try alternative tools or PowerShell workarounds. Change it in MIKO Dashboard -> Permissions & Safety.",
            name
        );
        memory.log_audit(name, &args_summary, "blocked", &msg);
        return msg;
    }

    if name == "run_powershell" {
        let cmd = args["command"].as_str().unwrap_or("");
        if let Some(msg) = check_powershell_policy_bypass(cmd, &perms) {
            memory.log_audit(name, &args_summary, "blocked", &msg);
            return msg;
        }
    }

    if name == "word_write_draft" {
        if let Some(sp) = args["save_path"].as_str().filter(|s| !s.trim().is_empty()) {
            let _ = sp;
            if resolve_policy("write_file", &perms) == "block" {
                let msg = "[PERMISSION_BLOCKED] Saving a Word file to disk is disabled because 'Save or Overwrite a File' is set to Block in MIKO Dashboard -> Permissions & Safety. Do NOT try alternative tools or workarounds.".to_string();
                memory.log_audit(name, &args_summary, "blocked", &msg);
                return msg;
            }
        }
    }

    let allow_launch = resolve_policy("open_app_or_url", &perms) != "block";

    let exec_mode = if policy == "ask" {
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
        allow_launch,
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
    allow_launch: bool,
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
        "fetch_webpage" => {
            let url = args["url"].as_str().unwrap_or("").trim();
            fetch_webpage_async(url).await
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
            hands::play_music(&query, src.as_deref(), allow_launch)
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
            tokio::task::spawn_blocking(move || hands::word_write_draft(&title, &content, sp.as_deref(), append, allow_launch))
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

pub fn is_safe_fetch_url(raw_url: &str) -> Result<(), String> {
    let u = raw_url.trim();
    let lower = u.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return Err("Blocked: only http:// and https:// URLs are allowed.".to_string());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(stripped) = host_port.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return Err("Blocked: URL has no valid host.".to_string());
    }
    if host == "localhost"
        || host.ends_with(".local")
        || host == "0.0.0.0"
        || host == "::1"
        || host == "::"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
    {
        return Err(format!("Blocked: private or local host '{}' cannot be fetched.", host));
    }
    if let Some(after_172) = host.strip_prefix("172.") {
        if let Some(second) = after_172.split('.').next().and_then(|s| s.parse::<u8>().ok()) {
            if (16..=31).contains(&second) {
                return Err(format!("Blocked: private network host '{}' cannot be fetched.", host));
            }
        }
    }
    Ok(())
}

fn strip_tag_block(input: &str, tag: &str) -> String {
    let open_pat = format!("<{}", tag);
    let close_pat = format!("</{}>", tag);
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let lower = rest.to_ascii_lowercase();
        let Some(start) = lower.find(&open_pat) else {
            out.push_str(rest);
            break;
        };
        let after_tag = lower.as_bytes().get(start + open_pat.len()).copied();
        let valid_boundary = matches!(after_tag, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/'));
        if !valid_boundary {
            let advance = start + open_pat.len();
            out.push_str(&rest[..advance]);
            rest = &rest[advance..];
            continue;
        }
        out.push_str(&rest[..start]);
        if let Some(end_rel) = lower[start..].find(&close_pat) {
            rest = &rest[start + end_rel + close_pat.len()..];
        } else {
            break;
        }
    }
    out
}

pub fn html_to_clean_text(html: &str) -> String {
    let lower_orig = html.to_ascii_lowercase();
    let mut title = String::new();
    if let Some(ts) = lower_orig.find("<title>") {
        if let Some(te) = lower_orig[ts + 7..].find("</title>") {
            title = html[ts + 7..ts + 7 + te].trim().to_string();
        }
    }

    let mut s = strip_tag_block(html, "script");
    s = strip_tag_block(&s, "style");
    s = strip_tag_block(&s, "noscript");
    s = strip_tag_block(&s, "svg");

    let mut plain = String::with_capacity(s.len().min(32000));
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in s.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
        } else if ch == '>' && in_tag {
            in_tag = false;
            let t = tag_buf.trim().to_ascii_lowercase();
            if t.starts_with("br")
                || t.starts_with("/p")
                || t.starts_with("/div")
                || t.starts_with("/li")
                || t.starts_with("/tr")
                || t.starts_with("/h1")
                || t.starts_with("/h2")
                || t.starts_with("/h3")
            {
                plain.push('\n');
            } else {
                plain.push(' ');
            }
        } else if in_tag {
            if tag_buf.len() < 24 {
                tag_buf.push(ch);
            }
        } else {
            plain.push(ch);
        }
    }

    let decoded = plain
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");

    let lines: Vec<String> = decoded
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    let body: String = lines.join("\n").chars().take(10000).collect();
    if title.is_empty() {
        body
    } else if body.is_empty() {
        format!("Title: {}", title)
    } else {
        format!("Title: {}\n\n{}", title, body)
    }
}

async fn fetch_webpage_async(url: &str) -> String {
    if let Err(e) = is_safe_fetch_url(url) {
        return e;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("MIKO/1.3")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let mut resp = match client.get(url).send().await {
        Ok(r) => r,
        Err(e) => return format!("Error fetching URL: {}", e),
    };
    if !resp.status().is_success() {
        return format!("Error: HTTP {} from {}", resp.status(), url);
    }
    let mut bytes = Vec::with_capacity(65536);
    while let Ok(Some(chunk)) = resp.chunk().await {
        let take = chunk.len().min(524_288_usize.saturating_sub(bytes.len()));
        bytes.extend_from_slice(&chunk[..take]);
        if bytes.len() >= 524_288 {
            break;
        }
    }
    let raw = String::from_utf8_lossy(&bytes);
    let cleaned = html_to_clean_text(&raw);
    if cleaned.is_empty() {
        "Page loaded but contained no readable text.".to_string()
    } else {
        cleaned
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
