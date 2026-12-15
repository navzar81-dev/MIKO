use crate::config::VoiceConfig;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

fn log_voice_diag(msg: &str) {
    let path = crate::config::data_dir().join("voice_debug.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 128 * 1024 {
            let _ = std::fs::write(&path, "");
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let ts = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
        let _ = writeln!(f, "[{}] {}", ts, msg);
    }
}

pub fn clean_for_sapi(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn normalize_phrase(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c.to_ascii_lowercase() } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    let (m, n) = (av.len(), bv.len());
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for (i, &ca) in av.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bv.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

pub fn match_wake_phrase(transcript: &str, wake_phrases: &[String]) -> (bool, String) {
    let pre = transcript
        .replace("हिमिको", "hey miko")
        .replace("हमी को", "hey miko")
        .replace("हे मीको", "hey miko")
        .replace("हे मिको", "hey miko");
    let norm = normalize_phrase(&pre);
    if norm.is_empty() {
        return (false, String::new());
    }

    // Handle leading standalone "amigo" (frequent Google STT mishearing of "Hey MIKO")
    // without triggering mid-sentence phrases like "he is my amigo".
    if norm == "amigo" {
        return (true, String::new());
    }
    if let Some(rem) = norm.strip_prefix("amigo ") {
        return (true, rem.trim().to_string());
    }

    // Handle leading "chemical ..." mishearing of "Hey MIKO ..." only when followed by a command/question starter
    if norm == "chemical" {
        return (true, String::new());
    }
    if let Some(rest) = norm.strip_prefix("chemical ") {
        let first_after = rest.split_whitespace().next().unwrap_or("");
        if matches!(
            first_after,
            "can"
                | "could"
                | "please"
                | "open"
                | "click"
                | "close"
                | "play"
                | "pause"
                | "scroll"
                | "switch"
                | "focus"
                | "what"
                | "how"
                | "wake"
                | "are"
                | "stop"
                | "wait"
                | "tell"
                | "search"
                | "check"
        ) {
            return (true, rest.trim().to_string());
        }
    }

    // Replace whole-token "hemic" before phrase replacements so it never matches inside "chemical"
    let token_fixed = norm
        .split_whitespace()
        .map(|w| if w == "hemic" { "hey miko" } else { w })
        .collect::<Vec<_>>()
        .join(" ");

    let phonetic = token_fixed
        .replace("hemi ko", "hey miko")
        .replace("hemiko", "hey miko")
        .replace("hemico", "hey miko")
        .replace("himiko", "hey miko")
        .replace("heymiko", "hey miko")
        .replace("premi ko", "hey miko")
        .replace("premiko", "hey miko")
        .replace("army ko", "miko")
        .replace("armiko", "miko")
        .replace("mimi ko", "hey miko")
        .replace("mimiko", "hey miko")
        .replace("make a wake up", "miko wake up")
        .replace("wake up me go", "miko wake up")
        .replace("wake up miko", "miko wake up")
        .replace("hey micro", "hey miko")
        .replace("hey miguel", "hey miko")
        .replace("hey mico", "hey miko")
        .replace("hey meco", "hey miko")
        .replace("hey neeko", "hey miko")
        .replace("hey niko", "hey miko")
        .replace("hey myko", "hey miko")
        .replace("hey amigo", "hey miko")
        .replace("hi amigo", "hey miko")
        .replace("ok amigo", "hey miko")
        .replace("hey mika", "hey miko")
        .replace("hi miko", "hey miko")
        .replace("high miko", "hey miko")
        .replace("i miko", "hey miko")
        .replace("hay miko", "hey miko")
        .replace("a miko", "hey miko")
        .replace("meeko", "miko")
        .replace("mico", "miko")
        .replace("mikko", "miko")
        .replace("mika", "miko")
        .replace("neeko", "miko")
        .replace("myko", "miko")
        .replace("niko", "miko");

    for phrase in wake_phrases {
        let p = normalize_phrase(phrase);
        if p.is_empty() {
            continue;
        }
        if let Some(idx) = phonetic.find(&p) {
            let rem = phonetic[idx + p.len()..].trim().to_string();
            return (true, rem);
        }
    }

    // Fuzzy token match: greeting word + token near "miko" (dist <= 1)
    let words: Vec<&str> = norm.split_whitespace().collect();
    for i in 0..words.len() {
        let w = words[i];
        let is_greet = matches!(w, "hey" | "hi" | "ok" | "okay" | "yo" | "hello" | "wake" | "hay");
        if is_greet && i + 1 < words.len() {
            let next = words[i + 1];
            if !matches!(next, "mike" | "mikey" | "michael")
                && (levenshtein_distance(next, "miko") <= 1 || next == "miko")
            {
                let rem = words[i + 2..].join(" ");
                return (true, rem);
            }
        }
        if w.len() >= 5 && (levenshtein_distance(w, "hemiko") <= 1 || levenshtein_distance(w, "heymiko") <= 1) {
            let rem = words[i + 1..].join(" ");
            return (true, rem);
        }
    }

    (false, String::new())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BargeInAction {
    Ignore,
    StopOnly,
    InterruptWithPrompt(String),
}

fn is_stopword(w: &str) -> bool {
    w.len() <= 1
        || matches!(
            w,
            "a" | "an"
                | "the"
                | "is"
                | "are"
                | "was"
                | "were"
                | "to"
                | "of"
                | "in"
                | "on"
                | "at"
                | "for"
                | "and"
                | "or"
                | "it"
                | "its"
                | "you"
                | "your"
                | "me"
                | "my"
                | "we"
                | "this"
                | "that"
                | "be"
                | "as"
                | "by"
                | "with"
        )
}

fn strip_leading_interrupt_filler(s: &str) -> String {
    let mut cur = s.trim().to_string();
    for pfx in [
        "stop talking ",
        "stop speaking ",
        "hold on ",
        "never mind ",
        "excuse me ",
        "be quiet ",
        "shut up ",
        "hey wait ",
        "stop ",
        "wait ",
        "cancel ",
        "abort ",
        "quiet ",
        "pause ",
        "actually ",
    ] {
        if cur.to_ascii_lowercase().starts_with(pfx) {
            cur = cur[pfx.len()..].trim().to_string();
        }
    }
    let low = cur.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "stop"
            | "wait"
            | "hold on"
            | "cancel"
            | "abort"
            | "quiet"
            | "shut up"
            | "be quiet"
            | "stop talking"
            | "stop speaking"
            | "never mind"
            | "excuse me"
            | "pause"
            | "actually"
    ) {
        return String::new();
    }
    cur
}

/// Classifies a microphone transcript captured while MIKO is speaking, rejecting acoustic echo
/// of `spoken_reply` while allowing instant human barge-in (stop or new command).
pub fn classify_barge_in(
    transcript: &str,
    spoken_reply: &str,
    wake_phrases: &[String],
) -> BargeInAction {
    let norm = normalize_phrase(transcript);
    if norm.is_empty() {
        return BargeInAction::Ignore;
    }

    // 1. Explicit wake phrase while MIKO is talking -> always interrupt immediately
    let (woke, rem) = match_wake_phrase(transcript, wake_phrases);
    if woke {
        let cleaned_rem = strip_leading_interrupt_filler(&rem);
        return if cleaned_rem.is_empty() {
            BargeInAction::StopOnly
        } else {
            BargeInAction::InterruptWithPrompt(cleaned_rem)
        };
    }

    // 2. Explicit hard interrupt commands at start of utterance
    let hard_prefixes = [
        "stop talking",
        "stop speaking",
        "shut up",
        "be quiet",
        "hold on",
        "never mind",
        "excuse me",
        "hey wait",
        "stop",
        "wait",
        "cancel",
        "abort",
        "quiet",
    ];
    for kw in hard_prefixes {
        if norm == kw {
            return BargeInAction::StopOnly;
        }
        if let Some(after) = norm.strip_prefix(&format!("{} ", kw)) {
            let cleaned = strip_leading_interrupt_filler(after);
            return if cleaned.is_empty() {
                BargeInAction::StopOnly
            } else {
                BargeInAction::InterruptWithPrompt(cleaned)
            };
        }
    }

    // 3. Soft interrupt prefixes ("actually ...", "pause ...") — require a non-empty command or no echo
    for kw in ["actually", "pause"] {
        if let Some(after) = norm.strip_prefix(&format!("{} ", kw)) {
            let cleaned = after.trim().to_string();
            if !cleaned.is_empty() {
                return BargeInAction::InterruptWithPrompt(cleaned);
            }
        }
    }

    // 4. Echo-overlap check for natural mid-sentence interruption
    let spoken_norm = normalize_phrase(spoken_reply);
    let spoken_tokens: std::collections::HashSet<&str> = spoken_norm
        .split_whitespace()
        .filter(|w| !is_stopword(w))
        .collect();
    let cand_tokens: Vec<&str> = norm
        .split_whitespace()
        .filter(|w| !is_stopword(w))
        .collect();

    if cand_tokens.len() < 2 {
        return BargeInAction::Ignore;
    }
    if spoken_tokens.is_empty() {
        return BargeInAction::InterruptWithPrompt(transcript.trim().to_string());
    }
    let matched = cand_tokens
        .iter()
        .filter(|t| spoken_tokens.contains(**t))
        .count();
    let overlap_ratio = matched as f32 / cand_tokens.len() as f32;
    if overlap_ratio < 0.35 {
        BargeInAction::InterruptWithPrompt(transcript.trim().to_string())
    } else {
        BargeInAction::Ignore
    }
}

pub fn pick_tts_voice(text: &str, default_voice: &str, cfg_lang: &str) -> String {
    if text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)) {
        return "hi-IN-SwaraNeural".to_string();
    }
    if text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        return "ar-AE-FatimaNeural".to_string();
    }
    if text.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c)) {
        return "ja-JP-NanamiNeural".to_string();
    }
    match cfg_lang {
        "hi-IN" => "hi-IN-SwaraNeural".to_string(),
        "ar-AE" => "ar-AE-FatimaNeural".to_string(),
        "es-ES" => "es-ES-ElviraNeural".to_string(),
        "fr-FR" => "fr-FR-DeniseNeural".to_string(),
        "de-DE" => "de-DE-KatjaNeural".to_string(),
        "ja-JP" => "ja-JP-NanamiNeural".to_string(),
        _ => default_voice.to_string(),
    }
}

