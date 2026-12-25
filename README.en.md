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
  <a href="docs/DISTRIBUTION_AND_SIGNING.md">Distribution & Signing</a>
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

**ClipMaster Rust** is a lightweight, 100% local-first privacy clipboard manager for Windows built with **Rust, Tauri v2, native Win32/WinRT APIs, and an encrypted SQLite WAL engine**. It runs fully offline with zero cloud servers and spans daily productivity, zero-cloud encrypted privacy/sync, and developer/AI workflow automation.

## Key Features

### 1. High-Signal UI v2 & Performance Architecture
- **Raycast × Linear Desktop Craft**: Built with Radix UI, Framer Motion, Sonner, Recharts, and Prism featuring virtualized lists, sticky date headers, 8 themes + 5 accent palettes, Windows 11 Mica/Acrylic vibrancy, and bilingual Chinese/English UI.
- **Studio Inspector**: Syntax-highlighted code with line numbers, Color Studio with WCAG contrast & 5-shade tonal strip, OTP cards, Markdown preview, checkerboard image canvas, and 24-hour activity charts.
- **Incremental Delta IPC, Lazy Rich Fields & Zero-Copy `Arc` History**: Single-item `history-delta` events replace full-list broadcasts; in-memory history uses `Vec<Arc<ClipboardItem>>` with an incremental pre-normalized search index and lazy-loaded HTML/RTF blobs.

### 2. Daily Productivity Engines
- **Global Text Expander**: Attach triggers (e.g. `;email`, `;review`, `;sig`) with date arithmetic (`{{date+7d}}`), nested snippets (`{{snippet:sig}}`), `{{cursor}}` caret placement, automatic clipboard restore, optional Space/Tab delimiter confirmation, and IME composition guard.
- **Pin to Screen & Color Eyedropper**: Pin captured regions or history cards as borderless floating topmost windows (wheel zoom, opacity, double-click copy); live 11×11 magnifying loupe color picker integrated with Color Studio (WCAG + OKLCH).
- **Structured Inspector & Advanced Search**: Filterable CSV/TSV table preview (export to Markdown / SQL INSERT), collapsible JSON tree with JSONPath copy, sandboxed HTML preview; search supports `-` negation, time bounds (`after:` / `before:` / `7d` / `24h` / `today`), `/regex/i`, and `domain:` / `url:` filters.
- **Bulk Merge Copy / 2-Item Diff / Native Drag-Out**: Merge selected items by newline, blank line, comma, or Markdown list; diff exactly 2 items line-by-line via LCS; drag text, images, or file lists directly out of ClipMaster (`DoDragDrop`) into chat apps, browsers, or Explorer.
- **UIPI Elevation Detection & Per-App Paste Rules**: Detects elevated targets before pasting and emits a clear manual-paste toast when blocked; configure per-process paste strategies (`Ctrl+V`, `Ctrl+Shift+V`, `Shift+Insert`, `Type-as-Keys`) and custom Context Paste rules for Mintty, PuTTY, RDP, or restricted inputs.
- **OCR Language Picker, Region Screen Capture, QR & On-Demand LAN Transfer**: Select any installed Windows WinRT `Media.Ocr` language pack; capture any region for OCR, pin, eyedropper, QR, or redaction; offline QR SVG generation plus strictly zero-persistent-port phone ↔ PC LAN transfer (one-time token, stops on close, 10-min idle auto-stop).
- **Smart Actions (`Tab`) & Paste Queue**: cURL → fetch / Python requests, Cron explainer, HTML → Markdown, line dedupe/sort/SQL IN, HEX/RGB/HSL/OKLCH conversion, JSON → TS/Rust/YAML, JWT/Base64/URL/PDF reflow, and shared `WH_KEYBOARD_LL` auto-advance paste queue.

### 3. Local-First Privacy Moat & Zero-Cloud Sync
- **Text Redaction & Screenshot OCR Auto-Masking**: 10 built-in redaction categories plus custom Rust regex rules; `Ctrl + Shift + R` redacts & pastes globally; detect sensitive regions on screenshots and mask them (mosaic / blur / solid).
- **Sensitive Clipboard Auto-Clear & Burn-After-Read**: Clears the OS clipboard via `EmptyClipboard()` N seconds after copying OTPs or redacted output (only if untouched); one-click 30s burn-after-read copy and live countdown pill in the status bar.
- **SourceURL & Window Title Awareness**: Extracts `CF_HTML SourceURL` and `GetWindowTextW` with zero browser extension; supports one-click source reopening, Markdown quote generation, and domain/window-title privacy exclusions or Copy-Time rules.
- **Windows Hello / PIN App Lock & Cryptographic Vault (`CMVT1`)**: Vault items and images use a dedicated PBKDF2-HMAC-SHA256 (300,000 iters) wrapped DEK (`CMVT1`), zeroized in memory on lock; Windows Hello unlocks only the main app gate by default (opt-in toggle for Vault convenience). Vault items are strictly excluded from history, search, text expander, CLI/MCP, and sync.
- **Encrypted Backups (`.cmbackup`) & Zero-Cloud Folder Sync (`.cmsync`)**: Passphrase-encrypted `.cmbackup` archives; `.cmsync` supports peer cleanup, opt-in content-addressed small-image blobs (`blobs/*.cmblob`), opt-in encrypted rule config sync (excluding local scripts, PINs, paths, and hotkeys), and `ReadDirectoryChangesW` watching (500ms debounce).
- **True Portable Mode & Atomic Self-Update**: Place `portable.flag`, keep a `portable-data/` folder beside the executable, or launch with `--portable`; SHA-256-verified in-place atomic replace-and-restart for portable builds.

