# ClipMaster Rust 2.4.1

## 下载与校验 / Downloads & Verification

- 安装版 / Windows Installer: `ClipMaster_2.4.1_x64-setup.exe` / `ClipMaster_2.4.1_arm64-setup.exe`
- 单文件便携版 / Standalone Portable: `ClipMaster_2.4.1_x64-portable.exe` / `ClipMaster_2.4.1_arm64-portable.exe`
- 便携压缩包（含 `clipmaster-cli.exe` + `portable.flag`）/ Portable Zip: `ClipMaster_2.4.1_x64-portable.zip` / `ClipMaster_2.4.1_arm64-portable.zip`
- 校验 / Checksums: `checksums.sha256`（`sha256sum -c checksums.sha256` 或 PowerShell `Get-FileHash -Algorithm SHA256`）

## 中文

`v2.4.1` 为补丁更新，修复全面实测与保险箱全流程 QA 中发现的安全 UX、界面拥挤与 CI 冒烟环境问题：

- **修复未启用应用锁时设置 PIN 被静默丢弃的问题**：后端改为 fail-closed 报错拒绝；前端在未启用锁时将按钮明确标为「保存 PIN 并启用」并自动启用锁与 `CMVT1` 独立密钥加密，其它开关切换不再误消费未保存的 PIN 草稿。
- **保险箱锁定态侧栏细节优化**：`vaultOnly` 模式下保险箱已锁定时自动隐藏「立即锁定」按钮。
- **检查器双行顶栏与模板芯片补齐**：右侧检查器顶栏改为双行布局，避免来源应用名截断；「贴图置顶到屏幕」改用 `PictureInPicture2` 图标以区分「放大速览」；QuickAdd 新增 `{{date+7d}}`、`{{cursor}}`、`{{snippet:sig}}` 快捷插入芯片。
- **CI `WebView2 E2E smoke` 对齐**：显式指定 `WEBVIEW2_USER_DATA_FOLDER` 与 `--disable-gpu --no-sandbox`，避免 `--portable` 启动钩子与 `msedgedriver` 的 `DevToolsActivePort` 目录冲突。

## English

`v2.4.1` is a patch release addressing issues found during comprehensive functional and Privacy Vault QA:

- **Prevent silent PIN drop when app lock is disabled**: Backend `configure_app_lock` now fails closed if a PIN is provided with `enabled: false`; the Settings button clearly reads "Save PIN & Enable" to enable app lock and initialize `CMVT1` Vault encryption together, and toggling unrelated lock switches no longer consumes an unsaved PIN draft.
- **Hide redundant "Lock now" when Vault is already locked**: In `vaultOnly` mode, the sidebar lock action is hidden while the Vault is already locked.
- **Inspector header & QuickAdd polish**: Split the Inspector header into two rows so source app names are no longer truncated, switched Pin-to-Screen to `PictureInPicture2` (distinct from Quick Look), and added `{{date+7d}}`, `{{cursor}}`, and `{{snippet:sig}}` chips in `QuickAddDialog`.
- **CI `WebView2 E2E smoke` alignment**: Set `WEBVIEW2_USER_DATA_FOLDER` and `--disable-gpu --no-sandbox` so the `--portable` override stays aligned with `msedgedriver`'s `DevToolsActivePort` lookup.
