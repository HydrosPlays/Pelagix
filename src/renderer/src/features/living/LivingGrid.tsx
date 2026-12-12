import { memo, useCallback, useEffect, useId, useImperativeHandle, useRef, type CSSProperties, type FocusEvent, type KeyboardEvent, type MouseEvent, type Ref, type SyntheticEvent } from 'react'
import { BallIcon, resolveGame } from '@renderer/components/pokemon'
import { Icon, Tooltip, cx } from '@renderer/components/ui'
import { sectionsOf } from '@renderer/domain/gamedex'
import { generationName } from '@renderer/domain/generation'
import { homeStatus, type HomeDex, type HomeState } from '@renderer/domain/home'
import type { Collection, LivingSlot } from '@renderer/domain/slots'
import { t, useT } from '@renderer/i18n'
import { gameIconUrl } from '@renderer/lib/assets'
import { isElectron } from '@renderer/lib/env'
import { dexNo, formatCount, ratio } from '@renderer/lib/format'
import { spriteFallbackUrl, spriteSizeFor, spriteUrl } from '@renderer/lib/sprites'
import { FloatingTip, useHoverTarget } from './HoverTip'
import {
  BOX_GAP, BOX_SIZE, LIST_GAP, MOVE_KEYS, boxIndexAt, boxRange, boxSpan, boxText, buildBoxes, moveFocus, slotInfo, slotMarker, slotStatus, slotTitle,
  type BoxModel, type GenStat, type LivingLayout, type LivingMode, type LivingRow, type LivingStats, type MoveKey, type SlotMarker
} from './model'
import { useRowWindow, type ScrollToRowOptions } from './windowing'

export interface LivingGridHandle {
  /** Scrolls the slot's row into view. False when the slot is not shown or nothing had to move. */
  scrollToSlot(index: number, options?: ScrollToRowOptions): boolean
  /** Moves keyboard focus onto the slot, scrolling it into view first unless `scroll` is false. */
  focusSlot(index: number, scroll?: boolean): void
  /** The slot's button, while its row is mounted. */
  slotElement(index: number): HTMLElement | null
  /** The panel of a box, while its row is mounted. */
  boxElement(boxIndex: number): HTMLElement | null
  /** The element all rows are positioned in. */
  listElement(): HTMLElement | null
}

/** Turns the grid into the HOME Dex: tiles show what is in Pokémon HOME, boxes count it and offer "Mark box as in HOME". */
export interface LivingGridHome {
  dex: HomeDex
  onMarkBox: (boxIndex: number) => void
}

export interface LivingGridProps {
  collection: Collection
  mode: LivingMode
  layout: LivingLayout
  /** Side of one slot cell, px. */
  cell: number
  /** Boxes side by side (box view) or tiles per line (list view). */
  columns: number
  stats: LivingStats
  /** Under "Missing only" in the box view a caught slot keeps its place as a quiet tick. */
  quietFilled: boolean
  /** Under "Stored in" in the box view: the slots the filter matches; the others keep their place, dimmed. */
  matching?: ReadonlySet<string> | null
  /** The divider of each generation counts what is missing instead of what is caught. */
  countMissing: boolean
  scroller: HTMLElement | null
  /** Height of the sticky toolbar the rows scroll under, px. */
  inset: number
  /** Slot index holding the grid's tab stop: the selected slot, shown in the side panel. */
  focusIndex: number
  /** Slot index to ring as "found", or -1. */
  foundIndex: number
  onFocusIndex: (index: number) => void
  /**
   * A slot was activated: clicked (`keyboard` false) or pressed with Enter / Space (`keyboard` true).
   * Either way it is the selected slot by then.
   */
  onOpen: (index: number, keyboard: boolean) => void
  /** First and last slot index on screen, whenever that changes. */
  onVisible: (first: number, last: number) => void
  /** Only on the HOME Dex page. */
  home?: LivingGridHome
  ref?: Ref<LivingGridHandle>
}

