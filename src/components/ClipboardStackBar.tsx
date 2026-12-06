import React from 'react'
import { ChevronLeft, ChevronRight, Layers, Play, Square, Trash2, Zap } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

const ClipboardStackBar: React.FC = () => {
  const stackIds = useClipboardStore((s) => s.stackIds)
  const pasteQueue = useClipboardStore((s) => s.pasteQueue)
  const history = useClipboardStore((s) => s.history)
  const copyNextStackItem = useClipboardStore((s) => s.copyNextStackItem)
  const clearStack = useClipboardStore((s) => s.clearStack)
  const startPasteQueue = useClipboardStore((s) => s.startPasteQueue)
  const advancePasteQueue = useClipboardStore((s) => s.advancePasteQueue)
  const stepBackPasteQueue = useClipboardStore((s) => s.stepBackPasteQueue)
  const stopPasteQueue = useClipboardStore((s) => s.stopPasteQueue)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()

  // Priority 1: Active Native Auto-Advance Paste Queue (backend-driven)
  if (pasteQueue.active && pasteQueue.total > 0) {
    const current = pasteQueue.entries[pasteQueue.currentIndex]
    const next = pasteQueue.entries[pasteQueue.currentIndex + 1]
    return (
      <div
        className="mx-3 mt-2 px-3 py-2 rounded-xl flex items-center justify-between gap-2 text-[11.5px] shrink-0 animate-fade-up"
        style={{
          background: 'color-mix(in srgb, var(--color-success) 13%, var(--bg-surface))',
          border: '1px solid color-mix(in srgb, var(--color-success) 38%, transparent)',
        }}
      >
        <div className="flex items-center gap-2 min-w-0">
          <span
            className="w-2 h-2 rounded-full pulse-dot shrink-0"
            style={{ background: 'var(--color-success)' }}
          />
          <span className="font-semibold shrink-0 flex items-center gap-1" style={{ color: 'var(--color-success)' }}>
            <Zap size={12} />
            <span>
              连填中 {pasteQueue.currentIndex + 1}/{pasteQueue.total}
            </span>
          </span>
          {pasteQueue.autoAdvance && (
            <span
              className="px-1.5 py-0.5 rounded text-[10px] font-medium shrink-0 hidden sm:inline"
              style={{
                background: 'color-mix(in srgb, var(--color-success) 20%, transparent)',
                color: 'var(--color-success)',
              }}
            >
              Ctrl+V 自动推进
            </span>
          )}
          <div className="min-w-0 truncate" style={{ color: 'var(--text-primary)' }}>
            当前：{current?.preview || ''}
            {next && (
              <span className="ml-2 opacity-65" style={{ color: 'var(--text-secondary)' }}>
                → 下条：{next.preview}
              </span>
            )}
          </div>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            disabled={pasteQueue.currentIndex === 0}
            onClick={() => void stepBackPasteQueue()}
            className="icon-action w-6 h-6 disabled:opacity-35"
            title="回到上一条"
          >
            <ChevronLeft size={13.5} />
          </button>
          <button
            type="button"
            onClick={() => void advancePasteQueue()}
            className="icon-action w-6 h-6"
            title="跳过当前，推入下一条"
          >
            <ChevronRight size={13.5} />
          </button>
          <button
            type="button"
            onClick={() => {
              void stopPasteQueue().then(() => notify('已停止连填队列', 'neutral'))
            }}
            className="btn-secondary py-1 px-2 text-[11px]"
            style={{ color: 'var(--color-danger)' }}
            title="停止连填并卸载键盘监听"
          >
            <Square size={10.5} />
            <span>停止</span>
          </button>
        </div>
      </div>
    )
  }

  // Priority 2: Legacy manual paste stack with 1-click upgrade to Auto-Advance mode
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
            void startPasteQueue(stackIds, true, false).then(() =>
              notify('已启动自动连填模式，切回表单直接连续按 Ctrl+V', 'success'),
            )
          }}
          className="btn-primary py-1 px-2.5 text-[11px]"
          title="启用原生 Ctrl+V 自动推进连填"
        >
          <Zap size={11} />
          <span>开启自动连填</span>
        </button>
        <button
          type="button"
          onClick={() => {
            void copyNextStackItem().then(() => notify('已复制队列下一条', 'success'))
          }}
          className="btn-secondary py-1 px-2 text-[11px]"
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
