import { useEffect, useState } from 'react'
import { useWords } from '../language'
import { nextFrame } from '../motion'

type OtherRoutesProps = {
  /** Number of other routes; `ROUTE_LIMIT` stands for a million or more. */
  routes: number
  /** How long the number takes to count up from zero, in ms; 0 shows it at once. */
  countTime: number
}

/**
 * How many other routes are as short as the path, such as "+2,481 other
 * routes", under the number of hops; nothing when the path is the only one.
 * The number counts up, fast at first and slowing down towards the end.
 */
export function OtherRoutes({ routes, countTime }: OtherRoutesProps) {
  const words = useWords()
  const [shown, setShown] = useState(countTime > 0 ? 0 : routes)

  useEffect(() => {
    if (routes === 0 || countTime <= 0) {
      setShown(routes)
      return
    }
    let start: number | undefined
    let cancel = () => {}
    const frame = (now: number) => {
      start ??= now
      const progress = Math.min(1, (now - start) / countTime)
      setShown(Math.round(routes * (1 - (1 - progress) ** 3)))
      if (progress < 1) cancel = nextFrame(frame)
    }
    cancel = nextFrame(frame)
    return () => cancel()
  }, [routes, countTime])

  if (routes === 0) return null
  // The words follow the real number, so they don't change while counting.
  return <p className="type-label tabular-nums">{`${words.routeCount(shown)} ${words.otherRoutes(routes)}`}</p>
}
