# tester-empaqueter-version.ps1 - empaqueter-version.ps1 on throwaway folders of %TEMP% (12/12), without network or
# compilation: makensis is replaced by a fake (a script that records its arguments and writes a fake installer). The
# installer is never really built nor run. Checks:
#   1. without makensis: the zip (the five entries in order, identical to the files, then jlvi-portable.txt,
#      identical to outils\jlvi-portable.txt) and SHA256SUMS.txt (one line, sha256sum format, LF endings, ASCII);
#      with -ExigerInstallateur: refusal, and nothing is left;
#   2. with the fake makensis: its arguments (four-number version, UTF8, jlvi.nsi script), the two generated lists
#      (File then Delete of "$INSTDIR\<file>" for the five files, nothing else: never the portable mode marker),
#      SHA256SUMS.txt with two right lines;
#      a failing makensis leaves no zip, no installer and no SHA256SUMS.txt;
#   3. same content, same zip (two folders give the same hash);
#   4. refusals: extra file, malformed identifier, version or date;
#   5. the NSIS script itself (read only): per user, never administrator, nothing downloaded or run, no write to the
#      machine registry, uninstall limited to the closed list (no RMDir /r, no Delete outside $INSTDIR and the
#      shortcuts), refusal of the game folder, of the data root and of a portable copy, the portable mode marker
#      never created; the marker itself (UTF-8 without BOM, says where the data go);
#   6. construire-version.ps1 calls empaqueter-version.ps1 and takes -DepotPublic.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-empaqueter-version.ps1
param([string]$Script = (Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'empaqueter-version.ps1'))
$ErrorActionPreference = 'Stop'
$outils = Split-Path -Parent $MyInvocation.MyCommand.Path
$echecs = New-Object System.Collections.Generic.List[string]
$utf8 = New-Object System.Text.UTF8Encoding $false
$FICHIERS = @('jlvi-lanceur.exe', 'jlvi-launcher.exe', 'LICENSE', 'version.txt', 'empreintes-sha256.txt')
$MARQUEUR = 'jlvi-portable.txt'
$sourceMarqueur = Join-Path $outils $MARQUEUR
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

$racineTemp = Join-Path ([IO.Path]::GetTempPath()) ('jlvi-ev-' + [guid]::NewGuid().ToString('N').Substring(0, 6))
New-Item -ItemType Directory -Force $racineTemp | Out-Null
$trace = Join-Path $racineTemp 'trace'
New-Item -ItemType Directory -Force $trace | Out-Null
$env:JLVI_TEST_TRACE = $trace

function Sha([string]$f) { return (Get-FileHash -LiteralPath $f -Algorithm SHA256).Hash.ToLowerInvariant() }

# Dossier de version inventee : les cinq fichiers, contenus fixes.
function Nouvelle-Version([string]$nom) {
    $d = Join-Path $racineTemp $nom
    New-Item -ItemType Directory -Force $d | Out-Null
    foreach ($f in $FICHIERS) { [IO.File]::WriteAllText((Join-Path $d $f), "contenu de $f`n", $utf8) }
    return $d
}

function Lancer([string[]]$arguments) {
    $ancien = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $sortie = & powershell -NoProfile -ExecutionPolicy Bypass -File $Script @arguments 2>&1 | Out-String; $code = $LASTEXITCODE }
    finally { $ErrorActionPreference = $ancien }
    return @{ Code = $code; Sortie = $sortie }
}

function Base([string]$d) { return @('-Dossier', $d, '-Identifiant', 'v0.2.0-2026-12-12', '-Version', '0.2.0', '-DateCommit', '2026-12-12') }

