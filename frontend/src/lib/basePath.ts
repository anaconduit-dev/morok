/**
 * Where the admin UI is served from: `''` (root) or `'/<secret path>'`.
 *
 * The panel serves `index.html` with `<base href="/<secret path>/">`; asset URLs are relative to it and
 * everything that builds an absolute URL (API calls, the router basename, redirects) goes through
 * BASE_PATH. In the Vite dev server the page keeps the `<base href="/">` from the source file.
 */
export function basePathFrom(baseUri: string): string {
  try {
    return new URL(baseUri).pathname.replace(/\/+$/, '')
  } catch {
    return ''
  }
}

export const BASE_PATH = typeof document === 'undefined' ? '' : basePathFrom(document.baseURI)
