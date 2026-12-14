<#
.SYNOPSIS
    Acceptance test of outils\verifier-securite.ps1 (task T06 of the JLVI launcher specification).

.DESCRIPTION
    1. vodka's launcher must be REPORTED: reqwest, automatic update, RunAs, reg add, HKLM,
       Set-ItemProperty HKLM:, nvprofile, F:/UserData, LARP_MFG_UNLOCKER set by default. In three parts:
       1a. the frozen extract of vodka's launcher, written further down in this script (lines of vodka v0.5.5 copied
           as they are), written to the temporary folder then checked: runs everywhere, also on a clone;
       1b. the real vodka launcher (see -Vodka, read WITHOUT changing anything; the folder must be unchanged after
           the check);
       1c. faithfulness of the extract: each of its lines must be found, in order, in the original file.
       1b and 1c need the vodka-src folder, outside the repository. When it is missing from its default place, they
       are reported as "[saut] ... sautée : référence absente (...)" and counted, never passed silently; when it is
       given by -Vodka or by $env:JLVI_VODKA but missing, it is a failure.
    2. An empty folder, then a clean launcher skeleton (Tauri 2 with reqwest pulled in by tauri, local CSP,
       marked exceptions) created in a temporary folder must PASS.
    3. A fake .rs file containing reqwest::get("http://x") must be reported.
    4. Various cases: marker refused on a write API, calls over several lines, remote or null CSP,
       network crate pulled in by our code, Tauri permissions, removal of a variable not reported, etc.
    Everything is written to a temporary folder (%TEMP%\jlvi-t06-xxxxxxxx), deleted at the end.
    Exit code: 0 if everything that ran passes (skipped comparisons included, and counted), 1 otherwise.

.PARAMETER Verificateur
    Script to test. Default: verifier-securite.ps1 next to this script.
.PARAMETER Vodka
    Folder of vodka's launcher (read only). Default: $env:JLVI_VODKA, otherwise vodka-src\launcher in the folder
    that contains the main repository (found through git, also from a git worktree).
.PARAMETER Garder
    Does not delete the temporary folder (to inspect it).

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-verifier-securite.ps1
#>
#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$Verificateur = '',
    [string]$Vodka = '',
    [switch]$Garder
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (-not $Verificateur) { $Verificateur = Join-Path $PSScriptRoot 'verifier-securite.ps1' }
# Donne (parametre ou variable d'environnement) : doit exister ; par defaut : celui de ce PC, s'il existe.
$vodkaDonne = [bool]($Vodka -or $env:JLVI_VODKA)
if (-not $Vodka -and $env:JLVI_VODKA) { $Vodka = $env:JLVI_VODKA }
if (-not $Vodka) {
    # Dossier qui contient le depot principal : parent du dossier .git commun a tous les arbres de travail.
    $ancien = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { $commun = @(& git -C $PSScriptRoot rev-parse --path-format=absolute --git-common-dir 2>$null) -join '' }
    finally { $ErrorActionPreference = $ancien }
    if ($commun) {
        $commun = $commun.Trim() -replace '/', '\'
        $principal = if ($commun -match '\\\.git$') { Split-Path -Parent $commun } else { $commun }
        $Vodka = Join-Path (Split-Path -Parent $principal) 'vodka-src\launcher'
    }
}

$script:Echecs = 0
$script:Reussites = 0
$script:Sautes = 0

function Test-Condition([bool]$Condition, [string]$Texte) {
    if ($Condition) { $script:Reussites++; Write-Host ('  OK     ' + $Texte) }
    else { $script:Echecs++; Write-Host ('  ECHEC  ' + $Texte) }
}

# Comparaison sautee (reference absente de son emplacement par defaut) : annoncee par « [saut] », comptee, jamais reussie
function Write-Saut([string]$Quoi, [string]$Detail) {
    $script:Sautes++
    Write-Host ('  [saut] ' + $Quoi + ' : sautée : référence absente (' + $Detail + ')')
}

function New-Fichier([string]$Chemin, [string]$Contenu) {
    $d = Split-Path -Parent $Chemin
    if (-not (Test-Path -LiteralPath $d)) { New-Item -ItemType Directory -Path $d -Force | Out-Null }
    [System.IO.File]::WriteAllText($Chemin, $Contenu, (New-Object System.Text.UTF8Encoding $false))
}

function Get-Liste($Rapport, [string]$Nom) {
    if ($null -eq $Rapport) { return @() }
    $p = $Rapport.PSObject.Properties[$Nom]
    if ($null -eq $p -or $null -eq $p.Value) { return @() }
    return @($p.Value)
}

# Empreinte (chemin, taille, date) de tous les fichiers d'un dossier, hors node_modules/target/.git.
function Get-EmpreinteDossier([string]$Dossier) {
    $lignes = New-Object System.Collections.Generic.List[string]
    $pile = New-Object System.Collections.Generic.Stack[string]
    $pile.Push($Dossier)
    while ($pile.Count -gt 0) {
        $d = $pile.Pop()
        foreach ($s in [System.IO.Directory]::GetDirectories($d)) {
            $nom = [System.IO.Path]::GetFileName($s)
            if (@('node_modules', 'target', '.git') -contains $nom) { continue }
            $pile.Push($s)
        }
        foreach ($f in [System.IO.Directory]::GetFiles($d)) {
            $i = New-Object System.IO.FileInfo $f
            $lignes.Add(('{0}|{1}|{2}' -f $i.FullName, $i.Length, $i.LastWriteTimeUtc.Ticks))
        }
    }
    $lignes.Sort()
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $octets = [System.Text.Encoding]::UTF8.GetBytes(($lignes -join "`n"))
    return ([System.BitConverter]::ToString($sha.ComputeHash($octets))).Replace('-', '') + ' (' + $lignes.Count + ' fichiers)'
}

