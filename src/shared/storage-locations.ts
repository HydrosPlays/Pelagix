/**
 * Where a logged Pokémon is kept now (`CatchEntry.storage`): a game, Pokémon HOME, or Pokémon Bank.
 * Games are their `GameDef.id`; Pokémon HOME is the game id 'home'; Pokémon Bank is a place to
 * store Pokémon but not a game, so it has an id of its own that no game uses.
 *
 * Erasable-syntax only (see games.ts).
 */

import type { CatchEntry } from './save-types'
import { GAMES } from './games'

/** Pokémon HOME: the game id of HOME in games.ts. */
export const HOME_STORAGE = 'home'
/** Pokémon Bank, the 3DS service. Not a game, so never a `GameDef.id`. */
export const BANK_STORAGE = 'bank'

/** Every valid storage id: the games in their canonical order (HOME among them), then Pokémon Bank. */
export const STORAGE_LOCATIONS: readonly string[] = [...GAMES.map((g) => g.id), BANK_STORAGE]

const LOCATION_SET: ReadonlySet<string> = new Set(STORAGE_LOCATIONS)

/** A storage id this version knows. */
export function isStorageLocation(value: unknown): value is string {
  return typeof value === 'string' && LOCATION_SET.has(value)
}

/** THE test for "this entry is in Pokémon HOME" (the HOME Dex, its marks and counts). */
export function isInHome(entry: Pick<CatchEntry, 'storage'>): boolean {
  return entry.storage === HOME_STORAGE
}
