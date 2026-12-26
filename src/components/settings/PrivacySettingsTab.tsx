import React, { useState } from 'react'
import { Flame, Lock, Plus, X } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type { Settings } from '@/types/clipboard'
import { useTx } from '@/lib/text'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { SectionBlock, SettingRow } from './SettingsPrimitives'

interface Props {
  patch: (p: Partial<Settings>) => void
}

const PrivacySettingsTab: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const appLockStatus = useClipboardStore((s) => s.appLockStatus)
  const setAppLockStatus = useClipboardStore((s) => s.setAppLockStatus)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()
  const [newBlockedApp, setNewBlockedApp] = useState('')
  const [newBlockedDomain, setNewBlockedDomain] = useState('')
  const [newBlockedTitle, setNewBlockedTitle] = useState('')
  const [newIgnoredRegex, setNewIgnoredRegex] = useState('')
  const [newRuleName, setNewRuleName] = useState('')
  const [newRulePattern, setNewRulePattern] = useState('')
  const [newRuleReplacement, setNewRuleReplacement] = useState('[REDACTED]')
  const [pinDraft, setPinDraft] = useState('')
  const [lockBusy, setLockBusy] = useState(false)

  const saveAppLock = async (overrides?: {
    enabled?: boolean
    useWindowsHello?: boolean
    idleMinutes?: number
    lockOnSessionLock?: boolean
    vaultOnly?: boolean
    vaultAllowWindowsHello?: boolean
    includePin?: boolean
  }) => {
    if (!isTauriRuntime()) {
      notify(tx('仅在桌面端运行时可用', 'Available in desktop app only'), 'warning')
      return
    }
    const nextPin = overrides?.includePin ? pinDraft.trim() || undefined : undefined
    const nextEnabled =
      overrides?.enabled ?? (nextPin ? true : (appLockStatus?.enabled ?? settings.appLockEnabled))
    setLockBusy(true)
    try {
      const next = await clipmasterAPI.configureAppLock({
        enabled: nextEnabled,
        pin: nextPin,
        useWindowsHello:
          overrides?.useWindowsHello ??
          appLockStatus?.useWindowsHello ??
          settings.appLockUseWindowsHello,
        idleMinutes:
          overrides?.idleMinutes ?? appLockStatus?.idleMinutes ?? settings.appLockIdleMinutes,
        lockOnSessionLock:
          overrides?.lockOnSessionLock ??
          appLockStatus?.lockOnSessionLock ??
          settings.appLockOnSessionLock,
        vaultOnly: overrides?.vaultOnly ?? appLockStatus?.vaultOnly ?? settings.appLockVaultOnly,
        vaultAllowWindowsHello:
          overrides?.vaultAllowWindowsHello ??
          appLockStatus?.vaultAllowWindowsHello ??
          settings.vaultAllowWindowsHello ??
          false,
      })
      setAppLockStatus(next)
      setPinDraft('')
      notify(tx('应用锁配置已更新', 'App lock settings updated'), 'success')
    } catch (err) {
      notify(`${tx('配置失败', 'Failed')}: ${String(err)}`, 'danger')
    } finally {
      setLockBusy(false)
    }
  }

  const addBlockedApp = () => {
    const clean = newBlockedApp.trim()
    if (!clean) return
    if (!settings.blockedApplications.includes(clean)) {
      patch({ blockedApplications: [...settings.blockedApplications, clean] })
    }
    setNewBlockedApp('')
  }

  const addBlockedDomain = () => {
    const clean = newBlockedDomain
      .trim()
      .toLowerCase()
      .replace(/^https?:\/\//, '')
      .split(/[/?#]/)[0]
      .replace(/^\*\./, '')
    if (!clean) return
    const list = settings.blockedDomains ?? []
    if (!list.includes(clean)) {
      patch({ blockedDomains: [...list, clean] })
    }
    setNewBlockedDomain('')
  }

  const addBlockedTitle = () => {
    const clean = newBlockedTitle.trim()
    if (!clean) return
    const list = settings.blockedWindowTitles ?? []
    if (!list.includes(clean)) {
      patch({ blockedWindowTitles: [...list, clean] })
    }
    setNewBlockedTitle('')
  }

  const validatePattern = async (pattern: string): Promise<string | null> => {
    if ([...pattern].length > 240) {
      return tx('正则表达式最长 240 个字符', 'Pattern exceeds 240 character limit')
    }
    if (isTauriRuntime()) {
      try {
        await clipmasterAPI.validateRegex(pattern)
        return null
      } catch (err) {
        return String(err)
      }
    }
    try {
      new RegExp(pattern)
    } catch (err) {
      return String(err)
    }
    if (/\(\?[=!<]|\\[1-9]/.test(pattern)) {
      return tx(
        'Rust regex 不支持环视断言或反向引用',
        'Lookaround and backreferences are not supported by Rust regex',
      )
    }
    return null
  }

  const addIgnoredRegex = async () => {
    const clean = newIgnoredRegex.trim()
    if (!clean) return
    const err = await validatePattern(clean)
    if (err) {
      notify(`${tx('正则表达式语法无效', 'Invalid regular expression')}: ${err}`, 'warning')
      return
    }
    if (!settings.ignoredPatterns.includes(clean)) {
      patch({ ignoredPatterns: [...settings.ignoredPatterns, clean] })
    }
    setNewIgnoredRegex('')
  }

  const addCustomRedactorRule = async () => {
    const name = newRuleName.trim()
    const pattern = newRulePattern.trim()
    const replacement = newRuleReplacement.trim() || '[REDACTED]'
    if (!name || !pattern) return
    const existing = settings.redactorRules.customRules ?? []
    if (existing.length >= 32) {
      notify(tx('自定义脱敏规则最多 32 条', 'Maximum 32 custom redactor rules'), 'warning')
      return
    }
    const err = await validatePattern(pattern)
    if (err) {
      notify(
        `${tx('自定义脱敏规则正则无效', 'Invalid redactor regular expression')}: ${err}`,
        'warning',
      )
      return
    }
    patch({
      redactorRules: {
        ...settings.redactorRules,
        customRules: [
          ...existing,
          { id: `${Date.now()}`, name, pattern, replacement, enabled: true },
        ],
      },
    })
    setNewRuleName('')
    setNewRulePattern('')
    setNewRuleReplacement('[REDACTED]')
  }

  return (
    <div className="space-y-5 animate-in fade-in-0 duration-150">
      <SectionBlock title={tx('敏感内容拦截', 'Sensitive Content Guard')}>
        <SettingRow
          title={tx('自动跳过敏感内容', 'Automatically skip sensitive content')}
          description={tx(
            '在落盘前自动拦截密码、Token、私钥、银行卡号与身份证号',
            'Block passwords, API tokens, private keys, payment cards, and ID numbers before saving',
          )}
        >
          <Switch
            checked={settings.ignoreSensitive}
            onCheckedChange={(v) => patch({ ignoreSensitive: v })}
          />
        </SettingRow>

        {settings.ignoreSensitive && (
          <div className="bg-foreground/[0.015] px-4 py-3 flex flex-wrap items-center gap-6">
            {[
              {
                key: 'credentials' as const,
                label: tx('凭据 / API Key / JWT', 'Credentials / API Keys / JWT'),
              },
              {
                key: 'paymentCards' as const,
                label: tx('银行卡号（Luhn 校验）', 'Payment cards (Luhn)'),
              },
              {
                key: 'identityNumbers' as const,
                label: tx('18 位身份证号校验', '18-digit ID numbers'),
              },
            ].map((rule) => (
              <label
                key={rule.key}
                className="flex cursor-pointer items-center gap-2 text-[12px] text-foreground"
              >
                <Checkbox
                  checked={settings.sensitiveRules[rule.key]}
                  onCheckedChange={(v) =>
                    patch({
                      sensitiveRules: { ...settings.sensitiveRules, [rule.key]: Boolean(v) },
                    })
                  }
                />
                <span>{rule.label}</span>
              </label>
            ))}
          </div>
        )}
      </SectionBlock>

      <SectionBlock title={tx('黑名单与忽略规则', 'Blocklist & Ignore Rules')}>
        <div className="p-4 space-y-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {tx('应用黑名单', 'Blocked applications')}
            </div>
            <div className="text-[11.5px] text-muted-foreground">
              {tx(
                '阻止来自以下应用的剪贴板内容进入历史',
                'Ignore clipboard updates from these apps',
              )}
            </div>
          </div>
          <div className="flex gap-2">
            <Input
              value={newBlockedApp}
              onChange={(e) => setNewBlockedApp(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && addBlockedApp()}
              placeholder={tx(
                '如：KeePass、1Password、Bitwarden',
                'e.g. KeePass, 1Password, Bitwarden',
              )}
              className="flex-1"
            />
            <Button type="button" variant="secondary" size="sm" onClick={addBlockedApp}>
              <Plus className="h-3.5 w-3.5" />
              <span>{tx('添加', 'Add')}</span>
            </Button>
          </div>
          {settings.blockedApplications.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {settings.blockedApplications.map((app) => (
                <Badge key={app} variant="secondary" className="py-1 pl-2 pr-1">
                  <span>{app}</span>
                  <button
                    type="button"
                    onClick={() =>
                      patch({
                        blockedApplications: settings.blockedApplications.filter((a) => a !== app),
                      })
                    }
                    className="rounded p-0.5 hover:bg-foreground/10"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </Badge>
              ))}
            </div>
          )}
        </div>

        <div className="p-4 space-y-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {tx('域名黑名单（基于 SourceURL）', 'Blocked domains (SourceURL)')}
            </div>
            <div className="text-[11.5px] text-muted-foreground">
              {tx(
                '仅跳过指定网页域名下的复制（含子域名），无需拉黑整个浏览器',
                'Skip copies originating from these web domains without blocking the whole browser',
              )}
            </div>
          </div>
          <div className="flex gap-2">
            <Input
              value={newBlockedDomain}
              onChange={(e) => setNewBlockedDomain(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && addBlockedDomain()}
              placeholder={tx('如：bank.com、1password.com', 'e.g. bank.com, 1password.com')}
              className="flex-1 font-mono"
            />
            <Button type="button" variant="secondary" size="sm" onClick={addBlockedDomain}>
              <Plus className="h-3.5 w-3.5" />
              <span>{tx('添加', 'Add')}</span>
            </Button>
          </div>
          {(settings.blockedDomains?.length ?? 0) > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {(settings.blockedDomains ?? []).map((domain) => (
                <Badge key={domain} variant="secondary" className="py-1 pl-2 pr-1 font-mono">
                  <span>{domain}</span>
                  <button
                    type="button"
                    onClick={() =>
                      patch({
                        blockedDomains: (settings.blockedDomains ?? []).filter((d) => d !== domain),
                      })
                    }
                    className="rounded p-0.5 hover:bg-foreground/10"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </Badge>
              ))}
            </div>
          )}
        </div>

        <div className="p-4 space-y-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {tx('窗口标题黑名单', 'Blocked window titles')}
            </div>
            <div className="text-[11.5px] text-muted-foreground">
              {tx(
                '当前台窗口标题包含以下关键词时自动跳过记录',
                'Skip recording when the foreground window title contains these keywords',
              )}
            </div>
          </div>
          <div className="flex gap-2">
            <Input
              value={newBlockedTitle}
              onChange={(e) => setNewBlockedTitle(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && addBlockedTitle()}
              placeholder={tx('如：网银、Bitwarden、InPrivate', 'e.g. Banking, Bitwarden')}
              className="flex-1"
            />
            <Button type="button" variant="secondary" size="sm" onClick={addBlockedTitle}>
              <Plus className="h-3.5 w-3.5" />
              <span>{tx('添加', 'Add')}</span>
            </Button>
          </div>
          {(settings.blockedWindowTitles?.length ?? 0) > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {(settings.blockedWindowTitles ?? []).map((title) => (
                <Badge key={title} variant="secondary" className="py-1 pl-2 pr-1">
                  <span>{title}</span>
                  <button
                    type="button"
                    onClick={() =>
                      patch({
                        blockedWindowTitles: (settings.blockedWindowTitles ?? []).filter(
                          (t) => t !== title,
                        ),
                      })
                    }
                    className="rounded p-0.5 hover:bg-foreground/10"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </Badge>
              ))}
            </div>
          )}
        </div>

        <div className="p-4 space-y-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {tx('自定义忽略规则（正则表达式）', 'Custom ignore regex rules')}
            </div>
            <div className="text-[11.5px] text-muted-foreground">
              {tx(
                '匹配到的剪贴板文本将被静默跳过',
                'Clipboard text matching any pattern is skipped',
              )}
            </div>
          </div>
          <div className="flex gap-2">
            <Input
              value={newIgnoredRegex}
              onChange={(e) => setNewIgnoredRegex(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void addIgnoredRegex()
              }}
              placeholder={tx(
                '输入正则表达式，例如 ^INTERNAL_SECRET_',
                'Regex pattern, e.g. ^INTERNAL_SECRET_',
              )}
              className="flex-1 font-mono"
            />
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => void addIgnoredRegex()}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>{tx('添加', 'Add')}</span>
            </Button>
          </div>
          {settings.ignoredPatterns.length > 0 && (
            <div className="space-y-1.5">
              {settings.ignoredPatterns.map((pat) => (
                <div
                  key={pat}
                  className="flex items-center justify-between rounded-md border border-border bg-foreground/[0.02] px-3 py-1.5 font-mono text-[11.5px] text-muted-foreground"
                >
                  <span className="truncate">{pat}</span>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    onClick={() =>
                      patch({
                        ignoredPatterns: settings.ignoredPatterns.filter((p) => p !== pat),
                      })
                    }
                  >
                    <X className="h-3 w-3" />
                  </Button>
                </div>
              ))}
            </div>
          )}
        </div>
        <div className="p-4 space-y-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {tx('自定义脱敏规则（正则替换）', 'Custom redaction rules')}
            </div>
            <div className="text-[11.5px] text-muted-foreground">
              {tx(
                '如公司内网域名、工号或订单号；会在一键脱敏和截图 OCR 检测中生效',
                'Redact custom IDs, internal domains, or order numbers in text and screenshots',
              )}
            </div>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
            <Input
              value={newRuleName}
              onChange={(e) => setNewRuleName(e.target.value)}
              placeholder={tx('规则名（如：工号）', 'Name (e.g. Employee ID)')}
            />
            <Input
              value={newRulePattern}
              onChange={(e) => setNewRulePattern(e.target.value)}
              placeholder={tx('正则（如：EMP-\\d{5}）', 'Regex (e.g. EMP-\\d{5})')}
              className="font-mono"
            />
            <div className="flex gap-1.5">
              <Input
                value={newRuleReplacement}
                onChange={(e) => setNewRuleReplacement(e.target.value)}
                placeholder="[REDACTED]"
                className="font-mono flex-1"
              />
              <Button
                type="button"
                variant="secondary"
                size="sm"
                onClick={() => void addCustomRedactorRule()}
              >
                <Plus className="h-3.5 w-3.5" />
              </Button>
            </div>
          </div>
          {(settings.redactorRules.customRules?.length ?? 0) > 0 && (
            <div className="space-y-1.5">
              {(settings.redactorRules.customRules ?? []).map((rule) => (
                <div
                  key={rule.id}
                  className="flex items-center justify-between gap-2 rounded-md border border-border bg-foreground/[0.02] px-3 py-1.5 text-[11.5px]"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <Switch
                      checked={rule.enabled}
                      onCheckedChange={(v) =>
                        patch({
                          redactorRules: {
                            ...settings.redactorRules,
                            customRules: (settings.redactorRules.customRules ?? []).map((r) =>
                              r.id === rule.id ? { ...r, enabled: v } : r,
                            ),
                          },
                        })
                      }
                    />
                    <span className="font-medium text-foreground shrink-0">{rule.name}</span>
                    <span className="truncate font-mono text-muted-foreground">
                      {rule.pattern} → {rule.replacement}
                    </span>
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    onClick={() =>
                      patch({
                        redactorRules: {
                          ...settings.redactorRules,
                          customRules: (settings.redactorRules.customRules ?? []).filter(
                            (r) => r.id !== rule.id,
                          ),
                        },
                      })
                    }
                  >
                    <X className="h-3 w-3" />
                  </Button>
                </div>
              ))}
            </div>
          )}
        </div>
      </SectionBlock>

      <SectionBlock title={tx('系统剪贴板定时清空（阅后即焚）', 'Auto-Clear System Clipboard')}>
        <SettingRow
          title={
            <span className="inline-flex items-center gap-1.5">
              <Flame className="h-3.5 w-3.5 text-warning" />
              <span>{tx('复制验证码后自动清空系统剪贴板', 'Auto-clear OTP from clipboard')}</span>
            </span>
          }
          description={tx(
            '若期间未复制新内容，倒计时结束自动执行 EmptyClipboard()',
            'Clears the OS clipboard when untouched for the configured window',
          )}
        >
          <Select
            value={String(settings.autoClearOtpSeconds ?? 30)}
            onValueChange={(v) => patch({ autoClearOtpSeconds: Number(v) })}
          >
            <SelectTrigger className="w-32">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="0">{tx('关闭', 'Off')}</SelectItem>
              <SelectItem value="15">15s</SelectItem>
              <SelectItem value="30">30s</SelectItem>
              <SelectItem value="60">60s</SelectItem>
              <SelectItem value="120">2 min</SelectItem>
            </SelectContent>
          </Select>
        </SettingRow>
        <SettingRow
          title={tx('脱敏复制后自动清空系统剪贴板', 'Auto-clear redacted copies')}
          description={tx(
            '通过脱敏弹窗或全局脱敏热键复制后倒计时清空',
            'Clear OS clipboard after copying redacted output',
          )}
        >
          <Select
            value={String(settings.autoClearRedactedSeconds ?? 60)}
            onValueChange={(v) => patch({ autoClearRedactedSeconds: Number(v) })}
          >
            <SelectTrigger className="w-32">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="0">{tx('关闭', 'Off')}</SelectItem>
              <SelectItem value="30">30s</SelectItem>
              <SelectItem value="60">60s</SelectItem>
              <SelectItem value="120">2 min</SelectItem>
              <SelectItem value="300">5 min</SelectItem>
            </SelectContent>
          </Select>
        </SettingRow>
      </SectionBlock>

      <SectionBlock
        title={tx('Windows Hello / PIN 应用锁与隐私保险箱', 'App Lock & Privacy Vault')}
      >
        <SettingRow
          title={
            <span className="inline-flex items-center gap-1.5">
              <Lock className="h-3.5 w-3.5 text-primary" />
              <span>{tx('启用应用锁保护', 'Enable app / vault lock')}</span>
            </span>
          }
          description={tx(
            '保护离席时的历史记录与加密保险箱（使用 Windows Hello 或本地 PBKDF2 PIN 校验）',
            'Protect history and vault with Windows Hello or a PBKDF2-hashed local PIN',
          )}
        >
          <Switch
            checked={appLockStatus?.enabled ?? settings.appLockEnabled}
            disabled={lockBusy}
            onCheckedChange={(v) => void saveAppLock({ enabled: v, includePin: v })}
          />
        </SettingRow>
        <SettingRow
          title={tx('优先使用 Windows Hello', 'Use Windows Hello')}
          description={
            appLockStatus?.windowsHelloAvailable
              ? tx('检测到本机支持 Windows Hello', 'Windows Hello is available on this device')
              : tx('本机未启用 Windows Hello，建议使用 PIN 码', 'Unavailable — set a fallback PIN')
          }
        >
          <Switch
            checked={appLockStatus?.useWindowsHello ?? settings.appLockUseWindowsHello}
            disabled={lockBusy}
            onCheckedChange={(v) => void saveAppLock({ useWindowsHello: v })}
          />
        </SettingRow>
        <SettingRow
          title={tx('仅锁定隐私保险箱（主历史免解锁）', 'Lock vault only (keep main history open)')}
          description={tx(
            '开启后仅“保险箱”标签页需要验证身份，日常快速粘贴不受影响',
            'Only the Vault tab requires verification; normal history stays immediately accessible',
          )}
        >
          <Switch
            checked={appLockStatus?.vaultOnly ?? settings.appLockVaultOnly}
            disabled={lockBusy}
            onCheckedChange={(v) => void saveAppLock({ vaultOnly: v })}
          />
        </SettingRow>
        <SettingRow
          title={tx('允许 Windows Hello 便捷解锁保险箱', 'Allow Windows Hello to unlock Vault key')}
          description={tx(
            '默认关闭。关闭时 Vault 独立密钥（CMVT1）仅由 PIN 解封，实现严格离线隔离；开启会保存一份 DPAPI 封装副本。',
            'Off by default for strict offline isolation (CMVT1 Vault key unwrapped by PIN only). Enabling stores a DPAPI-wrapped copy.',
          )}
        >
          <Switch
            checked={
              appLockStatus?.vaultAllowWindowsHello ?? settings.vaultAllowWindowsHello ?? false
            }
            disabled={lockBusy || !(appLockStatus?.vaultCryptoActive ?? false)}
            onCheckedChange={(v) => void saveAppLock({ vaultAllowWindowsHello: v })}
          />
        </SettingRow>
        <SettingRow
          title={tx('Windows 锁屏（Win+L）时自动锁定', 'Auto-lock on Windows session lock')}
          description={tx(
            '监听 WTS_SESSION_LOCK 事件自动锁屏',
            'Locks immediately when Win+L is pressed',
          )}
        >
          <Switch
            checked={appLockStatus?.lockOnSessionLock ?? settings.appLockOnSessionLock}
            disabled={lockBusy}
            onCheckedChange={(v) => void saveAppLock({ lockOnSessionLock: v })}
          />
        </SettingRow>
        <SettingRow title={tx('闲置自动锁定', 'Idle auto-lock')}>
          <Select
            value={String(appLockStatus?.idleMinutes ?? settings.appLockIdleMinutes)}
            onValueChange={(v) => void saveAppLock({ idleMinutes: Number(v) })}
          >
            <SelectTrigger className="w-32">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="0">{tx('从不', 'Never')}</SelectItem>
              <SelectItem value="5">5 min</SelectItem>
              <SelectItem value="15">15 min</SelectItem>
              <SelectItem value="30">30 min</SelectItem>
              <SelectItem value="60">60 min</SelectItem>
            </SelectContent>
          </Select>
        </SettingRow>
        <div className="p-4 flex items-center gap-2">
          <Input
            type="password"
            value={pinDraft}
            onChange={(e) => setPinDraft(e.target.value)}
            placeholder={
              appLockStatus?.hasPin
                ? tx('输入新 PIN 码（4-32 位）以更换', 'New PIN (4-32 chars) to replace')
                : tx('设置本地 PIN 码（4-32 位）', 'Set local PIN (4-32 chars)')
            }
            className="flex-1 font-mono"
          />
          <Button
            type="button"
            variant="secondary"
            size="sm"
            disabled={lockBusy || !pinDraft.trim()}
            onClick={() => void saveAppLock({ includePin: true })}
          >
            {appLockStatus?.enabled
              ? tx('保存 PIN', 'Save PIN')
              : tx('保存 PIN 并启用', 'Save PIN & Enable')}
          </Button>
        </div>
      </SectionBlock>
    </div>
  )
}

export default PrivacySettingsTab
