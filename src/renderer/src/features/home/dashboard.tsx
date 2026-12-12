import { useMemo, useRef, type CSSProperties } from 'react'
import { Link } from 'wouter'
import { BallIcon, Sprite } from '@renderer/components/pokemon'
import { Icon, Kbd, NumberTicker, cx } from '@renderer/components/ui'
import type { Progress } from '@renderer/domain/progress'
import { matchRulePreset, type Collection } from '@renderer/domain/slots'
import { useSaveState } from '@renderer/features/settings/parts'
import { rich, useT } from '@renderer/i18n'
import { enterStagger } from '@renderer/lib/anim'
import { dexNo, formatCount, percent, ratio } from '@renderer/lib/format'
import { navigate, paths } from '@renderer/shell/router'
import { useUiStore } from '@renderer/store/ui'
import { boxFills, boxSummary, greeting, homeLead } from './home-model'
import { growIn, useRevealOnce } from './motion'
import { HudSection, MoreLink, useArmed } from './parts'

const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform)

// ---------------------------------------------------------------- activity rings

const RINGS = [
  { r: 54, tone: 'neon' },
  { r: 38, tone: 'acc' },
  { r: 22, tone: 'shiny' }
] as const

/** Three concentric rings: Living Dex, species and shiny completion, sweeping to their value once. */
function Rings({ values, label }: { values: readonly [number, number, number]; label: string }) {
  const armed = useArmed(80)
  return (
    <svg className="dh-rings__svg" viewBox="0 0 120 120" role="img" aria-label={label}>
      {RINGS.map((ring, i) => {
        const length = 2 * Math.PI * ring.r
        const value = Math.min(1, Math.max(0, values[i] ?? 0))
        // A started ring always shows a sliver.
        const drawn = value === 0 ? 0 : Math.max(length * value, 2)
        return (
          <g key={ring.tone} className={`dh-ring dh-ring--${ring.tone}`}>
            <circle className="dh-ring__bg" cx="60" cy="60" r={ring.r} />
            {/* An empty ring has no arc: a round cap on an empty dash would still draw a dot. */}
            <circle className="dh-ring__fg" cx="60" cy="60" r={ring.r} strokeDasharray={`${armed ? drawn : 0} ${length}`} strokeOpacity={armed && drawn > 0 ? 1 : 0} />
          </g>
        )
      })}
    </svg>
  )
}

// ---------------------------------------------------------------- progress

export interface ProgressSectionProps {
  progress: Progress
  trainerName: string
  collection: Collection
}

/** Rings, the greeting, how many slots are left, the legend, and the three ways on. */
export function ProgressSection({ progress, trainerName, collection }: ProgressSectionProps) {
  const t = useT()
  const { totals, shiny } = progress
  const left = Math.max(0, totals.slots - totals.caught)
  const complete = totals.slots > 0 && left === 0
  const preset = matchRulePreset(collection.rules)
  const rulesLabel = t(`home.rules.${preset ?? 'custom'}`)
  const lead = homeLead(progress)
  const living = percent(totals.caught, totals.slots)
  const species = percent(totals.speciesCaught, totals.species)
  const ringsLabel = t('home.rings.label', { living, species, count: shiny.slots })

  return (
    <HudSection
      id="dh-progress"
      className="dh-progress"
      title={t('home.progress.title')}
      aside={
        <Link href={paths.settings()} title={t('home.hero.rulesHint')}>
          {t('home.hero.slots', { count: totals.slots, rules: rulesLabel })}
        </Link>
      }
    >
      <div className="dh-rings">
        <Rings values={[totals.completion, ratio(totals.speciesCaught, totals.species), ratio(shiny.slots, totals.slots)]} label={ringsLabel} />
        <div className="dh-rings__copy">
          <p className="dh-greet">{greeting(trainerName)}</p>
          <h1 id="home-title" className="dh-h1">
            {complete ? t('home.headline.complete') : t('home.headline', { count: left })}
          </h1>
          {lead !== null && <p className="dh-lead">{lead}</p>}
          <ul className="dh-legend">
            <li>
              <i className="dh-legend__dot dh-legend__dot--neon" aria-hidden="true" />
              <span>{t('home.rings.living')}</span>
              <b>{living}</b>
            </li>
            <li>
              <i className="dh-legend__dot dh-legend__dot--acc" aria-hidden="true" />
              <span>{t('home.rings.species')}</span>
              <b>{species}</b>
            </li>
            <li>
              <i className="dh-legend__dot dh-legend__dot--shiny" aria-hidden="true" />
              <span>{t('home.rings.shiny')}</span>
              <b>{formatCount(shiny.slots)}</b>
            </li>
          </ul>
        </div>
      </div>

      <div className="dh-actions">
        <button type="button" className="hud-btn hud-btn--go" aria-keyshortcuts="Control+K" onClick={() => useUiStore.getState().setCommandPalette(true)}>
          <BallIcon ball={4} size={18} label="" />
          {t('home.action.logCatch')}
        </button>
        <button type="button" className="hud-btn" onClick={() => navigate(paths.dex())}>
          <Icon name="dex" size={16} />
          {t('home.action.browse')}
        </button>
        <button type="button" className="hud-btn" onClick={() => navigate(paths.living())}>
          <Icon name="grid" size={16} />
          {t('home.action.openLiving')}
        </button>
      </div>
      <p className="dh-hint">{rich('home.hero.hint', { keys: () => <Kbd keys={[isMac ? '⌘' : 'Ctrl', 'K']} />, text: (c) => <span>{c}</span> })}</p>
    </HudSection>
  )
}

