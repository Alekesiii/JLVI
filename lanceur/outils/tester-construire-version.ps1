# tester-construire-version.ps1 - construire-version.ps1 on throwaway git repositories (11/12), without network or
# compilation: pnpm and cargo are replaced by fakes that record their call, the four checks of outils\ by fakes that
# pass (or fail on request). The placeholder-page mark is read from the real jlvi-ui\build.rs.
# Checked:
#   1. a dirty tree (untracked file, modified tracked file) is refused, before any check;
#   2. a ui\dist\main.js that starts with the exact mark is refused: with -Verifier as it is; when building, a stale
#      ui\dist does not block (pnpm run build replaces it) but the one that "pnpm run build" writes is refused
#      (cargo never run, no output created);
#   3. a correct fake ui\dist is accepted with -Verifier: the four checks ran, neither pnpm nor cargo was run,
#      nothing is created;
#   4. a failing check blocks, and tester-tout.ps1 is then not run.
# Nothing is written outside %TEMP%.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-construire-version.ps1 [-Script <copy to test>]
param([string]$Script = (Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'construire-version.ps1'))
$ErrorActionPreference = 'Stop'
$outils = Split-Path -Parent $MyInvocation.MyCommand.Path
$vraiBuildRs = Join-Path (Split-Path -Parent $outils) 'jlvi-ui\build.rs'
$echecs = New-Object System.Collections.Generic.List[string]
$utf8 = New-Object System.Text.UTF8Encoding $false
function Ecrire([string]$chemin, [string]$texte) {
    New-Item -ItemType Directory -Force (Split-Path -Parent $chemin) | Out-Null
    [IO.File]::WriteAllText($chemin, $texte, $utf8)
}

$mb = [regex]::Match([IO.File]::ReadAllText($vraiBuildRs, [Text.Encoding]::UTF8), 'const MARQUE_REMPLACEMENT: &str = "([^"]*)";')
if (-not $mb.Success) { Write-Host 'ECHEC : MARQUE_REMPLACEMENT introuvable dans jlvi-ui\build.rs'; Write-Host 'RESULTAT DU TEST : ECHEC (1)'; exit 1 }
$marque = $mb.Groups[1].Value
$mainJsRemplacement = $marque + "`n// Pour la vraie interface : pnpm build.`ndocument.body.textContent = `"Interface non construite`";`n"
$mainJsCorrect = "// Page unique du squelette (T30).`nasync function afficherIdentite() { }`nvoid afficherIdentite();`nexport {};`n"

$racineTemp = Join-Path ([IO.Path]::GetTempPath()) ('jlvi-cv-' + [guid]::NewGuid().ToString('N').Substring(0, 6))
$faux = Join-Path $racineTemp 'faux'
$trace = Join-Path $racineTemp 'trace'
New-Item -ItemType Directory -Force $faux, $trace | Out-Null
# Faux pnpm : note son appel et ecrit ui\dist (dossier courant = ui\), avec la page de remplacement si demande.
Ecrire (Join-Path $trace 'main-remplacement.js') $mainJsRemplacement
Ecrire (Join-Path $trace 'main-correct.js') $mainJsCorrect
Set-Content -LiteralPath (Join-Path $faux 'pnpm.cmd') -Encoding Ascii -Value @(
    '@echo off',
    'echo %* > "%JLVI_TEST_TRACE%\pnpm-appele.txt"',
    'if not exist dist mkdir dist',
    'echo ^<!doctype html^> > dist\index.html',
    'if "%JLVI_TEST_PNPM%"=="remplacement" (copy /y "%JLVI_TEST_TRACE%\main-remplacement.js" dist\main.js >nul) else (copy /y "%JLVI_TEST_TRACE%\main-correct.js" dist\main.js >nul)',
    'exit /b 0')
Set-Content -LiteralPath (Join-Path $faux 'cargo.cmd') -Encoding Ascii -Value @(
    '@echo off',
    'echo %* > "%JLVI_TEST_TRACE%\cargo-appele.txt"',
    'exit /b 1')
$fauxControle = @'
$nom = Split-Path -Leaf $MyInvocation.MyCommand.Path
Set-Content -LiteralPath (Join-Path $env:JLVI_TEST_TRACE "controle-$nom.txt") -Value 'lance'
if ($env:JLVI_TEST_ECHEC -eq $nom) { Write-Host "RESULTAT : ECHEC (faux $nom)"; exit 1 }
Write-Host "RESULTAT : OK (faux $nom)"; exit 0
'@
$cheminAvant = $env:PATH
$env:PATH = "$faux;$env:PATH"
$env:JLVI_TEST_TRACE = $trace

