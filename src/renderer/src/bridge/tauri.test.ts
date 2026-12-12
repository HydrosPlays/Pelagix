import { describe, expect, it } from 'vitest'
import type { PelagixApi, UpdateState } from '@shared/api'
import type { SaveFile } from '@shared/save-types'
import { CLOSE_EVENT, createTauriBridge, platformOf, UPDATE_EVENT, type TauriCore } from './tauri'

const save = (n: number) => ({ version: 1, entries: [], settings: {}, achievements: {}, createdAt: 'a', updatedAt: `${n}` }) as unknown as SaveFile

interface Call {
  command: string
  args: unknown
}

/** A Tauri core that records the calls and lets the test decide when and how each one ends. */
function fakeCore() {
  const calls: Call[] = []
  const pending: { command: string; resolve: (v: unknown) => void; reject: (e: unknown) => void }[] = []
  const listeners = new Map<string, ((event: { payload: unknown }) => void)[]>()
  let unlistened = 0
  let auto: ((command: string, args: unknown) => unknown) | null = null
  const core: TauriCore = {
    invoke<T>(command: string, args?: unknown): Promise<T> {
      calls.push({ command, args })
      if (auto) return Promise.resolve(auto(command, args) as T)
      return new Promise<T>((resolve, reject) => pending.push({ command, resolve: resolve as (v: unknown) => void, reject }))
    },
    listen<T>(event: string, handler: (event: { payload: T }) => void) {
      const list = listeners.get(event) ?? []
      list.push(handler as (event: { payload: unknown }) => void)
      listeners.set(event, list)
      return Promise.resolve(() => {
        unlistened++
        listeners.set(event, (listeners.get(event) ?? []).filter((h) => h !== handler))
      })
    }
  }
  return {
    core,
    calls,
    pending,
    answerAll(fn: (command: string, args: unknown) => unknown) {
      auto = fn
    },
    emit(event: string, payload: unknown) {
      for (const handler of listeners.get(event) ?? []) handler({ payload })
    },
    get unlistened() {
      return unlistened
    }
  }
}

const tick = () => new Promise<void>((resolve) => setTimeout(resolve, 0))

