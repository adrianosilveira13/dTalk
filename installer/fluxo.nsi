; Built by scripts/installer.py from the portable archive.
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS all
CRCCheck force
SetDatablockOptimize on
SetOverwrite on
SetFont "Segoe UI" 10
!ifdef TESTE
  !define ID "FluxoValidacaoInstalador"
  !define GUIDE "Guia-FluxoValidacaoInstalador"
  SetCompressor zlib
!else
  !define ID "Fluxo"
  !define GUIDE "Guia do Fluxo"
  SetCompressor lzma
  SetCompressorDictSize 32
!endif
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "${INPUT}/manifest.nsh"

Name "Fluxo"
Caption "Instalar o Fluxo"
UninstallCaption "Desinstalar o Fluxo"
BrandingText "Fluxo ${VERSION}  •  Windows x64"
OutFile "${SETUP}"
InstallDir "$LOCALAPPDATA\Programs\${ID}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1046 "FileDescription" "Instalador do Fluxo"
VIAddVersionKey /LANG=1046 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1046 "ProductName" "Fluxo"
VIAddVersionKey /LANG=1046 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1046 "CompanyName" "Fluxo"
VIAddVersionKey /LANG=1046 "LegalCopyright" "© 2026 Fluxo"
VIAddVersionKey /LANG=1046 "OriginalFilename" "Fluxo-Setup-${VERSION}-x64.exe"
!define MUI_ICON "../assets/fluxo.ico"
!define MUI_UNICON "../assets/fluxo.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${INPUT}/painel.bmp"
!define MUI_TEXTCOLOR "271F44"
!define MUI_WELCOMEPAGE_TITLE "Instalar o Fluxo"
!define MUI_WELCOMEPAGE_TEXT "Converse por voz e texto e transmita suas partidas pela internet ou na rede local.$\r$\n$\r$\nEste pacote inclui o FFmpeg e o Guia do Fluxo. A instalação vale só para seu usuário do Windows.$\r$\n$\r$\nPara atualizar, feche o Fluxo e encerre o guia pelo botão no rodapé da página."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Tudo pronto!"
!define MUI_FINISHPAGE_TEXT "Selecione Criar servidor ou Entrar com convite. Para voltar depois, clique no nome do servidor na barra lateral do Fluxo.$\r$\n$\r$\nO tutorial e o painel de métricas ficam no Guia do Fluxo, pelo menu Iniciar."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Fluxo.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir o Fluxo agora"
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "O Fluxo será removido deste usuário do Windows. O perfil, os acessos P2P, o histórico e as métricas serão preservados.$\r$\n$\r$\nFeche o Fluxo e encerre o guia pelo botão no rodapé para continuar."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"

Var Stage
Var Backup
Var RestartClient

; Both operations are restricted to the current user directory.
!macro Prepare
  SetShellVarContext current
  SetRegView 64
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\${ID}.Installer") p.r0 ?e'
  Pop $1
  ${If} $0 == 0
  ${OrIf} $1 == 183
    MessageBox MB_ICONEXCLAMATION|MB_OK "Já existe uma instalação do Fluxo em andamento." /SD IDOK
    SetErrorLevel 1618
    Abort
  ${EndIf}
!macroend

; Only a normal exit from a registered installation can request a silent restart.
; Never force a process to close. Existing lock checks still cover the guide and FFmpeg.
Function WaitForClient
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/DTALKWAIT=" $1
  IfErrors normal_install
  ReadRegStr $2 HKCU "${APPKEY}" "InstallLocation"
  ${If} $2 != "$INSTDIR"
  ${OrIfNot} ${FileExists} "$INSTDIR\Fluxo.exe"
  ${OrIf} $1 <= 0
    SetErrorLevel 1605
    Abort
  ${EndIf}
  System::Call 'kernel32::OpenProcess(i 0x00100000, i 0, i r1) p.r2 ?e'
  Pop $3
  ${If} $2 != 0
    System::Call 'kernel32::WaitForSingleObject(p r2, i 60000) i.r3'
    System::Call 'kernel32::CloseHandle(p r2)'
    ${If} $3 != 0
      SetErrorLevel 32
      Abort
    ${EndIf}
  ${ElseIf} $3 != 87
    ; ERROR_INVALID_PARAMETER indicates that the process already exited.
    SetErrorLevel 32
    Abort
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/DTALKRESTART" $1
  IfErrors normal_install
  StrCpy $RestartClient "yes"
