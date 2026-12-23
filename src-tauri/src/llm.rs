use crate::config::{GuardrailsConfig, LLMConfig, PermissionsConfig};
use crate::guardrails;
use crate::tools;
use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub struct LoopBreaker {
    last_sig: String,
    repeat_count: usize,
    ps_fail_streak: usize,
    permission_blocked_count: u8,
}

impl LoopBreaker {
    pub fn new() -> Self {
        Self {
            last_sig: String::new(),
            repeat_count: 0,
            ps_fail_streak: 0,
            permission_blocked_count: 0,
        }
    }

    pub fn record_permission_block(&mut self) -> Option<String> {
        self.permission_blocked_count = self.permission_blocked_count.saturating_add(1);
        if self.permission_blocked_count >= 2 {
            return Some(
                "That action is blocked by your MIKO Dashboard permissions. Update it in MIKO Dashboard -> Permissions & Safety to allow it."
                    .to_string(),
            );
        }
        None
    }

    pub fn has_permission_block(&self) -> bool {
        self.permission_blocked_count > 0
    }

    pub fn record(&mut self, name: &str, args_str: &str, is_err: bool) -> Option<String> {
        let sig = format!("{}|{}", name, args_str);
        if sig == self.last_sig {
            self.repeat_count += 1;
        } else {
            self.last_sig = sig;
            self.repeat_count = 1;
        }
        if name == "run_powershell" && is_err {
            self.ps_fail_streak += 1;
        } else {
            self.ps_fail_streak = 0;
        }
        if self.repeat_count >= 3 {
            return Some(format!(
                "Stopped automatic loop: '{}' was repeated 3 times with the same arguments.",
                name
            ));
        }
        if self.ps_fail_streak >= 2 {
            return Some(
                "Stopped automatic loop: PowerShell failed or timed out twice in a row."
                    .to_string(),
            );
        }
        None
    }
}

#[derive(Debug, Clone, Default)]
pub struct LlmUsage {
    pub prompt_tokens: u64,
    pub output_tokens: u64,
    pub thoughts_tokens: u64,
}

fn aborted_result(
    reply: &str,
    had_tool_error: bool,
    had_user_denial: bool,
    hit_max_steps: bool,
    tool_events: Vec<String>,
    failed_tools: Vec<String>,
    had_native_thinking: bool,
    prompt_tokens: Option<u64>,
    output_tokens: Option<u64>,
    thoughts_tokens: Option<u64>,
    tool_steps: usize,
) -> AgentTurnResult {
    AgentTurnResult {
        reply: reply.to_string(),
        had_tool_error,
        had_user_denial,
        hit_max_steps,
        tool_events,
        failed_tools,
        had_native_thinking,
        elapsed_ms: 0,
        prompt_tokens,
        output_tokens,
        thoughts_tokens,
        tool_steps,
    }
}

#[derive(Debug, Clone)]
pub struct AgentTurnResult {
    pub reply: String,
    pub had_tool_error: bool,
    pub had_user_denial: bool,
    pub hit_max_steps: bool,
    pub tool_events: Vec<String>,
    pub failed_tools: Vec<String>,
    pub had_native_thinking: bool,
    pub elapsed_ms: u64,
    pub prompt_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub thoughts_tokens: Option<u64>,
    pub tool_steps: usize,
}

pub fn compact_tool_result_text(raw: &str, max_chars: usize) -> String {
    if raw.chars().count() <= max_chars {
        return raw.to_string();
    }
    let clipped: String = raw.chars().take(max_chars).collect();
    format!("{}\n...[compacted older tool output]...", clipped)
}

pub fn is_retryable_status(status: u16) -> bool {
    matches!(status, 429 | 500 | 502 | 503 | 504)
}

pub fn format_provider_error(provider: &str, status: u16, body: &str) -> String {
    let mut extracted = String::new();
    if let Ok(val) = serde_json::from_str::<Value>(body) {
        if let Some(m) = val
            .pointer("/error/message")
            .or_else(|| val.get("message"))
            .and_then(|v| v.as_str())
        {
            extracted = m.split_whitespace().collect::<Vec<_>>().join(" ");
        }
    }
    if extracted.is_empty() {
        extracted = body.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let clipped: String = extracted.chars().take(220).collect();
    let lower = clipped.to_ascii_lowercase();

    match status {
        404 => {
            if lower.contains("no longer available")
                || lower.contains("not found")
                || lower.contains("not supported")
            {
                format!(
                    "{} HTTP 404: {} — Switch to gemini-3.5-flash-lite or gemini-3-flash-preview in Settings.",
                    provider, clipped
                )
            } else if clipped.is_empty() {
                format!("{} HTTP 404 (Model or endpoint not found)", provider)
            } else {
                format!("{} HTTP 404: {}", provider, clipped)
            }
        }
        500 | 502 | 503 | 504 => {
            if clipped.is_empty() {
                format!(
                    "{} HTTP {} — Server temporarily overloaded. Retry or switch to gemini-3.5-flash-lite.",
                    provider, status
                )
            } else {
                format!(
                    "{} HTTP {}: {} — Server temporarily overloaded. Retry or switch to gemini-3.5-flash-lite.",
                    provider, status, clipped
                )
            }
        }
        429 => {
            if clipped.is_empty() {
                format!(
                    "{} HTTP 429 — Rate limit or free-tier quota reached for this model/key.",
                    provider
                )
            } else {
                format!(
                    "{} HTTP 429: {} — Rate limit or free-tier quota reached for this model/key.",
                    provider, clipped
                )
            }
        }
        _ => {
            if clipped.is_empty() {
                format!("{} HTTP {}", provider, status)
            } else {
                format!("{} HTTP {}: {}", provider, status, clipped)
            }
        }
    }
}

pub fn merge_consecutive_turns(history: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::with_capacity(history.len());
    for (raw_role, raw_text) in history {
        let role = if raw_role.eq_ignore_ascii_case("assistant") || raw_role.eq_ignore_ascii_case("model") {
            "assistant".to_string()
        } else {
            "user".to_string()
        };
        let text = raw_text.trim();
        if text.is_empty() {
            continue;
        }
        if let Some((last_role, last_text)) = out.last_mut() {
            if *last_role == role {
                if !last_text.is_empty() {
                    last_text.push_str("\n\n");
                }
                last_text.push_str(text);
                continue;
            }
        }
        out.push((role, text.to_string()));
    }
    out
}

async fn sleep_abortable(ms: u64, abort_actions: &Arc<AtomicBool>) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < deadline {
        if abort_actions.load(Ordering::SeqCst) {
            return true;
        }
        let rem = deadline.saturating_duration_since(std::time::Instant::now());
        tokio::time::sleep(rem.min(Duration::from_millis(100))).await;
    }
    abort_actions.load(Ordering::SeqCst)
}

fn attach_dynamic_context_to_history(
    history: &[(String, String)],
    dynamic_context: &str,
) -> Vec<(String, String)> {
    let mut out = history.to_vec();
    let dyn_trimmed = dynamic_context.trim();
    if dyn_trimmed.is_empty() {
        return out;
    }
    if let Some((_role, last_msg)) = out.iter_mut().rev().find(|(r, _)| r == "user") {
        *last_msg = format!(
            "[Live Turn Context]\n{}\n\n[User Request]\n{}",
            dyn_trimmed, last_msg
        );
    } else {
        out.push(("user".to_string(), format!("[Live Turn Context]\n{}", dyn_trimmed)));
    }
    out
}

fn compact_openai_tool_history(messages: &mut [Value], budget_chars: usize) {
    let tool_indices: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, m)| m["role"] == "tool")
        .map(|(i, _)| i)
        .collect();
    if tool_indices.len() <= 2 {
        return;
    }
    let total_chars: usize = tool_indices
        .iter()
        .map(|&i| messages[i]["content"].as_str().map(|s| s.len()).unwrap_or(0))
        .sum();
    if total_chars <= budget_chars {
        return;
    }
    let compact_until = tool_indices.len() - 2;
    for &idx in &tool_indices[..compact_until] {
        if let Some(txt) = messages[idx]["content"].as_str() {
            let compacted = compact_tool_result_text(txt, 480);
            messages[idx]["content"] = Value::String(compacted);
        }
    }
}

fn compact_gemini_tool_history(contents: &mut [Value], budget_chars: usize) {
    let mut total_chars = 0usize;
    let mut fr_positions: Vec<(usize, usize)> = Vec::new();
    for (ci, c) in contents.iter().enumerate() {
        if let Some(parts) = c["parts"].as_array() {
            for (pi, p) in parts.iter().enumerate() {
                if let Some(s) = p.pointer("/functionResponse/response/result").and_then(|v| v.as_str()) {
                    total_chars += s.len();
                    fr_positions.push((ci, pi));
                }
            }
        }
    }
    if fr_positions.len() <= 2 || total_chars <= budget_chars {
        return;
    }
    let compact_until = fr_positions.len() - 2;
    for &(ci, pi) in &fr_positions[..compact_until] {
        if let Some(s) = contents[ci]["parts"][pi]
            .pointer("/functionResponse/response/result")
            .and_then(|v| v.as_str())
            .map(|x| x.to_string())
        {
            let compacted = compact_tool_result_text(&s, 480);
            contents[ci]["parts"][pi]["functionResponse"]["response"]["result"] =
                Value::String(compacted);
        }
    }
}

fn compact_anthropic_tool_history(messages: &mut [Value], budget_chars: usize) {
    let mut total_chars = 0usize;
    let mut tr_positions: Vec<(usize, usize)> = Vec::new();
    for (mi, m) in messages.iter().enumerate() {
        if m["role"] == "user" {
            if let Some(blocks) = m["content"].as_array() {
                for (bi, b) in blocks.iter().enumerate() {
                    if b["type"] == "tool_result" {
                        if let Some(s) = b["content"].as_str() {
                            total_chars += s.len();
                            tr_positions.push((mi, bi));
                        }
                    }
                }
            }
        }
    }
    if tr_positions.len() <= 2 || total_chars <= budget_chars {
        return;
    }
    let compact_until = tr_positions.len() - 2;
    for &(mi, bi) in &tr_positions[..compact_until] {
        if let Some(s) = messages[mi]["content"][bi]["content"]
            .as_str()
            .map(|x| x.to_string())
        {
            let compacted = compact_tool_result_text(&s, 480);
            messages[mi]["content"][bi]["content"] = Value::String(compacted);
        }
    }
}

pub fn split_think_tags(raw: &str) -> (Option<String>, String) {
    let mut splitter = StreamThinkSplitter::new();
    let (mut t1, mut v1) = splitter.push(raw);
    let (t2, v2) = splitter.finish();
    t1.push_str(&t2);
    v1.push_str(&v2);
    let trimmed_t = t1.trim().to_string();
    let opt = if trimmed_t.is_empty() {
        None
    } else {
        Some(trimmed_t)
    };
    (opt, v1.trim().to_string())
}

pub struct StreamThinkSplitter {
    in_think: bool,
    pending: String,
}

impl StreamThinkSplitter {
    pub fn new() -> Self {
        Self {
            in_think: false,
            pending: String::new(),
        }
    }

    fn holdback_suffix_len(pending: &str, tag: &str) -> usize {
        let lower = pending.to_ascii_lowercase();
        let max_check = (tag.len() - 1).min(lower.len());
        for len in (1..=max_check).rev() {
            let start = lower.len() - len;
            if pending.is_char_boundary(start) && tag.starts_with(&lower[start..]) {
                return len;
            }
        }
        0
    }

