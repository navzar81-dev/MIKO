use crate::config::{LLMConfig, PrivacyConfig, VoiceConfig};
use crate::hands;
use crate::llm::{sanitize_gemini_schema, ModelOption, ToolExec};
use crate::voice::VoiceEngine;
use base64::Engine;
use image::imageops::FilterType;
use reqwest::Client;
use serde_json::{json, Value};
use std::io::{Cursor, ErrorKind};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

pub const LIVE_WS_HOST: &str = "generativelanguage.googleapis.com";
pub const LIVE_WS_PATH: &str =
    "/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";

/// Prevents Gemini Live from looping on repeated or oscillating tool calls within a single user turn.
pub struct LiveLoopGuard {
    turn_steps: usize,
    recent_sigs: Vec<String>,
    browser_clicks: usize,
}

impl LiveLoopGuard {
    pub fn new() -> Self {
        Self {
            turn_steps: 0,
            recent_sigs: Vec::new(),
            browser_clicks: 0,
        }
    }

    pub fn reset(&mut self) {
        self.turn_steps = 0;
        self.recent_sigs.clear();
        self.browser_clicks = 0;
    }

    pub fn check_and_record(&mut self, name: &str, args: &Value) -> Option<String> {
        self.turn_steps = self.turn_steps.saturating_add(1);
        if self.turn_steps > 12 {
            return Some(
                "[LOOP_STOPPED] Reached maximum 12 tool steps for this turn. Stop calling tools and tell the user concisely where you are stuck."
                    .to_string(),
            );
        }
        if name == "browser_click" {
            self.browser_clicks = self.browser_clicks.saturating_add(1);
            if self.browser_clicks >= 6 {
                return Some(
                    "[LOOP_STOPPED] Too many manual browser_click calls in one turn. Stop clicking and delegate the goal to `browser_task(goal, url, visible)` or tell the user where you are stuck."
                        .to_string(),
                );
            }
        }
        let sig = format!("{}|{}", name, args);
        self.recent_sigs.push(sig);
        let n = self.recent_sigs.len();
        if n >= 3
            && self.recent_sigs[n - 1] == self.recent_sigs[n - 2]
            && self.recent_sigs[n - 2] == self.recent_sigs[n - 3]
        {
            return Some(format!(
                "[LOOP_STOPPED] Repeated '{}' 3 times with identical arguments. Stop calling tools and inform the user.",
                name
            ));
        }
        if n >= 4
            && self.recent_sigs[n - 1] == self.recent_sigs[n - 3]
            && self.recent_sigs[n - 2] == self.recent_sigs[n - 4]
        {
            return Some(
                "[LOOP_STOPPED] Detected a 2-step repeating tool loop. Stop calling tools and tell the user where you are stuck."
                    .to_string(),
            );
        }
        if n >= 6
            && self.recent_sigs[n - 1] == self.recent_sigs[n - 4]
            && self.recent_sigs[n - 2] == self.recent_sigs[n - 5]
            && self.recent_sigs[n - 3] == self.recent_sigs[n - 6]
        {
            return Some(
                "[LOOP_STOPPED] Detected a 3-step repeating tool loop. Stop calling tools and tell the user where you are stuck."
                    .to_string(),
            );
        }
        None
    }
}

pub fn resolve_live_api_key(voice_cfg: &VoiceConfig, llm_cfg: &LLMConfig) -> Option<String> {
    let explicit = voice_cfg.gemini_live_api_key.trim();
    if !explicit.is_empty() {
        return Some(explicit.to_string());
    }
    if llm_cfg.provider.trim().eq_ignore_ascii_case("gemini") && !llm_cfg.api_key.trim().is_empty()
    {
        return Some(llm_cfg.api_key.trim().to_string());
    }
    if let Ok(env_key) = std::env::var("GEMINI_API_KEY") {
        let k = env_key.trim().to_string();
        if !k.is_empty() {
            return Some(k);
        }
    }
    None
}

pub fn curated_live_models() -> Vec<ModelOption> {
    vec![
        ModelOption {
            id: "gemini-3.1-flash-live-preview".to_string(),
            label: "gemini-3.1-flash-live-preview (Recommended)".to_string(),
            group: None,
        },
        ModelOption {
            id: "gemini-2.5-flash-native-audio-preview-12-2025".to_string(),
            label: "gemini-2.5-flash-native-audio-preview-12-2025".to_string(),
            group: None,
        },
        ModelOption {
            id: "gemini-live-2.5-flash-native-audio".to_string(),
            label: "gemini-live-2.5-flash-native-audio".to_string(),
            group: None,
        },
    ]
}

fn live_model_rank(id: &str) -> i32 {
    let low = id.to_ascii_lowercase();
    if low == "gemini-3.1-flash-live-preview" {
        0
    } else if low.contains("gemini-4") && low.contains("live") && !low.contains("translate") {
        1
    } else if low.contains("gemini-3") && low.contains("live") && !low.contains("translate") {
        2
    } else if low.contains("native-audio") && !low.contains("translate") {
        3
    } else if low.contains("live") && !low.contains("translate") {
        4
    } else {
        8
    }
}

pub fn parse_gemini_live_models(raw_json: &Value) -> Vec<ModelOption> {
    let Some(arr) = raw_json["models"].as_array() else {
        return Vec::new();
    };
    let mut out: Vec<ModelOption> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for m in arr {
        let Some(full_name) = m["name"].as_str() else {
            continue;
        };
        let methods = m["supportedGenerationMethods"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let supports_bidi = methods.iter().any(|v| {
            v.as_str()
                .map(|s| s.eq_ignore_ascii_case("bidiGenerateContent"))
                .unwrap_or(false)
        });
        if !supports_bidi {
            continue;
        }
        let id = full_name.strip_prefix("models/").unwrap_or(full_name).trim();
        if id.is_empty() || !seen.insert(id.to_string()) {
            continue;
        }
        let low = id.to_ascii_lowercase();
        let display = m["displayName"].as_str().unwrap_or("").trim();
        let label = if low == "gemini-3.1-flash-live-preview" {
            format!("{} (Recommended)", id)
        } else if !display.is_empty() && !display.eq_ignore_ascii_case(id) {
            format!("{} — {}", id, display)
        } else {
            id.to_string()
        };
        out.push(ModelOption {
            id: id.to_string(),
            label,
            group: None,
        });
    }
    out.sort_by(|a, b| {
        live_model_rank(&a.id)
            .cmp(&live_model_rank(&b.id))
            .then_with(|| b.id.cmp(&a.id))
    });
    out
}

pub async fn list_gemini_live_models(api_key: &str) -> Result<Vec<ModelOption>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Ok(curated_live_models());
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| Client::new());
    let url = format!(
        "https://{}/v1beta/models?pageSize=200&key={}",
        LIVE_WS_HOST, key
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Gemini HTTP {}: {}", code, body.chars().take(180).collect::<String>()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let parsed = parse_gemini_live_models(&val);
    if parsed.is_empty() {
        Ok(curated_live_models())
    } else {
        Ok(parsed)
    }
}

pub fn i16_to_pcm16_le_bytes(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

pub fn pcm16_le_bytes_to_i16(bytes: &[u8]) -> Vec<i16> {
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        out.push(i16::from_le_bytes([chunk[0], chunk[1]]));
    }
    out
}

