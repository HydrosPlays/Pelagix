import { rm } from 'node:fs/promises'
import { resolve } from 'node:path'
import { defineConfig, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'

/**
 * One config for the interface: the Tauri app loads it (dev server in `npm run dev`, the built
 * files in `src-tauri`'s release and debug builds), and `npm run dev:web` serves it on its own to a
 * normal browser, where `window.api` is absent and the save goes to localStorage.
 *
 * PELAGIX_WEB_PORT / PELAGIX_VITE_CACHE let several dev servers run side by side, each on its own
 * origin (so each has its own localStorage save) and with its own dependency cache.
 */

const root = import.meta.dirname
const port = Number(process.env['PELAGIX_WEB_PORT'] ?? 5199)
const cacheDir = process.env['PELAGIX_VITE_CACHE']

/** Pre-bundled up front: discovering these lazily re-optimises mid-session and briefly loads two Reacts. */
const OPTIMIZE_DEPS: string[] = ['react', 'react-dom', 'react-dom/client', 'react/jsx-runtime', 'react/jsx-dev-runtime', 'zustand', 'zustand/middleware', 'animejs', 'wouter', '@tanstack/react-virtual', '@tauri-apps/api/core', '@tauri-apps/api/event', '@tauri-apps/api/window']

/** Folder inside the renderer's public directory holding the small development dataset. */
const DEV_FIXTURE_DIR = 'data-fixture'

/**
 * Keeps the development fixture out of production builds. It lives in the renderer's public
 * folder so that the dev server can fall back to it while the real datasets are not built yet; a
 * production build never reads it (a missing dataset is an error there), so it is removed from
 * the output once everything has been written.
 */
function dropDevFixture(): Plugin {
  let outDir = ''
  return {
    name: 'pelagix:drop-dev-fixture',
    apply: 'build',
    configResolved(config) {
      outDir = resolve(config.root, config.build.outDir)
    },
    async closeBundle() {
      if (outDir !== '') await rm(resolve(outDir, DEV_FIXTURE_DIR), { recursive: true, force: true })
    }
  }
}

export default defineConfig({
  root: resolve(root, 'src/renderer'),
  base: './',
  ...(cacheDir ? { cacheDir: resolve(root, cacheDir) } : {}),
  // Tauri prints its own output; keep Vite's next to it readable.
  clearScreen: false,
  resolve: {
    alias: {
      '@renderer': resolve(root, 'src/renderer/src'),
      '@shared': resolve(root, 'src/shared')
    }
  },
  plugins: [react(), dropDevFixture()],
  optimizeDeps: { include: OPTIMIZE_DEPS },
  server: { host: '127.0.0.1', port, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  preview: { host: '127.0.0.1', port, strictPort: true },
  // WebView2 is Chromium (Edge 120+ on every supported Windows). One chunk on purpose: everything
  // is served from inside the app, so splitting buys nothing.
  build: { target: 'chrome120', minify: 'esbuild', outDir: resolve(root, 'out/web'), emptyOutDir: true, chunkSizeWarningLimit: 1500 }
})
