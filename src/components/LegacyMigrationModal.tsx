import React, { useState } from 'react'
import { AlertCircle, CheckCircle2, DownloadCloud, Loader2, ShieldCheck, X } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { shouldPromptLegacyImport } from '@/lib/legacy'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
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

export const LegacyMigrationBanner: React.FC = () => {
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const dismissed = useClipboardStore((s) => s.legacyBannerDismissed)
  const persistedDismissed = useClipboardStore((s) => s.settings.legacyBannerDismissed)
  const dismissLegacyBanner = useClipboardStore((s) => s.dismissLegacyBanner)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const { t } = useI18n()

  const show = shouldPromptLegacyImport(
    legacyInfo,
    { legacyBannerDismissed: persistedDismissed },
    dismissed,
  )
  if (!show || !legacyInfo) {
    return null
  }

  return (
    <div className="mx-3.5 mt-2.5 flex items-center justify-between gap-3 rounded-lg border border-primary/25 bg-primary/[0.07] px-3 py-2 shrink-0 animate-in fade-in-0">
      <div className="flex items-center gap-2.5 min-w-0">
        <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-primary/15 text-primary">
          <DownloadCloud className="h-4 w-4" />
        </span>
        <div className="min-w-0">
          <div className="truncate text-[12.5px] font-semibold text-foreground">
            {t('legacy.bannerTitle')}
          </div>
          <div className="truncate text-[11px] text-muted-foreground">
            {t('legacy.bannerDesc', {
              items: legacyInfo.totalItems,
              favorites: legacyInfo.favoriteItems,
              images: legacyInfo.imageFilesCount,
            })}
          </div>
        </div>
      </div>

      <div className="flex items-center gap-1.5 shrink-0">
        <Button type="button" variant="primary" size="xs" onClick={() => setLegacyWizardOpen(true)}>
          {t('legacy.openWizard')}
        </Button>
        <Button type="button" variant="ghost" size="icon-xs" onClick={dismissLegacyBanner}>
          <X className="h-3.5 w-3.5" />
        </Button>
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
  const tx = useTx()

  const [importHistory, setImportHistory] = useState(true)
  const [importImages, setImportImages] = useState(true)
  const [importSettings, setImportSettings] = useState(true)
  const [running, setRunning] = useState(false)
  const [error, setError] = useState<string | null>(null)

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
    <Dialog open={open} onOpenChange={(next) => !running && setOpen(next)}>
      <DialogContent className="max-w-[520px] p-0 overflow-hidden">
        <DialogHeader>
          <div className="flex items-center gap-2.5 pr-8">
            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-primary/15 text-primary">
              <DownloadCloud className="h-4 w-4" />
            </span>
            <div className="min-w-0">
              <DialogTitle>{t('legacy.wizardTitle')}</DialogTitle>
              {legacyInfo?.legacyDir && (
                <DialogDescription className="font-mono text-[11px] truncate">
                  {legacyInfo.legacyDir}
                </DialogDescription>
              )}
            </div>
          </div>
        </DialogHeader>

        <div className="space-y-4 p-5">
          <div className="flex items-start gap-2.5 rounded-lg border border-success/25 bg-success/10 p-3 text-[12px] leading-relaxed text-foreground/90">
            <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-success" />
            <span>{t('legacy.safePromise')}</span>
          </div>

          {legacyInfo && (
            <div className="grid grid-cols-4 divide-x divide-border rounded-lg border border-border bg-foreground/[0.02] py-2.5 text-center">
              {[
                { label: tx('历史条目', 'Items'), value: legacyInfo.totalItems },
                { label: tx('收藏条目', 'Favorites'), value: legacyInfo.favoriteItems },
                { label: tx('置顶条目', 'Pinned'), value: legacyInfo.pinnedItems },
                { label: tx('加密图片', 'Images'), value: legacyInfo.imageFilesCount },
              ].map((s) => (
                <div key={s.label} className="px-2">
                  <div className="text-[16px] font-bold tabular-nums text-foreground">
                    {s.value}
                  </div>
                  <div className="text-[11px] text-muted-foreground">{s.label}</div>
                </div>
              ))}
            </div>
          )}

          <div className="space-y-2.5">
            {[
              { checked: importHistory, set: setImportHistory, label: t('legacy.optHistory') },
              { checked: importImages, set: setImportImages, label: t('legacy.optImages') },
              { checked: importSettings, set: setImportSettings, label: t('legacy.optSettings') },
            ].map((opt) => (
              <label
                key={opt.label}
                className="flex cursor-pointer items-start gap-2.5 text-[12.5px] text-foreground"
              >
                <Checkbox
                  checked={opt.checked}
                  disabled={running}
                  onCheckedChange={(v) => opt.set(Boolean(v))}
                  className="mt-0.5"
                />
                <span className="leading-snug">{opt.label}</span>
              </label>
            ))}
          </div>

          {legacyInfo?.alreadyMigratedAt && (
            <div className="flex items-center gap-1.5 text-[11.5px] text-success">
              <CheckCircle2 className="h-3.5 w-3.5" />
              <span>
                {tx('上次导入时间：', 'Last imported: ')}
                {new Date(legacyInfo.alreadyMigratedAt).toLocaleString()}
                {tx('（再次导入会自动去重）', ' (re-importing deduplicates automatically)')}
              </span>
            </div>
          )}

          {(error || legacyInfo?.error) && (
            <div className="flex items-start gap-2 rounded-lg border border-destructive/30 bg-destructive/10 p-3 text-[12px] text-destructive">
              <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
              <span>{error || legacyInfo?.error}</span>
            </div>
          )}
        </div>

        <DialogFooter>
          <Button type="button" variant="ghost" disabled={running} onClick={() => setOpen(false)}>
            {tx('取消', 'Cancel')}
          </Button>
          <Button
            type="button"
            variant="primary"
            disabled={running || (!importHistory && !importSettings)}
            onClick={() => void startMigration()}
          >
            {running ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <DownloadCloud className="h-3.5 w-3.5" />
            )}
            <span>{running ? t('legacy.importing') : t('legacy.startImport')}</span>
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
