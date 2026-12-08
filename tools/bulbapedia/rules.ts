/**
 * How a place in the datasets becomes a Bulbapedia page title: the rules, the hand-kept
 * exceptions, and the order in which the candidate titles are tried.
 *
 * `titles.ts` checks the candidates against the wiki and keeps the first one filed under the right
 * games. Without the wiki (`--offline`) it keeps the first candidate, and only when the rules are
 * sure of it (`trusted`); a place the rules are unsure of then gets no link.
 */
import type { WikiSet } from '../../src/shared/bulbapedia.ts'

/** A title for every set, or per set id ('*' for the others); null: never a link. */
type Choice = string | null | Readonly<Record<string, string | null>>

/** Marks a place whose page the rules cannot vouch for: no link unless the wiki confirms one. */
const UNSURE = '?'

const KANTO_VR = 'Victory Road (Kanto)'
const HOENN_VR = 'Victory Road (Hoenn)'
const SINNOH_VR = 'Victory Road (Sinnoh)'
const TERARIUM = 'Terarium'
const LUMIOSE = 'Lumiose City'

/**
 * Places the general rules get wrong or cannot know, by their name in the datasets. Names that
 * several regions share, buildings with a page of their own, names the wiki files under another
 * title, and the places that are not places at all.
 */
export const PLACES: Readonly<Record<string, Choice>> = {
  // ---- names several regions share
  'Victory Road': {
    rby: KANTO_VR, gsc: KANTO_VR, frlg: KANTO_VR, hgss: KANTO_VR, lgpe: KANTO_VR,
    rs: HOENN_VR, e: HOENN_VR, oras: HOENN_VR,
    dp: SINNOH_VR, pt: SINNOH_VR, bdsp: SINNOH_VR,
    // Black and White's Victory Road and Black 2 and White 2's are different places.
    bw: 'Victory Road (Black and White)', b2w2: 'Victory Road (Black 2 and White 2)',
    xy: 'Victory Road (Kalos)'
  },
  'Safari Zone': { rby: 'Kanto Safari Zone', frlg: 'Kanto Safari Zone', hgss: 'Johto Safari Zone', rs: 'Hoenn Safari Zone', e: 'Hoenn Safari Zone', oras: 'Hoenn Safari Zone' },
  'Pokémon League': { dp: 'Pokémon League (Sinnoh)', pt: 'Pokémon League (Sinnoh)', bdsp: 'Pokémon League (Sinnoh)', sv: 'Pokémon League (Paldea)' },
  'Battle Tower': { swsh: 'Battle Tower (Galar)' },
  'Battle Frontier': { e: 'Battle Frontier (Generation III)' },
  'Unknown Dungeon': { xy: 'Unknown Dungeon (Kalos)' },
  // The Nidoran and Machoke trades are in the Route 5 entrance of the Underground Path.
  'Underground Path': { frlg: 'Underground Path (Kanto Routes 5–6)' },
  'Route 5 (Underground Path)': 'Underground Path (Kanto Routes 5–6)',
  // Platinum's and the Crown Tundra's Regi ruins share their names; which page is which is unknown.
  'Iceberg Ruins': UNSURE,
  'Iron Ruins': UNSURE,
  'Rock Peak Ruins': UNSURE,
  // FireRed and LeafGreen's (Six Island) and Emerald's (Route 103) are two caves of one name.
  'Altering Cave': UNSURE,

  // ---- villain hideouts (Ruby and Sapphire call theirs "Hideout": see GAME_PLACES)
  Hideout: UNSURE,
  'Aqua Hideout': 'Team Aqua Hideout',
  'Magma Hideout': 'Magma Hideout (Jagged Pass)',
  // Omega Ruby's hideout may be filed with Ruby's or with Emerald's.
  'Team Magma Hideout': { oras: UNSURE },

  // ---- buildings whose own page lists their Pokémon
  'Celadon City (Game Corner)': 'Celadon Game Corner',
  'Goldenrod City (Game Corner)': 'Goldenrod Game Corner',
  'Mining Museum': 'Oreburgh Mining Museum',
  'Saffron City (Silph Co.)': 'Silph Co.',
  // The seven chambers are part of the Tanoby Ruins.
  'Dilford Chamber': 'Tanoby Ruins',
  'Liptoo Chamber': 'Tanoby Ruins',
  'Monean Chamber': 'Tanoby Ruins',
  'Rixy Chamber': 'Tanoby Ruins',
  'Scufib Chamber': 'Tanoby Ruins',
  'Viapois Chamber': 'Tanoby Ruins',
  'Weepth Chamber': 'Tanoby Ruins',

  // ---- other titles on the wiki
  'Tin Tower': 'Bell Tower',
  'Silver Cave': 'Mt. Silver Cave',
  'Mount Coronet': 'Mt. Coronet',
  'Underwater (Route 124)': 'Hoenn Route 124',
  'Underwater (Route 126)': 'Hoenn Route 126',
  'Acuity Cavern': { pla: 'Alabaster Icelands', '*': 'Lake Acuity' },
  'Valor Cavern': { pla: 'Crimson Mirelands', '*': 'Lake Valor' },
  'Verity Cavern': { pla: 'Obsidian Fieldlands', '*': 'Lake Verity' },
  'Motostoke Stadium': 'Motostoke',
  'Wedgehurst Station': 'Wedgehurst',

  // ---- Orre: parts of a bigger place, and names without a known page
  'Realgamtwr Dome': 'Realgam Tower',
  'Tower Colosseum': 'Realgam Tower',
  'The Under Subway': 'The Under',
  'Cave Poké Spot': 'Poké Spot',
  'Oasis Poké Spot': 'Poké Spot',
  'Rock Poké Spot': 'Poké Spot',
  Laboratory: UNSURE,
  "Mayor's House": UNSURE,
  "Miror's Hideout": UNSURE,

  // ---- Omega Ruby and Alpha Sapphire: the Mirage spots are all on one page
  'Mirage Cave': { oras: 'Mirage spot' },
  'Mirage Forest': { oras: 'Mirage spot' },
  'Mirage Island': { oras: 'Mirage spot' },
  'Mirage Mountain': { oras: 'Mirage spot' },
  'Crescent Isle': { oras: 'Mirage spot' },
  'Fabled Cave': { oras: 'Mirage spot' },
  'Gnarled Den': { oras: 'Mirage spot' },
  'Pathless Plain': { oras: 'Mirage spot' },
  'Trackless Forest': { oras: 'Mirage spot' },

  // ---- Legends: Arceus: places inside an area that the rules cannot place
  'Lava Dome Sanctum': 'Cobalt Coastlands',
  'Seaside Hollow': 'Cobalt Coastlands',
  'Snowpoint Temple': { pla: 'Alabaster Icelands', '*': 'Snowpoint Temple' },
  'Temple of Sinnoh': 'Coronet Highlands',
  'Turnback Cave': { pla: UNSURE, '*': 'Turnback Cave' },
  'Wayward Cave': { pla: UNSURE, '*': 'Wayward Cave' },

  // ---- Scarlet and Violet
  'Blueberry Academy (Terarium)': TERARIUM,
  'Canyon Biome': TERARIUM,
  'Coastal Biome': TERARIUM,
  'Polar Biome': TERARIUM,
  'Savanna Biome': TERARIUM,
  'Canyon Plaza': TERARIUM,
  'Central Plaza': TERARIUM,
  'Coastal Plaza': TERARIUM,
  'Polar Plaza': TERARIUM,
  'Savanna Plaza': TERARIUM,
  'Chargestone Cavern': { sv: TERARIUM },
  'Torchlit Labyrinth': TERARIUM,
  'Area Zero Underdepths': 'Area Zero',
  'Great Crater of Paldea': 'Area Zero',
  "Caph Squad's Base": UNSURE,
  "Navi Squad's Base": UNSURE,
  "Ruchbah Squad's Base": UNSURE,
  "Schedar Squad's Base": UNSURE,
  "Segin Squad's Base": UNSURE,
  'Loyalty Plaza': UNSURE,
  // Not places: raids all over a region.
  Paldea: null,
  Kitakami: null,

  // ---- the rest
  'Berry Fields': UNSURE,
  'Tower Summit': UNSURE,
  'Wild Area Station': UNSURE,
  // Not a place: the sky of Hoenn while soaring.
  'Soaring in the sky': null
}