pub fn build_live_setup_json(
    model: &str,
    voice_name: &str,
    system_instruction: &str,
    tool_schemas: &[Value],
) -> Value {
    let clean_model = model.trim();
    let full_model = if clean_model.is_empty() {
        "models/gemini-3.1-flash-live-preview".to_string()
    } else if clean_model.starts_with("models/") {
        clean_model.to_string()
    } else {
        format!("models/{}", clean_model)
    };
    let voice = if voice_name.trim().is_empty() {
        "Aoede"
    } else {
        voice_name.trim()
    };

    let mut setup = serde_json::Map::new();
    setup.insert("model".to_string(), json!(full_model));
    setup.insert(
        "generationConfig".to_string(),
        json!({
            "responseModalities": ["AUDIO"],
            "speechConfig": {
                "voiceConfig": {
                    "prebuiltVoiceConfig": {
                        "voiceName": voice
                    }
                }
            }
        }),
    );
    if !system_instruction.trim().is_empty() {
        setup.insert(
            "systemInstruction".to_string(),
            json!({
                "parts": [{ "text": system_instruction }]
            }),
        );
    }
    if !tool_schemas.is_empty() {
        let decls: Vec<Value> = tool_schemas
            .iter()
            .filter_map(|s| {
                let name = s["name"].as_str()?;
                let desc = s["description"].as_str().unwrap_or("");
                let params = sanitize_gemini_schema(&s["parameters"]);
                Some(json!({
                    "name": name,
                    "description": desc,
                    "parameters": params
                }))
            })
            .collect();
        if !decls.is_empty() {
            setup.insert("tools".to_string(), json!([{ "functionDeclarations": decls }]));
        }
    }
    setup.insert("inputAudioTranscription".to_string(), json!({}));
    setup.insert("outputAudioTranscription".to_string(), json!({}));
    setup.insert(
        "realtimeInputConfig".to_string(),
        json!({
            "automaticActivityDetection": {
                "disabled": false,
                "startOfSpeechSensitivity": "START_SENSITIVITY_HIGH",
                "endOfSpeechSensitivity": "END_SENSITIVITY_HIGH",
                "prefixPaddingMs": 120,
                "silenceDurationMs": 450
            }
        }),
    );

    json!({ "setup": Value::Object(setup) })
}

pub fn build_realtime_audio_json(pcm_16k: &[i16]) -> String {
    let raw = i16_to_pcm16_le_bytes(pcm_16k);
    let b64 = base64::engine::general_purpose::STANDARD.encode(raw);
    json!({
        "realtimeInput": {
            "audio": {
                "data": b64,
                "mimeType": "audio/pcm;rate=16000"
            }
        }
    })
    .to_string()
}

pub fn build_realtime_image_json(jpeg_b64: &str) -> String {
    json!({
        "realtimeInput": {
            "video": {
                "data": jpeg_b64,
                "mimeType": "image/jpeg"
            }
        }
    })
    .to_string()
}

fn encode_live_vision_jpeg(rgb: &image::RgbImage, max_w: u32) -> Result<String, String> {
    let (w, h) = rgb.dimensions();
    let resized = if w > max_w {
        let nh = ((h as f32) * (max_w as f32 / w as f32)).round().max(1.0) as u32;
        image::imageops::resize(rgb, max_w, nh, FilterType::Triangle)
    } else {
        rgb.clone()
    };
    let mut buf = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut buf), 76);
    enc.encode_image(&image::DynamicImage::ImageRgb8(resized))
        .map_err(|e| format!("Live vision JPEG encode error: {}", e))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(buf))
}

fn downsample_luma_thumb(rgb: &image::RgbImage) -> Vec<u8> {
    let small = image::imageops::resize(rgb, 96, 54, FilterType::Nearest);
    small
        .pixels()
        .map(|p| ((p[0] as u32 * 3 + p[1] as u32 * 6 + p[2] as u32) / 10) as u8)
        .collect()
}

fn thumb_diff_percent(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 100.0;
    }
    let changed = a
        .iter()
        .zip(b.iter())
        .filter(|(&x, &y)| x.abs_diff(y) > 14)
        .count();
    (changed as f32) * 100.0 / (a.len() as f32)
}

pub fn build_realtime_text_json(text: &str) -> String {
    json!({
        "realtimeInput": {
            "text": text
        }
    })
    .to_string()
}

pub fn build_realtime_audio_end_json() -> String {
    json!({
        "realtimeInput": {
            "audioStreamEnd": true
        }
    })
    .to_string()
}

pub fn build_tool_response_json(responses: &[(String, String, String)]) -> String {
    let arr: Vec<Value> = responses
        .iter()
        .map(|(id, name, result)| {
            json!({
                "id": id,
                "name": name,
                "response": { "result": result }
            })
        })
        .collect();
    json!({
        "toolResponse": {
            "functionResponses": arr
        }
    })
    .to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Default, Clone)]
pub struct LiveServerEvent {
    pub setup_complete: bool,
    pub audio_chunks_24k: Vec<Vec<i16>>,
    pub input_transcript: Option<String>,
    pub output_transcript: Option<String>,
    pub interrupted: bool,
    pub turn_complete: bool,
    pub tool_calls: Vec<LiveToolCall>,
    pub go_away: bool,
}

