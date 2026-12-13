import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useParams, useSearch } from 'wouter'
import type { FormSummary, SpeciesSummary } from '@shared/dex-types'
import type { CatchEntry } from '@shared/save-types'
import { GenderIcon, Sprite, TypeBadges } from '@renderer/components/pokemon'
import { Button, cx, EmptyState, Icon, Skeleton, Tag, useScrollParent } from '@renderer/components/ui'
import type { SourcePreset } from '@renderer/domain/encounters'
import { generationName } from '@renderer/domain/generation'
import { useT } from '@renderer/i18n'
import { flavorText, formFullName, formLabel, speciesGenus, speciesName } from '@renderer/i18n/terms'
import { motionOK } from '@renderer/lib/anim'
import { useDex, type Dex } from '@renderer/lib/data'
import { dexNo, percent as percentOf } from '@renderer/lib/format'
import { routeTitle } from '@renderer/shell/route-names'
import { navigate, paths } from '@renderer/shell/router'
import { useEntriesForSpecies } from '@renderer/store/save'
import { useUiStore } from '@renderer/store/ui'
import { FamilyTree } from './FamilyTree'
import { FormPicker } from './FormPicker'
import { useSpeciesDetailRetry, type DetailState } from './hooks'
import { findOrigin, NO_ORIGIN, type Origin } from './origin'
import { genderSplit, heightParts, manualPreset, regionalNumbers, tagLabel, weightParts, type Measure, type ViewChoices } from './sources'
import { SpeciesEntries } from './SpeciesEntries'
import { SpeciesHero, type Celebration, type HeroView } from './SpeciesHero'
import { SpSection } from './SpSection'
import { WhereToFind } from './WhereToFind'
import './SpeciesPage.css'

// ---------------------------------------------------------------- navigation

/** How many Pokémon pages deep the user has clicked since leaving a list; kept in history state. */
const DEPTH_KEY = 'pelagixSpeciesDepth'

function currentDepth(): number {
  const state: unknown = window.history.state
  const depth = typeof state === 'object' && state !== null ? (state as Record<string, unknown>)[DEPTH_KEY] : undefined
  return typeof depth === 'number' && Number.isInteger(depth) && depth > 0 ? depth : 0
}

/** Another Pokémon or form in place of this one (previous / next, form picker): Back still leaves the page. */
function replaceWith(id: number, form?: number): void {
  navigate(paths.species(id, form), { replace: true, state: window.history.state })
}

/** Following a link to another Pokémon: a new history entry that remembers how deep it is. */
function openSpecies(id: number, form?: number): void {
  navigate(paths.species(id, form), { state: { [DEPTH_KEY]: currentDepth() + 1 } })
}

interface NavigationLike {
  entries?: () => Array<{ url?: string | null; index: number }>
  currentEntry?: { index: number } | null
}

/**
 * The page Back leads to: the one this run of Pokémon pages was opened from (see findOrigin), or
 * the Pokédex, opened afresh, when there is none.
 */
function readOrigin(): Origin {
  const navigation = (window as unknown as { navigation?: NavigationLike }).navigation
  try {
    const entries = navigation?.entries?.() ?? []
    const at = navigation?.currentEntry?.index
    if (entries.length > 0 && typeof at === 'number') return findOrigin(entries.map((entry) => entry.url ?? ''), at) ?? NO_ORIGIN
  } catch {
    // No Navigation API here (or it refused): use the remembered depth instead.
  }
  // Without the Navigation API the list behind the Pokémon pages cannot be named: it was the Pokédex before 1.0.1.
  const steps = currentDepth() + 1
  return window.history.length > steps ? { route: 'dex', steps: -steps } : NO_ORIGIN
}

/** Back the way the browser's Back button would, so that page's scroll position, selection and filters are as they were. */
function goBackTo(origin: Origin): void {
  if (origin.steps < 0) window.history.go(origin.steps)
  else navigate(paths.dex())
}

