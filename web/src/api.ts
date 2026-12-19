// The Hop Count server API. The shapes follow the API contract in the spec.

export type Artist = {
  id: number
  name: string
  detail: string
}

export type LinkType = 'feature' | 'production' | 'member'

export type Link = {
  type: LinkType
  title: string
  credit: string
  album?: string
  year?: number
  others: number
}

export type PathResult = {
  artists: Artist[]
  links: Link[]
  visited: string[]
}

export type PathResponse = PathResult | { noPath: true }

export async function findArtists(query: string): Promise<Artist[]> {
  return getJson(`/api/artists?q=${encodeURIComponent(query)}`)
}

export async function findPath(from: number, to: number): Promise<PathResponse> {
  return getJson(`/api/path?from=${from}&to=${to}`)
}

async function getJson<T>(url: string): Promise<T> {
  const response = await fetch(url)
  if (!response.ok) {
    throw new Error(`${url} returned ${response.status}`)
  }
  return response.json()
}
