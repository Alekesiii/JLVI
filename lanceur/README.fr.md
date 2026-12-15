# JLVI — lanceur

[English](README.md) · **Français**

> Traduction française. La version de référence est le [README en anglais](README.md).

JLVI est un lanceur pour Windows. Il fait tourner sur ton PC le jeu Xbox Series **que tu possèdes**, à
partir de **ton propre dump**, à travers une couche de compatibilité de la famille larp : la couche JLVI (un fork de
vodka) ou un autre paquet compatible. Il vérifie tout avant de lancer, joue toujours sur une **copie** de tes
sauvegardes, surveille le dossier du jeu pendant la partie et fait le bilan de chaque partie.

> **Ce dépôt ne contient rien du jeu, et n'en contiendra jamais rien** : aucun fichier du jeu, aucun exécutable du
> jeu, aucune sauvegarde, aucun cache de shaders, aucun dump. `outils\verifier-publication.ps1` refuse toute
> publication qui en contiendrait. Tu fournis ton jeu toi-même, dans un dossier à toi (voir
> [Installation](#installation)).

JLVI est un projet indépendant : il n'est ni affilié, ni approuvé par l'éditeur ou le développeur du jeu.

## Sommaire

- [Ce qu'est JLVI](#ce-quest-jlvi)
- [Ce que JLVI n'est pas](#ce-que-jlvi-nest-pas)
- [État du projet](#état-du-projet)
- [Prérequis](#prérequis)
- [Installation](#installation)
- [Premier lancement](#premier-lancement)
- [Référence de la ligne de commande](#référence-de-la-ligne-de-commande)
- [La fenêtre (jlvi-lanceur.exe)](#la-fenêtre-jlvi-lanceurexe)
- [Les mises à jour](#les-mises-à-jour)
- [La chauffe des shaders (premier démarrage long)](#la-chauffe-des-shaders-premier-démarrage-long)
- [Le bilan de fin de partie](#le-bilan-de-fin-de-partie)
- [Les touches](#les-touches)
- [Les fonctions de la couche que JLVI règle](#les-fonctions-de-la-couche-que-jlvi-règle)
- [Les gardes](#les-gardes)
- [Dépannage](#dépannage)
- [Sécurité](#sécurité)
- [Performances](#performances)
- [Où JLVI range ses fichiers](#où-jlvi-range-ses-fichiers)
- [Crédits et licence](#crédits-et-licence)
- [Contribuer](#contribuer)

## Ce qu'est JLVI

- **Un lanceur**, en deux exécutables : `jlvi-launcher.exe`, la ligne de commande, et `jlvi-lanceur.exe`,
  l'interface graphique, une fenêtre à neuf pages (voir [La fenêtre](#la-fenêtre-jlvi-lanceurexe)). Les deux font
  les mêmes vérifications, le même lancement et le même bilan. Leurs textes sont **en anglais par défaut**, ou en
  français : champ `"langue": "fr"` de `jlvi.json` ou option `--langue fr` (`"langue": "auto"` suit la langue
  d'affichage de Windows, et donne le français si ce n'est ni le français ni l'anglais). Les noms des commandes, des
  options et des champs des profils restent en français.
- Il lance un **paquet** (l'exécutable de la couche et ses fichiers) selon un **profil** : un fichier JSON qui dit
  exactement quoi lancer, sur quel jeu, avec quelle copie des sauvegardes, quel cache, quelles variables et quels
  arguments.
- **Avant** chaque partie, il passe douze vérifications, les [gardes](#les-gardes). Un seul refus, et rien n'est
  lancé.
- **Pendant** la partie, il note tout dans un journal, suit la chauffe des shaders dans la console, et surveille le
  dossier du jeu et celui du paquet : rien ne doit y changer.
- **Après** la partie, il fait le [bilan](#le-bilan-de-fin-de-partie) en vraies images par seconde et l'ajoute à
  `parties.csv`, pour comparer tes profils sur tes propres parties. Il se souvient aussi d'un paquet
  [chaud](#la-chauffe-des-shaders-premier-démarrage-long).
- **Tes vraies sauvegardes ne sont jamais données au jeu.** Chaque profil joue sur sa propre copie, vérifiée fichier
  par fichier, et JLVI en prend un instantané avant chaque partie.

## Ce que JLVI n'est pas

- **Pas un moyen d'obtenir le jeu.** JLVI ne fournit ni ne télécharge aucun fichier du jeu.
- **Pas la couche de compatibilité.** Ce dépôt contient le lanceur. Le paquet de la couche (JLVI, vodka, larp ou
  MiniXS) se récupère à part, avec sa propre documentation.
- **Pas un optimiseur du système.** JLVI ne modifie ni Windows, ni le registre, ni les pilotes, ni le dossier du jeu,
  ni celui du paquet. Quand un réglage du système peut aider, il te montre la marche à suivre : c'est toi qui
  agis, si tu le veux.
- **Pas un programme connecté, sauf pour ses propres mises à jour.** Le seul code réseau de JLVI est la recherche des
  mises à jour de la fenêtre, vers son seul dépôt GitHub public : une requête à l'ouverture (si le réglage est
  allumé) ou à ton clic, puis un téléchargement et une installation seulement après ton clic. Il n'envoie rien
  d'autre. Voir [Les mises à jour](#les-mises-à-jour).
- **Pas une promesse de performances.** Voir [Performances](#performances).

## État du projet

Version 0.3.0, en développement.

| Partie | État |
|---|---|
| `jlvi-launcher.exe` (ligne de commande) | Commandes `configurer`, `machine`, `profils`, `essai`, `jouer`, `bilan` (et `bilan --rattraper` pour rattraper les bilans manquants), `diagnostic`, `importer-sauvegardes`, `enregistrer-paquet`, `preparer-shaders`, `parametres` et `profil`. Voir la [référence de la ligne de commande](#référence-de-la-ligne-de-commande). |
| `jlvi-lanceur.exe` (interface Tauri 2) | Une fenêtre à neuf pages : Jouer, Profils, Shaders, Bilans, Journal, Diagnostic, Machine, Paramètres et À propos. Voir [La fenêtre](#la-fenêtre-jlvi-lanceurexe). `bilan --rattraper` reste en ligne de commande seulement. Les maquettes d'origine sont dans `maquettes\` : ouvre `maquettes\index.html` dans un navigateur (pages statiques, sans réseau). |
| Profils | Ils s'écrivent à la main d'après le [guide des profils](docs/fr/profils.md), ou se créent d'après un profil existant ou un exemple (fenêtre : pages Profils et Paramètres ; ligne de commande : `profil creer`, `profil dupliquer`), puis se changent champ par champ (page Paramètres, `profil modifier`). |

## Prérequis

- **Windows 10 ou 11, 64 bits**, avec un compte normal. JLVI refuse de tourner en administrateur.
- **Le jeu, que tu possèdes** : ton propre dump Xbox Series, dans un dossier qui contient
  `game_scarlett_master.exe`.
- **Un paquet de la couche**, et le matériel qu'il demande. JLVI lance des paquets des familles `jlvi`, `vodka`,
  `larp` et `minixs`. La couche JLVI est basée sur vodka, qui n'est construite et testée que sur les cartes
  **NVIDIA GeForce RTX** ; vodka demande aussi Direct3D 12 avec le Shader Model 6.6 et un processeur x86-64 avec
  AVX2. Les cartes graphiques AMD et Intel ne sont pas prises en charge par cette base aujourd'hui ; d'autres couches
  de la famille larp visent AMD. Vérifie toujours les prérequis de ton paquet dans sa propre documentation.
- **De la place sur le disque** du cache des shaders et de la copie des sauvegardes. JLVI avertit sous 5 Go libres
  (réglable).
- **Pour l'interface graphique seulement** : Microsoft Edge WebView2, présent avec Windows 11 et les Windows 10 à
  jour.
- **Pour construire depuis les sources** : voir [CONTRIBUTING.fr.md](CONTRIBUTING.fr.md).

## Installation

Une version publiée a jusqu'à trois fichiers, avec leurs empreintes SHA-256 dans `SHA256SUMS.txt` :

| Fichier | Ce que c'est |
|---|---|
| `JLVI-<version>-setup.exe` | **Installateur par utilisateur** (quand la version en a un). Il ne demande jamais les droits d'administrateur, installe dans `%LOCALAPPDATA%\Programs\JLVI`, ajoute une entrée au menu Démarrer (et un raccourci sur le Bureau si tu laisses la case cochée), et ne télécharge rien. Il refuse le dossier du jeu, la racine des données de JLVI et une copie portable de JLVI, et ne rend jamais JLVI portable. La désinstallation (Paramètres, Applications installées) retire seulement les fichiers installés : tes réglages, profils, copies des sauvegardes, caches et journaux restent dans la racine de JLVI. |
| `JLVI-<version>-win64.zip` | Le même programme sans installateur, **en mode portable** : `jlvi-launcher.exe`, `jlvi-lanceur.exe`, `LICENSE`, `version.txt`, `empreintes-sha256.txt` (les empreintes des fichiers du zip) et `jlvi-portable.txt`, qui garde les réglages et les données de JLVI à côté des exe (voir [Mode portable](#mode-portable)). |
| `SHA256SUMS.txt` | Une ligne par fichier ci-dessus : `<sha256>  <nom>`, comme l'écrit `sha256sum`. |

1. **Vérifie les empreintes** avant tout. Dans PowerShell, dans le dossier des téléchargements :

   ```powershell
   Get-FileHash -Algorithm SHA256 .\JLVI-*-setup.exe, .\JLVI-*-win64.zip
   ```

   Chaque empreinte doit être celle de sa ligne de `SHA256SUMS.txt` (casse ignorée) ; avec le zip, les exe du zip
   doivent aussi correspondre à `empreintes-sha256.txt`. Si une seule diffère, n'utilise pas le fichier. Une fois que
   tu as un JLVI de confiance, il vérifie lui-même les téléchargements suivants, en lecture seule :
   `.\jlvi-launcher.exe verifier-sommes <dossier>\SHA256SUMS.txt`, ou **Vérifier un téléchargement** sur la page
   À propos (voir plus bas).
2. **Lance l'installateur**, dans une session normale, **ou décompresse le zip** où tu veux, hors du dossier du jeu
   et hors du dossier du paquet.
3. **Ouvre une console normale** (PowerShell, **pas** « Exécuter en tant qu'administrateur ») dans ce dossier, puis :

   ```powershell
   .\jlvi-launcher.exe --aide
   ```

### Mode portable

Le fichier `jlvi-portable.txt` à côté de `jlvi-lanceur.exe` et de `jlvi-launcher.exe` active le **mode portable** :
les deux gardent `jlvi.json` et toutes les données de JLVI (profils, copies des sauvegardes, caches, journaux,
instantanés, données de la fenêtre) dans un dossier `donnees` à côté d'eux, au lieu de `%LOCALAPPDATA%\JLVI`. Le zip
contient ce fichier ; l'installateur ne le crée jamais, et refuse d'installer JLVI dans un dossier qui le contient.
Seule sa présence compte : son contenu n'est pas lu. Supprime-le pour revenir à `%LOCALAPPDATA%\JLVI` (le dossier
`donnees` reste tel quel ; copie toi-même son contenu si tu veux le garder).

Les gardes de la racine s'appliquent comme partout. En plus, avant de lire le moindre réglage, chaque exe refuse le
mode portable, n'écrit rien et dit pourquoi (code de sortie 3 pour `jlvi-launcher.exe`, une fenêtre d'erreur pour la
fenêtre) quand `donnees` serait dans le dossier du jeu (`game_scarlett_master.exe` dans le dossier de JLVI ou l'un de
ses parents), dans un paquet de couche, dans le dossier d'un autre lanceur (`%LOCALAPPDATA%\larp`,
`%LOCALAPPDATA%\victory`, `%APPDATA%\app.skuza.vodka`, `UserData` à la racine d'un disque), dans un dossier protégé ou
le dossier du jeu cités par le `jlvi.json` déjà là, sous Windows ou Program Files, ou quand c'est un lien ou une
jonction. JLVI ne se rabat jamais en silence sur `%LOCALAPPDATA%\JLVI` : déplace le dossier de JLVI, ou supprime le
marqueur. Lancé depuis un chemin réseau, JLVI ne cherche même pas le marqueur. `--config` choisit toujours un autre
`jlvi.json` de façon explicite. La fenêtre affiche « mode portable » dans sa barre d'état, et la page À propos dit où
sont les données. Idée reprise de MiniXS-Launcher v0.2.19 (`portable.txt`).

### Trois dossiers à ne pas mélanger

| Dossier | Exemple | Ce que JLVI en fait |
|---|---|---|
| **Ton jeu** (ton dump) | `C:\Games\XboxTitle` | Il le lit seulement, et le surveille pendant la partie. Il n'y écrit jamais rien. |
| **Le paquet de la couche** | `C:\Jeux\Couches\jlvi` | Il le lit seulement (empreintes de tous ses exe et DLL), et le surveille pendant la partie. |
| **La racine de JLVI** | `%LOCALAPPDATA%\JLVI` (par défaut), ou `donnees` à côté des exe en [mode portable](#mode-portable) | Tout ce que JLVI écrit va là : profils, copies des sauvegardes, caches, journaux, instantanés. |

Mets ton jeu dans un dossier à toi, hors de ce dépôt, hors du dossier du paquet et hors de la racine de JLVI. Le
profil indique ce dossier (champ `jeu`). Les chemins ci-dessus sont des exemples : remplace-les par les tiens.

## Premier lancement

Les exemples utilisent un profil nommé `JLVI-S`. Remplace-le par le nom du tien.

### 0. Laisser JLVI se régler sur ton PC

```powershell
.\jlvi-launcher.exe configurer
```

JLVI relève ton PC en lecture seule : processeur (cœurs P et E, AVX2, SSE4a), cartes graphiques (dédiée ou du
processeur, mémoire vidéo, pilote), mémoire, écrans, version de Windows, place libre des disques, et il cherche le
dossier du jeu (`MicrosoftGame.config` à côté de `game_scarlett_master.exe`) et les paquets de couche dans ton
dossier personnel et à la racine de chaque disque. Il montre ensuite la configuration recommandée, chaque réglage
avec sa raison (console et budget de flux, mise à l'échelle, génération d'images, cœurs E, limite d'images…), et
le `jlvi.json` qui en découle. Rien n'est écrit tant que tu n'as pas répondu `o` ; `--oui` écrit sans question. Un
`jlvi.json` existant n'est jamais remplacé sans `--remplacer`.

Dans la fenêtre (`jlvi-lanceur.exe`), la même proposition s'ouvre d'elle-même tant qu'il n'y a pas de `jlvi.json`,
sur la page **Machine** : rien n'est écrit sans un clic sur « Enregistrer cette configuration », et « Choisir un autre
dossier racine » propose la même configuration avec une autre racine. La page Machine montre aussi le relevé à tout
moment et peut relancer la proposition ; remplacer des réglages existants demande une confirmation.

`.\jlvi-launcher.exe machine` montre seulement le relevé (`--json` pour le JSON). Les règles de la recommandation
sont des données, lisibles et commentées :
[jlvi-core/textes/recommandations.json](jlvi-core/textes/recommandations.json). Chaque réglage reste modifiable à la
main dans `jlvi.json`, sur la page Paramètres ou avec `parametres` (voir le
[guide des profils](docs/fr/profils.md#les-réglages-de-jlvi-jlvijson)).

### 1. Écrire un profil

Crée le dossier `%LOCALAPPDATA%\JLVI\profils\`, puis un fichier `jlvi-s.json` dedans, en UTF-8 **sans BOM**. Le
nom du fichier est celui du profil (casse ignorée). Exemple minimal pour un paquet JLVI :

```json
{
  "format": 1,
  "nom": "JLVI-S",
  "libelle": "JLVI en Series S",
  "paquet": {
    "dossier": "C:\\Jeux\\Couches\\jlvi",
    "exe": "jlvi.exe",
    "famille": "jlvi",
    "sha256_debut": "0123456789abcdef",
    "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
  },
  "jeu": "C:\\Games\\XboxTitle",
  "donnees": "{racine}\\donnees\\{nom}",
  "source_des_sauvegardes": "C:\\Jeux\\Sauvegardes",
  "cache": "{racine}\\cache\\{nom}",
  "variables": {
    "LARP_DATA_DIR": "{donnees}",
    "LARP_CACHE_DIR": "{cache}"
  },
  "arguments": ["run", "{jeu}\\game_scarlett_master.exe", "--execute", "--console", "series-s"]
}
```

- `paquet.exe` : le chemin de l'exe de la couche, relatif au dossier du paquet (par exemple `jlvi.exe` ou
  `bin\larp.exe`, selon le paquet).
- `sha256` : l'empreinte SHA-256 complète de cet exe, en minuscules (64 caractères), et `sha256_debut` ses 16
  premiers caractères. **Jouer exige `sha256`** : 16 caractères ne suffisent pas à reconnaître un exe (l'essai à blanc
  le signale par un avertissement). Remplace les valeurs de l'exemple par celle que donne la commande suivante, après
  avoir vérifié qu'elle est bien celle annoncée par la source du paquet :

  ```powershell
  (Get-FileHash -Algorithm SHA256 'C:\Jeux\Couches\jlvi\jlvi.exe').Hash.ToLower()
  ```

- `source_des_sauvegardes` : le dossier de données (`LARP_DATA_DIR`) de la couche avec laquelle tu jouais jusqu'ici.
  JLVI le lit pour en faire une copie, puis n'y écrit jamais. Tu n'as encore aucune sauvegarde ? Crée un dossier vide
  pour servir de source : la copie sera vide, et la couche y créera tes sauvegardes.
- `donnees` et `cache` : la copie des sauvegardes et le cache des shaders **de ce profil**, sous la racine de JLVI.

Le [guide des profils](docs/fr/profils.md) explique chaque champ, les jetons entre accolades et le fichier de
réglages `jlvi.json`. La référence complète du format est
[exemples/profils/FORMAT.fr.md](exemples/profils/FORMAT.fr.md).

> **Attention : un profil reçu d'un tiers lance le programme qu'il désigne.** Ajouter à `profils\` le profil de
> quelqu'un d'autre revient à exécuter, avec tes droits, l'exe que nomme son champ `paquet` (`paquet.dossier` et
> `paquet.exe`), et à lui confier les dossiers qu'il cite. JLVI vérifie l'empreinte SHA-256 de cet exe, mais
> l'empreinte attendue vient du même profil : elle prouve que l'exe n'a pas changé, pas qu'il est sûr. N'utilise que
> des profils dont tu connais l'auteur, relis `paquet`, `variables`, `arguments` et `code_tiers` avant la première
> partie, et ne lance qu'un paquet que tu as obtenu toi-même d'une source de confiance.

Vérifie ensuite que JLVI accepte le profil :

```powershell
.\jlvi-launcher.exe profils
```

Un profil refusé est listé avec sa raison (champ manquant, faute de frappe, chemin interdit…).

### 2. Enregistrer le paquet

```powershell
.\jlvi-launcher.exe enregistrer-paquet --profil JLVI-S
```

JLVI relève l'empreinte SHA-256 de **tous les exe et DLL du paquet**, sous-dossiers compris, et la garde sous la
racine (`paquets-enregistres\JLVI-S.json`). Avant chaque partie, il les compare à cet enregistrement : un exe ou une
DLL modifié, ajouté ou retiré bloque « Jouer ». L'exe doit avoir l'empreinte du profil, sinon rien n'est enregistré.
Le cache et la copie des sauvegardes, si le profil les range dans le paquet, ne sont pas relevés. Un lien ou une
jonction dans le paquet est refusé. **Refais cette étape après chaque mise à jour voulue du paquet** (et mets d'abord
à jour `sha256` dans le profil si l'exe a changé). Dans la fenêtre, la page Profils a le même bouton, après une
confirmation.

### 3. Diagnostic du PC (facultatif)

```powershell
.\jlvi-launcher.exe diagnostic --profil JLVI-S
```

En lecture seule : carte graphique et pilote, mémoire, place sur les disques du cache, de la copie et du jeu,
fichier d'échange, planification GPU (HAGS), GPU préféré de l'exe, alimentation, surimpressions, remappeurs de
manette, écran, version de Windows. Avec un profil, il montre aussi la taille du tas de shaders NVIDIA, telle que
la couche l'a écrite dans le dernier journal de partie du profil. Rien n'est modifié.

La ligne du fichier d'échange additionne les fichiers d'échange fixes de **tous** les disques (chaque fichier compté
une fois, avec sa plus grande taille maximale), comme vodka 0.6.3 : Windows les utilise tous à la fois. La page
Diagnostic de la fenêtre montre aussi, pour chaque profil, sa **taille de rendu** : la taille de sortie
(`LARP_RESOLUTION`, sinon `settings.ini` de la copie, sinon l'écran principal, supposé) fois l'échelle du profil
(`LARP_UPSCALER_SCALE`, sinon `settings.ini`, sinon 0,5), chaque côté arrondi au multiple de 16 pixels le plus
proche comme le fait la couche, et la taille exacte de la sortie en DLAA (DLSS à l'échelle 1). Exemple : « rendu
960x544 pour une sortie 1920x1080, échelle 0,5 (DLSS) ». Quand le jeu garde sa propre mise à l'échelle
(`LARP_UPSCALER=off`), la ligne dit **TAAU** : le jeu choisit sa taille de rendu et l'échelle du profil ne sert
pas. En console Series S, une échelle native est rendue en Qualité, comme le fait la couche. Les couches vodka et
JLVI ne lisent qu'un nombre dans `LARP_UPSCALER_SCALE` ; un nom (`quality`) y est dit ignoré.

### 4. Importer tes sauvegardes, en copie

```powershell
.\jlvi-launcher.exe importer-sauvegardes --profil JLVI-S
```

JLVI copie `source_des_sauvegardes` dans un dossier `.partiel`, vérifie chaque fichier (liste, taille et SHA-256),
s'assure que la source n'a pas bougé pendant la copie, puis renomme le dossier en `donnees` d'un seul coup. La source
est seulement lue. La copie ne doit pas exister encore : JLVI n'écrase jamais rien. Il marque aussi la copie de la
famille du paquet (fichier `.jlvi-famille`), parce que chaque famille écrit ses réglages à sa façon.

Avant de copier quoi que ce soit, JLVI examine les conteneurs de sauvegarde de la source
(`7952987A\saves\<utilisateur>\<configuration>`), comme la couche les lit : manifeste complet, nombre de blobs, blobs
présents, ancien format `SARC0001` compris. Si un conteneur ne pourrait pas être ouvert par la couche (version coupée,
blob manquant, fichier à la place du dossier du conteneur), l'import s'arrête sans rien écrire et nomme les conteneurs
en cause (par exemple « Conteneurs de sauvegarde illisibles : Player, SARC0000 ») : choisis comme source une autre
copie de tes sauvegardes, par exemple une copie plus ancienne. La copie terminée est examinée de nouveau avant d'être
renommée. Enfin, JLVI dit combien de sauvegardes d'histoire lisibles contient la copie et la date de la plus récente,
ou qu'il n'y en a aucune : c'est le signe d'une source mal choisie. Idée reprise du lanceur vodka 0.7.0 (#886).

**Tu viens d'un autre lanceur** (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory…) ? Dans la fenêtre, « Importer mes
sauvegardes d'un autre lanceur… » (page Profils) fait toute cette étape en trois clics : il liste les sauvegardes
trouvées sur ce PC (lanceur, dossier, date de la dernière sauvegarde, nombre de fichiers), te laisse en choisir une ou
choisir un dossier à la main, puis le profil qui les reçoit (ou un nouveau), et fait la même copie vérifiée. Tes
sauvegardes d'origine sont seulement lues, jamais modifiées, et une copie qui existe déjà n'est jamais écrasée. Voir
[Tu viens d'un autre lanceur](docs/fr/profils.md#tu-viens-dun-autre-lanceur) pour savoir où chaque lanceur range ses
sauvegardes.

### 5. Essai à blanc

```powershell
.\jlvi-launcher.exe essai --profil JLVI-S
```

L'essai montre chaque garde avec son verdict, les variables qui seraient posées (les ajouts de JLVI sont marqués),
la ligne de commande, le dossier de travail et le nom du journal prévu. **Rien n'est lancé ni écrit.**

### 6. Jouer

```powershell
.\jlvi-launcher.exe jouer --profil JLVI-S
```

Dans l'ordre : le rattrapage des parties restées sans bilan (voir
[Rattraper un bilan](#rattraper-un-bilan-bilan---rattraper)), les gardes, le lancement préparé, la copie contrôlée
(achevée, de la bonne famille), un instantané de la copie dans `copies-de-securite`, le relevé des dossiers du jeu et
du paquet, le lancement, le suivi en direct de la chauffe des shaders pendant l'attente de la fin, le diagnostic de
sortie, le verdict de la chauffe (et sa mémoire), le constat de la surveillance, puis le bilan et sa ligne dans
`parties.csv`.

Une copie faite avant JLVI (sans fichier `.jlvi-famille`) doit avoir la forme d'une copie des sauvegardes de ce jeu :
un vrai dossier, sans lien ni jonction, qui contient le dossier `7952987A`. Sinon c'est un refus et rien n'y est écrit.
Si oui, l'instantané est pris d'abord, puis la copie est marquée de la famille du paquet : seul `.jlvi-famille` est
ajouté, aucune sauvegarde n'est touchée.

**Ce qui est vérifié est ce qui est lancé.** Pour jouer, l'exe et les DLL du paquet sont ouverts une seule fois,
verrouillés contre l'écriture, la suppression et le renommage, puis hachés en entier ; ils restent ouverts jusqu'à la
création du processus, et l'exe est lancé par son chemin final. La couche reçoit les chemins finals (jonctions
suivies) de la copie, du cache et du dossier de travail que les gardes ont vérifiés ; ils sont vérifiés de nouveau
juste avant le lancement, puis après la partie. Une seule partie à la fois : une seconde partie demandée par la
fenêtre ou la ligne de commande est refusée tant que la première n'est pas finie.

**Laisse la console ouverte jusqu'à la fin.** La fermer ne ferme pas le jeu, mais le bilan de la partie n'est alors
fait qu'au `jouer` suivant, ou par `bilan --rattraper` (voir
[Rattraper un bilan](#rattraper-un-bilan-bilan---rattraper)), et une chauffe faite pendant cette partie n'est pas
mémorisée.

À la première partie, la garde des shaders refuse : c'est normal, lis
[la chauffe des shaders](#la-chauffe-des-shaders-premier-démarrage-long).

Astuce : avec `"profil_par_defaut": "JLVI-S"` dans `jlvi.json`, l'option `--profil` devient facultative (voir le
[guide des profils](docs/fr/profils.md#les-réglages-de-jlvi-jlvijson)).

## Référence de la ligne de commande

```text
jlvi-launcher.exe [--config <fichier ou dossier>] <commande> [options]
```

| Commande | Ce qu'elle fait |
|---|---|
| `configurer [--oui] [--remplacer]` | Premier lancement : relève ce PC, montre la configuration recommandée avec ses raisons, puis écrit `jlvi.json` après ta confirmation (`--oui` : sans question). Un `jlvi.json` existant n'est remplacé qu'avec `--remplacer`. Voir [l'étape 0](#0-laisser-jlvi-se-régler-sur-ton-pc). |
| `machine [--json]` | Relevé de ce PC en lecture seule : processeur, cartes graphiques, mémoire, écrans, Windows, disques, dossier du jeu et paquets trouvés. En texte, ou en JSON avec `--json`. |
| `profils` | Liste les profils valides de `<racine>\profils\` (le profil par défaut est marqué), puis les fichiers refusés avec leur raison. |
| `essai [--profil <nom>] [--jouer-quand-meme] [--memoire-video-quand-meme] [--sans-echec]` | Essai à blanc : chaque garde avec son verdict, puis tout ce qui serait lancé. Rien n'est lancé ni écrit. |
| `jouer [--profil <nom>] [--essai] [--jouer-quand-meme] [--memoire-video-quand-meme] [--sans-echec]` | Rattrape d'abord le bilan des parties restées sans bilan, puis vérifie, prend un instantané de la copie des sauvegardes, lance la partie, la suit jusqu'à la fin, puis fait son bilan et l'ajoute à `parties.csv`. Avec `--essai`, c'est un essai à blanc (sans rattrapage non plus). |
| `bilan <journal> [--json]` | Bilan d'un journal de partie, mesuré comme après `jouer`. `--json` le donne en JSON. |
| `bilan --rattraper` | Rattrapage : bilan de chaque partie restée sans bilan (console fermée pendant la partie), ajouté une seule fois à `parties.csv`. Ne prend ni journal ni `--json`. Voir [Rattraper un bilan](#rattraper-un-bilan-bilan---rattraper). |
| `diagnostic [--profil <nom>]` | Diagnostic du PC en lecture seule. Avec un profil, il lit aussi les disques de son cache, de sa copie et du jeu, et le GPU préféré de son exe. |
| `importer-sauvegardes [--profil <nom>]` | Copie vérifiée de la source des sauvegardes du profil vers sa copie, qui ne doit pas encore exister. Les conteneurs de sauvegarde de la source sont examinés d'abord : un conteneur que la couche ne pourrait pas ouvrir arrête l'import (code 3). Dit ensuite combien de sauvegardes d'histoire lisibles contient la copie. Voir [l'étape 4](#4-importer-tes-sauvegardes-en-copie). |
| `enregistrer-paquet [--profil <nom>]` | Relève l'empreinte SHA-256 de tous les exe et DLL du paquet, sous-dossiers compris, dans `<racine>\paquets-enregistres\<nom>.json`. `jouer` l'exige ; refais-le après chaque mise à jour voulue du paquet. Voir [l'étape 2](#2-enregistrer-le-paquet). |
| `verifier-sommes <SHA256SUMS.txt>`, ou `verifier-sommes <fichier> --sha256 <empreinte>` | Vérifie un téléchargement (paquet de couche, version de JLVI) par ses empreintes SHA-256, en lecture seule, sans réseau et sans lire les réglages. Avec une liste (format de `sha256sum`, `<empreinte>  <nom>` ou `<empreinte> *<nom>`, ou `SHA256 (<nom>) = <empreinte>` ; un fichier `.sha256` se lit de même), chaque fichier qu'elle nomme à côté d'elle est relu en entier : « Conforme », « Différent » (ne l'utilise pas), absent (non vérifié : une note comme `larp.exe (inside both zips)` n'est pas un échec), ou refusé (chemin absolu, `..`, lecteur, flux NTFS, lien ou jonction : jamais lu). Avec `--sha256`, un seul fichier est comparé à l'empreinte collée. Code 0 si chaque fichier présent est conforme, 3 sinon, 2 pour une empreinte mal formée, 1 si la liste ne se lit pas. Idée reprise de la proposition vodka #1347, sans sa signature : une liste prouve qu'un fichier est intact, pas qui l'a publié ; prends-la sur la même page des versions. |
| `preparer-shaders [--profil <nom>]` | Dit où en sont les shaders du paquet. Ce jeu ne se prépare pas hors partie : la commande montre l'état mémorisé de la chauffe du paquet et le verdict de la garde des shaders ; quand une chauffe reste à faire, elle donne la commande qui la fait en jouant. Rien n'est lancé ni écrit. Code 0 si la garde des shaders laisse jouer le profil, 3 sinon. |
| `parametres lister\|schema\|lire <cle>\|modifier <cle> <valeur>\|defaut <cle>\|exporter <fichier>\|importer <fichier> [--json]` | Lit et change les réglages du lanceur (`jlvi.json`) un champ à la fois : `lister` donne chaque champ avec sa valeur et ses marques (par défaut, avancé, fixe), `schema` le schéma complet en JSON, `lire` la fiche d'un champ (libellé, description, valeur, défaut, valeurs permises, effet), `modifier` le change après validation, `defaut` lui rend sa valeur par défaut. `exporter` écrit `jlvi.json` et tous les profils valides dans un seul fichier JSON (`--remplacer` pour l'écraser) ; `importer` valide tout le fichier, puis remplace `jlvi.json` (en gardant la racine de ce PC) et ajoute ou remplace ses profils. |
| `profil lire <nom> [<cle>]\|modifier <nom> <cle> <valeur>\|defaut <nom> <cle>\|creer <nom> --paquet <dossier> --sauvegardes <dossier>\|dupliquer <nom> <nouveau>\|renommer <nom> <nouveau>\|supprimer <nom> [--json]` | Lit et change un profil : tous ses champs et variables, ou la fiche d'un seul ; une variable se change par sa clé, comme `variables.LARP_FRAME_RATE`, et `nom` renomme. `creer` fait un profil (options `--exe`, `--famille`, `--libelle`, `--sha256`, `--jeu`) ; `dupliquer` en copie un, avec sa propre copie des sauvegardes (à importer) ; `renommer` ne déplace ni la copie des sauvegardes ni le cache ; `supprimer` met le fichier du profil de côté, sans toucher à sa copie des sauvegardes ni à son cache. |
| `touches lister\|lire [--cle <clé>]\|modifier --cle <clé> --valeur <touches ou valeur>\|defaut --cle <clé> ou --tout\|exporter [--fichier <fichier.ini>] [--remplacer]\|importer --fichier <fichier>\|adapter --disposition azerty ou qwertz [--profil <nom>]` | Touches du clavier et de la souris du profil, gardées dans `<racine>\touches\<nom>.ini` et données à la couche par `LARP_MNK_BINDINGS`. Voir [Les touches](#les-touches). Codes de sortie : 0 réussite, 1 lecture ou écriture impossible, 2 ligne de commande incorrecte ou valeur refusée, 3 refus (administrateur, dossier protégé, lien ou jonction, fichier importé invalide) ; après un refus, rien n'est écrit. |

Options :

- `--config <fichier ou dossier>` : les réglages du lanceur à lire, un fichier `jlvi.json` ou le dossier qui le
  contient. Permise avant ou après la commande ; donnée deux fois, la dernière l'emporte. Par défaut :
  `%LOCALAPPDATA%\JLVI\jlvi.json` (`donnees\jlvi.json` à côté de l'exe en [mode portable](#mode-portable)). Un fichier absent donne les réglages par défaut, avec son dossier pour racine ;
  rien n'est écrit. Exemple :

  ```powershell
  .\jlvi-launcher.exe --config D:\JLVI essai --profil JLVI-S
  ```

- `--profil <nom>` : le profil (casse ignorée). Facultative quand `jlvi.json` a un `profil_par_defaut`.
- `--jouer-quand-meme` : passe **seulement** le refus des shaders, et seulement quand il ne reste aucun autre refus.
  Le bilan est alors marqué « shaders non prêts ».
- `--memoire-video-quand-meme` : passe **seulement** le refus de la mémoire vidéo (le profil vise plus de 85 % de la
  mémoire vidéo de la carte), et seulement quand il ne reste aucun autre refus. Tout autre refus bloque toujours.
- `--sans-echec` (mode sans échec, idée reprise de larpcity #1879) : pour une partie qui plante au démarrage. Le
  profil est lancé avec les réglages les plus prudents, **sans être modifié** : `LARP_FRAME_GENERATION=off`,
  `LARP_RT=off` (pas de ray tracing), `LARP_DISPLAY_MODE=windowed`, `LARP_NO_MODS=1`, `LARP_ULTRAWIDE=0` ; le code
  tiers du profil, ses variables avancées ou expérimentales (`LARP_EXP_…`) et celles que le catalogue ne connaît pas
  sont laissés de côté, comme les réglages de la machine de `jlvi.json`. Les autres variables (image, commandes, jeu)
  et tous les arguments sont gardés. Le journal de la partie le dit dans son en-tête, et son bilan est montré mais
  pas ajouté à `parties.csv` : ses images par seconde ne se comparent pas à celles du profil. `LARP_RT` entre dans
  l'identité du manifeste chaud de la couche : le premier démarrage sans échec peut donc préparer des shaders plus
  longtemps.
- `--langue <fr, en ou auto>` : langue des textes, avant ou après la commande. Par défaut le champ `langue` de
  `jlvi.json`, sinon l'anglais ; `auto` suit la langue d'affichage de Windows (le français si ce n'est ni le français
  ni l'anglais).
- Pour `parametres` et `profil` : `--avance` permet de changer un réglage avancé ou de poser une variable que JLVI ne
  connaît pas ; `--json` écrit le résultat en JSON (et un échec en JSON sur la sortie d'erreur) ; une valeur qui
  commence par `--` se donne après `--`. Avant chaque écriture, l'ancienne version est gardée en instantané dans
  `<racine>\instantanes-reglages` (les 50 plus récents de chaque fichier).
- `--aide` (ou `-h`, `--help`, `/?`) affiche l'aide ; `--version` (ou `version`, `-V`) affiche la version.

Les codes de sortie sont dans le [dépannage](#codes-de-sortie-de-jlvi-launcherexe) (`parametres` et `profil` ont les
leurs, donnés là aussi).

## La fenêtre (`jlvi-lanceur.exe`)

`jlvi-lanceur.exe`, c'est le même lanceur dans une fenêtre. Lance-le depuis le dossier de la version, en session
normale (jamais en administrateur : il refuse, avec le code de sortie 3). Il lit les réglages par défaut,
`%LOCALAPPDATA%\JLVI\jlvi.json` (ou `donnees\jlvi.json` à côté de lui en [mode portable](#mode-portable)), et les profils de cette racine ; il n'a pas d'option `--config`. Une seule fenêtre
est ouverte à la fois : le relancer ramène la fenêtre déjà ouverte au premier plan. Ses textes suivent le réglage
`langue`, l'anglais par défaut. Tant qu'il n'y a pas de `jlvi.json`, elle s'ouvre sur la page Machine avec la
configuration proposée (voir [l'étape 0](#0-laisser-jlvi-se-régler-sur-ton-pc)).

Les pages sont dans une barre latérale ; À propos est en bas. **Ctrl+1** à **Ctrl+9** ouvrent le premier au neuvième onglet, dans l'ordre de la barre, et **Ctrl+0** le dixième (par la place des touches : ils marchent aussi en AZERTY).

| Page | Ce qu'elle montre et ce qu'elle fait |
|---|---|
| **Jouer** | Choix du profil, le verdict et le résumé des douze gardes de l'essai à blanc, le bouton **Jouer**, puis la liste des gardes et la fiche du profil (paquet et empreinte, copie des sauvegardes, préréglage, shaders, taille de rendu). **Lancer en mode sans échec…**, après une confirmation, lance le même profil comme `jouer --sans-echec`, sans le modifier. Sous le seul refus des shaders, **Jouer quand même…** demande d'abord une confirmation ; le refus de la mémoire vidéo ne se passe qu'en ligne de commande. La partie tourne en tâche de fond avec les mêmes étapes que `jouer` (rattrapage des bilans manquants compris) : la fenêtre est réduite pendant la partie et revient à la fin. La page relit l'état de la partie au plus toutes les 5 secondes, sans animation, suit la chauffe des shaders en direct et montre le dernier bloc de 5 secondes de la partie. **Arrêter le jeu…**, après une confirmation, demande d'abord au jeu de se fermer, comme le bouton de fermeture de sa fenêtre, puis l'arrête de force 15 secondes plus tard s'il est encore ouvert ; il n'arrête jamais que le jeu lancé par cette fenêtre, et la progression non sauvegardée est perdue. Après la partie : le diagnostic de sortie, les alertes sur les dossiers et le bilan de la dernière partie. |
| **Profils** | Les profils valides de la racine, et les fichiers refusés avec leur raison. La fiche du profil choisi : paquet (en lecture seule, avec la version de la couche lue sur la première ligne de son `BUILD.txt`), copie des sauvegardes, cache et lancement, instantanés, et **Enregistrer le paquet…** (après une confirmation). La partie du préréglage montre aussi la taille de rendu. Sous la copie des sauvegardes, **Importer les sauvegardes…** fait ce que fait `importer-sauvegardes`, après une confirmation qui nomme la source et la copie ; **Chercher des sauvegardes sur ce PC** montre, en lecture seule, les dossiers de données des autres lanceurs (larp, LarpCity, vodka, victory, MiniXS sous `%LOCALAPPDATA%`, `%APPDATA%\app.skuza.vodka` de vodka, le dossier `data` du jeu de chaque profil) qui ont des sauvegardes d'histoire lisibles, de la plus récente à la plus ancienne, jamais un dossier sous la racine de JLVI ni un dossier atteint par un lien ou une jonction ; **Prendre comme source** l'écrit dans le champ `source_des_sauvegardes` du profil, avec les contrôles de la page Paramètres (idée reprise du lanceur de vodka 0.7.0). **Essai à blanc** montre les douze gardes ; **Jouer avec ce profil** ouvre la page Jouer sur lui. Aussi les dossiers protégés. **Nouveau profil…** copie un profil existant ou un exemple du dépôt sous un nouveau nom vérifié, avec sa propre copie des sauvegardes (`{racine}\donnees\{nom}`). **Importer un profil…** montre d'abord l'exe qu'il lancerait et son empreinte, avec l'avertissement sur [les profils reçus d'un tiers](#1-écrire-un-profil) ; il n'est enregistré qu'après une confirmation, et jamais par-dessus un profil existant. **Importer mes sauvegardes d'un autre lanceur…** ouvre un assistant en trois étapes : les sauvegardes trouvées sur ce PC (lanceur, dossier, dernière sauvegarde, nombre de fichiers) ou un dossier choisi à la main, puis le profil qui les reçoit (un profil sans copie des sauvegardes, ou un nouveau), puis une confirmation et la copie vérifiée. Quand au moins une source est trouvée et qu'aucun profil n'a encore de copie, la page le propose en haut. Voir [Tu viens d'un autre lanceur](docs/fr/profils.md#tu-viens-dun-autre-lanceur). |
| **Shaders** | Où en est la chauffe des shaders, d'après le dernier journal de partie, lu même pendant que le jeu l'écrit, relu toutes les 5 secondes tant que la page est affichée et la fenêtre visible. **Préparer les shaders** donne la même réponse que `preparer-shaders` pour le profil choisi. **Supprimer le cache…** vide le cache des shaders déclaré par un profil, après une confirmation qui montre son chemin final, sa taille et son nombre de fichiers : jamais automatiquement, jamais selon la date des fichiers, et jamais un lien ou une jonction, les dossiers du jeu, d'un paquet ou des sauvegardes, la racine de JLVI, un dossier du système ou la racine d'un disque. Le dossier du cache reste, vide. |
| **Bilans** | Toutes les parties de `parties.csv`, de la plus récente à la plus ancienne, et le bilan détaillé d'une partie choisie, refait d'après son journal. **Comparer deux profils** (pour un préréglage, si tu veux) fait la moyenne de leurs vraies images par seconde et de leur tenue des 30 i/s ; les parties aux shaders non prêts sont écartées, et avec moins de deux parties d'un côté, la comparaison dit que c'est trop peu pour conclure. |
| **Journal** | Les dernières lignes de `jlvi.log`, la plus récente en premier, filtrées par sorte : tout, erreurs et avertissements, refus, copies, lancements. **Suivre en direct** montre le journal de la partie en cours (ou de la dernière), relu au plus toutes les 5 secondes tant que la page est affichée. **Copier une version assainie** écrit une copie d'un journal de partie dans `<racine>\journaux\partage`, avec ton dossier de profil Windows, ton nom d'utilisateur et le nom de ton PC remplacés : c'est toi qui la joins, rien n'est envoyé. |
| **Diagnostic** | Ce que JLVI lit du PC, comme la commande `diagnostic` (fichiers d'échange de tous les disques additionnés), puis la taille de rendu de chaque profil, ou TAAU. **Relire les valeurs** les relit. |
| **Dépendances** | Pour le profil choisi, les composants que la couche charge à côté de l'exe du paquet : Agility SDK (`D3D12Core.dll`), DLSS, DLSS Ray Reconstruction, Streamline, FSR, XeSS et SDL3. L'empreinte SHA-256 de chaque fichier est comparée à celle que la couche JLVI épingle dans son `scripts\get-runtimes.ps1` : présent et conforme, autre version, incomplet ou absent, à quoi sert le composant, et si le profil s'en sert. Pour ce qui manque, la page montre la commande du `get-runtimes.ps1` du paquet avec les seuls composants manquants, à copier et lancer toi-même dans un PowerShell normal : ce script télécharge chez les éditeurs et écrit dans le dossier du paquet, il faut donc ensuite enregistrer de nouveau le paquet. JLVI lui-même ne télécharge rien, ne lance rien et n'y écrit rien. |
| **Machine** | Le relevé de ce PC en lecture seule, comme `machine`, et la configuration recommandée avec la raison de chaque réglage, comme `configurer`. « Enregistrer cette configuration » écrit exactement la proposition affichée ; remplacer un `jlvi.json` existant demande une confirmation. Une fois la configuration enregistrée, si des sauvegardes d'un autre lanceur sont trouvées et qu'aucun profil n'a encore de copie, la page propose l'assistant « Importer mes sauvegardes d'un autre lanceur… ». |
| **Mods** (lanceur 0.4.0) | Les fichiers `.dll` et `.asi` que tu poses toi-même dans le dossier de mods du profil (`<racine>\mods\<profil>`, un sous-dossier par mod), chacun activé un par un après un avertissement (code tiers, jamais en ligne, à tes risques). La prise en charge est allumée par défaut avec zéro mod : le dossier est créé vide, et rien n'est chargé tant qu'un fichier n'est pas activé. La liste va à la couche par `LARP_SCRIPT_HOOKS`, seulement pour une couche qui la lit ; `LARP_NO_MODS=1` reste posée. JLVI ne télécharge, ne copie et ne lance rien. La page Machine propose aussi une qualité graphique (Basse à Ultra) d'après la mémoire vidéo et vive, la page Diagnostic a le mode diagnostic, les vérifications du cache (type de disque, exclusion de Defender : lecture seule) et **Préparer un rapport** (un zip local des journaux assainis, rien n'est envoyé), et la page Touches les schémas Classique et Standard : voir [CHANGELOG.fr.md](CHANGELOG.fr.md). |
| **Paramètres** | Tous les réglages de `jlvi.json` et du profil choisi, construits d'après le schéma du lanceur, en trois sections : réglages de JLVI, profil choisi, variables. Chaque champ montre son libellé, sa description, sa valeur, ses valeurs permises, sa valeur par défaut et l'effet d'un changement ; **Enregistrer** et **Valeur par défaut** passent par les mêmes contrôles que `parametres` et `profil`, et un refus s'affiche sous le champ. Le mode avancé montre les champs avancés, avec un avertissement. Les profils se créent, se dupliquent, se renomment et se suppriment (avec confirmation), et toute la configuration s'exporte vers un fichier `.json` ou s'importe depuis lui, par un chemin que tu saisis. En bas, la section **Mises à jour** : voir [Les mises à jour](#les-mises-à-jour). |
| **Touches** | Les touches du clavier et de la souris du profil choisi, groupe par groupe (à pied, véhicule, avion, caméra, menus, souris et sensibilité) : les touches de chaque action en puces, **Changer** attend l'appui d'une touche ou d'un bouton de la souris, puis ajouter, retirer et valeur du paquet ; les réglages de la souris avec un curseur ; les conflits en avertissement ; export, import et **Tout remettre comme le paquet…** (après une confirmation) ; la disposition du clavier et son adaptation. Voir [Les touches](#les-touches). |
| **À propos** | Version, identifiant de construction, emplacement des réglages et des données (et mode portable), licence et crédits, embarqués dans l'exe. Une version publiée a un bouton **Ouvrir la page des versions** qui ouvre la page des versions de son dépôt public dans ton navigateur, et rien d'autre (chercher, télécharger et installer une mise à jour depuis JLVI se fait dans Paramètres : voir [Les mises à jour](#les-mises-à-jour)) ; compare l'empreinte de ce que tu télécharges avec `SHA256SUMS.txt`. **Vérifier un téléchargement** le fait pour toi, comme `verifier-sommes` : tape le chemin complet de `SHA256SUMS.txt` (chaque fichier qu'il nomme est relu), ou d'un seul fichier et colle son empreinte annoncée ; le résultat montre chaque fichier et le verdict. La vérification tourne hors du fil de la fenêtre, ne lit que les fichiers nommés et n'écrit rien. Le bouton **Rejoindre notre Discord**, ici et en bas de la barre latérale, ouvre l'invitation au serveur Discord du projet (`https://discord.gg/W9fQn59dgT`, fixée dans l'exe) de la même façon que la page des versions : ces deux adresses sont les seules que JLVI ouvre. |

Shaders, Bilans, Journal, Diagnostic et À propos lisent seulement, sauf les boutons nommés ci-dessus. La page elle-même
ne donne jamais de programme à lancer : Jouer et Profils n'envoient qu'un nom de profil (cherché parmi les profils de
la racine, comme `--profil`) et le choix « Jouer quand même » ; les autres pages envoient des noms de profils ou de
journaux, des valeurs de réglages, et pour l'export et l'import le chemin d'un fichier `.json`, chacun contrôlé par le
lanceur avant toute écriture. Comme en ligne de commande, fermer JLVI ne ferme pas le jeu ; tant que JLVI travaille
encore pour une partie (vérifications, copie de sécurité de tes sauvegardes, bilan), fermer la fenêtre demande d'abord
une confirmation. La fenêtre range les données de sa WebView dans `%LOCALAPPDATA%\JLVI\webview`
(`donnees\webview` en mode portable). La page elle-même n'autorise
aucune origine distante et ne fait aucune requête ; le seul code réseau est la recherche des mises à jour, faite par
le lanceur en Rust (voir [Les mises à jour](#les-mises-à-jour)).

## Les mises à jour

Jusqu'au lanceur 0.2.0, JLVI n'avait aucun code réseau. Depuis la 0.3.0, à la demande de l'utilisateur, la fenêtre
peut chercher, télécharger et installer une nouvelle version depuis le dépôt GitHub public du projet
(`github.com/Alekesiii/JLVI`). C'est le seul accès réseau de JLVI, et il est volontairement étroit. Tout est dans la
section **Mises à jour**, en bas de la page **Paramètres** ; quand une version plus récente est trouvée, une pastille
discrète **Mise à jour disponible** paraît au-dessus du bouton Discord de la barre latérale.

1. **Rechercher.** Une seule requête HTTPS GET à l'API des versions de GitHub pour ce dépôt, exactement
   (`/repos/Alekesiii/JLVI/releases/latest`) : à l'ouverture de la fenêtre si **Rechercher des mises à jour au
   démarrage** est allumé (il l'est par défaut ; il se coupe dans cette section), et à chaque clic sur **Rechercher
   des mises à jour**. Réglage coupé, aucune requête au démarrage. Le réglage est dans
   `<racine>\mises-a-jour\reglage.json` ; un fichier illisible vaut « coupé ». La réponse est comparée (SemVer) à la
   version de ce lanceur, lue dans le nom de l'installateur de la version (`JLVI-launcher-<x.y.z>-windows-x64-setup.exe`),
   et à la version de la couche de chaque profil JLVI, lue sur la première ligne du `BUILD.txt` de son paquet. Le
   titre et les notes de la version s'affichent en texte brut : rien n'y est interprété comme du HTML. Un brouillon ou
   une préversion est refusé.
2. **Télécharger et vérifier**, seulement après ton clic : `SHA256SUMS.txt`, puis le zip de la version
   (`JLVI-<version>-windows-x64.zip`), vont dans `<racine>\mises-a-jour\<version>\`
   (`%LOCALAPPDATA%\JLVI\mises-a-jour\…`), avec une barre de progression et un bouton **Annuler**. Les tailles sont
   bornées (512 Mo pour le zip, 64 Ko pour la liste, 1 Mo pour la réponse de l'API) et doivent être celles que l'API
   annonce. L'empreinte SHA-256 du zip doit être celle de sa ligne de `SHA256SUMS.txt` et, quand l'API la donne, celle
   (`digest`) que GitHub calcule lui-même ; toute différence refuse le zip et le supprime. Un zip déjà là et toujours
   conforme est repris.
   **Limite de cette vérification :** `SHA256SUMS.txt` et le zip viennent de la même page des versions. L'empreinte
   prouve que le zip est intact et que c'est celui que la page annonce ; elle ne prouve pas qui l'a publié. Quelqu'un
   qui prendrait le compte GitHub pourrait remplacer les deux. (Les programmes ne sont pas encore signés.)
3. **Installer**, après une confirmation qui montre le dossier : le zip vérifié est décompressé dans un **nouveau
   dossier à côté de l'installation actuelle** (`JLVI-<version>` à côté du dossier qui contient `launcher\` quand le
   lanceur tourne depuis une version décompressée, sinon à côté du paquet du premier profil JLVI, sinon dans
   `<racine>\versions\`), jamais par-dessus un dossier existant (`-2`, `-3`… sont ajoutés), jamais dans le dossier du
   jeu, des sauvegardes, d'un paquet ou d'un autre lanceur (les mêmes gardes que le reste de JLVI). Le zip est lu par
   le lanceur lui-même : zip simple seulement, noms contrôlés (ni `..`, ni chemin absolu, ni lecteur ou flux NTFS, ni
   nom réservé de Windows, ni doublon), tailles bornées, CRC vérifiés ; un échec retire le dossier partiel. Rien de ce
   qui est téléchargé n'est exécuté. Tes profils, copies des sauvegardes, caches et journaux restent dans la racine de
   JLVI : rien n'est perdu, et l'ancienne version n'est pas touchée.
4. **Faire viser le nouveau paquet à un profil** (profils JLVI seulement, après confirmation) : `paquet.dossier` du
   profil devient le nouveau dossier, `sha256_debut` et `sha256` sont relevés sur le nouvel exe, puis le paquet est
   enregistré de nouveau, comme le ferait **Enregistrer le paquet**. Le cache et la copie des sauvegardes du profil ne
   changent pas. Tu peux revenir en arrière dans Paramètres.
5. **Ouvrir le nouveau lanceur**, après confirmation (refusé pendant une partie) : son `launcher\jlvi-lanceur.exe` est
   d'abord vérifié avec `launcher\empreintes-sha256.txt` du zip vérifié ; puis cette fenêtre se ferme, rend le verrou
   de la fenêtre unique et lance le nouveau lanceur, sans argument ni élévation. Tu peux aussi le lancer toi-même plus
   tard. Tauri ne sait pas remplacer un exe en cours d'exécution à sa place : le nouveau lanceur reste donc dans son
   nouveau dossier, et tes raccourcis visent l'ancien tant que tu ne les changes pas.

Règles du réseau, vérifiées par `outils\verifier-securite.ps1` et par les tests : les seules adresses permises,
contrôlées avant chaque requête et après chaque redirection, sont
`https://api.github.com/repos/Alekesiii/JLVI/releases/latest`,
`https://github.com/Alekesiii/JLVI/releases/download/<étiquette>/<fichier>` et les hôtes de fichiers de GitHub vers
lesquels il redirige (`release-assets.githubusercontent.com`, `objects.githubusercontent.com`, chemin
`/github-production-release-asset/…`). HTTPS seulement (TLS 1.2 ou 1.3, certificat vérifié par Windows), sans
redirection automatique, sans témoin, sans authentification, avec le mandataire du système. Les requêtes passent par
la pile HTTPS de Windows (WinHTTP, par la crate `windows-sys` déjà présente) : aucune crate réseau n'a été ajoutée, et
la compilation reste hors ligne. Dans tout le dépôt, seuls `jlvi-ui\src\mises_a_jour.rs`, les fichiers de
`jlvi-ui\src\mises_a_jour\` et une ligne de `jlvi-ui\Cargo.toml` peuvent citer WinHTTP ou l'API des versions de
GitHub. La page elle-même n'a toujours aucun accès réseau (CSP), Tauri n'a ni greffon HTTP ni greffon de mise à jour,
ni d'autre permission que les commandes du lanceur, et `jlvi-launcher.exe` (la ligne de commande) n'a aucun code
réseau. JLVI n'envoie ni statistiques ni rapport.

## La chauffe des shaders (premier démarrage long)

La couche traduit les programmes graphiques de la console et crée des **pipelines** pour ta carte graphique. Elle
les garde dans le cache du profil (`LARP_CACHE_DIR`). Avec un cache vide, la partie commence par une longue
compilation : la couche affiche un bandeau de compilation, l'image saccade et le processeur tourne à fond. Les textes
du lanceur l'estiment à 15 à 45 minutes ; c'est un ordre de grandeur, pas une mesure faite sur ton PC.

Avec ce dump, les shaders ne se préparent pas hors du jeu : ses archives sont des RPF, sans conteneur de programmes
que la couche sache lire sans jouer. **Le cache se remplit en jouant**, et JLVI guide cette chauffe.

Au premier lancement :

1. `jouer` refuse : « Shaders non prêts : 0 pipelines sur 50 000. » La garde des shaders compte les pipelines du
   cache et les compare au seuil du profil (`pipelines_minimum`, 50 000 par défaut). Quand c'est le seul refus, JLVI
   le dit et donne la commande suivante.
2. Lance une **partie de chauffe** :

   ```powershell
   .\jlvi-launcher.exe jouer --profil JLVI-S --jouer-quand-meme
   ```

   Au démarrage, la couche met en file les pipelines des parties précédentes et les refait. La console suit cela en
   direct : « Préparation des shaders : N restants sur M… », une ligne au plus toutes les 5 secondes de journal,
   puis « Shaders prêts » dès que toute la file est faite. Joue normalement, en te déplaçant dans le monde, jusqu'à
   ce que le bandeau de compilation disparaisse, puis quitte le jeu proprement.
3. À la fin, JLVI donne le verdict de la chauffe du démarrage : chaud, froid ou pas encore jugé. Si la partie laisse
   le paquet **chaud** (démarrage chaud, ou toute la file refaite pendant la partie), JLVI **s'en souvient** : il
   note le paquet dans `shaders-chauds.json` sous sa racine, par l'empreinte SHA-256 de l'exe du paquet, avec la
   version du pilote NVIDIA relevée avant la partie. Si la file n'était pas finie, rien n'est noté : rejoue jusqu'à
   ce qu'elle le soit.
4. Le bilan d'une partie de chauffe est marqué « shaders non prêts » : il compte de la compilation et ne se compare
   pas aux autres.
5. Ensuite, la garde des shaders laisse jouer ce paquet tant que ni son exe ni le pilote NVIDIA ne changent. L'essai
   à blanc le montre : « shaders chauds : paquet mémorisé chaud pour le pilote … ».

Pour savoir où en est un profil sans rien lancer :

```powershell
.\jlvi-launcher.exe preparer-shaders --profil JLVI-S
```

La commande explique pourquoi ce jeu ne se prépare pas hors partie, montre l'état mémorisé de la chauffe du paquet
(chaud pour quel pilote, aucune mémoire, mémoire d'un autre pilote ou d'un autre exe) et le verdict de la garde des
shaders. Le code 0 veut dire qu'il n'y a rien à préparer ; le code 3, qu'une partie de chauffe reste à faire, et la
commande à lancer est affichée.

Bon à savoir :

- **La mémoire vaut pour un exe et un pilote.** Une nouvelle version du paquet (nouvelle empreinte) ou un nouveau
  pilote NVIDIA la rend caduque : la garde le dit, et revient au comptage des pipelines. La mémoire demande la
  version du pilote NVIDIA ; quand elle ne se lit pas, rien n'est noté et c'est le comptage qui décide.
- **Nouveau pilote, nouvelle carte.** Les couches larp rangent leurs pipelines dans un dossier par carte et par
  pilote : après une mise à jour du pilote, la garde refuse de nouveau (« nouveau pilote détecté ») et une nouvelle
  chauffe est nécessaire. L'ancien dossier reste en place. Un dossier de pipelines commencé pour une autre carte (par
  exemple la carte intégrée choisie à la place de la carte NVIDIA) n'est jamais couvert par la mémoire. Les couches
  vodka et JLVI rangent tout dans un seul dossier `blobs`, mais le premier démarrage après une mise à jour du pilote
  reste plus long : le pilote reconstruit son propre cache.
- **Sur un portable à deux cartes**, vérifie que le jeu tourne sur la carte rapide et non sur la carte intégrée
  (`diagnostic` montre le GPU préféré de l'exe).
- **JLVI ne supprime jamais un cache de shaders de lui-même.** Ne supprime pas non plus un cache en te fiant aux
  dates des fichiers : des pipelines anciens servent encore.
- **Le contrôle se désactive** pour un profil avec `"pipelines_minimum": 0`, au prix de bilans faussés tant que le
  cache n'est pas chaud.
- **Dans le journal de la partie**, la couche annonce la file au démarrage (`earlier runs are queued listed=N`), puis
  donne toutes les 5 secondes le nombre de pipelines encore en création (`(N being made)`). C'est ce que JLVI lit
  pour le suivi en direct et pour le verdict.

## Le bilan de fin de partie

À la fin de chaque partie lancée par `jouer`, JLVI lit le journal de la partie, affiche son bilan et ajoute une
ligne à `parties.csv`. Tu peux aussi refaire le bilan de n'importe quel journal :

```powershell
.\jlvi-launcher.exe bilan "$env:LOCALAPPDATA\JLVI\journaux\JLVI-S-20261211-210405.log"
.\jlvi-launcher.exe bilan <journal> --json
```

Comment il mesure :

- La mesure commence **30 s après l'entrée dans le monde** (la première ligne d'images par seconde à 500 objets
  dessinés ou plus). Il faut au moins 40 s dans le monde, sinon le bilan dit « rien à mesurer ».
- Elle se fait **par blocs d'environ 5 s**, d'après les lignes de rythme de la couche. Les blocs de menu ou de pause
  (moins de 300 objets par image) sont écartés et comptés à part.

Ce qu'il donne :

| Ligne | Sens |
|---|---|
| Vraies images par seconde | Images rendues par le jeu dans les blocs gardés, divisées par leurs secondes. Les images intercalées par la génération d'images n'y sont pas. Avec la médiane des blocs et le bloc le plus lent. |
| Tenue des 30 i/s | Part des blocs à 29,5 i/s ou plus, et plus longue chute sous ce seuil, en secondes. |
| Saccades | Blocs qui contiennent une image de 100 ms ou plus, et la pire image. |
| Objets dessinés par image | Moyenne : une idée de la charge de la scène. |
| Affichage | Taille de la fenêtre de jeu, rendu DLSS, bascules Alt+Entrée. JLVI avertit quand la fenêtre est plus petite que la sortie. |
| Fin de partie | Toujours la dernière ligne, même sans mesure : si le journal nomme une perte de la carte graphique (`0x887A0004` à `0x887A0007`, `DEVICE_REMOVED`, `DEVICE_HUNG`, `DEVICE_RESET`), le code, le nombre de lignes et l'heure UTC de la première ; sinon « aucune perte ». En JSON (`--json`), le champ `card_lost`. |

`parties.csv` (dans `journaux\`) garde une ligne par partie mesurée, au format machine (point décimal), avec le
profil, l'empreinte de l'exe du paquet, le préréglage et l'état des shaders au lancement.

Pour comparer deux profils honnêtement : même état du PC (sur secteur, mêmes programmes ouverts), shaders chauds,
mêmes réglages, plusieurs parties de chaque côté. Une seule partie ne suffit pas à conclure.

### Rattraper un bilan (`bilan --rattraper`)

Fermer la console pendant une partie ne ferme pas le jeu, mais ni la fin de la partie, ni son bilan, ni sa ligne de
`parties.csv` ne sont alors faits. Une telle partie est **rattrapée** au début du `jouer` suivant (pas d'un essai à
blanc, qui n'écrit rien), ou tout de suite avec :

```powershell
.\jlvi-launcher.exe bilan --rattraper
```

Utilise-la après avoir fermé une console par erreur pendant une partie, ou avant de comparer des profils, pour que
`parties.csv` ait toutes les parties. Elle ne prend ni journal ni `--json` ; `--config` choisit les réglages, donc la
racine dont le dossier `journaux\` est lu.

Pour chaque journal de partie de `journaux\` qui commence par l'en-tête de JLVI et n'a pas de marque de fin :

- si le jeu y écrit encore, la partie est laissée pour plus tard : « Le jeu écrit encore dans … : son bilan sera
  rattrapé une fois la partie finie. » ;
- sinon, JLVI reprend dans l'en-tête du journal le profil, l'empreinte de l'exe du paquet, le préréglage et
  « shaders prêts » (le profil, s'il y manque, dans `jlvi.log` ; le préréglage et l'état des shaders restent vides
  quand l'en-tête ne les a pas, ils ne sont jamais devinés). Il affiche « Partie du … sans bilan (…) : bilan fait
  maintenant. » et le bilan, ajoute la ligne à `parties.csv` une seule fois, clôt le journal (marque de fin au code de
  sortie inconnu) et note le rattrapage dans `jlvi.log` ;
- un journal dont le profil (en-tête, puis `jlvi.log`) ou l'empreinte reste introuvable est ignoré avec un message
  (« Journal … ignoré ») : rien n'est ajouté à `parties.csv` et le journal n'est pas modifié ; `bilan <journal>` peut
  toujours en faire le bilan ;
- si le journal ne se lit pas, ou si `parties.csv` ne peut pas être écrit, le message le dit et le journal reste
  ouvert : le rattrapage suivant le reprend.

La commande finit par « Parties sans bilan rattrapées : N. », ou par « Aucune partie sans bilan à rattraper dans … ».
Code de sortie 0, même quand une partie tourne encore ; 1 quand un journal a été ignoré ou n'a pas pu être rattrapé,
ou quand le dossier des journaux ne se lit pas.

**Une partie n'a jamais deux lignes dans `parties.csv`.** La fin normale d'une partie et chaque rattrapage ajoutent
leur ligne sous le même verrou, le fichier `parties.csv.verrou` à côté de `parties.csv`, et seulement si la colonne
`log` n'a pas encore ce journal. C'est vrai aussi quand deux consoles rattrapent en même temps, ou quand un
rattrapage s'est arrêté entre l'ajout et la clôture du journal : le suivant trouve la ligne, n'ajoute rien et clôt le
journal (« … a déjà sa ligne dans parties.csv »). Le fichier verrou reste en place : seule son ouverture exclusive
compte, et Windows le rend à la fin du processus, même après un arrêt brutal. Un lanceur attend au plus 10 secondes
qu'un autre le rende ; au-delà, c'est une erreur d'écriture (code 1) et le journal sera rattrapé plus tard.

## Les touches

La page **Touches** de la fenêtre, et `jlvi-launcher.exe touches …`, changent les touches du clavier et de la souris
que la couche donne au jeu, profil par profil : chaque action du `bindings.ini` de la couche (les boutons A, B, X, Y,
LB, RB, LT, RT, LS, RS, la croix, Menu et View, les deux sticks, et les actions nommées comme Headlights, QuickThrow,
Dive, Handbrake ou Focus) et ses réglages de la souris (sensibilités, axe vertical inversé, mode de course, icônes
des boutons…).

- **Où elles sont rangées.** Jamais dans le dossier du paquet ni dans celui du jeu. Le premier changement copie les
  touches que la couche lirait sans JLVI (le `bindings.ini` du paquet, sinon celles de la couche) dans
  `<racine>\touches\<PROFIL>.ini`, et seul ce fichier change ensuite : écriture atomique, ancienne version gardée
  dans `touches\instantanes` (une par minute au plus, jamais retirée). Dès lors, chaque lancement pose
  `LARP_MNK_BINDINGS` sur le chemin final de ce fichier ; la variable est tenue par JLVI, et une valeur du profil est
  remplacée. Sans ce fichier, rien ne change : la couche trouve son `bindings.ini` elle-même, comme avant. Renommer un
  profil renomme son fichier ; supprimer un profil met son fichier de côté dans `touches\instantanes`.
- **Changer une touche.** Chaque action montre ses touches en puces, avec **Changer** (attend l'appui d'une touche ou
  d'un bouton de la souris ; Échap annule), **Ajouter une touche**, **Retirer** et **Valeur du paquet**. Le nom
  enregistré est celui que la couche lira : une touche virtuelle de Windows, donc, pour une lettre, la lettre
  imprimée sur la touche dans la disposition de ton clavier. Les réglages ont un curseur, un interrupteur ou une liste.
  Ajouter ou retirer une touche part du fichier tel qu'il est sur le disque (le menu F10 a pu le réécrire), et la page
  relit le fichier quand la fenêtre revient au premier plan.
- **Quand ça s'applique.** Selon sa version, la couche lit le fichier au lancement du jeu, ou aussi pendant la partie
  (vodka 0.6.2 et après) : un changement fait dans JLVI pendant une partie vaut au plus tard pour la suivante. En jeu,
  le menu F10 de la couche (Controls) applique les changements tout de suite et les écrit dans ce même fichier.
- **Zoom de lunette.** **Molette pour zoomer à la lunette** (`ScrollScopeZoom`, ou `LARP_SCROLL_SCOPE_ZOOM`) fait
  zoomer la molette dans la lunette d'un fusil de précision au lieu de changer d'arme. Coupé par défaut.
- **Contrôles.** Chaque valeur est vérifiée avant toute écriture : un nom de touche inconnu, deux touches pour une
  action qui n'en prend qu'une, ou une valeur hors bornes sont refusés, car la couche refuserait le fichier entier et
  éteindrait le clavier et la souris. Un fichier importé est vérifié en entier, et refusé sans rien écrire si la couche
  ne pourrait pas le lire. Les conflits (une touche sur deux actions qui agissent en même temps, ou une touche que la
  couche garde pour elle, comme F10) s'affichent en avertissement.
- **Claviers AZERTY et QWERTZ.** Les touches du paquet sont pensées pour un clavier QWERTY (W, A, S, D pour se
  déplacer). Deux moyens, jamais les deux à la fois :
  - **Lecture des lettres** (`KeyboardLayout` dans le fichier, ou `LARP_KEYBOARD_LAYOUT` dans le profil, qui
    l'emporte), pour une couche qui l'a (couche JLVI avec les fonctions de jeu de MiniXS) : *automatique* lit la lettre
    imprimée sur la touche (défaut de la couche) ; *par position* lit chaque lettre à sa place sur un clavier QWERTY,
    quelle que soit la disposition de Windows, et W, A, S, D restent sous les mêmes doigts (conseillé pour l'AZERTY) ;
    *AZERTY* et *QWERTZ* font de même sans demander à Windows.
  - **Adapter les lettres** (lecture automatique seulement) échange A et Q, W et Z (AZERTY) ou Y et Z (QWERTZ) dans
    toutes les actions, une seule fois : une ligne de commentaire marque le fichier, un second appui ne change rien, et
    **Remettre les lettres du QWERTY** défait l'échange. Le bouton est grisé tant que la couche lit par position.
    Passer la lecture à un mode par position (dans cette page, dans Paramètres ou en jeu par F10) remet d'abord les
    lettres que le bouton avait échangées, dans la même écriture ; JLVI le vérifie encore avant chaque partie, et les
    lettres ne sont jamais échangées deux fois.

```powershell
jlvi-launcher.exe touches lister --profil G7
jlvi-launcher.exe touches modifier --profil G7 --cle Headlights --valeur J
jlvi-launcher.exe touches modifier --profil G7 --cle A --valeur "Shift, Mouse5"
jlvi-launcher.exe touches defaut --profil G7 --cle Headlights          # ou --tout pour tout remettre
jlvi-launcher.exe touches exporter --profil G7 --fichier C:\Jeux\mes-touches.ini
jlvi-launcher.exe touches importer --profil G7 --fichier C:\Jeux\mes-touches.ini
jlvi-launcher.exe touches adapter --profil G7 --disposition azerty
jlvi-launcher.exe touches adapter --profil G7 --disposition qwerty       # remet les lettres échangées
jlvi-launcher.exe touches modifier --profil G7 --cle KeyboardLayout --valeur physical
```

## Les fonctions de la couche que JLVI règle

Pour une couche qui les lit (la couche JLVI avec les fonctions de jeu de MiniXS v2.1.2), JLVI pose lui-même quelques
variables. Il cherche leurs noms dans l'exe de la couche, en lecture seule, avant chaque lancement : une variable
qu'une couche ne lit pas changerait pour rien l'identité de son manifeste chaud des pipelines (démarrage lourd), et
les paquets plus anciens n'en reçoivent donc aucune. L'essai à blanc les montre parmi les ajouts de JLVI.

- **Champ de vision.** `LARP_FOV_THIRD_ON_FOOT`, `LARP_FOV_THIRD_VEHICLE`, `LARP_FOV_FIRST_ON_FOOT` et
  `LARP_FOV_FIRST_VEHICLE` (page Paramètres) : degrés horizontaux en 16:9, de 80 à 120 par pas de 5 ; non posées, la
  vue du jeu. Quand aucune n'est posée, JLVI passe `LARP_FOV=0` : le crochet n'est pas posé, le jeu n'est pas modifié.
- **Synchro F10.** JLVI pose `LARP_LAUNCHER_SYNC=1` (un profil peut la couper avec 0) et `LARP_F10_SYNC_PATH` sur
  `<racine>\f10-sync\<PROFIL>.json` (une valeur du profil est remplacée). En jeu, F10 peut alors changer ce que fixe
  une variable du profil, et il écrit chaque changement dans ce fichier : `{"version": 1, "updated_unix_ms": …,
  "changes": {clé de settings.ini: valeur}, "env": {VARIABLE: valeur, ou "" pour la retirer}}`. À la fin de la partie
  (ou avant la suivante, si JLVI n'a pas vu la fin), JLVI lit le fichier, montre les changements, reporte les variables
  de `env` dans le profil avec un instantané de l'ancienne version et les refus de la page Paramètres hors du mode
  avancé (variable inconnue, avancée, tenue par JLVI, de code tiers, chemin, ou valeur d'un autre type : cette variable
  seule est écartée), puis met le fichier de côté dans `<racine>\f10-sync\lus` (les 50 plus récents de chaque profil
  sont gardés). Un fichier d'un autre format, trop grand ou d'une autre version ne change rien et est mis de côté lui
  aussi. Rien n'est écrit dans le dossier du jeu ni dans un paquet.
- **Curseur à la manette.** `LARP_HIDE_PAD_CURSOR=1` (nom de vodka) cache le curseur de la souris pendant qu'une
  manette sert ; JLVI pose aussi l'ancien nom de MiniXS, `LARP_GAMEPAD_HIDE_CURSOR`, pour une couche qui ne lit que
  lui.
- **Captures F12.** `LARP_SCREENSHOT_DIR` : la page Paramètres propose `{racine}\captures\{nom}`, sous la racine de
  JLVI ; un dossier dans le jeu, dans un paquet ou dans des sauvegardes est refusé.

## Les gardes

Avant chaque partie et chaque essai, JLVI passe douze vérifications, dans cet ordre. Chacune rend **OK**,
**Avertissement** (signalé, la partie peut se lancer) ou **Refus** (rien n'est lancé).

| # | Garde | Refus quand… | Que faire |
|---|---|---|---|
| 1 | Pas en administrateur | JLVI tourne en administrateur, ou l'élévation ne se lit pas. | Ferme la console et rouvre-la normalement. |
| 2 | Aucun jeu ouvert | Un processus dont le nom commence par `larp`, `vodka`, `jlvi`, `MiniXS` ou `victory` tourne déjà (le lanceur excepté), ou la liste des processus ne se lit pas. | Ferme l'autre partie ou l'autre lanceur. Deux parties ne partagent jamais une copie ni un cache. |
| 3 | Aucune série de mesures | Le fichier drapeau d'une série de mesures existe (`drapeau_banc` de `jlvi.json`), ou sa présence ne se lit pas. JLVI le lit seulement. | Attends la fin de la série. Sans ce fichier, la garde passe. |
| 4 | Une copie, pas les vraies sauvegardes | Le dossier du jeu est inconnu (ni champ `jeu`, ni `game-dir.txt` lisible), la copie n'existe pas, ou son chemin final (jonctions suivies) mène à un dossier protégé : tes vraies sauvegardes, la source de la copie, le dossier du jeu ou du paquet, ou le dossier par défaut d'un autre lanceur. | Importe la copie (`importer-sauvegardes`), ou corrige `donnees`. |
| 5 | Données et cache propres à JLVI | Le profil n'est pas isolé : cache ou dossier de travail dans le dossier du jeu ou dans un dossier protégé, cache et copie qui se recouvrent, chemin réseau… | Mets `donnees` et `cache` sous la racine de JLVI, un dossier par profil. |
| 6 | Exe du paquet conforme | L'exe est absent, illisible, ou son SHA-256 diffère de `sha256`. Sans `sha256`, seuls 16 caractères sont comparés (`sha256_debut`) : avertissement, et `jouer` refuse. | Si l'exe a changé exprès (nouvelle version), mets à jour l'empreinte dans le profil, puis enregistre de nouveau le paquet. Sinon, ne joue pas avec. |
| 7 | Aucune DLL inconnue | Une DLL à côté de l'exe n'est pas dans `dll_attendues`. Sans cette liste : `winmm.dll`, `version.dll`, `dxgi.dll` ou `hid.dll` (les autres DLL donnent un avertissement). Avertissement aussi quand l'exe demande son propre runtime D3D12 (export `D3D12SDKVersion`) et que `D3D12Core.dll` manque à l'endroit qu'il donne (`bin\D3D12\` pour larp) : le jeu peut alors s'arrêter dès le démarrage (0x887E0003). | Retire la DLL, ou ajoute-la à `dll_attendues` si tu sais d'où elle vient. Pour `D3D12Core.dll`, remets le dossier `D3D12` du paquet complet. |
| 8 | Exe et DLL du paquet conformes | Le paquet n'a jamais été enregistré, son enregistrement est illisible, un exe ou une DLL (sous-dossiers compris) a été modifié, ajouté ou retiré depuis, ou le paquet contient un lien ou une jonction. | Si la mise à jour du paquet est voulue : `enregistrer-paquet`. Sinon, remets les fichiers d'origine. |
| 9 | Shaders prêts | Le cache ne se lit pas ; ou le paquet n'est pas mémorisé chaud pour le pilote NVIDIA actuel et le cache a moins de pipelines que `pipelines_minimum`. | Voir [la chauffe](#la-chauffe-des-shaders-premier-démarrage-long). |
| 10 | Place libre | Jamais de refus. Avertissement sous `place_libre_minimum_go` (5 Go par défaut) sur le disque du cache, ou si la place ne se lit pas. | Libère de la place. |
| 11 | Mémoire vidéo | La mémoire vidéo que vise le profil dépasse 85 % de celle de la carte rapide (règle du pack Frame Pacing Lab) : `--card-budget` ou `LARP_CARD_TARGET_MB` s'il y en a un, sinon le préréglage console (Series X : 14 500 Mo ; Series S : 6 200 Mo, moins ce que `--stream-budget` retire à 3977). Mémoire vidéo illisible : avertissement seulement. | Sur une carte de 8 Go : `--console series-s --stream-budget 3977`, sans cible plus haute. Ou passe ce refus avec `--memoire-video-quand-meme`, si tu acceptes une partie à quelques images par seconde. |

| 12 | Archives du jeu | Le dossier du jeu est inconnu, ou l'une de ses archives indispensables est absente, vide ou illisible : `appdata0.rpf` à côté de l'exe du titre, et `data\ttdb\graphics\ttdb_graphics.ttpf`. Un `appdata0.rpf` trouvé dans un sous-dossier est nommé : l'exe du titre n'est alors pas à côté de ses archives. Sans elles, le jeu s'arrête sur une de ses propres vérifications (0x80000003) sans aucun message (larp-amd #1029). JLVI ne fait que lire le dossier du jeu (`metadata`, liste du dossier). | Mets `game_scarlett_master.exe` dans le même dossier que les archives `.rpf`, ou recopie le jeu. |

**« Jouer quand même ».** Deux refus peuvent être passés, chacun par sa propre option, et seulement quand il ne reste
aucun autre refus : celui des shaders avec `--jouer-quand-meme` (le bilan de la partie est alors marqué « shaders non
prêts »), et celui de la mémoire vidéo avec `--memoire-video-quand-meme`. Tous les autres refus bloquent.

D'autres refus peuvent arriver après les gardes, toujours avant le lancement : une variable de code tiers sans
`"code_tiers": true` (voir [Sécurité](#sécurité)), un profil sans `sha256`, une partie déjà en cours dans JLVI, une
copie inachevée (dossier `.partiel` à côté), une copie faite pour une autre famille de paquets, une copie sans marque
qui n'a pas la forme d'une copie des sauvegardes de ce jeu, ou une jonction de la copie, du cache ou du dossier de
travail qui mène ailleurs depuis les gardes.

## Dépannage

### Codes de sortie de `jlvi-launcher.exe`

| Code | Sens | Que faire |
|---|---|---|
| 0 | Réussite. Pour `jouer` : partie finie avec le code 0, dossiers du jeu et du paquet intacts. Pour `preparer-shaders` : rien à préparer. Pour `verifier-sommes` : chaque fichier présent est conforme. Pour `parametres` et `profil` : fait, ou rien à changer. | — |
| 1 | Erreur : fichier illisible ou impossible à écrire, lancement impossible, journal illisible, bilan impossible ; pour `bilan --rattraper`, un journal ignoré ou pas rattrapé. | Lis le message : il donne le chemin et la raison. |
| 2 | Ligne de commande incorrecte : commande ou option inconnue, valeur manquante, aucun profil choisi, profil inconnu ; pour `parametres` et `profil`, réglage ou profil inconnu. | `.\jlvi-launcher.exe --aide`, puis `profils` pour les noms exacts. |
| 3 | Refus : JLVI lancé en administrateur ou élévation illisible (pour toute commande, avant toute lecture ou écriture), une garde, un profil invalide, une copie inachevée ou d'une autre famille, une copie sans marque qui n'a pas la forme d'une copie de ce jeu, une copie déjà présente. Pour `preparer-shaders` : préparation hors partie impossible et paquet pas (ou plus) mémorisé chaud. Pour `configurer` : `jlvi.json` déjà présent sans `--remplacer`, ou écriture non confirmée. Pour `parametres` et `profil` : valeur ou opération refusée (bornes, chemin vers le jeu ou les vraies sauvegardes, variable inconnue, import invalide), rien n'a été écrit. Pour `importer-sauvegardes` : aussi un conteneur de sauvegarde de la source que la couche ne pourrait pas ouvrir. Pour `verifier-sommes` : un fichier différent, un fichier présent non vérifié, ou rien à vérifier. **Rien n'a été lancé ni copié.** | Lis le refus et son explication ; `essai` montre toutes les gardes. |
| 4 | Partie finie sur un code de sortie du jeu différent de 0. Le diagnostic est affiché. | Voir [Le jeu s'est arrêté](#le-jeu-sest-arrêté). |
| 5 | Le dossier du jeu ou celui du paquet a changé pendant la partie, ou la copie, le cache ou le dossier de travail ne mène plus au dossier donné au jeu (une jonction a changé), quel que soit le code du jeu. | Voir [Dossiers modifiés](#dossiers-modifiés-code-5). |

### Refus fréquents

- **« JLVI refuse de tourner en administrateur »** : la console a été ouverte en administrateur. Rouvre-la
  normalement.
- **« le paquet de … n'est pas enregistré »** : lance une fois `enregistrer-paquet --profil <nom>`.
- **« des exe ou des DLL du paquet … ont changé depuis son enregistrement »** : si tu as mis le paquet à jour
  exprès, enregistre-le de nouveau ; sinon, remets les fichiers d'origine (les fichiers en cause sont nommés).
- **« le profil … n'a pas l'empreinte complète de l'exe »** : ajoute le champ `sha256` (64 caractères) au profil.
- **« une partie est déjà en cours dans JLVI »** : attends la fin de la partie lancée par la fenêtre ou par une
  autre console.
- **« le dossier de données … n'existe pas »** : la copie n'a pas encore été faite. Lance `importer-sauvegardes`.
- **« la copie … est inachevée (dossier .partiel) »** : un import a été interrompu. Regarde le dossier `.partiel`,
  supprime-le toi-même, puis recommence l'import : JLVI ne le supprime pas à ta place.
- **« la copie … a été faite pour la famille … »** : chaque famille de paquets a sa propre copie. Crée un autre
  profil, avec sa propre `donnees`, pour l'autre famille.
- **« la copie … n'a pas de marque de famille, et elle n'a pas la forme d'une copie des sauvegardes de ce jeu »** :
  le dossier `donnees` du profil n'est pas une copie de ces sauvegardes (pas de dossier `7952987A`, ou un lien ou une
  jonction). Vérifie le chemin du profil, ou importe une nouvelle copie.
- **« Profil inconnu »** ou **profil refusé** : lance `profils`. Le nom du fichier doit être celui du champ `nom`, et
  tout champ inconnu est refusé (pour qu'une faute de frappe ne passe pas inaperçue).
- **« Shaders non prêts »** : voir [la chauffe](#la-chauffe-des-shaders-premier-démarrage-long).
- **« Chauffe mémorisée pour le pilote …, mais le pilote est maintenant … »** ou **« … pour un autre exe »** : la
  mémoire est caduque. Refais une partie de chauffe.

### Le jeu s'est arrêté

Après la partie, JLVI explique le code de sortie du jeu, et montre la fin de `crashes.log` de la copie quand il
existe :

- **0xC0000005**, violation d'accès mémoire : si cela se répète au même endroit, note le moment et garde le journal.
  Quand le rapport de plantage nomme le module, l'adresse et un conseil suivent, comme dans vodka 0.6.3 et 0.7.0 :
  compilateur de shaders d'AMD (`amdxc64.dll` : mets à jour le pilote Radeon, essaie la Series S), pilote NVIDIA ou
  génération d'images (`nvwgf2umx.dll`, `sl.interposer.dll`, MFG-Unlocker : coupe la génération d'images, mets à jour
  le pilote), chien de garde de 30 secondes du jeu, ou code du jeu lui-même (fichier d'échange géré par Windows,
  archives `.rpf` recopiées).
- **0x887A0005**, la carte graphique a « décroché » (le pilote a été réinitialisé). Une cause fréquente sur NVIDIA
  est un tas de shaders trop petit. JLVI te donne la commande à lancer **toi-même** dans une console en
  administrateur, puis à refermer ; il ne la lance jamais.
- **0x887E0003** (`D3D12_ERROR_INVALID_REDIST`) : Windows a refusé le runtime D3D12 que demande l'exe du paquet,
  le plus souvent parce que `D3D12Core.dll` manque dans le dossier `D3D12` à côté de l'exe (`bin\D3D12\` pour larp),
  ou n'est pas de la version attendue. Remets le paquet complet, pas seulement l'exe. La garde des DLL l'annonce déjà
  avant la partie. Le message de D3D12 seul (`The D3D12 SDK version configuration of the host exe is invalid`), que
  la couche écrit parfois sans le code, compte aussi (vodka 0.7.0).
- **Code 1 au démarrage, version du jeu inconnue** (vodka 0.7.0) : la dernière ligne de la couche dit qu'elle n'a pas
  de table pour cette version de l'exe du jeu (`no table of the pieces' functions for this build`). Choisis dans le
  profil (champ `jeu`) un dossier du jeu dont `game_scarlett_master.exe` est pris en charge par le paquet, ou prends
  la version du paquet faite pour ton exe.
- **0xC0000409 après un import non résolu** (proposition vodka #1327) : la couche s'est arrêtée juste après que le
  jeu a appelé une fonction qu'elle ne fournit pas encore (`larp: unimplemented import DLL!fonction called`). JLVI
  nomme `DLL!fonction` : rien à changer sur ton PC ; donne ce nom aux auteurs du paquet, ou essaie un paquet plus
  récent.
- **0x887A0006** (carte bloquée) est expliqué comme 0x887A0005. **0x887A0007** (`DXGI_ERROR_DEVICE_RESET`) : d'après
  Windows, une autre application a le plus souvent envoyé des commandes invalides à la carte ; ferme les
  surimpressions et les logiciels de capture, mets à jour le pilote. Ces codes de la carte graphique gardent leur sens
  même après une panique Rust, dont le message est ajouté.
- **Erreur 1455** (`ERROR_COMMITMENT_LIMIT`, code de sortie ou `os error 1455` dans le journal) : le fichier
  d'échange est trop petit. Laisse Windows le gérer, avec de la place sur son disque, ou agrandis-le ; la page
  Diagnostic montre le réglage actuel. JLVI ne le change jamais.
- **`LLVM ERROR: out of memory`** dans le journal : le compilateur de shaders a manqué de mémoire.
- **0xC000001D** (`STATUS_ILLEGAL_INSTRUCTION`) : une instruction que ce processeur refuse. Sur un processeur Intel,
  une instruction SSE4a de la console (`insertq`, `extrq`) que la couche n'a pas remplacée, ou une couche compilée
  pour un autre processeur (build « native » faite sur un autre PC) : prends la build du paquet prévue pour tous les
  processeurs x86-64. L'adresse est montrée quand le rapport de plantage la donne.
- **0x80000003** (`STATUS_BREAKPOINT`), une assertion du jeu, avec son adresse. Les adresses de l'image du jeu que
  vodka 0.6.1 à 0.6.3 a relevées ont leur propre conseil : `+0x3E42541` (`ttdb_graphics.ttpf` absent),
  `+0x2237178` et `+0x2237320` (`appdata0.rpf` absent ou abîmé), `+0x2219650` (natif/DLAA en Series S),
  `+0x1CE6E13` et `+0x29DEFB1` (archive `.rpf` abîmée), `+0x2215C35` et `+0x23CF683` (chien de garde de 30 secondes
  du jeu). Quand la couche n'a pas pu lire `packs.rpf` deux fois juste avant l'arrêt à `+0x4DA6315` (vodka 0.7.0,
  #927), le conseil est de vérifier les fichiers du jeu : recopie `packs.rpf` depuis ton dump.
- **Code 78**, ou `host device: unsupported GPU` dans le journal : la couche a refusé la carte graphique au démarrage
  (larp et vodka donnent ce code) : pas de ray tracing DirectX (DXR), ni `SV_Barycentrics` ni mesh shaders
  (SM 6.6).
- **Panique Rust** de la couche, **exception C++** du jeu : le message d'origine est montré tel quel.
- **Autre code** : le journal de la partie est la première chose à regarder.

Ces codes sont reconnus par le code de sortie et dans le journal de la partie (la dernière ligne `unhandled exception`
du rapport de plantage de la couche), comme 0x887E0003 ; le sens de chacun a été vérifié dans `winerror.h` ou
`ntstatus.h` du SDK Windows.

Dans la fenêtre, trois causes ont en plus un **raccourci de réparation** sous le diagnostic (idée reprise de vodka
0.7.0) : un bouton qui ouvre la page où agir, et ne change rien lui-même. 0x887E0003 ouvre **Dépendances** (vérifier
`D3D12Core.dll`), une version du jeu inconnue ouvre **Paramètres** (champ `jeu` du profil), l'erreur 1455 ouvre
**Diagnostic** (fichier d'échange).

### Dossiers modifiés (code 5)

JLVI relève le dossier du jeu et celui du paquet avant la partie, et les compare après. Il n'y écrit jamais rien :
un changement vient donc d'un autre programme, ou de la couche elle-même. Le message liste les fichiers ajoutés,
modifiés ou supprimés. Vérifie-les, et restaure ton jeu depuis ta propre sauvegarde si besoin.

### Les fichiers utiles

Sous la racine de JLVI (`%LOCALAPPDATA%\JLVI` par défaut) :

- `journaux\jlvi.log` : une ligne horodatée par action du lanceur (copies, refus et leur raison, lancements, codes de
  sortie, mémoire de la chauffe, bilans rattrapés) ;
- `journaux\<profil>-AAAAMMJJ-HHMMSS.log` : le journal de chaque partie, avec un en-tête (profil, paquet, empreinte,
  préréglage, shaders prêts, variables, ligne de commande, dossier de travail), puis les lignes de la couche, en
  anglais, telles quelles ;
- `journaux\parties.csv` : l'historique des bilans, une ligne par partie mesurée (`parties.csv.verrou` le protège
  pendant un ajout, voir [Rattraper un bilan](#rattraper-un-bilan-bilan---rattraper)) ;
- `shaders-chauds.json` : la mémoire de la chauffe (voir [la chauffe](#la-chauffe-des-shaders-premier-démarrage-long)).

Avant de partager un journal, retires-en ton nom d'utilisateur, le nom de ton PC et tes chemins.

## Sécurité

- **Jamais en administrateur.** Les exe se lancent en mode normal (manifeste `asInvoker`), et JLVI refuse de
  continuer s'il est élevé. En administrateur, une couche pourrait modifier le profil NVIDIA de ton PC ; JLVI n'en a
  jamais besoin.
- **DLL de Windows depuis System32 seulement.** Les exe ne chargent jamais une DLL posée à côté d'eux (dans
  Téléchargements, par exemple) : dès la première ligne, la recherche des DLL est limitée à System32, les imports que
  Windows résout avant le sont aussi (`/DEPENDENTLOADFLAG`), le runtime de Visual C++ est intégré, et `dxgi.dll` et
  `powrprof.dll` sont chargées à la demande depuis System32. `outils\verifier-binaires.ps1` contrôle les exe publiés.
- **Réseau : seulement les mises à jour depuis le dépôt GitHub du projet.** La fenêtre interroge l'API des versions
  de `github.com/Alekesiii/JLVI` au démarrage (réglage allumé par défaut, qui se coupe) et à ton clic ; télécharger,
  installer et ouvrir le nouveau lanceur demandent chacun ton clic, et une confirmation pour les deux derniers.
  Adresses fixes, HTTPS seulement, rien d'autre n'est envoyé (voir [Les mises à jour](#les-mises-à-jour)). L'interface
  n'autorise aucune origine distante (CSP) et n'a qu'une capacité : les commandes du lanceur. La ligne de commande n'a
  aucun code réseau.
- **Aucune modification du système** : ni registre, ni fichier d'échange, ni pilote, ni profil NVIDIA. JLVI montre la
  marche à suivre ; c'est toi qui agis.
- **Rien n'est écrit dans le dossier du jeu ni dans celui du paquet**, et les deux sont surveillés pendant la partie
  (code 5).
- **Tes vraies sauvegardes ne sont jamais données au jeu**, même à travers une jonction : chaque chemin est résolu
  avant d'être comparé aux dossiers protégés, et la couche reçoit le chemin final vérifié, contrôlé de nouveau juste
  avant le lancement.
- **Mods et code tiers désactivés par défaut.** JLVI pose toujours `LARP_NO_MODS=1`. Il refuse `LARP_MODS_DIR`,
  `LARP_MFG_UNLOCKER`, `LARP_DLSS_INT8`, `LARP_DLSS_INT8_DIR` et `LARP_WEATHER_FIX` tant que le profil ne dit pas
  `"code_tiers": true`, et le profil est alors marqué « modifié : code tiers ». Il refuse aussi une DLL inconnue à
  côté de l'exe du paquet.
- **Correctif de la météo : gardé, jamais recommandé.** MiniXS a retiré `LARP_WEATHER_FIX` (MiniXS-Launcher v0.2.21,
  PR #32) après des plantages 0x887A0006, la carte graphique perdue. JLVI le garde pour un profil qui autorise le code
  tiers, mais aucune recommandation ni aucun préréglage (celui du protocole du Lab compris) ne l'allume, et JLVI
  avertit quand il est à `1` : page Jouer, essai à blanc, changement du profil, `jouer` et `essai`.
- **Environnement propre.** JLVI efface les variables `LARP_*`, `VICTORY_*` et `MINIVI_*` héritées, puis pose
  seulement celles du profil. Les valeurs sont passées telles quelles, sans jamais être évaluées par un interpréteur.
- **Suppressions limitées.** Sans ta confirmation, JLVI ne supprime que ses propres instantanés les plus anciens, et
  seulement ceux qu'il a créés : les copies de `copies-de-securite` qui portent son marqueur `.jlvi-copie` (il en garde
  20 par profil), et les instantanés de réglages de `instantanes-reglages` (il garde les 50 plus récents de chaque
  fichier). Avec ta confirmation, la page Shaders peut vider le cache des shaders d'un profil. Supprimer un profil met
  seulement son fichier de côté ; sa copie des sauvegardes et son cache ne sont jamais touchés.
- **Empreintes vérifiées.** L'exe du paquet est comparé à son empreinte complète (`sha256`), et tous les exe et DLL
  du paquet à leur enregistrement (`enregistrer-paquet`), avant chaque partie, sans cache, sur les fichiers mêmes qui
  seront lancés. Les chemins DLSS, FSR et Streamline (`LARP_DLSS_PATH`, `LARP_FSR_PATH`, `LARP_STREAMLINE_DIR`) qui
  ne mènent pas dans le paquet sont du code tiers. Vérifie aussi les empreintes de JLVI quand tu télécharges une
  version (voir [Installation](#installation)).
- **Un profil reçu d'un tiers n'est pas une donnée inerte** : il désigne l'exe que JLVI lance, et son empreinte
  vient de lui. Ne l'utilise que si tu connais son auteur (voir [Écrire un profil](#1-écrire-un-profil)).

## Performances

JLVI ne promet aucun nombre d'images par seconde, et ce document n'en donne aucun. Les performances dépendent de la
couche, de son paquet, de ton processeur, de ta carte graphique et de sa mémoire vidéo, du préréglage, de l'état
des shaders et de l'alimentation (secteur ou batterie). Sur le PC portable des auteurs, les mesures en vraie partie
montrent que c'est le plus souvent le processeur qui limite.

Le lanceur, lui, ne rend pas le jeu plus rapide : il lance la couche telle que le profil la décrit. Ce qu'il apporte,
c'est la mesure. Le bilan de fin de partie mesure tes propres parties, de la même façon à chaque fois, pour comparer
tes profils sur ton PC.

## Où JLVI range ses fichiers

```text
%LOCALAPPDATA%\JLVI\            racine par défaut (champ « racine » de jlvi.json pour la changer) ; en mode
                                portable, le dossier donnees à côté des exe
├─ jlvi.json                    réglages du lanceur (facultatif ; un autre fichier ou dossier avec --config) ; écrit par configurer
├─ profils\                     un fichier <nom>.json par profil
├─ donnees\<profil>\            copie des sauvegardes (si le profil la met ici, comme conseillé)
├─ cache\<profil>\              cache des shaders (idem)
├─ travail\<profil>\            dossier de travail de la couche (par défaut)
├─ copies-de-securite\          instantanés des copies, pris avant chaque partie
├─ journaux\                    jlvi.log, journaux des parties, parties.csv et son verrou parties.csv.verrou
│  └─ partage\                  copies assainies des journaux de partie, à joindre toi-même
├─ surveillance\                relevés de référence du jeu, du paquet et du dossier de travail
├─ paquets-enregistres\         empreintes SHA-256 des exe et DLL de chaque paquet enregistré
├─ instantanes-reglages\        instantanés de jlvi.json et des profils avant chaque changement, et profils supprimés
├─ touches\<profil>.ini         touches du clavier et de la souris d'un profil, une fois changées (et instantanes\, exports\)
├─ empreintes.json              cache des empreintes SHA-256 des exe (affichage seulement)
├─ shaders-chauds.json          mémoire de la chauffe : paquets chauds, par empreinte d'exe et pilote NVIDIA
├─ mises-a-jour\                réglage des mises à jour (reglage.json) et téléchargements vérifiés, un dossier par version
└─ webview\                     données de la fenêtre de l'interface
```

Avant toute écriture, même celle d'un refus dans `jlvi.log`, JLVI vérifie que la racine n'est ni le dossier du jeu,
d'un paquet ou des sauvegardes, ni à l'intérieur de l'un d'eux, et que `journaux`, `copies-de-securite`,
`surveillance`, `paquets-enregistres` et `touches` sont de vrais dossiers, jamais des liens ni des jonctions. Sinon, il refuse
sans rien écrire.

Hors de ces dossiers, la couche elle-même écrit au moins les journaux NGX dans `%TEMP%`.

## Crédits et licence

JLVI est publié sous la licence **GPL-3.0 ou ultérieure** (GPL-3.0-or-later) : voir [LICENSE](LICENSE). Le code
repris d'autres projets garde sa mention d'origine.

Merci aux auteurs et aux contributeurs de :

- **vodka**, par skuza (`skuza-oss/vodka`) : la base de la couche JLVI (vodka v0.5.5, commit `8c65543`).
- **larp** et la communauté **LarpCity** (`larpcity/larp`) : la couche de compatibilité d'origine, dont vodka est un
  fork.
- **MiniXS** (`Androtim/MiniXS`) : sa couche et son lanceur, MiniXS-Launcher.
- **larp-amd** (`iceboerg00/larp-amd`) ; la garde des archives du jeu suit sa demande de fusion #1029, de Jgmro.
- **vodka-rdna** (`VGLALALA/vodka-rdna`, v1.4.1-pre.1 et pre.2) : les qualités selon le matériel, le mode diagnostic,
  le rapport à joindre, l'onglet Mods, les préréglages de diagnostic, les vérifications du cache et les schémas de
  touches du lanceur 0.4.0 suivent son lanceur (voir [CHANGELOG.fr.md](CHANGELOG.fr.md)).

Le diagnostic de sortie, les fichiers d'échange additionnés sur tous les disques et l'aperçu de la taille de rendu
suivent le lanceur de vodka 0.6.1 à 0.6.3 ; le mode sans échec suit une idée de larpcity #1879.

La couche JLVI porte des correctifs repris de larp, de MiniXS et de larp-amd ; son propre README et son journal des
changements les listent. Chaque projet garde sa propre licence, et les paquets de couche que tu lances avec JLVI ont
la leur.

## Contribuer

Les contributions sont bienvenues. La documentation s'écrit d'abord en anglais, avec une traduction française à
côté (fichiers `*.fr.md` et `docs\fr\`). Dans cette version, le code et ses commentaires sont en français ; les
textes de l'interface s'écrivent d'abord en français (`jlvi-core\textes\fr.json`, la référence) et s'affichent en
anglais par défaut. Avant toute proposition :

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-tout.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-publication.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-confidentialite.ps1 -Depot . -NonSuivis
```

Les règles, la structure du dépôt, la construction et les tests sont dans [CONTRIBUTING.fr.md](CONTRIBUTING.fr.md).
Ne joins jamais un fichier du jeu, une sauvegarde, un cache ou un journal non nettoyé à une contribution.
