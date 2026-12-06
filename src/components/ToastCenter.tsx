import React from 'react'
import { CheckCircle2, AlertTriangle, Info, RotateCcw, X } from 'lucide-react'
import { useClipboardStore } from '../store/clipboardStore'
import { useI18n } from '../i18n'

const ToastCenter: React.FC = () => {
  const toast = useClipboardStore((s) => s.toast)
  const dismissToast = useClipboardStore((s) => s.dismissToast)
  const restoreLastDeleted = useClipboardStore((s) => s.restoreLastDeleted)
  const notify = useClipboardStore((s) => s.notify)
  const { t } = useI18n()

  if (!toast) return null

  const Icon =
    toast.tone === 'success' ? CheckCircle2 : toast.tone === 'warning' || toast.tone === 'danger' ? AlertTriangle : Info
  const accent =
    toast.tone === 'success'
      ? 'var(--color-success)'
      : toast.tone === 'warning'
        ? 'var(--color-warning)'
        : toast.tone === 'danger'
          ? 'var(--color-danger)'
          : 'var(--color-primary-light)'

  return (
    <div className="fixed bottom-12 left-1/2 -translate-x-1/2 z-50 animate-fade-up pointer-events-auto">
      <div
        className="flex items-center gap-2.5 px-3.5 py-2 rounded-xl text-[12px] font-medium"
        style={{
          background: 'var(--bg-elevated)',
          border: '1px solid var(--border-card-hover)',
          boxShadow: 'var(--shadow-popover)',
          color: 'var(--text-primary)',
        }}
      >
        <Icon size={15} style={{ color: accent }} />
        <span>{toast.message}</span>
        {toast.action === 'undo-delete' && (
          <button
            type="button"
            onClick={() => {
              void restoreLastDeleted().then((count) => {
                dismissToast()
                if (count > 0) notify(t('toast.restored', { count }), 'success')
              })
            }}
            className="flex items-center gap-1 px-2 py-0.5 rounded-md text-[11.5px] font-semibold transition-colors"
            style={{
              background: 'color-mix(in srgb, var(--color-primary) 22%, transparent)',
              color: 'var(--color-primary-light)',
            }}
          >
            <RotateCcw size={11.5} />
            <span>{t('toast.undo')}</span>
          </button>
        )}
        <button type="button" onClick={dismissToast} className="icon-action w-5 h-5">
          <X size={12} />
        </button>
      </div>
    </div>
  )
}

export default ToastCenter
