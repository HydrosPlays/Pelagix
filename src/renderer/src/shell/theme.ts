import { isShellId, type ShellId, type ThemeId } from '@shared/save-types'

/** Remembered per device so the right theme is painted before the save has loaded. */
export const THEME_STORAGE_KEY = 'pelagix.theme'
/** The same for the shell colour. index.html reads both keys before anything else runs. */
export const SHELL_STORAGE_KEY = 'pelagix.shell'

function remember(key: string, value: string): void {
  try {
    localStorage.setItem(key, value)
  } catch {
    // Only a convenience for the next start.
  }
}

function recall(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

/** Theme used on the last run, for the first paint. */
export function storedTheme(): ThemeId {
  return recall(THEME_STORAGE_KEY) === 'light' ? 'light' : 'dark'
}

/** Shell used on the last run, for the first paint; Heat when there is none. */
export function storedShell(): ShellId {
  const value = recall(SHELL_STORAGE_KEY)
  return isShellId(value) ? value : 'heat'
}

/**
 * Puts a theme on screen: `data-theme` on <html> (which every colour token keys on) and, in the
 * desktop app, the window background. The app calls this whenever `settings.theme` changes;
 * features only need `setSettings({ theme })`.
 */
export function applyTheme(theme: ThemeId): void {
  document.documentElement.dataset.theme = theme
  remember(THEME_STORAGE_KEY, theme)
  void window.api?.setTheme(theme).catch(() => {})
}

/** Puts a shell colour on screen: `data-shell` on <html>, which the frame and accent tokens key on. */
export function applyShell(shell: ShellId): void {
  document.documentElement.dataset.shell = shell
  remember(SHELL_STORAGE_KEY, shell)
}
