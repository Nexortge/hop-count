import type { ReactNode } from 'react'
import type { Artist } from '../api'
import { Button } from './Button'
import { RecordSpot } from './HopTotal'
import { ChainArtist, ChainGap, NARROW_CHAIN } from './PathChain'

type NoPathProps = {
  from: Artist
  to: Artist
  /** Choose another to-artist. */
  onRetry: () => void
  /** What goes under the button, such as the data source. */
  children?: ReactNode
}

/** No path: the place of the record (with a question mark), and the two artists with a cross between them. */
export function NoPath({ from, to, onRetry, children }: NoPathProps) {
  return (
    <>
      <div className="result-side grid content-start justify-items-start gap-4">
        <RecordSpot />
        <h2 className="type-name-md">Geen pad gevonden</h2>
        <Button variant="secondary" onClick={onRetry}>
          Kies een andere artiest
        </Button>
        {children}
      </div>
      <div className="@container">
        <div className={`grid ${NARROW_CHAIN}`}>
          <ChainArtist artist={from} tone={0} />
          <div aria-hidden>
            <ChainGap middle={<span className="no-path-cross" />} />
          </div>
          <ChainArtist artist={to} tone={1} />
        </div>
      </div>
    </>
  )
}
