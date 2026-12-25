# ClipMaster Rust 2.1.3

## 下载与校验 / Downloads & Verification

- 安装版 / Windows Installer: `ClipMaster_2.1.3_x64-setup.exe`
- 便携版 / Portable: `ClipMaster_2.1.3_x64-portable.exe`
- 校验 / Checksums: `checksums.sha256`（`sha256sum -c checksums.sha256` 或 PowerShell `Get-FileHash -Algorithm SHA256`）

## 中文

本版本聚焦隐私加固、稳定性与工程质量，并完成底层依赖迁移。

### 隐私与日志
- **日志脱敏**：运行时日志与崩溃记录中的敏感值（API Key、令牌、用户资料等）会被自动脱敏；崩溃负载先脱敏再截断，避免信息泄露与日志膨胀。
- **日志轮转**：日志文件按大小轮转并限制保留数量，防止无限增长。

### 稳定性与体验
- **诊断信息导出**：设置页可一键导出脱敏后的诊断信息包（含日志尾部与版本/环境信息），便于反馈问题；导出内容同样经过脱敏。
- **托盘菜单国际化**：托盘菜单文案随界面语言切换。
- **错误边界与分包**：前端加入错误边界，异常时展示可恢复提示而非白屏；前端产物做代码分包以优化首屏体积（图表库单独成块）。

### 依赖与兼容
- 升级底层依赖：`parking_lot` 0.13、`aes-gcm` 0.11、`ureq` 3（更新检查改用 rustls/aws-lc-rs）。以上升级均通过依赖审计与许可证检查。
- **TypeScript 7 暂缓**：TypeScript 7（原生 Go 编译器）当前与 `typescript-eslint` 不兼容，本版本暂不升级，后续单独评估。

### 测试与 CI
- 新增保留策略/去重/分类等单元测试、jsdom 冒烟流程，以及 Windows 原生剪贴板与 DPAPI 的端到端测试。
- CI 增加依赖许可证与安全审计、Rust 行覆盖率门槛、前端 lint/格式/覆盖率/包体预算门禁，并对 `main` 启用分支保护（PR + 必需检查）。

## English

This release focuses on privacy hardening, stability and engineering quality, and completes the underlying dependency migration.

### Privacy & logging
- **Log redaction**: sensitive values in runtime logs and crash records (API keys, tokens, user profile, etc.) are automatically redacted; panic payloads are redacted then truncated to avoid leaks and unbounded growth.
- **Log rotation**: log files rotate by size and are capped in count to prevent unbounded growth.

### Stability & UX
- **Diagnostics export**: a one-click export of a redacted diagnostics bundle (log tail + version/environment) from Settings for easier bug reports; the exported content is redacted too.
- **Tray menu i18n**: tray menu labels follow the UI language.
- **Error boundary & code-splitting**: the frontend now has an error boundary that shows a recoverable message instead of a blank screen, and the bundle is code-split to improve first-load size (charts isolated into their own chunk).

### Dependencies & compatibility
- Upgraded `parking_lot` 0.13, `aes-gcm` 0.11 and `ureq` 3 (update checker now uses rustls/aws-lc-rs). All upgrades pass dependency audit and licence checks.
- **TypeScript 7 deferred**: TypeScript 7 (the native Go compiler) is currently incompatible with `typescript-eslint`; not upgraded in this release and will be evaluated separately.

### Tests & CI
- Added unit tests (retention/dedupe/classification), a jsdom smoke flow, and Windows-native E2E for the real clipboard and DPAPI.
- CI now runs dependency licence/security audit, a Rust line-coverage floor, and frontend lint/format/coverage/bundle-budget gates, and `main` is branch-protected (PR + required checks).
