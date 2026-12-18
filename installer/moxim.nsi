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
  !define ID "MangaValidacaoInstalador"
  !define OLDID "MoximValidacaoInstalador"
  !define OLDGUIDE "Guia-MoximValidacaoInstalador"
  !define PREVID "FluxoValidacaoInstalador"
  !define PREVGUIDE "Guia-FluxoValidacaoInstalador"
  !define GUIDE "Guia-MangaValidacaoInstalador"
  SetCompressor zlib
!else
  !define ID "Manga"
  !define OLDID "Moxim"
  !define OLDGUIDE "Guia do Moxim"
  !define PREVID "Fluxo"
  !define PREVGUIDE "Guia do Fluxo"
  !define GUIDE "Guia do Manga"
  SetCompressor lzma
  SetCompressorDictSize 32
!endif
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
!define OLDKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLDID}"
!define PREVKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PREVID}"
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "${INPUT}/manifest.nsh"

Name "Manga"
Caption "Instalar o Manga"
UninstallCaption "Desinstalar o Manga"
BrandingText "Manga ${VERSION}  •  Windows x64"
OutFile "${SETUP}"
InstallDir "$LOCALAPPDATA\Programs\${ID}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1046 "FileDescription" "Instalador do Manga"
VIAddVersionKey /LANG=1046 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1046 "ProductName" "Manga"
VIAddVersionKey /LANG=1046 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1046 "CompanyName" "Manga"
VIAddVersionKey /LANG=1046 "LegalCopyright" "© 2026 Manga"
VIAddVersionKey /LANG=1046 "OriginalFilename" "Manga-Setup-${VERSION}-x64.exe"
!define MUI_ICON "../assets/manga.ico"
!define MUI_UNICON "../assets/manga.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${INPUT}/painel.bmp"
!define MUI_TEXTCOLOR "271F44"
!define MUI_WELCOMEPAGE_TITLE "Instalar o Manga"
!define MUI_WELCOMEPAGE_TEXT "O Manga inclui o FFmpeg e o guia. A instalação vale só para seu usuário do Windows.$\r$\n$\r$\nPor padrão, o Manga busca atualizações no GitHub e instala ao sair. Você pode mudar isso em Início → Atualizações.$\r$\n$\r$\nSe você usa o Moxim, a atualização mantém seus servidores e preferências. Antes de instalar manualmente, escolha Sair do Manga na bandeja do Windows e feche o guia."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Tudo pronto!"
!define MUI_FINISHPAGE_TEXT "Selecione Criar servidor ou Entrar com convite. Para voltar depois, clique no nome do servidor na barra lateral do Manga.$\r$\n$\r$\nO tutorial e o painel de métricas ficam no Guia do Manga, pelo menu Iniciar."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Manga.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir o Manga agora"
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "O Manga será removido deste usuário do Windows. O perfil, os acessos P2P, o histórico e as métricas serão preservados.$\r$\n$\r$\nNa bandeja do Windows, escolha Sair do Manga e encerre o guia pelo botão no rodapé para continuar."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"

Var Stage
Var Backup
Var RestartClient
Var Migrating
Var LockRetries

; Both operations are restricted to the current user directory.
!macro ProductLock product
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\${product}.Installer") p.r0 ?e'
  Pop $1
  ${If} $0 == 0
  ${OrIf} $1 == 183
    MessageBox MB_ICONEXCLAMATION|MB_OK "Já existe uma instalação do Manga em andamento." /SD IDOK
    SetErrorLevel 1618
    Abort
  ${EndIf}
!macroend

!macro Prepare
  SetShellVarContext current
  SetRegView 64
  !insertmacro ProductLock "${ID}"
  !insertmacro ProductLock "${OLDID}"
  !insertmacro ProductLock "${PREVID}"
!macroend

