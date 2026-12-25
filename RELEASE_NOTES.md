# ClipMaster Rust 2.3.0

## 下载与校验 / Downloads & Verification

- 安装版 / Windows Installer: `ClipMaster_2.3.0_x64-setup.exe`
- 便携版 / Portable: `ClipMaster_2.3.0_x64-portable.exe`
- 校验 / Checksums: `checksums.sha256`（`sha256sum -c checksums.sha256` 或 PowerShell `Get-FileHash -Algorithm SHA256`）

## 中文

本版本是 ClipMaster Rust 下一代架构与体验升级，覆盖全局生产力增强、隐私锁与保险箱、`.cmsync` 二期、开发工作流自动化，以及全链路安全加固。

### 日常生产力与效率引擎
- **全局文本扩展（Text Expander）**：复用共享 `WH_KEYBOARD_LL` 钩子，为片段/动态模板配置触发词（如 `;email`、`;sig`），在任意应用中自动退格并展开渲染结果；暂停、黑名单应用、提权窗口及锁定状态下自动静默禁用。
- **多选合并复制 / 双条 LCS Diff / 原生拖拽直出**：多选支持按换行 / 空行 / 逗号 / Markdown 列表一键拼接复制；选中 2 条即可进行行级 LCS 差异对比；通过 Win32 COM `DoDragDrop` 直接把文本、图片或文件列表拖入目标应用。
- **UIPI 提权检测与按进程粘贴规则**：粘贴前检测目标提权状态并给出轻提示，支持按进程名自定义 `Ctrl+V` / `Ctrl+Shift+V` / `Shift+Insert` / `Type-as-Keys` 及自定义 Context Paste 规则。
- **OCR 语言选择 / 区域截屏 / 二维码互转**：设置页支持切换 Windows 已安装 OCR 语言包；全局热键区域框选截图支持 OCR 识字、扫码与打码；检查器支持离线生成二维码 SVG 与识别图中二维码。

### 隐私防线与零云端同步二期
- **敏感剪贴板定时清空 & 阅后即焚**：OTP / 脱敏结果复制后定时清空（未被覆盖时执行），提供一键 30s 阅后即焚复制与状态栏倒计时立即清空。
- **Windows Hello / PIN 应用锁与隐私保险箱（Vault）**：接入 `UserConsentVerifier` 与 PBKDF2-HMAC-SHA256 PIN（带失败冷却），支持 `WTS_SESSION_LOCK`（`Win+L`）与闲置自动锁，支持「整应用锁定」与「仅锁定保险箱」双模式并全面隔离 IPC、图片路径白名单、连填队列、备份、同步与事件。
- **`.cmsync` 零云端同步二期**：支持已同步设备列表与离线快照清理、可选收藏小图自包含加密 blob 增量同步，以及 `ReadDirectoryChangesW` 文件监听（500ms 防抖）。

### 开发者工作流、架构与可靠性
- **Copy-Time 自动规则、自定义转换链与本地脚本**：复制瞬间按应用/类型/正则自动打标签、分工作区、置顶/收藏/入保险箱、定时清空或运行安全内置转换；`Tab` 菜单支持自定义转换链及默认关闭、需二次确认、无 Shell、超时清理进程树的本地脚本动作。
- **`clipmaster-cli` 开发者 CLI**：复用本地脱敏规则与模板引擎，尊重全应用锁并排除保险箱条目。
- **模块拆分、增量 IPC 与便携版原子自更新**：拆分 `state`/`commands`/`transforms`/`SettingsPanel`，改为增量 `history-delta` + 摘要截断（2 KB / 1 KB）+ 后端搜索，并开放 SHA-256 校验后的便携版「立即替换并重启」。

## English

This release delivers ClipMaster Rust's next-generation productivity suite, Windows Hello/PIN app lock with an isolated Privacy Vault, `.cmsync` phase 2, developer workflow automation, and comprehensive security hardening.

### Productivity & Native Engines
- **Global Text Expander**: Reuses the shared `WH_KEYBOARD_LL` hook to expand trigger keywords (e.g. `;email`, `;sig`) into rendered templates in any app, staying silent while paused, locked, or in blocked/elevated windows.
- **Bulk Merge Copy / 2-Item LCS Diff / Native Drag-Out**: Merge selected items by newline, blank line, comma, or Markdown list; diff exactly 2 items line-by-line via LCS; drag text, images, or file lists out via Win32 COM `DoDragDrop`.
- **UIPI Elevation Detection & Per-App Paste Rules**: Detects elevated targets before pasting with clear user feedback, and configures per-process paste methods (`Ctrl+V`, `Ctrl+Shift+V`, `Shift+Insert`, `Type-as-Keys`) and custom Context Paste rules.
- **OCR Language Picker, Region Screen Capture & QR Tools**: Select any installed Windows OCR language pack; capture desktop regions via hotkey for OCR, QR decoding, or redaction; generate offline QR SVGs and decode QR codes inside screenshots.

### Privacy Moat & Zero-Cloud Sync Phase 2
- **Sensitive Clipboard Auto-Clear & Burn-After-Read**: Clears untouched OTP/redacted clipboard content after a timeout, plus one-click 30s burn-after-read copy and a status-bar countdown pill.
- **Windows Hello / PIN App Lock & Privacy Vault**: Combines WinRT `UserConsentVerifier` and PBKDF2-HMAC-SHA256 PIN fallback (with exponential cooldown), `WTS_SESSION_LOCK` (`Win+L`) / idle auto-lock, and full-app vs vault-only modes strictly enforced across IPC commands, canonical image allowlists, paste queue, backups, sync, and emitted events.
- **`.cmsync` Phase 2**: Adds synced device listing/cleanup, opt-in favorite small-image self-contained encrypted blobs, and `ReadDirectoryChangesW` folder watching (500ms debounce).

### Developer Workflow, Architecture & Reliability
- **Copy-Time Rules, Custom Chains & Opt-In Local Scripts**: Automatically tag, assign workspace, pin/favorite, vault, auto-clear, or apply safe built-in transforms on copy; mount custom transform chains and off-by-default confirmed local scripts (no shell, timeout process-tree kill, 2 MiB output cap) in the `Tab` menu.
- **`clipmaster-cli` Developer CLI**: Reuses local redaction rules and templates while respecting full-app lock and excluding Vault items.
- **Monolith Split, Incremental IPC & Portable Atomic Self-Update**: Splits `state`, `commands`, `transforms`, and `SettingsPanel`; introduces incremental `history-delta` with 2 KB / 1 KB summary truncation and backend search; enables SHA-256-verified in-place replace-and-restart for portable builds.
