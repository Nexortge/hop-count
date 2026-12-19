import { useState, type CSSProperties } from 'react'
import { toneColor } from './tone'

type PortraitProps = {
  name: string
  /** The photo; the initials show until it is there, and when there is none. */
  src?: string
  size?: 'sm' | 'lg'
  /** Where on the path the artist is, from 0 (from-artist) to 1 (to-artist): colors the circle. */
  tone?: number
  /** On a raised surface the empty circle is the ground color. */
  onSurface?: boolean
}

/** An artist: a round photo, or their initials. */
export function Portrait({ name, src, size = 'lg', tone, onSurface }: PortraitProps) {
  const [broken, setBroken] = useState(false)
  const tinted = tone !== undefined
  const style = tinted ? ({ background: toneColor(tone) } as CSSProperties) : undefined
  return (
    <span
      aria-hidden
      style={style}
      className={[
        'portrait grid flex-none place-items-center overflow-hidden rounded-full',
        size === 'sm'
          ? 'size-portrait-sm font-sans text-[13px] leading-none font-medium'
          : 'size-portrait-lg font-display text-[22px] leading-none tracking-[-0.02em]',
        tinted ? 'text-on-path' : onSurface ? 'bg-ground text-ink' : 'bg-surface-raised text-ink',
      ].join(' ')}
    >
      {src && !broken ? (
        <img src={src} alt="" className="block size-full object-cover" onError={() => setBroken(true)} />
      ) : (
        initials(name)
      )}
    </span>
  )
}

/** "Kendrick Lamar" is "KL", "Drake" is "DR". */
function initials(name: string) {
  const words = name.trim().split(/\s+/)
  const letters =
    words.length > 1
      ? Array.from(words[0])[0] + Array.from(words[words.length - 1])[0]
      : Array.from(words[0] ?? '').slice(0, 2).join('')
  return letters.toUpperCase()
}

/** The cover of the album with the proof track; a plain record when there is none. */
export function AlbumCover({ src }: { src?: string }) {
  const [broken, setBroken] = useState(false)
  const shown = src && !broken
  return (
    <span
      aria-hidden
      className={[
        'album-cover relative block size-cover flex-none overflow-hidden rounded-cover bg-surface-raised',
        shown ? '' : 'cover-empty',
      ].join(' ')}
    >
      {shown && <img src={src} alt="" className="block size-full object-cover" onError={() => setBroken(true)} />}
    </span>
  )
}
