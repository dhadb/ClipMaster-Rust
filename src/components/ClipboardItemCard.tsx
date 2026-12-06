import React, { memo, useCallback } from 'react'
import {
  Check,
  CheckCircle2,
  Circle,
  Code2,
  Copy,
  ExternalLink,
  FileImage,
  FileText,
  FolderOpen,
  Hash,
  Heart,
  Braces,
  ListPlus,
  Mail,
  MapPin,
  Palette,
  Phone,
  Pin,
  PinOff,
  ScanText,
  ShieldCheck,
  Trash2,
  Type,
  Wand2,
} from 'lucide-react'
import type { LucideIcon } from 'lucide-react'
import { formatDistanceToNow } from 'date-fns'
import { enUS, zhCN } from 'date-fns/locale'
import { useClipboardStore } from '../store/clipboardStore'
import {
  getHighlightIndexes,
  hasTemplateVariables,
  isVerificationCodeText,
  parseColorFormats,
} from '../utils/search'
import { useI18n } from '../i18n'
import ImagePreview from './ImagePreview'
import type { ClipboardItem, ClipboardType } from '../types/clipboard'

const TYPE_META: Record<ClipboardType, { Icon: LucideIcon; colorVar: string }> = {
  text: { Icon: Type, colorVar: 'var(--type-text)' },
  link: { Icon: ExternalLink, colorVar: 'var(--type-link)' },
  email: { Icon: Mail, colorVar: 'var(--type-email)' },
  color: { Icon: Palette, colorVar: 'var(--type-color)' },
  number: { Icon: Hash, colorVar: 'var(--type-number)' },
  code: { Icon: Code2, colorVar: 'var(--type-code)' },
  json: { Icon: Braces, colorVar: 'var(--type-json)' },
  markdown: { Icon: FileText, colorVar: 'var(--type-markdown)' },
  'long-text': { Icon: FileText, colorVar: 'var(--type-long-text)' },
  'file-path': { Icon: MapPin, colorVar: 'var(--type-file)' },
  'file-list': { Icon: FolderOpen, colorVar: 'var(--type-file)' },
  phone: { Icon: Phone, colorVar: 'var(--type-number)' },
  image: { Icon: FileImage, colorVar: 'var(--type-image)' },
}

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
        <mark
          key={i}
          className="rounded px-0.5"
          style={{
            background: 'color-mix(in srgb, var(--color-warning) 35%, transparent)',
            color: 'var(--text-primary)',
          }}
        >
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

function extractDomain(url: string): string | null {
  try {
    return new URL(url.trim()).hostname.replace(/^www\./, '')
  } catch {
    return null
  }
}

interface Props {
  item: ClipboardItem
  index: number
  isSelected: boolean
  onSelect: () => void
  variant: 'quick' | 'library'
}

