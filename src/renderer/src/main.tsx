// First: puts the Tauri bridge in place as window.api before any other module looks for it.
import './bridge/install'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
// The three typefaces of the Smart Dex frame, bundled (OFL): no font is fetched from the network.
import '@fontsource-variable/saira'
import '@fontsource/michroma'
import '@fontsource/share-tech-mono'
import './styles/smartdex.css'
import './styles/tokens.css'
import './styles/hud.css'
import './styles/base.css'
import App from './App'
import { isElectron } from './lib/env'
import { applyLanguage, storedLanguage } from './shell/language'
import { storedShell, storedTheme } from './shell/theme'

// Before first paint: where we run, and the theme, shell and language used last time (the save
// confirms them once loaded). index.html's own script has already set the theme and shell for
// the boot screen; this repeats it for pages opened without it (tests, the component kit).
const html = document.documentElement
html.classList.toggle('is-electron', isElectron)
html.dataset.theme = storedTheme()
html.dataset.shell = storedShell()
const language = storedLanguage()
if (language) void applyLanguage(language)

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>
)
