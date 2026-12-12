import { describe, expect, it } from 'vitest'
import { spriteSizeFor } from '@renderer/lib/sprites'
import { TILE_METRICS, tileHeight } from './DexTile'

describe('Pokédex tile metrics', () => {
  it('draw renders at a size the next thumbnail up covers, at the usual display scales', () => {
    // Large tiles: the 160 px thumbnail at 125 % and 150 %, not the 256 px one.
    expect(spriteSizeFor(TILE_METRICS.comfortable.sprite, 1.25)).toBe(160)
    expect(spriteSizeFor(TILE_METRICS.comfortable.sprite, 1.5)).toBe(160)
    expect(spriteSizeFor(TILE_METRICS.comfortable.sprite, 1)).toBe(128)
    // Small tiles: the smallest thumbnail.
    expect(spriteSizeFor(TILE_METRICS.compact.sprite, 1.5)).toBe(96)
    // Never blurry: the thumbnail is at least as many device pixels as the render is drawn.
    for (const dpr of [1, 1.25, 1.5, 1.75, 2]) {
      for (const metrics of Object.values(TILE_METRICS)) {
        const size = spriteSizeFor(metrics.sprite, dpr)
        if (size !== 'full') expect(size).toBeGreaterThanOrEqual(Math.ceil(metrics.sprite * dpr))
      }
    }
  })

  it('leave room for the render inside every tile', () => {
    for (const density of ['comfortable', 'compact'] as const) {
      for (const display of ['species', 'forms'] as const) {
        // Head, title and foot rows plus padding take about 90 px of a large tile and 70 px of a small one.
        expect(tileHeight(density, display) - TILE_METRICS[density].sprite).toBeGreaterThanOrEqual(density === 'compact' ? 70 : 100)
      }
    }
  })
})
