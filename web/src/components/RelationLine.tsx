import type { CSSProperties } from 'react'
import type { LinkType } from '../api'
import { toneColor } from './tone'

type RelationLineProps = {
  type: LinkType
  /** Where on the path the line starts and ends, from 0 (from-artist) to 1 (to-artist). */
  from?: number
  to?: number
  /** Lying down, as in the legend. */
  horizontal?: boolean
}

/** The path line of one hop. Its shape says the kind: solid, dashed or double. */
export function RelationLine({ type, from = 0, to = 1, horizontal }: RelationLineProps) {
  const style = { '--from': toneColor(from), '--to': toneColor(to) } as CSSProperties
  const classes = ['relation-line', `relation-line-${type}`, horizontal ? 'relation-line-horizontal' : '']
  return <span aria-hidden className={classes.join(' ')} style={style} />
}
