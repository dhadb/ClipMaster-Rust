import React, { useState } from 'react'
import { Plus, Sparkles } from 'lucide-react'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import { useTx } from '@/lib/text'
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
import { Textarea } from '@/components/ui/textarea'

const TEMPLATE_VARS = [
  { token: '{{clipboard}}', zh: '当前剪贴板', en: 'Clipboard' },
  { token: '{{clipboard_redacted}}', zh: '脱敏剪贴板', en: 'Redacted' },
  { token: '{{input:主题}}', zh: '粘贴前弹窗输入', en: 'Prompt input' },
  { token: '{{choice:语言|中文|英文}}', zh: '粘贴前下拉/选项选择', en: 'Prompt choice' },
  { token: '{{date}}', zh: '日期', en: 'Date' },
  { token: '{{date+7d}}', zh: '日期偏移（如 7 天后）', en: 'Date offset (+7d)' },
  { token: '{{datetime}}', zh: '日期时间', en: 'DateTime' },
  { token: '{{uuid}}', zh: 'UUID', en: 'UUID' },
  { token: '{{app}}', zh: '目标应用', en: 'App' },
  { token: '{{cursor}}', zh: '展开后光标定位', en: 'Cursor position' },
  { token: '{{snippet:sig}}', zh: '嵌套引用片段', en: 'Nested snippet' },
]

const STARTER_PROMPTS = [
  {
    zh: 'AI 代码审查（自动脱敏）',
    en: 'AI Code Review (Redacted)',
    tags: 'AI, 模板, 代码审查',
    content:
      '请帮我审查下面这段代码，指出潜在 Bug、边界条件问题与性能优化建议：\n\n```\n{{clipboard_redacted}}\n```',
  },
  {
    zh: 'AI 报错排查',
    en: 'AI Error Debug',
    tags: 'AI, 模板, Debug',
    content:
      '下面是一段报错日志（已自动脱敏，时间 {{datetime}}），请分析根本原因并给出修复步骤：\n\n{{clipboard_redacted}}',
  },
  {
    zh: '技术文档中英互译',
    en: 'Tech Translation',
    tags: 'AI, 模板, 翻译',
    content: '请将以下内容翻译为自然、专业的技术中文（保留专业术语英文原文）：\n\n{{clipboard}}',
  },
]

