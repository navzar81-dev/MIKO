mod config;
mod hands;
mod llm;
mod mcp;
mod memory;
mod skills;
mod tools;
mod voice;

use config::{data_dir, load_config, save_config, LLMConfig, McpServerConfig, MikoConfig};
use mcp::{McpManager, McpServerStatus};
use memory::{AuditEntry, MemoryStore, StoredFact, StoredMessage};
use serde::Serialize;
use serde_json::{json, Value};
use skills::{SkillInfo, SkillRegistry};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};
use tauri_plugin_updater::UpdaterExt;
use voice::{match_wake_phrase, normalize_phrase, VoiceEngine};

pub struct AppState {
    pub cfg: Mutex<MikoConfig>,
    pub memory: Arc<MemoryStore>,
    pub skills: Arc<Mutex<SkillRegistry>>,
    pub mcp: Arc<McpManager>,
    pub voice: Arc<VoiceEngine>,
    pub history: Mutex<Vec<(String, String)>>,
    pub conv_running: AtomicBool,
    pub abort_actions: Arc<AtomicBool>,
    pub perm_gate_lock: Arc<tokio::sync::Mutex<()>>,
    pub pending_perm: Arc<Mutex<Option<(u64, tokio::sync::oneshot::Sender<bool>)>>>,
    pub current_perm_payload: Arc<Mutex<Option<Value>>>,
    pub next_perm_id: AtomicU64,
    pub session: Arc<Mutex<tools::AppSessionContext>>,
}

#[derive(Serialize)]
struct StatusPayload {
    version: String,
    provider: String,
    model: String,
    skills_count: usize,
    voice_available: bool,
    wake_phrases: Vec<String>,
}

fn build_system_prompt(state: &AppState) -> String {
    let cfg = state.cfg.lock().unwrap().clone();
    let facts: Vec<String> = state
        .memory
        .list_facts()
        .into_iter()
        .take(20)
        .map(|f| format!("- {}", f.note))
        .collect();
    let (skills_count, catalog) = state
        .skills
        .lock()
        .map(|s| (s.skills.len(), s.catalog(80, &cfg.disabled_skills)))
        .unwrap_or((0, String::new()));

    let lang = if cfg.voice.language.is_empty() {
        "en-US".to_string()
    } else {
        cfg.voice.language.clone()
    };
    let lang_rule = if lang == "en-US" {
        "Always respond in clear English unless the user explicitly asks you to use another language.".to_string()
    } else {
        format!("Respond in {} by default, unless asked otherwise.", lang)
    };

    let (_fg_pid, fg_title) = hands::foreground_pid_and_title();
    let sess = state.session.lock().unwrap().clone();
    let mut ctx_lines = Vec::new();
    if !fg_title.is_empty() {
        ctx_lines.push(format!("- Current foreground window: {}", fg_title));
    }
    if !sess.last_app_title.is_empty() {
        ctx_lines.push(format!("- Last app/tab MIKO acted on: {}", sess.last_app_title));
    }
    if !sess.last_media_query.is_empty() {
        ctx_lines.push(format!(
            "- Last media played: \"{}\" on {}",
            sess.last_media_query,
            if sess.last_media_source.is_empty() { "youtube" } else { &sess.last_media_source }
        ));
    }
    let active_ctx = if ctx_lines.is_empty() {
        "- No active app session yet.".to_string()
    } else {
        ctx_lines.join("\n")
    };

    format!(
        "You are {}, a helpful, concise desktop AI assistant.\nWake phrases: {}.\n{}\nKeep replies crisp and practical. Avoid excessive emojis when speaking.\nUse `search_memory` to recall older conversations or `save_memory` for important facts.\n\n## Active Desktop Context\n{}\n\n## Desktop Action Priority (\"Hands\" — Continue Inside Open Apps First)\n- **Reuse Before Launching:** ALWAYS check `list_windows` / `list_browser_tabs` (or the Active Desktop Context above) before opening anything new. If the target app or tab is already open, focus it and continue inside it instead of spawning duplicates.\n- **Music & Media:** Use `play_music(query, source)` with `source=\"youtube_music\"` if the user mentions YouTube Music (or if YouTube Music is already open), `source=\"spotify\"` for Spotify, or `source=\"youtube\"` otherwise. `play_music` automatically reuses an open YouTube / YouTube Music tab or drives the open YouTube Music app in-place so two tracks never play at once. When asked to change/skip track: try `media_control(\"next\")`, OR call `play_music` to replace the current track in-place, OR `press_hotkey([\"shift\", \"n\"], window_title=\"YouTube\")` — NEVER open a second browser tab with another song playing.\n- **Word Continuation:** Use `word_write_draft` for Microsoft Word. If the user asks to add to, continue, or extend an already-open Word document, pass `append=true` so it writes at the end of the open document instead of creating a new window.\n- **In-App & Tab Control:** Use `focus_window`, `switch_browser_tab`, `navigate_browser_tab` (to reuse an open tab), `close_browser_tab`, `ui_inspect(window_title, query)` (pass a short `query` like `\"Play\"` or `\"Search\"` for Chromium/PWA/Electron apps), then `ui_click` / `type_text` / `press_hotkey`.\n- **Mouse/Keyboard Fallback:** Use `see_screen` (passing its screen size into `mouse_click`) and `mouse_scroll` when UIA cannot see custom elements.\n- **Safety:** Never auto-send emails/messages or delete files without explicit user confirmation.\n\n## Persistent Memory\n{}\n\n## Available Skills ({} indexed)\n{}\n\n## Language Rule\n{}\n",
        cfg.assistant_name,
        cfg.voice.wake_phrases.join(", "),
        lang_rule,
        active_ctx,
        facts.join("\n"),
        skills_count,
        catalog,
        lang_rule
    )
}

