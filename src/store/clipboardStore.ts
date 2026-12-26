import { create } from 'zustand'
import { clipmasterAPI, isTauriRuntime } from '../api/bridge'
import {
  computeContextRelevance,
  createClipboardSearchIndex,
  extractInteractiveTemplateFields,
  hasFreeTextTokens,
  matchesStructuredFilters,
  normalizeTags,
  removeSearchDocument,
  searchClipboardIndex,
  upsertSearchDocument,
  type ClipboardSearchIndex,
} from '../utils/search'
import type {
  ActiveTab,
  AppLockStatus,
  BatchUpdateItemPatch,
  ClipboardClearStatus,
  ClipboardItem,
  ClipboardItemDraft,
  CopyOptions,
  ForegroundTarget,
  HistoryDelta,
  HotkeyStatus,
  LegacyImportOptions,
  LegacyImportResult,
  LegacyInspectResult,
  OcrStatus,
  PasteQueueState,
  PrivacyState,
  RedactorRules,
  Settings,
  SortMode,
  StorageHealth,
  TimeFilter,
  UpdateDownloadProgress,
  UpdateDownloadResult,
  UpdateInfo,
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
  redactHotkey: 'CommandOrControl+Shift+R',
  plainPasteHotkey: '',
  pauseToggleHotkey: '',
  quickPastePosition: 'cursor-monitor',
  lastQuickX: null,
  lastQuickY: null,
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
  blockedDomains: [],
  blockedWindowTitles: [],
  ignoredPatterns: [],
  hideAfterCopy: false,
  quickPaste: true,
  recentSearches: [],
  savedFilters: [],
  autoDeleteDays: 30,
  verificationCodeTtlMinutes: 10,
  autoClearOtpSeconds: 30,
  autoClearRedactedSeconds: 60,
  appLockEnabled: false,
  appLockUseWindowsHello: true,
  appLockIdleMinutes: 0,
  appLockOnSessionLock: true,
  appLockVaultOnly: false,
  vaultAllowWindowsHello: false,
  autoCheckUpdates: false,
  updateCheckIntervalHours: 24,
  vibrancyEnabled: true,
  ocrEnabled: true,
  ocrLanguage: 'auto',
  textExpanderEnabled: false,
  textExpanderRestoreClipboard: true,
  textExpanderRequireDelimiter: false,
  textExpanderImeGuard: true,
  captureOcrHotkey: '',
  redactorRules: {
    privateKeys: true,
    jwt: true,
    apiKeys: true,
    kvSecrets: true,
    emails: true,
    phones: true,
    paymentCards: true,
    idNumbers: true,
    ipAddresses: true,
    userPaths: true,
    customRules: [],
  },
  contextPaste: {
    enabled: true,
    stripRichInChat: true,
    cleanPdfInIde: true,
    idePathMode: 'forward-slash',
    markdownImageEnabled: true,
    markdownAssetsDir: '',
    markdownLinkPrefix: 'assets/',
    smartRanking: true,
    appPasteRules: [],
    customRules: [],
  },
  autoCleanUrls: false,
  legacyBannerDismissed: false,
  folderSync: {
    enabled: false,
    syncDir: '',
    deviceId: '',
    scope: 'favorites-and-templates',
    intervalMinutes: 5,
    syncFavoriteImages: false,
    maxSyncImageKb: 1024,
  },
  copyRules: [],
  customScriptsEnabled: false,
  customTransformChains: [],
  localScriptActions: [],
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
  activeTarget: ForegroundTarget | null = null,
  extraMatchedIds?: Set<string> | null,
): ClipboardItem[] {
  let filtered = history
  if (activeTab === 'favorites') {
    filtered = filtered.filter((i) => i.favorited)
  }
  if (workspaceFilter) {
    filtered = filtered.filter((i) => i.workspace === workspaceFilter)
  }
  if (searchQuery.trim()) {
    const localIds = index ? searchClipboardIndex(index, searchQuery) : null
    if (localIds) {
      filtered = filtered.filter((i) => {
        if (localIds.has(i.id)) return true
        if (extraMatchedIds && extraMatchedIds.has(i.id)) {
          return matchesStructuredFilters(i, searchQuery)
        }
        return false
      })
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

  const nowMs = Date.now()
  return [...filtered].sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1
    if (sortMode === 'smart' && activeTarget) {
      const scoreDiff =
        computeContextRelevance(b, activeTarget, nowMs) -
        computeContextRelevance(a, activeTarget, nowMs)
      if (Math.abs(scoreDiff) > 0.01) return scoreDiff
      return b.timestamp - a.timestamp
    }
    if (a.favorited !== b.favorited) return a.favorited ? -1 : 1
    if (sortMode === 'oldest') return a.timestamp - b.timestamp
    if (sortMode === 'most-used')
      return (b.copyCount || 1) - (a.copyCount || 1) || b.timestamp - a.timestamp
    return b.timestamp - a.timestamp
  })
}

