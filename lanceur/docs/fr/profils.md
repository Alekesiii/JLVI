# Guide des profils

[English](../profiles.md) · **Français** · [Retour au README](../../README.fr.md)

> Traduction française. La version de référence est le [guide en anglais](../profiles.md).

Un **profil** dit exactement ce que JLVI lance : le paquet de la couche et son empreinte, le dossier du jeu, la copie
des sauvegardes, le cache des shaders, le dossier de travail, les variables d'environnement et les arguments. Rien
d'autre n'est lancé.

Ce guide explique comment écrire un profil pas à pas. La référence complète, champ par champ, est
[exemples/profils/FORMAT.fr.md](../../exemples/profils/FORMAT.fr.md).

## Sommaire

- [Où vont les profils](#où-vont-les-profils)
- [Les réglages de JLVI (jlvi.json)](#les-réglages-de-jlvi-jlvijson)
- [Un profil complet](#un-profil-complet)
- [Champ par champ](#champ-par-champ)
- [Les jetons](#les-jetons)
- [Ce que JLVI ajoute au lancement](#ce-que-jlvi-ajoute-au-lancement)
- [Recettes](#recettes)
- [Tu viens d'un autre lanceur](#tu-viens-dun-autre-lanceur)
- [Vérifier un profil](#vérifier-un-profil)
- [Changer les réglages sans éditer les fichiers](#changer-les-réglages-sans-éditer-les-fichiers)
- [Les exemples du dépôt](#les-exemples-du-dépôt)

## Où vont les profils

- Un profil est un fichier `<nom>.json` dans `<racine>\profils\`. La racine est `%LOCALAPPDATA%\JLVI` par défaut.
- Le fichier est en **UTF-8 sans BOM**, en **JSON strict** : ni commentaire, ni virgule après le dernier élément.
  Dans une chaîne JSON, chaque `\` d'un chemin s'écrit `\\`.
- Le nom du fichier, sans `.json`, est égal au champ `nom` (casse ignorée).
- Un champ inconnu rend le profil invalide, pour qu'une faute de frappe (`donees`) ne passe pas inaperçue.

```powershell
.\jlvi-launcher.exe profils
```

liste les profils valides (le profil par défaut est marqué), puis les fichiers refusés avec leur raison.

> **Attention : un profil reçu d'un tiers lance le programme qu'il désigne.** Ajouter à `profils\` le profil de
> quelqu'un d'autre revient à exécuter, avec tes droits, l'exe que nomme son champ `paquet` (`paquet.dossier` et
> `paquet.exe`), et à lui confier les dossiers qu'il cite. JLVI vérifie l'empreinte SHA-256 de cet exe, mais
> l'empreinte attendue vient du même profil : elle prouve que l'exe n'a pas changé, pas qu'il est sûr. N'utilise que
> des profils dont tu connais l'auteur, relis `paquet`, `variables`, `arguments` et `code_tiers` avant la première
> partie, et ne lance qu'un paquet que tu as obtenu toi-même d'une source de confiance.

## Les réglages de JLVI (jlvi.json)

Ce fichier est **facultatif**. JLVI le cherche dans `%LOCALAPPDATA%\JLVI\jlvi.json`, ou là où pointe `--config` :
un fichier `jlvi.json`, ou le dossier qui le contient (`--config D:\JLVI` lit `D:\JLVI\jlvi.json`). `--config` se
place avant ou après la commande. Si le fichier n'existe pas, JLVI prend les réglages par défaut, avec pour racine
le dossier où il aurait dû se trouver ; il n'écrit rien.

| Champ | Obligatoire | Sens |
|---|---|---|
| `format` | oui | Version du format : `1`. |
| `racine` | oui | Racine des données de JLVI : un chemin complet, sur un disque de ce PC (pas un chemin réseau), hors des dossiers protégés. Les profils sont alors lus dans `<racine>\profils\`. |
| `profil_par_defaut` | non | Profil pris quand `--profil` manque. Même règle que le champ `nom` d'un profil. |
| `dossiers_proteges` | non | Dossiers protégés communs à tous les profils, par exemple tes vraies sauvegardes. Le jeu n'y jouera jamais. |
| `drapeau_banc` | non | Fichier drapeau d'une série de mesures automatisées : tant qu'il existe, JLVI refuse de lancer. JLVI le lit seulement, sans jamais le créer ni le supprimer. Si tu ne fais pas de séries de mesures, ignore ce champ. |
| `place_libre_minimum_go` | non, `5` par défaut | Avertissement sous ce nombre de Go libres sur le disque du cache. |
| `langue` | non, `en` par défaut | Langue des textes : `en` (anglais, par défaut), `fr`, ou `auto` pour la langue d'affichage de Windows (le français si ce n'est ni le français ni l'anglais). L'option `--langue` de `jlvi-launcher.exe` l'emporte. |
| `dossier_du_jeu` | non | Dossier du jeu trouvé sur ce PC par `jlvi-launcher.exe configurer`, à reprendre dans le champ `jeu` de tes profils. |
| `prereglage` | non | Préréglage conseillé pour ce PC : `leger`, `net`, `qualite`, `sans-generation` ou `personnalise`. |
| `reglages` | non | Réglages de la couche conseillés pour ce PC, dans l'ordre : une variable `LARP_…` ou une option `--…`, et sa valeur en texte (`"--console": "series-s"`, `"LARP_UPSCALER": "dlss"`…). Ni `LARP_DATA_DIR`, `LARP_CACHE_DIR`, `LARP_NO_MODS`, `LARP_MNK_BINDINGS`, ni une variable de code tiers. Au lancement, seules passent les variables `LARP_…` citées dans `paquet.options_connues` du profil et qu'il ne pose pas lui-même : le profil l'emporte, et la console et les autres options `--…` restent les siennes. |

Ces trois derniers champs sont écrits par `jlvi-launcher.exe configurer` (ou la page Machine de la fenêtre), d'après
le relevé de ton PC et les règles de
[jlvi-core/textes/recommandations.json](../../jlvi-core/textes/recommandations.json) ; chacun se change à la main. Un
`jlvi.json` existant n'est jamais remplacé sans `--remplacer` ou une confirmation dans la fenêtre.

Exemple, avec une racine sur un autre disque :

```json
{
  "format": 1,
  "racine": "D:\\JLVI",
  "profil_par_defaut": "JLVI-S",
  "dossiers_proteges": ["C:\\Jeux\\Sauvegardes"],
  "place_libre_minimum_go": 20
}
```

Sans `--config`, le fichier lui-même reste dans `%LOCALAPPDATA%\JLVI\` ; avec cet exemple, les profils sont lus
dans `D:\JLVI\profils\`.

## Un profil complet

```json
{
  "format": 1,
  "nom": "JLVI-S",
  "libelle": "JLVI en Series S",
  "origine": "écrit à la main d'après docs/fr/profils.md",
  "paquet": {
    "dossier": "C:\\Jeux\\Couches\\jlvi",
    "exe": "jlvi.exe",
    "famille": "jlvi",
    "sha256_debut": "0123456789abcdef",
    "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "dll_attendues": ["msvcp140.dll"]
  },
  "jeu": "C:\\Games\\XboxTitle",
  "donnees": "{racine}\\donnees\\{nom}",
  "source_des_sauvegardes": "C:\\Jeux\\Sauvegardes",
  "cache": "{racine}\\cache\\{nom}",
  "dossier_de_travail": "{travail}",
  "pipelines_minimum": 50000,
  "variables": {
    "LARP_DATA_DIR": "{donnees}",
    "LARP_CACHE_DIR": "{cache}",
    "LARP_DLSS_PATH": "{paquet}\\bin\\dlss",
    "LARP_FSR_PATH": "{paquet}\\bin\\fsr"
  },
  "arguments": ["run", "{jeu}\\game_scarlett_master.exe", "--execute", "--console", "series-s"],
  "notes": ["Première partie : chauffe des shaders avec --jouer-quand-meme."]
}
```

Les chemins, les empreintes et la liste des DLL sont des exemples : remplace-les par ceux de ton PC et de ton paquet.
Les variables `LARP_DLSS_PATH` et `LARP_FSR_PATH` ne servent que si ton paquet les documente.

## Champ par champ

### Identité

| Champ | Obligatoire | Sens |
|---|---|---|
| `format` | oui | Version du format : `1`. |
| `nom` | oui | Identifiant court : 1 à 32 caractères parmi les lettres sans accent, les chiffres, `-` et `_`, le premier étant une lettre ou un chiffre, et jamais un nom réservé de Windows (`CON`, `NUL`, `COM1`…). Il sert dans les chemins (`{nom}`), les noms des journaux et `parties.csv`. Deux profils n'ont jamais le même nom. |
| `libelle` | oui | Nom affiché. |
| `origine` | non | D'où vient le profil : texte libre. |
| `notes` | non | Liste de remarques. |

### Le paquet (`paquet`)

| Champ | Obligatoire | Sens |
|---|---|---|
| `dossier` | oui | Dossier du paquet. JLVI le lit seulement, et le surveille pendant la partie. |
| `exe` | oui | Chemin de l'exe de la couche, relatif au dossier du paquet, finissant par `.exe` (par exemple `jlvi.exe` ou `bin\larp.exe`). |
| `famille` | oui | `jlvi`, `vodka`, `larp` ou `minixs`. Elle décide des ajouts de JLVI au lancement et de la marque de la copie des sauvegardes. |
| `sha256_debut` | oui | Les 16 premiers caractères, en minuscules, de l'empreinte SHA-256 de l'exe. |
| `sha256` | pour jouer | L'empreinte complète (64 caractères minuscules), qui doit commencer par `sha256_debut`. C'est elle qui est comparée avant chaque partie. Sans elle, le profil se lit et l'essai à blanc avertit, mais `jouer` refuse : 16 caractères ne suffisent pas à reconnaître un exe. |
| `dll_attendues` | non | Les DLL présentes à côté de l'exe. Toute autre DLL à cet endroit bloque le lancement. Sans cette liste, JLVI refuse `winmm.dll`, `version.dll`, `dxgi.dll` et `hid.dll`, et avertit pour les autres. |
| `options_connues` | non | Variables (`LARP_…`) ou options (`--…`) que le paquet accepte et qu'un réglage pourra changer plus tard. Un réglage absent de cette liste n'est jamais passé à la couche. |

Pour relever l'empreinte et les DLL, dans PowerShell :

```powershell
$exe = 'C:\Jeux\Couches\jlvi\jlvi.exe'
(Get-FileHash -Algorithm SHA256 $exe).Hash.ToLower()
Get-ChildItem -LiteralPath (Split-Path $exe) -Filter *.dll -File | ForEach-Object Name
```

Ensuite, enregistre le paquet une fois :

```powershell
.\jlvi-launcher.exe enregistrer-paquet --profil <nom>
```

JLVI relève l'empreinte SHA-256 de tous les exe et DLL du paquet, sous-dossiers compris (sauf le cache et la copie
des sauvegardes s'ils y sont rangés), dans `<racine>\paquets-enregistres\<nom>.json`. `jouer` exige cet
enregistrement et refuse tout exe ou DLL modifié, ajouté ou retiré depuis, ainsi qu'un lien ou une jonction dans le
paquet. L'exe doit avoir l'empreinte du profil, sinon rien n'est enregistré.

Quand tu changes de version du paquet, l'empreinte change : la garde de l'exe refuse tant que le profil n'est pas mis
à jour, et la garde des binaires tant que le paquet n'est pas enregistré de nouveau. C'est voulu. Vérifie la nouvelle
empreinte auprès de la source du paquet, mets-la dans `sha256`, puis relance `enregistrer-paquet`.

Les variables `LARP_DLSS_PATH`, `LARP_FSR_PATH` et `LARP_STREAMLINE_DIR` désignent des DLL chargées par la couche :
si leur chemin final (jonctions suivies) ne mène pas dans le dossier du paquet, c'est du code tiers, refusé sans
`"code_tiers": true`.

### Le jeu (`jeu`)

Le dossier de ton jeu, qui contient `game_scarlett_master.exe`. Il est facultatif : s'il manque, JLVI lit la
première ligne du fichier `game-dir.txt` du dossier du paquet. JLVI lit ce dossier, le surveille pendant la partie et
n'y écrit jamais rien.

### Les sauvegardes

| Champ | Obligatoire | Sens |
|---|---|---|
| `donnees` | oui | La copie des sauvegardes sur laquelle joue ce profil. Elle devient `LARP_DATA_DIR`. Conseil : `{racine}\donnees\{nom}`. |
| `source_des_sauvegardes` | oui | Le dossier d'où vient la copie. JLVI le lit pour l'import, le protège, et n'y écrit jamais. |
| `dossiers_proteges` | non | Dossiers protégés propres à ce profil, en plus de ceux de `jlvi.json`. Par exemple tes vraies sauvegardes, quand la source est elle-même une copie. |

`donnees` ne peut pas être égal à un dossier protégé, ni se trouver dedans, ni le contenir. Les dossiers protégés
sont : le dossier du jeu, le dossier du paquet, la source des sauvegardes, les `dossiers_proteges` du profil et de
`jlvi.json`, et les dossiers par défaut des autres lanceurs (`%LOCALAPPDATA%\larp`, `%LOCALAPPDATA%\victory`,
`%APPDATA%\app.skuza.vodka`…). La comparaison se fait sur le chemin final, jonctions suivies.

Deux profils n'ont jamais la même copie. Une copie importée porte la marque de la famille de son paquet : un paquet
d'une autre famille est refusé sur cette copie, parce que chaque famille écrit ses réglages à sa façon.

Une copie faite avant JLVI (sans fichier `.jlvi-famille`) doit avoir la forme d'une copie des sauvegardes de ce jeu :
un vrai dossier, sans lien ni jonction, qui contient le dossier `7952987A`. Sinon le lancement est refusé et rien n'y
est écrit. Si oui, `jouer` prend d'abord l'instantané, puis marque la copie de la famille du paquet : seul
`.jlvi-famille` est ajouté, aucune sauvegarde n'est touchée.

### Le cache des shaders

| Champ | Obligatoire | Sens |
|---|---|---|
| `cache` | oui | Le cache des shaders du profil. Il devient `LARP_CACHE_DIR`. Conseil : `{racine}\cache\{nom}`. Il ne peut se trouver ni dans le dossier du jeu, ni dans un dossier de sauvegardes, et ne recouvre pas `donnees`. `{paquet}\cache` est permis, pour reproduire d'anciens lanceurs. |
| `pipelines_minimum` | non, `50000` par défaut | Seuil de la garde des shaders : nombre minimal de pipelines dans le dossier de pipelines le plus récent du cache. `0` désactive le contrôle. Un paquet mémorisé chaud pour le pilote NVIDIA actuel passe la garde quel que soit ce nombre. |

Après une partie qui laisse le paquet chaud, JLVI le note dans `<racine>\shaders-chauds.json`, par l'empreinte
SHA-256 de l'exe du paquet et la version du pilote NVIDIA. Un autre exe ou un autre pilote rend cette mémoire caduque.
Voir [la chauffe des shaders](../../README.fr.md#la-chauffe-des-shaders-premier-démarrage-long).

### Le dossier de travail (`dossier_de_travail`)

Le dossier courant du processus de la couche. Par défaut `{travail}`, c'est-à-dire `<racine>\travail\<nom>`. Il ne
peut pas être dans le dossier du jeu.

### Ce qui est lancé

| Champ | Obligatoire | Sens |
|---|---|---|
| `variables` | oui | Variables d'environnement, posées dans l'ordre du fichier. Les noms commencent par `LARP_`, `VICTORY_` ou `MINIVI_`, en majuscules ; les valeurs sont des textes entre guillemets. `LARP_DATA_DIR` vaut `{donnees}` et `LARP_CACHE_DIR` vaut `{cache}` : les deux sont obligatoires. `LARP_NO_MODS`, s'il est là, vaut `1`. `LARP_MNK_BINDINGS`, s'il est là, est sous `{donnees}\` ; si le profil a ses touches propres dans JLVI (`touches\<PROFIL>.ini`), JLVI tient cette variable et remplace sa valeur. |
| `arguments` | oui | Arguments de l'exe, un par élément, **sans guillemets** : JLVI s'occupe de la citation. La liste commence par `run` puis `{jeu}\game_scarlett_master.exe`, et contient `--execute` et `--console series-s` ou `--console series-x`. Les arguments après `--` vont au jeu. |
| `code_tiers` | non, `false` par défaut | `true` autorise les variables de code tiers (`LARP_MODS_DIR`, `LARP_MFG_UNLOCKER`, `LARP_DLSS_INT8`, `LARP_DLSS_INT8_DIR`, `LARP_WEATHER_FIX`). Le profil est alors marqué « modifié : code tiers ». |

### Autres champs

| Champ | Obligatoire | Sens |
|---|---|---|
| `prereglage` | non, `personnalise` par défaut | `leger`, `net`, `qualite`, `sans-generation` ou `personnalise`. En version 1, c'est une indication, notée dans `parties.csv` : le lancement suit `variables` et `arguments`. |
| `prefixe_journal` | non, le `nom` par défaut | Début du nom des journaux de partie : `<préfixe>-AAAAMMJJ-HHMMSS.log`. |

## Les jetons

Certains textes acceptent des jetons entre accolades, remplacés au lancement en une seule passe (une valeur insérée
n'est jamais relue). Tout autre jeton, ou une accolade seule, rend le profil invalide.

| Jeton | Valeur | Permis dans |
|---|---|---|
| `{racine}` | la racine de JLVI | au début de `donnees`, `cache` et `dossier_de_travail` ; `variables`, `arguments` |
| `{nom}` | le champ `nom` | `donnees`, `cache`, `dossier_de_travail`, `variables`, `arguments` |
| `{paquet}` | `paquet.dossier` | `cache`, `dossier_de_travail`, `variables`, `arguments` |
| `{travail}` | `<racine>\travail\<nom>` | `dossier_de_travail`, `variables`, `arguments` |
| `{jeu}` | le dossier du jeu | `variables`, `arguments` |
| `{donnees}` | `donnees` | `variables`, `arguments` |
| `{cache}` | `cache`, ses propres jetons remplacés | `variables`, `arguments` |

Un chemin commence soit par une lettre de disque (`C:\…`), soit par un jeton permis à cet endroit.

## Ce que JLVI ajoute au lancement

- Il efface les variables `LARP_*`, `VICTORY_*` et `MINIVI_*` héritées (casse ignorée), puis pose `variables` dans
  l'ordre.
- Il ajoute `LARP_NO_MODS=1` s'il manque, et `LARP_ULTRAWIDE=0` pour les familles `vodka` et `jlvi`.
- Pour une couche qui les lit (noms trouvés dans son exe, en lecture seule) : `LARP_FOV=0` quand aucune vue
  `LARP_FOV_*` n'est posée, `LARP_LAUNCHER_SYNC=1` si le profil ne la pose pas, et
  `LARP_F10_SYNC_PATH=<racine>\f10-sync\<PROFIL>.json` (une valeur du profil est remplacée).
  `LARP_GAMEPAD_HIDE_CURSOR` suit `LARP_HIDE_PAD_CURSOR`. Un `LARP_SCREENSHOT_DIR` dans le dossier du jeu ou du paquet
  est refusé.
- `LARP_DATA_DIR` et `LARP_CACHE_DIR` valent toujours les chemins de `donnees` et de `cache` : une autre valeur est
  refusée, une absence est complétée.
- Il résout le chemin final de chaque dossier, jonctions comprises, avant de le comparer aux dossiers protégés.
- Il passe chaque valeur telle quelle, sans jamais l'évaluer.

L'essai à blanc montre ces ajouts à part, marqués « ajout de JLVI ».

## Recettes

### Un paquet vodka ou JLVI

Le profil de l'exemple ci-dessus, avec `"famille": "vodka"` ou `"famille": "jlvi"`. Ces couches rangent leurs
pipelines dans un seul dossier `cache\pipelines\blobs`.

### Un paquet larp

`"famille": "larp"`, et en général `"exe": "bin\\larp.exe"`. Ces couches rangent leurs pipelines dans un dossier par
carte et par pilote (`blobs-windows-v1-<carte>-<pilote>-plain`) : après une mise à jour du pilote, la garde des
shaders refuse de nouveau, le temps d'une nouvelle chauffe.

### Une famille de plus

Un profil par famille, chacun avec sa propre `donnees` (sa propre copie, importée depuis la même source si tu
veux) et son propre `cache`.

### Reprendre les sauvegardes d'un autre lanceur

Mets dans `source_des_sauvegardes` le dossier de données de ce lanceur (son `LARP_DATA_DIR`). Il sera seulement lu.
Si cette source est elle-même une copie, ajoute tes vraies sauvegardes à `dossiers_proteges`. Dans la fenêtre,
l'assistant de la section suivante le fait pour toi.

## Tu viens d'un autre lanceur

Si tu jouais jusqu'ici avec un autre lanceur (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory…), la fenêtre fait
l'import pour toi. Sur la page **Profils**, clique sur **Importer mes sauvegardes d'un autre lanceur…**. La fenêtre le
propose aussi d'elle-même, une fois la configuration enregistrée sur la page **Machine** et en haut de la page Profils,
tant qu'au moins une source est trouvée et qu'aucun profil n'a encore de copie des sauvegardes.

1. **Où sont tes sauvegardes ?** L'assistant liste, en lecture seule, les dossiers de sauvegardes trouvés sur ce PC,
   les plus récents d'abord : le lanceur, le dossier, la date de la dernière sauvegarde et le nombre de fichiers.
   **Choisir** en prend un. **Choisir un dossier…** vérifie un dossier que tu tapes : le dossier `data` du lanceur
   (celui qui contient `7952987A`), son dossier `7952987A`, ou le dossier du lanceur qui contient `data` (un paquet
   LarpCity ou larp-amd). Un dossier est refusé s'il n'a pas de dossier `7952987A`, aucune sauvegarde d'histoire
   lisible, un conteneur de sauvegarde que le jeu ne pourrait pas ouvrir, s'il est dans la racine de JLVI, ou si lui
   ou un de ses parents est un lien ou une jonction.
2. **Quel profil les reçoit ?** Un profil qui n'a pas encore de copie, ou **Créer un nouveau profil** (d'après un
   modèle, comme **Nouveau profil…**, avec sa propre copie `{racine}\donnees\{nom}` ; un modèle sans dossier du jeu
   lisible prend celui que la page Machine a trouvé). Un profil qui a déjà une copie n'en reçoit jamais une autre :
   l'assistant propose de créer un nouveau profil ou d'annuler.
3. **Vérifie, puis copie.** Le résumé montre la source et la copie. *Tes sauvegardes d'origine sont seulement lues,
   jamais modifiées.* La source devient le `source_des_sauvegardes` du profil (avec les contrôles de la page
   Paramètres), puis JLVI fait la même copie vérifiée qu'`importer-sauvegardes` (taille et SHA-256 de chaque fichier,
   jamais par-dessus une copie existante). Si la copie est refusée, un profil existant reprend sa source d'avant.

Où chaque lanceur range ses sauvegardes (le dossier qui contient `7952987A`), et comment JLVI les trouve. Sources : le
code et la documentation de chaque projet (`crates/larp-core/src/config.rs` du cœur larp,
`launcher/src-tauri/src/config.rs` de vodka et vodka-rdna, `src-tauri/src/config.rs` de MiniXS-Launcher, `docs/faq.md`
et `docs/setup-and-quickstart.md` de LarpCity, le README de larp-amd).

| Lanceur | Où sont ses sauvegardes | Comment JLVI les trouve |
|---|---|---|
| larp.exe, vodka.exe, MiniXS ou larp-amd lancés seuls, AmericasLauncher | `%LOCALAPPDATA%\larp\data` (valeur par défaut de `LARP_DATA_DIR` dans le cœur larp) | lu là |
| Paquet LarpCity (`series-s.cmd`, `series-x.cmd`) | `Larp\data`, à côté des `.cmd` et de `bin\` | le `data` de chaque paquet de couche trouvé par la recherche de la page Machine (ton dossier personnel et la racine de chaque disque fixe, sur 3 niveaux) ; sinon choisis le dossier `Larp` à la main |
| larp-amd (`launcher.cmd`) | `data\` à côté de `launcher.cmd`, un par version dézippée | comme LarpCity |
| Lanceur vodka | `paths.dataDir` de `launcher-config.json` dans `%APPDATA%\app.skuza.vodka` ; par défaut `<dossier du jeu>\data` si ce dossier existe, sinon `%APPDATA%\app.skuza.vodka\data` (`F:\UserData\larp-launcher\data` quand `F:\UserData` existe) | lit `launcher-config.json`, puis le `data` des dossiers du jeu (profils, page Machine) |
| Lanceur vodka-rdna | la même chose, sous `%APPDATA%\app.vglalala.vodka-rdna` (`F:\UserData\vodka-rdna-launcher`) | comme vodka |
| VIctory, FoxHound, MiniXS Launcher | `%LOCALAPPDATA%\victory\data`, et `data-profile2`… pour les autres profils de MiniXS | lu là |
| MiniXS Launcher avec ses propres dossiers | `data_dir` d'un profil, ou `<data_root_dir>\data`, dans `%LOCALAPPDATA%\minivi-launcher\config.json` ; en mode portable, `portable-data\data` à côté de son exe | lit `config.json`, et `portable-data` de son dossier d'installation sous `%LOCALAPPDATA%` |
| Darner | `%LOCALAPPDATA%\darner\data` | lu là |
| Tout lanceur | le dossier nommé par `LARP_DATA_DIR` ou `VICTORY_DATA_DIR` dans ta session Windows | lu là |
| Une copie gardée pour un banc ou une partie, un dossier `data` portable | là où tu l'as mise | **Choisir un dossier…** |

Sous `%LOCALAPPDATA%`, JLVI regarde aussi chaque dossier dont le nom contient `larp`, `vodka`, `victory`, `foxhound`,
`minixs`, `minivi`, `darner`, `americas` ou un dossier au nom du jeu, son `data`, et le `data` de chacun de ses sous-dossiers. Un fichier
de réglages d'un autre lanceur n'est lu que s'il est un simple fichier d'au plus 1 Mio. Rien n'est jamais écrit dans
ces dossiers, et aucun lien ni aucune jonction n'est suivi. L'ancien format de MiniXS
(`00000000-0000-0000-0000-00007952987a` au lieu de `7952987A`) n'est pas reconnu : laisse d'abord MiniXS le convertir.

## Vérifier un profil

1. `.\jlvi-launcher.exe profils` : le profil est-il accepté ?
2. `.\jlvi-launcher.exe essai --profil <nom>` : chaque garde, les variables (ajouts de JLVI marqués), la ligne de
   commande et le dossier de travail. Rien n'est lancé ni écrit.
3. `.\jlvi-launcher.exe preparer-shaders --profil <nom>` : où en sont les shaders du paquet (mémoire de la chauffe et
   verdict de la garde des shaders). Rien n'est lancé ni écrit.

Pour vérifier un profil avec d'autres réglages que ceux par défaut, ajoute `--config <fichier ou dossier>`.

## Changer les réglages sans éditer les fichiers

La page **Paramètres** de la fenêtre et les commandes `parametres` et `profil` changent `jlvi.json` et les profils un
champ à la fois, d'après le même schéma : chaque champ a son type, ses bornes ou ses valeurs permises, sa valeur par
défaut et l'effet d'un changement. Une valeur est contrôlée avant toute écriture (type, bornes, aucun caractère de
contrôle, puis le fichier entier) ; un chemin où JLVI ou la couche écrit (racine, copie des sauvegardes, cache,
dossier de travail, fichier exporté) n'est jamais accepté dans le dossier du jeu ni dans de vraies sauvegardes,
jonctions suivies. Une variable que JLVI ne connaît pas, et un champ marqué « avancé », ne changent qu'en mode avancé
(`--avance`, ou le mode avancé de la page).

```powershell
.\jlvi-launcher.exe parametres lister
.\jlvi-launcher.exe parametres modifier place_libre_minimum_go 20
.\jlvi-launcher.exe profil lire JLVI-S
.\jlvi-launcher.exe profil modifier JLVI-S variables.LARP_FRAME_RATE 60
.\jlvi-launcher.exe profil dupliquer JLVI-S JLVI-S-test
```

Chaque écriture est atomique, et l'ancienne version est d'abord gardée dans `<racine>\instantanes-reglages` (les 50
plus récents de chaque fichier). Supprimer un profil met son fichier de côté dans ce même dossier : sa copie des
sauvegardes et son cache ne sont jamais touchés. `parametres exporter <fichier>` écrit `jlvi.json` et tous les
profils valides dans un seul fichier JSON ; `parametres importer <fichier>` valide tout le fichier avant la première
écriture, puis remplace `jlvi.json` (en gardant la racine de ce PC) et ajoute ou remplace ses profils. Codes de
sortie : 0 fait (ou rien à changer), 1 lecture ou écriture impossible, 2 ligne de commande incorrecte, réglage ou
profil inconnu, 3 valeur ou opération refusée, rien n'a été écrit.

## Les exemples du dépôt

Le dossier [exemples/profils](../../exemples/profils/) contient les profils des auteurs, avec des chemins génériques
(`D:\JLVI\paquets\…`, `C:\Games\XboxTitle`). Ils reproduisent à l'identique d'anciens scripts de lancement : leur cache et
leur dossier de travail restent dans le paquet. Ils ne s'utilisent pas tels quels. Pour tes profils, préfère des
dossiers sous la racine de JLVI, comme dans ce guide.

`outils\tester-profils.ps1` contrôle ces exemples. Il les compare partout à la référence figée
`tests\donnees\profils\scripts-de-reference.json`, tirée des scripts de lancement des auteurs. Ces scripts ne sont
pas dans le dépôt : là où ils manquent, la comparaison directe avec eux est annoncée sautée et comptée, jamais
réussie (voir [CONTRIBUTING.fr.md](../../CONTRIBUTING.fr.md#tests)).
