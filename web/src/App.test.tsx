// Seam 2: the web page against a fake API with fixed answers.
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import type { Artist, HopCountApi, LinkType, PathResponse, ProvenRoute, Route } from './api'
import { App } from './App'
import { WORDS, type Words } from './text'

const artist = (id: number, name: string, releases = 100): Artist => ({
  id,
  name,
  detail: { releases, from: 2000, to: 2024 },
})

const DRAKE = artist(1, 'Drake', 340)
const KENDRICK = artist(2, 'Kendrick Lamar', 210)
const DOOM = artist(3, 'MF DOOM')
const GROHL = artist(4, 'Dave Grohl')
const NIRVANA = artist(5, 'Nirvana')
const VERA = artist(6, 'Vera Lindhout', 1)
/** The other Nirvana: a namesake. */
const NIRVANA_UK: Artist = {
  id: 7,
  name: 'Nirvana',
  detail: { releases: 60, from: 1967, to: 1972, partner: 'Patrick Campbell-Lyons' },
}
const ARTISTS = [DRAKE, KENDRICK, DOOM, GROHL, NIRVANA, VERA, NIRVANA_UK]

/**
 * A fake server: finds artists by the start of their name, and answers paths,
 * routes and opened routes (by their artist ids, such as "3,1,4,5") from a table.
 */
function fakeApi(
  paths: Record<string, PathResponse>,
  routes: Record<string, Route[]> = {},
  opened: Record<string, ProvenRoute | Promise<ProvenRoute>> = {},
): HopCountApi {
  return {
    findArtists: async (query) =>
      ARTISTS.filter((a) => a.name.toLowerCase().startsWith(query.toLowerCase())),
    findPath: async (from, to) => {
      const path = paths[`${from}-${to}`]
      if (!path) throw new Error(`no fake path for ${from}-${to}`)
      return path
    },
    findRoutes: async (from, to) => {
      const found = routes[`${from}-${to}`]
      if (!found) throw new Error(`no fake routes for ${from}-${to}`)
      return found
    },
    openRoute: async (artists) => {
      const route = opened[artists.join()]
      if (!route) throw new Error(`no fake route ${artists.join()}`)
      return route
    },
  }
}

const ONE_HOP: PathResponse = {
  artists: [DRAKE, KENDRICK],
  links: [
    {
      type: 'feature',
      title: 'Poetic Justice',
      credits: [{ names: ['Kendrick Lamar'] }, { role: 'Featuring', names: ['Drake'] }],
      album: 'Good Kid, M.A.A.d City',
      year: 2012,
      others: 7,
    },
  ],
  otherRoutes: 0,
  visited: [],
  checked: 214,
}

const THREE_HOPS: PathResponse = {
  artists: [DOOM, KENDRICK, GROHL, NIRVANA],
  links: [
    { type: 'production', title: 'Some Beat', credits: [{ names: ['Viktor Vaughn'] }, { role: 'Produced by', names: ['Kendrick Lamar'] }], album: 'Mixtape', year: 2004, others: 1, as: 'Viktor Vaughn' },
    { type: 'feature', title: 'A Duet', credits: [{ names: ['Kendrick Lamar', 'Dave Grohl'] }], album: 'An Album', year: 2013, others: 0 },
    { type: 'member', title: 'Nirvana', credits: [], others: 0 },
  ],
  otherRoutes: 2481,
  visited: [],
  checked: 12413,
}

const NO_PATH: PathResponse = { noPath: true, visited: [], checked: 48960 }

/** A route of the list: its artists and its strength, with every hop of the kind given. */
const route = (artists: Artist[], strength: number, type: LinkType = 'feature'): Route => ({
  artists: artists.map(({ id, name }) => ({ id, name })),
  types: artists.slice(1).map(() => type),
  strength,
})

/** The strongest routes from MF DOOM to Nirvana: the path of THREE_HOPS first. */
const THREE_HOP_ROUTES: Route[] = [
  { ...route(THREE_HOPS.artists, 4), types: ['production', 'feature', 'member'] },
  route([DOOM, DRAKE, GROHL, NIRVANA], 3),
  route([DOOM, VERA, NIRVANA_UK, NIRVANA], 2, 'production'),
]

const withPhoto = (a: Artist): Artist => ({ ...a, image: `/api/artists/${a.id}/photo` })

/** The second of THREE_HOP_ROUTES, opened: with the proof track of each hop. */
const SECOND_ROUTE: ProvenRoute = {
  artists: [DOOM, DRAKE, GROHL, NIRVANA].map(withPhoto),
  links: [
    { type: 'feature', title: 'Doom Verse', credits: [{ names: ['MF DOOM'] }, { role: 'Featuring', names: ['Drake'] }], album: 'Tape', year: 2009, others: 2 },
    { type: 'feature', title: 'Drake Duet', credits: [{ names: ['Drake', 'Dave Grohl'] }], album: 'Duets', year: 2015, others: 0 },
    { type: 'member', title: 'Nirvana', credits: [], others: 0 },
  ],
}

/** One hop, with a photo of each artist and the cover of the proof track. */
const ONE_HOP_PICTURED: PathResponse = {
  ...ONE_HOP,
  artists: [withPhoto(DRAKE), withPhoto(KENDRICK)],
  links: [{ ...ONE_HOP.links[0], cover: '/api/covers/masters/489469' }],
}

/** The picture with this URL on the page. */
function picture(src: string) {
  const image = document.querySelector<HTMLImageElement>(`img[src="${src}"]`)
  if (!image) throw new Error(`no picture ${src}`)
  return image
}

/** The page, with no search animation unless a test asks for one. */
function renderApp(api: HopCountApi, searchTime = 0) {
  return render(<App api={api} searchTime={searchTime} />)
}

type User = ReturnType<typeof userEvent.setup>