/// Parses a Gemini Live BidiGenerateContent server JSON frame, processing ALL content parts simultaneously.
pub fn parse_live_server_event(raw: &str) -> LiveServerEvent {
    let mut ev = LiveServerEvent::default();
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return ev;
    };

    if val.get("setupComplete").is_some() {
        ev.setup_complete = true;
    }
    if val.get("goAway").is_some() {
        ev.go_away = true;
    }

    if let Some(sc) = val.get("serverContent") {
        if sc["interrupted"].as_bool().unwrap_or(false) {
            ev.interrupted = true;
        }
        if sc["turnComplete"].as_bool().unwrap_or(false) {
            ev.turn_complete = true;
        }
        if let Some(it) = sc.pointer("/inputTranscription/text").and_then(|v| v.as_str()) {
            if !it.is_empty() {
                ev.input_transcript = Some(it.to_string());
            }
        }
        if let Some(ot) = sc.pointer("/outputTranscription/text").and_then(|v| v.as_str()) {
            if !ot.is_empty() {
                ev.output_transcript = Some(ot.to_string());
            }
        }
        if let Some(parts) = sc.pointer("/modelTurn/parts").and_then(|v| v.as_array()) {
            for part in parts {
                if let Some(inline) = part.get("inlineData") {
                    if let Some(b64) = inline["data"].as_str() {
                        let mime = inline["mimeType"].as_str().unwrap_or("audio/pcm");
                        if mime.to_ascii_lowercase().starts_with("audio/pcm") || mime.is_empty() {
                            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                                let samples = pcm16_le_bytes_to_i16(&bytes);
                                if !samples.is_empty() {
                                    ev.audio_chunks_24k.push(samples);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(fcs) = val.pointer("/toolCall/functionCalls").and_then(|v| v.as_array()) {
        for fc in fcs {
            let name = fc["name"].as_str().unwrap_or("").trim().to_string();
            if name.is_empty() {
                continue;
            }
            let id = fc["id"].as_str().unwrap_or("").to_string();
            let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
            ev.tool_calls.push(LiveToolCall { id, name, args });
        }
    }

    ev
}

fn connect_tcp_ipv4_first(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    let mut addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS resolution failed for {}: {}", host, e))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("No IP addresses resolved for {}", host));
    }
    addrs.sort_by_key(|a| if a.is_ipv4() { 0 } else { 1 });

    let mut last_err = String::new();
    for addr in addrs.into_iter().take(4) {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
                return Ok(stream);
            }
            Err(e) => {
                last_err = format!("{} ({})", e, addr);
            }
        }
    }
    Err(format!("TCP connect failed: {}", last_err))
}

fn set_ws_nonblocking(ws: &WebSocket<MaybeTlsStream<TcpStream>>, nonblocking: bool) {
    match ws.get_ref() {
        MaybeTlsStream::Rustls(s) => {
            let _ = s.sock.set_nonblocking(nonblocking);
        }
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_nonblocking(nonblocking);
        }
        _ => {}
    }
}

fn build_rustls_connector() -> tungstenite::Connector {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let cfg = rustls::ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();
    tungstenite::Connector::Rustls(Arc::new(cfg))
}

fn connect_live_ws(api_key: &str) -> Result<WebSocket<MaybeTlsStream<TcpStream>>, String> {
    let tcp = connect_tcp_ipv4_first(LIVE_WS_HOST, 443, Duration::from_secs(6))?;
    let uri = format!("wss://{}{}?key={}", LIVE_WS_HOST, LIVE_WS_PATH, api_key.trim());
    let (ws, _resp) =
        tungstenite::client_tls_with_config(uri, tcp, None, Some(build_rustls_connector()))
            .map_err(|e| format!("Gemini Live WebSocket handshake failed: {}", e))?;
    set_ws_nonblocking(&ws, true);
    Ok(ws)
}

fn ws_send_text_nonblocking(
    ws: &mut WebSocket<MaybeTlsStream<TcpStream>>,
    text: String,
) -> Result<(), String> {
    match ws.send(Message::Text(text.into())) {
        Ok(()) => Ok(()),
        Err(tungstenite::Error::Io(e))
            if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            // Flush retry briefly
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(250) {
                match ws.flush() {
                    Ok(()) => return Ok(()),
                    Err(tungstenite::Error::Io(e2))
                        if matches!(e2.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                    {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e2) => return Err(format!("WebSocket flush failed: {}", e2)),
                }
            }
            Ok(())
        }
        Err(e) => Err(format!("WebSocket send failed: {}", e)),
    }
}

fn wait_for_setup_complete(
    ws: &mut WebSocket<MaybeTlsStream<TcpStream>>,
    timeout: Duration,
) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        match ws.read() {
            Ok(Message::Text(txt)) => {
                let ev = parse_live_server_event(txt.as_str());
                if ev.setup_complete {
                    return Ok(());
                }
            }
            Ok(Message::Binary(bin)) => {
                if let Ok(txt) = std::str::from_utf8(&bin) {
                    let ev = parse_live_server_event(txt);
                    if ev.setup_complete {
                        return Ok(());
                    }
                }
            }
            Ok(Message::Ping(p)) => {
                let _ = ws.send(Message::Pong(p));
            }
            Ok(Message::Close(cf)) => {
                let reason = cf
                    .map(|c| format!("code={} reason={}", c.code, c.reason))
                    .unwrap_or_else(|| "closed".to_string());
                return Err(format!("Gemini Live closed during setup ({})", reason));
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(e) => return Err(format!("Gemini Live setup read error: {}", e)),
        }
    }
    Err("Timed out waiting for Gemini Live setupComplete (8s).".to_string())
}

pub async fn test_live_connection(
    api_key: &str,
    model: &str,
    voice_name: &str,
) -> Result<u64, String> {
    let key = api_key.trim().to_string();
    if key.is_empty() {
        return Err("Enter a Gemini API key first.".to_string());
    }
    let mdl = model.trim().to_string();
    let voice = voice_name.trim().to_string();
    tokio::task::spawn_blocking(move || {
        let t0 = Instant::now();
        let mut ws = connect_live_ws(&key)?;
        let setup = build_live_setup_json(
            &mdl,
            &voice,
            "You are MIKO, a concise desktop voice companion.",
            &[],
        );
        ws_send_text_nonblocking(&mut ws, setup.to_string())?;
        wait_for_setup_complete(&mut ws, Duration::from_secs(8))?;
        let _ = ws.close(None);
        Ok(t0.elapsed().as_millis() as u64)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

pub const ECHO_TAIL_HOLD_MS: u64 = 750;
pub const MODEL_TURN_STALE_MS: u64 = 4000;
pub const BARGE_IN_SUPPRESS_OLD_TURN_MS: u64 = 2200;
pub const AUDIO_PREBUFFER_SAMPLES: usize = 2880; // ~120ms @ 24kHz
pub const AUDIO_PREBUFFER_MAX_WAIT_MS: u64 = 140;

/// Half-duplex acoustic echo gate for laptop speakers.
/// Blocks mic PCM forwarding while Gemini is mid-turn (even across transient network jitter),
/// while `rodio::Sink` is playing, and for a 750ms acoustic echo-tail hold afterward,
/// then signals a one-shot mic ring flush before reopening the mic.
/// When voice barge-in triggers, `suppress_old_turn_until` drops stale in-flight audio packets
/// from the interrupted turn so MIKO stays silent and never re-locks the mic over the user.
#[derive(Debug, Clone)]
pub struct EchoGate {
    echo_guard: bool,
    model_turn_active: bool,
    last_model_activity: Option<Instant>,
    hold_until: Option<Instant>,
    needs_mic_flush: bool,
    suppress_old_turn_until: Option<Instant>,
}

impl EchoGate {
    pub fn new(echo_guard: bool) -> Self {
        Self {
            echo_guard,
            model_turn_active: false,
            last_model_activity: None,
            hold_until: None,
            needs_mic_flush: false,
            suppress_old_turn_until: None,
        }
    }

    pub fn is_model_turn_active(&self) -> bool {
        self.model_turn_active
    }

    pub fn on_model_output(&mut self, now: Instant) {
        self.model_turn_active = true;
        self.last_model_activity = Some(now);
        if self.echo_guard {
            self.hold_until = Some(now + Duration::from_millis(ECHO_TAIL_HOLD_MS));
            self.needs_mic_flush = true;
        }
    }

    pub fn on_model_turn_end(&mut self, now: Instant) {
        self.model_turn_active = false;
        self.suppress_old_turn_until = None;
        if self.echo_guard {
            self.hold_until = Some(now + Duration::from_millis(ECHO_TAIL_HOLD_MS));
            self.needs_mic_flush = true;
        }
    }

    pub fn on_user_abort(&mut self, now: Instant) {
        self.model_turn_active = false;
        self.suppress_old_turn_until = Some(now + Duration::from_millis(BARGE_IN_SUPPRESS_OLD_TURN_MS));
        if self.echo_guard {
            self.hold_until = Some(now + Duration::from_millis(350));
            self.needs_mic_flush = true;
        }
    }

    /// Immediately opens the mic gate when echo-aware voice barge-in detects the user speaking over MIKO,
    /// and suppresses stale in-flight audio chunks from the old server turn until server ack / new turn.
    pub fn on_barge_in(&mut self, now: Instant) {
        self.model_turn_active = false;
        self.hold_until = None;
        self.needs_mic_flush = false;
        self.suppress_old_turn_until = Some(now + Duration::from_millis(BARGE_IN_SUPPRESS_OLD_TURN_MS));
    }

    /// Clears old-turn audio suppression once the server confirms `interrupted`, `turn_complete`,
    /// `input_transcript`, or a new `tool_call`.
    pub fn clear_old_turn_suppression(&mut self) {
        self.suppress_old_turn_until = None;
    }

    /// Returns true while stale in-flight audio chunks from the interrupted old turn must be discarded.
    pub fn is_suppressing_old_turn(&mut self, now: Instant) -> bool {
        if let Some(until) = self.suppress_old_turn_until {
            if now < until {
                return true;
            }
            self.suppress_old_turn_until = None;
        }
        false
    }

    /// Returns `(mic_blocked, should_flush_mic)`.
    pub fn poll_mic_gate(&mut self, sink_playing: bool, now: Instant) -> (bool, bool) {
        if !self.echo_guard {
            return (false, false);
        }
        if self.model_turn_active && !sink_playing {
            if self
                .last_model_activity
                .map(|t| now.saturating_duration_since(t) >= Duration::from_millis(MODEL_TURN_STALE_MS))
                .unwrap_or(false)
            {
                self.model_turn_active = false;
            }
        }
        if self.model_turn_active || sink_playing {
            self.hold_until = Some(now + Duration::from_millis(ECHO_TAIL_HOLD_MS));
            self.needs_mic_flush = true;
            return (true, false);
        }
        if let Some(until) = self.hold_until {
            if now < until {
                return (true, false);
            }
            self.hold_until = None;
            let flush = std::mem::take(&mut self.needs_mic_flush);
            return (false, flush);
        }
        (false, false)
    }
}

/// Smooths initial 24kHz Gemini Live playback startup by pre-buffering ~120ms when the sink is empty,
/// eliminating choppy micro-underruns while passing chunks through immediately once playing.
#[derive(Debug, Default)]
pub struct AudioJitterBuffer {
    buf: Vec<i16>,
    first_pushed_at: Option<Instant>,
}

impl AudioJitterBuffer {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(AUDIO_PREBUFFER_SAMPLES * 2),
            first_pushed_at: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn push(&mut self, samples: Vec<i16>, sink_empty: bool, now: Instant) -> Option<Vec<i16>> {
        if samples.is_empty() {
            return None;
        }
        if !sink_empty && self.buf.is_empty() {
            return Some(samples);
        }
        if self.first_pushed_at.is_none() {
            self.first_pushed_at = Some(now);
        }
        self.buf.extend_from_slice(&samples);
        if !sink_empty || self.buf.len() >= AUDIO_PREBUFFER_SAMPLES {
            self.flush()
        } else {
            None
        }
    }

    pub fn poll_timeout(&mut self, now: Instant) -> Option<Vec<i16>> {
        if self.buf.is_empty() {
            return None;
        }
        if self
            .first_pushed_at
            .map(|t| now.saturating_duration_since(t) >= Duration::from_millis(AUDIO_PREBUFFER_MAX_WAIT_MS))
            .unwrap_or(false)
        {
            self.flush()
        } else {
            None
        }
    }

    pub fn flush(&mut self) -> Option<Vec<i16>> {
        self.first_pushed_at = None;
        if self.buf.is_empty() {
            None
        } else {
            Some(std::mem::take(&mut self.buf))
        }
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.first_pushed_at = None;
    }
}

pub const LIVE_VAD_FRAME_SAMPLES: usize = 512; // 32ms @ 16kHz (exact Silero VAD frame size)
pub const LIVE_PREROLL_FRAMES: usize = 10; // ~320ms pre-roll so first consonants are never clipped
pub const LIVE_HANGOVER_QUIET_FRAMES: usize = 22; // ~704ms natural pause tolerance in quiet room
pub const LIVE_HANGOVER_MUSIC_FRAMES: usize = 17; // ~544ms snappy turn-end over loud speaker music

/// Real-time Silero VAD + WASAPI speaker-loopback-aware speech gate for Gemini Live.
/// Passes human speech (with 320ms pre-roll) cleanly while replacing non-speech music/noise
/// with pure digital silence so Gemini Live's server-side VAD always sees crisp silence boundaries
/// and immediately triggers End-of-Speech even when YouTube Music is blasting from laptop speakers.
#[derive(Debug, Clone)]
pub struct LiveSpeechGate {
    gate_open: bool,
    hangover_left: usize,
    bg_rms: f32,
    preroll: std::collections::VecDeque<Vec<i16>>,
    open_frames: usize,
}

impl LiveSpeechGate {
    pub fn new() -> Self {
        Self {
            gate_open: false,
            hangover_left: 0,
            bg_rms: 120.0,
            preroll: std::collections::VecDeque::with_capacity(LIVE_PREROLL_FRAMES + 1),
            open_frames: 0,
        }
    }

    pub fn reset(&mut self) {
        self.gate_open = false;
        self.hangover_left = 0;
        self.preroll.clear();
        self.open_frames = 0;
    }

    /// Processes a 512-sample (32ms @ 16kHz) mic frame alongside its Silero `vad_prob` and live WASAPI `speaker_rms`.
    /// Returns `(pcm_to_stream, speech_active)`.
    pub fn process_frame(
        &mut self,
        frame_512: &[i16],
        vad_prob: f32,
        speaker_rms: f32,
    ) -> (Vec<i16>, bool) {
        let frame_rms = pcm_rms(frame_512);
        let music_active = speaker_rms >= 200.0 || self.bg_rms >= 350.0;

        let is_speech = if !music_active {
            if self.gate_open {
                vad_prob >= 0.22
            } else {
                vad_prob >= 0.30
            }
        } else {
            let floor = self.bg_rms.max(250.0);
            if self.gate_open {
                (vad_prob >= 0.30 && frame_rms >= floor * 1.04) || vad_prob >= 0.62
            } else {
                (vad_prob >= 0.44 && frame_rms >= (floor * 1.18).max(420.0)) || vad_prob >= 0.72
            }
        };

        if is_speech {
            let mut out = Vec::with_capacity(
                if !self.gate_open {
                    self.preroll.len() * frame_512.len() + frame_512.len()
                } else {
                    frame_512.len()
                },
            );
            if !self.gate_open {
                while let Some(pre) = self.preroll.pop_front() {
                    out.extend_from_slice(&pre);
                }
                self.gate_open = true;
                self.open_frames = 0;
            }
            self.hangover_left = if music_active {
                LIVE_HANGOVER_MUSIC_FRAMES
            } else {
                LIVE_HANGOVER_QUIET_FRAMES
            };
            self.open_frames += 1;
            out.extend_from_slice(frame_512);
            return (out, true);
        }

        if self.gate_open && self.hangover_left > 0 {
            self.hangover_left -= 1;
            self.open_frames += 1;
            return (frame_512.to_vec(), true);
        }

        self.gate_open = false;
        self.open_frames = 0;
        self.bg_rms = (self.bg_rms * 0.90 + frame_rms * 0.10).clamp(60.0, 5000.0);
        if self.preroll.len() >= LIVE_PREROLL_FRAMES {
            self.preroll.pop_front();
        }
        self.preroll.push_back(frame_512.to_vec());
        (vec![0i16; frame_512.len()], false)
    }
}

pub const LIVE_BARGE_IN_FRAMES: usize = 4; // ~128ms sustained human voice above acoustic echo floor
pub const LIVE_BARGE_IN_PREROLL_FRAMES: usize = 8; // ~256ms pre-roll preserved when interrupting
pub const LIVE_BARGE_IN_GRACE_MS: u64 = 260; // calibrate real mic-side acoustic echo floor during first 260ms

/// Self-calibrating echo-aware voice barge-in detector for Gemini Live on laptop speakers.
/// Learns the actual mic-side acoustic echo floor during MIKO's playback (immune to raw digital WASAPI
/// loopback scaling differences and Windows hardware AEC), rejecting speaker bleed while triggering
/// immediate interruption when the user speaks at normal volume over MIKO.
#[derive(Debug, Clone)]
pub struct LiveBargeInDetector {
    consecutive_hits: usize,
    preroll: std::collections::VecDeque<Vec<i16>>,
    speaking_since: Option<Instant>,
    echo_mic_floor: f32,
    echo_samples: usize,
}

impl LiveBargeInDetector {
    pub fn new() -> Self {
        Self {
            consecutive_hits: 0,
            preroll: std::collections::VecDeque::with_capacity(LIVE_BARGE_IN_PREROLL_FRAMES + 1),
            speaking_since: None,
            echo_mic_floor: 220.0,
            echo_samples: 0,
        }
    }

    pub fn reset(&mut self) {
        self.consecutive_hits = 0;
        self.preroll.clear();
        self.speaking_since = None;
        self.echo_mic_floor = 220.0;
        self.echo_samples = 0;
    }

    pub fn echo_floor(&self) -> f32 {
        self.echo_mic_floor
    }

    /// Evaluates one 512-sample (32ms @ 16kHz) mic frame while MIKO is speaking.
    /// Returns `Some(preroll_and_current_pcm)` when real user barge-in is confirmed.
    pub fn process_frame(
        &mut self,
        frame_512: &[i16],
        vad_prob: Option<f32>,
        speaker_rms: f32,
        now: Instant,
    ) -> Option<Vec<i16>> {
        let started = *self.speaking_since.get_or_insert(now);
        if self.preroll.len() >= LIVE_BARGE_IN_PREROLL_FRAMES {
            self.preroll.pop_front();
        }
        self.preroll.push_back(frame_512.to_vec());

        let mic_rms = pcm_rms(frame_512);
        let in_grace = now.saturating_duration_since(started) < Duration::from_millis(LIVE_BARGE_IN_GRACE_MS);
        if in_grace {
            // Calibrate real mic-side speaker bleed during initial playback grace window
            if self.echo_samples == 0 {
                self.echo_mic_floor = mic_rms.clamp(80.0, 2600.0);
            } else {
                self.echo_mic_floor = (self.echo_mic_floor * 0.72 + mic_rms * 0.28).clamp(80.0, 2600.0);
            }
            self.echo_samples += 1;
            self.consecutive_hits = 0;
            return None;
        }

        let spk_playing = speaker_rms >= 80.0;
        let floor = self.echo_mic_floor.max(120.0);
        let is_user_voice = match vad_prob {
            Some(prob) => {
                if spk_playing {
                    // Compare against the calibrated mic-side acoustic echo floor (NOT raw digital loopback RMS!)
                    (prob >= 0.62 && mic_rms >= (floor * 1.65).max(380.0))
                        || (prob >= 0.48 && mic_rms >= (floor * 2.25).max(650.0))
                } else {
                    // Echo tail / quiet pause between words
                    prob >= 0.55 && mic_rms >= 260.0
                }
            }
            None => {
                if spk_playing {
                    mic_rms >= (floor * 2.10).max(560.0)
                } else {
                    mic_rms >= 420.0
                }
            }
        };

        if is_user_voice {
            self.consecutive_hits += 1;
            if self.consecutive_hits >= LIVE_BARGE_IN_FRAMES {
                let mut out = Vec::with_capacity(self.preroll.len() * frame_512.len());
                while let Some(f) = self.preroll.pop_front() {
                    out.extend_from_slice(&f);
                }
                self.consecutive_hits = 0;
                self.speaking_since = None;
                return Some(out);
            }
        } else {
            self.consecutive_hits = 0;
            // Slowly adapt echo floor downward/upward during steady non-interrupted speaker playback
            if spk_playing && mic_rms <= floor * 1.55 {
                self.echo_mic_floor = (self.echo_mic_floor * 0.90 + mic_rms * 0.10).clamp(80.0, 2600.0);
            }
        }
        None
    }
}

fn pcm_rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

pub enum LiveUiEvent {
    State(String),
    UserTranscript(String),
    ReplyChunk(String),
    ReplyFinal { user_prompt: String, reply: String },
    ToolCall { name: String, args: Value },
    Info { title: String, body: String },
}

pub struct LiveSessionParams {
    pub api_key: String,
    pub model: String,
    pub voice_name: String,
    pub echo_guard: bool,
    pub voice_barge_in: bool,
    pub local_vad_enabled: bool,
    pub live_vision_enabled: bool,
    pub mic_threshold: i32,
    pub system_instruction: String,
    pub tool_schemas: Vec<Value>,
    pub initial_text: String,
    pub voice: Arc<VoiceEngine>,
    pub abort_actions: Arc<AtomicBool>,
    pub rt_handle: tokio::runtime::Handle,
    pub exec_tool: ToolExec,
    pub on_ui_event: Arc<dyn Fn(LiveUiEvent) + Send + Sync>,
    pub privacy: Arc<Mutex<PrivacyConfig>>,
    pub overlay: Option<crate::overlay::OverlayContext>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveExitReason {
    UserStopped,
    IdleStandby,
    ServerClosed,
}

/// Runs a full-duplex Gemini Live voice session on a dedicated blocking thread until stopped or 45s idle.
pub fn run_live_session_blocking(params: LiveSessionParams) -> Result<LiveExitReason, String> {
    let mut ws = connect_live_ws(&params.api_key)?;
    let setup = build_live_setup_json(
        &params.model,
        &params.voice_name,
        &params.system_instruction,
        &params.tool_schemas,
    );
    ws_send_text_nonblocking(&mut ws, setup.to_string())?;
    wait_for_setup_complete(&mut ws, Duration::from_secs(8))?;

    let (_out_stream, out_handle) = rodio::OutputStream::try_default()
        .map_err(|e| format!("Audio output device unavailable: {}", e))?;
    let sink = rodio::Sink::try_new(&out_handle)
        .map_err(|e| format!("Audio sink creation failed: {}", e))?;

    params.voice.clear_mic_pcm();
    params.voice.is_speaking.store(false, Ordering::SeqCst);
    (params.on_ui_event)(LiveUiEvent::Info {
        title: "Gemini Live Connected".to_string(),
        body: format!(
            "Model: {} · Voice: {} · Echo Guard: {}",
            params.model,
            params.voice_name,
            if params.echo_guard { "Laptop Speakers" } else { "Headphones" }
        ),
    });
    (params.on_ui_event)(LiveUiEvent::State("listening".to_string()));

    if !params.initial_text.trim().is_empty() {
        let txt = params.initial_text.trim().to_string();
        let _ = ws_send_text_nonblocking(&mut ws, build_realtime_text_json(&txt));
    }

    let (tool_tx, tool_rx) = mpsc::channel::<Vec<(String, String, String)>>();
    let session_start = Instant::now();
    let last_activity_ms = Arc::new(AtomicU64::new(0));
    let vision_stop = Arc::new(AtomicBool::new(false));
    let vision_rx = if params.live_vision_enabled {
        if let Some(ref ov) = params.overlay {
            ov.manager
                .update_hud(&ov.app, None, None, None, Some(true), None, None);
        }
        let (vtx, vrx) = mpsc::sync_channel::<String>(1);
        let stop_c = vision_stop.clone();
        let act_ms_c = last_activity_ms.clone();
        let priv_c = params.privacy.clone();
        let ov_c = params.overlay.clone();
        let speaking_c = params.voice.is_speaking.clone();
        std::thread::spawn(move || {
            // Let initial voice greeting settle before streaming first video frame
            for _ in 0..20 {
                if stop_c.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let mut prev_thumb: Option<Vec<u8>> = None;
            while !stop_c.load(Ordering::SeqCst) {
                let elapsed_since_start = session_start.elapsed().as_millis() as u64;
                let last_act = act_ms_c.load(Ordering::Relaxed);
                // Pause screen capture while MIKO is speaking (saves WS bandwidth & prevents mid-reply interruptions)
                // or when quiet for > 15s (saves tokens & CPU)
                if !speaking_c.load(Ordering::SeqCst)
                    && elapsed_since_start.saturating_sub(last_act) <= 15_000
                {
                    let pcfg = priv_c.lock().map(|g| g.clone()).unwrap_or_default();
                    if let Ok(cap) = hands::capture_screen_with_privacy(&pcfg) {
                        if cap.held_reason.is_none() {
                            if let Some(ref ov) = ov_c {
                                let priv_rect = cap
                                    .private_app_rects_norm
                                    .first()
                                    .copied()
                                    .map(|r| (r, pcfg.private_app.clone()));
                                ov.manager.set_privacy_shields(
                                    &ov.app,
                                    cap.masked_password_rects_norm.clone(),
                                    priv_rect,
                                );
                            }
                            let thumb = downsample_luma_thumb(&cap.rgb);
                            let changed = prev_thumb
                                .as_ref()
                                .map(|p| thumb_diff_percent(p, &thumb) >= 1.5)
                                .unwrap_or(true);
                            if changed {
                                if let Ok(b64) = encode_live_vision_jpeg(&cap.rgb, 1280) {
                                    prev_thumb = Some(thumb);
                                    let _ = vtx.try_send(b64);
                                }
                            }
                        }
                    }
                }
                for _ in 0..12 {
                    if stop_c.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
        Some(vrx)
    } else {
        None
    };

    let mut pending_mic: Vec<i16> = Vec::with_capacity(3200);
    let mut cur_user_transcript = String::new();
    let mut last_user_prompt = params.initial_text.trim().to_string();
    let mut cur_ai_transcript = String::new();
    let mut was_speaking = false;
    let mut tool_in_flight = false;
    let mut last_activity = Instant::now();
    let idle_limit = Duration::from_secs(45);
    let mut exit_reason = LiveExitReason::UserStopped;
    let thresh = params.mic_threshold.clamp(60, 1200) as f32;
    let mut echo_gate = EchoGate::new(params.echo_guard);
    let mut jitter_buf = AudioJitterBuffer::new();
    let mut silero_vad = if params.local_vad_enabled {
        crate::vad_wake::SileroVad::load().ok()
    } else {
        None
    };
    let mut speech_gate = LiveSpeechGate::new();
    let mut barge_in = LiveBargeInDetector::new();
    let mut raw_vad_buf: Vec<i16> = Vec::with_capacity(2048);
    let loop_guard = Arc::new(Mutex::new(LiveLoopGuard::new()));

    while params.voice.in_conversation.load(Ordering::SeqCst) {
        let mut did_work = false;
        let now = Instant::now();

        // If user pressed Esc / Stop to interrupt current speech or action, stop playback
        // cleanly and KEEP continuous listening active (never kill in_conversation).
        if params.abort_actions.swap(false, Ordering::SeqCst) {
            sink.clear();
            sink.play();
            jitter_buf.clear();
            echo_gate.on_user_abort(now);
            barge_in.reset();
            params.voice.is_speaking.store(false, Ordering::SeqCst);
            was_speaking = false;
            (params.on_ui_event)(LiveUiEvent::State("listening".to_string()));
            last_activity = now;
            hands::reset_ai_control_session();
        }

        // 0. Flush jitter pre-buffer if its max wait elapsed (e.g. short reply)
        if let Some(samples) = jitter_buf.poll_timeout(now) {
            did_work = true;
            sink.append(rodio::buffer::SamplesBuffer::new(1, 24_000, samples));
        }

        // 1. Check audio playback state & half-duplex EchoGate
        let sink_playing = !sink.empty() || !jitter_buf.is_empty();
        let is_speaking_now = sink_playing || echo_gate.is_model_turn_active();
        if is_speaking_now != was_speaking {
            was_speaking = is_speaking_now;
            params.voice.is_speaking.store(is_speaking_now, Ordering::SeqCst);
            if is_speaking_now {
                (params.on_ui_event)(LiveUiEvent::State("speaking".to_string()));
            } else if !tool_in_flight {
                (params.on_ui_event)(LiveUiEvent::State("listening".to_string()));
            }
        }
        if is_speaking_now {
            last_activity = now;
            last_activity_ms.store(session_start.elapsed().as_millis() as u64, Ordering::Relaxed);
        }

        let (mut mic_blocked, should_flush_mic) = echo_gate.poll_mic_gate(sink_playing, now);
        if should_flush_mic {
            params.voice.clear_mic_pcm();
            pending_mic.clear();
            raw_vad_buf.clear();
            speech_gate.reset();
            barge_in.reset();
            if let Some(ref mut v) = silero_vad {
                v.reset();
            }
        }

        // 1b. Drain change-gated Live Vision JPEG frame (non-blocking, paused while speaking or running a tool)
        if let Some(ref vrx) = vision_rx {
            if !is_speaking_now && !mic_blocked && !tool_in_flight {
                if let Ok(jpeg_b64) = vrx.try_recv() {
                    did_work = true;
                    let _ = ws_send_text_nonblocking(&mut ws, build_realtime_image_json(&jpeg_b64));
                }
            }
        }

        // 2. Drain completed async tool responses and send back to Gemini Live
        while let Ok(tool_resps) = tool_rx.try_recv() {
            did_work = true;
            tool_in_flight = false;
            last_activity = Instant::now();
            if let Err(e) = ws_send_text_nonblocking(&mut ws, build_tool_response_json(&tool_resps)) {
                (params.on_ui_event)(LiveUiEvent::Info {
                    title: "Gemini Live Tool Send Error".to_string(),
                    body: e,
                });
                break;
            }
        }

        // 3. Stream 16kHz mic PCM chunks (80ms = 1280 samples per frame)
        let freshly_drained = params.voice.drain_mic_pcm(3200);
        let mut drained_consumed = false;
        if mic_blocked && params.voice_barge_in {
            // Echo-aware voice barge-in: block speaker echo while still detecting loud, sustained human speech
            // so the user can interrupt MIKO mid-sentence and re-task immediately.
            if !freshly_drained.is_empty() {
                raw_vad_buf.extend_from_slice(&freshly_drained);
                drained_consumed = true;
            }
            let spk_rms = params.voice.speaker_rms();
            while raw_vad_buf.len() >= LIVE_VAD_FRAME_SAMPLES {
                let frame: Vec<i16> = raw_vad_buf.drain(0..LIVE_VAD_FRAME_SAMPLES).collect();
                let frame_rms = pcm_rms(&frame);
                let prob = silero_vad.as_mut().map(|v| v.speech_prob(&frame));
                if let Some(interrupt_pcm) = barge_in.process_frame(&frame, prob, spk_rms, now) {
                    params.voice.log_diag(&format!(
                        "Gemini Live echo-aware voice barge-in triggered (mic_rms={:.0}, echo_floor={:.0}, spk_rms={:.0}, vad={:.2}) — interrupting playback.",
                        frame_rms,
                        barge_in.echo_floor(),
                        spk_rms,
                        prob.unwrap_or(-1.0)
                    ));
                    sink.clear();
                    sink.play();
                    jitter_buf.clear();
                    echo_gate.on_barge_in(now);
                    mic_blocked = false;
                    params.voice.is_speaking.store(false, Ordering::SeqCst);
                    was_speaking = false;
                    // Flush any partial AI transcript before switching turns so active memory stays intact
                    let partial_ai = cur_ai_transcript.trim().to_string();
                    cur_ai_transcript.clear();
                    if !partial_ai.is_empty() {
                        (params.on_ui_event)(LiveUiEvent::ReplyFinal {
                            user_prompt: last_user_prompt.clone(),
                            reply: partial_ai,
                        });
                    }
                    (params.on_ui_event)(LiveUiEvent::State("listening".to_string()));
                    last_activity = now;
                    last_activity_ms
                        .store(session_start.elapsed().as_millis() as u64, Ordering::Relaxed);
                    hands::reset_ai_control_session();
                    pending_mic.clear();
                    pending_mic.extend_from_slice(&interrupt_pcm);
                    speech_gate.reset();
                    break;
                }
            }
            if mic_blocked {
                pending_mic.clear();
                speech_gate.reset();
            }
        } else if mic_blocked {
            // Barge-in explicitly disabled: hard-mute mic forwarding during speech & 750ms echo tail
            pending_mic.clear();
            raw_vad_buf.clear();
            speech_gate.reset();
            barge_in.reset();
        }
        if !mic_blocked {
            barge_in.reset();
            if let Some(ref mut vad) = silero_vad {
                if !drained_consumed && !freshly_drained.is_empty() {
                    raw_vad_buf.extend_from_slice(&freshly_drained);
                }
                let spk_rms = params.voice.speaker_rms();
                while raw_vad_buf.len() >= LIVE_VAD_FRAME_SAMPLES {
                    let frame: Vec<i16> = raw_vad_buf.drain(0..LIVE_VAD_FRAME_SAMPLES).collect();
                    let prob = vad.speech_prob(&frame);
                    let (gated, speech_active) = speech_gate.process_frame(&frame, prob, spk_rms);
                    if speech_active {
                        last_activity = Instant::now();
                        last_activity_ms
                            .store(session_start.elapsed().as_millis() as u64, Ordering::Relaxed);
                    }
                    pending_mic.extend_from_slice(&gated);
                }
            } else if !drained_consumed && !freshly_drained.is_empty() {
                pending_mic.extend_from_slice(&freshly_drained);
            }
            while pending_mic.len() >= 1280 {
                let chunk: Vec<i16> = pending_mic.drain(0..1280).collect();
                did_work = true;
                if silero_vad.is_none() {
                    let rms = pcm_rms(&chunk);
                    if rms >= (thresh * 1.25).max(150.0) {
                        last_activity = Instant::now();
                        last_activity_ms.store(
                            session_start.elapsed().as_millis() as u64,
                            Ordering::Relaxed,
                        );
                    }
                }
                if let Err(e) = ws_send_text_nonblocking(&mut ws, build_realtime_audio_json(&chunk))
                {
                    params.voice.log_diag(&format!("Gemini Live audio send error: {}", e));
                    (params.on_ui_event)(LiveUiEvent::Info {
                        title: "Gemini Live Disconnected".to_string(),
                        body: e,
                    });
                    exit_reason = LiveExitReason::ServerClosed;
                    break;
                }
            }
        }

        // 4. Drain all incoming server events (non-blocking)
        let mut closed = false;
        loop {
            match ws.read() {
                Ok(Message::Text(txt)) => {
                    did_work = true;
                    let ev = parse_live_server_event(txt.as_str());
                    handle_server_event(
                        ev,
                        &sink,
                        &mut jitter_buf,
                        &mut echo_gate,
                        &params,
                        &tool_tx,
                        &loop_guard,
                        &mut cur_user_transcript,
                        &mut last_user_prompt,
                        &mut cur_ai_transcript,
                        &mut tool_in_flight,
                        &mut last_activity,
                        &mut closed,
                    );
                    if closed {
                        break;
                    }
                }
                Ok(Message::Binary(bin)) => {
                    did_work = true;
                    if let Ok(txt) = std::str::from_utf8(&bin) {
                        let ev = parse_live_server_event(txt);
                        handle_server_event(
                            ev,
                            &sink,
                            &mut jitter_buf,
                            &mut echo_gate,
                            &params,
                            &tool_tx,
                            &loop_guard,
                            &mut cur_user_transcript,
                            &mut last_user_prompt,
                            &mut cur_ai_transcript,
                            &mut tool_in_flight,
                            &mut last_activity,
                            &mut closed,
                        );
                        if closed {
                            break;
                        }
                    }
                }
                Ok(Message::Ping(p)) => {
                    did_work = true;
                    let _ = ws.send(Message::Pong(p));
                }
                Ok(Message::Close(cf)) => {
                    let detail = cf
                        .map(|c| format!("code={} reason={}", c.code, c.reason))
                        .unwrap_or_else(|| "server closed connection".to_string());
                    params
                        .voice
                        .log_diag(&format!("Gemini Live WebSocket closed: {}", detail));
                    (params.on_ui_event)(LiveUiEvent::Info {
                        title: "Gemini Live Closed".to_string(),
                        body: detail,
                    });
                    closed = true;
                    break;
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    break;
                }
                Err(e) => {
                    (params.on_ui_event)(LiveUiEvent::Info {
                        title: "Gemini Live Ended".to_string(),
                        body: format!("{}", e),
                    });
                    closed = true;
                    break;
                }
            }
        }
        if closed {
            if params.voice.in_conversation.load(Ordering::SeqCst) {
                exit_reason = LiveExitReason::ServerClosed;
            }
            break;
        }

        // 5. Idle standby pause after 45s of silence ($0 idle audio token cost; stays in local listening)
        if !is_speaking_now && !tool_in_flight && last_activity.elapsed() >= idle_limit {
            let _ = ws_send_text_nonblocking(&mut ws, build_realtime_audio_end_json());
            (params.on_ui_event)(LiveUiEvent::Info {
                title: "Gemini Live Standby".to_string(),
                body: "Paused live audio stream after 45s quiet pause (still listening locally — just speak to resume).".to_string(),
            });
            exit_reason = LiveExitReason::IdleStandby;
            break;
        }

        if !did_work {
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    vision_stop.store(true, Ordering::SeqCst);
    if let Some(ref ov) = params.overlay {
        ov.manager
            .update_hud(&ov.app, None, None, None, Some(false), None, None);
    }

    // Flush any remaining user or AI transcript cleanly on exit so reconnects never lose active memory
    let final_u = cur_user_transcript.trim().to_string();
    if !final_u.is_empty() {
        last_user_prompt = final_u.clone();
        (params.on_ui_event)(LiveUiEvent::UserTranscript(final_u));
    }
    let final_ai = cur_ai_transcript.trim().to_string();
    if !final_ai.is_empty() {
        (params.on_ui_event)(LiveUiEvent::ReplyFinal {
            user_prompt: last_user_prompt,
            reply: final_ai,
        });
    }

    sink.stop();
    params.voice.is_speaking.store(false, Ordering::SeqCst);
    let _ = ws.close(None);
    if !params.voice.in_conversation.load(Ordering::SeqCst) {
        Ok(LiveExitReason::UserStopped)
    } else {
        Ok(exit_reason)
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_server_event(
    ev: LiveServerEvent,
    sink: &rodio::Sink,
    jitter_buf: &mut AudioJitterBuffer,
    echo_gate: &mut EchoGate,
    params: &LiveSessionParams,
    tool_tx: &mpsc::Sender<Vec<(String, String, String)>>,
    loop_guard: &Arc<Mutex<LiveLoopGuard>>,
    cur_user_transcript: &mut String,
    last_user_prompt: &mut String,
    cur_ai_transcript: &mut String,
    tool_in_flight: &mut bool,
    last_activity: &mut Instant,
    closed: &mut bool,
) {
    let now = Instant::now();
    if ev.go_away {
        params.voice.log_diag("Gemini Live received goAway from server.");
        *closed = true;
        return;
    }

    if ev.interrupted {
        params.voice.log_diag("Gemini Live server signaled interrupted=true.");
        sink.clear();
        sink.play();
        jitter_buf.clear();
        echo_gate.on_barge_in(now);
        echo_gate.clear_old_turn_suppression();
        let partial_ai = cur_ai_transcript.trim().to_string();
        cur_ai_transcript.clear();
        if !partial_ai.is_empty() {
            (params.on_ui_event)(LiveUiEvent::ReplyFinal {
                user_prompt: last_user_prompt.clone(),
                reply: partial_ai,
            });
        }
        params.voice.is_speaking.store(false, Ordering::SeqCst);
        (params.on_ui_event)(LiveUiEvent::State("listening".to_string()));
        *last_activity = now;
    }

    if let Some(in_txt) = ev.input_transcript {
        echo_gate.clear_old_turn_suppression();
        hands::reset_ai_control_session();
        cur_user_transcript.push_str(&in_txt);
        *last_activity = now;
        if crate::voice::is_sleep_command(cur_user_transcript) {
            let u = cur_user_transcript.trim().to_string();
            cur_user_transcript.clear();
            if !u.is_empty() {
                (params.on_ui_event)(LiveUiEvent::UserTranscript(u));
            }
            params.voice.in_conversation.store(false, Ordering::SeqCst);
            *closed = true;
            return;
        }
    }

    if !ev.audio_chunks_24k.is_empty() {
        // Drop stale in-flight audio chunks from the interrupted old turn so MIKO stays silent
        // and never re-locks EchoGate over the user's interrupting speech!
        if echo_gate.is_suppressing_old_turn(now) {
            return;
        }
        echo_gate.on_model_output(now);
        // Flush pending user transcript as soon as Gemini begins answering
        let u = cur_user_transcript.trim().to_string();
        if !u.is_empty() {
            *last_user_prompt = u.clone();
            cur_user_transcript.clear();
            (params.on_ui_event)(LiveUiEvent::UserTranscript(u));
        }
        for samples in ev.audio_chunks_24k {
            if let Some(ready) = jitter_buf.push(samples, sink.empty(), now) {
                sink.append(rodio::buffer::SamplesBuffer::new(1, 24_000, ready));
            }
        }
        params.voice.is_speaking.store(true, Ordering::SeqCst);
        (params.on_ui_event)(LiveUiEvent::State("speaking".to_string()));
        *last_activity = now;
    }

    if let Some(out_txt) = ev.output_transcript {
        if echo_gate.is_suppressing_old_turn(now) {
            return;
        }
        echo_gate.on_model_output(now);
        let u = cur_user_transcript.trim().to_string();
        if !u.is_empty() {
            *last_user_prompt = u.clone();
            cur_user_transcript.clear();
            (params.on_ui_event)(LiveUiEvent::UserTranscript(u));
        }
        cur_ai_transcript.push_str(&out_txt);
        (params.on_ui_event)(LiveUiEvent::ReplyChunk(cur_ai_transcript.clone()));
        *last_activity = now;
    }

    if !ev.tool_calls.is_empty() {
        echo_gate.clear_old_turn_suppression();
        let u = cur_user_transcript.trim().to_string();
        if !u.is_empty() {
            *last_user_prompt = u.clone();
            cur_user_transcript.clear();
            if let Ok(mut lg) = loop_guard.lock() {
                lg.reset();
            }
            (params.on_ui_event)(LiveUiEvent::UserTranscript(u));
        }
        *tool_in_flight = true;
        *last_activity = now;
        (params.on_ui_event)(LiveUiEvent::State("acting".to_string()));

        let calls = ev.tool_calls;
        let exec = params.exec_tool.clone();
        let ui_cb = params.on_ui_event.clone();
        let tx = tool_tx.clone();
        let lg_c = loop_guard.clone();
        params.rt_handle.spawn(async move {
            let mut results = Vec::with_capacity(calls.len());
            for call in calls {
                if let Some(stop_msg) = lg_c
                    .lock()
                    .ok()
                    .and_then(|mut g| g.check_and_record(&call.name, &call.args))
                {
                    (ui_cb)(LiveUiEvent::Info {
                        title: "Loop Guard Stopped Tool".to_string(),
                        body: stop_msg.clone(),
                    });
                    results.push((call.id, call.name, stop_msg));
                    continue;
                }
                (ui_cb)(LiveUiEvent::ToolCall {
                    name: call.name.clone(),
                    args: call.args.clone(),
                });
                let out = (exec)(call.name.clone(), call.args.clone()).await;
                results.push((call.id, call.name, out));
            }
            let _ = tx.send(results);
        });
    }

    if ev.turn_complete {
        if echo_gate.is_suppressing_old_turn(now) {
            // Old interrupted turn finished draining — clear suppression WITHOUT re-locking the mic
            echo_gate.clear_old_turn_suppression();
            cur_ai_transcript.clear();
            jitter_buf.clear();
            return;
        }
        if let Some(remaining) = jitter_buf.flush() {
            sink.append(rodio::buffer::SamplesBuffer::new(1, 24_000, remaining));
        }
        echo_gate.on_model_turn_end(now);
        let u = cur_user_transcript.trim().to_string();
        if !u.is_empty() {
            *last_user_prompt = u.clone();
            cur_user_transcript.clear();
            (params.on_ui_event)(LiveUiEvent::UserTranscript(u));
        }
        let reply = cur_ai_transcript.trim().to_string();
        cur_ai_transcript.clear();
        if !reply.is_empty() {
            (params.on_ui_event)(LiveUiEvent::ReplyFinal {
                user_prompt: last_user_prompt.clone(),
                reply,
            });
        }
        if !*tool_in_flight {
            if let Ok(mut lg) = loop_guard.lock() {
                lg.reset();
            }
        }
        *last_activity = now;
    }
}
