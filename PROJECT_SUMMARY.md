# MIKO Project Summary & Migration Guide

**Version:** `1.3.1` (Pure Rust + Tauri v2 Edition)  
**Primary App Repository:** `C:\Users\User\Software Projects\miko-rust`  
**Website & Legacy Prototype Repository:** `C:\Users\User\Software Projects\miko-assistant`  
**Status:** `v1.3.1` production-built (`~3.45 MiB` installer), tested (`30 passed; 0 failed`), signed, pushed to GitHub (`v1.3.1`), and hosted on Cloudflare Pages (`https://miko-assistant.pages.dev`).

---

## 1. Project Overview & Live Links

**MIKO** is a lightweight (`~3.45 MiB` / `3,618,769` bytes NSIS installer) floating notch AI desktop companion for Windows built in **Pure Rust + Tauri v2**, paired with a static marketing, auto-updater manifest, and download website.

- **GitHub Repository:** https://github.com/navzar81-dev/MIKO (`master` pushed to `origin/main`, tag `v1.3.1`; rollback baseline branch `restore/v1.2.0-baseline` preserved at `460a4a3`)
- **Live Website (Cloudflare Pages):** https://miko-assistant.pages.dev
  - **Cloudflare Pages Project:** `miko-assistant` (`production_branch: main`, deploy ID `18a422f5-cd93-447f-8f0a-cd847d51a733`)
  - **Cloudflare Account:** `navzar81@gmail.com` (`16ce5291fa2973025e9e59f160030258`, via `cloudflare_cloudflare` MCP)
- **License:** Apache License, Version 2.0 (`LICENSE`)
- **Legal & Version Control:** `TERMS.md`, `website/terms.html` (`Latest Software Version: v1.3.1` + Section `5. Version Control & Release History`), and bundled NSIS `EULA.txt` (`bundle.licenseFile: "../EULA.txt"`)

---

## 2. Repository & Directory Layout

### A. Primary Desktop App (`miko-rust/`)
- **`src-tauri/src/` (12 Rust Backend Modules)**
  - `main.rs` — Application entrypoint
  - `lib.rs` — Tauri v2 setup, tray icon, global shortcuts (`Ctrl+Shift+T` thinking panel toggle), window/drawer state, IPC commands, `stop_task` control
  - `config.rs` — Persistent configuration (`%USERPROFILE%\.miko-rust\config.json`) with `#[serde(default)]` upgrade safety
  - `llm.rs` — Multi-provider LLM client & presets (`Gemini`, `OpenAI`, `Anthropic`, `Groq`, `OpenRouter`, `Ollama/Local`), SSE token streaming, parallel read-only tool batch execution (`tokio::task::JoinSet`), `sanitize_gemini_schema` (strips `$schema`/`additionalProperties` for Gemini MCP compatibility), and `LoopBreaker`
  - `tools.rs` — Tool registry, in-process SSRF-safe `fetch_webpage`, 2-stage calibrated vision grounding (`locate_on_screen`), cross-tool permission guardrail enforcement, strict policy resolution (`resolve_policy`), `allowed_paths` scoping, SQLite `audit_log`
  - `hands.rs` — 3-tier Windows desktop automation ("MIKO Hands") via `windows-sys` & Per-Monitor-V2 DPI-aware UI Automation (`TreeItem`, `DataItem`, `Document`, `Text`, `Custom`), offline Windows WinRT OCR (`click_text`, `find_text_on_screen`), pre-click `FromPoint` hit-testing + 250ms post-click frame-diff verification & crosshair debug snapshot (`%USERPROFILE%\.miko-rust\last_click_debug.jpg`), hover-settle `mouse_click`, verified foreground focus, and killable 25s timeout-bounded PowerShell (`taskkill /F /T`)
  - `guardrails.rs` — 4-layer conversational guardrails (`Balanced`, `Strict`, `Minimal`), custom rules, pre-input safety checks, `<untrusted_external_data>` injection wrapping, and secret redaction
  - `learning.rs` — Self-learning reflection engine storing/retrieving reusable behavioral rules in SQLite `lessons`
  - `voice.rs` — Ambient `noise_floor` wake-word VAD (including Devanagari Hindi phrases), Google Web Speech API v2 STT (with Gemini fallback), multilingual Edge Neural TTS routing (`en`, `hi-IN`, `ar-AE`, `ja-JP`, `es-ES`, `fr-FR`, `de-DE`) + Windows SAPI fallback
  - `memory.rs` — Persistent SQLite conversation memory & audit logging (`%USERPROFILE%\.miko-rust\miko_memory.db`)
  - `mcp.rs` — Model Context Protocol (MCP) Hub supporting `stdio`/HTTP servers, Streamable HTTP/SSE parsing, custom headers, `Mcp-Session-Id`, and `mcp_config.json` import
  - `skills.rs` — Bundled & custom Markdown skills loader (`%USERPROFILE%\.miko-rust\custom_skills/`)
