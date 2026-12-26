import React, { Suspense, lazy, memo, useEffect, useMemo, useState } from 'react'
import { motion } from 'framer-motion'
import {
  Check,
  Code2,
  Copy,
  Download,
  Edit3,
  ExternalLink,
  Flame,
  FolderOpen,
  Globe,
  Heart,
  Layers,
  ListPlus,
  Lock,
  Maximize2,
  PictureInPicture2,
  Pin,
  PinOff,
  QrCode,
  RefreshCw,
  Save,
  ScanText,
  ShieldCheck,
  Sparkles,
  Tag,
  Trash2,
  Unlock,
  Wand2,
  X,
} from 'lucide-react'
import { formatDistanceToNow } from 'date-fns'
import { enUS, zhCN } from 'date-fns/locale'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { cleanTrackingUrl, isVerificationCodeText, parseColorFormats } from '@/utils/search'
import { useI18n } from '@/i18n'
import type { ImageInfoPayload } from '@/types/clipboard'
import { analyzeColor, wcagBadge } from '@/lib/color'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { isLightTheme, resolveTheme } from '@/lib/theme'
import { extractDomain, formatBytes, typeMeta } from '@/lib/typeMeta'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { CodeBlock } from '@/components/ui/code-block'
import { Input } from '@/components/ui/input'
import { Separator } from '@/components/ui/separator'
import { Textarea } from '@/components/ui/textarea'
import { ActionTooltip } from '@/components/ui/tooltip'
import ImagePreview from './ImagePreview'
import { parseTabularText } from '@/lib/tabular'

const CsvTablePreview = lazy(() =>
  import('./StructuredPreviews').then((m) => ({ default: m.CsvTablePreview })),
)
const JsonTreePreview = lazy(() =>
  import('./StructuredPreviews').then((m) => ({ default: m.JsonTreePreview })),
)
const SafeHtmlPreview = lazy(() =>
  import('./StructuredPreviews').then((m) => ({ default: m.SafeHtmlPreview })),
)

function renderMarkdownProse(md: string, isLight: boolean): React.ReactNode {
  const lines = md.split('\n')
  const nodes: React.ReactNode[] = []
  let i = 0
  while (i < lines.length) {
    const line = lines[i]
    if (line.startsWith('```')) {
      const lang = line.slice(3).trim() || undefined
      const codeLines: string[] = []
      i++
      while (i < lines.length && !lines[i].startsWith('```')) {
        codeLines.push(lines[i])
        i++
      }
      nodes.push(
        <CodeBlock
          key={`code-${i}`}
          code={codeLines.join('\n')}
          language={lang}
          isLight={isLight}
          maxHeight={200}
          className="my-2"
        />,
      )
      i++
      continue
    }
    if (line.startsWith('### ')) {
      nodes.push(
        <h4 key={i} className="mt-3 mb-1 text-[13px] font-semibold text-foreground">
          {line.slice(4)}
        </h4>,
      )
    } else if (line.startsWith('## ')) {
      nodes.push(
        <h3 key={i} className="mt-3 mb-1 text-[14px] font-semibold text-foreground">
          {line.slice(3)}
        </h3>,
      )
    } else if (line.startsWith('# ')) {
      nodes.push(
        <h2 key={i} className="mt-2 mb-1.5 text-[15.5px] font-bold tracking-tight text-foreground">
          {line.slice(2)}
        </h2>,
      )
    } else if (line.startsWith('> ')) {
      nodes.push(
        <blockquote
          key={i}
          className="my-1.5 border-l-2 border-primary/50 pl-3 text-[12.5px] italic text-muted-foreground"
        >
          {line.slice(2)}
        </blockquote>,
      )
    } else if (/^\s*[-*]\s+/.test(line)) {
      nodes.push(
        <li key={i} className="ml-4 list-disc text-[12.5px] leading-relaxed text-foreground/90">
          {line.replace(/^\s*[-*]\s+/, '')}
        </li>,
      )
    } else if (!line.trim()) {
      nodes.push(<div key={i} className="h-2" />)
    } else {
      nodes.push(
        <p key={i} className="text-[12.5px] leading-relaxed text-foreground/90">
          {line}
        </p>,
      )
    }
    i++
  }
  return nodes
}

function getFileExt(path: string): string {
  const name = path.split(/[\\/]/).pop() || ''
  const dot = name.lastIndexOf('.')
  return dot > 0
    ? name
        .slice(dot + 1)
        .toUpperCase()
        .slice(0, 5)
    : 'FILE'
}

