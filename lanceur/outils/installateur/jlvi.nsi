; jlvi.nsi - PER-USER Windows installer of JLVI (NSIS 3, Modern UI 2), built by outils\empaqueter-version.ps1
; (called by construire-version.ps1) next to the zip, never run by this repository.
; Idea taken from VODKA-Setup.exe (vodka v0.6.0), with JLVI's rules:
;   - never administrator: RequestExecutionLevel user, installed in %LOCALAPPDATA%\Programs\JLVI, shortcuts and
;     "Installed apps" entry of the current user only (HKCU);
;   - nothing downloaded: not WebView2 nor anything else (it is only looked for, and its absence explained);
;   - never in the game folder (refused if game_scarlett_master.exe is in the chosen folder or a parent), nor in
;     JLVI's data root (refused if jlvi.json is there);
;   - never creates jlvi-portable.txt, the portable mode marker (it is only in the zip: jlvi_core::portable), and
;     refuses a folder that has one (a portable copy of JLVI, updated by extracting the zip): an installed JLVI
;     keeps its data in %LOCALAPPDATA%\JLVI, never in a "donnees" folder next to its executables;
;   - JLVI running from this folder: its executables are locked, the installer waits until it is closed;
;   - uninstalling removes ONLY the installed files (closed list generated at build time), then the folder if it is
;     empty: JLVI's data root (jlvi.json, profiles, save copies, caches, logs; %LOCALAPPDATA%\JLVI by default) is
;     never touched, nor any file the user added.
;
; Definitions given on the command line (/D...):
;   VERSION        displayed version (0.1.0 or a release identifier)
;   VERSION_NUM    four-number version (0.1.0.0)
;   ICONE          installer icon (jlvi-ui\icons\icon.ico)
;   SORTIE         path of the installer to write
;   INSTALLES      generated .nsh file: one File line per installed file
;   DESINSTALLES   generated .nsh file: one Delete line per installed file
; Encoding: makensis /INPUTCHARSET UTF8 (accented French texts).

Unicode True
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !error "VERSION manquant (/DVERSION=...)"
!endif
!ifndef VERSION_NUM
  !error "VERSION_NUM manquant (/DVERSION_NUM=...)"
!endif
!ifndef ICONE
  !error "ICONE manquant (/DICONE=...)"
!endif
!ifndef SORTIE
  !error "SORTIE manquant (/DSORTIE=...)"
!endif
!ifndef INSTALLES
  !error "INSTALLES manquant (/DINSTALLES=...)"
!endif
!ifndef DESINSTALLES
  !error "DESINSTALLES manquant (/DDESINSTALLES=...)"
!endif

!define NOM "JLVI"
!define EXE_FENETRE "jlvi-lanceur.exe"
!define EXE_LIGNE "jlvi-launcher.exe"
!define EXE_JEU "game_scarlett_master.exe"
!define MARQUEUR_PORTABLE "jlvi-portable.txt"
!define DESINSTALLEUR "uninstall.exe"
!define CLE_DESINSTALLATION "Software\Microsoft\Windows\CurrentVersion\Uninstall\JLVI"
!define CLE_WEBVIEW2 "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${NOM} ${VERSION}"
OutFile "${SORTIE}"
InstallDir "$LOCALAPPDATA\Programs\JLVI"
InstallDirRegKey HKCU "${CLE_DESINSTALLATION}" "InstallLocation"
RequestExecutionLevel user
ShowInstDetails show
ShowUnInstDetails show
BrandingText "${NOM} ${VERSION}"

!define MUI_ABORTWARNING
!define MUI_ICON "${ICONE}"
!define MUI_UNICON "${ICONE}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE_FENETRE}"
!define MUI_FINISHPAGE_NOAUTOCLOSE
!define MUI_UNFINISHPAGE_NOAUTOCLOSE

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

; Anglais d'abord (langue par defaut de JLVI), puis francais ; la langue de Windows choisit.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"

VIProductVersion "${VERSION_NUM}"
VIFileVersion "${VERSION_NUM}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductName" "${NOM}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileDescription" "${NOM} installer (current user)"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "LegalCopyright" "GPL-3.0-or-later"

