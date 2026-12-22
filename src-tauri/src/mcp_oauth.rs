use crate::config::McpOAuthState;
use base64::Engine;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DPAPI_PREFIX: &str = "dpapi:";
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x2;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DataBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;

    fn CryptUnprotectData(
        p_data_in: *const DataBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(hmem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(
        h_algorithm: *mut std::ffi::c_void,
        pb_buffer: *mut u8,
        cb_buffer: u32,
        dw_flags: u32,
    ) -> i32;
}

fn oauth_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Encrypts a secret for the current Windows user via DPAPI (`CryptProtectData`).
/// Fails closed if OS encryption fails (never writes plaintext on error).
pub fn protect_secret(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    let mut bytes = plain.as_bytes().to_vec();
    let in_blob = DataBlob {
        cb_data: bytes.len() as u32,
        pb_data: bytes.as_mut_ptr(),
    };
    let mut out_blob = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pb_data.is_null() {
        return Err("Windows DPAPI CryptProtectData failed".to_string());
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
    let encoded = base64::engine::general_purpose::STANDARD.encode(slice);
    unsafe {
        LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
    }
    Ok(format!("{}{}", DPAPI_PREFIX, encoded))
}

/// Decrypts a `dpapi:<base64>` secret protected by `protect_secret`.
pub fn unprotect_secret(stored: &str) -> Result<String, String> {
    if stored.is_empty() {
        return Ok(String::new());
    }
    let Some(b64) = stored.strip_prefix(DPAPI_PREFIX) else {
        return Err("Stored OAuth secret is missing dpapi: envelope".to_string());
    };
    let mut cipher = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("Invalid base64 DPAPI blob: {}", e))?;
    let in_blob = DataBlob {
        cb_data: cipher.len() as u32,
        pb_data: cipher.as_mut_ptr(),
    };
    let mut out_blob = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pb_data.is_null() {
        return Err("Windows DPAPI CryptUnprotectData failed (token belongs to another user or PC)".to_string());
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
    let plain = String::from_utf8(slice.to_vec())
        .map_err(|e| format!("Decrypted secret is not UTF-8: {}", e));
    unsafe {
        LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
    }
    plain
}

fn random_urlsafe(byte_len: usize) -> Result<String, String> {
    let mut buf = vec![0u8; byte_len];
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(format!("BCryptGenRandom failed (NTSTATUS 0x{:08x})", status as u32));
    }
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&buf))
}

/// Pure-Rust FIPS 180-4 / RFC 6234 SHA-256 (avoids adding a new Cargo crate).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn generate_pkce_s256(verifier: &str) -> String {
    let digest = sha256(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn extract_origin(url: &str) -> Result<(String, String), String> {
    let trimmed = url.trim();
    let Some(scheme_idx) = trimmed.find("://") else {
        return Err(format!("Invalid MCP URL '{}'", trimmed));
    };
    let after_scheme = &trimmed[scheme_idx + 3..];
    let (authority, path) = match after_scheme.find('/') {
        Some(idx) => (&after_scheme[..idx], &after_scheme[idx..]),
        None => (after_scheme, ""),
    };
    let origin = format!("{}://{}", &trimmed[..scheme_idx], authority);
    let clean_path = path.split('?').next().unwrap_or("").trim_end_matches('/');
    Ok((origin, clean_path.to_string()))
}

/// Parses `resource_metadata="..."` from an HTTP `WWW-Authenticate` header (RFC 9728).
pub fn parse_www_authenticate_resource_metadata(header: &str) -> Option<String> {
    let low = header.to_ascii_lowercase();
    let key = "resource_metadata=";
    let pos = low.find(key)?;
    let rest = header[pos + key.len()..].trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        let val = quoted[..end].trim();
        if !val.is_empty() {
            return Some(val.to_string());
        }
    } else {
        let end = rest.find(|c: char| c == ',' || c.is_whitespace()).unwrap_or(rest.len());
        let val = rest[..end].trim();
        if !val.is_empty() {
            return Some(val.to_string());
        }
    }
    None
}

