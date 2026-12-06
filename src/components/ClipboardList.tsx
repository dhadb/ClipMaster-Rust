import React, { useEffect, useMemo, useRef } from 'react'
import { Eye, Sparkles, Wand2 } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'
import ClipboardItemCard from './ClipboardItemCard'
import ImagePreview from './ImagePreview'
import type { ClipboardItem } from '../types/clipboard'

interface Props {
  variant: 'quick' | 'library'
}

type DateBucket = 'today' | 'yesterday' | 'week' | 'earlier'

function getDateBucket(ts: number): DateBucket {
  const now = new Date()
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
  const startOfYesterday = startOfToday - 24 * 60 * 60 * 1000
  const startOfWeek = startOfToday - 6 * 24 * 60 * 60 * 1000
  if (ts >= startOfToday) return 'today'
  if (ts >= startOfYesterday) return 'yesterday'
  if (ts >= startOfWeek) return 'week'
  return 'earlier'
}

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
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const smartActionItemId = useClipboardStore((s) => s.smartActionItemId)
  const redactorModalItemId = useClipboardStore((s) => s.redactorModalItemId)
  const showPreview = useClipboardStore((s) => s.settings.showPreview)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()

  const listRef = useRef<HTMLDivElement>(null)
  const itemRefs = useRef<Map<string, HTMLDivElement>>(new Map())

  // Auto-select first item when filtered list changes
  useEffect(() => {
    if (filteredHistory.length === 0) {
      setSelectedId(null)
    } else if (!selectedId || !filteredHistory.some((i) => i.id === selectedId)) {
      setSelectedId(filteredHistory[0].id)
    }
  }, [filteredHistory, selectedId, setSelectedId])

  // Listen to search-bar keyboard scroll events
  useEffect(() => {
    const onScrollIdx = (e: Event) => {
      const idx = (e as CustomEvent<number>).detail
      const targetItem = filteredHistory[idx]
      if (targetItem) {
        itemRefs.current.get(targetItem.id)?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
      }
    }
    window.addEventListener('clipmaster-scroll-index', onScrollIdx)
    return () => window.removeEventListener('clipmaster-scroll-index', onScrollIdx)
  }, [filteredHistory])

  // Global keyboard shortcuts when not typing in an editor
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null
      const isEditing =
        target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)

      // Alt+1..9 works even when cursor is inside search bar!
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

      if (isEditing || smartActionItemId || redactorModalItemId) return

      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'r' && selectedId) {
        e.preventDefault()
        setRedactorModalItemId(selectedId)
        return
      }
      if (e.key === 'Tab' && selectedId && !selectionMode) {
        e.preventDefault()
        setSmartActionItemId(selectedId)
        return
      }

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
    redactorModalItemId,
    selectAllFiltered,
    selectedId,
    selectionMode,
    setQuickLookId,
    setRedactorModalItemId,
    setSelectedId,
    setSelectionMode,
    setSmartActionItemId,
    smartActionItemId,
    t,
    variant,
  ])

  // Group items by date bucket (preserving pin/favorite priority in a dedicated top group when present)
  const grouped = useMemo(() => {
    const sections: Array<{ key: string; label: string; items: Array<{ item: ClipboardItem; globalIdx: number }> }> = []
    const visible = filteredHistory.slice(0, 300)
    let lastBucket: string | null = null

    visible.forEach((item, globalIdx) => {
      const bucket = item.pinned ? 'pinned' : getDateBucket(item.timestamp)
      if (bucket !== lastBucket) {
        const label =
          bucket === 'pinned'
            ? '置顶与高频'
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
  }, [filteredHistory, t])

  const selectedItem = useMemo(
    () => filteredHistory.find((i) => i.id === selectedId) ?? null,
    [filteredHistory, selectedId],
  )

  return (
    <div className="h-full flex flex-col min-h-0">
      <div ref={listRef} role="listbox" className="flex-1 overflow-y-auto px-3 py-2 space-y-3">
        {grouped.map((section) => (
          <div key={section.key} className="space-y-1.5">
            <div className="flex items-center gap-2 px-1">
              <span
                className="text-[10.5px] font-semibold uppercase tracking-wider"
                style={{ color: 'var(--text-tertiary)' }}
              >
                {section.label}
              </span>
              <span className="flex-1 h-px" style={{ background: 'var(--border-divider)' }} />
            </div>
            <div className="space-y-1.5">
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
                    onSelect={() => setSelectedId(item.id)}
                    variant={variant}
                  />
                </div>
              ))}
            </div>
          </div>
        ))}
      </div>

      {/* Quick Paste Mode: Compact Live Peek Bar at Bottom */}
      {variant === 'quick' && showPreview && selectedItem && (
        <div
          className="px-3 py-2 shrink-0 flex items-center gap-2.5"
          style={{
            background: 'var(--bg-surface)',
            borderTop: '1px solid var(--border-divider)',
          }}
        >
          {selectedItem.type === 'image' && selectedItem.imagePath ? (
            <ImagePreview imagePath={selectedItem.imagePath} size="thumb" className="w-10 h-10 shrink-0 object-cover" />
          ) : (
            <Sparkles size={14} className="shrink-0" style={{ color: 'var(--color-primary-light)' }} />
          )}
          <div className="flex-1 min-w-0">
            <p
              className="text-[11.5px] line-clamp-2 break-all font-mono"
              style={{ color: 'var(--text-secondary)' }}
            >
              {selectedItem.type === 'image'
                ? selectedItem.ocrText
                  ? `[OCR] ${selectedItem.ocrText.slice(0, 180)}`
                  : selectedItem.content
                : selectedItem.content.slice(0, 220)}
            </p>
          </div>
          <button
            type="button"
            onClick={() => setSmartActionItemId(selectedItem.id)}
            className="btn-secondary py-1 px-2 text-[11px] shrink-0"
            title="按 Tab 呼出微型转换管道"
          >
            <Wand2 size={12} />
            <span>Tab 转换</span>
          </button>
          <button
            type="button"
            onClick={() => setQuickLookId(selectedItem.id)}
            className="btn-secondary py-1 px-2 text-[11px] shrink-0"
            title="Space 速览详情"
          >
            <Eye size={12} />
            <span>速览</span>
          </button>
        </div>
      )}
    </div>
  )
}

export default ClipboardList
