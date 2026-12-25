# ClipMaster Rust 2.2.0

## 下载与校验 / Downloads & Verification

- 安装版 / Windows Installer: `ClipMaster_2.2.0_x64-setup.exe`
- 便携版 / Portable: `ClipMaster_2.2.0_x64-portable.exe`
- 校验 / Checksums: `checksums.sha256`（`sha256sum -c checksums.sha256` 或 PowerShell `Get-FileHash -Algorithm SHA256`）

## 中文

本版本带来隐私剪贴板防护、OCR 截图脱敏、加密备份与便携模式、虚拟化长列表、零云端加密文件夹同步，以及 Windows 签名与分发自动化能力。

### 隐私与安全
- **剪贴板隐私标记拦截**：在读取正文前识别 `ExcludeClipboardContentFromMonitorProcessing`、`Clipboard Viewer Ignore` 与 `CanIncludeInClipboardHistory=0`，避免密码管理器等敏感内容进入应用内存。
- **文件定位白名单与 `CF_HDROP`**：收紧打开所在文件夹的白名单并校验目标存在；支持以 `CF_HDROP` 写回真实文件列表并保留纯文本回退。
- **自定义脱敏规则**：支持用户配置脱敏正则规则，由 Rust `regex` 引擎校验并限制规则长度与数量上限。

### 效率与体验
- **快捷粘贴多屏定位**：新增 4 种定位模式并适配多显示器混合 DPI，支持离线显示器回退。
- **快捷键录制与扩展热键**：新增可视化快捷键录制器，以及可选的纯文本粘贴、暂停/恢复监控全局热键。
- **自定义标题与交互模板**：支持给条目添加自定义标题并用 `has:title` 搜索；动态模板支持 `{{input:...}}` 与 `{{choice:...}}` 交互式填写弹窗。
- **后端与事件国际化**：补全后端提示与事件文案的中英文双语支持。

### 截图脱敏、加密备份与便携模式
- **OCR 截图敏感区域脱敏**：检测截图中的敏感文字并支持马赛克、模糊、纯色遮挡三种非破坏式打码方式。
- **`.cmbackup` 加密备份**：基于 PBKDF2-HMAC-SHA256 与 AES-256-GCM 的口令加密导出/导入，保留本机专属热键与同步配置。
- **真便携模式**：支持通过 `--portable` 参数或 `portable.flag` / `clipmaster-portable.flag` 启用便携模式，数据、日志与 WebView2 目录均隔离在 `portable-data/` 中。

### 性能、同步与发布工程
- **IPC 瘦身与虚拟化列表**：列表接口仅返回轻量摘要并按需加载详情；自研零依赖虚拟化列表移除 300 条展示上限。
- **零云端加密文件夹同步（`.cmsync`）**：支持基于共享文件夹与 DPAPI 密钥的多端加密同步，具备置顶/收藏/墓碑 LWW 收敛与稳态免重写机制。
- **签名与分发自动化**：发布流水线新增可选 Authenticode 签名（含证书清理）、Scoop/Winget 清单生成、正式发布后的 Winget 提交任务以及分发文档。

## English

This release introduces privacy clipboard protection, OCR screenshot redaction, passphrase-encrypted backups, true portable mode, a virtualized history list, zero-cloud encrypted folder sync, and Windows signing/package automation.

### Privacy & Security
- **Privacy clipboard marker guard**: checks `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, and `CanIncludeInClipboardHistory=0` before reading payload bytes so password-manager secrets stay out of app memory.
- **Reveal allowlist & `CF_HDROP` copy**: tightens the reveal-path allowlist with an existence check, and writes local file lists via `CF_HDROP` with a plain-text fallback.
- **Custom redaction rules**: supports user-defined regex redaction rules validated by Rust `regex` with length and rule-count caps.

### Workflow & UX
- **Multi-monitor quick-paste positioning**: adds 4 positioning modes with mixed-DPI awareness and disconnected-monitor fallback.
- **Hotkey recorder & extra hotkeys**: adds an interactive hotkey recorder plus optional plain-paste and pause-toggle global hotkeys.
- **Custom titles & interactive templates**: adds custom item titles searchable via `has:title`, and interactive prompt modals for `{{input:...}}` and `{{choice:...}}` templates.
- **Backend & event i18n**: completes bilingual English/Chinese backend messages and events.

### OCR Redaction, Encrypted Backup & Portable Mode
- **Screenshot OCR redaction**: detects sensitive text regions in screenshots with non-destructive mosaic, blur, and solid masking modes.
- **`.cmbackup` encrypted backup**: exports and restores backups protected with PBKDF2-HMAC-SHA256 and AES-256-GCM while preserving machine-local hotkeys and sync settings.
- **True portable mode**: enabled via `--portable`, `portable.flag`, or `clipmaster-portable.flag`, isolating app data, logs, and WebView2 data under `portable-data/`.

### Performance, Sync & Release Automation
- **IPC slimming & virtualized list**: slims list summaries with on-demand detail loading, and replaces the 300-item cap with a zero-dependency virtualized clipboard list.
- **Zero-cloud encrypted folder sync (`.cmsync`)**: syncs across devices through a shared folder with DPAPI key storage, LWW pin/favorite/tombstone convergence, and steady-state rewrite skipping.
- **Signing & distribution automation**: adds optional Authenticode signing (with guaranteed PFX cleanup), Scoop/Winget manifest generation, a published-release Winget submission job, and distribution documentation.