- **`ui/` (14 Vanilla HTML/CSS/JS Frontend Files)**
  - `index.html`, `styles.css`, `app.js` — Floating pill (`124×64`), Bento Companion Drawer, live `.msg.assistant.streaming` bubble with `<think>` splitting, scrollable Setup Wizard, Stop button (`stop_task`), 👍/👎 feedback, quick settings
  - `dashboard.html`, `dashboard.css`, `dashboard.js` — Nordic Slate & Sage Control Center (`Overview`, `Permissions & Safety`, `Connectors & MCP Hub`, `Learning & Guardrails`, `Memory & History`, `Skills & Playbooks`, `Voice, Brain & UI`), signed auto-updater controls, `#dash-toast` feedback
  - `connectors-catalog.js`, `connector-icons.js` — 111 curated MCP connectors (99 Hermes + 11 Local/Desktop + dedicated Gmail entry) with brand SVG logos and instant `No Sign-In` add
  - `permission.html`, `permission.css`, `permission.js` — Custom frameless Ask-Permission popup with plain-English layman labels and risk color coding
  - `thinking.html`, `thinking.css`, `thinking.js` — Magnetically docked right-side Live Thinking Panel (`Ctrl+Shift+T`) with zero-overhead on-demand reasoning, lesson, guardrail, and tool trace cards
- **`scripts/`** — `bump-version.ps1`, `publish-update-manifest.ps1`
- **`bundled_skills/`** — `daily-assistant/`, `pc-helper/`, `screen-vision/`, `web-browser/` (`SKILL.md` playbooks)
- **`docs/screenshots/`** — 6 screenshots (`dashboard-overview.png`, `dashboard-permissions.png`, `dashboard-connectors.png`, `dashboard-skills.png`, `permission-dialog.png`, `website-hero.png`)
- **Root Docs & Legal:** `README.md`, `CHANGELOG.md`, `PROJECT_SUMMARY.md`, `BRANDING.md`, `LICENSE`, `TERMS.md`, `EULA.txt`

### B. Companion Marketing Website (`miko-assistant/website/`)
- `index.html`, `styles.css`, `app.js`, `terms.html` (with `Latest Software Version: v1.3.1` and `5. Version Control & Release History`)
- `updates/latest.json` — Cryptographically signed (Minisign) Tauri auto-updater manifest
- `assets/` — Theme-synced `1080×1080` H.264 looping launch videos & posters:
  - Dark mode: `miko-launch.mp4`, `miko-launch-poster.jpg`
  - Light mode: `miko-launch-light.mp4`, `miko-launch-light-poster.jpg`
- `downloads/MIKO_1.3.1_x64-setup.exe` — Current Rust/Tauri NSIS installer (`3.45 MiB` / `3,618,769` bytes; archived `1.0.0`, `1.1.0`, `1.2.0`, `1.3.0` installers also retained in `downloads/`)
- *(Note: `miko-assistant/` also contains the earlier Python/Electron prototype under `backend/` and `electron/`, which has been superseded by `miko-rust/`.)*

