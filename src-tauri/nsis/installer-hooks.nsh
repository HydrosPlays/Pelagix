; Installer hooks of Pelagix (tauri.conf.json > bundle > windows > nsis > installerHooks).
;
; NSIS_HOOK_PREINSTALL moves a user from the Electron build of Pelagix (0.x) to this one:
;   1. finds the Electron install by the per-user uninstall key electron-builder wrote for it,
;   2. closes that copy if it is running,
;   3. runs its own uninstaller silently, so that it leaves Apps & features, the Start menu and
;      the desktop,
;   4. removes electron-updater's download cache (%LOCALAPPDATA%\pelagix-updater).
; It keeps the user's data in %APPDATA%\Pelagix, the folder this app reads its save from.
; electron-builder's uninstaller only deletes that folder when it is passed --delete-app-data or
; was built with deleteAppDataOnUninstall (Pelagix's electron-builder.yml has neither), and the
; --updated passed here rules out even the latter (app-builder-lib templates/nsis/uninstaller.nsh).
; As a guard on top, the save is copied first and put back should it be gone afterwards.
;
; NSIS_HOOK_POSTINSTALL stores the installer language after a silent install, so that the first
; self-update (a passive install) does not stop at the language selector, and opens the app after
; a silent install started with --force-run, as a 0.x copy's updater starts it.
;
; A 0.x copy runs this setup from inside %LOCALAPPDATA%\pelagix-updater, so the pre-install hook
; cannot remove the setup itself; the app removes what is left of that folder after its first
; start (src-tauri/src/updates/installer.rs, remove_electron_updater_cache).
;
; NSIS_HOOK_POSTUNINSTALL removes the save reader the portable exe unpacks into
; %LOCALAPPDATA%\<productName>\save-reader, the default install folder, so that uninstalling
; leaves no folder behind. A portable exe still in use unpacks it again when it needs it.
;
; The installer template includes this file near its top, so only what it has included before
; may be used outside the hook macros: MUI2, LogicLib, FileFunc, WordFunc, Win\RestartManager,
; StrFunc and the nsis_tauri_utils plugin. The macros themselves run inside `Section Install`.
;
; The test identity (tauri.test.conf.json, nsis\installer-hooks.test.nsh) defines the three values
; below first, pointing them at a fake Electron install and scratch folders.

; electron-builder names its uninstall key after the app's GUID: UUID v5 of the appId
; "com.pelagix.app" in its own namespace 50e065bc-3134-11e6-9bab-38c9862bdaf3
; (app-builder-lib out/targets/nsis/NsisTarget.js). src-tauri/src/release.rs recomputes it.
!ifndef PELAGIX_ELECTRON_GUID
  !define PELAGIX_ELECTRON_GUID "00399ba2-579d-5754-a9bc-eeb6d37e4983"
!endif
; Electron's userData folder: the save. Never removed.
!ifndef PELAGIX_ELECTRON_DATA
  !define PELAGIX_ELECTRON_DATA "$APPDATA\Pelagix"
!endif
; Where electron-updater kept the setup exe it downloaded.
!ifndef PELAGIX_ELECTRON_UPDATER_CACHE
  !define PELAGIX_ELECTRON_UPDATER_CACHE "$LOCALAPPDATA\pelagix-updater"
!endif

; UninstallString and InstallLocation, as app-builder-lib templates/nsis/multiUser.nsh writes them.
!define PELAGIX_ELECTRON_UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PELAGIX_ELECTRON_GUID}"
!define PELAGIX_ELECTRON_INSTKEY "Software\${PELAGIX_ELECTRON_GUID}"
; RmGetList's answer when processes use the file.
!define PELAGIX_ERROR_MORE_DATA 234

Var PelagixOldUninstaller
Var PelagixOldDir
Var PelagixRmSession
Var PelagixGuard

