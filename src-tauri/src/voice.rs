use crate::config::VoiceConfig;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn normalize_phrase(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c.to_ascii_lowercase() } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn match_wake_phrase(transcript: &str, wake_phrases: &[String]) -> (bool, String) {
    let pre = transcript
        .replace("हिमिको", "hey miko")
        .replace("हमी को", "hey miko")
        .replace("हे मीको", "hey miko")
        .replace("हे मिको", "hey miko");
    let norm = normalize_phrase(&pre);
    let phonetic = norm
        .replace("hemi ko", "hey miko")
        .replace("hemiko", "hey miko")
        .replace("himiko", "hey miko")
        .replace("hi miko", "hey miko")
        .replace("high miko", "hey miko")
        .replace("i miko", "hey miko")
        .replace("hay miko", "hey miko")
        .replace("a miko", "hey miko")
        .replace("meeko", "miko")
        .replace("mico", "miko")
        .replace("mikko", "miko")
        .replace("mika", "miko");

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
    (false, String::new())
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
    stop_flag: Arc<AtomicBool>,
}

impl VoiceEngine {
    pub fn new() -> Self {
        Self {
            in_conversation: Arc::new(AtomicBool::new(false)),
            is_speaking: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::new(AtomicBool::new(false)),
        }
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
        self.is_speaking.store(true, Ordering::SeqCst);
        self.stop_flag.store(false, Ordering::SeqCst);

        let chosen_voice = pick_tts_voice(&clean, &cfg.tts_voice, &cfg.language);
        let played_edge = self.play_edge_tts(&clean, &chosen_voice);

        if !played_edge && !self.stop_flag.load(Ordering::SeqCst) {
            // Initialize SAPI/WinRT TTS on the current worker thread so Windows COM works reliably
            if let Ok(mut engine) = tts::Tts::default() {
                let _ = engine.speak(&clean, true);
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
            }
        }
        self.is_speaking.store(false, Ordering::SeqCst);
    }

    fn play_edge_tts(&self, text: &str, voice_short_name: &str) -> bool {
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
        let mut synth_audio = None;
        for _attempt in 0..2 {
            if self.stop_flag.load(Ordering::SeqCst) || crate::hands::is_escape_pressed() {
                self.stop_flag.store(true, Ordering::SeqCst);
                return false;
            }
            if let Ok(mut client) = connect() {
                if let Ok(audio) = client.synthesize(&ssml_text, &config) {
                    synth_audio = Some(audio);
                    break;
                }
            }
        }
        let Some(audio) = synth_audio else {
            return false;
        };
        let Ok((_stream, handle)) = rodio::OutputStream::try_default() else {
            return false;
        };
        let Ok(sink) = rodio::Sink::try_new(&handle) else {
            return false;
        };
        let Ok(decoder) = rodio::Decoder::new(std::io::Cursor::new(audio.audio_bytes)) else {
            return false;
        };
        sink.append(decoder);
        while !sink.empty() {
            if self.stop_flag.load(Ordering::SeqCst) || crate::hands::is_escape_pressed() {
                self.stop_flag.store(true, Ordering::SeqCst);
                sink.stop();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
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

    pub fn listen_utterance(&self, max_wait_secs: u64, threshold_cfg: i32) -> Vec<i16> {
        let host = cpal::default_host();
        let Some(dev) = host.default_input_device() else {
            std::thread::sleep(Duration::from_secs(1));
            return vec![];
        };
        let Ok(config) = dev.default_input_config() else {
            return vec![];
        };
        let in_rate = config.sample_rate().0;
        let channels = config.channels() as usize;

        let buffer: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::new()));
        let buf_clone = buffer.clone();
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(
                &config.into(),
                move |data: &[f32], _| {
                    if let Ok(mut b) = buf_clone.lock() {
                        for frame in data.chunks(channels) {
                            b.push((frame[0].clamp(-1.0, 1.0) * 32767.0) as i16);
                        }
                    }
                },
                |_| {},
                None,
            ),
            cpal::SampleFormat::I16 => dev.build_input_stream(
                &config.into(),
                move |data: &[i16], _| {
                    if let Ok(mut b) = buf_clone.lock() {
                        for frame in data.chunks(channels) {
                            b.push(frame[0]);
                        }
                    }
                },
                |_| {},
                None,
            ),
            _ => return vec![],
        };
        let Ok(stream) = stream else {
            return vec![];
        };
        if stream.play().is_err() {
            return vec![];
        }

        let mut pre_roll: VecDeque<Vec<i16>> = VecDeque::with_capacity(5);
        let mut voiced: Vec<i16> = Vec::new();
        let mut speech_started = false;
        let mut silent_blocks = 0;
        let mut warmup_blocks = 0;
        let mut noise_floor = 0.0_f32;
        let min_floor = if threshold_cfg > 0 {
            (threshold_cfg as f32 * 0.5).clamp(45.0, 120.0)
        } else {
            55.0
        };
        let start = Instant::now();

        while start.elapsed() < Duration::from_secs(max_wait_secs) {
            if self.is_speaking.load(Ordering::SeqCst) {
                return vec![];
            }
            std::thread::sleep(Duration::from_millis(100));
            let chunk: Vec<i16> = {
                let Ok(mut b) = buffer.lock() else { continue };
                std::mem::take(&mut *b)
            };
            if chunk.is_empty() {
                continue;
            }
            let resampled = resample_to_16k(&chunk, in_rate);
            let rms = compute_rms(&resampled);
            if !speech_started {
                if pre_roll.len() == 5 {
                    pre_roll.pop_front();
                }
                pre_roll.push_back(resampled);
                if warmup_blocks == 0 {
                    noise_floor = rms;
                } else {
                    noise_floor = 0.8 * noise_floor + 0.2 * rms;
                }
                warmup_blocks += 1;
                if warmup_blocks < 2 {
                    continue;
                }
                let dyn_thresh = (noise_floor * 2.0 + 20.0).max(min_floor);
                if rms >= dyn_thresh {
                    speech_started = true;
                    for p in pre_roll.drain(..) {
                        voiced.extend_from_slice(&p);
                    }
                }
            } else {
                voiced.extend_from_slice(&resampled);
                let silence_thresh = (noise_floor * 1.45 + 12.0).max(40.0);
                if rms < silence_thresh {
                    silent_blocks += 1;
                } else {
                    silent_blocks = 0;
                }
                if silent_blocks >= 6 || voiced.len() >= 16000 * 8 {
                    break;
                }
            }
        }
        drop(stream);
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
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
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
