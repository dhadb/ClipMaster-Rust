import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

/**
 * The store is a thin client over the Rust backend: max-history pruning,
 * auto-delete-by-age, verification-code TTL and de-duplication all happen in
 * `src-tauri/src/core/{state,classifier}.rs` and are unit-tested there. What the
 * frontend owns is (a) the pure view logic in `filterHistory` and (b) faithfully
 * adopting whatever history the backend hands back. These tests cover both,
 * with the Tauri IPC layer mocked (no real IPC).
 */
const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }))
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({ startDragging: vi.fn(async () => {}) }),
}))
vi.mock('@tauri-apps/plugin-dialog', () => ({
  save: vi.fn(async () => null),
  open: vi.fn(async () => null),
}))

import { filterHistory, useClipboardStore } from './clipboardStore'
import { createClipboardSearchIndex } from '../utils/search'
import type { ClipboardItem } from '../types/clipboard'

const DAY_MS = 24 * 60 * 60 * 1000

function makeItem(over: Partial<ClipboardItem> & { id: string; content: string }): ClipboardItem {
  const ts = over.timestamp ?? Date.now()
  return {
    type: 'text',
    timestamp: ts,
    firstTimestamp: ts,
    copyCount: 1,
    pinned: false,
    favorited: false,
    ...over,
  }
}

// Captured before any test mutates the singleton store, so we can restore a
// pristine state between tests.
const pristine = useClipboardStore.getState()

function setTauriRuntime(on: boolean) {
  const w = window as unknown as { __TAURI_INTERNALS__?: unknown }
  if (on) w.__TAURI_INTERNALS__ = {}
  else delete w.__TAURI_INTERNALS__
}

beforeEach(() => {
  invokeMock.mockReset()
  useClipboardStore.setState(pristine, true)
  setTauriRuntime(true)
})

afterEach(() => {
  setTauriRuntime(false)
})

describe('filterHistory (frontend view logic)', () => {
  const now = Date.now()
  const items: ClipboardItem[] = [
    makeItem({ id: 'p', content: 'pinned note', timestamp: now - 5000, pinned: true }),
    makeItem({
      id: 'f',
      content: 'favorite link',
      type: 'link',
      timestamp: now - 100,
      favorited: true,
      workspace: 'Chrome',
    }),
    makeItem({
      id: 'n1',
      content: 'git push origin main',
      type: 'code',
      timestamp: now - 3000,
      copyCount: 5,
      workspace: 'VS Code',
    }),
    makeItem({ id: 'n2', content: 'second plain', timestamp: now - 1000, copyCount: 1 }),
    makeItem({ id: 'old', content: 'ancient note', timestamp: now - 10 * DAY_MS, copyCount: 3 }),
  ]
  const ids = (out: ClipboardItem[]) => out.map((i) => i.id)

  it('sorts pinned first, then favorited, then newest-first', () => {
    expect(ids(filterHistory(items, 'history', '', null, null, 'newest', 'all'))).toEqual([
      'p',
      'f',
      'n2',
      'n1',
      'old',
    ])
  })

  it('honours oldest and most-used sort modes within each bucket', () => {
    expect(ids(filterHistory(items, 'history', '', null, null, 'oldest', 'all'))).toEqual([
      'p',
      'f',
      'old',
      'n1',
      'n2',
    ])
    expect(ids(filterHistory(items, 'history', '', null, null, 'most-used', 'all'))).toEqual([
      'p',
      'f',
      'n1',
      'old',
      'n2',
    ])
  })

  it('filters by favorites tab, content type and workspace', () => {
    expect(ids(filterHistory(items, 'favorites', '', null, null, 'newest', 'all'))).toEqual(['f'])
    expect(ids(filterHistory(items, 'history', '', 'code', null, 'newest', 'all'))).toEqual(['n1'])
    expect(ids(filterHistory(items, 'history', '', null, 'Chrome', 'newest', 'all'))).toEqual(['f'])
  })

  it('applies the 7-day time filter', () => {
    const out = ids(filterHistory(items, 'history', '', null, null, 'newest', 'week'))
    expect(out).toContain('n1')
    expect(out).toContain('n2')
    expect(out).not.toContain('old')
  })

  it('filters by a search index query', () => {
    const index = createClipboardSearchIndex(items)
    expect(ids(filterHistory(items, 'history', 'git', null, null, 'newest', 'all', index))).toEqual(
      ['n1'],
    )
  })
})