normal_install:
  ClearErrors
FunctionEnd

Function .onInit
  !insertmacro Prepare
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${ID}"
  ; Keep a previous standalone copy intact. Upgrade an existing installation
  ; only at one of the two recognized locations in the registry.
  ReadRegStr $0 HKCU "${APPKEY}" "InstallLocation"
  ${If} $0 == "$INSTDIR\App"
    StrCpy $INSTDIR "$INSTDIR\App"
  ${ElseIf} $0 == ""
  ${AndIf} ${FileExists} "$INSTDIR\Fluxo.exe"
    StrCpy $INSTDIR "$INSTDIR\App"
  ${EndIf}
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP|MB_OK "Esta versão do Fluxo foi criada para Windows 11 x64." /SD IDOK
    SetErrorLevel 1633
    Abort
  ${EndIf}
  Call WaitForClient
FunctionEnd

Function un.onInit
  !insertmacro Prepare
  ReadRegStr $0 HKCU "${APPKEY}" "InstallLocation"
  ${If} $INSTDIR != "$LOCALAPPDATA\Programs\${ID}"
  ${AndIf} $INSTDIR != "$LOCALAPPDATA\Programs\${ID}\App"
    StrCpy $0 ""
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 != $INSTDIR
    MessageBox MB_ICONSTOP|MB_OK "Abra a desinstalação pelo menu Aplicativos instalados do Windows." /SD IDOK
    SetErrorLevel 1605
    Abort
  ${EndIf}
FunctionEnd

; Test for sharing violations without truncating files or stopping processes.
!macro CheckLock file
  ${If} ${FileExists} "$INSTDIR\${file}"
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\${file}",i 0x40000000,i 7,p 0,i 3,i 128,p 0) p.r0'
    ${If} $0 == -1
      MessageBox MB_ICONEXCLAMATION|MB_OK "Feche o Fluxo e encerre o Guia do Fluxo pelo botão no rodapé da página. Um arquivo ainda está em uso ou sem permissão para alteração." /SD IDOK
      SetErrorLevel 32
      Abort
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
!macroend

!macro MakeTemp dir
  ClearErrors
  GetTempFileName ${dir} "$INSTDIR"
  IfErrors preparation_failed
  Delete "${dir}"
  CreateDirectory "${dir}\licencas\Rust\licenses"
  IfErrors preparation_failed
!macroend

!macro MoveFile file
  ${If} ${FileExists} "$INSTDIR\${file}"
    Rename "$INSTDIR\${file}" "$Backup\${file}"
    IfErrors rollback
  ${EndIf}
  Rename "$Stage\${file}" "$INSTDIR\${file}"
  IfErrors rollback
!macroend

!macro RestoreFile file
  ${IfNot} ${FileExists} "$Stage\${file}"
    Delete "$INSTDIR\${file}"
  ${EndIf}
  ${If} ${FileExists} "$Backup\${file}"
    Rename "$Backup\${file}" "$INSTDIR\${file}"
  ${EndIf}
!macroend

!macro RemoveOne file
  Delete "$0\${file}"
!macroend
!macro RemoveEmpty dir
  RMDir "${dir}\licencas\Rust\licenses"
  RMDir "${dir}\licencas\Rust"
  RMDir "${dir}\licencas"
  RMDir "${dir}"
!macroend

Function Discard
  ${If} $0 != ""
  ${AndIf} $0 != $INSTDIR
    !insertmacro ForFiles RemoveOne
    !insertmacro RemoveEmpty $0
  ${EndIf}
FunctionEnd

