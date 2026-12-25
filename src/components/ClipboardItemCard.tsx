import React, { memo, useCallback, useMemo, useRef } from 'react'
import {
  Check,
  CheckCircle2,
  Circle,
  Copy,
  Heart,
  ListPlus,
  Pin,
  PinOff,
  ShieldCheck,
  Trash2,
  Wand2,
} from 'lucide-react'
import { formatDistanceToNow } from 'date-fns'
import { enUS, zhCN } from 'date-fns/locale'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useNowTick } from '@/lib/useNowTick'
import {
  getHighlightIndexes,
  hasTemplateVariables,
  isVerificationCodeText,
  parseColorFormats,
} from '@/utils/search'
import { useI18n } from '@/i18n'
import type { ClipboardItem } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { cn } from '@/lib/cn'
import { extractDomain, typeMeta } from '@/lib/typeMeta'
import { Button } from '@/components/ui/button'
import { ActionTooltip } from '@/components/ui/tooltip'
import ImagePreview from './ImagePreview'

function renderHighlighted(text: string, query: string): React.ReactNode {
  if (!query.trim()) return text
  const indexes = new Set(getHighlightIndexes(text, query))
  if (indexes.size === 0) return text
  const parts: React.ReactNode[] = []
  let i = 0
  while (i < text.length) {
    const hi = indexes.has(i)
    let j = i + 1
    while (j < text.length && indexes.has(j) === hi) j++
    const slice = text.slice(i, j)
    parts.push(
      hi ? (
        <mark key={i} className="rounded-[2px] bg-warning/25 px-0.5 text-foreground">
          {slice}
        </mark>
      ) : (
        <React.Fragment key={i}>{slice}</React.Fragment>
      ),
    )
    i = j
  }
  return parts
}

interface Props {
  item: ClipboardItem
  index: number
  isSelected: boolean
  onSelect: (id: string) => void
  variant: 'quick' | 'library'
}

// Isolated so only this tiny leaf re-renders each minute, not the whole card.
const RelativeTime: React.FC<{ timestamp: number; language: string }> = ({
  timestamp,
  language,
}) => {
  const nowTick = useNowTick()
  const label = useMemo(
    () =>
      formatDistanceToNow(timestamp, {
        locale: language === 'zh-CN' ? zhCN : enUS,
        addSuffix: true,
      }),
    [timestamp, language, nowTick],
  )
  return <>{label}</>
}