$tmpBase = [System.IO.Path]::GetTempPath()
$tmpRacine = Join-Path $tmpBase ('jlvi-t06-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Path $tmpRacine | Out-Null
$rapports = Join-Path $tmpRacine 'rapports'
New-Item -ItemType Directory -Path $rapports | Out-Null

function Invoke-Verificateur([string]$Racine, [string]$Nom) {
    $rapport = Join-Path $rapports ($Nom + '.json')
    $sortie = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $Verificateur -Racine $Racine -Rapport $rapport -Silencieux
    $code = $LASTEXITCODE
    $r = $null
    if (Test-Path -LiteralPath $rapport) { $r = [System.IO.File]::ReadAllText($rapport, [System.Text.Encoding]::UTF8) | ConvertFrom-Json }
    $resultat = ''
    foreach ($l in @($sortie)) { if ("$l" -match '^RESULTAT') { $resultat = "$l" } }
    Write-Host ('  (controle de ' + $Racine + ' : code ' + $code + ' ; ' + $resultat + ')')
    return [pscustomobject]@{ Code = $code; Rapport = $r }
}

function Test-Present($Liste, [string]$Fichier, [string]$Code, [int]$Ligne, [string]$Texte) {
    $n = @($Liste | Where-Object { $_.fichier -eq $Fichier -and $_.code -eq $Code -and ($Ligne -le 0 -or $_.ligne -eq $Ligne) }).Count
    Test-Condition ($n -ge 1) $Texte
}

function Test-Absent($Liste, [string]$Fichier, [int]$Ligne, [string]$Texte) {
    $n = @($Liste | Where-Object { $_.fichier -eq $Fichier -and $_.ligne -eq $Ligne }).Count
    Test-Condition ($n -eq 0) $Texte
}

# Les trouvailles attendues dans le lanceur de vodka, ou dans son extrait fige (controles 1a et 1b)
function Test-RapportVodka($Res) {
    $v = @(Get-Liste $Res.Rapport 'violations')
    $t = @(Get-Liste $Res.Rapport 'tolerees')
    Test-Condition ($Res.Code -eq 1) ('code de sortie 1 (obtenu : ' + $Res.Code + ')')
    Test-Condition (@($v | Where-Object { $_.regle -eq 'S4' -and $_.motif -match 'reqwest' -and $_.fichier -match 'Cargo\.toml$' }).Count -ge 1) 'S4 : reqwest dans Cargo.toml'
    Test-Condition (@($v | Where-Object { $_.regle -eq 'S4' -and $_.motif -match 'reqwest' -and $_.fichier -match '\.rs$' }).Count -ge 1) 'S4 : reqwest:: dans le code Rust'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S4-CRATE' -and $_.fichier -match 'Cargo\.lock$' -and $_.message -match 'reqwest 0\.12' }).Count -ge 1) 'S4 : reqwest 0.12 tire par le lanceur, dans Cargo.lock'
    Test-Condition (@($t | Where-Object { $_.crate -eq 'reqwest' -and $_.tiree_par -match '^tauri ' }).Count -ge 1) 'S4 : reqwest 0.13 tire seulement par tauri, tolere et liste'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S4-MAJ' }).Count -ge 1) 'S4 : mise a jour automatique (updater, miroir)'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S2-ELEVATION' -and $_.motif -match '^runas$' }).Count -ge 2) 'S2 : RunAs (2 occurrences au moins)'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S3-REGISTRE' -and $_.motif -match 'reg' -and $_.motif -match 'add' }).Count -ge 1) 'S3 : reg add (appel sur deux lignes)'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S3-HKLM' }).Count -ge 1) 'S3 : HKLM'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S3-REGISTRE' -and $_.motif -match 'Set-ItemProperty' }).Count -ge 1) 'S3 : Set-ItemProperty sur HKLM:'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S3-NVPROFILE' }).Count -ge 1) 'S3 : nvprofile'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S1-CHEMIN' -and $_.motif -match 'F:[\\/]+UserData' }).Count -ge 1) 'S1 : F:/UserData'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S5-MODS' -and $_.extrait -match 'LARP_MFG_UNLOCKER' }).Count -ge 1) 'S5 : LARP_MFG_UNLOCKER pose'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S5-MODS' -and $_.motif -match 'use_mfg_unlocker' }).Count -ge 1) 'S5 : use_mfg_unlocker: true par defaut'
    Test-Condition (@($v | Where-Object { $_.extrait -match '^"LARP_MFG_UNLOCKER",$' }).Count -eq 0) 'S5 : la liste des cles a retirer n est pas signalee'
    Test-Condition (@($v | Where-Object { $_.code -eq 'S4-CSP' }).Count -eq 0) 'S4 : la CSP de vodka (sans origine distante) n est pas signalee'
}

