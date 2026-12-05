use crate::config::{GuardrailsConfig, LLMConfig};
use crate::guardrails;
use reqwest::Client;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub struct LoopBreaker {
    last_sig: String,
    repeat_count: usize,
    ps_fail_streak: usize,
}

impl LoopBreaker {
    pub fn new() -> Self {
        Self {
            last_sig: String::new(),
            repeat_count: 0,
            ps_fail_streak: 0,
        }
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
}

pub fn split_think_tags(raw: &str) -> (Option<String>, String) {
    let mut rest = raw;
    let mut thoughts = Vec::new();
    let mut visible = String::with_capacity(raw.len());

    loop {
        let lower = rest.to_ascii_lowercase();
        let Some(start) = lower.find("<think>") else {
            visible.push_str(rest);
            break;
        };
        visible.push_str(&rest[..start]);
        let after_open = &rest[start + 7..];
        let after_lower = &lower[start + 7..];
        if let Some(end) = after_lower.find("</think>") {
            let chunk = after_open[..end].trim();
            if !chunk.is_empty() {
                thoughts.push(chunk.to_string());
            }
            rest = &after_open[end + 8..];
        } else {
            let chunk = after_open.trim();
            if !chunk.is_empty() {
                thoughts.push(chunk.to_string());
            }
            break;
        }
    }

    let joined = thoughts.join("\n\n").trim().to_string();
    let opt = if joined.is_empty() { None } else { Some(joined) };
    (opt, visible.trim().to_string())
}

fn classify_tool_outcome(name: &str, result: &str) -> (bool, bool, String) {
    let lower = result.trim().to_ascii_lowercase();
    let is_denied = lower.contains("cancelled by user") || lower.contains("denied by user");
    let is_err = !is_denied
        && (lower.starts_with("error")
            || lower.starts_with("blocked")
            || lower.starts_with("tool error")
            || lower.contains("failed:"));
    let clipped: String = result.trim().chars().take(180).collect();
    let summary = if is_denied {
        format!("{}: cancelled by user", name)
    } else if is_err {
        format!("{}: {}", name, clipped)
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

pub type ToolExec<'a> =
    Box<dyn FnMut(String, Value) -> Pin<Box<dyn Future<Output = String> + Send>> + Send + 'a>;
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

pub async fn complete_json_prompt(
    cfg: &LLMConfig,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, String> {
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
                return Err(format!("Gemini HTTP {}", resp.status()));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            let parts = data["candidates"][0]["content"]["parts"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let text: Vec<String> = parts
                .iter()
                .filter(|p| !p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false))
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
                .collect();
            Ok(text.join("\n").trim().to_string())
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
            let blocks = data["content"].as_array().cloned().unwrap_or_default();
            let text: Vec<String> = blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str().map(|s| s.to_string()))
                .collect();
            Ok(text.join("\n").trim().to_string())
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
                    .header("HTTP-Referer", "https://miko-assistant.netlify.app")
                    .header("X-Title", "MIKO");
            }
            let resp = req.send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            let data: Value = resp.json().await.map_err(|e| e.to_string())?;
            let raw = data["choices"][0]["message"]["content"].as_str().unwrap_or("");
            let (_, clean) = split_think_tags(raw);
            Ok(clean)
        }
    }
}

