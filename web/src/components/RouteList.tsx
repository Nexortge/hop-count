import { Fragment, useLayoutEffect, useRef, type CSSProperties, type KeyboardEvent, type RefObject } from 'react'
import type { Artist, Route } from '../api'
import { useWords } from '../language'
import { Portrait } from './Portrait'
import { RelationLine } from './RelationLine'

type RouteListProps = {
  /** The strongest routes, the route shown first. */
  routes: Route[]
  /** Number of all routes as short, the one shown included; the list may show fewer. */
  total: number
  /** The from- and to-artist, with their photos. */
  from: Artist
  to: Artist
  /** The place in the list of the route shown, which is marked. */
  shown: number
  /** Shows the route at this place in the list. */
  onOpen: (place: number) => void
  /** Where the list was scrolled to when it closed, to open there again. */
  place: RefObject<ListPlace | null>
}

/** Where the page and the scrolling box of the table were scrolled to. */
export type ListPlace = { page: number; top: number; left: number }

/**
 * The strongest routes as a table: per route the chain of artists with the
 * line of each hop, the number of hops and the number of tracks made together
 * along it. The route shown is marked; in the other routes an artist in the
 * same place as there is dimmed, so what differs stands out. A row opens its
 * route, with the mouse or with Enter. A wide table scrolls sideways, with
 * hops and tracks staying in view on the right.
 */
export function RouteList({ routes, total, from, to, shown, onOpen, place }: RouteListProps) {
  const words = useWords()
  const scroller = useScrollEdges()
  useListPlace(scroller, place)
  const marked = routes[shown] ?? routes[0]
  const hops = marked.types.length
  // The lines of the hops share the room left by the artists equally.
  const style = { '--name-width': hops > 4 ? '126px' : '240px', '--line-width': `${100 / hops}%` } as CSSProperties
  return (
    <div className="route-list">
      <div ref={scroller} className="route-scroll">
        <table aria-label={words.otherRoutesList} className="route-table" style={style}>
          <thead className="type-meta text-ink-muted">
            <tr>
              <td colSpan={2 * hops + 1}>
                <span className="route-heading">{words.routesHeading(total)}</span>
              </td>
              <th scope="col" className="route-hops">
                {words.hopsColumn}
              </th>
              <th scope="col" className="route-tracks">
                {words.tracksColumn}
              </th>
            </tr>
          </thead>
          <tbody>
            {routes.map((route, i) => {
              const last = route.artists.length - 1
              // A column of its own, so the lines of all routes start and end in the same place.
              const line = (k: number) => (
                <td aria-hidden className="route-line">
                  <span className="route-line-fade">
                    <RelationLine type={route.types[k]} horizontal from={k / hops} to={(k + 1) / hops} />
                  </span>
                </td>
              )
              return (
                <tr
                  key={route.artists.map((artist) => artist.id).join()}
                  tabIndex={0}
                  onClick={() => onOpen(i)}
                  onKeyDown={(event: KeyboardEvent) => {
                    if (event.key !== 'Enter' && event.key !== ' ') return
                    event.preventDefault()
                    onOpen(i)
                  }}
                  aria-current={i === shown ? 'true' : undefined}
                  aria-label={words.routeLabel(
                    route.artists.map((artist) => artist.name),
                    route.strength,
                  )}
                >
                  <td className="route-artist">
                    <Portrait name={from.name} src={from.image} size="sm" tone={0} />
                  </td>
                  {line(0)}
                  {route.artists.slice(1, last).map((artist, k) => {
                    const same = i !== shown && marked.artists[k + 1]?.id === artist.id
                    return [
                      <td key={`artist-${k}`} className="route-artist">
                        <span
                          title={artist.name}
                          className={`route-name type-label${same ? ' text-ink-muted' : ''}`}
                        >
                          {artist.name}
                        </span>
                      </td>,
                      <Fragment key={`line-${k}`}>{line(k + 1)}</Fragment>,
                    ]
                  })}
                  <td className="route-artist">
                    <Portrait name={to.name} src={to.image} size="sm" tone={1} />
                  </td>
                  <td className="route-hops type-meta text-ink-muted">{hops}</td>
                  <td className="route-tracks type-label">{words.count(route.strength)}</td>
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
    </div>
  )
}

/**
 * Keeps where the page and the table were scrolled to when the list closes,
 * and scrolls there again when it opens.
 */
function useListPlace(scroller: RefObject<HTMLDivElement | null>, place: RefObject<ListPlace | null>) {
  useLayoutEffect(() => {
    const box = scroller.current
    const at = place.current
    if (box && at) {
      window.scrollTo(0, at.page)
      box.scrollTop = at.top
      box.scrollLeft = at.left
    }
    return () => {
      place.current = { page: window.scrollY, top: box?.scrollTop ?? 0, left: box?.scrollLeft ?? 0 }
    }
  }, [scroller, place])
}

/**
 * Marks the scrolling box of the table: `data-wide` when the table is wider
 * than the box (then the box gets a height of its own, so its scrollbar stays
 * in view), and `data-more` while more is to the right (then the columns that
 * stay in view fade the names that go under them).
 */
function useScrollEdges() {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const box = ref.current
    if (!box) return
    const mark = () => {
      box.dataset.wide = String(box.scrollWidth > box.clientWidth + 1)
      box.dataset.more = String(box.scrollLeft + box.clientWidth < box.scrollWidth - 1)
    }
    mark()
    box.addEventListener('scroll', mark, { passive: true })
    const sizes = typeof ResizeObserver === 'function' ? new ResizeObserver(mark) : null
    sizes?.observe(box)
    return () => {
      box.removeEventListener('scroll', mark)
      sizes?.disconnect()
    }
  }, [])
  return ref
}
