use crate::config::models_dir;
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const SILERO_URL_PRIMARY: &str =
    "https://raw.githubusercontent.com/snakers4/silero-vad/master/src/silero_vad/data/silero_vad.onnx";
const SILERO_URL_FALLBACK: &str =
    "https://github.com/dscripka/openWakeWord/releases/download/v0.5.1/silero_vad.onnx";
const MELSPEC_URL: &str =
    "https://github.com/dscripka/openWakeWord/releases/download/v0.5.1/melspectrogram.onnx";
const EMBED_URL: &str =
    "https://github.com/dscripka/openWakeWord/releases/download/v0.5.1/embedding_model.onnx";

#[derive(Debug, Clone, Serialize)]
pub struct LocalVoiceStatus {
    pub ort_available: bool,
    pub ort_path: String,
    pub silero_vad_ready: bool,
    pub oww_backbone_ready: bool,
    pub installed_wake_models: Vec<String>,
    pub enrolled_samples: usize,
    pub models_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WakeTemplate {
    pub label: String,
    /// 16 frames of 96-dim L2-normalized embeddings (16 * 96 = 1536 floats).
    pub frames: Vec<Vec<f32>>,
}

static ORT_ENV: OnceLock<Result<Environment, String>> = OnceLock::new();

pub fn wake_models_dir() -> PathBuf {
    let dir = models_dir().join("wake");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn templates_path() -> PathBuf {
    models_dir().join("wake_templates.json")
}

pub fn ort_dll_path() -> Option<PathBuf> {
    let mut candidates = vec![
        models_dir().join("onnxruntime.dll"),
        PathBuf::from(r"C:\Windows\System32\onnxruntime.dll"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("onnxruntime.dll"));
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

pub fn ensure_ort_env() -> Result<&'static Environment, String> {
    let res = ORT_ENV.get_or_init(|| {
        let Some(dll) = ort_dll_path() else {
            return Err(
                "ONNX Runtime DLL not found (expected C:\\Windows\\System32\\onnxruntime.dll or %USERPROFILE%\\.miko-rust\\models\\onnxruntime.dll)."
                    .to_string(),
            );
        };
        let builder = ort::init_from(&dll).map_err(|e| format!("ORT init_from failed: {}", e))?;
        builder
            .with_name("miko-local-voice")
            .build()
            .map_err(|e| format!("ORT Environment::build failed: {}", e))
    });
    match res {
        Ok(env) => Ok(env),
        Err(e) => Err(e.clone()),
    }
}

pub fn preset_wake_filename(preset: &str) -> Option<&'static str> {
    match preset.trim().to_ascii_lowercase().as_str() {
        "hey_jarvis" | "hey_jarvis_v0.1" => Some("hey_jarvis_v0.1.onnx"),
        "hey_mycroft" | "hey_mycroft_v0.1" => Some("hey_mycroft_v0.1.onnx"),
        "alexa" | "alexa_v0.1" => Some("alexa_v0.1.onnx"),
        "hey_rhasspy" | "hey_rhasspy_v0.1" => Some("hey_rhasspy_v0.1.onnx"),
        _ => None,
    }
}

pub fn load_enrolled_templates() -> Vec<WakeTemplate> {
    let path = templates_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return vec![];
    };
    serde_json::from_str::<Vec<WakeTemplate>>(&raw).unwrap_or_default()
}

fn save_enrolled_templates(templates: &[WakeTemplate]) -> Result<(), String> {
    let path = templates_path();
    let raw = serde_json::to_string(templates).map_err(|e| e.to_string())?;
    fs::write(&path, raw).map_err(|e| format!("Failed to save wake templates: {}", e))
}

pub fn clear_enrolled_templates() -> Result<(), String> {
    let path = templates_path();
    if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("Failed to remove wake templates: {}", e))?;
    }
    Ok(())
}

