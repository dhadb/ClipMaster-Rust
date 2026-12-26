import React, { memo, useMemo } from 'react'
import { motion } from 'framer-motion'
import {
  BarChart3,
  Clock,
  DownloadCloud,
  FolderHeart,
  Layers,
  Lock,
  Settings2,
  Star,
} from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { shouldPromptLegacyImport } from '@/lib/legacy'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
import type { ActiveTab } from '@/types/clipboard'
import { cn } from '@/lib/cn'
import { Separator } from '@/components/ui/separator'
import { ActionTooltip } from '@/components/ui/tooltip'

interface WorkspaceRailProps {
  collapsed?: boolean
}

const WORKSPACE_DOTS = [
  '#818cf8',
  '#38bdf8',
  '#34d399',
  '#f472b6',
  '#fbbf24',
  '#fb923c',
  '#a78bfa',
  '#2dd4bf',
]

const WorkspaceRail: React.FC<WorkspaceRailProps> = memo(({ collapsed = false }) => {
  const activeTab = useClipboardStore((s) => s.activeTab)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const history = useClipboardStore((s) => s.history)
  const vaultItems = useClipboardStore((s) => s.vaultItems)
  const appLockStatus = useClipboardStore((s) => s.appLockStatus)
  const lockAppNow = useClipboardStore((s) => s.lockAppNow)
  const notify = useClipboardStore((s) => s.notify)
  const savedFilters = useClipboardStore((s) => s.settings.savedFilters)
  const workspaceFilter = useClipboardStore((s) => s.workspaceFilter)
  const setWorkspaceFilter = useClipboardStore((s) => s.setWorkspaceFilter)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const legacyDismissed = useClipboardStore((s) => s.legacyBannerDismissed)
  const legacyPersistedDismissed = useClipboardStore((s) => s.settings.legacyBannerDismissed)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const showLegacyPrompt = shouldPromptLegacyImport(
    legacyInfo,
    { legacyBannerDismissed: legacyPersistedDismissed },
    legacyDismissed,
  )
  const { t } = useI18n()
  const tx = useTx()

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

  const primaryNav: Array<{ id: ActiveTab; label: string; icon: typeof Clock; badge?: number }> = [
    { id: 'history', label: t('nav.history'), icon: Clock, badge: history.length },
    { id: 'favorites', label: t('nav.favorites'), icon: Star, badge: favCount },
    {
      id: 'vault',
      label:
        appLockStatus?.enabled && !appLockStatus.vaultUnlocked
          ? tx('保险箱（已锁）', 'Vault (Locked)')
          : tx('保险箱', 'Vault'),
      icon: Lock,
      badge: vaultItems.length || undefined,
    },
    {
      id: 'collections',
      label: t('nav.collections'),
      icon: FolderHeart,
      badge: savedFilters.length,
    },
    { id: 'stats', label: t('nav.stats'), icon: BarChart3 },
  ]

  const settingsActive = activeTab === 'settings' && !workspaceFilter

  return (
    <aside
      className={cn(
        'app-sidebar bg-sidebar border-r border-border shrink-0 flex flex-col justify-between py-2.5 px-2 overflow-y-auto overflow-x-hidden transition-[width] duration-150',
        collapsed ? 'w-[52px]' : 'w-[216px]',
      )}
    >
      <div className="space-y-4">
        <nav className="space-y-0.5">
          {primaryNav.map(({ id, label, icon: Icon, badge }) => {
            const active = activeTab === id && !workspaceFilter
            const btn = (
              <button
                key={id}
                type="button"
                onClick={() => {
                  setWorkspaceFilter(null)
                  setActiveTab(id)
                }}
                className={cn(
                  'relative flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-[12.5px] font-medium transition-colors',
                  collapsed && 'justify-center px-0',
                  active
                    ? 'text-foreground'
                    : 'text-muted-foreground hover:bg-foreground/[0.04] hover:text-foreground',
                )}
              >
                {active && (
                  <motion.span
                    layoutId="rail-active-pill"
                    transition={{ type: 'spring', stiffness: 520, damping: 38 }}
                    className="absolute inset-0 rounded-md bg-foreground/[0.075] border border-border-strong/40"
                  />
                )}
                <Icon
                  className={cn('relative z-10 h-4 w-4 shrink-0', active && 'text-primary')}
                  strokeWidth={1.7}
                />
                {!collapsed && (
                  <>
                    <span className="relative z-10 flex-1 truncate text-left">{label}</span>
                    {typeof badge === 'number' && badge > 0 && (
                      <span className="relative z-10 text-[11px] font-medium tabular-nums text-muted-foreground">
                        {badge}
                      </span>
                    )}
                  </>
                )}
              </button>
            )
            return collapsed ? (
              <ActionTooltip key={id} label={label} side="right">
                {btn}
              </ActionTooltip>
            ) : (
              btn
            )
          })}
        </nav>

        {/* Auto-discovered Workspaces */}
        {!collapsed && workspaces.length > 0 && (
          <div className="space-y-1.5">
            <Separator className="mx-1" />
            <div className="flex items-center justify-between px-2.5 pt-2">
              <span className="flex items-center gap-1.5 text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground/80">
                <Layers className="h-3 w-3" strokeWidth={1.7} />
                <span>{t('nav.workspaces')}</span>
              </span>
              {workspaceFilter && (
                <button
                  type="button"
                  onClick={() => setWorkspaceFilter(null)}
                  className="text-[11px] font-medium text-primary hover:underline"
                >
                  {t('search.clear')}
                </button>
              )}
            </div>

            <div className="space-y-0.5">
              {workspaces.map(([ws, count], idx) => {
                const active = workspaceFilter === ws
                return (
                  <button
                    key={ws}
                    type="button"
                    onClick={() => setWorkspaceFilter(active ? null : ws)}
                    className={cn(
                      'relative flex h-7 w-full items-center gap-2 rounded-md px-2.5 text-[12px] transition-colors',
                      active
                        ? 'bg-primary/12 text-foreground font-medium'
                        : 'text-muted-foreground hover:bg-foreground/[0.04] hover:text-foreground',
                    )}
                  >
                    <span
                      className="h-1.5 w-1.5 rounded-full shrink-0"
                      style={{ background: WORKSPACE_DOTS[idx % WORKSPACE_DOTS.length] }}
                    />
                    <span className="flex-1 truncate text-left">{ws}</span>
                    <span className="text-[11px] tabular-nums text-muted-foreground/80">
                      {count}
                    </span>
                  </button>
                )
              })}
            </div>
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="space-y-2 pt-2">
        {!collapsed && showLegacyPrompt && legacyInfo && (
          <button
            type="button"
            onClick={() => setLegacyWizardOpen(true)}
            className="w-full rounded-lg border border-primary/25 bg-primary/[0.07] p-2.5 text-left transition-colors hover:bg-primary/[0.12]"
          >
            <div className="flex items-center gap-1.5 text-[11.5px] font-semibold text-primary">
              <DownloadCloud className="h-3.5 w-3.5 shrink-0" />
              <span className="truncate">{t('nav.legacyBadge')}</span>
            </div>
            <div className="mt-0.5 text-[11px] text-muted-foreground truncate tabular-nums">
              {legacyInfo.totalItems} · {legacyInfo.imageFilesCount} img
            </div>
          </button>
        )}

        <Separator />

        {appLockStatus?.enabled &&
          (appLockStatus.vaultUnlocked || (!appLockStatus.vaultOnly && !appLockStatus.locked)) && (
            <button
              type="button"
              onClick={() => void lockAppNow().catch((err) => notify(String(err), 'danger'))}
              className={cn(
                'flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-[12.5px] font-medium text-warning transition-colors hover:bg-warning/10',
                collapsed && 'justify-center px-0',
              )}
            >
              <Lock className="h-4 w-4 shrink-0" strokeWidth={1.7} />
              {!collapsed && (
                <span className="flex-1 truncate text-left">{tx('立即锁定', 'Lock now')}</span>
              )}
            </button>
          )}

        {(() => {
          const settingsBtn = (
            <button
              type="button"
              onClick={() => {
                setWorkspaceFilter(null)
                setActiveTab('settings')
              }}
              className={cn(
                'relative flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-[12.5px] font-medium transition-colors',
                collapsed && 'justify-center px-0',
                settingsActive
                  ? 'text-foreground'
                  : 'text-muted-foreground hover:bg-foreground/[0.04] hover:text-foreground',
              )}
            >
              {settingsActive && (
                <motion.span
                  layoutId="rail-active-pill"
                  transition={{ type: 'spring', stiffness: 520, damping: 38 }}
                  className="absolute inset-0 rounded-md bg-foreground/[0.075] border border-border-strong/40"
                />
              )}
              <Settings2
                className={cn('relative z-10 h-4 w-4 shrink-0', settingsActive && 'text-primary')}
                strokeWidth={1.7}
              />
              {!collapsed && (
                <span className="relative z-10 flex-1 truncate text-left">{t('nav.settings')}</span>
              )}
            </button>
          )
          return collapsed ? (
            <ActionTooltip label={t('nav.settings')} side="right">
              {settingsBtn}
            </ActionTooltip>
          ) : (
            settingsBtn
          )
        })()}
      </div>
    </aside>
  )
})

WorkspaceRail.displayName = 'WorkspaceRail'
export default WorkspaceRail
