import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { CornerDownLeft, Eye, Sparkles, Wand2 } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import type { ClipboardItem } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { useNowTick } from '@/lib/useNowTick'
import {
  buildVirtualLayout,
  computeScrollTopForRow,
  computeVisibleRange,
  estimateCardHeight,
  findActiveHeaderLabel,
  type VirtualSection,
} from '@/utils/virtualList'
import { Button } from '@/components/ui/button'
import ClipboardItemCard from './ClipboardItemCard'
import ImagePreview from './ImagePreview'

interface Props {
  variant: 'quick' | 'library'
}

const DAY_MS = 24 * 60 * 60 * 1000
const HEADER_HEIGHT = 28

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
  const listDensity = useClipboardStore((s) => s.settings.listDensity)
  const fontSize = useClipboardStore((s) => s.settings.fontSize)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()
  const tx = useTx()

  const listRef = useRef<HTMLDivElement>(null)
  const scrollTopRef = useRef(0)
  const [scrollTop, setScrollTop] = useState(0)
  const [viewportHeight, setViewportHeight] = useState(600)

  useEffect(() => {
    const el = listRef.current
    if (!el) return
    const syncHeight = () => {
      if (el.clientHeight > 0) setViewportHeight(el.clientHeight)
    }
    syncHeight()
    if (typeof ResizeObserver === 'undefined') return
    const ro = new ResizeObserver(syncHeight)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  useEffect(() => {
    if (filteredHistory.length === 0) {
      setSelectedId(null)
    } else if (!selectedId || !filteredHistory.some((i) => i.id === selectedId)) {
      setSelectedId(filteredHistory[0].id)
    }
  }, [filteredHistory, selectedId, setSelectedId])

  // Recompute grouping each minute so date buckets roll over at midnight.
  const nowTick = useNowTick()

  const grouped = useMemo<VirtualSection<ClipboardItem>[]>(() => {
    const sections: VirtualSection<ClipboardItem>[] = []
    let lastBucket: string | null = null

    const now = new Date(nowTick)
    const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
    const startOfYesterday = startOfToday - DAY_MS
    const startOfWeek = startOfToday - 6 * DAY_MS

    filteredHistory.forEach((item, globalIdx) => {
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

  const layout = useMemo(
    () =>
      buildVirtualLayout(
        grouped,
        (item) => estimateCardHeight(Boolean(item.title), listDensity, fontSize),
        HEADER_HEIGHT,
        2,
        8,
      ),
    [grouped, listDensity, fontSize],
  )

  // Clamp using the DOM scroll container's real scrollHeight (including py-2 padding)
  // and only when layout or viewport size changes so scrolling to bottom never bounces up.
  useEffect(() => {
    const el = listRef.current
    if (!el) return
    const maxScroll = Math.max(0, el.scrollHeight - el.clientHeight)
    if (scrollTopRef.current > maxScroll) {
      scrollTopRef.current = maxScroll
      el.scrollTop = maxScroll
      setScrollTop(maxScroll)
    }
  }, [layout.totalHeight, viewportHeight])

  const scrollToGlobalIndex = useCallback(
    (idx: number) => {
      const rowIdx = layout.itemRowIndexByGlobalIdx[idx]
      const row = rowIdx === undefined ? undefined : layout.rows[rowIdx]
      const el = listRef.current
      if (!row || !el) return
      const nextTop = computeScrollTopForRow(row, el.scrollTop, viewportHeight, HEADER_HEIGHT)
      if (nextTop !== el.scrollTop) {
        el.scrollTop = nextTop
        scrollTopRef.current = nextTop
        setScrollTop(nextTop)
      }
    },
    [layout, viewportHeight],
  )

  useEffect(() => {
    const onScrollIdx = (e: Event) => {
      const idx = (e as CustomEvent<number>).detail
      if (idx >= 0 && idx < filteredHistory.length) {
        scrollToGlobalIndex(idx)
      }
    }
    window.addEventListener('clipmaster-scroll-index', onScrollIdx)
    return () => window.removeEventListener('clipmaster-scroll-index', onScrollIdx)
  }, [filteredHistory.length, scrollToGlobalIndex])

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

      if (isEditing || (target instanceof Element && target.closest('[role="dialog"]'))) return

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
        setSelectedId(filteredHistory[next].id)
        scrollToGlobalIndex(next)
      } else if (e.key === 'ArrowUp') {
        e.preventDefault()
        const prev = idx > 0 ? idx - 1 : filteredHistory.length - 1
        setSelectedId(filteredHistory[prev].id)
        scrollToGlobalIndex(prev)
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
    scrollToGlobalIndex,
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

  const { startIndex, endIndex } = useMemo(
    () => computeVisibleRange(layout.rows, scrollTop, viewportHeight, 8),
    [layout.rows, scrollTop, viewportHeight],
  )
  const visibleRows = layout.rows.slice(startIndex, endIndex)
  const activeHeaderLabel = useMemo(
    () => findActiveHeaderLabel(layout.rows, scrollTop),
    [layout.rows, scrollTop],
  )

  const selectedItem = useMemo(
    () => filteredHistory.find((i) => i.id === selectedId) ?? null,
    [filteredHistory, selectedId],
  )

  return (
    <div className="h-full flex flex-col min-h-0">
      <div
        ref={listRef}
        role="listbox"
        onScroll={(e) => {
          const next = e.currentTarget.scrollTop
          scrollTopRef.current = next
          setScrollTop(next)
        }}
        className="relative flex-1 overflow-y-auto px-3 py-2"
      >
        {scrollTop > 4 && activeHeaderLabel && (
          <div className="sticky top-0 z-10 h-0 overflow-visible pointer-events-none">
            <div className="-mx-3 -mt-2 bg-background/90 px-[18px] py-1 backdrop-blur-md border-b border-border/40">
              <span className="text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground/85">
                {activeHeaderLabel}
              </span>
            </div>
          </div>
        )}

        <div className="relative w-full" style={{ height: layout.totalHeight }}>
          {visibleRows.map((row) =>
            row.kind === 'header' ? (
              <div
                key={row.key}
                className="absolute left-0 right-0 flex items-center px-1.5"
                style={{ top: row.top, height: row.height }}
              >
                <span className="text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground/85">
                  {row.label}
                </span>
              </div>
            ) : (
              <div
                key={row.key}
                className="absolute left-0 right-0 px-0.5 py-0.5"
                style={{ top: row.top, height: row.height }}
              >
                <ClipboardItemCard
                  item={row.item}
                  index={row.globalIdx}
                  isSelected={selectedId === row.item.id}
                  onSelect={setSelectedId}
                  variant={variant}
                />
              </div>
            ),
          )}
        </div>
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
