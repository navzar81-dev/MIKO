use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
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
            model: "gemini-2.5-flash".to_string(),
            api_key: std::env::var("GEMINI_API_KEY").unwrap_or_default(),
            base_url: String::new(),
            temperature: 0.4,
            max_tool_steps: 8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {
    pub wake_enabled: bool,
    pub wake_phrases: Vec<String>,
    pub tts_enabled: bool,
    pub tts_voice: String,
    pub language: String,
    pub mic_energy_threshold: i32,
    pub voice_barge_in: bool,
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
            language: "en-US".to_string(),
            mic_energy_threshold: 120,
            voice_barge_in: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UIConfig {
    pub notch_y_offset: i32,
    pub theme_mode: String,
}

impl Default for UIConfig {
    fn default() -> Self {
        Self {
            notch_y_offset: 6,
            theme_mode: "dark".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MikoConfig {
    pub assistant_name: String,
    pub setup_completed: bool,
    pub llm: LLMConfig,
    pub voice: VoiceConfig,
    pub ui: UIConfig,
}

impl Default for MikoConfig {
    fn default() -> Self {
        Self {
            assistant_name: "MIKO".to_string(),
            setup_completed: false,
            llm: LLMConfig::default(),
            voice: VoiceConfig::default(),
            ui: UIConfig::default(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    let dir = PathBuf::from(home).join(".miko-rust");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_config() -> MikoConfig {
    let path = data_dir().join("config.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<MikoConfig>(&raw) {
            return cfg;
        }
    }
    let cfg = MikoConfig::default();
    save_config(&cfg);
    cfg
}

pub fn save_config(cfg: &MikoConfig) {
    let path = data_dir().join("config.json");
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}
