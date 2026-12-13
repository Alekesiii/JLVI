# Check of JLVI's example profiles (task T02 of the specification, section 6.2).
# License: GPL-3.0-or-later (see LICENSE at the root of the repository). PowerShell 5.1.
#
# This script only reads: it launches nothing, runs no reference script and writes nothing, except the file given by
# -EcrireReference (see below).
# jouer-g7-keep.ps1 and jouer-fpl-leger.ps1 go through the PowerShell parser; their values are rebuilt from the
# syntax tree (strings, known variables, Join-Path, simple conditions). Any other kind of expression makes the check
# fail instead of being evaluated.
#
# Checks:
# 1. each profile is UTF-8 without BOM, passes ConvertFrom-Json, has its required fields, no unknown field, and
#    values of the right type (see exemples\profils\FORMAT.md);
# 2. no data folder equals, contains or is inside the game folder, the real saves, the source of its copy, a
#    protected folder, the package, or the folders of larp, victory and vodka. The comparison is made on the text,
#    then on the real path (junctions and links followed) of the folders that exist. The cache and the working
#    folder cannot be inside the game folder;
# 3. G7, H2, H4 and H6 have exactly the variables (names, values, order) and the arguments of jouer-g7-keep.ps1, as
#    well as its package, executable, hash, save copy, pipeline threshold, log prefix and working folder. FPL-leger
#    has the variables and the arguments of jouer-fpl-leger.ps1 (default settings), except its data and cache
#    folders, which must be copies outside the game folder.
#
# Check 3 has three parts:
#  a. against the scripts on the PC running the check: runs when they are present. When they are missing from their
#     default place, the comparison is reported as "[saut] ... sautée : référence absente (...)", never passed
#     silently; when they are given by -ScriptG7 / -ScriptFpl or by $env:JLVI_JOUER_G7 / $env:JLVI_JOUER_FPL but
#     missing, it is a failure;
#  b. against the frozen reference of the repository (tests\donnees\profils\scripts-de-reference.json: the same
#     values, read from the scripts then written with the example roots): runs everywhere, also on a clone;
#  c. faithfulness of the frozen reference: when the scripts are present, what they give (real roots replaced by the
#     example roots) must be exactly the frozen reference. A changed script thus makes a and c fail; a changed frozen
#     reference makes b (everywhere) and c (on the PC that has the scripts) fail.
# -EcrireReference <file> rewrites the frozen reference from the scripts on this PC (both must be read), after
# refusing any text that would still contain a path, a user name or a machine name of this PC.
#
# Paths: the example profiles only use generic roots (D:\JLVI\paquets\..., C:\Jeux\GTA6). Before the checks, each
# example root is replaced by the real root on the PC running the check ('example=real' pairs of -Correspondances;
# otherwise derived from the reference scripts: common ending of the save source of G7, H2, H4, H6 and of -RealData
# of jouer-g7-keep.ps1, then of the FPL-leger package and of -Pack of jouer-fpl-leger.ps1). A single pair per root
# applies to every field of every profile: checks 2 and 3a thus run on the real folders, and a badly copied example
# is still refused. Without a pair (a clone without the scripts), the example roots stay as they are, and the game
# folder and the real saves of the frozen reference (C:\Jeux\GTA6, D:\JLVI\paquets\v1.2.3\Larp\data) are added to
# the forbidden folders of check 2.
# -DossierJeu, -VraiesSauvegardes and the reference scripts are real paths on the PC running the check. The reference
# scripts belong to the authors and are not in this repository: give them by -ScriptG7 / -ScriptFpl or by
# $env:JLVI_JOUER_G7 / $env:JLVI_JOUER_FPL; otherwise the authors' default places under %USERPROFILE% are used (see
# below, like the default value of -DossierJeu). -ReferenceFigee replaces the frozen reference of the repository.
# Exit code: 0 if everything passes (skipped comparisons included, counted in the summary), 1 otherwise.
using namespace System.Management.Automation.Language
param(
    [string]$Dossier = '',
    [string]$ScriptG7 = '',
    [string]$ScriptFpl = '',
    [string]$NomFpl = 'FPL-leger',
    [string]$DossierJeu = (Join-Path $env:USERPROFILE 'Desktop\Gta 6'),  # jlvi-securite: lecture seule (dossier interdit, comparé seulement)
    [string[]]$VraiesSauvegardes = @(),
    [string[]]$Correspondances = @(),
    [string[]]$Attendus = @('g7', 'h2', 'h4', 'h6', 'fpl-leger', 'vodka'),
    [string]$ReferenceFigee = '',
    [string]$EcrireReference = ''
)
$ErrorActionPreference = 'Stop'
if (-not $Dossier) { $Dossier = Join-Path (Split-Path -Parent $PSScriptRoot) 'exemples\profils' }
if (-not $ReferenceFigee) { $ReferenceFigee = Join-Path (Split-Path -Parent $PSScriptRoot) 'tests\donnees\profils\scripts-de-reference.json' }
# Scripts de référence : donnés (paramètre ou variable d'environnement) ils doivent exister ; par défaut, ceux de ce PC
$g7Donne = [bool]($ScriptG7 -or $env:JLVI_JOUER_G7)
$fplDonne = [bool]($ScriptFpl -or $env:JLVI_JOUER_FPL)
if (-not $ScriptG7) { $ScriptG7 = if ($env:JLVI_JOUER_G7) { $env:JLVI_JOUER_G7 } else { Join-Path $env:USERPROFILE 'Desktop\Gta 6\launcher GTA6\jouer-g7-keep.ps1' } }  # jlvi-securite: lecture seule (analysé, jamais exécuté)
if (-not $ScriptFpl) { $ScriptFpl = if ($env:JLVI_JOUER_FPL) { $env:JLVI_JOUER_FPL } else { Join-Path $env:USERPROFILE 'Desktop\Gta 6\launcher GTA6\jouer-fpl-leger.ps1' } }  # jlvi-securite: lecture seule (analysé, jamais exécuté)

# ---------------------------------------------------------------------------------------------------------
# Compte rendu
$script:echecs = New-Object 'System.Collections.Generic.List[string]'
$script:nbControles = 0
function Add-Echec([string]$Ou, [string]$Message) {
    $script:echecs.Add("$Ou : $Message")
    Write-Host "  ÉCHEC  $Message"
}
function Write-Remarque([string]$Message) { Write-Host "  note   $Message" }
function Assert-Regle([bool]$Condition, [string]$Ou, [string]$Message) {
    $script:nbControles++
    if (-not $Condition) { Add-Echec $Ou $Message }
}

# ---------------------------------------------------------------------------------------------------------
# Description du format (doit rester d'accord avec FORMAT.md)
$champsRacine = [ordered]@{
    format = $true; nom = $true; libelle = $true; origine = $false; paquet = $true; jeu = $false
    donnees = $true; source_des_sauvegardes = $true; dossiers_proteges = $false; cache = $true
    dossier_de_travail = $false; prereglage = $false; pipelines_minimum = $false; prefixe_journal = $false
    variables = $true; arguments = $true; code_tiers = $false; notes = $false
}
$champsPaquet = [ordered]@{
    dossier = $true; exe = $true; famille = $true; sha256_debut = $true; sha256 = $false
    options_connues = $false; dll_attendues = $false
}
$familles = @('larp', 'vodka', 'jlvi', 'minixs')
$prereglages = @('leger', 'net', 'qualite', 'sans-generation', 'personnalise')
$jetonsConnus = @('paquet', 'jeu', 'donnees', 'cache', 'racine', 'nom', 'travail')
# S5 : jamais posées sans "code_tiers": true
$variablesCodeTiers = @('LARP_MODS_DIR', 'LARP_MFG_UNLOCKER', 'LARP_DLSS_INT8', 'LARP_DLSS_INT8_DIR', 'LARP_WEATHER_FIX')
$titre = '{jeu}\game_scarlett_master.exe'
$pipelinesParDefaut = 50000

# ---------------------------------------------------------------------------------------------------------
# Types et chemins
function Test-Champ($Objet, [string]$Nom) { ($null -ne $Objet) -and (@($Objet.PSObject.Properties.Name) -ccontains $Nom) }
function Test-Objet($V) { ($null -ne $V) -and ($V.GetType().FullName -eq 'System.Management.Automation.PSCustomObject') }
function Test-Texte($V) { ($V -is [string]) -and ($V.Trim().Length -gt 0) }
function Test-Entier($V) { ($V -is [int]) -or ($V -is [long]) }
function Test-Liste($V) { $V -is [System.Array] }
function Test-ListeDeTextes($V) { (Test-Liste $V) -and (@($V | Where-Object { -not (Test-Texte $_) }).Count -eq 0) }

