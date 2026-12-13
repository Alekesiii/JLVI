<#
.SYNOPSIS
    Checks the format of the fake package's scenarios (tests\donnees\scenarios\*.txt).

.DESCRIPTION
    Each scenario is replayed by jlvi-faux-larp in place of the real layer (see FORMAT.md, next to the
    scenarios). For each .txt file of the folder, this script checks that:
      - the file is valid UTF-8 (a BOM is tolerated);
      - the header contains "# titre :", "# code attendu :" and "# durée :";
      - each line is empty, a comment (#), an event "delay_ms<TAB>sortie|erreur<TAB>text",
        a directive "delay_ms<TAB>ecrire<TAB>path relative to the fake game" or the line "exit<TAB>code";
      - the delays are non-decreasing integers (each one greater than or equal to the previous one);
      - there is at least one event, and a single exit line, last;
      - the exit code is known, and equal to the expected code of the header;
      - the duration in the header matches the last delay (within 0.1 s);
      - the path of an ecrire directive stays inside the fake game (relative, no "..", no drive and no ":").
    The script only reads. It exits with code 0 if everything conforms, 1 otherwise.

.PARAMETER Dossier
    Folder of the scenarios. Default: tests\donnees\scenarios of the repository.

.EXAMPLE
    powershell -NoProfile -File outils\tester-scenarios.ps1
#>
[CmdletBinding()]
param(
    [string]$Dossier = ''
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrEmpty($Dossier)) {
    # $PSScriptRoot est vide dans le bloc param sous Windows PowerShell 5.1 : le dossier par défaut se calcule ici.
    $outils = Split-Path -Parent $MyInvocation.MyCommand.Path
    $Dossier = Join-Path (Split-Path -Parent $outils) 'tests\donnees\scenarios'
}

# Codes de sortie connus (diagnostics de sortie du cahier des charges, d'après diagnose_exit_code de vodka).
$CodesConnus = [ordered]@{
    [uint32]0          = 'fin normale'
    [uint32]1          = 'erreur générale de la couche'
    [uint32]78         = 'carte sans ray tracing DXR'
    [uint32]101        = 'panique Rust de la couche'
    [uint32]3221225477 = 'accès mémoire (0xC0000005)'
    [uint32]2289696773 = 'carte graphique perdue (0x887A0005)'
    [uint32]2289696774 = 'carte graphique bloquée (0x887A0006)'
    [uint32]3221226505 = "arrêt d'urgence (0xC0000409)"
    [uint32]2147483651 = 'assertion du jeu (0x80000003)'
    [uint32]3765269347 = 'exception C++ non traitée (0xE06D7363)'
}

$DelaiMax = 86400000          # 24 h : au-delà, c'est une faute de frappe
$ToleranceDureeMs = 100       # « # durée : » arrondie à 0,1 s
$Invariant = [Globalization.CultureInfo]::InvariantCulture
$NomsReserves = @('CON', 'PRN', 'AUX', 'NUL', 'COM1', 'COM2', 'COM3', 'COM4', 'COM5', 'COM6', 'COM7', 'COM8', 'COM9',
    'LPT1', 'LPT2', 'LPT3', 'LPT4', 'LPT5', 'LPT6', 'LPT7', 'LPT8', 'LPT9')

function ConvertTo-CodeSortie([string]$Texte) {
    # Rend le code en entier non signé 32 bits, ou $null s'il est mal écrit.
    # Formes acceptées : décimal (0, 1, 78…) ou 0x suivi de 8 chiffres hexadécimaux (0xC0000005).
    if ($Texte -cmatch '^(0|[1-9][0-9]{0,9})$') {
        $valeur = [uint64]0
        if ([uint64]::TryParse($Texte, [Globalization.NumberStyles]::None, $Invariant, [ref]$valeur) -and
            $valeur -le [uint32]::MaxValue) {
            return [uint32]$valeur
        }
        return $null
    }
    if ($Texte -match '^0[xX][0-9A-Fa-f]{8}$') {
        return [Convert]::ToUInt32($Texte.Substring(2), 16)
    }
    return $null
}

function Format-Code([uint32]$Code) {
    if ($Code -lt 256) { return [string]$Code }
    return '0x' + $Code.ToString('X8')
}

function Format-Secondes([long]$Ms) {
    return ([double]$Ms / 1000).ToString('0.0', $Invariant).Replace('.', ',')
}

function Test-CheminFauxJeu([string]$Chemin) {
    # Rend la raison du refus, ou $null si le chemin reste dans le dossier du faux jeu.
    if ($Chemin.Trim().Length -eq 0) { return 'chemin vide' }
    if ($Chemin -match '^[\\/]') { return 'chemin absolu (commence par une barre)' }
    if ($Chemin.Contains(':')) { return 'deux-points interdit (lecteur ou flux de données secondaire)' }
    if ($Chemin -match '[<>"|?*\x00-\x1F]') { return 'caractère interdit dans un nom de fichier Windows' }
    foreach ($partie in ($Chemin -split '[\\/]')) {
        if ($partie.Length -eq 0) { return 'séparateur doublé ou en fin de chemin' }
        if ($partie -eq '..' -or $partie -eq '.') { return "composant « $partie » interdit : le chemin doit rester dans le faux jeu" }
        if ($partie -match '[ .]$') { return "nom « $partie » terminé par un espace ou un point (Windows le tronquerait)" }
        $base = ($partie -split '\.')[0].ToUpperInvariant()
        if ($NomsReserves -contains $base) { return "nom réservé de Windows « $partie »" }
    }
    return $null
}

function Test-Scenario([string]$Chemin) {
    $problemes = New-Object System.Collections.Generic.List[string]
    $resultat = [pscustomobject]@{
        Nom = [IO.Path]::GetFileName($Chemin); Problemes = $problemes
        Evenements = 0; Directives = 0; DernierDelai = [long]0; Code = $null
    }

    $octets = [IO.File]::ReadAllBytes($Chemin)
    $debut = 0
    if ($octets.Length -ge 3 -and $octets[0] -eq 0xEF -and $octets[1] -eq 0xBB -and $octets[2] -eq 0xBF) { $debut = 3 }
    try {
        $texte = (New-Object System.Text.UTF8Encoding($false, $true)).GetString($octets, $debut, $octets.Length - $debut)
    } catch {
        $problemes.Add("le fichier n'est pas en UTF-8 valide")
        return $resultat
    }

    $lignes = $texte -split "`n"
    $titre = $false; $codeAttendu = $null; $codeAttenduVu = $false; $duree = $null
    $delaiPrecedent = [long]-1
    $ligneExit = 0; $nbExit = 0; $ligneApresExit = 0

    for ($i = 0; $i -lt $lignes.Length; $i++) {
        $n = $i + 1
        $ligne = $lignes[$i].TrimEnd("`r")

        if ($ligne.Trim().Length -eq 0) { continue }

        if ($ligne.StartsWith('#')) {
            if ($ligne -match '^#\s*titre\s*:\s*\S') { $titre = $true }
            $m = [regex]::Match($ligne, '^#\s*code attendu\s*:\s*(\S+)')
            if ($m.Success) {
                $codeAttenduVu = $true
                $codeAttendu = ConvertTo-CodeSortie $m.Groups[1].Value
                if ($null -eq $codeAttendu) { $problemes.Add("ligne ${n} : code attendu illisible « $($m.Groups[1].Value) »") }
            }
            $m = [regex]::Match($ligne, '^#\s*dur[ée]e\s*:\s*([0-9]+(?:[,.][0-9]+)?)\s*s\b')
            if ($m.Success) { $duree = [double]::Parse($m.Groups[1].Value.Replace(',', '.'), $Invariant) }
            elseif ($ligne -match '^#\s*dur[ée]e\s*:') { $problemes.Add("ligne ${n} : durée illisible (attendu par exemple « # durée : 75,9 s »)") }
            continue
        }

        if ($nbExit -gt 0 -and $ligneApresExit -eq 0) { $ligneApresExit = $n }

        if ($ligne -match '[\x00-\x08\x0B-\x1A\x1C-\x1F]') {
            $problemes.Add("ligne ${n} : caractère de contrôle interdit (seuls la tabulation et ESC sont permis)")
            continue
        }

        $m = [regex]::Match($ligne, '^exit\t(.*)$')
        if ($m.Success) {
            $nbExit++
            if ($nbExit -eq 1) { $ligneExit = $n } else { $problemes.Add("ligne ${n} : ligne exit en double (première à la ligne $ligneExit)") }
            $code = ConvertTo-CodeSortie $m.Groups[1].Value
            if ($null -eq $code) {
                $problemes.Add("ligne ${n} : code de sortie mal écrit « $($m.Groups[1].Value) » (décimal, ou 0x suivi de 8 chiffres hexadécimaux)")
            } elseif (-not $CodesConnus.Contains($code)) {
                $problemes.Add("ligne ${n} : code de sortie inconnu $(Format-Code $code) (codes connus : voir FORMAT.md)")
            } elseif ($nbExit -eq 1) {
                $resultat.Code = $code
            }
            continue
        }
        if ($ligne -match '^exit\b') {
            $problemes.Add("ligne ${n} : ligne exit mal formée (attendu « exit<TAB>code », en minuscules, séparé par une tabulation)")
            continue
        }

        $m = [regex]::Match($ligne, '^([0-9]+)\t([^\t]*)\t(.*)$')
        if (-not $m.Success) {
            if ($ligne -match '^[0-9]+ ') {
                $problemes.Add("ligne ${n} : séparateur attendu : tabulation, pas espace")
            } else {
                $problemes.Add("ligne ${n} : ligne mal formée (attendu « délai_ms<TAB>flux<TAB>texte », un commentaire # ou « exit<TAB>code »)")
            }
            continue
        }

        $texteDelai = $m.Groups[1].Value
        $flux = $m.Groups[2].Value
        $reste = $m.Groups[3].Value
        $delai = [long]-1
        if ($texteDelai.Length -gt 9 -or -not [long]::TryParse($texteDelai, [ref]$delai) -or $delai -gt $DelaiMax) {
            $problemes.Add("ligne ${n} : délai hors limites « $texteDelai » (0 à $DelaiMax ms)")
            continue
        }
        if ($delai -lt $delaiPrecedent) {
            $problemes.Add("ligne ${n} : délai $delai ms inférieur au précédent ($delaiPrecedent ms) : les délais comptent depuis le démarrage et ne reculent jamais")
        }
        if ($delai -gt $delaiPrecedent) { $delaiPrecedent = $delai }

        switch -CaseSensitive ($flux) {
            'sortie' { $resultat.Evenements++ }
            'erreur' { $resultat.Evenements++ }
            'ecrire' {
                $resultat.Directives++
                $raison = Test-CheminFauxJeu $reste
                if ($null -ne $raison) { $problemes.Add("ligne ${n} : directive ecrire refusée : $raison") }
            }
            default {
                $problemes.Add("ligne ${n} : flux inconnu « $flux » (attendu sortie, erreur ou la directive ecrire)")
            }
        }
    }

    $resultat.DernierDelai = [math]::Max([long]0, $delaiPrecedent)

    if (-not $titre) { $problemes.Add('en-tête : ligne « # titre : … » absente') }
    if (-not $codeAttenduVu) { $problemes.Add('en-tête : ligne « # code attendu : … » absente') }
    if ($null -eq $duree) { $problemes.Add('en-tête : ligne « # durée : … s » absente') }
    if ($resultat.Evenements -eq 0) { $problemes.Add('aucun événement (ligne sortie ou erreur)') }
    if ($nbExit -eq 0) {
        $problemes.Add('ligne « exit<TAB>code » absente (elle doit être la dernière)')
    } elseif ($ligneApresExit -gt 0) {
        $problemes.Add("ligne ${ligneApresExit} : ligne après exit (exit doit être la dernière ligne hors commentaires)")
    }
    if ($null -ne $codeAttendu -and $null -ne $resultat.Code -and $codeAttendu -ne $resultat.Code) {
        $problemes.Add("en-tête : code attendu $(Format-Code $codeAttendu) différent de la ligne exit ($(Format-Code $resultat.Code))")
    }
    if ($null -ne $duree -and [math]::Abs($duree * 1000 - $resultat.DernierDelai) -gt $ToleranceDureeMs) {
        $problemes.Add("en-tête : durée $($duree.ToString('0.0', $Invariant).Replace('.', ',')) s différente du dernier délai ($(Format-Secondes $resultat.DernierDelai) s)")
    }
    return $resultat
}

# ------------------------------------------------------------------ programme principal
$ancienEncodage = $null
try { $ancienEncodage = [Console]::OutputEncoding; [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false) } catch { }

$codeRetour = 0
try {
    if (-not (Test-Path -LiteralPath $Dossier -PathType Container)) {
        Write-Output "ÉCHEC : dossier des scénarios introuvable : $Dossier"
        $codeRetour = 1
    } else {
        $fichiers = @(Get-ChildItem -LiteralPath $Dossier -Filter '*.txt' -File | Sort-Object Name)
        if ($fichiers.Count -eq 0) {
            Write-Output "ÉCHEC : aucun scénario (*.txt) dans $Dossier"
            $codeRetour = 1
        } else {
            Write-Output "Vérification des scénarios de $((Resolve-Path -LiteralPath $Dossier).Path)"
            $enEchec = 0
            foreach ($f in $fichiers) {
                $r = Test-Scenario $f.FullName
                if ($r.Problemes.Count -eq 0) {
                    Write-Output ("OK     {0} : {1} événements, {2} directive(s), fin à {3} s, code {4} ({5})" -f `
                        $r.Nom, $r.Evenements, $r.Directives, (Format-Secondes $r.DernierDelai), (Format-Code $r.Code), $CodesConnus[$r.Code])
                } else {
                    $enEchec++
                    Write-Output ("ÉCHEC  {0} : {1} problème(s)" -f $r.Nom, $r.Problemes.Count)
                    foreach ($p in $r.Problemes) { Write-Output "         $p" }
                }
            }
            if ($enEchec -eq 0) {
                Write-Output "Résultat : $($fichiers.Count) scénario(s) conforme(s) sur $($fichiers.Count)."
            } else {
                Write-Output "Résultat : $enEchec scénario(s) en échec sur $($fichiers.Count)."
                $codeRetour = 1
            }
        }
    }
} catch {
    Write-Output "ÉCHEC : erreur inattendue : $($_.Exception.Message)"
    $codeRetour = 1
} finally {
    if ($null -ne $ancienEncodage) { try { [Console]::OutputEncoding = $ancienEncodage } catch { } }
}
exit $codeRetour
