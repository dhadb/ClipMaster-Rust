import React from 'react'
import { resolveLanguage } from '@/i18n'
import { useClipboardStore } from '@/store/clipboardStore'
import type { LanguageSetting } from '@/types/clipboard'

interface ErrorBoundaryProps {
  children: React.ReactNode
}

interface ErrorBoundaryState {
  error: Error | null
  copied: boolean
}

/**
 * Resolve the current language defensively. The boundary may render after the
 * store or theme layer has failed, so every read is guarded and we fall back to
 * the browser locale — the same heuristic `resolveLanguage` uses for 'system'.
 */
function currentLanguage(): 'zh-CN' | 'en-US' {
  try {
    const setting = useClipboardStore.getState().settings?.language as LanguageSetting | undefined
    return resolveLanguage(setting ?? 'system')
  } catch {
    const nav = typeof navigator !== 'undefined' ? navigator.language : 'zh-CN'
    return nav.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en-US'
  }
}

function currentVersion(): string {
  try {
    return useClipboardStore.getState().appVersion || 'unknown'
  } catch {
    return 'unknown'
  }
}

/**
 * Top-level error boundary. Renders a full-window fallback that works with the
 * frameless, transparent desktop shell: an opaque, theme-aware panel with a
 * centered card, the error details, and recovery actions.
 */
