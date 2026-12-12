import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import { Link } from 'wouter'
import { BallIcon, GameIcon, ShinyMark, Sprite, SystemIcon, typeColor } from '@renderer/components/pokemon'
import { Chip, Icon, Tooltip, cx } from '@renderer/components/ui'
import { describeEntry } from '@renderer/domain/entries'
import type { Progress } from '@renderer/domain/progress'
import { useT } from '@renderer/i18n'
import { ballName, gameName, typeName } from '@renderer/i18n/terms'
import { burst } from '@renderer/lib/anim'
import { useDex } from '@renderer/lib/data'
import { editEntry, entrySummary } from '@renderer/lib/entry-actions'
import { formatCount, formatDate, percent, ratio, todayIso } from '@renderer/lib/format'
import { paths } from '@renderer/shell/router'
import { useUiStore } from '@renderer/store/ui'
import { SYSTEM_BY_ID } from '@shared/games'
import type { CatchEntry } from '@shared/save-types'
import { coveredTypes, daysText, monthRangeText, recentMonths, regionOfGeneration, roman, timelineSummary, usedBalls, usedGames, usedSystems } from './home-model'
import { growIn, useRevealOnce } from './motion'
import { HudSection, Meter, MoreLink, StatTile } from './parts'

/** Slides a panel's bars in the first time it is on screen. */
function useBars(axis: 'x' | 'y', selector: string) {
  const ref = useRef<HTMLElement>(null)
  useRevealOnce(ref, (panel) => growIn(panel.querySelectorAll(selector), axis, { delay: 140 }))
  return ref
}

// ---------------------------------------------------------------- generations

/** Nine rows, one per generation; each opens the Pokédex narrowed to that generation. */
export function GenerationPanel({ progress, className }: { progress: Progress; className?: string }) {
  const ref = useBars('x', '.dh-bar__fill')
  const t = useT()
  return (
    <HudSection ref={ref} id="dh-gens" className={cx('dh-gens', className)} title={t('home.gens.title')} aside={<MoreLink href={paths.dex()}>{t('home.gens.more')}</MoreLink>}>
      <ol className="dh-gens__list">
        {progress.byGeneration.map((g) => {
          const region = regionOfGeneration(g.gen)
          const done = g.slots > 0 && g.caught >= g.slots
          return (
            <li key={g.gen}>
              <Link href={`${paths.dex()}?gen=${g.gen}`} className={cx('dh-gen', done && 'is-complete')} aria-label={t('home.gens.row', { region, generation: g.name, caught: g.caught, total: g.slots, percent: percent(g.caught, g.slots) })}>
                <span className="dh-gen__numeral" aria-hidden="true">
                  {roman(g.gen)}
                </span>
                <span className="dh-gen__region" aria-hidden="true">
                  {region}
                </span>
                <span className="dh-bar" aria-hidden="true">
                  <span className="dh-bar__fill" style={{ width: `${(ratio(g.caught, g.slots) * 100).toFixed(2)}%` }} />
                </span>
                <span className="dh-gen__count" aria-hidden="true">
                  {formatCount(g.caught)} / {formatCount(g.slots)}
                </span>
                <span className="dh-gen__pct" aria-hidden="true">
                  {done ? <Icon name="check" size={14} strokeWidth={2.4} /> : percent(g.caught, g.slots, 0)}
                </span>
              </Link>
            </li>
          )
        })}
      </ol>
    </HudSection>
  )
}

// ---------------------------------------------------------------- recent catches

const RECENT_SHOWN = 7
const HIGHLIGHT_MS = 4200

/** One catch in the feed: render, name, game and day, ball; opens the entry. */
function FeedRow({ entry, highlight }: { entry: CatchEntry; highlight: boolean }) {
  const dex = useDex()
  const t = useT()
  const view = describeEntry(dex, entry)
  const game = view.game ? gameName(view.game.id) : t('components.game.unknown')
  const ball = view.ball ? (ballName(view.ball.id) ?? view.ball.name) : undefined
  return (
    <button type="button" className={cx('dh-feed__row', entry.shiny && 'is-shiny', highlight && 'is-new')} aria-label={t('components.entry.open', { summary: entrySummary(dex, entry) })} onClick={() => void editEntry(entry.id)}>
      <span className="dh-feed__art">
        <Sprite path={view.sprite.path} size={44} resolution={96} />
      </span>
      <span className="dh-feed__text">
        <span className="dh-feed__name">
          {view.title}
          {entry.shiny && <ShinyMark size={13} label={t('common.shiny')} />}
        </span>
        <span className="dh-feed__meta">
          {game} · {formatDate(view.day)}
        </span>
      </span>
      {view.ball && <BallIcon ball={view.ball} size={22} label={ball ?? ''} />}
      <Icon name="chevron-right" size={14} className="dh-feed__go" />
    </button>
  )
}

