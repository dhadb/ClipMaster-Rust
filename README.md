<p align="center">
  <img src="public/icon.png" width="104" alt="ClipMaster Logo" />
</p>

<h1 align="center">ClipMaster Rust</h1>

<p align="center">
  <strong>轻量级 Windows 本地隐私剪贴板管理器 · Lightweight Local-First Privacy Clipboard Manager</strong>
</p>

<p align="center">
  <a href="https://github.com/dhadb/ClipMaster-Rust/releases/latest"><strong>下载 Windows 安装包 / 便携版</strong></a>
  ·
  <a href="README.en.md">English</a>
  ·
  <a href="docs/DISTRIBUTION_AND_SIGNING.md">分发与签名指南</a>
  ·
  <a href="https://github.com/dhadb/ClipMaster-Rust/releases">Releases</a>
  ·
  <a href="LICENSE">MIT License</a>
</p>

<p align="center">
  <img src="https://img.shields.io/github/v/release/dhadb/ClipMaster-Rust?label=version&color=6d5dfc" alt="Version" />
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0ea5e9" alt="Platform" />
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-f97316" alt="Rust + Tauri v2" />
  <img src="https://img.shields.io/badge/UI-v2%20Raycast%20%C3%97%20Linear-8b5cf6" alt="UI v2" />
  <img src="https://img.shields.io/badge/privacy-local--first-10b981" alt="Local First" />
</p>

---

## 简介

**ClipMaster Rust** 是基于 **Rust + Tauri v2 + Win32 / WinRT 原生 API + SQLite WAL 加密引擎** 构建的轻量级 Windows 本地优先隐私剪贴板管理器。全程离线运行、不依赖任何云端服务器，在 `v2.3.0` 中覆盖从**日常高速生产力**、**端到端零云端隐私防线**到**开发者与 AI 工作流 CLI** 的完整体验。

## 核心特性

### 1. 高信噪比 UI v2 与流畅性能
- **Raycast × Linear 桌面质感**：基于 Radix UI + Framer Motion + Sonner + Recharts + Prism，虚拟化长列表、粘性日期分组、8 套精调主题 + 5 套强调色 + Windows 11 云母/亚克力磨砂特效，中英文界面自由切换。
- **内容工作室检查器**：代码语法高亮与行号、色板 WCAG 对比度与 5 阶色带、OTP 验证码卡、Markdown 实时渲染、透明图棋盘格画布、24 小时活跃曲线。
- **增量 IPC + 摘要截断 + 零拷贝 `Arc` 历史**：日常变更仅推送单条 `history-delta`，内存历史采用 `Vec<Arc<ClipboardItem>>` 与增量预规范化搜索索引，超长正文/OCR 与富文本 HTML/RTF 按需懒加载。

### 2. 日常生产力与效率引擎
- **全局文本扩展（Text Expander）**：为常用片段或动态模板设置触发词（如 `;email`、`;review`、`;sig`），支持日期运算（`{{date+7d}}`）、片段嵌套（`{{snippet:sig}}`）、`{{cursor}}` 光标回退定位、展开后自动恢复原剪贴板、空格/Tab 确认触发及中文输入法（IME）组合态防误触；遇到黑名单应用、暂停状态或管理员提权窗口自动静默禁用。
- **贴图置顶（Pin to Screen）与屏幕吸管取色**：框选截屏或历史卡片可一键生成无边框置顶浮窗（滚轮缩放、调透明度、双击复制）；吸管模式带 11×11 放大镜实时取色并联动检查器色板与 WCAG / OKLCH 对比度分析。
- **结构化检查器 & 高级检索语法**：CSV/TSV 表格预览（筛选、转 Markdown / SQL INSERT）、JSON 折叠树与 JSONPath 复制、安全沙箱 HTML 预览；检索支持 `-` 反选排除、时间过滤（`after:` / `before:` / `7d` / `24h` / `today`）、`/regex/i` 正则与 `domain:` / `url:` 网页出处过滤。
- **多选合并复制 / 双条目 Diff / 原生拖拽直出**：多选一键按换行 / 空行 / 逗号 / Markdown 列表拼接复制；选中正好 2 条即可进行行级 LCS 差异对比；直接将卡片（文本 / 图片 / 文件列表）通过 Win32 `DoDragDrop` 拖入微信、浏览器上传框或资源管理器。
- **UIPI 提权检测与按进程粘贴规则**：粘贴前检测目标进程提权状态，避免静默失败并弹出轻提示；支持按进程名自定义 `Ctrl+V` / `Ctrl+Shift+V` / `Shift+Insert` / `Type-as-Keys` 模拟键入及自定义 Context Paste 规则（解决 Mintty / PuTTY / 远程桌面与禁粘贴输入框痛点）。
- **离线 OCR 语言选择 + 区域截屏取字 + 二维码互转 + 局域网快传**：调用 Windows 原生 WinRT `Media.Ocr`（支持简中/繁中/日/韩/英文）；全局热键区域框选截图识字/贴图/取色/扫码/打码；支持离线二维码 SVG 与「严格零常驻端口」手机扫码局域网互传（一次性令牌、关窗即停服、10 分钟空闲自动停止）。
- **微型转换管道（`Tab`）& 自动连填队列**：内置 cURL → fetch / Python requests、Cron 解析、HTML → Markdown、多行去重/排序/SQL IN、HEX/RGB/HSL/OKLCH 互转、JSON → TS/Rust/YAML、JWT/Base64/URL/PDF 修复；多选条目挂载共享 `WH_KEYBOARD_LL` 连填队列。

