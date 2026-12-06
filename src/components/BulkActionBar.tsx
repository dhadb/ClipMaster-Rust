import React, { useState } from 'react'
import { CheckSquare, Heart, ListOrdered, Pin, Tag, Trash2, X } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

const BulkActionBar: React.FC = () => {
  const selectionMode = useClipboardStore((s) => s.selectionMode)
  const selectedIds = useClipboardStore((s) => s.selectedIds)
  const selectAllFiltered = useClipboardStore((s) => s.selectAllFiltered)
  const clearSelection = useClipboardStore((s) => s.clearSelection)
  const batchUpdateItems = useClipboardStore((s) => s.batchUpdateItems)
  const deleteItems = useClipboardStore((s) => s.deleteItems)
  const startPasteQueue = useClipboardStore((s) => s.startPasteQueue)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()

  const [tagDraft, setTagDraft] = useState('')
  const [showTagInput, setShowTagInput] = useState(false)

  if (!selectionMode) return null

  const applyTag = () => {
    const clean = tagDraft.trim()
    if (!clean || selectedIds.length === 0) return
    void batchUpdateItems(selectedIds, { addTags: [clean] })
    setTagDraft('')
    setShowTagInput(false)
    notify(`已为 ${selectedIds.length} 条记录添加标签 #${clean}`, 'success')
  }

  return (
    <div
      className="mx-3 my-2 px-3 py-2 rounded-xl flex flex-wrap items-center justify-between gap-2 animate-fade-up shrink-0"
      style={{
        background: 'color-mix(in srgb, var(--color-primary) 14%, var(--bg-elevated))',
        border: '1px solid color-mix(in srgb, var(--color-primary) 40%, transparent)',
      }}
    >
      <div className="flex items-center gap-2 text-[12px] font-medium">
        <span style={{ color: 'var(--color-primary-light)' }}>
          {t('bulk.selected', { count: selectedIds.length })}
        </span>
        <button type="button" onClick={selectAllFiltered} className="btn-secondary py-1 px-2 text-[11px]">
          <CheckSquare size={12} />
          <span>{t('bulk.selectAll')}</span>
        </button>
      </div>

      <div className="flex items-center gap-1.5 flex-wrap">
        {showTagInput && (
          <div className="flex items-center gap-1">
            <input
              type="text"
              value={tagDraft}
              onChange={(e) => setTagDraft(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && applyTag()}
              placeholder="标签名..."
              className="w-24 px-2 py-1 rounded-lg text-[11px] outline-none selectable-text"
              style={{
                background: 'var(--bg-input)',
                border: '1px solid var(--border-card)',
                color: 'var(--text-primary)',
              }}
              autoFocus
            />
            <button type="button" onClick={applyTag} className="btn-primary py-1 px-2 text-[11px]">
              确定
            </button>
          </div>
        )}

        <button
          type="button"
          disabled={selectedIds.length === 0}
          onClick={() => {
            const count = selectedIds.length
            void startPasteQueue(selectedIds, true, false)
              .then(() =>
                notify(`已开启连填模式（共 ${count} 条）· 切回目标窗口直接连续 Ctrl+V 即可`, 'success'),
              )
              .catch((err) => notify(`开启连填失败: ${String(err)}`, 'danger'))
          }}
          className="btn-primary py-1 px-2.5 text-[11px] disabled:opacity-40"
          title="按勾选顺序依次推送到剪贴板，每次原生 Ctrl+V 后自动顶入下一条"
        >
          <ListOrdered size={12.5} />
          <span>连填模式 ({selectedIds.length})</span>
        </button>

        <button
          type="button"
          disabled={selectedIds.length === 0}
          onClick={() => void batchUpdateItems(selectedIds, { pinned: true })}
          className="btn-secondary py-1 px-2 text-[11px] disabled:opacity-40"
        >
          <Pin size={12} />
          <span>{t('bulk.pin')}</span>
        </button>

        <button
          type="button"
          disabled={selectedIds.length === 0}
          onClick={() => void batchUpdateItems(selectedIds, { favorited: true })}
          className="btn-secondary py-1 px-2 text-[11px] disabled:opacity-40"
        >
          <Heart size={12} />
          <span>{t('bulk.favorite')}</span>
        </button>

        <button
          type="button"
          disabled={selectedIds.length === 0}
          onClick={() => setShowTagInput((v) => !v)}
          className="btn-secondary py-1 px-2 text-[11px] disabled:opacity-40"
        >
          <Tag size={12} />
          <span>{t('bulk.addTag')}</span>
        </button>

        <button
          type="button"
          disabled={selectedIds.length === 0}
          onClick={() => {
            void deleteItems(selectedIds).then((count) => {
              if (count > 0) notify(t('toast.deleted', { count }), 'success', 'undo-delete')
            })
          }}
          className="btn-secondary py-1 px-2 text-[11px] disabled:opacity-40"
          style={{ color: 'var(--color-danger)' }}
        >
          <Trash2 size={12} />
          <span>{t('bulk.delete')}</span>
        </button>

        <button type="button" onClick={clearSelection} className="icon-action" title={t('bulk.exit')}>
          <X size={14} />
        </button>
      </div>
    </div>
  )
}

export default BulkActionBar
