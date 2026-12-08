/**
 * Bulbapedia, the wiki the place names of the species page link to. Hand-kept; shared by the
 * tool that checks the page titles (tools/bulbapedia) and the app.
 *
 * Bulbapedia files each location under the games it appears in ("Category:Gold, Silver and
 * Crystal locations"), so the games are grouped here the same way. The page titles themselves are
 * in bulbapedia-titles.json, which `npm run bulbapedia:titles` writes after checking every one of
 * them against the wiki; the app only reads that table and never asks the wiki anything.
 *
 * Keep this file dependency-free and free of non-erasable TypeScript syntax (see games.ts).
 */

export const BULBAPEDIA_ORIGIN = 'https://bulbapedia.bulbagarden.net'

/** The section of a location page that lists its Pokémon. */
export const POKEMON_SECTION = 'Pokémon'

/** Games that Bulbapedia files under one location category. */
export interface WikiSet {
  /** Key of the set in bulbapedia-titles.json. */
  id: string
  /** Bulbapedia's name for the games, as in "Category:<category> locations". */
  category: string
  /** The regions whose places these games visit, home region first. */
  regions: readonly string[]
  /** `GameDef.id` of each game in the set. */
  games: readonly string[]
}

export const WIKI_SETS: readonly WikiSet[] = [
  { id: 'rby', category: 'Red, Blue and Yellow', regions: ['Kanto'], games: ['red', 'green', 'blue', 'yellow'] },
  { id: 'gsc', category: 'Gold, Silver and Crystal', regions: ['Johto', 'Kanto'], games: ['gold', 'silver', 'crystal'] },
  { id: 'rs', category: 'Ruby and Sapphire', regions: ['Hoenn'], games: ['ruby', 'sapphire'] },
  { id: 'colo', category: 'Colosseum', regions: ['Orre'], games: ['colosseum'] },
  { id: 'frlg', category: 'FireRed and LeafGreen', regions: ['Kanto'], games: ['firered', 'leafgreen'] },
  { id: 'e', category: 'Emerald', regions: ['Hoenn'], games: ['emerald'] },
  { id: 'xd', category: 'XD', regions: ['Orre'], games: ['xd'] },
  { id: 'dp', category: 'Diamond and Pearl', regions: ['Sinnoh'], games: ['diamond', 'pearl'] },
  { id: 'pt', category: 'Platinum', regions: ['Sinnoh'], games: ['platinum'] },
  { id: 'hgss', category: 'HeartGold and SoulSilver', regions: ['Johto', 'Kanto'], games: ['heartgold', 'soulsilver'] },
  { id: 'bw', category: 'Black and White', regions: ['Unova'], games: ['black', 'white'] },
  { id: 'b2w2', category: 'Black 2 and White 2', regions: ['Unova'], games: ['black2', 'white2'] },
  { id: 'xy', category: 'X and Y', regions: ['Kalos'], games: ['x', 'y'] },
  { id: 'oras', category: 'Omega Ruby and Alpha Sapphire', regions: ['Hoenn'], games: ['omegaruby', 'alphasapphire'] },
  { id: 'sm', category: 'Sun and Moon', regions: ['Alola'], games: ['sun', 'moon'] },
  { id: 'usum', category: 'Ultra Sun and Ultra Moon', regions: ['Alola'], games: ['ultrasun', 'ultramoon'] },
  { id: 'lgpe', category: "Let's Go, Pikachu! and Let's Go, Eevee!", regions: ['Kanto'], games: ['letsgopikachu', 'letsgoeevee'] },
  { id: 'swsh', category: 'Sword and Shield', regions: ['Galar'], games: ['sword', 'shield'] },
  { id: 'bdsp', category: 'Brilliant Diamond and Shining Pearl', regions: ['Sinnoh'], games: ['brilliantdiamond', 'shiningpearl'] },
  { id: 'pla', category: 'Legends: Arceus', regions: ['Hisui'], games: ['legendsarceus'] },
  { id: 'sv', category: 'Scarlet and Violet', regions: ['Paldea', 'Kitakami'], games: ['scarlet', 'violet'] },
  { id: 'za', category: 'Legends: Z-A', regions: ['Kalos'], games: ['legendsza'] }
]

const SET_BY_GAME: ReadonlyMap<string, WikiSet> = new Map(WIKI_SETS.flatMap((set) => set.games.map((game) => [game, set] as const)))

/** The set a game belongs to; none for the side products and services (Stadium, Box, GO, HOME). */
export function wikiSetOf(gameId: string): WikiSet | undefined {
  return SET_BY_GAME.get(gameId)
}

/** bulbapedia-titles.json */
export interface BulbapediaTitles {
  /** What the file is and how it is made. */
  about: string
  /** Day the titles were last checked against the wiki, ISO; null when they come from the rules alone. */
  checked: string | null
  /** Page title of each place, by set id and the place's English name in the datasets. */
  sets: Record<string, Record<string, string>>
  /** Places a set shares but whose page differs from game to game, by `GameDef.id`. Checked first. */
  games: Record<string, Record<string, string>>
  /** Places that were looked at and get no link: not a place, or no page could be established. */
  unlinked: Record<string, string[]>
}

const anchorOf = (section: string): string => (section === '' ? '' : `#${encodeURIComponent(section.replace(/ /g, '_'))}`)

/** Address of a wiki page, opened at a section: "Dark Cave" -> .../wiki/Dark_Cave#Pok%C3%A9mon. */
export function bulbapediaUrl(title: string, section: string = POKEMON_SECTION): string {
  const path = encodeURIComponent(title.replace(/ /g, '_')).replace(/%2F/g, '/')
  return `${BULBAPEDIA_ORIGIN}/wiki/${path}${anchorOf(section)}`
}

/**
 * Address that finds a page by its title through the wiki's search ("Go"): it opens the page itself
 * when one has that title, and the browser keeps the section across that redirect; otherwise it
 * lists the closest pages. For titles not checked against the wiki, so that one the rules got
 * wrong lands on search results instead of an empty page.
 */
export function bulbapediaSearchUrl(title: string, section: string = POKEMON_SECTION): string {
  const query = new URLSearchParams({ title: 'Special:Search', search: title, go: 'Go' }).toString()
  return `${BULBAPEDIA_ORIGIN}/w/index.php?${query}${anchorOf(section)}`
}
