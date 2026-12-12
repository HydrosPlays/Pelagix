/**
 * The Smart Dex palette in all ten combinations (five shells × Holo / Light): text and controls
 * keep their contrast. Reads smartdex.css and tokens.css as they are and resolves the custom
 * properties for each combination the way the cascade does.
 */

import { describe, expect, it } from 'vitest'
import { SHELL_IDS, type ShellId, type ThemeId } from '@shared/save-types'
import smartdex from './smartdex.css?raw'
import tokens from './tokens.css?raw'

type Combo = { shell: ShellId; theme: ThemeId }
type Rgba = [number, number, number, number]

interface Block {
  attrs: Record<string, string>
  order: number
  decls: Map<string, string>
}

/** The blocks whose selector is `:root` plus attribute selectors on data-shell / data-theme. */
function parseBlocks(css: string, start: number): Block[] {
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, '')
  const out: Block[] = []
  let order = start
  for (const match of clean.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const decls = new Map<string, string>()
    for (const decl of match[2]!.split(';')) {
      const m = /^\s*(--[\w-]+)\s*:\s*([\s\S]+?)\s*$/.exec(decl)
      if (m) decls.set(m[1]!, m[2]!)
    }
    for (const selector of match[1]!.split(',').map((s) => s.trim())) {
      if (!/^:root(\[data-(theme|shell)='[\w-]+'\])*$/.test(selector)) continue
      const attrs: Record<string, string> = {}
      for (const a of selector.matchAll(/\[data-(theme|shell)='([\w-]+)'\]/g)) attrs[a[1]!] = a[2]!
      out.push({ attrs, order: order++, decls })
    }
  }
  return out
}

const BLOCKS = [...parseBlocks(smartdex, 0), ...parseBlocks(tokens, 10_000)]

function resolve(combo: Combo): (name: string) => string {
  const applied = BLOCKS.filter((b) => Object.entries(b.attrs).every(([k, v]) => (k === 'shell' ? combo.shell : combo.theme) === v)).sort(
    (a, b) => Object.keys(a.attrs).length - Object.keys(b.attrs).length || a.order - b.order
  )
  const vars = new Map<string, string>()
  for (const block of applied) for (const [k, v] of block.decls) vars.set(k, v)
  const get = (name: string, depth = 0): string => {
    const value = vars.get(name)
    if (value === undefined) throw new Error(`${name} is not defined for ${combo.shell}/${combo.theme}`)
    if (depth > 8) throw new Error(`${name}: var() loop`)
    return value.replace(/var\((--[\w-]+)\)/g, (_m, inner: string) => get(inner, depth + 1))
  }
  return get
}

function parseColour(text: string): Rgba {
  const hex = /^#([0-9a-f]{6})$/i.exec(text.trim())
  if (hex) {
    const n = parseInt(hex[1]!, 16)
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1]
  }
  const rgba = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)\s*(?:,\s*([\d.]+)\s*)?\)$/.exec(text.trim())
  if (rgba) return [Number(rgba[1]), Number(rgba[2]), Number(rgba[3]), rgba[4] === undefined ? 1 : Number(rgba[4])]
  throw new Error(`Not a plain colour: ${text}`)
}

/** `top` painted over an opaque `under`. */
function over(top: Rgba, under: Rgba): Rgba {
  const a = top[3]
  return [top[0] * a + under[0] * (1 - a), top[1] * a + under[1] * (1 - a), top[2] * a + under[2] * (1 - a), 1]
}

function luminance([r, g, b]: Rgba): number {
  const lin = (c: number): number => {
    const s = c / 255
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

function contrast(a: Rgba, b: Rgba): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number]
  return (hi + 0.05) / (lo + 0.05)
}

const COMBOS: Combo[] = SHELL_IDS.flatMap((shell) => (['dark', 'light'] as const).map((theme) => ({ shell, theme })))
/** Body text and small labels. */
const TEXT = 4.5
/** Icons, chart marks, control outlines. */
const GRAPHIC = 3

describe.each(COMBOS)('the $shell shell with the $theme screen', (combo) => {
  const v = resolve(combo)
  const c = (name: string): Rgba => parseColour(v(name))
  const bg = c('--bg')
  const panel = over(c('--panel'), bg)
  const shells = [c('--shell-hi'), c('--shell'), c('--shell-lo')]
  // The top-edge gloss of the frame: 12% white over the highlight.
  const gloss = over([255, 255, 255, 0.12], c('--shell-hi'))

  it('keeps text on the frame readable everywhere on the shell', () => {
    for (const shell of shells) expect(contrast(c('--on-shell'), shell)).toBeGreaterThanOrEqual(TEXT)
    for (const shell of shells) expect(contrast(c('--on-shell'), over(c('--shell-well'), shell))).toBeGreaterThanOrEqual(TEXT)
    for (const shell of shells) expect(contrast(c('--on-shell'), over(c('--shell-well-hover'), shell))).toBeGreaterThanOrEqual(TEXT)
    // The window buttons' glyphs sit in the gloss.
    expect(contrast(c('--on-shell'), gloss)).toBeGreaterThanOrEqual(GRAPHIC)
  })

  it('keeps the screen text readable on the screen and on its panels', () => {
    for (const name of ['--ink', '--ink-2', '--dim', '--neon-ink', '--shiny-ink', '--acc']) {
      expect(contrast(c(name), bg), name).toBeGreaterThanOrEqual(TEXT)
      expect(contrast(c(name), panel), name).toBeGreaterThanOrEqual(TEXT)
    }
  })

  it('draws rings, bars and edges strong enough to see', () => {
    for (const name of ['--neon', '--acc', '--shiny']) expect(contrast(c(name), bg), name).toBeGreaterThanOrEqual(GRAPHIC)
  })

  it('keeps text on filled neon controls and on the accent gradient readable', () => {
    expect(contrast(c('--on-neon'), c('--neon-fill'))).toBeGreaterThanOrEqual(TEXT)
    // Primary buttons of the older screens: --text-on-accent over --accent-grad, which runs from --acc to the neon.
    const onAccent = c('--text-on-accent')
    for (const stop of ['--acc', combo.theme === 'light' ? '--neon-ink' : '--neon']) expect(contrast(onAccent, c(stop)), stop).toBeGreaterThanOrEqual(TEXT)
  })

  it('keeps the assistant bubble readable over the frame', () => {
    for (const shell of shells) {
      const bubble = over(c('--bubble'), shell)
      expect(contrast(c('--bubble-ink'), bubble)).toBeGreaterThanOrEqual(TEXT)
      expect(contrast(c('--bubble-mark'), bubble)).toBeGreaterThanOrEqual(TEXT)
    }
  })

  it('maps the older tokens onto the palette with readable text', () => {
    for (const surface of [bg, over(c('--surface-1'), bg), over(c('--surface-2'), bg), c('--surface-solid')]) {
      for (const name of ['--text-1', '--text-2', '--text-3', '--accent']) expect(contrast(c(name), surface), name).toBeGreaterThanOrEqual(TEXT)
    }
    expect(contrast(c('--focus-ring'), bg)).toBeGreaterThanOrEqual(GRAPHIC)
  })
})

describe('the palette file', () => {
  it('defines every shell for the frame and for the settings preview', () => {
    for (const shell of SHELL_IDS) {
      expect(smartdex).toContain(`:root[data-shell='${shell}']`)
      expect(smartdex).toContain(`[data-shell-preview='${shell}']`)
    }
  })
})
