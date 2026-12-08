/**
 * Finds the Bulbapedia page of every place in the datasets and writes the table the app links
 * with: src/shared/bulbapedia-titles.json.
 *
 *   node tools/bulbapedia/titles.ts [--offline] [--dry-run] [--report <file.json>]
 *
 * For each place and set of games (WIKI_SETS) it builds the candidate titles (rules.ts), asks the
 * wiki's API about them in batches of 50 (first the title the rules prefer, then the other
 * candidates of the places that one did not settle), follows redirects to the page itself, and
 * keeps the first candidate that is a real page (not a disambiguation page) filed under the games'
 * own location category, else under the region's. A place without such a page gets no link.
 *
 * Bulbapedia sits behind Cloudflare, which answered this script's requests with a "Just a
 * moment..." challenge in December 2026; the committed table was then written with --offline.
 *
 * Only bulbapedia.bulbagarden.net/w/api.php is contacted, read-only, with a pause between batches.
 * If the wiki answers with anything but API data (a block, a challenge page, an error), the run
 * stops and writes nothing: it never tries to get past such a page.
 *
 * --offline   asks the wiki nothing: each place gets the first title of its rules when the rules
 *             vouch for it, and no link otherwise. The table then says it was not checked.
 * --dry-run   writes no table.
 * --report    writes every verdict, with the titles tried, to a JSON file.
 *
 * Not part of `npm run data:build`: run it after the datasets change, then commit the table.
 */
import fs from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { BULBAPEDIA_ORIGIN, WIKI_SETS, wikiSetOf, type BulbapediaTitles, type WikiSet } from '../../src/shared/bulbapedia.ts'
import { candidateTitles, GAME_PLACES, type Candidates } from './rules.ts'
import { OUT_DIR, OUT_SPECIES_DIR, ROOT } from '../build-data/paths.ts'

const API = `${BULBAPEDIA_ORIGIN}/w/api.php`
const USER_AGENT = 'Pelagix-build-script'
const BATCH = 50
const PAUSE_MS = 1000
const TABLE_FILE = path.join(ROOT, 'src', 'shared', 'bulbapedia-titles.json')
const DISAMBIGUATION = 'Category:Disambiguation pages'

const setCategory = (set: WikiSet): string => `Category:${set.category} locations`
const regionCategory = (region: string): string => `Category:${region} locations`

/** Every category a verdict depends on; the API reports only these. */
const CATEGORIES = [...new Set([DISAMBIGUATION, ...WIKI_SETS.map(setCategory), ...WIKI_SETS.flatMap((s) => s.regions.map(regionCategory))])]

class Stop extends Error {}

// ---------------------------------------------------------------- the places in the datasets

interface Pair {
  set: WikiSet
  place: string
  games: Set<string>
}

interface DexFile {
  games: string[]
}

interface SpeciesFile {
  strings: string[]
  forms: Record<string, { rows: Array<{ g: number[]; l?: number }> }>
}

function readJson<T>(file: string): T {
  return JSON.parse(fs.readFileSync(file, 'utf8')) as T
}

/** Every place of every row, by set, and the places of the games that have exceptions of their own. */
function collectPairs(): { pairs: Pair[]; gamePairs: Array<{ game: string; place: string }> } {
  const dex = readJson<DexFile>(path.join(OUT_DIR, 'dex.json'))
  const pairs = new Map<string, Pair>()
  const gamePairs = new Map<string, { game: string; place: string }>()
  for (const file of fs.readdirSync(OUT_SPECIES_DIR).filter((f) => f.endsWith('.json'))) {
    const species = readJson<SpeciesFile>(path.join(OUT_SPECIES_DIR, file))
    for (const form of Object.values(species.forms)) {
      for (const row of form.rows) {
        const place = row.l === undefined ? undefined : species.strings[row.l]
        if (place === undefined) continue
        for (const idx of row.g) {
          const gameId = dex.games[idx]
          const set = gameId === undefined ? undefined : wikiSetOf(gameId)
          if (!set || gameId === undefined) continue
          const key = `${set.id}|${place}`
          let pair = pairs.get(key)
          if (!pair) pairs.set(key, (pair = { set, place, games: new Set() }))
          pair.games.add(gameId)
          if (GAME_PLACES[gameId]?.[place] !== undefined) gamePairs.set(`${gameId}|${place}`, { game: gameId, place })
        }
      }
    }
  }
  const sorted = [...pairs.values()].sort((a, b) => WIKI_SETS.indexOf(a.set) - WIKI_SETS.indexOf(b.set) || a.place.localeCompare(b.place, 'en'))
  return { pairs: sorted, gamePairs: [...gamePairs.values()] }
}

// ---------------------------------------------------------------- the wiki

interface PageInfo {
  /** The page a title leads to, after normalisation and redirects. */
  title: string
  exists: boolean
  disambiguation: boolean
  categories: Set<string>
}

interface ApiPage {
  title: string
  missing?: boolean
  invalid?: boolean
  pageprops?: Record<string, string>
  categories?: Array<{ title: string }>
}

