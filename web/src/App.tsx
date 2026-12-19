import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react'
import { httpApi, type Artist, type HopCountApi, type LinkType, type PathResponse, type Route } from './api'
import { NoPath } from './components/NoPath'
import { HopTotal } from './components/HopTotal'
import { OtherRoutes } from './components/OtherRoutes'
import { PathChain } from './components/PathChain'
import { PathSearch } from './components/PathSearch'
import { Record } from './components/Record'
import { RecordLogo } from './components/RecordLogo'
import { RelationKey } from './components/RelationKey'
import { RouteList } from './components/RouteList'
import { RESULT_GRID, RESULT_SIDE } from './components/layout'
import { SearchAnimation, type SearchAnswer } from './components/SearchAnimation'
import { reducedMotion } from './motion'
import { LanguageSwitch } from './components/LanguageSwitch'
import { useDocumentLanguage, useWords } from './language'
import type { Words } from './text'

/**
 * One artist field: what was typed, the suggestions, the text those
 * suggestions answer (null while they are on their way), and the chosen artist.
 */
type Field = { text: string; options: Artist[]; answered: string | null; artist: Artist | null }

const EMPTY: Field = { text: '', options: [], answered: null, artist: null }

type Result = { from: Artist; to: Artist; response: PathResponse }

/** A search on its way; `id` tells one search from the next, so each gets a fresh animation. */
type Search = { id: number; from: Artist; to: Artist; answer?: SearchAnswer }

/** How long the search animation lasts at least, in ms: the search itself takes a few. */
const SEARCH_TIME = 600

/** How long the number of other routes takes to count up, in ms. */
const COUNT_TIME = 700

/** The order of the kinds of connection in the legend. */
const LINK_TYPES: LinkType[] = ['feature', 'production', 'member']

type AppProps = {
  api?: HopCountApi
  /** How long the search animation lasts at least, in ms; nothing moves with "reduce motion". */
  searchTime?: number
}

export function App({ api = httpApi, searchTime = reducedMotion() ? 0 : SEARCH_TIME }: AppProps) {
  const from = useArtistField(api)
  const to = useArtistField(api)
  const [result, setResult] = useState<Result | null>(null)
  const [search, setSearch] = useState<Search | null>(null)
  /** The server gave no answer to the last search. */
  const [failed, setFailed] = useState(false)
  /** The start screen lasts until the first search, and comes back through the heading. */
  const [start, setStart] = useState(true)
  /** The record flies from the start screen to the result; later searches leave it where it is. */
  const [flight, setFlight] = useState(false)
  /** The list of the strongest routes is open, in place of the path. */
  const [routesOpen, setRoutesOpen] = useState(false)
  const toInput = useRef<HTMLInputElement>(null)
  const searches = useRef(0)
  const glide = useGlide()
  const words = useWords()
  useDocumentLanguage()

  const loading = search !== null
  const ready = !!(from.field.artist && to.field.artist && from.field.artist.id !== to.field.artist.id)
  const same = !!(from.field.artist && from.field.artist.id === to.field.artist?.id)
  const empty = !from.field.text && !to.field.text

  async function findPath(a: Artist, b: Artist) {
    const mine = ++searches.current
    const started = performance.now()
    setFlight(start)
    setStart(false)
    setSearch({ id: mine, from: a, to: b })
    setResult(null)
    setRoutesOpen(false)
    setFailed(false)
    let response: PathResponse
    try {
      response = await api.findPath(a.id, b.id)
    } catch {
      if (mine === searches.current) {
        setSearch(null)
        setFailed(true)
      }
      return
    }
    if (mine !== searches.current) return
    // The names the search passed go by after the answer, so they get some time even when it was slow.
    const end = Math.max(started + searchTime, performance.now() + searchTime / 3)
    setSearch({ id: mine, from: a, to: b, answer: { trace: response, end } })
    const wait = end - performance.now()
    if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait))
    if (mine !== searches.current) return
    glide.measure()
    setSearch(null)
    setResult({ from: a, to: b, response })
  }

  function home() {
    searches.current++
    setStart(true)
    // The large record and name come back at the top.
    window.scrollTo(0, 0)
    from.reset()
    to.reset()
    setResult(null)
    setRoutesOpen(false)
    setSearch(null)
    setFailed(false)
  }

  function swap() {
    const [a, b] = [from.field, to.field]
    from.set(b)
    to.set(a)
    // Swapping a shown path, or one being searched, searches the other way round.
    if ((result || loading) && ready && a.artist && b.artist) void findPath(b.artist, a.artist)
  }

  function retry() {
    to.reset()
    setResult(null)
    setRoutesOpen(false)
    toInput.current?.focus()
  }

  /**
   * An artist in the path becomes the from-artist, and the to-field waits for
   * a new to-artist: searching to the same one would only show the rest of this path.
   */
  function pick(artist: Artist) {
    from.choose(artist)
    retry()
  }

  const page = useRef<HTMLElement>(null)
  const header = useRef<HTMLElement>(null)
  useRecordSpot(page, header)
  const sign = result ? ('noPath' in result.response ? '?' : String(result.response.links.length)) : ''
  const listing = routesOpen && !!result

  return (
    <main
      ref={page}
      className={`${listing ? 'routes-open ' : ''}relative mx-auto grid max-w-[1200px] gap-6 px-6 pt-5 pb-6 [--record-start:min(320px,40vw)] [--record:min(240px,19vw)] max-[860px]:gap-5 max-[860px]:p-4 max-[860px]:[--record:176px]`}
    >
      <RecordLayer place={start ? 'start' : search || result ? 'result' : 'away'} flight={flight} sign={sign} />
      <Header ref={header} start={start} onHome={home} />
      <PathSearch
        from={from.props}
        to={{ ...to.props, note: to.props.note ?? (same ? words.twoDifferent : undefined), inputRef: toInput }}
        disabled={!ready}
        loading={loading}
        onSubmit={() => from.field.artist && to.field.artist && findPath(from.field.artist, to.field.artist)}
        onSwap={swap}
      />
      <p role="status" className="sr-only">
        {announcement(words, loading, result, listing)}
      </p>
      {failed && (
        <p role="alert" className="type-body text-ink-muted">
          {words.serverError}
        </p>
      )}
      {search && (
        <div ref={glide.before}>
          <SearchAnimation key={search.id} from={search.from} to={search.to} answer={search.answer} />
        </div>
      )}
      {result && (
        <div ref={glide.after}>
          <ResultView
            result={result}
            countTime={searchTime > 0 ? COUNT_TIME : 0}
            routesOpen={routesOpen}
            onRoutesOpen={setRoutesOpen}
            loadRoutes={() => api.findRoutes(result.from.id, result.to.id)}
            onRetry={retry}
            onPick={pick}
          />
        </div>
      )}
      {!result && !loading && empty && <DataSource />}
    </main>
  )
}

