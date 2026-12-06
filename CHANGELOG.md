# Changelog

All notable changes to **MIKO** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
