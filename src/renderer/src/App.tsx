import { Fragment, useEffect, useState, type ReactNode } from 'react'
import { Router } from 'wouter'
import { ErrorBoundary, Toaster } from '@renderer/components/ui'
import { UpdateNotice } from '@renderer/features/updates/UpdateNotice'
import UpdateWatcher from '@renderer/features/updates/UpdateWatcher'
import UpdateWindows from '@renderer/features/updates/UpdateWindows'
import { rich, useLanguage, useT } from '@renderer/i18n'
import { initMotion } from '@renderer/lib/anim'
import { useDexStore } from '@renderer/lib/data'
import { isElectron } from '@renderer/lib/env'
import { errorMessage } from '@renderer/lib/format'
import { AppShell } from '@renderer/shell/AppShell'
import { BootError, BootScreen, type BootStep } from '@renderer/shell/BootScreen'
import { applyLanguage } from '@renderer/shell/language'
import { LanguagePrompt } from '@renderer/shell/LanguagePrompt'
import { useHashLocation } from '@renderer/shell/router'
import { dismissBoot } from '@renderer/shell/boot'
import { applyShell, applyTheme } from '@renderer/shell/theme'
import { WindowControls } from '@renderer/shell/WindowControls'
import { useSaveStore } from '@renderer/store/save'
import { toast, useUiStore } from '@renderer/store/ui'

function startLoading(): void {
  void useSaveStore.getState().hydrate()
  void useDexStore
    .getState()
    .ensure()
    .catch(() => {
      // Reported through the store's `error`.
    })
}

let loadReportShown = false

const stepState = (status: 'idle' | 'loading' | 'ready' | 'error'): BootStep['state'] => (status === 'ready' ? 'done' : status === 'error' ? 'error' : status === 'loading' ? 'active' : 'pending')

/**
 * The shell has crashed, and whatever it had open went with it. The flags that say "the entry
 * editor is open" and "the palette is open" must not outlive it: an update window would wait
 * for them for ever, and "Restart and update" would refuse because of a draft that is gone.
 */
function forgetWhatWasOpen(): void {
  const ui = useUiStore.getState()
  ui.closeEditor()
  ui.setCommandPalette(false)
}

/**
 * Boot sequence: load the save and the Pokédex index side by side, apply the theme and the
 * language, then mount the shell. Until both are ready the branded loading screen shows; a failure gets a full-window
 * explanation with a retry.
 *
 * The toasts and, in the desktop app, the update watcher with its windows are mounted here and
 * not by the shell: a version whose shell cannot start, or has crashed, must still be able to
 * offer the version that fixes it.
 *
 * Everything that shows text is keyed on the active language, so a language switch mounts it
 * afresh and no memo or state keeps text of the language before. A save without a language gets
 * the pop-up that asks for one, once; nothing else opens by itself until it is answered.
 */
export default function App() {
  const saveStatus = useSaveStore((s) => s.status)
  const saveError = useSaveStore((s) => s.lastError)
  const theme = useSaveStore((s) => s.save.settings.theme)
  const shell = useSaveStore((s) => s.save.settings.shell)
  const language = useSaveStore((s) => s.save.settings.language)
  const t = useT()
  const shown = useLanguage()
  const dexStatus = useDexStore((s) => s.status)
  const dexError = useDexStore((s) => s.error)
  const [retrying, setRetrying] = useState(false)

  useEffect(() => initMotion(), [])
  useEffect(startLoading, [])

  useEffect(() => {
    if (saveStatus === 'ready') applyTheme(theme)
  }, [saveStatus, theme])

  useEffect(() => {
    if (saveStatus === 'ready') applyShell(shell)
  }, [saveStatus, shell])

  useEffect(() => {
    if (saveStatus === 'ready' && language !== undefined) void applyLanguage(language)
  }, [saveStatus, language])

  // Tell the user once when their save had to be repaired on the way in.
  useEffect(() => {
    if (saveStatus !== 'ready' || loadReportShown) return
    loadReportShown = true
    const report = useSaveStore.getState().loadReport
    if (!report || report.warnings.length === 0) return
    toast({
      kind: report.dropped > 0 || report.newer ? 'error' : 'info',
      title: report.newer ? t('shell.loadReport.newer') : t('shell.loadReport.repaired'),
      body: report.warnings.slice(0, 2).join(' ')
    })
  }, [saveStatus])

  const retry = (): void => {
    setRetrying(true)
    startLoading()
    // Both stores flip to "loading" synchronously, which swaps this screen for the loader.
    setTimeout(() => setRetrying(false), 300)
  }

  const failed = dexStatus === 'error' || saveStatus === 'error'
  const loading = !failed && (saveStatus !== 'ready' || dexStatus !== 'ready')
  // The screens without a navigation rail show the update marker themselves. Desktop app only:
  // a browser has nothing to check or install.
  const updateNotice = isElectron ? <UpdateNotice /> : undefined
  const askLanguage = !loading && !failed && language === undefined

  // index.html's boot screen stays up while loading; then it fades out over the frame, or makes way for the error.
  useEffect(() => {
    if (!loading) dismissBoot()
  }, [loading])

  let screen: ReactNode
  if (dexStatus === 'error') {
    screen = (
      <BootError
        title={t('shell.boot.dataMissing.title')}
        hint={rich('shell.boot.dataMissing.hint', { code: (children) => <code>{children}</code> })}
        detail={errorMessage(dexError, t('shell.boot.dataMissing.detail'))}
        onRetry={retry}
        retrying={retrying}
        notice={updateNotice}
      />
    )
  } else if (saveStatus === 'error') {
    screen = (
      <BootError
        title={t('shell.boot.saveFailed.title')}
        hint={t('shell.boot.saveFailed.hint')}
        detail={saveError ?? undefined}
        onRetry={retry}
        retrying={retrying}
        notice={updateNotice}
      />
    )
  } else if (loading) {
    screen = (
      <BootScreen
        steps={[
          { id: 'save', label: t('shell.boot.step.save'), state: stepState(saveStatus) },
          { id: 'dex', label: t('shell.boot.step.dex'), state: stepState(dexStatus) }
        ]}
      />
    )
  } else {
    screen = (
      <ErrorBoundary title={t('shell.appError')} extra={updateNotice} onError={forgetWhatWasOpen}>
        <Router hook={useHashLocation}>
          <AppShell />
        </Router>
      </ErrorBoundary>
    )
  }

  return (
    <>
      <Fragment key={shown}>{screen}</Fragment>
      {/* Outside the keyed part: it stays up, and keeps its highlight, while the language under it changes. */}
      <ErrorBoundary fallback={() => null}>
        <LanguagePrompt open={askLanguage} />
      </ErrorBoundary>
      {isElectron && (
        <ErrorBoundary fallback={() => null}>
          {/* Nothing comes up over the loading screen or before the language is chosen; after that, with or without a shell, it may. */}
          <UpdateWatcher hold={loading || askLanguage} />
        </ErrorBoundary>
      )}
      {isElectron && (
        <ErrorBoundary key={`windows-${shown}`} fallback={() => null}>
          <UpdateWindows />
        </ErrorBoundary>
      )}
      <ErrorBoundary fallback={() => null}>
        <Toaster />
      </ErrorBoundary>
      {/* The window's own buttons: on every screen, also when the shell could not start. */}
      <ErrorBoundary fallback={() => null}>
        <WindowControls />
      </ErrorBoundary>
    </>
  )
}