pub fn get_local_voice_status() -> LocalVoiceStatus {
    let mdir = models_dir();
    let ort_p = ort_dll_path();
    let silero_ok = mdir.join("silero_vad.onnx").exists();
    let oww_ok = mdir.join("melspectrogram.onnx").exists() && mdir.join("embedding_model.onnx").exists();
    let mut installed = Vec::new();
    if let Ok(entries) = fs::read_dir(wake_models_dir()) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("onnx")).unwrap_or(false) {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    installed.push(stem.to_string());
                }
            }
        }
    }
    installed.sort();
    let enrolled = load_enrolled_templates().len();
    LocalVoiceStatus {
        ort_available: ort_p.is_some(),
        ort_path: ort_p.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        silero_vad_ready: silero_ok,
        oww_backbone_ready: oww_ok,
        installed_wake_models: installed,
        enrolled_samples: enrolled,
        models_dir: mdir.to_string_lossy().to_string(),
    }
}

async fn download_file_if_missing(
    client: &reqwest::Client,
    urls: &[&str],
    dest: &PathBuf,
    min_bytes: u64,
) -> Result<(), String> {
    if let Ok(meta) = fs::metadata(dest) {
        if meta.len() >= min_bytes {
            return Ok(());
        }
    }
    let mut last_err = String::new();
    for url in urls {
        match client.get(*url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(bytes) if (bytes.len() as u64) >= min_bytes => {
                    let tmp = dest.with_extension("onnx.tmp");
                    fs::write(&tmp, &bytes).map_err(|e| format!("Write failed: {}", e))?;
                    let _ = fs::remove_file(dest);
                    fs::rename(&tmp, dest).map_err(|e| format!("Rename failed: {}", e))?;
                    return Ok(());
                }
                Ok(bytes) => {
                    last_err = format!("Downloaded {} was unexpectedly small ({} bytes)", url, bytes.len());
                }
                Err(e) => last_err = format!("Read body failed ({}): {}", url, e),
            },
            Ok(resp) => last_err = format!("HTTP {} from {}", resp.status(), url),
            Err(e) => last_err = format!("Request failed ({}): {}", url, e),
        }
    }
    Err(last_err)
}

pub async fn download_local_voice_models(preset: Option<&str>) -> Result<LocalVoiceStatus, String> {
    let mdir = models_dir();
    let wdir = wake_models_dir();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(90))
        .user_agent("MIKO-Desktop/1.5.0")
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    download_file_if_missing(
        &client,
        &[SILERO_URL_PRIMARY, SILERO_URL_FALLBACK],
        &mdir.join("silero_vad.onnx"),
        500_000,
    )
    .await?;

    download_file_if_missing(
        &client,
        &[MELSPEC_URL],
        &mdir.join("melspectrogram.onnx"),
        500_000,
    )
    .await?;

    download_file_if_missing(
        &client,
        &[EMBED_URL],
        &mdir.join("embedding_model.onnx"),
        500_000,
    )
    .await?;

    if let Some(p) = preset {
        if let Some(fname) = preset_wake_filename(p) {
            let url = format!(
                "https://github.com/dscripka/openWakeWord/releases/download/v0.5.1/{}",
                fname
            );
            download_file_if_missing(&client, &[url.as_str()], &wdir.join(fname), 100_000).await?;
        }
    }

    Ok(get_local_voice_status())
}

// =============================================================================
// Silero VAD (v5 & v4 auto-detected)
// =============================================================================

enum SileroVariant {
    /// Silero v5: inputs `input` [1, 576] (64 context + 512 chunk), `state` [2, 1, 128], `sr` [1]
    V5 {
        state: Vec<f32>,
        context: [f32; 64],
    },
    /// Silero v4: inputs `input` [1, 512], `h` [2, 1, 64], `c` [2, 1, 64], `sr` [1]
    V4 {
        h: Vec<f32>,
        c: Vec<f32>,
    },
}

pub struct SileroVad {
    session: Session,
    variant: SileroVariant,
}

impl SileroVad {
    pub fn load() -> Result<Self, String> {
        let env = ensure_ort_env()?;
        let path = models_dir().join("silero_vad.onnx");
        if !path.exists() {
            return Err("silero_vad.onnx is not downloaded yet.".to_string());
        }
        let session = Session::builder(env)
            .map_err(|e| format!("ORT Session::builder failed: {}", e))?
            .with_intra_threads(1)
            .map_err(|e| format!("ORT with_intra_threads failed: {}", e))?
            .commit_from_file(&path)
            .map_err(|e| format!("Failed to load silero_vad.onnx: {}", e))?;

        let has_state = session.inputs().iter().any(|inp| inp.name() == "state");
        let variant = if has_state {
            SileroVariant::V5 {
                state: vec![0.0f32; 2 * 1 * 128],
                context: [0.0f32; 64],
            }
        } else {
            SileroVariant::V4 {
                h: vec![0.0f32; 2 * 1 * 64],
                c: vec![0.0f32; 2 * 1 * 64],
            }
        };
        Ok(Self { session, variant })
    }

