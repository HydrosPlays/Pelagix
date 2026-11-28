import { describe, expect, it } from 'vitest'
import { GAME_BY_ID, GAMES } from './games'
import { BANK_STORAGE, HOME_STORAGE, isInHome, isStorageLocation, STORAGE_LOCATIONS } from './storage-locations'

describe('storage locations', () => {
  it('are every game, Pokémon HOME and Pokémon Box included, then Pokémon Bank', () => {
    expect(STORAGE_LOCATIONS).toEqual([...GAMES.map((g) => g.id), 'bank'])
    expect(STORAGE_LOCATIONS).toContain('boxrubysapphire')
    expect(GAME_BY_ID.get(HOME_STORAGE)?.name).toBe('Pokémon HOME')
  })

  it('give Pokémon Bank an id no game has', () => {
    expect(GAME_BY_ID.has(BANK_STORAGE)).toBe(false)
    expect(new Set(STORAGE_LOCATIONS).size).toBe(STORAGE_LOCATIONS.length)
  })

  it('recognise their ids and nothing else', () => {
    for (const id of STORAGE_LOCATIONS) expect(isStorageLocation(id)).toBe(true)
    for (const value of ['Bank', 'pokemon-bank', 'none', 'any', '', null, undefined, 3, {}, ['home']]) expect(isStorageLocation(value)).toBe(false)
  })

  it('say an entry is in HOME only when it is stored there', () => {
    expect(isInHome({ storage: 'home' })).toBe(true)
    for (const storage of ['bank', 'crystal', undefined]) expect(isInHome({ storage })).toBe(false)
  })
})