/** The newest entries. A catch logged a moment ago is edged in gold and gets a burst of sparkles. */
export function RecentPanel({ progress, className }: { progress: Progress; className?: string }) {
  const recent = progress.recent.slice(0, RECENT_SHOWN)
  const lastCapture = useUiStore((s) => s.lastCapture)
  const [highlight, setHighlight] = useState<string | null>(null)
  const listRef = useRef<HTMLUListElement>(null)
  const newest = recent[0]?.id
  const t = useT()

  // Celebrate a just-logged entry once: this page takes the marker so no other page repeats it.
  useEffect(() => {
    if (lastCapture === null || lastCapture !== newest) return
    const id = useUiStore.getState().consumeLastCapture()
    if (id === null) return
    setHighlight(id)
    burst(listRef.current?.querySelector<HTMLElement>('.dh-feed__item'), { x: 0.08, distance: 56, count: 12 })
  }, [lastCapture, newest])

  // Its own effect: taking the marker above re-runs that one, which must not cancel this timer.
  useEffect(() => {
    if (highlight === null) return
    const timer = setTimeout(() => setHighlight(null), HIGHLIGHT_MS)
    return () => clearTimeout(timer)
  }, [highlight])

  return (
    <HudSection
      id="dh-recent"
      className={cx('dh-recent', className)}
      title={t('home.recent.title')}
      aside={
        <>
          <span className="dh-aside-dim">{t('home.entries', { count: progress.totals.entries })}</span>
          <MoreLink href={paths.journal()}>{t('home.recent.more')}</MoreLink>
        </>
      }
    >
      <ul ref={listRef} className="dh-feed">
        {recent.map((entry) => (
          <li key={entry.id} className="dh-feed__item">
            <FeedRow entry={entry} highlight={entry.id === highlight} />
          </li>
        ))}
      </ul>
      {progress.totals.entries > recent.length && (
        <Link href={paths.journal()} className="dh-feed__all">
          {t('home.recent.all', { count: progress.totals.entries })}
        </Link>
      )}
    </HudSection>
  )
}

// ---------------------------------------------------------------- games and systems

const GAMES_SHOWN = 6

/** The games the user has logged from, most used first, and the consoles behind them. */
export function GamesPanel({ progress, className }: { progress: Progress; className?: string }) {
  const ref = useBars('x', '.home-meter__grow')
  const games = useMemo(() => usedGames(progress.byGame), [progress.byGame])
  const systems = useMemo(() => usedSystems(progress.bySystem), [progress.bySystem])
  const top = games[0]?.entries ?? 0
  const shown = games.slice(0, GAMES_SHOWN)
  const hidden = games.slice(GAMES_SHOWN)
  const unknown = progress.counts.unknownGame
  const t = useT()

  return (
    <HudSection ref={ref} id="dh-games" className={cx('home-games', className)} title={t('home.games.title')} aside={<span className="dh-aside-dim">{games.length === 0 ? t('home.games.eyebrow.none') : t('home.games.eyebrow', { count: games.length, systems: t('home.games.systemCount', { count: systems.length }) })}</span>}>
      {games.length === 0 ? (
        <p className="home-note">{t('home.games.none')}</p>
      ) : (
        <ol className="home-games__list">
          {shown.map((g) => {
            const system = SYSTEM_BY_ID.get(g.game.system)
            const name = gameName(g.game.id)
            return (
              <li key={g.game.id} className="home-game">
                <GameIcon game={g.game} size={38} tooltip={false} alt="" />
                <div className="home-game__name">
                  <span className="home-game__title" title={name}>
                    {name}
                  </span>
                  <span className="home-game__meta">
                    <SystemIcon system={g.game.system} size={14} label="" />
                    <span>{system?.short ?? g.game.system}</span>
                    <span aria-hidden="true">·</span>
                    <span>{t('home.games.species', { count: g.species })}</span>
                    {g.shiny > 0 && (
                      <span className="home-game__shiny">
                        <ShinyMark size={12} label="" />
                        <span aria-hidden="true">{formatCount(g.shiny)}</span>
                        <span className="u-sr-only">{t('home.shiny', { count: g.shiny })}</span>
                      </span>
                    )}
                  </span>
                </div>
                <Meter value={ratio(g.entries, top)} label={t('home.games.share', { game: name })} valueText={t('home.entries', { count: g.entries })} className="home-game__meter" />
                <span className="home-game__count">
                  <b>{formatCount(g.entries)}</b>
                  <span>{t('home.games.entriesWord', { count: g.entries })}</span>
                </span>
              </li>
            )
          })}
        </ol>
      )}

      {hidden.length > 0 && (
        <div className="home-games__more">
          <span className="u-eyebrow">{t('home.games.also')}</span>
          <span className="home-games__more-icons">
            {hidden.map((g) => {
              const text = t('home.games.game', { game: gameName(g.game.id), count: g.entries })
              return (
                <Tooltip key={g.game.id} content={text}>
                  <span className="home-games__more-icon">
                    <GameIcon game={g.game} size={26} tooltip={false} alt={text} />
                  </span>
                </Tooltip>
              )
            })}
          </span>
        </div>
      )}

      {systems.length > 0 && (
        <div className="home-systems">
          <span className="u-eyebrow">{t('home.games.systems')}</span>
          <ul className="home-systems__list">
            {systems.map((s) => (
              <li key={s.system.id}>
                <Chip icon={<SystemIcon system={s.system.id} size={15} label="" />} title={t('home.games.system', { system: s.system.name, count: s.entries, games: t('home.games.gameCount', { count: s.games }) })}>
                  {s.system.short}
                  <span className="home-systems__count">{formatCount(s.entries)}</span>
                </Chip>
              </li>
            ))}
          </ul>
        </div>
      )}

      {unknown > 0 && (
        <p className="home-note">{t('home.games.unknown', { count: unknown })}</p>
      )}
    </HudSection>
  )
}

