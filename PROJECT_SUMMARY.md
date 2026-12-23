# MIKO Project Summary & Architecture Guide

**Version:** `1.10.4` (Pure Rust + Tauri v2 Edition)  
**Primary App Repository:** `C:\Users\User\Software Projects\miko-rust`  
**Website Companion Directory:** `C:\Users\User\Software Projects\miko-assistant\website`  
**Status:** `v1.10.4` production-built (`4.03 MiB` / `4,223,544` bytes signed NSIS installer), tested (`119 passed; 0 failed`), tagged (`v1.10.4`), pushed to GitHub, and live on Cloudflare Pages (`https://miko-assistant.pages.dev`).

---

## 1. Project Overview & Live Links

**MIKO** is an ultra-lightweight (`4.03 MiB` / `4,223,544` bytes NSIS installer) floating notch AI desktop companion for Windows built in **Pure Rust + Tauri v2**, paired with a static showcase, Minisign auto-updater manifest, and download website.

- **GitHub Repository:** https://github.com/navzar81-dev/MIKO (`master` pushed to `origin/main`, tag `v1.10.4`; restore points preserved on `restore/v1.10.3`, `restore/v1.10.2`, `restore/v1.10.1`, `restore/v1.9.9`, `restore/v1.9.8`, `restore/v1.9.7`, and `restore/v1.2.0-baseline`)
- **Live Website & Auto-Updater (Cloudflare Pages):** https://miko-assistant.pages.dev (`https://miko-assistant.pages.dev/updates/latest.json`)
  - **Cloudflare Pages Project:** `miko-assistant` (`production_branch: main`, Wrangler deploy with Pages Functions `/api/download`, `/api/downloads` + D1 `miko-downloads`)
  - **Cloudflare Account ID:** `16ce5291fa2973025e9e59f160030258` (`navzar81@gmail.com`)
- **License:** Apache License, Version 2.0 (`LICENSE`)
- **Legal & EULA:** `TERMS.md`, `website/terms.html`, and bundled NSIS `EULA.txt` (`bundle.licenseFile: "../EULA.txt"`)

---

## 2. Repository & Directory Layout

