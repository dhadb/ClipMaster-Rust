<p align="center">
  <img src="public/icon.png" width="104" alt="ClipMaster Logo" />
</p>

<h1 align="center">ClipMaster Rust</h1>

<p align="center">
  <strong>Lightweight Local-First Privacy Clipboard Manager for Windows (Rust + Tauri v2)</strong>
</p>

<p align="center">
  <a href="https://github.com/dhadb/ClipMaster-Rust/releases/latest"><strong>Download for Windows</strong></a>
  ·
  <a href="README.md">简体中文</a>
  ·
  <a href="https://github.com/dhadb/ClipMaster-Rust/releases">Releases</a>
  ·
  <a href="LICENSE">MIT License</a>
</p>

<p align="center">
  <img src="https://img.shields.io/github/v/release/dhadb/ClipMaster-Rust?label=version&color=6d5dfc" alt="Version" />
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0ea5e9" alt="Platform" />
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-f97316" alt="Rust + Tauri v2" />
  <img src="https://img.shields.io/badge/installer-2.85%20MB-22c55e" alt="Installer Size" />
  <img src="https://img.shields.io/badge/privacy-local--first-10b981" alt="Local First" />
</p>

---

## Overview

**ClipMaster Rust** is a lightweight, local-first clipboard manager for Windows built with **Rust, Tauri v2, native Win32 APIs, and an encrypted SQLite WAL storage engine**. Everything stays strictly on your machine with zero cloud sync or telemetry—packing a **2.85 MB installer** (**7.38 MB standalone portable binary**), zero-polling clipboard capture, and sub-5ms quick paste.

## Key Features

- **Ultra-Lightweight**: Built on Rust + Tauri v2 (reusing Windows WebView2)—**2.85 MB NSIS installer**, **7.38 MB portable exe**, and minimal idle RAM footprint.
- **Zero-Polling Native Win32 Core**:
  - Event-driven clipboard monitoring via `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`) for plain text, HTML, RTF, Explorer file lists (`CF_HDROP`), and images (`PNG` / `CF_DIBV5` / `CF_DIB`) at 0% idle CPU;
  - Real-time foreground application & workspace tracking via `SetWinEventHook` without spawning external scripts;
  - Direct `SetForegroundWindow` + `SendInput` instant quick paste, including `Shift + Enter` for **Paste as Plain Text**.
- **Encrypted Local Storage & Legacy Compatibility**:
  - Stored independently in `%AppData%\ClipMaster-Rust\` using **SQLite WAL atomic transactions** with **Windows DPAPI + AES-256-GCM** encryption for both records and cached images;
  - Built-in **strictly read-only importer** for existing [ClipMaster (Electron)](https://github.com/dhadb/ClipMaster) databases and encrypted image caches (`v10` / `CMENC1v10`) without ever modifying legacy files, plus compatible JSON metadata import/export.
- **Dual-Mode Modern Workspace**:
  - **Quick Paste Mode**: Compact Spotlight-style palette with seamless `↑`/`↓` navigation straight from the search box, `Enter` instant paste, `Alt+1..9` direct paste, and `Space` Quick Look modal;
  - **Three-Column Library Mode**: Workspace navigation rail, date-grouped card stream, and a type-aware rich inspector (interactive Color swatches with HEX/RGB/HSL copy, JSON pretty/minify copy, tracking-parameter URL cleaner, Markdown raw/rendered toggle, Save Image as PNG, inline tags & workspace editing).
- **Privacy Guard & Personalization**:
  - Automatically skips sensitive secrets (API keys, JWTs, private keys), payment cards (Luhn check), and national ID numbers; supports per-app blocklist, linear-time regex ignore rules, and timed / current-app pause;
  - 8 handcrafted themes, 5 accent palettes, Windows 11 Mica/Acrylic vibrancy toggle, list density controls, and full Chinese / English UI support.

## Quick Start

1. Download from [Releases](https://github.com/dhadb/ClipMaster-Rust/releases/latest):
   - **Windows Installer**: `ClipMaster-Rust-Setup-<version>.exe` (~2.85 MB)
   - **Portable Executable**: `ClipMaster-Rust-Portable-<version>.exe` (~7.38 MB, no installation required)
2. *(Optional)* Verify integrity with `checksums.sha256`:
   ```powershell
   Get-FileHash -Algorithm SHA256 .\ClipMaster-Rust-Setup-1.0.0.exe
   ```
3. Launch ClipMaster. If existing local ClipMaster data is detected, you can safely import it read-only in one click.

## Keyboard Shortcuts

| Shortcut | Action | Notes |
| --- | --- | --- |
| `Alt + Shift + V` | Toggle Quick Paste panel | Switchable to `Ctrl + Shift + V` in Settings → Hotkeys |
| `Alt + Shift + F` | Open & focus search | Switchable to `Ctrl + Shift + F` |
| `Alt + Shift + Delete` | Clear unprotected history | Switchable to `Ctrl + Shift + Delete` |
| `↑` / `↓` | Select previous / next item | Works directly while typing in the search bar |
| `Enter` / `Shift + Enter` | Quick Paste / Paste Plain Text | Auto-pastes into the previous active window in Quick mode |
| `Alt + 1` – `Alt + 9` | Instant paste Nth item | Top 9 items in Quick Paste mode |
| `Space` | Quick Look full preview | Press `Space` or `Esc` to close |
| `Ctrl + F` / `Ctrl + K` | Focus command search | Supports fuzzy, offline Pinyin, `#tag`, `type:`, `is:`, `app:` |
| `Ctrl + N` | New custom snippet | Save reusable text, templates, or commands |

## Development & Build

### Prerequisites

- Rust 1.80+ & Cargo
- Node.js 20+ & pnpm
- Windows 10 / 11 (with WebView2)

### Commands

```powershell
# Install frontend dependencies
pnpm install

# Start development mode with hot reload
pnpm run tauri:dev

# Typecheck & run tests
pnpm run typecheck
pnpm test
cargo test --manifest-path .\src-tauri\Cargo.toml

# Build standalone portable executable (src-tauri/target/release/clipmaster-rust.exe)
pnpm exec tauri build --no-bundle

# Build Windows NSIS installer
pnpm run tauri:build
```

## License

[MIT](LICENSE)
