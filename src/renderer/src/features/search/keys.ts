/**
 * Key caps as the user's keyboard prints them. The Control key is "Strg" on a German keyboard and
 * "Ctrl" on the others Pelagix is translated for; a Mac shows ⌘. Every key cap of a shortcut that
 * uses it (the command palette's Ctrl K first) reads its name from here, so the caps agree with the
 * assistant's line in each language.
 */

import { t } from '@renderer/i18n/runtime'

const IS_MAC = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform)

/** The name on the Control key in the active language, or ⌘ on a Mac. */
export function modifierKey(mac: boolean = IS_MAC): string {
  return mac ? '⌘' : t('search.key.ctrl')
}

/** The keys that open the command palette from any page, one string per key cap. */
export function paletteKeys(mac: boolean = IS_MAC): string[] {
  return [modifierKey(mac), 'K']
}