let searchIndex = createClipboardSearchIndex([])
let vaultSearchIndex = createClipboardSearchIndex([])

interface ClipboardStore {
  history: ClipboardItem[]
  vaultItems: ClipboardItem[]
  filteredHistory: ClipboardItem[]
  itemDetails: Record<string, ClipboardItem>
  appLockStatus: AppLockStatus | null
  clipboardClearStatus: ClipboardClearStatus
  backendSearchIds: Set<string> | null
  _searchReqSeq: number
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
  smartActionItemId: string | null
  redactorModalItemId: string | null
  imageRedactorItemId: string | null
  diffItemIds: [string, string] | null
  qrModalText: string | null
  lanTransferOpen: boolean
  lanTransferItemId: string | null
  pendingTemplatePrompt: { itemId: string; options?: CopyOptions } | null
  activeTarget: ForegroundTarget | null
  contextBypassOnce: boolean
  ocrStatus: OcrStatus | null
  pasteQueue: PasteQueueState
  appVersion: string
  updateInfo: UpdateInfo | null
  updateChecking: boolean
  updateError: string | null
  updateDownload: UpdateDownloadProgress | null
  updateResult: UpdateDownloadResult | null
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
  applyHistoryDelta: (delta: HistoryDelta) => void
  ensureItemDetail: (id: string) => Promise<ClipboardItem | null>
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
  setSmartActionItemId: (id: string | null) => void
  setRedactorModalItemId: (id: string | null) => void
  setImageRedactorItemId: (id: string | null) => void
  setDiffItemIds: (ids: [string, string] | null) => void
  setQrModalText: (text: string | null) => void
  openLanTransfer: (itemId?: string | null) => void
  closeLanTransfer: () => void
  setAppLockStatus: (status: AppLockStatus | null) => void
  setClipboardClearStatus: (status: ClipboardClearStatus) => void
  loadVaultItems: () => Promise<void>
  lockAppNow: () => Promise<void>
  unlockApp: (method: 'windows-hello' | 'pin', pin?: string) => Promise<void>
  toggleItemVault: (id: string) => Promise<boolean>
  clearSystemClipboardNow: () => Promise<boolean>
  setPendingTemplatePrompt: (prompt: { itemId: string; options?: CopyOptions } | null) => void
  setActiveTarget: (target: ForegroundTarget | null) => void
  setContextBypassOnce: (bypass: boolean) => void
  setOcrStatus: (status: OcrStatus | null) => void
  setPasteQueue: (queue: PasteQueueState) => void
  startPasteQueue: (ids: string[], autoAdvance?: boolean, hideWindow?: boolean) => Promise<void>
  advancePasteQueue: () => Promise<void>
  stepBackPasteQueue: () => Promise<void>
  stopPasteQueue: () => Promise<void>
  runOcrForItem: (id: string) => Promise<string>
  copyRedactedItem: (id: string, rules?: RedactorRules, pasteAfter?: boolean) => Promise<number>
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
  updateItemTitle: (id: string, title: string) => Promise<void>
  updateItemTrigger: (id: string, triggerKeyword: string) => Promise<void>
  updateItemTags: (id: string, tags: string[]) => Promise<void>
  updateItemWorkspace: (id: string, workspace: string) => Promise<void>
  mergeCopyItems: (
    ids: string[],
    mode: 'newline' | 'blank-line' | 'comma' | 'markdown-list',
  ) => Promise<boolean>
  togglePin: (id: string) => Promise<void>
  toggleFavorite: (id: string) => Promise<void>
  batchUpdateItems: (ids: string[], patch: BatchUpdateItemPatch) => Promise<void>
  deleteItems: (ids: string[]) => Promise<number>
  restoreLastDeleted: () => Promise<number>
  clearHistory: () => Promise<void>
  clearAllHistory: () => Promise<void>
  importHistory: (payload: unknown, mode?: 'merge' | 'replace') => Promise<number>
  pauseMonitoring: (
    mode: 'timed' | 'until-resume' | 'current-application',
    minutes?: number,
  ) => Promise<void>
  resumeMonitoring: () => Promise<void>
  refreshLegacyInfo: () => Promise<LegacyInspectResult | null>
  runLegacyMigration: (options: LegacyImportOptions) => Promise<LegacyImportResult | null>
  refreshStorageHealth: () => Promise<void>
  setUpdateInfo: (info: UpdateInfo | null) => void
  setUpdateProgress: (progress: UpdateDownloadProgress | null) => void
  checkForUpdates: () => Promise<void>
  downloadUpdate: () => Promise<void>
  launchInstaller: () => Promise<void>
}

