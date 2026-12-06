import React, { useState } from 'react'
import {
  Database,
  Download,
  DownloadCloud,
  Keyboard,
  Palette,
  Shield,
  Sliders,
  Sparkles,
  Trash2,
  Upload,
  Check,
  AlertTriangle,
  Plus,
  X,
} from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '../api/bridge'
import { accentPalettes, themeList } from '../theme'
import { formatBytes } from '../utils/search'
import type { AccentSetting, Settings } from '../types/clipboard'

type Section = 'general' | 'hotkeys' | 'appearance' | 'privacy' | 'storage'

const ToggleRow: React.FC<{
  title: string
  desc?: string
  checked: boolean
  onChange: (next: boolean) => void
}> = ({ title, desc, checked, onChange }) => (
  <div
    className="flex items-center justify-between gap-4 p-3 rounded-xl"
    style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
  >
    <div>
      <div className="text-[12.5px] font-medium" style={{ color: 'var(--text-primary)' }}>
        {title}
      </div>
      {desc && (
        <div className="text-[11px] mt-0.5" style={{ color: 'var(--text-tertiary)' }}>
          {desc}
        </div>
      )}
    </div>
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className="w-10 h-[22px] rounded-full p-0.5 transition-colors shrink-0 flex items-center"
      style={{
        background: checked ? 'var(--color-primary)' : 'color-mix(in srgb, var(--text-tertiary) 30%, transparent)',
        justifyContent: checked ? 'flex-end' : 'flex-start',
      }}
    >
      <span className="w-4 h-4 rounded-full bg-white shadow-sm block" />
    </button>
  </div>
)

