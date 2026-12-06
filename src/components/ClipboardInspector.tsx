import React, { memo, useEffect, useMemo, useState } from 'react'
import {
  Check,
  Code2,
  Copy,
  Download,
  Edit3,
  ExternalLink,
  FolderOpen,
  Heart,
  Layers,
  Pin,
  PinOff,
  RefreshCw,
  Save,
  ScanText,
  ShieldCheck,
  Sparkles,
  Tag,
  Trash2,
  Wand2,
  X,
} from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '../api/bridge'
import { cleanTrackingUrl, formatBytes, hasTemplateVariables, parseColorFormats } from '../utils/search'
import { useI18n } from '../i18n'
import ImagePreview from './ImagePreview'
import type { ImageInfoPayload, SmartActionPreview, TemplateRenderResult } from '../types/clipboard'

function renderSimpleMarkdown(md: string): React.ReactNode {
  return md.split('\n').map((line, i) => {
    if (line.startsWith('### '))
      return <h4 key={i} className="text-[13px] font-bold mt-2 mb-1">{line.slice(4)}</h4>
    if (line.startsWith('## '))
      return <h3 key={i} className="text-[14px] font-bold mt-2 mb-1">{line.slice(3)}</h3>
    if (line.startsWith('# '))
      return <h2 key={i} className="text-[15px] font-bold mt-2 mb-1">{line.slice(2)}</h2>
    if (/^\s*[-*]\s+/.test(line))
      return <li key={i} className="ml-4 list-disc text-[12.5px] leading-relaxed">{line.replace(/^\s*[-*]\s+/, '')}</li>
    if (!line.trim()) return <div key={i} className="h-2" />
    return <p key={i} className="text-[12.5px] leading-relaxed">{line}</p>
  })
}

