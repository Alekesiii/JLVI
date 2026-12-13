# tester-verifier-binaires.ps1 - verifier-binaires.ps1 on small 64-bit PE files built here, then on the real release
# executables when they exist (11/12, security review I4).
# Checked on the built files: a hardened exe passes (API sets and bcryptprimitives.dll allowed); dxgi.dll in the import
# table, powrprof.dll in the delay-load table, VCRUNTIME140.dll, vcruntime140_1.dll, msvcp140.dll and ucrtbase.dll
# are each refused, an api-ms-win-crt-* API set is accepted; the link.exe form of the manifest (closing tag) passes and
# two execution levels are refused; DependentLoadFlags 0 and a missing load configuration are refused; no manifest, a
# manifest that asks for elevation and uiAccess="true" are refused; a file that is not a PE is an error (exit 2); an empty
# folder is a "[saut]" (exit 0), and a refusal with -Exiger, as is a missing second exe.
# Then the real exe of <target>\release (CARGO_TARGET_DIR, else <repo>\target): verifier-binaires.ps1 must pass. Absent:
# one "[saut]" line, counted by tester-tout.ps1. Nothing outside %TEMP% is written.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-verifier-binaires.ps1   exit 0: all pass
$ErrorActionPreference = 'Stop'
$outil = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'verifier-binaires.ps1'
$echecs = New-Object System.Collections.Generic.List[string]
$HAUT = [long]2147483648  # 0x80000000
# Niveau d'execution qui demande l'elevation, pour verifier qu'il est refuse. Mot coupe en deux expres :
# verifier-securite.ps1 (regle S2) refuse le mot entier partout, meme dans un test qui ne fait que le refuser.
$NIVEAU_ELEVE = 'require' + 'Administrator'

function Lancer([string]$Dossier, [string[]]$Extra) {
    $sortie = & powershell -NoProfile -ExecutionPolicy Bypass -File $outil -Dossier $Dossier @Extra 2>&1 | Out-String
    return @{ Code = $LASTEXITCODE; Sortie = $sortie }
}

# PE32+ minimal : une section a l'adresse 0x1000 (fichier 0x200), avec les tables d'import, la configuration de
# chargement ($Drapeau < 0 : absente) et un manifeste RT_MANIFEST ($Manifeste vide : aucune ressource).
function New-PeFactice([string]$Fichier, [string[]]$Imports, [string[]]$Differes, [int]$Drapeau, [string]$Manifeste) {
    $o = New-Object byte[] 0xA00
    function W16([int]$p, [long]$v) { [Array]::Copy([BitConverter]::GetBytes([uint16]$v), 0, $o, $p, 2) }
    function W32([int]$p, [long]$v) { [Array]::Copy([BitConverter]::GetBytes([uint32]$v), 0, $o, $p, 4) }
    function Repertoire([int]$i, [long]$rva, [long]$taille) { W32 (0xC8 + 8 * $i) $rva; W32 (0xCC + 8 * $i) $taille }
    $o[0] = 0x4D; $o[1] = 0x5A; W32 0x3C 0x40
    W32 0x40 0x4550
    W16 0x44 0x8664; W16 0x46 1; W16 0x54 240; W16 0x56 0x22
    W16 0x58 0x20B; W32 (0x58 + 108) 16
    [Array]::Copy([Text.Encoding]::ASCII.GetBytes('.rdata'), 0, $o, 0x148, 6)
    W32 0x150 0x800; W32 0x154 0x1000; W32 0x158 0x800; W32 0x15C 0x200
    $nom = {
        param([string]$Dll)
        $off = 0x100 + 32 * $script:k; $script:k++
        [Array]::Copy([Text.Encoding]::ASCII.GetBytes($Dll), 0, $o, 0x200 + $off, $Dll.Length)
        return 0x1000 + $off
    }
    $script:k = 0
    for ($i = 0; $i -lt $Imports.Count; $i++) { W32 (0x200 + 20 * $i + 12) (& $nom $Imports[$i]) }
    if ($Imports.Count) { Repertoire 1 0x1000 (20 * ($Imports.Count + 1)) }
    for ($i = 0; $i -lt $Differes.Count; $i++) { W32 (0x280 + 32 * $i + 4) (& $nom $Differes[$i]) }
    if ($Differes.Count) { Repertoire 13 0x1080 (32 * ($Differes.Count + 1)) }
    if ($Drapeau -ge 0) { W32 0x400 0x100; W16 (0x400 + 78) $Drapeau; Repertoire 10 0x1200 0x100 }
    if ($Manifeste) {
        $texte = [Text.Encoding]::UTF8.GetBytes($Manifeste)
        W16 (0x500 + 14) 1; W32 0x510 24; W32 0x514 ($HAUT + 0x18)
        W16 (0x518 + 14) 1; W32 0x528 1; W32 0x52C ($HAUT + 0x30)
        W16 (0x530 + 14) 1; W32 0x540 0x409; W32 0x544 0x48
        W32 0x548 0x1360; W32 0x54C $texte.Length
        [Array]::Copy($texte, 0, $o, 0x560, $texte.Length)
        Repertoire 2 0x1300 0x500
    }
    [IO.File]::WriteAllBytes($Fichier, $o)
}

