import React, { useCallback, useEffect, useRef, useState } from 'react'
import {
  Search,
  X,
  SlidersHorizontal,
  BookmarkPlus,
  RotateCcw,
  Star,
  Code2,
  Link2,
  FileImage,
  Braces,
  FolderOpen,
  Palette,
  Type,
  Clock3,
  Sparkles,
} from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { classifyTargetCategory } from '../utils/search'
import { useI18n } from '../i18n'
import type { SortMode, TimeFilter } from '../types/clipboard'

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
  { token: 'is:pinned', desc: '仅置顶' },
  { token: 'is:favorite', desc: '仅收藏' },
  { token: 'type:code', desc: '代码片段' },
  { token: 'type:json', desc: 'JSON 数据' },
  { token: 'type:link', desc: '网页链接' },
  { token: 'type:image', desc: '图片记录' },
  { token: 'has:rich', desc: '含富文本' },
  { token: 'has:ocr', desc: '含 OCR 识字图' },
  { token: 'has:template', desc: '动态模板' },
  { token: 'has:files', desc: '本地文件' },
]

const SearchBar: React.FC = () => {
  const searchQuery = useClipboardStore((s) => s.searchQuery)
  const setSearchQuery = useClipboardStore((s) => s.setSearchQuery)
  const rememberSearch = useClipboardStore((s) => s.rememberSearch)
  const historyLen = useClipboardStore((s) => s.history.length)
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
  const activeTarget = useClipboardStore((s) => s.activeTarget)
  const contextBypassOnce = useClipboardStore((s) => s.contextBypassOnce)
  const setContextBypassOnce = useClipboardStore((s) => s.setContextBypassOnce)
  const setSmartActionItemId = useClipboardStore((s) => s.setSmartActionItemId)
  const contextPasteEnabled = useClipboardStore((s) => s.settings.contextPaste.enabled)
  const recentSearches = useClipboardStore((s) => s.settings.recentSearches)
  const savedFilters = useClipboardStore((s) => s.settings.savedFilters)
  const updateSettings = useClipboardStore((s) => s.updateSettings)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()

  const [local, setLocal] = useState(searchQuery)
  const [focused, setFocused] = useState(false)
  const [showFilters, setShowFilters] = useState(false)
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
      if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === 'f' || e.key.toLowerCase() === 'k')) {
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

  // Seamless keyboard-first navigation directly from the search input!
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
    const label = (q || filterType || (timeFilter === 'today' ? '今天' : timeFilter === 'week' ? '近 7 天' : '常用筛选')).slice(0, 32)
    const newFilter = {
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      label,
      query: q,
      filterType,
      timeFilter,
      sortMode,
    }
    void updateSettings({ savedFilters: [...savedFilters, newFilter].slice(-24) })
    notify(`已保存智能集合「${label}」`, 'success')
  }

  const hasActiveFilter = Boolean(local || filterType || workspaceFilter || timeFilter !== 'all' || sortMode !== 'newest')
  const showSyntaxSuggestions = focused && (local.endsWith(':') || local.endsWith('#') || local.trim() === '?')
  const targetCategory = classifyTargetCategory(activeTarget?.applicationKey)
  const targetHint =
    targetCategory === 'chat'
      ? '纯文本去格式'
      : targetCategory === 'ide'
        ? '代码/路径优化'
        : targetCategory === 'markdown'
          ? '图片自动转 MD'
          : targetCategory === 'browser'
            ? '链接/回复优先'
            : '智能粘贴'

  return (
    <div className="px-3 pt-2.5 pb-2 space-y-2 shrink-0" style={{ borderBottom: '1px solid var(--border-divider)' }}>
      {/* Context-Aware Target Banner in Quick Paste Mode */}
      {viewMode === 'quick' && activeTarget && (
        <div
          className="px-2.5 py-1 rounded-lg flex items-center justify-between gap-2 text-[11px]"
          style={{
            background: 'color-mix(in srgb, var(--color-primary) 11%, var(--bg-surface))',
            border: '1px solid color-mix(in srgb, var(--color-primary) 26%, transparent)',
          }}
        >
          <div className="flex items-center gap-1.5 min-w-0">
            <Sparkles size={11.5} className="shrink-0" style={{ color: 'var(--color-primary-light)' }} />
            <span className="font-medium truncate" style={{ color: 'var(--text-primary)' }}>
              贴往 {activeTarget.workspace}
            </span>
            {contextPasteEnabled && !contextBypassOnce && (
              <span className="truncate opacity-80" style={{ color: 'var(--color-primary-light)' }}>
                · {targetHint}
              </span>
            )}
          </div>
          <div className="flex items-center gap-1 shrink-0">
            <button
              type="button"
              onClick={() => setSortMode(sortMode === 'smart' ? 'newest' : 'smart')}
              className="px-1.5 py-0.5 rounded text-[10px] font-medium transition-colors"
              style={{
                background:
                  sortMode === 'smart'
                    ? 'color-mix(in srgb, var(--color-primary) 25%, transparent)'
                    : 'var(--bg-elevated)',
                color: sortMode === 'smart' ? 'var(--color-primary-light)' : 'var(--text-tertiary)',
              }}
              title="切换上下文智能排序 / 按时间排序"
            >
              {sortMode === 'smart' ? '智能排序' : '按时间'}
            </button>
            {contextPasteEnabled && (
              <button
                type="button"
                onClick={() => setContextBypassOnce(!contextBypassOnce)}
                className="px-1.5 py-0.5 rounded text-[10px] font-medium transition-colors"
                style={{
                  background: contextBypassOnce ? 'color-mix(in srgb, var(--color-warning) 22%, transparent)' : 'var(--bg-elevated)',
                  color: contextBypassOnce ? 'var(--color-warning)' : 'var(--text-tertiary)',
                }}
                title="临时跳过本次自动变形，原样粘贴"
              >
                {contextBypassOnce ? '已跳过变形' : '原样贴'}
              </button>
            )}
          </div>
        </div>
      )}

      {/* Main Command Search Input */}
      <div
        className="relative flex items-center gap-2 px-3 h-10 rounded-xl transition-all"
        style={{
          background: 'var(--bg-input)',
          border: focused
            ? '1px solid color-mix(in srgb, var(--color-primary) 70%, transparent)'
            : '1px solid var(--border-card)',
          boxShadow: focused
            ? '0 0 0 3px color-mix(in srgb, var(--color-primary) 16%, transparent)'
            : 'none',
        }}
      >
        <Search
          size={15}
          className="shrink-0 transition-colors"
          style={{ color: focused ? 'var(--color-primary-light)' : 'var(--text-tertiary)' }}
        />
        <input
          ref={inputRef}
          type="text"
          value={local}
          onChange={onChange}
          onFocus={() => setFocused(true)}
          onBlur={() => setTimeout(() => setFocused(false), 160)}
          onKeyDown={onInputKeyDown}
          placeholder={viewMode === 'quick' ? t('search.quickPlaceholder') : t('search.placeholder')}
          className="flex-1 min-w-0 bg-transparent outline-none text-[13px] selectable-text"
          style={{ color: 'var(--text-primary)' }}
          autoFocus={viewMode === 'quick'}
        />

        {local && (
          <button
            type="button"
            onClick={onClear}
            className="icon-action w-6 h-6"
            title={t('search.clear')}
          >
            <X size={13} />
          </button>
        )}

        <span
          className="text-[11px] tabular-nums px-2 py-0.5 rounded-md shrink-0"
          style={{
            background: 'color-mix(in srgb, var(--bg-elevated) 85%, transparent)',
            color: 'var(--text-tertiary)',
          }}
        >
          {hasActiveFilter
            ? t('search.filteredCount', { filtered: filteredHistory.length, total: historyLen })
            : t('search.totalCount', { count: historyLen })}
        </span>

        <button
          type="button"
          onClick={() => setShowFilters((v) => !v)}
          className={`icon-action ${showFilters || hasActiveFilter ? 'active' : ''}`}
          title={t('search.filters')}
        >
          <SlidersHorizontal size={14} />
        </button>

        {/* Inline Syntax Hints Popover */}
        {showSyntaxSuggestions && (
          <div
            className="absolute left-0 right-0 top-11 z-40 p-2 rounded-xl animate-fade-up"
            style={{
              background: 'var(--bg-elevated)',
              border: '1px solid var(--border-card-hover)',
              boxShadow: 'var(--shadow-popover)',
            }}
          >
            <div className="text-[10.5px] px-1.5 pb-1.5" style={{ color: 'var(--text-tertiary)' }}>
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
                  className="pill-chip text-[11px]"
                >
                  <span className="font-mono" style={{ color: 'var(--color-primary-light)' }}>
                    {h.token}
                  </span>
                  <span style={{ color: 'var(--text-tertiary)' }}>{h.desc}</span>
                </button>
              ))}
            </div>
          </div>
        )}
      </div>

      {/* Quick Filter Chips Strip */}
      <div className="flex items-center gap-1.5 overflow-x-auto no-scrollbar py-0.5">
        {viewMode === 'quick' && (
          <button
            type="button"
            onClick={() => setActiveTab(activeTab === 'favorites' ? 'history' : 'favorites')}
            className={`pill-chip shrink-0 ${activeTab === 'favorites' ? 'active' : ''}`}
          >
            <Star size={11.5} className="shrink-0" />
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
              className={`pill-chip shrink-0 ${active ? 'active' : ''}`}
            >
              <Icon size={11.5} className="shrink-0" />
              <span>{t(key as Parameters<typeof t>[0])}</span>
            </button>
          )
        })}
      </div>

      {/* Expandable Advanced Filters Drawer */}
      {showFilters && (
        <div
          className="p-2.5 rounded-xl space-y-2.5 animate-fade-up"
          style={{
            background: 'var(--bg-surface)',
            border: '1px solid var(--border-card)',
          }}
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            {/* Time Range */}
            <div className="flex items-center gap-1">
              {(['all', 'today', 'week'] as TimeFilter[]).map((tf) => (
                <button
                  key={tf}
                  type="button"
                  onClick={() => setTimeFilter(tf)}
                  className={`pill-chip h-6 text-[11px] ${timeFilter === tf ? 'active' : ''}`}
                >
                  {tf === 'all' ? t('search.timeAll') : tf === 'today' ? t('search.timeToday') : t('search.timeWeek')}
                </button>
              ))}
            </div>

            {/* Sort Mode */}
            <div className="flex items-center gap-1">
              {(['smart', 'newest', 'most-used', 'oldest'] as SortMode[]).map((sm) => (
                <button
                  key={sm}
                  type="button"
                  onClick={() => setSortMode(sm)}
                  className={`pill-chip h-6 text-[11px] ${sortMode === sm ? 'active' : ''}`}
                >
                  {sm === 'smart'
                    ? '智能排序'
                    : sm === 'newest'
                      ? t('search.sortNewest')
                      : sm === 'most-used'
                        ? t('search.sortUsed')
                        : t('search.sortOldest')}
                </button>
              ))}
            </div>
          </div>

          {/* Recent Searches + Actions */}
          <div className="flex items-center justify-between gap-2 pt-1.5" style={{ borderTop: '1px solid var(--border-divider)' }}>
            <div className="flex items-center gap-1.5 overflow-x-auto">
              {recentSearches.length > 0 ? (
                <>
                  <Clock3 size={12} style={{ color: 'var(--text-tertiary)' }} className="shrink-0" />
                  {recentSearches.slice(0, 4).map((q) => (
                    <button
                      key={q}
                      type="button"
                      onClick={() => {
                        setLocal(q)
                        setSearchQuery(q)
                      }}
                      className="text-[11px] px-2 py-0.5 rounded-md truncate max-w-[120px] hover:underline"
                      style={{
                        background: 'var(--bg-elevated)',
                        color: 'var(--text-secondary)',
                      }}
                    >
                      {q}
                    </button>
                  ))}
                </>
              ) : (
                <span className="text-[11px]" style={{ color: 'var(--text-tertiary)' }}>
                  {t('search.syntaxHint')}
                </span>
              )}
            </div>

            <div className="flex items-center gap-1.5 shrink-0">
              {hasActiveFilter && (
                <>
                  <button type="button" onClick={saveCurrentFilter} className="btn-secondary py-1 px-2 text-[11px]">
                    <BookmarkPlus size={12} />
                    <span>{t('search.saveFilter')}</span>
                  </button>
                  <button type="button" onClick={resetFilters} className="btn-secondary py-1 px-2 text-[11px]">
                    <RotateCcw size={12} />
                    <span>{t('search.reset')}</span>
                  </button>
                </>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

export default SearchBar
