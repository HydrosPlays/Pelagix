/**
 * Installs `window.api` when the page runs inside the Tauri app. Imported first by main.tsx, so it
 * is in place before any other module looks (lib/env.ts reads it once). In a plain browser
 * (`npm run dev:web`) and under vitest it does nothing, and the page falls back to localStorage
 * and CDN sprites as before.
 */

import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { createFrameApi, installFrameApi } from './frame'
import { CLOSE_EVENT, createTauriBridge, type TauriCore } from './tauri'
import './bridge.css'

if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window && window.api === undefined) {
  const core: TauriCore = { invoke, listen: (event, handler) => listen(event, handler) }
  const bridge = createTauriBridge(core)
  window.api = bridge.api
  installFrameApi(createFrameApi(core))
  document.documentElement.classList.add('is-tauri')
  void listen(CLOSE_EVENT, () => {
    // The Rust side closes the window by itself after a few seconds if this never answers.
    bridge.handleClose().catch(() => {})
  })
}
