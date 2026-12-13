/**
 * Where the Back button of a Pokémon page leads: to the page the user opened this run of Pokémon
 * pages from (the Living Dex, the HOME Dex, the Journal, the Pokédex…), the way the browser's
 * Back button would, so that page comes back with its scroll position, selection and filters.
 */

import { routeIdOfPath, type RouteId } from '@renderer/shell/route-names'

export interface Origin {
  /** The page Back leads to. */
  route: Exclude<RouteId, 'species'>
  /** `history.go` steps to its entry (negative), or 0 when there is none and the page is opened afresh. */
  steps: number
}

/** Back with no page to return to: the Pokédex, opened afresh. */
export const NO_ORIGIN: Origin = { route: 'dex', steps: 0 }

/** The app path in a history entry's URL: its fragment up to the query (`#/dex/25?form=1` → `/dex/25`). */
export function pathOfUrl(url: string): string {
  const hash = url.indexOf('#')
  const body = hash < 0 ? '' : url.slice(hash + 1).replace(/^\/?/, '')
  const query = body.indexOf('?')
  return `/${query < 0 ? body : body.slice(0, query)}`
}

/**
 * The page before this run of Pokémon pages: the nearest history entry before the current one
 * (`at`) that is not a Pokémon page. Moving between Pokémon (previous / next, an evolution, a form)
 * adds or replaces Pokémon entries, so it never changes where Back leads. Null when there is no
 * such entry (the app was opened on this page) or it is not a page Back can name.
 */
export function findOrigin(urls: readonly string[], at: number): Origin | null {
  for (let i = Math.min(at, urls.length) - 1; i >= 0; i--) {
    const route = routeIdOfPath(pathOfUrl(urls[i] ?? ''))
    if (route === 'species') continue
    if (route === null || route === 'kit') return null
    return { route, steps: i - at }
  }
  return null
}
