import { useRef, useState } from 'react'
import { httpApi, type Artist, type HopCountApi, type PathResponse } from './api'
import { NoPath } from './components/NoPath'
import { HopTotal } from './components/HopTotal'
import { PathChain } from './components/PathChain'
import { PathSearch } from './components/PathSearch'
import { RecordLogo } from './components/RecordLogo'
import { pathAnnouncement } from './text'

/** One artist field: what was typed, the suggestions, and the chosen artist. */
type Field = { text: string; options: Artist[]; artist: Artist | null }

const EMPTY: Field = { text: '', options: [], artist: null }

type Result = { from: Artist; to: Artist; response: PathResponse }

export function App({ api = httpApi }: { api?: HopCountApi }) {
  const from = useArtistField(api)
  const to = useArtistField(api)
  const [result, setResult] = useState<Result | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  /** The start screen lasts until the first search, and comes back through the heading. */
  const [start, setStart] = useState(true)
  const toInput = useRef<HTMLInputElement>(null)
  const searches = useRef(0)

  const ready = !!(from.field.artist && to.field.artist && from.field.artist.id !== to.field.artist.id)
  const empty = !from.field.text && !to.field.text

  async function findPath(a: Artist, b: Artist) {
    const mine = ++searches.current
    setStart(false)
    setLoading(true)
    setResult(null)
    setError(null)
    try {
      const response = await api.findPath(a.id, b.id)
      if (mine === searches.current) setResult({ from: a, to: b, response })
    } catch {
      if (mine === searches.current) setError('De server gaf geen antwoord. Probeer het opnieuw.')
    } finally {
      if (mine === searches.current) setLoading(false)
    }
  }

  function home() {
    searches.current++
    setStart(true)
    from.reset()
    to.reset()
    setResult(null)
    setLoading(false)
    setError(null)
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
    toInput.current?.focus()
  }

  return (
    <main className="mx-auto grid max-w-[1200px] gap-6 px-6 pt-5 pb-6 max-[860px]:gap-5 max-[860px]:p-4">
      <Header start={start} onHome={home} />
      <PathSearch
        from={from.props}
        to={{ ...to.props, inputRef: toInput }}
        disabled={!ready}
        loading={loading}
        onSubmit={() => from.field.artist && to.field.artist && findPath(from.field.artist, to.field.artist)}
        onSwap={swap}
      />
      <p role="status" className="sr-only">
        {announcement(loading, result)}
      </p>
      {error && (
        <p role="alert" className="type-body text-ink-muted">
          {error}
        </p>
      )}
      {result && <ResultView result={result} onRetry={retry} />}
      {!result && !loading && empty && <DataSource />}
    </main>
  )
}

function announcement(loading: boolean, result: Result | null) {
  if (loading) return 'Zoeken…'
  if (!result) return ''
  const { response, from, to } = result
  if ('noPath' in response) return 'Geen pad gevonden'
  return pathAnnouncement(response.links.length, from.name, to.name)
}

function ResultView({ result, onRetry }: { result: Result; onRetry: () => void }) {
  const { response } = result
  return (
    <section
      aria-label="Resultaat"
      className="grid grid-cols-[minmax(0,5fr)_minmax(0,7fr)] items-start gap-5 max-[860px]:grid-cols-1"
    >
      {'noPath' in response ? (
        <NoPath from={result.from} to={result.to} onRetry={onRetry}>
          <DataSource />
        </NoPath>
      ) : (
        <>
          <div className="sticky top-5 grid gap-5 max-[860px]:static">
            <HopTotal hops={response.links.length} checked={response.checked} />
            <DataSource />
          </div>
          <PathChain artists={response.artists} links={response.links} animate />
        </>
      )}
    </section>
  )
}

function DataSource() {
  return <p className="type-meta text-ink-muted">Data van Discogs</p>
}

/**
 * The name. On the start screen the record stands large next to it; after the
 * first search it is a small heading that leads back to the start.
 */
function Header({ start, onHome }: { start: boolean; onHome: () => void }) {
  if (start) {
    return (
      <header className="flex h-(--record) items-center gap-[min(40px,4vw)] [--record:min(320px,40vw)]">
        <div className="size-(--record) flex-none">
          <RecordLogo />
        </div>
        <h1 className="font-sans text-[calc(var(--record)*0.4375)] leading-[0.92] font-medium tracking-[-0.04em] max-[860px]:text-[calc(var(--record)*0.4)]">
          <span className="block">Hop</span> <span className="block">Count</span>
        </h1>
      </header>
    )
  }
  return (
    <header className="h-10">
      <h1 className="type-title">
        <button
          type="button"
          aria-label="Hop Count, terug naar het begin"
          onClick={onHome}
          className="flex h-10 cursor-pointer items-center gap-3"
        >
          <span className="size-10 flex-none">
            <RecordLogo />
          </span>
          Hop Count
        </button>
      </h1>
    </header>
  )
}

/** The state of one artist field, with suggestions from the server as you type. */
function useArtistField(api: HopCountApi) {
  const [field, setField] = useState<Field>(EMPTY)
  const latest = useRef(0)

  async function suggest(text: string) {
    const mine = ++latest.current
    // The old suggestions stay until the new ones are there, so the list doesn't flicker.
    setField((now) => ({ text, options: text.trim() ? now.options : [], artist: null }))
    if (!text.trim()) return
    try {
      const options = await api.findArtists(text.trim())
      if (mine === latest.current) setField((now) => ({ ...now, options }))
    } catch {
      // No suggestions this time; the next letter asks again.
    }
  }

  function set(next: Field) {
    latest.current++
    setField(next)
  }

  return {
    field,
    set,
    reset: () => set(EMPTY),
    props: {
      value: field.text,
      options: field.artist ? [] : field.options,
      onChange: (text: string) => void suggest(text),
      onSelect: (artist: Artist) => set({ text: artist.name, options: [], artist }),
    },
  }
}
