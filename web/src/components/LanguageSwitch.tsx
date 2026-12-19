import { setLanguage, useLanguage, useWords } from '../language'
import { LANGUAGES, WORDS } from '../text'

/**
 * NL / EN: the chosen language in bold, the other muted; a click on the other
 * switches. Each language is named in that language, also for screen readers.
 */
export function LanguageSwitch({ className }: { className?: string }) {
  const chosen = useLanguage()
  const words = useWords()
  return (
    <div role="group" aria-label={words.languageSwitch} className={`type-label flex items-center ${className ?? ''}`}>
      {LANGUAGES.map((language, i) => (
        <span key={language} className="flex items-center">
          {i > 0 && (
            <span aria-hidden className="text-ink-muted">
              /
            </span>
          )}
          <button
            type="button"
            lang={language}
            title={WORDS[language].name}
            aria-pressed={language === chosen}
            onClick={() => setLanguage(language)}
            className="h-10 cursor-pointer px-1.5 text-ink-muted transition-colors hover:text-ink aria-pressed:font-bold aria-pressed:text-ink"
          >
            {language.toUpperCase()}
          </button>
        </span>
      ))}
    </div>
  )
}
