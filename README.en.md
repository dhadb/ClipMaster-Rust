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
  <img src="https://img.shields.io/badge/UI-v2%20Raycast%20%C3%97%20Linear-8b5cf6" alt="UI v2" />
  <img src="https://img.shields.io/badge/privacy-local--first-10b981" alt="Local First" />
</p>

---

## Overview

**ClipMaster Rust** is an ultra-lightweight, 100% local-first clipboard manager for Windows built with **Rust, Tauri v2, native Win32/WinRT APIs, and an encrypted SQLite WAL engine**. Version **2.0.0** introduces a complete **UI v2 redesign (Raycast × Linear aesthetic)** together with five native offline productivity engines.

## Key Features

### Redesigned UI v2 (Raycast × Linear)
- Rebuilt with **Radix UI + Framer Motion + Sonner + Recharts + Prism** featuring borderless high-signal rows, sticky date headers, and fluid micro-interactions.
- **Studio Inspector**: Syntax-highlighted code blocks with line numbers, Color Studio with WCAG contrast & 5-shade tonal strip, OTP cards, Markdown preview, checkerboard image canvas, and Recharts 24-hour activity area charts.
- **8 Calibrated Themes + 5 Accent Palettes** with Windows 11 Mica/Acrylic vibrancy and full Chinese / English support.

### Five Native Offline Power Engines
1. **Zero-Bloat Offline Image OCR**: Uses Windows native WinRT `Media.Ocr` with zero extra runtime weight. Automatically extracts & encrypts text from screenshots so you can search images by keyword or Pinyin (`has:ocr`) and copy image text in one click.
2. **One-Click Privacy Redactor (`Ctrl + Shift + R`)**: Locally masks 10 sensitive categories (private keys, JWTs, API keys, passwords, Luhn payment cards, ID numbers, emails, phones, IPv4, user paths) with a red/green side-by-side diff modal—safe for sharing logs/code with AI tools or teammates.
3. **Context-Aware Smart Paste**: Adapts formatting to the active target app—strips rich HTML in chat apps (WeChat/Feishu/QQ), cleans PDF line-breaks and normalizes Windows paths in IDEs/terminals, and auto-saves pasted screenshots as `![img](assets/clip-xxxx.png)` in Obsidian/Typora/Notion, plus smart context ranking.
4. **Smart Actions Pipeline (`Tab`)**: Instant local Rust transforms—Unix timestamp ↔ date, JSON → TypeScript / Rust Struct / YAML, URL tracker stripping (with optional on-copy auto-clean), JWT decoding with expiration status, Base64/URL encode-decode, and PDF reflow + CJK spacing.
5. **Auto-Advance Paste Queue & Dynamic Prompt Templates**: Select multiple items to start an on-demand `WH_KEYBOARD_LL` paste queue where every `Ctrl + V` advances to the next entry; build reusable prompt templates with `{{clipboard}}`, `{{clipboard_redacted}}`, `{{date}}`, `{{datetime}}`, `{{uuid}}`, and `{{app}}`.

### Native Core & Local Security
- **Zero-Polling Win32 Core**: Event-driven `AddClipboardFormatListener` capture, `SetWinEventHook` foreground tracking, and sub-5ms `SendInput` quick paste.
- **Encrypted SQLite WAL + Legacy Importer**: Stored independently in `%AppData%\ClipMaster-Rust\` (Windows DPAPI + AES-256-GCM) with a strictly read-only importer for existing [ClipMaster (Electron)](https://github.com/dhadb/ClipMaster) databases and encrypted image caches.

## Keyboard Shortcuts

| Shortcut | Action | Notes |
| --- | --- | --- |
| `Alt + Shift + V` | Toggle Quick Paste | Switchable to `Ctrl + Shift + V` in Settings → Shortcuts |
| `Alt + Shift + F` | Open & focus search | Switchable to `Ctrl + Shift + F` |
| `Ctrl + Shift + R` | Global Redact & Paste | Redacts current clipboard and pastes immediately |
| `Alt + Shift + Delete` | Clear unprotected history | Switchable to `Ctrl + Shift + Delete` |
| `↑` / `↓` | Select previous / next item | Works directly inside the search input |
| `Enter` / `Shift + Enter` | Quick Paste / Paste Plain Text | Auto-pastes into the previous window in Quick mode |
| `Tab` | Open Smart Actions Pipeline | Live transform preview & instant paste |
| `Space` | Quick Look modal | Press `Space` or `Esc` to close |
| `Alt + 1` – `Alt + 9` | Instant paste Nth item | Top 9 items in Quick Paste mode |
| `Ctrl + F` / `Ctrl + K` | Focus search | Supports fuzzy, Pinyin, `#tag`, `type:`, `is:`, `has:ocr`, `has:template` |
| `Ctrl + N` | New snippet / dynamic template | Includes variable chips & starter AI prompts |

## Development & Build

```powershell
# Install dependencies
pnpm install

# Start UI v2 dev server with Tauri
pnpm run tauri:dev

# Typecheck & run tests
pnpm run typecheck
pnpm run typecheck:v2
pnpm test
cargo test --manifest-path .\src-tauri\Cargo.toml

# Build standalone portable executable
pnpm exec tauri build --no-bundle

# Build Windows NSIS installer
pnpm run tauri:build
```

## License

[MIT](LICENSE)