; Only a normal exit from a registered installation can request a silent restart.
; Never force a process to close. Existing lock checks still cover the guide and FFmpeg.
Function WaitForClient
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/DTALKWAIT=" $1
  IfErrors normal_install
  ${If} $Migrating == "Moxim"
    ReadRegStr $2 HKCU "${OLDKEY}" "InstallLocation"
    StrCpy $4 "Moxim.exe"
  ${ElseIf} $Migrating == "Fluxo"
    ReadRegStr $2 HKCU "${PREVKEY}" "InstallLocation"
    StrCpy $4 "Fluxo.exe"
  ${Else}
    ReadRegStr $2 HKCU "${APPKEY}" "InstallLocation"
    StrCpy $4 "Manga.exe"
  ${EndIf}
  ${If} $2 != "$INSTDIR"
  ${OrIfNot} ${FileExists} "$INSTDIR\$4"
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
  ; Preserve registered locations, including older setups beside a portable copy.
  ; Never treat an arbitrary folder containing the old executable as an installation.
  ReadRegStr $0 HKCU "${APPKEY}" "InstallLocation"
  ${If} $0 == "$INSTDIR"
  ${OrIf} $0 == "$INSTDIR\App"
  ${OrIf} $0 == "$LOCALAPPDATA\Programs\${OLDID}"
  ${OrIf} $0 == "$LOCALAPPDATA\Programs\${OLDID}\App"
  ${OrIf} $0 == "$LOCALAPPDATA\Programs\${PREVID}"
  ${OrIf} $0 == "$LOCALAPPDATA\Programs\${PREVID}\App"
    StrCpy $INSTDIR "$0"
  ${ElseIf} $0 != ""
    SetErrorLevel 1605
    Abort
  ${Else}
    ; Some Moxim installations already use the former Fluxo location.
    ReadRegStr $1 HKCU "${OLDKEY}" "InstallLocation"
    ${If} $1 != ""
      ReadRegStr $2 HKCU "${OLDKEY}" "UninstallString"
      ${If} $1 == "$LOCALAPPDATA\Programs\${OLDID}"
      ${OrIf} $1 == "$LOCALAPPDATA\Programs\${OLDID}\App"
      ${OrIf} $1 == "$LOCALAPPDATA\Programs\${PREVID}"
      ${OrIf} $1 == "$LOCALAPPDATA\Programs\${PREVID}\App"
        StrCpy $Migrating "Moxim"
      ${EndIf}
    ${Else}
      ReadRegStr $1 HKCU "${PREVKEY}" "InstallLocation"
      ReadRegStr $2 HKCU "${PREVKEY}" "UninstallString"
      ${If} $1 == "$LOCALAPPDATA\Programs\${PREVID}"
      ${OrIf} $1 == "$LOCALAPPDATA\Programs\${PREVID}\App"
        StrCpy $Migrating "Fluxo"
      ${EndIf}
    ${EndIf}
    ${If} $1 != ""
      ${If} $Migrating == ""
      ${OrIf} $2 != '"$1\Desinstalar.exe"'
      ${OrIfNot} ${FileExists} "$1\Desinstalar.exe"
      ${OrIfNot} ${FileExists} "$1\$Migrating.exe"
        MessageBox MB_ICONSTOP|MB_OK "O registro da instalação anterior está incompleto. Repare a instalação antes de continuar." /SD IDOK
        SetErrorLevel 1605
        Abort
      ${EndIf}
      ${If} ${FileExists} "$1\Manga.exe"
      ${OrIf} ${FileExists} "$1\GuiaManga.exe"
        MessageBox MB_ICONSTOP|MB_OK "Mova a cópia portátil do Manga para fora da pasta da instalação anterior antes de atualizar." /SD IDOK
        SetErrorLevel 80
        Abort
      ${EndIf}
      StrCpy $INSTDIR "$1"
    ${ElseIf} ${FileExists} "$INSTDIR\Manga.exe"
      StrCpy $INSTDIR "$INSTDIR\App"
    ${EndIf}
  ${EndIf}
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP|MB_OK "Esta versão do Manga foi criada para Windows 11 x64." /SD IDOK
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
  ${AndIf} $INSTDIR != "$LOCALAPPDATA\Programs\${OLDID}"
  ${AndIf} $INSTDIR != "$LOCALAPPDATA\Programs\${OLDID}\App"
  ${AndIf} $INSTDIR != "$LOCALAPPDATA\Programs\${PREVID}"
  ${AndIf} $INSTDIR != "$LOCALAPPDATA\Programs\${PREVID}\App"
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
    ${Do}
      System::Call 'kernel32::CreateFileW(w "$INSTDIR\${file}",i 0x40000000,i 7,p 0,i 3,i 128,p 0) p.r0 ?e'
      Pop $1
      ${If} $0 != -1
        System::Call 'kernel32::CloseHandle(p r0)'
        ${ExitDo}
      ${EndIf}
      ; Retry only ERROR_SHARING_VIOLATION. Never bypass a denied permission.
      ${If} $1 != 32
      ${OrIf} $LockRetries == 0
        MessageBox MB_ICONEXCLAMATION|MB_OK "Na bandeja do Windows, escolha Sair do Manga e encerre o Guia do Manga pelo botão no rodapé da página. Um arquivo ainda está em uso ou sem permissão para alteração." /SD IDOK
        SetErrorLevel 32
        Abort
      ${EndIf}
      IntOp $LockRetries $LockRetries - 1
      Sleep 100
    ${Loop}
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

