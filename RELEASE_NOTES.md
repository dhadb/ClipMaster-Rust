# ClipMaster Rust 2.1.0

## 下载与校验 / Downloads & Verification

- 安装版 / Windows Installer: `ClipMaster_2.1.0_x64-setup.exe`
- 便携版 / Portable: `ClipMaster_2.1.0_x64-portable.exe`
- 校验 / Checksums: `checksums.sha256`（`sha256sum -c checksums.sha256` 或 PowerShell `Get-FileHash -Algorithm SHA256`）

## 中文

本版本聚焦“使用体验”与“运行性能”优化，并新增“检查更新”，命令与事件契约保持不变，原有功能完整保留。

### 新增：检查更新
- 设置页“存储与关于”新增“软件更新”：支持手动检查、后台自动检查（可开关、可配置频率）。
- 展示新版本号、发布时间与中英文更新说明。
- 从 GitHub Releases 下载安装包并实时显示下载进度，下载完成后强制进行 SHA-256 校验；校验通过后才可运行安装程序，且不静默安装。
- 兼容 GitHub API 限流：API 不可用时自动回退 Releases Atom 源。

### 性能
- **剪贴板热路径增量持久化**：复制时只写入变更行，不再整表删除重写与全量重新加密，大幅降低每次复制的磁盘与 CPU 开销。
- **SQLite 调优**：WAL 下 `synchronous=NORMAL`、`temp_store=MEMORY`、16 MiB 页缓存、256 MiB 内存映射，减少提交与读取的系统调用。
- **启动期清理**：启动时删除已过期 / 超限的记录并回收无引用图片，避免加密数据长期残留与数据库膨胀。
- **缩略图缓存**：按内容寻址缓存缩略图 data-URL（上限 64，溢出淘汰约 25%），避免重复解密 / 解码 / 缩放 / 编码。
- **剪贴板读取零拷贝**：读取文本时直接从 HGLOBAL 读取 UTF-16，去掉中间字节缓冲。

### 可靠性
- **写入失败自愈**：增量写入失败时自动回退为全量重写；若仍失败则置“脏”标记，下次写入强制全量重写使数据库重新收敛。
- **并发安全**：脏标记的判定、写入与更新放在同一把数据库锁内，避免并发写入的竞态。
- **错误状态正确清理**：持久化成功后清除历史存储错误。

### 体验
- **减少无关重渲染**：列表卡片使用 `React.memo` 与精确的状态订阅，选中 / 复制 / 入栈只重渲染受影响的卡片。
- **派生值缓存**：搜索命中高亮、域名解析、颜色解析、验证码识别等按依赖缓存，输入时更流畅。
- **相对时间自动刷新**：共享 1 分钟计时器驱动时间文本刷新，仅时间文本叶子组件重渲染；跨午夜的日期分组同步刷新。

### 兼容性
- 所有命令名与事件名保持不变，原有功能无缺失。

### 验证
- 前端类型检查（tsc）、单元测试（vitest 8 项）、后端编译（cargo check）、后端单元测试（22 项）全部通过。
- 使用 ego 浏览器完成端到端回归：列表 / 搜索（含 `type:` `is:` `has:` 语法）/ 类型标签页 / 键盘导航 / 主题与语言 / 设置分页 / 多选批量操作 / 检查器 / 相对时间刷新 均通过，控制台无错误。

---

## English

This release focuses on **usage experience** and **runtime performance**, and adds **Check for updates**. Command and event contracts are unchanged and all existing features are preserved.

### New: Check for updates
- New "Software Updates" panel under Storage & About: manual check, background auto-check (toggle + configurable interval), showing version, publish date and bilingual release notes.
- Downloads the installer from GitHub Releases with live progress and mandatory SHA-256 verification; the installer only becomes runnable after verification and is never installed silently.
- Resilient to GitHub API rate limits: falls back to the public Releases Atom feed when the API is unavailable.

### Performance
- **Incremental hot-path persistence**: a copy now writes only the changed row instead of deleting and re-inserting the whole table with full re-encryption, cutting per-copy disk and CPU cost.
- **SQLite tuning**: `synchronous=NORMAL` under WAL, `temp_store=MEMORY`, 16 MiB page cache, 256 MiB mmap — fewer syscalls on commit and load.
- **Startup cleanup**: expired / over-limit records are purged on startup and unreferenced images are reclaimed, preventing long-lived encrypted leftovers and DB growth.
- **Thumbnail cache**: content-addressed thumbnail data-URLs (cap 64, evict ~25% on overflow) avoid repeated decrypt / decode / resize / encode.
- **Zero-copy clipboard read**: text is read directly as UTF-16 from HGLOBAL, dropping the intermediate byte buffer.

### Reliability
- **Self-healing writes**: a failed incremental write falls back to a full rewrite; if that also fails a "dirty" flag forces a full rewrite on the next write so the DB reconverges.
- **Concurrency safety**: the dirty-flag check, write and update happen under the same DB lock, avoiding races between concurrent writers.
- **Correct error state**: the stored error is cleared after a successful persist.

### Experience
- **Fewer needless re-renders**: list cards use `React.memo` with precise state subscriptions, so select / copy / stack only re-renders affected cards.
- **Cached derived values**: search highlight, domain parsing, color parsing and OTP detection are memoized by dependency, keeping typing smooth.
- **Live relative time**: a shared 1-minute ticker refreshes only the tiny time-label leaf component, and date grouping rolls over across midnight.

### Compatibility
- All command and event names are unchanged; no existing feature is removed.

### Verification
- Frontend type-check (tsc), unit tests (vitest, 8), backend compile (cargo check) and backend unit tests (22) all pass.
- End-to-end regression in the ego browser passed: list, search (incl. `type:` `is:` `has:`), type tabs, keyboard navigation, theme & language, settings sections, multi-select bulk actions, inspector, and relative-time refresh — with no console errors.