/// Parses the HTTP request line from the loopback OAuth callback, verifying `state` against CSRF.
pub fn parse_callback_request(request_line: &str, expected_state: &str) -> Result<String, String> {
    let target = request_line.split_whitespace().nth(1).unwrap_or("");
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut code = String::new();
    let mut state = String::new();
    let mut err = String::new();
    let mut err_desc = String::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let val = url_decode(v);
            match k {
                "code" => code = val,
                "state" => state = val,
                "error" => err = val,
                "error_description" => err_desc = val,
                _ => {}
            }
        }
    }
    if !err.is_empty() {
        let detail = if err_desc.is_empty() { err } else { format!("{}: {}", err, err_desc) };
        return Err(format!("Sign-in was declined or failed ({})", detail));
    }
    if state.is_empty() || state != expected_state {
        return Err("OAuth CSRF state mismatch — sign-in rejected for safety.".to_string());
    }
    if code.is_empty() {
        return Err("OAuth callback did not include an authorization code.".to_string());
    }
    Ok(code)
}

#[derive(Debug, Clone)]
pub struct OAuthMetadata {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: Option<String>,
    pub resource: Option<String>,
    pub scopes: Vec<String>,
}

pub async fn discover_oauth(mcp_url: &str) -> Result<OAuthMetadata, String> {
    let client = oauth_http_client();
    let (origin, path) = extract_origin(mcp_url)?;

    // 1. Probe MCP endpoint to read RFC 9728 WWW-Authenticate resource_metadata if present
    let mut prm_candidates: Vec<String> = Vec::new();
    if let Ok(resp) = client
        .post(mcp_url.trim())
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .body("{}")
        .send()
        .await
    {
        if let Some(www) = resp.headers().get("www-authenticate").and_then(|v| v.to_str().ok()) {
            if let Some(rm_url) = parse_www_authenticate_resource_metadata(www) {
                prm_candidates.push(rm_url);
            }
        }
    }
    if !path.is_empty() {
        prm_candidates.push(format!("{}/.well-known/oauth-protected-resource{}", origin, path));
    }
    prm_candidates.push(format!("{}/.well-known/oauth-protected-resource", origin));

    let mut auth_server_origin = origin.clone();
    let mut resource: Option<String> = None;
    let mut scopes: Vec<String> = Vec::new();

    for url in &prm_candidates {
        if let Ok(resp) = client.get(url).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(r) = v["resource"].as_str().filter(|s| !s.trim().is_empty()) {
                        resource = Some(r.trim().to_string());
                    }
                    if let Some(first_as) = v["authorization_servers"]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(|s| s.as_str())
                        .filter(|s| !s.trim().is_empty())
                    {
                        auth_server_origin = first_as.trim().trim_end_matches('/').to_string();
                    }
                    if let Some(arr) = v["scopes_supported"].as_array() {
                        scopes = arr
                            .iter()
                            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                            .filter(|s| !s.is_empty())
                            .collect();
                    }
                    break;
                }
            }
        }
    }

    // 2. Fetch RFC 8414 Authorization Server Metadata (fallback to OIDC discovery)
    let as_candidates = [
        format!("{}/.well-known/oauth-authorization-server", auth_server_origin),
        format!("{}/.well-known/openid-configuration", auth_server_origin),
    ];
    for as_url in &as_candidates {
        if let Ok(resp) = client.get(as_url).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    let auth_ep = v["authorization_endpoint"].as_str().unwrap_or("").trim().to_string();
                    let tok_ep = v["token_endpoint"].as_str().unwrap_or("").trim().to_string();
                    if !auth_ep.is_empty() && !tok_ep.is_empty() {
                        let reg_ep = v["registration_endpoint"]
                            .as_str()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty());
                        if scopes.is_empty() {
                            if let Some(arr) = v["scopes_supported"].as_array() {
                                scopes = arr
                                    .iter()
                                    .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                                    .filter(|s| !s.is_empty())
                                    .collect();
                            }
                        }
                        return Ok(OAuthMetadata {
                            authorization_endpoint: auth_ep,
                            token_endpoint: tok_ep,
                            registration_endpoint: reg_ep,
                            resource,
                            scopes,
                        });
                    }
                }
            }
        }
    }

    Err("NO_OAUTH: This connector does not advertise OAuth 2.1 sign-in; configure an API key or header manually.".to_string())
}

