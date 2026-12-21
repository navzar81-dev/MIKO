use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const MAX_PREVIEW_ENTRIES: usize = 24;

#[derive(Debug, Clone)]
pub struct PreviewHandle {
    pub url: String,
    pub file_path: String,
}

struct PreviewStore {
    entries: HashMap<String, String>,
    order: VecDeque<String>,
}

impl PreviewStore {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn insert(&mut self, id: String, html: String) {
        if self.entries.contains_key(&id) {
            self.entries.insert(id, html);
            return;
        }
        while self.order.len() >= MAX_PREVIEW_ENTRIES {
            if let Some(old) = self.order.pop_front() {
                self.entries.remove(&old);
            }
        }
        self.order.push_back(id.clone());
        self.entries.insert(id, html);
    }

    fn get(&self, id: &str) -> Option<&String> {
        self.entries.get(id)
    }
}

struct PreviewServer {
    port: u16,
    store: Arc<Mutex<PreviewStore>>,
}

static SERVER: OnceLock<Result<PreviewServer, String>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn ensure_server() -> Result<&'static PreviewServer, String> {
    let res = SERVER.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Failed to bind preview server: {}", e))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("Failed to read preview server port: {}", e))?
            .port();
        let store = Arc::new(Mutex::new(PreviewStore::new()));
        let store_loop = store.clone();
        std::thread::Builder::new()
            .name("miko-preview-http".to_string())
            .spawn(move || {
                for stream_res in listener.incoming() {
                    let Ok(stream) = stream_res else {
                        continue;
                    };
                    let st = store_loop.clone();
                    std::thread::spawn(move || handle_connection(stream, st));
                }
            })
            .map_err(|e| format!("Failed to spawn preview thread: {}", e))?;

        Ok(PreviewServer { port, store })
    });

    match res {
        Ok(srv) => Ok(srv),
        Err(e) => Err(e.clone()),
    }
}

fn handle_connection(mut stream: TcpStream, store: Arc<Mutex<PreviewStore>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut buf = [0u8; 4096];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("");
    let path = raw_target.split('?').next().unwrap_or("");

    let body_opt = if method == "GET" {
        if let Some(id) = path.strip_prefix("/p/") {
            if !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                store
                    .lock()
                    .ok()
                    .and_then(|guard| guard.get(id).cloned())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if let Some(html) = body_opt {
        let bytes = html.as_bytes();
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(bytes);
    } else {
        let resp = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
        let _ = stream.write_all(resp.as_bytes());
    }
    let _ = stream.flush();
}

pub fn save_html_preview_file(title: &str, html: &str) -> Result<String, String> {
    let base = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Documents")
        .join("MIKO Previews");
    std::fs::create_dir_all(&base).map_err(|e| format!("Failed to create previews folder: {}", e))?;

    let slug: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() {
        "miko-preview".to_string()
    } else {
        slug.chars().take(54).collect()
    };
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let file_path = base.join(format!("{}-{}.html", slug, ts));
    std::fs::write(&file_path, html).map_err(|e| format!("Failed to save HTML preview: {}", e))?;
    Ok(file_path.to_string_lossy().to_string())
}

pub fn register_html_memory_only(html: &str) -> Result<String, String> {
    let srv = ensure_server()?;
    let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let ms = chrono::Utc::now().timestamp_millis();
    let id = format!("{}-{}", ms, seq);
    srv.store
        .lock()
        .map_err(|_| "Preview server store locked.".to_string())?
        .insert(id.clone(), html.to_string());
    Ok(format!("http://127.0.0.1:{}/p/{}", srv.port, id))
}

pub fn register_html_preview(title: &str, html: &str) -> Result<PreviewHandle, String> {
    let file_path = save_html_preview_file(title, html)?;
    let url = register_html_memory_only(html)?;
    Ok(PreviewHandle { url, file_path })
}

pub fn extract_html_document(raw: &str) -> Result<String, String> {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix("```html").or_else(|| s.strip_prefix("```HTML")) {
        s = rest.trim();
        if let Some(end) = s.rfind("```") {
            s = s[..end].trim();
        }
    } else if let Some(rest) = s.strip_prefix("```") {
        s = rest.trim();
        if let Some(end) = s.rfind("```") {
            s = s[..end].trim();
        }
    }
    if s.is_empty() {
        return Err("Visual generator returned empty HTML output.".to_string());
    }

    let lower = s.to_ascii_lowercase();
    let start_opt = lower.find("<!doctype html").or_else(|| lower.find("<html"));
    if let Some(start) = start_opt {
        let sliced = &s[start..];
        let sliced_lower = sliced.to_ascii_lowercase();
        let end = sliced_lower
            .rfind("</html>")
            .map(|i| i + "</html>".len())
            .unwrap_or(sliced.len());
        return Ok(sliced[..end].trim().to_string());
    }

    if lower.contains("<body") || lower.contains("<div") || lower.contains("<svg") || lower.contains("<canvas") {
        return Ok(format!(
            "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"UTF-8\"></head><body>{}</body></html>",
            s
        ));
    }
    Err("Visual generator did not return valid HTML markup.".to_string())
}