pub async fn run_agent_turn(
    cfg: &LLMConfig,
    guardrails_cfg: &GuardrailsConfig,
    system_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    thinking_open: bool,
    abort_actions: Arc<AtomicBool>,
    mut exec_tool: ToolExec<'_>,
    mut on_status: StatusCb<'_>,
) -> Result<AgentTurnResult, String> {
    let started = std::time::Instant::now();
    let mut res = match cfg.provider.as_str() {
        "gemini" => {
            run_gemini(
                cfg,
                guardrails_cfg,
                system_prompt,
                history,
                tools_schema,
                thinking_open,
                abort_actions,
                &mut exec_tool,
                &mut on_status,
            )
            .await?
        }
        "anthropic" => {
            run_anthropic(
                cfg,
                guardrails_cfg,
                system_prompt,
                history,
                tools_schema,
                abort_actions,
                &mut exec_tool,
                &mut on_status,
            )
            .await?
        }
        _ => {
            run_openai_compat(
                cfg,
                guardrails_cfg,
                system_prompt,
                history,
                tools_schema,
                thinking_open,
                abort_actions,
                &mut exec_tool,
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
    system_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    thinking_open: bool,
    abort_actions: Arc<AtomicBool>,
    exec_tool: &mut ToolExec<'_>,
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
    let mut prompt_tokens = None;
    let mut output_tokens = None;
    let mut thoughts_tokens = None;
    let mut breaker = LoopBreaker::new();

    for _ in 0..cfg.max_tool_steps {
        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                prompt_tokens,
                output_tokens,
                thoughts_tokens,
            ));
        }
        let mut payload = json!({
            "model": cfg.model,
            "messages": messages,
            "temperature": cfg.temperature
        });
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
                .header("HTTP-Referer", "https://miko-assistant.netlify.app")
                .header("X-Title", "MIKO");
        }
        let resp = req.send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
        }
        let data: Value = resp.json().await.map_err(|e| e.to_string())?;
        if let Some(u) = data.get("usage") {
            prompt_tokens = u.get("prompt_tokens").and_then(|v| v.as_u64()).or(prompt_tokens);
            output_tokens = u.get("completion_tokens").and_then(|v| v.as_u64()).or(output_tokens);
            thoughts_tokens = u
                .pointer("/completion_tokens_details/reasoning_tokens")
                .and_then(|v| v.as_u64())
                .or(thoughts_tokens);
        }
        let msg = data["choices"][0]["message"].clone();
        messages.push(msg.clone());

        if let Some(reason) = msg
            .get("reasoning")
            .or_else(|| msg.get("reasoning_content"))
            .and_then(|v| v.as_str())
        {
            emit_thought(on_status, reason, &cfg.provider, &mut had_native_thinking).await;
        }
        if let Some(details) = msg.get("reasoning_details").and_then(|v| v.as_array()) {
            let chunks: Vec<String> = details
                .iter()
                .filter_map(|d| {
                    d.get("text")
                        .or_else(|| d.get("summary"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                })
                .filter(|s| !s.is_empty())
                .collect();
            if !chunks.is_empty() {
                emit_thought(on_status, &chunks.join("\n"), &cfg.provider, &mut had_native_thinking).await;
            }
        }
        let raw_content = msg["content"].as_str().unwrap_or("");
        let (tagged_thought, clean_reply) = split_think_tags(raw_content);
        if let Some(t) = tagged_thought {
            emit_thought(on_status, &t, &cfg.provider, &mut had_native_thinking).await;
        }

        let tool_calls = msg["tool_calls"].as_array().cloned().unwrap_or_default();
        if tool_calls.is_empty() {
            return Ok(AgentTurnResult {
                reply: clean_reply,
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens,
                output_tokens,
                thoughts_tokens,
            });
        }

        for tc in tool_calls {
            if abort_actions.load(Ordering::SeqCst) {
                return Ok(aborted_result(
                    "Stopped the current task.",
                    had_tool_error,
                    had_user_denial,
                    false,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    thoughts_tokens,
                ));
            }
            let name = tc["function"]["name"].as_str().unwrap_or("").to_string();
            let args_val = match &tc["function"]["arguments"] {
                Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
                v => v.clone(),
            };
            let args_str = args_val.to_string();
            on_status("tool_call".to_string(), json!({"name": name})).await;
            let result = exec_tool(name.clone(), args_val).await;
            let (is_err, is_denied, summary) = classify_tool_outcome(&name, &result);
            if is_err {
                had_tool_error = true;
                failed_tools.push(summary.clone());
            }
            if is_denied {
                had_user_denial = true;
                failed_tools.push(summary.clone());
            }
            tool_events.push(summary.clone());
            on_status(
                "tool_result".to_string(),
                json!({"name": name, "ok": !is_err && !is_denied, "denied": is_denied, "summary": summary}),
            )
            .await;
            if abort_actions.load(Ordering::SeqCst) {
                return Ok(aborted_result(
                    "Stopped the current task.",
                    had_tool_error,
                    had_user_denial,
                    false,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    thoughts_tokens,
                ));
            }
            if let Some(loop_msg) = breaker.record(&name, &args_str, is_err) {
                return Ok(aborted_result(
                    &loop_msg,
                    had_tool_error,
                    had_user_denial,
                    true,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    thoughts_tokens,
                ));
            }
            let wrapped = guardrails::wrap_untrusted_tool_output(
                &name,
                &result,
                guardrails_cfg.block_prompt_injection,
            );
            messages.push(json!({
                "role": "tool",
                "tool_call_id": tc["id"].as_str().unwrap_or(&name),
                "content": wrapped
            }));
        }
    }
    Ok(AgentTurnResult {
        reply: "Reached maximum tool steps.".to_string(),
        had_tool_error,
        had_user_denial,
        hit_max_steps: true,
        tool_events,
        failed_tools,
        had_native_thinking,
        elapsed_ms: 0,
        prompt_tokens,
        output_tokens,
        thoughts_tokens,
    })
}

