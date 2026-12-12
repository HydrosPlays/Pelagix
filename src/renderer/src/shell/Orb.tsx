import { useEffect, useRef } from 'react'
import { motionOK } from '@renderer/lib/anim'
import { cx } from '@renderer/components/ui'

export interface OrbProps {
  /** Changes of this value make the orb flash once (a new line from the assistant, a new page). */
  pulseKey?: unknown
  className?: string
}

/**
 * The frame's emblem: a glowing orb with two lightning-bolt antennae. Decorative. It has no face
 * and no eyes: the light inside is a core, not a pupil. index.html draws the same orb on the boot
 * screen with the same classes (see the copy of these styles there).
 */
export function Orb({ pulseKey, className }: OrbProps) {
  const ref = useRef<HTMLDivElement>(null)
  const first = useRef(true)

  useEffect(() => {
    if (first.current) {
      first.current = false
      return
    }
    const element = ref.current
    if (!element || !motionOK()) return
    element.classList.remove('is-zap')
    // Reading the layout restarts the animation when the class comes back.
    void element.offsetWidth
    element.classList.add('is-zap')
    const timer = setTimeout(() => element.classList.remove('is-zap'), 600)
    return () => clearTimeout(timer)
  }, [pulseKey])

  return (
    <div ref={ref} className={cx('orb', className)} aria-hidden="true">
      <i className="orb__bolt orb__bolt--l" />
      <i className="orb__bolt orb__bolt--r" />
      <div className="orb__glass">
        <i className="orb__sweep" />
        <i className="orb__core" />
      </div>
    </div>
  )
}
