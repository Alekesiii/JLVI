# tester-comparer-essai.ps1 - comparer-essai.ps1 on invented outputs (11/12, real profiles task).
# Checked: an identical output passes (exit 0), JLVI's LARP_NO_MODS=1 addition being listed separately; a different
# value, a missing variable, an extra variable, a JLVI addition that is not allowed, another order, a different
# argument or executable, another working folder are each reported (exit 1); an intended difference passes; a refusal
# by the guards gives exit 3; the formats « larp.exe (jlvi.exe) run » and « commande : "…" run » are read; an
# unreadable output gives exit 2. In a real run, on a fake shortcut and a fake launcher: the shortcut always receives
# -DryRun (otherwise it would write a marker file), the launcher receives « --config <c> essai --profil <p> », and a
# parameter that could cancel -DryRun is refused before anything is run. Nothing is written outside %TEMP%.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-comparer-essai.ps1   exit 0: all pass
$ErrorActionPreference = 'Stop'
$outil = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'comparer-essai.ps1'
$echecs = New-Object System.Collections.Generic.List[string]
$dossier = Join-Path ([IO.Path]::GetTempPath()) ('jlvi-comparer-essai-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $dossier | Out-Null
$sansBom = New-Object System.Text.UTF8Encoding($false)
$nb = [char]0xA0

function Ecrire([string]$nom, [string[]]$lignes, [switch]$Bom) {
    $chemin = Join-Path $dossier $nom
    $encodage = if ($Bom) { New-Object System.Text.UTF8Encoding($true) } else { $sansBom }
    [IO.File]::WriteAllText($chemin, (($lignes -join "`r`n") + "`r`n"), $encodage)
    return $chemin
}
function Comparer([string[]]$extra) {
    $sortie = & powershell -NoProfile -ExecutionPolicy Bypass -File $outil @extra 2>&1 | Out-String
    return @{ Code = $LASTEXITCODE; Sortie = $sortie }
}
function Attendre([string]$cas, $r, [int]$code, [string[]]$textes) {
    if ($r.Code -ne $code) { $echecs.Add("$cas : code $($r.Code), attendu $code`n$($r.Sortie)"); return }
    foreach ($t in $textes) { if (-not $r.Sortie.Contains($t)) { $echecs.Add("$cas : « $t » absent de la sortie`n$($r.Sortie)") } }
}

# Sorties inventées, au format de jlvi-launcher.exe essai et de jouer-g7-keep.ps1 -DryRun.
$jeu = 'X:\Jeux\GTA VI'
$paquet = 'X:\Paquets\G7\Larp'
$varsBase = @(
    "LARP_CACHE_DIR=$paquet\cache",
    'LARP_DATA_DIR=X:\Copies\play-g7-data',
    'LARP_FRAME_RATE=30',
    'LARP_TEXTURE_DETAIL=1 level down',
    'LARP_PRIORITY_BOOST=keep'
)
$argsBase = "run `"$jeu\game_scarlett_master.exe`" --execute --console series-s --stream-budget 3977 -- -skipToIIS"
function Essai([string[]]$variables, [string]$arguments = $argsBase, [string]$exe = "$paquet\bin\larp.exe", [string[]]$verdicts = @('[OK] pas en administrateur'), [string]$travail = $paquet) {
    $lignes = @("Essai à blanc — rien ne sera lancé", "Profil$nb`: G7 — G7 inventé", 'Vérifications avant lancement')
    $lignes += @($verdicts | ForEach-Object { "  $_" })
    $lignes += "Variables qui seraient posées$nb`:"
    $lignes += @($variables | ForEach-Object { "  $_" })
    $lignes += @("Ligne de commande$nb`: $exe $arguments", "Dossier de travail$nb`: $travail",
        "Journal prévu$nb`: X:\JLVI\journaux\jouer-g7-keep-20261211-120000.log", "Essai à blanc$nb`: rien n'a été lancé.")
    return $lignes
}
function Raccourci([string[]]$variables, [string]$commande = "larp.exe $argsBase") {
    $lignes = @('G7 inventé, en Xbox Series S, 30 fps', 'sauvegardes : X:\Copies\play-g7-data (une copie)')
    $lignes += @($variables | ForEach-Object { "  $_" })
    $lignes += @("  $commande", 'journal : X:\logs\jouer-g7-keep-20261211-120000.log', "essai a blanc : rien n'a ete lance")
    return $lignes
}

