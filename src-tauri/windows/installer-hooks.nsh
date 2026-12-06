; Custom Tauri NSIS installer/uninstaller hooks for kiviTuner (currentUser installMode).
; Preserves %APPDATA%\com.kivituner.app user calibration projects, custom Blind V3 rulepacks,
; and local preferences across both in-place upgrades and standard uninstalls.

!macro NSIS_HOOK_PREINSTALL
  ; Record active version before upgrade and ensure any user AppData directory stays intact.
  CreateDirectory "$APPDATA\com.kivituner.app"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Register non-privileged per-user file associations under HKCU\Software\Classes.
  WriteRegStr HKCU "Software\Classes\.kiviproj" "" "kiviTuner.Project"
  WriteRegStr HKCU "Software\Classes\kiviTuner.Project" "" "kiviTuner Calibration Project"
  WriteRegStr HKCU "Software\Classes\kiviTuner.Project\DefaultIcon" "" '"$INSTDIR\kiviTuner.exe",0'
  WriteRegStr HKCU "Software\Classes\kiviTuner.Project\shell\open\command" "" '"$INSTDIR\kiviTuner.exe" "%1"'

  WriteRegStr HKCU "Software\Classes\.xdf\OpenWithProgids" "kiviTuner.Definition" ""
  WriteRegStr HKCU "Software\Classes\.a2l\OpenWithProgids" "kiviTuner.Definition" ""
  WriteRegStr HKCU "Software\Classes\.kividef\OpenWithProgids" "kiviTuner.Definition" ""
  WriteRegStr HKCU "Software\Classes\.ols\OpenWithProgids" "kiviTuner.Project" ""
  WriteRegStr HKCU "Software\Classes\kiviTuner.Definition" "" "kiviTuner Calibration Definition"
  WriteRegStr HKCU "Software\Classes\kiviTuner.Definition\shell\open\command" "" '"$INSTDIR\kiviTuner.exe" "%1"'

  ; Create desktop shortcut during interactive installs unless running in unattended updater mode.
  ${If} $UpdateMode <> 1
    CreateShortCut "$DESKTOP\kiviTuner.lnk" "$INSTDIR\kiviTuner.exe" "" "$INSTDIR\kiviTuner.exe" 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Intentionally preserve %APPDATA%\com.kivituner.app and %LOCALAPPDATA%\com.kivituner.app user data.
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Clean only program-owned HKCU file associations on uninstall; never remove user projects or rulepacks.
  ${If} $UpdateMode <> 1
    Delete "$DESKTOP\kiviTuner.lnk"
    DeleteRegKey HKCU "Software\Classes\kiviTuner.Project"
    DeleteRegKey HKCU "Software\Classes\kiviTuner.Definition"
    DeleteRegValue HKCU "Software\Classes\.kiviproj" ""
    DeleteRegValue HKCU "Software\Classes\.xdf\OpenWithProgids" "kiviTuner.Definition"
    DeleteRegValue HKCU "Software\Classes\.a2l\OpenWithProgids" "kiviTuner.Definition"
    DeleteRegValue HKCU "Software\Classes\.kividef\OpenWithProgids" "kiviTuner.Definition"
    DeleteRegValue HKCU "Software\Classes\.ols\OpenWithProgids" "kiviTuner.Project"
  ${EndIf}
!macroend
