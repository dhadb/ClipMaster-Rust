import React, { useEffect, useMemo, useState } from 'react'
import { Copy, ShieldCheck, Sparkles, Wand2, X, Zap } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '../api/bridge'
import { useClipboardStore } from '../store/clipboardStore'
import type { SmartActionPreview } from '../types/clipboard'

const SmartActionMenu: React.FC = () => {
  const itemId = useClipboardStore((s) => s.smartActionItemId)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const history = useClipboardStore((s) => s.history)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const notify = useClipboardStore((s) => s.notify)

  const item = useMemo(() => (itemId ? history.find((i) => i.id === itemId) ?? null : null), [history, itemId])

  const [actions, setActions] = useState<SmartActionPreview[]>([])
  const [loading, setLoading] = useState(false)
  const [activeIdx, setActiveIdx] = useState(0)

  useEffect(() => {
    if (!item || !isTauriRuntime()) {
      setActions([])
      return
    }
    let cancelled = false
    setLoading(true)
    setActiveIdx(0)
    void clipmasterAPI
      .getSmartActions(item.id)
      .then((list) => {
        if (!cancelled) {
          setActions(list)
          setActiveIdx(0)
        }
      })
      .catch(() => {
        if (!cancelled) setActions([])
      })
      .finally(() => {
        if (!cancelled) setLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [item])

  const execute = async (action: SmartActionPreview, pasteAfter: boolean) => {
    if (!item || !isTauriRuntime()) return
    try {
      const res = await clipmasterAPI.runSmartAction({
        itemId: item.id,
        actionId: action.id,
        pasteAfter,
      })
      setSmartActionItemId(null)
      notify(res.pasted ? `${res.title}并已粘贴` : res.title, 'success')
    } catch (err) {
      notify(`转换失败: ${String(err)}`, 'danger')
    }
  }

  useEffect(() => {
    if (!item) return
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' || e.key === 'Tab') {
        e.preventDefault()
        e.stopPropagation()
        setSmartActionItemId(null)
        return
      }
      if (actions.length === 0) return
      if (e.key === 'ArrowDown') {
        e.preventDefault()
        e.stopPropagation()
        setActiveIdx((i) => (i + 1) % actions.length)
      } else if (e.key === 'ArrowUp') {
        e.preventDefault()
        e.stopPropagation()
        setActiveIdx((i) => (i - 1 + actions.length) % actions.length)
      } else if (e.key === 'Enter') {
        e.preventDefault()
        e.stopPropagation()
        const target = actions[activeIdx]
        if (target) {
          void execute(target, viewMode === 'quick' && !e.shiftKey)
        }
      }
    }
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [actions, activeIdx, item, setSmartActionItemId, viewMode])

  if (!item) return null

  const activeAction = actions[activeIdx] ?? null

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ background: 'rgba(0,0,0,0.52)', backdropFilter: 'blur(6px)' }}
      onMouseDown={(e) => e.target === e.currentTarget && setSmartActionItemId(null)}
    >
      <div
        className="w-full max-w-2xl max-h-[80vh] flex flex-col rounded-2xl overflow-hidden animate-fade-up"
        style={{
          background: 'var(--bg-elevated)',
          border: '1px solid var(--border-card-hover)',
          boxShadow: 'var(--shadow-popover)',
        }}
      >
        {/* Header */}
        <div
          className="px-4 py-3 flex items-center justify-between gap-2 shrink-0"
          style={{ borderBottom: '1px solid var(--border-divider)' }}
        >
          <div className="flex items-center gap-2 min-w-0">
            <div
              className="w-7 h-7 rounded-lg flex items-center justify-center shrink-0"
              style={{
                background: 'color-mix(in srgb, var(--color-primary) 18%, transparent)',
                color: 'var(--color-primary-light)',
              }}
            >
              <Wand2 size={14} />
            </div>
            <div className="min-w-0">
              <div className="text-[13px] font-semibold flex items-center gap-1.5" style={{ color: 'var(--text-primary)' }}>
                <span>微型转换管道 · Smart Actions</span>
                <span className="kbd-badge">Tab</span>
              </div>
              <div className="text-[11px] truncate" style={{ color: 'var(--text-tertiary)' }}>
                {item.type === 'image' ? item.ocrText?.slice(0, 60) || item.content : item.content.replace(/\s+/g, ' ').slice(0, 72)}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-1.5 shrink-0">
            {item.type !== 'image' && (
              <button
                type="button"
                onClick={() => {
                  setSmartActionItemId(null)
                  setRedactorModalItemId(item.id)
                }}
                className="btn-secondary py-1 px-2 text-[11px]"
                title="打开脱敏左右高亮对比"
              >
                <ShieldCheck size={12} />
                <span>脱敏对比</span>
              </button>
            )}
            <button type="button" onClick={() => setSmartActionItemId(null)} className="icon-action">
              <X size={15} />
            </button>
          </div>
        </div>

        {/* Body: Left Action List + Right Live Output Preview */}
        <div className="flex-1 min-h-0 flex flex-col sm:flex-row overflow-hidden">
          <div
            className="sm:w-[54%] overflow-y-auto p-2 space-y-1"
            style={{ borderRight: '1px solid var(--border-divider)' }}
          >
            {loading ? (
              <div className="py-10 text-center text-[12px]" style={{ color: 'var(--text-tertiary)' }}>
                正在本地嗅探可用转换...
              </div>
            ) : actions.length === 0 ? (
              <div className="py-10 text-center text-[12px] space-y-1.5" style={{ color: 'var(--text-tertiary)' }}>
                <Sparkles size={18} className="mx-auto opacity-60" />
                <div>当前条目暂无推荐的瞬时转换动作</div>
              </div>
            ) : (
              actions.map((act, idx) => {
                const selected = idx === activeIdx
                return (
                  <button
                    key={act.id}
                    type="button"
                    onMouseEnter={() => setActiveIdx(idx)}
                    onClick={() => void execute(act, viewMode === 'quick')}
                    className="w-full text-left px-3 py-2 rounded-xl transition-all flex items-start justify-between gap-2"
                    style={{
                      background: selected
                        ? 'color-mix(in srgb, var(--color-primary) 18%, var(--bg-surface))'
                        : 'transparent',
                      border: selected
                        ? '1px solid color-mix(in srgb, var(--color-primary) 42%, transparent)'
                        : '1px solid transparent',
                    }}
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <span
                          className="text-[10px] font-semibold px-1.5 py-0.5 rounded shrink-0"
                          style={{
                            background: 'var(--bg-surface)',
                            color: 'var(--color-primary-light)',
                          }}
                        >
                          {act.category}
                        </span>
                        <span className="text-[12.5px] font-medium truncate" style={{ color: 'var(--text-primary)' }}>
                          {act.title}
                        </span>
                      </div>
                      <div className="text-[11px] mt-0.5 truncate" style={{ color: 'var(--text-tertiary)' }}>
                        {act.subtitle}
                      </div>
                    </div>
                    {act.badge && (
                      <span
                        className="text-[10px] font-semibold px-1.5 py-0.5 rounded-md shrink-0 mt-0.5"
                        style={{
                          background: 'color-mix(in srgb, var(--color-success) 16%, transparent)',
                          color: 'var(--color-success)',
                        }}
                      >
                        {act.badge}
                      </span>
                    )}
                  </button>
                )
              })
            )}
          </div>

          {/* Right Live Preview Pane */}
          <div className="sm:w-[46%] flex flex-col min-h-[160px] p-3" style={{ background: 'var(--bg-surface)' }}>
            <div className="text-[11px] font-semibold mb-2 flex items-center justify-between" style={{ color: 'var(--text-secondary)' }}>
              <span>实时输出预览（纯本地 Rust 计算）</span>
            </div>
            <div
              className="flex-1 overflow-auto p-2.5 rounded-xl selectable-text"
              style={{ background: 'var(--bg-input)', border: '1px solid var(--border-card)' }}
            >
              <pre
                className="text-[11.5px] font-mono leading-relaxed whitespace-pre-wrap break-all"
                style={{ color: 'var(--text-primary)' }}
              >
                {activeAction?.preview || '选择左侧任意动作查看瞬时转换结果'}
              </pre>
            </div>
          </div>
        </div>

        {/* Footer */}
        <div
          className="px-4 py-2.5 flex items-center justify-between gap-2 shrink-0 text-[11px]"
          style={{ borderTop: '1px solid var(--border-divider)', background: 'var(--bg-rail)', color: 'var(--text-tertiary)' }}
        >
          <span>↑↓ 选择 · Enter {viewMode === 'quick' ? '转换并粘贴' : '转换并复制'} · Shift+Enter 仅复制 · Esc 关闭</span>
          {activeAction && (
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={() => void execute(activeAction, false)}
                className="btn-secondary py-1 px-2.5 text-[11px]"
              >
                <Copy size={12} />
                <span>复制结果</span>
              </button>
              {viewMode === 'quick' && (
                <button
                  type="button"
                  onClick={() => void execute(activeAction, true)}
                  className="btn-primary py-1 px-2.5 text-[11px]"
                >
                  <Zap size={12} />
                  <span>直接贴出</span>
                </button>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

export default SmartActionMenu