LangString SEC_PROGRAMME ${LANG_ENGLISH} "JLVI (required)"
LangString SEC_PROGRAMME ${LANG_FRENCH} "JLVI (obligatoire)"
LangString SEC_BUREAU ${LANG_ENGLISH} "Desktop shortcut"
LangString SEC_BUREAU ${LANG_FRENCH} "Raccourci sur le Bureau"
LangString TXT_JEU ${LANG_ENGLISH} "This folder is the game folder or inside it (${EXE_JEU} was found). JLVI never installs into the game folder: choose another folder."
LangString TXT_JEU ${LANG_FRENCH} "Ce dossier est le dossier du jeu ou se trouve dedans (${EXE_JEU} y est). JLVI ne s'installe jamais dans le dossier du jeu : choisissez un autre dossier."
LangString TXT_DONNEES ${LANG_ENGLISH} "This folder holds JLVI's data (jlvi.json). Install the program in another folder; your data stay where they are."
LangString TXT_DONNEES ${LANG_FRENCH} "Ce dossier contient les données de JLVI (jlvi.json). Installez le programme dans un autre dossier ; vos données restent où elles sont."
LangString TXT_PORTABLE ${LANG_ENGLISH} "This folder holds a portable copy of JLVI (${MARQUEUR_PORTABLE}): its settings and data are in its donnees folder. Update it by extracting the new zip there, or choose another folder for the installed JLVI."
LangString TXT_PORTABLE ${LANG_FRENCH} "Ce dossier contient une copie portable de JLVI (${MARQUEUR_PORTABLE}) : ses réglages et ses données sont dans son dossier donnees. Mettez-la à jour en y extrayant le nouveau zip, ou choisissez un autre dossier pour le JLVI installé."
LangString TXT_OUVERT ${LANG_ENGLISH} "JLVI is running from this folder. Close it (and any game it started), then click Retry."
LangString TXT_OUVERT ${LANG_FRENCH} "JLVI est ouvert depuis ce dossier. Fermez-le (et la partie qu'il a lancée), puis cliquez sur Recommencer."
LangString TXT_WEBVIEW ${LANG_ENGLISH} "Microsoft Edge WebView2 Runtime was not found. JLVI needs it to show its window. It comes with Windows 11; on Windows 10, get the Evergreen WebView2 Runtime from Microsoft. This installer downloads nothing."
LangString TXT_WEBVIEW ${LANG_FRENCH} "Microsoft Edge WebView2 Runtime est introuvable. JLVI en a besoin pour afficher sa fenêtre. Il est fourni avec Windows 11 ; sous Windows 10, prenez le runtime WebView2 Evergreen chez Microsoft. Cet installateur ne télécharge rien."
LangString TXT_GARDE ${LANG_ENGLISH} "JLVI was removed. Your settings, profiles, save copies, shader caches and logs (JLVI's data folder, %LOCALAPPDATA%\JLVI by default) were kept."
LangString TXT_GARDE ${LANG_FRENCH} "JLVI a été désinstallé. Vos réglages, profils, copies des sauvegardes, caches des shaders et journaux (dossier des données de JLVI, %LOCALAPPDATA%\JLVI par défaut) ont été gardés."

; ---------------------------------------------------------------------------------------------------------------------
; Controles du dossier
; ---------------------------------------------------------------------------------------------------------------------

; $R0 : dossier a controler. Rend $R1 = 1 si lui ou un de ses parents contient l'exe du jeu, 0 sinon.
Function VerifierDossierJeu
  StrCpy $R1 0
  StrCpy $R2 $R0
  ${Do}
    ${If} ${FileExists} "$R2\${EXE_JEU}"
      StrCpy $R1 1
      ${Break}
    ${EndIf}
    ${GetParent} "$R2" $R3
    ${If} $R3 == ""
    ${OrIf} $R3 == $R2
      ${Break}
    ${EndIf}
    StrCpy $R2 $R3
  ${Loop}
FunctionEnd

; Attend que les exe de JLVI de $INSTDIR ne soient plus ouverts (un exe en cours d'execution ne s'ouvre pas en
; ecriture) ; Annuler arrete tout, sans rien changer.
!macro ATTENDRE_FERMETURE PREFIXE
Function ${PREFIXE}AttendreFermeture
  ${Do}
    StrCpy $R5 0
    ${If} ${FileExists} "$INSTDIR\${EXE_FENETRE}"
      ClearErrors
      FileOpen $R4 "$INSTDIR\${EXE_FENETRE}" a
      ${If} ${Errors}
        StrCpy $R5 1
      ${Else}
        FileClose $R4
      ${EndIf}
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\${EXE_LIGNE}"
      ClearErrors
      FileOpen $R4 "$INSTDIR\${EXE_LIGNE}" a
      ${If} ${Errors}
        StrCpy $R5 1
      ${Else}
        FileClose $R4
      ${EndIf}
    ${EndIf}
    ${If} $R5 == 0
      ${Break}
    ${EndIf}
    ; Les etiquettes sont propres a chaque fonction : « encore » sert aux deux copies.
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(TXT_OUVERT)" IDRETRY encore
    Abort
    encore:
  ${Loop}
FunctionEnd
!macroend
!insertmacro ATTENDRE_FERMETURE ""
!insertmacro ATTENDRE_FERMETURE "un."

Function .onVerifyInstDir
  StrCpy $R0 $INSTDIR
  Call VerifierDossierJeu
  ${If} $R1 == 1
    Abort
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\jlvi.json"
    Abort
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\${MARQUEUR_PORTABLE}"
    Abort
  ${EndIf}
FunctionEnd

