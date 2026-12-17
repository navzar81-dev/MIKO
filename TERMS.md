# Terms and Conditions of Use — MIKO

**Effective Date:** December 17, 2026  
**Latest Software Version:** v1.9.3  
**Project:** MIKO (Rust / Tauri v2 Desktop Companion)  
**Repository:** https://github.com/navzar81-dev/MIKO  

By downloading, installing, compiling, or using **MIKO** ("the Software"), you ("the User") acknowledge that you have read, understood, and agree to be bound by these Terms and Conditions, in addition to the [Apache License, Version 2.0](LICENSE). If you do not agree to these terms, do not download, install, or use the Software.

---

## 1. Relationship to the Apache License 2.0
The source code of MIKO is licensed under the **Apache License, Version 2.0** (`LICENSE`). These Terms and Conditions govern your installation and operational use of the compiled application, installer (**MIKO v1.9.3** — `MIKO_1.9.3_x64-setup.exe` and all subsequent releases/updates), and associated tools, and reinforce Sections 7 and 8 (Disclaimer of Warranty and Limitation of Liability) of the Apache License 2.0.

---

## 2. User Responsibility During Installation & Execution
1. **Voluntary Installation at Your Own Risk:** Installing and running MIKO on Windows or any other operating system is strictly voluntary and done entirely at your own risk. You are solely responsible for verifying system compatibility, maintaining backups of important files, and ensuring the Software is appropriate for your environment.
2. **System Permissions & Tool Execution:** MIKO is an agentic desktop assistant capable of executing local actions—including reading/writing files, running PowerShell commands, launching applications or URLs, capturing screenshots (`see_screen`), accessing clipboard data, running scheduled prompts, and connecting to external Model Context Protocol (MCP) servers.
3. **Approval Modes & Oversight:** MIKO provides a **Permissions & Safety** dashboard (`Smart`, `Ask Always`, `Autonomous`, and `Lockdown` modes, plus per-tool `Allow` / `Ask` / `Block` rules and folder scoping).
   - **You are solely responsible** for configuring these permission policies and reviewing any confirmation prompt before approving an action.
   - Enabling `Autonomous` mode or setting sensitive tools (such as `run_powershell`, `write_file`, or external MCP tools) to `Allow` transfers full responsibility for every resulting system change directly to you.

---

## 3. AI-Generated Outputs & Unintended Actions
1. **Non-Deterministic Behavior:** MIKO relies on Large Language Models (LLMs) that may hallucinate, misinterpret voice/text instructions, generate inaccurate answers, or propose unintended commands or file edits.
2. **No Guarantee of Accuracy:** You must independently verify all AI-generated advice, financial/medical/legal information, code, or shell commands before relying on or executing them.

---

## 4. Prohibited & Misuse Conduct
You agree **not** to use MIKO for any unlawful, unauthorized, or harmful purpose, including but not limited to:
- Unauthorized access to computers, networks, accounts, or data;
- Deploying malware, automated abuse, scraping in violation of third-party terms, or bypassing security controls;
- Any activity that violates applicable local, national, or international laws or regulations.

Any misuse of the Software is strictly the responsibility of the User.

---

## 5. Third-Party Services, APIs & MCP Connectors
MIKO integrates with third-party services at your configuration, including LLM providers (e.g., Google Gemini, OpenAI, Anthropic, OpenRouter, Ollama), Microsoft Edge Neural TTS, optional search providers (Tavily, Brave, Serper), and third-party MCP servers/connectors.
- The developers do not control, endorse, or guarantee the availability, security, privacy, or pricing of any third-party API, model, or MCP server.
- You are solely responsible for your API keys, credentials, usage charges, and compliance with each third party's terms of service and privacy policy.

---

## 6. Disclaimer of Warranties ("AS IS")
TO THE MAXIMUM EXTENT PERMITTED BY APPLICABLE LAW, THE SOFTWARE IS PROVIDED **"AS IS"** AND **"AS AVAILABLE"**, WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE, TITLE, NON-INFRINGEMENT, SECURITY, OR RELIABILITY. THE DEVELOPERS AND CONTRIBUTORS DO NOT WARRANT THAT THE SOFTWARE WILL BE ERROR-FREE, UNINTERRUPTED, OR FREE OF HARMFUL SIDE EFFECTS.

