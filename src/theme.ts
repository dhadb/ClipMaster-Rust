import type { AccentSetting, ResolvedTheme, ThemeSetting } from './types/clipboard'

export const themeList: Array<{
  id: ThemeSetting
  nameZh: string
  nameEn: string
  swatches: [string, string, string]
}> = [
  { id: 'graphite', nameZh: '石墨深灰', nameEn: 'Graphite', swatches: ['#14161c', '#1e222c', '#7c6ff7'] },
  { id: 'dark', nameZh: '曜石纯黑', nameEn: 'Obsidian', swatches: ['#0b0d12', '#161922', '#6366f1'] },
  { id: 'light', nameZh: '瓷白浅色', nameEn: 'Porcelain', swatches: ['#f6f7fb', '#ffffff', '#5b5ce6'] },
  { id: 'ocean', nameZh: '深海幽蓝', nameEn: 'Ocean', swatches: ['#0d1824', '#152638', '#38bdf8'] },
  { id: 'forest', nameZh: '森林松绿', nameEn: 'Forest', swatches: ['#0f1a16', '#182922', '#34d399'] },
  { id: 'rose', nameZh: '暮光玫瑰', nameEn: 'Rose', swatches: ['#1c1218', '#291a23', '#fb7185'] },
  { id: 'high-contrast', nameZh: '高对比度', nameEn: 'High Contrast', swatches: ['#000000', '#121212', '#facc15'] },
  { id: 'auto', nameZh: '跟随系统', nameEn: 'System', swatches: ['#14161c', '#f6f7fb', '#7c6ff7'] },
]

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