function getActiveSource(state: Pick<ClipboardStore, 'activeTab' | 'history' | 'vaultItems'>) {
  const isVault = state.activeTab === 'vault'
  return {
    source: isVault ? state.vaultItems : state.history,
    index: isVault ? vaultSearchIndex : searchIndex,
  }
}

const VAULT_LOCK_RESET = {
  vaultItems: [] as ClipboardItem[],
  qrModalText: null,
  lanTransferOpen: false,
  lanTransferItemId: null,
  diffItemIds: null,
  quickLookId: null,
  smartActionItemId: null,
  redactorModalItemId: null,
  imageRedactorItemId: null,
  pendingTemplatePrompt: null,
  lastDeleted: [] as ClipboardItem[],
  itemDetails: {} as Record<string, ClipboardItem>,
}

const LOCKED_MODAL_RESET = {
  ...VAULT_LOCK_RESET,
  quickAddOpen: false,
  legacyWizardOpen: false,
  selectedIds: [] as string[],
  selectionMode: false,
  pasteQueue: { active: false, autoAdvance: false, currentIndex: 0, total: 0, entries: [] },
}

function mergeSettings(base: Settings, incoming: Partial<Settings>): Settings {
  return {
    ...defaultSettings,
    ...incoming,
    redactorRules: { ...defaultSettings.redactorRules, ...(incoming.redactorRules || {}) },
    contextPaste: { ...defaultSettings.contextPaste, ...(incoming.contextPaste || {}) },
    folderSync: { ...defaultSettings.folderSync, ...(incoming.folderSync || {}) },
    legacyBannerDismissed: base.legacyBannerDismissed || Boolean(incoming.legacyBannerDismissed),
  }
}

