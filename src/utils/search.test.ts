import { describe, expect, it } from 'vitest'
import {
  cleanTrackingUrl,
  computeContextRelevance,
  createClipboardSearchIndex,
  extractInteractiveTemplateFields,
  getHighlightIndexes,
  hasFreeTextTokens,
  hasTemplateVariables,
  isVerificationCodeText,
  matchesStructuredFilters,
  parseColorFormats,
  removeSearchDocument,
  searchClipboardIndex,
  upsertSearchDocument,
} from './search'
import type { ClipboardItem, ForegroundTarget } from '../types/clipboard'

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
  {
    id: '3',
    content: '[图片] abcd1234',
    type: 'image',
    timestamp: Date.now() - 2000,
    firstTimestamp: Date.now() - 2000,
    copyCount: 1,
    pinned: false,
    favorited: false,
    imagePath: 'C:/images/abcd1234.png',
    ocrText: '订单号 20261206998 支付报错 ERR_TIMEOUT',
  },
  {
    id: '4',
    title: 'Code Review Prompt',
    content: '请帮我审查下面代码：\n\n{{clipboard_redacted}}',
    type: 'text',
    timestamp: Date.now() - 3000,
    firstTimestamp: Date.now() - 3000,
    copyCount: 2,
    pinned: false,
    favorited: true,
    tags: ['AI'],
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

  it('searches image screenshots via offline OCR text and pinyin', () => {
    const idx = createClipboardSearchIndex(sampleItems)
    expect(searchClipboardIndex(idx, 'ERR_TIMEOUT').has('3')).toBe(true)
    expect(searchClipboardIndex(idx, '订单号').has('3')).toBe(true)
    expect(searchClipboardIndex(idx, 'ddh').has('3')).toBe(true) // pinyin search on OCR image!
    expect(searchClipboardIndex(idx, 'has:ocr').has('3')).toBe(true)
    expect(searchClipboardIndex(idx, 'has:ocr').has('1')).toBe(false)
  })

  it('detects dynamic template variables and supports has:template', () => {
    expect(hasTemplateVariables('hello {{clipboard}}')).toBe(true)
    expect(hasTemplateVariables('today {{date:YYYY/MM/DD}}')).toBe(true)
    expect(hasTemplateVariables('plain text')).toBe(false)
    const idx = createClipboardSearchIndex(sampleItems)
    expect(searchClipboardIndex(idx, 'has:template').has('4')).toBe(true)
    expect(searchClipboardIndex(idx, 'has:template').has('1')).toBe(false)
  })

  it('boosts code items in IDE and links/templates in browser', () => {
    const now = Date.now()
    const codeItem: ClipboardItem = {
      ...sampleItems[0],
      timestamp: now - 30 * 60_000,
      pinned: false,
    }
    const linkItem: ClipboardItem = {
      id: 'link-1',
      content: 'https://chat.openai.com',
      type: 'link',
      timestamp: now - 30 * 60_000,
      firstTimestamp: now - 30 * 60_000,
      copyCount: 1,
      pinned: false,
      favorited: false,
    }
    const vscodeTarget: ForegroundTarget = {
      hwnd: '1',
      processId: 10,
      processName: 'Code',
      applicationKey: 'code',
      workspace: 'VS Code',
      capturedAt: now,
    }
    const chromeTarget: ForegroundTarget = {
      hwnd: '2',
      processId: 11,
      processName: 'chrome',
      applicationKey: 'chrome',
      workspace: 'Chrome',
      capturedAt: now,
    }
    expect(computeContextRelevance(codeItem, vscodeTarget, now)).toBeGreaterThan(
      computeContextRelevance(linkItem, vscodeTarget, now),
    )
    expect(computeContextRelevance(linkItem, chromeTarget, now)).toBeGreaterThan(
      computeContextRelevance(codeItem, chromeTarget, now),
    )
  })

  it('indexes custom titles with has:title and extracts interactive template fields', () => {
    const idx = createClipboardSearchIndex(sampleItems)
    expect(searchClipboardIndex(idx, 'has:title').has('4')).toBe(true)
    expect(searchClipboardIndex(idx, 'has:title').has('1')).toBe(false)
    expect(searchClipboardIndex(idx, 'Review Prompt').has('4')).toBe(true)

    const tpl =
      'Use {{choice:Language|Chinese|English}} about {{input:Topic|Summary}} and {{input:Focus}}'
    expect(hasTemplateVariables(tpl)).toBe(true)
    const fields = extractInteractiveTemplateFields(tpl)
    expect(fields).toEqual([
      {
        key: 'choice:Language',
        kind: 'choice',
        label: 'Language',
        defaultValue: 'Chinese',
        options: ['Chinese', 'English'],
      },
      {
        key: 'input:Topic',
        kind: 'input',
        label: 'Topic',
        defaultValue: 'Summary',
      },
      {
        key: 'input:Focus',
        kind: 'input',
        label: 'Focus',
        defaultValue: undefined,
      },
    ])
  })

  it('matches has:html, has:rtf, and has:rich from summary flags', () => {
    const richSummaryItems: ClipboardItem[] = [
      {
        ...sampleItems[0],
        id: 'rich-html',
        html: undefined,
        rtf: undefined,
        hasHtml: true,
        hasRtf: false,
      },
      {
        ...sampleItems[1],
        id: 'rich-rtf',
        html: undefined,
        rtf: undefined,
        hasHtml: false,
        hasRtf: true,
      },
    ]
    const idx = createClipboardSearchIndex(richSummaryItems)
    expect(searchClipboardIndex(idx, 'has:html').has('rich-html')).toBe(true)
    expect(searchClipboardIndex(idx, 'has:html').has('rich-rtf')).toBe(false)
    expect(searchClipboardIndex(idx, 'has:rtf').has('rich-rtf')).toBe(true)
    expect(searchClipboardIndex(idx, 'has:rich').size).toBe(2)
  })

  it('supports incremental upsert/remove and structured filter checks', () => {
    const idx = createClipboardSearchIndex([sampleItems[0]])
    expect(searchClipboardIndex(idx, 'git').has('1')).toBe(true)

    const added: ClipboardItem = {
      ...sampleItems[3],
      id: 'tpl-summary',
      content: 'truncated preview',
      hasTemplate: true,
    }
    upsertSearchDocument(idx, added)
    expect(searchClipboardIndex(idx, 'has:template').has('tpl-summary')).toBe(true)
    expect(hasFreeTextTokens('has:template is:pinned')).toBe(false)
    expect(hasFreeTextTokens('has:template needle')).toBe(true)
    expect(matchesStructuredFilters(added, 'has:template #AI needle')).toBe(true)
    expect(matchesStructuredFilters(added, 'has:image needle')).toBe(false)

    removeSearchDocument(idx, '1')
    expect(searchClipboardIndex(idx, 'git').has('1')).toBe(false)
  })

  it('indexes triggerKeyword and supports has:trigger', () => {
    const withTrigger: ClipboardItem = {
      ...sampleItems[3],
      id: 'trig-1',
      triggerKeyword: ';review',
    }
    const idx = createClipboardSearchIndex([sampleItems[0], withTrigger])
    expect(searchClipboardIndex(idx, 'has:trigger').has('trig-1')).toBe(true)
    expect(searchClipboardIndex(idx, 'has:trigger').has('1')).toBe(false)
    expect(searchClipboardIndex(idx, ';review').has('trig-1')).toBe(true)
  })

  it('supports extended template variables (date offset, cursor, snippet)', () => {
    expect(hasTemplateVariables('Due {{date+7d}}')).toBe(true)
    expect(hasTemplateVariables('Prev {{date-1m:YYYY/MM}}')).toBe(true)
    expect(hasTemplateVariables('Hi {{cursor}}!')).toBe(true)
    expect(hasTemplateVariables('{{snippet:;sig}}')).toBe(true)
  })

  it('supports negation, time filters, regex, domain/url filters, and regex highlights', () => {
    const now = Date.now()
    const items: ClipboardItem[] = [
      {
        ...sampleItems[0],
        id: 'recent-gh',
        content: 'ERR_404 on docs',
        sourceApplication: 'chrome',
        sourceUrl: 'https://docs.github.com/en/actions',
        timestamp: now - 3600_000,
        tags: ['work'],
      },
      {
        ...sampleItems[1],
        id: 'old-note',
        content: 'temp draft note',
        sourceApplication: 'notepad',
        sourceUrl: 'https://example.org/temp',
        timestamp: now - 10 * 86_400_000,
        tags: ['temp'],
      },
    ]
    const idx = createClipboardSearchIndex(items)
    expect([...searchClipboardIndex(idx, '-app:chrome')]).toEqual(['old-note'])
    expect([...searchClipboardIndex(idx, '-#temp')]).toEqual(['recent-gh'])
    expect([...searchClipboardIndex(idx, '7d')]).toEqual(['recent-gh'])
    expect([...searchClipboardIndex(idx, 'after:2d')]).toEqual(['recent-gh'])
    expect([...searchClipboardIndex(idx, 'before:5d')]).toEqual(['old-note'])
    expect([...searchClipboardIndex(idx, 'domain:github.com')]).toEqual(['recent-gh'])
    expect([...searchClipboardIndex(idx, 'url:example.org')]).toEqual(['old-note'])
    expect([...searchClipboardIndex(idx, '/ERR_\\d+/')]).toEqual(['recent-gh'])
    expect([...searchClipboardIndex(idx, '/err_\\d+/i')]).toEqual(['recent-gh'])
    expect(getHighlightIndexes('ERR_404 on docs', '/ERR_\\d+/')).toEqual([0, 1, 2, 3, 4, 5, 6])
    expect(getHighlightIndexes('hello world', '-world 7d domain:a.com')).toEqual([])

    // Case-sensitive regex cache keys must not collide (/ERR/ vs /err/)
    expect([...searchClipboardIndex(idx, '/ERR_/')]).toEqual(['recent-gh'])
    expect([...searchClipboardIndex(idx, '/err_/')]).toEqual([])

    // CLI flags (--verbose, -rf) and negative numbers (-42) must search literally
    const flagItems: ClipboardItem[] = [
      { ...sampleItems[0], id: 'flag-1', content: 'git log --verbose -rf -42' },
    ]
    const flagIdx = createClipboardSearchIndex(flagItems)
    expect([...searchClipboardIndex(flagIdx, '--verbose')]).toEqual(['flag-1'])
    expect([...searchClipboardIndex(flagIdx, '-rf')]).toEqual(['flag-1'])
    expect([...searchClipboardIndex(flagIdx, '-42')]).toEqual(['flag-1'])
  })
})
