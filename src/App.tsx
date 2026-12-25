import React, { lazy, Suspense, useEffect, useLayoutEffect, useMemo, useState } from 'react'
import { MotionConfig } from 'framer-motion'
import { Loader2 } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useClipboardStore } from '@/store/clipboardStore'
import { resolveLanguage, useI18n } from '@/i18n'
import { applyAccent, resolveTheme } from '@/lib/theme'
import { seedDemoData } from '@/demo/seed'
import { TooltipProvider } from '@/components/ui/tooltip'
import TitleBar from '@/components/TitleBar'
import WorkspaceRail from '@/components/WorkspaceRail'
import SearchBar from '@/components/SearchBar'
import ClipboardList from '@/components/ClipboardList'
import ClipboardInspector from '@/components/ClipboardInspector'
import EmptyState from '@/components/EmptyState'
import BulkActionBar from '@/components/BulkActionBar'
import ClipboardStackBar from '@/components/ClipboardStackBar'
import PrivacyStatusBar from '@/components/PrivacyStatusBar'
import ToastCenter from '@/components/ToastCenter'
import { LegacyMigrationBanner } from '@/components/LegacyMigrationBanner'

// Non-first-screen panels and dialogs are split into their own chunks and only
// fetched when opened, keeping the quick-paste list entry bundle lean.
const StatsPanel = lazy(() => import('@/components/StatsPanel'))
const SettingsPanel = lazy(() => import('@/components/SettingsPanel'))
const CollectionsPanel = lazy(() => import('@/components/CollectionsPanel'))
const QuickAddDialog = lazy(() => import('@/components/QuickAddDialog'))
const QuickLookModal = lazy(() => import('@/components/QuickLookModal'))
const SmartActionMenu = lazy(() => import('@/components/SmartActionMenu'))
const RedactorDiffModal = lazy(() => import('@/components/RedactorDiffModal'))
const TemplatePromptModal = lazy(() => import('@/components/TemplatePromptModal'))
const ImageRedactorModal = lazy(() => import('@/components/ImageRedactorModal'))
const TextDiffModal = lazy(() => import('@/components/TextDiffModal'))
const QrCodeModal = lazy(() => import('@/components/QrCodeModal'))
const LanTransferModal = lazy(() => import('@/components/LanTransferModal'))
const AppLockGate = lazy(() => import('@/components/AppLockGate'))
const LegacyMigrationModal = lazy(() =>
  import('@/components/LegacyMigrationModal').then((m) => ({ default: m.LegacyMigrationModal })),
)

function PanelFallback() {
  return (
    <div className="h-full w-full flex items-center justify-center text-muted-foreground">
      <Loader2 className="h-5 w-5 animate-spin text-primary" />
    </div>
  )
}

