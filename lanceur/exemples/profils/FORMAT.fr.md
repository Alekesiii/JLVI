# Format des profils JLVI (version 1)

[English](FORMAT.md) · **Français** · [Guide des profils](../../docs/fr/profils.md)

> Traduction française. La version de référence est [FORMAT.md](FORMAT.md), en anglais.

Un profil est un fichier JSON `<nom>.json`. JLVI les range dans `<racine>\profils\` ; ce dossier-ci contient les
exemples. Le fichier est en UTF-8 **sans BOM**, en JSON strict (pas de commentaire ni de virgule finale).

Le profil décrit **exactement** ce qui est lancé : le paquet et son empreinte, le dossier du jeu, la copie des
sauvegardes, le cache, le dossier de travail, les variables d'environnement et les arguments. Il est contrôlé par
`outils\tester-profils.ps1` (voir la fin de ce document).

> **Attention : un profil reçu d'un tiers lance le programme qu'il désigne.** Ajouter à `profils\` le profil de
> quelqu'un d'autre revient à exécuter, avec tes droits, l'exe que nomme son champ `paquet` (`paquet.dossier` et
> `paquet.exe`), et à lui confier les dossiers qu'il cite. JLVI vérifie l'empreinte SHA-256 de cet exe, mais
> l'empreinte attendue vient du même profil : elle prouve que l'exe n'a pas changé, pas qu'il est sûr. N'utilise que
> des profils dont tu connais l'auteur, relis `paquet`, `variables`, `arguments` et `code_tiers` avant la première
> partie, et ne lance qu'un paquet que tu as obtenu toi-même d'une source de confiance.

## Jetons

Certains textes acceptent des jetons entre accolades, remplacés au lancement. Tout autre jeton, ou une accolade
seule, rend le profil invalide.

| Jeton | Valeur | Permis dans |
|---|---|---|
| `{paquet}` | `paquet.dossier` | `cache`, `dossier_de_travail`, `variables`, `arguments` |
| `{jeu}` | dossier du jeu (champ `jeu`, sinon `game-dir.txt` du paquet) | `variables`, `arguments` |
| `{donnees}` | `donnees` | `variables`, `arguments` |
| `{cache}` | `cache`, une fois ses propres jetons remplacés | `variables`, `arguments` |
| `{racine}` | racine des données de JLVI, par exemple `%LOCALAPPDATA%\JLVI` | début de `donnees`, `cache`, `dossier_de_travail` ; `variables`, `arguments` |
| `{nom}` | `nom` | dans `donnees`, `cache`, `dossier_de_travail` ; `variables`, `arguments` |
| `{travail}` | `{racine}\travail\{nom}` | `dossier_de_travail`, `variables`, `arguments` |

Un chemin modèle commence soit par une lettre de lecteur (`D:\…`), soit par `{racine}`, `{paquet}` ou `{travail}`
selon le champ.

## Champs du profil

| Champ | Type | Obligatoire | Signification |
|---|---|---|---|
| `format` | entier | oui | Version du format. Vaut `1`. |
| `nom` | texte | oui | Identifiant court : 1 à 32 caractères parmi les lettres sans accent, les chiffres, `-` et `_`, le premier étant une lettre ou un chiffre, et jamais un nom réservé de Windows (`CON`, `PRN`, `AUX`, `NUL`, `COM0` à `COM9`, `LPT0` à `LPT9`, toutes casses). `profil_par_defaut` de `jlvi.json` suit la même règle. Il est égal au nom du fichier sans `.json` (casse ignorée) et unique. Il sert dans les chemins (`{nom}`) et dans `parties.csv`. |
| `libelle` | texte | oui | Nom affiché dans l'interface. |
| `origine` | texte | non | D'où vient le profil (script, réglages, date de lecture). |
| `paquet` | objet | oui | Le paquet de la couche : voir le tableau suivant. |
| `jeu` | chemin absolu | non | Dossier du jeu. S'il est absent, JLVI lit la première ligne de `game-dir.txt` dans le dossier du paquet (BOM accepté, espaces retirés), comme les scripts actuels. |
| `donnees` | chemin absolu, ou `{racine}\…` | oui | Copie des sauvegardes sur laquelle joue le profil. Elle devient `LARP_DATA_DIR`. Elle ne peut pas être égale à un dossier interdit, ni se trouver dedans, ni le contenir (S1). Les dossiers interdits sont : le dossier du jeu, les vraies sauvegardes, `source_des_sauvegardes`, `dossiers_proteges`, le paquet, `%LOCALAPPDATA%\larp`, `%LOCALAPPDATA%\victory`, `%APPDATA%\app.skuza.vodka` et le dossier `UserData` à la racine de chaque disque (`C:\UserData`, `D:\UserData`…). Deux profils n'ont jamais la même copie. |
| `source_des_sauvegardes` | chemin absolu | oui | Dossier d'où vient la copie. Il est protégé automatiquement : JLVI le lit pour l'import, puis n'y écrit jamais. |
| `dossiers_proteges` | liste de chemins absolus | non | Dossiers protégés propres au profil. Ils s'ajoutent à la liste commune de `jlvi.json`, par exemple les vraies sauvegardes quand la source est une autre copie. |
| `cache` | chemin absolu, `{racine}\…` ou `{paquet}\…` | oui | Cache des shaders. Il devient `LARP_CACHE_DIR`. Il ne peut se trouver ni dans le dossier du jeu, ni dans un dossier de sauvegardes, et ne recouvre pas `donnees`. `{paquet}\cache` reproduit les lanceurs actuels. Un profil créé par JLVI utilise `{racine}\cache\{nom}-<16 premiers caractères de l'empreinte>`, rempli par copie explicite (S6, S7). |
| `dossier_de_travail` | `{travail}`, `{paquet}`, `{racine}\…` ou chemin absolu | non, par défaut `{travail}` | Dossier courant du processus de la couche. Il ne peut pas être dans le dossier du jeu. `{paquet}` reproduit `jouer-g7-keep.ps1` (`Set-Location` dans le paquet ; voir le point 1 de l'annexe C). |
| `prereglage` | texte | non, par défaut `personnalise` | Préréglage de l'annexe A auquel correspondent les variables et les arguments : `leger`, `net`, `qualite`, `sans-generation` ou `personnalise`. En v1, c'est une indication : le lancement suit `variables` et `arguments`. |
| `pipelines_minimum` | entier positif ou nul | non, par défaut `50000` | Seuil du contrôle « shaders prêts » (§4.1) : nombre minimal de fichiers dans le dossier `cache\pipelines\blobs-*` le plus récent. `0` désactive le contrôle. Un paquet mémorisé chaud pour le pilote NVIDIA actuel (`<racine>\shaders-chauds.json`, écrit après une partie qui a refait toute sa file, jalon 201) passe le contrôle quel que soit ce nombre ; un autre exe ou un autre pilote rend cette mémoire caduque. |
| `prefixe_journal` | texte | non, par défaut le `nom` | Début du nom des journaux : `<préfixe>-AAAAMMJJ-HHMMSS.log`, 1 à 64 caractères comme `nom` (jamais un nom réservé de Windows). G7, H2, H4 et H6 gardent celui des scripts (`jouer-g7-keep`…) pour que `parties.csv` reste continu. |
| `variables` | objet, noms et valeurs en texte | oui | Variables d'environnement posées par le profil, dans l'ordre du fichier. Les noms commencent par `LARP_`, `VICTORY_` ou `MINIVI_`, en majuscules. Les valeurs sont toujours entre guillemets, et les jetons y sont permis. `LARP_DATA_DIR` doit valoir `{donnees}`, et `LARP_CACHE_DIR` doit valoir `{cache}` : les deux sont obligatoires (S6). `LARP_MNK_BINDINGS`, s'il est présent, est sous `{donnees}\`. `LARP_NO_MODS`, s'il est présent, vaut `1`. Sans `code_tiers`, ces variables sont interdites : `LARP_MODS_DIR`, `LARP_MFG_UNLOCKER`, `LARP_DLSS_INT8`, `LARP_DLSS_INT8_DIR` et `LARP_WEATHER_FIX` (S5). |
| `arguments` | liste de textes | oui | Arguments de l'exe, un par élément, **sans guillemets** : JLVI s'occupe de la citation. Les scripts entourent le chemin du jeu de guillemets parce que `Start-Process` joint la liste par des espaces. La liste commence par `run` puis `{jeu}\game_scarlett_master.exe`. Elle contient `--execute` et `--console series-s` ou `--console series-x`. |
| `code_tiers` | booléen | non, par défaut `false` | `true` autorise les variables de code tiers. L'interface marque alors le profil « modifié : code tiers » (S5). |
| `notes` | liste de textes | non | Remarques affichées dans la fiche du profil. |

Tout champ absent de ce tableau rend le profil invalide, pour qu'une faute de frappe (`donees`) ne passe pas
inaperçue.

### Champs de `paquet`

| Champ | Type | Obligatoire | Signification |
|---|---|---|---|
| `dossier` | chemin absolu | oui | Dossier du paquet. JLVI l'ouvre en lecture seule (S7). |
| `exe` | chemin relatif au paquet, finissant par `.exe` | oui | Exe de la couche, par exemple `bin\larp.exe`. |
| `famille` | texte | oui | `larp`, `vodka`, `jlvi` ou `minixs`. La famille décide des réglages par défaut (annexe B) et des interdits : par exemple, ne jamais appeler la sous-commande `nvprofile` d'un exe de la famille `vodka`. |
| `sha256_debut` | 16 caractères hexadécimaux minuscules | oui | Début attendu de l'empreinte SHA-256 de l'exe, comme dans les scripts actuels. |
| `sha256` | 64 caractères hexadécimaux minuscules | non pour lire le profil, **oui pour jouer** | Empreinte complète, relevée à l'enregistrement du paquet. Elle doit commencer par `sha256_debut`. S10 la compare avant chaque partie, sur l'exe ouvert et verrouillé qui sera lancé. Sans elle, l'essai à blanc avertit et `jouer` refuse : 16 caractères ne suffisent pas à reconnaître un exe. |
| `options_connues` | liste de textes | non | Variables (`LARP_…`) ou options de ligne de commande (`--…`) que le paquet accepte, et que l'interface peut proposer de changer (§2, point 31). |
| `dll_attendues` | liste de noms de fichiers `.dll` | non | DLL présentes à côté de l'exe lors de l'enregistrement. Toute autre DLL à cet endroit bloque le lancement (S5). Si la liste est absente, JLVI la relève à l'enregistrement. Elle s'ajoute à l'enregistrement du paquet (`jlvi-launcher.exe enregistrer-paquet`, `<racine>\paquets-enregistres\<nom>.json`), qui relève l'empreinte de tous les exe et DLL du paquet, sous-dossiers compris, et que `jouer` exige. |

## Ce que JLVI fait au lancement, en plus du profil

D'après S5, S6 et l'annexe B du cahier des charges :
- il efface tous les `LARP_*`, `VICTORY_*` et `MINIVI_*` hérités, casse ignorée comme Windows, puis pose
  `variables` dans l'ordre ;
- il ajoute `LARP_NO_MODS=1` s'il manque, ainsi que `LARP_ULTRAWIDE=0` pour les couches de base vodka (familles
  `vodka` et `jlvi`). `LARP_DATA_DIR` et `LARP_CACHE_DIR` valent toujours les chemins de `donnees` et `cache` : une
  autre valeur est refusée, une absence est complétée. L'essai à blanc montre ces ajouts à part, sous « ajouts de
  JLVI » ;
