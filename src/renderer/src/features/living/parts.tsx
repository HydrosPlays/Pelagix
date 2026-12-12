import { useEffect, useState, type ReactNode } from 'react'
import { Button, Icon, cx, type IconName } from '@renderer/components/ui'
import { GamePicker } from '@renderer/features/pokedex/GamePicker'
import { useT } from '@renderer/i18n'
import type { Dex } from '@renderer/lib/data'
import { ratio } from '@renderer/lib/format'

/** Percentage for a readout: one decimal, and never 0 or 100 unless that is exact. */
export function shownPercent(part: number, total: number): { value: number; decimals: number } {
  if (total <= 0 || part <= 0) return { value: 0, decimals: 0 }
  if (part >= total) return { value: 100, decimals: 0 }
  return { value: Math.min(99.9, Math.max(0.1, Math.round(ratio(part, total) * 1000) / 10)), decimals: 1 }
}

const RING_R = 52
const RING_C = 2 * Math.PI * RING_R

/**
 * The page's completion ring, drawn like Home's activity rings: a neon arc (gold in shiny mode and
 * once complete) that sweeps to its value once. `label` and `valueText` make it a meter for screen readers.
 */
export function DexRing({ value, tone, label, valueText, children }: { value: number; tone: 'neon' | 'gold'; label: string; valueText: string; children?: ReactNode }) {
  const [armed, setArmed] = useState(false)
  useEffect(() => {
    const timer = setTimeout(() => setArmed(true), 60)
    return () => clearTimeout(timer)
  }, [])
  const v = Math.min(1, Math.max(0, value))
  const drawn = v === 0 ? 0 : Math.max(RING_C * v, 2)
  return (
    <div className={cx('ld-ring', `ld-ring--${tone}`)} role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(v * 100)} aria-valuetext={valueText}>
      <svg viewBox="0 0 120 120" aria-hidden="true">
        <circle className="ld-ring__bg" cx="60" cy="60" r={RING_R} />
        <circle className="ld-ring__fg" cx="60" cy="60" r={RING_R} strokeDasharray={`${armed ? drawn : 0} ${RING_C}`} strokeOpacity={armed && drawn > 0 ? 1 : 0} />
      </svg>
      <span className="ld-ring__value">{children}</span>
    </div>
  )
}

export type BannerTone = 'info' | 'accent' | 'gold'

/** A line across the page that says something about the whole collection (rules changed, complete, nothing yet), in a chamfered panel. */
export function Banner({ tone, icon, children, action, status = false }: { tone: BannerTone; icon: IconName; children: ReactNode; action?: ReactNode; status?: boolean }) {
  return (
    <div className={cx('ld-banner', `ld-banner--${tone}`)} role={status ? 'status' : undefined}>
      <Icon name={icon} size={18} />
      <p>{children}</p>
      {action}
    </div>
  )
}

/**
 * "Obtainable in": with a game chosen the page shows only what that game has, in its Pokédex
 * order, filled by what was obtained there. The same choice as the Pokédex's (useGameView).
 */
export function GameRow({ dex, game, onGame }: { dex: Dex; game: string | null; onGame: (game: string | null) => void }) {
  const t = useT()
  return (
    <div className={cx('ld-game', game !== null && 'is-set')} role="group" aria-label={t('pokedex.game.obtainableIn')}>
      <span className="ld-game__label" aria-hidden="true">
        {t('pokedex.game.obtainableIn')}
      </span>
      <GamePicker dex={dex} value={game} onChange={onGame} wrapperClassName="ld-game__picker" />
      <span className="ld-game__hint">{game === null ? t('pokedex.game.hint.none') : t('pokedex.game.hint.chosen')}</span>
      {game !== null && (
        <Button variant="ghost" size="sm" icon="close" onClick={() => onGame(null)}>
          {t('pokedex.game.showAll')}
        </Button>
      )}
    </div>
  )
}
