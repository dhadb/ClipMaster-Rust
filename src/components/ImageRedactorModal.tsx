import React, { useEffect, useMemo, useRef, useState } from 'react'
import { Copy, Eraser, ScanText, ShieldCheck, Trash2, Undo2, Zap } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useClipboardStore } from '@/store/clipboardStore'
import type { ImageMaskRegion, ImageMaskStyle } from '@/types/clipboard'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'

interface BoxItem extends ImageMaskRegion {
  id: string
  label?: string
}

const ImageRedactorModal: React.FC = () => {
  const itemId = useClipboardStore((s) => s.imageRedactorItemId)
  const setItemId = useClipboardStore((s) => s.setImageRedactorItemId)
  const history = useClipboardStore((s) => s.history)
  const vaultItems = useClipboardStore((s) => s.vaultItems)
  const applyHistoryDelta = useClipboardStore((s) => s.applyHistoryDelta)
  const loadVaultItems = useClipboardStore((s) => s.loadVaultItems)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const item = useMemo(
    () =>
      itemId
        ? (history.find((i) => i.id === itemId && i.type === 'image') ??
          vaultItems.find((i) => i.id === itemId && i.type === 'image') ??
          null)
        : null,
    [history, vaultItems, itemId],
  )

  const canvasRef = useRef<HTMLCanvasElement>(null)
  const imgRef = useRef<HTMLImageElement | null>(null)
  const [dataUrl, setDataUrl] = useState<string | null>(null)
  const [naturalSize, setNaturalSize] = useState({ w: 0, h: 0 })
  const [style, setStyle] = useState<ImageMaskStyle>('mosaic')
  const [boxes, setBoxes] = useState<BoxItem[]>([])
  const [draftBox, setDraftBox] = useState<ImageMaskRegion | null>(null)
  const [dragStart, setDragStart] = useState<{ x: number; y: number } | null>(null)
  const [saveAsNew, setSaveAsNew] = useState(true)
  const [detecting, setDetecting] = useState(false)
  const [applying, setApplying] = useState(false)

  useEffect(() => {
    setBoxes([])
    setDraftBox(null)
    setDragStart(null)
    setDataUrl(null)
    setNaturalSize({ w: 0, h: 0 })
    if (!item?.imagePath || !isTauriRuntime()) return
    let cancelled = false
    void clipmasterAPI
      .getImageDataUrl(item.imagePath, 'detail')
      .then((url) => {
        if (!cancelled && url) setDataUrl(url)
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [item?.id, item?.imagePath])

  useEffect(() => {
    if (!dataUrl) return
    let cancelled = false
    const img = new Image()
    img.onload = () => {
      if (cancelled) return
      imgRef.current = img
      setNaturalSize({ w: img.naturalWidth, h: img.naturalHeight })
    }
    img.src = dataUrl
    return () => {
      cancelled = true
      img.onload = null
    }
  }, [dataUrl])

  useEffect(() => {
    const canvas = canvasRef.current
    const img = imgRef.current
    if (!canvas || !img || naturalSize.w === 0 || naturalSize.h === 0) return
    canvas.width = naturalSize.w
    canvas.height = naturalSize.h
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    ctx.drawImage(img, 0, 0)

    const drawOverlay = (r: ImageMaskRegion, preview = false, label?: string) => {
      ctx.save()
      if (r.style === 'solid') {
        ctx.fillStyle = preview ? 'rgba(18, 20, 26, 0.72)' : 'rgba(18, 20, 26, 0.94)'
        ctx.fillRect(r.x, r.y, r.width, r.height)
      } else if (r.style === 'blur') {
        ctx.fillStyle = preview ? 'rgba(120, 140, 175, 0.35)' : 'rgba(90, 108, 138, 0.55)'
        ctx.fillRect(r.x, r.y, r.width, r.height)
      } else {
        // Mosaic checkerboard preview
        const step = Math.max(8, Math.min(18, Math.round(Math.min(r.width, r.height) / 5)))
        for (let y = r.y; y < r.y + r.height; y += step) {
          for (let x = r.x; x < r.x + r.width; x += step) {
            const alt = (Math.floor((x - r.x) / step) + Math.floor((y - r.y) / step)) % 2 === 0
            ctx.fillStyle = alt ? 'rgba(15, 23, 42, 0.78)' : 'rgba(71, 85, 105, 0.72)'
            ctx.fillRect(
              x,
              y,
              Math.min(step, r.x + r.width - x),
              Math.min(step, r.y + r.height - y),
            )
          }
        }
      }
      ctx.strokeStyle = preview ? '#6366f1' : '#ef4444'
      ctx.lineWidth = Math.max(2, Math.round(naturalSize.w / 400))
      ctx.strokeRect(r.x, r.y, r.width, r.height)
      if (label) {
        ctx.font = `bold ${Math.max(12, Math.round(naturalSize.w / 70))}px sans-serif`
        ctx.fillStyle = '#ef4444'
        ctx.fillText(label, r.x + 4, Math.max(14, r.y - 4))
      }
      ctx.restore()
    }

    for (const b of boxes) drawOverlay(b, false, b.label)
    if (draftBox) drawOverlay(draftBox, true)
  }, [boxes, draftBox, naturalSize])

  const getCanvasPoint = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current
    if (!canvas) return null
    const rect = canvas.getBoundingClientRect()
    if (rect.width === 0 || rect.height === 0) return null
    const x = Math.round(((e.clientX - rect.left) / rect.width) * canvas.width)
    const y = Math.round(((e.clientY - rect.top) / rect.height) * canvas.height)
    return {
      x: Math.max(0, Math.min(canvas.width, x)),
      y: Math.max(0, Math.min(canvas.height, y)),
    }
  }

  const onMouseDown = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const pt = getCanvasPoint(e)
    if (!pt) return
    // Clicking inside an existing box removes it cleanly.
    const hitIdx = [...boxes]
      .reverse()
      .findIndex(
        (b) => pt.x >= b.x && pt.x <= b.x + b.width && pt.y >= b.y && pt.y <= b.y + b.height,
      )
    if (hitIdx >= 0 && !e.shiftKey) {
      const realIdx = boxes.length - 1 - hitIdx
      setBoxes((prev) => prev.filter((_, idx) => idx !== realIdx))
      return
    }
    setDragStart(pt)
    setDraftBox({ x: pt.x, y: pt.y, width: 0, height: 0, style })
  }

  const onMouseMove = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (!dragStart) return
    const pt = getCanvasPoint(e)
    if (!pt) return
    setDraftBox({
      x: Math.min(dragStart.x, pt.x),
      y: Math.min(dragStart.y, pt.y),
      width: Math.abs(pt.x - dragStart.x),
      height: Math.abs(pt.y - dragStart.y),
      style,
    })
  }

  const onMouseUp = () => {
    if (!dragStart || !draftBox) {
      setDragStart(null)
      setDraftBox(null)
      return
    }
    if (draftBox.width >= 6 && draftBox.height >= 6) {
      setBoxes((prev) => [...prev, { ...draftBox, id: `${Date.now()}-${Math.random()}` }])
    }
    setDragStart(null)
    setDraftBox(null)
  }

  const runAutoDetect = async () => {
    if (!item || !isTauriRuntime() || detecting) return
    setDetecting(true)
    try {
      const regions = await clipmasterAPI.detectImageSensitiveRegions(item.id)
      if (regions.length === 0) {
        notify(tx('未在截图中检测到敏感文字区域', 'No sensitive text regions detected'), 'neutral')
        return
      }
      setBoxes((prev) => [
        ...prev,
        ...regions.map((r, i) => ({
          id: `ocr-${Date.now()}-${i}`,
          label: r.label,
          x: r.x,
          y: r.y,
          width: r.width,
          height: r.height,
          style,
        })),
      ])
      notify(
        tx(`已自动标记 ${regions.length} 处敏感区域`, `Auto-masked ${regions.length} region(s)`),
        'success',
      )
    } catch (err) {
      notify(`${tx('自动检测失败', 'Auto-detect failed')}: ${String(err)}`, 'danger')
    } finally {
      setDetecting(false)
    }
  }

  const applyRedaction = async (pasteAfter: boolean) => {
    if (!item || !isTauriRuntime() || boxes.length === 0 || applying) return
    setApplying(true)
    try {
      const res = await clipmasterAPI.applyImageRedaction({
        itemId: item.id,
        regions: boxes.map(({ x, y, width, height, style: st }) => ({
          x,
          y,
          width,
          height,
          style: st,
        })),
        saveAsNew,
        pasteAfter,
      })
      if (res.newItemId) {
        applyHistoryDelta(res.delta)
        if (item.vault) {
          void loadVaultItems()
        }
      }
      setItemId(null)
      notify(
        res.pasted
          ? tx('截图已打码并直接粘贴', 'Redacted image pasted')
          : tx('截图已打码并复制（原图未修改）', 'Redacted image copied (original preserved)'),
        'success',
      )
    } catch (err) {
      notify(`${tx('打码失败', 'Redaction failed')}: ${String(err)}`, 'danger')
    } finally {
      setApplying(false)
    }
  }

  if (!item) return null

  return (
    <Dialog open={Boolean(item)} onOpenChange={(open) => !open && setItemId(null)}>
      <DialogContent className="max-w-[900px] max-h-[88vh] flex flex-col p-0 overflow-hidden">
        <DialogHeader className="pr-12">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2.5">
              <span className="flex h-8 w-8 items-center justify-center rounded-lg bg-success/15 text-success">
                <ShieldCheck className="h-4 w-4" />
              </span>
              <div>
                <DialogTitle className="flex items-center gap-2">
                  <span>{tx('截图局部打码工作室', 'Screenshot Redaction Studio')}</span>
                  <Badge variant={boxes.length > 0 ? 'warning' : 'subtle'}>
                    {tx(`${boxes.length} 处遮罩`, `${boxes.length} mask(s)`)}
                  </Badge>
                </DialogTitle>
                <p className="mt-0.5 text-[11px] font-normal text-muted-foreground">
                  {tx(
                    '鼠标拖拽框选打码，点击已有遮罩移除；原截图始终无损保留',
                    'Drag to mask, click a mask to remove; original image is never modified',
                  )}
                </p>
              </div>
            </div>
          </div>
        </DialogHeader>

        {/* Toolbar */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-surface/50 px-5 py-2">
          <div className="flex items-center gap-1.5">
            {(['mosaic', 'blur', 'solid'] as ImageMaskStyle[]).map((st) => (
              <button
                key={st}
                type="button"
                onClick={() => setStyle(st)}
                className={cn(
                  'h-7 rounded-md px-2.5 text-[11.5px] font-medium border transition-colors',
                  style === st
                    ? 'border-transparent bg-primary text-primary-foreground'
                    : 'border-border bg-foreground/[0.04] text-muted-foreground hover:text-foreground',
                )}
              >
                {st === 'mosaic'
                  ? tx('马赛克', 'Mosaic')
                  : st === 'blur'
                    ? tx('模糊', 'Blur')
                    : tx('纯黑遮罩', 'Solid')}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1.5">
            <Button
              type="button"
              variant="secondary"
              size="xs"
              disabled={detecting}
              onClick={() => void runAutoDetect()}
            >
              <ScanText className="h-3.5 w-3.5 text-success" />
              <span>
                {detecting
                  ? tx('识别中…', 'Scanning…')
                  : tx('自动检测敏感文字 (OCR)', 'Auto-detect sensitive (OCR)')}
              </span>
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              disabled={boxes.length === 0}
              onClick={() => setBoxes((prev) => prev.slice(0, -1))}
            >
              <Undo2 className="h-3.5 w-3.5" />
              <span>{tx('撤销', 'Undo')}</span>
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              disabled={boxes.length === 0}
              onClick={() => setBoxes([])}
            >
              <Trash2 className="h-3.5 w-3.5" />
              <span>{tx('清空', 'Clear')}</span>
            </Button>
          </div>
        </div>

        {/* Canvas Workspace */}
        <div className="flex-1 min-h-[260px] overflow-auto checkerboard-bg flex items-center justify-center p-4">
          {dataUrl ? (
            <canvas
              ref={canvasRef}
              onMouseDown={onMouseDown}
              onMouseMove={onMouseMove}
              onMouseUp={onMouseUp}
              onMouseLeave={onMouseUp}
              className="max-w-full max-h-[54vh] rounded border border-border shadow-md cursor-crosshair select-none"
            />
          ) : (
            <div className="flex items-center gap-2 text-[12px] text-muted-foreground">
              <Eraser className="h-4 w-4" />
              <span>{tx('正在加载高清原图...', 'Loading image...')}</span>
            </div>
          )}
        </div>

        <DialogFooter className="justify-between">
          <label className="flex cursor-pointer items-center gap-2 text-[12px] text-foreground">
            <Checkbox checked={saveAsNew} onCheckedChange={(v) => setSaveAsNew(Boolean(v))} />
            <span>{tx('另存为新历史条目', 'Save as new history item')}</span>
          </label>
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={boxes.length === 0 || applying}
              onClick={() => void applyRedaction(false)}
            >
              <Copy className="h-3.5 w-3.5" />
              <span>{tx('复制打码图', 'Copy Redacted')}</span>
            </Button>
            {viewMode === 'quick' && (
              <Button
                type="button"
                variant="primary"
                size="sm"
                disabled={boxes.length === 0 || applying}
                onClick={() => void applyRedaction(true)}
              >
                <Zap className="h-3.5 w-3.5" />
                <span>{tx('打码并粘贴', 'Redact & Paste')}</span>
              </Button>
            )}
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default ImageRedactorModal
