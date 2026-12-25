import React, { useState } from 'react'
import {
  CheckSquare,
  ChevronDown,
  ClipboardCopy,
  GitCompare,
  Heart,
  Pin,
  Tag,
  Trash2,
  X,
  Zap,
} from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Input } from '@/components/ui/input'

const BulkActionBar: React.FC = () => {
  const selectionMode = useClipboardStore((s) => s.selectionMode)
  const selectedIds = useClipboardStore((s) => s.selectedIds)
  const selectAllFiltered = useClipboardStore((s) => s.selectAllFiltered)
  const clearSelection = useClipboardStore((s) => s.clearSelection)
  const batchUpdateItems = useClipboardStore((s) => s.batchUpdateItems)
  const startPasteQueue = useClipboardStore((s) => s.startPasteQueue)
  const mergeCopyItems = useClipboardStore((s) => s.mergeCopyItems)
  const setDiffItemIds = useClipboardStore((s) => s.setDiffItemIds)
  const deleteItems = useClipboardStore((s) => s.deleteItems)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()
  const tx = useTx()

  const [tagDraft, setTagDraft] = useState('')
  const [showTagInput, setShowTagInput] = useState(false)

  if (!selectionMode) return null

  const applyTag = async () => {
    const clean = tagDraft.trim()
    if (!clean || selectedIds.length === 0) return
    try {
      await batchUpdateItems(selectedIds, { addTags: [clean] })
      setTagDraft('')
      setShowTagInput(false)
      notify(
        tx(
          `已为 ${selectedIds.length} 条记录添加标签 #${clean}`,
          `Added #${clean} to ${selectedIds.length} item(s)`,
        ),
        'success',
      )
    } catch (err) {
      notify(String(err), 'danger')
    }
  }

  return (
    <div className="mx-3.5 mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-primary/30 bg-primary/[0.08] px-3 py-1.5 shrink-0 animate-in fade-in-0 slide-in-from-top-1">
      <div className="flex items-center gap-2">
        <span className="text-[12px] font-semibold text-primary">
          {t('bulk.selected', { count: selectedIds.length })}
        </span>
        <Button type="button" variant="secondary" size="xs" onClick={selectAllFiltered}>
          <CheckSquare className="h-3 w-3" />
          <span>{t('bulk.selectAll')}</span>
        </Button>
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        {showTagInput && (
          <div className="flex items-center gap-1.5">
            <Input
              value={tagDraft}
              onChange={(e) => setTagDraft(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && void applyTag()}
              placeholder={tx('标签名...', 'Tag...')}
              className="h-6 w-28 text-[11.5px]"
              autoFocus
            />
            <Button type="button" variant="primary" size="xs" onClick={() => void applyTag()}>
              {tx('确定', 'Apply')}
            </Button>
          </div>
        )}

        <Button
          type="button"
          variant="primary"
          size="xs"
          disabled={selectedIds.length === 0}
          onClick={() => {
            void startPasteQueue(selectedIds, true, false)
              .then(() => {
                clearSelection()
                notify(
                  tx(
                    '已启动自动连填队列，切回表单连续按 Ctrl+V 即可逐条粘贴',
                    'Auto-advance paste queue started — press Ctrl+V repeatedly',
                  ),
                  'success',
                )
              })
              .catch((err) => notify(String(err), 'danger'))
          }}
        >
          <Zap className="h-3 w-3" />
          <span>{tx('开启连填', 'Auto-Fill Queue')}</span>
        </Button>

        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button type="button" variant="secondary" size="xs" disabled={selectedIds.length === 0}>
              <ClipboardCopy className="h-3 w-3" />
              <span>{tx('合并复制', 'Merge Copy')}</span>
              <ChevronDown className="h-3 w-3 opacity-65" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {(
              [
                { id: 'newline', zh: '按换行拼接 (\\n)', en: 'Join with newline' },
                { id: 'blank-line', zh: '按空行拼接 (\\n\\n)', en: 'Join with blank line' },
                { id: 'comma', zh: '按逗号拼接 (, )', en: 'Join with comma' },
                { id: 'markdown-list', zh: 'Markdown 列表 (- )', en: 'Markdown list' },
              ] as const
            ).map((opt) => (
              <DropdownMenuItem
                key={opt.id}
                onSelect={() => {
                  void mergeCopyItems(selectedIds, opt.id)
                    .then((ok) => {
                      if (ok) {
                        notify(
                          tx(
                            `已合并复制 ${selectedIds.length} 条记录`,
                            `Merged & copied ${selectedIds.length} item(s)`,
                          ),
                          'success',
                        )
                      }
                    })
                    .catch((err) => notify(String(err), 'danger'))
                }}
              >
                {tx(opt.zh, opt.en)}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>

        {selectedIds.length === 2 && (
          <Button
            type="button"
            variant="secondary"
            size="xs"
            onClick={() => setDiffItemIds([selectedIds[0], selectedIds[1]])}
          >
            <GitCompare className="h-3 w-3" />
            <span>{tx('双条对比', 'Diff (2)')}</span>
          </Button>
        )}

        <Button
          type="button"
          variant="secondary"
          size="xs"
          disabled={selectedIds.length === 0}
          onClick={() =>
            void batchUpdateItems(selectedIds, { pinned: true }).catch((err) =>
              notify(String(err), 'danger'),
            )
          }
        >
          <Pin className="h-3 w-3" />
          <span>{t('bulk.pin')}</span>
        </Button>

        <Button
          type="button"
          variant="secondary"
          size="xs"
          disabled={selectedIds.length === 0}
          onClick={() =>
            void batchUpdateItems(selectedIds, { favorited: true }).catch((err) =>
              notify(String(err), 'danger'),
            )
          }
        >
          <Heart className="h-3 w-3" />
          <span>{t('bulk.favorite')}</span>
        </Button>

        <Button
          type="button"
          variant="secondary"
          size="xs"
          disabled={selectedIds.length === 0}
          onClick={() => setShowTagInput((v) => !v)}
        >
          <Tag className="h-3 w-3" />
          <span>{t('bulk.addTag')}</span>
        </Button>

        <Button
          type="button"
          variant="destructive"
          size="xs"
          disabled={selectedIds.length === 0}
          onClick={() => {
            void deleteItems(selectedIds)
              .then((count) => {
                if (count > 0) notify(t('toast.deleted', { count }), 'success', 'undo-delete')
              })
              .catch((err) => notify(String(err), 'danger'))
          }}
        >
          <Trash2 className="h-3 w-3" />
          <span>{t('bulk.delete')}</span>
        </Button>

        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          onClick={clearSelection}
          title={t('bulk.exit')}
        >
          <X className="h-3.5 w-3.5" />
        </Button>
      </div>
    </div>
  )
}

export default BulkActionBar
