import { describe, expect, it } from 'vitest'
import {
  cleanTrackingUrl,
  createClipboardSearchIndex,
  getHighlightIndexes,
  isVerificationCodeText,
  parseColorFormats,
  searchClipboardIndex,
} from './search'
import type { ClipboardItem } from '../types/clipboard'

const sampleItems: ClipboardItem[] = [
  {
    id: '1',
    content: 'git push origin main',
    type: 'code',
    timestamp: Date.now(),
    firstTimestamp: Date.now(),
    copyCount: 3,
    pinned: true,
    favorited: false,
    workspace: 'VS Code',
    sourceApplication: 'Code',
    tags: ['git', '开发'],
  },
  {
    id: '2',
    content: '剪贴板历史管理器测试',
    type: 'text',
    timestamp: Date.now() - 1000,
    firstTimestamp: Date.now() - 1000,
    copyCount: 1,
    pinned: false,
    favorited: true,
    workspace: 'Chrome',
    sourceApplication: 'chrome',
    tags: ['产品'],
  },
]

describe('search & helpers', () => {
  it('supports fuzzy, pinyin, tag, and operator queries', () => {
    const idx = createClipboardSearchIndex(sampleItems)
    expect(searchClipboardIndex(idx, 'git pu').has('1')).toBe(true)
    expect(searchClipboardIndex(idx, 'is:pinned').has('1')).toBe(true)
    expect(searchClipboardIndex(idx, 'is:favorite').has('2')).toBe(true)
    expect(searchClipboardIndex(idx, '#开发').has('1')).toBe(true)
    expect(searchClipboardIndex(idx, 'jtb').has('2')).toBe(true) // offline pinyin!
    expect(searchClipboardIndex(idx, 'type:code').has('1')).toBe(true)
    expect(searchClipboardIndex(idx, 'type:code').has('2')).toBe(false)
  })

  it('computes highlight indexes for exact and pinyin matches', () => {
    expect(getHighlightIndexes('git push', 'push')).toEqual([4, 5, 6, 7])
    expect(getHighlightIndexes('剪贴板', 'jtb').length).toBeGreaterThan(0)
  })

  it('cleans tracking query parameters from URLs', () => {
    const cleaned = cleanTrackingUrl('https://example.com/post?id=42&utm_source=twitter&spm=123')
    expect(cleaned).toBe('https://example.com/post?id=42')
  })

  it('parses HEX and RGB color formats', () => {
    const c = parseColorFormats('#6d5dfc')
    expect(c?.hex).toBe('#6D5DFC')
    expect(c?.rgb).toBe('rgb(109, 93, 252)')
    expect(c?.hsl).toContain('hsl(')
  })

  it('guards against false-positive 4-digit verification codes', () => {
    expect(isVerificationCodeText('2026')).toBe(false)
    expect(isVerificationCodeText('8888')).toBe(false)
    expect(isVerificationCodeText('1234')).toBe(false)
    expect(isVerificationCodeText('592813')).toBe(true)
  })
})
