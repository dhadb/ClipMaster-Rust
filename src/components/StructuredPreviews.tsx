import React, { useMemo, useState } from 'react'
import { ChevronDown, ChevronRight, Copy, Search } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useTx } from '@/lib/text'
import { parseTabularText } from '@/lib/tabular'

export const CsvTablePreview: React.FC<{
  raw: string
  onCopy: (text: string, label: string) => void
}> = ({ raw, onCopy }) => {
  const tx = useTx()
  const [filter, setFilter] = useState('')
  const parsed = useMemo(() => parseTabularText(raw), [raw])
  if (!parsed) return null

  const header = parsed.rows[0]
  const body = parsed.rows.slice(1)
  const q = filter.trim().toLowerCase()
  const visible = q ? body.filter((r) => r.some((cell) => cell.toLowerCase().includes(q))) : body

  const toMarkdown = () => {
    const esc = (s: string) => s.replace(/\|/g, '\\|')
    const lines = [
      `| ${header.map(esc).join(' | ')} |`,
      `| ${header.map(() => '---').join(' | ')} |`,
      ...visible.map((r) => `| ${header.map((_, i) => esc(r[i] ?? '')).join(' | ')} |`),
    ]
    onCopy(lines.join('\n'), tx('已复制 Markdown 表格', 'Copied Markdown table'))
  }

  const toSqlInsert = () => {
    const colNames = header.map((c) => c.replace(/[^a-zA-Z0-9_]/g, '_') || 'col').join(', ')
    const sqlVal = (v: string) => `'${v.replace(/'/g, "''")}'`
    const stmts = visible.map(
      (r) =>
        `INSERT INTO table_name (${colNames}) VALUES (${header.map((_, i) => sqlVal(r[i] ?? '')).join(', ')});`,
    )
    onCopy(stmts.join('\n'), tx('已复制 SQL INSERT 语句', 'Copied SQL INSERT'))
  }

  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-center gap-1.5">
        <div className="relative flex-1 min-w-[140px]">
          <Search className="pointer-events-none absolute left-2 top-1/2 h-3 w-3 -translate-y-1/2 text-muted-foreground" />
          <Input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder={tx('筛选表格行…', 'Filter rows…')}
            className="h-7 pl-6 text-[11px]"
          />
        </div>
        <Button type="button" variant="secondary" size="xs" onClick={toMarkdown}>
          <Copy className="h-3 w-3" />
          <span>MD</span>
        </Button>
        <Button type="button" variant="outline" size="xs" onClick={toSqlInsert}>
          <Copy className="h-3 w-3" />
          <span>SQL</span>
        </Button>
      </div>
      <div className="max-h-60 overflow-auto rounded-lg border border-border">
        <table className="w-full border-collapse text-left text-[11px]">
          <thead className="sticky top-0 bg-elevated">
            <tr>
              {header.map((col, idx) => (
                <th
                  key={idx}
                  className="border-b border-border px-2 py-1.5 font-semibold text-foreground whitespace-nowrap"
                >
                  {col || `#${idx + 1}`}
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="divide-y divide-border/60">
            {visible.slice(0, 100).map((row, ri) => (
              <tr key={ri} className="hover:bg-foreground/[0.03]">
                {header.map((_, ci) => (
                  <td
                    key={ci}
                    className="px-2 py-1 font-mono text-muted-foreground whitespace-nowrap"
                  >
                    {row[ci] ?? ''}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="text-[10.5px] text-muted-foreground">
        {tx(
          `共 ${visible.length} 行 × ${header.length} 列`,
          `${visible.length} rows × ${header.length} cols`,
        )}
      </div>
    </div>
  )
}

interface JsonNodeProps {
  name?: string
  value: unknown
  path: string
  depth: number
  onCopy: (text: string, label: string) => void
}

const JsonTreeNode: React.FC<JsonNodeProps> = ({ name, value, path, depth, onCopy }) => {
  const tx = useTx()
  const isObj = value !== null && typeof value === 'object'
  const isArr = Array.isArray(value)
  const [open, setOpen] = useState(depth < 2)

  if (!isObj) {
    const color =
      typeof value === 'string'
        ? 'text-success'
        : typeof value === 'number'
          ? 'text-primary'
          : typeof value === 'boolean'
            ? 'text-warning'
            : 'text-muted-foreground'
    return (
      <div
        className="flex items-start gap-1 rounded px-1 py-0.5 hover:bg-foreground/[0.05] cursor-pointer font-mono text-[11.5px]"
        style={{ paddingLeft: depth * 12 + 4 }}
        onClick={() => onCopy(path, tx(`已复制路径 ${path}`, `Copied ${path}`))}
        title={tx(`点击复制 JSONPath: ${path}`, `Click to copy JSONPath: ${path}`)}
      >
        {name !== undefined && <span className="text-foreground shrink-0">{name}:</span>}
        <span className={`${color} break-all`}>{JSON.stringify(value)}</span>
      </div>
    )
  }

  const entries = isArr
    ? (value as unknown[]).map((v, i) => [String(i), v, `${path}[${i}]`] as const)
    : Object.entries(value as Record<string, unknown>).map(
        ([k, v]) =>
          [
            k,
            v,
            /^[a-zA-Z_$][a-zA-Z0-9_$]*$/.test(k) ? `${path}.${k}` : `${path}[${JSON.stringify(k)}]`,
          ] as const,
      )

  return (
    <div className="font-mono text-[11.5px]">
      <div
        className="flex items-center gap-1 rounded px-1 py-0.5 hover:bg-foreground/[0.05] cursor-pointer"
        style={{ paddingLeft: depth * 12 }}
      >
        <button
          type="button"
          onClick={() => setOpen((o) => !o)}
          className="flex h-4 w-4 items-center justify-center text-muted-foreground"
        >
          {open ? <ChevronDown className="h-3 w-3" /> : <ChevronRight className="h-3 w-3" />}
        </button>
        <span
          className="flex-1 truncate"
          onClick={() => onCopy(path, tx(`已复制路径 ${path}`, `Copied ${path}`))}
          title={tx(`点击复制 JSONPath: ${path}`, `Click to copy JSONPath: ${path}`)}
        >
          {name !== undefined && <span className="text-foreground">{name}: </span>}
          <span className="text-muted-foreground">
            {isArr ? `[${entries.length}]` : `{${entries.length}}`}
          </span>
        </span>
      </div>
      {open &&
        entries
          .slice(0, 120)
          .map(([k, v, childPath]) => (
            <JsonTreeNode
              key={childPath}
              name={isArr ? `[${k}]` : k}
              value={v}
              path={childPath}
              depth={depth + 1}
              onCopy={onCopy}
            />
          ))}
    </div>
  )
}

export const JsonTreePreview: React.FC<{
  raw: string
  onCopy: (text: string, label: string) => void
}> = ({ raw, onCopy }) => {
  const parsed = useMemo(() => {
    try {
      return { ok: true as const, value: JSON.parse(raw) }
    } catch {
      return { ok: false as const, value: null }
    }
  }, [raw])
  if (!parsed.ok) return null
  return (
    <div className="max-h-64 overflow-auto rounded-lg border border-border bg-foreground/[0.02] p-2 selectable-text">
      <JsonTreeNode value={parsed.value} path="$" depth={0} onCopy={onCopy} />
    </div>
  )
}

function sanitizeHtmlForSandbox(raw: string): string {
  // Strip CF_HTML header if present
  const startIdx = raw.indexOf('<!--StartFragment-->')
  const endIdx = raw.indexOf('<!--EndFragment-->')
  let fragment =
    startIdx >= 0 && endIdx > startIdx
      ? raw.slice(startIdx + '<!--StartFragment-->'.length, endIdx)
      : raw
  fragment = fragment
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, '')
    .replace(/<meta\b[^>]*http-equiv\s*=\s*["']?refresh["']?[^>]*>/gi, '')
    .replace(/<link\b[^>]*>/gi, '')
    .replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '')
  const csp =
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src data: blob:; style-src \'unsafe-inline\';">'
  return `<!doctype html><html><head><meta charset="utf-8">${csp}<style>body{font-family:system-ui,sans-serif;font-size:13px;line-height:1.5;color:#18181b;margin:10px;background:#fff;word-break:break-word;}img{max-width:100%;height:auto;}pre{background:#f4f4f5;padding:8px;border-radius:6px;overflow:auto;}</style></head><body>${fragment}</body></html>`
}

export const SafeHtmlPreview: React.FC<{ html: string }> = ({ html }) => {
  const srcDoc = useMemo(() => sanitizeHtmlForSandbox(html), [html])
  return (
    <iframe
      title="HTML Preview"
      sandbox=""
      referrerPolicy="no-referrer"
      srcDoc={srcDoc}
      className="h-56 w-full rounded-lg border border-border bg-white"
    />
  )
}
