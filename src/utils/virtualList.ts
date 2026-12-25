export interface VirtualSection<T> {
  key: string
  label: string
  items: Array<{ item: T; globalIdx: number }>
}

export type VirtualRow<T> =
  | {
      kind: 'header'
      key: string
      label: string
      top: number
      height: number
    }
  | {
      kind: 'item'
      key: string
      item: T
      globalIdx: number
      top: number
      height: number
    }

export interface VirtualLayout<T> {
  rows: VirtualRow<T>[]
  itemRowIndexByGlobalIdx: number[]
  totalHeight: number
}

export function estimateCardHeight(
  hasTitle: boolean,
  density: 'compact' | 'normal' | 'comfortable',
  fontSize = 14,
): number {
  const base = density === 'compact' ? 58 : density === 'comfortable' ? 92 : 80
  const scale = Math.max(1, fontSize / 14)
  return Math.ceil(base * scale) + (hasTitle ? Math.ceil(20 * scale) : 0)
}

export function buildVirtualLayout<T extends { id: string }>(
  sections: VirtualSection<T>[],
  getItemHeight: (item: T) => number,
  headerHeight = 28,
  gap = 2,
  sectionGap = 8,
): VirtualLayout<T> {
  const rows: VirtualRow<T>[] = []
  const itemRowIndexByGlobalIdx: number[] = []
  let cursor = 0

  sections.forEach((section, sIdx) => {
    if (sIdx > 0) cursor += sectionGap
    rows.push({
      kind: 'header',
      key: `hdr-${section.key}`,
      label: section.label,
      top: cursor,
      height: headerHeight,
    })
    cursor += headerHeight + gap

    section.items.forEach(({ item, globalIdx }, iIdx) => {
      const height = getItemHeight(item)
      if (iIdx > 0) cursor += gap
      itemRowIndexByGlobalIdx[globalIdx] = rows.length
      rows.push({
        kind: 'item',
        key: item.id,
        item,
        globalIdx,
        top: cursor,
        height,
      })
      cursor += height
    })
  })

  return {
    rows,
    itemRowIndexByGlobalIdx,
    totalHeight: cursor,
  }
}

export function computeVisibleRange<T>(
  rows: VirtualRow<T>[],
  scrollTop: number,
  viewportHeight: number,
  overscan = 8,
): { startIndex: number; endIndex: number } {
  const len = rows.length
  if (len === 0) return { startIndex: 0, endIndex: 0 }

  let lo = 0
  let hi = len - 1
  let first = len
  while (lo <= hi) {
    const mid = (lo + hi) >> 1
    const row = rows[mid]
    if (row.top + row.height >= scrollTop) {
      first = mid
      hi = mid - 1
    } else {
      lo = mid + 1
    }
  }

  const bottom = scrollTop + Math.max(viewportHeight, 1)
  let last = first
  while (last < len && rows[last].top <= bottom) {
    last += 1
  }

  return {
    startIndex: Math.max(0, first - overscan),
    endIndex: Math.min(len, last + overscan),
  }
}

export function findActiveHeaderLabel<T>(rows: VirtualRow<T>[], scrollTop: number): string | null {
  let active: string | null = null
  for (let i = 0; i < rows.length; i += 1) {
    const row = rows[i]
    if (row.kind !== 'header') continue
    if (active === null || row.top <= scrollTop + 2) {
      active = row.label
    } else {
      break
    }
  }
  return active
}

export function computeScrollTopForRow<T>(
  row: VirtualRow<T>,
  scrollTop: number,
  viewportHeight: number,
  stickyHeaderHeight = 28,
): number {
  const topBound = scrollTop + stickyHeaderHeight
  const bottomBound = scrollTop + Math.max(viewportHeight, stickyHeaderHeight + row.height)
  if (row.top < topBound) {
    return Math.max(0, row.top - stickyHeaderHeight)
  }
  if (row.top + row.height > bottomBound) {
    return Math.max(0, row.top + row.height - viewportHeight)
  }
  return scrollTop
}
