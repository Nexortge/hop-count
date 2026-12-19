import type { Link } from '../api'
import { LINK_TYPE_WORDS, othersText } from '../text'
import { AlbumCover } from './Portrait'

type HopLinkProps = {
  link: Link
  /** A member who made no track with their group has the group itself as proof. */
  groupOnly?: boolean
}

/** One hop: the kind of connection and the proof track, with its credit, album and year. */
export function HopLink({ link, groupOnly }: HopLinkProps) {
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
            <p className="type-title">{link.title}</p>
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
