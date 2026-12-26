# Changelog

本项目的重要变更都记录在此，格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本 Semantic Versioning](https://semver.org/lang/zh-CN/)。

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/). 每条记录同时提供中文与 English 简述。

## [Unreleased]

## [2.4.1] - 2026-12-26

### Fixed / 修复
- 修复未启用应用锁时设置 PIN 被后端静默丢弃且误报成功的问题：后端改为 fail-closed 返回错误，设置页在未启用时将按钮显示为「保存 PIN 并启用」并自动启用锁与 `CMVT1` 独立密钥加密，其它开关切换不再误消费未保存的 PIN 草稿。
  Fixed silent PIN drop when saving a PIN while app lock is disabled: backend now fails closed with an explicit error, the Settings button reads "Save PIN & Enable" to enable app lock and initialize `CMVT1` Vault encryption atomically, and toggling unrelated lock switches no longer consumes an unsaved PIN draft.
- `vaultOnly` 模式下保险箱已锁定时自动隐藏侧栏「立即锁定」入口。
  Hidden the sidebar "Lock now" action when the Vault is already locked in `vaultOnly` mode.
- 优化右侧检查器顶栏为双行布局避免来源应用名截断，并将「贴图置顶到屏幕」图标改为 `PictureInPicture2` 以区分「放大速览」；QuickAdd 补齐 `{{date+7d}}`、`{{cursor}}`、`{{snippet:sig}}` 快捷插入芯片。
  Refactored the Inspector header into two rows to prevent source application truncation and switched Pin-to-Screen to `PictureInPicture2` (distinguished from Quick Look); added `{{date+7d}}`, `{{cursor}}`, and `{{snippet:sig}}` quick-insert chips to QuickAddDialog.
- 为 CI `WebView2 E2E smoke` 显式配置 `WEBVIEW2_USER_DATA_FOLDER` 与 `--disable-gpu --no-sandbox`，避免 `--portable` 钩子覆盖用户数据目录导致 `msedgedriver` 无法发现 `DevToolsActivePort`。
  Explicitly configured `WEBVIEW2_USER_DATA_FOLDER` and `--disable-gpu --no-sandbox` for the CI `WebView2 E2E smoke` job so the `--portable` override does not diverge from `msedgedriver`'s `DevToolsActivePort` directory.

## [2.4.0] - 2026-12-26

### Added / 新增
- 离线 stdio MCP Server（`clipmaster-cli mcp`）：暴露 `clipboard_list`、`clipboard_search`（仅匹配脱敏文本防盲探测）、`clipboard_get_redacted`、`clipboard_copy`、`template_render`（强制脱敏并屏蔽 Vault 与全应用锁状态）。
  Offline stdio MCP server (`clipmaster-cli mcp`) exposing redacted `clipboard_list`, `clipboard_search` (redacted-only query matching to prevent blind secret probing), `clipboard_get_redacted`, `clipboard_copy`, and `template_render` (mandatory redaction, Vault exclusion, and full-app lock enforcement).
- `clipmaster-cli` 补齐 `get`、`paste`、`watch` 与 PowerShell 补全，并正式打包进 NSIS 安装包（附可选写入 User `PATH` 钩子）、便携 `.zip` 与 Scoop `bin`。
  Extended `clipmaster-cli` with `get`, `paste`, `watch`, and PowerShell completions; bundled it inside the NSIS installer (with opt-out User `PATH` hook), portable `.zip`, and Scoop `bin`.
- 网页出处（`CF_HTML SourceURL`）与窗口标题（`GetWindowTextW`）零插件采集：支持检查器一键回跳原网页、Markdown 引用复制，以及按域名/窗口标题隐私排除与 Copy-Time 规则。
  Extension-free `CF_HTML SourceURL` and window title capture with one-click reopen, Markdown citation copy, and domain/window-title privacy exclusions and Copy-Time rules.
- 截屏贴图置顶（Pin to Screen，独立无边框置顶窗支持滚轮缩放/透明度/双击复制）与 11×11 放大镜吸管取色（联动 WCAG / OKLCH 色板）。
  Pin-to-Screen borderless floating windows (wheel zoom, opacity, double-click copy) and an 11×11 magnifying loupe color eyedropper linked to Color Studio (WCAG + OKLCH).
