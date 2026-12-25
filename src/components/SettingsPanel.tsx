import React, { lazy, Suspense, useEffect, useState } from 'react'
import { motion } from 'framer-motion'
import {
  AlertTriangle,
  Check,
  Database,
  Download,
  DownloadCloud,
  FolderOpen,
  HardDrive,
  Info,
  Keyboard,
  Lock,
  Palette,
  Plus,
  RefreshCw,
  ScanText,
  Shield,
  Sliders,
  Sparkles,
  Trash2,
  Upload,
  Wand2,
  X,
} from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useI18n } from '@/i18n'
import type {
  AccentSetting,
  FolderSyncScope,
  FolderSyncStatus,
  IdePathMode,
  LanguageSetting,
  QuickPastePosition,
  Settings,
} from '@/types/clipboard'
import HotkeyRecorder from '@/components/HotkeyRecorder'
const EncryptedBackupModal = lazy(() => import('@/components/EncryptedBackupModal'))
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { accentPalettes, themeList } from '@/lib/theme'
import { formatBytes } from '@/lib/typeMeta'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Slider } from '@/components/ui/slider'
import { Switch } from '@/components/ui/switch'

type Section = 'general' | 'smart' | 'appearance' | 'hotkeys' | 'privacy' | 'storage'

const SettingRow: React.FC<{
  title: React.ReactNode
  description?: React.ReactNode
  children: React.ReactNode
  className?: string
}> = ({ title, description, children, className }) => (
  <div className={cn('flex items-center justify-between gap-6 px-4 py-3.5', className)}>
    <div className="min-w-0">
      <div className="text-[13px] font-medium text-foreground">{title}</div>
      {description && (
        <div className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
          {description}
        </div>
      )}
    </div>
    <div className="flex items-center gap-2.5 shrink-0">{children}</div>
  </div>
)

const SectionBlock: React.FC<{ title: React.ReactNode; children: React.ReactNode }> = ({
  title,
  children,
}) => (
  <section className="space-y-2">
    <h2 className="px-0.5 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
      {title}
    </h2>
    <div className="divide-y divide-border overflow-hidden rounded-xl border border-border bg-surface/45">
      {children}
    </div>
  </section>
)