// ---------------------------------------------------------------- activity

/** Streaks and a twelve-month bar chart of catches. */
export function ActivityPanel({ progress, className }: { progress: Progress; className?: string }) {
  const ref = useBars('y', '.home-month__grow')
  const months = useMemo(() => recentMonths(progress.byMonth, todayIso()), [progress.byMonth])
  const peak = Math.max(1, ...months.map((m) => m.entries))
  const { streaks } = progress
  const summary = timelineSummary(months)
  const t = useT()

  return (
    <HudSection ref={ref} id="dh-activity" className={cx('home-activity', className)} title={t('home.activity.title')} aside={<span className="dh-aside-dim">{monthRangeText(months)}</span>}>
      <ul className="home-streaks">
        <StatTile icon="flame" tone={streaks.current > 0 ? 'catch' : 'neutral'} label={t('home.activity.streak.current')} value={daysText(streaks.current)} note={streaks.caughtToday ? t('home.activity.streak.caughtToday') : streaks.current > 0 ? t('home.activity.streak.logToday') : t('home.activity.streak.starts')} />
        <StatTile icon="trophy" tone={streaks.longest > 0 && streaks.longest === streaks.current ? 'gold' : 'neutral'} label={t('home.activity.streak.best')} value={daysText(streaks.longest)} note={streaks.longest > 0 && streaks.longest === streaks.current ? t('home.activity.streak.stillGoing') : streaks.longestEnd ? t('home.activity.streak.ended', { date: formatDate(streaks.longestEnd) }) : undefined} />
        <StatTile icon="calendar" label={t('home.activity.activeDays')} value={formatCount(streaks.activeDays)} note={streaks.firstDay ? t('home.activity.since', { date: formatDate(streaks.firstDay) }) : undefined} />
      </ul>

      <figure className="home-timeline">
        <ol className="home-timeline__bars" aria-label={t('home.activity.chart', { range: monthRangeText(months) })}>
          {months.map((m) => (
            <li key={m.period} className={cx('home-month', m.current && 'is-current', m.entries === 0 && 'is-empty')}>
              <Tooltip content={m.entries === 0 ? t('home.activity.month.none', { month: m.title }) : m.shiny > 0 ? t('home.activity.month.fullShiny', { month: m.title, count: m.entries, fresh: m.newSlots, shiny: m.shiny }) : t('home.activity.month.full', { month: m.title, count: m.entries, fresh: m.newSlots })}>
                <div className="home-month__column">
                  <span className="home-month__value" aria-hidden="true">
                    {m.entries > 0 ? formatCount(m.entries) : ''}
                  </span>
                  <span className="home-month__track" aria-hidden="true">
                    <span className="home-month__grow" style={{ height: `${m.entries === 0 ? 0 : Math.max(4, (m.entries / peak) * 100)}%` }}>
                      <span className="home-month__fill" />
                    </span>
                  </span>
                  <span className="home-month__label" aria-hidden="true">
                    {m.label}
                  </span>
                  <span className="u-sr-only">{t('home.activity.month.short', { month: m.title, count: m.entries })}</span>
                </div>
              </Tooltip>
            </li>
          ))}
        </ol>
        <figcaption className="home-timeline__caption">{summary}</figcaption>
      </figure>
    </HudSection>
  )
}

