import { create } from 'zustand'
import { clipmasterAPI, isTauriRuntime } from '../api/bridge'
import {
  createClipboardSearchIndex,
  normalizeTags,
  searchClipboardIndex,
  type ClipboardSearchIndex,
} from '../utils/search'
import type {
  ActiveTab,
  BatchUpdateItemPatch,
  ClipboardItem,
  ClipboardItemDraft,
  CopyOptions,
  HotkeyStatus,
  LegacyImportOptions,
  LegacyImportResult,
  LegacyInspectResult,
  PrivacyState,
  Settings,
  SortMode,
  StorageHealth,
  TimeFilter,
  ViewMode,
} from '../types/clipboard'

export interface ToastNotice {
  id: number
  message: string
  tone: 'neutral' | 'success' | 'warning' | 'danger'
  action?: 'undo-delete'
}

export const defaultSettings: Settings = {
  maxHistory: 1000,
  hotkey: 'Alt+Shift+V',
  searchHotkey: 'Alt+Shift+F',
  clearHotkey: 'Alt+Shift+Delete',
  autoStart: false,
  minimizeToTray: true,
  theme: 'graphite',
  accentColor: 'theme',
  language: 'system',
  opacity: 0.96,
  fontSize: 14,
  windowWidth: 460,
  windowHeight: 640,
  showPreview: true,
  listDensity: 'normal',
  copyOnSelect: true,
  recordImages: true,
  soundEnabled: false,
  ignoreSensitive: true,
  sensitiveRules: {
    credentials: true,
    paymentCards: true,
    identityNumbers: true,
  },
  blockedApplications: [],
  ignoredPatterns: [],
  hideAfterCopy: false,
  quickPaste: true,
  recentSearches: [],
  savedFilters: [],
  autoDeleteDays: 30,
  verificationCodeTtlMinutes: 10,
  autoCheckUpdates: false,
  vibrancyEnabled: true,
}

export function filterHistory(
  history: ClipboardItem[],
  activeTab: ActiveTab,
  searchQuery: string,
  filterType: string | null,
  workspaceFilter: string | null,
  sortMode: SortMode,
  timeFilter: TimeFilter,
  index?: ClipboardSearchIndex,
): ClipboardItem[] {
  let filtered = history
  if (activeTab === 'favorites') {
    filtered = filtered.filter((i) => i.favorited)
  }
  if (workspaceFilter) {
    filtered = filtered.filter((i) => i.workspace === workspaceFilter)
  }
  if (searchQuery.trim()) {
    const matchedIds = index ? searchClipboardIndex(index, searchQuery) : null
    if (matchedIds) {
      filtered = filtered.filter((i) => matchedIds.has(i.id))
    }
  }
  if (filterType) {
    filtered = filtered.filter((i) => i.type === filterType)
  }
  if (timeFilter !== 'all') {
    const now = new Date()
    const start = new Date(now.getFullYear(), now.getMonth(), now.getDate())
    if (timeFilter === 'week') start.setDate(start.getDate() - 6)
    const minTs = start.getTime()
    filtered = filtered.filter((i) => i.timestamp >= minTs)
  }

  return [...filtered].sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1
    if (a.favorited !== b.favorited) return a.favorited ? -1 : 1
    if (sortMode === 'oldest') return a.timestamp - b.timestamp
    if (sortMode === 'most-used') return (b.copyCount || 1) - (a.copyCount || 1) || b.timestamp - a.timestamp
    return b.timestamp - a.timestamp
  })
}

let searchIndex = createClipboardSearchIndex([])

interface ClipboardStore {
  history: ClipboardItem[]
  filteredHistory: ClipboardItem[]
  searchQuery: string
  selectedId: string | null
  settings: Settings
  privacy: PrivacyState
  storageHealth: StorageHealth | null
  hotkeyStatus: HotkeyStatus | null
  legacyInfo: LegacyInspectResult | null
  legacyWizardOpen: boolean
  legacyBannerDismissed: boolean
  quickLookId: string | null
  quickAddOpen: boolean
  appVersion: string
  activeTab: ActiveTab
  viewMode: ViewMode
  copiedId: string | null
  filterType: string | null
  workspaceFilter: string | null
  sortMode: SortMode
  timeFilter: TimeFilter
  selectionMode: boolean
  selectedIds: string[]
  stackIds: string[]
  lastDeleted: ClipboardItem[]
  toast: ToastNotice | null
  _toastTimer: ReturnType<typeof setTimeout> | null
  _copiedTimer: ReturnType<typeof setTimeout> | null

