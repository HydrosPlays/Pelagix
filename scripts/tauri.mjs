// Runs the Tauri CLI:  node scripts/tauri.mjs <dev|build> [options]
//
// `dev` gets a data folder of its own unless PELAGIX_DATA_DIR is already set: `.dev-data` in this
// project. A development run never touches the real save in %APPDATA%\Pelagix.
import { spawnSync } from 'node:child_process'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const cli = resolve(root, 'node_modules', '@tauri-apps', 'cli', 'tauri.js')
const args = process.argv.slice(2)
const env = { ...process.env }
if (args[0] === 'dev' && !env.PELAGIX_DATA_DIR) {
  env.PELAGIX_DATA_DIR = resolve(root, '.dev-data')
  console.log(`[pelagix] data folder for this run: ${env.PELAGIX_DATA_DIR}`)
}
const result = spawnSync(process.execPath, [cli, ...args], { cwd: root, env, stdio: 'inherit' })
process.exit(result.status ?? 1)