async fn request_user_permission(
    app: AppHandle,
    state: Arc<AppState>,
    tool_name: String,
    args: Value,
) -> bool {
    let _guard = state.perm_gate_lock.lock().await;
    let info = tools::describe_tool_action(&tool_name, &args);
    let req_id = state.next_perm_id.fetch_add(1, Ordering::SeqCst) + 1;
    let theme_mode = state.cfg.lock().unwrap().ui.theme_mode.clone();

    let payload = json!({
        "request_id": req_id,
        "tool_name": tool_name,
        "title": info.title,
        "risk": info.risk,
        "message": info.message,
        "details": info.details,
        "theme_mode": theme_mode
    });

    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    {
        *state.pending_perm.lock().unwrap() = Some((req_id, tx));
        *state.current_perm_payload.lock().unwrap() = Some(payload.clone());
    }

    if let Some(win) = app.get_webview_window("permission") {
        let _ = win.center();
        let _ = win.show();
        let _ = win.set_focus();
    }
    let _ = app.emit_to("permission", "permission-request", payload);

    match tokio::time::timeout(std::time::Duration::from_secs(90), rx).await {
        Ok(Ok(approved)) => approved,
        _ => {
            let mut pend = state.pending_perm.lock().unwrap();
            if pend.as_ref().map(|(id, _)| *id) == Some(req_id) {
                *pend = None;
            }
            *state.current_perm_payload.lock().unwrap() = None;
            if let Some(win) = app.get_webview_window("permission") {
                let _ = win.hide();
            }
            false
        }
    }
}

async fn process_prompt(app: AppHandle, state: Arc<AppState>, text: String, speak_reply: bool) {
    let clean = text.trim().to_string();
    if clean.is_empty() {
        return;
    }
    state.abort_actions.store(false, Ordering::SeqCst);
    let _ = app.emit("miko-event", json!({"event": "state", "data": {"state": "thinking"}}));
    state.memory.add_message("user", &clean);
    let history_snapshot = {
        let mut h = state.history.lock().unwrap();
        h.push(("user".to_string(), clean));
        if h.len() > 16 {
            let drain_len = h.len() - 16;
            h.drain(0..drain_len);
        }
        h.clone()
    };

    let (cfg_llm, cfg_voice, cfg_perms) = {
        let c = state.cfg.lock().unwrap();
        (c.llm.clone(), c.voice.clone(), c.permissions.clone())
    };
    let sys_prompt = build_system_prompt(&state);
    let mut schemas = tools::tool_schemas();
    schemas.extend(state.mcp.tool_schemas().await);

    let app_for_status = app.clone();
    let app_for_perm = app.clone();
    let state_for_perm = state.clone();
    let mem_clone = state.memory.clone();
    let skills_clone = state.skills.clone();
    let mcp_clone = state.mcp.clone();
    let abort_clone = state.abort_actions.clone();
    let session_clone = state.session.clone();
    let llm_for_tool = cfg_llm.clone();
    let perms_for_tool = cfg_perms.clone();

    let ask_cb: tools::PermissionAskFn = Arc::new(move |tool_name, tool_args| {
        let a = app_for_perm.clone();
        let st = state_for_perm.clone();
        Box::pin(async move { request_user_permission(a, st, tool_name, tool_args).await })
    });

    let exec_cb: llm::ToolExec<'_> = Box::new(move |name, args| {
        let m = mem_clone.clone();
        let s = skills_clone.clone();
        let mc = mcp_clone.clone();
        let ab = abort_clone.clone();
        let l = llm_for_tool.clone();
        let p = perms_for_tool.clone();
        let ask = ask_cb.clone();
        let sess = session_clone.clone();
        Box::pin(async move { tools::execute_tool(&name, args, l, p, m, s, mc, ab, Some(ask), Some(sess)).await })
    });

    let status_cb: llm::StatusCb<'_> = Box::new(move |kind, info| {
        let a = app_for_status.clone();
        Box::pin(async move {
            if kind == "tool_call" {
                let _ = a.emit("miko-event", json!({"event": "state", "data": {"state": "acting"}}));
            }
            let _ = a.emit("miko-event", json!({"event": kind, "data": info}));
        })
    });

    match llm::run_agent_turn(&cfg_llm, &sys_prompt, &history_snapshot, &schemas, exec_cb, status_cb).await {
        Ok(reply) => {
            state.memory.add_message("assistant", &reply);
            {
                let mut h = state.history.lock().unwrap();
                h.push(("assistant".to_string(), reply.clone()));
                if h.len() > 16 {
                    let drain_len = h.len() - 16;
                    h.drain(0..drain_len);
                }
            }
            let next_state = if speak_reply { "speaking" } else { "idle" };
            let _ = app.emit("miko-event", json!({"event": "state", "data": {"state": next_state}}));
            let _ = app.emit("miko-event", json!({"event": "reply", "data": {"text": reply}}));
            if speak_reply {
                let v = state.voice.clone();
                let vc = cfg_voice.clone();
                let r = reply.clone();
                let _ = tokio::task::spawn_blocking(move || v.speak_blocking(&r, &vc)).await;
            }
        }
        Err(err) => {
            let _ = app.emit("miko-event", json!({"event": "error", "data": {"message": err}}));
        }
    }
    let _ = app.emit("miko-event", json!({"event": "state", "data": {"state": "idle"}}));
}

