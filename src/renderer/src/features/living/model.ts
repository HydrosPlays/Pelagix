/**
 * The Living Dex page as data: boxes of thirty slots, what "filled" means in each mode, how the
 * slots are laid out on screen in both views, and where an arrow key leads. Pure functions; the
 * components only draw what comes out of here.
 */

import type { CatchEntry, DexRules } from '@shared/save-types'
import { t, type MessageKey } from '@renderer/i18n/runtime'
import { gameShortName } from '@renderer/i18n/terms'
import type { Dex } from '@renderer/lib/data'
import { dexNo } from '@renderer/lib/format'
import { debutGenerationsOf } from '@renderer/domain/debut'
import { gameOfSection, OTHER_SECTION, pokedexName, sectionsOf, type DexSection } from '@renderer/domain/gamedex'
import { matchRulePreset, RULE_KEYS, RULE_PRESETS, type Collection, type LivingSlot } from '@renderer/domain/slots'
import { offsetsOf } from './rows'

// ---------------------------------------------------------------- modes, views

/** `normal`: any entry fills a slot. `shiny`: only a shiny entry does, and the renders are the shiny ones. */
export type LivingMode = 'normal' | 'shiny'
/** `boxes`: thirty to a box, like Pokémon HOME. `list`: one continuous grid with generation dividers. */
export type LivingView = 'boxes' | 'list'

export const BOX_SIZE = 30
export const BOX_COLS = 6
export const BOX_ROWS = 5

/** The slots that count as caught in a mode. */
export function filledIn(collection: Pick<Collection, 'caught' | 'caughtShiny'>, mode: LivingMode): ReadonlySet<string> {
  return mode === 'shiny' ? collection.caughtShiny : collection.caught
}

// ---------------------------------------------------------------- boxes

export interface BoxModel {
  /** 0-based position; the box is labelled `index + 1`. */
  index: number
  /** Index of its first slot in `Collection.slots`. */
  start: number
  slots: readonly LivingSlot[]
  /** National dex numbers of its first and last slot. */
  firstDex: number
  lastDex: number
  /** The number on its label: boxes count from 1 in every section of a game view (`index + 1` otherwise). */
  no: number
  /** Index of its section in `sectionsOf(slots)`; -1 when the slots have no sections. */
  section: number
  /** Heading of that section, in the active language (read on each use). */
  readonly sectionTitle?: string
  /** That section. */
  sectionRef?: DexSection
  /** In a section: places of its first and last slot there, from 1 (the section runs in the game's Pokédex order, not National order). */
  positions?: readonly [number, number]
  /** In debut-generation order (see domain/debut): the debut generations of its first and last slot. */
  gens?: readonly [number, number]
}

const boxCache = new WeakMap<readonly LivingSlot[], BoxModel[]>()

/**
 * The slots cut into boxes of thirty, in order. In a game view with sections every section starts
 * a new box and numbers its boxes from 1. Cached per slot list.
 */
export function buildBoxes(slots: readonly LivingSlot[]): BoxModel[] {
  let boxes = boxCache.get(slots)
  if (!boxes) {
    boxes = []
    const sections = sectionsOf(slots)
    const debut = debutGenerationsOf(slots)
    const spans: ReadonlyArray<{ start: number; count: number }> = sections.length > 0 ? sections : [{ start: 0, count: slots.length }]
    for (const [s, span] of spans.entries()) {
      const section = sections[s]
      for (let start = span.start; start < span.start + span.count; start += BOX_SIZE) {
        const own = slots.slice(start, Math.min(start + BOX_SIZE, span.start + span.count))
        const from = start - span.start
        const box: BoxModel = {
          index: boxes.length,
          start,
          slots: own,
          firstDex: own[0]?.species ?? 0,
          lastDex: own[own.length - 1]?.species ?? 0,
          no: from / BOX_SIZE + 1,
          section: section ? s : -1,
          ...(debut && own.length > 0 && { gens: [debut[start] ?? 0, debut[start + own.length - 1] ?? 0] as const }),
          ...(section && { sectionRef: section, positions: [from + 1, from + own.length] as const })
        }
        // A getter: the boxes are cached and outlive a language switch.
        if (section) Object.defineProperty(box, 'sectionTitle', { enumerable: true, get: () => section.title })
        boxes.push(box)
      }
    }
    boxCache.set(slots, boxes)
  }
  return boxes
}