  setHistory: (history: ClipboardItem[]) => void
  setSearchQuery: (query: string) => void
  rememberSearch: (query: string) => void
  setSelectedId: (id: string | null) => void
  setSettings: (settings: Settings) => void
  setPrivacy: (privacy: PrivacyState) => void
  setStorageHealth: (health: StorageHealth | null) => void
  setHotkeyStatus: (status: HotkeyStatus | null) => void
  setLegacyInfo: (info: LegacyInspectResult | null) => void
  setLegacyWizardOpen: (open: boolean) => void
  dismissLegacyBanner: () => void
  setQuickLookId: (id: string | null) => void
  setQuickAddOpen: (open: boolean) => void
  setAppVersion: (version: string) => void
  setActiveTab: (tab: ActiveTab) => void
  setViewMode: (mode: ViewMode) => void
  setFilterType: (type: string | null) => void
  setWorkspaceFilter: (workspace: string | null) => void
  setSortMode: (mode: SortMode) => void
  setTimeFilter: (filter: TimeFilter) => void
  resetFilters: () => void
  setSelectionMode: (enabled: boolean) => void
  toggleSelection: (id: string) => void
  selectAllFiltered: () => void
  clearSelection: () => void
  addToStack: (id: string) => void
  removeFromStack: (id: string) => void
  clearStack: () => void
  copyNextStackItem: () => Promise<void>
  notify: (message: string, tone?: ToastNotice['tone'], action?: ToastNotice['action']) => void
  dismissToast: () => void

  updateSettings: (patch: Partial<Settings>) => Promise<Settings>
  applyHotkeyPreset: (preset: 'coexistence' | 'standard') => Promise<HotkeyStatus | null>
  copyItem: (id: string, options?: CopyOptions) => Promise<boolean>
  copyRawText: (text: string, options?: CopyOptions) => Promise<boolean>
  addItem: (draft: ClipboardItemDraft) => Promise<{ itemId: string | null; created: boolean }>
  updateItem: (id: string, content: string, tags: string[]) => Promise<void>
  updateItemTags: (id: string, tags: string[]) => Promise<void>
  updateItemWorkspace: (id: string, workspace: string) => Promise<void>
  togglePin: (id: string) => Promise<void>
  toggleFavorite: (id: string) => Promise<void>
  batchUpdateItems: (ids: string[], patch: BatchUpdateItemPatch) => Promise<void>
  deleteItems: (ids: string[]) => Promise<number>
  restoreLastDeleted: () => Promise<number>
  clearHistory: () => Promise<void>
  clearAllHistory: () => Promise<void>
  importHistory: (payload: unknown, mode?: 'merge' | 'replace') => Promise<number>
  pauseMonitoring: (mode: 'timed' | 'until-resume' | 'current-application', minutes?: number) => Promise<void>
  resumeMonitoring: () => Promise<void>
  refreshLegacyInfo: () => Promise<LegacyInspectResult | null>
  runLegacyMigration: (options: LegacyImportOptions) => Promise<LegacyImportResult | null>
  refreshStorageHealth: () => Promise<void>
}

