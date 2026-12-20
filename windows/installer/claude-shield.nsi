Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel admin

!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!insertmacro GetParameters
!insertmacro GetOptions

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ClaudeShield"
!define WEBVIEW_KEY "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define WEBVIEW_URL "https://developer.microsoft.com/microsoft-edge/webview2/#download"
!define AEGIS_LINK "Aegis 专属浏览器.lnk"
!define SERVICE_NAME "ClaudeShieldFirewall"

Name "Claude Shield"
OutFile "${OUT_FILE}"
InstallDir "$PROGRAMFILES64\Claude Shield"
ShowInstDetails show
ShowUninstDetails show
SetOverwrite on
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "Claude Shield"
VIAddVersionKey /LANG=1033 "FileDescription" "Claude Shield Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Claude Shield"

!define MUI_ABORTWARNING
!define MUI_LANGDLL_REGISTRY_ROOT HKLM
!define MUI_LANGDLL_REGISTRY_KEY "${UNINSTALL_KEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_RESERVEFILE_LANGDLL

LangString MainSection ${LANG_ENGLISH} "Claude Shield and Aegis (required)"
LangString MainSection ${LANG_SIMPCHINESE} "Claude Shield 与 Aegis（必选）"
LangString DesktopSection ${LANG_ENGLISH} "Create a Claude Shield desktop shortcut"
LangString DesktopSection ${LANG_SIMPCHINESE} "创建 Claude Shield 桌面快捷方式"
LangString NeedsX64 ${LANG_ENGLISH} "Claude Shield requires 64-bit Windows with support for x64 apps."
LangString NeedsX64 ${LANG_SIMPCHINESE} "Claude Shield 需要支持 x64 应用的 64 位 Windows。"
LangString NeedsWebView ${LANG_ENGLISH} "Microsoft Edge WebView2 Runtime is required. Install the Evergreen Runtime from ${WEBVIEW_URL} and run Setup again."
LangString NeedsWebView ${LANG_SIMPCHINESE} "请从 ${WEBVIEW_URL} 安装 Microsoft Edge WebView2 常青运行时，然后重新运行安装程序。"
LangString BadDirectory ${LANG_ENGLISH} "The Claude Shield installation folder is not safe to use. Restore the original folder in Program Files and try again."
LangString BadDirectory ${LANG_SIMPCHINESE} "无法安全使用 Claude Shield 安装目录。请恢复 Program Files 中的原安装目录后重试。"
LangString StopFailed ${LANG_ENGLISH} "Setup could not stop the existing firewall service. Close Claude Shield and try again."
LangString StopFailed ${LANG_SIMPCHINESE} "无法停止现有防火墙服务。请关闭 Claude Shield 后重试。"
LangString InstallFailed ${LANG_ENGLISH} "Setup could not install all files or register Claude Shield. Close the apps and run Setup again."
LangString InstallFailed ${LANG_SIMPCHINESE} "无法安装全部文件或登记 Claude Shield。请关闭应用后重新运行安装程序。"
LangString ServiceWarning ${LANG_ENGLISH} "The apps were installed, but the firewall service did not start. Firewall protection is unavailable. Check that the Base Filtering Engine (BFE) service is running, then run Setup again."
LangString ServiceWarning ${LANG_SIMPCHINESE} "应用已安装，但防火墙服务未启动，防火墙保护不可用。请确认 Windows 的基本筛选引擎（BFE）正在运行，然后重新运行安装程序。"
LangString CleanupFailed ${LANG_ENGLISH} "The firewall service or its rules could not be removed. The installed files were kept. Check that the Base Filtering Engine (BFE) service is running. If the firewall program is missing, repair with Setup, then try uninstalling again."
LangString CleanupFailed ${LANG_SIMPCHINESE} "无法移除防火墙服务或规则，已保留安装文件。请确认基本筛选引擎（BFE）正在运行。如果防火墙程序缺失，请先重新安装修复，再重试卸载。"
LangString RemoveFailed ${LANG_ENGLISH} "Some installed files or shortcuts could not be removed. Close the apps and try uninstalling again."
LangString RemoveFailed ${LANG_SIMPCHINESE} "部分安装文件或快捷方式未能移除。请关闭应用后重试卸载。"

!macro FailWith message code
  DetailPrint "$(${message})"
  IfSilent +2
    MessageBox MB_OK|MB_ICONSTOP "$(${message})"
  SetErrorLevel ${code}
  Quit
!macroend

