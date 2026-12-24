import type { LegacyInspectResult, Settings } from '@/types/clipboard'

/**
 * Whether to prompt the user to import legacy Electron ClipMaster data.
 *
 * The legacy directory is imported read-only, so it keeps existing on disk.
 * The prompt must therefore depend on migration/dismissal state, not just on
 * `found`, otherwise it would keep showing forever after an import.
 */
export function shouldPromptLegacyImport(
  info: LegacyInspectResult | null,
  settings: Pick<Settings, 'legacyBannerDismissed'>,
  dismissedInMemory = false,
): boolean {
  return Boolean(
    info &&
      info.found &&
      info.totalItems > 0 &&
      !info.alreadyMigratedAt &&
      !settings.legacyBannerDismissed &&
      !dismissedInMemory,
  )
}
