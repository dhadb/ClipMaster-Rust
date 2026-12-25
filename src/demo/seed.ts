import { defaultSettings, useClipboardStore } from '@/store/clipboardStore'
import type { ClipboardItem } from '@/types/clipboard'

let seeded = false

/**
 * Populates realistic clipboard data when previewing `ui-v2` in a regular
 * browser outside Tauri so every list card, inspector tool, chart, and
 * collection can be exercised directly.
 */
export function seedDemoData() {
  if (seeded) return
  seeded = true

  const now = Date.now()
  const min = 60 * 1000
  const hour = 60 * min
  const day = 24 * hour

  const demoHistory: ClipboardItem[] = [
    {
      id: 'demo-1',
      content: `pub fn apply_window_vibrancy(window: &WebviewWindow, enabled: bool, theme: &str) {\n    let _ = window_vibrancy::clear_mica(window);\n    if enabled {\n        let is_light = theme == "light";\n        let _ = window_vibrancy::apply_mica(window, Some(!is_light));\n    }\n}`,
      type: 'code',
      timestamp: now - 4 * min,
      firstTimestamp: now - 2 * hour,
      copyCount: 6,
      pinned: true,
      favorited: true,
      workspace: 'VS Code',
      sourceApplication: 'Code.exe',
      tags: ['rust', 'tauri'],
    },
    {
      id: 'demo-2',
      content: '849201',
      type: 'number',
      timestamp: now - 11 * min,
      firstTimestamp: now - 11 * min,
      copyCount: 1,
      pinned: false,
      favorited: false,
      workspace: 'Edge',
      sourceApplication: 'msedge.exe',
    },
    {
      id: 'demo-3',
      content: 'https://github.com/dhadb/ClipMaster-Rust?utm_source=demo&ref=nav',
      type: 'link',
      timestamp: now - 28 * min,
      firstTimestamp: now - 3 * hour,
      copyCount: 4,
      pinned: false,
      favorited: true,
      workspace: 'Edge',
      sourceApplication: 'msedge.exe',
      tags: ['repo'],
    },
    {
      id: 'demo-4',
      content:
        '{"product":"ClipMaster","engine":"Tauri v2","encryption":"AES-256-GCM","vibrancy":"Mica"}',
      type: 'json',
      timestamp: now - 52 * min,
      firstTimestamp: now - 52 * min,
      copyCount: 2,
      pinned: false,
      favorited: false,
      workspace: 'VS Code',
      sourceApplication: 'Code.exe',
      tags: ['config'],
    },
    {
      id: 'demo-5',
      content: '#0078D4',
      type: 'color',
      timestamp: now - 2 * hour,
      firstTimestamp: now - 2 * hour,
      copyCount: 3,
      pinned: false,
      favorited: true,
      workspace: 'Figma',
      sourceApplication: 'Figma.exe',
      tags: ['fluent'],
    },
    {
      id: 'demo-6',
      content: `# Release Checklist\n- Verify Windows 11 Mica backdrop\n- Run typecheck & production bundle\n- Test Alt+1..9 quick paste`,
      type: 'markdown',
      timestamp: now - 5 * hour,
      firstTimestamp: now - 5 * hour,
      copyCount: 1,
      pinned: false,
      favorited: false,
      workspace: 'Obsidian',
      sourceApplication: 'Obsidian.exe',
      tags: ['docs'],
    },
    {
      id: 'demo-7',
      content: 'C:\\Users\\Demo\\Documents\\release-notes.md',
      type: 'file-list',
      files: [
        'C:\\Users\\Demo\\Documents\\release-notes.md',
        'C:\\Users\\Demo\\Downloads\\ClipMaster-Setup.exe',
      ],
      timestamp: now - day - 2 * hour,
      firstTimestamp: now - day - 2 * hour,
      copyCount: 1,
      pinned: false,
      favorited: false,
      workspace: 'Explorer',
      sourceApplication: 'explorer.exe',
    },
    {
      id: 'demo-8',
      content: 'Fluent Design System — Mica, Acrylic & Segoe UI Variable',
      html: '<b>Fluent Design System</b> — Mica, Acrylic &amp; Segoe UI Variable',
      type: 'text',
      timestamp: now - day - 5 * hour,
      firstTimestamp: now - day - 5 * hour,
      copyCount: 2,
      pinned: false,
      favorited: false,
      workspace: 'OneNote',
      sourceApplication: 'ONENOTE.EXE',
    },
    {
      id: 'demo-9',
      content:
        'ClipMaster stores clipboard records locally inside SQLite WAL encrypted with Windows DPAPI and AES-256-GCM. Zero telemetry, zero cloud sync, instant Alt+Shift+V invocation across workspaces.',
      type: 'long-text',
      timestamp: now - 3 * day,
      firstTimestamp: now - 3 * day,
      copyCount: 1,
      pinned: false,
      favorited: false,
      workspace: 'Notion',
      sourceApplication: 'Notion.exe',
    },
    {
      id: 'demo-10',
      content: 'design-review@clipmaster.local',
      type: 'email',
      timestamp: now - 5 * day,
      firstTimestamp: now - 5 * day,
      copyCount: 1,
      pinned: false,
      favorited: false,
      workspace: 'Outlook',
      sourceApplication: 'olk.exe',
    },
  ]

  const store = useClipboardStore.getState()
  store.setSettings({
    ...defaultSettings,
    theme: 'dark',
    savedFilters: [
      {
        id: 'demo-filter-1',
        label: 'Rust & Config',
        query: 'rust',
        filterType: 'code',
        timeFilter: 'all',
        sortMode: 'newest',
      },
      {
        id: 'demo-filter-2',
        label: 'Recent Links',
        query: '',
        filterType: 'link',
        timeFilter: 'week',
        sortMode: 'most-used',
      },
    ],
  })
  store.setHistory(demoHistory)
  store.setPrivacy({
    paused: false,
    pauseUntil: 0,
    pauseMode: null,
    protectedToday: 3,
  })
  store.setStorageHealth({
    encryption: 'encrypted',
    dbPath: 'C:\\Users\\Demo\\AppData\\Roaming\\ClipMaster-Rust\\clipmaster.db',
    dbSizeBytes: 1_482_752,
    imagesCount: 14,
    imagesSizeBytes: 4_812_900,
    recoveredFromBackup: false,
    loadFailed: false,
    trimmedOnSave: 0,
    lastError: null,
  })
  store.setHotkeyStatus({
    hotkey: 'Alt+Shift+V',
    hotkeyActive: true,
    searchHotkey: 'Alt+Shift+F',
    searchHotkeyActive: true,
    clearHotkey: 'Alt+Shift+Delete',
    clearHotkeyActive: true,
    redactHotkey: 'CommandOrControl+Shift+R',
    redactHotkeyActive: true,
    plainPasteHotkey: '',
    plainPasteHotkeyActive: false,
    pauseToggleHotkey: '',
    pauseToggleHotkeyActive: false,
    captureOcrHotkey: '',
    captureOcrHotkeyActive: false,
    isCoexistenceMode: true,
    conflictMessage: null,
  })
}