# Extrait fige du lanceur de vodka (skuza-oss/vodka v0.5.5, commit 8c65543, dossier launcher\ ; licence GPL-3.0) :
# des lignes recopiees telles quelles et dans l'ordre de chaque fichier ; seules manquent des lignes qui ne portent
# aucune des trouvailles attendues. Il remplace le vrai lanceur sur un clone qui n'a pas vodka-src (controle 1a), et
# le controle 1c verifie, quand vodka-src est la, que chaque ligne se retrouve dans l'ordre dans le fichier d'origine.
# Ne pas modifier a la main : recopier depuis vodka-src, puis lancer ce test sur un PC qui l'a.
$ExtraitVodka = [ordered]@{
    'src-tauri\Cargo.toml' = @'
[package]
name = "larp-launcher"
version = "0.5.5"
edition = "2024"

[workspace]

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
anyhow = "1"
reqwest = { version = "0.12", default-features = false, features = ["blocking", "rustls-tls"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sha2 = "0.10"
tauri = { version = "2", features = ["custom-protocol"] }
tauri-plugin-dialog = "2"
tempfile = "3"
zip = { version = "4", default-features = false, features = ["deflate"] }

[target.'cfg(windows)'.dependencies]
windows = { version = "0.61", features = ["Win32_Foundation", "Win32_Graphics_Dxgi", "Win32_Graphics_Dxgi_Common", "Win32_System_SystemInformation", "Wdk_System_SystemServices"] }
'@
    'src-tauri\Cargo.lock' = @'
version = 4

[[package]]
name = "larp-launcher"
version = "0.5.5"
dependencies = [
 "reqwest 0.12.28",
 "tauri",
]

[[package]]
name = "reqwest"
version = "0.12.28"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "reqwest"
version = "0.13.5"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "tauri"
version = "2.13.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = [
 "reqwest 0.13.5",
]
'@
    'src-tauri\tauri.conf.json' = @'
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "VODKA",
  "version": "0.5.5",
  "identifier": "app.skuza.vodka",
  "build": {
    "beforeDevCommand": "pnpm dev",
    "devUrl": "http://127.0.0.1:1420",
    "beforeBuildCommand": "pnpm build",
    "frontendDist": "../dist"
  },
  "app": {
    "windows": [{
      "label": "main",
      "create": false,
      "title": "VODKA",
      "decorations": false,
      "width": 1040,
      "height": 700,
      "minWidth": 820,
      "minHeight": 560,
      "backgroundColor": "#0c0b0a"
    }],
    "security": {
      "csp": "default-src 'self'; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost"
    }
  },
  "bundle": { "active": false, "icon": ["icons/icon.ico"] }
}
'@
    'src-tauri\src\main.rs' = @'
mod updater;
        .setup(|app| {
            updater::cleanup_old_launcher();
            let user_data = Path::new("F:/UserData");
'@
    'src-tauri\src\runtimes.rs' = @'
use reqwest::blocking::Client;
'@
    'src-tauri\src\config.rs' = @'
            dstorage_cache_gb: None,
            use_mfg_unlocker: true,
            mfg_unlocker: PathBuf::new(),
'@
    'src-tauri\src\pcsetup.rs' = @'
/// Runs `script` in an elevated PowerShell (one UAC prompt) and waits for it.
fn elevated_powershell(script: &str) -> Result<()> {
    let inner = script.replace('\'', "''");
    let outer = format!(
        "$p = Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ArgumentList '-NoProfile','-NonInteractive','-Command','{inner}'; exit $p.ExitCode"
    );
    let status = command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &outer])
        .status()
        .context("Starting PowerShell")?;
const MEMORY_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
const GRAPHICS_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
const GPU_PREFS_KEY: &str = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";
        "pagefile" => {
            let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            elevated_powershell(&format!(
                "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management' -Name PagingFiles -Type MultiString -Value '{drive}\\pagefile.sys 0 0'"
            ))?;
            Ok("Pagefile set to System Managed. Restart Windows to apply it.".into())
        "gpupref" => {
            let status = command("reg.exe")
                .args(["add", GPU_PREFS_KEY, "/v", &exe.to_string_lossy(), "/t", "REG_SZ", "/d", "GpuPreference=2;", "/f"])
                .status()?;
'@
    'src-tauri\src\process.rs' = @'
#[cfg(windows)]
pub(crate) fn run_nvprofile_elevated(exe: &Path, root: &Path) -> bool {
    let script = format!(
        "$p = Start-Process -FilePath {} -ArgumentList 'nvprofile' -WorkingDirectory {} -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
        ps_single_quote(&exe.to_string_lossy()),
        ps_single_quote(&root.to_string_lossy()),
    );
    command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .status()
        .is_ok_and(|s| s.success() || s.code() == Some(3))
/// The `LARP_*` variables `prepare_command` sets (or leaves unset on purpose) from the
/// launcher's settings. The settings page's own launch keys (`SETTINGS` entries with an `env`,
/// such as `LARP_RESOLUTION`) are managed too, through [`is_managed_larp_env`].
const MANAGED_LARP_ENV_KEYS: &[&str] = &[
    "LARP_LOG",
    "LARP_GAME_DIR",
    "LARP_CACHE_DIR",
    "LARP_SHADER_REPLACE",
    "LARP_DATA_DIR",
    "LARP_DLSS_PATH",
    "LARP_FSR_PATH",
    "LARP_XESS_PATH",
    "LARP_STREAMLINE_DIR",
    "LARP_MNK_BINDINGS",
    "LARP_OVERLAY_THEME",
    "LARP_XESS_FG",
    "LARP_MFG_UNLOCKER",
    "LARP_DLSS_PRESET",
    "LARP_DLSS_INT8",
    "LARP_DLSS_INT8_DIR",
    "LARP_OWNED",
    "LARP_RT",
    "LARP_SUBRENDER_WORKERS",
    "LARP_LAZY_PIPELINES",
    "LARP_PERF_OVERLAY",
    "LARP_HIDE_PIPELINE_BANNER",
    "LARP_GAME_LANGUAGE",
    "LARP_ULTRAWIDE",
    "LARP_NO_TEARING",
    "LARP_VSYNC",
    "LARP_ASYNC_COMPUTE",
    "LARP_WEATHER_FIX",
    "LARP_DS_TRIGGERS",
    "LARP_DS_HAPTICS",
    "LARP_DS_TRIGGER_STRENGTH",
    "LARP_DS_LIGHTBAR",
    "LARP_MIP_BIAS",
    "LARP_KEPT_MIPS_MB",
    "LARP_DSTORAGE_CACHE_GB",
];
    if let Some(mult) = xess_fg_mult {
        child.env("LARP_XESS_FG", mult);
    } else if let Some(mfg) =
        resolve_mfg_unlocker(root, &paths.game_dir, launch, streamline_dir.is_some())?
    {
        child.env("LARP_MFG_UNLOCKER", mfg);
'@
}

try {
    Write-Host ('Test de ' + $Verificateur)
    if (-not (Test-Path -LiteralPath $Verificateur -PathType Leaf)) { throw ('script introuvable : ' + $Verificateur) }

    # -----------------------------------------------------------------------------------------------------
    Write-Host ''
    Write-Host '[1a] L extrait fige du lanceur de vodka doit etre SIGNALE (partout)'
    $extrait = Join-Path $tmpRacine 'vodka-extrait'
    foreach ($k in $ExtraitVodka.Keys) { New-Fichier (Join-Path $extrait $k) $ExtraitVodka[$k] }
    Test-RapportVodka (Invoke-Verificateur $extrait 'vodka-extrait')

    Write-Host ''
    Write-Host '[1b] Le lanceur de vodka de ce PC doit etre SIGNALE (lecture seule)'
    $vodkaPresent = [bool]$Vodka -and (Test-Path -LiteralPath $Vodka -PathType Container)
    if (-not $vodkaPresent -and -not $vodkaDonne) {
        Write-Saut 'comparaison avec le lanceur de vodka (controles 1b et 1c)' $(if ($Vodka) { $Vodka } else { 'vodka-src introuvable : depot git introuvable' })
    }
    elseif (-not $vodkaPresent) {
        Test-Condition $false ('dossier du lanceur de vodka present : ' + $Vodka)
    }
    else {
        $avant = Get-EmpreinteDossier $Vodka
        $res = Invoke-Verificateur $Vodka 'vodka'
        $apres = Get-EmpreinteDossier $Vodka
        Test-RapportVodka $res
        Test-Condition ($avant -eq $apres) ('dossier vodka inchange : ' + $apres)
    }

    Write-Host ''
    Write-Host '[1c] Fidelite de l extrait fige au lanceur de vodka'
    if (-not $vodkaPresent) { Write-Host '  (pas de lanceur de vodka : voir 1b)' }
    else {
        foreach ($k in $ExtraitVodka.Keys) {
            $origine = Join-Path $Vodka $k
            if (-not (Test-Path -LiteralPath $origine -PathType Leaf)) { Test-Condition $false ($k + ' : fichier absent du lanceur de vodka'); continue }
            $reel = [System.IO.File]::ReadAllLines($origine)
            $lignes = @($ExtraitVodka[$k] -split '\r?\n')
            $i = 0
            $perdue = $null
            foreach ($l in $lignes) {
                while ($i -lt $reel.Count -and $reel[$i] -cne $l) { $i++ }
                if ($i -ge $reel.Count) { $perdue = $l; break }
                $i++
            }
            $texte = $k + ' : ' + $lignes.Count + ' lignes de l extrait retrouvees, dans l ordre'
            if ($null -ne $perdue) { $texte += ' ; INTROUVABLE (ou pas dans l ordre) : ' + $perdue.Trim() + ' (l extrait vient de vodka v0.5.5, commit 8c65543)' }
            Test-Condition ($null -eq $perdue) $texte
        }
    }

    # -----------------------------------------------------------------------------------------------------
    Write-Host ''
    Write-Host '[2a] Un dossier vide doit PASSER'
    $vide = Join-Path $tmpRacine 'vide'
    New-Item -ItemType Directory -Path $vide | Out-Null
    $res = Invoke-Verificateur $vide 'vide'
    Test-Condition ($res.Code -eq 0) ('code de sortie 0 (obtenu : ' + $res.Code + ')')
    Test-Condition (@(Get-Liste $res.Rapport 'violations').Count -eq 0) 'aucune violation'

    # -----------------------------------------------------------------------------------------------------
    Write-Host ''
    Write-Host '[2b] Un squelette de lanceur propre doit PASSER'
    $sq = Join-Path $tmpRacine 'squelette'
    New-Fichier (Join-Path $sq 'src-tauri\Cargo.toml') @'
[package]
name = "jlvi-lanceur"
version = "0.1.0"
edition = "2021"
license = "GPL-3.0-or-later"

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
tauri = { version = "2", features = [] }
tauri-plugin-dialog = "2"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sha2 = "0.10"
'@
    New-Fichier (Join-Path $sq 'src-tauri\Cargo.lock') @'
# This file is automatically @generated by Cargo.
# It is not intended for manual editing.
version = 4

[[package]]
name = "hyper"
version = "1.13.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "hyper-util"
version = "0.1.21"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = [
 "hyper",
]

[[package]]
name = "jlvi-lanceur"
version = "0.1.0"
dependencies = [
 "serde",
 "tauri",
 "tauri-plugin-dialog",
]

[[package]]
name = "reqwest"
version = "0.13.5"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = [
 "hyper",
 "hyper-util",
]

[[package]]
name = "serde"
version = "1.0.228"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "tauri"
version = "2.13.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = [
 "reqwest",
 "serde",
]

[[package]]
name = "tauri-plugin-dialog"
version = "2.4.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = [
 "serde",
 "tauri",
]
'@
    New-Fichier (Join-Path $sq 'src-tauri\tauri.conf.json') @'
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "JLVI",
  "version": "0.1.0",
  "identifier": "fr.jlvi.lanceur",
  "build": { "frontendDist": "../dist", "devUrl": "http://localhost:1420" },
  "app": {
    "windows": [{ "label": "principale", "title": "JLVI", "width": 1100, "height": 720 }],
    "security": {
      "csp": "default-src 'self'; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost",
      "capabilities": ["principale"]
    }
  },
  "bundle": { "active": false }
}
'@
    New-Fichier (Join-Path $sq 'src-tauri\capabilities\principale.json') @'
{
  "identifier": "principale",
  "windows": ["principale"],
  "permissions": ["core:default", "core:window:allow-close", "dialog:allow-open"]
}
'@
    New-Fichier (Join-Path $sq 'src-tauri\build.rs') @'
fn main() {
    tauri_build::build()
}
'@
    New-Fichier (Join-Path $sq 'src-tauri\src\main.rs') @'
// JLVI - lanceur (squelette de test T06). Licence GPL-3.0-or-later.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diagnostic;
mod environnement;

#[tauri::command]
fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![version])
        .run(tauri::generate_context!())
        .expect("erreur au demarrage de JLVI");
}
'@
    New-Fichier (Join-Path $sq 'src-tauri\src\diagnostic.rs') @'
// Diagnostics : lectures seules (RegGetValueW), aucune ecriture.
pub fn racine_registre() -> &'static str {
    "HKEY_LOCAL_MACHINE" // jlvi-securite: lecture seule (RegGetValueW)
}
'@
    New-Fichier (Join-Path $sq 'src-tauri\src\environnement.rs') @'