function announcement(words: Words, loading: boolean, result: Result | null, listing: boolean) {
  if (loading) return words.searching
  if (!result) return ''
  if (listing) return words.otherRoutesList
  const { response, from, to } = result
  if ('noPath' in response) return words.noPath
  return words.pathAnnouncement(response.links.length, from.name, to.name)
}

type ResultViewProps = {
  result: Result
  /** How long numbers take to count up, in ms; 0 shows them at once. */
  countTime: number
  /** The list of the strongest routes is open, in place of the path. */
  routesOpen: boolean
  onRoutesOpen: (open: boolean) => void
  /** Asks the server for the strongest routes. */
  loadRoutes: () => Promise<Route[]>
  onRetry: () => void
  onPick: (artist: Artist) => void
}

/** The strongest routes of a result: on their way, there, or the server gave no answer. */
type Routes = 'loading' | Route[] | 'failed'

function ResultView({ result, countTime, routesOpen, onRoutesOpen, loadRoutes, onRetry, onPick }: ResultViewProps) {
  const { response } = result
  const words = useWords()
  /** Asked for the first time the list opens, then kept for this result. */
  const [routes, setRoutes] = useState<Routes | null>(null)

  function toggleRoutes() {
    onRoutesOpen(!routesOpen)
    if (routesOpen || (routes && routes !== 'failed')) return
    setRoutes('loading')
    loadRoutes().then(setRoutes, () => setRoutes('failed'))
  }

  useEffect(() => {
    if (!routesOpen) return
    // Escape closes the list, but not when it closes the suggestions of a field.
    const close = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !(event.target instanceof HTMLInputElement)) onRoutesOpen(false)
    }
    document.addEventListener('keydown', close)
    return () => document.removeEventListener('keydown', close)
  }, [routesOpen, onRoutesOpen])

  return (
    <section
      aria-label={words.result}
      className={`pop ${RESULT_GRID}${routesOpen ? ' result-routes' : ''}`}
    >
      {'noPath' in response ? (
        <NoPath from={result.from} to={result.to} onRetry={onRetry}>
          <DataSource />
        </NoPath>
      ) : (
        <>
          <div className={`result-side ${RESULT_SIDE}`}>
            <HopTotal hops={response.links.length} checked={response.checked} />
            <OtherRoutes
              routes={response.otherRoutes}
              countTime={countTime}
              open={routesOpen}
              onToggle={toggleRoutes}
            />
            {/* The routes in the list may have any kind of connection. */}
            <RelationKey
              types={LINK_TYPES.filter((type) => routesOpen || response.links.some((link) => link.type === type))}
            />
            <DataSource />
          </div>
          {!routesOpen ? (
            <PathChain artists={response.artists} links={response.links} animate onPick={onPick} />
          ) : routes === 'failed' ? (
            <p role="alert" className="route-list type-body text-ink-muted">
              {words.serverError}
            </p>
          ) : routes === 'loading' || routes === null ? (
            <p aria-busy className="route-list type-meta text-ink-muted">
              {words.loadingRoutes}
            </p>
          ) : (
            // The server gives no routes only without a path, which has no list.
            routes.length > 0 && (
              <RouteList
                routes={routes}
                total={response.otherRoutes + 1}
                from={response.artists[0]}
                to={response.artists[response.artists.length - 1]}
              />
            )
          )}
        </>
      )}
    </section>
  )
}

