Target amd64-unicode
RequestExecutionLevel user
!include "version.nsh"
!define APP "Drift Preview"
!define LOCATION "$LOCALAPPDATA\Programs\Drift Preview"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\DriftPreview"
Name "${APP} ${VERSION}"
OutFile "DriftPreview.exe"
Icon "drift.ico"
UninstallIcon "drift.ico"
SetCompressor /SOLID lzma
SetCompressorDictSize 16
ShowInstDetails show
ShowUninstDetails show
InstallDir "${LOCATION}"
Page license
LicenseData "Drift\LICENSE"
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Function .onInit
  SetShellVarContext current
  SetRegView 64
  StrCpy $INSTDIR "${LOCATION}"
  IfFileExists "$INSTDIR\*.*" taken
  IfFileExists "$SMPROGRAMS\${APP}.lnk" taken
  ReadRegStr $0 HKCU "${UNINSTALL}" "UninstallString"
  StrCmp $0 "" done
  taken:
    MessageBox MB_OK|MB_ICONSTOP "Drift Preview is already installed or its folder or shortcut is in use. Remove the previous preview in Installed apps before installing this build." /SD IDOK
    SetErrorLevel 2
    Abort
  done:
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  SetOverwrite off
  File /r "Drift\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\drift.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\drift.exe"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
SectionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  StrCmp "$INSTDIR" "${LOCATION}" +2
    Abort
  ReadRegStr $0 HKCU "${UNINSTALL}" "InstallLocation"
  StrCmp $0 "$INSTDIR" +2
    Abort
  FindWindow $0 "DriftEditor"
  StrCmp $0 0 done
    MessageBox MB_OK|MB_ICONSTOP "Close Drift windows before removing Drift Preview." /SD IDOK
    SetErrorLevel 3
    Abort
  done:
FunctionEnd

Section "Uninstall"
  ; This list comes from the portable ZIP. Never recursively remove folders.
  !include "remove.nsh"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