; Closes every process that runs the Electron copy's exe (its window and its helper processes),
; after asking unless the installer runs silently. Expects $PelagixOldDir.
Function PelagixCloseElectron
  !insertmacro RestartManager_StartSession $PelagixRmSession
  ${If} $PelagixRmSession == ""
    Return
  ${EndIf}
  ; Writes its result to $0.
  !insertmacro RestartManager_RegisterFile $PelagixRmSession "$PelagixOldDir\Pelagix.exe"
  ${If} $0 = 0
    System::Call 'RSTRTMGR::RmGetList(i $PelagixRmSession, *i .r1, *i .r2, p 0, *i .r3) i .r0'
    ${If} $0 = ${PELAGIX_ERROR_MORE_DATA}
      ${IfNot} ${Silent}
        nsis_tauri_utils::StrReplace "$(appRunningOkKill)" "{{product_name}}" "Pelagix"
        Pop $4
        MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "$4" IDOK pelagix_close_now
        nsis_tauri_utils::StrReplace "$(appRunning)" "{{product_name}}" "Pelagix"
        Pop $4
        !insertmacro RestartManager_EndSession $PelagixRmSession
        Abort "$4"
      ${EndIf}
      pelagix_close_now:
      ; Asks the windows to close first and ends what is left.
      System::Call 'RSTRTMGR::RmShutdown(i $PelagixRmSession, i ${RmForceShutdown}, p 0) i .r0'
      DetailPrint "Closed the earlier Pelagix that was running (Restart Manager: $0)."
    ${EndIf}
  ${EndIf}
  !insertmacro RestartManager_EndSession $PelagixRmSession
FunctionEnd

Function PelagixRemoveElectron
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5

  ReadRegStr $0 HKCU "${PELAGIX_ELECTRON_UNINSTKEY}" "UninstallString"
  ${If} $0 == ""
    Goto pelagix_remove_done
  ${EndIf}

  ; The uninstaller is the quoted path at the start: "C:\...\Uninstall Pelagix.exe" /currentuser
  StrCpy $PelagixOldUninstaller ""
  StrCpy $1 $0 1
  ${If} $1 == '"'
    StrCpy $2 1
    ${Do}
      StrCpy $1 $0 1 $2
      ${If} $1 == '"'
      ${OrIf} $1 == ""
        ${Break}
      ${EndIf}
      IntOp $2 $2 + 1
    ${Loop}
    IntOp $2 $2 - 1
    StrCpy $PelagixOldUninstaller $0 $2 1
  ${EndIf}
  ${If} $PelagixOldUninstaller == ""
  ${OrIfNot} ${FileExists} "$PelagixOldUninstaller"
    DetailPrint "An earlier Pelagix is registered, but its uninstaller is not there: $0"
    Goto pelagix_remove_done
  ${EndIf}

  ReadRegStr $PelagixOldDir HKCU "${PELAGIX_ELECTRON_INSTKEY}" "InstallLocation"
  ${If} $PelagixOldDir == ""
    ${GetParent} "$PelagixOldUninstaller" $PelagixOldDir
  ${EndIf}
  DetailPrint "Removing the earlier Pelagix in $PelagixOldDir (your save in ${PELAGIX_ELECTRON_DATA} stays)."

  Call PelagixCloseElectron

  ; The guard: a copy of the save and what goes with it, beside the installer's temporary files.
  InitPluginsDir
  StrCpy $PelagixGuard ""
  ${If} ${FileExists} "${PELAGIX_ELECTRON_DATA}\save.json"
    StrCpy $PelagixGuard "$PLUGINSDIR\pelagix-save-guard"
    CreateDirectory "$PelagixGuard"
    CopyFiles /SILENT "${PELAGIX_ELECTRON_DATA}\save.json" "$PelagixGuard"
    ${If} ${FileExists} "${PELAGIX_ELECTRON_DATA}\updates.json"
      CopyFiles /SILENT "${PELAGIX_ELECTRON_DATA}\updates.json" "$PelagixGuard"
    ${EndIf}
    ${If} ${FileExists} "${PELAGIX_ELECTRON_DATA}\window.json"
      CopyFiles /SILENT "${PELAGIX_ELECTRON_DATA}\window.json" "$PelagixGuard"
    ${EndIf}
    ${If} ${FileExists} "${PELAGIX_ELECTRON_DATA}\backups\*.json"
      CreateDirectory "$PelagixGuard\backups"
      CopyFiles /SILENT "${PELAGIX_ELECTRON_DATA}\backups\*.json" "$PelagixGuard\backups"
    ${EndIf}
  ${EndIf}

  ; Run from a copy, because it deletes its own folder, and with _?= so that it runs in place
  ; and is waited for instead of handing over to a temporary copy of itself.
  ; /S silent, /currentuser the per-user install, --updated: keep app data whatever the build
  ; says, and move the files out all at once or not at all. No --keep-shortcuts: the Start-menu
  ; and desktop shortcuts go with it. electron-builder's own updates call it the same way
  ; (app-builder-lib templates/nsis/include/installUtil.nsh, uninstallOldVersion).
  StrCpy $1 "$PLUGINSDIR\pelagix-electron-uninstall.exe"
  ClearErrors
  CopyFiles /SILENT "$PelagixOldUninstaller" "$1"
  ${If} ${Errors}
    StrCpy $1 "$PelagixOldUninstaller"
  ${EndIf}
  StrCpy $3 0
  ${Do}
    IntOp $3 $3 + 1
    ClearErrors
    ExecWait '"$1" /S /currentuser --updated _?=$PelagixOldDir' $2
    ${If} ${Errors}
      StrCpy $2 "not started"
    ${EndIf}
    ${If} $2 == "0"
    ${OrIf} $3 >= 3
      ${Break}
    ${EndIf}
    ; A file still in use: give the closed copy a moment more.
    Sleep 1500
  ${Loop}
  DetailPrint "The earlier Pelagix's uninstaller ended with: $2"
  ReadRegStr $0 HKCU "${PELAGIX_ELECTRON_UNINSTKEY}" "UninstallString"
  ${If} $0 != ""
    DetailPrint "The earlier Pelagix is still installed; remove it in Settings > Apps if you like."
  ${EndIf}

  ${If} $PelagixGuard != ""
  ${AndIfNot} ${FileExists} "${PELAGIX_ELECTRON_DATA}\save.json"
    DetailPrint "Putting your save back in ${PELAGIX_ELECTRON_DATA}."
    CreateDirectory "${PELAGIX_ELECTRON_DATA}"
    CopyFiles /SILENT "$PelagixGuard\*.*" "${PELAGIX_ELECTRON_DATA}"
  ${EndIf}

  pelagix_remove_done:
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; electron-updater's cache holds nothing this app uses, whether or not the Electron copy was found.
Function PelagixRemoveUpdaterCache
  ${If} ${FileExists} "${PELAGIX_ELECTRON_UPDATER_CACHE}\*.*"
    RMDir /r "${PELAGIX_ELECTRON_UPDATER_CACHE}"
    DetailPrint "Removed ${PELAGIX_ELECTRON_UPDATER_CACHE}."
  ${EndIf}
