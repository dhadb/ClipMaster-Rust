/** Parse RFC-4180 CSV or TSV text into rows if it looks cleanly tabular (>=2 rows, >=2 cols). */
export function parseTabularText(raw: string): { delimiter: string; rows: string[][] } | null {
  const trimmed = raw.trim()
  if (!trimmed || !trimmed.includes('\n')) return null
  const lines = trimmed.split(/\r?\n/).filter((l) => l.length > 0)
  if (lines.length < 2 || lines.length > 500) return null
  const first = lines[0]
  const tabCount = (first.match(/\t/g) || []).length
  const commaCount = (first.match(/,/g) || []).length
  const delimiter = tabCount >= 1 && tabCount >= commaCount ? '\t' : commaCount >= 1 ? ',' : null
  if (!delimiter) return null

  const parseLine = (line: string): string[] => {
    const out: string[] = []
    let cur = ''
    let inQuotes = false
    for (let i = 0; i < line.length; i++) {
      const ch = line[i]
      if (inQuotes) {
        if (ch === '"') {
          if (line[i + 1] === '"') {
            cur += '"'
            i++
          } else {
            inQuotes = false
          }
        } else {
          cur += ch
        }
      } else if (ch === '"' && delimiter === ',') {
        inQuotes = true
      } else if (ch === delimiter) {
        out.push(cur.trim())
        cur = ''
      } else {
        cur += ch
      }
    }
    out.push(cur.trim())
    return out
  }

  const rows = lines.map(parseLine)
  const cols = rows[0].length
  if (cols < 2 || cols > 40) return null
  const consistent = rows.filter((r) => r.length === cols).length / rows.length >= 0.8
  if (!consistent) return null
  return { delimiter, rows }
}
