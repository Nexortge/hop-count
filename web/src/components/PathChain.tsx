import type { CSSProperties } from 'react'
import type { Artist, Link } from '../api'
import { HopLink } from './HopLink'
import { Portrait } from './Portrait'
import { RelationLine } from './RelationLine'

type PathChainProps = {
  artists: Artist[]
  /** `links[i]` lies between `artists[i]` and `artists[i + 1]`. */
  links: Link[]
  /** Draw the path hop by hop, for a fresh result. */
  animate?: boolean
}

const ROW = 'grid grid-cols-[var(--spacing-portrait-lg)_minmax(0,1fr)] gap-4'

/** Around a chain: in a narrow column, portraits, names and gaps get smaller. */
export const NARROW_CHAIN =
  '@max-[560px]:[--spacing-4:16px] @max-[560px]:[--spacing-portrait-lg:52px] @max-[560px]:[&_.portrait]:text-[18px]'

/**
 * The path as a chain: each artist with their portrait, and between two
 * artists the line and the proof track of their hop. The colors run from the
 * from-artist to the to-artist.
 */
export function PathChain({ artists, links, animate }: PathChainProps) {
  const last = Math.max(1, artists.length - 1)
  return (
    <div className="@container">
      <ol
        aria-label="Pad"
        className={[
          NARROW_CHAIN,
          animate ? 'path-animate' : '',
        ].join(' ')}
      >
        {artists.map((artist, i) => {
          const link = links[i]
          const next = artists[i + 1]
          return [
            <li key={`artist-${i}`}>
              <ChainArtist artist={artist} tone={i / last} />
            </li>,
            link && next && (
              <li key={`hop-${i}`} className={ROW} style={{ '--i': i } as CSSProperties}>
                <span className="flex justify-center py-2">
                  <RelationLine type={link.type} from={i / last} to={(i + 1) / last} />
                </span>
                <div className="pt-4 pb-[calc(var(--spacing-4)+var(--spacing-2))] @max-[560px]:pt-[24px] @max-[560px]:pb-[32px] @max-[560px]:[&_.album-cover]:hidden">
                  <HopLink link={link} groupOnly={isGroupOnly(link, artist, next)} />
                </div>
              </li>
            ),
          ]
        })}
      </ol>
    </div>
  )
}

/** An artist in a chain: their portrait in the color of their place on the path, and their name. */
export function ChainArtist({ artist, tone }: { artist: Artist; tone: number }) {
  return (
    <div className={`${ROW} items-center`}>
      <Portrait name={artist.name} src={artist.image} tone={tone} />
      <p className="type-name-lg [overflow-wrap:anywhere] text-balance @max-[560px]:text-[26px] @max-[560px]:leading-8 @max-[560px]:tracking-[-0.02em]">
        {artist.name}
      </p>
    </div>
  )
}

/** A member who made no track with their group: the proof is the group, without an album. */
function isGroupOnly(link: Link, a: Artist, b: Artist) {
  return link.type === 'member' && !link.album && (a.name === link.title || b.name === link.title)
}