export const useClipboardStore = create<ClipboardStore>((set, get) => ({
  history: [],
  filteredHistory: [],
  searchQuery: '',
  selectedId: null,
  settings: defaultSettings,
  privacy: { paused: false, pauseUntil: 0, pauseMode: null, protectedToday: 0 },
  storageHealth: null,
  hotkeyStatus: null,
  legacyInfo: null,
  legacyWizardOpen: false,
  legacyBannerDismissed: false,
  quickLookId: null,
  quickAddOpen: false,
  appVersion: '1.0.0',
  activeTab: 'history',
  viewMode: 'library',
  copiedId: null,
  filterType: null,
  workspaceFilter: null,
  sortMode: 'newest',
  timeFilter: 'all',
  selectionMode: false,
  selectedIds: [],
  stackIds: [],
  lastDeleted: [],
  toast: null,
  _toastTimer: null,
  _copiedTimer: null,

  setHistory: (history) => {
    const { activeTab, searchQuery, filterType, workspaceFilter, sortMode, timeFilter, selectedIds, stackIds } = get()
    const valid = new Set(history.map((i) => i.id))
    searchIndex = createClipboardSearchIndex(history)
    const filteredHistory = filterHistory(
      history,
      activeTab,
      searchQuery,
      filterType,
      workspaceFilter,
      sortMode,
      timeFilter,
      searchIndex,
    )
    set({
      history,
      filteredHistory,
      selectedIds: selectedIds.filter((id) => valid.has(id)),
      stackIds: stackIds.filter((id) => valid.has(id)),
    })
  },

  setSearchQuery: (searchQuery) => {
    const { history, activeTab, filterType, workspaceFilter, sortMode, timeFilter } = get()
    set({
      searchQuery,
      filteredHistory: filterHistory(
        history,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        searchIndex,
      ),
    })
  },

  rememberSearch: (query) => {
    const trimmed = query.trim().replace(/\s+/g, ' ').slice(0, 160)
    if (trimmed.length < 2) return
    const prev = get().settings.recentSearches
    const next = [trimmed, ...prev.filter((q) => q.toLowerCase() !== trimmed.toLowerCase())].slice(0, 8)
    void get().updateSettings({ recentSearches: next }).catch(() => {})
  },

  setSelectedId: (selectedId) => set({ selectedId }),
  setSettings: (settings) => set({ settings: { ...defaultSettings, ...settings } }),
  setPrivacy: (privacy) => set({ privacy }),
  setStorageHealth: (storageHealth) => set({ storageHealth }),
  setHotkeyStatus: (hotkeyStatus) => set({ hotkeyStatus }),
  setLegacyInfo: (legacyInfo) => set({ legacyInfo }),
  setLegacyWizardOpen: (legacyWizardOpen) => set({ legacyWizardOpen }),
  dismissLegacyBanner: () => set({ legacyBannerDismissed: true }),
  setQuickLookId: (quickLookId) => set({ quickLookId }),
  setQuickAddOpen: (quickAddOpen) => set({ quickAddOpen }),
  setAppVersion: (appVersion) => set({ appVersion }),

  setActiveTab: (activeTab) => {
    const { history, searchQuery, filterType, workspaceFilter, sortMode, timeFilter } = get()
    set({
      activeTab,
      selectionMode: false,
      selectedIds: [],
      filteredHistory: filterHistory(
        history,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        searchIndex,
      ),
    })
  },

  setViewMode: (viewMode) => set({ viewMode }),

  setFilterType: (filterType) => {
    const { history, activeTab, searchQuery, workspaceFilter, sortMode, timeFilter } = get()
    set({
      filterType,
      filteredHistory: filterHistory(
        history,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        searchIndex,
      ),
    })
  },

  setWorkspaceFilter: (workspaceFilter) => {
    const { history, activeTab, searchQuery, filterType, sortMode, timeFilter } = get()
    set({
      workspaceFilter,
      activeTab: activeTab === 'settings' || activeTab === 'stats' || activeTab === 'collections' ? 'history' : activeTab,
      filteredHistory: filterHistory(
        history,
        activeTab === 'favorites' ? 'favorites' : 'history',
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        searchIndex,
      ),
    })
  },

  setSortMode: (sortMode) => {
    const { history, activeTab, searchQuery, filterType, workspaceFilter, timeFilter } = get()
    set({
      sortMode,
      filteredHistory: filterHistory(
        history,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        searchIndex,
      ),
    })
  },

  setTimeFilter: (timeFilter) => {
    const { history, activeTab, searchQuery, filterType, workspaceFilter, sortMode } = get()
    set({
      timeFilter,
      filteredHistory: filterHistory(
        history,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        searchIndex,
      ),
    })
  },

  resetFilters: () => {
    const { history, activeTab } = get()
    set({
      searchQuery: '',
      filterType: null,
      workspaceFilter: null,
      timeFilter: 'all',
      sortMode: 'newest',
      filteredHistory: filterHistory(history, activeTab, '', null, null, 'newest', 'all', searchIndex),
    })
  },

  setSelectionMode: (selectionMode) => set({ selectionMode, selectedIds: selectionMode ? get().selectedIds : [] }),
  toggleSelection: (id) => {
    const cur = get().selectedIds
    set({ selectedIds: cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id] })
  },
  selectAllFiltered: () => set({ selectedIds: get().filteredHistory.map((i) => i.id) }),
  clearSelection: () => set({ selectedIds: [], selectionMode: false }),

  addToStack: (id) => {
    const { history, stackIds } = get()
    if (!history.some((i) => i.id === id) || stackIds.includes(id)) return
    set({ stackIds: [...stackIds, id] })
  },
  removeFromStack: (id) => set({ stackIds: get().stackIds.filter((x) => x !== id) }),
  clearStack: () => set({ stackIds: [] }),
  copyNextStackItem: async () => {
    const nextId = get().stackIds[0]
    if (!nextId) return
    const ok = await get().copyItem(nextId)
    if (ok) set({ stackIds: get().stackIds.filter((x) => x !== nextId) })
  },

  notify: (message, tone = 'neutral', action) => {
    const prev = get()._toastTimer
    if (prev) clearTimeout(prev)
    const id = Date.now()
    const duration = action === 'undo-delete' ? 7500 : 3200
    const timer = setTimeout(() => set({ toast: null, _toastTimer: null }), duration)
    set({ toast: { id, message, tone, action }, _toastTimer: timer })
  },

  dismissToast: () => {
    const prev = get()._toastTimer
    if (prev) clearTimeout(prev)
    set({ toast: null, _toastTimer: null })
  },

  updateSettings: async (patch) => {
    const prev = get().settings
    const optimistic = { ...prev, ...patch }
    set({ settings: optimistic })
    if (!isTauriRuntime()) return optimistic
    try {
      const applied = await clipmasterAPI.updateSettings(patch)
      set({ settings: { ...defaultSettings, ...applied } })
      return applied
    } catch (err) {
      set({ settings: prev })
      throw err
    }
  },

  applyHotkeyPreset: async (preset) => {
    if (!isTauriRuntime()) return null
    const [settings, status] = await clipmasterAPI.applyHotkeyPreset(preset)
    set({ settings: { ...defaultSettings, ...settings }, hotkeyStatus: status })
    return status
  },

  copyItem: async (id, options) => {
    const { _copiedTimer, settings } = get()
    if (!isTauriRuntime()) return false
    try {
      if (_copiedTimer) clearTimeout(_copiedTimer)
      const updated = await clipmasterAPI.copyToClipboard(id, undefined, options)
      get().setHistory(updated)
      if (settings.soundEnabled) {
        try {
          const audio = new Audio(
            'data:audio/wav;base64,UklGRjQAAABXQVZFZm10IBAAAAABAAEAESsAACJWAAACABAAZGF0YRAAAAAAAP//AAD//wAA//8AAP//AAA=',
          )
          audio.volume = 0.14
          void audio.play().catch(() => {})
        } catch {
          // ignore audio error
        }
      }
      const timer = setTimeout(() => set({ copiedId: null, _copiedTimer: null }), 1100)
      set({ copiedId: id, _copiedTimer: timer })
      return true
    } catch (err) {
      console.error('copyItem failed:', err)
      return false
    }
  },

  copyRawText: async (text, options) => {
    if (!isTauriRuntime()) return false
    try {
      await clipmasterAPI.copyToClipboard(undefined, text, options)
      return true
    } catch (err) {
      console.error('copyRawText failed:', err)
      return false
    }
  },

  addItem: async (draft) => {
    if (!isTauriRuntime()) return { itemId: null, created: false }
    const res = await clipmasterAPI.createItem({ ...draft, tags: normalizeTags(draft.tags) })
    set({ activeTab: 'history', searchQuery: '', filterType: null, workspaceFilter: null })
    get().setHistory(res.history)
    set({ quickAddOpen: false, selectedId: res.itemId })
    return { itemId: res.itemId, created: res.created }
  },

  updateItem: async (id, content, tags) => {
    if (!isTauriRuntime()) return
    const updated = await clipmasterAPI.updateItem(id, { content, tags: normalizeTags(tags) })
    get().setHistory(updated)
  },

  updateItemTags: async (id, tags) => {
    if (!isTauriRuntime()) return
    const updated = await clipmasterAPI.updateItemTags(id, normalizeTags(tags))
    get().setHistory(updated)
  },

  updateItemWorkspace: async (id, workspace) => {
    if (!isTauriRuntime()) return
    const updated = await clipmasterAPI.updateItem(id, { workspace })
    get().setHistory(updated)
  },

  togglePin: async (id) => {
    if (!isTauriRuntime()) return
    const updated = await clipmasterAPI.togglePin(id)
    get().setHistory(updated)
  },

  toggleFavorite: async (id) => {
    if (!isTauriRuntime()) return
    const updated = await clipmasterAPI.toggleFavorite(id)
    get().setHistory(updated)
  },

  batchUpdateItems: async (ids, patch) => {
    if (!isTauriRuntime() || ids.length === 0) return
    const updated = await clipmasterAPI.batchUpdateItems(ids, {
      ...patch,
      addTags: patch.addTags ? normalizeTags(patch.addTags) : undefined,
    })
    get().setHistory(updated)
  },

  deleteItems: async (ids) => {
    if (!isTauriRuntime() || ids.length === 0) return 0
    const res = await clipmasterAPI.deleteItems(ids)
    set({ lastDeleted: res.deleted, selectedIds: [], selectionMode: false })
    get().setHistory(res.history)
    return res.deleted.length
  },

  restoreLastDeleted: async () => {
    const deleted = get().lastDeleted
    if (!isTauriRuntime() || deleted.length === 0) return 0
    const updated = await clipmasterAPI.restoreItems(deleted)
    get().setHistory(updated)
    set({ lastDeleted: [] })
    return deleted.length
  },

  clearHistory: async () => {
    if (!isTauriRuntime()) return
    const updated = await clipmasterAPI.clearHistory()
    get().setHistory(updated)
  },

  clearAllHistory: async () => {
    if (!isTauriRuntime()) return
    const updated = await clipmasterAPI.clearAllHistory()
    get().setHistory(updated)
  },

  importHistory: async (payload, mode = 'merge') => {
    if (!isTauriRuntime()) return 0
    const res = await clipmasterAPI.importHistory(payload, mode)
    get().setHistory(res.history)
    return res.imported
  },

  pauseMonitoring: async (mode, minutes) => {
    if (!isTauriRuntime()) return
    const ps = await clipmasterAPI.pauseMonitoring(mode, minutes)
    set({ privacy: ps })
  },

  resumeMonitoring: async () => {
    if (!isTauriRuntime()) return
    const ps = await clipmasterAPI.resumeMonitoring()
    set({ privacy: ps })
  },

  refreshLegacyInfo: async () => {
    if (!isTauriRuntime()) return null
    try {
      const info = await clipmasterAPI.inspectLegacyElectronData()
      set({ legacyInfo: info })
      return info
    } catch {
      return null
    }
  },

  runLegacyMigration: async (options) => {
    if (!isTauriRuntime()) return null
    const res = await clipmasterAPI.importLegacyElectronData(options)
    get().setHistory(res.history)
    set({ settings: { ...defaultSettings, ...res.settings }, legacyWizardOpen: false })
    void get().refreshLegacyInfo()
    void get().refreshStorageHealth()
    return res
  },

  refreshStorageHealth: async () => {
    if (!isTauriRuntime()) return
    try {
      const health = await clipmasterAPI.getStorageHealth()
      set({ storageHealth: health })
    } catch {
      // ignore
    }
  },
}))
