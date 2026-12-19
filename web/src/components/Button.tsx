import type { ButtonHTMLAttributes } from 'react'

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: 'primary' | 'secondary'
  /** A square button with only an icon; give it an aria-label. */
  icon?: boolean
  /** Busy: the button does nothing until it is done. */
  loading?: boolean
}

const VARIANTS = {
  primary: 'border-transparent bg-ink text-on-ink enabled:hover:bg-white',
  secondary: 'bg-transparent text-ink border-border enabled:hover:border-ink',
}

export function Button({ variant = 'primary', icon, loading, className, onClick, ...rest }: ButtonProps) {
  return (
    <button
      type="button"
      {...rest}
      aria-busy={loading || undefined}
      onClick={loading ? undefined : onClick}
      className={[
        'type-label inline-flex h-control cursor-pointer items-center justify-center gap-2 rounded-full border whitespace-nowrap transition-colors',
        'disabled:cursor-not-allowed disabled:border-transparent disabled:bg-surface-raised disabled:text-ink-muted aria-busy:cursor-progress',
        VARIANTS[variant],
        icon ? 'w-control flex-none px-0' : 'px-4',
        className,
      ]
        .filter(Boolean)
        .join(' ')}
    />
  )
}

/** Two arrows, one each way: swap from and to. */
export function SwapIcon() {
  return (
    <svg width={20} height={20} viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth={1.5} aria-hidden>
      <path d="M3 7h13M12.5 3.5 16 7l-3.5 3.5M17 13H4M7.5 9.5 4 13l3.5 3.5" />
    </svg>
  )
}