pub fn clean_text_for_speech(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| {
            let code = *c as u32;
            let is_emoji = (0x1F300..=0x1FAFF).contains(&code)
                || (0x2600..=0x27BF).contains(&code)
                || code == 0x200D
                || code == 0xFE0F;
            !is_emoji && !matches!(c, '`' | '*' | '_' | '#' | '>' | '~')
        })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect()
}

pub fn escape_ssml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

static VOICES_CACHE: Mutex<Option<Vec<msedge_tts::voice::Voice>>> = Mutex::new(None);
static ACK_AUDIO_CACHE: OnceLock<Mutex<HashMap<(String, String), Vec<u8>>>> = OnceLock::new();

fn ack_cache() -> &'static Mutex<HashMap<(String, String), Vec<u8>>> {
    ACK_AUDIO_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stt_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn synthesize_edge_bytes(
    text: &str,
    voice_short_name: &str,
    stop_flag: Option<&AtomicBool>,
) -> Option<Vec<u8>> {
    use msedge_tts::{tts::client::connect, tts::SpeechConfig};

    let _ = rustls::crypto::ring::default_provider().install_default();
    let fallback_full_name = if let Some((locale, short)) = voice_short_name.rsplit_once('-') {
        format!("Microsoft Server Speech Text to Speech Voice ({}, {})", locale, short)
    } else {
        voice_short_name.to_string()
    };
    let default_speech_cfg = || SpeechConfig {
        voice_name: fallback_full_name.clone(),
        audio_format: "audio-24khz-48kbitrate-mono-mp3".to_string(),
        pitch: 6,
        rate: 8,
        volume: 0,
    };

    let config = cached_voices_list()
        .and_then(|voices| {
            voices
                .iter()
                .find(|v| v.short_name.as_deref() == Some(voice_short_name) || v.name.contains(voice_short_name))
                .map(|voice| {
                    let mut c = SpeechConfig::from(voice);
                    c.rate = 8;
                    c.pitch = 6;
                    c
                })
        })
        .unwrap_or_else(default_speech_cfg);

    let ssml_text = escape_ssml(text);
    for attempt in 0..2 {
        if let Some(flag) = stop_flag {
            if flag.load(Ordering::SeqCst) || crate::hands::is_escape_pressed() {
                flag.store(true, Ordering::SeqCst);
                return None;
            }
        }
        match connect() {
            Ok(mut client) => match client.synthesize(&ssml_text, &config) {
                Ok(audio) if !audio.audio_bytes.is_empty() => {
                    return Some(audio.audio_bytes);
                }
                Ok(_) => {
                    log_voice_diag(&format!("Edge TTS attempt {} returned 0 audio bytes", attempt + 1));
                }
                Err(e) => {
                    log_voice_diag(&format!("Edge TTS synthesize attempt {} failed: {}", attempt + 1, e));
                }
            },
            Err(e) => {
                log_voice_diag(&format!("Edge TTS connect attempt {} failed: {}", attempt + 1, e));
            }
        }
    }
    None
}

