import type { ReactNode } from 'react'
import { useWords } from '../language'

/**
 * The place of the record next to the result, with room for what goes next
 * to it. The record itself is not in it: the one record of the page flies
 * here from the start screen (see `RecordLayer` in App). Its size is --record.
 */
export function RecordSpot({ children }: { children?: ReactNode }) {
  return (
    <div data-record-spot className="relative flex h-(--record) items-center pl-[calc(var(--record)*1.06)]">
      {children}
    </div>
  )
}

/** The core of the result: the number of hops on the record, and how much the search looked at. */
export function HopTotal({ hops, checked }: { hops: number; checked: number }) {
  const words = useWords()
  return (
    <RecordSpot>
      <h2 className="type-relation-lg text-[calc(var(--record)*0.233)] leading-none">
        <span className="sr-only">{hops}</span> {words.hops(hops)}
      </h2>
      <p className="type-meta absolute top-[calc(var(--record)*0.66)] right-0 left-[calc(var(--record)*1.06)] text-ink-muted tabular-nums">
        {words.checked(checked)}
      </p>
    </RecordSpot>
  )
}
