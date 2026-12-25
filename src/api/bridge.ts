import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { save as saveDialog, open as openDialog } from '@tauri-apps/plugin-dialog'
import type {
  AppLockStatus,
  BatchUpdateItemPatch,
  ClipboardClearStatus,
  ClipboardItem,
  ClipboardItemDraft,
  ContextPasteNotice,
  CopyOptions,
  CreateItemResult,
  DeleteItemsResult,
  FolderSyncScope,
  FolderSyncStatus,
  ForegroundTarget,
  HistoryDelta,
  HotkeyStatus,
  ImageCacheCleanupResult,
  ImageInfoPayload,
  ImageMaskRegion,
  ImageRedactionResult,
  ImportHistoryResult,
  LanTransferStatus,
  LegacyImportOptions,
  LegacyImportResult,
  LegacyInspectResult,
  OcrSensitiveRegion,
  OcrStatus,
  PasteFeedbackNotice,
  PasteQueueState,
  PinnedCardPayload,
  PrivacyState,
  RedactionResult,
  RedactorRules,
  ScreenCaptureMode,
  ScreenCaptureResult,
  Settings,
  SmartActionExecResult,
  SmartActionPreview,
  StorageHealth,
  SyncDeviceInfo,
  TemplateRenderResult,
  TextDiffResult,
  UpdateDownloadProgress,
  UpdateDownloadResult,
  UpdateInfo,
  UpdateItemPatch,
  ViewMode,
} from '../types/clipboard'

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

