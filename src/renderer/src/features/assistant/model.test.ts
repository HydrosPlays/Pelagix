import { describe, expect, it } from 'vitest'
import { t } from '@renderer/i18n/runtime'
import { greetingLine, pickLine, plainText, timeOfDay, typingSteps, type AssistantFacts } from './model'

const GENERATIONS = [
  { gen: 1, caught: 156, slots: 210 },
  { gen: 2, caught: 51, slots: 156 },
  { gen: 3, caught: 0, slots: 158 }
]

const facts = (patch: Partial<AssistantFacts> = {}): AssistantFacts => ({
  section: 'home',
  hour: 20,
  trainerName: 'Hydro',
  slots: 1365,
  caught: 381,
  entries: 389,
  generations: GENERATIONS,
  ...patch
})

/** The line as the bubble shows it, without its markup. */
const said = (f: AssistantFacts): string | null => {
  const line = pickLine(f)
  return line === null ? null : plainText(t(line.key, line.params))
}

describe('timeOfDay', () => {
  it("splits the day at 5, 12 and 18, as Home's greeting does", () => {
    expect([4, 5, 11, 12, 17, 18, 23, 0].map(timeOfDay)).toEqual(['evening', 'morning', 'morning', 'afternoon', 'afternoon', 'evening', 'evening', 'evening'])
  })

  it('wraps hours outside 0–23', () => {
    expect(timeOfDay(24 + 9)).toBe('morning')
    expect(timeOfDay(-1)).toBe('evening')
  })
})

describe('greetingLine', () => {
  it('greets the trainer by name, or as Trainer', () => {
    expect(greetingLine(8, 'Hydro')).toBe('Good morning, Hydro!')
    expect(greetingLine(14, '  ')).toBe('Good afternoon, Trainer!')
    expect(greetingLine(2, 'Hydro')).toBe('Good evening, Hydro!')
  })
})

describe('pickLine on Home', () => {
  it('names the region closest to complete, with the greeting', () => {
    expect(said(facts())).toBe('Good evening, Hydro! Kanto is 54 Pokémon away from complete.')
    // The highlighted words are marked up for the bubble.
    const line = pickLine(facts())!
    expect(t(line.key, line.params)).toContain('<b>Kanto</b>')
  })

  it('invites the first catch while nothing is logged', () => {
    expect(said(facts({ entries: 0, caught: 0, generations: GENERATIONS.map((g) => ({ ...g, caught: 0 })) }))).toBe('Good evening, Hydro! Log your first catch and I will keep count.')
  })

  it('says how many slots are left when no region has been started', () => {
    expect(said(facts({ caught: 2, generations: [{ gen: 1, caught: 0, slots: 210 }] }))).toBe('Good evening, Hydro! 1,363 slots left to fill.')
  })

  it('celebrates a complete Living Dex', () => {
    expect(said(facts({ caught: 1365 }))).toBe('Good evening, Hydro! Every slot is filled. Your Living Dex is complete!')
  })

  it('keeps the same id for the same facts, and a new one when the time of day changes', () => {
    expect(pickLine(facts())!.id).toBe(pickLine(facts())!.id)
    expect(pickLine(facts({ hour: 9 }))!.id).not.toBe(pickLine(facts())!.id)
  })
})

describe('pickLine per section', () => {
  it('has one line for every section', () => {
    expect(said(facts({ section: 'dex' }))).toBe('Find any Pokémon by name or number with Ctrl K, from any page.')
    expect(said(facts({ section: 'living' }))).toBe('984 slots are still empty.')
    expect(said(facts({ section: 'living', caught: 1364 }))).toBe('1 slot is still empty.')
    expect(said(facts({ section: 'journal' }))).toBe('389 entries so far. The newest are at the top.')
    expect(said(facts({ section: 'achievements', achievements: { unlocked: 93, total: 201 } }))).toBe('93 of 201 achievements unlocked.')
    expect(said(facts({ section: 'settings' }))).toBe('Shell colour, screen and language are under Appearance.')
  })

  it('says whether the Pokémon on screen is caught', () => {
    expect(said(facts({ section: 'species', species: { name: 'Pikachu', caught: true } }))).toBe('Pikachu is in your Living Dex.')
    expect(said(facts({ section: 'species', species: { name: 'Dunsparce', caught: false } }))).toBe('Dunsparce is not caught yet. Where to find it is on this page.')
    expect(pickLine(facts({ section: 'species' }))).toBeNull()
  })

  it('counts what is not in HOME yet', () => {
    expect(said(facts({ section: 'homedex', homePending: 1 }))).toBe('1 Pokémon is caught but not in HOME yet.')
    expect(said(facts({ section: 'homedex', homePending: 0 }))).toBe('Everything you caught is in HOME.')
    expect(said(facts({ section: 'homedex', caught: 0 }))).toBe('Log a catch, and this page tracks whether it is in Pokémon HOME.')
  })

  it('a full Living Dex page says so', () => {
    expect(said(facts({ section: 'living', caught: 1365 }))).toBe('Every box is full. Nicely done.')
  })

  it('has nothing to say on an unknown page', () => {
    expect(pickLine(facts({ section: 'other' }))).toBeNull()
  })
})

describe('pickLine after a catch', () => {
  it('comes before the section line', () => {
    expect(said(facts({ section: 'dex', capture: { name: 'Raichu', shiny: false, newSlot: true } }))).toBe('Raichu fills a new slot. 984 to go.')
  })

  it('tells a shiny, a repeat and the very last slot apart', () => {
    expect(said(facts({ capture: { name: 'Mareep', shiny: true, newSlot: true } }))).toBe('A shiny Mareep! Logged.')
    expect(said(facts({ capture: { name: 'Pikachu', shiny: false, newSlot: false } }))).toBe('Pikachu logged. That slot was already filled.')
    expect(said(facts({ caught: 1365, capture: { name: 'Mew', shiny: true, newSlot: true } }))).toBe('Mew was the last one. Your Living Dex is complete!')
  })
})

describe('plainText', () => {
  it('drops the markup and keeps the words', () => {
    expect(plainText('<b>Kanto</b> is <i>54</i> away.<br/>')).toBe('Kanto is 54 away.')
    expect(plainText('no markup')).toBe('no markup')
  })
})

describe('typingSteps', () => {
  it('grows two characters a step and ends with the whole text', () => {
    expect(typingSteps('Hello')).toEqual(['He', 'Hell', 'Hello'])
    expect(typingSteps('')).toEqual([''])
  })

  it('never splits a character made of two code units', () => {
    const steps = typingSteps('a😀bc')
    for (const step of steps) expect(step).not.toMatch(/[\uD800-\uDBFF]$/)
    expect(steps.at(-1)).toBe('a😀bc')
  })
})
