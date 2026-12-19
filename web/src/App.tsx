import { useState, type FormEvent } from 'react'
import { findArtists, findPath, type Artist, type PathResponse } from './api'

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
    return <p role="status">Geen pad gevonden</p>
  }
  const hops = result.links.length
  const names = result.artists.map((artist) => artist.name).join(' → ')
  return (
    <p role="status">
      {names}, {hops} {hops === 1 ? 'hop' : 'hops'}
    </p>
  )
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
              </button>
            </li>
          ))}
        </ul>
      )}
    </form>
  )
}
