import React, { useEffect, useState } from 'react'
import { ArrowLeftRight, Copy, Loader2 } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type { TextDiffResult } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { cn } from '@/lib/cn'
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

function buildDemoDiff(
  leftTitle: string,
  left: string,
  rightTitle: string,
  right: string,
): TextDiffResult {
  const l = left.split(/\r?\n/)
  const r = right.split(/\r?\n/)
  const lines: TextDiffResult['lines'] = []
  let added = 0
  let removed = 0
  let unchanged = 0
  const max = Math.max(l.length, r.length)
  for (let i = 0; i < max; i++) {
    if (l[i] === r[i]) {
      unchanged++
      lines.push({ kind: 'equal', leftNo: i + 1, rightNo: i + 1, text: l[i] ?? '' })
    } else {
      if (i < l.length) {
        removed++
        lines.push({ kind: 'remove', leftNo: i + 1, rightNo: null, text: l[i] })
      }
      if (i < r.length) {
        added++
        lines.push({ kind: 'add', leftNo: null, rightNo: i + 1, text: r[i] })
      }
    }
  }
  return { leftTitle, rightTitle, added, removed, unchanged, truncated: false, lines }
}

const TextDiffModal: React.FC = () => {
  const diffItemIds = useClipboardStore((s) => s.diffItemIds)
  const setDiffItemIds = useClipboardStore((s) => s.setDiffItemIds)
  const history = useClipboardStore((s) => s.history)
  const copyRawText = useClipboardStore((s) => s.copyRawText)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const [result, setResult] = useState<TextDiffResult | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [onlyChanges, setOnlyChanges] = useState(false)

  useEffect(() => {
    if (!diffItemIds) {
      setResult(null)
      setError(null)
      return
    }
    const [leftId, rightId] = diffItemIds
    let active = true
    setLoading(true)
    setError(null)

    if (!isTauriRuntime()) {
      const leftItem = history.find((i) => i.id === leftId)
      const rightItem = history.find((i) => i.id === rightId)
      if (!leftItem || !rightItem) {
        setError(tx('找不到选中的条目', 'Selected items not found'))
      } else {
        setResult(
          buildDemoDiff(
            leftItem.title || leftItem.content.slice(0, 32),
            leftItem.type === 'image' ? leftItem.ocrText || '' : leftItem.content,
            rightItem.title || rightItem.content.slice(0, 32),
            rightItem.type === 'image' ? rightItem.ocrText || '' : rightItem.content,
          ),
        )
      }
      setLoading(false)
      return
    }

    void clipmasterAPI
      .diffTexts(leftId, rightId)
      .then((res) => {
        if (active) setResult(res)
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
  }, [diffItemIds, history, tx])

  const swapSides = () => {
    if (!diffItemIds) return
    setDiffItemIds([diffItemIds[1], diffItemIds[0]])
  }

  const copyUnifiedDiff = () => {
    if (!result) return
    const text = [
      `--- ${result.leftTitle}`,
      `+++ ${result.rightTitle}`,
      ...result.lines.map((line) => {
        const prefix = line.kind === 'add' ? '+' : line.kind === 'remove' ? '-' : ' '
        return `${prefix} ${line.text}`
      }),
    ].join('\n')
    void copyRawText(text).then((ok) => {
      if (ok) notify(tx('已复制统一 Diff 文本', 'Copied unified diff'), 'success')
    })
  }

  const visibleLines = result
    ? onlyChanges
      ? result.lines.filter((l) => l.kind !== 'equal')
      : result.lines
    : []

  return (
    <Dialog open={Boolean(diffItemIds)} onOpenChange={(open) => !open && setDiffItemIds(null)}>
      <DialogContent className="max-w-[780px] p-0 overflow-hidden">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <span>{tx('双条目差异对比', 'Compare Two Items')}</span>
            {result && (
              <div className="flex items-center gap-1.5 font-mono text-[11px]">
                <Badge variant="success">+{result.added}</Badge>
                <Badge
                  variant="outline"
                  className="border-destructive/35 bg-destructive/12 text-destructive"
                >
                  -{result.removed}
                </Badge>
                <Badge variant="subtle">={result.unchanged}</Badge>
              </div>
            )}
          </DialogTitle>
          <DialogDescription className="truncate">
            {result
              ? `${result.leftTitle}  ↔  ${result.rightTitle}`
              : tx('按行对比两条剪贴板内容的新增与删除', 'Line-by-line diff across two items')}
          </DialogDescription>
        </DialogHeader>

        <div className="px-5 py-3 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <Button type="button" variant="secondary" size="xs" onClick={swapSides}>
                <ArrowLeftRight className="h-3 w-3" />
                <span>{tx('交换左右', 'Swap')}</span>
              </Button>
              <Button
                type="button"
                variant={onlyChanges ? 'primary' : 'outline'}
                size="xs"
                onClick={() => setOnlyChanges((v) => !v)}
              >
                {onlyChanges
                  ? tx('显示全部行', 'Show all lines')
                  : tx('仅看差异行', 'Changes only')}
              </Button>
            </div>
            {result?.truncated && (
              <span className="text-[11px] text-warning">
                {tx('内容超长，已截断至前 2500 行', 'Truncated to first 2,500 lines')}
              </span>
            )}
          </div>

          <div className="max-h-[420px] overflow-auto rounded-lg border border-border bg-background/70 font-mono text-[11.5px] leading-[1.55]">
            {loading ? (
              <div className="flex items-center justify-center py-12 text-muted-foreground gap-2">
                <Loader2 className="h-4 w-4 animate-spin text-primary" />
                <span>{tx('正在计算差异...', 'Computing diff...')}</span>
              </div>
            ) : error ? (
              <div className="p-6 text-center text-[12px] text-destructive">{error}</div>
            ) : visibleLines.length === 0 ? (
              <div className="p-6 text-center text-[12px] text-muted-foreground">
                {tx('两条内容完全一致', 'No differences found')}
              </div>
            ) : (
              <table className="w-full border-collapse">
                <tbody>
                  {visibleLines.map((line, idx) => (
                    <tr
                      key={idx}
                      className={cn(
                        line.kind === 'add' && 'bg-success/12 text-foreground',
                        line.kind === 'remove' && 'bg-destructive/12 text-foreground',
                        line.kind === 'equal' && 'text-muted-foreground',
                      )}
                    >
                      <td className="w-10 select-none border-r border-border/50 px-2 py-0.5 text-right text-[10.5px] tabular-nums opacity-65">
                        {line.leftNo ?? ''}
                      </td>
                      <td className="w-10 select-none border-r border-border/50 px-2 py-0.5 text-right text-[10.5px] tabular-nums opacity-65">
                        {line.rightNo ?? ''}
                      </td>
                      <td
                        className={cn(
                          'w-5 select-none px-1.5 py-0.5 text-center font-semibold',
                          line.kind === 'add' && 'text-success',
                          line.kind === 'remove' && 'text-destructive',
                        )}
                      >
                        {line.kind === 'add' ? '+' : line.kind === 'remove' ? '-' : ' '}
                      </td>
                      <td className="whitespace-pre-wrap break-all px-2 py-0.5 selectable-text">
                        {line.text || ' '}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>

        <DialogFooter>
          <Button type="button" variant="ghost" onClick={() => setDiffItemIds(null)}>
            {tx('关闭', 'Close')}
          </Button>
          <Button type="button" variant="primary" disabled={!result} onClick={copyUnifiedDiff}>
            <Copy className="h-3.5 w-3.5" />
            <span>{tx('复制 Diff', 'Copy diff')}</span>
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default TextDiffModal
