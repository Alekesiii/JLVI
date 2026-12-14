# Textes du lanceur JLVI : français et anglais

`fr.json` contient tous les textes visibles du lanceur : l'interface, la ligne de commande `jlvi-launcher.exe`, les refus, les
avertissements, les diagnostics, le bilan de fin de partie et les en-têtes du journal. C'est un objet plat
« clé → texte », et la référence : toute clé y est ajoutée d'abord. `en.json` en est la traduction anglaise, avec
exactement les mêmes clés et les mêmes paramètres (§6). Le code ne contient aucun texte visible en dur : il prend
toujours le texte par sa clé, dans la langue choisie (§7 ; voir `jlvi-core\src\textes.rs`, tâche T10 et suivantes).

Le test d'acceptation de `fr.json` est `outils\tester-textes.ps1`. Il faut le lancer après chaque modification :

```
powershell -NoProfile -ExecutionPolicy Bypass -File outils\tester-textes.ps1
```

Il sort avec le code 0 si tout passe, et 1 sinon, avec la liste des problèmes. Pour `en.json`, c'est
`outils\synchroniser-textes.ps1` et les tests Rust du module `textes` (§6).

## 1. Le fichier

- Encodage **UTF-8 sans BOM**, car `serde_json` refuse le BOM. Les accents s'écrivent en clair (é, è, à, ç…).
- L'espace insécable s'écrit **`\u00a0`** dans le fichier. Elle est invisible dans un éditeur, et l'échappement évite
  qu'un éditeur la remplace sans le dire par une espace ordinaire.
- Une entrée par ligne, avec une indentation de deux espaces. Les entrées sont regroupées par famille, et une ligne vide
  sépare les familles.
- Les valeurs sont toujours des chaînes, jamais des nombres, des listes ou des objets.

## 2. Les clés

- En ASCII minuscule, en segments `[a-z][a-z0-9_]*` séparés par des points, avec au moins deux segments. Exemples :
  `refus.administrateur`, `bilan.libelle.vraies_ips`.
- Aucune clé n'est le début d'une autre : `bilan.saccades` ne peut pas exister à côté de `bilan.saccades.un`. On peut
  ainsi changer le fichier plat en objets imbriqués sans conflit.
- Une clé ne change pas de sens. Pour changer un sens, on crée une nouvelle clé et on retire l'ancienne du code.
- Si une clé manque à l'exécution, le code affiche `app.texte_manquant` avec la clé, et le test du module doit échouer.

Familles de clés :