use std::process::Command;

pub fn preparer(cmd: &mut Command) {
    for cle in ["LARP_MODS_DIR", "LARP_MFG_UNLOCKER", "LARP_DLSS_INT8", "LARP_DLSS_INT8_DIR", "LARP_WEATHER_FIX"] {
        cmd.env_remove(cle);
    }
    cmd.env_remove("LARP_MFG_UNLOCKER");
    cmd.env("LARP_NO_MODS", "1");
}
'@
    New-Fichier (Join-Path $sq 'src\main.ts') @'
import { invoke } from '@tauri-apps/api/core'

export async function demarrer(): Promise<void> {
  const textes = await fetch('/textes/fr.json')
  const version = await invoke<string>('version')
  document.title = `JLVI ${version} (${textes.status})`
}
'@
    New-Fichier (Join-Path $sq 'index.html') @'
<!doctype html>
<html lang="fr">
  <head><meta charset="utf-8"><title>JLVI</title><link rel="stylesheet" href="/src/style.css"></head>
  <body><main id="app"></main><script type="module" src="/src/main.ts"></script></body>
</html>
'@
    New-Fichier (Join-Path $sq 'package.json') @'
{
  "name": "jlvi-lanceur",
  "private": true,
  "type": "module",
  "scripts": { "dev": "vite --host 127.0.0.1 --port 1420 --strictPort", "build": "tsc --noEmit && vite build" },
  "dependencies": { "@tauri-apps/api": "^2", "@tauri-apps/plugin-dialog": "^2" },
  "devDependencies": { "@tauri-apps/cli": "^2", "typescript": "~5.9.3", "vite": "^7.3.0" }
}
'@
    New-Fichier (Join-Path $sq 'exemples\profils\G7.json') @'
{
  "nom": "G7 keep",
  "jeu": "C:\\Users\\<UTILISATEUR>\\Desktop\\Gta 6",
  "donnees": "<racine>\\donnees\\G7",
  "variables": { "LARP_PRIORITY_BOOST": "keep" }
}
'@
    New-Fichier (Join-Path $sq 'outils\exemple.ps1') @'