    pub fn reset(&mut self) {
        match &mut self.variant {
            SileroVariant::V5 { state, context } => {
                state.fill(0.0);
                context.fill(0.0);
            }
            SileroVariant::V4 { h, c } => {
                h.fill(0.0);
                c.fill(0.0);
            }
        }
    }

    /// Evaluates speech probability `0.0..=1.0` for a 512-sample (32ms @ 16kHz) PCM frame.
    pub fn speech_prob(&mut self, pcm_512: &[i16]) -> f32 {
        let mut frame = [0.0f32; 512];
        for (i, &s) in pcm_512.iter().take(512).enumerate() {
            frame[i] = (s as f32) / 32768.0;
        }
        match &mut self.variant {
            SileroVariant::V5 { state, context } => {
                let mut input_vec = Vec::with_capacity(576);
                input_vec.extend_from_slice(context);
                input_vec.extend_from_slice(&frame);
                context.copy_from_slice(&frame[512 - 64..]);

                let Ok(inp_t) = Tensor::from_array(([1usize, 576], input_vec)) else {
                    return 0.0;
                };
                let Ok(state_t) = Tensor::from_array(([2usize, 1, 128], state.clone())) else {
                    return 0.0;
                };
                let Ok(sr_t) = Tensor::from_array(([1usize], vec![16000i64])) else {
                    return 0.0;
                };
                let Ok(outputs) = self.session.run(ort::inputs![
                    "input" => inp_t,
                    "state" => state_t,
                    "sr" => sr_t
                ]) else {
                    return 0.0;
                };
                let prob = outputs[0]
                    .try_extract_tensor::<f32>()
                    .ok()
                    .and_then(|(_, data)| data.first().copied())
                    .unwrap_or(0.0);
                if let Ok((_, new_state)) = outputs[1].try_extract_tensor::<f32>() {
                    if new_state.len() == state.len() {
                        state.copy_from_slice(new_state);
                    }
                }
                prob.clamp(0.0, 1.0)
            }
            SileroVariant::V4 { h, c } => {
                let Ok(inp_t) = Tensor::from_array(([1usize, 512], frame.to_vec())) else {
                    return 0.0;
                };
                let Ok(h_t) = Tensor::from_array(([2usize, 1, 64], h.clone())) else {
                    return 0.0;
                };
                let Ok(c_t) = Tensor::from_array(([2usize, 1, 64], c.clone())) else {
                    return 0.0;
                };
                let Ok(sr_t) = Tensor::from_array(([1usize], vec![16000i64])) else {
                    return 0.0;
                };
                let Ok(outputs) = self.session.run(ort::inputs![
                    "input" => inp_t,
                    "h" => h_t,
                    "c" => c_t,
                    "sr" => sr_t
                ]) else {
                    return 0.0;
                };
                let prob = outputs[0]
                    .try_extract_tensor::<f32>()
                    .ok()
                    .and_then(|(_, data)| data.first().copied())
                    .unwrap_or(0.0);
                if let Ok((_, hn)) = outputs[1].try_extract_tensor::<f32>() {
                    if hn.len() == h.len() {
                        h.copy_from_slice(hn);
                    }
                }
                if let Ok((_, cn)) = outputs[2].try_extract_tensor::<f32>() {
                    if cn.len() == c.len() {
                        c.copy_from_slice(cn);
                    }
                }
                prob.clamp(0.0, 1.0)
            }
        }
    }
}

// =============================================================================
// openWakeWord Streaming Engine + Personal Acoustic Wake Templates
// =============================================================================

pub fn l2_normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm <= 1e-8 {
        return vec![0.0; v.len()];
    }
    v.iter().map(|x| x / norm).collect()
}

pub fn cosine_similarity_normed(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum::<f32>()
}

