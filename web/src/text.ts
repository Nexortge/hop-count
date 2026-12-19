// The Dutch words of the page, in one place for the language button (ticket 15).
import type { ArtistDetail, LinkType } from './api'

export const LINK_TYPE_WORDS: Record<LinkType, string> = {
  feature: 'feature',
  production: 'productie',
  member: 'bandlid',
}

const count = (n: number) => n.toLocaleString('nl-NL')

export const hopsWord = (hops: number) => (hops === 1 ? 'hop' : 'hops')

/** Such as "8.577 verbindingen doorzocht". */
export const checkedText = (checked: number) =>
  `${count(checked)} ${checked === 1 ? 'verbinding' : 'verbindingen'} doorzocht`

/** Such as "+7 andere nummers". */
export const othersText = (others: number) =>
  `+${count(others)} ${others === 1 ? 'ander nummer' : 'andere nummers'}`

/** What a screen reader says about a path, such as "3 hops van Drake naar Nirvana". */
export const pathAnnouncement = (hops: number, from: string, to: string) =>
  `${hops} ${hopsWord(hops)} van ${from} naar ${to}`

/** Such as "actief 2006–2024 · 340 releases · o.a. met Rihanna". */
export function detailText({ releases, from, to, partner }: ArtistDetail) {
  const parts = []
  if (from !== undefined && to !== undefined) {
    parts.push(from === to ? `actief ${from}` : `actief ${from}–${to}`)
  }
  parts.push(`${count(releases)} ${releases === 1 ? 'release' : 'releases'}`)
  if (partner) parts.push(`o.a. met ${partner}`)
  return parts.join(' · ')
}
