import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ClipboardItem } from '@/types/clipboard'

/**
 * Clipboard happy-path smoke flow, mounted as the real React app with the Tauri
 * IPC layer replaced by an in-memory shim (no real IPC, no native window).
 *
 * Covered: app boots against the backend contract and renders history →
 * the global "focus search" hotkey switches the app into quick-paste mode →
 * pressing Enter copies *and* pastes the selected item (invoke payload verified).
 *
 * NOT covered here (see PR notes): the actual native clipboard read/write, Win32
 * hotkey registration, paste injection into other apps, window show/hide,
 * encryption/DPAPI, and the real Rust retention/dedupe algorithms (unit-tested in
 * the Rust suite instead).
 */
const { invokeMock, handlers } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  handlers: new Map<string, (...args: unknown[]) => void>(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}))
vi.mock('@tauri-apps/api/event', () => ({
  listen: (event: string, cb: (...args: unknown[]) => void) => {
    handlers.set(event, cb)
    return Promise.resolve(() => {
      handlers.delete(event)
    })
  },
}))
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({ startDragging: vi.fn(async () => {}) }),
}))
vi.mock('@tauri-apps/plugin-dialog', () => ({
  save: vi.fn(async () => null),
  open: vi.fn(async () => null),
}))

import App from '@/App'
import { useClipboardStore } from '@/store/clipboardStore'

const pristine = useClipboardStore.getState()

let history: ClipboardItem[]
let container: HTMLDivElement
let root: Root

function makeItem(id: string, content: string, timestamp: number): ClipboardItem {
  return {
    id,
    content,
    type: 'text',
    timestamp,
    firstTimestamp: timestamp,
    copyCount: 1,
    pinned: false,
    favorited: false,
  }
}

async function flush() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0))
  })
}

async function waitFor(cond: () => boolean, timeoutMs = 10_000) {
  const start = Date.now()
  while (!cond()) {
    if (Date.now() - start > timeoutMs) throw new Error('waitFor timed out')
    await flush()
  }
}

beforeEach(() => {
  invokeMock.mockReset()
  handlers.clear()
  useClipboardStore.setState(pristine, true)
  ;(window as unknown as { __TAURI_INTERNALS__: unknown }).__TAURI_INTERNALS__ = {}

  const now = Date.now()
  history = [
    makeItem('smoke-1', 'Smoke alpha — launch message', now),
    makeItem('smoke-2', 'Smoke beta — second entry', now - 1000),
  ]

  invokeMock.mockImplementation(async (cmd: string, args: Record<string, unknown>) => {
    switch (cmd) {
      case 'get_history':
        return history
      case 'get_settings':
        return {}
      case 'get_privacy_state':
        return { paused: false, pauseUntil: 0, pauseMode: null, protectedToday: 0 }
      case 'get_storage_health':
        return {
          encryption: 'encrypted',
          dbPath: 'smoke.db',
          dbSizeBytes: 1,
          imagesCount: 0,
          imagesSizeBytes: 0,
          recoveredFromBackup: false,
          loadFailed: false,
          trimmedOnSave: 0,
          lastError: null,
        }
      case 'get_hotkey_status':
        return {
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
        }
      case 'get_app_version':
        return '2.1.2'
      case 'get_active_target':
        return null
      case 'get_paste_queue_state':
        return { active: false, autoAdvance: false, currentIndex: 0, total: 0, entries: [] }
      case 'get_ocr_status':
        return null
      case 'get_app_lock_status':
        return {
          enabled: false,
          locked: false,
          vaultUnlocked: true,
          hasPin: false,
          windowsHelloAvailable: false,
          useWindowsHello: true,
          vaultOnly: false,
          idleMinutes: 0,
          lockOnSessionLock: true,
        }
      case 'get_clipboard_clear_status':
        return { active: false, clearAt: 0, reason: null }
      case 'get_vault_items':
        return []
      case 'inspect_legacy_electron_data':
        return {
          found: false,
          legacyDir: '',
          dataFileExists: false,
          encrypted: false,
          totalItems: 0,
          favoriteItems: 0,
          pinnedItems: 0,
          imageItems: 0,
          imageFilesCount: 0,
          alreadyMigratedAt: null,
          error: null,
        }
      case 'copy_to_clipboard': {
        const id = args.itemId as string
        let updatedItem: ClipboardItem | null = null
        history = history.map((i) => {
          if (i.id === id) {
            updatedItem = { ...i, copyCount: i.copyCount + 1, timestamp: Date.now() }
            return updatedItem
          }
          return i
        })
        return {
          kind: 'upsert',
          upserted: updatedItem ? [updatedItem] : [],
          deletedIds: [],
          totalCount: history.length,
        }
      }
      default:
        return null
    }
  })
})

afterEach(async () => {
  await act(async () => {
    root?.unmount()
  })
  container?.remove()
  delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
})

describe('clipboard smoke flow (mocked Tauri IPC)', () => {
  it('launches, opens the quick panel, then copies and pastes the selected item', async () => {
    container = document.createElement('div')
    document.body.appendChild(container)
    root = createRoot(container)

    // 1. Launch: boot against the mocked backend and render the history list.
    await act(async () => {
      root.render(<App />)
    })
    await waitFor(() => container.textContent?.includes('Smoke alpha') ?? false)
    expect(useClipboardStore.getState().history).toHaveLength(2)

    // 2. Open panel: the global hotkey arrives as the backend's focus-search event.
    await act(async () => {
      handlers.get('focus-search')?.()
      await new Promise((resolve) => setTimeout(resolve, 0))
    })
    expect(useClipboardStore.getState().viewMode).toBe('quick')
    expect(useClipboardStore.getState().activeTab).toBe('history')
    await waitFor(() => useClipboardStore.getState().selectedId === 'smoke-1')

    // 3. Copy → Paste: Enter in quick mode copies the selected item and pastes it.
    await act(async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
      await new Promise((resolve) => setTimeout(resolve, 0))
    })
    await waitFor(() => useClipboardStore.getState().copiedId === 'smoke-1')

    const copyCall = invokeMock.mock.calls.find((c) => c[0] === 'copy_to_clipboard')
    expect(copyCall).toBeTruthy()
    expect(copyCall?.[1]).toMatchObject({ itemId: 'smoke-1' })
    expect((copyCall?.[1] as { options?: Record<string, unknown> }).options).toMatchObject({
      pasteAfterCopy: true,
    })
    expect(useClipboardStore.getState().history.find((i) => i.id === 'smoke-1')?.copyCount).toBe(2)
  })
})
