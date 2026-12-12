import { resolve } from 'node:path'
import { defineConfig } from 'vitest/config'

const root = import.meta.dirname

export default defineConfig({
  resolve: {
    alias: {
      '@renderer': resolve(root, 'src/renderer/src'),
      '@shared': resolve(root, 'src/shared')
    }
  },
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts', 'scripts/**/*.test.ts', 'tools/**/*.test.ts'],
    // The palette test reads these two stylesheets as text (styles/smartdex.test.ts); other CSS stays out of tests.
    css: { include: [/styles[\\/](smartdex|tokens)\.css/] }
  }
})
