# Contribuer à JLVI

[English](CONTRIBUTING.md) · **Français** · [Retour au README](README.fr.md)

> Traduction française. La version de référence est [CONTRIBUTING.md](CONTRIBUTING.md), en anglais.

Merci de vouloir aider. Ce document dit ce qui ne se négocie pas, comment le dépôt est rangé, comment construire et
tester, et ce qu'il faut vérifier avant de proposer quoi que ce soit.

## Ce qui ne se négocie pas

1. **Rien du jeu, jamais.** Aucun fichier du jeu, exécutable du jeu, sauvegarde, cache de shaders, dump, capture ou
   journal non nettoyé dans le dépôt, dans une issue ou dans une proposition. `outils\verifier-publication.ps1` le
   contrôle.
2. **Rien de ton PC.** Aucun chemin de ton PC, nom d'utilisateur, nom de machine, adresse e-mail ou jeton. Les
   exemples utilisent des chemins génériques (`C:\Games\XboxTitle`, `D:\JLVI\…`, `%LOCALAPPDATA%\JLVI`).
   `outils\verifier-confidentialite.ps1` le contrôle.
3. **Les règles de sécurité S1 à S12** ci-dessous. `outils\verifier-securite.ps1` en contrôle une partie ; les tests
   et la relecture font le reste.
