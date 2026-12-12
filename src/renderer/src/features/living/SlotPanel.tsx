import { useId, type KeyboardEvent, type ReactNode } from 'react'
import type { CatchEntry } from '@shared/save-types'
import { isInHome } from '@shared/storage-locations'
import { BallIcon, FormCategoryTag, GameIcon, GenderIcon, ShinyMark, Sprite, TypeBadges } from '@renderer/components/pokemon'
import { Icon, Switch, cx } from '@renderer/components/ui'
import { fillingEntries, homeStatus, shownEntry, type HomeState } from '@renderer/domain/home'
import { storageName } from '@renderer/domain/storage'
import type { Collection, LivingSlot } from '@renderer/domain/slots'
import { rich, useT } from '@renderer/i18n'
import { ballName, gameShortName } from '@renderer/i18n/terms'
import { useDex } from '@renderer/lib/data'
import { dexNo, formatDate } from '@renderer/lib/format'
import { boxIndexAt, boxName, buildBoxes, cellCode, slotInfo, type LivingMode } from './model'

export interface SlotPanelProps {
  /** The selected slot, or null before there is one (nothing shown in this view). */
  slot: LivingSlot | null
  /** Its index in `collection.slots`. */
  index: number
  collection: Collection
  mode: LivingMode
  /** Open the slot's drawer: every entry, with its menu (and, on the HOME Dex, its own HOME switch). */
  onEntries: (slot: LivingSlot) => void
  /** Open the entry editor aimed at exactly this slot. */
  onLog: (slot: LivingSlot) => void
  /** Go to the Pokédex page of this Pokémon and form. */
  onFind: (slot: LivingSlot) => void
  /** Escape in the panel: back to the slot in the grid. */
  onBack: () => void
  /** HOME Dex only: where the slot stands in Pokémon HOME, and the switch of the one entry that fills it. */
  home?: { state: HomeState; onToggle: (entry: CatchEntry, on: boolean) => void }
}

/**
 * The selected slot, as the mockup's projection: the render floating over a holo projector, the
 * name, where it stands, the newest entry that fills it in a small table, and the three ways on
 * (all entries, where to find it, log one). Follows the grid's selection; not modal.
 */
