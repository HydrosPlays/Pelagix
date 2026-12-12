import { useEffect, type MouseEvent } from 'react'
import { useLocation } from 'wouter'
import { Icon, Kbd, Tooltip, cx } from '@renderer/components/ui'
import { frameApi } from '@renderer/bridge/frame'
import { AssistantBubble } from '@renderer/features/assistant/AssistantBubble'
import { useAssistantLine } from '@renderer/features/assistant/useAssistant'
import { useT } from '@renderer/i18n'
import { speciesName } from '@renderer/i18n/terms'
import { useDex } from '@renderer/lib/data'
import { dexNo } from '@renderer/lib/format'
import { useSaveStore, useSettings } from '@renderer/store/save'
import { useUiStore } from '@renderer/store/ui'
import { Orb } from './Orb'
import { matchRoute, type RouteDef } from './routes'

/** Read by index.html's boot screen. */
const TAGLINE_STORAGE_KEY = 'pelagix.tagline'

const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform)

/** Title of the current page; a species route shows the Pokémon's number and name. */
function usePageTitle(route: RouteDef | null, path: string): string {
  const t = useT()
  const dex = useDex()
  if (!route) return t('shell.route.notFound')
  if (route.id !== 'species') return route.title
  const id = Number(path.split('/')[2])
  const species = Number.isInteger(id) ? dex.species(id) : undefined
  return species ? `${dexNo(species.id)}  ${speciesName(species)}` : route.title
}

/** Anything the user can operate: a right click there is theirs, not the window's. */
const INTERACTIVE = 'a, button, input, select, textarea, label, [role="button"], [tabindex]:not([tabindex="-1"])'

/** Right click on the bare title bar: the window's system menu, as on a native title bar. */
function onTitleBarContextMenu(event: MouseEvent<HTMLElement>): void {
  const api = frameApi()
  if (!api || (event.target instanceof Element && event.target.closest(INTERACTIVE))) return
  event.preventDefault()
  void api.systemMenu().catch(() => {})
}

/**
 * The top of the Smart Dex frame: the orb, the wordmark, the assistant's bubble, then search and
 * the shiny switch. The bar drags the window and a double click maximises it (Tauri's drag region;
 * its buttons and links opt out by themselves). The window buttons are drawn by WindowControls.
 */
export function TopBar() {
  const t = useT()
  const [path] = useLocation()
  const route = matchRoute(path)
  const title = usePageTitle(route, path)
  const dex = useDex()
  const settings = useSettings()
  const saveError = useSaveStore((s) => s.lastError)
  const shinyView = useUiStore((s) => s.dexView.shinyView)
  const setDexView = useUiStore((s) => s.setDexView)
  const openPalette = useUiStore((s) => s.setCommandPalette)
  const line = useAssistantLine(route?.id ?? null, path)

  useEffect(() => {
    document.title = route?.id === 'home' ? 'Pelagix' : `${title.replace(/\s+/g, ' ')} · Pelagix`
  }, [route, title])

  // The boot screen of the next start shows the wordmark's line in this language (index.html).
  const tagline = t('shell.nav.tagline')
  useEffect(() => {
    try {
      localStorage.setItem(TAGLINE_STORAGE_KEY, tagline)
    } catch {
      // Only a convenience for the next start.
    }
  }, [tagline])

  return (
    <header className="frame-top" data-tauri-drag-region="deep" onContextMenu={onTitleBarContextMenu}>
      <Orb pulseKey={settings.assistant ? (line?.id ?? path) : path} />
      <div className="frame-brand">
        <span className="frame-brand__mark">PELAGIX</span>
        <span className="frame-brand__tag">{t('shell.nav.tagline')}</span>
      </div>
      {settings.assistant && <AssistantBubble line={line} />}
      <div className="frame-top__grow" />

      <div className="frame-top__tools">
        {dex.isFixture && (
          <Tooltip content={t('shell.topbar.fixtureHint')} placement="bottom">
            <span className="frame-flag frame-flag--warning" tabIndex={0}>
              <Icon name="warning" size={14} />
              {t('shell.topbar.fixture')}
            </span>
          </Tooltip>
        )}
        {saveError !== null && (
          <Tooltip content={saveError} placement="bottom">
            <span className="frame-flag frame-flag--danger" role="status" tabIndex={0}>
              <Icon name="warning" size={14} />
              {t('shell.topbar.notSaved')}
            </span>
          </Tooltip>
        )}
        <button type="button" className="frame-search" aria-keyshortcuts="Control+K" onClick={() => openPalette(true)}>
          <Icon name="search" size={16} />
          <span className="frame-search__label">{t('shell.topbar.search')}</span>
          <Kbd keys={[isMac ? '⌘' : 'Ctrl', 'K']} className="frame-search__keys" />
        </button>
        <Tooltip content={shinyView ? t('shell.topbar.shiny.showing') : t('shell.topbar.shiny.show')} placement="bottom">
          <button
            type="button"
            className={cx('frame-knob', shinyView && 'is-on')}
            aria-pressed={shinyView}
            aria-label={shinyView ? t('shell.topbar.shiny.on') : t('shell.topbar.shiny.off')}
            onClick={() => setDexView({ shinyView: !shinyView })}
          >
            <Icon name="sparkle" size={18} />
          </button>
        </Tooltip>
      </div>
    </header>
  )
}
