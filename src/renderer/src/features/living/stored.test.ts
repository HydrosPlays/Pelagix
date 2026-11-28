import { describe, expect, it } from 'vitest'
import type { DexRules } from '@shared/save-types'
import { collectionFor, RULE_KEYS } from '@renderer/domain/slots'
import { fixtureDex as dex, ID, makeEntry } from '@renderer/lib/test-fixture'
import { buildBoxes, layoutBoxes, boxMetrics, layoutList, listMetrics, generationSpans } from './model'
import { DEFAULT_LIVING_PREFS, parseLivingPrefs } from './prefs'
import { isStoredFilter, STORED_NONE, storedChoices, storedMatch, storedSlots } from './stored'

const NONE = Object.fromEntries(RULE_KEYS.map((key) => [key, false])) as unknown as DexRules

describe('the "Stored in" filter', () => {
  const entries = [
    makeEntry(ID.bulbasaur, 0, { storage: 'bank' }),
    makeEntry(ID.bulbasaur, 0, { storage: 'crystal' }),
    makeEntry(ID.ivysaur, 0, { shiny: true, storage: 'home' }),
    makeEntry(ID.ivysaur, 0, { storage: 'bank' }),
    makeEntry(ID.venusaur),
    makeEntry(ID.pikachu, 0, { shiny: true })
  ]
  const collection = collectionFor(dex, entries, NONE)
  const keys = (filter: string, mode: 'normal' | 'shiny' = 'normal') => [...storedSlots(collection, mode, filter)].sort()

  it('matches a slot when at least one entry filling it is kept there', () => {
    expect(keys('bank')).toEqual(['1', '2'])
    expect(keys('crystal')).toEqual(['1'])
    expect(keys('home')).toEqual(['2'])
    expect(keys('scarlet')).toEqual([])
  })

  it('matches "Not set" for filled slots with an entry that has no location', () => {
    expect(keys(STORED_NONE)).toEqual(['25', '3'])
    expect(storedMatch({}, STORED_NONE)).toBe(true)
    expect(storedMatch({ storage: 'bank' }, STORED_NONE)).toBe(false)
  })

  it('counts only shiny entries in the Shiny Living Dex, as for caught', () => {
    expect(keys('bank', 'shiny')).toEqual([])
    expect(keys('home', 'shiny')).toEqual(['2'])
    expect(keys(STORED_NONE, 'shiny')).toEqual(['25'])
  })

  it('never matches a slot nobody fills', () => {
    const all = new Set([...storedSlots(collection, 'normal', STORED_NONE), ...storedSlots(collection, 'normal', 'bank'), ...storedSlots(collection, 'normal', 'home'), ...storedSlots(collection, 'normal', 'crystal')])
    for (const key of all) expect(collection.caught.has(key)).toBe(true)
    expect(collection.slots.length).toBeGreaterThan(all.size)
  })

  it('lays out the matching boxes, and only the matching slots in the list', () => {
    const matching = storedSlots(collection, 'normal', 'bank')
    const slots = collection.slots
    const boxes = layoutBoxes(slots, boxMetrics(900), (box) => box.slots.some((slot) => matching.has(slot.key)))
    expect(boxes.order.length).toBe(buildBoxes(slots)[0]!.slots.length)
    const list = layoutList(slots, generationSpans(dex, slots), listMetrics(900), (index) => matching.has(slots[index]?.key ?? ''))
    expect(list.order.map((index) => slots[index]?.key)).toEqual(['1', '2'])
  })

  it('offers Not set, HOME and Pokémon Bank, then only the games entries are kept in, keeping the current choice', () => {
    expect(storedChoices(entries)).toEqual(['none', 'home', 'bank', 'crystal'])
    expect(storedChoices([])).toEqual(['none', 'home', 'bank'])
    expect(storedChoices([], 'scarlet')).toEqual(['none', 'home', 'bank', 'scarlet'])
    expect(storedChoices(entries, 'bank')).toEqual(['none', 'home', 'bank', 'crystal'])
  })

  it('accepts only its own values as a remembered choice', () => {
    for (const value of ['none', 'home', 'bank', 'crystal']) expect(isStoredFilter(value)).toBe(true)
    for (const value of ['any', 'Bank', '', null, 3]) expect(isStoredFilter(value)).toBe(false)
  })
})

describe('remembering "Stored in"', () => {
  it('reads what earlier versions stored as Anywhere, Missing only kept', () => {
    expect(parseLivingPrefs({ view: 'list', missingOnly: true, order: 'debut', seen: null })).toEqual({ view: 'list', missingOnly: true, order: 'debut', seen: null })
    expect(parseLivingPrefs({ view: 'boxes', missingOnly: false, seen: null })).not.toHaveProperty('stored')
  })

  it('keeps a valid place and turns Missing only off with it', () => {
    expect(parseLivingPrefs({ view: 'boxes', missingOnly: true, stored: 'bank', seen: null })).toEqual({ view: 'boxes', missingOnly: false, stored: 'bank', seen: null })
    expect(parseLivingPrefs({ ...DEFAULT_LIVING_PREFS, stored: 'none' }).stored).toBe('none')
  })

  it('drops a place it does not know', () => {
    for (const stored of ['pokebank', 7, {}, '']) expect(parseLivingPrefs({ view: 'boxes', missingOnly: true, stored, seen: null })).toEqual({ view: 'boxes', missingOnly: true, seen: null })
  })
})
