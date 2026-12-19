/** True when the visitor asked for less motion: then nothing moves. */
export function reducedMotion() {
  return typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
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
