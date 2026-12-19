import { useEffect, useState } from 'react'
import { useWords } from '../language'
import { nextFrame } from '../motion'
import { Button } from './Button'

type OtherRoutesProps = {
  /** Number of other routes; `ROUTE_LIMIT` stands for a million or more. */
  routes: number
  /** How long the number takes to count up from zero, in ms; 0 shows it at once. */
  countTime: number
  /** The list of the strongest routes is open. */
  open: boolean
  /** Opens or closes that list. */
  onToggle: () => void
}

/**
 * How many other routes are as short as the path, such as "+2,481 other
 * routes", under the number of hops; nothing when the path is the only one.
 * The number counts up, fast at first and slowing down towards the end. It
 * is a button that opens the list of the strongest routes, and then closes
 * it again: "Back to route".
 */
export function OtherRoutes({ routes, countTime, open, onToggle }: OtherRoutesProps) {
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
  return (
    <Button variant="secondary" aria-expanded={open} onClick={onToggle} className="other-routes justify-self-start tabular-nums">
      {/* The words follow the real number, so they don't change while counting. */}
      {open ? words.backToRoute : `${words.routeCount(shown)} ${words.otherRoutes(routes)}`}
    </Button>
  )
}
