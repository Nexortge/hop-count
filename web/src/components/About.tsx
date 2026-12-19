import { useWords } from '../language'

/** Where the source code of Hop Count is public. */
export const SOURCE_URL = 'https://github.com/Nexortge/hop-count'

/** What Hop Count is built with, from the server to the page. */
const STACK = ['Rust', 'Axum', 'SQLite', 'React', 'TypeScript', 'Tailwind CSS', 'Vite', 'WebGL']

/**
 * A small readme under the search on the start screen: what Hop Count does,
 * how it works in plain words, what it is built with, and who built it.
 */
export function About() {
  const words = useWords()
  return (
    <section aria-label={words.about} className="about grid gap-5 border-t border-line pt-5">
      <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,0.8fr)] gap-x-6 gap-y-5 max-[860px]:grid-cols-1">
        <div className="grid content-start gap-2">
          <h2 className="type-label text-ink">{words.aboutWhat}</h2>
          <p className="type-body text-ink-muted">{words.aboutWhatText}</p>
        </div>
        <div className="grid content-start gap-2">
          <h2 className="type-label text-ink">{words.aboutHow}</h2>
          <p className="type-body text-ink-muted">{words.aboutHowText}</p>
        </div>
        <div className="grid content-start gap-2">
          <h2 className="type-label text-ink">{words.aboutStack}</h2>
          <ul className="flex flex-wrap gap-2">
            {STACK.map((name) => (
              <li key={name} className="type-meta rounded-full border border-line px-3 py-1 text-ink">
                {name}
              </li>
            ))}
          </ul>
        </div>
      </div>
      {/* A dot goes with the part after it, so a line never ends on one. */}
      <p className="type-meta flex flex-wrap gap-x-2 text-ink-muted">
        <span>{words.builtBy('Nexortge')}</span>
        <span>
          <span aria-hidden className="mr-2">
            ·
          </span>
          <a
            href={SOURCE_URL}
            target="_blank"
            rel="noreferrer"
            className="text-ink underline decoration-border underline-offset-4 transition-colors hover:decoration-ink"
          >
            {words.sourceOnGitHub}
          </a>
        </span>
        <span>
          <span aria-hidden className="mr-2">
            ·
          </span>
          {words.dataSource}
        </span>
      </p>
    </section>
  )
}