/** Chooses an artist in the field with this label, such as "from"; in another language, give its words. */
async function choose(user: User, field: string, who: Artist, words: Words = WORDS.en) {
  const input = screen.getByRole('combobox', { name: field })
  await user.clear(input)
  await user.type(input, who.name)
  // Namesakes share a name: the detail line tells them apart.
  const options = await screen.findAllByRole('option')
  const option = options.find(
    (o) => within(o).queryByText(who.name) && within(o).queryByText(words.detail(who.detail)),
  )
  if (!option) throw new Error(`no option for ${who.name}`)
  await user.click(option)
}

async function search(user: User, from: Artist, to: Artist, words: Words = WORDS.en) {
  await choose(user, words.from, from, words)
  await choose(user, words.to, to, words)
  await user.click(screen.getByRole('button', { name: words.findPath }))
}

describe('the start screen', () => {
  it('shows the name, the search and where the data comes from', () => {
    renderApp(fakeApi({}))
    expect(screen.getByRole('heading', { name: /Hop Count/ })).toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'from' })).toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'to' })).toBeInTheDocument()
    expect(screen.getByText('Data from Discogs')).toBeInTheDocument()
  })

  it('only searches once both artists are chosen', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    const button = screen.getByRole('button', { name: 'Find path' })
    expect(button).toBeDisabled()
    await choose(user, 'from', DRAKE)
    expect(button).toBeDisabled()
    await choose(user, 'to', KENDRICK)
    expect(button).toBeEnabled()
  })

  it('shows the detail line of each suggestion', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await user.type(screen.getByRole('combobox', { name: 'from' }), 'Dra')
    const option = await screen.findByRole('option', { name: /^Drake/ })
    expect(option).toHaveTextContent('active 2000–2024 · 340 releases')
  })

  it('tells what Hop Count is, how it works, what it is built with and who built it', () => {
    renderApp(fakeApi({}))
    const about = screen.getByRole('region', { name: 'About Hop Count' })
    for (const heading of ['What it does', 'How it works', 'Built with']) {
      expect(within(about).getByRole('heading', { name: heading })).toBeInTheDocument()
    }
    expect(within(about).getByText('Rust')).toBeInTheDocument()
    expect(within(about).getByText('Built by Nexortge')).toBeInTheDocument()
    expect(within(about).getByRole('link', { name: 'Source on GitHub' })).toHaveAttribute(
      'href',
      'https://github.com/Nexortge/hop-count',
    )
    expect(within(about).getByText('Data from Discogs')).toBeInTheDocument()
  })

  it('keeps the about section while typing, and leaves it behind with the first search', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await user.type(screen.getByRole('combobox', { name: 'from' }), 'Dra')
    expect(screen.getByRole('region', { name: 'About Hop Count' })).toBeInTheDocument()
    await user.clear(screen.getByRole('combobox', { name: 'from' }))
    await search(user, DRAKE, KENDRICK)
    expect(screen.queryByRole('region', { name: 'About Hop Count' })).not.toBeInTheDocument()
  })

  it('swaps from and to', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await choose(user, 'from', DRAKE)
    await choose(user, 'to', KENDRICK)
    await user.click(screen.getByRole('button', { name: 'Swap from and to' }))
    expect(screen.getByRole('combobox', { name: 'from' })).toHaveValue('Kendrick Lamar')
    expect(screen.getByRole('combobox', { name: 'to' })).toHaveValue('Drake')
  })
})

