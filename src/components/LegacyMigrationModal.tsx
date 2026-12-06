import React, { useState } from 'react'
import { CheckCircle2, DownloadCloud, ShieldCheck, X, AlertCircle, Loader2 } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

export const LegacyMigrationBanner: React.FC = () => {
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const dismissed = useClipboardStore((s) => s.legacyBannerDismissed)
  const dismissLegacyBanner = useClipboardStore((s) => s.dismissLegacyBanner)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const { t } = useI18n()

  if (!legacyInfo?.found || legacyInfo.alreadyMigratedAt || dismissed || legacyInfo.totalItems === 0) {
    return null
  }

  return (
    <div
      className="mx-3 mt-2 px-3.5 py-2.5 rounded-xl flex items-center justify-between gap-3 animate-fade-up shrink-0"
      style={{
        background: 'linear-gradient(135deg, color-mix(in srgb, var(--color-primary) 16%, var(--bg-surface)), color-mix(in srgb, var(--color-primary) 6%, var(--bg-surface)))',
        border: '1px solid color-mix(in srgb, var(--color-primary) 38%, transparent)',
      }}
    >
      <div className="flex items-center gap-2.5 min-w-0">
        <div
          className="w-8 h-8 rounded-lg flex items-center justify-center shrink-0"
          style={{
            background: 'color-mix(in srgb, var(--color-primary) 22%, transparent)',
            color: 'var(--color-primary-light)',
          }}
        >
          <DownloadCloud size={16} />
        </div>
        <div className="min-w-0">
          <div className="text-[12.5px] font-semibold truncate" style={{ color: 'var(--text-primary)' }}>
            {t('legacy.bannerTitle')}
          </div>
          <div className="text-[11px] truncate" style={{ color: 'var(--text-secondary)' }}>
            {t('legacy.bannerDesc', {
              items: legacyInfo.totalItems,
              favorites: legacyInfo.favoriteItems,
              images: legacyInfo.imageFilesCount,
            })}
          </div>
        </div>
      </div>

      <div className="flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          onClick={() => setLegacyWizardOpen(true)}
          className="btn-primary py-1.5 px-3 text-[11.5px] whitespace-nowrap shrink-0"
        >
          {t('legacy.openWizard')}
        </button>
        <button type="button" onClick={dismissLegacyBanner} className="icon-action shrink-0">
          <X size={14} />
        </button>
      </div>
    </div>
  )
}

