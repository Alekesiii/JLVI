# tester-verifier-interface.ps1 - acceptance test of verifier-interface.ps1 (no emoji in the interface or in the
# texts, demonstration kept out of the built window). The repository itself must pass; then, in test repositories
# under %TEMP%, each form of emoji (in clear, \u, \u{...}, pair, CSS, HTML entity, lone selector) and each leak of the
# demonstration must be refused, and an ordinary French text accepted. No emoji is written in clear in this script:
# they are built from their code point.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-verifier-interface.ps1     exit 0: all pass
param([string]$Outils = (Split-Path -Parent $MyInvocation.MyCommand.Path))
$ErrorActionPreference = 'Stop'
$verifier = Join-Path $Outils 'verifier-interface.ps1'
$echecs = New-Object System.Collections.Generic.List[string]
$utf8 = New-Object System.Text.UTF8Encoding($false)

function Invoke-Verifier([string]$Racine) {
    $sortie = & powershell -NoProfile -ExecutionPolicy Bypass -File $verifier -Racine $Racine 2>&1 | Out-String
    return @{ Code = $LASTEXITCODE; Sortie = $sortie }
}

function New-Depot([hashtable]$Fichiers) {
    $d = Join-Path $env:TEMP ('jlvi-test-interface-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
    foreach ($rel in $Fichiers.Keys) {
        $p = Join-Path $d $rel
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $p) | Out-Null
        [IO.File]::WriteAllText($p, $Fichiers[$rel], $utf8)
    }
    return $d
}

$manette = [char]::ConvertFromUtf32(0x1F3AE)
$coche = [string][char]0x2714
$vs16 = [string][char]0xFE0F
$bs = [string][char]0x5C
$propre = 'export const texte = "' + [char]0x00C9 + 't' + [char]0x00E9 + ' ' + [char]0x00AB + ' bien ' + [char]0x00BB + ' ' + [char]0x2192 + ' ' + [char]0x00A9 + ' ' + [char]0x2122 + ' ' + [char]0x2014 + ' ' + [char]0x2026 + '";' + "`n"

# 1. le depot lui-meme
$r = Invoke-Verifier (Split-Path -Parent $Outils)
if ($r.Code -ne 0) { $echecs.Add("depot : code $($r.Code), attendu 0 ($($r.Sortie.Trim()))") } else { Write-Host 'ok : le depot passe' }

# 2. chaque forme refusee : (nom, fichiers, motif attendu dans la sortie)
$refus = @(
    @('emoji en clair dans ui\src', @{ 'ui\src\a.ts' = "// $manette`nexport {};`n" }, 'EMOJI  ui/src/a.ts:1 : U\+1F3AE en clair'),
    @('coche en clair dans un texte', @{ 'jlvi-core\textes\fr.json' = "{`n  `"app.ok`": `"$coche pret`"`n}`n" }, 'EMOJI  jlvi-core/textes/fr.json:2 : U\+2714 en clair'),
    @('echappement u2714 dans un texte JSON', @{ 'jlvi-core\textes\en.json' = "{ `"app.ok`": `"" + $bs + "u2714 ready`" }`n" }, 'U\+2714 en echappement'),
    @('\u{1F525} dans ui\src', @{ 'ui\src\b.ts' = "export const f = `"\u{1F525}`";`n" }, 'U\+1F525 en echappement'),
    @('paire de substitution uD83D uDE00 dans ui\src', @{ 'ui\src\c.ts' = "export const s = `"" + $bs + "uD83D" + $bs + "uDE00`";`n" }, 'U\+1F600 en echappement'),
    @('\2714 dans une feuille CSS', @{ 'ui\public\style.css' = ".ok::before { content: `"\2714\FE0E`"; }`n" }, 'U\+2714 en echappement'),
    @('entite HTML &#x1F680;', @{ 'ui\public\index.html' = "<p>&#x1F680; go</p>`n" }, 'U\+1F680 en echappement'),
    @('entite HTML decimale &#9888;', @{ 'ui\public\page.html' = "<p>&#9888; attention</p>`n" }, 'U\+26A0 en echappement'),
    @('selecteur U+FE0F seul', @{ 'ui\src\d.ts' = "export const k = `"1$vs16`";`n" }, 'U\+FE0F en clair'),
    @('emoji dans le titre de la fenetre', @{ 'jlvi-ui\tauri.conf.json' = "{ `"productName`": `"JLVI $manette`" }`n" }, 'jlvi-ui/tauri.conf.json:1'),
    @('demo copiee dans ui\public', @{ 'ui\public\faux-tauri.js' = "window.x = 1;`n" }, 'DEMO   ui\\public\\faux-tauri.js'),
    @('demo dans ui\dist', @{ 'ui\dist\textes-demo.js' = "window.x = 1;`n" }, 'DEMO   ui\\dist\\textes-demo.js'),
    @('demo importee par ui\src', @{ 'ui\src\e.ts' = "import `"../demo/faux-tauri.js`";`n" }, 'DEMO   ui\\src\\e.ts : cite la demonstration')
)
foreach ($cas in $refus) {
    $d = New-Depot $cas[1]
    try {
        $r = Invoke-Verifier $d
        if ($r.Code -ne 1) { $echecs.Add("$($cas[0]) : code $($r.Code), attendu 1") }
        elseif ($r.Sortie -notmatch $cas[2]) { $echecs.Add("$($cas[0]) : sortie sans [$($cas[2])] ($($r.Sortie.Trim()))") }
        else { Write-Host "ok : refuse, $($cas[0])" }
    } finally { Remove-Item -LiteralPath $d -Recurse -Force }
}

# 3. un texte francais ordinaire, des fleches et des signes typographiques, une espace insecable en CSS : accepte
$d = New-Depot @{
    'ui\src\ok.ts' = $propre
    'ui\public\style.css' = ".a::after { content: `"\00a0`"; }`n"
    'jlvi-core\textes\fr.json' = "{ `"app.nom`": `"JLVI`", `"app.espace`": `"a" + $bs + "u00a0:`" }`n"
    'ui\node_modules\x\index.js' = "// $manette (dependance : non lue)`n"
}
try {
    $r = Invoke-Verifier $d
    if ($r.Code -ne 0) { $echecs.Add("texte ordinaire : code $($r.Code), attendu 0 ($($r.Sortie.Trim()))") } else { Write-Host 'ok : texte ordinaire accepte, node_modules ignore' }
} finally { Remove-Item -LiteralPath $d -Recurse -Force }

foreach ($e in $echecs) { Write-Host "ECHEC : $e" }
if ($echecs.Count) { Write-Host "RESULTAT : ECHEC ($($echecs.Count))"; exit 1 }
Write-Host "RESULTAT : tout passe ($($refus.Count) refus, 1 acceptation, le depot)"; exit 0
