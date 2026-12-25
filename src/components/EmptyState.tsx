import React from 'react'
import { Clipboard, DownloadCloud, Plus, RotateCcw } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import { Button } from '@/components/ui/button'

const EmptyState: React.FC = () => {
  const historyLen = useClipboardStore((s) => s.history.length)
  const resetFilters = useClipboardStore((s) => s.resetFilters)
  const setQuickAddOpen = useClipboardStore((s) => s.setQuickAddOpen)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const { t } = useI18n()

  const isFiltered = historyLen > 0

  return (
    <div className="h-full flex flex-col items-center justify-center p-8 text-center animate-in fade-in-0 duration-200">
      <div className="mb-4 flex h-12 w-12 items-center justify-center rounded-xl border border-border bg-surface text-primary">
        <Clipboard className="h-5 w-5" strokeWidth={1.6} />
      </div>

      <h3 className="text-[14px] font-semibold text-foreground">
        {isFiltered ? t('empty.filteredTitle') : t('empty.title')}
      </h3>
      <p className="mt-1.5 max-w-[300px] text-[12px] leading-relaxed text-muted-foreground">
        {isFiltered ? t('empty.filteredDesc') : t('empty.desc')}
      </p>

      <div className="mt-5 flex flex-wrap items-center justify-center gap-2">
        {isFiltered ? (
          <Button type="button" variant="outline" size="sm" onClick={resetFilters}>
            <RotateCcw className="h-3.5 w-3.5" />
            <span>{t('search.reset')}</span>
          </Button>
        ) : (
          <>
            <Button type="button" variant="primary" size="sm" onClick={() => setQuickAddOpen(true)}>
              <Plus className="h-3.5 w-3.5" />
              <span>{t('empty.createBtn')}</span>
            </Button>
            {legacyInfo?.found && (
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => setLegacyWizardOpen(true)}
              >
                <DownloadCloud className="h-3.5 w-3.5 text-primary" />
                <span>{t('empty.importLegacyBtn')}</span>
              </Button>
            )}
          </>
        )}
      </div>
    </div>
  )
}

export default EmptyState
