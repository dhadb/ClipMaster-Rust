import React, { useEffect } from 'react'
import { Toaster, toast as sonnerToast } from 'sonner'
import { useClipboardStore } from '@/store/clipboardStore'
import { useI18n } from '@/i18n'
import { isLightTheme, resolveTheme } from '@/lib/theme'

const ToastCenter: React.FC = () => {
  const toast = useClipboardStore((s) => s.toast)
  const dismissToast = useClipboardStore((s) => s.dismissToast)
  const restoreLastDeleted = useClipboardStore((s) => s.restoreLastDeleted)
  const notify = useClipboardStore((s) => s.notify)
  const themeSetting = useClipboardStore((s) => s.settings.theme)
  const { t } = useI18n()

  const isLight = isLightTheme(
    resolveTheme(themeSetting, window.matchMedia('(prefers-color-scheme: dark)').matches),
  )

  useEffect(() => {
    if (!toast) return
    const options = {
      id: String(toast.id),
      duration: toast.action === 'undo-delete' ? 7000 : 3000,
      onDismiss: () => dismissToast(),
      onAutoClose: () => dismissToast(),
      action:
        toast.action === 'undo-delete'
          ? {
              label: t('toast.undo'),
              onClick: () => {
                void restoreLastDeleted().then((count) => {
                  dismissToast()
                  if (count > 0) notify(t('toast.restored', { count }), 'success')
                })
              },
            }
          : undefined,
    }

    if (toast.tone === 'success') sonnerToast.success(toast.message, options)
    else if (toast.tone === 'warning') sonnerToast.warning(toast.message, options)
    else if (toast.tone === 'danger') sonnerToast.error(toast.message, options)
    else sonnerToast(toast.message, options)
  }, [dismissToast, notify, restoreLastDeleted, t, toast])

  return (
    <Toaster
      theme={isLight ? 'light' : 'dark'}
      position="bottom-center"
      offset={44}
      toastOptions={{
        classNames: {
          toast:
            'border border-border-strong bg-popover/95 text-foreground shadow-xl backdrop-blur-xl text-[12px] rounded-lg',
          actionButton:
            'bg-primary text-primary-foreground font-medium text-[11px] rounded-md px-2.5 py-1',
        },
      }}
    />
  )
}

export default ToastCenter