### A. Primary Desktop App (`miko-rust/`)
- **`src-tauri/src/` (20 Rust Backend Modules)**
  - `main.rs` — Application entrypoint
  - `browser.rs` — Isolated WebView2 browser (`~/.miko-rust/browser_profile`), native `ICoreWebView2::ExecuteScript` bridge, `elementFromPoint` occlusion filtering, innermost-leaf clicking, bidi stripping, `(in: ...)` section context, and Set-of-Mark `[N]` visual overlay capture
  - `browser_agent.rs` — Dedicated visual Set-of-Mark `browser_task` subagent (14-step cap, stall/oscillation breakers, payment safety pauses, auto-Canvas publish)
  - `preview.rs` — Local `127.0.0.1` loopback HTTP server + `Documents\MIKO Previews` export for Workspace Live HTML Preview
  - `tasks.rs` — `TaskTracker` state machine for explicit multi-task checklists (`update_task_list`) and auto-tracked tool steps with locked durations
  - `overlay.rs` — Live AR Screen Overlay manager (`draw_on_screen`, `clear_screen_overlay`) + local ONNX **YuNet** face detector (`face_detection_yunet_2023mar.onnx`, ~227 KB auto-downloaded via `ort`) and real-time ~12 FPS IoU/centroid + EMA moving head tracker (`track_faces_on_screen`)
  - `gemini_live.rs` — Native Rust Gemini Live `BidiGenerateContent` real-time bidirectional 16kHz/24kHz audio WebSocket engine (`tungstenite` + `rustls` + `webpki-roots`), dynamic Live model discovery, 8 voices, native MIKO tool calling + Permissions Gate, laptop speaker echo guard, and 25s idle auto-disconnect
  - `lib.rs` — Tauri v2 setup, tray icon, global shortcuts (`Ctrl+Space` drawer, `Ctrl+Shift+T` thinking panel), drop-safe `TaskRunningGuard`, isolated voice stop-watcher, IPC commands, resizable drawer persistence (`get_window_bounds`, `resize_drawer`), and `sync_thinking_position`
  - `config.rs` — Persistent configuration (`%USERPROFILE%\.miko-rust\config.json`) with `#[serde(default)]` upgrade safety (`LLMConfig` defaulting to `gemini-3.5-flash-lite`, `VoiceConfig`, `UIConfig` with `drawer_width`/`drawer_height` + `clamp_drawer_size`, `PermissionsConfig`, `GuardrailsConfig`, `LearningConfig`, `SearchConfig`, `McpServerConfig`)
  - `llm.rs` — Multi-provider SSE LLM client (`Gemini`, `OpenAI`, `Anthropic`, `OpenRouter`, `Ollama`, `Custom`), live API-key `list_provider_models` + ranked Gemini ordering, 503/429 exponential backoff retries (`1.2s` / `2.5s`), fail-fast `format_provider_error`, `merge_consecutive_turns`, bounded Gemini streaming & thinking budgets, `sanitize_gemini_schema`, parallel read-only tool execution (`tokio::task::JoinSet`), and `LoopBreaker`
  - `tools.rs` — Built-in PC & desktop tools, 4-tier cutoff-proof `search_web` cascade (DuckDuckGo HTML `GET`, dated Google News RSS, Wikipedia Search API, optional Tavily/Brave/Serper keys + `deep: true`), SSRF-safe `fetch_webpage`, 2-stage calibrated vision grounding (`locate_on_screen`), cross-tool permission guardrails, strict `resolve_policy`, `allowed_paths` scoping, and SQLite `audit_log`
  - `hands.rs` — 3-tier Windows desktop automation ("MIKO Hands") via `windows-sys` & Per-Monitor-V2 DPI-aware `WarmUiaWorker` (`TreeItem`, `DataItem`, `Document`, `Text`, `Custom`), offline Windows WinRT OCR (`click_text`, `find_text_on_screen`), pre-click `FromPoint` hit-testing + 250ms post-click frame-diff verification & crosshair debug snapshot (`last_click_debug.jpg`), hover-settle `mouse_click`, verified foreground focus, in-place `play_music`, `word_write_draft` (`append: true`), and killable 25s PowerShell (`taskkill /F /T`)
  - `guardrails.rs` — 4-layer conversational guardrails (`Balanced`, `Strict`, `Minimal`), custom rules, pre-input safety checks, `<untrusted_external_data>` injection wrapping, truthfulness verification, and secret redaction
  - `learning.rs` — Self-learning reflection engine + approval-gated auto-skill drafting (`should_draft_skill`, `maybe_draft_skill`) stored in SQLite `lessons` and `skill_drafts`
  - `scheduler.rs` — Proactive local scheduler supporting `interval`, `daily`, `weekdays`, `weekly`, `once`, and 5-field `cron` expressions plus wake catch-up evaluation
  - `voice.rs` — Continuous 16kHz WASAPI ring-buffer capture (`VoiceEngine::start_mic_capture`), fast `50ms` wake endpointing, adaptive noise floor, phonetic + Levenshtein + Devanagari wake matching, rising chime (`587 Hz -> 880 Hz`), Google Web Speech API v2 primary STT (Gemini fallback), and 3-tier TTS (Edge Neural → WinRT `SpeechSynthesizer` → Windows SAPI fallback + `voice_debug.log`)
  - `memory.rs` — Persistent SQLite + FTS5 database (`messages`/`messages_fts`, `facts`/`facts_fts`, `session_summaries`, `token_usage`, `audit_log`, `lessons`, `scheduled_jobs`, `skill_drafts`)
  - `mcp.rs` — Model Context Protocol (MCP) Hub supporting `stdio`/HTTP servers, Streamable HTTP/SSE parsing, OAuth 2.1 Bearer injection + automatic `401` token refresh, custom headers, `Mcp-Session-Id`, and `mcp_config.json` import
  - `mcp_oauth.rs` — Zero-crate native MCP OAuth 2.1 engine (RFC 9728 / RFC 8414 discovery, RFC 7591 Dynamic Client Registration, PKCE `S256`, Windows `BCryptGenRandom` CSPRNG, loopback `127.0.0.1` callback listener, and Windows DPAPI `CryptProtectData` / `CryptUnprotectData` per-user local token encryption)
  - `skills.rs` — Bundled & custom Markdown skills loader (`%USERPROFILE%\.miko-rust\custom_skills/`)
