import React, { useState } from 'react'
import { AlertTriangle, Plus, Terminal, Trash2, Workflow } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type {
  CopyRule,
  CustomTransformChain,
  CustomTransformStep,
  LocalScriptAction,
  Settings,
} from '@/types/clipboard'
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

const BUILTIN_TRANSFORMS = [
  { id: 'none', zh: '不转换文本', en: 'No transform' },
  { id: 'url_clean', zh: '净化链接参数', en: 'Clean URL trackers' },
  { id: 'redact', zh: '自动隐私脱敏', en: 'Auto redact secrets' },
  { id: 'pdf_clean', zh: '清理 PDF 断行', en: 'Clean PDF wraps' },
  { id: 'pangu', zh: '中英文盘古空格', en: 'Pangu CJK spacing' },
  { id: 'trim_lines', zh: '去除多余空行', en: 'Strip blank lines' },
  { id: 'json_pretty', zh: '格式化 JSON', en: 'Prettify JSON' },
  { id: 'json_minify', zh: '压缩 JSON', en: 'Minify JSON' },
]

const CHAIN_BUILTINS = [
  'url_clean',
  'redact',
  'pdf_clean',
  'pangu',
  'trim_lines',
  'json_pretty',
  'json_minify',
  'url_encode',
  'url_decode',
  'base64_encode',
  'base64_decode',
  'path_posix',
  'path_quote',
]

