import React, { useState } from 'react'
import { Heart, Pin, Plus, X } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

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
        className="w-full max-w-md rounded-2xl p-5 space-y-4 animate-fade-up"
        style={{
          background: 'var(--bg-elevated)',
          border: '1px solid var(--border-card-hover)',
          boxShadow: 'var(--shadow-popover)',
        }}
      >
        <div className="flex items-center justify-between">
          <h2 className="text-[14.5px] font-semibold" style={{ color: 'var(--text-primary)' }}>
            {t('search.addSnippet')}
          </h2>
          <button type="button" onClick={() => setOpen(false)} className="icon-action">
            <X size={16} />
          </button>
        </div>

        <textarea
          value={content}
          onChange={(e) => setContent(e.target.value)}
          rows={6}
          placeholder="输入常用回复、开发命令、模板文本或链接..."
          className="w-full p-3 rounded-xl text-[13px] outline-none resize-y selectable-text"
          style={{
            background: 'var(--bg-input)',
            border: '1px solid var(--border-card)',
            color: 'var(--text-primary)',
          }}
          autoFocus
        />

        <input
          type="text"
          value={tagsRaw}
          onChange={(e) => setTagsRaw(e.target.value)}
          placeholder="标签（逗号或空格分隔，如：开发, 常用命令）"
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
