/**
 * latest.yml: what the Electron versions of Pelagix (0.2.0 to 0.11.0) read to learn of a new
 * version, through electron-updater's GitHub provider. It asks GitHub for the newest release and
 * reads `releases/download/<tag>/latest.yml` there, so every release has to carry this file for
 * as long as 0.x copies are around to be moved over.
 *
 * Given this file, an installed 0.x copy offers the new version, downloads the setup exe it names
 * (all of it: there is no .blockmap, and electron-updater then falls back to a full download),
 * checks it against the SHA-512 below and runs it as `--updated /S --force-run`. The setup's
 * installer hooks remove the Electron install, keep the save and open the new app
 * (src-tauri/nsis/installer-hooks.nsh). A 0.x portable copy only offers the release page.
 *
 * The layout is electron-builder's own (26.x): the same keys in the same order.
 */

import { createHash } from 'node:crypto'

export interface ElectronManifestInput {
  version: string
  /** The setup exe's file name, as uploaded to the release. */
  setup: string
  /** The setup exe itself. */
  bytes: Uint8Array
  releaseDate: Date
}

const VERSION = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/
/** Plain YAML scalars only: nothing in a name may need quoting. */
const FILE_NAME = /^[A-Za-z0-9][A-Za-z0-9._-]*\.exe$/

/** SHA-512 in base64, the way electron-updater compares a download. */
export function sha512Base64(bytes: Uint8Array): string {
  return createHash('sha512').update(bytes).digest('base64')
}

export function electronManifestText(input: ElectronManifestInput): string {
  if (!VERSION.test(input.version)) throw new Error(`not a version: ${input.version}`)
  if (!FILE_NAME.test(input.setup)) throw new Error(`not a setup file name: ${input.setup}`)
  if (input.bytes.length === 0) throw new Error('the setup exe is empty')
  const sha512 = sha512Base64(input.bytes)
  return [
    `version: ${input.version}`,
    'files:',
    `  - url: ${input.setup}`,
    `    sha512: ${sha512}`,
    `    size: ${input.bytes.length}`,
    `path: ${input.setup}`,
    `sha512: ${sha512}`,
    `releaseDate: '${input.releaseDate.toISOString()}'`,
    ''
  ].join('\n')
}
