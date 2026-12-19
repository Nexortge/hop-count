// Seam 2: the web page against a fake API with fixed answers.
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import type { Artist, HopCountApi, PathResponse } from './api'
import { App } from './App'
import { detailText } from './text'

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
const NIRVANA_UK: Artist = { id: 7, name: 'Nirvana', detail: { releases: 60, from: 1967, to: 1972 } }
const ARTISTS = [DRAKE, KENDRICK, DOOM, GROHL, NIRVANA, VERA, NIRVANA_UK]

/** A fake server: finds artists by the start of their name, and answers paths from a table. */
function fakeApi(paths: Record<string, PathResponse>): HopCountApi {
  return {
    findArtists: async (query) =>
      ARTISTS.filter((a) => a.name.toLowerCase().startsWith(query.toLowerCase())),
    findPath: async (from, to) => {
      const path = paths[`${from}-${to}`]
      if (!path) throw new Error(`no fake path for ${from}-${to}`)
      return path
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
  visited: [],
  checked: 12413,
}

const NO_PATH: PathResponse = { noPath: true, visited: [], checked: 48960 }

const withPhoto = (a: Artist): Artist => ({ ...a, image: `/api/artists/${a.id}/photo` })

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

async function choose(user: User, field: 'van' | 'naar', who: Artist) {
  const input = screen.getByRole('combobox', { name: field })
  await user.clear(input)
  await user.type(input, who.name)
  // Namesakes share a name: the detail line tells them apart.
  const options = await screen.findAllByRole('option')
  const option = options.find(
    (o) => within(o).queryByText(who.name) && within(o).queryByText(detailText(who.detail)),
  )
  if (!option) throw new Error(`no option for ${who.name}`)
  await user.click(option)
}

async function search(user: User, from: Artist, to: Artist) {
  await choose(user, 'van', from)
  await choose(user, 'naar', to)
  await user.click(screen.getByRole('button', { name: 'Zoek pad' }))
}

describe('the start screen', () => {
  it('shows the name, the search and where the data comes from', () => {
    renderApp(fakeApi({}))
    expect(screen.getByRole('heading', { name: /Hop Count/ })).toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'van' })).toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'naar' })).toBeInTheDocument()
    expect(screen.getByText('Data van Discogs')).toBeInTheDocument()
  })

  it('only searches once both artists are chosen', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    const button = screen.getByRole('button', { name: 'Zoek pad' })
    expect(button).toBeDisabled()
    await choose(user, 'van', DRAKE)
    expect(button).toBeDisabled()
    await choose(user, 'naar', KENDRICK)
    expect(button).toBeEnabled()
  })

  it('shows the detail line of each suggestion', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await user.type(screen.getByRole('combobox', { name: 'van' }), 'Dra')
    const option = await screen.findByRole('option', { name: /^Drake/ })
    expect(option).toHaveTextContent('actief 2000–2024 · 340 releases')
  })

  it('shows where the data comes from only while both fields are empty', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await user.type(screen.getByRole('combobox', { name: 'van' }), 'Dra')
    expect(screen.queryByText('Data van Discogs')).not.toBeInTheDocument()
  })

  it('swaps from and to', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await choose(user, 'van', DRAKE)
    await choose(user, 'naar', KENDRICK)
    await user.click(screen.getByRole('button', { name: 'Wissel van en naar om' }))
    expect(screen.getByRole('combobox', { name: 'van' })).toHaveValue('Kendrick Lamar')
    expect(screen.getByRole('combobox', { name: 'naar' })).toHaveValue('Drake')
  })
})