    pub fn push(&mut self, delta: &str) -> (String, String) {
        self.pending.push_str(delta);
        let mut think_out = String::new();
        let mut vis_out = String::new();

        loop {
            let lower = self.pending.to_ascii_lowercase();
            if !self.in_think {
                if let Some(idx) = lower.find("<think>") {
                    vis_out.push_str(&self.pending[..idx]);
                    self.pending.drain(..idx + 7);
                    self.in_think = true;
                } else {
                    let hold = Self::holdback_suffix_len(&self.pending, "<think>");
                    let flush_len = self.pending.len() - hold;
                    if flush_len > 0 {
                        vis_out.push_str(&self.pending[..flush_len]);
                        self.pending.drain(..flush_len);
                    }
                    break;
                }
            } else if let Some(idx) = lower.find("</think>") {
                think_out.push_str(&self.pending[..idx]);
                self.pending.drain(..idx + 8);
                self.in_think = false;
            } else {
                let hold = Self::holdback_suffix_len(&self.pending, "</think>");
                let flush_len = self.pending.len() - hold;
                if flush_len > 0 {
                    think_out.push_str(&self.pending[..flush_len]);
                    self.pending.drain(..flush_len);
                }
                break;
            }
        }

        (think_out, vis_out)
    }

    pub fn finish(&mut self) -> (String, String) {
        let tail = std::mem::take(&mut self.pending);
        if self.in_think {
            (tail, String::new())
        } else {
            (String::new(), tail)
        }
    }
}

fn consume_sse_lines(buf: &mut Vec<u8>, chunk: &[u8]) -> Vec<String> {
    buf.extend_from_slice(chunk);
    let mut lines = Vec::new();
    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
        let raw_line: Vec<u8> = buf.drain(..=pos).collect();
        let s = String::from_utf8_lossy(&raw_line)
            .trim_end_matches(['\r', '\n'])
            .to_string();
        lines.push(s);
    }
    lines
}

fn classify_tool_outcome(name: &str, result: &str) -> (bool, bool, String) {
    let lower = result.trim().to_ascii_lowercase();
    let is_perm_blocked =
        lower.contains("[permission_blocked]") || lower.contains("blocked by dashboard permissions");
    let is_denied = lower.contains("cancelled by user")
        || lower.contains("denied by user")
        || is_perm_blocked;
    let is_err = !is_denied
        && (lower.starts_with("error")
            || lower.starts_with("blocked")
            || lower.starts_with("tool error")
            || lower.contains("failed:")
            || lower.contains("aborted")
            || lower.contains("did not receive")
            || lower.contains("could not")
            || lower.contains("unable to")
            || lower.contains("no open browser tab")
            || lower.contains("no visible window"));
    let clipped: String = result.trim().chars().take(180).collect();
    let summary = if is_perm_blocked {
        format!("{}: {}", name, clipped)
    } else if is_denied {
        format!("{}: cancelled by user", name)
    } else {
        format!("{}: {}", name, clipped)
    };
    (is_err, is_denied, summary)
}

fn http_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

pub type ToolExec =
    Arc<dyn Fn(String, Value) -> Pin<Box<dyn Future<Output = String> + Send>> + Send + Sync>;
pub type StatusCb<'a> =
    Box<dyn FnMut(String, Value) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + 'a>;

fn resolve_key(cfg: &LLMConfig) -> String {
    if !cfg.api_key.is_empty() {
        return cfg.api_key.clone();
    }
    let var = match cfg.provider.as_str() {
        "gemini" => "GEMINI_API_KEY",
        "openai" | "custom" => "OPENAI_API_KEY",
        "openrouter" => "OPENROUTER_API_KEY",
        "anthropic" => "ANTHROPIC_API_KEY",
        _ => "",
    };
    if var.is_empty() {
        String::new()
    } else {
        std::env::var(var).unwrap_or_default()
    }
}

fn resolve_base_url(cfg: &LLMConfig) -> String {
    if !cfg.base_url.trim().is_empty() {
        return cfg.base_url.trim().trim_end_matches('/').to_string();
    }
    match cfg.provider.as_str() {
        "openai" => "https://api.openai.com/v1",
        "openrouter" => "https://openrouter.ai/api/v1",
        "ollama" => "http://localhost:11434/v1",
        "custom" => "http://localhost:1234/v1",
        "gemini" => "https://generativelanguage.googleapis.com/v1beta",
        "anthropic" => "https://api.anthropic.com/v1",
        _ => "https://api.openai.com/v1",
    }
    .to_string()
}

async fn emit_thought(
    on_status: &mut StatusCb<'_>,
    raw_thought: &str,
    provider: &str,
    had_native: &mut bool,
) {
    let trimmed = raw_thought.trim();
    if trimmed.is_empty() {
        return;
    }
    *had_native = true;
    let (redacted, _) = guardrails::redact_secrets_only(trimmed);
    on_status(
        "thinking_thought".to_string(),
        json!({"text": redacted, "source": provider}),
    )
    .await;
}

