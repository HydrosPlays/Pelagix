import fs from 'node:fs'
import path from 'node:path'
import { describe, expect, it } from 'vitest'

// The built terms files, as the app reads them. Run `npm run data:build` (or `node tools/build-data/terms.ts`) after changing VERSION_NAMES.
const termsDir = path.resolve(import.meta.dirname, '../../src/renderer/public/data/terms')
const read = (language: string): { games: Record<string, string>; gameShort: Record<string, string>; gameGroups: Record<string, string> } =>
  JSON.parse(fs.readFileSync(path.join(termsDir, `${language}.json`), 'utf8'))

describe('version names without the word for "version"', () => {
  it('agree with "Pokémon" in Spanish, both kinds', () => {
    for (const language of ['es', 'es-419']) {
      const terms = read(language)
      expect(terms.games.red, language).toBe('Pokémon Rojo')
      expect(terms.games.yellow, language).toBe('Pokémon Amarillo')
      expect(terms.games.black2, language).toBe('Pokémon Negro 2')
      expect(terms.gameGroups.bw, language).toBe('Negro & Blanco')
      expect(terms.games.firered, language).toBe('Pokémon Rojo Fuego')
    }
  })

  it('agree with "Pokémon" in Italian and French', () => {
    expect(read('it').games.yellow).toBe('Pokémon Giallo')
    expect(read('it').gameGroups.rgb).toBe('Rosso, Verde & Blu')
    expect(read('fr').games.blue).toBe('Pokémon Bleu')
    expect(read('fr').gameShort.white2).toBe('Blanc 2')
  })

  it('drop "Goldene" and "Silberne" in German, which then reads as in English for Gold and HeartGold', () => {
    const terms = read('de')
    expect(terms.games.silver).toBe('Pokémon Silber')
    expect(terms.games.gold).toBeUndefined()
    expect(terms.games.heartgold).toBeUndefined()
    expect(terms.gameGroups.gs).toBe('Gold & Silber')
  })

  it('leaves no feminine version name in any language', () => {
    const feminine = /\b(Roja|Amarilla|Negra|Blanca|Rossa|Gialla|Nera|Bianca|Bleue|Noire|Blanche|Goldene|Silberne)\b/
    for (const language of ['es', 'es-419', 'it', 'fr', 'de']) {
      const terms = read(language)
      for (const table of [terms.games, terms.gameShort, terms.gameGroups]) {
        for (const [id, name] of Object.entries(table)) expect(name, `${language} ${id}`).not.toMatch(feminine)
      }
    }
  })
})