| Famille | Contenu |
|---|---|
| `app` | nom, titre, fenêtre unique, texte manquant |
| `onglet` | les sept onglets de la fenêtre |
| `commun` | boutons et mots courants (Oui, Annuler, Parcourir…) |
| `statut` | OK, Avertissement, Refus |
| `unite` | nombres avec leur unité (Go, Mo, ms, s, min, i/s, %) et durées |
| `console`, `dlss`, `generation` | noms affichés des valeurs techniques (Series S, Équilibré…) |
| `jouer` | écran principal |
| `prereglage` | préréglages Léger, Net, Qualité, Sans génération, Personnalisé |
| `verif` | vérifications avant lancement quand elles passent |
| `refus` | refus (le bouton Jouer est grisé) ; ils citent la raison et l'action à faire |
| `aide` | explication plus longue affichée sous un refus de même nom (`aide.empreinte_exe` sous `refus.empreinte_exe`) |
| `raison` | morceaux de phrase passés dans `{raison}` |
| `operation` | noms d'opérations passés dans `{operation}` |
| `avertissement` | avertissements qui ne bloquent pas |
| `confirmation` | fenêtres de confirmation (`titre`, `texte`, `bouton`) |
| `shaders` | états du cache, préparation, étapes, copie d'un cache |
| `partie` | partie en cours et fin de partie |
| `bilan` | bilan de fin de partie (port de `play-summary.py`) et libellés courts de ses chiffres |
| `bilans` | écran des bilans (`parties.csv`) |
| `sortie` | diagnostic de sortie du jeu (codes, plantages) |
| `diagnostic` | écran Diagnostic, en lecture seule |
| `rendu` | aperçu de la taille de rendu d'un profil (fiche du profil, Diagnostic) : sortie, échelle, mise à l'échelle |
| `memoire_video` | ce qui fixe la cible de mémoire vidéo d'un profil, passé dans `{origine_cible}` |
| `profils`, `import`, `instantanes` | profils, import des sauvegardes par copie, instantanés |
| `parametres` | schéma des réglages (libellés et descriptions des champs de `jlvi.json`, des profils et des variables, types, effets) ; textes de l'édition |
| `journal` | écran Journal, en-tête des journaux de partie, lignes de `jlvi.log` |
| `essai` | essai à blanc |
| `a_propos` | écran À propos (version, empreintes, licence, vérification d'un fichier) |
| `sommes` | vérification d'un téléchargement par ses empreintes SHA-256 (`SHA256SUMS.txt`) : page À propos et commande `verifier-sommes` |
| `maj` | mises à jour depuis le dépôt GitHub public (Paramètres, section Mises à jour) : recherche, téléchargement vérifié, installation, refus |
| `communaute` | serveur Discord du projet : panneau de la page À propos et bouton du bas de la barre latérale |
| `navigateur` | ouverture d'une page dans le navigateur (page des versions, invitation Discord) : refus et échec |
| `racine` | choix de la racine au premier démarrage |
| `touches` | page Touches et commande `touches` : actions et réglages de `bindings.ini`, conflits, problèmes, écritures |
| `cli` | messages propres à `jlvi-launcher.exe` |
| `erreur` | erreurs de lecture, d'écriture ou internes |

## 3. Règles d'écriture

1. **Tutoiement**, comme nos lanceurs actuels : « ferme-le et relance-le normalement », « tes vraies sauvegardes ».
2. **Phrases courtes**. Un refus dit ce qui se passe, puis ce qu'il faut faire. Il ne reste jamais sans action
   possible.
3. **Pas d'anglais.** Seuls restent en anglais les noms techniques : noms de fichiers (`settings.ini`, `parties.csv`,
   `crashes.log`), variables (`LARP_NO_MODS`), options de ligne de commande, noms de produits et sigles (DLSS, HAGS,
   SHA-256, NVIDIA, Series S, Alt+Entrée). Les messages anglais de la couche ne sont jamais traduits : ils restent tels
   quels dans le journal, et ne passent dans un texte qu'à travers `{message}` ou `{detail}`, avec une phrase française
   autour.
4. **Typographie française :**
   - espace insécable (`\u00a0`) avant « : », « ; », « ! », « ? » et « % » ;
   - guillemets « » avec une espace insécable à l'intérieur (`«\u00a0Réappliquer\u00a0»`), jamais de `"` ;
   - espace insécable entre un nombre et son unité (`5\u00a0s`, `{taille_mo}\u00a0Mo`, `30\u00a0i/s`) ;
   - points de suspension en un seul caractère « … », jamais trois points. Un bouton qui ouvre une confirmation ou un
     sélecteur finit par « … » (« Jouer quand même… », « Arrêter le jeu… ») ;
   - tiret cadratin « — » dans les titres composés (« Partie en cours — G7 keep ») ;
   - point médian « · » entre les éléments d'une ligne de résumé ;
   - apostrophe droite `'`, comme dans le cahier des charges et nos lanceurs. L'apostrophe courbe n'est pas utilisée.
5. **Les nombres sont mis en forme par le code avant d'être insérés**, jamais dans ce fichier, et toujours par
   `jlvi_core::nombres` (qui suit la langue des textes, voir §7) :
   - virgule décimale (« 28,4 », « 0,58 ») ;
   - espace insécable des milliers (« 83 521 », « 2 671 ») ;
   - pourcentages entiers ;
   - durées par `unite.minutes_secondes` ou `unite.heures_minutes`, les secondes sur deux chiffres quand il y a des
     minutes (« 12 min 05 s »).

   `parties.csv` garde au contraire le format machine (point décimal, sans espace), pour rester comparable aux
   bilans du banc.
