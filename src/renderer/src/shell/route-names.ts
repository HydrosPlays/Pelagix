/**
 * Route ids, their names and which route a path belongs to, without the pages themselves: so a
 * page can name another page (the Back button of a Pokémon page) without importing the route
 * table, which imports every page. routes.tsx builds the table on these.
 */

import { t, type MessageKey } from '@renderer/i18n'

export type RouteId = 'home' | 'dex' | 'species' | 'living' | 'homedex' | 'journal' | 'achievements' | 'settings' | 'kit'

const ROUTE_TITLES: Readonly<Record<RouteId, MessageKey>> = {
  home: 'shell.route.home',
  dex: 'shell.route.dex',
  species: 'shell.route.species',
  living: 'shell.route.living',
  homedex: 'shell.route.homedex',
  journal: 'shell.route.journal',
  achievements: 'shell.route.achievements',
  settings: 'shell.route.settings',
  kit: 'shell.route.kit'
}

/**
 * The name of a route in the active language. The route tables are built once, at module top
 * level, where no text may be resolved (it would stay English for good): so their `title` and
 * `label` are getters that call this each time they are read.
 */
export function routeTitle(id: RouteId): string {
  return t(ROUTE_TITLES[id])
}

/** The single-segment paths, by their segment. */
const BY_SEGMENT: Readonly<Record<string, RouteId>> = {
  living: 'living',
  'home-dex': 'homedex',
  journal: 'journal',
  achievements: 'achievements',
  settings: 'settings',
  _kit: 'kit'
}

/** The route an app path such as `/dex/25` belongs to, or null for an unknown path. */
export function routeIdOfPath(path: string): RouteId | null {
  const segments = path.split('/').filter(Boolean)
  if (segments.length === 0) return 'home'
  if (segments[0] === 'dex') return segments.length === 1 ? 'dex' : segments.length === 2 ? 'species' : null
  if (segments.length !== 1) return null
  return Object.hasOwn(BY_SEGMENT, segments[0]!) ? (BY_SEGMENT[segments[0]!] ?? null) : null
}
