# Changelog

All notable changes to **MIKO** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.10.2] - 2026-12-22

### Added
- **One-Click OAuth 2.1 Sign-In for MCP Connectors with Local Windows DPAPI Token Encryption (`mcp_oauth.rs`, `mcp.rs`, `config.rs`, `lib.rs`, `ui/dashboard.*`)**: Added a zero-dependency native Rust MCP OAuth 2.1 + PKCE (`S256`) + Dynamic Client Registration (DCR) engine that unlocks 1-click browser **`Sign In`** directly on remote HTTP connector cards (**Canva**, Notion, Linear, Miro, Figma, Stripe, Cloudflare, Netlify, Vercel, Supabase, and any OAuth-enabled custom MCP server), with automatic background token refresh on expiry or HTTP `401`, automatic fallback to the API-key form for non-OAuth servers, **`Sign Out` / `Reconnect`** controls, and **Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`)** per-user token encryption before writing `config.json` (100% local PC ↔ service with zero middleman server).
- **Gemini MCP Tool Schema Hardening (`llm.rs`)**: Updated `sanitize_gemini_schema` to strip empty `""` strings from `const`/`enum` definitions (fixing Gemini `HTTP 400 enum[0]: cannot be empty` on Canva's `edit-design` schema), collapse duplicate `anyOf` branches, and scope numeric constraints (`minItems`/`minLength`/`minimum`) strictly to matching JSON Schema types across both Standard Gemini and Gemini Live.

## [1.10.1] - 2026-12-21

### Added
- **MIKO Visual Studio & Specialist Preview Generator (`bundled_skills/visual-studio/SKILL.md`, `tools.rs`, `llm.rs`, `preview.rs`, `skills.rs`, `config.rs`, `lib.rs`, `ui/dashboard.js`)**: Added the bundled **Visual Studio** dark-glass design skill and dedicated `create_visual_preview` tool (8,192-token `complete_visual_html_with_usage` + `extract_html_document`) that offloads chart, KPI dashboard, and interactive presentation generation from Gemini Live to your main Brain model with true rounded gradient bars (CSS/SVG or Chart.js `borderRadius: 12`, replacing Plotly for dashboards) and boosted `visual-studio` ranking in `search_skills`.

## [1.10.0] - 2026-12-21

### Added
- **MIKO Task Command Center (`tasks.rs`, `tools.rs`, `config.rs`, `lib.rs`, `ui/task-panel.js`, `ui/workspace.*`, `ui/index.html`, `ui/app.js`, `ui/styles.css`)**: Added a live collapsible multi-task checklist across both **MIKO Workspace** and **Bento Drawer** supporting explicit multi-task plans (`update_task_list`) and automatic tool-step tracking, with pulsing/flickering live elapsed timers (`MM:SS`) for running tasks, green checkmarks with locked durations for completed tasks, queued indicators, progress bar, and Stop/Dismiss controls.

## [1.9.9] - 2026-12-21

### Added
- **Dashboard Version Control & Full Release History (`lib.rs`, `ui/dashboard.html`, `ui/dashboard.js`, `ui/dashboard.css`)**: Added a dedicated **System → Version Control** tab (also opened by clicking the footer version pill) displaying all releases from `v1.0.0` onward with live search, expandable key summaries, Check for Updates, GitHub Tags link, and one-click Download / Rollback installer buttons.
- **Scheduled Jobs Workspace Canvas Support (`lib.rs`)**: Passed the live `AppHandle`/`OverlayContext` into `execute_scheduled_job_internal` so scheduled reports can publish directly to Workspace Canvas (`publish_to_canvas`, `publish_html_preview`) and access MIKO Browser cleanly.

## [1.9.8] - 2026-12-20

### Added
- Visual Set-of-Mark (`[N]`) browser subagent (`browser_task`), `elementFromPoint` occlusion filtering, innermost-leaf clicking, bidi mark stripping, section context grouping, `browser_scroll`, and `LiveLoopGuard` in Gemini Live.
- Smart skill discovery (`search_skills` + query-aware `catalog_for_query`), one-click GitHub Skill Store with safety scanning (`install_skill_from_github`), and Workspace Canvas Live HTML Preview (`publish_html_preview` via local `127.0.0.1` loopback server for interactive presentations, Three.js 3D, and Chart.js/D3 dashboards).

## [1.9.7] - 2026-12-20

### Added
- **Native WebView2 `ExecuteScript` Bridge (`Cargo.toml`, `browser.rs`)**: Replaced the 4 KB `document.title` bridge with `ICoreWebView2::ExecuteScript` via `webview2-com` (`0.39.1`), removing JSON truncation crashes on complex booking pages like MakeMyTrip.
- **`@ref` DOM Snapshots & React Widget Support (`browser.rs`, `tools.rs`, `lib.rs`)**: Upgraded `browser_inspect` to assign `@1..@90` refs across React booking widgets (`gridcell`, `option`, `tab`, `radio`, `combobox`, `aria-label`, `data-cy`) with `Visible Headers/Months`; updated `browser_click`/`browser_type` to accept `@ref` IDs directly and return post-action `Visible Calendar Months` and `Dropdown Options`.
- **Bare Day-Number Vision Fallback Guard (`tools.rs`, `lib.rs`)**: Blocked `click_text` from escalating bare 1–2 digit numbers (`16`, `26`) to screenshot vision and kept MIKO Browser actions on `browser_inspect` → `browser_click("@ref")`.

## [1.9.6] - 2026-12-20

### Added
- **MIKO Built-In Browser (`browser.rs`, `tools.rs`, `guardrails.rs`, `ui/dashboard.html`, `ui/dashboard.js`)**: Added an isolated WebView2 browser (`~/.miko-rust/browser_profile`) with hidden background research and visible live browsing (`browser_open`, `browser_navigate`, `browser_show`, `browser_hide`, `browser_close`), DOM extraction and interaction (`browser_extract`, `browser_inspect`, `browser_click`, `browser_type`, `browser_wait`), multi-tab management (`browser_new_tab`, `browser_list_tabs`, `browser_switch_tab`, `browser_close_tab`), `<untrusted_external_data>` injection wrapping, and Dashboard browser controls.
- **Canvas-First Tool (`tools.rs`, `config.rs`, `lib.rs`)**: Added `publish_to_canvas` so itineraries, comparison tables, and reports open in MIKO Workspace Canvas for review first, and restricted `word_write_draft` to explicit Microsoft Word requests.
- **Calendar & Window-OCR Precision (`hands.rs`, `lib.rs`)**: Scoped `click_text` OCR to the active target window rectangle, blocked ambiguous bare day-number clicks on multi-month calendars, and added `unminimize()` when restoring Workspace and Dashboard windows.

## [1.9.5] - 2026-12-19

### Added
- **Security & Stability (`lib.rs`, `tools.rs`, `config.rs`)**: Hardened `open_external_url` with `validate_external_url` and `rundll32.exe` (eliminating `cmd /C start` shell injection), added redirect-hop SSRF validation in `build_safe_fetch_client`, serialized `save_config` with `CONFIG_SAVE_LOCK`, and capped `read_file` at 64 KB via `read_file_capped`.
- **Reliability, Hygiene & Performance (`mcp.rs`, `lib.rs`, `tools.rs`, `scripts/test-markdown.mjs`)**: Parallelized `McpManager::reload` with `JoinSet`, removed the 30-line limit in stdio `rpc_call` and dropped timed-out stdio connections, summarized scheduled voice announcements via `voice::summarize_for_speech`, reused a shared `OnceLock` HTTP client in `fetch_webpage_async`, switched `get_system_info` to lightweight CPU/memory refresh, removed dead code (0 compiler warnings), and added `ui/markdown.js` + Rust security/concurrency tests.

## [1.9.4] - 2026-12-17

### Added
- **Floating, Draggable Live AR Status Dock (`hud.html`, `hud.css`, `hud.js`, `overlay.rs`, `lib.rs`, `config.rs`)**: Moved the Live AR Status Dock (`DRIVE · Live Vision · Watching screen | Esc ×2`) out of the full-screen click-through overlay into a dedicated, tight-fitting frameless floating `"hud"` window that **defaults to Bottom-Center** above the taskbar (never blocking window Minimize/Maximize/Close controls), can be **dragged freely anywhere on screen** with persistent coordinates (`hud_x`, `hud_y`), auto-resizes to hug its pill content with zero invisible click-blocking margins, snaps back to Bottom-Center on **double-click**, syncs with all 12 capsule colorways, and adds a one-click **`×` dismiss button** to hide the dock and clear screen overlays.
- **Fixed Gemini Live Voice Breakup (Acoustic Self-Interruption), Voice-Over-Music Deafness & Ghost Background Actions (`gemini_live.rs`, `voice.rs`, `lib.rs`)**: Replaced the leaky speaker RMS/VAD threshold with a half-duplex `EchoGate` that hard-mutes mic forwarding throughout the entire active model turn plus a **750 ms acoustic echo-tail hold** and one-shot mic ring flush; added a **120 ms `AudioJitterBuffer`** for smooth startup playback; added a real-time **WASAPI speaker loopback monitor** (`voice.rs`) paired with **`LiveSpeechGate`** (local Silero VAD ONNX neural speech gate with 320 ms pre-roll and continuous digital-silence padding between spoken turns) + tuned `realtimeInputConfig.automaticActivityDetection` (`START_SENSITIVITY_HIGH`, `END_SENSITIVITY_HIGH`, `silenceDurationMs: 450`) so normal-volume commands like *"Pause the music"* trigger on the first try even while loud YouTube Music plays from laptop speakers; paused Live Vision frame streaming while speaking/acting; added strict passive-vision, no-old-task-resumption, and Dashboard self-awareness instructions; and added `sanitize_wake_remainder` + `is_valid_standby_resume` filters.
- **100% Precision Desktop Clicks, WarmUiaWorker `-File` Fix, Browser Tab Filtering & Reliable Window Focus (`hands.rs`)**: Rewrote `score_ocr_match` with strict whole-word boundary matching, length tightness scoring, and minimum prefix length; raised `click_text` threshold to `75` with automatic fallback to `ui_click`; switched `WarmUiaWorker::spawn()` from inline `-Command` to a temp `-File` script (eliminating Windows `os error 206` command-line length failures); updated `Mkp-ResolveWin` to fall through to the active foreground window when given an in-page dialog title; filtered browser tab tools strictly to top-strip tabs; and added `AttachThreadInput` to `bring_hwnd_to_foreground`.
- **Pixel-Exact Grounded Live Vision, Verified Form-Field Typing & Browser-DOM UIA Priority (`gemini_live.rs`, `overlay.rs`, `hands.rs`, `tools.rs`, `config.rs`, `lib.rs`)**: Upgraded Gemini Live Vision frames from `768px / q=62` → **`1280px / q=76`** for crisp small text and icons; added automatic physical-pixel-to-`0..1000` coordinate normalization (`normalize_overlay_coords`) plus `anchor_text` (WinRT OCR), `anchor_element` (UIA), and `anchor_visual` (calibrated 2-stage 1:1 zoom vision) grounding to `draw_on_screen` so guidance boxes, reticles, and arrows lock pixel-exact onto real targets; upgraded `click_text` into a full **3-tier verified cascade** (OCR → UIA → 2-stage zoom vision with automatic UIA retry when a click barely changes the screen); rebuilt UIA control scoring (`Mkp-ScoreUiaMatch` / `score_uia_control_match`) to match only the primary first line with webpage `Document` priority (eliminating false matches on Chrome extension tooltips like `"Ultimate Web Scraper\nHas access to this site"` and `ui_inspect` matching `"Button"` for `"To"`); and added atomic **`type_into_field(field, text, window_title)`** with field-alias expansion (`To` / `To recipients` / `Recipients`), a hard editable-focus gate (`AutomationElement.FocusedElement`), post-type value/visual-crop verification with clipboard-paste auto-retry, and safe `Tab` email-chip commit.

## [1.9.3] - 2026-12-17

### Added
- **Redesigned Brain, Voice & AI Dashboard Screen — Option A Clean Sub-Tabs (`ui/dashboard.html`, `ui/dashboard.css`, `ui/dashboard.js`)**: Replaces the cluttered single-wall settings form with **4 focused pill sub-tabs** (**1. AI Brain**, **2. Voice & Audio**, **3. Wake & Mic**, **4. Search & Display**), a live top status ribbon (active provider/model, active voice engine/voice, and `✓ Auto-saved` indicator with 350ms debounced auto-save), a **2-Card Voice Mode Switcher** that dynamically shows *only* Gemini Live controls or *only* Standard Neural TTS controls (eliminating voice setting overlap), clean single-line slider headers (fixing 3-line wrapped Speed/Pitch labels), a quiet `✓ Local Models Ready` badge (demoting the bright green Download button into Advanced when ONNX models are already installed), and collapsed `Advanced` drawers for technical fields (`Custom Base URL`, separate Live API key, and ONNX engine tuning).

## [1.9.2] - 2026-12-17

### Added
- **Fixed Continuous Listening Turning Off After 1–2 Actions (`gemini_live.rs`, `hands.rs`, `tools.rs`)**: Decoupled `abort_actions` from terminating the Gemini Live session so pressing `Esc`/Stop or yielding a mouse action only interrupts that single action/utterance while keeping continuous listening (`in_conversation`) active until you say a sleep command or click the Mic button off. Scoped `check_human_takeover` strictly to pointer-moving tools (`mouse_click`, `mouse_drag`, `click_text` — never `type_text`, `press_hotkey`, `mouse_scroll`, or `ui_click`), tightened the active AI mouse burst window from 15s to 2.5s, and reset AI cursor tracking automatically on every new spoken turn.

## [1.9.1] - 2026-12-17

### Added
- **Fixed Dashboard Unresponsiveness (`ui/dashboard.js`)**: Fixed a duplicate `const lvEl` identifier in `loadSettings()` that caused a parse-time `SyntaxError` preventing Dashboard tabs and controls from initializing; verified all 9 `ui/*.js` files with `node --check`.
- **Fixed Gemini Live Voice Disconnect Mid-Reply (`src-tauri/src/gemini_live.rs`)**: Switched Live Screen Vision frames from deprecated `realtimeInput.mediaChunks` (which `gemini-3.1-flash-live-preview` rejects with WebSocket close code `1007`) to the current `realtimeInput.video` schema, added a 2s greeting settle delay before the first vision frame, and logged WebSocket close codes/reasons to `voice_debug.log` and the Thinking panel.
- **Fixed AR Overlay Auto-Hide (`src-tauri/src/overlay.rs`)**: Automatically hides the transparent `"overlay"` window in `update_hud()` when no AR elements, face tracking, aura, or Live Vision remain active.

## [1.9.0] - 2026-12-17

### Added
- **Animated AR Working Window v2 (`overlay.rs`, `ui/overlay.html`, `ui/overlay.css`, `ui/overlay.js`)**: Upgrades MIKO's 100% click-through AR overlay into a 60 FPS animated working window featuring a **Flying Mini-MIKO Orb** (cubic-eased quadratic Bezier flight arc + fading comet trail + landing click ripple shockwave + micro-label bubble), **Animated Corner-Bracket Reticles** (`reticle` / `dry_run`), **Curved Animated SVG Arrows** (`stroke-dashoffset` draw-in), **Animated Pen & Highlighter Ink** (`pen` / `marker`), **Numbered Step Badges** (`step`), **MIKO-Branded Frosted Glass Callout Cards** (`card`) with smart anti-overlap placement, **UIA Element-Anchored Tracking** (`anchor_element` refreshed at 3 Hz), **Active-Window Working Aura & Guide Spotlight**, **Visual Privacy Shield Badges** (`🔒 Password hidden from AI`), a sleek **Live AR Status Dock**, and automatic **12-Colorway Capsule Theme Sync** (including polished head-tracking tags with tether stems).
- **4 Execution Modes (`config.rs`, `tools.rs`, `hands.rs`, `lib.rs`, `ui/index.html`, `ui/app.js`, `ui/dashboard.html`, `ui/dashboard.js`)**: Switch instantly from the Drawer segmented bar, Dashboard → Permissions & Safety, or voice (`"guide mode"`, `"dry run mode"`, `"background mode"`, `"drive mode"`): **Drive** (full mouse/keyboard control with Flying Mini-MIKO arc), **Background** (pointerless Windows UIA `InvokePattern`/`SelectionItemPattern`/`TogglePattern` so your physical mouse stays free), **Dry-Run** (visual AR preview of where MIKO would act without injecting input), and **Guide** (explain & draw animated AR steps only — never clicks).
- **Fail-Closed Privacy Shield (`hands.rs`, `tools.rs`, `overlay.rs`, `dashboard.html/js`)**: **Auto-Mask Password Fields** queries Windows UIA (`IsPasswordProperty`) with a 400ms cache and blacks out password boxes *before* any screenshot or Live Vision frame leaves your PC (failing closed if a focused password field lacks bounds); **Private Single-App Mode** blacks out every pixel outside your chosen app's window rectangles and outlines that app with a live lock aura.
- **Change-Gated ~1 FPS Live Screen Vision in Gemini Live (`gemini_live.rs`, `config.rs`, `dashboard.html/js`)**: Streams change-gated (`>= 1.5%` luma diff) 768px JPEG frames over `realtimeInput.mediaChunks` on a non-blocking background thread while you talk (pausing automatically after 15s of quiet to save tokens, and strictly enforcing Password Masking & Private Single-App Mode).
- **Per-App Notes, Semantic Risk Floor, Double-Esc & Instant Repeats (`config.rs`, `tools.rs`, `lib.rs`, `dashboard.html/js`)**: Add up to 5 short custom rules per app (injected *only* when that app is in front, never overriding safety); **Semantic Risk Floor** forces confirmation before clicking high-impact buttons (`Send`, `Delete`, `Pay`, `Purchase`, `Submit Order`, etc., excluding back-out buttons like `Cancel`) or typing newlines in messaging/email apps; **Double-Esc** within 1s force-clears everything; and stateful 15s repeat commands (`"again"`, `"a little more"`, `"another page"`) plus instant `"zoom in/out"`, `"find on page"`, `"undo/redo"`.

## [1.8.0] - 2026-12-17

### Added
- **Live AR Screen Overlay (`overlay.rs`, `ui/overlay.html`, `ui/overlay.css`, `ui/overlay.js`, `tauri.conf.json`, `capabilities/default.json`)**: Adds a transparent, frameless, always-on-top, 100% click-through full-screen Tauri v2 `"overlay"` window (`setIgnoreCursorEvents(true)`) so MIKO can draw and write directly over ANY open window (Camera app, Zoom, Teams, browser, or desktop) without ever stealing focus or blocking mouse clicks. Includes `draw_on_screen` (floating badges, text callouts, highlight boxes, circles, and directional arrows with custom colors and auto-expiry) and `clear_screen_overlay` (also triggered instantly by pressing `Esc` when idle or via zero-LLM voice commands like `"clear screen"`, `"hide overlay"`, or `"stop face tracking"`).
- **Real-Time Moving Head-Tagging via Local ONNX YuNet (`overlay.rs`, `tools.rs`, `lib.rs`)**: Adds `track_faces_on_screen` powered by OpenCV Zoo's ultra-lightweight Apache-2.0 **YuNet** face detection ONNX model (`face_detection_yunet_2023mar.onnx`, ~227 KB, auto-downloaded on first use into `%USERPROFILE%\.miko-rust\models\`), running 100% locally via Windows 11's built-in `onnxruntime.dll` (`ort`) with zero new Cargo crates. Continuously captures screen frames at ~12 FPS, tracks moving faces via IoU/centroid matching + EMA smoothing + 60 FPS frontend `requestAnimationFrame` interpolation, and floats crisp glowing name pills directly above each person's forehead (supporting left-to-right naming via `names=[...]` or targeted renames via `rename={"left": "..."}`).
- **Seamless Permissions & UI Integration (`config.rs`, `ui/app.js`, `ui/dashboard.js`)**: All 3 overlay tools default to `allow` under the **Read & Look** category in Dashboard Permissions & Safety, with friendly action labels in the floating pill and drawer.

## [1.7.1] - 2026-12-16

### Added
- **Always-On Auto-Listening (`gemini_live.rs`, `lib.rs`, `voice.rs`)**: Conversation mode now stays continuously listening until you explicitly say a sleep/stop phrase (`"stop listening"`, `"go to sleep"`, `"bye miko"`, `"sleep miko"`, `"turn off mic"`, `"mic off"`) or click the Mic button off. In **Gemini Live**, the quiet window is raised to 45s and any quiet pause or server close transitions cleanly to zero-cost local standby listening (Silero VAD / mic energy) that automatically reconnects Gemini Live the moment you speak — no wake word required. In **Standard Voice**, removed the 3-cycle (~18s) auto-exit and added real-log phonetic wake aliases (`"microwave cup"`, `"make a wake"`, `"wake up me"`).
- **Smart Folder Opening (`tools.rs`, `lib.rs`)**: `open_app_or_url` now automatically resolves Windows user folder names (case-insensitively across `%USERPROFILE%`, Desktop, Documents, Downloads, OneDrive, and `C:\`) and opens directories directly in File Explorer (`explorer.exe`). Added a zero-LLM fast-path for polite spoken folder commands (`"Can you open up the folder software projects?"`, `"open downloads folder"`) and prompt rules preventing single-clicking folders in File Explorer.
- **Ultra-Simple Permissions & Safety Redesign (`dashboard.html`, `dashboard.css`, `dashboard.js`, `tools.rs`, `permission.html`, `permission.js`, `lib.rs`)**: Replaces the 35+ raw tool dropdown wall with **3 One-Click Trust Preset Cards** (**Smart (Recommended)**, **Full Control (No Popups)**, **Ask Every Time**) + a **Pause All Actions (Lockdown)** toggle and **5 plain-English permission categories** (**Read & Look**, **Apps, Folders & Browser**, **Mouse & Keyboard Control**, **Create & Edit Files / Folders**, **System Commands**) with instant auto-save and automatic `Smart` mode switching when selecting **Ask Me** (keeping granular per-tool rules & Folder Scope cleanly tucked inside a collapsed `Advanced` section). Upgraded permission popups with plain-English titles (`Click "Software Projects"`, `Create a Folder`), a one-click **Always Allow** button, and live per-call permission reads inside active Gemini Live sessions.

## [1.7.0] - 2026-12-16

### Added
- **Detachable MIKO Workspace Window (`workspace.html`, `workspace.css`, `workspace.js`, `tauri.conf.json`, `lib.rs`, `config.rs`)**: Adds a dedicated, resizable (`1060×720`) split-pane working window synced live with MIKO's core. Features a formatted left-hand live chat with collapsible **Work Steps** and multiline composer alongside a right-hand editorial **Research & Report Canvas** with **Rendered / Raw** toggle, **Copy Formatted** (rich HTML + plain text), **Copy Markdown**, **Save `.md`** to `Documents\MIKO Reports\`, **Open in Microsoft Word**, **Pin on Top**, **Auto-Open Reports** toggle (`UIConfig.auto_open_workspace`, also synced in Dashboard → Appearance), and clickable source chips opening safely in the system browser (`open_external_url`).
- **Rich Safe Markdown Presentation & Anti-Slop Formatting (`markdown.js`, `markdown.css`, `lib.rs`, `voice.rs`)**: Eliminates raw plain-text "AI Slop" in both the compact Bento Drawer and MIKO Workspace with a zero-dependency HTML-escaped Markdown renderer supporting headings, bold/italic, nested lists, blockquotes, scrollable side-by-side comparison tables, fenced code blocks with one-click Copy buttons, and clickable source chips. Pairs this with **Structured Presentation & Anti-Slop** prompt rules and `voice::summarize_for_speech` so long reports, tables, and code blocks are spoken as crisp 2-sentence executive summaries aloud while the full formatted report opens on screen.
- **Quadrant-Aware Smart Contextual Drawer (`lib.rs`, `index.html`, `styles.css`, `app.js`)**: Automatically adapts drawer direction and alignment to where the floating MIKO pill sits on screen — opening **upward** (`flex-direction: column-reverse`) with flipped chevron and top-edge resize handles (`n`, `nw`, `ne`) when docked in the bottom half of the display, aligning left/center/right cleanly within monitor work-area bounds without clipping past screen edges or the taskbar, preserving the exact pill anchor on collapse, and adding a one-click **Pop out MIKO Workspace** button in the drawer header and per-message **Open Report / Copy** actions.

## [1.6.0] - 2026-12-16

### Added
- **Gemini Live Real-Time Native Audio Voice Mode (`gemini_live.rs`, `config.rs`, `voice.rs`, `lib.rs`, `dashboard.html`, `dashboard.js`, `index.html`, `app.js`)**: Adds native Rust bidirectional WebSocket (`BidiGenerateContent` via `tungstenite` + `rustls` + `webpki-roots`, IPv4-first connect) streaming 16 kHz mono PCM from MIKO's persistent WASAPI mic ring and playing gapless 24 kHz mono PCM via `rodio::SamplesBuffer`. Features dynamic Live model discovery (`list_gemini_live_models`, defaulting to `gemini-3.1-flash-live-preview`), 8 selectable expressive voices (`Aoede`, `Kore`, `Puck`, `Charon`, `Fenrir`, `Leda`, `Orus`, `Zephyr`), optional separate Live Gemini API key (so non-Gemini Brain users can still use Gemini Live Voice), live input/output transcriptions synced to drawer & SQLite memory, full MIKO tool calling (`toolCall` / `toolResponse` enforced by Dashboard Permissions & Audit Log), instant server-side barge-in playback flush (`interrupted`), Laptop Speaker Echo Guard (using RMS + local Silero VAD), 25-second idle auto-disconnect (`$0` idle audio tokens), a **Test Live Connection** button in Dashboard, and seamless fallback to Standard Voice if offline.

## [1.5.2] - 2026-12-16

### Added
- **Native Windows Hands v2 (`hands.rs`, `tools.rs`, `config.rs`, `llm.rs`, `lib.rs`, `dashboard.js`, `app.js`)**: Ports the highest-impact Windows desktop automation capabilities natively into Rust with zero external runtime dependencies and full Dashboard Permissions enforcement:
  - **Smooth Drag & Horizontal Scroll**: Adds `mouse_drag` (interpolated multi-step drag with virtual-desktop multi-monitor support, `mouse_click` block guardrail cascading, and instant button-release on abort) and upgrades `mouse_scroll` with `direction="horizontal"` (`MOUSEEVENTF_HWHEEL`) plus zero-LLM fast-paths for `"scroll left"` / `"scroll right"`.
  - **Window Arrangement & Multi-Monitor Layout**: Adds `manage_window` (`maximize`, `minimize`, `restore`, `snap_left`, `snap_right`, 4-corner quadrant snaps, `center`, `move_resize`, optional monitor targeting) + `list_displays` (origin, resolution, DPI scale, primary work area, virtual desktop) + zero-LLM fast-paths for `"maximize"`, `"minimize"`, `"snap left/right"`, `"restore window"`, `"center window"`, and `"snap <app> left/right"`.
  - **DOM-Only Browser Inspection**: Upgrades `ui_inspect` with `dom_only=true` targeting browser web content `Document` (`RootWebArea`) and reporting `[Scrollable]` regions while excluding tabs and browser chrome.
  - **Event-Driven UI Polling**: Adds `wait_for_ui` (`window` / `text` / `control`, 250ms polling up to 15s, immediately cancellable) to eliminate wasted multi-turn `wait_ms` loops.
  - **Physical User-Mouse Takeover Guard**: Tracks MIKO's last placed cursor during multi-step turns and drags; if the user physically moves their mouse away (>85px between steps or >60px mid-drag), MIKO immediately releases held buttons and yields control safely.

## [1.5.1] - 2026-12-15

### Added
- **12 Glossy 3D Capsule Colorways & Dashboard `System -> Appearance` Tab (`config.rs`, `styles.css`, `index.html`, `app.js`, `dashboard.html`, `dashboard.css`, `dashboard.js`)**: Adds 12 animated 3D glossy capsule shades (`Obsidian Slate`, `Midnight Sapphire`, `Emerald Forest`, `Arctic Pearl`, `Champagne Titanium`, `Cosmic Amethyst`, `Sunset Coral`, `Copper Ember`, `Ocean Teal`, `Sakura Quartz`, `Cyber Indigo`, and `Sage Ceramic`) persisted via `UIConfig.pill_theme` (`"obsidian"` default). Introduces a dedicated **System -> Appearance** Dashboard tab with live interactive state previews (`Idle`, `Listening`, `Thinking`, `Speaking`, `Acting`), instant one-click apply to the floating MIKO pill, Dark/Light mode & Notch Y-Offset controls, high-contrast active-state eye colors for light ceramic/pearl/titanium/sakura shells, and a synced **Capsule Shade** selector with live preview in Quick Settings.

## [1.5.0] - 2026-12-15

### Added
- **Local Offline Neural VAD (Silero VAD) & openWakeWord ONNX Engine (`vad_wake.rs`, `voice.rs`, `lib.rs`)**: Integrates `ort` (`load-dynamic`, `api-17`, zero binary bloat) using Windows 11's built-in `onnxruntime.dll`. Runs Silero VAD (`~0.54 ms/frame`) for noise-immune speech gating across wake listening, conversation endpointing, and barge-in, plus `openWakeWord` (`melspectrogram.onnx` + `embedding_model.onnx`, `~3.0 ms/frame`) supporting both pre-trained ONNX wake models (`hey_jarvis`, `hey_mycroft`, `alexa`, `hey_rhasspy`) and **Personal `"Hey MIKO"` Voice Enrollment** (1.8s local acoustic templates in any language) across `Hybrid`, `Local Offline Only`, and `Cloud STT` modes.
- **Full Voice & Language Customization Everywhere (`voice.rs`, `config.rs`, `index.html`, `app.js`, `dashboard.html`, `dashboard.js`)**: Expands voice support to **18 locales** (`en-US`, `en-GB`, `en-IN`, `en-AU`, `hi-IN`, `ar-AE`, `ar-SA`, `es-ES`, `es-MX`, `fr-FR`, `de-DE`, `it-IT`, `pt-BR`, `ja-JP`, `ko-KR`, `zh-CN`, `ru-RU`, `tr-TR`) with dynamic Microsoft Edge Neural voice discovery (`list_tts_voices`), localized voice previews, fixes `pick_tts_voice` to always honor the user's selected voice, adds Speech Speed (`tts_rate`) & Voice Pitch (`tts_pitch`) controls, and brings consistent Voice, Language, Speed, Voice Interrupt, Local VAD, and Wake Engine controls to **Quick Settings**, **Setup Wizard**, and **Dashboard**.

## [1.4.6] - 2026-12-15

### Added
- **Zero-Delay Concurrent Wake Detection (`voice.rs`, `lib.rs`)**: Dispatches wake-phrase STT asynchronously (up to 2 in-flight) while keeping the continuous WASAPI ring buffer reading in 50ms slices without draining unread audio, persists the rolling ambient noise floor across listens, tightens wake endpointing (`2.4s` max / `200ms` silence), expands real-log phonetic wake aliases (`amigo`, `premi ko`, `army ko`, `mimi ko`, `chemical <cmd>`, `make a wake up`, `wake up me go`), and strips repeated wake phrases cleanly inside conversation follow-ups.
- **Echo-Aware Voice Interrupt / Barge-In While Speaking (`voice.rs`, `lib.rs`, `config.rs`, `dashboard.html`, `dashboard.js`)**: Listens for human interruptions during TTS playback (after a 450ms settle grace period) while filtering out MIKO's own speaker echo via token overlap against `active_spoken_text`. Saying `"stop"`/`"wait"`/`"hey miko"` cuts off speech within ~40ms and switches immediately to listening; speaking a new command mid-sentence (e.g. `"hey miko open Spotify"`, `"wait close YouTube"`, or distinct non-echo speech) interrupts speech and executes the new request immediately. Includes a new **Voice Interrupt** toggle in **Dashboard -> Brain, Voice & UI** (`voice_barge_in`, default `true`).
- **Zero-Focus UIA Tab Closing & Honest Tool Error Reporting (`hands.rs`, `tools.rs`, `llm.rs`, `lib.rs`)**: Adds direct Windows UI Automation `close_tab` (invoking the tab's Close button via `InvokePattern` without needing keyboard focus, supporting both named tabs and `"__active__"` / `"active"` / `""` active browser tab), upgrades `bring_hwnd_to_foreground` (`IsIconic` + `SW_SHOW` + `SwitchToThisWindow` + `BringWindowToTop`) as a reliable fallback, routes `"close the active browser tab"` / `"close this tab"` on the zero-LLM fast-path, prefixes all `hands::*` `Err` returns in `tools.rs` with `"Error: "`, and hardens `classify_tool_outcome` / `can_short_circuit_action_turn` so MIKO never falsely says `"Done."` when an action aborts or fails.

## [1.4.5] - 2026-12-15

### Added
- **Zero-LLM Real-Time Desktop Action Fast-Path (`lib.rs`)**: Routes direct desktop commands (`pause`/`resume`/`next`/`prev`/`volume up`/`down`/`mute`, `scroll up`/`down`, `next`/`previous`/`new`/`close tab`, `click on <X> tab` / `switch to <X> tab`, `click`/`double click`/`right click <X>`, `focus <app>`, and common hotkeys like `copy`/`paste`/`undo`/`redo`/`save`/`refresh`) directly to Windows Hands tools with **0 LLM tokens** and sub-second execution. Enforces full Dashboard **Permissions & Safety** (`allow`/`ask`/`block`/Lockdown) and SQLite `audit_log` on every call, stops cleanly on permission denial without LLM fallback, and falls through seamlessly to the AI planner if a target isn't matched on screen.
- **Pre-Cached Neural `"Done."` Voice Ack & Concise Action Replies (`voice.rs`, `lib.rs`)**: Pre-warms and caches neural Edge TTS audio for `"Done."` (`ACK_AUDIO_CACHE`) at startup and on voice/language changes so action confirmations play in `<15ms` without a fresh TTS WebSocket round-trip, and enforces crisp 1–3 word action replies across the prompt.
- **LLM Single-Action Short-Circuit (`llm.rs`)**: Skips the redundant second LLM confirmation call (`can_short_circuit_action_turn`) after clean single direct-action tool batches across Gemini, OpenAI-compatible, and Anthropic providers, returning `"Done."` immediately while never short-circuiting on errors, denials, verification warnings, or compound/question prompts.
- **End-to-End Desktop Action Latency Cuts (`hands.rs`, `voice.rs`, `skills.rs`, `lib.rs`)**: Pre-warms the Windows UIA/WinRT OCR worker at boot (`hands::prewarm_worker()`), switches WinRT OCR image encoding to fast lossless PNG (`CompressionType::Fast`, `FilterType::NoFilter`), offloads click debug snapshots to a detached background thread, tightens click and post-click verification sleeps (`250ms` -> `110ms`), reuses a persistent STT HTTP client, tightens conversation endpointing (`550ms` -> `350ms`), and prioritizes `bundled` -> `custom` -> top 20 skills in `SkillRegistry::catalog`.

## [1.4.4] - 2026-12-08

### Fixed & Added
- **Gemini Error Resilience, Smart Retry & Ranked Model Picker (`llm.rs`, `config.rs`, `app.js`, `dashboard.js`)**: Switched default Gemini model from deprecated `gemini-2.5-flash` to `gemini-3.5-flash-lite`, ranked fast active models (`gemini-3.5-flash-lite`, `gemini-flash-lite-latest`, `gemini-3-flash-preview`) ahead of legacy `2.5` entries in the dropdown, added exponential backoff retries (`1.2s` / `2.5s`) on transient `429`/`5xx` overloads and stream timeouts with fail-fast on permanent `400`/`404` errors, formatted concise human-readable provider errors, and coalesced consecutive same-role turns (`merge_consecutive_turns`).
- **Endless Thinking Loop Fix (`lib.rs`, `llm.rs`)**: Fixed multi-turn hangs and stuck amber thinking states by upgrading `TaskRunningGuard` to always emit `idle` on unexpected exit, isolating the voice `"stop"` listener from `run_prompt_cancellable`'s `select!` loop, cancelling overlapping `send_prompt` turns cleanly, adding bounded 24s/25s Gemini streaming timeouts, and capping Gemini 3.x thinking budget (`256`/`512` tokens, never sending invalid `thinkingBudget: 0`).
- **Resizable Drawer & Persistent Size (`index.html`, `styles.css`, `app.js`, `lib.rs`, `config.rs`)**: Added smooth drag-to-resize handles on the drawer's bottom edge, left/right edges, and bottom corners (double-click corner to reset), persisted `drawer_width` / `drawer_height` in `config.json`, and synced the Thinking side panel height and position live.

## [1.4.3] - 2026-12-08

### Added & Fixed
- **Live API-Key Model Picker (`llm.rs`, `lib.rs`, `index.html`, `app.js`, `dashboard.html`, `dashboard.js`)**: Automatically queries the selected provider's models endpoint (`list_provider_models` for Gemini, OpenAI, Anthropic, OpenRouter, Ollama, and Custom URLs) using your API key, filters out incompatible TTS/image/embedding/live endpoints, and populates a searchable dropdown with an optional custom fallback across Setup Wizard, Quick Settings, and Dashboard Settings.
- **Bounded Connection Test (`lib.rs`, `app.js`, `dashboard.js`)**: Adds a 15-second hard timeout to `test_connection` with elapsed latency display and proper `try/catch/finally` button recovery so testing slow preview models never hangs on `"Testing..."`.

## [1.4.2] - 2026-12-08

### Added & Fixed
- **Zero-Gap Persistent Microphone & Instant Wake Response (`voice.rs`, `lib.rs`)**: Replaced per-utterance mic open/close cycles with a dedicated continuous 16kHz WASAPI ring-buffer capture thread (`VoiceEngine::start_mic_capture`), `50ms` fast wake endpointing (`listen_wake_utterance`) immune to initial-speech floor distortion, expanded phonetic + Levenshtein fuzzy wake matching (`hemic`, `hey mico`, `hey neeko`, `ok myko`), an instant two-tone rising wake chime (`587 Hz -> 880 Hz`), and conversation idle auto-timeout (~18s).
- **Startup Readiness Countdown Indicator (`index.html`, `styles.css`, `app.js`, `lib.rs`)**: Displays a compact non-intrusive badge beneath the notch pill (`Starting 3s` -> `Warming mic...` -> emerald `Ready`) while background mic capture warms up, plus immediate emerald `wake-flash` feedback on wake detection.

## [1.4.1] - 2026-12-08

### Added & Fixed
- **Cutoff-Proof Multi-Engine Web Research (`tools.rs`, `config.rs`, `dashboard.html`, `dashboard.js`)**: Replaced the single-POST DuckDuckGo HTML scraper with a parallel 4-tier open-web search cascade (DuckDuckGo HTML `GET` with Chrome headers & `uddg=` direct URL decoding + 60s bot-challenge cooldown, dated Google News RSS headlines, Wikipedia Search API fallback, plus optional **Tavily / Brave / Serper** search API key in **Dashboard -> Brain, Voice & UI**). Supports `deep: true` parallel `fetch_webpage` extraction on top direct URLs and returns actionable unavailability errors instead of false `"No search results found."`.
- **Temporal Grounding, Voice Awareness & Post-Cutoff Rule (`lib.rs`)**: Injects live local date/time + timezone and active voice I/O state into dynamic turn context (`build_prompt_layers`), instructing any connected LLM to verify 2025+ products/specs/news via live search rather than guessing based on model training cutoffs.
- **3-Tier Resilient Voice TTS Output (`voice.rs`)**: Logs Edge/WinRT diagnostics to `%USERPROFILE%\.miko-rust\voice_debug.log` (128 KB capped), adds a 180ms buffering grace period to WinRT playback, and adds a guaranteed offline Windows SAPI (`System.Speech.Synthesis.SpeechSynthesizer`) Tier-3 fallback with female-voice preference and `Esc`/stop cancellation.

## [1.4.0] - 2026-12-07

### Added
- **Token Usage & Cost Analytics Dashboard (`memory.rs`, `llm.rs`, `dashboard.html`, `dashboard.js`)**: Tracks prompt, output, reasoning, and estimated API cost across every multi-step chat, vision, reflection, skill-draft, and scheduled run (`token_usage` SQLite table). Includes **Daily / Weekly / Monthly / All Time** presets, custom `From` / `To` date range + Provider/Model filters, an interactive pure-SVG stacked bar chart, By-Model / By-Source breakdowns, an Overview **Tokens Today** card, and one-click RFC-4180 CSV download.
- **Prompt-Cache Prefix Split, SQLite FTS5 Search & Auto-Compaction (`memory.rs`, `llm.rs`, `lib.rs`)**: Splits MIKO's static cacheable system prefix from turn-dynamic context (`dynamic_context`, with Anthropic `cache_control: {"type": "ephemeral"}`), indexes `messages` and `facts` in SQLite FTS5 (`messages_fts` / `facts_fts`) with BM25 ranking and sanitized query fallback, adds rolling `session_summaries` auto-compaction (`>= 14` turns or `> 14,000` chars), and trims older in-loop tool outputs (`> 16,000` chars).
- **Proactive Local Scheduler with Wake Catch-Up (`scheduler.rs`, `tools.rs`, `lib.rs`, `dashboard.html`)**: Pure-Rust scheduler supporting `interval`, `daily`, `weekdays`, `weekly`, `once`, and 5-field `cron` expressions, configurable wake catch-up windows (`catch_up_window_mins`), a 20-second background tick loop with MCP tool execution (`ask_permission: None` safety gate), voice readout + drawer delivery, `create_schedule` / `list_schedules` / `delete_schedule` tools, and a new **Schedules** Dashboard tab.
- **Approval-Gated Auto-Skill Drafting (`learning.rs`, `memory.rs`, `dashboard.js`)**: Automatically drafts a reusable `SKILL.md` playbook after clean `>= 4`-step workflows (no errors, user denials, or step-limit hits), filters out secrets and guardrail bypasses, stores drafts as `status = 'pending'`, and surfaces them in **Dashboard -> Skills & Playbooks** for explicit user **Approve & Save** or **Dismiss**.
- **Reorganized 4-Group Dashboard Sidebar (`dashboard.html`, `dashboard.css`, `dashboard.js`)**: Organized navigation into **Home**, **Automation & Tools**, **Trust & Control**, and **System** with 15px monochrome SVG icons and clickable **AI Brain** / **Tokens Today** shortcuts on Overview.

## [1.3.1] - 2026-12-06

### Added
- **Native Offline Windows OCR Clicking (`click_text`, `find_text_on_screen` in `hands.rs`, `tools.rs`)**: Uses built-in `Windows.Media.Ocr.OcrEngine` to locate exact pixel bounding boxes and click labeled UI items (Antigravity/VS Code sidebars, menus, links, Electron lists) with exact, substring, spaceless (`"time wheel"` ↔ `"Timewheel"`), and truncated-label fuzzy matching.
- **2-Stage Calibrated Vision Grounding (`locate_on_screen` in `tools.rs`)**: Parses Gemini/vision `0..1000` normalized `box_2d: [ymin, xmin, ymax, xmax]` and `point: [y, x]` outputs directly in Rust, eliminating `[y, x]` axis swaps and `1280px` vs native-resolution scaling bugs, with automatic Stage-2 1:1 high-res crop refinement for dense UIs.
- **Pre/Post-Click Verification & Debug Crosshair (`hands.rs`, `guardrails.rs`)**: Runs UIA `AutomationElement::FromPoint` hit-testing before clicking, computes a 250ms post-click before/after thumbnail diff (`frame_diff_percent`) with warnings if the screen barely changed (`< 0.3%`), saves `%USERPROFILE%\.miko-rust\last_click_debug.jpg`, and strengthens Action Truthfulness guardrails.

### Fixed
- **Per-Monitor-V2 DPI Awareness & Non-MIKO Window Resolution (`hands.rs`)**: Sets `SetProcessDpiAwarenessContext(-4)` inside `WarmUiaWorker` and fallback UIA scripts so UIA rectangles match physical pixels (e.g. `2256×1504` at 150% DPI), automatically skips MIKO's own PID when `window_title` is omitted, expands Electron UIA control types (`TreeItem`, `DataItem`, `Document`, `Text`, `Custom`), and splits `mouse_click` into `MOVE` → `30ms` hover settle → `DOWN/UP`.

## [1.3.0] - 2026-12-05

### Added
- **Warm Persistent UIA Worker (`hands.rs`)**: Keeps one hidden Windows UIAutomation PowerShell worker preloaded in memory (`UIAutomationClient`/`UIAutomationTypes`), eliminating per-call cold-start overhead on `list_browser_tabs`, `switch_browser_tab`, `ui_inspect`, and `ui_click` with 10-second timeouts and automatic one-shot fallback.
- **In-Process `fetch_webpage` Tool (`tools.rs`, `config.rs`, `guardrails.rs`)**: SSRF-safe HTTP/HTTPS page fetcher (`12s` timeout, `12,000`-char cleaned text cap) that strips scripts/styles/tags in pure Rust and wraps output in `<untrusted_external_data>` without opening a browser window.
- **SSE Token Streaming & Live Companion Bubble (`llm.rs`, `ui/app.js`, `ui/styles.css`)**: Streams visible tokens over SSE (`streamGenerateContent?alt=sse` on Gemini, `"stream": true` on OpenAI-compatible/OpenRouter/Ollama and Anthropic) into a live `.msg.assistant.streaming` bubble in the Bento Drawer with `<think>` splitting and automatic non-streaming fallback.
- **Parallel Read-Only Tool Execution (`llm.rs`, `tools.rs`)**: Executes multi-call batches of allow-listed read-only tools (`fetch_webpage`, `search_web`, `read_file`, `list_dir`, `ui_inspect`, etc.) concurrently via `tokio::task::JoinSet`, keeping write/GUI actions strictly sequential.
- **Cross-Tool Permission Guardrail Enforcement (`tools.rs`, `hands.rs`, `llm.rs`, `lib.rs`)**: Blocking `open_app_or_url` (or `write_file` / `press_hotkey`) now also blocks indirect launches/writes across `run_powershell`, `play_music`, `navigate_browser_tab`, and `word_write_draft`, strips blocked tool schemas, injects live Dashboard permissions + strict anti-bypass rules into the prompt, and halts workaround retries.
- **110-Connector MCP Directory & Streamable HTTP/Header Auth (`connectors-catalog.js`, `mcp.rs`, `dashboard.js`)**: Replicated all 99 Hermes connectors across 8 categories (plus 11 Local & Desktop essentials) with instant `No Sign-In` add, category/search filtering, custom HTTP headers + `Mcp-Session-Id` + Streamable HTTP/SSE parsing, and paste-JSON import.
- **`v1.2.0` Restore Point**: Created Git baseline branch `restore/v1.2.0-baseline` and local rollback script/backup installer before upgrading.

## [1.2.0] - 2026-12-05

### Added
- **Self-Learning Reflection Engine (`learning.rs` & SQLite `lessons`)**: Automatically captures tool errors, user denials, step-limit hits, corrective follow-ups, and thumbs-down feedback into reusable behavioral rules (auto-active by default) with keyword-overlap relevance retrieval and anti-poisoning protection.
- **4-Layer Conversational Guardrails (`guardrails.rs`)**: Selectable `Balanced` (default), `Strict`, and `Minimal` profiles, user custom rules, pre-input severe-harm/prompt-override checks, secret redaction, output truthfulness verification, indirect prompt-injection wrapping (`<untrusted_external_data>`), and Gemini `safetySettings`.
- **Right-Side Live Thinking Panel (`thinking.html`)**: Hidden-by-default floating panel magnetically docked to the right (or left near screen edge) of the MIKO capsule, showing native LLM thinking (`<think>` / reasoning / Gemini thoughts / Anthropic thinking) alongside live lesson, guardrail, and tool trace cards. Toggled via header button, pill right-click menu (`Show Thinking`), or `Ctrl+Shift+T`.
- **Dashboard Learning & Guardrails Tab + Drawer Feedback**: Manage guardrail profiles, toggle self-learning auto-activation, add/pause/delete rules, and give 👍/👎 feedback directly in chat.
- **Instant Task Stop & Composer Stop Control (`stop_task`)**: Composer Send button transforms into a crimson Stop button during tasks/speech (plus `#btn-status-stop` on `#tool-status`, `Esc`, typed `"stop"`, and mid-task voice cancellation).

### Changed & Fixed
- **Zero-Penalty On-Demand Thinking + Turn Metrics**: Native reasoning (`thinkingBudget: 512` on Gemini, `include_reasoning` on OpenRouter) and compact guided `<think>` prompts run only when the Thinking panel is open (`0 ms` overhead when closed), with live `elapsed_ms`, memory facts, and token usage cards.
- **Verified Foreground Window Focus (`hands.rs`)**: Strictly verifies `GetForegroundWindow() == target_hwnd` (plus clipboard save/restore and shell fallback) before sending browser/app keystrokes so URLs never paste into unrelated windows.
- **Killable Timeout-Bounded PowerShell & `LoopBreaker`**: Replaced blocking PowerShell execution with 25-second timeout enforcement, capped non-blocking pipes, Windows `taskkill /F /T` process-tree cleanup, universal tool abort checks, and automatic loop detection in `llm.rs`.

## [1.1.0] - 2026-12-04

### Added
- **In-App Auto-Updater (`tauri-plugin-updater`)**: Cryptographically signed (Minisign) updates via `latest.json`, background startup update checks, one-click Dashboard and Drawer update controls, and version badge visibility.
- **Release & Versioning Tooling**: Added `CHANGELOG.md`, `scripts/bump-version.ps1`, and `scripts/publish-update-manifest.ps1` for consistent SemVer bumps and Netlify manifest publishing.
- **Bento Companion Drawer (Sample 4 UI)**: Replaced text emoji controls with a crisp inline SVG sprite, floating bento quick-action chips, unified composer, and theme-consistent styling across dark and light modes.
- **Custom Ask-Permission Popup & Layman Action Labels**: Native frameless confirmation popup (`permission.html`) with plain-English action titles and color-coded risk levels (bright green for read-only actions, amber/red for system-changing actions).
- **In-App Continuation Engine**: Improved window focus, media playback routing, and active application handoffs for existing desktop apps.

### Changed
- **Security & Reliability Hardening**: Applied concurrency, IPC validation, CSP hardening, and skill/MCP safety improvements across Rust backend modules.
- **Bumped package, Cargo, and Tauri bundle versions** from `1.0.0` to `1.1.0`.

## [1.0.0] - 2026-12-03

### Added
- Initial pure-Rust Tauri v2 release of MIKO floating notch assistant.
- Multi-provider LLM streaming (OpenRouter, Groq, DeepSeek, Ollama), 6-tab Settings & Memory Dashboard, hybrid local voice & wake-word pipeline, Windows UI Automation/Shell hands, and bundled skills + MCP integration.
