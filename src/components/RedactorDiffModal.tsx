import React, { useEffect, useMemo, useState } from 'react'
import { Copy, ShieldCheck, Zap } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useClipboardStore } from '@/store/clipboardStore'
import type { RedactionResult, RedactionSpan, RedactorRules } from '@/types/clipboard'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'

const RULE_OPTIONS: Array<{
  key: Exclude<keyof RedactorRules, 'customRules'>
  zh: string
  en: string
}> = [
  { key: 'apiKeys', zh: 'API Key / Token', en: 'API Keys' },
  { key: 'jwt', zh: 'JWT', en: 'JWT' },
  { key: 'kvSecrets', zh: '密钥 / 密码', en: 'Passwords' },
  { key: 'privateKeys', zh: 'PEM 私钥', en: 'Private Keys' },
  { key: 'emails', zh: '邮箱', en: 'Emails' },
  { key: 'phones', zh: '手机号', en: 'Phones' },
  { key: 'ipAddresses', zh: 'IP 地址', en: 'IPv4' },
  { key: 'userPaths', zh: '路径用户名', en: 'User Paths' },
  { key: 'paymentCards', zh: '银行卡', en: 'Cards' },
  { key: 'idNumbers', zh: '身份证号', en: 'ID Numbers' },
]

function renderSpans(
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
    parts.push(
      <mark
        key={`m-${idx}`}
        title={`${sp.label}: ${sp.originalText} → ${sp.replacement}`}
        className={cn(
          'rounded px-1 py-0.5 font-semibold border',
          side === 'original'
            ? 'bg-destructive/20 text-destructive border-destructive/40'
            : 'bg-success/20 text-success border-success/40',
        )}
      >
        {text.slice(start, end)}
      </mark>,
    )
    cursor = end
  })
  if (cursor < text.length)
    parts.push(<React.Fragment key="tail">{text.slice(cursor)}</React.Fragment>)
  return parts
}

