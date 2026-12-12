import { describe, expect, it } from 'vitest'
import { artifactNames, bundlerSetupName, defaultNotes, formatPubDate, githubAssetUrl, manifestText, PLATFORMS, releaseManifest } from './manifest'

const signature = Buffer.from('untrusted comment: signature from tauri secret key\nRUR...\ntrusted comment: timestamp:1\tfile:x\tversion:1.0.0\nAAAA\n').toString('base64')

describe('latest.json', () => {
  const input = {
    version: '1.0.0',
    notes: 'Notes',
    pubDate: new Date('2026-12-11T14:05:09.123Z'),
    signature: `${signature}\n`,
    url: 'https://github.com/HydrosPlays/Pelagix/releases/download/v1.0.0/Pelagix-1.0.0-setup.exe'
  }

  it('describes the setup exe for both keys the updater looks under', () => {
    const manifest = releaseManifest(input)
    expect(manifest).toEqual({
      version: '1.0.0',
      notes: 'Notes',
      pub_date: '2026-12-11T14:05:09Z',
      platforms: {
        'windows-x86_64': { signature, url: input.url },
        'windows-x86_64-nsis': { signature, url: input.url }
      }
    })
    expect(Object.keys(manifest.platforms)).toEqual([...PLATFORMS])
    expect(manifestText(manifest).endsWith('}\n')).toBe(true)
    expect(JSON.parse(manifestText(manifest))).toEqual(manifest)
  })

  it('refuses a version, a signature or an address that cannot be right', () => {
    expect(() => releaseManifest({ ...input, version: 'v1.0.0' })).toThrow('not a version')
    expect(() => releaseManifest({ ...input, version: '1.0' })).toThrow('not a version')
    expect(() => releaseManifest({ ...input, signature: 'AAAA' })).toThrow('.sig')
    expect(() => releaseManifest({ ...input, url: 'Pelagix-1.0.0-setup.exe' })).toThrow('address')
    expect(releaseManifest({ ...input, version: '1.1.0-beta.1' }).version).toBe('1.1.0-beta.1')
  })

  it('names the files as the Electron releases did and points at the tagged release', () => {
    expect(artifactNames('Pelagix', '1.0.0')).toEqual({ setup: 'Pelagix-1.0.0-setup.exe', portable: 'Pelagix-1.0.0-portable.exe' })
    expect(artifactNames('Pelagix Test', '1.0.1').setup).toBe('Pelagix-Test-1.0.1-setup.exe')
    expect(bundlerSetupName('Pelagix', '1.0.0')).toBe('Pelagix_1.0.0_x64-setup.exe')
    expect(githubAssetUrl('HydrosPlays/Pelagix', '1.0.0', 'Pelagix-1.0.0-setup.exe')).toBe('https://github.com/HydrosPlays/Pelagix/releases/download/v1.0.0/Pelagix-1.0.0-setup.exe')
    expect(() => githubAssetUrl('https://evil/x', '1.0.0', 'a.exe')).toThrow('not a repository')
    expect(defaultNotes('HydrosPlays/Pelagix', '1.0.0')).toBe('See https://github.com/HydrosPlays/Pelagix/releases/tag/v1.0.0 for what is new in Pelagix 1.0.0.')
  })

  it('writes the date in UTC to the second', () => {
    expect(formatPubDate(new Date(Date.UTC(2027, 0, 2, 3, 4, 5, 678)))).toBe('2027-01-02T03:04:05Z')
  })
})