const SettingsPanel: React.FC = () => {
  const settings = useClipboardStore((s) => s.settings)
  const updateSettings = useClipboardStore((s) => s.updateSettings)
  const hotkeyStatus = useClipboardStore((s) => s.hotkeyStatus)
  const applyHotkeyPreset = useClipboardStore((s) => s.applyHotkeyPreset)
  const storageHealth = useClipboardStore((s) => s.storageHealth)
  const refreshStorageHealth = useClipboardStore((s) => s.refreshStorageHealth)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const clearHistory = useClipboardStore((s) => s.clearHistory)
  const clearAllHistory = useClipboardStore((s) => s.clearAllHistory)
  const importHistory = useClipboardStore((s) => s.importHistory)
  const appVersion = useClipboardStore((s) => s.appVersion)
  const notify = useClipboardStore((s) => s.notify)

  const [section, setSection] = useState<Section>('general')
  const [newBlockedApp, setNewBlockedApp] = useState('')
  const [newIgnoredRegex, setNewIgnoredRegex] = useState('')
  const [confirmClearAll, setConfirmClearAll] = useState(false)

  const patch = (p: Partial<Settings>) => {
    void updateSettings(p).catch((err) => notify(`保存失败: ${String(err)}`, 'danger'))
  }

  const sections: Array<{ id: Section; label: string; icon: typeof Sliders }> = [
    { id: 'general', label: '常规与交互', icon: Sliders },
    { id: 'hotkeys', label: '全局快捷键', icon: Keyboard },
    { id: 'appearance', label: '外观与质感', icon: Palette },
    { id: 'privacy', label: '隐私与过滤', icon: Shield },
    { id: 'storage', label: '存储与数据', icon: Database },
  ]

  const handleExport = async () => {
    if (!isTauriRuntime()) return
    try {
      const json = await clipmasterAPI.exportBackupJson()
      const blob = new Blob([json], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = `clipmaster-backup-${new Date().toISOString().slice(0, 10)}.json`
      a.click()
      URL.revokeObjectURL(url)
      notify('文本元数据备份已导出（兼容旧版格式）', 'success')
    } catch (err) {
      notify(`导出失败: ${String(err)}`, 'danger')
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
        notify(`已合并导入 ${count} 条记录`, 'success')
      } catch (err) {
        notify(`导入失败: ${String(err)}`, 'danger')
      }
    }
    reader.readAsText(file)
    e.target.value = ''
  }

  const addBlockedApp = () => {
    const clean = newBlockedApp.trim()
    if (!clean) return
    patch({ blockedApplications: [...settings.blockedApplications, clean] })
    setNewBlockedApp('')
  }

  const addIgnoredRegex = () => {
    const clean = newIgnoredRegex.trim()
    if (!clean) return
    try {
      new RegExp(clean)
    } catch {
      notify('正则表达式语法无效', 'warning')
      return
    }
    patch({ ignoredPatterns: [...settings.ignoredPatterns, clean] })
    setNewIgnoredRegex('')
  }

  return (
    <div className="h-full flex min-h-0">
      {/* Left Settings Sub-nav */}
      <div
        className="w-44 shrink-0 p-3 space-y-1"
        style={{ borderRight: '1px solid var(--border-divider)' }}
      >
        {sections.map(({ id, label, icon: Icon }) => {
          const active = section === id
          return (
            <button
              key={id}
              type="button"
              onClick={() => setSection(id)}
              className="w-full flex items-center gap-2 px-2.5 py-2 rounded-xl text-[12px] font-medium transition-all"
              style={{
                background: active
                  ? 'color-mix(in srgb, var(--color-primary) 18%, transparent)'
                  : 'transparent',
                color: active ? 'var(--color-primary-light)' : 'var(--text-secondary)',
              }}
            >
              <Icon size={14} />
              <span>{label}</span>
            </button>
          )
        })}

        <div className="pt-4 px-2 text-[10.5px]" style={{ color: 'var(--text-tertiary)' }}>
          ClipMaster v{appVersion}
          <br />
          轻量原生桌面版
        </div>
      </div>

      {/* Right Settings Content */}
      <div className="flex-1 overflow-y-auto p-5 space-y-4">
        {section === 'general' && (
          <div className="space-y-3 max-w-xl">
            <h3 className="text-[15px] font-semibold">常规与交互</h3>
            <ToggleRow
              title="快速粘贴（自动回贴到原窗口）"
              desc="在快速粘贴模式按 Enter 或双击时，自动切回原应用并发送 Ctrl+V"
              checked={settings.quickPaste}
              onChange={(v) => patch({ quickPaste: v })}
            />
            <ToggleRow
              title="复制后自动隐藏窗口"
              desc="在资料库中复制条目后自动收起到系统托盘"
              checked={settings.hideAfterCopy}
              onChange={(v) => patch({ hideAfterCopy: v })}
            />
            <ToggleRow
              title="关闭窗口时最小化到系统托盘"
              desc="保持后台零轮询监听剪贴板变化"
              checked={settings.minimizeToTray}
              onChange={(v) => patch({ minimizeToTray: v })}
            />
            <ToggleRow
              title="记录剪贴板图片与截图"
              desc="自动压缩、加密落盘并生成 256px 缩略图"
              checked={settings.recordImages}
              onChange={(v) => patch({ recordImages: v })}
            />
            <ToggleRow
              title="开机自动启动"
              desc="开机后在后台静默运行并随时响应快捷键"
              checked={settings.autoStart}
              onChange={(v) => patch({ autoStart: v })}
            />
            <ToggleRow
              title="快速粘贴底部实时预览条"
              desc="选中长文本/代码/图片时在快速粘贴底部显示预览"
              checked={settings.showPreview}
              onChange={(v) => patch({ showPreview: v })}
            />
            <ToggleRow
              title="复制成功微音效"
              desc="复制时播放轻柔提示音"
              checked={settings.soundEnabled}
              onChange={(v) => patch({ soundEnabled: v })}
            />
          </div>
        )}

        {section === 'hotkeys' && (
          <div className="space-y-4 max-w-xl">
            <h3 className="text-[15px] font-semibold">全局快捷键</h3>

            {hotkeyStatus?.conflictMessage && (
              <div
                className="p-3 rounded-xl flex items-start gap-2.5 text-[12px]"
                style={{
                  background: 'color-mix(in srgb, var(--color-warning) 14%, var(--bg-surface))',
                  border: '1px solid color-mix(in srgb, var(--color-warning) 40%, transparent)',
                  color: 'var(--color-warning)',
                }}
              >
                <AlertTriangle size={16} className="shrink-0 mt-0.5" />
                <div>
                  <div className="font-semibold">快捷键冲突提示</div>
                  <div className="mt-0.5 opacity-90">{hotkeyStatus.conflictMessage}</div>
                </div>
              </div>
            )}

            <div className="grid grid-cols-2 gap-3">
              <button
                type="button"
                onClick={() => {
                  void applyHotkeyPreset('coexistence').then(() =>
                    notify('已切换为备用快捷键 (Alt+Shift+V)', 'success'),
                  )
                }}
                className="p-3.5 rounded-xl text-left transition-all"
                style={{
                  background: 'var(--bg-surface)',
                  border: hotkeyStatus?.isCoexistenceMode
                    ? '1.5px solid var(--color-primary)'
                    : '1px solid var(--border-card)',
                }}
              >
                <div className="text-[13px] font-semibold" style={{ color: 'var(--text-primary)' }}>
                  备用快捷键组合
                </div>
                <div className="text-[11px] font-mono mt-1" style={{ color: 'var(--color-primary-light)' }}>
                  Alt + Shift + V / F / Del
                </div>
                <div className="text-[11px] mt-1.5" style={{ color: 'var(--text-tertiary)' }}>
                  避免与系统或其他剪贴板工具快捷键冲突
                </div>
              </button>

              <button
                type="button"
                onClick={() => {
                  void applyHotkeyPreset('standard').then((st) => {
                    if (st?.conflictMessage) {
                      notify(`已切换，但检测到冲突：${st.conflictMessage}`, 'warning')
                    } else {
                      notify('已切换为标准快捷键 (Ctrl+Shift+V)', 'success')
                    }
                  })
                }}
                className="p-3.5 rounded-xl text-left transition-all"
                style={{
                  background: 'var(--bg-surface)',
                  border: !hotkeyStatus?.isCoexistenceMode
                    ? '1.5px solid var(--color-primary)'
                    : '1px solid var(--border-card)',
                }}
              >
                <div className="text-[13px] font-semibold" style={{ color: 'var(--text-primary)' }}>
                  标准快捷键组合
                </div>
                <div className="text-[11px] font-mono mt-1" style={{ color: 'var(--color-primary-light)' }}>
                  Ctrl + Shift + V / F / Del
                </div>
                <div className="text-[11px] mt-1.5" style={{ color: 'var(--text-tertiary)' }}>
                  经典剪贴板唤起与检索快捷组合
                </div>
              </button>
            </div>

            <div
              className="p-3.5 rounded-xl space-y-2.5 text-[12px]"
              style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
            >
              {[
                { label: '唤起快速粘贴', val: settings.hotkey, ok: hotkeyStatus?.hotkeyActive ?? true },
                { label: '打开并聚焦搜索', val: settings.searchHotkey, ok: hotkeyStatus?.searchHotkeyActive ?? true },
                { label: '清理未保护历史', val: settings.clearHotkey, ok: hotkeyStatus?.clearHotkeyActive ?? true },
              ].map((row) => (
                <div key={row.label} className="flex items-center justify-between">
                  <span style={{ color: 'var(--text-secondary)' }}>{row.label}</span>
                  <div className="flex items-center gap-2">
                    <span className="kbd-badge">{row.val.replace('CommandOrControl', 'Ctrl')}</span>
                    <span
                      className="text-[10.5px] font-medium"
                      style={{ color: row.ok ? 'var(--color-success)' : 'var(--color-warning)' }}
                    >
                      {row.ok ? '已生效' : '冲突'}
                    </span>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {section === 'appearance' && (
          <div className="space-y-4 max-w-xl">
            <h3 className="text-[15px] font-semibold">外观与桌面质感</h3>

            {/* 8 Themes Grid */}
            <div className="space-y-2">
              <div className="text-[12px] font-medium" style={{ color: 'var(--text-secondary)' }}>
                主题配色（8 套精调主题）
              </div>
              <div className="grid grid-cols-4 gap-2">
                {themeList.map((th) => {
                  const active = settings.theme === th.id
                  return (
                    <button
                      key={th.id}
                      type="button"
                      onClick={() => patch({ theme: th.id })}
                      className="p-2.5 rounded-xl text-left transition-all"
                      style={{
                        background: 'var(--bg-surface)',
                        border: active ? '1.5px solid var(--color-primary)' : '1px solid var(--border-card)',
                      }}
                    >
                      <div className="flex items-center gap-1 mb-1.5">
                        {th.swatches.map((hex, i) => (
                          <span
                            key={i}
                            className="w-3.5 h-3.5 rounded-full border border-white/15"
                            style={{ background: hex }}
                          />
                        ))}
                        {active && <Check size={12} className="ml-auto" style={{ color: 'var(--color-primary-light)' }} />}
                      </div>
                      <div className="text-[11.5px] font-medium truncate" style={{ color: 'var(--text-primary)' }}>
                        {th.nameZh}
                      </div>
                    </button>
                  )
                })}
              </div>
            </div>

            {/* 5 Accent Overrides */}
            <div className="space-y-2">
              <div className="text-[12px] font-medium" style={{ color: 'var(--text-secondary)' }}>
                独立强调色
              </div>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={() => patch({ accentColor: 'theme' })}
                  className={`pill-chip ${settings.accentColor === 'theme' ? 'active' : ''}`}
                >
                  跟随主题
                </button>
                {(Object.keys(accentPalettes) as Array<Exclude<AccentSetting, 'theme'>>).map((key) => {
                  const p = accentPalettes[key]
                  const active = settings.accentColor === key
                  return (
                    <button
                      key={key}
                      type="button"
                      onClick={() => patch({ accentColor: key })}
                      className="pill-chip"
                      style={{
                        borderColor: active ? p.primary : undefined,
                        background: active ? p.primary : undefined,
                        color: active ? '#fff' : undefined,
                      }}
                    >
                      <span className="w-2.5 h-2.5 rounded-full" style={{ background: active ? '#fff' : p.primary }} />
                      <span>{p.nameZh}</span>
                    </button>
                  )
                })}
              </div>
            </div>

            <ToggleRow
              title="Windows 11 云母 / 亚克力磨砂特效"
              desc="启用系统级窗口模糊质感（支持即时开关）"
              checked={settings.vibrancyEnabled}
              onChange={(v) => patch({ vibrancyEnabled: v })}
            />

            {/* Density & Sliders */}
            <div
              className="p-3.5 rounded-xl space-y-3"
              style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium">列表密度</span>
                <div className="flex gap-1.5">
                  {(['compact', 'normal', 'comfortable'] as const).map((d) => (
                    <button
                      key={d}
                      type="button"
                      onClick={() => patch({ listDensity: d })}
                      className={`pill-chip h-6 text-[11px] ${settings.listDensity === d ? 'active' : ''}`}
                    >
                      {d === 'compact' ? '紧凑' : d === 'normal' ? '标准' : '舒适'}
                    </button>
                  ))}
                </div>
              </div>

              <div className="flex items-center justify-between gap-4">
                <span className="text-[12px] font-medium">窗口透明度 ({Math.round(settings.opacity * 100)}%)</span>
                <input
                  type="range"
                  min={0.75}
                  max={1}
                  step={0.01}
                  value={settings.opacity}
                  onChange={(e) => patch({ opacity: Number(e.target.value) })}
                  className="w-40 accent-[var(--color-primary)]"
                />
              </div>

              <div className="flex items-center justify-between gap-4">
                <span className="text-[12px] font-medium">基础字号 ({settings.fontSize}px)</span>
                <input
                  type="range"
                  min={12}
                  max={17}
                  step={1}
                  value={settings.fontSize}
                  onChange={(e) => patch({ fontSize: Number(e.target.value) })}
                  className="w-40 accent-[var(--color-primary)]"
                />
              </div>
            </div>
          </div>
        )}

        {section === 'privacy' && (
          <div className="space-y-4 max-w-xl">
            <h3 className="text-[15px] font-semibold">本地隐私守护</h3>
            <ToggleRow
              title="自动跳过敏感内容"
              desc="在落盘前自动拦截密码、Token、私钥、银行卡号与身份证号"
              checked={settings.ignoreSensitive}
              onChange={(v) => patch({ ignoreSensitive: v })}
            />

            {settings.ignoreSensitive && (
              <div className="grid grid-cols-3 gap-2">
                {[
                  { key: 'credentials' as const, label: '凭据 / API Key' },
                  { key: 'paymentCards' as const, label: '银行卡 (Luhn)' },
                  { key: 'identityNumbers' as const, label: '身份证号校验' },
                ].map((rule) => (
                  <label
                    key={rule.key}
                    className="flex items-center gap-2 p-2.5 rounded-xl cursor-pointer text-[11.5px]"
                    style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
                  >
                    <input
                      type="checkbox"
                      checked={settings.sensitiveRules[rule.key]}
                      onChange={(e) =>
                        patch({
                          sensitiveRules: { ...settings.sensitiveRules, [rule.key]: e.target.checked },
                        })
                      }
                      className="accent-[var(--color-primary)]"
                    />
                    <span>{rule.label}</span>
                  </label>
                ))}
              </div>
            )}

            {/* Blocked Applications */}
            <div
              className="p-3.5 rounded-xl space-y-2.5"
              style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
            >
              <div className="text-[12.5px] font-medium">应用黑名单（阻止以下应用进入历史）</div>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={newBlockedApp}
                  onChange={(e) => setNewBlockedApp(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && addBlockedApp()}
                  placeholder="如：KeePass、1Password、Bitwarden"
                  className="flex-1 px-2.5 py-1.5 rounded-lg text-[12px] outline-none selectable-text"
                  style={{ background: 'var(--bg-input)', border: '1px solid var(--border-card)' }}
                />
                <button type="button" onClick={addBlockedApp} className="btn-secondary py-1.5">
                  <Plus size={13} />
                  <span>添加</span>
                </button>
              </div>
              <div className="flex flex-wrap gap-1.5">
                {settings.blockedApplications.map((app) => (
                  <span
                    key={app}
                    className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[11px]"
                    style={{ background: 'var(--bg-elevated)', color: 'var(--text-secondary)' }}
                  >
                    {app}
                    <button
                      type="button"
                      onClick={() =>
                        patch({ blockedApplications: settings.blockedApplications.filter((a) => a !== app) })
                      }
                    >
                      <X size={11} />
                    </button>
                  </span>
                ))}
              </div>
            </div>

            {/* Custom Ignored Regexes */}
            <div
              className="p-3.5 rounded-xl space-y-2.5"
              style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
            >
              <div className="text-[12.5px] font-medium">自定义忽略规则（正则表达式）</div>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={newIgnoredRegex}
                  onChange={(e) => setNewIgnoredRegex(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && addIgnoredRegex()}
                  placeholder="输入正则表达式，例如 ^INTERNAL_SECRET_"
                  className="flex-1 px-2.5 py-1.5 rounded-lg text-[12px] font-mono outline-none selectable-text"
                  style={{ background: 'var(--bg-input)', border: '1px solid var(--border-card)' }}
                />
                <button type="button" onClick={addIgnoredRegex} className="btn-secondary py-1.5">
                  <Plus size={13} />
                  <span>添加</span>
                </button>
              </div>
              <div className="space-y-1">
                {settings.ignoredPatterns.map((pat) => (
                  <div
                    key={pat}
                    className="flex items-center justify-between px-2.5 py-1 rounded-lg text-[11.5px] font-mono"
                    style={{ background: 'var(--bg-elevated)', color: 'var(--text-secondary)' }}
                  >
                    <span className="truncate">{pat}</span>
                    <button
                      type="button"
                      onClick={() => patch({ ignoredPatterns: settings.ignoredPatterns.filter((p) => p !== pat) })}
                      className="icon-action w-5 h-5"
                    >
                      <X size={11} />
                    </button>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

        {section === 'storage' && (
          <div className="space-y-4 max-w-xl">
            <h3 className="text-[15px] font-semibold">存储、备份与数据导入</h3>

            {/* Local Data Import Card */}
            <div
              className="p-4 rounded-2xl flex items-center justify-between gap-4"
              style={{
                background: 'color-mix(in srgb, var(--color-primary) 10%, var(--bg-surface))',
                border: '1px solid color-mix(in srgb, var(--color-primary) 34%, transparent)',
              }}
            >
              <div>
                <div className="text-[13px] font-semibold flex items-center gap-1.5" style={{ color: 'var(--color-primary-light)' }}>
                  <Sparkles size={14} />
                  <span>导入本地 ClipMaster 历史数据</span>
                </div>
                <p className="text-[11.5px] mt-1" style={{ color: 'var(--text-secondary)' }}>
                  {legacyInfo?.found
                    ? `发现 ${legacyInfo.totalItems} 条可导入记录与 ${legacyInfo.imageFilesCount} 张图片（只读导入，不影响原文件）`
                    : '未在本机发现其他可导入的 ClipMaster 数据目录'}
                </p>
              </div>
              <button
                type="button"
                disabled={!legacyInfo?.found}
                onClick={() => setLegacyWizardOpen(true)}
                className="btn-primary shrink-0 disabled:opacity-40 whitespace-nowrap"
              >
                <DownloadCloud size={14} />
                <span>打开导入向导</span>
              </button>
            </div>

            {/* Retention Settings */}
            <div
              className="p-3.5 rounded-xl space-y-3"
              style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium">最大历史条数 ({settings.maxHistory})</span>
                <input
                  type="range"
                  min={100}
                  max={5000}
                  step={100}
                  value={settings.maxHistory}
                  onChange={(e) => patch({ maxHistory: Number(e.target.value) })}
                  className="w-40 accent-[var(--color-primary)]"
                />
              </div>
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium">
                  自动清理周期 ({settings.autoDeleteDays === 0 ? '永不清理' : `${settings.autoDeleteDays} 天`})
                </span>
                <input
                  type="range"
                  min={0}
                  max={180}
                  step={5}
                  value={settings.autoDeleteDays}
                  onChange={(e) => patch({ autoDeleteDays: Number(e.target.value) })}
                  className="w-40 accent-[var(--color-primary)]"
                />
              </div>
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium">
                  验证码自动过期 ({settings.verificationCodeTtlMinutes === 0 ? '关闭' : `${settings.verificationCodeTtlMinutes} 分钟`})
                </span>
                <input
                  type="range"
                  min={0}
                  max={60}
                  step={5}
                  value={settings.verificationCodeTtlMinutes}
                  onChange={(e) => patch({ verificationCodeTtlMinutes: Number(e.target.value) })}
                  className="w-40 accent-[var(--color-primary)]"
                />
              </div>
            </div>

            {/* SQLite WAL Health & Backup */}
            {storageHealth && (
              <div
                className="p-3.5 rounded-xl space-y-2 text-[11.5px]"
                style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
              >
                <div className="flex items-center justify-between">
                  <span style={{ color: 'var(--text-secondary)' }}>独立加密数据库 (SQLite WAL + DPAPI)</span>
                  <span style={{ color: 'var(--color-success)' }} className="font-semibold">
                    {storageHealth.encryption === 'encrypted' ? 'AES-256-GCM 已加密' : '明文'}
                  </span>
                </div>
                <div className="font-mono text-[10.5px] break-all" style={{ color: 'var(--text-tertiary)' }}>
                  {storageHealth.dbPath}
                </div>
                <div className="flex items-center gap-4 pt-1" style={{ color: 'var(--text-secondary)' }}>
                  <span>数据库：{formatBytes(storageHealth.dbSizeBytes)}</span>
                  <span>
                    图片缓存：{storageHealth.imagesCount} 张 ({formatBytes(storageHealth.imagesSizeBytes)})
                  </span>
                </div>
              </div>
            )}

            {/* Export / Import / Cleanup */}
            <div className="flex flex-wrap items-center gap-2">
              <button type="button" onClick={() => void handleExport()} className="btn-secondary">
                <Download size={13.5} />
                <span>导出兼容 JSON 备份</span>
              </button>

              <label className="btn-secondary cursor-pointer">
                <Upload size={13.5} />
                <span>导入 JSON 备份</span>
                <input type="file" accept=".json" onChange={handleImportFile} className="hidden" />
              </label>

              <button
                type="button"
                onClick={() => {
                  if (!isTauriRuntime()) return
                  void clipmasterAPI.cleanupImageCache().then((res) => {
                    void refreshStorageHealth()
                    notify(`已清理 ${res.deleted} 个未引用图片（释放 ${formatBytes(res.bytes)}）`, 'success')
                  })
                }}
                className="btn-secondary"
              >
                <Sparkles size={13.5} />
                <span>清理孤立图片缓存</span>
              </button>
            </div>

            {/* Danger Zone */}
            <div
              className="p-3.5 rounded-xl flex flex-wrap items-center justify-between gap-2"
              style={{
                background: 'color-mix(in srgb, var(--color-danger) 8%, var(--bg-surface))',
                border: '1px solid color-mix(in srgb, var(--color-danger) 28%, transparent)',
              }}
            >
              <div className="text-[12px]" style={{ color: 'var(--text-secondary)' }}>
                清理操作仅影响当前应用历史数据，清空后无法恢复
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => {
                    void clearHistory().then(() => notify('已清理未置顶/未收藏记录', 'success'))
                  }}
                  className="btn-secondary text-[11.5px]"
                >
                  <Trash2 size={12.5} />
                  <span>清理普通历史</span>
                </button>
                {confirmClearAll ? (
                  <button
                    type="button"
                    onClick={() => {
                      void clearAllHistory().then(() => {
                        setConfirmClearAll(false)
                        notify('已清空全部剪贴板历史', 'warning')
                      })
                    }}
                    className="btn-primary text-[11.5px]"
                    style={{ background: 'var(--color-danger)' }}
                  >
                    确认清空全部？
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={() => setConfirmClearAll(true)}
                    className="btn-secondary text-[11.5px]"
                    style={{ color: 'var(--color-danger)' }}
                  >
                    清空全部
                  </button>
                )}
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  )
}

export default SettingsPanel