!macro CheckInstallDirectory
  ; Refuse directory overrides (including /D and _?=) and junctions.
  ${If} $INSTDIR != "$PROGRAMFILES64\Claude Shield"
    !insertmacro FailWith BadDirectory 1
  ${EndIf}
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR") i.r0 ?e'
  Pop $1
  ${If} $0 == -1
    ${If} $1 != 2 ; ERROR_FILE_NOT_FOUND
      !insertmacro FailWith BadDirectory 1
    ${EndIf}
  ${Else}
    IntOp $0 $0 & 0x410 ; FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY
    ${If} $0 <> 16
      !insertmacro FailWith BadDirectory 1
    ${EndIf}
  ${EndIf}
!macroend

Function .onInit
  SetRegView 64
  !insertmacro MUI_LANGDLL_DISPLAY
  ${IfNot} ${RunningX64}
    !insertmacro FailWith NeedsX64 1
  ${EndIf}

  ; The 32-bit registry view addresses WOW6432Node for the machine key.
  SetRegView 32
  ReadRegStr $0 HKLM "${WEBVIEW_KEY}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "${WEBVIEW_KEY}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    !insertmacro FailWith NeedsWebView 2
  ${EndIf}

  SetRegView 64
  SetShellVarContext all
  !insertmacro CheckInstallDirectory
FunctionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
  !insertmacro MUI_UNGETLANGUAGE
  !insertmacro CheckInstallDirectory
FunctionEnd

!macro CloseApp name
  nsExec::Exec /TIMEOUT=5000 '"$SYSDIR\taskkill.exe" /IM "${name}"'
  Pop $0
  ${If} $0 == 0
    StrCpy $1 1
  ${EndIf}
!macroend

!macro StopApps
  StrCpy $1 0
  !insertmacro CloseApp "Claude Shield.exe"
  !insertmacro CloseApp "Aegis.exe"
  !insertmacro CloseApp "claude-shield-core.exe"
  ${If} $1 == 1
    Sleep 2000
  ${EndIf}
  ; A tray app without a window or the console daemon may need a forced stop.
  nsExec::Exec /TIMEOUT=5000 '"$SYSDIR\taskkill.exe" /F /IM "Claude Shield.exe" /IM "Aegis.exe" /IM "claude-shield-core.exe"'
  Pop $0
!macroend

Function StopFirewallForUpgrade
  ; Stop through SCM so an upgrade keeps the existing persistent WFP policy.
  System::Call 'advapi32::OpenSCManagerW(p 0, p 0, i 1) p.r0'
  ${If} $0 P= 0
    !insertmacro FailWith StopFailed 1
  ${EndIf}
  System::Call 'advapi32::OpenServiceW(p r0, w "${SERVICE_NAME}", i 0x24) p.r1 ?e'
  Pop $2
  System::Call 'advapi32::CloseServiceHandle(p r0)'
  ${If} $1 P= 0
    ${If} $2 == 1060 ; ERROR_SERVICE_DOES_NOT_EXIST
      Return
    ${EndIf}
    !insertmacro FailWith StopFailed 1
  ${EndIf}

  System::Alloc 28 ; SERVICE_STATUS
  Pop $2
  System::Call 'advapi32::ControlService(p r1, i 1, p r2)'
  StrCpy $3 0
  ${Do}
    System::Call 'advapi32::QueryServiceStatus(p r1, p r2) i.r4'
    ${If} $4 == 0
      ${ExitDo}
    ${EndIf}
    System::Call '*$2(i, i.r4)'
    ${If} $4 == 1 ; SERVICE_STOPPED
      ${ExitDo}
    ${EndIf}
    Sleep 250
    IntOp $3 $3 + 1
  ${LoopWhile} $3 < 120
  System::Free $2
  System::Call 'advapi32::CloseServiceHandle(p r1)'
  ${If} $4 != 1
    !insertmacro FailWith StopFailed 1
  ${EndIf}
FunctionEnd

