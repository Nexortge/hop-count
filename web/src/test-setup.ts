import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'

afterEach(cleanup)

// jsdom has no scrolling; the page scrolls up when a search starts from an artist in the path.
window.scrollTo = () => {}