describe('a path', () => {
  it('is read out to screen readers', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    expect(await screen.findByText('1 hop van Drake naar Kendrick Lamar')).toBeInTheDocument()
  })

  it('shows the number of hops, the artists and the proof track of each hop', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const result = await screen.findByRole('region', { name: 'Resultaat' })
    expect(within(result).getByRole('heading', { name: '1 hop' })).toBeInTheDocument()
    expect(within(result).getByText('214 verbindingen doorzocht')).toBeInTheDocument()
    const chain = within(result).getByRole('list', { name: 'Pad' })
    const rows = within(chain).getAllByRole('listitem')
    expect(rows).toHaveLength(3)
    expect(within(rows[0]).getByText('Drake')).toBeInTheDocument()
    expect(within(rows[2]).getByText('Kendrick Lamar')).toBeInTheDocument()
    const hop = rows[1]
    expect(within(hop).getByText('Poetic Justice')).toBeInTheDocument()
    expect(hop).toHaveTextContent('feature')
    expect(hop).toHaveTextContent('Featuring: Drake')
    expect(hop).toHaveTextContent('Good Kid, M.A.A.d City · 2012')
    expect(hop).toHaveTextContent('+7 andere nummers')
  })

  it('names each kind of connection, the alias and a group without a shared track', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    const result = await screen.findByRole('region', { name: 'Resultaat' })
    expect(within(result).getByRole('heading', { name: '3 hops' })).toBeInTheDocument()
    expect(within(result).getByText('12.413 verbindingen doorzocht')).toBeInTheDocument()
    const [, production, , feature, , member] = within(result).getAllByRole('listitem')
    expect(production).toHaveTextContent('productie')
    expect(production).toHaveTextContent('als Viktor Vaughn')
    expect(production).toHaveTextContent('+1 ander nummer')
    expect(feature).toHaveTextContent('feature')
    expect(feature).not.toHaveTextContent('ander')
    expect(member).toHaveTextContent('bandlid')
    expect(member).toHaveTextContent('lid van Nirvana')
  })

  it('shows the credits under the title, a line per role', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const title = (await screen.findByRole('link', { name: 'Poetic Justice op Genius' })).closest('p')!
    const credits = title.nextElementSibling!
    expect(credits.textContent).toBe('Kendrick Lamar\nFeaturing: Drake')
    expect(credits).toHaveClass('whitespace-pre-line')
  })

  it('shows no empty line when a proof track has no credits', async () => {
    const bare: PathResponse = { ...ONE_HOP, links: [{ ...ONE_HOP.links[0], credits: [] }] }
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': bare }))
    await search(user, DRAKE, KENDRICK)
    const title = (await screen.findByRole('link', { name: 'Poetic Justice op Genius' })).closest('p')!
    expect(title.nextElementSibling).toHaveTextContent(/^Good Kid, M\.A\.A\.d City · 2012$/)
  })

  it('links the title of the proof track to a Genius search for the main artist and the title', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const link = await screen.findByRole('link', { name: 'Poetic Justice op Genius' })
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
    const link = await screen.findByRole('link', { name: `${title} op Genius` })
    const url = new URL(link.getAttribute('href')!)
    expect(url.origin + url.pathname).toBe('https://genius.com/search')
    expect([...url.searchParams.keys()]).toEqual(['q'])
    expect(url.searchParams.get('q')).toBe(`Kendrick Lamar ${title}`)
  })

  it('searches Genius for only the first main artist when there are more', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    const duet = await screen.findByRole('link', { name: 'A Duet op Genius' })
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
    const link = await screen.findByRole('link', { name: 'Poetic Justice op Genius' })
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
    const result = await screen.findByRole('region', { name: 'Resultaat' })
    const album = within(result).getByRole('link', { name: 'Madvillainy op Genius' })
    expect(new URL(album.getAttribute('href')!).searchParams.get('q')).toBe('Madvillain Madvillainy')
    const [, , , , , member] = within(result).getAllByRole('listitem')
    expect(within(member).queryByRole('link')).not.toBeInTheDocument()
  })

  it('still says where the data comes from', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    const result = await screen.findByRole('region', { name: 'Resultaat' })
    expect(within(result).getByText('Data van Discogs')).toBeInTheDocument()
  })
})

describe('no path', () => {
  it('says so, also to screen readers', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH }))
    await search(user, DRAKE, VERA)
    const result = await screen.findByRole('region', { name: 'Resultaat' })
    expect(within(result).getByRole('heading', { name: 'Geen pad gevonden' })).toBeInTheDocument()
    expect(within(result).getByText('Drake')).toBeInTheDocument()
    expect(within(result).getByText('Vera Lindhout')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('Geen pad gevonden')
  })

  it('lets you choose another artist', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH, '1-2': ONE_HOP }))
    await search(user, DRAKE, VERA)
    await user.click(await screen.findByRole('button', { name: 'Kies een andere artiest' }))

    const to = screen.getByRole('combobox', { name: 'naar' })
    expect(to).toHaveValue('')
    expect(to).toHaveFocus()
    expect(screen.queryByText('Geen pad gevonden')).not.toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'van' })).toHaveValue('Drake')

    await choose(user, 'naar', KENDRICK)
    await user.click(screen.getByRole('button', { name: 'Zoek pad' }))
    expect(await screen.findByRole('heading', { name: '1 hop' })).toBeInTheDocument()
  })

  it('keeps the small heading after choosing another artist', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH }))
    await search(user, DRAKE, VERA)
    await user.click(await screen.findByRole('button', { name: 'Kies een andere artiest' }))
    expect(screen.getByRole('button', { name: 'Hop Count, terug naar het begin' })).toBeInTheDocument()
  })
})

