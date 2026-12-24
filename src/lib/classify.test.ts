import { describe, expect, it } from 'vitest'
import { isVerificationCodeText } from '@/utils/search'
import { detectCodeLanguage } from './detectLang'
import { TYPE_META, extractDomain, formatBytes, typeMeta } from './typeMeta'

/**
 * These cover the frontend's content-classification helpers. The authoritative
 * content classifier (`classify_content`) and the verification-code guard live
 * in Rust (`src-tauri/src/core/classifier.rs`) and are covered by the Rust test
 * suite; the helpers below mirror the same rules so the UI labels stay in sync.
 */
describe('isVerificationCodeText (mirrors core/classifier::is_verification_code)', () => {
  it('rejects 4-digit years', () => {
    expect(isVerificationCodeText('1999')).toBe(false)
    expect(isVerificationCodeText('2026')).toBe(false)
    expect(isVerificationCodeText('2099')).toBe(false)
  })

  it('rejects repeated and sequential 4-digit codes', () => {
    expect(isVerificationCodeText('8888')).toBe(false)
    expect(isVerificationCodeText('1111')).toBe(false)
    expect(isVerificationCodeText('1234')).toBe(false) // ascending
    expect(isVerificationCodeText('4321')).toBe(false) // descending
  })

  it('accepts plausible 4-8 digit codes', () => {
    expect(isVerificationCodeText('4829')).toBe(true)
    expect(isVerificationCodeText('839201')).toBe(true)
    expect(isVerificationCodeText('12345678')).toBe(true)
    expect(isVerificationCodeText('  4829 ')).toBe(true) // trims surrounding whitespace
  })

  it('rejects wrong length or non-digit input', () => {
    expect(isVerificationCodeText('123')).toBe(false)
    expect(isVerificationCodeText('123456789')).toBe(false)
    expect(isVerificationCodeText('12a4')).toBe(false)
    expect(isVerificationCodeText('hello')).toBe(false)
  })
})

describe('detectCodeLanguage', () => {
  it('honours an explicit item type', () => {
    expect(detectCodeLanguage('whatever', 'json')).toBe('json')
    expect(detectCodeLanguage('whatever', 'markdown')).toBe('markdown')
  })

  it('detects common languages from content', () => {
    expect(detectCodeLanguage('{"product":"ClipMaster","v":6}')).toBe('json')
    expect(detectCodeLanguage('pub fn main() { let mut x = 1; }')).toBe('rust')
    expect(detectCodeLanguage('def handler(event):\n    return event')).toBe('python')
    expect(detectCodeLanguage('SELECT id FROM users WHERE id = 1')).toBe('sql')
    expect(detectCodeLanguage('git status --short')).toBe('bash')
    expect(detectCodeLanguage('.btn { color: red; }')).toBe('css')
  })

  it('distinguishes markup from tsx and falls back to typescript', () => {
    expect(detectCodeLanguage('<div class="x">hi</div>')).toBe('markup')
    expect(detectCodeLanguage('const App = () => <div className="x" />')).toBe('tsx')
    expect(detectCodeLanguage('const total = 1 + 2')).toBe('typescript')
  })

  it('defaults to typescript for empty input', () => {
    expect(detectCodeLanguage('   ')).toBe('typescript')
  })
})

describe('typeMeta', () => {
  it('returns a distinct icon+colour per known type', () => {
    expect(typeMeta('link').color).toBe(TYPE_META.link.color)
    expect(typeMeta('code').color).toBe('var(--type-code)')
    expect(typeMeta('image').Icon).toBe(TYPE_META.image.Icon)
  })

  it('falls back to the text meta for unknown types', () => {
    expect(typeMeta('does-not-exist').Icon).toBe(TYPE_META.text.Icon)
    expect(typeMeta('does-not-exist').color).toBe(TYPE_META.text.color)
  })
})

describe('extractDomain', () => {
  it('strips scheme and leading www', () => {
    expect(extractDomain('https://www.github.com/dhadb')).toBe('github.com')
    expect(extractDomain('  https://example.com/path?q=1 ')).toBe('example.com')
  })

  it('returns null for non-URLs', () => {
    expect(extractDomain('not a url')).toBeNull()
    expect(extractDomain('')).toBeNull()
  })
})

describe('formatBytes', () => {
  it('formats byte sizes with sensible units', () => {
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(-10)).toBe('0 B')
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(1024)).toBe('1.0 KB')
    expect(formatBytes(1536)).toBe('1.5 KB')
    expect(formatBytes(1048576)).toBe('1.0 MB')
  })

  it('handles non-finite input safely', () => {
    expect(formatBytes(Number.NaN)).toBe('0 B')
    expect(formatBytes(Number.POSITIVE_INFINITY)).toBe('0 B')
  })
})
