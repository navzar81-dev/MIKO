use crate::config::{
    default_tool_policies, normalize_execution_mode, LLMConfig, PermissionsConfig, PrivacyConfig,
    SearchConfig,
};
use crate::hands;
use crate::llm::analyze_image_with_usage;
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
            "description": "Search the open internet for live information (returns numbered titles, direct URLs, publication dates, and snippets). Always use this for products, releases, specs, prices, software versions, news, or post-2024 facts. Set deep=true to also fetch full page excerpts from the top results.",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Concise web search query"},
                    "deep": {"type": "boolean", "description": "If true, automatically fetches text excerpts from top direct URLs"}
                },
                "required": ["query"]
            }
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
            "name": "search_skills",
            "description": "Search all indexed MIKO skills (bundled, custom, and local .agents/skills) by keyword or topic (e.g. 'presentation slides', 'threejs 3d', 'frontend design', 'charts', 'pptx') before loading one with load_skill.",
            "parameters": {"type": "object", "properties": {"query": {"type": "string", "description": "Keywords or goal to match"}, "limit": {"type": "integer", "description": "Max matches to return (default 8, max 20)"}}, "required": ["query"]}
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
            "description": "Capture and describe what is currently on screen (returns visual description; do NOT guess pixel coordinates from its prose — use click_text for text or locate_on_screen for icons).",
            "parameters": {"type": "object", "properties": {"question": {"type": "string"}}, "required": ["question"]}
        }),
        json!({
            "name": "find_text_on_screen",
            "description": "Search visible screen text via offline Windows OCR and return exact pixel bounding boxes and center (x, y) coordinates. Pass empty query to list visible text in a region.",
            "parameters": {"type": "object", "properties": {"query": {"type": "string"}, "region": {"type": "string", "description": "Optional screen region filter: left, right, top, bottom, center"}}, "required": ["query"]}
        }),
        json!({
            "name": "click_text",
            "description": "Find and click a UI item using a 3-tier cascade: (1) offline Windows OCR, (2) Windows UI Automation (Name, AutomationId, HelpText, Invoke/Select/Toggle/ExpandCollapse control patterns), and (3) window-scoped 2-stage vision grounding for unlabeled icons/thumbnails. If all tiers miss, returns discovered UIA controls and window bounds for immediate ui_click or window-relative mouse_click.",
            "parameters": {"type": "object", "properties": {"text": {"type": "string"}, "button": {"type": "string", "description": "left, right, or double"}, "occurrence": {"type": "integer", "description": "1-based match index if multiple lines match (default 1)"}, "region": {"type": "string", "description": "Optional region filter: left, right, top, bottom, center, top-left, top-right, bottom-left, bottom-right"}, "window_title": {"type": "string", "description": "Optional window title to focus and scope to first"}}, "required": ["text"]}
        }),
        json!({
            "name": "locate_on_screen",
            "description": "Locate a visual icon, unlabeled button, photo thumbnail, or graphic element using window-scoped calibrated 2-stage vision grounding and return exact physical (x, y) pixel coordinates ready for mouse_click.",
            "parameters": {"type": "object", "properties": {"target": {"type": "string", "description": "Clear visual description of the element to locate"}, "window_title": {"type": "string", "description": "Optional window title to scope vision crop to"}, "region": {"type": "string", "description": "Optional quadrant/region crop: left, right, top, bottom, center, top-left, top-right, bottom-left, bottom-right"}}, "required": ["target"]}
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
            "name": "list_displays",
            "description": "List all connected Windows displays with physical origin (x, y), resolution, DPI scale factor, primary work area, and virtual desktop bounds.",
            "parameters": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "manage_window",
            "description": "Arrange, resize, move, or snap a Windows application window (maximize, minimize, restore, snap_left, snap_right, snap_top_left, snap_top_right, snap_bottom_left, snap_bottom_right, center, move_resize). Omit title_contains to act on the active non-MIKO window.",
            "parameters": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "description": "maximize, minimize, restore, snap_left, snap_right, snap_top_left, snap_top_right, snap_bottom_left, snap_bottom_right, center, or move_resize"},
                    "title_contains": {"type": "string", "description": "Optional partial window title (defaults to active window)"},
                    "x": {"type": "integer", "description": "Left X coordinate for move_resize"},
                    "y": {"type": "integer", "description": "Top Y coordinate for move_resize"},
                    "width": {"type": "integer", "description": "Width in pixels for move_resize"},
                    "height": {"type": "integer", "description": "Height in pixels for move_resize"},
                    "monitor": {"type": "integer", "description": "Optional 0-based display index from list_displays"}
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "wait_for_ui",
            "description": "Poll natively in a single call until a window title, visible OCR text, or UIA control appears on screen (avoids burning extra turns on wait_ms loops).",
            "parameters": {
                "type": "object",
                "properties": {
                    "kind": {"type": "string", "description": "window, text, or control"},
                    "target": {"type": "string", "description": "Substring of window title, on-screen text, or UI control name to wait for"},
                    "window_title": {"type": "string", "description": "Optional window title when kind='control'"},
                    "timeout_ms": {"type": "integer", "description": "Max wait time in ms (500 to 15000, default 5000)"}
                },
                "required": ["kind", "target"]
            }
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
            "description": "Close an open browser tab matching title_contains, or pass empty string / 'active' to close the currently active browser tab.",
            "parameters": {"type": "object", "properties": {"title_contains": {"type": "string"}}, "required": ["title_contains"]}
        }),
        json!({
            "name": "ui_inspect",
            "description": "Inspect clickable UI controls (including unlabeled buttons/thumbnails) in a window via Windows UI Automation. Returns window rect=(x, y, w x h), Name, [id=AutomationId], [help=HelpText], [patterns=Invoke/Select/Toggle/Expand], center (cx, cy), and window-relative rel=(rx, ry). Set dom_only=true in browsers to inspect web page DOM only.",
            "parameters": {"type": "object", "properties": {"window_title": {"type": "string"}, "query": {"type": "string"}, "dom_only": {"type": "boolean"}}}
        }),
        json!({
            "name": "ui_click",
            "description": "Click or invoke a UI control in window_title via Windows UI Automation (Invoke/Select/Toggle/ExpandCollapse control patterns or center click). Matches Name, AutomationId (pass 'id:<AutomationId>' for unlabeled controls), HelpText, or corner hints like 'bottom right thumbnail'.",
            "parameters": {"type": "object", "properties": {"window_title": {"type": "string"}, "control_name": {"type": "string"}}, "required": ["control_name"]}
        }),
        json!({
            "name": "mouse_click",
            "description": "Click either at absolute screen pixels (x, y) OR relative to a window using window_title + exact pixel offsets (offset_x, offset_y — negative values count inward from the right/bottom edge, e.g. offset_x=-52, offset_y=-52) or normalized ratios (rel_x, rel_y in 0.0..1.0).",
            "parameters": {"type": "object", "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}, "button": {"type": "string"}, "screen_w": {"type": "integer"}, "screen_h": {"type": "integer"}, "window_title": {"type": "string", "description": "Window to anchor relative clicks against (defaults to active foreground window)"}, "rel_x": {"type": "number", "description": "Window-relative X ratio (0.0=left edge .. 1.0=right edge)"}, "rel_y": {"type": "number", "description": "Window-relative Y ratio (0.0=top edge .. 1.0=bottom edge)"}, "offset_x": {"type": "integer", "description": "Exact pixel X offset from window left (>=0) or inward from right edge (<0)"}, "offset_y": {"type": "integer", "description": "Exact pixel Y offset from window top (>=0) or inward from bottom edge (<0)"}}}
        }),
        json!({
            "name": "mouse_drag",
            "description": "Smoothly drag the mouse from (from_x, from_y) to (to_x, to_y) with left (default) or right button. Automatically aborts and releases if user moves the physical mouse or presses Esc.",
            "parameters": {
                "type": "object",
                "properties": {
                    "from_x": {"type": "integer"},
                    "from_y": {"type": "integer"},
                    "to_x": {"type": "integer"},
                    "to_y": {"type": "integer"},
                    "button": {"type": "string", "description": "left (default) or right"},
                    "duration_ms": {"type": "integer", "description": "Smooth drag duration in ms (120 to 2000, default 320)"},
                    "screen_w": {"type": "integer"},
                    "screen_h": {"type": "integer"}
                },
                "required": ["from_x", "from_y", "to_x", "to_y"]
            }
        }),
        json!({
            "name": "mouse_scroll",
            "description": "Scroll mouse wheel vertically (default: positive = up, negative = down) or horizontally (direction='horizontal': positive = right, negative = left).",
            "parameters": {"type": "object", "properties": {"delta": {"type": "integer"}, "direction": {"type": "string", "description": "vertical (default) or horizontal"}}, "required": ["delta"]}
        }),
        json!({
            "name": "type_text",
            "description": "Type text into the currently focused cursor position in the active window and optionally press Enter.",
            "parameters": {"type": "object", "properties": {"text": {"type": "string"}, "press_enter": {"type": "boolean"}, "window_title": {"type": "string"}}, "required": ["text"]}
        }),
        json!({
            "name": "type_into_field",
            "description": "Atomically focus a specific labeled input field (e.g. 'To', 'Subject', 'Message Body', 'Search') via Windows UIA -> OCR -> 2-stage zoom vision, verify focus, and type text into it cleanly. Preferred over separate click + type_text calls for forms and emails.",
            "parameters": {
                "type": "object",
                "properties": {
                    "field": {"type": "string", "description": "Visible label or ARIA/UIA name of the input field (e.g. 'To', 'Subject', 'Message Body', 'Search')"},
                    "text": {"type": "string", "description": "Text to type into the field"},
                    "press_enter": {"type": "boolean", "description": "Optional: press Enter after typing (default false)"},
                    "clear_first": {"type": "boolean", "description": "Optional: select all and clear existing field text before typing (default false)"},
                    "window_title": {"type": "string", "description": "Optional window title to focus first"}
                },
                "required": ["field", "text"]
            }
        }),
        json!({
            "name": "press_hotkey",
            "description": "Press a keyboard shortcut such as [\"ctrl\", \"s\"] or [\"alt\", \"tab\"].",
            "parameters": {"type": "object", "properties": {"keys": {"type": "array", "items": {"type": "string"}}, "window_title": {"type": "string"}}, "required": ["keys"]}
        }),
        json!({
            "name": "publish_to_canvas",
            "description": "Publish a formatted Markdown report, itinerary, comparison table, or plan directly into MIKO's Workspace Canvas for the user to review first. ALWAYS use this for itineraries, tables, plans, or when the user mentions 'canvas' or 'workspace'—unless the user explicitly asks for Microsoft Word.",
            "parameters": {"type": "object", "properties": {"title": {"type": "string", "description": "Short report/itinerary title"}, "markdown": {"type": "string", "description": "Full GitHub-flavored Markdown content (with headings, | tables |, bullets, and links)"}}, "required": ["title", "markdown"]}
        }),
        json!({
            "name": "publish_html_preview",
            "description": "Publish an interactive HTML/CSS/JS presentation, Three.js 3D scene, animated website, or Chart.js/D3 dashboard directly into MIKO Workspace Canvas Live Preview (and save a copy to Documents\\MIKO Previews).",
            "parameters": {"type": "object", "properties": {"title": {"type": "string", "description": "Short title for the presentation or interactive page"}, "html": {"type": "string", "description": "Complete self-contained HTML5 document (<!DOCTYPE html>...)"}, "summary": {"type": "string", "description": "Optional brief Markdown notes or outline for the Notes tab"}}, "required": ["title", "html"]}
        }),
        json!({
            "name": "create_visual_preview",
            "description": "PREFERRED for any graph, rounded gradient bar chart, KPI dashboard, infographic, or interactive multi-slide presentation. Delegates visual design to MIKO Visual Studio (using your main Brain model + Nordic Slate glass design system) and renders it live inside MIKO Workspace Canvas.",
            "parameters": {
                "type": "object",
                "properties": {
                    "title": {"type": "string", "description": "Short title for the visual or deck"},
                    "request": {"type": "string", "description": "Visual style, layout, rounding, colors, and slide/chart instructions"},
                    "data": {"type": "string", "description": "Exact labels, numbers, metrics, or markdown table to visualize"},
                    "kind": {"type": "string", "enum": ["chart", "dashboard", "presentation", "infographic", "3d"]}
                },
                "required": ["title", "request"]
            }
        }),
        json!({
            "name": "update_task_list",
            "description": "Create or update the live visual Task Checklist shown in MIKO Workspace and Bento Drawer whenever the user gives 2 or more tasks in one request. Set the active item status='running', finished items 'done', and upcoming items 'queued'.",
            "parameters": {
                "type": "object",
                "properties": {
                    "tasks": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": {"type": "string"},
                                "title": {"type": "string"},
                                "status": {"type": "string", "enum": ["queued", "running", "done", "failed", "stopped"]}
                            },
                            "required": ["title", "status"]
                        }
                    }
                },
                "required": ["tasks"]
            }
        }),
        json!({
            "name": "browser_task",
            "description": "PREFERRED for ANY multi-step website task, booking search (flights/hotels), form filling, or comparison inside MIKO's Built-In Browser. Delegates the entire goal to a dedicated visual Set-of-Mark Browser Agent (powered by your stronger reasoning/vision model) with occlusion-filtered @ref elements, section context, loop/stall breakers, and payment safety pauses. Automatically publishes rich tables to MIKO Workspace Canvas.",
            "parameters": {"type": "object", "properties": {"goal": {"type": "string", "description": "Complete task goal with exact cities, dates, year, passenger breakdown, and output format"}, "url": {"type": "string", "description": "Optional starting http:// or https:// URL (or direct search URL)"}, "visible": {"type": "boolean", "description": "true to show MIKO Browser window so the user can watch, false for hidden background research"}}, "required": ["goal"]}
        }),
        json!({
            "name": "browser_scroll",
            "description": "Scroll the active MIKO Browser page (down, up, top, or bottom).",
            "parameters": {"type": "object", "properties": {"direction": {"type": "string", "description": "down (default), up, top, or bottom"}, "tab_id": {"type": "string"}}, "required": []}
        }),
        json!({
            "name": "browser_open",
            "description": "Open MIKO's own built-in isolated WebView2 browser window (visible=false for hidden background research, visible=true so the user can watch or sign in). Never touches the user's personal Chrome/Edge tabs.",
            "parameters": {"type": "object", "properties": {"url": {"type": "string", "description": "Optional initial http:// or https:// URL"}, "visible": {"type": "boolean", "description": "true to show the window on screen, false (default) for hidden background mode"}}, "required": []}
        }),
        json!({
            "name": "browser_navigate",
            "description": "Navigate MIKO's built-in browser to an http:// or https:// URL (opens it automatically if not open yet).",
            "parameters": {"type": "object", "properties": {"url": {"type": "string", "description": "Target http:// or https:// URL"}, "visible": {"type": "boolean", "description": "Optional: true to show window, false to keep hidden"}}, "required": ["url"]}
        }),
        json!({
            "name": "browser_show",
            "description": "Make MIKO's built-in browser window visible and bring it to the foreground.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }),
        json!({
            "name": "browser_hide",
            "description": "Hide MIKO's built-in browser window into the background while keeping its session alive.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }),
        json!({
            "name": "browser_close",
            "description": "Close MIKO's built-in browser window completely.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }),
        json!({
            "name": "browser_extract",
            "description": "Extract clean text, Markdown tables, or links from the active (or specified) MIKO Browser tab—works on JS-rendered pages in the background.",
            "parameters": {"type": "object", "properties": {"mode": {"type": "string", "description": "all (default), tables, or links"}, "tab_id": {"type": "string"}}, "required": []}
        }),
        json!({
            "name": "browser_inspect",
            "description": "Scan visible interactive elements in MIKO Browser (buttons, links, inputs, React calendar gridcells, dropdown options, tabs) and return numbered @ref IDs (e.g. @14) plus Visible Headers/Months. Always call this before browser_click / browser_type.",
            "parameters": {"type": "object", "properties": {"query": {"type": "string", "description": "Optional text filter (e.g. 'May 16', 'Round Trip', 'Search')"}, "tab_id": {"type": "string"}}, "required": []}
        }),
        json!({
            "name": "browser_click",
            "description": "Click an element inside MIKO Browser by @ref ID (preferred, e.g. '@14'), CSS selector, aria-label, or visible text without moving the user's physical mouse. Returns updated Visible Calendar Months or Dropdown Options.",
            "parameters": {"type": "object", "properties": {"target": {"type": "string", "description": "@ref ID from browser_inspect (e.g. '@14'), CSS selector, or exact aria-label/text"}, "tab_id": {"type": "string"}}, "required": ["target"]}
        }),
        json!({
            "name": "browser_type",
            "description": "Type text into an input/textarea inside MIKO Browser by @ref ID (preferred, e.g. '@5'), CSS selector, or label without moving the user's cursor. Returns updated Dropdown Options.",
            "parameters": {"type": "object", "properties": {"target": {"type": "string", "description": "@ref ID (e.g. '@5'), CSS selector, aria-label, or placeholder"}, "text": {"type": "string"}, "submit": {"type": "boolean"}, "tab_id": {"type": "string"}}, "required": ["target", "text"]}
        }),
        json!({
            "name": "browser_wait",
            "description": "Wait for MIKO Browser page load completion, or wait until a CSS selector or text appears (up to 15s).",
            "parameters": {"type": "object", "properties": {"ms": {"type": "integer"}, "selector": {"type": "string"}, "text": {"type": "string"}, "tab_id": {"type": "string"}}, "required": []}
        }),
        json!({
            "name": "browser_new_tab",
            "description": "Open a new tab in MIKO Browser sharing the same isolated session/cookies.",
            "parameters": {"type": "object", "properties": {"url": {"type": "string"}, "visible": {"type": "boolean"}}, "required": []}
        }),
        json!({
            "name": "browser_list_tabs",
            "description": "List all open tabs in MIKO Browser with their tab_id, title, url, and active/visible state.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }),
        json!({
            "name": "browser_switch_tab",
            "description": "Switch the active MIKO Browser tab by tab_id.",
            "parameters": {"type": "object", "properties": {"tab_id": {"type": "string"}}, "required": ["tab_id"]}
        }),
        json!({
            "name": "browser_close_tab",
            "description": "Close a specific MIKO Browser tab (or the active tab if omitted).",
            "parameters": {"type": "object", "properties": {"tab_id": {"type": "string"}}, "required": []}
        }),
        json!({
            "name": "word_write_draft",
            "description": "Write a formatted document/report in Microsoft Word (left open for review unless save_path is specified). ONLY call this when the user explicitly asks for Microsoft Word or .docx; for itineraries, tables, or reports to review first, use publish_to_canvas instead. Set append=true to continue writing inside the currently open Word document.",
            "parameters": {"type": "object", "properties": {"title": {"type": "string"}, "content": {"type": "string"}, "save_path": {"type": "string"}, "append": {"type": "boolean"}}, "required": ["title", "content"]}
        }),
        json!({
            "name": "create_schedule",
            "description": "Create a proactive recurring or one-time background job/reminder that runs an agent prompt on schedule and notifies the user.",
            "parameters": {"type": "object", "properties": {
                "name": {"type": "string", "description": "Short label for this schedule"},
                "prompt": {"type": "string", "description": "What MIKO should do when triggered (may use allowed MCP connectors, web search, etc.)"},
                "schedule_kind": {"type": "string", "description": "One of: interval, daily, weekdays, weekly, once, cron"},
                "schedule_expr": {"type": "string", "description": "e.g. '30m' or '2h' (interval), '08:30' (daily/weekdays), 'Mon 09:00' (weekly), '2026-12-08 09:00' (once), or 5-field cron '30 8 * * 1-5'"},
                "delivery": {"type": "string", "description": "voice_toast (default) or toast"},
                "catch_up_window_mins": {"type": "integer", "description": "Minutes after missed wakeup to still catch up (default 60)"}
            }, "required": ["name", "prompt", "schedule_kind", "schedule_expr"]}
        }),
        json!({
            "name": "list_schedules",
            "description": "List all scheduled background jobs/reminders with next run times and last outcomes.",
            "parameters": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "delete_schedule",
            "description": "Delete a scheduled job or reminder by ID or name.",
            "parameters": {"type": "object", "properties": {"id_or_name": {"type": "string"}}, "required": ["id_or_name"]}
        }),
        json!({
            "name": "draw_on_screen",
            "description": "Draw click-through animated AR visuals on top of ANY open window (camera, browser, apps, desktop): numbered step badges (step), corner-bracket reticles (reticle), frosted MIKO glass cards (card), curved animated arrows (arrow), animated pen/highlighter ink (pen, marker), highlight boxes (box), circles (circle), badges (badge), or text (text). ALWAYS prefer anchor_text (visible OCR text), anchor_element (Windows UIA control name), or anchor_visual (visual description for calibrated 2-stage zoom grounding) instead of guessing raw (x, y) coordinates from Live Vision.",
            "parameters": {
                "type": "object",
                "properties": {
                    "items": {
                        "type": "array",
                        "description": "List of visual annotations to draw on screen",
                        "items": {
                            "type": "object",
                            "properties": {
                                "kind": {"type": "string", "description": "step, reticle, card, arrow, pen, marker, badge, text, box, or circle"},
                                "x": {"type": "number", "description": "Optional normalized X coordinate 0..1000 (auto-normalized if pixels)"},
                                "y": {"type": "number", "description": "Optional normalized Y coordinate 0..1000 (auto-normalized if pixels)"},
                                "w": {"type": "number", "description": "Width or diameter (0..1000) for reticle/box/circle"},
                                "h": {"type": "number", "description": "Height (0..1000) for reticle/box"},
                                "x2": {"type": "number", "description": "End X (0..1000) for arrow/pen/marker"},
                                "y2": {"type": "number", "description": "End Y (0..1000) for arrow/pen/marker"},
                                "coord_space": {"type": "string", "description": "Optional: 'norm1000' (default) or 'pixels'"},
                                "text": {"type": "string", "description": "Primary label or card instruction text"},
                                "subtitle": {"type": "string", "description": "Optional secondary subtitle"},
                                "color": {"type": "string", "description": "Hex color e.g. #34d399, #fbbf24, #fb7185, #38bdf8"},
                                "step_num": {"type": "integer", "description": "Numbered step 1..99 for step or card"},
                                "points": {"type": "array", "description": "Polyline [[x,y], ...] in 0..1000 for pen/marker ink", "items": {"type": "array", "items": {"type": "number"}}},
                                "anchor_text": {"type": "string", "description": "Visible text on screen to snap pixel-exact via offline Windows OCR"},
                                "anchor_element": {"type": "string", "description": "Live Windows UIA control name to anchor and follow automatically"},
                                "anchor_visual": {"type": "string", "description": "Visual description of an unlabeled icon/button to locate via 2-stage 1:1 zoom grounding"},
                                "anchor_region": {"type": "string", "description": "Optional region filter for anchor_text: left, right, top, bottom, center"},
                                "anchor_window": {"type": "string", "description": "Optional window title substring for anchor_element"},
                                "spotlight": {"type": "boolean", "description": "Optional: softly dim the rest of the screen outside this target in Guide Mode"},
                                "duration_secs": {"type": "number", "description": "Optional auto-clear timeout in seconds"}
                            },
                            "required": ["kind"]
                        }
                    },
                    "clear_previous": {"type": "boolean", "description": "If true, clears existing static annotations before drawing new ones (default false)"}
                },
                "required": ["items"]
            }
        }),
        json!({
            "name": "track_faces_on_screen",
            "description": "Start or update real-time local ONNX face tracking over ANY open window (e.g. Windows Camera, Zoom, Teams, YouTube, photos) and float crisp name tags directly above each person's head as they move. Pass `names` in left-to-right order (e.g. [\"Ali\", \"Sara\"]) or `rename` (e.g. {\"left\": \"Navzar\"}).",
            "parameters": {
                "type": "object",
                "properties": {
                    "names": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Names to float above detected people's heads in left-to-right order"
                    },
                    "subtitles": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Optional subtitles/roles matching names left-to-right"
                    },
                    "rename": {
                        "type": "object",
                        "description": "Optional targeted rename map, e.g. {\"left\": \"Ali\", \"right\": \"Sara\"} or {\"1\": \"Navzar\"}"
                    },
                    "show_boxes": {
                        "type": "boolean",
                        "description": "If true, also draw subtle frames around detected faces (default false)"
                    }
                }
            }
        }),
        json!({
            "name": "clear_screen_overlay",
            "description": "Clear all floating screen annotations, labels, and stop live face tracking overlay.",
            "parameters": {"type": "object", "properties": {}}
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

fn format_tool_err(e: String) -> String {
    let low = e.trim().to_ascii_lowercase();
    if low.starts_with("error")
        || low.starts_with("[permission_blocked]")
        || low.starts_with("blocked")
    {
        e
    } else {
        format!("Error: {}", e)
    }
}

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
            let lc = cmd.trim().to_ascii_lowercase();
            let is_mkdir = (lc.contains("new-item") && lc.contains("directory"))
                || lc.starts_with("mkdir ")
                || lc.starts_with("md ");
            if is_mkdir {
                ToolActionPromptInfo {
                    title: "Create a Folder".to_string(),
                    risk: "moderate".to_string(),
                    message: "MIKO wants to create a new folder on your PC.".to_string(),
                    details: format!("Command: {}", clip_detail(cmd, 240)),
                }
            } else {
                ToolActionPromptInfo {
                    title: "Run a System Command".to_string(),
                    risk: "critical".to_string(),
                    message: "MIKO wants to run a Windows PowerShell system command.".to_string(),
                    details: format!("Command: {}", clip_detail(cmd, 260)),
                }
            }
        }
        "open_app_or_url" => {
            let target = args["target"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Open an App or Website".to_string(),
                risk: "moderate".to_string(),
                message: if target.trim().is_empty() {
                    "MIKO wants to launch an application, folder, or website.".to_string()
                } else {
                    format!("MIKO wants to open \"{}\" on your PC.", clip_detail(target, 120))
                },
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
            let btn = args["button"].as_str().unwrap_or("left");
            let has_rel = args.get("rel_x").and_then(|v| v.as_f64()).is_some()
                || args.get("rel_y").and_then(|v| v.as_f64()).is_some()
                || args.get("offset_x").and_then(|v| v.as_i64()).is_some()
                || args.get("offset_y").and_then(|v| v.as_i64()).is_some();
            let details = if has_rel {
                let win = args["window_title"].as_str().unwrap_or("active window");
                let mut parts = vec![format!("Window: {}", if win.is_empty() { "active window" } else { win })];
                if let (Some(ox), Some(oy)) = (args["offset_x"].as_i64(), args["offset_y"].as_i64()) {
                    parts.push(format!("Offset: ({}px, {}px)", ox, oy));
                } else if let (Some(rx), Some(ry)) = (args["rel_x"].as_f64(), args["rel_y"].as_f64()) {
                    parts.push(format!("Relative: ({:.2}, {:.2})", rx, ry));
                }
                parts.push(format!("Button: {}", btn));
                parts.join(" · ")
            } else {
                let x = args["x"].as_i64().unwrap_or(0);
                let y = args["y"].as_i64().unwrap_or(0);
                format!("Position: ({}, {}) · Button: {}", x, y, btn)
            };
            ToolActionPromptInfo {
                title: "Click on Screen".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to move the mouse cursor and click on your screen.".to_string(),
                details,
            }
        }
        "mouse_drag" => {
            let fx = args["from_x"].as_i64().unwrap_or(0);
            let fy = args["from_y"].as_i64().unwrap_or(0);
            let tx = args["to_x"].as_i64().unwrap_or(0);
            let ty = args["to_y"].as_i64().unwrap_or(0);
            let btn = args["button"].as_str().unwrap_or("left");
            ToolActionPromptInfo {
                title: "Drag on Screen".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to click and drag the mouse across your screen.".to_string(),
                details: format!("From: ({}, {}) -> To: ({}, {}) · Button: {}", fx, fy, tx, ty, btn),
            }
        }
        "manage_window" => {
            let act = args["action"].as_str().unwrap_or("");
            let wt = args["title_contains"].as_str().unwrap_or("active window");
            ToolActionPromptInfo {
                title: "Arrange or Resize a Window".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to resize, snap, minimize, or maximize an application window.".to_string(),
                details: format!("Action: {} · Target: {}", act, wt),
            }
        }
        "list_displays" => ToolActionPromptInfo {
            title: "Check Connected Displays".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to read monitor layout and DPI scale metadata (read-only).".to_string(),
            details: "Read-only display inventory".to_string(),
        },
        "wait_for_ui" => {
            let kind = args["kind"].as_str().unwrap_or("window");
            let target = args["target"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Wait for UI State".to_string(),
                risk: "safe".to_string(),
                message: "MIKO wants to wait until a window, text, or button appears on screen (read-only).".to_string(),
                details: format!("Waiting for {}: {}", kind, clip_detail(target, 160)),
            }
        }
        "mouse_scroll" => {
            let delta = args["delta"].as_i64().unwrap_or(0);
            let dir = args["direction"].as_str().unwrap_or("vertical");
            let label = if dir.eq_ignore_ascii_case("horizontal") || dir.eq_ignore_ascii_case("h") {
                if delta >= 0 { "right" } else { "left" }
            } else if delta >= 0 {
                "up"
            } else {
                "down"
            };
            ToolActionPromptInfo {
                title: "Scroll on Screen".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to scroll the mouse wheel in the active window.".to_string(),
                details: format!("Scroll amount: {} ({}, {})", delta, dir, label),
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
        "type_into_field" => {
            let field = args["field"].as_str().unwrap_or("field").trim();
            let txt = args["text"].as_str().unwrap_or("");
            let win = args["window_title"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: format!("Type into \"{}\"", clip_detail(field, 40)),
                risk: "moderate".to_string(),
                message: format!("MIKO wants to click \"{}\" and type text into it.", clip_detail(field, 60)),
                details: if win.is_empty() {
                    format!("Field: {}\nText: {}", clip_detail(field, 60), clip_detail(txt, 180))
                } else {
                    format!("App: {}\nField: {}\nText: {}", win, clip_detail(field, 60), clip_detail(txt, 160))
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
        "publish_to_canvas" => {
            let title = args["title"].as_str().unwrap_or("MIKO Report");
            ToolActionPromptInfo {
                title: "Publish to Workspace Canvas".to_string(),
                risk: "safe".to_string(),
                message: "MIKO wants to display a formatted report in MIKO Workspace Canvas.".to_string(),
                details: format!("Title: {}", clip_detail(title, 120)),
            }
        }
        "publish_html_preview" => {
            let title = args["title"].as_str().unwrap_or("MIKO Live Preview");
            ToolActionPromptInfo {
                title: "Publish Live HTML Preview".to_string(),
                risk: "safe".to_string(),
                message: "MIKO wants to render an interactive HTML presentation or visual page in Workspace Canvas.".to_string(),
                details: format!("Title: {}", clip_detail(title, 120)),
            }
        }
        "create_visual_preview" => {
            let title = args["title"].as_str().unwrap_or("MIKO Visual Studio");
            ToolActionPromptInfo {
                title: "Design Visual Preview".to_string(),
                risk: "safe".to_string(),
                message: "MIKO Visual Studio wants to design and render an interactive chart, dashboard, or presentation in Workspace Canvas.".to_string(),
                details: format!("Title: {}", clip_detail(title, 120)),
            }
        }
        "update_task_list" => {
            let cnt = args["tasks"].as_array().map(|a| a.len()).unwrap_or(0);
            ToolActionPromptInfo {
                title: "Update Task Checklist".to_string(),
                risk: "safe".to_string(),
                message: "MIKO wants to update the live task list with timers and checkmarks.".to_string(),
                details: format!("{} task(s)", cnt),
            }
        }
        "browser_task" => {
            let g = args["goal"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Run Visual Browser Agent".to_string(),
                risk: "safe".to_string(),
                message: "MIKO wants to run a guided visual browser task in its isolated built-in browser.".to_string(),
                details: format!("Goal: {}", clip_detail(g, 140)),
            }
        }
        "browser_scroll" => ToolActionPromptInfo {
            title: "Scroll MIKO Browser".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to scroll its built-in browser page.".to_string(),
            details: format!("Direction: {}", args["direction"].as_str().unwrap_or("down")),
        },
        "browser_open" | "browser_navigate" => {
            let u = args["url"].as_str().unwrap_or("default page");
            ToolActionPromptInfo {
                title: "Open / Navigate MIKO Browser".to_string(),
                risk: "safe".to_string(),
                message: "MIKO wants to navigate its built-in browser.".to_string(),
                details: format!("URL: {}", clip_detail(u, 140)),
            }
        }
        "browser_show" => ToolActionPromptInfo {
            title: "Show MIKO Browser".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to show its built-in browser window.".to_string(),
            details: "Make MIKO Browser visible".to_string(),
        },
        "browser_hide" => ToolActionPromptInfo {
            title: "Hide MIKO Browser".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to hide its built-in browser window.".to_string(),
            details: "Move MIKO Browser to background".to_string(),
        },
        "browser_close" => ToolActionPromptInfo {
            title: "Close MIKO Browser".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to close its built-in browser window.".to_string(),
            details: "Close MIKO Browser".to_string(),
        },
        "browser_extract" | "browser_inspect" | "browser_wait" | "browser_list_tabs" => ToolActionPromptInfo {
            title: "Read MIKO Browser Page".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to inspect or read content from its built-in browser.".to_string(),
            details: format!("Tool: {}", name),
        },
        "browser_new_tab" | "browser_switch_tab" | "browser_close_tab" => ToolActionPromptInfo {
            title: "Manage MIKO Browser Tabs".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to manage tabs in its built-in browser.".to_string(),
            details: format!("Tool: {}", name),
        },
        "browser_click" => {
            let t = args["target"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Click in MIKO Browser".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to click an element in its built-in browser.".to_string(),
                details: format!("Target: {}", clip_detail(t, 120)),
            }
        }
        "browser_type" => {
            let t = args["target"].as_str().unwrap_or("");
            let txt = args["text"].as_str().unwrap_or("");
            ToolActionPromptInfo {
                title: "Type in MIKO Browser".to_string(),
                risk: "moderate".to_string(),
                message: "MIKO wants to type into a field in its built-in browser.".to_string(),
                details: format!("Field: {} | Text: {}", clip_detail(t, 60), clip_detail(txt, 80)),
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
        "search_skills" => ToolActionPromptInfo {
            title: "Search Installed Skills".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to search its indexed skills for relevant playbooks.".to_string(),
            details: format!("Query: {}", clip_detail(args["query"].as_str().unwrap_or(""), 100)),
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
        "find_text_on_screen" => ToolActionPromptInfo {
            title: "Find Text on Screen".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to scan visible text on your screen with offline Windows OCR.".to_string(),
            details: format!(
                "Query: {} (region: {})",
                clip_detail(args["query"].as_str().unwrap_or(""), 140),
                args["region"].as_str().filter(|s| !s.is_empty()).unwrap_or("all")
            ),
        },
        "locate_on_screen" => ToolActionPromptInfo {
            title: "Locate Element on Screen".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to pinpoint exact coordinates for a visual UI element on your screen.".to_string(),
            details: format!("Target: {}", clip_detail(args["target"].as_str().unwrap_or(""), 160)),
        },
        "click_text" => {
            let txt = args["text"].as_str().unwrap_or("").trim();
            let btn = args["button"].as_str().unwrap_or("left");
            let reg = args["region"].as_str().unwrap_or("");
            let win = args["window_title"].as_str().unwrap_or("");
            let verb = if btn.eq_ignore_ascii_case("double") {
                "Double-Click"
            } else if btn.eq_ignore_ascii_case("right") {
                "Right-Click"
            } else {
                "Click"
            };
            let title = if txt.is_empty() {
                "Click an Item on Screen".to_string()
            } else {
                format!("{} \"{}\"", verb, clip_detail(txt, 48))
            };
            let where_txt = if win.is_empty() {
                "on your screen".to_string()
            } else {
                format!("in {}", clip_detail(win, 60))
            };
            let message = if txt.is_empty() {
                format!("MIKO wants to {} an item {}.", verb.to_ascii_lowercase(), where_txt)
            } else {
                format!("MIKO wants to {} \"{}\" {}.", verb.to_ascii_lowercase(), clip_detail(txt, 80), where_txt)
            };
            ToolActionPromptInfo {
                title,
                risk: "moderate".to_string(),
                message,
                details: format!(
                    "Item: \"{}\"\nAction: {}{}{}",
                    clip_detail(txt, 140),
                    verb,
                    if reg.is_empty() { String::new() } else { format!(" · Area: {}", reg) },
                    if win.is_empty() { String::new() } else { format!(" · Window: {}", win) }
                ),
            }
        },
        "fetch_webpage" => ToolActionPromptInfo {
            title: "Read a Webpage".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to fetch text from a webpage without opening a browser.".to_string(),
            details: format!("URL: {}", clip_detail(args["url"].as_str().unwrap_or(""), 160)),
        },
        "list_schedules" => ToolActionPromptInfo {
            title: "View Scheduled Jobs".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to list your proactive background schedules.".to_string(),
            details: "Read-only schedule list".to_string(),
        },
        "draw_on_screen" => ToolActionPromptInfo {
            title: "Draw Labels on Screen".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to draw click-through labels or highlights on top of your screen.".to_string(),
            details: format!("Items: {}", args["items"].as_array().map(|a| a.len()).unwrap_or(0)),
        },
        "track_faces_on_screen" => ToolActionPromptInfo {
            title: "Float Names Above People on Screen".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to run local face tracking and float name tags above people's heads on screen.".to_string(),
            details: format!("Names: {}", clip_detail(&args["names"].to_string(), 160)),
        },
        "clear_screen_overlay" => ToolActionPromptInfo {
            title: "Clear Screen Overlay".to_string(),
            risk: "safe".to_string(),
            message: "MIKO wants to remove all floating labels and stop live face tracking.".to_string(),
            details: "Hide transparent overlay".to_string(),
        },
        "create_schedule" => ToolActionPromptInfo {
            title: "Create Proactive Schedule".to_string(),
            risk: "moderate".to_string(),
            message: "MIKO wants to schedule a recurring or one-time background task.".to_string(),
            details: format!(
                "Name: {}\nSchedule: {} ({})",
                args["name"].as_str().unwrap_or(""),
                args["schedule_expr"].as_str().unwrap_or(""),
                args["schedule_kind"].as_str().unwrap_or("")
            ),
        },
        "delete_schedule" => ToolActionPromptInfo {
            title: "Delete Scheduled Job".to_string(),
            risk: "moderate".to_string(),
            message: "MIKO wants to remove a scheduled background task.".to_string(),
            details: format!("Target: {}", args["id_or_name"].as_str().unwrap_or("")),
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
            | "search_skills"
            | "search_memory"
            | "list_windows"
            | "list_browser_tabs"
            | "ui_inspect"
            | "find_text_on_screen"
            | "locate_on_screen"
            | "list_schedules"
            | "list_displays"
    )
}

pub fn resolve_policy(name: &str, perms: &PermissionsConfig) -> String {
    let raw_explicit = perms
        .tool_policies
        .get(name)
        .cloned()
        .or_else(|| {
            if name == "type_into_field" {
                perms.tool_policies.get("type_text").cloned()
            } else {
                None
            }
        })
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
    let click_blocked = perms
        .tool_policies
        .get("mouse_click")
        .map(|v| v == "block")
        .unwrap_or(false)
        || perms.approval_mode.trim().eq_ignore_ascii_case("block_all");
    if click_blocked && matches!(name, "click_text" | "mouse_drag" | "type_into_field") {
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
        "ui_click" | "click_text" => {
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

pub fn is_mutating_desktop_tool(name: &str) -> bool {
    matches!(
        name,
        "mouse_click"
            | "click_text"
            | "ui_click"
            | "mouse_drag"
            | "mouse_scroll"
            | "type_text"
            | "type_into_field"
            | "press_hotkey"
            | "close_browser_tab"
            | "manage_window"
            | "write_file"
            | "run_powershell"
            | "open_app_or_url"
            | "word_write_draft"
    )
}

/// Semantic Risk Floor: even when a click/type tool is allowed, force confirmation before
/// clicking high-risk irreversible buttons (Send, Delete, Pay, Purchase, Submit, Confirm, etc.)
/// or typing a newline into a messaging/email window.
pub fn check_semantic_risk_floor(
    tool_name: &str,
    args: &Value,
    hit_label: Option<&str>,
    fg_title: &str,
) -> Option<String> {
    const HIGH_RISK_WORDS: &[&str] = &[
        "send",
        "delete",
        "remove",
        "trash",
        "pay",
        "purchase",
        "buy now",
        "checkout",
        "submit order",
        "confirm payment",
        "transfer",
        "wipe",
        "format",
        "uninstall",
        "erase",
        "publish",
        "post reply",
    ];
    const BACKOUT_WORDS: &[&str] = &[
        "cancel", "close", "back", "dismiss", "keep", "undo", "don't", "dont",
    ];
    const MESSAGING_APPS: &[&str] = &[
        "whatsapp", "teams", "slack", "discord", "outlook", "mail", "gmail", "messages",
        "telegram", "signal",
    ];

    match tool_name {
        "mouse_click" | "click_text" | "ui_click" => {
            let mut combined = String::new();
            if let Some(t) = args["text"].as_str() {
                combined.push_str(t);
                combined.push(' ');
            }
            if let Some(c) = args["control_name"].as_str() {
                combined.push_str(c);
                combined.push(' ');
            }
            if let Some(h) = hit_label {
                combined.push_str(h);
            }
            let low = combined.trim().to_ascii_lowercase();
            if low.is_empty() {
                return None;
            }
            if BACKOUT_WORDS.iter().any(|w| low.contains(w)) {
                return None;
            }
            for w in HIGH_RISK_WORDS {
                let matched = if w.contains(' ') {
                    low.contains(w)
                } else {
                    low.split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|tok| tok == *w)
                };
                if matched {
                    return Some(format!(
                        "Safety Risk Floor: target looks like a high-impact action ('{}').",
                        w
                    ));
                }
            }
            None
        }
        "type_text" | "type_into_field" => {
            let txt = args["text"].as_str().unwrap_or("");
            let enter = args["press_enter"].as_bool().unwrap_or(false);
            let fg_low = fg_title.to_ascii_lowercase();
            if (txt.contains('\n') || txt.contains('\r') || enter)
                && MESSAGING_APPS.iter().any(|app| fg_low.contains(app))
            {
                return Some(
                    "Safety Risk Floor: typing a newline or pressing Enter in a messaging/email app can immediately send a message."
                        .to_string(),
                );
            }
            None
        }
        "press_hotkey" => {
            let keys: Vec<String> = args["keys"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_ascii_lowercase()))
                        .collect()
                })
                .unwrap_or_default();
            let has = |k: &str| keys.iter().any(|x| x == k);
            if (has("shift") && (has("delete") || has("del")))
                || (has("alt") && has("f4"))
                || (has("ctrl") && has("w"))
            {
                return Some("Safety Risk Floor: destructive or close-window keyboard shortcut.".to_string());
            }
            None
        }
        _ => None,
    }
}

pub fn is_pointer_takeover_tool(name: &str) -> bool {
    matches!(name, "mouse_click" | "mouse_drag" | "click_text")
}

pub async fn execute_tool(
    name: &str,
    args: Value,
    llm_cfg: LLMConfig,
    perms: PermissionsConfig,
    privacy: PrivacyConfig,
    search_cfg: SearchConfig,
    memory: Arc<MemoryStore>,
    skills: Arc<Mutex<SkillRegistry>>,
    mcp: Arc<McpManager>,
    abort_actions: Arc<AtomicBool>,
    active_ps_pid: Arc<AtomicU32>,
    ask_permission: Option<PermissionAskFn>,
    session: Option<Arc<Mutex<AppSessionContext>>>,
    overlay: Option<crate::overlay::OverlayContext>,
) -> String {
    let args_summary = args.to_string();
    let execution_mode = normalize_execution_mode(&perms.execution_mode);

    if abort_actions.load(Ordering::SeqCst) || hands::is_panic_triggered() {
        abort_actions.store(true, Ordering::SeqCst);
        let msg = "Action stopped by user.".to_string();
        memory.log_audit(name, &args_summary, "blocked", &msg);
        return msg;
    }

    // 1. Execution Mode Enforcement (Guide / Dry-Run / Background)
    if is_mutating_desktop_tool(name) {
        if execution_mode == "guide" {
            let msg = "[GUIDE_MODE] Guide Mode is active (explain & draw only — no clicks or changes allowed). Use `draw_on_screen` (kinds: step, arrow, reticle, card, marker, pen) to show the user exactly where to click or type.".to_string();
            memory.log_audit(name, &args_summary, "guide_blocked", &msg);
            return msg;
        }
        if execution_mode == "dry_run" {
            let info = describe_tool_action(name, &args);
            if let Some(ref ov) = overlay {
                let (nx, ny) = resolve_preview_norm_coords(name, &args);
                let lbl = format!("Dry-run: Would {}", info.title);
                ov.manager.trigger_flight(&ov.app, nx, ny, &lbl, "dry_run", "#fbbf24");
                let _ = ov.manager.draw_items(
                    &ov.app,
                    vec![json!({
                        "kind": "dry_run",
                        "x": (nx - 45.0).max(10.0),
                        "y": (ny - 26.0).max(10.0),
                        "w": 90.0,
                        "h": 52.0,
                        "text": lbl,
                        "color": "#fbbf24",
                        "duration_secs": 5.5
                    })],
                    false,
                );
            }
            let msg = format!(
                "Dry-run preview shown on screen (no action executed): {} — {}",
                info.title, info.details
            );
            memory.log_audit(name, &args_summary, "dry_run", &msg);
            return msg;
        }
        if execution_mode == "background" && matches!(name, "mouse_click" | "mouse_drag" | "click_text") {
            let msg = "[BACKGROUND_MODE] Background Mode keeps your mouse cursor free. Use `ui_click` (pointerless Accessibility invoke) or `press_hotkey`, or switch MIKO to Drive Mode.".to_string();
            memory.log_audit(name, &args_summary, "background_blocked", &msg);
            return msg;
        }
    }

    if is_pointer_takeover_tool(name) {
        if let Some(reason) = hands::check_human_takeover(85) {
            let msg = format!("Error: {}", reason);
            memory.log_audit(name, &args_summary, "blocked", &msg);
            return msg;
        }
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

    // Semantic Risk Floor check: even if policy == "allow", confirm Send/Delete/Pay or messaging newlines
    let mut effective_policy = policy.clone();
    let mut risk_floor_reason: Option<String> = None;
    if effective_policy == "allow" && matches!(name, "mouse_click" | "click_text" | "ui_click" | "type_text" | "press_hotkey") {
        let (_, fg_title) = hands::foreground_pid_and_title();
        let hit_label = if name == "mouse_click" {
            let resolved_pt = if mouse_click_has_relative_args(&args) {
                hands::foreground_window_bounds_px().and_then(|wr| {
                    hands::resolve_window_relative_point(
                        wr,
                        args.get("rel_x").and_then(|v| v.as_f64()),
                        args.get("rel_y").and_then(|v| v.as_f64()),
                        args.get("offset_x").and_then(|v| v.as_i64()).map(|v| v as i32),
                        args.get("offset_y").and_then(|v| v.as_i64()).map(|v| v as i32),
                    )
                    .ok()
                })
            } else {
                let x = args["x"].as_i64().unwrap_or(0) as i32;
                let y = args["y"].as_i64().unwrap_or(0) as i32;
                if x > 0 && y > 0 { Some((x, y)) } else { None }
            };
            resolved_pt.and_then(|(x, y)| hands::hit_test_point(x, y).map(|(n, _, _)| n))
        } else {
            None
        };
        if let Some(reason) = check_semantic_risk_floor(name, &args, hit_label.as_deref(), &fg_title) {
            effective_policy = "ask".to_string();
            risk_floor_reason = Some(reason);
        }
    }

    let exec_mode = if effective_policy == "ask" {
        let Some(ask_fn) = ask_permission else {
            let msg = format!("Action '{}' requires permission, but no prompt handler is available.", name);
            memory.log_audit(name, &args_summary, "blocked", &msg);
            return msg;
        };
        let mut ask_args = args.clone();
        if let (Some(reason), Some(obj)) = (risk_floor_reason, ask_args.as_object_mut()) {
            obj.insert("_risk_floor_reason".to_string(), json!(reason));
        }
        let approved = ask_fn(name.to_string(), ask_args).await;
        if !approved {
            let msg = "Action cancelled by user.".to_string();
            memory.log_audit(name, &args_summary, "user_denied", &msg);
            return msg;
        }
        "user_approved"
    } else {
        "autonomous"
    };

    // Visual Animated AR feedback (Flying Mini-MIKO arc + Working Aura) in Drive/Background modes
    if matches!(name, "mouse_click" | "click_text" | "ui_click" | "mouse_drag") {
        if let Some(ref ov) = overlay {
            let (nx, ny) = resolve_preview_norm_coords(name, &args);
            let info = describe_tool_action(name, &args);
            ov.manager
                .trigger_flight(&ov.app, nx, ny, &info.title, execution_mode, "#34d399");
            if let Some((fg_t, fg_r)) = hands::foreground_window_rect_norm1000() {
                ov.manager
                    .set_working_aura(&ov.app, fg_r, &fg_t, privacy.private_mode, false, Some(4.0));
            }
        }
    }

    let result = execute_tool_inner(
        name,
        args.clone(),
        llm_cfg,
        privacy,
        search_cfg,
        memory.clone(),
        skills,
        mcp,
        abort_actions,
        active_ps_pid,
        allow_launch,
        execution_mode == "background",
        overlay,
    )
    .await;
    record_session_context(&session, name, &args);
    memory.log_audit(name, &args_summary, exec_mode, &result);
    result
}

fn mouse_click_has_relative_args(args: &Value) -> bool {
    args.get("rel_x").and_then(|v| v.as_f64()).is_some()
        || args.get("rel_y").and_then(|v| v.as_f64()).is_some()
        || args.get("offset_x").and_then(|v| v.as_i64()).is_some()
        || args.get("offset_y").and_then(|v| v.as_i64()).is_some()
}

fn resolve_preview_norm_coords(name: &str, args: &Value) -> (f32, f32) {
    let (_, _, mw, mh) = hands::primary_monitor_bounds();
    let mw_f = mw.max(1) as f32;
    let mh_f = mh.max(1) as f32;
    match name {
        "mouse_click" => {
            if mouse_click_has_relative_args(args) {
                if let Some(wr) = hands::foreground_window_bounds_px() {
                    if let Ok((px, py)) = hands::resolve_window_relative_point(
                        wr,
                        args.get("rel_x").and_then(|v| v.as_f64()),
                        args.get("rel_y").and_then(|v| v.as_f64()),
                        args.get("offset_x").and_then(|v| v.as_i64()).map(|v| v as i32),
                        args.get("offset_y").and_then(|v| v.as_i64()).map(|v| v as i32),
                    ) {
                        return (
                            (px as f32 * 1000.0 / mw_f).clamp(20.0, 980.0),
                            (py as f32 * 1000.0 / mh_f).clamp(20.0, 980.0),
                        );
                    }
                }
            }
            let x = args["x"].as_f64().unwrap_or(mw_f as f64 * 0.5) as f32;
            let y = args["y"].as_f64().unwrap_or(mh_f as f64 * 0.5) as f32;
            ((x * 1000.0 / mw_f).clamp(20.0, 980.0), (y * 1000.0 / mh_f).clamp(20.0, 980.0))
        }
        "mouse_drag" => {
            let x = args["to_x"].as_f64().unwrap_or(mw_f as f64 * 0.5) as f32;
            let y = args["to_y"].as_f64().unwrap_or(mh_f as f64 * 0.5) as f32;
            ((x * 1000.0 / mw_f).clamp(20.0, 980.0), (y * 1000.0 / mh_f).clamp(20.0, 980.0))
        }
        "ui_click" => {
            let ctrl = args["control_name"].as_str().unwrap_or("");
            let wt = args["window_title"].as_str();
            if let Some(r) = hands::find_element_rect_norm1000(ctrl, wt) {
                (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5)
            } else {
                (500.0, 460.0)
            }
        }
        "click_text" => {
            let txt = args["text"].as_str().unwrap_or("");
            let wt = args["window_title"].as_str();
            if let Some(r) = hands::find_element_rect_norm1000(txt, wt) {
                (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5)
            } else {
                (500.0, 460.0)
            }
        }
        _ => (500.0, 460.0),
    }
}

async fn execute_tool_inner(
    name: &str,
    args: Value,
    llm_cfg: LLMConfig,
    privacy: PrivacyConfig,
    search_cfg: SearchConfig,
    memory: Arc<MemoryStore>,
    skills: Arc<Mutex<SkillRegistry>>,
    mcp: Arc<McpManager>,
    abort_actions: Arc<AtomicBool>,
    active_ps_pid: Arc<AtomicU32>,
    allow_launch: bool,
    background_mode: bool,
    overlay: Option<crate::overlay::OverlayContext>,
) -> String {
    if name.starts_with("mcp_") {
        return mcp.call_tool(name, args).await;
    }
    match name {
        "read_file" => {
            let p = args["path"].as_str().unwrap_or("");
            read_file_capped(p, 65_536, 16_000)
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
            let deep = args["deep"].as_bool().unwrap_or(false);
            multi_engine_search(q, deep, &search_cfg).await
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
            let mut sys = System::new();
            sys.refresh_memory();
            sys.refresh_cpu_usage();
            std::thread::sleep(Duration::from_millis(150));
            sys.refresh_cpu_usage();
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
        "search_skills" => {
            use tauri::Manager;
            let query = args["query"].as_str().unwrap_or("");
            let limit = args["limit"].as_u64().unwrap_or(8).clamp(1, 20) as usize;
            let disabled: Vec<String> = overlay
                .as_ref()
                .and_then(|ov| ov.app.try_state::<Arc<crate::AppState>>())
                .and_then(|st| st.cfg.lock().ok().map(|c| c.disabled_skills.clone()))
                .unwrap_or_default();
            skills
                .lock()
                .map(|reg| {
                    let hits = reg.search_skills(query, limit, &disabled);
                    if hits.is_empty() {
                        format!(
                            "No skills matched '{}'. ({} total skills indexed.)",
                            query,
                            reg.skills.len()
                        )
                    } else {
                        let lines: Vec<String> = hits
                            .into_iter()
                            .map(|s| format!("- {} [{}]: {}", s.name, s.source, s.description))
                            .collect();
                        format!(
                            "Matched {} skill(s) for '{}':\n{}\n\nCall load_skill(name) to read full instructions.",
                            lines.len(),
                            query,
                            lines.join("\n")
                        )
                    }
                })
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
            let priv_c = privacy.clone();
            let cap = match tokio::task::spawn_blocking(move || hands::capture_screen_with_privacy(&priv_c)).await {
                Ok(Ok(res)) => res,
                Ok(Err(e)) => return format!("Screen capture failed: {}", e),
                Err(e) => return format!("Screen capture join error: {}", e),
            };
            if let Some(reason) = cap.held_reason {
                return format!("Error: {}", reason);
            }
            if let Some(ref ov) = overlay {
                let priv_rect = cap
                    .private_app_rects_norm
                    .first()
                    .copied()
                    .map(|r| (r, privacy.private_app.clone()));
                ov.manager
                    .set_privacy_shields(&ov.app, cap.masked_password_rects_norm.clone(), priv_rect);
            }
            let b64 = match encode_rgb_jpeg_b64(&cap.rgb, 1280) {
                Ok(b) => b,
                Err(e) => return format!("Screen encode failed: {}", e),
            };
            let (w, h) = (cap.orig_w, cap.orig_h);
            match analyze_image_with_usage(&llm_cfg, &q, &b64).await {
                Ok((desc, usage)) => {
                    memory.log_token_usage(
                        &llm_cfg.provider,
                        &llm_cfg.model,
                        "vision",
                        usage.prompt_tokens,
                        usage.output_tokens,
                        usage.thoughts_tokens,
                        0,
                    );
                    format!(
                        "{}\n\n[Screen size: {}x{} — Do NOT guess mouse_click pixels from prose. Use click_text for labeled items, ui_click for native buttons, or locate_on_screen for icons.]",
                        desc, w, h
                    )
                }
                Err(e) => format!("Vision error: {}", e),
            }
        }
        "find_text_on_screen" => {
            let q = args["query"].as_str().unwrap_or("").to_string();
            let reg = args["region"].as_str().map(|s| s.to_string());
            tokio::task::spawn_blocking(move || hands::find_text_on_screen(&q, reg.as_deref()))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(format_tool_err)
        }
        "click_text" => {
            let txt = args["text"].as_str().unwrap_or("").to_string();
            let btn = args["button"].as_str().unwrap_or("left").to_string();
            let occ = args["occurrence"].as_u64().unwrap_or(1).max(1) as usize;
            let reg = args["region"].as_str().map(|s| s.to_string());
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let txt_c = txt.clone();
            let btn_c = btn.clone();
            let reg_c = reg.clone();
            let wt_c = wt.clone();
            let tier12 = tokio::task::spawn_blocking(move || {
                hands::click_text(&txt_c, &btn_c, occ, reg_c.as_deref(), wt_c.as_deref())
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));

            match tier12 {
                Ok(out) => {
                    // Post-click verification: if OCR click barely changed screen, retry once via Windows UIA
                    if out.starts_with("Matched OCR text")
                        && out.contains("WARNING: Screen barely changed")
                        && btn.eq_ignore_ascii_case("left")
                        && occ <= 1
                    {
                        let txt_u = txt.clone();
                        let wt_u = wt.clone();
                        if let Ok(Ok(uia_res)) = tokio::task::spawn_blocking(move || {
                            hands::ui_click(wt_u.as_deref(), &txt_u)
                        })
                        .await
                        {
                            return format!(
                                "OCR click barely changed screen; verified via Windows UI Automation -> {}",
                                uia_res
                            );
                        }
                    }
                    out
                }
                Err(err) => {
                    let is_bare_digits = !txt.trim().is_empty()
                        && txt.trim().len() <= 2
                        && txt.trim().chars().all(|c| c.is_ascii_digit());
                    if err.contains("Ambiguous numeric target") || is_bare_digits {
                        return format!(
                            "Error: Do NOT click bare number '{}' via screen OCR/vision (calendars and counters have duplicates). If using MIKO Built-In Browser, call browser_inspect + browser_click('@ref'); if using Chrome/Edge, call ui_inspect(dom_only=true) + ui_click.",
                            txt.trim()
                        );
                    }
                    // Tier 3 automatic escalation: Window-scoped calibrated 2-stage 1:1 zoom vision for unlabeled icons/thumbnails
                    let mut vision_err: Option<String> = None;
                    if btn.eq_ignore_ascii_case("left") && occ <= 1 && !txt.trim().is_empty() {
                        match locate_on_screen_rect_norm1000(
                            &llm_cfg,
                            &txt,
                            wt.as_deref(),
                            reg.as_deref(),
                            &privacy,
                            &memory,
                        )
                        .await
                        {
                            Ok((cx, cy, _norm, label, stage_note)) => {
                                if let Ok(Ok(click_res)) = tokio::task::spawn_blocking(move || {
                                    hands::mouse_click(cx, cy, "left", 0, 0)
                                })
                                .await
                                {
                                    return format!(
                                        "OCR/UIA missed '{}'; located via {} ('{}') -> {}",
                                        txt, stage_note, label, click_res
                                    );
                                }
                            }
                            Err(ve) => {
                                vision_err = Some(ve);
                            }
                        }
                    }
                    // Tier 4 actionable diagnostic: surface UIA controls (including unlabeled buttons/IDs + window-relative coordinates)
                    let wt_fb = wt.clone();
                    let uia_snap = tokio::task::spawn_blocking(move || {
                        hands::ui_inspect(wt_fb.as_deref(), None, false)
                    })
                    .await
                    .unwrap_or_default();
                    let uia_preview: Vec<&str> = uia_snap.lines().take(16).collect();
                    let mut out = format_tool_err(err);
                    if let Some(ve) = vision_err {
                        out.push_str(&format!("\nVisual grounding fallback also failed: {}", ve));
                    }
                    if !uia_preview.is_empty() {
                        out.push_str(&format!(
                            "\nActive window UIA controls (use ui_click with 'id:<AutomationId>' or mouse_click with window_title + offset_x/offset_y or rel_x/rel_y):\n{}",
                            uia_preview.join("\n")
                        ));
                    }
                    out
                }
            }
        }
        "locate_on_screen" => {
            let target = args["target"].as_str().unwrap_or("").to_string();
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let reg = args["region"].as_str().map(|s| s.to_string());
            locate_on_screen_async(&llm_cfg, &target, wt.as_deref(), reg.as_deref(), &privacy, &memory).await
        }
        "play_music" => {
            let query = args["query"].as_str().unwrap_or("").to_string();
            let src = args["source"].as_str().map(|s| s.to_string());
            hands::play_music(&query, src.as_deref(), allow_launch)
                .await
                .unwrap_or_else(format_tool_err)
        }
        "media_control" => {
            let action = args["action"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || hands::media_control(&action))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(format_tool_err)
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
            .unwrap_or_else(format_tool_err)
        }
        "list_displays" => tokio::task::spawn_blocking(hands::list_displays)
            .await
            .unwrap_or_else(|e| format!("Failed to list displays: {}", e)),
        "manage_window" => {
            let tc = args["title_contains"].as_str().map(|s| s.to_string());
            let act = args["action"].as_str().unwrap_or("").to_string();
            let x = args["x"].as_i64().map(|v| v as i32);
            let y = args["y"].as_i64().map(|v| v as i32);
            let w = args["width"].as_i64().map(|v| v as i32);
            let h = args["height"].as_i64().map(|v| v as i32);
            let mon = args["monitor"].as_u64().map(|v| v as usize);
            tokio::task::spawn_blocking(move || {
                hands::manage_window(tc.as_deref(), &act, x, y, w, h, mon)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .unwrap_or_else(format_tool_err)
        }
        "wait_for_ui" => {
            let kind = args["kind"].as_str().unwrap_or("window").to_string();
            let target = args["target"].as_str().unwrap_or("").to_string();
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let timeout_ms = args["timeout_ms"].as_u64().unwrap_or(5000);
            let ab = abort_actions.clone();
            tokio::task::spawn_blocking(move || {
                hands::wait_for_ui(&kind, &target, wt.as_deref(), timeout_ms, &ab)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .unwrap_or_else(format_tool_err)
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
                .unwrap_or_else(format_tool_err)
        }
        "navigate_browser_tab" => {
            let tc = args["title_contains"].as_str().unwrap_or("").to_string();
            let url = args["url"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || hands::navigate_browser_tab(&tc, &url))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(format_tool_err)
        }
        "close_browser_tab" => {
            let tc = args["title_contains"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || hands::close_browser_tab(&tc))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(format_tool_err)
        }
        "ui_inspect" => {
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let q = args["query"].as_str().map(|s| s.to_string());
            let dom_only = args["dom_only"].as_bool().unwrap_or(false);
            tokio::task::spawn_blocking(move || {
                hands::ui_inspect(wt.as_deref(), q.as_deref(), dom_only)
            })
            .await
            .unwrap_or_else(|e| format!("UI inspect failed: {}", e))
        }
        "ui_click" => {
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            let cn = args["control_name"].as_str().unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || {
                if background_mode {
                    hands::ui_click_pointerless(wt.as_deref(), &cn)
                } else {
                    hands::ui_click(wt.as_deref(), &cn)
                }
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .unwrap_or_else(format_tool_err)
        }
        "mouse_click" => {
            let btn = args["button"].as_str().unwrap_or("left").to_string();
            if mouse_click_has_relative_args(&args) {
                let wt = args["window_title"].as_str().map(|s| s.to_string());
                let rx = args.get("rel_x").and_then(|v| v.as_f64());
                let ry = args.get("rel_y").and_then(|v| v.as_f64());
                let ox = args.get("offset_x").and_then(|v| v.as_i64()).map(|v| v as i32);
                let oy = args.get("offset_y").and_then(|v| v.as_i64()).map(|v| v as i32);
                tokio::task::spawn_blocking(move || {
                    hands::mouse_click_window_relative(wt.as_deref(), rx, ry, ox, oy, &btn)
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(format_tool_err)
            } else {
                let x = args["x"].as_i64().unwrap_or(0) as i32;
                let y = args["y"].as_i64().unwrap_or(0) as i32;
                let sw = args["screen_w"].as_i64().unwrap_or(0) as i32;
                let sh = args["screen_h"].as_i64().unwrap_or(0) as i32;
                tokio::task::spawn_blocking(move || hands::mouse_click(x, y, &btn, sw, sh))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                    .unwrap_or_else(format_tool_err)
            }
        }
        "mouse_drag" => {
            let fx = args["from_x"].as_i64().unwrap_or(0) as i32;
            let fy = args["from_y"].as_i64().unwrap_or(0) as i32;
            let tx = args["to_x"].as_i64().unwrap_or(0) as i32;
            let ty = args["to_y"].as_i64().unwrap_or(0) as i32;
            let btn = args["button"].as_str().unwrap_or("left").to_string();
            let dur = args["duration_ms"].as_u64().unwrap_or(320);
            let sw = args["screen_w"].as_i64().unwrap_or(0) as i32;
            let sh = args["screen_h"].as_i64().unwrap_or(0) as i32;
            let ab = abort_actions.clone();
            tokio::task::spawn_blocking(move || {
                hands::mouse_drag(fx, fy, tx, ty, &btn, dur, sw, sh, &ab)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .unwrap_or_else(format_tool_err)
        }
        "mouse_scroll" => {
            let delta = args["delta"].as_i64().unwrap_or(0) as i32;
            let dir = args["direction"].as_str().unwrap_or("vertical").to_string();
            tokio::task::spawn_blocking(move || hands::mouse_scroll(delta, &dir))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(format_tool_err)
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
            .unwrap_or_else(format_tool_err)
        }
        "type_into_field" => {
            let field = args["field"].as_str().unwrap_or("").trim().to_string();
            let txt = args["text"].as_str().unwrap_or("").to_string();
            let enter = args["press_enter"].as_bool().unwrap_or(false);
            let clear_first = args["clear_first"].as_bool().unwrap_or(false);
            let wt = args["window_title"].as_str().map(|s| s.to_string());
            if field.is_empty() {
                return "Error: Provide a non-empty `field` name to type into.".to_string();
            }

            let allow_addr = hands::is_address_bar_query(&field);
            let aliases = hands::expand_field_aliases(&field);
            let is_valid_focus = move |fe: &hands::FocusedElementInfo| -> bool {
                if !fe.is_editable {
                    return false;
                }
                if allow_addr {
                    return true;
                }
                let nl = fe.name.to_ascii_lowercase();
                !nl.contains("address and search bar") && !nl.contains("omnibox")
            };

            // Tier 1 (UIA editable focus_field) -> Tier 2 (OCR across field aliases, skipping browser top chrome)
            let field_c = field.clone();
            let wt_c = wt.clone();
            let aliases_c = aliases.clone();
            let focused_t1_t2: Option<(String, hands::FocusedElementInfo)> =
                tokio::task::spawn_blocking(move || {
                    if let Ok((method, fe)) = hands::focus_input_field(wt_c.as_deref(), &field_c) {
                        if is_valid_focus(&fe) {
                            return Some((method, fe));
                        }
                    }
                    let min_y = if allow_addr { None } else { Some(125) };
                    for alias in &aliases_c {
                        if let Some((cx, cy, _norm, matched_label)) =
                            hands::find_text_rect_norm1000_filtered(alias, min_y)
                        {
                            if hands::mouse_click(cx, cy, "left", 0, 0).is_ok() {
                                hands::wait_ms(160);
                                if let Some(fe) = hands::get_focused_element() {
                                    if is_valid_focus(&fe) {
                                        return Some((
                                            format!(
                                                "OCR '{}' -> [{}] '{}'",
                                                matched_label, fe.control_type, fe.name
                                            ),
                                            fe,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    None
                })
                .await
                .ok()
                .flatten();

            // Tier 3 (Calibrated 2-stage 1:1 zoom vision) fallback if UIA & OCR both failed to focus an editable control
            let focus_locked: Option<(String, hands::FocusedElementInfo)> = match focused_t1_t2 {
                Some(ok) => Some(ok),
                None => {
                    let vis_target = if aliases.len() > 1 {
                        format!("{} (or {}) text input field", field, aliases[1])
                    } else {
                        format!("{} text input field", field)
                    };
                    if let Ok((cx, cy, _norm, label, stage_note)) =
                        locate_on_screen_rect_norm1000(&llm_cfg, &vis_target, wt.as_deref(), None, &privacy, &memory).await
                    {
                        if allow_addr || cy >= 125 {
                            tokio::task::spawn_blocking(move || {
                                if hands::mouse_click(cx, cy, "left", 0, 0).is_ok() {
                                    hands::wait_ms(160);
                                    if let Some(fe) = hands::get_focused_element() {
                                        if is_valid_focus(&fe) {
                                            return Some((
                                                format!(
                                                    "{} '{}' -> [{}] '{}'",
                                                    stage_note, label, fe.control_type, fe.name
                                                ),
                                                fe,
                                            ));
                                        }
                                    }
                                }
                                None
                            })
                            .await
                            .ok()
                            .flatten()
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            };

            // HARD FOCUS GATE: never send Ctrl+A/Backspace or type into a non-editable button/toolbar/thin air
            let Some((focus_method, focused)) = focus_locked else {
                let diag = tokio::task::spawn_blocking(hands::get_focused_element)
                    .await
                    .ok()
                    .flatten();
                let (ct, nm) = match diag {
                    Some(fe) => (
                        if fe.control_type.is_empty() { "Unknown".to_string() } else { fe.control_type },
                        if fe.name.is_empty() { "<unnamed>".to_string() } else { fe.name },
                    ),
                    None => ("None".to_string(), "<none>".to_string()),
                };
                return format!(
                    "Error: Could not focus an editable text field for '{}' (focus landed on [{}] '{}'). Did NOT type anything. Call ui_inspect(dom_only=true) to check the exact field label.",
                    field, ct, nm
                );
            };

            // Pre-type snapshot, clear, type, and post-type verification (with 1 clipboard-paste retry)
            let field_verify = field.clone();
            let txt_c = txt.clone();
            let focused_c = focused.clone();
            let verified_res = tokio::task::spawn_blocking(move || -> Result<String, String> {
                let before_val = focused_c.value.clone();
                let before_crop = focused_c.rect.and_then(hands::capture_rect_luma_thumb);

                if clear_first {
                    let _ = hands::press_hotkey(&["ctrl".to_string(), "a".to_string()]);
                    hands::wait_ms(40);
                    let _ = hands::press_hotkey(&["backspace".to_string()]);
                    hands::wait_ms(40);
                }
                hands::type_text(&txt_c, enter)?;
                hands::wait_ms(180);

                let first_token = txt_c
                    .split_whitespace()
                    .find(|t| t.len() >= 2)
                    .unwrap_or(txt_c.trim())
                    .to_ascii_lowercase();

                let check_entered = || -> (bool, Option<f32>, Option<String>) {
                    let after_fe = hands::get_focused_element();
                    let after_val = after_fe.as_ref().and_then(|f| f.value.clone());
                    let val_ok = match &after_val {
                        Some(v) if !v.trim().is_empty() => {
                            before_val.as_deref() != Some(v.as_str())
                                || (!first_token.is_empty()
                                    && v.to_ascii_lowercase().contains(&first_token))
                        }
                        _ => false,
                    };
                    let crop_diff = match (&before_crop, focused_c.rect.and_then(hands::capture_rect_luma_thumb)) {
                        (Some(b), Some(a)) => Some(hands::frame_diff_percent(b, &a)),
                        _ => None,
                    };
                    (val_ok, crop_diff, after_val)
                };

                let (mut val_ok, mut crop_diff, _after_val) = check_entered();
                let mut retried = false;
                if !val_ok && crop_diff.unwrap_or(0.0) < 0.4 && !txt_c.trim().is_empty() {
                    retried = true;
                    if let Some((rx, ry, rw, rh)) = focused_c.rect {
                        let _ = hands::mouse_click(rx + rw / 2, ry + rh / 2, "left", 0, 0);
                        hands::wait_ms(100);
                    }
                    let _ = hands::paste_text(&txt_c, enter);
                    hands::wait_ms(180);
                    let (v2, d2, _) = check_entered();
                    val_ok = v2;
                    crop_diff = d2;
                }

                if !val_ok && crop_diff.unwrap_or(0.0) < 0.4 && !txt_c.trim().is_empty() {
                    return Err(format!(
                        "Focused [{}] '{}' and attempted to type, but post-type verification detected no text entered (crop change {:.1}%). Do NOT tell the user it is done.",
                        focused_c.control_type,
                        focused_c.name,
                        crop_diff.unwrap_or(0.0)
                    ));
                }

                // Safely commit email recipient chips (Gmail/Outlook) with Tab without ever triggering Enter send
                let mut chip_note = "";
                if hands::is_recipient_field(&field_verify) && txt_c.contains('@') && !enter {
                    hands::wait_ms(60);
                    let _ = hands::press_hotkey(&["tab".to_string()]);
                    chip_note = ", committed recipient chip via Tab";
                }

                let verify_note = match (val_ok, crop_diff) {
                    (true, Some(d)) => format!("UIA value verified, crop {:.1}%{}{}", d, if retried { " on paste retry" } else { "" }, chip_note),
                    (true, None) => format!("UIA value verified{}{}", if retried { " on paste retry" } else { "" }, chip_note),
                    (false, Some(d)) => format!("visual crop changed {:.1}%{}{}", d, if retried { " on paste retry" } else { "" }, chip_note),
                    (false, None) => format!("typed{}", chip_note),
                };

                Ok(format!(
                    "Verified: Focused [{}] '{}' ({}) and typed {} characters ({}).",
                    focused_c.control_type,
                    focused_c.name,
                    focus_method,
                    txt_c.chars().count(),
                    verify_note
                ))
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));

            match verified_res {
                Ok(msg) => msg,
                Err(e) => format_tool_err(e),
            }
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
            .unwrap_or_else(format_tool_err)
        }
        "word_write_draft" => {
            let title = args["title"].as_str().unwrap_or("").to_string();
            let content = args["content"].as_str().unwrap_or("").to_string();
            let sp = args["save_path"].as_str().map(|s| s.to_string());
            let append = args["append"].as_bool().unwrap_or(false);
            tokio::task::spawn_blocking(move || hands::word_write_draft(&title, &content, sp.as_deref(), append, allow_launch))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .unwrap_or_else(format_tool_err)
        }
        "create_schedule" => {
            let name = args["name"].as_str().unwrap_or("").trim();
            let prompt = args["prompt"].as_str().unwrap_or("").trim();
            let kind = args["schedule_kind"].as_str().unwrap_or("").trim();
            let expr = args["schedule_expr"].as_str().unwrap_or("").trim();
            let delivery = args["delivery"].as_str().unwrap_or("voice_toast");
            let catch = args["catch_up_window_mins"].as_i64().unwrap_or(60);
            if name.is_empty() || prompt.is_empty() {
                return "Error: Provide non-empty schedule name and prompt.".to_string();
            }
            match crate::scheduler::validate_schedule(kind, expr) {
                Ok(next_run) => {
                    let id = memory.add_scheduled_job(name, prompt, kind, expr, delivery, catch, &next_run);
                    if id > 0 {
                        format!("Scheduled '{}' (ID {}, {} '{}'). Next run: {}", name, id, kind, expr, next_run)
                    } else {
                        "Error: Failed to persist scheduled job.".to_string()
                    }
                }
                Err(e) => format!("Error: {}", e),
            }
        }
        "list_schedules" => {
            let jobs = memory.list_scheduled_jobs();
            if jobs.is_empty() {
                "No scheduled jobs configured.".to_string()
            } else {
                jobs.into_iter()
                    .map(|j| {
                        format!(
                            "[ID {}] {} ({}: {}) | enabled={} | next={} | last={} ({})",
                            j.id,
                            j.name,
                            j.schedule_kind,
                            j.schedule_expr,
                            j.enabled,
                            j.next_run_at,
                            if j.last_run_at.is_empty() { "never" } else { &j.last_run_at },
                            j.last_status
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "delete_schedule" => {
            let key = args["id_or_name"].as_str().unwrap_or("");
            memory
                .find_and_delete_scheduled_job(key)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "draw_on_screen" => {
            let Some(ov) = overlay else {
                return "Error: Screen overlay is unavailable in this context.".to_string();
            };
            let mut items = args["items"].as_array().cloned().unwrap_or_default();
            let clear_prev = args["clear_previous"].as_bool().unwrap_or(false);
            // Resolve any `anchor_visual` items via calibrated 2-stage 1:1 zoom vision grounding
            for item in &mut items {
                let has_el = item["anchor_element"]
                    .as_str()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
                let has_txt = item["anchor_text"]
                    .as_str()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
                let av = item["anchor_visual"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !has_el && !has_txt && !av.is_empty() {
                    if let Ok((_cx, _cy, [rx, ry, rw, rh], _lbl, _stage)) =
                        locate_on_screen_rect_norm1000(&llm_cfg, &av, None, None, &privacy, &memory).await
                    {
                        if let Some(obj) = item.as_object_mut() {
                            let kind_low = obj
                                .get("kind")
                                .and_then(|v| v.as_str())
                                .unwrap_or("box")
                                .to_ascii_lowercase();
                            if kind_low == "arrow" {
                                let tx = (rx + rw * 0.5).clamp(0.0, 1000.0);
                                let ty = (ry + rh * 0.5).clamp(0.0, 1000.0);
                                let dx = 500.0 - tx;
                                let dy = 500.0 - ty;
                                let dist = (dx * dx + dy * dy).sqrt().max(1.0);
                                obj.insert("x".to_string(), json!((tx + (dx / dist) * 110.0).clamp(24.0, 976.0)));
                                obj.insert("y".to_string(), json!((ty + (dy / dist) * 110.0).clamp(24.0, 976.0)));
                                obj.insert("x2".to_string(), json!(tx));
                                obj.insert("y2".to_string(), json!(ty));
                            } else if matches!(kind_low.as_str(), "step" | "badge" | "text" | "circle") {
                                obj.insert("x".to_string(), json!((rx + rw * 0.5).clamp(0.0, 1000.0)));
                                obj.insert("y".to_string(), json!((ry + rh * 0.5).clamp(0.0, 1000.0)));
                                obj.insert("w".to_string(), json!(rw.max(28.0)));
                                obj.insert("h".to_string(), json!(rh.max(24.0)));
                            } else {
                                obj.insert("x".to_string(), json!((rx - 4.0).max(0.0)));
                                obj.insert("y".to_string(), json!((ry - 4.0).max(0.0)));
                                obj.insert("w".to_string(), json!((rw + 8.0).min(1000.0)));
                                obj.insert("h".to_string(), json!((rh + 8.0).min(1000.0)));
                            }
                            obj.remove("coord_space");
                        }
                    }
                }
            }
            ov.manager
                .draw_items(&ov.app, items, clear_prev)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "track_faces_on_screen" => {
            let Some(ov) = overlay else {
                return "Error: Screen overlay is unavailable in this context.".to_string();
            };
            let names = args["names"].as_array().map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            });
            let subtitles = args["subtitles"].as_array().map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            });
            let rename = args["rename"].as_object().map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect::<std::collections::HashMap<_, _>>()
            });
            let show_boxes = args["show_boxes"].as_bool();
            ov.manager
                .start_or_update_face_tracking(&ov.app, names, subtitles, rename, show_boxes)
                .await
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "clear_screen_overlay" => {
            let Some(ov) = overlay else {
                return "Overlay cleared.".to_string();
            };
            ov.manager.clear_all(&ov.app);
            "Cleared screen overlay and stopped face tracking.".to_string()
        }
        "publish_to_canvas" => {
            let title = args["title"].as_str().unwrap_or("MIKO Report").trim();
            let title = if title.is_empty() { "MIKO Report" } else { title };
            let markdown = args["markdown"].as_str().unwrap_or("").trim();
            if markdown.is_empty() {
                return "Error: markdown content cannot be empty.".to_string();
            }
            let Some(ov) = overlay else {
                return "Error: Workspace window handle unavailable.".to_string();
            };
            use tauri::{Emitter, Manager};
            let prompt_txt = ov
                .app
                .try_state::<Arc<crate::AppState>>()
                .and_then(|st| st.last_user_prompt.lock().ok().map(|g| g.clone()))
                .unwrap_or_default();
            let artifact = json!({
                "title": title,
                "prompt": prompt_txt,
                "markdown": markdown,
                "steps": [],
                "created_at": chrono::Local::now().format("%H:%M").to_string(),
            });
            if let Some(st) = ov.app.try_state::<Arc<crate::AppState>>() {
                if let Ok(mut guard) = st.latest_workspace_artifact.lock() {
                    *guard = Some(artifact.clone());
                }
            }
            let _ = ov.app.emit("miko-event", json!({"event": "workspace_artifact", "data": artifact}));
            if let Some(ws_win) = ov.app.get_webview_window("workspace") {
                let _ = ws_win.unminimize();
                let _ = ws_win.show();
                let _ = ws_win.set_focus();
            }
            format!("Published '{}' to MIKO Workspace Canvas and opened it for review.", title)
        }
        "update_task_list" => {
            let items = args["tasks"].as_array().cloned().unwrap_or_default();
            let incoming: Vec<(String, String, String)> = items
                .into_iter()
                .filter_map(|v| {
                    let title = v["title"].as_str()?.trim().to_string();
                    if title.is_empty() {
                        return None;
                    }
                    let id = v["id"].as_str().unwrap_or("").to_string();
                    let status = v["status"].as_str().unwrap_or("queued").to_string();
                    Some((id, title, status))
                })
                .collect();
            if incoming.is_empty() {
                return "Error: update_task_list requires at least one task.".to_string();
            }
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for task checklist.".to_string();
            };
            use tauri::Manager;
            if let Some(st) = ov.app.try_state::<Arc<crate::AppState>>() {
                if let Ok(mut tracker) = st.task_tracker.lock() {
                    let snap = tracker.set_planned_tasks(incoming);
                    let done = snap.tasks.iter().filter(|t| t.status == "done").count();
                    let total = snap.tasks.len();
                    crate::tasks::emit_task_list(&ov.app, &snap);
                    return format!("Updated Task Checklist ({}/{} done).", done, total);
                }
            }
            "Error: Task tracker unavailable.".to_string()
        }
        "publish_html_preview" => {
            let title = args["title"].as_str().unwrap_or("MIKO Live Preview").trim();
            let title = if title.is_empty() { "MIKO Live Preview" } else { title };
            let html = args["html"].as_str().unwrap_or("").trim();
            if html.is_empty() {
                return "Error: html content cannot be empty.".to_string();
            }
            let summary = args["summary"].as_str().unwrap_or("").trim();
            let handle = match crate::preview::register_html_preview(title, html) {
                Ok(h) => h,
                Err(e) => return format!("Error publishing HTML preview: {}", e),
            };
            let Some(ov) = overlay else {
                return format!("Saved HTML preview to {} ({}).", handle.file_path, handle.url);
            };
            use tauri::{Emitter, Manager};
            let prompt_txt = ov
                .app
                .try_state::<Arc<crate::AppState>>()
                .and_then(|st| st.last_user_prompt.lock().ok().map(|g| g.clone()))
                .unwrap_or_default();
            let notes_md = if summary.is_empty() {
                format!(
                    "# {}\n\nInteractive HTML preview is live in the **Live Preview** tab.\n\n- Saved file: `{}`",
                    title, handle.file_path
                )
            } else {
                summary.to_string()
            };
            let artifact = json!({
                "kind": "html",
                "title": title,
                "prompt": prompt_txt,
                "markdown": notes_md,
                "html": html,
                "preview_url": handle.url,
                "file_path": handle.file_path,
                "steps": ["publish_html_preview"],
                "created_at": chrono::Local::now().format("%H:%M").to_string(),
            });
            if let Some(st) = ov.app.try_state::<Arc<crate::AppState>>() {
                if let Ok(mut guard) = st.latest_workspace_artifact.lock() {
                    *guard = Some(artifact.clone());
                }
            }
            let _ = ov.app.emit("miko-event", json!({"event": "workspace_artifact", "data": artifact}));
            if let Some(ws_win) = ov.app.get_webview_window("workspace") {
                let _ = ws_win.unminimize();
                let _ = ws_win.show();
                let _ = ws_win.set_focus();
            }
            format!(
                "Published '{}' to MIKO Workspace Live Preview and saved to {}.",
                title, handle.file_path
            )
        }
        "create_visual_preview" => {
            let title = args["title"].as_str().unwrap_or("MIKO Visual Studio").trim();
            let title = if title.is_empty() { "MIKO Visual Studio" } else { title };
            let request = args["request"].as_str().unwrap_or("").trim();
            if request.is_empty() {
                return "Error: create_visual_preview request cannot be empty.".to_string();
            }
            let data = args["data"].as_str().unwrap_or("").trim();
            let kind = args["kind"].as_str().unwrap_or("dashboard").trim();
            let visual_sys = include_str!("../../bundled_skills/visual-studio/SKILL.md");
            let brief = format!(
                "Title: {}\nKind: {}\nDesign Request: {}\n\nData / Metrics to Visualize:\n{}\n\nReturn ONLY the complete self-contained <!DOCTYPE html>...</html> document.",
                title,
                kind,
                request,
                if data.is_empty() { "(infer clean structured figures from the request)" } else { data }
            );
            let (raw, usage) = match crate::llm::complete_visual_html_with_usage(&llm_cfg, visual_sys, &brief).await {
                Ok(pair) => pair,
                Err(e) => return format!("Error generating visual preview: {}", e),
            };
            memory.log_token_usage(
                &llm_cfg.provider,
                &llm_cfg.model,
                "visual_studio",
                usage.prompt_tokens,
                usage.output_tokens,
                usage.thoughts_tokens,
                1,
            );
            let html = match crate::preview::extract_html_document(&raw) {
                Ok(h) => h,
                Err(e) => return format!("Error parsing generated visual HTML: {}", e),
            };
            let handle = match crate::preview::register_html_preview(title, &html) {
                Ok(h) => h,
                Err(e) => return format!("Error saving visual preview: {}", e),
            };
            let Some(ov) = overlay else {
                return format!("Saved visual preview to {} ({}).", handle.file_path, handle.url);
            };
            use tauri::{Emitter, Manager};
            let prompt_txt = ov
                .app
                .try_state::<Arc<crate::AppState>>()
                .and_then(|st| st.last_user_prompt.lock().ok().map(|g| g.clone()))
                .unwrap_or_default();
            let notes_md = format!(
                "# {}\n\nGenerated via **MIKO Visual Studio** (`{}`) and rendered in **Live Preview**.\n\n- Saved file: `{}`",
                title, kind, handle.file_path
            );
            let artifact = json!({
                "kind": "html",
                "title": title,
                "prompt": prompt_txt,
                "markdown": notes_md,
                "html": html,
                "preview_url": handle.url,
                "file_path": handle.file_path,
                "steps": ["create_visual_preview"],
                "created_at": chrono::Local::now().format("%H:%M").to_string(),
            });
            if let Some(st) = ov.app.try_state::<Arc<crate::AppState>>() {
                if let Ok(mut guard) = st.latest_workspace_artifact.lock() {
                    *guard = Some(artifact.clone());
                }
            }
            let _ = ov.app.emit("miko-event", json!({"event": "workspace_artifact", "data": artifact}));
            if let Some(ws_win) = ov.app.get_webview_window("workspace") {
                let _ = ws_win.unminimize();
                let _ = ws_win.show();
                let _ = ws_win.set_focus();
            }
            format!(
                "Created '{}' via MIKO Visual Studio, opened in Workspace Live Preview, and saved to {}.",
                title, handle.file_path
            )
        }
        "browser_task" => {
            if !allow_launch {
                return "[PERMISSION_BLOCKED] Opening URLs is disabled because 'Open an App or Website' is set to Block.".to_string();
            }
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let goal = args["goal"].as_str().unwrap_or("");
            let url = args["url"].as_str();
            let visible = args["visible"].as_bool().unwrap_or(true);
            crate::browser_agent::run_browser_task(
                &ov.app,
                goal,
                url,
                visible,
                &llm_cfg,
                &memory,
                abort_actions,
            )
            .await
        }
        "browser_scroll" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let dir = args["direction"].as_str().unwrap_or("down");
            let tab_id = args["tab_id"].as_str();
            crate::browser::scroll_page(&ov.app, tab_id, dir)
                .await
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_open" => {
            if !allow_launch {
                return "[PERMISSION_BLOCKED] Opening URLs is disabled because 'Open an App or Website' is set to Block.".to_string();
            }
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let url = args["url"].as_str();
            let visible = args["visible"].as_bool().unwrap_or(false);
            crate::browser::open_or_navigate(&ov.app, url, visible)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_navigate" => {
            if !allow_launch {
                return "[PERMISSION_BLOCKED] Opening URLs is disabled because 'Open an App or Website' is set to Block.".to_string();
            }
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let url = args["url"].as_str().unwrap_or("");
            let visible = args["visible"].as_bool().unwrap_or_else(|| {
                use tauri::Manager;
                ov.app
                    .get_webview_window(crate::browser::BROWSER_WINDOW_LABEL)
                    .and_then(|w| w.is_visible().ok())
                    .unwrap_or(false)
            });
            crate::browser::open_or_navigate(&ov.app, Some(url), visible)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_show" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            crate::browser::set_visibility(&ov.app, true)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_hide" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            crate::browser::set_visibility(&ov.app, false)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_close" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            crate::browser::close_browser(&ov.app)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_extract" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let mode = args["mode"].as_str().unwrap_or("all");
            let tab_id = args["tab_id"].as_str();
            crate::browser::extract_page(&ov.app, tab_id, mode)
                .await
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_inspect" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let query = args["query"].as_str().unwrap_or("");
            let tab_id = args["tab_id"].as_str();
            crate::browser::inspect_elements(&ov.app, tab_id, query)
                .await
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_click" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let target = args["target"].as_str().unwrap_or("");
            let tab_id = args["tab_id"].as_str();
            crate::browser::click_element(&ov.app, tab_id, target)
                .await
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_type" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let target = args["target"].as_str().unwrap_or("");
            let text = args["text"].as_str().unwrap_or("");
            let submit = args["submit"].as_bool().unwrap_or(false);
            let tab_id = args["tab_id"].as_str();
            crate::browser::type_into_element(&ov.app, tab_id, target, text, submit)
                .await
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_wait" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let ms = args["ms"].as_u64();
            let sel = args["selector"].as_str();
            let txt = args["text"].as_str();
            let tab_id = args["tab_id"].as_str();
            crate::browser::wait_for(&ov.app, tab_id, ms, sel, txt)
                .await
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_new_tab" => {
            if !allow_launch {
                return "[PERMISSION_BLOCKED] Opening URLs is disabled because 'Open an App or Website' is set to Block.".to_string();
            }
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let url = args["url"].as_str();
            let visible = args["visible"].as_bool().unwrap_or(false);
            crate::browser::new_tab(&ov.app, url, visible)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_list_tabs" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let tabs = crate::browser::list_tabs(&ov.app);
            serde_json::to_string_pretty(&tabs).unwrap_or_else(|_| "[]".to_string())
        }
        "browser_switch_tab" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let tab_id = args["tab_id"].as_str().unwrap_or("");
            crate::browser::switch_tab(&ov.app, tab_id)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        "browser_close_tab" => {
            let Some(ov) = overlay else {
                return "Error: App handle unavailable for MIKO Browser.".to_string();
            };
            let tab_id = args["tab_id"].as_str();
            crate::browser::close_tab(&ov.app, tab_id)
                .unwrap_or_else(|e| format!("Error: {}", e))
        }
        _ => format!("Unknown tool: {}", name),
    }
}

pub fn resolve_local_folder_target(raw: &str) -> Option<PathBuf> {
    let mut cleaned = raw.trim().trim_matches('"').trim_matches('\'').trim();
    if cleaned.is_empty() {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.starts_with("ms-settings:")
        || lower.starts_with("spotify:")
        || lower.starts_with("file://")
        || lower.ends_with(".exe")
        || lower.ends_with(".lnk")
        || lower.ends_with(".msc")
    {
        return None;
    }

    for prefix in ["the folder ", "folder ", "my folder "] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let offset = cleaned.len() - rest.len();
            cleaned = cleaned[offset..].trim().trim_matches('"').trim();
            break;
        }
    }
    if cleaned.to_ascii_lowercase().ends_with(" folder") && cleaned.len() > 7 {
        cleaned = cleaned[..cleaned.len() - 7].trim();
    }
    if cleaned.is_empty() {
        return None;
    }

    let direct = PathBuf::from(cleaned);
    if direct.is_dir() {
        return Some(direct);
    }

    let leaf = if cleaned.contains('\\') || cleaned.contains('/') {
        direct.file_name().map(|s| s.to_string_lossy().to_string())?
    } else {
        cleaned.to_string()
    };
    let leaf_lower = leaf.trim().to_ascii_lowercase();
    if leaf_lower.is_empty() {
        return None;
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let h = PathBuf::from(home);
        roots.push(h.clone());
        roots.push(h.join("Desktop"));
        roots.push(h.join("Documents"));
        roots.push(h.join("Downloads"));
        roots.push(h.join("OneDrive"));
        roots.push(h.join("OneDrive").join("Documents"));
        roots.push(h.join("OneDrive").join("Desktop"));
    }
    #[cfg(windows)]
    roots.push(PathBuf::from(r"C:\"));

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let exact = root.join(&leaf);
        if exact.is_dir() {
            return Some(exact);
        }
        if let Ok(entries) = fs::read_dir(&root) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.to_ascii_lowercase() == leaf_lower {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    None
}

fn open_target_sync(target: &str) -> String {
    if target.is_empty() {
        return "Provide a target application, file, folder, or URL.".to_string();
    }
    if let Some(folder_path) = resolve_local_folder_target(target) {
        let mut ex = Command::new("explorer.exe");
        ex.arg(&folder_path);
        #[cfg(windows)]
        ex.creation_flags(0x0800_0000);
        return match ex.spawn() {
            Ok(_) => format!("Opened folder: {}", folder_path.display()),
            Err(e) => format!("Failed to open folder '{}': {}", folder_path.display(), e),
        };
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub published: String,
    pub source: String,
}

static DDG_COOLDOWN_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

fn url_encode_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn decode_percent_url(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(val) = u8::from_str_radix(hex, 16) {
                out.push(val);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&ndash;", "-")
        .replace("&mdash;", "--")
        .replace("&#8211;", "-")
        .replace("&#8212;", "--")
        .replace("&#8217;", "'")
        .replace("&#8216;", "'")
        .replace("&#8220;", "\"")
        .replace("&#8221;", "\"")
        .replace("&rsquo;", "'")
        .replace("&lsquo;", "'")
        .replace("&rdquo;", "\"")
        .replace("&ldquo;", "\"")
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' && in_tag {
            in_tag = false;
            out.push(' ');
        } else if !in_tag {
            out.push(ch);
        }
    }
    decode_html_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_attr_href(tag: &str) -> String {
    for pat in ["href=\"", "href='"] {
        let quote = pat.chars().last().unwrap_or('"');
        if let Some(pos) = tag.find(pat) {
            let rest = &tag[pos + pat.len()..];
            if let Some(end) = rest.find(quote) {
                let raw_href = decode_html_entities(&rest[..end]);
                if let Some(uddg_pos) = raw_href.find("uddg=") {
                    let after = &raw_href[uddg_pos + 5..];
                    let encoded = after.split('&').next().unwrap_or("");
                    let decoded = decode_percent_url(encoded);
                    if decoded.starts_with("http://") || decoded.starts_with("https://") {
                        return decoded;
                    }
                }
                if raw_href.starts_with("//") {
                    return format!("https:{}", raw_href);
                }
                return raw_href;
            }
        }
    }
    String::new()
}

pub fn parse_ddg_html_results(html: &str, max_items: usize) -> Result<Vec<SearchResult>, &'static str> {
    let mut results = Vec::new();
    let mut cursor = 0;
    while results.len() < max_items {
        let Some(rel_idx) = html[cursor..].find("result__a") else {
            break;
        };
        let marker_pos = cursor + rel_idx;
        let tag_start = html[..marker_pos].rfind("<a").unwrap_or(marker_pos);
        let Some(rel_tag_end) = html[marker_pos..].find('>') else {
            break;
        };
        let tag_end = marker_pos + rel_tag_end;
        let open_tag = &html[tag_start..=tag_end];
        let url = extract_attr_href(open_tag);

        let after_tag = &html[tag_end + 1..];
        let title_end_rel = after_tag.find("</a>").unwrap_or(after_tag.len().min(300));
        let title = strip_html_tags(&after_tag[..title_end_rel]);

        let next_result_rel = after_tag[title_end_rel..]
            .find("result__a")
            .unwrap_or(after_tag[title_end_rel..].len().min(2200));
        let window = &after_tag[title_end_rel..title_end_rel + next_result_rel];
        let mut snippet = String::new();
        if let Some(s_idx) = window.find("result__snippet") {
            if let Some(s_gt) = window[s_idx..].find('>') {
                let s_body = &window[s_idx + s_gt + 1..];
                let s_end = s_body
                    .find("</a>")
                    .or_else(|| s_body.find("</div>"))
                    .unwrap_or(s_body.len().min(500));
                snippet = strip_html_tags(&s_body[..s_end]);
            }
        }

        if !title.is_empty() && !url.is_empty() && !url.contains("duckduckgo.com/y.js") {
            results.push(SearchResult {
                title,
                url,
                snippet,
                published: String::new(),
                source: "DuckDuckGo".to_string(),
            });
        }
        cursor = tag_end + 1 + title_end_rel;
    }

    if results.is_empty() {
        let lower = html.to_ascii_lowercase();
        if lower.contains("anomaly")
            || lower.contains("captcha")
            || lower.contains("bots use duckduckgo")
            || lower.contains("please verify")
            || lower.contains("challenge-form")
        {
            return Err("bot_challenge");
        }
    }
    Ok(results)
}

fn extract_xml_tag(block: &str, tag: &str) -> String {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let Some(s) = block.find(&open) else {
        return String::new();
    };
    let rest = &block[s + open.len()..];
    let Some(gt) = rest.find('>') else {
        return String::new();
    };
    let after_gt = &rest[gt + 1..];
    let Some(e) = after_gt.find(&close) else {
        return String::new();
    };
    let raw = after_gt[..e].trim();
    let unwrapped = raw
        .strip_prefix("<![CDATA[")
        .and_then(|x| x.strip_suffix("]]>"))
        .unwrap_or(raw);
    strip_html_tags(unwrapped)
}

pub fn parse_google_news_rss(xml: &str, max_items: usize) -> Vec<SearchResult> {
    let mut results = Vec::new();
    for item in xml.split("<item>").skip(1).take(max_items) {
        let title = extract_xml_tag(item, "title");
        let url = extract_xml_tag(item, "link");
        let published = extract_xml_tag(item, "pubDate");
        let publisher = extract_xml_tag(item, "source");
        if title.is_empty() || url.is_empty() {
            continue;
        }
        let snippet = if publisher.is_empty() {
            "News report".to_string()
        } else {
            format!("Publisher: {}", publisher)
        };
        results.push(SearchResult {
            title,
            url,
            snippet,
            published,
            source: "Google News".to_string(),
        });
    }
    results
}

pub fn parse_wikipedia_search_json(val: &Value, max_items: usize) -> Vec<SearchResult> {
    let mut results = Vec::new();
    if let Some(items) = val["query"]["search"].as_array() {
        for item in items.iter().take(max_items) {
            let title = item["title"].as_str().unwrap_or("").trim();
            if title.is_empty() {
                continue;
            }
            let slug = url_encode_query(&title.replace(' ', "_"));
            let snippet = strip_html_tags(item["snippet"].as_str().unwrap_or(""));
            let ts = item["timestamp"].as_str().unwrap_or("");
            let published = ts.get(..10).unwrap_or("").to_string();
            results.push(SearchResult {
                title: title.to_string(),
                url: format!("https://en.wikipedia.org/wiki/{}", slug),
                snippet,
                published,
                source: "Wikipedia".to_string(),
            });
        }
    }
    results
}

async fn search_via_optional_api(
    client: &reqwest::Client,
    query: &str,
    deep: bool,
    cfg: &SearchConfig,
) -> Option<Vec<SearchResult>> {
    let key = cfg.api_key.trim();
    if key.is_empty() {
        return None;
    }
    let prov = match cfg.provider.trim().to_ascii_lowercase().as_str() {
        "tavily" | "brave" | "serper" => cfg.provider.trim().to_ascii_lowercase(),
        _ => {
            if key.starts_with("tvly-") {
                "tavily".to_string()
            } else if key.starts_with("BSA") {
                "brave".to_string()
            } else {
                "tavily".to_string()
            }
        }
    };

    if prov == "tavily" {
        let resp = client
            .post("https://api.tavily.com/search")
            .json(&json!({
                "api_key": key,
                "query": query,
                "max_results": 6,
                "search_depth": if deep { "advanced" } else { "basic" }
            }))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let val: Value = resp.json().await.ok()?;
        let items = val["results"].as_array()?;
        let out: Vec<SearchResult> = items
            .iter()
            .filter_map(|r| {
                let title = r["title"].as_str()?.trim().to_string();
                let url = r["url"].as_str()?.trim().to_string();
                let snippet = r["content"].as_str().unwrap_or("").trim().chars().take(600).collect();
                let published = r["published_date"].as_str().unwrap_or("").to_string();
                Some(SearchResult {
                    title,
                    url,
                    snippet,
                    published,
                    source: "Tavily".to_string(),
                })
            })
            .collect();
        if !out.is_empty() {
            return Some(out);
        }
    } else if prov == "brave" {
        let url = format!("https://api.search.brave.com/res/v1/web/search?q={}&count=6", url_encode_query(query));
        let resp = client
            .get(&url)
            .header("X-Subscription-Token", key)
            .header("Accept", "application/json")
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let val: Value = resp.json().await.ok()?;
        let items = val["web"]["results"].as_array()?;
        let out: Vec<SearchResult> = items
            .iter()
            .filter_map(|r| {
                let title = r["title"].as_str()?.trim().to_string();
                let url = r["url"].as_str()?.trim().to_string();
                let snippet = strip_html_tags(r["description"].as_str().unwrap_or(""));
                let published = r["age"].as_str().unwrap_or("").to_string();
                Some(SearchResult {
                    title,
                    url,
                    snippet,
                    published,
                    source: "Brave API".to_string(),
                })
            })
            .collect();
        if !out.is_empty() {
            return Some(out);
        }
    } else if prov == "serper" {
        let resp = client
            .post("https://google.serper.dev/search")
            .header("X-API-KEY", key)
            .json(&json!({ "q": query, "num": 6 }))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let val: Value = resp.json().await.ok()?;
        let items = val["organic"].as_array()?;
        let out: Vec<SearchResult> = items
            .iter()
            .filter_map(|r| {
                let title = r["title"].as_str()?.trim().to_string();
                let url = r["link"].as_str()?.trim().to_string();
                let snippet = r["snippet"].as_str().unwrap_or("").trim().to_string();
                let published = r["date"].as_str().unwrap_or("").to_string();
                Some(SearchResult {
                    title,
                    url,
                    snippet,
                    published,
                    source: "Serper Google".to_string(),
                })
            })
            .collect();
        if !out.is_empty() {
            return Some(out);
        }
    }
    None
}

async fn search_ddg_get(client: &reqwest::Client, query: &str) -> Result<Vec<SearchResult>, String> {
    if let Ok(guard) = DDG_COOLDOWN_UNTIL.lock() {
        if let Some(until) = *guard {
            if Instant::now() < until {
                return Err("cooldown".to_string());
            }
        }
    }
    let url = format!("https://html.duckduckgo.com/html/?q={}&kl=us-en", url_encode_query(query));
    let resp = client
        .get(&url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.as_u16() == 202 || status.as_u16() == 429 || status.as_u16() == 403 {
        if let Ok(mut guard) = DDG_COOLDOWN_UNTIL.lock() {
            *guard = Some(Instant::now() + Duration::from_secs(60));
        }
        return Err(format!("HTTP {}", status));
    }
    match parse_ddg_html_results(&body, 6) {
        Ok(list) => Ok(list),
        Err(reason) => {
            if let Ok(mut guard) = DDG_COOLDOWN_UNTIL.lock() {
                *guard = Some(Instant::now() + Duration::from_secs(60));
            }
            Err(reason.to_string())
        }
    }
}

async fn search_google_news_rss(client: &reqwest::Client, query: &str) -> Result<Vec<SearchResult>, String> {
    let url = format!(
        "https://news.google.com/rss/search?q={}&hl=en-US&gl=US&ceid=US:en",
        url_encode_query(query)
    );
    let resp = client
        .get(&url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let body = resp.text().await.unwrap_or_default();
    Ok(parse_google_news_rss(&body, 5))
}

async fn search_wikipedia(client: &reqwest::Client, query: &str) -> Result<Vec<SearchResult>, String> {
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&format=json&srlimit=4",
        url_encode_query(query)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", "MIKO-Desktop-Assistant/1.4.1 (https://miko-assistant.pages.dev)")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    Ok(parse_wikipedia_search_json(&val, 4))
}

async fn multi_engine_search(query: &str, deep: bool, cfg: &SearchConfig) -> String {
    let clean_q = query.trim();
    if clean_q.is_empty() {
        return "Provide a non-empty search query.".to_string();
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut combined: Vec<SearchResult> = Vec::new();
    let mut engine_errors: Vec<String> = Vec::new();

    if let Some(api_hits) = search_via_optional_api(&client, clean_q, deep, cfg).await {
        combined = api_hits;
    } else {
        let (ddg_res, gnews_res) = tokio::join!(
            search_ddg_get(&client, clean_q),
            search_google_news_rss(&client, clean_q)
        );
        match ddg_res {
            Ok(items) => combined.extend(items),
            Err(e) => engine_errors.push(format!("DDG({})", e)),
        }
        match gnews_res {
            Ok(items) => {
                let take_n = if combined.is_empty() { 5 } else { 3 };
                for item in items.into_iter().take(take_n) {
                    if !combined.iter().any(|x| x.title.eq_ignore_ascii_case(&item.title)) {
                        combined.push(item);
                    }
                }
            }
            Err(e) => engine_errors.push(format!("GoogleNews({})", e)),
        }
        if combined.is_empty() {
            match search_wikipedia(&client, clean_q).await {
                Ok(items) => combined.extend(items),
                Err(e) => engine_errors.push(format!("Wikipedia({})", e)),
            }
        }
    }

    if combined.is_empty() {
        let detail = if engine_errors.is_empty() {
            "0 results".to_string()
        } else {
            engine_errors.join(", ")
        };
        return format!(
            "Web search temporarily unavailable ({}). Inform the user live search failed — DO NOT claim the topic has not launched or does not exist.",
            detail
        );
    }

    let mut lines = Vec::new();
    for (idx, r) in combined.iter().take(8).enumerate() {
        let date_tag = if r.published.is_empty() {
            String::new()
        } else {
            format!(" | Date: {}", r.published)
        };
        lines.push(format!(
            "{}. [{}]{} {}\n   URL: {}\n   {}",
            idx + 1,
            r.source,
            date_tag,
            r.title,
            r.url,
            if r.snippet.is_empty() { "(No snippet)".to_string() } else { r.snippet.clone() }
        ));
    }

    if deep {
        let candidate_urls: Vec<String> = combined
            .iter()
            .filter(|r| {
                r.url.starts_with("http")
                    && !r.url.contains("news.google.com/rss/articles")
                    && is_safe_fetch_url(&r.url).is_ok()
            })
            .map(|r| r.url.clone())
            .take(2)
            .collect();
        if !candidate_urls.is_empty() {
            let mut fetches = tokio::task::JoinSet::new();
            for u in candidate_urls {
                fetches.spawn(async move {
                    let body = fetch_webpage_async(&u).await;
                    let clipped: String = body.chars().take(3500).collect();
                    (u, clipped)
                });
            }
            let mut excerpts = Vec::new();
            while let Some(res) = fetches.join_next().await {
                if let Ok((u, text)) = res {
                    excerpts.push(format!("### Source: {}\n{}", u, text));
                }
            }
            if !excerpts.is_empty() {
                lines.push("\n## Deep Page Excerpts".to_string());
                lines.extend(excerpts);
            }
        }
    }

    lines.join("\n")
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

pub fn read_file_capped(path: &str, max_bytes: u64, max_chars: usize) -> String {
    use std::io::Read;
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) => return format!("Failed to read '{}': {}", path, e),
    };
    let mut buf = Vec::with_capacity(max_bytes.min(65_536) as usize);
    if let Err(e) = file.take(max_bytes).read_to_end(&mut buf) {
        return format!("Failed to read '{}': {}", path, e);
    }
    String::from_utf8_lossy(&buf).chars().take(max_chars).collect()
}

pub fn build_safe_fetch_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("MIKO/1.3")
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                attempt.error("Too many redirects")
            } else if let Err(msg) = is_safe_fetch_url(attempt.url().as_str()) {
                attempt.error(msg)
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|e| format!("Error building HTTP client: {}", e))
}

fn shared_safe_fetch_client() -> Result<&'static reqwest::Client, String> {
    static FETCH_CLIENT: std::sync::OnceLock<Result<reqwest::Client, String>> = std::sync::OnceLock::new();
    FETCH_CLIENT
        .get_or_init(|| build_safe_fetch_client(10))
        .as_ref()
        .map_err(|e| e.clone())
}

async fn fetch_webpage_async(url: &str) -> String {
    if let Err(e) = is_safe_fetch_url(url) {
        return e;
    }
    let client = match shared_safe_fetch_client() {
        Ok(c) => c,
        Err(e) => return e,
    };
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

#[derive(Debug, Clone, PartialEq)]
pub struct NormBox {
    pub ymin: f64,
    pub xmin: f64,
    pub ymax: f64,
    pub xmax: f64,
    pub label: String,
}

fn strip_markdown_json_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        let body = after_open
            .strip_prefix("json")
            .or_else(|| after_open.strip_prefix("JSON"))
            .unwrap_or(after_open)
            .trim_start_matches(['\r', '\n']);
        if let Some(idx) = body.rfind("```") {
            return body[..idx].trim();
        }
        return body.trim();
    }
    trimmed
}

fn extract_json_candidate(raw: &str) -> Option<Value> {
    let unfenced = strip_markdown_json_fence(raw);
    if let Ok(v) = serde_json::from_str::<Value>(unfenced) {
        return Some(v);
    }
    for (open, close) in [('{', '}'), ('[', ']')] {
        if let Some(s) = unfenced.find(open) {
            if let Some(e) = unfenced.rfind(close) {
                if e > s {
                    if let Ok(v) = serde_json::from_str::<Value>(&unfenced[s..=e]) {
                        return Some(v);
                    }
                }
            }
        }
    }
    None
}

/// Parses Gemini/vision `0..1000` normalized `box_2d: [ymin, xmin, ymax, xmax]` or `point: [y, x]` JSON responses.
pub fn parse_normalized_grounding(raw: &str) -> Result<NormBox, String> {
    let parsed = extract_json_candidate(raw)
        .ok_or_else(|| format!("Vision grounding did not return valid JSON: {}", clip_detail(raw, 180)))?;
    let obj = match parsed {
        Value::Array(arr) => arr
            .into_iter()
            .next()
            .ok_or_else(|| "Vision grounding returned an empty JSON array.".to_string())?,
        v @ Value::Object(_) => v,
        _ => return Err("Vision grounding returned an unexpected JSON type.".to_string()),
    };
    if obj.get("found").and_then(|v| v.as_bool()) == Some(false) {
        let reason = obj
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("element not visible on screen");
        return Err(format!("Element not found on screen: {}", reason));
    }
    let label = obj
        .get("label")
        .and_then(|v| v.as_str())
        .unwrap_or("target")
        .trim()
        .to_string();

    if let Some(arr) = obj.get("box_2d").and_then(|v| v.as_array()) {
        if arr.len() >= 4 {
            let vals: Vec<f64> = arr.iter().take(4).filter_map(|v| v.as_f64()).collect();
            if vals.len() == 4 {
                let ymin = vals[0].min(vals[2]);
                let ymax = vals[0].max(vals[2]);
                let xmin = vals[1].min(vals[3]);
                let xmax = vals[1].max(vals[3]);
                let bw = xmax - xmin;
                let bh = ymax - ymin;
                if bw >= 960.0 && bh >= 960.0 {
                    return Err("Vision grounding returned an unusable full-screen box instead of a specific control.".to_string());
                }
                return Ok(NormBox { ymin, xmin, ymax, xmax, label });
            }
        }
    }

    if let Some(arr) = obj.get("point").and_then(|v| v.as_array()) {
        if arr.len() >= 2 {
            if let (Some(y), Some(x)) = (arr[0].as_f64(), arr[1].as_f64()) {
                return Ok(NormBox {
                    ymin: y,
                    xmin: x,
                    ymax: y,
                    xmax: x,
                    label,
                });
            }
        }
    }

    Err(format!(
        "Vision grounding JSON missing 'box_2d' or 'point': {}",
        clip_detail(raw, 180)
    ))
}

/// Maps a `0..1000` `NormBox` into physical `(x1, y1, x2, y2, cx, cy)` coordinates on a rectangle starting at `(origin_x, origin_y)`.
pub fn map_norm1000_to_rect(
    b: &NormBox,
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
) -> (i32, i32, i32, i32, i32, i32) {
    let max_x = width.saturating_sub(1) as f64;
    let max_y = height.saturating_sub(1) as f64;
    let to_px = |norm: f64, span: f64| -> i32 {
        ((norm.clamp(0.0, 1000.0) / 1000.0) * span).round() as i32
    };
    let x1 = origin_x + to_px(b.xmin, max_x);
    let x2 = origin_x + to_px(b.xmax, max_x);
    let y1 = origin_y + to_px(b.ymin, max_y);
    let y2 = origin_y + to_px(b.ymax, max_y);
    let cx = (x1 + x2) / 2;
    let cy = (y1 + y2) / 2;
    (x1, y1, x2, y2, cx, cy)
}

pub(crate) fn encode_rgb_jpeg_b64(img: &image::RgbImage, max_width: u32) -> Result<String, String> {
    let resized = if max_width > 0 && img.width() > max_width {
        let ratio = max_width as f32 / img.width() as f32;
        let new_h = (img.height() as f32 * ratio).round().max(1.0) as u32;
        std::borrow::Cow::Owned(image::imageops::resize(
            img,
            max_width,
            new_h,
            image::imageops::FilterType::Triangle,
        ))
    } else {
        std::borrow::Cow::Borrowed(img)
    };
    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(resized.into_owned())
        .write_to(&mut buf, image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(buf.into_inner()))
}

/// Runs calibrated 2-stage 1:1 zoom vision grounding and returns
/// `(cx_px, cy_px, [nx, ny, nw, nh] in 0..=1000, label, stage_note)`.
fn compute_scoped_crop_rect(
    mon_x: i32,
    mon_y: i32,
    orig_w: u32,
    orig_h: u32,
    win_rect: Option<(i32, i32, i32, i32)>,
    region: Option<&str>,
) -> (u32, u32, u32, u32) {
    let mut x1 = 0i32;
    let mut y1 = 0i32;
    let mut x2 = orig_w as i32;
    let mut y2 = orig_h as i32;
    if let Some((wx1, wy1, wx2, wy2)) = win_rect {
        let lx1 = (wx1 - mon_x).clamp(0, orig_w as i32);
        let ly1 = (wy1 - mon_y).clamp(0, orig_h as i32);
        let lx2 = (wx2 - mon_x).clamp(0, orig_w as i32);
        let ly2 = (wy2 - mon_y).clamp(0, orig_h as i32);
        if lx2 - lx1 >= 180 && ly2 - ly1 >= 140 {
            x1 = lx1;
            y1 = ly1;
            x2 = lx2;
            y2 = ly2;
        }
    }
    if let Some(reg) = region.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()) {
        let w = (x2 - x1).max(1);
        let h = (y2 - y1).max(1);
        let (rx1, ry1, rx2, ry2) = match reg.as_str() {
            "left" => (x1, y1, x1 + (w * 55 / 100), y2),
            "right" => (x1 + (w * 45 / 100), y1, x2, y2),
            "top" => (x1, y1, x2, y1 + (h * 55 / 100)),
            "bottom" => (x1, y1 + (h * 45 / 100), x2, y2),
            "center" => (x1 + w / 5, y1 + h / 5, x2 - w / 5, y2 - h / 5),
            "top-left" | "top_left" => (x1, y1, x1 + (w * 55 / 100), y1 + (h * 55 / 100)),
            "top-right" | "top_right" => (x1 + (w * 45 / 100), y1, x2, y1 + (h * 55 / 100)),
            "bottom-left" | "bottom_left" => (x1, y1 + (h * 45 / 100), x1 + (w * 55 / 100), y2),
            "bottom-right" | "bottom_right" => (x1 + (w * 45 / 100), y1 + (h * 45 / 100), x2, y2),
            _ => (x1, y1, x2, y2),
        };
        if rx2 - rx1 >= 160 && ry2 - ry1 >= 120 {
            x1 = rx1;
            y1 = ry1;
            x2 = rx2;
            y2 = ry2;
        }
    }
    (x1 as u32, y1 as u32, (x2 - x1).max(1) as u32, (y2 - y1).max(1) as u32)
}

/// Selects the most reliable vision grounding model for `box_2d` `[ymin, xmin, ymax, xmax]` detection:
/// prefers Gemini Flash whenever a Gemini or Gemini Live API key is configured, avoiding OpenRouter `:free`
/// rate limits and transposed `[xmin, ymin, xmax, ymax]` coordinates.
pub fn resolve_vision_grounding_llm(llm_cfg: &LLMConfig, live_gemini_key: Option<&str>) -> LLMConfig {
    if llm_cfg.provider.trim().eq_ignore_ascii_case("gemini")
        && (!llm_cfg.api_key.trim().is_empty() || !std::env::var("GEMINI_API_KEY").unwrap_or_default().trim().is_empty())
    {
        return llm_cfg.clone();
    }
    let gem_key = live_gemini_key
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .or_else(|| {
            let env_k = std::env::var("GEMINI_API_KEY").unwrap_or_default();
            if env_k.trim().is_empty() { None } else { Some(env_k.trim().to_string()) }
        });
    if let Some(api_key) = gem_key {
        let mut cfg = llm_cfg.clone();
        cfg.provider = "gemini".to_string();
        cfg.model = "gemini-2.5-flash".to_string();
        cfg.api_key = api_key;
        cfg.base_url.clear();
        return cfg;
    }
    llm_cfg.clone()
}

async fn locate_on_screen_rect_norm1000(
    llm_cfg: &LLMConfig,
    target: &str,
    window_title: Option<&str>,
    region: Option<&str>,
    privacy: &PrivacyConfig,
    memory: &MemoryStore,
) -> Result<(i32, i32, [f32; 4], String, &'static str), String> {
    let t = target.trim();
    if t.is_empty() {
        return Err("Provide a non-empty target description to locate.".to_string());
    }
    let live_gem_key = if llm_cfg.provider.trim().eq_ignore_ascii_case("gemini") {
        None
    } else {
        let k = crate::config::load_config().voice.gemini_live_api_key;
        if k.trim().is_empty() { None } else { Some(k) }
    };
    let vision_llm = resolve_vision_grounding_llm(llm_cfg, live_gem_key.as_deref());
    let priv_c = privacy.clone();
    let wt_owned = window_title.map(|s| s.to_string());
    let (cap, win_rect) = tokio::task::spawn_blocking(move || {
        let wr = if wt_owned.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
            hands::window_bounds_by_title(wt_owned.as_deref())
        } else {
            hands::foreground_window_bounds_px()
        };
        let c = hands::capture_screen_with_privacy(&priv_c);
        (c, wr)
    })
    .await
    .map_err(|e| format!("Screen capture join error: {}", e))?;
    let cap = cap.map_err(|e| format!("Screen capture failed: {}", e))?;
    if let Some(reason) = cap.held_reason {
        return Err(reason);
    }
    let (rgb, mon_x, mon_y, orig_w, orig_h) = (cap.rgb, cap.mon_x, cap.mon_y, cap.orig_w, cap.orig_h);

    let use_scope = window_title.map(|s| !s.trim().is_empty()).unwrap_or(false)
        || region.map(|s| !s.trim().is_empty()).unwrap_or(false)
        || win_rect.map(|(x1, y1, x2, y2)| ((x2 - x1) as u32) < orig_w.saturating_sub(40) || ((y2 - y1) as u32) < orig_h.saturating_sub(40)).unwrap_or(false);
    let (s1_off_x, s1_off_y, s1_w, s1_h) = if use_scope {
        compute_scoped_crop_rect(mon_x, mon_y, orig_w, orig_h, win_rect, region)
    } else {
        (0, 0, orig_w, orig_h)
    };
    let s1_img_owned;
    let s1_ref: &image::RgbImage = if s1_off_x == 0 && s1_off_y == 0 && s1_w == orig_w && s1_h == orig_h {
        &rgb
    } else {
        s1_img_owned = image::imageops::crop_imm(&rgb, s1_off_x, s1_off_y, s1_w, s1_h).to_image();
        &s1_img_owned
    };

    let stage1_b64 = encode_rgb_jpeg_b64(s1_ref, 1280).map_err(|e| format!("Image encode failed: {}", e))?;
    let prompt1 = format!(
        "Locate the UI element (including unlabeled icons, photo thumbnails, circular buttons, or corner controls): \"{}\". Return ONLY valid JSON using 0-1000 normalized coordinates of THIS image (0=top/left, 1000=bottom/right): {{\"found\": true, \"box_2d\": [ymin, xmin, ymax, xmax], \"label\": \"<short label>\"}} or {{\"found\": false, \"reason\": \"<why>\"}}. Do NOT return pixel coordinates.",
        t
    );
    let (raw1, u1) = analyze_image_with_usage(&vision_llm, &prompt1, &stage1_b64)
        .await
        .map_err(|e| format!("Vision grounding error: {}", e))?;
    memory.log_token_usage(
        &vision_llm.provider,
        &vision_llm.model,
        "vision",
        u1.prompt_tokens,
        u1.output_tokens,
        u1.thoughts_tokens,
        0,
    );
    let box1 = parse_normalized_grounding(&raw1)?;

    let (s1_x1, s1_y1, s1_x2, s1_y2, s1_cx, s1_cy) =
        map_norm1000_to_rect(&box1, s1_off_x as i32, s1_off_y as i32, s1_w, s1_h);

    let mut final_coords = (
        mon_x + s1_x1,
        mon_y + s1_y1,
        mon_x + s1_x2,
        mon_y + s1_y2,
        mon_x + s1_cx,
        mon_y + s1_cy,
    );
    let mut final_label = box1.label.clone();
    let mut stage_note = if s1_w < orig_w || s1_h < orig_h {
        "window-scoped 1-stage"
    } else {
        "1-stage"
    };

    if orig_w > 1280 && orig_h > 400 {
        let box_w = (s1_x2 - s1_x1).max(0) as u32;
        let box_h = (s1_y2 - s1_y1).max(0) as u32;
        let crop_w = (box_w + 240).clamp(560, 960).min(orig_w);
        let crop_h = (box_h + 240).clamp(560, 960).min(orig_h);
        let max_cx = orig_w.saturating_sub(crop_w) as i32;
        let max_cy = orig_h.saturating_sub(crop_h) as i32;
        let crop_x = (s1_cx - (crop_w as i32 / 2)).clamp(0, max_cx) as u32;
        let crop_y = (s1_cy - (crop_h as i32 / 2)).clamp(0, max_cy) as u32;

        let cropped = image::imageops::crop_imm(&rgb, crop_x, crop_y, crop_w, crop_h).to_image();
        if let Ok(stage2_b64) = encode_rgb_jpeg_b64(&cropped, 0) {
            let prompt2 = format!(
                "This is a 1:1 zoomed region around your previous match. Precisely locate the exact clickable element: \"{}\". Return ONLY valid JSON in 0-1000 normalized coordinates of THIS cropped image: {{\"found\": true, \"box_2d\": [ymin, xmin, ymax, xmax], \"label\": \"<short label>\"}} or {{\"found\": false, \"reason\": \"<why>\"}}.",
                t
            );
            if let Ok((raw2, u2)) = analyze_image_with_usage(&vision_llm, &prompt2, &stage2_b64).await {
                memory.log_token_usage(
                    &vision_llm.provider,
                    &vision_llm.model,
                    "vision",
                    u2.prompt_tokens,
                    u2.output_tokens,
                    u2.thoughts_tokens,
                    0,
                );
                if let Ok(box2) = parse_normalized_grounding(&raw2) {
                    final_coords = map_norm1000_to_rect(
                        &box2,
                        mon_x + crop_x as i32,
                        mon_y + crop_y as i32,
                        crop_w,
                        crop_h,
                    );
                    if !box2.label.is_empty() {
                        final_label = box2.label;
                    }
                    stage_note = "2-stage 1:1 zoom";
                }
            }
        }
    }

    let (x1, y1, x2, y2, cx, cy) = final_coords;
    let norm = hands::px_rect_to_norm1000(
        x1,
        y1,
        (x2 - x1).max(8),
        (y2 - y1).max(8),
        (mon_x, mon_y, orig_w as i32, orig_h as i32),
    );
    Ok((cx, cy, norm, final_label, stage_note))
}

async fn locate_on_screen_async(
    llm_cfg: &LLMConfig,
    target: &str,
    window_title: Option<&str>,
    region: Option<&str>,
    privacy: &PrivacyConfig,
    memory: &MemoryStore,
) -> String {
    match locate_on_screen_rect_norm1000(llm_cfg, target, window_title, region, privacy, memory).await {
        Ok((cx, cy, [nx, ny, nw, nh], final_label, stage_note)) => {
            let (mx, my, mw, mh) = hands::primary_monitor_bounds();
            let x1 = mx + (nx * mw as f32 / 1000.0).round() as i32;
            let y1 = my + (ny * mh as f32 / 1000.0).round() as i32;
            let x2 = mx + ((nx + nw) * mw as f32 / 1000.0).round() as i32;
            let y2 = my + ((ny + nh) * mh as f32 / 1000.0).round() as i32;
            format!(
                "Located \"{}\" ({}) at center ({}, {}), box ({}, {})-({}, {}) [Screen size: {}x{}]. Call mouse_click(x={}, y={}) to click it.",
                final_label, stage_note, cx, cy, x1, y1, x2, y2, mw, mh, cx, cy
            )
        }
        Err(e) => format!("Error: {}", e),
    }
}