FunctionEnd

!macro NSIS_HOOK_PREINSTALL
  Call PelagixRemoveElectron
  Call PelagixRemoveUpdaterCache
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; MUI stores the chosen language when the progress page is left, which a silent install never
  ; shows. The self-updates run passive, and would then stop at the language selector.
  ${If} ${Silent}
    ReadRegStr $0 HKCU "${MANUPRODUCTKEY}" "Installer Language"
    ${If} $0 == ""
      WriteRegStr HKCU "${MANUPRODUCTKEY}" "Installer Language" "$LANGUAGE"
    ${EndIf}
  ${EndIf}

  ; A 0.x copy updates to this version through electron-updater, which starts this setup as
  ; `--updated /S --force-run` and has told the user that Pelagix will open again. Tauri's setup
  ; opens the app after a silent install only for /R (what Tauri's own updater passes), so
  ; --force-run does the same here, with the /ARGS the setup was given, as /R does. With both
  ; flags, Tauri's .onInstSuccess opens it and this does not, so it never opens twice.
  ${If} ${Silent}
    ${GetParameters} $1
    ClearErrors
    ${GetOptions} $1 "--force-run" $0
    ${IfNot} ${Errors}
      ClearErrors
      ${GetOptions} $1 "/R" $0
      ${If} ${Errors}
        ClearErrors
        ${GetOptions} $1 "/ARGS" $0
        ${If} ${Errors}
          StrCpy $0 ""
        ${EndIf}
        DetailPrint "Opening Pelagix again, as the earlier version's updater asked (--force-run)."
        nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "$0"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}\save-reader"
    RMDir "$LOCALAPPDATA\${PRODUCTNAME}"
  ${EndIf}
!macroend
