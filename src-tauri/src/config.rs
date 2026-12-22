use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LLMConfig {
    pub provider: String,
    pub model: String,
    pub api_key: String,
    pub base_url: String,
    pub temperature: f32,
    pub max_tool_steps: usize,
}

impl Default for LLMConfig {
    fn default() -> Self {
        Self {
            provider: "gemini".to_string(),
            model: "gemini-3.5-flash-lite".to_string(),
            api_key: std::env::var("GEMINI_API_KEY").unwrap_or_default(),
            base_url: String::new(),
            temperature: 0.4,
            max_tool_steps: 12,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    pub wake_enabled: bool,
    pub wake_phrases: Vec<String>,
    pub tts_enabled: bool,
    pub tts_voice: String,
    pub tts_rate: i32,
    pub tts_pitch: i32,
    pub language: String,
    pub mic_energy_threshold: i32,
    pub voice_barge_in: bool,
    pub wake_engine: String,          // "hybrid" | "local" | "cloud"
    pub local_vad_enabled: bool,      // Silero VAD ONNX gating
    pub local_wake_model: String,     // "enrolled_miko" | "hey_jarvis" | "hey_mycroft" | "alexa" | "hey_rhasspy"
    pub local_wake_sensitivity: f32,  // 0.25..=0.90
    pub voice_mode: String,           // "standard" | "gemini_live"
    pub gemini_live_model: String,    // e.g. "gemini-3.1-flash-live-preview"
    pub gemini_live_voice: String,    // "Aoede" | "Kore" | "Puck" | "Charon" | "Fenrir" | "Leda" | "Orus" | "Zephyr"
    pub gemini_live_api_key: String,  // optional override; falls back to llm.api_key when provider == gemini
    pub gemini_live_echo_guard: bool, // true = laptop speakers echo guard, false = headphones full-duplex
    pub live_vision_enabled: bool,    // change-gated ~1 FPS screen frames during Gemini Live
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            wake_enabled: true,
            wake_phrases: vec![
                "hey miko".to_string(),
                "miko wake up".to_string(),
                "wake up buddy".to_string(),
            ],
            tts_enabled: true,
            tts_voice: "en-US-JennyNeural".to_string(),
            tts_rate: 8,
            tts_pitch: 4,
            language: "en-US".to_string(),
            mic_energy_threshold: 120,
            voice_barge_in: true,
            wake_engine: "hybrid".to_string(),
            local_vad_enabled: true,
            local_wake_model: "enrolled_miko".to_string(),
            local_wake_sensitivity: 0.55,
            voice_mode: "standard".to_string(),
            gemini_live_model: "gemini-3.1-flash-live-preview".to_string(),
            gemini_live_voice: "Aoede".to_string(),
            gemini_live_api_key: String::new(),
            gemini_live_echo_guard: true,
            live_vision_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UIConfig {
    pub notch_y_offset: i32,
    pub theme_mode: String,
    pub pill_theme: String,
    pub drawer_width: u32,
    pub drawer_height: u32,
    pub auto_open_workspace: bool,
    pub hud_x: Option<f64>,
    pub hud_y: Option<f64>,
}

impl Default for UIConfig {
    fn default() -> Self {
        Self {
            notch_y_offset: 6,
            theme_mode: "dark".to_string(),
            pill_theme: "obsidian".to_string(),
            drawer_width: 460,
            drawer_height: 398,
            auto_open_workspace: true,
            hud_x: None,
            hud_y: None,
        }
    }
}

pub fn clamp_drawer_size(w: f64, h: f64) -> (f64, f64) {
    (w.clamp(360.0, 920.0), h.clamp(300.0, 820.0))
}

pub fn compute_hud_position(
    saved: Option<(f64, f64)>,
    mon_x: f64,
    mon_y: f64,
    mon_w: f64,
    mon_h: f64,
    hud_w: f64,
    hud_h: f64,
) -> (f64, f64) {
    let m = 8.0;
    let max_x = (mon_x + mon_w - hud_w - m).max(mon_x + m);
    let max_y = (mon_y + mon_h - hud_h - m).max(mon_y + m);
    if let Some((sx, sy)) = saved {
        (sx.clamp(mon_x + m, max_x), sy.clamp(mon_y + m, max_y))
    } else {
        let x = (mon_x + (mon_w - hud_w) / 2.0).clamp(mon_x + m, max_x);
        let y = (mon_y + mon_h - hud_h - 62.0).clamp(mon_y + m, max_y);
        (x, y)
    }
}

pub fn default_tool_policies() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for t in [
        "read_file",
        "list_dir",
        "get_system_info",
        "search_web",
        "fetch_webpage",
        "clipboard_read",
        "clipboard_write",
        "load_skill",
        "search_skills",
        "save_memory",
        "search_memory",
        "see_screen",
        "play_music",
        "media_control",
        "list_windows",
        "focus_window",
        "wait_ms",
        "list_browser_tabs",
        "switch_browser_tab",
        "navigate_browser_tab",
        "ui_inspect",
        "find_text_on_screen",
        "locate_on_screen",
        "list_schedules",
        "list_displays",
        "wait_for_ui",
        "draw_on_screen",
        "track_faces_on_screen",
        "clear_screen_overlay",
        "publish_to_canvas",
        "publish_html_preview",
        "create_visual_preview",
        "update_task_list",
        "browser_open",
        "browser_task",
        "browser_scroll",
        "browser_navigate",
        "browser_show",
        "browser_hide",
        "browser_close",
        "browser_extract",
        "browser_inspect",
        "browser_wait",
        "browser_new_tab",
        "browser_list_tabs",
        "browser_switch_tab",
        "browser_close_tab",
    ] {
        m.insert(t.to_string(), "allow".to_string());
    }
    for t in [
        "run_powershell",
        "write_file",
        "open_app_or_url",
        "close_browser_tab",
        "ui_click",
        "click_text",
        "mouse_click",
        "mouse_drag",
        "mouse_scroll",
        "manage_window",
        "type_text",
        "type_into_field",
        "press_hotkey",
        "word_write_draft",
        "browser_click",
        "browser_type",
        "create_schedule",
        "delete_schedule",
    ] {
        m.insert(t.to_string(), "ask".to_string());
    }
    m
}

pub fn normalize_execution_mode(s: &str) -> &'static str {
    match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "background" | "bg" => "background",
        "dry_run" | "dryrun" | "preview" => "dry_run",
        "guide" | "explain" => "guide",
        _ => "drive",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionsConfig {
    pub approval_mode: String, // "smart" | "ask_always" | "autonomous" | "block_all"
    pub execution_mode: String, // "drive" | "background" | "dry_run" | "guide"
    pub tool_policies: BTreeMap<String, String>, // "allow" | "ask" | "block"
    pub allowed_paths: Vec<String>,
}

impl Default for PermissionsConfig {
    fn default() -> Self {
        Self {
            approval_mode: "smart".to_string(),
            execution_mode: "drive".to_string(),
            tool_policies: default_tool_policies(),
            allowed_paths: vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyConfig {
    pub mask_passwords: bool,
    pub private_mode: bool,
    pub private_app: String,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            mask_passwords: true,
            private_mode: false,
            private_app: String::new(),
        }
    }
}

pub fn sanitize_app_notes(raw: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for (app, lines) in raw {
        if out.len() >= 10 {
            break;
        }
        let app_clean: String = app.trim().chars().take(120).collect();
        if app_clean.is_empty() {
            continue;
        }
        let mut clean_lines = Vec::new();
        for l in lines {
            if clean_lines.len() >= 5 {
                break;
            }
            let lc: String = l.trim().chars().take(200).collect();
            if !lc.is_empty() && !clean_lines.iter().any(|x: &String| x.eq_ignore_ascii_case(&lc)) {
                clean_lines.push(lc);
            }
        }
        if !clean_lines.is_empty() {
            out.insert(app_clean, clean_lines);
        }
    }
    out
}

pub fn matching_app_notes(
    notes: &BTreeMap<String, Vec<String>>,
    window_title: &str,
) -> Vec<(String, Vec<String>)> {
    let title_low = window_title.trim().to_ascii_lowercase();
    if title_low.is_empty() || notes.is_empty() {
        return Vec::new();
    }
    let mut matched = Vec::new();
    for (app, lines) in notes {
        let key_low = app.trim().to_ascii_lowercase();
        if key_low.is_empty() || lines.is_empty() {
            continue;
        }
        if title_low.contains(&key_low) || key_low.contains(&title_low) {
            matched.push((app.clone(), lines.clone()));
        }
    }
    matched
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct McpOAuthState {
    /// Stored DPAPI-encrypted (`dpapi:<base64>`) on Windows; never written as plaintext.
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
    pub client_id: String,
    pub client_secret: String,
    pub token_endpoint: String,
    pub scopes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct McpServerConfig {
    pub name: String,
    pub transport: String, // "stdio" | "http"
    pub command: String,
    pub args: Vec<String>,
    pub url: String,
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    pub enabled: bool,
    pub disabled_tools: Vec<String>,
    #[serde(default)]
    pub oauth: Option<McpOAuthState>,
}

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            transport: "stdio".to_string(),
            command: String::new(),
            args: vec![],
            url: String::new(),
            env: BTreeMap::new(),
            headers: BTreeMap::new(),
            enabled: true,
            disabled_tools: vec![],
            oauth: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardrailsConfig {
    pub profile: String, // "strict" | "balanced" | "minimal"
    pub custom_rules: Vec<String>,
    pub redact_secrets: bool,
    pub block_prompt_injection: bool,
    pub truth_check_tools: bool,
}

impl Default for GuardrailsConfig {
    fn default() -> Self {
        Self {
            profile: "balanced".to_string(),
            custom_rules: vec![],
            redact_secrets: true,
            block_prompt_injection: true,
            truth_check_tools: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchConfig {
    pub provider: String, // "auto" | "tavily" | "brave" | "serper"
    pub api_key: String,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            provider: "auto".to_string(),
            api_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LearningConfig {
    pub enabled: bool,
    pub auto_activate: bool,
    pub max_lessons_in_prompt: usize,
}

impl Default for LearningConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_activate: true,
            max_lessons_in_prompt: 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MikoConfig {
    pub assistant_name: String,
    pub setup_completed: bool,
    pub llm: LLMConfig,
    pub voice: VoiceConfig,
    pub ui: UIConfig,
    pub permissions: PermissionsConfig,
    pub mcp_servers: Vec<McpServerConfig>,
    pub disabled_skills: Vec<String>,
    pub guardrails: GuardrailsConfig,
    pub learning: LearningConfig,
    pub search: SearchConfig,
    pub privacy: PrivacyConfig,
    pub app_notes: BTreeMap<String, Vec<String>>,
}

impl Default for MikoConfig {
    fn default() -> Self {
        Self {
            assistant_name: "MIKO".to_string(),
            setup_completed: false,
            llm: LLMConfig::default(),
            voice: VoiceConfig::default(),
            ui: UIConfig::default(),
            permissions: PermissionsConfig::default(),
            mcp_servers: vec![],
            disabled_skills: vec![],
            guardrails: GuardrailsConfig::default(),
            learning: LearningConfig::default(),
            search: SearchConfig::default(),
            privacy: PrivacyConfig::default(),
            app_notes: BTreeMap::new(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    let dir = PathBuf::from(home).join(".miko-rust");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn custom_skills_dir() -> PathBuf {
    let dir = data_dir().join("custom_skills");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn models_dir() -> PathBuf {
    let dir = data_dir().join("models");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_config() -> MikoConfig {
    let path = data_dir().join("config.json");
    if !path.exists() {
        let cfg = MikoConfig::default();
        save_config(&cfg);
        return cfg;
    }
    let Ok(raw) = fs::read_to_string(&path) else {
        // Transient read failure (e.g. file lock): return defaults without overwriting on disk.
        return MikoConfig::default();
    };
    if let Ok(mut cfg) = serde_json::from_str::<MikoConfig>(&raw) {
        // Merge any newly added default tool policies on app update
        for (k, v) in default_tool_policies() {
            cfg.permissions.tool_policies.entry(k).or_insert(v);
        }
        return cfg;
    }
    let bak = data_dir().join("config.json.bak");
    let _ = fs::copy(&path, &bak);
    let cfg = MikoConfig::default();
    save_config(&cfg);
    cfg
}

static CONFIG_SAVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn save_config(cfg: &MikoConfig) {
    let _guard = CONFIG_SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = data_dir();
    let path = dir.join("config.json");
    let tmp = dir.join("config.json.tmp");
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}