---

## 7. Limitation of Liability
TO THE MAXIMUM EXTENT PERMITTED BY APPLICABLE LAW, IN NO EVENT SHALL THE AUTHORS, DEVELOPERS, COPYRIGHT HOLDERS, OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, CONSEQUENTIAL, OR PUNITIVE DAMAGES WHATSOEVER—INCLUDING BUT NOT LIMITED TO:
- **System damage, OS instability, or hardware/software failure**;
- **Loss, corruption, or deletion of files, data, databases, or credentials**;
- **Unintended PowerShell/file/application executions or third-party API charges**;
- **Loss of profits, business interruption, or security breaches**;

ARISING OUT OF OR IN ANY WAY RELATED TO THE DOWNLOAD, INSTALLATION, CONFIGURATION, USE, MISUSE, OR INABILITY TO USE THE SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGES.

---

## 8. Indemnification
You agree to indemnify and hold harmless the developers and contributors of MIKO from any claims, damages, losses, or expenses arising from your installation, configuration, use, or misuse of the Software, or your violation of these Terms or any third-party rights.

---

## 9. Version Control & Release History

| Version | Release Date | Installer / Tag | Highlights |
|---|---|---|---|
| **v1.9.3 (Current)** | December 17, 2026 | `MIKO_1.9.3_x64-setup.exe` | Redesigned Brain, Voice & AI Dashboard screen (4 clean sub-tabs, live status ribbon + auto-save, dynamic Gemini Live vs Standard Voice cards, clean slider headers & collapsed Advanced drawers) |
| **v1.9.2** | December 17, 2026 | `MIKO_1.9.2_x64-setup.exe` | Hotfix: keeps continuous voice listening active across desktop actions (decouples `abort_actions` from ending Gemini Live, scopes mouse takeover to 2.5s pointer bursts, resets cursor tracking per turn) |
| **v1.9.1** | December 17, 2026 | `MIKO_1.9.1_x64-setup.exe` | Hotfix: Dashboard JS initialization fix (`ui/dashboard.js`), Gemini Live `realtimeInput.video` schema fix for `gemini-3.1-flash-live-preview`, Live WebSocket close diagnostics & AR overlay auto-hide |
| **v1.9.0** | December 17, 2026 | `MIKO_1.9.0_x64-setup.exe` | Animated AR Working Window v2 (Flying Mini-MIKO Bezier arc, corner reticles, curved arrows, pen/highlighter ink, step badges, glass cards, UIA element anchoring, Working Aura & Guide Spotlight), 4 Execution Modes (`Drive`, `Background`, `Dry-Run`, `Guide`), Fail-Closed Privacy Shield (Auto-Mask Passwords + Single-App Private Mode), Change-Gated ~1 FPS Live Vision in Gemini Live, Per-App Notes, Semantic Risk Floor & stateful repeat commands |
| **v1.8.0** | December 17, 2026 | `MIKO_1.8.0_x64-setup.exe` | Live AR Screen Overlay & Real-Time Moving Head-Tagging: transparent 100% click-through full-screen overlay (`draw_on_screen`, `clear_screen_overlay`) + local ONNX YuNet real-time face tracker (`track_faces_on_screen`) floating crisp name tags above moving heads over Camera, Zoom, Teams, or any open window |
| **v1.7.1** | December 16, 2026 | `MIKO_1.7.1_x64-setup.exe` | Always-On Auto-Listening (zero-cost local standby + automatic Gemini Live resume on speech until stop/sleep or Mic off), Smart Folder Opening (auto-locates Windows user folders + zero-LLM open folder fast-path), and Ultra-Simple Permissions & Safety (3 one-click trust presets, 5 plain-English categories w/ auto-save, plain-English popups + Always Allow button) |
| **v1.7.0** | December 16, 2026 | `MIKO_1.7.0_x64-setup.exe` | Detachable MIKO Workspace window with split-pane Research & Report Canvas (Rendered/Raw, Copy Formatted, Save `.md`, Open in Word, Pin, Auto-Open), shared safe Markdown renderer, spoken executive summaries & quadrant-aware smart contextual drawer |
| **v1.6.0** | December 16, 2026 | `MIKO_1.6.0_x64-setup.exe` | Gemini Live Real-Time Native Audio Voice Mode (`BidiGenerateContent` 16kHz/24kHz WebSocket, 8 voices, dynamic Live model discovery, native MIKO tool calling + Permissions Gate, Laptop Speaker Echo Guard & 25s idle auto-disconnect) |
| **v1.5.2** | December 16, 2026 | `MIKO_1.5.2_x64-setup.exe` | Native Windows Hands v2 (`mouse_drag`, horizontal `mouse_scroll`, `manage_window`, `list_displays`, DOM-only `ui_inspect`, `wait_for_ui` & Physical User-Mouse Takeover Guard) |
| **v1.5.1** | December 15, 2026 | `MIKO_1.5.1_x64-setup.exe` | 12 Glossy 3D Capsule Colorways & Dashboard `System -> Appearance` tab with 5-state live previews and Quick Settings sync |
| **v1.5.0** | December 15, 2026 | `MIKO_1.5.0_x64-setup.exe` | Local offline Silero VAD + openWakeWord ONNX with personal `"Hey MIKO"` voice enrollment, 18-language dynamic neural voice pickers & Speech Speed/Pitch customization |
| **v1.4.6** | December 15, 2026 | `MIKO_1.4.6_x64-setup.exe` | Zero-delay concurrent wake detection, echo-aware Voice Interrupt / Barge-In while speaking, zero-focus UIA browser tab closing & honest tool error reporting |
| **v1.4.5** | December 15, 2026 | `MIKO_1.4.5_x64-setup.exe` | Zero-LLM real-time desktop action fast-path, pre-cached neural `"Done."` TTS ack (`<15ms`), LLM single-action short-circuit, pre-warmed UIA/OCR worker, fast lossless OCR PNG encoding & lean prioritized skill catalog |
| **v1.4.4** | December 8, 2026 | `MIKO_1.4.4_x64-setup.exe` | Gemini `503`/`429` exponential backoff retry + clean errors, `gemini-3.5-flash-lite` default & ranked Model Picker, endless-thinking loop fixes, and drag-resizable Bento Drawer with persisted size |
| **v1.4.3** | December 8, 2026 | `MIKO_1.4.3_x64-setup.exe` | Live API-key Model Picker dropdown across Setup, Quick Settings & Dashboard + 15s bounded Connection Test |
| **v1.4.2** | December 8, 2026 | `MIKO_1.4.2_x64-setup.exe` | Persistent zero-gap WASAPI mic capture, `50ms` wake endpointing, rising wake chime & startup readiness countdown badge |
| **v1.4.1** | December 8, 2026 | `MIKO_1.4.1_x64-setup.exe` | Cutoff-proof 4-tier `search_web` cascade, temporal grounding & 3-tier resilient TTS (Edge → WinRT → SAPI) |
| **v1.4.0** | December 7, 2026 | `MIKO_1.4.0_x64-setup.exe` | Token Usage & Cost Analytics, FTS5 search & compaction, Proactive Local Scheduler, Auto-Skill Drafting & 4-group Dashboard sidebar |
| **v1.3.1** | December 7, 2026 | `MIKO_1.3.1_x64-setup.exe` | Offline Windows WinRT OCR clicking (`click_text`, `find_text_on_screen`), 2-stage vision grounding, click verification & DPI-aware Electron UIA |
| **v1.3.0** | December 6, 2026 | `MIKO_1.3.0_x64-setup.exe` | Warm UIA Worker, `fetch_webpage`, SSE streaming bubble, parallel read-only tools, 5-layer permission guardrails & 111-connector MCP Hub |
| **v1.2.0** | December 5, 2026 | `MIKO_1.2.0_x64-setup.exe` | Self-Learning Reflection Engine, 4-layer Guardrails, Right-Side Live Thinking Panel, Verified Focus Safety & Instant Task Stop |
| **v1.1.0** | December 4, 2026 | `MIKO_1.1.0_x64-setup.exe` | Signed Minisign auto-updater (`latest.json`) and Bento Companion Drawer UI |
| **v1.0.0** | December 3, 2026 | `MIKO_1.0.0_x64-setup.exe` | Initial native Rust + Tauri v2 release |
