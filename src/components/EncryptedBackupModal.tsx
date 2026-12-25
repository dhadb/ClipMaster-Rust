import React, { useState } from 'react'
import { Download, Lock, Upload } from 'lucide-react'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import { useClipboardStore } from '@/store/clipboardStore'
import { useTx } from '@/lib/text'
import { formatBytes } from '@/lib/typeMeta'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'

interface EncryptedBackupModalProps {
  mode: 'export' | 'import' | null
  onClose: () => void
}

const EncryptedBackupModal: React.FC<EncryptedBackupModalProps> = ({ mode, onClose }) => {
  const applyHistoryDelta = useClipboardStore((s) => s.applyHistoryDelta)
  const refreshStorageHealth = useClipboardStore((s) => s.refreshStorageHealth)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const [passphrase, setPassphrase] = useState('')
  const [confirmPassphrase, setConfirmPassphrase] = useState('')
  const [includeImages, setIncludeImages] = useState(true)
  const [importMode, setImportMode] = useState<'merge' | 'replace'>('merge')
  const [busy, setBusy] = useState(false)

  if (!mode) return null

  const resetAndClose = () => {
    setPassphrase('')
    setConfirmPassphrase('')
    onClose()
  }

  const handleExport = async () => {
    if (!isTauriRuntime() || busy) return
    if ([...passphrase].length < 6) {
      notify(tx('口令至少需要 6 个字符', 'Passphrase must be at least 6 characters'), 'warning')
      return
    }
    if (passphrase !== confirmPassphrase) {
      notify(tx('两次输入的口令不一致', 'Passphrases do not match'), 'warning')
      return
    }
    const dest = await clipmasterAPI.pickSaveCmbackup()
    if (!dest) return
    setBusy(true)
    try {
      const bytes = await clipmasterAPI.exportEncryptedBackup(dest, passphrase, includeImages)
      notify(
        tx(
          `加密备份已导出（${formatBytes(bytes)}）`,
          `Encrypted backup exported (${formatBytes(bytes)})`,
        ),
        'success',
      )
      resetAndClose()
    } catch (err) {
      notify(`${tx('导出失败', 'Export failed')}: ${String(err)}`, 'danger')
    } finally {
      setBusy(false)
    }
  }

  const handleImport = async () => {
    if (!isTauriRuntime() || busy) return
    if ([...passphrase].length < 6) {
      notify(tx('请输入至少 6 位备份口令', 'Enter a passphrase (min 6 chars)'), 'warning')
      return
    }
    const src = await clipmasterAPI.pickOpenCmbackup()
    if (!src) return
    setBusy(true)
    try {
      const res = await clipmasterAPI.importEncryptedBackup(src, passphrase, importMode)
      applyHistoryDelta(res.delta)
      if (useClipboardStore.getState().appLockStatus?.vaultUnlocked ?? true) {
        void useClipboardStore.getState().loadVaultItems()
      }
      void refreshStorageHealth()
      notify(
        tx(`已从加密备份恢复 ${res.imported} 条记录`, `Restored ${res.imported} item(s)`),
        'success',
      )
      resetAndClose()
    } catch (err) {
      notify(`${tx('恢复失败', 'Restore failed')}: ${String(err)}`, 'danger')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog open={Boolean(mode)} onOpenChange={(open) => !open && !busy && resetAndClose()}>
      <DialogContent className="max-w-[460px] p-0 overflow-hidden">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Lock className="h-4 w-4 text-primary" />
            <span>
              {mode === 'export'
                ? tx('导出加密完整备份 (.cmbackup)', 'Export Encrypted Backup (.cmbackup)')
                : tx('恢复加密完整备份 (.cmbackup)', 'Restore Encrypted Backup (.cmbackup)')}
            </span>
          </DialogTitle>
          <DialogDescription>
            {tx(
              '采用 PBKDF2-HMAC-SHA256 (600,000 次) + AES-256-GCM 加密，换电脑/重装系统可完整迁移图片、标题与模板',
              'Protected with PBKDF2-HMAC-SHA256 (600k rounds) + AES-256-GCM for safe cross-PC migration',
            )}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3.5 p-5">
          <div className="space-y-1.5">
            <label className="text-[12px] font-medium text-foreground">
              {tx('备份口令（至少 6 位，请妥善保存）', 'Passphrase (min 6 chars)')}
            </label>
            <Input
              type="password"
              autoFocus
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
              placeholder="••••••••"
            />
          </div>

          {mode === 'export' ? (
            <>
              <div className="space-y-1.5">
                <label className="text-[12px] font-medium text-foreground">
                  {tx('确认口令', 'Confirm passphrase')}
                </label>
                <Input
                  type="password"
                  value={confirmPassphrase}
                  onChange={(e) => setConfirmPassphrase(e.target.value)}
                  placeholder="••••••••"
                />
              </div>
              <label className="flex cursor-pointer items-center gap-2 text-[12px] text-foreground pt-1">
                <Checkbox
                  checked={includeImages}
                  onCheckedChange={(v) => setIncludeImages(Boolean(v))}
                />
                <span>
                  {tx('包含所有加密图片缓存（≤ 128 MB）', 'Include cached images (≤ 128 MB)')}
                </span>
              </label>
            </>
          ) : (
            <div className="flex items-center gap-4 pt-1 text-[12px]">
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="radio"
                  name="backup-mode"
                  checked={importMode === 'merge'}
                  onChange={() => setImportMode('merge')}
                />
                <span>{tx('合并到现有历史', 'Merge with existing')}</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="radio"
                  name="backup-mode"
                  checked={importMode === 'replace'}
                  onChange={() => setImportMode('replace')}
                />
                <span>{tx('覆盖现有历史', 'Replace existing')}</span>
              </label>
            </div>
          )}
        </div>

        <DialogFooter>
          <Button type="button" variant="ghost" size="sm" disabled={busy} onClick={resetAndClose}>
            {tx('取消', 'Cancel')}
          </Button>
          <Button
            type="button"
            variant="primary"
            size="sm"
            disabled={busy || passphrase.length < 6}
            onClick={() => void (mode === 'export' ? handleExport() : handleImport())}
          >
            {mode === 'export' ? (
              <Download className="h-3.5 w-3.5" />
            ) : (
              <Upload className="h-3.5 w-3.5" />
            )}
            <span>
              {busy
                ? tx('正在处理…', 'Working…')
                : mode === 'export'
                  ? tx('选择位置并导出', 'Choose File & Export')
                  : tx('选择文件并恢复', 'Choose File & Restore')}
            </span>
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default EncryptedBackupModal
