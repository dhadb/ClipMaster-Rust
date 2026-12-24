# ClipMaster Rust 2.1.1

## 下载与校验 / Downloads & Verification

- 安装版 / Windows Installer: `ClipMaster_2.1.1_x64-setup.exe`
- 便携版 / Portable: `ClipMaster_2.1.1_x64-portable.exe`
- 校验 / Checksums: `checksums.sha256`（`sha256sum -c checksums.sha256` 或 PowerShell `Get-FileHash -Algorithm SHA256`）

## 中文

本版本修复旧版数据导入相关问题，并包含 2.1.0 的“检查更新”与性能优化。

### 修复
- **导入旧版数据不再覆盖保留策略**：此前导入会应用旧版的“最大历史条数 / 自动清理周期 / 验证码过期”设置，并随即按新策略裁剪历史，可能导致现有记录减少。现在导入时保留这些策略。
- **导入不再改变外观与语言**：主题、强调色、云母/亚克力磨砂、字号、不透明度、列表密度与界面语言在导入时保持不变。
- **“发现可导入数据”横幅**：导入成功后立即隐藏并持久化；手动关闭也会被记住，重启后不再反复出现。

### 包含 2.1.0
- **检查更新**：设置页“存储与关于”支持手动/自动检查，展示版本、发布时间与中英文说明，下载显示进度并强制 SHA-256 校验，校验通过后才可运行安装程序（不静默安装）。
- **性能与体验**：剪贴板热路径增量持久化、SQLite 调优、启动期清理、缩略图缓存、列表渲染与相对时间刷新等。

## English

This release fixes issues around importing legacy data, and includes the 2.1.0 update checker and performance work.

### Fixes
- **Importing legacy data no longer overwrites retention settings** (max history / auto-delete age / OTP TTL), which previously pruned existing history right after import and could reduce the record count. These settings are now preserved on import.
- **Importing no longer changes appearance or language** (theme, accent, Mica/Acrylic vibrancy, font size, opacity, list density, UI language).
- **The "importable data" banner** is hidden and persisted after a successful import; manual dismissal is also remembered across restarts.

### Includes 2.1.0
- **Check for updates**: manual/auto check under Storage & About, showing version, publish date and bilingual notes, with progress and mandatory SHA-256 verification; the installer only becomes runnable after verification and is never installed silently.
- **Performance & UX**: incremental clipboard hot-path persistence, SQLite tuning, startup cleanup, thumbnail caching, list rendering and live relative-time refresh.
