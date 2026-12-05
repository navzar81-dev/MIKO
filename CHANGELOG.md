# Changelog

All notable changes to **MIKO** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