$drapeau = Join-Path $env:USERPROFILE 'Desktop\Gta 6\opti\bench\results\series-running.flag' # jlvi-securite: lecture seule
if (Test-Path -LiteralPath $drapeau) { Write-Host 'Une serie du banc est en cours.'; exit 3 }
'@
    $res = Invoke-Verificateur $sq 'squelette'
    $v = @(Get-Liste $res.Rapport 'violations')
    $e = @(Get-Liste $res.Rapport 'exceptions')
    $t = @(Get-Liste $res.Rapport 'tolerees')
    Test-Condition ($res.Code -eq 0) ('code de sortie 0 (obtenu : ' + $res.Code + ')')
    Test-Condition ($v.Count -eq 0) ('aucune violation (obtenu : ' + $v.Count + ')')
    foreach ($x in $v) { Write-Host ('         violation inattendue : {0}:{1} [{2}] {3}' -f $x.fichier, $x.ligne, $x.code, $x.extrait) }
    Test-Condition ($e.Count -eq 3) ('3 exceptions comptees : marque Rust, marque PowerShell, cle JSON "jeu" (obtenu : ' + $e.Count + ')')
    Test-Present $e 'src-tauri\src\diagnostic.rs' 'S3-HKLM' 3 'exception listee : diagnostic.rs:3 (HKLM marque lecture seule)'
    Test-Present $e 'outils\exemple.ps1' 'S7-DOSSIER-JEU' 1 'exception listee : exemple.ps1:1 (drapeau du banc marque lecture seule)'
    Test-Present $e 'exemples\profils\G7.json' 'S7-DOSSIER-JEU' 3 'exception listee : G7.json:3 (cle de lecture "jeu")'
    Test-Condition ($t.Count -eq 3) ('reqwest, hyper, hyper-util tires seulement par tauri : 3 crates tolerees (obtenu : ' + $t.Count + ')')

    # -----------------------------------------------------------------------------------------------------
    Write-Host ''
    Write-Host '[3] Un faux fichier .rs avec reqwest::get("http://x") doit etre SIGNALE'
    $faux = Join-Path $tmpRacine 'faux'
    New-Fichier (Join-Path $faux 'src\reseau.rs') @'