- Text Expander 增强：展开后恢复原剪贴板、`{{cursor}}` 光标回退定位、`{{date+7d}}` 日期运算、`{{snippet:...}}` 嵌套片段、空格/Tab 确认触发与中文 IME 组合态防误触。
  Text Expander upgrades: automatic clipboard restore, `{{cursor}}` caret placement, `{{date+7d}}` arithmetic, nested `{{snippet:...}}`, optional Space/Tab delimiter confirm, and IME composition guard.
- 结构化检查器与开发者微转换：CSV/TSV 可筛选表格（转 Markdown / SQL INSERT）、JSON 折叠树与 JSONPath 复制、带严格 CSP 的安全 HTML 沙箱预览；新增 cURL → fetch/Python requests、Cron 解析、HTML → Markdown、多行去重/排序/SQL IN、HEX/RGB/HSL/OKLCH 互转，以及 `-` 反选、时间范围、`/regex/i`、`domain:`/`url:` 高级搜索语法。
  Structured Inspector previews (filterable CSV/TSV table, collapsible JSON tree with JSONPath copy, CSP-hardened sandboxed HTML preview), dev micro-transforms (cURL → fetch/Python requests, Cron explainer, HTML → Markdown, line dedupe/sort/SQL IN, HEX/RGB/HSL/OKLCH), and advanced search (`-` negation, time bounds, `/regex/i`, `domain:`/`url:`).
- 按需零常驻端口手机扫码局域网快传（令牌鉴权、鉴权前不读请求体、并发上限、HTTP 回退复制、关窗/托盘/锁屏停服、10 分钟空闲自停）与 `.cmsync` 可选规则配置加密同步（LWW 合并并排除本地脚本/PIN/路径/热键）。
  On-demand zero-persistent-port QR LAN transfer (constant-time token auth before body reads, concurrency cap, HTTP copy fallback, stop on close/hide/lock, 10-min idle auto-stop) and opt-in encrypted `.cmsync` rule config sync (LWW merge excluding local scripts, PINs, paths, and hotkeys).
- Windows ARM64（`aarch64-pc-windows-msvc`）构建矩阵与架构感知更新器，以及基于 `tauri-driver` 的非阻塞 WebView2 E2E 冒烟任务。
  Windows ARM64 (`aarch64-pc-windows-msvc`) release matrix with arch-aware updater asset selection, plus a non-blocking `tauri-driver` WebView2 E2E smoke suite.

### Changed / 变更
- 内存历史改为零拷贝 `Vec<Arc<ClipboardItem>>` 与增量预规范化搜索索引，超大 HTML/RTF 富文本按需懒加载。
  Migrated in-memory history to zero-copy `Vec<Arc<ClipboardItem>>` with an incremental pre-normalized search index and lazy-loaded large HTML/RTF blobs.
- Privacy Vault 升级为独立密钥加密隔离（`CMVT1`，PBKDF2-HMAC-SHA256 300k 轮包裹 DEK，锁定时 `Zeroizing` 擦除）；默认仅主应用门禁支持 Windows Hello，可选开启 `vaultAllowWindowsHello`。
  Upgraded Privacy Vault to independent cryptographic key isolation (`CMVT1`, 300k-iter PBKDF2-HMAC-SHA256 wrapped DEK, `Zeroizing` on lock); Windows Hello unlocks only the main app gate by default with an opt-in `vaultAllowWindowsHello` toggle.

### Fixed / 修复
- 独立代码审查全量修复：防止全表重写与 Vault 迁移丢弃懒加载富文本、事务化 PIN/DEK 轮换防锁死、共享图片与 Vault 写入隔离、`db.rs` fail-closed、NSIS `hooks.nsh` PowerShell `-File` 稳定执行、贴图窗口 ACL（`pin-*` + `allow-set-size`）、HTML 预览 CSP 防追踪像素、吸管边缘偏移、大小写敏感正则缓存隔离、`Tab` 确认退格与 `SendFailed` 恢复保护。
  Full review hardening: preserved lazy rich blobs across full-table rewrites and Vault transitions, atomic PIN/DEK rotation, isolated Vault image storage, fail-closed `db.rs` Vault writes, reliable NSIS `hooks.nsh` `-File` execution, `pin-*` ACL permissions (`allow-set-size`), strict CSP in `SafeHtmlPreview`, eyedropper edge sampling offset, case-sensitive regex cache keys, `Tab` delimiter backspace, and `SendFailed` clipboard restore guard.