const ClipboardItemCard: React.FC<Props> = memo(({ item, index, isSelected, onSelect, variant }) => {
  const copyItem = useClipboardStore((s) => s.copyItem)
  const copyRawText = useClipboardStore((s) => s.copyRawText)
  const runOcrForItem = useClipboardStore((s) => s.runOcrForItem)
  const togglePin = useClipboardStore((s) => s.togglePin)
  const toggleFavorite = useClipboardStore((s) => s.toggleFavorite)
  const deleteItems = useClipboardStore((s) => s.deleteItems)
  const addToStack = useClipboardStore((s) => s.addToStack)
  const stackIds = useClipboardStore((s) => s.stackIds)
  const copiedId = useClipboardStore((s) => s.copiedId)
  const searchQuery = useClipboardStore((s) => s.searchQuery)
  const selectionMode = useClipboardStore((s) => s.selectionMode)
  const selectedIds = useClipboardStore((s) => s.selectedIds)
  const toggleSelection = useClipboardStore((s) => s.toggleSelection)
  const setSelectionMode = useClipboardStore((s) => s.setSelectionMode)
  const setQuickLookId = useClipboardStore((s) => s.setQuickLookId)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const listDensity = useClipboardStore((s) => s.settings.listDensity)
  const copyOnSelect = useClipboardStore((s) => s.settings.copyOnSelect)
  const notify = useClipboardStore((s) => s.notify)
  const { t, typeLabel, language } = useI18n()

  const meta = TYPE_META[item.type] || TYPE_META.text
  const isCopied = copiedId === item.id
  const isChecked = selectedIds.includes(item.id)
  const inStack = stackIds.includes(item.id)
  const isOtp = isVerificationCodeText(item.content)
  const isTemplate = item.type !== 'image' && hasTemplateVariables(item.content)
  const hasOcr = item.type === 'image' && Boolean(item.ocrText?.trim())
  const colorInfo = item.type === 'color' ? parseColorFormats(item.content) : null
  const domain = item.type === 'link' ? extractDomain(item.content) : null
  const timeAgo = formatDistanceToNow(item.timestamp, {
    locale: language === 'zh-CN' ? zhCN : enUS,
    addSuffix: true,
  })

  const previewText =
    item.type === 'image'
      ? hasOcr
        ? item.ocrText!.replace(/\s+/g, ' ').slice(0, 140)
        : t('item.imagePreview')
      : item.type === 'file-list' && item.files?.length
        ? item.files.map((f) => f.split(/[\\/]/).pop() || f).join(' · ')
        : item.content.replace(/\s+/g, ' ').slice(0, 140)

  const handleCopyOcrText = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation()
      if (item.ocrText?.trim()) {
        void copyRawText(item.ocrText).then((ok) => ok && notify('已一键复制图中文字', 'success'))
      } else {
        notify('正在离线识别图中文字...', 'neutral')
        void runOcrForItem(item.id)
          .then((text) => {
            if (text.trim()) {
              void copyRawText(text).then((ok) => ok && notify('识别完成，已复制图中文字', 'success'))
            } else {
              notify('未在图片中检测到可读文字', 'warning')
            }
          })
          .catch((err) => notify(`OCR 识别失败: ${String(err)}`, 'danger'))
      }
    },
    [copyRawText, item.id, item.ocrText, notify, runOcrForItem],
  )

  const handleClick = useCallback(
    (e: React.MouseEvent) => {
      if (selectionMode || e.ctrlKey || e.metaKey) {
        if (!selectionMode) setSelectionMode(true)
        toggleSelection(item.id)
        return
      }
      onSelect()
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
    listDensity === 'compact' ? 'py-1.5 px-2.5' : listDensity === 'comfortable' ? 'py-3 px-3' : 'py-2.5 px-3'

  return (
    <div
      role="option"
      aria-selected={isSelected}
      onClick={handleClick}
      onDoubleClick={handleDoubleClick}
      onContextMenu={(e) => {
        e.preventDefault()
        onSelect()
        setQuickLookId(item.id)
      }}
      className={`clip-card group cursor-pointer ${paddingClass} ${isSelected ? 'selected' : ''} ${isCopied ? 'just-copied' : ''}`}
    >
      {/* Left colored type indicator bar */}
      <span
        className="absolute left-0 top-2.5 bottom-2.5 w-[3px] rounded-r-full transition-opacity"
        style={{
          background: colorInfo ? colorInfo.hex : meta.colorVar,
          opacity: isSelected ? 1 : 0.65,
        }}
      />

      <div className="flex items-start gap-2.5 pl-1">
        {/* Left Visual Badge / Thumbnail / Color Swatch / Checkbox */}
        {selectionMode ? (
          <div
            className="w-8 h-8 rounded-lg flex items-center justify-center shrink-0 mt-0.5"
            style={{
              background: isChecked
                ? 'color-mix(in srgb, var(--color-primary) 18%, transparent)'
                : 'var(--bg-surface)',
              color: isChecked ? 'var(--color-primary-light)' : 'var(--text-ghost)',
            }}
          >
            {isChecked ? <CheckCircle2 size={16} /> : <Circle size={16} />}
          </div>
        ) : item.type === 'image' && item.imagePath ? (
          <div className="relative w-10 h-10 rounded-lg overflow-hidden shrink-0 border" style={{ borderColor: 'var(--border-card)' }}>
            <ImagePreview imagePath={item.imagePath} size="thumb" className="w-full h-full object-cover" />
          </div>
        ) : colorInfo ? (
          <div
            className="w-8 h-8 rounded-lg shrink-0 mt-0.5 shadow-inner"
            style={{
              background: colorInfo.hex,
              border: '2px solid rgba(255,255,255,0.22)',
            }}
            title={colorInfo.hex}
          />
        ) : (
          <div
            className="relative w-8 h-8 rounded-lg flex items-center justify-center shrink-0 mt-0.5"
            style={{
              background: `color-mix(in srgb, ${meta.colorVar} 13%, transparent)`,
              color: meta.colorVar,
            }}
          >
            <meta.Icon size={15} strokeWidth={2} />
            {item.pinned && (
              <span
                className="absolute -top-1 -right-1 w-3.5 h-3.5 rounded-full flex items-center justify-center"
                style={{ background: 'var(--color-warning)', color: '#fff' }}
              >
                <Pin size={8} strokeWidth={3} />
              </span>
            )}
            {item.favorited && (
              <span
                className="absolute -bottom-1 -right-1 w-3.5 h-3.5 rounded-full flex items-center justify-center"
                style={{ background: 'var(--color-favorite)', color: '#fff' }}
              >
                <Heart size={8} fill="#fff" />
              </span>
            )}
          </div>
        )}

        {/* Center Content */}
        <div className="flex-1 min-w-0">
          <div
            className={`text-[13px] leading-snug break-all ${
              listDensity === 'compact' ? 'line-clamp-1' : 'line-clamp-2'
            } ${item.type === 'code' || item.type === 'json' ? 'font-mono text-[12px]' : ''}`}
            style={{ color: 'var(--text-primary)' }}
          >
            {renderHighlighted(previewText, searchQuery)}
          </div>

          {/* Metadata Row — single crisp line with zero wrapping */}
          <div
            className="flex items-center flex-nowrap gap-1.5 mt-1.5 text-[10.5px] overflow-hidden whitespace-nowrap"
            style={{ color: 'var(--text-tertiary)' }}
          >
            <span
              className="px-1.5 py-0.5 rounded font-medium shrink-0"
              style={{
                background: `color-mix(in srgb, ${meta.colorVar} 14%, transparent)`,
                color: meta.colorVar,
              }}
            >
              {isOtp ? t('item.verification') : typeLabel(item.type)}
            </span>

            {domain && (
              <span className="truncate max-w-[120px] shrink" style={{ color: 'var(--type-link)' }}>
                {domain}
              </span>
            )}

            {item.files && item.files.length > 0 && (
              <span className="font-medium shrink-0">{item.files.length} 个文件</span>
            )}

            {hasOcr && (
              <span
                className="px-1.5 py-0.5 rounded font-semibold shrink-0"
                style={{
                  background: 'color-mix(in srgb, var(--color-success) 16%, transparent)',
                  color: 'var(--color-success)',
                }}
              >
                OCR
              </span>
            )}

            {isTemplate && (
              <span
                className="px-1.5 py-0.5 rounded font-semibold shrink-0"
                style={{
                  background: 'color-mix(in srgb, var(--color-warning) 18%, transparent)',
                  color: 'var(--color-warning)',
                }}
              >
                动态模板
              </span>
            )}

            {(item.html || item.rtf) && (
              <span
                className="px-1.5 py-0.5 rounded shrink-0"
                style={{
                  background: 'color-mix(in srgb, var(--color-primary) 12%, transparent)',
                  color: 'var(--color-primary-light)',
                }}
              >
                {t('item.richBadge')}
              </span>
            )}

            {item.workspace && (
              <span
                className="px-1.5 py-0.5 rounded truncate max-w-[90px] shrink"
                style={{ background: 'var(--bg-elevated)', color: 'var(--text-secondary)' }}
              >
                {item.workspace}
              </span>
            )}

            {item.tags?.slice(0, variant === 'quick' ? 1 : 2).map((tag) => (
              <span
                key={tag}
                className="px-1.5 py-0.5 rounded truncate max-w-[76px] shrink-0"
                style={{
                  background: 'color-mix(in srgb, var(--color-primary) 12%, transparent)',
                  color: 'var(--color-primary-light)',
                }}
              >
                #{tag}
              </span>
            ))}

            <span className="ml-auto shrink-0 tabular-nums">{timeAgo}</span>

            {item.copyCount > 1 && (
              <span className="tabular-nums opacity-75 shrink-0">· {item.copyCount}×</span>
            )}
          </div>
        </div>

        {/* Quick Paste Keycap (Alt+1..9) — compact, takes minimal space */}
        {variant === 'quick' && index < 9 && (
          <span
            className="kbd-badge shrink-0 self-center transition-opacity group-hover:opacity-0"
            title={`Alt + ${index + 1}`}
          >
            {index + 1}
          </span>
        )}
      </div>

      {/* Floating Hover Action Pill — positioned absolutely so card text uses 100% width with zero reflow! */}
      <div
        className="clip-card-actions absolute right-2 top-1/2 -translate-y-1/2 flex items-center gap-0.5 rounded-lg p-0.5 backdrop-blur-md"
        style={{
          background: 'color-mix(in srgb, var(--bg-elevated) 96%, transparent)',
          border: '1px solid var(--border-card-hover)',
          boxShadow: '0 4px 16px rgba(0, 0, 0, 0.35)',
        }}
      >
        <button
          type="button"
          onClick={handleCopyBtn}
          className="icon-action"
          title={`${t('item.copy')} (Shift+点击复制纯文本)`}
          style={{ color: isCopied ? 'var(--color-success)' : undefined }}
        >
          {isCopied ? <Check size={13.5} /> : <Copy size={13.5} />}
        </button>
        {item.type === 'image' ? (
          <button
            type="button"
            onClick={handleCopyOcrText}
            className="icon-action"
            title={hasOcr ? '一键复制图中文字 (OCR)' : '离线识别并复制图中文字'}
            style={{ color: hasOcr ? 'var(--color-success)' : undefined }}
          >
            <ScanText size={13.5} />
          </button>
        ) : (
          <>
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation()
                setSmartActionItemId(item.id)
              }}
              className="icon-action"
              title="微型转换管道 (Tab)"
            >
              <Wand2 size={13.5} />
            </button>
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation()
                setRedactorModalItemId(item.id)
              }}
              className="icon-action"
              title="脱敏对比 / 脱敏复制 (Ctrl+Shift+R)"
            >
              <ShieldCheck size={13.5} />
            </button>
          </>
        )}
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation()
            void togglePin(item.id)
          }}
          className={`icon-action ${item.pinned ? 'active' : ''}`}
          title={item.pinned ? t('item.unpin') : t('item.pin')}
        >
          {item.pinned ? <PinOff size={13.5} /> : <Pin size={13.5} />}
        </button>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation()
            void toggleFavorite(item.id)
          }}
          className="icon-action"
          style={{ color: item.favorited ? 'var(--color-favorite)' : undefined }}
          title={item.favorited ? t('item.unfavorite') : t('item.favorite')}
        >
          <Heart size={13.5} fill={item.favorited ? 'currentColor' : 'none'} />
        </button>
        {variant === 'library' && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation()
              addToStack(item.id)
            }}
            className={`icon-action ${inStack ? 'active' : ''}`}
            title={inStack ? t('item.inStack') : t('item.addToStack')}
          >
            <ListPlus size={13.5} />
          </button>
        )}
        <button
          type="button"
          onClick={handleDelete}
          className="icon-action danger"
          title={t('item.delete')}
        >
          <Trash2 size={13.5} />
        </button>
      </div>
    </div>
  )
})

ClipboardItemCard.displayName = 'ClipboardItemCard'
export default ClipboardItemCard
