import { describe, expect, it } from 'vitest'
import { createFrameApi, FRAME_EVENT, physicalRect, type FrameState } from './frame'
import type { TauriCore } from './tauri'

function recordingCore() {
  const calls: Array<{ command: string; args: unknown }> = []
  const handlers: Array<(event: { payload: unknown }) => void> = []
  let unlistened = 0
  const core: TauriCore = {
    invoke<T>(command: string, args?: unknown): Promise<T> {
      calls.push({ command, args })
      return Promise.resolve((command === 'frame_state' ? { maximized: true, hover: false, pressed: false } : null) as T)
    },
    listen<T>(event: string, handler: (event: { payload: T }) => void) {
      expect(event).toBe(FRAME_EVENT)
      handlers.push(handler as (event: { payload: unknown }) => void)
      return Promise.resolve(() => {
        unlistened++
      })
    }
  }
  return { core, calls, handlers, unlistened: () => unlistened }
}

describe('physicalRect', () => {
  it('turns CSS pixels into whole device pixels, edges rounded on their own', () => {
    expect(physicalRect({ x: 100, y: 0, width: 46, height: 32 }, 1)).toEqual({ x: 100, y: 0, width: 46, height: 32 })
    expect(physicalRect({ x: 1302.5, y: 0, width: 46, height: 32 }, 1.25)).toEqual({ x: 1628, y: 0, width: 58, height: 40 })
    expect(physicalRect({ x: 10, y: 0, width: 46, height: 32 }, 0)).toEqual({ x: 10, y: 0, width: 46, height: 32 })
  })

  it('refuses what the native side could not place', () => {
    expect(physicalRect({ x: Number.NaN, y: 0, width: 46, height: 32 }, 1)).toBeNull()
    expect(physicalRect({ x: 0, y: 0, width: 0, height: 32 }, 1)).toBeNull()
    expect(physicalRect({ x: -5, y: 0, width: 46, height: 32 }, 1)).toBeNull()
  })
})

describe('createFrameApi', () => {
  it('maps each window action to its command', async () => {
    const { core, calls } = recordingCore()
    const api = createFrameApi(core)
    await api.minimize()
    await api.toggleMaximize()
    await api.close()
    await api.systemMenu()
    await api.placeMaxButton({ x: 10, y: 0, width: 46, height: 32 }, 2)
    await api.placeMaxButton(null, 1)
    expect(calls).toEqual([
      { command: 'frame_minimize', args: undefined },
      { command: 'frame_toggle_maximize', args: undefined },
      { command: 'frame_close', args: undefined },
      { command: 'frame_system_menu', args: undefined },
      { command: 'frame_max_button', args: { rect: { x: 20, y: 0, width: 92, height: 64 } } },
      { command: 'frame_max_button', args: { rect: null } }
    ])
    expect(await api.state()).toEqual({ maximized: true, hover: false, pressed: false })
  })

  it('passes state events on and stops listening when asked, even before the listener is up', async () => {
    const { core, handlers, unlistened } = recordingCore()
    const api = createFrameApi(core)
    const seen: FrameState[] = []
    const stop = api.onState((state) => seen.push(state))
    await Promise.resolve()
    handlers[0]!({ payload: { maximized: false, hover: true, pressed: false } })
    expect(seen).toEqual([{ maximized: false, hover: true, pressed: false }])
    stop()
    expect(unlistened()).toBe(1)

    const early = api.onState(() => {})
    early()
    await Promise.resolve()
    await Promise.resolve()
    expect(unlistened()).toBe(2)
  })
})