const AutomationRulesTab: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  // Copy-time auto rule form
  const [ruleName, setRuleName] = useState('')
  const [ruleApp, setRuleApp] = useState('')
  const [ruleDomain, setRuleDomain] = useState('')
  const [ruleTitle, setRuleTitle] = useState('')
  const [ruleType, setRuleType] = useState('any')
  const [ruleRegex, setRuleRegex] = useState('')
  const [ruleTags, setRuleTags] = useState('')
  const [ruleWorkspace, setRuleWorkspace] = useState('')
  const [ruleTransform, setRuleTransform] = useState('none')
  const [rulePin, setRulePin] = useState(false)
  const [ruleFav, setRuleFav] = useState(false)
  const [ruleVault, setRuleVault] = useState(false)
  const [ruleClearSec, setRuleClearSec] = useState('0')

  // Custom chain form
  const [chainName, setChainName] = useState('')
  const [stepKind, setStepKind] = useState<'builtin' | 'regex'>('builtin')
  const [stepBuiltin, setStepBuiltin] = useState('url_clean')
  const [stepPattern, setStepPattern] = useState('')
  const [stepReplacement, setStepReplacement] = useState('')
  const [draftSteps, setDraftSteps] = useState<CustomTransformStep[]>([])

  // Local script form
  const [scriptName, setScriptName] = useState('')
  const [scriptCmd, setScriptCmd] = useState('')
  const [scriptArgs, setScriptArgs] = useState('')
  const [scriptTimeout, setScriptTimeout] = useState('5000')

  const copyRules = settings.copyRules ?? []
  const chains = settings.customTransformChains ?? []
  const scripts = settings.localScriptActions ?? []

  const validateRegexIfAny = async (pattern: string): Promise<string | null> => {
    const clean = pattern.trim()
    if (!clean) return null
    if (isTauriRuntime()) {
      try {
        await clipmasterAPI.validateRegex(clean)
        return null
      } catch (err) {
        return String(err)
      }
    }
    try {
      new RegExp(clean)
      return null
    } catch (err) {
      return String(err)
    }
  }

  const addCopyRule = async () => {
    const name = ruleName.trim()
    if (!name) return
    if (
      !ruleApp.trim() &&
      !ruleDomain.trim() &&
      !ruleTitle.trim() &&
      ruleType === 'any' &&
      !ruleRegex.trim()
    ) {
      notify(
        tx('请至少填写应用、域名、标题、内容类型或正则条件之一', 'Specify at least one matcher'),
        'warning',
      )
      return
    }
    const err = await validateRegexIfAny(ruleRegex)
    if (err) {
      notify(`${tx('正则无效', 'Invalid regex')}: ${err}`, 'warning')
      return
    }
    const next: CopyRule = {
      id: `cr-${Date.now()}`,
      name,
      enabled: true,
      appPattern: ruleApp
        .trim()
        .toLowerCase()
        .replace(/\.exe$/, ''),
      domainPattern: ruleDomain
        .trim()
        .toLowerCase()
        .replace(/^https?:\/\//, '')
        .split(/[/?#]/)[0]
        .replace(/^\*\./, ''),
      windowTitlePattern: ruleTitle.trim(),
      itemType: ruleType === 'any' ? '' : ruleType,
      contentRegex: ruleRegex.trim(),
      addTags: ruleTags
        .split(/[,，\s]+/)
        .map((t) => t.trim())
        .filter(Boolean),
      setWorkspace: ruleWorkspace.trim(),
      autoPin: rulePin,
      autoFavorite: ruleFav,
      moveToVault: ruleVault,
      autoClearSeconds: Number(ruleClearSec) || 0,
      transformId: ruleTransform === 'none' ? '' : ruleTransform,
    }
    patch({ copyRules: [...copyRules, next] })
    setRuleName('')
    setRuleApp('')
    setRuleDomain('')
    setRuleTitle('')
    setRuleRegex('')
    setRuleTags('')
    setRuleWorkspace('')
    setRuleTransform('none')
    setRulePin(false)
    setRuleFav(false)
    setRuleVault(false)
    setRuleClearSec('0')
  }

  const addDraftStep = async () => {
    if (stepKind === 'regex') {
      if (!stepPattern.trim()) return
      const err = await validateRegexIfAny(stepPattern)
      if (err) {
        notify(`${tx('正则无效', 'Invalid regex')}: ${err}`, 'warning')
        return
      }
      setDraftSteps((prev) => [
        ...prev,
        {
          kind: 'regex',
          pattern: stepPattern.trim(),
          replacement: stepReplacement,
          builtinId: '',
        },
      ])
      setStepPattern('')
      setStepReplacement('')
    } else {
      setDraftSteps((prev) => [
        ...prev,
        { kind: 'builtin', pattern: '', replacement: '', builtinId: stepBuiltin },
      ])
    }
  }

  const saveChain = () => {
    const name = chainName.trim()
    if (!name || draftSteps.length === 0) return
    const next: CustomTransformChain = {
      id: `ch-${Date.now()}`,
      name,
      enabled: true,
      steps: draftSteps,
    }
    patch({ customTransformChains: [...chains, next] })
    setChainName('')
    setDraftSteps([])
  }

  const addScript = () => {
    const name = scriptName.trim()
    const command = scriptCmd.trim()
    if (!name || !command) return
    const next: LocalScriptAction = {
      id: `sc-${Date.now()}`,
      name,
      command,
      args: scriptArgs
        .split(/\s+/)
        .map((s) => s.trim())
        .filter(Boolean),
      timeoutMs: Math.min(15000, Math.max(500, Number(scriptTimeout) || 5000)),
      enabled: true,
    }
    patch({ localScriptActions: [...scripts, next] })
    setScriptName('')
    setScriptCmd('')
    setScriptArgs('')
  }

  return (
    <div className="space-y-5 animate-in fade-in-0 duration-150">
      <SectionBlock title={tx('复制即触发 · 自动规则引擎', 'Copy-Time Auto Rules')}>
        <div className="p-4 space-y-3">
          <div className="text-[11.5px] text-muted-foreground">
            {tx(
              '复制文本瞬间按「来源应用 + 内容类型 + Rust 正则」自动打标签、分工作区、置顶/收藏/入保险箱、阅后即焚或运行安全内置转换。',
              'Automatically tag, route workspace, pin/favorite, vault, auto-clear, or run safe built-in transforms on copy.',
            )}
          </div>

          {copyRules.length > 0 && (
            <div className="divide-y divide-border rounded-lg border border-border">
              {copyRules.map((rule) => (
                <div
                  key={rule.id}
                  className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]"
                >
                  <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                    <Switch
                      checked={rule.enabled}
                      onCheckedChange={(v) =>
                        patch({
                          copyRules: copyRules.map((r) =>
                            r.id === rule.id ? { ...r, enabled: v } : r,
                          ),
                        })
                      }
                    />
                    <span className="font-medium text-foreground">{rule.name}</span>
                    {rule.appPattern && <Badge variant="subtle">{rule.appPattern}</Badge>}
                    {rule.domainPattern && <Badge variant="subtle">{rule.domainPattern}</Badge>}
                    {rule.windowTitlePattern && (
                      <Badge variant="subtle">{rule.windowTitlePattern}</Badge>
                    )}
                    {rule.itemType && <Badge variant="subtle">{rule.itemType}</Badge>}
                    {rule.transformId && <Badge variant="accent">{rule.transformId}</Badge>}
                    {rule.moveToVault && <Badge variant="warning">Vault</Badge>}
                    {rule.autoClearSeconds > 0 && (
                      <Badge variant="warning">{rule.autoClearSeconds}s</Badge>
                    )}
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    onClick={() => patch({ copyRules: copyRules.filter((r) => r.id !== rule.id) })}
                  >
                    <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
                  </Button>
                </div>
              ))}
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
            <Input
              value={ruleName}
              onChange={(e) => setRuleName(e.target.value)}
              placeholder={tx('规则名（如：AI 日志自动脱敏）', 'Rule name')}
              className="h-8 text-[12px]"
            />
            <Input
              value={ruleApp}
              onChange={(e) => setRuleApp(e.target.value)}
              placeholder={tx('来源应用（可选，如 chrome / code）', 'Source app (optional)')}
              className="h-8 font-mono text-[11.5px]"
            />
            <Input
              value={ruleDomain}
              onChange={(e) => setRuleDomain(e.target.value)}
              placeholder={tx('网页域名（可选，如 github.com）', 'Domain (optional)')}
              className="h-8 font-mono text-[11.5px]"
            />
            <Input
              value={ruleTitle}
              onChange={(e) => setRuleTitle(e.target.value)}
              placeholder={tx('窗口标题关键词（可选）', 'Window title keyword (optional)')}
              className="h-8 text-[12px]"
            />
            <Select value={ruleType} onValueChange={setRuleType}>
              <SelectTrigger className="h-8">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="any">{tx('任意类型', 'Any type')}</SelectItem>
                <SelectItem value="text">text</SelectItem>
                <SelectItem value="link">link</SelectItem>
                <SelectItem value="code">code</SelectItem>
                <SelectItem value="json">json</SelectItem>
                <SelectItem value="email">email</SelectItem>
                <SelectItem value="phone">phone</SelectItem>
              </SelectContent>
            </Select>
            <Input
              value={ruleRegex}
              onChange={(e) => setRuleRegex(e.target.value)}
              placeholder={tx('正则匹配（可选，≤240 字符）', 'Content regex (optional)')}
              className="h-8 font-mono text-[11.5px]"
            />
            <Input
              value={ruleTags}
              onChange={(e) => setRuleTags(e.target.value)}
              placeholder={tx('自动标签（逗号分隔）', 'Add tags (comma-separated)')}
              className="h-8 text-[12px]"
            />
            <Input
              value={ruleWorkspace}
              onChange={(e) => setRuleWorkspace(e.target.value)}
              placeholder={tx('归类工作区（可选）', 'Set workspace (optional)')}
              className="h-8 text-[12px]"
            />
            <Select value={ruleTransform} onValueChange={setRuleTransform}>
              <SelectTrigger className="h-8">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {BUILTIN_TRANSFORMS.map((b) => (
                  <SelectItem key={b.id} value={b.id}>
                    {tx(b.zh, b.en)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Select value={ruleClearSec} onValueChange={setRuleClearSec}>
              <SelectTrigger className="h-8">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="0">{tx('不自动清剪贴板', 'No auto-clear')}</SelectItem>
                <SelectItem value="30">30s</SelectItem>
                <SelectItem value="60">60s</SelectItem>
                <SelectItem value="120">2 min</SelectItem>
              </SelectContent>
            </Select>
          </div>
          <div className="flex flex-wrap items-center gap-4 pt-1">
            <label className="flex cursor-pointer items-center gap-1.5 text-[11.5px]">
              <Checkbox checked={rulePin} onCheckedChange={(v) => setRulePin(Boolean(v))} />
              <span>{tx('置顶', 'Pin')}</span>
            </label>
            <label className="flex cursor-pointer items-center gap-1.5 text-[11.5px]">
              <Checkbox checked={ruleFav} onCheckedChange={(v) => setRuleFav(Boolean(v))} />
              <span>{tx('收藏', 'Favorite')}</span>
            </label>
            <label className="flex cursor-pointer items-center gap-1.5 text-[11.5px]">
              <Checkbox checked={ruleVault} onCheckedChange={(v) => setRuleVault(Boolean(v))} />
              <span>{tx('移入保险箱', 'Move to Vault')}</span>
            </label>
            <Button
              type="button"
              variant="primary"
              size="xs"
              className="ml-auto"
              onClick={() => void addCopyRule()}
            >
              <Plus className="h-3 w-3" />
              <span>{tx('添加规则', 'Add rule')}</span>
            </Button>
          </div>
        </div>
      </SectionBlock>

      <SectionBlock
        title={
          <span className="inline-flex items-center gap-1.5">
            <Workflow className="h-3.5 w-3.5 text-primary" />
            <span>{tx('自定义转换链（Tab 菜单内置运行）', 'Custom Transform Chains')}</span>
          </span>
        }
      >
        <div className="p-4 space-y-3">
          {chains.length > 0 && (
            <div className="divide-y divide-border rounded-lg border border-border">
              {chains.map((chain) => (
                <div
                  key={chain.id}
                  className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <Switch
                      checked={chain.enabled}
                      onCheckedChange={(v) =>
                        patch({
                          customTransformChains: chains.map((c) =>
                            c.id === chain.id ? { ...c, enabled: v } : c,
                          ),
                        })
                      }
                    />
                    <span className="font-medium text-foreground">{chain.name}</span>
                    <Badge variant="subtle">{chain.steps.length} steps</Badge>
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    onClick={() =>
                      patch({ customTransformChains: chains.filter((c) => c.id !== chain.id) })
                    }
                  >
                    <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
                  </Button>
                </div>
              ))}
            </div>
          )}
          <div className="flex gap-2">
            <Input
              value={chainName}
              onChange={(e) => setChainName(e.target.value)}
              placeholder={tx('转换链名称，如：去除前缀并脱敏', 'Chain name')}
              className="h-8 flex-1 text-[12px]"
            />
            <Button
              type="button"
              variant="primary"
              size="xs"
              disabled={!chainName.trim() || draftSteps.length === 0}
              onClick={saveChain}
            >
              {tx('保存转换链', 'Save chain')}
            </Button>
          </div>
          {draftSteps.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {draftSteps.map((s, idx) => (
                <Badge key={idx} variant="accent" className="font-mono text-[10.5px]">
                  {idx + 1}.{' '}
                  {s.kind === 'builtin' ? s.builtinId : `/${s.pattern}/→${s.replacement}`}
                </Badge>
              ))}
            </div>
          )}
          <div className="flex flex-wrap items-center gap-2">
            <Select value={stepKind} onValueChange={(v) => setStepKind(v as 'builtin' | 'regex')}>
              <SelectTrigger className="w-28 h-8">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="builtin">{tx('内置步骤', 'Built-in')}</SelectItem>
                <SelectItem value="regex">{tx('正则替换', 'Regex')}</SelectItem>
              </SelectContent>
            </Select>
            {stepKind === 'builtin' ? (
              <Select value={stepBuiltin} onValueChange={setStepBuiltin}>
                <SelectTrigger className="w-40 h-8 font-mono text-[11.5px]">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {CHAIN_BUILTINS.map((b) => (
                    <SelectItem key={b} value={b}>
                      {b}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            ) : (
              <>
                <Input
                  value={stepPattern}
                  onChange={(e) => setStepPattern(e.target.value)}
                  placeholder="pattern"
                  className="h-8 w-36 font-mono text-[11.5px]"
                />
                <Input
                  value={stepReplacement}
                  onChange={(e) => setStepReplacement(e.target.value)}
                  placeholder="replacement"
                  className="h-8 w-32 font-mono text-[11.5px]"
                />
              </>
            )}
            <Button type="button" variant="secondary" size="xs" onClick={() => void addDraftStep()}>
              <Plus className="h-3 w-3" />
              <span>{tx('追加步骤', 'Add step')}</span>
            </Button>
          </div>
        </div>
      </SectionBlock>

      <SectionBlock
        title={
          <span className="inline-flex items-center gap-1.5">
            <Terminal className="h-3.5 w-3.5 text-warning" />
            <span>{tx('本地自定义脚本（Opt-in）', 'Local Script Actions (Opt-in)')}</span>
          </span>
        }
      >
        <SettingRow
          title={tx('允许手动触发本地脚本命令', 'Enable user-initiated local scripts')}
          description={
            <span className="inline-flex items-center gap-1 text-warning">
              <AlertTriangle className="h-3 w-3 shrink-0" />
              <span>
                {tx(
                  '默认关闭。仅在 Tab 菜单确认执行时直接调用可执行文件（无 Shell、超时强杀、2MB 上限）。',
                  'Off by default. Runs only on explicit user action (no shell, timeout kill, 2 MiB cap).',
                )}
              </span>
            </span>
          }
        >
          <Switch
            checked={Boolean(settings.customScriptsEnabled)}
            onCheckedChange={(v) => patch({ customScriptsEnabled: v })}
          />
        </SettingRow>
        <div className="p-4 space-y-2.5">
          {scripts.length > 0 && (
            <div className="divide-y divide-border rounded-lg border border-border">
              {scripts.map((sc) => (
                <div
                  key={sc.id}
                  className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <Switch
                      checked={sc.enabled}
                      onCheckedChange={(v) =>
                        patch({
                          localScriptActions: scripts.map((s) =>
                            s.id === sc.id ? { ...s, enabled: v } : s,
                          ),
                        })
                      }
                    />
                    <span className="font-medium text-foreground">{sc.name}</span>
                    <code className="truncate text-[11px] text-muted-foreground font-mono">
                      {sc.command} {sc.args.join(' ')} ({sc.timeoutMs}ms)
                    </code>
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    onClick={() =>
                      patch({ localScriptActions: scripts.filter((s) => s.id !== sc.id) })
                    }
                  >
                    <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
                  </Button>
                </div>
              ))}
            </div>
          )}
          <div className="grid grid-cols-1 sm:grid-cols-4 gap-2">
            <Input
              value={scriptName}
              onChange={(e) => setScriptName(e.target.value)}
              placeholder={tx('名称', 'Name')}
              className="h-8 text-[12px]"
            />
            <Input
              value={scriptCmd}
              onChange={(e) => setScriptCmd(e.target.value)}
              placeholder={tx('可执行文件（如 jq）', 'Executable')}
              className="h-8 font-mono text-[11.5px]"
            />
            <Input
              value={scriptArgs}
              onChange={(e) => setScriptArgs(e.target.value)}
              placeholder={tx('参数（空格分隔）', 'Args')}
              className="h-8 font-mono text-[11.5px]"
            />
            <div className="flex gap-1.5">
              <Input
                value={scriptTimeout}
                onChange={(e) => setScriptTimeout(e.target.value)}
                placeholder="5000"
                className="h-8 font-mono text-[11.5px]"
              />
              <Button type="button" variant="secondary" size="sm" onClick={addScript}>
                <Plus className="h-3.5 w-3.5" />
              </Button>
            </div>
          </div>
        </div>
      </SectionBlock>

      <SectionBlock
        title={tx('本地 MCP Server & CLI 工具 (clipmaster-cli)', 'Local MCP Server & CLI')}
      >
        <div className="p-4 space-y-3 text-[11.5px]">
          <div className="space-y-1.5 font-mono text-muted-foreground">
            <div>cat log.txt | clipmaster-cli redact</div>
            <div>clipmaster-cli get &lt;id&gt; --redact --json</div>
            <div>clipmaster-cli paste --redact</div>
            <div>clipmaster-cli watch --json --redact</div>
          </div>
          <div className="rounded-lg border border-border bg-foreground/[0.02] p-3 space-y-2">
            <div className="flex items-center justify-between gap-2">
              <span className="font-medium text-foreground">
                {tx('Claude Code / Cursor stdio MCP 配置', 'Claude Code / Cursor stdio MCP config')}
              </span>
              <Button
                type="button"
                variant="secondary"
                size="xs"
                onClick={() => {
                  const snippet = JSON.stringify(
                    {
                      mcpServers: {
                        clipmaster: { command: 'clipmaster-cli', args: ['mcp'] },
                      },
                    },
                    null,
                    2,
                  )
                  void navigator.clipboard?.writeText(snippet)
                  notify(tx('已复制 MCP JSON 配置', 'Copied MCP JSON config'), 'success')
                }}
              >
                {tx('复制配置', 'Copy JSON')}
              </Button>
            </div>
            <pre className="overflow-x-auto font-mono text-[10.5px] text-muted-foreground">
              {`{ "mcpServers": { "clipmaster": { "command": "clipmaster-cli", "args": ["mcp"] } } }`}
            </pre>
          </div>
          <div className="flex items-center justify-between gap-2 rounded-lg border border-border bg-foreground/[0.02] px-3 py-2">
            <code className="truncate font-mono text-[10.5px] text-muted-foreground">
              clipmaster-cli completions powershell | Out-String | Invoke-Expression
            </code>
            <Button
              type="button"
              variant="secondary"
              size="xs"
              onClick={() => {
                void navigator.clipboard?.writeText(
                  'clipmaster-cli completions powershell | Out-String | Invoke-Expression',
                )
                notify(tx('已复制 PowerShell 补全命令', 'Copied PowerShell completion'), 'success')
              }}
            >
              {tx('复制命令', 'Copy')}
            </Button>
          </div>
          <p className="text-[11px] text-muted-foreground">
            {tx(
              'MCP 与 CLI 默认强制脱敏读取，启用整应用锁时自动拒绝读历史，且绝不接触隐私保险箱条目。',
              'MCP & CLI always redact read output, refuse access when full-app lock is active, and never access Vault items.',
            )}
          </p>
        </div>
      </SectionBlock>
    </div>
  )
}

export default AutomationRulesTab