/** Index of the box holding slot `index`; -1 when there is none. */
export function boxIndexAt(boxes: readonly Pick<BoxModel, 'start' | 'slots'>[], index: number): number {
  let lo = 0
  let hi = boxes.length - 1
  while (lo <= hi) {
    const mid = (lo + hi) >> 1
    const box = boxes[mid]
    if (!box) return -1
    if (index < box.start) hi = mid - 1
    else if (index >= box.start + box.slots.length) lo = mid + 1
    else return mid
  }
  return -1
}

/** The three wordings of a sentence that names a box: on its own, in a Pokédex section, in the "other Pokémon" section. */
export interface BoxTextKeys {
  /** Placeholder {number}. */
  plain: MessageKey
  /** Placeholders {number} and {dex}. */
  dex: MessageKey
  /** Placeholders {number} and {game}. */
  other: MessageKey
}

/** A text that names a box, in the wording that fits where the box is. */
export function boxText(box: Pick<BoxModel, 'no' | 'sectionTitle' | 'sectionRef'>, keys: BoxTextKeys): string {
  const section = box.sectionRef
  if (section?.id === OTHER_SECTION) return t(keys.other, { number: box.no, game: gameShortName(gameOfSection(section) ?? '') })
  if (section) return t(keys.dex, { number: box.no, dex: pokedexName(section.id) })
  return box.sectionTitle === undefined ? t(keys.plain, { number: box.no }) : t(keys.dex, { number: box.no, dex: box.sectionTitle })
}

const BOX_NAME: BoxTextKeys = { plain: 'living.box.name', dex: 'living.box.nameOfDex', other: 'living.box.nameOfOther' }

/** "Box 3", or "Box 3 of the Isle of Armor Pokédex" where the boxes are numbered per section. */
export function boxName(box: Pick<BoxModel, 'no' | 'sectionTitle' | 'sectionRef'>): string {
  return boxText(box, BOX_NAME)
}

const indexCache = new WeakMap<readonly LivingSlot[], Map<string, number>>()

/** Position of every slot in the list, by slot key. Cached per slot list. */
export function slotIndexByKey(slots: readonly LivingSlot[]): ReadonlyMap<string, number> {
  let index = indexCache.get(slots)
  if (!index) {
    index = new Map(slots.map((slot, i) => [slot.key, i]))
    indexCache.set(slots, index)
  }
  return index
}

/**
 * "#0001 – #0030", or one number when the whole box is one species. In a section: the places it
 * holds there, "31 – 60". In debut-generation order: the generations it holds, "Gen I" or "Gen I – II".
 */
export function boxRange(box: Pick<BoxModel, 'firstDex' | 'lastDex' | 'positions' | 'gens'>): string {
  if (box.gens) {
    const [first, last] = box.gens
    return first === last ? t('living.box.gen', { gen: romanNumeral(first) }) : t('living.box.genSpan', { first: romanNumeral(first), last: romanNumeral(last) })
  }
  if (box.positions) return box.positions[0] === box.positions[1] ? String(box.positions[0]) : `${box.positions[0]} – ${box.positions[1]}`
  return box.firstDex === box.lastDex ? dexNo(box.firstDex) : `${dexNo(box.firstDex)} – ${dexNo(box.lastDex)}`
}

// ---------------------------------------------------------------- generations

export interface GenSpan {
  gen: number
  /** Index of the generation's first slot, and how many slots follow it. */
  start: number
  count: number
}

const genCache = new WeakMap<readonly LivingSlot[], { dex: Dex; gens: Uint8Array; spans: GenSpan[] }>()

