import React, { useCallback, useEffect, useRef, useState } from 'react'
import { motion } from 'framer-motion'
import {
  BookmarkPlus,
  Braces,
  Clock3,
  Code2,
  FileImage,
  FolderOpen,
  Link2,
  Palette,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Sparkles,
  Star,
  Type,
  X,
} from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import type { SortMode, TimeFilter } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { cn } from '@/lib/cn'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Separator } from '@/components/ui/separator'
import { ActionTooltip } from '@/components/ui/tooltip'

const QUICK_CHIPS = [
  { id: null as string | null, icon: Type, key: 'search.allTypes' },
  { id: 'image', icon: FileImage, key: 'type.image' },
  { id: 'code', icon: Code2, key: 'type.code' },
  { id: 'json', icon: Braces, key: 'type.json' },
  { id: 'link', icon: Link2, key: 'type.link' },
  { id: 'color', icon: Palette, key: 'type.color' },
  { id: 'file-list', icon: FolderOpen, key: 'type.file-list' },
] as const

const SYNTAX_HINTS = [
  { token: 'is:pinned', zh: '仅置顶', en: 'Pinned' },
  { token: 'is:favorite', zh: '仅收藏', en: 'Favorited' },
  { token: 'type:code', zh: '代码片段', en: 'Code' },
  { token: 'type:json', zh: 'JSON 数据', en: 'JSON' },
  { token: 'type:link', zh: '网页链接', en: 'Links' },
  { token: 'type:image', zh: '图片记录', en: 'Images' },
  { token: 'has:rich', zh: '含富文本', en: 'Rich text' },
  { token: 'has:files', zh: '本地文件', en: 'Files' },
  { token: 'has:ocr', zh: '含图内文字', en: 'Image OCR' },
  { token: 'has:template', zh: '动态模板', en: 'Templates' },
]

