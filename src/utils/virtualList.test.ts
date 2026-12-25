import { describe, expect, it } from 'vitest'
import {
  buildVirtualLayout,
  computeScrollTopForRow,
  computeVisibleRange,
  estimateCardHeight,
  findActiveHeaderLabel,
  type VirtualSection,
} from './virtualList'

interface MockItem {
  id: string
  hasTitle: boolean
}

describe('virtualList', () => {
  it('handles 5000 items across sections and slices to a small visible window', () => {
    const sections: VirtualSection<MockItem>[] = []
    let idx = 0
    for (let s = 0; s < 5; s += 1) {
      const items = []
      for (let i = 0; i < 1000; i += 1) {
        items.push({ item: { id: `i-${idx}`, hasTitle: idx % 10 === 0 }, globalIdx: idx })
        idx += 1
      }
      sections.push({ key: `s-${s}`, label: `Section ${s}`, items })
    }

    const layout = buildVirtualLayout(
      sections,
      (item) => estimateCardHeight(item.hasTitle, 'normal'),
      28,
      2,
      8,
    )
    expect(layout.rows.length).toBe(5005)
    expect(layout.itemRowIndexByGlobalIdx.length).toBe(5000)

    const lastRow = layout.rows[layout.rows.length - 1]
    expect(layout.totalHeight).toBe(lastRow.top + lastRow.height)

    const topRange = computeVisibleRange(layout.rows, 0, 600, 6)
    expect(topRange.endIndex - topRange.startIndex).toBeLessThan(35)
    expect(topRange.startIndex).toBe(0)

    const midTop = layout.rows[2500].top
    const midRange = computeVisibleRange(layout.rows, midTop, 600, 6)
    expect(midRange.endIndex - midRange.startIndex).toBeLessThan(35)
    expect(midRange.startIndex).toBeLessThanOrEqual(2500)
    expect(midRange.endIndex).toBeGreaterThan(2500)
  })

  it('tracks active sticky header label across section boundaries', () => {
    const sections: VirtualSection<MockItem>[] = [
      {
        key: 'today',
        label: 'Today',
        items: [
          { item: { id: 'a', hasTitle: false }, globalIdx: 0 },
          { item: { id: 'b', hasTitle: false }, globalIdx: 1 },
        ],
      },
      {
        key: 'earlier',
        label: 'Earlier',
        items: [{ item: { id: 'c', hasTitle: false }, globalIdx: 2 }],
      },
    ]
    const layout = buildVirtualLayout(sections, () => 80, 28, 2, 8)
    expect(findActiveHeaderLabel(layout.rows, 0)).toBe('Today')
    const earlierHdr = layout.rows.find((r) => r.kind === 'header' && r.label === 'Earlier')!
    expect(findActiveHeaderLabel(layout.rows, earlierHdr.top - 10)).toBe('Today')
    expect(findActiveHeaderLabel(layout.rows, earlierHdr.top)).toBe('Earlier')
  })

  it('computes scroll target without hiding row beneath sticky header', () => {
    const sections: VirtualSection<MockItem>[] = [
      {
        key: 's1',
        label: 'Today',
        items: Array.from({ length: 10 }, (_, i) => ({
          item: { id: `r-${i}`, hasTitle: false },
          globalIdx: i,
        })),
      },
    ]
    const layout = buildVirtualLayout(sections, () => 80, 28, 2, 8)
    const row5 = layout.rows[layout.itemRowIndexByGlobalIdx[5]]

    // Already visible -> unchanged.
    expect(computeScrollTopForRow(row5, row5.top - 60, 600, 28)).toBe(row5.top - 60)
    // Above viewport (under sticky header) -> scrolls up cleanly.
    expect(computeScrollTopForRow(row5, row5.top, 600, 28)).toBe(row5.top - 28)
    // Below viewport -> scrolls down to bottom edge.
    expect(computeScrollTopForRow(row5, 0, 200, 28)).toBe(row5.top + row5.height - 200)
  })

  it('scales estimated card height upward when fontSize exceeds 14px', () => {
    expect(estimateCardHeight(false, 'normal', 14)).toBe(80)
    expect(estimateCardHeight(true, 'normal', 14)).toBe(100)
    expect(estimateCardHeight(false, 'normal', 17)).toBeGreaterThan(
      estimateCardHeight(false, 'normal', 14),
    )
    expect(estimateCardHeight(true, 'normal', 17)).toBeGreaterThan(
      estimateCardHeight(true, 'normal', 14),
    )
  })
})
