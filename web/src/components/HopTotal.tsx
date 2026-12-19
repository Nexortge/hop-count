import type { ReactNode } from 'react'
import { checkedText, hopsWord } from '../text'
import { RecordLogo } from './RecordLogo'

/**
 * The record next to the result, with a sign on its label (none while searching). Its size is
 * --record: a fifth of the screen, at most 240px.
 */
export function ResultRecord({ sign, children }: { sign?: string; children?: ReactNode }) {
  return (
    <div className="relative flex h-(--record) items-center pl-[calc(var(--record)*1.06)] [--record:min(240px,19vw)] max-[860px]:[--record:176px]">
      <div className="absolute top-0 left-[calc(var(--record)*-0.035)] size-(--record)">
        <RecordLogo sign={sign} />
      </div>
      {children}
    </div>
  )
}

/** The core of the result: the number of hops on the record, and how much the search looked at. */
export function HopTotal({ hops, checked }: { hops: number; checked: number }) {
  return (
    <ResultRecord sign={String(hops)}>
      <h2 className="type-relation-lg text-[calc(var(--record)*0.233)] leading-none">
        <span className="sr-only">{hops}</span> {hopsWord(hops)}
      </h2>
      <p className="type-meta absolute top-[calc(var(--record)*0.66)] right-0 left-[calc(var(--record)*1.06)] text-ink-muted tabular-nums">
        {checkedText(checked)}
      </p>
    </ResultRecord>
  )
}
