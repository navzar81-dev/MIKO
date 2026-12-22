use crate::config::{McpOAuthState, McpServerConfig};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

fn mcp_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(8))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct McpDiscoveredTool {
    pub exposed_name: String,
    pub original_name: String,
    pub description: String,
    pub parameters: Value,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpServerStatus {
    pub name: String,
    pub transport: String,
    pub connected: bool,
    pub status_text: String,
    pub tools: Vec<McpDiscoveredTool>,
}

struct StdioConn {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

enum TransportConn {
    Stdio(StdioConn),
    Http {
        url: String,
        headers: BTreeMap<String, String>,
        oauth: Option<McpOAuthState>,
        session_id: Option<String>,
        next_id: u64,
    },
}

pub fn extract_jsonrpc_from_http_body(body: &str) -> Result<Value, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("Empty HTTP response body from MCP server".to_string());
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return serde_json::from_str::<Value>(trimmed).map_err(|e| e.to_string());
    }

    let mut parsed = Vec::new();
    let mut event_buf = String::new();
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty() {
            if !event_buf.is_empty() {
                if let Ok(val) = serde_json::from_str::<Value>(&event_buf) {
                    parsed.push(val);
                }
                event_buf.clear();
            }
            continue;
        }
        if let Some(rest) = t.strip_prefix("data:") {
            let payload = rest.trim();
            if !payload.is_empty() && payload != "[DONE]" {
                if !event_buf.is_empty() {
                    event_buf.push('\n');
                }
                event_buf.push_str(payload);
            }
        }
    }
    if !event_buf.is_empty() {
        if let Ok(val) = serde_json::from_str::<Value>(&event_buf) {
            parsed.push(val);
        }
    }

    if let Some(best) = parsed
        .iter()
        .rev()
        .find(|v| v.get("result").is_some() || v.get("error").is_some())
        .cloned()
    {
        return Ok(best);
    }
    parsed
        .into_iter()
        .last()
        .ok_or_else(|| "Invalid HTTP/SSE JSON-RPC response".to_string())
}

pub struct McpManager {
    conns: Mutex<BTreeMap<String, Arc<Mutex<TransportConn>>>>,
    statuses: Mutex<BTreeMap<String, McpServerStatus>>,
    tool_map: Mutex<BTreeMap<String, (String, String, Value)>>, // exposed -> (server, orig, schema)
}

impl McpManager {
    pub fn new() -> Self {
        Self {
            conns: Mutex::new(BTreeMap::new()),
            statuses: Mutex::new(BTreeMap::new()),
            tool_map: Mutex::new(BTreeMap::new()),
        }
    }