6. **Pluriel.** Quand le nombre change l'accord, il y a deux clés, `.un` et `.plusieurs`. Le singulier vaut pour 0 et 1,
   comme dans `play-summary.py` (« 0 bloc », « 1 bloc », « 2 blocs »). Une clé `.aucune` existe quand zéro se dit
   autrement (« aucune bascule Alt+Entrée »). Ailleurs, la phrase place le nombre après deux-points pour éviter l'accord
   (« fichiers : 12 »).
7. **Aucune accolade littérale** dans les textes : `{` et `}` ne servent qu'aux paramètres.
8. Les textes ne contiennent ni balise HTML ni code de couleur. Le rouge d'un refus ou l'icône ✔ relèvent de
   l'interface.
9. **Ligne de commande.** Les textes contiennent des accents et des espaces insécables : `jlvi-launcher.exe` doit écrire en UTF-8
   dans la console (`SetConsoleOutputCP(65001)`), sans quoi ils s'affichent mal.

## 4. Paramètres

Un paramètre s'écrit `{nom}`, en ASCII minuscule (`[a-z][a-z0-9_]*`). Le code remplace chaque paramètre par sa valeur
déjà mise en forme. Un paramètre peut apparaître dans plusieurs textes, et toujours avec le même sens. Le test vérifie
que chaque paramètre utilisé dans `fr.json` figure dans ce tableau, et que chaque ligne du tableau sert au moins une
fois.