pub async fn register_client(reg_endpoint: &str, redirect_uri: &str) -> Result<(String, String), String> {
    let payload = json!({
        "client_name": "MIKO Desktop Assistant",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    });
    let resp = oauth_http_client()
        .post(reg_endpoint)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("OAuth registration request failed: {}", e))?;
    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("OAuth client registration failed ({}): {}", code, body));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid OAuth registration JSON: {}", e))?;
    let client_id = val["client_id"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "OAuth registration response missing client_id".to_string())?;
    let client_secret = val["client_secret"].as_str().unwrap_or("").trim().to_string();
    Ok((client_id, client_secret))
}

fn open_browser_url(url: &str) -> Result<(), String> {
    // Use explorer.exe / rundll32 so '&' in OAuth query strings is never parsed as a cmd.exe separator
    Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to open browser: {}", e))?;
    Ok(())
}

fn wait_for_loopback_callback(
    listener: TcpListener,
    expected_state: String,
    timeout: Duration,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Loopback listener setup failed: {}", e))?;
    let deadline = Instant::now() + timeout;

    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let raw = String::from_utf8_lossy(&buf[..n]);
                let first_line = raw.lines().next().unwrap_or("");
                // Ignore browser /favicon.ico requests and keep waiting for /callback
                if !first_line.contains("/callback") {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                let parsed = parse_callback_request(first_line, &expected_state);
                let (status_line, title, subtitle) = match &parsed {
                    Ok(_) => (
                        "HTTP/1.1 200 OK",
                        "Signed in to MIKO",
                        "You're connected! You can close this browser tab and return to MIKO.",
                    ),
                    Err(msg) => (
                        "HTTP/1.1 400 Bad Request",
                        "Sign-in could not complete",
                        msg.as_str(),
                    ),
                };
                let html = format!(
                    "<!doctype html><html><head><meta charset='utf-8'><title>{0}</title>\
                     <style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#0d141a;color:#f1f5f9;font-family:'Segoe UI',system-ui,sans-serif;}}\
                     .card{{max-width:420px;padding:32px 36px;border-radius:18px;background:#15202a;border:1px solid rgba(110,243,183,.35);text-align:center;box-shadow:0 18px 48px rgba(0,0,0,.4);}}\
                     h1{{margin:0 0 10px;font-size:22px;color:#6ef3b7;}}p{{margin:0;font-size:14px;line-height:1.5;color:#cbd5e1;}}</style>\
                     </head><body><div class='card'><h1>{0}</h1><p>{1}</p></div></body></html>",
                    title, subtitle
                );
                let resp = format!(
                    "{}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status_line,
                    html.len(),
                    html
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
                return parsed;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(e) => return Err(format!("OAuth loopback listener error: {}", e)),
        }
    }
    Err("Timed out waiting for browser sign-in (3 minutes). Click Sign In to try again.".to_string())
}