    pub async fn reload(&self, servers: &[McpServerConfig]) -> Vec<(String, McpOAuthState)> {
        self.conns.lock().await.clear();
        self.statuses.lock().await.clear();
        self.tool_map.lock().await.clear();
        let mut refreshed_tokens: Vec<(String, McpOAuthState)> = Vec::new();

        let mut join_set = tokio::task::JoinSet::new();
        for srv in servers {
            if srv.name.trim().is_empty() {
                continue;
            }
            if !srv.enabled {
                self.statuses.lock().await.insert(
                    srv.name.clone(),
                    McpServerStatus {
                        name: srv.name.clone(),
                        transport: srv.transport.clone(),
                        connected: false,
                        status_text: "Disabled".to_string(),
                        tools: vec![],
                    },
                );
                continue;
            }
            let srv_owned = srv.clone();
            join_set.spawn(async move {
                let res = connect_and_list(&srv_owned).await;
                (srv_owned, res)
            });
        }

        while let Some(joined) = join_set.join_next().await {
            let Ok((srv, res)) = joined else {
                continue;
            };
            match res {
                Ok((conn, raw_tools, refreshed_oa)) => {
                    if let Some(oa) = refreshed_oa {
                        refreshed_tokens.push((srv.name.clone(), oa));
                    }
                    let mut discovered = Vec::new();
                    let mut tmap = self.tool_map.lock().await;
                    for t in raw_tools {
                        let orig = t["name"].as_str().unwrap_or("").to_string();
                        if orig.is_empty() {
                            continue;
                        }
                        let desc = t["description"].as_str().unwrap_or(&orig).to_string();
                        let params = t
                            .get("inputSchema")
                            .cloned()
                            .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
                        let exposed = format!(
                            "mcp_{}_{}",
                            srv.name.replace('-', "_"),
                            orig.replace('-', "_")
                        );
                        let is_enabled = !srv.disabled_tools.contains(&orig);
                        if is_enabled {
                            let schema = json!({
                                "name": exposed,
                                "description": format!("[MCP:{}] {}", srv.name, desc),
                                "parameters": params
                            });
                            tmap.insert(exposed.clone(), (srv.name.clone(), orig.clone(), schema));
                        }
                        discovered.push(McpDiscoveredTool {
                            exposed_name: exposed,
                            original_name: orig,
                            description: desc,
                            parameters: params,
                            enabled: is_enabled,
                        });
                    }
                    let count = discovered.iter().filter(|d| d.enabled).count();
                    self.conns
                        .lock()
                        .await
                        .insert(srv.name.clone(), Arc::new(Mutex::new(conn)));
                    self.statuses.lock().await.insert(
                        srv.name.clone(),
                        McpServerStatus {
                            name: srv.name.clone(),
                            transport: srv.transport.clone(),
                            connected: true,
                            status_text: format!("Connected ({} active tools)", count),
                            tools: discovered,
                        },
                    );
                }
                Err(err) => {
                    let status_text = if err.starts_with("SIGN_IN_REQUIRED") || err.contains("MCP HTTP 401") {
                        "Sign-In Required".to_string()
                    } else {
                        format!("Unavailable: {}", err)
                    };
                    self.statuses.lock().await.insert(
                        srv.name.clone(),
                        McpServerStatus {
                            name: srv.name.clone(),
                            transport: srv.transport.clone(),
                            connected: false,
                            status_text,
                            tools: vec![],
                        },
                    );
                }
            }
        }
        refreshed_tokens
    }

    pub async fn tool_schemas(&self) -> Vec<Value> {
        self.tool_map
            .lock()
            .await
            .values()
            .map(|(_, _, s)| s.clone())
            .collect()
    }

    pub async fn get_statuses(&self) -> Vec<McpServerStatus> {
        self.statuses.lock().await.values().cloned().collect()
    }

