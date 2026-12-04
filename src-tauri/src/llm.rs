use crate::config::LLMConfig;
use reqwest::Client;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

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

pub async fn run_agent_turn(
    cfg: &LLMConfig,
    system_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    mut exec_tool: ToolExec<'_>,
    mut on_status: StatusCb<'_>,
) -> Result<String, String> {
    match cfg.provider.as_str() {
        "gemini" => run_gemini(cfg, system_prompt, history, tools_schema, &mut exec_tool, &mut on_status).await,
        "anthropic" => run_anthropic(cfg, system_prompt, history, tools_schema, &mut exec_tool, &mut on_status).await,
        _ => run_openai_compat(cfg, system_prompt, history, tools_schema, &mut exec_tool, &mut on_status).await,
    }
}

async fn run_openai_compat(
    cfg: &LLMConfig,
    system_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    exec_tool: &mut ToolExec<'_>,
    on_status: &mut StatusCb<'_>,
) -> Result<String, String> {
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

    for _ in 0..cfg.max_tool_steps {
        let mut payload = json!({
            "model": cfg.model,
            "messages": messages,
            "temperature": cfg.temperature
        });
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
        let msg = data["choices"][0]["message"].clone();
        messages.push(msg.clone());

        let tool_calls = msg["tool_calls"].as_array().cloned().unwrap_or_default();
        if tool_calls.is_empty() {
            return Ok(msg["content"].as_str().unwrap_or("").trim().to_string());
        }

        for tc in tool_calls {
            let name = tc["function"]["name"].as_str().unwrap_or("").to_string();
            let args_val = match &tc["function"]["arguments"] {
                Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
                v => v.clone(),
            };
            on_status("tool_call".to_string(), json!({"name": name})).await;
            let result = exec_tool(name.clone(), args_val).await;
            messages.push(json!({
                "role": "tool",
                "tool_call_id": tc["id"].as_str().unwrap_or(&name),
                "content": result
            }));
        }
    }
    Ok("Reached maximum tool steps.".to_string())
}

async fn run_gemini(
    cfg: &LLMConfig,
    system_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    exec_tool: &mut ToolExec<'_>,
    on_status: &mut StatusCb<'_>,
) -> Result<String, String> {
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

    for _ in 0..cfg.max_tool_steps {
        let mut payload = json!({
            "systemInstruction": {"parts": [{"text": system_prompt}]},
            "contents": contents,
            "generationConfig": {"temperature": cfg.temperature}
        });
        if !tools_schema.is_empty() {
            payload["tools"] = json!([{"functionDeclarations": tools_schema}]);
        }
        let resp = client.post(&url).json(&payload).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Gemini HTTP {}: {}", resp.status(), resp.text().await.unwrap_or_default()));
        }
        let data: Value = resp.json().await.map_err(|e| e.to_string())?;
        let candidate = data["candidates"][0]["content"].clone();
        contents.push(candidate.clone());

        let parts = candidate["parts"].as_array().cloned().unwrap_or_default();
        let fn_calls: Vec<Value> = parts
            .iter()
            .filter_map(|p| p.get("functionCall").cloned())
            .collect();
        if fn_calls.is_empty() {
            let text: Vec<String> = parts
                .iter()
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
                .collect();
            return Ok(text.join("\n").trim().to_string());
        }

        let mut resp_parts = Vec::new();
        for fc in fn_calls {
            let name = fc["name"].as_str().unwrap_or("").to_string();
            let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
            on_status("tool_call".to_string(), json!({"name": name})).await;
            let result = exec_tool(name.clone(), args).await;
            resp_parts.push(json!({
                "functionResponse": {
                    "name": name,
                    "response": {"result": result}
                }
            }));
        }
        contents.push(json!({"role": "user", "parts": resp_parts}));
    }
    Ok("Reached maximum tool steps.".to_string())
}

async fn run_anthropic(
    cfg: &LLMConfig,
    system_prompt: &str,
    history: &[(String, String)],
    tools_schema: &[Value],
    exec_tool: &mut ToolExec<'_>,
    on_status: &mut StatusCb<'_>,
) -> Result<String, String> {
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

    for _ in 0..cfg.max_tool_steps {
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
        let blocks = data["content"].as_array().cloned().unwrap_or_default();
        messages.push(json!({"role": "assistant", "content": blocks}));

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
            return Ok(text.join("\n").trim().to_string());
        }

        let mut results = Vec::new();
        for tu in tool_uses {
            let name = tu["name"].as_str().unwrap_or("").to_string();
            let args = tu.get("input").cloned().unwrap_or_else(|| json!({}));
            on_status("tool_call".to_string(), json!({"name": name})).await;
            let result = exec_tool(name, args).await;
            results.push(json!({
                "type": "tool_result",
                "tool_use_id": tu["id"],
                "content": result
            }));
        }
        messages.push(json!({"role": "user", "content": results}));
    }
    Ok("Reached maximum tool steps.".to_string())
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
