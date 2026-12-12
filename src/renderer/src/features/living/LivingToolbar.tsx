import { useMemo, type Ref } from 'react'
import { GAME_BY_ID } from '@shared/games'
import { BANK_STORAGE } from '@shared/storage-locations'
import { GameIcon } from '@renderer/components/pokemon'
import { Chip, Icon, SegmentedControl, Select, Tooltip, cx, type SelectOption } from '@renderer/components/ui'
import type { DexOrder } from '@renderer/domain/debut'
import { storageName } from '@renderer/domain/storage'
import { useT } from '@renderer/i18n'
import { formatCount } from '@renderer/lib/format'
import type { LivingMode, LivingView } from './model'
import { OrderControl } from './OrderControl'
import { STORED_NONE, type StoredFilter } from './stored'

/** The "Anywhere" choice of "Stored in": no filter (no storage id is this). */
const STORED_ANY = 'any'

export interface LivingToolbarProps {
  mode: LivingMode
  view: LivingView
  onView: (view: LivingView) => void
  order: DexOrder
  onOrder: (order: DexOrder) => void
  /** A game view: the game's own Pokédex order wins over `order`. */
  orderUnavailable: boolean
  missingOnly: boolean
  onMissingOnly: (on: boolean) => void
  /** Slots still missing in this mode (printed on the "Missing only" chip). */
  missing: number
  /** "Stored in": the place asked for, or null for Anywhere. While set, "Missing only" is off and cannot be used. */
  stored: StoredFilter | null
  /** The places after Anywhere, in order (`storedChoices`). */
  storedChoices: readonly StoredFilter[]
  onStored: (filter: StoredFilter | null) => void
  ref?: Ref<HTMLDivElement>
}

/**
 * The bar that stays at the top while the boxes scroll: how the slots are laid out (boxes or a list,
 * National or debut order) and which are shown ("Missing only", "Stored in"). Finding a Pokémon and
 * jumping to a generation or a box live in the side column (Navigator.tsx).
 */
export function LivingToolbar({ mode, view, onView, order, onOrder, orderUnavailable, missingOnly, onMissingOnly, missing, stored, storedChoices, onStored, ref }: LivingToolbarProps) {
  const t = useT()

  const storedOptions = useMemo<SelectOption<string>[]>(
    () => [
      { value: STORED_ANY, label: t('living.toolbar.stored.anywhere') },
      ...storedChoices.map((id): SelectOption<string> => {
        if (id === STORED_NONE) return { value: id, label: t('living.toolbar.stored.none') }
        const game = GAME_BY_ID.get(id)
        const icon = game ? <GameIcon game={game} size={20} tooltip={false} alt="" /> : id === BANK_STORAGE ? <Icon name="database" size={16} /> : undefined
        return { value: id, label: storageName(id) ?? id, ...(icon && { icon }) }
      })
    ],
    [storedChoices, t]
  )

  return (
    <div ref={ref} className={cx('ld-toolbar', mode === 'shiny' && 'is-shiny')} role="group" aria-label={t('living.toolbar.label')}>
      <SegmentedControl
        label={t('living.toolbar.view')}
        value={view}
        onChange={onView}
        options={[
          { value: 'boxes', label: t('living.toolbar.view.boxes'), icon: 'box' },
          { value: 'list', label: t('living.toolbar.view.list'), icon: 'grid' }
        ]}
      />
      <OrderControl value={order} onChange={onOrder} unavailable={orderUnavailable} />
      <Tooltip content={t('living.toolbar.missingOnly.unavailable')} disabled={stored === null} placement="bottom">
        <Chip icon="filter" tone={mode === 'shiny' ? 'gold' : 'accent'} selected={missingOnly} disabled={stored !== null} onClick={() => onMissingOnly(!missingOnly)}>
          {t('living.toolbar.missingOnly')}
          <span className="ld-toolbar__count"> {formatCount(missing)}</span>
        </Chip>
      </Tooltip>
      <div className="ld-stored">
        <span className="ld-stored__label" aria-hidden="true">
          {t('living.toolbar.stored')}
        </span>
        <Select<string>
          size="sm"
          wrapperClassName="ld-stored__select"
          ariaLabel={t('living.toolbar.stored')}
          icon="box"
          options={storedOptions}
          value={stored ?? STORED_ANY}
          onChange={(value) => onStored(value === STORED_ANY ? null : value)}
        />
      </div>
    </div>
  )
}
