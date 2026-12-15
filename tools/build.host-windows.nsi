Unicode true
RequestExecutionLevel user
Name "Leftcar Host"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Leftcar Host"
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section
  SetOutPath "$INSTDIR"
  File /r "${PAYLOAD}\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Leftcar Host.lnk" "$INSTDIR\Leftcar.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LeftcarHost" "DisplayName" "Leftcar Host"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LeftcarHost" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LeftcarHost" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd
Section Uninstall
  Delete "$SMPROGRAMS\Leftcar Host.lnk"
  Delete "$INSTDIR\Leftcar.exe"
  Delete "$INSTDIR\leftcar-hostd.exe"
  Delete "$INSTDIR\leftcar-cli.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir /r "$INSTDIR\nsh"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LeftcarHost"
SectionEnd