pub async fn complete_json_prompt_with_usage(
    cfg: &LLMConfig,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<(String, LlmUsage), String> {
    let base = resolve_base_url(cfg);
    let key = resolve_key(cfg);
    let client = http_client();

    match cfg.provider.as_str() {
        "gemini" => {
            if key.is_empty() {
                return Err("Gemini API key is not configured.".to_string());
            }
            let url = format!("{}/models/{}:generateContent?key={}", base, cfg.model, key);
            let payload = json!({
                "systemInstruction": {"parts": [{"text": system_prompt}]},
                "contents": [{"role": "user", "parts": [{"text": user_prompt}]}],
                "generationConfig": {"temperature": 0.1}
            });
            let resp = client.post(&url).json(&payload).send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                let code = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                return Err(format_provider_error("Gemini", code, &body));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            let usage = LlmUsage {
                prompt_tokens: data.pointer("/usageMetadata/promptTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: data.pointer("/usageMetadata/candidatesTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
                thoughts_tokens: data.pointer("/usageMetadata/thoughtsTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
            };
            let parts = data["candidates"][0]["content"]["parts"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let text: Vec<String> = parts
                .iter()
                .filter(|p| !p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false))
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
                .collect();
            Ok((text.join("\n").trim().to_string(), usage))
        }
        "anthropic" => {
            if key.is_empty() {
                return Err("Anthropic API key is not configured.".to_string());
            }
            let payload = json!({
                "model": cfg.model,
                "max_tokens": 512,
                "system": system_prompt,
                "messages": [{"role": "user", "content": user_prompt}],
                "temperature": 0.1
            });
            let resp = client
                .post(format!("{}/messages", base))
                .header("x-api-key", &key)
                .header("anthropic-version", "2023-06-01")
                .json(&payload)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Anthropic HTTP {}", resp.status()));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            let usage = LlmUsage {
                prompt_tokens: data.pointer("/usage/input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: data.pointer("/usage/output_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                thoughts_tokens: 0,
            };
            let blocks = data["content"].as_array().cloned().unwrap_or_default();
            let text: Vec<String> = blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str().map(|s| s.to_string()))
                .collect();
            Ok((text.join("\n").trim().to_string(), usage))
        }
        _ => {
            let payload = json!({
                "model": cfg.model,
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": user_prompt}
                ],
                "temperature": 0.1
            });
            let mut req = client.post(format!("{}/chat/completions", base)).json(&payload);
            if !key.is_empty() {
                req = req.bearer_auth(&key);
            }
            if cfg.provider == "openrouter" {
                req = req
                    .header("HTTP-Referer", "https://miko-assistant.pages.dev")
                    .header("X-Title", "MIKO");
            }
            let resp = req.send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            let usage = LlmUsage {
                prompt_tokens: data.pointer("/usage/prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: data.pointer("/usage/completion_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                thoughts_tokens: data.pointer("/usage/completion_tokens_details/reasoning_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            };
            let raw = data["choices"][0]["message"]["content"].as_str().unwrap_or("");
            let (_, clean) = split_think_tags(raw);
            Ok((clean, usage))
        }
    }
}

pub async fn complete_visual_html_with_usage(
    cfg: &LLMConfig,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<(String, LlmUsage), String> {
    let base = resolve_base_url(cfg);
    let key = resolve_key(cfg);
    let client = http_client();
    let timeout = std::time::Duration::from_secs(45);

    match cfg.provider.as_str() {
        "gemini" => {
            if key.is_empty() {
                return Err("Gemini API key is not configured.".to_string());
            }
            let url = format!("{}/models/{}:generateContent?key={}", base, cfg.model, key);
            let payload = json!({
                "systemInstruction": {"parts": [{"text": system_prompt}]},
                "contents": [{"role": "user", "parts": [{"text": user_prompt}]}],
                "generationConfig": {"temperature": 0.35, "maxOutputTokens": 8192}
            });
            let resp = client
                .post(&url)
                .timeout(timeout)
                .json(&payload)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                let code = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                return Err(format_provider_error("Gemini", code, &body));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            let usage = LlmUsage {
                prompt_tokens: data.pointer("/usageMetadata/promptTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: data.pointer("/usageMetadata/candidatesTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
                thoughts_tokens: data.pointer("/usageMetadata/thoughtsTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
            };
            let parts = data["candidates"][0]["content"]["parts"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let text: Vec<String> = parts
                .iter()
                .filter(|p| !p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false))
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
                .collect();
            Ok((text.join("\n").trim().to_string(), usage))
        }
        "anthropic" => {
            if key.is_empty() {
                return Err("Anthropic API key is not configured.".to_string());
            }
            let payload = json!({
                "model": cfg.model,
                "max_tokens": 8192,
                "system": system_prompt,
                "messages": [{"role": "user", "content": user_prompt}],
                "temperature": 0.35
            });
            let resp = client
                .post(format!("{}/messages", base))
                .timeout(timeout)
                .header("x-api-key", &key)
                .header("anthropic-version", "2023-06-01")
                .json(&payload)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Anthropic HTTP {}", resp.status()));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            let usage = LlmUsage {
                prompt_tokens: data.pointer("/usage/input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: data.pointer("/usage/output_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                thoughts_tokens: 0,
            };
            let blocks = data["content"].as_array().cloned().unwrap_or_default();
            let text: Vec<String> = blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str().map(|s| s.to_string()))
                .collect();
            Ok((text.join("\n").trim().to_string(), usage))
        }
        _ => {
            let payload = json!({
                "model": cfg.model,
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": user_prompt}
                ],
                "temperature": 0.35,
                "max_tokens": 8192
            });
            let mut req = client
                .post(format!("{}/chat/completions", base))
                .timeout(timeout)
                .json(&payload);
            if !key.is_empty() {
                req = req.bearer_auth(&key);
            }
            if cfg.provider == "openrouter" {
                req = req
                    .header("HTTP-Referer", "https://miko-assistant.pages.dev")
                    .header("X-Title", "MIKO");
            }
            let resp = req.send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            let usage = LlmUsage {
                prompt_tokens: data.pointer("/usage/prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: data.pointer("/usage/completion_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                thoughts_tokens: data.pointer("/usage/completion_tokens_details/reasoning_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            };
            let raw = data["choices"][0]["message"]["content"].as_str().unwrap_or("");
            let (_, clean) = split_think_tags(raw);
            Ok((clean, usage))
        }
    }
}

async fn emit_reply_chunk(
    on_status: &mut StatusCb<'_>,
    raw_visible_acc: &str,
    guardrails_cfg: &GuardrailsConfig,
) {
    let clean = guardrails::sanitize_output(raw_visible_acc, guardrails_cfg, false, &[]).text;
    on_status("reply_chunk".to_string(), json!({"text": clean})).await;
}

async fn execute_tool_batch(
    calls: Vec<(String, String, Value)>,
    exec_tool: &ToolExec,
    perms: &PermissionsConfig,
    guardrails_cfg: &GuardrailsConfig,
    abort_actions: &Arc<AtomicBool>,
    breaker: &mut LoopBreaker,
    had_tool_error: &mut bool,
    had_user_denial: &mut bool,
    tool_events: &mut Vec<String>,
    failed_tools: &mut Vec<String>,
    had_native_thinking: bool,
    prompt_tokens: Option<u64>,
    output_tokens: Option<u64>,
    thoughts_tokens: Option<u64>,
    tool_steps: usize,
    on_status: &mut StatusCb<'_>,
) -> Result<Vec<(String, String, String)>, AgentTurnResult> {
    if breaker.has_permission_block() && !calls.is_empty() {
        return Err(aborted_result(
            "That action is blocked by your MIKO Dashboard permissions. Update it in MIKO Dashboard -> Permissions & Safety to allow it.",
            *had_tool_error,
            *had_user_denial,
            false,
            tool_events.clone(),
            failed_tools.clone(),
            had_native_thinking,
            prompt_tokens,
            output_tokens,
            thoughts_tokens,
            tool_steps,
        ));
    }

    let can_parallel = calls.len() > 1
        && calls
            .iter()
            .all(|(_, name, _)| tools::is_parallel_safe_read_tool(name, perms));

    let raw_outcomes: Vec<(String, String, String, String)> = if can_parallel {
        if abort_actions.load(Ordering::SeqCst) {
            return Err(aborted_result(
                "Stopped the current task.",
                *had_tool_error,
                *had_user_denial,
                false,
                tool_events.clone(),
                failed_tools.clone(),
                had_native_thinking,
                prompt_tokens,
                output_tokens,
                thoughts_tokens,
                tool_steps,
            ));
        }
        for (_, name, _) in &calls {
            on_status("tool_call".to_string(), json!({"name": name})).await;
        }
        let mut join_set = tokio::task::JoinSet::new();
        for (idx, (id, name, args)) in calls.into_iter().enumerate() {
            let args_str = args.to_string();
            let exec_fn = exec_tool.clone();
            join_set.spawn(async move {
                let res = exec_fn(name.clone(), args).await;
                (idx, id, name, args_str, res)
            });
        }
        let mut ordered: Vec<(usize, String, String, String, String)> = Vec::new();
        while let Some(joined) = join_set.join_next().await {
            if let Ok(item) = joined {
                ordered.push(item);
            }
        }
        ordered.sort_by_key(|x| x.0);
        ordered
            .into_iter()
            .map(|(_, id, name, args_str, res)| (id, name, args_str, res))
            .collect()
    } else {
        let mut seq_out = Vec::with_capacity(calls.len());
        for (id, name, args) in calls {
            if abort_actions.load(Ordering::SeqCst) {
                return Err(aborted_result(
                    "Stopped the current task.",
                    *had_tool_error,
                    *had_user_denial,
                    false,
                    tool_events.clone(),
                    failed_tools.clone(),
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    thoughts_tokens,
                    tool_steps,
                ));
            }
            let args_str = args.to_string();
            on_status("tool_call".to_string(), json!({"name": name})).await;
            let res = exec_tool(name.clone(), args).await;
            seq_out.push((id, name, args_str, res));
        }
        seq_out
    };

    let mut wrapped_results = Vec::with_capacity(raw_outcomes.len());
    for (id, name, args_str, result) in raw_outcomes {
        let (is_err, is_denied, summary) = classify_tool_outcome(&name, &result);
        if is_err {
            *had_tool_error = true;
            failed_tools.push(summary.clone());
        }
        if is_denied {
            *had_user_denial = true;
            failed_tools.push(summary.clone());
        }
        tool_events.push(summary.clone());
        on_status(
            "tool_result".to_string(),
            json!({"name": name, "ok": !is_err && !is_denied, "denied": is_denied, "summary": summary}),
        )
        .await;
        if abort_actions.load(Ordering::SeqCst) {
            return Err(aborted_result(
                "Stopped the current task.",
                *had_tool_error,
                *had_user_denial,
                false,
                tool_events.clone(),
                failed_tools.clone(),
                had_native_thinking,
                prompt_tokens,
                output_tokens,
                thoughts_tokens,
                tool_steps,
            ));
        }
        if result.contains("[PERMISSION_BLOCKED]") {
            if let Some(block_stop_msg) = breaker.record_permission_block() {
                return Err(aborted_result(
                    &block_stop_msg,
                    *had_tool_error,
                    *had_user_denial,
                    false,
                    tool_events.clone(),
                    failed_tools.clone(),
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    thoughts_tokens,
                    tool_steps,
                ));
            }
        }
        if let Some(loop_msg) = breaker.record(&name, &args_str, is_err) {
            return Err(aborted_result(
                &loop_msg,
                *had_tool_error,
                *had_user_denial,
                true,
                tool_events.clone(),
                failed_tools.clone(),
                had_native_thinking,
                prompt_tokens,
                output_tokens,
                thoughts_tokens,
                tool_steps,
            ));
        }
        let wrapped = guardrails::wrap_untrusted_tool_output(
            &name,
            &result,
            guardrails_cfg.block_prompt_injection,
        );
        wrapped_results.push((id, name, wrapped));
    }

    Ok(wrapped_results)
}

pub fn can_short_circuit_action_turn(
    user_prompt: &str,
    results: &[(String, String, String)],
    had_tool_error: bool,
    had_user_denial: bool,
) -> bool {
    if had_tool_error || had_user_denial || results.is_empty() {
        return false;
    }
    let is_direct_action = |name: &str| {
        matches!(
            name,
            "click_text"
                | "ui_click"
                | "mouse_click"
                | "mouse_drag"
                | "mouse_scroll"
                | "manage_window"
                | "press_hotkey"
                | "type_text"
                | "switch_browser_tab"
                | "close_browser_tab"
                | "focus_window"
                | "media_control"
                | "play_music"
                | "open_app_or_url"
        )
    };
    for (_id, name, wrapped) in results {
        if !is_direct_action(name) {
            return false;
        }
        let lower_res = wrapped.to_ascii_lowercase();
        if lower_res.contains("warning:")
            || lower_res.contains("multiple ")
            || lower_res.contains("not found")
            || lower_res.contains("no ocr")
            || lower_res.contains("no browser tab")
            || lower_res.contains("no open browser tab")
            || lower_res.contains("no visible window")
            || lower_res.contains("aborted")
            || lower_res.contains("did not receive")
            || lower_res.contains("could not")
            || lower_res.contains("unable to")
            || lower_res.contains("windows kept the current window focused")
            || lower_res.contains("error")
            || lower_res.contains("failed")
            || lower_res.contains("[permission_blocked]")
        {
            return false;
        }
    }
    let lp = format!(" {} ", user_prompt.trim().to_ascii_lowercase());
    let multi_or_question = [
        "?",
        " and ",
        " then ",
        " after ",
        " also ",
        "tell me",
        " what ",
        " why ",
        " how ",
        " who ",
        " when ",
        " where ",
        "summarize",
        "explain",
        "compare",
        " read ",
        " check ",
        " list ",
        " find ",
        " search ",
    ];
    if multi_or_question.iter().any(|k| lp.contains(k)) {
        return false;
    }
    true
}

pub async fn run_agent_turn(
    cfg: &LLMConfig,
    guardrails_cfg: &GuardrailsConfig,
    perms: &PermissionsConfig,
    system_prompt: &str,
    dynamic_context: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    thinking_open: bool,
    abort_actions: Arc<AtomicBool>,
    exec_tool: ToolExec,
    mut on_status: StatusCb<'_>,
) -> Result<AgentTurnResult, String> {
    let started = std::time::Instant::now();
    let latest_user_prompt = history
        .iter()
        .rev()
        .find(|(r, _)| r == "user")
        .map(|(_, c)| c.as_str())
        .unwrap_or("");
    let effective_history = attach_dynamic_context_to_history(history, dynamic_context);
    let mut res = match cfg.provider.as_str() {
        "gemini" => {
            run_gemini(
                cfg,
                guardrails_cfg,
                perms,
                system_prompt,
                latest_user_prompt,
                &effective_history,
                tools_schema,
                thinking_open,
                abort_actions,
                &exec_tool,
                &mut on_status,
            )
            .await?
        }
        "anthropic" => {
            run_anthropic(
                cfg,
                guardrails_cfg,
                perms,
                system_prompt,
                latest_user_prompt,
                &effective_history,
                tools_schema,
                abort_actions,
                &exec_tool,
                &mut on_status,
            )
            .await?
        }
        _ => {
            run_openai_compat(
                cfg,
                guardrails_cfg,
                perms,
                system_prompt,
                latest_user_prompt,
                &effective_history,
                tools_schema,
                thinking_open,
                abort_actions,
                &exec_tool,
                &mut on_status,
            )
            .await?
        }
    };
    res.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(res)
}

async fn run_openai_compat(
    cfg: &LLMConfig,
    guardrails_cfg: &GuardrailsConfig,
    perms: &PermissionsConfig,
    system_prompt: &str,
    latest_user_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    thinking_open: bool,
    abort_actions: Arc<AtomicBool>,
    exec_tool: &ToolExec,
    on_status: &mut StatusCb<'_>,
) -> Result<AgentTurnResult, String> {
    let base = resolve_base_url(cfg);
    let key = resolve_key(cfg);
    let client = http_client();

    let mut messages = vec![json!({"role": "system", "content": system_prompt})];
    for (r, c) in history {
        messages.push(json!({"role": r, "content": c}));
    }
    let openai_tools: Vec<Value> = tools_schema
        .iter()
        .map(|t| json!({"type": "function", "function": t}))
        .collect();

    let mut had_tool_error = false;
    let mut had_user_denial = false;
    let mut tool_events = Vec::new();
    let mut failed_tools = Vec::new();
    let mut had_native_thinking = false;
    let mut total_prompt: u64 = 0;
    let mut total_output: u64 = 0;
    let mut total_thoughts: u64 = 0;
    let mut saw_usage = false;
    let mut total_tool_steps: usize = 0;
    let mut breaker = LoopBreaker::new();

    for _ in 0..cfg.max_tool_steps {
        let cur_p = if saw_usage { Some(total_prompt) } else { None };
        let cur_o = if saw_usage { Some(total_output) } else { None };
        let cur_t = if saw_usage && total_thoughts > 0 { Some(total_thoughts) } else { None };

        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                cur_p,
                cur_o,
                cur_t,
                total_tool_steps,
            ));
        }

        let mut payload = json!({
            "model": cfg.model,
            "messages": messages,
            "temperature": cfg.temperature,
            "stream": true
        });
        if matches!(cfg.provider.as_str(), "openai" | "openrouter") {
            payload["stream_options"] = json!({"include_usage": true});
        }
        if cfg.provider == "openrouter" && thinking_open {
            payload["include_reasoning"] = json!(true);
        }
        if !openai_tools.is_empty() {
            payload["tools"] = Value::Array(openai_tools.clone());
        }
        let mut req = client.post(format!("{}/chat/completions", base)).json(&payload);
        if !key.is_empty() {
            req = req.bearer_auth(&key);
        }
        if cfg.provider == "openrouter" {
            req = req
                .header("HTTP-Referer", "https://miko-assistant.pages.dev")
                .header("X-Title", "MIKO");
        }

        let mut streamed_ok = false;
        let mut msg_content = String::new();
        let mut msg_thought = String::new();
        let mut tc_acc: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
        let mut step_prompt: u64 = 0;
        let mut step_output: u64 = 0;
        let mut step_thoughts: u64 = 0;
        let mut step_saw_usage = false;

        if let Ok(mut resp) = req.send().await {
            if resp.status().is_success() {
                let is_sse = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(|ct| ct.to_ascii_lowercase().contains("text/event-stream"))
                    .unwrap_or(false);

                if is_sse {
                    let mut byte_buf = Vec::new();
                    let mut splitter = StreamThinkSplitter::new();
                    let mut visible_acc = String::new();
                    let mut saw_sse_event = false;

                    'sse_loop: while let Ok(Some(chunk)) = resp.chunk().await {
                        if abort_actions.load(Ordering::SeqCst) {
                            return Ok(aborted_result(
                                "Stopped the current task.",
                                had_tool_error,
                                had_user_denial,
                                false,
                                tool_events,
                                failed_tools,
                                had_native_thinking,
                                cur_p,
                                cur_o,
                                cur_t,
                                total_tool_steps,
                            ));
                        }
                        for line in consume_sse_lines(&mut byte_buf, &chunk) {
                            let Some(data_str) = line.strip_prefix("data:").map(|s| s.trim()) else {
                                continue;
                            };
                            if data_str == "[DONE]" {
                                streamed_ok = true;
                                break 'sse_loop;
                            }
                            let Ok(ev) = serde_json::from_str::<Value>(data_str) else {
                                continue;
                            };
                            saw_sse_event = true;
                            if let Some(u) = ev.get("usage") {
                                if !u.is_null() {
                                    if let Some(v) = u.get("prompt_tokens").and_then(|v| v.as_u64()) {
                                        step_prompt = v;
                                        step_saw_usage = true;
                                    }
                                    if let Some(v) = u.get("completion_tokens").and_then(|v| v.as_u64()) {
                                        step_output = v;
                                        step_saw_usage = true;
                                    }
                                    if let Some(v) = u.pointer("/completion_tokens_details/reasoning_tokens").and_then(|v| v.as_u64()) {
                                        step_thoughts = v;
                                    }
                                }
                            }
                            let delta = &ev["choices"][0]["delta"];
                            if let Some(r) = delta
                                .get("reasoning")
                                .or_else(|| delta.get("reasoning_content"))
                                .and_then(|v| v.as_str())
                            {
                                if !r.is_empty() {
                                    msg_thought.push_str(r);
                                }
                            }
                            if let Some(details) = delta.get("reasoning_details").and_then(|v| v.as_array()) {
                                for d in details {
                                    if let Some(t) = d.get("text").or_else(|| d.get("summary")).and_then(|v| v.as_str()) {
                                        msg_thought.push_str(t);
                                    }
                                }
                            }
                            if let Some(c) = delta.get("content").and_then(|v| v.as_str()) {
                                if !c.is_empty() {
                                    msg_content.push_str(c);
                                    let (td, vd) = splitter.push(c);
                                    if !td.is_empty() {
                                        msg_thought.push_str(&td);
                                    }
                                    if !vd.is_empty() {
                                        visible_acc.push_str(&vd);
                                        emit_reply_chunk(on_status, &visible_acc, guardrails_cfg).await;
                                    }
                                }
                            }
                            if let Some(tcs) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                                for tc in tcs {
                                    let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                                    let entry = tc_acc.entry(idx).or_insert_with(|| (String::new(), String::new(), String::new()));
                                    if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                                        entry.0 = id.to_string();
                                    }
                                    if let Some(n) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                                        entry.1.push_str(n);
                                    }
                                    if let Some(a) = tc.pointer("/function/arguments").and_then(|v| v.as_str()) {
                                        entry.2.push_str(a);
                                    }
                                }
                            }
                        }
                    }
                    let (td_tail, vd_tail) = splitter.finish();
                    if !td_tail.is_empty() {
                        msg_thought.push_str(&td_tail);
                    }
                    if !vd_tail.is_empty() {
                        visible_acc.push_str(&vd_tail);
                        emit_reply_chunk(on_status, &visible_acc, guardrails_cfg).await;
                    }
                    if saw_sse_event {
                        streamed_ok = true;
                        msg_content = visible_acc;
                    }
                }
            }
        }

        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                cur_p,
                cur_o,
                cur_t,
                total_tool_steps,
            ));
        }

        let (assistant_msg, calls): (Value, Vec<(String, String, Value)>) = if streamed_ok {
            if !msg_thought.trim().is_empty() {
                emit_thought(on_status, &msg_thought, &cfg.provider, &mut had_native_thinking).await;
            }
            let tc_json: Vec<Value> = tc_acc
                .iter()
                .map(|(_, (id, n, a))| {
                    json!({
                        "id": if id.is_empty() { n.clone() } else { id.clone() },
                        "type": "function",
                        "function": {"name": n, "arguments": a}
                    })
                })
                .collect();
            let mut m = json!({"role": "assistant", "content": msg_content.trim()});
            if !tc_json.is_empty() {
                m["tool_calls"] = Value::Array(tc_json);
            }
            let parsed_calls = tc_acc
                .into_values()
                .map(|(id, n, a)| {
                    let args_val = serde_json::from_str(&a).unwrap_or_else(|_| json!({}));
                    (if id.is_empty() { n.clone() } else { id }, n, args_val)
                })
                .collect();
            (m, parsed_calls)
        } else {
            payload["stream"] = json!(false);
            if let Some(obj) = payload.as_object_mut() {
                obj.remove("stream_options");
            }
            let mut req2 = client.post(format!("{}/chat/completions", base)).json(&payload);
            if !key.is_empty() {
                req2 = req2.bearer_auth(&key);
            }
            if cfg.provider == "openrouter" {
                req2 = req2
                    .header("HTTP-Referer", "https://miko-assistant.pages.dev")
                    .header("X-Title", "MIKO");
            }
            let resp2 = req2.send().await.map_err(|e| e.to_string())?;
            if !resp2.status().is_success() {
                return Err(format!("HTTP {}: {}", resp2.status(), resp2.text().await.unwrap_or_default()));
            }
            let data: Value = resp2.json().await.map_err(|e| e.to_string())?;
            if let Some(u) = data.get("usage") {
                if let Some(v) = u.get("prompt_tokens").and_then(|v| v.as_u64()) {
                    step_prompt = v;
                    step_saw_usage = true;
                }
                if let Some(v) = u.get("completion_tokens").and_then(|v| v.as_u64()) {
                    step_output = v;
                    step_saw_usage = true;
                }
                if let Some(v) = u.pointer("/completion_tokens_details/reasoning_tokens").and_then(|v| v.as_u64()) {
                    step_thoughts = v;
                }
            }
            let m = data["choices"][0]["message"].clone();
            if let Some(reason) = m
                .get("reasoning")
                .or_else(|| m.get("reasoning_content"))
                .and_then(|v| v.as_str())
            {
                emit_thought(on_status, reason, &cfg.provider, &mut had_native_thinking).await;
            }
            if let Some(details) = m.get("reasoning_details").and_then(|v| v.as_array()) {
                let chunks: Vec<String> = details
                    .iter()
                    .filter_map(|d| d.get("text").or_else(|| d.get("summary")).and_then(|v| v.as_str()).map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect();
                if !chunks.is_empty() {
                    emit_thought(on_status, &chunks.join("\n"), &cfg.provider, &mut had_native_thinking).await;
                }
            }
            let raw_content = m["content"].as_str().unwrap_or("");
            let (tagged_thought, clean_reply) = split_think_tags(raw_content);
            if let Some(t) = tagged_thought {
                emit_thought(on_status, &t, &cfg.provider, &mut had_native_thinking).await;
            }
            msg_content = clean_reply;
            let raw_tcs = m["tool_calls"].as_array().cloned().unwrap_or_default();
            let parsed_calls = raw_tcs
                .into_iter()
                .map(|tc| {
                    let name = tc["function"]["name"].as_str().unwrap_or("").to_string();
                    let args_val = match &tc["function"]["arguments"] {
                        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
                        v => v.clone(),
                    };
                    let id = tc["id"].as_str().unwrap_or(&name).to_string();
                    (id, name, args_val)
                })
                .collect();
            (m, parsed_calls)
        };

        if step_saw_usage {
            saw_usage = true;
            total_prompt += step_prompt;
            total_output += step_output;
            total_thoughts += step_thoughts;
        }
        let ret_p = if saw_usage { Some(total_prompt) } else { None };
        let ret_o = if saw_usage { Some(total_output) } else { None };
        let ret_t = if saw_usage && total_thoughts > 0 { Some(total_thoughts) } else { None };

        messages.push(assistant_msg);
        if calls.is_empty() {
            return Ok(AgentTurnResult {
                reply: msg_content.trim().to_string(),
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens: ret_p,
                output_tokens: ret_o,
                thoughts_tokens: ret_t,
                tool_steps: total_tool_steps,
            });
        }

        let results = match execute_tool_batch(
            calls,
            exec_tool,
            perms,
            guardrails_cfg,
            &abort_actions,
            &mut breaker,
            &mut had_tool_error,
            &mut had_user_denial,
            &mut tool_events,
            &mut failed_tools,
            had_native_thinking,
            ret_p,
            ret_o,
            ret_t,
            total_tool_steps,
            on_status,
        )
        .await
        {
            Ok(r) => r,
            Err(early) => return Ok(early),
        };

        total_tool_steps += results.len();
        if can_short_circuit_action_turn(latest_user_prompt, &results, had_tool_error, had_user_denial) {
            return Ok(AgentTurnResult {
                reply: "Done.".to_string(),
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens: ret_p,
                output_tokens: ret_o,
                thoughts_tokens: ret_t,
                tool_steps: total_tool_steps,
            });
        }
        for (id, _name, wrapped) in results {
            messages.push(json!({
                "role": "tool",
                "tool_call_id": id,
                "content": wrapped
            }));
        }
        compact_openai_tool_history(&mut messages, 16000);
    }
    Ok(aborted_result(
        "Reached maximum tool steps.",
        had_tool_error,
        had_user_denial,
        true,
        tool_events,
        failed_tools,
        had_native_thinking,
        if saw_usage { Some(total_prompt) } else { None },
        if saw_usage { Some(total_output) } else { None },
        if saw_usage && total_thoughts > 0 { Some(total_thoughts) } else { None },
        total_tool_steps,
    ))
}