function genIndex(dex: Dex, slots: readonly LivingSlot[]): { gens: Uint8Array; spans: GenSpan[] } {
  const hit = genCache.get(slots)
  if (hit && hit.dex === dex) return hit
  const gens = new Uint8Array(slots.length)
  const spans: GenSpan[] = []
  // A list in debut-generation order goes by the generation of each form, not of each species.
  const debut = debutGenerationsOf(slots)
  slots.forEach((slot, i) => {
    const gen = debut ? (debut[i] ?? 0) : (dex.species(slot.species)?.gen ?? 0)
    gens[i] = gen
    const last = spans[spans.length - 1]
    if (last && last.gen === gen) last.count++
    else spans.push({ gen, start: i, count: 1 })
  })
  const value = { dex, gens, spans }
  genCache.set(slots, value)
  return value
}

/** Debut generation of every slot's species (of its form, in debut-generation order; 0 when the dataset does not say), by slot index. */
export function slotGenerations(dex: Dex, slots: readonly LivingSlot[]): Uint8Array {
  return genIndex(dex, slots).gens
}

/** Runs of consecutive slots of one generation, in slot order. */
export function generationSpans(dex: Dex, slots: readonly LivingSlot[]): readonly GenSpan[] {
  return genIndex(dex, slots).spans
}

const ROMAN = ['', 'I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII', 'IX', 'X', 'XI', 'XII']

/** "IV" for 4; the plain number beyond what the table knows. */
export function romanNumeral(n: number): string {
  return ROMAN[n] ?? String(n)
}

// ---------------------------------------------------------------- stats

export interface GenStat {
  gen: number
  /** Index of the generation's first slot. */
  start: number
  slots: number
  filled: number
}

export interface LivingStats {
  slots: number
  filled: number
  /** Filled slots per box, by box index. */
  boxFilled: number[]
  boxesComplete: number
  /** One entry per generation, ascending. */
  gens: GenStat[]
  /** One entry per section of a game view (see `sectionsOf`), in order; empty without sections. */
  sections: { slots: number; filled: number }[]
}

/** Completion per box and per generation for a set of filled slot keys. */
export function computeStats(dex: Dex, slots: readonly LivingSlot[], filled: ReadonlySet<string>): LivingStats {
  const boxes = buildBoxes(slots)
  const gens = slotGenerations(dex, slots)
  const boxFilled = boxes.map((box) => box.slots.reduce((n, slot) => n + (filled.has(slot.key) ? 1 : 0), 0))
  const sections = sectionsOf(slots).map((span) => {
    let n = 0
    for (let i = span.start; i < span.start + span.count; i++) if (filled.has(slots[i]?.key ?? '')) n++
    return { slots: span.count, filled: n }
  })
  const byGen = new Map<number, GenStat>()
  let total = 0
  slots.forEach((slot, i) => {
    const gen = gens[i] ?? 0
    let stat = byGen.get(gen)
    if (!stat) byGen.set(gen, (stat = { gen, start: i, slots: 0, filled: 0 }))
    stat.slots++
    if (!filled.has(slot.key)) return
    total++
    stat.filled++
  })
  return {
    slots: slots.length,
    filled: total,
    boxFilled,
    boxesComplete: boxes.reduce((n, box) => n + (boxFilled[box.index] === box.slots.length ? 1 : 0), 0),
    gens: [...byGen.values()].sort((a, b) => a.gen - b.gen),
    sections
  }
}

// ---------------------------------------------------------------- one slot

export interface SlotInfo {
  filled: boolean
  /** Entries that count in this mode (all of them, or only the shiny ones). */
  count: number
  /** Ball of the newest of those entries, when it has one. */
  ball: number | undefined
  /** Every entry in the slot, whatever the mode. */
  total: number
  /** The slot also holds a shiny (only interesting in normal mode). */
  hasShiny: boolean
}

const NO_ENTRIES: readonly CatchEntry[] = Object.freeze([])
const EMPTY_SLOT: SlotInfo = Object.freeze({ filled: false, count: 0, ball: undefined, total: 0, hasShiny: false })

/** What a slot shows on the grid: whether it counts as caught in this mode, how many entries, and the newest ball. */
export function slotInfo(collection: Pick<Collection, 'bySlot'>, key: string, mode: LivingMode): SlotInfo {
  const entries = collection.bySlot.get(key)
  if (!entries || entries.length === 0) return EMPTY_SLOT
  let count = 0
  let hasShiny = false
  let newest: CatchEntry | undefined
  for (const entry of entries) {
    if (entry.shiny) hasShiny = true
    if (mode === 'shiny' && !entry.shiny) continue
    count++
    if (!newest || entry.createdAt >= newest.createdAt) newest = entry
  }
  return { filled: count > 0, count, ball: newest?.ball, total: entries.length, hasShiny }
}

