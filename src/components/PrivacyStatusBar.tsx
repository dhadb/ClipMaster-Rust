import React, { memo, useEffect, useRef, useState } from 'react'
import { ChevronUp, Shield, ShieldAlert, Play, Pause, Keyboard } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

const PrivacyStatusBar: React.FC = memo(() => {
  const privacy = useClipboardStore((s) => s.privacy)
  const historyLen = useClipboardStore((s) => s.history.length)
  const hotkeyStatus = useClipboardStore((s) => s.hotkeyStatus)
  const settingsHotkey = useClipboardStore((s) => s.settings.hotkey)
  const pauseMonitoring = useClipboardStore((s) => s.pauseMonitoring)
  const resumeMonitoring = useClipboardStore((s) => s.resumeMonitoring)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const setViewMode = useClipboardStore((s) => s.setViewMode)
  const { t } = useI18n()

  const [menuOpen, setMenuOpen] = useState(false)
  const menuRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!menuOpen) return
    const onDown = (e: MouseEvent) => {
      if (!menuRef.current?.contains(e.target as Node)) setMenuOpen(false)
    }
    document.addEventListener('mousedown', onDown)
    return () => document.removeEventListener('mousedown', onDown)
  }, [menuOpen])

  const statusLabel = !privacy.paused
    ? t('privacy.active')
    : privacy.pauseMode === 'application'
      ? `${t('privacy.pausedApp')}${privacy.pausedWorkspace ? ` (${privacy.pausedWorkspace})` : ''}`
      : privacy.pauseMode === 'until-resume'
        ? t('privacy.pausedManual')
        : t('privacy.pausedTimed')

  const displayHotkey = (hotkeyStatus?.hotkey || settingsHotkey).replace('CommandOrControl', 'Ctrl')

  return (
    <footer
      className="h-9 px-3.5 flex items-center justify-between text-[11px] shrink-0 select-none relative"
      style={{
        background: 'var(--bg-rail)',
        borderTop: '1px solid var(--border-divider)',
        color: 'var(--text-tertiary)',
      }}
    >
      <div className="flex items-center gap-2 min-w-0 whitespace-nowrap overflow-hidden">
        <span className="flex items-center gap-1.5 font-medium shrink-0" style={{ color: privacy.paused ? 'var(--color-warning)' : 'var(--text-secondary)' }}>
          <span
            className={`w-2 h-2 rounded-full shrink-0 ${privacy.paused ? '' : 'pulse-dot'}`}
            style={{ background: privacy.paused ? 'var(--color-warning)' : 'var(--color-success)' }}
          />
          <span className="truncate">{statusLabel}</span>
        </span>

        <span className="opacity-35 shrink-0">·</span>
        <span className="tabular-nums shrink-0">{historyLen} 条记录</span>

        {privacy.protectedToday > 0 && (
          <>
            <span className="opacity-35 hidden md:inline shrink-0">·</span>
            <span
              className="hidden md:inline-flex items-center gap-1 font-medium shrink-0"
              style={{ color: 'var(--color-success)' }}
            >
              <Shield size={11.5} />
              {t('privacy.protected', { count: privacy.protectedToday })}
            </span>
          </>
        )}
      </div>

      <div className="flex items-center gap-2 shrink-0 whitespace-nowrap">
        <button
          type="button"
          onClick={() => {
            setViewMode('library')
            setActiveTab('settings')
          }}
          className="hidden sm:inline-flex items-center gap-1 px-2 py-0.5 rounded-md transition-colors hover:brightness-110"
          style={{
            background: hotkeyStatus?.conflictMessage
              ? 'color-mix(in srgb, var(--color-warning) 18%, transparent)'
              : 'var(--bg-surface)',
            color: hotkeyStatus?.conflictMessage ? 'var(--color-warning)' : 'var(--text-tertiary)',
            border: '1px solid var(--border-card)',
          }}
          title={hotkeyStatus?.conflictMessage || `全局唤起快捷键: ${displayHotkey}`}
        >
          <Keyboard size={11} />
          <span className="font-mono text-[10px]">{displayHotkey}</span>
        </button>

        {/* Pause / Resume Control */}
        <div ref={menuRef} className="relative">
          {privacy.paused ? (
            <button
              type="button"
              onClick={() => void resumeMonitoring()}
              className="flex items-center gap-1 px-2.5 py-1 rounded-lg font-medium transition-all"
              style={{
                background: 'color-mix(in srgb, var(--color-warning) 20%, transparent)',
                color: 'var(--color-warning)',
              }}
            >
              <Play size={11} />
              <span>{t('privacy.resume')}</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => setMenuOpen((v) => !v)}
              className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg transition-all"
              style={{
                background: 'var(--bg-surface)',
                border: '1px solid var(--border-card)',
                color: 'var(--text-secondary)',
              }}
            >
              <Pause size={11} />
              <span>暂停监控</span>
              <ChevronUp size={11} className={`transition-transform ${menuOpen ? 'rotate-180' : ''}`} />
            </button>
          )}

          {menuOpen && (
            <div
              className="absolute right-0 bottom-9 w-48 p-1.5 rounded-xl z-50 space-y-0.5 animate-fade-up"
              style={{
                background: 'var(--bg-elevated)',
                border: '1px solid var(--border-card-hover)',
                boxShadow: 'var(--shadow-popover)',
              }}
            >
              {[
                { label: t('privacy.pause5'), action: () => void pauseMonitoring('timed', 5) },
                { label: t('privacy.pause30'), action: () => void pauseMonitoring('timed', 30) },
                { label: t('privacy.pause60'), action: () => void pauseMonitoring('timed', 60) },
                { label: t('privacy.pauseApp'), action: () => void pauseMonitoring('current-application') },
                { label: t('privacy.pauseManual'), action: () => void pauseMonitoring('until-resume') },
              ].map((opt) => (
                <button
                  key={opt.label}
                  type="button"
                  onClick={() => {
                    opt.action()
                    setMenuOpen(false)
                  }}
                  className="w-full flex items-center gap-2 px-2.5 py-1.5 rounded-lg text-left text-[11.5px] transition-colors hover:bg-white/10"
                  style={{ color: 'var(--text-primary)' }}
                >
                  <ShieldAlert size={12} style={{ color: 'var(--color-warning)' }} />
                  <span>{opt.label}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    </footer>
  )
})

PrivacyStatusBar.displayName = 'PrivacyStatusBar'
export default PrivacyStatusBar