describe('a path', () => {
  it('is read out to screen readers', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    expect(await screen.findByText('1 hop from Drake to Kendrick Lamar')).toBeInTheDocument()
  })

  it('shows the number of hops, the artists and the proof track of each hop', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const result = await screen.findByRole('region', { name: 'Result' })
    expect(within(result).getByRole('heading', { name: '1 hop' })).toBeInTheDocument()
    expect(within(result).getByText('214 connections searched')).toBeInTheDocument()
    const chain = within(result).getByRole('list', { name: 'Path' })
    const rows = within(chain).getAllByRole('listitem')
    expect(rows).toHaveLength(3)
    expect(within(rows[0]).getByText('Drake')).toBeInTheDocument()
    expect(within(rows[2]).getByText('Kendrick Lamar')).toBeInTheDocument()
    const hop = rows[1]
    expect(within(hop).getByText('Poetic Justice')).toBeInTheDocument()
    expect(hop).toHaveTextContent('feature')
    expect(hop).toHaveTextContent('Featuring: Drake')
    expect(hop).toHaveTextContent('Good Kid, M.A.A.d City · 2012')
    expect(hop).toHaveTextContent('+7 other tracks')
  })

  it('says how many other equally short routes there are', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    const result = await screen.findByRole('region', { name: 'Result' })
    expect(within(result).getByText('+2,481 other routes')).toBeInTheDocument()
  })

  it('says "other route" for one, and "1M+" from a million on', async () => {
    const user = userEvent.setup()
    renderApp(
      fakeApi({
        '1-2': { ...ONE_HOP, otherRoutes: 1 },
        '3-5': { ...THREE_HOPS, otherRoutes: 1_000_000 },
      }),
    )
    await search(user, DRAKE, KENDRICK)
    expect(await screen.findByText('+1 other route')).toBeInTheDocument()
    await search(user, DOOM, NIRVANA)
    expect(await screen.findByText('1M+ other routes')).toBeInTheDocument()
  })

  it('counts the other routes up to their number when the page may move', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }), 1)
    await search(user, DOOM, NIRVANA)
    const line = await screen.findByText(/other routes$/)
    expect(line).not.toHaveTextContent('+2,481 other routes')
    expect(await screen.findByText('+2,481 other routes', {}, { timeout: 2000 })).toBe(line)
  })

  it('says nothing about other routes when the path is the only one', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const result = await screen.findByRole('region', { name: 'Result' })
    expect(result).not.toHaveTextContent(/other route/)
  })

  it('names each kind of connection, the alias and a group without a shared track', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    const result = await screen.findByRole('region', { name: 'Result' })
    expect(within(result).getByRole('heading', { name: '3 hops' })).toBeInTheDocument()
    expect(within(result).getByText('12,413 connections searched')).toBeInTheDocument()
    const [, production, , feature, , member] = within(result).getAllByRole('listitem')
    expect(production).toHaveTextContent('production')
    expect(production).toHaveTextContent('as Viktor Vaughn')
    expect(production).toHaveTextContent('+1 other track')
    expect(feature).toHaveTextContent('feature')
    expect(feature).not.toHaveTextContent('other')
    expect(member).toHaveTextContent('member')
    expect(member).toHaveTextContent('member of Nirvana')
  })

  it('shows the credits under the title, a line per role', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const title = (await screen.findByRole('link', { name: 'Poetic Justice on Genius' })).closest('p')!
    const credits = title.nextElementSibling!
    expect(credits.textContent).toBe('Kendrick Lamar\nFeaturing: Drake')
    expect(credits).toHaveClass('whitespace-pre-line')
  })

  it('shows no empty line when a proof track has no credits', async () => {
    const bare: PathResponse = { ...ONE_HOP, links: [{ ...ONE_HOP.links[0], credits: [] }] }
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': bare }))
    await search(user, DRAKE, KENDRICK)
    const title = (await screen.findByRole('link', { name: 'Poetic Justice on Genius' })).closest('p')!
    expect(title.nextElementSibling).toHaveTextContent(/^Good Kid, M\.A\.A\.d City · 2012$/)
  })

  it('links the title of the proof track to a Genius search for the main artist and the title', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const link = await screen.findByRole('link', { name: 'Poetic Justice on Genius' })
    expect(link).toHaveTextContent('Poetic Justice')
    expect(link).toHaveAttribute('href', 'https://genius.com/search?q=Kendrick%20Lamar%20Poetic%20Justice')
    expect(link).toHaveAttribute('target', '_blank')
    expect(link.getAttribute('rel')).toContain('noopener')
  })

  it('keeps the Genius search whole with &, accents, quotes and other odd characters', async () => {
    const title = `Ça & "Ève" – l'été #1? 50% / +`
    const odd: PathResponse = {
      ...ONE_HOP,
      links: [{ ...ONE_HOP.links[0], title }],
    }
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': odd }))
    await search(user, DRAKE, KENDRICK)
    const link = await screen.findByRole('link', { name: `${title} on Genius` })
    const url = new URL(link.getAttribute('href')!)
    expect(url.origin + url.pathname).toBe('https://genius.com/search')
    expect([...url.searchParams.keys()]).toEqual(['q'])
    expect(url.searchParams.get('q')).toBe(`Kendrick Lamar ${title}`)
  })

  it('searches Genius for only the first main artist when there are more', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    const duet = await screen.findByRole('link', { name: 'A Duet on Genius' })
    expect(new URL(duet.getAttribute('href')!).searchParams.get('q')).toBe('Kendrick Lamar A Duet')
  })

  it('searches Genius for the title alone when no main artist is credited', async () => {
    const noMain: PathResponse = {
      ...ONE_HOP,
      links: [{ ...ONE_HOP.links[0], credits: [{ role: 'Featuring', names: ['Drake'] }] }],
    }
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': noMain }))
    await search(user, DRAKE, KENDRICK)
    const link = await screen.findByRole('link', { name: 'Poetic Justice on Genius' })
    expect(new URL(link.getAttribute('href')!).searchParams.get('q')).toBe('Poetic Justice')
  })

  it('links an album as proof to a Genius search for the album, but not a group without a shared track', async () => {
    const albumProof: PathResponse = {
      ...THREE_HOPS,
      links: [
        {
          type: 'production',
          title: 'Madvillainy',
          credits: [{ names: ['Madvillain'] }, { role: 'Produced by', names: ['Madlib'] }],
          others: 0,
        },
        ...THREE_HOPS.links.slice(1),
      ],
    }
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': albumProof }))
    await search(user, DOOM, NIRVANA)
    const result = await screen.findByRole('region', { name: 'Result' })
    const album = within(result).getByRole('link', { name: 'Madvillainy on Genius' })
    expect(new URL(album.getAttribute('href')!).searchParams.get('q')).toBe('Madvillain Madvillainy')
    const [, , , , , member] = within(result).getAllByRole('listitem')
    expect(within(member).queryByRole('link')).not.toBeInTheDocument()
  })

  it('still says where the data comes from', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const result = await screen.findByRole('region', { name: 'Result' })
    expect(within(result).getByText('Data from Discogs')).toBeInTheDocument()
  })
})

describe('no path', () => {
  it('says so, also to screen readers', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH }))
    await search(user, DRAKE, VERA)
    const result = await screen.findByRole('region', { name: 'Result' })
    expect(within(result).getByRole('heading', { name: 'No path found' })).toBeInTheDocument()
    expect(within(result).getByText('Drake')).toBeInTheDocument()
    expect(within(result).getByText('Vera Lindhout')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('No path found')
  })

  it('lets you choose another artist', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH, '1-2': ONE_HOP }))
    await search(user, DRAKE, VERA)
    await user.click(await screen.findByRole('button', { name: 'Choose another artist' }))

    const to = screen.getByRole('combobox', { name: 'to' })
    expect(to).toHaveValue('')
    expect(to).toHaveFocus()
    expect(screen.queryByText('No path found')).not.toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'from' })).toHaveValue('Drake')

    await choose(user, 'to', KENDRICK)
    await user.click(screen.getByRole('button', { name: 'Find path' }))
    expect(await screen.findByRole('heading', { name: '1 hop' })).toBeInTheDocument()
  })

  it('keeps the small heading after choosing another artist', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH }))
    await search(user, DRAKE, VERA)
    await user.click(await screen.findByRole('button', { name: 'Choose another artist' }))
    expect(screen.getByRole('button', { name: 'Hop Count, back to the start' })).toBeInTheDocument()
  })
})

