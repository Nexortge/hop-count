import { useSyncExternalStore } from 'react'

const REDUCE = '(prefers-reduced-motion: reduce)'

/** True when the visitor asked for less motion: then nothing moves. */
export function reducedMotion() {
  return typeof window.matchMedia === 'function' && window.matchMedia(REDUCE).matches
}

/** The next frame; outside a browser that draws, soon. */
export function nextFrame(callback: (now: number) => void): () => void {
  if (typeof window.requestAnimationFrame === 'function') {
    const id = window.requestAnimationFrame(callback)
    return () => window.cancelAnimationFrame(id)
  }
  const id = window.setTimeout(() => callback(performance.now()), 16)
  return () => window.clearTimeout(id)
}

function watchMotion(onChange: () => void) {
  if (typeof window.matchMedia !== 'function') return () => {}
  const query = window.matchMedia(REDUCE)
  query.addEventListener('change', onChange)
  return () => query.removeEventListener('change', onChange)
}

/** Whether the visitor asked for less motion, kept up to date when they change it. */
export function useReducedMotion() {
  return useSyncExternalStore(watchMotion, reducedMotion)
}