Section "Manga"
  StrCpy $LockRetries 0
  ${If} $Migrating != ""
    !insertmacro CheckLock "$Migrating.exe"
    !insertmacro CheckLock "Guia$Migrating.exe"
  ${EndIf}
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
  ${If} $Migrating != ""
    ; Keep the previous binaries until the new files, shortcuts and registration succeed.
    Rename "$INSTDIR\$Migrating.exe" "$Backup\$Migrating.exe"
    IfErrors rollback
    ${If} ${FileExists} "$INSTDIR\Guia$Migrating.exe"
      Rename "$INSTDIR\Guia$Migrating.exe" "$Backup\Guia$Migrating.exe"
      IfErrors rollback
    ${EndIf}
  ${EndIf}
  !insertmacro ForFiles MoveFile
  SetOutPath "$INSTDIR"
  CreateShortCut "$SMPROGRAMS\${ID}.lnk" "$INSTDIR\Manga.exe" "" "$INSTDIR\Manga.exe" 0
  IfErrors rollback
  CreateShortCut "$SMPROGRAMS\${GUIDE}.lnk" "$INSTDIR\GuiaManga.exe" "" "$INSTDIR\GuiaManga.exe" 0
  IfErrors rollback
  WriteRegStr HKCU "${APPKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${APPKEY}" "DisplayName" "${ID}"
  WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${APPKEY}" "Publisher" "Manga"
  WriteRegStr HKCU "${APPKEY}" "DisplayIcon" "$INSTDIR\Manga.exe,0"
  WriteRegStr HKCU "${APPKEY}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegStr HKCU "${APPKEY}" "QuietUninstallString" '"$INSTDIR\Desinstalar.exe" /S'
  WriteRegDWORD HKCU "${APPKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${APPKEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${APPKEY}" "EstimatedSize" ${SIZE_KIB}
  IfErrors rollback
  ${If} $Migrating != ""
    ${If} $Migrating == "Moxim"
      Delete "$SMPROGRAMS\${OLDID}.lnk"
      Delete "$SMPROGRAMS\${OLDGUIDE}.lnk"
      DeleteRegKey HKCU "${OLDKEY}"
    ${Else}
      Delete "$SMPROGRAMS\${PREVID}.lnk"
      Delete "$SMPROGRAMS\${PREVGUIDE}.lnk"
      DeleteRegKey HKCU "${PREVKEY}"
    ${EndIf}
    Delete "$Backup\$Migrating.exe"
    Delete "$Backup\Guia$Migrating.exe"
  ${EndIf}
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
        Exec '"$INSTDIR\Manga.exe"'
      ${EndIf}
    !else
      Exec '"$INSTDIR\Manga.exe"'
    !endif
  ${EndIf}
  SetErrorLevel 0
  Goto done
rollback:
  !insertmacro ForFiles RestoreFile
  ${If} $Migrating != ""
    ${If} ${FileExists} "$Backup\$Migrating.exe"
      Rename "$Backup\$Migrating.exe" "$INSTDIR\$Migrating.exe"
    ${EndIf}
    ${If} ${FileExists} "$Backup\Guia$Migrating.exe"
      Rename "$Backup\Guia$Migrating.exe" "$INSTDIR\Guia$Migrating.exe"
    ${EndIf}
    Delete "$SMPROGRAMS\${ID}.lnk"
    Delete "$SMPROGRAMS\${GUIDE}.lnk"
    DeleteRegKey HKCU "${APPKEY}"
  ${EndIf}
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
  MessageBox MB_ICONSTOP|MB_OK "A instalação falhou. Verifique o espaço livre e se o Manga está fechado." /SD IDOK
  SetErrorLevel 1603
  Abort
done:
SectionEnd

Section "Uninstall"
  ; The original uninstaller or a closing client can briefly hold its image.
  ; Allow up to two seconds in total before deleting any files.
  StrCpy $LockRetries 20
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
  MessageBox MB_ICONSTOP|MB_OK "O Windows não conseguiu remover o Manga por completo. Escolha Sair do Manga na bandeja e tente novamente." /SD IDOK
  SetErrorLevel 1603
  Abort
done:
SectionEnd