    pub async fn call_tool(&self, exposed_name: &str, args: Value) -> String {
        let entry = self.tool_map.lock().await.get(exposed_name).cloned();
        let Some((srv_name, orig_name, _)) = entry else {
            return format!("Unknown MCP tool: {}", exposed_name);
        };
        let conn_arc = self.conns.lock().await.get(&srv_name).cloned();
        let Some(conn_arc) = conn_arc else {
            return format!("MCP server '{}' is not connected.", srv_name);
        };
        let mut conn = conn_arc.lock().await;
        let is_stdio = matches!(&*conn, TransportConn::Stdio(_));
        let rpc_res = match tokio::time::timeout(
            std::time::Duration::from_secs(30),
            rpc_call(&mut conn, "tools/call", json!({"name": orig_name, "arguments": args})),
        )
        .await
        {
            Ok(r) => r,
            Err(_) => {
                drop(conn);
                if is_stdio {
                    self.conns.lock().await.remove(&srv_name);
                    if let Some(st) = self.statuses.lock().await.get_mut(&srv_name) {
                        st.connected = false;
                        st.status_text = "Timed out (reload MCP to reconnect)".to_string();
                    }
                }
                return format!("MCP error ({}): timed out after 30s", exposed_name);
            }
        };
        match rpc_res {
            Ok(res) => {
                let parts: Vec<String> = res["content"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|c| c["text"].as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                if parts.is_empty() {
                    res.to_string()
                } else {
                    parts.join("\n")
                }
            }
            Err(e) => format!("MCP error ({}): {}", exposed_name, e),
        }
    }
}

pub async fn test_server_once(srv: &McpServerConfig) -> Result<Vec<String>, String> {
    let (_conn, raw_tools, _refreshed) = connect_and_list(srv).await?;
    Ok(raw_tools
        .into_iter()
        .filter_map(|t| t["name"].as_str().map(|s| s.to_string()))
        .collect())
}

async fn connect_and_list(
    srv: &McpServerConfig,
) -> Result<(TransportConn, Vec<Value>, Option<McpOAuthState>), String> {
    let mut refreshed_oauth: Option<McpOAuthState> = None;
    let mut conn = if srv.transport == "http" {
        if srv.url.trim().is_empty() {
            return Err("URL is empty".to_string());
        }
        let mut headers = srv.headers.clone();
        let mut oa_opt = srv.oauth.clone();
        if let Some(ref mut oa) = oa_opt {
            if !oa.access_token.is_empty() || !oa.refresh_token.is_empty() {
                let (plain, refreshed) = crate::mcp_oauth::ensure_fresh_access_token(oa, false).await?;
                headers.insert("Authorization".to_string(), format!("Bearer {}", plain));
                if refreshed {
                    refreshed_oauth = Some(oa.clone());
                }
            }
        }
        TransportConn::Http {
            url: srv.url.trim().to_string(),
            headers,
            oauth: oa_opt,
            session_id: None,
            next_id: 1,
        }
    } else {
        if srv.command.trim().is_empty() {
            return Err("Command is empty".to_string());
        }
        let mut cmd = Command::new(srv.command.trim());
        cmd.kill_on_drop(true);
        cmd.args(&srv.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        for (k, v) in &srv.env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().map_err(|e| format!("Spawn failed: {}", e))?;
        let stdin = child.stdin.take().ok_or("No stdin")?;
        let stdout = child.stdout.take().ok_or("No stdout")?;
        TransportConn::Stdio(StdioConn {
            _child: child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        })
    };

    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        rpc_call(
            &mut conn,
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "miko-rust", "version": "1.3.0"}
            }),
        ),
    )
    .await
    .map_err(|_| "Initialize timed out".to_string())??;

    // Best-effort initialized notification for stdio
    if let TransportConn::Stdio(ref mut sc) = conn {
        let notif = json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string();
        let _ = sc.stdin.write_all(format!("{}\n", notif).as_bytes()).await;
        let _ = sc.stdin.flush().await;
    }

    let list_res = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        rpc_call(&mut conn, "tools/list", json!({})),
    )
    .await
    .map_err(|_| "tools/list timed out".to_string())??;

    let tools = list_res["tools"].as_array().cloned().unwrap_or_default();
    if refreshed_oauth.is_none() {
        if let TransportConn::Http { oauth: Some(ref oa), .. } = conn {
            if srv.oauth.as_ref().map(|orig| orig.access_token.as_str()) != Some(oa.access_token.as_str()) {
                refreshed_oauth = Some(oa.clone());
            }
        }
    }
    Ok((conn, tools, refreshed_oauth))
}