describe('the Tauri bridge', () => {
  it('maps every PelagixApi call to its command with its arguments', async () => {
    const fake = fakeCore()
    fake.answerAll(() => null)
    const { api } = createTauriBridge(fake.core, { userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' })
    const calls: [keyof PelagixApi, () => Promise<unknown>, string, unknown][] = [
      ['loadSave', () => api.loadSave(), 'load_save', undefined],
      ['writeSave', () => api.writeSave(save(1)), 'write_save', { save: save(1) }],
      ['exportSave', () => api.exportSave(save(2)), 'export_save', { save: save(2) }],
      ['importSave', () => api.importSave(), 'import_save', undefined],
      ['readGameSave', () => api.readGameSave(), 'read_game_save', undefined],
      ['readShinyDex', () => api.readShinyDex(), 'read_shinydex', undefined],
      ['spriteCacheInfo', () => api.spriteCacheInfo(), 'sprite_cache_info', undefined],
      ['clearSpriteCache', () => api.clearSpriteCache(), 'clear_sprite_cache', undefined],
      ['appInfo', () => api.appInfo(), 'app_info', undefined],
      ['openExternal', () => api.openExternal('https://example.com/'), 'open_external', { url: 'https://example.com/' }],
      ['setTheme', () => api.setTheme('light'), 'set_theme', { theme: 'light' }],
      ['setLanguage', () => api.setLanguage('de'), 'set_language', { language: 'de' }],
      ['updateState', () => api.updateState(), 'update_state', undefined],
      ['checkForUpdates', () => api.checkForUpdates(), 'update_check', undefined],
      ['downloadUpdate', () => api.downloadUpdate(), 'update_download', undefined],
      ['cancelUpdateDownload', () => api.cancelUpdateDownload(), 'update_cancel', undefined],
      ['installUpdate', () => api.installUpdate(), 'update_install', undefined],
      ['setUpdateAutoCheck', () => api.setUpdateAutoCheck(false), 'update_set_auto_check', { enabled: false }],
      ['markUpdateAnnounced', () => api.markUpdateAnnounced('0.12.0'), 'update_announced', { version: '0.12.0' }],
      ['dismissWhatsNew', () => api.dismissWhatsNew(), 'update_whats_new_seen', undefined]
    ]
    for (const [name, run, command, args] of calls) {
      fake.calls.length = 0
      await run()
      expect(fake.calls, name).toEqual([{ command, args }])
    }
    // Every method of the contract is covered, and the platform reads as the preload's did.
    const methods = Object.keys(api).filter((key) => key !== 'platform' && key !== 'onUpdateState')
    expect(methods.sort()).toEqual(calls.map(([name]) => name).sort())
    expect(api.platform).toBe('win32')
  })

  it('sends loads and writes of the save one after another, in the order they were asked for', async () => {
    const fake = fakeCore()
    const { api, saveIdle } = createTauriBridge(fake.core)
    const done: string[] = []
    const first = api.writeSave(save(1)).then(() => done.push('1'))
    const second = api.writeSave(save(2)).then(() => done.push('2'))
    const load = api.loadSave().then(() => done.push('load'))
    await tick()
    // Only the first has gone out; the second waits for it even though it was asked for at once.
    expect(fake.calls.map((c) => c.command)).toEqual(['write_save'])
    fake.pending.shift()!.resolve(null)
    await first
    await tick()
    expect(fake.calls.map((c) => (c.args as { save?: { updatedAt: string } } | undefined)?.save?.updatedAt ?? c.command)).toEqual(['1', '2'])
    fake.pending.shift()!.reject('disk full')
    await expect(second).rejects.toThrow('disk full')
    await tick()
    // A failed write does not stop the queue.
    expect(fake.calls.map((c) => c.command)).toEqual(['write_save', 'write_save', 'load_save'])
    fake.pending.shift()!.resolve(null)
    await load
    await saveIdle()
    expect(done).toEqual(['1', 'load'])
    // Other calls do not wait for the save queue: they go out at once.
    void api.writeSave(save(3))
    void api.appInfo()
    expect(fake.calls.at(-1)?.command).toBe('app_info')
    await tick()
    expect(fake.calls.at(-1)?.command).toBe('write_save')
  })

  it('rejects with an Error that carries the Rust side’s message', async () => {
    const fake = fakeCore()
    const { api } = createTauriBridge(fake.core)
    const opening = api.openExternal('http://example.com/')
    fake.pending.shift()!.reject('openExternal: only https URLs can be opened')
    const error = await opening.catch((e: unknown) => e)
    expect(error).toBeInstanceOf(Error)
    expect((error as Error).message).toBe('openExternal: only https URLs can be opened')
    const odd = api.appInfo()
    fake.pending.shift()!.reject({ code: 7 })
    await expect(odd).rejects.toThrow('{"code":7}')
  })

  it('parses a ShinyDex file the Rust side read, and passes its reasons on', async () => {
    const fake = fakeCore()
    const { api } = createTauriBridge(fake.core)
    const answers: unknown[] = [
      null,
      { reason: 'too-large' },
      { fileName: 'export.json', text: '{"entries":[{"species":172,"game":"za","date":"2026-01-08"}]}' },
      { fileName: 'notes.txt', text: 'nothing to see' }
    ]
    fake.answerAll(() => answers.shift())
    expect(await api.readShinyDex()).toBeNull()
    expect(await api.readShinyDex()).toEqual({ ok: false, reason: 'too-large' })
    expect(await api.readShinyDex()).toMatchObject({ ok: true, history: { fileName: 'export.json', source: 'export', rows: [{ game: 'za', known: { species: 172 } }] } })
    expect(await api.readShinyDex()).toEqual({ ok: false, reason: 'not-shinydex' })
  })

  it('passes update snapshots on until it is told to stop, even before the listener is in place', async () => {
    const fake = fakeCore()
    const { api } = createTauriBridge(fake.core)
    const seen: UpdateState[] = []
    const stop = api.onUpdateState((state) => seen.push(state))
    await tick()
    fake.emit(UPDATE_EVENT, { phase: 'checking' })
    stop()
    fake.emit(UPDATE_EVENT, { phase: 'idle' })
    expect(seen).toEqual([{ phase: 'checking' }])
    expect(fake.unlistened).toBe(1)
    // Stopped before `listen` has answered: it is undone as soon as it does.
    const early = api.onUpdateState((state) => seen.push(state))
    early()
    await tick()
    fake.emit(UPDATE_EVENT, { phase: 'available' })
    expect(seen).toHaveLength(1)
    expect(fake.unlistened).toBe(2)
  })

  it('on close, writes what is not saved yet and only then lets the window go', async () => {
    const fake = fakeCore()
    const target = new EventTarget()
    const bridge = createTauriBridge(fake.core, { target })
    // The save store writes on pagehide (store/save.ts).
    target.addEventListener('pagehide', () => void bridge.api.writeSave(save(9)))
    const closing = bridge.handleClose()
    await tick()
    expect(fake.calls.map((c) => c.command)).toEqual(['write_save'])
    fake.pending.shift()!.resolve(null)
    await tick()
    await tick()
    expect(fake.calls.map((c) => c.command)).toEqual(['write_save', 'close_ready'])
    fake.pending.shift()!.resolve(null)
    await closing
    expect(CLOSE_EVENT).toBe('pelagix:close-requested')
  })

  it('names the platform as Node did', () => {
    expect(platformOf('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/143.0')).toBe('win32')
    expect(platformOf('Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)')).toBe('darwin')
    expect(platformOf('Mozilla/5.0 (X11; Linux x86_64)')).toBe('linux')
  })
})
