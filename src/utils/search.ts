import { match as matchPinyin } from 'pinyin-pro'
import type { ClipboardItem, ForegroundTarget, TemplatePromptField } from '../types/clipboard'

const TEMPLATE_VAR_RE =
  /\{\{\s*(clipboard_redacted|clipboard|date(?::[^}]+)?|time|datetime|uuid|weekday|app|input:[^}]+|choice:[^}]+)\s*\}\}/

const TEMPLATE_VAR_GLOBAL_RE =
  /\{\{\s*(clipboard_redacted|clipboard|date(?::[^}]+)?|time|datetime|uuid|weekday|app|input:[^}]+|choice:[^}]+)\s*\}\}/g

export function hasTemplateVariables(text: string): boolean {
  return text.includes('{{') && TEMPLATE_VAR_RE.test(text)
}

export function extractInteractiveTemplateFields(template: string): TemplatePromptField[] {
  if (!template.includes('{{')) return []
  const seen = new Set<string>()
  const out: TemplatePromptField[] = []
  TEMPLATE_VAR_GLOBAL_RE.lastIndex = 0
  let match: RegExpExecArray | null
  while ((match = TEMPLATE_VAR_GLOBAL_RE.exec(template)) !== null) {
    const token = (match[1] || '').trim()
    if (token.startsWith('input:')) {
      const rest = token.slice(6)
      const sep = rest.indexOf('|')
      const label = (sep >= 0 ? rest.slice(0, sep) : rest).trim()
      const defVal = sep >= 0 ? rest.slice(sep + 1).trim() : ''
      if (!label) continue
      const key = `input:${label}`
      if (seen.has(key)) continue
      seen.add(key)
      out.push({
        key,
        kind: 'input',
        label,
        defaultValue: defVal || undefined,
      })
    } else if (token.startsWith('choice:')) {
      const parts = token
        .slice(7)
        .split('|')
        .map((s) => s.trim())
      const label = parts[0] || ''
      const options = parts.slice(1).filter(Boolean)
      if (!label || options.length === 0) continue
      const key = `choice:${label}`
      if (seen.has(key)) continue
      seen.add(key)
      out.push({
        key,
        kind: 'choice',
        label,
        defaultValue: options[0],
        options,
      })
    }
  }
  return out
}

export const MAX_TAGS = 8
const MAX_TAG_LENGTH = 24
const MAX_SEARCH_CACHE = 32

