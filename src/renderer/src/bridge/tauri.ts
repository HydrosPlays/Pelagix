/**
 * `window.api` on Tauri: every call of `PelagixApi` (src/shared/api.ts) as one command of the Rust
 * core (src-tauri/src/commands.rs), and `onUpdateState` as one event. It replaces the Electron
 * preload script; the rest of the page does not know which of the two it runs on.
 *
 * What the bridge adds to plain `invoke`:
 * - Loads and writes of the save run one after another, in the order the page asked for them,
 *   as the Electron main process' queue did. Tauri runs commands concurrently, so without this an
 *   older write could land after a newer one.
 * - A command that fails rejects with an `Error` whose message is the Rust side's text.
 * - When the window is asked to close, the page writes what it has not saved yet and only then
 *   lets the window go (see `handleClose`).
 * - A ShinyDex file is read by the Rust side and parsed here (./shinydex.ts).
 */

import type { InvokeArgs } from '@tauri-apps/api/core'
import type { PelagixApi, UpdateState } from '@shared/api'
import type { ShinyDexFailure, ShinyDexResult } from '@shared/shinydex-types'
import { shinyDexResult } from './shinydex'

/** The two Tauri functions the bridge needs; swapped out in tests. */
export interface TauriCore {
  invoke<T>(command: string, args?: InvokeArgs): Promise<T>
  listen<T>(event: string, handler: (event: { payload: T }) => void): Promise<() => void>
}

/** Events the Rust side sends (src-tauri/src/lib.rs). */
export const UPDATE_EVENT = 'pelagix:update-changed'
export const CLOSE_EVENT = 'pelagix:close-requested'

/** What `read_shinydex` answers for a picked file. */
type ShinyDexFile = { fileName: string; text: string } | { reason: ShinyDexFailure }

/** A rejection as the page expects it: an Error carrying the message. */
function asError(reason: unknown): Error {
  if (reason instanceof Error) return reason
  if (typeof reason === 'string') return new Error(reason)
  try {
    return new Error(JSON.stringify(reason))
  } catch {
    return new Error(String(reason))
  }
}

/** `process.platform` as the Electron preload reported it. */
export function platformOf(userAgent: string): string {
  if (/Windows/i.test(userAgent)) return 'win32'
  if (/Mac OS X|Macintosh/i.test(userAgent)) return 'darwin'
  return 'linux'
}

export interface TauriBridge {
  api: PelagixApi
  /** Resolves once every save load or write asked for so far has finished. */
  saveIdle(): Promise<void>
  /** Writes what the page has not saved yet, waits for it, then tells the Rust side the window may close. */
  handleClose(): Promise<void>
}

export function createTauriBridge(core: TauriCore, options: { userAgent?: string; target?: EventTarget } = {}): TauriBridge {
  const call = <T>(command: string, args?: InvokeArgs): Promise<T> => core.invoke<T>(command, args).catch((reason: unknown) => Promise.reject(asError(reason)))

  // One queue for loads and writes of the save, started at call time so the order is the page's.
  let saveTail: Promise<unknown> = Promise.resolve()
  function queued<T>(command: string, args?: InvokeArgs): Promise<T> {
    const run = saveTail.then(
      () => call<T>(command, args),
      () => call<T>(command, args)
    )
    saveTail = run.catch(() => {})
    return run
  }

  async function saveIdle(): Promise<void> {
    let seen: Promise<unknown>
    do {
      seen = saveTail
      await seen
    } while (seen !== saveTail)
  }

  async function handleClose(): Promise<void> {
    // The save store writes on `pagehide` (store/save.ts); the window is still open, so the write
    // goes out as usual and can be waited for.
    ;(options.target ?? window).dispatchEvent(new Event('pagehide'))
    await saveIdle()
    await call('close_ready')
  }

  const api: PelagixApi = {
    platform: platformOf(options.userAgent ?? (typeof navigator === 'undefined' ? '' : navigator.userAgent)),
    loadSave: () => queued('load_save'),
    writeSave: (save) => queued('write_save', { save }),
    exportSave: (save) => call('export_save', { save }),
    importSave: () => call('import_save'),
    readGameSave: () => call('read_game_save'),
    async readShinyDex(): Promise<ShinyDexResult | null> {
      const file = await call<ShinyDexFile | null>('read_shinydex')
      if (file === null) return null
      if ('reason' in file) return { ok: false, reason: file.reason }
      return shinyDexResult(file.fileName, file.text)
    },
    spriteCacheInfo: () => call('sprite_cache_info'),
    clearSpriteCache: () => call('clear_sprite_cache'),
    appInfo: () => call('app_info'),
    openExternal: (url) => call('open_external', { url }),
    setTheme: (theme) => call('set_theme', { theme }),
    setLanguage: (language) => call('set_language', { language }),
    updateState: () => call('update_state'),
    onUpdateState(listener) {
      let stop: (() => void) | null = null
      let stopped = false
      void core
        .listen<UpdateState>(UPDATE_EVENT, (event) => {
          if (!stopped) listener(event.payload)
        })
        .then(
          (unlisten) => {
            if (stopped) unlisten()
            else stop = unlisten
          },
          () => {}
        )
      return () => {
        stopped = true
        stop?.()
      }
    },
    checkForUpdates: () => call('update_check'),
    downloadUpdate: () => call('update_download'),
    cancelUpdateDownload: () => call('update_cancel'),
    installUpdate: () => call('update_install'),
    setUpdateAutoCheck: (enabled) => call('update_set_auto_check', { enabled }),
    markUpdateAnnounced: (version) => call('update_announced', { version }),
    dismissWhatsNew: () => call('update_whats_new_seen')
  }

  return { api, saveIdle, handleClose }
}
