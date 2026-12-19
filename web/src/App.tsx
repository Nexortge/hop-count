import { useEffect, useLayoutEffect, useRef, useState, type ComponentProps, type RefObject } from 'react'
import { httpApi, type Artist, type HopCountApi, type LinkType, type PathResponse } from './api'
import { NoPath } from './components/NoPath'
import { HopTotal } from './components/HopTotal'
import { OtherRoutes } from './components/OtherRoutes'
import { PathChain } from './components/PathChain'
import { PathSearch } from './components/PathSearch'
import { Record } from './components/Record'
import { RecordLogo } from './components/RecordLogo'
import { RelationKey } from './components/RelationKey'
import { RouteList, type ListPlace } from './components/RouteList'
import { RESULT_GRID, RESULT_SIDE } from './components/layout'
import { SearchAnimation, type SearchAnswer } from './components/SearchAnimation'
import { reducedMotion } from './motion'
import { LanguageSwitch } from './components/LanguageSwitch'
import { useDocumentLanguage, useWords } from './language'
import type { Words } from './text'
import { useRoutes, type Routes } from './routes'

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
  /** The strongest routes of the result, and which one is shown. */
  const routes = useRoutes(api)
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
    routes.reset()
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
    routes.reset()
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
    routes.reset()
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
  const listing = routes.listOpen && !!result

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
        {announcement(words, loading, result, listing, routes.opened?.proven === 'loading')}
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
            routes={routes}
            onRetry={retry}
            onPick={pick}
          />
        </div>
      )}
      {!result && !loading && empty && <DataSource />}
    </main>
  )
}

function announcement(words: Words, loading: boolean, result: Result | null, listing: boolean, tracksLoading: boolean) {
  if (loading) return words.searching
  if (!result) return ''
  if (listing) return words.otherRoutesList
  if (tracksLoading) return words.loadingTracks
  const { response, from, to } = result
  if ('noPath' in response) return words.noPath
  return words.pathAnnouncement(response.links.length, from.name, to.name)
}

type ResultViewProps = {
  result: Result
  /** How long numbers take to count up, in ms; 0 shows them at once. */
  countTime: number
  /** The strongest routes of this result, and which one is shown. */
  routes: Routes
  onRetry: () => void
  onPick: (artist: Artist) => void
}

function ResultView({ result, countTime, routes, onRetry, onPick }: ResultViewProps) {
  const { response } = result
  const words = useWords()
  const section = useRef<HTMLElement>(null)
  /** Where the list was scrolled to, to open there again. */
  const listPlace = useRef<ListPlace | null>(null)
  const { listOpen, closeList } = routes

  useEffect(() => {
    if (!listOpen) return
    // Escape closes the list, but not when it closes the suggestions of a field.
    const close = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !(event.target instanceof HTMLInputElement)) closeList()
    }
    document.addEventListener('keydown', close)
    return () => document.removeEventListener('keydown', close)
  }, [listOpen, closeList])

  // Leaving the list, the route shown starts at the top of the page.
  const wasOpen = useRef(listOpen)
  /** The path draws itself hop by hop until the list first opens; after that a route only fades in. */
  const [fresh, setFresh] = useState(true)
  useLayoutEffect(() => {
    if (listOpen) setFresh(false)
    if (wasOpen.current && !listOpen) window.scrollTo(0, 0)
    wasOpen.current = listOpen
  }, [listOpen])

  function openRoute(place: number) {
    routes.open(place)
    // The button stays, as the way back to the list.
    section.current?.querySelector<HTMLElement>('.other-routes')?.focus({ preventScroll: true })
  }

  if ('noPath' in response) {
    return (
      <section aria-label={words.result} className={`pop ${RESULT_GRID}`}>
        <NoPath from={result.from} to={result.to} onRetry={onRetry}>
          <DataSource />
        </NoPath>
      </section>
    )
  }

  const { list, opened } = routes
  const types = opened ? opened.listed.types : response.links.map((link) => link.type)
  const ends = [response.artists[0], response.artists[response.artists.length - 1]]
  return (
    <section
      ref={section}
      aria-label={words.result}
      className={`pop ${RESULT_GRID}${listOpen ? ' result-routes' : ''}`}
    >
      <div className={`result-side ${RESULT_SIDE}`}>
        <HopTotal hops={response.links.length} checked={response.checked} />
        <OtherRoutes
          routes={response.otherRoutes}
          countTime={countTime}
          open={listOpen}
          onToggle={() => routes.toggleList(result.from.id, result.to.id)}
        />
        {/* The routes in the list may have any kind of connection. */}
        <RelationKey types={LINK_TYPES.filter((type) => listOpen || types.includes(type))} />
        <DataSource />
      </div>
      {!listOpen ? (
        !opened ? (
          <ShownRoute artists={response.artists} links={response.links} fresh={fresh} onPick={onPick} />
        ) : opened.proven === 'failed' ? (
          <p role="alert" className="type-body text-ink-muted">
            {words.serverError}
          </p>
        ) : opened.proven === 'loading' ? (
          // The names and kinds of connection are known; the proof tracks are on their way.
          <ShownRoute
            busy
            artists={opened.listed.artists.map((artist, i, all) =>
              i === 0 ? ends[0] : i === all.length - 1 ? ends[1] : artist,
            )}
            links={opened.listed.types.map((type) => ({ type }))}
          />
        ) : (
          <ShownRoute artists={opened.proven.artists} links={opened.proven.links} onPick={onPick} />
        )
      ) : list === 'failed' ? (
        <p role="alert" className="route-list type-body text-ink-muted">
          {words.serverError}
        </p>
      ) : list === 'loading' || list === null ? (
        <p aria-busy className="route-list type-meta text-ink-muted">
          {words.loadingRoutes}
        </p>
      ) : (
        // The server gives no routes only without a path, which has no list.
        list.length > 0 && (
          <RouteList
            routes={list}
            total={response.otherRoutes + 1}
            from={ends[0]}
            to={ends[1]}
            shown={routes.shown}
            onOpen={openRoute}
            place={listPlace}
          />
        )
      )}
    </section>
  )
}

/**
 * The route shown next to the side of the result: the path, or a route
 * opened from the list. A fresh path draws itself hop by hop; else the route
 * fades in. Busy while its proof tracks are on their way: the same element
 * then, so the route doesn't appear twice.
 */
function ShownRoute<A extends Pick<Artist, 'id' | 'name' | 'image'>>({
  busy,
  fresh,
  ...route
}: { busy?: boolean; fresh?: boolean } & Omit<ComponentProps<typeof PathChain<A>>, 'animate'>) {
  return (
    <div aria-busy={busy || undefined} className={`min-w-0${fresh ? '' : ' route-appear'}`}>
      <PathChain {...route} animate={fresh} />
    </div>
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
