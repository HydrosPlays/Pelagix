import type { ReactNode } from 'react'
import { Link } from 'wouter'
import type { DexRules } from '@shared/save-types'
import { ShinyMark } from '@renderer/components/pokemon'
import { NumberTicker, SegmentedControl, cx } from '@renderer/components/ui'
import type { CollectionTotals } from '@renderer/domain/slots'
import { rich, useT } from '@renderer/i18n'
import { formatCount, ratio } from '@renderer/lib/format'
import { paths } from '@renderer/shell/router'
import { rulesLine, type LivingMode, type LivingStats } from './model'
import { DexRing, shownPercent } from './parts'

export interface LivingHeroProps {
  mode: LivingMode
  onMode: (mode: LivingMode) => void
  stats: LivingStats
  /** Totals of the whole collection, whatever the mode. */
  totals: CollectionTotals
  /** Species with at least one shiny entry. */
  shinySpecies: number
  rules: DexRules
  boxes: number
  /** Short name of the game the page is narrowed to ("Sword"): the numbers count that game only. */
  game?: string
  /** "Obtainable in", under the readout. */
  children?: ReactNode
}

/** The page header in the HUD style: the title and the rules in force, then the readout (ring, count, mode, boxes and species). */
export function LivingHero({ mode, onMode, stats, totals, shinySpecies, rules, boxes, game, children }: LivingHeroProps) {
  const t = useT()
  const shiny = mode === 'shiny'
  const complete = stats.slots > 0 && stats.filled === stats.slots
  const pct = shownPercent(stats.filled, stats.slots)
  const left = stats.slots - stats.filled
  const unit = game === undefined ? t(shiny ? 'living.hero.unitShiny' : 'living.hero.unit') : t(shiny ? 'living.hero.unitShinyGame' : 'living.hero.unitGame', { game })
  const countText =
    game === undefined
      ? t(shiny ? 'living.hero.countShiny' : 'living.hero.count', { filled: stats.filled, count: stats.slots })
      : t(shiny ? 'living.hero.countShinyGame' : 'living.hero.countGame', { filled: stats.filled, count: stats.slots, game })
  const bold = { b: (text: ReactNode) => <b>{text}</b> }

  return (
    <header className={cx('ld-head', shiny && 'is-shiny', complete && 'is-complete')}>
      <div className="hud-hd ld-head__hd">
        <h1 className="hud-hd__title ld-head__title">
          {shiny && <ShinyMark size={13} label="" />}
          {shiny ? t('living.hero.titleShiny') : t('living.hero.title')}
        </h1>
        <div className="hud-hd__aside ld-head__rules">
          <span className="ld-head__rules-text">{rulesLine(rules, stats.slots, game)}</span>
          <Link href={paths.settings()}>{t('living.rules.change')}</Link>
        </div>
      </div>

      <div className="ld-readout">
        <DexRing value={ratio(stats.filled, stats.slots)} tone={shiny || complete ? 'gold' : 'neon'} label={shiny ? t('living.hero.ringShiny') : t('living.hero.ring')} valueText={countText}>
          <NumberTicker value={pct.value} decimals={pct.decimals} />
          <small>%</small>
        </DexRing>

        <div className="ld-readout__main">
          <p className="ld-readout__count">
            <NumberTicker value={stats.filled} className="ld-readout__big" />
            <span className="ld-readout__of">/ {formatCount(stats.slots)}</span>
            <span className="ld-readout__unit">{unit}</span>
          </p>
          <p className="ld-readout__second">
            {shiny ? (
              <span>{rich('living.hero.anyColour', bold, { count: totals.caught })}</span>
            ) : (
              <span className="ld-readout__shiny">
                <ShinyMark size={13} label="" />
                {rich('living.hero.shiny', bold, { count: totals.shiny })}
              </span>
            )}
            <span className="ld-readout__dot" aria-hidden="true" />
            <span>{complete ? t('living.hero.done') : t('living.hero.toGo', { count: left })}</span>
          </p>
        </div>

        <div className="ld-readout__side">
          <SegmentedControl
            className="ld-readout__mode"
            label={t('living.hero.mode')}
            value={mode}
            onChange={onMode}
            options={[
              { value: 'normal', label: t('living.hero.mode.normal'), icon: 'pokeball' },
              { value: 'shiny', label: t('common.shiny'), icon: 'sparkle' }
            ]}
          />
          <dl className="ld-stats">
            <div className="ld-stat">
              <dt>{t('living.hero.boxesComplete')}</dt>
              <dd>
                <b>{formatCount(stats.boxesComplete)}</b>/{formatCount(boxes)}
              </dd>
            </div>
            <div className="ld-stat">
              <dt>{shiny ? t('living.hero.speciesShiny') : t('living.hero.species')}</dt>
              <dd>
                <b>{formatCount(shiny ? shinySpecies : totals.speciesCaught)}</b>/{formatCount(totals.species)}
              </dd>
            </div>
          </dl>
        </div>
      </div>
      {children}
    </header>
  )
}