### 3. Local-First 隐私防线与零云端同步
- **一键文本脱敏 & 截图 OCR 自动打码**：支持 10 类内置规则 + 自定义 Rust 正则脱敏规则；`Ctrl + Shift + R` 一键脱敏并回贴；截图支持 OCR 自动框选敏感区域并打码（马赛克 / 模糊 / 色块）。
- **敏感剪贴板定时清空 & 阅后即焚**：复制 OTP 或脱敏结果后倒计时 N 秒（仅在剪贴板未被新内容覆盖时）自动 `EmptyClipboard()`，检查器提供一键「阅后即焚 (30s)」复制与状态栏倒计时立即清空入口。
- **网页出处（SourceURL）& 窗口标题感知**：零浏览器插件自动解析 `CF_HTML SourceURL` 与 `GetWindowTextW` 标题；支持一键回跳原网页、生成带出处 Markdown 引用，以及按域名/窗口标题配置隐私排除或 Copy-Time 自动规则。
- **Windows Hello / PIN 应用锁 & 密码学隔离隐私保险箱（Vault `CMVT1`）**：Vault 条目与图片使用独立的 PBKDF2-HMAC-SHA256（300,000 轮）派生 DEK 加密（`CMVT1`），锁定时 `Zeroizing` 擦除内存密钥；默认仅主应用门禁可使用 Windows Hello，亦可按需开启 Vault Windows Hello 便利选项；Vault 条目严格隔离于主历史、搜索、文本扩展、CLI/MCP 与同步之外。
- **加密归档（`.cmbackup`）& 零云端同步（`.cmsync`）**：支持口令加密 `.cmbackup` 完整导入导出；`.cmsync` 支持已同步设备清理、收藏小图增量加密（`blobs/*.cmblob`）、可选规则配置同步（自动排除本地脚本/PIN/路径/热键）及 `ReadDirectoryChangesW` 监听（500ms 防抖）。
- **真便携模式与便携版原子自更新**：在可执行文件旁放置 `portable.flag`、存在 `portable-data/` 或传入 `--portable` 即可便携运行；内建 GitHub Releases 更新检查，支持 SHA-256 校验后的便携版原地原子替换重启。

### 4. 开发者与 AI 工作流扩展
- **复制即触发自动规则引擎（Copy-Time Rules）**：按来源应用 + 内容类型 + Rust 正则自动打标签、分工作区、置顶/收藏/移入保险箱、定时清剪贴板或执行安全内置转换。
- **自定义转换链 & Opt-in 本地脚本**：在 `Tab` 智能转换菜单中挂载多步正则/内置转换链；可选开启（默认关闭）用户主动触发的本地可执行脚本动作（无 Shell、`CREATE_NO_WINDOW`、stdin → stdout、超时强杀与 2 MiB 输出上限）。
- **本地开发者 CLI 与离线 MCP Server（`clipmaster-cli`）**：已纳入 NSIS 安装包、便携 `.zip` 与 Scoop `bin`，支持 `get`、`paste`、`watch`、PowerShell 补全以及纯离线 stdio MCP Server（`clipmaster-cli mcp`），默认强制脱敏并屏蔽保险箱：

