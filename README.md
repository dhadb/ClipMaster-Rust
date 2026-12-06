<p align="center">
  <img src="public/icon.png" width="96" alt="ClipMaster Logo" />
</p>

<h1 align="center">ClipMaster Rust</h1>

<p align="center">
  <strong>轻量级 Windows 本地隐私剪贴板管理器（Rust + Tauri v2 原生重构版）</strong>
</p>

<p align="center">
  事件驱动零轮询 · SQLite WAL 本地加密 · 毫秒级快速粘贴 · 兼容 Electron 版历史数据导入
</p>

---

## 核心特性

- **极致轻量**：基于 Rust + Tauri v2（复用 Windows WebView2），Release 独立单文件仅 **~7.4 MB**，内存占用极低。
- **原生 Win32 零轮询内核**：
  - `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`) 实时监听文本、HTML、RTF、资源管理器文件列表 (`CF_HDROP`) 与图片 (`PNG` / `CF_DIBV5` / `CF_DIB`)，空闲 0% CPU；
  - `SetWinEventHook` 实时追踪前台窗口与工作区，彻底摆脱 PowerShell 轮询；
  - 原生 `SetForegroundWindow` + `SendInput` 毫秒级快速粘贴，支持 `Shift + Enter` 无格式纯文本粘贴。
- **本地加密与高可靠存储**：
  - 独立存储于 `%AppData%\ClipMaster-Rust\`，采用 **SQLite WAL 原子事务 + Windows DPAPI / AES-256-GCM** 字段级与图片级加密；
  - 支持对原 [ClipMaster (Electron 版)](https://github.com/dhadb/ClipMaster) 数据的**只读安全导入**（原生解密 `v10` / `CMENC1v10` 加密历史与图片，绝不修改原目录任何文件），并兼容 JSON 元数据备份导入导出。
- **双工作区精致交互**：
  - **快速粘贴模式**：紧凑命令面板、搜索框内直接 `↑`/`↓` 选择与 `Enter` 秒贴、`Alt+1..9` 序号直达、`Space` 悬浮速览；
  - **三栏资料库模式**：左侧导航与工作区自动分组、中间日期分组卡片流、右侧类型专属富交互检查器（色板 HEX/RGB/HSL 复制、JSON 格式化/压缩、链接追踪参数净化、Markdown 渲染预览、图片另存为 PNG、行内编辑标签与工作区）。
- **隐私守护与个性化**：
  - 自动拦截凭据/API Key/JWT、银行卡号（Luhn 校验）与 18 位身份证号；支持应用黑名单、线性时间正则表达式忽略与分时段/当前应用暂停；
  - 内置 8 套精调主题、5 套独立强调色、Windows 11 云母/亚克力磨砂特效与列表密度调节。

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

# 构建 Release 独立可执行文件（输出到 src-tauri/target/release/clipmaster-rust.exe）
pnpm exec tauri build --no-bundle

# 构建 Windows NSIS 安装包
pnpm run tauri:build
```

## License

[MIT](LICENSE)
