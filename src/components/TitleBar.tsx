import React, { memo } from 'react'
import {
  Minus,
  Maximize2,
  X,
  Plus,
  Settings,
  Zap,
  LayoutGrid,
  DownloadCloud,
  CheckSquare,
} from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '../api/bridge'
import { useI18n } from '../i18n'

const TitleBar: React.FC = memo(() => {
  const viewMode = useClipboardStore((s) => s.viewMode)
  const activeTab = useClipboardStore((s) => s.activeTab)
  const setViewMode = useClipboardStore((s) => s.setViewMode)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const setQuickAddOpen = useClipboardStore((s) => s.setQuickAddOpen)
  const privacy = useClipboardStore((s) => s.privacy)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const selectionMode = useClipboardStore((s) => s.selectionMode)
  const setSelectionMode = useClipboardStore((s) => s.setSelectionMode)
  const hotkeyStatus = useClipboardStore((s) => s.hotkeyStatus)
  const { t } = useI18n()

  const isQuick = viewMode === 'quick'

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
    if (next === 'quick' && (activeTab === 'settings' || activeTab === 'stats' || activeTab === 'collections')) {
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

  const showLegacyDot = legacyInfo?.found && !legacyInfo.alreadyMigratedAt && legacyInfo.totalItems > 0

  return (
    <header
      onMouseDown={onDragStart}
      onDoubleClick={() => !isQuick && isTauriRuntime() && void clipmasterAPI.toggleMaximize()}
      className="h-12 flex items-center justify-between gap-2 px-3 shrink-0 select-none overflow-hidden"
      style={{ borderBottom: '1px solid var(--border-divider)' }}
    >
      {/* Left: Brand */}
      <button
        type="button"
        onClick={() => setActiveTab('history')}
        className="flex items-center gap-2 text-left cursor-pointer group shrink-0 min-w-0"
      >
        <div className="relative w-6 h-6 rounded-md overflow-visible shrink-0">
          <img
            src="/icon.png"
            alt="ClipMaster"
            draggable={false}
            className="w-6 h-6 rounded-md transition-transform duration-200 group-hover:scale-105"
            style={{
              boxShadow: '0 2px 8px color-mix(in srgb, var(--color-primary) 28%, transparent)',
            }}
          />
          <span
            className={`absolute -top-0.5 -right-0.5 w-2 h-2 rounded-full ${privacy.paused ? '' : 'pulse-dot'}`}
            style={{
              background: privacy.paused ? 'var(--color-warning)' : 'var(--color-success)',
              border: '1.5px solid var(--bg-root)',
            }}
          />
        </div>
        <div className="flex flex-col justify-center min-w-0">
          <div className="flex items-center gap-1.5 whitespace-nowrap">
            <span className="text-[13.5px] font-semibold tracking-tight leading-none" style={{ color: 'var(--text-primary)' }}>
              ClipMaster
            </span>
          </div>
          {!isQuick && (
            <span
              className="text-[10px] leading-tight mt-0.5 whitespace-nowrap truncate"
              style={{ color: privacy.paused ? 'var(--color-warning)' : 'var(--text-tertiary)' }}
            >
              {privacy.paused ? t('app.paused') : t('app.subtitle')}
            </span>
          )}
        </div>
      </button>

      {/* Center: Segmented Mode Switcher (Library wide mode only) */}
      {!isQuick && (
        <div
          className="flex items-center p-0.5 rounded-xl shrink-0"
          style={{
            background: 'var(--bg-input)',
            border: '1px solid var(--border-card)',
          }}
        >
          <button
            type="button"
            onClick={() => switchMode('quick')}
            title={t('mode.switchToQuick')}
            className="flex items-center gap-1.5 px-3 h-7 rounded-[9px] text-[11.5px] font-medium whitespace-nowrap shrink-0 transition-all"
            style={{
              background: 'transparent',
              color: 'var(--text-secondary)',
            }}
          >
            <Zap size={12.5} className="shrink-0" />
            <span>{t('mode.quick')}</span>
          </button>
          <button
            type="button"
            onClick={() => switchMode('library')}
            title={t('mode.switchToLibrary')}
            className="flex items-center gap-1.5 px-3 h-7 rounded-[9px] text-[11.5px] font-medium whitespace-nowrap shrink-0 transition-all"
            style={{
              background: 'var(--color-primary)',
              color: '#fff',
              boxShadow: '0 2px 10px color-mix(in srgb, var(--color-primary) 35%, transparent)',
            }}
          >
            <LayoutGrid size={12.5} className="shrink-0" />
            <span>{t('mode.library')}</span>
          </button>
        </div>
      )}

      {/* Right: Actions + Window Controls */}
      <div className="flex items-center gap-1 shrink-0">
        {/* Compact Library Switch Pill in Quick Mode */}
        {isQuick && (
          <button
            type="button"
            onClick={() => switchMode('library')}
            title={t('mode.switchToLibrary')}
            className="flex items-center gap-1 px-2.5 h-7 rounded-lg text-[11px] font-medium whitespace-nowrap shrink-0 transition-all hover:brightness-110"
            style={{
              background: 'var(--bg-surface)',
              border: '1px solid var(--border-card)',
              color: 'var(--text-secondary)',
            }}
          >
            <LayoutGrid size={12.5} className="shrink-0" />
            <span>{t('mode.library')}</span>
          </button>
        )}

        {showLegacyDot && (
          <button
            type="button"
            onClick={() => setLegacyWizardOpen(true)}
            className={`flex items-center justify-center gap-1.5 h-7 rounded-lg text-[11px] font-medium whitespace-nowrap shrink-0 transition-all ${
              isQuick ? 'w-7 px-0' : 'px-2.5'
            }`}
            style={{
              background: 'color-mix(in srgb, var(--color-primary) 16%, transparent)',
              color: 'var(--color-primary-light)',
              border: '1px solid color-mix(in srgb, var(--color-primary) 35%, transparent)',
            }}
            title={t('legacy.openWizard')}
          >
            <DownloadCloud size={13.5} className="shrink-0" />
            {!isQuick && <span>{t('legacy.openWizard')}</span>}
          </button>
        )}

        {!isQuick && (activeTab === 'history' || activeTab === 'favorites') && (
          <button
            type="button"
            onClick={() => setSelectionMode(!selectionMode)}
            className={`win-btn shrink-0 ${selectionMode ? 'active' : ''}`}
            title={t('bulk.selectAll')}
          >
            <CheckSquare size={14} />
          </button>
        )}

        <button
          type="button"
          onClick={() => setQuickAddOpen(true)}
          className="win-btn shrink-0"
          title={`${t('search.addSnippet')} (Ctrl+N)`}
        >
          <Plus size={15} />
        </button>

        <button
          type="button"
          onClick={toggleSettings}
          className={`win-btn relative shrink-0 ${activeTab === 'settings' ? 'active' : ''}`}
          title={t('nav.settings')}
        >
          <Settings size={14} />
          {hotkeyStatus?.conflictMessage && (
            <span
              className="absolute top-1 right-1 w-1.5 h-1.5 rounded-full"
              style={{ background: 'var(--color-warning)' }}
            />
          )}
        </button>

        <div className="w-px h-4 mx-0.5 shrink-0" style={{ background: 'var(--border-divider)' }} />

        <button
          type="button"
          onClick={() => isTauriRuntime() && void clipmasterAPI.minimizeWindow()}
          className="win-btn shrink-0"
          title="最小化"
        >
          <Minus size={14} />
        </button>
        {!isQuick && (
          <button
            type="button"
            onClick={() => isTauriRuntime() && void clipmasterAPI.toggleMaximize()}
            className="win-btn shrink-0"
            title="最大化"
          >
            <Maximize2 size={12} />
          </button>
        )}
        <button
          type="button"
          onClick={() => isTauriRuntime() && void clipmasterAPI.closeWindow()}
          className="win-btn close shrink-0"
          title="收起到托盘"
        >
          <X size={14} />
        </button>
      </div>
    </header>
  )
})

TitleBar.displayName = 'TitleBar'
export default TitleBar
