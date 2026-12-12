/**
 * The boot screen of index.html: the Smart Dex frame painted before any script ran. It stays over
 * the app while the save and the Pokédex load (the loading steps are written into it), then fades
 * out over the frame, which has the same outline underneath.
 */

import { motionOK } from '@renderer/lib/anim'

const FADE_MS = 260

/** The boot screen's element, while it is there. */
export function bootElement(): HTMLElement | null {
  return typeof document === 'undefined' ? null : document.getElementById('boot')
}

/** Where the loading steps go inside it; null once it has gone (or in a page without it). */
export function bootStatusSlot(): HTMLElement | null {
  return bootElement()?.querySelector<HTMLElement>('#boot-status') ?? null
}

/** Fades the boot screen out and removes it. Does nothing when it has gone already. */
export function dismissBoot(): void {
  const boot = bootElement()
  if (!boot || boot.classList.contains('is-leaving')) return
  boot.removeAttribute('aria-busy')
  if (!motionOK() || document.visibilityState === 'hidden') {
    boot.remove()
    return
  }
  boot.classList.add('is-leaving')
  // A timer, not transitionend: a window that is not painting never ends a transition.
  setTimeout(() => boot.remove(), FADE_MS + 40)
}