fn cached_voices_list() -> Option<Vec<msedge_tts::voice::Voice>> {
    if let Ok(guard) = VOICES_CACHE.lock() {
        if let Some(ref cached) = *guard {
            return Some(cached.clone());
        }
    }
    if let Ok(list) = msedge_tts::voice::get_voices_list() {
        if let Ok(mut guard) = VOICES_CACHE.lock() {
            *guard = Some(list.clone());
        }
        return Some(list);
    }
    None
}

pub struct VoiceEngine {
    pub in_conversation: Arc<AtomicBool>,
    pub is_speaking: Arc<AtomicBool>,
    pub mic_ready: Arc<AtomicBool>,
    pub mic_device_name: Arc<Mutex<String>>,
    pub active_spoken_text: Arc<Mutex<String>>,
    mic_started: Arc<AtomicBool>,
    mic_pcm: Arc<Mutex<Vec<i16>>>,
    ambient_noise_floor: Arc<Mutex<f32>>,
    stop_flag: Arc<AtomicBool>,
}

impl VoiceEngine {
    pub fn new() -> Self {
        Self {
            in_conversation: Arc::new(AtomicBool::new(false)),
            is_speaking: Arc::new(AtomicBool::new(false)),
            mic_ready: Arc::new(AtomicBool::new(false)),
            mic_device_name: Arc::new(Mutex::new(String::new())),
            active_spoken_text: Arc::new(Mutex::new(String::new())),
            mic_started: Arc::new(AtomicBool::new(false)),
            mic_pcm: Arc::new(Mutex::new(Vec::with_capacity(32_000))),
            ambient_noise_floor: Arc::new(Mutex::new(35.0)),
            stop_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn log_diag(&self, msg: &str) {
        log_voice_diag(msg);
    }

    pub fn play_wake_chime() {
        std::thread::spawn(|| {
            use rodio::source::{SineWave, Source};
            let Ok((_stream, handle)) = rodio::OutputStream::try_default() else {
                return;
            };
            let Ok(sink) = rodio::Sink::try_new(&handle) else {
                return;
            };
            sink.append(
                SineWave::new(587.33)
                    .take_duration(Duration::from_millis(65))
                    .amplify(0.14),
            );
            sink.append(
                SineWave::new(880.0)
                    .take_duration(Duration::from_millis(90))
                    .amplify(0.14),
            );
            sink.sleep_until_end();
        });
    }

    pub fn start_mic_capture<F>(&self, on_status: F)
    where
        F: Fn(bool, String) + Send + Sync + 'static,
    {
        if self.mic_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let mic_pcm = self.mic_pcm.clone();
        let mic_ready = self.mic_ready.clone();
        let mic_dev = self.mic_device_name.clone();
        let cb = Arc::new(on_status);

        let _ = std::thread::Builder::new()
            .name("miko-mic-capture".to_string())
            .spawn(move || {
                loop {
                    let host = cpal::default_host();
                    let Some(dev) = host.default_input_device() else {
                        mic_ready.store(false, Ordering::SeqCst);
                        cb(false, "No default microphone found".to_string());
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    };
                    let dev_name = dev.name().unwrap_or_else(|_| "Microphone".to_string());
                    let Ok(config) = dev.default_input_config() else {
                        mic_ready.store(false, Ordering::SeqCst);
                        cb(false, format!("Cannot read format for {}", dev_name));
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    };
                    let in_rate = config.sample_rate().0;
                    let channels = config.channels() as usize;
                    let raw_buf: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::new()));
                    let raw_c = raw_buf.clone();
                    let err_flag = Arc::new(AtomicBool::new(false));
                    let err_c = err_flag.clone();

                    let stream = match config.sample_format() {
                        cpal::SampleFormat::F32 => dev.build_input_stream(
                            &config.into(),
                            move |data: &[f32], _| {
                                if let Ok(mut b) = raw_c.lock() {
                                    for frame in data.chunks(channels) {
                                        b.push((frame[0].clamp(-1.0, 1.0) * 32767.0) as i16);
                                    }
                                }
                            },
                            move |_| {
                                err_c.store(true, Ordering::SeqCst);
                            },
                            None,
                        ),
                        cpal::SampleFormat::I16 => dev.build_input_stream(
                            &config.into(),
                            move |data: &[i16], _| {
                                if let Ok(mut b) = raw_c.lock() {
                                    for frame in data.chunks(channels) {
                                        b.push(frame[0]);
                                    }
                                }
                            },
                            move |_| {
                                err_c.store(true, Ordering::SeqCst);
                            },
                            None,
                        ),
                        _ => {
                            mic_ready.store(false, Ordering::SeqCst);
                            cb(false, "Unsupported microphone sample format".to_string());
                            std::thread::sleep(Duration::from_secs(2));
                            continue;
                        }
                    };

                    let Ok(stream) = stream else {
                        mic_ready.store(false, Ordering::SeqCst);
                        cb(false, format!("Failed to open {}", dev_name));
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    };
                    if stream.play().is_err() {
                        mic_ready.store(false, Ordering::SeqCst);
                        cb(false, format!("Failed to start {}", dev_name));
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    }

                    if let Ok(mut d) = mic_dev.lock() {
                        *d = dev_name.clone();
                    }
                    mic_ready.store(true, Ordering::SeqCst);
                    log_voice_diag(&format!("Persistent mic stream ready: {} ({}Hz, {}ch)", dev_name, in_rate, channels));
                    cb(true, dev_name.clone());

                    while !err_flag.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(40));
                        let chunk: Vec<i16> = {
                            let Ok(mut b) = raw_buf.lock() else { continue };
                            if b.is_empty() {
                                continue;
                            }
                            std::mem::take(&mut *b)
                        };
                        let pcm_16k = resample_to_16k(&chunk, in_rate);
                        if let Ok(mut ring) = mic_pcm.lock() {
                            ring.extend_from_slice(&pcm_16k);
                            // Keep at most 12 seconds buffered if no consumer is reading
                            if ring.len() > 16_000 * 12 {
                                let drop_n = ring.len() - 16_000 * 12;
                                ring.drain(0..drop_n);
                            }
                        }
                    }

                    mic_ready.store(false, Ordering::SeqCst);
                    log_voice_diag(&format!("Persistent mic stream disconnected ({}), retrying...", dev_name));
                    cb(false, "Microphone disconnected, reconnecting...".to_string());
                    drop(stream);
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
    }

    pub fn prewarm_ack_cache(&self, tts_voice: &str, language: &str) {
        let voice = pick_tts_voice("Done.", tts_voice, language);
        let key = (voice.clone(), "done.".to_string());
        if let Ok(guard) = ack_cache().lock() {
            if guard.contains_key(&key) {
                return;
            }
        }
        let _ = std::thread::Builder::new()
            .name("miko-tts-prewarm".to_string())
            .spawn(move || {
                if let Some(bytes) = synthesize_edge_bytes("Done.", &voice, None) {
                    if let Ok(mut guard) = ack_cache().lock() {
                        guard.insert(key, bytes);
                    }
                    log_voice_diag(&format!("Pre-cached neural 'Done.' clip for {}.", voice));
                }
            });
    }

    pub fn stop_speaking(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    pub fn speak_blocking(&self, text: &str, cfg: &VoiceConfig) {
        if !cfg.tts_enabled {
            return;
        }
        let clean = clean_text_for_speech(text);
        if clean.is_empty() {
            return;
        }
        if let Ok(mut s) = self.active_spoken_text.lock() {
            *s = clean.clone();
        }
        if let Ok(mut ring) = self.mic_pcm.lock() {
            ring.clear();
        }
        self.is_speaking.store(true, Ordering::SeqCst);
        self.stop_flag.store(false, Ordering::SeqCst);

        let chosen_voice = pick_tts_voice(&clean, &cfg.tts_voice, &cfg.language);
        let played_edge = self.play_edge_tts(&clean, &chosen_voice);
        let mut played = played_edge;

        if !played && !self.stop_flag.load(Ordering::SeqCst) {
            played = self.play_winrt_tts(&clean);
        }
        if !played && !self.stop_flag.load(Ordering::SeqCst) {
            played = self.play_sapi_powershell_tts(&clean, &cfg.language);
        }
        if !played && !self.stop_flag.load(Ordering::SeqCst) {
            log_voice_diag("All 3 TTS tiers (Edge, WinRT, SAPI) failed to speak.");
        }
        self.is_speaking.store(false, Ordering::SeqCst);
        if let Ok(mut s) = self.active_spoken_text.lock() {
            s.clear();
        }
        if let Ok(mut ring) = self.mic_pcm.lock() {
            ring.clear();
        }
    }

    fn play_winrt_tts(&self, text: &str) -> bool {
        let mut engine = match tts::Tts::default() {
            Ok(e) => e,
            Err(e) => {
                log_voice_diag(&format!("WinRT Tts::default failed: {}", e));
                return false;
            }
        };
        if let Err(e) = engine.speak(text, true) {
            log_voice_diag(&format!("WinRT speak failed: {}", e));
            return false;
        }
        // Grace period so WinRT MediaPlayer registers initial utterance state asynchronously.
        std::thread::sleep(Duration::from_millis(180));
        while !self.stop_flag.load(Ordering::SeqCst) {
            if crate::hands::is_escape_pressed() {
                self.stop_flag.store(true, Ordering::SeqCst);
                break;
            }
            if !engine.is_speaking().unwrap_or(false) {
                break;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        if self.stop_flag.load(Ordering::SeqCst) {
            let _ = engine.stop();
        }
        log_voice_diag("TTS tier2 (WinRT) finished.");
        true
    }

    fn play_sapi_powershell_tts(&self, text: &str, lang: &str) -> bool {
        let clean = clean_for_sapi(text);
        if clean.is_empty() {
            return false;
        }
        let script = concat!(
            "Add-Type -AssemblyName System.Speech; ",
            "$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; ",
            "try { ",
            "$voices = $s.GetInstalledVoices() | Where-Object { $_.Enabled }; ",
            "$lang = $env:MIKO_TTS_LANG; ",
            "if ($lang -like 'en*') { ",
            "$fem = $voices | Where-Object { $_.VoiceInfo.Culture.Name -like 'en*' -and $_.VoiceInfo.Gender -eq 'Female' } | Select-Object -First 1; ",
            "if ($fem) { $s.SelectVoice($fem.VoiceInfo.Name) } ",
            "} else { ",
            "$loc = $voices | Where-Object { $_.VoiceInfo.Culture.Name -eq $lang } | Select-Object -First 1; ",
            "if ($loc) { $s.SelectVoice($loc.VoiceInfo.Name) } ",
            "} ",
            "} catch {}; ",
            "$s.Rate = 1; ",
            "$s.Speak($env:MIKO_TTS_TEXT)"
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
            .env("MIKO_TTS_TEXT", &clean)
            .env("MIKO_TTS_LANG", lang)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            cmd.creation_flags(0x08000000);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                log_voice_diag(&format!("SAPI spawn failed: {}", e));
                return false;
            }
        };
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            if self.stop_flag.load(Ordering::SeqCst) || crate::hands::is_escape_pressed() {
                self.stop_flag.store(true, Ordering::SeqCst);
                let _ = child.kill();
                let _ = child.wait();
                return true;
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        log_voice_diag("TTS tier3 (SAPI) succeeded.");
                        return true;
                    }
                    log_voice_diag(&format!("SAPI exited with status: {}", status));
                    return false;
                }
                Ok(None) => {
                    if Instant::now() > deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        log_voice_diag("SAPI timed out after 45s.");
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    log_voice_diag(&format!("SAPI wait error: {}", e));
                    return false;
                }
            }
        }
    }

