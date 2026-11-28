/**
 * The Living Dex's "Stored in" filter: which slots hold a Pokémon kept in one place (a game,
 * Pokémon HOME, Pokémon Bank) or one whose place is not set. Pure functions.
 */

import type { CatchEntry } from '@shared/save-types'
import { BANK_STORAGE, HOME_STORAGE, isStorageLocation } from '@shared/storage-locations'
import { fillingEntries } from '@renderer/domain/home'
import { storageGamesInUse } from '@renderer/domain/storage'
import type { Collection } from '@renderer/domain/slots'
import type { LivingMode } from './model'

/** The "Not set" choice: entries with no storage location. */
export const STORED_NONE = 'none'

/** A storage id (`STORAGE_LOCATIONS`), or `STORED_NONE`. "Anywhere" is no filter at all. */
export type StoredFilter = string

/** A value a stored preference may hold. */
export function isStoredFilter(value: unknown): value is StoredFilter {
  return value === STORED_NONE || isStorageLocation(value)
}

/** The entry is kept where the filter asks. */
export function storedMatch(entry: Pick<CatchEntry, 'storage'>, filter: StoredFilter): boolean {
  return filter === STORED_NONE ? entry.storage === undefined : entry.storage === filter
}

/**
 * Keys of the slots the filter shows: those with at least one entry that fills the slot (only
 * shiny ones in the Shiny Living Dex, as for caught) and is kept there. A slot nobody fills never matches.
 */
export function storedSlots(collection: Pick<Collection, 'slots' | 'bySlot'>, mode: LivingMode, filter: StoredFilter): ReadonlySet<string> {
  const keys = new Set<string>()
  for (const slot of collection.slots) {
    if (fillingEntries(collection, slot.key, mode === 'shiny').some((entry) => storedMatch(entry, filter))) keys.add(slot.key)
  }
  return keys
}

/**
 * The choices after "Anywhere", in order: Not set, Pokémon HOME, Pokémon Bank, then the games some
 * entry is stored in (so the list stays short). `current` stays on the list even when no entry is kept there any more.
 */
export function storedChoices(entries: readonly Pick<CatchEntry, 'storage'>[], current?: StoredFilter): StoredFilter[] {
  const games = storageGamesInUse(entries)
  if (current !== undefined && isStorageLocation(current) && current !== HOME_STORAGE && current !== BANK_STORAGE && !games.includes(current)) games.push(current)
  return [STORED_NONE, HOME_STORAGE, BANK_STORAGE, ...games]
}