function Nouveau-Depot([string]$nom) {
    $d = Join-Path $racineTemp $nom
    foreach ($c in @('tester-tout.ps1', 'verifier-publication.ps1', 'verifier-securite.ps1', 'verifier-confidentialite.ps1')) {
        Ecrire (Join-Path $d "outils\$c") $fauxControle
    }
    Copy-Item -LiteralPath $Script -Destination (Join-Path $d 'outils\construire-version.ps1')
    New-Item -ItemType Directory -Force (Join-Path $d 'jlvi-ui') | Out-Null
    Copy-Item -LiteralPath $vraiBuildRs -Destination (Join-Path $d 'jlvi-ui\build.rs')
    Ecrire (Join-Path $d '.gitignore') "target/`nnode_modules/`ndist/`n"
    Ecrire (Join-Path $d 'Cargo.toml') "[workspace.package]`nversion = `"0.1.0`"`n"
    Ecrire (Join-Path $d 'README.md') "JLVI`n"
    Ecrire (Join-Path $d 'LICENSE') "GPL-3.0-or-later`n"
    Ecrire (Join-Path $d 'ui\package.json') "{ `"name`": `"faux`", `"scripts`": { `"build`": `"faux`" } }`n"
    $ancien = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    & git -C $d init -q 2>&1 | Out-Null
    & git -C $d add -A 2>&1 | Out-Null
    & git -C $d -c user.name=t -c user.email=t@localhost -c core.autocrlf=false commit -q -m t 2>&1 | Out-Null
    $ErrorActionPreference = $ancien
    # ignores par git, comme sur un vrai poste : ui\node_modules installe a la main
    Ecrire (Join-Path $d 'ui\node_modules\typescript\package.json') "{ `"name`": `"typescript`" }`n"
    return $d
}
function Vider-Trace { Get-ChildItem -LiteralPath $trace -Filter '*-appele.txt' | Remove-Item -Force; Get-ChildItem -LiteralPath $trace -Filter 'controle-*.txt' | Remove-Item -Force }
function Lancer([string]$d, [string[]]$extra) {
    Vider-Trace
    $ancien = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    $sortie = & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $d 'outils\construire-version.ps1') -Depot $d -Cible (Join-Path $racineTemp 'cible') -MinGio 0 @extra 2>&1 | Out-String
    $code = $LASTEXITCODE
    $ErrorActionPreference = $ancien
    return @{ Code = $code; Sortie = $sortie }
}
function Appele([string]$quoi) { return (Test-Path -LiteralPath (Join-Path $trace "$quoi-appele.txt")) }
function Controle-Lance([string]$nom) { return (Test-Path -LiteralPath (Join-Path $trace "controle-$nom.txt")) }
function Verifier-Refus([string]$cas, $r, [string]$attendu) {
    if ($r.Code -ne 1) { $echecs.Add("$cas : code $($r.Code), attendu 1 (refus)") }
    if ($r.Sortie -notmatch [regex]::Escape($attendu)) { $echecs.Add("$cas : refus '$attendu' non affiche") }
    if ($r.Sortie -notmatch 'RESULTAT : ECHEC') { $echecs.Add("$cas : pas de RESULTAT : ECHEC") }
    if (Appele 'cargo') { $echecs.Add("$cas : cargo a ete lance") }
}
$controles = @('verifier-publication.ps1', 'verifier-securite.ps1', 'verifier-confidentialite.ps1', 'tester-tout.ps1')
$refusDist = 'ui\dist\main.js est la page de remplacement'