Section "$(MainSection)"
  SectionIn RO
  !insertmacro CheckInstallDirectory
  !insertmacro StopApps
  Call StopFirewallForUpgrade

  ClearErrors
  SetOutPath "$INSTDIR"
  File "${STAGING_DIR}\Claude Shield.exe"
  File "${STAGING_DIR}\Aegis.exe"
  File "${STAGING_DIR}\claude-shield-core.exe"
  File "${STAGING_DIR}\claude-shield-fw.exe"
  !if /FileExists "${STAGING_DIR}\WebView2Loader.dll"
    File "${STAGING_DIR}\WebView2Loader.dll"
  !else
    ${If} ${FileExists} "$INSTDIR\WebView2Loader.dll"
      Delete "$INSTDIR\WebView2Loader.dll"
    ${EndIf}
  !endif
  File "${STAGING_DIR}\LICENSE"
  File "${STAGING_DIR}\README.md"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\Claude Shield"
  CreateShortCut "$SMPROGRAMS\Claude Shield\Claude Shield.lnk" "$INSTDIR\Claude Shield.exe"
  CreateShortCut "$SMPROGRAMS\Claude Shield\${AEGIS_LINK}" "$INSTDIR\Aegis.exe"
  ${If} ${Errors}
    !insertmacro FailWith InstallFailed 1
  ${EndIf}

  ; The firewall helper checks that both the executable and its directory have trusted owners.
  nsExec::ExecToLog /TIMEOUT=10000 '"$SYSDIR\icacls.exe" "$INSTDIR" /setowner *S-1-5-32-544'
  Pop $0
  ${If} $0 != 0
    !insertmacro FailWith InstallFailed 1
  ${EndIf}
  nsExec::ExecToLog /TIMEOUT=10000 '"$SYSDIR\icacls.exe" "$INSTDIR\claude-shield-fw.exe" /setowner *S-1-5-32-544'
  Pop $0
  ${If} $0 != 0
    !insertmacro FailWith InstallFailed 1
  ${EndIf}

  ${GetSize} "$INSTDIR" "/S=0K /G=0" $0 $1 $2
  ClearErrors
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "EstimatedSize" $0
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "Claude Shield"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "Claude Shield"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" '"$INSTDIR\Claude Shield.exe",0'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallerLanguage" "$LANGUAGE"
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
  ${If} ${Errors}
    !insertmacro FailWith InstallFailed 1
  ${EndIf}

  nsExec::ExecToLog /TIMEOUT=60000 '"$INSTDIR\claude-shield-fw.exe" --install-service'
  Pop $0
  ${If} $0 != 0
    DetailPrint "$(ServiceWarning) (exit: $0)"
    IfSilent +2
      MessageBox MB_OK|MB_ICONEXCLAMATION "$(ServiceWarning)"
  ${EndIf}

  ; Relaunch via Explorer (medium integrity) only on in-app auto-update (`/S /SILENT`), never bare CI `/S`.
  ClearErrors
  ${GetParameters} $R0
  ${GetOptions} $R0 "/SILENT" $R1
  ${IfNot} ${Errors}
    Exec '"$WINDIR\explorer.exe" "$INSTDIR\Claude Shield.exe"'
  ${EndIf}
SectionEnd

Section /o "$(DesktopSection)"
  ClearErrors
  CreateShortCut "$DESKTOP\Claude Shield.lnk" "$INSTDIR\Claude Shield.exe"
  ${If} ${Errors}
    !insertmacro FailWith InstallFailed 1
  ${EndIf}
SectionEnd

!macro DeleteIfPresent path
  ${If} ${FileExists} "${path}"
    Delete "${path}"
  ${EndIf}
!macroend

Section "Uninstall"
  !insertmacro StopApps
  SetOutPath "$INSTDIR"
  ${If} ${FileExists} "$INSTDIR\claude-shield-core.exe"
    nsExec::ExecToLog /TIMEOUT=30000 '"$INSTDIR\claude-shield-core.exe" uninstall'
    Pop $0
    DetailPrint "claude-shield-core uninstall exit: $0"
  ${EndIf}
  nsExec::ExecToLog /TIMEOUT=90000 '"$INSTDIR\claude-shield-fw.exe" --uninstall-service'
  Pop $0
  ${If} $0 != 0
    DetailPrint "--uninstall-service exit: $0"
    !insertmacro FailWith CleanupFailed 1
  ${EndIf}

  ; Keep the firewall helper and uninstaller available until other files are gone.
  SetOutPath "$TEMP"
  ClearErrors
  !insertmacro DeleteIfPresent "$INSTDIR\Claude Shield.exe"
  !insertmacro DeleteIfPresent "$INSTDIR\Aegis.exe"
  !insertmacro DeleteIfPresent "$INSTDIR\claude-shield-core.exe"
  !insertmacro DeleteIfPresent "$INSTDIR\WebView2Loader.dll"
  !insertmacro DeleteIfPresent "$INSTDIR\LICENSE"
  !insertmacro DeleteIfPresent "$INSTDIR\README.md"
  !insertmacro DeleteIfPresent "$SMPROGRAMS\Claude Shield\Claude Shield.lnk"
  !insertmacro DeleteIfPresent "$SMPROGRAMS\Claude Shield\${AEGIS_LINK}"
  !insertmacro DeleteIfPresent "$DESKTOP\Claude Shield.lnk"
  ${If} ${Errors}
    !insertmacro FailWith RemoveFailed 1
  ${EndIf}
  RMDir "$SMPROGRAMS\Claude Shield"
  ClearErrors
  Delete "$INSTDIR\claude-shield-fw.exe"
  ${If} ${Errors}
    !insertmacro FailWith RemoveFailed 1
  ${EndIf}
  Delete /REBOOTOK "$INSTDIR\Uninstall.exe"
  RMDir /REBOOTOK "$INSTDIR"
  DeleteRegKey HKLM "${UNINSTALL_KEY}"
SectionEnd
