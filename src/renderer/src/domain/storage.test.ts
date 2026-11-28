import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import jaDomain from '@renderer/i18n/ja/domain'
import { installLanguage, setActiveLanguage } from '@renderer/i18n/runtime'
import { registerTerms, termsFromFile } from '@renderer/i18n/terms'
import { storageGamesInUse, storageName, storedText } from './storage'

const termFiles = import.meta.glob<unknown>('../../public/data/terms/ja.json', { import: 'default' })

beforeAll(async () => {
  const load = termFiles['../../public/data/terms/ja.json']
  if (!load) throw new Error('public/data/terms/ja.json is missing: run "npm run data:build"')
  registerTerms('ja', termsFromFile(await load())!)
  installLanguage('ja', { domain: jaDomain })
})

afterEach(() => {
  setActiveLanguage('en')
})

describe('the storage line of an entry card', () => {
  it('names the place in English', () => {
    expect(storedText({ storage: 'bank' })).toBe('Stored in Pokémon Bank')
    expect(storedText({ storage: 'crystal' })).toBe('Stored in Crystal')
    expect(storedText({ storage: 'home' })).toBe('Stored in Pokémon HOME')
    expect(storedText({})).toBeUndefined()
    expect(storageName('nowhere')).toBeUndefined()
  })

  it('names it in Japanese, with the official names', () => {
    setActiveLanguage('ja')
    expect(storedText({ storage: 'bank' })).toBe('保管場所：ポケモンバンク')
    expect(storedText({ storage: 'crystal' })).toBe('保管場所：クリスタル')
    expect(storedText({ storage: 'home' })).toBe('保管場所：Pokémon HOME')
  })
})

describe('storageGamesInUse', () => {
  it('lists the games entries are kept in, once each, in game order, without HOME and Pokémon Bank', () => {
    expect(storageGamesInUse([{ storage: 'scarlet' }, { storage: 'bank' }, { storage: 'crystal' }, { storage: 'home' }, {}, { storage: 'scarlet' }])).toEqual(['crystal', 'scarlet'])
    expect(storageGamesInUse([])).toEqual([])
  })
})
