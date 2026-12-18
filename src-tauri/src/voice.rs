use crate::config::VoiceConfig;
use crate::vad_wake::{OpenWakeWordEngine, SileroVad};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::io::Write;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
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

/// Converts a long structured Markdown report (tables, fenced code, multi-section briefs)
/// into a crisp 2-3 sentence executive spoken summary while leaving short replies intact.
pub fn summarize_for_speech(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let has_table = trimmed.contains("|---") || trimmed.contains("| ---");
    let has_code = trimmed.contains("```");
    if trimmed.chars().count() <= 380 && !has_table && !has_code {
        return trimmed.to_string();
    }

    let mut prose_lines: Vec<String> = Vec::new();
    let mut in_code = false;
    for raw_line in trimmed.lines() {
        let line = raw_line.trim();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || line.is_empty() || line.starts_with('|') || line.starts_with("---") {
            continue;
        }
        // Skip standalone heading titles so TTS reads the actual summary sentences
        if line.starts_with('#') {
            continue;
        }
        let cleaned = line
            .trim_start_matches(['-', '*', '>', '•', ' '])
            .replace("**", "")
            .replace("__", "")
            .replace('`', "");
        // Strip raw URLs inside markdown links [Label](https://...) -> Label
        let mut out = String::with_capacity(cleaned.len());
        let chars: Vec<char> = cleaned.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '[' {
                if let Some(close_br) = chars[i + 1..].iter().position(|&c| c == ']') {
                    let close_idx = i + 1 + close_br;
                    if close_idx + 1 < chars.len() && chars[close_idx + 1] == '(' {
                        if let Some(close_par) = chars[close_idx + 2..].iter().position(|&c| c == ')') {
                            let label: String = chars[i + 1..close_idx].iter().collect();
                            out.push_str(&label);
                            i = close_idx + 2 + close_par + 1;
                            continue;
                        }
                    }
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        let s = out.split_whitespace().collect::<Vec<_>>().join(" ");
        if s.len() >= 18 && !s.starts_with("http://") && !s.starts_with("https://") {
            prose_lines.push(s);
        }
    }

    let joined = prose_lines.join(" ");
    if joined.is_empty() {
        return "I've prepared the full report in MIKO Workspace.".to_string();
    }

    // Take up to 2 sentences (~260 chars max) so voice remains crisp and conversational
    let mut summary = String::new();
    let mut sentences = 0usize;
    for ch in joined.chars() {
        summary.push(ch);
        if matches!(ch, '.' | '!' | '?') && summary.len() >= 40 {
            sentences += 1;
            if sentences >= 2 || summary.chars().count() >= 220 {
                break;
            }
        }
        if summary.chars().count() >= 270 {
            if let Some(sp) = summary.rfind(' ') {
                summary.truncate(sp);
            }
            summary.push('.');
            break;
        }
    }
    let summary = summary.trim().to_string();
    if summary.is_empty() {
        "I've prepared the full report in MIKO Workspace.".to_string()
    } else {
        format!("{} Full details are open in MIKO Workspace.", summary)
    }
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
        .replace("make a wake", "miko wake up")
        .replace("microwave cup", "miko wake up")
        .replace("wake up me go", "miko wake up")
        .replace("wake up me", "miko wake up")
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

#[derive(Debug, Clone, Serialize)]
pub struct VoiceOption {
    pub id: String,
    pub label: String,
    pub locale: String,
    pub gender: String,
}

pub fn curated_tts_voices() -> Vec<VoiceOption> {
    let entries: &[(&str, &str, &str, &str)] = &[
        // English (US)
        ("en-US-AvaNeural", "Ava (US · Warm & Natural)", "en-US", "Female"),
        ("en-US-JennyNeural", "Jenny (US · Energetic)", "en-US", "Female"),
        ("en-US-AriaNeural", "Aria (US · Expressive)", "en-US", "Female"),
        ("en-US-AnaNeural", "Ana (US · Bright)", "en-US", "Female"),
        ("en-US-AndrewNeural", "Andrew (US · Warm Male)", "en-US", "Male"),
        ("en-US-GuyNeural", "Guy (US · Natural Male)", "en-US", "Male"),
        ("en-US-BrianNeural", "Brian (US · Casual Male)", "en-US", "Male"),
        // English (UK)
        ("en-GB-SoniaNeural", "Sonia (UK · British)", "en-GB", "Female"),
        ("en-GB-LibbyNeural", "Libby (UK · Warm)", "en-GB", "Female"),
        ("en-GB-RyanNeural", "Ryan (UK · Male)", "en-GB", "Male"),
        // English (India)
        ("en-IN-NeerjaNeural", "Neerja (India · Natural)", "en-IN", "Female"),
        ("en-IN-PrabhatNeural", "Prabhat (India · Male)", "en-IN", "Male"),
        // English (Australia)
        ("en-AU-NatashaNeural", "Natasha (AU · Natural)", "en-AU", "Female"),
        ("en-AU-WilliamNeural", "William (AU · Male)", "en-AU", "Male"),
        // Hindi
        ("hi-IN-SwaraNeural", "Swara (Hindi · Natural)", "hi-IN", "Female"),
        ("hi-IN-MadhurNeural", "Madhur (Hindi · Male)", "hi-IN", "Male"),
        // Arabic (UAE & Saudi)
        ("ar-AE-FatimaNeural", "Fatima (Arabic UAE)", "ar-AE", "Female"),
        ("ar-AE-HamdanNeural", "Hamdan (Arabic UAE · Male)", "ar-AE", "Male"),
        ("ar-SA-ZariyahNeural", "Zariyah (Arabic Saudi)", "ar-SA", "Female"),
        ("ar-SA-HamedNeural", "Hamed (Arabic Saudi · Male)", "ar-SA", "Male"),
        // Spanish
        ("es-ES-ElviraNeural", "Elvira (Spanish · Spain)", "es-ES", "Female"),
        ("es-ES-AlvaroNeural", "Alvaro (Spanish · Male)", "es-ES", "Male"),
        ("es-MX-DaliaNeural", "Dalia (Spanish · Mexico)", "es-MX", "Female"),
        ("es-MX-JorgeNeural", "Jorge (Spanish · Mexico Male)", "es-MX", "Male"),
        // French
        ("fr-FR-DeniseNeural", "Denise (French · Natural)", "fr-FR", "Female"),
        ("fr-FR-HenriNeural", "Henri (French · Male)", "fr-FR", "Male"),
        // German
        ("de-DE-KatjaNeural", "Katja (German · Natural)", "de-DE", "Female"),
        ("de-DE-ConradNeural", "Conrad (German · Male)", "de-DE", "Male"),
        // Italian
        ("it-IT-ElsaNeural", "Elsa (Italian · Natural)", "it-IT", "Female"),
        ("it-IT-DiegoNeural", "Diego (Italian · Male)", "it-IT", "Male"),
        // Portuguese (Brazil)
        ("pt-BR-FranciscaNeural", "Francisca (Portuguese · BR)", "pt-BR", "Female"),
        ("pt-BR-AntonioNeural", "Antonio (Portuguese · BR Male)", "pt-BR", "Male"),
        // Japanese
        ("ja-JP-NanamiNeural", "Nanami (Japanese · Natural)", "ja-JP", "Female"),
        ("ja-JP-KeitaNeural", "Keita (Japanese · Male)", "ja-JP", "Male"),
        // Korean
        ("ko-KR-SunHiNeural", "SunHi (Korean · Natural)", "ko-KR", "Female"),
        ("ko-KR-InJoonNeural", "InJoon (Korean · Male)", "ko-KR", "Male"),
        // Chinese (Mandarin)
        ("zh-CN-XiaoxiaoNeural", "Xiaoxiao (Mandarin · Warm)", "zh-CN", "Female"),
        ("zh-CN-YunxiNeural", "Yunxi (Mandarin · Male)", "zh-CN", "Male"),
        // Russian
        ("ru-RU-SvetlanaNeural", "Svetlana (Russian · Natural)", "ru-RU", "Female"),
        ("ru-RU-DmitryNeural", "Dmitry (Russian · Male)", "ru-RU", "Male"),
        // Turkish
        ("tr-TR-EmelNeural", "Emel (Turkish · Natural)", "tr-TR", "Female"),
        ("tr-TR-AhmetNeural", "Ahmet (Turkish · Male)", "tr-TR", "Male"),
    ];
    entries
        .iter()
        .map(|(id, label, locale, gender)| VoiceOption {
            id: (*id).to_string(),
            label: (*label).to_string(),
            locale: (*locale).to_string(),
            gender: (*gender).to_string(),
        })
        .collect()
}

pub fn list_tts_voices(language: Option<&str>) -> Vec<VoiceOption> {
    let curated = curated_tts_voices();
    let mut by_id: HashMap<String, VoiceOption> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for v in &curated {
        order.push(v.id.clone());
        by_id.insert(v.id.clone(), v.clone());
    }

    // Merge live Microsoft Edge neural voices if available
    if let Some(live) = cached_voices_list() {
        for v in live {
            let Some(short) = v.short_name.clone() else {
                continue;
            };
            if by_id.contains_key(&short) {
                continue;
            }
            let locale = v.locale.clone().unwrap_or_else(|| {
                let parts: Vec<&str> = short.split('-').collect();
                if parts.len() >= 2 {
                    format!("{}-{}", parts[0], parts[1])
                } else {
                    "en-US".to_string()
                }
            });
            let gender = v.gender.clone().unwrap_or_else(|| "Neutral".to_string());
            let friendly = short
                .rsplit('-')
                .next()
                .unwrap_or(&short)
                .trim_end_matches("Neural");
            let label = format!("{} ({} · {})", friendly, locale, gender);
            order.push(short.clone());
            by_id.insert(
                short.clone(),
                VoiceOption {
                    id: short,
                    label,
                    locale,
                    gender,
                },
            );
        }
    }

    let filter_lang = language.unwrap_or("").trim().to_ascii_lowercase();
    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    for id in order {
        if let Some(opt) = by_id.remove(&id) {
            if filter_lang.is_empty() || filter_lang == "all" {
                primary.push(opt);
            } else {
                let loc_low = opt.locale.to_ascii_lowercase();
                let lang_prefix = filter_lang.split('-').next().unwrap_or(&filter_lang);
                if loc_low == filter_lang {
                    primary.push(opt);
                } else if loc_low.starts_with(&format!("{}-", lang_prefix)) {
                    secondary.push(opt);
                }
            }
        }
    }
    primary.extend(secondary);
    if primary.is_empty() {
        curated
    } else {
        primary
    }
}

pub fn sample_greeting_for_language(lang: &str) -> &'static str {
    let low = lang.trim().to_ascii_lowercase();
    if low.starts_with("hi") {
        "नमस्ते! मैं मीको हूँ, आपकी मदद के लिए तैयार हूँ।"
    } else if low.starts_with("ar") {
        "مرحباً! أنا ميكو، جاهز لمساعدتك الآن."
    } else if low.starts_with("es") {
        "¡Hola! Soy MIKO, listo para ayudarte."
    } else if low.starts_with("fr") {
        "Bonjour ! Je suis MIKO, prêt à vous aider."
    } else if low.starts_with("de") {
        "Hallo! Ich bin MIKO und bereit, dir zu helfen."
    } else if low.starts_with("it") {
        "Ciao! Sono MIKO, pronto ad aiutarti."
    } else if low.starts_with("pt") {
        "Olá! Eu sou o MIKO, pronto para ajudar."
    } else if low.starts_with("ja") {
        "こんにちは！ミコです。お手伝いできます。"
    } else if low.starts_with("ko") {
        "안녕하세요! 미코입니다. 무엇을 도와드릴까요?"
    } else if low.starts_with("zh") {
        "你好！我是 MIKO，随时准备帮助你。"
    } else if low.starts_with("ru") {
        "Привет! Я МИКО, готов помочь тебе."
    } else if low.starts_with("tr") {
        "Merhaba! Ben MIKO, sana yardım etmeye hazırım."
    } else {
        "Hey! I'm MIKO, ready to help you right now."
    }
}

pub fn pick_tts_voice(text: &str, chosen_voice: &str, cfg_lang: &str) -> String {
    let chosen = chosen_voice.trim();
    let chosen_low = chosen.to_ascii_lowercase();
    // Auto-switch only when reply script is non-Latin and doesn't match the user's selected voice locale
    if text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)) {
        if chosen_low.starts_with("hi-") {
            return chosen.to_string();
        }
        return "hi-IN-SwaraNeural".to_string();
    }
    if text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        if chosen_low.starts_with("ar-") {
            return chosen.to_string();
        }
        return "ar-AE-FatimaNeural".to_string();
    }
    if text.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c)) {
        if chosen_low.starts_with("ja-") {
            return chosen.to_string();
        }
        return "ja-JP-NanamiNeural".to_string();
    }
    if !chosen.is_empty() {
        return chosen.to_string();
    }
    match cfg_lang {
        "hi-IN" => "hi-IN-SwaraNeural".to_string(),
        "ar-AE" => "ar-AE-FatimaNeural".to_string(),
        "ar-SA" => "ar-SA-ZariyahNeural".to_string(),
        "es-ES" => "es-ES-ElviraNeural".to_string(),
        "es-MX" => "es-MX-DaliaNeural".to_string(),
        "fr-FR" => "fr-FR-DeniseNeural".to_string(),
        "de-DE" => "de-DE-KatjaNeural".to_string(),
        "it-IT" => "it-IT-ElsaNeural".to_string(),
        "pt-BR" => "pt-BR-FranciscaNeural".to_string(),
        "ja-JP" => "ja-JP-NanamiNeural".to_string(),
        "ko-KR" => "ko-KR-SunHiNeural".to_string(),
        "zh-CN" => "zh-CN-XiaoxiaoNeural".to_string(),
        "ru-RU" => "ru-RU-SvetlanaNeural".to_string(),
        "tr-TR" => "tr-TR-EmelNeural".to_string(),
        "en-GB" => "en-GB-SoniaNeural".to_string(),
        "en-IN" => "en-IN-NeerjaNeural".to_string(),
        "en-AU" => "en-AU-NatashaNeural".to_string(),
        _ => "en-US-JennyNeural".to_string(),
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
static ACK_AUDIO_CACHE: OnceLock<Mutex<HashMap<(String, String, i32, i32), Vec<u8>>>> = OnceLock::new();

fn ack_cache() -> &'static Mutex<HashMap<(String, String, i32, i32), Vec<u8>>> {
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
    rate: i32,
    pitch: i32,
    stop_flag: Option<&AtomicBool>,
) -> Option<Vec<u8>> {
    use msedge_tts::{tts::client::connect, tts::SpeechConfig};

    let clamped_rate = rate.clamp(-30, 40);
    let clamped_pitch = pitch.clamp(-20, 20);
    let _ = rustls::crypto::ring::default_provider().install_default();
    let fallback_full_name = if let Some((locale, short)) = voice_short_name.rsplit_once('-') {
        format!("Microsoft Server Speech Text to Speech Voice ({}, {})", locale, short)
    } else {
        voice_short_name.to_string()
    };
    let default_speech_cfg = || SpeechConfig {
        voice_name: fallback_full_name.clone(),
        audio_format: "audio-24khz-48kbitrate-mono-mp3".to_string(),
        pitch: clamped_pitch,
        rate: clamped_rate,
        volume: 0,
    };

    let config = cached_voices_list()
        .and_then(|voices| {
            voices
                .iter()
                .find(|v| v.short_name.as_deref() == Some(voice_short_name) || v.name.contains(voice_short_name))
                .map(|voice| {
                    let mut c = SpeechConfig::from(voice);
                    c.rate = clamped_rate;
                    c.pitch = clamped_pitch;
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

pub enum WakeCaptureOutcome {
    None,
    LocalWakeTriggered { model: String, score: f32 },
    SpeechForStt(Vec<i16>),
}

pub struct VoiceEngine {
    pub in_conversation: Arc<AtomicBool>,
    pub is_speaking: Arc<AtomicBool>,
    pub mic_ready: Arc<AtomicBool>,
    pub mic_device_name: Arc<Mutex<String>>,
    pub active_spoken_text: Arc<Mutex<String>>,
    pub speaker_rms_x10: Arc<AtomicU32>,
    mic_started: Arc<AtomicBool>,
    loopback_started: Arc<AtomicBool>,
    mic_pcm: Arc<Mutex<Vec<i16>>>,
    ambient_noise_floor: Arc<Mutex<f32>>,
    stop_flag: Arc<AtomicBool>,
    vad: Arc<Mutex<Option<SileroVad>>>,
    oww: Arc<Mutex<Option<OpenWakeWordEngine>>>,
}

impl VoiceEngine {
    pub fn new() -> Self {
        Self {
            in_conversation: Arc::new(AtomicBool::new(false)),
            is_speaking: Arc::new(AtomicBool::new(false)),
            mic_ready: Arc::new(AtomicBool::new(false)),
            mic_device_name: Arc::new(Mutex::new(String::new())),
            active_spoken_text: Arc::new(Mutex::new(String::new())),
            speaker_rms_x10: Arc::new(AtomicU32::new(0)),
            mic_started: Arc::new(AtomicBool::new(false)),
            loopback_started: Arc::new(AtomicBool::new(false)),
            mic_pcm: Arc::new(Mutex::new(Vec::with_capacity(32_000))),
            ambient_noise_floor: Arc::new(Mutex::new(35.0)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            vad: Arc::new(Mutex::new(None)),
            oww: Arc::new(Mutex::new(None)),
        }
    }

    pub fn reload_local_models(&self, wake_model: &str) {
        match SileroVad::load() {
            Ok(v) => {
                if let Ok(mut guard) = self.vad.lock() {
                    *guard = Some(v);
                }
                log_voice_diag("Local Silero VAD ONNX loaded and active.");
            }
            Err(e) => {
                if let Ok(mut guard) = self.vad.lock() {
                    *guard = None;
                }
                log_voice_diag(&format!("Local Silero VAD inactive: {}", e));
            }
        }
        match OpenWakeWordEngine::load(wake_model) {
            Ok(eng) => {
                let active_det = eng.has_active_detector();
                if let Ok(mut guard) = self.oww.lock() {
                    *guard = Some(eng);
                }
                log_voice_diag(&format!(
                    "Local openWakeWord ONNX loaded (model='{}', detector_ready={}).",
                    wake_model, active_det
                ));
            }
            Err(e) => {
                if let Ok(mut guard) = self.oww.lock() {
                    *guard = None;
                }
                log_voice_diag(&format!("Local openWakeWord inactive: {}", e));
            }
        }
    }

    pub fn capture_enrollment_pcm(&self, duration_ms: u64) -> Result<Vec<i16>, String> {
        if !self.mic_started.load(Ordering::SeqCst) {
            self.start_mic_capture(|_, _| {});
        }
        let wait_start = Instant::now();
        while !self.mic_ready.load(Ordering::SeqCst) && wait_start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
        if !self.mic_ready.load(Ordering::SeqCst) {
            return Err("Microphone is not ready yet.".to_string());
        }
        if let Ok(mut ring) = self.mic_pcm.lock() {
            ring.clear();
        }
        let target_samples = ((duration_ms.clamp(1200, 3000) as usize) * 16) as usize;
        let mut out = Vec::with_capacity(target_samples);
        let start = Instant::now();
        while out.len() < target_samples && start.elapsed() < Duration::from_millis(duration_ms + 800) {
            std::thread::sleep(Duration::from_millis(45));
            if let Ok(mut ring) = self.mic_pcm.lock() {
                if !ring.is_empty() {
                    out.extend_from_slice(&ring);
                    ring.clear();
                }
            }
        }
        if out.len() < 16_000 {
            return Err("Captured audio was too short — please check your microphone.".to_string());
        }
        Ok(out)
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

    /// Returns the live Windows WASAPI loopback speaker output RMS (`0.0..=32768.0`).
    /// Used by `LiveSpeechGate` to detect when YouTube Music / Spotify / video is playing out of laptop speakers.
    pub fn speaker_rms(&self) -> f32 {
        self.speaker_rms_x10.load(Ordering::Relaxed) as f32 / 10.0
    }

    /// Starts a lightweight background WASAPI loopback energy monitor on the default output device.
    /// Fails gracefully (leaving `speaker_rms() == 0.0`) if unavailable, without disturbing playback or mic capture.
    pub fn start_loopback_monitor(&self) {
        if self.loopback_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let spk_rms = self.speaker_rms_x10.clone();
        let _ = std::thread::Builder::new()
            .name("miko-speaker-loopback".to_string())
            .spawn(move || {
                loop {
                    let host = cpal::default_host();
                    let Some(dev) = host.default_output_device() else {
                        spk_rms.store(0, Ordering::Relaxed);
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    };
                    let Ok(config) = dev.default_output_config() else {
                        spk_rms.store(0, Ordering::Relaxed);
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    };
                    let channels = (config.channels() as usize).max(1);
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
                                        let mut acc = 0.0f32;
                                        for &s in frame {
                                            acc += s;
                                        }
                                        let mono = (acc / frame.len().max(1) as f32).clamp(-1.0, 1.0);
                                        b.push((mono * 32767.0) as i16);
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
                                        let mut acc = 0i32;
                                        for &s in frame {
                                            acc += s as i32;
                                        }
                                        b.push((acc / frame.len().max(1) as i32) as i16);
                                    }
                                }
                            },
                            move |_| {
                                err_c.store(true, Ordering::SeqCst);
                            },
                            None,
                        ),
                        _ => {
                            spk_rms.store(0, Ordering::Relaxed);
                            std::thread::sleep(Duration::from_secs(3));
                            continue;
                        }
                    };

                    let Ok(stream) = stream else {
                        spk_rms.store(0, Ordering::Relaxed);
                        std::thread::sleep(Duration::from_secs(3));
                        continue;
                    };
                    if stream.play().is_err() {
                        spk_rms.store(0, Ordering::Relaxed);
                        std::thread::sleep(Duration::from_secs(3));
                        continue;
                    }

                    let mut smoothed = 0.0f32;
                    let mut idle_ticks = 0u32;
                    while !err_flag.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(40));
                        let chunk: Vec<i16> = {
                            let Ok(mut b) = raw_buf.lock() else { continue };
                            if b.is_empty() {
                                Vec::new()
                            } else {
                                std::mem::take(&mut *b)
                            }
                        };
                        if chunk.is_empty() {
                            idle_ticks += 1;
                            if idle_ticks >= 3 {
                                smoothed = 0.0;
                                spk_rms.store(0, Ordering::Relaxed);
                            }
                            continue;
                        }
                        idle_ticks = 0;
                        let sum: f64 = chunk.iter().map(|&s| (s as f64) * (s as f64)).sum();
                        let rms = (sum / chunk.len() as f64).sqrt() as f32;
                        smoothed = smoothed * 0.45 + rms * 0.55;
                        spk_rms.store(
                            (smoothed * 10.0).clamp(0.0, 327_680.0) as u32,
                            Ordering::Relaxed,
                        );
                    }
                    drop(stream);
                    spk_rms.store(0, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
    }

    pub fn start_mic_capture<F>(&self, on_status: F)
    where
        F: Fn(bool, String) + Send + Sync + 'static,
    {
        self.start_loopback_monitor();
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

    pub fn prewarm_ack_cache(&self, tts_voice: &str, language: &str, rate: i32, pitch: i32) {
        let voice = pick_tts_voice("Done.", tts_voice, language);
        let r = rate.clamp(-30, 40);
        let p = pitch.clamp(-20, 20);
        let key = (voice.clone(), "done.".to_string(), r, p);
        if let Ok(guard) = ack_cache().lock() {
            if guard.contains_key(&key) {
                return;
            }
        }
        let _ = std::thread::Builder::new()
            .name("miko-tts-prewarm".to_string())
            .spawn(move || {
                if let Some(bytes) = synthesize_edge_bytes("Done.", &voice, r, p, None) {
                    if let Ok(mut guard) = ack_cache().lock() {
                        guard.insert(key, bytes);
                    }
                    log_voice_diag(&format!("Pre-cached neural 'Done.' clip for {} (rate={}, pitch={}).", voice, r, p));
                }
            });
    }

    pub fn stop_speaking(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    /// Clears any buffered 16kHz PCM audio in the persistent mic ring before starting a live stream.
    pub fn clear_mic_pcm(&self) {
        if let Ok(mut ring) = self.mic_pcm.lock() {
            ring.clear();
        }
    }

    /// Non-blocking drain of up to `max_samples` 16kHz mono PCM samples from the persistent mic ring.
    pub fn drain_mic_pcm(&self, max_samples: usize) -> Vec<i16> {
        if max_samples == 0 {
            return Vec::new();
        }
        if let Ok(mut ring) = self.mic_pcm.lock() {
            if ring.is_empty() {
                return Vec::new();
            }
            let take_n = ring.len().min(max_samples);
            ring.drain(0..take_n).collect()
        } else {
            Vec::new()
        }
    }

    /// Runs local Silero VAD (if loaded) over 512-sample frames in `pcm` and returns the peak speech probability.
    pub fn eval_vad_speech_prob(&self, pcm: &[i16]) -> Option<f32> {
        if pcm.len() < 512 {
            return None;
        }
        let Ok(mut guard) = self.vad.lock() else {
            return None;
        };
        let vad = guard.as_mut()?;
        let mut max_p = 0.0f32;
        for chunk in pcm.chunks_exact(512) {
            let p = vad.speech_prob(chunk);
            if p > max_p {
                max_p = p;
            }
        }
        Some(max_p)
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
        let played_edge = self.play_edge_tts(&clean, &chosen_voice, cfg.tts_rate, cfg.tts_pitch);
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

    fn play_edge_tts(&self, text: &str, voice_short_name: &str, rate: i32, pitch: i32) -> bool {
        let is_short_ack = text.len() <= 36;
        let r = rate.clamp(-30, 40);
        let p = pitch.clamp(-20, 20);
        let cache_key = (voice_short_name.to_string(), text.trim().to_ascii_lowercase(), r, p);

        let cached_bytes = if is_short_ack {
            ack_cache().lock().ok().and_then(|g| g.get(&cache_key).cloned())
        } else {
            None
        };
        let from_cache = cached_bytes.is_some();

        let audio_bytes = match cached_bytes {
            Some(bytes) => bytes,
            None => match synthesize_edge_bytes(text, voice_short_name, r, p, Some(&self.stop_flag)) {
                Some(bytes) => {
                    if is_short_ack {
                        if let Ok(mut guard) = ack_cache().lock() {
                            if guard.len() >= 24 {
                                guard.retain(|(_, k, _, _), _| k == "done.");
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

    fn vad_speech_prob(&self, chunk: &[i16], use_local_vad: bool) -> Option<f32> {
        if !use_local_vad || chunk.len() < 512 {
            return None;
        }
        let mut guard = self.vad.lock().ok()?;
        let vad = guard.as_mut()?;
        let mut max_p = 0.0f32;
        for frame in chunk.chunks_exact(512) {
            let p = vad.speech_prob(frame);
            if p > max_p {
                max_p = p;
            }
        }
        Some(max_p)
    }

    pub fn listen_local_or_hybrid_wake(
        &self,
        max_wait_secs: u64,
        cfg: &VoiceConfig,
    ) -> WakeCaptureOutcome {
        if !self.mic_started.load(Ordering::SeqCst) {
            self.start_mic_capture(|_, _| {});
        }
        let ready_wait_start = Instant::now();
        while !self.mic_ready.load(Ordering::SeqCst) && ready_wait_start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
        if !self.mic_ready.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(250));
            return WakeCaptureOutcome::None;
        }

        if let Ok(mut ring) = self.mic_pcm.lock() {
            let max_keep = 48_000usize;
            if ring.len() > max_keep {
                let drop_n = ring.len() - max_keep;
                ring.drain(0..drop_n);
            }
        }

        let wake_engine = cfg.wake_engine.trim().to_ascii_lowercase();
        let use_local_wake = wake_engine != "cloud"
            && self
                .oww
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|e| e.has_active_detector()))
                .unwrap_or(false);
        let allow_stt_fallback = wake_engine != "local" || !use_local_wake;

        let mut pre_roll: VecDeque<Vec<i16>> = VecDeque::with_capacity(6);
        let mut voiced: Vec<i16> = Vec::new();
        let mut oww_accum: Vec<i16> = Vec::with_capacity(2560);
        let mut speech_started = false;
        let mut silent_blocks = 0;
        let mut noise_floor = self
            .ambient_noise_floor
            .lock()
            .map(|f| *f)
            .unwrap_or(35.0);

        let min_floor = if cfg.mic_energy_threshold > 0 {
            (cfg.mic_energy_threshold as f32 * 0.28).clamp(30.0, 80.0)
        } else {
            40.0
        };
        let max_voiced_samples = 16_000 * 2 + 6_400; // 2.4s max wake snippet
        let silent_limit = 4; // ~200ms silence
        let start = Instant::now();

        while start.elapsed() < Duration::from_secs(max_wait_secs) {
            if self.is_speaking.load(Ordering::SeqCst) || self.in_conversation.load(Ordering::SeqCst) {
                if speech_started {
                    break;
                }
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }
            // 512 samples = 32ms (exact Silero VAD frame size)
            let chunk: Vec<i16> = {
                let Ok(mut ring) = self.mic_pcm.lock() else {
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                };
                if ring.len() >= 512 {
                    ring.drain(0..512).collect()
                } else {
                    drop(ring);
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
            };

            // Feed local openWakeWord continuously in 1280-sample (80ms) chunks
            if use_local_wake {
                oww_accum.extend_from_slice(&chunk);
                while oww_accum.len() >= 1280 {
                    let frame: Vec<i16> = oww_accum.drain(0..1280).collect();
                    if let Ok(mut guard) = self.oww.lock() {
                        if let Some(eng) = guard.as_mut() {
                            if let Some((model, score)) =
                                eng.process_chunk_1280(&frame, cfg.local_wake_sensitivity)
                            {
                                return WakeCaptureOutcome::LocalWakeTriggered { model, score };
                            }
                        }
                    }
                }
            }

            if !allow_stt_fallback {
                continue;
            }

            let vad_p = self.vad_speech_prob(&chunk, cfg.local_vad_enabled);
            let rms = compute_rms(&chunk);

            let is_speech_onset = match vad_p {
                Some(p) => p >= 0.48,
                None => {
                    let quiet_cap = min_floor * 2.2;
                    if rms < quiet_cap {
                        noise_floor = 0.88 * noise_floor + 0.12 * rms;
                        if let Ok(mut saved) = self.ambient_noise_floor.lock() {
                            *saved = noise_floor;
                        }
                    }
                    let eff_floor = noise_floor.min(min_floor * 1.8);
                    let dyn_thresh = (eff_floor * 1.65 + 14.0).max(min_floor);
                    rms >= dyn_thresh
                }
            };
            let is_silence = match vad_p {
                Some(p) => p < 0.30,
                None => {
                    let eff_floor = noise_floor.min(min_floor * 1.8);
                    let silence_thresh = (eff_floor * 1.35 + 10.0).max(min_floor * 0.85);
                    rms < silence_thresh
                }
            };

            if !speech_started {
                if pre_roll.len() == 6 {
                    pre_roll.pop_front();
                }
                pre_roll.push_back(chunk);
                if is_speech_onset {
                    speech_started = true;
                    for p in pre_roll.drain(..) {
                        voiced.extend_from_slice(&p);
                    }
                }
            } else {
                voiced.extend_from_slice(&chunk);
                if is_silence {
                    silent_blocks += 1;
                } else {
                    silent_blocks = 0;
                }
                if silent_blocks >= silent_limit + 2 || voiced.len() >= max_voiced_samples {
                    break;
                }
            }
        }
        if speech_started && allow_stt_fallback {
            WakeCaptureOutcome::SpeechForStt(voiced)
        } else {
            WakeCaptureOutcome::None
        }
    }

    pub fn listen_utterance_with_vad(
        &self,
        max_wait_secs: u64,
        threshold_cfg: i32,
        use_local_vad: bool,
    ) -> Vec<i16> {
        self.listen_from_ring(max_wait_secs, threshold_cfg, false, use_local_vad)
    }

    pub fn listen_barge_in_chunk(
        &self,
        max_wait_secs: u64,
        threshold_cfg: i32,
        use_local_vad: bool,
    ) -> Vec<i16> {
        if !self.mic_ready.load(Ordering::SeqCst) || !self.is_speaking.load(Ordering::SeqCst) {
            return vec![];
        }
        if let Ok(mut ring) = self.mic_pcm.lock() {
            let keep = 3200.min(ring.len());
            let drain_n = ring.len().saturating_sub(keep);
            if drain_n > 0 {
                ring.drain(0..drain_n);
            }
        }
        let mut pre_roll: VecDeque<Vec<i16>> = VecDeque::with_capacity(6);
        let mut voiced: Vec<i16> = Vec::new();
        let mut speech_started = false;
        let mut silent_blocks = 0;
        let min_floor = if threshold_cfg > 0 {
            (threshold_cfg as f32 * 0.45).clamp(85.0, 220.0)
        } else {
            105.0
        };
        let max_voiced_samples = 16_000 * 2 + 3200; // 2.2s max barge-in snippet
        let silent_limit = 7; // ~224ms silence at 32ms frames
        let start = Instant::now();

        while start.elapsed() < Duration::from_secs(max_wait_secs) {
            if !self.is_speaking.load(Ordering::SeqCst) || self.stop_flag.load(Ordering::SeqCst) {
                break;
            }
            let chunk: Vec<i16> = {
                let Ok(mut ring) = self.mic_pcm.lock() else {
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                };
                if ring.len() >= 512 {
                    ring.drain(0..512).collect()
                } else {
                    drop(ring);
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
            };
            let rms = compute_rms(&chunk);
            let vad_p = self.vad_speech_prob(&chunk, use_local_vad);
            let onset = match vad_p {
                Some(p) => p >= 0.55 && rms >= min_floor * 0.65,
                None => rms >= min_floor,
            };
            let silent = match vad_p {
                Some(p) => p < 0.30,
                None => rms < min_floor * 0.75,
            };
            if !speech_started {
                if pre_roll.len() == 5 {
                    pre_roll.pop_front();
                }
                pre_roll.push_back(chunk);
                if onset {
                    speech_started = true;
                    for p in pre_roll.drain(..) {
                        voiced.extend_from_slice(&p);
                    }
                }
            } else {
                voiced.extend_from_slice(&chunk);
                if silent {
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

    fn listen_from_ring(
        &self,
        max_wait_secs: u64,
        threshold_cfg: i32,
        wake_mode: bool,
        use_local_vad: bool,
    ) -> Vec<i16> {
        if !self.mic_started.load(Ordering::SeqCst) {
            self.start_mic_capture(|_, _| {});
        }
        let ready_wait_start = Instant::now();
        while !self.mic_ready.load(Ordering::SeqCst) && ready_wait_start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
        if !self.mic_ready.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(250));
            return vec![];
        }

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

        let mut pre_roll: VecDeque<Vec<i16>> = VecDeque::with_capacity(7);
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
        let max_voiced_samples = if wake_mode { 16_000 * 2 + 6_400 } else { 16_000 * 8 };
        let silent_limit = if wake_mode { 6 } else { 10 }; // ~192ms wake, ~320ms conv at 32ms frames
        let start = Instant::now();

        while start.elapsed() < Duration::from_secs(max_wait_secs) {
            if self.is_speaking.load(Ordering::SeqCst) {
                if speech_started {
                    break;
                }
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }
            let chunk: Vec<i16> = {
                let Ok(mut ring) = self.mic_pcm.lock() else {
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                };
                if ring.len() >= 512 {
                    ring.drain(0..512).collect()
                } else {
                    drop(ring);
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
            };
            let rms = compute_rms(&chunk);
            let vad_p = self.vad_speech_prob(&chunk, use_local_vad);
            let is_onset = match vad_p {
                Some(p) => p >= 0.48,
                None => {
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
                    rms >= dyn_thresh
                }
            };
            let is_silent = match vad_p {
                Some(p) => p < 0.30,
                None => {
                    let eff_floor = noise_floor.min(min_floor * 1.8);
                    let silence_thresh = (eff_floor * 1.35 + 10.0).max(min_floor * 0.85);
                    rms < silence_thresh
                }
            };

            if !speech_started {
                if pre_roll.len() == 6 {
                    pre_roll.pop_front();
                }
                pre_roll.push_back(chunk);
                if is_onset {
                    speech_started = true;
                    for p in pre_roll.drain(..) {
                        voiced.extend_from_slice(&p);
                    }
                }
            } else {
                voiced.extend_from_slice(&chunk);
                if is_silent {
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

pub fn is_sleep_command(text: &str) -> bool {
    let norm = normalize_phrase(text);
    if norm.is_empty() {
        return false;
    }
    [
        "stop listening",
        "go to sleep",
        "bye miko",
        "sleep miko",
        "turn off mic",
        "turn off the mic",
        "mic off",
        "mute mic",
        "mute the mic",
        "goodbye miko",
        "goodnight miko",
    ]
    .iter()
    .any(|sp| norm.contains(sp))
}

/// Drops noisy 1-word wake-mishearing fragments (like `"call"` from `"wake up me call"` or
/// echoed `"wake up"`) so they are never injected as phantom `initial_text` into Gemini Live,
/// while preserving genuine multi-word requests and single-word fast desktop commands.
pub fn sanitize_wake_remainder(rem: &str, is_fast_action: bool) -> String {
    let trimmed = rem.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if is_fast_action {
        return trimmed.to_string();
    }
    let norm = normalize_phrase(trimmed);
    if norm.is_empty() {
        return String::new();
    }
    if matches!(
        norm.as_str(),
        "wake up"
            | "hey miko"
            | "miko"
            | "make up"
            | "me call"
            | "wake"
            | "call"
            | "up"
            | "hey"
            | "hi"
            | "ok"
            | "okay"
            | "hello"
            | "um"
            | "uh"
            | "the"
            | "a"
    ) {
        return String::new();
    }
    if norm.split_whitespace().count() < 2 {
        return String::new();
    }
    trimmed.to_string()
}

/// Filters stray 1-word room noise/coughs during local standby so only genuine spoken requests,
/// sleep commands, or fast desktop actions resume Gemini Live with `initial_text`.
pub fn is_valid_standby_resume(text: &str, is_fast_action: bool) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if is_sleep_command(trimmed) || is_fast_action {
        return true;
    }
    let norm = normalize_phrase(trimmed);
    let words = norm.split_whitespace().count();
    let non_ws_chars = norm.chars().filter(|c| !c.is_whitespace()).count();
    words >= 2 && non_ws_chars >= 7
}
