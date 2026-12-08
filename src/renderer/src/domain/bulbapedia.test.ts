import { describe, expect, it } from 'vitest'
import type { DexIndex, SpeciesDetail } from '@shared/dex-types'
import { bulbapediaSearchUrl, bulbapediaUrl, WIKI_SETS, wikiSetOf } from '@shared/bulbapedia'
import table from '@shared/bulbapedia-titles.json'
import { GAMES } from '@shared/games'
import { pageUrl, placeLink, placeTitle, TITLES_CHECKED } from './bulbapedia'

const WIKI = 'https://bulbapedia.bulbagarden.net/wiki/'

describe('placeTitle', () => {
  it('sends a numbered route to its region, which in Johto games depends on the number', () => {
    expect(placeTitle('crystal', 'Route 2')).toBe('Kanto Route 2')
    expect(placeTitle('crystal', 'Route 30')).toBe('Johto Route 30')
    expect(placeTitle('gold', 'Route 28')).toBe('Kanto Route 28')
    expect(placeTitle('soulsilver', 'Route 29')).toBe('Johto Route 29')
    expect(placeTitle('red', 'Route 2')).toBe('Kanto Route 2')
    expect(placeTitle('emerald', 'Route 119')).toBe('Hoenn Route 119')
    expect(placeTitle('omegaruby', 'Route 101')).toBe('Hoenn Route 101')
    expect(placeTitle('platinum', 'Route 201')).toBe('Sinnoh Route 201')
    expect(placeTitle('black', 'Route 1')).toBe('Unova Route 1')
    expect(placeTitle('white2', 'Route 19')).toBe('Unova Route 19')
    expect(placeTitle('x', 'Route 22 (Détourner Way)')).toBe('Kalos Route 22')
    expect(placeTitle('sun', 'Route 1 (Hau\'oli Outskirts)')).toBe('Alola Route 1')
    expect(placeTitle('letsgopikachu', 'Route 1')).toBe('Kanto Route 1')
    expect(placeTitle('sword', 'Route 9 (Circhester Bay)')).toBe('Galar Route 9')
  })

  it('keeps a place with one page as it is', () => {
    expect(placeTitle('gold', 'Dark Cave')).toBe('Dark Cave')
    expect(placeTitle('heartgold', 'Dark Cave')).toBe('Dark Cave')
    expect(placeTitle('violet', 'South Province (Area One)')).toBe('South Province (Area One)')
    expect(placeTitle('legendsza', 'Wild Zone 1')).toBe('Wild Zone 1')
  })

  it('tells apart the places several regions give one name', () => {
    expect(placeTitle('red', 'Victory Road')).toBe('Victory Road (Kanto)')
    expect(placeTitle('crystal', 'Victory Road')).toBe('Victory Road (Kanto)')
    expect(placeTitle('ruby', 'Victory Road')).toBe('Victory Road (Hoenn)')
    expect(placeTitle('pearl', 'Victory Road')).toBe('Victory Road (Sinnoh)')
    expect(placeTitle('black', 'Victory Road')).toBe('Victory Road (Black and White)')
    expect(placeTitle('black2', 'Victory Road')).toBe('Victory Road (Black 2 and White 2)')
    expect(placeTitle('y', 'Victory Road')).toBe('Victory Road (Kalos)')
    expect(placeTitle('firered', 'Safari Zone')).toBe('Kanto Safari Zone')
    expect(placeTitle('heartgold', 'Safari Zone')).toBe('Johto Safari Zone')
    expect(placeTitle('emerald', 'Safari Zone')).toBe('Hoenn Safari Zone')
    expect(placeTitle('platinum', 'Pokémon League')).toBe('Pokémon League (Sinnoh)')
    expect(placeTitle('scarlet', 'Pokémon League')).toBe('Pokémon League (Paldea)')
  })

  it('reads the exceptions of a single game first', () => {
    expect(placeTitle('ruby', 'Hideout')).toBe('Team Magma Hideout')
    expect(placeTitle('sapphire', 'Hideout')).toBe('Team Aqua Hideout')
  })

  it('trims sub-areas to the page that lists their Pokémon', () => {
    expect(placeTitle('sword', 'Rolling Fields (Wild Area)')).toBe('Rolling Fields')
    expect(placeTitle('shield', 'Fields of Honor (Isle of Armor)')).toBe('Fields of Honor')
    expect(placeTitle('legendsarceus', 'Aipom Hill (Cobalt Coastlands)')).toBe('Cobalt Coastlands')
    expect(placeTitle('sun', "Hau'oli City (Beachfront)")).toBe("Hau'oli City")
    expect(placeTitle('legendsza', 'Vert Sector 1')).toBe('Lumiose City')
    expect(placeTitle('violet', 'Blueberry Academy (Terarium)')).toBe('Terarium')
  })

  it('gives no title to what is not a place, an unknown place or a game without places', () => {
    expect(placeTitle('scarlet', 'Paldea')).toBeUndefined()
    expect(placeTitle('omegaruby', 'Soaring in the sky')).toBeUndefined()
    expect(placeTitle('crystal', 'Pokémon HOME')).toBeUndefined()
    expect(placeTitle('crystal', 'Somewhere Else')).toBeUndefined()
    expect(placeTitle('crystal', undefined)).toBeUndefined()
    expect(placeTitle('crystal', '')).toBeUndefined()
    expect(placeTitle('home', 'Route 1')).toBeUndefined()
    expect(placeTitle('go', 'Route 1')).toBeUndefined()
    expect(placeTitle('stadium2', 'Route 1')).toBeUndefined()
    expect(placeTitle('no-such-game', 'Route 1')).toBeUndefined()
  })

  it('is not fooled by names an object has anyway', () => {
    expect(placeTitle('crystal', 'constructor')).toBeUndefined()
    expect(placeTitle('crystal', '__proto__')).toBeUndefined()
    expect(placeTitle('constructor', 'Route 1')).toBeUndefined()
  })
})

