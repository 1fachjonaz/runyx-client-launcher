; the five client files are nearly the same, the packer has to see them all at once
SetCompressorDictSize 64
!define RUNYX_HOOKS "${__FILEDIR__}"
; Runyx Launcher: after installing, remove the shortcuts of the old "MLBClient Launcher" and of the test builds called
; "CrestClient Launcher", so players do not keep two launchers. Accounts, settings and game files are shared (same app
; identifier) and stay untouched.
; Windows keeps the old picture of a shortcut even when the program behind it has a new one. The picture has a file of its
; own, and existing shortcuts are pointed to it.
!macro RUNYX_SYMBOL LINK
  IfFileExists "${LINK}" 0 +2
    CreateShortcut "${LINK}" "$INSTDIR\${MAINBINARYNAME}.exe" "" "$INSTDIR\runyx-lynx.ico"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  File "/oname=$INSTDIR\runyx-lynx.ico" "${RUNYX_HOOKS}/icons/icon.ico"
  !insertmacro RUNYX_SYMBOL "$DESKTOP\${PRODUCTNAME}.lnk"
  !insertmacro RUNYX_SYMBOL "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  !insertmacro RUNYX_SYMBOL "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  Delete "$DESKTOP\MLBClient Launcher.lnk"
  Delete "$SMPROGRAMS\MLBClient Launcher.lnk"
  Delete "$SMPROGRAMS\MLBClient Launcher\MLBClient Launcher.lnk"
  RMDir "$SMPROGRAMS\MLBClient Launcher"
  Delete "$DESKTOP\CrestClient Launcher.lnk"
  Delete "$SMPROGRAMS\CrestClient Launcher.lnk"
  Delete "$SMPROGRAMS\CrestClient Launcher\CrestClient Launcher.lnk"
  RMDir "$SMPROGRAMS\CrestClient Launcher"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\runyx-lynx.ico"
  RMDir "$INSTDIR"
!macroend