    fn play_edge_tts(&self, text: &str, voice_short_name: &str) -> bool {
        let is_short_ack = text.len() <= 36;
        let cache_key = (voice_short_name.to_string(), text.trim().to_ascii_lowercase());

        let cached_bytes = if is_short_ack {
            ack_cache().lock().ok().and_then(|g| g.get(&cache_key).cloned())
        } else {
            None
        };
        let from_cache = cached_bytes.is_some();

        let audio_bytes = match cached_bytes {
            Some(bytes) => bytes,
            None => match synthesize_edge_bytes(text, voice_short_name, Some(&self.stop_flag)) {
                Some(bytes) => {
                    if is_short_ack {
                        if let Ok(mut guard) = ack_cache().lock() {
                            if guard.len() >= 24 {
                                guard.retain(|(_, k), _| k == "done.");
                            }
                            guard.insert(cache_key, bytes.clone());
                        }
                    }
                    bytes
                }
                None => return false,
            },
        };

        let (_stream, handle) = match rodio::OutputStream::try_default() {
            Ok(out) => out,
            Err(e) => {
                log_voice_diag(&format!("rodio OutputStream failed: {}", e));
                return false;
            }
        };
        let sink = match rodio::Sink::try_new(&handle) {
            Ok(s) => s,
            Err(e) => {
                log_voice_diag(&format!("rodio Sink::try_new failed: {}", e));
                return false;
            }
        };
        let decoder = match rodio::Decoder::new(std::io::Cursor::new(audio_bytes)) {
            Ok(d) => d,
            Err(e) => {
                log_voice_diag(&format!("rodio Decoder::new failed: {}", e));
                return false;
            }
        };
        sink.append(decoder);
        while !sink.empty() {
            if self.stop_flag.load(Ordering::SeqCst) || crate::hands::is_escape_pressed() {
                self.stop_flag.store(true, Ordering::SeqCst);
                sink.stop();
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        if from_cache {
            log_voice_diag("TTS tier1 (Edge cached ack) succeeded.");
        } else {
            log_voice_diag("TTS tier1 (Edge) succeeded.");
        }
        true
    }

    pub fn calibrate_mic(&self) -> Result<(String, f32, i32), String> {
        let host = cpal::default_host();
        let dev = host
            .default_input_device()
            .ok_or_else(|| "No default microphone found".to_string())?;
        let name = dev.name().unwrap_or_else(|_| "Default Mic".to_string());
        let samples = record_pcm_16k(&dev, Duration::from_secs(1))?;
        let rms = compute_rms(&samples);
        let rec = (rms * 2.2 + 45.0).clamp(70.0, 600.0) as i32;
        Ok((name, (rms * 10.0).round() / 10.0, rec))
    }

    pub fn listen_wake_utterance(&self, max_wait_secs: u64, threshold_cfg: i32) -> Vec<i16> {
        self.listen_from_ring(max_wait_secs, threshold_cfg, true)
    }

    pub fn listen_utterance(&self, max_wait_secs: u64, threshold_cfg: i32) -> Vec<i16> {
        self.listen_from_ring(max_wait_secs, threshold_cfg, false)
    }

    pub fn listen_barge_in_chunk(&self, max_wait_secs: u64, threshold_cfg: i32) -> Vec<i16> {
        if !self.mic_ready.load(Ordering::SeqCst) || !self.is_speaking.load(Ordering::SeqCst) {
            return vec![];
        }
        if let Ok(mut ring) = self.mic_pcm.lock() {
            // Keep at most 200ms pre-roll when entering barge-in capture
            let keep = 3200.min(ring.len());
            let drain_n = ring.len().saturating_sub(keep);
            if drain_n > 0 {
                ring.drain(0..drain_n);
            }
        }
        let mut pre_roll: VecDeque<Vec<i16>> = VecDeque::with_capacity(5);
        let mut voiced: Vec<i16> = Vec::new();
        let mut speech_started = false;
        let mut silent_blocks = 0;
        let min_floor = if threshold_cfg > 0 {
            (threshold_cfg as f32 * 0.45).clamp(85.0, 220.0)
        } else {
            105.0
        };
        let max_voiced_samples = 16_000 * 2 + 3200; // 2.2s max barge-in snippet
        let silent_limit = 5; // 250ms silence closes barge-in snippet
        let start = Instant::now();

        while start.elapsed() < Duration::from_secs(max_wait_secs) {
            if !self.is_speaking.load(Ordering::SeqCst) || self.stop_flag.load(Ordering::SeqCst) {
                break;
            }
            let chunk: Vec<i16> = {
                let Ok(mut ring) = self.mic_pcm.lock() else {
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                };
                if ring.len() >= 800 {
                    ring.drain(0..800).collect()
                } else {
                    drop(ring);
                    std::thread::sleep(Duration::from_millis(40));
                    continue;
                }
            };
            let rms = compute_rms(&chunk);
            if !speech_started {
                if pre_roll.len() == 4 {
                    pre_roll.pop_front();
                }
                pre_roll.push_back(chunk);
                if rms >= min_floor {
                    speech_started = true;
                    for p in pre_roll.drain(..) {
                        voiced.extend_from_slice(&p);
                    }
                }
            } else {
                voiced.extend_from_slice(&chunk);
                if rms < min_floor * 0.75 {
                    silent_blocks += 1;
                } else {
                    silent_blocks = 0;
                }
                if silent_blocks >= silent_limit || voiced.len() >= max_voiced_samples {
                    break;
                }
            }
        }
        if speech_started && voiced.len() >= 4000 {
            voiced
        } else {
            vec![]
        }
    }

    fn listen_from_ring(&self, max_wait_secs: u64, threshold_cfg: i32, wake_mode: bool) -> Vec<i16> {
        if !self.mic_started.load(Ordering::SeqCst) {
            self.start_mic_capture(|_, _| {});
        }
        // Wait briefly for mic stream readiness on startup
        let ready_wait_start = Instant::now();
        while !self.mic_ready.load(Ordering::SeqCst) && ready_wait_start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
        if !self.mic_ready.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(250));
            return vec![];
        }

        // In conversation mode, clear stale audio before listening.
        // In wake mode, NEVER drop fresh unread audio spoken during STT — only cap backlog at 3.0s.
        if let Ok(mut ring) = self.mic_pcm.lock() {
            if wake_mode {
                let max_keep = 48_000usize;
                if ring.len() > max_keep {
                    let drop_n = ring.len() - max_keep;
                    ring.drain(0..drop_n);
                }
            } else {
                ring.clear();
            }
        }

        let mut pre_roll: VecDeque<Vec<i16>> = VecDeque::with_capacity(6);
        let mut voiced: Vec<i16> = Vec::new();
        let mut speech_started = false;
        let mut silent_blocks = 0;
        let mut noise_floor = self
            .ambient_noise_floor
            .lock()
            .map(|f| *f)
            .unwrap_or(35.0);

        let min_floor = if wake_mode {
            if threshold_cfg > 0 {
                (threshold_cfg as f32 * 0.28).clamp(30.0, 80.0)
            } else {
                40.0
            }
        } else if threshold_cfg > 0 {
            (threshold_cfg as f32 * 0.30).clamp(32.0, 85.0)
        } else {
            42.0
        };
        let max_voiced_samples = if wake_mode { 16_000 * 2 + 6_400 } else { 16_000 * 8 }; // 2.4s wake, 8s conv
        let silent_limit = if wake_mode { 4 } else { 7 }; // 200ms for wake, 350ms for conversation
        let start = Instant::now();

        while start.elapsed() < Duration::from_secs(max_wait_secs) {
            if self.is_speaking.load(Ordering::SeqCst) {
                if speech_started {
                    break;
                }
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }
            // Drain in 50ms (800-sample) slices so unread buffered audio endpoints cleanly without drops
            let chunk: Vec<i16> = {
                let Ok(mut ring) = self.mic_pcm.lock() else {
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                };
                if ring.len() >= 800 {
                    ring.drain(0..800).collect()
                } else {
                    drop(ring);
                    std::thread::sleep(Duration::from_millis(45));
                    continue;
                }
            };
            let rms = compute_rms(&chunk);
            if !speech_started {
                if pre_roll.len() == 5 {
                    pre_roll.pop_front();
                }
                pre_roll.push_back(chunk);

                // Smoothly adapt ambient floor from quiet chunks and persist across listen calls
                let quiet_cap = min_floor * 2.2;
                if rms < quiet_cap {
                    noise_floor = 0.88 * noise_floor + 0.12 * rms;
                    if let Ok(mut saved) = self.ambient_noise_floor.lock() {
                        *saved = noise_floor;
                    }
                }

                let eff_floor = noise_floor.min(min_floor * 1.8);
                let dyn_thresh = if wake_mode {
                    (eff_floor * 1.65 + 14.0).max(min_floor)
                } else {
                    (eff_floor * 1.75 + 16.0).max(min_floor)
                };
                if rms >= dyn_thresh {
                    speech_started = true;
                    for p in pre_roll.drain(..) {
                        voiced.extend_from_slice(&p);
                    }
                }
            } else {
                voiced.extend_from_slice(&chunk);
                let eff_floor = noise_floor.min(min_floor * 1.8);
                let silence_thresh = (eff_floor * 1.35 + 10.0).max(min_floor * 0.85);
                if rms < silence_thresh {
                    silent_blocks += 1;
                } else {
                    silent_blocks = 0;
                }
                if silent_blocks >= silent_limit || voiced.len() >= max_voiced_samples {
                    break;
                }
            }
        }
        if speech_started { voiced } else { vec![] }
    }
}

