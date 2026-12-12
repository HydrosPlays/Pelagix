import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import type { CatchEntry } from '@shared/save-types'
import { HomeMark, ShinyMark, Sprite } from '@renderer/components/pokemon'
import { Button, Chip, EmptyState, NumberTicker, SegmentedControl, cx, useScrollParent, type SelectOption } from '@renderer/components/ui'
import { boxMarkTargets, computeHomeDex, filterCount, HOME_FILTERS, homeChanges, slotPress, type HomeFilter, type HomeTotals, type StorageChange } from '@renderer/domain/home'
import { describeEntry } from '@renderer/domain/entries'
import { orderedCollection } from '@renderer/domain/debut'
import { sectionsOf, useGameView } from '@renderer/domain/gamedex'
import { slotTarget, type LivingSlot } from '@renderer/domain/slots'
import { focusIsLost, whenPageReleased } from '@renderer/features/living/focus'
import { boxJogView, useBoxJog } from '@renderer/features/living/jog'
import { LivingGrid, type LivingGridHandle, type LivingGridHome } from '@renderer/features/living/LivingGrid'
import {
  boxMetrics, boxName, buildBoxes, computeStats, generationSpans, layoutBoxes, layoutList, listMetrics, neighbour, pageBox, rulesLine, slotGenerations, slotIndexByKey, slotInBox,
  type LivingLayout, type LivingMode
} from '@renderer/features/living/model'
import { BoxPicker, FindField, JumpStrip } from '@renderer/features/living/Navigator'
import { OrderControl } from '@renderer/features/living/OrderControl'
import { DexRing, GameRow, shownPercent } from '@renderer/features/living/parts'
import { orderOf, useLivingPrefs } from '@renderer/features/living/prefs'
import { SlotDrawer } from '@renderer/features/living/SlotDrawer'
import { SlotPanel } from '@renderer/features/living/SlotPanel'
import { useElementHeight, useElementWidth, useStuckFlag } from '@renderer/features/living/windowing'
import { rich, t, useT } from '@renderer/i18n'
import { gameShortName, speciesName } from '@renderer/i18n/terms'
import { useDex } from '@renderer/lib/data'
import { dexNo, errorMessage, formatCount, ratio } from '@renderer/lib/format'
import { navigate, paths } from '@renderer/shell/router'
import { useSaveStore } from '@renderer/store/save'
import { toast, useUiStore } from '@renderer/store/ui'
import '@renderer/features/living/LivingDexPage.css'
import './HomeDexPage.css'

const NO_LAYOUT: LivingLayout = layoutList([], [], listMetrics(0))

/** The slot selected when the page was last left (this session only). */
let lastSelected: string | null = null

/** Puts entries where `changes` say in one save commit. Returns how many changed; failures become an error toast. */
function applyStorage(changes: readonly StorageChange[]): number {
  if (changes.length === 0) return 0
  try {
    return useSaveStore.getState().patchEntries(changes.map(({ id, storage }) => ({ id, patch: { storage } })))
  } catch (err) {
    toast({ kind: 'error', title: t('homedex.saveFailed'), body: errorMessage(err) })
    return 0
  }
}

interface HeroProps {
  mode: LivingMode
  onMode: (mode: LivingMode) => void
  totals: HomeTotals
  rulesText: string
  /** Short name of the game the page is narrowed to: the numbers count what was obtained there. */
  game?: string
  children?: ReactNode
}