pub fn sanitize_gemini_schema(schema: &Value) -> Value {
    let Some(obj) = schema.as_object() else {
        return json!({"type": "string"});
    };

    let mut out = serde_json::Map::new();
    let mut is_nullable = obj.get("nullable").and_then(|v| v.as_bool()).unwrap_or(false);

    if let Some(desc) = obj.get("description").and_then(|v| v.as_str()) {
        if !desc.is_empty() {
            out.insert("description".to_string(), json!(desc));
        }
    }

    // Handle JSON Schema `const` -> single-value string enum (omit empty string: Gemini rejects enum[i] == "")
    if let Some(cval) = obj.get("const") {
        let s = cval.as_str().map(|x| x.to_string()).unwrap_or_else(|| cval.to_string());
        out.insert("type".to_string(), json!("string"));
        if !s.is_empty() {
            out.insert("enum".to_string(), json!([s]));
        }
        if is_nullable {
            out.insert("nullable".to_string(), json!(true));
        }
        return Value::Object(out);
    }

    // Handle `anyOf` / `oneOf`, stripping null branches into `nullable: true`
    if let Some(union_arr) = obj
        .get("anyOf")
        .or_else(|| obj.get("oneOf"))
        .and_then(|v| v.as_array())
    {
        let mut non_null: Vec<Value> = Vec::new();
        for branch in union_arr {
            if branch.get("type").and_then(|t| t.as_str()) == Some("null") {
                is_nullable = true;
            } else {
                let sanitized = sanitize_gemini_schema(branch);
                if !non_null.contains(&sanitized) {
                    non_null.push(sanitized);
                }
            }
        }
        if non_null.len() == 1 {
            let mut single = non_null.into_iter().next().unwrap_or_else(|| json!({"type": "string"}));
            if let Some(m) = single.as_object_mut() {
                if let Some(desc) = out.get("description").cloned() {
                    m.entry("description".to_string()).or_insert(desc);
                }
                if is_nullable {
                    m.insert("nullable".to_string(), json!(true));
                }
            }
            return single;
        } else if !non_null.is_empty() {
            out.insert("anyOf".to_string(), Value::Array(non_null));
            if is_nullable {
                out.insert("nullable".to_string(), json!(true));
            }
            return Value::Object(out);
        }
    }

    // Resolve `type` (handles string OR array such as ["string", "null"])
    let mut resolved_type: Option<String> = None;
    if let Some(t) = obj.get("type") {
        if let Some(ts) = t.as_str() {
            if ts == "null" {
                is_nullable = true;
            } else {
                resolved_type = Some(ts.to_string());
            }
        } else if let Some(arr) = t.as_array() {
            for item in arr {
                if let Some(ts) = item.as_str() {
                    if ts == "null" {
                        is_nullable = true;
                    } else if resolved_type.is_none() {
                        resolved_type = Some(ts.to_string());
                    }
                }
            }
        }
    }

    // Recursively sanitize `properties`
    let mut prop_keys: Vec<String> = Vec::new();
    if let Some(props) = obj.get("properties").and_then(|v| v.as_object()) {
        let mut clean_props = serde_json::Map::new();
        for (k, v) in props {
            prop_keys.push(k.clone());
            clean_props.insert(k.clone(), sanitize_gemini_schema(v));
        }
        out.insert("properties".to_string(), Value::Object(clean_props));
        if resolved_type.is_none() {
            resolved_type = Some("object".to_string());
        }
    }

    // Filter `required` to keys that actually exist in `properties`
    if let Some(req) = obj.get("required").and_then(|v| v.as_array()) {
        let filtered: Vec<Value> = req
            .iter()
            .filter_map(|r| r.as_str())
            .filter(|r| prop_keys.iter().any(|k| k == r))
            .map(|r| json!(r))
            .collect();
        if !filtered.is_empty() {
            out.insert("required".to_string(), Value::Array(filtered));
        }
    }

    // Recursively sanitize `items`
    if let Some(items) = obj.get("items") {
        if let Some(first) = items.as_array().and_then(|a| a.first()) {
            out.insert("items".to_string(), sanitize_gemini_schema(first));
        } else {
            out.insert("items".to_string(), sanitize_gemini_schema(items));
        }
        if resolved_type.is_none() {
            resolved_type = Some("array".to_string());
        }
    }

    // Handle `enum` (Gemini expects non-empty string values; empty "" causes HTTP 400)
    if let Some(enum_arr) = obj.get("enum").and_then(|v| v.as_array()) {
        let mut vals: Vec<Value> = Vec::new();
        for v in enum_arr {
            match v {
                Value::Null => {
                    is_nullable = true;
                }
                Value::String(s) => {
                    if !s.is_empty() {
                        let jv = json!(s);
                        if !vals.contains(&jv) {
                            vals.push(jv);
                        }
                    }
                }
                other => {
                    let s = other.to_string();
                    if !s.is_empty() {
                        let jv = json!(s);
                        if !vals.contains(&jv) {
                            vals.push(jv);
                        }
                    }
                }
            }
        }
        if !vals.is_empty() {
            out.insert("enum".to_string(), Value::Array(vals));
            resolved_type = Some("string".to_string());
        } else if resolved_type.is_none() {
            resolved_type = Some("string".to_string());
        }
    }

    // Keep only Gemini-supported `format` values
    if let Some(fmt) = obj.get("format").and_then(|v| v.as_str()) {
        if matches!(fmt, "enum" | "date-time" | "float" | "double" | "int32" | "int64") {
            out.insert("format".to_string(), json!(fmt));
        }
    }

    let final_type = resolved_type.unwrap_or_else(|| "string".to_string());
    let allowed_num_keys: &[&str] = match final_type.as_str() {
        "array" => &["minItems", "maxItems"],
        "string" => &["minLength", "maxLength"],
        "number" | "integer" => &["minimum", "maximum"],
        _ => &[],
    };
    for &num_key in allowed_num_keys {
        if let Some(v) = obj.get(num_key).filter(|n| n.is_number()) {
            out.insert(num_key.to_string(), v.clone());
        }
    }
    if final_type == "array" && !out.contains_key("items") {
        out.insert("items".to_string(), json!({"type": "string"}));
    }
    out.insert("type".to_string(), json!(final_type));
    if is_nullable {
        out.insert("nullable".to_string(), json!(true));
    }

    Value::Object(out)
}

