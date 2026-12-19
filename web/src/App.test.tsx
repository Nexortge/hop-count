// Seam 2: the web page against a fake API with fixed answers.
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import type { Artist, HopCountApi, PathResponse } from './api'
import { App } from './App'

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
const ARTISTS = [DRAKE, KENDRICK, DOOM, GROHL, NIRVANA, VERA]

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
      credit: 'Featuring',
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
    { type: 'production', title: 'Some Beat', credit: 'Producer', album: 'Mixtape', year: 2004, others: 1, as: 'Viktor Vaughn' },
    { type: 'feature', title: 'A Duet', credit: 'Featuring', album: 'An Album', year: 2013, others: 0 },
    { type: 'member', title: 'Nirvana', credit: 'Member', others: 0 },
  ],
  visited: [],
  checked: 12413,
}

const NO_PATH: PathResponse = { noPath: true, visited: [], checked: 48960 }

async function choose(user: ReturnType<typeof userEvent.setup>, field: 'van' | 'naar', who: Artist) {
  const input = screen.getByRole('combobox', { name: field })
  await user.clear(input)
  await user.type(input, who.name)
  await user.click(await screen.findByRole('option', { name: new RegExp(`^${who.name}`) }))
}

async function search(user: ReturnType<typeof userEvent.setup>, from: Artist, to: Artist) {
  await choose(user, 'van', from)
  await choose(user, 'naar', to)
  await user.click(screen.getByRole('button', { name: 'Zoek pad' }))
}

describe('the start screen', () => {
  it('shows the name, the search and where the data comes from', () => {
    render(<App api={fakeApi({})} />)
    expect(screen.getByRole('heading', { name: /Hop Count/ })).toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'van' })).toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'naar' })).toBeInTheDocument()
    expect(screen.getByText('Data van Discogs')).toBeInTheDocument()
  })

  it('only searches once both artists are chosen', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({})} />)
    const button = screen.getByRole('button', { name: 'Zoek pad' })
    expect(button).toBeDisabled()
    await choose(user, 'van', DRAKE)
    expect(button).toBeDisabled()
    await choose(user, 'naar', KENDRICK)
    expect(button).toBeEnabled()
  })

  it('shows the detail line of each suggestion', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({})} />)
    await user.type(screen.getByRole('combobox', { name: 'van' }), 'Dra')
    const option = await screen.findByRole('option', { name: /^Drake/ })
    expect(option).toHaveTextContent('actief 2000–2024 · 340 releases')
  })

  it('shows where the data comes from only while both fields are empty', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({})} />)
    await user.type(screen.getByRole('combobox', { name: 'van' }), 'Dra')
    expect(screen.queryByText('Data van Discogs')).not.toBeInTheDocument()
  })

  it('swaps from and to', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({})} />)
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
    render(<App api={fakeApi({ '1-2': ONE_HOP })} />)
    await search(user, DRAKE, KENDRICK)
    expect(await screen.findByText('1 hop van Drake naar Kendrick Lamar')).toBeInTheDocument()
  })

  it('shows the number of hops, the artists and the proof track of each hop', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({ '1-2': ONE_HOP })} />)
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
    expect(hop).toHaveTextContent('Featuring')
    expect(hop).toHaveTextContent('Good Kid, M.A.A.d City · 2012')
    expect(hop).toHaveTextContent('+7 andere nummers')
  })

  it('names each kind of connection, the alias and a group without a shared track', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({ '3-5': THREE_HOPS })} />)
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

  it('still says where the data comes from', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({ '1-2': ONE_HOP })} />)
    await search(user, DRAKE, KENDRICK)
    const result = await screen.findByRole('region', { name: 'Resultaat' })
    expect(within(result).getByText('Data van Discogs')).toBeInTheDocument()
  })
})

describe('no path', () => {
  it('says so, also to screen readers', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({ '1-6': NO_PATH })} />)
    await search(user, DRAKE, VERA)
    const result = await screen.findByRole('region', { name: 'Resultaat' })
    expect(within(result).getByRole('heading', { name: 'Geen pad gevonden' })).toBeInTheDocument()
    expect(within(result).getByText('Drake')).toBeInTheDocument()
    expect(within(result).getByText('Vera Lindhout')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('Geen pad gevonden')
  })

  it('lets you choose another artist', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({ '1-6': NO_PATH, '1-2': ONE_HOP })} />)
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
    render(<App api={fakeApi({ '1-6': NO_PATH })} />)
    await search(user, DRAKE, VERA)
    await user.click(await screen.findByRole('button', { name: 'Kies een andere artiest' }))
    expect(screen.getByRole('button', { name: 'Hop Count, terug naar het begin' })).toBeInTheDocument()
  })
})

describe('the heading', () => {
  it('leads back to the start screen', async () => {
    const user = userEvent.setup()
    render(<App api={fakeApi({ '1-2': ONE_HOP })} />)
    await search(user, DRAKE, KENDRICK)
    await user.click(await screen.findByRole('button', { name: 'Hop Count, terug naar het begin' }))
    expect(screen.queryByRole('region', { name: 'Resultaat' })).not.toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'van' })).toHaveValue('')
    expect(screen.getByRole('combobox', { name: 'naar' })).toHaveValue('')
    expect(screen.getByText('Data van Discogs')).toBeInTheDocument()
  })
})