### C. Runtime User Data & Local Install (Outside Repo)
- **User Data (`%USERPROFILE%\.miko-rust\`):** `config.json` (API keys, active preset, voice/VAD thresholds, permissions, guardrail profile, MCP servers), `miko_memory.db` (conversation memory, `audit_log`, `lessons`), `custom_skills/`.
- **Local Installed App:** `%LOCALAPPDATA%\MIKO\miko-rust.exe`

### D. Showcase Video Assets & Production Pipeline (Outside Repo)
Stored outside the `miko-rust` git repository at **`C:\Users\User\Videos\MIKO-Demo\`** (website `miko-launch.mp4` replacement intentionally deferred):
- **`MIKO_v1.3.0_Showcase_16x9.mp4`** (`1920×1080`, 30fps, H.264/`yuv420p`, AAC 48kHz mono, `64.68s`, `6,124,366` bytes) + `MIKO_v1.3.0_Showcase_16x9_poster.jpg` (`84,187` bytes)
- **`MIKO_v1.3.0_Showcase_9x16.mp4`** (`1080×1920`, 30fps, H.264/`yuv420p`, AAC 48kHz mono, `64.68s`, `6,399,226` bytes) + `MIKO_v1.3.0_Showcase_9x16_poster.jpg` (`79,210` bytes)
- **Pipeline Scripts:** `auto_record_all.ps1` (unattended 5-scene capture), `record_scenes.ps1` (guided manual fallback), `build_demo_videos.py` (privacy-clean UI crops, Nordic Slate & Sage intro/outro cards, `en-US-AndrewNeural` voiceover, burned-in ASS captions)

---

## 3. Tech Stack & Key Dependencies

- **Core:** Rust (Edition 2021), Tauri v2 (`tray-icon`, `tauri-plugin-global-shortcut`, `tauri-plugin-updater 2` with Minisign verification)
- **Windows / Input / Automation:** `windows-sys 0.59` (`Win32_UI_WindowsAndMessaging`, `Win32_Foundation`, `Win32_UI_Input_KeyboardAndMouse`), `xcap 0.3`, `image 0.25` (`jpeg`, `png`), `sysinfo 0.33`, `arboard 3`
- **Networking & Storage:** `tokio 1`, `reqwest 0.12` (`json`, `rustls-tls`), `rustls 0.23` (`ring`), `rusqlite 0.32` (`bundled`), `serde` / `serde_json`, `chrono 0.4`, `base64 0.22`
- **Audio & Voice:** `cpal 0.15`, `hound 3.5`, `rodio 0.20`, `msedge-tts 0.4`, `tts 0.26`
- **Release Profile:** `strip = true`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `opt-level = "s"` (`~3.45 MiB` installer)
- **Frontend:** Vanilla HTML/CSS/JS (no frontend bundler required; syntax-checked directly with `node --check`)

---

## 4. Features & Achievements

1. **Floating Notch Pill, Bento Companion Drawer & SSE Streaming**
   - Always-on-top, frameless transparent pill (`124×64`) centered at the top of the screen with Bento Companion Drawer (`v1.1.0`), inline SVG sprite, floating quick-action chips, scrollable Setup Wizard, and live `.msg.assistant.streaming` bubbles (`v1.3.0`).
   - Instant Task Stop (`stop_task` via composer crimson Stop button, `#btn-status-stop`, `Esc`, typed `"stop"`, or mid-task voice cancellation).
   - **6 LLM Provider Presets:** **Gemini**, **OpenAI**, **Anthropic**, **Groq**, **OpenRouter**, and **Ollama/Local**.

2. **Control Center & Signed Auto-Updater (`ui/dashboard.html`)**
   - Full Nordic Slate & Sage dashboard with Overview, Permissions & Safety, 111-Connector MCP Hub, Learning & Guardrails, Memory & History, Skills & Playbooks, Voice/Brain/UI tuning, and `#dash-toast` feedback.
   - **Cryptographically Signed Auto-Updater (`tauri-plugin-updater`):** Minisign-verified startup checks and one-click updates via `updates/latest.json`.

3. **Self-Learning Reflection Engine, 4-Layer Guardrails & Live Thinking Panel (`v1.2.0`)**
   - **`learning.rs`:** Captures tool errors, user denials, step-limit hits, corrective follow-ups, and 👍/👎 chat feedback into SQLite `lessons` with keyword-overlap retrieval and anti-poisoning checks.
   - **`guardrails.rs`:** `Balanced` (default), `Strict`, and `Minimal` profiles, custom rules, pre-input safety checks, secret redaction, `<untrusted_external_data>` wrapping, and Gemini `safetySettings`.
   - **`thinking.html`:** Hidden-by-default magnetically docked right/left panel (`Ctrl+Shift+T`) with zero latency overhead when closed.

4. **Strict Permissions, Cross-Tool Guardrails & Layman Permission Popup**
   - Cross-tool enforcement (`v1.3.0`): blocking `open_app_or_url`, `write_file`, or `press_hotkey` also enforces across indirect tools (`run_powershell`, `play_music`, `navigate_browser_tab`, `word_write_draft`), strips blocked schemas, and halts workaround retries.
   - Custom frameless Ask-Permission popup (`permission.html`) with plain-English action titles and risk color coding alongside Dashboard `Allow` / `Block` modes, `allowed_paths`, `Esc`/corner panic stop, and SQLite `audit_log`.

5. **111-Connector MCP Hub & Gemini Schema Compatibility (`v1.3.0`)**
   - **111 curated connectors** across 8 categories + Local/Desktop + dedicated Gmail entry, all with brand SVG logos (`connector-icons.js`).
   - Supports `stdio`, HTTP, Streamable HTTP/SSE, custom headers, `Mcp-Session-Id`, and JSON import.
   - **`llm::sanitize_gemini_schema`:** Strips `$schema` and `additionalProperties` from MCP tool schemas to prevent Gemini HTTP 400 `INVALID_ARGUMENT` errors.

6. **MIKO "Hands", Precision OCR Clicks & Speed Upgrades (`v1.3.0`–`v1.3.1`)**
   - **Offline Windows WinRT OCR (`click_text`, `find_text_on_screen` in `v1.3.1`):** Locates exact pixel bounding boxes using built-in `Windows.Media.Ocr.OcrEngine` with exact, substring, spaceless, and truncated-label fuzzy matching.
   - **2-Stage Calibrated Vision Grounding (`locate_on_screen` in `v1.3.1`):** Converts `0..1000` normalized `box_2d` / `point: [y, x]` JSON in Rust with automatic Stage-2 1:1 high-res zoom crop refinement and prevents `see_screen` coordinate guessing.
   - **Pre/Post-Click Verification & DPI-Aware UIA (`v1.3.1`):** Runs UIA `FromPoint` hit-testing, 250ms before/after screen diff warnings, saves `%USERPROFILE%\.miko-rust\last_click_debug.jpg`, sets Per-Monitor-V2 DPI awareness in `WarmUiaWorker`, skips MIKO's own PID, expands Electron UIA control types, and uses hover-settle clicks.
   - **Warm Persistent UIA Worker (`hands.rs`):** Preloaded hidden PowerShell UIAutomation session eliminating per-call cold starts (`10s` timeout + one-shot fallback).
   - **In-Process `fetch_webpage` & Parallel Read-Only Tools:** SSRF-safe Rust web fetcher (`12s` timeout, `12,000`-char cap) and concurrent execution of read-only tool batches via `tokio::task::JoinSet`, keeping write/GUI actions sequential.
   - **Safety Hardening:** Verified foreground `HWND` checks, clipboard save/restore, `25s` killable timeout-bounded PowerShell (`taskkill /F /T`), and `LoopBreaker`.

7. **Multilingual Voice, Wake-Word & Neural TTS (`voice.rs`)**
   - Live 200ms ambient `noise_floor` VAD warmup (`noise_floor * 2.0 + 20.0`), phonetic + Devanagari Hindi wake matching, Google Web Speech API v2 primary STT (Gemini fallback), and multilingual Edge Neural TTS (`en`, `hi-IN`, `ar-AE`, `ja-JP`, `es-ES`, `fr-FR`, `de-DE`) with Windows SAPI fallback.

8. **Branding, Legal, Website & Showcase Videos**
   - `BRANDING.md` tokens, Apache-2.0 `LICENSE`, `TERMS.md`, `website/terms.html` version history, `3.45 MiB` NSIS download on https://miko-assistant.pages.dev, and verified `16:9` + `9:16` v1.3.0 showcase videos in `C:\Users\User\Videos\MIKO-Demo\`.

---

## 5. Development History & Key Milestones

### Desktop App (`miko-rust`)
| Commit | Milestone / Fix |
| :--- | :--- |
| `846153a` | Initial commit: MIKO Pure Rust (Tauri v2) edition |
| `ce15c86` | Added 6-tab Dashboard, 3-tier Permissions & Audit Log, Connectors/MCP Hub, Custom Skills |
| `2abdfe9` | Added `#dash-toast` and button feedback when saving Dashboard policies & settings |
| `5078387` | Switched license to Apache-2.0 |
| `ae3a172` | Added detailed `README.md` with architecture docs and 6 screenshots |
| `88c4940` | Bundled `EULA.txt` license agreement into NSIS installer |
| `a54b351` | Fixed wake-word VAD lockout using live ambient `noise_floor` warmup |
| `50cfdf9` | Switched primary STT to Google Web Speech API v2 (zero Gemini quota) with Gemini fallback |
| `4fd7208` | Made Setup Wizard (`#setup-view`) and `.setup-status` scrollable inside fixed drawer |
| `b817dee` | Added MIKO Hands (media, Word drafts, browser tabs, UIA & Win32 input) |
| `e1a7a5b` | Added 1-step `play_music`, improved UIA/tab precision, enforced Autonomous policy |
| `2a70097` | Removed all `MessageBoxW` confirmation popups; strictly enforced Dashboard `Allow` / `Block` |
| `6d00afd` | Created `BRANDING.md` (Nordic Slate & Sage guide) |
| `f95947d` | Added Website Dark/Light theme and 3D hero color tokens to `BRANDING.md` |
| `6306d71` | Added dedicated **OpenRouter** preset across `llm.rs`, Drawer, Setup Wizard & Dashboard |
| `66624f7` | Added complete project summary and migration guide (`PROJECT_SUMMARY.md`) |
| `a85ba6b` | Updated repository paths in `PROJECT_SUMMARY.md` after moving to `Software Projects` |
| `fad3c99` | Hardened security, added custom Ask Permission popup, in-app continuation & `3.10 MiB` build |
| `6496c4b` | **Release `v1.1.0`:** Signed auto-updater, Bento Companion drawer, and layman permissions |
| `460a4a3` | **Release `v1.2.0`:** Self-learning loop, 4-layer guardrails, live thinking panel, focus safety & instant task stop (preserved on `restore/v1.2.0-baseline`) |
| `367f2d2` | **Release `v1.3.0`:** Warm UIA worker, `fetch_webpage`, SSE streaming, parallel read-only tools, cross-tool permission guardrails, 111-connector MCP Hub w/ brand SVGs & Gemini schema sanitizer |
| *(Current)* | **Release `v1.3.1`:** Offline WinRT OCR clicking (`click_text`, `find_text_on_screen`), 2-stage `0..1000` vision grounding (`locate_on_screen`), pre/post-click verification & crosshair snapshot, Per-Monitor-V2 DPI-aware Electron UIA, hover-settle clicks |

### Website (`miko-assistant`)
| Commit | Milestone / Fix |
| :--- | :--- |
| `3c8a524` | Replaced Electron build with 5.1 MB Rust/Tauri MIKO 1.0.0 installer |
| `b42fbfa` | Added `terms.html` Terms & Conditions page |
| `fc81cf6` | Added Option 3 auto-looping Launch Video section (`#launch-film`) |
| `17a26a7` | Added `BRANDING.md` to website repo |
| `ea5ac59` | Synced Dark (`miko-launch.mp4`) and Light (`miko-launch-light.mp4`) launch videos with theme switch |
| `c99e960` | Added 2.8s auto-loop to website 3D mascot states with 8s manual toggle pause |
| `537d9c3` | Updated website installer with OpenRouter preset (`MIKO_1.0.0_x64-setup.exe`) |
| `d6e3efd` | Added `PROJECT_SUMMARY.md` |
| `02dc6d7` | Updated repository paths in `PROJECT_SUMMARY.md` |
| `08a66ee` | Updated MIKO 1.0.0 installer (`3.10 MiB`) with Ask Permission popup & in-app continuation |
| `83db11b` | **Release `v1.1.0`:** Installer download and signed Tauri updater manifest |
| `6aee237` | Moved live-state preview box above download and GitHub CTAs |
| `9835efe` | **Release `v1.2.0`:** Installer, website updates, and signed Tauri updater manifest |
| *(Pending)* | **Release `v1.3.0`–`v1.3.1`:** `MIKO_1.3.1_x64-setup.exe` (`3.45 MiB`), signed `updates/latest.json`, `index.html`/`app.js`, and `terms.html` (`v1.3.1` Version Control & Release History) |

---

## 6. Build, Test, Git & Deploy Playbook

Run these commands from inside `C:\Users\User\Software Projects\miko-rust`:

1. **JS Syntax Check (all 6 UI JS files):**
   ```powershell
   node --check ui/app.js
   node --check ui/dashboard.js
   node --check ui/connectors-catalog.js
   node --check ui/connector-icons.js
   node --check ui/permission.js
   node --check ui/thinking.js
   ```
2. **Rust Unit Tests (`30 passed; 0 failed`):**
   ```powershell
   cargo test --manifest-path src-tauri\Cargo.toml --offline --release
   ```
3. **Bump Version & Publish Manifest Helpers:**
   ```powershell
   .\scripts\bump-version.ps1 -Version <X.Y.Z>
   .\scripts\publish-update-manifest.ps1 -Version <X.Y.Z>
   ```
4. **Build Signed Windows NSIS Installer (`~3.45 MiB`):**
   ```powershell
   npx tauri build -- --offline
   ```
   Output: `src-tauri\target\release\bundle\nsis\MIKO_1.3.1_x64-setup.exe`
5. **Push to GitHub (behind corporate TLS proxy):**
   ```powershell
   git -c http.sslBackend=openssl push origin master:main
   ```
6. **Deploy Website Updates to Cloudflare Pages:**
   - Copy the freshly built installer to `miko-assistant\website\downloads\MIKO_<version>_x64-setup.exe` and update `website\updates\latest.json`, `website\index.html`, and `website\terms.html` (or run `.\scripts\publish-update-manifest.ps1 -Version <X.Y.Z>`).
   - Deploy `miko-assistant\website\` to Cloudflare Pages project `miko-assistant` (`production_branch: main`) via Direct Upload (`upload-token` → `/pages/assets/check-missing` + `/pages/assets/upload` + `/pages/assets/upsert-hashes` → `POST /pages/projects/miko-assistant/deployments` via `cloudflare_cloudflare` MCP, excluding `.netlify/`).

---

## 7. Migration Checklist (Moving to a New Location)

- **Directories to move:**
  - `miko-rust/` (the complete Rust/Tauri desktop application)
  - `miko-assistant/website/` (or the full `miko-assistant/` folder if keeping website git history)
  - `C:\Users\User\Videos\MIKO-Demo\` (optional showcase video captures & generator scripts kept outside git)
- **Large cache folders (`target/` & `node_modules/`):**
  - Moving `src-tauri/target/` and `node_modules/` preserves fast offline builds behind a corporate proxy. If smaller copies are needed, `node_modules/` can be omitted (`npm install` when online) and `src-tauri/target/` rebuilt via `npx tauri build -- --offline` while `%USERPROFILE%\.cargo` and `Cargo.lock` remain intact.
- **User settings & memory are unaffected:** `%USERPROFILE%\.miko-rust\` (`config.json`, `miko_memory.db`, `custom_skills/`) stays intact regardless of where the source code folders live.
- **IDE Workspace:** Open `miko-rust` as the active workspace after moving.

---

## 8. Known Notes & Planned Roadmap

- **Local Offline Natural Multilingual Voice (TTS + STT) — Researched Architecture & Model Options (Next Milestone Candidate):**
  - **Packaging Strategy (Hybrid On-Demand Voice Pack):** Embed lightweight native Rust inference (`ort` / `sherpa-onnx` + `whisper-rs`) keeping the base installer around `~10–15 MiB`, and download selected voice models on demand into `%LOCALAPPDATA%\MIKO\models\` (with an optional standalone `~250–350 MiB` Offline Edition installer if desired).
  - **Tier 1 — Offline Standard (`~285 MiB`, CPU-friendly):**
    - *VAD:* `Silero VAD` (`~2 MB` ONNX)
    - *STT:* `Whisper small` Q5 (`~190 MB` via `whisper-rs`, or optional `large-v3-turbo` Q5 `~574 MB`; 99+ languages including English, Hindi, Arabic, and code-switching)
    - *TTS:* `Kokoro-82M` v1.0 INT8 ONNX (`~90 MB`, Apache-2.0, supports EN/HI/JA/ZH/ES/FR/IT/PT fast on CPU) + `Piper` ONNX (`~30 MB`) fallback for offline Arabic.
  - **Tier 2 — Expressive Pro (Emotion, Pauses & Multilingual EN/HI/AR in One Model):**
    - *TTS:* `Chatterbox` (Resemble AI, MIT — Nano `110M` / Turbo `350M` / Multilingual `500M` supporting 23 languages including Hindi & Arabic, adjustable emotion exaggeration and paralinguistic cues) or `Qwen3-TTS` (`0.6B–1.7B`) / `CosyVoice 3` (`0.5B`, Apache-2.0, GPU-oriented).
    - *Fast Expressive STT Option:* `SenseVoice-Small` (`~230 MB` ONNX, 5–10× faster on CPU and detects user emotion/laughter/sighs; best for EN/ZH/JA/KO/YUE).
  - **Conversational Latency Optimization:** Clause-by-clause LLM streaming into local TTS -> `rodio` playback queue with `120–280ms` natural punctuation pauses.
- **Edge TTS Reliability Enhancement (Optional Patch):** `clean_text_for_speech` in `voice.rs` passes raw `&` and `<` into SSML and calls `get_voices_list()` uncached without retry; escaping XML entities, caching the voice list, and adding one retry hardens online fallback behavior.
- **Gemini Live API (Optional Future Feature):** Integrating Gemini Live's bidirectional WebSocket API would enable ultra-low-latency streaming cloud voice conversations (requires a Gemini API key with Live API access).
