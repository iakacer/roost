; Hooks for Roost's NSIS installer (tauri.windows.conf.json: bundle.windows.nsis.installerHooks).

; A newer Roost's installer runs the installed uninstaller in place, with _?= ($EXEDIR is then the
; install folder); uninstalling from Windows Settings runs a copy from the temp folder instead.
; In place means an upgrade: keep the Start menu and desktop shortcuts, their pins and the app id,
; as the installer's own /UPDATE does.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $EXEDIR == $INSTDIR
    StrCpy $UpdateMode 1
  ${EndIf}
!macroend