- **`ui/` (26 Vanilla HTML/CSS/JS Frontend Files)**
  - `task-panel.js` — Shared live Task Command Center component rendered in both Workspace and Bento Drawer with pulsing/flickering timers, green checkmarks, progress bar, and Stop/Dismiss controls
  - `hud.html`, `hud.css`, `hud.js` — Dedicated tight-fitting frameless floating `"hud"` window for the Live AR Status Dock: defaults to Bottom-Center above the taskbar, pointer-capture draggable anywhere on screen with persisted `(hud_x, hud_y)` coordinates, auto-resized to hug pill content, double-click reset to Bottom-Center, 12-colorway theme sync, and one-click `×` dismiss button
  - `overlay.html`, `overlay.css`, `overlay.js` — Transparent, frameless, always-on-top, 100% click-through full-screen AR overlay (`setIgnoreCursorEvents(true)`) with 60 FPS `requestAnimationFrame` interpolation for floating head-tracked name pills, Flying Mini-MIKO Bezier flights, static badges/text/boxes/circles/arrows/cards/steps/ink, Working Aura & privacy shields, and auto-expiry
  - `index.html`, `styles.css`, `app.js` — Floating pill (`124×64`), startup countdown `#boot-badge`, quadrant-aware drag-resizable Bento Companion Drawer (8 edge/corner handles incl. top handles when opened upward + double-click reset), rich Markdown chat + collapsible Work Steps + Copy/Open Report + `#btn-workspace` pop-out, live `.msg.assistant.streaming` bubble, 3-step Setup Wizard, Stop button, 👍/👎 feedback, quick settings
  - `workspace.html`, `workspace.css`, `workspace.js` — Detachable `1060×720` split-pane MIKO Workspace window (left live-synced chat + composer; right editorial Research & Report Canvas with Rendered/Raw, Copy Formatted, Copy MD, Save `.md`, Open in Word, Pin on Top, Auto-Open Reports)
  - `markdown.js`, `markdown.css` — Shared zero-dependency HTML-escaped Markdown renderer (headings, lists, blockquotes, scrollable tables, fenced code blocks w/ Copy, clickable links & source chips)
  - `dashboard.html`, `dashboard.css`, `dashboard.js` — 11-tab, 4-group Nordic Slate & Sage Control Center (`Overview`, `Memory & History`, `Usage & Cost`, `Connectors & MCP` w/ One-Click OAuth 2.1 Sign-In, `Skills & Playbooks` w/ GitHub Skill Store, `Schedules`, `Permissions & Safety`, `Learning & Guardrails`, `Brain, Voice & AI` w/ OpenRouter Free-First picker + direct paste box, `Appearance` w/ 12 glossy 3D capsule colorways, `Version Control` w/ full `v1.0.0`–`v1.10.4` history), signed auto-updater controls, `#dash-toast` feedback
  - `connectors-catalog.js`, `connector-icons.js` — 111 curated MCP connectors (99 Hermes + 11 Local/Desktop + Gmail) with 76 offline SVG brand logos
  - `permission.html`, `permission.css`, `permission.js` — Custom frameless Ask-Permission popup with plain-English layman labels and risk color coding
  - `thinking.html`, `thinking.css`, `thinking.js` — Magnetically docked, height-synced right/left Live Thinking Trace panel (`Ctrl+Shift+T`)
