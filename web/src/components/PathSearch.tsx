import { Button, SwapIcon } from './Button'
import { useWords } from '../language'
import { ArtistField, type ArtistFieldProps } from './ArtistField'

type FieldProps = Omit<ArtistFieldProps, 'label' | 'className'>

type PathSearchProps = {
  from: FieldProps
  to: FieldProps
  /** True until both artists are chosen. */
  disabled: boolean
  /** True while the search runs. */
  loading: boolean
  onSubmit: () => void
  onSwap: () => void
}

/** The search bar: from, a swap button, to, and "Find path". On narrow screens the fields stack. */
export function PathSearch({ from, to, disabled, loading, onSubmit, onSwap }: PathSearchProps) {
  const words = useWords()
  return (
    <div className="@container">
      <form
        role="search"
        onSubmit={(event) => {
          event.preventDefault()
          if (!loading && !disabled) onSubmit()
        }}
        className="grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)_auto] items-start gap-4 @max-[860px]:grid-cols-[minmax(0,1fr)_auto]"
      >
        <ArtistField label={words.from} {...from} className="@max-[860px]:[grid-area:1/1]" />
        <Button
          variant="secondary"
          icon
          aria-label={words.swap}
          onClick={onSwap}
          className="@max-[860px]:[grid-area:1/2/3/3] @max-[860px]:self-center"
        >
          <SwapIcon />
        </Button>
        <ArtistField label={words.to} {...to} className="@max-[860px]:[grid-area:2/1]" />
        <Button type="submit" loading={loading} disabled={disabled} className="@max-[860px]:col-span-full">
          {loading ? words.searching : words.findPath}
        </Button>
      </form>
    </div>
  )
}
