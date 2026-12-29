import { describe, expect, it } from 'vitest'
import { basePathFrom } from './basePath'

describe('basePathFrom', () => {
  it('extracts the prefix from the document base', () => {
    expect(basePathFrom('https://panel.example.com/')).toBe('')
    expect(basePathFrom('https://panel.example.com/k3j9x0q7w2m5t8r1ab/')).toBe('/k3j9x0q7w2m5t8r1ab')
    expect(basePathFrom('http://localhost:5173/')).toBe('')
    expect(basePathFrom('https://panel.example.com/abc')).toBe('/abc')
    expect(basePathFrom('not a url')).toBe('')
  })
})
