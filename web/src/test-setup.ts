import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'

afterEach(() => {
  cleanup()
  // Every test starts without a chosen language.
  localStorage.clear()
})

// jsdom draws nothing: no WebGL, so the record stays the flat one.
HTMLCanvasElement.prototype.getContext = (() => null) as typeof HTMLCanvasElement.prototype.getContext

// jsdom does not scroll.
window.scrollTo = () => {}
