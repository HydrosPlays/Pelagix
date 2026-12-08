import { describe, expect, it } from 'vitest'
import { WIKI_SETS, type WikiSet } from '../../src/shared/bulbapedia.ts'
import table from '../../src/shared/bulbapedia-titles.json'
import { candidateTitles, GAME_PLACES, routeTitle } from './rules.ts'

const set = (id: string): WikiSet => {
  const found = WIKI_SETS.find((s) => s.id === id)
  if (!found) throw new Error(`no set ${id}`)
  return found
}
const first = (setId: string, place: string): string | undefined => {
  const c = candidateTitles(set(setId), place)
  return c?.trusted ? c.titles[0] : undefined
}

describe('routeTitle', () => {
  it('puts routes 1-28 of the Johto games in Kanto and 29-48 in Johto', () => {
    expect(routeTitle(set('gsc'), 2)).toBe('Kanto Route 2')
    expect(routeTitle(set('gsc'), 28)).toBe('Kanto Route 28')
    expect(routeTitle(set('gsc'), 29)).toBe('Johto Route 29')
    expect(routeTitle(set('hgss'), 48)).toBe('Johto Route 48')
  })

  it('names every other route after its region', () => {
    expect(routeTitle(set('rby'), 25)).toBe('Kanto Route 25')
    expect(routeTitle(set('lgpe'), 1)).toBe('Kanto Route 1')
    expect(routeTitle(set('rs'), 101)).toBe('Hoenn Route 101')
    expect(routeTitle(set('oras'), 134)).toBe('Hoenn Route 134')
    expect(routeTitle(set('dp'), 230)).toBe('Sinnoh Route 230')
    expect(routeTitle(set('bw'), 1)).toBe('Unova Route 1')
    expect(routeTitle(set('xy'), 22)).toBe('Kalos Route 22')
    expect(routeTitle(set('usum'), 17)).toBe('Alola Route 17')
    expect(routeTitle(set('swsh'), 10)).toBe('Galar Route 10')
  })
})

describe('candidateTitles', () => {
  it('trusts the rules for routes and places with one page', () => {
    expect(first('gsc', 'Route 2')).toBe('Kanto Route 2')
    expect(first('gsc', 'Route 30')).toBe('Johto Route 30')
    expect(first('gsc', 'Dark Cave')).toBe('Dark Cave')
    expect(first('bw', 'Route 1')).toBe('Unova Route 1')
    expect(first('e', 'Route 119')).toBe('Hoenn Route 119')
    expect(first('xy', 'Route 2 (Avance Trail)')).toBe('Kalos Route 2')
  })

  it('names the region or the games of a name several regions share', () => {
    expect(first('rby', 'Victory Road')).toBe('Victory Road (Kanto)')
    expect(first('hgss', 'Victory Road')).toBe('Victory Road (Kanto)')
    expect(first('oras', 'Victory Road')).toBe('Victory Road (Hoenn)')
    expect(first('bw', 'Victory Road')).toBe('Victory Road (Black and White)')
    expect(first('b2w2', 'Victory Road')).toBe('Victory Road (Black 2 and White 2)')
    expect(first('hgss', 'Safari Zone')).toBe('Johto Safari Zone')
  })

  it('is unsure of a shared name in a set it was not told about', () => {
    const c = candidateTitles(set('pt'), 'Battle Tower')
    expect(c?.trusted).toBe(false)
    // The wiki may still confirm one of its usual forms.
    expect(c?.titles).toContain('Battle Tower (Sinnoh)')
    expect(candidateTitles(set('rs'), 'Hideout')?.trusted).toBe(false)
    expect(GAME_PLACES['ruby']?.['Hideout']).toBe('Team Magma Hideout')
  })

  it('trims what is in brackets, or keeps it when it is the page', () => {
    expect(first('swsh', 'Rolling Fields (Wild Area)')).toBe('Rolling Fields')
    expect(first('pla', 'Aipom Hill (Cobalt Coastlands)')).toBe('Cobalt Coastlands')
    expect(candidateTitles(set('pla'), 'Aipom Hill (Cobalt Coastlands)')?.titles).toContain('Aipom Hill')
    expect(first('sm', 'Ten Carat Hill (Farthest Hollow)')).toBe('Ten Carat Hill')
    expect(first('rs', 'Underwater (Route 124)')).toBe('Hoenn Route 124')
    expect(first('sv', 'South Province (Area One)')).toBe('South Province (Area One)')
    expect(first('bdsp', 'Grand Underground (Typhlo Cavern)')).toBe('Grand Underground')
  })

  it('puts Legends: Z-A in Lumiose City, apart from its Wild Zones and Hyperspace', () => {
    expect(first('za', 'Jaune Sector 3')).toBe('Lumiose City')
    expect(first('za', 'Wild Zone 12')).toBe('Wild Zone 12')
    expect(candidateTitles(set('za'), 'Hyperspace Lumiose')?.trusted).toBe(false)
  })

  it('never links what is not a place', () => {
    expect(candidateTitles(set('sv'), 'Paldea')).toBeNull()
    expect(candidateTitles(set('sv'), 'Kitakami')).toBeNull()
    expect(candidateTitles(set('oras'), 'Soaring in the sky')).toBeNull()
    expect(candidateTitles(set('gsc'), ' ')).toBeNull()
  })
})

describe('the committed title table', () => {
  // Written by --offline, the table must be exactly what the rules say; a checked table may differ.
  it.skipIf(table.checked !== null)('matches the rules when it was written without the wiki', () => {
    const sets = table.sets as Record<string, Record<string, string>>
    const unlinked = table.unlinked as Record<string, string[]>
    for (const wikiSet of WIKI_SETS) {
      for (const [place, title] of Object.entries(sets[wikiSet.id] ?? {})) expect(first(wikiSet.id, place), `${wikiSet.id} ${place}`).toBe(title)
      for (const place of unlinked[wikiSet.id] ?? []) expect(first(wikiSet.id, place), `${wikiSet.id} ${place}`).toBeUndefined()
    }
    for (const [game, places] of Object.entries(table.games as Record<string, Record<string, string>>)) {
      for (const [place, title] of Object.entries(places)) expect(GAME_PLACES[game]?.[place], `${game} ${place}`).toBe(title)
    }
  })
})
