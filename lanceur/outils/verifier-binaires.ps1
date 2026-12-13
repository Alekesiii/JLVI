# verifier-binaires.ps1 - checks the hardening of the two published executables (jlvi-launcher.exe, jlvi-lanceur.exe)
# by reading their PE headers directly (no dumpbin, no objdump). 11/12, security review I4.
# Refused (exit 1), for each executable found:
#   - an import (normal or delay-load table) of a DLL that the hardening removed or forbids: dxgi.dll and powrprof.dll
#     (loaded on demand from System32 only, by LoadLibraryExW), the C runtime DLLs that are not part of Windows
#     (vcruntime*.dll, msvcp*.dll: the exe are linked with +crt-static) and ucrtbase.dll imported by its own name.
#     The Universal CRT through its API sets (api-ms-win-crt-*.dll) is accepted: jlvi-lanceur.exe keeps it dynamic
#     (tauri-build links the VC runtime statically and the UCRT dynamically), the loader resolves API sets itself, from
#     System32, and a planted ucrtbase.dll next to the exe is not loaded (checked 11/12);
#   - a load configuration whose DependentLoadFlags is not 0x800 (LOAD_LIBRARY_SEARCH_SYSTEM32, linker option
#     /DEPENDENTLOADFLAG:0x800 given by each build.rs);
#   - no embedded manifest (RT_MANIFEST), more than one, or a manifest whose execution level is not asInvoker
#     (or with uiAccess="true").
# Printed for each executable: the imported DLLs, and those that are neither API sets nor KnownDLLs of this PC (they are
# the ones a planted DLL next to the exe could replace if DependentLoadFlags were not honoured).
# -Dossier: folder holding the exe (default: $env:CARGO_TARGET_DIR\release, else <repo>\target\release).
# No exe in the folder: one line "[saut] ..." and exit 0 (counted as skipped by tester-tout.ps1), or exit 1 with
# -Exiger (construire-version.ps1: both exe are then required). Exit 2: a file is not a readable 64-bit PE.
# Nothing is written.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-binaires.ps1 [-Dossier <folder>] [-Exiger]
param(
    [string]$Dossier = '',
    [switch]$Exiger
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$PRODUITS = @('jlvi-launcher.exe', 'jlvi-lanceur.exe')
# Motifs (sans casse) des DLL qui ne doivent plus jamais etre importees.
$INTERDITES = @(
    @('^dxgi\.dll$', 'chargee a la demande depuis System32 (LoadLibraryExW), jamais importee'),
    @('^powrprof\.dll$', 'chargee a la demande depuis System32 (LoadLibraryExW), jamais importee'),
    @('^vcruntime\d+(_\d+)?\.dll$', 'runtime C de Visual C++ hors de Windows : les exe sont lies avec +crt-static'),
    @('^msvcp\d+.*\.dll$', 'runtime C++ de Visual C++ hors de Windows : les exe sont lies avec +crt-static'),
    @('^ucrtbase\.dll$', 'runtime C universel importe par son nom : seulement par ses API sets api-ms-win-crt-*')
)
$DRAPEAU_ATTENDU = 0x800  # LOAD_LIBRARY_SEARCH_SYSTEM32
$RT_MANIFEST = 24
$BIT_REPERTOIRE = [long]2147483648  # 0x80000000 : l'entree de ressource designe un sous-repertoire

if (-not $Dossier) {
    $cible = $env:CARGO_TARGET_DIR
    if (-not $cible) { $cible = Join-Path (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)) 'target' }
    $Dossier = Join-Path $cible 'release'
}

# ----- Lecture du format PE ------------------------------------------------------------------------------------------

function Read-U16([byte[]]$o, [long]$p) { return [int][BitConverter]::ToUInt16($o, [int]$p) }
function Read-U32([byte[]]$o, [long]$p) { return [long][BitConverter]::ToUInt32($o, [int]$p) }

# Chaine ASCII terminee par un nul, a la position $p du fichier.
function Read-Asciiz([byte[]]$o, [long]$p) {
    $fin = $p
    while ($fin -lt $o.Length -and $o[$fin] -ne 0 -and ($fin - $p) -lt 512) { $fin++ }
    return [Text.Encoding]::ASCII.GetString($o, [int]$p, [int]($fin - $p))
}

