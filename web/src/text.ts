// The words of the page, in one place per language. The data from Discogs
// (names, titles, albums, credits) stays as it is in every language.
import { ROUTE_LIMIT, STRONGEST_ROUTES, type ArtistDetail, type LinkType } from './api'

/** The languages of the page, in the order of the language switch. */
export const LANGUAGES = ['nl', 'en'] as const

export type Language = (typeof LANGUAGES)[number]

export type Words = {
  /** The language's own name, for the language switch. */
  name: string
  /** The language switch as a whole. */
  languageSwitch: string
  linkType: Record<LinkType, string>
  /** Such as "8,577". */
  count: (n: number) => string
  hops: (hops: number) => string
  /** Such as "8,577 connections searched". */
  checked: (checked: number) => string
  /** Under the number that counts up while the search runs. */
  counting: string
  /** Such as "+7 other tracks". */
  others: (others: number) => string
  /** The number of other routes, such as "+2,481"; "1M+" from `ROUTE_LIMIT` on. */
  routeCount: (routes: number) => string
  /** What follows that number, such as "other routes". */
  otherRoutes: (routes: number) => string
  /** The list of the strongest routes, and what a screen reader says when it opens. */
  otherRoutesList: string
  /** Over the list: "50 strongest routes", or with fewer routes than that, all of them, such as "3 routes". */
  routesHeading: (routes: number) => string
  /** The columns of the list. */
  hopsColumn: string
  tracksColumn: string
  /** A route in the list, such as "Drake, Nile Rodgers, Kendrick Lamar: 2 hops, 12 tracks". */
  routeLabel: (names: string[], strength: number) => string
  /** While the list is on its way. */
  loadingRoutes: string
  /** Read out while the proof tracks of an opened route are on their way. */
  loadingTracks: string
  /** Closes the list. */
  backToRoute: string
  /** The name of the Genius search for a proof track, such as "Poetic Justice on Genius". */
  geniusLabel: (title: string) => string
  /** A member who made no track with their group, such as "member of Nirvana". */
  memberOf: (group: string) => string
  /** The name an artist is credited under, such as "as Viktor Vaughn". */
  creditedAs: (name: string) => string
  /** What a screen reader says about a path, such as "3 hops from Drake to Nirvana". */
  pathAnnouncement: (hops: number, from: string, to: string) => string
  /** Such as "active 2006–2024 · 340 releases · with Rihanna and others". */
  detail: (detail: ArtistDetail) => string
  /** The choice between namesakes, such as "Which Nirvana?". */
  whichNamesake: (name: string) => string
  notFound: string
  twoDifferent: string
  /** On an artist in the path: search again from them. */
  searchFrom: (name: string) => string
  legend: string
  serverError: string
  /** The record: clicking it stops it, or lets it spin again. */
  recordLabel: (paused: boolean) => string
  home: string
  from: string
  to: string
  artistPlaceholder: string
  swap: string
  findPath: string
  searching: string
  result: string
  pathList: string
  noPath: string
  otherArtist: string
  dataSource: string
  /** The small readme on the start screen, and its parts. */
  about: string
  aboutWhat: string
  aboutWhatText: string
  aboutHow: string
  aboutHowText: string
  aboutStack: string
  /** Such as "Built by Nexortge". */
  builtBy: (name: string) => string
  sourceOnGitHub: string
}

/** The detail line of an artist, such as "active 2006–2024 · 340 releases · with Rihanna and others". */
function detailWith(active: string, releases: (n: number) => string, partner: (name: string) => string) {
  return ({ releases: n, from, to, partner: name }: ArtistDetail) => {
    const parts = []
    if (from !== undefined && to !== undefined) parts.push(`${active} ${from === to ? from : `${from}–${to}`}`)
    parts.push(releases(n))
    if (name) parts.push(partner(name))
    return parts.join(' · ')
  }
}