export const useClipboardStore = create<ClipboardStore>((set, get) => ({
  history: [],
  vaultItems: [],
  filteredHistory: [],
  itemDetails: {},
  appLockStatus: null,
  clipboardClearStatus: { active: false, clearAt: 0, reason: null },
  backendSearchIds: null,
  _searchReqSeq: 0,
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
  smartActionItemId: null,
  redactorModalItemId: null,
  imageRedactorItemId: null,
  diffItemIds: null,
  qrModalText: null,
  lanTransferOpen: false,
  lanTransferItemId: null,
  pendingTemplatePrompt: null,
  activeTarget: null,
  contextBypassOnce: false,
  ocrStatus: null,
  pasteQueue: { active: false, autoAdvance: false, currentIndex: 0, total: 0, entries: [] },
  appVersion: '2.4.1',
  updateInfo: null,
  updateChecking: false,
  updateError: null,
  updateDownload: null,
  updateResult: null,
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
    const {
      activeTab,
      vaultItems,
      searchQuery,
      filterType,
      workspaceFilter,
      sortMode,
      timeFilter,
      selectedIds,
      stackIds,
      activeTarget,
      backendSearchIds,
    } = get()
    const valid = new Set(history.map((i) => i.id))
    searchIndex = createClipboardSearchIndex(history)
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    const filteredHistory = filterHistory(
      source,
      activeTab,
      searchQuery,
      filterType,
      workspaceFilter,
      sortMode,
      timeFilter,
      index,
      activeTarget,
      activeTab === 'vault' ? null : backendSearchIds,
    )
    set({
      history,
      itemDetails: activeTab === 'vault' ? get().itemDetails : {},
      filteredHistory,
      selectedIds:
        activeTab === 'vault'
          ? selectedIds.filter((id) => vaultItems.some((i) => i.id === id))
          : selectedIds.filter((id) => valid.has(id)),
      stackIds: stackIds.filter((id) => valid.has(id) || vaultItems.some((i) => i.id === id)),
    })
  },

  applyHistoryDelta: (delta) => {
    if (delta.kind === 'reset') {
      get().setHistory(delta.upserted)
      return
    }
    const {
      history,
      vaultItems,
      itemDetails,
      activeTab,
      searchQuery,
      filterType,
      workspaceFilter,
      sortMode,
      timeFilter,
      selectedIds,
      stackIds,
      activeTarget,
      backendSearchIds,
    } = get()

    const deletedSet = new Set(delta.deletedIds || [])
    const upsertMap = new Map((delta.upserted || []).map((item) => [item.id, item]))
    let nextHistory: ClipboardItem[]

    if (delta.kind === 'remove') {
      nextHistory = history.filter((item) => !deletedSet.has(item.id))
    } else {
      nextHistory = history.filter((item) => !deletedSet.has(item.id) && !upsertMap.has(item.id))
      if (delta.upserted.length > 0) {
        nextHistory = [...delta.upserted, ...nextHistory]
      }
    }

    const nextDetails = { ...itemDetails }
    for (const id of deletedSet) {
      removeSearchDocument(searchIndex, id)
      delete nextDetails[id]
    }
    for (const item of delta.upserted || []) {
      upsertSearchDocument(searchIndex, item)
      delete nextDetails[item.id]
    }

    const valid = new Set(nextHistory.map((i) => i.id))
    const { source, index } = getActiveSource({ activeTab, history: nextHistory, vaultItems })
    const filteredHistory = filterHistory(
      source,
      activeTab,
      searchQuery,
      filterType,
      workspaceFilter,
      sortMode,
      timeFilter,
      index,
      activeTarget,
      activeTab === 'vault' ? null : backendSearchIds,
    )
    set({
      history: nextHistory,
      itemDetails: nextDetails,
      filteredHistory,
      selectedIds:
        activeTab === 'vault'
          ? selectedIds.filter((id) => vaultItems.some((i) => i.id === id))
          : selectedIds.filter((id) => valid.has(id)),
      stackIds: stackIds.filter((id) => valid.has(id) || vaultItems.some((i) => i.id === id)),
    })
  },

  ensureItemDetail: async (id) => {
    const cached = get().itemDetails[id]
    if (cached) return cached
    const summary =
      get().history.find((i) => i.id === id) ?? get().vaultItems.find((i) => i.id === id)
    if (!summary) return null
    if (
      !isTauriRuntime() ||
      (!summary.contentTruncated && !summary.ocrTruncated && !summary.hasHtml && !summary.hasRtf)
    ) {
      return summary
    }
    const snapTs = summary.timestamp
    const snapCopies = summary.copyCount
    const snapContent = summary.content
    const snapTitle = summary.title
    const snapTags = (summary.tags || []).join('\u001f')
    try {
      const full = await clipmasterAPI.getItemDetail(id)
      if (!full) return null
      const latest =
        get().history.find((i) => i.id === id) ?? get().vaultItems.find((i) => i.id === id)
      if (
        !latest ||
        latest.timestamp !== snapTs ||
        latest.copyCount !== snapCopies ||
        latest.content !== snapContent ||
        latest.title !== snapTitle ||
        (latest.tags || []).join('\u001f') !== snapTags
      ) {
        return full
      }
      set((state) => ({ itemDetails: { ...state.itemDetails, [id]: full } }))
      return full
    } catch {
      return summary
    }
  },

  setSearchQuery: (searchQuery) => {
    const {
      history,
      vaultItems,
      activeTab,
      filterType,
      workspaceFilter,
      sortMode,
      timeFilter,
      activeTarget,
      _searchReqSeq,
    } = get()
    const nextSeq = _searchReqSeq + 1
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    set({
      searchQuery,
      _searchReqSeq: nextSeq,
      backendSearchIds: null,
      filteredHistory: filterHistory(
        source,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        index,
        activeTarget,
        null,
      ),
    })

    const shouldBackendSearch =
      isTauriRuntime() &&
      activeTab !== 'vault' &&
      hasFreeTextTokens(searchQuery) &&
      (history.length > 500 || history.some((i) => i.contentTruncated || i.ocrTruncated))
    if (!shouldBackendSearch) return

    void clipmasterAPI
      .searchHistoryIds(searchQuery, 500)
      .then((ids) => {
        const cur = get()
        if (cur._searchReqSeq !== nextSeq || cur.activeTab === 'vault') return
        const extra = new Set(ids)
        set({
          backendSearchIds: extra,
          filteredHistory: filterHistory(
            cur.history,
            cur.activeTab,
            cur.searchQuery,
            cur.filterType,
            cur.workspaceFilter,
            cur.sortMode,
            cur.timeFilter,
            searchIndex,
            cur.activeTarget,
            extra,
          ),
        })
      })
      .catch(() => {})
  },

  rememberSearch: (query) => {
    const trimmed = query.trim().replace(/\s+/g, ' ').slice(0, 160)
    if (trimmed.length < 2) return
    const prev = get().settings.recentSearches
    const next = [trimmed, ...prev.filter((q) => q.toLowerCase() !== trimmed.toLowerCase())].slice(
      0,
      8,
    )
    void get()
      .updateSettings({ recentSearches: next })
      .catch(() => {})
  },

  setSelectedId: (selectedId) => set({ selectedId }),
  setSettings: (settings) =>
    set((state) => ({
      settings: mergeSettings(state.settings, settings),
    })),
  setPrivacy: (privacy) => set({ privacy }),
  setStorageHealth: (storageHealth) => set({ storageHealth }),
  setHotkeyStatus: (hotkeyStatus) => set({ hotkeyStatus }),
  setLegacyInfo: (legacyInfo) => set({ legacyInfo }),
  setLegacyWizardOpen: (legacyWizardOpen) => set({ legacyWizardOpen }),
  dismissLegacyBanner: () => {
    set({ legacyBannerDismissed: true })
    void get()
      .updateSettings({ legacyBannerDismissed: true })
      .catch(() => {})
  },
  setQuickLookId: (quickLookId) => set({ quickLookId }),
  setQuickAddOpen: (quickAddOpen) => set({ quickAddOpen }),
  setSmartActionItemId: (smartActionItemId) => set({ smartActionItemId }),
  setRedactorModalItemId: (redactorModalItemId) => set({ redactorModalItemId }),
  setImageRedactorItemId: (imageRedactorItemId) => set({ imageRedactorItemId }),
  setDiffItemIds: (diffItemIds) => set({ diffItemIds }),
  setQrModalText: (qrModalText) => set({ qrModalText }),
  openLanTransfer: (itemId = null) => set({ lanTransferOpen: true, lanTransferItemId: itemId }),
  closeLanTransfer: () => set({ lanTransferOpen: false, lanTransferItemId: null }),
  setAppLockStatus: (appLockStatus) => {
    if (appLockStatus?.locked) {
      vaultSearchIndex = createClipboardSearchIndex([])
      set({ appLockStatus, ...LOCKED_MODAL_RESET })
      get().setHistory([])
      return
    }
    if (appLockStatus && !appLockStatus.vaultUnlocked) {
      vaultSearchIndex = createClipboardSearchIndex([])
      const isVaultTab = get().activeTab === 'vault'
      set({
        appLockStatus,
        ...VAULT_LOCK_RESET,
        ...(isVaultTab ? { filteredHistory: [], selectedIds: [], selectionMode: false } : {}),
      })
      return
    }
    set({ appLockStatus })
  },
  setClipboardClearStatus: (clipboardClearStatus) => set({ clipboardClearStatus }),
  loadVaultItems: async () => {
    if (!isTauriRuntime()) return
    try {
      const items = await clipmasterAPI.getVaultItems()
      vaultSearchIndex = createClipboardSearchIndex(items)
      const {
        activeTab,
        vaultItems: prevVault,
        itemDetails,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
      } = get()
      const nextDetails = { ...itemDetails }
      for (const prev of prevVault) delete nextDetails[prev.id]
      for (const cur of items) delete nextDetails[cur.id]
      set({
        vaultItems: items,
        itemDetails: nextDetails,
        ...(activeTab === 'vault'
          ? {
              filteredHistory: filterHistory(
                items,
                'vault',
                searchQuery,
                filterType,
                workspaceFilter,
                sortMode,
                timeFilter,
                vaultSearchIndex,
              ),
            }
          : {}),
      })
    } catch {
      vaultSearchIndex = createClipboardSearchIndex([])
      const { activeTab } = get()
      set({
        vaultItems: [],
        ...(activeTab === 'vault' ? { filteredHistory: [] } : {}),
      })
    }
  },
  lockAppNow: async () => {
    if (!isTauriRuntime()) return
    const status = await clipmasterAPI.lockAppNow()
    if (status.locked) {
      vaultSearchIndex = createClipboardSearchIndex([])
      set({ appLockStatus: status, ...LOCKED_MODAL_RESET })
      get().setHistory([])
      return
    }
    vaultSearchIndex = createClipboardSearchIndex([])
    const isVaultTab = get().activeTab === 'vault'
    set({
      appLockStatus: status,
      ...VAULT_LOCK_RESET,
      ...(isVaultTab ? { filteredHistory: [], selectedIds: [], selectionMode: false } : {}),
    })
  },
  unlockApp: async (method, pin) => {
    if (!isTauriRuntime()) return
    const status = await clipmasterAPI.unlockApp(method, pin)
    set({ appLockStatus: status })
    if (!status.locked) {
      const hist = await clipmasterAPI.getHistory()
      get().setHistory(hist)
    }
    if (status.vaultUnlocked) {
      await get().loadVaultItems()
    }
  },
  toggleItemVault: async (id) => {
    if (!isTauriRuntime()) return false
    const nowVault = await clipmasterAPI.toggleItemVault(id)
    if (get().appLockStatus?.vaultUnlocked ?? true) {
      await get().loadVaultItems()
    }
    if (!nowVault) {
      const hist = await clipmasterAPI.getHistory()
      get().setHistory(hist)
    }
    return nowVault
  },
  clearSystemClipboardNow: async () => {
    if (!isTauriRuntime()) return false
    const cleared = await clipmasterAPI.clearSystemClipboardNow()
    set({ clipboardClearStatus: { active: false, clearAt: 0, reason: null } })
    return cleared
  },
  setPendingTemplatePrompt: (pendingTemplatePrompt) => set({ pendingTemplatePrompt }),
  setContextBypassOnce: (contextBypassOnce) => set({ contextBypassOnce }),
  setOcrStatus: (ocrStatus) => set({ ocrStatus }),
  setPasteQueue: (pasteQueue) => set({ pasteQueue }),
  setActiveTarget: (activeTarget) => {
    const {
      history,
      vaultItems,
      activeTab,
      searchQuery,
      filterType,
      workspaceFilter,
      sortMode,
      timeFilter,
      viewMode,
      settings,
    } = get()
    const nextSort =
      viewMode === 'quick' && settings.contextPaste.smartRanking && activeTarget
        ? 'smart'
        : sortMode
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    set({
      activeTarget,
      contextBypassOnce: false,
      sortMode: nextSort,
      filteredHistory: filterHistory(
        source,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        nextSort,
        timeFilter,
        index,
        activeTarget,
      ),
    })
  },
  setAppVersion: (appVersion) => set({ appVersion }),

  setActiveTab: (activeTab) => {
    const { history, vaultItems, searchQuery, filterType, workspaceFilter, sortMode, timeFilter } =
      get()
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    set({
      activeTab,
      selectionMode: false,
      selectedIds: [],
      filteredHistory: filterHistory(
        source,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        index,
      ),
    })
    if (activeTab === 'vault' && (get().appLockStatus?.vaultUnlocked ?? true)) {
      void get().loadVaultItems()
    }
  },

  setViewMode: (viewMode) => {
    const {
      history,
      vaultItems,
      activeTab,
      searchQuery,
      filterType,
      workspaceFilter,
      sortMode,
      timeFilter,
      activeTarget,
      settings,
    } = get()
    const nextSort: SortMode =
      viewMode === 'quick' && settings.contextPaste.smartRanking && activeTarget
        ? 'smart'
        : viewMode === 'library' && sortMode === 'smart'
          ? 'newest'
          : sortMode
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    set({
      viewMode,
      sortMode: nextSort,
      filteredHistory: filterHistory(
        source,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        nextSort,
        timeFilter,
        index,
        activeTarget,
      ),
    })
  },

  setFilterType: (filterType) => {
    const { history, vaultItems, activeTab, searchQuery, workspaceFilter, sortMode, timeFilter } =
      get()
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    set({
      filterType,
      filteredHistory: filterHistory(
        source,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        index,
      ),
    })
  },

  setWorkspaceFilter: (workspaceFilter) => {
    const { history, vaultItems, activeTab, searchQuery, filterType, sortMode, timeFilter } = get()
    const nextTab: ActiveTab =
      activeTab === 'settings' || activeTab === 'stats' || activeTab === 'collections'
        ? 'history'
        : activeTab
    const { source, index } = getActiveSource({ activeTab: nextTab, history, vaultItems })
    set({
      workspaceFilter,
      activeTab: nextTab,
      filteredHistory: filterHistory(
        source,
        nextTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        index,
      ),
    })
  },

  setSortMode: (sortMode) => {
    const {
      history,
      vaultItems,
      activeTab,
      searchQuery,
      filterType,
      workspaceFilter,
      timeFilter,
      activeTarget,
    } = get()
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    set({
      sortMode,
      filteredHistory: filterHistory(
        source,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        index,
        activeTarget,
      ),
    })
  },

  setTimeFilter: (timeFilter) => {
    const { history, vaultItems, activeTab, searchQuery, filterType, workspaceFilter, sortMode } =
      get()
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    set({
      timeFilter,
      filteredHistory: filterHistory(
        source,
        activeTab,
        searchQuery,
        filterType,
        workspaceFilter,
        sortMode,
        timeFilter,
        index,
      ),
    })
  },

  resetFilters: () => {
    const { history, vaultItems, activeTab } = get()
    const { source, index } = getActiveSource({ activeTab, history, vaultItems })
    set({
      searchQuery: '',
      filterType: null,
      workspaceFilter: null,
      timeFilter: 'all',
      sortMode: 'newest',
      filteredHistory: filterHistory(source, activeTab, '', null, null, 'newest', 'all', index),
    })
  },

  setSelectionMode: (selectionMode) =>
    set({ selectionMode, selectedIds: selectionMode ? get().selectedIds : [] }),
  toggleSelection: (id) => {
    const cur = get().selectedIds
    set({ selectedIds: cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id] })
  },
  selectAllFiltered: () => set({ selectedIds: get().filteredHistory.map((i) => i.id) }),
  clearSelection: () => set({ selectedIds: [], selectionMode: false }),

  addToStack: (id) => {
    const { history, vaultItems, stackIds } = get()
    if (
      (!history.some((i) => i.id === id) && !vaultItems.some((i) => i.id === id)) ||
      stackIds.includes(id)
    )
      return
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
      set((state) => ({ settings: mergeSettings(state.settings, applied) }))
      return applied
    } catch (err) {
      set({ settings: prev })
      throw err
    }
  },

  applyHotkeyPreset: async (preset) => {
    if (!isTauriRuntime()) return null
    const [settings, status] = await clipmasterAPI.applyHotkeyPreset(preset)
    set((state) => ({ settings: mergeSettings(state.settings, settings), hotkeyStatus: status }))
    return status
  },

  copyItem: async (id, options) => {
    const { _copiedTimer, settings, contextBypassOnce, history, vaultItems } = get()
    if (!isTauriRuntime()) return false
    if (!options?.rawTemplate && !options?.templateInputs) {
      const targetItem = history.find((i) => i.id === id) ?? vaultItems.find((i) => i.id === id)
      if (targetItem && targetItem.type !== 'image') {
        const needsPrompt = targetItem.hasInteractiveTemplate
          ? true
          : targetItem.contentTruncated
            ? false
            : extractInteractiveTemplateFields(targetItem.content).length > 0
        if (needsPrompt) {
          if (targetItem.contentTruncated) {
            await get().ensureItemDetail(id)
          }
          set({ pendingTemplatePrompt: { itemId: id, options } })
          return false
        }
      }
    }
    try {
      if (_copiedTimer) clearTimeout(_copiedTimer)
      const effectiveOptions: CopyOptions | undefined =
        contextBypassOnce && options?.applyContextTransform === undefined
          ? { ...options, applyContextTransform: false }
          : options
      const delta = await clipmasterAPI.copyToClipboard(id, undefined, effectiveOptions)
      if (contextBypassOnce) set({ contextBypassOnce: false })
      get().applyHistoryDelta(delta)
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
    set({
      activeTab: draft.vault ? 'vault' : 'history',
      searchQuery: '',
      filterType: null,
      workspaceFilter: null,
    })
    get().applyHistoryDelta(res.delta)
    if (draft.vault) {
      await get().loadVaultItems()
    }
    set({ quickAddOpen: false, selectedId: res.itemId })
    return { itemId: res.itemId, created: res.created }
  },

  updateItem: async (id, content, tags) => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.updateItem(id, { content, tags: normalizeTags(tags) })
    get().applyHistoryDelta(delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
  },

  updateItemTitle: async (id, title) => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.updateItem(id, { title })
    get().applyHistoryDelta(delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
  },

  updateItemTrigger: async (id, triggerKeyword) => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.updateItem(id, { triggerKeyword })
    get().applyHistoryDelta(delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
  },

  mergeCopyItems: async (ids, mode) => {
    if (ids.length === 0) return false
    const { history, vaultItems, ensureItemDetail, copyRawText } = get()
    const parts: string[] = []
    for (const id of ids) {
      const summary = history.find((i) => i.id === id) ?? vaultItems.find((i) => i.id === id)
      if (!summary) continue
      const full = summary.contentTruncated ? (await ensureItemDetail(id)) || summary : summary
      const text = full.type === 'image' ? full.ocrText?.trim() || '' : full.content
      if (text) parts.push(text)
    }
    if (parts.length === 0) return false
    let merged = ''
    if (mode === 'blank-line') merged = parts.join('\n\n')
    else if (mode === 'comma') merged = parts.join(', ')
    else if (mode === 'markdown-list') merged = parts.map((p) => `- ${p}`).join('\n')
    else merged = parts.join('\n')
    return copyRawText(merged)
  },

  updateItemTags: async (id, tags) => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.updateItemTags(id, normalizeTags(tags))
    get().applyHistoryDelta(delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
  },

  updateItemWorkspace: async (id, workspace) => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.updateItem(id, { workspace })
    get().applyHistoryDelta(delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
  },

  togglePin: async (id) => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.togglePin(id)
    get().applyHistoryDelta(delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
  },

  toggleFavorite: async (id) => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.toggleFavorite(id)
    get().applyHistoryDelta(delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
  },

  batchUpdateItems: async (ids, patch) => {
    if (!isTauriRuntime() || ids.length === 0) return
    const delta = await clipmasterAPI.batchUpdateItems(ids, {
      ...patch,
      addTags: patch.addTags ? normalizeTags(patch.addTags) : undefined,
    })
    get().applyHistoryDelta(delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
  },

  deleteItems: async (ids) => {
    if (!isTauriRuntime() || ids.length === 0) return 0
    const res = await clipmasterAPI.deleteItems(ids)
    set({ lastDeleted: res.deleted, selectedIds: [], selectionMode: false })
    get().applyHistoryDelta(res.delta)
    if (get().activeTab === 'vault') await get().loadVaultItems()
    return res.deleted.length
  },

  restoreLastDeleted: async () => {
    const deleted = get().lastDeleted
    if (!isTauriRuntime() || deleted.length === 0) return 0
    const delta = await clipmasterAPI.restoreItems(deleted)
    get().applyHistoryDelta(delta)
    set({ lastDeleted: [] })
    if (get().activeTab === 'vault') await get().loadVaultItems()
    return deleted.length
  },

  clearHistory: async () => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.clearHistory()
    get().applyHistoryDelta(delta)
  },

  clearAllHistory: async () => {
    if (!isTauriRuntime()) return
    const delta = await clipmasterAPI.clearAllHistory()
    get().applyHistoryDelta(delta)
  },

  importHistory: async (payload, mode = 'merge') => {
    if (!isTauriRuntime()) return 0
    const res = await clipmasterAPI.importHistory(payload, mode)
    get().applyHistoryDelta(res.delta)
    if (get().appLockStatus?.vaultUnlocked ?? true) {
      await get().loadVaultItems()
    }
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
    get().applyHistoryDelta(res.delta)
    set({
      settings: { ...defaultSettings, ...res.settings, legacyBannerDismissed: true },
      legacyWizardOpen: false,
      legacyBannerDismissed: true,
    })
    void get().refreshLegacyInfo()
    void get().refreshStorageHealth()
    // Persist the dismissal so the banner never reappears after a successful import.
    void get()
      .updateSettings({ legacyBannerDismissed: true })
      .catch(() => {})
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

  startPasteQueue: async (ids, autoAdvance = true, hideWindow = false) => {
    if (!isTauriRuntime() || ids.length === 0) return
    const next = await clipmasterAPI.startPasteQueue(ids, autoAdvance, hideWindow)
    set({ pasteQueue: next, selectedIds: [], selectionMode: false, stackIds: [] })
  },

  advancePasteQueue: async () => {
    if (!isTauriRuntime()) return
    const next = await clipmasterAPI.advancePasteQueue()
    set({ pasteQueue: next })
  },

  stepBackPasteQueue: async () => {
    if (!isTauriRuntime()) return
    const next = await clipmasterAPI.stepBackPasteQueue()
    set({ pasteQueue: next })
  },

  stopPasteQueue: async () => {
    if (!isTauriRuntime()) return
    const next = await clipmasterAPI.stopPasteQueue()
    set({ pasteQueue: next })
  },

  runOcrForItem: async (id) => {
    if (!isTauriRuntime()) return ''
    return clipmasterAPI.runOcrForItem(id)
  },

  copyRedactedItem: async (id, rules, pasteAfter = false) => {
    if (!isTauriRuntime()) return 0
    const res = await clipmasterAPI.copyRedacted({ itemId: id, rules, pasteAfter })
    return res.totalRedactions
  },

  setUpdateInfo: (info) => set({ updateInfo: info }),
  setUpdateProgress: (progress) => set({ updateDownload: progress }),

  checkForUpdates: async () => {
    if (!isTauriRuntime()) {
      get().notify('检查更新仅在桌面端运行时可用', 'warning')
      return
    }
    set({ updateChecking: true, updateError: null })
    try {
      const info = await clipmasterAPI.checkUpdate()
      const prev = get().updateInfo
      const sameVersion = prev?.latestVersion === info.latestVersion
      set({
        updateInfo: info,
        updateChecking: false,
        updateError: null,
        // Keep a downloaded installer if the version is unchanged; drop it if a
        // different (e.g. newer) version now applies.
        ...(sameVersion ? {} : { updateResult: null, updateDownload: null }),
      })
      if (info.available) {
        get().notify(`发现新版本 v${info.latestVersion}`, 'success')
      } else {
        get().notify('当前已是最新版本', 'neutral')
      }
    } catch (err) {
      set({ updateChecking: false, updateError: String(err) })
      get().notify(`检查更新失败：${String(err)}`, 'danger')
    }
  },

  downloadUpdate: async () => {
    const info = get().updateInfo
    if (!info || !info.available) return
    if (!isTauriRuntime()) {
      get().notify('下载更新仅在桌面端运行时可用', 'warning')
      return
    }
    set({
      updateDownload: {
        phase: 'downloading',
        downloaded: 0,
        total: info.assetSize ?? 0,
        percent: 0,
        message: null,
      },
      updateResult: null,
    })
    try {
      const res = await clipmasterAPI.downloadUpdate(info)
      set({
        updateResult: res,
        updateDownload: {
          phase: 'ready',
          downloaded: res.size,
          total: res.size,
          percent: 100,
          message: null,
        },
      })
      get().notify(
        res.verified ? '安装包已下载并通过 SHA-256 校验' : '安装包已下载（未找到校验文件）',
        res.verified ? 'success' : 'warning',
      )
    } catch (err) {
      set({
        updateDownload: {
          phase: 'error',
          downloaded: 0,
          total: 0,
          percent: 0,
          message: String(err),
        },
      })
      get().notify(`下载更新失败：${String(err)}`, 'danger')
    }
  },

  launchInstaller: async () => {
    const result = get().updateResult
    if (!result) return
    try {
      await clipmasterAPI.launchInstaller(result.path)
      get().notify(
        get().updateInfo?.isPortableAsset ? '正在替换便携版并重启…' : '已启动安装程序',
        'success',
      )
    } catch (err) {
      get().notify(`启动安装程序失败：${String(err)}`, 'danger')
    }
  },
}))
