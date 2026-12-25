import React, { useEffect, useState } from 'react'
import { Keyboard, X } from 'lucide-react'
import { cn } from '@/lib/cn'
import { useTx } from '@/lib/text'
import { Badge } from '@/components/ui/badge'

interface HotkeyRecorderProps {
  value: string
  active: boolean
  allowClear?: boolean
  onChange: (shortcut: string) => void
}

const MODIFIER_KEYS = new Set(['Control', 'Shift', 'Alt', 'Meta'])

function formatKeyFromEvent(e: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null
  const parts: string[] = []
  if (e.ctrlKey || e.metaKey) parts.push('CommandOrControl')
  if (e.altKey) parts.push('Alt')
  if (e.shiftKey) parts.push('Shift')
  if (parts.length === 0) return null

  const code = e.code
  let keyName: string
  if (code.startsWith('Key') && code.length === 4) {
    keyName = code.slice(3).toUpperCase()
  } else if (code.startsWith('Digit') && code.length === 6) {
    keyName = code.slice(5)
  } else if (/^F([1-9]|1[0-2])$/.test(e.key)) {
    keyName = e.key
  } else {
    const special: Record<string, string> = {
      ' ': 'Space',
      Delete: 'Delete',
      Backspace: 'Backspace',
      Insert: 'Insert',
      Home: 'Home',
      End: 'End',
      PageUp: 'PageUp',
      PageDown: 'PageDown',
      ArrowUp: 'Up',
      ArrowDown: 'Down',
      ArrowLeft: 'Left',
      ArrowRight: 'Right',
      Tab: 'Tab',
      Enter: 'Enter',
      Minus: 'Minus',
      Equal: 'Equal',
      BracketLeft: 'BracketLeft',
      BracketRight: 'BracketRight',
      Backquote: 'Backquote',
      Semicolon: 'Semicolon',
      Quote: 'Quote',
      Comma: 'Comma',
      Period: 'Period',
      Slash: 'Slash',
      Backslash: 'Backslash',
    }
    keyName = special[code] ?? special[e.key] ?? ''
  }
  if (!keyName) return null
  parts.push(keyName)
  return parts.join('+')
}

function displayShortcut(raw: string): string {
  return raw.replace('CommandOrControl', 'Ctrl').replace('CmdOrCtrl', 'Ctrl')
}

const HotkeyRecorder: React.FC<HotkeyRecorderProps> = ({
  value,
  active,
  allowClear = false,
  onChange,
}) => {
  const tx = useTx()
  const [recording, setRecording] = useState(false)
  const [hint, setHint] = useState<string | null>(null)

  useEffect(() => {
    if (!recording) return
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      if (e.key === 'Escape') {
        setRecording(false)
        setHint(null)
        return
      }
      if (MODIFIER_KEYS.has(e.key)) {
        setHint(tx('请继续按主键...', 'Press a key with modifiers...'))
        return
      }
      const next = formatKeyFromEvent(e)
      if (!next) {
        const hasMod = e.ctrlKey || e.metaKey || e.altKey || e.shiftKey
        setHint(
          hasMod
            ? tx('暂不支持该按键', 'Key not supported')
            : tx('请至少包含 Ctrl / Alt / Shift 之一', 'Use Ctrl / Alt / Shift + key'),
        )
        return
      }
      setRecording(false)
      setHint(null)
      onChange(next)
    }
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [onChange, recording, tx])

  return (
    <div className="flex items-center gap-2">
      {recording ? (
        <button
          type="button"
          onBlur={() => {
            setRecording(false)
            setHint(null)
          }}
          onClick={() => {
            setRecording(false)
            setHint(null)
          }}
          className="inline-flex h-7 items-center gap-1.5 rounded-md border border-primary bg-primary/15 px-2.5 text-[11.5px] font-medium text-primary animate-pulse"
        >
          <Keyboard className="h-3 w-3" />
          <span>{hint ?? tx('按下快捷键（Esc 取消）', 'Press keys (Esc cancel)')}</span>
        </button>
      ) : (
        <button
          type="button"
          onClick={() => setRecording(true)}
          title={tx('点击录制自定义快捷键', 'Click to record custom shortcut')}
          className={cn(
            'inline-flex h-7 items-center gap-1.5 rounded-md border border-border bg-foreground/[0.04] px-2.5 font-mono text-[11.5px] transition-colors hover:border-primary/50 hover:bg-primary/[0.08]',
            !value && 'text-muted-foreground font-sans',
          )}
        >
          <span>
            {value ? displayShortcut(value) : tx('未设置（点击录制）', 'Click to record')}
          </span>
        </button>
      )}

      {allowClear && value && !recording && (
        <button
          type="button"
          onClick={() => onChange('')}
          title={tx('清除快捷键', 'Clear shortcut')}
          className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition-colors hover:bg-destructive/15 hover:text-destructive"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      )}

      {value ? (
        <Badge
          variant={active ? 'subtle' : 'outline'}
          className={active ? 'text-success' : 'text-warning border-warning/40'}
        >
          {active ? tx('已生效', 'Active') : tx('冲突', 'Conflict')}
        </Badge>
      ) : (
        <Badge variant="subtle" className="text-muted-foreground">
          {tx('已禁用', 'Off')}
        </Badge>
      )}
    </div>
  )
}

export default HotkeyRecorder
