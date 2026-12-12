import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react'
import { Portal, cx } from '@renderer/components/ui'
import { frameApi, type FrameApi, type FrameState } from '@renderer/bridge/frame'
import { useT } from '@renderer/i18n'
import './WindowControls.css'

const IDLE: FrameState = { maximized: false, hover: false, pressed: false }

/** The window's state as the Rust side reports it: maximised, and the native maximise button's hover and press. */
function useFrameState(api: FrameApi): FrameState {
  const [state, setState] = useState<FrameState>(IDLE)
  useEffect(() => {
    let live = true
    const stop = api.onState((next) => live && setState(next))
    api
      .state()
      .then((next) => live && setState(next))
      .catch(() => {})
    return () => {
      live = false
      stop()
    }
  }, [api])
  return state
}

/** Keeps the invisible native maximise button over the page's one, wherever layout puts it. */
function useNativeMaxButton(api: FrameApi, ref: RefObject<HTMLButtonElement | null>): void {
  useLayoutEffect(() => {
    const button = ref.current
    if (!button) return
    let frame = 0
    const place = (): void => {
      frame = 0
      const r = button.getBoundingClientRect()
      void api.placeMaxButton({ x: r.left, y: r.top, width: r.width, height: r.height }, window.devicePixelRatio).catch(() => {})
    }
    const schedule = (): void => {
      if (frame === 0) frame = requestAnimationFrame(place)
    }
    place()
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(schedule)
    observer?.observe(button)
    window.addEventListener('resize', schedule)
    // A timer as well: a window that is not painting yet produces no animation frames.
    const late = setTimeout(place, 400)
    return () => {
      if (frame !== 0) cancelAnimationFrame(frame)
      clearTimeout(late)
      observer?.disconnect()
      window.removeEventListener('resize', schedule)
      void api.placeMaxButton(null, window.devicePixelRatio).catch(() => {})
    }
  }, [api, ref])
}

function Glyph({ kind }: { kind: 'min' | 'max' | 'restore' | 'close' }) {
  // 10 x 10 device-independent pixels with 1 px strokes, as Windows draws its caption glyphs.
  return (
    <svg className="wc__glyph" width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" focusable="false">
      {kind === 'min' && <path d="M0 5.5h10" />}
      {kind === 'max' && <rect x="0.5" y="0.5" width="9" height="9" />}
      {kind === 'restore' && (
        <>
          <rect x="0.5" y="2.5" width="7" height="7" />
          <path d="M2.5 2.5v-2h7v7h-2" />
        </>
      )}
      {kind === 'close' && <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" />}
    </svg>
  )
}

function Controls({ api }: { api: FrameApi }) {
  const t = useT()
  const state = useFrameState(api)
  const maxRef = useRef<HTMLButtonElement>(null)
  useNativeMaxButton(api, maxRef)
  const maxLabel = state.maximized ? t('shell.window.restore') : t('shell.window.maximize')

  return (
    <div className="wc" role="group" aria-label={t('shell.window.label')}>
      <button type="button" className="wc__button" aria-label={t('shell.window.minimize')} title={t('shell.window.minimize')} onClick={() => void api.minimize()}>
        <Glyph kind="min" />
      </button>
      {/* The mouse reaches the native button laid over this one; clicks here come from the keyboard. */}
      <button ref={maxRef} type="button" className={cx('wc__button', state.hover && 'is-hover', state.pressed && 'is-pressed')} aria-label={maxLabel} onClick={() => void api.toggleMaximize()}>
        <Glyph kind={state.maximized ? 'restore' : 'max'} />
      </button>
      <button type="button" className="wc__button wc__button--close" aria-label={t('shell.window.close')} title={t('shell.window.close')} onClick={() => void api.close()}>
        <Glyph kind="close" />
      </button>
    </div>
  )
}

/**
 * Minimise, maximise / restore and close, at the top right corner of the window, above everything
 * (dialogs included), as the native buttons would be. Only in the desktop app.
 */
export function WindowControls() {
  const api = frameApi()
  if (!api) return null
  return (
    <Portal>
      <Controls api={api} />
    </Portal>
  )
}