const ARROW_BLOCKERS = 'input, textarea, select, [contenteditable="true"], [role="radiogroup"], [role="tablist"], [role="listbox"], [role="menu"], [role="combobox"], [role="grid"], [role="slider"], [role="spinbutton"], [role="dialog"]'

// ---------------------------------------------------------------- pieces

function Neighbour({ species, direction }: { species: SpeciesSummary | undefined; direction: 'prev' | 'next' }) {
  const t = useT()
  if (!species) return <span className="sp-nav__gap" aria-hidden="true" />
  const label = t(direction === 'prev' ? 'species.nav.previous' : 'species.nav.next', { number: dexNo(species.id), name: speciesName(species) })
  return (
    <button type="button" className={`sp-neighbour sp-neighbour--${direction}`} aria-label={label} aria-keyshortcuts={direction === 'prev' ? 'ArrowLeft' : 'ArrowRight'} onClick={() => replaceWith(species.id)}>
      {direction === 'prev' && <Icon name="chevron-left" size={16} className="sp-neighbour__chev" />}
      <Sprite species={species} size={30} />
      <span className="sp-neighbour__text">
        <span className="sp-neighbour__no">{dexNo(species.id)}</span>
        <span className="sp-neighbour__name">{speciesName(species)}</span>
      </span>
      {direction === 'next' && <Icon name="chevron-right" size={16} className="sp-neighbour__chev" />}
    </button>
  )
}

function GenderRatio({ species, form }: { species: SpeciesSummary; form: FormSummary }) {
  const t = useT()
  const split = genderSplit(species.genderRate)
  if (!split) {
    return (
      <span className="sp-gender sp-gender--none">
        <GenderIcon gender="n" size={16} />
        <span className="sp-tile__value">{t('common.genderless')}</span>
      </span>
    )
  }
  const percent = (value: number): string => percentOf(value, 100)
  const fixed = form.gender
  const text = (fixed ? fixed === 'm' : split.female === 0) ? t('species.about.gender.male') : (fixed ? fixed === 'f' : split.male === 0) ? t('species.about.gender.female') : t('species.about.gender.split', { male: percent(split.male), female: percent(split.female) })
  const male = fixed ? (fixed === 'm' ? 100 : 0) : split.male
  return (
    <span className="sp-gender" role="img" aria-label={text}>
      <span className="sp-gender__text" aria-hidden="true">
        {male > 0 && (
          <span className="sp-gender__m">
            <GenderIcon gender="m" size={14} />
            {percent(male)}
          </span>
        )}
        {male < 100 && (
          <span className="sp-gender__f">
            <GenderIcon gender="f" size={14} />
            {percent(100 - male)}
          </span>
        )}
      </span>
      <span className="sp-gender__bar" aria-hidden="true">
        <span className="sp-gender__male" style={{ flexGrow: male }} />
        <span className="sp-gender__female" style={{ flexGrow: 100 - male }} />
      </span>
    </span>
  )
}

/** A data tile: the metric figure large, the imperial one under it, the label last. */
function MeasureTile({ label, value, detail }: { label: string; value: Measure | null; detail: DetailState }) {
  return (
    <div className="hud-panel sp-tile">
      <dt className="sp-tile__label">{label}</dt>
      <dd className="sp-tile__body">
        {value ? (
          <>
            <span className="sp-tile__value">{value.metric}</span>
            <span className="sp-tile__sub">{value.imperial}</span>
          </>
        ) : detail.error ? (
          <span className="sp-tile__value">–</span>
        ) : (
          <Skeleton variant="text" width={84} />
        )}
      </dd>
    </div>
  )
}

