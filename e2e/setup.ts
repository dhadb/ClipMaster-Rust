/**
 * jsdom shims required to mount the full React app outside a real browser.
 * These stand in for APIs jsdom does not implement (matchMedia, observers,
 * scrollIntoView) and enable React 19's `act` test environment.
 */

// React 19 requires this flag so `act()` suppresses the "not wrapped in act" warning.
;(globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT = true

if (!window.matchMedia) {
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener: () => {},
    removeListener: () => {},
    addEventListener: () => {},
    removeEventListener: () => {},
    dispatchEvent: () => false,
  })) as unknown as typeof window.matchMedia
}

class NoopObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return []
  }
}

const g = globalThis as unknown as Record<string, unknown>
g.ResizeObserver = g.ResizeObserver ?? NoopObserver
g.IntersectionObserver = g.IntersectionObserver ?? NoopObserver

if (!Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = () => {}
}
