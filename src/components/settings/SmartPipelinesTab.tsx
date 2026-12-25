import React from 'react'
import { FolderOpen, ScanText } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { clipmasterAPI, isTauriRuntime } from '@/api/bridge'
import type { IdePathMode, Settings } from '@/types/clipboard'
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
import { SectionBlock, SettingRow } from './SettingsPrimitives'

interface Props {
  patch: (p: Partial<Settings>) => void
}

const SmartPipelinesTab: React.FC<Props> = ({ patch }) => {
  const settings = useClipboardStore((s) => s.settings)
  const ocrStatus = useClipboardStore((s) => s.ocrStatus)
  const notify = useClipboardStore((s) => s.notify)
  const tx = useTx()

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