# En-tetes d'un PE 64 bits : sections et repertoires de donnees. Exception si ce n'en est pas un.
function Read-Pe([string]$Fichier) {
    $o = [IO.File]::ReadAllBytes($Fichier)
    if ($o.Length -lt 0x200 -or $o[0] -ne 0x4D -or $o[1] -ne 0x5A) { throw 'pas un executable (en-tete MZ absent)' }
    $pe = Read-U32 $o 0x3C
    if ($pe + 24 -gt $o.Length -or (Read-U32 $o $pe) -ne 0x4550) { throw 'signature PE absente' }
    $coff = $pe + 4
    $nbSections = Read-U16 $o ($coff + 2)
    $tailleOptionnel = Read-U16 $o ($coff + 16)
    $opt = $coff + 20
    if ((Read-U16 $o $opt) -ne 0x20B) { throw 'pas un PE32+ (64 bits)' }
    $nbRepertoires = Read-U32 $o ($opt + 108)
    $repertoires = @()
    for ($i = 0; $i -lt [Math]::Min($nbRepertoires, 16); $i++) {
        $repertoires += , @((Read-U32 $o ($opt + 112 + 8 * $i)), (Read-U32 $o ($opt + 116 + 8 * $i)))
    }
    $sections = @()
    $s = $opt + $tailleOptionnel
    for ($i = 0; $i -lt $nbSections; $i++) {
        $e = $s + 40 * $i
        $sections += [pscustomobject]@{
            Va = Read-U32 $o ($e + 12); TailleV = Read-U32 $o ($e + 8)
            TailleB = Read-U32 $o ($e + 16); Brut = Read-U32 $o ($e + 20)
        }
    }
    return [pscustomobject]@{ Octets = $o; Sections = $sections; Repertoires = $repertoires }
}

# Position dans le fichier d'une adresse virtuelle relative ; -1 si aucune section ne la contient.
function Get-Position($Pe, [long]$Rva) {
    foreach ($s in $Pe.Sections) {
        $taille = [Math]::Max($s.TailleV, $s.TailleB)
        if ($Rva -ge $s.Va -and $Rva -lt $s.Va + $taille) {
            $p = $Rva - $s.Va + $s.Brut
            if ($p -lt $Pe.Octets.Length) { return $p }
        }
    }
    return -1
}

function Get-Repertoire($Pe, [int]$Index) {
    if ($Index -ge $Pe.Repertoires.Count) { return @(0, 0) }
    return $Pe.Repertoires[$Index]
}

# DLL de la table d'import (repertoire 1, descripteurs de 20 octets, nom a +12) ou de la table d'import differe
# (repertoire 13, descripteurs de 32 octets, nom a +4).
function Get-Imports($Pe, [int]$Index, [int]$TailleDescripteur, [int]$PositionNom) {
    $noms = @()
    $rva = (Get-Repertoire $Pe $Index)[0]
    if (-not $rva) { return $noms }
    $p = Get-Position $Pe $rva
    if ($p -lt 0) { throw "table d'import illisible (repertoire $Index)" }
    for ($n = 0; $n -lt 4096; $n++) {
        $d = $p + $TailleDescripteur * $n
        if ($d + $TailleDescripteur -gt $Pe.Octets.Length) { throw "table d'import tronquee (repertoire $Index)" }
        $nomRva = Read-U32 $Pe.Octets ($d + $PositionNom)
        if (-not $nomRva) { break }
        $pn = Get-Position $Pe $nomRva
        if ($pn -lt 0) { throw "nom de DLL illisible (repertoire $Index)" }
        $noms += Read-Asciiz $Pe.Octets $pn
    }
    return $noms
}

# DependentLoadFlags de la configuration de chargement (repertoire 10, mot de 16 bits a +78 en 64 bits) ; -1 si absente.
function Get-DrapeauDependances($Pe) {
    $rva = (Get-Repertoire $Pe 10)[0]
    if (-not $rva) { return -1 }
    $p = Get-Position $Pe $rva
    if ($p -lt 0) { return -1 }
    $taille = Read-U32 $Pe.Octets $p
    if ($taille -lt 80) { return -1 }
    return Read-U16 $Pe.Octets ($p + 78)
}

# Textes des ressources RT_MANIFEST (repertoire 2 : type, puis nom, puis langue, puis donnee).
function Get-Manifestes($Pe) {
    $textes = @()
    $rva = (Get-Repertoire $Pe 2)[0]
    if (-not $rva) { return $textes }
    $base = Get-Position $Pe $rva
    if ($base -lt 0) { return $textes }
    $o = $Pe.Octets
    function Get-Entrees([long]$Rep) {
        $n = (Read-U16 $o ($Rep + 12)) + (Read-U16 $o ($Rep + 14))
        $liste = @()
        for ($i = 0; $i -lt [Math]::Min($n, 256); $i++) {
            $e = $Rep + 16 + 8 * $i
            $liste += , @((Read-U32 $o $e), (Read-U32 $o ($e + 4)))
        }
        return , $liste
    }
    foreach ($type in (Get-Entrees $base)) {
        if ($type[0] -ne $RT_MANIFEST -or -not ($type[1] -band $BIT_REPERTOIRE)) { continue }
        foreach ($nom in (Get-Entrees ($base + ($type[1] -bxor $BIT_REPERTOIRE)))) {
            if (-not ($nom[1] -band $BIT_REPERTOIRE)) { continue }
            foreach ($langue in (Get-Entrees ($base + ($nom[1] -bxor $BIT_REPERTOIRE)))) {
                if ($langue[1] -band $BIT_REPERTOIRE) { continue }
                $donnee = $base + $langue[1]
                $p = Get-Position $Pe (Read-U32 $o $donnee)
                $taille = Read-U32 $o ($donnee + 4)
                if ($p -lt 0 -or $p + $taille -gt $o.Length) { $textes += ''; continue }
                $textes += [Text.Encoding]::UTF8.GetString($o, [int]$p, [int]$taille).TrimStart([char]0xFEFF)
            }
        }
    }
    return $textes
}