async fn run_gemini(
    cfg: &LLMConfig,
    guardrails_cfg: &GuardrailsConfig,
    system_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    thinking_open: bool,
    abort_actions: Arc<AtomicBool>,
    exec_tool: &mut ToolExec<'_>,
    on_status: &mut StatusCb<'_>,
) -> Result<AgentTurnResult, String> {
    let key = resolve_key(cfg);
    if key.is_empty() {
        return Err("Gemini API key is not configured. Open Settings or Setup Wizard.".to_string());
    }
    let base = resolve_base_url(cfg);
    let url = format!("{}/models/{}:generateContent?key={}", base, cfg.model, key);
    let client = http_client();

    let mut contents: Vec<Value> = history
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
    let mut prompt_tokens = None;
    let mut output_tokens = None;
    let mut thoughts_tokens = None;
    let mut breaker = LoopBreaker::new();
    let lower_model = cfg.model.to_ascii_lowercase();
    let wants_thoughts = lower_model.contains("2.5") || lower_model.contains("thinking");

    for _ in 0..cfg.max_tool_steps {
        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                prompt_tokens,
                output_tokens,
                thoughts_tokens,
            ));
        }
        let mut gen_cfg = json!({"temperature": cfg.temperature});
        if wants_thoughts && thinking_open {
            gen_cfg["thinkingConfig"] = json!({"includeThoughts": true, "thinkingBudget": 512});
        }
        let mut payload = json!({
            "systemInstruction": {"parts": [{"text": system_prompt}]},
            "contents": contents,
            "generationConfig": gen_cfg,
            "safetySettings": guardrails::gemini_safety_settings(&guardrails_cfg.profile)
        });
        if !tools_schema.is_empty() {
            payload["tools"] = json!([{"functionDeclarations": tools_schema}]);
        }
        let resp = client.post(&url).json(&payload).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Gemini HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
        }
        let data: Value = resp.json().await.map_err(|e| e.to_string())?;
        if let Some(u) = data.get("usageMetadata") {
            prompt_tokens = u.get("promptTokenCount").and_then(|v| v.as_u64()).or(prompt_tokens);
            output_tokens = u.get("candidatesTokenCount").and_then(|v| v.as_u64()).or(output_tokens);
            thoughts_tokens = u.get("thoughtsTokenCount").and_then(|v| v.as_u64()).or(thoughts_tokens);
        }
        let candidate = data["candidates"][0]["content"].clone();
        contents.push(candidate.clone());

        let parts = candidate["parts"].as_array().cloned().unwrap_or_default();
        for p in &parts {
            if p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false) {
                if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                    emit_thought(on_status, t, "gemini", &mut had_native_thinking).await;
                }
            }
        }

        let fn_calls: Vec<Value> = parts
            .iter()
            .filter_map(|p| p.get("functionCall").cloned())
            .collect();
        if fn_calls.is_empty() {
            let text: Vec<String> = parts
                .iter()
                .filter(|p| !p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false))
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
                .collect();
            let raw_joined = text.join("\n");
            let (tagged_thought, clean_reply) = split_think_tags(&raw_joined);
            if let Some(t) = tagged_thought {
                emit_thought(on_status, &t, "gemini-guided", &mut had_native_thinking).await;
            }
            return Ok(AgentTurnResult {
                reply: clean_reply,
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens,
                output_tokens,
                thoughts_tokens,
            });
        }

        let mut resp_parts = Vec::new();
        for fc in fn_calls {
            if abort_actions.load(Ordering::SeqCst) {
                return Ok(aborted_result(
                    "Stopped the current task.",
                    had_tool_error,
                    had_user_denial,
                    false,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    thoughts_tokens,
                ));
            }
            let name = fc["name"].as_str().unwrap_or("").to_string();
            let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
            let args_str = args.to_string();
            on_status("tool_call".to_string(), json!({"name": name})).await;
            let result = exec_tool(name.clone(), args).await;
            let (is_err, is_denied, summary) = classify_tool_outcome(&name, &result);
            if is_err {
                had_tool_error = true;
                failed_tools.push(summary.clone());
            }
            if is_denied {
                had_user_denial = true;
                failed_tools.push(summary.clone());
            }
            tool_events.push(summary.clone());
            on_status(
                "tool_result".to_string(),
                json!({"name": name, "ok": !is_err && !is_denied, "denied": is_denied, "summary": summary}),
            )
            .await;
            if abort_actions.load(Ordering::SeqCst) {
                return Ok(aborted_result(
                    "Stopped the current task.",
                    had_tool_error,
                    had_user_denial,
                    false,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    thoughts_tokens,
                ));
            }
            if let Some(loop_msg) = breaker.record(&name, &args_str, is_err) {
                return Ok(aborted_result(
                    &loop_msg,
                    had_tool_error,
                    had_user_denial,
                    true,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    thoughts_tokens,
                ));
            }
            let wrapped = guardrails::wrap_untrusted_tool_output(
                &name,
                &result,
                guardrails_cfg.block_prompt_injection,
            );
            resp_parts.push(json!({
                "functionResponse": {
                    "name": name,
                    "response": {"result": wrapped}
                }
            }));
        }
        contents.push(json!({"role": "user", "parts": resp_parts}));
    }
    Ok(AgentTurnResult {
        reply: "Reached maximum tool steps.".to_string(),
        had_tool_error,
        had_user_denial,
        hit_max_steps: true,
        tool_events,
        failed_tools,
        had_native_thinking,
        elapsed_ms: 0,
        prompt_tokens,
        output_tokens,
        thoughts_tokens,
    })
}

