import { useEffect, useMemo, useRef, useState } from 'react'
import { ACHIEVEMENT_BY_ID, ACHIEVEMENTS } from '@renderer/domain/achievements'
import { computeHomeDex } from '@renderer/domain/home'
import { useProgress } from '@renderer/domain/progress'
import { useCollection } from '@renderer/domain/slots'
import { useLanguage } from '@renderer/i18n'
import { speciesName } from '@renderer/i18n/terms'
import { useDex } from '@renderer/lib/data'
import type { RouteId } from '@renderer/shell/routes'
import { useAchievements, useSaveStore, useSettings } from '@renderer/store/save'
import { useUiStore } from '@renderer/store/ui'
import { pickLine, type AssistantFacts, type AssistantLine, type AssistantSection } from './model'

/** How long the line about a fresh catch stays up, unless the user moves to another page first. */
const CAPTURE_LINE_MS = 12_000

const SECTIONS: ReadonlySet<string> = new Set<AssistantSection>(['home', 'dex', 'species', 'living', 'homedex', 'journal', 'achievements', 'settings'])

interface Capture {
  entryId: string
  path: string
}

/**
 * Watches for a catch being logged (the entry editor marks it in the UI store) and remembers it
 * for a while. It only reads the marker, so the page that celebrates the catch still gets it.
 */
function useFreshCapture(path: string): Capture | null {
  const [capture, setCapture] = useState<Capture | null>(null)
  const pathRef = useRef(path)
  pathRef.current = path

  useEffect(
    () =>
      useUiStore.subscribe(
        (s) => s.lastCapture,
        (entryId) => {
          if (entryId !== null) setCapture({ entryId, path: pathRef.current })
        }
      ),
    []
  )

  useEffect(() => {
    if (capture === null) return
    const timer = setTimeout(() => setCapture(null), CAPTURE_LINE_MS)
    return () => clearTimeout(timer)
  }, [capture])

  // A page change after the catch: the section's own line again.
  return capture !== null && capture.path === path ? capture : null
}

/**
 * The assistant's current line, from the data the app already has. Null when it has nothing to
 * say. `path` is the current location, `route` the route it matched.
 */
export function useAssistantLine(route: RouteId | null, path: string): AssistantLine | null {
  const dex = useDex()
  const collection = useCollection()
  const progress = useProgress()
  const settings = useSettings()
  const unlocked = useAchievements()
  const language = useLanguage()
  const capture = useFreshCapture(path)
  const captured = useSaveStore((s) => (capture === null ? undefined : s.save.entries.find((e) => e.id === capture.entryId)))
  // The hour only matters on Home; read once per visit there.
  const hour = useMemo(() => new Date().getHours(), [path])

  const section: AssistantSection = route !== null && SECTIONS.has(route) ? (route as AssistantSection) : 'other'
  const speciesId = section === 'species' ? Number(path.split('/')[2]) : NaN

  const homePending = useMemo(() => (section === 'homedex' ? computeHomeDex(collection, false).totals.pending : undefined), [section, collection])

  return useMemo(() => {
    const species = Number.isInteger(speciesId) ? dex.species(speciesId) : undefined
    let captureFacts: AssistantFacts['capture'] = null
    if (captured) {
      const slot = collection.slotOfEntry.get(captured.id)
      const filled = slot === undefined ? 1 : (collection.bySlot.get(slot)?.length ?? 1)
      const known = dex.species(captured.species)
      captureFacts = { name: known ? speciesName(known) : `#${captured.species}`, shiny: captured.shiny === true, newSlot: slot !== undefined && filled === 1 }
    }
    const facts: AssistantFacts = {
      section,
      hour,
      trainerName: settings.trainerName,
      slots: collection.totals.slots,
      caught: collection.totals.caught,
      entries: progress.totals.entries,
      generations: progress.byGeneration,
      species: species ? { name: speciesName(species), caught: collection.speciesCaught.has(species.id) } : undefined,
      homePending,
      achievements: { unlocked: Object.keys(unlocked).filter((id) => ACHIEVEMENT_BY_ID.has(id)).length, total: ACHIEVEMENTS.length },
      capture: captureFacts
    }
    return pickLine(facts)
    // `language`: the line's text (names, regions) is read in the active language.
  }, [section, hour, settings.trainerName, collection, progress, speciesId, dex, homePending, unlocked, captured, language])
}