# Faux makensis : note ses arguments, recopie les deux listes generees, ecrit /DSORTIE ; code JLVI_TEST_CODE.
$fauxMakensis = Join-Path $racineTemp 'faux-makensis.ps1'
[IO.File]::WriteAllText($fauxMakensis, @'
$t = $env:JLVI_TEST_TRACE
Set-Content -LiteralPath (Join-Path $t 'makensis-arguments.txt') -Value $args -Encoding UTF8
foreach ($a in $args) {
    if ($a -like '/DINSTALLES=*') { Copy-Item -LiteralPath $a.Substring(12) -Destination (Join-Path $t 'installes.nsh') }
    if ($a -like '/DDESINSTALLES=*') { Copy-Item -LiteralPath $a.Substring(15) -Destination (Join-Path $t 'desinstalles.nsh') }
}
if ($env:JLVI_TEST_CODE -and $env:JLVI_TEST_CODE -ne '0') { exit [int]$env:JLVI_TEST_CODE }
foreach ($a in $args) { if ($a -like '/DSORTIE=*') { [IO.File]::WriteAllText($a.Substring(9), 'faux installateur') } }
exit 0
'@, $utf8)
$absent = Join-Path $racineTemp 'aucun-makensis.exe'

try {
    # ----- 1. sans makensis -------------------------------------------------------------------------------------------
    $d = Nouvelle-Version 'sans'
    $r = Lancer ((Base $d) + @('-Makensis', $absent))
    if ($r.Code -ne 0) { $echecs.Add("sans makensis : code $($r.Code) : $($r.Sortie)") }
    if ($r.Sortie -notmatch 'installateur non construit : makensis\.exe introuvable') { $echecs.Add('sans makensis : absence non dite') }
    $zip = Join-Path $d 'JLVI-v0.2.0-2026-12-12-win64.zip'
    if (-not (Test-Path -LiteralPath $zip)) { $echecs.Add('sans makensis : zip absent') }
    else {
        $a = [IO.Compression.ZipFile]::OpenRead($zip)
        try {
            $noms = @($a.Entries | ForEach-Object { $_.FullName })
            if (($noms -join '|') -ne (@($FICHIERS + $MARQUEUR) -join '|')) { $echecs.Add("zip : entrees $($noms -join ', ')") }
            foreach ($e in $a.Entries) {
                $lu = New-Object IO.StreamReader($e.Open())
                try { $texte = $lu.ReadToEnd() } finally { $lu.Dispose() }
                $voulu = if ($e.FullName -eq $MARQUEUR) { [IO.File]::ReadAllText($sourceMarqueur, $utf8) } else { "contenu de $($e.FullName)`n" }
                if ($texte -cne $voulu) { $echecs.Add("zip : contenu de $($e.FullName)") }
                if ($e.LastWriteTime.Year -ne 2026 -or $e.LastWriteTime.Month -ne 12 -or $e.LastWriteTime.Day -ne 12) { $echecs.Add("zip : date de $($e.FullName)") }
            }
        } finally { $a.Dispose() }
    }
    $sommes = Join-Path $d 'SHA256SUMS.txt'
    if (-not (Test-Path -LiteralPath $sommes)) { $echecs.Add('sans makensis : SHA256SUMS.txt absent') }
    else {
        $octets = [IO.File]::ReadAllBytes($sommes)
        if (@($octets | Where-Object { $_ -gt 127 -or $_ -eq 13 }).Count) { $echecs.Add('SHA256SUMS.txt : pas en ASCII avec fins LF') }
        $attendu = "$(Sha $zip)  JLVI-v0.2.0-2026-12-12-win64.zip`n"
        if ([Text.Encoding]::ASCII.GetString($octets) -cne $attendu) { $echecs.Add("SHA256SUMS.txt (sans installateur) : $([Text.Encoding]::ASCII.GetString($octets))") }
    }
    if (Test-Path -LiteralPath (Join-Path $d 'JLVI-v0.2.0-2026-12-12-setup.exe')) { $echecs.Add('sans makensis : un installateur existe') }

    $d = Nouvelle-Version 'exige'
    $r = Lancer ((Base $d) + @('-Makensis', $absent, '-ExigerInstallateur'))
    if ($r.Code -ne 1) { $echecs.Add("installateur exige sans makensis : code $($r.Code), attendu 1") }
    $restes = @(Get-ChildItem -LiteralPath $d | Where-Object { $FICHIERS -notcontains $_.Name })
    if ($restes.Count) { $echecs.Add("installateur exige sans makensis : restes $($restes.Name -join ', ')") }

    # ----- 2. avec le faux makensis -----------------------------------------------------------------------------------
    $d = Nouvelle-Version 'avec'
    $r = Lancer ((Base $d) + @('-Makensis', $fauxMakensis))
    if ($r.Code -ne 0) { $echecs.Add("faux makensis : code $($r.Code) : $($r.Sortie)") }
    $setup = Join-Path $d 'JLVI-v0.2.0-2026-12-12-setup.exe'
    $zip = Join-Path $d 'JLVI-v0.2.0-2026-12-12-win64.zip'
    if (-not (Test-Path -LiteralPath $setup)) { $echecs.Add('faux makensis : installateur absent') }
    else {
        $lignes = @([IO.File]::ReadAllText((Join-Path $d 'SHA256SUMS.txt')) -split "`n" | Where-Object { $_ })
        $voulues = @("$(Sha $zip)  JLVI-v0.2.0-2026-12-12-win64.zip", "$(Sha $setup)  JLVI-v0.2.0-2026-12-12-setup.exe")
        if (($lignes -join '|') -cne ($voulues -join '|')) { $echecs.Add("SHA256SUMS.txt (avec installateur) : $($lignes -join ' / ')") }
        foreach ($l in $lignes) { if ($l -notmatch '^[0-9a-f]{64}  [A-Za-z0-9._-]+$') { $echecs.Add("SHA256SUMS.txt : ligne mal formee $l") } }
    }
    $argsNsis = @(Get-Content -LiteralPath (Join-Path $trace "makensis-arguments.txt") -Encoding UTF8)
    foreach ($voulu in @('/V2', '/INPUTCHARSET', 'UTF8', '/DVERSION=v0.2.0-2026-12-12', '/DVERSION_NUM=0.2.0.0')) {
        if ($argsNsis -notcontains $voulu) { $echecs.Add("faux makensis : argument $voulu absent") }
    }
    if (($argsNsis | Select-Object -Last 1) -notlike '*\outils\installateur\jlvi.nsi') { $echecs.Add('faux makensis : jlvi.nsi pas en dernier argument') }
    if (-not @($argsNsis | Where-Object { $_ -like '/DICONE=*\jlvi-ui\icons\icon.ico' }).Count) { $echecs.Add('faux makensis : icone absente') }
    $installes = @(Get-Content -LiteralPath (Join-Path $trace 'installes.nsh') | Where-Object { $_ })
    $voulues = @($FICHIERS | ForEach-Object { 'File "' + (Join-Path $d $_) + '"' })
    if (($installes -join '|') -cne ($voulues -join '|')) { $echecs.Add("fichiers-installes.nsh : $($installes -join ' / ')") }
    if (($installes -join '|') -match 'portable') { $echecs.Add('fichiers-installes.nsh : le marqueur du mode portable serait installe') }
    $desinstalles = @(Get-Content -LiteralPath (Join-Path $trace 'desinstalles.nsh') | Where-Object { $_ })
    $voulues = @($FICHIERS | ForEach-Object { 'Delete "$INSTDIR\' + $_ + '"' })
    if (($desinstalles -join '|') -cne ($voulues -join '|')) { $echecs.Add("fichiers-desinstalles.nsh : $($desinstalles -join ' / ')") }

    $d = Nouvelle-Version 'echec-nsis'
    $env:JLVI_TEST_CODE = '3'
    try { $r = Lancer ((Base $d) + @('-Makensis', $fauxMakensis)) } finally { $env:JLVI_TEST_CODE = '' }
    if ($r.Code -ne 1) { $echecs.Add("makensis en echec : code $($r.Code), attendu 1") }
    $restes = @(Get-ChildItem -LiteralPath $d | Where-Object { $FICHIERS -notcontains $_.Name })
    if ($restes.Count) { $echecs.Add("makensis en echec : restes $($restes.Name -join ', ')") }

    # ----- 3. meme contenu, meme zip -----------------------------------------------------------------------------------
    $d1 = Nouvelle-Version 'fixe-1'; $d2 = Nouvelle-Version 'fixe-2'
    foreach ($x in @($d1, $d2)) { $null = Lancer ((Base $x) + @('-SansInstallateur')) }
    if ((Sha (Join-Path $d1 'JLVI-v0.2.0-2026-12-12-win64.zip')) -ne (Sha (Join-Path $d2 'JLVI-v0.2.0-2026-12-12-win64.zip'))) {
        $echecs.Add('meme contenu : deux zip differents')
    }

    # ----- 4. refus -----------------------------------------------------------------------------------------------------
    $d = Nouvelle-Version 'en-trop'
    [IO.File]::WriteAllText((Join-Path $d 'sauvegarde.bin'), 'x')
    $r = Lancer ((Base $d) + @('-SansInstallateur'))
    if ($r.Code -ne 1 -or $r.Sortie -notmatch 'exactement') { $echecs.Add("fichier en trop : code $($r.Code)") }
    foreach ($cas in @(@('-Identifiant', 'v0.2 0'), @('-Version', '0.2'), @('-DateCommit', '12/12/2026'))) {
        $d = Nouvelle-Version ('mal-' + [guid]::NewGuid().ToString('N').Substring(0, 4))
        $a = Base $d
        $i = [array]::IndexOf($a, $cas[0]); $a[$i + 1] = $cas[1]
        $r = Lancer ($a + @('-SansInstallateur'))
        if ($r.Code -ne 1) { $echecs.Add("$($cas[0]) $($cas[1]) : code $($r.Code), attendu 1") }
        if (@(Get-ChildItem -LiteralPath $d).Count -ne $FICHIERS.Count) { $echecs.Add("$($cas[0]) $($cas[1]) : un paquet a ete ecrit") }
    }

    # ----- 5. le script NSIS (lecture seule) --------------------------------------------------------------------------
    $nsi = [IO.File]::ReadAllText((Join-Path $outils 'installateur\jlvi.nsi'), [Text.Encoding]::UTF8)
    $code = ($nsi -split "`r?`n" | ForEach-Object { ($_ -replace '^\s*;.*$', '') }) -join "`n"
    foreach ($voulu in @('RequestExecutionLevel user', 'InstallDir "$LOCALAPPDATA\Programs\JLVI"', '!include "${INSTALLES}"', '!include "${DESINSTALLES}"',
            'Function .onVerifyInstDir', '"$INSTDIR\jlvi.json"', 'game_scarlett_master.exe', 'RMDir "$INSTDIR"', 'Function un.onUninstSuccess',
            '!define MARQUEUR_PORTABLE "jlvi-portable.txt"', '${FileExists} "$INSTDIR\${MARQUEUR_PORTABLE}"', '"$(TXT_PORTABLE)"')) {
        if (-not $code.Contains($voulu)) { $echecs.Add("jlvi.nsi : $voulu absent") }
    }
    $interdits = @(
        @('RequestExecutionLevel\s+(admin|highest)', 'elevation'), @('(?i)' + 'run' + 'as', 'elevation'), @('(?i)UserInfo', 'droits'),
        @('(?i)\bRMDir\s+/r', 'suppression recursive'), @('(?i)\b(WriteReg\w+|DeleteReg\w+)\s+' + 'HK' + 'LM', 'ecriture dans le registre de la machine'),
        @('(?i)\b(NSISdl|inetc|INetLoad|download)\b', 'telechargement'), @('(?i)\b(ExecWait|ExecShell|nsExec|Exec)\b', 'programme lance'),
        @('(?i)\$LOCALAPPDATA\\JLVI\b', 'racine des donnees de JLVI'), @('(?i)\$PROFILE', 'profil de l''utilisateur'),
        @('(?im)^\s*(File|FileOpen|FileWrite\w*|CopyFiles|Rename)\b.*(MARQUEUR_PORTABLE|jlvi-portable)', 'marqueur du mode portable cree')
    )
    # Deux controles du dossier (.onVerifyInstDir, puis la section, pour une installation silencieuse).
    if (([regex]::Matches($code, [regex]::Escape('${FileExists} "$INSTDIR\${MARQUEUR_PORTABLE}"'))).Count -ne 2) {
        $echecs.Add('jlvi.nsi : la copie portable doit etre refusee deux fois (.onVerifyInstDir et section)')
    }
    # Le marqueur : UTF-8 sans BOM, il dit ou vont les donnees et comment en sortir.
    $octetsMarqueur = [IO.File]::ReadAllBytes($sourceMarqueur)
    if ($octetsMarqueur.Length -ge 3 -and $octetsMarqueur[0] -eq 0xEF -and $octetsMarqueur[1] -eq 0xBB -and $octetsMarqueur[2] -eq 0xBF) { $echecs.Add("$MARQUEUR : BOM") }
    $texteMarqueur = [IO.File]::ReadAllText($sourceMarqueur, $utf8)
    foreach ($voulu in @('donnees', '%LOCALAPPDATA%\JLVI', 'jlvi-lanceur.exe', 'jlvi-launcher.exe')) {
        if (-not $texteMarqueur.Contains($voulu)) { $echecs.Add("$MARQUEUR : $voulu absent") }
    }
    foreach ($x in $interdits) { if ($code -match $x[0]) { $echecs.Add("jlvi.nsi : $($x[1]) ($($Matches[0]))") } }
    foreach ($l in ($code -split "`n")) {
        if ($l -match '^\s*(Delete|RMDir)\s+(\S+)') {
            $cible = $Matches[2].Trim('"')
            if ($cible -notmatch '^\$(INSTDIR|DESKTOP\\\$\{NOM\}\.lnk|SMPROGRAMS\\\$\{NOM\})') { $echecs.Add("jlvi.nsi : $($Matches[1]) hors du dossier installe : $cible") }
        }
    }

    # ----- 6. construire-version.ps1 ----------------------------------------------------------------------------------
    $cv = [IO.File]::ReadAllText((Join-Path $outils 'construire-version.ps1'), [Text.Encoding]::UTF8)
    foreach ($voulu in @('empaqueter-version.ps1', '[string]$DepotPublic', 'JLVI_DEPOT_PUBLIC')) {
        if (-not $cv.Contains($voulu)) { $echecs.Add("construire-version.ps1 : $voulu absent") }
    }
} finally {
    Remove-Item -LiteralPath $racineTemp -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item Env:\JLVI_TEST_TRACE -ErrorAction SilentlyContinue
    Remove-Item Env:\JLVI_TEST_CODE -ErrorAction SilentlyContinue
}

if ($echecs.Count) {
    foreach ($e in $echecs) { Write-Host "ECHEC : $e" }
    Write-Host "RESULTAT DU TEST : ECHEC ($($echecs.Count))"
    exit 1
}
Write-Host 'RESULTAT DU TEST : OK - zip, installateur (faux makensis), SHA256SUMS.txt et script NSIS controles'
exit 0
