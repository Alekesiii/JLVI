<#
.SYNOPSIS
  Checks the end-of-session report test data (task T03) against the reference script play-summary.py.

.DESCRIPTION
  Three parts:
   1. Repository data (runs everywhere, also on a clone): each log tests\donnees\bilan\<name>.log has its
      <name>.attendu.json, readable and complete (journal, code_sortie, sortie, resultat); no expected file without
      its log (except reel.attendu.json, whose log is not in the repository); reel.attendu.json holds the known
      figures of the real session of December 10 at 12:51. The expected files are the frozen reference: what
      play-summary.py returns on these logs. cargo test compares the Rust port with them, everywhere.
   2. Comparison with play-summary.py: each log is run again through the script and compared with its expected file
      (exit code, printed lines "sortie", numeric result "resultat", the dictionary returned by the script's
      summarize function).
   3. Real log: the real session of December 10 at 12:51, read in place (never copied), run through play-summary.py
      and compared with reel.attendu.json.
  Parts 2 and 3 need the user's files, which are not in the repository. When they are missing from their default
  place, these parts are reported as "[saut] ... sautée : référence absente (...)" and counted, never passed
  silently. When they are given explicitly (parameter or environment variable) but missing, it is a difference.

  Nothing is written:
   - play-summary.py is run without --history (that option would append a line to parties.csv);
   - Python is run with -I (isolated from the environment) and -B (no .pyc file written in the script's folder,
     which may be inside the game folder).
  The content of the logs is treated as data: it is never executed.

  Exit codes: 0 if everything that ran matches (skipped comparisons included, and counted); 1 on a difference;
  2 if the repository data is missing.

.PARAMETER Python
  Python interpreter. Default: $env:JLVI_PYTHON, otherwise the first python.exe found in the PATH.

