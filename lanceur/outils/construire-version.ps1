# construire-version.ps1 - builds a publishable release of the JLVI launcher (11/12): jlvi-launcher.exe and
# jlvi-lanceur.exe in release mode, with their SHA-256 hashes, in a new output folder. Never anything from the game:
# the output is a closed list of files built or tracked by this repository.
#
# Steps, in this order; a refusal stops everything and nothing is published (exit 1):
#   1. state      tools present (git, cargo, pnpm, ui\node_modules), clean git tree (no modified, staged or
#                 untracked file: otherwise immediate stop), placeholder-page mark identical to the one of
#                 jlvi-ui\build.rs, output folder missing or empty, outside the repository, cargo's target folder
#                 and the game folder, enough free space;
#   2. checks     verifier-publication.ps1 and verifier-confidentialite.ps1 on HEAD, verifier-securite.ps1 on the
#                 repository, then tester-tout.ps1 (PowerShell tests and cargo test): those of <repo>\outils, none
#                 skipped;
#   3. interface  pnpm run build in ui\, then REFUSAL if ui\dist\main.js is the placeholder page of build.rs;
#   4. release    cargo build --release --locked --offline -j 2 -p jlvi-cli -p jlvi-ui. The version identifier
#                 (exact git tag of HEAD, otherwise the short SHA, then the commit date) goes through the build-time
#                 variable JLVI_IDENTIFIANT_VERSION, read by jlvi_core::IDENTIFIANT_VERSION. The paths of the build
#                 PC are replaced in the executables (--remap-path-prefix, /PDBALTPATH). CARGO_ENCODED_RUSTFLAGS
#                 replaces the flags of .cargo\config.toml, so -Ctarget-feature=+crt-static is given again there
#                 (C runtime linked statically, security review I4);
#   5. review     tree still clean, ui\dist still the real interface, jlvi-lanceur.exe newer than ui\dist\main.js,
#                 "jlvi-launcher.exe --version" prints the identifier, no name or path of the build PC in the
#                 executables, verifier-binaires.ps1 -Exiger (neither dxgi, nor powrprof, nor VCRUNTIME140 imported,
#                 DependentLoadFlags 0x800, asInvoker manifest);
#   6. output     jlvi-launcher.exe, jlvi-lanceur.exe, LICENSE, version.txt and empreintes-sha256.txt, nothing else,
#                 written to a temporary sibling folder, then renamed to -Sortie;
#   7. packages   empaqueter-version.ps1 adds next to them JLVI-<identifier>-win64.zip (the five files), the per-user
#                 Windows installer JLVI-<identifier>-setup.exe (NSIS, if makensis.exe is present; never run here)
#                 and SHA256SUMS.txt (zip and installer), before the rename: a refusal leaves none of them.
# -DepotPublic https://github.com/<account>/<repo>: address of the public repository, given at build time (variable
# JLVI_DEPOT_PUBLIC, read by jlvi_core::versions); the About page then has a button that opens the releases page in
# the browser (JLVI makes no request). Without it, no button. -Makensis, -SansInstallateur and -ExigerInstallateur
# are passed to empaqueter-version.ps1.
# -Verifier: the plan, steps 1 and 2; nothing is built or written. ui\dist, if present, is read as it is and the
# placeholder page is refused (when building, pnpm run build replaces it first).
# No network access: neither pnpm install nor any crate download; ui\node_modules must already exist.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\construire-version.ps1 -Verifier
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\construire-version.ps1 -Sortie <new folder>
# -Cible: cargo's target folder (default: CARGO_TARGET_DIR, otherwise <repo>\target). -Taches: cargo -j (default 2).
# -MinGio: free space required on the drives of the target and of the output, in GiB (default 3).
# Exit codes: 0 release built (or -Verifier without refusal), 1 refusal, 2 usage error.
param(
    [string]$Sortie = '',
    [switch]$Verifier,
    [string]$Depot = (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)),
    [string]$Cible = '',
    [int]$Taches = 2,
    [double]$MinGio = 3,
    [string]$DepotPublic = '',
    [string]$Makensis = '',
    [switch]$SansInstallateur,
    [switch]$ExigerInstallateur
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