export function normalizeTags(input: unknown): string[] {
  if (!Array.isArray(input)) return []
  const seen = new Set<string>()
  const out: string[] = []
  for (const raw of input) {
    if (typeof raw !== 'string') continue
    const tag = raw.trim().replace(/^#+/, '').replace(/\s+/g, ' ').slice(0, MAX_TAG_LENGTH)
    const key = tag.toLowerCase()
    if (!tag || seen.has(key)) continue
    seen.add(key)
    out.push(tag)
    if (out.length === MAX_TAGS) break
  }
  return out
}

interface SearchDocument {
  item: ClipboardItem
  title: string
  triggerKeyword: string
  content: string
  ocrText: string
  tags: string[]
  workspace: string
  sourceApplication: string
  searchable: string
}

export interface ClipboardSearchIndex {
  documents: Map<string, SearchDocument>
  queryCache: Map<string, Set<string>>
}

function getTokens(rawQuery: string): string[] {
  return rawQuery.trim().toLowerCase().split(/\s+/).filter(Boolean)
}

function getSubsequenceIndexes(text: string, token: string): number[] | null {
  let cursor = 0
  const indexes: number[] = []
  for (const ch of token) {
    const idx = text.indexOf(ch, cursor)
    if (idx === -1) return null
    indexes.push(idx)
    cursor = idx + 1
  }
  return indexes
}

function matchesFuzzy(text: string, token: string): boolean {
  if (text.includes(token)) return true
  if (getSubsequenceIndexes(text, token)) return true
  if (/^[a-z]+$/i.test(token) && /[\u3400-\u9fff]/.test(text)) {
    return matchPinyin(text, token, { insensitive: true, precision: 'any' }) !== null
  }
  return false
}

function buildDoc(item: ClipboardItem): SearchDocument {
  const title = item.title?.toLowerCase() || ''
  const triggerKeyword = item.triggerKeyword?.toLowerCase() || ''
  const content = item.content.toLowerCase()
  const ocrText = item.ocrText?.toLowerCase() || ''
  const tags = normalizeTags(item.tags).map((t) => t.toLowerCase())
  const workspace = item.workspace?.toLowerCase() || ''
  const sourceApplication = item.sourceApplication?.toLowerCase() || ''
  return {
    item,
    title,
    triggerKeyword,
    content,
    ocrText,
    tags,
    workspace,
    sourceApplication,
    searchable: `${title}\n${triggerKeyword}\n${content}\n${ocrText}\n${tags.join('\n')}\n${workspace}\n${sourceApplication}`,
  }
}

function matchesDoc(doc: SearchDocument, tokens: string[]): boolean {
  const { item, title, content, ocrText, tags, workspace, sourceApplication, searchable } = doc
  return tokens.every((token) => {
    if (token.startsWith('#') && token.length > 1) {
      const q = token.slice(1)
      return (
        title.includes(token) ||
        content.includes(token) ||
        ocrText.includes(token) ||
        tags.some((t) => t.includes(q))
      )
    }
    if (token.startsWith('type:') && token.length > 5)
      return item.type.toLowerCase() === token.slice(5)
    if (token.startsWith('workspace:') && token.length > 10)
      return matchesFuzzy(workspace, token.slice(10))
    if (token.startsWith('app:') && token.length > 4)
      return matchesFuzzy(sourceApplication, token.slice(4))
    if (token === 'is:pinned') return item.pinned
    if (token === 'is:favorite' || token === 'is:favorited') return item.favorited
    if (token === 'has:title') return Boolean(item.title?.trim())
    if (token === 'has:trigger') return Boolean(item.triggerKeyword?.trim())
    if (token === 'has:image') return Boolean(item.imagePath)
    if (token === 'has:ocr') return Boolean(item.ocrText?.trim())
    if (token === 'has:template')
      return Boolean(item.hasTemplate ?? hasTemplateVariables(item.content))
    if (token === 'has:files') return Boolean(item.files?.length)
    if (token === 'has:html') return Boolean(item.html || item.hasHtml)
    if (token === 'has:rtf') return Boolean(item.rtf || item.hasRtf)
    if (token === 'has:rich') return Boolean(item.html || item.hasHtml || item.rtf || item.hasRtf)
    return matchesFuzzy(searchable, token)
  })
}

function isStructuredToken(token: string): boolean {
  return (
    token.startsWith('#') ||
    token.startsWith('type:') ||
    token.startsWith('workspace:') ||
    token.startsWith('app:') ||
    token.startsWith('is:') ||
    token.startsWith('has:')
  )
}

export function hasFreeTextTokens(rawQuery: string): boolean {
  return getTokens(rawQuery).some((t) => !isStructuredToken(t))
}

export function matchesStructuredFilters(item: ClipboardItem, rawQuery: string): boolean {
  const structured = getTokens(rawQuery).filter(isStructuredToken)
  if (structured.length === 0) return true
  return matchesDoc(buildDoc(item), structured)
}

export function createClipboardSearchIndex(items: ClipboardItem[]): ClipboardSearchIndex {
  return {
    documents: new Map(items.map((item) => [item.id, buildDoc(item)])),
    queryCache: new Map(),
  }
}

export function upsertSearchDocument(index: ClipboardSearchIndex, item: ClipboardItem): void {
  index.documents.set(item.id, buildDoc(item))
  index.queryCache.clear()
}

export function removeSearchDocument(index: ClipboardSearchIndex, id: string): void {
  if (index.documents.delete(id)) {
    index.queryCache.clear()
  }
}

export function searchClipboardIndex(index: ClipboardSearchIndex, rawQuery: string): Set<string> {
  const normalized = rawQuery.trim().toLowerCase().replace(/\s+/g, ' ')
  if (!normalized) return new Set(index.documents.keys())
  const cached = index.queryCache.get(normalized)
  if (cached) return cached

  const tokens = getTokens(normalized)
  const matches = new Set<string>()
  for (const [id, doc] of index.documents) {
    if (matchesDoc(doc, tokens)) matches.add(id)
  }
  if (index.queryCache.size >= MAX_SEARCH_CACHE) {
    const first = index.queryCache.keys().next().value
    if (first) index.queryCache.delete(first)
  }
  index.queryCache.set(normalized, matches)
  return matches
}

export function getHighlightIndexes(content: string, rawQuery: string): number[] {
  const lower = content.toLowerCase()
  const indexes = new Set<number>()
  for (const token of getTokens(rawQuery)) {
    if (
      token.startsWith('#') ||
      token.startsWith('type:') ||
      token.startsWith('workspace:') ||
      token.startsWith('app:') ||
      token.startsWith('is:') ||
      token.startsWith('has:')
    ) {
      continue
    }
    const exact = lower.indexOf(token)
    if (exact >= 0) {
      for (let i = exact; i < exact + token.length; i += 1) indexes.add(i)
      continue
    }
    const fuzzy = getSubsequenceIndexes(lower, token)
    if (fuzzy) {
      fuzzy.forEach((i) => indexes.add(i))
      continue
    }
    if (/^[a-z]+$/i.test(token) && /[\u3400-\u9fff]/.test(content)) {
      matchPinyin(content, token, { insensitive: true, precision: 'any' })?.forEach((i) =>
        indexes.add(i),
      )
    }
  }
  return [...indexes].sort((a, b) => a - b)
}

export function cleanTrackingUrl(raw: string): string {
  try {
    const url = new URL(raw.trim())
    const dropKeys = [
      'utm_source',
      'utm_medium',
      'utm_campaign',
      'utm_term',
      'utm_content',
      'fbclid',
      'gclid',
      'spm',
      'from',
      'vd_source',
      'share_source',
      'ref',
    ]
    dropKeys.forEach((k) => url.searchParams.delete(k))
    return url.toString()
  } catch {
    return raw.trim()
  }
}

export function parseColorFormats(raw: string): { hex: string; rgb: string; hsl: string } | null {
  const s = raw.trim()
  let r = 0
  let g = 0
  let b = 0

  const hexMatch = s.match(/^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i)
  if (hexMatch) {
    let h = hexMatch[1]
    if (h.length === 3)
      h = h
        .split('')
        .map((c) => c + c)
        .join('')
    r = parseInt(h.slice(0, 2), 16)
    g = parseInt(h.slice(2, 4), 16)
    b = parseInt(h.slice(4, 6), 16)
  } else {
    const rgbMatch = s.match(/^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i)
    if (!rgbMatch) return null
    r = Math.min(255, Number(rgbMatch[1]))
    g = Math.min(255, Number(rgbMatch[2]))
    b = Math.min(255, Number(rgbMatch[3]))
  }

  const hex = `#${[r, g, b]
    .map((v) => v.toString(16).padStart(2, '0'))
    .join('')
    .toUpperCase()}`
  const rgb = `rgb(${r}, ${g}, ${b})`
  const rn = r / 255
  const gn = g / 255
  const bn = b / 255
  const max = Math.max(rn, gn, bn)
  const min = Math.min(rn, gn, bn)
  const l = (max + min) / 2
  let hVal = 0
  let sVal = 0
  if (max !== min) {
    const d = max - min
    sVal = l > 0.5 ? d / (2 - max - min) : d / (max + min)
    if (max === rn) hVal = ((gn - bn) / d + (gn < bn ? 6 : 0)) / 6
    else if (max === gn) hVal = ((bn - rn) / d + 2) / 6
    else hVal = ((rn - gn) / d + 4) / 6
  }
  const hsl = `hsl(${Math.round(hVal * 360)}, ${Math.round(sVal * 100)}%, ${Math.round(l * 100)}%)`
  return { hex, rgb, hsl }
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export function isVerificationCodeText(text: string): boolean {
  const trimmed = text.trim()
  if (!/^\d{4,8}$/.test(trimmed)) return false
  if (trimmed.length === 4) {
    const n = Number(trimmed)
    if (n >= 1900 && n <= 2099) return false
    if (/^(\d)\1+$/.test(trimmed)) return false
    let asc = true
    let desc = true
    for (let i = 1; i < 4; i++) {
      const d = trimmed.charCodeAt(i) - trimmed.charCodeAt(i - 1)
      if (d !== 1) asc = false
      if (d !== -1) desc = false
    }
    if (asc || desc) return false
  }
  return true
}

export type TargetCategory = 'ide' | 'browser' | 'markdown' | 'chat' | 'office' | 'other'

export function classifyTargetCategory(appKey?: string | null): TargetCategory {
  const key = (appKey || '').trim().toLowerCase()
  if (!key) return 'other'
  if (
    [
      'code',
      'cursor',
      'windsurf',
      'devenv',
      'idea64',
      'rustrover64',
      'pycharm64',
      'webstorm64',
      'goland64',
      'clion64',
      'sublime_text',
      'zed',
      'fleet',
      'windowsterminal',
      'wt',
      'powershell',
      'pwsh',
      'cmd',
      'alacritty',
      'wezterm-gui',
      'mintty',
    ].includes(key)
  ) {
    return 'ide'
  }
  if (['chrome', 'msedge', 'firefox', 'arc', 'brave', 'vivaldi', 'opera'].includes(key)) {
    return 'browser'
  }
  if (['obsidian', 'typora', 'logseq', 'marktext', 'zettlr', 'joplin', 'notion'].includes(key)) {
    return 'markdown'
  }
  if (
    [
      'wechat',
      'weixin',
      'qq',
      'feishu',
      'lark',
      'dingtalk',
      'slack',
      'discord',
      'telegram',
      'wxwork',
      'teams',
      'notepad',
      'notepad++',
    ].includes(key)
  ) {
    return 'chat'
  }
  if (['winword', 'excel', 'powerpnt', 'wps', 'onenote'].includes(key)) {
    return 'office'
  }
  return 'other'
}

export function computeContextRelevance(
  item: ClipboardItem,
  target: ForegroundTarget | null,
  nowMs = Date.now(),
): number {
  const category = classifyTargetCategory(target?.applicationKey)
  // Smooth recency base (0..100, half-life ~45 min so brand-new copies still feel natural)
  const ageMin = Math.max(0, (nowMs - item.timestamp) / 60_000)
  let score = 100 / (1 + ageMin / 45)

  // Very fresh items (< 2 minutes) stay near the top regardless of type
  if (ageMin < 2) score += 35

  if (category === 'ide') {
    if (item.type === 'code' || item.type === 'json') score += 45
    else if (item.type === 'file-path' || item.type === 'file-list') score += 32
    else if (hasTemplateVariables(item.content)) score += 26
    if (classifyTargetCategory(item.sourceApplication) === 'ide') score += 12
  } else if (category === 'browser') {
    if (item.type === 'link' || item.type === 'email' || item.type === 'phone') score += 42
    else if (isVerificationCodeText(item.content)) score += 55
    else if (hasTemplateVariables(item.content)) score += 36
    else if (item.favorited) score += 20
  } else if (category === 'markdown') {
    if (item.type === 'markdown' || item.type === 'image') score += 44
    else if (item.type === 'link' || item.type === 'code') score += 24
  } else if (category === 'chat') {
    if (item.type === 'image' || item.type === 'link' || item.type === 'text') score += 28
    if (item.favorited) score += 20
  }

  return score
}
