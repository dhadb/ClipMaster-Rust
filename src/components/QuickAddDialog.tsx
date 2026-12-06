import React, { useState } from 'react'
import { Heart, Pin, Plus, Sparkles, X } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

const TEMPLATE_VARS = [
  { token: '{{clipboard}}', label: '当前剪贴板' },
  { token: '{{clipboard_redacted}}', label: '脱敏剪贴板' },
  { token: '{{date}}', label: '日期' },
  { token: '{{datetime}}', label: '日期时间' },
  { token: '{{uuid}}', label: 'UUID' },
  { token: '{{app}}', label: '目标应用' },
]

const STARTER_PROMPTS = [
  {
    label: 'AI 代码审查（自动脱敏）',
    tags: 'AI, 模板, 代码审查',
    content: '请帮我审查下面这段代码，指出潜在 Bug、边界条件问题与性能优化建议：\n\n```\n{{clipboard_redacted}}\n```',
  },
  {
    label: 'AI 报错排查',
    tags: 'AI, 模板, Debug',
    content: '下面是一段报错日志（已自动脱敏，时间 {{datetime}}），请分析根本原因并给出修复步骤：\n\n{{clipboard_redacted}}',
  },
  {
    label: '技术文档中英互译',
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

  const [content, setContent] = useState('')
  const [tagsRaw, setTagsRaw] = useState('')
  const [pinned, setPinned] = useState(false)
  const [favorited, setFavorited] = useState(true)
  const [saving, setSaving] = useState(false)

  if (!open) return null

  const insertToken = (token: string) => {
    setContent((prev) => (prev ? `${prev}${token}` : token))
  }

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!content.trim()) return
    setSaving(true)
    try {
      const tags = tagsRaw
        .split(/[,，\s]+/)
        .map((s) => s.trim())
        .filter(Boolean)
      await addItem({ content, tags, pinned, favorited })
      setContent('')
      setTagsRaw('')
      notify(t('toast.saved'), 'success')
    } finally {
      setSaving(false)
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ background: 'rgba(0,0,0,0.52)', backdropFilter: 'blur(6px)' }}
      onMouseDown={(e) => e.target === e.currentTarget && setOpen(false)}
    >
      <form
        onSubmit={(e) => void submit(e)}
        className="w-full max-w-lg rounded-2xl p-5 space-y-3.5 animate-fade-up"
        style={{
          background: 'var(--bg-elevated)',
          border: '1px solid var(--border-card-hover)',
          boxShadow: 'var(--shadow-popover)',
        }}
      >
        <div className="flex items-center justify-between">
          <div>
            <h2 className="text-[14.5px] font-semibold" style={{ color: 'var(--text-primary)' }}>
              {t('search.addSnippet')} / 动态 Prompt 模板
            </h2>
            <p className="text-[11px] mt-0.5" style={{ color: 'var(--text-tertiary)' }}>
              支持动态变量，粘贴时自动拼入实时剪贴板、脱敏文本、日期或 UUID
            </p>
          </div>
          <button type="button" onClick={() => setOpen(false)} className="icon-action">
            <X size={16} />
          </button>
        </div>

        {/* Starter AI Prompt Templates */}
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[10.5px] flex items-center gap-1" style={{ color: 'var(--text-tertiary)' }}>
            <Sparkles size={11} />
            预设：
          </span>
          {STARTER_PROMPTS.map((tpl) => (
            <button
              key={tpl.label}
              type="button"
              onClick={() => {
                setContent(tpl.content)
                setTagsRaw(tpl.tags)
              }}
              className="pill-chip h-6 text-[10.5px]"
            >
              {tpl.label}
            </button>
          ))}
        </div>

        <textarea
          value={content}
          onChange={(e) => setContent(e.target.value)}
          rows={6}
          placeholder="输入常用回复、开发命令或动态 Prompt 模板，如：请审查下面代码：\n\n{{clipboard_redacted}}"
          className="w-full p-3 rounded-xl text-[12.5px] font-mono outline-none resize-y selectable-text"
          style={{
            background: 'var(--bg-input)',
            border: '1px solid var(--border-card)',
            color: 'var(--text-primary)',
          }}
          autoFocus
        />

        {/* Variable Insertion Chips */}
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[10.5px]" style={{ color: 'var(--text-tertiary)' }}>
            插入变量：
          </span>
          {TEMPLATE_VARS.map((v) => (
            <button
              key={v.token}
              type="button"
              onClick={() => insertToken(v.token)}
              className="px-2 py-0.5 rounded-md text-[10.5px] font-mono transition-colors hover:brightness-110"
              style={{
                background: 'color-mix(in srgb, var(--color-primary) 14%, var(--bg-surface))',
                color: 'var(--color-primary-light)',
                border: '1px solid color-mix(in srgb, var(--color-primary) 28%, transparent)',
              }}
              title={v.label}
            >
              + {v.token}
            </button>
          ))}
        </div>

        <input
          type="text"
          value={tagsRaw}
          onChange={(e) => setTagsRaw(e.target.value)}
          placeholder="标签（逗号或空格分隔，如：AI, 模板, 常用命令）"
          className="w-full px-3 py-2 rounded-xl text-[12px] outline-none selectable-text"
          style={{
            background: 'var(--bg-input)',
            border: '1px solid var(--border-card)',
            color: 'var(--text-primary)',
          }}
        />

        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setPinned((v) => !v)}
              className={`pill-chip ${pinned ? 'active' : ''}`}
            >
              <Pin size={12} />
              <span>置顶</span>
            </button>
            <button
              type="button"
              onClick={() => setFavorited((v) => !v)}
              className={`pill-chip ${favorited ? 'active' : ''}`}
            >
              <Heart size={12} />
              <span>收藏</span>
            </button>
          </div>

          <div className="flex items-center gap-2">
            <button type="button" onClick={() => setOpen(false)} className="btn-secondary">
              取消
            </button>
            <button type="submit" disabled={saving || !content.trim()} className="btn-primary disabled:opacity-45">
              <Plus size={14} />
              <span>保存片段</span>
            </button>
          </div>
        </div>
      </form>
    </div>
  )
}

export default QuickAddDialog