- si le profil a ses touches propres dans JLVI (`<racine>\touches\<PROFIL>.ini`, page Touches ou
  `jlvi-launcher.exe touches`), il pose `LARP_MNK_BINDINGS` sur le chemin final de ce fichier, tenue par JLVI : une
  valeur du profil est remplacée. Sinon, il la pose seulement si le profil la demande, et seulement sous
  `{donnees}\` : sans elle, la couche garde son emplacement par défaut, comme avec les scripts ;
- pour une couche qui les lit (noms trouvés dans son exe, en lecture seule), il ajoute `LARP_FOV=0` quand aucune vue
  `LARP_FOV_*` n'est posée, `LARP_LAUNCHER_SYNC=1` si le profil ne la pose pas, et `LARP_F10_SYNC_PATH` sur
  `<racine>\f10-sync\<PROFIL>.json`, tenue par JLVI (une valeur du profil est remplacée) ; `LARP_GAMEPAD_HIDE_CURSOR`
  suit `LARP_HIDE_PAD_CURSOR` ; un `LARP_SCREENSHOT_DIR` dans le dossier du jeu ou du paquet est refusé ;
- il refuse une variable de code tiers sans `code_tiers`, et `LARP_NO_MODS` différent de `1` sans `code_tiers` ;
- un réglage demandé en plus du profil (préréglage, interface) ne passe que s'il figure dans
  `paquet.options_connues` ; il ne peut changer ni `LARP_DATA_DIR`, ni `LARP_CACHE_DIR`, ni `LARP_NO_MODS`, ni
  `LARP_MNK_BINDINGS`. Une variable remplace la valeur du profil à sa place, ou s'ajoute après les variables du
  profil ; une option `--…` remplace sa valeur, ou s'insère juste avant `--` ;
- il résout le chemin final de chaque dossier, jonctions comprises (T11), avant de le comparer aux dossiers
  interdits ;
- il passe chaque valeur telle quelle, sans jamais l'évaluer (S12) ;
- il vérifie la marque de famille `.jlvi-famille` de la copie `donnees` : une copie d'une autre famille est refusée.
  Une copie **sans marque** (faite avant JLVI, par exemple `play-g7-data` des scripts) doit d'abord avoir la forme
  d'une copie des sauvegardes de ce jeu : un vrai dossier, sans lien ni jonction, qui contient le dossier du titre
  `7952987A`. Sinon le lancement est refusé et rien n'y est écrit. Si oui, l'instantané est pris d'abord (copie sous
  la racine), puis la marque de la famille du paquet est posée par écriture atomique : seul `.jlvi-famille` est
  ajouté, aucun fichier de sauvegarde n'est ouvert en écriture, déplacé ni supprimé.

**Écart voulu avec `jouer-g7-keep.ps1` (tranché par T15).** La comparaison porte sur `variables` et `arguments`.
Le script ne pose pas `LARP_NO_MODS` : les variables de G7, H2, H4 et H6 sont celles du script, dans le même ordre,
avec **une seule ligne de plus à la fin, `LARP_NO_MODS=1`** (S5). `LARP_MNK_BINDINGS` n'est pas ajoutée, pour rester
identique au script. Les arguments sont identiques : le script entoure le chemin du jeu de guillemets parce que
`Start-Process` joint la liste par des espaces, et Windows les retire en relisant la ligne de commande. Le script
efface seulement `LARP_*` hérités ; JLVI efface aussi `VICTORY_*` et `MINIVI_*`. Test doré :
`jlvi-core\src\environnement.rs`, test `g7_donne_exactement_les_variables_et_les_arguments_du_script`.

## Les six profils d'exemple

| Fichier | Paquet | Exe et empreinte | Sauvegardes (`donnees`) | Source de la copie | Particularités |
|---|---|---|---|---|---|
| `g7.json` | `D:\JLVI\paquets\v1.2.6rc2-i2289-lodkey-3844-4630\Larp` | `bin\larp.exe`, `9914372c572606bd…` | `D:\JLVI\paquets\play-g7-data` | `D:\JLVI\paquets\v1.2.3\Larp\data` | Identique à `jouer-g7-keep.ps1 -Paquet G7` |
| `h2.json` | `D:\JLVI\paquets\v1.3.1rc3-i2289-lodkey-4630\Larp` | `bin\larp.exe`, `205ff7bf389d09f2…` | `D:\JLVI\paquets\play-h2-data` | idem | Identique à `-Paquet H2` ; même cache physique que H4 |
| `h4.json` | `D:\JLVI\paquets\v1.3.1rc4-i2289-4630\Larp` | `bin\larp.exe`, `774b46075f97f818…` | `D:\JLVI\paquets\play-h4-data` | idem | Identique à `-Paquet H4` ; même cache physique que H2 |
| `h6.json` | `D:\JLVI\paquets\v1.3.1main-i2289-4630\Larp` | `bin\larp.exe`, `45fd14abb162a73f…` | `D:\JLVI\paquets\play-h6-data` | idem | Identique à `-Paquet H6` |
| `fpl-leger.json` | `C:\Games\XboxTitle` (pack Frame Pacing Lab) | `bin\larp-111-nvidia-memfix.exe`, `906158d40c5a1a03…` | `D:\JLVI\paquets\play-fpl-data` (à créer par copie) | `C:\Games\XboxTitle\data` | Variables et arguments de `jouer-fpl-leger.ps1` (réglages par défaut), sauf les sauvegardes et le cache, déplacés vers des copies (`D:\JLVI\paquets\play-fpl-cache`). Dossier de travail `{travail}`, jamais le pack. |
| `vodka.json` | `D:\JLVI\paquets\vodka-0.5.5\Larp` | `bin\larp.exe` (vodka.exe renommé), `19043e468089703b…` | `D:\JLVI\paquets\play-vodka-data` | `D:\JLVI\paquets\play-g7-data` | Famille `vodka`. `bin\streamline` n'existe pas encore dans le paquet. `pipelines_minimum` vaut 0 : le cache vodka range ses pipelines dans `pipelines\blobs`, sans clé ni pilote. |

Les empreintes complètes ont été relevées le 11/12/2026, en lecture seule, et elles commencent toutes par le début
attendu (celle de vodka est aussi celle de son `BUILD.txt`).

Les chemins des exemples sont génériques : `D:\JLVI\paquets\…` pour les paquets et les copies des sauvegardes,
`C:\Games\XboxTitle` pour le dossier du jeu (où est installé le pack Frame Pacing Lab), `C:\Caches\…` dans les notes. Sur
un autre PC, remplacer ces racines par les siennes. `outils\tester-profils.ps1` relie chaque racine générique à la
racine réelle des scripts de référence (voir « Contrôle »).

## Écarts avec l'exemple du §5.5 du cahier des charges

- `sha256_debut` (16 caractères, comme les scripts) s'ajoute à `sha256` (64 caractères).
- `variables` et `arguments` explicites remplacent `console`, `images_par_seconde`, `budget_flux_mo` et `intro`.
  Il n'y a ainsi qu'une seule source de vérité, et le test doré de T15 se lit directement dans le profil. L'interface
  déduit la console de `--console` et les images par seconde de `LARP_FRAME_RATE`.
- `nom` est un identifiant sans espace (`G7`), et `libelle` le texte affiché.
- Pour rester identiques aux scripts, les exemples G7, H2, H4, H6 et VODKA gardent le cache dans le paquet. G7, H2,
  H4 et H6 gardent aussi leur dossier de travail dans le paquet. S6 et S7 demandent mieux : c'est à l'import (T12,
  T14) de proposer la copie du cache.
- Les fichiers sont nommés en minuscules (`g7.json`…), comme le demande la tâche T02, au lieu de `G7.json` (§5.3).

## Contrôle

```
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-profils.ps1
```

Le script lit seulement. Il n'exécute pas les scripts de référence : il les analyse avec l'analyseur syntaxique de
PowerShell. Il vérifie que :
- chaque profil est en UTF-8 sans BOM, passe `ConvertFrom-Json`, a ses champs obligatoires, aucun champ inconnu et
  des types justes ;
- aucun dossier de données n'est égal à un dossier interdit, ne se trouve dedans ni ne le contient. La comparaison
  porte sur le texte, puis sur le chemin réel des dossiers qui existent. Le cache et le dossier de travail ne sont
  pas dans le dossier du jeu ;
- G7, H2, H4 et H6 ont exactement les variables (noms, valeurs, ordre) et les arguments de `jouer-g7-keep.ps1`,
  ainsi que son paquet, son exe, son empreinte, sa copie des sauvegardes, son seuil, son préfixe de journal et son
  dossier de travail ;
- FPL-leger a les variables et les arguments de `jouer-fpl-leger.ps1`, sauf `LARP_DATA_DIR` et `LARP_CACHE_DIR`, qui
  mènent à des copies.

Avant ces contrôles, chaque racine générique des exemples est remplacée par la racine réelle de ce PC : celle que
donne `-Correspondances 'exemple=réel'`, sinon celle que le script déduit de la fin commune entre la source des
sauvegardes de G7, H2, H4, H6 et le `-RealData` de `jouer-g7-keep.ps1`, puis entre le paquet de FPL-leger et le
`-Pack` de `jouer-fpl-leger.ps1`. La même correspondance vaut pour tous les champs de tous les profils.

La comparaison aux scripts a trois parties :
- **contre les scripts de ce PC**, quand ils sont là. Absents de leur emplacement par défaut (clone public), elle est
  annoncée `[saut] … sautée : référence absente (…)` et comptée, jamais réussie en silence. Donnés par `-ScriptG7`,
  `-ScriptFpl`, `$env:JLVI_JOUER_G7` ou `$env:JLVI_JOUER_FPL` mais absents, c'est un échec ;
- **contre la référence figée** `tests\donnees\profils\scripts-de-reference.json` : les mêmes valeurs, lues dans les
  scripts, avec les racines des exemples. Elle tourne partout, aussi sur un clone qui n'a pas les scripts ;
- **fidélité de la référence figée** : quand les scripts sont là, ce qu'ils donnent (racines réelles remplacées par
  celles des exemples) doit être exactement la référence figée. Si un script change volontairement, la réécrire avec
  `outils\tester-profils.ps1 -EcrireReference tests\donnees\profils\scripts-de-reference.json`, qui refuse tout texte
  contenant encore un chemin, un nom d'utilisateur ou un nom de machine de ce PC, puis relire la différence.

Sans correspondance (clone sans les scripts), le dossier du jeu et les vraies sauvegardes de la référence figée
(`C:\Games\XboxTitle`, `D:\JLVI\paquets\v1.2.3\Larp\data`) s'ajoutent aux dossiers interdits.

La sortie vaut 0 si tout ce qui a tourné passe (comparaisons sautées comprises, comptées dans le bilan), 1 sinon. Les
paramètres `-Dossier`, `-ScriptG7`, `-ScriptFpl`, `-DossierJeu`, `-VraiesSauvegardes`, `-Correspondances` et
`-ReferenceFigee` permettent de le lancer sur une copie des profils. Par défaut, les scripts de référence sont
cherchés dans le dossier des auteurs sous `%USERPROFILE%` (voir le script) ; ailleurs, donne-les explicitement, par
paramètre ou par variable.