try {
    $refG7 = Ecrire 'raccourci-g7.txt' (Raccourci $varsBase) -Bom
    $essaiG7 = Ecrire 'essai-g7.txt' (Essai ($varsBase + 'LARP_NO_MODS=1 (ajout de JLVI)'))

    # 1. Identique, avec l'ajout permis de JLVI et le dossier de travail.
    $r = Comparer @('-SortieEssai', $essaiG7, '-SortieRaccourci', $refG7, '-DossierDeTravail', "$paquet\")
    Attendre 'identique' $r 0 @('RÉSULTAT : identique, aux écarts voulus près (1 : LARP_NO_MODS=1 ajoutée par JLVI)',
        'ajout de JLVI  LARP_NO_MODS=1 (permis)', 'identique      LARP_TEXTURE_DETAIL=1 level down',
        "identique  2  $jeu\game_scarlett_master.exe", 'Exe : identique', 'Dossier de travail : identique', 'Ordre des variables : identique')

    # 2. Une valeur différente.
    $v = $varsBase.Clone(); $v[2] = 'LARP_FRAME_RATE=60'
    $r = Comparer @('-SortieEssai', (Ecrire 'e2.txt' (Essai $v)), '-SortieRaccourci', $refG7)
    Attendre 'valeur différente' $r 1 @('DIFFÉRENCE : LARP_FRAME_RATE : raccourci 30 ; essai 60', 'RÉSULTAT : DIFFÉRENCES (1)')

    # 3. Une variable absente de l'essai.
    $r = Comparer @('-SortieEssai', (Ecrire 'e3.txt' (Essai $varsBase[0..3])), '-SortieRaccourci', $refG7)
    Attendre 'variable absente' $r 1 @("DIFFÉRENCE : LARP_PRIORITY_BOOST : absente de l'essai (raccourci : keep)")

    # 4. Une variable en plus, non marquée ; puis un ajout de JLVI non permis ; puis LARP_ULTRAWIDE=0, permis.
    $r = Comparer @('-SortieEssai', (Ecrire 'e4.txt' (Essai ($varsBase + 'LARP_RESOLUTION=1920x1080'))), '-SortieRaccourci', $refG7)
    Attendre 'variable en plus' $r 1 @('DIFFÉRENCE : LARP_RESOLUTION=1920x1080 : absente du raccourci')
    $r = Comparer @('-SortieEssai', (Ecrire 'e4b.txt' (Essai ($varsBase + 'LARP_ULTRAWIDE=1 (ajout de JLVI)'))), '-SortieRaccourci', $refG7)
    Attendre 'ajout non permis' $r 1 @('DIFFÉRENCE : LARP_ULTRAWIDE=1 : ajout de JLVI non permis')
    $r = Comparer @('-SortieEssai', (Ecrire 'e4c.txt' (Essai ($varsBase + 'LARP_NO_MODS=1 (ajout de JLVI)' + 'LARP_ULTRAWIDE=0 (ajout de JLVI)'))), '-SortieRaccourci', $refG7)
    Attendre 'ajouts permis' $r 0 @('(2 : LARP_NO_MODS=1 ajoutée par JLVI ; LARP_ULTRAWIDE=0 ajoutée par JLVI)')

    # 5. Un autre ordre.
    $v = @($varsBase[1], $varsBase[0]) + $varsBase[2..4]
    $r = Comparer @('-SortieEssai', (Ecrire 'e5.txt' (Essai $v)), '-SortieRaccourci', $refG7)
    Attendre 'ordre' $r 1 @('DIFFÉRENCE : ordre des variables', 'Ordre des variables : DIFFÉRENT')

    # 6. Un argument en moins, un exe différent, un autre dossier de travail.
    $r = Comparer @('-SortieEssai', (Ecrire 'e6.txt' (Essai $varsBase "run `"$jeu\game_scarlett_master.exe`" --execute --console series-s -- -skipToIIS")), '-SortieRaccourci', $refG7)
    Attendre 'argument' $r 1 @('DIFFÉRENCE : argument 6 : raccourci --stream-budget ; essai --', 'DIFFÉRENCE : argument 9 : raccourci -skipToIIS ; essai (absent)')
    $r = Comparer @('-SortieEssai', (Ecrire 'e6b.txt' (Essai $varsBase $argsBase "$paquet\bin\vodka.exe")), '-SortieRaccourci', $refG7)
    Attendre 'exe' $r 1 @('DIFFÉRENCE : exe : raccourci larp.exe ; essai X:\Paquets\G7\Larp\bin\vodka.exe')
    $r = Comparer @('-SortieEssai', $essaiG7, '-SortieRaccourci', $refG7, '-DossierDeTravail', 'X:\JLVI\travail\G7')
    Attendre 'dossier de travail' $r 1 @('DIFFÉRENCE : dossier de travail : attendu X:\JLVI\travail\G7 ; essai X:\Paquets\G7\Larp')

    # 7. Écarts voulus (copie et cache déplacés, comme FPL), au format « commande : "…" run » et exe avec espaces.
    $exeFpl = "$jeu\bin\larp-111.exe"
    $refFpl = Ecrire 'raccourci-fpl.txt' (Raccourci @("LARP_CACHE_DIR=$jeu\cache-nvidia", "LARP_DATA_DIR=$jeu\data", 'LARP_FRAME_RATE=30') "commande : `"$exeFpl`" run `"$jeu\game_scarlett_master.exe`" --execute -- -skipToIIS")
    $varsFpl = @('LARP_CACHE_DIR=X:\JLVI\cache\FPL', 'LARP_DATA_DIR=X:\JLVI\donnees\FPL', 'LARP_FRAME_RATE=30', 'LARP_NO_MODS=1 (ajout de JLVI)')
    $essaiFpl = Ecrire 'essai-fpl.txt' (Essai $varsFpl "run `"$jeu\game_scarlett_master.exe`" --execute -- -skipToIIS" "`"$exeFpl`"")
    $r = Comparer @('-SortieEssai', $essaiFpl, '-SortieRaccourci', $refFpl)
    Attendre 'sans écart voulu' $r 1 @('DIFFÉRENCE : LARP_CACHE_DIR : raccourci X:\Jeux\GTA VI\cache-nvidia ; essai X:\JLVI\cache\FPL')
    $r = Comparer @('-SortieEssai', $essaiFpl, '-SortieRaccourci', $refFpl, '-EcartsVoulus', 'LARP_DATA_DIR,LARP_CACHE_DIR')
    Attendre 'écarts voulus' $r 0 @('écart voulu    LARP_DATA_DIR : raccourci X:\Jeux\GTA VI\data ; essai X:\JLVI\donnees\FPL', "Exe : identique ($exeFpl)", 'RÉSULTAT : identique, aux écarts voulus près (3 : ')

    # 8. Format « larp.exe (jlvi.exe) run … » ; refus des gardes : code 3, raison affichée.
    $refJlvi = Ecrire 'raccourci-jlvi.txt' (Raccourci $varsBase "larp.exe (jlvi.exe) $argsBase")
    $r = Comparer @('-SortieEssai', $essaiG7, '-SortieRaccourci', $refJlvi)
    Attendre 'jlvi.exe entre parenthèses' $r 0 @('identique  1  run', 'RÉSULTAT : identique')
    $verdicts = @('[OK] pas en administrateur', "[Refus] Refus$nb`: le dossier de données X:\JLVI\donnees\G7 n'existe pas.")
    $r = Comparer @('-SortieEssai', (Ecrire 'e8.txt' (Essai ($varsBase + 'LARP_NO_MODS=1 (ajout de JLVI)') $argsBase "$paquet\bin\larp.exe" $verdicts)), '-SortieRaccourci', $refG7)
    Attendre 'gardes' $r 3 @("le dossier de données X:\JLVI\donnees\G7 n'existe pas", "mais les gardes refusent aujourd'hui")

    # 9. Sorties illisibles.
    $r = Comparer @('-SortieEssai', (Ecrire 'e9.txt' @('Profil : G7', 'Ligne de commande : larp.exe run')), '-SortieRaccourci', $refG7)
    Attendre 'essai illisible' $r 2 @('ERREUR : sortie de l''essai illisible')
    $r = Comparer @('-SortieEssai', $essaiG7, '-SortieRaccourci', (Ecrire 'r9.txt' @('  LARP_FRAME_RATE=30', 'rien a lancer')))
    Attendre 'raccourci illisible' $r 2 @('ERREUR : sortie du raccourci illisible : pas de ligne de commande')
    $r = Comparer @('-SortieEssai', (Join-Path $dossier 'absent.txt'), '-SortieRaccourci', $refG7)
    Attendre 'sortie absente' $r 2 @('introuvable')

    # 10. Lancement réel : faux raccourci (témoin écrit s'il était lancé sans -DryRun) et faux lanceur (.cmd).
    $temoin = Join-Path $dossier 'LANCE-SANS-DRYRUN.txt'
    $fauxRaccourci = Ecrire 'faux-raccourci.ps1' @(
        'param([switch]$DryRun, [string]$Paquet = ''G7'')',
        'if (-not $DryRun) { Set-Content -LiteralPath (Join-Path $PSScriptRoot ''LANCE-SANS-DRYRUN.txt'') -Value oui; exit 9 }',
        "Write-Host 'G7 inventé'",
        "Write-Host '  LARP_CACHE_DIR=$paquet\cache'",
        'Write-Host ("  LARP_DATA_DIR=X:\Copies\play-" + $Paquet.ToLowerInvariant() + "-data")',
        "Write-Host '  LARP_FRAME_RATE=30'",
        "Write-Host '  LARP_TEXTURE_DETAIL=1 level down'",
        "Write-Host '  LARP_PRIORITY_BOOST=keep'",
        "Write-Host '  larp.exe $($argsBase.Replace("'", "''"))'")
    $v = $varsBase.Clone(); $v[1] = 'LARP_DATA_DIR=X:\Copies\play-h2-data'
    Ecrire 'essai-h2.txt' (Essai ($v + 'LARP_NO_MODS=1 (ajout de JLVI)')) | Out-Null
    $fauxLanceur = Ecrire 'faux-lanceur.cmd' @('@echo off', '>"%~dp0arguments.txt" echo %*', 'type "%~dp0essai-h2.txt"', 'exit /b 0')
    $arguments = Join-Path $dossier 'arguments.txt'
    $r = Comparer @('-Lanceur', $fauxLanceur, '-Config', 'X:\JLVI', '-Profil', 'H2', '-Raccourci', $fauxRaccourci, '-ParametresRaccourci', 'Paquet=H2', '-DossierDeTravail', $paquet)
    Attendre 'lancement réel' $r 0 @('identique      LARP_DATA_DIR=X:\Copies\play-h2-data', 'RÉSULTAT : identique, aux écarts voulus près (1 : ')
    if (Test-Path -LiteralPath $temoin) { $echecs.Add('le faux raccourci a été lancé sans -DryRun'); Remove-Item -LiteralPath $temoin }
    $vus = if (Test-Path -LiteralPath $arguments) { (Get-Content -LiteralPath $arguments -Raw).Trim() } else { '(faux lanceur non lancé)' }
    if ($vus -notmatch '^--config "?X:\\JLVI"? essai --profil "?H2"?$') { $echecs.Add("arguments du faux lanceur : $vus") }

    # 11. Un paramètre qui pourrait annuler -DryRun est refusé avant tout lancement (ni lanceur ni raccourci).
    Remove-Item -LiteralPath $arguments -ErrorAction SilentlyContinue
    foreach ($p in @('DryRun', 'dry=0', 'D', 'Paquet=-DryRun:$false', 'Paquet=$false', 'DryRun:$false', 'Paquet:x=1')) {
        $r = Comparer @('-Lanceur', $fauxLanceur, '-Config', 'X:\JLVI', '-Profil', 'H2', '-Raccourci', $fauxRaccourci, '-ParametresRaccourci', $p)
        Attendre "paramètre refusé ($p)" $r 2 @('ERREUR : ')
        if (Test-Path -LiteralPath $arguments) { $echecs.Add("paramètre $p : le lanceur a été lancé avant le refus"); Remove-Item -LiteralPath $arguments }
    }
    if (Test-Path -LiteralPath $temoin) { $echecs.Add('un paramètre refusé a laissé lancer le raccourci sans -DryRun') }
    $r = Comparer @('-SortieEssai', $essaiG7, '-Raccourci', (Ecrire 'pas-un-script.cmd' @('@echo off')))
    Attendre 'raccourci non .ps1' $r 2 @('ERREUR : le raccourci doit être un script .ps1')

    # 12. Un essai sorti sur un code autre que 0 ou 3 est une erreur.
    $lanceurEnErreur = Ecrire 'faux-lanceur-erreur.cmd' @('@echo off', 'echo fichier illisible 1>&2', 'exit /b 1')
    $r = Comparer @('-Lanceur', $lanceurEnErreur, '-Config', 'X:\JLVI', '-Profil', 'H2', '-SortieRaccourci', $refG7)
    Attendre 'essai en erreur' $r 2 @("ERREUR : l'essai du lanceur est sorti en 1", 'fichier illisible')
} finally {
    # Dossier créé par ce test lui-même, sous %TEMP%.
    Remove-Item -LiteralPath $dossier -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($e in $echecs) { Write-Host "ECHEC : $e" }
if ($echecs.Count) { Write-Host "RESULTAT DU TEST : ECHEC ($($echecs.Count))"; exit 1 }
Write-Host 'RESULTAT DU TEST : OK'; exit 0
