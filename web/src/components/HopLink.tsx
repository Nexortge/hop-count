import type { CreditLine, Link } from '../api'
import { useWords } from '../language'
import { AlbumCover } from './Portrait'

/** A hop whose proof track is on its way: only the kind of connection is known. */
export type PendingLink = Pick<Link, 'type'>

type HopLinkProps = {
  link: Link | PendingLink
  /** A member who made no track with their group has the group itself as proof. */
  groupOnly?: boolean
}

/**
 * One hop: the kind of connection and the proof track, with its credits,
 * album and year. While the proof track is on its way, grey bars hold the
 * place of the title and the lines under it.
 */
export function HopLink({ link, groupOnly }: HopLinkProps) {
  const words = useWords()
  if (!('title' in link)) {
    return (
      <div className="hop-link flex min-w-0 items-start gap-4">
        <AlbumCover />
        <div className="grid min-w-0 flex-1 gap-1">
          <p className="type-relation mb-1 text-ink-muted">{words.linkType[link.type]}</p>
          <p className="type-title">
            <span className="placeholder w-[min(160px,100%)]" />
          </p>
          <p className="type-meta">
            <span className="placeholder w-[min(260px,100%)]" />
          </p>
          <p className="type-meta">
            <span className="placeholder w-[min(200px,100%)]" />
          </p>
        </div>
      </div>
    )
  }
  const albumAndYear = [link.album, link.year].filter((part) => part !== undefined && part !== '').join(' · ')
  return (
    <div className="hop-link flex min-w-0 items-start gap-4">
      <AlbumCover src={link.cover} />
      <div className="grid min-w-0 gap-1 [overflow-wrap:anywhere]">
        <p className="type-relation mb-1 text-ink-muted">{words.linkType[link.type]}</p>
        {groupOnly ? (
          <p className="type-title">{words.memberOf(link.title)}</p>
        ) : (
          <>
            <p className="type-title">
              <a
                href={geniusSearchUrl(link)}
                target="_blank"
                rel="noopener noreferrer"
                aria-label={words.geniusLabel(link.title)}
                className="underline-offset-4 decoration-1 hover:underline"
              >
                {link.title}
              </a>
            </p>
            {link.credits.length > 0 && (
              <p className="type-meta -my-0.5 whitespace-pre-line text-ink-muted leading-[24px]">
                {creditsText(link.credits)}
              </p>
            )}
            {albumAndYear && <p className="type-meta text-ink-muted">{albumAndYear}</p>}
          </>
        )}
        {link.as && <p className="type-meta text-ink-muted">{words.creditedAs(link.as)}</p>}
        {link.others > 0 && <p className="type-meta">{words.others(link.others)}</p>}
      </div>
    </div>
  )
}

/** The credits as lines, such as "Kendrick Lamar" and "Featuring: Drake". */
function creditsText(credits: CreditLine[]) {
  return credits
    .map(({ role, names }) => (role ? `${role}: ` : '') + names.join(', '))
    .join('\n')
}

/**
 * The Genius search page for the proof track: its first main artist and the
 * title (for an album as proof, the album title). More artists in the search
 * make Genius miss the track.
 */
function geniusSearchUrl({ credits, title }: Link) {
  const mainArtist = credits.find((credit) => !credit.role)?.names[0]
  const query = mainArtist ? `${mainArtist} ${title}` : title
  return `https://genius.com/search?q=${encodeURIComponent(query)}`
}
