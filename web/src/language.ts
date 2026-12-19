import { useEffect, useSyncExternalStore } from 'react'
import { LANGUAGES, WORDS, type Language, type Words } from './text'

/** Where the chosen language is kept, so it stays after a reload. */
const KEY = 'hop-count-language'

/** Without a choice, the page is in English; `<html lang>` in index.html says so too, for the first paint. */
const DEFAULT: Language = 'en'

const listeners = new Set<() => void>()

/** The choice when storage is off: kept until the page is reloaded. */
let fallback: Language | null = null

function stored(): Language {
  try {
    const value = window.localStorage.getItem(KEY)
    return LANGUAGES.find((language) => language === value) ?? DEFAULT
  } catch {
    // Storage can be off, such as in a private window.
    return DEFAULT
  }
}

function watch(onChange: () => void) {
  listeners.add(onChange)
  // A choice made in another tab.
  window.addEventListener('storage', onChange)
  return () => {
    listeners.delete(onChange)
    window.removeEventListener('storage', onChange)
  }
}

export function setLanguage(language: Language) {
  try {
    window.localStorage.setItem(KEY, language)
  } catch {
    fallback = language
  }
  listeners.forEach((listener) => listener())
}

/** The chosen language. */
export function useLanguage(): Language {
  return useSyncExternalStore(watch, () => fallback ?? stored())
}

/** The words of the chosen language. */
export function useWords(): Words {
  return WORDS[useLanguage()]
}

/** Keeps `<html lang>` on the chosen language, for screen readers and the browser. */
export function useDocumentLanguage() {
  const language = useLanguage()
  useEffect(() => {
    document.documentElement.lang = language
  }, [language])
}