/** The entries of a slot, newest first. In shiny mode the shiny ones lead, since they are what fills the slot. */
export function slotEntries(collection: Pick<Collection, 'bySlot'>, key: string, mode: LivingMode): CatchEntry[] {
  const entries = collection.bySlot.get(key) ?? NO_ENTRIES
  return [...entries].sort((a, b) => (mode === 'shiny' ? Number(b.shiny) - Number(a.shiny) : 0) || (a.createdAt < b.createdAt ? 1 : a.createdAt > b.createdAt ? -1 : 0))
}

/** The corner marker that tells look-alike slots apart. */
export type SlotMarker = 'male' | 'female' | 'gmax' | 'variant'

export function slotMarker(slot: Pick<LivingSlot, 'gmax' | 'variant' | 'gender'>): SlotMarker | null {
  if (slot.gmax) return 'gmax'
  if (slot.variant !== undefined) return 'variant'
  if (slot.gender === 'm') return 'male'
  if (slot.gender === 'f') return 'female'
  return null
}

/** One line on where a slot stands: "Caught · 3 entries", "Not caught yet", "No shiny yet · 2 regular entries". */
export function slotStatus(info: SlotInfo, mode: LivingMode): string {
  if (mode === 'shiny') {
    if (info.filled) return info.count > 1 ? t('living.status.shinyCaughtCount', { count: info.count }) : t('living.status.shinyCaught')
    return info.total > 0 ? t('living.status.noShinyRegular', { count: info.total }) : t('living.status.noShiny')
  }
  if (!info.filled) return t('living.status.missing')
  return info.count > 1 ? t('living.status.caughtCount', { count: info.count }) : t('living.status.caught')
}

// ---------------------------------------------------------------- rules line

/** Stable text key of a rule set, for noticing that the rules changed between visits. */
export function rulesKey(rules: DexRules): string {
  return RULE_KEYS.map((k) => (rules[k] ? '1' : '0')).join('')
}

/** "Forms preset", "Completionist preset", or "Custom rules" for a mix of the user's own. */
export function rulesLabel(rules: DexRules): string {
  const preset = matchRulePreset(rules)
  return preset ? t('living.rules.preset', { preset: RULE_PRESETS[preset].label }) : t('living.rules.custom')
}

/** "Forms preset · 1,367 slots"; with the short name of a game, "... slots obtainable in Sword". */
export function rulesLine(rules: DexRules, slots: number, game?: string): string {
  if (game !== undefined) return t('living.rules.lineInGame', { rules: rulesLabel(rules), count: slots, game })
  return t('living.rules.line', { rules: rulesLabel(rules), count: slots })
}

// ---------------------------------------------------------------- layout

export const BOX_GAP = 16
export const BOX_PAD = 10
/** The box's header: its name, range, count and fill line. */
export const BOX_HEAD = 42
export const BOX_BORDER = 1
export const CELL_GAP = 6
/** Narrowest box: six tiles of about 58 px. */
export const MIN_BOX_WIDTH = 400
export const MAX_BOXES_PER_ROW = 4
/** Largest tile of the box view: a box alone in a narrow column stays a box, not a wall of renders. */
export const MAX_BOX_CELL = 80

export const LIST_GAP = 8
export const LIST_MIN_CELL = 72
/** The list view's tiles carry their dex number inside, as the boxes do: no caption line under them. */
export const LIST_CAPTION = 0
export const DIVIDER_HEIGHT = 46

export interface BoxMetrics {
  perRow: number
  /** Width of the space each box gets; the box itself is narrower when its tiles reach `MAX_BOX_CELL` (`boxSpan`). */
  boxWidth: number
  /** Side of one slot cell, px (whole pixels, so renders stay crisp). */
  cell: number
  boxHeight: number
}

