import React, { useEffect, useMemo, useState } from 'react'
import { Copy, ShieldCheck, X, Zap } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '../api/bridge'
import { useClipboardStore } from '../store/clipboardStore'
import type { RedactionResult, RedactionSpan, RedactorRules } from '../types/clipboard'

const RULE_OPTIONS: Array<{ key: keyof RedactorRules; label: string }> = [
  { key: 'apiKeys', label: 'API Key / Token' },
  { key: 'jwt', label: 'JWT' },
  { key: 'kvSecrets', label: '密钥 / 密码' },
  { key: 'privateKeys', label: 'PEM 私钥' },
  { key: 'emails', label: '邮箱' },
  { key: 'phones', label: '手机号' },
  { key: 'ipAddresses', label: 'IP 地址' },
  { key: 'userPaths', label: '路径用户名' },
  { key: 'paymentCards', label: '银行卡' },
  { key: 'idNumbers', label: '身份证号' },
]

function renderHighlightedSpans(
  text: string,
  spans: RedactionSpan[],
  side: 'original' | 'redacted',
): React.ReactNode {
  if (spans.length === 0) return text
  const parts: React.ReactNode[] = []
  let cursor = 0
  spans.forEach((sp, idx) => {
    const start = side === 'original' ? sp.originalStart : sp.redactedStart
    const end = side === 'original' ? sp.originalEnd : sp.redactedEnd
    if (start > cursor) {
      parts.push(<React.Fragment key={`t-${idx}`}>{text.slice(cursor, start)}</React.Fragment>)
    }
    const bg =
      side === 'original'
        ? 'color-mix(in srgb, var(--color-danger) 28%, transparent)'
        : 'color-mix(in srgb, var(--color-success) 26%, transparent)'
    const fg = side === 'original' ? '#fecaca' : '#bbf7d0'
    const border =
      side === 'original'
        ? '1px solid color-mix(in srgb, var(--color-danger) 55%, transparent)'
        : '1px solid color-mix(in srgb, var(--color-success) 55%, transparent)'
    parts.push(
      <mark
        key={`m-${idx}`}
        title={`${sp.label}: ${sp.originalText} → ${sp.replacement}`}
        className="rounded px-1 py-0.5 font-semibold"
        style={{ background: bg, color: fg, border }}
      >
        {text.slice(start, end)}
      </mark>,
    )
    cursor = end
  })
  if (cursor < text.length) {
    parts.push(<React.Fragment key="tail">{text.slice(cursor)}</React.Fragment>)
  }
  return parts
}