const enCount = (n: number) => n.toLocaleString('en-US')
const nlCount = (n: number) => n.toLocaleString('nl-NL')
const hopsWord = (hops: number) => (hops === 1 ? 'hop' : 'hops')

const routeCountWith = (count: (n: number) => string) => (n: number) => (n >= ROUTE_LIMIT ? '1M+' : `+${count(n)}`)

/** "50 strongest routes", or with fewer routes all of them: "3 routes". */
const routesHeadingWith = (strongest: string, routes: (n: number) => string) => (n: number) =>
  n > STRONGEST_ROUTES ? `${STRONGEST_ROUTES} ${strongest}` : routes(n)

/** "Drake, Nile Rodgers, Kendrick Lamar: 2 hops, 12 tracks". */
const routeLabelWith = (tracks: (n: number) => string) => (names: string[], strength: number) =>
  `${names.join(', ')}: ${names.length - 1} ${hopsWord(names.length - 1)}, ${tracks(strength)}`

const EN: Words = {
  name: 'English',
  languageSwitch: 'Language',
  linkType: { feature: 'feature', production: 'production', member: 'member' },
  count: enCount,
  hops: hopsWord,
  checked: (n) => `${enCount(n)} ${n === 1 ? 'connection' : 'connections'} searched`,
  counting: 'connections searched',
  others: (n) => `+${enCount(n)} ${n === 1 ? 'other track' : 'other tracks'}`,
  routeCount: routeCountWith(enCount),
  otherRoutes: (n) => (n === 1 ? 'other route' : 'other routes'),
  otherRoutesList: 'Other routes',
  routesHeading: routesHeadingWith('strongest routes', (n) => `${enCount(n)} ${n === 1 ? 'route' : 'routes'}`),
  hopsColumn: 'hops',
  tracksColumn: 'tracks',
  routeLabel: routeLabelWith((n) => `${enCount(n)} ${n === 1 ? 'track' : 'tracks'}`),
  loadingRoutes: 'Loading routes…',
  loadingTracks: 'Loading tracks…',
  backToRoute: 'Back to route',
  geniusLabel: (title) => `${title} on Genius`,
  memberOf: (group) => `member of ${group}`,
  creditedAs: (name) => `as ${name}`,
  pathAnnouncement: (hops, from, to) => `${hops} ${hopsWord(hops)} from ${from} to ${to}`,
  detail: detailWith(
    'active',
    (n) => `${enCount(n)} ${n === 1 ? 'release' : 'releases'}`,
    (name) => `with ${name} and others`,
  ),
  whichNamesake: (name) => `Which ${name}?`,
  notFound: 'Not found in Discogs',
  twoDifferent: 'Choose two different artists.',
  searchFrom: (name) => `Search from ${name}`,
  legend: 'legend',
  serverError: 'The server did not answer. Please try again.',
  recordLabel: (paused) => (paused ? 'Hop Count, let the record spin' : 'Hop Count, stop the record'),
  home: 'Hop Count, back to the start',
  from: 'from',
  to: 'to',
  artistPlaceholder: 'Artist',
  swap: 'Swap from and to',
  findPath: 'Find path',
  searching: 'Searching…',
  result: 'Result',
  pathList: 'Path',
  noPath: 'No path found',
  otherArtist: 'Choose another artist',
  dataSource: 'Data from Discogs',
  about: 'About Hop Count',
  aboutWhat: 'What it does',
  aboutWhatText:
    'Finds the shortest chain of collaborations between two artists. A collaboration is a feature, a production credit or membership of the same band. Each step shows one track the two made together.',
  aboutHow: 'How it works',
  aboutHowText:
    'The data is a Discogs data dump: about 6.9 million artists and 7 million collaborations, held in memory as one network. The search goes out from both artists at once, one step at a time, until the two sides meet; that mostly takes under a millisecond. Of equally short routes, the one with the most shared tracks is shown. Discogs is edited by its users, so credits can be missing or wrong. Session musicians, writers, mixing and samples do not count.',
  aboutStack: 'Built with',
  builtBy: (name) => `Built by ${name}`,
  sourceOnGitHub: 'Source on GitHub',
}