- **`scripts/`** — `bump-version.ps1`, `publish-update-manifest.ps1`, `test-markdown.mjs`
- **`bundled_skills/`** — `daily-assistant/`, `pc-helper/`, `screen-vision/`, `web-browser/` (`SKILL.md` playbooks)
- **`docs/screenshots/` (14 Verified `v1.10.0` Screenshots)** — `website-hero.png`, `drawer-and-thinking.png`, `workspace-task-canvas.png`, `workspace-html-preview.png`, `dashboard-overview.png`, `dashboard-usage.png`, `dashboard-permissions.png`, `dashboard-connectors.png`, `dashboard-skills.png`, `dashboard-schedules.png`, `dashboard-brain-voice.png`, `dashboard-appearance.png`, `dashboard-version-control.png`, `permission-dialog.png`
- **Root Docs & Legal:** `README.md`, `CHANGELOG.md`, `PROJECT_SUMMARY.md`, `BRANDING.md`, `LICENSE`, `TERMS.md`, `EULA.txt`

### B. Companion Website (`miko-assistant/website/`)
- `index.html`, `styles.css`, `app.js`, `terms.html`
- `updates/latest.json` — Cryptographically signed (Minisign) Tauri auto-updater manifest (`1.10.4`)
- `assets/` — Theme-synced `1080×1080` H.264 looping launch videos & posters (Dark & Light)
- `downloads/MIKO_1.10.4_x64-setup.exe` (`4.03 MiB` / `4,223,544` bytes; prior `1.0.0`–`1.10.3` installers archived in `downloads/`)

