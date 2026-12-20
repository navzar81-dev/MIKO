use crate::config::data_dir;
use crate::tools::is_safe_fetch_url;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

pub const BROWSER_WINDOW_LABEL: &str = "miko_browser";
const MAX_TABS: usize = 8;

static NEXT_TAB_NUM: AtomicU64 = AtomicU64::new(2);
static TAB_LOADING: LazyLock<Mutex<HashMap<String, bool>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static TAB_LIST: LazyLock<Mutex<Vec<String>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
static ACTIVE_TAB: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new(BROWSER_WINDOW_LABEL.to_string()));

#[derive(Debug, Clone, Serialize)]
pub struct BrowserTabStatus {
    pub tab_id: String,
    pub title: String,
    pub url: String,
    pub active: bool,
    pub visible: bool,
    pub loading: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MikoBrowserStatus {
    pub open_tabs: usize,
    pub active_tab: String,
    pub any_visible: bool,
    pub profile_dir: String,
}

pub fn browser_profile_dir() -> PathBuf {
    let dir = data_dir().join("browser_profile");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn validate_browser_url(raw: &str) -> Result<tauri::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL cannot be empty.".to_string());
    }
    let normalized = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if !trimmed.contains("://") && !trimmed.contains(':') && trimmed.contains('.') {
        format!("https://{}", trimmed)
    } else {
        trimmed.to_string()
    };
    is_safe_fetch_url(&normalized)?;
    tauri::Url::parse(&normalized).map_err(|e| format!("Invalid URL '{}': {}", normalized, e))
}

fn resolve_target_label(tab_id: Option<&str>) -> String {
    if let Some(t) = tab_id.map(str::trim).filter(|s| !s.is_empty()) {
        return t.to_string();
    }
    ACTIVE_TAB
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| BROWSER_WINDOW_LABEL.to_string())
}

fn register_tab(label: &str) {
    if let Ok(mut list) = TAB_LIST.lock() {
        if !list.iter().any(|x| x == label) {
            list.push(label.to_string());
        }
    }
    if let Ok(mut act) = ACTIVE_TAB.lock() {
        *act = label.to_string();
    }
}

fn unregister_tab(label: &str) {
    if let Ok(mut list) = TAB_LIST.lock() {
        list.retain(|x| x != label);
        let fallback = list
            .first()
            .cloned()
            .unwrap_or_else(|| BROWSER_WINDOW_LABEL.to_string());
        if let Ok(mut act) = ACTIVE_TAB.lock() {
            if *act == label {
                *act = fallback;
            }
        }
    }
    if let Ok(mut ld) = TAB_LOADING.lock() {
        ld.remove(label);
    }
}

pub fn is_browser_window_label(label: &str) -> bool {
    label == BROWSER_WINDOW_LABEL || label.starts_with("miko_browser_")
}

fn build_browser_window(
    app: &AppHandle,
    label: &str,
    initial_url: tauri::Url,
    visible: bool,
) -> Result<tauri::WebviewWindow, String> {
    let label_load = label.to_string();
    let win = WebviewWindowBuilder::new(app, label, WebviewUrl::External(initial_url))
        .title(if label == BROWSER_WINDOW_LABEL {
            "MIKO Browser".to_string()
        } else {
            format!("MIKO Browser ({})", label.trim_start_matches("miko_browser_"))
        })
        .inner_size(1240.0, 820.0)
        .min_inner_size(720.0, 480.0)
        .center()
        .visible(visible)
        .data_directory(browser_profile_dir())
        .on_page_load(move |_win, payload| {
            let loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
            if let Ok(mut ld) = TAB_LOADING.lock() {
                ld.insert(label_load.clone(), loading);
            }
        })
        .build()
        .map_err(|e| format!("Failed to create MIKO Browser tab: {}", e))?;

    register_tab(label);
    if visible {
        let _ = win.set_focus();
    }
    Ok(win)
}

pub fn open_or_navigate(
    app: &AppHandle,
    url: Option<&str>,
    visible: bool,
) -> Result<String, String> {
    let label = resolve_target_label(None);
    open_or_navigate_tab(app, &label, url, visible)
}