function App() {
  const activeTab = useClipboardStore((s) => s.activeTab)
  const viewMode = useClipboardStore((s) => s.viewMode)
  // Subscribe only to the individual appearance fields App actually renders,
  // so unrelated settings edits (recent searches, saved filters, etc.) no longer
  // re-render the entire application tree.
  const theme = useClipboardStore((s) => s.settings.theme)
  const accentColor = useClipboardStore((s) => s.settings.accentColor)
  const vibrancyEnabled = useClipboardStore((s) => s.settings.vibrancyEnabled)
  const fontSize = useClipboardStore((s) => s.settings.fontSize)
  const opacity = useClipboardStore((s) => s.settings.opacity)
  const filteredLen = useClipboardStore((s) => s.filteredHistory.length)
  const selectionMode = useClipboardStore((s) => s.selectionMode)
  const setHistory = useClipboardStore((s) => s.setHistory)
  const applyHistoryDelta = useClipboardStore((s) => s.applyHistoryDelta)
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
  const setAppLockStatus = useClipboardStore((s) => s.setAppLockStatus)
  const setClipboardClearStatus = useClipboardStore((s) => s.setClipboardClearStatus)
  const appLockStatus = useClipboardStore((s) => s.appLockStatus)
  const lanTransferOpen = useClipboardStore((s) => s.lanTransferOpen)
  const lanTransferItemId = useClipboardStore((s) => s.lanTransferItemId)
  const closeLanTransfer = useClipboardStore((s) => s.closeLanTransfer)
  const setUpdateInfo = useClipboardStore((s) => s.setUpdateInfo)
  const setUpdateProgress = useClipboardStore((s) => s.setUpdateProgress)
  const notify = useClipboardStore((s) => s.notify)
  const refreshLegacyInfo = useClipboardStore((s) => s.refreshLegacyInfo)
  const { t } = useI18n()

  const [loaded, setLoaded] = useState(false)
  const [navCollapsed, setNavCollapsed] = useState(false)

  const resolvedTheme = useMemo(
    () => resolveTheme(theme, window.matchMedia('(prefers-color-scheme: dark)').matches),
    [theme],
  )

  useLayoutEffect(() => {
    const root = document.documentElement
    root.setAttribute('data-theme', resolvedTheme)
    root.setAttribute('data-vibrancy', isTauriRuntime() && vibrancyEnabled ? 'on' : 'off')
    applyAccent(root, resolvedTheme, accentColor)
  }, [resolvedTheme, accentColor, vibrancyEnabled])

  useLayoutEffect(() => {
    document.documentElement.style.fontSize = `${fontSize}px`
  }, [fontSize])

  useEffect(() => {
    let mounted = true
    const unlisteners: Array<() => void> = []

    const boot = async () => {
      if (!isTauriRuntime()) {
        seedDemoData()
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
          u14,
          u15,
          u16,
          u17,
          u18,
          u19,
          u20,
          u21,
          u22,
          u23,
        ] = await Promise.all([
          clipmasterAPI.onHistoryDelta((delta) => mounted && applyHistoryDelta(delta)),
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
            if (!mounted) return
            const isEn = resolveLanguage(useClipboardStore.getState().settings.language) === 'en-US'
            notify(
              isEn
                ? 'Paste queue finished; stopped listening automatically'
                : '连填队列已全部粘贴完成，自动退出监听',
              'success',
            )
          }),
          clipmasterAPI.onRedactorPasted((res) => {
            if (!mounted) return
            const isEn = resolveLanguage(useClipboardStore.getState().settings.language) === 'en-US'
            notify(
              res.totalRedactions > 0
                ? isEn
                  ? `Redacted ${res.totalRedactions} sensitive item(s) & pasted`
                  : `已脱敏 ${res.totalRedactions} 处敏感信息并粘贴`
                : isEn
                  ? 'No sensitive data found; pasted directly'
                  : '未发现敏感信息，已直接粘贴',
              'success',
            )
          }),
          clipmasterAPI.onPlainPasted(() => {
            if (!mounted) return
            const isEn = resolveLanguage(useClipboardStore.getState().settings.language) === 'en-US'
            notify(isEn ? 'Pasted plain text' : '已纯文本粘贴', 'neutral')
          }),
          clipmasterAPI.onContextPasteApplied((notice) => {
            if (mounted && notice.ruleLabel) notify(notice.ruleLabel, 'neutral')
          }),
          clipmasterAPI.onUpdateAvailable((info) => {
            if (mounted) setUpdateInfo(info)
          }),
          clipmasterAPI.onUpdateDownloadProgress((progress) => {
            if (mounted) setUpdateProgress(progress)
          }),
          clipmasterAPI.onPasteFeedback((notice) => {
            if (!mounted) return
            notify(
              notice.message,
              notice.status === 'blocked-uipi'
                ? 'warning'
                : notice.status === 'send-failed'
                  ? 'danger'
                  : 'neutral',
            )
          }),
          clipmasterAPI.onTextExpanded((notice) => {
            if (mounted && notice.message) notify(notice.message, 'success')
          }),
          clipmasterAPI.onExpanderPromptTemplate((itemId) => {
            if (!mounted) return
            useClipboardStore
              .getState()
              .setPendingTemplatePrompt({ itemId, options: { pasteAfterCopy: true } })
          }),
          clipmasterAPI.onScreenCaptureResult((res) => {
            if (!mounted) return
            const isEn = resolveLanguage(useClipboardStore.getState().settings.language) === 'en-US'
            if (res.mode === 'ocr') {
              notify(
                res.text?.trim()
                  ? isEn
                    ? 'Captured OCR text copied to clipboard'
                    : '截屏识别文字已复制到剪贴板'
                  : isEn
                    ? 'No text detected in selected region'
                    : '框选区域未识别到文字',
                res.text?.trim() ? 'success' : 'warning',
              )
            } else if (res.mode === 'qr') {
              if (res.qrCodes.length > 0) {
                notify(
                  isEn
                    ? `Decoded ${res.qrCodes.length} QR code(s); first copied`
                    : `已识别 ${res.qrCodes.length} 个二维码，首条已复制`,
                  'success',
                )
              } else {
                notify(
                  isEn ? 'No QR code detected in selected region' : '框选区域未识别到二维码',
                  'warning',
                )
              }
            } else if (res.mode === 'redact' && res.savedItemId) {
              useClipboardStore.getState().setSelectedId(res.savedItemId)
              useClipboardStore.getState().setImageRedactorItemId(res.savedItemId)
            } else if (res.mode === 'pin') {
              notify(isEn ? 'Screenshot pinned to screen' : '已将截屏贴图置顶到屏幕', 'success')
            } else if (res.mode === 'eyedropper') {
              const hex = res.text?.trim()
              notify(
                hex
                  ? isEn
                    ? `Picked ${hex} (copied)`
                    : `已取色 ${hex} 并复制到剪贴板`
                  : isEn
                    ? 'Color pick failed'
                    : '未能读取像素颜色',
                hex ? 'success' : 'warning',
              )
            }
          }),
          clipmasterAPI.onAppLockChanged((status) => {
            if (!mounted) return
            setAppLockStatus(status)
            if (!status.vaultUnlocked) {
              useClipboardStore.setState({ vaultItems: [] })
            }
          }),
          clipmasterAPI.onClipboardClearScheduled((status) => {
            if (mounted) setClipboardClearStatus(status)
          }),
          clipmasterAPI.onClipboardAutoCleared((cleared) => {
            if (!mounted) return
            setClipboardClearStatus({ active: false, clearAt: 0, reason: null })
            if (cleared) {
              const isEn =
                resolveLanguage(useClipboardStore.getState().settings.language) === 'en-US'
              notify(
                isEn
                  ? 'Sensitive content cleared from system clipboard'
                  : '敏感内容已从系统剪贴板自动清空',
                'neutral',
              )
            }
          }),
        ])
        unlisteners.push(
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
          u14,
          u15,
          u16,
          u17,
          u18,
          u19,
          u20,
          u21,
          u22,
          u23,
        )

        const [hist, cfg, priv, health, hk, ver, target, pq, ocr, lockSt, clearSt] =
          await Promise.all([
            clipmasterAPI.getHistory(),
            clipmasterAPI.getSettings(),
            clipmasterAPI.getPrivacyState(),
            clipmasterAPI.getStorageHealth(),
            clipmasterAPI.getHotkeyStatus(),
            clipmasterAPI.getAppVersion(),
            clipmasterAPI.getActiveTarget().catch(() => null),
            clipmasterAPI.getPasteQueueState().catch(() => null),
            clipmasterAPI.getOcrStatus().catch(() => null),
            clipmasterAPI.getAppLockStatus().catch(() => null),
            clipmasterAPI.getClipboardClearStatus().catch(() => null),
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
        if (lockSt) setAppLockStatus(lockSt)
        if (clearSt) setClipboardClearStatus(clearSt)
        setLoaded(true)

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
    applyHistoryDelta,
    notify,
    refreshLegacyInfo,
    setActiveTab,
    setActiveTarget,
    setAppVersion,
    setAppLockStatus,
    setClipboardClearStatus,
    setHistory,
    setHotkeyStatus,
    setOcrStatus,
    setPasteQueue,
    setPrivacy,
    setSettings,
    setStorageHealth,
    setUpdateInfo,
    setUpdateProgress,
    setViewMode,
  ])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null
      const isEditing =
        target &&
        (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'n' && !isEditing) {
        e.preventDefault()
        setQuickAddOpen(true)
        return
      }
      if (e.key === 'Escape' && !isEditing) {
        const st = useClipboardStore.getState()
        if (st.smartActionItemId) {
          st.setSmartActionItemId(null)
        } else if (st.imageRedactorItemId) {
          st.setImageRedactorItemId(null)
        } else if (st.diffItemIds) {
          st.setDiffItemIds(null)
        } else if (st.qrModalText) {
          st.setQrModalText(null)
        } else if (st.redactorModalItemId) {
          st.setRedactorModalItemId(null)
        } else if (st.pendingTemplatePrompt) {
          st.setPendingTemplatePrompt(null)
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
      <div className="h-screen w-screen flex items-center justify-center app-frame rounded-xl">
        <div className="flex flex-col items-center gap-3 text-muted-foreground">
          <Loader2 className="h-6 w-6 animate-spin text-primary" />
          <span className="text-[12px]">{t('app.loading')}</span>
        </div>
      </div>
    )
  }

  const isListTab = activeTab === 'history' || activeTab === 'favorites' || activeTab === 'vault'
  const vaultLocked =
    activeTab === 'vault' && Boolean(appLockStatus?.enabled && !appLockStatus?.vaultUnlocked)
  const isLibrary = viewMode === 'library'

  return (
    <MotionConfig reducedMotion="user">
      <TooltipProvider delayDuration={350}>
        <div
          className="h-screen w-screen app-frame rounded-xl overflow-hidden flex flex-col relative"
          style={{ opacity }}
        >
          <TitleBar navCollapsed={navCollapsed} onToggleNav={() => setNavCollapsed((v) => !v)} />

          <div className="flex flex-1 min-h-0">
            {isLibrary && <WorkspaceRail collapsed={navCollapsed} />}

            <main className="flex-1 min-w-0 flex flex-col overflow-hidden bg-background">
              <LegacyMigrationBanner />
              <ClipboardStackBar />
              {isListTab && <SearchBar />}
              {isLibrary && isListTab && <BulkActionBar />}

              <div className="flex flex-1 min-h-0">
                <div className="flex-1 min-w-0 overflow-hidden">
                  {activeTab === 'settings' ? (
                    <Suspense fallback={<PanelFallback />}>
                      <SettingsPanel />
                    </Suspense>
                  ) : activeTab === 'stats' ? (
                    <Suspense fallback={<PanelFallback />}>
                      <StatsPanel />
                    </Suspense>
                  ) : activeTab === 'collections' ? (
                    <Suspense fallback={<PanelFallback />}>
                      <CollectionsPanel />
                    </Suspense>
                  ) : vaultLocked ? (
                    <Suspense fallback={<PanelFallback />}>
                      <AppLockGate mode="vault" />
                    </Suspense>
                  ) : filteredLen === 0 ? (
                    <EmptyState />
                  ) : (
                    <ClipboardList variant={viewMode} />
                  )}
                </div>

                {isLibrary && isListTab && !selectionMode && <ClipboardInspector />}
              </div>
            </main>
          </div>

          <PrivacyStatusBar />
          <Suspense fallback={null}>
            <QuickAddDialog />
            <QuickLookModal />
            <SmartActionMenu />
            <RedactorDiffModal />
            <TemplatePromptModal />
            <ImageRedactorModal />
            <TextDiffModal />
            <QrCodeModal />
            {lanTransferOpen && (
              <LanTransferModal
                open={lanTransferOpen}
                itemId={lanTransferItemId}
                onClose={closeLanTransfer}
              />
            )}
            <LegacyMigrationModal />
          </Suspense>
          <ToastCenter />
          {appLockStatus?.locked && (
            <Suspense fallback={null}>
              <AppLockGate mode="app" />
            </Suspense>
          )}
        </div>
      </TooltipProvider>
    </MotionConfig>
  )
}

export default App
