#requires -Version 5.1
# comparer-essai.ps1 - compares the dry run of jlvi-launcher.exe (essai --profil X) with the dry run of an existing
# PowerShell shortcut (-DryRun), variable by variable and argument by argument (11/12, real profiles task).
#
# Each side comes either from an output already captured (-SortieEssai, -SortieRaccourci: UTF-8 text files), or from
# a run made by this tool:
#   - the launcher (-Lanceur, -Config, -Profil) is run ONLY with the essai command:
#     jlvi-launcher.exe --config <Config> essai --profil <Profil> (a dry run neither launches nor writes anything);
#   - the shortcut (-Raccourci, a .ps1) is run ONLY with -DryRun, placed first. -ParametresRaccourci gives its other
#     parameters as 'Name=Value' (or 'Name' for a switch), separated by ';'. A parameter that could cancel -DryRun (a
#     name that starts like DryRun, a name with a colon, a value that starts with a dash or a dollar sign) is refused
#     before anything is run.
# No path is hard-coded: everything comes from the parameters.
#
# Read from the dry run (the launcher's texts, in French): the « NOM=valeur » lines under « Variables qui seraient
# posées », marked « (ajout de JLVI) » or not, the « Ligne de commande », the « Dossier de travail » and the [Refus]
# verdicts. Read from the shortcut: each indented « LARP_…=valeur » line (or VICTORY_…, MINIVI_…), and the first line
# whose first word is an .exe (« larp.exe run … », « larp.exe (jlvi.exe) run … », « commande : "…\x.exe" run … »).
# Command lines are split the way Windows reads them back (quotes, backslashes).
#
# Compared:
#   - each variable of the shortcut: present in the dry run, same value to the character; another value is allowed
#     only for a variable of -EcartsVoulus (intended difference, listed separately);
#   - each variable of the dry run missing from the shortcut: allowed only if the dry run marks it « ajout de JLVI »
#     and 'NAME=value' is in -AjoutsPermis (default LARP_NO_MODS=1 and LARP_ULTRAWIDE=0, see FORMAT.md);
#   - the order of the common variables;
#   - the executable (full path if the shortcut gives it, otherwise the file name; case ignored), then each argument;
#   - the working folder, if -DossierDeTravail is given (shortcuts do not print it).
#
# Exit codes: 0 identical (up to the intended differences) and the launcher's guards allow the launch; 3 identical,
# but the guards refuse today (reason printed); 1 at least one difference; 2 error (unreadable output, refused
# parameter, shortcut or dry run failed).
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\comparer-essai.ps1 -Lanceur <jlvi-launcher.exe>
#       -Config <folder or jlvi.json> -Profil G7 -Raccourci <jouer-g7-keep.ps1> -ParametresRaccourci 'Paquet=G7'
#       [-DossierDeTravail <folder>] [-EcartsVoulus 'LARP_DATA_DIR,LARP_CACHE_DIR']
#   Test: outils\tester-comparer-essai.ps1 (invented outputs, fake shortcut and fake launcher in %TEMP%).
param(
    [string]$Lanceur = '',
    [string]$Config = '',
    [string]$Profil = '',
    [string]$SortieEssai = '',
    [string]$Raccourci = '',
    [string[]]$ParametresRaccourci = @(),
    [string]$SortieRaccourci = '',
    [string[]]$AjoutsPermis = @('LARP_NO_MODS=1', 'LARP_ULTRAWIDE=0'),
    [string[]]$EcartsVoulus = @(),
    [string]$DossierDeTravail = ''
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

function Arreter([string]$message) { Write-Host "ERREUR : $message"; exit 2 }

# Liste donnée en une seule chaîne (powershell -File ne fait pas de tableau) : éléments séparés par $separateurs.
function Eclater([string[]]$liste, [string]$separateurs) {
    $sortie = New-Object System.Collections.Generic.List[string]
    foreach ($element in $liste) {
        foreach ($morceau in ($element -split $separateurs)) { if ($morceau.Trim()) { $sortie.Add($morceau.Trim()) } }
    }
    return , $sortie.ToArray()
}

# Citation d'un argument selon les règles de CommandLineToArgvW.
function Citer([string]$argument) {
    if ($argument.Length -gt 0 -and $argument -notmatch '[\s"]') { return $argument }
    $texte = New-Object System.Text.StringBuilder
    [void]$texte.Append('"')
    $barres = 0
    foreach ($c in $argument.ToCharArray()) {
        if ($c -eq '\') { $barres++; [void]$texte.Append('\') }
        elseif ($c -eq '"') { [void]$texte.Append('\' * ($barres + 1)); [void]$texte.Append('"'); $barres = 0 }
        else { $barres = 0; [void]$texte.Append($c) }
    }
    [void]$texte.Append('\' * $barres)
    [void]$texte.Append('"')
    return $texte.ToString()
}

# Découpe une ligne de commande comme Windows la relit (CommandLineToArgvW).
function Decouper([string]$ligne) {
    $morceaux = New-Object System.Collections.Generic.List[string]
    $courant = New-Object System.Text.StringBuilder
    $dedans = $false; $commence = $false; $barres = 0
    foreach ($c in $ligne.ToCharArray()) {
        if ($c -eq '\') { $barres++; continue }
        if ($c -eq '"') {
            [void]$courant.Append('\' * [math]::Floor($barres / 2))
            if ($barres % 2 -eq 1) { [void]$courant.Append('"') } else { $dedans = -not $dedans }
            $barres = 0; $commence = $true; continue
        }
        if ($barres) { [void]$courant.Append('\' * $barres); $barres = 0 }
        if (($c -eq ' ' -or $c -eq "`t") -and -not $dedans) {
            if ($commence) { $morceaux.Add($courant.ToString()); [void]$courant.Clear(); $commence = $false }
            continue
        }
        [void]$courant.Append($c); $commence = $true
    }
    if ($barres) { [void]$courant.Append('\' * $barres); $commence = $true }
    if ($commence) { $morceaux.Add($courant.ToString()) }
    return , $morceaux.ToArray()
}

# Lance un programme, entrée fermée, sorties redirigées et décodées avec l'encodage donné.
function Lancer([string]$exe, [string[]]$arguments, [System.Text.Encoding]$encodage) {
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $exe
    $info.Arguments = (($arguments | ForEach-Object { Citer $_ }) -join ' ')
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = $encodage
    $info.StandardErrorEncoding = $encodage
    $processus = [System.Diagnostics.Process]::Start($info)
    $processus.StandardInput.Close()
    $erreur = $processus.StandardError.ReadToEndAsync()
    $sortie = $processus.StandardOutput.ReadToEnd()
    $processus.WaitForExit()
    return @{ Code = $processus.ExitCode; Sortie = $sortie; Erreur = $erreur.Result }
}

function Lignes([string]$texte) { return , ($texte.TrimStart([char]0xFEFF) -split "`r?`n") }

function LireSortie([string]$chemin, [string]$quoi) {
    if (-not (Test-Path -LiteralPath $chemin -PathType Leaf)) { Arreter "$quoi introuvable : $chemin" }
    return [IO.File]::ReadAllText($chemin, (New-Object System.Text.UTF8Encoding($false)))
}

# --- 1. Les deux sorties : tout est validé avant le premier lancement -----------------------------------------------
if (-not $SortieEssai) {
    if (-not $Lanceur -or -not $Config -or -not $Profil) { Arreter 'donner -SortieEssai, ou -Lanceur, -Config et -Profil' }
    if (-not (Test-Path -LiteralPath $Lanceur -PathType Leaf)) { Arreter "lanceur introuvable : $Lanceur" }
}
if (-not $SortieRaccourci) {
    if (-not $Raccourci) { Arreter 'donner -SortieRaccourci ou -Raccourci' }
    if ($Raccourci -notmatch '\.ps1$') { Arreter "le raccourci doit être un script .ps1 : $Raccourci" }
    if (-not (Test-Path -LiteralPath $Raccourci -PathType Leaf)) { Arreter "raccourci introuvable : $Raccourci" }
    $argumentsRaccourci = New-Object System.Collections.Generic.List[string]
    foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $Raccourci, '-DryRun')) { $argumentsRaccourci.Add($a) }
    foreach ($p in (Eclater $ParametresRaccourci ';')) {
        $nom, $valeur = $p -split '=', 2
        if ($nom -notmatch '^[A-Za-z][A-Za-z0-9_]*$') { Arreter "paramètre du raccourci refusé : '$p' (attendu Nom=Valeur)" }
        if ('DryRun'.StartsWith($nom, [StringComparison]::OrdinalIgnoreCase)) { Arreter "paramètre du raccourci refusé : -$nom pourrait annuler -DryRun" }
        # Une valeur qui commence par un tiret serait lue comme un paramètre (par exemple -DryRun:$false).
        if ($null -ne $valeur -and $valeur -match '^\s*[-$]') { Arreter "valeur refusée pour -${nom} : '$valeur'" }
        $argumentsRaccourci.Add("-$nom")
        if ($null -ne $valeur) { $argumentsRaccourci.Add($valeur) }
    }
}

$codeEssai = $null
if ($SortieEssai) { $texteEssai = LireSortie $SortieEssai 'sortie de l''essai' }
else {
    $r = Lancer $Lanceur @('--config', $Config, 'essai', '--profil', $Profil) (New-Object System.Text.UTF8Encoding($false))
    $codeEssai = $r.Code
    $texteEssai = $r.Sortie
    if ($codeEssai -ne 0 -and $codeEssai -ne 3) { Arreter "l'essai du lanceur est sorti en $codeEssai : $(($r.Sortie + $r.Erreur).Trim())" }
}
if ($SortieRaccourci) { $texteRaccourci = LireSortie $SortieRaccourci 'sortie du raccourci' }
else {
    # Le PowerShell enfant écrit dans la page de code OEM de sa console.
    $oem = [System.Text.Encoding]::GetEncoding([Globalization.CultureInfo]::CurrentCulture.TextInfo.OEMCodePage)
    $r = Lancer (Join-Path $PSHOME 'powershell.exe') $argumentsRaccourci.ToArray() $oem
    if ($r.Code -ne 0) { Arreter "l'essai à blanc du raccourci est sorti en $($r.Code) : $(($r.Sortie + $r.Erreur).Trim())" }
    $texteRaccourci = $r.Sortie
}

# --- 2. Lecture de l'essai -----------------------------------------------------------------------------------------
$varsEssai = New-Object System.Collections.Generic.List[object]
$ligneEssai = $null; $travailEssai = $null; $profilEssai = $null
$refus = New-Object System.Collections.Generic.List[string]
$dansVariables = $false; $sectionVue = $false
foreach ($ligne in (Lignes $texteEssai)) {
    if ($ligne -match '^Variables qui seraient posées\s*:') { $dansVariables = $true; $sectionVue = $true; continue }
    if ($dansVariables) {
        if ($ligne -cmatch '^\s+([A-Za-z_][A-Za-z0-9_]*)=(.*)$') {
            $nom = $Matches[1]; $valeur = $Matches[2]; $ajout = $false
            if ($valeur -cmatch '^(.*) \(ajout de JLVI\)$') { $valeur = $Matches[1]; $ajout = $true }
            $varsEssai.Add([pscustomobject]@{ Nom = $nom; Valeur = $valeur; Ajout = $ajout })
            continue
        }
        $dansVariables = $false
    }
    if ($ligne -match '^Ligne de commande\s*:\s*(.+)$') { $ligneEssai = $Matches[1] }
    elseif ($ligne -match '^Dossier de travail\s*:\s*(.+)$') { $travailEssai = $Matches[1].Trim() }
    elseif ($ligne -match '^Profil\s*:\s*(.+)$' -and -not $profilEssai) { $profilEssai = $Matches[1].Trim() }
    elseif ($ligne -match '^\s+\[Refus\]\s*(.+)$') { $refus.Add($Matches[1].Trim()) }
}
if (-not $sectionVue -or $varsEssai.Count -eq 0) { Arreter 'sortie de l''essai illisible : aucune variable sous « Variables qui seraient posées »' }
if (-not $ligneEssai) { Arreter 'sortie de l''essai illisible : pas de « Ligne de commande »' }
# Sortie capturée : le code de l'essai se déduit de ses verdicts.
if ($null -eq $codeEssai) { $codeEssai = if ($refus.Count) { 3 } else { 0 } }

# --- 3. Lecture du raccourci ---------------------------------------------------------------------------------------
$varsRaccourci = New-Object System.Collections.Generic.List[object]
$motsRaccourci = $null
foreach ($ligne in (Lignes $texteRaccourci)) {
    if ($ligne -cmatch '^\s+((?:LARP|VICTORY|MINIVI)_[A-Z0-9_]+)=(.*)$') {
        $varsRaccourci.Add([pscustomobject]@{ Nom = $Matches[1]; Valeur = $Matches[2] })
        continue
    }
    if ($null -eq $motsRaccourci) {
        $mots = Decouper ($ligne.Trim() -replace '^commande\s*:\s*', '')
        if ($mots.Count -gt 0 -and $mots[0] -match '\.exe$') {
            $liste = New-Object System.Collections.Generic.List[string]
            $liste.AddRange([string[]]$mots)
            # « larp.exe (jlvi.exe) run … » : la parenthèse est une note, pas un argument.
            if ($liste.Count -gt 1 -and $liste[1] -match '^\(.*\)$') { $liste.RemoveAt(1) }
            $motsRaccourci = $liste.ToArray()
        }
    }
}
if ($varsRaccourci.Count -eq 0) { Arreter 'sortie du raccourci illisible : aucune ligne « LARP_…=valeur » en retrait' }
if ($null -eq $motsRaccourci) { Arreter 'sortie du raccourci illisible : pas de ligne de commande (premier mot en .exe)' }
$motsEssai = Decouper $ligneEssai

# --- 4. Comparaison ------------------------------------------------------------------------------------------------
$ajoutsPermis = Eclater $AjoutsPermis ','
$ecartsVoulus = Eclater $EcartsVoulus ','
$differences = New-Object System.Collections.Generic.List[string]
$ecarts = New-Object System.Collections.Generic.List[string]
$rapport = New-Object System.Collections.Generic.List[string]

$titre = if ($profilEssai) { $profilEssai } else { $Profil }
$rapport.Add("Comparaison de l'essai de jlvi-launcher.exe (profil $titre) avec l'essai à blanc du raccourci")
$rapport.Add('Variables :')
$nomsRaccourci = @{}
foreach ($v in $varsRaccourci) {
    if ($nomsRaccourci.ContainsKey($v.Nom)) { $differences.Add("$($v.Nom) : affichée deux fois par le raccourci"); continue }
    $nomsRaccourci[$v.Nom] = $true
    $e = @($varsEssai | Where-Object { $_.Nom -ceq $v.Nom })
    if ($e.Count -eq 0) {
        $differences.Add("$($v.Nom) : absente de l'essai (raccourci : $($v.Valeur))")
        $rapport.Add("  DIFFÉRENT      $($v.Nom) : absente de l'essai (raccourci : $($v.Valeur))")
    } elseif ($e[0].Valeur -ceq $v.Valeur) {
        $par = if ($e[0].Ajout) { ' (posée par JLVI)' } else { '' }
        $rapport.Add("  identique      $($v.Nom)=$($v.Valeur)$par")
    } elseif ($ecartsVoulus -ccontains $v.Nom) {
        $ecarts.Add("$($v.Nom) : raccourci $($v.Valeur) ; essai $($e[0].Valeur)")
        $rapport.Add("  écart voulu    $($v.Nom) : raccourci $($v.Valeur) ; essai $($e[0].Valeur)")
    } else {
        $differences.Add("$($v.Nom) : raccourci $($v.Valeur) ; essai $($e[0].Valeur)")
        $rapport.Add("  DIFFÉRENT      $($v.Nom) : raccourci $($v.Valeur) ; essai $($e[0].Valeur)")
    }
}
$nomsEssai = @{}
foreach ($e in $varsEssai) {
    if ($nomsEssai.ContainsKey($e.Nom)) { $differences.Add("$($e.Nom) : affichée deux fois par l'essai"); continue }
    $nomsEssai[$e.Nom] = $true
    if ($nomsRaccourci.ContainsKey($e.Nom)) { continue }
    if ($e.Ajout -and ($ajoutsPermis -ccontains "$($e.Nom)=$($e.Valeur)")) {
        $ecarts.Add("$($e.Nom)=$($e.Valeur) ajoutée par JLVI")
        $rapport.Add("  ajout de JLVI  $($e.Nom)=$($e.Valeur) (permis)")
    } else {
        $quoi = if ($e.Ajout) { 'ajout de JLVI non permis' } else { 'absente du raccourci' }
        $differences.Add("$($e.Nom)=$($e.Valeur) : $quoi")
        $rapport.Add("  DIFFÉRENT      $($e.Nom)=$($e.Valeur) : $quoi")
    }
}
$ordreRaccourci = @($varsRaccourci | Where-Object { $nomsEssai.ContainsKey($_.Nom) } | ForEach-Object { $_.Nom } | Select-Object -Unique)
$ordreEssai = @($varsEssai | Where-Object { $nomsRaccourci.ContainsKey($_.Nom) } | ForEach-Object { $_.Nom } | Select-Object -Unique)
if (($ordreRaccourci -join ',') -ceq ($ordreEssai -join ',')) { $rapport.Add('Ordre des variables : identique') }
else {
    $differences.Add("ordre des variables : raccourci $($ordreRaccourci -join ', ') ; essai $($ordreEssai -join ', ')")
    $rapport.Add("Ordre des variables : DIFFÉRENT (essai : $($ordreEssai -join ', '))")
}

$exeRaccourci = $motsRaccourci[0]; $exeEssai = $motsEssai[0]
$memeExe = if ($exeRaccourci.Contains('\')) { $exeRaccourci -ieq $exeEssai } else { (Split-Path -Leaf $exeEssai) -ieq $exeRaccourci }
if ($memeExe) { $rapport.Add("Exe : identique ($exeEssai)") }
else {
    $differences.Add("exe : raccourci $exeRaccourci ; essai $exeEssai")
    $rapport.Add("Exe : DIFFÉRENT (raccourci $exeRaccourci ; essai $exeEssai)")
}
$rapport.Add('Arguments :')
$n = [math]::Max($motsRaccourci.Count, $motsEssai.Count)
for ($i = 1; $i -lt $n; $i++) {
    $a = if ($i -lt $motsRaccourci.Count) { $motsRaccourci[$i] } else { $null }
    $b = if ($i -lt $motsEssai.Count) { $motsEssai[$i] } else { $null }
    if ($null -ne $a -and $null -ne $b -and $a -ceq $b) { $rapport.Add("  identique  $i  $a"); continue }
    $da = if ($null -eq $a) { '(absent)' } else { $a }
    $db = if ($null -eq $b) { '(absent)' } else { $b }
    $differences.Add("argument ${i} : raccourci $da ; essai $db")
    $rapport.Add("  DIFFÉRENT  $i  raccourci $da ; essai $db")
}

if ($DossierDeTravail) {
    $attendu = $DossierDeTravail.TrimEnd('\')
    $vu = if ($travailEssai) { $travailEssai.TrimEnd('\') } else { '(absent)' }
    if ($attendu -ieq $vu) { $rapport.Add("Dossier de travail : identique ($vu)") }
    else {
        $differences.Add("dossier de travail : attendu $attendu ; essai $vu")
        $rapport.Add("Dossier de travail : DIFFÉRENT (attendu $attendu ; essai $vu)")
    }
} else { $rapport.Add("Dossier de travail : non comparé (essai : $travailEssai)") }

if ($codeEssai -eq 3) {
    $rapport.Add('Gardes : le lanceur refuserait de lancer aujourd''hui :')
    foreach ($raison in $refus) { $rapport.Add("  $raison") }
} else { $rapport.Add('Gardes : le lanceur permet le lancement') }

foreach ($ligne in $rapport) { Write-Host $ligne }
if ($differences.Count) {
    foreach ($d in $differences) { Write-Host "DIFFÉRENCE : $d" }
    Write-Host "RÉSULTAT : DIFFÉRENCES ($($differences.Count))"
    exit 1
}
$suffixe = if ($ecarts.Count) { ", aux écarts voulus près ($($ecarts.Count) : $($ecarts -join ' ; '))" } else { '' }
if ($codeEssai -eq 3) { Write-Host "RÉSULTAT : identique$suffixe ; mais les gardes refusent aujourd'hui"; exit 3 }
Write-Host "RÉSULTAT : identique$suffixe"
exit 0