4. **Les langues.** La documentation s'écrit d'abord en anglais ; chaque page a sa traduction française à côté
   (fichiers `*.fr.md`, `docs\fr\`). Un changement de documentation met à jour les deux, ou dit dans la proposition
   que la traduction est en retard. Dans cette version, le code (noms et commentaires) et la plupart des messages de
   commit sont en français : garde le style du fichier que tu touches. Les textes visibles s'écrivent d'abord en
   français (`jlvi-core\textes\fr.json`, la référence) ; le lanceur les affiche en anglais par défaut. Les noms
   techniques (noms de fichiers, variables `LARP_*`, DLSS, SHA-256…) restent tels quels.
5. **Licence** : le projet est sous GPL-3.0-or-later. Une contribution est publiée sous la même licence. Du code
   repris d'un autre projet garde sa mention d'origine, et sa licence doit être compatible.

### Les règles S1 à S12

Le code et les tests les citent par leur numéro.

| Règle | Contenu |
|---|---|
| S1 | Le jeu ne joue jamais sur les vraies sauvegardes : seulement sur une copie, vérifiée. Les dossiers protégés sont comparés sur leur chemin final, jonctions suivies. |
| S2 | Jamais en administrateur : refus au démarrage, manifeste `asInvoker`, aucune demande d'élévation. |
| S3 | Aucune écriture dans le registre ni dans le système. Le diagnostic lit, et montre la marche à suivre. |
| S4 | Aucun code réseau, aucune mise à jour automatique, avec une seule exception étroite depuis le lanceur 0.3.0 : le module des mises à jour (`jlvi-ui\src\mises_a_jour.rs` et les fichiers de `jlvi-ui\src\mises_a_jour\`) peut appeler WinHTTP vers les versions GitHub du projet, et rien ne s'exécute, ne se télécharge ni ne s'installe sans le clic de l'utilisateur (voir le README, Les mises à jour). Aucune crate réseau tirée par le code du dépôt. |
| S5 | Mods et code tiers désactivés par défaut : `LARP_NO_MODS=1`, variables de code tiers refusées sans `code_tiers`, DLL inconnues refusées. |
| S6 | Données et cache propres à chaque profil : `LARP_DATA_DIR` et `LARP_CACHE_DIR` toujours posés. |
| S7 | Rien n'est écrit dans le dossier du jeu ni dans celui d'un paquet ; les deux sont surveillés pendant la partie. |
| S8 | La seule suppression automatique : les anciens instantanés de `copies-de-securite`, portant le marqueur `.jlvi-copie`, hors liens et jonctions. |
| S9 | Pas de partie si un jeu ou un autre lanceur tourne, ou pendant une série de mesures ; avertissement si la place manque. |
| S10 | L'exe du paquet est comparé à son empreinte SHA-256 complète avant chaque partie, et tous les exe et DLL du paquet à leur enregistrement, sans cache, sur les fichiers ouverts et verrouillés qui seront lancés. |
| S11 | Fermer le lanceur ne ferme jamais le jeu. |
| S12 | Une valeur (profil, journal, scénario) n'est jamais évaluée ni interprétée : aucun interpréteur lancé, aucune valeur relue après remplacement. |

## Le dépôt

| Dossier | Contenu |
|---|---|
| `jlvi-core\` | Bibliothèque : toute la logique, un module par sujet (`profils`, `config`, `chemins`, `gardes`, `environnement`, `lancement`, `surveillance`, `sauvegardes`, `shaders`, `chauffe`, `journal`, `bilan`, `diagnostic`, `empreintes`, `reglages`, `textes`). |
| `jlvi-core\textes\` | `fr.json`, tous les textes visibles, `en.json`, leur traduction anglaise (mêmes clés, mêmes paramètres), et `README.md`, leurs règles d'écriture. |
| `jlvi-cli\` | `jlvi-launcher.exe`, la ligne de commande. Les commandes sont dans la bibliothèque `jlvi_cli`, pour que les tests de bout en bout les appellent. |
| `jlvi-faux-larp\` | Faux exe de la couche : il rejoue un scénario de `tests\donnees\scenarios\`. Il permet de tester le lanceur sans le jeu. |
| `jlvi-ui\` et `ui\` | `jlvi-lanceur.exe`, l'interface Tauri 2, et ses pages (TypeScript sans framework ; seule dépendance npm : `typescript`). |
| `outils\` | Scripts PowerShell : tests (`tester-*.ps1`), vérificateurs (`verifier-*.ps1`), construction d'une version (`construire-version.ps1`) et `comparer-essai.ps1`, qui compare l'essai à blanc du lanceur à celui d'un raccourci PowerShell existant. |
| `tests\donnees\` | Jeux de test : journaux de partie et bilans attendus (`bilan\`), journaux de chauffe (`chauffe\`), scénarios du faux exe (`scenarios\`, format dans [FORMAT.fr.md](tests/donnees/scenarios/FORMAT.fr.md)). |
| `exemples\profils\` | Profils d'exemple et [FORMAT.fr.md](exemples/profils/FORMAT.fr.md), la référence du format. |
| `docs\` | Guides d'utilisation : [profiles.md](docs/profiles.md) en anglais, et leur traduction française dans `docs\fr\` ([profils.md](docs/fr/profils.md)). |
| `maquettes\` | Maquettes statiques de l'interface, et [VALIDATION.fr.md](maquettes/VALIDATION.fr.md) pour les relire. |

## Outils nécessaires

- Windows 10 ou 11, avec Windows PowerShell 5.1 (les scripts de `outils\`).
- Rust **1.98.1** avec `rustfmt` et `clippy` : `rust-toolchain.toml` fixe la version.
- Pour l'interface : Node.js et pnpm. Microsoft Edge WebView2 pour la lancer.
- Facultatif : Python 3 et le script de référence, pour que `outils\tester-bilan.ps1` compare aussi les bilans à ce
  script. Sans eux, cette comparaison est sautée et comptée (voir [Tests](#tests)).

## Construire

La première fois, `cargo fetch` télécharge les crates de `Cargo.lock`. Ensuite, tout se construit sans réseau :

```powershell
cargo build -p jlvi-cli --offline -j 2          # jlvi-launcher.exe
pnpm -C ui install --frozen-lockfile             # une fois
pnpm -C ui build                                 # pages de l'interface, dans ui\dist
cargo build -p jlvi-ui --offline -j 2            # jlvi-lanceur.exe, pages embarquées depuis ui\dist
```

- Les pages sont embarquées à la compilation : construis `ui\` avant `jlvi-ui`. Sans `ui\dist`, `build.rs` met une
  page de remplacement, que `construire-version.ps1` refuse.
- `CARGO_TARGET_DIR` peut placer les fichiers construits hors du dépôt.
- `-j 2` laisse le PC utilisable. Ne compile pas pendant une série de mesures : la compilation fausserait la mesure.

### Version publiable

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File outils\construire-version.ps1 -Verifier
powershell -NoProfile -ExecutionPolicy Bypass -File outils\construire-version.ps1 -Sortie <dossier neuf>
```

Le script exige un arbre git propre, passe les trois vérificateurs et `tester-tout.ps1`, construit l'interface puis
les deux exe en release (`--locked --offline`), retire les chemins du PC des exe, et écrit dans un dossier neuf
`jlvi-launcher.exe`, `jlvi-lanceur.exe`, `LICENSE`, `version.txt` et `empreintes-sha256.txt`. À côté,
`outils\empaqueter-version.ps1` ajoute les paquets de la version : `JLVI-<identifiant>-win64.zip` (ces cinq fichiers,
dans un ordre fixe avec la date du commit : un même contenu donne le même zip), l'installateur par utilisateur
`JLVI-<identifiant>-setup.exe` construit depuis `outils\installateur\jlvi.nsi` quand NSIS 3 (`makensis.exe`) est
installé (`-Makensis`, `JLVI_MAKENSIS`, le PATH ou Program Files ; `-ExigerInstallateur` le rend obligatoire,
`-SansInstallateur` le saute ; les scripts ne lancent jamais l'installateur), et `SHA256SUMS.txt` (zip et
installateur, au format de `sha256sum`). Rien d'autre. `-DepotPublic https://github.com/<compte>/<dépôt>` donne
l'adresse du dépôt public à la compilation (`JLVI_DEPOT_PUBLIC`) : la page À propos a alors son bouton qui ouvre la
page des versions dans le navigateur. Avant d'écrire la sortie, il exige aussi des exe durcis
(`verifier-binaires.ps1 -Exiger`, voir plus bas). `-Verifier` fait
les contrôles sans rien construire. `ui\node_modules` doit déjà exister : le script n'accède pas au réseau.

## Tests

Tout passe par un seul script :

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-tout.ps1
```

Il lance chaque `tester-*.ps1` de `outils\` (et échoue si l'un d'eux n'est pas dans sa liste), puis
`cargo test --workspace --offline -j 2`, puis `verifier-securite.ps1` sur le dépôt, puis
`verifier-confidentialite.ps1` sur le contenu (HEAD et l'arbre de travail, sans l'historique). Il finit par le
bilan des comparaisons sautées (voir plus bas). `-SansRust` saute les tests Rust : il le dit et le compte parmi les
sauts.

| Test | Ce qu'il contrôle |
|---|---|
| `tester-textes.ps1` | `fr.json` : encodage, clés, paramètres documentés, typographie française. |
| `tester-synchroniser-textes.ps1` | `synchroniser-textes.ps1` sur des fichiers d'essai, puis `fr.json` et `en.json` du dépôt : mêmes clés, mêmes paramètres. |
| `tester-profils.ps1` | Les profils d'exemple : format, isolement des dossiers, et égalité avec les scripts de lancement des auteurs, figés dans `tests\donnees\profils\scripts-de-reference.json`. |
| `tester-bilan.ps1` | Les jeux de test du bilan et leurs attendus, comparés au script de référence `play-summary.py`. |
| `tester-comparer-essai.ps1` | `comparer-essai.ps1`, sur des sorties inventées, un faux raccourci et un faux lanceur. |
| `tester-scenarios.ps1` | Le format des scénarios du faux exe. |
| `tester-verifier-*.ps1` | Les vérificateurs (`verifier-*.ps1`), sur des dépôts d'essai temporaires, et pour `verifier-binaires.ps1` sur de petits fichiers PE construits pour le test, puis sur les exe release quand ils existent. |
| `tester-construire-version.ps1` | Les refus de `construire-version.ps1`, sans construction réelle. |
| `tester-empaqueter-version.ps1` | `empaqueter-version.ps1` avec un faux `makensis` : le zip, les deux listes de fichiers de l'installateur, `SHA256SUMS.txt`, ses refus, et une lecture de `jlvi.nsi` (par utilisateur, rien de téléchargé ni lancé, désinstallation limitée aux fichiers installés). |
| `cargo test` | Les tests Rust, dont les parties complètes avec le faux exe (`jlvi-cli\tests\partie.rs`) et le bilan comparé aux fichiers `*.attendu.json`. |

**Certaines comparaisons demandent des références qui ne sont pas dans le dépôt.** Le dépôt en garde une copie
figée, contrôlée partout ; la comparaison à l'original tourne seulement là où il se trouve :

- `tester-verifier-securite.ps1` relit le lanceur de vodka comme contre-exemple (il doit y trouver du réseau, de
  l'élévation, des écritures dans le registre…), sans le modifier. Partout, il contrôle l'extrait figé de ce lanceur
  écrit dans le test. Avec le vrai lanceur, il le contrôle aussi et vérifie que chaque ligne de l'extrait s'y
  retrouve, dans l'ordre. Clone `skuza-oss/vodka` dans un dossier `vodka-src` placé à côté de ton clone de JLVI, ou
  donne `-Vodka <dossier launcher de vodka>` ou la variable `JLVI_VODKA`.
- `tester-bilan.ps1` contrôle partout les journaux et les attendus de `tests\donnees\bilan`. Il les compare aussi
  au script de référence `play-summary.py` des auteurs, et relit le journal d'une vraie partie : donne Python et le
  script par `-Python` et `-Script` (ou `JLVI_PYTHON` et `JLVI_PLAY_SUMMARY`), le journal par `-JournalReel` (ou
  `JLVI_JOURNAL_REEL`).
- `tester-profils.ps1` compare partout les profils d'exemple à la référence figée
  `tests\donnees\profils\scripts-de-reference.json`. Avec les scripts de lancement des auteurs (`-ScriptG7` et
  `-ScriptFpl`, ou `JLVI_JOUER_G7` et `JLVI_JOUER_FPL`), il compare aussi les profils à ces scripts, et vérifie que
  la référence figée leur est fidèle.
- Dans `cargo test`, l'oracle réel du bilan (`bilan_oracle_reel`) lit le journal donné par `JLVI_JOURNAL_REEL`. Sans
  cette variable, `tester-tout.ps1` lui donne le même journal par défaut que `tester-bilan.ps1` s'il existe, et compte
  sinon cet oracle comme sauté. Les oracles Rust qui ne tournent qu'à la demande (`JLVI_BILAN_DIFFERENTIEL`,
  `JLVI_JOURNAUX_REELS`, `JLVI_SETTINGS_REEL`, `JLVI_COUCHE_MNK`) sont cités dans une note finale quand leur variable
  manque ; ils ne sont ni lancés ni comptés. `JLVI_COUCHE_MNK` donne `mnk.rs` de la couche (ou le dépôt de la
  couche) : le catalogue des touches (`jlvi-core\src\touches\catalogue.rs` : noms de touches, actions, réglages,
  fichier par défaut de la couche) lui est alors comparé (`catalogue_conforme_a_la_couche`).

Une référence absente de son emplacement par défaut (cas d'un clone public) ne fait pas échouer : la comparaison est
annoncée par une ligne `[saut] … sautée : référence absente (…)`. `tester-tout.ps1` compte ces sauts et les redit à
la fin (`Comparaisons sautées : N`), puis conclut `RESULTAT : tout passe, N comparaison(s) sautée(s)`. Une
comparaison sautée n'est jamais comptée comme réussie. Une référence donnée explicitement (paramètre ou variable)
mais introuvable est un échec. Avec `-ExigerReferences`, chaque saut devient un échec : sur le PC qui a les
références, `tester-tout.ps1 -ExigerReferences` passe avec 0 comparaison sautée. Dis dans ta proposition combien de
comparaisons ont été sautées.

Règles des tests :

- Un test ne lance jamais le jeu : il utilise `jlvi-faux-larp` et ses scénarios.
- Un test écrit seulement dans des dossiers temporaires, jamais dans une vraie racine de JLVI, de vraies sauvegardes
  ou un vrai cache.
- Un journal réel n'est jamais copié dans le dépôt : le test qui le lit (`JLVI_JOURNAL_REEL`) le lit sur place.

## Avant de proposer

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-tout.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-publication.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-confidentialite.ps1 -Depot . -NonSuivis
powershell -NoProfile -ExecutionPolicy Bypass -File outils\verifier-securite.ps1
cargo fmt --all --check
cargo clippy --workspace --offline -j 2
```

| Vérificateur | Ce qu'il refuse |
|---|---|
| `verifier-publication.ps1` | Dans les fichiers suivis : exécutables et archives (`.exe`, `.dll`, `.pdb`, `.zip`…), sauvegardes et caches (`.sav`, `.nvph`, chemins `cache/pipelines`, `cache/shaders`…), l'exe du jeu sous son nom, tout fichier de plus de 5 Mo. |
| `verifier-confidentialite.ps1` | Dans les fichiers, l'historique et les auteurs des commits : chemins de profil Windows, nom d'utilisateur et nom de ce PC, adresses e-mail, jetons et clés, chemins dont le dossier de premier niveau existe sur ce PC. `JLVI_CHEMINS_INTERNES` et `JLVI_MOTS_INTERDITS` ajoutent tes propres interdits, sans les écrire dans le dépôt. Le texte trouvé n'est jamais affiché en clair. |
| `verifier-securite.ps1` | Dans le code : réseau et mise à jour, élévation, écriture du registre ou du système, chemins interdits, variables de mods posées par défaut, interpréteur lancé depuis le code. Une simple mention en lecture seule s'accepte avec le commentaire `jlvi-securite: lecture seule` sur la ligne ; jamais une action. |
| `verifier-binaires.ps1` | Dans `jlvi-launcher.exe` et `jlvi-lanceur.exe` construits en release : un import de `dxgi.dll`, de `powrprof.dll` ou du runtime de Visual C++ (`VCRUNTIME140.dll`, `MSVCP140.dll`, `ucrtbase.dll` par son nom), un `DependentLoadFlags` autre que `0x800`, un manifeste absent ou autre que `asInvoker`. `tester-tout.ps1` le lance si les exe release existent (sinon la vérification est comptée sautée) ; `construire-version.ps1` l'exige. |
| `verifier-interface.ps1` | Dans l'interface (`ui\`, `jlvi-core\textes\*.json`, `jlvi-ui\tauri.conf.json`) : tout emoji, écrit en clair ou en échappement (les icônes de la fenêtre sont des SVG), et toute trace de la fausse API Tauri de la démonstration (`ui\demo\`) dans la fenêtre construite. `tester-verifier-interface.ps1` le lance sur le dépôt. |

Chacun sort avec le code 0 quand rien n'est bloquant. Chaque script donne son aide complète (en anglais) avec
`Get-Help .\outils\<script>.ps1 -Full`, ou se décrit dans son commentaire d'en-tête.

## Écrire du code

- `rustfmt` (lignes de 120 caractères au plus, `rustfmt.toml`), et aucun nouvel avertissement de `clippy`.
- Chaque bloc `unsafe` porte un commentaire `// SAFETY:` qui dit pourquoi il est sûr.
- Le moins de dépendances possible, et aucune crate réseau (le module des mises à jour passe par WinHTTP de Windows, avec `windows-sys`).
- Une DLL de Windows qui n'est pas une « KnownDLL » (`dxgi.dll`, `powrprof.dll`…) ne s'importe pas (`#[link]`,
  fonction de `windows-sys` qui la lierait) : elle se charge par `jlvi_core::dll::fonction`, depuis System32 seulement.
  `outils\verifier-binaires.ps1` refuse un exe qui l'importe.
- **Aucun texte visible en dur** : tout passe par une clé de `jlvi-core\textes\fr.json`. Suis les règles de
  `jlvi-core\textes\README.md` (tutoiement, phrases courtes, typographie française, un refus dit toujours quoi
  faire), puis lance `outils\tester-textes.ps1`. Ajoute la même clé, traduite, à `en.json` (§6 du même README) :
  `outils\synchroniser-textes.ps1` liste ce qui manque encore, et `cargo test` échoue tant que les deux fichiers
  diffèrent.
- Toute logique va dans `jlvi-core`, avec ses tests. Ce qui touche au système (processus, disques, élévation) se
  relève à part, pour que la décision se teste avec de faux états (voir `gardes::relever` et `gardes::decider`).
- Un changement de format (profil, `jlvi.json`, `parties.csv`) met à jour
  [exemples/profils/FORMAT.md](exemples/profils/FORMAT.md) et [docs/profiles.md](docs/profiles.md), ainsi que leurs
  traductions ([FORMAT.fr.md](exemples/profils/FORMAT.fr.md), [docs/fr/profils.md](docs/fr/profils.md)).

## Messages de commit

En anglais ou en français, au présent, avec la partie touchée en tête (par exemple `Report: …`, `Guards: …`, ou
`Bilan : …`, `Gardes : …`). Pas de nom ni d'adresse personnelle dans l'auteur : `verifier-confidentialite.ps1` relit
aussi l'historique.
