import { useId, useState, type CSSProperties, type KeyboardEvent, type MouseEvent, type ReactNode } from 'react'
import { Combobox, Tooltip, cx, type SelectOption } from '@renderer/components/ui'
import { OTHER_SECTION, pokedexShortName, type DexSection } from '@renderer/domain/gamedex'
import { generationName } from '@renderer/domain/generation'
import { useT } from '@renderer/i18n'
import { formatCount, ratio } from '@renderer/lib/format'
import { FloatingTip, useHoverTarget } from './HoverTip'
import { boxFill, boxIndexAt, boxName, boxRange, boxShown, romanNumeral, type BoxModel, type LivingLayout, type LivingMode, type LivingStats } from './model'

/** Moves focus along a strip of buttons with the arrow keys, Home and End (one tab stop for the strip). */
export function rove(event: KeyboardEvent<HTMLElement>, selector: string, columns = 0): HTMLElement | null {
  const vertical = columns > 0 ? columns : 1
  const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowDown' ? vertical : event.key === 'ArrowUp' ? -vertical : 0
  if (step === 0 && event.key !== 'Home' && event.key !== 'End') return null
  const items = Array.from(event.currentTarget.querySelectorAll<HTMLElement>(selector)).filter((el) => !el.hasAttribute('disabled'))
  if (items.length === 0) return null
  const at = items.indexOf(document.activeElement as HTMLElement)
  const next = event.key === 'Home' ? items[0] : event.key === 'End' ? items[items.length - 1] : items[Math.max(0, Math.min(items.length - 1, at + step))]
  if (!next) return null
  event.preventDefault()
  next.focus()
  return next
}

/** Columns of the box picker, as in the mockup. */
export const PICKER_COLUMNS = 10

// ---------------------------------------------------------------- find

export function FindField({ options, found, onFind }: { options: ReadonlyArray<SelectOption<string>>; found: string | null; onFind: (key: string | null) => void }) {
  const t = useT()
  return (
    <Combobox<string>
      wrapperClassName="ld-find"
      ariaLabel={t('living.toolbar.find.label')}
      placeholder={t('living.toolbar.find.placeholder')}
      emptyText={t('living.toolbar.find.empty')}
      options={options}
      value={found}
      maxItems={40}
      onChange={(key) => onFind(key)}
    />
  )
}

// ---------------------------------------------------------------- generations / sections

export interface JumpStripProps {
  stats: LivingStats
  /** Generation of what is in the middle of the screen. */
  currentGen: number
  onJumpGen: (gen: number) => void
  /** Sections of a game view; with any, their tabs stand in for the generations. */
  sections: readonly DexSection[]
  onJumpSection: (section: number) => void
}

/** One chip per generation (or per Pokédex section of a game view), each with how far it is filled; a press jumps there. */
export function JumpStrip({ stats, currentGen, onJumpGen, sections, onJumpSection }: JumpStripProps) {
  const t = useT()
  const [genStop, setGenStop] = useState<number | null>(null)
  const gens = stats.gens.filter((g) => g.gen > 0)
  // One tab stop: the chip last focused, else the one for what is on screen.
  const genTab = gens.some((g) => g.gen === genStop) ? genStop : gens.some((g) => g.gen === currentGen) ? currentGen : (gens[0]?.gen ?? -1)

  if (sections.length > 0) {
    return (
      <nav className="ld-jump ld-jump--sections" aria-label={t('living.toolbar.jumpDex')}>
        {sections.map((section, s) => {
          const stat = stats.sections[s]
          const complete = stat !== undefined && stat.slots > 0 && stat.filled === stat.slots
          return (
            <button key={section.id} type="button" className={cx('ld-jump__section', complete && 'is-complete')} title={section.title} onClick={() => onJumpSection(s)}>
              <span className="ld-jump__name">{section.id === OTHER_SECTION ? t('pokedex.dexShort.other') : pokedexShortName(section.id)}</span>
              {stat && (
                <span className="ld-jump__count">
                  {formatCount(stat.filled)}/{formatCount(stat.slots)}
                </span>
              )}
            </button>
          )
        })}
      </nav>
    )
  }

  return (
    <nav className="ld-jump" aria-label={t('living.toolbar.jumpGeneration')} onKeyDown={(event) => rove(event, '.ld-jump__gen')}>
      {gens.map((g) => {
        const complete = g.slots > 0 && g.filled === g.slots
        const name = generationName(g.gen)
        return (
          <Tooltip key={g.gen} content={`${name} · ${formatCount(g.filled)} / ${formatCount(g.slots)}`} placement="bottom">
            <button
              type="button"
              className={cx('ld-jump__gen', g.gen === currentGen && 'is-current', complete && 'is-complete')}
              tabIndex={g.gen === genTab ? 0 : -1}
              aria-current={g.gen === currentGen ? 'true' : undefined}
              aria-label={t('living.toolbar.generation', { generation: name, filled: g.filled, count: g.slots })}
              onFocus={() => setGenStop(g.gen)}
              onClick={() => onJumpGen(g.gen)}
            >
              <span className="ld-jump__numeral">{romanNumeral(g.gen)}</span>
              <span className="ld-jump__bar" aria-hidden="true">
                <span style={{ transform: `scaleX(${ratio(g.filled, g.slots)})` }} />
              </span>
            </button>
          </Tooltip>
        )
      })}
    </nav>
  )
}

