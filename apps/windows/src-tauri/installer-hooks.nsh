; Installer hooks (tauri.conf.json > bundle.windows.nsis.installerHooks).
;
; The bundled haryx.exe / haryxw.exe are often running while HaryX updates: Claude Code's statusline
; bridge, a "Claude as this account" terminal, auto-switch. Windows refuses to overwrite a running
; .exe ("Can't write ...\bin\haryx.exe") but lets it be renamed, so move the old copies aside instead
; of killing anything; the running processes keep their renamed file until they exit. The leftovers
; are removed on the next install, or at reboot if still in use.

!macro HARYX_MOVE_ASIDE NAME
  Delete "$INSTDIR\bin\${NAME}.old"
  IfFileExists "$INSTDIR\bin\${NAME}.old" 0 +2
    Delete /REBOOTOK "$INSTDIR\bin\${NAME}.old"
  IfFileExists "$INSTDIR\bin\${NAME}" 0 +3
    Rename "$INSTDIR\bin\${NAME}" "$INSTDIR\bin\${NAME}.old"
    Delete /REBOOTOK "$INSTDIR\bin\${NAME}.old"
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro HARYX_MOVE_ASIDE "haryx.exe"
  !insertmacro HARYX_MOVE_ASIDE "haryxw.exe"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete /REBOOTOK "$INSTDIR\bin\haryx.exe.old"
  Delete /REBOOTOK "$INSTDIR\bin\haryxw.exe.old"
!macroend