try {
    # 3. faux dist correct, -Verifier : accepte, les quatre controles lances, ni pnpm ni cargo, rien de cree
    $d = Nouveau-Depot 'correct'
    Ecrire (Join-Path $d 'ui\dist\index.html') "<!doctype html>`n"
    Ecrire (Join-Path $d 'ui\dist\main.js') $mainJsCorrect
    $sortieVoulue = Join-Path $racineTemp 'sortie-verifier'
    $r = Lancer $d @('-Verifier', '-Sortie', $sortieVoulue)
    if ($r.Code -ne 0) { $echecs.Add("dist correct (-Verifier) : code $($r.Code), attendu 0 ($((($r.Sortie -split "`r?`n") | Where-Object { $_ -match 'REFUS|ERREUR' }) -join ' / '))") }
    if ($r.Sortie -notmatch 'RESULTAT : OK') { $echecs.Add('dist correct (-Verifier) : pas de RESULTAT : OK') }
    if ($r.Sortie -notmatch 'PLAN' -or $r.Sortie -notmatch 'cargo build --release --locked') { $echecs.Add('dist correct (-Verifier) : plan non affiche') }
    foreach ($c in $controles) { if (-not (Controle-Lance $c)) { $echecs.Add("dist correct (-Verifier) : controle $c non lance") } }
    if (Appele 'pnpm') { $echecs.Add('dist correct (-Verifier) : pnpm a ete lance') }
    if (Appele 'cargo') { $echecs.Add('dist correct (-Verifier) : cargo a ete lance') }
    if (Test-Path -LiteralPath $sortieVoulue) { $echecs.Add('dist correct (-Verifier) : le dossier de sortie a ete cree') }
    if ($r.Sortie -notmatch 'Identifiant    : [0-9a-f]{7}-\d{4}-\d{2}-\d{2}') { $echecs.Add('dist correct (-Verifier) : identifiant SHA court + date non affiche') }

    # 2a. main.js de remplacement (marque exacte de build.rs), -Verifier : refuse
    Ecrire (Join-Path $d 'ui\dist\main.js') $mainJsRemplacement
    $r = Lancer $d @('-Verifier')
    Verifier-Refus 'page de remplacement (-Verifier)' $r $refusDist
    if (Appele 'pnpm') { $echecs.Add('page de remplacement (-Verifier) : pnpm a ete lance') }

    # 2b. construction, avec le ui\dist perime de 2a (pas bloquant : pnpm run build le remplace) ; pnpm run build ecrit
    # encore la page de remplacement : refuse apres pnpm, avant cargo, aucune sortie
    $env:JLVI_TEST_PNPM = 'remplacement'
    $sortieVoulue = Join-Path $racineTemp 'sortie-construction'
    $r = Lancer $d @('-Sortie', $sortieVoulue)
    $env:JLVI_TEST_PNPM = $null
    Verifier-Refus 'page de remplacement (construction)' $r $refusDist
    if (-not (Appele 'pnpm')) { $echecs.Add('page de remplacement (construction) : pnpm run build non lance (ui\dist perime refuse avant pnpm ?)') }
    if ($r.Sortie -cnotmatch '3\. INTERFACE') { $echecs.Add('page de remplacement (construction) : etape 3 non atteinte') }
    if (Test-Path -LiteralPath $sortieVoulue) { $echecs.Add('page de remplacement (construction) : le dossier de sortie a ete cree') }
    if (@(Get-ChildItem -LiteralPath $racineTemp -Force -Filter '.sortie-construction*').Count) { $echecs.Add('page de remplacement (construction) : dossier provisoire laisse') }

    # 1. arbre sale : fichier non suivi, puis fichier suivi modifie : refuse avant tout controle
    Remove-Item -LiteralPath (Join-Path $d 'ui\dist') -Recurse -Force -ErrorAction SilentlyContinue
    Ecrire (Join-Path $d 'brouillon.txt') "pas valide`n"
    $r = Lancer $d @('-Verifier')
    Verifier-Refus 'arbre sale (non suivi)' $r 'arbre git pas propre'
    foreach ($c in $controles) { if (Controle-Lance $c) { $echecs.Add("arbre sale (non suivi) : controle $c lance malgre le refus") } }
    Remove-Item -LiteralPath (Join-Path $d 'brouillon.txt') -Force
    Ecrire (Join-Path $d 'README.md') "JLVI modifie`n"
    $r = Lancer $d @('-Verifier')
    Verifier-Refus 'arbre sale (suivi modifie)' $r 'arbre git pas propre'

    # 4. un controle en echec bloque, et tester-tout.ps1 n'est pas lance
    $d2 = Nouveau-Depot 'controle'
    $env:JLVI_TEST_ECHEC = 'verifier-confidentialite.ps1'
    $r = Lancer $d2 @('-Verifier')
    $env:JLVI_TEST_ECHEC = $null
    Verifier-Refus 'controle en echec' $r 'verifier-confidentialite.ps1 : code 1'
    if (Controle-Lance 'tester-tout.ps1') { $echecs.Add('controle en echec : tester-tout.ps1 lance malgre le refus') }
} finally {
    $env:PATH = $cheminAvant
    $env:JLVI_TEST_TRACE = $null; $env:JLVI_TEST_PNPM = $null; $env:JLVI_TEST_ECHEC = $null
    Remove-Item -LiteralPath $racineTemp -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($e in $echecs) { Write-Host "ECHEC : $e" }
if ($echecs.Count) { Write-Host "RESULTAT DU TEST : ECHEC ($($echecs.Count))"; exit 1 }
Write-Host 'RESULTAT DU TEST : OK (arbre sale, page de remplacement en -Verifier et en construction, dist correct, controle en echec)'; exit 0