```powershell
cat log.txt | clipmaster-cli redact
clipmaster-cli template render "Hi {{input:name}} on {{date}}" --var name=Dev
clipmaster-cli list --limit 10 --json
clipmaster-cli search "token" --limit 10 --json
clipmaster-cli get <id> --redact
clipmaster-cli paste --redact
clipmaster-cli watch --json --redact
clipmaster-cli completions powershell | Out-String | Invoke-Expression
clipmaster-cli mcp
echo "secret" | clipmaster-cli copy --redact --stdin
```

## 快捷键

| 快捷键 | 功能 | 说明 |
| --- | --- | --- |
| `Alt + Shift + V` | 唤起快速粘贴面板 | 可在「设置 → 快捷键」切换为 `Ctrl + Shift + V` |
| `Alt + Shift + F` | 打开并聚焦搜索 | 可切换为 `Ctrl + Shift + F` |
| `Ctrl + Shift + R` | 全局一键脱敏并粘贴 | 对当前系统剪贴板脱敏回贴并触发定时清空 |
| `Alt + Shift + Delete` | 清理未置顶、未收藏历史 | 自动保留隐私保险箱条目 |
| `↑` / `↓` | 上下切换选中记录 | 光标在搜索框内也可直接使用 |
| `Enter` / `Shift + Enter` | 快速粘贴 / 纯文本粘贴 | 快速模式下按进程规则自动回贴原窗口 |
| `Tab` | 呼出智能转换菜单 | 内置转换 + 自定义规则链 + Opt-in 脚本 |
| `Space` | 悬浮速览完整内容 | 再次按 `Space` 或 `Esc` 关闭 |
| `Alt + 1` ~ `Alt + 9` | 序号直达秒贴 | 快速粘贴列表前 9 条 |
| `Ctrl + F` / `Ctrl + K` | 聚焦搜索框 | 支持模糊、拼音、`#标签`、`type:`、`is:`、`has:ocr`、`has:template`、`has:trigger` |
| `Ctrl + N` | 新建片段 / 动态模板 | 支持变量芯片、触发词与 AI 预设模板 |

## 安装与分发

- **GitHub Releases**：提供 Windows `x64` 与 `arm64` 安装包（`*-setup.exe`）、单文件便携版（`*-portable.exe`）及包含 `clipmaster-cli.exe` 与 `portable.flag` 的便携压缩包（`*-portable.zip`），校验文件见 `checksums.sha256`。
- **真窗口 WebView2 E2E 冒烟**：`pnpm run test:e2e:webview2`（需安装 `tauri-driver` 与 `msedgedriver`），CI 中作为非阻塞冒烟任务执行。
- **Scoop / Winget 清单与签名管道**：每次发版自动生成 Scoop 便携清单与 Winget 1.6.0 四文件清单；签名申请、Scoop bucket 与 `WINGET_TOKEN` 配置步骤见 [docs/DISTRIBUTION_AND_SIGNING.md](docs/DISTRIBUTION_AND_SIGNING.md)。

## 开发与构建

```powershell
# 安装依赖
pnpm install

# 启动开发模式
pnpm run tauri:dev

# 前后端检查与测试
node scripts/check-version.mjs
pnpm run format:check
pnpm run lint
pnpm run typecheck
pnpm run test:coverage
pnpm run test:e2e
pnpm run build
pnpm run check:bundle
cargo fmt --manifest-path .\src-tauri\Cargo.toml --all -- --check
cargo clippy --manifest-path .\src-tauri\Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path .\src-tauri\Cargo.toml --lib

# 构建 CLI 工具
cargo build --manifest-path .\src-tauri\Cargo.toml --bin clipmaster-cli

# 构建便携版 / Windows NSIS 安装包
pnpm exec tauri build --no-bundle
pnpm run tauri:build
```

## License

[MIT](LICENSE)
