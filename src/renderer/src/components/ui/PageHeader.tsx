import type { ReactNode } from 'react'
import { cx } from './cx'
import './PageHeader.css'

export interface PageHeaderProps {
  /** The page's name: its one h1. */
  title: ReactNode
  /** A sentence under the title. */
  subtitle?: ReactNode
  /** A short mono HUD line above the title (a count, a state). */
  eyebrow?: ReactNode
  /** Controls at the right end (sort, a toggle, a button). */
  actions?: ReactNode
  /** Id of the h1, for aria-labelledby. */
  titleId?: string
  className?: string
}

/**
 * The head of a routed page in the Smart Dex style: an optional mono eyebrow with the neon
 * diamond, the title in Michroma, a line under it, the page's own controls on the right, and a
 * hairline with a neon lead-in underneath.
 */
export function PageHeader({ title, subtitle, eyebrow, actions, titleId, className }: PageHeaderProps) {
  return (
    <header className={cx('ui-pagehead', className)}>
      <div className="ui-pagehead__text">
        {eyebrow !== undefined && <p className="ui-pagehead__eyebrow">{eyebrow}</p>}
        <h1 id={titleId} className="ui-pagehead__title">
          {title}
        </h1>
        {subtitle !== undefined && <p className="ui-pagehead__sub">{subtitle}</p>}
      </div>
      {actions !== undefined && <div className="ui-pagehead__actions">{actions}</div>}
    </header>
  )
}
