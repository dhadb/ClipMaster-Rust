import React from 'react'
import { Clipboard, DownloadCloud, Plus, RotateCcw } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

const EmptyState: React.FC = () => {
  const historyLen = useClipboardStore((s) => s.history.length)
  const resetFilters = useClipboardStore((s) => s.resetFilters)
  const setQuickAddOpen = useClipboardStore((s) => s.setQuickAddOpen)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const { t } = useI18n()

  const isFiltered = historyLen > 0

  return (
    <div className="h-full flex flex-col items-center justify-center p-8 text-center animate-fade-up">
      <div
        className="w-16 h-16 rounded-2xl flex items-center justify-center mb-4"
        style={{
          background: 'color-mix(in srgb, var(--color-primary) 12%, var(--bg-surface))',
          border: '1px solid color-mix(in srgb, var(--color-primary) 26%, transparent)',
          color: 'var(--color-primary-light)',
        }}
      >
        <Clipboard size={28} strokeWidth={1.7} />
      </div>

      <h3 className="text-[15px] font-semibold" style={{ color: 'var(--text-primary)' }}>
        {isFiltered ? t('empty.filteredTitle') : t('empty.title')}
      </h3>
      <p className="text-[12px] mt-1.5 max-w-[290px] leading-relaxed" style={{ color: 'var(--text-tertiary)' }}>
        {isFiltered ? t('empty.filteredDesc') : t('empty.desc')}
      </p>

      <div className="flex flex-wrap items-center justify-center gap-2.5 mt-5">
        {isFiltered ? (
          <button type="button" onClick={resetFilters} className="btn-secondary">
            <RotateCcw size={13.5} />
            <span>{t('search.reset')}</span>
          </button>
        ) : (
          <>
            <button type="button" onClick={() => setQuickAddOpen(true)} className="btn-primary">
              <Plus size={14} />
              <span>{t('empty.createBtn')}</span>
            </button>
            {legacyInfo?.found && (
              <button
                type="button"
                onClick={() => setLegacyWizardOpen(true)}
                className="btn-secondary"
              >
                <DownloadCloud size={14} style={{ color: 'var(--color-primary-light)' }} />
                <span>{t('empty.importLegacyBtn')}</span>
              </button>
            )}
          </>
        )}
      </div>
    </div>
  )
}

export default EmptyState
