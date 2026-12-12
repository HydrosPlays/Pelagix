/**
 * The colour pairs the Pokédex, the Pokémon page and the command palette draw text with, in all ten
 * combinations (five shells × Holo / Light). Reads the palette (smartdex.css) and the older token
 * names mapped onto it (tokens.css) as they are, resolves the custom properties for each combination
 * the way the cascade does, and paints the translucent layers over the screen as the pages do.
 * The pairs the palette itself is built from are checked by styles/smartdex.test.ts.
 */

import { describe, expect, it } from 'vitest'
import { SHELL_IDS, type ShellId, type ThemeId } from '@shared/save-types'
import smartdex from '@renderer/styles/smartdex.css?raw'
import tokens from '@renderer/styles/tokens.css?raw'

type Rgba = [number, number, number, number]

/** `selector { --name: value }` blocks of `:root` with data-shell / data-theme attributes. */
function blocks(css: string, start: number): Array<{ attrs: Record<string, string>; order: number; decls: Map<string, string> }> {
  const out: Array<{ attrs: Record<string, string>; order: number; decls: Map<string, string> }> = []
  let order = start
  for (const match of css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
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

const BLOCKS = [...blocks(smartdex, 0), ...blocks(tokens, 10_000)]

function palette(shell: ShellId, theme: ThemeId): (name: string) => Rgba {
  const vars = new Map<string, string>()
  BLOCKS.filter((b) => Object.entries(b.attrs).every(([k, v]) => (k === 'shell' ? shell : theme) === v))
    .sort((a, b) => Object.keys(a.attrs).length - Object.keys(b.attrs).length || a.order - b.order)
    .forEach((b) => b.decls.forEach((v, k) => vars.set(k, v)))
  const text = (name: string, depth = 0): string => {
    const value = vars.get(name)
    if (value === undefined || depth > 8) throw new Error(`${name} is not defined for ${shell}/${theme}`)
    return value.replace(/var\((--[\w-]+)\)/g, (_m, inner: string) => text(inner, depth + 1))
  }
  return (name) => colour(text(name))
}

function colour(text: string): Rgba {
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
const over = (top: Rgba, under: Rgba): Rgba => [0, 1, 2].map((i) => top[i]! * top[3] + under[i]! * (1 - top[3])).concat(1) as Rgba
/** `color-mix(in srgb, <c> <p>%, transparent)`: the colour at that opacity. */
const tint = (c: Rgba, p: number): Rgba => [c[0], c[1], c[2], c[3] * p]

function luminance([r, g, b]: Rgba): number {
  const lin = (c: number): number => ((c /= 255) <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

function contrast(a: Rgba, b: Rgba): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number]
  return (hi + 0.05) / (lo + 0.05)
}

const TEXT = 4.5
const COMBOS = SHELL_IDS.flatMap((shell) => (['dark', 'light'] as const).map((theme) => ({ shell, theme })))

describe.each(COMBOS)('the $shell shell with the $theme screen', ({ shell, theme }) => {
  const c = palette(shell, theme)
  const bg = c('--bg')
  const raised = c('--bg-raised')
  // A tile, a key, a panel: the panel film over the screen.
  const key = over(c('--panel'), bg)
  const expect4 = (text: string, surface: Rgba, label: string): void => {
    expect(contrast(c(text), surface), `${text} on ${label}`).toBeGreaterThanOrEqual(TEXT)
  }

  it('keeps the Pokédex tiles and filter keys readable', () => {
    // The caught mark and a fully caught forms count: neon ink on a 14 % neon plate, on a tile.
    expect4('--neon-ink', over(tint(c('--neon'), 0.14), key), 'the caught plate')
    // A forms count still open: second ink on the stronger panel film.
    expect4('--ink-2', over(c('--panel-strong'), key), 'the forms plate')
    // An active filter key and the chosen options in a filter panel.
    expect4('--ink', over(c('--accent-soft'), bg), 'an active key')
    expect4('--ink', over(c('--accent-soft'), raised), 'a chosen option')
    expect4('--neon-ink', over(c('--accent-soft'), raised), 'a chosen status icon')
    // Panel headings, counts and labels on the raised surface of a filter panel.
    for (const name of ['--ink', '--ink-2', '--dim', '--neon-ink']) expect4(name, raised, 'a filter panel')
  })

  it('keeps the Pokémon page readable', () => {
    // A lit render switch: neon (or shiny) ink on its tinted key.
    expect4('--neon-ink', over(c('--accent-soft'), bg), 'a lit switch')
    expect4('--shiny-ink', over(c('--gold-soft'), bg), 'the lit shiny switch')
    // A selected form, evolution stage or sweet.
    expect4('--ink', over(c('--accent-soft'), bg), 'a selected key')
    // A source row under the pointer, inside the picked game's panel.
    for (const name of ['--ink', '--ink-2', '--dim', '--neon-ink']) expect4(name, over(c('--accent-softer'), key), 'a hovered source row')
    // A section icon and an event section icon.
    expect4('--neon-ink', over(c('--accent-soft'), key), 'a section icon')
    expect4('--shiny-ink', over(c('--gold-soft'), key), 'an event icon')
    // The registered stamp over the projector.
    expect4('--neon-ink', over(tint(raised, 0.9), bg), 'the stamp')
  })

  it('keeps the command palette readable', () => {
    // The highlighted row: the soft accent at its strongest, over the raised panel.
    const active = over(c('--accent-soft'), raised)
    for (const name of ['--ink', '--dim', '--neon-ink']) expect4(name, active, 'the highlighted row')
    // Icon keys and their gold version.
    expect4('--ink-2', over(c('--panel-strong'), raised), 'an icon key')
    expect4('--shiny-ink', over(c('--gold-soft'), raised), 'the shiny icon key')
  })
})
