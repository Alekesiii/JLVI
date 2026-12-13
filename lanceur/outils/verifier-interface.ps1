<#
.SYNOPSIS
    Check of the JLVI launcher interface: no emoji, and the demonstration kept out of the built window.

.DESCRIPTION
    Reads, without changing anything:
      EMOJI  the files of ui\ (except node_modules and dist): .ts .js .mjs .cjs .html .css .json .svg; the text
             files jlvi-core\textes\*.json; jlvi-ui\tauri.conf.json (title and product name).
             An emoji is refused there, written in clear or escaped: \u2714 and \u{1F525} (TS, JS, JSON),
             pair \uD83D\uDE00, \2714 (CSS), &#x1F680; or &#128640; (HTML, SVG). Emojis here are: the
             pictographs U+1F000 to U+1FAFF and U+1FC00 to U+1FFFD, the symbols and dingbats U+2600 to U+27BF
             (check mark, cross, triangle, sun, star...), the other emoji characters of the basic plane (U+203C,
             U+2049, U+2139, U+2194-2199, U+21A9-21AA, U+231A-231B, U+2328, U+23CF, U+23E9-23F3, U+23F8-23FA,
             U+24C2, U+25AA-25AB, U+25B6, U+25C0, U+25FB-25FE, U+2934-2935, U+2B05-2B07, U+2B1B-2B1C, U+2B50,
             U+2B55, U+3030, U+303D, U+3297, U+3299), the presentation selectors U+FE0E and U+FE0F, the
             joiner U+200D, the keycap U+20E3 and the tags U+E0020 to U+E007F. Simple arrows, (c), (R), TM,
             quotation marks and dashes stay allowed. The window's icons are SVG (ui\src\icones.ts).
      DEMO   the fake Tauri API of the demonstration (ui\demo\faux-tauri.js, invented data) never gets into the
             window: no faux-tauri.js or textes-demo.js file in ui\public or ui\dist, and no mention of
             faux-tauri, ui/demo or __JLVI_DEMO in ui\src or ui\public.

.PARAMETER Racine
    Repository to check. Default: the parent folder of outils\.

.OUTPUTS
    Exit code: 0 = nothing to report; 1 = at least one violation; 2 = missing root.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-interface.ps1
#>
#requires -Version 5.1
[CmdletBinding()]
param([string]$Racine = '')
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

if (-not $Racine) { $Racine = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path) }
if (-not (Test-Path -LiteralPath $Racine -PathType Container)) { Write-Host "racine absente : $Racine"; exit 2 }
$Racine = (Resolve-Path -LiteralPath $Racine).ProviderPath

$violations = New-Object System.Collections.Generic.List[string]

# ----- EMOJI ------------------------------------------------------------------------------------------------
$plages = @(
    @(0x203C, 0x203C), @(0x2049, 0x2049), @(0x2139, 0x2139), @(0x2194, 0x2199), @(0x21A9, 0x21AA),
    @(0x231A, 0x231B), @(0x2328, 0x2328), @(0x23CF, 0x23CF), @(0x23E9, 0x23F3), @(0x23F8, 0x23FA),
    @(0x24C2, 0x24C2), @(0x25AA, 0x25AB), @(0x25B6, 0x25B6), @(0x25C0, 0x25C0), @(0x25FB, 0x25FE),
    @(0x2600, 0x27BF), @(0x2934, 0x2935), @(0x2B05, 0x2B07), @(0x2B1B, 0x2B1C), @(0x2B50, 0x2B50),
    @(0x2B55, 0x2B55), @(0x3030, 0x3030), @(0x303D, 0x303D), @(0x3297, 0x3297), @(0x3299, 0x3299),
    @(0xFE0E, 0xFE0F), @(0x200D, 0x200D), @(0x20E3, 0x20E3), @(0x1F000, 0x1FAFF), @(0x1FC00, 0x1FFFD),
    @(0xE0020, 0xE007F)
)
function Test-Emoji([int]$Point) {
    foreach ($p in $plages) { if ($Point -ge $p[0] -and $Point -le $p[1]) { return $true } }
    return $false
}
function Format-Point([int]$Point) { return ('U+{0:X4}' -f $Point) }