const NL: Words = {
  name: 'Nederlands',
  languageSwitch: 'Taal',
  linkType: { feature: 'feature', production: 'productie', member: 'bandlid' },
  count: nlCount,
  hops: hopsWord,
  checked: (n) => `${nlCount(n)} ${n === 1 ? 'verbinding' : 'verbindingen'} doorzocht`,
  counting: 'verbindingen doorzocht',
  others: (n) => `+${nlCount(n)} ${n === 1 ? 'ander nummer' : 'andere nummers'}`,
  routeCount: routeCountWith(nlCount),
  otherRoutes: (n) => (n === 1 ? 'andere route' : 'andere routes'),
  otherRoutesList: 'Andere routes',
  routesHeading: routesHeadingWith('sterkste routes', (n) => `${nlCount(n)} ${n === 1 ? 'route' : 'routes'}`),
  hopsColumn: 'hops',
  tracksColumn: 'nummers',
  routeLabel: routeLabelWith((n) => `${nlCount(n)} ${n === 1 ? 'nummer' : 'nummers'}`),
  loadingRoutes: 'Routes laden…',
  loadingTracks: 'Nummers laden…',
  backToRoute: 'Terug naar route',
  geniusLabel: (title) => `${title} op Genius`,
  memberOf: (group) => `lid van ${group}`,
  creditedAs: (name) => `als ${name}`,
  pathAnnouncement: (hops, from, to) => `${hops} ${hopsWord(hops)} van ${from} naar ${to}`,
  detail: detailWith('actief', (n) => `${nlCount(n)} ${n === 1 ? 'release' : 'releases'}`, (name) => `o.a. met ${name}`),
  whichNamesake: (name) => `Welke ${name}?`,
  notFound: 'Niet gevonden in Discogs',
  twoDifferent: 'Kies twee verschillende artiesten.',
  searchFrom: (name) => `Zoek vanaf ${name}`,
  legend: 'legenda',
  serverError: 'De server gaf geen antwoord. Probeer het opnieuw.',
  recordLabel: (paused) => (paused ? 'Hop Count, laat de plaat draaien' : 'Hop Count, zet de plaat stil'),
  home: 'Hop Count, terug naar het begin',
  from: 'van',
  to: 'naar',
  artistPlaceholder: 'Artiest',
  swap: 'Wissel van en naar om',
  findPath: 'Zoek pad',
  searching: 'Zoeken…',
  result: 'Resultaat',
  pathList: 'Pad',
  noPath: 'Geen pad gevonden',
  otherArtist: 'Kies een andere artiest',
  dataSource: 'Data van Discogs',
  about: 'Over Hop Count',
  aboutWhat: 'Wat het doet',
  aboutWhatText:
    'Vindt de kortste keten van samenwerkingen tussen twee artiesten. Een samenwerking is een feature, een productiecredit of lidmaatschap van dezelfde band. Bij elke stap staat één nummer dat de twee samen maakten.',
  aboutHow: 'Hoe het werkt',
  aboutHowText:
    'De data komt uit een datadump van Discogs: zo’n 6,9 miljoen artiesten en 7 miljoen samenwerkingen, als één netwerk in het geheugen. De zoektocht gaat vanaf beide artiesten tegelijk stap voor stap naar buiten, tot de twee kanten elkaar raken; dat duurt meestal minder dan een milliseconde. Van even korte routes staat die met de meeste gedeelde nummers voorop. Discogs wordt door gebruikers bijgehouden, dus credits kunnen ontbreken of fout zijn. Sessiemuzikanten, schrijvers, mixen en samples tellen niet mee.',
  aboutStack: 'Gemaakt met',
  builtBy: (name) => `Gemaakt door ${name}`,
  sourceOnGitHub: 'Broncode op GitHub',
}

export const WORDS: Record<Language, Words> = { en: EN, nl: NL }