async fn run_anthropic(
    cfg: &LLMConfig,
    guardrails_cfg: &GuardrailsConfig,
    system_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    abort_actions: Arc<AtomicBool>,
    exec_tool: &mut ToolExec<'_>,
    on_status: &mut StatusCb<'_>,
) -> Result<AgentTurnResult, String> {
    let key = resolve_key(cfg);
    if key.is_empty() {
        return Err("Anthropic API key is not configured.".to_string());
    }
    let base = resolve_base_url(cfg);
    let client = http_client();

    let mut messages: Vec<Value> = history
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
    let mut prompt_tokens = None;
    let mut output_tokens = None;
    let mut breaker = LoopBreaker::new();

    for _ in 0..cfg.max_tool_steps {
        if abort_actions.load(Ordering::SeqCst) {
            return Ok(aborted_result(
                "Stopped the current task.",
                had_tool_error,
                had_user_denial,
                false,
                tool_events,
                failed_tools,
                had_native_thinking,
                prompt_tokens,
                output_tokens,
                None,
            ));
        }
        let mut payload = json!({
            "model": cfg.model,
            "max_tokens": 2048,
            "system": system_prompt,
            "messages": messages,
            "temperature": cfg.temperature
        });
        if !ant_tools.is_empty() {
            payload["tools"] = Value::Array(ant_tools.clone());
        }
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
            prompt_tokens = u.get("input_tokens").and_then(|v| v.as_u64()).or(prompt_tokens);
            output_tokens = u.get("output_tokens").and_then(|v| v.as_u64()).or(output_tokens);
        }
        let blocks = data["content"].as_array().cloned().unwrap_or_default();
        messages.push(json!({"role": "assistant", "content": blocks}));

        for b in &blocks {
            if b["type"] == "thinking" {
                if let Some(t) = b.get("thinking").and_then(|v| v.as_str()) {
                    emit_thought(on_status, t, "anthropic", &mut had_native_thinking).await;
                }
            }
        }

        let tool_uses: Vec<Value> = blocks
            .iter()
            .filter(|b| b["type"] == "tool_use")
            .cloned()
            .collect();
        if tool_uses.is_empty() {
            let text: Vec<String> = blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str().map(|s| s.to_string()))
                .collect();
            let raw_joined = text.join("\n");
            let (tagged_thought, clean_reply) = split_think_tags(&raw_joined);
            if let Some(t) = tagged_thought {
                emit_thought(on_status, &t, "anthropic-guided", &mut had_native_thinking).await;
            }
            return Ok(AgentTurnResult {
                reply: clean_reply,
                had_tool_error,
                had_user_denial,
                hit_max_steps: false,
                tool_events,
                failed_tools,
                had_native_thinking,
                elapsed_ms: 0,
                prompt_tokens,
                output_tokens,
                thoughts_tokens: None,
            });
        }

        let mut results = Vec::new();
        for tu in tool_uses {
            if abort_actions.load(Ordering::SeqCst) {
                return Ok(aborted_result(
                    "Stopped the current task.",
                    had_tool_error,
                    had_user_denial,
                    false,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    None,
                ));
            }
            let name = tu["name"].as_str().unwrap_or("").to_string();
            let args = tu.get("input").cloned().unwrap_or_else(|| json!({}));
            let args_str = args.to_string();
            on_status("tool_call".to_string(), json!({"name": name})).await;
            let result = exec_tool(name.clone(), args).await;
            let (is_err, is_denied, summary) = classify_tool_outcome(&name, &result);
            if is_err {
                had_tool_error = true;
                failed_tools.push(summary.clone());
            }
            if is_denied {
                had_user_denial = true;
                failed_tools.push(summary.clone());
            }
            tool_events.push(summary.clone());
            on_status(
                "tool_result".to_string(),
                json!({"name": name, "ok": !is_err && !is_denied, "denied": is_denied, "summary": summary}),
            )
            .await;
            if abort_actions.load(Ordering::SeqCst) {
                return Ok(aborted_result(
                    "Stopped the current task.",
                    had_tool_error,
                    had_user_denial,
                    false,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    None,
                ));
            }
            if let Some(loop_msg) = breaker.record(&name, &args_str, is_err) {
                return Ok(aborted_result(
                    &loop_msg,
                    had_tool_error,
                    had_user_denial,
                    true,
                    tool_events,
                    failed_tools,
                    had_native_thinking,
                    prompt_tokens,
                    output_tokens,
                    None,
                ));
            }
            let wrapped = guardrails::wrap_untrusted_tool_output(
                &name,
                &result,
                guardrails_cfg.block_prompt_injection,
            );
            results.push(json!({
                "type": "tool_result",
                "tool_use_id": tu["id"],
                "content": wrapped
            }));
        }
        messages.push(json!({"role": "user", "content": results}));
    }
    Ok(AgentTurnResult {
        reply: "Reached maximum tool steps.".to_string(),
        had_tool_error,
        had_user_denial,
        hit_max_steps: true,
        tool_events,
        failed_tools,
        had_native_thinking,
        elapsed_ms: 0,
        prompt_tokens,
        output_tokens,
        thoughts_tokens: None,
    })
}

pub async fn analyze_image(cfg: &LLMConfig, prompt: &str, image_b64: &str) -> Result<String, String> {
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
            return Err(format!("Vision HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
        }
        let data: Value = resp.json().await.map_err(|e| e.to_string())?;
        let parts = data["candidates"][0]["content"]["parts"].as_array().cloned().unwrap_or_default();
        let text: Vec<String> = parts
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
            .collect();
        return Ok(text.join("\n").trim().to_string());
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
        let blocks = data["content"].as_array().cloned().unwrap_or_default();
        let text: Vec<String> = blocks
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str().map(|s| s.to_string()))
            .collect();
        return Ok(text.join("\n").trim().to_string());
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
            .header("HTTP-Referer", "https://miko-assistant.netlify.app")
            .header("X-Title", "MIKO");
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Vision HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
    }
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    Ok(data["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string())
}