// ---------------------------------------------------------------- one slot

const MARKER_LABEL: Readonly<Record<SlotMarker, string>> = { male: '♂', female: '♀', gmax: 'G', variant: '' }

/** Share of the tile the render takes (see .ld-tile__img). */
const TILE_ART = 0.8

/** The HOME icon of the tiles in Pokémon HOME: a plain image, shared by every tile. */
const HOME_GAME = resolveGame('home')
const HOME_ICON = HOME_GAME ? gameIconUrl(HOME_GAME) : null

/**
 * A render that failed: in a browser the second CDN is tried once, then the image is hidden and the
 * tile shows its empty pad (the desktop app's sprite server already tried both hosts).
 */
function onImageError(event: SyntheticEvent<HTMLImageElement>): void {
  const img = event.currentTarget
  const fallback = img.dataset.fallback
  if (!isElectron && fallback && img.src !== fallback) {
    img.src = fallback
    return
  }
  img.classList.add('is-broken')
}

interface SlotCellProps {
  slot: LivingSlot
  index: number
  shiny: boolean
  filled: boolean
  count: number
  ball: number | undefined
  /** In normal mode: the slot also holds a shiny. */
  sparkle: boolean
  /** Accessible status ("Caught · 2 entries"). */
  status: string
  /** Holds the grid's tab stop: the selected slot. */
  selected: boolean
  found: boolean
  quiet: boolean
  /** Kept in its box for its place only: "Stored in" does not match it. */
  dim?: boolean
  /** Width the render is drawn at, CSS px: picks the thumbnail. */
  resolution: number
  /** HOME Dex: where the slot stands there. */
  home?: HomeState
  /** HOME Dex: the slot is a switch (one entry fills it) and this is its state; undefined when it opens the slot. */
  pressed?: boolean
}

/**
 * One slot: a chamfered pad with the render, the dex number in its corner and the small marks.
 * Hundreds of these are mounted while the boxes scroll, so it is plain markup: one image at the
 * size it is drawn, no state, no fade-in (an animated image per tile would put a layer per tile on
 * the compositor).
 */
const SlotCell = memo(function SlotCell({ slot, index, shiny, filled, count, ball, sparkle, status, selected, found, quiet, dim, resolution, home, pressed }: SlotCellProps) {
  const marker = slotMarker(slot)
  const path = slot.spritePath(shiny)
  return (
    <button
      type="button"
      className={cx('ld-tile', filled ? 'is-filled' : 'is-missing', shiny && 'is-shiny', selected && 'is-selected', found && 'is-found', quiet && 'is-quiet', dim && 'is-dim', home === 'home' && 'is-in-home', home === 'pending' && 'is-pending')}
      data-slot={index}
      tabIndex={selected ? 0 : -1}
      aria-pressed={pressed}
      aria-current={selected && pressed === undefined ? 'true' : undefined}
      aria-label={t('living.slot.label', { slot: slotTitle(slot), status })}
    >
      {quiet ? (
        <span className="ld-tile__tick" aria-hidden="true">
          <Icon name="check" size={14} strokeWidth={2.4} />
        </span>
      ) : (
        <img className="ld-tile__img" src={spriteUrl(path, spriteSizeFor(resolution))} data-fallback={spriteFallbackUrl(path)} alt="" decoding="async" draggable={false} onError={onImageError} />
      )}
      <span className="ld-tile__no" aria-hidden="true">
        {dexNo(slot.species).slice(1)}
        {marker !== null && <span className={cx('ld-tile__marker', `ld-tile__marker--${marker}`)}>{marker === 'variant' ? <Icon name="layers" size={9} strokeWidth={2.4} /> : MARKER_LABEL[marker]}</span>}
      </span>
      {!quiet && sparkle && (
        <span className="ld-tile__sparkle" aria-hidden="true">
          <Icon name="sparkle" size={11} />
        </span>
      )}
      {!quiet && filled && count > 1 && (
        <span className="ld-tile__count" aria-hidden="true">
          ×{count > 99 ? '99+' : count}
        </span>
      )}
      {!quiet && filled && ball !== undefined && <BallIcon ball={ball} size={resolution >= 52 ? 16 : 14} label="" className="ld-tile__ball" />}
      {home === 'home' && HOME_ICON !== null && <img className="ld-tile__home" src={HOME_ICON} alt="" width={16} height={16} decoding="async" draggable={false} />}
    </button>
  )
})

