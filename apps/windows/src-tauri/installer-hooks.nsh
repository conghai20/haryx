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

; Puts the bundled haryx.exe ($INSTDIR\bin) on the user's PATH (HKCU\Environment) on install, and
; takes it off on uninstall, so any new terminal can run `haryx`. Per user, as the install is: no
; admin rights.
;
; PowerShell edits the value, not NSIS: NSIS strings stop at 1024 characters, and a longer PATH read
; into one would be written back truncated. The value is read unexpanded and written back as
; REG_EXPAND_SZ, so entries like %USERPROFILE%\bin survive. The folder reaches PowerShell through an
; environment variable rather than inside the command text, so a quote in the user name cannot break
; it. A failed edit leaves PATH as it was and the install goes on: the app runs its own copy anyway.

!macro HARYX_EDIT_PATH SCRIPT
  System::Call 'Kernel32::SetEnvironmentVariable(t "HARYX_BIN", t "$INSTDIR\bin")'
  Push $0 ; the installer's own $0 survives the hook
  nsExec::Exec `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment'); $$old = [string]$$k.GetValue('Path', '', 'DoNotExpandEnvironmentNames'); $$dir = $$env:HARYX_BIN; ${SCRIPT}"`
  Pop $0 ; exit code: a failed edit is not a failed install
  Pop $0
  ; Tell Explorer, so terminals opened from now on see the new PATH without signing out.
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Already there (an update, a reinstall): nothing to do.
  !insertmacro HARYX_EDIT_PATH "if (($$old -split ';') -notcontains $$dir) { $$new = (@($$old.TrimEnd(';'), $$dir) | Where-Object { $$_ }) -join ';'; $$k.SetValue('Path', $$new, 'ExpandString') }"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete /REBOOTOK "$INSTDIR\bin\haryx.exe.old"
  Delete /REBOOTOK "$INSTDIR\bin\haryxw.exe.old"
  ; An update runs the old uninstaller with /UPDATE before installing over it: keep the PATH entry.
  ${If} $UpdateMode <> 1
    !insertmacro HARYX_EDIT_PATH "$$new = (($$old -split ';') | Where-Object { $$_ -ne $$dir }) -join ';'; if ($$new -ne $$old) { if ($$new) { $$k.SetValue('Path', $$new, 'ExpandString') } else { $$k.DeleteValue('Path') } }"
  ${EndIf}
!macroend
