/**
 * Where entries are kept (`CatchEntry.storage`), in words: the names of the places and the line an
 * entry card shows. Pure functions; text in the active language, read on each call.
 */

import { GAMES, GAME_BY_ID } from '@shared/games'
import type { CatchEntry } from '@shared/save-types'
import { BANK_STORAGE, HOME_STORAGE } from '@shared/storage-locations'
import { t } from '@renderer/i18n/runtime'
import { gameName, gameShortName } from '@renderer/i18n/terms'

/**
 * The name of a storage place: "Pokémon HOME", "Pokémon Bank", or a game's short name ("Crystal"),
 * as the Game field names games. Undefined for an id that is none of them.
 */
export function storageName(id: string | undefined): string | undefined {
  if (id === undefined) return undefined
  if (id === BANK_STORAGE) return t('domain.storage.bank')
  if (id === HOME_STORAGE) return gameName(HOME_STORAGE)
  return GAME_BY_ID.has(id) ? gameShortName(id) : undefined
}

/** "Stored in Pokémon Bank", "Stored in Crystal"; undefined when the entry's location is not set. */
export function storedText(entry: Pick<CatchEntry, 'storage'>): string | undefined {
  const place = storageName(entry.storage)
  return place === undefined ? undefined : t('domain.storage.storedIn', { place })
}

/** The games (HOME and Pokémon Bank aside) that some entry is stored in, in the canonical game order. */
export function storageGamesInUse(entries: readonly Pick<CatchEntry, 'storage'>[]): string[] {
  const used = new Set<string>()
  for (const entry of entries) if (entry.storage !== undefined) used.add(entry.storage)
  return GAMES.flatMap((g) => (g.id !== HOME_STORAGE && used.has(g.id) ? [g.id] : []))
}
