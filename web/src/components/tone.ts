/**
 * The color of a spot on the path: 0 is the from-artist (path-start),
 * 1 the to-artist (path-end), mixed in OKLab in between.
 */
export function toneColor(t: number) {
  const percent = Math.round(Math.max(0, Math.min(1, t)) * 1000) / 10
  return `color-mix(in oklab, var(--color-path-end) ${percent}%, var(--color-path-start))`
}