/** The page header, as the Living Dex's: the title and rules, the ring, "N / M in HOME" and what is left to send. */
function HomeDexHero({ mode, onMode, totals, rulesText, game, children }: HeroProps) {
  const t = useT()
  const shiny = mode === 'shiny'
  const complete = totals.slots > 0 && totals.inHome === totals.slots
  const pct = shownPercent(totals.inHome, totals.slots)
  const unit = game === undefined ? t(shiny ? 'homedex.hero.unitShiny' : 'homedex.hero.unit') : t(shiny ? 'homedex.hero.unitShinyGame' : 'homedex.hero.unitGame', { game })
  const countText =
    game === undefined
      ? t(shiny ? 'homedex.hero.countShiny' : 'homedex.hero.count', { inHome: totals.inHome, count: totals.slots })
      : t(shiny ? 'homedex.hero.countShinyGame' : 'homedex.hero.countGame', { inHome: totals.inHome, count: totals.slots, game })
  const bold = { b: (text: ReactNode) => <b>{text}</b> }

  return (
    <header className={cx('ld-head', shiny && 'is-shiny', complete && 'is-complete')}>
      <div className="hud-hd ld-head__hd">
        <h1 className="hud-hd__title ld-head__title">
          {shiny ? <ShinyMark size={13} label="" /> : <HomeMark size={16} label="" />}
          {shiny ? t('homedex.hero.titleShiny') : t('homedex.hero.title')}
        </h1>
        <div className="hud-hd__aside ld-head__rules">
          <span className="ld-head__rules-text">{rulesText}</span>
        </div>
      </div>

      <div className="ld-readout">
        <DexRing value={ratio(totals.inHome, totals.slots)} tone={shiny || complete ? 'gold' : 'neon'} label={shiny ? t('homedex.hero.ringShiny') : t('homedex.hero.ring')} valueText={countText}>
          <NumberTicker value={pct.value} decimals={pct.decimals} />
          <small>%</small>
        </DexRing>

        <div className="ld-readout__main">
          <p className="ld-readout__count" aria-label={countText}>
            <NumberTicker value={totals.inHome} className="ld-readout__big" />
            <span className="ld-readout__of">/ {formatCount(totals.slots)}</span>
            <span className="ld-readout__unit">{unit}</span>
          </p>
          <p className="ld-readout__second">
            <span>{rich('homedex.hero.pending', bold, { count: totals.pending })}</span>
            <span className="ld-readout__dot" aria-hidden="true" />
            <span>
              {game === undefined
                ? rich(shiny ? 'homedex.hero.missingShiny' : 'homedex.hero.missing', bold, { count: totals.missing })
                : rich(shiny ? 'homedex.hero.missingShinyGame' : 'homedex.hero.missingGame', bold, { count: totals.missing, game })}
            </span>
          </p>
        </div>

        <div className="ld-readout__side">
          <SegmentedControl
            className="ld-readout__mode"
            label={t('homedex.hero.mode')}
            value={mode}
            onChange={onMode}
            options={[
              { value: 'normal', label: t('homedex.hero.mode.normal'), icon: 'box' },
              { value: 'shiny', label: t('common.shiny'), icon: 'sparkle' }
            ]}
          />
        </div>
      </div>
      {children}
    </header>
  )
}

/**
 * The HOME Dex: the Living Dex's boxes again, showing which Pokémon have been sent to Pokémon
 * HOME. A press marks a caught Pokémon; a slot with several entries opens the drawer, where each has
 * its own switch. The selected slot is projected in the side column, as on the Living Dex.
 */
