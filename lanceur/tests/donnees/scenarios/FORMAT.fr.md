# Format des scénarios du faux paquet

[English](FORMAT.md) · **Français**

> Traduction française. La version de référence est [FORMAT.md](FORMAT.md), en anglais.

`jlvi-faux-larp` (tâche T10) joue un scénario à la place de la vraie couche. Il écrit des lignes sur sa sortie
standard ou sa sortie d'erreur au moment voulu, exécute les directives, puis se termine avec le code demandé. On teste
ainsi le lanceur sans jeu : analyse des shaders (T16), lancement et diagnostics (T19), surveillance du dossier du jeu
(T1D), bandeau de préparation (T33), journal (T35) et partie en cours (T37).

Un scénario est une **donnée**. Ni le lanceur ni le faux exe n'exécutent son texte (règle S12).

## 1. Le fichier

- Dossier `tests\donnees\scenarios\`, nom `NN-description.txt` (par exemple `04-plantage-acces-memoire.txt`).
- Encodage UTF-8. Un BOM éventuel est ignoré. Fins de ligne LF ou CRLF.
- Chaque ligne est d'un des types suivants (`⇥` = une tabulation U+0009, **jamais des espaces**) :

| Type | Forme | Exemple |
|---|---|---|
| vide | rien, ou seulement des espaces | |
| commentaire | commence par `#` | `# Entrée dans le monde.` |
| événement | `délai_ms⇥flux⇥texte` | `55330⇥erreur⇥{h}  INFO larp_gpu::host: 17.8 fps, …` |
| directive | `délai_ms⇥ecrire⇥chemin` | `30500⇥ecrire⇥MicrosoftGame.config` |
| fin | `exit⇥code` | `exit⇥0xC0000005` |

## 2. En-tête obligatoire

Chaque scénario commence par des commentaires qui disent ce qu'il joue et ce que le lanceur doit montrer :

```
# titre : Plantage par accès mémoire (0xC0000005) en pleine partie
# code attendu : 0xC0000005
# durée : 63,4 s
# d'après : (facultatif) journal ou source dont les lignes sont tirées
# attendu :
#   - ce que le lanceur doit lire, afficher ou signaler, avec les délais
```

- `code attendu` est le même code que celui de la ligne `exit`.
- `durée` est le délai de la dernière ligne (événement ou directive), en secondes, à 0,1 s près. C'est le moment où
  le faux processus se termine.

## 3. Événements : `délai_ms⇥flux⇥texte`

**délai_ms** : entier de 0 à 86 400 000. C'est le nombre de millisecondes **depuis le démarrage du faux processus**,
et non depuis la ligne précédente. Chaque délai est supérieur ou égal au précédent. L'égalité est permise, car la
vraie couche écrit souvent plusieurs lignes dans la même milliseconde.

