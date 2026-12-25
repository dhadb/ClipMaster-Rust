import React, { useEffect, useState } from 'react'
import { Copy, Download, Loader2, QrCode } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useTx } from '@/lib/text'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'

const QrCodeModal: React.FC = () => {
  const qrModalText = useClipboardStore((s) => s.qrModalText)
  const setQrModalText = useClipboardStore((s) => s.setQrModalText)
  const copyRawText = useClipboardStore((s) => s.copyRawText)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const [svg, setSvg] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!qrModalText) {
      setSvg(null)
      setError(null)
      return
    }
    let active = true
    setLoading(true)
    setError(null)
    if (!isTauriRuntime()) {
      setError(
        tx(
          '二维码本地生成仅在桌面端运行（零联网离线生成）',
          'Offline QR generation runs in the desktop app',
        ),
      )
      setLoading(false)
      return
    }
    void clipmasterAPI
      .generateQrSvg(qrModalText)
      .then((res) => {
        if (active) setSvg(res)
      })
      .catch((err) => {
        if (active) setError(String(err))
      })
      .finally(() => {
        if (active) setLoading(false)
      })
    return () => {
      active = false
    }
  }, [qrModalText, tx])

  const saveSvg = () => {
    if (!svg) return
    const blob = new Blob([svg], { type: 'image/svg+xml;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = `clipmaster-qr-${Date.now()}.svg`
    a.click()
    URL.revokeObjectURL(url)
    notify(tx('已导出二维码 SVG', 'Saved QR SVG'), 'success')
  }

  return (
    <Dialog open={Boolean(qrModalText)} onOpenChange={(open) => !open && setQrModalText(null)}>
      <DialogContent className="max-w-[380px] p-0 overflow-hidden">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <QrCode className="h-4 w-4 text-primary" />
            <span>{tx('离线二维码', 'Offline QR Code')}</span>
          </DialogTitle>
          <DialogDescription>
            {tx(
              '纯本地生成，手机扫码即可秒传文本或链接',
              'Generated locally — scan with your phone',
            )}
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col items-center gap-3 p-5">
          {loading ? (
            <div className="flex h-56 w-56 items-center justify-center rounded-xl border border-border bg-foreground/[0.03]">
              <Loader2 className="h-6 w-6 animate-spin text-primary" />
            </div>
          ) : error ? (
            <div className="flex h-40 w-full items-center justify-center rounded-xl border border-destructive/30 bg-destructive/10 p-4 text-center text-[12px] text-destructive">
              {error}
            </div>
          ) : svg ? (
            <img
              src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`}
              alt="QR Code"
              className="h-56 w-56 rounded-xl border border-border bg-white p-2 shadow-sm"
            />
          ) : null}

          {qrModalText && (
            <div className="max-h-20 w-full overflow-auto rounded-lg border border-border bg-foreground/[0.03] px-3 py-2 font-mono text-[11px] text-muted-foreground break-all selectable-text">
              {qrModalText}
            </div>
          )}
        </div>

        <DialogFooter>
          <Button type="button" variant="ghost" onClick={() => setQrModalText(null)}>
            {tx('关闭', 'Close')}
          </Button>
          {svg && (
            <Button type="button" variant="secondary" onClick={saveSvg}>
              <Download className="h-3.5 w-3.5" />
              <span>{tx('保存 SVG', 'Save SVG')}</span>
            </Button>
          )}
          {qrModalText && (
            <Button
              type="button"
              variant="primary"
              onClick={() => {
                void copyRawText(qrModalText).then((ok) => {
                  if (ok) notify(tx('已复制内容', 'Copied text'), 'success')
                })
              }}
            >
              <Copy className="h-3.5 w-3.5" />
              <span>{tx('复制文本', 'Copy')}</span>
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default QrCodeModal