## [2.3.0] - 2026-12-25

### Added / 新增
- 全局文本扩展（Text Expander）：复用共享 `WH_KEYBOARD_LL` 钩子，在任意应用中键入触发词自动退格并展开动态模板（含黑名单应用、暂停态、提权窗口及锁定保护）。
  Global Text Expander: reuses the shared `WH_KEYBOARD_LL` hook to backspace and render dynamic templates from trigger keywords across apps (guarded against blocked apps, paused mode, elevated windows, and lock state).
- 多选合并复制（换行 / 空行 / 逗号 / Markdown 列表）、双条目行级 LCS Diff 对比弹窗，以及 Win32 COM `DoDragDrop` 原生拖拽直出（文本 / 图片 / 文件列表）。
  Bulk Merge Copy (newline / blank line / comma / Markdown list), 2-item line-level LCS Diff modal, and Win32 COM `DoDragDrop` native drag-out for text, images, and file lists.
- UIPI 提权检测与轻提示反馈、按进程自定义粘贴方式（`Ctrl+V` / `Ctrl+Shift+V` / `Shift+Insert` / `Type-as-Keys`）与自定义 Context Paste 规则。
  UIPI elevation detection with user-facing feedback notices, per-process paste methods (`Ctrl+V` / `Ctrl+Shift+V` / `Shift+Insert` / `Type-as-Keys`), and custom Context Paste rules.
- Windows OCR 已安装语言包选择器、全局热键区域截屏（OCR 识字 / 扫码 / 打码）、本地离线二维码 SVG 生成与截图二维码解码。
  Installed Windows OCR language picker, global-hotkey region screen capture (OCR / QR / redaction), offline QR SVG generation, and screenshot QR decoding.
- 敏感剪贴板定时自动清空（OTP / 脱敏 / 30s 阅后即焚）、Windows Hello / PBKDF2 PIN 应用锁（`WTS_SESSION_LOCK` 锁屏 + 闲置自动锁）与隔离的隐私保险箱（Vault），以及 `.cmsync` 二期（已同步设备管理、可选收藏小图内容哈希加密同步、`ReadDirectoryChangesW` 目录监听）。
  Sensitive clipboard auto-clear (OTP / redacted / 30s burn-after-read), Windows Hello / PBKDF2 PIN App Lock (`WTS_SESSION_LOCK` + idle auto-lock) with isolated Privacy Vault, and `.cmsync` phase 2 (device snapshot management, opt-in favorite small-image encrypted blobs, `ReadDirectoryChangesW` watcher).
- 复制即触发自动规则引擎（Copy-Time Rules）、自定义转换链、Opt-in 本地脚本动作（显式二次确认、无 Shell、超时进程树清理、2 MiB 上限），以及本地开发者工具 `clipmaster-cli`。
  Copy-time automated rules engine, custom transform chains, opt-in local script actions (explicit confirmation, no shell, timeout process-tree kill, 2 MiB output cap), and the `clipmaster-cli` developer CLI.

### Changed / 变更
- 拆分巨石模块（`state` / `commands` / `transforms` / `SettingsPanel`），列表广播改为增量 `history-delta` 并对超长正文（2 KB）/ OCR（1 KB）做摘要截断与后端检索；便携版支持校验 SHA-256 后原地原子替换重启。
  Split monolithic modules (`state` / `commands` / `transforms` / `SettingsPanel`), switched history updates to incremental `history-delta` with 2 KB / 1 KB summary truncation and backend search, and enabled SHA-256-verified in-place atomic replace-and-restart for portable updates.

### Fixed / 修复
- 全面加固全应用锁与仅锁保险箱模式在 IPC 命令、图片规范化路径白名单、备份导入导出、连填队列、事件推送及多端 `.cmsync` 墓碑/blob 上的隔离边界，并修复保险箱标签页搜索与缓存一致性；同步刷新双语 README 与签名分发文档。
  Hardened full-app and vault-only lock isolation across IPC commands, canonical image path allowlists, backup import/export, paste queue, emitted events, and multi-device `.cmsync` tombstones/blobs; restored Vault tab search and cache consistency, and refreshed bilingual README and signing/distribution docs.

