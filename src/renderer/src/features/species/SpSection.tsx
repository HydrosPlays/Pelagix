import type { ReactNode, Ref } from 'react'
import { cx } from '@renderer/components/ui'

export interface SpSectionProps {
  /** Id of the heading, for aria-labelledby. */
  id: string
  title: ReactNode
  /** Right end of the header: a count, a state, an action. */
  aside?: ReactNode
  className?: string
  /** Given when something moves focus to the heading (it is then focusable from script only). */
  headingRef?: Ref<HTMLHeadingElement>
  children: ReactNode
}

/** A section of the Pokémon page under a HUD header: the neon diamond, the mono title, an aside on the right. */
export function SpSection({ id, title, aside, className, headingRef, children }: SpSectionProps) {
  return (
    <section className={cx('sp-part', className)} aria-labelledby={id}>
      <header className="hud-hd sp-part__hd">
        <h2 id={id} ref={headingRef} tabIndex={headingRef ? -1 : undefined} className="hud-hd__title">
          {title}
        </h2>
        {aside !== undefined && aside !== null && <div className="hud-hd__aside">{aside}</div>}
      </header>
      {children}
    </section>
  )
}
