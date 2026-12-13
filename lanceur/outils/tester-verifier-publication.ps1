# tester-verifier-publication.ps1 - verifier-publication.ps1 on throwaway git repositories (11/12, run 410).
# Checked: a clean repository passes; a fake game executable, a fake save under 7952987A/saves, a fake driver cache
# file, a zip and a large text file are each refused with their reason; an allowed glob turns one refusal into a listed
# exception; a bad branch name is an error (exit 2). Nothing outside %TEMP% is written.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-verifier-publication.ps1   exit 0: all pass
$ErrorActionPreference = 'Stop'
$outil = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'verifier-publication.ps1'
$echecs = New-Object System.Collections.Generic.List[string]
function Lancer([string]$depot, [string[]]$extra) {
    $sortie = & powershell -NoProfile -ExecutionPolicy Bypass -File $outil -Depot $depot @extra 2>&1 | Out-String
    return @{ Code = $LASTEXITCODE; Sortie = $sortie }
}
function Nouveau-Depot([string]$nom) {
    $d = Join-Path ([IO.Path]::GetTempPath()) ("jlvi-pub-$nom-" + [guid]::NewGuid().ToString('N').Substring(0, 6))
    New-Item -ItemType Directory -Force $d | Out-Null
    & git -C $d init -q 2>&1 | Out-Null
    return $d
}
function Valider([string]$d) {
    & git -C $d add -A 2>&1 | Out-Null
    & git -C $d -c user.name=t -c user.email=t@localhost commit -q -m t 2>&1 | Out-Null
}
$depots = @()
try {
    $propre = Nouveau-Depot 'propre'; $depots += $propre
    Set-Content -LiteralPath (Join-Path $propre 'README.md') -Value 'JLVI'
    New-Item -ItemType Directory -Force (Join-Path $propre 'src') | Out-Null
    Set-Content -LiteralPath (Join-Path $propre 'src\main.rs') -Value 'fn main() {}'
    Valider $propre
    $r = Lancer $propre @()
    if ($r.Code -ne 0) { $echecs.Add("depot propre : code $($r.Code) ($($r.Sortie.Trim()))") }

    $sale = Nouveau-Depot 'sale'; $depots += $sale
    Set-Content -LiteralPath (Join-Path $sale 'README.md') -Value 'JLVI'
    Set-Content -LiteralPath (Join-Path $sale 'game_scarlett_master.exe.txt') -Value 'pas un exe'
    [IO.File]::WriteAllBytes((Join-Path $sale 'game_scarlett_master.exe'), [byte[]](0x4D, 0x5A))
    New-Item -ItemType Directory -Force (Join-Path $sale 'data\7952987A\saves') | Out-Null
    Set-Content -LiteralPath (Join-Path $sale 'data\7952987A\saves\slot1.bin') -Value 'faux'
    New-Item -ItemType Directory -Force (Join-Path $sale 'DXCache') | Out-Null
    Set-Content -LiteralPath (Join-Path $sale 'DXCache\abc.nvph') -Value 'faux'
    [IO.File]::WriteAllBytes((Join-Path $sale 'paquet.zip'), [byte[]](0x50, 0x4B, 3, 4))
    Set-Content -LiteralPath (Join-Path $sale 'gros.txt') -Value ('x' * (6MB))
    Valider $sale
    $r = Lancer $sale @()
    if ($r.Code -ne 1) { $echecs.Add("depot sale : code $($r.Code), attendu 1") }
    foreach ($attendu in @('game_scarlett_master.exe : type interdit', 'executable du jeu', 'data/7952987A/saves/slot1.bin', 'DXCache/abc.nvph', 'paquet.zip : type interdit', 'gros.txt : ')) {
        if ($r.Sortie -notmatch [regex]::Escape($attendu)) { $echecs.Add("depot sale : '$attendu' non signale") }
    }
    if ($r.Sortie -match 'REFUSE : game_scarlett_master\.exe\.txt') { $echecs.Add('un .txt qui porte le nom du jeu en prefixe a ete refuse') }

    $r = Lancer $sale @('-Autoriser', 'gros.txt')
    if ($r.Sortie -notmatch 'exception autorisee : gros\.txt') { $echecs.Add('-Autoriser : gros.txt non liste en exception') }
    if ($r.Sortie -match 'REFUSE : gros\.txt') { $echecs.Add('-Autoriser : gros.txt encore refuse') }

    $r = Lancer $propre @('-Branche', 'branche-qui-n-existe-pas')
    if ($r.Code -ne 2) { $echecs.Add("branche inexistante : code $($r.Code), attendu 2") }
} finally {
    foreach ($d in $depots) { Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue }
}
foreach ($e in $echecs) { Write-Host "ECHEC : $e" }
if ($echecs.Count) { Write-Host "RESULTAT DU TEST : ECHEC ($($echecs.Count))"; exit 1 }
Write-Host 'RESULTAT DU TEST : OK'; exit 0
