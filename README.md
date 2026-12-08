# MIKO — Floating AI Companion & Control Center (Rust · Tauri v2)

[![License](https://img.shields.io/badge/License-Apache--2.0-10b981.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-38bdf8.svg)]()
[![Installer](https://img.shields.io/badge/Installer-v1.4.3%20NSIS-34d399.svg)](https://miko-assistant.pages.dev)
[![Website](https://img.shields.io/badge/Website-miko--assistant.pages.dev-10b981.svg)](https://miko-assistant.pages.dev)

**Website & Windows Installer:** https://miko-assistant.pages.dev

**MIKO** is an ultra-lightweight (**~3.5 MB** Windows installer), open-source desktop AI companion built natively in **Rust + Tauri v2**. It sits cleanly below your laptop camera notch (or anywhere you drag it on screen) with a glossy 3D Two-Eyes mascot, orbiting state borders, hands-free neural voice, persistent SQLite FTS5 memory, a **Token Usage & Cost Analytics Dashboard**, a **Proactive Local Scheduler with Wake Catch-Up**, a **3-tier Permissions Gate with custom OK/Cancel popups and Action Audit Log**, a **111-Connector MCP Hub with 76 offline SVG brand logos**, and **Approval-Gated Auto-Skill Drafting** — all inside a calm **Nordic Slate & Sage** interface.

<p align="center">
  <img src="docs/screenshots/website-hero.png" alt="MIKO Floating Pill Companion Showcase" width="820" />
</p>

---

## Why Rust + Tauri v2?

| Metric | Legacy Electron Build | Native Rust + Tauri v2 |
|---|---|---|
| **Installer Size** | ~353 MB | **3.45 MB** (~102× smaller) |
| **Runtime** | Bundled Chromium + Python | Native Windows WebView2 + Rust |
| **Startup & RAM** | Heavy multi-process | Instant launch, minimal memory |
| **Security & Control** | Direct tool execution | 3-tier Permissions Gate + SQLite Audit Log |

---

## Key Features

### 1. Floating 3D Two-Eyes Mascot & Orbiting States
MIKO lives right below your camera notch (with configurable Y-offset) and communicates its live state through smooth orbiting rim lighting:
* **Idle** — Calm neutral rim with natural blinking
* **Listening** — Orbiting Sage (`#34d399`)
* **Thinking** — Orbiting Amber (`#fbbf24`)
* **Acting (Tools)** — Orbiting Warm Coral (`#fb7185`)
* **Speaking** — Orbiting Glacier Sky (`#38bdf8`)

### 2. Hands-Free Multi-Lingual Voice
* **Wake Phrases**: Native WASAPI microphone capture (`cpal`) with adaptive ambient noise calibration and phonetic wake matching (`"Hey Miko"`, `"Miko Wake Up"`, `"Wake Up Buddy"`).
* **Neural TTS**: Microsoft Edge Neural Voices (`msedge-tts` + `rodio` playback) with automatic script/language detection (`en-US`, `hi-IN`, `ar-AE`, `es-ES`, `fr-FR`, `de-DE`, `ja-JP`) and Windows SAPI fallback.
* **Instant Interruption**: Press `Esc` or click **⏹** anytime to stop speaking mid-sentence.

### 3. 6-Tab Nordic Slate & Sage Dashboard (`960×640`)

#### Overview
At-a-glance status for your active **AI Brain** (Gemini, OpenAI, Anthropic, OpenRouter, Ollama, or custom OpenAI-compatible endpoint), **Security Mode** summary, **Connected MCP Servers**, **Indexed Skills**, and recent **Tool & Permission Activity**.

<p align="center">
  <img src="docs/screenshots/dashboard-overview.png" alt="MIKO Dashboard - Overview" width="820" />
</p>

#### Permissions & Safety (Color-Coded 3-Tier Gate + Custom Popup)
Control exactly what MIKO is allowed to do with plain-English action labels and risk color-coding (**Bright Green** = Safe / Read-Only, **Amber** = App Control, **Red** = Critical / System-Changing):
* **Global Approval Modes**:
  * **Smart (`smart`)**: Auto-allows safe read-only/media actions; prompts via a custom Nordic Slate & Sage **OK / Cancel** popup (`permission.html`) for sensitive, interactive, or system-changing tools.
  * **Ask Permission Before Every Action (`ask_always`)**: Prompts before every non-blocked tool call.
  * **Autonomous (`autonomous`)**: Allows all non-blocked tools without prompting (explicitly blocked tools stay blocked).
  * **Lockdown (`block_all`)**: Blocks all tool executions.
* **Per-Tool Matrix**: Set every built-in or MCP tool individually to `Allow`, `Ask Permission`, or `Block`.
* **Allowed Folder Scope**: Whitelist specific directories (comma-separated, component-normalized) for filesystem access.
* **Global Panic Stop & Action Audit Log**: Stop desktop automation or voice output anytime with `Esc` (global Win32 check) or the top-left screen failsafe corner `(0..=2, 0..=2)`. Every tool call is persisted in SQLite with timestamp, arguments summary, outcome, and execution mode (`autonomous`, `user_approved`, `user_denied`, `blocked`).

<p align="center">
  <img src="docs/screenshots/dashboard-permissions.png" alt="MIKO Dashboard - Permissions & Safety" width="820" />
</p>

#### MIKO Hands (Continue-In-App Desktop Automation)
MIKO tracks active desktop/app session context so follow-ups continue inside the open app instead of launching duplicates:
* **Tier 1 (Direct High-Level & Tab Reuse)**: `play_music` (`youtube`, `youtube_music`, `spotify` — reuses an existing YouTube/YouTube Music tab or drives the YouTube Music desktop app in-place), `media_control`, `word_write_draft` (Word COM draft left open for review, with `append: true` to continue inside an open document and Notepad fallback), `list_windows`, `focus_window`, `wait_ms`, `list_browser_tabs`, `switch_browser_tab`, `navigate_browser_tab`, and `close_browser_tab`.
* **Tier 2 (Searchable UI Automation)**: `ui_inspect` (with optional `query` filter for large Chromium/PWA/Electron apps) and `ui_click` to inspect and invoke named interactive controls.
* **Tier 3 (Vision & Raw Input Fallback)**: `see_screen`, `mouse_click`, `mouse_scroll`, `type_text`, and `press_hotkey`.

#### Connectors & MCP Hub
Extend MIKO with the **Model Context Protocol (MCP)** over both **`stdio`** and **`HTTP` JSON-RPC 2.0**:
* **12 One-Click Connector Presets**: Filesystem, GitHub, Google Workspace, Slack, Notion, Linear, PostgreSQL, SQLite, Brave Search, Fetch (Web), Memory Graph, and Docker.
* **Custom MCP Builder**: Add any `stdio` command or `HTTP` endpoint with isolated environment secrets.
* **`mcp_config.json` Import**: Paste or import existing MCP server JSON configs directly.
* **Per-Server Tool Filtering**: Inspect discovered tools on each server and toggle individual tools on/off.

<p align="center">
  <img src="docs/screenshots/dashboard-connectors.png" alt="MIKO Dashboard - Connectors & MCP Hub" width="820" />
</p>

#### Skills & Playbooks (with Custom `.md` Skills)
* Browse all indexed skills from `bundled_skills/`, `~/.agents/skills`, and `%USERPROFILE%\.miko-rust\custom_skills\`.
* **Add Custom Skills**: Upload any `.md` file or write Markdown instructions directly in the Dashboard, and enable/disable skills with one click.

<p align="center">
  <img src="docs/screenshots/dashboard-skills.png" alt="MIKO Dashboard - Skills & Playbooks" width="820" />
</p>

#### Memory & History + Voice, Brain & UI
* **Memory & History**: Searchable SQLite conversation archive + pinned persistent memory key/value facts.
* **Voice, Brain & UI**: Configure LLM provider/model/API key, voice language, neural voice + live preview, wake phrases, notch Y-offset, and Dark/Light mode.

---

## Architecture

```text
miko-rust/
├── bundled_skills/          # Starter playbooks bundled with the installer
├── docs/screenshots/        # Documentation screenshots
├── src-tauri/
│   └── src/
│       ├── lib.rs           # Tauri v2 app setup, state, global shortcuts, IPC commands
│       ├── config.rs        # Backward-compatible config, PermissionsConfig, McpServerConfig
│       ├── hands.rs         # 3-tier Windows desktop automation (media, Word, browser tabs, UIA, Win32 input)
│       ├── llm.rs           # Multi-provider LLM client (Gemini, OpenAI, Anthropic, OpenRouter, Ollama)
│       ├── mcp.rs           # Native Rust MCP client (stdio + HTTP JSON-RPC 2.0)
│       ├── memory.rs        # SQLite conversation history, pinned facts & audit_log
│       ├── skills.rs        # Skill discovery, custom_skills/ CRUD & disable filtering
│       ├── tools.rs         # Built-in PC tools, MCP routing, session context & 3-tier permission gate
│       └── voice.rs         # WASAPI mic capture (cpal), Edge Neural TTS & rodio playback
└── ui/
    ├── index.html / app.js / styles.css             # Floating notch pill, drawer & setup wizard
    ├── dashboard.html / dashboard.js / dashboard.css # 6-tab Nordic Slate & Sage Dashboard
    └── permission.html / permission.js / permission.css # Custom Ask Permission OK/Cancel popup
```

### Persistent User Data
All user configuration, granted tool permissions, MCP configs, SQLite memory, audit logs, and custom skills are stored in `%USERPROFILE%\.miko-rust\` and preserved across app updates:
* `config.json` — LLM, Voice, UI, Permissions, and MCP server settings
* `miko_memory.db` — SQLite database (`messages`, `facts`, `audit_log`)
* `custom_skills/` — User-created or uploaded `.md` skill files

---

## Build & Run from Source

### Prerequisites
* [Rust](https://rustup.rs/) (stable MSVC toolchain on Windows)
* [Node.js](https://nodejs.org/) (v18+)
* Windows 10/11 (WebView2 is pre-installed on Windows 11 and modern Windows 10)

### Commands

```powershell
# 1. Install Tauri CLI dependencies
npm install

# 2. Run in development mode
npm run dev

# 3. Run Rust unit tests
cargo test --manifest-path src-tauri\Cargo.toml --release

# 4. Build standalone Windows NSIS installer
npm run build
```

The installer is generated at:
`src-tauri\target\release\bundle\nsis\MIKO_1.4.3_x64-setup.exe`

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl + Space` | Toggle MIKO drawer open / closed |
| `Ctrl + Shift + T` | Toggle right-side Live Thinking Trace panel |
| `Esc` | Stop active task, PowerShell, or speech immediately |
| Hover Pill → `×` | Quick exit |

---

## License & Terms

* **License:** [Apache License, Version 2.0](LICENSE)
* **Terms & Conditions:** [TERMS.md](TERMS.md) — By downloading, installing, or using MIKO, you accept full responsibility for installation, permission policies, and all actions executed on your system. The Software is provided **"AS IS"** with zero developer liability for system damage, data loss, or misuse.

---

## Versioning & Signed Auto-Updates (`v1.4.3`)

- **What's New in `v1.4.3`**: Live API-key-powered Model Picker dropdown (`list_provider_models` for Gemini, OpenAI, Anthropic, OpenRouter, Ollama, and Custom endpoints) across Setup Wizard, Quick Settings, and Dashboard Settings (filtering out non-chat/TTS/image/embedding models so invalid model-name errors never happen), plus a hard 15-second timeout with latency readout on **Test Connection**.
- **Previously in `v1.4.2`**: Persistent zero-gap WASAPI microphone capture (`VoiceEngine::start_mic_capture`), fast `50ms` wake endpointing (`listen_wake_utterance`) immune to initial-speech floor distortion, expanded phonetic + Levenshtein fuzzy wake matching (`hemic`, `hey mico`, `hey neeko`, `ok myko`), instant two-tone rising wake chime (`587 Hz -> 880 Hz`), conversation idle auto-timeout (`~18s`), and a live startup readiness countdown badge (`Starting 3s -> Warming mic -> Ready`) on the notch pill.
- **Previously in `v1.4.1`**: Cutoff-proof multi-engine open-web research (`search_web` cascading DuckDuckGo GET + dated Google News RSS + Wikipedia API + optional Tavily/Brave/Serper API keys with `deep: true` top-URL page fetching and explicit rate-limit reporting), live local date/time & voice I/O awareness in dynamic context, and 3-tier resilient TTS playback (Microsoft Edge Neural -> WinRT `SpeechSynthesizer` -> offline Windows SAPI `System.Speech` fallback + `%USERPROFILE%\.miko-rust\voice_debug.log` diagnostics).
- **Previously in `v1.4.0`**: Token Usage & Cost Analytics Dashboard (Daily/Weekly/Monthly/All presets, custom date range, Provider/Model filters, pure-SVG stacked bar chart, By-Model/By-Source breakdowns, and RFC-4180 CSV download), Prompt-Cache Prefix Split + SQLite FTS5 Session Search (`messages_fts`/`facts_fts`, BM25 ranking) + Rolling History & Tool Auto-Compaction, Proactive Local Scheduler (`interval`/`daily`/`weekdays`/`weekly`/`once`/`cron` + wake catch-up + MCP execution + voice/drawer delivery), Approval-Gated Auto-Skill Drafting (`>= 4`-step clean workflows queued in `Skills & Playbooks`), and a reorganized 4-group Dashboard sidebar with SVG icons and clickable Overview shortcuts.
- **Previously in `v1.3.1`**: Native offline Windows WinRT OCR clicking (`click_text`, `find_text_on_screen`) with exact/substring/spaceless/truncated matching, calibrated 2-stage `0..1000` vision grounding (`locate_on_screen` with 1:1 high-res zoom crop), pre-click UIA `FromPoint` hit-testing + 250ms post-click frame-diff verification & crosshair debug snapshot, Per-Monitor-V2 DPI-aware Electron UIA (`TreeItem`, `DataItem`, `Document`, `Text`, `Custom`), and hover-settle mouse clicks.
- **Previously in `v1.3.0`**: Warm Persistent UIA Worker, in-process `fetch_webpage`, parallel read-only tool execution (`tokio::task::JoinSet`), SSE token streaming + live Bento Drawer bubble, 5-layer cross-tool permission guardrails & live Dashboard sync, and 111-connector MCP Hub (all 99 Hermes connectors + 11 Local/Desktop essentials + dedicated Gmail, 76 offline SVG brand logos, Streamable HTTP/SSE + custom headers, Paste JSON import, and Gemini schema sanitization).
- **Previously in `v1.2.0`**: Self-Learning Reflection Engine, 4-Layer Conversational Guardrails (`Balanced` / `Strict` / `Minimal`), Right-Side Live Thinking Panel (`Ctrl+Shift+T`), Verified Window Focus Safety, and Instant Task Stop (`stop_task`, mid-task voice/text `"stop"`, 25s PowerShell timeout, and `LoopBreaker`).

- **Bento Companion Drawer & Custom Permission Popups**: Polished rounded drawer with SVG icon controls, plain-English action names, and risk color-coded permission popups.
- **Signed Auto-Updater (`tauri-plugin-updater`)**: Checks `https://miko-assistant.pages.dev/updates/latest.json` on startup (and on demand in the Dashboard or Drawer) using Minisign signature verification before installing updates in passive mode.
- **Release Scripts**:
  - `scripts\bump-version.ps1 -Version X.Y.Z` — bumps SemVer across `package.json`, `Cargo.toml`, `tauri.conf.json`, and `CHANGELOG.md`.
  - `scripts\publish-update-manifest.ps1 -Version X.Y.Z` — copies the signed NSIS installer and writes `updates/latest.json` for Cloudflare Pages deployment.
