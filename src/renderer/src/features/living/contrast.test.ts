/**
 * The colour pairs the Living Dex and the HOME Dex add on top of the palette's own (which
 * styles/smartdex.test.ts covers), in all ten shell × screen combinations: the lit box in the
 * shiny box picker, the HOME state in the side panel, the gender and Gigantamax marks on tiles.
 * Reads smartdex.css and tokens.css and resolves the custom properties as the cascade does.
 */

import { describe, expect, it } from 'vitest'
import { SHELL_IDS, type ShellId, type ThemeId } from '@shared/save-types'
import smartdex from '@renderer/styles/smartdex.css?raw'
import tokens from '@renderer/styles/tokens.css?raw'

type Rgb = [number, number, number, number]
const THEMES: readonly ThemeId[] = ['dark', 'light']

interface Block {
  attrs: Record<string, string>
  order: number
  decls: Map<string, string>
}

function blocks(css: string, start: number): Block[] {
  const out: Block[] = []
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

const ALL = [...blocks(smartdex, 0), ...blocks(tokens, 10_000)]

function palette(shell: ShellId, theme: ThemeId): (name: string) => Rgb {
  const vars = new Map<string, string>()
  const applied = ALL.filter((b) => Object.entries(b.attrs).every(([k, v]) => (k === 'shell' ? shell : theme) === v)).sort((a, b) => Object.keys(a.attrs).length - Object.keys(b.attrs).length || a.order - b.order)
  for (const block of applied) for (const [k, v] of block.decls) vars.set(k, v)
  const text = (name: string, depth = 0): string => {
    const value = vars.get(name)
    if (value === undefined || depth > 8) throw new Error(`${name} does not resolve for ${shell}/${theme}`)
    return value.replace(/var\((--[\w-]+)\)/g, (_m, inner: string) => text(inner, depth + 1))
  }
  return (name) => colour(text(name))
}

function colour(text: string): Rgb {
  const hex = /^#([0-9a-f]{6})$/i.exec(text.trim())
  if (hex) {
    const n = parseInt(hex[1]!, 16)
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1]
  }
  const rgba = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)\s*(?:,\s*([\d.]+)\s*)?\)$/.exec(text.trim())
  if (rgba) return [Number(rgba[1]), Number(rgba[2]), Number(rgba[3]), rgba[4] === undefined ? 1 : Number(rgba[4])]
  throw new Error(`not a plain colour: ${text}`)
}

const over = (top: Rgb, under: Rgb): Rgb => [0, 1, 2].map((i) => top[i]! * top[3] + under[i]! * (1 - top[3])).concat(1) as Rgb

function contrast(a: Rgb, b: Rgb): number {
  const lum = ([r, g, bl]: Rgb): number => {
    const lin = (c: number): number => (c / 255 <= 0.04045 ? c / 255 / 12.92 : ((c / 255 + 0.055) / 1.055) ** 2.4)
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(bl)
  }
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p) as [number, number]
  return (x + 0.05) / (y + 0.05)
}

describe('Living Dex and HOME Dex colour pairs', () => {
  for (const theme of THEMES) {
    for (const shell of SHELL_IDS) {
      const get = palette(shell, theme)
      const bg = get('--bg')
      const panel = over(get('--panel'), bg)

      it(`${shell}/${theme}: the lit box of the shiny box picker`, () => {
        expect(contrast(get('--text-on-gold'), get('--shiny'))).toBeGreaterThanOrEqual(4.5)
      })

      it(`${shell}/${theme}: "In Pokémon HOME" in the side panel`, () => {
        expect(contrast(get('--success-text'), bg)).toBeGreaterThanOrEqual(4.5)
      })

      it(`${shell}/${theme}: gender and Gigantamax marks on tiles`, () => {
        for (const name of ['--male', '--female', '--catch-text']) {
          expect(contrast(get(name), panel), name).toBeGreaterThanOrEqual(3)
          expect(contrast(get(name), bg), name).toBeGreaterThanOrEqual(3)
        }
      })

      it(`${shell}/${theme}: the HOME edge and the shiny marks stand out from the screen`, () => {
        expect(contrast(get('--success-text'), bg)).toBeGreaterThanOrEqual(3)
        expect(contrast(get('--success-text'), panel)).toBeGreaterThanOrEqual(3)
        expect(contrast(get('--shiny'), panel)).toBeGreaterThanOrEqual(3)
      })
    }
  }
})
