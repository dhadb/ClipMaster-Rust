import { describe, expect, it } from 'vitest'
import { shouldPromptLegacyImport } from './legacy'
import type { LegacyInspectResult } from '@/types/clipboard'

const base: LegacyInspectResult = {
  found: true,
  legacyDir: 'C:/Users/x/AppData/Roaming/ClipMaster',
  dataFileExists: true,
  encrypted: true,
  totalItems: 531,
  favoriteItems: 3,
  pinnedItems: 1,
  imageItems: 119,
  imageFilesCount: 119,
  alreadyMigratedAt: null,
  error: null,
}

describe('shouldPromptLegacyImport', () => {
  it('shows when legacy data exists and was not imported or dismissed', () => {
    expect(shouldPromptLegacyImport(base, { legacyBannerDismissed: false })).toBe(true)
  })

  it('hides after the data was already imported', () => {
    expect(
      shouldPromptLegacyImport(
        { ...base, alreadyMigratedAt: 1700000000000 },
        { legacyBannerDismissed: false },
      ),
    ).toBe(false)
  })

  it('hides when dismissed in memory or persisted', () => {
    expect(shouldPromptLegacyImport(base, { legacyBannerDismissed: false }, true)).toBe(false)
    expect(shouldPromptLegacyImport(base, { legacyBannerDismissed: true })).toBe(false)
  })

  it('hides when nothing is found or there are no items', () => {
    expect(shouldPromptLegacyImport(null, { legacyBannerDismissed: false })).toBe(false)
    expect(
      shouldPromptLegacyImport({ ...base, found: false }, { legacyBannerDismissed: false }),
    ).toBe(false)
    expect(
      shouldPromptLegacyImport({ ...base, totalItems: 0 }, { legacyBannerDismissed: false }),
    ).toBe(false)
  })
})
