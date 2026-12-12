/**
 * The shared controls in the Smart Dex style keep their text readable in all ten combinations
 * (five shells × Holo / Light): filled keys, the soft and solid chips, badges, field labels and
 * errors, on the screen, on panels and on the raised surface of dialogs and popovers.
 *
 * Reads smartdex.css and tokens.css as they are (like styles/smartdex.test.ts) and the colour
 * formulas the components use (color-mix with black for the red keys), checked against the CSS.
 */

import { describe, expect, it } from 'vitest'
import { SHELL_IDS, type ShellId, type ThemeId } from '@shared/save-types'
import smartdex from '../../styles/smartdex.css?raw'
import tokens from '../../styles/tokens.css?raw'

// The components' own stylesheets, read from disk: the test setup only passes the palette's CSS
// through, and the renderer's type setup has no Node types (hence the untyped module name).
const fs = (await import(/* @vite-ignore */ ['node', 'fs'].join(':'))) as { readFileSync(path: URL, encoding: 'utf8'): string }
const own = (file: string): string => fs.readFileSync(new URL(file, import.meta.url), 'utf8')
const buttonCss = own('./Button.css')
const chipCss = own('./Chip.css')
const badgeCss = own('./Badge.css')

type Combo = { shell: ShellId; theme: ThemeId }
type Rgba = [number, number, number, number]

interface Block {
  attrs: Record<string, string>
  order: number
  decls: Map<string, string>
}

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

function resolver(combo: Combo): (name: string) => string {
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

const over = (top: Rgba, under: Rgba): Rgba => {
  const a = top[3]
  return [top[0] * a + under[0] * (1 - a), top[1] * a + under[1] * (1 - a), top[2] * a + under[2] * (1 - a), 1]
}

/** color-mix(in srgb, c p%, black). */
const shade = (c: Rgba, p: number): Rgba => [c[0] * p, c[1] * p, c[2] * p, 1]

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

/** The share of the base colour a control's colour-mix keeps, read from its CSS: `color-mix(in srgb, var(--catch) 80%, #000)`. */
function mixShare(css: string, token: string): number {
  const m = new RegExp(`color-mix\\(in srgb, var\\(${token}\\) (\\d+)%, #000\\)`).exec(css)
  if (!m) throw new Error(`no colour-mix of ${token} with black`)
  return Number(m[1]) / 100
}

const COMBOS: Combo[] = SHELL_IDS.flatMap((shell) => (['dark', 'light'] as const).map((theme) => ({ shell, theme })))
const TEXT = 4.5

describe('the colour formulas of the controls', () => {
  it('deepen the red keys the same way in every component', () => {
    expect(mixShare(buttonCss, '--catch')).toBe(mixShare(chipCss, '--catch'))
    expect(mixShare(buttonCss, '--catch')).toBe(mixShare(badgeCss, '--catch'))
    expect(mixShare(buttonCss, '--danger')).toBe(mixShare(chipCss, '--danger'))
    expect(mixShare(buttonCss, '--danger')).toBe(mixShare(badgeCss, '--danger'))
  })
})

describe.each(COMBOS)('controls on the $shell shell with the $theme screen', (combo) => {
  const v = resolver(combo)
  const c = (name: string): Rgba => parseColour(v(name))
  const bg = c('--bg')
  const raised = c('--bg-raised')
  const panel = over(c('--panel'), bg)
  const surfaces: Array<[string, Rgba]> = [
    ['screen', bg],
    ['panel', panel],
    ['dialog', raised]
  ]

  it('keeps white on the filled red keys (catch, danger) readable', () => {
    const white = c('--text-on-catch')
    expect(contrast(white, shade(c('--catch'), mixShare(buttonCss, '--catch')))).toBeGreaterThanOrEqual(TEXT)
    expect(contrast(white, shade(c('--danger'), mixShare(buttonCss, '--danger')))).toBeGreaterThanOrEqual(TEXT)
  })

  it('keeps the primary key and the neon badge readable', () => {
    expect(contrast(c('--on-neon'), c('--neon-fill'))).toBeGreaterThanOrEqual(TEXT)
    expect(contrast(c('--text-on-gold'), c('--gold'))).toBeGreaterThanOrEqual(TEXT)
  })

  it('keeps soft chips readable on every surface they sit on', () => {
    const tones: Array<[string, string]> = [
      ['--neon-ink', '--accent-soft'],
      ['--gold-text', '--gold-soft'],
      ['--catch-text', '--catch-soft'],
      ['--success-text', '--success-soft'],
      ['--warning-text', '--warning-soft'],
      ['--danger-text', '--danger-soft'],
      ['--text-2', '--surface-3']
    ]
    for (const [ink, tint] of tones) {
      for (const [where, surface] of surfaces) expect(contrast(c(ink), over(c(tint), surface)), `${ink} on ${tint} over the ${where}`).toBeGreaterThanOrEqual(TEXT)
    }
  })

  it('keeps labels, hints, placeholders and errors readable in fields and dialogs', () => {
    const well = (surface: Rgba): Rgba => over(c('--surface-inset'), surface)
    for (const [where, surface] of surfaces) {
      for (const ink of ['--ink', '--ink-2', '--dim', '--neon-ink', '--danger-text']) {
        expect(contrast(c(ink), surface), `${ink} on the ${where}`).toBeGreaterThanOrEqual(TEXT)
        // Inside a field's well (the typed text, the placeholder).
        if (ink !== '--danger-text') expect(contrast(c(ink), well(surface)), `${ink} in a field on the ${where}`).toBeGreaterThanOrEqual(TEXT)
      }
    }
  })

  it('keeps the selected row of a list, a menu or a segmented control readable', () => {
    for (const [where, surface] of surfaces) {
      expect(contrast(c('--neon-ink'), over(c('--accent-soft'), surface)), `selected on the ${where}`).toBeGreaterThanOrEqual(TEXT)
      expect(contrast(c('--ink'), over(c('--surface-hover'), surface)), `highlighted on the ${where}`).toBeGreaterThanOrEqual(TEXT)
    }
  })

  it('draws the focus ring and a focused field edge strong enough to see', () => {
    for (const [where, surface] of surfaces) expect(contrast(c('--focus-ring'), surface), where).toBeGreaterThanOrEqual(3)
  })
})
