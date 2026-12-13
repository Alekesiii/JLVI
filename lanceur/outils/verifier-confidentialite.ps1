<#
.SYNOPSIS
    Privacy check of a git repository before publication (JLVI, task L8).

.DESCRIPTION
    Goes through, READ ONLY, the content tracked by git in a repository: all the local branches and the
    tags (or a single reference with -Branche), the commit messages and the author history (name and
    address of the author and of the committer). With -NonSuivis, also goes through the untracked files
    (outside .gitignore), the staged files and the modified, uncommitted files.

    BLOCKING patterns (exit code 1):
      PROFIL-WINDOWS   profile path: C:\Users\<nom>, C:\\Users\\<nom> (JSON), /c/Users/<nom>,
                       /mnt/c/Users/<nom>, /Users/<nom>, /home/<nom>. Accepted templates:
                       C:\Users\<UTILISATEUR>, C:\Users\%USERNAME%, C:\Users\$env:USERNAME,
                       C:\Users\.., Public, Default (the name of THIS PC is never accepted).
      NOM-UTILISATEUR  Windows user name of THIS PC ($env:USERNAME), as a whole word.
      NOM-MACHINE      name of THIS PC ($env:COMPUTERNAME, $env:USERDOMAIN) and default Windows names
                       DESKTOP-<7 chars> / LAPTOP-<7 chars>.
      COURRIEL         e-mail address. Accepted: noreply / no-reply, @localhost, example.com/.org/.net,
                       domains .example .invalid .test .local, git@github.com (repository address).
      PARSEC           identifier of the form name#NNNN (4 digits or more). Accepted: issue references
                       owner/repository#NNNN and known project names (larp, vodka, larpcity...).
      JETON            tokens and keys: gh?_ (ghp, gho, ghu, ghs, ghr), github_pat_, sk-, AKIA, xox?-,
                       AIza, PEM private key, and a value assigned to token / secret / password / api_key.
      CHEMIN-INTERNE   paths specific to this PC: the folder that contains the repository (computed by
                       git), the paths of $env:JLVI_CHEMINS_INTERNES (separated by ;) and those of
                       -CheminsInternes.
      MOT-INTERDIT     words of $env:JLVI_MOTS_INTERDITS (separated by ;) and of -MotsInterdits (real name,
                       full Parsec identifier...), plus the global git address of this PC if it exists.
      CHEMIN-LOCAL     absolute path (X:\..., X:\\... in JSON, X:/..., /x/... or /mnt/x/...) whose top-level
                       folder EXISTS on a drive of THIS PC (C:\MesCaches, D:\MesEssais...), C: included.
                       Accepted standard folders: Windows, Program Files, ProgramData, Users (see
                       PROFIL-WINDOWS), Temp, tmp, Recovery, PerfLogs... Only the folder's existence is read.

    NON-blocking pattern (printed; blocking with -Strict):
      DISQUE-LOCAL     absolute path on a drive D: to Z: that CHEMIN-LOCAL does not report (folder missing
                       from this PC, or standard): to be replaced by a generic example.

    No data specific to this PC is written in this script: it comes from the environment.
    The text found is NEVER printed in clear: only file:line, the code and the masked pattern.
    No write to the repository: git grep, git log, git ls-files, git for-each-ref and file reads only.

.PARAMETER Depot
    Folder of the repository (or of a git worktree).

.PARAMETER Branche
    Single reference to check (branch, tag, commit). Default: all the local branches (refs/heads) and
    all the tags (refs/tags).

.PARAMETER NonSuivis
    Also checks the untracked, staged and modified files of the working tree of -Depot.

.PARAMETER CheminsInternes
    Paths specific to this PC to forbid, on top of $env:JLVI_CHEMINS_INTERNES.

.PARAMETER MotsInterdits
    Words to forbid (case ignored, whole word), on top of $env:JLVI_MOTS_INTERDITS.

.PARAMETER ExclureChemins
    -like patterns of file paths to ignore (example: 'third-party/*').

.PARAMETER Autoriser
    Regular expressions: a finding whose raw text matches one of them is accepted.

.PARAMETER SansHistorique
    Checks neither the authors nor the commit messages.

.PARAMETER SansDossierParent
    Does not automatically forbid the folder that contains the repository.

.PARAMETER Strict
    The warnings (DISQUE-LOCAL) become blocking.

.PARAMETER Max
    Maximum number of findings printed (the counts of the summary stay complete).

.PARAMETER RacineDesDisques
    For tests: folder that replaces the drive roots for CHEMIN-LOCAL (X:\nom is looked up in
    <dossier>\X\nom). Default: the real drives of this PC.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-confidentialite.ps1 -Depot . -NonSuivis

