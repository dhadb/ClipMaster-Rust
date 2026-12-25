import React, { useMemo } from 'react'
import { ChevronRight, FolderHeart, Sparkles, Trash2 } from 'lucide-react'
import { filterHistory, useClipboardStore } from '@/store/clipboardStore'
import { createClipboardSearchIndex } from '@/utils/search'
import { useI18n } from '@/i18n'
import type { SavedFilter } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'

const CollectionsPanel: React.FC = () => {
  const savedFilters = useClipboardStore((s) => s.settings.savedFilters)
  const history = useClipboardStore((s) => s.history)
  const updateSettings = useClipboardStore((s) => s.updateSettings)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const setSearchQuery = useClipboardStore((s) => s.setSearchQuery)
  const setFilterType = useClipboardStore((s) => s.setFilterType)
  const setTimeFilter = useClipboardStore((s) => s.setTimeFilter)
  const setSortMode = useClipboardStore((s) => s.setSortMode)
  const { t, typeLabel } = useI18n()
  const tx = useTx()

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
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-[920px] px-8 py-7 space-y-6 animate-in fade-in-0 duration-200">
        <header className="space-y-1">
          <h1 className="text-[20px] font-semibold tracking-tight text-foreground">
            {t('nav.collections')}
          </h1>
          <p className="text-[12.5px] text-muted-foreground">
            {tx(
              '将高频搜索词、类型与时间条件保存为动态集合，随剪贴板变化实时更新',
              'Save frequent queries, types, and time ranges as live smart collections',
            )}
          </p>
        </header>

        {savedFilters.length === 0 ? (
          <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border p-12 text-center">
            <div className="mb-3 flex h-11 w-11 items-center justify-center rounded-xl bg-primary/12 text-primary">
              <Sparkles className="h-5 w-5" />
            </div>
            <div className="text-[13.5px] font-semibold text-foreground">
              {tx('还没有保存的智能集合', 'No saved collections yet')}
            </div>
            <p className="mt-1 max-w-sm text-[12px] text-muted-foreground">
              {tx(
                '在搜索栏输入筛选条件并点击右侧筛选按钮中的「保存为智能集合」即可创建',
                'Enter search criteria, open Filters & Sort, and click "Save Collection" to create one.',
              )}
            </p>
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            {savedFilters.map((f) => {
              const count = filterHistory(
                history,
                'history',
                f.query,
                f.filterType,
                null,
                f.sortMode,
                f.timeFilter,
                index,
              ).length
              return (
                <div
                  key={f.id}
                  onClick={() => openCollection(f)}
                  role="button"
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault()
                      openCollection(f)
                    }
                  }}
                  className="group flex items-center justify-between gap-3 rounded-xl border border-border bg-surface/50 p-4 transition-colors hover:border-border-strong hover:bg-foreground/[0.04]"
                >
                  <div className="flex items-start gap-3 min-w-0">
                    <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-primary/12 text-primary">
                      <FolderHeart className="h-4 w-4" />
                    </span>
                    <div className="min-w-0 space-y-1.5">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-[13.5px] font-semibold text-foreground">
                          {f.label}
                        </span>
                        <Badge variant="subtle">{count}</Badge>
                      </div>
                      <div className="flex flex-wrap items-center gap-1">
                        <Badge variant="secondary">{f.query || tx('全部关键词', 'All text')}</Badge>
                        {f.filterType && <Badge variant="accent">{typeLabel(f.filterType)}</Badge>}
                        {f.timeFilter !== 'all' && (
                          <Badge variant="outline">
                            {f.timeFilter === 'today'
                              ? t('search.timeToday')
                              : t('search.timeWeek')}
                          </Badge>
                        )}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-1 shrink-0">
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-xs"
                      onClick={(e) => {
                        e.stopPropagation()
                        removeCollection(f.id)
                      }}
                      className="opacity-0 group-hover:opacity-100 hover:bg-destructive/15 hover:text-destructive"
                      title={t('item.delete')}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                    <ChevronRight className="h-4 w-4 text-muted-foreground transition-transform group-hover:translate-x-0.5" />
                  </div>
                </div>
              )
            })}
          </div>
        )}
      </div>
    </div>
  )
}

export default CollectionsPanel
