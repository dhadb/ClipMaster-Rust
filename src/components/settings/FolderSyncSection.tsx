import React, { useEffect, useState } from 'react'
import { AlertTriangle, FolderOpen, Lock, RefreshCw } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type { FolderSyncScope, FolderSyncStatus } from '@/types/clipboard'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { SectionBlock } from './SettingsPrimitives'

const FolderSyncSection: React.FC = () => {
  const settings = useClipboardStore((s) => s.settings)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()
  const [syncStatus, setSyncStatus] = useState<FolderSyncStatus | null>(null)
  const [syncDir, setSyncDir] = useState(settings.folderSync?.syncDir || '')
  const [syncPassphrase, setSyncPassphrase] = useState('')
  const [syncScope, setSyncScope] = useState<FolderSyncScope>(
    settings.folderSync?.scope || 'favorites-and-templates',
  )
  const [syncInterval, setSyncInterval] = useState(
    String(settings.folderSync?.intervalMinutes || 5),
  )
  const [syncBusy, setSyncBusy] = useState(false)

  useEffect(() => {
    if (!isTauriRuntime()) return
    void clipmasterAPI
      .getSyncStatus()
      .then((st) => {
        setSyncStatus(st)
        setSyncDir(st.syncDir)
        setSyncScope(st.scope)
        setSyncInterval(String(st.intervalMinutes))
      })
      .catch(() => {})
  }, [])

  const handleSaveFolderSync = async () => {
    if (!isTauriRuntime()) {
      notify(tx('仅在桌面端运行时可用', 'Available in desktop app only'), 'warning')
      return
    }
    const dir = syncDir.trim()
    if (!dir) {
      notify(tx('请先选择同步目录', 'Please choose a sync directory first'), 'warning')
      return
    }
    const trimmedPass = syncPassphrase.trim()
    if (!trimmedPass && !syncStatus?.hasPassphrase) {
      notify(tx('首次启用需设置同步口令', 'Passphrase is required for initial setup'), 'warning')
      return
    }
    if (trimmedPass && [...trimmedPass].length < 6) {
      notify(
        tx('同步口令至少需要 6 个字符', 'Sync passphrase must be at least 6 characters'),
        'warning',
      )
      return
    }
    setSyncBusy(true)
    try {
      const next = await clipmasterAPI.configureFolderSync({
        syncDir: dir,
        passphrase: trimmedPass || undefined,
        scope: syncScope,
        intervalMinutes: Number(syncInterval) || 5,
      })
      setSyncStatus(next)
      setSyncPassphrase('')
      notify(
        tx('加密文件夹同步已启用并完成首次同步', 'Encrypted folder sync enabled and synced'),
        'success',
      )
    } catch (err) {
      notify(`${tx('同步配置失败', 'Sync setup failed')}: ${String(err)}`, 'danger')
      void clipmasterAPI
        .getSyncStatus()
        .then(setSyncStatus)
        .catch(() => {})
    } finally {
      setSyncBusy(false)
    }
  }

  const handleRunFolderSync = async () => {
    if (!isTauriRuntime()) return
    setSyncBusy(true)
    try {
      const next = await clipmasterAPI.runFolderSync()
      setSyncStatus(next)
      notify(
        tx(
          `同步完成：已同步 ${next.syncedItems} 条，发现 ${next.remoteDevices} 台远端设备`,
          `Synced ${next.syncedItems} item(s) across ${next.remoteDevices} remote device(s)`,
        ),
        'success',
      )
    } catch (err) {
      notify(`${tx('同步失败', 'Sync failed')}: ${String(err)}`, 'danger')
      void clipmasterAPI
        .getSyncStatus()
        .then(setSyncStatus)
        .catch(() => {})
    } finally {
      setSyncBusy(false)
    }
  }

  const handleDisableFolderSync = async () => {
    if (!isTauriRuntime()) return
    setSyncBusy(true)
    try {
      const next = await clipmasterAPI.disableFolderSync(false)
      setSyncStatus(next)
      notify(tx('已暂停文件夹同步', 'Folder sync disabled'), 'neutral')
    } catch (err) {
      notify(`${tx('停用失败', 'Disable failed')}: ${String(err)}`, 'danger')
    } finally {
      setSyncBusy(false)
    }
  }

  return (
    <SectionBlock
      title={tx('端到端加密文件夹同步（零云端）', 'Encrypted Folder Sync (Zero-Cloud)')}
    >
      <div className="space-y-3 p-4 text-[12px]">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="text-[11.5px] leading-relaxed text-muted-foreground">
            {tx(
              '将每台设备的加密快照写入本地同步文件夹（如 OneDrive、Syncthing、Dropbox 或 NAS），不开放任何端口。',
              'Writes per-device AES-256-GCM snapshots into any local synced folder (OneDrive, Syncthing, Dropbox, NAS) with zero open ports.',
            )}
          </div>
          <Badge variant={syncStatus?.enabled ? 'accent' : 'secondary'}>
            {syncStatus?.enabled ? tx('已启用', 'Enabled') : tx('未启用', 'Disabled')}
          </Badge>
        </div>

        <div className="grid grid-cols-1 gap-2.5">
          <div className="flex gap-2">
            <Input
              value={syncDir}
              onChange={(e) => setSyncDir(e.target.value)}
              placeholder={tx(
                '同步文件夹路径（例如 D:\\OneDrive\\ClipMasterSync）',
                'Sync folder path (e.g. D:\\OneDrive\\ClipMasterSync)',
              )}
              className="flex-1 font-mono text-[11.5px]"
            />
            <Button
              type="button"
              variant="secondary"
              size="sm"
              disabled={syncBusy}
              onClick={() => {
                if (!isTauriRuntime()) return
                void clipmasterAPI.pickDirectory().then((dir) => {
                  if (dir) setSyncDir(dir)
                })
              }}
            >
              <FolderOpen className="h-3.5 w-3.5" />
              <span>{tx('浏览', 'Browse')}</span>
            </Button>
          </div>

          <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
            <Input
              type="password"
              value={syncPassphrase}
              onChange={(e) => setSyncPassphrase(e.target.value)}
              placeholder={
                syncStatus?.hasPassphrase
                  ? tx('留空保持当前口令', 'Leave blank to keep passphrase')
                  : tx('设置多端共用同步口令', 'Shared sync passphrase')
              }
              className="sm:col-span-1"
            />
            <Select value={syncScope} onValueChange={(v) => setSyncScope(v as FolderSyncScope)}>
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="favorites-and-templates">
                  {tx('仅置顶、收藏与模板', 'Pinned, favorites & templates')}
                </SelectItem>
                <SelectItem value="all-text">
                  {tx('全部文本历史（不含图片/文件）', 'All text (no images/files)')}
                </SelectItem>
              </SelectContent>
            </Select>
            <Select value={syncInterval} onValueChange={setSyncInterval}>
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="1">{tx('每 1 分钟', 'Every 1 min')}</SelectItem>
                <SelectItem value="5">{tx('每 5 分钟', 'Every 5 min')}</SelectItem>
                <SelectItem value="15">{tx('每 15 分钟', 'Every 15 min')}</SelectItem>
                <SelectItem value="30">{tx('每 30 分钟', 'Every 30 min')}</SelectItem>
                <SelectItem value="60">{tx('每 60 分钟', 'Every 60 min')}</SelectItem>
              </SelectContent>
            </Select>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            variant="primary"
            size="xs"
            disabled={syncBusy}
            onClick={() => void handleSaveFolderSync()}
          >
            <Lock className="h-3.5 w-3.5" />
            <span>
              {syncStatus?.enabled
                ? tx('保存配置并同步', 'Save & sync')
                : tx('启用并首次同步', 'Enable & sync')}
            </span>
          </Button>
          <Button
            type="button"
            variant="secondary"
            size="xs"
            disabled={syncBusy || !syncStatus?.enabled}
            onClick={() => void handleRunFolderSync()}
          >
            <RefreshCw className={cn('h-3.5 w-3.5', syncBusy && 'animate-spin')} />
            <span>{tx('立即同步', 'Sync now')}</span>
          </Button>
          {syncStatus?.enabled && (
            <Button
              type="button"
              variant="ghost"
              size="xs"
              disabled={syncBusy}
              onClick={() => void handleDisableFolderSync()}
            >
              <span>{tx('停用', 'Disable')}</span>
            </Button>
          )}
        </div>

        {syncStatus && (syncStatus.deviceId || syncStatus.lastSyncAt || syncStatus.lastError) && (
          <div className="space-y-1 rounded-lg border border-border bg-surface/60 px-3 py-2 text-[11px] text-muted-foreground">
            <div className="flex flex-wrap gap-x-4 gap-y-1 tabular-nums">
              {syncStatus.deviceId && (
                <span>
                  {tx('本机 ID：', 'Device: ')}
                  <code className="font-mono text-foreground">{syncStatus.deviceId}</code>
                </span>
              )}
              <span>
                {tx('远端设备：', 'Remote devices: ')}
                {syncStatus.remoteDevices}
              </span>
              <span>
                {tx('已同步条目：', 'Synced items: ')}
                {syncStatus.syncedItems}
              </span>
              {syncStatus.lastSyncAt && (
                <span>
                  {tx('上次同步：', 'Last sync: ')}
                  {new Date(syncStatus.lastSyncAt).toLocaleString()}
                </span>
              )}
            </div>
            {syncStatus.lastError && (
              <div className="flex items-start gap-1.5 text-destructive">
                <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span className="break-all">{syncStatus.lastError}</span>
              </div>
            )}
          </div>
        )}
      </div>
    </SectionBlock>
  )
}

export default FolderSyncSection