.PARAMETER Script
  Reference script, read only. Default: $env:JLVI_PLAY_SUMMARY, otherwise the authors' copy under
  %USERPROFILE% (see the parameter's default value). The script is not in this repository.

.PARAMETER JournalReel
  Log of the real session, read only. Default: $env:JLVI_JOURNAL_REEL, otherwise the authors' log under
  %USERPROFILE% (see the parameter's default value). The log is not in this repository.

.PARAMETER Dossier
  Folder of the logs and of the expected results. Default: tests\donnees\bilan of the repository.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-bilan.ps1

.EXAMPLE
  $env:JLVI_PLAY_SUMMARY = '<path to play-summary.py>'
  $env:JLVI_JOURNAL_REEL = '<path to a real session log>'
  powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-bilan.ps1
#>
[CmdletBinding()]
param(
    [string]$Python = $(if ($env:JLVI_PYTHON) { $env:JLVI_PYTHON } else { @(Get-Command python.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1 | ForEach-Object { $_.Source }) -join '' }),
    [string]$Script = $(if ($env:JLVI_PLAY_SUMMARY) { $env:JLVI_PLAY_SUMMARY } else { Join-Path $env:USERPROFILE 'Desktop\Gta 6\opti\bench\play-summary.py' }),  # jlvi-securite: lecture seule (lu, jamais modifie)
    [string]$JournalReel = $(if ($env:JLVI_JOURNAL_REEL) { $env:JLVI_JOURNAL_REEL } else { Join-Path $env:USERPROFILE 'Desktop\Gta 6\launcher GTA6\logs\jouer-g7-keep-20261210-1251.log' }),  # jlvi-securite: lecture seule (lu, jamais modifie)
    [string]$Dossier = ''
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

# Références données explicitement : leur absence est un écart, pas un saut.
$referenceDonnee = $PSBoundParameters.ContainsKey('Python') -or $PSBoundParameters.ContainsKey('Script') -or [bool]$env:JLVI_PYTHON -or [bool]$env:JLVI_PLAY_SUMMARY
$journalDonne = $PSBoundParameters.ContainsKey('JournalReel') -or [bool]$env:JLVI_JOURNAL_REEL

if (-not $Dossier) {
    $Dossier = Join-Path (Split-Path -Parent $PSScriptRoot) 'tests\donnees\bilan'
}

# Lit le résultat chiffré : charge play-summary.py comme module et appelle summarize sur les lignes du journal,
# lues comme le fait son main (UTF-8, caractères illisibles remplacés). Passé par l'entrée standard, en ASCII.
$aide = @'
import importlib.util, json, sys
spec = importlib.util.spec_from_file_location("play_summary", sys.argv[1])
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
with open(sys.argv[2], encoding="utf-8", errors="replace") as f:
    lines = f.readlines()
print(json.dumps(mod.summarize(lines), ensure_ascii=True))
'@

$cles = @('code_sortie', 'sortie', 'resultat')

# Chiffres connus de la partie réelle du 10/12 à 12:51 (cahier des charges, ligne T03).
$chiffresConnus = @(
    'resultat.measured_s = 153', 'resultat.real_fps = 24.46', 'resultat.block_median = 25.1',
    'resultat.block_slowest = 12.7', 'resultat.hold30_pct = 13', 'resultat.blocks = 30',
    'resultat.longest_drop_s = 118', 'resultat.blocks_with_100ms = 8', 'resultat.worst_frame_ms = 2671',
    'resultat.draws_mean = 2360', 'resultat.window = "1792x971"', 'resultat.alt_enter = 2',
    'resultat.render = "960x544"'
)

function Stop-Controle([string]$Message) {
    Write-Host "Contrôle impossible : $Message" -ForegroundColor Red
    exit 2
}

# Comparaisons sautées : annoncées par une ligne « [saut] », comptées dans le bilan (et par outils\tester-tout.ps1).
$sautes = New-Object System.Collections.Generic.List[string]
function Write-Saut([string]$Quoi, [string]$Detail) {
    $sautes.Add("$Quoi : référence absente ($Detail)")
    Write-Host "[saut] $Quoi : sautée : référence absente ($Detail)" -ForegroundColor Yellow
}

# Aplatit une valeur JSON en lignes « chemin = valeur » triées par clé, nombres écrits sans dépendre de la langue
# du système : deux valeurs sont égales si leurs lignes le sont.
function ConvertTo-LignesPlates($Valeur, [string]$Chemin) {
    if ($null -eq $Valeur) { return "$Chemin = null" }
    if ($Valeur -is [string]) { return "$Chemin = `"$Valeur`"" }
    if ($Valeur -is [bool]) { return "$Chemin = " + $(if ($Valeur) { 'true' } else { 'false' }) }
    if ($Valeur -is [System.Management.Automation.PSCustomObject]) {
        $noms = @($Valeur.PSObject.Properties | ForEach-Object { $_.Name } | Sort-Object)
        if ($noms.Count -eq 0) { return "$Chemin = {}" }
        foreach ($n in $noms) { ConvertTo-LignesPlates $Valeur.$n "$($Chemin).$n" }
        return
    }
    if ($Valeur -is [System.Collections.IEnumerable]) {
        $i = 0
        foreach ($e in $Valeur) { ConvertTo-LignesPlates $e "$($Chemin)[$i]"; $i++ }
        if ($i -eq 0) { return "$Chemin = []" }
        return
    }
    return "$Chemin = " + [System.Convert]::ToString($Valeur, [System.Globalization.CultureInfo]::InvariantCulture)
}

function Get-LignesAttendues($Objet) {
    $lignes = @()
    foreach ($cle in $cles) {
        if ($Objet.PSObject.Properties.Name -contains $cle) {
            $lignes += @(ConvertTo-LignesPlates $Objet.$cle $cle)
        } else {
            $lignes += "$cle : clé absente"
        }
    }
    return , $lignes
}

function Read-Attendu([string]$Chemin) {
    try {
        return (Get-Content -LiteralPath $Chemin -Raw -Encoding UTF8 | ConvertFrom-Json)
    } catch {
        return $null
    }
}

# Contrôle d'un attendu sans référence : présent, lisible, complet. Rend '' s'il est bon, sinon le problème.
function Test-Attendu([string]$Fichier, [string]$Journal) {
    if (-not (Test-Path -LiteralPath $Fichier -PathType Leaf)) { return "attendu absent ($([System.IO.Path]::GetFileName($Fichier)))" }
    $a = Read-Attendu $Fichier
    if ($null -eq $a -or -not ($a -is [System.Management.Automation.PSCustomObject])) { return 'attendu illisible (JSON invalide)' }
    $noms = @($a.PSObject.Properties.Name)
    $pb = @()
    foreach ($c in @('journal') + $cles) { if ($noms -notcontains $c) { $pb += "clé $c absente" } }
    if ($pb.Count) { return ($pb -join ', ') }
    if (-not (($a.code_sortie -is [int]) -or ($a.code_sortie -is [long]))) { $pb += 'code_sortie : entier attendu' }
    if (-not ($a.sortie -is [System.Array]) -or @($a.sortie | Where-Object { -not ($_ -is [string]) }).Count) { $pb += 'sortie : liste de lignes attendue' }
    if (-not ($a.resultat -is [System.Management.Automation.PSCustomObject])) { $pb += 'resultat : objet attendu' }
    if ($Journal -and $a.journal -cne $Journal) { $pb += "journal : « $($a.journal) » au lieu de « $Journal »" }
    return ($pb -join ', ')
}

# Relance play-summary.py sur un journal (sans --history) et lit son résultat chiffré.
function Invoke-Bilan([string]$Journal) {
    $sortie = @(& $Python -I -B $Script $Journal)
    $code = $LASTEXITCODE
    $json = (@($aide | & $Python -I -B - $Script $Journal) -join "`n")
    if ($LASTEXITCODE -ne 0 -or -not $json) {
        return $null
    }
    return [pscustomobject]@{ code_sortie = $code; sortie = $sortie; resultat = ($json | ConvertFrom-Json) }
}

# Compare un journal à son attendu ; affiche OK ou les écarts ; rend $true si tout concorde.
function Test-Journal([string]$Nom, [string]$Journal, [string]$FichierAttendu) {
    if (-not (Test-Path -LiteralPath $FichierAttendu -PathType Leaf)) {
        Write-Host "ÉCART  $Nom : attendu absent ($([System.IO.Path]::GetFileName($FichierAttendu)))" -ForegroundColor Red
        return $false
    }
    $attendu = Read-Attendu $FichierAttendu
    if ($null -eq $attendu) {
        Write-Host "ÉCART  $Nom : attendu illisible (JSON invalide)" -ForegroundColor Red
        return $false
    }
    $obtenu = Invoke-Bilan $Journal
    if ($null -eq $obtenu) {
        Write-Host "ÉCART  $Nom : play-summary.py n'a pas rendu de résultat chiffré" -ForegroundColor Red
        return $false
    }
    $a = Get-LignesAttendues $attendu
    $o = Get-LignesAttendues $obtenu
    $diff = @(Compare-Object -ReferenceObject $a -DifferenceObject $o -CaseSensitive)
    if ($diff.Count -eq 0) {
        Write-Host "OK     $Nom"
        return $true
    }
    Write-Host "ÉCART  $Nom" -ForegroundColor Red
    foreach ($d in ($diff | Sort-Object { $_.InputObject })) {
        $cote = if ($d.SideIndicator -eq '<=') { 'attendu' } else { 'obtenu ' }
        Write-Host "         $cote : $($d.InputObject)"
    }
    return $false
}

# --- vérifications préalables ---------------------------------------------------------------------------------
if (-not (Test-Path -LiteralPath $Dossier -PathType Container)) { Stop-Controle "dossier des jeux de test introuvable ($Dossier)." }
$Dossier = (Resolve-Path -LiteralPath $Dossier).ProviderPath

$journaux = @(Get-ChildItem -LiteralPath $Dossier -File | Where-Object { $_.Extension -eq '.log' } | Sort-Object Name)
if ($journaux.Count -eq 0) { Stop-Controle "aucun journal .log dans $Dossier." }

# Référence (Python et play-summary.py) : ce qui manque, s'il manque quelque chose
$manque = @()
if (-not $Python -or -not (Test-Path -LiteralPath $Python -PathType Leaf)) { $manque += $(if ($Python) { "Python introuvable : $Python" } else { 'Python introuvable dans le PATH' }) }
if (-not (Test-Path -LiteralPath $Script -PathType Leaf)) { $manque += "play-summary.py introuvable : $Script" }
$referenceOk = ($manque.Count -eq 0)

Write-Host 'Contrôle du bilan de fin de partie'
Write-Host "Jeux de test : $Dossier"
Write-Host "Référence    : $Script (Python : $Python)"
Write-Host "Journal réel : $JournalReel"

$ecarts = 0
$concordants = 0

# --- 1. données du dépôt (partout) ----------------------------------------------------------------------------
Write-Host ''
Write-Host 'Données du dépôt (attendus figés)'
$ecartsAvant = $ecarts
foreach ($j in $journaux) {
    $base = [System.IO.Path]::GetFileNameWithoutExtension($j.Name)
    $pb = Test-Attendu (Join-Path $Dossier "$base.attendu.json") $j.Name
    if ($pb) { Write-Host "ÉCART  $($j.Name) : $pb" -ForegroundColor Red; $ecarts++ } else { $concordants++ }
}
# Un attendu sans son journal est un écart (sauf celui du journal réel, qui n'est pas dans le dépôt).
$orphelins = @(Get-ChildItem -LiteralPath $Dossier -File -Filter '*.attendu.json' | Where-Object {
        $b = $_.Name.Substring(0, $_.Name.Length - '.attendu.json'.Length)
        ($b -ne 'reel') -and -not (Test-Path -LiteralPath (Join-Path $Dossier "$b.log") -PathType Leaf)
    })
foreach ($x in $orphelins) {
    Write-Host "ÉCART  $($x.Name) : son journal est absent" -ForegroundColor Red
    $ecarts++
}
if ($ecarts -eq $ecartsAvant) { Write-Host "OK     $($journaux.Count) journaux, chacun avec son attendu complet (journal, code_sortie, sortie, resultat), aucun attendu orphelin" }

$fichierReel = Join-Path $Dossier 'reel.attendu.json'
$pbReel = Test-Attendu $fichierReel ''
$attenduReel = $null
if ($pbReel) {
    Write-Host "ÉCART  reel.attendu.json : $pbReel" -ForegroundColor Red
    $ecarts++
} else {
    $attenduReel = Read-Attendu $fichierReel
    $lignesReel = Get-LignesAttendues $attenduReel
    $manquants = @($chiffresConnus | Where-Object { $lignesReel -cnotcontains $_ })
    if ($manquants.Count -eq 0) {
        Write-Host 'OK     reel.attendu.json porte les chiffres connus de la partie du 10/12 à 12:51'
        $concordants++
    } else {
        Write-Host 'ÉCART  reel.attendu.json ne porte pas les chiffres connus de la partie du 10/12 à 12:51 :' -ForegroundColor Red
        foreach ($m in $manquants) { Write-Host "         attendu : $m" }
        $ecarts++
    }
}

# --- 2. comparaison avec play-summary.py ----------------------------------------------------------------------
Write-Host ''
Write-Host 'Comparaison avec play-summary.py'
if ($referenceOk) {
    foreach ($j in $journaux) {
        $base = [System.IO.Path]::GetFileNameWithoutExtension($j.Name)
        if (Test-Journal $j.Name $j.FullName (Join-Path $Dossier "$base.attendu.json")) { $concordants++ } else { $ecarts++ }
    }
} elseif ($referenceDonnee) {
    Write-Host "ÉCART  référence donnée mais introuvable : $($manque -join ' ; ')" -ForegroundColor Red
    $ecarts++
} else {
    Write-Saut "comparaison des $($journaux.Count) journaux de test avec play-summary.py" ($manque -join ' ; ')
}

# --- 3. journal réel, lu sur place ----------------------------------------------------------------------------
Write-Host ''
Write-Host 'Journal réel (partie du 10/12 à 12:51, lu sur place, jamais copié)'
$quoiReel = 'comparaison du journal réel avec play-summary.py'
if (-not (Test-Path -LiteralPath $JournalReel -PathType Leaf)) {
    if ($journalDonne) {
        Write-Host "ÉCART  journal réel introuvable : $JournalReel" -ForegroundColor Red
        $ecarts++
    } else {
        Write-Saut $quoiReel "journal réel introuvable : $JournalReel"
    }
} elseif (-not $referenceOk) {
    if ($referenceDonnee) { Write-Host 'ÉCART  journal réel non relancé : référence donnée mais introuvable (voir plus haut)' -ForegroundColor Red; $ecarts++ }
    else { Write-Saut $quoiReel ($manque -join ' ; ') }
} elseif ($null -eq $attenduReel) {
    Write-Host 'ÉCART  journal réel non comparé : reel.attendu.json absent ou illisible (voir plus haut)' -ForegroundColor Red
    $ecarts++
} else {
    if (Test-Journal 'journal réel' $JournalReel $fichierReel) { $concordants++ } else { $ecarts++ }
}

Write-Host ''
$texteSautes = if ($sautes.Count) { " ; $($sautes.Count) comparaison(s) sautée(s), référence absente" } else { '' }
if ($ecarts -eq 0) {
    Write-Host "Résultat : tout concorde ($concordants contrôles$texteSautes)." -ForegroundColor Green
    exit 0
}
Write-Host "Résultat : $ecarts écart(s), $concordants contrôle(s) concordant(s)$texteSautes." -ForegroundColor Red
exit 1
