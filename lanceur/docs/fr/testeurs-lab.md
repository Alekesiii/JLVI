# Pour les testeurs du PortWatch Lab

[English version](../lab-testers.md)

Cette page explique les trois choses que le lanceur JLVI fait pour les testeurs du PortWatch Lab : le **préréglage du
protocole du Lab** avec sa vérification de conformité, l'**aide au rapport du Lab**, et la **vérification avant de
tester**. Aucune n'utilise le réseau, aucune ne demande les droits d'administrateur, et rien n'est jamais envoyé nulle
part : vous copiez vous-même le rapport dans le formulaire du Lab.

## 1. Le préréglage du protocole du Lab

Le protocole du Lab demande :

- une sortie **3840x2160**, rendue en **2560x1440** et mise à l'échelle par **DLSS Qualité** (ou **FSR Qualité**, ou
  **XeSS Ultra Quality** : la même échelle 1/1,5, soit 0,667) ;
- le sur-échantillonnage du pilote (**DSR** chez NVIDIA, **VSR** chez AMD) est permis pour atteindre la 4K sur un
  écran plus petit ;
- **aucune génération d'images**, de quelque sorte que ce soit ;
- le **ray tracing activé**, comme sur la Series X (ou **coupé**, déclaré comme un mode à part) ;
- la **qualité Series X**.

### Dans la fenêtre

Ouvrez **Profils** et choisissez votre profil. La section **Protocole du PortWatch Lab** montre :

- `Protocole du Lab : conforme (RT activé)` (ou `RT coupé`), ou `Protocole du Lab : non conforme (N à corriger)` ;
- chaque point, avec ce qui ne va pas et ce que le protocole veut : sortie, mise à l'échelle, taille de rendu,
  génération d'images, console, budget de flux, qualité (textures, distance d'affichage, foule et circulation), mode
  de ray tracing ;
- des remarques qui ne rendent pas le profil non conforme : limite d'images autre que 60, mémoire vidéo non écrite
  dans le journal.

La vérification porte sur les réglages **effectifs** du profil, dans l'ordre où la couche les lit : la variable du
profil, puis les réglages de la machine de `jlvi.json` que le profil reçoit, puis le `settings.ini` de la copie des
sauvegardes du profil, puis la valeur de la couche.

Choisissez la mise à l'échelle (DLSS, FSR ou XeSS) puis cliquez sur **Appliquer le protocole du Lab (RT activé)** ou
**Appliquer le protocole du Lab (RT coupé)**. Le préréglage écrit, en une seule écriture validée et avec un
instantané de l'ancien profil :

| Réglage | Valeur |
|---|---|
| `LARP_RESOLUTION` | `3840x2160` |
| `LARP_UPSCALER` | `dlss`, `fsr` ou `xess` |
| `LARP_UPSCALER_SCALE` | `0.667` |
| `LARP_FRAME_GENERATION` | `off` |
| `LARP_FRAME_RATE` | `60` (le maximum de la couche) |
| `LARP_RT` | `hardware` (RT activé) ou `off` (RT coupé) |
| `LARP_TEXTURE_DETAIL`, `LARP_DRAW_SCALE`, `LARP_CROWD_DENSITY`, `LARP_TRAFFIC_DENSITY` | `full`, `100%`, `100%`, `100%` |
| `LARP_MEM_LOG` | `1` (mémoire vidéo écrite dans le journal pour le rapport du Lab) |
| arguments | `--console series-x`, et `--stream-budget` retiré |

Chaque profil joue toujours sur sa propre copie des sauvegardes ; rien n'est écrit dans le dossier du jeu ni dans le
paquet.

**Cartes graphiques de 8 Go.** La qualité Series X vise environ 14 500 Mo de mémoire vidéo. Sur une carte qui en a
moins, la garde de la mémoire vidéo du lanceur refuse le lancement, sauf confirmation (`--memoire-video-quand-meme` en
ligne de commande). C'est le choix du protocole, pas un défaut : attendez-vous à peu d'images par seconde sur ces
cartes, et dites-le dans vos remarques.

### En ligne de commande

```
jlvi-launcher.exe protocole-lab --profil MONPROFIL                    # vérification seule
jlvi-launcher.exe protocole-lab --profil MONPROFIL --rt on            # applique le préréglage (RT activé), puis vérifie
jlvi-launcher.exe protocole-lab --profil MONPROFIL --rt off --upscaler xess
```

Code de sortie 0 si le profil est conforme, 3 sinon.

## 2. L'aide au rapport du Lab

Après une partie, ouvrez **Bilans**, choisissez la partie, puis cliquez sur **Rapport du Lab**. Le lanceur lit le
journal de la partie (en lecture seule) et remplit ce que le formulaire du Lab demande, en un bloc de texte en anglais
(la langue du formulaire), avec un bouton **Copier** :

