import React, { useEffect, useMemo, useRef } from 'react'
import { CornerDownLeft, Eye, Sparkles, Wand2 } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import type { ClipboardItem } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { useNowTick } from '@/lib/useNowTick'
import { Button } from '@/components/ui/button'
import ClipboardItemCard from './ClipboardItemCard'
import ImagePreview from './ImagePreview'

interface Props {
  variant: 'quick' | 'library'
}

const DAY_MS = 24 * 60 * 60 * 1000

const ClipboardList: React.FC<Props> = ({ variant }) => {
  const filteredHistory = useClipboardStore((s) => s.filteredHistory)
  const selectedId = useClipboardStore((s) => s.selectedId)
  const setSelectedId = useClipboardStore((s) => s.setSelectedId)
  const copyItem = useClipboardStore((s) => s.copyItem)
  const deleteItems = useClipboardStore((s) => s.deleteItems)
  const selectionMode = useClipboardStore((s) => s.selectionMode)
  const setSelectionMode = useClipboardStore((s) => s.setSelectionMode)
  const selectAllFiltered = useClipboardStore((s) => s.selectAllFiltered)
  const setQuickLookId = useClipboardStore((s) => s.setQuickLookId)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const showPreview = useClipboardStore((s) => s.settings.showPreview)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()
  const tx = useTx()

  const listRef = useRef<HTMLDivElement>(null)
  const itemRefs = useRef<Map<string, HTMLDivElement>>(new Map())

  useEffect(() => {
    if (filteredHistory.length === 0) {
      setSelectedId(null)
    } else if (!selectedId || !filteredHistory.some((i) => i.id === selectedId)) {
      setSelectedId(filteredHistory[0].id)
    }
  }, [filteredHistory, selectedId, setSelectedId])

  useEffect(() => {
    const onScrollIdx = (e: Event) => {
      const idx = (e as CustomEvent<number>).detail
      const targetItem = filteredHistory[idx]
      if (targetItem) {
        itemRefs.current
          .get(targetItem.id)
          ?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
      }
    }
    window.addEventListener('clipmaster-scroll-index', onScrollIdx)
    return () => window.removeEventListener('clipmaster-scroll-index', onScrollIdx)
  }, [filteredHistory])

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null
      const isEditing =
        target &&
        (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)

      if (e.altKey && /^[1-9]$/.test(e.key)) {
        e.preventDefault()
        const idx = parseInt(e.key, 10) - 1
        if (idx < filteredHistory.length) {
          void copyItem(filteredHistory[idx].id, {
            pasteAfterCopy: variant === 'quick',
            plainTextOnly: e.shiftKey,
          })
        }
        return
      }

      if (isEditing) return

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a' && selectionMode) {
        e.preventDefault()
        selectAllFiltered()
        return
      }
      if (e.key === 'Escape' && selectionMode) {
        e.preventDefault()
        setSelectionMode(false)
        return
      }
      if (filteredHistory.length === 0) return

      const idx = filteredHistory.findIndex((i) => i.id === selectedId)
      if (e.key === 'ArrowDown') {
        e.preventDefault()
        const next = idx < filteredHistory.length - 1 ? idx + 1 : 0
        const nextId = filteredHistory[next].id
        setSelectedId(nextId)
        itemRefs.current.get(nextId)?.scrollIntoView({ block: 'nearest' })
      } else if (e.key === 'ArrowUp') {
        e.preventDefault()
        const prev = idx > 0 ? idx - 1 : filteredHistory.length - 1
        const prevId = filteredHistory[prev].id
        setSelectedId(prevId)
        itemRefs.current.get(prevId)?.scrollIntoView({ block: 'nearest' })
      } else if (e.key === 'Enter' && selectedId && !selectionMode) {
        e.preventDefault()
        void copyItem(selectedId, {
          pasteAfterCopy: variant === 'quick',
          plainTextOnly: e.shiftKey,
        }).then((ok) => {
          if (ok && variant !== 'quick') {
            notify(e.shiftKey ? t('toast.copiedPlain') : t('toast.copied'), 'success')
          }
        })
      } else if (e.key === 'Tab' && selectedId && !selectionMode) {
        e.preventDefault()
        setSmartActionItemId(selectedId)
      } else if (e.key === ' ' && selectedId && !selectionMode) {
        e.preventDefault()
        setQuickLookId(selectedId)
      } else if (e.key === 'Delete' && selectedId && !selectionMode) {
        e.preventDefault()
        void deleteItems([selectedId]).then((count) => {
          if (count > 0) notify(t('toast.deleted', { count }), 'success', 'undo-delete')
        })
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [
    copyItem,
    deleteItems,
    filteredHistory,
    notify,
    selectAllFiltered,
    selectedId,
    selectionMode,
    setQuickLookId,
    setSelectedId,
    setSelectionMode,
    setSmartActionItemId,
    t,
    variant,
  ])

  // Recompute grouping each minute so date buckets roll over at midnight.
  const nowTick = useNowTick()

  const grouped = useMemo(() => {
    const sections: Array<{
      key: string
      label: string
      items: Array<{ item: ClipboardItem; globalIdx: number }>
    }> = []
    const visible = filteredHistory.slice(0, 300)
    let lastBucket: string | null = null

    // Compute the date boundaries once instead of allocating a fresh Date per
    // item on every recompute of the (hot) list grouping.
    const now = new Date()
    const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
    const startOfYesterday = startOfToday - DAY_MS
    const startOfWeek = startOfToday - 6 * DAY_MS

    visible.forEach((item, globalIdx) => {
      const bucket = item.pinned
        ? 'pinned'
        : item.timestamp >= startOfToday
          ? 'today'
          : item.timestamp >= startOfYesterday
            ? 'yesterday'
            : item.timestamp >= startOfWeek
              ? 'week'
              : 'earlier'
      if (bucket !== lastBucket) {
        const label =
          bucket === 'pinned'
            ? tx('置顶与高频', 'Pinned')
            : bucket === 'today'
              ? t('group.today')
              : bucket === 'yesterday'
                ? t('group.yesterday')
                : bucket === 'week'
                  ? t('group.week')
                  : t('group.earlier')
        sections.push({ key: `${bucket}-${globalIdx}`, label, items: [] })
        lastBucket = bucket
      }
      sections[sections.length - 1].items.push({ item, globalIdx })
    })
    return sections
  }, [filteredHistory, t, tx, nowTick])

  const selectedItem = useMemo(
    () => filteredHistory.find((i) => i.id === selectedId) ?? null,
    [filteredHistory, selectedId],
  )

  return (
    <div className="h-full flex flex-col min-h-0">
      <div ref={listRef} role="listbox" className="flex-1 overflow-y-auto px-3 py-2 space-y-3">
        {grouped.map((section) => (
          <div key={section.key} className="space-y-0.5">
            <div className="sticky top-0 z-10 -mx-1 bg-background/85 px-2.5 py-1 backdrop-blur-md">
              <span className="text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground/85">
                {section.label}
              </span>
            </div>

            <div className="space-y-0.5">
              {section.items.map(({ item, globalIdx }) => (
                <div
                  key={item.id}
                  ref={(el) => {
                    if (el) itemRefs.current.set(item.id, el)
                    else itemRefs.current.delete(item.id)
                  }}
                >
                  <ClipboardItemCard
                    item={item}
                    index={globalIdx}
                    isSelected={selectedId === item.id}
                    onSelect={setSelectedId}
                    variant={variant}
                  />
                </div>
              ))}
            </div>
          </div>
        ))}
      </div>

      {/* Quick Paste Live Peek + Raycast Action Bar */}
      {variant === 'quick' && selectedItem && (
        <div className="shrink-0 border-t border-border bg-surface/80 backdrop-blur-md">
          {showPreview && (
            <div className="flex items-center gap-2.5 border-b border-border/70 px-3.5 py-2">
              {selectedItem.type === 'image' && selectedItem.imagePath ? (
                <ImagePreview
                  imagePath={selectedItem.imagePath}
                  size="thumb"
                  className="h-9 w-9 shrink-0 object-cover"
                />
              ) : (
                <Sparkles className="h-3.5 w-3.5 shrink-0 text-primary" />
              )}
              <p className="flex-1 min-w-0 line-clamp-2 break-all font-mono text-[11.5px] text-muted-foreground">
                {selectedItem.type === 'image'
                  ? selectedItem.content
                  : selectedItem.content.slice(0, 220)}
              </p>
            </div>
          )}

          <div className="flex items-center justify-between gap-2 px-3 py-1.5 text-[11px] text-muted-foreground">
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => setSmartActionItemId(selectedItem.id)}
                className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 transition-colors hover:bg-foreground/[0.06] hover:text-foreground"
              >
                <Wand2 className="h-3 w-3 text-primary" />
                <span>{tx('转换', 'Actions')}</span>
                <kbd className="kbd-key">Tab</kbd>
              </button>
              <button
                type="button"
                onClick={() => setQuickLookId(selectedItem.id)}
                className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 transition-colors hover:bg-foreground/[0.06] hover:text-foreground"
              >
                <Eye className="h-3 w-3" />
                <span>{tx('速览', 'Look')}</span>
                <kbd className="kbd-key">Space</kbd>
              </button>
              <span className="hidden sm:inline-flex items-center gap-1">
                <span>{tx('纯文本', 'Plain')}</span>
                <kbd className="kbd-key">⇧↵</kbd>
              </span>
            </div>

            <Button
              type="button"
              variant="primary"
              size="xs"
              onClick={() => {
                void copyItem(selectedItem.id, { pasteAfterCopy: true })
              }}
            >
              <CornerDownLeft className="h-3 w-3" />
              <span>{t('item.paste')}</span>
            </Button>
          </div>
        </div>
      )}
    </div>
  )
}

export default ClipboardList
