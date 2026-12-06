<p align="center">
  <img src="public/icon.png" width="104" alt="ClipMaster Logo" />
</p>

<h1 align="center">ClipMaster Rust</h1>

<p align="center">
  <strong>轻量级 Windows 本地隐私剪贴板管理器 · Lightweight Local-First Clipboard Manager</strong>
</p>

<p align="center">
  <a href="https://github.com/dhadb/ClipMaster-Rust/releases/latest"><strong>下载 Windows 安装包</strong></a>
  ·
  <a href="README.en.md">English</a>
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

**ClipMaster Rust** 是基于 **Rust + Tauri v2 + Win32 原生 API + SQLite WAL 加密引擎** 构建的轻量级 Windows 本地优先剪贴板管理器。全程离线运行、不上传云端，在 `v2.0.0` 中全面升级为 **UI v2（Raycast × Linear 风格）** 并集成五大本地原生生产力能力。

## 核心特性

### 全新 UI v2（Raycast × Linear 桌面质感）
- 基于 **Radix UI + Framer Motion + Sonner + Recharts + Prism** 彻底重构，无边框高信噪比列表行与粘性日期分组。
- **内容工作室检查器**：支持代码语法高亮与行号、色板 WCAG 黑白对比度与 5 阶色带、OTP 分段码卡、Markdown 渲染预览、透明图棋盘格画布及 Recharts 24 小时活跃曲线。
- **8 套精调主题 + 5 套强调色** + Windows 11 云母/亚克力磨砂特效，支持中英文界面自由切换。

### 五大本地原生生产力升级
1. **零体积离线图片 OCR（搜图如搜字）**：直接调用 Windows 原生 WinRT `Media.Ocr` API，新截图后台自动提取中英文文字并 AES-256-GCM 加密索引，输入关键词或拼音即可秒搜图片（支持 `has:ocr`），支持一键复制图中文字与历史图片补全识别。
2. **一键“脱敏复制”（Privacy Redactor）**：支持私钥、JWT、API Key、连接串密码、银行卡（Luhn）、身份证号、邮箱、手机号、IPv4 与路径用户名 10 类规则；全局快捷键 `Ctrl + Shift + R` 一键脱敏并粘贴，内建红/绿左右高亮对比弹窗，安全发给 AI 或同事。
3. **前台应用感知“智能变形粘贴”（Context-Aware Paste）**：
   - 微信 / 飞书 / QQ / 记事本自动剥离杂乱富文本；
   - VS Code / Cursor / 终端自动清理 PDF 异常断行与全角标点，支持 Windows 路径自动转 `/` 或加双引号；
   - Obsidian / Typora / Notion 粘贴图片自动落盘并贴出 `![img](assets/xxx.png)`；
   - 支持按目标应用自动优先排名的上下文智能排序。
4. **微型转换管道（Smart Actions · `Tab` 键直达）**：本地 Rust 瞬时计算——时间戳 ↔ 日期互转、JSON → TypeScript / Rust Struct / YAML、URL 追踪参数净化（支持复制瞬间自动净化）、JWT 解码与过期状态标注、Base64 / URL 编解码、PDF 断行修复与中英文自动加空格。
5. **自动连填队列 + 动态 Prompt 模板**：多选条目一键开启连填模式（按需挂载 `WH_KEYBOARD_LL`），在表单中连续按 `Ctrl + V` 自动推进下一条；常用片段支持 `{{clipboard}}`、`{{clipboard_redacted}}`、`{{date}}`、`{{datetime}}`、`{{uuid}}`、`{{app}}` 动态变量，内置 AI 常用预设模板。

### 原生内核与安全存储
- **零轮询 Win32 内核**：`AddClipboardFormatListener` 事件驱动捕获文本、HTML、RTF、文件列表 (`CF_HDROP`) 与图片；`SetWinEventHook` 实时感知前台应用；原生 `SendInput` 毫秒级快速粘贴。
- **独立加密存储 & 旧版只读导入**：数据加密存储于 `%AppData%\ClipMaster-Rust\`（SQLite WAL + Windows DPAPI / AES-256-GCM），支持对原 [ClipMaster (Electron 版)](https://github.com/dhadb/ClipMaster) 数据的严格只读安全导入。

## 快捷键

| 快捷键 | 功能 | 说明 |
| --- | --- | --- |
| `Alt + Shift + V` | 唤起快速粘贴面板 | 可在「设置 → 快捷键」一键切换为 `Ctrl + Shift + V` |
| `Alt + Shift + F` | 打开并聚焦搜索 | 可切换为 `Ctrl + Shift + F` |
| `Ctrl + Shift + R` | 全局一键脱敏并粘贴 | 直接对当前系统剪贴板脱敏回贴 |
| `Alt + Shift + Delete` | 清理未置顶、未收藏历史 | 可切换为 `Ctrl + Shift + Delete` |
| `↑` / `↓` | 上下切换选中记录 | 光标在搜索框内也可直接使用 |
| `Enter` / `Shift + Enter` | 快速粘贴 / 无格式纯文本粘贴 | 快速粘贴模式下自动回贴原窗口 |
| `Tab` | 呼出微型转换管道 | 实时预览并一键转换/粘贴 |
| `Space` | 悬浮速览完整内容 | 再次按 `Space` 或 `Esc` 关闭 |
| `Alt + 1` ~ `Alt + 9` | 序号直达秒贴 | 快速粘贴列表前 9 条 |
| `Ctrl + F` / `Ctrl + K` | 聚焦搜索框 | 支持模糊、离线拼音、`#标签`、`type:`、`is:`、`has:ocr`、`has:template` |
| `Ctrl + N` | 新建片段 / 动态模板 | 支持变量插入与 AI 预设模板 |

## 开发与构建

```powershell
# 安装依赖
pnpm install

# 启动 UI v2 热更新开发模式
pnpm run tauri:dev

# 类型检查与前后端测试
pnpm run typecheck
pnpm run typecheck:v2
pnpm test
cargo test --manifest-path .\src-tauri\Cargo.toml

# 构建便携版可执行文件
pnpm exec tauri build --no-bundle

# 构建 Windows NSIS 安装包
pnpm run tauri:build
```

## License

[MIT](LICENSE)