describe('placeLink', () => {
  it('opens the page at its Pokémon', () => {
    expect(placeLink('crystal', 'Dark Cave')).toEqual({ title: 'Dark Cave', url: pageUrl('Dark Cave') })
    expect(pageUrl('Dark Cave', true)).toBe(`${WIKI}Dark_Cave#Pok%C3%A9mon`)
    expect(pageUrl('Kanto Route 2', true)).toBe(`${WIKI}Kanto_Route_2#Pok%C3%A9mon`)
    expect(pageUrl('Victory Road (Kanto)', true)).toBe(`${WIKI}Victory_Road_(Kanto)#Pok%C3%A9mon`)
    expect(pageUrl('Pokémon League (Sinnoh)', true)).toBe(`${WIKI}Pok%C3%A9mon_League_(Sinnoh)#Pok%C3%A9mon`)
    expect(pageUrl("Hau'oli City", true)).toBe(`${WIKI}Hau'oli_City#Pok%C3%A9mon`)
    expect(pageUrl('Underground Path (Kanto Routes 5–6)', true)).toBe(`${WIKI}Underground_Path_(Kanto_Routes_5%E2%80%936)#Pok%C3%A9mon`)
    expect(placeLink('crystal', 'Route 2')?.title).toBe('Kanto Route 2')
    expect(placeLink('scarlet', 'Paldea')).toBeUndefined()
  })

  it('goes through the wiki search while the titles are not checked', () => {
    expect(TITLES_CHECKED).toBe(table.checked !== null)
    const url = new URL(pageUrl('Kanto Route 2', false))
    expect(`${url.origin}${url.pathname}`).toBe('https://bulbapedia.bulbagarden.net/w/index.php')
    expect(Object.fromEntries(url.searchParams)).toEqual({ title: 'Special:Search', search: 'Kanto Route 2', go: 'Go' })
    expect(url.hash).toBe('#Pok%C3%A9mon')
    expect(placeLink('crystal', 'Route 2')?.url).toBe(TITLES_CHECKED ? bulbapediaUrl('Kanto Route 2') : bulbapediaSearchUrl('Kanto Route 2'))
  })

  it('builds addresses the main process will open', () => {
    expect(bulbapediaUrl('Kanto Route 2', '')).toBe(`${WIKI}Kanto_Route_2`)
    expect(bulbapediaUrl('A/B: C & D?')).toBe(`${WIKI}A/B%3A_C_%26_D%3F#Pok%C3%A9mon`)
    for (const [setId, places] of Object.entries(table.sets)) {
      for (const [place, title] of Object.entries(places)) {
        const url = new URL(bulbapediaUrl(title))
        expect(url.protocol, `${setId} ${place}`).toBe('https:')
        expect(url.host).toBe('bulbapedia.bulbagarden.net')
        expect(decodeURIComponent(url.pathname)).toBe(`/wiki/${title.replace(/ /g, '_')}`)
      }
    }
  })
})

describe('the committed title table', () => {
  it('only knows the sets and games of the app', () => {
    const sets = new Set(WIKI_SETS.map((s) => s.id))
    for (const id of [...Object.keys(table.sets), ...Object.keys(table.unlinked)]) expect(sets.has(id), id).toBe(true)
    for (const id of Object.keys(table.games)) expect(wikiSetOf(id), id).toBeDefined()
    // Every game with places of its own has a set; the services and side products have none.
    for (const game of GAMES) expect(wikiSetOf(game.id) !== undefined, game.id).toBe(game.kind === 'main' || game.id === 'colosseum' || game.id === 'xd')
  })

  it('never both links a place and leaves it unlinked', () => {
    for (const [setId, places] of Object.entries(table.unlinked)) {
      const linked = (table.sets as Record<string, Record<string, string>>)[setId] ?? {}
      for (const place of places) expect(Object.hasOwn(linked, place), `${setId} ${place}`).toBe(false)
    }
  })
})

const indexModules = import.meta.glob<DexIndex>('../../public/data/dex.json', { eager: true, import: 'default' })
const detailModules = import.meta.glob<SpeciesDetail>('../../public/data/species/*.json', { eager: true, import: 'default' })
const index = Object.values(indexModules)[0]

describe.skipIf(!index)('the title table against the real dataset', () => {
  it('has looked at every place of every game (run `npm run bulbapedia:titles` after a data build)', () => {
    const sets = table.sets as Record<string, Record<string, string>>
    const unlinked = table.unlinked as Record<string, string[]>
    const missing = new Set<string>()
    for (const detail of Object.values(detailModules)) {
      for (const form of Object.values(detail.forms)) {
        for (const row of form.rows) {
          const place = row.l === undefined ? undefined : detail.strings[row.l]
          if (place === undefined) continue
          for (const idx of row.g) {
            const set = wikiSetOf(index!.games[idx] ?? '')
            if (!set) continue
            if (!Object.hasOwn(sets[set.id] ?? {}, place) && !(unlinked[set.id] ?? []).includes(place)) missing.add(`${set.id} ${place}`)
          }
        }
      }
    }
    expect([...missing]).toEqual([])
  })
})
