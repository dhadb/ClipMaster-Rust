/**
 * Lightweight language detector for prism-react-renderer so clipboard code/json
 * snippets render with accurate syntax highlighting.
 */
export function detectCodeLanguage(code: string, itemType?: string): string {
  if (itemType === 'json') return 'json'
  if (itemType === 'markdown') return 'markdown'

  const s = code.trim()
  if (!s) return 'typescript'

  if ((s.startsWith('{') || s.startsWith('[')) && /"[\w-]+"\s*:/.test(s)) return 'json'
  if (/\b(pub\s+fn|fn\s+\w+|let\s+mut|impl\b|&str\b|match\s+\w+|#\[derive)/.test(s)) return 'rust'
  if (/\b(def\s+\w+\(|import\s+\w+|from\s+\w+\s+import|elif\b|None\b|True\b)/.test(s))
    return 'python'
  if (/\b(SELECT|INSERT\s+INTO|UPDATE\s+\w+\s+SET|DELETE\s+FROM|CREATE\s+TABLE)\b/i.test(s))
    return 'sql'
  if (/^#!\/bin\/|^\s*(\$\s+|\b(pnpm|npm|git|cargo|docker|curl)\s+)/m.test(s)) return 'bash'
  if (/^<\?xml|^<!DOCTYPE|<[a-zA-Z][\w-]*(\s+[^>]*)?>[\s\S]*<\/[a-zA-Z][\w-]*>/.test(s)) {
    return /\b(className=|useState|useEffect|React\.)/.test(s) ? 'tsx' : 'markup'
  }
  if (/^(\.|#|--)[a-zA-Z_-][\w-]*\s*\{|\b(display|background|border-radius|color)\s*:/m.test(s))
    return 'css'
  if (/\b(interface|type|const|let|export|import|async|function|=>)\b/.test(s)) {
    return /<\w+[\s>]/.test(s) ? 'tsx' : 'typescript'
  }
  return 'typescript'
}
