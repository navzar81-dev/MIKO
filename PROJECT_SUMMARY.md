# MIKO Project Summary & Migration Guide

**Version:** `1.0.0` (Pure Rust + Tauri v2 Edition)  
**Primary App Repository:** `C:\Users\User\.gemini\antigravity\scratch\miko-rust`  
**Website & Legacy Prototype Repository:** `C:\Users\User\.gemini\antigravity\scratch\miko-assistant`  
**Status:** Production-built, tested, pushed to GitHub, and live on Netlify.

---

## 1. Project Overview & Live Links

**MIKO** is a lightweight (~5.10 MiB NSIS installer) floating notch AI desktop companion for Windows built in **Pure Rust + Tauri v2**, paired with a static marketing & download website.

- **GitHub Repository:** https://github.com/navzar81-dev/MIKO (`master` pushed to `origin/main`, latest `miko-rust` commit: `6306d71`)
- **Live Website (Netlify):** https://miko-assistant.netlify.app
  - **Netlify Site ID:** `aecac1c0-9a66-435f-bbef-03a6ab8d8ccc`
  - **Netlify Account:** `navzar81@gmail.com` (via `netlify_netlify` MCP)
  - **Latest Live Deploy ID:** `6b11b833b112d3a4942f99f0` (`miko-assistant` commit: `537d9c3`)
- **License:** Apache License, Version 2.0 (`LICENSE`)
- **Legal / End-User Terms:** `TERMS.md`, `website/terms.html`, and bundled NSIS `EULA.txt` (`bundle.licenseFile: "../EULA.txt"`)

---

## 2. Repository & Directory Layout

### A. Primary Desktop App (`miko-rust/`)
- **`src-tauri/src/` (Rust Backend)**
  - `main.rs` — Application entrypoint
  - `lib.rs` — Tauri v2 setup, tray icon, global shortcuts, window/drawer state, IPC commands
  - `config.rs` — Persistent configuration (`%USERPROFILE%\.miko-rust\config.json`) with `#[serde(default)]` upgrade safety
  - `llm.rs` — Multi-provider LLM client & presets (`Gemini`, `OpenAI`, `Anthropic`, `Groq`, `OpenRouter`, `Ollama/Local`)
  - `tools.rs` — Tool registry, strict Dashboard-only permission gate (`resolve_policy`), `allowed_paths` scoping, SQLite `audit_log`
  - `hands.rs` — 3-tier Windows desktop automation ("MIKO Hands") via `windows-sys` & UI Automation
  - `voice.rs` — Always-on wake-word VAD (`noise_floor`), Google Web Speech API v2 STT (with Gemini fallback), Edge Neural TTS + Windows SAPI fallback
  - `memory.rs` — Persistent SQLite conversation memory & audit logging (`%USERPROFILE%\.miko-rust\miko_memory.db`)
  - `mcp.rs` — Model Context Protocol (MCP) Hub supporting stdio/HTTP servers and `mcp_config.json` import
  - `skills.rs` — Bundled & custom Markdown skills loader (`%USERPROFILE%\.miko-rust\custom_skills/`)
- **`ui/` (Vanilla HTML/CSS/JS Frontend)**
  - `index.html`, `styles.css`, `app.js` — Floating pill (`124×64`), expandable drawer, scrollable Setup Wizard, quick settings
  - `dashboard.html`, `dashboard.css`, `dashboard.js` — 6-tab Nordic Slate & Sage Control Center + `#dash-toast` feedback
- **`bundled_skills/`** — `daily-assistant/`, `pc-helper/`, `screen-vision/`, `web-browser/` (`SKILL.md` playbooks)
- **`docs/screenshots/`** — 6 screenshots (`dashboard-overview.png`, `dashboard-permissions.png`, `dashboard-connectors.png`, `dashboard-skills.png`, `permission-dialog.png`, `website-hero.png`)
- **Root Docs & Legal:** `README.md`, `BRANDING.md`, `LICENSE`, `TERMS.md`, `EULA.txt`

### B. Companion Marketing Website (`miko-assistant/website/`)
- `index.html`, `styles.css`, `app.js`, `terms.html`
- `assets/` — Theme-synced `1080×1080` H.264 looping launch videos & posters:
  - Dark mode: `miko-launch.mp4`, `miko-launch-poster.jpg`
  - Light mode: `miko-launch-light.mp4`, `miko-launch-light-poster.jpg`