/** How many boxes fit side by side in `width`, and the sizes that follow from it. */
export function boxMetrics(width: number): BoxMetrics {
  const perRow = Math.max(1, Math.min(MAX_BOXES_PER_ROW, Math.floor((width + BOX_GAP) / (MIN_BOX_WIDTH + BOX_GAP))))
  const boxWidth = (width - BOX_GAP * (perRow - 1)) / perRow
  const inner = boxWidth - 2 * (BOX_PAD + BOX_BORDER)
  const cell = Math.max(24, Math.min(MAX_BOX_CELL, Math.floor((inner - CELL_GAP * (BOX_COLS - 1)) / BOX_COLS)))
  const boxHeight = 2 * (BOX_PAD + BOX_BORDER) + BOX_HEAD + BOX_ROWS * cell + (BOX_ROWS - 1) * CELL_GAP
  return { perRow, boxWidth, cell, boxHeight }
}

/** Width of one box drawn with `cell`-sized tiles: what the box view's columns are. */
export function boxSpan(cell: number): number {
  return 2 * (BOX_PAD + BOX_BORDER) + BOX_COLS * cell + (BOX_COLS - 1) * CELL_GAP
}

export interface ListMetrics {
  cols: number
  cell: number
  /** Height of one line of tiles. */
  lineHeight: number
}

export function listMetrics(width: number): ListMetrics {
  const cols = Math.max(1, Math.floor((width + LIST_GAP) / (LIST_MIN_CELL + LIST_GAP)))
  const cell = Math.max(24, Math.floor((width - LIST_GAP * (cols - 1)) / cols))
  return { cols, cell, lineHeight: cell + LIST_CAPTION }
}

export type LivingRow =
  | { kind: 'boxes'; key: string; height: number; boxes: readonly BoxModel[] }
  | { kind: 'divider'; key: string; height: number; gen: number }
  /** Heading of one section of a game view; `section` indexes `sectionsOf(slots)`. */
  | { kind: 'section'; key: string; height: number; section: number }
  | { kind: 'slots'; key: string; height: number; indices: readonly number[] }

export interface LivingLayout {
  view: LivingView
  rows: readonly LivingRow[]
  /** Row tops and the total height (see rows.ts). */
  offsets: readonly number[]
  /**
   * The slots as they sit on screen, line by line, left to right: what the arrow keys walk.
   * In the box view a line runs across every box of a row.
   */
  lines: ReadonlyArray<readonly number[]>
  /** Per slot index: its line, its column in that line, and the row that draws it. -1 when the slot is not shown. */
  lineOf: Int32Array
  colOf: Int32Array
  rowOf: Int32Array
  /** Every shown slot in dex order: what "previous" and "next" walk. */
  order: readonly number[]
}

function emptyIndex(size: number): Int32Array {
  return new Int32Array(size).fill(-1)
}

/**
 * Box view. `showBox` hides whole boxes (a complete one under "Missing only"); the slots of a
 * shown box always keep their place, so a box on screen matches the box in the game.
 */
export function layoutBoxes(slots: readonly LivingSlot[], metrics: BoxMetrics, showBox: (box: BoxModel) => boolean = () => true): LivingLayout {
  const shown = buildBoxes(slots).filter(showBox)
  const rows: LivingRow[] = []
  const lines: number[][] = []
  const lineOf = emptyIndex(slots.length)
  const colOf = emptyIndex(slots.length)
  const rowOf = emptyIndex(slots.length)
  const order: number[] = []

  // In a game view with sections each section has its heading and its own rows of boxes.
  const sections = sectionsOf(slots)
  const runs = sections.length > 0 ? sections.map((_, s) => shown.filter((box) => box.section === s)) : [shown]
  for (const [s, run] of runs.entries()) {
    if (run.length === 0) continue
    if (sections.length > 0) rows.push({ kind: 'section', key: `section-${sections[s]?.id ?? s}`, height: DIVIDER_HEIGHT, section: s })
    for (let i = 0; i < run.length; i += metrics.perRow) {
      const group = run.slice(i, i + metrics.perRow)
      const row = rows.length
      rows.push({ kind: 'boxes', key: `boxes-${group[0]?.index ?? i}`, height: metrics.boxHeight, boxes: group })
      for (let r = 0; r < BOX_ROWS; r++) {
        const line: number[] = []
        for (const box of group) {
          for (let c = 0; c < BOX_COLS; c++) {
            const local = r * BOX_COLS + c
            if (local >= box.slots.length) break
            const index = box.start + local
            lineOf[index] = lines.length
            colOf[index] = line.length
            rowOf[index] = row
            line.push(index)
          }
        }
        if (line.length > 0) lines.push(line)
      }
      for (const box of group) for (let k = 0; k < box.slots.length; k++) order.push(box.start + k)
    }
  }
  return { view: 'boxes', rows, offsets: offsetsOf(rows.map((r) => r.height), BOX_GAP), lines, lineOf, colOf, rowOf, order }
}

