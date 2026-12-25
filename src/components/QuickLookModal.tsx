import React, { useEffect } from 'react'
import { Copy, ScanText, ShieldCheck, Wand2, Zap } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
import { isLightTheme, resolveTheme } from '@/lib/theme'
import { typeMeta } from '@/lib/typeMeta'
import { Button } from '@/components/ui/button'
import { CodeBlock } from '@/components/ui/code-block'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import ImagePreview from './ImagePreview'

const QuickLookModal: React.FC = () => {
  const quickLookId = useClipboardStore((s) => s.quickLookId)
  const setQuickLookId = useClipboardStore((s) => s.setQuickLookId)
  const history = useClipboardStore((s) => s.history)
  const vaultItems = useClipboardStore((s) => s.vaultItems)
  const itemDetails = useClipboardStore((s) => s.itemDetails)
  const ensureItemDetail = useClipboardStore((s) => s.ensureItemDetail)
  const copyItem = useClipboardStore((s) => s.copyItem)
  const copyRawText = useClipboardStore((s) => s.copyRawText)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const setImageRedactorItemId = useClipboardStore((s) => s.setImageRedactorItemId)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const themeSetting = useClipboardStore((s) => s.settings.theme)
  const notify = useClipboardStore((s) => s.notify)
  const { t, typeLabel } = useI18n()
  const tx = useTx()

  const summaryItem = quickLookId
    ? (history.find((i) => i.id === quickLookId) ??
      vaultItems.find((i) => i.id === quickLookId) ??
      null)
    : null
  const item = summaryItem ? (itemDetails[summaryItem.id] ?? summaryItem) : null

  useEffect(() => {
    if (summaryItem && (summaryItem.contentTruncated || summaryItem.ocrTruncated)) {
      void ensureItemDetail(summaryItem.id)
    }
  }, [summaryItem, ensureItemDetail])
  const isLight = isLightTheme(
    resolveTheme(themeSetting, window.matchMedia('(prefers-color-scheme: dark)').matches),
  )

  useEffect(() => {
    if (!item) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === ' ') {
        e.preventDefault()
        setQuickLookId(null)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [item, setQuickLookId])

  if (!item) return null

  const meta = typeMeta(item.type)
  const prettyJson = (() => {
    if (item.type !== 'json') return null
    try {
      return JSON.stringify(JSON.parse(item.content), null, 2)
    } catch {
      return null
    }
  })()

  return (
    <Dialog open={Boolean(item)} onOpenChange={(open) => !open && setQuickLookId(null)}>
      <DialogContent className="max-w-[680px] max-h-[84vh] flex flex-col p-0 overflow-hidden">
        <DialogHeader className="pr-12">
          <div className="flex items-center gap-2.5">
            <span
              className="flex h-7 w-7 items-center justify-center rounded-md shrink-0"
              style={{
                background: `color-mix(in srgb, ${meta.color} 14%, transparent)`,
                color: meta.color,
              }}
            >
              <meta.Icon className="h-3.5 w-3.5" strokeWidth={1.75} />
            </span>
            <DialogTitle className="flex items-center gap-2 min-w-0">
              <span>{typeLabel(item.type)}</span>
              <span className="text-[12px] font-normal text-muted-foreground truncate">
                {item.workspace || item.sourceApplication || tx('剪贴板速览', 'Quick Look')}
              </span>
            </DialogTitle>
          </div>
        </DialogHeader>

        <div className="flex-1 overflow-auto p-5 selectable-text">
          {item.type === 'image' ? (
            <div className="space-y-3">
              <div className="checkerboard-bg flex justify-center rounded-lg border border-border p-4">
                <ImagePreview
                  imagePath={item.imagePath}
                  size="detail"
                  className="max-h-[48vh] w-auto"
                />
              </div>
              {item.ocrText?.trim() && (
                <div className="rounded-lg border border-border bg-foreground/[0.02] p-3 space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-[11px] font-semibold text-success">
                      <ScanText className="h-3.5 w-3.5" />
                      <span>{tx('离线 OCR 识别文字', 'Extracted OCR Text')}</span>
                    </span>
                    <Button
                      type="button"
                      variant="secondary"
                      size="xs"
                      onClick={() => {
                        void copyRawText(item.ocrText!).then(
                          (ok) => ok && notify(tx('已复制图中文字', 'Copied OCR text'), 'success'),
                        )
                      }}
                    >
                      <Copy className="h-3 w-3" />
                      <span>{tx('复制图中文字', 'Copy OCR')}</span>
                    </Button>
                  </div>
                  <pre className="max-h-36 overflow-auto whitespace-pre-wrap break-words font-sans text-[12px] leading-relaxed text-foreground">
                    {item.ocrText}
                  </pre>
                </div>
              )}
            </div>
          ) : item.type === 'code' || item.type === 'json' ? (
            <CodeBlock
              code={prettyJson ?? item.content}
              itemType={item.type}
              isLight={isLight}
              maxHeight={420}
            />
          ) : (
            <pre className="whitespace-pre-wrap break-words font-sans text-[13px] leading-[1.65] text-foreground">
              {item.content}
            </pre>
          )}
        </div>

        <DialogFooter className="justify-between">
          <span className="text-[11px] text-muted-foreground">
            {tx('按 Space 或 Esc 关闭速览', 'Press Space or Esc to close')}
          </span>
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => {
                setQuickLookId(null)
                setSmartActionItemId(item.id)
              }}
            >
              <Wand2 className="h-3.5 w-3.5 text-primary" />
              <span>{tx('智能转换', 'Actions')}</span>
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => {
                setQuickLookId(null)
                if (item.type === 'image') setImageRedactorItemId(item.id)
                else setRedactorModalItemId(item.id)
              }}
            >
              <ShieldCheck className="h-3.5 w-3.5 text-success" />
              <span>{item.type === 'image' ? tx('打码', 'Mask') : tx('脱敏', 'Redact')}</span>
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => {
                void copyItem(item.id, { plainTextOnly: true }).then((ok) => {
                  if (ok) notify(t('toast.copiedPlain'), 'success')
                  setQuickLookId(null)
                })
              }}
            >
              {t('item.copyPlain')}
            </Button>
            <Button
              type="button"
              variant="primary"
              size="sm"
              onClick={() => {
                void copyItem(item.id, { pasteAfterCopy: viewMode === 'quick' }).then((ok) => {
                  if (ok && viewMode !== 'quick') notify(t('toast.copied'), 'success')
                  setQuickLookId(null)
                })
              }}
            >
              {viewMode === 'quick' ? (
                <Zap className="h-3.5 w-3.5" />
              ) : (
                <Copy className="h-3.5 w-3.5" />
              )}
              <span>{viewMode === 'quick' ? t('item.paste') : t('item.copy')}</span>
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default QuickLookModal
