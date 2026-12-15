<p align="center">
  <img src="assets/banner.png" alt="JLVI : couche D3D12 et lanceur libres, pour Windows et Linux, sur cartes NVIDIA, AMD et Intel" width="100%">
</p>

<p align="center">
  <b>Jouez sur un PC à votre propre copie d'un titre Xbox Series.</b><br>
  Une couche D3D12 libre et un lanceur qui protège vos sauvegardes, pour Windows et Linux, sur cartes NVIDIA, AMD et Intel.
</p>

<p align="center">
  <a href="https://github.com/Alekesiii/JLVI/releases/tag/launcher-v0.4.3"><img src="https://img.shields.io/github/v/release/Alekesiii/JLVI?label=version&color=d23a7a" alt="Dernière version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-5b1a6e" alt="Licence : GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/plateforme-Windows%2010%20%7C%2011%20%C2%B7%20Linux-0078D6" alt="Plateforme : Windows 10 ou 11, et Linux">
  <img src="https://img.shields.io/badge/cartes-NVIDIA%20%C2%B7%20AMD%20%C2%B7%20Intel-ff7a4f" alt="Cartes graphiques : NVIDIA, AMD et Intel">
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Discord-rejoindre-5865F2?logo=discord&logoColor=white" alt="Discord"></a>
  <a href="https://github.com/Alekesiii/JLVI/releases"><img src="https://img.shields.io/github/downloads/Alekesiii/JLVI/total?label=t%C3%A9l%C3%A9chargements&color=d23a7a" alt="Téléchargements"></a>
</p>

<p align="center">
  <a href="https://github.com/Alekesiii/JLVI/releases/tag/launcher-v0.4.3"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger-derni%C3%A8re%20version-d23a7a?style=for-the-badge" alt="Télécharger la dernière version"></a>
  &nbsp;
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Rejoindre-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Rejoindre le Discord"></a>
  &nbsp;
  <a href="QUICKSTART.md"><img src="https://img.shields.io/badge/Lire-guide%20de%20d%C3%A9marrage-5b1a6e?style=for-the-badge" alt="Lire le guide de démarrage"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Français</b></p>

### [Windows · Télécharger JLVI 0.6.3 avec le lanceur 0.4.3](https://github.com/Alekesiii/JLVI/releases/download/launcher-v0.4.3/JLVI-0.6.3-launcher-0.4.3-windows-x64.zip)

1. Extrayez le ZIP complet dans un nouveau dossier sur le disque de votre choix. Ouvrez `launcher\jlvi-lanceur.exe`. Au premier démarrage, vérifiez et enregistrez la configuration proposée.
2. Cliquez sur **Configurer JLVI**. Pour corriger un profil existant, ouvrez **Profils**, sélectionnez le profil et cliquez sur **Relier ce profil à JLVI**. Cette action met à jour les chemins et les références du moteur. Choisissez un nouveau profil si vous souhaitez conserver les anciens réglages séparément.
3. Vérifiez le dossier détecté contenant `jlvi.exe`, puis choisissez le dossier du jeu et celui des sauvegardes. Sans sauvegarde, créez un dossier vide distinct. Validez, vérifiez le paquet avant de l’enregistrer et importez une copie des sauvegardes. Lancez un essai à blanc.
4. Si vous compilez vous-même, sélectionnez le dossier de votre propre paquet complet. Le lanceur calcule son empreinte. Les empreintes publiées servent à vérifier les téléchargements officiels.

**Première partie ou reprise après une erreur** — Fermez Vodka, extrayez le ZIP complet dans un nouveau dossier et ouvrez le lanceur de ce dossier. Dans **Profils**, sélectionnez le profil existant puis **Relier ce profil à JLVI**. Indiquez le nouveau dossier de JLVI, vérifiez les fichiers et choisissez **Enregistrer le paquet…**. Si la copie manque, relancez son import sur ce même profil. Les anciennes copies interrompues sont conservées sous un nom numéroté comme `JLVI.partiel-1`. Une fois les autres refus corrigés, choisissez **Jouer quand même…** pour la compilation initiale des shaders.

Le ZIP Windows inclut D3D12Core.dll de Microsoft (Agility SDK 1.620.2). L’utilisation et la redistribution de ce composant nécessitent l’acceptation des conditions de Microsoft dans D3D12/LICENSE.txt.

**Import de sauvegardes** — Sélectionnez votre source puis choisissez le dossier de JLVI et celui du jeu. Vérifiez les chemins avant de copier. Aucun lecteur particulier n’est requis.

**Alerte Windows** — Des moteurs antivirus ont signalé le lanceur et le programme d’installation 0.4.0. Évitez ces deux fichiers en attendant l’analyse. La version 0.4.3 est non signée. Les empreintes SHA-256 permettent de vérifier les fichiers téléchargés sans garantir leur innocuité.

JLVI fait tourner, sur un PC, un titre Xbox Series de la génération actuelle, conçu avec le GDK de Microsoft, à partir d'une copie de ce titre qui vous appartient. Deux programmes partagent ce dépôt :