const SettingsPanel: React.FC = () => {
  const settings = useClipboardStore((s) => s.settings)
  const updateSettings = useClipboardStore((s) => s.updateSettings)
  const hotkeyStatus = useClipboardStore((s) => s.hotkeyStatus)
  const ocrStatus = useClipboardStore((s) => s.ocrStatus)
  const applyHotkeyPreset = useClipboardStore((s) => s.applyHotkeyPreset)
  const storageHealth = useClipboardStore((s) => s.storageHealth)
  const refreshStorageHealth = useClipboardStore((s) => s.refreshStorageHealth)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const clearHistory = useClipboardStore((s) => s.clearHistory)
  const clearAllHistory = useClipboardStore((s) => s.clearAllHistory)
  const importHistory = useClipboardStore((s) => s.importHistory)
  const appVersion = useClipboardStore((s) => s.appVersion)
  const updateInfo = useClipboardStore((s) => s.updateInfo)
  const updateChecking = useClipboardStore((s) => s.updateChecking)
  const updateError = useClipboardStore((s) => s.updateError)
  const updateDownload = useClipboardStore((s) => s.updateDownload)
  const updateResult = useClipboardStore((s) => s.updateResult)
  const checkForUpdates = useClipboardStore((s) => s.checkForUpdates)
  const downloadUpdate = useClipboardStore((s) => s.downloadUpdate)
  const launchInstaller = useClipboardStore((s) => s.launchInstaller)
  const notify = useClipboardStore((s) => s.notify)
  const { t, language } = useI18n()
  const tx = useTx()

  const [section, setSection] = useState<Section>('general')
  const [newBlockedApp, setNewBlockedApp] = useState('')
  const [newIgnoredRegex, setNewIgnoredRegex] = useState('')
  const [newRuleName, setNewRuleName] = useState('')
  const [newRulePattern, setNewRulePattern] = useState('')
  const [newRuleReplacement, setNewRuleReplacement] = useState('[REDACTED]')
  const [confirmClearDialog, setConfirmClearDialog] = useState(false)
  const [encryptedBackupMode, setEncryptedBackupMode] = useState<'export' | 'import' | null>(null)
  const [logDir, setLogDir] = useState<string | null>(null)
  const [syncStatus, setSyncStatus] = useState<FolderSyncStatus | null>(null)
  const [syncDir, setSyncDir] = useState(settings.folderSync?.syncDir || '')
  const [syncPassphrase, setSyncPassphrase] = useState('')
  const [syncScope, setSyncScope] = useState<FolderSyncScope>(
    settings.folderSync?.scope || 'favorites-and-templates',
  )
  const [syncInterval, setSyncInterval] = useState(
    String(settings.folderSync?.intervalMinutes || 5),
  )
  const [syncBusy, setSyncBusy] = useState(false)

  // Resolve the log directory once on mount so we can display the path. Only
  // available in the desktop runtime; the browser dev shell just shows a hint.
  useEffect(() => {
    if (!isTauriRuntime()) return
    void clipmasterAPI
      .getLogDir()
      .then(setLogDir)
      .catch(() => setLogDir(null))
  }, [])

  useEffect(() => {
    if (section !== 'storage' || !isTauriRuntime()) return
    void clipmasterAPI
      .getSyncStatus()
      .then((st) => {
        setSyncStatus(st)
        setSyncDir(st.syncDir)
        setSyncScope(st.scope)
        setSyncInterval(String(st.intervalMinutes))
      })
      .catch(() => {})
  }, [section])

  const handleSaveFolderSync = async () => {
    if (!isTauriRuntime()) {
      notify(tx('仅在桌面端运行时可用', 'Available in desktop app only'), 'warning')
      return
    }
    const dir = syncDir.trim()
    if (!dir) {
      notify(tx('请先选择同步目录', 'Please choose a sync directory first'), 'warning')
      return
    }
    const trimmedPass = syncPassphrase.trim()
    if (!trimmedPass && !syncStatus?.hasPassphrase) {
      notify(tx('首次启用需设置同步口令', 'Passphrase is required for initial setup'), 'warning')
      return
    }
    if (trimmedPass && [...trimmedPass].length < 6) {
      notify(
        tx('同步口令至少需要 6 个字符', 'Sync passphrase must be at least 6 characters'),
        'warning',
      )
      return
    }
    setSyncBusy(true)
    try {
      const next = await clipmasterAPI.configureFolderSync({
        syncDir: dir,
        passphrase: trimmedPass || undefined,
        scope: syncScope,
        intervalMinutes: Number(syncInterval) || 5,
      })
      setSyncStatus(next)
      setSyncPassphrase('')
      notify(
        tx('加密文件夹同步已启用并完成首次同步', 'Encrypted folder sync enabled and synced'),
        'success',
      )
    } catch (err) {
      notify(`${tx('同步配置失败', 'Sync setup failed')}: ${String(err)}`, 'danger')
      void clipmasterAPI
        .getSyncStatus()
        .then(setSyncStatus)
        .catch(() => {})
    } finally {
      setSyncBusy(false)
    }
  }

  const handleRunFolderSync = async () => {
    if (!isTauriRuntime()) return
    setSyncBusy(true)
    try {
      const next = await clipmasterAPI.runFolderSync()
      setSyncStatus(next)
      notify(
        tx(
          `同步完成：已同步 ${next.syncedItems} 条，发现 ${next.remoteDevices} 台远端设备`,
          `Synced ${next.syncedItems} item(s) across ${next.remoteDevices} remote device(s)`,
        ),
        'success',
      )
    } catch (err) {
      notify(`${tx('同步失败', 'Sync failed')}: ${String(err)}`, 'danger')
      void clipmasterAPI
        .getSyncStatus()
        .then(setSyncStatus)
        .catch(() => {})
    } finally {
      setSyncBusy(false)
    }
  }

  const handleDisableFolderSync = async () => {
    if (!isTauriRuntime()) return
    setSyncBusy(true)
    try {
      const next = await clipmasterAPI.disableFolderSync(false)
      setSyncStatus(next)
      notify(tx('已暂停文件夹同步', 'Folder sync disabled'), 'neutral')
    } catch (err) {
      notify(`${tx('停用失败', 'Disable failed')}: ${String(err)}`, 'danger')
    } finally {
      setSyncBusy(false)
    }
  }

  const patch = (p: Partial<Settings>) => {
    void updateSettings(p).catch((err) =>
      notify(`${tx('保存失败', 'Save failed')}: ${String(err)}`, 'danger'),
    )
  }

  const sections: Array<{ id: Section; label: string; icon: typeof Sliders }> = [
    { id: 'general', label: tx('常规与交互', 'General'), icon: Sliders },
    { id: 'smart', label: tx('智能与管道', 'Smart & Pipelines'), icon: Wand2 },
    { id: 'appearance', label: tx('外观与质感', 'Appearance'), icon: Palette },
    { id: 'hotkeys', label: tx('快捷键', 'Shortcuts'), icon: Keyboard },
    { id: 'privacy', label: tx('隐私与过滤', 'Privacy'), icon: Shield },
    { id: 'storage', label: tx('存储与关于', 'Storage & About'), icon: Database },
  ]

  const updateNotes =
    updateInfo && updateInfo.available
      ? language === 'zh-CN'
        ? (updateInfo.notesZh ?? updateInfo.notesEn)
        : (updateInfo.notesEn ?? updateInfo.notesZh)
      : null

  const handleExport = async () => {
    if (!isTauriRuntime()) {
      notify(tx('仅在桌面端运行时可用', 'Available in desktop app only'), 'warning')
      return
    }
    try {
      const json = await clipmasterAPI.exportBackupJson()
      const blob = new Blob([json], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = `clipmaster-backup-${new Date().toISOString().slice(0, 10)}.json`
      a.click()
      URL.revokeObjectURL(url)
      notify(tx('文本元数据备份已导出（兼容旧版格式）', 'Metadata backup exported'), 'success')
    } catch (err) {
      notify(`${tx('导出失败', 'Export failed')}: ${String(err)}`, 'danger')
    }
  }

  const handleImportFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    if (!file) return
    const reader = new FileReader()
    reader.onload = async () => {
      try {
        const parsed = JSON.parse(String(reader.result))
        const count = await importHistory(parsed, 'merge')
        notify(tx(`已合并导入 ${count} 条记录`, `Imported ${count} item(s)`), 'success')
      } catch (err) {
        notify(`${tx('导入失败', 'Import failed')}: ${String(err)}`, 'danger')
      }
    }
    reader.readAsText(file)
    e.target.value = ''
  }

  const addBlockedApp = () => {
    const clean = newBlockedApp.trim()
    if (!clean) return
    if (!settings.blockedApplications.includes(clean)) {
      patch({ blockedApplications: [...settings.blockedApplications, clean] })
    }
    setNewBlockedApp('')
  }

  const validatePattern = async (pattern: string): Promise<string | null> => {
    if ([...pattern].length > 240) {
      return tx('正则表达式最长 240 个字符', 'Pattern exceeds 240 character limit')
    }
    if (isTauriRuntime()) {
      try {
        await clipmasterAPI.validateRegex(pattern)
        return null
      } catch (err) {
        return String(err)
      }
    }
    try {
      new RegExp(pattern)
    } catch (err) {
      return String(err)
    }
    if (/\(\?[=!<]|\\[1-9]/.test(pattern)) {
      return tx(
        'Rust regex 不支持环视断言或反向引用',
        'Lookaround and backreferences are not supported by Rust regex',
      )
    }
    return null
  }

  const addIgnoredRegex = async () => {
    const clean = newIgnoredRegex.trim()
    if (!clean) return
    const err = await validatePattern(clean)
    if (err) {
      notify(`${tx('正则表达式语法无效', 'Invalid regular expression')}: ${err}`, 'warning')
      return
    }
    if (!settings.ignoredPatterns.includes(clean)) {
      patch({ ignoredPatterns: [...settings.ignoredPatterns, clean] })
    }
    setNewIgnoredRegex('')
  }

  const addCustomRedactorRule = async () => {
    const name = newRuleName.trim()
    const pattern = newRulePattern.trim()
    const replacement = newRuleReplacement.trim() || '[REDACTED]'
    if (!name || !pattern) return
    const existing = settings.redactorRules.customRules ?? []
    if (existing.length >= 32) {
      notify(tx('自定义脱敏规则最多 32 条', 'Maximum 32 custom redactor rules'), 'warning')
      return
    }
    const err = await validatePattern(pattern)
    if (err) {
      notify(
        `${tx('自定义脱敏规则正则无效', 'Invalid redactor regular expression')}: ${err}`,
        'warning',
      )
      return
    }
    patch({
      redactorRules: {
        ...settings.redactorRules,
        customRules: [
          ...existing,
          { id: `${Date.now()}`, name, pattern, replacement, enabled: true },
        ],
      },
    })
    setNewRuleName('')
    setNewRulePattern('')
    setNewRuleReplacement('[REDACTED]')
  }

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-[760px] px-8 py-7 space-y-6 animate-in fade-in-0 duration-200">
        <header className="space-y-1">
          <h1 className="text-[20px] font-semibold tracking-tight text-foreground">
            {t('nav.settings')}
          </h1>
          <p className="text-[12.5px] text-muted-foreground">
            {tx(
              '偏好设置、主题质感、快捷键、隐私守护与本地加密存储',
              'Preferences, appearance, shortcuts, privacy & local storage',
            )}
          </p>
        </header>

        {/* Animated Category Tabs */}
        <div className="inline-flex flex-wrap items-center gap-1 rounded-lg border border-border bg-foreground/[0.03] p-1">
          {sections.map(({ id, label, icon: Icon }) => {
            const active = section === id
            return (
              <button
                key={id}
                type="button"
                onClick={() => setSection(id)}
                className={cn(
                  'relative flex h-7 items-center gap-1.5 rounded-md px-3 text-[12px] font-medium transition-colors',
                  active ? 'text-foreground' : 'text-muted-foreground hover:text-foreground',
                )}
              >
                {active && (
                  <motion.span
                    layoutId="settings-tab-pill"
                    transition={{ type: 'spring', stiffness: 520, damping: 38 }}
                    className="absolute inset-0 rounded-md bg-elevated shadow-sm border border-border-strong/50"
                  />
                )}
                <Icon
                  className={cn('relative z-10 h-3.5 w-3.5', active && 'text-primary')}
                  strokeWidth={1.75}
                />
                <span className="relative z-10">{label}</span>
              </button>
            )
          })}
        </div>

        {/* 1. General */}
        {section === 'general' && (
          <div className="space-y-5 animate-in fade-in-0 duration-150">
            <SectionBlock title={tx('粘贴与窗口行为', 'Paste & Window Behaviour')}>
              <SettingRow
                title={tx(
                  '快速粘贴（自动回贴到原窗口）',
                  'Quick paste (auto-paste to target window)',
                )}
                description={tx(
                  '在快速粘贴模式按 Enter 或双击时，自动切回原应用并发送 Ctrl+V',
                  'Pressing Enter or double-clicking in Quick Paste sends Ctrl+V to the previous app',
                )}
              >
                <Switch
                  checked={settings.quickPaste}
                  onCheckedChange={(v) => patch({ quickPaste: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('快速粘贴窗口弹出位置', 'Quick Paste window position')}
                description={tx(
                  '多显示器或带鱼屏推荐跟随鼠标所在屏或输入光标附近弹出',
                  'Position Quick Paste near the active caret, cursor monitor, or saved location',
                )}
              >
                <Select
                  value={settings.quickPastePosition}
                  onValueChange={(v) => patch({ quickPastePosition: v as QuickPastePosition })}
                >
                  <SelectTrigger className="w-44">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="cursor-monitor">
                      {tx('鼠标所在屏幕居中', 'Cursor monitor center')}
                    </SelectItem>
                    <SelectItem value="caret-or-cursor">
                      {tx('跟随输入光标/鼠标', 'Follow caret / cursor')}
                    </SelectItem>
                    <SelectItem value="remember-last">
                      {tx('记住上次位置', 'Remember last position')}
                    </SelectItem>
                    <SelectItem value="center">{tx('主屏幕居中', 'Primary center')}</SelectItem>
                  </SelectContent>
                </Select>
              </SettingRow>

              <SettingRow
                title={tx('复制后自动隐藏窗口', 'Hide window after copying')}
                description={tx(
                  '在资料库中复制条目后自动收起到系统托盘',
                  'Minimize to system tray after copying an item',
                )}
              >
                <Switch
                  checked={settings.hideAfterCopy}
                  onCheckedChange={(v) => patch({ hideAfterCopy: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('关闭窗口时最小化到系统托盘', 'Minimize to tray on close')}
                description={tx(
                  '保持后台零轮询监听剪贴板变化',
                  'Listen for clipboard changes with zero idle CPU',
                )}
              >
                <Switch
                  checked={settings.minimizeToTray}
                  onCheckedChange={(v) => patch({ minimizeToTray: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('开机自动启动', 'Launch at startup')}
                description={tx(
                  '开机后在后台静默运行并随时响应快捷键',
                  'Start silently in the background when Windows starts',
                )}
              >
                <Switch
                  checked={settings.autoStart}
                  onCheckedChange={(v) => patch({ autoStart: v })}
                />
              </SettingRow>
            </SectionBlock>

            <SectionBlock title={tx('捕获、反馈与语言', 'Capture, Feedback & Language')}>
              <SettingRow
                title={tx('记录剪贴板图片与截图', 'Capture images and screenshots')}
                description={tx(
                  '自动压缩、加密落盘并生成 256px 缩略图',
                  'Compress, encrypt on disk, and generate 256px thumbnails',
                )}
              >
                <Switch
                  checked={settings.recordImages}
                  onCheckedChange={(v) => patch({ recordImages: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('快速粘贴底部实时预览条', 'Quick Paste live preview bar')}
                description={tx(
                  '选中长文本/代码/图片时在快速粘贴底部显示预览',
                  'Show a compact preview strip for the selected item in Quick Paste',
                )}
              >
                <Switch
                  checked={settings.showPreview}
                  onCheckedChange={(v) => patch({ showPreview: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('复制成功微音效', 'Copy sound feedback')}
                description={tx('复制时播放轻柔提示音', 'Play a subtle chime when copying')}
              >
                <Switch
                  checked={settings.soundEnabled}
                  onCheckedChange={(v) => patch({ soundEnabled: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('界面语言', 'Interface language')}
                description={tx(
                  '切换中英文界面或跟随系统设置',
                  'Choose display language or follow Windows',
                )}
              >
                <Select
                  value={settings.language}
                  onValueChange={(v) => patch({ language: v as LanguageSetting })}
                >
                  <SelectTrigger className="w-36">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="system">{tx('跟随系统', 'System default')}</SelectItem>
                    <SelectItem value="zh-CN">简体中文</SelectItem>
                    <SelectItem value="en-US">English</SelectItem>
                  </SelectContent>
                </Select>
              </SettingRow>
            </SectionBlock>
          </div>
        )}

        {/* 1.5 Smart & Pipelines */}
        {section === 'smart' && (
          <div className="space-y-5 animate-in fade-in-0 duration-150">
            <SectionBlock
              title={tx('离线图片 OCR（Windows 原生 WinRT）', 'Offline Image OCR (Windows Native)')}
            >
              <SettingRow
                title={
                  <span className="inline-flex items-center gap-2">
                    <ScanText className="h-3.5 w-3.5 text-success" />
                    <span>
                      {tx(
                        '新截图自动识别中英文并加密建索引',
                        'Auto-extract text from screenshots locally',
                      )}
                    </span>
                  </span>
                }
                description={tx(
                  '完全本地离线运行，提取文字加密存入数据库，输入关键词或拼音即可搜图',
                  'Runs 100% offline; extracted text is AES-256 encrypted and searchable by keyword or Pinyin',
                )}
              >
                <Badge
                  variant={ocrStatus?.available ? 'success' : 'warning'}
                  className="text-[10.5px]"
                >
                  {ocrStatus?.available
                    ? ocrStatus.activeLanguage || 'Ready'
                    : tx('未检测到语言包', 'Unavailable')}
                </Badge>
                <Switch
                  checked={settings.ocrEnabled}
                  onCheckedChange={(v) => patch({ ocrEnabled: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('历史图片 OCR 补全', 'Backfill existing images')}
                description={tx(
                  `已安装语言：${ocrStatus?.availableLanguages?.join(', ') || '自动检测'}`,
                  `Installed languages: ${ocrStatus?.availableLanguages?.join(', ') || 'Auto'}`,
                )}
              >
                <Button
                  type="button"
                  variant="secondary"
                  size="xs"
                  onClick={() => {
                    if (!isTauriRuntime()) return
                    void clipmasterAPI.backfillImageOcr().then((n) => {
                      notify(
                        n > 0
                          ? tx(
                              `已将 ${n} 张历史图片加入后台 OCR 队列`,
                              `Queued ${n} image(s) for OCR`,
                            )
                          : tx('全部历史图片均已完成 OCR 索引', 'All images already indexed'),
                        'success',
                      )
                    })
                  }}
                >
                  <ScanText className="h-3 w-3" />
                  <span>{tx('补全历史 OCR', 'Backfill OCR')}</span>
                </Button>
              </SettingRow>
            </SectionBlock>

            <SectionBlock title={tx('前台应用感知 · 智能变形粘贴', 'Context-Aware Smart Paste')}>
              <SettingRow
                title={tx('启用上下文智能变形粘贴', 'Enable context-aware paste transforms')}
                description={tx(
                  '根据当前目标软件（微信/VS Code/终端/Obsidian 等）自动适配最佳粘贴格式',
                  'Automatically adapts pasted format based on the active target application',
                )}
              >
                <Switch
                  checked={settings.contextPaste.enabled}
                  onCheckedChange={(v) =>
                    patch({ contextPaste: { ...settings.contextPaste, enabled: v } })
                  }
                />
              </SettingRow>

              {settings.contextPaste.enabled && (
                <>
                  <SettingRow
                    title={tx(
                      '微信 / 飞书 / 记事本自动剥离富文本',
                      'Strip rich formatting in chat apps',
                    )}
                    description={tx(
                      '仅粘贴干净纯文本，去除杂乱字体和底色',
                      'Paste clean plain text without web styles',
                    )}
                  >
                    <Switch
                      checked={settings.contextPaste.stripRichInChat}
                      onCheckedChange={(v) =>
                        patch({ contextPaste: { ...settings.contextPaste, stripRichInChat: v } })
                      }
                    />
                  </SettingRow>

                  <SettingRow
                    title={tx(
                      'IDE / 终端自动清理 PDF 断行与全角标点',
                      'Clean PDF line-breaks in IDEs & terminals',
                    )}
                    description={tx(
                      '粘贴普通段落时合并异常换行并转换全角符号',
                      'Reflow broken lines and normalize full-width punctuation',
                    )}
                  >
                    <Switch
                      checked={settings.contextPaste.cleanPdfInIde}
                      onCheckedChange={(v) =>
                        patch({ contextPaste: { ...settings.contextPaste, cleanPdfInIde: v } })
                      }
                    />
                  </SettingRow>

                  <SettingRow
                    title={tx('唤起面板时启用上下文智能排序', 'Context-aware smart ranking')}
                    description={tx(
                      '在 IDE 里优先代码/JSON，浏览器优先链接/模板',
                      'Prioritize code in IDEs and links in browsers',
                    )}
                  >
                    <Switch
                      checked={settings.contextPaste.smartRanking}
                      onCheckedChange={(v) =>
                        patch({ contextPaste: { ...settings.contextPaste, smartRanking: v } })
                      }
                    />
                  </SettingRow>

                  <SettingRow
                    title={tx(
                      'IDE / 终端 Windows 路径自动转换',
                      'IDE / Terminal Windows path format',
                    )}
                    description={tx(
                      '例如 C:\\Users\\demo → C:/Users/demo 或加双引号',
                      'Convert backslashes or quote paths automatically',
                    )}
                  >
                    <Select
                      value={settings.contextPaste.idePathMode}
                      onValueChange={(v) =>
                        patch({
                          contextPaste: { ...settings.contextPaste, idePathMode: v as IdePathMode },
                        })
                      }
                    >
                      <SelectTrigger className="w-36">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="off">{tx('关闭', 'Off')}</SelectItem>
                        <SelectItem value="forward-slash">{tx('转为 /', 'Forward /')}</SelectItem>
                        <SelectItem value="quoted">{tx('加双引号', 'Quoted')}</SelectItem>
                        <SelectItem value="forward-slash-quoted">
                          {tx('/ + 双引号', '/ + Quoted')}
                        </SelectItem>
                      </SelectContent>
                    </Select>
                  </SettingRow>

                  <SettingRow
                    title={tx(
                      'Obsidian / Typora 粘贴图片自动落盘',
                      'Auto-save images in Markdown editors',
                    )}
                    description={tx(
                      '自动保存 PNG 到素材目录并贴出 ![img](assets/xxx.png)',
                      'Save PNG to assets folder and paste Markdown link',
                    )}
                  >
                    <Switch
                      checked={settings.contextPaste.markdownImageEnabled}
                      onCheckedChange={(v) =>
                        patch({
                          contextPaste: { ...settings.contextPaste, markdownImageEnabled: v },
                        })
                      }
                    />
                  </SettingRow>

                  {settings.contextPaste.markdownImageEnabled && (
                    <div className="p-4 space-y-2.5 bg-foreground/[0.015]">
                      <div className="flex items-center gap-2">
                        <Input
                          value={settings.contextPaste.markdownAssetsDir}
                          onChange={(e) =>
                            patch({
                              contextPaste: {
                                ...settings.contextPaste,
                                markdownAssetsDir: e.target.value,
                              },
                            })
                          }
                          placeholder={tx('素材保存目录路径...', 'Markdown assets directory...')}
                          className="flex-1 font-mono text-[11.5px]"
                        />
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          onClick={() => {
                            if (!isTauriRuntime()) return
                            void clipmasterAPI.pickDirectory().then((dir) => {
                              if (dir) {
                                patch({
                                  contextPaste: {
                                    ...settings.contextPaste,
                                    markdownAssetsDir: dir,
                                  },
                                })
                              }
                            })
                          }}
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                          <span>{tx('选择目录', 'Browse')}</span>
                        </Button>
                      </div>
                      <Input
                        value={settings.contextPaste.markdownLinkPrefix}
                        onChange={(e) =>
                          patch({
                            contextPaste: {
                              ...settings.contextPaste,
                              markdownLinkPrefix: e.target.value,
                            },
                          })
                        }
                        placeholder={tx(
                          'Markdown 链接前缀，如 assets/（留空用绝对路径）',
                          'Link prefix, e.g. assets/',
                        )}
                        className="font-mono text-[11.5px]"
                      />
                    </div>
                  )}
                </>
              )}
            </SectionBlock>

            <SectionBlock title={tx('复制即处理自动化', 'On-Copy Automation')}>
              <SettingRow
                title={tx('复制链接瞬间自动净化追踪参数', 'Auto-clean tracking URLs on copy')}
                description={tx(
                  '自动剥离 utm_*、spm、vd_source、fbclid 等追踪参数并回写干净链接',
                  'Strip utm_*, fbclid, gclid, spm and write clean URL back automatically',
                )}
              >
                <Switch
                  checked={settings.autoCleanUrls}
                  onCheckedChange={(v) => patch({ autoCleanUrls: v })}
                />
              </SettingRow>
            </SectionBlock>
          </div>
        )}

        {/* 2. Appearance */}
        {section === 'appearance' && (
          <div className="space-y-5 animate-in fade-in-0 duration-150">
            <SectionBlock title={tx('主题与强调色', 'Theme & Accent')}>
              <div className="p-4 space-y-3">
                <div>
                  <div className="text-[13px] font-medium text-foreground">
                    {tx('应用主题', 'App theme')}
                  </div>
                  <div className="text-[11.5px] text-muted-foreground">
                    {tx(
                      '8 套适配桌面微光与对比度校准的主题',
                      '8 calibrated studio themes with light & dark support',
                    )}
                  </div>
                </div>

                <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
                  {themeList.map((th) => {
                    const active = settings.theme === th.id
                    return (
                      <button
                        key={th.id}
                        type="button"
                        onClick={() => patch({ theme: th.id })}
                        className={cn(
                          'group rounded-lg border p-2 text-left transition-all',
                          active
                            ? 'border-primary bg-primary/[0.08] ring-1 ring-primary/40'
                            : 'border-border bg-foreground/[0.02] hover:border-border-strong hover:bg-foreground/[0.04]',
                        )}
                      >
                        {/* Mini desktop preview */}
                        <div
                          className="relative mb-2 flex h-11 overflow-hidden rounded-md border border-white/10 p-1 gap-1"
                          style={{ background: th.swatches[0] }}
                        >
                          <div
                            className="w-3.5 rounded-[3px] opacity-80"
                            style={{ background: th.swatches[1] }}
                          />
                          <div
                            className="flex-1 rounded-[3px] p-1 flex flex-col justify-between"
                            style={{ background: th.swatches[1] }}
                          >
                            <div
                              className="h-1 w-8 rounded-full opacity-35"
                              style={{ background: th.swatches[2] }}
                            />
                            <div
                              className="h-1.5 w-6 rounded-full"
                              style={{ background: th.swatches[2] }}
                            />
                          </div>
                          {active && (
                            <span className="absolute right-1 top-1 flex h-4 w-4 items-center justify-center rounded-full bg-primary text-primary-foreground shadow">
                              <Check className="h-2.5 w-2.5" strokeWidth={2.75} />
                            </span>
                          )}
                        </div>
                        <div className="truncate text-[11.5px] font-medium text-foreground">
                          {tx(th.nameZh, th.nameEn)}
                        </div>
                      </button>
                    )
                  })}
                </div>
              </div>

              <SettingRow
                title={tx('强调色覆盖', 'Accent color')}
                description={tx(
                  '默认跟随主题，也可指定独立的全局强调色',
                  'Follow theme default or pick a custom accent',
                )}
              >
                <div className="flex items-center gap-2">
                  <Button
                    type="button"
                    variant={settings.accentColor === 'theme' ? 'primary' : 'outline'}
                    size="xs"
                    onClick={() => patch({ accentColor: 'theme' })}
                  >
                    {tx('跟随主题', 'Theme')}
                  </Button>
                  {(Object.keys(accentPalettes) as Array<Exclude<AccentSetting, 'theme'>>).map(
                    (key) => {
                      const p = accentPalettes[key]
                      const active = settings.accentColor === key
                      return (
                        <button
                          key={key}
                          type="button"
                          onClick={() => patch({ accentColor: key })}
                          title={tx(p.nameZh, p.nameEn)}
                          className={cn(
                            'flex h-6 w-6 items-center justify-center rounded-full transition-transform',
                            active
                              ? 'scale-110 ring-2 ring-foreground ring-offset-2 ring-offset-background'
                              : 'hover:scale-105',
                          )}
                          style={{ background: p.primary }}
                        >
                          {active && <Check className="h-3 w-3 text-white" strokeWidth={2.75} />}
                        </button>
                      )
                    },
                  )}
                </div>
              </SettingRow>
            </SectionBlock>

            <SectionBlock title={tx('材质与排版', 'Material & Layout')}>
              <SettingRow
                title={tx('Windows 11 云母 / 亚克力磨砂特效', 'Windows 11 Mica / Acrylic backdrop')}
                description={tx(
                  '启用系统级窗口模糊质感（支持即时开关）',
                  'System-level translucent backdrop material',
                )}
              >
                <Switch
                  checked={settings.vibrancyEnabled}
                  onCheckedChange={(v) => patch({ vibrancyEnabled: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('列表密度', 'List density')}
                description={tx(
                  '调整历史记录条目的纵向间距与预览行数',
                  'Control row padding and preview lines',
                )}
              >
                <div className="inline-flex rounded-lg border border-border bg-foreground/[0.03] p-0.5">
                  {(['compact', 'normal', 'comfortable'] as const).map((d) => (
                    <button
                      key={d}
                      type="button"
                      onClick={() => patch({ listDensity: d })}
                      className={cn(
                        'rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors',
                        settings.listDensity === d
                          ? 'bg-elevated text-foreground shadow-sm'
                          : 'text-muted-foreground hover:text-foreground',
                      )}
                    >
                      {d === 'compact'
                        ? tx('紧凑', 'Compact')
                        : d === 'normal'
                          ? tx('标准', 'Normal')
                          : tx('舒适', 'Comfortable')}
                    </button>
                  ))}
                </div>
              </SettingRow>

              <SettingRow title={tx('窗口不透明度', 'Window opacity')}>
                <div className="flex w-52 items-center gap-3">
                  <Slider
                    min={0.75}
                    max={1}
                    step={0.01}
                    value={[settings.opacity]}
                    onValueChange={([v]) => patch({ opacity: v })}
                  />
                  <span className="w-10 text-right text-[12px] tabular-nums text-muted-foreground">
                    {Math.round(settings.opacity * 100)}%
                  </span>
                </div>
              </SettingRow>

              <SettingRow title={tx('基础字号', 'Base font size')}>
                <div className="flex w-52 items-center gap-3">
                  <Slider
                    min={12}
                    max={17}
                    step={1}
                    value={[settings.fontSize]}
                    onValueChange={([v]) => patch({ fontSize: v })}
                  />
                  <span className="w-10 text-right text-[12px] tabular-nums text-muted-foreground">
                    {settings.fontSize}px
                  </span>
                </div>
              </SettingRow>
            </SectionBlock>
          </div>
        )}

        {/* 3. Hotkeys */}
        {section === 'hotkeys' && (
          <div className="space-y-5 animate-in fade-in-0 duration-150">
            {hotkeyStatus?.conflictMessage && (
              <div className="flex items-start gap-2.5 rounded-xl border border-warning/35 bg-warning/10 p-3.5 text-[12.5px] text-warning">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
                <div>
                  <div className="font-semibold">{tx('快捷键冲突提示', 'Shortcut conflict')}</div>
                  <div className="mt-0.5 opacity-90">{hotkeyStatus.conflictMessage}</div>
                </div>
              </div>
            )}

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <button
                type="button"
                onClick={() => {
                  void applyHotkeyPreset('coexistence').then(() =>
                    notify(
                      tx('已切换为备用快捷键 (Alt+Shift+V)', 'Switched to Alt+Shift+V preset'),
                      'success',
                    ),
                  )
                }}
                className={cn(
                  'rounded-xl border p-4 text-left transition-colors',
                  hotkeyStatus?.isCoexistenceMode
                    ? 'border-primary bg-primary/[0.07] ring-1 ring-primary/35'
                    : 'border-border bg-surface/45 hover:border-border-strong',
                )}
              >
                <div className="text-[13px] font-semibold text-foreground">
                  {tx('备用快捷键组合', 'Coexistence preset')}
                </div>
                <div className="mt-1 font-mono text-[11.5px] text-primary">
                  Alt + Shift + V / F / Del
                </div>
                <div className="mt-1.5 text-[11.5px] text-muted-foreground">
                  {tx(
                    '避免与系统或其他剪贴板工具快捷键冲突',
                    'Avoids conflicts with Windows Win+V or other tools',
                  )}
                </div>
              </button>

              <button
                type="button"
                onClick={() => {
                  void applyHotkeyPreset('standard').then((st) => {
                    if (st?.conflictMessage) {
                      notify(
                        tx(
                          `已切换，但检测到冲突：${st.conflictMessage}`,
                          `Switched with conflict: ${st.conflictMessage}`,
                        ),
                        'warning',
                      )
                    } else {
                      notify(
                        tx('已切换为标准快捷键 (Ctrl+Shift+V)', 'Switched to Ctrl+Shift+V preset'),
                        'success',
                      )
                    }
                  })
                }}
                className={cn(
                  'rounded-xl border p-4 text-left transition-colors',
                  hotkeyStatus && !hotkeyStatus.isCoexistenceMode
                    ? 'border-primary bg-primary/[0.07] ring-1 ring-primary/35'
                    : 'border-border bg-surface/45 hover:border-border-strong',
                )}
              >
                <div className="text-[13px] font-semibold text-foreground">
                  {tx('标准快捷键组合', 'Standard preset')}
                </div>
                <div className="mt-1 font-mono text-[11.5px] text-primary">
                  Ctrl + Shift + V / F / Del
                </div>
                <div className="mt-1.5 text-[11.5px] text-muted-foreground">
                  {tx(
                    '经典剪贴板唤起与检索快捷组合',
                    'Classic clipboard launcher and quick-search bindings',
                  )}
                </div>
              </button>
            </div>

            <SectionBlock
              title={tx(
                '当前绑定状态（点击任意项录制自定义快捷键）',
                'Active Bindings (click to record)',
              )}
            >
              {[
                {
                  key: 'hotkey' as const,
                  label: tx('唤起快速粘贴', 'Toggle Quick Paste'),
                  val: settings.hotkey,
                  ok: hotkeyStatus?.hotkeyActive ?? true,
                  allowClear: false,
                },
                {
                  key: 'searchHotkey' as const,
                  label: tx('打开并聚焦搜索', 'Open & Focus Search'),
                  val: settings.searchHotkey,
                  ok: hotkeyStatus?.searchHotkeyActive ?? true,
                  allowClear: false,
                },
                {
                  key: 'redactHotkey' as const,
                  label: tx('全局一键脱敏粘贴', 'Global Redact & Paste'),
                  val: settings.redactHotkey,
                  ok: hotkeyStatus?.redactHotkeyActive ?? true,
                  allowClear: true,
                },
                {
                  key: 'plainPasteHotkey' as const,
                  label: tx('全局纯文本粘贴', 'Global Plain Text Paste'),
                  val: settings.plainPasteHotkey,
                  ok: hotkeyStatus?.plainPasteHotkeyActive ?? false,
                  allowClear: true,
                },
                {
                  key: 'pauseToggleHotkey' as const,
                  label: tx('一键暂停/恢复监控', 'Toggle Pause Monitoring'),
                  val: settings.pauseToggleHotkey,
                  ok: hotkeyStatus?.pauseToggleHotkeyActive ?? false,
                  allowClear: true,
                },
                {
                  key: 'clearHotkey' as const,
                  label: tx('清理未保护历史', 'Clear Unprotected History'),
                  val: settings.clearHotkey,
                  ok: hotkeyStatus?.clearHotkeyActive ?? true,
                  allowClear: true,
                },
              ].map((row) => (
                <SettingRow key={row.key} title={row.label}>
                  <HotkeyRecorder
                    value={row.val}
                    active={row.ok}
                    allowClear={row.allowClear}
                    onChange={(next) => patch({ [row.key]: next } as Partial<Settings>)}
                  />
                </SettingRow>
              ))}
            </SectionBlock>
          </div>
        )}

        {/* 4. Privacy */}
        {section === 'privacy' && (
          <div className="space-y-5 animate-in fade-in-0 duration-150">
            <SectionBlock title={tx('敏感内容拦截', 'Sensitive Content Guard')}>
              <SettingRow
                title={tx('自动跳过敏感内容', 'Automatically skip sensitive content')}
                description={tx(
                  '在落盘前自动拦截密码、Token、私钥、银行卡号与身份证号',
                  'Block passwords, API tokens, private keys, payment cards, and ID numbers before saving',
                )}
              >
                <Switch
                  checked={settings.ignoreSensitive}
                  onCheckedChange={(v) => patch({ ignoreSensitive: v })}
                />
              </SettingRow>

              {settings.ignoreSensitive && (
                <div className="bg-foreground/[0.015] px-4 py-3 flex flex-wrap items-center gap-6">
                  {[
                    {
                      key: 'credentials' as const,
                      label: tx('凭据 / API Key / JWT', 'Credentials / API Keys / JWT'),
                    },
                    {
                      key: 'paymentCards' as const,
                      label: tx('银行卡号（Luhn 校验）', 'Payment cards (Luhn)'),
                    },
                    {
                      key: 'identityNumbers' as const,
                      label: tx('18 位身份证号校验', '18-digit ID numbers'),
                    },
                  ].map((rule) => (
                    <label
                      key={rule.key}
                      className="flex cursor-pointer items-center gap-2 text-[12px] text-foreground"
                    >
                      <Checkbox
                        checked={settings.sensitiveRules[rule.key]}
                        onCheckedChange={(v) =>
                          patch({
                            sensitiveRules: { ...settings.sensitiveRules, [rule.key]: Boolean(v) },
                          })
                        }
                      />
                      <span>{rule.label}</span>
                    </label>
                  ))}
                </div>
              )}
            </SectionBlock>

            <SectionBlock title={tx('黑名单与忽略规则', 'Blocklist & Ignore Rules')}>
              <div className="p-4 space-y-3">
                <div>
                  <div className="text-[13px] font-medium text-foreground">
                    {tx('应用黑名单', 'Blocked applications')}
                  </div>
                  <div className="text-[11.5px] text-muted-foreground">
                    {tx(
                      '阻止来自以下应用的剪贴板内容进入历史',
                      'Ignore clipboard updates from these apps',
                    )}
                  </div>
                </div>
                <div className="flex gap-2">
                  <Input
                    value={newBlockedApp}
                    onChange={(e) => setNewBlockedApp(e.target.value)}
                    onKeyDown={(e) => e.key === 'Enter' && addBlockedApp()}
                    placeholder={tx(
                      '如：KeePass、1Password、Bitwarden',
                      'e.g. KeePass, 1Password, Bitwarden',
                    )}
                    className="flex-1"
                  />
                  <Button type="button" variant="secondary" size="sm" onClick={addBlockedApp}>
                    <Plus className="h-3.5 w-3.5" />
                    <span>{tx('添加', 'Add')}</span>
                  </Button>
                </div>
                {settings.blockedApplications.length > 0 && (
                  <div className="flex flex-wrap gap-1.5">
                    {settings.blockedApplications.map((app) => (
                      <Badge key={app} variant="secondary" className="py-1 pl-2 pr-1">
                        <span>{app}</span>
                        <button
                          type="button"
                          onClick={() =>
                            patch({
                              blockedApplications: settings.blockedApplications.filter(
                                (a) => a !== app,
                              ),
                            })
                          }
                          className="rounded p-0.5 hover:bg-foreground/10"
                        >
                          <X className="h-3 w-3" />
                        </button>
                      </Badge>
                    ))}
                  </div>
                )}
              </div>

              <div className="p-4 space-y-3">
                <div>
                  <div className="text-[13px] font-medium text-foreground">
                    {tx('自定义忽略规则（正则表达式）', 'Custom ignore regex rules')}
                  </div>
                  <div className="text-[11.5px] text-muted-foreground">
                    {tx(
                      '匹配到的剪贴板文本将被静默跳过',
                      'Clipboard text matching any pattern is skipped',
                    )}
                  </div>
                </div>
                <div className="flex gap-2">
                  <Input
                    value={newIgnoredRegex}
                    onChange={(e) => setNewIgnoredRegex(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') void addIgnoredRegex()
                    }}
                    placeholder={tx(
                      '输入正则表达式，例如 ^INTERNAL_SECRET_',
                      'Regex pattern, e.g. ^INTERNAL_SECRET_',
                    )}
                    className="flex-1 font-mono"
                  />
                  <Button
                    type="button"
                    variant="secondary"
                    size="sm"
                    onClick={() => void addIgnoredRegex()}
                  >
                    <Plus className="h-3.5 w-3.5" />
                    <span>{tx('添加', 'Add')}</span>
                  </Button>
                </div>
                {settings.ignoredPatterns.length > 0 && (
                  <div className="space-y-1.5">
                    {settings.ignoredPatterns.map((pat) => (
                      <div
                        key={pat}
                        className="flex items-center justify-between rounded-md border border-border bg-foreground/[0.02] px-3 py-1.5 font-mono text-[11.5px] text-muted-foreground"
                      >
                        <span className="truncate">{pat}</span>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-xs"
                          onClick={() =>
                            patch({
                              ignoredPatterns: settings.ignoredPatterns.filter((p) => p !== pat),
                            })
                          }
                        >
                          <X className="h-3 w-3" />
                        </Button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
              <div className="p-4 space-y-3">
                <div>
                  <div className="text-[13px] font-medium text-foreground">
                    {tx('自定义脱敏规则（正则替换）', 'Custom redaction rules')}
                  </div>
                  <div className="text-[11.5px] text-muted-foreground">
                    {tx(
                      '如公司内网域名、工号或订单号；会在一键脱敏和截图 OCR 检测中生效',
                      'Redact custom IDs, internal domains, or order numbers in text and screenshots',
                    )}
                  </div>
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                  <Input
                    value={newRuleName}
                    onChange={(e) => setNewRuleName(e.target.value)}
                    placeholder={tx('规则名（如：工号）', 'Name (e.g. Employee ID)')}
                  />
                  <Input
                    value={newRulePattern}
                    onChange={(e) => setNewRulePattern(e.target.value)}
                    placeholder={tx('正则（如：EMP-\\d{5}）', 'Regex (e.g. EMP-\\d{5})')}
                    className="font-mono"
                  />
                  <div className="flex gap-1.5">
                    <Input
                      value={newRuleReplacement}
                      onChange={(e) => setNewRuleReplacement(e.target.value)}
                      placeholder="[REDACTED]"
                      className="font-mono flex-1"
                    />
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      onClick={() => void addCustomRedactorRule()}
                    >
                      <Plus className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </div>
                {(settings.redactorRules.customRules?.length ?? 0) > 0 && (
                  <div className="space-y-1.5">
                    {(settings.redactorRules.customRules ?? []).map((rule) => (
                      <div
                        key={rule.id}
                        className="flex items-center justify-between gap-2 rounded-md border border-border bg-foreground/[0.02] px-3 py-1.5 text-[11.5px]"
                      >
                        <div className="flex items-center gap-2 min-w-0">
                          <Switch
                            checked={rule.enabled}
                            onCheckedChange={(v) =>
                              patch({
                                redactorRules: {
                                  ...settings.redactorRules,
                                  customRules: (settings.redactorRules.customRules ?? []).map(
                                    (r) => (r.id === rule.id ? { ...r, enabled: v } : r),
                                  ),
                                },
                              })
                            }
                          />
                          <span className="font-medium text-foreground shrink-0">{rule.name}</span>
                          <span className="truncate font-mono text-muted-foreground">
                            {rule.pattern} → {rule.replacement}
                          </span>
                        </div>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-xs"
                          onClick={() =>
                            patch({
                              redactorRules: {
                                ...settings.redactorRules,
                                customRules: (settings.redactorRules.customRules ?? []).filter(
                                  (r) => r.id !== rule.id,
                                ),
                              },
                            })
                          }
                        >
                          <X className="h-3 w-3" />
                        </Button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </SectionBlock>
          </div>
        )}

        {/* 5. Storage & About */}
        {section === 'storage' && (
          <div className="space-y-5 animate-in fade-in-0 duration-150">
            {storageHealth?.loadFailed && (
              <div className="flex items-start gap-2.5 rounded-xl border border-destructive/35 bg-destructive/10 p-3.5 text-[12.5px] text-destructive">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
                <div>{storageHealth.lastError ?? tx('数据库加载异常', 'Database load issue')}</div>
              </div>
            )}

            <SectionBlock title={tx('历史保留策略', 'Retention Policy')}>
              <SettingRow
                title={tx('最大历史条数', 'Maximum history items')}
                description={tx(
                  '超出上限后自动淘汰最旧的未保护记录',
                  'Oldest unprotected items are pruned beyond this limit',
                )}
              >
                <div className="flex w-52 items-center gap-3">
                  <Slider
                    min={100}
                    max={5000}
                    step={100}
                    value={[settings.maxHistory]}
                    onValueChange={([v]) => patch({ maxHistory: v })}
                  />
                  <span className="w-12 text-right text-[12px] tabular-nums text-muted-foreground">
                    {settings.maxHistory}
                  </span>
                </div>
              </SettingRow>

              <SettingRow
                title={tx('自动清理周期', 'Auto-delete age')}
                description={tx(
                  '自动清理超过指定天数的普通记录',
                  'Automatically prune unprotected items older than N days',
                )}
              >
                <div className="flex w-52 items-center gap-3">
                  <Slider
                    min={0}
                    max={180}
                    step={5}
                    value={[settings.autoDeleteDays]}
                    onValueChange={([v]) => patch({ autoDeleteDays: v })}
                  />
                  <span className="w-12 text-right text-[12px] tabular-nums text-muted-foreground">
                    {settings.autoDeleteDays === 0
                      ? tx('永不', 'Never')
                      : tx(`${settings.autoDeleteDays} 天`, `${settings.autoDeleteDays}d`)}
                  </span>
                </div>
              </SettingRow>

              <SettingRow
                title={tx('验证码自动过期', 'OTP code auto-expiry')}
                description={tx(
                  '识别为一次性验证码后在指定分钟后自动清除',
                  'Auto-expire detected OTP codes after N minutes',
                )}
              >
                <div className="flex w-52 items-center gap-3">
                  <Slider
                    min={0}
                    max={60}
                    step={5}
                    value={[settings.verificationCodeTtlMinutes]}
                    onValueChange={([v]) => patch({ verificationCodeTtlMinutes: v })}
                  />
                  <span className="w-12 text-right text-[12px] tabular-nums text-muted-foreground">
                    {settings.verificationCodeTtlMinutes === 0
                      ? tx('关闭', 'Off')
                      : tx(
                          `${settings.verificationCodeTtlMinutes} 分`,
                          `${settings.verificationCodeTtlMinutes}m`,
                        )}
                  </span>
                </div>
              </SettingRow>
            </SectionBlock>

            <SectionBlock title={tx('迁移、备份与存储健康', 'Migration, Backup & Storage Health')}>
              <SettingRow
                title={tx('导入本地 ClipMaster 历史数据', 'Import local ClipMaster data')}
                description={
                  legacyInfo?.found
                    ? tx(
                        `发现 ${legacyInfo.totalItems} 条可导入记录与 ${legacyInfo.imageFilesCount} 张图片（只读导入）`,
                        `Found ${legacyInfo.totalItems} items and ${legacyInfo.imageFilesCount} images (read-only)`,
                      )
                    : tx(
                        '未在本机发现其他可导入的 ClipMaster 数据目录',
                        'No other local ClipMaster data directory detected',
                      )
                }
              >
                <Button
                  type="button"
                  variant="primary"
                  size="sm"
                  disabled={!legacyInfo?.found}
                  onClick={() => setLegacyWizardOpen(true)}
                >
                  <DownloadCloud className="h-3.5 w-3.5" />
                  <span>{tx('打开导入向导', 'Open wizard')}</span>
                </Button>
              </SettingRow>

              {storageHealth && (
                <div className="p-4 space-y-2 text-[12px]">
                  <div className="flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2 font-medium text-foreground">
                      <HardDrive className="h-4 w-4 text-muted-foreground" />
                      <span>
                        {tx('独立加密数据库 (SQLite WAL + DPAPI)', 'Encrypted SQLite WAL + DPAPI')}
                      </span>
                      {storageHealth.portableMode && (
                        <Badge variant="accent" className="text-[10px]">
                          {tx('便携模式', 'Portable')}
                        </Badge>
                      )}
                    </span>
                    <Badge
                      variant="subtle"
                      className={
                        storageHealth.encryption === 'encrypted' ? 'text-success' : 'text-warning'
                      }
                    >
                      {storageHealth.encryption === 'encrypted'
                        ? 'AES-256-GCM'
                        : tx('明文', 'Plain')}
                    </Badge>
                  </div>
                  <div className="font-mono text-[11px] text-muted-foreground break-all">
                    {storageHealth.dbPath}
                  </div>
                  <div className="flex items-center gap-4 pt-1 text-muted-foreground tabular-nums">
                    <span>
                      {tx('数据库：', 'DB: ')}
                      {formatBytes(storageHealth.dbSizeBytes)}
                    </span>
                    <span>
                      {tx('图片缓存：', 'Images: ')}
                      {storageHealth.imagesCount} ({formatBytes(storageHealth.imagesSizeBytes)})
                    </span>
                  </div>
                </div>
              )}

              <SettingRow
                title={tx('备份与缓存维护', 'Backup & cache maintenance')}
                description={tx(
                  '导出兼容 JSON 备份、导入备份或清理孤立图片缓存',
                  'Export/import JSON backup or clean orphan cached images',
                )}
              >
                <Button
                  type="button"
                  variant="secondary"
                  size="xs"
                  onClick={() => void handleExport()}
                >
                  <Download className="h-3.5 w-3.5" />
                  <span>{tx('导出 JSON', 'Export')}</span>
                </Button>
                <Button type="button" variant="secondary" size="xs" asChild>
                  <label className="cursor-pointer">
                    <Upload className="h-3.5 w-3.5" />
                    <span>{tx('导入 JSON', 'Import')}</span>
                    <input
                      type="file"
                      accept=".json"
                      onChange={handleImportFile}
                      className="hidden"
                    />
                  </label>
                </Button>
                <Button
                  type="button"
                  variant="secondary"
                  size="xs"
                  onClick={() => {
                    if (!isTauriRuntime()) return
                    void clipmasterAPI.cleanupImageCache().then((res) => {
                      void refreshStorageHealth()
                      notify(
                        t('toast.cacheCleaned', {
                          count: res.deleted,
                          size: formatBytes(res.bytes),
                        }),
                        'success',
                      )
                    })
                  }}
                >
                  <Sparkles className="h-3.5 w-3.5" />
                  <span>{tx('清理图片缓存', 'Clean cache')}</span>
                </Button>
              </SettingRow>

              <SettingRow
                title={tx('口令加密完整备份 (.cmbackup)', 'Encrypted full backup (.cmbackup)')}
                description={tx(
                  'PBKDF2-HMAC-SHA256 + AES-256-GCM，支持连同图片、标题、模板跨设备安全迁移',
                  'PBKDF2 + AES-256-GCM archive including images, titles, and templates',
                )}
              >
                <Button
                  type="button"
                  variant="primary"
                  size="xs"
                  onClick={() => setEncryptedBackupMode('export')}
                >
                  <Lock className="h-3.5 w-3.5" />
                  <span>{tx('加密导出', 'Export')}</span>
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  size="xs"
                  onClick={() => setEncryptedBackupMode('import')}
                >
                  <Upload className="h-3.5 w-3.5" />
                  <span>{tx('加密恢复', 'Restore')}</span>
                </Button>
              </SettingRow>
            </SectionBlock>

            <SectionBlock
              title={tx('端到端加密文件夹同步（零云端）', 'Encrypted Folder Sync (Zero-Cloud)')}
            >
              <div className="space-y-3 p-4 text-[12px]">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="text-[11.5px] leading-relaxed text-muted-foreground">
                    {tx(
                      '将每台设备的加密快照写入本地同步文件夹（如 OneDrive、Syncthing、Dropbox 或 NAS），不开放任何端口。',
                      'Writes per-device AES-256-GCM snapshots into any local synced folder (OneDrive, Syncthing, Dropbox, NAS) with zero open ports.',
                    )}
                  </div>
                  <Badge variant={syncStatus?.enabled ? 'accent' : 'secondary'}>
                    {syncStatus?.enabled ? tx('已启用', 'Enabled') : tx('未启用', 'Disabled')}
                  </Badge>
                </div>

                <div className="grid grid-cols-1 gap-2.5">
                  <div className="flex gap-2">
                    <Input
                      value={syncDir}
                      onChange={(e) => setSyncDir(e.target.value)}
                      placeholder={tx(
                        '同步文件夹路径（例如 D:\\OneDrive\\ClipMasterSync）',
                        'Sync folder path (e.g. D:\\OneDrive\\ClipMasterSync)',
                      )}
                      className="flex-1 font-mono text-[11.5px]"
                    />
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      disabled={syncBusy}
                      onClick={() => {
                        if (!isTauriRuntime()) return
                        void clipmasterAPI.pickDirectory().then((dir) => {
                          if (dir) setSyncDir(dir)
                        })
                      }}
                    >
                      <FolderOpen className="h-3.5 w-3.5" />
                      <span>{tx('浏览', 'Browse')}</span>
                    </Button>
                  </div>

                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                    <Input
                      type="password"
                      value={syncPassphrase}
                      onChange={(e) => setSyncPassphrase(e.target.value)}
                      placeholder={
                        syncStatus?.hasPassphrase
                          ? tx('留空保持当前口令', 'Leave blank to keep passphrase')
                          : tx('设置多端共用同步口令', 'Shared sync passphrase')
                      }
                      className="sm:col-span-1"
                    />
                    <Select
                      value={syncScope}
                      onValueChange={(v) => setSyncScope(v as FolderSyncScope)}
                    >
                      <SelectTrigger>
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="favorites-and-templates">
                          {tx('仅置顶、收藏与模板', 'Pinned, favorites & templates')}
                        </SelectItem>
                        <SelectItem value="all-text">
                          {tx('全部文本历史（不含图片/文件）', 'All text (no images/files)')}
                        </SelectItem>
                      </SelectContent>
                    </Select>
                    <Select value={syncInterval} onValueChange={setSyncInterval}>
                      <SelectTrigger>
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="1">{tx('每 1 分钟', 'Every 1 min')}</SelectItem>
                        <SelectItem value="5">{tx('每 5 分钟', 'Every 5 min')}</SelectItem>
                        <SelectItem value="15">{tx('每 15 分钟', 'Every 15 min')}</SelectItem>
                        <SelectItem value="30">{tx('每 30 分钟', 'Every 30 min')}</SelectItem>
                        <SelectItem value="60">{tx('每 60 分钟', 'Every 60 min')}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    type="button"
                    variant="primary"
                    size="xs"
                    disabled={syncBusy}
                    onClick={() => void handleSaveFolderSync()}
                  >
                    <Lock className="h-3.5 w-3.5" />
                    <span>
                      {syncStatus?.enabled
                        ? tx('保存配置并同步', 'Save & sync')
                        : tx('启用并首次同步', 'Enable & sync')}
                    </span>
                  </Button>
                  <Button
                    type="button"
                    variant="secondary"
                    size="xs"
                    disabled={syncBusy || !syncStatus?.enabled}
                    onClick={() => void handleRunFolderSync()}
                  >
                    <RefreshCw className={cn('h-3.5 w-3.5', syncBusy && 'animate-spin')} />
                    <span>{tx('立即同步', 'Sync now')}</span>
                  </Button>
                  {syncStatus?.enabled && (
                    <Button
                      type="button"
                      variant="ghost"
                      size="xs"
                      disabled={syncBusy}
                      onClick={() => void handleDisableFolderSync()}
                    >
                      <span>{tx('停用', 'Disable')}</span>
                    </Button>
                  )}
                </div>

                {syncStatus &&
                  (syncStatus.deviceId || syncStatus.lastSyncAt || syncStatus.lastError) && (
                    <div className="space-y-1 rounded-lg border border-border bg-surface/60 px-3 py-2 text-[11px] text-muted-foreground">
                      <div className="flex flex-wrap gap-x-4 gap-y-1 tabular-nums">
                        {syncStatus.deviceId && (
                          <span>
                            {tx('本机 ID：', 'Device: ')}
                            <code className="font-mono text-foreground">{syncStatus.deviceId}</code>
                          </span>
                        )}
                        <span>
                          {tx('远端设备：', 'Remote devices: ')}
                          {syncStatus.remoteDevices}
                        </span>
                        <span>
                          {tx('已同步条目：', 'Synced items: ')}
                          {syncStatus.syncedItems}
                        </span>
                        {syncStatus.lastSyncAt && (
                          <span>
                            {tx('上次同步：', 'Last sync: ')}
                            {new Date(syncStatus.lastSyncAt).toLocaleString()}
                          </span>
                        )}
                      </div>
                      {syncStatus.lastError && (
                        <div className="flex items-start gap-1.5 text-destructive">
                          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                          <span className="break-all">{syncStatus.lastError}</span>
                        </div>
                      )}
                    </div>
                  )}
              </div>
            </SectionBlock>

            <SectionBlock title={tx('诊断与日志', 'Diagnostics & Logs')}>
              <SettingRow
                title={tx('运行日志目录', 'Runtime log directory')}
                description={
                  <span className="break-all font-mono text-[11px]">
                    {logDir ?? tx('仅在桌面端运行时可用', 'Available in desktop app only')}
                  </span>
                }
              >
                <div className="flex items-center gap-2">
                  <Button
                    type="button"
                    variant="secondary"
                    size="xs"
                    onClick={() => {
                      if (!isTauriRuntime()) return
                      void clipmasterAPI
                        .openLogDir()
                        .then(() => notify(tx('已打开日志目录', 'Opened log directory'), 'success'))
                        .catch((err) =>
                          notify(
                            `${tx('打开日志目录失败', 'Failed to open log directory')}: ${String(err)}`,
                            'danger',
                          ),
                        )
                    }}
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    <span>{tx('打开日志目录', 'Open log folder')}</span>
                  </Button>
                  <Button
                    type="button"
                    variant="secondary"
                    size="xs"
                    onClick={() => {
                      if (!isTauriRuntime()) return
                      void clipmasterAPI
                        .exportDiagnostics()
                        .then((path) =>
                          notify(
                            `${tx('已导出诊断包', 'Diagnostics bundle exported')}: ${path}`,
                            'success',
                          ),
                        )
                        .catch((err) =>
                          notify(
                            `${tx('导出诊断包失败', 'Failed to export diagnostics')}: ${String(err)}`,
                            'danger',
                          ),
                        )
                    }}
                  >
                    <Download className="h-3.5 w-3.5" />
                    <span>{tx('导出诊断包', 'Export diagnostics')}</span>
                  </Button>
                </div>
              </SettingRow>
            </SectionBlock>

            <SectionBlock title={tx('软件更新', 'Software Updates')}>
              <SettingRow
                title={tx('自动检查更新', 'Automatically check for updates')}
                description={tx(
                  '后台按设定频率检查 GitHub Releases，发现新版本时在此提示',
                  'Check GitHub Releases in the background and surface new versions here',
                )}
              >
                <Switch
                  checked={settings.autoCheckUpdates}
                  onCheckedChange={(v) => patch({ autoCheckUpdates: v })}
                />
              </SettingRow>

              <SettingRow
                title={tx('检查频率', 'Check frequency')}
                description={tx('自动检查更新的间隔', 'How often to check for updates')}
              >
                <Select
                  value={String(settings.updateCheckIntervalHours)}
                  onValueChange={(v) => patch({ updateCheckIntervalHours: Number(v) })}
                  disabled={!settings.autoCheckUpdates}
                >
                  <SelectTrigger className="w-36">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="6">{tx('每 6 小时', 'Every 6 hours')}</SelectItem>
                    <SelectItem value="12">{tx('每 12 小时', 'Every 12 hours')}</SelectItem>
                    <SelectItem value="24">{tx('每天', 'Daily')}</SelectItem>
                    <SelectItem value="72">{tx('每 3 天', 'Every 3 days')}</SelectItem>
                    <SelectItem value="168">{tx('每周', 'Weekly')}</SelectItem>
                    {![6, 12, 24, 72, 168].includes(settings.updateCheckIntervalHours) && (
                      <SelectItem value={String(settings.updateCheckIntervalHours)}>
                        {tx(
                          `${settings.updateCheckIntervalHours} 小时`,
                          `${settings.updateCheckIntervalHours}h`,
                        )}
                      </SelectItem>
                    )}
                  </SelectContent>
                </Select>
              </SettingRow>

              <div className="space-y-3 p-4 text-[12px]">
                <div className="flex items-center justify-between gap-3">
                  <div className="flex items-center gap-2 font-medium text-foreground">
                    <RefreshCw
                      className={cn(
                        'h-4 w-4 text-muted-foreground',
                        updateChecking && 'animate-spin',
                      )}
                    />
                    <span>
                      {tx('当前版本', 'Current version')} v{appVersion}
                    </span>
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={updateChecking}
                    onClick={() => void checkForUpdates()}
                  >
                    {updateChecking
                      ? tx('检查中…', 'Checking…')
                      : tx('检查更新', 'Check for updates')}
                  </Button>
                </div>

                {updateError && (
                  <div className="flex items-start gap-2 text-destructive">
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span className="break-all">{updateError}</span>
                  </div>
                )}

                {updateInfo && !updateInfo.available && (
                  <div className="text-success">
                    {tx('已是最新版本', 'You are on the latest version')}
                  </div>
                )}

                {updateInfo && updateInfo.available && (
                  <div className="space-y-2.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <Badge variant="accent">v{updateInfo.latestVersion}</Badge>
                      {updateInfo.publishedAt &&
                        !Number.isNaN(new Date(updateInfo.publishedAt).getTime()) && (
                          <span className="text-muted-foreground">
                            {tx('发布于', 'Published')}{' '}
                            {new Date(updateInfo.publishedAt).toLocaleString()}
                          </span>
                        )}
                      {updateInfo.assetSize ? (
                        <span className="text-muted-foreground">
                          · {formatBytes(updateInfo.assetSize)}
                        </span>
                      ) : null}
                    </div>

                    {updateNotes && (
                      <div className="max-h-40 overflow-auto whitespace-pre-wrap rounded-lg border border-border bg-surface/60 p-3 text-[11.5px] leading-relaxed text-muted-foreground">
                        {updateNotes}
                      </div>
                    )}

                    {updateDownload && updateDownload.phase === 'downloading' && (
                      <div>
                        <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
                          <div
                            className="h-full bg-primary transition-all"
                            style={{ width: `${updateDownload.percent}%` }}
                          />
                        </div>
                        <div className="mt-1 flex items-center justify-between text-[11px] tabular-nums text-muted-foreground">
                          <span>{tx('下载中', 'Downloading')}</span>
                          <span>
                            {formatBytes(updateDownload.downloaded)} /{' '}
                            {formatBytes(updateDownload.total || (updateInfo.assetSize ?? 0))} ·{' '}
                            {Math.round(updateDownload.percent)}%
                          </span>
                        </div>
                      </div>
                    )}

                    {updateDownload?.phase === 'verifying' && (
                      <div className="flex items-center gap-2 text-muted-foreground">
                        <RefreshCw className="h-3.5 w-3.5 animate-spin" />
                        <span>{tx('正在校验安装包…', 'Verifying installer…')}</span>
                      </div>
                    )}

                    {updateDownload?.phase === 'error' && (
                      <div className="break-all text-destructive">{updateDownload.message}</div>
                    )}

                    {updateResult ? (
                      <div className="space-y-2">
                        <div
                          className={cn(
                            'flex items-center gap-2',
                            updateResult.verified ? 'text-success' : 'text-warning',
                          )}
                        >
                          <Check className="h-3.5 w-3.5" />
                          <span>
                            {updateResult.verified
                              ? tx('已下载并通过 SHA-256 校验', 'Downloaded and SHA-256 verified')
                              : tx(
                                  '已下载（未找到校验文件）',
                                  'Downloaded (checksums unavailable)',
                                )}
                          </span>
                        </div>
                        <div className="break-all font-mono text-[11px] text-muted-foreground">
                          {updateResult.path}
                        </div>
                        <div className="flex flex-wrap gap-2">
                          {!updateInfo.isPortableAsset && (
                            <Button
                              type="button"
                              variant="primary"
                              size="sm"
                              disabled={!updateResult.verified}
                              onClick={() => void launchInstaller()}
                            >
                              <DownloadCloud className="h-3.5 w-3.5" />
                              <span>{tx('运行安装程序', 'Run installer')}</span>
                            </Button>
                          )}
                          <Button
                            type="button"
                            variant={updateInfo.isPortableAsset ? 'primary' : 'outline'}
                            size="sm"
                            onClick={() =>
                              void clipmasterAPI.showFileInFolder(updateResult.path).catch(() => {})
                            }
                          >
                            <FolderOpen className="h-3.5 w-3.5" />
                            <span>
                              {updateInfo.isPortableAsset
                                ? tx('打开目录替换便携版', 'Open folder to replace')
                                : tx('打开所在文件夹', 'Show in folder')}
                            </span>
                          </Button>
                        </div>
                        <div className="text-[11px] text-muted-foreground">
                          {updateInfo.isPortableAsset
                            ? tx(
                                '当前为便携模式：已下载便携版可执行文件，退出后替换即可完成升级。',
                                'Portable mode: replace the executable after quitting to finish upgrading.',
                              )
                            : tx(
                                '不会静默安装：运行后请按安装向导完成。',
                                'No silent install — follow the setup wizard.',
                              )}
                        </div>
                      </div>
                    ) : (
                      <Button
                        type="button"
                        variant="primary"
                        size="sm"
                        disabled={
                          updateDownload?.phase === 'downloading' ||
                          updateDownload?.phase === 'verifying'
                        }
                        onClick={() => void downloadUpdate()}
                      >
                        <Download className="h-3.5 w-3.5" />
                        <span>
                          {updateDownload?.phase === 'downloading'
                            ? tx('下载中…', 'Downloading…')
                            : updateDownload?.phase === 'verifying'
                              ? tx('校验中…', 'Verifying…')
                              : tx('下载安装包', 'Download installer')}
                        </span>
                      </Button>
                    )}
                  </div>
                )}
              </div>
            </SectionBlock>

            <SectionBlock title={tx('危险操作与关于', 'Danger Zone & About')}>
              <SettingRow
                title={tx('清理历史记录', 'Clear history')}
                description={tx(
                  '清理操作仅影响当前应用历史数据，清空后无法恢复',
                  'Only affects ClipMaster history; cannot be undone',
                )}
              >
                <Button
                  type="button"
                  variant="outline"
                  size="xs"
                  onClick={() => {
                    void clearHistory().then(() =>
                      notify(
                        tx('已清理未置顶/未收藏记录', 'Cleared unpinned & unfavorited items'),
                        'success',
                      ),
                    )
                  }}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  <span>{tx('清理普通历史', 'Clear normal')}</span>
                </Button>
                <Button
                  type="button"
                  variant="destructive"
                  size="xs"
                  onClick={() => setConfirmClearDialog(true)}
                >
                  {tx('清空全部', 'Clear all')}
                </Button>
              </SettingRow>

              <SettingRow
                title={`ClipMaster v${appVersion}`}
                description={tx(
                  'Rust + Tauri v2 · Windows 本地优先加密剪贴板管理器',
                  'Rust + Tauri v2 · Local-first encrypted clipboard manager',
                )}
              >
                <Badge variant="accent">
                  <Info className="h-3 w-3" />
                  <span>UI v2</span>
                </Badge>
              </SettingRow>
            </SectionBlock>
          </div>
        )}
      </div>

      {/* Radix Confirm Clear All Dialog */}
      <Dialog open={confirmClearDialog} onOpenChange={setConfirmClearDialog}>
        <DialogContent className="max-w-[420px] p-0 overflow-hidden">
          <DialogHeader>
            <DialogTitle>
              {tx('确认清空全部剪贴板历史？', 'Clear all clipboard history?')}
            </DialogTitle>
            <DialogDescription>
              {tx(
                '此操作将永久删除包括置顶和收藏在内的所有剪贴板记录及关联缓存，且无法撤销。',
                'This permanently deletes every item—including pinned and favorited entries—and cannot be undone.',
              )}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button type="button" variant="ghost" onClick={() => setConfirmClearDialog(false)}>
              {tx('取消', 'Cancel')}
            </Button>
            <Button
              type="button"
              variant="destructive"
              onClick={() => {
                void clearAllHistory().then(() => {
                  setConfirmClearDialog(false)
                  notify(tx('已清空全部剪贴板历史', 'Cleared all clipboard history'), 'warning')
                })
              }}
            >
              {tx('确认清空', 'Clear all')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Suspense fallback={null}>
        <EncryptedBackupModal
          mode={encryptedBackupMode}
          onClose={() => setEncryptedBackupMode(null)}
        />
      </Suspense>
    </div>
  )
}

export default SettingsPanel
