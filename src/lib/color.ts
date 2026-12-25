export interface ColorAnalysis {
  hex: string
  rgb: string
  hsl: string
  oklch: string
  contrastWhite: number
  contrastBlack: number
  bestTextOnBg: '#FFFFFF' | '#09090B'
  shades: string[]
}

function rgbToOklch([r, g, b]: [number, number, number]): string {
  const toLinear = (c: number) => {
    const s = c / 255
    return s <= 0.04045 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4)
  }
  const lr = toLinear(r)
  const lg = toLinear(g)
  const lb = toLinear(b)
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb)
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb)
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb)
  const okL = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s
  const okA = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s
  const okB = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s
  const c = Math.sqrt(okA * okA + okB * okB)
  let h = (Math.atan2(okB, okA) * 180) / Math.PI
  if (h < 0) h += 360
  return `oklch(${(okL * 100).toFixed(1)}% ${c.toFixed(4)} ${h.toFixed(1)})`
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace('#', '')
  const num = parseInt(clean.length === 3 ? clean.replace(/(.)/g, '$1$1') : clean.slice(0, 6), 16)
  return [(num >> 16) & 255, (num >> 8) & 255, num & 255]
}

function rgbToHex(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)))
  return `#${[clamp(r), clamp(g), clamp(b)]
    .map((v) => v.toString(16).padStart(2, '0'))
    .join('')
    .toUpperCase()}`
}

function relativeLuminance([r, g, b]: [number, number, number]): number {
  const toLinear = (c: number) => {
    const s = c / 255
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4)
  }
  return 0.2126 * toLinear(r) + 0.7152 * toLinear(g) + 0.0722 * toLinear(b)
}

function contrastRatio(l1: number, l2: number): number {
  const hi = Math.max(l1, l2)
  const lo = Math.min(l1, l2)
  return (hi + 0.05) / (lo + 0.05)
}

function mixRgb(a: [number, number, number], b: [number, number, number], weight: number): string {
  return rgbToHex(
    a[0] * (1 - weight) + b[0] * weight,
    a[1] * (1 - weight) + b[1] * weight,
    a[2] * (1 - weight) + b[2] * weight,
  )
}

export function analyzeColor(hex: string, rgbStr: string, hslStr: string): ColorAnalysis {
  const rgb = hexToRgb(hex)
  const lum = relativeLuminance(rgb)
  const cw = contrastRatio(lum, 1)
  const cb = contrastRatio(lum, 0)

  const shades = [
    mixRgb(rgb, [10, 10, 14], 0.45),
    mixRgb(rgb, [10, 10, 14], 0.22),
    hex.toUpperCase(),
    mixRgb(rgb, [255, 255, 255], 0.24),
    mixRgb(rgb, [255, 255, 255], 0.48),
  ]

  return {
    hex: hex.toUpperCase(),
    rgb: rgbStr,
    hsl: hslStr,
    oklch: rgbToOklch(rgb),
    contrastWhite: Number(cw.toFixed(2)),
    contrastBlack: Number(cb.toFixed(2)),
    bestTextOnBg: cw >= cb ? '#FFFFFF' : '#09090B',
    shades,
  }
}

export function wcagBadge(ratio: number): string {
  if (ratio >= 7) return 'AAA'
  if (ratio >= 4.5) return 'AA'
  if (ratio >= 3) return 'AA Large'
  return 'Fail'
}