pub fn open_or_navigate_tab(
    app: &AppHandle,
    label: &str,
    url: Option<&str>,
    visible: bool,
) -> Result<String, String> {
    let target_url = match url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(u) => Some(validate_browser_url(u)?),
        None => None,
    };

    if let Some(win) = app.get_webview_window(label) {
        if let Some(ref u) = target_url {
            if let Ok(mut ld) = TAB_LOADING.lock() {
                ld.insert(label.to_string(), true);
            }
            win.navigate(u.clone())
                .map_err(|e| format!("Failed to navigate MIKO Browser: {}", e))?;
        }
        register_tab(label);
        if visible {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
        let current = win.url().map(|u| u.to_string()).unwrap_or_default();
        return Ok(format!(
            "MIKO Browser [{}] {} ({}).",
            label,
            if target_url.is_some() { "navigated to" } else { "ready at" },
            target_url.map(|u| u.to_string()).unwrap_or(current)
        ));
    }

    let initial_url = target_url
        .clone()
        .unwrap_or_else(|| tauri::Url::parse("https://www.google.com").unwrap());
    build_browser_window(app, label, initial_url.clone(), visible)?;
    Ok(format!(
        "Opened MIKO Browser [{}] ({}) at {}.",
        label,
        if visible { "visible" } else { "hidden background" },
        initial_url
    ))
}

pub fn new_tab(app: &AppHandle, url: Option<&str>, visible: bool) -> Result<String, String> {
    let open_count = list_tabs(app).len();
    if open_count >= MAX_TABS {
        return Err(format!(
            "Maximum of {} MIKO Browser tabs reached. Close an unused tab first.",
            MAX_TABS
        ));
    }
    let label = if app.get_webview_window(BROWSER_WINDOW_LABEL).is_none() {
        BROWSER_WINDOW_LABEL.to_string()
    } else {
        let n = NEXT_TAB_NUM.fetch_add(1, Ordering::SeqCst);
        format!("miko_browser_{}", n)
    };
    open_or_navigate_tab(app, &label, url, visible)
}

pub fn list_tabs(app: &AppHandle) -> Vec<BrowserTabStatus> {
    let active = ACTIVE_TAB
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| BROWSER_WINDOW_LABEL.to_string());
    let labels = TAB_LIST.lock().map(|g| g.clone()).unwrap_or_default();
    let loading_map = TAB_LOADING.lock().map(|g| g.clone()).unwrap_or_default();
    let mut out = Vec::new();
    for lbl in labels {
        if let Some(win) = app.get_webview_window(&lbl) {
            out.push(BrowserTabStatus {
                tab_id: lbl.clone(),
                title: win.title().unwrap_or_else(|_| lbl.clone()),
                url: win.url().map(|u| u.to_string()).unwrap_or_default(),
                active: lbl == active,
                visible: win.is_visible().unwrap_or(false),
                loading: *loading_map.get(&lbl).unwrap_or(&false),
            });
        }
    }
    out
}

pub fn switch_tab(app: &AppHandle, tab_id: &str) -> Result<String, String> {
    let lbl = tab_id.trim();
    let Some(win) = app.get_webview_window(lbl) else {
        return Err(format!("Tab '{}' not found.", lbl));
    };
    register_tab(lbl);
    if win.is_visible().unwrap_or(false) {
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
    let url = win.url().map(|u| u.to_string()).unwrap_or_default();
    Ok(format!("Switched active MIKO Browser tab to '{}' ({}).", lbl, url))
}

pub fn close_tab(app: &AppHandle, tab_id: Option<&str>) -> Result<String, String> {
    let lbl = resolve_target_label(tab_id);
    let Some(win) = app.get_webview_window(&lbl) else {
        unregister_tab(&lbl);
        return Ok(format!("Tab '{}' was already closed.", lbl));
    };
    win.destroy().map_err(|e| format!("Failed to close tab '{}': {}", lbl, e))?;
    unregister_tab(&lbl);
    Ok(format!("Closed MIKO Browser tab '{}'.", lbl))
}

pub fn set_visibility(app: &AppHandle, visible: bool) -> Result<String, String> {
    let tabs = list_tabs(app);
    if tabs.is_empty() {
        return Err("MIKO Browser is not open yet. Call browser_open first.".to_string());
    }
    let active = resolve_target_label(None);
    if visible {
        if let Some(win) = app.get_webview_window(&active) {
            let _ = win.unminimize();
            win.show().map_err(|e| format!("Failed to show MIKO Browser: {}", e))?;
            let _ = win.set_focus();
        }
        Ok(format!("MIKO Browser [{}] is now visible.", active))
    } else {
        for t in tabs {
            if let Some(win) = app.get_webview_window(&t.tab_id) {
                let _ = win.hide();
            }
        }
        Ok("MIKO Browser is now hidden in the background.".to_string())
    }
}

pub fn close_browser(app: &AppHandle) -> Result<String, String> {
    let tabs = list_tabs(app);
    for t in tabs {
        if let Some(win) = app.get_webview_window(&t.tab_id) {
            let _ = win.destroy();
        }
        unregister_tab(&t.tab_id);
    }
    Ok("Closed all MIKO Browser tabs.".to_string())
}

pub fn get_status(app: &AppHandle) -> MikoBrowserStatus {
    let tabs = list_tabs(app);
    let active = resolve_target_label(None);
    MikoBrowserStatus {
        open_tabs: tabs.len(),
        active_tab: active,
        any_visible: tabs.iter().any(|t| t.visible),
        profile_dir: browser_profile_dir().to_string_lossy().to_string(),
    }
}

pub fn clear_profile(app: &AppHandle) -> Result<String, String> {
    let _ = close_browser(app);
    let dir = browser_profile_dir();
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| format!("Failed to clear browser profile (close any open webview first): {}", e))?;
    }
    let _ = std::fs::create_dir_all(&dir);
    Ok("Cleared MIKO Browser cookies, cache, and session data.".to_string())
}

