// The Hop Count server API. The shapes follow the API contract in the spec.

export type Artist = {
  id: number
  name: string
  detail: ArtistDetail
  /** The URL of their photo; only the artists of a path have one. */
  image?: string
}

/** What tells namesakes apart, such as "active 2006–2024 · 340 releases · with Rihanna and others". */
export type ArtistDetail = {
  /** Number of releases the artist is credited on. */
  releases: number
  /** The first and last year of those releases; absent if none has a year. */
  from?: number
  to?: number
  /** The artist they made the most tracks with. */
  partner?: string
}

export type LinkType = 'feature' | 'production' | 'member'

/** A hop with its proof track: `links[i]` lies between `artists[i]` and `artists[i + 1]`. */
export type Link = {
  type: LinkType
  /** The track; the album for a producer of a whole album; the group for a member who made no track with it. */
  title: string
  /** The credits under the title, a line per role, such as "Featuring: Drake"; none for a group. */
  credits: CreditLine[]
  /** The album the track is on; absent if the proof is not a track. */
  album?: string
  year?: number
  /** Number of other tracks the two made together. */
  others: number
  /** The alias one of the two was credited under, such as "Viktor Vaughn". */
  as?: string
  /** The URL of the cover of the album or single with the proof track. */
  cover?: string
}

/**
 * One line of credits: a role and the artists credited with it, by the names
 * printed on the record. The main artists come first, without a role.
 */
export type CreditLine = {
  role?: string
  names: string[]
}

/** What the search looked at on the way, for the search animation. */
export type SearchTrace = {
  /** The names of a handful of artists the search looked at. */
  visited: string[]
  /** Number of connections the search looked at. */
  checked: number
}

/** A route with the proof track of each hop, such as the path. */
export type ProvenRoute = {
  artists: Artist[]
  /** `links[i]` lies between `artists[i]` and `artists[i + 1]`. */
  links: Link[]
}

export type PathResult = SearchTrace & ProvenRoute & {
  /** Number of other routes as short as the path; `ROUTE_LIMIT` stands for a million or more. */
  otherRoutes: number
}

/** The most other routes the server counts: the same as `ROUTE_LIMIT` in the network core (crates/graph). */
export const ROUTE_LIMIT = 1_000_000

export type PathResponse = PathResult | (SearchTrace & { noPath: true })

/** One of the strongest routes, for the list behind "+N other routes"; without proof tracks. */
export type Route = {
  artists: Pick<Artist, 'id' | 'name'>[]
  /** The kind of each hop: `types[i]` lies between `artists[i]` and `artists[i + 1]`. */
  types: LinkType[]
  /** The number of tracks made together along the route. */
  strength: number
}

/** The most routes the server lists: the same as `STRONGEST_ROUTES` in the network core (crates/graph). */
export const STRONGEST_ROUTES = 50

/** What the web page asks the server. Tests hand the page a fake one. */
export type HopCountApi = {
  findArtists(query: string): Promise<Artist[]>
  findPath(from: number, to: number): Promise<PathResponse>
  /** The strongest routes as short as the path, the path first; none if there is no path. */
  findRoutes(from: number, to: number): Promise<Route[]>
  /** A route of that list, by the ids of its artists, with the proof track of each hop. */
  openRoute(artists: number[]): Promise<ProvenRoute>
}

/** The real server, over HTTP. */
export const httpApi: HopCountApi = {
  findArtists: (query) => getJson(`/api/artists?q=${encodeURIComponent(query)}`),
  findPath: (from, to) => getJson(`/api/path?from=${from}&to=${to}`),
  findRoutes: async (from, to) =>
    (await getJson<{ routes: Route[] }>(`/api/routes?from=${from}&to=${to}`)).routes,
  openRoute: (artists) => getJson(`/api/route?artists=${artists.join()}`),
}

async function getJson<T>(url: string): Promise<T> {
  const response = await fetch(url)
  if (!response.ok) {
    throw new Error(`${url} returned ${response.status}`)
  }
  return response.json()
}
