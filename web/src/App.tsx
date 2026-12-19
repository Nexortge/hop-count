import { useState, type FormEvent } from 'react'
import {
  findArtists,
  findPath,
  type Artist,
  type ArtistDetail,
  type Link,
  type LinkType,
  type PathResponse,
} from './api'

export function App() {
  const [from, setFrom] = useState<Artist | null>(null)
  const [to, setTo] = useState<Artist | null>(null)
  const [result, setResult] = useState<PathResponse | null>(null)
  const [error, setError] = useState<string | null>(null)

  function choose(setArtist: (artist: Artist) => void) {
    return (artist: Artist) => {
      setArtist(artist)
      setResult(null)
    }
  }

  async function search() {
    if (!from || !to) return
    setError(null)
    try {
      setResult(await findPath(from.id, to.id))
    } catch (err) {
      setError(String(err))
    }
  }

  return (
    <main>
      <h1>Hop Count</h1>
      <ArtistPicker label="Van" selected={from} onSelect={choose(setFrom)} />
      <ArtistPicker label="Naar" selected={to} onSelect={choose(setTo)} />
      <button type="button" onClick={search} disabled={!from || !to}>
        Zoek pad
      </button>
      {error && <p role="alert">{error}</p>}
      {result && <PathText result={result} />}
    </main>
  )
}

function PathText({ result }: { result: PathResponse }) {
  if ('noPath' in result) {
    return (
      <section>
        <p role="status">Geen pad gevonden</p>
        <SearchedText checked={result.checked} />
      </section>
    )
  }
  const hops = result.links.length
  const names = result.artists.map((artist) => artist.name).join(' → ')
  return (
    <section>
      <p role="status">
        {names}, {hops} {hops === 1 ? 'hop' : 'hops'}
      </p>
      <SearchedText checked={result.checked} />
      <ol>
        {result.links.map((link, i) => (
          <li key={i}>
            {result.artists[i].name} → {result.artists[i + 1].name}:{' '}
            <ProofText link={link} between={[result.artists[i], result.artists[i + 1]]} />
          </li>
        ))}
      </ol>
    </section>
  )
}

/** Such as "8.577 verbindingen doorzocht". */
function SearchedText({ checked }: { checked: number }) {
  const count = checked.toLocaleString('nl-NL')
  return <p>{count} {checked === 1 ? 'verbinding' : 'verbindingen'} doorzocht</p>
}

const LINK_TYPE_NAMES: Record<LinkType, string> = {
  feature: 'feature',
  production: 'productie',
  member: 'bandlid',
}

/** The proof track of one hop, such as "feature · Poetic Justice (Featuring) · Good Kid, M.A.A.d City, 2012 · +7 andere nummers". */
function ProofText({ link, between }: { link: Link; between: [Artist, Artist] }) {
  // A member who made no track with the group has the group itself as proof.
  const isGroupOnly =
    link.type === 'member' && !link.album && between.some((artist) => artist.name === link.title)
  const parts = [LINK_TYPE_NAMES[link.type]]
  if (isGroupOnly) {
    parts.push(`lid van ${link.title}`)
  } else {
    parts.push(link.credit ? `${link.title} (${link.credit})` : link.title)
    const albumAndYear = [link.album, link.year].filter((part) => part !== undefined).join(', ')
    if (albumAndYear) parts.push(albumAndYear)
  }
  if (link.as) parts.push(`als ${link.as}`)
  if (link.others > 0) {
    parts.push(`+${link.others} ${link.others === 1 ? 'ander nummer' : 'andere nummers'}`)
  }
  return <span>{parts.join(' · ')}</span>
}

/** Such as "actief 2006–2024 · 340 releases · o.a. met Rihanna". */
function detailText({ releases, from, to, partner }: ArtistDetail) {
  const parts = []
  if (from !== undefined && to !== undefined) {
    parts.push(from === to ? `actief ${from}` : `actief ${from}–${to}`)
  }
  parts.push(`${releases.toLocaleString('nl-NL')} ${releases === 1 ? 'release' : 'releases'}`)
  if (partner) parts.push(`o.a. met ${partner}`)
  return parts.join(' · ')
}

type ArtistPickerProps = {
  label: string
  selected: Artist | null
  onSelect: (artist: Artist) => void
}

function ArtistPicker({ label, selected, onSelect }: ArtistPickerProps) {
  const [query, setQuery] = useState('')
  const [hits, setHits] = useState<Artist[] | null>(null)
  const [error, setError] = useState<string | null>(null)

  async function search(event: FormEvent) {
    event.preventDefault()
    setError(null)
    try {
      setHits(await findArtists(query))
    } catch (err) {
      setHits(null)
      setError(String(err))
    }
  }

  return (
    <form onSubmit={search}>
      <label>
        {label}: <input value={query} onChange={(event) => setQuery(event.target.value)} />
      </label>
      <button type="submit">Zoek artiest</button>
      {selected && <span> gekozen: {selected.name}</span>}
      {error && <p role="alert">{error}</p>}
      {hits && hits.length === 0 && <p>Niet gevonden in Discogs</p>}
      {hits && hits.length > 0 && (
        <ul>
          {hits.map((artist) => (
            <li key={artist.id}>
              <button
                type="button"
                onClick={() => {
                  onSelect(artist)
                  setHits(null)
                }}
              >
                {artist.name}
              </button>{' '}
              <small>{detailText(artist.detail)}</small>
            </li>
          ))}
        </ul>
      )}
    </form>
  )
}