# DLL connues de ce PC (KnownDLLs), lues seulement, pour l'information affichee.
function Get-DllConnues {
    $connues = @{ 'ntdll.dll' = $true }
    try {
        $cle = Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\KnownDLLs' -ErrorAction Stop  # jlvi-securite: lecture seule
        foreach ($p in $cle.PSObject.Properties) { if ("$($p.Value)" -match '\.dll$') { $connues["$($p.Value)".ToLowerInvariant()] = $true } }
    } catch { }
    return $connues
}

# ----- Controle -----------------------------------------------------------------------------------------------------

$presents = @($PRODUITS | Where-Object { Test-Path -LiteralPath (Join-Path $Dossier $_) -PathType Leaf })
if (-not $presents.Count) {
    if ($Exiger) { Write-Host "REFUSE : aucun exe a verifier dans $Dossier"; Write-Host 'RESULTAT : ECHEC'; exit 1 }
    Write-Host "[saut] imports et durcissement des exe release : verification sautee : exe absents de $Dossier (construire en release pour la faire)"
    exit 0
}
$refus = New-Object System.Collections.Generic.List[string]
if ($Exiger) { foreach ($x in $PRODUITS) { if ($presents -notcontains $x) { $refus.Add("$x absent de $Dossier") } } }
$connues = Get-DllConnues
foreach ($exe in $presents) {
    $chemin = Join-Path $Dossier $exe
    try { $pe = Read-Pe $chemin } catch { Write-Host "ERREUR : $exe : $($_.Exception.Message)"; exit 2 }
    $date = (Get-Item -LiteralPath $chemin).LastWriteTime.ToString('yyyy-MM-dd HH:mm')
    try {
        $imports = @(Get-Imports $pe 1 20 12)
        $differes = @(Get-Imports $pe 13 32 4)
    } catch { Write-Host "ERREUR : $exe : $($_.Exception.Message)"; exit 2 }
    Write-Host "$exe (ecrit le $date)"
    Write-Host "  imports : $(if ($imports.Count) { $imports -join ', ' } else { 'aucun' })"
    if ($differes.Count) { Write-Host "  imports differes : $($differes -join ', ')" }
    $horsConnues = @(($imports + $differes) | Where-Object { $_ -notmatch '^(api|ext)-ms-' -and -not $connues.ContainsKey($_.ToLowerInvariant()) })
    Write-Host "  hors KnownDLLs et API sets : $(if ($horsConnues.Count) { $horsConnues -join ', ' } else { 'aucune' })"
    foreach ($dll in ($imports + $differes)) {
        foreach ($i in $INTERDITES) {
            if ($dll -match $i[0]) { $refus.Add("$exe importe $dll : $($i[1])") }
        }
    }
    $drapeau = Get-DrapeauDependances $pe
    if ($drapeau -eq $DRAPEAU_ATTENDU) { Write-Host ('  DependentLoadFlags : 0x{0:X} (System32 seulement)' -f $drapeau) }
    elseif ($drapeau -lt 0) { $refus.Add("$exe : configuration de chargement absente : DependentLoadFlags illisible (attendu 0x800, /DEPENDENTLOADFLAG:0x800)") }
    else { $refus.Add(('{0} : DependentLoadFlags 0x{1:X}, attendu 0x800 (/DEPENDENTLOADFLAG:0x800 dans build.rs)' -f $exe, $drapeau)) }
    $manifestes = @(Get-Manifestes $pe)
    if ($manifestes.Count -ne 1) { $refus.Add("$exe : $($manifestes.Count) manifeste(s) embarque(s), attendu 1 (niveau asInvoker)") }
    else {
        $m = $manifestes[0]
        # Balises ouvrantes seulement : l'editeur de liens reecrit <x /> en <x></x>.
        $niveaux = @([regex]::Matches($m, '<requestedExecutionLevel\b[^>]*') | ForEach-Object { $_.Value })
        if ($niveaux.Count -ne 1) { $refus.Add("$exe : $($niveaux.Count) requestedExecutionLevel dans le manifeste, attendu 1") }
        elseif ($niveaux[0] -notmatch 'level\s*=\s*["'']asInvoker["'']') { $refus.Add("$exe : manifeste sans level=asInvoker ($($niveaux[0]))") }
        elseif ($niveaux[0] -match 'uiAccess\s*=\s*["'']true["'']') { $refus.Add("$exe : manifeste avec uiAccess=true") }
        else { Write-Host '  manifeste : asInvoker' }
    }
}
foreach ($r in $refus) { Write-Host "REFUSE : $r" }
if ($refus.Count) { Write-Host "RESULTAT : ECHEC - $($refus.Count) probleme(s) de durcissement"; exit 1 }
Write-Host "RESULTAT : OK - $($presents.Count) exe durci(s) : ni dxgi, ni powrprof, ni VCRUNTIME140 importes ; DependentLoadFlags 0x800 ; manifeste asInvoker"
exit 0