.EXAMPLE
    $env:JLVI_CHEMINS_INTERNES = 'C:\MesEssais;C:\Jeux\MonJeu'
    powershell -NoProfile -File outils\verifier-confidentialite.ps1 -Depot C:\Projets\depot -ExclureChemins 'third-party/*'

.NOTES
    Exit codes: 0 nothing blocking, 1 forbidden pattern found, 2 usage error.
#>
#requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Depot,
    [string]$Branche = '',
    [switch]$NonSuivis,
    [string[]]$CheminsInternes = @(),
    [string[]]$MotsInterdits = @(),
    [string[]]$ExclureChemins = @(),
    [string[]]$Autoriser = @(),
    [switch]$SansHistorique,
    [switch]$SansDossierParent,
    [switch]$Strict,
    [int]$Max = 400,
    [string]$RacineDesDisques = ''
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

# ---------------------------------------------------------------------------------------------------
# Outils generaux
# ---------------------------------------------------------------------------------------------------

function Write-Ligne([string]$Texte) { Write-Output $Texte }

function Stop-Usage([string]$Message) {
    Write-Ligne ('ERREUR : ' + $Message)
    exit 2
}

function Invoke-Git {
    param([string[]]$Arguments, [int[]]$CodesAcceptes = @(0))
    $ancien = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $sortie = & git -C $script:Racine -c core.quotepath=off @Arguments 2>$null
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $ancien
    }
    if ($CodesAcceptes -notcontains $code) {
        throw ('git ' + $Arguments[0] + ' a echoue (code ' + $code + ')')
    }
    return @($sortie)
}

function Hide-Debut([string]$Texte, [int]$Garder = 1) {
    if ([string]::IsNullOrEmpty($Texte)) { return '***' }
    $k = [Math]::Min($Garder, [Math]::Max(1, $Texte.Length - 1))
    return $Texte.Substring(0, $k) + '***'
}

function Hide-Chemin([string]$Chemin) {
    $morceaux = [regex]::Split($Chemin, '(\\+|/)')
    $sortie = foreach ($s in $morceaux) {
        if ($s -eq '' -or $s -match '^(\\+|/)$' -or $s -match '^[A-Za-z]:$' -or $s -match '^(?i:users|home|mnt|[a-z])$') { $s }
        else { Hide-Debut $s 1 }
    }
    return ($sortie -join '')
}

function Hide-Courriel([string]$Local, [string]$Domaine) {
    $parts = $Domaine.Split('.')
    return (Hide-Debut $Local 1) + '@' + (Hide-Debut $parts[0] 1) + '.' + $parts[$parts.Length - 1]
}