### 4. Developer & AI Workflow Extensions
- **Copy-Time Auto Rules**: Match newly captured text by source app, content type, and validated Rust regex to auto-tag, assign workspace, pin/favorite, move to Vault, schedule auto-clear, or apply safe built-in transforms.
- **Custom Transform Chains & Opt-In Local Scripts**: Compose multi-step regex/built-in chains in the `Tab` menu; optionally enable user-initiated local script executables (off by default, no shell wrapper, `CREATE_NO_WINDOW`, stdin → stdout, timeout kill, 2 MiB output cap).
- **Local Developer CLI & Offline MCP Server (`clipmaster-cli`)**: Bundled in NSIS setup, portable `.zip`, and Scoop `bin`; supports `get`, `paste`, `watch`, PowerShell completions, and an offline stdio MCP server (`clipmaster-cli mcp`) with mandatory redaction and Vault exclusion:

```powershell
cat log.txt | clipmaster-cli redact
clipmaster-cli template render "Hi {{input:name}} on {{date}}" --var name=Dev
clipmaster-cli list --limit 10 --json
clipmaster-cli search "token" --limit 10 --json
clipmaster-cli get <id> --redact
clipmaster-cli paste --redact
clipmaster-cli watch --json --redact
clipmaster-cli completions powershell | Out-String | Invoke-Expression
clipmaster-cli mcp
echo "secret" | clipmaster-cli copy --redact --stdin
```

## Keyboard Shortcuts

| Shortcut | Action | Notes |
| --- | --- | --- |
| `Alt + Shift + V` | Toggle Quick Paste | Switchable to `Ctrl + Shift + V` in Settings → Shortcuts |
| `Alt + Shift + F` | Open & focus search | Switchable to `Ctrl + Shift + F` |
| `Ctrl + Shift + R` | Global Redact & Paste | Redacts clipboard, pastes, and schedules auto-clear |
| `Alt + Shift + Delete` | Clear unprotected history | Preserves pinned, favorited, and Vault items |
| `↑` / `↓` | Select previous / next item | Works directly inside the search input |
| `Enter` / `Shift + Enter` | Quick Paste / Plain Text | Honors per-app paste method rules |
| `Tab` | Smart Actions Menu | Built-ins, custom chains, and opt-in scripts |
| `Space` | Quick Look modal | Press `Space` or `Esc` to close |
| `Alt + 1` – `Alt + 9` | Instant paste Nth item | Top 9 items in Quick Paste mode |
| `Ctrl + F` / `Ctrl + K` | Focus search | Fuzzy, Pinyin, `#tag`, `type:`, `is:`, `has:ocr`, `has:template`, `has:trigger` |
| `Ctrl + N` | New snippet / dynamic template | Variable chips, trigger keyword, and AI presets |

## Distribution & Installation

- **GitHub Releases**: Ships Windows `x64` and `arm64` installers (`*-setup.exe`), standalone portables (`*-portable.exe`), and portable zips bundling `clipmaster-cli.exe` + `portable.flag` (`*-portable.zip`), verified with `checksums.sha256`.
- **Real WebView2 E2E Smoke**: `pnpm run test:e2e:webview2` (requires `tauri-driver` + `msedgedriver`), wired as a non-blocking CI job.
- **Scoop / Winget & Code Signing**: Release workflows auto-generate Scoop portable and Winget 1.6.0 manifests; setup steps for SignPath Foundation, Azure Trusted Signing, Scoop bucket hosting, and `WINGET_TOKEN` are in [docs/DISTRIBUTION_AND_SIGNING.md](docs/DISTRIBUTION_AND_SIGNING.md).

## Development & Build

```powershell
# Install dependencies
pnpm install

# Start dev mode
pnpm run tauri:dev

# Verify frontend & Rust
node scripts/check-version.mjs
pnpm run format:check
pnpm run lint
pnpm run typecheck
pnpm run test:coverage
pnpm run test:e2e
pnpm run build
pnpm run check:bundle
cargo fmt --manifest-path .\src-tauri\Cargo.toml --all -- --check
cargo clippy --manifest-path .\src-tauri\Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path .\src-tauri\Cargo.toml --lib

# Build local CLI
cargo build --manifest-path .\src-tauri\Cargo.toml --bin clipmaster-cli

# Build portable executable / Windows NSIS installer
pnpm exec tauri build --no-bundle
pnpm run tauri:build
```

## License

[MIT](LICENSE)
