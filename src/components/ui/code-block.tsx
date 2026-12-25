import React, { useMemo, useState } from 'react'
import { Highlight, themes } from 'prism-react-renderer'
import { Check, Copy } from 'lucide-react'
import { cn } from '@/lib/cn'
import { detectCodeLanguage } from '@/lib/detectLang'

interface CodeBlockProps {
  code: string
  language?: string
  itemType?: string
  isLight?: boolean
  maxHeight?: number
  showLineNumbers?: boolean
  onCopy?: (text: string) => void
  headerExtra?: React.ReactNode
  className?: string
}

export const CodeBlock: React.FC<CodeBlockProps> = ({
  code,
  language,
  itemType,
  isLight = false,
  maxHeight = 320,
  showLineNumbers = true,
  onCopy,
  headerExtra,
  className,
}) => {
  const [copied, setCopied] = useState(false)
  const resolvedLang = useMemo(
    () => language || detectCodeLanguage(code, itemType),
    [code, itemType, language],
  )

  const handleCopy = () => {
    if (onCopy) {
      onCopy(code)
    } else if (navigator.clipboard) {
      void navigator.clipboard.writeText(code)
    }
    setCopied(true)
    setTimeout(() => setCopied(false), 1200)
  }

  return (
    <div
      className={cn(
        'overflow-hidden rounded-lg border border-border bg-foreground/[0.025]',
        className,
      )}
    >
      <div className="flex items-center justify-between border-b border-border/80 bg-foreground/[0.02] px-3 py-1.5">
        <span className="font-mono text-[10.5px] font-medium uppercase tracking-wider text-muted-foreground">
          {resolvedLang}
        </span>
        <div className="flex items-center gap-1">
          {headerExtra}
          <button
            type="button"
            onClick={handleCopy}
            className="inline-flex h-6 items-center gap-1 rounded px-1.5 text-[11px] text-muted-foreground transition-colors hover:bg-foreground/[0.06] hover:text-foreground"
          >
            {copied ? <Check className="h-3 w-3 text-success" /> : <Copy className="h-3 w-3" />}
            <span>{copied ? 'Copied' : 'Copy'}</span>
          </button>
        </div>
      </div>

      <div className="overflow-auto p-3 selectable-text" style={{ maxHeight }}>
        <Highlight
          theme={isLight ? themes.github : themes.vsDark}
          code={code}
          language={resolvedLang}
        >
          {({ className: preClass, style, tokens, getLineProps, getTokenProps }) => (
            <pre
              className={cn(preClass, 'font-mono text-[11.5px] leading-[1.6] bg-transparent m-0')}
              style={{ ...style, background: 'transparent' }}
            >
              {tokens.map((line, i) => (
                <div key={i} {...getLineProps({ line })} className="table-row">
                  {showLineNumbers && (
                    <span className="table-cell select-none pr-3 text-right text-[10.5px] text-muted-foreground/45 tabular-nums">
                      {i + 1}
                    </span>
                  )}
                  <span className="table-cell whitespace-pre-wrap break-words">
                    {line.map((token, key) => (
                      <span key={key} {...getTokenProps({ token })} />
                    ))}
                  </span>
                </div>
              ))}
            </pre>
          )}
        </Highlight>
      </div>
    </div>
  )
}
