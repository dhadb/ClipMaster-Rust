import React from 'react'
import { DownloadCloud, X } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { shouldPromptLegacyImport } from '@/lib/legacy'
import { useI18n } from '@/i18n'
import { Button } from '@/components/ui/button'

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
