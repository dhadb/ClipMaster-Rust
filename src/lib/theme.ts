import type { AccentSetting, ResolvedTheme, ThemeSetting } from '@/types/clipboard'

export const accentPalettes: Record<
  Exclude<AccentSetting, 'theme'>,
  { primary: string; light: string; nameZh: string; nameEn: string }
> = {
  violet: { primary: '#6d5dfc', light: '#9b8cff', nameZh: '星云紫', nameEn: 'Violet' },
  teal: { primary: '#0f9f85', light: '#54d7bd', nameZh: '翡翠青', nameEn: 'Teal' },
  blue: { primary: '#2f80ed', light: '#70adff', nameZh: '晴空蓝', nameEn: 'Blue' },
  rose: { primary: '#df4f76', light: '#f486a3', nameZh: '绯红粉', nameEn: 'Rose' },
  amber: { primary: '#d98512', light: '#f2b84b', nameZh: '琥珀金', nameEn: 'Amber' },
}

export function resolveTheme(theme: ThemeSetting, prefersDark: boolean): ResolvedTheme {
  if (theme === 'auto') return prefersDark ? 'dark' : 'light'
  return theme
}

/**
 * Calibrated 8-theme palette previews:
 *   swatches = [sidebar/frame, main canvas, primary accent]
 */
export const themeList: Array<{
  id: ThemeSetting
  nameZh: string
  nameEn: string
  swatches: [string, string, string]
}> = [
  {
    id: 'dark',
    nameZh: '曜石暗黑',
    nameEn: 'Obsidian',
    swatches: ['#0d0e12', '#13141a', '#7c6ff7'],
  },
  {
    id: 'graphite',
    nameZh: '石墨深灰',
    nameEn: 'Graphite',
    swatches: ['#141518', '#1a1b1f', '#8b7cf8'],
  },
  {
    id: 'light',
    nameZh: '瓷白工作室',
    nameEn: 'Porcelain',
    swatches: ['#f3f4f6', '#ffffff', '#5b5ce6'],
  },
  { id: 'ocean', nameZh: '深海幽蓝', nameEn: 'Ocean', swatches: ['#0a121d', '#0f1927', '#38bdf8'] },
  {
    id: 'forest',
    nameZh: '森林松绿',
    nameEn: 'Forest',
    swatches: ['#0b1510', '#101d16', '#22c55e'],
  },
  {
    id: 'rose',
    nameZh: '暮光玫瑰',
    nameEn: 'Dusk Rose',
    swatches: ['#170e13', '#1f1319', '#fb7185'],
  },
  {
    id: 'high-contrast',
    nameZh: '高对比度',
    nameEn: 'High Contrast',
    swatches: ['#000000', '#0a0a0a', '#facc15'],
  },
  { id: 'auto', nameZh: '跟随系统', nameEn: 'System', swatches: ['#0d0e12', '#ffffff', '#7c6ff7'] },
]

export function isLightTheme(theme: ResolvedTheme): boolean {
  return theme === 'light'
}

function hexToHslTriplet(hex: string): { h: number; s: number; l: number; triplet: string } {
  const clean = hex.replace('#', '')
  const n = parseInt(clean.length === 3 ? clean.replace(/(.)/g, '$1$1') : clean.slice(0, 6), 16)
  const r = ((n >> 16) & 255) / 255
  const g = ((n >> 8) & 255) / 255
  const b = (n & 255) / 255
  const max = Math.max(r, g, b)
  const min = Math.min(r, g, b)
  const l = (max + min) / 2
  let h = 0
  let s = 0
  if (max !== min) {
    const d = max - min
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min)
    if (max === r) h = (g - b) / d + (g < b ? 6 : 0)
    else if (max === g) h = (b - r) / d + 2
    else h = (r - g) / d + 4
    h /= 6
  }
  const hd = Math.round(h * 360)
  const sp = Math.round(s * 100)
  const lp = Math.round(l * 100)
  return { h: hd, s: sp, l: lp, triplet: `${hd} ${sp}% ${lp}%` }
}

const ACCENT_VARS = ['--primary', '--primary-foreground', '--ring']

/**
 * Applies user accent override via HSL triplets so Tailwind opacity modifiers
 * (bg-primary/10, ring-primary/30, etc.) stay consistent across every component.
 */
export function applyAccent(root: HTMLElement, theme: ResolvedTheme, accent: AccentSetting) {
  if (accent === 'theme' || theme === 'high-contrast') {
    ACCENT_VARS.forEach((v) => root.style.removeProperty(v))
    return
  }
  const palette = accentPalettes[accent]
  const light = isLightTheme(theme)
  const chosenHex = light ? palette.primary : palette.light
  const hsl = hexToHslTriplet(chosenHex)
  root.style.setProperty('--primary', hsl.triplet)
  root.style.setProperty('--ring', hsl.triplet)
  root.style.setProperty('--primary-foreground', hsl.l > 62 ? '240 10% 6%' : '0 0% 100%')
}