fn record_pcm_16k(dev: &cpal::Device, dur: Duration) -> Result<Vec<i16>, String> {
    let config = dev.default_input_config().map_err(|e| e.to_string())?;
    let in_rate = config.sample_rate().0;
    let channels = config.channels() as usize;
    let buf: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::new()));
    let b2 = buf.clone();
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => dev.build_input_stream(
            &config.into(),
            move |data: &[f32], _| {
                if let Ok(mut b) = b2.lock() {
                    for f in data.chunks(channels) {
                        b.push((f[0].clamp(-1.0, 1.0) * 32767.0) as i16);
                    }
                }
            },
            |_| {},
            None,
        ),
        cpal::SampleFormat::I16 => dev.build_input_stream(
            &config.into(),
            move |data: &[i16], _| {
                if let Ok(mut b) = b2.lock() {
                    for f in data.chunks(channels) {
                        b.push(f[0]);
                    }
                }
            },
            |_| {},
            None,
        ),
        _ => return Err("Unsupported sample format".to_string()),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    std::thread::sleep(dur);
    drop(stream);
    let raw = buf.lock().map(|b| b.clone()).unwrap_or_default();
    Ok(resample_to_16k(&raw, in_rate))
}

fn resample_to_16k(input: &[i16], in_rate: u32) -> Vec<i16> {
    if in_rate == 16000 || input.is_empty() {
        return input.to_vec();
    }
    let ratio = in_rate as f64 / 16000.0;
    let out_len = ((input.len() as f64) / ratio) as usize;
    (0..out_len)
        .map(|i| {
            let idx = ((i as f64) * ratio) as usize;
            input[idx.min(input.len() - 1)]
        })
        .collect()
}

