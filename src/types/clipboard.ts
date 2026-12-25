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
export type ActiveTab = 'history' | 'favorites' | 'vault' | 'collections' | 'stats' | 'settings'
export type SortMode = 'smart' | 'newest' | 'oldest' | 'most-used'
export type TimeFilter = 'all' | 'today' | 'week'
export type ThemeSetting =
  'dark' | 'light' | 'graphite' | 'forest' | 'rose' | 'ocean' | 'high-contrast' | 'auto'
export type ResolvedTheme = Exclude<ThemeSetting, 'auto'>
export type AccentSetting = 'theme' | 'violet' | 'teal' | 'blue' | 'rose' | 'amber'
export type LanguageSetting = 'system' | 'zh-CN' | 'en-US'

export interface ClipboardItem {
  id: string
  title?: string
  triggerKeyword?: string
  content: string
  html?: string
  rtf?: string
  hasHtml?: boolean
  hasRtf?: boolean
  type: ClipboardType
  timestamp: number
  pinned: boolean
  favorited: boolean
  vault?: boolean
  copyCount: number
  firstTimestamp: number
  copyTimestamps?: number[]
  workspace?: string
  workspaceManual?: boolean
  sourceApplication?: string
  sourceUrl?: string
  sourceWindowTitle?: string
  imagePath?: string
  files?: string[]
  tags?: string[]
  ocrText?: string
  contentTruncated?: boolean
  contentLength?: number
  ocrTruncated?: boolean
  hasTemplate?: boolean
  hasInteractiveTemplate?: boolean
}