// ---------------------------------------------------------------- types

/** Eighteen small bars in the type colours: how much of each type is caught. */
export function TypesPanel({ progress, className }: { progress: Progress; className?: string }) {
  const ref = useBars('x', '.home-meter__grow')
  const types = useMemo(() => coveredTypes(progress.byType), [progress.byType])
  const t = useT()
  return (
    <HudSection ref={ref} id="dh-types" className={cx('home-types', className)} title={t('home.types.title')} aside={<span className="dh-aside-dim">{t('home.types.eyebrow', { count: types.length })}</span>}>
      <ul className="home-types__list" style={{ '--type-rows': Math.ceil(types.length / 2) } as CSSProperties}>
        {types.map((row) => {
          const name = typeName(row.type)
          return (
            <li key={row.type} className="home-type" title={t('home.types.row', { type: name, caught: row.caught, total: row.slots, percent: percent(row.caught, row.slots) })}>
              <span className="home-type__dot" style={{ background: typeColor(row.type) }} aria-hidden="true" />
              <span className="home-type__name">{name}</span>
              <Meter value={ratio(row.caught, row.slots)} color={typeColor(row.type)} size="sm" label={t('home.types.meter', { type: name })} valueText={t('home.types.meterValue', { caught: row.caught, total: row.slots })} className="home-type__meter" />
              <span className="home-type__count" aria-hidden="true">
                <b>{formatCount(row.caught)}</b>/{formatCount(row.slots)}
              </span>
            </li>
          )
        })}
      </ul>
      <p className="home-note home-types__note">{t('home.types.note')}</p>
    </HudSection>
  )
}

// ---------------------------------------------------------------- balls

/** Every ball the user has caught with, most used first. */
export function BallsPanel({ progress, className }: { progress: Progress; className?: string }) {
  const balls = useMemo(() => usedBalls(progress.byBall), [progress.byBall])
  const favourite = balls[0]
  const withBall = progress.totals.entries - progress.counts.noBall
  const noBall = progress.counts.noBall
  const t = useT()

  return (
    <HudSection id="dh-balls" className={cx('home-balls', className)} title={t('home.balls.title')} aside={<span className="dh-aside-dim">{balls.length === 0 ? t('home.balls.eyebrow.none') : t('home.balls.eyebrow', { count: balls.length })}</span>}>
      {favourite === undefined ? (
        <p className="home-note">{t('home.balls.none')}</p>
      ) : (
        <div className="home-balls__body">
          <div className="home-balls__favourite">
            <BallIcon ball={favourite.ball} size={52} label="" />
            <div>
              <div className="u-eyebrow">{t('home.balls.favourite')}</div>
              <div className="home-balls__favourite-name">{ballName(favourite.ball.id) ?? favourite.ball.name}</div>
              <div className="home-balls__favourite-share">{t('home.balls.share', { used: favourite.entries, count: withBall, percent: percent(favourite.entries, withBall, 0) })}</div>
            </div>
          </div>
          <ul className="home-balls__list">
            {balls.map((b) => {
              const ball = ballName(b.ball.id) ?? b.ball.name
              return (
                <li key={b.ball.id}>
                  <Tooltip content={b.shiny > 0 ? t('home.balls.ballShiny', { ball, count: b.entries, shiny: b.shiny }) : t('home.balls.ball', { ball, count: b.entries })}>
                    <span className="home-ball">
                      <BallIcon ball={b.ball} size={26} label="" />
                      <span className="home-ball__count" aria-hidden="true">
                        {formatCount(b.entries)}
                      </span>
                      <span className="u-sr-only">{t('home.balls.ball', { ball, count: b.entries })}</span>
                    </span>
                  </Tooltip>
                </li>
              )
            })}
          </ul>
        </div>
      )}
      {noBall > 0 && favourite !== undefined && (
        <p className="home-note">{t('home.balls.noBall', { count: noBall })}</p>
      )}
    </HudSection>
  )
}
