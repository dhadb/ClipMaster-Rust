import React, { useEffect, useState } from 'react'
import { AlertTriangle, Check, Download, DownloadCloud, FolderOpen, RefreshCw } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useI18n } from '@/i18n'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { formatBytes } from '@/lib/typeMeta'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import type { Settings } from '@/types/clipboard'
import { SectionBlock, SettingRow } from './SettingsPrimitives'

interface Props {
  patch: (p: Partial<Settings>) => void
}

const UpdatesAndDiagnosticsSection: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const appVersion = useClipboardStore((s) => s.appVersion)
  const updateInfo = useClipboardStore((s) => s.updateInfo)
  const updateChecking = useClipboardStore((s) => s.updateChecking)
  const updateError = useClipboardStore((s) => s.updateError)
  const updateDownload = useClipboardStore((s) => s.updateDownload)
  const updateResult = useClipboardStore((s) => s.updateResult)
  const checkForUpdates = useClipboardStore((s) => s.checkForUpdates)
  const downloadUpdate = useClipboardStore((s) => s.downloadUpdate)
  const launchInstaller = useClipboardStore((s) => s.launchInstaller)
  const notify = useClipboardStore((s) => s.notify)
  const { language } = useI18n()
  const tx = useTx()
  const [logDir, setLogDir] = useState<string | null>(null)

  useEffect(() => {
    if (!isTauriRuntime()) return
    void clipmasterAPI
      .getLogDir()
      .then(setLogDir)
      .catch(() => setLogDir(null))
  }, [])

  const updateNotes =
    updateInfo && updateInfo.available
      ? language === 'zh-CN'
        ? (updateInfo.notesZh ?? updateInfo.notesEn)
        : (updateInfo.notesEn ?? updateInfo.notesZh)
      : null

  return (
    <>
      <SectionBlock title={tx('诊断与日志', 'Diagnostics & Logs')}>
        <SettingRow
          title={tx('运行日志目录', 'Runtime log directory')}
          description={
            <span className="break-all font-mono text-[11px]">
              {logDir ?? tx('仅在桌面端运行时可用', 'Available in desktop app only')}
            </span>
          }
        >
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="secondary"
              size="xs"
              onClick={() => {
                if (!isTauriRuntime()) return
                void clipmasterAPI
                  .openLogDir()
                  .then(() => notify(tx('已打开日志目录', 'Opened log directory'), 'success'))
                  .catch((err) =>
                    notify(
                      `${tx('打开日志目录失败', 'Failed to open log directory')}: ${String(err)}`,
                      'danger',
                    ),
                  )
              }}
            >
              <FolderOpen className="h-3.5 w-3.5" />
              <span>{tx('打开日志目录', 'Open log folder')}</span>
            </Button>
            <Button
              type="button"
              variant="secondary"
              size="xs"
              onClick={() => {
                if (!isTauriRuntime()) return
                void clipmasterAPI
                  .exportDiagnostics()
                  .then((path) =>
                    notify(
                      `${tx('已导出诊断包', 'Diagnostics bundle exported')}: ${path}`,
                      'success',
                    ),
                  )
                  .catch((err) =>
                    notify(
                      `${tx('导出诊断包失败', 'Failed to export diagnostics')}: ${String(err)}`,
                      'danger',
                    ),
                  )
              }}
            >
              <Download className="h-3.5 w-3.5" />
              <span>{tx('导出诊断包', 'Export diagnostics')}</span>
            </Button>
          </div>
        </SettingRow>
      </SectionBlock>

      <SectionBlock title={tx('软件更新', 'Software Updates')}>
        <SettingRow
          title={tx('自动检查更新', 'Automatically check for updates')}
          description={tx(
            '后台按设定频率检查 GitHub Releases，发现新版本时在此提示',
            'Check GitHub Releases in the background and surface new versions here',
          )}
        >
          <Switch
            checked={settings.autoCheckUpdates}
            onCheckedChange={(v) => patch({ autoCheckUpdates: v })}
          />
        </SettingRow>

        <SettingRow
          title={tx('检查频率', 'Check frequency')}
          description={tx('自动检查更新的间隔', 'How often to check for updates')}
        >
          <Select
            value={String(settings.updateCheckIntervalHours)}
            onValueChange={(v) => patch({ updateCheckIntervalHours: Number(v) })}
            disabled={!settings.autoCheckUpdates}
          >
            <SelectTrigger className="w-36">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="6">{tx('每 6 小时', 'Every 6 hours')}</SelectItem>
              <SelectItem value="12">{tx('每 12 小时', 'Every 12 hours')}</SelectItem>
              <SelectItem value="24">{tx('每天', 'Daily')}</SelectItem>
              <SelectItem value="72">{tx('每 3 天', 'Every 3 days')}</SelectItem>
              <SelectItem value="168">{tx('每周', 'Weekly')}</SelectItem>
              {![6, 12, 24, 72, 168].includes(settings.updateCheckIntervalHours) && (
                <SelectItem value={String(settings.updateCheckIntervalHours)}>
                  {tx(
                    `${settings.updateCheckIntervalHours} 小时`,
                    `${settings.updateCheckIntervalHours}h`,
                  )}
                </SelectItem>
              )}
            </SelectContent>
          </Select>
        </SettingRow>

        <div className="space-y-3 p-4 text-[12px]">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2 font-medium text-foreground">
              <RefreshCw
                className={cn('h-4 w-4 text-muted-foreground', updateChecking && 'animate-spin')}
              />
              <span>
                {tx('当前版本', 'Current version')} v{appVersion}
              </span>
            </div>
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={updateChecking}
              onClick={() => void checkForUpdates()}
            >
              {updateChecking ? tx('检查中…', 'Checking…') : tx('检查更新', 'Check for updates')}
            </Button>
          </div>

          {updateError && (
            <div className="flex items-start gap-2 text-destructive">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span className="break-all">{updateError}</span>
            </div>
          )}

          {updateInfo && !updateInfo.available && (
            <div className="text-success">
              {tx('已是最新版本', 'You are on the latest version')}
            </div>
          )}

          {updateInfo && updateInfo.available && (
            <div className="space-y-2.5">
              <div className="flex flex-wrap items-center gap-2">
                <Badge variant="accent">v{updateInfo.latestVersion}</Badge>
                {updateInfo.publishedAt &&
                  !Number.isNaN(new Date(updateInfo.publishedAt).getTime()) && (
                    <span className="text-muted-foreground">
                      {tx('发布于', 'Published')}{' '}
                      {new Date(updateInfo.publishedAt).toLocaleString()}
                    </span>
                  )}
                {updateInfo.assetSize ? (
                  <span className="text-muted-foreground">
                    · {formatBytes(updateInfo.assetSize)}
                  </span>
                ) : null}
              </div>

              {updateNotes && (
                <div className="max-h-40 overflow-auto whitespace-pre-wrap rounded-lg border border-border bg-surface/60 p-3 text-[11.5px] leading-relaxed text-muted-foreground">
                  {updateNotes}
                </div>
              )}

              {updateDownload && updateDownload.phase === 'downloading' && (
                <div>
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
                    <div
                      className="h-full bg-primary transition-all"
                      style={{ width: `${updateDownload.percent}%` }}
                    />
                  </div>
                  <div className="mt-1 flex items-center justify-between text-[11px] tabular-nums text-muted-foreground">
                    <span>{tx('下载中', 'Downloading')}</span>
                    <span>
                      {formatBytes(updateDownload.downloaded)} /{' '}
                      {formatBytes(updateDownload.total || (updateInfo.assetSize ?? 0))} ·{' '}
                      {Math.round(updateDownload.percent)}%
                    </span>
                  </div>
                </div>
              )}

              {updateDownload?.phase === 'verifying' && (
                <div className="flex items-center gap-2 text-muted-foreground">
                  <RefreshCw className="h-3.5 w-3.5 animate-spin" />
                  <span>{tx('正在校验安装包…', 'Verifying installer…')}</span>
                </div>
              )}

              {updateDownload?.phase === 'error' && (
                <div className="break-all text-destructive">{updateDownload.message}</div>
              )}

              {updateResult ? (
                <div className="space-y-2">
                  <div
                    className={cn(
                      'flex items-center gap-2',
                      updateResult.verified ? 'text-success' : 'text-warning',
                    )}
                  >
                    <Check className="h-3.5 w-3.5" />
                    <span>
                      {updateResult.verified
                        ? tx('已下载并通过 SHA-256 校验', 'Downloaded and SHA-256 verified')
                        : tx('已下载（未找到校验文件）', 'Downloaded (checksums unavailable)')}
                    </span>
                  </div>
                  <div className="break-all font-mono text-[11px] text-muted-foreground">
                    {updateResult.path}
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {!updateInfo.isPortableAsset && (
                      <Button
                        type="button"
                        variant="primary"
                        size="sm"
                        disabled={!updateResult.verified}
                        onClick={() => void launchInstaller()}
                      >
                        <DownloadCloud className="h-3.5 w-3.5" />
                        <span>{tx('运行安装程序', 'Run installer')}</span>
                      </Button>
                    )}
                    <Button
                      type="button"
                      variant={updateInfo.isPortableAsset ? 'primary' : 'outline'}
                      size="sm"
                      onClick={() =>
                        void clipmasterAPI.showFileInFolder(updateResult.path).catch(() => {})
                      }
                    >
                      <FolderOpen className="h-3.5 w-3.5" />
                      <span>
                        {updateInfo.isPortableAsset
                          ? tx('打开目录替换便携版', 'Open folder to replace')
                          : tx('打开所在文件夹', 'Show in folder')}
                      </span>
                    </Button>
                  </div>
                  <div className="text-[11px] text-muted-foreground">
                    {updateInfo.isPortableAsset
                      ? tx(
                          '当前为便携模式：已下载便携版可执行文件，退出后替换即可完成升级。',
                          'Portable mode: replace the executable after quitting to finish upgrading.',
                        )
                      : tx(
                          '不会静默安装：运行后请按安装向导完成。',
                          'No silent install — follow the setup wizard.',
                        )}
                  </div>
                </div>
              ) : (
                <Button
                  type="button"
                  variant="primary"
                  size="sm"
                  disabled={
                    updateDownload?.phase === 'downloading' || updateDownload?.phase === 'verifying'
                  }
                  onClick={() => void downloadUpdate()}
                >
                  <Download className="h-3.5 w-3.5" />
                  <span>
                    {updateDownload?.phase === 'downloading'
                      ? tx('下载中…', 'Downloading…')
                      : updateDownload?.phase === 'verifying'
                        ? tx('校验中…', 'Verifying…')
                        : tx('下载安装包', 'Download installer')}
                  </span>
                </Button>
              )}
            </div>
          )}
        </div>
      </SectionBlock>
    </>
  )
}

export default UpdatesAndDiagnosticsSection