# Premiere ligne du main.js de remplacement de jlvi-ui\build.rs (constante MARQUE_REMPLACEMENT), relue a l'etape 1.
$MARQUE = '// JLVI : page de remplacement ' + [char]0x00E9 + 'crite par jlvi-ui/build.rs (ui/dist manquait).'
$EXE_JEU = 'game_scarlett_master.exe'
$PRODUITS = @('jlvi-launcher.exe', 'jlvi-lanceur.exe')
$CONTENU = @('jlvi-launcher.exe', 'jlvi-lanceur.exe', 'LICENSE', 'version.txt', 'empreintes-sha256.txt')
$VARIABLE_ID = 'JLVI_IDENTIFIANT_VERSION'
$VARIABLE_DEPOT = 'JLVI_DEPOT_PUBLIC'
$PAQUETS = @('-p', 'jlvi-cli', '-p', 'jlvi-ui')

$script:Refus = New-Object System.Collections.Generic.List[string]
function Add-Refus([string]$Message) { $script:Refus.Add($Message); Write-Host "  REFUS : $Message" }
function Stop-Refus([string]$Message) { if ($Message) { Add-Refus $Message }; throw 'JLVI-REFUS' }
function Write-Ok([string]$Message) { Write-Host "  ok : $Message" }

function Get-Plein([string]$Chemin) {
    return $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Chemin).TrimEnd('\')
}
# Vrai si $Chemin est $Dossier ou est dedans.
function Test-Dedans([string]$Chemin, [string]$Dossier) {
    return ($Chemin.TrimEnd('\') + '\').StartsWith($Dossier.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)
}
# Vrai si $Chemin ou un de ses parents contient l'exe du jeu (le chemin du jeu n'est jamais ecrit ici).
function Test-DossierDuJeu([string]$Chemin) {
    $d = $Chemin
    while ($d) {
        if (Test-Path -LiteralPath (Join-Path $d $EXE_JEU) -PathType Leaf) { return $true }
        $d = Split-Path -Parent $d
    }
    return $false
}

function Invoke-Git([string[]]$Arguments) {
    $ancien = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $lignes = @(& git -C $script:Racine -c core.quotepath=off @Arguments 2>$null); $code = $LASTEXITCODE }
    finally { $ErrorActionPreference = $ancien }
    return [pscustomobject]@{ Code = $code; Texte = (($lignes | ForEach-Object { "$_" }) -join "`n").Trim(); Lignes = $lignes }
}

# Lance une commande en affichant sa sortie en retrait ; rend son code de sortie.
function Invoke-Affiche([string]$Titre, [scriptblock]$Bloc) {
    Write-Host "  -> $Titre"
    $ancien = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    $global:LASTEXITCODE = 0
    try { & $Bloc 2>&1 | ForEach-Object { Write-Host ('     | ' + $_) }; $code = $global:LASTEXITCODE }
    finally { $ErrorActionPreference = $ancien }
    return $code
}

# Problemes de ui\dist : page d'accueil ou main.js absents, main.js vide ou page de remplacement de build.rs.
function Get-ProblemesDist([string]$Dist) {
    $p = @()
    if (-not (Test-Path -LiteralPath (Join-Path $Dist 'index.html') -PathType Leaf)) { $p += 'ui\dist\index.html absent' }
    $mainJs = Join-Path $Dist 'main.js'
    if (-not (Test-Path -LiteralPath $mainJs -PathType Leaf)) { return $p + 'ui\dist\main.js absent' }
    $texte = [IO.File]::ReadAllText($mainJs, [Text.Encoding]::UTF8).TrimStart([char]0xFEFF)
    if ($texte.Trim().Length -eq 0) { $p += 'ui\dist\main.js vide' }
    elseif ($texte.StartsWith($MARQUE) -or $texte.Contains($MARQUE)) {
        $p += 'ui\dist\main.js est la page de remplacement ecrite par jlvi-ui/build.rs (interface non construite) : une version publiee ne la contient jamais'
    }
    return $p
}

# Noms des motifs propres a ce PC trouves dans un fichier binaire (UTF-8 et UTF-16, sans casse). Valeurs jamais affichees.
function Find-Prive([string]$Fichier, $Motifs) {
    $latin = [Text.Encoding]::GetEncoding(28591)
    $contenu = $latin.GetString([IO.File]::ReadAllBytes($Fichier))
    $trouves = @()
    foreach ($m in $Motifs) {
        $vu = $false
        foreach ($v in (@($m.Valeur, $m.Valeur.Replace('\', '/'), $m.Valeur.Replace('\', '\\')) | Select-Object -Unique)) {
            foreach ($a in @($latin.GetString([Text.Encoding]::UTF8.GetBytes($v)), $latin.GetString([Text.Encoding]::Unicode.GetBytes($v)))) {
                if ($contenu.IndexOf($a, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $vu = $true; break }
            }
            if ($vu) { break }
        }
        if ($vu) { $trouves += $m.Nom }
    }
    return $trouves
}

function Get-Sha256([string]$Fichier) { return (Get-FileHash -LiteralPath $Fichier -Algorithm SHA256).Hash.ToLowerInvariant() }

function Write-Utf8([string]$Fichier, [string]$Texte) {
    [IO.File]::WriteAllText($Fichier, $Texte, (New-Object System.Text.UTF8Encoding $false))
}

# ---------------------------------------------------------------------------------------------------------------------
# Parametres, depot, identifiant
# ---------------------------------------------------------------------------------------------------------------------
if (-not $Verifier -and -not $Sortie) {
    Write-Host 'ERREUR : -Sortie <dossier neuf> est obligatoire pour construire (ou -Verifier pour seulement verifier).'
    exit 2
}
if (-not (Test-Path -LiteralPath $Depot -PathType Container)) { Write-Host "ERREUR : depot introuvable : $Depot"; exit 2 }
# Meme regle que jlvi_core::versions::depot_valide : https://github.com/<compte>/<depot>, rien d'autre.
$DepotPublic = $DepotPublic.Trim().TrimEnd('/')
if ($DepotPublic -and ($DepotPublic -cnotmatch '^https://github\.com/[A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?/[A-Za-z0-9._-]{1,100}$' -or $DepotPublic -match '/\.{1,2}$')) {
    Write-Host "ERREUR : -DepotPublic doit etre https://github.com/<compte>/<depot> : $DepotPublic"
    exit 2
}
if ($SansInstallateur -and $ExigerInstallateur) { Write-Host 'ERREUR : -SansInstallateur et -ExigerInstallateur s''excluent.'; exit 2 }
$script:Racine = (Resolve-Path -LiteralPath $Depot).ProviderPath.TrimEnd('\')
$haut = Invoke-Git @('rev-parse', '--show-toplevel')
if ($haut.Code -ne 0 -or -not $haut.Texte) { Write-Host "ERREUR : pas un depot git : $($script:Racine)"; exit 2 }
$script:Racine = $haut.Texte.Replace('/', '\').TrimEnd('\')
$Racine = $script:Racine
$tete = Invoke-Git @('rev-parse', 'HEAD')
if ($tete.Code -ne 0) { Write-Host 'ERREUR : HEAD illisible (depot sans commit ?)'; exit 2 }
$sha = $tete.Texte
$court = (Invoke-Git @('rev-parse', '--short=7', 'HEAD')).Texte
$etiquette = ''
$tag = Invoke-Git @('describe', '--tags', '--exact-match', 'HEAD')
if ($tag.Code -eq 0) { $etiquette = $tag.Texte }
$dateCommit = (Invoke-Git @('log', '-1', '--format=%cd', '--date=format:%Y-%m-%d', 'HEAD')).Texte
$identifiant = $(if ($etiquette) { $etiquette } else { $court }) + '-' + $dateCommit
$versionCargo = '?'
$toml = Join-Path $Racine 'Cargo.toml'
if (Test-Path -LiteralPath $toml) {
    $m = [regex]::Match([IO.File]::ReadAllText($toml), '(?ms)^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"')
    if ($m.Success) { $versionCargo = $m.Groups[1].Value }
}
if (-not $Cible) { if ($env:CARGO_TARGET_DIR) { $Cible = $env:CARGO_TARGET_DIR } else { $Cible = Join-Path $Racine 'target' } }
$CiblePlein = Get-Plein $Cible
$SortiePlein = ''
if ($Sortie) { $SortiePlein = Get-Plein $Sortie }
$cargoHome = $env:CARGO_HOME
if (-not $cargoHome) { $cargoHome = Join-Path $env:USERPROFILE '.cargo' }
# -Ctarget-feature=+crt-static : comme .cargo\config.toml, que CARGO_ENCODED_RUSTFLAGS remplace (revue de securite I4).
$drapeaux = @("--remap-path-prefix=$Racine=jlvi", "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$CiblePlein=cible", '-Clink-arg=/PDBALTPATH:%_PDB%', '-Ctarget-feature=+crt-static')
$commandeCargo = "cargo build --release --locked --offline -j $Taches $($PAQUETS -join ' ')"
$dist = Join-Path $Racine 'ui\dist'

$envAvant = @{}
foreach ($n in @('CARGO_TARGET_DIR', 'CARGO_INCREMENTAL', 'CARGO_ENCODED_RUSTFLAGS', $VARIABLE_ID, $VARIABLE_DEPOT, 'npm_config_update_notifier')) {
    $envAvant[$n] = [Environment]::GetEnvironmentVariable($n)
}
$provisoire = ''
$publie = $false
$codeSortie = 0

Write-Host "construire-version.ps1 - version publiable du lanceur JLVI ($(if ($Verifier) { 'mode -Verifier : rien ne sera construit ni ecrit' } else { 'construction' }))"
Write-Host "Depot          : $Racine"
Write-Host "Commit         : $sha (etiquette : $(if ($etiquette) { $etiquette } else { 'aucune' }))"
Write-Host "Identifiant    : $identifiant  ($VARIABLE_ID, lu par jlvi_core::IDENTIFIANT_VERSION)"
Write-Host "Version Cargo  : $versionCargo"
Write-Host "Cible cargo    : $CiblePlein"
Write-Host "Sortie         : $(if ($SortiePlein) { $SortiePlein } else { '(aucune)' })"
Write-Host "Depot public   : $(if ($DepotPublic) { "$DepotPublic ($VARIABLE_DEPOT, bouton de la page des versions)" } else { '(aucun : pas de bouton des versions)' })"
Write-Host ''
Write-Host 'PLAN'
Write-Host '  1. etat : outils, arbre git propre, marque de build.rs, dossier de sortie, espace libre'
Write-Host '  2. controles : verifier-publication.ps1 -Branche HEAD, verifier-securite.ps1, verifier-confidentialite.ps1 -Branche HEAD, tester-tout.ps1'
Write-Host '  3. interface : pnpm run build (dans ui\), puis refus si ui\dist\main.js est la page de remplacement'
Write-Host "  4. release : $commandeCargo"
Write-Host "       CARGO_TARGET_DIR=$CiblePlein  CARGO_INCREMENTAL=0  $VARIABLE_ID=$identifiant"
Write-Host "       CARGO_ENCODED_RUSTFLAGS : $($drapeaux -join ' ')  (remplace RUSTFLAGS)"
Write-Host '  5. relecture : arbre propre, ui\dist, date de jlvi-lanceur.exe, jlvi-launcher.exe --version, aucun nom ni chemin de ce PC dans les exe, verifier-binaires.ps1 -Exiger'
Write-Host "  6. sortie : $($CONTENU -join ', ') ; rien d'autre"
Write-Host "  7. paquets : empaqueter-version.ps1 : JLVI-$identifiant-win64.zip, JLVI-$identifiant-setup.exe (si makensis.exe ; jamais lance), SHA256SUMS.txt"
if ($etiquette -and $versionCargo -ne '?' -and -not $etiquette.Contains($versionCargo)) {
    Write-Host "  AVERTISSEMENT : l'etiquette $etiquette ne contient pas la version $versionCargo de Cargo.toml"
}

try {
    # -----------------------------------------------------------------------------------------------------------------
    # 1. Etat
    # -----------------------------------------------------------------------------------------------------------------
    Write-Host ''
    Write-Host '1. ETAT'
    $statut = Invoke-Git @('status', '--porcelain=v1', '--untracked-files=all', '--ignore-submodules=none')
    if ($statut.Code -ne 0) { Stop-Refus 'git status a echoue' }
    $sales = @($statut.Lignes | Where-Object { "$_".Trim() })
    if ($sales.Count) {
        foreach ($l in ($sales | Select-Object -First 10)) { Write-Host "     | $l" }
        Stop-Refus "arbre git pas propre : $($sales.Count) fichier(s) modifie(s), indexe(s) ou non suivi(s). Valider ou ranger d'abord : une version publiee correspond a un commit."
    }
    Write-Ok "arbre git propre (commit $court)"
    if ($identifiant -notmatch '^[0-9A-Za-z][0-9A-Za-z._+-]*-\d{4}-\d{2}-\d{2}$') { Add-Refus "identifiant de version mal forme : $identifiant" }
    foreach ($o in @('git', 'cargo', 'pnpm')) {
        if (Get-Command $o -ErrorAction SilentlyContinue) { Write-Ok "$o present" } else { Add-Refus "$o introuvable" }
    }
    if (Test-Path -LiteralPath (Join-Path $Racine 'ui\node_modules\typescript\package.json') -PathType Leaf) { Write-Ok 'ui\node_modules present (typescript)' }
    else { Add-Refus "ui\node_modules absent : lancer d'abord, a la main, pnpm -C ui install --frozen-lockfile (reseau ; jamais par ce script)" }
    foreach ($f in @('ui\package.json', 'LICENSE')) {
        if (-not (Test-Path -LiteralPath (Join-Path $Racine $f) -PathType Leaf)) { Add-Refus "$f absent du depot" }
    }
    $buildRs = Join-Path $Racine 'jlvi-ui\build.rs'
    $mb = $null
    if (Test-Path -LiteralPath $buildRs) { $mb = [regex]::Match([IO.File]::ReadAllText($buildRs, [Text.Encoding]::UTF8), 'const MARQUE_REMPLACEMENT: &str = "([^"]*)";') }
    if ($null -eq $mb -or -not $mb.Success) { Add-Refus 'jlvi-ui\build.rs : constante MARQUE_REMPLACEMENT introuvable' }
    elseif ($mb.Groups[1].Value -cne $MARQUE) { Add-Refus 'la marque de jlvi-ui\build.rs differe de celle de ce script : mettre ce script a jour avant de publier' }
    else { Write-Ok 'marque de la page de remplacement identique a jlvi-ui\build.rs' }
    # ui\dist tel qu'il est : ce que toute compilation de jlvi-ui embarquerait maintenant (cargo test y compris, qui
    # ecrit la page de remplacement si ui\dist manque). Refuse en -Verifier ; en construction, simple note, car
    # pnpm run build le remplace et le resultat est relu aux etapes 3 et 5.
    if (Test-Path -LiteralPath $dist) {
        $pb = @(Get-ProblemesDist $dist)
        if (-not $pb.Count) { Write-Ok "ui\dist actuel correct$(if (-not $Verifier) { ' (sera reconstruit par pnpm run build)' })" }
        elseif ($Verifier) { foreach ($x in $pb) { Add-Refus "$x ; pnpm -C ui build le remplace (la construction le fait d'elle-meme)" } }
        else { Write-Host "  note : ui\dist actuel refusable ($($pb -join ' ; ')) : pnpm run build va le remplacer, puis il sera relu" }
    } else { Write-Ok 'ui\dist absent : pnpm run build le construira' }
    foreach ($d in @(@('depot', $Racine), @('dossier cible de cargo', $CiblePlein))) {
        if (Test-DossierDuJeu $d[1]) { Add-Refus "$($d[0]) dans le dossier du jeu ($EXE_JEU trouve) : jamais" }
    }
    $disques = @($CiblePlein)
    if ($SortiePlein) {
        $disques += $SortiePlein
        $avant = $script:Refus.Count
        if (Test-Path -LiteralPath $SortiePlein -PathType Leaf) { Add-Refus 'la sortie est un fichier' }
        elseif ((Test-Path -LiteralPath $SortiePlein) -and @(Get-ChildItem -LiteralPath $SortiePlein -Force).Count) { Add-Refus 'dossier de sortie non vide : en donner un neuf (absent ou vide)' }
        if ((Test-Dedans $SortiePlein $Racine) -or (Test-Dedans $Racine $SortiePlein)) { Add-Refus 'dossier de sortie dans le depot (ou qui le contient)' }
        if ((Test-Dedans $SortiePlein $CiblePlein) -or (Test-Dedans $CiblePlein $SortiePlein)) { Add-Refus 'dossier de sortie dans le dossier cible de cargo (ou qui le contient)' }
        if (Test-DossierDuJeu $SortiePlein) { Add-Refus "dossier de sortie dans le dossier du jeu ($EXE_JEU trouve) : jamais" }
        if ($script:Refus.Count -eq $avant) { Write-Ok 'dossier de sortie neuf, hors du depot, de la cible et du jeu' }
    }
    foreach ($p in @($disques | ForEach-Object { [IO.Path]::GetPathRoot($_) } | Sort-Object -Unique)) {
        try {
            $libre = (New-Object System.IO.DriveInfo $p).AvailableFreeSpace / 1GB
            if ($libre -lt $MinGio) { Add-Refus ('{0} : {1:N1} Gio libres, {2} exiges' -f $p, $libre, $MinGio) }
            else { Write-Ok ('{0} : {1:N1} Gio libres' -f $p, $libre) }
        } catch { Write-Host "  AVERTISSEMENT : espace libre illisible pour $p" }
    }

    # -----------------------------------------------------------------------------------------------------------------
    # 2. Controles de outils\ (aucun saute ; tester-tout.ps1, long, seulement si rien n'est deja refuse)
    # -----------------------------------------------------------------------------------------------------------------
    Write-Host ''
    Write-Host '2. CONTROLES'
    $env:CARGO_TARGET_DIR = $CiblePlein
    $env:CARGO_INCREMENTAL = '0'
    Remove-Item -LiteralPath "Env:\$VARIABLE_ID" -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath "Env:\$VARIABLE_DEPOT" -ErrorAction SilentlyContinue
    $outils = Join-Path $Racine 'outils'
    $controles = @(
        @('verifier-publication.ps1', @('-Depot', $Racine, '-Branche', 'HEAD')),
        @('verifier-securite.ps1', @('-Racine', $Racine)),
        @('verifier-confidentialite.ps1', @('-Depot', $Racine, '-Branche', 'HEAD')),
        @('tester-tout.ps1', @())
    )
    foreach ($c in $controles) {
        $p = Join-Path $outils $c[0]
        if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { Add-Refus "controle absent : outils\$($c[0])"; continue }
        if ($c[0] -eq 'tester-tout.ps1' -and $script:Refus.Count) { Write-Host '  tester-tout.ps1 non lance : corriger d''abord les refus ci-dessus'; continue }
        $a = $c[1]
        $code = Invoke-Affiche $c[0] { & powershell -NoProfile -ExecutionPolicy Bypass -File $p @a }
        if ($code -ne 0) { Add-Refus "$($c[0]) : code $code" } else { Write-Ok $c[0] }
    }

    if ($Verifier) {
        Write-Host ''
        if ($script:Refus.Count) { throw 'JLVI-REFUS' }
        Write-Host 'RESULTAT : OK - tous les controles passent ; rien n''a ete construit (mode -Verifier).'
        Write-Host 'Pour construire : powershell -NoProfile -ExecutionPolicy Bypass -File outils\construire-version.ps1 -Sortie <dossier neuf>'
        $codeSortie = 0
    } else {
        if ($script:Refus.Count) { throw 'JLVI-REFUS' }

        # -------------------------------------------------------------------------------------------------------------
        # 3. Interface
        # -------------------------------------------------------------------------------------------------------------
        Write-Host ''
        Write-Host '3. INTERFACE'
        $env:npm_config_update_notifier = 'false'
        Push-Location -LiteralPath (Join-Path $Racine 'ui')
        try { $code = Invoke-Affiche 'pnpm run build (dans ui\)' { & pnpm run build } } finally { Pop-Location }
        if ($code -ne 0) { Stop-Refus "pnpm run build : code $code" }
        $pb = @(Get-ProblemesDist $dist)
        if ($pb.Count) { foreach ($x in $pb) { Add-Refus $x }; Stop-Refus '' }
        $mainJs = Join-Path $dist 'main.js'
        $dateMainJs = (Get-Item -LiteralPath $mainJs).LastWriteTimeUtc
        $shaMainJs = Get-Sha256 $mainJs
        Write-Ok "ui\dist construit, main.js n'est pas la page de remplacement (SHA-256 $shaMainJs)"

        # -------------------------------------------------------------------------------------------------------------
        # 4. Release
        # -------------------------------------------------------------------------------------------------------------
        Write-Host ''
        Write-Host '4. RELEASE'
        Set-Item -LiteralPath "Env:\$VARIABLE_ID" -Value $identifiant
        if ($DepotPublic) { Set-Item -LiteralPath "Env:\$VARIABLE_DEPOT" -Value $DepotPublic }
        $env:CARGO_ENCODED_RUSTFLAGS = $drapeaux -join [string][char]0x1f
        $j = $Taches
        Push-Location -LiteralPath $Racine
        try { $code = Invoke-Affiche $commandeCargo { & cargo build --release --locked --offline -j $j @PAQUETS } } finally { Pop-Location }
        if ($code -ne 0) { Stop-Refus "cargo build --release : code $code" }

        # -------------------------------------------------------------------------------------------------------------
        # 5. Relecture
        # -------------------------------------------------------------------------------------------------------------
        Write-Host ''
        Write-Host '5. RELECTURE'
        $sales = @((Invoke-Git @('status', '--porcelain=v1', '--untracked-files=all')).Lignes | Where-Object { "$_".Trim() })
        if ($sales.Count) { Stop-Refus "la construction a modifie l'arbre git ($($sales.Count) fichier(s)) : le commit ne decrit plus ce qui a ete construit" }
        $pb = @(Get-ProblemesDist $dist)
        if ($pb.Count) { foreach ($x in $pb) { Add-Refus $x }; Stop-Refus '' }
        $release = Join-Path $CiblePlein 'release'
        foreach ($exe in $PRODUITS) { if (-not (Test-Path -LiteralPath (Join-Path $release $exe) -PathType Leaf)) { Add-Refus "$exe absent de $release" } }
        if ($script:Refus.Count) { Stop-Refus '' }
        if ((Get-Item -LiteralPath (Join-Path $release 'jlvi-lanceur.exe')).LastWriteTimeUtc -lt $dateMainJs) {
            Stop-Refus 'jlvi-lanceur.exe est plus ancien que ui\dist\main.js : l''interface embarquee peut etre ancienne (cargo clean -p jlvi-ui --release, puis relancer)'
        }
        Write-Ok 'jlvi-lanceur.exe plus recent que ui\dist\main.js'
        $ancien = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        try { $affiche = (& (Join-Path $release 'jlvi-launcher.exe') --version 2>$null | Out-String).Trim() } finally { $ErrorActionPreference = $ancien }
        if (-not $affiche.Contains("($identifiant)")) { Stop-Refus "jlvi-launcher.exe --version affiche '$affiche', sans l'identifiant $identifiant" }
        Write-Ok "jlvi-launcher.exe --version : $affiche"
        $motifs = @()
        $commun = (Invoke-Git @('rev-parse', '--path-format=absolute', '--git-common-dir')).Texte.Replace('/', '\')
        $principal = $(if ($commun -match '\\\.git$') { Split-Path -Parent $commun } else { $Racine })
        foreach ($m in @(@('nom d''utilisateur de ce PC', $env:USERNAME), @('nom de ce PC', $env:COMPUTERNAME), @('dossier du profil', $env:USERPROFILE),
                @('dossier du depot', $Racine), @('dossier principal du depot', $principal), @('dossier qui contient le depot', (Split-Path -Parent $principal)),
                @('dossier cible de cargo', $CiblePlein), @('dossier de cargo', $cargoHome))) {
            if ($m[1] -and "$($m[1])".Length -ge 3) { $motifs += [pscustomobject]@{ Nom = $m[0]; Valeur = "$($m[1])".TrimEnd('\') } }
        }
        foreach ($exe in $PRODUITS) {
            $vus = @(Find-Prive (Join-Path $release $exe) $motifs)
            if ($vus.Count) { Add-Refus "$exe contient : $($vus -join ', ') (valeurs non affichees)" } else { Write-Ok "$exe : aucun nom ni chemin de ce PC" }
        }
        # Durcissement des exe (revue de securite I4) : imports, DependentLoadFlags, manifeste asInvoker.
        $binaires = Join-Path $Racine 'outils\verifier-binaires.ps1'
        if (-not (Test-Path -LiteralPath $binaires -PathType Leaf)) { Add-Refus 'controle absent : outils\verifier-binaires.ps1' }
        else {
            $code = Invoke-Affiche 'verifier-binaires.ps1 -Exiger' { & powershell -NoProfile -ExecutionPolicy Bypass -File $binaires -Dossier $release -Exiger }
            if ($code -ne 0) { Add-Refus "verifier-binaires.ps1 : code $code (exe non durcis)" } else { Write-Ok 'exe durcis (verifier-binaires.ps1)' }
        }
        if ($script:Refus.Count) { Stop-Refus '' }

        # -------------------------------------------------------------------------------------------------------------
        # 6. Sortie : liste fermee, dossier provisoire voisin, puis renommage
        # -------------------------------------------------------------------------------------------------------------
        Write-Host ''
        Write-Host '6. SORTIE'
        $parent = Split-Path -Parent $SortiePlein
        if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
        $provisoire = Join-Path $parent ('.' + (Split-Path -Leaf $SortiePlein) + '.en-cours-' + [guid]::NewGuid().ToString('N').Substring(0, 6))
        New-Item -ItemType Directory -Path $provisoire | Out-Null
        foreach ($exe in $PRODUITS) { Copy-Item -LiteralPath (Join-Path $release $exe) -Destination (Join-Path $provisoire $exe) }
        Copy-Item -LiteralPath (Join-Path $Racine 'LICENSE') -Destination (Join-Path $provisoire 'LICENSE')
        $ancien = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        Push-Location -LiteralPath $Racine
        try { $rustc = (& rustc -V 2>$null | Out-String).Trim() } finally { Pop-Location; $ErrorActionPreference = $ancien }
        Write-Utf8 (Join-Path $provisoire 'version.txt') ((@(
                    "JLVI $versionCargo ($identifiant)",
                    "identifiant : $identifiant",
                    "commit : $sha",
                    "etiquette : $(if ($etiquette) { $etiquette } else { 'aucune' })",
                    "date du commit : $dateCommit",
                    "construite le : $((Get-Date).ToString('yyyy-MM-dd HH:mm')) (heure locale)",
                    "chaine Rust : $rustc",
                    "interface : ui/dist/main.js, SHA-256 $shaMainJs",
                    "depot public : $(if ($DepotPublic) { $DepotPublic } else { 'aucun (pas de bouton des versions)' })",
                    'contenu : jlvi-launcher.exe (ligne de commande), jlvi-lanceur.exe (fenetre), LICENSE (GPL-3.0-or-later), version.txt, empreintes-sha256.txt',
                    'aucun fichier du jeu ; source : le depot JLVI au commit ci-dessus'
                ) -join "`n") + "`n")
        $empreintes = foreach ($f in @('jlvi-launcher.exe', 'jlvi-lanceur.exe', 'LICENSE', 'version.txt')) { "$(Get-Sha256 (Join-Path $provisoire $f))  $f" }
        Write-Utf8 (Join-Path $provisoire 'empreintes-sha256.txt') (($empreintes -join "`n") + "`n")
        $noms = @(Get-ChildItem -LiteralPath $provisoire -Force | ForEach-Object { $_.Name } | Sort-Object)
        if (($noms -join '|') -ne ((@($CONTENU) | Sort-Object) -join '|')) { Stop-Refus "contenu inattendu dans la sortie : $($noms -join ', ')" }
        foreach ($l in $empreintes) {
            $h, $f = $l -split '  ', 2
            if ((Get-Sha256 (Join-Path $provisoire $f)) -ne $h) { Stop-Refus "empreinte relue differente pour $f" }
        }
        # 7. Paquets : zip, installateur par utilisateur et SHA256SUMS.txt, dans le dossier provisoire.
        Write-Host ''
        Write-Host '7. PAQUETS'
        $empaqueter = Join-Path $Racine 'outils\empaqueter-version.ps1'
        if (-not (Test-Path -LiteralPath $empaqueter -PathType Leaf)) { Stop-Refus 'outils\empaqueter-version.ps1 absent' }
        $argsPaquets = @('-Dossier', $provisoire, '-Identifiant', $identifiant, '-Version', $versionCargo, '-DateCommit', $dateCommit)
        if ($Makensis) { $argsPaquets += @('-Makensis', $Makensis) }
        if ($SansInstallateur) { $argsPaquets += '-SansInstallateur' }
        if ($ExigerInstallateur) { $argsPaquets += '-ExigerInstallateur' }
        $code = Invoke-Affiche 'empaqueter-version.ps1' { & powershell -NoProfile -ExecutionPolicy Bypass -File $empaqueter @argsPaquets }
        if ($code -ne 0) { Stop-Refus "empaqueter-version.ps1 : code $code" }
        $paquets = @("JLVI-$identifiant-win64.zip", 'SHA256SUMS.txt')
        if (Test-Path -LiteralPath (Join-Path $provisoire "JLVI-$identifiant-setup.exe")) { $paquets += "JLVI-$identifiant-setup.exe" }
        $noms = @(Get-ChildItem -LiteralPath $provisoire -Force | ForEach-Object { $_.Name } | Sort-Object)
        if (($noms -join '|') -ne ((@($CONTENU) + $paquets | Sort-Object) -join '|')) { Stop-Refus "contenu inattendu apres les paquets : $($noms -join ', ')" }
        Write-Ok "paquets : $($paquets -join ', ')"

        if (Test-Path -LiteralPath $SortiePlein) { Remove-Item -LiteralPath $SortiePlein }
        Move-Item -LiteralPath $provisoire -Destination $SortiePlein
        $publie = $true
        foreach ($l in $empreintes) { Write-Host "  $l" }
        Write-Host ''
        Write-Host "RESULTAT : OK - version $identifiant dans $SortiePlein"
        $codeSortie = 0
    }
} catch {
    if ("$($_.Exception.Message)" -eq 'JLVI-REFUS') {
        Write-Host ''
        Write-Host "RESULTAT : ECHEC - $($script:Refus.Count) refus ; rien n'est publie."
        foreach ($r in $script:Refus) { Write-Host "  - $r" }
        $codeSortie = 1
    } else {
        Write-Host "ERREUR : $($_.Exception.Message)"
        $codeSortie = 2
    }
} finally {
    foreach ($n in $envAvant.Keys) { [Environment]::SetEnvironmentVariable($n, $envAvant[$n]) }
    if ($provisoire -and -not $publie -and (Test-Path -LiteralPath $provisoire)) { Remove-Item -LiteralPath $provisoire -Recurse -Force }
}
exit $codeSortie
