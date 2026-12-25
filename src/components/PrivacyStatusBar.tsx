import React, { memo, useEffect, useState } from 'react'
import { ChevronUp, Flame, Keyboard, Pause, Play, Shield, ShieldAlert } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
import { cn } from '@/lib/cn'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'

const PrivacyStatusBar: React.FC = memo(() => {
  const privacy = useClipboardStore((s) => s.privacy)
  const clipboardClearStatus = useClipboardStore((s) => s.clipboardClearStatus)
  const clearSystemClipboardNow = useClipboardStore((s) => s.clearSystemClipboardNow)
  const historyLen = useClipboardStore((s) => s.history.length)
  const hotkeyStatus = useClipboardStore((s) => s.hotkeyStatus)
  const settingsHotkey = useClipboardStore((s) => s.settings.hotkey)
  const pauseMonitoring = useClipboardStore((s) => s.pauseMonitoring)
  const resumeMonitoring = useClipboardStore((s) => s.resumeMonitoring)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const setViewMode = useClipboardStore((s) => s.setViewMode)
  const { t } = useI18n()
  const tx = useTx()

  const statusLabel = !privacy.paused
    ? t('privacy.active')
    : privacy.pauseMode === 'application'
      ? `${t('privacy.pausedApp')}${privacy.pausedWorkspace ? ` (${privacy.pausedWorkspace})` : ''}`
      : privacy.pauseMode === 'until-resume'
        ? t('privacy.pausedManual')
        : t('privacy.pausedTimed')

  const displayHotkey = (hotkeyStatus?.hotkey || settingsHotkey).replace('CommandOrControl', 'Ctrl')
  const [nowMs, setNowMs] = useState(() => Date.now())

  useEffect(() => {
    if (!clipboardClearStatus.active) return
    setNowMs(Date.now())
    const id = setInterval(() => setNowMs(Date.now()), 1000)
    return () => clearInterval(id)
  }, [clipboardClearStatus.active, clipboardClearStatus.clearAt])

  const clearRemainingSec = clipboardClearStatus.active
    ? Math.max(0, Math.ceil((clipboardClearStatus.clearAt - nowMs) / 1000))
    : 0

  return (
    <footer className="h-8 px-3 flex items-center justify-between border-t border-border bg-sidebar app-sidebar text-[11px] text-muted-foreground shrink-0 select-none">
      <div className="flex items-center gap-2 min-w-0 whitespace-nowrap overflow-hidden">
        <span
          className={cn(
            'flex items-center gap-1.5 font-medium shrink-0',
            privacy.paused ? 'text-warning' : 'text-foreground/80',
          )}
        >
          <span
            className={cn(
              'h-1.5 w-1.5 rounded-full shrink-0',
              privacy.paused ? 'bg-warning' : 'bg-success animate-pulse',
            )}
          />
          <span className="truncate">{statusLabel}</span>
        </span>

        <span className="opacity-40 shrink-0">·</span>
        <span className="tabular-nums shrink-0">
          {t('search.totalCount', { count: historyLen })}
        </span>

        {privacy.protectedToday > 0 && (
          <>
            <span className="opacity-40 hidden md:inline shrink-0">·</span>
            <span className="hidden md:inline-flex items-center gap-1 font-medium text-success shrink-0">
              <Shield className="h-3 w-3" />
              {t('privacy.protected', { count: privacy.protectedToday })}
            </span>
          </>
        )}

        {clipboardClearStatus.active && clearRemainingSec > 0 && (
          <button
            type="button"
            onClick={() => void clearSystemClipboardNow()}
            className="inline-flex items-center gap-1 rounded-full bg-warning/15 px-2 py-0.5 text-[10.5px] font-medium text-warning hover:bg-warning/25 shrink-0"
            title={tx('点击立即清空系统剪贴板', 'Click to clear system clipboard now')}
          >
            <Flame className="h-3 w-3" />
            <span className="tabular-nums">
              {tx(`${clearRemainingSec}s 后清空剪贴板`, `Clear in ${clearRemainingSec}s`)}
            </span>
          </button>
        )}
      </div>

      <div className="flex items-center gap-2 shrink-0 whitespace-nowrap">
        <button
          type="button"
          onClick={() => {
            setViewMode('library')
            setActiveTab('settings')
          }}
          className={cn(
            'hidden sm:inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors hover:bg-foreground/[0.06]',
            hotkeyStatus?.conflictMessage ? 'text-warning' : 'text-muted-foreground',
          )}
          title={
            hotkeyStatus?.conflictMessage ||
            `${tx('全局唤起快捷键', 'Global shortcut')}: ${displayHotkey}`
          }
        >
          <Keyboard className="h-3 w-3" />
          <kbd className="kbd-key">{displayHotkey}</kbd>
        </button>

        {privacy.paused ? (
          <Button
            type="button"
            variant="outline"
            size="xs"
            onClick={() => void resumeMonitoring()}
            className="border-warning/40 text-warning hover:bg-warning/15"
          >
            <Play className="h-3 w-3" />
            <span>{t('privacy.resume')}</span>
          </Button>
        ) : (
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button type="button" variant="ghost" size="xs" className="gap-1">
                <Pause className="h-3 w-3" />
                <span>{tx('暂停监控', 'Pause')}</span>
                <ChevronUp className="h-3 w-3 opacity-70" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent side="top" align="end" className="w-52">
              <DropdownMenuLabel>{tx('隐私暂停选项', 'Privacy Pause')}</DropdownMenuLabel>
              <DropdownMenuSeparator />
              <DropdownMenuItem onSelect={() => void pauseMonitoring('timed', 5)}>
                <ShieldAlert className="h-3.5 w-3.5 text-warning" />
                <span>{t('privacy.pause5')}</span>
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => void pauseMonitoring('timed', 30)}>
                <ShieldAlert className="h-3.5 w-3.5 text-warning" />
                <span>{t('privacy.pause30')}</span>
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => void pauseMonitoring('timed', 60)}>
                <ShieldAlert className="h-3.5 w-3.5 text-warning" />
                <span>{t('privacy.pause60')}</span>
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem onSelect={() => void pauseMonitoring('current-application')}>
                <ShieldAlert className="h-3.5 w-3.5 text-warning" />
                <span>{t('privacy.pauseApp')}</span>
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => void pauseMonitoring('until-resume')}>
                <ShieldAlert className="h-3.5 w-3.5 text-warning" />
                <span>{t('privacy.pauseManual')}</span>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        )}
      </div>
    </footer>
  )
})

PrivacyStatusBar.displayName = 'PrivacyStatusBar'
export default PrivacyStatusBar
