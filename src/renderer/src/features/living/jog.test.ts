import { describe, expect, it } from 'vitest'
import type { LivingSlot } from '@renderer/domain/slots'
import { boxJogView, sameView } from './jog'
import { boxMetrics, buildBoxes, layoutBoxes } from './model'

function fakeSlots(count: number): LivingSlot[] {
  return Array.from({ length: count }, (_, i) => ({ key: String(i + 1), species: i + 1, form: 0, label: `Mon ${i + 1}`, cat: 'base', spritePath: () => `${i + 1}.png` }))
}

describe('the jog wheel of a page of boxes', () => {
  const slots = fakeSlots(100) // boxes of 30, 30, 30, 10
  const boxes = buildBoxes(slots)
  const layout = layoutBoxes(slots, boxMetrics(1300))

  it('names the current box and where each half goes', () => {
    expect(boxJogView(layout, boxes, 40)).toEqual({ label: 'Boxes, 2 of 4', readout: '2/4', previous: { label: 'Previous box: Box 1' }, next: { label: 'Next box: Box 3' } })
  })

  it('has no previous half in the first box and no next half in the last', () => {
    expect(boxJogView(layout, boxes, 3)).toMatchObject({ readout: '1/4', previous: null, next: { label: 'Next box: Box 2' } })
    expect(boxJogView(layout, boxes, 95)).toMatchObject({ readout: '4/4', previous: { label: 'Previous box: Box 3' }, next: null })
  })

  it('skips boxes a filter hides', () => {
    const partial = layoutBoxes(slots, boxMetrics(1300), (box) => box.index !== 1)
    expect(boxJogView(partial, boxes, 4)).toMatchObject({ next: { label: 'Next box: Box 3' } })
  })

  it('works without a selection, and is not drawn without boxes', () => {
    expect(boxJogView(layout, boxes, -1)).toMatchObject({ label: 'Boxes', readout: '–/4', previous: { label: 'Previous box: Box 4' }, next: { label: 'Next box: Box 1' } })
    expect(boxJogView(layout, [], -1)).toBeNull()
  })

  it('tells a real change from a re-render', () => {
    const a = boxJogView(layout, boxes, 40)
    expect(sameView(a, boxJogView(layout, boxes, 41))).toBe(true)
    expect(sameView(a, boxJogView(layout, boxes, 70))).toBe(false)
    expect(sameView(a, null)).toBe(false)
    expect(sameView(null, null)).toBe(true)
  })
})