export const clipmasterAPI = {
  getHistory: () => invoke<ClipboardItem[]>('get_history'),
  getItemDetail: (id: string) => invoke<ClipboardItem | null>('get_item_detail', { id }),
  searchHistoryIds: (query: string, limit?: number) =>
    invoke<string[]>('search_history_ids', { query, limit: limit ?? null }),
  getSettings: () => invoke<Settings>('get_settings'),
  getPrivacyState: () => invoke<PrivacyState>('get_privacy_state'),
  getAppVersion: () => invoke<string>('get_app_version'),
  getStorageHealth: () => invoke<StorageHealth>('get_storage_health'),
  getHotkeyStatus: () => invoke<HotkeyStatus>('get_hotkey_status'),

  updateSettings: (patch: Partial<Settings>) => invoke<Settings>('update_settings', { patch }),
  applyHotkeyPreset: (preset: 'coexistence' | 'standard') =>
    invoke<[Settings, HotkeyStatus]>('apply_hotkey_preset', { preset }),

  copyToClipboard: (itemId?: string, rawText?: string, options?: CopyOptions) =>
    invoke<HistoryDelta>('copy_to_clipboard', {
      itemId: itemId ?? null,
      rawText: rawText ?? null,
      options: options ?? null,
    }),

  createItem: (draft: ClipboardItemDraft) => invoke<CreateItemResult>('create_item', { draft }),
  updateItem: (id: string, patch: UpdateItemPatch) =>
    invoke<HistoryDelta>('update_item', { id, patch }),
  updateItemTags: (id: string, tags: string[]) =>
    invoke<HistoryDelta>('update_item_tags', { id, tags }),
  togglePin: (id: string) => invoke<HistoryDelta>('toggle_pin', { id }),
  toggleFavorite: (id: string) => invoke<HistoryDelta>('toggle_favorite', { id }),
  batchUpdateItems: (ids: string[], patch: BatchUpdateItemPatch) =>
    invoke<HistoryDelta>('batch_update_items', { ids, patch }),
  deleteItem: (id: string) => invoke<HistoryDelta>('delete_item', { id }),
  deleteItems: (ids: string[]) => invoke<DeleteItemsResult>('delete_items', { ids }),
  restoreItems: (items: ClipboardItem[]) => invoke<HistoryDelta>('restore_items', { items }),
  clearHistory: () => invoke<HistoryDelta>('clear_history'),
  clearAllHistory: () => invoke<HistoryDelta>('clear_all_history'),
  getVaultItems: () => invoke<ClipboardItem[]>('get_vault_items'),
  toggleItemVault: (id: string) => invoke<boolean>('toggle_item_vault', { id }),
  getClipboardClearStatus: () => invoke<ClipboardClearStatus>('get_clipboard_clear_status'),
  clearSystemClipboardNow: () => invoke<boolean>('clear_system_clipboard_now'),
  getAppLockStatus: () => invoke<AppLockStatus>('get_app_lock_status'),
  configureAppLock: (opts: {
    enabled: boolean
    pin?: string
    useWindowsHello: boolean
    idleMinutes: number
    lockOnSessionLock: boolean
    vaultOnly: boolean
    vaultAllowWindowsHello?: boolean
  }) =>
    invoke<AppLockStatus>('configure_app_lock', {
      enabled: opts.enabled,
      pin: opts.pin ?? null,
      useWindowsHello: opts.useWindowsHello,
      idleMinutes: opts.idleMinutes,
      lockOnSessionLock: opts.lockOnSessionLock,
      vaultOnly: opts.vaultOnly,
      vaultAllowWindowsHello: opts.vaultAllowWindowsHello ?? false,
    }),
  lockAppNow: () => invoke<AppLockStatus>('lock_app_now'),
  unlockApp: (method: 'windows-hello' | 'pin', pin?: string) =>
    invoke<AppLockStatus>('unlock_app', { method, pin: pin ?? null }),
  listSyncDevices: () => invoke<SyncDeviceInfo[]>('list_sync_devices'),
  deleteSyncDeviceSnapshot: (deviceId: string) =>
    invoke<SyncDeviceInfo[]>('delete_sync_device_snapshot', { deviceId }),
  diffTexts: (leftId: string, rightId: string) =>
    invoke<TextDiffResult>('diff_texts', { leftId, rightId }),
  startNativeDrag: (itemId: string) => invoke<void>('start_native_drag', { itemId }),
  generateQrSvg: (text: string) => invoke<string>('generate_qr_svg', { text }),
  decodeQrFromItem: (itemId: string) => invoke<string[]>('decode_qr_from_item', { itemId }),
  startScreenCapture: (mode: ScreenCaptureMode = 'ocr') =>
    invoke<void>('start_screen_capture', { mode }),
  getCapturePreview: () => invoke<string>('get_capture_preview'),
  completeScreenCapture: (
    mode: ScreenCaptureMode,
    nx: number,
    ny: number,
    nw: number,
    nh: number,
  ) => invoke<ScreenCaptureResult>('complete_screen_capture', { mode, nx, ny, nw, nh }),
  cancelScreenCapture: () => invoke<void>('cancel_screen_capture'),
  pinItemToScreen: (itemId: string) => invoke<string>('pin_item_to_screen', { itemId }),
  getPinCard: (pinId: string) => invoke<PinnedCardPayload>('get_pin_card', { pinId }),
  copyPinCard: (pinId: string) => invoke<boolean>('copy_pin_card', { pinId }),
  closePinWindow: (pinId: string) => invoke<void>('close_pin_window', { pinId }),

  exportBackupJson: () => invoke<string>('export_backup_json'),
  importHistory: (payload: unknown, mode: 'merge' | 'replace' = 'merge') =>
    invoke<ImportHistoryResult>('import_history', { payload, mode }),
  exportEncryptedBackup: (destPath: string, passphrase: string, includeImages = true) =>
    invoke<number>('export_encrypted_backup', { destPath, passphrase, includeImages }),
  importEncryptedBackup: (
    srcPath: string,
    passphrase: string,
    mode: 'merge' | 'replace' = 'merge',
  ) => invoke<ImportHistoryResult>('import_encrypted_backup', { srcPath, passphrase, mode }),
  getSyncStatus: () => invoke<FolderSyncStatus>('get_sync_status'),
  configureFolderSync: (opts: {
    syncDir: string
    passphrase?: string
    scope?: FolderSyncScope
    intervalMinutes?: number
    syncFavoriteImages?: boolean
    maxSyncImageKb?: number
    syncConfig?: boolean
  }) =>
    invoke<FolderSyncStatus>('configure_folder_sync', {
      syncDir: opts.syncDir,
      passphrase: opts.passphrase ?? null,
      scope: opts.scope ?? null,
      intervalMinutes: opts.intervalMinutes ?? null,
      syncFavoriteImages: opts.syncFavoriteImages ?? false,
      maxSyncImageKb: opts.maxSyncImageKb ?? 1024,
      syncConfig: opts.syncConfig ?? false,
    }),
  runFolderSync: () => invoke<FolderSyncStatus>('run_folder_sync'),
  startLanTransfer: (itemId?: string) =>
    invoke<LanTransferStatus>('start_lan_transfer', { itemId: itemId ?? null }),
  stopLanTransfer: () => invoke<void>('stop_lan_transfer'),
  getLanTransferStatus: () => invoke<LanTransferStatus>('get_lan_transfer_status'),
  disableFolderSync: (clearPassphrase = false) =>
    invoke<FolderSyncStatus>('disable_folder_sync', { clearPassphrase }),
  detectImageSensitiveRegions: (itemId: string, rules?: RedactorRules) =>
    invoke<OcrSensitiveRegion[]>('detect_image_sensitive_regions', {
      itemId,
      rules: rules ?? null,
    }),
  applyImageRedaction: (opts: {
    itemId: string
    regions: ImageMaskRegion[]
    saveAsNew?: boolean
    pasteAfter?: boolean
  }) =>
    invoke<ImageRedactionResult>('apply_image_redaction', {
      itemId: opts.itemId,
      regions: opts.regions,
      saveAsNew: opts.saveAsNew ?? false,
      pasteAfter: opts.pasteAfter ?? false,
    }),

  pauseMonitoring: (mode: 'timed' | 'until-resume' | 'current-application', minutes?: number) =>
    invoke<PrivacyState>('pause_monitoring', { mode, minutes: minutes ?? null }),
  resumeMonitoring: () => invoke<PrivacyState>('resume_monitoring'),

  getImageDataUrl: (imagePath: string, size: 'thumb' | 'detail' = 'thumb') =>
    invoke<string | null>('get_image_data_url', { imagePath, size }),
  getImageInfo: (imagePath: string) =>
    invoke<ImageInfoPayload | null>('get_image_info', { imagePath }),
  saveImageAs: async (imagePath: string): Promise<boolean> => {
    const destPath = await saveDialog({
      defaultPath: 'clipmaster-image.png',
      filters: [{ name: 'PNG Image', extensions: ['png'] }],
    })
    if (!destPath) return false
    return invoke<boolean>('save_image_as', { imagePath, destPath })
  },
  cleanupImageCache: () => invoke<ImageCacheCleanupResult>('cleanup_image_cache'),

  inspectLegacyElectronData: () => invoke<LegacyInspectResult>('inspect_legacy_electron_data'),
  importLegacyElectronData: (options?: LegacyImportOptions) =>
    invoke<LegacyImportResult>('import_legacy_electron_data', { options: options ?? null }),

  openExternalUrl: (url: string) => invoke<boolean>('open_external_url', { url }),
  showFileInFolder: (filePath: string) => invoke<boolean>('show_file_in_folder', { filePath }),

  // Diagnostics: log directory (tauri-plugin-log writes here)
  getLogDir: () => invoke<string>('get_log_dir'),
  openLogDir: () => invoke<boolean>('open_log_dir'),
  validateRegex: (pattern: string) => invoke<boolean>('validate_regex', { pattern }),
  // Export a redacted diagnostics bundle (version, OS, log tail, settings, DB stats)
  exportDiagnostics: () => invoke<string>('export_diagnostics'),

  setWindowMode: (mode: ViewMode) => invoke<void>('set_window_mode', { mode }),
  minimizeWindow: () => invoke<void>('minimize_window'),
  closeWindow: () => invoke<void>('close_window'),
  toggleMaximize: () => invoke<void>('toggle_maximize'),
  startDragging: () => getCurrentWindow().startDragging(),

  pickJsonFile: async (): Promise<string | null> => {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: 'ClipMaster Backup JSON', extensions: ['json'] }],
    })
    return typeof selected === 'string' ? selected : null
  },

  pickSaveCmbackup: async (): Promise<string | null> => {
    const dest = await saveDialog({
      defaultPath: `clipmaster-backup-${new Date().toISOString().slice(0, 10)}.cmbackup`,
      filters: [{ name: 'ClipMaster Encrypted Backup', extensions: ['cmbackup'] }],
    })
    return typeof dest === 'string' ? dest : null
  },

  pickOpenCmbackup: async (): Promise<string | null> => {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: 'ClipMaster Encrypted Backup', extensions: ['cmbackup'] }],
    })
    return typeof selected === 'string' ? selected : null
  },

  pickDirectory: async (): Promise<string | null> => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
    })
    return typeof selected === 'string' ? selected : null
  },

  // Feature 1: Offline OCR
  getOcrStatus: () => invoke<OcrStatus>('get_ocr_status'),
  runOcrForItem: (itemId: string) => invoke<string>('run_ocr_for_item', { itemId }),
  backfillImageOcr: () => invoke<number>('backfill_image_ocr'),

  // Feature 2: Privacy Redactor
  previewRedaction: (text: string, rules?: RedactorRules) =>
    invoke<RedactionResult>('preview_redaction', { text, rules: rules ?? null }),
  copyRedacted: (opts: {
    itemId?: string
    rawText?: string
    rules?: RedactorRules
    pasteAfter?: boolean
  }) =>
    invoke<RedactionResult>('copy_redacted', {
      itemId: opts.itemId ?? null,
      rawText: opts.rawText ?? null,
      rules: opts.rules ?? null,
      pasteAfter: opts.pasteAfter ?? false,
    }),

  // Feature 3: Active Foreground Target
  getActiveTarget: () => invoke<ForegroundTarget | null>('get_active_target'),

  // Feature 4: Smart Actions & Pipelines
  getSmartActions: (itemId?: string, rawText?: string) =>
    invoke<SmartActionPreview[]>('get_smart_actions', {
      itemId: itemId ?? null,
      rawText: rawText ?? null,
    }),
  runSmartAction: (opts: {
    itemId?: string
    rawText?: string
    actionId: string
    pasteAfter?: boolean
  }) =>
    invoke<SmartActionExecResult>('run_smart_action', {
      itemId: opts.itemId ?? null,
      rawText: opts.rawText ?? null,
      actionId: opts.actionId,
      pasteAfter: opts.pasteAfter ?? false,
    }),

  // Feature 5: Dynamic Templates & Auto-Advance Paste Queue
  renderTemplatePreview: (template: string, templateInputs?: Record<string, string>) =>
    invoke<TemplateRenderResult>('render_template_preview', {
      template,
      templateInputs: templateInputs ?? null,
    }),
  getPasteQueueState: () => invoke<PasteQueueState>('get_paste_queue_state'),
  startPasteQueue: (ids: string[], autoAdvance = true, hideWindow = false) =>
    invoke<PasteQueueState>('start_paste_queue', { ids, autoAdvance, hideWindow }),
  advancePasteQueue: () => invoke<PasteQueueState>('advance_paste_queue'),
  stepBackPasteQueue: () => invoke<PasteQueueState>('step_back_paste_queue'),
  stopPasteQueue: () => invoke<PasteQueueState>('stop_paste_queue'),

  onHistoryDelta: (cb: (delta: HistoryDelta) => void): Promise<UnlistenFn> =>
    listen<HistoryDelta>('history-delta', (e) => cb(e.payload)),
  onSettingsUpdated: (cb: (settings: Settings) => void): Promise<UnlistenFn> =>
    listen<Settings>('settings-updated', (e) => cb(e.payload)),
  onPrivacyUpdated: (cb: (state: PrivacyState) => void): Promise<UnlistenFn> =>
    listen<PrivacyState>('privacy-updated', (e) => cb(e.payload)),
  onStorageHealthChanged: (cb: (health: StorageHealth) => void): Promise<UnlistenFn> =>
    listen<StorageHealth>('storage-health-changed', (e) => cb(e.payload)),
  onHotkeyStatusChanged: (cb: (status: HotkeyStatus) => void): Promise<UnlistenFn> =>
    listen<HotkeyStatus>('hotkey-status-changed', (e) => cb(e.payload)),
  onFocusSearch: (cb: () => void): Promise<UnlistenFn> => listen<void>('focus-search', () => cb()),
  onShowSettings: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>('show-settings', () => cb()),
  onWindowMode: (cb: (mode: ViewMode) => void): Promise<UnlistenFn> =>
    listen<ViewMode>('window-mode', (e) => cb(e.payload)),
  onActiveTargetChanged: (cb: (target: ForegroundTarget | null) => void): Promise<UnlistenFn> =>
    listen<ForegroundTarget | null>('active-target-changed', (e) => cb(e.payload)),
  onPasteQueueUpdated: (cb: (state: PasteQueueState) => void): Promise<UnlistenFn> =>
    listen<PasteQueueState>('paste-queue-updated', (e) => cb(e.payload)),
  onPasteQueueFinished: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>('paste-queue-finished', () => cb()),
  onRedactorPasted: (cb: (res: RedactionResult) => void): Promise<UnlistenFn> =>
    listen<RedactionResult>('redactor-pasted', (e) => cb(e.payload)),
  onPlainPasted: (cb: () => void): Promise<UnlistenFn> => listen<void>('plain-pasted', () => cb()),
  onContextPasteApplied: (cb: (notice: ContextPasteNotice) => void): Promise<UnlistenFn> =>
    listen<ContextPasteNotice>('context-paste-applied', (e) => cb(e.payload)),
  onPasteFeedback: (cb: (notice: PasteFeedbackNotice) => void): Promise<UnlistenFn> =>
    listen<PasteFeedbackNotice>('paste-feedback', (e) => cb(e.payload)),
  onTextExpanded: (cb: (notice: PasteFeedbackNotice) => void): Promise<UnlistenFn> =>
    listen<PasteFeedbackNotice>('text-expanded', (e) => cb(e.payload)),
  onExpanderPromptTemplate: (cb: (itemId: string) => void): Promise<UnlistenFn> =>
    listen<string>('expander-prompt-template', (e) => cb(e.payload)),
  onScreenCaptureResult: (cb: (res: ScreenCaptureResult) => void): Promise<UnlistenFn> =>
    listen<ScreenCaptureResult>('screen-capture-result', (e) => cb(e.payload)),
  onAppLockChanged: (cb: (status: AppLockStatus) => void): Promise<UnlistenFn> =>
    listen<AppLockStatus>('app-lock-changed', (e) => cb(e.payload)),
  onClipboardClearScheduled: (cb: (status: ClipboardClearStatus) => void): Promise<UnlistenFn> =>
    listen<ClipboardClearStatus>('clipboard-clear-scheduled', (e) => cb(e.payload)),
  onClipboardAutoCleared: (cb: (cleared: boolean) => void): Promise<UnlistenFn> =>
    listen<boolean>('clipboard-auto-cleared', (e) => cb(e.payload)),

  // Software updates (GitHub Releases)
  checkUpdate: () => invoke<UpdateInfo>('check_update'),
  downloadUpdate: (info: UpdateInfo) => invoke<UpdateDownloadResult>('download_update', { info }),
  launchInstaller: (path: string) => invoke<void>('launch_installer', { path }),
  onUpdateAvailable: (cb: (info: UpdateInfo) => void): Promise<UnlistenFn> =>
    listen<UpdateInfo>('update-available', (e) => cb(e.payload)),
  onUpdateDownloadProgress: (cb: (progress: UpdateDownloadProgress) => void): Promise<UnlistenFn> =>
    listen<UpdateDownloadProgress>('update-download-progress', (e) => cb(e.payload)),
}