describe('the heading', () => {
  it('leads back to the start screen', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    await user.click(await screen.findByRole('button', { name: 'Hop Count, back to the start' }))
    expect(screen.queryByRole('region', { name: 'Result' })).not.toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'from' })).toHaveValue('')
    expect(screen.getByRole('combobox', { name: 'to' })).toHaveValue('')
    expect(screen.getByText('Data from Discogs')).toBeInTheDocument()
  })
})

describe('choosing an artist', () => {
  it('asks which one is meant when namesakes share the name', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    const to = screen.getByRole('combobox', { name: 'to' })
    await user.type(to, 'Nirvana')
    expect(await screen.findByText('Which Nirvana?')).toBeInTheDocument()
    const options = screen.getAllByRole('option')
    expect(options).toHaveLength(2)
    expect(options[0]).toHaveTextContent(WORDS.en.detail(NIRVANA.detail))
    expect(options[1]).toHaveTextContent(WORDS.en.detail(NIRVANA_UK.detail))

    // The choice stays open, also when the field loses focus.
    await user.tab()
    expect(screen.getAllByRole('option')).toHaveLength(2)

    // Escape closes it all the same; an arrow key opens it again.
    await user.click(to)
    await user.keyboard('{Escape}')
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
    await user.keyboard('{ArrowDown}')
    expect(screen.getAllByRole('option')).toHaveLength(2)

    await user.click(screen.getAllByRole('option')[1])
    expect(to).toHaveValue('Nirvana')
    expect(screen.queryByText('Which Nirvana?')).not.toBeInTheDocument()
    await choose(user, 'from', DRAKE)
    expect(screen.getByRole('button', { name: 'Find path' })).toBeEnabled()
  })

  it('says when a name is not in Discogs', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    const from = screen.getByRole('combobox', { name: 'from' })
    await user.type(from, 'Xylo')
    expect(await screen.findByText('Not found in Discogs')).toBeInTheDocument()
    await user.clear(from)
    expect(screen.queryByText('Not found in Discogs')).not.toBeInTheDocument()
  })

  it('says nothing about a name of one or two letters while typing', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await user.type(screen.getByRole('combobox', { name: 'from' }), 'Xy')
    await act(() => Promise.resolve())
    expect(screen.queryByText('Not found in Discogs')).not.toBeInTheDocument()
  })

  it('asks for two different artists', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await choose(user, 'from', DRAKE)
    await choose(user, 'to', DRAKE)
    expect(screen.getByText('Choose two different artists.')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Find path' })).toBeDisabled()
    await choose(user, 'to', KENDRICK)
    expect(screen.queryByText('Choose two different artists.')).not.toBeInTheDocument()
  })

  it('works with the keyboard alone: arrows, Enter and Escape', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '4-1': { ...ONE_HOP, artists: [GROHL, DRAKE] } }))
    const from = screen.getByRole('combobox', { name: 'from' })
    await user.type(from, 'D')
    expect(await screen.findAllByRole('option')).toHaveLength(2)
    expect(screen.getByRole('option', { selected: true })).toHaveTextContent('Drake')

    await user.keyboard('{ArrowDown}')
    expect(screen.getByRole('option', { selected: true })).toHaveTextContent('Dave Grohl')
    await user.keyboard('{ArrowDown}')
    expect(screen.getByRole('option', { selected: true })).toHaveTextContent('Drake')
    await user.keyboard('{ArrowUp}')
    expect(screen.getByRole('option', { selected: true })).toHaveTextContent('Dave Grohl')

    await user.keyboard('{Escape}')
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
    // Reopened, the list still points at the same artist.
    await user.keyboard('{ArrowDown}')
    expect(screen.getByRole('option', { selected: true })).toHaveTextContent('Dave Grohl')
    await user.keyboard('{Enter}')
    expect(from).toHaveValue('Dave Grohl')

    const to = screen.getByRole('combobox', { name: 'to' })
    await user.click(to)
    await user.keyboard('Dra')
    await screen.findByRole('option', { selected: true })
    await user.keyboard('{Enter}')
    expect(to).toHaveValue('Drake')

    // With both chosen, Enter searches.
    await user.keyboard('{Enter}')
    expect(await screen.findByRole('heading', { name: '1 hop' })).toBeInTheDocument()
  })
})

describe('photos and covers', () => {
  it('show the initials first and fade the photo in once it is there', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP_PICTURED }))
    await search(user, DRAKE, KENDRICK)
    const chain = await screen.findByRole('list', { name: 'Path' })
    expect(chain).toHaveTextContent('DR')
    expect(chain).toHaveTextContent('KL')
    const photo = picture('/api/artists/1/photo')
    expect(photo).not.toHaveClass('picture-shown')

    fireEvent.load(photo)

    expect(photo).toHaveClass('picture-shown')
    expect(picture('/api/artists/2/photo')).not.toHaveClass('picture-shown')
  })

  it('keep the initials when there is no photo', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP_PICTURED }))
    await search(user, DRAKE, KENDRICK)
    await screen.findByRole('list', { name: 'Path' })

    fireEvent.error(picture('/api/artists/1/photo'))

    expect(document.querySelector('img[src="/api/artists/1/photo"]')).not.toBeInTheDocument()
    expect(screen.getByRole('list', { name: 'Path' })).toHaveTextContent('DR')
  })

  it('show the cover of the proof track over an empty record once it is there', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP_PICTURED }))
    await search(user, DRAKE, KENDRICK)
    await screen.findByRole('list', { name: 'Path' })
    const cover = picture('/api/covers/masters/489469')
    expect(cover.closest('.album-cover')).toHaveClass('cover-empty')
    expect(cover).not.toHaveClass('picture-shown')

    fireEvent.load(cover)

    expect(cover).toHaveClass('picture-shown')
  })

  it('show an empty record when the cover can not be had', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP_PICTURED }))
    await search(user, DRAKE, KENDRICK)
    await screen.findByRole('list', { name: 'Path' })
    const cover = picture('/api/covers/masters/489469')
    const sleeve = cover.closest('.album-cover')

    fireEvent.error(cover)

    expect(document.querySelector('img[src="/api/covers/masters/489469"]')).not.toBeInTheDocument()
    expect(sleeve).toHaveClass('cover-empty')
  })

  it('start from the initials again for a new path', async () => {
    const user = userEvent.setup()
    const back: PathResponse = { ...ONE_HOP_PICTURED, artists: [withPhoto(KENDRICK), withPhoto(DRAKE)] }
    renderApp(fakeApi({ '1-2': ONE_HOP_PICTURED, '2-1': back }))
    await search(user, DRAKE, KENDRICK)
    await screen.findByRole('list', { name: 'Path' })
    fireEvent.load(picture('/api/artists/1/photo'))
    fireEvent.error(picture('/api/artists/2/photo'))

    await user.click(screen.getByRole('button', { name: 'Search from Kendrick Lamar' }))
    await choose(user, 'to', DRAKE)
    await user.click(screen.getByRole('button', { name: 'Find path' }))
    await screen.findByRole('list', { name: 'Path' })

    expect(picture('/api/artists/2/photo')).not.toHaveClass('picture-shown')
    expect(picture('/api/artists/1/photo')).not.toHaveClass('picture-shown')
  })
})