interface SlotBinding {
  collection: Collection
  mode: LivingMode
  /** Global index of the slot holding the tab stop, or -1 when it is elsewhere. */
  tabStop: number
  found: number
  resolution: number
  home?: LivingGridHome
}

function renderSlot(slot: LivingSlot, index: number, bind: SlotBinding, extra: { quietFilled: boolean; matching?: ReadonlySet<string> | null }) {
  const info = slotInfo(bind.collection, slot.key, bind.mode)
  const home = bind.home ? (bind.home.dex.states.get(slot.key) ?? 'missing') : undefined
  return (
    <SlotCell
      key={slot.key}
      slot={slot}
      index={index}
      shiny={bind.mode === 'shiny'}
      filled={info.filled}
      count={info.count}
      ball={home === undefined ? info.ball : undefined}
      sparkle={bind.mode === 'normal' && info.hasShiny}
      status={home === undefined ? slotStatus(info, bind.mode) : info.count > 1 ? t('living.status.withEntries', { status: homeStatus(home, bind.mode === 'shiny'), count: info.count }) : homeStatus(home, bind.mode === 'shiny')}
      home={home}
      pressed={home !== undefined && info.count === 1 ? home === 'home' : undefined}
      selected={index === bind.tabStop}
      found={index === bind.found}
      quiet={extra.quietFilled && info.filled}
      dim={extra.matching ? !extra.matching.has(slot.key) : false}
      resolution={bind.resolution}
    />
  )
}

// ---------------------------------------------------------------- rows

interface BoxPanelProps extends SlotBinding {
  box: BoxModel
  filled: number
  quietFilled: boolean
  matching?: ReadonlySet<string> | null
  /** The box holds the selected slot. */
  current: boolean
}

const BoxPanel = memo(function BoxPanel({ box, filled, quietFilled, matching, current, ...bind }: BoxPanelProps) {
  const t = useT()
  const titleId = useId()
  const size = box.slots.length
  const complete = size > 0 && filled === size
  const home = bind.home
  const canMark = home !== undefined && box.slots.some((slot) => home.dex.states.get(slot.key) === 'pending')
  return (
    <section className={cx('ld-box', complete && 'is-complete', current && 'is-current', bind.mode === 'shiny' && 'is-shiny')} data-box={box.index} aria-labelledby={titleId}>
      <header className="ld-box__head">
        <h2 id={titleId} className="ld-box__title">
          {t('living.box.name', { number: box.no })}
        </h2>
        <span className="ld-box__range">{boxRange(box)}</span>
        {home && canMark && (
          <Tooltip content={t('living.box.markHint')}>
            <button type="button" className="ld-box__action" aria-label={boxText(box, { plain: 'living.box.mark', dex: 'living.box.markOfDex', other: 'living.box.markOfOther' })} onClick={() => home.onMarkBox(box.index)}>
              {HOME_ICON !== null && <img src={HOME_ICON} alt="" width={14} height={14} draggable={false} />}
              {t('living.box.markShort')}
            </button>
          </Tooltip>
        )}
        <span className="ld-box__status">
          {complete ? (
            <>
              <Icon name="check" size={12} strokeWidth={2.6} />
              {t('living.box.status.complete')}
            </>
          ) : (
            <>
              <b>{filled}</b>/{size}
            </>
          )}
        </span>
        <span className="ld-box__bar" aria-hidden="true">
          <span style={{ transform: `scaleX(${ratio(filled, size)})` }} />
        </span>
      </header>
      <div className="ld-box__grid">
        {box.slots.map((slot, k) => renderSlot(slot, box.start + k, bind, { quietFilled, matching }))}
        {/* A last, shorter box still looks like a box of thirty, as in the game: its unused places are bare pads. */}
        {box.slots.length < BOX_SIZE && Array.from({ length: BOX_SIZE - box.slots.length }, (_, k) => <span key={`unused-${k}`} className="ld-tile-unused" aria-hidden="true" />)}
      </div>
    </section>
  )
})