describe('setHistory reconciles selection state', () => {
  it('drops selected/stacked ids that no longer exist', () => {
    useClipboardStore.setState({ selectedIds: ['ghost'], stackIds: ['b', 'gone'] })
    useClipboardStore.getState().setHistory([makeItem({ id: 'b', content: 'still here' })])
    const state = useClipboardStore.getState()
    expect(state.selectedIds).toEqual([])
    expect(state.stackIds).toEqual(['b'])
  })
})

describe('store adopts backend retention & dedupe results (mocked IPC)', () => {
  it('copyItem applies incremental HistoryDelta (retention prune reflected)', async () => {
    useClipboardStore
      .getState()
      .setHistory([
        makeItem({ id: 'a', content: 'first entry' }),
        makeItem({ id: 'b', content: 'second entry' }),
      ])
    const updatedB = makeItem({
      id: 'b',
      content: 'second entry',
      copyCount: 2,
      timestamp: Date.now() + 10,
    })
    invokeMock.mockResolvedValueOnce({
      kind: 'upsert',
      upserted: [updatedB],
      deletedIds: ['a'],
      totalCount: 1,
    })

    const ok = await useClipboardStore.getState().copyItem('b', { pasteAfterCopy: true })

    expect(ok).toBe(true)
    expect(invokeMock).toHaveBeenCalledWith('copy_to_clipboard', {
      itemId: 'b',
      rawText: null,
      options: { pasteAfterCopy: true },
    })
    expect(useClipboardStore.getState().history.map((i) => i.id)).toEqual(['b'])
    expect(useClipboardStore.getState().copiedId).toBe('b')
  })

  it('addItem reflects a backend dedupe via HistoryDelta', async () => {
    useClipboardStore.getState().setHistory([makeItem({ id: 'x', content: 'dup content' })])
    invokeMock.mockResolvedValueOnce({
      delta: {
        kind: 'upsert',
        upserted: [makeItem({ id: 'x', content: 'dup content', copyCount: 2 })],
        deletedIds: [],
        totalCount: 1,
      },
      itemId: 'x',
      created: false,
    })

    const res = await useClipboardStore
      .getState()
      .addItem({ content: 'dup content', tags: ['  #tag '] })

    expect(res).toEqual({ itemId: 'x', created: false })
    expect(invokeMock).toHaveBeenCalledWith(
      'create_item',
      expect.objectContaining({
        draft: expect.objectContaining({ content: 'dup content', tags: ['tag'] }),
      }),
    )
    expect(useClipboardStore.getState().history).toHaveLength(1)
    expect(useClipboardStore.getState().selectedId).toBe('x')
    expect(useClipboardStore.getState().activeTab).toBe('history')
  })

  it('deleteItems applies remove delta and reports the count', async () => {
    const keep = makeItem({ id: 'keep', content: 'keep me' })
    const doomed = makeItem({ id: 'gone', content: 'delete me' })
    useClipboardStore.getState().setHistory([keep, doomed])
    invokeMock.mockResolvedValueOnce({
      delta: { kind: 'remove', upserted: [], deletedIds: ['gone'], totalCount: 1 },
      deleted: [doomed],
    })

    const count = await useClipboardStore.getState().deleteItems(['gone'])

    expect(count).toBe(1)
    expect(invokeMock).toHaveBeenCalledWith('delete_items', { ids: ['gone'] })
    expect(useClipboardStore.getState().lastDeleted.map((i) => i.id)).toEqual(['gone'])
    expect(useClipboardStore.getState().history.map((i) => i.id)).toEqual(['keep'])
  })

  it('ensureItemDetail fetches full truncated item and invalidates on delta upsert/reset', async () => {
    const summary = makeItem({
      id: 'long-1',
      content: 'truncated prefix',
      contentTruncated: true,
      contentLength: 5000,
      timestamp: 1000,
      copyCount: 1,
    })
    const full = { ...summary, content: 'full untruncated body', contentTruncated: false }
    useClipboardStore.getState().setHistory([summary])
    invokeMock.mockResolvedValueOnce(full)

    const first = await useClipboardStore.getState().ensureItemDetail('long-1')
    expect(first?.content).toBe('full untruncated body')
    expect(invokeMock).toHaveBeenCalledTimes(1)

    // Subsequent call hits cache.
    const cached = await useClipboardStore.getState().ensureItemDetail('long-1')
    expect(cached?.content).toBe('full untruncated body')
    expect(invokeMock).toHaveBeenCalledTimes(1)

    // Delta upsert invalidates cached detail.
    useClipboardStore.getState().applyHistoryDelta({
      kind: 'upsert',
      upserted: [{ ...summary, timestamp: 2000, copyCount: 2 }],
      deletedIds: [],
      totalCount: 1,
    })
    expect(useClipboardStore.getState().itemDetails['long-1']).toBeUndefined()
  })
})