**flux** : `sortie` (sortie standard) ou `erreur` (sortie d'erreur). Voici où la vraie couche écrit :

| Lignes de la couche | Flux |
|---|---|
| Journal horodaté (`INFO`, `WARN`, `ERROR`), c'est-à-dire le `.err.log` du banc | `erreur` |
| `prepare-shaders` et `translate` (`PROGRESS a/b`, `prepared …`, `programs N translated of M`) | `sortie` |
| Rapport de plantage (`larp: unhandled exception …`, registres, pile) | `erreur` |

**texte** : tout ce qui suit la deuxième tabulation, tabulations comprises. Il est écrit tel quel, suivi d'un saut de
ligne LF, comme les `println!` et `eprintln!` de la couche. Il peut être vide. Les caractères de contrôle sont
interdits, sauf la tabulation et ESC (ce dernier permet de tester les couleurs ANSI).

**`{h}`** : cette suite exacte de trois caractères est remplacée par l'horodatage UTC de la ligne, au format de la
couche : `AAAA-MM-JJTHH:MM:SS.ffffffZ` (6 décimales). Il vaut **l'instant de départ du faux processus + délai_ms**.
Le bilan, qui repose sur ces heures (entrée dans le monde, blocs de 5 s), reste donc juste même si le faux exe rejoue
plus vite. Les autres accolades restent telles quelles, car la couche en écrit aussi (`{}`).

Le faux exe vide le tampon du flux après chaque ligne. Quand le lanceur réunit les deux flux dans un seul journal
(T19), l'ordre reste celui du fichier.

### Lignes réelles reprises dans les scénarios

Après l'horodatage viennent deux espaces devant `INFO` et `WARN`, une seule devant `ERROR`.

| Rôle | Forme (d'après les journaux du banc et les sources vodka) |
|---|---|
| Rythme (blocs de 5 s du bilan) | `{h}  INFO larp_gpu::host: times between presents over 152 frames: shortest 32.7 ms, median 33.3, 95th percentile 33.8, 99th 33.9, longest 34.1; change from one to the next: median 0.3 ms, 95th percentile 1.0, largest 1.1` |
| Images/s, objets, pipelines en préparation | `{h}  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (4.6 ms preparing: copies 0.1 ms 0.2 MB; 0.0 ms on the GPU; 0.1 ms copying back 0.0 MB), 2420 draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions`. La famille larp récente y ajoute `; the card about 72% busy` |
| Dans le monde (famille larp récente seulement, absent de la base vodka) | `{h}  INFO larp_gpu::sessionwatch: session watch (LARP_SESSION_WATCH=0 for none): minute 1: in the world 18.0 fps with 0.1 ms a frame waiting for the GPU; …` |
| Pipelines connus des parties précédentes | `{h}  INFO larp_gpu::pipeline::make: pipelines: those of the title's creations in earlier runs are queued listed=87581 queued=87581 …` |
| Préparation des shaders | `PROGRESS 64/1000` (tous les 64 conteneurs, puis au dernier), puis `prepared     998/1000 shaders (412 cached, 586 newly translated, 998 pipelines, 2 skipped)` |
| Traduction | `programs     40210 translated of 40623 (91234567 IR instructions)` |
| Plantage | `larp: unhandled exception 0xc0000005 at larp.exe+0x1f3a2c0 (read 0x18: nothing mapped there)`. Le code est en minuscules dans la ligne, le code de sortie vaut 0xC0000005 |
| Carte perdue | `{h} ERROR larp_gpu::host: host GPU device removed while waiting for …; device removed: <message de Windows> (0x887A0005); …` |

L'entrée dans le monde, au sens du bilan (`play-summary.py`), est la première ligne d'images/s à **500 objets ou
plus**. Un bloc à moins de 300 objets compte comme menu ou pause.

## 4. Directive `ecrire` : `délai_ms⇥ecrire⇥chemin`

Elle sert à tester la règle S7 (rien n'est écrit dans le dossier du jeu) et la tâche T1D.

- **Effet** : au délai indiqué, `jlvi-faux-larp` ajoute la ligne `jlvi-faux-larp : écriture de test (délai N ms)` à
  la fin du fichier, et crée le fichier s'il n'existe pas (mais jamais de dossier). Un fichier existant est donc
  modifié (taille, date et SHA-256 changent), et un nouveau fichier apparaît dans la liste du premier niveau.
  L'empreinte d'après-partie doit voir ces deux cas.
- La directive n'écrit rien sur les flux. Si l'écriture échoue, une ligne `jlvi-faux-larp: écriture refusée : …` part
  sur `erreur`, et le scénario continue.
- **Dossier de base** : celui du faux jeu, que le lanceur passe à la couche comme il le ferait pour la vraie (argument
  de jeu, sinon `game-dir.txt` du paquet).
- **Chemin** : relatif, avec `\` ou `/` comme séparateur. Sont interdits :
  - `..` et `.` ;
  - une lettre de lecteur, le caractère `:` et une barre en tête ;
  - les caractères `< > " | ? *` ;
  - les noms réservés de Windows (`CON`, `NUL`, `COM1`…) ;
  - un nom terminé par un espace ou un point.

  `outils\tester-scenarios.ps1` refuse tout chemin qui ne respecte pas ces règles.
- **Garde-fous du faux exe** (à respecter dans T10, règles S7 et 6.1-2) :
  - `ecrire` ne s'exécute que si le dossier du faux jeu contient le fichier marqueur `.jlvi-faux-jeu` ;
  - l'écriture est refusée si le chemin final (jonctions résolues) sort du faux jeu ;
  - le vrai dossier du jeu n'est jamais touché.

## 5. Ligne `exit⇥code`

- Il y a une seule ligne `exit`, et c'est la dernière (hors commentaires et lignes vides).
- Le faux processus se termine juste après la dernière ligne, avec ce code sur 32 bits. En Rust :
  `std::process::exit(code as i32)`.
- Le code s'écrit en décimal (`0`, `78`) ou sous la forme `0x` suivi de 8 chiffres hexadécimaux, en majuscules ou en
  minuscules (`0xC0000005`).

Codes connus (d'après `diagnose_exit_code` de vodka) :

| Code | Décimal | Sens | Diagnostic attendu du lanceur, en français |
|---|---|---|---|
| `0` | 0 | fin normale | aucun |
| `1` | 1 | erreur générale (option refusée, fichier manquant…) | arrêt sur erreur, avec la fin du journal |
| `78` | 78 | carte sans ray tracing DXR | carte non prise en charge |
| `101` | 101 | panique Rust de la couche | erreur interne de la couche, avec la ligne `panicked at` |
| `0xC0000005` | 3221225477 | accès mémoire | plantage par accès mémoire, avec une piste selon le module (jeu, pilote, compilateur AMD) |
| `0x887A0005` | 2289696773 | carte graphique perdue | carte « décrochée » : souvent le tas de shaders NVIDIA trop petit, avec la marche à suivre |
| `0x887A0006` | 2289696774 | carte graphique bloquée | même diagnostic que 0x887A0005 |
| `0xC0000409` | 3221226505 | arrêt d'urgence | mémoire vidéo, fichier d'échange ou carte intégrée choisie |
| `0x80000003` | 2147483651 | assertion du jeu | fichiers du jeu à vérifier, `crashes.log` |
| `0xE06D7363` | 3765269347 | exception C++ non traitée | ce qui a été lancé, avec une piste (pilote, DLSS, mémoire) |

Pour ajouter un code, il faut le mettre à la fois dans ce tableau et dans `$CodesConnus` de
`outils\tester-scenarios.ps1`.

## 6. Les scénarios

| Fichier | Durée | Code | Ce qu'il teste | Tâches |
|---|---|---|---|---|
| `01-demarrage-normal.txt` | 75,9 s | 0 | `listed=87581`, `(37322 being made)` puis 0, menus, monde à 55,3 s, ligne `in the world` | T16, T19 |
| `02-preparation-shaders.txt` | 75,3 s | 0 | `PROGRESS 0/1000` à `1000/1000` sur la sortie, avec un rythme qui ralentit après 384 | T16, T33 |
| `03-partie-3-minutes.txt` | 180,6 s | 0 | Lignes de rythme toutes les 5 s, bilan connu (29,02 vraies images/s) ; fermer le lanceur ne tue pas le jeu | T18, T19, T37 |
| `04-plantage-acces-memoire.txt` | 63,4 s | 0xC0000005 | Rapport de plantage sur la sortie d'erreur, ligne surlignée, diagnostic | T19, T35 |
| `05-carte-graphique-perdue.txt` | 50,2 s | 0x887A0005 | Lignes `ERROR` (texte de Windows en français), diagnostic de la carte perdue | T19, T35 |
| `06-ecriture-dossier-jeu.txt` | 51,9 s | 0 | Deux `ecrire` dans le faux jeu (fichier modifié, fichier ajouté) : alerte S7 malgré le code 0 | T1D, T19 |
| `07-demarrage-tres-lent.txt` | 481,9 s | 0 | `listed=0`, `(N being made)` qui monte puis décroît jusqu'à 0, monde à 451,9 s | T16, T33 |
| `08-traduction-pipelines.txt` | 48,5 s | 0 | 45 s sans avancement, puis `programs 40210 translated of 40623` | T16 |
| `09-chauffe-froide-inachevee.txt` | 59,6 s | 0 | `listed=83521`, comptes `(N being made)` toutes les 5 s environ, plus de la moitié en création 30 s après l'annonce (froid), file pas finie à la fermeture : suivi en direct sans « Shaders prêts », chauffe non mémorisée | jalon 201 |
| `10-chauffe-chaude.txt` | 45,3 s | 0 | `listed=83521`, file refaite en 16 s (`every queued one is made`), 0 en création 30 s après l'annonce (chaud) : « Shaders prêts », paquet mémorisé chaud | jalon 201 |

Les lignes viennent de vrais journaux du banc (`s44-a1`, `vodka-w1`) lus en lecture seule et des sources de vodka
(`translate.rs`, `crash.rs`, `host.rs`) ; celles de 09 et 10, des journaux de chauffe de `tests\donnees\chauffe` (jalon 201). Les chemins y sont remplacés par `X:\faux-paquet` et `X:\faux-jlvi`. Les
bilans annoncés pour 03 et 04 ont été vérifiés avec `play-summary.py`, sur les scénarios rendus avec `{h}` à partir
de 2026-12-11T10:00:00Z.

## 7. Propositions pour `jlvi-faux-larp` (T10)

Ces choix reviennent à T10 :
- **Choix du scénario** : par exemple une variable `JLVI_FAUX_SCENARIO` (chemin du fichier). Elle n'appartient à aucune
  des familles que le lanceur efface (`LARP_*`, `VICTORY_*`, `MINIVI_*`).
- **Rejeu accéléré** : un facteur qui divise les délais, pour jouer 07 en moins d'une minute. Les horodatages `{h}`
  restent calculés sur les délais du scénario, donc le bilan ne change pas.
- **Lecture** : le faux exe refuse un scénario qui ne passe pas `tester-scenarios.ps1`, avec un message sur `erreur`
  et le code 1.

## 8. Vérifier les scénarios

```
powershell -NoProfile -File outils\tester-scenarios.ps1
```

Le script lit chaque `*.txt` du dossier (ou celui donné par `-Dossier`). Il vérifie l'encodage, l'en-tête, la forme
de chaque ligne, les délais croissants, la présence d'au moins un événement, la ligne `exit` unique et finale, le
code connu et égal au code attendu, la durée et les chemins de `ecrire`. Il sort avec le code 0 si tout est conforme,
sinon avec le code 1, en indiquant le numéro de ligne et la raison.