- **la couche** (`jlvi.exe`), écrite en Rust sous licence GPL-3.0-or-later. Elle charge l'exécutable du titre en mémoire, répond à ses appels système de console (HLE), recompile ses shaders de console en DXIL et dessine chaque image avec Direct3D 12. Elle tourne sous Windows, et sous Linux par Proton ou Wine ;
- **le lanceur** (`lanceur/`), un petit programme Rust et Tauri pour Windows et Linux qui vérifie le PC, le dossier du titre et le paquet de la couche avant chaque démarrage, fait jouer le titre sur une copie de vos sauvegardes, propose une qualité graphique adaptée à votre matériel, gère les mods et prépare un rapport de problème. Son seul accès au réseau est la vérification des mises à jour décrite dans [Le lanceur](#le-lanceur).

La couche descend de vodka, de skuza, un membre de la famille larp, et JLVI 0.6.3 contient vodka v0.7.5 en entier. Ce n'est pas une copie renommée : [Ce que JLVI ajoute](#ce-que-jlvi-ajoute) donne, pour chaque partie que nous avons écrite ou reprise, le fichier source, l'interrupteur qui la commande et les tests qui la couvrent. Quand une partie vient d'un autre projet, ce projet est nommé sur la même ligne.

> [!IMPORTANT]
> **This repository contains no game files, code, assets, saves, caches or SDK binaries.**
> Ce dépôt ne contient aucun fichier, code, ressource, sauvegarde ou cache du jeu, ni aucun binaire de SDK. Utilisez votre propre copie du titre, obtenue légalement. JLVI ne la fournit pas, ne la récupère pas et n'écrit jamais dans son dossier.
> JLVI est un projet amateur indépendant, sans lien avec le développeur ou l'éditeur du titre, ni avec les auteurs des projets sur lesquels il s'appuie (crédités plus bas, chacun garde sa licence).

**Sommaire :** [Démarrage rapide](#démarrage-rapide) · [Compatibilité](#compatibilité) · [Pourquoi JLVI](#pourquoi-jlvi) · [Nouveau dans la 0.6.3 et le lanceur 0.4.0](#nouveau-dans-la-063-et-le-lanceur-040) · [Le lanceur](#le-lanceur) · [État](#état) · [Comparaison avec les autres builds](#comparaison-avec-les-autres-builds) · [Exemple de banc](#exemple-de-banc) · [Dépannage et FAQ](#dépannage-et-faq) · [Ce que JLVI ajoute](#ce-que-jlvi-ajoute) · [Compiler depuis les sources](#compiler-depuis-les-sources) · [Crédits](#crédits) · [Licence](#licence) · [Communauté et aide](#communauté-et-aide)

---

## Démarrage rapide

> [!TIP]
> Toutes les commandes, le protocole du PortWatch Lab et l'emplacement des journaux : [QUICKSTART.md](QUICKSTART.md).

### Windows

1. **Télécharger et vérifier.** Sur la page [Releases](https://github.com/Alekesiii/JLVI/releases), prenez `JLVI-0.6.3-launcher-0.4.3-windows-x64.zip` et `SHA256SUMS.txt` de la même version, puis comparez-les dans PowerShell. Jetez tout fichier dont l'empreinte diffère.

   ```powershell
   Get-FileHash -Algorithm SHA256 .\JLVI-0.6.3-launcher-0.4.3-windows-x64.zip
   ```

2. **Extraire dans un dossier à vous**, par exemple `C:\JLVI\` : pas dans le dossier du titre, pas sous `Program Files`, pas sur un lecteur réseau. La couche `jlvi.exe` est à la racine de l'archive et le lanceur dans `launcher\`.
3. **Ajouter les prérequis.** Le Microsoft Visual C++ 2015-2022 Redistributable (x64), puis les composants tiers. Le script prend chacun chez son éditeur et vérifie l'empreinte SHA-256 qu'il contient.

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\get-runtimes.ps1 -Components DLSS,Streamline,FSR,SDL3
   ```

4. **Ouvrir le lanceur** (`launcher\jlvi-lanceur.exe`). Il examine le PC en lecture seule, propose des réglages et une qualité graphique adaptée à votre matériel, et demande le dossier du titre et celui de la couche. Vos sauvegardes sont copiées, vérifiées, et le titre joue sur cette copie. Vous venez d'un autre lanceur ? Son assistant d'import reprend vos sauvegardes.
5. **Jouer une première fois pour construire le cache des shaders.** Le premier démarrage dure **30 à 50 minutes**, avec des saccades et un processeur chargé, le temps de construire le cache sur votre PC ; le lanceur note quand le paquet est chaud. Les démarrages suivants réutilisent le cache.

### Linux

1. **Télécharger et vérifier** `JLVI-<version>-linux-x86_64.tar.gz` et `SHA256SUMS.txt` de la même version :

   ```sh
   sha256sum -c --ignore-missing SHA256SUMS.txt
   ```

2. **L'extraire dans un dossier à vous** (`tar xzf JLVI-<version>-linux-x86_64.tar.gz`), hors du dossier du titre. L'archive contient le même `jlvi.exe` que le zip Windows, les shaders de remplacement et les scripts `linux/`.
3. **Choisir comment le lancer :** Proton par [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher) (un GE-Proton récent ou Proton Experimental), ou Wine avec un préfixe 64 bits qui contient vkd3d-proton et DXVK. Les étapes, la vérification de votre configuration et le compilateur de shaders dont la couche a besoin (récupéré chez Microsoft et vérifié par son SHA-256 sur votre PC, jamais fourni par JLVI) sont dans `linux/README.md`, dans l'archive.
4. **Ouvrir le lanceur Linux natif** depuis le dossier extrait avec `./launcher/jlvi-lanceur` (GTK 3, WebKitGTK 4.1, glibc 2.35+). Pour la ligne de commande, utiliser `./launcher/jlvi-launcher --help`. Lire `LINUX.md` avant de commencer. La version Linux est expérimentale. Le jeu sous Linux reste à valider. Faites une sauvegarde avant tout essai.
5. **Jouer une première fois pour construire le cache des shaders**, comme sous Windows.

---

## Compatibilité

JLVI est compatible avec :

| | |
|---|---|
| **Systèmes** | Windows 10 et 11, 64 bits · Linux x86_64 (par Proton avec umu-launcher, ou Wine avec vkd3d-proton) |
| **NVIDIA** | GeForce RTX séries 20, 30, 40 et 50 |
| **AMD** | Radeon RX série 6000 et plus récentes (RDNA 2, RDNA 3, RDNA 4) |
| **Intel** | Cartes Arc, et puces graphiques intégrées Intel |

La couche n'a pas de liste de cartes autorisées : elle prend la carte graphique la plus puissante du PC qui a les fonctions Direct3D 12 ci-dessous, et ne garde une puce intégrée que si aucune carte dédiée ne les a. Chaque fabricant reçoit ses propres réglages quand il en a besoin : DLSS, Reflex et Streamline sur NVIDIA, les contournements de vodka-rdna et les correctifs FSR sur AMD, un contournement du compilateur de shaders et les extras XeSS sur Intel.

Si quelque chose ne marche pas sur votre PC, dites-le-nous sur le [serveur Discord](https://discord.gg/W9fQn59dgT) avec votre processeur, votre carte graphique et la version du pilote, pour que ce soit corrigé.

### Configuration minimale

| Élément | Demandé |
|---|---|
| Système | Windows 10 ou 11 64 bits, depuis un compte normal (JLVI refuse de tourner en administrateur), ou un Linux x86 64 bits avec Proton ou Wine. |
| Processeur | Un processeur avec AVX2 : les versions publiées visent `x86-64-v3`. |
| Carte graphique | Direct3D 12 au niveau 12_0 avec le Shader Model 6.6, les barrières améliorées et les mesh shaders, avec un pilote à jour. Le ray tracing utilise DXR 1.1 ; sans lui, la couche coupe le ray tracing. Sous Linux, ces fonctions viennent de vkd3d-proton et de votre pilote Vulkan. |
| Mémoire vidéo | 8 Go conseillés. La page **Machine** du lanceur propose une qualité selon votre mémoire vidéo et votre mémoire vive : Basse sous 8 Go, Moyenne dès 8 Go, Haute dès 12 Go, Ultra dès 16 Go (avec 32 Go de mémoire vive). |
| Mémoire vive | 16 Go conseillés, davantage avec une puce intégrée, qui y prend sa mémoire vidéo. |
| Runtime Visual C++ (Windows) | Le runtime Microsoft Visual C++ 2015-2022 x64 : `jlvi.exe` a besoin de `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` et `MSVCP140.dll`. La vérification préalable du lanceur dit s'il est présent. |
| SDK Agility Direct3D 12 (Windows) | Version 1.620.2 à côté de la couche (`scripts\get-runtimes.ps1` peut la récupérer). |
| Espace disque | Environ 20 Go libres pour le cache des shaders, construit sur votre PC pendant que vous jouez, et la copie des sauvegardes. |
| WebView2 (lanceur Windows) | Microsoft Edge WebView2, déjà présent sous Windows 11 et sur un Windows 10 à jour. |

> [!NOTE]
> **Puces graphiques intégrées.** Une puce intégrée partage la mémoire du PC et est bien plus lente qu'une carte dédiée : attendez-vous à peu d'images par seconde, même avec la qualité Basse que propose le lanceur, et à un premier démarrage plus long. Les puces intégrées sans mesh shaders (par exemple les anciennes Intel UHD et Iris Xe) ne peuvent pas dessiner les parties de l'image qui en ont besoin. Les puces Intel Arc des processeurs Core Ultra ont les mesh shaders et DXR 1.1.

---

## Pourquoi JLVI

<table>
<tr>
<td width="33%" valign="top">
<b>Tous les fabricants, deux systèmes</b><br><br>
NVIDIA GeForce RTX 20 à 50, AMD Radeon, Intel Arc et puces intégrées Intel, sous <b>Windows</b> et sous <b>Linux</b> (Proton ou Wine). Le même <code>jlvi.exe</code> tourne sur les deux.
</td>
<td width="33%" valign="top">
<b>Publié seulement après 10 démarrages propres</b><br><br>
Les tuiles de ray tracing ne sont plus retirées tant que leur tampon vit. JLVI 0.5.2, 0.5.3, 0.6.0, 0.6.1 et 0.6.3 ont chacun fait <b>10 démarrages propres sur 10</b> d'affilée avant d'être publiés.
</td>
<td width="33%" valign="top">
<b>Du code natif sur tout processeur</b><br><br>
Les instructions propres au processeur AMD de la console (<code>insertq</code>, <code>extrq</code>, <code>monitorx</code>, <code>mwaitx</code>, <code>clzero</code>, <code>clwb</code>) sont réécrites en code natif au chargement, avant la première instruction du titre : les processeurs Intel ne s'y arrêtent plus.
</td>
</tr>
<tr>
<td width="33%" valign="top">
<b>Un lanceur qui vérifie d'abord</b><br><br>
<b>Douze gardes</b> avant tout démarrage : jamais administrateur, une seule session à la fois, fichiers du paquet inchangés depuis leur enregistrement, shaders chauds, assez de place libre. Le titre joue toujours sur une <b>copie vérifiée de vos sauvegardes</b>.
</td>
<td width="33%" valign="top">
<b>Une qualité adaptée au matériel</b><br><br>
Nouveau dans le lanceur 0.4.0 : la page <b>Machine</b> propose Basse, Moyenne, Haute ou Ultra selon votre mémoire vidéo et votre mémoire vive, explique pourquoi, et ne l'applique à un profil que sur votre clic.
</td>
<td width="33%" valign="top">
<b>Mods, diagnostic, rapports</b><br><br>
Nouveau dans le lanceur 0.4.0 : une page <b>Mods</b> qui allume chaque fichier un par un, un <b>mode diagnostic</b> avec journal des plantages et vidages mémoire, et <b>Préparer un rapport</b>, un zip de journaux nettoyés que vous joignez vous-même.
</td>
</tr>
<tr>
<td width="33%" valign="top">
<b>Le PortWatch Lab en un clic</b><br><br>
Un <b>préréglage du protocole du Lab</b> écrit en une écriture vérifiée, une <b>vérification préalable</b> du PC en lecture seule, et un <b>rapport pour le Lab</b> tiré du journal de session, prêt à copier dans son formulaire. Rien n'est envoyé.
</td>
<td width="33%" valign="top">
<b>Reprenez vos sauvegardes</b><br><br>
Un <b>assistant d'import</b> copie les sauvegardes d'un autre lanceur (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory et d'autres) dans un profil JLVI. Vos sauvegardes d'origine sont <b>seulement lues</b>.
</td>
<td width="33%" valign="top">
<b>Mises à jour vérifiées</b><br><br>
Le lanceur consulte les <b>versions publiées de ce dépôt</b> sur GitHub. Une nouvelle version n'est téléchargée que sur votre demande, <b>vérifiée par son SHA-256</b>, puis dépaquetée dans un nouveau dossier à côté de l'actuel.
</td>
</tr>
</table>

Chaque correctif et chaque interrupteur de JLVI est crédité à son auteur et a son propre interrupteur `LARP_*`, pour être mesuré seul ou coupé.

---

## Nouveau dans la 0.6.3 et le lanceur 0.4.0

**La couche, 0.6.3**

- **vodka v0.7.5.** La couche s'appuie maintenant sur vodka v0.7.5 (avec la v0.7.4) : la pluie qui manquait revient, travail sur le processeur, l'enregistrement des commandes, le streaming, le ray tracing et le son (plus de grésillements sur les processeurs 8 cœurs et 16 fils), durcissement repris de Beer-by-Foxhound, et une résolution de modèle DLSS 5 à 25 %. Tous les correctifs de JLVI sont gardés : le contrôle des signatures en trouve 26 sur 26.
- **En option, coupés par défaut.** **Rain Fix** (`LARP_RAIN_FIX=1`, ou en direct dans F10) garde la pluie avec les préréglages de météo humide hors des missions. **Reflex 2 Frame Warp** (dans F10, avec un réglage de portée) demande le `nvngx_latewarp.dll` de NVIDIA, que JLVI ne fournit pas ; `scripts\get-runtimes.ps1 -Components DLSSLATEWARP` récupère la copie signée de NVIDIA seulement si vous le demandez.
- **Repris de vodka-rdna v1.4.1-pre.1 et pre.2.** Chiffres de mémoire de la carte sur les longues sessions, extras XeSS sur Intel Arc (masque réactif, Ultra Quality Plus, netteté), un **mode diagnostic** (`LARP_DIAGNOSTIC`, coupé) qui écrit un journal détaillé, un rapport de plantage et un vidage mémoire, des **script hooks** (`LARP_SCRIPT_HOOKS`, vide sauf si la page Mods du lanceur le remplit) et des correctifs FSR sur AMD.
- **Votre cache de shaders est gardé** si vous venez de la 0.6.2 : ni le traducteur ni la clé du cache ne changent. Depuis la 0.6.1 ou plus ancienne, il est reconstruit une fois au premier démarrage.
- **Linux.** Une archive `linux-x86_64` accompagne désormais chaque version : le même `jlvi.exe`, lancé par Proton (umu-launcher) ou Wine.

**Le lanceur, 0.4.0** (fonctions reprises du lanceur de vodka-rdna, adaptées aux règles de JLVI : rien n'est écrit sans un clic, rien ne demande les droits d'administrateur, rien n'est téléchargé)

- **Qualité graphique adaptée au matériel** sur la page **Machine** : Basse, Moyenne, Haute ou Ultra selon la mémoire vidéo et la mémoire vive lues sur ce PC, avec la raison. Une qualité au-dessus de votre PC ne s'applique qu'avec une case **Forcer** explicite et son avertissement.
- **Page Mods :** liste les fichiers `.dll` et `.asi` du dossier des mods du profil, un sous-dossier par mod, chacun allumé un par un après un avertissement clair. La prise en charge des mods est allumée avec zéro mod : rien ne se charge tant que vous n'allumez pas un fichier.
- **Mode diagnostic** (page Diagnostic, ou Paramètres) : la couche écrit son journal détaillé, son journal des plantages et ses vidages mémoire dans `journaux\diagnostic\<profil>`. La page Jouer affiche « Mode diagnostic actif » pendant la session.
- **Préparer un rapport** (page Diagnostic) : un zip des journaux nettoyés (aucun chemin personnel, nom d'utilisateur, nom de PC ni adresse e-mail), des bilans de session et d'un résumé non personnel du matériel, enregistré dans le dossier de votre choix. Rien n'est envoyé, et les vidages mémoire sont laissés de côté.
- **Vérifications du PC** (lecture seule) : le type du disque du cache, et si le dossier du cache est exclu de l'analyse de Microsoft Defender, avec les étapes pour le faire vous-même.
- **Préréglages de diagnostic** pour les variables d'environnement personnalisées (`LARP_LOG`, `LARP_D3D12_DRED`, `LARP_D3D12_DEBUG`) et **schémas de touches** (« Classic » et « Standard ») sur la page Touches.

La liste complète, avec chaque auteur crédité, est dans `CHANGELOG.md`.

---

## Le lanceur

Écrit pour JLVI dans un espace de travail Rust (`jlvi-core`, `jlvi-cli`, `jlvi-ui`), avec une fenêtre (`jlvi-lanceur.exe`) et une ligne de commande (`jlvi-launcher.exe`). Il garde plusieurs profils et refuse de démarrer plutôt que de risquer vos sauvegardes ou un paquet abîmé. Les captures ci-dessous montrent une configuration d'exemple, avec l'interface en anglais.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-play.png" alt="Page Jouer : les douze vérifications réussies pour un profil"><br><sub><b>Jouer :</b> douze vérifications avant chaque démarrage.</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-machine-quality.png" alt="Page Machine : qualité graphique proposée selon la mémoire vidéo et la mémoire vive"><br><sub><b>Machine :</b> la qualité proposée pour votre matériel.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-mods.png" alt="Page Mods : fichiers du dossier des mods du profil, allumés un par un"><br><sub><b>Mods :</b> chaque fichier allumé un par un, après un avertissement.</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-settings.png" alt="Page Paramètres : chaque réglage avec ses valeurs permises et sa valeur par défaut"><br><sub><b>Paramètres :</b> chaque changement vérifié avant d'être écrit.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-diagnostics.png" alt="Page Diagnostic : mode diagnostic et vérifications du cache en lecture seule"><br><sub><b>Diagnostic :</b> mode diagnostic et vérifications du PC en lecture seule.</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/launcher-report.png" alt="Page Diagnostic : Préparer un rapport, un zip de journaux nettoyés"><br><sub><b>Préparer un rapport :</b> des journaux nettoyés dans un zip, rien n'est envoyé.</sub></td>
</tr>
</table>

| Fonction | Ce qu'elle fait |
|---|---|
| **Douze gardes avant le démarrage** | Pas administrateur, aucune autre session en cours, une copie des sauvegardes et non les vraies, exécutables et DLL du paquet inchangés depuis leur enregistrement, shaders chauds pour le pilote actuel, assez de place libre, et d'autres. |
| **Une copie des sauvegardes par profil** | Le titre joue sur une copie vérifiée sous `%LOCALAPPDATA%\JLVI`, jamais sur l'original, que JLVI se contente de lire. |
| **Qualité adaptée au matériel** · *nouveau en 0.4.0* | Basse, Moyenne, Haute ou Ultra selon votre mémoire vidéo et votre mémoire vive. Seules la définition, l'échelle de rendu et le détail des textures du profil choisi changent ; la génération d'images, la mise à l'échelle et la limite de 60 images/s restent celles du profil. |
| **Mods** · *nouveau en 0.4.0* | Le dossier des mods du profil (`<racine>\mods\<profil>`), chaque `.dll` ou `.asi` allumé un par un. La liste passe à la couche par `LARP_SCRIPT_HOOKS`. |
| **Mode diagnostic et Préparer un rapport** · *nouveau en 0.4.0* | Journal détaillé, journal des plantages et vidages mémoire par profil ; un zip de journaux nettoyés et de bilans, enregistré où vous voulez. |
| **Assistant d'import des sauvegardes** | Trouve les sauvegardes de vodka, LarpCity, larp, MiniXS, larp-amd, VIctory et d'autres, ou prend un dossier de votre choix, et les copie dans un profil. Les originaux sont seulement lus. |
| **Mises à jour depuis GitHub** | **Paramètres > Mises à jour** : consulte les versions de ce dépôt au démarrage (peut être coupé) ou sur **Rechercher des mises à jour** ; ne télécharge que sur votre clic ; vérifie le SHA-256 avec `SHA256SUMS.txt` ; dépaquette dans un nouveau dossier à côté de l'actuel. |
| **Relevé du PC** | Relevé en lecture seule du processeur et d'AVX2, des cartes graphiques et de leur pilote, de la mémoire, des écrans et de la place libre, puis réglages proposés avec leurs raisons. |
| **Préréglage et rapport du PortWatch Lab** | Une écriture vérifiée pour le protocole du Lab, et un rapport tiré du journal de session, prêt à copier dans le formulaire du Lab. |
| **Copie nettoyée d'un journal** | Retire de votre journal de session le dossier de votre profil Windows, votre nom d'utilisateur et le nom du PC avant de le partager. |

> [!NOTE]
> **Ce qui passe par le réseau.** La couche `jlvi.exe` n'a ni mise à jour automatique, ni télémétrie, ni code réseau ; le titre qu'elle fait tourner n'atteint que la boucle locale. Le lanceur n'a pas de télémétrie non plus. Son seul accès au réseau est la recherche des mises à jour : il lit les versions de ce dépôt sur GitHub et n'envoie rien sur vous ni sur votre PC. La recherche au démarrage se coupe dans **Paramètres > Mises à jour**. Chaque téléchargement est vérifié par son SHA-256 avant usage, et rien n'est dépaqueté sans votre confirmation. La ligne de commande `jlvi-launcher.exe` n'a pas de code réseau.

Quelques idées suivent MiniXS-Launcher (mode portable), le lanceur de vodka (diagnostic de sortie, aperçu de la taille de rendu), le lanceur de vodka-rdna (qualités selon le matériel, mode diagnostic, zip de rapport, gestionnaire de mods, vérifications du PC), larpcity #1879 (mode sans échec) et la PR #1029 de larp-amd (garde des archives), comme le crédite le README du lanceur. Mode d'emploi : [QUICKSTART.md](QUICKSTART.md) et `lanceur/docs/lab-testers.md`.

---

## État

Couche **0.6.3** (vodka v0.7.5 fusionné dans JLVI 0.6.2, plus des reprises de vodka-rdna v1.4.1-pre.1 et pre.2) · lanceur **0.4.0** · zip Windows et archive Linux.

| Domaine | État | Remarques |
|---|---|---|
| Recompilateur de shaders de console (vers DXIL, shaders HLSL de remplacement) | Fonctionne | Les traductions sont gardées sur disque. La 0.6.3 garde le traducteur et la clé de cache de la 0.6.2. Les shaders de remplacement sont dans `shaders/replace/` et compilés avec DXC à la construction. |
| Rendu D3D12 (pipelines, signatures racines, tas de descripteurs, barrières améliorées, ressources en tuiles) | Fonctionne | Un manifeste des pipelines chauds les reconstruit au démarrage. |
| Ray tracing DXR | Fonctionne, allumé | Demande DXR 1.1. Les tuiles de ray tracing ne sont jamais retirées tant que leur tampon vit (`LARP_RT_DEFER_UNMAP`, par défaut `never`). |
| Instructions propres aux processeurs AMD sur processeurs Intel | Fonctionne | Réécrites en code natif au chargement, avant la première instruction du titre. |
| Processeurs hybrides (cœurs P et cœurs E) | Allumé | Le travail de fond va sur les cœurs E ; les fils du titre gardent les cœurs P. |
| Mise à l'échelle et génération d'images (DLSS, FSR, XeSS, Reflex) | Repris de vodka | Les composants des fabricants ne sont pas dans ce dépôt ; le script facultatif `scripts\get-runtimes.ps1` les récupère chez leurs éditeurs et vérifie des empreintes SHA-256 fixées. |
| Linux | Expérimental · Proton ou Wine | Le même `jlvi.exe`, dans l'archive `linux-x86_64`, avec ses scripts `linux/`. La couche détecte Wine d'elle-même et s'y adapte. Le lanceur Linux natif est expérimental. Consultez `LINUX.md` dans l’archive. |
| Lanceur | 0.4.0 | Profils, douze gardes avant le démarrage, une copie des sauvegardes par profil, suivi de la mise en chauffe, bilans de session, relevé du PC, qualité adaptée au matériel, mods, mode diagnostic, zip de rapport, préréglage et rapport du Lab, import des sauvegardes, mises à jour depuis GitHub. |
| Validation de stabilité de la 0.6.3 | Réussie, 10 sur 10 | 10 démarrages propres d'affilée, sans perte de la carte graphique. Une version de JLVI n'est publiée qu'après une telle série ; 0.5.2, 0.5.3, 0.6.0 et 0.6.1 ont aussi fait 10 sur 10. |

---

## Comparaison avec les autres builds

JLVI 0.6.3 à côté des cinq builds en tête du classement du PortWatch Lab. Les cases des autres projets ont été lues le 14/12/2026 dans leur code, leur documentation et leurs notes de version, et dans les données publiques de PortWatch ; elles ont pu changer depuis. « non documenté » veut dire que nous n'avons rien trouvé dans un sens ou dans l'autre. Les corrections sont bienvenues dans une issue.

| | **JLVI 0.6.3** | vodka v0.7.1 | larp-amd 4.7.3 | LarpCity v1.3.1 | vodka-rdna v1.4.0 | MiniXS v2.2.1 |
|---|---|---|---|---|---|---|
| Basé sur | vodka v0.7.5 | larp (build CNF) | LarpCity | VIctory, via le larp de CNF | vodka 0.6.1 | LarpCity |
| Licence | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later |
| NVIDIA | **Oui** | Oui (testé) | Oui | Oui | Non visé | Oui |
| AMD Radeon | **Oui** | Expérimental | Oui (cible principale) | Oui (build propre) | Oui (RX 7900 XTX testée) | Oui |
| Intel Arc | **Oui** | Non vérifié | Oui | Série B seulement | non documenté | Cité par son lanceur |
| Rang · score PortWatch Lab¹ | Non classé (nommé) | 1 · 93,3 | 2 · 91,2 | 3 · 90,5 | 4 · 89,8 | 5 · 88,5 |
| Images/s PortWatch Lab, RT allumé² | Pas encore de rapport | 26,8 | 24,6 | 23,5 | 27,5 | 24,7 |
| Correctif de la perte de carte en RT, validé par une série de démarrages | **Oui (10 démarrages sur 10)**³ | non documenté⁴ | non documenté⁴ | non documenté⁴ | non documenté⁴ | Correctif de JLVI depuis la v2.2.0, aucune validation documentée⁸ |
| Instructions propres à AMD réécrites au chargement (processeurs Intel) | **Oui** | Partiel⁵ | Partiel⁵ | Non⁶ | Partiel⁵ | Non⁶ |
| Lanceur | Oui | Oui | Oui⁷ | Scripts⁷ | Oui | Oui (MiniXS-Launcher) |
| Accès réseau du lanceur | Mises à jour seulement, depuis les versions GitHub de ce dépôt | Oui | Oui | non documenté⁷ | Oui | Oui |
| Copie des sauvegardes par profil | **Oui** | Non | non documenté⁷ | Non | Non | Non |
| Vérifications avant le démarrage | **Oui (12)** | Oui | Avertissements | Oui | Oui | Oui |
| Préréglage et rapport du protocole du Lab | Oui | Non | non documenté⁷ | non documenté⁷ | Non | Oui |

<details>
<summary><b>Notes et méthode</b> (notes 1 à 8, sources)</summary>

1. Lu dans les données publiques de PortWatch telles qu'écrites le 14/12/2026 à 12:22 UTC, et classé avec la règle du site : builds en test, chacun dans son meilleur mode de ray tracing parmi ceux qui ont au moins 25 testeurs et toutes les parties mesurées. JLVI est nommé dans le Lab mais n'a pas encore de testeur, donc ni rang ni chiffre du Lab.
2. Le nombre d'images par seconde du Lab avec le ray tracing allumé, tiré des rapports des testeurs, tel que le Lab l'estime pour son PC de référence (classe RTX 4070 / Ryzen 7 7700X, 1440p mis à l'échelle en 4K, sans génération d'images).
3. Depuis la 0.5.2, JLVI ne retire plus les tuiles de ray tracing tant que leur tampon vit (`LARP_RT_DEFER_UNMAP`, par défaut `never`). JLVI 0.5.2, 0.5.3, 0.6.0, 0.6.1 et 0.6.3 ont chacun fait 10 démarrages d'affilée sans perte de la carte avant d'être publiés.
4. Ces builds documentent d'autres mesures contre la perte de la carte : un profil du pilote NVIDIA avec un tas de shaders plus grand et, pour plusieurs d'entre eux, des correctifs de ray tracing dans le code. Nous n'avons trouvé aucun correctif qu'ils documentent comme validé par une série de démarrages avec le ray tracing allumé.
5. Les boucles de remise à zéro `clzero` sont réécrites au chargement de l'exécutable ; les autres instructions sont traitées quand elles provoquent une faute (émulées, ou corrigées sur place à la première faute).
6. Traitées quand elles provoquent une faute : émulées par un gestionnaire d'exceptions, certains sites étant corrigés sur place à la première faute.
7. LarpCity lance le titre par des scripts de son paquet, et le lanceur de larp-amd vient dans son paquet. Nous n'avons pas trouvé leur source dans les dépôts des projets : pour ces cases, nous n'avons lu que la documentation et les notes de version.
8. Depuis la v2.2.0, MiniXS pose `LARP_RT_DEFER_UNMAP=never` par défaut ; son code et ses notes de version disent que c'est repris de JLVI. Nous n'avons trouvé aucune série de démarrages documentée pour lui.

Méthode : chiffres de PortWatch tirés du fichier public `data/community.json` du site (écrit à 12:22 UTC et lu à 12:37 UTC le 14/12/2026) ; toutes les autres cases des cinq autres builds tirées de la dernière version de chaque projet sur GitHub à cette date. Dépôts : skuza-oss/vodka, iceboerg00/larp-amd, larpcity/larp, VGLALALA/vodka-rdna, Androtim/MiniXS et Androtim/MiniXS-Launcher.

</details>

---

## Exemple de banc

> [!NOTE]
> Ce sont nos propres chiffres, sur un seul portable, et aucun tiers ne les a vérifiés. Votre processeur, votre carte, votre pilote, vos réglages et l'état de votre cache de shaders les changeront.

- **Machine :** Intel Core i5-12450H, NVIDIA GeForce RTX 4060 Laptop GPU (8 Go), Windows 11.
- **JLVI 0.6.3 sur notre scène de banc**, limite à 60 : environ **39,0 vraies images par seconde dans le monde** et **38,2 en cinématique**, avec la carte graphique occupée environ 98 % du temps. Seules les images rendues par le titre comptent (les « vraies » images) ; les images générées sont laissées de côté.
- **Validation de stabilité :** 10 démarrages propres sur 10, sans perte de la carte graphique.

Ces chiffres décrivent un seul PC. Ce n'est pas une série A/B : ils ne classent pas la 0.6.3 face aux autres versions ou aux autres builds.

<details>
<summary><b>Mesures précédentes</b> (série A/B de la 0.5.2, protocole du PortWatch Lab avec la 0.6.1)</summary>

- **Série A/B, JLVI 0.5.2 face à un build de référence fondé sur larp**, même PC, limite à 60, même scène, 4 passages par build, builds en alternance : monde 35,33 contre 30,66 vraies images/s, cinématiques 31,97 contre 26,23. Chaque passage de JLVI 0.5.2 a battu chaque passage de référence.
- **Protocole du PortWatch Lab avec JLVI 0.6.1** (sortie 3840x2160, rendu 2560x1440 avec DLSS Qualité, ray tracing allumé, sans génération d'images, qualité Series X, limite à 60, environ 5 minutes dans le monde, une session) : 11,2 images/s en moyenne (de 8,2 à 19,6), au plus 7,59 Go de mémoire vidéo, aucun plantage. Le protocole demande environ 14,5 Go de mémoire vidéo, bien plus que les 8 Go de cette carte.

</details>

---

## Dépannage et FAQ

<details>
<summary><b>Problèmes courants et quoi faire</b></summary>

| Symptôme | Quoi faire |
|---|---|
| `jlvi.exe` s'arrête tout de suite : « VCRUNTIME140_1.dll est introuvable » | Le Microsoft Visual C++ 2015-2022 Redistributable (x64) manque. Prenez-le sur la page de Microsoft « Latest supported Visual C++ Redistributable downloads ». La vérification préalable du lanceur dit s'il est présent. |
| Le journal dit « host device requires Shader Model 6.6 » ou « no D3D12 enhanced barriers » | Le pilote graphique est trop ancien, ou la carte n'a pas ces fonctions Direct3D 12. Mettez à jour le pilote depuis le site du fabricant. Sous Linux, mettez à jour Proton (ou vkd3d-proton) et votre pilote Vulkan. |
| Windows SmartScreen : « Windows a protégé votre ordinateur » | Les programmes ne sont pas encore signés. Cliquez sur **Informations complémentaires**, puis **Exécuter quand même**, seulement pour des fichiers dont vous avez vérifié l'empreinte. |
| Le premier démarrage est très long et saccade | Normal : le cache des shaders se construit sur votre PC, ce qui prend 30 à 50 minutes. Les démarrages suivants le réutilisent. |
| L'essai à blanc refuse avec « Shaders non prêts » | Normal avant la première session. `jouer --jouer-quand-meme` ne passe que ce refus-là. |
| La qualité Series X est refusée sur une carte de 8 Go | C'est la garde de la mémoire vidéo : la qualité Series X demande environ 14,5 Go. Confirmez avec `--memoire-video-quand-meme` et attendez-vous à moins d'images par seconde. |
| « Jouer » est bloqué après l'ajout ou la mise à jour de composants | Un fichier modifié bloque le démarrage jusqu'à ce que vous enregistriez de nouveau le paquet : `jlvi-launcher.exe enregistrer-paquet --profil <profil>`. |
| Le lanceur refuse de démarrer le titre | Ouvrez le lanceur normalement, pas en administrateur. L'essai à blanc (`essai`) donne chaque vérification et sa raison. |
| Quel processus choisir dans un overlay ou un outil de mesure des images | Le jeu tourne dans **`jlvi.exe`**. `jlvi-launcher.exe` et `jlvi-lanceur.exe` sont le lanceur, pas le jeu. |

</details>

<details>
<summary><b>Questions fréquentes</b></summary>

**JLVI contient-il le titre ?** Non. Ce dépôt et ses versions ne contiennent aucun fichier, code, ressource, sauvegarde ou cache du jeu, ni aucun binaire de SDK. Il vous faut votre propre copie. Rien n'est jamais écrit dans son dossier.

**Avec quelles cartes graphiques fonctionne-t-il ?** NVIDIA GeForce RTX 20, 30, 40 et 50, AMD Radeon RX 6000 et plus récentes, Intel Arc et puces intégrées Intel, pourvu que la carte et son pilote aient les fonctions de [Compatibilité](#compatibilité). Si la vôtre ne marche pas, dites-le-nous sur Discord pour que ce soit corrigé.

**Fonctionne-t-il sous Linux ?** Oui, par Proton (umu-launcher) ou Wine, avec l'archive `linux-x86_64` de chaque version. Le lanceur Linux natif est expérimental. Consultez `LINUX.md` dans l’archive.

**Que deviennent mes sauvegardes ?** Chaque profil joue sur une copie vérifiée de vos sauvegardes. Le dossier que vous indiquez au lanceur est seulement lu.

**JLVI va-t-il sur Internet ?** La couche jamais. Le lanceur lit seulement les versions de ce dépôt sur GitHub pour vous signaler une nouvelle version ; il n'envoie rien sur vous ni sur votre PC, et ne télécharge rien sans votre confirmation.

**Les mods sont-ils pris en charge ?** Oui, depuis la page Mods du lanceur : vous placez vous-même chaque mod dans son sous-dossier, et vous allumez ses fichiers un par un. Un mod est du code tiers : n'utilisez que des fichiers dont vous connaissez l'origine, et jamais en ligne.

**Pourquoi la limite à 60 images par seconde ?** 60 est la plus haute limite que propose la couche ; les valeurs acceptées sont 20, 30, 40 et 60.

**Où sont les journaux ?** Sous `%LOCALAPPDATA%\JLVI\journaux` sous Windows : un journal par session, `jlvi.log` pour les actions du lanceur, `parties.csv` pour les sessions mesurées, et `partage\` pour les copies nettoyées.

</details>

---

## Ce que JLVI ajoute

Chaque point dit d'où il vient. **JLVI** désigne un travail écrit pour ce projet. **Reprise** désigne du code tiré d'un commit ou d'une pull request d'un autre projet et adapté ; son auteur est crédité et le commit est cité dans le journal des modifications. Les changements de stratégie ont leur propre interrupteur d'environnement `LARP_*`, pour être mesurés seuls ou coupés.

<details>
<summary><b>1. Correctif de la perte de la carte en ray tracing</b> (JLVI)</summary>

JLVI 0.5 perdait la carte graphique (`DXGI_ERROR_DEVICE_REMOVED`) environ un démarrage sur deux. Les traces DRED et nos propres diagnostics de ray tracing ont montré le déclencheur : des tuiles d'un tampon de ray tracing étaient retirées alors que ce tampon servait encore. `LARP_RT_DEFER_UNMAP` vaut maintenant `never` par défaut ; `0` remet l'ancien comportement et `1` diffère le retrait.

- Code : `crates/larp-gpu/src/sparse.rs` (`DEFER_DEFAULT`), diagnostics dans `crates/larp-gpu/src/rtdiag.rs` (`LARP_RT_DIAG`, avec `LARP_D3D12_DRED`).
- Tests : `the_deferred_unmapping_follows_the_variable_else_the_default` et les cinq tests `rtdiag`.
- Résultat : 10 démarrages propres sur 10 pour 0.5.2, 0.5.3, 0.6.0, 0.6.1 et 0.6.3.

</details>

<details>
<summary><b>2. Reprises de vodka-rdna v1.4.1-pre.1 et pre.2</b> (nouveau en 0.6.3)</summary>

De VGLALALA/vodka-rdna (GPL-3.0-or-later), commits `9cd83d0` et `20b03d5`, par VGLALALA (@ddxsuperman). Aucune ne change la traduction des shaders ni la clé de leur cache, sur aucune carte.

- **Extras XeSS** (`LARP_XESS_EXTRAS`) : le masque réactif du titre comme masque de réponse de XeSS, le préréglage Ultra Quality Plus et la netteté de la couche après XeSS. Sans valeur, allumés avec une carte Intel et coupés sur toute autre.
- **Mode diagnostic** (`LARP_DIAGNOSTIC`, coupé) : un journal détaillé, un rapport de plantage qui nomme le fil et les modules chargés hors de System32, et un minidump dans `LARP_CRASH_DUMP_DIR`.
- **Script hooks** (`LARP_SCRIPT_HOOKS`) : une liste, séparée par des `;`, de chemins absolus de fichiers `.dll` ou `.asi` ; seuls ces fichiers se chargent, et rien ne se charge si la liste est vide.
- **FSR** (`LARP_FSR_VERSION`) et, sur les cartes AMD seulement, les ressources de la mise à l'échelle résolues avant les transitions du titre ; `LARP_KEEP_SRV_LAYOUT=1` pour des essais sur AMD.
- **Chiffres de mémoire de la carte sur les longues sessions** dans le résumé mémoire de chaque 30 secondes.

</details>

<details>
<summary><b>3. Fabricants de cartes : ce que fait la couche pour chacun</b></summary>

- **Choix de la carte** (repris de vodka) : l'ordre « hautes performances » donné par Windows, adaptateurs logiciels écartés, une carte dédiée préférée, et une puce intégrée gardée seulement si aucune carte dédiée ne passe les vérifications. Chaque carte doit avoir Direct3D 12 au niveau 12_0, le Shader Model 6.6 et les barrières améliorées. Code : `crates/larp-gpu/src/host.rs` (`select_device`, `checked_device`, `prefer_discrete`).
- **NVIDIA :** DLSS, Reflex et Streamline, le profil du pilote NVIDIA, et des formes en vagues de 32 voies des programmes de calcul en 64 voies de la console.
- **AMD :** les contournements de vodka-rdna, par génération (RDNA 2, RDNA 4 et RX 9000), `LARP_HEAP_DIRECT` allumé par défaut, et des correctifs FSR.
- **Intel :** `LARP_NO_LIVE_QUADS=1` par défaut (reprise de larp-amd 4.7.3, iceboerg00), qui évite un plantage connu du compilateur de shaders d'Intel, et les extras XeSS du point 2.
- **Puces intégrées :** la couche lit le budget de mémoire vidéo que le système lui donne, qui pour une puce intégrée vient de la mémoire partagée du PC, et dimensionne ses tas comme pour une petite carte.
- **Wine et Proton** (repris de vodka) : la couche détecte Wine d'elle-même et y adapte ses copies de mémoire, ses caches et ses structures de ray tracing.

</details>

<details>
<summary><b>4. Correctifs de stabilité de MiniXS v2.2.0-rc.5</b> (quatre reprises, depuis la 0.6.0)</summary>

MiniXS v2.2.0-rc.5, d'Androtim (commit `9b0b839`), réunissait quatre correctifs de stabilité. JLVI reprend chacun sur son propre code et crédite son auteur :

- **Constructions de ray tracing gardées dans leur plage** (reprise de larpcity #6369 de DixonEurAnoos, via MiniXS). Code : `crates/larp-gpu/src/rt.rs`.
- **Vues sûres** (reprise de larpcity #6324 de ZerefDragnee1l, via MiniXS). Interrupteur `LARP_SAFE_VIEWS` (allumé). Code : `crates/larp-gpu/src/draw.rs` et `shadow.rs`.
- **Garde des déplacements de morceaux de géométrie** (reprise de MiniXS). Interrupteur `LARP_TILES_MOVE_GUARD` (coupé). Code : `crates/larp-gpu/src/host.rs`.
- **Boutons de souris restés enfoncés** (reprise de MiniXS #671). Code : `crates/larp-hle/src/modules/gameinput/mnk.rs` et `mouselook.rs`.

</details>

<details>
<summary><b>5. Instructions propres aux processeurs AMD traitées avant le démarrage du titre</b> (JLVI, plus deux reprises de larpcity)</summary>

Le processeur de la Xbox Series a `insertq`, `extrq`, `monitorx`, `mwaitx`, `clzero` et `clwb`, absentes des processeurs Intel : chaque usage tombait dans un gestionnaire d'exceptions. JLVI suit le code de l'exécutable depuis sa table de fonctions `.pdata`, ne garde que les sites qu'il peut prouver sûrs, et les réécrit en code natif avant la première instruction du titre. La liste des sites est gardée par empreinte SHA-256 de l'exécutable : les démarrages suivants sautent l'analyse.

- Passe au chargement (JLVI) : `crates/larp-loader/src/console_insn/eager/`, interrupteur `LARP_NATIVE_EAGER`.
- Réécriture sûre d'un code que d'autres fils peuvent exécuter (JLVI) : une écriture en trois temps séparés par `FlushProcessWriteBuffers`, vérifiée par des modèles de référence de chaque instruction dans `console_insn/verif.rs`.
- Reprises : le thunk SSE2 d'`insertq` de larpcity #5559 et #5616 (`LARP_PATCH_INSERTQ`) et la correction sur place de `monitorx`/`mwaitx` de larpcity #4581 (`LARP_PATCH_WAITS`).

</details>

<details>
<summary><b>6. Autres correctifs et interrupteurs</b></summary>

- **Budget de boucles des shaders de calcul** (reprise de la PR #3007 de larpcity, adaptée) : `LARP_SHADER_LOOP_BUDGET` (allumé).
- **Règle de fusion des barrières** (reprise de la PR #1320 de vodka, désormais aussi dans vodka) : `access_covers` dans `crates/larp-gpu/src/barriers.rs`.
- **Fils de fond sur les cœurs E** (mise en œuvre de JLVI, d'après MiniXS #608) : `LARP_CORES_BG`.
- **Quatre réglages allumés par défaut depuis la 0.6.2 :** `LARP_RECORD_PRIORITY`, `LARP_MIPS_UPLOAD_STREAM`, `LARP_RESIDENCY_PRIORITY` et `LARP_TEXTURE_AT_CACHE` ; `0` coupe chacun.
- **Interrupteurs de mesure** (JLVI 0.5.3, coupés) : dix-sept essais côté processeur, chacun écrivant son état dans le journal au démarrage.

</details>

<details>
<summary><b>7. Travail d'autres projets, crédité</b></summary>

| Source | Ce que JLVI a repris | Interrupteurs |
|---|---|---|
| vodka (skuza) v0.7.2 à v0.7.5 | Liaisons directes des shaders, le correctif de la pluie, travail processeur, streaming, ray tracing et son, Frame Warp, Rain Fix | `LARP_RAIN_FIX`, `LARP_FRAME_WARP_MAX_DEG`, `LARP_LPT_DYNAMIC_POP` |
| vodka-rdna (VGLALALA) | La prise en charge des Radeon, les reprises 0.6.3 du point 2, et les fonctions du lanceur 0.4.0 | `LARP_XESS_EXTRAS`, `LARP_DIAGNOSTIC`, `LARP_SCRIPT_HOOKS`, `LARP_FSR_VERSION` |
| larpcity / LarpCity | Plus de vingt correctifs : passe des tas, listes d'enregistrement courtes, comptes des envois, tailles des morceaux de travail, durée de vie d'XAsync | `LARP_SENDPREP_STRICT`, `LARP_UPLOAD_UNRESERVE`, `LARP_SAFECOPY_SMALL` |
| MiniXS (Androtim) | Tas de 32 Mio sur les cartes de 8 Go, Tight Alignment des textures placées, budget de streaming ajusté à la sortie et au ray tracing, champ de vision, dispositions de clavier | `LARP_TIGHT_ALIGNMENT`, `LARP_AUTO_STREAM_FIT`, `LARP_FOV_*` |
| larp-amd (iceboerg00) et ses contributeurs | Un écrivain de journal sur son propre fil, le décodeur fast-bcpack, le réglage par défaut pour Intel et les reprises de la 0.6.1 | `LARP_LOG_ASYNC`, `LARP_FAST_BCPACK`, `LARP_NO_LIVE_QUADS` |
| Frame Pacing Lab (Dimi42FR) | Un correctif de gel et les options de cadence de la génération d'images FSR | `LARP_TINT_EXIT`, `LARP_PACER_SMOOTH` |
| vodka-fw (tomk134), via vodka | La prédiction et la portée de Reflex 2 Frame Warp | `frame_warp` dans `settings.ini` |
| Beer-by-Foxhound, via vodka | Durcissement du plein écran, chiffres de mémoire, écritures des réglages réessayées | aucun |

</details>

<details>
<summary><b>8. Choix de sécurité</b> (JLVI)</summary>

- `jlvi.exe` n'a ni mise à jour automatique, ni télémétrie, ni code réseau ; le titre qu'elle fait tourner n'atteint que la boucle locale.
- Le lanceur n'a pas de télémétrie. Son seul accès au réseau est la recherche des mises à jour parmi les versions de ce dépôt ; il ne télécharge rien sans votre confirmation et vérifie chaque téléchargement par son SHA-256.
- Les lanceurs de vodka et de vodka-rdna (avec leurs téléchargements de composants et leurs mises à jour automatiques) ne font pas partie de JLVI.
- Les mods ne se chargent que si vous les allumez dans le lanceur (`LARP_SCRIPT_HOOKS`) ; le dossier `mods` de la couche ne se charge qu'avec `LARP_MODS=1`.
- `scripts\build-release.ps1` refuse une copie de travail avec des modifications non validées et vérifie que l'exécutable empaqueté porte l'identité de construction du commit ; chaque version donne ses sommes SHA-256.

</details>

---

## Compiler depuis les sources

<details>
<summary><b>Voir comment construire la couche et le lanceur</b></summary>

Il faut Rust par rustup (la couche fixe sa chaîne d'outils dans `rust-toolchain.toml`), les Visual Studio Build Tools avec la charge de travail C++ x64 et le SDK Windows, et un DirectX Shader Compiler (DXC) x64, trouvé par la variable `DXC`, les Windows Kits, le SDK Vulkan ou le `PATH`.

```powershell
# couche, débogage : target\debug\jlvi.exe
cargo build -p larp
# couche, optimisée pour x86-64-v3
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'; cargo build --release -p larp
# paquet de version et SHA256SUMS.txt dans dist\
.\scripts\build-release.ps1
# lanceur (Node.js 22 + pnpm)
Set-Location lanceur
pnpm --dir ui install --frozen-lockfile
if ($LASTEXITCODE) { throw 'pnpm install' }
pnpm --dir ui run build
if ($LASTEXITCODE) { throw 'pnpm build' }
cargo build --workspace --locked
```

Tests : `cargo test --workspace` à la racine pour la couche (la preuve du commit final de la 0.6.3 a passé 2 698 tests), et dans `lanceur/` pour le lanceur, où `outils\tester-tout.ps1` ajoute les tests de recette, de confidentialité et de sécurité.

| Chemin | Contenu |
|---|---|
| `apps/` | L'exécutable de la couche (`jlvi.exe`, paquet Cargo `larp`). |
| `crates/` | Chargeur, HLE des appels système du GDK Xbox Series (`larp-hle`), rendu D3D12 (`larp-gpu`), recompilateur de shaders (`larp-shader`), formats, crochets du jeu. |
| `shaders/` | Shaders HLSL de remplacement. |
| `scripts/` | Scripts de construction, d'empaquetage et des composants. |
| `third-party/` | Code tiers inclus, sous ses propres licences. |
| `lanceur/` | Le lanceur JLVI. |

</details>

---

## Crédits

JLVI repose sur le travail de nombreuses personnes :

- **vodka** de skuza et ses contributeurs, la base directe de la couche ([skuza-oss/vodka](https://github.com/skuza-oss/vodka)), et **vodka-rdna** de VGLALALA ([VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna)), derrière la prise en charge des Radeon par vodka et les fonctions du lanceur 0.4.0.
- **vodka-fw** de tomk134 ([tomk134/vodka-fw](https://github.com/tomk134/vodka-fw)) pour Reflex 2 Frame Warp, et **Beer-by-Foxhound** ([readmet3xt-lab/Beer-by-Foxhound](https://github.com/readmet3xt-lab/Beer-by-Foxhound)) pour le durcissement, tous deux via vodka.
- **larp** et la communauté **LarpCity** ([larpcity/larp](https://github.com/larpcity/larp)), et **larp (build CNF)**.
- **VIctory** de Marvisak et **XCL** d'ivall.
- **MiniXS** d'Androtim ([Androtim/MiniXS](https://github.com/Androtim/MiniXS)) avec les correctifs de PEVsufferer ; **Revive** de Szabolcs05 ; **Boxon** ; **DropItLikeItsHot**.
- **larp-amd** d'iceboerg00 ([iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd)) et les auteurs de ses pull requests.
- **Frame Pacing Lab** de Dimi42FR ([Dimi42FR/frame-pacing-lab](https://github.com/Dimi42FR/frame-pacing-lab)).
- Les scripts Linux suivent ceux de vodka, avec les crédits de LarpCity, XiRIseven, HadesX23, dim-ghub, theolindqvistcode et portastorta.
- **Darner** de TrustNo1, **Community Enhanced larp**, **iPixzl/larp**, **OceanDrive** de SpaYco, **GIMZZY**, **VIctory-xmem** de lobomfz, **jaxe** de MrEikka, **VI-Ultrawide** d'outcome, **Tequila** de recompdev, **larp-weather-fix** de sov87, **fast-bcpack** de SergeAx, **Clancy** de ka1qux, **Whiskey** de nerofrizzy, **larp-more-better**, **larp-frontier** de cuddlyblanket (crédités via vodka), et **FFmpeg** comme référence du décodeur XMA.
- Code inclus : AMD D3D12 Memory Allocator (MIT), Opus 1.5.2 (BSD), libdeflate 1.27 (MIT).

## Licence

JLVI est publié sous **GPL-3.0-or-later** (voir [LICENSE](LICENSE)). Les parties tierces gardent leurs propres licences et avis. Chaque version binaire est accompagnée du code source complet de cette construction exacte.

---

## Communauté et aide

<p>
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Rejoindre-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Rejoindre le Discord"></a>
</p>

Questions, bilans de session et annonces des nouvelles versions : rejoignez le serveur Discord du projet sur [discord.gg/W9fQn59dgT](https://discord.gg/W9fQn59dgT). **Quelque chose ne marche pas sur votre PC, quels que soient sa carte graphique ou son système ? Dites-le-nous là-bas, pour que ce soit corrigé.**

> [!TIP]
> Prenez JLVI seulement sur la page [Releases](https://github.com/Alekesiii/JLVI/releases) de ce dépôt, et vérifiez chaque archive avec `SHA256SUMS.txt` avant de l'ouvrir.

### Signaler un problème

Sur Discord ou dans une [issue GitHub](https://github.com/Alekesiii/JLVI/issues), donnez les versions de la couche et du lanceur, votre système, votre processeur, votre carte graphique et son pilote, et ce qui s'est passé. Sous Windows, le bouton **Préparer un rapport** du lanceur (page Diagnostic) fait un zip de journaux nettoyés, et **Copier une version nettoyée** (page Journal) nettoie un seul journal ; relisez ce que vous joignez. Ne joignez jamais de fichiers du titre, de sauvegardes ni de caches.

---

<p align="center">
  <img src="assets/icon.png" alt="Logo de JLVI" width="64"><br>
  <sub>JLVI est un projet amateur indépendant, publié sous GPL-3.0-or-later. · <a href="#top">Haut de page</a></sub>
</p>
