import type { Link } from '../api'
import { LINK_TYPE_WORDS, geniusLabel, othersText } from '../text'
import { AlbumCover } from './Portrait'

type HopLinkProps = {
  link: Link
  /** The names of the two artists of the hop, for the Genius search. */
  artistNames: [string, string]
  /** A member who made no track with their group has the group itself as proof. */
  groupOnly?: boolean
}

/** One hop: the kind of connection and the proof track, with its credit, album and year. */
export function HopLink({ link, artistNames, groupOnly }: HopLinkProps) {
  const albumAndYear = [link.album, link.year].filter((part) => part !== undefined && part !== '').join(' · ')
  return (
    <div className="hop-link flex min-w-0 items-start gap-4">
      <AlbumCover src={link.cover} />
      <div className="grid min-w-0 gap-1 [overflow-wrap:anywhere]">
        <p className="type-relation mb-1 text-ink-muted">{LINK_TYPE_WORDS[link.type]}</p>
        {groupOnly ? (
          <p className="type-title">lid van {link.title}</p>
        ) : (
          <>
            <p className="type-title">
              <a
                href={geniusSearchUrl(artistNames, link.title)}
                target="_blank"
                rel="noopener noreferrer"
                aria-label={geniusLabel(link.title)}
                className="underline-offset-4 decoration-1 hover:underline"
              >
                {link.title}
              </a>
            </p>
            {link.credit && <p className="type-meta text-ink-muted">{link.credit}</p>}
            {albumAndYear && <p className="type-meta text-ink-muted">{albumAndYear}</p>}
          </>
        )}
        {link.as && <p className="type-meta text-ink-muted">als {link.as}</p>}
        {link.others > 0 && <p className="type-meta">{othersText(link.others)}</p>}
      </div>
    </div>
  )
}

/**
 * The Genius search page for the proof track: the two artists and the title
 * (for an album as proof, the album title). The server does not yet say who
 * the main artist is, so both artists of the hop are in the search; Genius
 * finds the track all the same.
 */
function geniusSearchUrl(artistNames: string[], title: string) {
  return `https://genius.com/search?q=${encodeURIComponent([...artistNames, title].join(' '))}`
}
