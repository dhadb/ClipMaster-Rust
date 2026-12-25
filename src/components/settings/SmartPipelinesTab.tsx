import React, { useState } from 'react'
import { FolderOpen, Plus, ScanText, Trash2 } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type {
  AppPasteRule,
  CustomContextRule,
  IdePathMode,
  PasteMethod,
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

const SmartPipelinesTab: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const ocrStatus = useClipboardStore((s) => s.ocrStatus)
  const setOcrStatus = useClipboardStore((s) => s.setOcrStatus)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

  const [pasteAppDraft, setPasteAppDraft] = useState('')
  const [pasteMethodDraft, setPasteMethodDraft] = useState<PasteMethod>('ctrl-shift-v')
  const [ctxNameDraft, setCtxNameDraft] = useState('')
  const [ctxAppDraft, setCtxAppDraft] = useState('')
  const [ctxStripRich, setCtxStripRich] = useState(true)
  const [ctxCleanPdf, setCtxCleanPdf] = useState(false)
  const [ctxPathMode, setCtxPathMode] = useState<IdePathMode>('off')

  const appPasteRules = settings.contextPaste.appPasteRules ?? []
  const customRules = settings.contextPaste.customRules ?? []

  const addAppPasteRule = () => {
    const appPattern = pasteAppDraft
      .trim()
      .toLowerCase()
      .replace(/\.exe$/, '')
    if (!appPattern) return
    const next: AppPasteRule = {
      id: `ap-${Date.now()}`,
      appPattern,
      pasteMethod: pasteMethodDraft,
      enabled: true,
    }
    patch({
      contextPaste: {
        ...settings.contextPaste,
        appPasteRules: [...appPasteRules, next],
      },
    })
    setPasteAppDraft('')
  }

  const removeAppPasteRule = (id: string) => {
    patch({
      contextPaste: {
        ...settings.contextPaste,
        appPasteRules: appPasteRules.filter((r) => r.id !== id),
      },
    })
  }

  const addCustomContextRule = () => {
    const name = ctxNameDraft.trim()
    const appPattern = ctxAppDraft
      .trim()
      .toLowerCase()
      .replace(/\.exe$/, '')
    if (!name || !appPattern) return
    const next: CustomContextRule = {
      id: `cc-${Date.now()}`,
      name,
      appPattern,
      stripRich: ctxStripRich,
      cleanPdf: ctxCleanPdf,
      idePathMode: ctxPathMode,
      enabled: true,
    }
    patch({
      contextPaste: {
        ...settings.contextPaste,
        customRules: [...customRules, next],
      },
    })
    setCtxNameDraft('')
    setCtxAppDraft('')
  }

  const removeCustomContextRule = (id: string) => {
    patch({
      contextPaste: {
        ...settings.contextPaste,
        customRules: customRules.filter((r) => r.id !== id),
      },
    })
  }

  return (
    <div className="space-y-5 animate-in fade-in-0 duration-150">
      <SectionBlock
        title={tx('离线图片 OCR（Windows 原生 WinRT）', 'Offline Image OCR (Windows Native)')}
      >
        <SettingRow
          title={
            <span className="inline-flex items-center gap-2">
              <ScanText className="h-3.5 w-3.5 text-success" />
              <span>
                {tx(
                  '新截图自动识别中英文并加密建索引',
                  'Auto-extract text from screenshots locally',
                )}
              </span>
            </span>
          }
          description={tx(
            '完全本地离线运行，提取文字加密存入数据库，输入关键词或拼音即可搜图',
            'Runs 100% offline; extracted text is AES-256 encrypted and searchable by keyword or Pinyin',
          )}
        >
          <Badge variant={ocrStatus?.available ? 'success' : 'warning'} className="text-[10.5px]">
            {ocrStatus?.available
              ? ocrStatus.activeLanguage || 'Ready'
              : tx('未检测到语言包', 'Unavailable')}
          </Badge>
          <Switch checked={settings.ocrEnabled} onCheckedChange={(v) => patch({ ocrEnabled: v })} />
        </SettingRow>

        <SettingRow
          title={tx('OCR 识别语言', 'OCR language')}
          description={tx(
            '选择 Windows 已安装的 OCR 语言包（支持繁中/日/韩/纯英文）',
            'Pick an installed Windows OCR language pack',
          )}
        >
          <Select
            value={settings.ocrLanguage || 'auto'}
            onValueChange={(v) => {
              patch({ ocrLanguage: v })
              if (isTauriRuntime()) {
                setTimeout(() => {
                  void clipmasterAPI
                    .getOcrStatus()
                    .then((st) => setOcrStatus(st))
                    .catch(() => {})
                }, 150)
              }
            }}
          >
            <SelectTrigger className="w-40">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="auto">{tx('自动（优先简中）', 'Auto (zh-Hans first)')}</SelectItem>
              {(ocrStatus?.availableLanguages ?? []).map((lang) => (
                <SelectItem key={lang} value={lang}>
                  {lang}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </SettingRow>

        <SettingRow
          title={tx('历史图片 OCR 补全', 'Backfill existing images')}
          description={tx(
            `已安装语言：${ocrStatus?.availableLanguages?.join(', ') || '自动检测'}`,
            `Installed languages: ${ocrStatus?.availableLanguages?.join(', ') || 'Auto'}`,
          )}
        >
          <Button
            type="button"
            variant="secondary"
            size="xs"
            onClick={() => {
              if (!isTauriRuntime()) return
              void clipmasterAPI.backfillImageOcr().then((n) => {
                notify(
                  n > 0
                    ? tx(`已将 ${n} 张历史图片加入后台 OCR 队列`, `Queued ${n} image(s) for OCR`)
                    : tx('全部历史图片均已完成 OCR 索引', 'All images already indexed'),
                  'success',
                )
              })
            }}
          >
            <ScanText className="h-3 w-3" />
            <span>{tx('补全历史 OCR', 'Backfill OCR')}</span>
          </Button>
        </SettingRow>
      </SectionBlock>

      <SectionBlock title={tx('前台应用感知 · 智能变形粘贴', 'Context-Aware Smart Paste')}>
        <SettingRow
          title={tx('启用上下文智能变形粘贴', 'Enable context-aware paste transforms')}
          description={tx(
            '根据当前目标软件（微信/VS Code/终端/Obsidian 等）自动适配最佳粘贴格式',
            'Automatically adapts pasted format based on the active target application',
          )}
        >
          <Switch
            checked={settings.contextPaste.enabled}
            onCheckedChange={(v) =>
              patch({ contextPaste: { ...settings.contextPaste, enabled: v } })
            }
          />
        </SettingRow>

        {settings.contextPaste.enabled && (
          <>
            <SettingRow
              title={tx('微信 / 飞书 / 记事本自动剥离富文本', 'Strip rich formatting in chat apps')}
              description={tx(
                '仅粘贴干净纯文本，去除杂乱字体和底色',
                'Paste clean plain text without web styles',
              )}
            >
              <Switch
                checked={settings.contextPaste.stripRichInChat}
                onCheckedChange={(v) =>
                  patch({ contextPaste: { ...settings.contextPaste, stripRichInChat: v } })
                }
              />
            </SettingRow>

            <SettingRow
              title={tx(
                'IDE / 终端自动清理 PDF 断行与全角标点',
                'Clean PDF line-breaks in IDEs & terminals',
              )}
              description={tx(
                '粘贴普通段落时合并异常换行并转换全角符号',
                'Reflow broken lines and normalize full-width punctuation',
              )}
            >
              <Switch
                checked={settings.contextPaste.cleanPdfInIde}
                onCheckedChange={(v) =>
                  patch({ contextPaste: { ...settings.contextPaste, cleanPdfInIde: v } })
                }
              />
            </SettingRow>

            <SettingRow
              title={tx('唤起面板时启用上下文智能排序', 'Context-aware smart ranking')}
              description={tx(
                '在 IDE 里优先代码/JSON，浏览器优先链接/模板',
                'Prioritize code in IDEs and links in browsers',
              )}
            >
              <Switch
                checked={settings.contextPaste.smartRanking}
                onCheckedChange={(v) =>
                  patch({ contextPaste: { ...settings.contextPaste, smartRanking: v } })
                }
              />
            </SettingRow>

            <SettingRow
              title={tx('IDE / 终端 Windows 路径自动转换', 'IDE / Terminal Windows path format')}
              description={tx(
                '例如 C:\\Users\\demo → C:/Users/demo 或加双引号',
                'Convert backslashes or quote paths automatically',
              )}
            >
              <Select
                value={settings.contextPaste.idePathMode}
                onValueChange={(v) =>
                  patch({
                    contextPaste: { ...settings.contextPaste, idePathMode: v as IdePathMode },
                  })
                }
              >
                <SelectTrigger className="w-36">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="off">{tx('关闭', 'Off')}</SelectItem>
                  <SelectItem value="forward-slash">{tx('转为 /', 'Forward /')}</SelectItem>
                  <SelectItem value="quoted">{tx('加双引号', 'Quoted')}</SelectItem>
                  <SelectItem value="forward-slash-quoted">
                    {tx('/ + 双引号', '/ + Quoted')}
                  </SelectItem>
                </SelectContent>
              </Select>
            </SettingRow>

            <SettingRow
              title={tx(
                'Obsidian / Typora 粘贴图片自动落盘',
                'Auto-save images in Markdown editors',
              )}
              description={tx(
                '自动保存 PNG 到素材目录并贴出 ![img](assets/xxx.png)',
                'Save PNG to assets folder and paste Markdown link',
              )}
            >
              <Switch
                checked={settings.contextPaste.markdownImageEnabled}
                onCheckedChange={(v) =>
                  patch({
                    contextPaste: { ...settings.contextPaste, markdownImageEnabled: v },
                  })
                }
              />
            </SettingRow>

            {settings.contextPaste.markdownImageEnabled && (
              <div className="p-4 space-y-2.5 bg-foreground/[0.015]">
                <div className="flex items-center gap-2">
                  <Input
                    value={settings.contextPaste.markdownAssetsDir}
                    onChange={(e) =>
                      patch({
                        contextPaste: {
                          ...settings.contextPaste,
                          markdownAssetsDir: e.target.value,
                        },
                      })
                    }
                    placeholder={tx('素材保存目录路径...', 'Markdown assets directory...')}
                    className="flex-1 font-mono text-[11.5px]"
                  />
                  <Button
                    type="button"
                    variant="secondary"
                    size="sm"
                    onClick={() => {
                      if (!isTauriRuntime()) return
                      void clipmasterAPI.pickDirectory().then((dir) => {
                        if (dir) {
                          patch({
                            contextPaste: {
                              ...settings.contextPaste,
                              markdownAssetsDir: dir,
                            },
                          })
                        }
                      })
                    }}
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    <span>{tx('选择目录', 'Browse')}</span>
                  </Button>
                </div>
                <Input
                  value={settings.contextPaste.markdownLinkPrefix}
                  onChange={(e) =>
                    patch({
                      contextPaste: {
                        ...settings.contextPaste,
                        markdownLinkPrefix: e.target.value,
                      },
                    })
                  }
                  placeholder={tx(
                    'Markdown 链接前缀，如 assets/（留空用绝对路径）',
                    'Link prefix, e.g. assets/',
                  )}
                  className="font-mono text-[11.5px]"
                />
              </div>
            )}
          </>
        )}
      </SectionBlock>

      <SectionBlock title={tx('全局文本扩展（Snippet Expander）', 'Global Text Expander')}>
        <SettingRow
          title={tx('启用触发词自动退格展开', 'Expand trigger keywords anywhere')}
          description={tx(
            '在任意应用中键入触发词（如 ;email、;sig）自动退格并展开动态模板；暂停监控、黑名单应用、应用锁定及管理员窗口自动静默禁用',
            'Type a trigger like ;email in any app to replace it with a rendered template. Disabled while paused, locked, or in blocked/elevated apps.',
          )}
        >
          <Switch
            checked={settings.textExpanderEnabled}
            onCheckedChange={(v) => patch({ textExpanderEnabled: v })}
          />
        </SettingRow>

        {settings.textExpanderEnabled && (
          <>
            <SettingRow
              title={tx('展开后恢复原剪贴板', 'Restore clipboard after expansion')}
              description={tx(
                '粘贴模板内容约 240ms 后，若未被新复制覆盖则自动还原先前剪贴板',
                'Restore your previous clipboard ~240ms after expanding unless overwritten',
              )}
            >
              <Switch
                checked={settings.textExpanderRestoreClipboard}
                onCheckedChange={(v) => patch({ textExpanderRestoreClipboard: v })}
              />
            </SettingRow>

            <SettingRow
              title={tx('需空格 / Tab 确认触发', 'Require Space / Tab delimiter')}
              description={tx(
                '开启后键入触发词需再按空格或 Tab 才展开，减少日常输入误触',
                'Wait for Space or Tab after typing a trigger keyword to reduce accidental firing',
              )}
            >
              <Switch
                checked={settings.textExpanderRequireDelimiter}
                onCheckedChange={(v) => patch({ textExpanderRequireDelimiter: v })}
              />
            </SettingRow>

            <SettingRow
              title={tx('中文输入法 (IME) 防误触保护', 'Chinese IME composition guard')}
              description={tx(
                '检测到前台处于中文/原生输入法组合状态时暂停触发词展开',
                'Pause expansion while the active window IME is in native composition mode',
              )}
            >
              <Switch
                checked={settings.textExpanderImeGuard}
                onCheckedChange={(v) => patch({ textExpanderImeGuard: v })}
              />
            </SettingRow>
          </>
        )}
      </SectionBlock>

      <SectionBlock title={tx('按进程自定义粘贴方式（终端 / 远程桌面）', 'Per-App Paste Methods')}>
        <div className="p-4 space-y-2.5">
          <div className="text-[11.5px] text-muted-foreground">
            {tx(
              '为 Mintty、PuTTY、远程桌面或禁粘贴输入框指定粘贴方式；遇到管理员提权窗口会自动提示手动粘贴',
              'Override Ctrl+V for terminals, RDP, or restricted inputs. Elevated targets show a UIPI notice.',
            )}
          </div>
          {appPasteRules.length > 0 && (
            <div className="divide-y divide-border rounded-lg border border-border">
              {appPasteRules.map((rule) => (
                <div
                  key={rule.id}
                  className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <code className="rounded bg-foreground/[0.06] px-1.5 py-0.5 font-mono text-[11px]">
                      {rule.appPattern}
                    </code>
                    <Badge variant="subtle" className="font-mono text-[10.5px]">
                      {rule.pasteMethod}
                    </Badge>
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    onClick={() => removeAppPasteRule(rule.id)}
                  >
                    <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
                  </Button>
                </div>
              ))}
            </div>
          )}
          <div className="flex flex-wrap items-center gap-2">
            <Input
              value={pasteAppDraft}
              onChange={(e) => setPasteAppDraft(e.target.value)}
              placeholder={tx('进程名，如 mintty / putty', 'Process name, e.g. mintty')}
              className="h-8 flex-1 min-w-[160px] font-mono text-[11.5px]"
            />
            <Select
              value={pasteMethodDraft}
              onValueChange={(v) => setPasteMethodDraft(v as PasteMethod)}
            >
              <SelectTrigger className="w-40 h-8">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="ctrl-v">Ctrl+V</SelectItem>
                <SelectItem value="ctrl-shift-v">Ctrl+Shift+V</SelectItem>
                <SelectItem value="shift-insert">Shift+Insert</SelectItem>
                <SelectItem value="type-as-keys">{tx('模拟键入', 'Type-as-Keys')}</SelectItem>
              </SelectContent>
            </Select>
            <Button type="button" variant="secondary" size="sm" onClick={addAppPasteRule}>
              <Plus className="h-3.5 w-3.5" />
              <span>{tx('添加规则', 'Add')}</span>
            </Button>
          </div>
        </div>
      </SectionBlock>

      <SectionBlock title={tx('自定义上下文粘贴规则', 'Custom Context Rules')}>
        <div className="p-4 space-y-2.5">
          {customRules.length > 0 && (
            <div className="divide-y divide-border rounded-lg border border-border">
              {customRules.map((rule) => (
                <div
                  key={rule.id}
                  className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]"
                >
                  <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                    <span className="font-medium text-foreground">{rule.name}</span>
                    <code className="rounded bg-foreground/[0.06] px-1.5 py-0.5 font-mono text-[10.5px]">
                      {rule.appPattern}
                    </code>
                    {rule.stripRich && <Badge variant="subtle">{tx('去格式', 'Plain')}</Badge>}
                    {rule.cleanPdf && <Badge variant="subtle">{tx('修断行', 'PDF')}</Badge>}
                    {rule.idePathMode !== 'off' && (
                      <Badge variant="subtle" className="font-mono text-[10px]">
                        {rule.idePathMode}
                      </Badge>
                    )}
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    onClick={() => removeCustomContextRule(rule.id)}
                  >
                    <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
                  </Button>
                </div>
              ))}
            </div>
          )}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
            <Input
              value={ctxNameDraft}
              onChange={(e) => setCtxNameDraft(e.target.value)}
              placeholder={tx('规则名称，如 内网终端', 'Rule name')}
              className="h-8 text-[12px]"
            />
            <Input
              value={ctxAppDraft}
              onChange={(e) => setCtxAppDraft(e.target.value)}
              placeholder={tx('进程匹配，如 mobaxterm', 'Process key, e.g. mobaxterm')}
              className="h-8 font-mono text-[11.5px]"
            />
          </div>
          <div className="flex flex-wrap items-center gap-3 pt-0.5">
            <label className="flex cursor-pointer items-center gap-1.5 text-[11.5px]">
              <Checkbox
                checked={ctxStripRich}
                onCheckedChange={(v) => setCtxStripRich(Boolean(v))}
              />
              <span>{tx('剥离富文本', 'Strip rich text')}</span>
            </label>
            <label className="flex cursor-pointer items-center gap-1.5 text-[11.5px]">
              <Checkbox checked={ctxCleanPdf} onCheckedChange={(v) => setCtxCleanPdf(Boolean(v))} />
              <span>{tx('清理 PDF 断行', 'Clean PDF breaks')}</span>
            </label>
            <Select value={ctxPathMode} onValueChange={(v) => setCtxPathMode(v as IdePathMode)}>
              <SelectTrigger className="w-32 h-7 text-[11.5px]">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="off">{tx('路径不转换', 'Path: off')}</SelectItem>
                <SelectItem value="forward-slash">{tx('转为 /', 'Forward /')}</SelectItem>
                <SelectItem value="quoted">{tx('加双引号', 'Quoted')}</SelectItem>
                <SelectItem value="forward-slash-quoted">
                  {tx('/ + 双引号', '/ + Quoted')}
                </SelectItem>
              </SelectContent>
            </Select>
            <Button
              type="button"
              variant="secondary"
              size="xs"
              className="ml-auto"
              onClick={addCustomContextRule}
            >
              <Plus className="h-3 w-3" />
              <span>{tx('新增上下文规则', 'Add rule')}</span>
            </Button>
          </div>
        </div>
      </SectionBlock>

      <SectionBlock title={tx('复制即处理自动化', 'On-Copy Automation')}>
        <SettingRow
          title={tx('复制链接瞬间自动净化追踪参数', 'Auto-clean tracking URLs on copy')}
          description={tx(
            '自动剥离 utm_*、spm、vd_source、fbclid 等追踪参数并回写干净链接',
            'Strip utm_*, fbclid, gclid, spm and write clean URL back automatically',
          )}
        >
          <Switch
            checked={settings.autoCleanUrls}
            onCheckedChange={(v) => patch({ autoCleanUrls: v })}
          />
        </SettingRow>
      </SectionBlock>
    </div>
  )
}

export default SmartPipelinesTab
