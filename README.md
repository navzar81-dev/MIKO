# MIKO — Floating AI Companion & Control Center (Rust · Tauri v2) - BEST ALTERNATIVE TO OPEN AI SKYDIVE and FREE. 

[![License](https://img.shields.io/badge/License-Apache--2.0-10b981.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-38bdf8.svg)]()
[![Installer](https://img.shields.io/badge/Installer-v1.10.4%20NSIS-34d399.svg)](https://miko-assistant.pages.dev)
[![Website](https://img.shields.io/badge/Website-miko--assistant.pages.dev-10b981.svg)](https://miko-assistant.pages.dev)

**Website & Windows Installer:** https://miko-assistant.pages.dev

**MIKO** is an ultra-lightweight (**4.03 MB** signed Windows installer), open-source desktop AI companion built natively in **Rust + Tauri v2**. It sits cleanly below your laptop camera notch (or anywhere you drag it on screen) with a glossy 3D Two-Eyes mascot (**12 customizable glossy capsule colorways** via **Dashboard → Appearance** and Quick Settings), orbiting state borders, **Animated AR Working Window v2** (Flying Mini-MIKO Bezier arc + comet trail + click ripple, animated corner-bracket reticles, curved SVG arrows, pen/highlighter ink, numbered step badges, MIKO-branded frosted glass cards, **Dynamic Background-Adaptive Contrast**, UIA element anchoring, Working Aura & Guide Spotlight, and **Live Moving Head-Tagging** via OpenCV Zoo's local ONNX **YuNet**), **4 Execution Modes** (`Drive`, `Background` pointerless UIA, `Dry-Run` visual preview, `Guide` explain & draw only), **Fail-Closed Privacy Shield** (Auto-Mask Password Fields + Single-App Private Mode), **Change-Gated ~1 FPS Live Screen Vision inside Gemini Live** (with **Self-Calibrating Echo-Aware Voice Barge-In** & **Immediate Active Memory**), **MIKO Built-In Browser (`browser_task` Visual Set-of-Mark Agent + `LiveLoopGuard`)**, **MIKO Task Command Center** (live multi-task checklists with pulsing/flickering timers & checkmarks), **Workspace Live HTML Preview** (interactive presentations, Three.js 3D, Chart.js/D3), **Smart Skill Discovery + One-Click GitHub Skill Store**, **11-Tab Control Center with Version Control (`v1.0.0`–`v1.10.4`)**, **Native Windows Hands v2** (UIA Control Patterns, `AutomationId`/unlabeled control matching, 5-min Verified Target Cache & window-relative pixel offsets), **OpenRouter Free-First Model Picker**, **local offline Silero VAD + openWakeWord ONNX**, **18-language neural voices**, **SQLite FTS5 memory**, **Token Usage & Cost Analytics**, a **Proactive Local Scheduler**, and a **111-Connector MCP Hub with 76 offline SVG brand logos & One-Click OAuth 2.1 Sign-In (Windows DPAPI local per-user token encryption)** — all inside a calm **Nordic Slate & Sage** interface.

<p align="center">
  <img src="docs/screenshots/website-hero.png" alt="MIKO Floating Pill Companion Showcase" width="820" />
</p>

---

## Why Rust + Tauri v2?

| Metric | Legacy Electron Build | Native Rust + Tauri v2 (`v1.10.4`) |
|---|---|---|
| **Installer Size** | ~353 MB | **4.03 MB** (~88× smaller) |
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

* **Quadrant-Aware Drag-Resizable Bento Drawer (`ui/index.html`, `v1.7.0`)**: Automatically adapts direction and alignment to where you drag MIKO on screen — opening **upward** with flipped chevron and top-edge resize handles (`n`, `nw`, `ne`) when docked in the bottom half, aligning cleanly to screen edges without clipping past the taskbar, and preserving your exact pill anchor on collapse (`360×300` up to `920×820`, double-click a corner to reset to `460×398`).
* **Detachable MIKO Workspace & Safe Markdown Presentation (`ui/workspace.html`, `ui/markdown.js`, `v1.7.0`)**: Pop out any conversation or let long research reports, comparison tables, and code guides auto-open into a dedicated `1060×720` split-pane window featuring live-synced formatted chat, collapsible **Work Steps**, an editorial **Research & Report Canvas** (Rendered/Raw toggle, Copy Formatted, Copy MD, Save `.md` to `Documents\MIKO Reports\`, Open in Microsoft Word, Pin on Top, Auto-Open toggle), clickable source chips, and **2-sentence spoken executive summaries** (`voice::summarize_for_speech`) so MIKO never reads raw Markdown syntax aloud.
* **Live Thinking Trace Panel (`Ctrl+Shift+T`)**: Magnetically docked alongside the drawer (and automatically height-synced), showing live `Turn Started`, applied self-learned lessons, model reasoning blocks, API retry status, tool executions, guardrails, and per-turn token metrics with zero latency overhead when closed.

<p align="center">
  <img src="docs/screenshots/drawer-and-thinking.png" alt="MIKO Resizable Bento Drawer, Task Command Center & Live Thinking Trace" width="820" />
</p>

* **MIKO Task Command Center (`tasks.rs`, `ui/task-panel.js`, `v1.10.0`)**: Tracks both explicit multi-task checklists (`update_task_list`) and live tool steps across **MIKO Workspace** and the **Bento Drawer** — showing **pulsing/flickering live elapsed timers (`MM:SS`)** for running tasks, **green checkmarks with locked durations** for completed tasks, queued indicators, progress bar, and **Stop / Dismiss** controls.
* **Workspace Live HTML Preview (`preview.rs`, `publish_html_preview`, `v1.9.8`)**: Renders interactive HTML5 slide decks, Three.js 3D scenes, and Chart.js/D3 dashboards inside Workspace Canvas via a sandboxed `127.0.0.1` loopback server with **Live Preview / Notes / HTML** tabs, **Fullscreen** (MIKO Browser), and **Save `.html`**.

<p align="center">
  <img src="docs/screenshots/workspace-task-canvas.png" alt="MIKO Workspace with Task Command Center and Report Canvas" width="820" />
</p>

<p align="center">
  <img src="docs/screenshots/workspace-html-preview.png" alt="MIKO Workspace Live HTML Presentation Preview" width="820" />
</p>

### 2. Gemini Live Real-Time Voice, Local Offline Wake & 18-Language Neural TTS
* **Gemini Live Real-Time Native Audio (`gemini_live.rs`, `v1.6.0`)**: Opt-in full-duplex `BidiGenerateContent` WebSocket streaming (`16 kHz` mic PCM ↔ `24 kHz` gapless `rodio` speaker PCM) with dynamic Live model discovery (`gemini-3.1-flash-live-preview`), 8 expressive voices (`Aoede`, `Kore`, `Puck`, `Charon`, `Fenrir`, `Leda`, `Orus`, `Zephyr`), optional separate Live API key, native server-side interruption, Laptop Speaker Echo Guard (RMS + Silero VAD), full MIKO tool calling gated by Dashboard Permissions, 25s idle auto-disconnect (`$0` idle audio tokens), and seamless fallback to Standard Voice when offline.
* **Local Offline Silero VAD + openWakeWord ONNX (`vad_wake.rs`, `v1.5.0`)**: Runs Silero VAD (`~0.54 ms/frame`) and openWakeWord (`~3.04 ms/frame`) via `ort` (`load-dynamic`, `api-17`) using Windows 11's built-in `onnxruntime.dll`, with **Personal `"Hey MIKO"` Voice Enrollment**, `Hybrid` / `Local Offline Only` / `Cloud STT` modes, persistent zero-gap WASAPI mic capture (`cpal`), and an instant two-tone chime (`587 Hz -> 880 Hz`).
* **18-Language Dynamic Neural TTS & Voice Barge-In (`voice.rs`)**: Dynamic Microsoft Edge Neural voice discovery (`list_tts_voices`) across **18 locales** with localized previews, Speech Speed & Voice Pitch sliders, pre-cached neural `"Done."` acks (`<15ms`), WinRT `SpeechSynthesizer` → Windows SAPI offline fallback, and echo-aware Voice Interrupt while speaking (`Esc`, **⏹**, or speaking over MIKO).

### 3. Live API-Key Model Picker & Resilient LLM Engine (`llm.rs`)
* **Live Model Discovery (`list_provider_models`)**: Dynamically queries **Gemini**, **OpenAI**, **Anthropic**, **OpenRouter**, **Ollama (local)**, or **Custom** endpoints with your API key, filters out incompatible TTS/image/embedding/live models, ranks fast working models first (defaulting Gemini to `gemini-3.5-flash-lite` and marking deprecated `2.5` entries `legacy`), and lets you verify latency via a 15-second bounded **Test Connection**.
* **Smart Retry & Hang Prevention**: Exponential backoff retries (`1.2s` / `2.5s`) on transient `429`/`5xx` overloads and stream timeouts, fail-fast concise errors on permanent `400`/`404` responses, automatic consecutive same-role turn merging (`merge_consecutive_turns`), bounded Gemini 3.x thinking budgets, and a drop-safe `TaskRunningGuard` so MIKO never locks in a permanent thinking state.

### 4. 11-Tab, 4-Group Nordic Slate & Sage Control Center (`960×640`)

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

#### Skills & Playbooks + GitHub Skill Store (`Automation & Tools -> Skills & Playbooks`)
* **Smart Skill Discovery (`search_skills`)**: Automatically surfaces query-relevant skills into context and searches across `bundled_skills/`, `~/.agents/skills`, and `%USERPROFILE%\.miko-rust\custom_skills\`.
* **One-Click GitHub Skill Store (`v1.9.8`)**: Paste any GitHub repo or `SKILL.md` URL — or install from 8 curated design/presentation/Three.js/chart skills (`frontend-slides`, `frontend-design`, `threejs-scenes`, `threejs-animation`, `web-artifacts-builder`, `canvas-design`, `algorithmic-art`, `pptx`) — with automatic prompt-injection, shell-exfiltration, and secret scanning before activation.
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

#### Learning & Guardrails, Brain/Voice/AI, Appearance & Version Control (`System`)
* **Self-Learning & 4-Layer Conversational Guardrails**: Toggle `Balanced`, `Strict`, or `Minimal` profiles, add custom rules, inspect auto-reflected behavioral lessons, and teach MIKO via 👍/👎 drawer feedback.
* **Brain, Voice & AI (`System -> Brain, Voice & UI`, `v1.9.3`)**: Clean 4-subtab settings (**1. AI Brain**, **2. Voice & Audio**, **3. Wake & Mic**, **4. Search & Display**) with a live status ribbon, auto-save, **Gemini Live vs. Standard Voice** mode cards, **Tavily / Brave / Serper** search keys, **18-language Neural Voice + Speed/Pitch**, and **Local Offline Silero VAD + openWakeWord ONNX** + `"Hey MIKO"` enrollment.

<p align="center">
  <img src="docs/screenshots/dashboard-brain-voice.png" alt="MIKO Dashboard - Brain, Voice & AI Sub-Tabs" width="820" />
</p>

* **Appearance (`System -> Appearance`, `v1.5.1`)**: Choose from **12 glossy 3D capsule colorways** (`Obsidian Slate`, `Midnight Sapphire`, `Emerald Forest`, `Arctic Pearl`, `Champagne Titanium`, `Cosmic Amethyst`, `Sunset Coral`, `Copper Ember`, `Ocean Teal`, `Sakura Quartz`, `Cyber Indigo`, `Sage Ceramic`) with interactive 5-state live previews, high-contrast active eyes on light shells, instant one-click apply (synced with Quick Settings), Dark/Light theme, Notch Y-Offset, and Reset Drawer Size.

<p align="center">
  <img src="docs/screenshots/dashboard-appearance.png" alt="MIKO Dashboard - 12 Glossy 3D Capsule Colorways" width="820" />
</p>

* **Version Control (`System -> Version Control`, `v1.9.9`)**: Complete searchable release history from **`v1.0.0` through `v1.10.0`** parsed directly from [CHANGELOG.md](CHANGELOG.md), with expandable summaries, **Check for Updates**, **GitHub Tags**, and one-click **Download / Rollback** installer buttons.

<p align="center">
  <img src="docs/screenshots/dashboard-version-control.png" alt="MIKO Dashboard - Version Control & Release History" width="820" />
</p>

### 5. MIKO Hands v2 & Visual Set-of-Mark Built-In Browser
* **MIKO Built-In Browser & Visual Set-of-Mark Subagent (`browser.rs`, `browser_agent.rs`, `v1.9.6`–`v1.9.8`)**: Isolated WebView2 browser (`~/.miko-rust/browser_profile`) with native `ICoreWebView2::ExecuteScript`, `elementFromPoint` occlusion filtering, innermost-leaf clicking, bidi mark stripping, `(in: ...)` section context, Set-of-Mark `[N]` numbered visual overlays, dedicated `browser_task` subagent, `LiveLoopGuard` in Gemini Live, and payment safety pauses.
* **Zero-LLM Real-Time Fast-Path & Native Windows Hands v2 (`hands.rs`, `v1.4.5` – `v1.5.2`)**: Executes media/volume, vertical & **horizontal scroll**, zero-focus UIA browser tab switch/close, **window snapping/tiling/maximize/minimize/center** (`manage_window`), **multi-monitor layout** (`list_displays`), smooth **drag-and-drop** (`mouse_drag`), **DOM-only browser inspection** (`ui_inspect` with `dom_only=true` targeting `RootWebArea`), and **event-driven UI polling** (`wait_for_ui`) — protected by a **Physical User-Mouse Takeover Guard** that immediately releases held buttons and yields control if you move your mouse.
* **Cutoff-Proof Multi-Engine Web Research (`search_web`, `fetch_webpage`)**: Cascades DuckDuckGo HTML `GET`, dated Google News RSS, Wikipedia Search API, and optional Tavily/Brave/Serper API keys (`deep: true` fetches top direct pages in parallel) so MIKO always checks live sources for 2025+ products, news, and specs.
* **Offline Windows WinRT OCR & 2-Stage Vision Grounding (`click_text`, `find_text_on_screen`, `locate_on_screen`)**: Click visible labeled UI items accurately via Windows OCR or refine unlabeled icons via 1:1 crop vision grounding, verified with UIA `FromPoint` hit-testing and post-click frame diffs.
* **Continue-In-App Tier 1 & Searchable UIA Tier 2 (`hands.rs`)**: `play_music` (`youtube`, `youtube_music`, `spotify` — reuses active tab or PWA in-place), `word_write_draft` (Word COM `append: true`), Warm Persistent Per-Monitor-V2 DPI-aware UIA (`ui_inspect`, `ui_click`), and 25s killable PowerShell (`taskkill /F /T`).

---

## Architecture

```text
miko-rust/
├── bundled_skills/          # Starter SKILL.md playbooks bundled with the installer
├── docs/screenshots/        # 14 verified v1.10.0 UI, Workspace & Dashboard screenshots
├── scripts/
│   ├── bump-version.ps1            # SemVer bumper across package.json, Cargo.toml, tauri.conf.json, CHANGELOG.md
│   ├── publish-update-manifest.ps1 # Installer copy + Minisign updates/latest.json generator
│   └── test-markdown.mjs           # Unit tests for ui/markdown.js XSS & link sanitization
├── src-tauri/
│   └── src/
│       ├── main.rs          # Application entrypoint
│       ├── browser.rs       # Isolated WebView2 browser, native ExecuteScript & Set-of-Mark DOM snapshots
│       ├── browser_agent.rs # Dedicated visual Set-of-Mark browser_task subagent w/ stall & loop guards
│       ├── config.rs        # Backward-compatible config (LLM, Voice/Live, UI/pill_theme, Permissions, MCP, Search)
│       ├── gemini_live.rs   # Native Rust Gemini Live BidiGenerateContent 16kHz/24kHz audio + LiveLoopGuard
│       ├── guardrails.rs    # 4-layer safety rules, secret redaction, injection wrapping & truthfulness checks
│       ├── hands.rs         # Native Windows Hands v2 (Warm UIA/DOM, WinRT OCR, drag, snap, displays, takeover guard)
│       ├── learning.rs      # Self-learning reflection engine & approval-gated auto-skill drafting
│       ├── lib.rs           # Tauri v2 setup, tray, global shortcuts, IPC commands, task guard & version history
│       ├── llm.rs           # Multi-provider SSE LLM client, live model picker, 503/429 retry backoff & schema sanitizer
│       ├── mcp.rs           # Native Rust MCP Hub client (stdio + Streamable HTTP/SSE JSON-RPC 2.0)
│       ├── memory.rs        # SQLite FTS5 store (messages, facts, session_summaries, lessons, token_usage, jobs, audit_log)
│       ├── overlay.rs       # Transparent 60 FPS AR Screen Overlay + local ONNX YuNet face tracking
│       ├── preview.rs       # Loopback 127.0.0.1 HTTP server for Workspace Live HTML Preview
│       ├── scheduler.rs     # Proactive local cron/interval/daily scheduler & wake catch-up evaluator
│       ├── skills.rs        # Smart skill search, GitHub SKILL.md installer w/ safety scan, custom_skills/ CRUD
│       ├── tasks.rs         # Multi-task checklist & live step timer tracker (Task Command Center)
│       ├── tools.rs         # Built-in PC tools, cutoff-proof search cascade, 2-stage vision grounding & permissions
│       ├── vad_wake.rs      # Local offline Silero VAD + openWakeWord ONNX via ort (load-dynamic, api-17)
│       └── voice.rs         # Persistent zero-gap WASAPI mic capture, 18-language TTS, barge-in & phonetic wake
└── ui/
    ├── index.html / app.js / styles.css             # Floating 12-shade pill, quadrant-aware drawer, Task Command Center & Setup Wizard
    ├── workspace.html / workspace.js / workspace.css # Detachable split-pane MIKO Workspace, Task Command Center & Live HTML Preview
    ├── task-panel.js                                # Shared live Task Command Center component (Workspace & Drawer)
    ├── markdown.js / markdown.css                   # Shared zero-dependency HTML-escaped Markdown & source chip renderer
    ├── dashboard.html / dashboard.js / dashboard.css # 11-tab Nordic Slate & Sage Control Center (incl. GitHub Skill Store & Version Control)
    ├── connectors-catalog.js / connector-icons.js   # 111 MCP connector definitions + 76 offline SVG brand logos
    ├── hud.html / hud.js / hud.css                  # Draggable Live AR Status Dock
    ├── overlay.html / overlay.js / overlay.css      # 60 FPS click-through AR screen overlay
    ├── permission.html / permission.js / permission.css # Custom Ask Permission OK/Cancel popup
    └── thinking.html / thinking.js / thinking.css   # Magnetically docked Live Thinking Trace panel
```

### Persistent User Data
All user settings, permissions, MCP configs, SQLite memory, analytics, logs, and custom skills are stored in `%USERPROFILE%\.miko-rust\` and preserved across updates:
* `config.json` — LLM, Voice (incl. Gemini Live & Local ONNX settings), UI (`pill_theme`, `drawer_width`, `drawer_height`, `notch_y_offset`, `theme_mode`), Permissions, Guardrails, Learning, Search, and MCP servers
* `miko_memory.db` — SQLite + FTS5 database (`messages`, `facts`, `session_summaries`, `audit_log`, `lessons`, `token_usage`, `scheduled_jobs`, `skill_drafts`)
* `models/` — Optional local ONNX voice pack (`silero_vad.onnx`, `melspectrogram.onnx`, `embedding_model.onnx`, personal wake templates)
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

# 3. Run Rust unit tests (119 passed; 0 failed)
cargo test --manifest-path src-tauri\Cargo.toml --offline

# 4. Build standalone signed Windows NSIS installer
npm run build
```

The installer is generated at:
`src-tauri\target\release\bundle\nsis\MIKO_1.10.4_x64-setup.exe`

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl + Space` | Toggle MIKO drawer open / closed |
| `Ctrl + Shift + T` | Toggle right-side Live Thinking Trace panel |
| `Esc` | Stop active task, PowerShell, speech, or clear live AR screen overlay |
| Hover Pill → `×` | Quick exit |

---

## License & Terms

* **License:** [Apache License, Version 2.0](LICENSE)
* **Terms & Conditions:** [TERMS.md](TERMS.md) — By downloading, installing, or using MIKO, you accept full responsibility for installation, permission policies, and all actions executed on your system. The Software is provided **"AS IS"** with zero developer liability for system damage, data loss, or misuse.

---

## Versioning & Signed Auto-Updates (`v1.10.4`)

- **Latest (`v1.10.4`)**: **Self-Calibrating Echo-Aware Gemini Live Barge-In, Immediate Active Memory, Repeat-Action Verified Target Cache & Gemini-First Vision Grounding (`gemini_live.rs`, `hands.rs`, `tools.rs`, `lib.rs`)**: Restores instant mid-sentence voice interruption in Gemini Live via self-calibrating mic-side acoustic echo floor (`LiveBargeInDetector`) + stale old-turn audio suppression (`EchoGate`); seeds every Gemini Live connect/reconnect with the last 12 turns + last 8 executed desktop actions (`build_immediate_active_memory`) and flushes partial transcripts on interrupt/`goAway`; adds filler-word field alias stripping, a 5-minute per-window **Verified Target Cache**, stricter OCR prefix-typo guards, `< 0.5%` dead-click UIA escalation, and minimized-window restore before maximize; and routes Tier 3 vision grounding through Gemini 2.5 Flash whenever a Gemini/Live key is configured.
- **`v1.10.3`**: **Dynamic Background-Adaptive Overlay Contrast, OpenRouter Free-First Picker & Unlabeled Windows UIA Control Patterns (`overlay.rs`, `ui/overlay.*`, `llm.rs`, `hands.rs`, `tools.rs`, `ui/dashboard.js`, `ui/app.js`)**: Samples screen background WCAG relative luminance so overlay pills/cards/head tags automatically switch between Dark Slate and Frosted Pearl and bare text adapts to >= 7:1 contrast (with frosted scrims on busy photos/videos); scans OpenRouter's full catalog without cutoff to group **Free Models** (`openrouter/free` #1, `[FREE]`) above **Paid / Billed Models** alongside an always-visible direct paste box with URL cleanup; and upgrades Windows UIA to match CamelCase `AutomationId` (`id:...`), `HelpText`, media/thumbnail synonyms, and unlabeled controls across the full `Invoke`/`Select`/`Toggle`/`ExpandCollapse` pattern chain, plus exact window-relative `offset_x`/`offset_y`/`rel_x`/`rel_y` clicking and window-scoped Tier 3 vision grounding.
- **`v1.10.2`**: **One-Click OAuth 2.1 MCP Sign-In with Windows DPAPI Encryption & Gemini Schema Hardening (`mcp_oauth.rs`, `mcp.rs`, `config.rs`, `llm.rs`, `lib.rs`, `ui/dashboard.*`)**: Adds native RFC 9728 / RFC 8414 / RFC 7591 / RFC 7636 PKCE `S256` browser sign-in with local `127.0.0.1` loopback callback for remote MCP connectors (Canva, Notion, Linear, Miro, Figma, and custom HTTP MCP servers), encrypts all OAuth tokens locally via Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`), auto-refreshes expired tokens on `401`, adds `1-Click Sign In` / `Sign Out` / `Reconnect` UI in **Dashboard → Connectors & MCP**, and hardens `sanitize_gemini_schema` to strip empty string `const`/`enum` values from rich MCP tool schemas (e.g., Canva's `edit-design`).
- **`v1.10.1`**: **MIKO Visual Studio & Specialist Preview Generator (`bundled_skills/visual-studio/SKILL.md`, `tools.rs`, `llm.rs`, `preview.rs`, `skills.rs`)**: Adds the bundled **Visual Studio** dark-glass design skill and dedicated `create_visual_preview` tool (8,192-token specialist HTML generator) that offloads interactive charts, KPI dashboards, and presentations from Gemini Live to your main Brain model.
- **`v1.10.0`**: **MIKO Task Command Center (`tasks.rs`, `tools.rs`, `ui/task-panel.js`, `ui/workspace.*`, `ui/index.html/app.js/styles.css`)**: Adds a live collapsible multi-task checklist across both **MIKO Workspace** and the **Bento Drawer**, supporting explicit multi-task plans (`update_task_list`) and automatic tool-step tracking with pulsing/flickering live elapsed timers (`MM:SS`), green checkmarks with locked durations, progress bar, and Stop/Dismiss controls.
- **`v1.9.9`**: **Dashboard Version Control & Scheduled-Job Canvas Fix (`lib.rs`, `ui/dashboard.*`)**: Adds **System → Version Control** (searchable 30-release history from `v1.0.0` with one-click Download / Rollback installers) and passes the live `AppHandle` into scheduled jobs so reports publish directly to Workspace Canvas.
- **`v1.9.8`**: **Visual Set-of-Mark Browser Agent, GitHub Skill Store & Workspace Live HTML Preview (`browser.rs`, `browser_agent.rs`, `gemini_live.rs`, `skills.rs`, `preview.rs`, `ui/dashboard.*`, `ui/workspace.*`)**: Adds `browser_task` Set-of-Mark `[N]` visual overlay agent with `elementFromPoint` occlusion filtering, innermost-leaf clicking, bidi stripping, and `LiveLoopGuard`; `search_skills` + one-click GitHub Skill Store with safety scanning; and `publish_html_preview` via a `127.0.0.1` loopback server for interactive HTML presentations, Three.js 3D, and Chart.js/D3 dashboards.
- **`v1.9.7`**: **Native WebView2 `ExecuteScript` Bridge & `@ref` DOM Snapshots (`browser.rs`, `tools.rs`)**: Replaces the 4 KB `document.title` bridge with `ICoreWebView2::ExecuteScript` (`webview2-com`), adds `@1..@90` React widget `@ref`s with `Visible Headers/Months`, and guards bare day-number vision clicks.
- **`v1.9.6`**: **MIKO Built-In Browser & Canvas-First Workflow (`browser.rs`, `tools.rs`, `hands.rs`)**: Adds the isolated WebView2 browser (`~/.miko-rust/browser_profile`), `publish_to_canvas`, window-scoped OCR, and `unminimize()` window restoration.
- **`v1.9.5`**: **Security, Concurrency & Audit Hardening (`lib.rs`, `tools.rs`, `mcp.rs`, `config.rs`, `scripts/test-markdown.mjs`)**: Hardens `open_external_url` via `rundll32.exe`, adds redirect-hop SSRF validation, serializes `save_config`, caps `read_file` at 64 KB, parallelizes `McpManager::reload`, and achieves 0 compiler warnings.
- **`v1.9.4`**: **Floating, Draggable Live AR Status Dock + Gemini Live Half-Duplex Echo Guard + Pixel-Exact Grounded Live Vision & 3-Tier Drive Mode** (`ui/hud.html/css/js`, `overlay.rs`, `gemini_live.rs`, `hands.rs`, `tools.rs`, `voice.rs`, `lib.rs`, `config.rs`): Moves the Live AR Status Dock into a dedicated frameless floating `"hud"` window defaulting to **Bottom-Center** (draggable anywhere with persisted coordinates, double-click reset, 12-colorway sync, one-click `×` dismiss); eliminates Gemini Live voice breakup via half-duplex `EchoGate` + 750ms echo-tail flush + 120ms `AudioJitterBuffer` + passive Live Vision + wake/standby noise filters; upgrades Live Vision to **1280px / q=76** and `draw_on_screen` with pixel auto-normalization + `anchor_text`/`anchor_element`/`anchor_visual` grounding; and upgrades Drive Mode with whole-word OCR + automatic **3-tier verified click cascade** (OCR → UIA → 2-stage zoom vision), atomic **`type_into_field`**, top-strip browser tab filtering, and `AttachThreadInput` window focus.
- **`v1.9.3`**: **Redesigned Brain, Voice & AI Dashboard Screen (Clean Sub-Tabs)** (`ui/dashboard.html`, `ui/dashboard.css`, `ui/dashboard.js`): Organizes settings into **4 focused sub-tabs** (`1. AI Brain`, `2. Voice & Audio`, `3. Wake & Mic`, `4. Search & Display`) with a live status ribbon + instant auto-save, dynamic 2-card Gemini Live vs Standard Voice switcher, clean single-line slider headers, quiet `✓ Local Models Ready` badge, and collapsed Advanced drawers.
- **`v1.9.2`**: **Continuous Voice Listening Stability Hotfix** (`gemini_live.rs`, `hands.rs`, `tools.rs`): Decouples `abort_actions` from exiting Gemini Live so interrupting speech or yielding a click never turns off continuous listening; scopes physical mouse takeover strictly to active 2.5s pointer bursts (`mouse_click`, `mouse_drag`, `click_text` — never `type_text` or `press_hotkey`); and resets AI cursor tracking on each new spoken turn.
- **`v1.9.1`**: **Hotfix for Dashboard Interactivity & Gemini Live Vision Schema** (`ui/dashboard.js`, `gemini_live.rs`, `overlay.rs`): Fixes duplicate `lvEl` JS declaration in `dashboard.js`, switches Gemini Live Vision frames to `realtimeInput.video` (preventing `gemini-3.1-flash-live-preview` close code `1007` mid-reply), adds WebSocket close diagnostics, and auto-hides the AR overlay when inactive.
- **`v1.9.0`**: **Animated AR Working Window v2, 4 Execution Modes, Privacy Shield, Live Vision & Per-App Notes** (`overlay.rs`, `ui/overlay.html/css/js`, `hands.rs`, `tools.rs`, `gemini_live.rs`, `config.rs`, `lib.rs`, `ui/index.html/styles.css/app.js`, `ui/dashboard.html/css/js`): 60 FPS Flying Mini-MIKO quadratic Bezier arc + comet trail + click ripple, animated corner-bracket reticles, curved SVG arrows, pen/highlighter ink, numbered step badges, MIKO-branded frosted glass cards, 3 Hz UIA element-anchored tracking, Working Aura & Guide Spotlight, and 12-colorway palette sync; **4 Execution Modes** (`Drive`, `Background` pointerless UIA, `Dry-Run` visual preview, `Guide` explain & draw only) switchable from the Drawer, Dashboard, or voice; **Fail-Closed Privacy Shield** (Auto-Mask Password Fields + Single-App Private Mode with local `🔒 Password hidden from AI` badges); **Change-Gated ~1 FPS Live Screen Vision** inside Gemini Live; **Per-App Notes** (active-app only, never overrides safety); **Semantic Risk Floor** (`Send`/`Delete`/`Pay` & messaging newline guard); **Double-Esc** emergency clear; and stateful 15s instant repeat commands (`"again"`, `"a little more"`).
- **`v1.8.0`**: **Live AR Screen Overlay & Real-Time Moving Head-Tagging** (`overlay.rs`, `ui/overlay.html/css/js`, `tauri.conf.json`, `capabilities/default.json`, `tools.rs`, `lib.rs`): Adds a transparent, frameless, always-on-top, 100% click-through full-screen Tauri v2 `"overlay"` window (`setIgnoreCursorEvents(true)`) so MIKO can draw and write over ANY open window (Camera app, Zoom, Teams, browser, or desktop) without stealing focus or blocking clicks (`draw_on_screen` for floating badges, text, arrows, boxes, circles; `clear_screen_overlay` via tool, `Esc`, or zero-LLM voice commands). Powered by OpenCV Zoo's Apache-2.0 **YuNet** ONNX face detector (`face_detection_yunet_2023mar.onnx`, ~227 KB auto-downloaded on first use, running 100% locally via `ort` + Windows 11's `onnxruntime.dll`), `track_faces_on_screen` tracks moving faces in real time (~12 FPS capture + IoU/centroid matching + EMA smoothing + 60 FPS frontend interpolation) to float crisp glowing name tags directly above people's heads.
- **`v1.7.1`**: **Always-On Auto-Listening, Smart Folder Opening & Ultra-Simple Permissions** (`gemini_live.rs`, `voice.rs`, `tools.rs`, `lib.rs`, `dashboard.html/css/js`, `permission.html/js`): Conversation mode stays continuously listening (zero-cost local standby + automatic Gemini Live reconnect on speech, zero silence auto-exit in Standard Voice) until you say `"stop listening"` / `"go to sleep"` / `"mic off"` or click the mic off; `open_app_or_url` auto-locates Windows user folders + zero-LLM `"open folder <name>"` fast-path; redesigned **Permissions & Safety** into **3 One-Click Trust Presets** + **5 plain-English categories** with instant auto-save & automatic `Smart` mode switching (with per-tool rules tucked into `Advanced`); plain-English approval popups (`Click "Software Projects"`, `Create a Folder`) with one-click **Always Allow** and live per-call permission checks in active Gemini Live sessions.
- **`v1.7.0`**: **Detachable MIKO Workspace Window, Safe Markdown Presentation & Quadrant-Aware Smart Drawer** (`workspace.html/css/js`, `markdown.js/css`, `lib.rs`, `voice.rs`, `config.rs`): Dedicated `1060×720` split-pane Workspace with live-synced formatted chat, collapsible Work Steps, and editorial Research & Report Canvas (Rendered/Raw toggle, Copy Formatted, Copy MD, Save `.md` to `Documents\MIKO Reports\`, Open in Word, Pin on Top, Auto-Open Reports); zero-dependency HTML-escaped Markdown renderer with scrollable comparison tables, code blocks with Copy, and clickable source chips; Anti-Slop presentation prompt rules + 2-sentence spoken executive summaries (`summarize_for_speech`); and quadrant-aware drawer positioning that auto-opens upward with top resize handles (`n`, `nw`, `ne`) when docked in the bottom half.
- **`v1.6.0`**: **Gemini Live Real-Time Native Audio Voice Mode** (`gemini_live.rs` via `tungstenite` + `rustls` + `webpki-roots`): full-duplex `BidiGenerateContent` `16 kHz` / `24 kHz` audio streaming, dynamic Live model discovery (`gemini-3.1-flash-live-preview`), 8 expressive voices (`Aoede`..`Zephyr`), optional separate Live Gemini API key, native MIKO tool calling + Permissions Gate, instant server-side barge-in flush, Laptop Speaker Echo Guard (RMS + Silero VAD), 25s idle auto-disconnect (`$0` idle tokens), **Test Live Connection**, and seamless Standard Voice fallback.
- **`v1.5.2`**: **Native Windows Hands v2** (`hands.rs`, `tools.rs`): smooth `mouse_drag`, horizontal `mouse_scroll`, `manage_window` (maximize/minimize/restore/snap/quadrant/center/move_resize) & multi-monitor `list_displays`, DOM-only browser `ui_inspect` (`RootWebArea` + `[Scrollable]` regions), event-driven `wait_for_ui` polling, zero-LLM fast-paths for horizontal scroll & window snapping, and a **Physical User-Mouse Takeover Guard**.
- **`v1.5.1`**: **12 Glossy 3D Capsule Colorways** (`UIConfig.pill_theme`) and a dedicated **Dashboard → System → Appearance** tab with interactive 5-state live previews, high-contrast eyes for light ceramic/pearl/titanium/sakura shells, instant one-click apply, and a synced Quick Settings **Capsule Shade** selector.
- **`v1.5.0`**: Local offline **Silero VAD** (~0.54 ms/frame) + **openWakeWord ONNX** (~3.04 ms/frame) via `ort` (`load-dynamic`, `api-17`) with **Personal `"Hey MIKO"` Voice Enrollment**, `Hybrid` / `Local Offline Only` / `Cloud STT` modes, and **18-language dynamic neural voice pickers** (`list_tts_voices`) with Speech Speed & Voice Pitch controls.
- **Previously (`v1.4.0` – `v1.4.6`)**: Zero-delay concurrent wake detection, echo-aware Voice Barge-In while speaking, zero-focus UIA `close_browser_tab` & honest error reporting (`v1.4.6`); Zero-LLM real-time desktop actions & pre-cached neural `"Done."` (`v1.4.5`); Gemini 503/429 retry backoff, ranked Model Picker, endless-thinking loop fixes & drag-resizable Bento Drawer (`v1.4.4`); Live API-key Model Picker (`v1.4.3`); persistent zero-gap WASAPI mic capture (`v1.4.2`); 4-tier cutoff-proof web research & 3-tier resilient TTS (`v1.4.1`); Token Usage Analytics, FTS5 search, Proactive Scheduler & Auto-Skill Drafting (`v1.4.0`). See [CHANGELOG.md](CHANGELOG.md) for the complete history.
- **Signed Auto-Updater (`tauri-plugin-updater`)**: Checks `https://miko-assistant.pages.dev/updates/latest.json` on startup and on demand via Minisign signature verification before installing updates cleanly in passive mode.
