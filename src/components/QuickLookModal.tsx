import React, { useEffect } from 'react'
import { Copy, ScanText, ShieldCheck, Wand2, X, Zap } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'
import ImagePreview from './ImagePreview'

const QuickLookModal: React.FC = () => {
  const quickLookId = useClipboardStore((s) => s.quickLookId)
  const setQuickLookId = useClipboardStore((s) => s.setQuickLookId)
  const history = useClipboardStore((s) => s.history)
  const copyItem = useClipboardStore((s) => s.copyItem)
  const copyRawText = useClipboardStore((s) => s.copyRawText)
  const runOcrForItem = useClipboardStore((s) => s.runOcrForItem)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const notify = useClipboardStore((s) => s.notify)
  const { t, typeLabel } = useI18n()

  const item = quickLookId ? history.find((i) => i.id === quickLookId) ?? null : null

  useEffect(() => {
    if (!item) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' || e.key === ' ') {
        e.preventDefault()
        setQuickLookId(null)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [item, setQuickLookId])

  if (!item) return null

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-5"
      style={{ background: 'rgba(0,0,0,0.58)', backdropFilter: 'blur(8px)' }}
      onMouseDown={(e) => e.target === e.currentTarget && setQuickLookId(null)}
    >
      <div
        className="w-full max-w-xl max-h-[82vh] flex flex-col rounded-2xl overflow-hidden animate-fade-up"
        style={{
          background: 'var(--bg-elevated)',
          border: '1px solid var(--border-card-hover)',
          boxShadow: 'var(--shadow-popover)',
        }}
      >
        <div
          className="px-4 py-3 flex items-center justify-between shrink-0"
          style={{ borderBottom: '1px solid var(--border-divider)' }}
        >
          <div className="flex items-center gap-2">
            <span
              className="px-2 py-0.5 rounded-md text-[11px] font-semibold"
              style={{
                background: 'color-mix(in srgb, var(--color-primary) 18%, transparent)',
                color: 'var(--color-primary-light)',
              }}
            >
              {typeLabel(item.type)}
            </span>
            <span className="text-[12px]" style={{ color: 'var(--text-tertiary)' }}>
              {item.workspace || item.sourceApplication || '剪贴板速览'}
            </span>
          </div>
          <button type="button" onClick={() => setQuickLookId(null)} className="icon-action">
            <X size={16} />
          </button>
        </div>

        <div className="flex-1 overflow-auto p-4 selectable-text space-y-3">
          {item.type === 'image' ? (
            <>
              <div className="flex justify-center">
                <ImagePreview imagePath={item.imagePath} size="detail" className="max-h-[48vh] w-auto" />
              </div>
              {item.ocrText?.trim() && (
                <div
                  className="p-3 rounded-xl space-y-1.5"
                  style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
                >
                  <div className="text-[11px] font-semibold flex items-center gap-1.5" style={{ color: 'var(--color-success)' }}>
                    <ScanText size={13} />
                    <span>图中文字 (离线 OCR)</span>
                  </div>
                  <pre className="text-[12px] leading-relaxed whitespace-pre-wrap break-words font-sans" style={{ color: 'var(--text-primary)' }}>
                    {item.ocrText}
                  </pre>
                </div>
              )}
            </>
          ) : (
            <pre
              className={`text-[12.5px] leading-relaxed whitespace-pre-wrap break-words ${
                item.type === 'code' || item.type === 'json' ? 'font-mono' : 'font-sans'
              }`}
              style={{ color: 'var(--text-primary)' }}
            >
              {item.content}
            </pre>
          )}
        </div>

        <div
          className="px-4 py-2.5 flex items-center justify-between shrink-0"
          style={{ borderTop: '1px solid var(--border-divider)', background: 'var(--bg-surface)' }}
        >
          <span className="text-[11px]" style={{ color: 'var(--text-tertiary)' }}>
            按 Space 或 Esc 关闭速览
          </span>
          <div className="flex items-center gap-2">
            {item.type === 'image' ? (
              <button
                type="button"
                onClick={() => {
                  if (item.ocrText?.trim()) {
                    void copyRawText(item.ocrText).then((ok) => {
                      if (ok) notify('已一键复制图中文字', 'success')
                      setQuickLookId(null)
                    })
                  } else {
                    void runOcrForItem(item.id).then((txt) => {
                      if (txt.trim()) {
                        void copyRawText(txt).then((ok) => ok && notify('识别完成，已复制图中文字', 'success'))
                      } else {
                        notify('未识别到可读文字', 'warning')
                      }
                    })
                  }
                }}
                className="btn-secondary py-1.5 text-[11.5px]"
              >
                <ScanText size={13} />
                <span>一键复制图中文字</span>
              </button>
            ) : (
              <>
                <button
                  type="button"
                  onClick={() => {
                    const id = item.id
                    setQuickLookId(null)
                    setSmartActionItemId(id)
                  }}
                  className="btn-secondary py-1.5 text-[11.5px]"
                >
                  <Wand2 size={13} />
                  <span>Tab 转换</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const id = item.id
                    setQuickLookId(null)
                    setRedactorModalItemId(id)
                  }}
                  className="btn-secondary py-1.5 text-[11.5px]"
                >
                  <ShieldCheck size={13} />
                  <span>脱敏对比</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    void copyItem(item.id, { plainTextOnly: true }).then((ok) => {
                      if (ok) notify(t('toast.copiedPlain'), 'success')
                      setQuickLookId(null)
                    })
                  }}
                  className="btn-secondary py-1.5 text-[11.5px]"
                >
                  <span>复制纯文本</span>
                </button>
              </>
            )}
            <button
              type="button"
              onClick={() => {
                void copyItem(item.id, { pasteAfterCopy: viewMode === 'quick' }).then((ok) => {
                  if (ok && viewMode !== 'quick') notify(t('toast.copied'), 'success')
                  setQuickLookId(null)
                })
              }}
              className="btn-primary py-1.5 text-[11.5px]"
            >
              {viewMode === 'quick' ? <Zap size={13} /> : <Copy size={13} />}
              <span>{viewMode === 'quick' ? t('item.paste') : t('item.copy')}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  )
}

export default QuickLookModal
