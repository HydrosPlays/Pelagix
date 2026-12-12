import { Icon } from '@renderer/components/ui'
import { useJogStore } from './jog'
import './BoxJog.css'

/**
 * The jog wheel of the rail while a page of boxes is open (Living Dex, HOME Dex): the left half
 * goes to the previous box, the right half to the next, and the box number sits under the dial.
 * Drawn with the frame's own wheel (`.frame-jog`, shell/Frame.css); nothing when no page registered.
 */
export function BoxJog() {
  const view = useJogStore((s) => s.view)
  const turn = useJogStore((s) => s.turn)
  if (!view || !turn) return null
  return (
    <div className="box-jog">
      <div className="frame-jog" role="group" aria-label={view.label}>
        <button type="button" className="frame-jog__half frame-jog__half--prev" disabled={!view.previous} aria-label={view.previous?.label} onClick={() => turn(-1)}>
          <Icon name="chevron-left" size={18} />
        </button>
        <button type="button" className="frame-jog__half frame-jog__half--next" disabled={!view.next} aria-label={view.next?.label} onClick={() => turn(1)}>
          <Icon name="chevron-right" size={18} />
        </button>
      </div>
      <span className="box-jog__readout" aria-hidden="true">
        {view.readout}
      </span>
    </div>
  )
}
