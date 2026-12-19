import type { CSSProperties } from 'react'
import type { LinkType } from '../api'
import { toneColor } from './tone'

type RelationLineProps = {
  type: LinkType
  /** Where on the path the line starts and ends, from 0 (from-artist) to 1 (to-artist). */
  from: number
  to: number
}

/** The path line of one hop. Its shape says the kind: solid, dashed or double. */
export function RelationLine({ type, from, to }: RelationLineProps) {
  const style = { '--from': toneColor(from), '--to': toneColor(to) } as CSSProperties
  return <span aria-hidden className={`relation-line relation-line-${type}`} style={style} />
}