/// Computes best frame-aligned cosine similarity between a live 16-frame embedding window
/// and one or more enrolled personal wake templates. Allows +/- 2 frame shift tolerance.
pub fn score_embedding_window(window: &[[f32; 96]], templates: &[WakeTemplate]) -> f32 {
    if window.len() < 16 || templates.is_empty() {
        return 0.0;
    }
    let norm_win: Vec<Vec<f32>> = window[window.len() - 16..]
        .iter()
        .map(|f| l2_normalize(f))
        .collect();

    let mut best_score = 0.0f32;
    for tpl in templates {
        if tpl.frames.len() < 16 {
            continue;
        }
        for shift in -2isize..=2isize {
            let mut sum = 0.0f32;
            let mut cnt = 0usize;
            for i in 0..16usize {
                let j = i as isize + shift;
                if j >= 0 && (j as usize) < tpl.frames.len() {
                    sum += cosine_similarity_normed(&norm_win[i], &tpl.frames[j as usize]);
                    cnt += 1;
                }
            }
            if cnt >= 12 {
                let avg = sum / (cnt as f32);
                if avg > best_score {
                    best_score = avg;
                }
            }
        }
    }
    best_score.clamp(0.0, 1.0)
}

pub struct OpenWakeWordEngine {
    melspec: Session,
    embed: Session,
    classifier: Option<Session>,
    active_model_name: String,
    templates: Vec<WakeTemplate>,
    mel_ring: VecDeque<[f32; 32]>,
    embed_ring: VecDeque<[f32; 96]>,
    pcm_overlap: [i16; 480],
    mel_stride_counter: usize,
    last_trigger: Option<Instant>,
}