function About({ dex, species, form, detail, shiny }: { dex: Dex; species: SpeciesSummary; form: FormSummary; detail: DetailState; shiny: boolean }) {
  const t = useT()
  const [allNumbers, setAllNumbers] = useState(false)
  const data = detail.data
  const numbers = useMemo(() => (data ? regionalNumbers(data.dex) : []), [data])
  const shownNumbers = allNumbers ? numbers : numbers.slice(0, 5)
  const current = useMemo(() => ({ species: species.id, form: form.f }), [species.id, form.f])

  return (
    <div className="sp-about">
      <SpSection id="sp-about-title" title={t('species.about.title')}>
        {data ? (
          <p className="sp-about__flavor u-selectable">{flavorText(species.id, data.flavor)}</p>
        ) : detail.error ? (
          <div className="sp-about__error" role="alert">
            <Icon name="warning" size={16} />
            <span>{t('species.about.flavorError')}</span>
            <Button size="sm" icon="refresh" onClick={detail.retry}>
              {t('species.retry')}
            </Button>
          </div>
        ) : (
          <div className="sp-about__flavor" aria-busy="true">
            <Skeleton variant="text" width="96%" />
            <Skeleton variant="text" width="88%" />
            <Skeleton variant="text" width="52%" />
          </div>
        )}

        <dl className="sp-tiles">
          <MeasureTile label={t('species.about.height')} value={data ? heightParts(data.height) : null} detail={detail} />
          <MeasureTile label={t('species.about.weight')} value={data ? weightParts(data.weight) : null} detail={detail} />
          <div className="hud-panel sp-tile sp-tile--gender">
            <dt className="sp-tile__label">{t('species.about.gender')}</dt>
            <dd className="sp-tile__body">
              <GenderRatio species={species} form={form} />
            </dd>
          </div>
        </dl>

        {(numbers.length > 0 || detail.loading) && (
          <div className="sp-numbers">
            <h3 className="sp-numbers__title">{t('species.about.regional')}</h3>
            {data ? (
              <ul className="sp-numbers__list">
                {shownNumbers.map((n) => (
                  <li key={n.key} className="sp-number">
                    <span>{n.label}</span>
                    <b>{n.number}</b>
                  </li>
                ))}
                {numbers.length > 5 && (
                  <li>
                    <button type="button" className="sp-numbers__toggle" aria-expanded={allNumbers} onClick={() => setAllNumbers(!allNumbers)}>
                      {allNumbers ? t('species.showFewer') : t('species.about.regional.more', { count: numbers.length - 5 })}
                    </button>
                  </li>
                )}
              </ul>
            ) : (
              <Skeleton variant="text" width="70%" />
            )}
          </div>
        )}
      </SpSection>

      <SpSection id="sp-family-title" className="sp-family" title={t('species.about.family')}>
        {data ? <FamilyTree dex={dex} family={data.family} current={current} shiny={shiny} onOpen={(s, f) => (s === species.id ? replaceWith(s, f) : openSpecies(s, f))} /> : detail.error ? <p className="sp-fam__alone">{t('species.about.family.error')}</p> : <Skeleton height={76} radius={0} width="60%" />}
      </SpSection>
    </div>
  )
}

function UnknownSpecies({ id }: { id: string | undefined }) {
  const t = useT()
  return (
    <div className="page">
      <EmptyState
        size="lg"
        icon="search"
        title={t('species.unknown.title')}
        description={id ? t('species.unknown.description', { id }) : t('species.unknown.noId')}
        action={
          <Button variant="primary" icon="dex" onClick={() => navigate(paths.dex())}>
            {t('species.unknown.open')}
          </Button>
        }
      />
    </div>
  )
}

// ---------------------------------------------------------------- the page