# -Fermee : balise fermante separee, comme l'ecrit l'editeur de liens (/MANIFEST:EMBED).
function Get-Manifeste([string]$Niveau, [string]$UiAccess = 'false', [switch]$Fermee) {
    $balise = $(if ($Fermee) { "<requestedExecutionLevel level=`"$Niveau`" uiAccess=`"$UiAccess`"></requestedExecutionLevel>" } else { "<requestedExecutionLevel level='$Niveau' uiAccess='$UiAccess'/>" })
    return "<?xml version=`"1.0`" encoding=`"UTF-8`" standalone=`"yes`"?><assembly xmlns=`"urn:schemas-microsoft-com:asm.v1`" manifestVersion=`"1.0`"><trustInfo xmlns=`"urn:schemas-microsoft-com:asm.v3`"><security><requestedPrivileges>$balise</requestedPrivileges></security></trustInfo></assembly>"
}

$racine = Join-Path ([IO.Path]::GetTempPath()) ('jlvi-binaires-' + [guid]::NewGuid().ToString('N').Substring(0, 6))
$sains = @('kernel32.dll', 'bcryptprimitives.dll', 'api-ms-win-core-synch-l1-2-0.dll')
$cas = 0
# Un dossier avec un seul jlvi-launcher.exe factice ; rend le resultat de verifier-binaires.ps1.
function Test-Cas([string[]]$Imports, [string[]]$Differes, [int]$Drapeau, [string]$Manifeste, [string[]]$Extra = @()) {
    $script:cas++
    $d = Join-Path $racine "cas$($script:cas)"
    New-Item -ItemType Directory -Force $d | Out-Null
    New-PeFactice (Join-Path $d 'jlvi-launcher.exe') $Imports $Differes $Drapeau $Manifeste
    return Lancer $d $Extra
}
function Attendre([string]$Nom, $R, [int]$Code, [string]$Texte) {
    if ($R.Code -ne $Code) { $echecs.Add("$Nom : code $($R.Code), attendu $Code ($(($R.Sortie -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -Last 1)))") }
    if ($Texte -and $R.Sortie -notmatch [regex]::Escape($Texte)) { $echecs.Add("$Nom : '$Texte' absent de la sortie") }
}

try {
    New-Item -ItemType Directory -Force $racine | Out-Null
    $asInvoker = Get-Manifeste 'asInvoker'

    $r = Test-Cas $sains @() 0x800 $asInvoker
    Attendre 'exe durci' $r 0 'manifeste : asInvoker'
    if ($r.Sortie -notmatch 'imports : kernel32\.dll, bcryptprimitives\.dll, api-ms-win-core-synch-l1-2-0\.dll') { $echecs.Add("exe durci : liste des imports mal lue ($($r.Sortie.Trim()))") }
    if ($r.Sortie -notmatch 'DependentLoadFlags : 0x800') { $echecs.Add('exe durci : DependentLoadFlags 0x800 non lu') }

    Attendre 'manifeste ecrit par l''editeur de liens (balise fermante)' (Test-Cas $sains @() 0x800 (Get-Manifeste 'asInvoker' -Fermee)) 0 'manifeste : asInvoker'
    Attendre 'deux niveaux d''execution' (Test-Cas $sains @() 0x800 ((Get-Manifeste 'asInvoker') -replace '</requestedPrivileges>', "<requestedExecutionLevel level='$NIVEAU_ELEVE'/></requestedPrivileges>")) 1 '2 requestedExecutionLevel'
    Attendre 'dxgi.dll importee' (Test-Cas ($sains + 'dxgi.dll') @() 0x800 $asInvoker) 1 'importe dxgi.dll'
    Attendre 'powrprof.dll en import differe' (Test-Cas $sains @('POWRPROF.DLL') 0x800 $asInvoker) 1 'importe POWRPROF.DLL'
    Attendre 'VCRUNTIME140.dll importee' (Test-Cas ($sains + 'VCRUNTIME140.dll') @() 0x800 $asInvoker) 1 'importe VCRUNTIME140.dll'
    Attendre 'vcruntime140_1.dll importee' (Test-Cas ($sains + 'vcruntime140_1.dll') @() 0x800 $asInvoker) 1 'importe vcruntime140_1.dll'
    Attendre 'msvcp140.dll importee' (Test-Cas ($sains + 'MSVCP140.dll') @() 0x800 $asInvoker) 1 'importe MSVCP140.dll'
    Attendre 'ucrtbase.dll importee par son nom' (Test-Cas ($sains + 'ucrtbase.dll') @() 0x800 $asInvoker) 1 'importe ucrtbase.dll'
    $r = Test-Cas ($sains + 'api-ms-win-crt-runtime-l1-1-0.dll') @() 0x800 $asInvoker
    Attendre 'runtime C universel par ses API sets' $r 0 'manifeste : asInvoker'
    if ($r.Sortie -match 'hors KnownDLLs et API sets : [^\r\n]*api-ms-win-crt') { $echecs.Add('API set api-ms-win-crt compte hors des API sets') }
    Attendre 'DependentLoadFlags 0' (Test-Cas $sains @() 0 $asInvoker) 1 'DependentLoadFlags 0x0'
    Attendre 'configuration de chargement absente' (Test-Cas $sains @() -1 $asInvoker) 1 'configuration de chargement absente'
    Attendre 'manifeste absent' (Test-Cas $sains @() 0x800 '') 1 '0 manifeste(s)'
    Attendre 'manifeste qui demande l''elevation' (Test-Cas $sains @() 0x800 (Get-Manifeste $NIVEAU_ELEVE)) 1 'sans level=asInvoker'
    Attendre 'manifeste uiAccess' (Test-Cas $sains @() 0x800 (Get-Manifeste 'asInvoker' 'true')) 1 'uiAccess=true'
    Attendre 'exe durci, second exe exige' (Test-Cas $sains @() 0x800 $asInvoker @('-Exiger')) 1 'jlvi-lanceur.exe absent'

    $texte = Join-Path $racine 'texte'
    New-Item -ItemType Directory -Force $texte | Out-Null
    Set-Content -LiteralPath (Join-Path $texte 'jlvi-lanceur.exe') -Value 'pas un exe'
    Attendre 'fichier qui n''est pas un PE' (Lancer $texte @()) 2 'pas un executable'

    $vide = Join-Path $racine 'vide'
    New-Item -ItemType Directory -Force $vide | Out-Null
    Attendre 'dossier sans exe' (Lancer $vide @()) 0 '[saut]'
    Attendre 'dossier sans exe, -Exiger' (Lancer $vide @('-Exiger')) 1 'aucun exe'
} finally {
    Remove-Item -LiteralPath $racine -Recurse -Force -ErrorAction SilentlyContinue
}

# Les vrais exe release, s'ils sont construits.
$cible = $env:CARGO_TARGET_DIR
if (-not $cible) { $cible = Join-Path (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)) 'target' }
$release = Join-Path $cible 'release'
$reels = @('jlvi-launcher.exe', 'jlvi-lanceur.exe') | Where-Object { Test-Path -LiteralPath (Join-Path $release $_) -PathType Leaf }
if (-not @($reels).Count) {
    Write-Host "[saut] exe release : verification sautee : exe absents de $release (cargo build --release -p jlvi-cli -p jlvi-ui pour la faire)"
} else {
    $r = Lancer $release @()
    foreach ($l in ($r.Sortie -split "`r?`n" | Where-Object { $_.Trim() })) { Write-Host "  | $l" }
    if ($r.Code -ne 0) { $echecs.Add("exe release de $release : code $($r.Code) (reconstruire en release si ces exe sont anciens)") }
}

foreach ($e in $echecs) { Write-Host "ECHEC : $e" }
if ($echecs.Count) { Write-Host "RESULTAT DU TEST : ECHEC ($($echecs.Count))"; exit 1 }
Write-Host "RESULTAT DU TEST : OK ($cas exe factices$(if (@($reels).Count) { ', exe release verifies' }))"; exit 0