describe('the heading', () => {
  it('leads back to the start screen', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP }))
    await search(user, DRAKE, KENDRICK)
    await user.click(await screen.findByRole('button', { name: 'Hop Count, terug naar het begin' }))
    expect(screen.queryByRole('region', { name: 'Resultaat' })).not.toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'van' })).toHaveValue('')
    expect(screen.getByRole('combobox', { name: 'naar' })).toHaveValue('')
    expect(screen.getByText('Data van Discogs')).toBeInTheDocument()
  })
})

describe('choosing an artist', () => {
  it('asks which one is meant when namesakes share the name', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    const to = screen.getByRole('combobox', { name: 'naar' })
    await user.type(to, 'Nirvana')
    expect(await screen.findByText('Welke Nirvana?')).toBeInTheDocument()
    const options = screen.getAllByRole('option')
    expect(options).toHaveLength(2)
    expect(options[0]).toHaveTextContent(detailText(NIRVANA.detail))
    expect(options[1]).toHaveTextContent(detailText(NIRVANA_UK.detail))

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
    expect(screen.queryByText('Welke Nirvana?')).not.toBeInTheDocument()
    await choose(user, 'van', DRAKE)
    expect(screen.getByRole('button', { name: 'Zoek pad' })).toBeEnabled()
  })

  it('says when a name is not in Discogs', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    const from = screen.getByRole('combobox', { name: 'van' })
    await user.type(from, 'Xylo')
    expect(await screen.findByText('Niet gevonden in Discogs')).toBeInTheDocument()
    await user.clear(from)
    expect(screen.queryByText('Niet gevonden in Discogs')).not.toBeInTheDocument()
  })

  it('says nothing about a name of one or two letters while typing', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await user.type(screen.getByRole('combobox', { name: 'van' }), 'Xy')
    await act(() => Promise.resolve())
    expect(screen.queryByText('Niet gevonden in Discogs')).not.toBeInTheDocument()
  })

  it('asks for two different artists', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await choose(user, 'van', DRAKE)
    await choose(user, 'naar', DRAKE)
    expect(screen.getByText('Kies twee verschillende artiesten.')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Zoek pad' })).toBeDisabled()
    await choose(user, 'naar', KENDRICK)
    expect(screen.queryByText('Kies twee verschillende artiesten.')).not.toBeInTheDocument()
  })

  it('works with the keyboard alone: arrows, Enter and Escape', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '4-1': { ...ONE_HOP, artists: [GROHL, DRAKE] } }))
    const from = screen.getByRole('combobox', { name: 'van' })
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

    const to = screen.getByRole('combobox', { name: 'naar' })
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
    const chain = await screen.findByRole('list', { name: 'Pad' })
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
    await screen.findByRole('list', { name: 'Pad' })

    fireEvent.error(picture('/api/artists/1/photo'))

    expect(document.querySelector('img[src="/api/artists/1/photo"]')).not.toBeInTheDocument()
    expect(screen.getByRole('list', { name: 'Pad' })).toHaveTextContent('DR')
  })

  it('show the cover of the proof track over an empty record once it is there', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-2': ONE_HOP_PICTURED }))
    await search(user, DRAKE, KENDRICK)
    await screen.findByRole('list', { name: 'Pad' })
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
    await screen.findByRole('list', { name: 'Pad' })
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
    await screen.findByRole('list', { name: 'Pad' })
    fireEvent.load(picture('/api/artists/1/photo'))
    fireEvent.error(picture('/api/artists/2/photo'))

    await user.click(screen.getByRole('button', { name: 'Zoek vanaf Kendrick Lamar' }))
    await choose(user, 'naar', DRAKE)
    await user.click(screen.getByRole('button', { name: 'Zoek pad' }))
    await screen.findByRole('list', { name: 'Pad' })

    expect(picture('/api/artists/2/photo')).not.toHaveClass('picture-shown')
    expect(picture('/api/artists/1/photo')).not.toHaveClass('picture-shown')
  })
})

