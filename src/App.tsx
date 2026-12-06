import React, { useEffect, useLayoutEffect, useMemo, useState } from 'react'
import { Clipboard } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from './api/bridge'
import { useClipboardStore } from './store/clipboardStore'
import { accentPalettes, resolveTheme } from './theme'
import { useI18n } from './i18n'
import TitleBar from './components/TitleBar'
import WorkspaceRail from './components/WorkspaceRail'
import SearchBar from './components/SearchBar'
import ClipboardList from './components/ClipboardList'
import ClipboardInspector from './components/ClipboardInspector'
import EmptyState from './components/EmptyState'
import BulkActionBar from './components/BulkActionBar'
import ClipboardStackBar from './components/ClipboardStackBar'
import PrivacyStatusBar from './components/PrivacyStatusBar'
import ToastCenter from './components/ToastCenter'
import QuickAddDialog from './components/QuickAddDialog'
import QuickLookModal from './components/QuickLookModal'
import SmartActionMenu from './components/SmartActionMenu'
import RedactorDiffModal from './components/RedactorDiffModal'
import CollectionsPanel from './components/CollectionsPanel'
import StatsPanel from './components/StatsPanel'
import SettingsPanel from './components/SettingsPanel'
import { LegacyMigrationBanner, LegacyMigrationModal } from './components/LegacyMigrationModal'