#[tauri::command]
fn get_status(state: tauri::State<'_, Arc<AppState>>) -> StatusPayload {
    let cfg = state.cfg.lock().unwrap();
    let skills_count = state.skills.lock().map(|s| s.skills.len()).unwrap_or(0);
    StatusPayload {
        version: env!("CARGO_PKG_VERSION").to_string(),
        provider: cfg.llm.provider.clone(),
        model: cfg.llm.model.clone(),
        skills_count,
        voice_available: true,
        wake_phrases: cfg.voice.wake_phrases.clone(),
    }
}

#[tauri::command]
fn get_config(state: tauri::State<'_, Arc<AppState>>) -> MikoConfig {
    state.cfg.lock().unwrap().clone()
}

#[tauri::command]
fn update_config(app: AppHandle, state: tauri::State<'_, Arc<AppState>>, payload: MikoConfig) {
    let mut guard = state.cfg.lock().unwrap();
    if guard.voice.language != payload.voice.language {
        state.history.lock().unwrap().clear();
    }
    *guard = payload.clone();
    save_config(&payload);
    let _ = app.emit("miko-event", json!({"event": "config_updated", "data": payload}));
}

#[tauri::command]
fn send_prompt(app: AppHandle, state: tauri::State<'_, Arc<AppState>>, text: String, speak: bool) {
    let st = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        process_prompt(app, st, text, speak).await;
    });
}

#[tauri::command]
fn stop_speaking(state: tauri::State<'_, Arc<AppState>>) {
    state.abort_actions.store(true, Ordering::SeqCst);
    state.voice.stop_speaking();
}

#[tauri::command]
fn clear_history(state: tauri::State<'_, Arc<AppState>>) {
    state.history.lock().unwrap().clear();
    state.memory.clear_messages();
}

#[tauri::command]
fn get_history(state: tauri::State<'_, Arc<AppState>>, query: String) -> Vec<StoredMessage> {
    state.memory.list_messages(&query, 100)
}

#[tauri::command]
fn get_memory(state: tauri::State<'_, Arc<AppState>>) -> Vec<StoredFact> {
    state.memory.list_facts()
}

#[tauri::command]
fn add_memory(state: tauri::State<'_, Arc<AppState>>, note: String) -> i64 {
    state.memory.add_fact(&note)
}

#[tauri::command]
fn delete_memory(state: tauri::State<'_, Arc<AppState>>, id: i64) {
    state.memory.delete_fact(id);
}

#[tauri::command]
fn get_skills(state: tauri::State<'_, Arc<AppState>>) -> Vec<SkillInfo> {
    state
        .skills
        .lock()
        .map(|s| s.skills.values().cloned().collect())
        .unwrap_or_default()
}

fn bundled_skill_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        dirs.push(res.join("_up_").join("bundled_skills"));
        dirs.push(res.join("bundled_skills"));
    }
    dirs.push(PathBuf::from("bundled_skills"));
    dirs.push(PathBuf::from("..").join("bundled_skills"));
    dirs
}

#[tauri::command]
fn add_custom_skill(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    name: String,
    description: String,
    content: String,
) -> Result<String, String> {
    let slug = skills::save_custom_skill(&name, &description, &content)?;
    let dirs = bundled_skill_dirs(&app);
    if let Ok(mut guard) = state.skills.lock() {
        *guard = SkillRegistry::load(dirs);
    }
    Ok(slug)
}

#[tauri::command]
fn remove_custom_skill(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    name: String,
) -> Result<(), String> {
    let del_res = state
        .skills
        .lock()
        .map_err(|_| "Skill registry locked.".to_string())?
        .delete_registered_custom_skill(&name);
    del_res?;
    let dirs = bundled_skill_dirs(&app);
    if let Ok(mut guard) = state.skills.lock() {
        *guard = SkillRegistry::load(dirs);
    }
    Ok(())
}

#[tauri::command]
fn get_audit_log(state: tauri::State<'_, Arc<AppState>>, mode_filter: String) -> Vec<AuditEntry> {
    state.memory.list_audit(&mode_filter, 120)
}