/// Runs JS directly via WebView2's native `ICoreWebView2::ExecuteScript` (no 4 KB title cap).
pub async fn eval_json(
    app: &AppHandle,
    tab_id: Option<&str>,
    js_body: &str,
    timeout_ms: u64,
) -> Result<Value, String> {
    let lbl = resolve_target_label(tab_id);
    let Some(win) = app.get_webview_window(&lbl) else {
        return Err(format!("MIKO Browser tab '{}' is not open. Call browser_open first.", lbl));
    };

    let wrapped_js = format!(
        r#"(function() {{
  try {{
    var __val = (function() {{ {body} }})();
    return {{ ok: true, data: __val }};
  }} catch (e) {{
    return {{ ok: false, error: String(e && e.message ? e.message : e) }};
  }}
}})()"#,
        body = js_body
    );

    #[cfg(windows)]
    let raw = {
        use webview2_com::ExecuteScriptCompletedHandler;
        use windows_core::HSTRING;

        let (tx, rx) = oneshot::channel::<Result<String, String>>();
        let tx_cell = Arc::new(Mutex::new(Some(tx)));
        let script = HSTRING::from(wrapped_js);

        win.with_webview(move |wv| {
            let core_res = unsafe { wv.controller().CoreWebView2() };
            match core_res {
                Ok(core) => {
                    let tx_cb = tx_cell.clone();
                    let handler = ExecuteScriptCompletedHandler::create(Box::new(move |hr, result| {
                        if let Ok(mut guard) = tx_cb.lock() {
                            if let Some(sender) = guard.take() {
                                match hr {
                                    Ok(()) => {
                                        let _ = sender.send(Ok(result));
                                    }
                                    Err(e) => {
                                        let _ = sender.send(Err(format!("WebView2 ExecuteScript failed: {}", e)));
                                    }
                                }
                            }
                        }
                        Ok(())
                    }));
                    let call_res = unsafe { core.ExecuteScript(&script, &handler) };
                    if let Err(e) = call_res {
                        if let Ok(mut guard) = tx_cell.lock() {
                            if let Some(sender) = guard.take() {
                                let _ = sender.send(Err(format!("ExecuteScript dispatch failed: {}", e)));
                            }
                        }
                    }
                }
                Err(e) => {
                    if let Ok(mut guard) = tx_cell.lock() {
                        if let Some(sender) = guard.take() {
                            let _ = sender.send(Err(format!("CoreWebView2 unavailable: {}", e)));
                        }
                    }
                }
            }
        })
        .map_err(|e| format!("Failed to access WebView2: {}", e))?;

        match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), rx).await {
            Ok(Ok(Ok(s))) => s,
            Ok(Ok(Err(e))) => return Err(e),
            Ok(Err(_)) => return Err("WebView2 ExecuteScript channel closed.".to_string()),
            Err(_) => return Err("Timed out waiting for page script response.".to_string()),
        }
    };

    #[cfg(not(windows))]
    let raw: String = return Err("MIKO Built-In Browser ExecuteScript requires Windows WebView2.".to_string());

    let parsed: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid JSON from ExecuteScript: {}", e))?;
    if parsed["ok"].as_bool() == Some(true) {
        Ok(parsed["data"].clone())
    } else {
        Err(parsed["error"]
            .as_str()
            .unwrap_or("Unknown page script error")
            .to_string())
    }
}

