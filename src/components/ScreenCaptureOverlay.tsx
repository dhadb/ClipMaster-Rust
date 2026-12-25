import React, { useEffect, useRef, useState } from 'react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'

interface Rect {
  x: number
  y: number
  w: number
  h: number
}

const ScreenCaptureOverlay: React.FC = () => {
  const params = new URLSearchParams(window.location.search)
  const rawMode = params.get('mode')
  const mode: 'ocr' | 'qr' | 'redact' =
    rawMode === 'qr' ? 'qr' : rawMode === 'redact' ? 'redact' : 'ocr'

  const [bgUrl, setBgUrl] = useState<string | null>(null)
  const [rect, setRect] = useState<Rect | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const startRef = useRef<{ x: number; y: number } | null>(null)

  useEffect(() => {
    if (!isTauriRuntime()) return
    void clipmasterAPI
      .getCapturePreview()
      .then((url) => setBgUrl(url))
      .catch(() => void clipmasterAPI.cancelScreenCapture())
  }, [])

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

  const onMouseDown = (e: React.MouseEvent) => {
    if (submitting) return
    if (e.button === 2) {
      if (isTauriRuntime()) void clipmasterAPI.cancelScreenCapture()
      return
    }
    if (e.button !== 0) return
    startRef.current = { x: e.clientX, y: e.clientY }
    setRect({ x: e.clientX, y: e.clientY, w: 0, h: 0 })
  }

  const onMouseMove = (e: React.MouseEvent) => {
    if (!startRef.current || submitting) return
    const x0 = Math.min(startRef.current.x, e.clientX)
    const y0 = Math.min(startRef.current.y, e.clientY)
    const w = Math.abs(e.clientX - startRef.current.x)
    const h = Math.abs(e.clientY - startRef.current.y)
    setRect({ x: x0, y: y0, w, h })
  }

  const onMouseUp = () => {
    const s = startRef.current
    startRef.current = null
    if (!s || !rect || submitting) return
    if (rect.w < 8 || rect.h < 8) {
      setRect(null)
      return
    }
    const vw = Math.max(1, window.innerWidth)
    const vh = Math.max(1, window.innerHeight)
    const nx = rect.x / vw
    const ny = rect.y / vh
    const nw = rect.w / vw
    const nh = rect.h / vh
    setSubmitting(true)
    if (isTauriRuntime()) {
      void clipmasterAPI.completeScreenCapture(mode, nx, ny, nw, nh).catch(() => {
        void clipmasterAPI.cancelScreenCapture()
      })
    }
  }

  const modeLabel =
    mode === 'qr' ? '扫码识别区域 (QR)' : mode === 'redact' ? '截图打码区域' : '截屏识字区域 (OCR)'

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

      {/* Dim overlay with cutout */}
      {rect ? (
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
      ) : (
        <div className="pointer-events-none absolute inset-0 bg-black/35" />
      )}

      <div className="pointer-events-none fixed left-1/2 top-4 -translate-x-1/2 rounded-full border border-white/20 bg-black/75 px-4 py-1.5 text-[12px] font-medium text-white shadow-lg backdrop-blur-md">
        {submitting ? '正在处理...' : `拖动框选${modeLabel} · 右键 / Esc 取消`}
      </div>
    </div>
  )
}

export default ScreenCaptureOverlay