function ConvertTo-Ere([string]$Texte) {
    # Echappe un texte litteral pour une expression ERE de git grep.
    $sb = New-Object System.Text.StringBuilder
    foreach ($ch in $Texte.ToCharArray()) {
        if ('\.[]()*+?{}|^$'.IndexOf($ch) -ge 0) { [void]$sb.Append('\') }
        [void]$sb.Append($ch)
    }
    return $sb.ToString()
}

function Get-Liste([string]$Valeur) {
    if ([string]::IsNullOrWhiteSpace($Valeur)) { return @() }
    return @($Valeur.Split(';') | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' })
}

function Get-CheminAffiche([string]$Chemin) {
    $profil = $env:USERPROFILE
    if ($profil -and $Chemin.StartsWith($profil, [StringComparison]::OrdinalIgnoreCase)) {
        return '%USERPROFILE%' + $Chemin.Substring($profil.Length)
    }
    return $Chemin
}

# ---------------------------------------------------------------------------------------------------
# Regles
# ---------------------------------------------------------------------------------------------------

$script:Regles = New-Object System.Collections.Generic.List[object]
$script:Prefiltres = New-Object System.Collections.Generic.List[string]
$script:Notes = New-Object System.Collections.Generic.List[string]

# -Complement : regle bloquante qui ne double pas une zone deja signalee par une regle bloquante precedente.
function Add-Regle([string]$Code, [string]$Motif, [scriptblock]$Juger, [switch]$Avertissement, [switch]$Complement) {
    $rx = New-Object System.Text.RegularExpressions.Regex($Motif, [System.Text.RegularExpressions.RegexOptions]::CultureInvariant)
    $script:Regles.Add([pscustomobject]@{ Code = $Code; Regex = $rx; Juger = $Juger; Avertissement = [bool]$Avertissement; Complement = [bool]$Complement })
}

function Add-Prefiltre([string]$Ere) { if ($Ere) { $script:Prefiltres.Add($Ere) } }

$script:MotsCourants = @('admin', 'administrateur', 'administrator', 'user', 'users', 'utilisateur', 'owner',
    'guest', 'invite', 'test', 'dev', 'root', 'public', 'default', 'home', 'pc', 'workgroup', 'local', 'windows')

$script:LitterauxVus = @{}
function Add-Litteral([string]$Code, [string]$Valeur, [string]$Origine) {
    if ($null -eq $Valeur) { return }
    $v = $Valeur.Trim()
    if ($v -eq '') { return }
    $cle = $v.ToLowerInvariant()
    if ($script:LitterauxVus.ContainsKey($cle)) { return }
    if ($v.Length -lt 3 -or $script:MotsCourants -contains $cle) {
        $script:Notes.Add('motif ignore (trop court ou trop courant) : ' + $Origine)
        return
    }
    $script:LitterauxVus[$cle] = $true
    Add-Regle $Code ('(?i)(?<![A-Za-z0-9])' + [regex]::Escape($v) + '(?![A-Za-z0-9])') { param($m) Hide-Debut $m.Value 1 }
    Add-Prefiltre (ConvertTo-Ere $v)
}

$script:CheminsVus = @{}
function Add-CheminInterne([string]$Chemin, [string]$Origine) {
    if ([string]::IsNullOrWhiteSpace($Chemin)) { return }
    $c = $Chemin.Trim().Trim('"').TrimEnd('\', '/')
    $segs = @($c -split '[\\/]+' | Where-Object { $_ -ne '' })
    if ($segs.Count -eq 0) { return }
    $sep = '(?:\\{1,2}|/)'
    if ($segs[0] -match '^([A-Za-z]):$') {
        $lettre = $Matches[1]
        $segs = @($segs | Select-Object -Skip 1)
        if ($segs.Count -eq 0) {
            $script:Notes.Add('chemin interne ignore (racine de disque) : ' + $Origine)
            return
        }
        $tete = '(?:(?<![A-Za-z0-9])' + $lettre + ':|(?<![\w.:])/(?:mnt/)?' + $lettre + ')' + $sep
    } else {
        $tete = '(?<![\w.-])'
    }
    $corps = ($segs | ForEach-Object { [regex]::Escape($_) }) -join $sep
    $motif = '(?i)' + $tete + $corps + '(?![\w.-])'
    if ($script:CheminsVus.ContainsKey($motif.ToLowerInvariant())) { return }
    $script:CheminsVus[$motif.ToLowerInvariant()] = $true
    Add-Regle 'CHEMIN-INTERNE' $motif { param($m) Hide-Chemin $m.Value }
    Add-Prefiltre (ConvertTo-Ere $segs[$segs.Count - 1])
}

# PROFIL-WINDOWS
$script:NomsGabarits = @('..', '.', 'public', 'default', 'default user', 'defaultuser0', 'all users', 'user', 'users',
    'username', 'utilisateur', 'nom', 'name', 'yourname', 'votrenom', 'you', 'me', 'moi', 'toi', 'exemple',
    'example', 'runneradmin', 'vssadministrator', 'xxx', 'shared', 'common')
Add-Regle 'PROFIL-WINDOWS' '(?i)(?:(?<![A-Za-z0-9])[a-z]:(?:\\{1,2}|/)Users|(?<![\w.:])/(?:mnt/)?(?:[a-z]/)?(?:Users|home))(?:\\{1,2}|/)(?<n>[^\\/\s"''<>`*|?:;,()\[\]{}%$&=+]+)' {
    param($m)
    $n = $m.Groups['n'].Value
    if ($env:USERNAME -and $n -ieq $env:USERNAME) { return Hide-Chemin $m.Value }
    if ($script:NomsGabarits -contains $n.ToLowerInvariant()) { return $null }
    if ($n -match '^[.\u2026xX_*-]+$') { return $null }
    return Hide-Chemin $m.Value
}
Add-Prefiltre 'users'
Add-Prefiltre '/home/'

# COURRIEL
$script:TldConnus = @('com', 'net', 'org', 'edu', 'gov', 'mil', 'int', 'info', 'biz', 'io', 'dev', 'app', 'ai',
    'co', 'me', 'tv', 'gg', 'xyz', 'email', 'online', 'site', 'tech', 'live', 'pro', 'name', 'mobi', 'cloud',
    'page', 'blog', 'shop', 'store', 'art', 'club', 'space', 'website', 'top', 'icu', 'one', 'fun', 'lol',
    'games', 'social', 'mail', 'world', 'today', 'network', 'systems', 'software', 'codes', 'studio')
Add-Regle 'COURRIEL' '(?i)(?<![\w.%+-])(?<l>[a-z0-9][\w.%+-]*)@(?<d>[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)*\.(?<t>[a-z]{2,24}))(?![\w-])' {
    param($m)
    $l = $m.Groups['l'].Value; $d = $m.Groups['d'].Value; $t = $m.Groups['t'].Value.ToLowerInvariant()
    if ($t.Length -gt 2 -and $script:TldConnus -notcontains $t) { return $null }
    $lc = $l.ToLowerInvariant(); $dc = $d.ToLowerInvariant()
    if ($lc -match 'no-?reply' -or $dc -match 'no-?reply') { return $null }
    if ($dc -match '(^|\.)(localhost|localdomain)$') { return $null }
    if ($dc -match '(^|\.)example\.(com|org|net)$') { return $null }
    if ($dc -match '\.(example|invalid|test|local)$') { return $null }
    if ($lc -eq 'git' -and $dc -match '^(github\.com|gitlab\.com|bitbucket\.org|ssh\.dev\.azure\.com)$') { return $null }
    return Hide-Courriel $l $d
}
Add-Prefiltre '@'

# PARSEC
$script:ProjetsConnus = @('larp', 'vodka', 'larpcity', 'victory', 'victory-xmem', 'jlvi', 'issue', 'issues', 'pr',
    'pull', 'gh', 'bug', 'ticket', 'rust', 'tauri', 'wine', 'dxvk', 'vkd3d', 'vkd3d-proton', 'proton', 'mesa')
Add-Regle 'PARSEC' '(?<![\w&#/.@-])(?<n>[A-Za-z][\w.-]{1,30})#(?<c>[0-9]{4,})(?![0-9])' {
    param($m)
    $n = $m.Groups['n'].Value; $c = $m.Groups['c'].Value
    if ($script:ProjetsConnus -contains $n.ToLowerInvariant()) { return $null }
    return (Hide-Debut $n 2) + '#' + $c.Substring(0, 2) + '****'
}
Add-Prefiltre '[a-z0-9]#[0-9]{4}'

# JETON
$jugerJeton = { param($m) $v = $m.Value; $v.Substring(0, [Math]::Min(4, $v.Length)) + '****(' + $v.Length + ' car.)' }
Add-Regle 'JETON' '(?<![A-Za-z0-9_])gh[pousr]_[A-Za-z0-9]{20,}' $jugerJeton
Add-Regle 'JETON' '(?<![A-Za-z0-9_])github_pat_[A-Za-z0-9_]{20,}' $jugerJeton
Add-Regle 'JETON' '(?<![A-Za-z0-9_-])sk-(?:ant-|proj-|live-|test-)?[A-Za-z0-9_-]{20,}' $jugerJeton
Add-Regle 'JETON' '(?<![A-Za-z0-9])AKIA[0-9A-Z]{16}(?![0-9A-Z])' $jugerJeton
Add-Regle 'JETON' '(?<![A-Za-z0-9])xox[abposr]-[A-Za-z0-9-]{10,}' $jugerJeton
Add-Regle 'JETON' '(?<![A-Za-z0-9_-])AIza[0-9A-Za-z_-]{35}' $jugerJeton
Add-Regle 'JETON' '-----BEGIN (?:[A-Z]+ )*PRIVATE KEY-----' { param($m) 'cle privee PEM' }
Add-Regle 'JETON' '(?i)(?<![A-Za-z0-9])(?<k>token|secret|password|passwd|api[_-]?key|access[_-]?key|client[_-]?secret|jeton|mot_de_passe)["'']?\s*[:=]\s*["''](?<v>[^"''\s]{12,})["'']' {
    param($m)
    $v = $m.Groups['v'].Value
    if ($v -match '[$<{%]' -or $v -match '^(x+|\*+|\.+|-+)$' -or $v -match '(?i)(example|exemple|changeme|votre|your|placeholder|dummy|fake|faux)') { return $null }
    return $m.Groups['k'].Value + '=' + (Hide-Debut $v 2)
}
foreach ($p in @('gh[pousr]_', 'github_pat_', 'sk-', 'akia', 'xox[abposr]-', 'aiza', 'private key', 'token', 'secret',
        'passw', 'api.?key', 'access.?key', 'jeton', 'mot_de_passe')) { Add-Prefiltre $p }

# NOM-MACHINE (noms Windows par defaut ; sensible a la casse)
Add-Regle 'NOM-MACHINE' '(?<![A-Za-z0-9])(?:DESKTOP|LAPTOP)-[A-Z0-9]{7}(?![A-Za-z0-9])' { param($m) Hide-Debut $m.Value 9 }
Add-Prefiltre 'desktop-'
Add-Prefiltre 'laptop-'

# DISQUE-LOCAL (avertissement)
Add-Regle 'DISQUE-LOCAL' '(?<![A-Za-z0-9\\])[D-Z]:(?:\\{1,2}|/)[\w.$-]{2,}' { param($m) Hide-Chemin $m.Value } -Avertissement
Add-Prefiltre '[d-z]:[/\\]'

# CHEMIN-LOCAL (regle ajoutee apres CHEMIN-INTERNE, plus bas : elle ne double pas ses trouvailles)
$script:DossiersStandard = @('$recycle.bin', 'system volume information', 'windows', 'windows.old', 'program files',
    'program files (x86)', 'programdata', 'users', 'documents and settings', 'perflogs', 'recovery', 'boot', 'efi',
    'config.msi', 'msocache', 'temp', 'tmp', 'intel', 'amd', 'nvidia', 'drivers', 'inetpub', 'onedrivetemp', 'esd', 'oem')
$script:DossiersVus = @{}
function Test-DossierLocal([string]$Lettre, [string]$Nom) {
    $cle = ($Lettre + ':\' + $Nom).ToLowerInvariant()
    if (-not $script:DossiersVus.ContainsKey($cle)) {
        $chemin = $Lettre + ':\' + $Nom
        if ($RacineDesDisques) { $chemin = [IO.Path]::Combine($RacineDesDisques, $Lettre, $Nom) }
        $existe = $false
        try { $existe = [IO.Directory]::Exists($chemin) } catch { $existe = $false }
        $script:DossiersVus[$cle] = $existe
    }
    return $script:DossiersVus[$cle]
}
$script:JugerCheminLocal = {
    param($m)
    $lettre = $m.Groups['l'].Value.ToUpperInvariant()
    # Le nom peut contenir des espaces : on essaie 'mot1', 'mot1 mot2'... (4 mots au plus).
    $mots = $m.Groups['n'].Value.Split(' ')
    $nom = ''
    for ($k = 0; $k -lt [Math]::Min(4, $mots.Count); $k++) {
        if ($k -eq 0) { $nom = $mots[0] } else { $nom = $nom + ' ' + $mots[$k] }
        $essai = $nom.TrimEnd('.', ' ')
        if ($essai -eq '') { continue }
        if ($script:DossiersStandard -contains $essai.ToLowerInvariant()) { return $null }
        if (Test-DossierLocal $lettre $essai) { return (Hide-Chemin ($lettre + ':\' + $essai)) }
    }
    return $null
}
$script:MotifCheminLocal = '(?i)(?:(?<![A-Za-z0-9])(?<l>[a-z]):(?:\\{1,2}|/)|(?<![\w.:/])/(?:mnt/)?(?<l>[a-z])/)(?<n>[^\\/\r\n\t"''<>`*|?:;,()\[\]{}%$&=+]+)'
Add-Prefiltre '(^|[^a-z0-9])[a-z]:[/\\]'
Add-Prefiltre '(^|[^a-z0-9._:/])/(mnt/)?[a-z]/'

$script:Autorisations = @($Autoriser | ForEach-Object { New-Object System.Text.RegularExpressions.Regex($_) })
$script:OrdreRegles = $null

function Find-Motifs([string]$Texte) {
    $res = New-Object System.Collections.Generic.List[object]
    $zones = New-Object System.Collections.Generic.List[object]
    # Regles bloquantes d'abord, puis avertissements (qui ne doublent pas une zone deja signalee).
    if ($null -eq $script:OrdreRegles -or $script:OrdreRegles.Count -ne $script:Regles.Count) {
        $script:OrdreRegles = @($script:Regles | Where-Object { -not $_.Avertissement }) + @($script:Regles | Where-Object { $_.Avertissement })
    }
    foreach ($r in $script:OrdreRegles) {
        foreach ($m in $r.Regex.Matches($Texte)) {
            $masque = & $r.Juger $m
            if ($null -eq $masque) { continue }
            $accepte = $false
            foreach ($a in $script:Autorisations) { if ($a.IsMatch($m.Value)) { $accepte = $true; break } }
            if ($accepte) { continue }
            if ($r.Avertissement -or $r.Complement) {
                $dedans = $false
                foreach ($z in $zones) { if ($m.Index -ge $z[0] -and $m.Index -lt $z[1]) { $dedans = $true; break } }
                if ($dedans) { continue }
            }
            if (-not $r.Avertissement) {
                $zones.Add(@($m.Index, ($m.Index + $m.Length)))
            }
            $res.Add([pscustomobject]@{ Code = $r.Code; Masque = [string]$masque; Avertissement = $r.Avertissement })
        }
    }
    return $res
}

# ---------------------------------------------------------------------------------------------------
# Depot et references
# ---------------------------------------------------------------------------------------------------

if (-not (Test-Path -LiteralPath $Depot -PathType Container)) { Stop-Usage 'dossier introuvable' }
$script:Racine = (Resolve-Path -LiteralPath $Depot).ProviderPath

$encodageAvant = $null
try {
    $encodageAvant = [Console]::OutputEncoding
    [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
} catch { $encodageAvant = $null }

try {
    try { [void](Invoke-Git @('rev-parse', '--git-dir')) } catch { Stop-Usage ('pas un depot git : ' + (Get-CheminAffiche $script:Racine)) }

    $nu = $true
    try { $nu = ((@(Invoke-Git @('rev-parse', '--is-bare-repository')) -join '').Trim() -eq 'true') } catch { $nu = $true }
    if (-not $nu) {
        $haut = (@(Invoke-Git @('rev-parse', '--show-toplevel')) -join '').Trim()
        if ($haut) { $script:Racine = $haut -replace '/', '\' }
    }
    if ($NonSuivis -and $nu) { Stop-Usage '-NonSuivis demande un arbre de travail' }

    # Motifs propres a CE PC, lus dans l'environnement (jamais ecrits dans ce script).
    Add-Litteral 'NOM-UTILISATEUR' $env:USERNAME 'USERNAME'
    Add-Litteral 'NOM-MACHINE' $env:COMPUTERNAME 'COMPUTERNAME'
    if ($env:USERDOMAIN -and $env:USERDOMAIN -ne $env:COMPUTERNAME) { Add-Litteral 'NOM-MACHINE' $env:USERDOMAIN 'USERDOMAIN' }
    foreach ($mot in @($MotsInterdits) + @(Get-Liste $env:JLVI_MOTS_INTERDITS)) { Add-Litteral 'MOT-INTERDIT' $mot 'mot interdit' }
    try {
        $courrielGlobal = (@(Invoke-Git @('config', '--global', 'user.email') @(0, 1)) -join '').Trim()
        if ($courrielGlobal -and $courrielGlobal -notmatch '(?i)no-?reply|@localhost$|\.(invalid|test|local|example)$') {
            Add-Litteral 'MOT-INTERDIT' $courrielGlobal 'adresse git globale'
        }
    } catch { }
    $nbChemins = 0
    if (-not $SansDossierParent) {
        try {
            $commun = (@(Invoke-Git @('rev-parse', '--path-format=absolute', '--git-common-dir')) -join '').Trim() -replace '/', '\'
            $principal = if ($commun -match '\\\.git$') { Split-Path -Parent $commun } else { $commun }
            $parent = Split-Path -Parent $principal
            if ($parent) { Add-CheminInterne $parent 'dossier parent du depot'; $nbChemins++ }
        } catch { $script:Notes.Add('dossier parent du depot non determine') }
    }
    foreach ($c in @($CheminsInternes) + @(Get-Liste $env:JLVI_CHEMINS_INTERNES)) { Add-CheminInterne $c 'chemin interne'; $nbChemins++ }
    if ($RacineDesDisques -and -not (Test-Path -LiteralPath $RacineDesDisques -PathType Container)) { Stop-Usage 'racine des disques introuvable' }
    Add-Regle 'CHEMIN-LOCAL' $script:MotifCheminLocal $script:JugerCheminLocal -Complement

    # References.
    if ($Branche) {
        $ok = $true
        try { [void](Invoke-Git @('rev-parse', '--verify', '--quiet', ($Branche + '^{commit}'))) } catch { $ok = $false }
        if (-not $ok) { Stop-Usage ('reference inconnue : ' + $Branche) }
        $refs = @($Branche)
    } else {
        $refs = @(Invoke-Git @('for-each-ref', '--format=%(refname)', 'refs/heads', 'refs/tags') | Where-Object { $_ })
    }
    function Get-NomCourt([string]$Ref) {
        if ($Ref.StartsWith('refs/heads/')) { return $Ref.Substring(11) }
        if ($Ref.StartsWith('refs/tags/')) { return 'etiquette ' + $Ref.Substring(10) }
        return $Ref
    }

    Write-Ligne ('Controle de confidentialite : ' + (Get-CheminAffiche $script:Racine))
    if ($Branche) { Write-Ligne ('Reference : ' + $Branche) }
    else { Write-Ligne ('References : ' + $refs.Count + ' (' + (($refs | ForEach-Object { Get-NomCourt $_ }) -join ', ') + ')') }
    Write-Ligne ('Motifs propres a ce PC (valeurs non affichees) : nom d''utilisateur, nom de machine, ' +
        $nbChemins + ' chemin(s) interne(s), ' + @(@($MotsInterdits) + @(Get-Liste $env:JLVI_MOTS_INTERDITS) | Where-Object { $_ }).Count + ' mot(s) interdit(s), ' +
        $(if ($RacineDesDisques) { 'dossiers de premier niveau des disques simules' } else { 'dossiers de premier niveau des disques' }))
    foreach ($n in $script:Notes) { Write-Ligne ('Note : ' + $n) }

    $trouvailles = New-Object System.Collections.Generic.List[object]
    $index = @{}
    function Add-Trouvaille([string]$Lieu, $Motif, [string[]]$Refs) {
        $cle = $Lieu + "`0" + $Motif.Code + "`0" + $Motif.Masque
        if ($index.ContainsKey($cle)) {
            $t = $index[$cle]
            foreach ($r in $Refs) { if ($t.Refs -notcontains $r) { [void]$t.Refs.Add($r) } }
            return
        }
        $liste = New-Object System.Collections.ArrayList
        foreach ($r in $Refs) { [void]$liste.Add($r) }
        $t = [pscustomobject]@{ Lieu = $Lieu; Code = $Motif.Code; Masque = $Motif.Masque; Avertissement = $Motif.Avertissement; Refs = $liste }
        $index[$cle] = $t
        $trouvailles.Add($t)
    }
    function Test-Exclu([string]$Chemin) {
        foreach ($e in $ExclureChemins) { if ($Chemin -like $e) { return $true } }
        return $false
    }

    # 1. Contenu suivi : git grep (prefiltre large), puis regles exactes sur chaque ligne unique.
    if ($refs.Count -gt 0) {
        $argsGrep = @('grep', '-z', '-I', '-n', '-i', '-E')
        foreach ($p in $script:Prefiltres) { $argsGrep += '-e'; $argsGrep += $p }
        $argsGrep += $refs
        $argsGrep += '--'
        $lignes = @(Invoke-Git $argsGrep @(0, 1))
        $uniques = @{}
        $ordre = New-Object System.Collections.Generic.List[string]
        foreach ($l in $lignes) {
            if (-not $l) { continue }
            $i0 = $l.IndexOf([char]0)
            if ($i0 -lt 0) { continue }
            $i1 = $l.IndexOf([char]0, $i0 + 1)
            if ($i1 -lt 0) { continue }
            $refChemin = $l.Substring(0, $i0)
            $deux = $refChemin.IndexOf(':')
            if ($deux -lt 0) { continue }
            $ref = $refChemin.Substring(0, $deux)
            $chemin = $refChemin.Substring($deux + 1)
            if (Test-Exclu $chemin) { continue }
            $cle = $chemin + "`0" + $l.Substring($i0 + 1, $i1 - $i0 - 1) + "`0" + $l.Substring($i1 + 1)
            if (-not $uniques.ContainsKey($cle)) { $uniques[$cle] = New-Object System.Collections.ArrayList; $ordre.Add($cle) }
            [void]$uniques[$cle].Add((Get-NomCourt $ref))
        }
        foreach ($cle in $ordre) {
            $p = $cle.Split([char[]]@([char]0), 3)
            foreach ($m in (Find-Motifs $p[2])) { Add-Trouvaille ($p[0] + ':' + $p[1]) $m ([string[]]$uniques[$cle].ToArray()) }
        }
    }

    # 2. Historique : auteurs, commiteurs et messages de commit.
    if (-not $SansHistorique -and $refs.Count -gt 0) {
        $idents = @{}
        foreach ($l in @(Invoke-Git (@('log', '--format=%H%x09%an%x09%ae%x09%cn%x09%ce') + $refs + @('--')))) {
            if (-not $l) { continue }
            $c = $l.Split("`t")
            if ($c.Count -lt 5) { continue }
            $vusIci = @{}
            foreach ($role in @(@('auteur', $c[1], $c[2]), @('commiteur', $c[3], $c[4]))) {
                $k = $role[1] + ' <' + $role[2] + '>'
                if (-not $idents.ContainsKey($k)) { $idents[$k] = [pscustomobject]@{ Roles = @{}; N = 0; Premier = $c[0].Substring(0, 7) } }
                $idents[$k].Roles[$role[0]] = $true
                if (-not $vusIci.ContainsKey($k)) { $vusIci[$k] = $true; $idents[$k].N++ }
            }
        }
        foreach ($k in $idents.Keys) {
            $i = $idents[$k]
            $lieu = 'historique, ' + (($i.Roles.Keys | Sort-Object) -join '/') + ' (' + $i.N + ' fois, ex. commit ' + $i.Premier + ')'
            foreach ($m in (Find-Motifs $k)) { Add-Trouvaille $lieu $m @('historique') }
        }
        $brut = (@(Invoke-Git (@('log', '--format=%x1e%H%x1f%B') + $refs + @('--'))) -join "`n")
        foreach ($bloc in $brut.Split([char]0x1e)) {
            if (-not $bloc) { continue }
            $j = $bloc.IndexOf([char]0x1f)
            if ($j -lt 7) { continue }
            $hash = $bloc.Substring(0, 7)
            $num = 0
            foreach ($ligne in $bloc.Substring($j + 1).Split("`n")) {
                $num++
                foreach ($m in (Find-Motifs $ligne)) { Add-Trouvaille ('message du commit ' + $hash + ', ligne ' + $num) $m @('historique') }
            }
        }
    }

    # 3. Arbre de travail : fichiers non suivis et modifies.
    if ($NonSuivis) {
        $liste = @()
        foreach ($a in @(@('ls-files', '--others', '--exclude-standard', '-z'), @('ls-files', '-m', '-z'),
                @('diff', '--cached', '--name-only', '--diff-filter=ACMR', '-z'))) {
            $liste += @((@(Invoke-Git $a) -join "`n").Split([char]0) | Where-Object { $_ })
        }
        foreach ($rel in ($liste | Sort-Object -Unique)) {
            if (Test-Exclu $rel) { continue }
            $plein = Join-Path $script:Racine ($rel -replace '/', '\')
            if (-not (Test-Path -LiteralPath $plein -PathType Leaf)) { continue }
            $info = Get-Item -LiteralPath $plein
            if ($info.Length -gt 20MB) { $script:Notes.Add('fichier trop gros ignore : ' + $rel); continue }
            $octets = [IO.File]::ReadAllBytes($plein)
            $binaire = $false
            for ($b = 0; $b -lt [Math]::Min(8000, $octets.Length); $b++) { if ($octets[$b] -eq 0) { $binaire = $true; break } }
            if ($binaire) { continue }
            $texte = (New-Object System.Text.UTF8Encoding($false)).GetString($octets)
            $num = 0
            foreach ($ligne in ($texte -split "`r?`n")) {
                $num++
                foreach ($m in (Find-Motifs $ligne)) { Add-Trouvaille ($rel + ':' + $num) $m @('arbre de travail') }
            }
        }
    }

    # Affichage.
    $total = $refs.Count
    $bloquantes = @($trouvailles | Where-Object { -not $_.Avertissement -or $Strict })
    $avertissements = @($trouvailles | Where-Object { $_.Avertissement -and -not $Strict })
    $affichees = 0
    foreach ($groupe in @(@('TROUVAILLES BLOQUANTES', $bloquantes), @('AVERTISSEMENTS (non bloquants)', $avertissements))) {
        $liste = @($groupe[1])
        if ($liste.Count -eq 0) { continue }
        Write-Ligne ''
        Write-Ligne ($groupe[0] + ' : ' + $liste.Count)
        $tri = @($liste | Sort-Object Code, { $_.Lieu -replace ':\d+$', '' }, { if ($_.Lieu -match ':(\d+)$') { [int]$Matches[1] } else { 0 } })
        foreach ($t in $tri) {
            if ($affichees -ge $Max) { break }
            $affichees++
            $refsTexte = ''
            $vraies = @($t.Refs | Where-Object { $_ -ne 'historique' -and $_ -ne 'arbre de travail' })
            if ($t.Refs -contains 'arbre de travail') { $refsTexte = '  (arbre de travail : non suivi, indexe ou modifie)' }
            elseif ($vraies.Count -gt 0) {
                if ($total -gt 1 -and $vraies.Count -eq $total) { $refsTexte = '  (toutes les references)' }
                elseif ($vraies.Count -le 4) { $refsTexte = '  (' + ($vraies -join ', ') + ')' }
                else { $refsTexte = '  (' + (($vraies | Select-Object -First 4) -join ', ') + ' +' + ($vraies.Count - 4) + ')' }
            }
            Write-Ligne ('  ' + $t.Lieu + '  [' + $t.Code + '] ' + $t.Masque + $refsTexte)
        }
    }
    if ($trouvailles.Count -gt $affichees) { Write-Ligne ('  ... ' + ($trouvailles.Count - $affichees) + ' autre(s) non affichee(s) (voir -Max)') }

    Write-Ligne ''
    $parCode = @($bloquantes | Group-Object Code | Sort-Object Name | ForEach-Object { $_.Name + '=' + $_.Count }) -join ', '
    if ($bloquantes.Count -gt 0) {
        Write-Ligne ('RESULTAT : ECHEC, ' + $bloquantes.Count + ' trouvaille(s) bloquante(s) (' + $parCode + '), ' + $avertissements.Count + ' avertissement(s).')
        $codeSortie = 1
    } else {
        Write-Ligne ('RESULTAT : OK, aucune trouvaille bloquante, ' + $avertissements.Count + ' avertissement(s).')
        $codeSortie = 0
    }
} catch {
    Write-Ligne ('ERREUR : ' + $_.Exception.Message)
    $codeSortie = 2
} finally {
    if ($null -ne $encodageAvant) { try { [Console]::OutputEncoding = $encodageAvant } catch { } }
}
exit $codeSortie
