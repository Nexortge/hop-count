import { useEffect, useRef, useState } from 'react'
import { useReducedMotion } from '../motion'
import { useWords } from '../language'
import { RecordLogo } from './RecordLogo'
import { startRecord, type RecordRenderer } from './record-gl'

type RecordProps = {
  /** On the label: the number of hops, a question mark when there is no path, or nothing. */
  sign?: string
  /** Put away, out of sight: draw nothing. */
  away?: boolean
}

/**
 * The logo as a spinning record in 3D that leans towards the mouse. Clicking
 * it stops it or lets it spin again; with a question mark, or with "reduce
 * motion", it stands still. It draws nothing while out of view, and without
 * WebGL, or when the browser takes WebGL away, it is the flat record.
 */
export function Record({ sign = '', away = false }: RecordProps) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const renderer = useRef<RecordRenderer | null>(null)
  const [drawn, setDrawn] = useState(false)
  const [paused, setPaused] = useState(false)
  const [inView, setInView] = useState(true)
  const calm = useReducedMotion()
  const words = useWords()

  useEffect(() => {
    if (!canvas.current) return
    const started = startRecord(canvas.current, () => {
      renderer.current = null
      setDrawn(false)
    })
    renderer.current = started
    setDrawn(!!started)
    return () => {
      started?.stop()
      renderer.current = null
    }
  }, [])

  useEffect(() => {
    const el = canvas.current
    if (!el || typeof IntersectionObserver !== 'function') return
    const watch = new IntersectionObserver(([entry]) => setInView(entry.isIntersecting))
    watch.observe(el)
    return () => watch.disconnect()
  }, [])

  useEffect(() => {
    renderer.current?.show({
      sign,
      spinning: !paused && !calm && sign !== '?',
      following: !calm,
      hidden: away || !inView,
    })
  }, [drawn, sign, paused, calm, away, inView])

  return (
    <button
      type="button"
      aria-label={words.recordLabel(paused)}
      onClick={() => setPaused((now) => !now)}
      className="relative block aspect-square w-full cursor-pointer rounded-full focus-visible:outline-2 focus-visible:outline-offset-3 focus-visible:outline-ink"
    >
      <span data-testid="flat-record" className="block size-full" style={{ visibility: drawn ? 'hidden' : 'visible' }}>
        <RecordLogo sign={sign} />
      </span>
      <canvas ref={canvas} aria-hidden className="absolute inset-0 size-full" />
    </button>
  )
}
