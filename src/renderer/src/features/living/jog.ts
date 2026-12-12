/**
 * The jog wheel in the frame's left rail pages through the boxes on the Living Dex and the HOME
 * Dex. The page that shows boxes registers what a turn does (`useBoxJog`); the rail draws the
 * wheel from that (`BoxJog`). Nothing is registered on any other page, so the wheel is not drawn.
 */

import { useEffect, useRef } from 'react'
import { create } from 'zustand'
import { t } from '@renderer/i18n/runtime'
import { boxIndexAt, boxName, pageBox, type BoxModel, type LivingLayout } from './model'

export interface JogStep {
  /** Accessible name of the half that goes there ("Next box: Box 4"). */
  label: string
}

export interface BoxJogView {
  /** Accessible name of the wheel ("Boxes, 3 of 46"). */
  label: string
  /** Short readout under the wheel ("3/46"). */
  readout: string
  previous: JogStep | null
  next: JogStep | null
}

interface JogState {
  view: BoxJogView | null
  /** One turn: -1 to the previous box, 1 to the next. Kept beside the view so a re-render never drops a press. */
  turn: ((step: 1 | -1) => void) | null
  owner: symbol | null
}

export const useJogStore = create<JogState>(() => ({ view: null, turn: null, owner: null }))

/**
 * What the wheel shows for a page of boxes: the box holding the selected slot (`selected`, -1 for
 * none) and where each half goes (`pageBox`). Null without boxes: the wheel is not drawn.
 */
export function boxJogView(layout: Pick<LivingLayout, 'rowOf'>, boxes: readonly BoxModel[], selected: number): BoxJogView | null {
  if (boxes.length === 0) return null
  const current = selected >= 0 ? boxIndexAt(boxes, selected) : -1
  const boxOf = (slot: number): BoxModel | undefined => (slot >= 0 ? boxes[boxIndexAt(boxes, slot)] : undefined)
  const previous = boxOf(pageBox(layout, boxes, selected, -1))
  const next = boxOf(pageBox(layout, boxes, selected, 1))
  return {
    label: current >= 0 ? t('living.jog.label', { number: current + 1, count: boxes.length }) : t('living.jog.labelNone'),
    readout: `${current >= 0 ? current + 1 : '–'}/${boxes.length}`,
    previous: previous ? { label: t('living.jog.previous', { box: boxName(previous) }) } : null,
    next: next ? { label: t('living.jog.next', { box: boxName(next) }) } : null
  }
}

const sameStep = (a: JogStep | null, b: JogStep | null): boolean => (a === null || b === null ? a === b : a.label === b.label)
/** Two views draw the same wheel (the page re-renders far more often than the wheel changes). */
export const sameView = (a: BoxJogView | null, b: BoxJogView | null): boolean =>
  a === null || b === null ? a === b : a.label === b.label && a.readout === b.readout && sameStep(a.previous, b.previous) && sameStep(a.next, b.next)

/**
 * Puts the jog wheel at the page's service while it is mounted. `view` may change on every render
 * (only a real change reaches the rail); `turn` is always called in its latest version.
 */
export function useBoxJog(view: BoxJogView | null, turn: (step: 1 | -1) => void): void {
  const owner = useRef(Symbol('box-jog'))
  const latest = useRef(turn)
  latest.current = turn

  useEffect(() => {
    const me = owner.current
    const state = useJogStore.getState()
    if (state.owner === me && sameView(state.view, view)) return
    useJogStore.setState({ view, owner: me, turn: (step) => latest.current(step) })
  })

  useEffect(() => {
    const me = owner.current
    return () => {
      if (useJogStore.getState().owner === me) useJogStore.setState({ view: null, turn: null, owner: null })
    }
  }, [])
}