interface SlotsRowProps extends SlotBinding {
  indices: readonly number[]
}

const SlotsRow = memo(function SlotsRow({ indices, ...bind }: SlotsRowProps) {
  const { slots } = bind.collection
  return (
    <>
      {indices.map((index) => {
        const slot = slots[index]
        return slot ? renderSlot(slot, index, bind, { quietFilled: false }) : null
      })}
    </>
  )
})

/** The heading of a run of slots in the list view (a generation) or of a Pokédex section (a game view), in the HUD style. */
function Divider({ title, stat, countMissing }: { title: string; stat: Pick<GenStat, 'slots' | 'filled'> | undefined; countMissing: boolean }) {
  const t = useT()
  const missing = stat ? stat.slots - stat.filled : 0
  return (
    <div className="ld-divider">
      <h2 className="ld-divider__title">{title}</h2>
      <span className="ld-divider__line" aria-hidden="true" />
      {stat && (
        <span className={cx('ld-divider__count', stat.slots > 0 && stat.filled === stat.slots && 'is-complete')}>
          {countMissing ? (
            t('living.grid.missing', { count: missing })
          ) : (
            <>
              <b>{formatCount(stat.filled)}</b> / {formatCount(stat.slots)}
            </>
          )}
        </span>
      )}
    </div>
  )
}

/** First and last slot index a row draws; null for a divider. */
function rowSpan(row: LivingRow | undefined): [number, number] | null {
  if (!row) return null
  if (row.kind === 'boxes') {
    const first = row.boxes[0]
    const last = row.boxes[row.boxes.length - 1]
    return first && last ? [first.start, last.start + last.slots.length - 1] : null
  }
  if (row.kind === 'slots') {
    const first = row.indices[0]
    const last = row.indices[row.indices.length - 1]
    return first !== undefined && last !== undefined ? [first, last] : null
  }
  return null
}

// ---------------------------------------------------------------- the grid

/**
 * The slots of the Living Dex, windowed by row: a row of boxes in the box view, a line of tiles
 * or a heading in the list view. Only the rows near the viewport are mounted. One tab stop for the
 * whole grid, on the selected slot; the arrow keys walk the slots the way they sit on screen (and
 * move the selection), Enter or a click activates one.
 */
