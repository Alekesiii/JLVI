# tester-synchroniser-textes.ps1 - synchroniser-textes.ps1 sur des fichiers de textes d'essai, puis sur ceux du depot
# (jalon 213). Controle : deux fichiers synchronises donnent 0 ; une cle a traduire (avec la cle apres laquelle l'ajouter
# et son texte francais), une cle en trop et des parametres differents sont chacun listes, avec le code 1 ; un BOM, un
# JSON invalide, une cle en double, une valeur qui n'est pas un texte ou un fichier absent donnent 2 ; enfin fr.json et
# en.json du depot sont synchronises. Rien n'est ecrit hors de %TEMP%.
#   powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-synchroniser-textes.ps1   exit 0: all pass
$ErrorActionPreference = 'Stop'
$outil = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'synchroniser-textes.ps1'
$echecs = New-Object System.Collections.Generic.List[string]
$dossier = Join-Path ([IO.Path]::GetTempPath()) ('jlvi-synchro-' + [guid]::NewGuid().ToString('N').Substring(0, 6))
New-Item -ItemType Directory -Force $dossier | Out-Null
$sansBom = New-Object System.Text.UTF8Encoding($false)

function Write-Fichier([string]$nom, [string]$contenu, [switch]$Bom) {
    $chemin = Join-Path $dossier $nom
    $encodage = if ($Bom) { New-Object System.Text.UTF8Encoding($true) } else { $sansBom }
    [IO.File]::WriteAllText($chemin, $contenu, $encodage)
    return $chemin
}
function Invoke-Outil([string[]]$arguments) {
    $sortie = & powershell -NoProfile -ExecutionPolicy Bypass -File $outil @arguments 2>&1 | Out-String
    return @{ Code = $LASTEXITCODE; Sortie = $sortie }
}
function Test-Cas([string]$nom, [hashtable]$r, [int]$code, [string[]]$motifs) {
    if ($r.Code -ne $code) { $echecs.Add("$nom : code $($r.Code), attendu $code ($($r.Sortie.Trim()))"); return }
    foreach ($m in $motifs) {
        if ($r.Sortie -notmatch $m) { $echecs.Add("$nom : '$m' absent de la sortie ($($r.Sortie.Trim()))") }
    }
}

try {
    $fr = Write-Fichier 'fr.json' "{`n  `"a.un`": `"Un {x}`",`n  `"a.deux`": `"Deux {x} et {y}`",`n  `"a.trois`": `"Trois`"`n}`n"

    # 1. Synchronises : meme ensemble de cles et memes parametres, meme si l'ordre ou la place des parametres change.
    $en = Write-Fichier 'en-ok.json' "{`n  `"a.un`": `"{x} one`",`n  `"a.trois`": `"Three`",`n  `"a.deux`": `"Two {y} and {x}`"`n}`n"
    Test-Cas 'synchronises' (Invoke-Outil @('-Reference', $fr, '-Traduction', $en)) 0 @('RESULTAT : synchronises \(3 cles\)')

    # 2. Cles a traduire : listees avec leur place et leur texte de reference.
    $en = Write-Fichier 'en-manque.json' "{`n  `"a.trois`": `"Three`"`n}`n"
    Test-Cas 'cles a traduire' (Invoke-Outil @('-Reference', $fr, '-Traduction', $en)) 1 @(
        '- a\.un \(en t.te du fichier\) : Un \{x\}',
        '- a\.deux \(en t.te du fichier\) : Deux \{x\} et \{y\}',
        '2 cle\(s\) a traduire, 0 en trop, 0 parametre')
    $en = Write-Fichier 'en-manque-milieu.json' "{`n  `"a.un`": `"One {x}`",`n  `"a.trois`": `"Three`"`n}`n"
    Test-Cas 'cle a traduire au milieu' (Invoke-Outil @('-Reference', $fr, '-Traduction', $en)) 1 @(
        '- a\.deux \(apr.s a\.un\) : Deux \{x\} et \{y\}', 'RESULTAT : 1 ecart')

    # 3. Cle en trop et parametres differents.
    $en = Write-Fichier 'en-trop.json' "{`n  `"a.un`": `"One {z}`",`n  `"a.deux`": `"Two {x} and {y}`",`n  `"a.trois`": `"Three {x}`",`n  `"a.quatre`": `"Four`"`n}`n"
    Test-Cas 'en trop et parametres' (Invoke-Outil @('-Reference', $fr, '-Traduction', $en)) 1 @(
        '(?m)^  - a\.quatre\s*$',
        '- a\.un : fr\.json \{x\} ; en-trop\.json \{z\}',
        '- a\.trois : fr\.json \(aucun\) ; en-trop\.json \{x\}',
        '3 ecart\(s\) : 0 cle\(s\) a traduire, 1 en trop, 2 parametre')

    # 4. Fichiers illisibles : code 2, rien n'est compare.
    $en = Write-Fichier 'en-bom.json' "{`n  `"a.un`": `"One {x}`"`n}`n" -Bom
    Test-Cas 'BOM' (Invoke-Outil @('-Reference', $fr, '-Traduction', $en)) 2 @('BOM', 'fichier illisible')
    $en = Write-Fichier 'en-casse.json' "{`n  `"a.un`": `"One {x}`",`n}`n"
    Test-Cas 'JSON invalide' (Invoke-Outil @('-Reference', $fr, '-Traduction', $en)) 2 @('JSON valide')
    $en = Write-Fichier 'en-double.json' "{`n  `"a.un`": `"One {x}`",`n  `"a.un`": `"Uno {x}`"`n}`n"
    Test-Cas 'cle en double' (Invoke-Outil @('-Reference', $fr, '-Traduction', $en)) 2 @('en double : a\.un')
    $en = Write-Fichier 'en-nombre.json' "{`n  `"a.un`": 1`n}`n"
    Test-Cas 'valeur non texte' (Invoke-Outil @('-Reference', $fr, '-Traduction', $en)) 2 @('a\.un')
    Test-Cas 'fichier absent' (Invoke-Outil @('-Reference', $fr, '-Traduction', (Join-Path $dossier 'absent.json'))) 2 @('introuvable')

    # 5. Par defaut, fr.json et en.json du depot : ils doivent etre synchronises.
    Test-Cas 'textes du depot' (Invoke-Outil @()) 0 @('fr\.json -> .*en\.json', 'RESULTAT : synchronises')
} finally {
    Remove-Item -LiteralPath $dossier -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($e in $echecs) { Write-Host "ECHEC : $e" }
if ($echecs.Count) { Write-Host "RESULTAT DU TEST : ECHEC ($($echecs.Count))"; exit 1 }
Write-Host 'RESULTAT DU TEST : OK'; exit 0