// ---------------------------------------------------------------- box equaliser

/** One bar per box of thirty, as high as the box is full: the whole Living Dex at a glance. */
export function BoxesSection({ collection }: { collection: Collection }) {
  const t = useT()
  const ref = useRef<HTMLElement>(null)
  const boxes = useMemo(() => boxFills(collection.slots.map((s) => s.key), collection.caught), [collection])
  const { full, empty } = boxSummary(boxes)
  useRevealOnce(ref, (section) => growIn(section.querySelectorAll('.dh-eq__bar'), 'y', { delay: 120, step: 12, duration: 520 }))

  return (
    <HudSection ref={ref} id="dh-boxes" className="dh-boxes" title={t('home.boxes.title', { count: boxes.length })} aside={<MoreLink href={paths.living()}>{t('home.boxes.more')}</MoreLink>}>
      <div className="dh-eq" role="img" aria-label={t('home.boxes.label', { count: boxes.length, full, empty })} style={{ '--boxes': boxes.length } as CSSProperties}>
        {boxes.map((box) => {
          const fill = ratio(box.caught, box.slots)
          return (
            <i
              key={box.no}
              className={cx('dh-eq__bar', box.caught >= box.slots && 'is-full')}
              style={{ '--f': `${(fill * 100).toFixed(1)}%` } as CSSProperties}
              title={t('home.boxes.box', { number: String(box.no), percent: percent(box.caught, box.slots, 0) })}
            />
          )
        })}
      </div>
    </HudSection>
  )
}

// ---------------------------------------------------------------- status tiles

/** Four figures: slots caught, species, entries and the current streak; the header says whether the save is on disk. */
export function StatusSection({ progress }: { progress: Progress }) {
  const t = useT()
  const saveState = useSaveState()
  const { totals, streaks } = progress
  const tiles = [
    { id: 'caught', value: totals.caught, of: totals.slots, label: t('home.hero.caught') },
    { id: 'species', value: totals.speciesCaught, of: totals.species, label: t('home.hero.stat.species') },
    { id: 'entries', value: totals.entries, of: undefined, label: t('home.hero.stat.entries') },
    { id: 'streak', value: streaks.current, of: undefined, label: t('home.activity.streak.current') }
  ]
  return (
    <HudSection id="dh-status" className="dh-status" title={t('home.status.title')} aside={<span className={cx('dh-save', `dh-save--${saveState}`)}>{t(`settings.mark.${saveState}`)}</span>}>
      <ul className="dh-tiles">
        {tiles.map((tile) => (
          <li key={tile.id} className="hud-panel dh-tile">
            <span className="hud-num dh-tile__num">
              <NumberTicker value={tile.value} duration={800} />
              {tile.of !== undefined && <span className="dh-tile__of"> / {formatCount(tile.of)}</span>}
            </span>
            <span className="hud-small">{tile.label}</span>
          </li>
        ))}
      </ul>
    </HudSection>
  )
}

// ---------------------------------------------------------------- continue the hunt

/** How many suggestions are shown: two rows of four. */
const HUNT_SHOWN = 8

/** "What next": the first Pokémon still missing from the Living Dex, each a link to its Pokédex page. */
export function HuntSection({ progress, missing }: { progress: Progress; missing: number }) {
  const t = useT()
  const ref = useRef<HTMLElement>(null)
  const slots = progress.nextUncaught.slice(0, HUNT_SHOWN)
  useRevealOnce(ref, (section) => void enterStagger(section.querySelectorAll('.dh-hunt__item'), { step: 32, y: 8 }))

  if (slots.length === 0) {
    return (
      <HudSection id="dh-hunt" className="dh-hunt" title={t('home.hunt.done.title')}>
        <div className="hud-panel dh-hunt__done">
          <Icon name="trophy" size={22} />
          <p>{t('home.hunt.done.text')}</p>
        </div>
      </HudSection>
    )
  }

  return (
    <HudSection ref={ref} id="dh-hunt" className="dh-hunt" title={t('home.hunt.title')} aside={<MoreLink href={paths.living()}>{t('home.hunt.missing', { count: missing })}</MoreLink>}>
      <ul className="dh-hunt__list">
        {slots.map((slot) => (
          <li key={slot.key} className="dh-hunt__item">
            <Link href={paths.species(slot.species, slot.form)} className="hud-panel dh-hunt__tile" aria-label={t('home.hunt.tile', { name: slot.label, number: dexNo(slot.species) })}>
              <span className="dh-hunt__art">
                <Sprite path={slot.spritePath(false)} size="fill" resolution={112} silhouette />
              </span>
              <span className="dh-hunt__no" aria-hidden="true">
                {dexNo(slot.species)}
              </span>
              <span className="dh-hunt__name" aria-hidden="true" title={slot.label}>
                {slot.label}
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </HudSection>
  )
}