const ClipboardInspector: React.FC = memo(() => {
  const history = useClipboardStore((s) => s.history)
  const selectedId = useClipboardStore((s) => s.selectedId)
  const copiedId = useClipboardStore((s) => s.copiedId)
  const copyItem = useClipboardStore((s) => s.copyItem)
  const copyRawText = useClipboardStore((s) => s.copyRawText)
  const runOcrForItem = useClipboardStore((s) => s.runOcrForItem)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const togglePin = useClipboardStore((s) => s.togglePin)
  const toggleFavorite = useClipboardStore((s) => s.toggleFavorite)
  const updateItem = useClipboardStore((s) => s.updateItem)
  const updateItemTags = useClipboardStore((s) => s.updateItemTags)
  const updateItemWorkspace = useClipboardStore((s) => s.updateItemWorkspace)
  const deleteItems = useClipboardStore((s) => s.deleteItems)
  const notify = useClipboardStore((s) => s.notify)
  const { t, typeLabel, language } = useI18n()

  const item = useMemo(() => history.find((e) => e.id === selectedId) ?? null, [history, selectedId])

  const [editing, setEditing] = useState(false)
  const [draftContent, setDraftContent] = useState('')
  const [tagInput, setTagInput] = useState('')
  const [wsInput, setWsInput] = useState('')
  const [mdMode, setMdMode] = useState<'raw' | 'preview'>('preview')
  const [imgInfo, setImgInfo] = useState<ImageInfoPayload | null>(null)
  const [ocrBusy, setOcrBusy] = useState(false)
  const [smartInsight, setSmartInsight] = useState<SmartActionPreview | null>(null)
  const [tplPreview, setTplPreview] = useState<TemplateRenderResult | null>(null)

  useEffect(() => {
    setEditing(false)
    setDraftContent(item?.content ?? '')
    setWsInput(item?.workspace ?? '')
    setImgInfo(null)
    setSmartInsight(null)
    setTplPreview(null)
    if (!item || !isTauriRuntime()) return

    let cancelled = false
    if (item.type === 'image' && item.imagePath) {
      void clipmasterAPI
        .getImageInfo(item.imagePath)
        .then((info) => !cancelled && setImgInfo(info))
        .catch(() => {})
    } else {
      if (hasTemplateVariables(item.content)) {
        void clipmasterAPI
          .renderTemplatePreview(item.content)
          .then((res) => !cancelled && setTplPreview(res))
          .catch(() => {})
      }
      void clipmasterAPI
        .getSmartActions(item.id)
        .then((list) => {
          if (cancelled) return
          const autoInsight = list.find((a) =>
            ['ts_to_local', 'jwt_decode_payload', 'base64_decode', 'url_clean', 'redact_copy'].includes(a.id),
          )
          setSmartInsight(autoInsight ?? null)
        })
        .catch(() => {})
    }
    return () => {
      cancelled = true
    }
  }, [item?.id])

  const formatter = useMemo(
    () => new Intl.DateTimeFormat(language, { dateStyle: 'medium', timeStyle: 'short' }),
    [language],
  )

  if (!item) {
    return (
      <aside
        className="w-[360px] shrink-0 flex flex-col items-center justify-center p-6 text-center"
        style={{
          background: 'var(--bg-rail)',
          borderLeft: '1px solid var(--border-divider)',
        }}
      >
        <div
          className="w-12 h-12 rounded-2xl flex items-center justify-center mb-3"
          style={{
            background: 'color-mix(in srgb, var(--color-primary) 12%, transparent)',
            color: 'var(--color-primary-light)',
          }}
        >
          <Sparkles size={22} />
        </div>
        <h3 className="text-[13.5px] font-semibold" style={{ color: 'var(--text-primary)' }}>
          {t('inspector.emptyTitle')}
        </h3>
        <p className="text-[11.5px] mt-1.5 leading-relaxed max-w-[240px]" style={{ color: 'var(--text-tertiary)' }}>
          {t('inspector.emptyDesc')}
        </p>
      </aside>
    )
  }

  const isCopied = copiedId === item.id
  const colorInfo = item.type === 'color' ? parseColorFormats(item.content) : null
  const prettyJson = (() => {
    if (item.type !== 'json') return null
    try {
      return JSON.stringify(JSON.parse(item.content), null, 2)
    } catch {
      return null
    }
  })()

  const addTag = () => {
    const clean = tagInput.trim().replace(/^#+/, '')
    if (!clean) return
    const next = [...(item.tags || []), clean]
    void updateItemTags(item.id, next)
    setTagInput('')
  }

  const removeTag = (tag: string) => {
    void updateItemTags(
      item.id,
      (item.tags || []).filter((t) => t !== tag),
    )
  }

  const saveEdit = async () => {
    if (!draftContent.trim()) return
    await updateItem(item.id, draftContent, item.tags || [])
    setEditing(false)
    notify(t('toast.saved'), 'success')
  }

  const saveWorkspace = () => {
    void updateItemWorkspace(item.id, wsInput)
    notify(t('toast.saved'), 'success')
  }

  return (
    <aside
      className="w-[368px] shrink-0 flex flex-col min-h-0"
      style={{
        background: 'var(--bg-rail)',
        borderLeft: '1px solid var(--border-divider)',
      }}
    >
      {/* Inspector Header */}
      <div
        className="px-4 py-3 flex items-center justify-between shrink-0"
        style={{ borderBottom: '1px solid var(--border-divider)' }}
      >
        <div>
          <span
            className="text-[10.5px] font-semibold uppercase tracking-wider"
            style={{ color: 'var(--color-primary-light)' }}
          >
            {typeLabel(item.type)}
          </span>
          <h2 className="text-[13.5px] font-semibold" style={{ color: 'var(--text-primary)' }}>
            {t('inspector.title')}
          </h2>
        </div>

        <div className="flex items-center gap-1">
          {item.type !== 'image' && item.type !== 'file-list' && (
            <button
              type="button"
              onClick={() => {
                setDraftContent(item.content)
                setEditing((v) => !v)
              }}
              className={`icon-action ${editing ? 'active' : ''}`}
              title={t('inspector.editContent')}
            >
              <Edit3 size={14} />
            </button>
          )}
          <button
            type="button"
            onClick={() => void togglePin(item.id)}
            className={`icon-action ${item.pinned ? 'active' : ''}`}
            title={item.pinned ? t('item.unpin') : t('item.pin')}
          >
            {item.pinned ? <PinOff size={14} /> : <Pin size={14} />}
          </button>
          <button
            type="button"
            onClick={() => void toggleFavorite(item.id)}
            className="icon-action"
            style={{ color: item.favorited ? 'var(--color-favorite)' : undefined }}
            title={item.favorited ? t('item.unfavorite') : t('item.favorite')}
          >
            <Heart size={14} fill={item.favorited ? 'currentColor' : 'none'} />
          </button>
          <button
            type="button"
            onClick={() => {
              void deleteItems([item.id]).then((count) => {
                if (count > 0) notify(t('toast.deleted', { count }), 'success', 'undo-delete')
              })
            }}
            className="icon-action danger"
            title={t('item.delete')}
          >
            <Trash2 size={14} />
          </button>
        </div>
      </div>

      {/* Scrollable Inspector Body */}
      <div className="flex-1 overflow-y-auto p-4 space-y-4">
        {/* Primary Action Buttons */}
        <div className="flex items-center gap-1.5 flex-wrap">
          <button
            type="button"
            onClick={() => {
              void copyItem(item.id).then((ok) => ok && notify(t('toast.copied'), 'success'))
            }}
            className="btn-primary flex-1"
          >
            {isCopied ? <Check size={14} /> : <Copy size={14} />}
            <span>{isCopied ? t('item.copied') : tplPreview?.isTemplate ? '渲染并复制' : t('item.copy')}</span>
          </button>

          {tplPreview?.isTemplate && (
            <button
              type="button"
              onClick={() => {
                void copyItem(item.id, { rawTemplate: true }).then((ok) => ok && notify('已复制原模板', 'success'))
              }}
              className="btn-secondary"
              title="按原样复制模板源码，不替换变量"
            >
              <span>原模板</span>
            </button>
          )}

          {(item.html || item.rtf) && (
            <button
              type="button"
              onClick={() => {
                void copyItem(item.id, { plainTextOnly: true }).then((ok) => ok && notify(t('toast.copiedPlain'), 'success'))
              }}
              className="btn-secondary"
              title={t('item.copyPlain')}
            >
              <span>纯文本</span>
            </button>
          )}

          {item.type !== 'image' && (
            <>
              <button
                type="button"
                onClick={() => setSmartActionItemId(item.id)}
                className="btn-secondary px-2.5"
                title="打开微型转换管道 (Tab)"
              >
                <Wand2 size={13.5} />
              </button>
              <button
                type="button"
                onClick={() => setRedactorModalItemId(item.id)}
                className="btn-secondary px-2.5"
                title="脱敏对比 / 一键脱敏复制 (Ctrl+Shift+R)"
              >
                <ShieldCheck size={13.5} />
              </button>
            </>
          )}
        </div>

        {/* Auto-Insight Card (Timestamp / JWT / Base64 / Sensitive Redactor) */}
        {smartInsight && item.type !== 'image' && (
          <div
            className="p-3 rounded-xl space-y-2"
            style={{
              background: 'color-mix(in srgb, var(--color-primary) 10%, var(--bg-surface))',
              border: '1px solid color-mix(in srgb, var(--color-primary) 30%, transparent)',
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] font-semibold flex items-center gap-1.5" style={{ color: 'var(--color-primary-light)' }}>
                <Sparkles size={12} />
                <span>{smartInsight.title}</span>
              </span>
              <button
                type="button"
                onClick={() => {
                  if (smartInsight.id === 'redact_copy') {
                    setRedactorModalItemId(item.id)
                  } else if (isTauriRuntime()) {
                    void clipmasterAPI
                      .runSmartAction({ itemId: item.id, actionId: smartInsight.id, pasteAfter: false })
                      .then((res) => notify(res.title, 'success'))
                  }
                }}
                className="btn-primary py-0.5 px-2 text-[10.5px]"
              >
                {smartInsight.id === 'redact_copy' ? '对比脱敏' : '一键复制'}
              </button>
            </div>
            <pre
              className="text-[11px] font-mono leading-relaxed whitespace-pre-wrap break-all max-h-28 overflow-auto p-2 rounded-lg selectable-text"
              style={{ background: 'var(--bg-input)', color: 'var(--text-primary)' }}
            >
              {smartInsight.preview}
            </pre>
          </div>
        )}

        {/* Live Dynamic Template Preview */}
        {tplPreview?.isTemplate && (
          <div
            className="p-3 rounded-xl space-y-1.5"
            style={{
              background: 'color-mix(in srgb, var(--color-warning) 10%, var(--bg-surface))',
              border: '1px solid color-mix(in srgb, var(--color-warning) 30%, transparent)',
            }}
          >
            <div className="text-[11px] font-semibold flex items-center justify-between" style={{ color: 'var(--color-warning)' }}>
              <span>动态模板实时预览</span>
              <span className="font-mono text-[10px] opacity-85">{tplPreview.variables.join(' ')}</span>
            </div>
            <pre
              className="text-[11px] font-mono leading-relaxed whitespace-pre-wrap break-all max-h-28 overflow-auto p-2 rounded-lg selectable-text"
              style={{ background: 'var(--bg-input)', color: 'var(--text-primary)' }}
            >
              {tplPreview.rendered}
            </pre>
          </div>
        )}

        {/* Type-Specific Interactive Preview */}
        {editing ? (
          <div className="space-y-2">
            <textarea
              value={draftContent}
              onChange={(e) => setDraftContent(e.target.value)}
              rows={8}
              className="w-full p-3 rounded-xl text-[12.5px] font-mono outline-none resize-y selectable-text"
              style={{
                background: 'var(--bg-input)',
                border: '1px solid color-mix(in srgb, var(--color-primary) 55%, transparent)',
                color: 'var(--text-primary)',
              }}
            />
            <div className="flex items-center justify-end gap-2">
              <button type="button" onClick={() => setEditing(false)} className="btn-secondary py-1.5">
                {t('inspector.cancelEdit')}
              </button>
              <button type="button" onClick={() => void saveEdit()} className="btn-primary py-1.5">
                <Save size={13} />
                <span>{t('inspector.saveEdit')}</span>
              </button>
            </div>
          </div>
        ) : colorInfo ? (
          <div className="space-y-2.5">
            <div
              className="h-24 rounded-xl flex items-end justify-between p-3 shadow-inner"
              style={{
                background: colorInfo.hex,
                border: '1px solid rgba(255,255,255,0.2)',
              }}
            >
              <span className="px-2 py-0.5 rounded-md text-[12px] font-mono font-bold bg-black/50 text-white backdrop-blur-sm">
                {colorInfo.hex}
              </span>
            </div>
            <div className="grid grid-cols-3 gap-1.5">
              {[
                { label: 'HEX', value: colorInfo.hex },
                { label: 'RGB', value: colorInfo.rgb },
                { label: 'HSL', value: colorInfo.hsl },
              ].map((fmt) => (
                <button
                  key={fmt.label}
                  type="button"
                  onClick={() => {
                    void copyRawText(fmt.value).then((ok) => ok && notify(`已复制 ${fmt.value}`, 'success'))
                  }}
                  className="p-2 rounded-lg text-left transition-all hover:brightness-110"
                  style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
                >
                  <div className="text-[9.5px] font-bold" style={{ color: 'var(--text-tertiary)' }}>
                    {fmt.label}
                  </div>
                  <div className="text-[11px] font-mono truncate mt-0.5" style={{ color: 'var(--text-primary)' }}>
                    {fmt.value}
                  </div>
                </button>
              ))}
            </div>
          </div>
        ) : item.type === 'image' ? (
          <div className="space-y-2.5">
            <div
              className="rounded-xl p-2 flex items-center justify-center overflow-hidden"
              style={{ background: 'var(--bg-input)', border: '1px solid var(--border-card)' }}
            >
              <ImagePreview imagePath={item.imagePath} size="detail" className="max-h-60 w-auto" />
            </div>
            <div className="flex items-center justify-between gap-2">
              {imgInfo && (
                <span className="text-[11px] tabular-nums" style={{ color: 'var(--text-tertiary)' }}>
                  {imgInfo.width} × {imgInfo.height} · {formatBytes(imgInfo.bytes)}
                </span>
              )}
              {item.imagePath && (
                <button
                  type="button"
                  onClick={() => {
                    void clipmasterAPI.saveImageAs(item.imagePath!).then((ok) => {
                      if (ok) notify('图片已保存', 'success')
                    })
                  }}
                  className="btn-secondary py-1.5 text-[11.5px] ml-auto"
                >
                  <Download size={13} />
                  <span>{t('item.saveImage')}</span>
                </button>
              )}
            </div>

            {/* Offline Windows OCR Text Panel */}
            <div
              className="p-3 rounded-xl space-y-2"
              style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11px] font-semibold flex items-center gap-1.5" style={{ color: 'var(--color-success)' }}>
                  <ScanText size={13} />
                  <span>图中文字 (Windows 离线 OCR)</span>
                </span>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    disabled={ocrBusy}
                    onClick={() => {
                      setOcrBusy(true)
                      void runOcrForItem(item.id)
                        .then((txt) => {
                          notify(txt.trim() ? '离线 OCR 识别完成' : '未检测到可读文字', txt.trim() ? 'success' : 'warning')
                        })
                        .catch((err) => notify(`识别失败: ${String(err)}`, 'danger'))
                        .finally(() => setOcrBusy(false))
                    }}
                    className="icon-action w-6 h-6"
                    title="重新离线识别图中文字"
                  >
                    <RefreshCw size={12} className={ocrBusy ? 'animate-spin' : ''} />
                  </button>
                  {item.ocrText?.trim() && (
                    <button
                      type="button"
                      onClick={() => {
                        void copyRawText(item.ocrText!).then((ok) => ok && notify('已一键复制图中文字', 'success'))
                      }}
                      className="btn-primary py-1 px-2 text-[10.5px]"
                    >
                      <Copy size={11} />
                      <span>一键复制文字</span>
                    </button>
                  )}
                </div>
              </div>
              {item.ocrText?.trim() ? (
                <pre
                  className="text-[11.5px] leading-relaxed whitespace-pre-wrap break-words max-h-40 overflow-auto p-2.5 rounded-lg selectable-text font-sans"
                  style={{ background: 'var(--bg-input)', color: 'var(--text-primary)' }}
                >
                  {item.ocrText}
                </pre>
              ) : (
                <div className="text-[11px]" style={{ color: 'var(--text-tertiary)' }}>
                  {ocrBusy ? '正在调用 Windows 原生离线 OCR...' : '暂无提取文字，点击右上角刷新图标可立即识别。'}
                </div>
              )}
            </div>
          </div>
        ) : item.type === 'file-list' && item.files?.length ? (
          <div className="space-y-1.5">
            {item.files.map((fp) => {
              const name = fp.split(/[\\/]/).pop() || fp
              return (
                <div
                  key={fp}
                  className="flex items-center justify-between gap-2 p-2.5 rounded-xl"
                  style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
                >
                  <div className="min-w-0">
                    <div className="text-[12px] font-medium truncate" style={{ color: 'var(--text-primary)' }}>
                      {name}
                    </div>
                    <div className="text-[10.5px] truncate font-mono" style={{ color: 'var(--text-tertiary)' }}>
                      {fp}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => isTauriRuntime() && void clipmasterAPI.showFileInFolder(fp)}
                    className="icon-action shrink-0"
                    title={t('item.showInFolder')}
                  >
                    <FolderOpen size={14} />
                  </button>
                </div>
              )
            })}
          </div>
        ) : (
          <div className="space-y-2">
            {/* Smart Type Actions Bar */}
            {item.type === 'link' && (
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => isTauriRuntime() && void clipmasterAPI.openExternalUrl(item.content)}
                  className="btn-secondary py-1.5 text-[11.5px] flex-1"
                >
                  <ExternalLink size={12.5} />
                  <span>{t('item.openLink')}</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const cleaned = cleanTrackingUrl(item.content)
                    void copyRawText(cleaned).then((ok) => ok && notify('已复制净化链接', 'success'))
                  }}
                  className="btn-secondary py-1.5 text-[11.5px] flex-1"
                >
                  <Sparkles size={12.5} />
                  <span>{t('item.cleanLink')}</span>
                </button>
              </div>
            )}

            {item.type === 'json' && prettyJson && (
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => {
                    void copyRawText(prettyJson).then((ok) => ok && notify('已复制格式化 JSON', 'success'))
                  }}
                  className="btn-secondary py-1.5 text-[11.5px] flex-1"
                >
                  <Code2 size={12.5} />
                  <span>{t('item.formatJson')}</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    try {
                      const min = JSON.stringify(JSON.parse(item.content))
                      void copyRawText(min).then((ok) => ok && notify('已复制压缩 JSON', 'success'))
                    } catch {
                      // ignore
                    }
                  }}
                  className="btn-secondary py-1.5 text-[11.5px] flex-1"
                >
                  <span>{t('item.minifyJson')}</span>
                </button>
              </div>
            )}

            {item.type === 'markdown' && (
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => setMdMode('preview')}
                  className={`pill-chip h-6 text-[11px] ${mdMode === 'preview' ? 'active' : ''}`}
                >
                  {t('inspector.rendered')}
                </button>
                <button
                  type="button"
                  onClick={() => setMdMode('raw')}
                  className={`pill-chip h-6 text-[11px] ${mdMode === 'raw' ? 'active' : ''}`}
                >
                  {t('inspector.raw')}
                </button>
              </div>
            )}

            {/* Main Content Box */}
            <div
              className="p-3 rounded-xl max-h-64 overflow-auto selectable-text"
              style={{
                background: 'var(--bg-input)',
                border: '1px solid var(--border-card)',
              }}
            >
              {item.type === 'markdown' && mdMode === 'preview' ? (
                <div style={{ color: 'var(--text-primary)' }}>{renderSimpleMarkdown(item.content)}</div>
              ) : (
                <pre
                  className={`text-[12px] leading-relaxed whitespace-pre-wrap break-words ${
                    item.type === 'code' || item.type === 'json' ? 'font-mono' : 'font-sans'
                  }`}
                  style={{ color: 'var(--text-primary)' }}
                >
                  {prettyJson ?? item.content}
                </pre>
              )}
            </div>
          </div>
        )}

        {/* Tags Editor */}
        <div
          className="p-3 rounded-xl space-y-2"
          style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
        >
          <div className="flex items-center gap-1.5 text-[11px] font-semibold" style={{ color: 'var(--text-secondary)' }}>
            <Tag size={12} />
            <span>{t('inspector.tags')}</span>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {(item.tags || []).map((tag) => (
              <span
                key={tag}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[11px] font-medium"
                style={{
                  background: 'color-mix(in srgb, var(--color-primary) 16%, transparent)',
                  color: 'var(--color-primary-light)',
                }}
              >
                #{tag}
                <button type="button" onClick={() => removeTag(tag)} className="hover:opacity-70">
                  <X size={10} />
                </button>
              </span>
            ))}
          </div>
          <input
            type="text"
            value={tagInput}
            onChange={(e) => setTagInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault()
                addTag()
              }
            }}
            placeholder="输入标签后按回车添加..."
            className="w-full px-2.5 py-1.5 rounded-lg text-[11.5px] outline-none selectable-text"
            style={{
              background: 'var(--bg-input)',
              border: '1px solid var(--border-card)',
              color: 'var(--text-primary)',
            }}
          />
        </div>

        {/* Workspace Assignment */}
        <div
          className="p-3 rounded-xl space-y-2"
          style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
        >
          <div className="flex items-center gap-1.5 text-[11px] font-semibold" style={{ color: 'var(--text-secondary)' }}>
            <Layers size={12} />
            <span>{t('inspector.workspace')}</span>
          </div>
          <div className="flex items-center gap-1.5">
            <input
              type="text"
              value={wsInput}
              onChange={(e) => setWsInput(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && saveWorkspace()}
              placeholder={t('inspector.workspacePlaceholder')}
              className="flex-1 min-w-0 px-2.5 py-1.5 rounded-lg text-[11.5px] outline-none selectable-text"
              style={{
                background: 'var(--bg-input)',
                border: '1px solid var(--border-card)',
                color: 'var(--text-primary)',
              }}
            />
            <button type="button" onClick={saveWorkspace} className="btn-secondary py-1.5 px-2.5 text-[11px]">
              保存
            </button>
          </div>
        </div>

        {/* Metadata Table */}
        <dl
          className="p-3 rounded-xl grid grid-cols-2 gap-2.5 text-[11px]"
          style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
        >
          <div>
            <dt style={{ color: 'var(--text-tertiary)' }}>{t('inspector.updated')}</dt>
            <dd className="font-medium mt-0.5" style={{ color: 'var(--text-primary)' }}>
              {formatter.format(item.timestamp)}
            </dd>
          </div>
          <div>
            <dt style={{ color: 'var(--text-tertiary)' }}>{t('inspector.copies')}</dt>
            <dd className="font-medium mt-0.5 tabular-nums" style={{ color: 'var(--text-primary)' }}>
              {item.copyCount || 1} 次
            </dd>
          </div>
          {item.sourceApplication && (
            <div>
              <dt style={{ color: 'var(--text-tertiary)' }}>{t('inspector.source')}</dt>
              <dd className="font-medium mt-0.5 truncate" style={{ color: 'var(--text-primary)' }}>
                {item.sourceApplication}
              </dd>
            </div>
          )}
          <div>
            <dt style={{ color: 'var(--text-tertiary)' }}>字符数</dt>
            <dd className="font-medium mt-0.5 tabular-nums" style={{ color: 'var(--text-primary)' }}>
              {item.content.length}
            </dd>
          </div>
        </dl>
      </div>
    </aside>
  )
})

ClipboardInspector.displayName = 'ClipboardInspector'
export default ClipboardInspector