## [2.2.0] - 2026-12-25

### Added / 新增
- 支持识别 Windows 密码管理器剪贴板隐私标记并在读取正文前跳过；支持 `CF_HDROP` 原生文件列表复制（附纯文本回退）。
  Honour Windows password-manager privacy clipboard markers before reading payload bytes; support `CF_HDROP` file-list copy with plain-text fallback.
- 新增多显示器混合 DPI 感知的快捷粘贴窗口定位模式、可视化快捷键录制器及纯文本粘贴/暂停监控可选全局热键。
  Add multi-monitor mixed-DPI quick-paste window positioning modes, an interactive hotkey recorder, and optional plain-paste / pause-toggle global hotkeys.
- 新增条目自定义标题（支持 `has:title` 搜索）、交互式动态模板弹窗（`{{input:...}}` / `{{choice:...}}`）与自定义脱敏正则规则（Rust `regex` 校验与数量/长度上限）。
  Add custom item titles (`has:title` search), interactive dynamic template prompts (`{{input:...}}` / `{{choice:...}}`), and custom redaction regex rules (validated with Rust `regex` plus length/rule caps).
- 新增截图 OCR 敏感区域检测与非破坏式马赛克/模糊/遮挡脱敏弹窗、口令加密 `.cmbackup` 备份恢复（PBKDF2-HMAC-SHA256 + AES-256-GCM），以及真便携模式（`--portable` / `portable.flag` / `clipmaster-portable.flag` 隔离数据、日志与 WebView2 目录）。
  Add screenshot OCR sensitive-region detection with non-destructive mosaic/blur/solid masking, passphrase-encrypted `.cmbackup` export/import (PBKDF2-HMAC-SHA256 + AES-256-GCM), and true portable mode (`--portable` / flag files isolating data, logs and WebView2 data).
- 新增零云端加密文件夹同步（`.cmsync`，支持 DPAPI 密钥存储、LWW 置顶/收藏/墓碑收敛与稳态免重写）及零依赖虚拟化剪贴板列表（移除 300 条显示上限）。
  Add zero-cloud encrypted folder sync (`.cmsync` with DPAPI key storage, LWW pin/favorite/tombstone convergence and steady-state skip) and a zero-dependency virtualized clipboard list removing the 300-item cap.

### Changed / 变更
- 收紧文件定位路径白名单并校验目标存在；瘦身列表 IPC 摘要并按需拉取详情；补全后端错误与事件的中英文国际化。
  Tighten reveal-path allowlist with existence check, slim list IPC summaries with on-demand detail fetching, and complete backend/event bilingual i18n.

### CI / 构建
- 发布工作流接入可选 Authenticode 代码签名（含 `always()` 证书清理）、Scoop/Winget 清单生成、正式发布后的 Winget 自动提交任务，并新增签名与分发文档。
  Wire optional Authenticode signing (with guaranteed PFX cleanup), Scoop/Winget manifest generation, a published-release Winget submission job, and signing/distribution docs.

## [2.1.3] - 2026-12-25

### Added / 新增
- 日志脱敏，崩溃负载脱敏后截断；日志文件按大小轮转并限制保留数量。
  Redact and truncate panic payloads; scrub secrets from logs; rotate log files by size with a retention cap.
- 诊断信息导出（脱敏诊断包）与托盘菜单国际化。
  Redacted diagnostics bundle export and tray menu i18n.
- 前端错误边界与代码分包（图表库独立成块）。
  Frontend error boundary and bundle code-splitting (charts isolated into their own chunk).
- 保留策略/去重/分类等单元测试、jsdom 冒烟流程与 Windows 原生剪贴板/DPAPI 端到端测试。
  Unit tests (retention/dedupe/classification), a jsdom smoke flow, and Windows-native E2E for clipboard and DPAPI.

### Changed / 变更
- 升级 `parking_lot` 0.13、`aes-gcm` 0.11、`ureq` 3（更新检查改用 rustls/aws-lc-rs）。
  Upgrade parking_lot 0.13, aes-gcm 0.11 and ureq 3 (update checker on rustls/aws-lc-rs).

