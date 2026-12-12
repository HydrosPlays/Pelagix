/**
 * Starts the built app (src-tauri/target/release/Pelagix.exe) for a capture run and wraps the
 * page in the helpers the shots use.
 *
 * What is real: the Rust core, the page bridge, the sprite.localhost protocol, the save file on
 * disk, the Smart Dex frame with its own window buttons. What the run controls from outside:
 *
 *   - the data folder (PELAGIX_DATA_DIR, a scratch folder under the OS temp folder, never the
 *     real one);
 *   - the window: opened outside every display without the focus (PELAGIX_TEST_OFFSCREEN), its
 *     page laid out at exactly WIDTH x HEIGHT at a display scale of 1 (the DevTools protocol's
 *     device metrics, so the size of your displays does not matter);
 *   - the page's clock, pinned to the demo save's "today" so dates, streaks and the greeting
 *     come out the same on every run;
 *   - updates.json: the automatic update check is off and this version counts as already run, so
 *     no request goes out and no What's new window opens.
 */

import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { connect, sleep } from './cdp.mjs'

const HERE = dirname(fileURLToPath(import.meta.url))
export const ROOT = resolve(HERE, '../..')
export const EXE = join(ROOT, 'src-tauri/target/release/Pelagix.exe')
export const WIDTH = 1440
export const HEIGHT = 900
/** Scratch data folder. Only sprite-cache/ survives between runs (it is a pure download cache). */
export const DATA_DIR = join(tmpdir(), 'pelagix-screenshots', 'data')

const freePort = () =>
  new Promise((resolvePort, reject) => {
    const server = createServer()
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address()
      server.close(() => resolvePort(port))
    })
  })

/** Empties the scratch data folder, keeping the downloaded sprites unless `fresh`. */
export function resetDataDir({ fresh = false } = {}) {
  mkdirSync(DATA_DIR, { recursive: true })
  for (const name of readdirSync(DATA_DIR)) {
    if (name === 'sprite-cache' && !fresh) continue
    rmSync(join(DATA_DIR, name), { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })
  }
}

/**
 * Replaces the page's Date with one that runs `offsetMs` ahead of (or behind) the real clock.
 * Timers and animation frames are untouched, so everything still moves at normal speed.
 */
const pinnedClockScript = (offsetMs) => `(() => {
  const RealDate = Date
  const offset = ${Math.round(offsetMs)}
  function PinnedDate(...args) {
    if (!new.target) return new PinnedDate().toString()
    return Reflect.construct(RealDate, args.length === 0 ? [RealDate.now() + offset] : args, new.target)
  }
  PinnedDate.prototype = RealDate.prototype
  PinnedDate.now = () => RealDate.now() + offset
  PinnedDate.parse = RealDate.parse
  PinnedDate.UTC = RealDate.UTC
  globalThis.Date = PinnedDate
})()`

/**
 * Launches the app on `save` with the page clock pinned to `clock` (a local date and time).
 * Resolves once the frame is on screen with the save loaded.
 */
export async function launchApp({ save, clock, theme = 'dark', log = () => {} }) {
  if (!existsSync(EXE)) throw new Error(`${EXE} is missing. Run "npm run build" first (npm run screenshots does it for you).`)
  const version = JSON.parse(readFileSync(join(ROOT, 'package.json'), 'utf8')).version

  writeFileSync(join(DATA_DIR, 'window.json'), JSON.stringify({ bounds: { x: 80, y: 60, width: WIDTH, height: HEIGHT }, maximized: false, theme }))
  writeFileSync(join(DATA_DIR, 'updates.json'), JSON.stringify({ v: 1, autoCheck: false, lastRunVersion: version }))
  // The first start is on an empty save, but one that already has its language (the demo save's),
  // so the "choose your language" pop-up never comes up in a capture run.
  writeFileSync(join(DATA_DIR, 'save.json'), JSON.stringify({ ...save, entries: [], achievements: {} }))

  const port = await freePort()
  const env = {
    ...process.env,
    PELAGIX_DATA_DIR: DATA_DIR,
    PELAGIX_TEST_OFFSCREEN: '1',
    // The window is off screen and never focused; it must keep drawing at full rate anyway.
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --force-device-scale-factor=1 --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling`
  }
  delete env.PELAGIX_SMOKE // the app's own boot test would quit it after a second and a half
  const child = spawn(EXE, [], { stdio: ['ignore', 'pipe', 'pipe'], env, windowsHide: true })
  let mainLog = ''
  child.stdout.on('data', (d) => (mainLog += d))
  child.stderr.on('data', (d) => (mainLog += d))

  let page
  const quit = async () => {
    // The window's own close button: the core waits for the last save to reach the disk, then exits.
    if (page) {
      await page.evaluate(`document.querySelector('.wc__button--close')?.click()`).catch(() => {})
      page.close()
    }
    for (let i = 0; i < 100 && child.exitCode === null; i++) await sleep(100)
    if (child.exitCode === null) child.kill()
    for (let i = 0; i < 30 && child.exitCode === null; i++) await sleep(100)
    return child.exitCode
  }

  try {
    page = await connect(port, { alive: () => child.exitCode === null })
    await page.send('Emulation.setDeviceMetricsOverride', { width: WIDTH, height: HEIGHT, deviceScaleFactor: 1, mobile: false })

    // The app has started on an empty save. Pin the clock for every later document, put the
    // demo save where the app keeps its save, and load the page again: this second load is the
    // app's real first run on that save (it validates every entry and checks the achievements).
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: pinnedClockScript(clock.getTime() - Date.now()) })
    await page.send('Emulation.setFocusEmulationEnabled', { enabled: true })
    await page.waitFor(`return document.readyState === 'complete' && !!document.querySelector('.shell')`, { timeoutMs: 20_000 })
    writeFileSync(join(DATA_DIR, 'save.json'), JSON.stringify(save))
    const reloaded = page.once('Page.loadEventFired')
    await page.send('Page.reload', { ignoreCache: false })
    await Promise.race([reloaded, sleep(20_000)])
    const ready = await page.waitFor(
      `return document.readyState === 'complete' && !!document.querySelector('.shell') && !document.querySelector('.boot') && !!document.querySelector('.frame-progress__count')`,
      { timeoutMs: 30_000 }
    )
    if (!ready) throw new Error('The app did not finish loading.')

    const metrics = await page.evaluate(`return {
      width: innerWidth, height: innerHeight, dpr: devicePixelRatio, api: typeof window.api,
      href: location.href, today: new Date().toString(),
      flag: document.querySelector('.frame-flag')?.innerText.trim() ?? null
    }`)
    log(`app up: ${metrics.width}x${metrics.height} @${metrics.dpr}x, clock ${metrics.today}`)
    if (metrics.width !== WIDTH || metrics.height !== HEIGHT || metrics.dpr !== 1) {
      throw new Error(`The page is ${metrics.width}x${metrics.height} at ${metrics.dpr}x; ${WIDTH}x${HEIGHT} at 1x is required.`)
    }
    if (metrics.api !== 'object' || !metrics.href.startsWith('http://tauri.localhost/')) throw new Error(`This is not the packaged page (${metrics.href}): window.api is ${metrics.api}.`)
    if (metrics.flag !== null) throw new Error(`The app started with a warning in its top bar: "${metrics.flag}".`)
  } catch (err) {
    await quit()
    throw new Error(`${err.message}\n--- app output ---\n${mainLog.trim().split(/\r?\n/).slice(-15).join('\n')}`)
  }

  return { page, port, quit, mainLog: () => mainLog }
}
