import React, { useEffect, useState } from 'react'
import { AlertTriangle, FolderOpen, Lock, RefreshCw, Trash2 } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type { FolderSyncScope, FolderSyncStatus, SyncDeviceInfo } from '@/types/clipboard'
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
import { Switch } from '@/components/ui/switch'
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
  const [syncFavoriteImages, setSyncFavoriteImages] = useState(
    Boolean(settings.folderSync?.syncFavoriteImages),
  )
  const [maxSyncImageKb, setMaxSyncImageKb] = useState(
    String(settings.folderSync?.maxSyncImageKb || 1024),
  )
  const [syncConfig, setSyncConfig] = useState(Boolean(settings.folderSync?.syncConfig))
  const [devices, setDevices] = useState<SyncDeviceInfo[]>([])
  const [syncBusy, setSyncBusy] = useState(false)

  const refreshDevices = () => {
    if (!isTauriRuntime()) return
    void clipmasterAPI
      .listSyncDevices()
      .then(setDevices)
      .catch(() => {})
  }

  useEffect(() => {
    if (!isTauriRuntime()) return
    void clipmasterAPI
      .getSyncStatus()
      .then((st) => {
        setSyncStatus(st)
        setSyncDir(st.syncDir)
        setSyncScope(st.scope)
        setSyncInterval(String(st.intervalMinutes))
        if (typeof st.syncConfig === 'boolean') setSyncConfig(st.syncConfig)
      })
      .catch(() => {})
    refreshDevices()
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
        syncFavoriteImages,
        maxSyncImageKb: Number(maxSyncImageKb) || 1024,
        syncConfig,
      })
      setSyncStatus(next)
      setSyncPassphrase('')
      refreshDevices()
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

          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-foreground/[0.02] px-3 py-2">
            <div className="space-y-0.5">
              <div className="text-[12px] font-medium text-foreground">
                {tx('同步收藏/置顶的小体积图片', 'Sync favorited small images')}
              </div>
              <div className="text-[11px] text-muted-foreground">
                {tx(
                  '按内容哈希增量加密存入 blobs/*.cmblob，自动清理 7 天前孤儿块',
                  'Content-addressed AES-GCM blobs in blobs/*.cmblob with 7-day orphan cleanup',
                )}
              </div>
            </div>
            <div className="flex items-center gap-2">
              <Select value={maxSyncImageKb} onValueChange={setMaxSyncImageKb}>
                <SelectTrigger className="w-24 h-7 text-[11px]">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="256">256 KB</SelectItem>
                  <SelectItem value="512">512 KB</SelectItem>
                  <SelectItem value="1024">1 MB</SelectItem>
                  <SelectItem value="2048">2 MB</SelectItem>
                  <SelectItem value="4096">4 MB</SelectItem>
                </SelectContent>
              </Select>
              <Switch checked={syncFavoriteImages} onCheckedChange={setSyncFavoriteImages} />
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-foreground/[0.02] px-3 py-2">
            <div className="space-y-0.5">
              <div className="text-[12px] font-medium text-foreground">
                {tx('同步规则与粘贴配置（不含本地脚本/PIN）', 'Sync rules & paste configs')}
              </div>
              <div className="text-[11px] text-muted-foreground">
                {tx(
                  '加密同步自定义脱敏规则、自动规则、转换链与按进程粘贴规则；自动排除本地脚本、口令与热键',
                  'Encrypts custom redactor rules, copy rules, transform chains, and per-app paste rules',
                )}
              </div>
            </div>
            <Switch checked={syncConfig} onCheckedChange={setSyncConfig} />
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

        {devices.length > 0 && (
          <div className="space-y-1.5 pt-1">
            <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
              <span>{tx('已同步设备快照', 'Synced Device Snapshots')}</span>
              <button
                type="button"
                className="text-primary hover:underline normal-case font-normal"
                onClick={refreshDevices}
              >
                {tx('刷新', 'Refresh')}
              </button>
            </div>
            <div className="divide-y divide-border rounded-lg border border-border">
              {devices.map((dev) => (
                <div
                  key={dev.deviceId}
                  className="flex items-center justify-between gap-2 px-3 py-1.5 text-[11.5px]"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <code className="font-mono text-foreground">{dev.deviceId}</code>
                    {dev.isSelf && <Badge variant="accent">{tx('本机', 'This device')}</Badge>}
                    <span className="text-muted-foreground tabular-nums">
                      {(dev.sizeBytes / 1024).toFixed(1)} KB
                    </span>
                    {dev.modifiedAt && (
                      <span className="text-muted-foreground/80 truncate hidden sm:inline">
                        {new Date(dev.modifiedAt).toLocaleString()}
                      </span>
                    )}
                  </div>
                  {!dev.isSelf && (
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-xs"
                      title={tx('清理离线设备快照', 'Delete offline snapshot')}
                      onClick={() => {
                        void clipmasterAPI
                          .deleteSyncDeviceSnapshot(dev.deviceId)
                          .then((next) => {
                            setDevices(next)
                            notify(tx('已删除旧设备快照', 'Removed peer snapshot'), 'success')
                          })
                          .catch((err) => notify(String(err), 'danger'))
                      }}
                    >
                      <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
                    </Button>
                  )}
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </SectionBlock>
  )
}

export default FolderSyncSection