| Champ du formulaire | D'où il vient |
|---|---|
| Build, Version | `JLVI`, la version de la couche (`BUILD.txt` du paquet) et celle du lanceur |
| PC | processeur, carte graphique et sa mémoire, mémoire vive, Windows |
| Upscaler, Ray tracing | les variables posées pour la partie, relues dans l'en-tête du journal |
| Furthest step | Doesn't start, Exe runs, First frame, Main menu, In the world, Playable (voir plus bas) |
| Time played (min) | de la marque de début de la partie à sa marque de fin |
| Crashes | une exception non gérée ou une panique dans le journal, ou un code de sortie d'erreur Windows (0x80000000 et plus) ; un arrêt forcé n'est pas un plantage |
| Average, lowest, highest fps | les lignes par seconde de la couche **dans le monde** (**1 000 objets par image ou plus**) |
| Video memory used (GB) | pic du compte de la couche elle-même (`the card's own memory in use`), écrit avec `LARP_MEM_LOG=1` |
| RAM used by the game process (GB) | pic de l'ensemble de travail du processus du jeu (`jlvi.exe`, où le jeu tourne), lu par le lanceur à la fin de la partie |
| Frame-time log, Screenshot | pas faits par JLVI : joignez les vôtres (PresentMon, CapFrameX ou OCAT pour les temps d'image) |

Les remarques ajoutent la vérification du protocole d'après les réglages de la partie elle-même, les minutes dans le
monde, la mesure du banc de JLVI (vraies images par seconde), le code de sortie et le nom du journal.

**Étape la plus avancée**, telle que JLVI la juge d'après le journal : aucune ligne du jeu (ne démarre pas) ; des
lignes mais aucune image (l'exe tourne) ; une image présentée (première image) ; des images pendant 20 s ou plus sans
le monde (menu principal) ; une ligne par seconde à 1 000 objets par image ou plus (dans le monde) ; et **Playable**
(jouable) : au moins 10 minutes dans le monde, 20 images par seconde ou plus en moyenne, sans plantage. Corrigez-la
dans le formulaire si vous n'êtes pas d'accord.

**Le temps dans le monde** compte les écarts entre deux lignes dans le monde qui se suivent, chacun au plus 5 s : une
pause ou un écran de chargement entre elles ne compte pas.

En ligne de commande :

```
jlvi-launcher.exe rapport-lab --profil MONPROFIL                 # la dernière partie du profil
jlvi-launcher.exe rapport-lab D:\JLVI\journaux\MONPROFIL-20261213-100000.log
```

## 3. La vérification avant de tester

Dans **Profils**, cliquez sur **Vérifier ce PC pour le Lab**, ou lancez
`jlvi-launcher.exe preparation-lab --profil MONPROFIL`. Chaque point est prêt, à faire ou inconnu, avec sa solution en
clair :

| Vérification | Solution s'il manque quelque chose |
|---|---|
| Runtime Visual C++ 2015-2022 x64 (`vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` dans System32) | installer le Microsoft Visual C++ 2015-2022 Redistributable (x64), `vc_redist.x64.exe` |
| Runtime D3D12 Agility à côté de la couche (`D3D12Core.dll` là où l'exe de la couche le demande) | lancer vous-même `scripts\get-runtimes.ps1` du paquet (il télécharge dans le paquet), puis enregistrer de nouveau le paquet |
| L'écran principal peut sortir en 3840x2160 (liste des modes de l'écran) | activer DSR (NVIDIA) ou VSR (AMD) : 2,25x sur un écran 2560x1440, 4,00x sur un écran 1920x1080 |
| Place libre pour le cache des shaders (disque du cache du profil, contre `place_libre_minimum_go`) | libérer de la place, ou mettre le cache du profil sur un autre disque |
| Processeur avec AVX2 | tester sur un processeur qui a AVX2 |

Le lanceur n'installe, ne télécharge et ne change jamais rien : il vous dit quoi faire.

## Limites

- Le rapport lit le **journal** : une partie jouée avec un autre lanceur n'a pas de ligne de mémoire vive et, sans
  `LARP_MEM_LOG=1`, pas de ligne de mémoire vidéo.
- La mémoire vidéo est le compte de la couche pour le processus du jeu (DXGI), toutes les 10 s : un pic bref entre deux
  lignes n'est pas vu.
- Les images par seconde viennent des lignes par seconde de la couche, pas d'une capture des temps d'image : joignez un
  relevé PresentMon, CapFrameX ou OCAT si le Lab demande les temps d'image.
- L'étape la plus avancée et « Playable » sont la lecture du journal par JLVI ; le formulaire reste le vôtre.
