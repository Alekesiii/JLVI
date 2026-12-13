<#
.SYNOPSIS
    Liste les clés de fr.json absentes de en.json (jalon 213), pour une branche qui ajoute des textes.

.DESCRIPTION
    fr.json est la référence : toute clé y est ajoutée d'abord, puis traduite dans en.json, à la même place. Ce
    script compare jlvi-core\textes\fr.json et jlvi-core\textes\en.json et liste :
      - les clés de fr.json absentes de en.json, chacune avec la clé après laquelle l'ajouter et son texte français,
        à traduire ;
      - les clés de en.json absentes de fr.json, à retirer de en.json (ou à ajouter d'abord à fr.json) ;
      - les clés dont les paramètres {nom} diffèrent entre les deux fichiers.
    Les deux fichiers doivent être en UTF-8 sans BOM (serde_json refuse le BOM), en JSON valide, des objets plats
    « clé → texte » sans clé en double.
    C'est la même parité que le test Rust parite_stricte_fr_en (jlvi-core\src\textes\tests.rs), qui fait échouer
    cargo test tant que les deux fichiers ne sont pas synchronisés. Ne modifie aucun fichier.

    Code de sortie : 0 = synchronisés ; 1 = écarts (listés) ; 2 = fichier introuvable ou illisible.

.PARAMETER Reference
    Fichier de référence. Par défaut : ..\jlvi-core\textes\fr.json à partir de ce script.

.PARAMETER Traduction
    Fichier traduit. Par défaut : en.json à côté du fichier de référence.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File outils\synchroniser-textes.ps1
#>
[CmdletBinding()]
param(
    [string]$Reference = '',
    [string]$Traduction = ''
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$motifParametre = '\{([a-z][a-z0-9_]*)\}'

# Clés et textes d'un fichier, dans l'ordre du fichier. Lève une erreur en français si le fichier ne se lit pas.
function Read-Textes([string]$Chemin) {
    if (-not (Test-Path -LiteralPath $Chemin -PathType Leaf)) { throw "fichier introuvable : $Chemin" }
    $octets = [IO.File]::ReadAllBytes($Chemin)
    if ($octets.Length -ge 3 -and $octets[0] -eq 0xEF -and $octets[1] -eq 0xBB -and $octets[2] -eq 0xBF) {
        throw "$Chemin commence par un BOM : serde_json le refuserait (UTF-8 sans BOM attendu)."
    }
    $utf8Strict = New-Object System.Text.UTF8Encoding($false, $true)
    try { $texte = $utf8Strict.GetString($octets) }
    catch { throw "$Chemin n'est pas en UTF-8 valide." }
    try { $objet = $texte | ConvertFrom-Json }
    catch { throw "$Chemin n'est pas un JSON valide ($($_.Exception.Message))." }
    if ($null -eq $objet -or $objet -is [System.Array] -or $objet.PSObject.TypeNames[0] -ne 'System.Management.Automation.PSCustomObject') {
        throw "$Chemin doit contenir un objet « clé → texte »."
    }
    $proprietes = @($objet.PSObject.Properties | Where-Object { $_.MemberType -eq 'NoteProperty' })
    # Clés en double : ConvertFrom-Json garderait la dernière sans rien dire, on les cherche dans le texte brut.
    $brutes = @([regex]::Matches($texte, '"((?:[^"\\]|\\.)*)"\s*:') | ForEach-Object { $_.Groups[1].Value })
    $doubles = @($brutes | Group-Object | Where-Object { $_.Count -gt 1 } | ForEach-Object { $_.Name })
    if ($doubles.Count -gt 0) { throw "$Chemin a des clés en double : $($doubles -join ', ')." }
    $cles = New-Object 'System.Collections.Generic.List[string]'
    $textes = New-Object 'System.Collections.Generic.Dictionary[string,string]'
    foreach ($p in $proprietes) {
        if ($p.Value -isnot [string]) { throw "$Chemin : la clé $($p.Name) n'a pas un texte pour valeur." }
        $cles.Add($p.Name)
        $textes[$p.Name] = $p.Value
    }
    return @{ Cles = $cles; Textes = $textes }
}

# Paramètres {nom} d'un texte, triés et sans doublon, joints par des virgules.
function Get-Parametres([string]$Texte) {
    $noms = @([regex]::Matches($Texte, $motifParametre) | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
    if ($noms.Count -eq 0) { return '(aucun)' }
    return (($noms | ForEach-Object { '{' + $_ + '}' }) -join ', ')
}

try {
    if (-not $Reference) { $Reference = Join-Path $PSScriptRoot '..\jlvi-core\textes\fr.json' }
    if (Test-Path -LiteralPath $Reference) { $Reference = (Resolve-Path -LiteralPath $Reference).ProviderPath }
    if (-not $Traduction) { $Traduction = Join-Path (Split-Path -Parent $Reference) 'en.json' }
    if (Test-Path -LiteralPath $Traduction) { $Traduction = (Resolve-Path -LiteralPath $Traduction).ProviderPath }
    $nomReference = Split-Path -Leaf $Reference
    $nomTraduction = Split-Path -Leaf $Traduction
    Write-Host "Synchronisation des textes : $Reference -> $Traduction"
    $ref = Read-Textes $Reference
    $trad = Read-Textes $Traduction
}
catch {
    Write-Host "ERREUR : $($_.Exception.Message)"
    Write-Host 'RESULTAT : fichier illisible, rien n''est compare.'
    exit 2
}

# 1. Clés à traduire, avec la clé qui les précède dans la référence et qui existe déjà dans la traduction.
$manquantes = New-Object 'System.Collections.Generic.List[string]'
$precedente = $null
foreach ($cle in $ref.Cles) {
    if ($trad.Textes.ContainsKey($cle)) { $precedente = $cle; continue }
    $place = if ($precedente) { "après $precedente" } else { 'en tête du fichier' }
    $manquantes.Add("  - $cle ($place) : $($ref.Textes[$cle])")
}
# 2. Clés en trop dans la traduction.
$enTrop = @($trad.Cles | Where-Object { -not $ref.Textes.ContainsKey($_) } | ForEach-Object { "  - $_" })
# 3. Paramètres différents.
$parametres = New-Object 'System.Collections.Generic.List[string]'
foreach ($cle in $ref.Cles) {
    if (-not $trad.Textes.ContainsKey($cle)) { continue }
    $attendus = Get-Parametres $ref.Textes[$cle]
    $trouves = Get-Parametres $trad.Textes[$cle]
    if ($attendus -cne $trouves) { $parametres.Add("  - $cle : $nomReference $attendus ; $nomTraduction $trouves") }
}

Write-Host ("  {0} clés dans {1}, {2} dans {3}." -f $ref.Cles.Count, $nomReference, $trad.Cles.Count, $nomTraduction)
if ($manquantes.Count -gt 0) {
    Write-Host ("Clés de {0} absentes de {1} ({2}) : à traduire, à la même place que dans {0}." -f $nomReference, $nomTraduction, $manquantes.Count)
    $manquantes | ForEach-Object { Write-Host $_ }
}
if ($enTrop.Count -gt 0) {
    Write-Host ("Clés de {0} absentes de {1} ({2}) : à retirer de {0}, ou à ajouter d'abord à {1}." -f $nomTraduction, $nomReference, $enTrop.Count)
    $enTrop | ForEach-Object { Write-Host $_ }
}
if ($parametres.Count -gt 0) {
    Write-Host ("Paramètres différents ({0}) : une traduction garde exactement les paramètres de {1}." -f $parametres.Count, $nomReference)
    $parametres | ForEach-Object { Write-Host $_ }
}
$ecarts = $manquantes.Count + $enTrop.Count + $parametres.Count
if ($ecarts -gt 0) {
    Write-Host ("RESULTAT : {0} ecart(s) : {1} cle(s) a traduire, {2} en trop, {3} parametre(s) different(s)." -f $ecarts, $manquantes.Count, $enTrop.Count, $parametres.Count)
    exit 1
}
Write-Host ("RESULTAT : synchronises ({0} cles)." -f $ref.Cles.Count)
exit 0
