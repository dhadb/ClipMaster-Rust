export const clipboardTypes = [
  'text',
  'link',
  'email',
  'color',
  'number',
  'code',
  'long-text',
  'json',
  'markdown',
  'file-path',
  'file-list',
  'phone',
  'image',
] as const

export type ClipboardType = (typeof clipboardTypes)[number]
export type ViewMode = 'quick' | 'library'
export type ActiveTab = 'history' | 'favorites' | 'collections' | 'stats' | 'settings'
export type SortMode = 'smart' | 'newest' | 'oldest' | 'most-used'
export type TimeFilter = 'all' | 'today' | 'week'
export type ThemeSetting =
  'dark' | 'light' | 'graphite' | 'forest' | 'rose' | 'ocean' | 'high-contrast' | 'auto'
export type ResolvedTheme = Exclude<ThemeSetting, 'auto'>
export type AccentSetting = 'theme' | 'violet' | 'teal' | 'blue' | 'rose' | 'amber'
export type LanguageSetting = 'system' | 'zh-CN' | 'en-US'

export interface ClipboardItem {
  id: string
  content: string
  html?: string
  rtf?: string
  type: ClipboardType
  timestamp: number
  pinned: boolean
  favorited: boolean
  copyCount: number
  firstTimestamp: number
  copyTimestamps?: number[]
  workspace?: string
  workspaceManual?: boolean
  sourceApplication?: string
  imagePath?: string
  files?: string[]
  tags?: string[]
  ocrText?: string
}

export interface SavedFilter {
  id: string
  label: string
  query: string
  filterType: string | null
  timeFilter: TimeFilter
  sortMode: SortMode
}

export interface SensitiveContentRules {
  credentials: boolean
  paymentCards: boolean
  identityNumbers: boolean
}

export interface RedactorRules {
  privateKeys: boolean
  jwt: boolean
  apiKeys: boolean
  kvSecrets: boolean
  emails: boolean
  phones: boolean
  paymentCards: boolean
  idNumbers: boolean
  ipAddresses: boolean
  userPaths: boolean
}

export type IdePathMode = 'off' | 'forward-slash' | 'quoted' | 'forward-slash-quoted'

export interface ContextPasteSettings {
  enabled: boolean
  stripRichInChat: boolean
  cleanPdfInIde: boolean
  idePathMode: IdePathMode
  markdownImageEnabled: boolean
  markdownAssetsDir: string
  markdownLinkPrefix: string
  smartRanking: boolean
}

export interface Settings {
  maxHistory: number
  hotkey: string
  searchHotkey: string
  clearHotkey: string
  redactHotkey: string
  autoStart: boolean
  minimizeToTray: boolean
  theme: ThemeSetting
  accentColor: AccentSetting
  language: LanguageSetting
  opacity: number
  fontSize: number
  windowWidth: number
  windowHeight: number
  showPreview: boolean
  listDensity: 'compact' | 'normal' | 'comfortable'
  copyOnSelect: boolean
  recordImages: boolean
  soundEnabled: boolean
  ignoreSensitive: boolean
  sensitiveRules: SensitiveContentRules
  blockedApplications: string[]
  ignoredPatterns: string[]
  hideAfterCopy: boolean
  quickPaste: boolean
  recentSearches: string[]
  savedFilters: SavedFilter[]
  autoDeleteDays: number
  verificationCodeTtlMinutes: number
  autoCheckUpdates: boolean
  updateCheckIntervalHours: number
  vibrancyEnabled: boolean
  ocrEnabled: boolean
  redactorRules: RedactorRules
  contextPaste: ContextPasteSettings
  autoCleanUrls: boolean
  legacyBannerDismissed: boolean
}

export interface UpdateInfo {
  available: boolean
  currentVersion: string
  latestVersion: string | null
  publishedAt: string | null
  notesZh: string | null
  notesEn: string | null
  assetName: string | null
  assetSize: number | null
  assetUrl: string | null
  checksumsUrl: string | null
  htmlUrl: string | null
}

