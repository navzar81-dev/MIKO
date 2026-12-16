# MIKO — Floating AI Companion & Control Center (Rust · Tauri v2) - BEST ALTERNATIVE TO OPEN AI SKYDIVE and FREE. 

[![License](https://img.shields.io/badge/License-Apache--2.0-10b981.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-38bdf8.svg)]()
[![Installer](https://img.shields.io/badge/Installer-v1.6.0%20NSIS-34d399.svg)](https://miko-assistant.pages.dev)
[![Website](https://img.shields.io/badge/Website-miko--assistant.pages.dev-10b981.svg)](https://miko-assistant.pages.dev)

**Website & Windows Installer:** https://miko-assistant.pages.dev

**MIKO** is an ultra-lightweight (**3.71 MB** signed Windows installer), open-source desktop AI companion built natively in **Rust + Tauri v2**. It sits cleanly below your laptop camera notch (or anywhere you drag it on screen) with a glossy 3D Two-Eyes mascot (**12 customizable glossy capsule colorways** via **Dashboard → Appearance** and Quick Settings), orbiting state borders, a **drag-resizable Bento Companion Drawer**, **Gemini Live Real-Time Native Audio Voice Mode** (full-duplex 16 kHz / 24 kHz WebSocket streaming, 8 voices, dynamic Live model discovery, native MIKO tool calling + Permissions Gate, laptop speaker echo guard, and 25s idle auto-disconnect), **Native Windows Hands v2** (smooth drag-and-drop, horizontal scroll, window snapping/tiling & multi-monitor layout, DOM-only browser inspection, event-driven `wait_for_ui` polling, and a physical user-mouse takeover safety guard), **local offline Silero VAD + openWakeWord ONNX with personal `"Hey MIKO"` voice enrollment**, **18-language dynamic neural voice pickers with speed/pitch controls**, **echo-aware voice barge-in while speaking**, **zero-LLM real-time desktop actions & pre-cached neural `"Done."` voice acks (<15ms)**, **SQLite FTS5 memory & session auto-compaction**, a **Token Usage & Cost Analytics Dashboard**, a **Proactive Local Scheduler with Wake Catch-Up**, a **3-tier Permissions Gate with custom OK/Cancel popups and Action Audit Log**, a **111-Connector MCP Hub with 76 offline SVG brand logos**, and **Approval-Gated Auto-Skill Drafting** — all inside a calm **Nordic Slate & Sage** interface.

<p align="center">
  <img src="docs/screenshots/website-hero.png" alt="MIKO Floating Pill Companion Showcase" width="820" />
</p>

---

## Why Rust + Tauri v2?

| Metric | Legacy Electron Build | Native Rust + Tauri v2 (`v1.6.0`) |
|---|---|---|
| **Installer Size** | ~353 MB | **3.71 MB** (~95× smaller) |
| **Runtime** | Bundled Chromium + Python | Native Windows WebView2 + Rust |
| **Startup & RAM** | Heavy multi-process | Instant launch, minimal memory |
| **Security & Control** | Direct tool execution | 5-Layer Cross-Tool Guardrails + 3-Tier Permissions Gate + SQLite Audit Log |

---

## Key Features

### 1. Floating 3D Two-Eyes Mascot, Resizable Drawer & Live Thinking Panel
MIKO lives right below your camera notch (with configurable Y-offset) and communicates its live state through smooth orbiting rim lighting:
* **Idle** — Calm neutral rim with natural blinking
* **Warming Mic** — Compact startup countdown badge (`Starting 3s` → `Warming mic...` → emerald `Ready`)
* **Listening** — Orbiting Sage (`#34d399`) + instant wake flash
* **Thinking** — Orbiting Amber (`#fbbf24`)
* **Acting (Tools)** — Orbiting Warm Coral (`#fb7185`)
* **Speaking** — Orbiting Glacier Sky (`#38bdf8`)

* **Drag-Resizable Bento Drawer (`ui/index.html`)**: Drag the bottom edge, left/right edges, or bottom corners (`360×300` up to `920×820`, double-click a corner to reset to `460×398`). Dimensions persist across restarts in `config.json`.
* **Live Thinking Trace Panel (`Ctrl+Shift+T`)**: Magnetically docked alongside the drawer (and automatically height-synced), showing live `Turn Started`, applied self-learned lessons, model reasoning blocks, API retry status, tool executions, guardrails, and per-turn token metrics with zero latency overhead when closed.

<p align="center">
  <img src="docs/screenshots/drawer-and-thinking.png" alt="MIKO Resizable Bento Drawer & Live Thinking Trace" width="820" />
</p>

### 2. Zero-Gap Hands-Free Voice & Multi-Tier TTS
* **Persistent WASAPI Mic Capture**: Continuous 16kHz ring-buffer capture (`cpal`) eliminates per-utterance mic open/close delays, paired with `50ms` fast wake endpointing, adaptive ambient noise floor calibration, Levenshtein/phonetic wake matching (`"Hey Miko"`, `"Miko Wake Up"`, `"Wake Up Buddy"`), and an instant two-tone chime (`587 Hz -> 880 Hz`).
* **3-Tier Resilient Voice Output (`voice.rs`)**: Microsoft Edge Neural TTS (`msedge-tts` + `rodio`, auto-routing across `en-US`, `hi-IN`, `ar-AE`, `es-ES`, `fr-FR`, `de-DE`, `ja-JP`) → WinRT `SpeechSynthesizer` → guaranteed offline Windows SAPI (`System.Speech`) fallback, with `%USERPROFILE%\.miko-rust\voice_debug.log` diagnostics.
* **Instant Interruption**: Press `Esc`, click **⏹**, or say `"stop"` / `"cancel"` anytime to stop active tasks or speech mid-sentence.

### 3. Live API-Key Model Picker & Resilient LLM Engine (`llm.rs`)
* **Live Model Discovery (`list_provider_models`)**: Dynamically queries **Gemini**, **OpenAI**, **Anthropic**, **OpenRouter**, **Ollama (local)**, or **Custom** endpoints with your API key, filters out incompatible TTS/image/embedding/live models, ranks fast working models first (defaulting Gemini to `gemini-3.5-flash-lite` and marking deprecated `2.5` entries `legacy`), and lets you verify latency via a 15-second bounded **Test Connection**.
* **Smart Retry & Hang Prevention**: Exponential backoff retries (`1.2s` / `2.5s`) on transient `429`/`5xx` overloads and stream timeouts, fail-fast concise errors on permanent `400`/`404` responses, automatic consecutive same-role turn merging (`merge_consecutive_turns`), bounded Gemini 3.x thinking budgets, and a drop-safe `TaskRunningGuard` so MIKO never locks in a permanent thinking state.

### 4. 10-Tab, 4-Group Nordic Slate & Sage Control Center (`960×640`)

Organized cleanly into **Home**, **Automation & Tools**, **Trust & Control**, and **System**:

#### Overview (`Home`)
At-a-glance cards for **App Version**, clickable **AI Brain**, clickable **Tokens Today**, **Security Mode** summary, **Guardrails & Learning**, **MCP Connectors**, **Skills Indexed**, and recent **Tool & Permission Activity** with plain-English labels.

<p align="center">
  <img src="docs/screenshots/dashboard-overview.png" alt="MIKO Dashboard - Overview" width="820" />
</p>

#### Token Usage & Cost Analytics (`Home -> Usage & Cost`)
Track prompt, output, reasoning tokens, and estimated USD cost across chat, vision, reflection, skill drafting, compaction, and scheduled jobs (`token_usage` SQLite table) with **Daily / Weekly / Monthly / All Time** presets, custom date range + Provider/Model filters, an interactive SVG stacked bar chart, By-Model / By-Source breakdowns, and one-click RFC-4180 CSV export.

<p align="center">
  <img src="docs/screenshots/dashboard-usage.png" alt="MIKO Dashboard - Token Usage & Cost Analytics" width="820" />
</p>

#### Memory & History (`Home -> Memory & History`)
Full-text SQLite **FTS5** search (`messages_fts` / `facts_fts` with BM25 ranking), pinned persistent key/value facts, and rolling `session_summaries` auto-compaction (`>= 14` turns or `> 14,000` chars).

#### Connectors & MCP Hub (`Automation & Tools -> Connectors & MCP`)
Extend MIKO with **111 curated MCP connectors** (99 Hermes integrations + 11 Local/Desktop essentials + dedicated Gmail entry) across 8 categories with **76 offline SVG brand logos**, supporting both **`stdio`** and **Streamable HTTP / SSE** JSON-RPC 2.0, custom headers, one-click `No Sign-In` add, and `mcp_config.json` Paste JSON import.

<p align="center">
  <img src="docs/screenshots/dashboard-connectors.png" alt="MIKO Dashboard - 111-Connector MCP Hub" width="820" />
</p>

#### Skills & Playbooks + Approval-Gated Auto-Skill Drafting (`Automation & Tools -> Skills & Playbooks`)
* Browse and toggle skills from `bundled_skills/`, `~/.agents/skills`, and `%USERPROFILE%\.miko-rust\custom_skills\`, or upload/author `.md` skills directly.
* **Auto-Skill Drafting**: Clean multi-step workflows (`>= 4` steps with no errors or denials) are automatically synthesized into `SKILL.md` drafts queued for your explicit **Approve & Save Skill** or **Dismiss** review.

<p align="center">
  <img src="docs/screenshots/dashboard-skills.png" alt="MIKO Dashboard - Skills & Playbooks" width="820" />
</p>

#### Proactive Local Scheduler (`Automation & Tools -> Schedules`)
Create recurring background tasks (`interval`, `daily`, `weekdays`, `weekly`, `once`, or 5-field `cron`) with configurable **Wake Catch-Up** windows, safety-gated tool/MCP execution, and delivery via drawer notification and/or voice readout.

<p align="center">
  <img src="docs/screenshots/dashboard-schedules.png" alt="MIKO Dashboard - Proactive Local Schedules" width="820" />
</p>

#### Permissions & Safety + Custom OK/Cancel Popup (`Trust & Control -> Permissions & Safety`)
Control every built-in and MCP tool with plain-English action labels and risk color-coding (**Bright Green** = Safe / Read-Only, **Amber** = App Control, **Red** = Critical / System-Changing):
* **4 Global Approval Modes**: **Smart (`smart`)**, **Ask Always (`ask_always`)**, **Autonomous (`autonomous`)**, and **Lockdown (`block_all`)**.
* **5-Layer Cross-Tool Guardrails**: Blocking sensitive actions (`open_app_or_url`, `write_file`, `press_hotkey`) enforces across indirect tools too, alongside **Allowed Folder Scope** whitelisting, `Esc` / top-left corner `(0..=2, 0..=2)` global panic stop, and SQLite `audit_log`.

<p align="center">
  <img src="docs/screenshots/dashboard-permissions.png" alt="MIKO Dashboard - Permissions & Safety" width="820" />
</p>

<p align="center">
  <img src="docs/screenshots/permission-dialog.png" alt="MIKO Custom Ask Permission Popup" width="520" />
</p>

#### Learning & Guardrails + Brain, Voice & UI
* **Self-Learning & 4-Layer Conversational Guardrails**: Toggle `Balanced`, `Strict`, or `Minimal` profiles, add custom rules, inspect auto-reflected behavioral lessons, and teach MIKO via 👍/👎 drawer feedback.
* **Brain, Voice & UI**: Configure AI provider presets + live model picker, **Tavily / Brave / Serper** optional search API key (enhancing the 4-tier DuckDuckGo + Google News RSS + Wikipedia cutoff-proof search cascade), neural voice & calibration, wake phrases, notch Y-offset, Dark/Light theme, and signed in-app auto-updates.

### 5. MIKO Hands (Desktop Automation & Cutoff-Proof Web Research)
* **Cutoff-Proof Multi-Engine Web Research (`search_web`, `fetch_webpage`)**: Cascades DuckDuckGo HTML `GET`, dated Google News RSS, Wikipedia Search API, and optional Tavily/Brave/Serper API keys (`deep: true` fetches top direct pages in parallel) so MIKO always checks live sources for 2025+ products, news, and specs.
* **Offline Windows WinRT OCR & 2-Stage Vision Grounding (`click_text`, `find_text_on_screen`, `locate_on_screen`)**: Click visible labeled UI items accurately via Windows OCR or refine unlabeled icons via 1:1 crop vision grounding, verified with UIA `FromPoint` hit-testing and 250ms post-click frame diffs.
* **Continue-In-App Tier 1 & Searchable UIA Tier 2 (`hands.rs`)**: `play_music` (`youtube`, `youtube_music`, `spotify` — reuses active tab or PWA in-place), `word_write_draft` (Word COM `append: true`), browser tab helpers, Warm Persistent Per-Monitor-V2 DPI-aware UIA (`ui_inspect`, `ui_click`), and 25s killable PowerShell (`taskkill /F /T`).

---

## Architecture

```text
miko-rust/
├── bundled_skills/          # Starter SKILL.md playbooks bundled with the installer
├── docs/screenshots/        # 9 verified v1.4.4 UI & dashboard screenshots
├── scripts/
│   ├── bump-version.ps1            # SemVer bumper across package.json, Cargo.toml, tauri.conf.json, CHANGELOG.md
│   └── publish-update-manifest.ps1 # Installer copy + Minisign updates/latest.json generator
├── src-tauri/
│   └── src/
│       ├── main.rs          # Application entrypoint
│       ├── lib.rs           # Tauri v2 setup, tray, global shortcuts, IPC commands, task guard & window sizing
│       ├── config.rs        # Backward-compatible config (LLM, Voice, UI/drawer size, Permissions, MCP, Search)
│       ├── guardrails.rs    # 4-layer safety rules, secret redaction, injection wrapping & truthfulness checks
│       ├── hands.rs         # 3-tier Windows automation (Warm UIA, WinRT OCR, media, Word COM, Win32 input)
│       ├── learning.rs      # Self-learning reflection engine & approval-gated auto-skill drafting
│       ├── llm.rs           # Multi-provider SSE LLM client, live model picker, 503/429 retry backoff & schema sanitizer
│       ├── mcp.rs           # Native Rust MCP Hub client (stdio + Streamable HTTP/SSE JSON-RPC 2.0)
│       ├── memory.rs        # SQLite FTS5 store (messages, facts, session_summaries, lessons, token_usage, jobs, audit_log)
│       ├── scheduler.rs     # Proactive local cron/interval/daily scheduler & wake catch-up evaluator
│       ├── skills.rs        # Skill discovery, custom_skills/ CRUD & disable filtering
│       ├── tools.rs         # Built-in PC tools, cutoff-proof search cascade, 2-stage vision grounding & permissions
│       └── voice.rs         # Persistent zero-gap WASAPI mic capture, phonetic wake matching & 3-tier TTS
└── ui/
    ├── index.html / app.js / styles.css             # Floating pill, resizable drawer, Setup Wizard & quick settings
    ├── dashboard.html / dashboard.js / dashboard.css # 9-tab Nordic Slate & Sage Control Center
    ├── connectors-catalog.js / connector-icons.js   # 111 MCP connector definitions + 76 offline SVG brand logos
    ├── permission.html / permission.js / permission.css # Custom Ask Permission OK/Cancel popup
    └── thinking.html / thinking.js / thinking.css   # Magnetically docked Live Thinking Trace panel
```

### Persistent User Data
All user settings, permissions, MCP configs, SQLite memory, analytics, logs, and custom skills are stored in `%USERPROFILE%\.miko-rust\` and preserved across updates:
* `config.json` — LLM, Voice, UI (`drawer_width`, `drawer_height`, `notch_y_offset`, `theme_mode`), Permissions, Guardrails, Learning, Search, and MCP servers
* `miko_memory.db` — SQLite + FTS5 database (`messages`, `facts`, `session_summaries`, `audit_log`, `lessons`, `token_usage`, `scheduled_jobs`, `skill_drafts`)
* `custom_skills/` — User-created, uploaded, or approved auto-drafted `.md` skill playbooks
* `voice_debug.log` & `last_click_debug.jpg` — Capped local voice TTS diagnostics and post-click vision crosshair snapshot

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

# 3. Run Rust unit tests (56 passed; 0 failed)
cargo test --manifest-path src-tauri\Cargo.toml --offline --release

# 4. Build standalone signed Windows NSIS installer
npx tauri build -- --offline
```

The installer is generated at:
`src-tauri\target\release\bundle\nsis\MIKO_1.5.0_x64-setup.exe`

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

## Versioning & Signed Auto-Updates (`v1.5.0`)

- **Latest (`v1.5.0`)**: Local offline **Silero VAD** (~0.54 ms/frame) + **openWakeWord ONNX** (~3.04 ms/frame) using Windows 11's built-in `onnxruntime.dll` via `ort` (`load-dynamic`, `api-17`) with **Personal `"Hey MIKO"` Voice Enrollment** and `Hybrid` / `Local Offline Only` / `Cloud STT` modes; **18-language dynamic neural voice pickers** (`list_tts_voices`) with localized voice previews, Speech Speed & Voice Pitch sliders, and full voice/language customization across Quick Settings, Setup Wizard, and Dashboard.
- **Previously (`v1.4.0` – `v1.4.6`)**: Zero-delay concurrent wake detection, echo-aware Voice Barge-In while speaking, zero-focus UIA `close_browser_tab` & honest error reporting (`v1.4.6`); Zero-LLM real-time desktop actions & pre-cached neural `"Done."` (`v1.4.5`); Gemini 503/429 retry backoff, ranked Model Picker, endless-thinking loop fixes & drag-resizable Bento Drawer (`v1.4.4`); Live API-key Model Picker (`v1.4.3`); persistent zero-gap WASAPI mic capture (`v1.4.2`); 4-tier cutoff-proof web research & 3-tier resilient TTS (`v1.4.1`); Token Usage Analytics, FTS5 search, Proactive Scheduler & Auto-Skill Drafting (`v1.4.0`). See [CHANGELOG.md](CHANGELOG.md) for the complete history.
- **Signed Auto-Updater (`tauri-plugin-updater`)**: Checks `https://miko-assistant.pages.dev/updates/latest.json` on startup and on demand via Minisign signature verification before installing updates cleanly in passive mode.