/**
 * Places one set names alike that are different places in each of its games, by `GameDef.id`.
 * Ruby and Sapphire call both villain hideouts "Hideout"; each game has only its own.
 */
export const GAME_PLACES: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  ruby: { Hideout: 'Team Magma Hideout' },
  sapphire: { Hideout: 'Team Aqua Hideout' }
}

/** The five areas of Hisui. Bulbapedia lists every Pokémon of an area, with where in it, on the area's page. */
const HISUI_AREAS: ReadonlySet<string> = new Set(['Obsidian Fieldlands', 'Crimson Mirelands', 'Cobalt Coastlands', 'Coronet Highlands', 'Alabaster Icelands'])

/**
 * The hand-kept choice for a place in a set, when there is one. A name kept per set is unsure in
 * the sets it does not list: those are the names that mean different places in different games.
 */
function handKept(set: WikiSet, place: string): string | null | undefined {
  const choice = PLACES[place]
  if (choice === undefined || choice === null || typeof choice === 'string') return choice
  const own = choice[set.id]
  if (own !== undefined) return own
  const others = choice['*']
  return others !== undefined ? others : UNSURE
}

/** "Route 30" in a set: the region's numbered route ("Johto Route 30"). */
export function routeTitle(set: WikiSet, n: number): string {
  // Gold, Silver, Crystal, HeartGold and SoulSilver visit both regions: 1-28 are Kanto's routes.
  if (set.regions.includes('Johto')) return n <= 28 ? `Kanto Route ${n}` : `Johto Route ${n}`
  if (n >= 101 && n <= 134) return `Hoenn Route ${n}`
  if (n >= 201 && n <= 230) return `Sinnoh Route ${n}`
  return `${set.regions[0]} Route ${n}`
}