pub fn sanitize_gemini_parameters(params: &Value) -> Value {
    let mut sanitized = sanitize_gemini_schema(params);
    if let Some(m) = sanitized.as_object_mut() {
        m.insert("type".to_string(), json!("object"));
        if !m.contains_key("properties") {
            m.insert("properties".to_string(), json!({}));
        }
    } else {
        sanitized = json!({"type": "object", "properties": {}});
    }
    sanitized
}

async fn run_gemini(
    cfg: &LLMConfig,
    guardrails_cfg: &GuardrailsConfig,
    perms: &PermissionsConfig,
    system_prompt: &str,
    latest_user_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    thinking_open: bool,
    abort_actions: Arc<AtomicBool>,
    exec_tool: &ToolExec,
    on_status: &mut StatusCb<'_>,
) -> Result<AgentTurnResult, String> {
    let key = resolve_key(cfg);
    if key.is_empty() {
        return Err("Gemini API key is not configured. Open Settings or Setup Wizard.".to_string());
    }
    let base = resolve_base_url(cfg);
    let stream_url = format!("{}/models/{}:streamGenerateContent?alt=sse&key={}", base, cfg.model, key);
    let url = format!("{}/models/{}:generateContent?key={}", base, cfg.model, key);
    let client = http_client();

    let merged_history = merge_consecutive_turns(history);
    let mut contents: Vec<Value> = merged_history
        .iter()
        .map(|(r, c)| {
            let role = if r == "assistant" { "model" } else { "user" };
            json!({"role": role, "parts": [{"text": c}]})
        })
        .collect();

    let mut had_tool_error = false;
    let mut had_user_denial = false;
    let mut tool_events = Vec::new();
    let mut failed_tools = Vec::new();
    let mut had_native_thinking = false;
    let mut total_prompt: u64 = 0;
    let mut total_output: u64 = 0;
    let mut total_thoughts: u64 = 0;
    let mut saw_usage = false;
    let mut total_tool_steps: usize = 0;
    let mut breaker = LoopBreaker::new();
    let lower_model = cfg.model.to_ascii_lowercase();
    let is_gemini_3 = lower_model.contains("gemini-3");
    let is_lite = lower_model.contains("lite");
    let wants_thoughts = lower_model.contains("2.5") || is_gemini_3 || lower_model.contains("thinking");

    for step_idx in 0..cfg.max_tool_steps {
        let cur_p = if saw_usage { Some(total_prompt) } else { None };
        let cur_o = if saw_usage { Some(total_output) } else { None };
        let cur_t = if saw_usage && total_thoughts > 0 { Some(total_thoughts) } else { None };

        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                cur_p,
                cur_o,
                cur_t,
                total_tool_steps,
            ));
        }

        let mut gen_cfg = json!({"temperature": cfg.temperature});
        if thinking_open && wants_thoughts {
            gen_cfg["thinkingConfig"] = json!({"includeThoughts": true, "thinkingBudget": 512});
        } else if !thinking_open && is_gemini_3 && !is_lite {
            gen_cfg["thinkingConfig"] = json!({"thinkingBudget": 256});
        }
        let mut payload = json!({
            "systemInstruction": {"parts": [{"text": system_prompt}]},
            "contents": contents,
            "generationConfig": gen_cfg,
            "safetySettings": guardrails::gemini_safety_settings(&guardrails_cfg.profile)
        });
        if !tools_schema.is_empty() {
            let gemini_decls: Vec<Value> = tools_schema
                .iter()
                .map(|t| {
                    let mut decl = serde_json::Map::new();
                    decl.insert("name".to_string(), t["name"].clone());
                    decl.insert(
                        "description".to_string(),
                        t.get("description").cloned().unwrap_or_else(|| json!("")),
                    );
                    if let Some(params) = t.get("parameters") {
                        decl.insert("parameters".to_string(), sanitize_gemini_parameters(params));
                    }
                    Value::Object(decl)
                })
                .collect();
            payload["tools"] = json!([{"functionDeclarations": gemini_decls}]);
        }

        on_status(
            "llm_status".to_string(),
            json!({
                "title": "Contacting Model",
                "body": format!("Sending request to gemini:{} (step {})...", cfg.model, step_idx + 1)
            }),
        )
        .await;

        let mut streamed_ok = false;
        let mut collected_parts: Vec<Value> = Vec::new();
        let mut visible_acc = String::new();
        let mut thought_acc = String::new();
        let mut step_prompt: u64 = 0;
        let mut step_output: u64 = 0;
        let mut step_thoughts: u64 = 0;
        let mut step_saw_usage = false;
        let mut allow_nonstream_fallback = false;

        for attempt in 0..3usize {
            if abort_actions.load(Ordering::SeqCst) {
                return Ok(aborted_result(
                    "Stopped the current task.",
                    had_tool_error,
                    had_user_denial,
                    false,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    cur_p,
                    cur_o,
                    cur_t,
                    total_tool_steps,
                ));
            }

            collected_parts.clear();
            visible_acc.clear();
            thought_acc.clear();
            step_prompt = 0;
            step_output = 0;
            step_thoughts = 0;
            step_saw_usage = false;

            let send_res = tokio::time::timeout(
                Duration::from_secs(24),
                client.post(&stream_url).json(&payload).send(),
            )
            .await;

            match send_res {
                Ok(Ok(mut resp)) => {
                    if !resp.status().is_success() {
                        let code = resp.status().as_u16();
                        let body = resp.text().await.unwrap_or_default();
                        let formatted = format_provider_error("Gemini", code, &body);
                        if !is_retryable_status(code) {
                            return Err(formatted);
                        }
                        if attempt < 2 {
                            let delay_ms = if attempt == 0 { 1200 } else { 2500 };
                            on_status(
                                "llm_status".to_string(),
                                json!({
                                    "title": "Retrying Model",
                                    "body": format!(
                                        "Gemini HTTP {} (temporary overload) — retrying in {:.1}s (attempt {}/3)...",
                                        code,
                                        delay_ms as f64 / 1000.0,
                                        attempt + 2
                                    )
                                }),
                            )
                            .await;
                            if sleep_abortable(delay_ms, &abort_actions).await {
                                return Ok(aborted_result(
                                    "Stopped the current task.",
                                    had_tool_error,
                                    had_user_denial,
                                    false,
                                    tool_events,
                                    failed_tools,
                                    had_native_thinking,
                                    cur_p,
                                    cur_o,
                                    cur_t,
                                    total_tool_steps,
                                ));
                            }
                            continue;
                        }
                        return Err(formatted);
                    }

                    let mut byte_buf = Vec::new();
                    let mut splitter = StreamThinkSplitter::new();
                    let mut saw_sse_event = false;
                    let mut stream_err: Option<String> = None;

                    loop {
                        match tokio::time::timeout(Duration::from_secs(25), resp.chunk()).await {
                            Ok(Ok(Some(chunk))) => {
                                if abort_actions.load(Ordering::SeqCst) {
                                    return Ok(aborted_result(
                                        "Stopped the current task.",
                                        had_tool_error,
                                        had_user_denial,
                                        false,
                                        tool_events,
                                        failed_tools,
                                        had_native_thinking,
                                        cur_p,
                                        cur_o,
                                        cur_t,
                                        total_tool_steps,
                                    ));
                                }
                                for line in consume_sse_lines(&mut byte_buf, &chunk) {
                                    let Some(data_str) = line.strip_prefix("data:").map(|s| s.trim()) else {
                                        continue;
                                    };
                                    let Ok(ev) = serde_json::from_str::<Value>(data_str) else {
                                        continue;
                                    };
                                    if let Some(err_obj) = ev.get("error") {
                                        let code = err_obj.get("code").and_then(|v| v.as_u64()).unwrap_or(500) as u16;
                                        let msg = err_obj.get("message").and_then(|v| v.as_str()).unwrap_or("");
                                        let formatted = format_provider_error("Gemini", code, &ev.to_string());
                                        if !is_retryable_status(code) {
                                            return Err(formatted);
                                        }
                                        stream_err = Some(if msg.is_empty() { formatted } else { msg.to_string() });
                                        break;
                                    }
                                    saw_sse_event = true;
                                    if let Some(u) = ev.get("usageMetadata") {
                                        if let Some(v) = u.get("promptTokenCount").and_then(|v| v.as_u64()) {
                                            step_prompt = v;
                                            step_saw_usage = true;
                                        }
                                        if let Some(v) = u.get("candidatesTokenCount").and_then(|v| v.as_u64()) {
                                            step_output = v;
                                            step_saw_usage = true;
                                        }
                                        if let Some(v) = u.get("thoughtsTokenCount").and_then(|v| v.as_u64()) {
                                            step_thoughts = v;
                                        }
                                    }
                                    if let Some(parts) = ev["candidates"][0]["content"]["parts"].as_array() {
                                        for p in parts {
                                            collected_parts.push(p.clone());
                                            if p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false) {
                                                if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                                                    thought_acc.push_str(t);
                                                }
                                            } else if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                                                let (td, vd) = splitter.push(t);
                                                if !td.is_empty() {
                                                    thought_acc.push_str(&td);
                                                }
                                                if !vd.is_empty() {
                                                    visible_acc.push_str(&vd);
                                                    emit_reply_chunk(on_status, &visible_acc, guardrails_cfg).await;
                                                }
                                            }
                                        }
                                    }
                                }
                                if stream_err.is_some() {
                                    break;
                                }
                            }
                            Ok(Ok(None)) => break,
                            Ok(Err(e)) => {
                                stream_err = Some(format!("Gemini stream error: {}", e));
                                break;
                            }
                            Err(_) => {
                                stream_err = Some(format!(
                                    "Gemini timed out waiting for '{}'. Try switching to gemini-3.5-flash-lite or gemini-3-flash-preview.",
                                    cfg.model
                                ));
                                break;
                            }
                        }
                    }

                    let (td_tail, vd_tail) = splitter.finish();
                    if !td_tail.is_empty() {
                        thought_acc.push_str(&td_tail);
                    }
                    if !vd_tail.is_empty() {
                        visible_acc.push_str(&vd_tail);
                        emit_reply_chunk(on_status, &visible_acc, guardrails_cfg).await;
                    }
                    if saw_sse_event && stream_err.is_none() {
                        streamed_ok = true;
                        break;
                    }
                    if !saw_sse_event && stream_err.is_none() {
                        allow_nonstream_fallback = true;
                        break;
                    }
                    let err_txt = stream_err.unwrap_or_else(|| "Gemini stream interrupted".to_string());
                    if attempt < 2 {
                        let delay_ms = if attempt == 0 { 1200 } else { 2500 };
                        on_status(
                            "llm_status".to_string(),
                            json!({
                                "title": "Retrying Model",
                                "body": format!("{} — retrying in {:.1}s (attempt {}/3)...", err_txt, delay_ms as f64 / 1000.0, attempt + 2)
                            }),
                        )
                        .await;
                        if sleep_abortable(delay_ms, &abort_actions).await {
                            return Ok(aborted_result(
                                "Stopped the current task.",
                                had_tool_error,
                                had_user_denial,
                                false,
                                tool_events,
                                failed_tools,
                                had_native_thinking,
                                cur_p,
                                cur_o,
                                cur_t,
                                total_tool_steps,
                            ));
                        }
                        continue;
                    }
                    return Err(err_txt);
                }
                Ok(Err(e)) => {
                    if attempt < 2 {
                        let delay_ms = if attempt == 0 { 1200 } else { 2500 };
                        on_status(
                            "llm_status".to_string(),
                            json!({
                                "title": "Retrying Model",
                                "body": format!("Gemini connection issue ({}) — retrying in {:.1}s...", e, delay_ms as f64 / 1000.0)
                            }),
                        )
                        .await;
                        if sleep_abortable(delay_ms, &abort_actions).await {
                            return Ok(aborted_result(
                                "Stopped the current task.",
                                had_tool_error,
                                had_user_denial,
                                false,
                                tool_events,
                                failed_tools,
                                had_native_thinking,
                                cur_p,
                                cur_o,
                                cur_t,
                                total_tool_steps,
                            ));
                        }
                        continue;
                    }
                    return Err(format!("Gemini connection error: {}", e));
                }
                Err(_) => {
                    if attempt < 2 {
                        let delay_ms = if attempt == 0 { 1200 } else { 2500 };
                        on_status(
                            "llm_status".to_string(),
                            json!({
                                "title": "Retrying Model",
                                "body": format!(
                                    "Gemini '{}' did not respond within 24s — retrying in {:.1}s (attempt {}/3)...",
                                    cfg.model,
                                    delay_ms as f64 / 1000.0,
                                    attempt + 2
                                )
                            }),
                        )
                        .await;
                        if sleep_abortable(delay_ms, &abort_actions).await {
                            return Ok(aborted_result(
                                "Stopped the current task.",
                                had_tool_error,
                                had_user_denial,
                                false,
                                tool_events,
                                failed_tools,
                                had_native_thinking,
                                cur_p,
                                cur_o,
                                cur_t,
                                total_tool_steps,
                            ));
                        }
                        continue;
                    }
                    return Err(format!(
                        "Gemini timed out waiting for '{}'. Try switching to gemini-3.5-flash-lite or gemini-3-flash-preview.",
                        cfg.model
                    ));
                }
            }
        }

        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                cur_p,
                cur_o,
                cur_t,
                total_tool_steps,
            ));
        }

        let (candidate, parts, clean_reply) = if streamed_ok {
            if !thought_acc.trim().is_empty() {
                emit_thought(on_status, &thought_acc, "gemini", &mut had_native_thinking).await;
            }
            (json!({"role": "model", "parts": collected_parts.clone()}), collected_parts, visible_acc.trim().to_string())
        } else {
            if !allow_nonstream_fallback {
                return Err(format!(
                    "Gemini could not complete a response for '{}'. Try switching to gemini-3.5-flash-lite.",
                    cfg.model
                ));
            }
            let resp = tokio::time::timeout(
                Duration::from_secs(24),
                client.post(&url).json(&payload).send(),
            )
            .await
            .map_err(|_| format!("Gemini timed out waiting for '{}'. Try switching to gemini-3.5-flash-lite.", cfg.model))?
            .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                let code = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                return Err(format_provider_error("Gemini", code, &body));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            if let Some(u) = data.get("usageMetadata") {
                if let Some(v) = u.get("promptTokenCount").and_then(|v| v.as_u64()) {
                    step_prompt = v;
                    step_saw_usage = true;
                }
                if let Some(v) = u.get("candidatesTokenCount").and_then(|v| v.as_u64()) {
                    step_output = v;
                    step_saw_usage = true;
                }
                if let Some(v) = u.get("thoughtsTokenCount").and_then(|v| v.as_u64()) {
                    step_thoughts = v;
                }
            }
            let cand = data["candidates"][0]["content"].clone();
            let pts = cand["parts"].as_array().cloned().unwrap_or_default();
            for p in &pts {
                if p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false) {
                    if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                        emit_thought(on_status, t, "gemini", &mut had_native_thinking).await;
                    }
                }
            }
            let raw_joined: String = pts
                .iter()
                .filter(|p| !p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false))
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
                .collect::<Vec<_>>()
                .join("\n");
            let (tagged_thought, clean) = split_think_tags(&raw_joined);
            if let Some(t) = tagged_thought {
                emit_thought(on_status, &t, "gemini-guided", &mut had_native_thinking).await;
            }
            (cand, pts, clean)
        };

        if step_saw_usage {
            saw_usage = true;
            total_prompt += step_prompt;
            total_output += step_output;
            total_thoughts += step_thoughts;
        }
        let ret_p = if saw_usage { Some(total_prompt) } else { None };
        let ret_o = if saw_usage { Some(total_output) } else { None };
        let ret_t = if saw_usage && total_thoughts > 0 { Some(total_thoughts) } else { None };

        contents.push(candidate);

        let fn_calls: Vec<(String, String, Value)> = parts
            .iter()
            .filter_map(|p| p.get("functionCall"))
            .map(|fc| {
                let name = fc["name"].as_str().unwrap_or("").to_string();
                let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                (name.clone(), name, args)
            })
            .collect();

        if fn_calls.is_empty() {
            return Ok(AgentTurnResult {
                reply: clean_reply,
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens: ret_p,
                output_tokens: ret_o,
                thoughts_tokens: ret_t,
                tool_steps: total_tool_steps,
            });
        }

        let results = match execute_tool_batch(
            fn_calls,
            exec_tool,
            perms,
            guardrails_cfg,
            &abort_actions,
            &mut breaker,
            &mut had_tool_error,
            &mut had_user_denial,
            &mut tool_events,
            &mut failed_tools,
            had_native_thinking,
            ret_p,
            ret_o,
            ret_t,
            total_tool_steps,
            on_status,
        )
        .await
        {
            Ok(r) => r,
            Err(early) => return Ok(early),
        };

        total_tool_steps += results.len();
        if can_short_circuit_action_turn(latest_user_prompt, &results, had_tool_error, had_user_denial) {
            return Ok(AgentTurnResult {
                reply: "Done.".to_string(),
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens: ret_p,
                output_tokens: ret_o,
                thoughts_tokens: ret_t,
                tool_steps: total_tool_steps,
            });
        }
        let resp_parts: Vec<Value> = results
            .into_iter()
            .map(|(_id, name, wrapped)| {
                json!({
                    "functionResponse": {
                        "name": name,
                        "response": {"result": wrapped}
                    }
                })
            })
            .collect();
        contents.push(json!({"role": "user", "parts": resp_parts}));
        compact_gemini_tool_history(&mut contents, 16000);
    }
    Ok(aborted_result(
        "Reached maximum tool steps.",
        had_tool_error,
        had_user_denial,
        true,
        tool_events,
        failed_tools,
        had_native_thinking,
        if saw_usage { Some(total_prompt) } else { None },
        if saw_usage { Some(total_output) } else { None },
        if saw_usage && total_thoughts > 0 { Some(total_thoughts) } else { None },
        total_tool_steps,
    ))
}