# Chemin local absolu, sans jeton, sans segment . ni .., sans espace ni point final dans un segment
$motifAbsolu = '^[A-Za-z]:\\(?:[^\\/:*?"<>|{}]+(?:\\[^\\/:*?"<>|{}]+)*)?$'
function Test-CheminAbsolu($V) {
    if (-not ($V -is [string]) -or $V -notmatch $motifAbsolu) { return $false }
    foreach ($seg in $V.Substring(3).Split('\')) {
        if ($seg -eq '.' -or $seg -eq '..' -or $seg -ne $seg.TrimEnd(' ', '.')) { return $false }
    }
    return $true
}
# Chemin modèle : commence par un lecteur ou par un des jetons $Racines, et ne contient ailleurs que les jetons $Internes
function Test-CheminModele($V, [string[]]$Racines, [string[]]$Internes) {
    if (-not ($V -is [string])) { return $false }
    $t = $V
    foreach ($r in $Racines) {
        $j = '{' + $r + '}'
        if ($t.StartsWith($j)) { $t = 'X:' + $t.Substring($j.Length); if ($t -eq 'X:') { $t = 'X:\' }; break }
    }
    foreach ($i in $Internes) { $t = $t.Replace('{' + $i + '}', 'x') }
    return (Test-CheminAbsolu $t)
}
function Get-JetonsInconnus([string]$Texte) {
    $mauvais = @()
    foreach ($m in [regex]::Matches($Texte, '\{([^{}]*)\}')) {
        if ($jetonsConnus -cnotcontains $m.Groups[1].Value) { $mauvais += $m.Value }
    }
    if (([regex]::Replace($Texte, '\{[^{}]*\}', '')).IndexOfAny([char[]]'{}') -ge 0) { $mauvais += 'accolade seule' }
    return $mauvais
}
function Expand-Modele([string]$Texte, [System.Collections.IDictionary]$Valeurs) {
    $t = $Texte
    foreach ($k in @($Valeurs.Keys)) { $t = $t.Replace('{' + $k + '}', [string]$Valeurs[$k]) }
    return $t
}
function Join-Chemin([string]$A, [string]$B) { return ($A.TrimEnd('\') + '\' + $B.TrimStart('\')) }
function ConvertTo-CheminNormal([string]$Chemin) {
    $c = $Chemin.Replace('/', '\')
    if ($c -match '^[A-Za-z]:\\' -or $c.StartsWith('\\')) { $c = [IO.Path]::GetFullPath($c) }
    $c = $c.TrimEnd('\')
    if ($c -match '^[A-Za-z]:$') { $c += '\' }
    return $c
}
# Relation de A par rapport à B : 'egal', 'dedans' (A sous B), 'contient' (B sous A) ou ''
function Get-Relation([string]$A, [string]$B) {
    $a = ConvertTo-CheminNormal $A
    $b = ConvertTo-CheminNormal $B
    if ([string]::Equals($a, $b, [StringComparison]::OrdinalIgnoreCase)) { return 'egal' }
    $pa = if ($a.EndsWith('\')) { $a } else { "$a\" }
    $pb = if ($b.EndsWith('\')) { $b } else { "$b\" }
    if ($a.StartsWith($pb, [StringComparison]::OrdinalIgnoreCase)) { return 'dedans' }
    if ($b.StartsWith($pa, [StringComparison]::OrdinalIgnoreCase)) { return 'contient' }
    return ''
}
# Chemin réel : suit les jonctions et liens des parties qui existent (lecture des attributs seulement)
function Resolve-CheminReel([string]$Chemin, [int]$Profondeur = 0) {
    $c = ConvertTo-CheminNormal $Chemin
    if ($Profondeur -gt 16 -or $c -notmatch '^[A-Za-z]:\\') { return $c }
    $parties = $c.Substring(3).Split([char[]]'\', [StringSplitOptions]::RemoveEmptyEntries)
    $cour = $c.Substring(0, 3)
    for ($i = 0; $i -lt $parties.Count; $i++) {
        $suiv = $cour.TrimEnd('\') + '\' + $parties[$i]
        $item = $null
        try { $item = Get-Item -LiteralPath $suiv -Force -ErrorAction Stop } catch { $item = $null }
        if ($null -eq $item) {
            return (ConvertTo-CheminNormal ($cour.TrimEnd('\') + '\' + ($parties[$i..($parties.Count - 1)] -join '\')))
        }
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            $cible = @($item.Target) | Where-Object { $_ } | Select-Object -First 1
            if ($cible) {
                if (-not [IO.Path]::IsPathRooted($cible)) { $cible = Join-Chemin $cour $cible }
                $cour = Resolve-CheminReel $cible ($Profondeur + 1)
                continue
            }
        }
        $cour = $item.FullName
    }
    return (ConvertTo-CheminNormal $cour)
}
function New-Interdit([string]$Chemin, [string]$Raison) { [pscustomobject]@{ Chemin = $Chemin; Raison = $Raison } }
# Refuse que $Chemin soit égal à un dossier interdit, à l'intérieur ou qu'il le contienne (texte puis chemin réel)
function Test-Isolement([string]$Ou, [string]$Quoi, [string]$Chemin, [object[]]$Interdits) {
    $formes = @(@((ConvertTo-CheminNormal $Chemin), (Resolve-CheminReel $Chemin)) | Select-Object -Unique)
    foreach ($i in $Interdits) {
        if (-not $i.Chemin) { continue }
        $formesI = @(@((ConvertTo-CheminNormal $i.Chemin), (Resolve-CheminReel $i.Chemin)) | Select-Object -Unique)
        $trouve = $null
        foreach ($a in $formes) {
            foreach ($b in $formesI) {
                if (-not $trouve) { $r = Get-Relation $a $b; if ($r) { $trouve = @($r, $a, $b) } }
            }
        }
        $script:nbControles++
        if ($trouve) {
            $verbe = switch ($trouve[0]) {
                'egal' { 'est un dossier interdit' }
                'dedans' { "est à l'intérieur d'un dossier interdit" }
                default { 'contient un dossier interdit' }
            }
            $reel = ''
            if ($trouve[1] -ine (ConvertTo-CheminNormal $Chemin) -or $trouve[2] -ine (ConvertTo-CheminNormal $i.Chemin)) {
                $reel = " ; chemins réels : « $($trouve[1]) » et « $($trouve[2]) »"
            }
            Add-Echec $Ou "$Quoi « $Chemin » $verbe ($($i.Raison) : « $($i.Chemin) »$reel)"
        }
    }
}

# ---------------------------------------------------------------------------------------------------------
# Lecture des scripts de référence par leur arbre syntaxique (jamais exécutés)
function Get-AstFichier([string]$Chemin) {
    if (-not (Test-Path -LiteralPath $Chemin -PathType Leaf)) { throw "script de référence introuvable : $Chemin" }
    $jetons = $null; $erreurs = $null
    $ast = [Parser]::ParseFile($Chemin, [ref]$jetons, [ref]$erreurs)
    if ($erreurs -and $erreurs.Count) { throw "analyse impossible de $Chemin : $($erreurs[0].Message)" }
    return $ast
}
function Get-Deballe($Noeud) {
    $n = $Noeud
    while ($true) {
        if ($n -is [PipelineAst] -and $n.PipelineElements.Count -eq 1) { $n = $n.PipelineElements[0]; continue }
        if ($n -is [CommandExpressionAst]) { $n = $n.Expression; continue }
        if ($n -is [ParenExpressionAst]) { $n = $n.Pipeline; continue }
        if ($n -is [ConvertExpressionAst]) { $n = $n.Child; continue }
        if ($n -is [ArrayExpressionAst] -and $n.SubExpression.Statements.Count -eq 1) { $n = $n.SubExpression.Statements[0]; continue }
        return $n
    }
}
function Resolve-ValeurAst($Noeud, [hashtable]$Vars) {
    $n = Get-Deballe $Noeud
    if ($n -is [StringConstantExpressionAst]) { return [string]$n.Value }
    if ($n -is [ConstantExpressionAst]) { return [string]$n.Value }
    if ($n -is [VariableExpressionAst]) {
        $nom = $n.VariablePath.UserPath
        if ($Vars.ContainsKey($nom)) { return [string]$Vars[$nom] }
        throw "variable `$$nom inconnue dans « $($n.Extent.Text) »"
    }
    if ($n -is [ExpandableStringExpressionAst]) {
        $s = $n.Value
        foreach ($e in $n.NestedExpressions) {
            if (-not ($e -is [VariableExpressionAst])) { throw "expression non prise en charge : « $($e.Extent.Text) »" }
            $s = $s.Replace($e.Extent.Text, (Resolve-ValeurAst $e $Vars))
        }
        return $s
    }
    if ($n -is [CommandAst] -and $n.GetCommandName() -eq 'Join-Path' -and $n.CommandElements.Count -eq 3) {
        return (Join-Chemin (Resolve-ValeurAst $n.CommandElements[1] $Vars) (Resolve-ValeurAst $n.CommandElements[2] $Vars))
    }
    throw "expression non prise en charge : « $($n.Extent.Text) »"
}
function Test-ConditionAst($Noeud, [hashtable]$Vars, [hashtable]$Interrupteurs) {
    $n = Get-Deballe $Noeud
    if ($n -is [UnaryExpressionAst] -and ($n.TokenKind -eq 'Not' -or $n.TokenKind -eq 'Exclaim')) {
        return (-not (Test-ConditionAst $n.Child $Vars $Interrupteurs))
    }
    if ($n -is [VariableExpressionAst]) {
        $nom = $n.VariablePath.UserPath
        if ($Interrupteurs.ContainsKey($nom)) { return [bool]$Interrupteurs[$nom] }
        if ($Vars.ContainsKey($nom)) { return ([string]$Vars[$nom]).Length -gt 0 }
    }
    if ($n -is [BinaryExpressionAst]) {
        $g = Resolve-ValeurAst $n.Left $Vars
        $d = Resolve-ValeurAst $n.Right $Vars
        switch ($n.Operator.ToString()) {
            'Ieq' { return ($g -eq $d) }
            'Ine' { return ($g -ne $d) }
            'Ceq' { return ($g -ceq $d) }
            'Cne' { return ($g -cne $d) }
        }
    }
    throw "condition non prise en charge : « $($n.Extent.Text) »"
}
function Get-ParamDefauts($Ast) {
    $vals = @{}; $inter = @{}
    foreach ($p in $Ast.ParamBlock.Parameters) {
        $nom = $p.Name.VariablePath.UserPath
        if ($p.StaticType -eq [System.Management.Automation.SwitchParameter]) { $inter[$nom] = $false; continue }
        if ($p.DefaultValue) { $vals[$nom] = Resolve-ValeurAst $p.DefaultValue $vals }
    }
    return @{ Valeurs = $vals; Interrupteurs = $inter }
}
function Get-Affectations($Ast, [string]$Nom, [string[]]$Operateurs = @('Equals')) {
    $pred = {
        param($x)
        $x -is [AssignmentStatementAst] -and $Operateurs -contains $x.Operator.ToString() -and
        $x.Left -is [VariableExpressionAst] -and $x.Left.VariablePath.UserPath -eq $Nom
    }.GetNewClosure()
    return @($Ast.FindAll($pred, $true))
}
function Get-Affectation($Ast, [string]$Nom) {
    $l = @(Get-Affectations $Ast $Nom)
    if ($l.Count -ne 1) { throw "le script a $($l.Count) affectations de `$$Nom (1 attendue) : il a changé, le test est à revoir" }
    return $l[0]
}
# Vrai si l'affectation s'exécute avec les réglages par défaut (conditions if simples seulement)
function Test-AffectationActive($Affectation, [hashtable]$Vars, [hashtable]$Interrupteurs) {
    $enfant = $Affectation; $parent = $Affectation.Parent
    while ($null -ne $parent) {
        if ($parent -is [IfStatementAst]) {
            $clause = $null
            foreach ($c in $parent.Clauses) { if ([object]::ReferenceEquals($c.Item2, $enfant)) { $clause = $c } }
            if ($null -eq $clause) { throw "affectation dans un else, non prise en charge : « $($Affectation.Extent.Text) »" }
            foreach ($c in $parent.Clauses) {
                if ([object]::ReferenceEquals($c, $clause)) { break }
                if (Test-ConditionAst $c.Item1 $Vars $Interrupteurs) { return $false }
            }
            if (-not (Test-ConditionAst $clause.Item1 $Vars $Interrupteurs)) { return $false }
        }
        elseif ($parent -is [LoopStatementAst] -or $parent -is [ScriptBlockExpressionAst] -or $parent -is [FunctionDefinitionAst]) {
            throw "affectation dans une boucle, une fonction ou un bloc, non prise en charge : « $($Affectation.Extent.Text) »"
        }
        $enfant = $parent; $parent = $parent.Parent
    }
    return $true
}
function Get-Elements($Noeud, [hashtable]$Vars) {
    $n = Get-Deballe $Noeud
    if ($n -is [ArrayLiteralAst]) { foreach ($e in $n.Elements) { Resolve-ValeurAst $e $Vars } }
    else { Resolve-ValeurAst $n $Vars }
}
# Liste construite par "$x = @(...)" puis "$x += @(...)", conditions comprises
function Get-ListeConstruite($Ast, [string]$Nom, [hashtable]$Vars, [hashtable]$Interrupteurs) {
    $liste = New-Object 'System.Collections.Generic.List[string]'
    foreach ($af in @(Get-Affectations $Ast $Nom @('Equals', 'PlusEquals') | Sort-Object { $_.Extent.StartOffset })) {
        if (-not (Test-AffectationActive $af $Vars $Interrupteurs)) { continue }
        if ($af.Operator.ToString() -eq 'Equals') { $liste.Clear() }
        foreach ($v in @(Get-Elements $af.Right $Vars)) { $liste.Add([string]$v) }
    }
    if ($liste.Count -eq 0) { throw "le script ne construit pas `$$Nom" }
    return $liste.ToArray()
}
# Table de variables "$x = [ordered]@{...}" ; un ajout "$x['...'] = ..." actif par défaut n'est pas pris en charge
function Get-TableConstruite($Ast, [string]$Nom, [hashtable]$Vars, [hashtable]$Interrupteurs) {
    $h = Get-Deballe (Get-Affectation $Ast $Nom).Right
    if (-not ($h -is [HashtableAst])) { throw "`$$Nom n'est pas une table : « $($h.Extent.Text) »" }
    $paires = foreach ($kv in $h.KeyValuePairs) {
        [pscustomobject]@{ Cle = (Resolve-ValeurAst $kv.Item1 @{}); Valeur = (Resolve-ValeurAst $kv.Item2 $Vars) }
    }
    $pred = {
        param($x)
        $x -is [AssignmentStatementAst] -and $x.Left -is [IndexExpressionAst] -and
        $x.Left.Target -is [VariableExpressionAst] -and $x.Left.Target.VariablePath.UserPath -eq $Nom
    }.GetNewClosure()
    foreach ($ajout in @($Ast.FindAll($pred, $true))) {
        if (Test-AffectationActive $ajout $Vars $Interrupteurs) { throw "le script ajoute une variable par défaut (« $($ajout.Extent.Text) ») : non pris en charge" }
    }
    return @($paires)
}
function Get-Fiches($Noeud) {
    $h = Get-Deballe $Noeud
    if (-not ($h -is [HashtableAst])) { throw "table attendue : « $($h.Extent.Text) »" }
    $fiches = @{}
    foreach ($kv in $h.KeyValuePairs) {
        $fiche = @{}
        $sous = Get-Deballe $kv.Item2
        if (-not ($sous -is [HashtableAst])) { throw "table attendue : « $($sous.Extent.Text) »" }
        foreach ($c in $sous.KeyValuePairs) { $fiche[(Resolve-ValeurAst $c.Item1 @{})] = Resolve-ValeurAst $c.Item2 @{} }
        $fiches[(Resolve-ValeurAst $kv.Item1 @{})] = $fiche
    }
    return $fiches
}
function Get-ArgumentSetLocation($Ast, [hashtable]$Vars) {
    $l = @($Ast.FindAll({ param($x) $x -is [CommandAst] -and $x.GetCommandName() -eq 'Set-Location' }, $true))
    if ($l.Count -ne 1) { throw "le script a $($l.Count) Set-Location (1 attendu)" }
    return (Resolve-ValeurAst $l[0].CommandElements[$l[0].CommandElements.Count - 1] $Vars)
}
function Remove-Guillemets([string]$S) {
    # Le script entoure le chemin du jeu de guillemets parce que Start-Process joint la liste par des espaces ;
    # le profil garde l'argument nu, JLVI le cite lui-même.
    if ($S.Length -ge 2 -and $S.StartsWith('"') -and $S.EndsWith('"')) { return $S.Substring(1, $S.Length - 2) }
    return $S
}

# ---------------------------------------------------------------------------------------------------------
# Profil -> valeurs des jetons, variables et arguments développés
function Get-ValeursModele($P) {
    $v = [ordered]@{}
    $v['racine'] = '{racine}'
    $v['travail'] = '{travail}'
    $v['jeu'] = '{jeu}'
    $v['nom'] = [string]$P.nom
    $v['paquet'] = [string]$P.paquet.dossier
    $v['donnees'] = Expand-Modele ([string]$P.donnees) $v
    $v['cache'] = Expand-Modele ([string]$P.cache) $v
    return $v
}
function Get-VariablesDeveloppees($P) {
    $v = Get-ValeursModele $P
    foreach ($pr in $P.variables.PSObject.Properties) { [pscustomobject]@{ Cle = $pr.Name; Valeur = (Expand-Modele ([string]$pr.Value) $v) } }
}
function Get-ArgumentsDeveloppes($P) {
    $v = Get-ValeursModele $P
    foreach ($a in @($P.arguments)) { Expand-Modele ([string]$a) $v }
}
function Get-DossierJeuProfil($P) {
    if (Test-Champ $P 'jeu') { return [string]$P.jeu }
    $f = Join-Path ([string]$P.paquet.dossier) 'game-dir.txt'
    if (Test-Path -LiteralPath $f -PathType Leaf) {
        $l = Get-Content -LiteralPath $f -TotalCount 1 -Encoding UTF8
        if ($l) { return ([string]$l).Trim() }
    }
    return ''
}
# $Nom : la référence comparée, « le script » (contrôle 3a) ou « la référence figée » (contrôle 3b)
function Compare-Paires([string]$Ou, [string]$Quoi, [object[]]$Script, [object[]]$Profil, [string[]]$SansValeur = @(), [string]$Nom = 'le script') {
    $avant = $script:echecs.Count
    $nomsS = @($Script | ForEach-Object { $_.Cle }); $nomsP = @($Profil | ForEach-Object { $_.Cle })
    foreach ($k in $nomsS) { Assert-Regle ($nomsP -ccontains $k) $Ou "$Quoi : $k manque ($Nom la pose)" }
    foreach ($k in $nomsP) { Assert-Regle ($nomsS -ccontains $k) $Ou "$Quoi : $k en trop ($Nom ne la pose pas)" }
    foreach ($s in $Script) {
        if ($SansValeur -ccontains $s.Cle) { continue }
        $q = @($Profil | Where-Object { $_.Cle -ceq $s.Cle }) | Select-Object -First 1
        if ($q) { Assert-Regle ($q.Valeur -ceq $s.Valeur) $Ou "$Quoi $($s.Cle) : $Nom « $($s.Valeur) », profil « $($q.Valeur) »" }
    }
    if ($script:echecs.Count -eq $avant) {
        Assert-Regle (($nomsS -join '|') -ceq ($nomsP -join '|')) $Ou "$Quoi : mêmes variables que $Nom, mais pas dans le même ordre"
    }
}
function Compare-Arguments([string]$Ou, [string[]]$Script, [string[]]$Profil, [string]$Nom = 'le script') {
    $ok = ($Script.Count -eq $Profil.Count)
    if ($ok) { for ($i = 0; $i -lt $Script.Count; $i++) { if ($Script[$i] -cne $Profil[$i]) { $ok = $false } } }
    Assert-Regle $ok $Ou ("arguments différents : {0} [{1}], profil [{2}]" -f $Nom, ($Script -join ' | '), ($Profil -join ' | '))
}

# ---------------------------------------------------------------------------------------------------------
# Références du contrôle 3 : une fiche par profil comparé, lue dans un script (3a) ou dans la référence figée (3b)
# Fiche de jouer-g7-keep.ps1 pour -Paquet $Cle, réglages par défaut (chemins réels de ce PC)
function Get-FicheScriptG7($G7, [string]$Cle) {
    $fiche = $G7.Fiches[$Cle]
    if (-not $fiche) { throw "le script n'a pas de fiche $Cle dans `$profiles" }
    $vars = @{} + $G7.Defauts.Valeurs
    $vars['Paquet'] = $Cle; $vars['pkg'] = $fiche['Pkg']; $vars['data'] = $fiche['Data']; $vars['gameDir'] = '{jeu}'
    $vars['title'] = Resolve-ValeurAst (Get-Affectation $G7.Ast 'title').Right $vars
    $vars['exe'] = Resolve-ValeurAst (Get-Affectation $G7.Ast 'exe').Right $vars
    $variables = @(Get-TableConstruite $G7.Ast 'set' $vars $G7.Defauts.Interrupteurs)
    $arguments = @(Get-ListeConstruite $G7.Ast 'args_' $vars $G7.Defauts.Interrupteurs | ForEach-Object { Remove-Guillemets $_ })
    return [pscustomobject]@{
        Paquet = [string]$fiche['Pkg']; Exe = [string]$vars['exe']; Sha = [string]$fiche['Sha']; Donnees = [string]$fiche['Data']
        Libelle = [string]$fiche['Label']; Prefixe = [string]$fiche['Stem']; Pipelines = [string]$G7.Defauts.Valeurs['MinPipelines']
        VraiesSauvegardes = [string]$G7.Defauts.Valeurs['RealData']; Travail = [string](Get-ArgumentSetLocation $G7.Ast $vars)
        Variables = $variables; Arguments = [string[]]$arguments
    }
}
# Fiche de jouer-fpl-leger.ps1, réglages par défaut (chemins réels de ce PC)
function Get-FicheScriptFpl($AstF) {
    $defF = Get-ParamDefauts $AstF
    $vars = @{} + $defF.Valeurs
    $vars['gameDir'] = '{jeu}'
    foreach ($n in 'pack', 'bin', 'exe', 'title') { $vars[$n] = Resolve-ValeurAst (Get-Affectation $AstF $n).Right $vars }
    $variables = @(Get-TableConstruite $AstF 'set' $vars $defF.Interrupteurs)
    $arguments = @(Get-ListeConstruite $AstF 'a' $vars $defF.Interrupteurs | ForEach-Object { Remove-Guillemets $_ })
    return [pscustomobject]@{ Paquet = [string]$vars['pack']; Exe = [string]$vars['exe']; Variables = $variables; Arguments = [string[]]$arguments }
}
# Lit la référence figée du dépôt ; lève une erreur si elle est absente, illisible ou incomplète
function Read-ReferenceFigee([string]$Chemin) {
    if (-not (Test-Path -LiteralPath $Chemin -PathType Leaf)) { throw "référence figée absente : $Chemin" }
    $f = (Get-Content -LiteralPath $Chemin -Raw -Encoding UTF8) | ConvertFrom-Json
    if (-not (Test-Objet $f) -or $f.format -ne 1) { throw 'référence figée : format 1 attendu' }
    $g = $f.'jouer-g7-keep'; $q = $f.'jouer-fpl-leger'
    if (-not (Test-Objet $g) -or -not (Test-Objet $q)) { throw 'référence figée : sections jouer-g7-keep et jouer-fpl-leger attendues' }
    $paires = { param($Liste) @($Liste | ForEach-Object { [pscustomobject]@{ Cle = [string]$_.nom; Valeur = [string]$_.valeur } }) }
    $fiches = @{}
    foreach ($x in @($g.fiches)) {
        $fiches[[string]$x.cle] = [pscustomobject]@{
            Paquet = [string]$x.paquet; Exe = [string]$x.exe; Sha = [string]$x.sha256_debut; Donnees = [string]$x.donnees
            Libelle = [string]$x.libelle; Prefixe = [string]$x.prefixe_journal; Pipelines = [string]$g.pipelines_minimum
            VraiesSauvegardes = [string]$g.vraies_sauvegardes; Travail = [string]$x.dossier_de_travail
            Variables = (& $paires $x.variables); Arguments = [string[]]@($x.arguments | ForEach-Object { [string]$_ })
        }
    }
    $r = [pscustomobject]@{
        DossierJeu = [string]$f.dossier_du_jeu; Choix = [string[]]@($g.choix | ForEach-Object { [string]$_ })
        VraiesSauvegardes = [string]$g.vraies_sauvegardes; G7 = $fiches
        Fpl = [pscustomobject]@{ Paquet = [string]$q.paquet; Exe = [string]$q.exe; Variables = (& $paires $q.variables); Arguments = [string[]]@($q.arguments | ForEach-Object { [string]$_ }) }
    }
    $vides = @()
    if (-not $r.DossierJeu) { $vides += 'dossier_du_jeu' }
    if ($r.Choix.Count -eq 0) { $vides += 'jouer-g7-keep.choix' }
    foreach ($c in $r.Choix) {
        $x = $fiches[$c]
        if (-not $x) { $vides += "jouer-g7-keep.fiches[$c]"; continue }
        foreach ($n in 'Paquet', 'Exe', 'Sha', 'Donnees', 'Libelle', 'Prefixe', 'Pipelines', 'VraiesSauvegardes', 'Travail') { if (-not $x.$n) { $vides += "$c.$n" } }
        if (@($x.Variables).Count -eq 0 -or @($x.Arguments).Count -eq 0) { $vides += "$c : variables ou arguments" }
    }
    foreach ($n in 'Paquet', 'Exe') { if (-not $r.Fpl.$n) { $vides += "jouer-fpl-leger.$n" } }
    if (@($r.Fpl.Variables).Count -eq 0 -or @($r.Fpl.Arguments).Count -eq 0) { $vides += 'jouer-fpl-leger : variables ou arguments' }
    if ($vides.Count) { throw "référence figée incomplète : $($vides -join ', ')" }
    return $r
}
# Compare un profil (G7, H2, H4, H6) à une fiche de jouer-g7-keep.ps1
function Compare-ProfilG7([string]$Ou, $P, $R, [string]$Nom) {
    Assert-Regle ((ConvertTo-CheminNormal $P.paquet.dossier) -ieq (ConvertTo-CheminNormal $R.Paquet)) $Ou "paquet.dossier : profil « $($P.paquet.dossier) », $Nom « $($R.Paquet) »"
    Assert-Regle ((ConvertTo-CheminNormal (Join-Chemin $P.paquet.dossier $P.paquet.exe)) -ieq (ConvertTo-CheminNormal $R.Exe)) $Ou "paquet.exe : $Nom lance « $($R.Exe) »"
    Assert-Regle ($P.paquet.sha256_debut -ceq $R.Sha.ToLowerInvariant()) $Ou "paquet.sha256_debut : profil $($P.paquet.sha256_debut), $Nom $($R.Sha)"
    Assert-Regle ((ConvertTo-CheminNormal $P.donnees) -ieq (ConvertTo-CheminNormal $R.Donnees)) $Ou "donnees : profil « $($P.donnees) », $Nom « $($R.Donnees) »"
    Assert-Regle ($P.libelle -ceq $R.Libelle) $Ou "libelle : profil « $($P.libelle) », $Nom « $($R.Libelle) »"
    $prefixe = if (Test-Champ $P 'prefixe_journal') { $P.prefixe_journal } else { $P.nom }
    Assert-Regle ($prefixe -ceq $R.Prefixe) $Ou "prefixe_journal : profil « $prefixe », $Nom « $($R.Prefixe) »"
    $seuil = if (Test-Champ $P 'pipelines_minimum') { [string]$P.pipelines_minimum } else { [string]$pipelinesParDefaut }
    Assert-Regle ($seuil -eq $R.Pipelines) $Ou "pipelines_minimum : profil $seuil, $Nom $($R.Pipelines)"
    $proteges = @($P.source_des_sauvegardes) + @(if (Test-Champ $P 'dossiers_proteges') { $P.dossiers_proteges })
    Assert-Regle (@($proteges | Where-Object { (Get-Relation $_ $R.VraiesSauvegardes) -eq 'egal' }).Count -gt 0) $Ou "les vraies sauvegardes de $Nom ($($R.VraiesSauvegardes)) ne sont ni la source ni un dossier protégé du profil"
    Assert-Regle (-not (Test-Champ $P 'jeu')) $Ou 'le script lit le dossier du jeu dans game-dir.txt du paquet : le profil ne doit pas avoir de champ jeu'
    $travail = Expand-Modele ([string]$(if (Test-Champ $P 'dossier_de_travail') { $P.dossier_de_travail } else { '{travail}' })) (Get-ValeursModele $P)
    Assert-Regle ((ConvertTo-CheminNormal $travail) -ieq (ConvertTo-CheminNormal $R.Travail)) $Ou "dossier_de_travail : profil « $travail », $Nom « $($R.Travail) »"
    Compare-Paires $Ou 'variables' $R.Variables @(Get-VariablesDeveloppees $P) @() $Nom
    Compare-Arguments $Ou $R.Arguments @(Get-ArgumentsDeveloppes $P) $Nom
}
# Compare FPL-leger à la fiche de jouer-fpl-leger.ps1 (données et cache volontairement déplacés)
function Compare-ProfilFpl([string]$Ou, $P, $R, [string]$Nom) {
    $varsProfil = @(Get-VariablesDeveloppees $P)
    Assert-Regle ((ConvertTo-CheminNormal $P.paquet.dossier) -ieq (ConvertTo-CheminNormal $R.Paquet)) $Ou "paquet.dossier : profil « $($P.paquet.dossier) », $Nom « $($R.Paquet) »"
    Assert-Regle ((ConvertTo-CheminNormal (Join-Chemin $P.paquet.dossier $P.paquet.exe)) -ieq (ConvertTo-CheminNormal $R.Exe)) $Ou "paquet.exe : $Nom lance « $($R.Exe) »"
    Compare-Paires $Ou 'variables' $R.Variables $varsProfil @('LARP_DATA_DIR', 'LARP_CACHE_DIR') $Nom
    foreach ($n in 'LARP_DATA_DIR', 'LARP_CACHE_DIR') {
        $s = @($R.Variables | Where-Object { $_.Cle -ceq $n })[0]; $q = @($varsProfil | Where-Object { $_.Cle -ceq $n })[0]
        if ($s -and $q) { Assert-Regle ((Get-Relation $q.Valeur $s.Valeur) -eq '') $Ou "$n : le profil doit utiliser une copie, pas « $($s.Valeur) » du pack (S1, S7)" }
    }
    Compare-Arguments $Ou $R.Arguments @(Get-ArgumentsDeveloppes $P) $Nom
}
# Fiche -> lignes « chemin = valeur » (ordre des variables et des arguments compris), pour le contrôle 3c
function ConvertTo-LignesFiche($R, [string]$Prefixe) {
    foreach ($n in @($R.PSObject.Properties.Name)) {
        $v = $R.$n
        if ($n -eq 'Variables') { $i = 0; foreach ($x in @($v)) { "$Prefixe.variables[$i] = $($x.Cle)=$($x.Valeur)"; $i++ } }
        elseif ($n -eq 'Arguments') { $i = 0; foreach ($x in @($v)) { "$Prefixe.arguments[$i] = $x"; $i++ } }
        else { "$Prefixe.$n = $v" }
    }
}

# ---------------------------------------------------------------------------------------------------------
# Contrôle d'un profil seul
function Test-Profil($P, [string]$Ou, [string]$NomFichier, [object[]]$InterditsCommuns) {
    if (-not (Test-Objet $P)) { Add-Echec $Ou 'le fichier doit contenir un objet JSON'; return }
    foreach ($n in $P.PSObject.Properties.Name) { Assert-Regle (@($champsRacine.Keys) -ccontains $n) $Ou "champ inconnu : $n" }
    foreach ($n in $champsRacine.Keys) { if ($champsRacine[$n]) { Assert-Regle (Test-Champ $P $n) $Ou "champ obligatoire absent : $n" } }

    if (Test-Champ $P 'format') { Assert-Regle ((Test-Entier $P.format) -and $P.format -eq 1) $Ou 'format : doit valoir 1 (entier)' }
    $nomOk = $false
    if (Test-Champ $P 'nom') {
        $nomOk = ($P.nom -is [string]) -and ($P.nom -cmatch '^[A-Za-z0-9][A-Za-z0-9_-]{0,31}$')
        Assert-Regle $nomOk $Ou 'nom : 1 à 32 caractères parmi lettres sans accent, chiffres, - et _'
        if ($nomOk) { Assert-Regle ($P.nom -ieq $NomFichier) $Ou "nom « $($P.nom) » différent du nom du fichier « $NomFichier.json »" }
    }
    if (Test-Champ $P 'libelle') { Assert-Regle (Test-Texte $P.libelle) $Ou 'libelle : texte non vide attendu' }
    if (Test-Champ $P 'origine') { Assert-Regle (Test-Texte $P.origine) $Ou 'origine : texte non vide attendu' }
    if (Test-Champ $P 'notes') { Assert-Regle (Test-ListeDeTextes $P.notes) $Ou 'notes : liste de textes attendue' }
    if (Test-Champ $P 'code_tiers') { Assert-Regle ($P.code_tiers -is [bool]) $Ou 'code_tiers : true ou false attendu' }
    $codeTiers = (Test-Champ $P 'code_tiers') -and ($P.code_tiers -eq $true)
    if ($codeTiers) { Write-Remarque 'profil marqué « modifié : code tiers » (S5)' }

    # paquet
    $paquetOk = $false
    if (Test-Champ $P 'paquet') {
        $q = $P.paquet
        if (-not (Test-Objet $q)) { Add-Echec $Ou 'paquet : objet attendu' }
        else {
            foreach ($n in $q.PSObject.Properties.Name) { Assert-Regle (@($champsPaquet.Keys) -ccontains $n) $Ou "champ inconnu : paquet.$n" }
            foreach ($n in $champsPaquet.Keys) { if ($champsPaquet[$n]) { Assert-Regle (Test-Champ $q $n) $Ou "champ obligatoire absent : paquet.$n" } }
            $paquetOk = (Test-Champ $q 'dossier') -and (Test-CheminAbsolu $q.dossier)
            if (Test-Champ $q 'dossier') { Assert-Regle $paquetOk $Ou "paquet.dossier : chemin absolu attendu, pas « $($q.dossier) »" }
            if (Test-Champ $q 'exe') {
                $okExe = ($q.exe -is [string]) -and ($q.exe -match '^[^\\/:*?"<>|{}]+(\\[^\\/:*?"<>|{}]+)*\.exe$') -and
                    (@($q.exe.Split('\') | Where-Object { $_ -eq '.' -or $_ -eq '..' }).Count -eq 0)
                Assert-Regle $okExe $Ou "paquet.exe : chemin relatif au paquet finissant par .exe, pas « $($q.exe) »"
            }
            if (Test-Champ $q 'famille') { Assert-Regle ($familles -ccontains $q.famille) $Ou "paquet.famille : une valeur parmi $($familles -join ', ')" }
            if (Test-Champ $q 'sha256_debut') { Assert-Regle (($q.sha256_debut -is [string]) -and ($q.sha256_debut -cmatch '^[0-9a-f]{16}$')) $Ou 'paquet.sha256_debut : 16 caractères hexadécimaux minuscules' }
            if (Test-Champ $q 'sha256') {
                $okSha = ($q.sha256 -is [string]) -and ($q.sha256 -cmatch '^[0-9a-f]{64}$')
                Assert-Regle $okSha $Ou 'paquet.sha256 : 64 caractères hexadécimaux minuscules'
                if ($okSha -and (Test-Champ $q 'sha256_debut')) { Assert-Regle ($q.sha256.StartsWith([string]$q.sha256_debut)) $Ou 'paquet.sha256 ne commence pas par paquet.sha256_debut' }
            }
            if (Test-Champ $q 'options_connues') {
                Assert-Regle ((Test-Liste $q.options_connues) -and @($q.options_connues | Where-Object { -not (($_ -is [string]) -and ($_ -cmatch '^((LARP|VICTORY|MINIVI)_[A-Z0-9_]+|--[a-z0-9][a-z0-9-]*)$')) }).Count -eq 0) $Ou 'paquet.options_connues : liste de noms de variables (LARP_...) ou d''options (--...)'
            }
            if (Test-Champ $q 'dll_attendues') {
                Assert-Regle ((Test-Liste $q.dll_attendues) -and @($q.dll_attendues | Where-Object { -not (($_ -is [string]) -and ($_ -match '^[A-Za-z0-9_.+-]+\.dll$')) }).Count -eq 0) $Ou 'paquet.dll_attendues : liste de noms de fichiers .dll, sans dossier'
            }
        }
    }

    # dossiers
    $donneesOk = (Test-Champ $P 'donnees') -and (Test-CheminModele $P.donnees @('racine') @('nom'))
    if (Test-Champ $P 'donnees') { Assert-Regle $donneesOk $Ou "donnees : chemin absolu (ou {racine}\...) attendu, pas « $($P.donnees) »" }
    $sourceOk = (Test-Champ $P 'source_des_sauvegardes') -and (Test-CheminAbsolu $P.source_des_sauvegardes)
    if (Test-Champ $P 'source_des_sauvegardes') { Assert-Regle $sourceOk $Ou "source_des_sauvegardes : chemin absolu attendu, pas « $($P.source_des_sauvegardes) »" }
    if (Test-Champ $P 'dossiers_proteges') {
        Assert-Regle ((Test-Liste $P.dossiers_proteges) -and @($P.dossiers_proteges | Where-Object { -not (Test-CheminAbsolu $_) }).Count -eq 0) $Ou 'dossiers_proteges : liste de chemins absolus attendue'
    }
    if (Test-Champ $P 'jeu') { Assert-Regle (Test-CheminAbsolu $P.jeu) $Ou "jeu : chemin absolu attendu, pas « $($P.jeu) »" }
    $cacheOk = (Test-Champ $P 'cache') -and (Test-CheminModele $P.cache @('racine', 'paquet') @('nom'))
    if (Test-Champ $P 'cache') { Assert-Regle $cacheOk $Ou "cache : chemin absolu, {racine}\... ou {paquet}\... attendu, pas « $($P.cache) »" }
    $travailBrut = if (Test-Champ $P 'dossier_de_travail') { $P.dossier_de_travail } else { '{travail}' }
    $travailOk = Test-CheminModele $travailBrut @('travail', 'racine', 'paquet') @('nom')
    Assert-Regle $travailOk $Ou "dossier_de_travail : {travail}, {paquet}, {racine}\... ou chemin absolu attendu, pas « $travailBrut »"

    # réglages
    if (Test-Champ $P 'prereglage') { Assert-Regle ($prereglages -ccontains $P.prereglage) $Ou "prereglage : une valeur parmi $($prereglages -join ', ')" }
    if (Test-Champ $P 'pipelines_minimum') { Assert-Regle ((Test-Entier $P.pipelines_minimum) -and $P.pipelines_minimum -ge 0) $Ou 'pipelines_minimum : entier positif ou nul attendu' }
    if (Test-Champ $P 'prefixe_journal') { Assert-Regle (($P.prefixe_journal -is [string]) -and ($P.prefixe_journal -cmatch '^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$')) $Ou 'prefixe_journal : lettres sans accent, chiffres, - et _' }

    # variables
    if (Test-Champ $P 'variables') {
        $vs = $P.variables
        if (-not (Test-Objet $vs)) { Add-Echec $Ou 'variables : objet attendu' }
        else {
            $noms = @($vs.PSObject.Properties.Name)
            foreach ($pr in $vs.PSObject.Properties) {
                $n = $pr.Name; $val = $pr.Value
                Assert-Regle ($n -cmatch '^(LARP|VICTORY|MINIVI)_[A-Z0-9_]+$') $Ou "variables : nom « $n » invalide (LARP_..., VICTORY_... ou MINIVI_..., en majuscules)"
                if (-not ($val -is [string])) { Add-Echec $Ou "variables.$n : la valeur doit être un texte entre guillemets"; continue }
                $mauvais = @(Get-JetonsInconnus $val)
                Assert-Regle ($mauvais.Count -eq 0) $Ou "variables.$n : jeton inconnu $($mauvais -join ', ')"
                if (-not $codeTiers) {
                    Assert-Regle ($variablesCodeTiers -cnotcontains $n) $Ou "variables.$n : code tiers interdit sans « code_tiers »: true (S5)"
                }
            }
            Assert-Regle ($noms -ccontains 'LARP_DATA_DIR') $Ou 'variables : LARP_DATA_DIR obligatoire (S6), sinon la couche retombe sur son dossier par défaut, partagé avec LarpCity'
            Assert-Regle ($noms -ccontains 'LARP_CACHE_DIR') $Ou 'variables : LARP_CACHE_DIR obligatoire (S6)'
            if ($noms -ccontains 'LARP_DATA_DIR') { Assert-Regle ($vs.LARP_DATA_DIR -ceq '{donnees}') $Ou "variables.LARP_DATA_DIR doit valoir {donnees}, pas « $($vs.LARP_DATA_DIR) »" }
            if ($noms -ccontains 'LARP_CACHE_DIR') { Assert-Regle ($vs.LARP_CACHE_DIR -ceq '{cache}') $Ou "variables.LARP_CACHE_DIR doit valoir {cache}, pas « $($vs.LARP_CACHE_DIR) »" }
            if ($noms -ccontains 'LARP_MNK_BINDINGS') { Assert-Regle (([string]$vs.LARP_MNK_BINDINGS).StartsWith('{donnees}\')) $Ou 'variables.LARP_MNK_BINDINGS doit être sous {donnees}\' }
            if (($noms -ccontains 'LARP_NO_MODS') -and -not $codeTiers) { Assert-Regle ($vs.LARP_NO_MODS -ceq '1') $Ou 'variables.LARP_NO_MODS doit valoir 1 (S5)' }
        }
    }

    # arguments
    if (Test-Champ $P 'arguments') {
        $as = $P.arguments
        if (-not (Test-ListeDeTextes $as) -or @($as).Count -lt 2) { Add-Echec $Ou 'arguments : liste de textes non vides attendue (au moins run et le jeu)' }
        else {
            $as = @($as)
            Assert-Regle ($as[0] -ceq 'run') $Ou "arguments : le premier doit être run, pas « $($as[0]) »"
            Assert-Regle ($as[1] -ceq $titre) $Ou "arguments : le deuxième doit être $titre, pas « $($as[1]) »"
            Assert-Regle ($as -ccontains '--execute') $Ou 'arguments : --execute manque'
            $i = [Array]::IndexOf([string[]]$as, '--console')
            Assert-Regle ($i -ge 0 -and $i + 1 -lt $as.Count -and @('series-s', 'series-x') -ccontains $as[$i + 1]) $Ou 'arguments : --console series-s ou --console series-x attendu'
            foreach ($a in $as) {
                $mauvais = @(Get-JetonsInconnus $a)
                Assert-Regle ($mauvais.Count -eq 0) $Ou "arguments « $a » : jeton inconnu $($mauvais -join ', ')"
            }
        }
    }

    # isolement des dossiers où la couche écrit (S1, S6, S7)
    if (-not ($paquetOk -and $donneesOk -and $cacheOk -and $travailOk -and $nomOk)) {
        Add-Echec $Ou "contrôle des dossiers impossible : paquet.dossier, donnees, cache, dossier_de_travail ou nom invalide"
        return
    }
    $valeurs = Get-ValeursModele $P
    $jeu = Get-DossierJeuProfil $P
    # Tableaux simples : sous PowerShell 5.1, @() sur une List[object] lève « Les types des arguments ne correspondent pas »
    $sauvegardes = @($InterditsCommuns | Where-Object { $_.Raison -ne 'dossier du jeu' })
    if ($sourceOk) { $sauvegardes += (New-Interdit $P.source_des_sauvegardes 'source de la copie des sauvegardes') }
    if ((Test-Champ $P 'dossiers_proteges') -and (Test-Liste $P.dossiers_proteges)) { foreach ($d in $P.dossiers_proteges) { $sauvegardes += (New-Interdit $d 'dossier protégé du profil') } }
    $jeux = @($InterditsCommuns | Where-Object { $_.Raison -eq 'dossier du jeu' })
    if ($jeu) { $jeux += (New-Interdit $jeu 'dossier du jeu (game-dir.txt du paquet)') }
    $autres = @(
        (New-Interdit $P.paquet.dossier 'dossier du paquet')
        $(if ($env:LOCALAPPDATA) { New-Interdit (Join-Path $env:LOCALAPPDATA 'larp') 'données de larp et de LarpCity' })
        $(if ($env:LOCALAPPDATA) { New-Interdit (Join-Path $env:LOCALAPPDATA 'victory') 'données de victory' })
        $(if ($env:APPDATA) { New-Interdit (Join-Path $env:APPDATA 'app.skuza.vodka') 'données du lanceur vodka' })  # jlvi-securite: lecture seule (dossier interdit, comparé seulement)
        (New-Interdit 'F:\UserData' 'dossier F:\UserData')  # jlvi-securite: lecture seule (dossier interdit, comparé seulement)
    )
    $donnees = [string]$valeurs['donnees']
    if ($donnees.Contains('{')) { Write-Remarque "donnees sous {racine} : contrôlé par JLVI au lancement" }
    else {
        Test-Isolement $Ou 'dossier de données' $donnees (@($jeux) + @($sauvegardes) + @($autres))
        if (-not (Test-Path -LiteralPath $donnees -PathType Container)) { Write-Remarque "dossier de données absent pour l'instant ($donnees) : à créer par copie vérifiée avant de jouer" }
    }
    $cache = [string]$valeurs['cache']
    if (-not $cache.Contains('{')) {
        Test-Isolement $Ou 'cache' $cache (@($jeux) + @($sauvegardes))
        if (-not $donnees.Contains('{')) {
            $r = Get-Relation $cache $donnees
            Assert-Regle (-not $r) $Ou "le cache « $cache » et le dossier de données « $donnees » se recouvrent"
        }
        if (Get-Relation $cache $P.paquet.dossier) { Write-Remarque 'cache dans le dossier du paquet, comme les lanceurs actuels (S7 : copie explicite à prévoir à l''import)' }
    }
    $travail = Expand-Modele ([string]$travailBrut) $valeurs
    if (-not $travail.Contains('{')) {
        Test-Isolement $Ou 'dossier de travail' $travail (@($jeux) + @($sauvegardes))
        if (Get-Relation $travail $P.paquet.dossier) { Write-Remarque 'dossier de travail dans le paquet, comme jouer-g7-keep.ps1 (annexe C, point 1)' }
    }
}

# ---------------------------------------------------------------------------------------------------------
# Correspondances entre les racines génériques des exemples et les racines réelles de ce PC
$script:Liens = New-Object 'System.Collections.Generic.List[object]'
# Retire la fin commune (segments égaux, casse ignorée) de deux chemins ; rend les deux débuts, ou $null s'ils sont égaux
function Get-Correspondance([string]$Exemple, [string]$Reel) {
    if (-not (Test-CheminAbsolu $Exemple) -or -not (Test-CheminAbsolu $Reel)) { return $null }
    $e = @((ConvertTo-CheminNormal $Exemple).TrimEnd('\').Split('\'))
    $r = @((ConvertTo-CheminNormal $Reel).TrimEnd('\').Split('\'))
    $i = $e.Count - 1; $j = $r.Count - 1
    while ($i -gt 0 -and $j -gt 0 -and $e[$i] -ieq $r[$j]) { $i--; $j-- }
    $debutE = $e[0..$i] -join '\'; $debutR = $r[0..$j] -join '\'
    if ($debutE -ieq $debutR) { return $null }
    return [pscustomobject]@{ Exemple = $debutE; Reel = $debutR }
}
function Add-Lien($Lien, [string]$Origine) {
    if ($null -eq $Lien) { return }
    foreach ($l in $script:Liens) { if ($l.Exemple -ieq $Lien.Exemple) { return } }
    $script:Liens.Add([pscustomobject]@{ Exemple = $Lien.Exemple; Reel = $Lien.Reel; Origine = $Origine })
}
function Convert-VersReel($Chemin) {
    if (-not ($Chemin -is [string]) -or -not $Chemin) { return $Chemin }
    foreach ($l in @($script:Liens | Sort-Object { $_.Exemple.Length } -Descending)) {
        if ($Chemin -ieq $l.Exemple) { return $l.Reel }
        if ($Chemin.StartsWith($l.Exemple + '\', [StringComparison]::OrdinalIgnoreCase)) { return $l.Reel + $Chemin.Substring($l.Exemple.Length) }
    }
    return $Chemin
}
# Remplace, dans les champs de dossiers d'un profil lu, chaque racine d'exemple par la racine réelle
function Convert-ProfilVersReel($P) {
    if ($script:Liens.Count -eq 0 -or -not (Test-Objet $P)) { return }
    if ((Test-Champ $P 'paquet') -and (Test-Objet $P.paquet) -and (Test-Champ $P.paquet 'dossier')) { $P.paquet.dossier = Convert-VersReel $P.paquet.dossier }
    foreach ($n in 'donnees', 'source_des_sauvegardes', 'jeu', 'cache', 'dossier_de_travail') {
        if (Test-Champ $P $n) { $P.$n = Convert-VersReel $P.$n }
    }
    if ((Test-Champ $P 'dossiers_proteges') -and (Test-Liste $P.dossiers_proteges)) {
        $P.dossiers_proteges = @($P.dossiers_proteges | ForEach-Object { Convert-VersReel $_ })
    }
}
# Inverse : dans un texte, chaque racine réelle (suivie de \ ou en fin de texte) redevient la racine d'exemple
function Convert-TexteVersExemple([string]$Texte) {
    $t = $Texte
    foreach ($l in @($script:Liens | Sort-Object { $_.Reel.Length } -Descending)) {
        $t = [regex]::Replace($t, [regex]::Escape($l.Reel) + '(?=\\|$)', $l.Exemple.Replace('$', '$$'), [Text.RegularExpressions.RegexOptions]::IgnoreCase)
    }
    return $t
}
function Convert-FicheVersExemple($R) {
    $copie = [ordered]@{}
    foreach ($n in @($R.PSObject.Properties.Name)) {
        $v = $R.$n
        if ($n -eq 'Variables') { $copie[$n] = @($v | ForEach-Object { [pscustomobject]@{ Cle = $_.Cle; Valeur = (Convert-TexteVersExemple $_.Valeur) } }) }
        elseif ($n -eq 'Arguments') { $copie[$n] = [string[]]@($v | ForEach-Object { Convert-TexteVersExemple $_ }) }
        else { $copie[$n] = Convert-TexteVersExemple ([string]$v) }
    }
    return [pscustomobject]$copie
}

# ---------------------------------------------------------------------------------------------------------
# Comparaisons sautées (référence absente de son emplacement par défaut) : annoncées, comptées, jamais réussies
$script:Sautes = New-Object 'System.Collections.Generic.List[string]'
function Write-Saut([string]$Quoi, [string]$Detail) {
    $script:Sautes.Add("$Quoi : référence absente ($Detail)")
    Write-Host "  [saut] $Quoi : sautée : référence absente ($Detail)"
}

# Écriture de la référence figée (-EcrireReference) : JSON lisible, UTF-8 sans BOM
function ConvertTo-TexteJson([string]$S) {
    $b = New-Object System.Text.StringBuilder
    [void]$b.Append('"')
    foreach ($c in $S.ToCharArray()) {
        if ($c -eq [char]34) { [void]$b.Append('\"') }
        elseif ($c -eq [char]92) { [void]$b.Append('\\') }
        elseif ([int]$c -lt 32) { [void]$b.Append(('\u{0:x4}' -f [int]$c)) }
        else { [void]$b.Append($c) }
    }
    [void]$b.Append('"')
    return $b.ToString()
}
function Get-JsonPaires($Variables, [string]$Retrait) {
    $l = @($Variables)
    for ($i = 0; $i -lt $l.Count; $i++) {
        $fin = if ($i -lt $l.Count - 1) { ',' } else { '' }
        "$Retrait{ `"nom`": $(ConvertTo-TexteJson $l[$i].Cle), `"valeur`": $(ConvertTo-TexteJson $l[$i].Valeur) }$fin"
    }
}
function Get-JsonListe([string[]]$Textes) { '[' + ((@($Textes) | ForEach-Object { ConvertTo-TexteJson $_ }) -join ', ') + ']' }
function Write-ReferenceFigee([string]$Chemin, [string[]]$Choix, [hashtable]$FichesG7, $FicheFpl, [string]$DossierJeuExemple) {
    $j = New-Object 'System.Collections.Generic.List[string]'
    $premiere = $FichesG7[$Choix[0]]
    $j.Add('{')
    $j.Add('  "format": 1,')
    $j.Add('  "description": ' + (ConvertTo-TexteJson ("Référence figée du contrôle 3 de outils\tester-profils.ps1 : valeurs lues le $(Get-Date -Format 'dd/MM/yyyy') dans jouer-g7-keep.ps1 et jouer-fpl-leger.ps1 (scripts de l'utilisateur, hors dépôt, réglages par défaut), racines réelles remplacées par celles des exemples. Écrite par tester-profils.ps1 -EcrireReference ; ne pas modifier à la main.")) + ',')
    $j.Add('  "dossier_du_jeu": ' + (ConvertTo-TexteJson $DossierJeuExemple) + ',')
    $j.Add('  "jouer-g7-keep": {')
    $j.Add('    "choix": ' + (Get-JsonListe $Choix) + ',')
    $j.Add('    "vraies_sauvegardes": ' + (ConvertTo-TexteJson $premiere.VraiesSauvegardes) + ',')
    $j.Add('    "pipelines_minimum": ' + (ConvertTo-TexteJson $premiere.Pipelines) + ',')
    $j.Add('    "fiches": [')
    for ($i = 0; $i -lt $Choix.Count; $i++) {
        $f = $FichesG7[$Choix[$i]]
        $j.Add('      {')
        $j.Add('        "cle": ' + (ConvertTo-TexteJson $Choix[$i]) + ',')
        $j.Add('        "paquet": ' + (ConvertTo-TexteJson $f.Paquet) + ',')
        $j.Add('        "exe": ' + (ConvertTo-TexteJson $f.Exe) + ',')
        $j.Add('        "sha256_debut": ' + (ConvertTo-TexteJson $f.Sha) + ',')
        $j.Add('        "donnees": ' + (ConvertTo-TexteJson $f.Donnees) + ',')
        $j.Add('        "libelle": ' + (ConvertTo-TexteJson $f.Libelle) + ',')
        $j.Add('        "prefixe_journal": ' + (ConvertTo-TexteJson $f.Prefixe) + ',')
        $j.Add('        "dossier_de_travail": ' + (ConvertTo-TexteJson $f.Travail) + ',')
        $j.Add('        "variables": [')
        foreach ($x in @(Get-JsonPaires $f.Variables '          ')) { $j.Add($x) }
        $j.Add('        ],')
        $j.Add('        "arguments": ' + (Get-JsonListe $f.Arguments))
        $j.Add('      }' + $(if ($i -lt $Choix.Count - 1) { ',' } else { '' }))
    }
    $j.Add('    ]')
    $j.Add('  },')
    $j.Add('  "jouer-fpl-leger": {')
    $j.Add('    "paquet": ' + (ConvertTo-TexteJson $FicheFpl.Paquet) + ',')
    $j.Add('    "exe": ' + (ConvertTo-TexteJson $FicheFpl.Exe) + ',')
    $j.Add('    "variables": [')
    foreach ($x in @(Get-JsonPaires $FicheFpl.Variables '      ')) { $j.Add($x) }
    $j.Add('    ],')
    $j.Add('    "arguments": ' + (Get-JsonListe $FicheFpl.Arguments))
    $j.Add('  }')
    $j.Add('}')
    $texte = ($j -join "`n") + "`n"
    # Refus de tout reste de ce PC : racines réelles, profil, nom d'utilisateur, nom de machine
    $brut = $texte.Replace('\\', '\')
    $restes = @()
    foreach ($l in $script:Liens) { if ($brut.IndexOf($l.Reel, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $restes += 'racine réelle' } }
    if ($env:USERPROFILE -and $brut.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $restes += 'dossier du profil Windows' }
    foreach ($m in @($env:USERNAME, $env:COMPUTERNAME) | Where-Object { $_ }) {
        if ([regex]::IsMatch($brut, '(?<![\w])' + [regex]::Escape($m) + '(?![\w])', 'IgnoreCase')) { $restes += 'nom d''utilisateur ou de machine' }
    }
    if ($restes.Count) { throw "écriture refusée, le texte contient encore : $(@($restes | Select-Object -Unique) -join ', ')" }
    ConvertFrom-Json $texte | Out-Null
    [IO.File]::WriteAllText($Chemin, $texte, (New-Object System.Text.UTF8Encoding $false))
}

# ---------------------------------------------------------------------------------------------------------
# Programme
Write-Host 'Contrôle des profils de JLVI'
Write-Host "  profils : $Dossier"
Write-Host "  référence G7, H2, H4, H6 : $ScriptG7 (analysé, jamais exécuté)"
Write-Host "  référence $NomFpl : $ScriptFpl (analysé, jamais exécuté)"
Write-Host "  référence figée : $ReferenceFigee"

# Référence figée du dépôt (contrôle 3b, partout ; absente ou illisible : échec)
$fige = $null
try { $fige = Read-ReferenceFigee $ReferenceFigee }
catch { Write-Host ''; Write-Host 'référence figée'; Add-Echec 'référence figée' $_.Exception.Message }

# Scripts de ce PC (contrôles 3a et 3c). Absents de leur emplacement par défaut : comparaisons sautées (annoncées) ;
# donnés par paramètre ou variable d'environnement mais absents : échec.
$g7 = $null
$sautG7 = ''
if (-not $g7Donne -and -not (Test-Path -LiteralPath $ScriptG7 -PathType Leaf)) { $sautG7 = $ScriptG7 }
else {
    try {
        $astG7 = Get-AstFichier $ScriptG7
        $defG7 = Get-ParamDefauts $astG7
        $pParam = @($astG7.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq 'Paquet' })[0]
        $choix = @($pParam.Attributes | Where-Object { $_ -is [AttributeAst] -and $_.TypeName.Name -eq 'ValidateSet' } |
            ForEach-Object { $_.PositionalArguments } | ForEach-Object { Resolve-ValeurAst $_ @{} })
        $g7 = @{ Ast = $astG7; Defauts = $defG7; Choix = $choix; Fiches = (Get-Fiches (Get-Affectation $astG7 'profiles').Right) }
        # Les vraies sauvegardes : celles données ici, plus le -RealData par défaut de jouer-g7-keep.ps1
        if ($defG7.Valeurs.ContainsKey('RealData') -and $VraiesSauvegardes -notcontains $defG7.Valeurs['RealData']) { $VraiesSauvegardes += $defG7.Valeurs['RealData'] }
    }
    catch { Write-Host ''; Write-Host 'jouer-g7-keep.ps1'; Add-Echec 'jouer-g7-keep.ps1' $_.Exception.Message }
}
$astFpl = $null
$erreurFpl = ''
$sautFpl = ''
if (-not $fplDonne -and -not (Test-Path -LiteralPath $ScriptFpl -PathType Leaf)) { $sautFpl = $ScriptFpl }
else {
    try { $astFpl = Get-AstFichier $ScriptFpl }
    catch { $erreurFpl = $_.Exception.Message }  # signalé par la comparaison 3a de FPL-leger
}

# Lecture des profils, avant les contrôles : les correspondances en dépendent
$parNom = New-Object 'System.Collections.Hashtable' ([StringComparer]::OrdinalIgnoreCase)
$lus = 0
if (-not (Test-Path -LiteralPath $Dossier -PathType Container)) { Add-Echec $Dossier 'dossier des profils introuvable' ; $fichiers = @() }
else { $fichiers = @(Get-ChildItem -LiteralPath $Dossier -Filter '*.json' -File | Sort-Object Name) }
$lectures = @(foreach ($f in $fichiers) {
        $p = $null; $erreur = ''; $brut = ''
        try { $brut = Get-Content -LiteralPath $f.FullName -Raw -Encoding UTF8; $p = $brut | ConvertFrom-Json }
        catch { $erreur = $_.Exception.Message }
        [pscustomobject]@{ Fichier = $f; Profil = $p; Erreur = $erreur; Brut = $brut }
    })

# Correspondances : données par -Correspondances, sinon déduites des scripts de référence
foreach ($c in $Correspondances) {
    $k = $c.IndexOf('=')
    $ex = if ($k -gt 0) { $c.Substring(0, $k) } else { '' }
    $re = if ($k -gt 0) { $c.Substring($k + 1) } else { '' }
    if (-not (Test-CheminAbsolu $ex) -or -not (Test-CheminAbsolu $re)) {
        Add-Echec '-Correspondances' "« $c » : forme exemple=réel attendue, deux chemins absolus"; continue
    }
    Add-Lien ([pscustomobject]@{ Exemple = (ConvertTo-CheminNormal $ex); Reel = (ConvertTo-CheminNormal $re) }) 'paramètre'
}
if ($Correspondances.Count -eq 0) {
    $profilsLus = @($lectures | Where-Object { (Test-Objet $_.Profil) -and (Test-Champ $_.Profil 'nom') -and ($_.Profil.nom -is [string]) } | ForEach-Object { $_.Profil })
    if ($g7 -and $g7.Defauts.Valeurs.ContainsKey('RealData')) {
        foreach ($cle in $g7.Choix) {
            foreach ($q in @($profilsLus | Where-Object { $_.nom -ieq $cle -and (Test-Champ $_ 'source_des_sauvegardes') })) {
                Add-Lien (Get-Correspondance ([string]$q.source_des_sauvegardes) ([string]$g7.Defauts.Valeurs['RealData'])) 'jouer-g7-keep.ps1, -RealData'
            }
        }
    }
    if ($astFpl) {
        try {
            $defFpl = Get-ParamDefauts $astFpl
            if ($defFpl.Valeurs.ContainsKey('Pack')) {
                foreach ($q in @($profilsLus | Where-Object { $_.nom -ieq $NomFpl -and (Test-Champ $_ 'paquet') -and (Test-Objet $_.paquet) -and (Test-Champ $_.paquet 'dossier') })) {
                    Add-Lien (Get-Correspondance ([string]$q.paquet.dossier) ([string]$defFpl.Valeurs['Pack'])) 'jouer-fpl-leger.ps1, -Pack'
                }
            }
        }
        catch { }  # script illisible : la comparaison 3a de FPL-leger le signale
    }
}
foreach ($l in $lectures) { Convert-ProfilVersReel $l.Profil }
if ($script:Liens.Count -eq 0) { Write-Host '  correspondances (exemple -> ce PC) : aucune, chemins des exemples contrôlés tels quels' }
else {
    Write-Host '  correspondances (exemple -> ce PC) :'
    foreach ($l in $script:Liens) { Write-Host "    $($l.Exemple) -> $($l.Reel) ($($l.Origine))" }
}

# Dossiers interdits communs : ceux de ce PC, plus le dossier du jeu et les vraies sauvegardes de la référence figée,
# ramenés aux racines en vigueur (sur ce PC, ce sont les mêmes ; sur un clone sans les scripts, ceux des exemples)
$jeuxCommuns = @($DossierJeu)
if ($fige) {
    $j = Convert-VersReel $fige.DossierJeu
    if (@($jeuxCommuns | Where-Object { (ConvertTo-CheminNormal $_) -ieq (ConvertTo-CheminNormal $j) }).Count -eq 0) { $jeuxCommuns += $j }
    $v = Convert-VersReel $fige.VraiesSauvegardes
    if (@($VraiesSauvegardes | Where-Object { (ConvertTo-CheminNormal $_) -ieq (ConvertTo-CheminNormal $v) }).Count -eq 0) { $VraiesSauvegardes += $v }
}
Write-Host "  dossiers interdits communs : $(@($jeuxCommuns) + @($VraiesSauvegardes) -join ' ; ')"
$interditsCommuns = @($jeuxCommuns | ForEach-Object { New-Interdit $_ 'dossier du jeu' }) + @($VraiesSauvegardes | ForEach-Object { New-Interdit $_ 'vraies sauvegardes' })

# 1 et 2 : chaque fichier
foreach ($l in $lectures) {
    $f = $l.Fichier
    Write-Host ''
    Write-Host $f.Name
    $avant = $script:echecs.Count
    $octets = [IO.File]::ReadAllBytes($f.FullName)
    Assert-Regle (-not ($octets.Length -ge 3 -and $octets[0] -eq 0xEF -and $octets[1] -eq 0xBB -and $octets[2] -eq 0xBF)) $f.Name 'le fichier commence par un BOM : l''enregistrer en UTF-8 sans BOM'
    if ($l.Erreur) { Add-Echec $f.Name "ConvertFrom-Json échoue : $($l.Erreur)"; continue }
    $p = $l.Profil
    $script:nbControles++
    $lus++
    Test-Profil $p $f.Name $f.BaseName $interditsCommuns
    if ((Test-Objet $p) -and (Test-Champ $p 'nom') -and ($p.nom -is [string])) {
        if ($parNom.ContainsKey($p.nom)) { Add-Echec $f.Name "nom « $($p.nom) » déjà pris par $($parNom[$p.nom].Fichier)" }
        else { $parNom[$p.nom] = @{ Profil = $p; Fichier = $f.Name; Valide = ($script:echecs.Count -eq $avant) } }
    }
    if ($script:echecs.Count -eq $avant) { Write-Host '  OK' }
}
# Les mêmes profils, relus tels qu'écrits (racines des exemples), pour la comparaison à la référence figée
$exemples = New-Object 'System.Collections.Hashtable' ([StringComparer]::OrdinalIgnoreCase)
foreach ($l in $lectures) {
    if ($l.Erreur -or -not $l.Brut) { continue }
    $e = $l.Brut | ConvertFrom-Json
    if ((Test-Objet $e) -and (Test-Champ $e 'nom') -and ($e.nom -is [string]) -and -not $exemples.ContainsKey($e.nom)) { $exemples[$e.nom] = $e }
}

# Ensemble des profils
Write-Host ''
Write-Host 'Ensemble des profils'
$avant = $script:echecs.Count
foreach ($a in $Attendus) { Assert-Regle (Test-Path -LiteralPath (Join-Path $Dossier "$a.json") -PathType Leaf) 'ensemble' "profil attendu absent : $a.json" }
$tous = @($parNom.Values | Where-Object { (Test-Champ $_.Profil 'donnees') -and (Test-CheminAbsolu $_.Profil.donnees) })
for ($i = 0; $i -lt $tous.Count; $i++) {
    for ($j = $i + 1; $j -lt $tous.Count; $j++) {
        $x = $tous[$i]; $y = $tous[$j]
        $r = Get-Relation (Resolve-CheminReel $x.Profil.donnees) (Resolve-CheminReel $y.Profil.donnees)
        if (-not $r) { $r = Get-Relation $x.Profil.donnees $y.Profil.donnees }
        Assert-Regle (-not $r) 'ensemble' "$($x.Fichier) et $($y.Fichier) partagent leurs sauvegardes ($($x.Profil.donnees), $($y.Profil.donnees)) : chaque profil a sa propre copie (S1)"
    }
}
if ($script:echecs.Count -eq $avant) { Write-Host "  OK ($($parNom.Count) noms distincts, copies des sauvegardes séparées)" }

# Profil d'exemple à comparer : rend $null (échec noté) s'il manque ou s'il est invalide
function Get-ProfilCompare([string]$Ou, [string]$Cle, [hashtable]$Source, [string]$Qui) {
    if (-not $parNom.ContainsKey($Cle) -or -not $Source.ContainsKey($Cle)) { Add-Echec $Ou "aucun profil « $Cle », que $Qui attend"; return $null }
    if (-not $parNom[$Cle].Valide) { Add-Echec $Ou "$($parNom[$Cle].Fichier) est invalide : comparaison impossible"; return $null }
    return $Source[$Cle]
}
$profilsReels = @{}
foreach ($k in $parNom.Keys) { $profilsReels[$k] = $parNom[$k].Profil }
# 3c : la référence figée doit être exactement ce que donne le script, racines réelles remplacées par celles des exemples
function Compare-Fidelite([string]$Ou, [string[]]$Script, [string[]]$Fige) {
    $script:nbControles++
    $diff = @(Compare-Object -ReferenceObject $Fige -DifferenceObject $Script -CaseSensitive)
    if ($diff.Count -eq 0) { Write-Host "  OK  la référence figée est exactement ce que donne $Ou ($($Script.Count) valeurs, racines des exemples)"; return }
    foreach ($d in ($diff | Sort-Object { $_.InputObject })) {
        $cote = if ($d.SideIndicator -eq '<=') { 'figée' } else { 'script' }
        Add-Echec $Ou "référence figée différente du script ($cote) : $($d.InputObject)"
    }
    Write-Host '  note   si le changement du script est voulu : outils\tester-profils.ps1 -EcrireReference tests\donnees\profils\scripts-de-reference.json, puis relire la différence avant de l''enregistrer'
}

# 3a : G7, H2, H4, H6 contre jouer-g7-keep.ps1 de ce PC
$fichesScriptG7 = @{}
$erreursScriptG7 = @{}
if ($g7) { foreach ($cle in $g7.Choix) { try { $fichesScriptG7[$cle] = Get-FicheScriptG7 $g7 $cle } catch { $erreursScriptG7[$cle] = $_.Exception.Message } } }
Write-Host ''
Write-Host 'Comparaison avec jouer-g7-keep.ps1 (script de ce PC)'
if ($sautG7) { Write-Saut 'comparaison avec jouer-g7-keep.ps1 (contrôles 3a et 3c)' $sautG7 }
elseif (-not $g7) { Add-Echec 'jouer-g7-keep.ps1' 'script non analysé : comparaison impossible' }
else {
    foreach ($cle in $g7.Choix) {
        $ou = "$cle (jouer-g7-keep.ps1)"
        $avant = $script:echecs.Count
        $p = Get-ProfilCompare $ou $cle $profilsReels 'le script (-Paquet)'
        if ($null -eq $p) { continue }
        if ($erreursScriptG7.ContainsKey($cle)) { Add-Echec $ou $erreursScriptG7[$cle]; continue }
        $r = $fichesScriptG7[$cle]
        try { Compare-ProfilG7 $ou $p $r 'le script' } catch { Add-Echec $ou $_.Exception.Message }
        if ($script:echecs.Count -eq $avant) { Write-Host "  OK  $cle : $(@($r.Variables).Count) variables et $(@($r.Arguments).Count) arguments identiques au script, ainsi que paquet, exe, empreinte, sauvegardes, seuil, journal et dossier de travail" }
    }
}

# 3b : G7, H2, H4, H6 contre la référence figée (partout, profils tels qu'écrits)
Write-Host ''
Write-Host 'Comparaison avec la référence figée de jouer-g7-keep.ps1'
if ($fige) {
    foreach ($cle in $fige.Choix) {
        $ou = "$cle (référence figée)"
        $avant = $script:echecs.Count
        $p = Get-ProfilCompare $ou $cle $exemples 'la référence figée'
        if ($null -eq $p) { continue }
        $r = $fige.G7[$cle]
        try { Compare-ProfilG7 $ou $p $r 'la référence figée' } catch { Add-Echec $ou $_.Exception.Message }
        if ($script:echecs.Count -eq $avant) { Write-Host "  OK  $cle : $(@($r.Variables).Count) variables et $(@($r.Arguments).Count) arguments identiques à la référence figée, ainsi que paquet, exe, empreinte, sauvegardes, seuil, journal et dossier de travail" }
    }
}
else { Add-Echec 'référence figée' 'illisible : comparaison impossible' }

# 3c : fidélité de la référence figée à jouer-g7-keep.ps1
Write-Host ''
Write-Host 'Fidélité de la référence figée à jouer-g7-keep.ps1'
if ($sautG7) { Write-Host '  (sautée avec la comparaison au script, voir plus haut)' }
elseif ($g7 -and $fige) {
    $lS = New-Object 'System.Collections.Generic.List[string]'; $lF = New-Object 'System.Collections.Generic.List[string]'
    $lS.Add("choix = $($g7.Choix -join '|')"); $lF.Add("choix = $($fige.Choix -join '|')")
    foreach ($cle in $g7.Choix) { if ($fichesScriptG7.ContainsKey($cle)) { foreach ($x in @(ConvertTo-LignesFiche (Convert-FicheVersExemple $fichesScriptG7[$cle]) $cle)) { $lS.Add($x) } } }
    foreach ($cle in $fige.Choix) { if ($fige.G7.ContainsKey($cle)) { foreach ($x in @(ConvertTo-LignesFiche $fige.G7[$cle] $cle)) { $lF.Add($x) } } }
    Compare-Fidelite 'jouer-g7-keep.ps1' $lS.ToArray() $lF.ToArray()
}
else { Write-Host '  impossible : script ou référence figée illisible (échec noté plus haut)' }

# 3a : FPL-leger contre jouer-fpl-leger.ps1 de ce PC (données et cache volontairement déplacés)
Write-Host ''
Write-Host 'Comparaison avec jouer-fpl-leger.ps1 (script de ce PC)'
$ficheScriptFpl = $null
$ou = "$NomFpl (jouer-fpl-leger.ps1)"
if ($sautFpl) { Write-Saut 'comparaison avec jouer-fpl-leger.ps1 (contrôles 3a et 3c)' $sautFpl }
else {
    $avant = $script:echecs.Count
    try {
        if ($erreurFpl) { throw $erreurFpl }
        $ficheScriptFpl = Get-FicheScriptFpl $astFpl
        $p = Get-ProfilCompare $ou $NomFpl $profilsReels 'le script'
        if ($null -ne $p) { Compare-ProfilFpl $ou $p $ficheScriptFpl 'le script' }
    }
    catch { Add-Echec $ou $_.Exception.Message }
    if ($script:echecs.Count -eq $avant) { Write-Host "  OK  $NomFpl : $(@($ficheScriptFpl.Variables).Count) variables et $(@($ficheScriptFpl.Arguments).Count) arguments du script ; LARP_DATA_DIR et LARP_CACHE_DIR mènent à des copies" }
}

# 3b : FPL-leger contre la référence figée
Write-Host ''
Write-Host 'Comparaison avec la référence figée de jouer-fpl-leger.ps1'
if ($fige) {
    $ou = "$NomFpl (référence figée)"
    $avant = $script:echecs.Count
    $p = Get-ProfilCompare $ou $NomFpl $exemples 'la référence figée'
    if ($null -ne $p) {
        try { Compare-ProfilFpl $ou $p $fige.Fpl 'la référence figée' } catch { Add-Echec $ou $_.Exception.Message }
        if ($script:echecs.Count -eq $avant) { Write-Host "  OK  $NomFpl : $(@($fige.Fpl.Variables).Count) variables et $(@($fige.Fpl.Arguments).Count) arguments de la référence figée ; LARP_DATA_DIR et LARP_CACHE_DIR mènent à des copies" }
    }
}
else { Add-Echec 'référence figée' 'illisible : comparaison impossible' }

# 3c : fidélité de la référence figée à jouer-fpl-leger.ps1 (et dossier du jeu, relié par son -Pack)
Write-Host ''
Write-Host 'Fidélité de la référence figée à jouer-fpl-leger.ps1'
if ($sautFpl) { Write-Host '  (sautée avec la comparaison au script, voir plus haut)' }
elseif ($ficheScriptFpl -and $fige) {
    $lS = @("dossier_du_jeu = $(Convert-TexteVersExemple $DossierJeu)") + @(ConvertTo-LignesFiche (Convert-FicheVersExemple $ficheScriptFpl) 'FPL')
    $lF = @("dossier_du_jeu = $($fige.DossierJeu)") + @(ConvertTo-LignesFiche $fige.Fpl 'FPL')
    Compare-Fidelite 'jouer-fpl-leger.ps1' $lS $lF
}
else { Write-Host '  impossible : script ou référence figée illisible (échec noté plus haut)' }

# Écriture de la référence figée, sur demande seulement
if ($EcrireReference) {
    Write-Host ''
    Write-Host "Écriture de la référence figée : $EcrireReference"
    try {
        if (-not $g7 -or $erreursScriptG7.Count -or -not $ficheScriptFpl) { throw 'les deux scripts de référence doivent être lus sans erreur' }
        $fichesEx = @{}
        foreach ($cle in $g7.Choix) { $fichesEx[$cle] = Convert-FicheVersExemple $fichesScriptG7[$cle] }
        Write-ReferenceFigee $EcrireReference ([string[]]$g7.Choix) $fichesEx (Convert-FicheVersExemple $ficheScriptFpl) (Convert-TexteVersExemple $DossierJeu)
        Write-Host '  écrite : relire la différence avant de l''enregistrer'
    }
    catch { Add-Echec '-EcrireReference' $_.Exception.Message }
}

# Bilan
Write-Host ''
$nbSautes = $script:Sautes.Count
$texteSautes = if ($nbSautes) { " ; $nbSautes comparaison(s) sautée(s), référence absente" } else { '' }
if ($script:echecs.Count -eq 0) {
    Write-Host "Bilan : $lus profils lus, $($script:nbControles) contrôles, aucun échec$texteSautes."
    if ($nbSautes) { Write-Host "RÉSULTAT : réussi, $nbSautes comparaison(s) sautée(s) (référence absente)." } else { Write-Host 'RÉSULTAT : réussi.' }
    exit 0
}
Write-Host "Bilan : $lus profils lus, $($script:nbControles) contrôles, $($script:echecs.Count) échec(s)$texteSautes :"
foreach ($e in $script:echecs) { Write-Host "  - $e" }
Write-Host 'RÉSULTAT : ÉCHEC.'
exit 1