/** Titles one name may have on the wiki, for checking: region-qualified first, the bare name last. */
function variants(set: WikiSet, name: string): string[] {
  const route = /^Route (\d+)$/.exec(name)
  if (route) return [routeTitle(set, Number(route[1]))]
  return [...set.regions.map((r) => `${name} (${r})`), `${name} (${set.category})`, ...set.regions.map((r) => `${r} ${name}`), name]
}

export interface Candidates {
  /** Titles to check against the wiki, best first. */
  titles: string[]
  /** The rules vouch for the first title: it may be used without the wiki's word. */
  trusted: boolean
}

/**
 * The page titles a place in a set may have, best first; null for what is not a place.
 *
 *   Route 2 (Crystal)                   Kanto Route 2
 *   Route 22 (Détourner Way) (X, Y)     Kalos Route 22
 *   Rolling Fields (Wild Area)          Rolling Fields: every zone of Galar has its own page
 *   Aipom Hill (Cobalt Coastlands)      Cobalt Coastlands: the area's page has its Pokémon
 *   Hau'oli City (Beachfront)           Hau'oli City: the part in brackets is trimmed
 *   Vert Sector 1 (Legends: Z-A)        Lumiose City: everything but the Wild Zones is in it
 *   Dark Cave                           Dark Cave
 */
export function candidateTitles(set: WikiSet, place: string): Candidates | null {
  const name = place.trim()
  if (name === '') return null
  const out: string[] = []
  const add = (...titles: string[]): void => {
    for (const title of titles) if (!out.includes(title)) out.push(title)
  }
  const split = /^(.+?) \((.+)\)$/.exec(name)
  const outer = split ? split[1]! : name
  const inner = split ? split[2]! : undefined
  // Every other way to name it, for the wiki to pick from when the first one is not right.
  const alternatives = (): void => {
    if (split) add(name, ...variants(set, outer), ...variants(set, inner!))
    else add(...variants(set, name))
  }

  const hand = handKept(set, name)
  if (hand === null) return null
  if (hand !== undefined) {
    if (hand === UNSURE) {
      alternatives()
      return { titles: out, trusted: false }
    }
    add(hand)
    alternatives()
    return { titles: out, trusted: true }
  }

  const route = /^Route (\d+)$/.exec(outer)
  if (route) add(routeTitle(set, Number(route[1])))
  // "South Province (Area One)" is the name of the page itself.
  else if (/^(North|South|East|West) Province \(Area \w+\)$/.test(name)) add(name)
  else if (set.id === 'pla' && inner !== undefined && HISUI_AREAS.has(inner)) add(inner, outer)
  else if (set.id === 'za' && !/^Wild Zone \d+$/.test(name)) {
    // Legends: Z-A takes place in Lumiose City; its Hyperspace (Mega Dimension) is another matter.
    if (name.startsWith('Hyperspace ')) {
      alternatives()
      return { titles: out, trusted: false }
    }
    add(LUMIOSE)
  } else add(outer)
  alternatives()
  return { titles: out, trusted: true }
}

/** The hand-kept title of a place in one game, when its set's title would be wrong there. */
export function gamePlace(gameId: string, place: string): string | undefined {
  return GAME_PLACES[gameId]?.[place]
}