/// Runs the full one-click MCP OAuth 2.1 + PKCE + DCR sign-in flow and returns DPAPI-encrypted tokens.
pub async fn authorize_mcp_server(mcp_url: &str) -> Result<McpOAuthState, String> {
    let meta = discover_oauth(mcp_url).await?;
    let reg_ep = meta.registration_endpoint.as_deref().ok_or_else(|| {
        "NO_OAUTH: Server does not advertise Dynamic Client Registration; configure manually.".to_string()
    })?;

    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Failed to bind local OAuth callback port: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{}/callback", port);

    let (client_id, client_secret) = register_client(reg_ep, &redirect_uri).await?;
    let code_verifier = random_urlsafe(32)?;
    let code_challenge = generate_pkce_s256(&code_verifier);
    let state = random_urlsafe(24)?;
    let scope_str = meta.scopes.join(" ");

    let mut auth_url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state={}",
        meta.authorization_endpoint,
        url_encode(&client_id),
        url_encode(&redirect_uri),
        url_encode(&code_challenge),
        url_encode(&state),
    );
    if !scope_str.is_empty() {
        auth_url.push_str("&scope=");
        auth_url.push_str(&url_encode(&scope_str));
    }
    if let Some(ref res_uri) = meta.resource {
        auth_url.push_str("&resource=");
        auth_url.push_str(&url_encode(res_uri));
    }

    open_browser_url(&auth_url)?;

    let expected_state = state.clone();
    let code = tokio::task::spawn_blocking(move || {
        wait_for_loopback_callback(listener, expected_state, Duration::from_secs(180))
    })
    .await
    .map_err(|e| format!("OAuth callback task failed: {}", e))??;

    // Exchange authorization code + PKCE verifier for tokens
    let mut form = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
        url_encode(&code),
        url_encode(&redirect_uri),
        url_encode(&client_id),
        url_encode(&code_verifier),
    );
    if !client_secret.is_empty() {
        form.push_str("&client_secret=");
        form.push_str(&url_encode(&client_secret));
    }
    if let Some(ref res_uri) = meta.resource {
        form.push_str("&resource=");
        form.push_str(&url_encode(res_uri));
    }

    let tok_resp = oauth_http_client()
        .post(&meta.token_endpoint)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form)
        .send()
        .await
        .map_err(|e| format!("OAuth token exchange failed: {}", e))?;
    if !tok_resp.status().is_success() {
        let sc = tok_resp.status();
        let body = tok_resp.text().await.unwrap_or_default();
        return Err(format!("OAuth token exchange rejected ({}): {}", sc, body));
    }
    let tok_json: Value = tok_resp
        .json()
        .await
        .map_err(|e| format!("Invalid OAuth token JSON: {}", e))?;
    let access_plain = tok_json["access_token"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "OAuth token response missing access_token".to_string())?;
    let refresh_plain = tok_json["refresh_token"].as_str().unwrap_or("").trim().to_string();
    let expires_in = tok_json["expires_in"].as_i64().unwrap_or(0);
    let expires_at = if expires_in > 0 {
        now_unix_secs() + expires_in
    } else {
        0
    };
    let granted_scope = tok_json["scope"].as_str().unwrap_or(&scope_str).trim().to_string();

    Ok(McpOAuthState {
        access_token: protect_secret(&access_plain)?,
        refresh_token: protect_secret(&refresh_plain)?,
        expires_at,
        client_id,
        client_secret: protect_secret(&client_secret)?,
        token_endpoint: meta.token_endpoint,
        scopes: granted_scope,
    })
}

/// Returns `(plaintext_access_token, token_was_refreshed)`.
/// Automatically refreshes expired tokens (within 60s skew or when `force_refresh` is true) and
/// re-encrypts any rotated tokens via Windows DPAPI.
pub async fn ensure_fresh_access_token(
    oauth: &mut McpOAuthState,
    force_refresh: bool,
) -> Result<(String, bool), String> {
    let now = now_unix_secs();
    let expired = oauth.expires_at > 0 && now + 60 >= oauth.expires_at;
    if !force_refresh && !expired && !oauth.access_token.is_empty() {
        let plain = unprotect_secret(&oauth.access_token)?;
        return Ok((plain, false));
    }

    if oauth.refresh_token.is_empty() || oauth.token_endpoint.is_empty() {
        if !force_refresh && !oauth.access_token.is_empty() {
            return Ok((unprotect_secret(&oauth.access_token)?, false));
        }
        return Err("SIGN_IN_REQUIRED: OAuth session expired. Click Sign In to reconnect.".to_string());
    }

    let refresh_plain = unprotect_secret(&oauth.refresh_token)?;
    let secret_plain = unprotect_secret(&oauth.client_secret).unwrap_or_default();
    let mut form = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        url_encode(&refresh_plain),
        url_encode(&oauth.client_id),
    );
    if !secret_plain.is_empty() {
        form.push_str("&client_secret=");
        form.push_str(&url_encode(&secret_plain));
    }

    let resp = oauth_http_client()
        .post(&oauth.token_endpoint)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form)
        .send()
        .await
        .map_err(|e| format!("SIGN_IN_REQUIRED: Token refresh failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "SIGN_IN_REQUIRED: Token refresh rejected ({}). Click Sign In to reconnect.",
            resp.status()
        ));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("SIGN_IN_REQUIRED: Invalid refresh response: {}", e))?;
    let new_access = val["access_token"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "SIGN_IN_REQUIRED: Refresh response missing access_token".to_string())?;
    oauth.access_token = protect_secret(&new_access)?;
    if let Some(new_ref) = val["refresh_token"].as_str().filter(|s| !s.trim().is_empty()) {
        oauth.refresh_token = protect_secret(new_ref.trim())?;
    }
    if let Some(exp) = val["expires_in"].as_i64().filter(|&x| x > 0) {
        oauth.expires_at = now_unix_secs() + exp;
    }
    Ok((new_access, true))
}