describe('clicking an artist in the path', () => {
  it('makes that artist the from-artist and asks for a new to-artist', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS, '2-1': { ...ONE_HOP, artists: [KENDRICK, DRAKE] } }))
    await search(user, DOOM, NIRVANA)
    await user.click(await screen.findByRole('button', { name: 'Zoek vanaf Kendrick Lamar' }))
    expect(screen.getByRole('combobox', { name: 'van' })).toHaveValue('Kendrick Lamar')
    const to = screen.getByRole('combobox', { name: 'naar' })
    expect(to).toHaveValue('')
    expect(to).toHaveFocus()
    expect(screen.queryByRole('region', { name: 'Resultaat' })).not.toBeInTheDocument()

    await choose(user, 'naar', DRAKE)
    await user.click(screen.getByRole('button', { name: 'Zoek pad' }))
    expect(await screen.findByRole('heading', { name: '1 hop' })).toBeInTheDocument()
  })

  it('does the same for the to-artist', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    await user.click(await screen.findByRole('button', { name: 'Zoek vanaf Nirvana' }))
    expect(screen.getByRole('combobox', { name: 'van' })).toHaveValue('Nirvana')
    expect(screen.getByRole('combobox', { name: 'naar' })).toHaveValue('')
  })

  it('does not offer the from-artist, the search already starts there', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    await screen.findByRole('heading', { name: '3 hops' })
    expect(screen.queryByRole('button', { name: 'Zoek vanaf MF DOOM' })).not.toBeInTheDocument()
  })
})

describe('the legend', () => {
  it('opens on hover and stays open once clicked', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '3-5': THREE_HOPS }))
    await search(user, DOOM, NIRVANA)
    const legend = await screen.findByRole('button', { name: /legenda/ })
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
    const legend = await screen.findByRole('button', { name: /legenda/ })
    expect(legend).toHaveTextContent('feature')
    expect(legend).not.toHaveTextContent('productie')
    expect(legend).not.toHaveTextContent('bandlid')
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
    expect(scan).toHaveTextContent('verbindingen doorzocht')
    expect(within(scan).getByText('Drake')).toBeInTheDocument()
    expect(within(scan).getByText('Kendrick Lamar')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('Zoeken…')

    act(() => answer({ ...ONE_HOP, visited: ['Pharrell Williams', 'Nile Rodgers'], checked: 8577 }))
    expect(await within(scan).findByText(/Pharrell Williams|Nile Rodgers/)).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: '1 hop' }, { timeout: 2000 })).toBeInTheDocument()
    expect(screen.getByText('8.577 verbindingen doorzocht')).toBeInTheDocument()
    expect(screen.queryByTestId('search-animation')).not.toBeInTheDocument()
  })
})

describe('the record', () => {
  const record = () => screen.getByRole('button', { name: /^Hop Count, (zet|laat)/ })

  it('stands large on the start screen, next to the name', () => {
    renderApp(fakeApi({}))
    expect(record()).toHaveAccessibleName('Hop Count, zet de plaat stil')
    expect(record()).not.toHaveTextContent(/\d|\?/)
  })

  it('stops and spins again when clicked', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({}))
    await user.click(record())
    expect(record()).toHaveAccessibleName('Hop Count, laat de plaat draaien')
    await user.click(record())
    expect(record()).toHaveAccessibleName('Hop Count, zet de plaat stil')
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
    await screen.findByRole('heading', { name: 'Geen pad gevonden' })
    expect(record()).toHaveTextContent('?')
  })

  it('goes away while there is no path to stand next to, and comes back on the start screen', async () => {
    const user = userEvent.setup()
    renderApp(fakeApi({ '1-6': NO_PATH }))
    await search(user, DRAKE, VERA)
    await user.click(await screen.findByRole('button', { name: 'Kies een andere artiest' }))
    expect(screen.queryByRole('button', { name: /^Hop Count, (zet|laat)/ })).not.toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Hop Count, terug naar het begin' }))
    expect(record()).toBeInTheDocument()
  })
})