async fn run_anthropic(
    cfg: &LLMConfig,
    guardrails_cfg: &GuardrailsConfig,
    perms: &PermissionsConfig,
    system_prompt: &str,
    latest_user_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    abort_actions: Arc<AtomicBool>,
    exec_tool: &ToolExec,
    on_status: &mut StatusCb<'_>,
) -> Result<AgentTurnResult, String> {
    let key = resolve_key(cfg);
    if key.is_empty() {
        return Err("Anthropic API key is not configured.".to_string());
    }
    let base = resolve_base_url(cfg);
    let client = http_client();

    let mut messages: Vec<Value> = merge_consecutive_turns(history)
        .iter()
        .map(|(r, c)| json!({"role": r, "content": c}))
        .collect();
    let ant_tools: Vec<Value> = tools_schema
        .iter()
        .map(|t| {
            json!({
                "name": t["name"],
                "description": t["description"],
                "input_schema": t["parameters"]
            })
        })
        .collect();

    let mut had_tool_error = false;
    let mut had_user_denial = false;
    let mut tool_events = Vec::new();
    let mut failed_tools = Vec::new();
    let mut had_native_thinking = false;
    let mut total_prompt: u64 = 0;
    let mut total_output: u64 = 0;
    let mut saw_usage = false;
    let mut total_tool_steps: usize = 0;
    let mut breaker = LoopBreaker::new();

    for _ in 0..cfg.max_tool_steps {
        let cur_p = if saw_usage { Some(total_prompt) } else { None };
        let cur_o = if saw_usage { Some(total_output) } else { None };

        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                cur_p,
                cur_o,
                None,
                total_tool_steps,
            ));
        }

        let mut payload = json!({
            "model": cfg.model,
            "max_tokens": 2048,
            "system": [{
                "type": "text",
                "text": system_prompt,
                "cache_control": {"type": "ephemeral"}
            }],
            "messages": messages,
            "temperature": cfg.temperature,
            "stream": true
        });
        if !ant_tools.is_empty() {
            payload["tools"] = Value::Array(ant_tools.clone());
        }

        let mut streamed_ok = false;
        let mut block_acc: BTreeMap<usize, (String, String, String, String)> = BTreeMap::new();
        let mut visible_acc = String::new();
        let mut thought_acc = String::new();
        let mut step_prompt: u64 = 0;
        let mut step_output: u64 = 0;
        let mut step_saw_usage = false;

        if let Ok(mut resp) = client
            .post(format!("{}/messages", base))
            .header("x-api-key", &key)
            .header("anthropic-version", "2023-06-01")
            .json(&payload)
            .send()
            .await
        {
            if resp.status().is_success() {
                let is_sse = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(|ct| ct.to_ascii_lowercase().contains("text/event-stream"))
                    .unwrap_or(false);

                if is_sse {
                    let mut byte_buf = Vec::new();
                    let mut splitter = StreamThinkSplitter::new();
                    let mut saw_sse_event = false;

                    'ant_sse: while let Ok(Some(chunk)) = resp.chunk().await {
                        if abort_actions.load(Ordering::SeqCst) {
                            return Ok(aborted_result(
                                "Stopped the current task.",
                                had_tool_error,
                                had_user_denial,
                                false,
                                tool_events,
                                failed_tools,
                                had_native_thinking,
                                cur_p,
                                cur_o,
                                None,
                                total_tool_steps,
                            ));
                        }
                        for line in consume_sse_lines(&mut byte_buf, &chunk) {
                            let Some(data_str) = line.strip_prefix("data:").map(|s| s.trim()) else {
                                continue;
                            };
                            let Ok(ev) = serde_json::from_str::<Value>(data_str) else {
                                continue;
                            };
                            saw_sse_event = true;
                            match ev["type"].as_str().unwrap_or("") {
                                "message_start" => {
                                    if let Some(v) = ev.pointer("/message/usage/input_tokens").and_then(|v| v.as_u64()) {
                                        step_prompt = v;
                                        step_saw_usage = true;
                                    }
                                }
                                "message_delta" => {
                                    if let Some(v) = ev.pointer("/usage/output_tokens").and_then(|v| v.as_u64()) {
                                        step_output = v;
                                        step_saw_usage = true;
                                    }
                                }
                                "message_stop" => {
                                    streamed_ok = true;
                                    break 'ant_sse;
                                }
                                "content_block_start" => {
                                    let idx = ev["index"].as_u64().unwrap_or(0) as usize;
                                    let b = &ev["content_block"];
                                    let btype = b["type"].as_str().unwrap_or("text").to_string();
                                    let id = b["id"].as_str().unwrap_or("").to_string();
                                    let name_or_txt = b["name"].as_str().unwrap_or("").to_string();
                                    block_acc.insert(idx, (btype, id, name_or_txt, String::new()));
                                }
                                "content_block_delta" => {
                                    let idx = ev["index"].as_u64().unwrap_or(0) as usize;
                                    let d = &ev["delta"];
                                    let dtype = d["type"].as_str().unwrap_or("");
                                    let entry = block_acc.entry(idx).or_insert_with(|| ("text".to_string(), String::new(), String::new(), String::new()));
                                    if dtype == "text_delta" {
                                        if let Some(t) = d["text"].as_str() {
                                            entry.2.push_str(t);
                                            let (td, vd) = splitter.push(t);
                                            if !td.is_empty() {
                                                thought_acc.push_str(&td);
                                            }
                                            if !vd.is_empty() {
                                                visible_acc.push_str(&vd);
                                                emit_reply_chunk(on_status, &visible_acc, guardrails_cfg).await;
                                            }
                                        }
                                    } else if dtype == "thinking_delta" {
                                        if let Some(t) = d["thinking"].as_str() {
                                            entry.2.push_str(t);
                                            thought_acc.push_str(t);
                                        }
                                    } else if dtype == "input_json_delta" {
                                        if let Some(p) = d["partial_json"].as_str() {
                                            entry.3.push_str(p);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    let (td_tail, vd_tail) = splitter.finish();
                    if !td_tail.is_empty() {
                        thought_acc.push_str(&td_tail);
                    }
                    if !vd_tail.is_empty() {
                        visible_acc.push_str(&vd_tail);
                        emit_reply_chunk(on_status, &visible_acc, guardrails_cfg).await;
                    }
                    if saw_sse_event {
                        streamed_ok = true;
                    }
                }
            }
        }

        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                cur_p,
                cur_o,
                None,
                total_tool_steps,
            ));
        }

        let (blocks, clean_reply) = if streamed_ok {
            if !thought_acc.trim().is_empty() {
                emit_thought(on_status, &thought_acc, "anthropic", &mut had_native_thinking).await;
            }
            let built: Vec<Value> = block_acc
                .into_values()
                .map(|(btype, id, name_or_txt, raw_json)| match btype.as_str() {
                    "tool_use" => {
                        let input: Value = serde_json::from_str(&raw_json).unwrap_or_else(|_| json!({}));
                        json!({"type": "tool_use", "id": id, "name": name_or_txt, "input": input})
                    }
                    "thinking" => json!({"type": "thinking", "thinking": name_or_txt}),
                    _ => json!({"type": "text", "text": name_or_txt}),
                })
                .collect();
            (built, visible_acc.trim().to_string())
        } else {
            payload["stream"] = json!(false);
            let resp = client
                .post(format!("{}/messages", base))
                .header("x-api-key", &key)
                .header("anthropic-version", "2023-06-01")
                .json(&payload)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Anthropic HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            if let Some(u) = data.get("usage") {
                if let Some(v) = u.get("input_tokens").and_then(|v| v.as_u64()) {
                    step_prompt = v;
                    step_saw_usage = true;
                }
                if let Some(v) = u.get("output_tokens").and_then(|v| v.as_u64()) {
                    step_output = v;
                    step_saw_usage = true;
                }
            }
            let blks = data["content"].as_array().cloned().unwrap_or_default();
            for b in &blks {
                if b["type"] == "thinking" {
                    if let Some(t) = b.get("thinking").and_then(|v| v.as_str()) {
                        emit_thought(on_status, t, "anthropic", &mut had_native_thinking).await;
                    }
                }
            }
            let raw_joined: String = blks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str().map(|s| s.to_string()))
                .collect::<Vec<_>>()
                .join("\n");
            let (tagged_thought, clean) = split_think_tags(&raw_joined);
            if let Some(t) = tagged_thought {
                emit_thought(on_status, &t, "anthropic-guided", &mut had_native_thinking).await;
            }
            (blks, clean)
        };

        if step_saw_usage {
            saw_usage = true;
            total_prompt += step_prompt;
            total_output += step_output;
        }
        let ret_p = if saw_usage { Some(total_prompt) } else { None };
        let ret_o = if saw_usage { Some(total_output) } else { None };

        messages.push(json!({"role": "assistant", "content": blocks}));

        let tool_uses: Vec<(String, String, Value)> = blocks
            .iter()
            .filter(|b| b["type"] == "tool_use")
            .map(|tu| {
                let id = tu["id"].as_str().unwrap_or("").to_string();
                let name = tu["name"].as_str().unwrap_or("").to_string();
                let args = tu.get("input").cloned().unwrap_or_else(|| json!({}));
                (id, name, args)
            })
            .collect();

        if tool_uses.is_empty() {
            return Ok(AgentTurnResult {
                reply: clean_reply,
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens: ret_p,
                output_tokens: ret_o,
                thoughts_tokens: None,
                tool_steps: total_tool_steps,
            });
        }

        let results = match execute_tool_batch(
            tool_uses,
            exec_tool,
            perms,
            guardrails_cfg,
            &abort_actions,
            &mut breaker,
            &mut had_tool_error,
            &mut had_user_denial,
            &mut tool_events,
            &mut failed_tools,
            had_native_thinking,
            ret_p,
            ret_o,
            None,
            total_tool_steps,
            on_status,
        )
        .await
        {
            Ok(r) => r,
            Err(early) => return Ok(early),
        };

        total_tool_steps += results.len();
        if can_short_circuit_action_turn(latest_user_prompt, &results, had_tool_error, had_user_denial) {
            return Ok(AgentTurnResult {
                reply: "Done.".to_string(),
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens: ret_p,
                output_tokens: ret_o,
                thoughts_tokens: None,
                tool_steps: total_tool_steps,
            });
        }
        let ant_results: Vec<Value> = results
            .into_iter()
            .map(|(id, _name, wrapped)| {
                json!({
                    "type": "tool_result",
                    "tool_use_id": id,
                    "content": wrapped
                })
            })
            .collect();
        messages.push(json!({"role": "user", "content": ant_results}));
        compact_anthropic_tool_history(&mut messages, 16000);
    }
    Ok(aborted_result(
        "Reached maximum tool steps.",
        had_tool_error,
        had_user_denial,
        true,
        tool_events,
        failed_tools,
        had_native_thinking,
        if saw_usage { Some(total_prompt) } else { None },
        if saw_usage { Some(total_output) } else { None },
        None,
        total_tool_steps,
    ))
}