- `downloads/MIKO_1.0.0_x64-setup.exe` — Rust/Tauri NSIS installer (`5.10 MiB`)
- *(Note: `miko-assistant/` also contains the earlier Python/Electron prototype under `backend/` and `electron/`, which has been superseded by `miko-rust/`.)*

### C. Runtime User Data (Outside Repo)
Stored independently of the source folder at **`%USERPROFILE%\.miko-rust\`**:
- `config.json` — API keys, active preset, voice/VAD thresholds, permissions mode, MCP servers
- `miko_memory.db` — SQLite conversation memory & `audit_log`
- `custom_skills/` — User-created `.md` skills

---

## 3. Tech Stack & Key Dependencies

- **Core:** Rust (Edition 2021), Tauri v2 (`tray-icon`, `tauri-plugin-global-shortcut`)
- **Windows / Input / Automation:** `windows-sys 0.59` (`Win32_UI_WindowsAndMessaging`, `Win32_Foundation`, `Win32_UI_Input_KeyboardAndMouse`), `xcap 0.3`, `image 0.25`, `sysinfo 0.33`, `arboard 3`
- **Networking & Storage:** `tokio 1`, `reqwest 0.12` (`rustls-tls`), `rusqlite 0.32` (`bundled`), `serde` / `serde_json`, `chrono 0.4`, `base64 0.22`
- **Audio & Voice:** `cpal 0.15`, `hound 3.5`, `rodio 0.20`, `msedge-tts 0.4`, `tts 0.26`
- **Frontend:** Vanilla HTML/CSS/JS (no frontend bundler required; checked directly with `node --check`)

---

## 4. Features & Achievements

1. **Floating Notch Pill & Expandable Drawer**
   - Always-on-top, frameless transparent pill (`124×64`) centered at the top of the screen with expandable conversation/settings drawer.
   - Scrollable Setup Wizard (`#setup-view` & `.setup-status` overflow fix inside the compact drawer).
   - **6 LLM Provider Presets:** **Gemini**, **OpenAI**, **Anthropic**, **Groq**, **OpenRouter** (`https://openrouter.ai/api/v1` with `HTTP-Referer` & `X-Title: MIKO` headers), and **Ollama/Local**.

2. **6-Tab Nordic Slate & Sage Control Center (`ui/dashboard.html`)**
   - **Overview:** System status, quick controls, active model/voice overview.
   - **Permissions & Safety:** Tool policy grid, allowed directory scoping, panic stop settings, audit log viewer.
   - **Connectors & MCP Hub:** 12 one-click MCP presets, custom `stdio`/`HTTP` server configuration, and `mcp_config.json` import.
   - **Memory & History:** Persistent SQLite conversation memory management.
   - **Skills & Playbooks:** Bundled skills viewer and `.md`/text custom skill creator.
   - **Voice, Brain & UI:** Wake phrase, mic sensitivity, TTS voice, LLM preset/model tuning, and UI preferences.
   - Includes `#dash-toast` bottom-right toast + temporary `Saved ✓` button confirmation.

3. **Strict Dashboard-Only Permissions & Safety**
   - Zero interrupting `MessageBoxW` confirmation popups (`2a70097`).
   - `tools.rs` `resolve_policy` strictly returns `"allow"` or `"block"` across 3 modes:
     - `smart` (Custom Allow/Block — legacy `"ask"` maps to `"block"`)
     - `autonomous` (Allow all non-blocked — legacy `"ask"` maps to `"allow"`)
     - `block_all` (Lockdown)
   - Enforces `allowed_paths` folder scoping, `Esc` / top-left corner `(0..=2, 0..=2)` panic stop, and SQLite `audit_log`.

4. **MIKO "Hands" (3-Tier Windows Desktop Automation, `max_tool_steps: 12`)**
   - **Tier 1 (Direct High-Level):** `play_music(query, source)` (1-step direct YouTube `videoId` autoplay or Spotify URI), `media_control`, `word_write_draft` (Word COM leaving document open/unsaved for review unless `save_path` is provided; Notepad fallback), `list_windows`, `focus_window`, `wait_ms`, `list_browser_tabs`, `switch_browser_tab` (lists matches when ambiguous).
   - **Tier 2 (UI Automation):** `ui_inspect`, `ui_click` (filters to interactive control types and scores exact/word-boundary matches first).
   - **Tier 3 (Vision & Raw Input):** `see_screen` (returns `[Screen size: WxH]`), `mouse_click` (DPI & virtual-screen normalized `0..65535`), `mouse_scroll`, `type_text`, `press_hotkey`.

