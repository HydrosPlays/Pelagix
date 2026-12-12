// Builds the release files into dist/:   npm run dist [-- --notes <notes.md>]
//
//   Pelagix-<version>-setup.exe      the installer (Tauri's NSIS bundle), signed for the updater
//   Pelagix-<version>-portable.exe   the single-file portable copy (cargo feature `portable`)
//   latest.json                      the updater manifest: upload it with the two exes
//   latest.yml                       the same news for 0.x copies (electron-updater): upload it too
//
// The version is package.json's. The updater key goes to the bundler by path only, in
// TAURI_SIGNING_PRIVATE_KEY (default ~/.pelagix-keys/pelagix-updater.key, no password); this
// script never opens it. --notes fills latest.json's notes, which the app shows only when it
// cannot get GitHub's release notes; without it they point at the release page.
//
// --test-identity [--version <x.y.z>] builds the release tests' "Pelagix Test" instead
// (tauri.test.conf.json, cargo feature test-identity) into dist-test/<version>/, its latest.json pointing at
// a local server on 127.0.0.1:47613. Never publish those.

import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { artifactNames, bundlerSetupName, defaultNotes, githubAssetUrl, manifestText, releaseManifest } from './release/manifest.ts'
import { signedVersion, verifyMinisign } from './release/minisign.ts'
import { electronManifestText } from './release/electron.ts'

const REPO = 'HydrosPlays/Pelagix'
const TEST_SERVER = 'http://127.0.0.1:47613'

const root = resolve(import.meta.dirname, '..')
const tauriDir = join(root, 'src-tauri')
const releaseDir = join(tauriDir, 'target', 'release')

function fail(message: string): never {
  console.error(`[dist] ${message}`)
  process.exit(1)
}

function run(command: string, args: string[], env: NodeJS.ProcessEnv = process.env): void {
  const result = spawnSync(command, args, { cwd: root, env, stdio: 'inherit' })
  if (result.status !== 0) fail(`${[command, ...args].join(' ')} failed`)
}

const { values: options } = parseArgs({
  options: { notes: { type: 'string' }, 'test-identity': { type: 'boolean', default: false }, version: { type: 'string' } },
  strict: true
})
const test = options['test-identity'] === true
const packageVersion = (JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')) as { version: string }).version
if (!test && options.version !== undefined) fail('the version of a release is the one in package.json')
const version = options.version ?? packageVersion
const productName = test ? 'Pelagix Test' : 'Pelagix'
const outDir = test ? join(root, 'dist-test', version) : join(root, 'dist')

// The key, by path. Never read here.
const keyPath = process.env['TAURI_SIGNING_PRIVATE_KEY'] || join(homedir(), '.pelagix-keys', 'pelagix-updater.key')
if (!existsSync(keyPath) || !statSync(keyPath).isFile()) fail('TAURI_SIGNING_PRIVATE_KEY has to be the path of the updater key file')
const signingEnv: NodeJS.ProcessEnv = { ...process.env, TAURI_SIGNING_PRIVATE_KEY: keyPath, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env['TAURI_SIGNING_PRIVATE_KEY_PASSWORD'] ?? '' }
delete signingEnv['TAURI_SIGNING_PRIVATE_KEY_PATH']
// The portable build signs nothing and needs no key at all.
const plainEnv: NodeJS.ProcessEnv = { ...process.env }
delete plainEnv['TAURI_SIGNING_PRIVATE_KEY']
delete plainEnv['TAURI_SIGNING_PRIVATE_KEY_PATH']

const configArgs = test ? ['--config', join(tauriDir, 'tauri.test.conf.json'), ...(version !== packageVersion ? ['--config', JSON.stringify({ version })] : [])] : []
const features = (extra: string[]): string[] => {
  const list = [...extra, ...(test ? ['test-identity'] : [])]
  return list.length > 0 ? ['--features', list.join(',')] : []
}
const tauri = (args: string[], env: NodeJS.ProcessEnv): void => run(process.execPath, [join(root, 'scripts', 'tauri.mjs'), 'build', ...args], env)

console.log(`[dist] ${productName} ${version} into ${outDir}`)
const npm = process.env['npm_execpath']
if (npm) run(process.execPath, [npm, 'run', 'typecheck'])
else run('npm', ['run', 'typecheck'], { ...process.env })

// 1. The installer, and its signature for the updater.
tauri(['--bundles', 'nsis', ...configArgs, ...features([])], signingEnv)
const bundledSetup = join(releaseDir, 'bundle', 'nsis', bundlerSetupName(productName, version))
if (!existsSync(bundledSetup) || !existsSync(`${bundledSetup}.sig`)) fail(`the bundler wrote no ${bundledSetup} with a .sig`)
const signature = readFileSync(`${bundledSetup}.sig`, 'utf8').trim()

// 2. The portable exe, with the save reader inside.
tauri(['--no-bundle', ...configArgs, ...features(['portable'])], plainEnv)

// 3. The release files.
const names = artifactNames(productName, version)
rmSync(outDir, { recursive: true, force: true })
mkdirSync(outDir, { recursive: true })
copyFileSync(bundledSetup, join(outDir, names.setup))
copyFileSync(join(releaseDir, 'Pelagix.exe'), join(outDir, names.portable))
const notes = options.notes !== undefined ? readFileSync(resolve(options.notes), 'utf8') : defaultNotes(REPO, version)
const url = test ? `${TEST_SERVER}/${names.setup}` : githubAssetUrl(REPO, version, names.setup)
const manifest = releaseManifest({ version, notes, pubDate: new Date(), signature, url })
writeFileSync(join(outDir, 'latest.json'), manifestText(manifest))
// 0.x copies read latest.yml beside the setup exe in the same release (release/electron.ts).
writeFileSync(join(outDir, 'latest.yml'), electronManifestText({ version, setup: names.setup, bytes: readFileSync(join(outDir, names.setup)), releaseDate: new Date() }))

// 4. The installed app has to accept it: the signature checks out against its key and names this version.
const pubkey = (JSON.parse(readFileSync(join(tauriDir, 'tauri.conf.json'), 'utf8')) as { plugins: { updater: { pubkey: string } } }).plugins.updater.pubkey
const setupBytes = readFileSync(join(outDir, names.setup))
const check = verifyMinisign(setupBytes, signature, pubkey)
if (!check.ok) fail(`the setup's signature does not verify: ${check.reason}`)
if (signedVersion(check.trustedComment ?? '') !== version) fail(`the setup was signed for version ${signedVersion(check.trustedComment ?? '')}, not ${version}`)

for (const file of [names.setup, names.portable, 'latest.json', 'latest.yml']) {
  const bytes = readFileSync(join(outDir, file))
  const sha256 = createHash('sha256').update(bytes).digest('hex')
  console.log(`[dist] ${file}  ${(bytes.length / 1024 / 1024).toFixed(2)} MiB  sha256 ${sha256}`)
}
console.log(`[dist] the signature in latest.json verifies ${names.setup} for version ${version}`)
