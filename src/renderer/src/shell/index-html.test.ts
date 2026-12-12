import { describe, expect, it } from 'vitest'
import html from '../../index.html?raw'
import { LANGUAGE_STORAGE_KEY } from './language'
import { SHELL_STORAGE_KEY, THEME_STORAGE_KEY } from './theme'

const csp = /http-equiv="Content-Security-Policy"\s+content="([^"]+)"/.exec(html)?.[1] ?? ''
const scriptSrc = csp.split(';').map((part) => part.trim()).find((part) => part.startsWith('script-src')) ?? ''
const inlineScripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]!)

async function hashOf(text: string): Promise<string> {
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)))
  return `'sha256-${btoa(String.fromCharCode(...digest))}'`
}

describe('index.html', () => {
  it('has the boot screen and its two scripts', () => {
    expect(html).toContain('id="boot"')
    expect(html).toContain('id="boot-status"')
    expect(inlineScripts).toHaveLength(2)
  })

  it('allows exactly its own inline scripts in the content security policy', async () => {
    const allowed = scriptSrc.split(/\s+/).filter((token) => token.startsWith("'sha256-"))
    const wanted = await Promise.all(inlineScripts.map(hashOf))
    // When a script changes, put the hash printed here into the CSP of index.html.
    expect(allowed.sort()).toEqual(wanted.sort())
    expect(scriptSrc).not.toContain('unsafe-inline')
  })

  it('reads the same storage keys as the app', () => {
    for (const key of [THEME_STORAGE_KEY, SHELL_STORAGE_KEY, LANGUAGE_STORAGE_KEY, 'pelagix.tagline']) expect(html).toContain(`'${key}'`)
  })
})
