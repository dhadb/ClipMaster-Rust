# ClipMaster Rust 2.4.0

## 下载与校验 / Downloads & Verification

- 安装版 / Windows Installer: `ClipMaster_2.4.0_x64-setup.exe` / `ClipMaster_2.4.0_arm64-setup.exe`
- 单文件便携版 / Standalone Portable: `ClipMaster_2.4.0_x64-portable.exe` / `ClipMaster_2.4.0_arm64-portable.exe`
- 便携压缩包（含 `clipmaster-cli.exe` + `portable.flag`）/ Portable Zip: `ClipMaster_2.4.0_x64-portable.zip` / `ClipMaster_2.4.0_arm64-portable.zip`
- 校验 / Checksums: `checksums.sha256`（`sha256sum -c checksums.sha256` 或 PowerShell `Get-FileHash -Algorithm SHA256`）

## 中文

本版本是 ClipMaster Rust 的重大安全、性能与生产力升级，覆盖离线 MCP Server、Vault 独立密钥加密隔离（`CMVT1`）、贴图置顶与吸管取色、局域网扫码快传、`.cmsync` 配置同步、ARM64 原生构建矩阵及全链路安全审查加固。

### AI / 开发者工作流与网页出处感知
- **离线 stdio MCP Server（`clipmaster-cli mcp`）**：暴露 `clipboard_list`、`clipboard_search`（仅匹配脱敏文本防盲探测）、`clipboard_get_redacted`、`clipboard_copy` 与 `template_render`，默认强制脱敏并屏蔽 Vault 与全应用锁状态。
- **`clipmaster-cli` 正式随包分发**：新增 `get`、`paste`、`watch` 与 PowerShell 补全，已纳入 NSIS 安装包（附可选写入 User `PATH` 钩子）、便携 `.zip` 与 Scoop `bin`。
- **网页出处（`CF_HTML SourceURL`）与窗口标题感知**：零浏览器插件采集网页 URL 与窗口标题，支持一键回跳原网页、Markdown 引用复制及域名/窗口标题隐私排除与自动规则。

### 生产力、检查器与跨设备体验
- **贴图置顶（Pin to Screen）与吸管取色**：支持框选截屏或历史卡片置顶为无边框浮窗（滚轮缩放、透明度调节、双击复制）；吸管模式带 11×11 放大镜并联动 WCAG / OKLCH 色板。
- **Text Expander 与高级搜索升级**：支持展开后恢复剪贴板、`{{cursor}}` 光标定位、`{{date+7d}}` 日期运算、`{{snippet:...}}` 嵌套、空格/Tab 确认触发及 IME 防误触；搜索支持 `-` 反选、时间范围、`/regex/i`、`domain:`/`url:`。
- **结构化检查器 & 开发者微转换**：CSV/TSV 可筛选表格（转 MD / SQL INSERT）、JSON 折叠树与 JSONPath 复制、带严格 CSP 的安全 HTML 沙箱预览；新增 cURL → fetch/Python requests、Cron 解析、HTML → MD、行去重/排序/SQL IN、HEX/RGB/HSL/OKLCH 互转。
- **零常驻端口局域网扫码快传 & `.cmsync` 规则配置同步**：临时令牌 HTTP 快传关窗/托盘/锁屏即停、10 分钟空闲自停；`.cmsync` 可选加密同步自定义脱敏/自动/粘贴规则（自动排除本地脚本/PIN/路径/热键）。

### 底层安全、性能与多架构
- **零拷贝 `Vec<Arc<ClipboardItem>>` 历史 & 懒加载富文本**：增量预规范化检索索引 + 大 HTML/RTF 按需加载，显著降低高频操作开销。
- **Vault `CMVT1` 独立密钥加密隔离**：采用 300,000 轮 PBKDF2-HMAC-SHA256 独立包裹 Vault DEK，锁定时 `Zeroizing` 擦除；默认仅主应用门禁支持 Windows Hello（可选 `vaultAllowWindowsHello`）。
- **ARM64 构建矩阵与 WebView2 E2E**：新增 `windows-11-arm`（`aarch64-pc-windows-msvc`）发布构建、架构感知更新器与非阻塞 `tauri-driver` 冒烟测试。

## English

ClipMaster Rust 2.4.0 delivers an offline MCP server, cryptographic Vault key isolation (`CMVT1`), Pin-to-Screen & Color Eyedropper, on-demand QR LAN transfer, `.cmsync` rule config sync, Windows ARM64 builds, and comprehensive security review hardening.

### AI / Developer Workflows & Web Provenance
- **Offline Stdio MCP Server (`clipmaster-cli mcp`)**: Exposes `clipboard_list`, `clipboard_search` (redacted-only query matching), `clipboard_get_redacted`, `clipboard_copy`, and `template_render` with mandatory redaction, Vault exclusion, and full-app lock enforcement.
- **`clipmaster-cli` Bundled Distribution**: Adds `get`, `paste`, `watch`, and PowerShell completions; packaged inside NSIS setup (with opt-out User `PATH` hook), portable `.zip`, and Scoop `bin`.
- **Extension-Free `SourceURL` & Window Title Capture**: Parses `CF_HTML SourceURL` and `GetWindowTextW` for one-click source reopening, Markdown citations, and domain/window-title privacy rules.

### Productivity, Inspector & Cross-Device
- **Pin-to-Screen & Color Eyedropper**: Pin screenshots or history cards as borderless floating windows (wheel zoom, opacity, double-click copy), plus an 11×11 magnifying loupe picker linked to WCAG / OKLCH Color Studio.
- **Text Expander & Advanced Search**: Adds clipboard restore, `{{cursor}}` placement, `{{date+7d}}` math, nested `{{snippet:...}}`, Space/Tab delimiter confirmation, and IME guard; search supports `-` negation, time bounds, `/regex/i`, and `domain:`/`url:`.
- **Structured Inspector & Dev Micro-Transforms**: Filterable CSV/TSV table (export MD / SQL INSERT), collapsible JSON tree with JSONPath copy, CSP-hardened HTML sandbox preview, plus cURL → fetch/Python requests, Cron explainer, HTML → MD, line dedupe/sort/SQL IN, and HEX/RGB/HSL/OKLCH conversion.
- **Zero-Persistent-Port LAN Transfer & `.cmsync` Config Sync**: Token-gated QR transfer stops immediately on close/hide/lock (10-min idle auto-stop); `.cmsync` optionally encrypts and LWW-merges custom rules while excluding local scripts, PINs, paths, and hotkeys.

### Core Security, Performance & Multi-Arch
- **Zero-Copy `Vec<Arc<ClipboardItem>>` History & Lazy Rich Blobs**: Incremental pre-normalized search index and on-demand HTML/RTF loading.
- **Vault `CMVT1` Cryptographic Isolation**: Dedicated 300k-iteration PBKDF2-HMAC-SHA256 wrapped Vault DEK zeroized on lock; Windows Hello unlocks only the main app gate by default with an opt-in `vaultAllowWindowsHello` toggle.
- **Windows ARM64 Matrix & WebView2 E2E**: Adds `windows-11-arm` (`aarch64-pc-windows-msvc`) release builds, arch-aware updater asset selection, and a non-blocking `tauri-driver` WebView2 smoke suite.