async fn rpc_call(conn: &mut TransportConn, method: &str, params: Value) -> Result<Value, String> {
    match conn {
        TransportConn::Stdio(sc) => {
            let id = sc.next_id;
            sc.next_id += 1;
            let req = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
            sc.stdin
                .write_all(format!("{}\n", req).as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            sc.stdin.flush().await.map_err(|e| e.to_string())?;

            let mut line = String::new();
            loop {
                line.clear();
                let n = sc
                    .stdout
                    .read_line(&mut line)
                    .await
                    .map_err(|e| e.to_string())?;
                if n == 0 {
                    return Err("EOF from MCP server".to_string());
                }
                if let Ok(val) = serde_json::from_str::<Value>(line.trim()) {
                    if val.get("id").and_then(|v| v.as_u64()) == Some(id) {
                        if let Some(err) = val.get("error") {
                            return Err(err.to_string());
                        }
                        return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                    }
                }
            }
        }
        TransportConn::Http {
            url,
            headers,
            oauth,
            session_id,
            next_id,
        } => {
            let id = *next_id;
            *next_id += 1;
            let req = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
            let mut attempt = 0u8;
            loop {
                attempt += 1;
                let mut rb = mcp_http_client()
                    .post(url.as_str())
                    .header("Accept", "application/json, text/event-stream")
                    .header("Content-Type", "application/json");
                for (k, v) in headers.iter() {
                    let key = k.trim();
                    if !key.is_empty() {
                        rb = rb.header(key, v.as_str());
                    }
                }
                if let Some(sid) = session_id.as_deref() {
                    rb = rb.header("Mcp-Session-Id", sid);
                }
                let resp = rb.json(&req).send().await.map_err(|e| e.to_string())?;
                if let Some(sid_hdr) = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
                    let clean = sid_hdr.trim();
                    if !clean.is_empty() {
                        *session_id = Some(clean.to_string());
                    }
                }
                if resp.status().as_u16() == 401 && attempt == 1 {
                    if let Some(ref mut oa) = oauth {
                        if !oa.refresh_token.is_empty() {
                            if let Ok((new_plain, _)) =
                                crate::mcp_oauth::ensure_fresh_access_token(oa, true).await
                            {
                                headers.insert(
                                    "Authorization".to_string(),
                                    format!("Bearer {}", new_plain),
                                );
                                continue;
                            }
                        }
                    }
                    return Err("SIGN_IN_REQUIRED: MCP HTTP 401 Unauthorized".to_string());
                }
                if !resp.status().is_success() {
                    return Err(format!(
                        "MCP HTTP {}: {}",
                        resp.status(),
                        resp.text().await.unwrap_or_default()
                    ));
                }
                let body = resp.text().await.map_err(|e| e.to_string())?;
                let val = extract_jsonrpc_from_http_body(&body)?;
                if let Some(err) = val.get("error") {
                    return Err(err.to_string());
                }
                return Ok(val.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }
}

pub fn parse_mcp_config_json(raw_json: Option<String>) -> Result<Vec<McpServerConfig>, String> {
    let text = match raw_json {
        Some(s) if !s.trim().is_empty() => s,
        _ => {
            let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
            let p = PathBuf::from(home).join(".gemini").join("config").join("mcp_config.json");
            std::fs::read_to_string(&p)
                .map_err(|e| format!("Could not read {}: {}", p.display(), e))?
        }
    };
    let val: Value = serde_json::from_str(&text).map_err(|e| format!("Invalid JSON: {}", e))?;
    let servers = val["mcpServers"]
        .as_object()
        .ok_or_else(|| "Missing 'mcpServers' object".to_string())?;

    let mut out = Vec::new();
    for (name, cfg) in servers {
        let disabled = cfg["disabled"].as_bool().unwrap_or(false);
        let url = cfg["url"].as_str().unwrap_or("").to_string();
        let command = cfg["command"].as_str().unwrap_or("").to_string();
        let transport = if !url.is_empty() && command.is_empty() {
            "http".to_string()
        } else {
            "stdio".to_string()
        };
        let args = cfg["args"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let mut env = BTreeMap::new();
        if let Some(obj) = cfg["env"].as_object() {
            for (k, v) in obj {
                if let Some(sv) = v.as_str() {
                    env.insert(k.clone(), sv.to_string());
                }
            }
        }
        let mut headers = BTreeMap::new();
        if let Some(obj) = cfg["headers"].as_object() {
            for (k, v) in obj {
                if let Some(sv) = v.as_str() {
                    headers.insert(k.clone(), sv.to_string());
                }
            }
        }
        out.push(McpServerConfig {
            name: name.clone(),
            transport,
            command,
            args,
            url,
            env,
            headers,
            enabled: !disabled,
            disabled_tools: vec![],
            oauth: None,
        });
    }
    Ok(out)
}
