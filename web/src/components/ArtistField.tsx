import { useId, useState, type KeyboardEvent, type Ref } from 'react'
import type { Artist } from '../api'
import { useWords } from '../language'
import { Portrait } from './Portrait'

export type ArtistFieldProps = {
  /** "from" or "to". */
  label: string
  value: string
  /** Suggestions for what was typed, the best first. */
  options: Artist[]
  onChange: (text: string) => void
  onSelect: (artist: Artist) => void
  /** A message under the field, such as "Not found in Discogs". */
  note?: string
  /** Keep the list open, also without focus, until Escape: for the choice between namesakes. */
  keepOpen?: boolean
  inputRef?: Ref<HTMLInputElement>
  className?: string
}

/**
 * A field to type an artist in, with a list of suggestions under it: a
 * combobox. Arrow keys move through the list, Enter picks, Escape closes.
 */
export function ArtistField(props: ArtistFieldProps) {
  const { label, value, options, onChange, onSelect, note, keepOpen, inputRef, className } = props
  const id = useId()
  const words = useWords()
  const [open, setOpen] = useState(false)
  /** Escape closes the list, also one that is kept open; typing opens it again. */
  const [closed, setClosed] = useState(false)
  const [active, setActive] = useState(0)
  const shown = ((keepOpen && !closed) || open) && options.length > 0
  const current = Math.min(active, options.length - 1)

  function pick(artist: Artist) {
    setOpen(false)
    onSelect(artist)
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      if (!options.length) return
      event.preventDefault()
      setOpen(true)
      setClosed(false)
      if (shown) setActive((current + (event.key === 'ArrowDown' ? 1 : options.length - 1)) % options.length)
    } else if (event.key === 'Enter' && shown) {
      event.preventDefault()
      pick(options[current])
    } else if (event.key === 'Escape') {
      setOpen(false)
      setClosed(true)
    }
  }

  return (
    <div className={`relative min-w-0 ${className ?? ''}`}>
      <div className="flex items-baseline gap-3 border-b border-border pb-2 focus-within:border-ink focus-within:shadow-[0_1px_0_var(--color-ink)] hover:border-ink hover:shadow-[0_1px_0_var(--color-ink)]">
        <label htmlFor={id} className="type-relation min-w-[2.1em] flex-none text-ink-muted">
          {label}
        </label>
        <input
          id={id}
          ref={inputRef}
          role="combobox"
          autoComplete="off"
          spellCheck={false}
          value={value}
          placeholder={words.artistPlaceholder}
          aria-expanded={shown}
          aria-controls={`${id}-list`}
          aria-autocomplete="list"
          aria-activedescendant={shown ? `${id}-${current}` : undefined}
          aria-describedby={note ? `${id}-note` : undefined}
          onChange={(event) => {
            setOpen(true)
            setClosed(false)
            setActive(0)
            onChange(event.target.value)
          }}
          onKeyDown={onKeyDown}
          onBlur={() => setOpen(false)}
          className="type-name-md w-full min-w-0 flex-1 border-0 bg-transparent p-0 text-ellipsis text-ink placeholder:text-ink-muted focus-visible:outline-none @max-[480px]:text-[20px] @max-[480px]:leading-7"
        />
      </div>
      {note && (
        <p id={`${id}-note`} role="status" className="type-meta pt-2">
          {note}
        </p>
      )}
      {shown && (
        <ul
          id={`${id}-list`}
          role="listbox"
          aria-label={label}
          className="absolute top-full right-0 left-0 z-10 mt-2 rounded-panel bg-surface-raised p-2 shadow-menu"
        >
          {options.map((artist, i) => (
            <li
              key={artist.id}
              id={`${id}-${i}`}
              role="option"
              aria-selected={i === current}
              onMouseDown={(event) => {
                event.preventDefault()
                pick(artist)
              }}
              onMouseEnter={() => setActive(i)}
              className="flex cursor-pointer items-center gap-3 rounded-[8px] p-2 aria-selected:bg-line"
            >
              <Portrait name={artist.name} src={artist.image} size="sm" onSurface />
              <div className="min-w-0">
                <p className="type-name-sm">{artist.name}</p>
                <p className="type-meta text-ink-muted">{words.detail(artist.detail)}</p>
              </div>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
