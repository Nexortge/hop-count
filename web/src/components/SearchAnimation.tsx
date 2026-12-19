import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { Artist, SearchTrace } from '../api'
import { RESULT_GRID, RESULT_SIDE } from './layout'
import { nextFrame, reducedMotion } from '../motion'
import { useWords } from '../language'
import { RecordSpot } from './HopTotal'
import { ChainArtist, ChainGap, NARROW_CHAIN } from './PathChain'
import { Portrait } from './Portrait'

type SearchAnimationProps = {
  from: Artist
  to: Artist
  /** Once the answer is in: what the search looked at, and when the animation ends. */
  answer?: SearchAnswer
}

/** `end` is a `performance.now()` time. */
export type SearchAnswer = { trace: SearchTrace; end: number }

/**
 * While the search runs: a counter of the connections looked at, and between
 * the from- and to-artist the names of artists the search passed. The search
 * takes milliseconds, so the counter counts loosely until the answer is in,
 * then runs to the real number while the names go by.
 */
export function SearchAnimation({ from, to, answer }: SearchAnimationProps) {
  const counter = useRef<HTMLSpanElement>(null)
  const value = useRef(0)
  const [passing, setPassing] = useState<string | null>(null)
  const words = useWords()
  const count = useRef(words.count)

  // In another language the counter is written again, in that language's way.
  useLayoutEffect(() => {
    count.current = words.count
    if (counter.current) counter.current.textContent = words.count(Math.round(value.current))
  }, [words])

  useEffect(() => {
    const show = (n: number) => {
      value.current = n
      if (counter.current) counter.current.textContent = count.current(Math.round(n))
    }
    // The counter is written straight into the page, so the rest isn't drawn again every frame.
    show(value.current)
    if (reducedMotion()) {
      if (answer) show(answer.trace.checked)
      return
    }
    let cancel = () => {}
    let last = performance.now()
    const start = { at: last, value: value.current }
    const frame = (now: number) => {
      if (!answer) {
        // About 5,000 to 6,000 a second, as long as the search runs.
        show(value.current + ((now - last) / 1000) * (5000 + Math.random() * 1000))
      } else {
        const { trace, end } = answer
        const progress = end > start.at ? Math.min(1, (now - start.at) / (end - start.at)) : 1
        show(start.value + (trace.checked - start.value) * progress)
        const names = trace.visited
        if (names.length) setPassing(names[Math.min(names.length - 1, Math.floor(progress * names.length))])
        if (progress >= 1) return
      }
      last = now
      cancel = nextFrame(frame)
    }
    cancel = nextFrame(frame)
    return () => cancel()
  }, [answer])

  return (
    <section
      aria-hidden
      data-testid="search-animation"
      className={RESULT_GRID}
    >
      <div className={`result-side ${RESULT_SIDE}`}>
        <RecordSpot>
          <p>
            <span
              ref={counter}
              className="block text-[calc(var(--record)*0.16)] leading-[1.1] font-medium tracking-[-0.03em] tabular-nums"
            />
            <span className="type-meta text-ink-muted">{words.counting}</span>
          </p>
        </RecordSpot>
      </div>
      <div className="@container">
        <div className={`grid ${NARROW_CHAIN}`}>
          <ChainArtist artist={from} tone={0} />
          <ChainGap
            middle={passing && <Portrait name={passing} size="sm" />}
            aside={<span className="type-name-sm">{passing}</span>}
          />
          <ChainArtist artist={to} tone={1} />
        </div>
      </div>
    </section>
  )
}