export interface HistoryDelta {
  kind: 'upsert' | 'remove' | 'reset'
  upserted: ClipboardItem[]
  deletedIds: string[]
  totalCount: number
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

export interface CustomRedactorRule {
  id: string
  name: string
  pattern: string
  replacement: string
  enabled: boolean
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
  customRules?: CustomRedactorRule[]
}

export type QuickPastePosition = 'cursor-monitor' | 'caret-or-cursor' | 'center' | 'remember-last'

export type IdePathMode = 'off' | 'forward-slash' | 'quoted' | 'forward-slash-quoted'
export type PasteMethod = 'ctrl-v' | 'ctrl-shift-v' | 'shift-insert' | 'type-as-keys'

export interface AppPasteRule {
  id: string
  appPattern: string
  pasteMethod: PasteMethod
  enabled: boolean
}

export interface CustomContextRule {
  id: string
  name: string
  appPattern: string
  stripRich: boolean
  cleanPdf: boolean
  idePathMode: IdePathMode
  enabled: boolean
}

export interface PasteFeedbackNotice {
  status: 'blocked-uipi' | 'send-failed' | 'expanded' | string
  targetApp: string
  message: string
}

export interface DiffLine {
  kind: 'equal' | 'add' | 'remove'
  leftNo: number | null
  rightNo: number | null
  text: string
}

export interface TextDiffResult {
  leftTitle: string
  rightTitle: string
  added: number
  removed: number
  unchanged: number
  truncated: boolean
  lines: DiffLine[]
}

export interface PinnedCardPayload {
  id: string
  kind: 'image' | 'text'
  title?: string
  text?: string
  imageDataUrl?: string
  width: number
  height: number
  fromVault?: boolean
}

export type ScreenCaptureMode = 'ocr' | 'qr' | 'redact' | 'pin' | 'eyedropper'

export interface ScreenCaptureResult {
  mode: ScreenCaptureMode | string
  text: string | null
  qrCodes: string[]
  savedItemId: string | null
  delta: HistoryDelta | null
}

export interface CopyRule {
  id: string
  name: string
  enabled: boolean
  appPattern: string
  domainPattern?: string
  windowTitlePattern?: string
  itemType: string
  contentRegex: string
  addTags: string[]
  setWorkspace: string
  autoPin: boolean
  autoFavorite: boolean
  moveToVault: boolean
  autoClearSeconds: number
  transformId: string
}

export interface CustomTransformStep {
  kind: 'regex' | 'builtin'
  pattern: string
  replacement: string
  builtinId: string
}

export interface CustomTransformChain {
  id: string
  name: string
  enabled: boolean
  steps: CustomTransformStep[]
}

export interface LocalScriptAction {
  id: string
  name: string
  command: string
  args: string[]
  timeoutMs: number
  enabled: boolean
}

export interface ContextPasteSettings {
  enabled: boolean
  stripRichInChat: boolean
  cleanPdfInIde: boolean
  idePathMode: IdePathMode
  markdownImageEnabled: boolean
  markdownAssetsDir: string
  markdownLinkPrefix: string
  smartRanking: boolean
  appPasteRules?: AppPasteRule[]
  customRules?: CustomContextRule[]
}

export type FolderSyncScope = 'favorites-and-templates' | 'all-text'

export interface ClipboardClearStatus {
  active: boolean
  clearAt: number
  reason: string | null
}

export interface AppLockStatus {
  enabled: boolean
  locked: boolean
  vaultUnlocked: boolean
  hasPin: boolean
  windowsHelloAvailable: boolean
  useWindowsHello: boolean
  vaultOnly: boolean
  idleMinutes: number
  lockOnSessionLock: boolean
  vaultCryptoActive?: boolean
  vaultAllowWindowsHello?: boolean
  vaultRequiresPinUnlock?: boolean
}

export interface SyncDeviceInfo {
  deviceId: string
  fileName: string
  isSelf: boolean
  sizeBytes: number
  modifiedAt: number | null
}

export interface LanTransferStatus {
  running: boolean
  url: string | null
  port: number | null
  qrSvg: string | null
  receivedCount: number
  sharedPreview: string | null
  hasSharedImage: boolean
  expiresAt: number | null
}

export interface FolderSyncSettings {
  enabled: boolean
  syncDir: string
  deviceId: string
  scope: FolderSyncScope
  intervalMinutes: number
  syncFavoriteImages?: boolean
  maxSyncImageKb?: number
  syncConfig?: boolean
}

export interface FolderSyncStatus {
  enabled: boolean
  syncDir: string
  deviceId: string
  scope: FolderSyncScope
  intervalMinutes: number
  hasPassphrase: boolean
  lastSyncAt: number | null
  lastError: string | null
  remoteDevices: number
  syncedItems: number
  syncConfig?: boolean
}

export interface Settings {
  maxHistory: number
  hotkey: string
  searchHotkey: string
  clearHotkey: string
  redactHotkey: string
  plainPasteHotkey: string
  pauseToggleHotkey: string
  quickPastePosition: QuickPastePosition
  lastQuickX?: number | null
  lastQuickY?: number | null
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
  blockedDomains?: string[]
  blockedWindowTitles?: string[]
  ignoredPatterns: string[]
  hideAfterCopy: boolean
  quickPaste: boolean
  recentSearches: string[]
  savedFilters: SavedFilter[]
  autoDeleteDays: number
  verificationCodeTtlMinutes: number
  autoClearOtpSeconds: number
  autoClearRedactedSeconds: number
  appLockEnabled: boolean
  appLockUseWindowsHello: boolean
  appLockIdleMinutes: number
  appLockOnSessionLock: boolean
  appLockVaultOnly: boolean
  vaultAllowWindowsHello?: boolean
  autoCheckUpdates: boolean
  updateCheckIntervalHours: number
  vibrancyEnabled: boolean
  ocrEnabled: boolean
  ocrLanguage: string
  textExpanderEnabled: boolean
  textExpanderRestoreClipboard?: boolean
  textExpanderRequireDelimiter?: boolean
  textExpanderImeGuard?: boolean
  captureOcrHotkey: string
  redactorRules: RedactorRules
  contextPaste: ContextPasteSettings
  autoCleanUrls: boolean
  legacyBannerDismissed: boolean
  folderSync: FolderSyncSettings
  copyRules?: CopyRule[]
  customScriptsEnabled?: boolean
  customTransformChains?: CustomTransformChain[]
  localScriptActions?: LocalScriptAction[]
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
  isPortableAsset?: boolean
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
  portableMode?: boolean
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
  delta: HistoryDelta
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
  plainPasteHotkey: string
  plainPasteHotkeyActive: boolean
  pauseToggleHotkey: string
  pauseToggleHotkeyActive: boolean
  captureOcrHotkey: string
  captureOcrHotkeyActive: boolean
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
  delta: HistoryDelta
  itemId: string | null
  created: boolean
}

export interface DeleteItemsResult {
  delta: HistoryDelta
  deleted: ClipboardItem[]
}

export interface ImportHistoryResult {
  delta: HistoryDelta
  imported: number
}

export interface ClipboardItemDraft {
  title?: string
  triggerKeyword?: string
  content: string
  tags?: string[]
  pinned?: boolean
  favorited?: boolean
  vault?: boolean
}

export interface UpdateItemPatch {
  title?: string
  triggerKeyword?: string
  content?: string
  tags?: string[]
  workspace?: string
  vault?: boolean
}

export interface BatchUpdateItemPatch {
  pinned?: boolean
  favorited?: boolean
  vault?: boolean
  addTags?: string[]
}

export interface CopyOptions {
  pasteAfterCopy?: boolean
  plainTextOnly?: boolean
  applyContextTransform?: boolean
  rawTemplate?: boolean
  templateInputs?: Record<string, string>
  clearClipboardAfterSeconds?: number
}

export interface ForegroundTarget {
  hwnd: string
  processId: number
  processName: string
  applicationKey: string
  workspace: string
  capturedAt: number
  isElevated?: boolean
  windowTitle?: string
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

export interface TemplatePromptField {
  key: string
  kind: 'input' | 'choice'
  label: string
  defaultValue?: string
  options?: string[]
}

export interface TemplateRenderResult {
  isTemplate: boolean
  rendered: string
  variables: string[]
  fields?: TemplatePromptField[]
}

export interface ContextPasteNotice {
  targetApp: string
  ruleLabel: string
}

export type ImageMaskStyle = 'mosaic' | 'blur' | 'solid'

export interface ImageMaskRegion {
  x: number
  y: number
  width: number
  height: number
  style: ImageMaskStyle
}

export interface OcrSensitiveRegion {
  kind: string
  label: string
  text: string
  x: number
  y: number
  width: number
  height: number
}

export interface ImageRedactionResult {
  copied: boolean
  pasted: boolean
  newItemId: string | null
  delta: HistoryDelta
}