// Faux fichier de test T06 : doit etre signale.
fn telecharger() {
    let _ = reqwest::get("http://x");
}
'@
    $res = Invoke-Verificateur $faux 'faux'
    $v = @(Get-Liste $res.Rapport 'violations')
    Test-Condition ($res.Code -eq 1) ('code de sortie 1 (obtenu : ' + $res.Code + ')')
    Test-Present $v 'src\reseau.rs' 'S4-RESEAU' 3 'S4 : src\reseau.rs:3 signale'

    # -----------------------------------------------------------------------------------------------------
    Write-Host ''
    Write-Host '[4] Cas divers'
    $div = Join-Path $tmpRacine 'divers'
    New-Fichier (Join-Path $div 'src\registre.rs') @'
// Une API d'ecriture ne peut pas etre excusee par la marque.
unsafe { RegSetValueExW(cle, nom, 0, REG_SZ, None) }; // jlvi-securite: lecture seule
'@
    New-Fichier (Join-Path $div 'src\elevation.rs') @'
// Elevation par ShellExecute.
unsafe { ShellExecuteW(None, w!("runas"), exe, None, None, SW_SHOWNORMAL) };
'@
    New-Fichier (Join-Path $div 'src\env_multi.rs') @'
pub fn f(cmd: &mut std::process::Command, dossier: &str) {
    cmd.env_remove("LARP_MFG_UNLOCKER");
    cmd.env(
        "LARP_MODS_DIR",
        dossier,
    );
}
'@
    New-Fichier (Join-Path $div 'src\reg_multi.rs') @'
use std::process::Command;
pub fn f() {
    let _ = Command::new("reg")
        .args(["add", r"HKCU\Software\X", "/v", "Y", "/d", "1", "/f"])
        .status();
}
'@
    New-Fichier (Join-Path $div 'src\nv.rs') @'
// Ecriture DRS.
unsafe { NvAPI_DRS_SetSetting(session, profil, &reglage) };
'@
    New-Fichier (Join-Path $div 'src\diag.rs') @'
// lit HKLM\SOFTWARE\NVIDIA Corporation sans marque : doit etre signale
// PagingFiles lu par RegGetValueW  jlvi-securite: lecture seule
'@
    New-Fichier (Join-Path $div 'src\ui.ts') @'
export async function f() { return fetch("https://example.com/x") }
export async function g() { return fetch('/local.json') }
'@
    New-Fichier (Join-Path $div 'outils\jouer.ps1') @'
$env:LARP_MODS_DIR = $null
$env:LARP_MFG_UNLOCKER = 'D:\mfg\MFGUnlocker.dll'
Start-Process powershell -Verb RunAs
powercfg /setactive SCHEME_MIN
powercfg /getactivescheme
bcdedit /set useplatformclock true
reg add HKLM\SOFTWARE\X /v Y /d 1 /f
'@
    New-Fichier (Join-Path $div 'conf1\tauri.conf.json') @'
{
  "identifier": "fr.jlvi.essai",
  "app": { "security": { "csp": "default-src 'self'; connect-src ipc: http://ipc.localhost https://evil.example" } }
}
'@
    New-Fichier (Join-Path $div 'conf2\tauri.conf.json') @'
{
  "identifier": "fr.jlvi.essai",
  "app": { "security": { "csp": null } }
}
'@
    New-Fichier (Join-Path $div 'caps\capabilities\x.json') @'
{
  "identifier": "x",
  "permissions": [
    "core:default",
    "http:default",
    "shell:allow-open"
  ]
}
'@
    New-Fichier (Join-Path $div 'exemples\profils\mauvais.json') @'
{
  "nom": "mauvais",
  "donnees": "C:\\Users\\<UTILISATEUR>\\Desktop\\Gta 6\\donnees"
}
'@
    New-Fichier (Join-Path $div 'exemples\profils\texte.json') @'
{
  "nom": "texte",
  "note": "Sans LARP_DATA_DIR la couche retombe sur %LOCALAPPDATA%\\larp\\data, partage avec LarpCity."
}
'@
    New-Fichier (Join-Path $div 'maquettes\x.html') @'
<!doctype html>
<html lang="fr"><body>
<p>A lancer soi-meme : <code>bin\larp.exe nv-profile --mb 2048</code></p>
<script src="https://cdn.example/x.js"></script>
</body></html>
'@
    New-Fichier (Join-Path $div 'lock\Cargo.lock') @'
version = 4

[[package]]
name = "jlvi-core"
version = "0.1.0"
dependencies = [
 "ureq",
]

[[package]]
name = "ureq"
version = "3.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
'@
    New-Fichier (Join-Path $div 'lock\Cargo.toml') @'
