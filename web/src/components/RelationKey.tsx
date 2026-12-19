import { useState } from 'react'
import type { LinkType } from '../api'
import { useWords } from '../language'
import { RelationLine } from './RelationLine'

/**
 * The legend: what each shape of the path line means. Closed it is the word
 * "legend" next to the lines; it opens on hover, and a click (or Enter)
 * keeps it open. Not on narrow screens.
 */
export function RelationKey({ types }: { types: LinkType[] }) {
  const [hover, setHover] = useState(false)
  const [pinned, setPinned] = useState(false)
  const words = useWords()
  return (
    <button
      type="button"
      aria-expanded={hover || pinned}
      onClick={() => setPinned(!pinned)}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      className="relation-key relative block min-h-12 w-full cursor-pointer text-left max-[860px]:hidden"
    >
      <span className="relation-key-name type-relation absolute top-3 left-[calc(56px+var(--spacing-3))] text-ink-muted">
        {words.legend}
      </span>
      {types.map((type) => (
        <span key={type} className="relation-key-row">
          <RelationLine type={type} horizontal />
          <span className="type-relation">{words.linkType[type]}</span>
        </span>
      ))}
    </button>
  )
}