pub async fn extract_page(
    app: &AppHandle,
    tab_id: Option<&str>,
    mode: &str,
) -> Result<String, String> {
    let mode_clean = mode.trim().to_ascii_lowercase();
    let js = r#"
const norm = (s) => String(s || '').replace(/\s+/g, ' ').trim();
const title = document.title || '';
const url = location.href || '';
const headings = Array.from(document.querySelectorAll('h1,h2,h3'))
  .slice(0, 20)
  .map(h => norm(h.innerText))
  .filter(Boolean);
const tables = Array.from(document.querySelectorAll('table')).slice(0, 5).map(tbl => {
  const rows = Array.from(tbl.querySelectorAll('tr')).slice(0, 25).map(tr =>
    Array.from(tr.querySelectorAll('th,td')).slice(0, 12).map(c => norm(c.innerText).replace(/\|/g, '/'))
  ).filter(r => r.some(Boolean));
  if (!rows.length) return '';
  const cols = Math.max(...rows.map(r => r.length));
  const pad = (r) => Array.from({length: cols}, (_, i) => r[i] || '');
  const head = '| ' + pad(rows[0]).join(' | ') + ' |';
  const sep = '| ' + Array.from({length: cols}, () => '---').join(' | ') + ' |';
  const body = rows.slice(1).map(r => '| ' + pad(r).join(' | ') + ' |').join('\n');
  return [head, sep, body].filter(Boolean).join('\n');
}).filter(Boolean);
const links = Array.from(document.querySelectorAll('a[href]'))
  .map(a => ({ text: norm(a.innerText), href: a.href }))
  .filter(l => l.text && /^https?:\/\//i.test(l.href))
  .slice(0, 25);
const text = (document.body ? (document.body.innerText || '') : '')
  .replace(/\n{3,}/g, '\n\n')
  .trim()
  .slice(0, 12000);
return { title, url, headings, tables, links, text };
"#;
    let val = eval_json(app, tab_id, js, 8000).await?;
    let title = val["title"].as_str().unwrap_or("");
    let url = val["url"].as_str().unwrap_or("");
    if mode_clean == "links" {
        let links = val["links"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .map(|l| format!("- [{}]({})", l["text"].as_str().unwrap_or("link"), l["href"].as_str().unwrap_or("")))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        return Ok(format!("Title: {}\nURL: {}\n\nLinks:\n{}", title, url, links));
    }
    if mode_clean == "tables" {
        let tbls = val["tables"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|t| t.as_str()).collect::<Vec<_>>().join("\n\n"))
            .unwrap_or_default();
        return Ok(if tbls.is_empty() {
            format!("Title: {}\nURL: {}\n\nNo HTML tables found on this page.", title, url)
        } else {
            format!("Title: {}\nURL: {}\n\n{}", title, url, tbls)
        });
    }
    let mut parts = vec![format!("Title: {}\nURL: {}", title, url)];
    if let Some(tbls) = val["tables"].as_array() {
        if !tbls.is_empty() {
            let joined = tbls.iter().filter_map(|t| t.as_str()).collect::<Vec<_>>().join("\n\n");
            if !joined.is_empty() {
                parts.push(format!("Tables:\n{}", joined));
            }
        }
    }
    let body = val["text"].as_str().unwrap_or("");
    if !body.is_empty() {
        parts.push(format!("Content:\n{}", body));
    }
    Ok(parts.join("\n\n"))
}

/// Builds an Antigravity-style indexed `@ref` DOM snapshot covering React calendars, pickers, and forms.
pub async fn inspect_elements(
    app: &AppHandle,
    tab_id: Option<&str>,
    query: &str,
) -> Result<String, String> {
    let q_json = json!(query.trim().to_ascii_lowercase());
    let js = format!(
        r#"
const q = {q_json};
const norm = (s) => String(s || '').replace(/\s+/g, ' ').trim();
const isVisible = (el) => {{
  const rect = el.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return false;
  const st = window.getComputedStyle(el);
  if (!st || st.display === 'none' || st.visibility === 'hidden' || Number(st.opacity) === 0) return false;
  return true;
}};

// 1. Collect visible headings & calendar month captions so dates never get misread
const monthRe = /(january|february|march|april|may|june|july|august|september|october|november|december)\s+20\d\d/i;
const headers = [];
const seenHdr = new Set();
for (const h of document.querySelectorAll('h1,h2,h3,[role="heading"],[class*="Caption"],[class*="caption"],[class*="Month"],[class*="month"]')) {{
  if (!isVisible(h)) continue;
  const t = norm(h.innerText);
  if (!t || t.length > 70 || seenHdr.has(t)) continue;
  if (monthRe.test(t) || h.matches('h1,h2,h3,[role="heading"]')) {{
    seenHdr.add(t);
    headers.push(t);
    if (headers.length >= 12) break;
  }}
}}

// 2. Clear previous refs and assign fresh @1..@90 refs to visible interactive elements
for (const old of document.querySelectorAll('[data-miko-ref]')) old.removeAttribute('data-miko-ref');
const sel = [
  'a', 'button', 'input', 'textarea', 'select',
  '[role="button"]', '[role="link"]', '[role="textbox"]', '[role="combobox"]',
  '[role="gridcell"]', '[role="option"]', '[role="tab"]', '[role="radio"]',
  '[role="checkbox"]', '[role="menuitem"]', '[aria-label]', '[data-cy]'
].join(',');
const els = Array.from(document.querySelectorAll(sel));
const out = [];
let refNum = 1;
const seenEls = new Set();
for (const el of els) {{
  if (seenEls.has(el) || !isVisible(el)) continue;
  if (el.getAttribute('aria-disabled') === 'true' || el.disabled) continue;
  const aria = norm(el.getAttribute('aria-label'));
  const text = norm(el.innerText);
  const ph = norm(el.getAttribute('placeholder'));
  const dataCy = norm(el.getAttribute('data-cy'));
  const role = norm(el.getAttribute('role')) || el.tagName.toLowerCase();
  const val = (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') ? norm(el.value) : '';
  const primary = aria || text || ph || norm(el.getAttribute('title')) || dataCy;
  if (!primary) continue;
  if ((el.tagName === 'DIV' || el.tagName === 'SECTION') && !el.getAttribute('role') && primary.length > 90) continue;
  const hay = (primary + ' ' + text + ' ' + role + ' ' + dataCy + ' ' + val).toLowerCase();
  if (q && !hay.includes(q)) continue;
  seenEls.add(el);
  const ref = '@' + refNum++;
  el.setAttribute('data-miko-ref', ref.slice(1));
  out.push({{
    ref,
    role,
    label: primary.slice(0, 80),
    val: val.slice(0, 40),
    extra: (aria && text && aria.toLowerCase() !== text.toLowerCase() && text.length <= 40) ? text : ''
  }});
  if (out.length >= 90) break;
}}
return {{ url: location.href, title: document.title, headers, count: out.length, elements: out }};
"#,
        q_json = q_json
    );
    let val = eval_json(app, tab_id, &js, 8000).await?;
    let url = val["url"].as_str().unwrap_or("");
    let title = val["title"].as_str().unwrap_or("");
    let headers: Vec<&str> = val["headers"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let lines = val["elements"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|e| {
                    let r = e["ref"].as_str().unwrap_or("");
                    let role = e["role"].as_str().unwrap_or("el");
                    let lbl = e["label"].as_str().unwrap_or("");
                    let v = e["val"].as_str().unwrap_or("");
                    let extra = e["extra"].as_str().unwrap_or("");
                    let mut suffix = String::new();
                    if !v.is_empty() {
                        suffix.push_str(&format!(" (value=\"{}\")", v));
                    }
                    if !extra.is_empty() {
                        suffix.push_str(&format!(" [text=\"{}\"]", extra));
                    }
                    format!("{} [{}] \"{}\"{}", r, role, lbl, suffix)
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let hdr_line = if headers.is_empty() {
        String::new()
    } else {
        format!("\nVisible Headers/Months: {}", headers.join(" | "))
    };
    Ok(format!(
        "Page: {} ({}){}\nInteractive elements (pass \"@ref\" directly to browser_click / browser_type):\n{}",
        title,
        url,
        hdr_line,
        if lines.is_empty() { "(none matched)".to_string() } else { lines }
    ))
}

async fn read_post_action_state(app: &AppHandle, tab_id: Option<&str>) -> String {
    let js = r#"
const norm = (s) => String(s || '').replace(/\s+/g, ' ').trim();
const isVisible = (el) => {
  const r = el.getBoundingClientRect();
  if (r.width <= 0 || r.height <= 0) return false;
  const st = window.getComputedStyle(el);
  return st && st.display !== 'none' && st.visibility !== 'hidden';
};
const monthRe = /(january|february|march|april|may|june|july|august|september|october|november|december)\s+20\d\d/i;
const months = [];
const seenM = new Set();
for (const h of document.querySelectorAll('[class*="Caption"],[class*="caption"],[class*="Month"],[class*="month"],h1,h2,h3,[role="heading"]')) {
  if (!isVisible(h)) continue;
  const t = norm(h.innerText);
  if (t && t.length <= 45 && monthRe.test(t) && !seenM.has(t)) {
    seenM.add(t);
    months.push(t);
  }
}
const options = [];
for (const o of document.querySelectorAll('[role="option"],[role="listbox"] li')) {
  if (!isVisible(o)) continue;
  const t = norm(o.innerText);
  if (t) options.push(t.slice(0, 60));
  if (options.length >= 6) break;
}
return { url: location.href, months, options };
"#;
    let Ok(v) = eval_json(app, tab_id, js, 3000).await else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some(m) = v["months"].as_array() {
        let ms: Vec<&str> = m.iter().filter_map(|x| x.as_str()).collect();
        if !ms.is_empty() {
            parts.push(format!("Visible Calendar Months: {}", ms.join(" | ")));
        }
    }
    if let Some(o) = v["options"].as_array() {
        let os: Vec<&str> = o.iter().filter_map(|x| x.as_str()).collect();
        if !os.is_empty() {
            parts.push(format!("Dropdown Options: {}", os.join("; ")));
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" | {}", parts.join(" | "))
    }
}

pub async fn click_element(
    app: &AppHandle,
    tab_id: Option<&str>,
    target: &str,
) -> Result<String, String> {
    let t_json = json!(target.trim());
    let js = format!(
        r#"
const target = {t_json};
if (!target) throw new Error('Target @ref, CSS selector, or text is required.');
let el = null;
if (/^@\d+$/.test(target)) {{
  el = document.querySelector('[data-miko-ref="' + target.slice(1) + '"]');
  if (!el) throw new Error('Ref ' + target + ' no longer exists on page; call browser_inspect again.');
}}
if (!el) {{
  try {{ el = document.querySelector(target); }} catch (_) {{}}
}}
if (!el) {{
  const low = target.toLowerCase();
  const sel = 'a,button,input[type="submit"],input[type="button"],[role="button"],[role="link"],[role="gridcell"],[role="option"],[role="tab"],[role="radio"],[role="checkbox"],[aria-label],[data-cy]';
  const cands = Array.from(document.querySelectorAll(sel)).filter(c => {{
    const r = c.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && c.getAttribute('aria-disabled') !== 'true';
  }});
  const labelOf = (c) => (c.getAttribute('aria-label') || c.innerText || c.value || c.getAttribute('title') || c.getAttribute('data-cy') || '').replace(/\s+/g, ' ').trim().toLowerCase();
  el = cands.find(c => labelOf(c) === low) || cands.find(c => labelOf(c).includes(low));
}}
if (!el) throw new Error('Element not found: ' + target + '. Call browser_inspect to see current @ref targets.');
el.scrollIntoView({{ block: 'center', behavior: 'instant' }});
el.dispatchEvent(new MouseEvent('mousedown', {{ bubbles: true, cancelable: true }}));
el.dispatchEvent(new MouseEvent('mouseup', {{ bubbles: true, cancelable: true }}));
el.click();
const clickedLabel = (el.getAttribute('aria-label') || el.innerText || el.value || el.tagName).replace(/\s+/g, ' ').trim().slice(0, 80);
return {{ clicked: clickedLabel, url: location.href }};
"#,
        t_json = t_json
    );
    let val = eval_json(app, tab_id, &js, 8000).await?;
    tokio::time::sleep(std::time::Duration::from_millis(320)).await;
    let state_note = read_post_action_state(app, tab_id).await;
    Ok(format!(
        "Clicked '{}' on {}{}",
        val["clicked"].as_str().unwrap_or(target),
        val["url"].as_str().unwrap_or(""),
        state_note
    ))
}

pub async fn type_into_element(
    app: &AppHandle,
    tab_id: Option<&str>,
    target: &str,
    text: &str,
    submit: bool,
) -> Result<String, String> {
    let t_json = json!(target.trim());
    let v_json = json!(text);
    let js = format!(
        r#"
const target = {t_json};
const val = {v_json};
const submit = {submit};
if (!target) throw new Error('Target @ref, selector, or field label is required.');
let el = null;
if (/^@\d+$/.test(target)) {{
  el = document.querySelector('[data-miko-ref="' + target.slice(1) + '"]');
  if (!el) throw new Error('Ref ' + target + ' no longer exists on page; call browser_inspect again.');
}}
if (!el) {{
  try {{ el = document.querySelector(target); }} catch (_) {{}}
}}
if (!el) {{
  const low = target.toLowerCase();
  const inputs = Array.from(document.querySelectorAll('input,textarea,[contenteditable="true"],[role="textbox"],[role="combobox"]')).filter(i => {{
    const r = i.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  }});
  el = inputs.find(i => {{
    const hay = [i.getAttribute('aria-label'), i.getAttribute('placeholder'), i.getAttribute('name'), i.id, i.getAttribute('data-cy')].filter(Boolean).join(' ').toLowerCase();
    return hay.includes(low);
  }});
}}
if (!el) throw new Error('Input field not found: ' + target + '. Call browser_inspect to see current @ref targets.');
el.scrollIntoView({{ block: 'center', behavior: 'instant' }});
el.click();
el.focus();
if (el.isContentEditable) {{
  el.textContent = val;
}} else {{
  const proto = el.tagName === 'TEXTAREA' ? window.HTMLTextAreaElement.prototype : window.HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
  if (setter) setter.call(el, val); else el.value = val;
}}
el.dispatchEvent(new Event('input', {{ bubbles: true }}));
el.dispatchEvent(new Event('change', {{ bubbles: true }}));
if (submit) {{
  el.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }}));
  el.dispatchEvent(new KeyboardEvent('keyup', {{ key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }}));
  if (el.form && typeof el.form.requestSubmit === 'function') el.form.requestSubmit();
}}
return {{ field: (el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.name || el.tagName).slice(0, 60) }};
"#,
        t_json = t_json,
        v_json = v_json,
        submit = if submit { "true" } else { "false" }
    );
    let val = eval_json(app, tab_id, &js, 8000).await?;
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    let state_note = read_post_action_state(app, tab_id).await;
    Ok(format!(
        "Typed into '{}'{} {}",
        val["field"].as_str().unwrap_or(target),
        if submit { " and submitted." } else { "." },
        state_note.trim_start()
    )
    .trim()
    .to_string())
}

pub async fn wait_for(
    app: &AppHandle,
    tab_id: Option<&str>,
    ms: Option<u64>,
    selector: Option<&str>,
    text: Option<&str>,
) -> Result<String, String> {
    let lbl = resolve_target_label(tab_id);
    if selector.is_none() && text.is_none() {
        let wait_ms = ms.unwrap_or(1500).min(15_000);
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
        while std::time::Instant::now() < deadline {
            let is_loading = TAB_LOADING
                .lock()
                .ok()
                .and_then(|m| m.get(&lbl).copied())
                .unwrap_or(false);
            if !is_loading && ms.is_none() {
                return Ok(format!("Page '{}' finished loading.", lbl));
            }
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        }
        return Ok(format!("Waited {} ms on '{}'.", wait_ms, lbl));
    }

    let sel_json = json!(selector.unwrap_or(""));
    let txt_json = json!(text.unwrap_or("").to_ascii_lowercase());
    let timeout = ms.unwrap_or(10_000).min(15_000);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout);
    let js = format!(
        r#"
const sel = {sel_json};
const txt = {txt_json};
if (sel && document.querySelector(sel)) return {{ found: true, kind: 'selector' }};
if (txt && (document.body?.innerText || '').toLowerCase().includes(txt)) return {{ found: true, kind: 'text' }};
return {{ found: false }};
"#,
        sel_json = sel_json,
        txt_json = txt_json
    );
    while std::time::Instant::now() < deadline {
        if let Ok(v) = eval_json(app, Some(&lbl), &js, 2000).await {
            if v["found"].as_bool() == Some(true) {
                return Ok(format!("Found target on MIKO Browser [{}].", lbl));
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    Err(format!("Timed out after {} ms waiting for target on '{}'.", timeout, lbl))
}
