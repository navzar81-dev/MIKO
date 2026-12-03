# MIKO (Pure Rust · Tauri v2 Edition)

**MIKO** is an ultra-lightweight (~4.9 MB Windows installer), open-source desktop AI assistant built with **Rust + Tauri v2**. It sits cleanly below your camera notch (or anywhere you drag it on screen) with a glossy 3D Two-Eyes mascot, orbiting state borders, hands-free voice, persistent SQLite memory, built-in Windows PC tools, and a Nordic Slate & Sage Dashboard.

---

## Key Highlights

* **Tiny Native Footprint**: ~4.9 MB NSIS installer (`MIKO_1.0.0_x64-setup.exe`), zero Python runtime required, instant startup via Windows WebView2.
* **3D Glossy Two-Eyes Mascot**:
  * **Idle**: Calm neutral rim with natural blinking.
  * **Listening**: Orbiting Sage (`#34d399`).
  * **Thinking**: Orbiting Amber (`#fbbf24`).
  * **Acting (Tools)**: Orbiting Warm Coral (`#fb7185`).
  * **Speaking**: Orbiting Glacier Sky (`#38bdf8`).
* **Hands-Free Voice & Multi-Lingual Support**:
  * Native WASAPI mic capture (`cpal`) with adaptive ambient noise floor and phonetic wake phrases (`"Hey Miko"`, `"Miko Wake Up"`, `"Wake Up Buddy"`).
  * Microsoft Edge Neural Voices (`msedge-tts` + `rodio` playback) with auto-script language matching (`en-US`, `hi-IN`, `ar-AE`, `es-ES`, `fr-FR`, `de-DE`, `ja-JP`) and Windows SAPI fallback.
  * Instant interruption via **⏹** or `Esc`.
* **Multi-Provider AI Brain**: Hot-swap **Gemini**, **OpenAI**, **Anthropic**, **Ollama (local)**, or custom OpenAI-compatible endpoints.
* **Persistent SQLite Memory & Dashboard**: Bundled `rusqlite` stores conversation history and facts in `%USERPROFILE%\.miko-rust\miko_memory.db`, browsable from the `960×640` Dark/Light Dashboard.
* **Built-in PC Tools & Privacy-First Vision**: File read/write/list, PowerShell, web search, app/URL launcher, CPU/RAM info, clipboard, bundled skills (`bundled_skills/`), and `see_screen` guarded by a native Windows Yes/No permission pop-up.

---

## Architecture

```text
miko-rust/
├── bundled_skills/           # Built-in SKILL.md playbooks
├── ui/                       # Tauri WebView2 frontend (3D pill, Setup Wizard, Dashboard)
└── src-tauri/
    ├── Cargo.toml            # Rust dependencies (tauri v2, reqwest, rusqlite, cpal, msedge-tts, rodio, xcap)
    ├── tauri.conf.json       # Main notch overlay + pre-declared Dashboard window
    ├── capabilities/         # Tauri v2 window/event permissions
    ├── icons/                # 3D glossy Two-Eyes Windows .ico
    └── src/
        ├── lib.rs            # Tauri commands, global Ctrl+Space, wake & conversation loops
        ├── llm.rs            # Multi-provider tool-calling & multimodal vision router
        ├── voice.rs          # WASAPI mic VAD, wake-phrase matcher, msedge-tts + rodio
        ├── memory.rs         # SQLite conversation & fact store
        ├── tools.rs          # Windows PC tools + MessageBoxW screen vision
        ├── skills.rs         # Skill indexer (bundled_skills + ~/.agents/skills)
        └── config.rs         # Persistent config (%USERPROFILE%\.miko-rust\config.json)
```

---

## Quick Start (Build from Source)

### Prerequisites
* **Windows 10 / 11** (WebView2 Runtime)
* **Rust** (`rustup` / `cargo` 1.80+)
* **Node.js 20+** (for `@tauri-apps/cli`)

```powershell
git clone <your-repo-url>
cd miko-rust
npm install

# Run unit tests
cargo test --manifest-path src-tauri\Cargo.toml --release

# Build standalone Windows NSIS installer
npm run build
```

The installer is generated at `src-tauri\target\release\bundle\nsis\MIKO_1.0.0_x64-setup.exe`.

---

## Shortcuts
* **`Ctrl + Space`**: Toggle MIKO drawer open/closed.
* **`Esc`**: Stop MIKO from speaking immediately.
* **Hover Pill → `×`**: Quick exit.

---

## License
[Apache-2.0](LICENSE)