describe('clicking an artist in the path', () => {
  it('makes that artist the from-artist and asks for a new to-artist', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS, '2-1': { ...ONE_HOP, artists: [KENDRICK, DRAKE] } }))
    await search(user, DOOM, NIRVANA)
    await user.click(await screen.findByRole('button', { name: 'Search from Kendrick Lamar' }))
    expect(screen.getByRole('combobox', { name: 'from' })).toHaveValue('Kendrick Lamar')
    const to = screen.getByRole('combobox', { name: 'to' })
    expect(to).toHaveValue('')
    expect(to).toHaveFocus()
    expect(screen.queryByRole('region', { name: 'Result' })).not.toBeInTheDocument()

    await choose(user, 'to', DRAKE)
    await user.click(screen.getByRole('button', { name: 'Find path' }))
    expect(await screen.findByRole('heading', { name: '1 hop' })).toBeInTheDocument()
  })

  it('does the same for the to-artist', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    await user.click(await screen.findByRole('button', { name: 'Search from Nirvana' }))
    expect(screen.getByRole('combobox', { name: 'from' })).toHaveValue('Nirvana')
    expect(screen.getByRole('combobox', { name: 'to' })).toHaveValue('')
  })

  it('does not offer the from-artist, the search already starts there', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    await screen.findByRole('heading', { name: '3 hops' })
    expect(screen.queryByRole('button', { name: 'Search from MF DOOM' })).not.toBeInTheDocument()
  })
})

describe('the legend', () => {
  it('opens on hover and stays open once clicked', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    const legend = await screen.findByRole('button', { name: /legend/ })
    expect(legend).toHaveAttribute('aria-expanded', 'false')

    await user.hover(legend)
    expect(legend).toHaveAttribute('aria-expanded', 'true')
    await user.unhover(legend)
    expect(legend).toHaveAttribute('aria-expanded', 'false')

    await user.click(legend)
    await user.unhover(legend)
    expect(legend).toHaveAttribute('aria-expanded', 'true')
    await user.click(legend)
    await user.unhover(legend)
    expect(legend).toHaveAttribute('aria-expanded', 'false')
  })

  it('names only the kinds of connection in the path', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const legend = await screen.findByRole('button', { name: /legend/ })
    expect(legend).toHaveTextContent('feature')
    expect(legend).not.toHaveTextContent('production')
    expect(legend).not.toHaveTextContent('member')
  })
})

describe('the search animation', () => {
  it('counts the connections and shows artists the search looked at', async () => {
    const user = userEvent.setup()
    let answer: (path: PathResponse) => void = () => {}
    const api: HopCountApi = {
      ...fakeApi({}),
      findPath: () => new Promise((resolve) => (answer = resolve)),
    }
    renderApp(api, 400)
    await search(user, DRAKE, KENDRICK)

    const scan = await screen.findByTestId('search-animation')
    expect(scan).toHaveTextContent('connections searched')
    expect(within(scan).getByText('Drake')).toBeInTheDocument()
    expect(within(scan).getByText('Kendrick Lamar')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('Searching…')

    act(() => answer({ ...ONE_HOP, visited: ['Pharrell Williams', 'Nile Rodgers'], checked: 8577 }))
    expect(await within(scan).findByText(/Pharrell Williams|Nile Rodgers/)).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: '1 hop' }, { timeout: 2000 })).toBeInTheDocument()
    expect(screen.getByText('8,577 connections searched')).toBeInTheDocument()
    expect(screen.queryByTestId('search-animation')).not.toBeInTheDocument()
  })
})

describe('the record', () => {
  const record = () => screen.getByRole('button', { name: /^Hop Count, (stop|let)/ })

  it('stands large on the start screen, next to the name', () => {
    renderApp(fakeApi({}))
    expect(record()).toHaveAccessibleName('Hop Count, stop the record')
    expect(record()).not.toHaveTextContent(/\d|\?/)
  })

  it('stops and spins again when clicked', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await user.click(record())
    expect(record()).toHaveAccessibleName('Hop Count, let the record spin')
    await user.click(record())
    expect(record()).toHaveAccessibleName('Hop Count, stop the record')
  })

  it('carries the number of hops on its label next to the path', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    await screen.findByRole('heading', { name: '3 hops' })
    expect(record()).toHaveTextContent('3')
  })

  it('carries a question mark when there is no path', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH }))
    await search(user, DRAKE, VERA)
    await screen.findByRole('heading', { name: 'No path found' })
    expect(record()).toHaveTextContent('?')
  })

  it('goes away while there is no path to stand next to, and comes back on the start screen', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH }))
    await search(user, DRAKE, VERA)
    await user.click(await screen.findByRole('button', { name: 'Choose another artist' }))
    expect(screen.queryByRole('button', { name: /^Hop Count, (stop|let)/ })).not.toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Hop Count, back to the start' }))
    expect(record()).toBeInTheDocument()
  })
})

