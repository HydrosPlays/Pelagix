import { Link, useLocation } from 'wouter'
import { Icon, Tooltip, cx } from '@renderer/components/ui'
import { useCollection } from '@renderer/domain/slots'
import { UpdateIndicator } from '@renderer/features/updates/UpdateIndicator'
import { BoxJog } from '@renderer/features/living/BoxJog' // step 2
import { useT } from '@renderer/i18n'
import { speciesName } from '@renderer/i18n/terms'
import { useDex } from '@renderer/lib/data'
import { isDev } from '@renderer/lib/env'
import { dexNo, formatCount, percent, ratio } from '@renderer/lib/format'
import { navigate, paths } from './router'
import { matchRoute, NAV_ITEMS, routeTitle } from './routes'

/** Labels longer than this get a tighter setting, so one word fits the key ("Einstellungen"). */
const LONG_LABEL = 11

const RING_R = 21
const RING_C = 2 * Math.PI * RING_R

/** The Living Dex figure the old sidebar had: a small screen in the frame with the completion. */
function ProgressFigure() {
  const t = useT()
  const { totals } = useCollection()
  const done = ratio(totals.caught, totals.slots)
  const text = t('shell.nav.progress.count', { caught: totals.caught, total: totals.slots })
  return (
    <Tooltip content={t('shell.nav.progress.tooltip', { count: text, percent: percent(totals.caught, totals.slots) })} placement="right">
      <Link href={paths.living()} className={cx('frame-progress', done >= 1 && 'is-complete')} aria-label={t('shell.nav.progress.label', { count: text })} data-frame-progress="">
        <span className="frame-progress__dial" aria-hidden="true">
          <svg viewBox="0 0 48 48" width="48" height="48">
            <circle className="frame-progress__track" cx="24" cy="24" r={RING_R} />
            {/* No arc at all for nothing caught: a round cap on an empty dash would still draw a dot. */}
            {done > 0 && <circle className="frame-progress__arc" cx="24" cy="24" r={RING_R} strokeDasharray={`${Math.max(1.5, RING_C * done)} ${RING_C}`} transform="rotate(-90 24 24)" />}
          </svg>
          <span className="frame-progress__pct">{percent(totals.caught, totals.slots, 0)}</span>
        </span>
        <span className="frame-progress__count" aria-hidden="true">
          {formatCount(totals.caught)}
          <span>/{formatCount(totals.slots)}</span>
        </span>
      </Link>
    </Tooltip>
  )
}

/**
 * The jog wheel: steps through whatever the screen holds a series of. On a Pokémon's page that is
 * the Pokédex (previous / next Pokémon); elsewhere it has nothing to turn, so it is not drawn.
 */
function JogWheel({ path }: { path: string }) {
  const t = useT()
  const dex = useDex()
  const route = matchRoute(path)
  if (route?.id !== 'species') return null
  const species = dex.species(Number(path.split('/')[2]))
  if (!species) return null
  const index = dex.speciesList.indexOf(species)
  const previous = index > 0 ? dex.speciesList[index - 1] : undefined
  const next = index >= 0 ? dex.speciesList[index + 1] : undefined
  // Same step as the page's own previous / next buttons: Back still leaves the Pokémon pages.
  const go = (id: number): void => navigate(paths.species(id), { replace: true, state: window.history.state })
  return (
    <div className="frame-jog" role="group" aria-label={t('shell.jog.label')}>
      <button
        type="button"
        className="frame-jog__half frame-jog__half--prev"
        disabled={!previous}
        aria-label={previous ? t('species.nav.previous', { number: dexNo(previous.id), name: speciesName(previous) }) : undefined}
        onClick={() => previous && go(previous.id)}
      >
        <Icon name="chevron-left" size={18} />
      </button>
      <button
        type="button"
        className="frame-jog__half frame-jog__half--next"
        disabled={!next}
        aria-label={next ? t('species.nav.next', { number: dexNo(next.id), name: speciesName(next) }) : undefined}
        onClick={() => next && go(next.id)}
      >
        <Icon name="chevron-right" size={18} />
      </button>
    </div>
  )
}

/** The left rail of the frame: one chamfered key per section, the jog wheel, the update marker and the Living Dex figure. */
export function NavRail() {
  const t = useT()
  const [location] = useLocation()
  const kit = routeTitle('kit')
  const activeNav = matchRoute(location)?.nav ?? null

  return (
    <nav className="frame-rail" aria-label={t('shell.nav.label')}>
      <ul className="frame-rail__list">
        {NAV_ITEMS.map((item) => {
          const active = item.id === activeNav
          return (
            <li key={item.id}>
              <Link href={item.href} className={cx('frame-key', active && 'is-active')} aria-current={active ? 'page' : undefined}>
                <span className="frame-key__glow" aria-hidden="true">
                  <span className="frame-key__cap">
                    <Icon name={item.icon} size={21} strokeWidth={1.8} />
                  </span>
                </span>
                <span className={cx('frame-key__label', item.label.length > LONG_LABEL && 'is-long')}>{item.label}</span>
              </Link>
            </li>
          )
        })}
        {isDev && (
          <li>
            <Link href={paths.kit()} className={cx('frame-key', 'frame-key--minor', activeNav === 'kit' && 'is-active')} aria-current={activeNav === 'kit' ? 'page' : undefined}>
              <span className="frame-key__glow" aria-hidden="true">
                <span className="frame-key__cap">
                  <Icon name="layers" size={18} />
                </span>
              </span>
              <span className="frame-key__label">{kit}</span>
            </Link>
          </li>
        )}
      </ul>

      <div className="frame-rail__foot">
        <JogWheel path={location} />
        {/* step 2: on the Living Dex and the HOME Dex the wheel pages through the boxes (features/living/jog.ts). */}
        <BoxJog />
        {/* Only there while a newer version is on offer. */}
        <UpdateIndicator collapsed />
        <ProgressFigure />
      </div>
    </nav>
  )
}
