<#
.SYNOPSIS
    Test of outils\verifier-confidentialite.ps1 on a temporary fake git repository (JLVI, task L8).

.DESCRIPTION
    Creates a fake git repository in the Windows temporary folder:
      - CLEAN main branch: generic examples that must be accepted (C:\Jeux\MonJeu, profile
        template, noreply address, issue reference, HTML entity...), author Testeur <testeur@localhost>;
      - dirty branch: a file with a fake profile path built with $env:USERNAME, a fake test ghp_
        token, a fake e-mail address on a fake domain, a fake Parsec identifier; a commit whose
        author carries the user name of this PC and a fake address, and whose message contains the
        fake path;
      - an untracked file and a staged (uncommitted) file, each with a fake AKIA key;
      - a second fake repository where a file cites top-level folders that exist on simulated drives
        (-RacineDesDisques): C:\<random name>, D:\<random name> (JSON and /d/ forms), to be reported
        (CHEMIN-LOCAL); C:\Windows, C:\Program Files and a missing folder, not to be reported.
    The fake values are assembled at run time: this script itself contains no forbidden pattern.
    Checks the exit codes, the rule codes, file:line, and that NO fake value appears in clear in the
    output. Deletes the fake repository at the end.
    No real repository is read or modified.

.PARAMETER Outil
    Path of verifier-confidentialite.ps1 (default: next to this script).

.NOTES
    Exit code: 0 if all cases pass, 1 otherwise.
#>
#requires -Version 5.1
param([string]$Outil = (Join-Path $PSScriptRoot 'verifier-confidentialite.ps1'))

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$script:Reussis = 0
$script:Echecs = 0

function Test-Cas([string]$Nom, [bool]$Ok, [string]$Detail = '') {
    if ($Ok) { $script:Reussis++; Write-Output ('OK     ' + $Nom) }
    else {
        $script:Echecs++
        $suite = ''
        if ($Detail) { $suite = ' : ' + $Detail }
        Write-Output ('ECHEC  ' + $Nom + $suite)
    }
}

function Invoke-GitTest([string]$Dossier, [string[]]$Arguments) {
    $ancien = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $s = & git -C $Dossier @Arguments 2>&1 | Out-String
        $c = $LASTEXITCODE
    } finally { $ErrorActionPreference = $ancien }
    if ($c -ne 0) { throw ('git ' + $Arguments[0] + ' a echoue : ' + $s) }
}

function Invoke-Outil([string[]]$Arguments) {
    $ancien = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $sortie = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $Outil @Arguments 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally { $ErrorActionPreference = $ancien }
    return [pscustomobject]@{ Code = $code; Sortie = $sortie }
}