function DataSource() {
  return <p className="data-source type-meta text-ink-muted">{useWords().dataSource}</p>
}

type RecordPlace = 'start' | 'result' | 'away'

/**
 * The one record of the page, in a layer of its own over the page: large on
 * the start screen, next to the name; after a search in the place next to
 * the result (`RecordSpot`), where it flies to; away while there is no
 * result. The place next to the result is measured by `useRecordSpot`.
 */
function RecordLayer({ place, flight, sign }: { place: RecordPlace; flight: boolean; sign: string }) {
  const away = place === 'away'
  return (
    <div className="record-layer">
      <div className={`record-place ${place}${flight ? ' flight' : ''}`} aria-hidden={away || undefined} inert={away}>
        <Record sign={sign} away={away} />
      </div>
    </div>
  )
}

/**
 * Keeps --record-y on the page: how far under the small heading the record
 * goes, to stand in the place next to the result. Measured from where that
 * place would be without scrolling, as the side of the result stays in view.
 */
function useRecordSpot(page: RefObject<HTMLElement | null>, header: RefObject<HTMLElement | null>) {
  const place = () => {
    const spot = page.current?.querySelector('[data-record-spot]')
    const side = spot?.closest('.result-side')
    const grid = side?.parentElement
    if (!page.current || !header.current || !spot || !side || !grid) return
    const top = header.current.getBoundingClientRect().bottom
    // With the list of routes open the side has no box of its own, and doesn't stay in view.
    const y =
      side.getClientRects().length === 0
        ? spot.getBoundingClientRect().top - top
        : grid.getBoundingClientRect().top - top + (spot.getBoundingClientRect().top - side.getBoundingClientRect().top)
    page.current.style.setProperty('--record-y', `${y}px`)
  }
  useLayoutEffect(place)
  useLayoutEffect(() => {
    if (!page.current || typeof ResizeObserver !== 'function') return
    const sizes = new ResizeObserver(place)
    sizes.observe(page.current)
    return () => sizes.disconnect()
  }, [])
}

type HeaderProps = { ref: RefObject<HTMLElement | null>; start: boolean; onHome: () => void }

/**
 * The name. On the start screen it stands large next to the record; after the
 * first search it is a small heading that leads back to the start. Going from
 * one to the other, "Hop" and "Count" each slide to their new place.
 */
function Header({ ref, start, onHome }: HeaderProps) {
  useSlidingWords(ref, start)
  const words = useWords()
  return (
    <header ref={ref} className={`heading${start ? ' start' : ''}`}>
      <h1 className="type-title">
        {start && <span className="sr-only">Hop Count</span>}
        <button
          type="button"
          aria-label={words.home}
          aria-hidden={start || undefined}
          tabIndex={start ? -1 : undefined}
          disabled={start}
          onClick={onHome}
          className="heading-small flex h-10 items-center gap-3 enabled:cursor-pointer"
        >
          <span className="heading-mark size-10 flex-none">
            <RecordLogo />
          </span>
          <span>
            <span className="word">Hop</span> <span className="word">Count</span>
          </span>
        </button>
      </h1>
      <LanguageSwitch className="language-switch absolute right-0 z-[2]" />
      <p className="heading-name" aria-hidden>
        <span className="word">Hop</span>
        <span className="word">Count</span>
      </p>
    </header>
  )
}

