# empaqueter-version.ps1 - publishable packages of a JLVI release (12/12), from the folder construire-version.ps1 has
# just written (jlvi-launcher.exe, jlvi-lanceur.exe, LICENSE, version.txt, empreintes-sha256.txt). Adds to that same
# folder, and nothing else:
#   JLVI-<identifier>-win64.zip      the five files, then jlvi-portable.txt (portable mode marker, copied from
#                                    outils\jlvi-portable.txt: the unzipped JLVI keeps its data in "donnees" next to
#                                    its executables, see jlvi_core::portable), in a fixed order, dates set to the
#                                    commit's (the same content gives the same zip);
#   JLVI-<identifier>-setup.exe      PER-USER Windows installer (NSIS, outils\installateur\jlvi.nsi: never
#                                    administrator, nothing downloaded, uninstalling keeps JLVI's data), only if
#                                    makensis.exe is on this PC; it installs the five files only, never the marker;
#   SHA256SUMS.txt                   "<lowercase sha256><two spaces><name>", one line per package, LF line endings,
#                                    like sha256sum (idea taken from vodka v0.6.0).
# No network access; nothing is installed or run except makensis.exe (which only writes the installer). The installer
# is never run here.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\empaqueter-version.ps1 -Dossier <output> -Identifiant <id>
#       -Version <x.y.z> -DateCommit <YYYY-MM-DD> [-Makensis <makensis.exe>] [-SansInstallateur] [-ExigerInstallateur]
# makensis.exe: -Makensis (that one only), otherwise the JLVI_MAKENSIS variable, otherwise the PATH, otherwise
# %ProgramFiles(x86)%\NSIS and %ProgramFiles%\NSIS. Missing: the installer is not built (said, not hidden); with
# -ExigerInstallateur, refusal.
# Exit codes: 0 packages written, 1 refusal, 2 usage error.
param(
    [string]$Dossier = '',
    [string]$Identifiant = '',
    [string]$Version = '',
    [string]$DateCommit = '',
    [string]$Makensis = '',
    [switch]$SansInstallateur,
    [switch]$ExigerInstallateur
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

# Liste fermee de ce qui est installe et zippe, dans cet ordre.
$FICHIERS = @('jlvi-lanceur.exe', 'jlvi-launcher.exe', 'LICENSE', 'version.txt', 'empreintes-sha256.txt')
# Marqueur du mode portable : dans le zip seulement, apres les cinq fichiers ; jamais installe (jlvi_core::portable).
$MARQUEUR = 'jlvi-portable.txt'
$ENTREES_ZIP = @($FICHIERS + $MARQUEUR)
$outils = Split-Path -Parent $MyInvocation.MyCommand.Path
$sourceMarqueur = Join-Path $outils $MARQUEUR
$nsi = Join-Path $outils 'installateur\jlvi.nsi'
$icone = Join-Path (Split-Path -Parent $outils) 'jlvi-ui\icons\icon.ico'

function Stop-Refus([string]$Message) { Write-Host "  REFUS : $Message"; Write-Host 'RESULTAT : ECHEC - rien de plus n''est publie.'; exit 1 }
function Get-Sha256([string]$Fichier) { return (Get-FileHash -LiteralPath $Fichier -Algorithm SHA256).Hash.ToLowerInvariant() }
function Write-Ascii([string]$Fichier, [string[]]$Lignes, [string]$Fin) {
    [IO.File]::WriteAllText($Fichier, (($Lignes -join $Fin) + $Fin), (New-Object System.Text.ASCIIEncoding))
}

# Un nom de fichier sans chemin ni caractere special : il entre tel quel dans un script NSIS.
function Test-NomSur([string]$Nom) { return ($Nom -match '^[A-Za-z0-9][A-Za-z0-9._-]*$' -and -not $Nom.Contains('..')) }

# -Makensis donne : celui-la seulement (absent, pas d'installateur) ; sinon la recherche ci-dessous.
function Find-Makensis {
    if ($Makensis) {
        if (Test-Path -LiteralPath $Makensis -PathType Leaf) { return (Resolve-Path -LiteralPath $Makensis).ProviderPath }
        return $null
    }
    $candidats = @()
    if ($env:JLVI_MAKENSIS) { $candidats += $env:JLVI_MAKENSIS }
    $commande = Get-Command makensis.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($commande) { $candidats += $commande.Source }
    foreach ($base in @(${env:ProgramFiles(x86)}, $env:ProgramFiles)) {
        if ($base) { $candidats += (Join-Path $base 'NSIS\makensis.exe') }
    }
    foreach ($c in $candidats) { if ($c -and (Test-Path -LiteralPath $c -PathType Leaf)) { return (Resolve-Path -LiteralPath $c).ProviderPath } }
    return $null
}

# ----- parametres ---------------------------------------------------------------------------------------------------
if (-not $Dossier -or -not $Identifiant -or -not $Version -or -not $DateCommit) {
    Write-Host 'ERREUR : -Dossier, -Identifiant, -Version et -DateCommit sont obligatoires.'
    exit 2
}
if ($SansInstallateur -and $ExigerInstallateur) { Write-Host 'ERREUR : -SansInstallateur et -ExigerInstallateur s''excluent.'; exit 2 }
if (-not (Test-Path -LiteralPath $Dossier -PathType Container)) { Write-Host "ERREUR : dossier introuvable : $Dossier"; exit 2 }
$Dossier = (Resolve-Path -LiteralPath $Dossier).ProviderPath.TrimEnd('\')
Write-Host "empaqueter-version.ps1 - paquets de la version $Identifiant"
Write-Host "Dossier : $Dossier"
if (-not (Test-NomSur $Identifiant)) { Stop-Refus "identifiant de version mal forme : $Identifiant" }
if ($Version -notmatch '^(\d{1,5})\.(\d{1,5})\.(\d{1,5})$') { Stop-Refus "version mal formee (x.y.z attendu) : $Version" }
$versionNum = "$Version.0"
$date = [datetime]::MinValue
if (-not [datetime]::TryParseExact($DateCommit, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::None, [ref]$date)) {
    Stop-Refus "date du commit mal formee (AAAA-MM-JJ attendu) : $DateCommit"
}
$nomZip = "JLVI-$Identifiant-win64.zip"
$nomSetup = "JLVI-$Identifiant-setup.exe"
$nomSommes = 'SHA256SUMS.txt'

# ----- le dossier ne contient que la version, sans paquet deja fait ---------------------------------------------------
$presents = @(Get-ChildItem -LiteralPath $Dossier -Force | ForEach-Object { $_.Name } | Sort-Object)
$attendus = @($FICHIERS | Sort-Object)
if (($presents -join '|') -ne ($attendus -join '|')) {
    Stop-Refus "le dossier doit contenir exactement $($FICHIERS -join ', ') (trouve : $($presents -join ', '))"
}
foreach ($f in $FICHIERS) {
    if (-not (Test-NomSur $f)) { Stop-Refus "nom de fichier refuse : $f" }
    if ((Get-Item -LiteralPath (Join-Path $Dossier $f)).Length -le 0) { Stop-Refus "$f est vide" }
}
Write-Host "  ok : les cinq fichiers de la version"
if ($FICHIERS -contains $MARQUEUR) { Stop-Refus "$MARQUEUR ne doit jamais etre installe" }
if (-not (Test-Path -LiteralPath $sourceMarqueur -PathType Leaf) -or (Get-Item -LiteralPath $sourceMarqueur).Length -le 0) {
    Stop-Refus "marqueur du mode portable absent ou vide : $sourceMarqueur"
}

# ----- zip, fixe : ordre de la liste, date du commit -----------------------------------------------------------------
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = Join-Path $Dossier $nomZip
$flux = [IO.File]::Open($zip, [IO.FileMode]::CreateNew)
try {
    $archive = New-Object System.IO.Compression.ZipArchive($flux, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($f in $ENTREES_ZIP) {
            # La date se pose avant d'ecrire l'entree (ZipArchive la refuse ensuite).
            $entree = $archive.CreateEntry($f, [IO.Compression.CompressionLevel]::Optimal)
            $entree.LastWriteTime = New-Object DateTimeOffset($date.Year, $date.Month, $date.Day, 0, 0, 0, [TimeSpan]::Zero)
            $ecriture = $entree.Open()
            try {
                $source = [IO.File]::OpenRead($(if ($f -eq $MARQUEUR) { $sourceMarqueur } else { Join-Path $Dossier $f }))
                try { $source.CopyTo($ecriture) } finally { $source.Dispose() }
            } finally { $ecriture.Dispose() }
        }
    } finally { $archive.Dispose() }
} finally { $flux.Dispose() }
# Relecture : les six entrees, chacune identique a son fichier.
$lecture = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    $noms = @($lecture.Entries | ForEach-Object { $_.FullName })
    if (($noms -join '|') -ne ($ENTREES_ZIP -join '|')) { Stop-Refus "zip relu : entrees inattendues ($($noms -join ', '))" }
    foreach ($e in $lecture.Entries) {
        $s = $e.Open()
        try {
            $sha = [Security.Cryptography.SHA256]::Create()
            $h = ([BitConverter]::ToString($sha.ComputeHash($s))).Replace('-', '').ToLowerInvariant()
        } finally { $s.Dispose() }
        $origine = if ($e.FullName -eq $MARQUEUR) { $sourceMarqueur } else { Join-Path $Dossier $e.FullName }
        if ($h -ne (Get-Sha256 $origine)) { Stop-Refus "zip relu : $($e.FullName) differe de son fichier" }
    }
} finally { $lecture.Dispose() }
Write-Host "  ok : $nomZip (relu)"

# ----- installateur ---------------------------------------------------------------------------------------------------
$setup = $null
if ($SansInstallateur) {
    Write-Host '  installateur non construit : -SansInstallateur'
} else {
    $makensisTrouve = Find-Makensis
    if (-not $makensisTrouve) {
        if ($ExigerInstallateur) { Remove-Item -LiteralPath $zip; Stop-Refus 'makensis.exe introuvable (NSIS 3) : installateur exige' }
        Write-Host '  installateur non construit : makensis.exe introuvable (NSIS 3 ; -Makensis, JLVI_MAKENSIS, PATH ou %ProgramFiles%\NSIS)'
    } else {
        if (-not (Test-Path -LiteralPath $nsi -PathType Leaf)) { Remove-Item -LiteralPath $zip; Stop-Refus "script absent : $nsi" }
        if (-not (Test-Path -LiteralPath $icone -PathType Leaf)) { Remove-Item -LiteralPath $zip; Stop-Refus "icone absente : $icone" }
        $travail = Join-Path ([IO.Path]::GetTempPath()) ('jlvi-nsis-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
        New-Item -ItemType Directory -Path $travail | Out-Null
        try {
            $installes = Join-Path $travail 'fichiers-installes.nsh'
            $desinstalles = Join-Path $travail 'fichiers-desinstalles.nsh'
            # Les cinq fichiers seulement : jamais le marqueur du mode portable.
            Write-Ascii $installes @($FICHIERS | ForEach-Object { 'File "' + (Join-Path $Dossier $_) + '"' }) "`r`n"
            Write-Ascii $desinstalles @($FICHIERS | ForEach-Object { 'Delete "$INSTDIR\' + $_ + '"' }) "`r`n"
            $setup = Join-Path $Dossier $nomSetup
            $arguments = @('/V2', '/INPUTCHARSET', 'UTF8', "/DVERSION=$Identifiant", "/DVERSION_NUM=$versionNum", "/DICONE=$icone",
                "/DSORTIE=$setup", "/DINSTALLES=$installes", "/DDESINSTALLES=$desinstalles", $nsi)
            Write-Host "  -> $makensisTrouve $($arguments -join ' ')"
            $ancien = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
            try { & $makensisTrouve @arguments 2>&1 | ForEach-Object { Write-Host ('     | ' + $_) }; $code = $LASTEXITCODE } finally { $ErrorActionPreference = $ancien }
            if ($code -ne 0) { Remove-Item -LiteralPath $zip; if (Test-Path -LiteralPath $setup) { Remove-Item -LiteralPath $setup }; Stop-Refus "makensis : code $code" }
            if (-not (Test-Path -LiteralPath $setup -PathType Leaf) -or (Get-Item -LiteralPath $setup).Length -le 0) {
                Remove-Item -LiteralPath $zip; Stop-Refus "makensis n'a pas ecrit $nomSetup"
            }
            Write-Host "  ok : $nomSetup (jamais lance ici)"
        } finally { Remove-Item -LiteralPath $travail -Recurse -Force -ErrorAction SilentlyContinue }
    }
}

# ----- SHA256SUMS.txt -----------------------------------------------------------------------------------------------
$lignes = @("$(Get-Sha256 $zip)  $nomZip")
if ($setup) { $lignes += "$(Get-Sha256 $setup)  $nomSetup" }
Write-Ascii (Join-Path $Dossier $nomSommes) $lignes "`n"
foreach ($l in $lignes) { Write-Host "  $l" }
Write-Host "RESULTAT : OK - $nomZip$(if ($setup) { ", $nomSetup" }) et $nomSommes dans $Dossier"
exit 0
