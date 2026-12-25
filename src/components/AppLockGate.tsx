import React, { useState } from 'react'
import { Fingerprint, KeyRound, Loader2, Lock, Shield } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useTx } from '@/lib/text'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'

interface Props {
  mode: 'app' | 'vault'
}

const AppLockGate: React.FC<Props> = ({ mode }) => {
  const appLockStatus = useClipboardStore((s) => s.appLockStatus)
  const unlockApp = useClipboardStore((s) => s.unlockApp)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const [pin, setPin] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const vaultRequiresPinOnly = mode === 'vault' && Boolean(appLockStatus?.vaultRequiresPinUnlock)
  const canHello =
    !vaultRequiresPinOnly &&
    Boolean(appLockStatus?.useWindowsHello && appLockStatus?.windowsHelloAvailable)
  const hasPin = Boolean(appLockStatus?.hasPin)

  const submitPin = async () => {
    if (!pin.trim() || busy) return
    setBusy(true)
    setError(null)
    try {
      await unlockApp('pin', pin.trim())
      setPin('')
      notify(tx('已解锁', 'Unlocked'), 'success')
    } catch (err) {
      setError(String(err))
    } finally {
      setBusy(false)
    }
  }

  const triggerHello = async () => {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      await unlockApp('windows-hello')
      notify(tx('已通过 Windows Hello 解锁', 'Unlocked with Windows Hello'), 'success')
    } catch (err) {
      setError(String(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div
      className={
        mode === 'app'
          ? 'fixed inset-0 z-[100] flex items-center justify-center bg-background/95 backdrop-blur-xl p-6'
          : 'flex h-full w-full items-center justify-center bg-background/80 p-6'
      }
    >
      <div className="w-full max-w-[360px] rounded-2xl border border-border-strong bg-elevated p-6 shadow-2xl space-y-5 text-center">
        <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-2xl bg-primary/15 text-primary">
          {mode === 'app' ? <Shield className="h-6 w-6" /> : <Lock className="h-6 w-6" />}
        </div>

        <div className="space-y-1">
          <h2 className="text-[16px] font-semibold text-foreground">
            {mode === 'app'
              ? tx('ClipMaster 已锁定', 'ClipMaster is Locked')
              : tx('隐私保险箱已锁定', 'Privacy Vault is Locked')}
          </h2>
          <p className="text-[12px] text-muted-foreground">
            {mode === 'app'
              ? tx(
                  '请验证 Windows Hello 或输入 PIN 码继续访问剪贴板历史',
                  'Verify with Windows Hello or your PIN to access clipboard history',
                )
              : vaultRequiresPinOnly
                ? tx(
                    'Vault 独立密钥加密已启用 — 需输入 PIN 解封（锁定后内存密钥立即擦除）',
                    'Independent Vault key encryption is active — enter your PIN to decrypt',
                  )
                : tx(
                    '保险箱条目不会出现在主历史、搜索或跨机同步中',
                    'Vault items are isolated from main history, search, and folder sync',
                  )}
          </p>
        </div>

        {canHello && (
          <Button
            type="button"
            variant="primary"
            className="w-full"
            disabled={busy}
            onClick={() => void triggerHello()}
          >
            {busy ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <Fingerprint className="h-4 w-4" />
            )}
            <span>{tx('使用 Windows Hello 解锁', 'Unlock with Windows Hello')}</span>
          </Button>
        )}

        {hasPin && (
          <div className="space-y-2.5 text-left">
            <div className="flex gap-2">
              <Input
                type="password"
                value={pin}
                onChange={(e) => setPin(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void submitPin()
                }}
                placeholder={tx('输入 PIN 码', 'Enter PIN')}
                autoFocus={!canHello}
                className="flex-1 text-center font-mono tracking-widest"
              />
              <Button
                type="button"
                variant={canHello ? 'secondary' : 'primary'}
                disabled={busy || !pin.trim()}
                onClick={() => void submitPin()}
              >
                <KeyRound className="h-4 w-4" />
                <span>{tx('解锁', 'Unlock')}</span>
              </Button>
            </div>
          </div>
        )}

        {!canHello && !hasPin && (
          <p className="text-[11.5px] text-warning">
            {tx(
              '未检测到可用的 Windows Hello 或 PIN，请在解锁设置中重新配置。',
              'No Windows Hello or PIN available. Reconfigure lock settings.',
            )}
          </p>
        )}

        {error && (
          <div className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-[11.5px] text-destructive">
            {error}
          </div>
        )}
      </div>
    </div>
  )
}

export default AppLockGate