interface ApiResponse {
  error?: { code: string; info: string }
  continue?: Record<string, string>
  query?: {
    normalized?: Array<{ from: string; to: string }>
    redirects?: Array<{ from: string; to: string }>
    pages?: ApiPage[]
  }
}

async function call(params: URLSearchParams): Promise<ApiResponse> {
  for (let attempt = 1; ; attempt++) {
    const response = await fetch(`${API}?${params.toString()}`, { headers: { 'User-Agent': USER_AGENT, Accept: 'application/json' }, redirect: 'error' })
    const type = response.headers.get('content-type') ?? ''
    if (!response.ok || !type.includes('application/json')) {
      await response.body?.cancel()
      throw new Stop(`Bulbapedia answered HTTP ${response.status} (${type || 'no content type'}) instead of API data, which is how it turns automated requests away. Stopping; nothing was written. Run with --offline to write the table from the rules alone.`)
    }
    const body = (await response.json()) as ApiResponse
    // The wiki asks bots to wait while its database replicas lag behind; any other error is final.
    if (body.error?.code === 'maxlag' && attempt < 4) {
      const wait = Math.min(Math.max(Number(response.headers.get('retry-after') ?? '5') || 5, 1), 30)
      console.log(`  the wiki is busy, waiting ${wait} s`)
      await sleep(wait * 1000)
      continue
    }
    if (body.error) throw new Stop(`Bulbapedia API error ${body.error.code}: ${body.error.info}. Stopping; nothing was written.`)
    return body
  }
}

/** Looks up to 50 titles, following every continuation of the category lists. */
async function lookUp(titles: readonly string[]): Promise<Map<string, PageInfo>> {
  const base = {
    action: 'query',
    format: 'json',
    formatversion: '2',
    redirects: '1',
    prop: 'pageprops|categories',
    ppprop: 'disambiguation',
    clcategories: CATEGORIES.join('|'),
    cllimit: 'max',
    maxlag: '5',
    titles: titles.join('|')
  }
  const normalized = new Map<string, string>()
  const redirects = new Map<string, string>()
  const pages = new Map<string, PageInfo>()
  let next: Record<string, string> | undefined = {}
  while (next) {
    const body = await call(new URLSearchParams({ ...base, ...next }))
    for (const n of body.query?.normalized ?? []) normalized.set(n.from, n.to)
    for (const r of body.query?.redirects ?? []) redirects.set(r.from, r.to)
    for (const page of body.query?.pages ?? []) {
      const info = pages.get(page.title) ?? { title: page.title, exists: page.missing !== true && page.invalid !== true, disambiguation: false, categories: new Set<string>() }
      if (page.pageprops?.['disambiguation'] !== undefined) info.disambiguation = true
      for (const c of page.categories ?? []) info.categories.add(c.title)
      if (info.categories.has(DISAMBIGUATION)) info.disambiguation = true
      pages.set(page.title, info)
    }
    next = body.continue
    if (next) await sleep(PAUSE_MS)
  }
  const out = new Map<string, PageInfo>()
  for (const title of titles) {
    let target = normalized.get(title) ?? title
    for (let hops = 0; hops < 3 && redirects.has(target); hops++) target = redirects.get(target)!
    out.set(title, pages.get(target) ?? { title: target, exists: false, disambiguation: false, categories: new Set() })
  }
  return out
}

async function lookUpAll(titles: readonly string[]): Promise<Map<string, PageInfo>> {
  const out = new Map<string, PageInfo>()
  for (let i = 0; i < titles.length; i += BATCH) {
    const batch = titles.slice(i, i + BATCH)
    console.log(`  titles ${i + 1}-${i + batch.length} of ${titles.length}`)
    for (const [title, info] of await lookUp(batch)) out.set(title, info)
    if (i + BATCH < titles.length) await sleep(PAUSE_MS)
  }
  return out
}

// ---------------------------------------------------------------- verdicts

/**
 * game      the wiki files the page under the set's own location category
 * region    the wiki files it under one of the set's regions only
 * rules     not checked: the first title of the rules, which vouch for it (--offline)
 */
type Level = 'game' | 'region' | 'rules'

interface Verdict {
  /** Set id, or `GameDef.id` for a game's own exception. */
  key: string
  place: string
  games: string[]
  title: string | null
  level: Level | null
  /** Why there is no link. */
  reason?: 'not a place' | 'no page found' | 'rules unsure'
  tried: string[]
}

function judge(set: WikiSet, candidates: Candidates | null, pages: Map<string, PageInfo> | null): Pick<Verdict, 'title' | 'level' | 'reason' | 'tried'> {
  if (candidates === null) return { title: null, level: null, reason: 'not a place', tried: [] }
  const tried = candidates.titles
  if (pages === null) {
    return candidates.trusted ? { title: tried[0]!, level: 'rules', tried: tried.slice(0, 1) } : { title: null, level: null, reason: 'rules unsure', tried: [] }
  }
  // Titles not looked up (yet) are passed over: the first round asks only for the first ones.
  const real = tried.map((c) => pages.get(c)).filter((p): p is PageInfo => p !== undefined && p.exists && !p.disambiguation)
  const own = real.find((p) => p.categories.has(setCategory(set)))
  if (own) return { title: own.title, level: 'game', tried }
  const regional = real.find((p) => set.regions.some((r) => p.categories.has(regionCategory(r))))
  if (regional) return { title: regional.title, level: 'region', tried }
  return { title: null, level: null, reason: 'no page found', tried }
}