impl OpenWakeWordEngine {
    pub fn load(active_model: &str) -> Result<Self, String> {
        let env = ensure_ort_env()?;
        let mdir = models_dir();
        let mel_path = mdir.join("melspectrogram.onnx");
        let emb_path = mdir.join("embedding_model.onnx");
        if !mel_path.exists() || !emb_path.exists() {
            return Err("openWakeWord backbone models are not downloaded yet.".to_string());
        }
        let melspec = Session::builder(env)
            .map_err(|e| format!("ORT builder failed: {}", e))?
            .with_intra_threads(1)
            .map_err(|e| e.to_string())?
            .commit_from_file(&mel_path)
            .map_err(|e| format!("Failed to load melspectrogram.onnx: {}", e))?;
        let embed = Session::builder(env)
            .map_err(|e| format!("ORT builder failed: {}", e))?
            .with_intra_threads(1)
            .map_err(|e| e.to_string())?
            .commit_from_file(&emb_path)
            .map_err(|e| format!("Failed to load embedding_model.onnx: {}", e))?;

        let active_clean = active_model.trim().to_string();
        let classifier = if active_clean.is_empty() || active_clean == "enrolled_miko" {
            None
        } else {
            let fname = preset_wake_filename(&active_clean)
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    if active_clean.ends_with(".onnx") {
                        active_clean.clone()
                    } else {
                        format!("{}.onnx", active_clean)
                    }
                });
            let cpath = wake_models_dir().join(&fname);
            if cpath.exists() {
                Session::builder(env)
                    .ok()
                    .and_then(|b| b.with_intra_threads(1).ok())
                    .and_then(|mut b| b.commit_from_file(&cpath).ok())
            } else {
                None
            }
        };

        let templates = load_enrolled_templates();

        Ok(Self {
            melspec,
            embed,
            classifier,
            active_model_name: if active_clean.is_empty() {
                "enrolled_miko".to_string()
            } else {
                active_clean
            },
            templates,
            mel_ring: VecDeque::with_capacity(120),
            embed_ring: VecDeque::with_capacity(24),
            pcm_overlap: [0i16; 480],
            mel_stride_counter: 0,
            last_trigger: None,
        })
    }

    pub fn has_active_detector(&self) -> bool {
        self.classifier.is_some() || !self.templates.is_empty()
    }

    pub fn reset(&mut self) {
        self.mel_ring.clear();
        self.embed_ring.clear();
        self.pcm_overlap = [0i16; 480];
        self.mel_stride_counter = 0;
    }

    /// Feeds one 1280-sample (80ms @ 16kHz) PCM chunk through melspectrogram -> embedding -> classifier/template.
    /// Returns `Some((model_name, score))` when a wake word is detected above `sensitivity`.
    pub fn process_chunk_1280(
        &mut self,
        pcm_1280: &[i16],
        sensitivity: f32,
    ) -> Option<(String, f32)> {
        if pcm_1280.len() < 1280 {
            return None;
        }
        // openWakeWord melspectrogram expects 480-sample overlap + 1280 new samples (= 1760 -> exact 8 mel frames per 80ms)
        {
            let mut audio_f32 = Vec::with_capacity(1760);
            for &s in &self.pcm_overlap {
                audio_f32.push(s as f32);
            }
            for &s in &pcm_1280[..1280] {
                audio_f32.push(s as f32);
            }
            self.pcm_overlap.copy_from_slice(&pcm_1280[1280 - 480..1280]);
            let inp_mel = Tensor::from_array(([1usize, 1760], audio_f32)).ok()?;
            let mel_out = self.melspec.run(ort::inputs![inp_mel]).ok()?;
            let (_, mel_data) = mel_out[0].try_extract_tensor::<f32>().ok()?;
            let n_frames = mel_data.len() / 32;
            for f in 0..n_frames {
                let mut row = [0.0f32; 32];
                for b in 0..32 {
                    row[b] = (mel_data[f * 32 + b] / 10.0) + 2.0;
                }
                if self.mel_ring.len() >= 100 {
                    self.mel_ring.pop_front();
                }
                self.mel_ring.push_back(row);
                self.mel_stride_counter += 1;
            }
        }

        // Run embedding model every 8 mel frames (~80ms) once we have >= 76 mel frames
        if self.mel_ring.len() < 76 || self.mel_stride_counter < 8 {
            return None;
        }
        self.mel_stride_counter = 0;

        {
            let start_idx = self.mel_ring.len() - 76;
            let mut emb_in = Vec::with_capacity(76 * 32);
            for i in start_idx..self.mel_ring.len() {
                emb_in.extend_from_slice(&self.mel_ring[i]);
            }
            let inp_emb = Tensor::from_array(([1usize, 76, 32, 1], emb_in)).ok()?;
            let emb_out = self.embed.run(ort::inputs![inp_emb]).ok()?;
            let (_, emb_data) = emb_out[0].try_extract_tensor::<f32>().ok()?;
            if emb_data.len() < 96 {
                return None;
            }
            let mut emb_vec = [0.0f32; 96];
            emb_vec.copy_from_slice(&emb_data[..96]);
            if self.embed_ring.len() >= 16 {
                self.embed_ring.pop_front();
            }
            self.embed_ring.push_back(emb_vec);
        }

        if self.embed_ring.len() < 16 {
            return None;
        }

        // Cooldown prevents double-firing on the same utterance
        if let Some(prev) = self.last_trigger {
            if prev.elapsed() < Duration::from_millis(1600) {
                return None;
            }
        }

        let thresh = sensitivity.clamp(0.25, 0.90);

        // 1. Pre-trained / custom ONNX wake classifier
        let mut clf_hit: Option<f32> = None;
        if let Some(ref mut clf) = self.classifier {
            let mut clf_in = Vec::with_capacity(16 * 96);
            for f in &self.embed_ring {
                clf_in.extend_from_slice(f);
            }
            if let Ok(inp_clf) = Tensor::from_array(([1usize, 16, 96], clf_in)) {
                if let Ok(clf_out) = clf.run(ort::inputs![inp_clf]) {
                    if let Ok((_, scores)) = clf_out[0].try_extract_tensor::<f32>() {
                        if let Some(&sc) = scores.first() {
                            if sc >= thresh {
                                clf_hit = Some(sc);
                            }
                        }
                    }
                }
            }
        }
        if let Some(sc) = clf_hit {
            self.last_trigger = Some(Instant::now());
            self.reset();
            return Some((self.active_model_name.clone(), sc));
        }

        // 2. Personal enrolled "Hey MIKO" acoustic template matcher
        if !self.templates.is_empty() && self.active_model_name == "enrolled_miko" {
            let win_slice: Vec<[f32; 96]> = self.embed_ring.iter().copied().collect();
            let sim = score_embedding_window(&win_slice, &self.templates);
            // Cosine similarity on normalized speech embeddings runs slightly higher than classifier probs
            let cos_thresh = (0.62 + (thresh - 0.55) * 0.45).clamp(0.55, 0.88);
            if sim >= cos_thresh {
                self.last_trigger = Some(Instant::now());
                self.reset();
                return Some(("enrolled_miko".to_string(), sim));
            }
        }

        None
    }

    /// Computes all 96-dim embedding frames for a recorded 16kHz PCM utterance (used for enrollment & testing).
    pub fn compute_embeddings_for_pcm(&mut self, pcm_16k: &[i16]) -> Vec<[f32; 96]> {
        self.reset();
        let mut all_embeds = Vec::new();
        for chunk in pcm_16k.chunks_exact(1280) {
            let mut audio_f32 = Vec::with_capacity(1760);
            for &s in &self.pcm_overlap {
                audio_f32.push(s as f32);
            }
            for &s in chunk {
                audio_f32.push(s as f32);
            }
            self.pcm_overlap.copy_from_slice(&chunk[1280 - 480..1280]);
            let Ok(inp_mel) = Tensor::from_array(([1usize, 1760], audio_f32)) else {
                continue;
            };
            let Ok(mel_out) = self.melspec.run(ort::inputs![inp_mel]) else {
                continue;
            };
            let Ok((_, mel_data)) = mel_out[0].try_extract_tensor::<f32>() else {
                continue;
            };
            let n_frames = mel_data.len() / 32;
            for f in 0..n_frames {
                let mut row = [0.0f32; 32];
                for b in 0..32 {
                    row[b] = (mel_data[f * 32 + b] / 10.0) + 2.0;
                }
                if self.mel_ring.len() >= 100 {
                    self.mel_ring.pop_front();
                }
                self.mel_ring.push_back(row);
                self.mel_stride_counter += 1;
            }
            if self.mel_ring.len() >= 76 && self.mel_stride_counter >= 8 {
                self.mel_stride_counter = 0;
                let start_idx = self.mel_ring.len() - 76;
                let mut emb_in = Vec::with_capacity(76 * 32);
                for i in start_idx..self.mel_ring.len() {
                    emb_in.extend_from_slice(&self.mel_ring[i]);
                }
                if let Ok(inp_emb) = Tensor::from_array(([1usize, 76, 32, 1], emb_in)) {
                    if let Ok(emb_out) = self.embed.run(ort::inputs![inp_emb]) {
                        if let Ok((_, emb_data)) = emb_out[0].try_extract_tensor::<f32>() {
                            if emb_data.len() >= 96 {
                                let mut emb_vec = [0.0f32; 96];
                                emb_vec.copy_from_slice(&emb_data[..96]);
                                all_embeds.push(emb_vec);
                            }
                        }
                    }
                }
            }
        }
        all_embeds
    }
}