const ClipboardInspector: React.FC = memo(() => {
  const history = useClipboardStore((s) => s.history)
  const vaultItems = useClipboardStore((s) => s.vaultItems)
  const activeTab = useClipboardStore((s) => s.activeTab)
  const toggleItemVault = useClipboardStore((s) => s.toggleItemVault)
  const loadVaultItems = useClipboardStore((s) => s.loadVaultItems)
  const itemDetails = useClipboardStore((s) => s.itemDetails)
  const ensureItemDetail = useClipboardStore((s) => s.ensureItemDetail)
  const selectedId = useClipboardStore((s) => s.selectedId)
  const copiedId = useClipboardStore((s) => s.copiedId)
  const themeSetting = useClipboardStore((s) => s.settings.theme)
  const copyItem = useClipboardStore((s) => s.copyItem)
  const copyRawText = useClipboardStore((s) => s.copyRawText)
  const togglePin = useClipboardStore((s) => s.togglePin)
  const toggleFavorite = useClipboardStore((s) => s.toggleFavorite)
  const updateItem = useClipboardStore((s) => s.updateItem)
  const updateItemTitle = useClipboardStore((s) => s.updateItemTitle)
  const updateItemTrigger = useClipboardStore((s) => s.updateItemTrigger)
  const updateItemTags = useClipboardStore((s) => s.updateItemTags)
  const updateItemWorkspace = useClipboardStore((s) => s.updateItemWorkspace)
  const addToStack = useClipboardStore((s) => s.addToStack)
  const stackIds = useClipboardStore((s) => s.stackIds)
  const setQuickLookId = useClipboardStore((s) => s.setQuickLookId)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const setImageRedactorItemId = useClipboardStore((s) => s.setImageRedactorItemId)
  const setQrModalText = useClipboardStore((s) => s.setQrModalText)
  const deleteItems = useClipboardStore((s) => s.deleteItems)
  const notify = useClipboardStore((s) => s.notify)
  const { t, typeLabel, language } = useI18n()
  const tx = useTx()

  const summaryItem = useMemo(
    () => (activeTab === 'vault' ? vaultItems : history).find((e) => e.id === selectedId) ?? null,
    [activeTab, vaultItems, history, selectedId],
  )
  const detailLoaded = summaryItem ? Boolean(itemDetails[summaryItem.id]) : false
  const item = summaryItem ? (itemDetails[summaryItem.id] ?? summaryItem) : null
  const needsDetailLoad = Boolean(
    summaryItem && summaryItem.contentTruncated && !detailLoaded && isTauriRuntime(),
  )
  const isLight = isLightTheme(
    resolveTheme(themeSetting, window.matchMedia('(prefers-color-scheme: dark)').matches),
  )

  const [editing, setEditing] = useState(false)
  const [draftContent, setDraftContent] = useState('')
  const [titleInput, setTitleInput] = useState('')
  const [triggerInput, setTriggerInput] = useState('')
  const [qrResults, setQrResults] = useState<string[] | null>(null)
  const [qrScanning, setQrScanning] = useState(false)
  const [tagInput, setTagInput] = useState('')
  const [wsInput, setWsInput] = useState('')
  const [mdMode, setMdMode] = useState<'raw' | 'preview'>('preview')
  const [jsonView, setJsonView] = useState<'code' | 'tree'>('code')
  const [textView, setTextView] = useState<'raw' | 'table' | 'html'>('raw')
  const [htmlLoading, setHtmlLoading] = useState(false)
  const [htmlLoadError, setHtmlLoadError] = useState(false)
  const [imgInfo, setImgInfo] = useState<ImageInfoPayload | null>(null)
  const [flashFormat, setFlashFormat] = useState<string | null>(null)

  useEffect(() => {
    if (
      summaryItem &&
      (summaryItem.contentTruncated || summaryItem.ocrTruncated) &&
      !itemDetails[summaryItem.id]
    ) {
      void ensureItemDetail(summaryItem.id)
    }
  }, [summaryItem, itemDetails, ensureItemDetail])

  useEffect(() => {
    setEditing(false)
    setQrResults(null)
    setImgInfo(null)
    setFlashFormat(null)
    setJsonView('code')
    setTextView('raw')
    setHtmlLoading(false)
    setHtmlLoadError(false)
    if (item?.type === 'image' && item.imagePath && isTauriRuntime()) {
      void clipmasterAPI
        .getImageInfo(item.imagePath)
        .then((info) => setImgInfo(info))
        .catch(() => {})
    }
  }, [item?.id, item?.type, item?.imagePath])

  useEffect(() => {
    if (editing) return
    setDraftContent(item?.content ?? '')
    setTitleInput(item?.title ?? '')
    setTriggerInput(item?.triggerKeyword ?? '')
    setWsInput(item?.workspace ?? '')
  }, [item?.content, item?.title, item?.triggerKeyword, item?.workspace, editing])

  const formatter = useMemo(
    () => new Intl.DateTimeFormat(language, { dateStyle: 'medium', timeStyle: 'short' }),
    [language],
  )

  if (!item) {
    return (
      <aside className="w-[380px] shrink-0 flex flex-col items-center justify-center border-l border-border bg-surface/45 p-8 text-center">
        <div className="mb-3 flex h-11 w-11 items-center justify-center rounded-xl border border-border bg-elevated text-primary">
          <Sparkles className="h-5 w-5" strokeWidth={1.6} />
        </div>
        <h3 className="text-[13.5px] font-semibold text-foreground">{t('inspector.emptyTitle')}</h3>
        <p className="mt-1.5 max-w-[240px] text-[12px] leading-relaxed text-muted-foreground">
          {t('inspector.emptyDesc')}
        </p>
      </aside>
    )
  }

  const meta = typeMeta(item.type)
  const isCopied = copiedId === item.id
  const inStack = stackIds.includes(item.id)
  const isOtp = isVerificationCodeText(item.content)
  const colorRaw = item.type === 'color' ? parseColorFormats(item.content) : null
  const colorInfo = colorRaw ? analyzeColor(colorRaw.hex, colorRaw.rgb, colorRaw.hsl) : null
  const domain = item.type === 'link' ? extractDomain(item.content) : null
  const cleanedUrl = item.type === 'link' ? cleanTrackingUrl(item.content) : null
  const hasTrackers = Boolean(cleanedUrl && cleanedUrl !== item.content.trim())
  const prettyJson = (() => {
    if (item.type !== 'json') return null
    try {
      return JSON.stringify(JSON.parse(item.content), null, 2)
    } catch {
      return null
    }
  })()
  const isTabularText =
    item.type !== 'image' &&
    item.type !== 'file-list' &&
    item.type !== 'code' &&
    item.type !== 'json' &&
    item.type !== 'link' &&
    item.type !== 'color' &&
    Boolean(parseTabularText(item.content))
  const hasRichHtml = Boolean(item.html || item.hasHtml)

  const relativeTime = formatDistanceToNow(item.timestamp, {
    locale: language === 'zh-CN' ? zhCN : enUS,
    addSuffix: true,
  })
  const lineCount = item.content ? item.content.split(/\r?\n/).length : 0

  const copyRawAndFlash = (text: string, label: string, flashKey?: string) => {
    void copyRawText(text).then((ok) => {
      if (ok) notify(label, 'success')
    })
    if (flashKey) {
      setFlashFormat(flashKey)
      setTimeout(() => setFlashFormat(null), 1100)
    }
  }

  const addTag = () => {
    const clean = tagInput.trim().replace(/^#+/, '')
    if (!clean) return
    void updateItemTags(item.id, [...(item.tags || []), clean])
    setTagInput('')
  }

  const removeTag = (tag: string) => {
    void updateItemTags(
      item.id,
      (item.tags || []).filter((tg) => tg !== tag),
    )
  }

  const saveEdit = async () => {
    if (!draftContent.trim()) return
    try {
      await updateItem(item.id, draftContent, item.tags || [])
      setEditing(false)
      notify(t('toast.saved'), 'success')
    } catch (err) {
      notify(String(err), 'danger')
    }
  }

  const saveWorkspace = async () => {
    try {
      await updateItemWorkspace(item.id, wsInput)
      notify(t('toast.saved'), 'success')
    } catch (err) {
      notify(String(err), 'danger')
    }
  }

  return (
    <aside className="w-[380px] shrink-0 flex flex-col min-h-0 border-l border-border bg-surface/45">
      {/* Header */}
      <div className="border-b border-border px-4 py-2.5 shrink-0 space-y-2">
        <div className="flex items-center gap-2.5 min-w-0">
          {colorInfo ? (
            <div
              className="h-8 w-8 shrink-0 rounded-md ring-1 ring-inset ring-white/20"
              style={{ background: colorInfo.hex }}
            />
          ) : (
            <div
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md"
              style={{
                background: `color-mix(in srgb, ${meta.color} 14%, transparent)`,
                color: meta.color,
              }}
            >
              <meta.Icon className="h-4 w-4" strokeWidth={1.75} />
            </div>
          )}
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5">
              <h2 className="text-[13px] font-semibold text-foreground truncate">
                {item.title || (isOtp ? t('item.verification') : typeLabel(item.type))}
              </h2>
              {(item.html || item.hasHtml || item.rtf || item.hasRtf) && (
                <Badge variant="accent" className="shrink-0">
                  {t('item.richBadge')}
                </Badge>
              )}
            </div>
            <p className="text-[11px] text-muted-foreground truncate">
              {[item.sourceApplication || item.workspace, relativeTime].filter(Boolean).join(' · ')}
            </p>
          </div>
        </div>

        <div className="flex items-center justify-between gap-1 pt-0.5">
          <div className="flex items-center gap-0.5 flex-wrap">
            {item.type !== 'file-list' && (
              <ActionTooltip label={tx('贴图置顶到屏幕', 'Pin to Screen')}>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  onClick={() => {
                    if (!isTauriRuntime()) return
                    void clipmasterAPI
                      .pinItemToScreen(item.id)
                      .then(() => notify(tx('已贴图置顶到屏幕', 'Pinned to screen'), 'success'))
                      .catch((err) => notify(String(err), 'danger'))
                  }}
                >
                  <PictureInPicture2 className="h-3.5 w-3.5 text-primary" />
                </Button>
              </ActionTooltip>
            )}
            <ActionTooltip label={tx('智能转换', 'Smart Actions')} shortcut="Tab">
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={() => setSmartActionItemId(item.id)}
              >
                <Wand2 className="h-3.5 w-3.5 text-primary" />
              </Button>
            </ActionTooltip>
            <ActionTooltip
              label={
                item.type === 'image'
                  ? tx('截图打码', 'Redact Image')
                  : tx('脱敏对比', 'Redact Diff')
              }
            >
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={() =>
                  item.type === 'image'
                    ? setImageRedactorItemId(item.id)
                    : setRedactorModalItemId(item.id)
                }
              >
                <ShieldCheck className="h-3.5 w-3.5 text-success" />
              </Button>
            </ActionTooltip>
            {item.type !== 'image' && item.type !== 'file-list' && (
              <ActionTooltip
                label={
                  needsDetailLoad
                    ? tx('正在加载全文…', 'Loading full text…')
                    : t('inspector.editContent')
                }
              >
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  disabled={needsDetailLoad}
                  onClick={() => {
                    if (needsDetailLoad) return
                    setDraftContent(item.content)
                    setEditing((v) => !v)
                  }}
                  className={editing ? 'bg-primary/15 text-primary' : undefined}
                >
                  <Edit3 className="h-3.5 w-3.5" />
                </Button>
              </ActionTooltip>
            )}
            <ActionTooltip label={item.pinned ? t('item.unpin') : t('item.pin')}>
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={() => void togglePin(item.id)}
                className={item.pinned ? 'bg-primary/15 text-primary' : undefined}
              >
                {item.pinned ? <PinOff className="h-3.5 w-3.5" /> : <Pin className="h-3.5 w-3.5" />}
              </Button>
            </ActionTooltip>
            <ActionTooltip label={item.favorited ? t('item.unfavorite') : t('item.favorite')}>
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={() => void toggleFavorite(item.id)}
                className={item.favorited ? 'text-favorite' : undefined}
              >
                <Heart className="h-3.5 w-3.5" fill={item.favorited ? 'currentColor' : 'none'} />
              </Button>
            </ActionTooltip>
            <ActionTooltip label={inStack ? t('item.inStack') : t('item.addToStack')}>
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={() => addToStack(item.id)}
                className={inStack ? 'bg-primary/15 text-primary' : undefined}
              >
                <ListPlus className="h-3.5 w-3.5" />
              </Button>
            </ActionTooltip>
            <ActionTooltip
              label={
                item.vault
                  ? tx('移出隐私保险箱', 'Remove from Vault')
                  : tx('移入隐私保险箱', 'Move to Vault')
              }
            >
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={() => {
                  void toggleItemVault(item.id)
                    .then((nowVault) => {
                      notify(
                        nowVault
                          ? tx('已移入隐私保险箱', 'Moved to Vault')
                          : tx('已移出隐私保险箱', 'Removed from Vault'),
                        'success',
                      )
                    })
                    .catch((err) => notify(String(err), 'danger'))
                }}
                className={item.vault ? 'text-warning bg-warning/15' : undefined}
              >
                {item.vault ? <Unlock className="h-3.5 w-3.5" /> : <Lock className="h-3.5 w-3.5" />}
              </Button>
            </ActionTooltip>
            <ActionTooltip
              label={tx('阅后即焚复制 (30s 清空剪贴板)', 'Burn-after-read copy (30s)')}
            >
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={() => {
                  void copyItem(item.id, { clearClipboardAfterSeconds: 30 }).then((ok) => {
                    if (ok) {
                      notify(
                        tx(
                          '已复制，30 秒后自动清空系统剪贴板',
                          'Copied — clipboard auto-clears in 30s',
                        ),
                        'warning',
                      )
                    }
                  })
                }}
              >
                <Flame className="h-3.5 w-3.5 text-warning" />
              </Button>
            </ActionTooltip>
            <ActionTooltip label={tx('放大速览', 'Quick Look')} shortcut="Space">
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                onClick={() => setQuickLookId(item.id)}
              >
                <Maximize2 className="h-3.5 w-3.5" />
              </Button>
            </ActionTooltip>
            {item.type !== 'image' && item.type !== 'file-list' && (
              <ActionTooltip label={tx('生成二维码', 'Show QR Code')}>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  onClick={() => setQrModalText(item.content)}
                >
                  <QrCode className="h-3.5 w-3.5" />
                </Button>
              </ActionTooltip>
            )}
          </div>
          <ActionTooltip label={t('item.delete')} shortcut="Del">
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              onClick={() => {
                void deleteItems([item.id]).then((count) => {
                  if (count > 0) notify(t('toast.deleted', { count }), 'success', 'undo-delete')
                })
              }}
              className="shrink-0 hover:bg-destructive/15 hover:text-destructive"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </Button>
          </ActionTooltip>
        </div>
      </div>

      {/* Scrollable Body */}
      <div className="flex-1 overflow-y-auto p-4 space-y-4">
        <motion.div
          key={`${item.id}-${editing ? 'edit' : 'view'}`}
          initial={{ opacity: 0.65, y: 2 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.1, ease: 'easeOut' }}
        >
          {editing ? (
            <div className="space-y-2.5">
              <Textarea
                value={draftContent}
                onChange={(e) => setDraftContent(e.target.value)}
                rows={9}
                className="font-mono text-[12px] leading-relaxed"
              />
              <div className="flex items-center justify-end gap-2">
                <Button type="button" variant="ghost" size="sm" onClick={() => setEditing(false)}>
                  {t('inspector.cancelEdit')}
                </Button>
                <Button type="button" variant="primary" size="sm" onClick={() => void saveEdit()}>
                  <Save className="h-3.5 w-3.5" />
                  <span>{t('inspector.saveEdit')}</span>
                </Button>
              </div>
            </div>
          ) : colorInfo ? (
            /* ---- Color Studio ---- */
            <div className="space-y-3">
              <div
                className="relative flex h-28 flex-col justify-between rounded-xl p-3.5 ring-1 ring-inset ring-white/15"
                style={{ background: colorInfo.hex }}
              >
                <div className="flex items-center justify-between text-[10.5px] font-medium">
                  <span
                    className="rounded px-1.5 py-0.5 backdrop-blur-sm"
                    style={{
                      background: 'rgba(0,0,0,0.28)',
                      color: '#ffffff',
                    }}
                  >
                    W {colorInfo.contrastWhite}:1 ({wcagBadge(colorInfo.contrastWhite)})
                  </span>
                  <span
                    className="rounded px-1.5 py-0.5 backdrop-blur-sm"
                    style={{
                      background: 'rgba(255,255,255,0.32)',
                      color: '#09090b',
                    }}
                  >
                    B {colorInfo.contrastBlack}:1 ({wcagBadge(colorInfo.contrastBlack)})
                  </span>
                </div>
                <div className="flex items-end justify-between">
                  <span
                    className="font-mono text-[15px] font-bold tracking-tight"
                    style={{ color: colorInfo.bestTextOnBg }}
                  >
                    {colorInfo.hex}
                  </span>
                </div>
              </div>

              {/* 5-shade tonal strip */}
              <div className="grid grid-cols-5 gap-1 overflow-hidden rounded-lg">
                {colorInfo.shades.map((shade, idx) => (
                  <button
                    key={`${shade}-${idx}`}
                    type="button"
                    onClick={() =>
                      copyRawAndFlash(shade, tx(`已复制 ${shade}`, `Copied ${shade}`), shade)
                    }
                    className="h-6 transition-transform hover:scale-105"
                    style={{ background: shade }}
                    title={shade}
                  />
                ))}
              </div>

              <div className="divide-y divide-border overflow-hidden rounded-lg border border-border bg-foreground/[0.02]">
                {[
                  { label: 'HEX', value: colorInfo.hex },
                  { label: 'RGB', value: colorInfo.rgb },
                  { label: 'HSL', value: colorInfo.hsl },
                  { label: 'OKLCH', value: colorInfo.oklch },
                ].map((fmt) => (
                  <button
                    key={fmt.label}
                    type="button"
                    onClick={() =>
                      copyRawAndFlash(
                        fmt.value,
                        tx(`已复制 ${fmt.value}`, `Copied ${fmt.value}`),
                        fmt.label,
                      )
                    }
                    className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left transition-colors hover:bg-foreground/[0.04]"
                  >
                    <span className="text-[11px] font-semibold text-muted-foreground">
                      {fmt.label}
                    </span>
                    <span className="flex items-center gap-1.5 font-mono text-[11.5px] text-foreground truncate">
                      <span>{fmt.value}</span>
                      {flashFormat === fmt.label ? (
                        <Check className="h-3.5 w-3.5 text-success shrink-0" />
                      ) : (
                        <Copy className="h-3 w-3 text-muted-foreground/60 shrink-0" />
                      )}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          ) : item.type === 'image' ? (
            /* ---- Image Canvas ---- */
            <div className="space-y-2.5">
              <button
                type="button"
                onClick={() => setQuickLookId(item.id)}
                className="checkerboard-bg flex w-full items-center justify-center overflow-hidden rounded-lg border border-border p-3 transition-opacity hover:opacity-95"
                title={tx('点击放大预览', 'Click to zoom')}
              >
                <ImagePreview
                  imagePath={item.imagePath}
                  size="detail"
                  className="max-h-56 w-auto shadow-sm"
                />
              </button>
              <div className="flex items-center justify-between gap-2">
                {imgInfo ? (
                  <Badge variant="subtle">
                    {imgInfo.width} × {imgInfo.height} · {formatBytes(imgInfo.bytes)}
                  </Badge>
                ) : (
                  <span />
                )}
                {item.imagePath && (
                  <div className="flex items-center gap-1.5">
                    <Button
                      type="button"
                      variant="secondary"
                      size="xs"
                      onClick={() => setImageRedactorItemId(item.id)}
                    >
                      <ShieldCheck className="h-3 w-3 text-success" />
                      <span>{tx('局部打码', 'Redact')}</span>
                    </Button>
                    <Button
                      type="button"
                      variant="secondary"
                      size="xs"
                      disabled={qrScanning}
                      onClick={() => {
                        if (!isTauriRuntime()) return
                        setQrScanning(true)
                        void clipmasterAPI
                          .decodeQrFromItem(item.id)
                          .then((codes) => {
                            setQrResults(codes)
                            notify(
                              codes.length > 0
                                ? tx(
                                    `识别到 ${codes.length} 个二维码`,
                                    `Found ${codes.length} QR code(s)`,
                                  )
                                : tx('未检测到二维码', 'No QR code found'),
                              codes.length > 0 ? 'success' : 'warning',
                            )
                          })
                          .catch((err) => notify(String(err), 'danger'))
                          .finally(() => setQrScanning(false))
                      }}
                    >
                      <QrCode className="h-3 w-3 text-primary" />
                      <span>
                        {qrScanning ? tx('识别中...', 'Scanning...') : tx('识别二维码', 'Scan QR')}
                      </span>
                    </Button>
                    <Button
                      type="button"
                      variant="secondary"
                      size="xs"
                      onClick={() => {
                        void clipmasterAPI
                          .saveImageAs(item.imagePath!)
                          .then((ok) => {
                            if (ok) notify(tx('图片已保存', 'Image saved'), 'success')
                          })
                          .catch((err) => notify(String(err), 'danger'))
                      }}
                    >
                      <Download className="h-3 w-3" />
                      <span>{t('item.saveImage')}</span>
                    </Button>
                  </div>
                )}
              </div>

              {qrResults && qrResults.length > 0 && (
                <div className="rounded-lg border border-primary/30 bg-primary/[0.06] p-3 space-y-1.5">
                  <div className="flex items-center gap-1.5 text-[11px] font-semibold text-primary">
                    <QrCode className="h-3.5 w-3.5" />
                    <span>{tx('图中二维码内容', 'Detected QR Codes')}</span>
                  </div>
                  {qrResults.map((code, idx) => (
                    <div key={idx} className="flex items-center gap-1.5">
                      <code className="flex-1 truncate rounded bg-background/60 px-2 py-1 text-[11px] text-foreground">
                        {code}
                      </code>
                      <Button
                        type="button"
                        variant="secondary"
                        size="xs"
                        onClick={() =>
                          copyRawAndFlash(code, tx('已复制二维码内容', 'Copied QR payload'))
                        }
                      >
                        <Copy className="h-3 w-3" />
                      </Button>
                    </div>
                  ))}
                </div>
              )}

              {/* Offline Windows OCR Text Panel */}
              <div className="rounded-lg border border-border bg-foreground/[0.02] p-3 space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="flex items-center gap-1.5 text-[11px] font-semibold text-success">
                    <ScanText className="h-3.5 w-3.5" />
                    <span>{tx('图中文字 (离线 OCR)', 'Image Text (Offline OCR)')}</span>
                  </span>
                  <div className="flex items-center gap-1">
                    {item.ocrText?.trim() && (
                      <Button
                        type="button"
                        variant="secondary"
                        size="xs"
                        onClick={() => {
                          void (async () => {
                            const full =
                              item.ocrTruncated && !detailLoaded
                                ? await ensureItemDetail(item.id)
                                : item
                            copyRawAndFlash(
                              full?.ocrText ?? item.ocrText!,
                              tx('已复制图中文字', 'Copied OCR text'),
                            )
                          })()
                        }}
                      >
                        <Copy className="h-3 w-3" />
                        <span>{tx('复制文字', 'Copy')}</span>
                      </Button>
                    )}
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-xs"
                      title={tx('重新识别图中文字', 'Re-run OCR')}
                      onClick={() => {
                        if (!isTauriRuntime()) return
                        void clipmasterAPI
                          .runOcrForItem(item.id)
                          .then((ocrText: string) => {
                            if (item.vault) {
                              void loadVaultItems()
                            }
                            notify(
                              ocrText.trim()
                                ? tx('OCR 识别完成', 'OCR completed')
                                : tx('未在图片中识别到文字', 'No text detected in image'),
                              'success',
                            )
                          })
                          .catch((err: unknown) => notify(`OCR 失败: ${String(err)}`, 'danger'))
                      }}
                    >
                      <RefreshCw className="h-3 w-3" />
                    </Button>
                  </div>
                </div>
                {item.ocrText?.trim() ? (
                  <pre className="max-h-36 overflow-auto whitespace-pre-wrap break-words font-sans text-[11.5px] leading-relaxed text-foreground selectable-text">
                    {item.ocrText}
                  </pre>
                ) : (
                  <p className="text-[11px] text-muted-foreground">
                    {tx(
                      '暂无提取文字，点击右侧刷新按钮立即识别',
                      'No text extracted yet. Click refresh to scan.',
                    )}
                  </p>
                )}
              </div>
            </div>
          ) : item.type === 'file-list' && item.files?.length ? (
            /* ---- File List ---- */
            <div className="divide-y divide-border overflow-hidden rounded-lg border border-border bg-foreground/[0.02]">
              {item.files.map((fp) => {
                const name = fp.split(/[\\/]/).pop() || fp
                const ext = getFileExt(fp)
                return (
                  <div key={fp} className="flex items-center justify-between gap-2.5 px-3 py-2">
                    <span className="rounded bg-foreground/[0.07] px-1.5 py-0.5 font-mono text-[10px] font-semibold text-muted-foreground shrink-0">
                      {ext}
                    </span>
                    <div className="flex-1 min-w-0">
                      <div className="truncate text-[12.5px] font-medium text-foreground">
                        {name}
                      </div>
                      <div className="truncate font-mono text-[10.5px] text-muted-foreground">
                        {fp}
                      </div>
                    </div>
                    <ActionTooltip label={t('item.showInFolder')}>
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon-xs"
                        onClick={() => isTauriRuntime() && void clipmasterAPI.showFileInFolder(fp)}
                      >
                        <FolderOpen className="h-3.5 w-3.5" />
                      </Button>
                    </ActionTooltip>
                  </div>
                )
              })}
            </div>
          ) : item.type === 'code' || item.type === 'json' ? (
            /* ---- Syntax Highlighted Code / JSON ---- */
            <div className="space-y-2">
              {item.type === 'json' && prettyJson && (
                <div className="inline-flex rounded-lg border border-border bg-foreground/[0.03] p-0.5">
                  {(['code', 'tree'] as const).map((mode) => (
                    <button
                      key={mode}
                      type="button"
                      onClick={() => setJsonView(mode)}
                      className={cn(
                        'rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors',
                        jsonView === mode
                          ? 'bg-elevated text-foreground shadow-sm'
                          : 'text-muted-foreground hover:text-foreground',
                      )}
                    >
                      {mode === 'code' ? tx('代码', 'Code') : tx('树视图', 'Tree')}
                    </button>
                  ))}
                </div>
              )}
              {item.type === 'json' && prettyJson && jsonView === 'tree' ? (
                <Suspense
                  fallback={
                    <div className="h-32 rounded-lg border border-border bg-foreground/[0.02]" />
                  }
                >
                  <JsonTreePreview
                    raw={item.content}
                    onCopy={(text, label) => copyRawAndFlash(text, label)}
                  />
                </Suspense>
              ) : (
                <CodeBlock
                  code={prettyJson ?? item.content}
                  itemType={item.type}
                  isLight={isLight}
                  maxHeight={280}
                  onCopy={(text) => copyRawAndFlash(text, t('toast.copied'))}
                  headerExtra={
                    item.type === 'json' && prettyJson ? (
                      <div className="flex items-center gap-0.5 mr-1">
                        <button
                          type="button"
                          onClick={() =>
                            copyRawAndFlash(
                              prettyJson,
                              tx('已复制格式化 JSON', 'Copied formatted JSON'),
                            )
                          }
                          className="inline-flex h-6 items-center gap-1 rounded px-1.5 text-[11px] text-muted-foreground transition-colors hover:bg-foreground/[0.06] hover:text-foreground"
                        >
                          <Code2 className="h-3 w-3" />
                          <span>{tx('格式化', 'Format')}</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            try {
                              const min = JSON.stringify(JSON.parse(item.content))
                              copyRawAndFlash(min, tx('已复制压缩 JSON', 'Copied minified JSON'))
                            } catch {
                              // ignore
                            }
                          }}
                          className="inline-flex h-6 items-center rounded px-1.5 text-[11px] text-muted-foreground transition-colors hover:bg-foreground/[0.06] hover:text-foreground"
                        >
                          {tx('压缩', 'Minify')}
                        </button>
                      </div>
                    ) : undefined
                  }
                />
              )}
            </div>
          ) : item.type === 'link' ? (
            /* ---- Structured Link Card ---- */
            <div className="space-y-2.5">
              <div className="rounded-lg border border-border bg-foreground/[0.02] p-3.5 space-y-2">
                <div className="flex items-center gap-2">
                  <span className="flex h-7 w-7 items-center justify-center rounded-md bg-primary/12 text-primary shrink-0">
                    <Globe className="h-3.5 w-3.5" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[13px] font-semibold text-foreground">
                      {domain || tx('网页链接', 'Web Link')}
                    </div>
                    {hasTrackers && (
                      <div className="text-[11px] text-success">
                        {tx('检测到可净化的追踪参数', 'Tracking parameters detected')}
                      </div>
                    )}
                  </div>
                </div>
                <p className="break-all font-mono text-[11.5px] leading-relaxed text-muted-foreground selectable-text">
                  {item.content}
                </p>
              </div>

              <div className="flex items-center gap-2">
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  className="flex-1"
                  onClick={() =>
                    isTauriRuntime() && void clipmasterAPI.openExternalUrl(item.content)
                  }
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  <span>{t('item.openLink')}</span>
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="flex-1"
                  onClick={() => {
                    const clean = cleanedUrl ?? item.content
                    copyRawAndFlash(clean, tx('已复制净化链接', 'Copied clean URL'))
                  }}
                >
                  <Sparkles className="h-3.5 w-3.5" />
                  <span>{t('item.cleanLink')}</span>
                </Button>
              </div>
            </div>
          ) : isOtp ? (
            /* ---- Verification Code (OTP) Card ---- */
            <div className="rounded-lg border border-border bg-foreground/[0.025] p-4 text-center space-y-2">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                {t('item.verification')}
              </div>
              <div className="font-mono text-[26px] font-bold tracking-[0.22em] text-foreground selectable-text">
                {item.content.trim()}
              </div>
              <Button
                type="button"
                variant="secondary"
                size="xs"
                onClick={() => copyRawAndFlash(item.content.trim(), t('toast.copied'))}
              >
                <Copy className="h-3 w-3" />
                <span>{t('item.copy')}</span>
              </Button>
            </div>
          ) : item.type === 'markdown' ? (
            /* ---- Markdown Studio ---- */
            <div className="space-y-2">
              <div className="inline-flex rounded-lg border border-border bg-foreground/[0.03] p-0.5">
                {(['preview', 'raw'] as const).map((mode) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => setMdMode(mode)}
                    className={cn(
                      'rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors',
                      mdMode === mode
                        ? 'bg-elevated text-foreground shadow-sm'
                        : 'text-muted-foreground hover:text-foreground',
                    )}
                  >
                    {mode === 'preview' ? t('inspector.rendered') : t('inspector.raw')}
                  </button>
                ))}
              </div>
              <div className="max-h-64 overflow-auto rounded-lg border border-border bg-foreground/[0.02] p-3 selectable-text">
                {mdMode === 'preview' ? (
                  <div>{renderMarkdownProse(item.content, isLight)}</div>
                ) : (
                  <pre className="whitespace-pre-wrap break-words font-mono text-[12px] leading-relaxed text-foreground">
                    {item.content}
                  </pre>
                )}
              </div>
            </div>
          ) : (
            /* ---- Plain / Rich Text / Table Viewer ---- */
            <div className="space-y-2">
              {(isTabularText || hasRichHtml) && (
                <div className="inline-flex rounded-lg border border-border bg-foreground/[0.03] p-0.5">
                  <button
                    type="button"
                    onClick={() => setTextView('raw')}
                    className={cn(
                      'rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors',
                      textView === 'raw'
                        ? 'bg-elevated text-foreground shadow-sm'
                        : 'text-muted-foreground hover:text-foreground',
                    )}
                  >
                    {tx('纯文本', 'Text')}
                  </button>
                  {isTabularText && (
                    <button
                      type="button"
                      onClick={() => setTextView('table')}
                      className={cn(
                        'rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors',
                        textView === 'table'
                          ? 'bg-elevated text-foreground shadow-sm'
                          : 'text-muted-foreground hover:text-foreground',
                      )}
                    >
                      {tx('表格', 'Table')}
                    </button>
                  )}
                  {hasRichHtml && (
                    <button
                      type="button"
                      onClick={() => {
                        setTextView('html')
                        if (!item.html && isTauriRuntime()) {
                          setHtmlLoading(true)
                          setHtmlLoadError(false)
                          void ensureItemDetail(item.id)
                            .then((full) => {
                              if (!full?.html) setHtmlLoadError(true)
                            })
                            .catch(() => setHtmlLoadError(true))
                            .finally(() => setHtmlLoading(false))
                        }
                      }}
                      className={cn(
                        'rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors',
                        textView === 'html'
                          ? 'bg-elevated text-foreground shadow-sm'
                          : 'text-muted-foreground hover:text-foreground',
                      )}
                    >
                      {tx('HTML 预览', 'HTML')}
                    </button>
                  )}
                </div>
              )}
              {textView === 'table' && isTabularText ? (
                <Suspense
                  fallback={
                    <div className="h-32 rounded-lg border border-border bg-foreground/[0.02]" />
                  }
                >
                  <CsvTablePreview
                    raw={item.content}
                    onCopy={(text, label) => copyRawAndFlash(text, label)}
                  />
                </Suspense>
              ) : textView === 'html' && hasRichHtml ? (
                item.html ? (
                  <Suspense
                    fallback={
                      <div className="h-32 rounded-lg border border-border bg-foreground/[0.02]" />
                    }
                  >
                    <SafeHtmlPreview html={item.html} />
                  </Suspense>
                ) : (
                  <div className="rounded-lg border border-border bg-foreground/[0.02] p-3 text-[11.5px] text-muted-foreground">
                    {htmlLoading
                      ? tx('正在加载富文本 HTML…', 'Loading HTML content…')
                      : htmlLoadError
                        ? tx('未能加载该条目的 HTML 富文本内容', 'Failed to load HTML content')
                        : tx('暂无可预览的 HTML 内容', 'No HTML preview available')}
                  </div>
                )
              ) : (
                <div className="max-h-64 overflow-auto rounded-lg border border-border bg-foreground/[0.02] p-3.5 selectable-text">
                  <pre className="whitespace-pre-wrap break-words font-sans text-[12.5px] leading-[1.6] text-foreground">
                    {item.content}
                  </pre>
                </div>
              )}
            </div>
          )}
        </motion.div>

        <Separator />

        {/* Custom Title / Alias */}
        <div className="space-y-1.5">
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
            {tx('自定义标题', 'Title / Alias')}
          </div>
          <div className="flex items-center gap-1.5">
            <Input
              value={titleInput}
              onChange={(e) => setTitleInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  void updateItemTitle(item.id, titleInput)
                    .then(() => notify(t('toast.saved'), 'success'))
                    .catch((err) => notify(String(err), 'danger'))
                }
              }}
              placeholder={tx(
                '为长代码/模板/图片起个简短标题...',
                'Short alias for quick search...',
              )}
              className="h-7 text-[12px]"
            />
            <Button
              type="button"
              variant="secondary"
              size="xs"
              disabled={titleInput.trim() === (item.title ?? '')}
              onClick={() => {
                void updateItemTitle(item.id, titleInput)
                  .then(() => notify(t('toast.saved'), 'success'))
                  .catch((err) => notify(String(err), 'danger'))
              }}
            >
              {tx('保存', 'Save')}
            </Button>
          </div>
        </div>

        {item.type !== 'image' && item.type !== 'file-list' && (
          <div className="space-y-1.5">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
              {tx('文本扩展触发词', 'Text Expander Trigger')}
            </div>
            <div className="flex items-center gap-1.5">
              <Input
                value={triggerInput}
                onChange={(e) => setTriggerInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    void updateItemTrigger(item.id, triggerInput)
                      .then(() => notify(t('toast.saved'), 'success'))
                      .catch((err) => notify(String(err), 'danger'))
                  }
                }}
                placeholder={tx(
                  '如 ;email 或 ;sig（≥2 字符，留空清除）',
                  'e.g. ;email (min 2 chars)',
                )}
                className="h-7 font-mono text-[11.5px]"
              />
              <Button
                type="button"
                variant="secondary"
                size="xs"
                disabled={triggerInput.trim() === (item.triggerKeyword ?? '')}
                onClick={() => {
                  void updateItemTrigger(item.id, triggerInput)
                    .then(() => notify(t('toast.saved'), 'success'))
                    .catch((err) => notify(String(err), 'danger'))
                }}
              >
                {tx('保存', 'Save')}
              </Button>
            </div>
          </div>
        )}

        <Separator />

        {/* Tags */}
        <div className="space-y-2">
          <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
            <Tag className="h-3 w-3" />
            <span>{t('inspector.tags')}</span>
          </div>
          {(item.tags?.length ?? 0) > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {(item.tags || []).map((tag) => (
                <Badge key={tag} variant="accent" className="py-1 pl-2 pr-1">
                  <span>#{tag}</span>
                  <button
                    type="button"
                    onClick={() => removeTag(tag)}
                    className="rounded p-0.5 hover:bg-primary/20"
                    aria-label={tx('移除标签', 'Remove tag')}
                  >
                    <X className="h-2.5 w-2.5" />
                  </button>
                </Badge>
              ))}
            </div>
          )}
          <Input
            value={tagInput}
            onChange={(e) => setTagInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault()
                addTag()
              }
            }}
            placeholder={tx('输入标签后按回车添加...', 'Add tag & press Enter...')}
            className="h-7 text-[11.5px]"
          />
        </div>

        {/* Workspace */}
        <div className="space-y-2">
          <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
            <Layers className="h-3 w-3" />
            <span>{t('inspector.workspace')}</span>
          </div>
          <div className="flex items-center gap-1.5">
            <Input
              value={wsInput}
              onChange={(e) => setWsInput(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && void saveWorkspace()}
              placeholder={t('inspector.workspacePlaceholder')}
              className="h-7 flex-1 text-[11.5px]"
            />
            <Button
              type="button"
              variant="secondary"
              size="xs"
              onClick={() => void saveWorkspace()}
            >
              {tx('保存', 'Save')}
            </Button>
          </div>
        </div>

        <Separator />

        {/* Quiet Metadata Readout */}
        <dl className="grid grid-cols-2 gap-x-3 gap-y-2 text-[11.5px]">
          <div>
            <dt className="text-muted-foreground">{t('inspector.updated')}</dt>
            <dd className="mt-0.5 font-medium text-foreground truncate">
              {formatter.format(item.timestamp)}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">{t('inspector.created')}</dt>
            <dd className="mt-0.5 font-medium text-foreground truncate">
              {formatter.format(item.firstTimestamp)}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">{t('inspector.copies')}</dt>
            <dd className="mt-0.5 font-medium tabular-nums text-foreground">
              {t('item.copyCount', { count: item.copyCount || 1 })}
            </dd>
          </div>
          {item.sourceApplication && (
            <div>
              <dt className="text-muted-foreground">{t('inspector.source')}</dt>
              <dd className="mt-0.5 font-medium text-foreground truncate">
                {item.sourceApplication}
              </dd>
            </div>
          )}
          {item.sourceWindowTitle && (
            <div className="col-span-2">
              <dt className="text-muted-foreground">{tx('来源窗口标题', 'Source Window')}</dt>
              <dd
                className="mt-0.5 font-medium text-foreground truncate"
                title={item.sourceWindowTitle}
              >
                {item.sourceWindowTitle}
              </dd>
            </div>
          )}
          {item.sourceUrl && (
            <div className="col-span-2 space-y-1.5 rounded-lg border border-border bg-foreground/[0.02] p-2.5">
              <div className="flex items-center gap-1.5 text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground">
                <Globe className="h-3 w-3" />
                <span>{tx('网页出处 (SourceURL)', 'Web Source')}</span>
              </div>
              <p className="break-all font-mono text-[11px] text-foreground/90 selectable-text">
                {item.sourceUrl}
              </p>
              <div className="flex items-center gap-1.5">
                <Button
                  type="button"
                  variant="secondary"
                  size="xs"
                  className="flex-1"
                  onClick={() =>
                    isTauriRuntime() && void clipmasterAPI.openExternalUrl(item.sourceUrl!)
                  }
                >
                  <ExternalLink className="h-3 w-3" />
                  <span>{tx('回跳原网页', 'Open source')}</span>
                </Button>
                {item.type !== 'image' && (
                  <Button
                    type="button"
                    variant="outline"
                    size="xs"
                    className="flex-1"
                    onClick={() => {
                      const label =
                        item.sourceWindowTitle || extractDomain(item.sourceUrl!) || item.sourceUrl!
                      const quoted = item.content
                        .trim()
                        .split(/\r?\n/)
                        .map((line) => `> ${line}`)
                        .join('\n')
                      const md = `${quoted}\n\n— [${label}](${item.sourceUrl})`
                      copyRawAndFlash(md, tx('已复制带出处 Markdown 引用', 'Copied Markdown quote'))
                    }}
                  >
                    <Copy className="h-3 w-3" />
                    <span>{tx('Markdown 引用', 'MD Quote')}</span>
                  </Button>
                )}
              </div>
            </div>
          )}
          {item.type !== 'image' && (
            <div>
              <dt className="text-muted-foreground">{tx('字符 / 行数', 'Chars / Lines')}</dt>
              <dd className="mt-0.5 font-medium tabular-nums text-foreground">
                {detailLoaded ? item.content.length : (item.contentLength ?? item.content.length)} /{' '}
                {lineCount}
              </dd>
            </div>
          )}
        </dl>
      </div>

      {/* Sticky Footer */}
      <div className="flex items-center gap-2 border-t border-border bg-background/50 px-4 py-3 shrink-0">
        <Button
          type="button"
          variant="primary"
          className="flex-1"
          onClick={() => {
            void copyItem(item.id).then((ok) => ok && notify(t('toast.copied'), 'success'))
          }}
        >
          {isCopied ? <Check className="h-4 w-4" /> : <Copy className="h-4 w-4" />}
          <span>{isCopied ? t('item.copied') : t('item.copy')}</span>
        </Button>

        {(item.html ||
          item.hasHtml ||
          item.rtf ||
          item.hasRtf ||
          (item.type !== 'image' && item.type !== 'file-list')) && (
          <Button
            type="button"
            variant="outline"
            onClick={() => {
              void copyItem(item.id, { plainTextOnly: true }).then(
                (ok) => ok && notify(t('toast.copiedPlain'), 'success'),
              )
            }}
            title={t('item.copyPlain')}
          >
            {tx('纯文本', 'Plain')}
          </Button>
        )}
      </div>
    </aside>
  )
})

ClipboardInspector.displayName = 'ClipboardInspector'
export default ClipboardInspector
