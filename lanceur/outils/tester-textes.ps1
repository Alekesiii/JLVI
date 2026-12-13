<#
.SYNOPSIS
    Acceptance test of the JLVI launcher's French texts (task T01).

.DESCRIPTION
    Checks jlvi-core\textes\fr.json:
      - valid UTF-8 file, without BOM (serde_json refuses the BOM);
      - valid JSON, flat object, no duplicate key;
      - keys in lowercase dotted ASCII ([a-z][a-z0-9_]*, at least two segments), no key that starts another one;
      - each key has a non-empty text (a string);
      - at least one accent across all the texts;
      - no English marker word outside technical names (file names, paths, variables, options, parameters);
      - well-formed {name} parameters, no lone brace;
      - French typography: no-break space before ": ; ! ? %", « » quotes with no-break spaces, no straight
        quote, no three dots, no curly apostrophe, no double space;
      - each parameter used is listed in the table of the texts' README.md, and each row of that table is used.
    Changes no file. Exit 0 if everything passes, 1 otherwise.

.PARAMETER Fichier
    Path of the texts file. Default: ..\jlvi-core\textes\fr.json relative to this script.

.PARAMETER Lisezmoi
    Path of the README.md that lists the parameters. Default: README.md next to the texts file.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-textes.ps1
#>
[CmdletBinding()]
param(
    [string]$Fichier = '',
    [string]$Lisezmoi = ''
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$script:echecs = New-Object 'System.Collections.Generic.List[string]'
function Add-Echec([string]$Texte) { $script:echecs.Add($Texte) }

function Write-Resultat {
    if ($script:echecs.Count -eq 0) {
        Write-Host 'RÉUSSI : les textes respectent toutes les règles.'
        return 0
    }
    Write-Host ("ÉCHEC : {0} problème(s)." -f $script:echecs.Count)
    foreach ($e in $script:echecs) { Write-Host "  - $e" }
    return 1
}

# Mots témoins d'une chaîne anglaise oubliée (cahier des charges, tâche T01).
$motsTemoins = @('error', 'warning', 'failed', 'loading', 'settings', 'please', 'cannot', 'file', 'folder', 'save', 'ready')
$motifTemoins = '(?i)(?<![\p{L}\p{N}_])(' + ($motsTemoins -join '|') + ')(?![\p{L}\p{N}_])'

# Noms techniques retirés avant de chercher les mots témoins : ils peuvent rester en anglais.
$motifsTechniques = @(
    '\{[a-z][a-z0-9_]*\}',                       # paramètres
    '\S*\\\S*',                                   # chemins Windows
    '%[A-Za-z_]+%',                               # variables d'environnement de Windows
    '\b[A-Z][A-Z0-9]*_[A-Z0-9_]+\b',              # variables comme LARP_NO_MODS
    '(?<!\S)--?[A-Za-z][A-Za-z0-9-]*',            # options de ligne de commande
    '[\w.-]*\.(?:ini|log|csv|json|exe|dll|txt|config|ps1|cmd|bat|md|flag|partiel|jlvi-copie)\b'   # noms de fichiers
)

$motifCle = '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$'
$motifParametre = '\{([a-z][a-z0-9_]*)\}'
$motifAccent = '[\u00C0-\u00D6\u00D8-\u00F6\u00F8-\u00FF\u0152\u0153]'
$insecables = @([char]0x00A0, [char]0x202F)

try {
    if (-not $Fichier) { $Fichier = Join-Path $PSScriptRoot '..\jlvi-core\textes\fr.json' }
    if (-not (Test-Path -LiteralPath $Fichier -PathType Leaf)) {
        Add-Echec "fichier de textes introuvable : $Fichier"
        exit (Write-Resultat)
    }
    $Fichier = (Resolve-Path -LiteralPath $Fichier).ProviderPath
    if (-not $Lisezmoi) { $Lisezmoi = Join-Path (Split-Path -Parent $Fichier) 'README.md' }
    Write-Host "Test des textes : $Fichier"

    # --- Encodage ---------------------------------------------------------------------------------------------------
    $octets = [IO.File]::ReadAllBytes($Fichier)
    $debut = 0
    if ($octets.Length -ge 3 -and $octets[0] -eq 0xEF -and $octets[1] -eq 0xBB -and $octets[2] -eq 0xBF) {
        Add-Echec 'fr.json commence par un BOM : serde_json le refuserait (UTF-8 sans BOM attendu).'
        $debut = 3
    }
    $utf8Strict = New-Object System.Text.UTF8Encoding($false, $true)
    try { $texte = $utf8Strict.GetString($octets, $debut, $octets.Length - $debut) }
    catch {
        Add-Echec "fr.json n'est pas en UTF-8 valide ($($_.Exception.Message))."
        exit (Write-Resultat)
    }

    # L'espace insécable s'écrit en échappement dans le fichier (README.md des textes, §1) : en clair, elle est
    # invisible et un éditeur peut la remplacer sans le dire par une espace ordinaire.
    if ($texte.IndexOf([char]0x00A0) -ge 0 -or $texte.IndexOf([char]0x202F) -ge 0) {
        Add-Echec "fr.json contient une espace insécable en clair : l'écrire en échappement (README.md des textes, §1)."
    }

    # --- JSON -------------------------------------------------------------------------------------------------------
    try { $objet = $texte | ConvertFrom-Json }
    catch {
        Add-Echec "JSON invalide : $($_.Exception.Message)"
        exit (Write-Resultat)
    }
    if ($null -eq $objet -or $objet -is [System.Array] -or $objet.PSObject.TypeNames[0] -ne 'System.Management.Automation.PSCustomObject') {
        Add-Echec "fr.json doit contenir un objet « clé → texte »."
        exit (Write-Resultat)
    }
    $proprietes = @($objet.PSObject.Properties | Where-Object { $_.MemberType -eq 'NoteProperty' })
    if ($proprietes.Count -eq 0) {
        Add-Echec 'fr.json ne contient aucune clé.'
        exit (Write-Resultat)
    }

    # Clés en double : ConvertFrom-Json garderait la dernière sans rien dire, on les cherche dans le texte brut.
    $clesBrutes = @([regex]::Matches($texte, '"((?:[^"\\]|\\.)*)"\s*:') | ForEach-Object { $_.Groups[1].Value })
    foreach ($g in ($clesBrutes | Group-Object | Where-Object { $_.Count -gt 1 })) {
        Add-Echec ("clé en double : {0} ({1} fois)" -f $g.Name, $g.Count)
    }
    if ($clesBrutes.Count -ne $proprietes.Count) {
        Add-Echec ("{0} clés lues dans le texte, {1} dans le JSON : clé en double ou valeur qui n'est pas une chaîne." -f $clesBrutes.Count, $proprietes.Count)
    }

    # --- Clés -------------------------------------------------------------------------------------------------------
    $noms = New-Object 'System.Collections.Generic.HashSet[string]'
    foreach ($p in $proprietes) { [void]$noms.Add($p.Name) }
    foreach ($p in $proprietes) {
        if ($p.Name -cnotmatch $motifCle) {
            Add-Echec "clé mal formée : « $($p.Name) » (ASCII minuscule, segments séparés par des points, au moins deux)."
            continue
        }
        $segments = $p.Name.Split('.')
        for ($k = 1; $k -lt $segments.Length; $k++) {
            $prefixe = [string]::Join('.', $segments, 0, $k)
            if ($noms.Contains($prefixe)) { Add-Echec "la clé « $prefixe » est aussi le début de « $($p.Name) »." }
        }
    }

    # --- Textes -----------------------------------------------------------------------------------------------------
    $parametres = New-Object 'System.Collections.Generic.SortedSet[string]'
    $avecAccent = 0
    foreach ($p in $proprietes) {
        $cle = $p.Name
        $v = $p.Value
        if ($v -isnot [string]) {
            Add-Echec "$cle : la valeur n'est pas un texte."
            continue
        }
        if ([string]::IsNullOrWhiteSpace($v)) {
            Add-Echec "$cle : texte vide."
            continue
        }
        if ($v -match $motifAccent) { $avecAccent++ }

        # Mots témoins anglais, une fois les noms techniques retirés.
        $sansTechnique = $v
        foreach ($m in $motifsTechniques) { $sansTechnique = [regex]::Replace($sansTechnique, $m, ' ') }
        foreach ($m in [regex]::Matches($sansTechnique, $motifTemoins)) {
            Add-Echec "$cle : mot anglais « $($m.Value) »."
        }

        # Paramètres.
        foreach ($m in [regex]::Matches($v, $motifParametre)) { [void]$parametres.Add($m.Groups[1].Value) }
        if ([regex]::Replace($v, $motifParametre, '') -match '[{}]') {
            Add-Echec "$cle : accolade isolée ou paramètre mal formé (attendu {nom} en ASCII minuscule)."
        }

        # Typographie.
        if ($v -match ' [:;!?»]') { Add-Echec "$cle : espace ordinaire avant « : ; ! ? » » (il faut \u00A0)." }
        if ($v -match ' %(?![A-Za-z_])') { Add-Echec "$cle : espace ordinaire avant « % » (il faut \u00A0)." }
        if ($v -match '(?<![\u00A0\u202F ])[;!?]') { Add-Echec "$cle : « ; », « ! » ou « ? » sans espace insécable devant." }
        if ($v -match '«(?![\u00A0\u202F])') { Add-Echec "$cle : il faut une espace insécable après « (\u00A0)." }
        if ($v -match '(?<![\u00A0\u202F])»') { Add-Echec "$cle : il faut une espace insécable avant » (\u00A0)." }
        if ($v.Contains('"')) { Add-Echec "$cle : guillemet droit, utiliser « »." }
        if ($v.Contains('...')) { Add-Echec "$cle : trois points, utiliser le caractère « … »." }
        if ($v.Contains([string][char]0x2019)) { Add-Echec "$cle : apostrophe courbe, le lexique utilise l'apostrophe droite." }
        if ($v.Contains('  ')) { Add-Echec "$cle : deux espaces de suite." }
        for ($i = $v.IndexOf(':'); $i -ge 0; $i = $v.IndexOf(':', $i + 1)) {
            $avant = if ($i -gt 0) { $v[$i - 1] } else { [char]0 }
            $apres = if ($i + 1 -lt $v.Length) { $v[$i + 1] } else { [char]0 }
            if ($insecables -contains $avant) { continue }                                           # « mot\u00A0: »
            if ($apres -eq [char]'\' -or $apres -eq [char]'/') { continue }                          # chemin ou adresse
            if ([char]::IsDigit($avant) -and [char]::IsDigit($apres)) { continue }                   # heure 12:51
            if ([char]::IsUpper($avant) -and ($i -lt 2 -or -not [char]::IsLetter($v[$i - 2]))) { continue }   # disque C:
            if ($avant -ne [char]' ') { Add-Echec "$cle : « : » sans espace insécable devant." }   # l'espace ordinaire est déjà signalée
        }
    }
    if ($avecAccent -eq 0) { Add-Echec "aucun accent dans tout le fichier : les textes doivent être écrits en français." }

    # --- Paramètres documentés dans le README -----------------------------------------------------------------------
    if (-not (Test-Path -LiteralPath $Lisezmoi -PathType Leaf)) {
        Add-Echec "README des textes introuvable : $Lisezmoi"
    }
    else {
        $lisez = [IO.File]::ReadAllText($Lisezmoi, [Text.Encoding]::UTF8)
        foreach ($nom in $parametres) {
            if (-not $lisez.Contains('{' + $nom + '}')) { Add-Echec "paramètre {$nom} utilisé mais absent du README.md des textes." }
        }
        $listes = @([regex]::Matches($lisez, '(?m)^\|\s*`\{([a-z][a-z0-9_]*)\}`') | ForEach-Object { $_.Groups[1].Value })
        if ($listes.Count -eq 0) { Add-Echec 'le README.md des textes ne contient pas le tableau des paramètres.' }
        foreach ($nom in $listes) {
            if (-not $parametres.Contains($nom)) { Add-Echec "paramètre {$nom} listé dans le README.md mais utilisé par aucun texte." }
        }
    }

    Write-Host ("  {0} clés, {1} paramètres distincts, {2} textes avec au moins un accent." -f $proprietes.Count, $parametres.Count, $avecAccent)
    exit (Write-Resultat)
}
catch {
    Add-Echec "le test s'est arrêté sur une erreur inattendue : $($_.Exception.Message)"
    exit (Write-Resultat)
}