const RedactorDiffModal: React.FC = () => {
  const itemId = useClipboardStore((s) => s.redactorModalItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const history = useClipboardStore((s) => s.history)
  const vaultItems = useClipboardStore((s) => s.vaultItems)
  const itemDetails = useClipboardStore((s) => s.itemDetails)
  const ensureItemDetail = useClipboardStore((s) => s.ensureItemDetail)
  const defaultRules = useClipboardStore((s) => s.settings.redactorRules)
  const redactHotkey = useClipboardStore((s) => s.settings.redactHotkey)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const summaryItem = useMemo(
    () =>
      itemId
        ? (history.find((i) => i.id === itemId) ?? vaultItems.find((i) => i.id === itemId) ?? null)
        : null,
    [history, vaultItems, itemId],
  )
  const item = summaryItem ? (itemDetails[summaryItem.id] ?? summaryItem) : null
  const sourceText = item ? (item.type === 'image' ? item.ocrText || '' : item.content) : ''

  useEffect(() => {
    if (summaryItem && (summaryItem.contentTruncated || summaryItem.ocrTruncated)) {
      void ensureItemDetail(summaryItem.id)
    }
  }, [summaryItem, ensureItemDetail])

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
          ? tx(
              `已脱敏 ${res.totalRedactions} 处敏感信息并粘贴`,
              `Redacted ${res.totalRedactions} item(s) & pasted`,
            )
          : tx(
              `已脱敏 ${res.totalRedactions} 处敏感信息并复制`,
              `Redacted ${res.totalRedactions} item(s) & copied`,
            ),
        'success',
      )
    } catch (err) {
      notify(`${tx('脱敏复制失败', 'Redaction failed')}: ${String(err)}`, 'danger')
    }
  }

  return (
    <Dialog open={Boolean(item)} onOpenChange={(open) => !open && setRedactorModalItemId(null)}>
      <DialogContent className="max-w-[860px] max-h-[86vh] flex flex-col p-0 overflow-hidden">
        <DialogHeader className="pr-12">
          <div className="flex items-center gap-2.5">
            <span className="flex h-8 w-8 items-center justify-center rounded-lg bg-success/15 text-success shrink-0">
              <ShieldCheck className="h-4 w-4" />
            </span>
            <div className="min-w-0">
              <DialogTitle className="flex items-center gap-2">
                <span>{tx('一键脱敏复制 · Privacy Redactor', 'Privacy Redactor')}</span>
                <Badge variant={(result?.totalRedactions ?? 0) > 0 ? 'warning' : 'success'}>
                  {(result?.totalRedactions ?? 0) > 0
                    ? tx(
                        `共命中 ${result?.totalRedactions} 处敏感信息`,
                        `${result?.totalRedactions} matches`,
                      )
                    : tx('未检测到敏感信息', 'No sensitive data')}
                </Badge>
              </DialogTitle>
              <p className="mt-0.5 text-[11px] font-normal text-muted-foreground">
                {tx(
                  '全本地脱敏，安全发给 AI 或同事 · 全局快捷键 ',
                  'Local redaction for safe sharing · Global shortcut ',
                )}
                <kbd className="kbd-key">{redactHotkey.replace('CommandOrControl', 'Ctrl')}</kbd>
              </p>
            </div>
          </div>
        </DialogHeader>

        {/* Rule Toggles */}
        <div className="flex flex-wrap items-center gap-1.5 border-b border-border bg-surface/50 px-5 py-2.5 shrink-0">
          {RULE_OPTIONS.map((opt) => {
            const active = rules[opt.key]
            return (
              <button
                key={opt.key}
                type="button"
                onClick={() => setRules((r) => ({ ...r, [opt.key]: !r[opt.key] }))}
                className={cn(
                  'h-6 rounded-md px-2 text-[11px] font-medium border transition-colors',
                  active
                    ? 'bg-primary text-primary-foreground border-transparent'
                    : 'bg-foreground/[0.04] text-muted-foreground border-border hover:text-foreground',
                )}
              >
                {tx(opt.zh, opt.en)}
              </button>
            )
          })}
          {(rules.customRules ?? []).map((cr) => (
            <button
              key={cr.id}
              type="button"
              onClick={() =>
                setRules((r) => ({
                  ...r,
                  customRules: (r.customRules ?? []).map((c) =>
                    c.id === cr.id ? { ...c, enabled: !c.enabled } : c,
                  ),
                }))
              }
              className={cn(
                'h-6 rounded-md px-2 text-[11px] font-medium border transition-colors',
                cr.enabled
                  ? 'bg-success text-white border-transparent'
                  : 'bg-foreground/[0.04] text-muted-foreground border-border hover:text-foreground',
              )}
            >
              {cr.name}
            </button>
          ))}
        </div>

        {/* Side-by-side Diff */}
        <div className="flex-1 min-h-0 grid grid-cols-1 md:grid-cols-2 divide-y md:divide-y-0 md:divide-x divide-border overflow-hidden">
          <div className="flex flex-col min-h-0 p-4">
            <div className="mb-2 flex items-center justify-between text-[11px] font-semibold text-destructive">
              <span>{tx('原始内容（红色高亮为敏感项）', 'Original (sensitive highlighted)')}</span>
              <span className="font-mono opacity-75">{sourceText.length}</span>
            </div>
            <div className="flex-1 overflow-auto rounded-lg border border-border bg-foreground/[0.02] p-3 selectable-text">
              <pre className="text-[12px] font-mono leading-relaxed whitespace-pre-wrap break-all text-foreground">
                {result ? renderSpans(result.original, result.spans, 'original') : sourceText}
              </pre>
            </div>
          </div>

          <div className="flex flex-col min-h-0 p-4">
            <div className="mb-2 flex items-center justify-between text-[11px] font-semibold text-success">
              <span>{tx('脱敏结果（绿色高亮为安全占位符）', 'Redacted Output')}</span>
              <span className="font-mono opacity-75">
                {(result?.redacted ?? sourceText).length}
              </span>
            </div>
            <div className="flex-1 overflow-auto rounded-lg border border-border bg-foreground/[0.02] p-3 selectable-text">
              <pre className="text-[12px] font-mono leading-relaxed whitespace-pre-wrap break-all text-foreground">
                {result ? renderSpans(result.redacted, result.spans, 'redacted') : sourceText}
              </pre>
            </div>
          </div>
        </div>

        <DialogFooter className="justify-between">
          <span className="text-[11px] text-muted-foreground">
            {tx('不会修改历史库中的原始记录', 'Original record in history remains untouched')}
          </span>
          <div className="flex items-center gap-2">
            <Button type="button" variant="outline" size="sm" onClick={() => void runCopy(false)}>
              <Copy className="h-3.5 w-3.5" />
              <span>{tx('一键脱敏复制', 'Copy Redacted')}</span>
            </Button>
            <Button type="button" variant="primary" size="sm" onClick={() => void runCopy(true)}>
              <Zap className="h-3.5 w-3.5" />
              <span>{tx('脱敏并直接粘贴', 'Redact & Paste')}</span>
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default RedactorDiffModal
