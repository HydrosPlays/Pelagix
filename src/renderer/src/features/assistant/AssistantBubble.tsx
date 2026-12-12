import { useEffect, useState, type ReactNode } from 'react'
import { cx } from '@renderer/components/ui'
import { rich, t, useT } from '@renderer/i18n'
import { motionOK } from '@renderer/lib/anim'
import { plainText, typingSteps, type AssistantLine } from './model'

/** Delay between two steps of the typing effect (two characters each). */
const STEP_MS = 18
/** The caret blinks on for a moment after the line is complete, then goes. */
const CARET_MS = 1600

const marks = { b: (children: ReactNode) => <b>{children}</b> }

/**
 * The assistant's speech bubble: types out its line, then shows it with its highlighted words.
 * It never takes focus or clicks (it is part of the title bar that drags the window), and it
 * does not talk over a screen reader: the typing is hidden from assistive technology, which reads
 * the whole line, and only news (a catch just logged) is announced as it appears.
 */
export function AssistantBubble({ line }: { line: AssistantLine | null }) {
  useT()
  const full = line === null ? '' : t(line.key, line.params)
  const plain = plainText(full)
  const [step, setStep] = useState<{ id: string | null; text: string | null; caret: boolean }>({ id: null, text: null, caret: false })

  useEffect(() => {
    if (line === null) return
    if (!motionOK() || document.visibilityState === 'hidden') {
      setStep({ id: line.id, text: null, caret: false })
      return
    }
    const steps = typingSteps(plain)
    let index = 0
    setStep({ id: line.id, text: steps[0] ?? '', caret: true })
    const timer = setInterval(() => {
      index++
      if (index >= steps.length) {
        clearInterval(timer)
        setStep({ id: line.id, text: null, caret: true })
        return
      }
      setStep({ id: line.id, text: steps[index] ?? plain, caret: true })
    }, STEP_MS)
    return () => clearInterval(timer)
    // A new line (or the same line in another language) starts over.
  }, [line?.id, plain])

  useEffect(() => {
    if (!step.caret || step.text !== null) return
    const timer = setTimeout(() => setStep((s) => ({ ...s, caret: false })), CARET_MS)
    return () => clearTimeout(timer)
  }, [step])

  const typing = line !== null && step.id === line.id && step.text !== null
  const news = line !== null && line.id.startsWith('catch:')

  return (
    <>
      <div className={cx('frame-bubble', line === null && 'is-empty')} aria-hidden={line === null ? true : undefined}>
        {line !== null && (
          <p className="frame-bubble__text">
            {typing ? (
              <>
                <span aria-hidden="true">{step.text}</span>
                <span className="u-sr-only">{plain}</span>
              </>
            ) : (
              rich(line.key, marks, line.params)
            )}
            {step.caret && step.id === line.id && <span className="frame-bubble__caret" aria-hidden="true" />}
          </p>
        )}
      </div>
      {/* Polite, and only for news: moving between pages is not announced again. */}
      <div role="status" className="u-sr-only">
        {news ? plain : ''}
      </div>
    </>
  )
}
