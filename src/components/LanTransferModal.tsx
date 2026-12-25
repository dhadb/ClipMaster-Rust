import React, { useEffect, useState } from 'react'
import { Check, Copy, Loader2, Smartphone, Square } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type { LanTransferStatus } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'

interface Props {
  open: boolean
  itemId?: string | null
  onClose: () => void
}

const LanTransferModal: React.FC<Props> = ({ open, itemId, onClose }) => {
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()
  const [status, setStatus] = useState<LanTransferStatus | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [copiedUrl, setCopiedUrl] = useState(false)

  useEffect(() => {
    if (!open) return
    if (!isTauriRuntime()) {
      setError(tx('仅在桌面端运行时可用', 'Available in desktop app only'))
      return
    }
    let active = true
    setLoading(true)
    setError(null)
    void clipmasterAPI
      .startLanTransfer(itemId ?? undefined)
      .then((st) => {
        if (active) setStatus(st)
      })
      .catch((err) => {
        if (active) setError(String(err))
      })
      .finally(() => {
        if (active) setLoading(false)
      })

    const timer = window.setInterval(() => {
      void clipmasterAPI
        .getLanTransferStatus()
        .then((st) => {
          if (active) setStatus(st)
        })
        .catch(() => {})
    }, 2000)

    return () => {
      active = false
      window.clearInterval(timer)
      void clipmasterAPI.stopLanTransfer().catch(() => {})
    }
  }, [open, itemId, tx])

  const copyUrl = () => {
    if (!status?.url) return
    void navigator.clipboard
      .writeText(status.url)
      .then(() => {
        setCopiedUrl(true)
        notify(tx('已复制临时链接', 'Copied temporary URL'), 'success')
        setTimeout(() => setCopiedUrl(false), 1200)
      })
      .catch(() => {
        notify(tx('复制链接失败，请手动复制', 'Failed to copy URL'), 'warning')
      })
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-[400px] p-0 overflow-hidden">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Smartphone className="h-4 w-4 text-primary" />
            <span>{tx('手机扫码局域网快传', 'LAN Transfer (QR)')}</span>
          </DialogTitle>
          <DialogDescription>
            {tx(
              '严格零常驻端口：仅在此弹窗打开期间启动一次性令牌服务，关闭即停服',
              'Zero persistent ports: temporary token-gated HTTP server stops immediately on close',
            )}
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col items-center gap-3 p-5">
          {loading ? (
            <div className="flex h-52 w-52 items-center justify-center rounded-xl border border-border bg-foreground/[0.03]">
              <Loader2 className="h-6 w-6 animate-spin text-primary" />
            </div>
          ) : error ? (
            <div className="w-full rounded-xl border border-destructive/30 bg-destructive/10 p-4 text-center text-[12px] text-destructive">
              {error}
            </div>
          ) : status?.running && status.qrSvg ? (
            <>
              <img
                src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(status.qrSvg)}`}
                alt="LAN Transfer QR"
                className="h-52 w-52 rounded-xl border border-border bg-white p-2 shadow-sm"
              />
              <div className="flex flex-wrap items-center justify-center gap-2">
                <Badge variant="success">
                  {tx('临时服务运行中', 'Server live')} :{status.port}
                </Badge>
                <Badge variant="subtle">
                  {tx(`已接收 ${status.receivedCount} 条`, `${status.receivedCount} received`)}
                </Badge>
              </div>
              {status.url && (
                <div className="flex w-full items-center gap-1.5 rounded-lg border border-border bg-foreground/[0.03] px-2.5 py-1.5">
                  <code className="flex-1 truncate font-mono text-[10.5px] text-muted-foreground">
                    {status.url}
                  </code>
                  <Button type="button" variant="ghost" size="icon-xs" onClick={copyUrl}>
                    {copiedUrl ? (
                      <Check className="h-3.5 w-3.5 text-success" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" />
                    )}
                  </Button>
                </div>
              )}
              {status.sharedPreview && (
                <div className="w-full rounded-lg border border-border bg-foreground/[0.02] px-3 py-2 text-[11px] text-muted-foreground">
                  <span className="font-semibold text-foreground">
                    {tx('当前分享：', 'Sharing: ')}
                  </span>
                  <span className="break-all">{status.sharedPreview}</span>
                </div>
              )}
            </>
          ) : (
            <div className="text-[12px] text-muted-foreground">
              {tx('服务已停止', 'Server stopped')}
            </div>
          )}
        </div>

        <DialogFooter>
          <Button type="button" variant="secondary" onClick={onClose}>
            <Square className="h-3 w-3" />
            <span>{tx('关闭并停服', 'Close & Stop')}</span>
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default LanTransferModal