#[tauri::command]
fn clear_audit_log(state: tauri::State<'_, Arc<AppState>>) {
    state.memory.clear_audit();
}

#[tauri::command]
async fn get_mcp_status(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<McpServerStatus>, ()> {
    Ok(state.mcp.get_statuses().await)
}

#[tauri::command]
async fn reload_mcp(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<McpServerStatus>, ()> {
    let servers = state.cfg.lock().unwrap().mcp_servers.clone();
    state.mcp.reload(&servers).await;
    Ok(state.mcp.get_statuses().await)
}

#[tauri::command]
async fn test_mcp_server(server: McpServerConfig) -> Value {
    match mcp::test_server_once(&server).await {
        Ok(tools) => json!({"ok": true, "tools": tools}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

#[tauri::command]
async fn import_mcp_json(
    state: tauri::State<'_, Arc<AppState>>,
    raw_json: Option<String>,
) -> Result<Value, String> {
    let imported = mcp::parse_mcp_config_json(raw_json)?;
    let count = imported.len();
    let servers = {
        let mut cfg = state.cfg.lock().unwrap();
        for srv in imported {
            if let Some(existing) = cfg.mcp_servers.iter_mut().find(|s| s.name == srv.name) {
                *existing = srv;
            } else {
                cfg.mcp_servers.push(srv);
            }
        }
        save_config(&cfg);
        cfg.mcp_servers.clone()
    };
    state.mcp.reload(&servers).await;
    Ok(json!({"ok": true, "count": count}))
}

#[tauri::command]
async fn test_connection(payload: LLMConfig) -> Value {
    let exec_cb: llm::ToolExec<'_> = Box::new(|_, _| Box::pin(async { String::new() }));
    let status_cb: llm::StatusCb<'_> = Box::new(|_, _| Box::pin(async {}));
    match llm::run_agent_turn(
        &payload,
        "Reply with only: Connected.",
        &[("user".to_string(), "ping".to_string())],
        &[],
        exec_cb,
        status_cb,
    )
    .await
    {
        Ok(r) => json!({"ok": true, "reply": r}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

#[tauri::command]
async fn detect_ollama() -> Value {
    if let Ok(r) = reqwest::Client::new()
        .get("http://localhost:11434/api/tags")
        .send()
        .await
    {
        if let Ok(val) = r.json::<Value>().await {
            let models: Vec<String> = val["models"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["name"].as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            return json!({"ok": true, "models": models});
        }
    }
    json!({"ok": false, "models": []})
}

#[tauri::command]
fn calibrate_mic(state: tauri::State<'_, Arc<AppState>>) -> Value {
    match state.voice.calibrate_mic() {
        Ok((dev, rms, thresh)) => {
            let mut cfg = state.cfg.lock().unwrap();
            cfg.voice.mic_energy_threshold = thresh;
            save_config(&cfg);
            json!({"ok": true, "device": dev, "ambient_rms": rms, "recommended_threshold": thresh})
        }
        Err(e) => json!({"ok": false, "error": e}),
    }
}

#[tauri::command]
fn test_voice(state: tauri::State<'_, Arc<AppState>>, tts_voice: Option<String>) {
    let v = state.voice.clone();
    let mut vc = state.cfg.lock().unwrap().voice.clone();
    if let Some(chosen) = tts_voice {
        if !chosen.trim().is_empty() {
            vc.tts_voice = chosen;
        }
    }
    vc.tts_enabled = true;
    std::thread::spawn(move || {
        v.speak_blocking("Hi! This is how I sound as MIKO.", &vc);
    });
}

#[tauri::command]
fn toggle_conversation(app: AppHandle, state: tauri::State<'_, Arc<AppState>>) {
    if state.voice.is_speaking.load(Ordering::SeqCst) {
        state.voice.stop_speaking();
        return;
    }
    if state.voice.in_conversation.load(Ordering::SeqCst) {
        state.voice.in_conversation.store(false, Ordering::SeqCst);
        let _ = app.emit("miko-event", json!({"event": "conversation_mode", "data": {"active": false}}));
        let _ = app.emit("miko-event", json!({"event": "state", "data": {"state": "idle"}}));
        return;
    }
    start_conv_task(app, state.inner().clone(), String::new());
}

fn start_conv_task(app: AppHandle, state: Arc<AppState>, initial_remainder: String) {
    if state.conv_running.swap(true, Ordering::SeqCst) {
        return;
    }
    state.voice.in_conversation.store(true, Ordering::SeqCst);
    let _ = app.emit("miko-event", json!({"event": "conversation_mode", "data": {"active": true}}));

    tauri::async_runtime::spawn(async move {
        if !initial_remainder.trim().is_empty() {
            let _ = app.emit("miko-event", json!({"event": "user_transcript", "data": {"text": initial_remainder}}));
            process_prompt(app.clone(), state.clone(), initial_remainder, true).await;
        }
        while state.voice.in_conversation.load(Ordering::SeqCst) {
            let _ = app.emit("miko-event", json!({"event": "state", "data": {"state": "listening"}}));
            let (thresh, lang, llm_cfg, voice_cfg) = {
                let c = state.cfg.lock().unwrap();
                (c.voice.mic_energy_threshold, c.voice.language.clone(), c.llm.clone(), c.voice.clone())
            };
            let v = state.voice.clone();
            let pcm = tokio::task::spawn_blocking(move || v.listen_utterance(8, thresh))
                .await
                .unwrap_or_default();
            if !state.voice.in_conversation.load(Ordering::SeqCst) {
                break;
            }
            let cmd = voice::transcribe_pcm_16k(&pcm, &lang, &llm_cfg).await;
            if cmd.is_empty() {
                continue;
            }
            let norm = normalize_phrase(&cmd);
            if ["stop listening", "go to sleep", "bye miko", "sleep miko"]
                .iter()
                .any(|sp| norm.contains(sp))
            {
                let _ = app.emit("miko-event", json!({"event": "user_transcript", "data": {"text": cmd}}));
                let _ = app.emit("miko-event", json!({"event": "state", "data": {"state": "speaking"}}));
                let _ = app.emit("miko-event", json!({"event": "reply", "data": {"text": "Okay, I'll be here if you need me."}}));
                let v2 = state.voice.clone();
                let _ = tokio::task::spawn_blocking(move || v2.speak_blocking("Okay, I'll be here if you need me.", &voice_cfg)).await;
                break;
            }
            let _ = app.emit("miko-event", json!({"event": "user_transcript", "data": {"text": cmd}}));
            process_prompt(app.clone(), state.clone(), cmd, true).await;
        }
        state.voice.in_conversation.store(false, Ordering::SeqCst);
        state.conv_running.store(false, Ordering::SeqCst);
        let _ = app.emit("miko-event", json!({"event": "conversation_mode", "data": {"active": false}}));
        let _ = app.emit("miko-event", json!({"event": "state", "data": {"state": "idle"}}));
    });
}

#[tauri::command]
fn set_expanded(app: AppHandle, expanded: bool) {
    if let Some(win) = app.get_webview_window("main") {
        let (w, h) = if expanded { (460.0, 398.0) } else { (124.0, 64.0) };
        if let (Ok(pos), Ok(size), Ok(sf)) = (win.outer_position(), win.outer_size(), win.scale_factor()) {
            let cur_w = size.width as f64 / sf;
            let cur_x = pos.x as f64 / sf;
            let cur_y = pos.y as f64 / sf;
            let new_x = (cur_x + cur_w / 2.0 - w / 2.0).max(0.0);
            let _ = win.set_size(LogicalSize::new(w, h));
            let _ = win.set_position(LogicalPosition::new(new_x, cur_y));
        } else {
            let _ = win.set_size(LogicalSize::new(w, h));
        }
    }
}

#[tauri::command]
fn snap_to_notch(app: AppHandle, state: tauri::State<'_, Arc<AppState>>) {
    let y_off = state.cfg.lock().unwrap().ui.notch_y_offset as f64;
    if let Some(win) = app.get_webview_window("main") {
        if let (Ok(Some(mon)), Ok(size), Ok(sf)) = (win.current_monitor(), win.outer_size(), win.scale_factor()) {
            let mon_w = mon.size().width as f64 / sf;
            let win_w = size.width as f64 / sf;
            let x = (mon_w - win_w) / 2.0;
            let _ = win.set_position(LogicalPosition::new(x, y_off));
        }
    }
}

#[tauri::command]
fn move_by(app: AppHandle, dx: f64, dy: f64) {
    if let Some(win) = app.get_webview_window("main") {
        if let (Ok(pos), Ok(sf)) = (win.outer_position(), win.scale_factor()) {
            let nx = pos.x as f64 / sf + dx;
            let ny = pos.y as f64 / sf + dy;
            let _ = win.set_position(LogicalPosition::new(nx, ny));
        }
    }
}

#[tauri::command]
fn open_dashboard(app: AppHandle) {
    if let Some(w) = app.get_webview_window("dashboard") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[tauri::command]
fn set_theme(app: AppHandle, mode: String) {
    let _ = app.emit("miko-event", json!({"event": "theme_changed", "data": mode}));
}

#[tauri::command]
fn get_pending_permission(state: tauri::State<'_, Arc<AppState>>) -> Option<Value> {
    state.current_perm_payload.lock().unwrap().clone()
}

#[tauri::command]
fn respond_permission(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    request_id: u64,
    approved: bool,
) {
    if let Some(win) = app.get_webview_window("permission") {
        let _ = win.hide();
    }
    *state.current_perm_payload.lock().unwrap() = None;
    let taken = {
        let mut pend = state.pending_perm.lock().unwrap();
        if pend.as_ref().map(|(id, _)| *id) == Some(request_id) {
            pend.take().map(|(_, tx)| tx)
        } else {
            None
        }
    };
    if let Some(tx) = taken {
        let _ = tx.send(approved);
    }
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[derive(Serialize, Clone)]
struct UpdateCheckResult {
    available: bool,
    current_version: String,
    version: Option<String>,
    notes: Option<String>,
}

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<UpdateCheckResult, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let updater = app.updater().map_err(|e| format!("Updater init error: {e}"))?;
    match updater.check().await {
        Ok(Some(update)) => {
            let info = UpdateCheckResult {
                available: true,
                current_version,
                version: Some(update.version.clone()),
                notes: update.body.clone(),
            };
            let _ = app.emit(
                "miko-event",
                json!({
                    "event": "update_available",
                    "data": {
                        "version": info.version,
                        "notes": info.notes,
                        "current_version": info.current_version
                    }
                }),
            );
            Ok(info)
        }
        Ok(None) => Ok(UpdateCheckResult {
            available: false,
            current_version,
            version: None,
            notes: None,
        }),
        Err(e) => Err(format!("Update check failed: {e}")),
    }
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| format!("Updater init error: {e}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?
    else {
        return Err("No update available".to_string());
    };
    let _ = app.emit(
        "miko-event",
        json!({"event": "update_downloading", "data": {"version": update.version}}),
    );
    update
        .download_and_install(|_chunk, _total| {}, || {})
        .await
        .map_err(|e| format!("Update install failed: {e}"))?;
    #[allow(unreachable_code)]
    {
        app.restart();
        Ok(())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cfg = load_config();
    let db_path = data_dir().join("miko_memory.db");
    let memory = Arc::new(MemoryStore::open(db_path).expect("Failed to open SQLite DB"));
    let recent = memory.get_recent(16);

    let bundled = PathBuf::from("bundled_skills");
    let skills = Arc::new(Mutex::new(SkillRegistry::load(vec![bundled])));
    let mcp = Arc::new(McpManager::new());
    let voice = Arc::new(VoiceEngine::new());
    let initial_mcp_servers = cfg.mcp_servers.clone();

    let state = Arc::new(AppState {
        cfg: Mutex::new(cfg),
        memory,
        skills,
        mcp: mcp.clone(),
        voice,
        history: Mutex::new(recent),
        conv_running: AtomicBool::new(false),
        abort_actions: Arc::new(AtomicBool::new(false)),
        perm_gate_lock: Arc::new(tokio::sync::Mutex::new(())),
        pending_perm: Arc::new(Mutex::new(None)),
        current_perm_payload: Arc::new(Mutex::new(None)),
        next_perm_id: AtomicU64::new(0),
        session: Arc::new(Mutex::new(tools::AppSessionContext::default())),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state.clone())
        .on_window_event(|window, event| {
            if window.label() == "dashboard" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let _ = window.hide();
                    api.prevent_close();
                }
            } else if window.label() == "permission" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let _ = window.hide();
                    api.prevent_close();
                    let st = window.state::<Arc<AppState>>();
                    *st.current_perm_payload.lock().unwrap() = None;
                    let taken = st.pending_perm.lock().unwrap().take();
                    if let Some((_, tx)) = taken {
                        let _ = tx.send(false);
                    }
                }
            }
        })
        .setup(move |app| {
            // Reload skills including packaged Tauri resource_dir paths
            let dirs = bundled_skill_dirs(app.handle());
            if let Ok(mut guard) = state.skills.lock() {
                *guard = SkillRegistry::load(dirs);
            }

            // Position main pill below notch
            if let Some(win) = app.get_webview_window("main") {
                let y_off = state.cfg.lock().unwrap().ui.notch_y_offset as f64;
                if let Ok(Some(mon)) = win.current_monitor() {
                    let sf = win.scale_factor().unwrap_or(1.0);
                    let mon_w = mon.size().width as f64 / sf;
                    let _ = win.set_position(LogicalPosition::new((mon_w - 124.0) / 2.0, y_off));
                }
            }

            // Global Ctrl+Space toggle
            let shortcut = Shortcut::new(Some(Modifiers::CONTROL), Code::Space);
            let handle = app.handle().clone();
            let _ = app.global_shortcut().on_shortcut(shortcut, move |_app, _sc, _ev| {
                let _ = handle.emit("miko-event", json!({"event": "toggle_hotkey", "data": {}}));
            });

            // Connect enabled MCP servers in background
            let mcp_boot = mcp.clone();
            tauri::async_runtime::spawn(async move {
                mcp_boot.reload(&initial_mcp_servers).await;
            });

            // Background wake-word loop
            let app_wake = app.handle().clone();
            let st_wake = state.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let (wake_on, in_conv, speaking, thresh, wake_phrases, llm_cfg) = {
                        let c = st_wake.cfg.lock().unwrap();
                        (
                            c.voice.wake_enabled,
                            st_wake.voice.in_conversation.load(Ordering::SeqCst),
                            st_wake.voice.is_speaking.load(Ordering::SeqCst),
                            c.voice.mic_energy_threshold,
                            c.voice.wake_phrases.clone(),
                            c.llm.clone(),
                        )
                    };
                    if !wake_on || in_conv || speaking {
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                        continue;
                    }
                    let v = st_wake.voice.clone();
                    let pcm = tokio::task::spawn_blocking(move || v.listen_utterance(10, thresh))
                        .await
                        .unwrap_or_default();
                    if pcm.is_empty() {
                        continue;
                    }
                    let txt = voice::transcribe_pcm_16k(&pcm, "en-US", &llm_cfg).await;
                    if !txt.is_empty() {
                        let (matched, rem) = match_wake_phrase(&txt, &wake_phrases);
                        if matched {
                            let _ = app_wake.emit("miko-event", json!({"event": "wake", "data": {"remainder": rem}}));
                            start_conv_task(app_wake.clone(), st_wake.clone(), rem);
                        }
                    }
                }
            });

            // Background signed update check 5s after startup
            let app_upd = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                if let Ok(updater) = app_upd.updater() {
                    if let Ok(Some(update)) = updater.check().await {
                        let _ = app_upd.emit(
                            "miko-event",
                            json!({
                                "event": "update_available",
                                "data": {
                                    "version": update.version,
                                    "notes": update.body,
                                    "current_version": env!("CARGO_PKG_VERSION")
                                }
                            }),
                        );
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_app_version,
            check_for_update,
            install_update,
            get_config,
            update_config,
            send_prompt,
            stop_speaking,
            clear_history,
            get_history,
            get_memory,
            add_memory,
            delete_memory,
            get_skills,
            add_custom_skill,
            remove_custom_skill,
            get_audit_log,
            clear_audit_log,
            get_mcp_status,
            reload_mcp,
            test_mcp_server,
            import_mcp_json,
            test_connection,
            detect_ollama,
            calibrate_mic,
            test_voice,
            toggle_conversation,
            set_expanded,
            snap_to_notch,
            move_by,
            open_dashboard,
            get_pending_permission,
            respond_permission,
            set_theme,
            quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wake_matching() {
        let phrases = vec!["hey miko".to_string(), "miko wake up".to_string()];
        assert!(match_wake_phrase("Hey Miko", &phrases).0);
        assert!(match_wake_phrase("Hi Miko", &phrases).0);
        assert!(match_wake_phrase("High Miko", &phrases).0);
        assert!(match_wake_phrase("himiko", &phrases).0);
        assert!(match_wake_phrase("हिमिको", &phrases).0);
        assert!(!match_wake_phrase("random noise", &phrases).0);
    }

    #[test]
    fn test_clean_speech() {
        assert_eq!(voice::clean_text_for_speech("Hi 😊 **MIKO**!"), "Hi MIKO!");
    }

    #[test]
    fn test_permissions_and_paths() {
        let mut p = config::PermissionsConfig::default();
        assert_eq!(tools::resolve_policy("read_file", &p), "allow");
        assert_eq!(tools::resolve_policy("run_powershell", &p), "ask");
        assert_eq!(tools::resolve_policy("write_file", &p), "ask");
        assert_eq!(tools::resolve_policy("mcp_github_create_issue", &p), "ask");
        p.approval_mode = "ask_always".to_string();
        assert_eq!(tools::resolve_policy("read_file", &p), "ask");
        p.approval_mode = "block_all".to_string();
        assert_eq!(tools::resolve_policy("read_file", &p), "block");
        p.allowed_paths = vec![r"C:\Projects".to_string()];
        assert!(tools::is_path_allowed(r"C:\Projects\app\main.rs", &p.allowed_paths));
        assert!(tools::is_path_allowed("C:/Projects/sub/file.txt", &p.allowed_paths));
        assert!(!tools::is_path_allowed(r"C:\Projects\..\Windows\win.ini", &p.allowed_paths));
        assert!(!tools::is_path_allowed(r"C:\Projects-Private\secret.txt", &p.allowed_paths));
        assert!(!tools::is_path_allowed(r"C:\Windows\System32", &p.allowed_paths));
        assert!(!tools::is_path_allowed("", &p.allowed_paths));
    }

    #[test]
    fn test_escape_ssml() {
        assert_eq!(
            voice::escape_ssml("R&D <test> & 1 > 0"),
            "R&amp;D &lt;test&gt; &amp; 1 &gt; 0"
        );
    }

    #[test]
    fn test_delete_custom_skill_in() {
        let root = std::env::temp_dir().join(format!("miko_skill_test_{}", std::process::id()));
        let base = root.join("custom_skills");
        let valid_skill = base.join("demo-skill");
        let sibling = root.join("config.json");
        std::fs::create_dir_all(&valid_skill).unwrap();
        std::fs::write(valid_skill.join("SKILL.md"), "# Demo").unwrap();
        std::fs::write(&sibling, "{}").unwrap();

        assert!(skills::delete_custom_skill_in(&base, "").is_err());
        assert!(skills::delete_custom_skill_in(&base, "..").is_err());
        assert!(skills::delete_custom_skill_in(&base, "../other").is_err());
        assert!(skills::delete_custom_skill_in(&base, r"a\b").is_err());
        assert!(sibling.exists());

        skills::delete_custom_skill_in(&base, "demo-skill").unwrap();
        assert!(!valid_skill.exists());
        assert!(sibling.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_legacy_config_with_voice_barge_in() {
        let raw = r#"{"assistant_name":"MIKO","voice":{"voice_barge_in":true,"mic_energy_threshold":150}}"#;
        let parsed: MikoConfig = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.assistant_name, "MIKO");
        assert_eq!(parsed.voice.mic_energy_threshold, 150);
    }

    #[test]
    fn test_mcp_config_import() {
        let raw = r#"{"mcpServers":{"github":{"command":"npx","args":["-y","@modelcontextprotocol/server-github"],"env":{"GITHUB_TOKEN":"x"}}}}"#;
        let parsed = mcp::parse_mcp_config_json(Some(raw.to_string())).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "github");
        assert_eq!(parsed[0].transport, "stdio");
    }

    #[test]
    fn test_hands_normalize_coords() {
        let (nx, ny) = hands::normalize_coords(960, 540, 1920, 1080);
        assert!((nx - 32785).abs() <= 25);
        assert!((ny - 32798).abs() <= 35);
        assert_eq!(hands::normalize_coords(-50, -10, 1920, 1080), (0, 0));
        assert_eq!(hands::normalize_coords(5000, 3000, 1920, 1080), (65535, 65535));
    }

    #[test]
    fn test_hands_parse_vk() {
        assert_eq!(hands::parse_vk("ctrl"), Some(0x11));
        assert_eq!(hands::parse_vk("alt"), Some(0x12));
        assert_eq!(hands::parse_vk("enter"), Some(0x0D));
        assert_eq!(hands::parse_vk("s"), Some(0x53));
        assert_eq!(hands::parse_vk("f5"), Some(0x74));
        assert_eq!(hands::parse_vk("nonexistent_key"), None);
    }

    #[test]
    fn test_hands_default_policies() {
        let mut p = config::PermissionsConfig::default();
        assert_eq!(tools::resolve_policy("media_control", &p), "allow");
        assert_eq!(tools::resolve_policy("list_browser_tabs", &p), "allow");
        assert_eq!(tools::resolve_policy("mouse_click", &p), "ask");
        assert_eq!(tools::resolve_policy("word_write_draft", &p), "ask");
        p.tool_policies.insert("mouse_click".to_string(), "block".to_string());
        assert_eq!(tools::resolve_policy("mouse_click", &p), "block");
    }

    #[test]
    fn test_extract_youtube_video_id() {
        let sample = r#"{"videoRenderer":{"videoId":"jfKfPfyJRdk","title":"lofi"}}"#;
        assert_eq!(
            hands::extract_youtube_video_id(sample),
            Some("jfKfPfyJRdk".to_string())
        );
        assert_eq!(hands::extract_youtube_video_id("{\"videoId\":\"short\"}"), None);
        assert_eq!(hands::extract_youtube_video_id("<html>no id</html>"), None);
    }

    #[test]
    fn test_autonomous_and_ask_policies() {
        let mut p = config::PermissionsConfig::default();
        assert_eq!(tools::resolve_policy("play_music", &p), "allow");
        assert_eq!(tools::resolve_policy("mouse_click", &p), "ask");

        p.tool_policies.insert("mouse_click".to_string(), "allow".to_string());
        assert_eq!(tools::resolve_policy("mouse_click", &p), "allow");

        p.approval_mode = "autonomous".to_string();
        assert_eq!(tools::resolve_policy("play_music", &p), "allow");
        assert_eq!(tools::resolve_policy("run_powershell", &p), "allow");
        // Explicit "block" stays blocked even in autonomous mode
        p.tool_policies.insert("run_powershell".to_string(), "block".to_string());
        assert_eq!(tools::resolve_policy("run_powershell", &p), "block");
    }

    #[test]
    fn test_describe_tool_action() {
        let wf = tools::describe_tool_action("write_file", &json!({"path": "C:\\test.txt", "content": "hello"}));
        assert_eq!(wf.risk, "critical");
        assert_eq!(wf.title, "Save or Overwrite a File");

        let ps = tools::describe_tool_action("run_powershell", &json!({"command": "Get-Date"}));
        assert_eq!(ps.risk, "critical");
        assert_eq!(ps.title, "Run a System Command");

        let rf = tools::describe_tool_action("read_file", &json!({"path": "C:\\readme.txt"}));
        assert_eq!(rf.risk, "safe");
        assert_eq!(rf.title, "Read a File");

        let uc = tools::describe_tool_action("ui_click", &json!({"control_name": "Play", "window_title": "YouTube Music"}));
        assert_eq!(uc.risk, "moderate");
        assert_eq!(uc.title, "Click a Button in an App");

        let nav = tools::describe_tool_action("navigate_browser_tab", &json!({"title_contains": "YouTube", "url": "https://youtube.com"}));
        assert_eq!(nav.risk, "moderate");
        assert_eq!(nav.title, "Open Link in Existing Tab");

        let cls = tools::describe_tool_action("close_browser_tab", &json!({"title_contains": "YouTube"}));
        assert_eq!(cls.risk, "moderate");
        assert_eq!(cls.title, "Close a Browser Tab");

        let p = config::PermissionsConfig::default();
        assert_eq!(tools::resolve_policy("navigate_browser_tab", &p), "allow");
        assert_eq!(tools::resolve_policy("close_browser_tab", &p), "ask");
    }
}