describe('the strongest routes', () => {
  /** Searches the path from MF DOOM to Nirvana, and opens the list of routes. */
  async function openRoutes(user: User, routes = THREE_HOP_ROUTES, path: PathResponse = THREE_HOPS) {
    renderApp(fakeApi({ '3-5': path }, { '3-5': routes }))
    await search(user, DOOM, NIRVANA)
    await user.click(await screen.findByRole('button', { name: /other routes$/ }))
    return screen.findByRole('table', { name: 'Other routes' })
  }

  /** The rows of the list, without the row of column headers. */
  const routeRows = (table: HTMLElement) => within(table).getAllByRole('row').slice(1)

  it('open from the number of other routes, each with its chain, hops and tracks', async () => {
    const user = userEvent.setup()
    const table = await openRoutes(user)
    expect(within(table).getByText('50 strongest routes')).toBeInTheDocument()
    expect(within(table).getByRole('columnheader', { name: 'hops' })).toBeInTheDocument()
    expect(within(table).getByRole('columnheader', { name: 'tracks' })).toBeInTheDocument()
    const rows = routeRows(table)
    expect(rows).toHaveLength(3)
    expect(rows[1]).toHaveAccessibleName('MF DOOM, Drake, Dave Grohl, Nirvana: 3 hops, 3 tracks')
    const cells = within(rows[1]).getAllByRole('cell').map((cell) => cell.textContent)
    expect(cells).toEqual(['MD', 'Drake', 'Dave Grohl', 'NI', '3', '3'])
    // The list takes the place of the path.
    expect(screen.queryByRole('list', { name: 'Path' })).not.toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('Other routes')
  })

  it('mark the route shown, and dim an artist in the same place as there', async () => {
    const user = userEvent.setup()
    const rows = routeRows(await openRoutes(user))
    expect(rows[0]).toHaveAttribute('aria-current', 'true')
    expect(rows[1]).not.toHaveAttribute('aria-current')
    expect(within(rows[1]).getByText('Dave Grohl')).toHaveClass('text-ink-muted')
    expect(within(rows[1]).getByText('Drake')).not.toHaveClass('text-ink-muted')
    expect(within(rows[0]).getByText('Dave Grohl')).not.toHaveClass('text-ink-muted')
  })

  it('say how many routes there are when there are no more than the list shows', async () => {
    const user = userEvent.setup()
    const table = await openRoutes(user, THREE_HOP_ROUTES, { ...THREE_HOPS, otherRoutes: 2 })
    expect(within(table).getByText('3 routes')).toBeInTheDocument()
  })

  it('go back to the path with the button, and with Escape', async () => {
    const user = userEvent.setup()
    await openRoutes(user)
    await user.click(screen.getByRole('button', { name: 'Back to route' }))
    expect(screen.queryByRole('table')).not.toBeInTheDocument()
    expect(screen.getByRole('list', { name: 'Path' })).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: '+2,481 other routes' }))
    expect(await screen.findByRole('table', { name: 'Other routes' })).toBeInTheDocument()
    await user.keyboard('{Escape}')
    expect(screen.queryByRole('table')).not.toBeInTheDocument()
    expect(screen.getByRole('list', { name: 'Path' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '+2,481 other routes' })).toHaveAttribute('aria-expanded', 'false')
  })

  it('say so when the server does not answer', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    await user.click(await screen.findByRole('button', { name: '+2,481 other routes' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('The server did not answer.')
  })
})