class ErrorBoundary extends React.Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { error: null, copied: false }

  static getDerivedStateFromError(error: Error): Partial<ErrorBoundaryState> {
    return { error }
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    // Surface the failure in the devtools / log file for later diagnosis.
    console.error('ClipMaster UI crashed:', error, info.componentStack)
  }

  private handleReload = () => {
    window.location.reload()
  }

  private handleCopy = async () => {
    const { error } = this.state
    const lang = currentLanguage()
    const version = currentVersion()
    const now = new Date().toISOString()

    const diagnostics = [
      `ClipMaster v${version}`,
      `Time: ${now}`,
      `UserAgent: ${typeof navigator !== 'undefined' ? navigator.userAgent : 'n/a'}`,
      `URL: ${typeof window !== 'undefined' ? window.location.href : 'n/a'}`,
      '',
      `Error: ${error?.name ?? 'Error'}: ${error?.message ?? 'Unknown error'}`,
      '',
      'Stack:',
      error?.stack ?? '(no stack trace)',
    ].join('\n')

    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(diagnostics)
      } else {
        // Fallback for environments where the async clipboard API is blocked.
        const ta = document.createElement('textarea')
        ta.value = diagnostics
        ta.style.position = 'fixed'
        ta.style.opacity = '0'
        document.body.appendChild(ta)
        ta.select()
        document.execCommand('copy')
        document.body.removeChild(ta)
      }
      this.setState({ copied: true })
      window.setTimeout(() => this.setState({ copied: false }), 2200)
    } catch (copyErr) {
      console.error('Failed to copy diagnostics:', copyErr, lang)
    }
  }

  render() {
    if (!this.state.error) return this.props.children

    const { error, copied } = this.state
    const lang = currentLanguage()
    const tx = (zh: string, en: string) => (lang === 'zh-CN' ? zh : en)
    const version = currentVersion()

    return (
      <div
        style={{
          position: 'fixed',
          inset: 0,
          zIndex: 2147483647,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          padding: '24px',
          // Opaque background so the transparent, frameless window never shows
          // the desktop behind a crashed UI.
          backgroundColor: 'hsl(var(--background, 228 15% 9%))',
          color: 'hsl(var(--foreground, 220 18% 95%))',
          fontFamily:
            '"Inter", "Segoe UI", system-ui, -apple-system, "PingFang SC", "Microsoft YaHei", sans-serif',
          overflow: 'auto',
        }}
      >
        <div
          style={{
            width: '100%',
            maxWidth: '640px',
            backgroundColor: 'hsl(var(--popover, 228 15% 13%))',
            border: '1px solid hsl(var(--border-strong, 225 14% 25%))',
            borderRadius: '14px',
            boxShadow:
              '0 24px 64px -16px rgba(0, 0, 0, 0.55), inset 0 1px 0 rgba(255, 255, 255, 0.06)',
            padding: '28px 28px 24px',
            display: 'flex',
            flexDirection: 'column',
            gap: '18px',
          }}
        >
          {/* Header */}
          <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
            <span
              aria-hidden
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: '38px',
                height: '38px',
                flexShrink: 0,
                borderRadius: '10px',
                backgroundColor: 'hsl(var(--destructive, 0 74% 60%) / 0.14)',
                color: 'hsl(var(--destructive, 0 74% 60%))',
              }}
            >
              <svg
                width="20"
                height="20"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0Z" />
                <line x1="12" y1="9" x2="12" y2="13" />
                <line x1="12" y1="17" x2="12.01" y2="17" />
              </svg>
            </span>
            <div style={{ minWidth: 0 }}>
              <h1
                style={{ margin: 0, fontSize: '17px', fontWeight: 600, letterSpacing: '-0.01em' }}
              >
                {tx('界面出现异常', 'Something went wrong')}
              </h1>
              <p
                style={{
                  margin: '3px 0 0',
                  fontSize: '12.5px',
                  color: 'hsl(var(--muted-foreground, 222 12% 58%))',
                }}
              >
                {tx(
                  'ClipMaster 遇到了意外错误，你可以复制诊断信息反馈，或重新加载界面。',
                  'ClipMaster hit an unexpected error. Copy the diagnostics to report it, or reload the app.',
                )}
              </p>
            </div>
          </div>

          {/* Error summary */}
          <div
            style={{
              borderRadius: '10px',
              border: '1px solid hsl(var(--border, 225 14% 18%))',
              backgroundColor: 'hsl(var(--muted, 228 12% 15%) / 0.6)',
              padding: '12px 14px',
              fontFamily: '"JetBrains Mono", "Cascadia Code", ui-monospace, monospace',
              fontSize: '12.5px',
              lineHeight: 1.55,
              color: 'hsl(var(--foreground, 220 18% 95%))',
              wordBreak: 'break-word',
            }}
          >
            <span style={{ color: 'hsl(var(--destructive, 0 74% 60%))', fontWeight: 600 }}>
              {error.name || 'Error'}
            </span>
            <span style={{ color: 'hsl(var(--muted-foreground, 222 12% 58%))' }}>: </span>
            <span>{error.message || tx('未知错误', 'Unknown error')}</span>
          </div>

          {/* Collapsible stack */}
          {error.stack && (
            <details
              style={{ borderRadius: '10px', border: '1px solid hsl(var(--border, 225 14% 18%))' }}
            >
              <summary
                style={{
                  cursor: 'pointer',
                  padding: '9px 14px',
                  fontSize: '12.5px',
                  fontWeight: 500,
                  color: 'hsl(var(--muted-foreground, 222 12% 58%))',
                  userSelect: 'none',
                }}
              >
                {tx('错误堆栈', 'Stack trace')}
              </summary>
              <pre
                style={{
                  margin: 0,
                  padding: '0 14px 14px',
                  maxHeight: '220px',
                  overflow: 'auto',
                  fontFamily: '"JetBrains Mono", "Cascadia Code", ui-monospace, monospace',
                  fontSize: '11.5px',
                  lineHeight: 1.5,
                  color: 'hsl(var(--muted-foreground, 222 12% 58%))',
                  whiteSpace: 'pre-wrap',
                  wordBreak: 'break-word',
                }}
              >
                {error.stack}
              </pre>
            </details>
          )}

          {/* Actions */}
          <div style={{ display: 'flex', alignItems: 'center', gap: '10px', flexWrap: 'wrap' }}>
            <button
              type="button"
              onClick={this.handleCopy}
              style={{
                flex: 1,
                minWidth: '160px',
                height: '38px',
                padding: '0 16px',
                borderRadius: '9px',
                border: '1px solid hsl(var(--border-strong, 225 14% 25%))',
                backgroundColor: 'hsl(var(--secondary, 228 12% 16%))',
                color: 'hsl(var(--secondary-foreground, 220 18% 93%))',
                fontSize: '13px',
                fontWeight: 500,
                cursor: 'pointer',
              }}
            >
              {copied
                ? tx('已复制诊断信息', 'Diagnostics copied')
                : tx('复制诊断信息', 'Copy diagnostics')}
            </button>
            <button
              type="button"
              onClick={this.handleReload}
              style={{
                flex: 1,
                minWidth: '160px',
                height: '38px',
                padding: '0 16px',
                borderRadius: '9px',
                border: '1px solid transparent',
                backgroundColor: 'hsl(var(--primary, 248 89% 70%))',
                color: 'hsl(var(--primary-foreground, 0 0% 100%))',
                fontSize: '13px',
                fontWeight: 600,
                cursor: 'pointer',
              }}
            >
              {tx('重新加载', 'Reload')}
            </button>
          </div>

          <p
            style={{
              margin: 0,
              fontSize: '11px',
              color: 'hsl(var(--muted-foreground, 222 12% 58%))',
              textAlign: 'center',
            }}
          >
            ClipMaster v{version}
          </p>
        </div>
      </div>
    )
  }
}

export default ErrorBoundary