const ClipboardItemCard: React.FC<Props> = memo(
  ({ item, index, isSelected, onSelect, variant }) => {
    const copyItem = useClipboardStore((s) => s.copyItem)
    const togglePin = useClipboardStore((s) => s.togglePin)
    const toggleFavorite = useClipboardStore((s) => s.toggleFavorite)
    const deleteItems = useClipboardStore((s) => s.deleteItems)
    const addToStack = useClipboardStore((s) => s.addToStack)
    // Precise per-card subscriptions: subscribing to whole arrays made every card
    // re-render whenever ANY item was selected/stacked/copied. These boolean
    // selectors only re-render the one card whose membership actually changed.
    const inStack = useClipboardStore((s) => s.stackIds.includes(item.id))
    const isCopied = useClipboardStore((s) => s.copiedId === item.id)
    const searchQuery = useClipboardStore((s) => s.searchQuery)
    const selectionMode = useClipboardStore((s) => s.selectionMode)
    const isChecked = useClipboardStore((s) => s.selectedIds.includes(item.id))
    const toggleSelection = useClipboardStore((s) => s.toggleSelection)
    const setSelectionMode = useClipboardStore((s) => s.setSelectionMode)
    const setQuickLookId = useClipboardStore((s) => s.setQuickLookId)
    const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
    const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
    const setImageRedactorItemId = useClipboardStore((s) => s.setImageRedactorItemId)
    const listDensity = useClipboardStore((s) => s.settings.listDensity)
    const copyOnSelect = useClipboardStore((s) => s.settings.copyOnSelect)
    const notify = useClipboardStore((s) => s.notify)
    const { t, typeLabel, language } = useI18n()
    const tx = useTx()

    const meta = typeMeta(item.type)
    // Derived values are memoized on the fields they actually depend on. Live
    // search re-renders every visible card, so this avoids re-running date-fns,
    // URL parsing and regex work on each keystroke when the item itself is static.
    const isOtp = useMemo(() => isVerificationCodeText(item.content), [item.content])
    const isTemplate = useMemo(
      () =>
        item.type !== 'image' && Boolean(item.hasTemplate ?? hasTemplateVariables(item.content)),
      [item.type, item.hasTemplate, item.content],
    )
    const colorInfo = useMemo(
      () => (item.type === 'color' ? parseColorFormats(item.content) : null),
      [item.type, item.content],
    )
    const domain = useMemo(
      () => (item.type === 'link' ? extractDomain(item.content) : null),
      [item.type, item.content],
    )

    const previewText = useMemo(
      () =>
        item.type === 'image'
          ? item.ocrText?.trim()
            ? item.ocrText.replace(/\s+/g, ' ').slice(0, 120)
            : t('item.imagePreview')
          : item.type === 'file-list' && item.files?.length
            ? item.files.map((f) => f.split(/[\\/]/).pop() || f).join(' · ')
            : item.content.replace(/\s+/g, ' ').slice(0, 140),
      [item.type, item.ocrText, item.files, item.content, t],
    )

    const dragStartRef = useRef<{ x: number; y: number } | null>(null)
    const dragFiredRef = useRef(false)

    const handlePointerDown = useCallback(
      (e: React.PointerEvent) => {
        if (e.button !== 0 || selectionMode) return
        const el = e.target as HTMLElement | null
        if (el?.closest('button, input, textarea, a')) return
        dragStartRef.current = { x: e.clientX, y: e.clientY }
        dragFiredRef.current = false
      },
      [selectionMode],
    )

    const handlePointerMove = useCallback(
      (e: React.PointerEvent) => {
        const start = dragStartRef.current
        if (!start || dragFiredRef.current) return
        if ((e.buttons & 1) === 0) {
          dragStartRef.current = null
          return
        }
        if (Math.hypot(e.clientX - start.x, e.clientY - start.y) >= 8) {
          dragFiredRef.current = true
          dragStartRef.current = null
          if (isTauriRuntime()) {
            void clipmasterAPI.startNativeDrag(item.id).catch(() => {})
          }
        }
      },
      [item.id],
    )

    const clearDrag = useCallback(() => {
      dragStartRef.current = null
    }, [])

    const handleClick = useCallback(
      (e: React.MouseEvent) => {
        if (selectionMode || e.ctrlKey || e.metaKey) {
          if (!selectionMode) setSelectionMode(true)
          toggleSelection(item.id)
          return
        }
        onSelect(item.id)
      },
      [item.id, onSelect, selectionMode, setSelectionMode, toggleSelection],
    )

    const handleDoubleClick = useCallback(
      (e: React.MouseEvent) => {
        e.stopPropagation()
        if (selectionMode) return
        if (variant === 'quick' || copyOnSelect) {
          void copyItem(item.id, {
            pasteAfterCopy: variant === 'quick',
            plainTextOnly: e.shiftKey,
          }).then((ok) => {
            if (ok && variant !== 'quick') notify(t('toast.copied'), 'success')
          })
        }
      },
      [copyItem, copyOnSelect, item.id, notify, selectionMode, t, variant],
    )

    const handleCopyBtn = useCallback(
      (e: React.MouseEvent) => {
        e.stopPropagation()
        void copyItem(item.id, { pasteAfterCopy: false, plainTextOnly: e.shiftKey }).then((ok) => {
          if (ok) notify(e.shiftKey ? t('toast.copiedPlain') : t('toast.copied'), 'success')
        })
      },
      [copyItem, item.id, notify, t],
    )

    const handleDelete = useCallback(
      (e: React.MouseEvent) => {
        e.stopPropagation()
        void deleteItems([item.id]).then((count) => {
          if (count > 0) notify(t('toast.deleted', { count }), 'success', 'undo-delete')
        })
      },
      [deleteItems, item.id, notify, t],
    )

    const paddingClass =
      listDensity === 'compact'
        ? 'py-1.5 px-2.5'
        : listDensity === 'comfortable'
          ? 'py-3 px-3'
          : 'py-2 px-3'

    const isMono = item.type === 'code' || item.type === 'json'

    return (
      <div
        role="option"
        aria-selected={isSelected}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={clearDrag}
        onPointerCancel={clearDrag}
        onPointerLeave={clearDrag}
        onClick={handleClick}
        onDoubleClick={handleDoubleClick}
        onContextMenu={(e) => {
          e.preventDefault()
          onSelect(item.id)
          setQuickLookId(item.id)
        }}
        className={cn(
          'group relative rounded-lg transition-colors cursor-default',
          paddingClass,
          isSelected ? 'bg-primary/[0.09] ring-1 ring-primary/25' : 'hover:bg-foreground/[0.04]',
          isChecked && 'bg-primary/[0.12] ring-1 ring-primary/45',
          isCopied && 'ring-1 ring-success/70',
        )}
      >
        {/* Subtle left indicator bar on selected row */}
        {isSelected && (
          <span className="absolute left-0 top-2 bottom-2 w-[2.5px] rounded-r-full bg-primary" />
        )}

        <div className="flex items-start gap-2.5">
          {/* Left Visual */}
          {selectionMode ? (
            <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center">
              {isChecked ? (
                <CheckCircle2 className="h-[18px] w-[18px] text-primary" strokeWidth={1.75} />
              ) : (
                <Circle className="h-[18px] w-[18px] text-muted-foreground/60" strokeWidth={1.5} />
              )}
            </div>
          ) : item.type === 'image' && item.imagePath ? (
            <div className="h-9 w-9 shrink-0 overflow-hidden rounded-md border border-border checkerboard-bg">
              <ImagePreview
                imagePath={item.imagePath}
                size="thumb"
                className="h-full w-full object-cover"
              />
            </div>
          ) : colorInfo ? (
            <div
              className="mt-0.5 h-8 w-8 shrink-0 rounded-md ring-1 ring-inset ring-white/20 shadow-sm"
              style={{ background: colorInfo.hex }}
              title={colorInfo.hex}
            />
          ) : (
            <div
              className="relative mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-md"
              style={{
                background: `color-mix(in srgb, ${meta.color} 13%, transparent)`,
                color: meta.color,
              }}
            >
              <meta.Icon className="h-4 w-4" strokeWidth={1.75} />
              {(item.pinned || item.favorited) && (
                <span className="absolute -right-0.5 -top-0.5 flex gap-0.5">
                  {item.pinned && (
                    <span className="h-2 w-2 rounded-full bg-primary ring-2 ring-background" />
                  )}
                  {item.favorited && (
                    <span className="h-2 w-2 rounded-full bg-favorite ring-2 ring-background" />
                  )}
                </span>
              )}
            </div>
          )}

          {/* Center Content */}
          <div className="flex-1 min-w-0">
            {item.title && (
              <div className="mb-0.5 truncate text-[12.5px] font-semibold text-foreground">
                {renderHighlighted(item.title, searchQuery)}
              </div>
            )}
            <div
              className={cn(
                'break-all',
                item.title ? 'text-muted-foreground' : 'text-foreground',
                listDensity === 'compact' ? 'line-clamp-1' : 'line-clamp-2',
                isMono ? 'font-mono text-[12px] leading-[1.45]' : 'text-[13px] leading-[1.42]',
              )}
            >
              {renderHighlighted(previewText, searchQuery)}
            </div>

            <div className="mt-1 flex items-center flex-nowrap gap-1.5 overflow-hidden whitespace-nowrap text-[11px] text-muted-foreground">
              <span className="font-medium shrink-0" style={{ color: meta.color }}>
                {isOtp ? t('item.verification') : typeLabel(item.type)}
              </span>

              {domain && (
                <>
                  <span className="opacity-40 shrink-0">·</span>
                  <span className="max-w-[130px] truncate text-foreground/75 shrink">{domain}</span>
                </>
              )}

              {item.files && item.files.length > 0 && (
                <>
                  <span className="opacity-40 shrink-0">·</span>
                  <span className="text-foreground/75 shrink-0">
                    {tx(`${item.files.length} 个文件`, `${item.files.length} files`)}
                  </span>
                </>
              )}

              {item.type === 'image' && item.ocrText?.trim() && (
                <span className="rounded bg-success/15 px-1.5 py-0.5 text-[10px] font-semibold text-success shrink-0">
                  OCR
                </span>
              )}

              {isTemplate && (
                <span className="rounded bg-primary/15 px-1.5 py-0.5 text-[10px] font-semibold text-primary shrink-0">
                  {tx('模板', 'TPL')}
                </span>
              )}

              {item.triggerKeyword && (
                <span className="rounded border border-primary/30 bg-primary/10 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-primary shrink-0">
                  {item.triggerKeyword}
                </span>
              )}

              {(item.html || item.hasHtml || item.rtf || item.hasRtf) && (
                <span className="rounded bg-primary/12 px-1.5 py-0.5 text-[10px] font-medium text-primary shrink-0">
                  {t('item.richBadge')}
                </span>
              )}

              {item.workspace && (
                <span className="max-w-[92px] truncate rounded bg-foreground/[0.05] px-1.5 py-0.5 text-[10.5px] text-muted-foreground shrink">
                  {item.workspace}
                </span>
              )}

              {item.tags?.slice(0, variant === 'quick' ? 1 : 2).map((tag) => (
                <span
                  key={tag}
                  className="max-w-[78px] truncate rounded bg-primary/10 px-1.5 py-0.5 text-[10.5px] text-primary shrink-0"
                >
                  #{tag}
                </span>
              ))}

              <span className="ml-auto shrink-0 tabular-nums text-muted-foreground/80 transition-opacity group-hover:opacity-0 group-focus-within:opacity-0">
                <RelativeTime timestamp={item.timestamp} language={language} />
              </span>

              {item.copyCount > 1 && (
                <span className="shrink-0 tabular-nums text-muted-foreground/60 transition-opacity group-hover:opacity-0 group-focus-within:opacity-0">
                  · {item.copyCount}×
                </span>
              )}
            </div>
          </div>

          {/* Quick Mode Shortcut Badge */}
          {variant === 'quick' && index < 9 && (
            <kbd
              className="kbd-key self-center shrink-0 transition-opacity group-hover:opacity-0"
              title={`Alt + ${index + 1}`}
            >
              {index + 1}
            </kbd>
          )}
        </div>

        {/* Hover Floating Command Pill */}
        <div className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 flex items-center gap-0.5 rounded-lg border border-border-strong bg-popover/95 p-0.5 opacity-0 shadow-lg backdrop-blur-xl transition-opacity duration-100 group-hover:pointer-events-auto group-hover:opacity-100 group-focus-within:pointer-events-auto group-focus-within:opacity-100">
          <ActionTooltip label={t('item.copy')} shortcut="↵">
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              onClick={handleCopyBtn}
              className={isCopied ? 'text-success' : undefined}
            >
              {isCopied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
            </Button>
          </ActionTooltip>

          <ActionTooltip label={tx('智能转换', 'Smart Actions')} shortcut="Tab">
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              onClick={(e) => {
                e.stopPropagation()
                setSmartActionItemId(item.id)
              }}
            >
              <Wand2 className="h-3.5 w-3.5 text-primary" />
            </Button>
          </ActionTooltip>

          <ActionTooltip
            label={
              item.type === 'image'
                ? tx('截图打码', 'Redact Image')
                : tx('脱敏复制', 'Redact & Copy')
            }
          >
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              onClick={(e) => {
                e.stopPropagation()
                if (item.type === 'image') setImageRedactorItemId(item.id)
                else setRedactorModalItemId(item.id)
              }}
            >
              <ShieldCheck className="h-3.5 w-3.5 text-success" />
            </Button>
          </ActionTooltip>

          <ActionTooltip label={item.pinned ? t('item.unpin') : t('item.pin')}>
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              onClick={(e) => {
                e.stopPropagation()
                void togglePin(item.id)
              }}
              className={item.pinned ? 'text-primary bg-primary/12' : undefined}
            >
              {item.pinned ? <PinOff className="h-3.5 w-3.5" /> : <Pin className="h-3.5 w-3.5" />}
            </Button>
          </ActionTooltip>

          <ActionTooltip label={item.favorited ? t('item.unfavorite') : t('item.favorite')}>
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              onClick={(e) => {
                e.stopPropagation()
                void toggleFavorite(item.id)
              }}
              className={item.favorited ? 'text-favorite' : undefined}
            >
              <Heart className="h-3.5 w-3.5" fill={item.favorited ? 'currentColor' : 'none'} />
            </Button>
          </ActionTooltip>

          {variant === 'library' && (
            <ActionTooltip label={inStack ? t('item.inStack') : t('item.addToStack')}>
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={(e) => {
                  e.stopPropagation()
                  addToStack(item.id)
                }}
                className={inStack ? 'text-primary bg-primary/12' : undefined}
              >
                <ListPlus className="h-3.5 w-3.5" />
              </Button>
            </ActionTooltip>
          )}

          <ActionTooltip label={t('item.delete')} shortcut="Del">
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              onClick={handleDelete}
              className="hover:bg-destructive/15 hover:text-destructive"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </Button>
          </ActionTooltip>
        </div>
      </div>
    )
  },
)

ClipboardItemCard.displayName = 'ClipboardItemCard'
export default ClipboardItemCard
