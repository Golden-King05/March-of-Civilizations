; Windows installer for the March of Civilizations LAUNCHER (not the game).
;
; The launcher downloads game versions itself and updates itself, so this installs
; one small program and shortcuts to it, per user, without administrator rights.
; Worlds and downloaded versions live in the per-user data directory
; (%APPDATA%\MarchOfCivilizations\data), outside the install folder, so neither
; updating nor uninstalling the launcher can touch them.
;
; Built by release.yml:
;   makensis /DLAUNCHER_EXE=<path to moc-launcher.exe> installer\march-of-civilizations.nsi
; and produces MarchOfCivilizationsSetup.exe beside this script. The installer's
; name contains no target triple, so the launcher never mistakes it for a game build.

!include "MUI2.nsh"

!ifndef LAUNCHER_EXE
  !error "pass /DLAUNCHER_EXE=<path to moc-launcher.exe>"
!endif

Name "March of Civilizations"
OutFile "MarchOfCivilizationsSetup.exe"
Unicode true
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\March of Civilizations"
InstallDirRegKey HKCU "Software\MarchOfCivilizations" "InstallDir"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\MarchOfCivilizations"

!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\moc-launcher.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Run the launcher now"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Launcher"
  SetOutPath "$INSTDIR"
  File "${LAUNCHER_EXE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\March of Civilizations"
  CreateShortcut "$SMPROGRAMS\March of Civilizations\March of Civilizations.lnk" "$INSTDIR\moc-launcher.exe"
  CreateShortcut "$DESKTOP\March of Civilizations.lnk" "$INSTDIR\moc-launcher.exe"

  WriteRegStr HKCU "Software\MarchOfCivilizations" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "March of Civilizations"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\moc-launcher.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "March of Civilizations"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  ; The launcher, its shortcuts and its registry entries only. Downloaded versions
  ; and worlds are in the per-user data directory and are deliberately left alone.
  Delete "$INSTDIR\moc-launcher.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\March of Civilizations\March of Civilizations.lnk"
  RMDir "$SMPROGRAMS\March of Civilizations"
  Delete "$DESKTOP\March of Civilizations.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\MarchOfCivilizations"
SectionEnd
