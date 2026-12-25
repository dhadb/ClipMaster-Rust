import { useSyncExternalStore } from 'react'

// Shared 1-minute ticker used by relative-time labels and date grouping so the
// UI keeps advancing while the window stays open. One interval for the whole
// app instead of one per component, and it stops when the last subscriber
// unmounts.
const subscribers = new Set<() => void>()
let timer: ReturnType<typeof setInterval> | null = null
let nowValue = Date.now()

function subscribe(callback: () => void): () => void {
  subscribers.add(callback)
  if (!timer) {
    timer = setInterval(() => {
      nowValue = Date.now()
      subscribers.forEach((fn) => fn())
    }, 60_000)
  }
  return () => {
    subscribers.delete(callback)
    if (subscribers.size === 0 && timer) {
      clearInterval(timer)
      timer = null
    }
  }
}

export function useNowTick(): number {
  return useSyncExternalStore(
    subscribe,
    () => nowValue,
    () => nowValue,
  )
}
