/**
 * Checks a minisign signature the way the Tauri updater does (tauri-plugin-updater with the
 * minisign-verify crate), with Node's own Ed25519 and BLAKE2b: `npm run dist` uses it to make sure
 * the latest.json it writes verifies its setup exe against the key the app carries.
 *
 * Formats, as the Tauri CLI writes them: the public key and the signature are each the base64 of a
 * small text. The key's second line is base64 of "Ed" + key id (8 bytes) + Ed25519 key (32). The
 * signature's lines are: an untrusted comment, base64 of "ED" (prehashed: the file's BLAKE2b-512
 * is signed) or "Ed" (the file itself) + key id + signature (64), "trusted comment: ...", and base64
 * of the global signature (64) over the signature followed by the trusted comment.
 */

import { createHash, createPublicKey, verify, type KeyObject } from 'node:crypto'

export interface MinisignResult {
  ok: boolean
  /** The trusted comment, read only once the global signature holds it to be genuine. */
  trustedComment: string | null
  /** Why `ok` is false. */
  reason: string | null
}

const fail = (reason: string): MinisignResult => ({ ok: false, trustedComment: null, reason })

function decodeText(base64: string): string {
  return Buffer.from(base64.trim(), 'base64').toString('utf8')
}

/** The non-empty lines of a decoded key or signature text. */
function lines(text: string): string[] {
  return text.split(/\r?\n/).filter((line) => line !== '')
}

function ed25519Key(raw: Buffer): KeyObject {
  return createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x: raw.toString('base64url') }, format: 'jwk' })
}

/** Reads a public key as tauri.conf.json holds it (`plugins > updater > pubkey`). */
export function readPublicKey(publicKeyBase64: string): { keyId: Buffer; key: KeyObject } | null {
  const keyLine = lines(decodeText(publicKeyBase64)).find((line) => !line.startsWith('untrusted comment:'))
  if (keyLine === undefined) return null
  const raw = Buffer.from(keyLine, 'base64')
  if (raw.length !== 42 || raw.subarray(0, 2).toString('latin1') !== 'Ed') return null
  return { keyId: raw.subarray(2, 10), key: ed25519Key(raw.subarray(10, 42)) }
}

/** Whether `signatureBase64` (the content of a .sig file) signs `data` with the key `publicKeyBase64`. */
export function verifyMinisign(data: Uint8Array, signatureBase64: string, publicKeyBase64: string): MinisignResult {
  const publicKey = readPublicKey(publicKeyBase64)
  if (publicKey === null) return fail('not a minisign public key')
  const parts = lines(decodeText(signatureBase64))
  if (parts.length !== 4 || !parts[0]!.startsWith('untrusted comment:') || !parts[2]!.startsWith('trusted comment: ')) return fail('not a minisign signature')
  const box = Buffer.from(parts[1]!, 'base64')
  if (box.length !== 74) return fail('not a minisign signature')
  const algorithm = box.subarray(0, 2).toString('latin1')
  if (algorithm !== 'ED' && algorithm !== 'Ed') return fail(`unknown signature algorithm ${algorithm}`)
  if (!box.subarray(2, 10).equals(publicKey.keyId)) return fail('signed with another key')
  const signature = box.subarray(10, 74)
  const message = algorithm === 'ED' ? createHash('blake2b512').update(data).digest() : Buffer.from(data)
  if (!verify(null, message, publicKey.key, signature)) return fail('the file does not match the signature')
  const trustedComment = parts[2]!.slice('trusted comment: '.length)
  const globalSignature = Buffer.from(parts[3]!, 'base64')
  if (globalSignature.length !== 64 || !verify(null, Buffer.concat([signature, Buffer.from(trustedComment, 'utf8')]), publicKey.key, globalSignature)) {
    return fail('the trusted comment does not match the signature')
  }
  return { ok: true, trustedComment, reason: null }
}

/** The version a signature was made for: `version:` in its trusted comment, as the updater reads it. */
export function signedVersion(trustedComment: string): string | null {
  for (const field of trustedComment.split('\t')) if (field.startsWith('version:')) return field.slice('version:'.length)
  return null
}
