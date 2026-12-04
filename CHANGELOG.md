# Changelog

All notable changes to **MIKO** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