$extensionsUi = @('.ts', '.js', '.mjs', '.cjs', '.html', '.css', '.json', '.svg')
$fichiers = New-Object System.Collections.Generic.List[System.IO.FileInfo]
$ui = Join-Path $Racine 'ui'
if (Test-Path -LiteralPath $ui -PathType Container) {
    $pile = New-Object System.Collections.Generic.Stack[string]
    $pile.Push($ui)
    while ($pile.Count) {
        $dossier = $pile.Pop()
        foreach ($e in Get-ChildItem -LiteralPath $dossier -Force) {
            if ($e.PSIsContainer) {
                if ($e.Name -in @('node_modules', 'dist', '.git')) { continue }
                if ($e.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
                $pile.Push($e.FullName)
            } elseif ($extensionsUi -contains $e.Extension.ToLowerInvariant()) { $fichiers.Add($e) }
        }
    }
}
$textes = Join-Path $Racine 'jlvi-core\textes'
if (Test-Path -LiteralPath $textes -PathType Container) {
    foreach ($e in Get-ChildItem -LiteralPath $textes -Filter '*.json' -File) { $fichiers.Add($e) }
}
$conf = Join-Path $Racine 'jlvi-ui\tauri.conf.json'
if (Test-Path -LiteralPath $conf -PathType Leaf) { $fichiers.Add((Get-Item -LiteralPath $conf)) }

$utf8 = New-Object System.Text.UTF8Encoding($false, $false)
$reJs = New-Object regex '\\u\{([0-9A-Fa-f]{1,6})\}|\\u([dD][89abAB][0-9A-Fa-f]{2})\\u([dD][c-fC-F][0-9A-Fa-f]{2})|\\u([0-9A-Fa-f]{4})'
$reCss = New-Object regex '\\([0-9A-Fa-f]{1,6})'
$reHtml = New-Object regex '&#[xX]([0-9A-Fa-f]{1,6});|&#([0-9]{1,7});'

$nbFichiers = 0
foreach ($f in $fichiers) {
    $nbFichiers++
    $rel = $f.FullName.Substring($Racine.Length).TrimStart('\', '/').Replace('\', '/')
    $ext = $f.Extension.ToLowerInvariant()
    $lignes = $utf8.GetString([IO.File]::ReadAllBytes($f.FullName)) -split "`n"
    for ($n = 0; $n -lt $lignes.Count; $n++) {
        $ligne = $lignes[$n]
        # caracteres en clair (paires de substitution comprises)
        for ($i = 0; $i -lt $ligne.Length; $i++) {
            $c = $ligne[$i]
            $point = [int]$c
            if ([char]::IsHighSurrogate($c) -and $i + 1 -lt $ligne.Length -and [char]::IsLowSurrogate($ligne[$i + 1])) {
                $point = [char]::ConvertToUtf32($c, $ligne[$i + 1]); $i++
            }
            if (Test-Emoji $point) { $violations.Add(("EMOJI  {0}:{1} : {2} en clair" -f $rel, ($n + 1), (Format-Point $point))) }
        }
        # echappements
        $points = New-Object System.Collections.Generic.List[int]
        if ($ext -in @('.ts', '.js', '.mjs', '.cjs', '.json', '.html', '.svg')) {
            foreach ($m in $reJs.Matches($ligne)) {
                if ($m.Groups[1].Success) { $points.Add([Convert]::ToInt32($m.Groups[1].Value, 16)) }
                elseif ($m.Groups[2].Success) {
                    $points.Add([char]::ConvertToUtf32([char][Convert]::ToInt32($m.Groups[2].Value, 16), [char][Convert]::ToInt32($m.Groups[3].Value, 16)))
                } else { $points.Add([Convert]::ToInt32($m.Groups[4].Value, 16)) }
            }
        }
        if ($ext -eq '.css') { foreach ($m in $reCss.Matches($ligne)) { $points.Add([Convert]::ToInt32($m.Groups[1].Value, 16)) } }
        if ($ext -in @('.html', '.svg', '.ts', '.js')) {
            foreach ($m in $reHtml.Matches($ligne)) {
                if ($m.Groups[1].Success) { $points.Add([Convert]::ToInt32($m.Groups[1].Value, 16)) }
                else { $points.Add([int]$m.Groups[2].Value) }
            }
        }
        foreach ($p in $points) {
            if (Test-Emoji $p) { $violations.Add(("EMOJI  {0}:{1} : {2} en echappement" -f $rel, ($n + 1), (Format-Point $p))) }
        }
    }
}

# ----- DEMO -------------------------------------------------------------------------------------------------
foreach ($sous in @('ui\public', 'ui\dist')) {
    $d = Join-Path $Racine $sous
    if (-not (Test-Path -LiteralPath $d -PathType Container)) { continue }
    foreach ($e in Get-ChildItem -LiteralPath $d -Recurse -File -Force) {
        if ($e.Name -in @('faux-tauri.js', 'textes-demo.js')) {
            $violations.Add(("DEMO   {0} : fichier de demonstration dans la fenetre" -f $e.FullName.Substring($Racine.Length).TrimStart('\')))
        }
    }
}
foreach ($sous in @('ui\src', 'ui\public')) {
    $d = Join-Path $Racine $sous
    if (-not (Test-Path -LiteralPath $d -PathType Container)) { continue }
    foreach ($e in Get-ChildItem -LiteralPath $d -Recurse -File -Force) {
        if ($extensionsUi -notcontains $e.Extension.ToLowerInvariant()) { continue }
        $texte = $utf8.GetString([IO.File]::ReadAllBytes($e.FullName))
        if ($texte -match 'faux-tauri|__JLVI_DEMO|ui/demo|\.\./demo/') {
            $violations.Add(("DEMO   {0} : cite la demonstration ({1})" -f $e.FullName.Substring($Racine.Length).TrimStart('\'), $Matches[0]))
        }
    }
}

foreach ($v in $violations) { Write-Host $v }
if ($violations.Count) {
    Write-Host ("RESULTAT : {0} violation(s) dans {1} fichier(s) lus" -f $violations.Count, $nbFichiers)
    exit 1
}
Write-Host ("RESULTAT : aucun emoji, demonstration hors de la fenetre ({0} fichiers lus)" -f $nbFichiers)
exit 0