5. **Voice, Wake-Word & Neural TTS**
   - Primary STT switched to **Google Web Speech API v2** (`audio/l16; rate=16000`) to avoid consuming Gemini quota, with Gemini multimodal kept as fallback.
   - Live 200ms ambient `noise_floor` VAD warmup (`noise_floor * 2.0 + 20.0`) so calibrated quiet/loud rooms don't lock out speech.
   - Phonetic wake matching (`"hey miko"`, `"hi miko"`, `"high miko"`, `"i miko"`).
   - Edge Neural TTS output with Windows SAPI fallback.

6. **Branding & Legal Package**
   - `BRANDING.md` documents the complete **Nordic Slate & Sage** palette across the desktop app plus Website Dark/Light themes and 3D hero color tokens.
   - Apache-2.0 `LICENSE`, `TERMS.md`, `website/terms.html`, and bundled NSIS `EULA.txt`.

7. **Companion Website (`miko-assistant/website/`)**
   - Serves the lightweight `5.10 MiB` Rust/Tauri NSIS installer exclusively.
   - Interactive 3D mascot with **2.8s auto-loop** across all 5 states (`Idle → Listening → Thinking → Acting → Speaking`) and an 8s pause when manually toggled.
   - Option 3 **Launch Video Band** (`#launch-film`) with theme-synced Dark (`miko-launch.mp4`) and Light (`miko-launch-light.mp4`) looping videos preserving `currentTime` and mute state on theme switch.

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

---

## 6. Build, Test, Git & Deploy Playbook

Run these commands from inside the moved `miko-rust` directory:

1. **JS Syntax Check:**
   ```powershell
   node --check ui/app.js
   node --check ui/dashboard.js
   ```
2. **Rust Unit Tests (9 tests: permissions, wake matching, speech cleaning, YouTube ID extraction, hands coords/VK/policies, MCP import):**
   ```powershell
   cargo test --manifest-path src-tauri\Cargo.toml --offline --release
   ```
3. **Build Windows NSIS Installer (~5.10 MiB):**
   ```powershell
   npx tauri build -- --offline
   ```
   Output: `src-tauri\target\release\bundle\nsis\MIKO_1.0.0_x64-setup.exe`
4. **Push to GitHub (behind corporate TLS proxy):**
   ```powershell
   git -c http.sslBackend=openssl push origin master:main
   ```
5. **Deploy Website Updates to Netlify:**
   - Copy the freshly built `MIKO_1.0.0_x64-setup.exe` to `website/downloads/MIKO_1.0.0_x64-setup.exe`.
   - Note: Local `netlify-cli` may be signed into a different account; deploy via the **`netlify_netlify` MCP** (`netlify-deploy-services-updater`, `operation: "deploy-site"`, `siteId: "aecac1c0-9a66-435f-bbef-03a6ab8d8ccc"`, account `navzar81@gmail.com`) and run its generated `npx -y @netlify/mcp@latest --site-id ... --proxy-path "..."` command from inside `website/`.

---

## 7. Migration Checklist (Moving to a New Location)

- **Directories to move:**
  - `miko-rust/` (the complete Rust/Tauri desktop application)
  - `miko-assistant/website/` (or the full `miko-assistant/` folder if keeping git history; you can also place `website/` next to `miko-rust/` in your new parent folder)
- **Large cache folders (`target/` & `node_modules/`):**
  - Moving `src-tauri/target/` and `node_modules/` preserves fast offline builds behind a corporate proxy. If you want a smaller copy, `node_modules/` can be omitted (reinstall with `npm install` when online) and `src-tauri/target/` can be rebuilt with `npx tauri build -- --offline` as long as `Cargo.lock` and your local Cargo cache (`%USERPROFILE%\.cargo`) remain intact.
- **User settings & memory are unaffected:** `%USERPROFILE%\.miko-rust\` (`config.json`, `miko_memory.db`, `custom_skills/`) stays intact regardless of where the source code folders are moved.
- **IDE Workspace:** After moving, open the new `miko-rust` directory as your active workspace.

---

## 8. Known Notes & Future Ideas

- **Edge TTS Reliability Enhancement (Optional Future Patch):** `clean_text_for_speech` currently passes raw `&` and `<` into SSML and calls `get_voices_list()` uncached without retry, which can occasionally trigger a fallback to the native Windows voice. Escaping XML entities, caching the voice list, and adding one retry would harden Edge TTS.
- **Gemini Live API (Optional Future Feature):** Integrating Google's Gemini Live bidirectional WebSocket API would enable ultra-low-latency streaming voice conversations (note: requires a paid/enabled Gemini API key with Live API access).