[dependencies]
ureq = "3"
tauri-plugin-updater = "2"
'@
    $res = Invoke-Verificateur $div 'divers'
    $v = @(Get-Liste $res.Rapport 'violations')
    $e = @(Get-Liste $res.Rapport 'exceptions')
    Test-Condition ($res.Code -eq 1) ('code de sortie 1 (obtenu : ' + $res.Code + ')')
    Test-Present $v 'src\registre.rs' 'S3-REGISTRE' 2 'S3 : RegSetValueExW signale malgre la marque (exception refusee)'
    Test-Condition (@($v | Where-Object { $_.fichier -eq 'src\registre.rs' -and $_.message -match 'REFUSEE' }).Count -eq 1) 'le message dit que la marque est refusee'
    Test-Present $v 'src\elevation.rs' 'S2-ELEVATION' 2 'S2 : ShellExecuteW "runas"'
    Test-Present $v 'src\env_multi.rs' 'S5-MODS' 4 'S5 : cmd.env( "LARP_MODS_DIR", ... ) sur plusieurs lignes'
    Test-Absent $v 'src\env_multi.rs' 2 'S5 : env_remove("LARP_MFG_UNLOCKER") n est pas signale'
    Test-Present $v 'src\reg_multi.rs' 'S3-REGISTRE' 4 'S3 : Command::new("reg") puis .args(["add"...]) sur deux lignes'
    Test-Present $v 'src\nv.rs' 'S3-NVIDIA' 2 'S3 : NvAPI_DRS_SetSetting'
    Test-Present $v 'src\diag.rs' 'S3-HKLM' 1 'S3 : HKLM sans marque signale'
    Test-Present $e 'src\diag.rs' 'S3-SENSIBLE' 2 'exception : PagingFiles marque lecture seule'
    Test-Present $e 'exemples\profils\texte.json' 'S1-CHEMIN' 3 'exception : %LOCALAPPDATA%\larp cite dans une phrase JSON'
    Test-Present $e 'maquettes\x.html' 'S3-NVPROFILE' 3 'exception : nv-profile dans le texte affiche d une page HTML'
    Test-Present $v 'maquettes\x.html' 'S4-RESEAU' 4 'S4 : <script src="https://..."> dans une page HTML (sans exception)'
    Test-Condition ($e.Count -eq 3) ('3 exceptions dans ce lot, pas une de plus (obtenu : ' + $e.Count + ')')
    Test-Present $v 'src\ui.ts' 'S4-RESEAU' 1 'S4 : fetch("https://...")'
    Test-Absent $v 'src\ui.ts' 2 'S4 : fetch("/local.json") (relatif) n est pas signale'
    Test-Absent $v 'outils\jouer.ps1' 1 'S5 : $env:LARP_MODS_DIR = $null (retrait) n est pas signale'
    Test-Present $v 'outils\jouer.ps1' 'S5-MODS' 2 'S5 : $env:LARP_MFG_UNLOCKER = ... signale'
    Test-Present $v 'outils\jouer.ps1' 'S2-ELEVATION' 3 'S2 : Start-Process -Verb RunAs'
    Test-Present $v 'outils\jouer.ps1' 'S3-SYSTEME' 4 'S3 : powercfg /setactive'
    Test-Absent $v 'outils\jouer.ps1' 5 'S3 : powercfg /getactivescheme (lecture) n est pas signale'
    Test-Present $v 'outils\jouer.ps1' 'S3-SYSTEME' 6 'S3 : bcdedit'
    Test-Present $v 'outils\jouer.ps1' 'S3-REGISTRE' 7 'S3 : reg add HKLM'
    Test-Present $v 'conf1\tauri.conf.json' 'S4-CSP' 0 'S4 : CSP avec https://evil.example'
    Test-Condition (@($v | Where-Object { $_.fichier -eq 'conf1\tauri.conf.json' -and $_.motif -eq 'https://evil.example' }).Count -eq 1) 'S4 : la source distante est nommee'
    Test-Present $v 'conf2\tauri.conf.json' 'S4-CSP' 0 'S4 : CSP nulle'
    Test-Present $v 'caps\capabilities\x.json' 'S4-PERMISSION' 5 'S4 : permission http:default'
    Test-Present $v 'caps\capabilities\x.json' 'S12-PLUGIN' 6 'S12 : permission shell:allow-open'
    Test-Present $v 'exemples\profils\mauvais.json' 'S7-DOSSIER-JEU' 3 'S7 : "donnees" dans Desktop\Gta 6 (cle d ecriture) signale'
    Test-Present $v 'lock\Cargo.lock' 'S4-CRATE' 0 'S4 : ureq tire par jlvi-core dans Cargo.lock'
    Test-Present $v 'lock\Cargo.toml' 'S4-CRATE' 2 'S4 : ureq dans Cargo.toml'
    Test-Present $v 'lock\Cargo.toml' 'S4-MAJ' 3 'S4 : tauri-plugin-updater dans Cargo.toml'

    # -----------------------------------------------------------------------------------------------------
    Write-Host ''
    Write-Host '[5] Exception etroite du module des mises a jour (lanceur 0.3.0) : WinHTTP et API des versions de GitHub'
    $maj = Join-Path $tmpRacine 'maj'
    New-Fichier (Join-Path $maj 'jlvi-ui\src\mises_a_jour.rs') @'
//! Recherche des mises a jour par WinHTTP.
pub const ADRESSE_API: &str = "https://api.github.com/repos/Alekesiii/JLVI/releases/latest";
pub fn transport_reel() -> impl Transport { reseau::WinHttp }
'@
    New-Fichier (Join-Path $maj 'jlvi-ui\src\mises_a_jour\reseau.rs') @'
use windows_sys::Win32::Networking::WinHttp::{WinHttpOpen, WINHTTP_FLAG_SECURE};
let session = unsafe { WinHttpOpen(agent, 4, null(), null(), 0) };
let _ = std::net::TcpStream::connect("1.2.3.4:443");
let requete = unsafe { WinHttpOpenRequest(c, verbe, chemin, null(), null(), null(), WINHTTP_FLAG_SECURE) }; let _ = reqwest::get(adresse);
// tauri-plugin-updater pour la suite
'@
    New-Fichier (Join-Path $maj 'jlvi-ui\src\mises_a_jour\api-v0.6.0.json') @'
{
  "url": "https://api.github.com/repos/Alekesiii/JLVI/releases/1",
  "permissions": ["http:default"]
}
'@
    New-Fichier (Join-Path $maj 'jlvi-ui\src\autre.rs') @'
let session = unsafe { WinHttpOpen(agent, 4, null(), null(), 0) };
const API: &str = "https://api.github.com/repos/Alekesiii/JLVI/releases/latest";
'@
    New-Fichier (Join-Path $maj 'jlvi-ui\src\mises_a_jour_bis.rs') @'