export default function HomeDexPage() {
  useT()
  const dex = useDex()
  // With a game chosen: that game's slots, and only the entries obtained in it (so nothing else is ever marked).
  const gameView = useGameView(dex)
  const { game } = gameView
  // The order the Living Dex uses (one preference for both pages); a game keeps its own Pokédex order.
  const [prefs, setPrefs] = useLivingPrefs()
  const order = orderOf(prefs)
  const collection = orderedCollection(dex, gameView.collection, order, game !== null)
  const gameName = game === null ? undefined : gameShortName(game)
  const scroller = useScrollParent()
  const shinyView = useUiStore((s) => s.dexView.shinyView)
  const setDexView = useUiStore((s) => s.setDexView)
  const editorOpen = useUiStore((s) => s.entryEditor.open)
  const shiny = shinyView
  const mode: LivingMode = shiny ? 'shiny' : 'normal'

  const frameRef = useRef<HTMLDivElement>(null)
  const barRef = useRef<HTMLDivElement>(null)
  const gridRef = useRef<LivingGridHandle>(null)
  const { slots } = collection
  const hasSlots = gameView.base.slots.length > 0
  const width = useElementWidth(frameRef, hasSlots)
  const barHeight = useElementHeight(barRef, hasSlots)
  const indexOf = slotIndexByKey(slots)

  const [filter, setFilter] = useState<HomeFilter>('all')
  const [focusIndex, setFocusIndex] = useState(() => (lastSelected !== null ? (indexOf.get(lastSelected) ?? 0) : 0))
  const [drawerKey, setDrawerKey] = useState<string | null>(null)
  const [foundKey, setFoundKey] = useState<string | null>(null)
  const [visible, setVisible] = useState<readonly [number, number]>([-1, -1])

  const home = useMemo(() => computeHomeDex(collection, shiny), [collection, shiny])
  const stats = useMemo(() => computeStats(dex, slots, home.inHome), [dex, slots, home])
  const boxes = buildBoxes(slots)
  const sections = sectionsOf(slots)
  const gens = slotGenerations(dex, slots)

  // Every slot keeps its place in its box under "All"; a filter lists just the slots it asks for.
  const layout = useMemo<LivingLayout>(() => {
    if (width <= 0) return NO_LAYOUT
    if (filter === 'all') return layoutBoxes(slots, boxMetrics(width))
    return layoutList(slots, generationSpans(dex, slots), listMetrics(width), (index) => home.states.get(slots[index]?.key ?? '') === filter)
  }, [width, filter, slots, dex, home])
  const metrics = filter === 'all' ? boxMetrics(width) : listMetrics(width)
  const columns = 'perRow' in metrics ? metrics.perRow : metrics.cols

  const shown = useCallback((index: number): boolean => (layout.rowOf[index] ?? -1) >= 0, [layout])
  const focus = shown(focusIndex) ? focusIndex : layout.order.length > 0 ? (layout.order[0] ?? -1) : width <= 0 && focusIndex < slots.length ? focusIndex : -1
  const selectedSlot = focus >= 0 ? (slots[focus] ?? null) : null
  const foundIndex = foundKey !== null ? (indexOf.get(foundKey) ?? -1) : -1
  const drawerIndex = drawerKey !== null ? (indexOf.get(drawerKey) ?? -1) : -1
  const drawerSlot = drawerIndex >= 0 ? (slots[drawerIndex] ?? null) : null

  useEffect(() => {
    if (selectedSlot) lastSelected = selectedSlot.key
  }, [selectedSlot])

  const live = useRef({ collection, shiny, layout, boxes, filter, focus })
  live.current = { collection, shiny, layout, boxes, filter, focus }
  const alive = useRef(true)
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])

  // ---------------------------------------------------------------- marking

  // A slot that a filter drops once it is marked takes the keyboard focus with it: hand it to the slot that follows.
  const handOver = useRef<{ from: number; to: number } | null>(null)
  useEffect(() => {
    const plan = handOver.current
    handOver.current = null
    if (!plan || (layout.rowOf[plan.from] ?? -1) >= 0 || (layout.rowOf[plan.to] ?? -1) < 0) return
    gridRef.current?.focusSlot(plan.to, false)
  }, [layout])

  // One Pokémon marked or unmarked: a toast offers Undo, which puts it back where it was kept (Pokémon Bank, a game, or nowhere).
  // Only the latest such toast stays up, so clicking through a box does not pile them up.
  const lastToast = useRef<string | null>(null)
  const markEntry = useCallback(
    (entry: CatchEntry, on: boolean) => {
      const { apply, undo } = homeChanges([entry], on)
      if (applyStorage(apply) === 0) return
      if (lastToast.current !== null) useUiStore.getState().dismiss(lastToast.current)
      const name = describeEntry(dex, entry).name
      lastToast.current = toast({
        kind: 'success',
        icon: 'check',
        title: t(on ? 'homedex.slot.marked' : 'homedex.slot.unmarked', { name }),
        durationMs: 10000,
        action: { label: t('homedex.box.undo'), onSelect: () => void applyStorage(undo) }
      })
    },
    [dex]
  )

  /** A click or Enter on a slot: one entry toggles its mark, several open the drawer, none takes the keyboard to the panel. */
  const openSlot = useCallback(
    (index: number, keyboard: boolean) => {
      const now = live.current
      const slot = now.collection.slots[index]
      if (!slot) return
      setFocusIndex(index)
      const press = slotPress(now.collection, slot.key, now.shiny)
      if (press.kind === 'open') {
        if ((now.collection.bySlot.get(slot.key)?.length ?? 0) > 0) setDrawerKey(slot.key)
        else if (keyboard) requestAnimationFrame(() => document.querySelector<HTMLElement>('.ld-panel [data-panel-primary]')?.focus())
        return
      }
      if (now.filter !== 'all') {
        const next = neighbour(now.layout.order, index, 1)
        handOver.current = { from: index, to: next >= 0 ? next : neighbour(now.layout.order, index, -1) }
      }
      markEntry(press.entry, press.on)
    },
    [markEntry]
  )

  const markBox = useCallback((boxIndex: number) => {
    const now = live.current
    const box = now.boxes[boxIndex]
    if (!box) return
    // Undo puts every one of them back where it was kept, Pokémon Bank or a game included.
    const { apply, undo } = homeChanges(boxMarkTargets(now.collection, box.slots, now.shiny), true)
    const marked = applyStorage(apply)
    if (marked === 0) return
    // The button leaves with the last unmarked slot: keep the keyboard in the box.
    requestAnimationFrame(() => {
      if (alive.current && focusIsLost()) gridRef.current?.focusSlot(box.start, false)
    })
    toast({
      kind: 'success',
      icon: 'check',
      title: t('homedex.box.marked', { box: boxName(box) }),
      body: t('homedex.box.marked.body', { count: marked }),
      durationMs: 10000,
      action: {
        label: t('homedex.box.undo'),
        onSelect: () => {
          const undone = applyStorage(undo)
          if (undone > 0) toast({ kind: 'info', icon: 'undo', title: t('homedex.box.unmarked', { box: boxName(box) }), body: t('homedex.box.unmarked.body', { count: undone }) })
        }
      }
    })
  }, [])

  const gridHome = useMemo<LivingGridHome>(() => ({ dex: home, onMarkBox: markBox }), [home, markBox])

  // ---------------------------------------------------------------- navigation

  const jumpTo = useCallback((index: number, align: 'start' | 'nearest' | 'center' = 'start') => {
    if (index < 0) return
    setFocusIndex(index)
    gridRef.current?.scrollToSlot(index, { align, smooth: true })
  }, [])

  const onJumpGen = (gen: number): void => jumpTo(layout.order.find((index) => gens[index] === gen) ?? -1)
  const onJumpSection = (section: number): void => jumpTo(layout.order.find((index) => index >= (sections[section]?.start ?? 0)) ?? -1)
  const onPickBox = (boxIndex: number): void => {
    const target = slotInBox(layout, boxes, boxIndex, focus)
    jumpTo(target >= 0 ? target : (layout.order.find((index) => index >= (boxes[boxIndex]?.start ?? 0)) ?? layout.order[layout.order.length - 1] ?? -1))
  }

  useBoxJog(
    hasSlots ? boxJogView(layout, boxes, focus) : null,
    (step) => {
      const now = live.current
      const target = pageBox(now.layout, now.boxes, now.focus, step)
      if (target >= 0) jumpTo(target, 'nearest')
    }
  )

  // A search hit the filter hides: back to "All", and the scroll follows once the layout has it.
  const reveal = useRef<number | null>(null)
  useEffect(() => {
    const index = reveal.current
    if (index === null || !shown(index)) return
    reveal.current = null
    jumpTo(index, 'center')
  }, [layout, shown, jumpTo])

  const onFind = (key: string | null): void => {
    setFoundKey(key)
    const index = key === null ? undefined : indexOf.get(key)
    if (key === null || index === undefined) return
    if (shown(index)) return jumpTo(index, 'center')
    reveal.current = index
    setFilter('all')
  }

  const searchOptions = useMemo<SelectOption<string>[]>(
    () =>
      slots.map((slot) => ({
        value: slot.key,
        label: slot.label,
        description: dexNo(slot.species),
        keywords: [...new Set([String(slot.species), speciesName(slot.species), dex.species(slot.species)?.name ?? ''])].join(' '),
        icon: <Sprite path={slot.spritePath(shiny)} size={24} />
      })),
    [slots, dex, shiny]
  )

  // ---------------------------------------------------------------- the drawer

  const focusNow = useRef(focus)
  focusNow.current = focus
  const refocus = useCallback((index?: number) => {
    whenPageReleased(
      () => {
        const target = index ?? focusNow.current
        if (target >= 0 && focusIsLost()) gridRef.current?.focusSlot(target, false)
      },
      () => alive.current
    )
  }, [])

  const openEntries = (slot: LivingSlot): void => {
    const index = indexOf.get(slot.key)
    if (index !== undefined) setFocusIndex(index)
    setDrawerKey(slot.key)
  }

  const stepDrawer = (step: 1 | -1): (() => void) | undefined => {
    const next = drawerIndex >= 0 ? neighbour(layout.order, drawerIndex, step) : -1
    const slot = slots[next]
    if (next < 0 || !slot) return undefined
    return () => {
      setFocusIndex(next)
      setDrawerKey(slot.key)
      gridRef.current?.scrollToSlot(next, { align: 'nearest' })
    }
  }

  const closeDrawer = (): void => {
    const index = drawerIndex
    setDrawerKey(null)
    if (index >= 0) refocus(index)
  }

  const onLog = (slot: LivingSlot): void => {
    setDrawerKey(null)
    useUiStore.getState().openCreate({ ...slotTarget(slot), ...(shiny && { shiny: true }), ...(game !== null && { game }) })
  }

  const onPokedex = (slot: LivingSlot): void => navigate(paths.species(slot.species, slot.form))

  const onHome = useCallback((entry: CatchEntry, on: boolean) => markEntry(entry, on), [markEntry])

  // The entry editor closed: its own focus restore points at the drawer that is gone, so take focus back.
  const wasEditing = useRef(editorOpen)
  useEffect(() => {
    if (wasEditing.current && !editorOpen && drawerKey === null) refocus()
    wasEditing.current = editorOpen
  }, [editorOpen, drawerKey, refocus])

  const onVisible = useCallback((first: number, last: number) => setVisible((old) => (old[0] === first && old[1] === last ? old : [first, last])), [])
  useStuckFlag(scroller, barRef, hasSlots)

  if (!hasSlots) {
    return (
      <div className="page">
        <EmptyState size="lg" icon="box" tone="neutral" title={t('homedex.empty.noSlots.title')} description={t('homedex.empty.noSlots.description')} />
      </div>
    )
  }

  const { totals } = home
  const nothingCaught = totals.inHome + totals.pending === 0
  const nothingShown = !nothingCaught && width > 0 && layout.order.length === 0
  const currentGen = visible[0] >= 0 ? (gens[Math.floor((visible[0] + Math.max(visible[0], visible[1])) / 2)] ?? 0) : (stats.gens[0]?.gen ?? 0)
  const selectedState = selectedSlot ? (home.states.get(selectedSlot.key) ?? 'missing') : 'missing'

  return (
    <div className={cx('page', 'ld', 'hdex', shiny && 'is-shiny')}>
      <div className="ld-main">
        <HomeDexHero mode={mode} onMode={(next) => setDexView({ shinyView: next === 'shiny' })} totals={totals} rulesText={rulesLine(collection.rules, slots.length, gameName)} game={gameName}>
          <GameRow dex={dex} game={game} onGame={gameView.setGame} />
        </HomeDexHero>

        {!nothingCaught && (
          <div ref={barRef} className={cx('ld-toolbar', 'hdex-bar', shiny && 'is-shiny')}>
            <div className="hdex-filters" role="group" aria-label={t('homedex.filters.label')}>
              {HOME_FILTERS.map((f) => (
                <Chip key={f.id} tone={shiny ? 'gold' : 'accent'} selected={filter === f.id} onClick={() => setFilter(f.id)}>
                  {f.id === 'missing' && shiny ? t('homedex.filters.noShiny') : f.label}
                  <span className="ld-toolbar__count"> {formatCount(filterCount(totals, f.id))}</span>
                </Chip>
              ))}
            </div>
            <OrderControl value={order} onChange={(next) => setPrefs({ order: next })} unavailable={game !== null} />
            <p className="hdex-hint">
              <HomeMark size={14} label="" />
              {t('homedex.hint')}
            </p>
          </div>
        )}

        <div ref={frameRef} className="ld-frame">
          {nothingCaught && gameName !== undefined && !(shiny && collection.caught.size > 0) ? (
            <EmptyState
              tone="accent"
              icon="gamepad"
              title={slots.length === 0 ? t('homedex.empty.game.title', { game: gameName }) : t('homedex.empty.gameNothing.title', { game: gameName })}
              description={slots.length === 0 ? t('homedex.empty.game.description') : t('homedex.empty.gameNothing.description', { game: gameName })}
              action={
                <Button variant="subtle" icon="close" onClick={() => gameView.setGame(null)}>
                  {t('pokedex.game.showAll')}
                </Button>
              }
            />
          ) : nothingCaught ? (
            shiny && collection.caught.size > 0 ? (
              <EmptyState
                tone="gold"
                icon="sparkle"
                title={t('homedex.empty.noShiny.title')}
                description={t('homedex.empty.noShiny.description')}
                action={
                  <Button variant="subtle" icon="box" onClick={() => setDexView({ shinyView: false })}>
                    {t('homedex.empty.noShiny.action')}
                  </Button>
                }
              />
            ) : (
              <EmptyState
                tone="accent"
                icon="box"
                title={t('homedex.empty.nothing.title')}
                description={t('homedex.empty.nothing.description')}
                action={
                  <Button variant="primary" icon="dex" onClick={() => navigate(paths.dex())}>
                    {t('homedex.empty.nothing.action')}
                  </Button>
                }
              />
            )
          ) : nothingShown ? (
            <EmptyState
              icon={filter === 'pending' ? 'check' : 'box'}
              tone={filter === 'missing' ? 'gold' : 'neutral'}
              title={filter === 'home' ? t('homedex.empty.filter.home.title') : filter === 'pending' ? t('homedex.empty.filter.pending.title') : t('homedex.empty.filter.missing.title')}
              description={filter === 'home' ? t('homedex.empty.filter.home.description') : filter === 'pending' ? t('homedex.empty.filter.pending.description') : t('homedex.empty.filter.missing.description')}
              action={
                <Button variant="subtle" icon="eye" onClick={() => setFilter('all')}>
                  {t('homedex.empty.filter.action')}
                </Button>
              }
            />
          ) : (
            <LivingGrid
              ref={gridRef}
              collection={collection}
              mode={mode}
              layout={layout}
              cell={metrics.cell}
              columns={columns}
              stats={stats}
              quietFilled={false}
              countMissing={false}
              scroller={scroller}
              inset={nothingCaught ? 0 : barHeight}
              focusIndex={focus}
              foundIndex={foundIndex}
              onFocusIndex={setFocusIndex}
              onOpen={openSlot}
              onVisible={onVisible}
              home={gridHome}
            />
          )}
        </div>
      </div>

      <aside className="ld-side" aria-label={t('living.side.label')}>
        <FindField options={searchOptions} found={foundKey} onFind={onFind} />
        {!nothingCaught && (
          <SlotPanel
            slot={selectedSlot}
            index={focus}
            collection={collection}
            mode={mode}
            onEntries={openEntries}
            onLog={onLog}
            onFind={onPokedex}
            onBack={() => gridRef.current?.focusSlot(focus)}
            home={{ state: selectedState, onToggle: onHome }}
          />
        )}
        <JumpStrip stats={stats} currentGen={currentGen} onJumpGen={onJumpGen} sections={sections} onJumpSection={onJumpSection} />
        <BoxPicker mode={mode} boxes={boxes} stats={stats} layout={layout} selected={focus} visible={visible} onPick={onPickBox} />
      </aside>

      <SlotDrawer
        slot={drawerSlot}
        index={drawerIndex}
        collection={collection}
        mode={mode}
        onClose={closeDrawer}
        onPrevious={stepDrawer(-1)}
        onNext={stepDrawer(1)}
        onLog={onLog}
        onFind={onPokedex}
        onHome={onHome}
      />
    </div>
  )
}
