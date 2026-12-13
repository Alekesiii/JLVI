# verifier-publication.ps1 - refuses a git repository that would publish anything of the game or of this PC's
# play data (11/12, run 410). The user's rule for JLVI: "never publish the game, only the launcher" - source code
# only, as the other layers are published. Nothing checked it mechanically: the privacy check looks for personal
# data, the security check for network and system writes; neither sees an executable, a save, a cache or a large binary
# slipped into the tracked files.
# Refused (exit 1), with the path and the reason, for every tracked file of the branch (default: HEAD):
#   - an executable or binary package: .exe .dll .pdb .sys .msi .msix .appx .xvc .xvd .iso .zip .7z .rar .cab .pak .rpf
#   - a dump, save or driver cache: .dmp .sav .nvph .toc under a DXCache-like folder, any path through
#     7952987A/saves, data/7952987A, cache/pipelines, cache/shaders
#   - the game's own executable name (game_scarlett_master.exe) anywhere
#   - any file larger than -MaxMo (default 5 MB), whatever its type
# Exceptions: -Autoriser 'glob' (repeatable), each listed in the output.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-publication.ps1 [-Depot <dir>] [-Branche <ref>] [-MaxMo 5]
param(
    [string]$Depot = (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)),
    [string]$Branche = 'HEAD',
    [double]$MaxMo = 5,
    [string[]]$Autoriser = @()
)
$ErrorActionPreference = 'Stop'
$extInterdites = @('.exe', '.dll', '.pdb', '.sys', '.msi', '.msix', '.appx', '.xvc', '.xvd', '.iso', '.zip', '.7z', '.rar', '.cab', '.pak', '.rpf', '.dmp', '.sav', '.nvph')
$cheminsInterdits = @('7952987A/saves', 'data/7952987A', 'cache/pipelines', 'cache/shaders', 'DXCache/')
$nomsInterdits = @('game_scarlett_master.exe')
$git = 'git'
Push-Location -LiteralPath $Depot
try {
    # (PowerShell 5.1: a native command's stderr becomes an error record that 'Stop' would throw: read it under 'Continue')
    $ErrorActionPreference = 'Continue'
    $lignes = & $git ls-tree -r -l --full-tree $Branche 2>&1
    $ErrorActionPreference = 'Stop'
    if ($LASTEXITCODE -ne 0) { Write-Host "ERREUR : git ls-tree a echoue sur $Branche dans $Depot ($lignes)"; exit 2 }
} finally { Pop-Location }
$refus = New-Object System.Collections.Generic.List[string]
$excepts = New-Object System.Collections.Generic.List[string]
$n = 0
foreach ($l in $lignes) {
    # <mode> <type> <object> <size>\t<path>
    $m = [regex]::Match("$l", '^\d+\s+(\w+)\s+[0-9a-f]+\s+(\S+)\t(.+)$')
    if (-not $m.Success -or $m.Groups[1].Value -ne 'blob') { continue }
    $n++
    $taille = 0; [void][long]::TryParse($m.Groups[2].Value, [ref]$taille)
    $chemin = $m.Groups[3].Value.Trim('"')
    $permis = $false
    foreach ($a in $Autoriser) { if ($chemin -like $a) { $permis = $true; break } }
    $raisons = @()
    $ext = [IO.Path]::GetExtension($chemin).ToLowerInvariant()
    if ($extInterdites -contains $ext) { $raisons += "type interdit ($ext)" }
    foreach ($c in $cheminsInterdits) { if ($chemin -like "*$c*") { $raisons += "dossier de donnees ou de cache ($c)" } }
    foreach ($nom in $nomsInterdits) { if ([IO.Path]::GetFileName($chemin) -ieq $nom) { $raisons += "executable du jeu ($nom)" } }
    if ($taille -gt $MaxMo * 1MB) { $raisons += ('{0:N1} Mo (plus de {1} Mo)' -f ($taille / 1MB), $MaxMo) }
    if ($raisons.Count) {
        if ($permis) { $excepts.Add("$chemin : $($raisons -join ', ')") } else { $refus.Add("$chemin : $($raisons -join ', ')") }
    }
}
Write-Host "fichiers suivis examines : $n (branche $Branche)"
foreach ($e in $excepts) { Write-Host "exception autorisee : $e" }
foreach ($r in $refus) { Write-Host "REFUSE : $r" }
if ($refus.Count) { Write-Host "RESULTAT : ECHEC - $($refus.Count) fichier(s) a ne pas publier"; exit 1 }
Write-Host 'RESULTAT : OK - rien du jeu ni de ce PC dans les fichiers suivis'; exit 0
