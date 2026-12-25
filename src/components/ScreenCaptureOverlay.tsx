import React, { useEffect, useRef, useState } from 'react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type { ScreenCaptureMode } from '@/types/clipboard'

interface Rect {
  x: number
  y: number
  w: number
  h: number
}

const MODES: Array<{ id: ScreenCaptureMode; zh: string; en: string }> = [
  { id: 'ocr', zh: '识字', en: 'OCR' },
  { id: 'pin', zh: '贴图', en: 'Pin' },
  { id: 'eyedropper', zh: '取色', en: 'Pick' },
  { id: 'qr', zh: '扫码', en: 'QR' },
  { id: 'redact', zh: '打码', en: 'Mask' },
]

function toHex(r: number, g: number, b: number): string {
  return `#${[r, g, b]
    .map((v) => v.toString(16).padStart(2, '0'))
    .join('')
    .toUpperCase()}`
}

const ScreenCaptureOverlay: React.FC = () => {
  const params = new URLSearchParams(window.location.search)
  const rawMode = params.get('mode')
  const initialMode: ScreenCaptureMode =
    rawMode === 'qr' || rawMode === 'redact' || rawMode === 'pin' || rawMode === 'eyedropper'
      ? rawMode
      : 'ocr'
  const langParam = params.get('lang')
  const isEn =
    langParam === 'en' || (langParam !== 'zh' && navigator.language.toLowerCase().startsWith('en'))

  const [mode, setMode] = useState<ScreenCaptureMode>(initialMode)
  const [bgUrl, setBgUrl] = useState<string | null>(null)
  const [rect, setRect] = useState<Rect | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const [cursor, setCursor] = useState<{ x: number; y: number } | null>(null)
  const [pickedHex, setPickedHex] = useState('#000000')
  const [pickedRgb, setPickedRgb] = useState('rgb(0, 0, 0)')
  const startRef = useRef<{ x: number; y: number } | null>(null)
  const sampleCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const loupeCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const imgMetaRef = useRef<{ w: number; h: number }>({ w: 0, h: 0 })

  useEffect(() => {
    if (!isTauriRuntime()) return
    void clipmasterAPI
      .getCapturePreview()
      .then((url) => setBgUrl(url))
      .catch(() => void clipmasterAPI.cancelScreenCapture())
  }, [])

  // Decode screenshot into an offscreen canvas for pixel-accurate eyedropper & loupe
  useEffect(() => {
    if (!bgUrl) return
    const img = new Image()
    img.onload = () => {
      const c = document.createElement('canvas')
      c.width = img.naturalWidth
      c.height = img.naturalHeight
      const ctx = c.getContext('2d', { willReadFrequently: true })
      if (!ctx) return
      ctx.drawImage(img, 0, 0)
      sampleCanvasRef.current = c
      imgMetaRef.current = { w: img.naturalWidth, h: img.naturalHeight }
    }
    img.src = bgUrl
  }, [bgUrl])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        if (isTauriRuntime()) void clipmasterAPI.cancelScreenCapture()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const updateLoupe = (clientX: number, clientY: number) => {
    const src = sampleCanvasRef.current
    const loupe = loupeCanvasRef.current
    const { w, h } = imgMetaRef.current
    if (!src || !w || !h) return
    const sx = Math.max(
      0,
      Math.min(w - 1, Math.round((clientX / Math.max(1, window.innerWidth)) * (w - 1))),
    )
    const sy = Math.max(
      0,
      Math.min(h - 1, Math.round((clientY / Math.max(1, window.innerHeight)) * (h - 1))),
    )
    const sctx = src.getContext('2d', { willReadFrequently: true })
    if (!sctx) return
    const px = sctx.getImageData(sx, sy, 1, 1).data
    setPickedHex(toHex(px[0], px[1], px[2]))
    setPickedRgb(`rgb(${px[0]}, ${px[1]}, ${px[2]})`)

    if (!loupe) return
    const lctx = loupe.getContext('2d')
    if (!lctx) return
    const grid = 11
    const half = 5
    const cell = 10
    lctx.imageSmoothingEnabled = false
    lctx.fillStyle = '#000'
    lctx.fillRect(0, 0, grid * cell, grid * cell)
    const srcX = Math.max(0, sx - half)
    const srcY = Math.max(0, sy - half)
    const srcW = Math.max(1, Math.min(w - srcX, sx + half + 1 - srcX))
    const srcH = Math.max(1, Math.min(h - srcY, sy + half + 1 - srcY))
    const patch = sctx.getImageData(srcX, srcY, srcW, srcH).data
    for (let dy = 0; dy < grid; dy++) {
      for (let dx = 0; dx < grid; dx++) {
        const ix = sx - half + dx
        const iy = sy - half + dy
        if (ix < srcX || iy < srcY || ix >= srcX + srcW || iy >= srcY + srcH) continue
        const off = ((iy - srcY) * srcW + (ix - srcX)) * 4
        lctx.fillStyle = `rgb(${patch[off]},${patch[off + 1]},${patch[off + 2]})`
        lctx.fillRect(dx * cell, dy * cell, cell, cell)
      }
    }
    lctx.strokeStyle = 'rgba(255,255,255,0.22)'
    lctx.lineWidth = 0.5
    for (let i = 0; i <= grid; i++) {
      lctx.beginPath()
      lctx.moveTo(i * cell, 0)
      lctx.lineTo(i * cell, grid * cell)
      lctx.stroke()
      lctx.beginPath()
      lctx.moveTo(0, i * cell)
      lctx.lineTo(grid * cell, i * cell)
      lctx.stroke()
    }
    lctx.strokeStyle = '#38bdf8'
    lctx.lineWidth = 2
    lctx.strokeRect(half * cell, half * cell, cell, cell)
  }

  const onMouseDown = (e: React.MouseEvent) => {
    if (submitting || (e.target as HTMLElement).closest('button')) return
    if (e.button === 2) {
      if (isTauriRuntime()) void clipmasterAPI.cancelScreenCapture()
      return
    }
    if (e.button !== 0) return
    if (mode === 'eyedropper') {
      const nx = e.clientX / Math.max(1, window.innerWidth)
      const ny = e.clientY / Math.max(1, window.innerHeight)
      setSubmitting(true)
      if (isTauriRuntime()) {
        void clipmasterAPI.completeScreenCapture('eyedropper', nx, ny, 0, 0).catch(() => {
          void clipmasterAPI.cancelScreenCapture()
        })
      }
      return
    }
    startRef.current = { x: e.clientX, y: e.clientY }
    setRect({ x: e.clientX, y: e.clientY, w: 0, h: 0 })
  }

  const onMouseMove = (e: React.MouseEvent) => {
    if (mode === 'eyedropper') {
      setCursor({ x: e.clientX, y: e.clientY })
      updateLoupe(e.clientX, e.clientY)
      return
    }
    if (!startRef.current || submitting) return
    const x0 = Math.min(startRef.current.x, e.clientX)
    const y0 = Math.min(startRef.current.y, e.clientY)
    const w = Math.abs(e.clientX - startRef.current.x)
    const h = Math.abs(e.clientY - startRef.current.y)
    setRect({ x: x0, y: y0, w, h })
  }

  const onMouseUp = (e: React.MouseEvent) => {
    if (mode === 'eyedropper') return
    const s = startRef.current
    startRef.current = null
    if (!s || submitting) return
    const x0 = Math.min(s.x, e.clientX)
    const y0 = Math.min(s.y, e.clientY)
    const w = Math.abs(e.clientX - s.x)
    const h = Math.abs(e.clientY - s.y)
    if (w < 8 || h < 8) {
      setRect(null)
      return
    }
    setRect({ x: x0, y: y0, w, h })
    const vw = Math.max(1, window.innerWidth)
    const vh = Math.max(1, window.innerHeight)
    setSubmitting(true)
    if (isTauriRuntime()) {
      void clipmasterAPI.completeScreenCapture(mode, x0 / vw, y0 / vh, w / vw, h / vh).catch(() => {
        void clipmasterAPI.cancelScreenCapture()
      })
    }
  }

  const loupeLeft = cursor ? Math.min(window.innerWidth - 150, Math.max(12, cursor.x + 20)) : 0
  const loupeTop = cursor ? Math.min(window.innerHeight - 170, Math.max(60, cursor.y + 20)) : 0

  return (
    <div
      className="fixed inset-0 overflow-hidden select-none cursor-crosshair bg-black/40"
      onMouseDown={onMouseDown}
      onMouseMove={onMouseMove}
      onMouseUp={onMouseUp}
      onContextMenu={(e) => {
        e.preventDefault()
        if (isTauriRuntime()) void clipmasterAPI.cancelScreenCapture()
      }}
    >
      {bgUrl && (
        <img
          src={bgUrl}
          alt=""
          draggable={false}
          className="pointer-events-none absolute inset-0 h-full w-full object-fill"
        />
      )}

      {mode !== 'eyedropper' && rect ? (
        <>
          <div
            className="pointer-events-none absolute left-0 right-0 top-0 bg-black/45"
            style={{ height: rect.y }}
          />
          <div
            className="pointer-events-none absolute bottom-0 left-0 right-0 bg-black/45"
            style={{ top: rect.y + rect.h }}
          />
          <div
            className="pointer-events-none absolute left-0 bg-black/45"
            style={{ top: rect.y, width: rect.x, height: rect.h }}
          />
          <div
            className="pointer-events-none absolute right-0 bg-black/45"
            style={{ top: rect.y, left: rect.x + rect.w, height: rect.h }}
          />
          <div
            className="pointer-events-none absolute border-2 border-primary shadow-[0_0_0_1px_rgba(255,255,255,0.6)]"
            style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
          >
            <div className="absolute -top-6 left-0 rounded bg-black/80 px-1.5 py-0.5 font-mono text-[10.5px] text-white whitespace-nowrap">
              {Math.round(rect.w)} × {Math.round(rect.h)}
            </div>
          </div>
        </>
      ) : mode !== 'eyedropper' ? (
        <div className="pointer-events-none absolute inset-0 bg-black/30" />
      ) : null}

      {/* Eyedropper Loupe */}
      {mode === 'eyedropper' && cursor && (
        <div
          className="pointer-events-none fixed z-20 rounded-xl border border-white/25 bg-black/85 p-1.5 shadow-2xl backdrop-blur-md space-y-1"
          style={{ left: loupeLeft, top: loupeTop }}
        >
          <canvas ref={loupeCanvasRef} width={110} height={110} className="rounded-md block" />
          <div className="flex items-center gap-1.5 px-1">
            <span
              className="h-3.5 w-3.5 rounded-sm border border-white/30 shrink-0"
              style={{ background: pickedHex }}
            />
            <span className="font-mono text-[11px] font-semibold text-white">{pickedHex}</span>
          </div>
          <div className="px-1 font-mono text-[9.5px] text-white/70">{pickedRgb}</div>
        </div>
      )}

      {/* Top mode switcher pill bar */}
      <div className="fixed left-1/2 top-4 z-30 flex -translate-x-1/2 items-center gap-1 rounded-full border border-white/20 bg-black/75 p-1 text-[11.5px] text-white shadow-xl backdrop-blur-md">
        {MODES.map((m) => (
          <button
            key={m.id}
            type="button"
            disabled={submitting}
            onClick={(e) => {
              e.stopPropagation()
              setRect(null)
              setMode(m.id)
            }}
            className={
              mode === m.id
                ? 'rounded-full bg-sky-500 px-2.5 py-1 font-medium text-white shadow'
                : 'rounded-full px-2.5 py-1 text-white/75 hover:bg-white/10 hover:text-white'
            }
          >
            {isEn ? m.en : m.zh}
          </button>
        ))}
        <span className="px-2 text-[11px] text-white/60">
          {submitting
            ? isEn
              ? 'Processing…'
              : '处理中…'
            : mode === 'eyedropper'
              ? isEn
                ? 'Click to pick · Esc'
                : '点击取色 · Esc'
              : isEn
                ? 'Drag · Right-click/Esc'
                : '框选 · 右键/Esc'}
        </span>
      </div>
    </div>
  )
}

export default ScreenCaptureOverlay