function SpeciesView({ dex, species }: { dex: Dex; species: SpeciesSummary }) {
  const t = useT()
  const search = useSearch()
  // Read on every render: each navigation that could change where Back leads also changes the location this page renders.
  const origin = readOrigin()
  const scroller = useScrollParent()
  const whereRef = useRef<HTMLHeadingElement>(null)

  const forms = useMemo(() => species.forms.filter((f) => f.cat !== 'hidden'), [species])
  const wantedForm = Number(new URLSearchParams(search).get('form') ?? '0')
  const form = forms.find((f) => f.f === wantedForm) ?? forms[0] ?? species.forms[0]!

  const detail = useSpeciesDetailRetry(species.id)
  const entries = useEntriesForSpecies(species.id)
  const globalShiny = useUiStore((s) => s.dexView.shinyView)
  const lastCapture = useUiStore((s) => s.lastCapture)
  const openCreate = useUiStore((s) => s.openCreate)

  // What the projector shows. Each choice only applies while the selected form supports it.
  const [shinyChoice, setShinyChoice] = useState<boolean | null>(null)
  const [femaleChoice, setFemaleChoice] = useState(false)
  const [gmaxChoice, setGmaxChoice] = useState(false)
  const [variantChoice, setVariantChoice] = useState<number | undefined>(undefined)
  const [celebration, setCelebration] = useState<(Celebration & { id: string }) | null>(null)

  const shinyWanted = shinyChoice ?? globalShiny
  const gmax = gmaxChoice && form.gmax !== undefined
  const variant = gmax ? undefined : (form.variants?.find((v) => v.id === variantChoice) ?? form.variants?.[0])
  const shinyExists = gmax ? true : variant ? variant.shiny : form.shiny
  const view = useMemo<HeroView>(
    () => ({ shiny: shinyWanted && shinyExists, female: femaleChoice && form.female && !gmax && !variant, gmax, variant: variant?.id }),
    [shinyWanted, shinyExists, femaleChoice, form.female, gmax, variant]
  )
  const choices = useMemo<ViewChoices>(() => ({ variant: form.variants?.length ? (variant?.id ?? form.variants[0]?.id) : undefined, female: femaleChoice && form.female, gmax }), [form, variant, femaleChoice, gmax])

  const counts = useMemo(() => {
    const map = new Map<number, number>()
    for (const entry of entries) map.set(entry.form, (map.get(entry.form) ?? 0) + 1)
    return map
  }, [entries])

  const index = dex.speciesList.indexOf(species)
  const previous = index > 0 ? dex.speciesList[index - 1] : undefined
  const next = index >= 0 ? dex.speciesList[index + 1] : undefined

  // Left / Right step through the Pokédex unless a control that uses the arrows has focus.
  useEffect(() => {
    const onKey = (event: KeyboardEvent): void => {
      if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
      if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
      const ui = useUiStore.getState()
      if (ui.entryEditor.open || ui.commandPalette || document.getElementById('root')?.inert) return
      const target = event.target instanceof Element ? event.target : null
      if (target?.closest(ARROW_BLOCKERS)) return
      const to = event.key === 'ArrowLeft' ? previous : next
      if (!to) return
      event.preventDefault()
      replaceWith(to.id)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [previous, next])

  // A catch of this Pokémon was just logged: take the marker (once) and celebrate it.
  useEffect(() => {
    if (lastCapture === null) return
    const entry: CatchEntry | undefined = entries.find((e) => e.id === lastCapture)
    if (!entry) return
    if (useUiStore.getState().consumeLastCapture() !== lastCapture) return
    // Show what was caught: its form, and the shiny, female, Gigantamax or sweet render when that is what it is.
    if (entry.form !== form.f && forms.some((f) => f.f === entry.form)) replaceWith(species.id, entry.form)
    if (entry.shiny) setShinyChoice(true)
    if (entry.gender === 'f') setFemaleChoice(true)
    if (entry.gmax) setGmaxChoice(true)
    if (entry.variant !== undefined) setVariantChoice(entry.variant)
    setCelebration((old) => ({ id: entry.id, shiny: entry.shiny, nonce: (old?.nonce ?? 0) + 1 }))
    scroller?.scrollTo({ top: 0, behavior: motionOK() ? 'smooth' : 'auto' })
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lastCapture, entries])

  // The gold ring on the new card fades out after a while.
  const celebratedId = celebration?.id ?? null
  useEffect(() => {
    if (celebratedId === null) return
    const timer = setTimeout(() => setCelebration((old) => (old && old.id === celebratedId ? null : old)), 6000)
    return () => clearTimeout(timer)
  }, [celebratedId, celebration?.nonce])

  const log = useCallback((preset: SourcePreset) => openCreate(preset), [openCreate])
  const open = useCallback((id: number, f: number) => (id === species.id ? replaceWith(id, f) : openSpecies(id, f)), [species.id])
  const findIt = (): void => {
    const heading = whereRef.current
    if (!heading) return
    // Only the page's own scroller moves: `scrollIntoView` would also nudge the app frame around it.
    if (scroller) {
      const top = scroller.scrollTop + heading.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 16
      scroller.scrollTo({ top, behavior: motionOK() ? 'smooth' : 'auto' })
    }
    heading.focus({ preventScroll: true })
  }

  const baseNamed = form.cat === 'base' && form.name !== ''
  const logged = entries.length

  const plate = (
    <div className="sp-plate">
      <div className="sp-plate__row">
        <h1 id="sp-name" className="sp-plate__name">
          {formFullName(species, form)}
        </h1>
        <TypeBadges types={form.types} className="sp-plate__types" />
      </div>
      <div className="sp-plate__sub">
        <span className="sp-plate__genus">{speciesGenus(species)}</span>
        {baseNamed && <span className="sp-plate__form">{formLabel(species, form)}</span>}
        {species.tags.map((tag) => (
          <Tag key={tag} tone={tag === 'legendary' || tag === 'mythical' ? 'gold' : 'accent'}>
            {tagLabel(tag)}
          </Tag>
        ))}
      </div>
    </div>
  )

  return (
    <div className="page sp">
      <nav className="sp-nav" aria-label={t('species.nav.label')}>
        <button type="button" className="sp-back" onClick={() => goBackTo(readOrigin())}>
          <Icon name="arrow-left" size={15} />
          <span>{routeTitle(origin.route)}</span>
        </button>
        <div className="sp-nav__neighbours">
          <Neighbour species={previous} direction="prev" />
          <Neighbour species={next} direction="next" />
        </div>
      </nav>

      <div className="sp-top">
        <section className="sp-idcol" aria-labelledby="sp-name">
          {/* The page's own heading is the name (h1) under the projector; this line only reads out the number. */}
          <header className="hud-hd sp-part__hd">
            <p className="hud-hd__title">{t('species.id.line', { number: dexNo(species.id), generation: generationName(species.gen) })}</p>
            <div className="hud-hd__aside">
              <span className={cx('sp-logged', logged === 0 && 'is-none')}>{logged > 0 ? t('species.entries.logged', { count: logged }) : t('species.id.notCaught')}</span>
            </div>
          </header>
          <SpeciesHero
            species={species}
            form={form}
            view={view}
            shinyWanted={shinyWanted}
            onShiny={setShinyChoice}
            onFemale={setFemaleChoice}
            onGmax={setGmaxChoice}
            onVariant={setVariantChoice}
            celebration={celebration}
            plate={plate}
          />
        </section>

        <About dex={dex} species={species} form={form} detail={detail} shiny={view.shiny} />
      </div>

      {forms.length > 1 && <FormPicker species={species} forms={forms} selected={form} counts={counts} shiny={shinyWanted} onSelect={(f) => replaceWith(species.id, f.f)} />}

      <SpeciesEntries species={species} form={form} entries={entries} highlightId={celebratedId} onLogAnother={() => log(manualPreset({ species, form, view: choices }, null, null))} onFindIt={findIt} />

      <WhereToFind dex={dex} species={species} form={form} detail={detail} entries={entries} view={choices} onLog={log} onOpenSpecies={open} headingRef={whereRef} />
    </div>
  )
}

/** Route /dex/:id (?form=): everything about one Pokémon, where to find it and the user's catches of it. */
export default function SpeciesPage() {
  const { id } = useParams<{ id: string }>()
  const dex = useDex()
  const number = id !== undefined && /^\d{1,5}$/.test(id) ? Number(id) : Number.NaN
  const species = Number.isInteger(number) ? dex.species(number) : undefined
  if (!species) return <UnknownSpecies id={id} />
  return <SpeciesView key={species.id} dex={dex} species={species} />
}
