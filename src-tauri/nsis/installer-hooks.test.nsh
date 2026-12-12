; Release tests only (tauri.test.conf.json): the hooks of installer-hooks.nsh, pointed at a fake
; Electron install and at scratch folders under %TEMP%\pelagix-test instead of the real ones.
; The test creates the fake uninstall entry and folders before it installs, and removes them after.
!define PELAGIX_ELECTRON_GUID "pelagix-release-test-electron"
!define PELAGIX_ELECTRON_DATA "$TEMP\pelagix-test\electron-data"
!define PELAGIX_ELECTRON_UPDATER_CACHE "$TEMP\pelagix-test\pelagix-updater"
!include "${TAURIDIR}\nsis\installer-hooks.nsh"
