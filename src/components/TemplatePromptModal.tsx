import React, { useEffect, useMemo, useState } from 'react'
import { Copy, Sparkles, Zap } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useClipboardStore } from '@/store/clipboardStore'
import { extractInteractiveTemplateFields } from '@/utils/search'
import { useTx } from '@/lib/text'
import { cn } from '@/lib/cn'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'

const TemplatePromptModal: React.FC = () => {
  const pending = useClipboardStore((s) => s.pendingTemplatePrompt)
  const setPending = useClipboardStore((s) => s.setPendingTemplatePrompt)
  const history = useClipboardStore((s) => s.history)
  const vaultItems = useClipboardStore((s) => s.vaultItems)
  const itemDetails = useClipboardStore((s) => s.itemDetails)
  const ensureItemDetail = useClipboardStore((s) => s.ensureItemDetail)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const copyItem = useClipboardStore((s) => s.copyItem)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const summaryItem = useMemo(
    () =>
      pending
        ? (history.find((i) => i.id === pending.itemId) ??
          vaultItems.find((i) => i.id === pending.itemId) ??
          null)
        : null,
    [history, vaultItems, pending],
  )
  const item = summaryItem ? (itemDetails[summaryItem.id] ?? summaryItem) : null
  const fields = useMemo(() => (item ? extractInteractiveTemplateFields(item.content) : []), [item])

  useEffect(() => {
    if (summaryItem && summaryItem.contentTruncated) {
      void ensureItemDetail(summaryItem.id)
    }
  }, [summaryItem, ensureItemDetail])

  const itemId = item?.id ?? null
  const itemContent = item?.content ?? ''

  const [values, setValues] = useState<Record<string, string>>({})
  const [preview, setPreview] = useState('')

  // Reset form state only when the selected item ID or its template text changes,
  // never when background history-updated events produce fresh object references.
  useEffect(() => {
    if (!itemId) {
      setValues({})
      setPreview('')
      return
    }
    const parsedFields = extractInteractiveTemplateFields(itemContent)
    const initial: Record<string, string> = {}
    for (const f of parsedFields) {
      initial[f.key] = f.defaultValue ?? f.options?.[0] ?? ''
    }
    setValues(initial)
  }, [itemId, itemContent])

  useEffect(() => {
    if (!itemId || !itemContent || !isTauriRuntime()) return
    let cancelled = false
    const timer = setTimeout(() => {
      void clipmasterAPI
        .renderTemplatePreview(itemContent, values)
        .then((res) => {
          if (!cancelled) setPreview(res.rendered)
        })
        .catch(() => {})
    }, 80)
    return () => {
      cancelled = true
      clearTimeout(timer)
    }
  }, [itemId, itemContent, values])

  if (!pending || !item) return null

  const submit = async (pasteOverride?: boolean) => {
    const opts = {
      ...pending.options,
      pasteAfterCopy: pasteOverride ?? pending.options?.pasteAfterCopy ?? viewMode === 'quick',
      templateInputs: values,
    }
    setPending(null)
    const ok = await copyItem(item.id, opts)
    if (ok && !opts.pasteAfterCopy) {
      notify(tx('模板已填充并复制', 'Template filled & copied'), 'success')
    }
  }

  return (
    <Dialog open={Boolean(item)} onOpenChange={(open) => !open && setPending(null)}>
      <DialogContent
        className="max-w-[580px] p-0 overflow-hidden"
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.shiftKey) {
            const target = e.target as HTMLElement | null
            if (target?.tagName === 'TEXTAREA') return
            if (target?.tagName === 'BUTTON' && !target.hasAttribute('data-tpl-choice')) return
            e.preventDefault()
            e.stopPropagation()
            void submit()
          }
        }}
      >
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Sparkles className="h-4 w-4 text-primary" />
            <span>{item.title || tx('填写动态模板参数', 'Fill Template Parameters')}</span>
          </DialogTitle>
          <DialogDescription>
            {tx(
              '填写下面变量后立即生成并复制/粘贴（Enter 提交，Esc 取消）',
              'Fill in variables below to render and copy/paste (Enter to submit)',
            )}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-4 p-5 max-h-[65vh] overflow-y-auto">
          {fields.map((field, idx) => (
            <div key={field.key} className="space-y-1.5">
              <label className="text-[12px] font-medium text-foreground">{field.label}</label>
              {field.kind === 'choice' && field.options?.length ? (
                <div className="flex flex-wrap gap-1.5">
                  {field.options.map((opt) => {
                    const active = (values[field.key] ?? '') === opt
                    return (
                      <button
                        key={opt}
                        type="button"
                        data-tpl-choice="true"
                        onClick={() => setValues((prev) => ({ ...prev, [field.key]: opt }))}
                        className={cn(
                          'rounded-md border px-2.5 py-1 text-[12px] font-medium transition-colors',
                          active
                            ? 'border-primary bg-primary/15 text-primary'
                            : 'border-border bg-foreground/[0.03] text-muted-foreground hover:text-foreground',
                        )}
                      >
                        {opt}
                      </button>
                    )
                  })}
                </div>
              ) : (
                <Input
                  autoFocus={idx === 0}
                  value={values[field.key] ?? ''}
                  onChange={(e) => setValues((prev) => ({ ...prev, [field.key]: e.target.value }))}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && !e.shiftKey) {
                      e.preventDefault()
                      void submit()
                    }
                  }}
                  placeholder={field.defaultValue || field.label}
                />
              )}
            </div>
          ))}

          <div className="space-y-1.5">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
              {tx('实时预览', 'Live Preview')}
            </div>
            <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-foreground/[0.025] p-3 font-mono text-[11.5px] leading-relaxed text-foreground">
              {preview || item.content}
            </pre>
          </div>
        </div>

        <DialogFooter className="justify-between">
          <Button type="button" variant="ghost" size="sm" onClick={() => setPending(null)}>
            {tx('取消', 'Cancel')}
          </Button>
          <div className="flex items-center gap-2">
            <Button type="button" variant="outline" size="sm" onClick={() => void submit(false)}>
              <Copy className="h-3.5 w-3.5" />
              <span>{tx('填充并复制', 'Fill & Copy')}</span>
            </Button>
            {viewMode === 'quick' && (
              <Button type="button" variant="primary" size="sm" onClick={() => void submit(true)}>
                <Zap className="h-3.5 w-3.5" />
                <span>{tx('填充并粘贴', 'Fill & Paste')}</span>
              </Button>
            )}
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default TemplatePromptModal
