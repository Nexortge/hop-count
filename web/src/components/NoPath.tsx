import type { ReactNode } from 'react'
import type { Artist } from '../api'
import { Button } from './Button'
import { ResultRecord } from './HopTotal'
import { ChainArtist, NARROW_CHAIN } from './PathChain'

type NoPathProps = {
  from: Artist
  to: Artist
  /** Choose another to-artist. */
  onRetry: () => void
  /** What goes under the button, such as the data source. */
  children?: ReactNode
}

/** No path: the record with a question mark, and the two artists with a cross between them. */
export function NoPath({ from, to, onRetry, children }: NoPathProps) {
  return (
    <>
      <div className="grid content-start justify-items-start gap-4">
        <ResultRecord sign="?" />
        <h2 className="type-name-md">Geen pad gevonden</h2>
        <Button variant="secondary" onClick={onRetry}>
          Kies een andere artiest
        </Button>
        {children}
      </div>
      <div className="@container">
        <div className={`grid ${NARROW_CHAIN}`}>
          <ChainArtist artist={from} tone={0} />
          <div
            aria-hidden
            className="grid h-[188px] grid-cols-[var(--spacing-portrait-lg)_minmax(0,1fr)] items-center gap-4"
          >
            <span className="flex h-full flex-col items-center gap-2 py-2">
              <i className="w-path-width flex-1 bg-border" />
              <span className="no-path-cross" />
              <i className="w-path-width flex-1 bg-border" />
            </span>
          </div>
          <ChainArtist artist={to} tone={1} />
        </div>
      </div>
    </>
  )
}