async function main(): Promise<void> {
  const offline = process.argv.includes('--offline')
  const dryRun = process.argv.includes('--dry-run')
  const reportAt = process.argv.indexOf('--report')
  const reportFile = reportAt >= 0 ? process.argv[reportAt + 1] : undefined
  if (reportAt >= 0 && !reportFile) throw new Stop('--report needs a file name')

  const { pairs, gamePairs } = collectPairs()
  console.log(`${pairs.length} places across ${WIKI_SETS.length} sets of games, ${gamePairs.length} exceptions for single games`)

  const candidates = new Map<Pair, Candidates | null>(pairs.map((pair) => [pair, candidateTitles(pair.set, pair.place)]))
  const gameCandidates = gamePairs.map((g) => ({ ...g, candidates: { titles: [GAME_PLACES[g.game]![g.place]!], trusted: true } as Candidates }))

  let pages: Map<string, PageInfo> | null = null
  if (!offline) {
    // First the title the rules prefer, then the other candidates of the places it did not settle.
    const first = new Set<string>()
    for (const c of candidates.values()) if (c) first.add(c.titles[0]!)
    for (const g of gameCandidates) first.add(g.candidates.titles[0]!)
    console.log(`Asking Bulbapedia about ${first.size} titles`)
    pages = await lookUpAll([...first].sort())
    const more = new Set<string>()
    for (const [pair, c] of candidates) {
      if (c === null || judge(pair.set, c, pages).level === 'game') continue
      for (const title of c.titles) if (!pages.has(title)) more.add(title)
    }
    if (more.size > 0) {
      console.log(`Asking about ${more.size} other titles for the places still open`)
      for (const [title, info] of await lookUpAll([...more].sort())) pages.set(title, info)
    }
  } else console.log('Offline: the titles are not checked against the wiki')

  const verdicts: Verdict[] = pairs.map((pair) => ({ key: pair.set.id, place: pair.place, games: [...pair.games], ...judge(pair.set, candidates.get(pair)!, pages) }))
  const gameVerdicts: Verdict[] = gameCandidates.map((g) => ({ key: g.game, place: g.place, games: [g.game], ...judge(wikiSetOf(g.game)!, g.candidates, pages) }))

  const table: BulbapediaTitles = {
    about: 'Bulbapedia page of each place in the datasets, by set of games (src/shared/bulbapedia.ts). Written by `npm run bulbapedia:titles` (tools/bulbapedia); change the rules there and run it again rather than editing this file. "checked" is the day the titles were checked against the wiki, null when they come from the rules alone.',
    checked: offline ? null : new Date().toISOString().slice(0, 10),
    sets: {},
    games: {},
    unlinked: {}
  }
  for (const v of verdicts) {
    if (v.title !== null) (table.sets[v.key] ??= {})[v.place] = v.title
    else (table.unlinked[v.key] ??= []).push(v.place)
  }
  for (const v of gameVerdicts) if (v.title !== null) (table.games[v.key] ??= {})[v.place] = v.title

  const count = (level: Level | null): number => verdicts.filter((v) => v.level === level).length
  const linked = verdicts.length - count(null)
  console.log(`\nLinked ${linked} of ${verdicts.length} places: ${count('game')} filed under their games, ${count('region')} under their region only, ${count('rules')} unchecked`)
  const unlinked = verdicts.filter((v) => v.title === null)
  console.log(`No link for ${unlinked.length}:`)
  for (const v of unlinked) console.log(`  ${v.key.padEnd(5)} ${v.place}  (${v.reason})`)
  const regional = verdicts.filter((v) => v.level === 'region')
  if (regional.length > 0) {
    console.log('Filed under their region but not their games, worth a look:')
    for (const v of regional) console.log(`  ${v.key.padEnd(5)} ${v.place} -> ${v.title}`)
  }
  for (const v of gameVerdicts) console.log(`Exception for ${v.key}: ${v.place} -> ${v.title ?? `no link (${v.reason})`}`)

  if (reportFile) fs.writeFileSync(reportFile, `${JSON.stringify({ checked: table.checked, verdicts, gameVerdicts }, null, 1)}\n`)
  if (dryRun) {
    console.log('\nDry run: the table was not written.')
    return
  }
  fs.writeFileSync(TABLE_FILE, `${JSON.stringify(table, null, 1)}\n`)
  console.log(`\nWrote ${path.relative(ROOT, TABLE_FILE)}`)
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error)
  // Not process.exit(): the HTTP client may still be closing its connection.
  process.exitCode = 1
})