/** List view: every shown slot in one grid, with a divider row ahead of each generation that has any (ahead of each section, in a game view that has them). */
export function layoutList(slots: readonly LivingSlot[], spans: readonly GenSpan[], metrics: ListMetrics, showSlot: (index: number) => boolean = () => true): LivingLayout {
  const rows: LivingRow[] = []
  const lines: number[][] = []
  const lineOf = emptyIndex(slots.length)
  const colOf = emptyIndex(slots.length)
  const rowOf = emptyIndex(slots.length)
  const order: number[] = []
  const sections = sectionsOf(slots)

  for (const [s, span] of (sections.length > 0 ? sections : spans).entries()) {
    const indices: number[] = []
    for (let i = span.start; i < span.start + span.count; i++) if (showSlot(i)) indices.push(i)
    if (indices.length === 0) continue
    if ('gen' in span) rows.push({ kind: 'divider', key: `gen-${span.gen}-${span.start}`, height: DIVIDER_HEIGHT, gen: span.gen })
    else rows.push({ kind: 'section', key: `section-${span.id}`, height: DIVIDER_HEIGHT, section: s })
    for (let i = 0; i < indices.length; i += metrics.cols) {
      const line = indices.slice(i, i + metrics.cols)
      line.forEach((index, col) => {
        lineOf[index] = lines.length
        colOf[index] = col
        rowOf[index] = rows.length
        order.push(index)
      })
      lines.push(line)
      rows.push({ kind: 'slots', key: `slots-${line[0]}`, height: metrics.lineHeight, indices: line })
    }
  }
  return { view: 'list', rows, offsets: offsetsOf(rows.map((r) => r.height), LIST_GAP), lines, lineOf, colOf, rowOf, order }
}

// ---------------------------------------------------------------- keyboard

export type MoveKey = 'ArrowLeft' | 'ArrowRight' | 'ArrowUp' | 'ArrowDown' | 'Home' | 'End' | 'PageUp' | 'PageDown'

export const MOVE_KEYS: ReadonlySet<string> = new Set<MoveKey>(['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'])

/**
 * Where a key press takes the focus from slot `from`. Arrows move the way they point (left and
 * right wrap to the neighbouring line), Home / End go to the ends of the line or, with Ctrl, of
 * everything, PageUp / PageDown jump a box height. Returns `from` when there is nowhere to go and
 * the first shown slot when `from` itself is not on screen; -1 when nothing is shown.
 */
export function moveFocus(layout: Pick<LivingLayout, 'lines' | 'lineOf' | 'colOf'>, from: number, key: MoveKey, ctrl = false): number {
  const { lines, lineOf, colOf } = layout
  if (lines.length === 0) return -1
  const lineIndex = lineOf[from] ?? -1
  const first = lines[0]?.[0] ?? -1
  if (lineIndex < 0) return first
  const line = lines[lineIndex] ?? []
  const col = colOf[from] ?? 0
  const at = (l: number, c: number): number => {
    const target = lines[Math.max(0, Math.min(lines.length - 1, l))] ?? line
    return target[Math.max(0, Math.min(target.length - 1, c))] ?? from
  }
  const lastLine = lines[lines.length - 1] ?? line

  switch (key) {
    case 'ArrowRight':
      if (col + 1 < line.length) return at(lineIndex, col + 1)
      return lineIndex + 1 < lines.length ? at(lineIndex + 1, 0) : from
    case 'ArrowLeft':
      if (col > 0) return at(lineIndex, col - 1)
      return lineIndex > 0 ? at(lineIndex - 1, Number.MAX_SAFE_INTEGER) : from
    case 'ArrowDown':
      return lineIndex + 1 < lines.length ? at(lineIndex + 1, col) : from
    case 'ArrowUp':
      return lineIndex > 0 ? at(lineIndex - 1, col) : from
    case 'Home':
      return ctrl ? first : at(lineIndex, 0)
    case 'End':
      return ctrl ? (lastLine[lastLine.length - 1] ?? from) : at(lineIndex, Number.MAX_SAFE_INTEGER)
    case 'PageDown':
      return at(lineIndex + BOX_ROWS, col)
    case 'PageUp':
      return at(lineIndex - BOX_ROWS, col)
  }
}