export interface UpdateDownloadProgress {
  phase: 'downloading' | 'verifying' | 'ready' | 'error'
  downloaded: number
  total: number
  percent: number
  message: string | null
}

export interface UpdateDownloadResult {
  path: string
  sha256: string
  size: number
  verified: boolean
  assetName: string
}

export interface PrivacyState {
  paused: boolean
  pauseUntil: number
  pauseMode: 'timed' | 'until-resume' | 'application' | null
  protectedToday: number
  pausedWorkspace?: string
}

export interface StorageHealth {
  encryption: 'encrypted' | 'plain'
  dbPath: string
  dbSizeBytes: number
  imagesCount: number
  imagesSizeBytes: number
  recoveredFromBackup: boolean
  loadFailed: boolean
  trimmedOnSave: number
  lastError: string | null
}

export interface LegacyInspectResult {
  found: boolean
  legacyDir: string
  dataFileExists: boolean
  encrypted: boolean
  totalItems: number
  favoriteItems: number
  pinnedItems: number
  imageItems: number
  imageFilesCount: number
  alreadyMigratedAt: number | null
  error: string | null
}

export interface LegacyImportOptions {
  importHistory: boolean
  importImages: boolean
  importSettings: boolean
}

export interface LegacyImportResult {
  history: ClipboardItem[]
  settings: Settings
  importedItems: number
  importedImages: number
  skippedImages: number
  migratedAt: number
}

export interface HotkeyStatus {
  hotkey: string
  hotkeyActive: boolean
  searchHotkey: string
  searchHotkeyActive: boolean
  clearHotkey: string
  clearHotkeyActive: boolean
  redactHotkey: string
  redactHotkeyActive: boolean
  isCoexistenceMode: boolean
  conflictMessage: string | null
}

export interface ImageInfoPayload {
  bytes: number
  width: number
  height: number
}

export interface ImageCacheCleanupResult {
  deleted: number
  bytes: number
}

export interface CreateItemResult {
  history: ClipboardItem[]
  itemId: string | null
  created: boolean
}

export interface DeleteItemsResult {
  history: ClipboardItem[]
  deleted: ClipboardItem[]
}

export interface ImportHistoryResult {
  history: ClipboardItem[]
  imported: number
}

export interface ClipboardItemDraft {
  content: string
  tags?: string[]
  pinned?: boolean
  favorited?: boolean
}

export interface UpdateItemPatch {
  content?: string
  tags?: string[]
  workspace?: string
}

export interface BatchUpdateItemPatch {
  pinned?: boolean
  favorited?: boolean
  addTags?: string[]
}

export interface CopyOptions {
  pasteAfterCopy?: boolean
  plainTextOnly?: boolean
  applyContextTransform?: boolean
  rawTemplate?: boolean
}

export interface ForegroundTarget {
  hwnd: string
  processId: number
  processName: string
  applicationKey: string
  workspace: string
  capturedAt: number
}

export interface OcrStatus {
  available: boolean
  activeLanguage: string | null
  availableLanguages: string[]
}

export interface RedactionSpan {
  kind: string
  label: string
  originalStart: number
  originalEnd: number
  redactedStart: number
  redactedEnd: number
  originalText: string
  replacement: string
}

export interface RedactionResult {
  original: string
  redacted: string
  spans: RedactionSpan[]
  totalRedactions: number
  countsByKind: Record<string, number>
}

export interface SmartActionPreview {
  id: string
  category: string
  title: string
  subtitle: string
  preview: string
  badge: string | null
}

export interface SmartActionExecResult {
  actionId: string
  title: string
  output: string
  pasted: boolean
}

export interface PasteQueueEntrySummary {
  id: string
  preview: string
  type: string
}

export interface PasteQueueState {
  active: boolean
  autoAdvance: boolean
  currentIndex: number
  total: number
  entries: PasteQueueEntrySummary[]
}

export interface TemplateRenderResult {
  isTemplate: boolean
  rendered: string
  variables: string[]
}

export interface ContextPasteNotice {
  targetApp: string
  ruleLabel: string
}
