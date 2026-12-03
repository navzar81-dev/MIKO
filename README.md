# MIKO — Floating AI Companion & Control Center (Rust · Tauri v2)

[![License](https://img.shields.io/badge/License-Apache--2.0-10b981.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-38bdf8.svg)]()
[![Installer](https://img.shields.io/badge/Installer-5.06%20MB%20NSIS-34d399.svg)](https://miko-assistant.netlify.app)
[![Website](https://img.shields.io/badge/Website-miko--assistant.netlify.app-10b981.svg)](https://miko-assistant.netlify.app)

**Website & Windows Installer:** https://miko-assistant.netlify.app

**MIKO** is an ultra-lightweight (**~5.06 MB** Windows installer), open-source desktop AI companion built natively in **Rust + Tauri v2**. It sits cleanly below your laptop camera notch (or anywhere you drag it on screen) with a glossy 3D Two-Eyes mascot, orbiting state borders, hands-free neural voice, persistent SQLite memory, a **3-tier Permissions Gate with Action Audit Log**, a **Connectors & MCP Hub**, and **Custom Markdown Skills** — all inside a calm **Nordic Slate & Sage** interface.

<p align="center">
  <img src="docs/screenshots/website-hero.png" alt="MIKO Floating Pill Companion Showcase" width="820" />
</p>

---

## Why Rust + Tauri v2?

| Metric | Legacy Electron Build | Native Rust + Tauri v2 |
|---|---|---|
| **Installer Size** | ~353 MB | **5.06 MB** (~70× smaller) |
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
At-a-glance status for your active **AI Brain** (Gemini, OpenAI, Anthropic, Ollama, or custom OpenAI-compatible endpoint), **Security Mode** summary, **Connected MCP Servers**, **Indexed Skills**, and recent **Tool & Permission Activity**.

<p align="center">
  <img src="docs/screenshots/dashboard-overview.png" alt="MIKO Dashboard - Overview" width="820" />
</p>

#### Permissions & Safety + Native Confirmation Gate
Control exactly what MIKO is allowed to do on your machine:
* **Global Approval Modes**:
  * **Smart**: Auto-allows safe read/search tools; prompts on system commands, file writes, app launches, and screen capture.
  * **Ask Always**: Requires explicit confirmation for every tool call.
  * **Autonomous**: Allows all non-blocked tools without prompting.
* **Per-Tool Matrix**: Set every built-in or MCP tool individually to `Allow (Autonomous)`, `Ask Permission`, or `Block`.
* **Allowed Folder Scope**: Whitelist specific directories (comma-separated) for filesystem access.
* **Action Audit Log**: Every tool call is persisted in SQLite with timestamp, arguments summary, outcome, and execution mode (`autonomous`, `user_approved`, `user_denied`, `blocked`).

<p align="center">
  <img src="docs/screenshots/dashboard-permissions.png" alt="MIKO Dashboard - Permissions & Safety" width="820" />
</p>

When a tool is set to `Ask Permission`, MIKO pauses execution and displays a native topmost Windows confirmation dialog showing the exact tool name and arguments:

<p align="center">
  <img src="docs/screenshots/permission-dialog.png" alt="MIKO Native Windows Action Permission Dialog" width="520" />
</p>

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
│       ├── llm.rs           # Multi-provider LLM client (Gemini, OpenAI, Anthropic, Ollama)
│       ├── mcp.rs           # Native Rust MCP client (stdio + HTTP JSON-RPC 2.0)
│       ├── memory.rs        # SQLite conversation history, pinned facts & audit_log
│       ├── skills.rs        # Skill discovery, custom_skills/ CRUD & disable filtering
│       ├── tools.rs         # Built-in PC tools, MCP routing & MessageBoxW permission gate
│       └── voice.rs         # WASAPI mic capture (cpal), Edge Neural TTS & rodio playback
└── ui/
    ├── index.html / app.js / styles.css             # Floating notch pill, drawer & setup wizard
    └── dashboard.html / dashboard.js / dashboard.css # 6-tab Nordic Slate & Sage Dashboard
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
`src-tauri\target\release\bundle\nsis\MIKO_1.0.0_x64-setup.exe`

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl + Space` | Toggle MIKO drawer open / closed |
| `Esc` | Stop MIKO from speaking immediately |
| Hover Pill → `×` | Quick exit |

---

## License & Terms

* **License:** [Apache License, Version 2.0](LICENSE)
* **Terms & Conditions:** [TERMS.md](TERMS.md) — By downloading, installing, or using MIKO, you accept full responsibility for installation, permission policies, and all actions executed on your system. The Software is provided **"AS IS"** with zero developer liability for system damage, data loss, or misuse.
