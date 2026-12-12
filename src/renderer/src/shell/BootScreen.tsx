import type { ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { Button, Icon, cx } from '@renderer/components/ui'
import { useT } from '@renderer/i18n'
import { bootStatusSlot } from './boot'
import { Orb } from './Orb'
import './BootScreen.css'

export interface BootStep {
  /** Stable across languages; the label stands in when there is none. */
  id?: string
  label: string
  state: 'pending' | 'active' | 'done' | 'error'
}

/** The Smart Dex frame around a start-up screen: shell, orb and wordmark, and the screen with `children`. */
function BootFrame({ children, className }: { children: ReactNode; className?: string }) {
  const t = useT()
  return (
    <div className={cx('boot-frame', className)}>
      <div className="boot-frame__top" data-tauri-drag-region="deep">
        <Orb />
        <div className="frame-brand">
          <span className="frame-brand__mark">PELAGIX</span>
          <span className="frame-brand__tag">{t('shell.nav.tagline')}</span>
        </div>
      </div>
      <div className="boot-frame__screen">{children}</div>
    </div>
  )
}

function Steps({ steps }: { steps: readonly BootStep[] }) {
  return (
    <ul className="boot-steps" role="status" aria-live="polite">
      {steps.map((step) => (
        <li key={step.id ?? step.label} className={cx('boot-steps__step', `is-${step.state}`)}>
          <span className="boot-steps__mark" aria-hidden="true">
            {step.state === 'done' ? <Icon name="check" size={11} strokeWidth={3} /> : null}
          </span>
          {step.label}
        </li>
      ))}
    </ul>
  )
}

/**
 * Shown while the save and the Pokédex datasets load. Normally index.html's boot screen is still
 * up, and the steps are written into it; without it (a page opened another way) the same frame is
 * drawn here.
 */
export function BootScreen({ steps }: { steps: readonly BootStep[] }) {
  const slot = bootStatusSlot()
  if (slot) return createPortal(<Steps steps={steps} />, slot)
  return (
    <BootFrame className="boot-frame--loading">
      <div className="boot-frame__status">
        <span className="boot-frame__signal" aria-hidden="true" />
        <Steps steps={steps} />
      </div>
    </BootFrame>
  )
}

export interface BootErrorProps {
  title: string
  /** What the user can do about it. */
  hint: ReactNode
  /** The technical message. */
  detail?: string
  onRetry: () => void
  retrying?: boolean
  /** Shown under the buttons: something that still works although the app did not start (the update notice). */
  notice?: ReactNode
}

/** Full-window error for a start-up failure (datasets missing, save unreadable), in the frame. */
export function BootError({ title, hint, detail, onRetry, retrying, notice }: BootErrorProps) {
  const t = useT()
  return (
    <BootFrame>
      <div className="boot-error" role="alert">
        <span className="boot-error__icon">
          <Icon name="warning" size={26} />
        </span>
        <h1 className="boot-error__title">{title}</h1>
        <p className="boot-error__hint">{hint}</p>
        {detail !== undefined && detail !== '' && <pre className="boot-error__detail u-selectable">{detail}</pre>}
        <div className="boot-error__actions">
          <Button variant="primary" icon="refresh" loading={retrying} onClick={onRetry}>
            {t('shell.boot.retry')}
          </Button>
          <Button variant="ghost" onClick={() => window.location.reload()}>
            {t('shell.boot.reload')}
          </Button>
        </div>
        {notice !== undefined && <div className="boot-error__notice">{notice}</div>}
      </div>
    </BootFrame>
  )
}