/** The slot `step` places before or after `from` among the shown slots, or -1 at either end. */
export function neighbour(order: readonly number[], from: number, step: 1 | -1): number {
  const at = order.indexOf(from)
  if (at < 0) return -1
  return order[at + step] ?? -1
}

// ---------------------------------------------------------------- accessible names

/** "#0025 Pikachu ♀" - how a slot is announced and titled everywhere on the page. */
export function slotTitle(slot: Pick<LivingSlot, 'species' | 'label'>): string {
  return `${dexNo(slot.species)} ${slot.label}`
}

// ---------------------------------------------------------------- the selected slot and paging boxes

const COLUMN_LETTERS = 'ABCDEF'

/** "B3": the slot's column (A–F) and row (1–5) in its box, the way the projector panel names its place. */
export function cellCode(box: Pick<BoxModel, 'start'>, index: number): string {
  const local = Math.max(0, index - box.start)
  return `${COLUMN_LETTERS[local % BOX_COLS] ?? '?'}${Math.floor(local / BOX_COLS) + 1}`
}

/** The box has at least one slot on screen in this layout (a filter can hide whole boxes, or every slot of one). */
export function boxShown(layout: Pick<LivingLayout, 'rowOf'>, box: Pick<BoxModel, 'start' | 'slots'>): boolean {
  for (let i = box.start; i < box.start + box.slots.length; i++) if ((layout.rowOf[i] ?? -1) >= 0) return true
  return false
}

/**
 * Paging through the boxes (the jog wheel, the box picker): the slot to select in the next box
 * that has anything shown, `step` boxes on from the one holding `from`. The selection keeps its
 * place in the box (same row and column) where that slot is shown, as the cursor does in the game's
 * boxes; else it takes the box's first shown slot. From no selection (-1), the first or last box.
 * -1 when there is no such box.
 */
export function pageBox(layout: Pick<LivingLayout, 'rowOf'>, boxes: readonly Pick<BoxModel, 'start' | 'slots'>[], from: number, step: 1 | -1): number {
  const at = from >= 0 ? boxIndexAt(boxes, from) : -1
  for (let b = at < 0 ? (step > 0 ? 0 : boxes.length - 1) : at + step; b >= 0 && b < boxes.length; b += step) {
    const target = slotInBox(layout, boxes, b, from)
    if (target >= 0) return target
  }
  return -1
}

/** The slot to select when a box is picked: the selection's place in it when shown there, else its first shown slot. -1 when nothing of it is shown. */
export function slotInBox(layout: Pick<LivingLayout, 'rowOf'>, boxes: readonly Pick<BoxModel, 'start' | 'slots'>[], boxIndex: number, from: number): number {
  const box = boxes[boxIndex]
  if (!box || !boxShown(layout, box)) return -1
  const at = from >= 0 ? boxIndexAt(boxes, from) : -1
  const local = at >= 0 ? from - (boxes[at]?.start ?? 0) : 0
  const same = box.start + Math.min(local, box.slots.length - 1)
  if ((layout.rowOf[same] ?? -1) >= 0) return same
  for (let i = box.start; i < box.start + box.slots.length; i++) if ((layout.rowOf[i] ?? -1) >= 0) return i
  return -1
}

/** How full a box is, in the three steps the box picker draws: nothing yet, some, every slot. */
export type BoxFill = 'empty' | 'partial' | 'complete'

export function boxFill(filled: number, size: number): BoxFill {
  if (size > 0 && filled >= size) return 'complete'
  return filled > 0 ? 'partial' : 'empty'
}