export function LivingGrid({ collection, mode, layout, cell, columns, stats, quietFilled, matching, countMissing, scroller, inset, focusIndex, foundIndex, onFocusIndex, onOpen, onVisible, home, ref }: LivingGridProps) {
  const listRef = useRef<HTMLDivElement>(null)
  const hintId = useId()
  const pendingFocus = useRef<number | null>(null)
  const { rows, offsets } = layout
  // Rows are tall (a row of boxes is ~450 px): mount the next one well before it scrolls in.
  const { window: win, scrollToRow } = useRowWindow({ scroller, listRef, offsets, inset, overscan: 480, gap: layout.view === 'boxes' ? BOX_GAP : LIST_GAP })
  const tip = useHoverTarget('[data-slot]')

  const slotElement = useCallback((index: number): HTMLElement | null => listRef.current?.querySelector<HTMLElement>(`[data-slot="${index}"]`) ?? null, [])

  const scrollToSlot = useCallback<LivingGridHandle['scrollToSlot']>(
    (index, options) => {
      const row = layout.rowOf[index] ?? -1
      return row >= 0 && scrollToRow(row, options)
    },
    [layout, scrollToRow]
  )

  const focusSlot = useCallback(
    (index: number, scroll = true) => {
      if ((layout.rowOf[index] ?? -1) < 0) return
      onFocusIndex(index)
      if (scroll) scrollToSlot(index, { align: 'nearest' })
      const element = slotElement(index)
      if (element) element.focus({ preventScroll: true })
      else pendingFocus.current = index
    },
    [layout, onFocusIndex, scrollToSlot, slotElement]
  )

  useImperativeHandle(
    ref,
    () => ({
      scrollToSlot,
      focusSlot,
      slotElement,
      boxElement: (boxIndex) => listRef.current?.querySelector<HTMLElement>(`[data-box="${boxIndex}"]`) ?? null,
      listElement: () => listRef.current
    }),
    [scrollToSlot, focusSlot, slotElement]
  )

  // After any render, hand focus to the slot a key press asked for, once its row is mounted.
  useEffect(() => {
    const wanted = pendingFocus.current
    if (wanted === null) return
    const element = slotElement(wanted)
    if (element) {
      pendingFocus.current = null
      element.focus({ preventScroll: true })
    }
  })

  // Tell the page which slots are on screen (box index, generation chips).
  const firstVisible = rowSpan(rows[win.top]) ?? rowSpan(rows[win.top + 1])
  const lastVisible = rowSpan(rows[win.bottom]) ?? rowSpan(rows[win.bottom - 1])
  const visibleFrom = firstVisible?.[0] ?? -1
  const visibleTo = lastVisible?.[1] ?? -1
  useEffect(() => {
    onVisible(visibleFrom, visibleTo)
  }, [onVisible, visibleFrom, visibleTo])

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    const element = (event.target as HTMLElement).closest<HTMLElement>('[data-slot]')
    if (!element) return
    if (MOVE_KEYS.has(event.key) && !event.altKey && !event.metaKey && !event.shiftKey) {
      event.preventDefault()
      const from = Number(element.dataset.slot)
      const next = moveFocus(layout, from, event.key as MoveKey, event.ctrlKey)
      if (next >= 0 && next !== from) focusSlot(next)
    }
  }

  const onClick = (event: MouseEvent<HTMLDivElement>): void => {
    const element = (event.target as HTMLElement).closest<HTMLElement>('[data-slot]')
    if (!element) return
    tip.hide()
    const index = Number(element.dataset.slot)
    if (index !== focusIndex) onFocusIndex(index)
    // Enter and Space on a button arrive as a click without a pointer (detail 0).
    onOpen(index, event.detail === 0)
  }

  const onFocus = (event: FocusEvent<HTMLDivElement>): void => {
    tip.handlers.onFocus(event)
    const element = (event.target as HTMLElement).closest<HTMLElement>('[data-slot]')
    if (!element) return
    const index = Number(element.dataset.slot)
    if (index !== focusIndex) onFocusIndex(index)
  }

  // The row holding the tab stop stays mounted, so Tab can always get back into the grid.
  const mounted: number[] = []
  for (let i = win.start; i < win.end && i < rows.length; i++) mounted.push(i)
  const keep = layout.rowOf[focusIndex] ?? -1
  if (keep >= 0 && keep < rows.length && (keep < win.start || keep >= win.end)) mounted.push(keep)

  // The render is drawn at 80% of the tile (.ld-tile__img): ask the sprite server for that size, not the tile's.
  const resolution = Math.round(cell * TILE_ART)
  const genStats = new Map(stats.gens.map((g) => [g.gen, g]))
  const sections = sectionsOf(collection.slots)
  const boxes = buildBoxes(collection.slots)
  const currentBox = focusIndex >= 0 ? boxIndexAt(boxes, focusIndex) : -1
  const total = offsets[rows.length] ?? 0
  const tipIndex = tip.target ? Number(tip.target.dataset.slot) : -1
  const tipSlot = tipIndex >= 0 ? collection.slots[tipIndex] : undefined
  const tipInfo = tipSlot ? slotInfo(collection, tipSlot.key, mode) : null
  const tipHome = home && tipSlot ? (home.dex.states.get(tipSlot.key) ?? 'missing') : undefined

  return (
    <div
      ref={listRef}
      role="group"
      aria-label={home ? (mode === 'shiny' ? t('living.grid.labelHomeShiny') : t('living.grid.labelHome')) : mode === 'shiny' ? t('living.grid.labelShiny') : t('living.grid.label')}
      aria-describedby={hintId}
      className={cx('ld-grid', `ld-grid--${layout.view}`, mode === 'shiny' && 'is-shiny', home && 'is-home', quietFilled && 'is-missing-only')}
      style={{ height: total, '--ld-cell': `${cell}px`, '--ld-columns': columns, '--ld-box': `${boxSpan(cell)}px`, '--ld-box-gap': `${BOX_GAP}px`, '--ld-list-gap': `${LIST_GAP}px` } as CSSProperties}
      onKeyDown={onKeyDown}
      onClick={onClick}
      onFocus={onFocus}
      onBlur={tip.handlers.onBlur}
      onPointerOver={tip.handlers.onPointerOver}
      onPointerOut={tip.handlers.onPointerOut}
      onPointerDown={tip.handlers.onPointerDown}
    >
      <span id={hintId} className="u-sr-only">
        {home ? t('living.grid.hintHome') : t('living.grid.hint')}
      </span>
      {mounted.map((i) => {
        const row = rows[i]
        if (!row) return null
        const style: CSSProperties = { height: row.height, transform: `translateY(${offsets[i] ?? 0}px)` }
        const span = rowSpan(row)
        const holds = (index: number): number => (span && index >= span[0] && index <= span[1] ? index : -1)
        if (row.kind === 'boxes') {
          return (
            <div key={row.key} className="ld-row ld-row--boxes" style={style}>
              {row.boxes.map((box) => {
                const inBox = (index: number): number => (index >= box.start && index < box.start + box.slots.length ? index : -1)
                return (
                  <BoxPanel
                    key={box.index}
                    box={box}
                    filled={stats.boxFilled[box.index] ?? 0}
                    quietFilled={quietFilled}
                    matching={matching}
                    current={box.index === currentBox}
                    collection={collection}
                    mode={mode}
                    tabStop={inBox(focusIndex)}
                    found={inBox(foundIndex)}
                    resolution={resolution}
                    home={home}
                  />
                )
              })}
            </div>
          )
        }
        if (row.kind === 'section') {
          return (
            <div key={row.key} className="ld-row ld-row--divider" style={style}>
              <Divider title={sections[row.section]?.title ?? ''} stat={stats.sections[row.section]} countMissing={countMissing} />
            </div>
          )
        }
        if (row.kind === 'divider') {
          return (
            <div key={row.key} className="ld-row ld-row--divider" style={style}>
              <Divider title={row.gen > 0 ? generationName(row.gen) : t('living.grid.otherPokemon')} stat={genStats.get(row.gen)} countMissing={countMissing} />
            </div>
          )
        }
        return (
          <div key={row.key} className="ld-row ld-row--slots" style={style}>
            <SlotsRow indices={row.indices} collection={collection} mode={mode} tabStop={holds(focusIndex)} found={holds(foundIndex)} resolution={resolution} home={home} />
          </div>
        )
      })}
      {tip.target && tipSlot && tipInfo && (
        <FloatingTip key={tipIndex} target={tip.target}>
          <span className="ld-tip__title">{slotTitle(tipSlot)}</span>
          <span className={cx('ld-tip__status', (tipHome === undefined ? tipInfo.filled : tipHome === 'home') && 'is-filled', mode === 'shiny' && 'is-shiny')}>
            {tipHome === undefined ? slotStatus(tipInfo, mode) : homeStatus(tipHome, mode === 'shiny')}
          </span>
        </FloatingTip>
      )}
    </div>
  )
}