describe('graceful degradation outside the Tauri runtime', () => {
  it('copyItem is a no-op returning false without invoking IPC', async () => {
    setTauriRuntime(false)
    const ok = await useClipboardStore.getState().copyItem('anything')
    expect(ok).toBe(false)
    expect(invokeMock).not.toHaveBeenCalled()
  })

  it('updateSettings applies the patch optimistically without IPC', async () => {
    setTauriRuntime(false)
    const applied = await useClipboardStore.getState().updateSettings({ fontSize: 18 })
    expect(applied.fontSize).toBe(18)
    expect(invokeMock).not.toHaveBeenCalled()
  })
})

describe('vault search and vault-only lock cleanup', () => {
  it('filters vault items by keyword and tag when activeTab is vault', async () => {
    setTauriRuntime(true)
    const v1 = makeItem({
      id: 'v1',
      content: 'ssh root@prod-db',
      tags: ['ops', 'secret'],
      vault: true,
    })
    const v2 = makeItem({
      id: 'v2',
      content: 'recovery backup codes',
      tags: ['auth'],
      vault: true,
    })
    invokeMock.mockResolvedValueOnce([v1, v2])

    useClipboardStore.setState({ activeTab: 'vault', searchQuery: '' })
    await useClipboardStore.getState().loadVaultItems()
    expect(useClipboardStore.getState().filteredHistory.map((i) => i.id)).toEqual(['v1', 'v2'])

    useClipboardStore.getState().setSearchQuery('prod-db')
    expect(useClipboardStore.getState().filteredHistory.map((i) => i.id)).toEqual(['v1'])

    useClipboardStore.getState().setSearchQuery('#auth')
    expect(useClipboardStore.getState().filteredHistory.map((i) => i.id)).toEqual(['v2'])
  })

  it('clears modals, itemDetails, lastDeleted, and vaultItems on vault-only lock', () => {
    const v1 = makeItem({ id: 'v1', content: 'top secret', vault: true })
    useClipboardStore.setState({
      activeTab: 'vault',
      vaultItems: [v1],
      filteredHistory: [v1],
      itemDetails: { v1 },
      lastDeleted: [v1],
      qrModalText: 'top secret',
      diffItemIds: ['v1', 'v2'],
      quickLookId: 'v1',
      smartActionItemId: 'v1',
      redactorModalItemId: 'v1',
      imageRedactorItemId: 'v1',
      pendingTemplatePrompt: { itemId: 'v1' },
      selectedIds: ['v1'],
      selectionMode: true,
    })

    useClipboardStore.getState().setAppLockStatus({
      enabled: true,
      locked: false,
      vaultUnlocked: false,
      hasPin: true,
      windowsHelloAvailable: false,
      useWindowsHello: false,
      vaultOnly: true,
      idleMinutes: 0,
      lockOnSessionLock: true,
    })

    const st = useClipboardStore.getState()
    expect(st.vaultItems).toEqual([])
    expect(st.filteredHistory).toEqual([])
    expect(st.itemDetails).toEqual({})
    expect(st.lastDeleted).toEqual([])
    expect(st.qrModalText).toBeNull()
    expect(st.diffItemIds).toBeNull()
    expect(st.quickLookId).toBeNull()
    expect(st.smartActionItemId).toBeNull()
    expect(st.redactorModalItemId).toBeNull()
    expect(st.imageRedactorItemId).toBeNull()
    expect(st.pendingTemplatePrompt).toBeNull()
    expect(st.selectedIds).toEqual([])
    expect(st.selectionMode).toBe(false)
  })
})