export function SlotPanel({ slot, index, collection, mode, onEntries, onLog, onFind, onBack, home }: SlotPanelProps) {
  const t = useT()
  const dex = useDex()
  const titleId = useId()
  if (!slot) return null

  const shiny = mode === 'shiny'
  const info = slotInfo(collection, slot.key, mode)
  const entry = shownEntry(collection, slot.key, shiny)
  const form = dex.form(slot.species, slot.form)
  const types = form?.types ?? []
  const boxes = buildBoxes(collection.slots)
  const box = boxes[boxIndexAt(boxes, index)]
  const filling = home ? fillingEntries(collection, slot.key, shiny) : []
  const only = filling.length === 1 ? filling[0] : undefined
  const statusText = home ? homeStatus(home.state, shiny) : info.filled ? (shiny ? t('living.status.shinyCaught') : t('living.status.caught')) : shiny ? t('living.status.noShiny') : t('living.status.missing')
  const lit = home ? home.state === 'home' : info.filled

  const onKeyDown = (event: KeyboardEvent<HTMLElement>): void => {
    if (event.key !== 'Escape' || event.defaultPrevented) return
    if ((event.target as HTMLElement).closest('[role="listbox"], [role="menu"], [aria-expanded="true"]')) return
    event.preventDefault()
    onBack()
  }

  const rows: Array<{ key: string; label: string; value: ReactNode }> = entry
    ? [
        { key: 'game', label: t('living.panel.game'), value: <span className="ld-kv__game"><GameIcon game={entry.game} size={18} tooltip={false} alt="" />{gameShortName(entry.game)}</span> },
        { key: 'date', label: t('living.panel.date'), value: formatDate(entry.date ?? entry.createdAt) },
        ...(entry.ball !== undefined ? [{ key: 'ball', label: t('living.panel.ball'), value: <span className="ld-kv__ball"><BallIcon ball={entry.ball} size={16} label="" />{ballName(entry.ball) ?? ''}</span> }] : []),
        { key: 'stored', label: t('living.toolbar.stored'), value: storageName(entry.storage) ?? t('living.toolbar.stored.none') }
      ]
    : []

  return (
    <section className={cx('ld-panel', shiny && 'is-shiny', lit ? 'is-lit' : 'is-dark')} aria-labelledby={titleId} onKeyDown={onKeyDown}>
      <header className="hud-hd ld-side__hd">
        <h2 className="hud-hd__title">{t('living.panel.title')}</h2>
        {box && (
          <div className="hud-hd__aside" title={boxName(box)}>
            <span className="ld-side__clip">{t('living.panel.place', { box: t('living.box.name', { number: box.no }), cell: cellCode(box, index) })}</span>
          </div>
        )}
      </header>

      <div className="ld-proj" aria-hidden="true">
        <span className="ld-proj__disc" />
        <span className="ld-proj__cone" />
        <span className="ld-proj__art">
          {/* Drawn at most 152 px wide (.ld-proj__art): the 256 px thumbnail, not the 384. */}
          <Sprite key={slot.key} path={slot.spritePath(shiny)} size="fill" resolution={152} lazy={false} silhouette={!info.filled} alt="" />
        </span>
      </div>

      <h3 id={titleId} className="ld-panel__name">
        {slot.label}
        {shiny && info.filled && <ShinyMark size={16} label="" />}
      </h3>
      <p className="ld-panel__meta">
        <span>{dexNo(slot.species)}</span>
        <span className={cx('ld-panel__status', lit && 'is-lit')}>
          <span className="ld-panel__dot" aria-hidden="true" />
          {statusText}
        </span>
      </p>

      <div className="ld-panel__facts">
        {types.length > 0 && <TypeBadges types={types} size="sm" />}
        {form && slot.cat !== 'base' && <FormCategoryTag cat={slot.cat} region={form.region} />}
        {slot.gmax && <span className="ld-panel__fact">{t('living.drawer.gmax')}</span>}
        {slot.gender && (
          <span className="ld-panel__fact">
            <GenderIcon gender={slot.gender} size={13} />
            {slot.gender === 'm' ? t('common.male') : t('common.female')}
          </span>
        )}
        {!shiny && info.hasShiny && (
          <span className="ld-panel__fact is-shiny">
            <ShinyMark size={13} label="" />
            {t('living.drawer.shinyOwned')}
          </span>
        )}
      </div>

      {entry ? (
        <dl className="ld-kv">
          {rows.map((row) => (
            <div key={row.key} className="ld-kv__row">
              <dt>{row.label}</dt>
              <dd>{row.value}</dd>
            </div>
          ))}
        </dl>
      ) : (
        <p className="ld-panel__note">
          {shiny && info.total > 0 ? t('living.drawer.regularOnly', { count: info.total }) : rich(info.total === 0 && !shiny ? 'living.drawer.emptyIdle' : 'living.drawer.empty', { b: (text) => <b>{text}</b> })}
        </p>
      )}

      {home && only && <Switch reverse className="ld-panel__home" checked={isInHome(only)} onChange={(on) => home.onToggle(only, on)} label={t('living.drawer.inHome')} />}

      <div className="ld-panel__actions">
        {info.total > 0 && (
          <button type="button" className="hud-btn ld-panel__btn" onClick={() => onEntries(slot)}>
            <Icon name="list" size={15} />
            {t('living.panel.allEntries', { count: info.total })}
          </button>
        )}
        <button type="button" className="hud-btn ld-panel__btn" onClick={() => onFind(slot)}>
          <Icon name="map-pin" size={15} />
          {t('living.drawer.find')}
        </button>
        <button type="button" className="hud-btn hud-btn--go ld-panel__btn ld-panel__log" data-panel-primary="" onClick={() => onLog(slot)}>
          <Icon name={shiny ? 'sparkle' : 'plus'} size={15} />
          {t('living.drawer.log')}
        </button>
      </div>
    </section>
  )
}
