import { createHash } from 'node:crypto'
import { describe, expect, it } from 'vitest'
import { electronManifestText, sha512Base64 } from './electron.ts'

const bytes = new TextEncoder().encode('a setup exe')
const date = new Date('2026-12-11T17:27:24.123Z')

describe('latest.yml for the Electron versions', () => {
  it('is laid out as electron-builder wrote it for 0.11.0', () => {
    const sha = createHash('sha512').update(bytes).digest('base64')
    expect(electronManifestText({ version: '1.0.0', setup: 'Pelagix-1.0.0-setup.exe', bytes, releaseDate: date })).toBe(
      [
        'version: 1.0.0',
        'files:',
        '  - url: Pelagix-1.0.0-setup.exe',
        `    sha512: ${sha}`,
        `    size: ${bytes.length}`,
        'path: Pelagix-1.0.0-setup.exe',
        `sha512: ${sha}`,
        "releaseDate: '2026-12-11T17:27:24.123Z'",
        ''
      ].join('\n')
    )
  })

  it('gives the checksum in base64, as electron-updater compares it', () => {
    const sha = sha512Base64(bytes)
    expect(Buffer.from(sha, 'base64')).toHaveLength(64)
    expect(sha).toBe(createHash('sha512').update(bytes).digest('base64'))
  })

  it('refuses what electron-updater could misread', () => {
    expect(() => electronManifestText({ version: '1.0', setup: 'Pelagix-1.0-setup.exe', bytes, releaseDate: date })).toThrow('not a version')
    expect(() => electronManifestText({ version: '1.0.0', setup: 'Pelagix 1.0.0 setup.exe', bytes, releaseDate: date })).toThrow('not a setup file name')
    expect(() => electronManifestText({ version: '1.0.0', setup: 'Pelagix-1.0.0-setup.exe: x', bytes, releaseDate: date })).toThrow('not a setup file name')
    expect(() => electronManifestText({ version: '1.0.0', setup: 'Pelagix-1.0.0-setup.exe', bytes: new Uint8Array(), releaseDate: date })).toThrow('empty')
  })
})
