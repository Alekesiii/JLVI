<#
.SYNOPSIS
    Static security check of the JLVI launcher's code (task T06).
    Specification: lanceur.md, kept outside the repository (rules S1 to S12, sections 6.1 and 6.2).

.DESCRIPTION
    Goes through a source folder (Rust .rs, Cargo.toml, Cargo.lock, TypeScript/JavaScript, HTML, JSON,
    tauri.conf.json, PowerShell, .cmd/.bat, manifests, YAML) and REPORTS, with file:line and the rule
    broken:
      S4  network and automatic update: network crates and APIs (reqwest, ureq, hyper, WinHttp,
          URLDownloadToFile, fetch( to http, WebSocket...), updater (tauri-plugin-updater, api.github.com,
          releases/latest), Tauri http/websocket plugins, Tauri CSP missing or allowing a remote origin;
      S2  elevation: runas / -Verb RunAs / ShellExecute "runas", requireAdministrator, privileges;
      S3  writes to the registry or the system: reg add, RegSetValue, RegCreateKey, Set-ItemProperty on
          HKLM:, any mention of HKLM, bcdedit, powercfg -set, pagefile, HwSchMode, preferred GPU, Defender,
          scheduled tasks, services, firewall, NvAPI_DRS_SetSetting, nvprofile;
      S1  forbidden paths: F:\UserData, %LOCALAPPDATA%\larp or victory, app.skuza.vodka;
      S7  the game folder of the authors' layout, pattern Desktop\Gta 6 (nothing may be written there);
      S5  LARP_MFG_UNLOCKER, LARP_MODS_DIR, LARP_DLSS_INT8(_DIR), LARP_WEATHER_FIX set by default,
          LARP_NO_MODS removed or set to 0;
      S12 an interpreter (powershell, cmd...) launched from the code, Tauri shell/opener plugins.

    Exceptions: an explicit comment ON THE LINE, "jlvi-securite: lecture seule", accepts the line for the
    MENTION rules (HKLM, pagefile, nvprofile, system tool launched, forbidden paths, game folder, mod
    variables). It is REFUSED for the ACTION rules (network, update, elevation, registry or system write
    APIs, DRS write, CSP): a write cannot be read-only.
    In a JSON file (where comments are impossible):
      - a forbidden path is accepted if it is the value of a read key on the same line
        ("jeu", "LARP_GAME_DIR", "dossier"/"exe" of a package, "drapeau...", "source...", "dossiers_proteges"...),
        or if it is quoted in the middle of a sentence; as the value of another key ("donnees", "cache"...):
        violation;
      - a mention of HKLM/pagefile/nvprofile or a mod variable is data (text, explicit profile).
    In an HTML file, a mention (rules with exceptions) is displayed text; the action rules (remote script,
    runas...) always apply.
    All the exceptions are counted and listed.

    Cargo.lock: the dependency graph is read. Tauri 2 (2.13) itself pulls in reqwest 0.13, then hyper and
    hyper-util; a network crate pulled in ONLY by tauri (or by a network crate that is itself tolerated) is
    tolerated and listed. Any other origin (a crate of the repository, another crate) is a violation.

    Narrow exception, the update module (launcher 0.3.0, asked by the user): JLVI may check, download and install its
    own releases from its public GitHub repository. Only the files of that module, jlvi-ui\src\mises_a_jour.rs and the
    files directly in jlvi-ui\src\mises_a_jour\ (.rs, and the frozen API answer in .json), may cite WinHTTP
    (WinHttp*, WINHTTP_*, Win32::Networking::WinHttp) and the GitHub releases API (api.github.com, /releases/latest),
    under the rules S4-RESEAU and S4-MAJ only; and in jlvi-ui\Cargo.toml, only the line "Win32_Networking_WinHttp", (the
    windows-sys feature). On such a line, EVERY match of the rule must be one of these names: any other network API
    (socket, reqwest, fetch, Invoke-WebRequest...), another update word (updater, self-update...) or another rule
    (Tauri http permission, elevation, registry...) stays a violation, in the module as everywhere else. Each accepted
    line is listed as an exception.

    The script changes nothing: it reads the files and, if -Rapport is given, writes that single file.
    It does not follow junctions or symbolic links of folders (reported as warnings).

.PARAMETER Racine
    Folder to check. Default: the repository (parent folder of outils\).
.PARAMETER Rapport
    JSON file where the details are written (violations, exceptions, tolerated crates). Optional.
.PARAMETER Silencieux
    Prints only the summary (not the list of violations or exceptions).
.PARAMETER ListerRegles
    Prints the catalogue of rules and stops.

.OUTPUTS
    Exit code: 0 = no violation; 1 = at least one violation; 2 = error (missing root...).

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-securite.ps1
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-securite.ps1 -Racine D:\autre\src -Rapport $env:TEMP\securite.json
#>
#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$Racine = '',
    [string]$Rapport = '',
    [switch]$Silencieux,
    [switch]$ListerRegles,
    [string[]]$DossiersExclus = @('.git', 'node_modules', 'target', 'dist', '.pnpm-store', '.vite', '.svelte-kit'),
    [string[]]$PorteursToleres = @('tauri'),
    [long]$TailleMaxOctets = 8MB
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

# Multiline : chaque motif est d'abord essaye sur le texte entier (prefiltre), puis ligne par ligne ;
# avec Multiline, ^ et $ valent aussi en debut et fin de ligne dans le texte entier.
$OptI = [System.Text.RegularExpressions.RegexOptions]'IgnoreCase, CultureInvariant, Multiline'
$OptC = [System.Text.RegularExpressions.RegexOptions]'CultureInvariant, Multiline'

# ---------------------------------------------------------------------------------------------------------
# Catalogue des regles
# ---------------------------------------------------------------------------------------------------------
# Types de fichiers : rust, cargo, lock (Cargo.lock), web (ts/js), html, json, tauriconf, npmlock, ps, cmd,
# manifest, yaml. '*' = tous sauf lock et npmlock (traites a part).
# Motif : une alternative par ligne (les lignes sont reunies par |, espaces de bord retires).
# -Exceptable : la marque "jlvi-securite: lecture seule" est acceptee.
# -Json 'cles' : en JSON, accepte si une cle de lecture est sur la ligne ; 'tout' : toute mention JSON acceptee.
# -Suite/-Fenetre : la regle demande aussi la Suite dans les Fenetre lignes suivantes (appel sur plusieurs lignes).
# -FichierContient : la regle ne s'applique que si le fichier contient ce motif.

$script:Regles = New-Object System.Collections.Generic.List[object]

function Add-Regle {
    param(
        [Parameter(Mandatory = $true)][string]$Code,
        [Parameter(Mandatory = $true)][string]$Regle,
        [Parameter(Mandatory = $true)][string]$Titre,
        [Parameter(Mandatory = $true)][string[]]$Types,
        [Parameter(Mandatory = $true)][string]$Motif,
        [switch]$Exceptable,
        [string]$Json = '',
        [string]$Suite = '',
        [int]$Fenetre = 0,
        [string]$FichierContient = '',
        [switch]$Casse
    )
    $opt = $OptI
    if ($Casse) { $opt = $OptC }
    $alts = @($Motif -split "\r?\n" | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' })
    if ($alts.Count -eq 1) { $pat = $alts[0] } else { $pat = '(?:' + ($alts -join ')|(?:') + ')' }
    $reSuite = $null
    if ($Suite) { $reSuite = [regex]::new($Suite, $opt) }
    $reFichier = $null
    if ($FichierContient) { $reFichier = [regex]::new($FichierContient, $opt) }
    $script:Regles.Add([pscustomobject]@{
        Code            = $Code
        Regle           = $Regle
        Titre           = $Titre
        Types           = $Types
        Re              = [regex]::new($pat, $opt)
        Exceptable      = [bool]$Exceptable
        Json            = $Json
        Suite           = $reSuite
        Fenetre         = $Fenetre
        FichierContient = $reFichier
    })
}

$TOUS = @('*')
$CODE_SOURCE = @('rust', 'web', 'html', 'ps', 'cmd')

# ----- S4 : reseau ------------------------------------------------------------------------------------------
Add-Regle -Code 'S4-RESEAU' -Regle 'S4' -Titre 'API ou bibliotheque reseau' -Types $TOUS -Motif @'
\b(?:reqwest|ureq|hyper|isahc|attohttpc|minreq|surf|tungstenite|tokio_tungstenite|async_tungstenite|curl|ehttp|tiny_http|axum|warp|actix_web)::
\b(?:TcpStream|TcpListener|UdpSocket|ToSocketAddrs)\b
\b(?:std|tokio|async_std)::net\b
\b(?:WinHttp\w*|InternetOpen\w*|InternetConnect\w*|InternetReadFile\w*|HttpOpenRequest\w*|HttpSendRequest\w*|URLDownloadTo\w*|URLOpen\w*Stream\w*|WSAStartup|WSASocket\w*|WSAConnect|getaddrinfo|gethostbyname)\b
Win32(?:_|::)Networking(?:_|::)(?:WinHttp|WinInet|WinSock)
\b(?:Invoke-WebRequest|Invoke-RestMethod|Start-BitsTransfer|bitsadmin|DownloadString|DownloadFile|DownloadData|UploadString|UploadFile|UploadData|XMLHttpRequest|sendBeacon)\b
\b(?:System\.)?Net\.(?:WebClient|Sockets|Http\w*|WebRequest)\b
\bHttpClient\b
\bcertutil\b.*-urlcache
\bfetch\s*\(\s*[`'"]\s*(?:(?:https?|wss?):)?//
\bnew\s+(?:WebSocket|EventSource)\s*\(
(?:\bimport\s*\(\s*|\bfrom\s+)[`'"]https?://
(?:Command::new|\bcommand|Command\.create|\bspawn|new\s+Command)\s*\(\s*["'](?:curl|wget|bitsadmin|certutil)(?:\.exe)?["']
'@

Add-Regle -Code 'S4-RESEAU' -Regle 'S4' -Titre 'commande reseau dans un script' -Types @('ps', 'cmd', 'yaml') -Motif @'
(?:^|[\s;|(&])(?:iwr|irm|wget)\s+\S
\bcurl(?:\.exe)?\s+(?:-|["']?https?:)
'@

Add-Regle -Code 'S4-RESEAU' -Regle 'S4' -Titre 'ressource distante chargee par la page' -Types @('html', 'web') -Motif @'
<(?:script|img|iframe|link|source|video|audio|embed|object|frame)\b[^>]*\b(?:src|href|data)\s*=\s*["']?\s*(?:https?:)?//
'@

$CratesReseauToml = 'reqwest(?:[-_][\w-]+)?|ureq|hyper(?:[-_](?:util|rustls|tls))?|h2|h3|quinn|isahc|curl(?:[-_]sys)?|attohttpc|minreq|surf|http[-_]req|ehttp|(?:tokio[-_]|async[-_])?tungstenite|websocket|(?:tokio[-_])?rustls|(?:tokio[-_])?native[-_]tls|openssl(?:[-_]sys)?|tiny[-_]http|axum|warp|actix[-_]web|tauri[-_]plugin[-_](?:http|websocket|upload|localhost)'
Add-Regle -Code 'S4-CRATE' -Regle 'S4' -Titre 'dependance reseau dans Cargo.toml' -Types @('cargo') -Motif (@'
^\s*(?:\[\s*(?:target\.[^\]]+\.)?(?:dev-|build-)?dependencies\.\s*)?["']?(?:<C>)["']?\s*(?:=|\])
\bpackage\s*=\s*["'](?:<C>)["']
["'](?:http-api|http-all|http-request|http-multipart|reqwest-client|native-tls|native-tls-vendored|rustls-tls)["']
'@).Replace('<C>', $CratesReseauToml)

Add-Regle -Code 'S4-CRATE' -Regle 'S4' -Titre 'paquet npm reseau' -Types @('json', 'web') -Motif @'
@tauri-apps/plugin-(?:http|websocket|upload|localhost)\b
["']\s*(?:axios|node-fetch|cross-fetch|isomorphic-fetch|superagent|undici)\s*["']
'@

Add-Regle -Code 'S4-CRATE' -Regle 'S4' -Titre 'plugin Tauri reseau dans le lock npm' -Types @('npmlock') -Motif @'
@tauri-apps/plugin-(?:http|websocket|upload|localhost|updater)\b
'@

Add-Regle -Code 'S4-PERMISSION' -Regle 'S4' -Titre 'permission Tauri reseau ou mise a jour' -Types @('json', 'tauriconf') -Motif @'
["'](?:http|websocket|upload|updater):(?!//)[\w:-]+["']
'@

Add-Regle -Code 'S4-MAJ' -Regle 'S4' -Titre 'mise a jour automatique' -Types $TOUS -Motif @'
\bupdater\b
tauri[-_]plugin[-_]updater
\bself[-_]update\b
\bself[-_]replace\b
\bvelopack\b
createUpdaterArtifacts
\bUpdaterExt\b
api\.github\.com
/releases/latest\b
git\.gtahub\.st
'@

Add-Regle -Code 'S4-MAJ' -Regle 'S4' -Titre 'configuration du plugin de mise a jour' -Types @('tauriconf') -Motif @'
"(?:endpoints|pubkey)"\s*:
'@

Add-Regle -Code 'S4-DISTANT' -Regle 'S4' -Titre 'contenu ou IPC depuis une origine distante' -Types @('tauriconf') -Motif @'
"(?:url|frontendDist)"\s*:\s*"(?:https?|wss?)://(?!(?:localhost|127\.0\.0\.1|(?:ipc|asset|tauri)\.localhost)[:/"])
'@

Add-Regle -Code 'S4-DISTANT' -Regle 'S4' -Titre 'acces IPC donne a une origine distante' -Types @('json', 'tauriconf') -Motif @'
"remote"\s*:\s*\{
dangerousRemoteDomainIpcAccess
'@

# ----- S2 : elevation ---------------------------------------------------------------------------------------
Add-Regle -Code 'S2-ELEVATION' -Regle 'S2' -Titre 'elevation ou privileges' -Types $TOUS -Motif @'
\brunas\b
\brequireAdministrator\b
\bhighestAvailable\b
\b(?:AdjustTokenPrivileges|CreateProcessAsUser\w*|CreateProcessWithLogon\w*|CreateProcessWithToken\w*|ImpersonateLoggedOnUser)\b
\bSe(?:Debug|TakeOwnership|Backup|Restore|LoadDriver|Tcb)Privilege\b
'@

# ----- S3 : registre et systeme -----------------------------------------------------------------------------
Add-Regle -Code 'S3-REGISTRE' -Regle 'S3' -Titre 'ecriture dans le registre' -Types $TOUS -Motif @'
\breg(?:\.exe)?["']?\s*,?\s*["']?(?:add|delete|import|restore|load|unload|copy|save)\b
\b(?:RegSetValue|RegSetKeyValue|RegCreateKey|RegDeleteKey|RegDeleteValue|RegDeleteTree|RegRestoreKey|RegLoadKey|RegUnLoadKey|RegReplaceKey|RegRenameKey|RegCopyTree|RegSaveKey|SHSetValue|SHDeleteKey|SHDeleteValue|SHRegSetUSValue|SHRegWriteUSValue|SHCopyKey)\w*
\b(?:Set|New|Remove|Rename|Clear|Copy|Move)-Item(?:Property)?\b.*(?:\bHK(?:LM|CU|CR|U|CC):|HKEY_|Registry::)
\b(?:LOCAL_MACHINE|CURRENT_USER|CLASSES_ROOT|USERS|CURRENT_CONFIG)\s*\.\s*(?:create|set_\w+|remove_\w+)\s*\(
'@

Add-Regle -Code 'S3-REGISTRE' -Regle 'S3' -Titre 'reg.exe lance avec une action d ecriture' -Types $TOUS -Fenetre 4 `
    -Suite '["''](?:add|delete|import|restore|load|unload|copy|save)["'']' -Motif @'
(?:Command::new|\bcommand|Command\.create|\bspawn|new\s+Command|Start-Process)\s*\(?\s*(?:-FilePath\s+)?["']reg(?:\.exe)?["']
'@

Add-Regle -Code 'S3-REGISTRE' -Regle 'S3' -Titre 'ecriture dans le registre (crate winreg)' -Types @('rust') -FichierContient '\bwinreg\b' -Motif @'
\.(?:create_subkey\w*|set_value|set_raw_value|delete_value|delete_subkey\w*)\s*\(
'@

Add-Regle -Code 'S3-REGISTRE' -Regle 'S3' -Titre 'ecriture dans le registre (.NET)' -Types @('ps') -FichierContient 'Win32\.Registry|RegistryKey' -Motif @'
\.(?:SetValue|CreateSubKey|DeleteSubKey\w*|DeleteValue)\s*\(
'@

Add-Regle -Code 'S3-REGISTRE' -Regle 'S3' -Titre 'crate d acces au registre' -Types @('cargo') -Exceptable -Motif @'
^\s*["']?(?:winreg|windows-registry|registry)["']?\s*=
'@

Add-Regle -Code 'S3-HKLM' -Regle 'S3' -Titre 'cle HKLM (ecriture interdite ; lecture a marquer)' -Types $TOUS -Exceptable -Json 'tout' -Motif @'
\bHKLM\b
HKEY_LOCAL_MACHINE
\bLOCAL_MACHINE\b
'@

Add-Regle -Code 'S3-SYSTEME' -Regle 'S3' -Titre 'modification du systeme' -Types $TOUS -Motif @'
\bbcdedit\b
\bpowercfg(?:\.exe)?["']?[\s,]+["']?[-/](?!(?:l|list|q|query|getactivescheme|a|availablesleepstates|energy|batteryreport|requests|lastwake|devicequery|sleepstudy|srumutil|systempowerreport|spr)\b)[a-z]
\b(?:Add|Set|Remove)-MpPreference\b
\bnet1?(?:\.exe)?\s+(?:localgroup|user|share|accounts)\b
\b(?:Add-LocalGroupMember|Remove-LocalGroupMember|New-LocalUser|Set-LocalUser|New-LocalGroup)\b
\bschtasks\b
\b(?:Register|New|Set|Unregister|Enable|Disable)-ScheduledTask\b
\b(?:New|Set|Remove|Stop|Start|Restart)-Service\b
\bsc(?:\.exe)?\s+(?:create|config|delete|failure|stop|start)\b
\b(?:CreateService|ChangeServiceConfig|DeleteService|OpenSCManager)\w*
\b(?:New|Set|Remove|Enable|Disable)-NetFirewall\w*
\bnetsh\b
CurrentVersion[\\/]+(?:Run|RunOnce|Policies|Winlogon)\b
\b(?:Set-ExecutionPolicy|setx|fsutil|vssadmin|takeown|icacls|wmic|diskpart|Set-CimInstance|Set-WmiInstance|Invoke-CimMethod|Invoke-WmiMethod|Win32_PageFileSetting|AutomaticManagedPagefile|Set-MMAgent|Disable-MMAgent|Enable-MMAgent)\b
SetEnvironmentVariable\s*\(.*\b(?:Machine|User)\b
EnvironmentVariableTarget\]?::(?:Machine|User)
'@

Add-Regle -Code 'S3-SENSIBLE' -Regle 'S3' -Titre 'reglage systeme sensible (fichier d echange, HAGS, GPU prefere)' -Types $TOUS -Exceptable -Json 'tout' -Motif @'
pagefile
PagingFiles
\bHwSchMode\b
UserGpuPreferences
GpuPreference\s*=
'@

Add-Regle -Code 'S3-NVIDIA' -Regle 'S3' -Titre 'ecriture du profil du pilote NVIDIA (DRS)' -Types $TOUS -Motif @'
\bNvAPI_DRS_(?:SetSetting|CreateProfile|CreateApplication\w*|SaveSettings\w*|LoadSettings\w*|DeleteProfile\w*|DeleteApplication\w*|RestoreAllDefaults|RestoreProfileDefault\w*|SetProfileInfo|SetCurrentGlobalProfile)\b
ProfileInspector
nvidiaInspector
'@

Add-Regle -Code 'S3-NVPROFILE' -Regle 'S3' -Titre 'profil NVIDIA (nvprofile) : a lancer soi-meme, jamais par JLVI' -Types $TOUS -Exceptable -Json 'tout' -Motif @'
nv-?profile
'@

$OutilsSysteme = 'reg|bcdedit|powercfg|schtasks|netsh|setx|takeown|icacls|wmic|vssadmin|fsutil|sc|net1?|diskpart|dism'
Add-Regle -Code 'S3-OUTIL' -Regle 'S3' -Titre 'outil systeme lance depuis le code' -Types $TOUS -Exceptable -Motif (@'
(?:Command::new|\bcommand|Command\.create|\bspawn|new\s+Command)\s*\(\s*["'](?:<O>)(?:\.exe)?["']
Start-Process\s+(?:-FilePath\s+)?["']?(?:<O>)(?:\.exe)?\b
'@).Replace('<O>', $OutilsSysteme)

# ----- S12 : execution de code lu, plugins Tauri a risque ---------------------------------------------------
Add-Regle -Code 'S12-PROCESSUS' -Regle 'S12' -Titre 'interpreteur lance depuis le code' -Types @('rust', 'web') -Motif @'
(?:Command::new|\bcommand|Command\.create|\bspawn|new\s+Command)\s*\(\s*["'](?:powershell|pwsh|cmd|wscript|cscript|mshta|rundll32|regsvr32|bash|sh)(?:\.exe)?["']
'@

Add-Regle -Code 'S12-PLUGIN' -Regle 'S12' -Titre 'plugin Tauri shell ou opener (interdit par le par. 5.2)' -Types @('rust', 'cargo', 'web', 'json', 'tauriconf', 'npmlock') -Motif @'
tauri[-_]plugin[-_](?:shell|opener)\b
@tauri-apps/plugin-(?:shell|opener)\b
'@

Add-Regle -Code 'S12-PLUGIN' -Regle 'S12' -Titre 'permission Tauri shell ou opener' -Types @('json', 'tauriconf') -Motif @'
["'](?:shell|opener):(?!//)[\w:-]+["']
'@

# ----- S1 / S7 : chemins interdits --------------------------------------------------------------------------
Add-Regle -Code 'S1-CHEMIN' -Regle 'S1' -Titre 'chemin interdit (vraies sauvegardes ou dossier d un autre lanceur)' -Types $TOUS -Exceptable -Json 'cles' -Motif @'
\bF:[\\/]+UserData\b
app\.skuza\.vodka
(?:%LOCALAPPDATA%|\$env:LOCALAPPDATA|\$\{env:LOCALAPPDATA\}|AppData[\\/]+Local)[\\/]+(?:larp|victory)\b
'@

Add-Regle -Code 'S7-DOSSIER-JEU' -Regle 'S7' -Titre 'dossier Desktop\Gta 6 (aucune ecriture ; lecture a marquer)' -Types $TOUS -Exceptable -Json 'cles' -Motif @'
Desktop[\\/]+Gta[ _-]?6\b
["']Gta 6["']
'@

# ----- S5 : mods et DLL tierces -----------------------------------------------------------------------------
$CleMods = 'LARP_(?:MFG_UNLOCKER|MODS_DIR|DLSS_INT8_DIR|DLSS_INT8|WEATHER_FIX)\b'
Add-Regle -Code 'S5-MODS' -Regle 'S5' -Titre 'code tiers active par defaut' -Types $TOUS -Exceptable -Json 'tout' -Motif (@'
(?:\.env|\bset_var|\.insert|\bSetEnvironmentVariable\w*|\.envs)\s*\(\s*[\[\(&]*\s*["']<K>["']\s*,\s*(?!(?:\$null|null|None|""|'')\s*\))
\$env:<K>\s*=(?!=)\s*(?!(?:\$null|''|"")\s*(?:;|#|$))\S
\bset\s+"?<K>\s*=\s*[^"\s]
["']<K>["']\s*:\s*(?:["'][^"']+["']|true\b|1\b)
\b<K>\s*:\s*["'][^"']+["']
^\s*<K>\s*=\s*\S
\buse_?(?:mfg_?unlocker|mods|dlss_?int8|weather_?fix)\w*["']?\s*[:=]\s*true\b
\bLARP_NO_MODS["']?\s*[,:=]\s*["']?0\b
(?:env_remove|remove_var)\s*\(\s*["']LARP_NO_MODS
Remove-Item\s+Env:\\?LARP_NO_MODS
'@).Replace('<K>', $CleMods)

Add-Regle -Code 'S5-MODS' -Regle 'S5' -Titre 'code tiers active par defaut (appel sur plusieurs lignes)' -Types @('rust') -Exceptable -Fenetre 1 `
    -Suite ('^\s*["'']' + $CleMods + '["'']\s*,') -Motif @'
(?:\.env|\bset_var|\.insert|\.envs)\s*\(\s*$
'@

# Crates interdites dans Cargo.lock (analyse du graphe) : nom normalise -> regle.
$CratesLock = @{}
foreach ($n in @('reqwest', 'reqwest-middleware', 'reqwest-retry', 'ureq', 'hyper', 'hyper-util', 'hyper-rustls', 'hyper-tls',
        'h2', 'h3', 'quinn', 'isahc', 'curl', 'curl-sys', 'attohttpc', 'minreq', 'surf', 'http-req', 'ehttp',
        'tungstenite', 'tokio-tungstenite', 'async-tungstenite', 'websocket', 'rustls', 'tokio-rustls', 'native-tls',
        'tokio-native-tls', 'openssl', 'openssl-sys', 'tiny-http', 'axum', 'warp', 'actix-web',
        'tauri-plugin-http', 'tauri-plugin-websocket', 'tauri-plugin-upload', 'tauri-plugin-localhost')) {
    $CratesLock[$n] = @{ Code = 'S4-CRATE'; Regle = 'S4'; Titre = 'crate reseau dans Cargo.lock' }
}
foreach ($n in @('tauri-plugin-updater', 'self-update', 'self-replace', 'velopack', 'cargo-packager-updater')) {
    $CratesLock[$n] = @{ Code = 'S4-MAJ'; Regle = 'S4'; Titre = 'crate de mise a jour automatique dans Cargo.lock' }
}
foreach ($n in @('tauri-plugin-shell', 'tauri-plugin-opener')) {
    $CratesLock[$n] = @{ Code = 'S12-PLUGIN'; Regle = 'S12'; Titre = 'plugin Tauri shell ou opener dans Cargo.lock' }
}

$ReMarque = [regex]::new('jlvi-s[e\u00e9]curit[e\u00e9]\s*:\s*lecture seule', $OptI)
# Cles JSON de lecture : dossier du jeu, dossier et exe d'un paquet (lecture seule, S7), drapeau du banc,
# source des sauvegardes, listes de dossiers proteges ou interdits, script du bilan.
$ReCleLectureJson = [regex]::new('"(?:jeu|dossier_du_jeu|dossier_jeu|game_?dir|LARP_GAME_DIR|dossier|exe|drapeau\w*|flag\w*|dossiers?_proteg\w*|proteg\w*|interdits?|refuses?|source\w*|script_bilan|summary_?script)"\s*:', $OptI)

# Exception etroite du module des mises a jour (lanceur 0.3.0) : fichiers permis, regles concernees, et noms seuls
# acceptes sur leurs lignes (chaque correspondance de la regle doit en etre un).
$ReModuleMisesAJour = [regex]::new('^jlvi-ui[\\/]src[\\/]mises_a_jour(?:\.rs|[\\/][A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*\.(?:rs|json))$', $OptI)
# Lanceur Linux (lanceur-0.4.0-linux) : la meme requete passe par curl, lance par son nom (Command::new("curl")),
# accepte dans ce module seulement, comme WinHTTP.
$ReNomsPermisMisesAJour = [regex]::new('^(?:WinHttp\w*|Win32(?:_|::)Networking(?:_|::)WinHttp|api\.github\.com|/releases/latest|Command::new\("curl")$', $OptI)
$CodesMisesAJour = @('S4-RESEAU', 'S4-MAJ')
$CargoMisesAJour = 'jlvi-ui\Cargo.toml'
$ReLigneCargoMisesAJour = [regex]::new('^\s*"Win32_Networking_WinHttp",\s*$', $OptC)
$RaisonMisesAJour = 'module des mises a jour : WinHTTP (Windows) ou curl (Linux) et API des versions de GitHub seulement (exception etroite S4)'

if ($ListerRegles) {
    Write-Host 'Catalogue des regles de verifier-securite.ps1'
    foreach ($r in $script:Regles) {
        $exc = 'non'
        if ($r.Exceptable) { $exc = 'oui' }
        Write-Host ('  {0,-14} {1,-4} exception={2,-3} types={3,-28} {4}' -f $r.Code, $r.Regle, $exc, ($r.Types -join ','), $r.Titre)
    }
    Write-Host '  S4-CSP         S4   exception=non types=tauriconf                    CSP absente, sans default-src ou avec une origine distante'
    Write-Host ('  (exception)    S4   S4-RESEAU et S4-MAJ : seulement WinHTTP, curl (Linux) et l API des versions de GitHub, dans jlvi-ui\src\mises_a_jour.rs, jlvi-ui\src\mises_a_jour\*.rs|json et la ligne "Win32_Networking_WinHttp", de ' + $CargoMisesAJour)
    Write-Host '  (Cargo.lock)   S4   crates reseau ou de mise a jour, sauf si tirees seulement par : ' -NoNewline
    Write-Host ($PorteursToleres -join ', ')
    exit 0
}

# ---------------------------------------------------------------------------------------------------------
# Etat
# ---------------------------------------------------------------------------------------------------------
$script:Violations = New-Object System.Collections.Generic.List[object]
$script:Exceptions = New-Object System.Collections.Generic.List[object]
$script:Tolerees = New-Object System.Collections.Generic.List[object]
$script:Avertissements = New-Object System.Collections.Generic.List[string]
$script:Vus = @{}
$script:DossiersIgnores = 0

function Get-Extrait([string]$t) {
    $t = $t.Trim()
    if ($t.Length -gt 170) { $t = $t.Substring(0, 167) + '...' }
    return $t
}

function Add-Violation([string]$Fichier, [int]$Ligne, [string]$Code, [string]$Regle, [string]$Message, [string]$Motif, [string]$Extrait) {
    $cle = '{0}|{1}|{2}' -f $Fichier, $Ligne, $Code
    if ($script:Vus.ContainsKey($cle)) { return }
    $script:Vus[$cle] = $true
    $script:Violations.Add([pscustomobject]@{
        fichier = $Fichier; ligne = $Ligne; regle = $Regle; code = $Code; message = $Message; motif = $Motif; extrait = (Get-Extrait $Extrait)
    })
}

function Add-Exception([string]$Fichier, [int]$Ligne, [string]$Code, [string]$Regle, [string]$Message, [string]$Motif, [string]$Extrait, [string]$Raison) {
    $cle = '{0}|{1}|{2}' -f $Fichier, $Ligne, $Code
    if ($script:Vus.ContainsKey($cle)) { return }
    $script:Vus[$cle] = $true
    $script:Exceptions.Add([pscustomobject]@{
        fichier = $Fichier; ligne = $Ligne; regle = $Regle; code = $Code; message = $Message; motif = $Motif; raison = $Raison; extrait = (Get-Extrait $Extrait)
    })
}

function Get-TypeFichier([string]$Nom) {
    $n = $Nom.ToLowerInvariant()
    if ($n -eq 'cargo.lock') { return 'lock' }
    if ($n -eq 'pnpm-lock.yaml' -or $n -eq 'yarn.lock' -or $n -eq 'package-lock.json' -or $n -eq 'npm-shrinkwrap.json') { return 'npmlock' }
    if ($n -match '^tauri(\.[a-z0-9_-]+)?\.conf\.json5?$') { return 'tauriconf' }
    if ($n -match '\.rs$') { return 'rust' }
    if ($n -match '\.toml$') { return 'cargo' }
    if ($n -match '\.(ts|tsx|mts|cts|js|jsx|mjs|cjs|vue|svelte)$') { return 'web' }
    if ($n -match '\.html?$') { return 'html' }
    if ($n -match '\.json5?$') { return 'json' }
    if ($n -match '\.(ps1|psm1|psd1)$') { return 'ps' }
    if ($n -match '\.(bat|cmd)$') { return 'cmd' }
    if ($n -match '\.(manifest|xml|rc)$') { return 'manifest' }
    # Installateur NSIS (outils\installateur) : les regles de toutes les sources s'y appliquent.
    if ($n -match '\.(nsi|nsh)$') { return 'nsis' }
    if ($n -match '\.ya?ml$') { return 'yaml' }
    return $null
}

function Test-TypeRegle($r, [string]$Type) {
    if ($r.Types -contains '*') { return ($Type -ne 'lock' -and $Type -ne 'npmlock') }
    return ($r.Types -contains $Type)
}

function Get-Prop($Objet, [string]$Nom) {
    if ($null -eq $Objet) { return $null }
    $p = $Objet.PSObject.Properties[$Nom]
    if ($null -eq $p) { return $null }
    return $p.Value
}

# Constat d'une regle de ligne : violation ou exception selon la marque, la cle JSON et la regle.
function Register-Constat($r, [string]$Fichier, [string]$Type, [int]$Ligne, [string]$Motif, [string]$Extrait, [string[]]$LignesTestees, [int]$Index = -1) {
    $marque = $false
    foreach ($l in $LignesTestees) { if ($ReMarque.IsMatch($l)) { $marque = $true } }
    $estJson = ($Type -eq 'json' -or $Type -eq 'tauriconf')
    $message = $r.Titre
    if ($r.Exceptable -and $marque) {
        Add-Exception $Fichier $Ligne $r.Code $r.Regle $message $Motif $Extrait 'marque jlvi-securite: lecture seule'
        return
    }
    if ($r.Exceptable -and $Type -eq 'html') {
        Add-Exception $Fichier $Ligne $r.Code $r.Regle $message $Motif $Extrait 'HTML : texte affiche, rien d execute'
        return
    }
    if ($r.Exceptable -and $estJson -and $r.Json -eq 'cles') {
        foreach ($l in $LignesTestees) {
            if ($ReCleLectureJson.IsMatch($l)) {
                Add-Exception $Fichier $Ligne $r.Code $r.Regle $message $Motif $Extrait 'JSON : cle de lecture sur la ligne'
                return
            }
        }
        # Mention au milieu d'une phrase (la chaine JSON contient un blanc avant le chemin) : c'est du texte.
        # Un chemin qui commence la chaine (valeur d'une autre cle) reste une violation.
        $l0 = $LignesTestees[0]
        if ($Index -gt 0 -and $Index -le $l0.Length -and -not ($Motif.StartsWith('"') -or $Motif.StartsWith("'"))) {
            $avant = $l0.Substring(0, $Index)
            $q = $avant.LastIndexOf('"')
            if ($q -ge 0 -and $avant.Substring($q + 1) -match '\s') {
                Add-Exception $Fichier $Ligne $r.Code $r.Regle $message $Motif $Extrait 'JSON : mention dans un texte, pas une valeur de chemin'
                return
            }
        }
    }
    if ($r.Exceptable -and $Type -eq 'json' -and $r.Json -eq 'tout') {
        Add-Exception $Fichier $Ligne $r.Code $r.Regle $message $Motif $Extrait 'JSON : donnee (texte ou profil explicite), rien d execute'
        return
    }
    if ($marque -and -not $r.Exceptable) {
        $message = $message + ' (marque lecture seule REFUSEE : regle d action, sans exception possible)'
    }
    Add-Violation $Fichier $Ligne $r.Code $r.Regle $message $Motif $Extrait
}

# Vrai si la ligne releve de l'exception du module des mises a jour : regle S4-RESEAU ou S4-MAJ, fichier du module
# (ou la seule ligne permise de jlvi-ui\Cargo.toml), et chaque correspondance de la regle sur la ligne est un nom permis.
function Test-ExceptionMisesAJour($r, [string]$Fichier, [string]$Ligne) {
    if ($CodesMisesAJour -notcontains $r.Code) { return $false }
    if ($Fichier -ieq $CargoMisesAJour) {
        return ($r.Code -eq 'S4-RESEAU' -and $ReLigneCargoMisesAJour.IsMatch($Ligne))
    }
    if (-not $ReModuleMisesAJour.IsMatch($Fichier)) { return $false }
    foreach ($m in $r.Re.Matches($Ligne)) {
        if (-not $ReNomsPermisMisesAJour.IsMatch($m.Value)) { return $false }
    }
    return $true
}

function Test-LignesFichier([string]$Fichier, [string]$Type, [string]$Texte, [string[]]$Lignes) {
    foreach ($r in $script:Regles) {
        if (-not (Test-TypeRegle $r $Type)) { continue }
        if (-not $r.Re.IsMatch($Texte)) { continue }
        if ($null -ne $r.FichierContient -and -not $r.FichierContient.IsMatch($Texte)) { continue }
        for ($i = 0; $i -lt $Lignes.Count; $i++) {
            $m = $r.Re.Match($Lignes[$i])
            if (-not $m.Success) { continue }
            if ($null -eq $r.Suite) {
                if (Test-ExceptionMisesAJour $r $Fichier $Lignes[$i]) {
                    Add-Exception $Fichier ($i + 1) $r.Code $r.Regle $r.Titre $m.Value $Lignes[$i] $RaisonMisesAJour
                    continue
                }
                Register-Constat $r $Fichier $Type ($i + 1) $m.Value $Lignes[$i] @($Lignes[$i]) $m.Index
                continue
            }
            $fin = [Math]::Min($i + $r.Fenetre, $Lignes.Count - 1)
            for ($k = $i; $k -le $fin; $k++) {
                $m2 = $r.Suite.Match($Lignes[$k])
                if ($m2.Success) {
                    $extrait = 'L{0}: {1} | L{2}: {3}' -f ($i + 1), $Lignes[$i].Trim(), ($k + 1), $Lignes[$k].Trim()
                    Register-Constat $r $Fichier $Type ($k + 1) ($m.Value + ' ... ' + $m2.Value) $extrait @($Lignes[$i], $Lignes[$k])
                    break
                }
            }
        }
    }
}

# ---------------------------------------------------------------------------------------------------------
# CSP de tauri.conf.json
# ---------------------------------------------------------------------------------------------------------
function Test-SourceLocale([string]$Source) {
    $s = $Source.Trim().ToLowerInvariant()
    if ($s -eq '') { return $true }
    if ($s.StartsWith("'")) { return $true }   # 'self', 'none', 'unsafe-inline', nonces, empreintes
    if (@('ipc:', 'asset:', 'tauri:', 'data:', 'blob:', 'mediastream:', 'filesystem:') -contains $s) { return $true }
    if ($s -match '^((https?|wss?)://)?(ipc|asset|tauri)\.localhost(:\d+)?/?$') { return $true }
    if ($s -match '^((https?|wss?)://)?(localhost|127\.0\.0\.1|\[::1\])(:(\d+|\*))?(/\S*)?$') { return $true }
    return $false
}

function Test-Csp([string]$Fichier, [int]$Ligne, [string]$Cle, $Valeur) {
    $directives = [ordered]@{}
    if ($Valeur -is [string]) {
        foreach ($part in ($Valeur -split ';')) {
            $tok = @(($part.Trim() -split '\s+') | Where-Object { $_ -ne '' })
            if ($tok.Count -eq 0) { continue }
            $nom = $tok[0].ToLowerInvariant()
            $directives[$nom] = @($tok | Select-Object -Skip 1)
        }
    }
    else {
        foreach ($p in $Valeur.PSObject.Properties) {
            $v = $p.Value
            $srcs = @()
            foreach ($e in @($v)) { $srcs += @(("$e" -split '\s+') | Where-Object { $_ -ne '' }) }
            $directives[$p.Name.ToLowerInvariant()] = $srcs
        }
    }
    $texte = "$Cle"
    if (-not $directives.Contains('default-src')) {
        Add-Violation $Fichier $Ligne 'S4-CSP' 'S4' ("CSP '" + $Cle + "' sans default-src : les directives non citees laissent passer toute origine distante") 'default-src absent' $texte
    }
    $ignorees = @('sandbox', 'trusted-types', 'require-trusted-types-for', 'upgrade-insecure-requests', 'block-all-mixed-content', 'plugin-types', 'referrer', 'require-sri-for', 'report-to')
    foreach ($nom in $directives.Keys) {
        if ($ignorees -contains $nom) { continue }
        foreach ($src in $directives[$nom]) {
            if (-not (Test-SourceLocale $src)) {
                $cleV = '{0}|{1}|S4-CSP|{2}|{3}' -f $Fichier, $Ligne, $nom, $src
                if ($script:Vus.ContainsKey($cleV)) { continue }
                $script:Vus[$cleV] = $true
                $script:Violations.Add([pscustomobject]@{
                    fichier = $Fichier; ligne = $Ligne; regle = 'S4'; code = 'S4-CSP'
                    message = ("CSP '" + $Cle + "' : la directive " + $nom + " autorise l origine distante " + $src)
                    motif = $src; extrait = (Get-Extrait ($nom + ' ' + ($directives[$nom] -join ' ')))
                })
            }
        }
    }
}

function Test-TauriConf([string]$Fichier, [string]$Nom, [string]$Texte, [string[]]$Lignes) {
    $principal = ($Nom -match '^tauri\.conf\.json5?$')
    $json = $null
    try { $json = $Texte | ConvertFrom-Json } catch { $json = $null }
    $sec = $null
    if ($null -ne $json) {
        $sec = Get-Prop (Get-Prop $json 'app') 'security'
        if ($null -eq $sec) { $sec = Get-Prop (Get-Prop $json 'tauri') 'security' }
    }
    foreach ($cle in @('csp', 'devCsp')) {
        $ligne = 1
        for ($i = 0; $i -lt $Lignes.Count; $i++) {
            if ($Lignes[$i] -match ('"' + $cle + '"\s*:')) { $ligne = $i + 1; break }
        }
        $present = $false
        $valeur = $null
        if ($null -ne $json) {
            if ($null -ne $sec -and $null -ne $sec.PSObject.Properties[$cle]) { $present = $true; $valeur = $sec.$cle }
        }
        else {
            $m = [regex]::Match($Texte, '"' + $cle + '"\s*:\s*(?:"((?:[^"\\]|\\.)*)"|(null)|(\{))')
            if ($m.Success) {
                $present = $true
                if ($m.Groups[1].Success) { $valeur = $m.Groups[1].Value }
                elseif ($m.Groups[3].Success) {
                    Add-Violation $Fichier $ligne 'S4-CSP' 'S4' ("CSP '" + $cle + "' illisible (objet dans un fichier JSON non strict) : a relire") $cle $Lignes[$ligne - 1]
                    continue
                }
            }
        }
        if ($cle -eq 'csp' -and $principal -and (-not $present -or $null -eq $valeur)) {
            Add-Violation $Fichier $ligne 'S4-CSP' 'S4' 'CSP absente ou nulle : la WebView peut joindre toute origine distante' 'csp absente' $Lignes[$ligne - 1]
            continue
        }
        if ($null -ne $valeur) { Test-Csp $Fichier $ligne $cle $valeur }
    }
}

# ---------------------------------------------------------------------------------------------------------
# Cargo.lock : graphe des dependances
# ---------------------------------------------------------------------------------------------------------
function Get-NomNormal([string]$n) { return $n.ToLowerInvariant().Replace('_', '-') }

function Test-CargoLock([string]$Fichier, [string[]]$Lignes) {
    $paquets = New-Object System.Collections.Generic.List[object]
    $cur = $null
    $dansDeps = $false
    for ($i = 0; $i -lt $Lignes.Count; $i++) {
        $l = $Lignes[$i]
        if ($l -match '^\[\[package\]\]') {
            $cur = [pscustomobject]@{ Nom = ''; Version = ''; Ligne = 0; Deps = (New-Object System.Collections.Generic.List[string]) }
            $paquets.Add($cur)
            $dansDeps = $false
            continue
        }
        if ($l -match '^\[') { $cur = $null; $dansDeps = $false; continue }
        if ($null -eq $cur) { continue }
        if ($dansDeps) {
            if ($l -match '^\s*\]') { $dansDeps = $false }
            elseif ($l -match '^\s*"([^"]+)"') { $cur.Deps.Add($Matches[1]) }
            continue
        }
        if ($l -match '^name\s*=\s*"([^"]+)"') { $cur.Nom = $Matches[1]; $cur.Ligne = $i + 1 }
        elseif ($l -match '^version\s*=\s*"([^"]+)"') { $cur.Version = $Matches[1] }
        elseif ($l -match '^dependencies\s*=\s*\[\s*$') { $dansDeps = $true }
        elseif ($l -match '^dependencies\s*=\s*\[(.*)\]\s*$') {
            foreach ($mm in [regex]::Matches($Matches[1], '"([^"]+)"')) { $cur.Deps.Add($mm.Groups[1].Value) }
        }
    }
    $parCle = @{}
    $parNom = @{}
    foreach ($p in $paquets) {
        $cle = $p.Nom + ' ' + $p.Version
        $parCle[$cle] = $p
        if (-not $parNom.ContainsKey($p.Nom)) { $parNom[$p.Nom] = New-Object System.Collections.Generic.List[string] }
        $parNom[$p.Nom].Add($cle)
    }
    $parents = @{}
    foreach ($p in $paquets) {
        $clePere = $p.Nom + ' ' + $p.Version
        foreach ($d in $p.Deps) {
            $morceaux = @($d -split ' ')
            $cleFils = $null
            if ($morceaux.Count -ge 2) { $cleFils = $morceaux[0] + ' ' + $morceaux[1] }
            elseif ($parNom.ContainsKey($morceaux[0]) -and $parNom[$morceaux[0]].Count -eq 1) { $cleFils = $parNom[$morceaux[0]][0] }
            if ($null -eq $cleFils) { continue }
            if (-not $parents.ContainsKey($cleFils)) { $parents[$cleFils] = New-Object System.Collections.Generic.List[string] }
            $parents[$cleFils].Add($clePere)
        }
    }
    $interdits = @($paquets | Where-Object { $CratesLock.ContainsKey((Get-NomNormal $_.Nom)) })
    $tolere = @{}
    foreach ($p in $interdits) { $tolere[$p.Nom + ' ' + $p.Version] = $true }
    $porteurs = @($PorteursToleres | ForEach-Object { Get-NomNormal $_ })
    do {
        $change = $false
        foreach ($p in $interdits) {
            $cle = $p.Nom + ' ' + $p.Version
            if (-not $tolere[$cle]) { continue }
            $ok = $parents.ContainsKey($cle) -and $parents[$cle].Count -gt 0
            if ($ok) {
                foreach ($q in $parents[$cle]) {
                    $nomQ = ($q -split ' ')[0]
                    if ($porteurs -contains (Get-NomNormal $nomQ)) { continue }
                    if ($tolere.ContainsKey($q) -and $tolere[$q]) { continue }
                    $ok = $false
                    break
                }
            }
            if (-not $ok) { $tolere[$cle] = $false; $change = $true }
        }
    } while ($change)
    foreach ($p in $interdits) {
        $cle = $p.Nom + ' ' + $p.Version
        $info = $CratesLock[(Get-NomNormal $p.Nom)]
        $peres = '(aucune : crate racine)'
        if ($parents.ContainsKey($cle)) { $peres = ($parents[$cle] | Sort-Object -Unique) -join ', ' }
        if ($tolere[$cle]) {
            $script:Tolerees.Add([pscustomobject]@{ fichier = $Fichier; ligne = $p.Ligne; crate = $p.Nom; version = $p.Version; tiree_par = $peres })
        }
        else {
            Add-Violation $Fichier $p.Ligne $info.Code $info.Regle ($info.Titre + ' : ' + $cle + ' (tiree par : ' + $peres + ')') $p.Nom ('name = "' + $p.Nom + '"  version ' + $p.Version)
        }
    }
}

# ---------------------------------------------------------------------------------------------------------
# Parcours
# ---------------------------------------------------------------------------------------------------------
if (-not $Racine) { $Racine = Split-Path -Parent $PSScriptRoot }
if (-not (Test-Path -LiteralPath $Racine -PathType Container)) {
    Write-Host ('ERREUR : dossier introuvable : ' + $Racine)
    exit 2
}
$RacineAbs = (Resolve-Path -LiteralPath $Racine).ProviderPath.TrimEnd('\', '/')

$Exclus = @{}
foreach ($x in @($PSCommandPath, (Join-Path $PSScriptRoot 'tester-verifier-securite.ps1'))) {
    if ($x) { $Exclus[[System.IO.Path]::GetFullPath($x).ToLowerInvariant()] = $true }
}

function Get-Relatif([string]$Plein) {
    if ($Plein.Length -gt $RacineAbs.Length -and $Plein.StartsWith($RacineAbs, [System.StringComparison]::OrdinalIgnoreCase)) {
        return $Plein.Substring($RacineAbs.Length).TrimStart('\', '/')
    }
    return $Plein
}

$fichiers = New-Object System.Collections.Generic.List[System.IO.FileInfo]
$fichiersExclus = New-Object System.Collections.Generic.List[string]
$pile = New-Object System.Collections.Generic.Stack[System.IO.DirectoryInfo]
$pile.Push((New-Object System.IO.DirectoryInfo $RacineAbs))
while ($pile.Count -gt 0) {
    $d = $pile.Pop()
    try { $sousDossiers = $d.GetDirectories(); $contenu = $d.GetFiles() }
    catch { $script:Avertissements.Add('dossier illisible : ' + (Get-Relatif $d.FullName)); continue }
    foreach ($e in $sousDossiers) {
        if ($DossiersExclus -contains $e.Name) { $script:DossiersIgnores++; continue }
        if ($e.Name -eq 'schemas' -and $e.Parent.Name -eq 'gen') { $script:DossiersIgnores++; continue }
        if (($e.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            $script:Avertissements.Add('jonction ou lien de dossier non suivi : ' + (Get-Relatif $e.FullName))
            continue
        }
        $pile.Push($e)
    }
    foreach ($f in $contenu) {
        if ($null -eq (Get-TypeFichier $f.Name)) { continue }
        if ($Exclus.ContainsKey($f.FullName.ToLowerInvariant())) { $fichiersExclus.Add((Get-Relatif $f.FullName)); continue }
        $fichiers.Add($f)
    }
}

$nbLus = 0
foreach ($f in $fichiers) {
    $rel = Get-Relatif $f.FullName
    $type = Get-TypeFichier $f.Name
    if ($f.Length -gt $TailleMaxOctets) { $script:Avertissements.Add('fichier trop gros, non lu : ' + $rel); continue }
    try { $texte = [System.IO.File]::ReadAllText($f.FullName, [System.Text.Encoding]::UTF8) }
    catch { $script:Avertissements.Add('fichier illisible : ' + $rel); continue }
    $nbLus++
    $lignes = @($texte -split "\r?\n")
    if ($f.Name -match 'updater' -and $type -ne 'lock' -and $type -ne 'npmlock') {
        Add-Violation $rel 1 'S4-MAJ' 'S4' 'mise a jour automatique (nom du fichier)' $f.Name $f.Name
    }
    if ($type -eq 'lock') { Test-CargoLock $rel $lignes; continue }
    if ($type -eq 'tauriconf') { Test-TauriConf $rel $f.Name $texte $lignes }
    Test-LignesFichier $rel $type $texte $lignes
}

# ---------------------------------------------------------------------------------------------------------
# Sortie
# ---------------------------------------------------------------------------------------------------------
$ordreRegles = @('S1', 'S2', 'S3', 'S4', 'S5', 'S7', 'S12')
function Get-RangRegle([string]$r) { $k = [array]::IndexOf($ordreRegles, $r); if ($k -lt 0) { return 99 }; return $k }

$violTriees = @($script:Violations | Sort-Object @{ Expression = { Get-RangRegle $_.regle } }, code, fichier, ligne)
$excTriees = @($script:Exceptions | Sort-Object fichier, ligne, code)

Write-Host 'verifier-securite.ps1 - controle de securite du lanceur JLVI (T06)'
Write-Host ('Racine         : ' + $RacineAbs)
Write-Host ('Fichiers lus   : {0}   (dossiers ignores : {1} ; fichiers exclus : {2})' -f $nbLus, $script:DossiersIgnores, $fichiersExclus.Count)
foreach ($x in $fichiersExclus) { Write-Host ('  exclu (le controle lui-meme) : ' + $x) }
foreach ($a in $script:Avertissements) { Write-Host ('  AVERTISSEMENT : ' + $a) }

if (-not $Silencieux) {
    if ($violTriees.Count -gt 0) {
        Write-Host ''
        Write-Host ('VIOLATIONS : ' + $violTriees.Count)
        $regleCourante = ''
        foreach ($v in $violTriees) {
            if ($v.regle -ne $regleCourante) { $regleCourante = $v.regle; Write-Host ('-- regle ' + $v.regle) }
            Write-Host ('  [{0}] {1}:{2}  {3}  (motif : {4})' -f $v.code, $v.fichier, $v.ligne, $v.message, $v.motif)
            Write-Host ('        > ' + $v.extrait)
        }
    }
    if ($excTriees.Count -gt 0) {
        Write-Host ''
        Write-Host ('EXCEPTIONS ACCEPTEES : ' + $excTriees.Count)
        foreach ($e in $excTriees) {
            Write-Host ('  [{0}] {1}:{2}  {3}  -- {4}' -f $e.code, $e.fichier, $e.ligne, $e.message, $e.raison)
            Write-Host ('        > ' + $e.extrait)
        }
    }
    if ($script:Tolerees.Count -gt 0) {
        Write-Host ''
        Write-Host ('CRATES RESEAU TOLEREES (tirees seulement par ' + ($PorteursToleres -join ', ') + ', jamais utilisees par notre code) : ' + $script:Tolerees.Count)
        foreach ($t in $script:Tolerees) {
            Write-Host ('  {0}:{1}  {2} {3}  (tiree par : {4})' -f $t.fichier, $t.ligne, $t.crate, $t.version, $t.tiree_par)
        }
    }
}

$bilan = @()
foreach ($g in @($violTriees | Group-Object regle)) { $bilan += ('{0}={1}' -f $g.Name, $g.Count) }
Write-Host ''
if ($bilan.Count -gt 0) { Write-Host ('Bilan par regle : ' + ($bilan -join '  ')) }
Write-Host ('Exceptions : {0}   crates tolerees : {1}' -f $excTriees.Count, $script:Tolerees.Count)

$code = 0
if ($violTriees.Count -gt 0) {
    $code = 1
    Write-Host ('RESULTAT : ECHEC - {0} violation(s)' -f $violTriees.Count)
}
else {
    Write-Host 'RESULTAT : OK - aucune violation'
}

if ($Rapport) {
    $objet = [pscustomobject]@{
        racine          = $RacineAbs
        date            = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss')
        resultat        = $(if ($code -eq 0) { 'OK' } else { 'ECHEC' })
        fichiers_lus    = $nbLus
        fichiers_exclus = @($fichiersExclus.ToArray())
        avertissements  = @($script:Avertissements.ToArray())
        violations      = @($violTriees)
        exceptions      = @($excTriees)
        tolerees        = @($script:Tolerees.ToArray())
    }
    $json = $objet | ConvertTo-Json -Depth 5
    [System.IO.File]::WriteAllText($Rapport, $json, (New-Object System.Text.UTF8Encoding $false))
}

exit $code