Function .onInit
  ; WebView2 : cherche seulement si le runtime est la (cles en lecture seule), sans rien telecharger.
  ReadRegStr $R0 HKLM "SOFTWARE\WOW6432Node\${CLE_WEBVIEW2}" "pv" ; jlvi-securite: lecture seule
  ${If} $R0 == ""
  ${OrIf} $R0 == "0.0.0.0"
    ReadRegStr $R0 HKLM "SOFTWARE\${CLE_WEBVIEW2}" "pv" ; jlvi-securite: lecture seule
  ${EndIf}
  ${If} $R0 == ""
  ${OrIf} $R0 == "0.0.0.0"
    ReadRegStr $R0 HKCU "Software\${CLE_WEBVIEW2}" "pv"
  ${EndIf}
  ${If} $R0 == ""
  ${OrIf} $R0 == "0.0.0.0"
    MessageBox MB_OK|MB_ICONINFORMATION "$(TXT_WEBVIEW)" /SD IDOK
  ${EndIf}
FunctionEnd

; ---------------------------------------------------------------------------------------------------------------------
; Installation
; ---------------------------------------------------------------------------------------------------------------------

Section "!$(SEC_PROGRAMME)" SecProgramme
  SectionIn RO
  ; Les controles de .onVerifyInstDir, encore une fois (installation silencieuse /D=...).
  StrCpy $R0 $INSTDIR
  Call VerifierDossierJeu
  ${If} $R1 == 1
    MessageBox MB_OK|MB_ICONSTOP "$(TXT_JEU)" /SD IDOK
    Abort
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\jlvi.json"
    MessageBox MB_OK|MB_ICONSTOP "$(TXT_DONNEES)" /SD IDOK
    Abort
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\${MARQUEUR_PORTABLE}"
    MessageBox MB_OK|MB_ICONSTOP "$(TXT_PORTABLE)" /SD IDOK
    Abort
  ${EndIf}
  Call AttendreFermeture

  SetOutPath "$INSTDIR"
  ; Liste fermee des fichiers de la version (generee par empaqueter-version.ps1), sans le marqueur du mode portable.
  !include "${INSTALLES}"
  WriteUninstaller "$INSTDIR\${DESINSTALLEUR}"

  ; Entree « Applications installees » de l'utilisateur seulement.
  WriteRegStr HKCU "${CLE_DESINSTALLATION}" "DisplayName" "${NOM}"
  WriteRegStr HKCU "${CLE_DESINSTALLATION}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${CLE_DESINSTALLATION}" "Publisher" "${NOM}"
  WriteRegStr HKCU "${CLE_DESINSTALLATION}" "DisplayIcon" "$INSTDIR\${EXE_FENETRE},0"
  WriteRegStr HKCU "${CLE_DESINSTALLATION}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${CLE_DESINSTALLATION}" "UninstallString" '"$INSTDIR\${DESINSTALLEUR}"'
  WriteRegStr HKCU "${CLE_DESINSTALLATION}" "QuietUninstallString" '"$INSTDIR\${DESINSTALLEUR}" /S'
  WriteRegDWORD HKCU "${CLE_DESINSTALLATION}" "NoModify" 1
  WriteRegDWORD HKCU "${CLE_DESINSTALLATION}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${CLE_DESINSTALLATION}" "EstimatedSize" "$0"

  CreateDirectory "$SMPROGRAMS\${NOM}"
  CreateShortcut "$SMPROGRAMS\${NOM}\${NOM}.lnk" "$INSTDIR\${EXE_FENETRE}" "" "$INSTDIR\${EXE_FENETRE}" 0
  CreateShortcut "$SMPROGRAMS\${NOM}\Uninstall ${NOM}.lnk" "$INSTDIR\${DESINSTALLEUR}"
SectionEnd

Section "$(SEC_BUREAU)" SecBureau
  CreateShortcut "$DESKTOP\${NOM}.lnk" "$INSTDIR\${EXE_FENETRE}" "" "$INSTDIR\${EXE_FENETRE}" 0
SectionEnd

; ---------------------------------------------------------------------------------------------------------------------
; Desinstallation : seulement ce qui a ete installe
; ---------------------------------------------------------------------------------------------------------------------

Section "Uninstall"
  Call un.AttendreFermeture
  Delete "$DESKTOP\${NOM}.lnk"
  Delete "$SMPROGRAMS\${NOM}\${NOM}.lnk"
  Delete "$SMPROGRAMS\${NOM}\Uninstall ${NOM}.lnk"
  RMDir "$SMPROGRAMS\${NOM}"
  ; Liste fermee des fichiers installes (generee par empaqueter-version.ps1), puis le dossier s'il est vide.
  !include "${DESINSTALLES}"
  Delete "$INSTDIR\${DESINSTALLEUR}"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${CLE_DESINSTALLATION}"
SectionEnd

Function un.onUninstSuccess
  MessageBox MB_OK|MB_ICONINFORMATION "$(TXT_GARDE)" /SD IDOK
FunctionEnd
