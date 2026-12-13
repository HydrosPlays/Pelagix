import { describe, expect, it } from 'vitest'
import { findOrigin, pathOfUrl } from './origin'

const APP = 'http://tauri.localhost/'
const at = (hash: string): string => `${APP}#/${hash}`

describe('pathOfUrl', () => {
  it('reads the app path from the fragment, without its query', () => {
    expect(pathOfUrl(at('dex/25?form=1'))).toBe('/dex/25')
    expect(pathOfUrl(at('living'))).toBe('/living')
    expect(pathOfUrl(at('dex?game=scarlet&missing=1'))).toBe('/dex')
    expect(pathOfUrl(`${APP}#/`)).toBe('/')
  })

  it('takes a URL with no fragment for the home page, where the app starts', () => {
    expect(pathOfUrl(APP)).toBe('/')
  })
})

describe('findOrigin', () => {
  it('leads back to the Living Dex when a Pokémon was opened from it', () => {
    expect(findOrigin([APP, at('living'), at('dex/25')], 2)).toEqual({ route: 'living', steps: -1 })
  })

  it('names every page a Pokémon can be opened from', () => {
    const pages = [
      ['dex?game=scarlet', 'dex'],
      ['home-dex', 'homedex'],
      ['journal', 'journal'],
      ['achievements', 'achievements'],
      ['settings', 'settings'],
      ['', 'home']
    ] as const
    for (const [hash, route] of pages) expect(findOrigin([at(hash), at('dex/133')], 1)).toEqual({ route, steps: -1 })
  })

  it('skips the Pokémon visited on the way, so Back still leads to where the run started', () => {
    // Living Dex → Pikachu → its evolution Raichu → a form of Raichu.
    const urls = [APP, at('living'), at('dex/25'), at('dex/26'), at('dex/26?form=1')]
    expect(findOrigin(urls, 4)).toEqual({ route: 'living', steps: -3 })
  })

  it('looks behind the current entry only, ignoring entries ahead of it', () => {
    // Back to Pikachu after visiting the Journal from it: the Living Dex is still the origin.
    const urls = [APP, at('living'), at('dex/25'), at('journal')]
    expect(findOrigin(urls, 2)).toEqual({ route: 'living', steps: -1 })
  })

  it('takes the latest page when the user went on from one page to another', () => {
    expect(findOrigin([APP, at('dex'), at('living'), at('dex/25')], 3)).toEqual({ route: 'living', steps: -1 })
  })

  it('finds nothing when the app was opened on a Pokémon page', () => {
    expect(findOrigin([at('dex/25')], 0)).toBeNull()
    expect(findOrigin([at('dex/25'), at('dex/26')], 1)).toBeNull()
  })

  it('finds nothing behind an address that is no page of the app', () => {
    expect(findOrigin([at('nowhere'), at('dex/25')], 1)).toBeNull()
    expect(findOrigin([at('_kit'), at('dex/25')], 1)).toBeNull()
  })

  it('finds nothing in an empty history', () => {
    expect(findOrigin([], 0)).toBeNull()
    expect(findOrigin([], 3)).toBeNull()
  })
})