const SearchBar: React.FC = () => {
  const searchQuery = useClipboardStore((s) => s.searchQuery)
  const setSearchQuery = useClipboardStore((s) => s.setSearchQuery)
  const rememberSearch = useClipboardStore((s) => s.rememberSearch)
  const historyLen = useClipboardStore((s) => s.history.length)
  const vaultLen = useClipboardStore((s) => s.vaultItems.length)
  const filteredHistory = useClipboardStore((s) => s.filteredHistory)
  const selectedId = useClipboardStore((s) => s.selectedId)
  const setSelectedId = useClipboardStore((s) => s.setSelectedId)
  const copyItem = useClipboardStore((s) => s.copyItem)
  const activeTab = useClipboardStore((s) => s.activeTab)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const filterType = useClipboardStore((s) => s.filterType)
  const setFilterType = useClipboardStore((s) => s.setFilterType)
  const sortMode = useClipboardStore((s) => s.sortMode)
  const setSortMode = useClipboardStore((s) => s.setSortMode)
  const timeFilter = useClipboardStore((s) => s.timeFilter)
  const setTimeFilter = useClipboardStore((s) => s.setTimeFilter)
  const workspaceFilter = useClipboardStore((s) => s.workspaceFilter)
  const resetFilters = useClipboardStore((s) => s.resetFilters)
  const recentSearches = useClipboardStore((s) => s.settings.recentSearches)
  const savedFilters = useClipboardStore((s) => s.settings.savedFilters)
  const updateSettings = useClipboardStore((s) => s.updateSettings)
  const activeTarget = useClipboardStore((s) => s.activeTarget)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()
  const tx = useTx()

  const [local, setLocal] = useState(searchQuery)
  const [focused, setFocused] = useState(false)
  const [filterOpen, setFilterOpen] = useState(false)
  const inputRef = useRef<HTMLInputElement>(null)
  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  useEffect(() => {
    setLocal(searchQuery)
  }, [searchQuery])

  useEffect(() => {
    const onFocusEvent = () => {
      inputRef.current?.focus()
      inputRef.current?.select()
    }
    window.addEventListener('clipmaster-focus-search', onFocusEvent)
    return () => window.removeEventListener('clipmaster-focus-search', onFocusEvent)
  }, [])

  useEffect(() => {
    const onGlobalKey = (e: KeyboardEvent) => {
      if (
        (e.ctrlKey || e.metaKey) &&
        (e.key.toLowerCase() === 'f' || e.key.toLowerCase() === 'k')
      ) {
        e.preventDefault()
        inputRef.current?.focus()
        inputRef.current?.select()
      }
    }
    window.addEventListener('keydown', onGlobalKey)
    return () => window.removeEventListener('keydown', onGlobalKey)
  }, [])

  const onChange = useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      const val = e.target.value
      setLocal(val)
      if (debounceRef.current) clearTimeout(debounceRef.current)
      debounceRef.current = setTimeout(() => setSearchQuery(val), 75)
    },
    [setSearchQuery],
  )

  const onClear = useCallback(() => {
    if (debounceRef.current) clearTimeout(debounceRef.current)
    setLocal('')
    setSearchQuery('')
    inputRef.current?.focus()
  }, [setSearchQuery])

  const onInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (filteredHistory.length === 0) return
      const idx = filteredHistory.findIndex((i) => i.id === selectedId)
      const nextIdx =
        e.key === 'ArrowDown'
          ? idx < filteredHistory.length - 1
            ? idx + 1
            : 0
          : idx > 0
            ? idx - 1
            : filteredHistory.length - 1
      const nextId = filteredHistory[nextIdx]?.id ?? null
      setSelectedId(nextId)
      window.dispatchEvent(new CustomEvent('clipmaster-scroll-index', { detail: nextIdx }))
      return
    }
    if (e.key === 'Enter' && selectedId) {
      e.preventDefault()
      if (local.trim()) rememberSearch(local.trim())
      const plain = e.shiftKey
      void copyItem(selectedId, {
        pasteAfterCopy: viewMode === 'quick',
        plainTextOnly: plain,
      }).then((ok) => {
        if (ok && viewMode !== 'quick') {
          notify(plain ? t('toast.copiedPlain') : t('toast.copied'), 'success')
        }
      })
      return
    }
    if (e.key === 'Tab' && selectedId) {
      e.preventDefault()
      setSmartActionItemId(selectedId)
      return
    }
    if (e.key === 'Escape') {
      if (local) {
        e.preventDefault()
        onClear()
      } else {
        inputRef.current?.blur()
      }
    }
  }

  const insertToken = (token: string) => {
    const trimmed = local.trim()
    const next = trimmed ? `${trimmed} ${token} ` : `${token} `
    setLocal(next)
    setSearchQuery(next)
    inputRef.current?.focus()
  }

  const saveCurrentFilter = () => {
    const q = local.trim().slice(0, 160)
    const fallbackLabel =
      timeFilter === 'today'
        ? t('search.timeToday')
        : timeFilter === 'week'
          ? t('search.timeWeek')
          : tx('常用筛选', 'Saved Filter')
    const label = (q || filterType || fallbackLabel).slice(0, 32)
    const newFilter = {
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      label,
      query: q,
      filterType,
      timeFilter,
      sortMode,
    }
    void updateSettings({ savedFilters: [...savedFilters, newFilter].slice(-24) })
    notify(tx(`已保存智能集合「${label}」`, `Saved collection "${label}"`), 'success')
    setFilterOpen(false)
  }

  const hasActiveFilter = Boolean(
    local || filterType || workspaceFilter || timeFilter !== 'all' || sortMode !== 'newest',
  )
  const showSyntaxSuggestions =
    focused && (local.endsWith(':') || local.endsWith('#') || local.trim() === '?')

  return (
    <div className="shrink-0 border-b border-border bg-background">
      {/* Borderless Raycast-style Command Search Row */}
      <div className="relative flex h-12 items-center gap-2.5 px-4">
        <Search
          className={cn(
            'h-4 w-4 shrink-0 transition-colors',
            focused ? 'text-primary' : 'text-muted-foreground',
          )}
          strokeWidth={1.75}
        />

        <input
          ref={inputRef}
          type="text"
          value={local}
          onChange={onChange}
          onFocus={() => setFocused(true)}
          onBlur={() => setTimeout(() => setFocused(false), 160)}
          onKeyDown={onInputKeyDown}
          placeholder={
            viewMode === 'quick' ? t('search.quickPlaceholder') : t('search.placeholder')
          }
          className="flex-1 min-w-0 bg-transparent text-[13.5px] text-foreground placeholder:text-muted-foreground/75 outline-none selectable-text"
          autoFocus={viewMode === 'quick'}
        />

        {local && (
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            onClick={onClear}
            aria-label={t('search.clear')}
          >
            <X className="h-3.5 w-3.5" />
          </Button>
        )}

        {!focused && !local && viewMode === 'library' && (
          <kbd className="kbd-key hidden sm:inline-flex">Ctrl K</kbd>
        )}

        <Badge variant="subtle" className="shrink-0">
          {hasActiveFilter
            ? t('search.filteredCount', {
                filtered: filteredHistory.length,
                total: activeTab === 'vault' ? vaultLen : historyLen,
              })
            : t('search.totalCount', { count: activeTab === 'vault' ? vaultLen : historyLen })}
        </Badge>

        {/* Radix Popover for Filters & Sort */}
        <Popover open={filterOpen} onOpenChange={setFilterOpen}>
          <ActionTooltip label={t('search.filters')} side="bottom">
            <PopoverTrigger asChild>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                className={cn(
                  (filterOpen || timeFilter !== 'all' || sortMode !== 'newest') &&
                    'bg-primary/15 text-primary hover:bg-primary/20',
                )}
                aria-label={t('search.filters')}
              >
                <SlidersHorizontal className="h-3.5 w-3.5" strokeWidth={1.75} />
              </Button>
            </PopoverTrigger>
          </ActionTooltip>

          <PopoverContent align="end" className="w-[330px] space-y-3 p-3.5">
            <div className="space-y-1.5">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                {tx('时间范围', 'Time Range')}
              </div>
              <div className="grid grid-cols-3 gap-1 rounded-lg bg-foreground/[0.04] p-1">
                {(['all', 'today', 'week'] as TimeFilter[]).map((tf) => (
                  <button
                    key={tf}
                    type="button"
                    onClick={() => setTimeFilter(tf)}
                    className={cn(
                      'rounded-md py-1 text-[11.5px] font-medium transition-colors',
                      timeFilter === tf
                        ? 'bg-elevated text-foreground shadow-sm'
                        : 'text-muted-foreground hover:text-foreground',
                    )}
                  >
                    {tf === 'all'
                      ? t('search.timeAll')
                      : tf === 'today'
                        ? t('search.timeToday')
                        : t('search.timeWeek')}
                  </button>
                ))}
              </div>
            </div>

            <div className="space-y-1.5">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                {tx('排序方式', 'Sort By')}
              </div>
              <div className="grid grid-cols-4 gap-1 rounded-lg bg-foreground/[0.04] p-1">
                {(['newest', 'smart', 'most-used', 'oldest'] as SortMode[]).map((sm) => (
                  <button
                    key={sm}
                    type="button"
                    onClick={() => setSortMode(sm)}
                    className={cn(
                      'rounded-md py-1 text-[11px] font-medium transition-colors',
                      sortMode === sm
                        ? 'bg-elevated text-foreground shadow-sm'
                        : 'text-muted-foreground hover:text-foreground',
                    )}
                  >
                    {sm === 'newest'
                      ? t('search.sortNewest')
                      : sm === 'smart'
                        ? tx('智能', 'Smart')
                        : sm === 'most-used'
                          ? t('search.sortUsed')
                          : t('search.sortOldest')}
                  </button>
                ))}
              </div>
            </div>

            {recentSearches.length > 0 && (
              <>
                <Separator />
                <div className="space-y-1.5">
                  <div className="flex items-center gap-1.5 text-[11px] font-medium text-muted-foreground">
                    <Clock3 className="h-3 w-3" />
                    <span>{tx('最近搜索', 'Recent Searches')}</span>
                  </div>
                  <div className="flex flex-wrap gap-1">
                    {recentSearches.slice(0, 6).map((q) => (
                      <button
                        key={q}
                        type="button"
                        onClick={() => {
                          setLocal(q)
                          setSearchQuery(q)
                          setFilterOpen(false)
                        }}
                        className="max-w-[140px] truncate rounded-md bg-foreground/[0.05] px-2 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-foreground/[0.1] hover:text-foreground"
                      >
                        {q}
                      </button>
                    ))}
                  </div>
                </div>
              </>
            )}

            {hasActiveFilter && (
              <>
                <Separator />
                <div className="flex items-center gap-2">
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={saveCurrentFilter}
                    className="flex-1"
                  >
                    <BookmarkPlus className="h-3.5 w-3.5" />
                    <span>{t('search.saveFilter')}</span>
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    onClick={() => {
                      resetFilters()
                      setFilterOpen(false)
                    }}
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    <span>{t('search.reset')}</span>
                  </Button>
                </div>
              </>
            )}
          </PopoverContent>
        </Popover>

        {/* Inline Syntax Hints Floating Overlay */}
        {showSyntaxSuggestions && (
          <div className="absolute left-3 right-3 top-11 z-40 rounded-lg border border-border-strong bg-popover/95 p-2.5 shadow-xl backdrop-blur-xl animate-in fade-in-0 zoom-in-95">
            <div className="px-1 pb-2 text-[11px] text-muted-foreground">
              {t('search.syntaxHint')}
            </div>
            <div className="flex flex-wrap gap-1.5">
              {SYNTAX_HINTS.map((h) => (
                <button
                  key={h.token}
                  type="button"
                  onMouseDown={(e) => {
                    e.preventDefault()
                    insertToken(h.token)
                  }}
                  className="inline-flex items-center gap-1.5 rounded-md border border-border bg-foreground/[0.04] px-2 py-1 text-[11px] transition-colors hover:bg-foreground/[0.08]"
                >
                  <span className="font-mono text-primary">{h.token}</span>
                  <span className="text-muted-foreground">{tx(h.zh, h.en)}</span>
                </button>
              ))}
            </div>
          </div>
        )}
      </div>

      {/* Compact Type Filter Strip + Context Target Pill */}
      <div className="flex items-center justify-between gap-2 px-3.5 pb-2.5">
        <div className="flex items-center gap-1 overflow-x-auto no-scrollbar">
          {viewMode === 'quick' && (
            <button
              type="button"
              onClick={() => setActiveTab(activeTab === 'favorites' ? 'history' : 'favorites')}
              className={cn(
                'relative inline-flex h-6 shrink-0 items-center gap-1.5 rounded-md px-2 text-[11.5px] font-medium transition-colors',
                activeTab === 'favorites'
                  ? 'bg-primary/15 text-primary'
                  : 'text-muted-foreground hover:bg-foreground/[0.05] hover:text-foreground',
              )}
            >
              <Star className="h-3 w-3" strokeWidth={1.75} />
              <span>{t('nav.favorites')}</span>
            </button>
          )}

          {QUICK_CHIPS.map(({ id, icon: Icon, key }) => {
            const active = filterType === id && (id !== null || activeTab !== 'favorites')
            return (
              <button
                key={id ?? 'all'}
                type="button"
                onClick={() => {
                  if (id === null && activeTab === 'favorites') setActiveTab('history')
                  setFilterType(id)
                }}
                className={cn(
                  'relative inline-flex h-6 shrink-0 items-center gap-1.5 rounded-md px-2 text-[11.5px] font-medium transition-colors',
                  active
                    ? 'text-foreground'
                    : 'text-muted-foreground hover:bg-foreground/[0.05] hover:text-foreground',
                )}
              >
                {active && (
                  <motion.span
                    layoutId="type-chip-active"
                    transition={{ type: 'spring', stiffness: 520, damping: 38 }}
                    className="absolute inset-0 rounded-md bg-foreground/[0.08] border border-border-strong/50"
                  />
                )}
                <Icon
                  className={cn('relative z-10 h-3 w-3', active && 'text-primary')}
                  strokeWidth={1.75}
                />
                <span className="relative z-10">{t(key as Parameters<typeof t>[0])}</span>
              </button>
            )
          })}
        </div>

        {activeTarget && (
          <button
            type="button"
            onClick={() => setSortMode(sortMode === 'smart' ? 'newest' : 'smart')}
            className={cn(
              'hidden sm:inline-flex h-6 shrink-0 items-center gap-1 rounded-md border px-2 text-[10.5px] font-medium transition-colors whitespace-nowrap',
              sortMode === 'smart'
                ? 'border-primary/40 bg-primary/15 text-primary'
                : 'border-border bg-foreground/[0.03] text-muted-foreground hover:text-foreground',
            )}
            title={tx('点击切换上下文智能排序', 'Toggle context-aware smart ranking')}
          >
            <Sparkles className="h-3 w-3 shrink-0" />
            <span className="max-w-[96px] truncate">{activeTarget.workspace}</span>
          </button>
        )}
      </div>
    </div>
  )
}

export default SearchBar