function Write-Texte([string]$Chemin, [string[]]$Lignes) {
    $dossier = Split-Path -Parent $Chemin
    if (-not (Test-Path -LiteralPath $dossier)) { [void](New-Item -ItemType Directory -Path $dossier) }
    [IO.File]::WriteAllText($Chemin, (($Lignes -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding($false)))
}

function Get-Extrait([string]$Sortie) {
    $l = @($Sortie -split "`r?`n" | Where-Object { $_ -match '\[|RESULTAT|ERREUR' } | Select-Object -First 12)
    return ($l -join ' | ')
}

if (-not (Test-Path -LiteralPath $Outil)) { Write-Output ('ERREUR : outil introuvable : ' + $Outil); exit 1 }
if (-not $env:USERNAME) { Write-Output 'ERREUR : $env:USERNAME vide'; exit 1 }

# Fausses valeurs, assemblees a l'execution.
$rnd = New-Object System.Random
function New-Aleatoire([int]$N, [string]$Jeu) { -join (1..$N | ForEach-Object { $Jeu[$rnd.Next($Jeu.Length)] }) }
$alnum = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789'
$fauxJeton = 'ghp' + '_' + (New-Aleatoire 36 $alnum)
$fauxCourriel = 'jean.testeur' + '@' + 'faux-domaine-test.fr'
$fauxAuteur = 'auteur.secret' + '@' + 'faux-domaine-test.fr'
$fauxParsec = 'testeur' + '#' + '12345678'
$fausseCle = 'AK' + 'IA' + (New-Aleatoire 16 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789')
$fausseCle2 = 'AK' + 'IA' + (New-Aleatoire 16 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789')
$fauxProfil = 'C:\Users\' + $env:USERNAME + '\x'
$fauxProfilJson = 'C:\\Users\\' + $env:USERNAME + '\\Desktop'
$valeursSecretes = @($fauxJeton, $fauxCourriel, $fauxAuteur, $fauxParsec, $fausseCle, $fausseCle2, $fauxProfil, $fauxProfilJson)

$temp = [IO.Path]::GetTempPath()
$racine = Join-Path $temp ('jlvi-conf-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
$depot = Join-Path $racine 'depot'
$vide = Join-Path $racine 'pas-un-depot'
$motsAvant = $env:JLVI_MOTS_INTERDITS
$cheminsAvant = $env:JLVI_CHEMINS_INTERNES

try {
    [void](New-Item -ItemType Directory -Path $depot)
    [void](New-Item -ItemType Directory -Path $vide)
    $env:JLVI_MOTS_INTERDITS = ''
    $env:JLVI_CHEMINS_INTERNES = ''

    # Branche main : contenu propre (doit passer).
    Invoke-GitTest $depot @('init', '-q', '-b', 'main')
    Write-Texte (Join-Path $depot 'LISEZMOI.txt') @(
        'Exemple de dossier de jeu : C:\Jeux\MonJeu',
        'Dossier temporaire : C:\Users\<UTILISATEUR>\AppData\Local\Temp et C:\Users\%USERNAME%\AppData',
        'Profil generique : C:\Users\..\Public et %USERPROFILE%\Documents',
        'Contacts : noreply@example.com, jlvi@localhost, robot@users.noreply.github.com',
        'Depot : git@github.com:organisation/depot.git',
        'Renvois : larpcity/larp#4477 et larp#3635',
        'Espace fine : 10&#8239;Go ; couleur #123456',
        'Capture : slot@source.word',
        'Code : $n.TokenKind -eq ''Not'''
    )
    Invoke-GitTest $depot @('add', '-A')
    Invoke-GitTest $depot @('-c', 'user.name=Testeur', '-c', 'user.email=testeur@localhost', 'commit', '-q', '-m', 'Contenu propre')

    # Branche sale : fausses donnees (doivent etre trouvees).
    Invoke-GitTest $depot @('checkout', '-q', '-b', 'sale')
    Write-Texte (Join-Path $depot 'notes\sale.txt') @(
        'Notes de test (fausses donnees).',
        ('Chemin : ' + $fauxProfil),
        ('jeton = ' + $fauxJeton),
        ('Contact : ' + $fauxCourriel),
        ('Parsec : ' + $fauxParsec),
        ('"jeu": "' + $fauxProfilJson + '"')
    )
    Invoke-GitTest $depot @('add', '-A')
    Invoke-GitTest $depot @('-c', ('user.name=' + $env:USERNAME), '-c', ('user.email=' + $fauxAuteur), 'commit', '-q',
        '-m', 'Notes de test', '-m', ('Chemin du brouillon : ' + $fauxProfil))
    Invoke-GitTest $depot @('checkout', '-q', 'main')

    # Fichier non suivi, et fichier indexe mais pas enregistre.
    Write-Texte (Join-Path $depot 'brouillon.txt') @('Brouillon non suivi.', ('cle = ' + $fausseCle))
    Write-Texte (Join-Path $depot 'indexe.txt') @(('cle2 = ' + $fausseCle2))
    Invoke-GitTest $depot @('add', 'indexe.txt')

    # T1 : toutes les branches.
    $r = Invoke-Outil @('-Depot', $depot)
    $s = $r.Sortie
    Test-Cas 'T1 toutes les branches : code 1' ($r.Code -eq 1) ('code ' + $r.Code + ' ; ' + (Get-Extrait $s))
    Test-Cas 'T1 faux chemin de profil trouve (notes/sale.txt:2)' ($s -match 'notes/sale\.txt:2  \[PROFIL-WINDOWS\] C:\\Users\\.\*\*\*')
    Test-Cas 'T1 nom d''utilisateur trouve (notes/sale.txt:2)' ($s -match 'notes/sale\.txt:2  \[NOM-UTILISATEUR\]')
    Test-Cas 'T1 faux jeton ghp_ trouve (notes/sale.txt:3)' ($s -match 'notes/sale\.txt:3  \[JETON\] ghp_\*\*\*\*\(40 car\.\)')
    Test-Cas 'T1 fausse adresse trouvee et masquee (notes/sale.txt:4)' ($s -match 'notes/sale\.txt:4  \[COURRIEL\] j\*\*\*@f\*\*\*\.fr')
    Test-Cas 'T1 faux identifiant Parsec trouve (notes/sale.txt:5)' ($s -match 'notes/sale\.txt:5  \[PARSEC\] te\*\*\*#12\*\*\*\*')
    Test-Cas 'T1 chemin de profil JSON trouve (notes/sale.txt:6)' ($s -match 'notes/sale\.txt:6  \[PROFIL-WINDOWS\]')
    Test-Cas 'T1 auteur du commit trouve (historique)' ($s -match 'historique, auteur/commiteur .*\[COURRIEL\] a\*\*\*@f\*\*\*\.fr' -and $s -match 'historique, auteur/commiteur .*\[NOM-UTILISATEUR\]')
    Test-Cas 'T1 message du commit trouve' ($s -match 'message du commit [0-9a-f]{7}, ligne 3  \[PROFIL-WINDOWS\]')
    Test-Cas 'T1 aucun faux positif sur les exemples generiques (LISEZMOI.txt)' ($s -notmatch 'LISEZMOI')
    $fuites = @($valeursSecretes | Where-Object { $s.IndexOf($_, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
    Test-Cas 'T1 aucune fausse valeur en clair dans la sortie' ($fuites.Count -eq 0) ($fuites.Count.ToString() + ' fuite(s)')
    $nomEnClair = ($env:USERNAME.Length -ge 4 -and $s.IndexOf($env:USERNAME, [StringComparison]::OrdinalIgnoreCase) -ge 0)
    Test-Cas 'T1 nom d''utilisateur jamais en clair dans la sortie' (-not $nomEnClair)

    # T2 : branche propre seule.
    $r = Invoke-Outil @('-Depot', $depot, '-Branche', 'main')
    Test-Cas 'T2 branche main propre : code 0' ($r.Code -eq 0 -and $r.Sortie -match 'RESULTAT : OK') ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))

    # T3 : fichiers non suivis.
    $r = Invoke-Outil @('-Depot', $depot, '-Branche', 'main', '-NonSuivis')
    Test-Cas 'T3 fausse cle AKIA du fichier non suivi trouvee (brouillon.txt:2)' ($r.Code -eq 1 -and $r.Sortie -match 'brouillon\.txt:2  \[JETON\] AKIA\*\*\*\*\(20 car\.\)  \(arbre de travail') ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))
    Test-Cas 'T3 fausse cle du fichier indexe non enregistre trouvee (indexe.txt:1)' ($r.Sortie -match 'indexe\.txt:1  \[JETON\] AKIA\*\*\*\*\(20 car\.\)')
    Test-Cas 'T3 fausses cles jamais en clair' ($r.Sortie.IndexOf($fausseCle) -lt 0 -and $r.Sortie.IndexOf($fausseCle2) -lt 0)

    # T4 et T5 : exclusion de chemins, historique seul, puis sans historique.
    $r = Invoke-Outil @('-Depot', $depot, '-Branche', 'sale', '-ExclureChemins', 'notes/*')
    Test-Cas 'T4 fichier exclu mais auteur toujours trouve : code 1' ($r.Code -eq 1 -and $r.Sortie -match 'historique' -and $r.Sortie -notmatch 'notes/sale') ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))
    $r = Invoke-Outil @('-Depot', $depot, '-Branche', 'sale', '-ExclureChemins', 'notes/*', '-SansHistorique')
    Test-Cas 'T5 fichier exclu et sans historique : code 0' ($r.Code -eq 0) ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))

    # T6 : mot interdit lu dans l'environnement.
    $env:JLVI_MOTS_INTERDITS = 'MonJeu'
    $r = Invoke-Outil @('-Depot', $depot, '-Branche', 'main')
    $env:JLVI_MOTS_INTERDITS = ''
    Test-Cas 'T6 mot interdit de JLVI_MOTS_INTERDITS trouve (LISEZMOI.txt:1)' ($r.Code -eq 1 -and $r.Sortie -match 'LISEZMOI\.txt:1  \[MOT-INTERDIT\] M\*\*\*') ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))

    # T7 : chemin interne donne en parametre.
    $r = Invoke-Outil @('-Depot', $depot, '-Branche', 'main', '-CheminsInternes', 'C:\Jeux')
    Test-Cas 'T7 chemin interne trouve (LISEZMOI.txt:1)' ($r.Code -eq 1 -and $r.Sortie -match 'LISEZMOI\.txt:1  \[CHEMIN-INTERNE\] C:\\J\*\*\*') ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))

    # T8 : autorisation explicite.
    $r = Invoke-Outil @('-Depot', $depot, '-Branche', 'main', '-NonSuivis', '-Autoriser', '^AKIA')
    Test-Cas 'T8 -Autoriser accepte la trouvaille : code 0' ($r.Code -eq 0) ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))

    # T9 et T10 : erreurs d'utilisation.
    $r = Invoke-Outil @('-Depot', $vide)
    Test-Cas 'T9 dossier sans depot : code 2' ($r.Code -eq 2) ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))
    $r = Invoke-Outil @('-Depot', $depot, '-Branche', 'branche-inexistante')
    Test-Cas 'T10 reference inconnue : code 2' ($r.Code -eq 2) ('code ' + $r.Code + ' ; ' + (Get-Extrait $r.Sortie))

    # T11 : dossiers de premier niveau qui existent sur ce PC (disques simules : X:\nom -> <disques>\X\nom).
    $nomLocal = 'perso-' + (New-Aleatoire 8 'abcdefghijklmnopqrstuvwxyz0123456789')
    $disques = Join-Path $racine 'disques'
    foreach ($d in @(('C\' + $nomLocal + '\v124-cache'), ('D\' + $nomLocal + '\v1'), 'C\Windows\System32', 'C\Program Files\JLVI')) {
        [void](New-Item -ItemType Directory -Force -Path (Join-Path $disques $d))
    }
    $depotLocal = Join-Path $racine 'depot-local'
    [void](New-Item -ItemType Directory -Path $depotLocal)
    Invoke-GitTest $depotLocal @('init', '-q', '-b', 'main')
    Write-Texte (Join-Path $depotLocal 'local.txt') @(
        ('Cache : C:\' + $nomLocal + '\v124-cache'),
        ('"cache": "D:\\' + $nomLocal + '\\v1\\data"'),
        ('Bash : /d/' + $nomLocal + '/v1'),
        'Systeme : C:\Windows\System32 et C:\Program Files\JLVI',
        ('Absent : D:\absent-' + $nomLocal + '\x')
    )
    Invoke-GitTest $depotLocal @('add', '-A')
    Invoke-GitTest $depotLocal @('-c', 'user.name=Testeur', '-c', 'user.email=testeur@localhost', 'commit', '-q', '-m', 'Chemins locaux')
    $r = Invoke-Outil @('-Depot', $depotLocal, '-RacineDesDisques', $disques)
    $s = $r.Sortie
    Test-Cas 'T11 dossiers de ce PC : code 1' ($r.Code -eq 1) ('code ' + $r.Code + ' ; ' + (Get-Extrait $s))
    Test-Cas 'T11 C:\<dossier de ce PC> trouve (local.txt:1)' ($s -match 'local\.txt:1  \[CHEMIN-LOCAL\] C:\\p\*\*\*')
    Test-Cas 'T11 forme JSON D:\\<dossier> trouvee (local.txt:2)' ($s -match 'local\.txt:2  \[CHEMIN-LOCAL\] D:\\p\*\*\*' -and $s -notmatch 'local\.txt:2  \[DISQUE-LOCAL\]')
    Test-Cas 'T11 forme /d/<dossier> trouvee (local.txt:3)' ($s -match 'local\.txt:3  \[CHEMIN-LOCAL\] D:\\p\*\*\*')
    Test-Cas 'T11 C:\Windows et C:\Program Files non signales (local.txt:4)' ($s -notmatch 'local\.txt:4  \[')
    Test-Cas 'T11 dossier absent : avertissement seulement (local.txt:5)' ($s -match 'local\.txt:5  \[DISQUE-LOCAL\]' -and $s -notmatch 'local\.txt:5  \[CHEMIN-LOCAL\]')
    Test-Cas 'T11 nom du dossier jamais en clair' ($s.IndexOf($nomLocal, [StringComparison]::OrdinalIgnoreCase) -lt 0)
} finally {
    $env:JLVI_MOTS_INTERDITS = $motsAvant
    $env:JLVI_CHEMINS_INTERNES = $cheminsAvant
    if ($racine.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase) -and (Split-Path -Leaf $racine) -like 'jlvi-conf-*' -and (Test-Path -LiteralPath $racine)) {
        Remove-Item -LiteralPath $racine -Recurse -Force
    }
}

Write-Output ''
Write-Output ('BILAN : ' + $script:Reussis + ' reussi(s), ' + $script:Echecs + ' echec(s).')
if ($script:Echecs -gt 0) { exit 1 }
exit 0
