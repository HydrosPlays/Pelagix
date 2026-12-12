/**
 * What the assistant in the top bar says: one short line, chosen from real data. Pure functions;
 * the bubble (AssistantBubble.tsx) gathers the facts and draws the line.
 *
 * Order of precedence: a catch that was just logged, then the section on screen. Home opens with
 * a greeting for the time of day and the region closest to complete.
 */

import { t, type MessageKey, type MessageParams } from '@renderer/i18n/runtime'
import { closestGeneration, regionOfGeneration } from '@renderer/features/home/home-model'

export type AssistantSection = 'home' | 'dex' | 'species' | 'living' | 'homedex' | 'journal' | 'achievements' | 'settings' | 'other'

export interface AssistantFacts {
  section: AssistantSection
  /** Local hour, 0–23. */
  hour: number
  trainerName: string
  /** Living Dex slots under the current rules, and how many hold an entry. */
  slots: number
  caught: number
  entries: number
  generations: ReadonlyArray<{ gen: number; caught: number; slots: number }>
  /** On a Pokémon's page: its name and whether any of its slots is filled. */
  species?: { name: string; caught: boolean }
  /** Caught but not in Pokémon HOME yet (HOME Dex). */
  homePending?: number
  achievements?: { unlocked: number; total: number }
  /** A catch logged a moment ago. */
  capture?: { name: string; shiny: boolean; newSlot: boolean } | null
}

export interface AssistantLine {
  /** Same id, same line: the bubble does not type it out again. */
  id: string
  key: MessageKey
  params: MessageParams
}

export type TimeOfDay = 'morning' | 'afternoon' | 'evening'

/** Morning 5–12, afternoon 12–18, evening the rest: the same split as Home's greeting. */
export function timeOfDay(hour: number): TimeOfDay {
  const h = ((Math.floor(hour) % 24) + 24) % 24
  if (h >= 5 && h < 12) return 'morning'
  if (h >= 12 && h < 18) return 'afternoon'
  return 'evening'
}

const GREETINGS: Readonly<Record<TimeOfDay, MessageKey>> = {
  morning: 'shell.assistant.greeting.morning',
  afternoon: 'shell.assistant.greeting.afternoon',
  evening: 'shell.assistant.greeting.evening'
}

/** "Good evening, Hydro!"; without a trainer name the trainer is "Trainer". */
export function greetingLine(hour: number, trainerName: string): string {
  const name = trainerName.trim()
  return t(GREETINGS[timeOfDay(hour)], { name: name === '' ? t('home.greeting.trainer') : name })
}

const line = (id: string, key: MessageKey, params: MessageParams = {}): AssistantLine => ({ id, key, params })

function homeLine(facts: AssistantFacts): AssistantLine {
  const daypart = timeOfDay(facts.hour)
  const greeting = greetingLine(facts.hour, facts.trainerName)
  const left = Math.max(0, facts.slots - facts.caught)
  if (facts.entries === 0) return line(`home:start:${daypart}`, 'shell.assistant.home.start', { greeting })
  if (facts.slots > 0 && left === 0) return line(`home:complete:${daypart}`, 'shell.assistant.home.complete', { greeting })
  const close = closestGeneration(facts.generations)
  if (close) {
    const missing = close.slots - close.caught
    return line(`home:closest:${daypart}:${close.gen}:${missing}`, 'shell.assistant.home.closest', { greeting, region: regionOfGeneration(close.gen), count: missing })
  }
  return line(`home:left:${daypart}:${left}`, 'shell.assistant.home.left', { greeting, count: left })
}

/** The line for these facts, or null when the assistant has nothing to say (an unknown page). */
export function pickLine(facts: AssistantFacts): AssistantLine | null {
  const left = Math.max(0, facts.slots - facts.caught)
  const capture = facts.capture
  if (capture) {
    const name = capture.name
    if (capture.newSlot && facts.slots > 0 && left === 0) return line(`catch:complete:${name}`, 'shell.assistant.catch.complete', { name })
    if (capture.shiny) return line(`catch:shiny:${name}`, 'shell.assistant.catch.shiny', { name })
    if (capture.newSlot) return line(`catch:new:${name}:${left}`, 'shell.assistant.catch.new', { name, count: left })
    return line(`catch:again:${name}`, 'shell.assistant.catch.again', { name })
  }

  switch (facts.section) {
    case 'home':
      return homeLine(facts)
    case 'dex':
      return line('dex', 'shell.assistant.dex')
    case 'species':
      if (!facts.species) return null
      return facts.species.caught ? line(`species:caught:${facts.species.name}`, 'shell.assistant.species.caught', { name: facts.species.name }) : line(`species:missing:${facts.species.name}`, 'shell.assistant.species.missing', { name: facts.species.name })
    case 'living':
      return facts.slots > 0 && left === 0 ? line('living:complete', 'shell.assistant.living.complete') : line(`living:${left}`, 'shell.assistant.living', { count: left })
    case 'homedex': {
      const pending = facts.homePending ?? 0
      if (facts.caught === 0) return line('homedex:empty', 'shell.assistant.homedex.empty')
      return pending > 0 ? line(`homedex:${pending}`, 'shell.assistant.homedex', { count: pending }) : line('homedex:done', 'shell.assistant.homedex.done')
    }
    case 'journal':
      return line(`journal:${facts.entries}`, 'shell.assistant.journal', { count: facts.entries })
    case 'achievements': {
      const a = facts.achievements ?? { unlocked: 0, total: 0 }
      return line(`achievements:${a.unlocked}`, 'shell.assistant.achievements', { unlocked: a.unlocked, total: a.total })
    }
    case 'settings':
      return line('settings', 'shell.assistant.settings')
    default:
      return null
  }
}

const TAG = /<(\w+)>([\s\S]*?)<\/\1>|<(\w+)\/>/g

/** The line as plain text, its markup removed: what the bubble types out before showing the marked-up line. */
export function plainText(text: string): string {
  return text.replace(TAG, (_match, _open: string | undefined, inner: string | undefined) => (inner === undefined ? '' : plainText(inner)))
}

/**
 * How much of `text` is shown at each step of the typing effect: two characters a step, as the
 * mockup does. A surrogate pair or a combining mark is never split.
 */
export function typingSteps(text: string, perStep = 2): string[] {
  const graphemes = typeof Intl !== 'undefined' && 'Segmenter' in Intl ? Array.from(new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(text), (s) => s.segment) : Array.from(text)
  const steps: string[] = []
  for (let end = perStep; end < graphemes.length; end += perStep) steps.push(graphemes.slice(0, end).join(''))
  steps.push(text)
  return steps
}
