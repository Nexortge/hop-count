import type { CSSProperties, ReactNode } from 'react'
import type { Artist, Link } from '../api'
import { useWords } from '../language'
import { HopLink, type PendingLink } from './HopLink'
import { Portrait } from './Portrait'
import { RelationLine } from './RelationLine'

/** What a route shows of an artist: an opened route has only names until its proof tracks are there. */
type ShownArtist = Pick<Artist, 'id' | 'name' | 'image'>

type PathChainProps<A extends ShownArtist> = {
  artists: A[]
  /** `links[i]` lies between `artists[i]` and `artists[i + 1]`; pending while its proof track is on its way. */
  links: (Link | PendingLink)[]
  /** Draw the path hop by hop, for a fresh result. */
  animate?: boolean
  /** Search again from an artist in the path; offered for every artist but the from-artist. */
  onPick?: (artist: A) => void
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
export function PathChain<A extends ShownArtist>({ artists, links, animate, onPick }: PathChainProps<A>) {
  const last = Math.max(1, artists.length - 1)
  const words = useWords()
  return (
    <div className="@container">
      <ol
        aria-label={words.pathList}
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
              <ChainArtist artist={artist} tone={i / last} onPick={i > 0 ? onPick : undefined} />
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

type ChainArtistProps<A extends ShownArtist> = {
  artist: A
  tone: number
  /** Makes the artist a button that searches again from them. */
  onPick?: (artist: A) => void
}

/** An artist in a chain: their portrait in the color of their place on the path, and their name. */
export function ChainArtist<A extends ShownArtist>({ artist, tone, onPick }: ChainArtistProps<A>) {
  const words = useWords()
  const content = (
    <>
      <Portrait name={artist.name} src={artist.image} tone={tone} />
      <p className="type-name-lg [overflow-wrap:anywhere] text-balance @max-[560px]:text-[26px] @max-[560px]:leading-8 @max-[560px]:tracking-[-0.02em]">
        {artist.name}
      </p>
    </>
  )
  if (!onPick) return <div className={`chain-artist ${ROW} items-center`}>{content}</div>
  const label = words.searchFrom(artist.name)
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={() => onPick(artist)}
      className={`chain-artist ${ROW} w-full cursor-pointer items-center rounded-full text-left [&_p]:transition-colors hover:[&_p]:text-white`}
    >
      {content}
    </button>
  )
}

/**
 * The room between two artists who are not (yet) joined: a grey line, with
 * something in the middle, such as the cross of "no path".
 */
export function ChainGap({ middle, aside }: { middle: ReactNode; aside?: ReactNode }) {
  return (
    <div className="grid h-[188px] grid-cols-[var(--spacing-portrait-lg)_minmax(0,1fr)] items-center gap-4">
      <span className="flex h-full flex-col items-center gap-2 py-2">
        <i className="w-path-width flex-1 bg-border" />
        {middle}
        {middle && <i className="w-path-width flex-1 bg-border" />}
      </span>
      {aside}
    </div>
  )
}

/** A member who made no track with their group: the proof is the group, without an album. */
function isGroupOnly(link: Link | PendingLink, a: ShownArtist, b: ShownArtist) {
  return 'title' in link && link.type === 'member' && !link.album && (a.name === link.title || b.name === link.title)
}
