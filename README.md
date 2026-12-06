<p align="center">
  <img src="public/icon.png" width="104" alt="ClipMaster Logo" />
</p>

<h1 align="center">ClipMaster Rust</h1>

<p align="center">
  <strong>轻量级 Windows 本地隐私剪贴板管理器 · Lightweight Local-First Clipboard Manager</strong>
</p>

<p align="center">
  <a href="https://github.com/dhadb/ClipMaster-Rust/releases/latest"><strong>下载 Windows 安装包</strong></a>
  ·
  <a href="README.en.md">English</a>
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

## 简介

**ClipMaster Rust** 是基于 **Rust + Tauri v2 + Win32 原生 API + SQLite WAL 加密引擎** 构建的轻量级 Windows 本地优先剪贴板管理器。全程离线运行、不上传云端，安装包仅 **2.85 MB**（免安装便携版 **7.38 MB**），实现零轮询即时捕获与毫秒级快速粘贴。

## 核心特性

- **极致轻量**：基于 Rust + Tauri v2（复用 Windows 内置 WebView2），安装包仅 **2.85 MB**、便携版 **7.38 MB**，常驻内存极低。
- **原生 Win32 零轮询内核**：
  - `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`) 纯事件驱动捕获文本、HTML、RTF、资源管理器文件列表 (`CF_HDROP`) 与图片 (`PNG` / `CF_DIBV5` / `CF_DIB`)，空闲 0% CPU；
  - `SetWinEventHook` 实时感知前台窗口与工作区，彻底摆脱外部脚本轮询；
  - 原生 `SetForegroundWindow` + `SendInput` 毫秒级自动粘贴，支持 `Shift + Enter` 无格式纯文本粘贴。
- **高可靠本地加密存储**：
  - 独立存储于 `%AppData%\ClipMaster-Rust\`，采用 **SQLite WAL 原子事务 + Windows DPAPI / AES-256-GCM** 字段级与图片级加密；
  - 支持对原 [ClipMaster (Electron 版)](https://github.com/dhadb/ClipMaster) 数据的**只读安全导入**（原生解密 `v10` / `CMENC1v10` 加密历史与图片缓存，不修改原目录任何文件），同时兼容 JSON 元数据备份导入导出。
- **双工作区精致交互**：
  - **快速粘贴模式**：紧凑命令面板、搜索框内直接 `↑`/`↓` 选择与 `Enter` 秒贴、`Alt+1..9` 序号直达、`Space` 悬浮速览；
  - **三栏资料库模式**：左侧导航与工作区自动分组、中间日期分组卡片流、右侧类型专属富交互检查器（色板 HEX/RGB/HSL 一键复制、JSON 格式化/压缩、链接追踪参数净化、Markdown 渲染预览、图片另存为 PNG、行内编辑标签与工作区）。
- **隐私守护与个性化**：
  - 自动跳过凭据/API Key/JWT、银行卡号（Luhn 校验）与 18 位身份证号；支持应用黑名单、线性时间正则忽略规则与分时段/当前应用暂停；
  - 内置 8 套精调主题、5 套独立强调色、Windows 11 云母/亚克力磨砂特效与列表密度调节，支持中英文界面切换。

## 快速开始

1. 前往 [Releases](https://github.com/dhadb/ClipMaster-Rust/releases/latest) 下载：
   - **Windows 安装包**：`ClipMaster-Rust-Setup-<version>.exe`（约 2.85 MB）
   - **免安装便携版**：`ClipMaster-Rust-Portable-<version>.exe`（约 7.38 MB，双击即用）
2. （可选）使用 `checksums.sha256` 校验安装包完整性：
   ```powershell
   Get-FileHash -Algorithm SHA256 .\ClipMaster-Rust-Setup-1.0.0.exe
   ```
3. 启动后，如本机存在原有 ClipMaster 数据，可按顶部引导一键只读安全导入。

## 快捷键

| 快捷键 | 功能 | 说明 |
| --- | --- | --- |
| `Alt + Shift + V` | 唤起快速粘贴面板 | 可在「设置 → 全局快捷键」一键切换为 `Ctrl + Shift + V` |
| `Alt + Shift + F` | 打开并聚焦搜索 | 可切换为 `Ctrl + Shift + F` |
| `Alt + Shift + Delete` | 清理未置顶、未收藏历史 | 可切换为 `Ctrl + Shift + Delete` |
| `↑` / `↓` | 上下切换选中记录 | 光标在搜索框内也可直接使用 |
| `Enter` / `Shift + Enter` | 快速粘贴 / 无格式纯文本粘贴 | 快速粘贴模式下自动回贴原窗口 |
| `Alt + 1` ~ `Alt + 9` | 序号直达秒贴 | 快速粘贴列表前 9 条 |
| `Space` | 悬浮速览完整内容 | 再次按 `Space` 或 `Esc` 关闭 |
| `Ctrl + F` / `Ctrl + K` | 聚焦搜索框 | 支持模糊匹配、离线拼音、`#标签`、`type:`、`is:`、`app:` |
| `Ctrl + N` | 新建常用片段 | 快速收藏常用文本或命令 |

## 开发与构建

### 环境要求

- Rust 1.80+ & Cargo
- Node.js 20+ & pnpm
- Windows 10 / 11（内置 WebView2）

### 常用命令

```powershell
# 安装前端依赖
pnpm install

# 启动热更新开发模式
pnpm run tauri:dev

# 类型检查与测试
pnpm run typecheck
pnpm test
cargo test --manifest-path .\src-tauri\Cargo.toml

# 构建便携版（输出到 src-tauri/target/release/clipmaster-rust.exe）
pnpm exec tauri build --no-bundle

# 构建 Windows NSIS 安装包
pnpm run tauri:build
```

## License

[MIT](LICENSE)
