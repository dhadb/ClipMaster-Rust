# Changelog

本项目的重要变更都记录在此，格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本 Semantic Versioning](https://semver.org/lang/zh-CN/)。

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/). 每条记录同时提供中文与 English 简述。

## [Unreleased]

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