const QuickAddDialog: React.FC = () => {
  const open = useClipboardStore((s) => s.quickAddOpen)
  const setOpen = useClipboardStore((s) => s.setQuickAddOpen)
  const addItem = useClipboardStore((s) => s.addItem)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()
  const tx = useTx()

  const [title, setTitle] = useState('')
  const [triggerKeyword, setTriggerKeyword] = useState('')
  const [content, setContent] = useState('')
  const [tagsRaw, setTagsRaw] = useState('')
  const [pinned, setPinned] = useState(false)
  const [favorited, setFavorited] = useState(true)
  const [saving, setSaving] = useState(false)

  const submit = async () => {
    if (!content.trim() || saving) return
    setSaving(true)
    try {
      const tags = tagsRaw
        .split(/[,，\s]+/)
        .map((s) => s.trim())
        .filter(Boolean)
      const res = await addItem({
        title: title.trim() || undefined,
        triggerKeyword: triggerKeyword.trim() || undefined,
        content,
        tags,
        pinned,
        favorited,
      })
      if (!res.itemId) {
        notify(tx('仅在桌面端运行时可保存片段', 'Available in desktop app only'), 'warning')
        return
      }
      setTitle('')
      setTriggerKeyword('')
      setContent('')
      setTagsRaw('')
      notify(t('toast.saved'), 'success')
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !saving && setOpen(next)}>
      <DialogContent className="max-w-[540px] p-0 overflow-hidden">
        <DialogHeader>
          <DialogTitle>
            {tx(
              `${t('search.addSnippet')} / 动态 Prompt 模板`,
              `${t('search.addSnippet')} / Dynamic Template`,
            )}
          </DialogTitle>
          <DialogDescription>
            {tx(
              '支持动态变量，粘贴时自动拼入实时剪贴板、脱敏文本、日期或 UUID',
              'Supports dynamic variables expanded automatically on paste',
            )}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 p-5">
          {/* Starter Presets */}
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="inline-flex items-center gap-1 text-[11px] text-muted-foreground">
              <Sparkles className="h-3 w-3 text-primary" />
              {tx('预设：', 'Presets:')}
            </span>
            {STARTER_PROMPTS.map((tpl) => (
              <button
                key={tpl.zh}
                type="button"
                onClick={() => {
                  setContent(tpl.content)
                  setTagsRaw(tpl.tags)
                }}
                className="rounded-md border border-border bg-foreground/[0.04] px-2 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-foreground/[0.08] hover:text-foreground"
              >
                {tx(tpl.zh, tpl.en)}
              </button>
            ))}
          </div>

          <Input
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder={tx(
              '可选标题 / 别名（方便搜索和识别模板）',
              'Optional title / alias (for quick lookup)',
            )}
          />

          <Input
            value={triggerKeyword}
            onChange={(e) => setTriggerKeyword(e.target.value)}
            placeholder={tx(
              '可选全局扩展触发词（如 ;email、;review，需在设置开启文本扩展）',
              'Optional expander trigger (e.g. ;email, ;review)',
            )}
            className="font-mono text-[12px]"
          />

          <Textarea
            value={content}
            onChange={(e) => setContent(e.target.value)}
            onKeyDown={(e) => {
              if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
                e.preventDefault()
                void submit()
              }
            }}
            rows={6}
            className="font-mono text-[12px]"
            placeholder={tx(
              '输入常用回复、开发命令或动态模板，如：{{clipboard_redacted}}',
              'Enter a snippet, command, or template like {{clipboard_redacted}}',
            )}
            autoFocus
          />

          {/* Variable Insertion */}
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[11px] text-muted-foreground">
              {tx('插入变量：', 'Variables:')}
            </span>
            {TEMPLATE_VARS.map((v) => (
              <button
                key={v.token}
                type="button"
                onClick={() => setContent((prev) => `${prev}${v.token}`)}
                className="rounded border border-primary/25 bg-primary/10 px-1.5 py-0.5 font-mono text-[10.5px] text-primary transition-colors hover:bg-primary/20"
                title={tx(v.zh, v.en)}
              >
                + {v.token}
              </button>
            ))}
          </div>

          <Input
            value={tagsRaw}
            onChange={(e) => setTagsRaw(e.target.value)}
            placeholder={tx(
              '标签（逗号或空格分隔，如：AI, 模板, 常用命令）',
              'Tags (comma or space separated)',
            )}
          />

          <div className="flex items-center gap-6 pt-1">
            <label className="flex cursor-pointer items-center gap-2 text-[12.5px] text-foreground">
              <Checkbox checked={pinned} onCheckedChange={(v) => setPinned(Boolean(v))} />
              <span>{t('item.pin')}</span>
            </label>
            <label className="flex cursor-pointer items-center gap-2 text-[12.5px] text-foreground">
              <Checkbox checked={favorited} onCheckedChange={(v) => setFavorited(Boolean(v))} />
              <span>{t('item.favorite')}</span>
            </label>
          </div>
        </div>

        <DialogFooter className="justify-between">
          <span className="text-[11px] text-muted-foreground">Ctrl+Enter</span>
          <div className="flex items-center gap-2">
            <Button type="button" variant="ghost" disabled={saving} onClick={() => setOpen(false)}>
              {tx('取消', 'Cancel')}
            </Button>
            <Button
              type="button"
              variant="primary"
              disabled={saving || !content.trim()}
              onClick={() => void submit()}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>{tx('保存片段', 'Save snippet')}</span>
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default QuickAddDialog
