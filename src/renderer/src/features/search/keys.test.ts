import { afterEach, describe, expect, it } from 'vitest'
import deSearch from '@renderer/i18n/de/search'
import frSearch from '@renderer/i18n/fr/search'
import jaSearch from '@renderer/i18n/ja/search'
import { installLanguage, setActiveLanguage } from '@renderer/i18n/runtime'
import { modifierKey, paletteKeys } from './keys'

afterEach(() => setActiveLanguage('en'))

describe('key caps', () => {
  it('print Ctrl K in English and ⌘ K on a Mac', () => {
    expect(paletteKeys(false)).toEqual(['Ctrl', 'K'])
    expect(paletteKeys(true)).toEqual(['⌘', 'K'])
  })

  it('print the Control key the way German keyboards label it', () => {
    installLanguage('de', { search: deSearch })
    setActiveLanguage('de')
    expect(modifierKey(false)).toBe('Strg')
    expect(paletteKeys(false)).toEqual(['Strg', 'K'])
    // A Mac keyboard has the same symbol in every language.
    expect(modifierKey(true)).toBe('⌘')
  })

  it('keep Ctrl where the keyboards say Ctrl', () => {
    installLanguage('fr', { search: frSearch })
    setActiveLanguage('fr')
    expect(modifierKey(false)).toBe('Ctrl')
    installLanguage('ja', { search: jaSearch })
    setActiveLanguage('ja')
    expect(modifierKey(false)).toBe('Ctrl')
  })

  it('agree with the assistant line of each language', async () => {
    const { default: deShell } = await import('@renderer/i18n/de/shell')
    const { default: enShell } = await import('@renderer/i18n/en/shell')
    installLanguage('de', { search: deSearch })
    setActiveLanguage('de')
    expect(deShell['assistant.dex']).toContain(`${modifierKey(false)} + K`)
    setActiveLanguage('en')
    expect(enShell['assistant.dex']).toContain(`${modifierKey(false)} K`)
  })
})