/** "Hop" and "Count" slide and grow or shrink from the large name to the small heading, and back. */
function useSlidingWords(header: RefObject<HTMLElement | null>, start: boolean) {
  const was = useRef(start)
  useLayoutEffect(() => {
    if (was.current === start) return
    was.current = start
    if (!header.current || reducedMotion()) return
    const small = [...header.current.querySelectorAll<HTMLElement>('.heading-small .word')]
    const large = [...header.current.querySelectorAll<HTMLElement>('.heading-name .word')]
    const [from, to] = start ? [small, large] : [large, small]
    to.forEach((word, i) => {
      const a = from[i]?.getBoundingClientRect()
      const b = word.getBoundingClientRect()
      if (!a || !b.height || typeof word.animate !== 'function') return
      word.animate(
        [
          { transform: `translate(${a.left - b.left}px, ${a.top - b.top}px) scale(${a.height / b.height})` },
          { transform: 'none' },
        ],
        { duration: 180, easing: 'cubic-bezier(.2,0,0,1)' },
      )
    })
  }, [header, start])
}

/**
 * The state of one artist field, with suggestions from the server as you type.
 * When the typed name is the name of more than one artist, the list asks
 * which one is meant; when the server knows no artist by it, the field says so.
 */
function useArtistField(api: HopCountApi) {
  const [field, setField] = useState<Field>(EMPTY)
  const latest = useRef(0)
  const words = useWords()

  async function suggest(text: string) {
    const mine = ++latest.current
    // The old suggestions stay until the new ones are there, so the list doesn't flicker.
    setField((now) => ({ text, options: text.trim() ? now.options : [], answered: null, artist: null }))
    if (!text.trim()) return
    try {
      const options = await api.findArtists(text.trim())
      if (mine === latest.current) setField((now) => ({ ...now, options, answered: text }))
    } catch {
      // No suggestions this time; the next letter asks again.
    }
  }

  function set(next: Field) {
    latest.current++
    setField(next)
  }

  const choose = (artist: Artist) => set({ text: artist.name, options: [], answered: null, artist })
  const namesakes = field.artist ? [] : field.options.filter((option) => sameName(option.name, field.text))
  const choosing = namesakes.length > 1

  return {
    field,
    set,
    choose,
    reset: () => set(EMPTY),
    props: {
      value: field.text,
      options: field.artist ? [] : choosing ? namesakes : field.options,
      keepOpen: choosing,
      note: choosing ? words.whichNamesake(namesakes[0].name) : notFound(field) ? words.notFound : undefined,
      onChange: (text: string) => void suggest(text),
      onSelect: choose,
    },
  }
}

const sameName = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()

/**
 * The server knows no artist by the typed name. Under three letters only an
 * exact name is found, so an empty answer says nothing yet.
 */
function notFound(field: Field) {
  return field.answered === field.text && field.text.trim().length >= 3 && field.options.length === 0
}

/**
 * The from- and to-artist glide from their place in the search animation to
 * their place in the result: measure the first before it goes, and the second
 * plays when the result is there.
 */
function useGlide() {
  const before = useRef<HTMLDivElement>(null)
  const after = useRef<HTMLDivElement>(null)
  const spots = useRef<DOMRect[] | null>(null)

  useLayoutEffect(() => {
    const from = spots.current
    spots.current = null
    if (!from || !after.current) return
    ends(after).forEach((portrait, i) => {
      const row = portrait.closest('.chain-artist')
      const a = from[i]
      const b = portrait.getBoundingClientRect()
      if (!row || !a || typeof row.animate !== 'function' || !b.width) return
      row.animate(
        [
          {
            transformOrigin: '0 0',
            transform: `translate(${a.left - b.left}px, ${a.top - b.top}px) scale(${a.width / b.width})`,
          },
          { transformOrigin: '0 0', transform: 'none' },
        ],
        { duration: 140, easing: 'cubic-bezier(.2,0,0,1)' },
      )
    })
  })

  return {
    before,
    after,
    measure() {
      spots.current = reducedMotion() ? null : ends(before).map((portrait) => portrait.getBoundingClientRect())
    },
  }
}

/** The portraits of the from- and to-artist on a path. */
function ends(root: RefObject<HTMLElement | null>) {
  const all = root.current ? [...root.current.querySelectorAll('.chain-artist .portrait')] : []
  return all.length > 1 ? [all[0], all[all.length - 1]] : []
}