function App() {
  const activeTab = useClipboardStore((s) => s.activeTab)
  const viewMode = useClipboardStore((s) => s.viewMode)
  const settings = useClipboardStore((s) => s.settings)
  const filteredLen = useClipboardStore((s) => s.filteredHistory.length)
  const selectionMode = useClipboardStore((s) => s.selectionMode)
  const setHistory = useClipboardStore((s) => s.setHistory)
  const setSettings = useClipboardStore((s) => s.setSettings)
  const setPrivacy = useClipboardStore((s) => s.setPrivacy)
  const setStorageHealth = useClipboardStore((s) => s.setStorageHealth)
  const setHotkeyStatus = useClipboardStore((s) => s.setHotkeyStatus)
  const setAppVersion = useClipboardStore((s) => s.setAppVersion)
  const setViewMode = useClipboardStore((s) => s.setViewMode)
  const setActiveTab = useClipboardStore((s) => s.setActiveTab)
  const setQuickAddOpen = useClipboardStore((s) => s.setQuickAddOpen)
  const setActiveTarget = useClipboardStore((s) => s.setActiveTarget)
  const setPasteQueue = useClipboardStore((s) => s.setPasteQueue)
  const setOcrStatus = useClipboardStore((s) => s.setOcrStatus)
  const notify = useClipboardStore((s) => s.notify)
  const refreshLegacyInfo = useClipboardStore((s) => s.refreshLegacyInfo)
  const { t } = useI18n()

  const [loaded, setLoaded] = useState(false)

  const resolvedTheme = useMemo(
    () => resolveTheme(settings.theme, window.matchMedia('(prefers-color-scheme: dark)').matches),
    [settings.theme],
  )

  useLayoutEffect(() => {
    document.documentElement.setAttribute('data-theme', resolvedTheme)
  }, [resolvedTheme])

  useLayoutEffect(() => {
    document.documentElement.style.fontSize = `${settings.fontSize}px`
  }, [settings.fontSize])

  useLayoutEffect(() => {
    const root = document.documentElement
    if (settings.accentColor === 'theme') {
      root.style.removeProperty('--color-primary')
      root.style.removeProperty('--color-primary-light')
      return
    }
    const p = accentPalettes[settings.accentColor]
    root.style.setProperty('--color-primary', p.primary)
    root.style.setProperty('--color-primary-light', p.light)
  }, [settings.accentColor, resolvedTheme])

  useEffect(() => {
    let mounted = true
    const unlisteners: Array<() => void> = []

    const boot = async () => {
      if (!isTauriRuntime()) {
        if (mounted) setLoaded(true)
        return
      }
      try {
        const [
          u1,
          u2,
          u3,
          u4,
          u5,
          u6,
          u7,
          u8,
          u9,
          u10,
          u11,
          u12,
          u13,
        ] = await Promise.all([
          clipmasterAPI.onHistoryUpdated((h) => mounted && setHistory(h)),
          clipmasterAPI.onSettingsUpdated((s) => mounted && setSettings(s)),
          clipmasterAPI.onPrivacyUpdated((p) => mounted && setPrivacy(p)),
          clipmasterAPI.onStorageHealthChanged((sh) => mounted && setStorageHealth(sh)),
          clipmasterAPI.onHotkeyStatusChanged((hk) => mounted && setHotkeyStatus(hk)),
          clipmasterAPI.onWindowMode((m) => mounted && setViewMode(m)),
          clipmasterAPI.onFocusSearch(() => {
            if (!mounted) return
            setActiveTab('history')
            setViewMode('quick')
            setTimeout(() => window.dispatchEvent(new Event('clipmaster-focus-search')), 20)
          }),
          clipmasterAPI.onShowSettings(() => {
            if (!mounted) return
            setViewMode('library')
            setActiveTab('settings')
          }),
          clipmasterAPI.onActiveTargetChanged((target) => mounted && setActiveTarget(target)),
          clipmasterAPI.onPasteQueueUpdated((q) => mounted && setPasteQueue(q)),
          clipmasterAPI.onPasteQueueFinished(() => {
            if (mounted) notify('连填队列已全部粘贴完成，自动退出监听', 'success')
          }),
          clipmasterAPI.onRedactorPasted((res) => {
            if (mounted) {
              notify(
                res.totalRedactions > 0
                  ? `已脱敏 ${res.totalRedactions} 处敏感信息并粘贴`
                  : '未发现敏感信息，已直接粘贴',
                'success',
              )
            }
          }),
          clipmasterAPI.onContextPasteApplied((notice) => {
            if (mounted && notice.ruleLabel) notify(notice.ruleLabel, 'neutral')
          }),
        ])
        unlisteners.push(u1, u2, u3, u4, u5, u6, u7, u8, u9, u10, u11, u12, u13)

        const [hist, cfg, priv, health, hk, ver, target, pq, ocr] = await Promise.all([
          clipmasterAPI.getHistory(),
          clipmasterAPI.getSettings(),
          clipmasterAPI.getPrivacyState(),
          clipmasterAPI.getStorageHealth(),
          clipmasterAPI.getHotkeyStatus(),
          clipmasterAPI.getAppVersion(),
          clipmasterAPI.getActiveTarget().catch(() => null),
          clipmasterAPI.getPasteQueueState().catch(() => null),
          clipmasterAPI.getOcrStatus().catch(() => null),
        ])

        if (!mounted) return
        setSettings(cfg)
        setHistory(hist)
        setPrivacy(priv)
        setStorageHealth(health)
        setHotkeyStatus(hk)
        setAppVersion(ver)
        if (target) setActiveTarget(target)
        if (pq) setPasteQueue(pq)
        if (ocr) setOcrStatus(ocr)
        setLoaded(true)

        // Non-blocking background read-only scan for legacy Electron ClipMaster data
        void refreshLegacyInfo()
      } catch (err) {
        console.error('Boot failed:', err)
        if (mounted) setLoaded(true)
      }
    }

    void boot()
    return () => {
      mounted = false
      unlisteners.forEach((fn) => fn())
    }
    }, [
    notify,
    refreshLegacyInfo,
    setActiveTab,
    setActiveTarget,
    setAppVersion,
    setHistory,
    setHotkeyStatus,
    setOcrStatus,
    setPasteQueue,
    setPrivacy,
    setSettings,
    setStorageHealth,
    setViewMode,
  ])

  // Global in-app shortcuts (Ctrl+N new snippet, Esc hide in quick mode)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null
      const isEditing =
        target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'n' && !isEditing) {
        e.preventDefault()
        setQuickAddOpen(true)
        return
      }
      if (e.key === 'Escape' && !isEditing) {
        const st = useClipboardStore.getState()
        if (st.smartActionItemId) {
          st.setSmartActionItemId(null)
        } else if (st.redactorModalItemId) {
          st.setRedactorModalItemId(null)
        } else if (st.quickLookId) {
          st.setQuickLookId(null)
        } else if (st.quickAddOpen) {
          st.setQuickAddOpen(false)
        } else if (st.legacyWizardOpen) {
          st.setLegacyWizardOpen(false)
        } else if (st.viewMode === 'quick' && isTauriRuntime()) {
          void clipmasterAPI.minimizeWindow()
        }
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [setQuickAddOpen])

  if (!loaded) {
    return (
      <div className="h-screen w-screen flex items-center justify-center app-shell rounded-2xl">
        <div className="flex flex-col items-center gap-3 animate-fade-up">
          <div
            className="w-11 h-11 rounded-2xl flex items-center justify-center"
            style={{
              background: 'var(--color-primary)',
              color: '#fff',
              boxShadow: '0 8px 24px color-mix(in srgb, var(--color-primary) 35%, transparent)',
            }}
          >
            <Clipboard size={22} />
          </div>
          <span className="text-[12px]" style={{ color: 'var(--text-tertiary)' }}>
            {t('app.loading')}
          </span>
        </div>
      </div>
    )
  }

  const isListTab = activeTab === 'history' || activeTab === 'favorites'

  return (
    <div
      className="h-screen w-screen overflow-hidden rounded-2xl app-shell flex flex-col relative"
      style={{ opacity: settings.opacity }}
    >
      <TitleBar />

      <div className="flex flex-1 min-h-0">
        {viewMode === 'library' && <WorkspaceRail />}

        <main className="flex-1 min-w-0 flex flex-col">
          <LegacyMigrationBanner />
          <ClipboardStackBar />
          {isListTab && <SearchBar />}
          {viewMode === 'library' && isListTab && <BulkActionBar />}

          <div className="flex flex-1 min-h-0">
            <div className="flex-1 min-w-0 overflow-hidden">
              {activeTab === 'settings' ? (
                <SettingsPanel />
              ) : activeTab === 'stats' ? (
                <StatsPanel />
              ) : activeTab === 'collections' ? (
                <CollectionsPanel />
              ) : filteredLen === 0 ? (
                <EmptyState />
              ) : (
                <ClipboardList variant={viewMode} />
              )}
            </div>

            {viewMode === 'library' && isListTab && !selectionMode && <ClipboardInspector />}
          </div>
        </main>
      </div>

      <PrivacyStatusBar />
      <QuickAddDialog />
      <QuickLookModal />
      <SmartActionMenu />
      <RedactorDiffModal />
      <LegacyMigrationModal />
      <ToastCenter />
    </div>
  )
}

export default App
