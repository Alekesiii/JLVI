# tester-tout.ps1 - runs every acceptance test of the JLVI launcher repository, in a fixed list, and fails if one fails
# or if a tester-*.ps1 of outils\ is not in the list (a test never run would not guard anything). 11/12, run 396.
# After the PowerShell tests: cargo test --workspace --offline -j 2 (skipped, and said so, with -SansRust; it uses
# CARGO_TARGET_DIR if set), verifier-securite.ps1 on the repository, then verifier-confidentialite.ps1 on the content
# (HEAD and the working tree, without the history). It ends with the summary of the skipped comparisons.
# The list is also the publication criterion of milestone 200: all green before anything is pushed.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-tout.ps1 [-Outils <folder>] [-SansRust] [-ExigerReferences]
#   exit 0: all that ran passes; exit 1: a test that ran failed (or, with -ExigerReferences, a comparison was skipped)
# Skipped comparisons (11/12): tester-profils, tester-bilan and tester-verifier-securite also compare with files of the
# user, outside the repository (jouer-*.ps1, play-summary.py, a real game log, vodka-src). When one is missing from its
# default place (public clone), each comparison is reported by a line "[saut] ... sautée : référence absente (...)":
# this runner counts them and repeats them at the end, never counting them as passed. The real-game oracle of the Rust
# tests (bilan_oracle_reel) is counted the same way when no real log is found, and so is -SansRust. What depends only
# on the repository (including the frozen references: tests\donnees\profils, tests\donnees\bilan, the vodka extract)
# runs everywhere.
# -ExigerReferences: a skipped comparison becomes a failure (on the PC that has the references).
param([string]$Outils = (Split-Path -Parent $MyInvocation.MyCommand.Path), [switch]$SansRust, [switch]$ExigerReferences)
$ErrorActionPreference = 'Stop'
$liste = @(
    'tester-textes.ps1',
    'tester-synchroniser-textes.ps1',
    'tester-profils.ps1',
    'tester-bilan.ps1',
    'tester-comparer-essai.ps1',
    'tester-scenarios.ps1',
    'tester-verifier-securite.ps1',
    'tester-verifier-confidentialite.ps1',
    'tester-verifier-publication.ps1',
    'tester-verifier-interface.ps1',
    'tester-construire-version.ps1',
    'tester-empaqueter-version.ps1',
    'tester-verifier-binaires.ps1'
)
$echecs = New-Object System.Collections.Generic.List[string]
$sautes = New-Object System.Collections.Generic.List[string]
# 1. every tester-*.ps1 of the folder is in the list (this runner excepted)
foreach ($f in Get-ChildItem -LiteralPath $Outils -Filter 'tester-*.ps1' -File) {
    if ($f.Name -eq 'tester-tout.ps1') { continue }
    if ($liste -notcontains $f.Name) { $echecs.Add("$($f.Name) n'est pas dans la liste de tester-tout.ps1 : il ne serait jamais lance") }
}
# 2. each listed test that exists runs and exits 0; a listed test that does not exist yet is said, not failed.
# Its « [saut] » lines (comparison skipped, reference absent) are collected for the summary.
foreach ($t in $liste) {
    $p = Join-Path $Outils $t
    if (-not (Test-Path -LiteralPath $p)) { Write-Host "absent (pas encore ecrit) : $t"; continue }
    $sortie = & powershell -NoProfile -ExecutionPolicy Bypass -File $p 2>&1 | Out-String
    $code = $LASTEXITCODE
    $lignes = @($sortie -split "`r?`n" | Where-Object { $_.Trim() })
    foreach ($l in $lignes) { if ($l -match '^\s*\[saut\]\s*(.+)$') { $sautes.Add("$t : $($Matches[1].Trim())") } }
    $derniere = $lignes | Select-Object -Last 1
    if ($code -ne 0) { $echecs.Add("$t : code $code ($derniere)") } else { Write-Host "ok : $t ($derniere)" }
}
# 2b. (11/12, relance 414) the Rust tests of the whole workspace: this list said "tout passe" while cargo could not even
# read the project (a duplicate windows-sys key after a merge, 11/12). Fails if cargo fails or one test fails, and says how
# many ran. -SansRust skips it (said, not hidden). CARGO_TARGET_DIR is used if set, else cargo's own target\ (ignored by git).
# The real-game oracle of the bilan (jlvi-core, bilan_oracle_reel) reads JLVI_JOURNAL_REEL ; when it is not set, the same
# default journal as tester-bilan.ps1 is given to cargo if it exists, else that oracle is counted as skipped.
$racineRust = Split-Path -Parent $Outils
if ($SansRust) { Write-Host 'tests Rust : sautes (-SansRust)'; $sautes.Add('tests Rust : sautés (option -SansRust)') }
else {
    if (-not $env:CARGO_TARGET_DIR) { Write-Host 'tests Rust : CARGO_TARGET_DIR absent, compilation dans target\ du depot' }
    $env:CARGO_INCREMENTAL = '0'
    if (-not $env:JLVI_JOURNAL_REEL) {
        $journalReel = Join-Path $env:USERPROFILE 'Desktop\Gta 6\launcher GTA6\logs\jouer-g7-keep-20261210-1251.log'  # jlvi-securite: lecture seule (lu, jamais modifie)
        if (Test-Path -LiteralPath $journalReel -PathType Leaf) { $env:JLVI_JOURNAL_REEL = $journalReel }
        else { $sautes.Add("tests Rust : oracle réel du bilan (bilan_oracle_reel) : référence absente (journal réel introuvable : $journalReel)") }
    }
    Push-Location -LiteralPath $racineRust
    $ErrorActionPreference = 'Continue'
    $sortieRust = & cargo test --workspace --offline -j 2 2>&1 | Out-String
    $codeRust = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    Pop-Location
    $reussis = 0; $rates = 0
    foreach ($m in [regex]::Matches($sortieRust, 'test result: \w+\. (\d+) passed; (\d+) failed')) { $reussis += [int]$m.Groups[1].Value; $rates += [int]$m.Groups[2].Value }
    if ($codeRust -ne 0 -or $rates -gt 0 -or $reussis -eq 0) {
        # -cmatch : le « 0 failed » de chaque binaire qui passe ne doit pas etre pris pour la ligne en echec
        $premiere = (($sortieRust -split "`r?`n") | Where-Object { $_ -cmatch '^error|FAILED|panicked at' } | Select-Object -First 1)
        $echecs.Add("tests Rust : code $codeRust, $reussis reussis, $rates echoues ($premiere)")
    } else { Write-Host "ok : tests Rust ($reussis reussis, 0 echec)" }
}
# 3. the security check of the whole repository, itself
$racine = Split-Path -Parent $Outils
$sec = Join-Path $Outils 'verifier-securite.ps1'
if (Test-Path -LiteralPath $sec) {
    $s = & powershell -NoProfile -ExecutionPolicy Bypass -File $sec -Racine $racine 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { $echecs.Add("verifier-securite.ps1 sur le depot : code $LASTEXITCODE") } else { Write-Host 'ok : verifier-securite.ps1 sur le depot' }
}
# 4. (11/12, relance 491) the confidentiality of the CONTENT: two merges of agents (T20, t201) brought paths of the
# authors' PC into main and this gate let them through. HEAD plus what is indexed, modified or untracked (during a merge
# in progress, that is the merged branch), without the history (a decision of the owner before publishing).
$conf = Join-Path $Outils 'verifier-confidentialite.ps1'
if (Test-Path -LiteralPath $conf) {
    $c = & powershell -NoProfile -ExecutionPolicy Bypass -File $conf -Depot $racine -Branche HEAD -NonSuivis -SansHistorique 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) {
        $bilan = (($c -split "`r?`n") | Where-Object { $_ -match '^RESULTAT' } | Select-Object -Last 1)
        $echecs.Add("verifier-confidentialite.ps1 sur le contenu : code $LASTEXITCODE ($bilan)")
    } else { Write-Host 'ok : verifier-confidentialite.ps1 sur le contenu (HEAD et arbre de travail, sans l''historique)' }
}
# 5. summary: skipped comparisons (never counted as passed), then failures
Write-Host ''
if ($sautes.Count) {
    Write-Host "Comparaisons sautées : $($sautes.Count) (référence absente : elles n'ont pas tourné)"
    foreach ($x in $sautes) { Write-Host "  - $x" }
    if ($ExigerReferences) { $echecs.Add("$($sautes.Count) comparaison(s) sautée(s) alors que -ExigerReferences est donné") }
} else { Write-Host 'Comparaisons sautées : 0 (toutes les références étaient présentes)' }
# JLVI_COUCHE_MNK (12/12): the controls catalogue of jlvi-core (touches) is compared to the layer's mnk.rs only on demand;
# the frozen catalogue is always checked.
$aLaDemande = @('JLVI_BILAN_DIFFERENTIEL', 'JLVI_JOURNAUX_REELS', 'JLVI_SETTINGS_REEL', 'JLVI_COUCHE_MNK') | Where-Object { -not (Test-Path -LiteralPath "Env:\$_") }
if ($aLaDemande) { Write-Host "note : oracles Rust à la demande, non lancés et non comptés (variable absente) : $($aLaDemande -join ', ')" }
foreach ($e in $echecs) { Write-Host "ECHEC : $e" }
if ($echecs.Count) { Write-Host "RESULTAT : ECHEC ($($echecs.Count))"; exit 1 }
if ($sautes.Count) { Write-Host "RESULTAT : tout passe, $($sautes.Count) comparaison(s) sautée(s) (référence absente)"; exit 0 }
Write-Host 'RESULTAT : tout passe'; exit 0