let session = unsafe { WinHttpOpen(agent, 4, null(), null(), 0) };
'@
    New-Fichier (Join-Path $maj 'jlvi-ui\src\mises_a_jour\sous\cache.rs') @'
let session = unsafe { WinHttpOpen(agent, 4, null(), null(), 0) };
'@
    New-Fichier (Join-Path $maj 'jlvi-ui\Cargo.toml') @'
[target.'cfg(windows)'.dependencies]
windows-sys = { workspace = true, features = [
    "Win32_Networking_WinHttp",
    "Win32_Networking_WinSock",
    "Win32_Networking_WinHttp", "Win32_Networking_WinInet",
] }
'@
    New-Fichier (Join-Path $maj 'jlvi-core\Cargo.toml') @'
[target.'cfg(windows)'.dependencies]
windows-sys = { workspace = true, features = [
    "Win32_Networking_WinHttp",
] }
'@
    $res = Invoke-Verificateur $maj 'maj'
    $v = @(Get-Liste $res.Rapport 'violations')
    $e = @(Get-Liste $res.Rapport 'exceptions')
    Test-Condition ($res.Code -eq 1) ('code de sortie 1 (obtenu : ' + $res.Code + ')')
    Test-Present $e 'jlvi-ui\src\mises_a_jour.rs' 'S4-RESEAU' 1 'exception : WinHTTP cite dans mises_a_jour.rs'
    Test-Present $e 'jlvi-ui\src\mises_a_jour.rs' 'S4-MAJ' 2 'exception : api.github.com et /releases/latest dans mises_a_jour.rs'
    Test-Present $e 'jlvi-ui\src\mises_a_jour.rs' 'S4-RESEAU' 3 'exception : reseau::WinHttp dans mises_a_jour.rs'
    Test-Present $e 'jlvi-ui\src\mises_a_jour\reseau.rs' 'S4-RESEAU' 1 'exception : import WinHttp dans mises_a_jour\reseau.rs'
    Test-Present $e 'jlvi-ui\src\mises_a_jour\reseau.rs' 'S4-RESEAU' 2 'exception : WinHttpOpen dans mises_a_jour\reseau.rs'
    Test-Present $v 'jlvi-ui\src\mises_a_jour\reseau.rs' 'S4-RESEAU' 3 'S4 : std::net dans le module reste interdit'
    Test-Present $v 'jlvi-ui\src\mises_a_jour\reseau.rs' 'S4-RESEAU' 4 'S4 : reqwest:: sur une ligne qui cite aussi WinHttp reste interdit'
    Test-Present $v 'jlvi-ui\src\mises_a_jour\reseau.rs' 'S4-MAJ' 5 'S4 : tauri-plugin-updater dans le module reste interdit'
    Test-Present $e 'jlvi-ui\src\mises_a_jour\api-v0.6.0.json' 'S4-MAJ' 2 'exception : api.github.com dans la reponse figee de l API'
    Test-Present $v 'jlvi-ui\src\mises_a_jour\api-v0.6.0.json' 'S4-PERMISSION' 3 'S4 : permission Tauri http dans le module reste interdite'
    Test-Present $v 'jlvi-ui\src\autre.rs' 'S4-RESEAU' 1 'S4 : WinHttpOpen hors du module signale'
    Test-Present $v 'jlvi-ui\src\autre.rs' 'S4-MAJ' 2 'S4 : api.github.com hors du module signale'
    Test-Present $v 'jlvi-ui\src\mises_a_jour_bis.rs' 'S4-RESEAU' 1 'S4 : un fichier au nom voisin (mises_a_jour_bis.rs) n a pas l exception'
    Test-Present $v 'jlvi-ui\src\mises_a_jour\sous\cache.rs' 'S4-RESEAU' 1 'S4 : un sous-dossier du module n a pas l exception'
    Test-Present $e 'jlvi-ui\Cargo.toml' 'S4-RESEAU' 3 'exception : "Win32_Networking_WinHttp", seul sur sa ligne dans jlvi-ui\Cargo.toml'
    Test-Present $v 'jlvi-ui\Cargo.toml' 'S4-RESEAU' 4 'S4 : Win32_Networking_WinSock signale'
    Test-Present $v 'jlvi-ui\Cargo.toml' 'S4-RESEAU' 5 'S4 : WinHttp et WinInet sur la meme ligne signales'
    Test-Present $v 'jlvi-core\Cargo.toml' 'S4-RESEAU' 3 'S4 : la fonction WinHttp ailleurs que dans jlvi-ui\Cargo.toml signalee'
    Test-Condition ($e.Count -eq 7) ('7 exceptions dans ce lot, pas une de plus (obtenu : ' + $e.Count + ')')
}
catch {
    Test-Condition $false ('erreur pendant le test : ' + $_.Exception.Message)
}
finally {
    if ($Garder) { Write-Host ('Dossier temporaire garde : ' + $tmpRacine) }
    elseif ($tmpRacine.StartsWith($tmpBase, [System.StringComparison]::OrdinalIgnoreCase) -and (Split-Path -Leaf $tmpRacine) -like 'jlvi-t06-*') {
        Remove-Item -LiteralPath $tmpRacine -Recurse -Force
    }
}

Write-Host ''
Write-Host ('BILAN : {0} controle(s) reussi(s), {1} echec(s), {2} comparaison(s) sautée(s) (référence absente)' -f $script:Reussites, $script:Echecs, $script:Sautes)
if ($script:Echecs -gt 0) { Write-Host 'RESULTAT DU TEST : ECHEC'; exit 1 }
if ($script:Sautes -gt 0) { Write-Host ('RESULTAT DU TEST : OK, {0} comparaison(s) sautée(s) (référence absente)' -f $script:Sautes); exit 0 }
Write-Host 'RESULTAT DU TEST : OK'
exit 0