### CI / 构建
- CI 流水线：前端 typecheck/测试/构建 + lint/格式/覆盖率/包体预算，Rust fmt/clippy/测试 + 行覆盖率门槛，版本一致性检查，依赖审计（cargo audit / cargo deny / pnpm audit）。
  CI: frontend typecheck/test/build + lint/format/coverage/bundle-budget, Rust fmt/clippy/test + line-coverage floor, version consistency, dependency audit (cargo audit / cargo deny / pnpm audit).
- 标签触发的发布构建会创建草稿 Release（需人工发布），并启用 `main` 分支保护（PR + 必需检查）。
  Tag-triggered release builds create a draft GitHub release (published manually), and `main` is branch-protected (PR + required checks).

### Deferred / 暂缓
- TypeScript 7：与 `typescript-eslint` 不兼容，暂缓升级。
  TypeScript 7: incompatible with typescript-eslint; deferred.

## [2.1.2] - 2026-12-24

### Fixed / 修复
- 修复旧版数据导入问题并完成 2.1.2 收尾，包含 2.1.0 的“检查更新”与性能优化。
  Finalize the 2.1.2 legacy-import fixes; includes the 2.1.0 update checker and performance work.

### CI / 构建
- 新增 Windows 发布构建工作流。
  Add the Windows release build workflow.

## [2.1.1] - 2026-12-24

### Fixed / 修复
- 导入旧版数据不再覆盖保留策略，也不会改变外观与语言。
  Importing legacy data no longer overwrites retention settings or changes appearance and language.

## [2.1.0] - 2026-12-24

### Added / 新增
- 基于 GitHub Releases 的更新检查，含强制 SHA-256 校验后再运行安装程序。
  GitHub Releases based update checker with mandatory SHA-256 verification before running the installer.

### Changed / 变更
- 性能与体验优化：剪贴板热路径增量持久化、SQLite 调优、缩略图缓存、列表渲染与相对时间刷新。
  Performance and UX: incremental clipboard hot-path persistence, SQLite tuning, thumbnail caching, list rendering and live relative-time refresh.

### Removed / 移除
- 移除旧版 v1 界面，统一前端布局并精简无用依赖。
  Remove the legacy v1 UI, unify the frontend layout and prune unused dependencies.

## [2.0.0] - 2026-12-06

### Added / 新增
- 全新 UI v2（Raycast × Linear 桌面质感），含内容工作室检查器、8 套主题与 5 套强调色。
  New UI v2 (Raycast × Linear feel) with the content-studio inspector, 8 themes and 5 accent colors.
- 五大本地原生生产力能力：离线图片 OCR、一键脱敏复制、前台应用感知智能变形粘贴、智能转换管道、自动连填队列 + 动态模板。
  Five native productivity engines: offline image OCR, one-click privacy redactor, context-aware paste, smart action transforms, and an auto-fill queue with dynamic templates.

### Docs / 文档
- 新增中英文双语 README。
  Add bilingual Chinese & English READMEs.

## [1.0.0] - 2026-12-06

### Added / 新增
- ClipMaster Rust 首个版本：Rust + Tauri v2 + Win32 原生 API + SQLite WAL 加密引擎的本地优先剪贴板管理器。
  Initial release of ClipMaster Rust: a local-first clipboard manager built with Rust + Tauri v2, native Win32 APIs and an encrypted SQLite WAL engine.

[Unreleased]: https://github.com/dhadb/ClipMaster-Rust/compare/v2.2.0...HEAD
[2.2.0]: https://github.com/dhadb/ClipMaster-Rust/compare/v2.1.3...v2.2.0
[2.1.3]: https://github.com/dhadb/ClipMaster-Rust/compare/v2.1.2...v2.1.3
[2.1.2]: https://github.com/dhadb/ClipMaster-Rust/compare/v2.1.1...v2.1.2
[2.1.1]: https://github.com/dhadb/ClipMaster-Rust/compare/v2.1.0...v2.1.1
[2.1.0]: https://github.com/dhadb/ClipMaster-Rust/compare/v2.0.0...v2.1.0
[2.0.0]: https://github.com/dhadb/ClipMaster-Rust/compare/v1.0.0...v2.0.0
[1.0.0]: https://github.com/dhadb/ClipMaster-Rust/releases/tag/v1.0.0
