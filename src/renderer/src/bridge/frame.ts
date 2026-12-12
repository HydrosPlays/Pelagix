/**
 * The window frame on Tauri: the window has no native title bar, so the page draws minimise,
 * maximise and close (shell/WindowControls.tsx) and asks the Rust side (src-tauri/src/frame.rs)
 * to act on them.
 *
 * Maximise is special: Windows 11 only offers its snap layouts when the system finds a real
 * maximise button under the pointer. The Rust side keeps an invisible native button over the
 * page's one (placed with `placeMaxButton`), which takes the mouse; the page only draws it and
 * follows its hover and pressed state through `onState`. Keyboard users press the page's button.
 *
 * Not part of `window.api` (src/shared/api.ts): Electron drew its own buttons and had no such calls.
 */

import type { TauriCore } from './tauri'

/** Sent by the Rust side whenever one of these changes. */
export const FRAME_EVENT = 'pelagix:frame'

export interface FrameState {
  maximized: boolean
  /** The pointer is over the native maximise button. */
  hover: boolean
  /** The native maximise button is held down. */
  pressed: boolean
}

export interface FrameRect {
  x: number
  y: number
  width: number
  height: number
}

export interface FrameApi {
  minimize(): Promise<void>
  toggleMaximize(): Promise<void>
  /** Asks the window to close: the page saves first (see the bridge's close handling). */
  close(): Promise<void>
  /** The window's system menu (restore, move, size, ...) at the pointer, as a right click on a title bar shows. */
  systemMenu(): Promise<void>
  /**
   * Where the page's maximise button is, in CSS pixels of the page, and the page's device pixel
   * ratio; null when no maximise button is on screen.
   */
  placeMaxButton(rect: FrameRect | null, scale: number): Promise<void>
  state(): Promise<FrameState>
  onState(handler: (state: FrameState) => void): () => void
}

/** A rectangle the Rust side can use: finite, not negative, rounded to whole pixels of the screen. */
export function physicalRect(rect: FrameRect, scale: number): FrameRect | null {
  const s = Number.isFinite(scale) && scale > 0 ? scale : 1
  const values = [rect.x, rect.y, rect.width, rect.height]
  if (!values.every(Number.isFinite)) return null
  const x = Math.round(rect.x * s)
  const y = Math.round(rect.y * s)
  const width = Math.round((rect.x + rect.width) * s) - x
  const height = Math.round((rect.y + rect.height) * s) - y
  if (width <= 0 || height <= 0 || x < 0 || y < 0) return null
  return { x, y, width, height }
}

export function createFrameApi(core: TauriCore): FrameApi {
  const call = (command: string, args?: Record<string, unknown>): Promise<void> => core.invoke<void>(command, args).then(() => undefined)
  return {
    minimize: () => call('frame_minimize'),
    toggleMaximize: () => call('frame_toggle_maximize'),
    close: () => call('frame_close'),
    systemMenu: () => call('frame_system_menu'),
    placeMaxButton(rect, scale) {
      return call('frame_max_button', { rect: rect === null ? null : physicalRect(rect, scale) })
    },
    state: () => core.invoke<FrameState>('frame_state'),
    onState(handler) {
      let stop: (() => void) | null = null
      let stopped = false
      void core.listen<FrameState>(FRAME_EVENT, (event) => handler(event.payload)).then((unlisten) => {
        if (stopped) unlisten()
        else stop = unlisten
      })
      return () => {
        stopped = true
        stop?.()
      }
    }
  }
}

let installed: FrameApi | null = null

/** The frame calls of the desktop app; null in a browser and in tests, where the window has its own frame. */
export function frameApi(): FrameApi | null {
  return installed
}

export function installFrameApi(api: FrameApi | null): void {
  installed = api
}