pub fn enroll_pcm_template(pcm_16k: &[i16], label: &str) -> Result<usize, String> {
    if pcm_16k.len() < 16_000 {
        return Err("Recording too short — speak your wake phrase clearly (at least 1 second).".to_string());
    }
    let mut eng = OpenWakeWordEngine::load("enrolled_miko")?;
    // Prepend 0.5s quiet lead-in so even crisp 1.5s utterances produce >= 16 aligned embeddings
    let mut padded = vec![0i16; 8_000];
    padded.extend_from_slice(pcm_16k);
    let embeds = eng.compute_embeddings_for_pcm(&padded);
    if embeds.len() < 16 {
        return Err(format!(
            "Not enough audio frames ({} embeddings; need >= 16). Please speak for ~1.5 seconds.",
            embeds.len()
        ));
    }
    // Take the last 16 frames (contains the spoken wake phrase tail)
    let tail = &embeds[embeds.len() - 16..];
    let norm_frames: Vec<Vec<f32>> = tail.iter().map(|f| l2_normalize(f)).collect();

    let mut templates = load_enrolled_templates();
    templates.push(WakeTemplate {
        label: if label.trim().is_empty() {
            "Hey MIKO".to_string()
        } else {
            label.trim().to_string()
        },
        frames: norm_frames,
    });
    if templates.len() > 5 {
        let drop_n = templates.len() - 5;
        templates.drain(0..drop_n);
    }
    save_enrolled_templates(&templates)?;
    Ok(templates.len())
}