Section "Fluxo"
  !insertmacro ForFiles CheckLock
  ClearErrors
  CreateDirectory "$INSTDIR"
  IfErrors preparation_failed
  !insertmacro MakeTemp $Stage
  !insertmacro MakeTemp $Backup
  ; Stay on one volume so that failed replacements can be rolled back.
  !insertmacro ExtractFiles
  WriteUninstaller "$Stage\Desinstalar.exe"
  IfErrors preparation_failed
  SetOutPath "$INSTDIR"
  CreateDirectory "$INSTDIR\licencas\Rust\licenses"
  IfErrors preparation_failed
  !insertmacro ForFiles MoveFile
  SetOutPath "$INSTDIR"
  CreateShortCut "$SMPROGRAMS\${ID}.lnk" "$INSTDIR\Fluxo.exe" "" "$INSTDIR\Fluxo.exe" 0
  IfErrors rollback
  CreateShortCut "$SMPROGRAMS\${GUIDE}.lnk" "$INSTDIR\GuiaFluxo.exe" "" "$INSTDIR\GuiaFluxo.exe" 0
  IfErrors rollback
  WriteRegStr HKCU "${APPKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${APPKEY}" "DisplayName" "${ID}"
  WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${APPKEY}" "Publisher" "Fluxo"
  WriteRegStr HKCU "${APPKEY}" "DisplayIcon" "$INSTDIR\Fluxo.exe,0"
  WriteRegStr HKCU "${APPKEY}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegStr HKCU "${APPKEY}" "QuietUninstallString" '"$INSTDIR\Desinstalar.exe" /S'
  WriteRegDWORD HKCU "${APPKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${APPKEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${APPKEY}" "EstimatedSize" ${SIZE_KIB}
  IfErrors rollback
  StrCpy $0 "$Backup"
  Call Discard
  StrCpy $0 "$Stage"
  Call Discard
  ${If} $RestartClient == "yes"
    SetOutPath "$INSTDIR"
    !ifdef TESTE
      ; A test restart must never open an existing user profile.
      StrCpy $0 "$INSTDIR\RestartProfile"
      System::Call 'kernel32::SetEnvironmentVariableW(w "LOCALAPPDATA", w r0) i.r1'
      ${If} $1 != 0
        Exec '"$INSTDIR\Fluxo.exe"'
      ${EndIf}
    !else
      Exec '"$INSTDIR\Fluxo.exe"'
    !endif
  ${EndIf}
  SetErrorLevel 0
  Goto done
rollback:
  !insertmacro ForFiles RestoreFile
  ; Keep the backup if Windows blocked a restore.
  !insertmacro RemoveEmpty $Backup
  StrCpy $Backup ""
preparation_failed:
  SetOutPath "$LOCALAPPDATA"
  StrCpy $0 "$Stage"
  Call Discard
  StrCpy $0 "$Backup"
  Call Discard
  !insertmacro RemoveEmpty $INSTDIR
  MessageBox MB_ICONSTOP|MB_OK "A instalação falhou. Verifique o espaço livre e se o Fluxo está fechado." /SD IDOK
  SetErrorLevel 1603
  Abort
done:
SectionEnd

Section "Uninstall"
  !insertmacro ForFiles CheckLock
  SetOutPath "$LOCALAPPDATA"
  ClearErrors
  StrCpy $0 "$INSTDIR"
  !insertmacro ForFiles RemoveOne
  IfErrors uninstall_failed
  Delete "$SMPROGRAMS\${ID}.lnk"
  Delete "$SMPROGRAMS\${GUIDE}.lnk"
  DeleteRegKey HKCU "${APPKEY}"
  !insertmacro RemoveEmpty $INSTDIR
  SetErrorLevel 0
  Goto done
uninstall_failed:
  MessageBox MB_ICONSTOP|MB_OK "O Windows não conseguiu remover o Fluxo por completo. Feche o aplicativo e tente novamente." /SD IDOK
  SetErrorLevel 1603
  Abort
done:
SectionEnd
