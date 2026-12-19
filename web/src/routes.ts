import { useCallback, useRef, useState } from 'react'
import type { HopCountApi, ProvenRoute, Route } from './api'

/** Something asked of the server: on its way, there, or the server gave no answer. */
export type Loadable<T> = 'loading' | T | 'failed'

/**
 * The strongest routes of the result shown, and which of them is shown. The
 * list is asked for the first time it opens, and the proof tracks of a route
 * the first time that route opens; both are kept until `reset`, for the next
 * result.
 */
export function useRoutes(api: HopCountApi) {
  const [listOpen, setListOpen] = useState(false)
  const [list, setList] = useState<Loadable<Route[]> | null>(null)
  /** The place in the list of the route shown; the first is the path. */
  const [shown, setShown] = useState(0)
  /** The routes opened so far, with their proof tracks, by their place in the list. */
  const [opened, setOpened] = useState<ReadonlyMap<number, Loadable<ProvenRoute>>>(new Map())
  /** Tells the answers for one result from those for the next. */
  const generation = useRef(0)

  /** Asks the server, and puts its answer (or its failure) with `put`, unless a next result came first. */
  function load<T>(ask: () => Promise<T>, put: (value: Loadable<T>) => void) {
    const mine = generation.current
    const putMine = (value: Loadable<T>) => {
      if (mine === generation.current) put(value)
    }
    putMine('loading')
    ask().then(putMine, () => putMine('failed'))
  }

  function reset() {
    generation.current++
    setListOpen(false)
    setList(null)
    setShown(0)
    setOpened(new Map())
  }

  /** Opens or closes the list of the routes between these two artists. */
  function toggleList(from: number, to: number) {
    setListOpen(!listOpen)
    if (listOpen || (list && list !== 'failed')) return
    load(() => api.findRoutes(from, to), setList)
  }

  /** Closes the list and shows the route at this place in it. */
  function open(place: number) {
    setListOpen(false)
    setShown(place)
    if (place === 0 || !Array.isArray(list)) return
    const known = opened.get(place)
    if (known && known !== 'failed') return
    load(
      () => api.openRoute(list[place].artists.map((artist) => artist.id)),
      (value) => setOpened((now) => new Map(now).set(place, value)),
    )
  }

  return {
    listOpen,
    list,
    shown,
    /** The route shown, if it is not the path: as listed, and with its proof tracks. */
    opened: shown > 0 && Array.isArray(list) ? { listed: list[shown], proven: opened.get(shown) ?? 'loading' } : null,
    toggleList,
    closeList: useCallback(() => setListOpen(false), []),
    open,
    reset,
  }
}

export type Routes = ReturnType<typeof useRoutes>