const RedactorDiffModal: React.FC = () => {
  const itemId = useClipboardStore((s) => s.redactorModalItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const history = useClipboardStore((s) => s.history)
  const defaultRules = useClipboardStore((s) => s.settings.redactorRules)
  const redactHotkey = useClipboardStore((s) => s.settings.redactHotkey)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const notify = useClipboardStore((s) => s.notify)

  const item = useMemo(() => (itemId ? history.find((i) => i.id === itemId) ?? null : null), [history, itemId])
  const sourceText = item ? (item.type === 'image' ? item.ocrText || '' : item.content) : ''

  const [rules, setRules] = useState<RedactorRules>(defaultRules)
  const [result, setResult] = useState<RedactionResult | null>(null)

  useEffect(() => {
    setRules(defaultRules)
  }, [defaultRules, itemId])

  useEffect(() => {
    if (!item || !isTauriRuntime()) {
      setResult(null)
      return
    }
    let cancelled = false
    void clipmasterAPI
      .previewRedaction(sourceText, rules)
      .then((res) => {
        if (!cancelled) setResult(res)
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [item, rules, sourceText])

  useEffect(() => {
    if (!item) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        setRedactorModalItemId(null)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [item, setRedactorModalItemId])

  if (!item) return null

  const runCopy = async (pasteAfter: boolean) => {
    if (!isTauriRuntime()) return
    try {
      const res = await clipmasterAPI.copyRedacted({
        rawText: sourceText,
        rules,
        pasteAfter,
      })
      setRedactorModalItemId(null)
      notify(
        pasteAfter
          ? `已脱敏 ${res.totalRedactions} 处敏感信息并粘贴`
          : `已脱敏 ${res.totalRedactions} 处敏感信息并复制`,
        'success',
      )
    } catch (err) {
      notify(`脱敏复制失败: ${String(err)}`, 'danger')
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ background: 'rgba(0,0,0,0.58)', backdropFilter: 'blur(8px)' }}
      onMouseDown={(e) => e.target === e.currentTarget && setRedactorModalItemId(null)}
    >
      <div
        className="w-full max-w-4xl max-h-[86vh] flex flex-col rounded-2xl overflow-hidden animate-fade-up"
        style={{
          background: 'var(--bg-elevated)',
          border: '1px solid var(--border-card-hover)',
          boxShadow: 'var(--shadow-popover)',
        }}
      >
        {/* Header */}
        <div
          className="px-4 py-3 flex items-center justify-between gap-3 shrink-0"
          style={{ borderBottom: '1px solid var(--border-divider)' }}
        >
          <div className="flex items-center gap-2.5">
            <div
              className="w-8 h-8 rounded-xl flex items-center justify-center"
              style={{
                background: 'color-mix(in srgb, var(--color-success) 18%, transparent)',
                color: 'var(--color-success)',
              }}
            >
              <ShieldCheck size={17} />
            </div>
            <div>
              <div className="text-[13.5px] font-semibold flex items-center gap-2" style={{ color: 'var(--text-primary)' }}>
                <span>一键脱敏复制 · Privacy Redactor</span>
                <span
                  className="px-2 py-0.5 rounded-md text-[11px] font-semibold"
                  style={{
                    background:
                      (result?.totalRedactions ?? 0) > 0
                        ? 'color-mix(in srgb, var(--color-warning) 20%, transparent)'
                        : 'color-mix(in srgb, var(--color-success) 18%, transparent)',
                    color: (result?.totalRedactions ?? 0) > 0 ? 'var(--color-warning)' : 'var(--color-success)',
                  }}
                >
                  {(result?.totalRedactions ?? 0) > 0
                    ? `共命中 ${result?.totalRedactions} 处敏感信息`
                    : '未检测到敏感信息'}
                </span>
              </div>
              <div className="text-[11px]" style={{ color: 'var(--text-tertiary)' }}>
                全本地脱敏，安全发给 ChatGPT / Claude / DeepSeek 或同事 · 全局快捷键{' '}
                <span className="font-mono">{redactHotkey.replace('CommandOrControl', 'Ctrl')}</span>
              </div>
            </div>
          </div>
          <button type="button" onClick={() => setRedactorModalItemId(null)} className="icon-action">
            <X size={16} />
          </button>
        </div>

        {/* Interactive Rule Toggles */}
        <div
          className="px-4 py-2.5 flex flex-wrap items-center gap-1.5 shrink-0"
          style={{ borderBottom: '1px solid var(--border-divider)', background: 'var(--bg-surface)' }}
        >
          {RULE_OPTIONS.map((opt) => {
            const active = rules[opt.key]
            return (
              <button
                key={opt.key}
                type="button"
                onClick={() => setRules((r) => ({ ...r, [opt.key]: !r[opt.key] }))}
                className={`pill-chip h-6 text-[11px] ${active ? 'active' : ''}`}
              >
                {opt.label}
              </button>
            )
          })}
        </div>

        {/* Side-by-Side Highlight Diff */}
        <div className="flex-1 min-h-0 grid grid-cols-1 md:grid-cols-2 divide-y md:divide-y-0 md:divide-x overflow-hidden" style={{ borderColor: 'var(--border-divider)' }}>
          <div className="flex flex-col min-h-0 p-3.5">
            <div className="text-[11px] font-semibold mb-2 flex items-center justify-between" style={{ color: 'var(--color-danger)' }}>
              <span>原始内容（红色高亮为敏感项）</span>
              <span className="font-mono opacity-75">{sourceText.length} 字</span>
            </div>
            <div
              className="flex-1 overflow-auto p-3 rounded-xl selectable-text"
              style={{ background: 'var(--bg-input)', border: '1px solid var(--border-card)' }}
            >
              <pre className="text-[12px] font-mono leading-relaxed whitespace-pre-wrap break-all" style={{ color: 'var(--text-primary)' }}>
                {result ? renderHighlightedSpans(result.original, result.spans, 'original') : sourceText}
              </pre>
            </div>
          </div>

          <div className="flex flex-col min-h-0 p-3.5">
            <div className="text-[11px] font-semibold mb-2 flex items-center justify-between" style={{ color: 'var(--color-success)' }}>
              <span>脱敏结果（绿色高亮为安全占位符）</span>
              <span className="font-mono opacity-75">{(result?.redacted ?? sourceText).length} 字</span>
            </div>
            <div
              className="flex-1 overflow-auto p-3 rounded-xl selectable-text"
              style={{ background: 'var(--bg-input)', border: '1px solid var(--border-card)' }}
            >
              <pre className="text-[12px] font-mono leading-relaxed whitespace-pre-wrap break-all" style={{ color: 'var(--text-primary)' }}>
                {result ? renderHighlightedSpans(result.redacted, result.spans, 'redacted') : sourceText}
              </pre>
            </div>
          </div>
        </div>

        {/* Footer */}
        <div
          className="px-4 py-3 flex items-center justify-between gap-2 shrink-0"
          style={{ borderTop: '1px solid var(--border-divider)', background: 'var(--bg-rail)' }}
        >
          <span className="text-[11px]" style={{ color: 'var(--text-tertiary)' }}>
            不会修改历史库中的原始记录
          </span>
          <div className="flex items-center gap-2">
            <button type="button" onClick={() => void runCopy(false)} className="btn-secondary">
              <Copy size={13.5} />
              <span>一键脱敏复制</span>
            </button>
            <button
              type="button"
              onClick={() => void runCopy(true)}
              className="btn-primary"
              title={viewMode === 'quick' ? '脱敏后立即粘贴到当前窗口' : '切回上一个窗口并直接粘贴脱敏文本'}
            >
              <Zap size={13.5} />
              <span>脱敏并直接粘贴</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  )
}

export default RedactorDiffModal
