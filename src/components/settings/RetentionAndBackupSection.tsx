import React, { lazy, Suspense, useState } from 'react'
import {
  Download,
  DownloadCloud,
  HardDrive,
  Info,
  Lock,
  Sparkles,
  Trash2,
  Upload,
} from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useI18n } from '@/i18n'
import type { Settings } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { formatBytes } from '@/lib/typeMeta'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Slider } from '@/components/ui/slider'
import { SectionBlock, SettingRow } from './SettingsPrimitives'
import FolderSyncSection from './FolderSyncSection'
import UpdatesAndDiagnosticsSection from './UpdatesAndDiagnosticsSection'

const EncryptedBackupModal = lazy(() => import('@/components/EncryptedBackupModal'))

interface Props {
  patch: (p: Partial<Settings>) => void
}

const RetentionAndBackupSection: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const storageHealth = useClipboardStore((s) => s.storageHealth)
  const refreshStorageHealth = useClipboardStore((s) => s.refreshStorageHealth)
  const legacyInfo = useClipboardStore((s) => s.legacyInfo)
  const setLegacyWizardOpen = useClipboardStore((s) => s.setLegacyWizardOpen)
  const clearHistory = useClipboardStore((s) => s.clearHistory)
  const clearAllHistory = useClipboardStore((s) => s.clearAllHistory)
  const importHistory = useClipboardStore((s) => s.importHistory)
  const appVersion = useClipboardStore((s) => s.appVersion)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()
  const tx = useTx()
  const [confirmClearDialog, setConfirmClearDialog] = useState(false)
  const [encryptedBackupMode, setEncryptedBackupMode] = useState<'export' | 'import' | null>(null)

  const handleExport = async () => {
    if (!isTauriRuntime()) {
      notify(tx('仅在桌面端运行时可用', 'Available in desktop app only'), 'warning')
      return
    }
    try {
      const json = await clipmasterAPI.exportBackupJson()
      const blob = new Blob([json], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = `clipmaster-backup-${new Date().toISOString().slice(0, 10)}.json`
      a.click()
      URL.revokeObjectURL(url)
      notify(tx('文本元数据备份已导出（兼容旧版格式）', 'Metadata backup exported'), 'success')
    } catch (err) {
      notify(`${tx('导出失败', 'Export failed')}: ${String(err)}`, 'danger')
    }
  }

  const handleImportFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    if (!file) return
    const reader = new FileReader()
    reader.onload = async () => {
      try {
        const parsed = JSON.parse(String(reader.result))
        const count = await importHistory(parsed, 'merge')
        notify(tx(`已合并导入 ${count} 条记录`, `Imported ${count} item(s)`), 'success')
      } catch (err) {
        notify(`${tx('导入失败', 'Import failed')}: ${String(err)}`, 'danger')
      }
    }
    reader.readAsText(file)
    e.target.value = ''
  }

  return (
    <div className="space-y-5 animate-in fade-in-0 duration-150">
      <SectionBlock title={tx('历史保留策略', 'Retention Policy')}>
        <SettingRow
          title={tx('最大历史条数', 'Maximum history items')}
          description={tx(
            '超出上限后自动淘汰最旧的未保护记录',
            'Oldest unprotected items are pruned beyond this limit',
          )}
        >
          <div className="flex w-52 items-center gap-3">
            <Slider
              min={100}
              max={5000}
              step={100}
              value={[settings.maxHistory]}
              onValueChange={([v]) => patch({ maxHistory: v })}
            />
            <span className="w-12 text-right text-[12px] tabular-nums text-muted-foreground">
              {settings.maxHistory}
            </span>
          </div>
        </SettingRow>

        <SettingRow
          title={tx('自动清理周期', 'Auto-delete age')}
          description={tx(
            '自动清理超过指定天数的普通记录',
            'Automatically prune unprotected items older than N days',
          )}
        >
          <div className="flex w-52 items-center gap-3">
            <Slider
              min={0}
              max={180}
              step={5}
              value={[settings.autoDeleteDays]}
              onValueChange={([v]) => patch({ autoDeleteDays: v })}
            />
            <span className="w-12 text-right text-[12px] tabular-nums text-muted-foreground">
              {settings.autoDeleteDays === 0
                ? tx('永不', 'Never')
                : tx(`${settings.autoDeleteDays} 天`, `${settings.autoDeleteDays}d`)}
            </span>
          </div>
        </SettingRow>

        <SettingRow
          title={tx('验证码自动过期', 'OTP code auto-expiry')}
          description={tx(
            '识别为一次性验证码后在指定分钟后自动清除',
            'Auto-expire detected OTP codes after N minutes',
          )}
        >
          <div className="flex w-52 items-center gap-3">
            <Slider
              min={0}
              max={60}
              step={5}
              value={[settings.verificationCodeTtlMinutes]}
              onValueChange={([v]) => patch({ verificationCodeTtlMinutes: v })}
            />
            <span className="w-12 text-right text-[12px] tabular-nums text-muted-foreground">
              {settings.verificationCodeTtlMinutes === 0
                ? tx('关闭', 'Off')
                : tx(
                    `${settings.verificationCodeTtlMinutes} 分`,
                    `${settings.verificationCodeTtlMinutes}m`,
                  )}
            </span>
          </div>
        </SettingRow>
      </SectionBlock>

      <SectionBlock title={tx('迁移、备份与存储健康', 'Migration, Backup & Storage Health')}>
        <SettingRow
          title={tx('导入本地 ClipMaster 历史数据', 'Import local ClipMaster data')}
          description={
            legacyInfo?.found
              ? tx(
                  `发现 ${legacyInfo.totalItems} 条可导入记录与 ${legacyInfo.imageFilesCount} 张图片（只读导入）`,
                  `Found ${legacyInfo.totalItems} items and ${legacyInfo.imageFilesCount} images (read-only)`,
                )
              : tx(
                  '未在本机发现其他可导入的 ClipMaster 数据目录',
                  'No other local ClipMaster data directory detected',
                )
          }
        >
          <Button
            type="button"
            variant="primary"
            size="sm"
            disabled={!legacyInfo?.found}
            onClick={() => setLegacyWizardOpen(true)}
          >
            <DownloadCloud className="h-3.5 w-3.5" />
            <span>{tx('打开导入向导', 'Open wizard')}</span>
          </Button>
        </SettingRow>

        {storageHealth && (
          <div className="p-4 space-y-2 text-[12px]">
            <div className="flex items-center justify-between gap-2">
              <span className="flex items-center gap-2 font-medium text-foreground">
                <HardDrive className="h-4 w-4 text-muted-foreground" />
                <span>
                  {tx('独立加密数据库 (SQLite WAL + DPAPI)', 'Encrypted SQLite WAL + DPAPI')}
                </span>
                {storageHealth.portableMode && (
                  <Badge variant="accent" className="text-[10px]">
                    {tx('便携模式', 'Portable')}
                  </Badge>
                )}
              </span>
              <Badge
                variant="subtle"
                className={
                  storageHealth.encryption === 'encrypted' ? 'text-success' : 'text-warning'
                }
              >
                {storageHealth.encryption === 'encrypted' ? 'AES-256-GCM' : tx('明文', 'Plain')}
              </Badge>
            </div>
            <div className="font-mono text-[11px] text-muted-foreground break-all">
              {storageHealth.dbPath}
            </div>
            <div className="flex items-center gap-4 pt-1 text-muted-foreground tabular-nums">
              <span>
                {tx('数据库：', 'DB: ')}
                {formatBytes(storageHealth.dbSizeBytes)}
              </span>
              <span>
                {tx('图片缓存：', 'Images: ')}
                {storageHealth.imagesCount} ({formatBytes(storageHealth.imagesSizeBytes)})
              </span>
            </div>
          </div>
        )}

        <SettingRow
          title={tx('备份与缓存维护', 'Backup & cache maintenance')}
          description={tx(
            '导出兼容 JSON 备份、导入备份或清理孤立图片缓存',
            'Export/import JSON backup or clean orphan cached images',
          )}
        >
          <Button type="button" variant="secondary" size="xs" onClick={() => void handleExport()}>
            <Download className="h-3.5 w-3.5" />
            <span>{tx('导出 JSON', 'Export')}</span>
          </Button>
          <Button type="button" variant="secondary" size="xs" asChild>
            <label className="cursor-pointer">
              <Upload className="h-3.5 w-3.5" />
              <span>{tx('导入 JSON', 'Import')}</span>
              <input type="file" accept=".json" onChange={handleImportFile} className="hidden" />
            </label>
          </Button>
          <Button
            type="button"
            variant="secondary"
            size="xs"
            onClick={() => {
              if (!isTauriRuntime()) return
              void clipmasterAPI.cleanupImageCache().then((res) => {
                void refreshStorageHealth()
                notify(
                  t('toast.cacheCleaned', {
                    count: res.deleted,
                    size: formatBytes(res.bytes),
                  }),
                  'success',
                )
              })
            }}
          >
            <Sparkles className="h-3.5 w-3.5" />
            <span>{tx('清理图片缓存', 'Clean cache')}</span>
          </Button>
        </SettingRow>

        <SettingRow
          title={tx('口令加密完整备份 (.cmbackup)', 'Encrypted full backup (.cmbackup)')}
          description={tx(
            'PBKDF2-HMAC-SHA256 + AES-256-GCM，支持连同图片、标题、模板跨设备安全迁移',
            'PBKDF2 + AES-256-GCM archive including images, titles, and templates',
          )}
        >
          <Button
            type="button"
            variant="primary"
            size="xs"
            onClick={() => setEncryptedBackupMode('export')}
          >
            <Lock className="h-3.5 w-3.5" />
            <span>{tx('加密导出', 'Export')}</span>
          </Button>
          <Button
            type="button"
            variant="outline"
            size="xs"
            onClick={() => setEncryptedBackupMode('import')}
          >
            <Upload className="h-3.5 w-3.5" />
            <span>{tx('加密恢复', 'Restore')}</span>
          </Button>
        </SettingRow>
      </SectionBlock>

      <FolderSyncSection />

      <UpdatesAndDiagnosticsSection patch={patch} />

      <SectionBlock title={tx('危险操作与关于', 'Danger Zone & About')}>
        <SettingRow
          title={tx('清理历史记录', 'Clear history')}
          description={tx(
            '清理操作仅影响当前应用历史数据，清空后无法恢复',
            'Only affects ClipMaster history; cannot be undone',
          )}
        >
          <Button
            type="button"
            variant="outline"
            size="xs"
            onClick={() => {
              void clearHistory().then(() =>
                notify(
                  tx('已清理未置顶/未收藏记录', 'Cleared unpinned & unfavorited items'),
                  'success',
                ),
              )
            }}
          >
            <Trash2 className="h-3.5 w-3.5" />
            <span>{tx('清理普通历史', 'Clear normal')}</span>
          </Button>
          <Button
            type="button"
            variant="destructive"
            size="xs"
            onClick={() => setConfirmClearDialog(true)}
          >
            {tx('清空全部', 'Clear all')}
          </Button>
        </SettingRow>

        <SettingRow
          title={`ClipMaster v${appVersion}`}
          description={tx(
            'Rust + Tauri v2 · Windows 本地优先加密剪贴板管理器',
            'Rust + Tauri v2 · Local-first encrypted clipboard manager',
          )}
        >
          <Badge variant="accent">
            <Info className="h-3 w-3" />
            <span>UI v2</span>
          </Badge>
        </SettingRow>
      </SectionBlock>

      {/* Radix Confirm Clear All Dialog */}
      <Dialog open={confirmClearDialog} onOpenChange={setConfirmClearDialog}>
        <DialogContent className="max-w-[420px] p-0 overflow-hidden">
          <DialogHeader>
            <DialogTitle>
              {tx('确认清空全部剪贴板历史？', 'Clear all clipboard history?')}
            </DialogTitle>
            <DialogDescription>
              {tx(
                '此操作将永久删除包括置顶和收藏在内的所有剪贴板记录及关联缓存，且无法撤销。',
                'This permanently deletes every item—including pinned and favorited entries—and cannot be undone.',
              )}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button type="button" variant="ghost" onClick={() => setConfirmClearDialog(false)}>
              {tx('取消', 'Cancel')}
            </Button>
            <Button
              type="button"
              variant="destructive"
              onClick={() => {
                void clearAllHistory().then(() => {
                  setConfirmClearDialog(false)
                  notify(tx('已清空全部剪贴板历史', 'Cleared all clipboard history'), 'warning')
                })
              }}
            >
              {tx('确认清空', 'Clear all')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Suspense fallback={null}>
        <EncryptedBackupModal
          mode={encryptedBackupMode}
          onClose={() => setEncryptedBackupMode(null)}
        />
      </Suspense>
    </div>
  )
}

export default RetentionAndBackupSection
