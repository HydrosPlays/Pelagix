import { createHash, generateKeyPairSync, sign, type KeyObject } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { readPublicKey, signedVersion, verifyMinisign } from './minisign'

const fixtures = join(import.meta.dirname, 'fixtures')
const b64 = (text: string): string => Buffer.from(text, 'utf8').toString('base64')

/** A key and signatures in minisign's format, made here, so that every field can be broken on purpose. */
function makeKey(): { publicKey: string; keyId: Buffer; privateKey: KeyObject } {
  const { publicKey, privateKey } = generateKeyPairSync('ed25519')
  const raw = Buffer.from(publicKey.export({ format: 'jwk' }).x!, 'base64url')
  const keyId = Buffer.from('0123456789abcdef', 'hex')
  const line = Buffer.concat([Buffer.from('Ed', 'latin1'), keyId, raw]).toString('base64')
  return { publicKey: b64(`untrusted comment: minisign public key: 0123456789ABCDEF\n${line}\n`), keyId, privateKey }
}

function makeSignature(key: ReturnType<typeof makeKey>, data: Buffer, trusted: string, algorithm: 'ED' | 'Ed' = 'ED'): string {
  const message = algorithm === 'ED' ? createHash('blake2b512').update(data).digest() : data
  const signature = sign(null, message, key.privateKey)
  const box = Buffer.concat([Buffer.from(algorithm, 'latin1'), key.keyId, signature]).toString('base64')
  const global = sign(null, Buffer.concat([signature, Buffer.from(trusted, 'utf8')]), key.privateKey).toString('base64')
  return b64(`untrusted comment: signature from tauri secret key\n${box}\ntrusted comment: ${trusted}\n${global}\n`)
}

describe('verifyMinisign', () => {
  it('accepts what the Tauri CLI signed and reads the version it was signed for', () => {
    const data = readFileSync(join(fixtures, 'signed.txt'))
    const signature = readFileSync(join(fixtures, 'signed.txt.sig'), 'utf8')
    const key = readFileSync(join(fixtures, 'throwaway.key.pub'), 'utf8')
    const result = verifyMinisign(data, signature, key)
    expect(result).toMatchObject({ ok: true, reason: null })
    expect(signedVersion(result.trustedComment!)).toBe('9.8.7')
    expect(result.trustedComment).toMatch(/^timestamp:\d+\tfile:signed\.txt\tversion:9\.8\.7$/)
    // One byte changed: no longer.
    const changed = Buffer.from(data)
    changed[3] = changed[3]! ^ 1
    expect(verifyMinisign(changed, signature, key)).toMatchObject({ ok: false, reason: 'the file does not match the signature' })
  })

  it('checks prehashed and legacy signatures alike', () => {
    const key = makeKey()
    const data = Buffer.from('setup exe bytes')
    for (const algorithm of ['ED', 'Ed'] as const) {
      expect(verifyMinisign(data, makeSignature(key, data, 'version:1.0.0', algorithm), key.publicKey).ok).toBe(true)
    }
  })

  it('turns down another key, a changed trusted comment and anything that is no signature', () => {
    const key = makeKey()
    const other = makeKey()
    const data = Buffer.from('setup exe bytes')
    const good = makeSignature(key, data, 'timestamp:1\tfile:x\tversion:1.0.0')
    // The same key id but another key: the signature does not hold.
    expect(verifyMinisign(data, good, other.publicKey).ok).toBe(false)
    const decoded = Buffer.from(good, 'base64').toString('utf8')
    const swapped = b64(decoded.replace('version:1.0.0', 'version:9.9.9'))
    expect(verifyMinisign(data, swapped, key.publicKey)).toMatchObject({ ok: false, reason: 'the trusted comment does not match the signature', trustedComment: null })
    const otherId = { ...key, keyId: Buffer.from('ffffffffffffffff', 'hex') }
    expect(verifyMinisign(data, makeSignature(otherId, data, 'x'), key.publicKey)).toMatchObject({ ok: false, reason: 'signed with another key' })
    for (const junk of ['', 'bm90IGEgc2lnbmF0dXJl', b64('untrusted comment: x\nAAAA\ntrusted comment: y\nAAAA\n')]) {
      expect(verifyMinisign(data, junk, key.publicKey).ok).toBe(false)
    }
    expect(verifyMinisign(data, good, b64('untrusted comment: x\nAAAA\n'))).toMatchObject({ ok: false, reason: 'not a minisign public key' })
  })

  it('reads the public key tauri.conf.json carries', () => {
    const config = JSON.parse(readFileSync(join(import.meta.dirname, '..', '..', 'src-tauri', 'tauri.conf.json'), 'utf8')) as { plugins: { updater: { pubkey: string } } }
    expect(readPublicKey(config.plugins.updater.pubkey)).not.toBeNull()
  })
})

describe('signedVersion', () => {
  it('reads the version field and nothing that only looks like it', () => {
    expect(signedVersion('timestamp:1\tfile:a.exe\tversion:1.0.0')).toBe('1.0.0')
    expect(signedVersion('timestamp:1\tfile:version:2.0.0.exe')).toBeNull()
    expect(signedVersion('timestamp:1')).toBeNull()
  })
})