// ---------------------------------------------------------------- box picker

export interface BoxPickerProps {
  mode: LivingMode
  boxes: readonly BoxModel[]
  stats: LivingStats
  layout: Pick<LivingLayout, 'rowOf'>
  /** The selected slot (its box is the current one), or -1. */
  selected: number
  /** First and last slot index on screen (-1 before the grid has reported). */
  visible: readonly [number, number]
  onPick: (boxIndex: number) => void
  /** Optional words at the right end of the header. */
  aside?: ReactNode
}

/**
 * Every box as a numbered cell, ten to a row: the current box (the one
 * holding the selected slot) lit, full boxes edged, the boxes on screen marked, a fill line under
 * each number. A press goes to that box. One tab stop; the arrow keys move in two dimensions.
 */
export function BoxPicker({ mode, boxes, stats, layout, selected, visible, onPick, aside }: BoxPickerProps) {
  const t = useT()
  const tip = useHoverTarget('[data-cell]', 220)
  const [cellStop, setCellStop] = useState<number | null>(null)
  const current = selected >= 0 ? boxIndexAt(boxes, selected) : -1
  const firstBox = boxIndexAt(boxes, visible[0])
  const lastBox = boxIndexAt(boxes, visible[1])
  const cellTab = cellStop !== null && cellStop < boxes.length ? cellStop : Math.max(0, current >= 0 ? current : firstBox)
  const tipBox = tip.target ? boxes[Number(tip.target.dataset.cell)] : undefined
  const tipFilled = tipBox ? (stats.boxFilled[tipBox.index] ?? 0) : 0
  const titleId = useId()

  const onClick = (event: MouseEvent<HTMLElement>): void => {
    const cell = (event.target as HTMLElement).closest<HTMLElement>('[data-cell]')
    if (cell) onPick(Number(cell.dataset.cell))
  }

  return (
    <section className={cx('ld-picker', mode === 'shiny' && 'is-shiny')} aria-labelledby={titleId}>
      <header className="hud-hd ld-side__hd">
        <h2 id={titleId} className="hud-hd__title">
          {t('living.toolbar.boxIndex')}
        </h2>
        <div className="hud-hd__aside">{aside ?? t('living.picker.complete', { complete: stats.boxesComplete, count: boxes.length })}</div>
      </header>
      <nav
        className="ld-picker__grid"
        aria-labelledby={titleId}
        style={{ '--ld-picker-columns': PICKER_COLUMNS } as CSSProperties}
        onClick={onClick}
        onKeyDown={(event) => rove(event, '.ld-picker__cell', PICKER_COLUMNS)}
        onPointerOver={tip.handlers.onPointerOver}
        onPointerOut={tip.handlers.onPointerOut}
        onPointerDown={tip.handlers.onPointerDown}
        onFocus={tip.handlers.onFocus}
        onBlur={tip.handlers.onBlur}
      >
        {boxes.map((box) => {
          const filled = stats.boxFilled[box.index] ?? 0
          const size = box.slots.length
          const fill = boxFill(filled, size)
          const inView = box.index >= firstBox && box.index <= lastBox
          const shown = boxShown(layout, box)
          return (
            <button
              key={box.index}
              type="button"
              className={cx('ld-picker__cell', `is-${fill}`, box.index === current && 'is-current', inView && 'is-in-view', !shown && 'is-hidden', box.section >= 0 && box.no === 1 && box.index > 0 && 'is-section-start')}
              data-cell={box.index}
              tabIndex={box.index === cellTab ? 0 : -1}
              aria-current={box.index === current ? 'true' : undefined}
              aria-label={fill === 'complete' ? t('living.toolbar.boxComplete', { box: boxName(box), range: boxRange(box) }) : t('living.toolbar.box', { box: boxName(box), range: boxRange(box), filled, count: size })}
              onFocus={() => setCellStop(box.index)}
            >
              {box.no}
              <span className="ld-picker__fill" aria-hidden="true" style={{ transform: `scaleX(${ratio(filled, size)})` }} />
            </button>
          )
        })}
      </nav>
      {tip.target && tipBox && (
        <FloatingTip key={tipBox.index} target={tip.target} side="top">
          <span className="ld-tip__title">
            {boxName(tipBox)} · {boxRange(tipBox)}
          </span>
          <span className={cx('ld-tip__status', tipFilled === tipBox.slots.length && 'is-filled', mode === 'shiny' && 'is-shiny')}>
            {tipFilled === tipBox.slots.length ? t('living.toolbar.tip.complete') : t(mode === 'shiny' ? 'living.toolbar.tip.shinyCaught' : 'living.toolbar.tip.caught', { filled: tipFilled, count: tipBox.slots.length })}
          </span>
        </FloatingTip>
      )}
    </section>
  )
}