describe('an opened route', () => {
  /** The ids of the second of THREE_HOP_ROUTES, as the server is asked for it. */
  const SECOND = '3,1,4,5'

  /**
   * Searches the path from MF DOOM to Nirvana and opens the list of routes.
   * The server knows the second route (`null`: it does not answer), and keeps
   * track of the routes it is asked to open.
   */
  async function openList(user: User, proven: ProvenRoute | Promise<ProvenRoute> | null = SECOND_ROUTE) {
    const opened: string[] = []
    const api = fakeApi({ '3-5': THREE_HOPS }, { '3-5': THREE_HOP_ROUTES }, proven ? { [SECOND]: proven } : {})
    renderApp({
      ...api,
      openRoute: (artists) => {
        opened.push(artists.join())
        return api.openRoute(artists)
      },
    })
    await search(user, DOOM, NIRVANA)
    await openListAgain(user)
    return opened
  }

  /** Opens the list again from a route, and gives its rows. */
  async function openListAgain(user: User) {
    await user.click(await screen.findByRole('button', { name: '+2,481 other routes' }))
    await screen.findByRole('table', { name: 'Other routes' })
    return listRows()
  }

  /** The rows of the open list, without the row of column headers. */
  const listRows = () => within(screen.getByRole('table', { name: 'Other routes' })).getAllByRole('row').slice(1)

  /** The titles of the proof tracks on the page. */
  const titles = () => screen.queryAllByRole('link', { name: /on Genius$/ }).map((link) => link.textContent)

  it('shows the route with the proof track of each hop, like the path', async () => {
    const user = userEvent.setup()
    await openList(user)
    await user.click(listRows()[1])

    expect(screen.queryByRole('table')).not.toBeInTheDocument()
    const path = await screen.findByRole('list', { name: 'Path' })
    expect(await within(path).findByText('Doom Verse')).toBeInTheDocument()
    expect(titles()).toEqual(['Doom Verse', 'Drake Duet'])
    expect(within(path).getByText('member of Nirvana')).toBeInTheDocument()
    expect(within(path).getByText('Featuring: Drake', { exact: false })).toBeInTheDocument()
    expect(within(path).getByText('Drake')).toBeInTheDocument()
    expect(picture('/api/artists/1/photo')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('3 hops from MF DOOM to Nirvana')
    // The way back to the list is where the focus goes.
    expect(screen.getByRole('button', { name: '+2,481 other routes' })).toHaveFocus()
  })

  it('opens with the keyboard too', async () => {
    const user = userEvent.setup()
    await openList(user)
    listRows()[1].focus()
    await user.keyboard('{Enter}')
    expect(await screen.findByText('Doom Verse')).toBeInTheDocument()
  })

  it('shows the names and kinds of connection while the proof tracks are on their way', async () => {
    const user = userEvent.setup()
    let answer: (route: ProvenRoute) => void = () => {}
    await openList(user, new Promise<ProvenRoute>((resolve) => (answer = resolve)))
    await user.click(listRows()[1])

    const path = screen.getByRole('list', { name: 'Path' })
    expect(path.closest('[aria-busy="true"]')).not.toBeNull()
    expect(within(path).getByText('Drake')).toBeInTheDocument()
    expect(within(path).getAllByText('feature')).toHaveLength(3)
    expect(titles()).toEqual([])
    expect(screen.getByRole('status')).toHaveTextContent('Loading tracks…')

    await act(async () => answer(SECOND_ROUTE))
    expect(titles()).toEqual(['Doom Verse', 'Drake Duet'])
    expect(path.closest('[aria-busy="true"]')).toBeNull()
  })

  it('asks for the proof tracks only of the route opened, and only once', async () => {
    const user = userEvent.setup()
    const opened = await openList(user)
    expect(opened).toEqual([])

    await user.click(listRows()[1])
    await screen.findByText('Doom Verse')
    await user.click((await openListAgain(user))[1])
    await screen.findByText('Doom Verse')
    // The first route is the path, whose proof tracks are already there.
    await user.click((await openListAgain(user))[0])
    expect(await screen.findByText('Some Beat')).toBeInTheDocument()
    expect(opened).toEqual([SECOND])
  })

  it('goes back to the list, with the route opened marked, and to the path through the first route', async () => {
    const user = userEvent.setup()
    await openList(user)
    await user.click(listRows()[1])
    await screen.findByText('Doom Verse')

    const rows = await openListAgain(user)
    expect(rows[1]).toHaveAttribute('aria-current', 'true')
    expect(rows[0]).not.toHaveAttribute('aria-current')
    // Compared to the route opened now: Dave Grohl is in the same place.
    expect(within(rows[0]).getByText('Dave Grohl')).toHaveClass('text-ink-muted')
    expect(within(rows[0]).getByText('Kendrick Lamar')).not.toHaveClass('text-ink-muted')

    await user.click(rows[0])
    expect(await screen.findByText('Some Beat')).toBeInTheDocument()
    expect(titles()).toEqual(['Some Beat', 'A Duet'])
  })

  it('says so when the server does not answer', async () => {
    const user = userEvent.setup()
    await openList(user, null)
    await user.click(listRows()[1])
    expect(await screen.findByRole('alert')).toHaveTextContent('The server did not answer.')
  })
})

describe('the language switch', () => {
  /** The words of a text, in lower case. */
  const words = (text: string) => text.toLowerCase().match(/\p{L}+/gu) ?? []

  /** Every string in the fixtures: names, titles, albums and credits, as Discogs has them. */
  function dataWords(value: unknown): string[] {
    if (typeof value === 'string') return words(value)
    if (Array.isArray(value)) return value.flatMap(dataWords)
    if (value && typeof value === 'object') return Object.values(value).flatMap(dataWords)
    return []
  }
  const DATA = new Set(dataWords([ARTISTS, ONE_HOP, THREE_HOPS]))

  /** Words that are the same in Dutch and English, and names: of the tools Hop Count is built with, and of its maker. */
  const SHARED = new Set([
    ...['hop', 'hops', 'count', 'data', 'discogs', 'genius', 'feature', 'in', 'release', 'releases', 'route', 'routes', 'server', 'nl', 'en'],
    ...['of', 'is', 'band', 'credits', 'samples'],
    ...['rust', 'axum', 'sqlite', 'react', 'typescript', 'tailwind', 'css', 'vite', 'webgl', 'nexortge', 'github'],
  ])

  /**
   * What the page says itself, in words: its text and its labels for screen
   * readers, without the data (also the initials of the names in the
   * portraits) and without what is marked as another language (the name of a
   * language in the switch).
   */
  function ownWords() {
    const texts: string[] = []
    const visit = (element: Element) => {
      const lang = element.getAttribute('lang')
      if (lang && lang !== document.documentElement.lang) return
      if (element.classList.contains('portrait')) return
      for (const name of ['aria-label', 'placeholder', 'title', 'alt']) {
        const value = element.getAttribute(name)
        if (value) texts.push(value)
      }
      for (const node of element.childNodes) {
        if (node.nodeType === Node.TEXT_NODE) texts.push(node.textContent ?? '')
        else if (node instanceof Element) visit(node)
      }
    }
    visit(document.body)
    return new Set(words(texts.join(' ')).filter((word) => !DATA.has(word) && !SHARED.has(word)))
  }

  /** Switches the page from Dutch to English, and checks no word of the Dutch page is left. */
  async function expectNoDutchAfterSwitch(user: User) {
    expect(document.documentElement.lang).toBe('nl')
    const dutch = ownWords()
    expect(dutch.size).toBeGreaterThan(0)
    await user.click(screen.getByRole('button', { name: 'EN' }))
    expect(document.documentElement.lang).toBe('en')
    expect([...ownWords()].filter((word) => dutch.has(word))).toEqual([])
  }

  /** The page in Dutch, as chosen before. */
  async function renderDutch(api: HopCountApi, searchTime = 0) {
    const user = userEvent.setup()
    renderApp(api, searchTime)
    await user.click(screen.getByRole('button', { name: 'NL' }))
    return user
  }

  const NL = WORDS.nl

  it('is in English until another language is chosen', () => {
    renderApp(fakeApi({}))
    expect(document.documentElement.lang).toBe('en')
    expect(screen.getByRole('button', { name: 'EN' })).toHaveAttribute('aria-pressed', 'true')
    expect(screen.getByRole('button', { name: 'NL' })).toHaveAttribute('aria-pressed', 'false')
    expect(screen.getByRole('button', { name: 'Find path' })).toBeInTheDocument()
  })

  it('names each language in that language', () => {
    renderApp(fakeApi({}))
    expect(screen.getByRole('button', { name: 'NL' })).toHaveAttribute('lang', 'nl')
    expect(screen.getByRole('button', { name: 'NL' })).toHaveAttribute('title', 'Nederlands')
    expect(screen.getByRole('button', { name: 'EN' })).toHaveAttribute('lang', 'en')
    expect(screen.getByRole('button', { name: 'EN' })).toHaveAttribute('title', 'English')
  })

  it('switches to Dutch, also the page language, and keeps the choice after a reload', async () => {
    const user = await renderDutch(fakeApi({}))
    expect(document.documentElement.lang).toBe('nl')
    expect(screen.getByRole('button', { name: 'NL' })).toHaveAttribute('aria-pressed', 'true')
    expect(screen.getByRole('button', { name: 'Zoek pad' })).toBeInTheDocument()
    expect(screen.getByRole('group', { name: 'Taal' })).toBeInTheDocument()

    cleanup()
    renderApp(fakeApi({}))
    expect(screen.getByRole('combobox', { name: 'van' })).toBeInTheDocument()
    expect(document.documentElement.lang).toBe('nl')

    await user.click(screen.getByRole('button', { name: 'EN' }))
    cleanup()
    renderApp(fakeApi({}))
    expect(screen.getByRole('combobox', { name: 'from' })).toBeInTheDocument()
  })

  it('leaves no Dutch on the start screen: the fields, the notes and the suggestions', async () => {
    const user = await renderDutch(fakeApi({}))
    await user.type(screen.getByRole('combobox', { name: 'van' }), 'Xylo')
    await screen.findByText(NL.notFound)
    await user.type(screen.getByRole('combobox', { name: 'naar' }), 'Nirvana')
    await screen.findByText(NL.whichNamesake('Nirvana'))
    expect(screen.getAllByRole('option')[1]).toHaveTextContent('o.a. met Patrick Campbell-Lyons')
    await user.click(screen.getByRole('button', { name: NL.recordLabel(false) }))
    await expectNoDutchAfterSwitch(user)
    expect(screen.getByText('Not found in Discogs')).toBeInTheDocument()
    expect(screen.getByText('Which Nirvana?')).toBeInTheDocument()
    expect(screen.getAllByRole('option')[1]).toHaveTextContent(
      'active 1967–1972 · 60 releases · with Patrick Campbell-Lyons and others',
    )
  })

  it('leaves no Dutch in the request for two different artists', async () => {
    const user = await renderDutch(fakeApi({}))
    await choose(user, NL.from, DRAKE, NL)
    await choose(user, NL.to, DRAKE, NL)
    expect(screen.getByText(NL.twoDifferent)).toBeInTheDocument()
    await expectNoDutchAfterSwitch(user)
    expect(screen.getByText('Choose two different artists.')).toBeInTheDocument()
  })

  it('leaves no Dutch on a path, also not for screen readers', async () => {
    const user = await renderDutch(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA, NL)
    await screen.findByText(NL.pathAnnouncement(3, 'MF DOOM', 'Nirvana'))
    expect(screen.getByText('12.413 verbindingen doorzocht')).toBeInTheDocument()
    expect(screen.getByText('+2.481 andere routes')).toBeInTheDocument()
    await expectNoDutchAfterSwitch(user)
    expect(screen.getByRole('status')).toHaveTextContent('3 hops from MF DOOM to Nirvana')
    expect(screen.getByText('12,413 connections searched')).toBeInTheDocument()
    expect(screen.getByText('+2,481 other routes')).toBeInTheDocument()
  })

  it('leaves no Dutch in the list of routes', async () => {
    const user = await renderDutch(fakeApi({ '3-5': THREE_HOPS }, { '3-5': THREE_HOP_ROUTES }))
    await search(user, DOOM, NIRVANA, NL)
    await user.click(await screen.findByRole('button', { name: '+2.481 andere routes' }))
    const table = await screen.findByRole('table', { name: 'Andere routes' })
    expect(within(table).getByText('50 sterkste routes')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Terug naar route' })).toBeInTheDocument()
    await expectNoDutchAfterSwitch(user)
    expect(screen.getByRole('table', { name: 'Other routes' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Back to route' })).toBeInTheDocument()
  })

  it('leaves no Dutch when there is no path', async () => {
    const user = await renderDutch(fakeApi({ '1-6': NO_PATH }))
    await search(user, DRAKE, VERA, NL)
    await screen.findByRole('heading', { name: NL.noPath })
    await expectNoDutchAfterSwitch(user)
    expect(screen.getByRole('status')).toHaveTextContent('No path found')
  })

  it('leaves no Dutch while searching, nor in the message when the server does not answer', async () => {
    let fail: () => void = () => {}
    const api: HopCountApi = {
      ...fakeApi({}),
      findPath: () => new Promise((_, reject) => (fail = () => reject(new Error('down')))),
    }
    const user = await renderDutch(api, 400)
    await search(user, DRAKE, KENDRICK, NL)
    await screen.findByTestId('search-animation')
    await expectNoDutchAfterSwitch(user)
    expect(screen.getByRole('status')).toHaveTextContent('Searching…')

    await user.click(screen.getByRole('button', { name: 'NL' }))
    act(() => fail())
    await screen.findByRole('alert')
    await expectNoDutchAfterSwitch(user)
    expect(screen.getByRole('alert')).toHaveTextContent('The server did not answer.')
  })
})