### C. Runtime User Data & Local Install (Outside Repo)
- **User Data (`%USERPROFILE%\.miko-rust\`):** `config.json`, `miko_memory.db`, `custom_skills/`, `voice_debug.log`, `last_click_debug.jpg`
- **Local Installed App:** `%LOCALAPPDATA%\MIKO\miko-rust.exe`

---

## 3. Tech Stack & Key Dependencies

- **Core:** Rust (Edition 2021), Tauri v2 (`tauri-plugin-global-shortcut`, `tauri-plugin-updater 2` with Minisign verification)
- **Windows / Input / Automation:** `windows-sys 0.59` (`Win32_UI_WindowsAndMessaging`, `Win32_Foundation`, `Win32_UI_Input_KeyboardAndMouse`), `xcap 0.3`, `image 0.25` (`jpeg`, `png`), `sysinfo 0.33`, `arboard 3`
- **Networking & Storage:** `tokio 1`, `reqwest 0.12` (`json`, `rustls-tls`), `rustls 0.23` (`ring`), `tungstenite 0.29` (`__rustls-tls`) + `webpki-roots 1.0`, `rusqlite 0.32` (`bundled` with SQLite FTS5), `serde` / `serde_json`, `chrono 0.4`, `base64 0.22`
- **Audio, Voice & Local ML:** `cpal 0.15`, `hound 3.5`, `rodio 0.20`, `msedge-tts 0.4`, `tts 0.26` (WinRT `SpeechSynthesizer` + PowerShell SAPI fallback), `ort 2.0.0-rc.15` (`load-dynamic`, `api-17` for Silero VAD, openWakeWord ONNX, and OpenCV Zoo YuNet face detection)
- **Release Profile:** `strip = true`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `opt-level = "s"` (`4.03 MiB` installer)
- **Frontend:** Vanilla HTML/CSS/JS (zero bundler; offline-ready)

---

## 4. Release Milestones (`miko-rust`)

| Version | Commit | Highlights |
| :--- | :--- | :--- |
| **`v1.10.4`** | `v1.10.4` | **Self-Calibrating Echo-Aware Gemini Live Barge-In, Immediate Active Memory, Repeat-Action Verified Target Cache & Gemini-First Vision Grounding** (`gemini_live.rs`, `hands.rs`, `tools.rs`, `lib.rs`): `LiveBargeInDetector` self-calibrates mic-side acoustic echo floor + `EchoGate` old-turn stale-audio suppression for instant mid-sentence voice interruption; seeds every Gemini Live connect/reconnect with last 12 turns + last 8 tool actions (`build_immediate_active_memory`); adds field-alias filler stripping, 5-min per-window Verified Target Cache, stricter OCR prefix guard, `< 0.5%` dead-click UIA retry, minimized-window restore before maximize, and Gemini 2.5 Flash vision grounding fallback |
| **`v1.10.3`** | `76825fb` | **Dynamic Background-Adaptive Overlay Contrast, OpenRouter Free-First Picker & Unlabeled Windows UIA Control Patterns** (`overlay.rs`, `ui/overlay.*`, `llm.rs`, `hands.rs`, `tools.rs`, `ui/dashboard.js`, `ui/app.js`): WCAG luminance-adaptive overlay surfaces & >= 7:1 text contrast + busy scrims & flanking-strip face tracking; OpenRouter full-catalog Free-first `<optgroup>` sorting (`openrouter/free` #1) + always-visible direct paste box w/ URL cleanup; and UIA `AutomationId`/unlabeled control pattern invocation (`Invoke`/`Select`/`Toggle`/`ExpandCollapse`), window-relative `offset_x`/`offset_y`/`rel_x`/`rel_y` clicks, and window-scoped Tier 3 vision grounding |
| **`v1.10.2`** | `3425b67` | **One-Click OAuth 2.1 MCP Sign-In with Windows DPAPI Encryption & Gemini Schema Hardening** (`mcp_oauth.rs`, `mcp.rs`, `config.rs`, `llm.rs`, `lib.rs`, `ui/dashboard.*`): native RFC 9728 / RFC 8414 / RFC 7591 / PKCE `S256` browser OAuth with `127.0.0.1` loopback listener, local Windows DPAPI per-user token encryption, automatic `401` token refresh, `1-Click Sign In` / `Sign Out` / `Reconnect` UI, and `sanitize_gemini_schema` empty `const`/`enum` fix (verified live with Canva MCP) |
| **`v1.10.1`** | `81ac42a` | **MIKO Visual Studio & Specialist Preview Generator** (`bundled_skills/visual-studio/SKILL.md`, `tools.rs`, `llm.rs`, `preview.rs`, `skills.rs`): bundled Visual Studio dark-glass design skill + dedicated `create_visual_preview` specialist HTML generator (8,192 tokens) + Cloudflare Pages Functions/D1 privacy-safe live download counter |
| **`v1.10.0`** | `8f2a545` | **MIKO Task Command Center** (`tasks.rs`, `tools.rs`, `ui/task-panel.js`): live collapsible multi-task checklist across Workspace and Bento Drawer supporting explicit `update_task_list` plans + auto tool-step tracking with pulsing/flickering live elapsed timers, green checkmarks with locked durations, progress bar, and Stop/Dismiss |
| **`v1.9.9`** | `5a586d9` | **Dashboard Version Control** (`System → Version Control` with searchable 30-release history `v1.0.0`–`v1.10.0` & one-click Rollback installers) + **Scheduled Jobs Workspace Canvas fix** (passes live `AppHandle` into `execute_scheduled_job_internal`) |
| **`v1.9.8`** | `8fb2778` | Visual Set-of-Mark (`[N]`) `browser_task` subagent (`elementFromPoint` occlusion, innermost-leaf clicks, bidi stripping, `LiveLoopGuard`), Smart Skill Discovery (`search_skills`) + One-Click GitHub Skill Store with safety scanning, and Workspace Live HTML Preview (`publish_html_preview` via `127.0.0.1` loopback server) |
| **`v1.9.7`** | `dbcac26` | Native WebView2 `ICoreWebView2::ExecuteScript` bridge (`webview2-com`), `@ref` DOM snapshots for React widgets, post-action calendar/dropdown readback, and bare day-number vision fallback guard |
| **`v1.9.6`** | `893cc34` | Isolated **MIKO Built-In Browser** (`browser.rs`, multi-tab + hidden/visible modes, `<untrusted_external_data>` wrapping), Canvas-first `publish_to_canvas` tool, and window-scoped OCR + `unminimize()` |
| **`v1.9.5`** | `93f037b` | Security & stability audit (`rundll32.exe` URL launch, redirect-hop SSRF validation, serialized `save_config`, 64 KB `read_file` cap, parallel `McpManager::reload`, `ui/markdown.js` XSS tests, 0 compiler warnings) |
| **`v1.9.4`** | `2822f46` | Floating, draggable Live AR Status Dock (`hud` window w/ persisted position & colorway sync), Gemini Live half-duplex `EchoGate` + `AudioJitterBuffer` voice stability fix, 1280px Live Vision (`q=76`), pixel-exact grounded `draw_on_screen` (`anchor_text` / `anchor_element` / `anchor_visual` + auto-normalized pixel coords), 3-tier verified `click_text` cascade (OCR → UIA → 2-stage zoom vision), atomic `type_into_field`, and strict whole-word OCR + browser tab filtering |
| **`v1.9.3`** | `104d2f6` | Redesigned **Brain, Voice & AI** Dashboard screen (Option A Clean Sub-Tabs): 4 focused sub-tabs (`1. AI Brain`, `2. Voice & Audio`, `3. Wake & Mic`, `4. Search & Display`), live status ribbon with 350ms debounced auto-save, dynamic 2-card Gemini Live vs Standard Voice switcher, clean single-line slider headers, quiet `✓ Local Models Ready` badge, and collapsed Advanced drawers |
| **`v1.9.2`** | `a4200f3` | Hotfix: keeps continuous voice listening active across desktop actions — decouples `abort_actions` from exiting Gemini Live, scopes physical mouse takeover strictly to active 2.5s pointer bursts (`mouse_click`, `mouse_drag`, `click_text` — never typing/hotkeys), and resets AI cursor tracking on each new spoken turn |
| **`v1.9.1`** | `74382aa` | Hotfix: fixes Dashboard interactivity (duplicate `lvEl` JS identifier in `ui/dashboard.js`), switches Gemini Live Vision frames to `realtimeInput.video` (preventing `gemini-3.1-flash-live-preview` WebSocket close `1007` mid-reply), adds WebSocket close diagnostics, and auto-hides the AR overlay when idle |
| **`v1.9.0`** | `d8cab93` | Animated AR Working Window v2 (60 FPS Flying Mini-MIKO Bezier arc + comet trail + click ripple, corner-bracket reticles, curved SVG arrows, pen/highlighter ink, numbered step badges, MIKO-branded frosted glass cards, 3 Hz UIA element anchoring, Working Aura & Guide Spotlight, 12-colorway sync), 4 Execution Modes (`Drive`, `Background` pointerless UIA, `Dry-Run` visual preview, `Guide` draw-only), Fail-Closed Privacy Shield (Auto-Mask Password Fields + Single-App Private Mode), Change-Gated ~1 FPS Live Screen Vision in Gemini Live, Per-App Notes, Semantic Risk Floor (`Send`/`Delete`/`Pay` & messaging newline guard), Double-Esc emergency clear & stateful 15s repeat commands |
| **`v1.8.0`** | `efe09da` | Live AR Screen Overlay & Real-Time Moving Head-Tagging: transparent 100% click-through full-screen Tauri v2 `"overlay"` window (`draw_on_screen`, `clear_screen_overlay`) + local ONNX **YuNet** face tracker (`track_faces_on_screen`) with ~12 FPS screen capture, IoU/centroid matching, EMA smoothing & 60 FPS frontend interpolation floating crisp name tags above moving heads over Camera, Zoom, Teams, or any open window, plus `Esc` and zero-LLM voice clearing |
| **`v1.7.1`** | `94f3a87` | Always-On Auto-Listening (zero-cost local standby + automatic Gemini Live resume until stop/sleep or Mic off, no silence auto-exit in Standard Voice), Smart Folder Opening (auto-locates Windows user folders + zero-LLM `"open folder"` fast-path), and Ultra-Simple Permissions & Safety (3 one-click trust presets, 5 plain-English categories w/ auto-save, plain-English popups + **Always Allow** button, live per-call permissions in Gemini Live) |
| **`v1.7.0`** | `f98c1d4` | Detachable MIKO Workspace window (`1060×720` split-pane live chat + editorial Research/Report Canvas with Rendered/Raw, Copy Formatted, Save `.md`, Open in Word, Pin, Auto-Open Reports), shared safe Markdown renderer (`markdown.js/css`), Anti-Slop prompt rules + 2-sentence spoken executive summaries (`summarize_for_speech`), and quadrant-aware smart contextual drawer (auto-opens upward in bottom half with top resize handles) |
| **`v1.6.0`** | `b7831f6` | Gemini Live Real-Time Native Audio Voice Mode (`gemini_live.rs`, `BidiGenerateContent` 16kHz/24kHz full-duplex WebSocket via `tungstenite` + `rustls` + `webpki-roots`), dynamic Live model discovery, 8 expressive voices, optional separate Live key, native MIKO tool calling + Permissions Gate, Laptop Speaker Echo Guard, 25s idle auto-disconnect, and **Test Live Connection** |
| **`v1.5.2`** | `bac29b4` | Native Windows Hands v2: smooth `mouse_drag`, horizontal `mouse_scroll`, `manage_window` (maximize/minimize/restore/snap/quadrant/center/move_resize) & multi-monitor `list_displays`, DOM-only browser `ui_inspect` (`RootWebArea` + `[Scrollable]`), event-driven `wait_for_ui` polling, zero-LLM fast-paths, and Physical User-Mouse Takeover Guard |
| **`v1.5.1`** | `2ff7f23` | 12 Glossy 3D Capsule Colorways (`UIConfig.pill_theme`) & dedicated Dashboard **System → Appearance** tab with 5-state live previews, high-contrast eyes on light shells, instant one-click apply, and Quick Settings sync |
| **`v1.5.0`** | `f968614` | Local offline Silero VAD (~0.54 ms/frame) + openWakeWord ONNX (~3.04 ms/frame) via `ort` (`load-dynamic`, `api-17`), Personal `"Hey MIKO"` voice enrollment, `Hybrid` / `Local Offline Only` / `Cloud STT` wake modes, 18-language dynamic neural voice pickers with localized previews, and Speech Speed/Pitch controls across Quick Settings, Setup Wizard, and Dashboard |
| **`v1.4.6`** | `3f9a09d` | Zero-delay concurrent wake detection (non-blocking async STT, 50ms ring slicing, rolling ambient floor, real-log phonetic aliases), echo-aware Voice Interrupt / Barge-In while speaking (`voice_barge_in` Dashboard toggle), zero-focus UIA `close_browser_tab` + active-tab fast-path + upgraded foreground focus fallback, and strict `"Error: "` propagation preventing false `"Done."` on aborted actions |
| **`v1.4.5`** | `aa21208` | Zero-LLM real-time desktop action fast-path (media, scroll, tabs, direct OCR/UIA click, focus, hotkeys) with full Dashboard permission & audit enforcement, pre-cached neural `"Done."` TTS ack (`<15ms`), LLM single-action turn short-circuit, boot pre-warmed UIA/OCR worker, fast lossless OCR PNG encoding, detached click debug snapshots, 350ms conversation endpointing, and lean prioritized skill catalog (`bundled` -> `custom` -> top 20) |
| **`v1.4.4`** | `3764b4c` | Gemini `503`/`429` exponential backoff retry + fail-fast clean error messages, `gemini-3.5-flash-lite` default & ranked Model Picker, consecutive turn coalescing, endless-thinking loop fix (`TaskRunningGuard` idle guarantee, isolated voice stop-watcher, bounded 24s/25s timeouts, capped Gemini 3.x thinking), and drag-resizable Bento Drawer with persisted dimensions + Thinking panel sync |
| **`v1.4.3`** | `486c1be` | Live API-key Model Picker dropdown (`list_provider_models`) across Setup, Quick Settings, and Dashboard + 15s bounded `test_connection` with latency readout |
| **`v1.4.2`** | `7160999` | Persistent zero-gap WASAPI mic capture (`start_mic_capture`), `50ms` wake endpointing, expanded phonetic/Levenshtein wake matching, instant two-tone chime, idle timeout (~18s), and startup countdown badge (`#boot-badge`) |
| **`v1.4.1`** | `ac6e3d9` | Cutoff-proof 4-tier `search_web` cascade (DDG GET + Google News RSS + Wikipedia + Tavily/Brave/Serper + `deep: true`), temporal/voice grounding in prompt layers, XML-escaped 3-tier resilient TTS (Edge Neural → WinRT → SAPI + `voice_debug.log`) |
| **`v1.4.0`** | `4e1ef82` | Token Usage & Cost Analytics Dashboard + CSV export, Prompt-Cache Prefix Split + SQLite FTS5 Search + Rolling Auto-Compaction, Proactive Local Scheduler (`cron`/interval/daily + wake catch-up), Approval-Gated Auto-Skill Drafting, and 4-group Dashboard sidebar |
| **`v1.3.1`** | `2101849` | Offline WinRT OCR clicking (`click_text`, `find_text_on_screen`), calibrated 2-stage `0..1000` vision grounding (`locate_on_screen`), pre/post-click verification, Per-Monitor-V2 DPI-aware Electron UIA, hover-settle clicks |
| **`v1.3.0`** | `367f2d2` | Warm UIA worker, `fetch_webpage`, SSE streaming, parallel read-only tools, cross-tool permission guardrails, 111-connector MCP Hub w/ 76 SVG logos & Gemini schema sanitizer |
| **`v1.2.0`** | `460a4a3` | Self-learning reflection engine, 4-layer guardrails, live thinking panel, focus safety & instant task stop (preserved on `restore/v1.2.0-baseline`) |
| **`v1.1.0`** | `6496c4b` | Signed Minisign auto-updater (`latest.json`) and Bento Companion drawer UI |
| **`v1.0.0`** | `846153a`–`fad3c99` | Initial Pure Rust + Tauri v2 release, custom permission popup, OpenRouter preset, Dashboard, `BRANDING.md` |

---

## 5. Build, Test, Git & Deploy Playbook

Run from inside `C:\Users\User\Software Projects\miko-rust`:

1. **Rust Unit Tests (`119 passed; 0 failed`):**
   ```powershell
   cargo test --manifest-path src-tauri\Cargo.toml --offline --release
   ```
2. **Bump Version & Generate Updater Manifest:**
   ```powershell
   .\scripts\bump-version.ps1 -Version <X.Y.Z>
   ```
3. **Build Signed Windows NSIS Installer (`4.03 MiB`):**
   ```powershell
   $env:TAURI_SIGNING_PRIVATE_KEY = [System.IO.File]::ReadAllText("C:\Users\User\.miko-rust\miko-updater.key")
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
   .\node_modules\.bin\tauri.cmd build -- --offline
   ```
   Output: `src-tauri\target\release\bundle\nsis\MIKO_<X.Y.Z>_x64-setup.exe` (+ `.sig`)
4. **Publish Website Manifest & Copy Installer:**
   ```powershell
   .\scripts\publish-update-manifest.ps1 -Version <X.Y.Z> -Notes "<summary>"
   ```
5. **Deploy Website to Cloudflare Pages (`miko-assistant`, preserving `functions/` + D1 `DB`):**
   ```powershell
   Set-Location "C:\Users\User\Software Projects\miko-assistant"
   npx wrangler pages deploy --branch=main --commit-dirty=true
   ```
6. **Push to GitHub (behind TLS proxy):**
   ```powershell
   git -c http.sslBackend=openssl push origin master:main --tags
   ```