| Paramètre | Contenu | Exemple |
|---|---|---|
| `{action}` | nom d'une action de `bindings.ini`, ou son libellé | MoveUp |
| `{actuelle}` | version en usage sur ce PC (du lanceur, ou de la couche d'un profil), pour une mise à jour | 0.3.0 |
| `{adresse}` | adresse web ouverte dans le navigateur (page des versions du dépôt public, invitation Discord du projet) | https://github.com/exemple/JLVI/releases |
| `{apres_s}` | secondes après l'entrée dans le monde où la mesure commence | 30 |
| `{attendu}` | ce qu'attend un réglage, texte de `parametres.genre.*` | un entier de 0 à 2000 |
| `{autre}` | nom de l'autre profil d'une comparaison | G7 keep |
| `{avx2}` | « oui », « non » ou « inconnu » : le processeur a-t-il AVX2 | oui |
| `{bascules}` | nombre de bascules Alt+Entrée | 2 |
| `{blocs}` | nombre de blocs de 5 s mesurés | 30 |
| `{blocs_100ms}` | blocs avec une image de 100 ms ou plus | 8 |
| `{blocs_menu}` | blocs de menu ou de pause écartés | 3 |
| `{carte}` | nom de la carte graphique | NVIDIA GeForce RTX 4060 Laptop GPU |
| `{champ}` | nom d'un champ de profil (technique, tel quel) | sha256 |
| `{chemin}` | chemin tel que donné par l'utilisateur ou le profil | D:\JLVI\donnees\G7 |
| `{chemin_final}` | chemin final résolu par Windows (jonctions suivies) | D:\JLVI\paquets\v1.2.3\Larp\data |
| `{chemin_verifie}` | chemin final relevé par les vérifications avant lancement, celui que la couche reçoit | D:\JLVI\donnees\G7 |
| `{cible_mo}` | mémoire vidéo que vise un profil, en Mo | 14 500 |
| `{chute_s}` | plus longue chute sous 29,5 i/s, en secondes | 118 |
| `{cle}` | clé de `settings.ini` ou de `bindings.ini`, ou clé de texte manquante | upscaler_mode |
| `{code}` | code de sortie, en hexadécimal s'il est négatif ou grand | 0xC0000005 |
| `{code_perte}` | ce qui nomme la perte de la carte graphique dans le journal du jeu (règle du banc) | 0x887A0005 |
| `{coeurs}` | nombre de cœurs physiques du processeur | 8 |
| `{coeurs_e}` | nombre de cœurs E (classe d'efficacité plus basse) | 4 |
| `{coeurs_p}` | nombre de cœurs P (classe d'efficacité la plus haute) | 4 |
| `{commande}` | ligne de commande à montrer, telle quelle | larp.exe nv-profile --mb 2048 |
| `{console}` | texte de `console.*` | Series S |
| `{defaut}` | valeur du paquet d'une action ou d'un réglage de `bindings.ini` | W |
| `{date}` | date au format JJ/MM/AAAA | 10/12/2026 |
| `{destination}` | dossier de destination d'une copie | D:\JLVI\donnees\G7 |
| `{detail}` | message système ou de la couche, tel quel | Accès refusé. |
| `{disque}` | lettre du disque avec deux-points | C: |
| `{dll}` | liste des DLL inconnues, séparées par des virgules | winmm.dll, dxgi.dll |
| `{dossier}` | chemin d'un dossier | D:\JLVI |
| `{drapeau}` | chemin du fichier drapeau du banc | …\opti\bench\results\series-running.flag |
| `{duree}` | durée mise en forme par `unite.minutes_secondes` ou `unite.heures_minutes` | 2 min 33 s |
| `{ecart}` | écart signé avec la moyenne, en images/s | -1,8 |
| `{ecart_ips}` | écart entre deux moyennes de vraies images/s, sans signe | 0,38 |
| `{ecart_pct}` | même écart en pour cent du profil derrière, une décimale | 1,5 |
| `{echelle}` | échelle de rendu DLSS | 0,58 |
| `{ecoule}` | temps écoulé, mis en forme comme `{duree}` | 11 min 20 s |
| `{elements}` | morceaux de la ligne d'affichage du bilan, joints par `bilan.affichage.separateur` | fenêtre de jeu 1792x971 ; … |
| `{empreinte}` | début d'une empreinte SHA-256 lue (16 caractères) | 70a6d47d335b4a15 |
| `{en_cours}` | pipelines en cours de création (`(N being made)`) | 12 |
| `{etape}` | numéro de l'étape en cours | 2 |
| `{etapes}` | nombre total d'étapes | 3 |
| `{exe}` | nom ou chemin de l'exe du paquet | larp.exe |
| `{fait}` | quantité déjà traitée | 38 412 |
| `{famille}` | famille du paquet | larp |
| `{famille_copie}` | famille pour laquelle la copie a été faite | larp-1.2 |
| `{fenetre}` | taille de la fenêtre de jeu | 1792x971 |
| `{fichier}` | nom ou chemin d'un fichier | parties.csv |
| `{fichiers}` | nombre de fichiers | 1 204 |
| `{frequence}` | fréquence de l'écran principal, en Hz | 144 |
| `{generation}` | texte de `generation.*` | génération d'images 2x |
| `{heure}` | heure au format HH:MM | 12:51 |
| `{heure_utc}` | heure UTC au format HH:MM:SS, relue en tête d'une ligne du journal du jeu | 05:20:01 |
| `{heures}` | nombre d'heures d'une durée | 1 |
| `{ips}` | images par seconde (consigne ou dernier bloc) | 29,7 |
| `{jeu}` | dossier du jeu | C:\…\Game |
| `{journal}` | nom ou chemin d'un journal de partie | G7-20261211-210405.log |
| `{lanceur}` | nom affiché du lanceur d'où viennent des sauvegardes (`import.lanceur.*`) | Lanceur vodka |
| `{libelle}` | libellé affiché d'un profil, d'une action ou d'un réglage de `bindings.ini`, ou nom d'une ligne du diagnostic | G7 + keep (larp v1.2.6-rc.2 …) |
| `{libre_go}` | place libre en Go | 41,2 |
| `{max_mo}` | mémoire vidéo la plus haute permise à un profil (85 % de la carte), en Mo | 6 963 |
| `{ligne}` | première ligne d'un fichier (`BUILD.txt`), ou numéro de ligne | larp v1.2.6-rc.2 … |
| `{lignes}` | nombre de lignes d'un journal | 12 |
| `{limite_mo}` | taille lue au plus, en Mo | 256 |
| `{liste}` | liste de noms séparés par des virgules | G7 keep, H6 keep |
| `{maximum}` | borne haute d'un réglage, telle qu'elle se saisit | 2000 |
| `{mediane}` | médiane des blocs de 5 s, en images/s | 25,1 |
| `{message}` | message d'origine de la couche, tel quel (anglais permis) | index out of bounds |
| `{min_s}` | temps minimal dans le monde pour un bilan, en secondes | 40 |
| `{minimum}` | borne basse d'un réglage, telle qu'elle se saisit | 0.33 |
| `{minimum_go}` | place minimale demandée ou conseillée, en Go | 5 |
| `{minutes}` | nombre de minutes d'une durée | 2 |
| `{mode_dlss}` | texte de `dlss.*` | Équilibré |
| `{mode_final}` | dernier mode d'affichage écrit par la couche | Fenêtre |
| `{modele}` | modèle du processeur, tel qu'il le donne | AMD Ryzen 7 7800X3D 8-Core Processor |
| `{nom_etape}` | texte de `shaders.etape.*` | création des pipelines |
| `{nombre}` | un nombre d'éléments (clés, parties, instantanés, DLL) | 20 |
| `{nouveau}` | nouveau nom d'un profil (copie, renommage) | G7-essai |
| `{nouvelle}` | version publiée sur le dépôt GitHub du projet, pour une mise à jour | 0.6.0 |
| `{objets}` | objets dessinés par image dans le dernier bloc | 2 380 |
| `{objets_moyen}` | objets dessinés par image, en moyenne | 2 360 |
| `{operation}` | texte de `operation.*` | préparation des shaders |
| `{origine_cible}` | texte de `memoire_video.origine.*` : ce qui fixe la cible de mémoire vidéo | console Series X |
| `{option}` | option de ligne de commande, telle quelle | --profil |
| `{paquet}` | dossier du paquet | D:\JLVI\paquets\…\Larp |
| `{pid}` | numéro du processus du jeu | 12345 |
| `{pilote}` | version du pilote graphique | 581.57 |
| `{pilote_memorise}` | version du pilote NVIDIA de la chauffe mémorisée d'un paquet | 572.16 |
| `{pipelines}` | nombre de pipelines prêts | 83 521 |
| `{pire_ms}` | pire image, en millisecondes | 2 671 |
| `{plus_lent}` | bloc le plus lent, en images/s | 12,7 |
| `{pourcent}` | pourcentage entier | 46 |
| `{prereglage}` | nom affiché du préréglage (`prereglage.*.nom`) | Net |
| `{presents}` | nombre de fichiers présents d'un composant | 1 |
| `{processeurs}` | nombre de processeurs logiques | 12 |
| `{processeurs_e}` | processeurs logiques des cœurs E | 4 |
| `{processus}` | processus qui tournent, avec leur numéro | larp.exe (4120) |
| `{profil}` | nom du profil | G7 keep |
| `{protege}` | dossier protégé concerné | D:\JLVI\paquets\v1.2.3\Larp\data |
| `{raison}` | texte de `raison.*`, ou message de refus pour `jlvi.log` | il est dans le dossier du jeu |
| `{releve}` | dernier `listed=` lu dans le journal du jeu | 83 044 |
| `{rendu}` | taille de rendu DLSS | 960x544 |
| `{reste}` | temps restant estimé, mis en forme comme `{duree}` | 13 min |
| `{secondes}` | secondes d'une durée (sur deux chiffres après des minutes) | 05 |
| `{seuil}` | seuil de pipelines du profil | 50 000 |
| `{seuil_menu}` | seuil d'objets par image sous lequel un bloc est un menu | 300 |
| `{sha}` | empreinte SHA-256 abrégée à 16 caractères | 9914372c572606bd |
| `{sha_attendu}` | empreinte attendue, abrégée à 16 caractères | 9914372c572606bd |
| `{sha_complet}` | empreinte SHA-256 complète, 64 caractères | 9914372c…(64) |
| `{site}` | module et décalage où le jeu s'est arrêté, relus dans le rapport de plantage | larp-image-0123456789abcdef.dll+0x2237178 |
| `{sorte}` | texte de `machine.carte.*` : carte dédiée ou du processeur | dédiée |
| `{source}` | dossier source d'une copie | D:\JLVI\paquets\v1.2.3\Larp\data |
| `{sse4a}` | « oui », « non » ou « inconnu » : le processeur a-t-il SSE4a | non |
| `{taille_go}` | taille en Go | 12,4 |
| `{taille_mo}` | taille en Mo | 3,1 |
| `{taille_sortie}` | taille de sortie de l'image | 1920x1080 |
| `{tenue_pct}` | part des blocs à 29,5 i/s ou plus, en % entier | 13 |
| `{tenus}` | nombre de blocs à 29,5 i/s ou plus | 4 |
| `{touche}` | nom d'une touche ou d'un bouton de la souris, tel que la couche l'écrit | Space |
| `{total}` | quantité totale à traiter | 83 044 |
| `{total_go}` | mémoire totale en Go | 16 |
| `{upscaler}` | texte de `rendu.upscaler.*` : la mise à l'échelle retenue pour un profil | DLSS |
| `{usage}` | texte de `diagnostic.disques.usage_*` | cache |
| `{valeur}` | valeur à afficher avec son unité, ou valeur d'un champ | 28,4 |
| `{variable}` | nom d'une variable d'environnement | LARP_MFG_UNLOCKER |
| `{version}` | version de JLVI ou de Windows | 0.3.0 |
| `{vraies_ips}` | vraies images par seconde | 24,46 |
| `{vram_go}` | mémoire vidéo en Go | 8 |
| `{vram_mo}` | mémoire vidéo dédiée de la carte rapide, en Mo | 8 192 |

## 5. Ajouter ou modifier un texte

1. Choisir la famille, puis une clé qui dit le sens et pas la forme (`refus.drapeau_banc`, pas `refus.texte3`).
2. Écrire le texte selon les règles du §3, avec `\u00a0` aux bons endroits.
3. Si un nouveau paramètre apparaît, l'ajouter au tableau du §4, avec son contenu et un exemple.
4. Lancer `outils\tester-textes.ps1` : il doit finir sur « RÉUSSI » avec le code 0.
5. Ajouter la même clé à `en.json`, à la même place, traduite selon le §6 et avec les mêmes paramètres. Lancer
   `outils\synchroniser-textes.ps1` : il doit finir sur « synchronises » avec le code 0. Une clé modifiée dans
   `fr.json` l'est aussi dans `en.json`, dans le même commit.

## 6. La traduction anglaise : en.json

`en.json` suit les règles du §1 (UTF-8 sans BOM, espace insécable en échappement `\u00a0`, une entrée par ligne). Il a
exactement les clés de `fr.json`, dans le même ordre (la ligne N de l'un traduit la ligne N de l'autre), et pour chaque
clé les mêmes paramètres, placés où le veut la phrase anglaise. Le test Rust `parite_stricte_fr_en`
(`jlvi-core\src\textes\tests.rs`) fait échouer `cargo test` tant que ce n'est pas le cas, et liste les clés manquantes,
en trop ou aux paramètres différents. `outils\synchroniser-textes.ps1` donne la même liste, avec pour chaque clé à
traduire son texte français et la clé après laquelle l'ajouter :

```
powershell -NoProfile -ExecutionPolicy Bypass -File outils\synchroniser-textes.ps1
```

Code 0 si les deux fichiers sont synchronisés, 1 s'il y a des écarts, 2 si un fichier est illisible. Ne recopie jamais
le texte français dans `en.json` pour faire passer la parité : le test `en_json_suit_les_regles_d_ecriture_anglaises`
refuse les accents et les mots témoins du français.

Règles d'écriture de l'anglais :

1. **Anglais simple et direct**, pour des joueurs : phrases courtes, impératif (« Close it and start it again
   normally »). Un refus dit ce qui se passe, puis ce qu'il faut faire, comme en français.
2. **Mêmes termes partout** : *profile* (profil), *package* (paquet), *save copy* (copie des sauvegardes), *real saves*
   (vraies sauvegardes), *guard* (garde), *shaders*, *pipelines*, *warm-up* (chauffe), *session* (partie), *summary*
   (bilan), *dry run* (essai à blanc), *bench* et *bench series* (banc, série du banc), *layer* (couche), *JLVI root*
   (racine de JLVI), *data folder* (dossier de données), *protected folder* (dossier protégé), *preset* (préréglage),
   *snapshot* (instantané), *driver* (pilote), *hash* (empreinte), *Refused:* (Refus :).
3. **Les noms techniques restent tels quels**, comme dans `fr.json` : commandes et options de la ligne de commande
   (`jouer`, `--profil`, `--jouer-quand-meme`), noms de fichiers et de dossiers (`parties.csv`, `copies-de-securite`),
   champs des profils et de `jlvi.json` (`profil_par_defaut`, `code_tiers`).
4. **Typographie anglaise** : aucune espace avant « : ; ! ? » ni avant « % » (`{valeur}%`) ; guillemets “ ”, jamais
   de guillemet droit ni de « » ; apostrophe droite `'` ; points de suspension en un seul caractère « … » ; tiret
   cadratin « — » et point médian « · » comme en français ; espace insécable entre un nombre et son unité
   (`5\u00a0s`, `{valeur}\u00a0GB`, `30\u00a0fps`).
5. **Unités** : GB, MB, ms, s, min, h, fps, Hz.
6. **Pluriel** : le code choisit `.un` ou `.plusieurs` selon la règle française, et `.un` sert parfois aussi pour 0
   (`bilan.saccades.un`, `prereglage.applique.un`). En anglais, une tournure juste pour tout nombre (« 0 of 12
   blocks »).
7. **Nombres** : un nombre écrit dans le texte lui-même suit l'anglais (« 0.58 », « 29.5\u00a0fps ») ; un nombre
   inséré par le code est mis en forme par `jlvi_core::nombres` dans la langue choisie : point décimal et virgule des
   milliers en anglais (« 29.92 », « 2,465 »), virgule décimale et espace insécable en français.

## 7. La langue choisie

- Le champ `langue` de `jlvi.json` vaut `en` (par défaut), `fr` ou `auto`. `jlvi-launcher.exe --langue <fr, en ou
  auto>`, avant ou après la commande, l'emporte. Sans l'un ni l'autre, le lanceur parle anglais.
- `auto` prend la langue de l'interface de Windows (`GetUserDefaultUILanguage`) si c'est le français ou l'anglais,
  sinon le français.
- La langue vaut pour tout le processus et se choisit au démarrage, dans le `main` de chaque exe
  (`config::langue_choisie`). Tant qu'elle n'est pas choisie, c'est le français, la langue de référence : les tests de
  la bibliothèque parlent donc français (ceux du vrai exe passent `--langue fr`) quelle
  que soit la langue de Windows. Les commandes `textes_*` de la fenêtre passent par `texte` et suivent ce choix, sans
  rien changer aux pages TypeScript.
- Une clé absente de `en.json` prend le texte français : jamais de clé brute à l'écran.
- Un texte que le code relit (en-tête d'un journal de partie, ligne de `jlvi.log`, nom affiché d'un préréglage) a pu
  être écrit dans l'autre langue, avant un changement de langue : le lecteur le compare à chacun de ses modèles,
  `textes::modeles(cle)` ou `textes::modeles_avec(cle, parametres)`, et jamais au seul `texte(cle)`. Son test écrit le
  texte dans chaque langue et le relit dans chacune, avec `textes::dans_la_langue` (la langue du seul fil du test).
- Les nombres affichés passent par `jlvi_core::nombres` et suivent la langue. Ce que relisent des outils garde le
  format machine dans les deux langues : `parties.csv`, le JSON de `play-summary.py`, `shaders-chauds.json`,
  `empreintes.json` (test `formats_machine_independants_de_la_langue`).
