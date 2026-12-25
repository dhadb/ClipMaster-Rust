import React, { useEffect, useState } from 'react'
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window'
import { Check, Copy, Pin, X } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type { PinnedCardPayload } from '@/types/clipboard'

const PinnedCardWindow: React.FC = () => {
  const params = new URLSearchParams(window.location.search)
  const pinId = params.get('pin') || ''
  const langParam = params.get('lang')
  const isEn =
    langParam === 'en' || (langParam !== 'zh' && navigator.language.toLowerCase().startsWith('en'))

  const [card, setCard] = useState<PinnedCardPayload | null>(null)
  const [opacity, setOpacity] = useState(1)
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    if (!isTauriRuntime() || !pinId) return
    void clipmasterAPI
      .getPinCard(pinId)
      .then((c) => setCard(c))
      .catch(() => void clipmasterAPI.closePinWindow(pinId))
  }, [pinId])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && isTauriRuntime() && pinId) {
        void clipmasterAPI.closePinWindow(pinId)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [pinId])

  const handleCopy = () => {
    if (!isTauriRuntime() || !pinId) return
    void clipmasterAPI.copyPinCard(pinId).then((ok) => {
      if (ok) {
        setCopied(true)
        setTimeout(() => setCopied(false), 1100)
      }
    })
  }

  const handleWheel = (e: React.WheelEvent) => {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault()
      setOpacity((prev) =>
        Math.max(0.3, Math.min(1, Number((prev - e.deltaY * 0.0012).toFixed(2)))),
      )
      return
    }
    if (!isTauriRuntime()) return
    const factor = e.deltaY < 0 ? 1.08 : 0.92
    const nextW = Math.max(160, Math.min(1200, Math.round(window.innerWidth * factor)))
    const nextH = Math.max(90, Math.min(900, Math.round(window.innerHeight * factor)))
    void getCurrentWindow().setSize(new LogicalSize(nextW, nextH))
  }

  const handleDragStart = (e: React.MouseEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest('button, input')) return
    if (isTauriRuntime()) {
      void getCurrentWindow().startDragging()
    }
  }

  if (!card) {
    return (
      <div className="h-screen w-screen flex items-center justify-center bg-black/70 text-white/80 text-xs">
        {isEn ? 'Loading pin…' : '加载贴图…'}
      </div>
    )
  }

  return (
    <div
      className="group relative h-screen w-screen overflow-hidden rounded-lg border border-white/25 bg-zinc-950/92 shadow-2xl select-none"
      style={{ opacity }}
      onMouseDown={handleDragStart}
      onDoubleClick={handleCopy}
      onWheel={handleWheel}
    >
      {card.kind === 'image' && card.imageDataUrl ? (
        <img
          src={card.imageDataUrl}
          alt={card.title || 'Pinned screenshot'}
          draggable={false}
          className="h-full w-full object-contain pointer-events-none"
        />
      ) : (
        <div className="h-full w-full overflow-auto p-3 pt-8">
          <pre className="whitespace-pre-wrap break-words font-sans text-[12.5px] leading-relaxed text-zinc-100">
            {card.text}
          </pre>
        </div>
      )}

      {/* Hover toolbar */}
      <div className="absolute inset-x-0 top-0 flex items-center justify-between gap-1.5 bg-black/65 px-2 py-1 text-[10.5px] text-white opacity-0 transition-opacity group-hover:opacity-100 backdrop-blur-sm">
        <div className="flex items-center gap-1 min-w-0">
          <Pin className="h-3 w-3 text-sky-400 shrink-0" />
          <span className="truncate">{card.title || (isEn ? 'Pinned' : '贴图置顶')}</span>
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          <input
            type="range"
            min={30}
            max={100}
            value={Math.round(opacity * 100)}
            onChange={(e) => setOpacity(Number(e.target.value) / 100)}
            className="h-1 w-14 accent-sky-400 cursor-pointer"
            title={isEn ? 'Opacity' : '透明度'}
          />
          <button
            type="button"
            onClick={handleCopy}
            className="rounded p-1 hover:bg-white/15"
            title={isEn ? 'Copy (double-click)' : '复制（双击也可复制）'}
          >
            {copied ? <Check className="h-3 w-3 text-emerald-400" /> : <Copy className="h-3 w-3" />}
          </button>
          <button
            type="button"
            onClick={() => isTauriRuntime() && void clipmasterAPI.closePinWindow(pinId)}
            className="rounded p-1 hover:bg-red-500/80"
            title={isEn ? 'Close (Esc)' : '关闭 (Esc)'}
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      </div>

      {copied && (
        <div className="pointer-events-none absolute bottom-2 left-1/2 -translate-x-1/2 rounded-full bg-emerald-600/90 px-2.5 py-0.5 text-[11px] font-medium text-white shadow">
          {isEn ? 'Copied' : '已复制'}
        </div>
      )}
    </div>
  )
}

export default PinnedCardWindow
