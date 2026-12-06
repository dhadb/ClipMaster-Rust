import React, { memo, useMemo } from 'react'
import {
  Clock,
  Star,
  FolderHeart,
  BarChart3,
  Settings2,
  Layers,
  DownloadCloud,
  Sparkles,
} from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'
import type { ActiveTab } from '../types/clipboard'

const WorkspaceRail: React.FC = memo(() => {
  const activeTab = useClipboardStore((s) => s.activeTab)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const history = useClipboardStore((s) => s.history)
  const savedFilters = useClipboardStore((s) => s.settings.savedFilters)
  const workspaceFilter = useClipboardStore((s) => s.workspaceFilter)
  const setWorkspaceFilter = useClipboardStore((s) => s.setWorkspaceFilter)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const { t } = useI18n()

  const favCount = useMemo(() => history.filter((i) => i.favorited).length, [history])

  const workspaces = useMemo(() => {
    const counts = new Map<string, number>()
    for (const item of history) {
      if (item.workspace) {
        counts.set(item.workspace, (counts.get(item.workspace) || 0) + 1)
      }
    }
    return [...counts.entries()].sort((a, b) => b[1] - a[1]).slice(0, 8)
  }, [history])

  const navItems: Array<{ id: ActiveTab; label: string; icon: typeof Clock; badge?: number }> = [
    { id: 'history', label: t('nav.history'), icon: Clock, badge: history.length },
    { id: 'favorites', label: t('nav.favorites'), icon: Star, badge: favCount },
    { id: 'collections', label: t('nav.collections'), icon: FolderHeart, badge: savedFilters.length },
    { id: 'stats', label: t('nav.stats'), icon: BarChart3 },
    { id: 'settings', label: t('nav.settings'), icon: Settings2 },
  ]

  return (
    <aside
      className="w-52 shrink-0 flex flex-col justify-between p-2.5 overflow-y-auto"
      style={{
        background: 'var(--bg-rail)',
        borderRight: '1px solid var(--border-divider)',
      }}
    >
      <div className="space-y-4">
        {/* Main Navigation */}
        <nav className="space-y-0.5">
          {navItems.map(({ id, label, icon: Icon, badge }) => {
            const active = activeTab === id && !workspaceFilter
            return (
              <button
                key={id}
                type="button"
                onClick={() => {
                  setWorkspaceFilter(null)
                  setActiveTab(id)
                }}
                className="w-full flex items-center justify-between px-2.5 py-2 rounded-xl text-[12.5px] font-medium transition-all"
                style={{
                  background: active
                    ? 'color-mix(in srgb, var(--color-primary) 18%, transparent)'
                    : 'transparent',
                  color: active ? 'var(--color-primary-light)' : 'var(--text-secondary)',
                }}
              >
                <span className="flex items-center gap-2.5 truncate">
                  <Icon size={15} strokeWidth={active ? 2.3 : 1.8} />
                  <span className="truncate">{label}</span>
                </span>
                {typeof badge === 'number' && badge > 0 && (
                  <span
                    className="text-[10.5px] px-1.5 py-0.5 rounded-md font-semibold tabular-nums"
                    style={{
                      background: active
                        ? 'color-mix(in srgb, var(--color-primary) 26%, transparent)'
                        : 'color-mix(in srgb, var(--text-tertiary) 14%, transparent)',
                      color: active ? 'var(--color-primary-light)' : 'var(--text-tertiary)',
                    }}
                  >
                    {badge}
                  </span>
                )}
              </button>
            )
          })}
        </nav>

        {/* Auto-discovered Workspaces */}
        {workspaces.length > 0 && (
          <div className="pt-2" style={{ borderTop: '1px solid var(--border-divider)' }}>
            <div className="flex items-center justify-between px-2.5 mb-1.5">
              <span
                className="text-[10.5px] font-semibold uppercase tracking-wider flex items-center gap-1.5"
                style={{ color: 'var(--text-tertiary)' }}
              >
                <Layers size={11} />
                {t('nav.workspaces')}
              </span>
              {workspaceFilter && (
                <button
                  type="button"
                  onClick={() => setWorkspaceFilter(null)}
                  className="text-[10px] hover:underline"
                  style={{ color: 'var(--color-primary-light)' }}
                >
                  {t('search.clear')}
                </button>
              )}
            </div>
            <div className="space-y-0.5">
              {workspaces.map(([ws, count]) => {
                const active = workspaceFilter === ws
                return (
                  <button
                    key={ws}
                    type="button"
                    onClick={() => setWorkspaceFilter(active ? null : ws)}
                    className="w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[12px] transition-all"
                    style={{
                      background: active
                        ? 'color-mix(in srgb, var(--color-primary) 16%, transparent)'
                        : 'transparent',
                      color: active ? 'var(--color-primary-light)' : 'var(--text-secondary)',
                    }}
                  >
                    <span className="flex items-center gap-2 truncate">
                      <span
                        className="w-1.5 h-1.5 rounded-full shrink-0"
                        style={{
                          background: active ? 'var(--color-primary-light)' : 'var(--text-ghost)',
                        }}
                      />
                      <span className="truncate">{ws}</span>
                    </span>
                    <span className="text-[10.5px] tabular-nums" style={{ color: 'var(--text-tertiary)' }}>
                      {count}
                    </span>
                  </button>
                )
              })}
            </div>
          </div>
        )}
      </div>

      {/* Bottom: Legacy Electron Data Migration Card */}
      {legacyInfo?.found && (
        <button
          type="button"
          onClick={() => setLegacyWizardOpen(true)}
          className="mt-3 p-2.5 rounded-xl text-left transition-all group"
          style={{
            background: 'color-mix(in srgb, var(--color-primary) 10%, var(--bg-surface))',
            border: '1px solid color-mix(in srgb, var(--color-primary) 28%, transparent)',
          }}
        >
          <div className="flex items-center gap-1.5 text-[11.5px] font-semibold" style={{ color: 'var(--color-primary-light)' }}>
            {legacyInfo.alreadyMigratedAt ? <Sparkles size={13} /> : <DownloadCloud size={13} />}
            <span>{t('nav.legacyBadge')}</span>
          </div>
          <p className="text-[10.5px] mt-1 leading-snug" style={{ color: 'var(--text-tertiary)' }}>
            {legacyInfo.totalItems} 条记录 · {legacyInfo.imageFilesCount} 张图片（只读导入）
          </p>
        </button>
      )}
    </aside>
  )
})

WorkspaceRail.displayName = 'WorkspaceRail'
export default WorkspaceRail
