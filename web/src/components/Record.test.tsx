// Seam 2: the spinning record, with its WebGL drawing replaced by a fake.
import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Record } from './Record'
import { startRecord, type RecordRenderer, type RecordView } from './record-gl'

vi.mock('./record-gl', () => ({ startRecord: vi.fn() }))

/** A fake 3D record that remembers what it was asked to show, and can lose WebGL. */
function fakeRenderer() {
  const shown: RecordView[] = []
  let lose = () => {}
  const renderer: RecordRenderer = { show: (view) => shown.push(view), stop: vi.fn() }
  vi.mocked(startRecord).mockImplementation((_canvas, onLost) => {
    lose = onLost
    return renderer
  })
  return { last: () => shown[shown.length - 1], lose: () => act(() => lose()) }
}

/** Replaces IntersectionObserver; `scroll` moves the record in or out of view. */
function fakeView() {
  let report: (inView: boolean) => void = () => {}
  class Observer {
    constructor(callback: IntersectionObserverCallback) {
      report = (inView) =>
        callback([{ isIntersecting: inView } as IntersectionObserverEntry], this as unknown as IntersectionObserver)
    }
    observe() {}
    disconnect() {}
  }
  vi.stubGlobal('IntersectionObserver', Observer)
  return { scroll: (inView: boolean) => act(() => report(inView)) }
}

function reduceMotion() {
  vi.stubGlobal('matchMedia', (query: string) => ({
    matches: query === '(prefers-reduced-motion: reduce)',
    addEventListener() {},
    removeEventListener() {},
  }))
}

/** The flat record, which shows while there is no 3D one. */
const flat = () => screen.getByTestId('flat-record')

beforeEach(() => vi.mocked(startRecord).mockReset())
afterEach(() => vi.unstubAllGlobals())

describe('the record', () => {
  it('is the flat record when the browser has no WebGL', () => {
    vi.mocked(startRecord).mockReturnValue(null)
    render(<Record sign="3" />)
    expect(flat()).toBeVisible()
    expect(flat()).toHaveTextContent('3')
  })

  it('is drawn in 3D when it can be, with the sign on the label', () => {
    const gl = fakeRenderer()
    render(<Record sign="3" />)
    expect(flat()).not.toBeVisible()
    expect(gl.last()).toMatchObject({ sign: '3', spinning: true, following: true, hidden: false })
  })

  it('turns back into the flat record when WebGL is lost', () => {
    const gl = fakeRenderer()
    render(<Record sign="3" />)
    gl.lose()
    expect(flat()).toBeVisible()
  })

  it('stops and spins again when clicked', async () => {
    const user = userEvent.setup()
    const gl = fakeRenderer()
    render(<Record />)
    await user.click(screen.getByRole('button', { name: 'Hop Count, zet de plaat stil' }))
    expect(gl.last().spinning).toBe(false)
    await user.click(screen.getByRole('button', { name: 'Hop Count, laat de plaat draaien' }))
    expect(gl.last().spinning).toBe(true)
  })

  it('does not spin with a question mark: there is no path', () => {
    const gl = fakeRenderer()
    render(<Record sign="?" />)
    expect(gl.last().spinning).toBe(false)
  })

  it('stands still and does not follow the mouse with "reduce motion"', () => {
    reduceMotion()
    const gl = fakeRenderer()
    render(<Record />)
    expect(gl.last()).toMatchObject({ spinning: false, following: false })
  })

  it('stops drawing when it is out of view', () => {
    const view = fakeView()
    const gl = fakeRenderer()
    render(<Record />)
    view.scroll(false)
    expect(gl.last().hidden).toBe(true)
    view.scroll(true)
    expect(gl.last().hidden).toBe(false)
  })

  it('stops drawing when it is put away', () => {
    const gl = fakeRenderer()
    render(<Record away />)
    expect(gl.last().hidden).toBe(true)
  })

  it('stops for good when it leaves the page', () => {
    fakeRenderer()
    const { unmount } = render(<Record />)
    const renderer = vi.mocked(startRecord).mock.results[0].value as RecordRenderer
    unmount()
    expect(renderer.stop).toHaveBeenCalled()
  })
})