export const LegacyMigrationModal: React.FC = () => {
  const open = useClipboardStore((s) => s.legacyWizardOpen)
  const setOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const runLegacyMigration = useClipboardStore((s) => s.runLegacyMigration)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()

  const [importHistory, setImportHistory] = useState(true)
  const [importImages, setImportImages] = useState(true)
  const [importSettings, setImportSettings] = useState(true)
  const [running, setRunning] = useState(false)
  const [error, setError] = useState<string | null>(null)

  if (!open) return null

  const startMigration = async () => {
    setRunning(true)
    setError(null)
    try {
      const res = await runLegacyMigration({
        importHistory,
        importImages,
        importSettings,
      })
      if (res) {
        notify(
          t('legacy.done', {
            items: res.importedItems,
            images: res.importedImages,
          }),
          'success',
        )
      }
    } catch (err) {
      setError(String(err))
    } finally {
      setRunning(false)
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ background: 'rgba(0,0,0,0.55)', backdropFilter: 'blur(6px)' }}
      onMouseDown={(e) => e.target === e.currentTarget && !running && setOpen(false)}
    >
      <div
        className="w-full max-w-lg rounded-2xl p-5 space-y-4 animate-fade-up"
        style={{
          background: 'var(--bg-elevated)',
          border: '1px solid var(--border-card-hover)',
          boxShadow: 'var(--shadow-popover)',
        }}
      >
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <div
              className="w-9 h-9 rounded-xl flex items-center justify-center"
              style={{
                background: 'color-mix(in srgb, var(--color-primary) 18%, transparent)',
                color: 'var(--color-primary-light)',
              }}
            >
              <DownloadCloud size={18} />
            </div>
            <div>
              <h2 className="text-[15px] font-semibold" style={{ color: 'var(--text-primary)' }}>
                {t('legacy.wizardTitle')}
              </h2>
              <p className="text-[11px] font-mono truncate max-w-[320px]" style={{ color: 'var(--text-tertiary)' }}>
                {legacyInfo?.legacyDir}
              </p>
            </div>
          </div>
          <button type="button" disabled={running} onClick={() => setOpen(false)} className="icon-action">
            <X size={16} />
          </button>
        </div>

        {/* Zero-touch guarantee box */}
        <div
          className="p-3 rounded-xl flex items-start gap-2.5 text-[11.5px] leading-relaxed"
          style={{
            background: 'color-mix(in srgb, var(--color-success) 10%, var(--bg-surface))',
            border: '1px solid color-mix(in srgb, var(--color-success) 32%, transparent)',
            color: 'var(--text-secondary)',
          }}
        >
          <ShieldCheck size={16} className="shrink-0 mt-0.5" style={{ color: 'var(--color-success)' }} />
          <span>{t('legacy.safePromise')}</span>
        </div>

        {/* Detected Summary Stats */}
        {legacyInfo && (
          <div className="grid grid-cols-4 gap-2">
            {[
              { label: '历史条目', value: legacyInfo.totalItems },
              { label: '收藏条目', value: legacyInfo.favoriteItems },
              { label: '置顶条目', value: legacyInfo.pinnedItems },
              { label: '加密图片', value: legacyInfo.imageFilesCount },
            ].map((s) => (
              <div
                key={s.label}
                className="p-2.5 rounded-xl text-center"
                style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
              >
                <div className="text-[17px] font-bold tabular-nums" style={{ color: 'var(--text-primary)' }}>
                  {s.value}
                </div>
                <div className="text-[10.5px] mt-0.5" style={{ color: 'var(--text-tertiary)' }}>
                  {s.label}
                </div>
              </div>
            ))}
          </div>
        )}

        {/* Options */}
        <div className="space-y-2">
          {[
            { checked: importHistory, set: setImportHistory, label: t('legacy.optHistory') },
            { checked: importImages, set: setImportImages, label: t('legacy.optImages') },
            { checked: importSettings, set: setImportSettings, label: t('legacy.optSettings') },
          ].map((opt) => (
            <label
              key={opt.label}
              className="flex items-start gap-2.5 p-2.5 rounded-xl cursor-pointer text-[12px]"
              style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
            >
              <input
                type="checkbox"
                checked={opt.checked}
                disabled={running}
                onChange={(e) => opt.set(e.target.checked)}
                className="mt-0.5 accent-[var(--color-primary)]"
              />
              <span style={{ color: 'var(--text-primary)' }}>{opt.label}</span>
            </label>
          ))}
        </div>

        {legacyInfo?.alreadyMigratedAt && (
          <div className="flex items-center gap-1.5 text-[11px]" style={{ color: 'var(--color-success)' }}>
            <CheckCircle2 size={13} />
            <span>
              上次导入时间：{new Date(legacyInfo.alreadyMigratedAt).toLocaleString()}（再次导入会自动去重）
            </span>
          </div>
        )}

        {(error || legacyInfo?.error) && (
          <div
            className="p-2.5 rounded-xl flex items-start gap-2 text-[11.5px]"
            style={{
              background: 'color-mix(in srgb, var(--color-danger) 12%, transparent)',
              color: 'var(--color-danger)',
            }}
          >
            <AlertCircle size={15} className="shrink-0 mt-0.5" />
            <span>{error || legacyInfo?.error}</span>
          </div>
        )}

        <div className="flex items-center justify-end gap-2 pt-1">
          <button type="button" disabled={running} onClick={() => setOpen(false)} className="btn-secondary">
            取消
          </button>
          <button
            type="button"
            disabled={running || (!importHistory && !importSettings)}
            onClick={() => void startMigration()}
            className="btn-primary disabled:opacity-50"
          >
            {running ? <Loader2 size={14} className="animate-spin" /> : <DownloadCloud size={14} />}
            <span>{running ? t('legacy.importing') : t('legacy.startImport')}</span>
          </button>
        </div>
      </div>
    </div>
  )
}
