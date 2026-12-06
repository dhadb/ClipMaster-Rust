import React from 'react'
import { Layers, Play, Trash2 } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

const ClipboardStackBar: React.FC = () => {
  const stackIds = useClipboardStore((s) => s.stackIds)
  const history = useClipboardStore((s) => s.history)
  const copyNextStackItem = useClipboardStore((s) => s.copyNextStackItem)
  const clearStack = useClipboardStore((s) => s.clearStack)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()

  if (stackIds.length === 0) return null

  const nextItem = history.find((i) => i.id === stackIds[0])

  return (
    <div
      className="mx-3 mt-2 px-3 py-1.5 rounded-xl flex items-center justify-between gap-2 text-[11.5px] shrink-0 animate-fade-up"
      style={{
        background: 'color-mix(in srgb, var(--color-primary) 12%, var(--bg-surface))',
        border: '1px solid color-mix(in srgb, var(--color-primary) 30%, transparent)',
      }}
    >
      <div className="flex items-center gap-2 min-w-0">
        <Layers size={13} style={{ color: 'var(--color-primary-light)' }} className="shrink-0" />
        <span className="font-semibold shrink-0" style={{ color: 'var(--color-primary-light)' }}>
          {t('stack.title')} ({stackIds.length})
        </span>
        {nextItem && (
          <span className="truncate" style={{ color: 'var(--text-secondary)' }}>
            下一条：{nextItem.content.replace(/\s+/g, ' ').slice(0, 48)}
          </span>
        )}
      </div>

      <div className="flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          onClick={() => {
            void copyNextStackItem().then(() => notify('已复制队列下一条', 'success'))
          }}
          className="btn-primary py-1 px-2.5 text-[11px]"
        >
          <Play size={11} />
          <span>{t('stack.next')}</span>
        </button>
        <button type="button" onClick={clearStack} className="icon-action" title={t('stack.clear')}>
          <Trash2 size={13} />
        </button>
      </div>
    </div>
  )
}

export default ClipboardStackBar