fn compute_rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

pub async fn transcribe_pcm_16k(samples: &[i16], lang: &str, llm: &crate::config::LLMConfig) -> String {
    if samples.is_empty() {
        return String::new();
    }

    // 1. Primary STT: Google Web Speech v2 (raw 16kHz PCM, zero Gemini LLM quota used)
    let mut pcm_bytes = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        pcm_bytes.extend_from_slice(&s.to_le_bytes());
    }
    let stt_lang = if lang.trim().is_empty() { "en-US" } else { lang.trim() };
    let g_url = format!(
        "https://www.google.com/speech-api/v2/recognize?client=chromium&lang={}&key=AIzaSyBOti4mM-6x9WDnZIjIeyEU21OpBXqWBgw&pFilter=0",
        stt_lang
    );
    let client = stt_http_client();
    if let Ok(resp) = client
        .post(&g_url)
        .header("Content-Type", "audio/l16; rate=16000")
        .body(pcm_bytes)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(body_text) = resp.text().await {
                let mut best = String::new();
                for line in body_text.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        if let Some(results) = val["result"].as_array() {
                            for r in results {
                                if let Some(t) = r["alternative"][0]["transcript"].as_str() {
                                    if !t.trim().is_empty() {
                                        best = t.trim().to_string();
                                    }
                                }
                            }
                        }
                    }
                }
                if !best.is_empty() {
                    return best;
                }
                // Empty result array from Google Speech means silence/unintelligible noise
                return String::new();
            }
        }
    }

    // 2. Fallback STT: Gemini multimodal audio (only if Google Speech request failed)
    if llm.provider == "gemini" {
        let mut wav_buf = std::io::Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let Ok(mut writer) = hound::WavWriter::new(&mut wav_buf, spec) else {
            return String::new();
        };
        for &s in samples {
            let _ = writer.write_sample(s);
        }
        let _ = writer.finalize();
        let wav_bytes = wav_buf.into_inner();

        let key = if llm.api_key.is_empty() {
            std::env::var("GEMINI_API_KEY").unwrap_or_default()
        } else {
            llm.api_key.clone()
        };
        if key.is_empty() {
            return String::new();
        }
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&wav_bytes);
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            llm.model, key
        );
        let payload = serde_json::json!({
            "contents": [{
                "role": "user",
                "parts": [
                    {"text": format!("Transcribe this spoken audio verbatim in {}. Return ONLY the spoken words, or empty string if silence/noise.", lang)},
                    {"inlineData": {"mimeType": "audio/wav", "data": b64}}
                ]
            }]
        });
        if let Ok(resp) = client.post(url).json(&payload).send().await {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                return val["candidates"][0]["content"]["parts"][0]["text"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_string();
            }
        }
    }
    String::new()
}
