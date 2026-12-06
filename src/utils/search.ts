import { match as matchPinyin } from 'pinyin-pro'
import type { ClipboardItem } from '../types/clipboard'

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
  content: string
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
  const content = item.content.toLowerCase()
  const tags = normalizeTags(item.tags).map((t) => t.toLowerCase())
  const workspace = item.workspace?.toLowerCase() || ''
  const sourceApplication = item.sourceApplication?.toLowerCase() || ''
  return {
    item,
    content,
    tags,
    workspace,
    sourceApplication,
    searchable: `${content}\n${tags.join('\n')}\n${workspace}\n${sourceApplication}`,
  }
}

function matchesDoc(doc: SearchDocument, tokens: string[]): boolean {
  const { item, content, tags, workspace, sourceApplication, searchable } = doc
  return tokens.every((token) => {
    if (token.startsWith('#') && token.length > 1) {
      const q = token.slice(1)
      return content.includes(token) || tags.some((t) => t.includes(q))
    }
    if (token.startsWith('type:') && token.length > 5) return item.type.toLowerCase() === token.slice(5)
    if (token.startsWith('workspace:') && token.length > 10) return matchesFuzzy(workspace, token.slice(10))
    if (token.startsWith('app:') && token.length > 4) return matchesFuzzy(sourceApplication, token.slice(4))
    if (token === 'is:pinned') return item.pinned
    if (token === 'is:favorite' || token === 'is:favorited') return item.favorited
    if (token === 'has:image') return Boolean(item.imagePath)
    if (token === 'has:files') return Boolean(item.files?.length)
    if (token === 'has:html') return Boolean(item.html)
    if (token === 'has:rtf') return Boolean(item.rtf)
    if (token === 'has:rich') return Boolean(item.html || item.rtf)
    return matchesFuzzy(searchable, token)
  })
}

export function createClipboardSearchIndex(items: ClipboardItem[]): ClipboardSearchIndex {
  return {
    documents: new Map(items.map((item) => [item.id, buildDoc(item)])),
    queryCache: new Map(),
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
      matchPinyin(content, token, { insensitive: true, precision: 'any' })?.forEach((i) => indexes.add(i))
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
    if (h.length === 3) h = h.split('').map((c) => c + c).join('')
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

  const hex = `#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('').toUpperCase()}`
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
