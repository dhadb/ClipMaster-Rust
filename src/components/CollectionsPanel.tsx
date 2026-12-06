import React, { useMemo } from 'react'
import { FolderHeart, Trash2, ArrowRight, Sparkles } from 'lucide-react'
import { useClipboardStore, filterHistory } from '../store/clipboardStore'
import { createClipboardSearchIndex } from '../utils/search'
import type { SavedFilter } from '../types/clipboard'

const CollectionsPanel: React.FC = () => {
  const savedFilters = useClipboardStore((s) => s.settings.savedFilters)
  const history = useClipboardStore((s) => s.history)
  const updateSettings = useClipboardStore((s) => s.updateSettings)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const setSearchQuery = useClipboardStore((s) => s.setSearchQuery)
  const setFilterType = useClipboardStore((s) => s.setFilterType)
  const setTimeFilter = useClipboardStore((s) => s.setTimeFilter)
  const setSortMode = useClipboardStore((s) => s.setSortMode)

  const index = useMemo(() => createClipboardSearchIndex(history), [history])

  const openCollection = (f: SavedFilter) => {
    setSearchQuery(f.query)
    setFilterType(f.filterType)
    setTimeFilter(f.timeFilter)
    setSortMode(f.sortMode)
    setActiveTab('history')
  }

  const removeCollection = (id: string) => {
    void updateSettings({ savedFilters: savedFilters.filter((f) => f.id !== id) })
  }

  return (
    <div className="h-full overflow-y-auto p-5 space-y-4">
      <div>
        <h2 className="text-[16px] font-semibold" style={{ color: 'var(--text-primary)' }}>
          智能集合
        </h2>
        <p className="text-[12px] mt-0.5" style={{ color: 'var(--text-tertiary)' }}>
          将高频搜索词、类型与时间条件保存为动态集合，随剪贴板变化实时更新
        </p>
      </div>

      {savedFilters.length === 0 ? (
        <div
          className="p-10 rounded-2xl flex flex-col items-center justify-center text-center"
          style={{ background: 'var(--bg-surface)', border: '1px solid var(--border-card)' }}
        >
          <Sparkles size={26} style={{ color: 'var(--color-primary-light)' }} className="mb-3" />
          <div className="text-[13.5px] font-medium" style={{ color: 'var(--text-primary)' }}>
            还没有保存的智能集合
          </div>
          <p className="text-[12px] mt-1 max-w-xs" style={{ color: 'var(--text-tertiary)' }}>
            在搜索栏输入筛选条件并点击右侧筛选按钮中的「保存为智能集合」即可创建
          </p>
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {savedFilters.map((f) => {
            const count = filterHistory(history, 'history', f.query, f.filterType, null, f.sortMode, f.timeFilter, index).length
            return (
              <div
                key={f.id}
                onClick={() => openCollection(f)}
                className="clip-card p-3.5 cursor-pointer flex items-center justify-between gap-3"
              >
                <div className="flex items-center gap-3 min-w-0">
                  <div
                    className="w-9 h-9 rounded-xl flex items-center justify-center shrink-0"
                    style={{
                      background: 'color-mix(in srgb, var(--color-primary) 16%, transparent)',
                      color: 'var(--color-primary-light)',
                    }}
                  >
                    <FolderHeart size={16} />
                  </div>
                  <div className="min-w-0">
                    <div className="text-[13px] font-semibold truncate" style={{ color: 'var(--text-primary)' }}>
                      {f.label}
                    </div>
                    <div className="text-[11px] truncate mt-0.5" style={{ color: 'var(--text-tertiary)' }}>
                      {f.query || '全部关键词'} {f.filterType ? `· type:${f.filterType}` : ''} · {count} 条匹配
                    </div>
                  </div>
                </div>

                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation()
                      removeCollection(f.id)
                    }}
                    className="icon-action danger"
                  >
                    <Trash2 size={13.5} />
                  </button>
                  <ArrowRight size={14} style={{ color: 'var(--text-tertiary)' }} />
                </div>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}

export default CollectionsPanel
