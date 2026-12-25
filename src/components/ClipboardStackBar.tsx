import React from 'react'
import { ChevronLeft, ChevronRight, Layers, Play, Square, Trash2, Zap } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'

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
  const tx = useTx()

  // Priority 1: Backend-driven Auto-Advance Paste Queue
  if (pasteQueue.active && pasteQueue.total > 0) {
    const current = pasteQueue.entries[pasteQueue.currentIndex]
    const next = pasteQueue.entries[pasteQueue.currentIndex + 1]
    return (
      <div className="mx-3.5 mt-2.5 flex items-center justify-between gap-2 rounded-lg border border-success/35 bg-success/[0.09] px-3 py-1.5 shrink-0 animate-in fade-in-0">
        <div className="flex items-center gap-2 min-w-0">
          <span className="h-2 w-2 rounded-full bg-success pulse-dot shrink-0" />
          <span className="inline-flex items-center gap-1 text-[12px] font-semibold text-success shrink-0">
            <Zap className="h-3 w-3" />
            <span>
              {tx('连填中', 'Queue')} {pasteQueue.currentIndex + 1}/{pasteQueue.total}
            </span>
          </span>
          {pasteQueue.autoAdvance && (
            <Badge variant="success" className="hidden sm:inline-flex text-[10px] shrink-0">
              {tx('Ctrl+V 自动推进', 'Ctrl+V Auto')}
            </Badge>
          )}
          <span className="truncate text-[11.5px] text-foreground">
            {tx('当前：', 'Now: ')}
            {current?.preview || ''}
            {next && <span className="ml-2 text-muted-foreground">→ {next.preview}</span>}
          </span>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            disabled={pasteQueue.currentIndex === 0}
            onClick={() => void stepBackPasteQueue()}
            title={tx('回到上一条', 'Previous')}
          >
            <ChevronLeft className="h-3.5 w-3.5" />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            onClick={() => void advancePasteQueue()}
            title={tx('跳过并推入下一条', 'Skip / Next')}
          >
            <ChevronRight className="h-3.5 w-3.5" />
          </Button>
          <Button
            type="button"
            variant="destructive"
            size="xs"
            onClick={() => {
              void stopPasteQueue().then(() =>
                notify(tx('已停止连填队列', 'Paste queue stopped'), 'neutral'),
              )
            }}
          >
            <Square className="h-2.5 w-2.5" />
            <span>{tx('停止', 'Stop')}</span>
          </Button>
        </div>
      </div>
    )
  }

  // Priority 2: Manual Paste Stack with 1-click upgrade to Auto-Advance
  if (stackIds.length === 0) return null

  const nextItem =
    history.find((i) => i.id === stackIds[0]) ??
    useClipboardStore.getState().vaultItems.find((i) => i.id === stackIds[0])

  return (
    <div className="mx-3.5 mt-2.5 flex items-center justify-between gap-3 rounded-lg border border-primary/25 bg-primary/[0.07] px-3 py-1.5 shrink-0 animate-in fade-in-0">
      <div className="flex items-center gap-2 min-w-0">
        <Layers className="h-3.5 w-3.5 text-primary shrink-0" />
        <span className="text-[12px] font-semibold text-primary shrink-0">
          {t('stack.title')} ({stackIds.length})
        </span>
        {nextItem && (
          <span className="truncate text-[11.5px] text-muted-foreground">
            {tx('下一条：', 'Next: ')}
            {nextItem.content.replace(/\s+/g, ' ').slice(0, 56)}
          </span>
        )}
      </div>

      <div className="flex items-center gap-1.5 shrink-0">
        <Button
          type="button"
          variant="primary"
          size="xs"
          onClick={() => {
            void startPasteQueue(stackIds, true, false).then(() =>
              notify(
                tx('已启动自动连填模式，切回表单直接连续按 Ctrl+V', 'Auto-advance queue started'),
                'success',
              ),
            )
          }}
        >
          <Zap className="h-3 w-3" />
          <span>{tx('开启自动连填', 'Auto-Fill')}</span>
        </Button>
        <Button
          type="button"
          variant="secondary"
          size="xs"
          onClick={() => {
            void copyNextStackItem().then(() =>
              notify(tx('已复制队列下一条', 'Copied next item from queue'), 'success'),
            )
          }}
        >
          <Play className="h-3 w-3" />
          <span>{t('stack.next')}</span>
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          onClick={clearStack}
          title={t('stack.clear')}
        >
          <Trash2 className="h-3.5 w-3.5" />
        </Button>
      </div>
    </div>
  )
}

export default ClipboardStackBar
