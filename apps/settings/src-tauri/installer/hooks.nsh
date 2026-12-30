; The dock (mac-flavor-windows.exe) is a bundled sidecar, not the Tauri main binary, so the
; installer stops and starts it itself.
!include "${__FILEDIR__}\taskbar.nsh"
!define MUELLE_INSTALLER_DIRECTORY "${__FILEDIR__}"
!include "${__FILEDIR__}\privacy-preferences.nsh"

; Quits the dock, gives the Windows taskbar back and waits for every
; mac-flavor-windows.exe (dock and watchdog) to exit, so its file can be replaced.
!macro MUELLE_STOP_DOCK
  ${If} ${FileExists} "$INSTDIR\mac-flavor-windows.exe"
    ExecWait '"$INSTDIR\mac-flavor-windows.exe" --quit'
  ${EndIf}
  StrCpy $MuelleDockStopped 0
  StrCpy $R8 0
  ${Do}
    nsis_tauri_utils::FindProcessCurrentUser "mac-flavor-windows.exe"
    Pop $R9
    ${If} $R9 <> 0
      StrCpy $MuelleDockStopped 1
      ${Break}
    ${EndIf}
    ${If} $R8 >= 50
      ; Still running after 5 s: force it, then verify it really stopped.
      nsis_tauri_utils::KillProcessCurrentUser "mac-flavor-windows.exe"
      Pop $R9
      Sleep 300
      nsis_tauri_utils::FindProcessCurrentUser "mac-flavor-windows.exe"
      Pop $R9
      ${If} $R9 <> 0
        StrCpy $MuelleDockStopped 1
      ${EndIf}
      ${Break}
    ${EndIf}
    Sleep 100
    IntOp $R8 $R8 + 1
  ${Loop}
  StrCpy $MuelleTaskbarRestored 0
  ${If} $MuelleDockStopped = 1
    !insertmacro MUELLE_RESTORE_TASKBAR
  ${EndIf}
  ${If} $MuelleDockStopped = 1
    !insertmacro MUELLE_FREE_HOOK
  ${EndIf}
  !insertmacro MUELLE_STOP_SETTINGS
!macroend

; Settings (mac-flavor-windows-settings.exe, the main binary) may still be running: the
; window an update was started from, or a background update the dock began.
; Only the dock, its helpers or Settings itself start it, and they are gone
; by now, so once stopped it stays stopped. Left to the template's Restart
; Manager check instead, a copy it could not end aborted the install with
; "Failed to kill Muelle" (issue #286).
!macro MUELLE_STOP_SETTINGS
  StrCpy $R8 0
  ${Do}
    nsis_tauri_utils::FindProcessCurrentUser "mac-flavor-windows-settings.exe"
    Pop $R9
    ${If} $R9 <> 0
    ${OrIf} $R8 >= 30
      ${Break}
    ${EndIf}
    nsis_tauri_utils::KillProcessCurrentUser "mac-flavor-windows-settings.exe"
    Pop $R9
    Sleep 100
    IntOp $R8 $R8 + 1
  ${Loop}
!macroend

; An earlier build may have left an animation DLL mapped until a program
; handles its next message. Only clean up that legacy file after shutdown.
; Current builds do not ship it or wait for other applications to release it.
!macro MUELLE_FREE_HOOK
  Push $9
  Delete "$INSTDIR\mac_flavor_windows_hook.*.old"
  ${If} ${FileExists} "$INSTDIR\mac_flavor_windows_hook.dll"
    System::Call 'kernel32::GetTickCount() i.r9'
    Rename "$INSTDIR\mac_flavor_windows_hook.dll" "$INSTDIR\mac_flavor_windows_hook.$9.old"
    Delete "$INSTDIR\mac_flavor_windows_hook.$9.old"
  ${EndIf}
  ClearErrors
  Pop $9
!macroend

!macro MAC_FLAVOR_CHECK_LEGACY_DOCK
  ; Both editions share the same taskbar restoration record. Never silently
  ; stop a separate installation or take ownership while it is still running.
  nsis_tauri_utils::FindProcessCurrentUser "muelle.exe"
  Pop $R9
  ${If} $R9 = 0
    SetErrorLevel 2
    ${IfNot} ${Silent}
      MessageBox MB_OK|MB_ICONEXCLAMATION "Please quit Muelle before continuing with MAC-Flavor Windows setup."
    ${EndIf}
    Abort "Muelle is running."
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro MAC_FLAVOR_CHECK_LEGACY_DOCK
  !insertmacro MUELLE_STOP_DOCK
  ${If} $MuelleDockStopped <> 1
    SetErrorLevel 2
    Abort "MAC-Flavor Windows is still running. Close the Dock and try again. No program files have been replaced."
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $MuellePrivacyOffline = 1
    Push "$APPDATA\Muelle"
    Call MuelleApplyPrivacyPreferences
    ${If} ${Errors}
      Abort "Could not save privacy preferences. MAC-Flavor Windows has not been started."
    ${EndIf}
  ${EndIf}
  ; Silent staging must not change the user's current logon preference or
  ; start the dock before the caller has verified the installed files.
  StrCpy $R1 0
  ${If} ${Silent}
    ClearErrors
    ${GetOptions} $CMDLINE "/NOLAUNCH" $R0
    ${IfNot} ${Errors}
      StrCpy $R1 1
    ${EndIf}
    ClearErrors
  ${EndIf}
  ${If} $R1 = 0
    ; Updates keep whatever the user chose in Settings.
    ${If} $UpdateMode <> 1
      ExecWait '"$INSTDIR\mac-flavor-windows.exe" --autostart on'
    ${EndIf}
    ; Unelevated, even if the installer was run as administrator.
    nsis_tauri_utils::RunAsUser "$INSTDIR\mac-flavor-windows.exe" ""
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro MAC_FLAVOR_CHECK_LEGACY_DOCK
  !insertmacro MUELLE_STOP_DOCK
  ${If} $MuelleTaskbarRestored <> 1
    SetErrorLevel 2
    Abort "Windows taskbar restoration could not be verified. Uninstall stopped before removing MAC-Flavor Windows or recovery data. Retry when Explorer is responding."
  ${EndIf}
  ; Removes the logon task (and an older Run entry), which would otherwise
  ; keep pointing at the deleted mac-flavor-windows.exe. Updates keep it.
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\mac-flavor-windows.exe"
    ExecWait '"$INSTDIR\mac-flavor-windows.exe" --autostart off'
    ; Claude Code would keep calling the deleted file.
    ExecWait '"$INSTDIR\mac-flavor-windows.exe" --remove-claude-hooks'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; The Muelle profile and recovery records are shared with older installations.
  ; Only the template's application-specific data may be deleted on request.
!macroend