pub async fn analyze_image_with_usage(
    cfg: &LLMConfig,
    prompt: &str,
    image_b64: &str,
) -> Result<(String, LlmUsage), String> {
    let key = resolve_key(cfg);
    let base = resolve_base_url(cfg);
    let client = http_client();

    if cfg.provider == "gemini" {
        if key.is_empty() {
            return Err("Gemini API key is not configured.".to_string());
        }
        let url = format!("{}/models/{}:generateContent?key={}", base, cfg.model, key);
        let payload = json!({
            "contents": [{
                "role": "user",
                "parts": [
                    {"text": prompt},
                    {"inlineData": {"mimeType": "image/jpeg", "data": image_b64}}
                ]
            }]
        });
        let resp = client.post(url).json(&payload).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let code = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(format_provider_error("Gemini Vision", code, &body));
        }
        let data: Value = resp.json().await.map_err(|e| e.to_string())?;
        let usage = LlmUsage {
            prompt_tokens: data.pointer("/usageMetadata/promptTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
            output_tokens: data.pointer("/usageMetadata/candidatesTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
            thoughts_tokens: data.pointer("/usageMetadata/thoughtsTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
        };
        let parts = data["candidates"][0]["content"]["parts"].as_array().cloned().unwrap_or_default();
        let text: Vec<String> = parts
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
            .collect();
        return Ok((text.join("\n").trim().to_string(), usage));
    }

    if cfg.provider == "anthropic" {
        if key.is_empty() {
            return Err("Anthropic API key is not configured.".to_string());
        }
        let payload = json!({
            "model": cfg.model,
            "max_tokens": 1024,
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": image_b64}},
                    {"type": "text", "text": prompt}
                ]
            }]
        });
        let resp = client
            .post(format!("{}/messages", base))
            .header("x-api-key", &key)
            .header("anthropic-version", "2023-06-01")
            .json(&payload)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Vision HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
        }
        let data: Value = resp.json().await.map_err(|e| e.to_string())?;
        let usage = LlmUsage {
            prompt_tokens: data.pointer("/usage/input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            output_tokens: data.pointer("/usage/output_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            thoughts_tokens: 0,
        };
        let blocks = data["content"].as_array().cloned().unwrap_or_default();
        let text: Vec<String> = blocks
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str().map(|s| s.to_string()))
            .collect();
        return Ok((text.join("\n").trim().to_string(), usage));
    }

    let payload = json!({
        "model": cfg.model,
        "messages": [{
            "role": "user",
            "content": [
                {"type": "text", "text": prompt},
                {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{}", image_b64)}}
            ]
        }]
    });
    let mut req = client.post(format!("{}/chat/completions", base)).json(&payload);
    if !key.is_empty() {
        req = req.bearer_auth(&key);
    }
    if cfg.provider == "openrouter" {
        req = req
            .header("HTTP-Referer", "https://miko-assistant.pages.dev")
            .header("X-Title", "MIKO");
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Vision HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
    }
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let usage = LlmUsage {
        prompt_tokens: data.pointer("/usage/prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        output_tokens: data.pointer("/usage/completion_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        thoughts_tokens: data.pointer("/usage/completion_tokens_details/reasoning_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
    };
    Ok((data["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string(), usage))
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

pub fn parse_gemini_chat_models(val: &Value) -> Vec<ModelOption> {
    let mut out = Vec::new();
    let Some(arr) = val["models"].as_array() else {
        return out;
    };
    let excluded = [
        "embedding",
        "aqa",
        "imagen",
        "veo",
        "tts",
        "-image",
        "nano-banana",
        "live",
        "learnlm",
        "gemma-",
        "robotics",
        "computer-use",
    ];
    for m in arr {
        let methods = m["supportedGenerationMethods"].as_array();
        let can_chat = methods
            .map(|list| list.iter().any(|x| x.as_str() == Some("generateContent")))
            .unwrap_or(false);
        if !can_chat {
            continue;
        }
        let raw_name = m["name"].as_str().unwrap_or("");
        let id = raw_name.strip_prefix("models/").unwrap_or(raw_name).trim();
        if id.is_empty() || !id.contains("gemini") {
            continue;
        }
        let lower = id.to_ascii_lowercase();
        if excluded.iter().any(|ex| lower.contains(ex)) {
            continue;
        }
        if out.iter().any(|x: &ModelOption| x.id == id) {
            continue;
        }
        let disp = m["displayName"].as_str().unwrap_or("").trim();
        let base_label = if disp.is_empty() || disp.eq_ignore_ascii_case(id) {
            id.to_string()
        } else {
            format!("{} ({})", id, disp)
        };
        let label = if lower.starts_with("gemini-2.5") && !base_label.to_ascii_lowercase().contains("legacy") {
            format!("{} · legacy", base_label)
        } else {
            base_label
        };
        out.push(ModelOption {
            id: id.to_string(),
            label,
            group: None,
        });
    }
    let rank = |id: &str| -> u8 {
        match id.to_ascii_lowercase().as_str() {
            "gemini-3.5-flash-lite" => 0,
            "gemini-flash-lite-latest" => 1,
            "gemini-3-flash-preview" => 2,
            "gemini-3.1-flash-lite-preview" | "gemini-3.1-flash-lite" => 3,
            s if s.starts_with("gemini-3") => 4,
            "gemini-flash-latest" | "gemini-pro-latest" => 5,
            s if s.starts_with("gemini-2.5") => 6,
            _ => 7,
        }
    };
    out.sort_by(|a, b| rank(&a.id).cmp(&rank(&b.id)).then_with(|| b.id.cmp(&a.id)));
    out
}

pub fn parse_openai_compat_models(val: &Value, is_openai: bool) -> Vec<ModelOption> {
    let mut out = Vec::new();
    let Some(arr) = val["data"].as_array() else {
        return out;
    };
    let excluded = [
        "realtime",
        "audio",
        "transcribe",
        "tts",
        "whisper",
        "dall-e",
        "embedding",
        "moderation",
        "instruct",
        "search-",
        "sora",
        "codex",
    ];
    for m in arr {
        let id = m["id"].as_str().unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let lower = id.to_ascii_lowercase();
        if is_openai {
            let allowed_prefix = lower.starts_with("gpt-")
                || lower.starts_with("o1")
                || lower.starts_with("o3")
                || lower.starts_with("o4")
                || lower.starts_with("chatgpt-");
            if !allowed_prefix || excluded.iter().any(|ex| lower.contains(ex)) {
                continue;
            }
        }
        if out.iter().any(|x: &ModelOption| x.id == id) {
            continue;
        }
        let name = m["name"].as_str().unwrap_or("").trim();
        let label = if name.is_empty() || name.eq_ignore_ascii_case(id) {
            id.to_string()
        } else {
            format!("{} ({})", id, name)
        };
        out.push(ModelOption {
            id: id.to_string(),
            label,
            group: None,
        });
        if out.len() >= 150 {
            break;
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn parse_pricing_num(v: &Value) -> Option<f64> {
    if let Some(n) = v.as_f64() {
        Some(n)
    } else if let Some(s) = v.as_str() {
        s.trim().parse::<f64>().ok()
    } else {
        None
    }
}

pub fn is_openrouter_model_free(m: &Value, id: &str) -> bool {
    let lower = id.trim().to_ascii_lowercase();
    if lower == "openrouter/free" || lower.ends_with(":free") {
        return true;
    }
    let Some(pricing) = m.get("pricing").and_then(|v| v.as_object()) else {
        return false;
    };
    let prompt = pricing.get("prompt").and_then(parse_pricing_num);
    let completion = pricing.get("completion").and_then(parse_pricing_num);
    match (prompt, completion) {
        (Some(p), Some(c)) if p == 0.0 && c == 0.0 => {
            let req_cost = pricing.get("request").and_then(parse_pricing_num).unwrap_or(0.0);
            let img_cost = pricing.get("image").and_then(parse_pricing_num).unwrap_or(0.0);
            req_cost == 0.0 && img_cost == 0.0
        }
        _ => false,
    }
}

pub fn parse_openrouter_models(val: &Value) -> Vec<ModelOption> {
    let Some(arr) = val["data"].as_array() else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut free_models: Vec<ModelOption> = Vec::new();
    let mut paid_models: Vec<ModelOption> = Vec::new();

    for m in arr {
        let id = m["id"].as_str().unwrap_or("").trim();
        if id.is_empty() || !seen.insert(id.to_string()) {
            continue;
        }
        let raw_name = m["name"].as_str().unwrap_or("").trim();
        let clean_name = raw_name
            .strip_suffix(" (free)")
            .or_else(|| raw_name.strip_suffix(" (Free)"))
            .unwrap_or(raw_name)
            .trim();
        let is_free = is_openrouter_model_free(m, id);
        let base_label = if clean_name.is_empty() || clean_name.eq_ignore_ascii_case(id) {
            id.to_string()
        } else {
            format!("{} ({})", id, clean_name)
        };

        if is_free {
            free_models.push(ModelOption {
                id: id.to_string(),
                label: format!("[FREE] {}", base_label),
                group: Some("Free Models".to_string()),
            });
        } else {
            paid_models.push(ModelOption {
                id: id.to_string(),
                label: base_label,
                group: Some("Paid / Billed Models".to_string()),
            });
        }
    }

    free_models.sort_by(|a, b| {
        let ra = if a.id.eq_ignore_ascii_case("openrouter/free") { 0u8 } else { 1u8 };
        let rb = if b.id.eq_ignore_ascii_case("openrouter/free") { 0u8 } else { 1u8 };
        ra.cmp(&rb)
            .then_with(|| a.id.to_ascii_lowercase().cmp(&b.id.to_ascii_lowercase()))
    });
    paid_models.sort_by(|a, b| a.id.to_ascii_lowercase().cmp(&b.id.to_ascii_lowercase()));
    if paid_models.len() > 250 {
        paid_models.truncate(250);
    }

    free_models.extend(paid_models);
    free_models
}

pub fn parse_anthropic_models(val: &Value) -> Vec<ModelOption> {
    let mut out = Vec::new();
    let Some(arr) = val["data"].as_array() else {
        return out;
    };
    for m in arr {
        let id = m["id"].as_str().unwrap_or("").trim();
        if id.is_empty() || out.iter().any(|x: &ModelOption| x.id == id) {
            continue;
        }
        let disp = m["display_name"].as_str().unwrap_or("").trim();
        let label = if disp.is_empty() || disp.eq_ignore_ascii_case(id) {
            id.to_string()
        } else {
            format!("{} ({})", id, disp)
        };
        out.push(ModelOption {
            id: id.to_string(),
            label,
            group: None,
        });
    }
    out
}

pub async fn list_provider_models(
    provider: &str,
    api_key: &str,
    base_url: &str,
) -> Result<Vec<ModelOption>, String> {
    let prov = provider.trim().to_ascii_lowercase();
    let key = api_key.trim();
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| Client::new());

    match prov.as_str() {
        "gemini" => {
            let eff_key = if key.is_empty() {
                std::env::var("GEMINI_API_KEY").unwrap_or_default()
            } else {
                key.to_string()
            };
            if eff_key.is_empty() {
                return Err("Enter your Gemini API key to load available models.".to_string());
            }
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models?pageSize=200&key={}",
                eff_key
            );
            let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                let code = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                return Err(format_provider_error("Gemini", code, &body));
            }
            let val: Value = resp.json().await.map_err(|e| e.to_string())?;
            Ok(parse_gemini_chat_models(&val))
        }
        "anthropic" => {
            let eff_key = if key.is_empty() {
                std::env::var("ANTHROPIC_API_KEY").unwrap_or_default()
            } else {
                key.to_string()
            };
            if eff_key.is_empty() {
                return Err("Enter your Anthropic API key to load available models.".to_string());
            }
            let resp = client
                .get("https://api.anthropic.com/v1/models")
                .header("x-api-key", eff_key)
                .header("anthropic-version", "2023-06-01")
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Anthropic HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
            }
            let val: Value = resp.json().await.map_err(|e| e.to_string())?;
            Ok(parse_anthropic_models(&val))
        }
        "ollama" => {
            let clean_base = base_url.trim().trim_end_matches('/');
            let root = clean_base.strip_suffix("/v1").unwrap_or(clean_base);
            let root = if root.is_empty() { "http://localhost:11434" } else { root };
            let url = format!("{}/api/tags", root);
            let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Ollama HTTP {}", resp.status()));
            }
            let val: Value = resp.json().await.map_err(|e| e.to_string())?;
            let out = val["models"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["name"].as_str())
                        .map(|n| ModelOption {
                            id: n.to_string(),
                            label: n.to_string(),
                            group: None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(out)
        }
        _ => {
            let is_openai = prov == "openai";
            let eff_key = if !key.is_empty() {
                key.to_string()
            } else if is_openai {
                std::env::var("OPENAI_API_KEY").unwrap_or_default()
            } else if prov == "openrouter" {
                std::env::var("OPENROUTER_API_KEY").unwrap_or_default()
            } else {
                String::new()
            };
            if is_openai && eff_key.is_empty() {
                return Err("Enter your OpenAI API key to load available models.".to_string());
            }
            let default_base = match prov.as_str() {
                "openrouter" => "https://openrouter.ai/api/v1",
                "openai" => "https://api.openai.com/v1",
                _ => "",
            };
            let base = if base_url.trim().is_empty() {
                default_base
            } else {
                base_url.trim().trim_end_matches('/')
            };
            if base.is_empty() {
                return Err("Enter Base URL first to load custom provider models.".to_string());
            }
            let mut req = client.get(format!("{}/models", base));
            if !eff_key.is_empty() {
                req = req.bearer_auth(&eff_key);
            }
            let resp = req.send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Models HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
            }
            let val: Value = resp.json().await.map_err(|e| e.to_string())?;
            if prov == "openrouter" {
                Ok(parse_openrouter_models(&val))
            } else {
                Ok(parse_openai_compat_models(&val, is_openai))
            }
        }
    }
}
