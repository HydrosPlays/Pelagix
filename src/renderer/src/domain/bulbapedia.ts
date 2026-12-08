/**
 * Which Bulbapedia page a place of the datasets links to. The titles come from the committed
 * table src/shared/bulbapedia-titles.json (see tools/bulbapedia); nothing here asks the wiki.
 * A place without a title in that table gets no link rather than a guessed one.
 */

import table from '@shared/bulbapedia-titles.json'
import { bulbapediaSearchUrl, bulbapediaUrl, wikiSetOf, type BulbapediaTitles } from '@shared/bulbapedia'

const TITLES: BulbapediaTitles = table

/**
 * Whether the table's titles were checked against the wiki. Until they are, links go through the
 * wiki's search, which still opens the page when the title is right (see `bulbapediaSearchUrl`).
 */
export const TITLES_CHECKED = TITLES.checked !== null

/** The address a link to a page of the table opens. */
export function pageUrl(title: string, checked: boolean = TITLES_CHECKED): string {
  return checked ? bulbapediaUrl(title) : bulbapediaSearchUrl(title)
}

export interface PlaceLink {
  /** The page's title on the wiki, always English. */
  title: string
  /** Its address, opened at the list of the place's Pokémon. */
  url: string
}

function lookUp(record: Readonly<Record<string, string>> | undefined, place: string): string | undefined {
  return record !== undefined && Object.hasOwn(record, place) ? record[place] : undefined
}

/** Page title of a place (its English name in the datasets) in a game; undefined when it has none. */
export function placeTitle(gameId: string, place: string | undefined): string | undefined {
  if (place === undefined || place === '') return undefined
  const own = lookUp(Object.hasOwn(TITLES.games, gameId) ? TITLES.games[gameId] : undefined, place)
  if (own !== undefined) return own
  const set = wikiSetOf(gameId)
  return set && Object.hasOwn(TITLES.sets, set.id) ? lookUp(TITLES.sets[set.id], place) : undefined
}

/** The Bulbapedia page of a place in a game, opened at its Pokémon; undefined when it has none. */
export function placeLink(gameId: string, place: string | undefined): PlaceLink | undefined {
  const title = placeTitle(gameId, place)
  return title === undefined ? undefined : { title, url: pageUrl(title) }
}
