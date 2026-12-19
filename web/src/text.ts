// The Dutch words of the page, in one place for the language button (ticket 15).
import type { ArtistDetail, LinkType } from './api'

export const LINK_TYPE_WORDS: Record<LinkType, string> = {
  feature: 'feature',
  production: 'productie',
  member: 'bandlid',
}

/** Such as "8.577". */
export const formatCount = (n: number) => n.toLocaleString('nl-NL')

export const hopsWord = (hops: number) => (hops === 1 ? 'hop' : 'hops')

/** Such as "8.577 verbindingen doorzocht". */
export const checkedText = (checked: number) =>
  `${formatCount(checked)} ${checked === 1 ? 'verbinding' : 'verbindingen'} doorzocht`

/** Under the number that counts up while the search runs. */
export const COUNTING_WORDS = 'verbindingen doorzocht'

/** Such as "+7 andere nummers". */
export const othersText = (others: number) =>
  `+${formatCount(others)} ${others === 1 ? 'ander nummer' : 'andere nummers'}`

/** The name of the Genius search for a proof track, such as "Poetic Justice op Genius". */
export const geniusLabel = (title: string) => `${title} op Genius`

/** What a screen reader says about a path, such as "3 hops van Drake naar Nirvana". */
export const pathAnnouncement = (hops: number, from: string, to: string) =>
  `${hops} ${hopsWord(hops)} van ${from} naar ${to}`

/** Such as "actief 2006–2024 · 340 releases · o.a. met Rihanna". */
export function detailText({ releases, from, to, partner }: ArtistDetail) {
  const parts = []
  if (from !== undefined && to !== undefined) {
    parts.push(from === to ? `actief ${from}` : `actief ${from}–${to}`)
  }
  parts.push(`${formatCount(releases)} ${releases === 1 ? 'release' : 'releases'}`)
  if (partner) parts.push(`o.a. met ${partner}`)
  return parts.join(' · ')
}

/** The choice between namesakes, such as "Welke Nirvana?". */
export const whichText = (name: string) => `Welke ${name}?`

export const NOT_FOUND = 'Niet gevonden in Discogs'

export const TWO_DIFFERENT = 'Kies twee verschillende artiesten.'

/** On an artist in the path: search again from them. */
export const searchFromText = (name: string) => `Zoek vanaf ${name}`

export const LEGEND = 'legenda'

export const SERVER_ERROR = 'De server gaf geen antwoord. Probeer het opnieuw.'

/** The record: clicking it stops it, or lets it spin again. */
export const recordText = (paused: boolean) =>
  paused ? 'Hop Count, laat de plaat draaien' : 'Hop Count, zet de plaat stil'

export const HOME = 'Hop Count, terug naar het begin'
