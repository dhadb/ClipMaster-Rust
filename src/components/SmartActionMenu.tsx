import React, { useEffect, useMemo, useState } from 'react'
import { Copy, ShieldCheck, Sparkles, Wand2, Zap } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useClipboardStore } from '@/store/clipboardStore'
import type { SmartActionPreview } from '@/types/clipboard'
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

const SmartActionMenu: React.FC = () => {
  const itemId = useClipboardStore((s) => s.smartActionItemId)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const setRedactorModalItemId = useClipboardStore((s) => s.setRedactorModalItemId)
  const history = useClipboardStore((s) => s.history)
  const vaultItems = useClipboardStore((s) => s.vaultItems)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const item = useMemo(
    () =>
      itemId
        ? (history.find((i) => i.id === itemId) ?? vaultItems.find((i) => i.id === itemId) ?? null)
        : null,
    [history, vaultItems, itemId],
  )

  const [actions, setActions] = useState<SmartActionPreview[]>([])
  const [loading, setLoading] = useState(false)
  const [activeIdx, setActiveIdx] = useState(0)
  const [pendingScriptConfirm, setPendingScriptConfirm] = useState<{
    action: SmartActionPreview
    pasteAfter: boolean
  } | null>(null)

  useEffect(() => {
    setPendingScriptConfirm(null)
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

  useEffect(() => {
    setPendingScriptConfirm(null)
  }, [activeIdx])

  const execute = async (action: SmartActionPreview, pasteAfter: boolean) => {
    if (!item || !isTauriRuntime()) return
    if (action.id.startsWith('script:') && pendingScriptConfirm?.action.id !== action.id) {
      setPendingScriptConfirm({ action, pasteAfter })
      return
    }
    setPendingScriptConfirm(null)
    try {
      const res = await clipmasterAPI.runSmartAction({
        itemId: item.id,
        actionId: action.id,
        pasteAfter,
      })
      setSmartActionItemId(null)
      notify(res.pasted ? `${res.title}${tx('并已粘贴', ' & pasted')}` : res.title, 'success')
    } catch (err) {
      notify(`${tx('转换失败', 'Transform failed')}: ${String(err)}`, 'danger')
    }
  }

  useEffect(() => {
    if (!item) return
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        e.stopPropagation()
        if (pendingScriptConfirm) {
          setPendingScriptConfirm(null)
        } else {
          setSmartActionItemId(null)
        }
        return
      }
      if (e.key === 'Tab') {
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
        if (pendingScriptConfirm) {
          void execute(pendingScriptConfirm.action, pendingScriptConfirm.pasteAfter)
          return
        }
        const target = actions[activeIdx]
        if (target) {
          void execute(target, viewMode === 'quick' && !e.shiftKey)
        }
      }
    }
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [actions, activeIdx, item, pendingScriptConfirm, setSmartActionItemId, viewMode])

  if (!item) return null
  const activeAction = actions[activeIdx] ?? null

  return (
    <Dialog open={Boolean(item)} onOpenChange={(open) => !open && setSmartActionItemId(null)}>
      <DialogContent className="max-w-[700px] max-h-[82vh] flex flex-col p-0 overflow-hidden">
        <DialogHeader className="pr-12">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2.5 min-w-0">
              <span className="flex h-7 w-7 items-center justify-center rounded-md bg-primary/15 text-primary shrink-0">
                <Wand2 className="h-3.5 w-3.5" />
              </span>
              <div className="min-w-0">
                <DialogTitle className="flex items-center gap-2">
                  <span>{tx('微型转换管道 · Smart Actions', 'Smart Actions Pipeline')}</span>
                  <kbd className="kbd-key">Tab</kbd>
                </DialogTitle>
                <p className="mt-0.5 truncate text-[11px] font-normal text-muted-foreground">
                  {item.type === 'image'
                    ? item.ocrText?.slice(0, 64) || item.content
                    : item.content.replace(/\s+/g, ' ').slice(0, 72)}
                </p>
              </div>
            </div>

            {item.type !== 'image' && (
              <Button
                type="button"
                variant="secondary"
                size="xs"
                onClick={() => {
                  setSmartActionItemId(null)
                  setRedactorModalItemId(item.id)
                }}
              >
                <ShieldCheck className="h-3 w-3" />
                <span>{tx('脱敏对比', 'Redact Diff')}</span>
              </Button>
            )}
          </div>
        </DialogHeader>

        <div className="flex-1 min-h-0 flex flex-col sm:flex-row overflow-hidden">
          <div className="sm:w-[54%] overflow-y-auto border-b sm:border-b-0 sm:border-r border-border p-2 space-y-1">
            {loading ? (
              <div className="py-10 text-center text-[12px] text-muted-foreground">
                {tx('正在本地嗅探可用转换...', 'Analyzing available transforms...')}
              </div>
            ) : actions.length === 0 ? (
              <div className="py-10 text-center text-[12px] text-muted-foreground space-y-1.5">
                <Sparkles className="h-5 w-5 mx-auto opacity-60" />
                <div>
                  {tx(
                    '当前条目暂无推荐的瞬时转换动作',
                    'No instant transforms available for this item',
                  )}
                </div>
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
                    className={cn(
                      'w-full text-left px-3 py-2 rounded-lg transition-colors flex items-start justify-between gap-2',
                      selected
                        ? 'bg-primary/[0.12] ring-1 ring-primary/35'
                        : 'hover:bg-foreground/[0.04]',
                    )}
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <Badge variant="subtle" className="text-[10px] text-primary">
                          {act.category}
                        </Badge>
                        <span className="text-[12.5px] font-medium text-foreground truncate">
                          {act.title}
                        </span>
                      </div>
                      <div className="text-[11px] text-muted-foreground mt-0.5 truncate">
                        {act.subtitle}
                      </div>
                    </div>
                    {act.badge && (
                      <Badge variant="success" className="shrink-0 text-[10px]">
                        {act.badge}
                      </Badge>
                    )}
                  </button>
                )
              })
            )}
          </div>

          <div className="sm:w-[46%] flex flex-col min-h-[180px] bg-surface/50 p-3 space-y-2">
            <div className="text-[11px] font-semibold text-muted-foreground">
              {pendingScriptConfirm
                ? tx('确认执行本地脚本', 'Confirm Local Script Execution')
                : tx('实时输出预览（本地 Rust 计算）', 'Live Preview (Local Rust)')}
            </div>
            {pendingScriptConfirm && (
              <div className="rounded-lg border border-warning/40 bg-warning/10 p-2.5 space-y-2 text-[11.5px]">
                <div className="font-medium text-warning">
                  {tx(
                    '即将直接运行以下本地命令（无 Shell）：',
                    'About to execute this local command directly (no shell):',
                  )}
                </div>
                <pre className="whitespace-pre-wrap break-all font-mono text-[11px] text-foreground">
                  {pendingScriptConfirm.action.preview}
                </pre>
                <div className="flex items-center justify-end gap-1.5">
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    onClick={() => setPendingScriptConfirm(null)}
                  >
                    {tx('取消', 'Cancel')}
                  </Button>
                  <Button
                    type="button"
                    variant="primary"
                    size="xs"
                    onClick={() =>
                      void execute(pendingScriptConfirm.action, pendingScriptConfirm.pasteAfter)
                    }
                  >
                    {tx('确认运行脚本', 'Confirm & Run')}
                  </Button>
                </div>
              </div>
            )}
            <div className="flex-1 overflow-auto rounded-lg border border-border bg-background/70 p-2.5 selectable-text">
              <pre className="text-[11.5px] font-mono leading-relaxed whitespace-pre-wrap break-all text-foreground">
                {activeAction?.preview ||
                  tx('选择左侧任意动作查看瞬时转换结果', 'Select an action to preview')}
              </pre>
            </div>
          </div>
        </div>

        <DialogFooter className="justify-between">
          <span className="text-[11px] text-muted-foreground">
            {tx(
              '↑↓ 选择 · Enter 执行 · Shift+Enter 仅复制 · Esc 关闭',
              '↑↓ Select · Enter Run · Shift+Enter Copy · Esc Close',
            )}
          </span>
          {activeAction && (
            <div className="flex items-center gap-1.5">
              <Button
                type="button"
                variant="outline"
                size="xs"
                onClick={() => void execute(activeAction, false)}
              >
                <Copy className="h-3 w-3" />
                <span>{tx('复制结果', 'Copy')}</span>
              </Button>
              {viewMode === 'quick' && (
                <Button
                  type="button"
                  variant="primary"
                  size="xs"
                  onClick={() => void execute(activeAction, true)}
                >
                  <Zap className="h-3 w-3" />
                  <span>{tx('直接贴出', 'Paste')}</span>
                </Button>
              )}
            </div>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default SmartActionMenu
