import React, { memo } from 'react'
import { motion } from 'framer-motion'
import {
  CheckSquare,
  DownloadCloud,
  LayoutGrid,
  Minus,
  PanelLeft,
  Pin,
  Pipette,
  Plus,
  ScanLine,
  Settings,
  ShieldAlert,
  Smartphone,
  Square,
  X,
  Zap,
} from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { shouldPromptLegacyImport } from '@/lib/legacy'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
import { cn } from '@/lib/cn'
import { Button } from '@/components/ui/button'
import { ActionTooltip } from '@/components/ui/tooltip'

interface TitleBarProps {
  navCollapsed?: boolean
  onToggleNav?: () => void
}

const TitleBar: React.FC<TitleBarProps> = memo(({ navCollapsed, onToggleNav }) => {
  const viewMode = useClipboardStore((s) => s.viewMode)
  const activeTab = useClipboardStore((s) => s.activeTab)
  const setViewMode = useClipboardStore((s) => s.setViewMode)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const setQuickAddOpen = useClipboardStore((s) => s.setQuickAddOpen)
  const openLanTransfer = useClipboardStore((s) => s.openLanTransfer)
  const privacy = useClipboardStore((s) => s.privacy)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const legacyDismissed = useClipboardStore((s) => s.legacyBannerDismissed)
  const legacyPersistedDismissed = useClipboardStore((s) => s.settings.legacyBannerDismissed)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const selectionMode = useClipboardStore((s) => s.selectionMode)
  const setSelectionMode = useClipboardStore((s) => s.setSelectionMode)
  const activeTarget = useClipboardStore((s) => s.activeTarget)
  const hotkeyStatus = useClipboardStore((s) => s.hotkeyStatus)
  const { t } = useI18n()
  const tx = useTx()

  const isQuick = viewMode === 'quick'
  const isListTab = activeTab === 'history' || activeTab === 'favorites' || activeTab === 'vault'
  const showLegacyDot = shouldPromptLegacyImport(
    legacyInfo,
    { legacyBannerDismissed: legacyPersistedDismissed },
    legacyDismissed,
  )

  const onDragStart = (e: React.MouseEvent) => {
    if (e.buttons !== 1) return
    const target = e.target as HTMLElement
    if (target.closest('button, input, a')) return
    if (isTauriRuntime()) {
      void clipmasterAPI.startDragging()
    }
  }

  const switchMode = (next: 'quick' | 'library') => {
    setViewMode(next)
    if (
      next === 'quick' &&
      (activeTab === 'settings' || activeTab === 'stats' || activeTab === 'collections')
    ) {
      setActiveTab('history')
    }
    if (isTauriRuntime()) {
      void clipmasterAPI.setWindowMode(next)
    }
  }

  const toggleSettings = () => {
    if (activeTab === 'settings') {
      setActiveTab('history')
    } else {
      setActiveTab('settings')
      if (isQuick) {
        setViewMode('library')
        if (isTauriRuntime()) void clipmasterAPI.setWindowMode('library')
      }
    }
  }

  return (
    <header
      onMouseDown={onDragStart}
      onDoubleClick={() => !isQuick && isTauriRuntime() && void clipmasterAPI.toggleMaximize()}
      className={cn(
        'h-10 flex items-center justify-between gap-2 pl-2.5 shrink-0 select-none border-b border-border',
        isQuick ? 'bg-background' : 'bg-sidebar app-sidebar',
      )}
    >
      {/* Left: Nav Toggle + Brand + Paused Pill */}
      <div className="flex items-center gap-1.5 min-w-0">
        {!isQuick && onToggleNav && (
          <ActionTooltip
            label={
              navCollapsed ? tx('展开侧栏', 'Expand sidebar') : tx('收起侧栏', 'Collapse sidebar')
            }
            side="bottom"
          >
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={onToggleNav}
              aria-label={
                navCollapsed ? tx('展开侧栏', 'Expand sidebar') : tx('收起侧栏', 'Collapse sidebar')
              }
            >
              <PanelLeft className="h-4 w-4" strokeWidth={1.6} />
            </Button>
          </ActionTooltip>
        )}

        <button
          type="button"
          onClick={() => setActiveTab('history')}
          className="flex items-center gap-2 rounded-md px-1.5 py-1 transition-colors hover:bg-foreground/[0.05] min-w-0"
        >
          <img
            src="/icon.png"
            alt="ClipMaster"
            draggable={false}
            className="h-[18px] w-[18px] rounded-[4px] shrink-0"
          />
          <span className="text-[12.5px] font-semibold tracking-tight text-foreground whitespace-nowrap">
            ClipMaster
          </span>
        </button>

        {privacy.paused && (
          <span className="inline-flex items-center gap-1.5 rounded-full bg-warning/15 px-2 py-0.5 text-[11px] font-medium text-warning shrink-0">
            <span className="h-1.5 w-1.5 rounded-full bg-warning" />
            <span>{t('app.paused')}</span>
          </span>
        )}

        {activeTarget?.isElevated && (
          <ActionTooltip
            label={tx(
              `目标「${activeTarget.workspace}」以管理员权限运行，普通权限无法自动 Ctrl+V`,
              `Target "${activeTarget.workspace}" runs elevated — manual Ctrl+V may be needed`,
            )}
            side="bottom"
          >
            <span className="inline-flex items-center gap-1 rounded-full bg-destructive/15 px-2 py-0.5 text-[10.5px] font-medium text-destructive shrink-0">
              <ShieldAlert className="h-3 w-3" />
              <span>{tx('管理员', 'Admin')}</span>
            </span>
          </ActionTooltip>
        )}
      </div>

      {/* Center: Framer Motion Segmented Switcher (Library mode) */}
      {!isQuick && (
        <div className="flex items-center rounded-lg border border-border bg-foreground/[0.03] p-0.5 shrink-0">
          {(
            [
              {
                id: 'quick' as const,
                label: t('mode.quick'),
                tip: t('mode.switchToQuick'),
                Icon: Zap,
              },
              {
                id: 'library' as const,
                label: t('mode.library'),
                tip: t('mode.switchToLibrary'),
                Icon: LayoutGrid,
              },
            ] as const
          ).map(({ id, label, tip, Icon }) => {
            const active = viewMode === id
            return (
              <button
                key={id}
                type="button"
                onClick={() => switchMode(id)}
                title={tip}
                className={cn(
                  'relative flex h-6 items-center gap-1.5 rounded-md px-2.5 text-[11.5px] font-medium transition-colors',
                  active ? 'text-foreground' : 'text-muted-foreground hover:text-foreground',
                )}
              >
                {active && (
                  <motion.span
                    layoutId="view-mode-pill"
                    transition={{ type: 'spring', stiffness: 520, damping: 38 }}
                    className="absolute inset-0 rounded-md bg-elevated shadow-sm border border-border-strong/50"
                  />
                )}
                <Icon className="relative z-10 h-3 w-3" strokeWidth={1.75} />
                <span className="relative z-10">{label}</span>
              </button>
            )
          })}
        </div>
      )}

      {/* Right: Actions + Native Caption Controls */}
      <div className="flex items-center h-full shrink-0">
        <div className="flex items-center gap-1 pr-2">
          {isQuick && (
            <Button
              type="button"
              variant="secondary"
              size="xs"
              onClick={() => switchMode('library')}
              title={t('mode.switchToLibrary')}
            >
              <LayoutGrid className="h-3 w-3" strokeWidth={1.75} />
              <span>{t('mode.library')}</span>
            </Button>
          )}

          {showLegacyDot && (
            <Button
              type="button"
              variant="outline"
              size={isQuick ? 'icon-xs' : 'xs'}
              onClick={() => setLegacyWizardOpen(true)}
              className="border-primary/30 text-primary hover:bg-primary/10"
              title={t('legacy.openWizard')}
            >
              <DownloadCloud className="h-3.5 w-3.5" strokeWidth={1.75} />
              {!isQuick && <span>{t('legacy.openWizard')}</span>}
            </Button>
          )}

          {!isQuick && isListTab && (
            <ActionTooltip label={t('bulk.selectAll')} side="bottom">
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                onClick={() => setSelectionMode(!selectionMode)}
                className={
                  selectionMode ? 'bg-primary/15 text-primary hover:bg-primary/20' : undefined
                }
                aria-label={t('bulk.selectAll')}
              >
                <CheckSquare className="h-3.5 w-3.5" strokeWidth={1.75} />
              </Button>
            </ActionTooltip>
          )}

          <ActionTooltip label={tx('截屏取字 (OCR)', 'Capture OCR')} side="bottom">
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={() => isTauriRuntime() && void clipmasterAPI.startScreenCapture('ocr')}
              aria-label={tx('截屏取字 (OCR)', 'Capture OCR')}
            >
              <ScanLine className="h-3.5 w-3.5" strokeWidth={1.75} />
            </Button>
          </ActionTooltip>

          <ActionTooltip label={tx('截屏贴图', 'Capture Pin')} side="bottom">
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={() => isTauriRuntime() && void clipmasterAPI.startScreenCapture('pin')}
              aria-label={tx('截屏贴图', 'Capture Pin')}
            >
              <Pin className="h-3.5 w-3.5" strokeWidth={1.75} />
            </Button>
          </ActionTooltip>

          <ActionTooltip label={tx('屏幕吸管取色', 'Color Eyedropper')} side="bottom">
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={() =>
                isTauriRuntime() && void clipmasterAPI.startScreenCapture('eyedropper')
              }
              aria-label={tx('屏幕吸管取色', 'Color Eyedropper')}
            >
              <Pipette className="h-3.5 w-3.5" strokeWidth={1.75} />
            </Button>
          </ActionTooltip>

          <ActionTooltip label={tx('手机扫码局域网快传', 'LAN Transfer (QR)')} side="bottom">
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={() => openLanTransfer(null)}
              aria-label={tx('手机扫码局域网快传', 'LAN Transfer (QR)')}
            >
              <Smartphone className="h-3.5 w-3.5" strokeWidth={1.75} />
            </Button>
          </ActionTooltip>

          <ActionTooltip label={t('search.addSnippet')} shortcut="Ctrl+N" side="bottom">
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={() => setQuickAddOpen(true)}
              aria-label={t('search.addSnippet')}
            >
              <Plus className="h-4 w-4" strokeWidth={1.75} />
            </Button>
          </ActionTooltip>

          <ActionTooltip label={t('nav.settings')} side="bottom">
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={toggleSettings}
              className={cn(
                'relative',
                activeTab === 'settings' && 'bg-primary/15 text-primary hover:bg-primary/20',
              )}
              aria-label={t('nav.settings')}
            >
              <Settings className="h-3.5 w-3.5" strokeWidth={1.75} />
              {hotkeyStatus?.conflictMessage && (
                <span className="absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full bg-warning" />
              )}
            </Button>
          </ActionTooltip>
        </div>

        <div className="flex h-full items-stretch border-l border-border/60">
          <button
            type="button"
            onClick={() => isTauriRuntime() && void clipmasterAPI.minimizeWindow()}
            className="flex w-10 items-center justify-center text-muted-foreground transition-colors hover:bg-foreground/[0.06] hover:text-foreground"
            title={tx('最小化', 'Minimize')}
            aria-label={tx('最小化', 'Minimize')}
          >
            <Minus className="h-3.5 w-3.5" strokeWidth={1.6} />
          </button>
          {!isQuick && (
            <button
              type="button"
              onClick={() => isTauriRuntime() && void clipmasterAPI.toggleMaximize()}
              className="flex w-10 items-center justify-center text-muted-foreground transition-colors hover:bg-foreground/[0.06] hover:text-foreground"
              title={tx('最大化', 'Maximize')}
              aria-label={tx('最大化', 'Maximize')}
            >
              <Square className="h-3 w-3" strokeWidth={1.6} />
            </button>
          )}
          <button
            type="button"
            onClick={() => isTauriRuntime() && void clipmasterAPI.closeWindow()}
            className="flex w-10 items-center justify-center text-muted-foreground transition-colors hover:bg-destructive hover:text-destructive-foreground"
            title={tx('收起到托盘', 'Hide to tray')}
            aria-label={tx('收起到托盘', 'Hide to tray')}
          >
            <X className="h-3.5 w-3.5" strokeWidth={1.6} />
          </button>
        </div>
      </div>
    </header>
  )
})

TitleBar.displayName = 'TitleBar'
export default TitleBar
