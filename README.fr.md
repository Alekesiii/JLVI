<p align="center">
  <img src="assets/banner.png" alt="JLVI : couche D3D12 et lanceur libres" width="100%">
</p>

<p align="center">
  <b>Jouez sur un PC Windows à votre propre copie d'un titre Xbox Series.</b><br>
  Une couche D3D12 libre, validée à 10 démarrages sur 10 sur RTX 40, et un lanceur qui protège vos sauvegardes.
</p>

<p align="center">
  <a href="https://github.com/Alekesiii/JLVI/releases/latest"><img src="https://img.shields.io/github/v/release/Alekesiii/JLVI?label=version&color=d23a7a" alt="Dernière version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-5b1a6e" alt="Licence : GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/plateforme-Windows%2010%20%7C%2011%20x64-0078D6" alt="Plateforme : Windows 10 ou 11, 64 bits">
  <img src="https://img.shields.io/badge/validation-10%2F10%20sur%20RTX%2040-2ea44f" alt="Validation : 10 sur 10 sur RTX 40">
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Discord-rejoindre-5865F2?logo=discord&logoColor=white" alt="Discord"></a>
  <a href="https://github.com/Alekesiii/JLVI/releases"><img src="https://img.shields.io/github/downloads/Alekesiii/JLVI/total?label=t%C3%A9l%C3%A9chargements&color=ff7a4f" alt="Téléchargements"></a>
</p>

<p align="center">
  <a href="https://github.com/Alekesiii/JLVI/releases/latest"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger-derni%C3%A8re%20version-d23a7a?style=for-the-badge" alt="Télécharger la dernière version"></a>
  &nbsp;
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Rejoindre-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Rejoindre le Discord"></a>
  &nbsp;
  <a href="QUICKSTART.md"><img src="https://img.shields.io/badge/Lire-guide%20de%20d%C3%A9marrage-5b1a6e?style=for-the-badge" alt="Lire le guide de démarrage"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Français</b></p>

JLVI fait tourner, sur un PC Windows, un titre Xbox Series de la génération actuelle, conçu avec le GDK de Microsoft, à partir d'une copie de ce titre qui vous appartient. Deux programmes partagent ce dépôt :

- **la couche** (`jlvi.exe`), écrite en Rust sous licence GPL-3.0-or-later. Elle charge l'exécutable du titre en mémoire, répond à ses appels système de console (HLE), recompile ses shaders de console en DXIL et dessine chaque image avec Direct3D 12 ;
- **le lanceur** (`lanceur/`), un petit programme Rust et Tauri qui vérifie le PC, le dossier du titre et le paquet de la couche avant chaque démarrage, fait jouer le titre sur une copie de vos sauvegardes et écrit un bilan à la fin de la session. Son seul accès au réseau est la vérification des mises à jour décrite dans [Le lanceur](#le-lanceur).

La couche descend de vodka, de skuza, un membre de la famille larp, et JLVI 0.6.1 contient vodka v0.7.1 en entier. Ce n'est pas une copie renommée : [Ce que JLVI ajoute](#ce-que-jlvi-ajoute) donne, pour chaque partie que nous avons écrite ou reprise, le fichier source, l'interrupteur qui la commande, les tests qui la couvrent et ce que nous avons mesuré. Quand une partie vient d'un autre projet, ce projet est nommé sur la même ligne.

> [!IMPORTANT]
> **This repository contains no game files, code, assets, saves, caches or SDK binaries.**
> Ce dépôt ne contient aucun fichier, code, ressource, sauvegarde ou cache du jeu, ni aucun binaire de SDK. Utilisez votre propre copie du titre, obtenue légalement. JLVI ne la fournit pas, ne la récupère pas et n'écrit jamais dans son dossier.
> JLVI est un projet amateur indépendant, sans lien avec le développeur ou l'éditeur du titre, ni avec les auteurs des projets sur lesquels il s'appuie (crédités plus bas, chacun garde sa licence).

**Sommaire :** [Démarrage rapide](#démarrage-rapide) · [Pourquoi JLVI](#pourquoi-jlvi) · [Nouveau dans la 0.6.1 et le lanceur 0.3.0](#nouveau-dans-la-061-et-le-lanceur-030) · [Le lanceur](#le-lanceur) · [État](#état) · [Comparaison avec les autres builds](#comparaison-avec-les-autres-builds) · [Résultats mesurés](#résultats-mesurés) · [Configuration requise](#configuration-requise) · [Dépannage et FAQ](#dépannage-et-faq) · [Ce que JLVI ajoute](#ce-que-jlvi-ajoute) · [Compiler depuis les sources](#compiler-depuis-les-sources) · [Tests](#tests) · [Crédits](#crédits) · [Licence](#licence) · [Communauté et aide](#communauté-et-aide) · [Signaler un problème](#signaler-un-problème)

---

## Démarrage rapide

> [!TIP]
> Toutes les commandes, le protocole du PortWatch Lab et l'emplacement des journaux : [QUICKSTART.md](QUICKSTART.md) (en anglais).

1. **Télécharger et vérifier.** Sur la page [Releases](https://github.com/Alekesiii/JLVI/releases), prenez l'archive `JLVI-<version>-windows-x64.zip` et le fichier `SHA256SUMS.txt` de la même version, puis comparez-les dans PowerShell. Écartez tout fichier dont l'empreinte diffère.

   ```powershell
   Get-FileHash -Algorithm SHA256 .\JLVI-<version>-windows-x64.zip
   ```

2. **Décompresser dans un dossier à vous**, par exemple `C:\JLVI\` : pas dans le dossier du titre, pas sous `Program Files`, pas sur un lecteur réseau. La couche `jlvi.exe` est à la racine de l'archive et le lanceur dans `launcher\`.
3. **Ajouter les prérequis.** Installez le Microsoft Visual C++ 2015-2022 Redistributable (x64), puis récupérez les bibliothèques tierces. Le script prend chacune chez son éditeur et vérifie l'empreinte SHA-256 qu'il contient.

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\get-runtimes.ps1 -Components D3D12,DLSS,Streamline,FSR,SDL3
   ```

4. **Ouvrir le lanceur** (`launcher\jlvi-lanceur.exe`). Il examine le PC en lecture seule, propose des réglages et demande le dossier du titre et celui de la couche. Vos sauvegardes sont copiées et vérifiées, et le titre joue sur cette copie. Vous venez d'un autre lanceur ? Son assistant d'import reprend vos sauvegardes.
5. **Jouer une première fois pour remplir le cache de shaders.** Le premier démarrage demande **30 à 50 minutes** de saccades et un processeur très occupé, le temps que le cache se construise sur votre PC ; le lanceur note quand le paquet est chaud. Les démarrages suivants réutilisent le cache.

---

## Pourquoi JLVI

<table>
<tr>
<td width="33%" valign="top">
<b>Stable sur RTX 40</b><br><br>
Les tuiles de lancer de rayons ne sont plus retirées tant que leur tampon vit. 0.5.2, 0.5.3, 0.6.0 et 0.6.1 ont chacune fait <b>10 démarrages propres sur 10</b> sur une RTX 4060 Laptop, chaque série avec une session de 30 minutes. Une version de JLVI ne sort qu'après une telle série.
</td>
<td width="33%" valign="top">
<b>Natif sur processeur Intel</b><br><br>
Les instructions réservées au processeur AMD de la console (<code>insertq</code>, <code>extrq</code>, <code>monitorx</code>, <code>mwaitx</code>, <code>clzero</code>, <code>clwb</code>) sont réécrites en code natif au chargement, avant la première instruction du titre : <b>33 emplacements</b> sur l'exécutable actuel.
</td>
<td width="33%" valign="top">
<b>Un lanceur qui vérifie d'abord</b><br><br>
<b>Douze gardes</b> avant chaque démarrage : jamais administrateur, une seule session à la fois, fichiers du paquet inchangés depuis leur enregistrement, shaders chauds, assez de place libre. Le titre joue toujours sur une <b>copie vérifiée de vos sauvegardes</b>.
</td>
</tr>
<tr>
<td width="33%" valign="top">
<b>Le PortWatch Lab en un clic</b><br><br>
Un <b>préréglage du protocole du Lab</b> écrit d'un seul coup avec vérification, une <b>vérification du PC avant de tester</b> en lecture seule, et un <b>rapport du Lab</b> tiré du journal de la session, prêt à copier dans le formulaire. Rien n'est envoyé.
</td>
<td width="33%" valign="top">
<b>Vos sauvegardes vous suivent</b><br><br>
Nouveau dans le lanceur 0.3.0 : un <b>assistant d'import</b> copie dans un profil de JLVI les sauvegardes d'un autre lanceur (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory et d'autres). Vos sauvegardes d'origine sont <b>seulement lues</b>.
</td>
<td width="33%" valign="top">
<b>Mises à jour vérifiées</b><br><br>
Nouveau dans le lanceur 0.3.0 : il consulte les <b>versions de ce dépôt</b> sur GitHub, au lancement (un réglage que vous pouvez couper) et quand vous cliquez. Une nouvelle version n'est téléchargée qu'à votre demande, <b>vérifiée par son SHA-256</b>, puis installée dans un nouveau dossier à côté de l'actuel.
</td>
</tr>
</table>

Chaque correction et chaque interrupteur de JLVI est crédité à son auteur et a son propre interrupteur `LARP_*`, pour être mesuré seul ou coupé.

---

## Nouveau dans la 0.6.1 et le lanceur 0.3.0

**La couche, 0.6.1**

- **vodka v0.7.1.** La couche repose maintenant sur vodka v0.7.1 au lieu de v0.7.0 : corrections des particules et des textures, lectures de sauvegardes plus sûres, corrections du son, des reflets de l'eau et des commandes, et d'autres travaux de stabilité. Toutes les corrections et tous les interrupteurs de JLVI 0.6.0 sont gardés (26 sur 26, voir [Preuve face à vodka v0.7.1](#preuve-face-à-vodka-v071)). La traduction change : le cache de shaders est refait une fois au premier démarrage après la mise à jour.
- **Portages de larp-amd 4.7 à 4.7.3.** Un réglage par défaut pour les cartes Intel, deux nouveaux interrupteurs coupés sauf demande (`LARP_RT_KEEP_UPDATE_FLAGS`, `LARP_PROMPT_MOTION`) et une nouvelle valeur `highest` pour `LARP_THIN_PRIORITY`. Les cartes NVIDIA et AMD gardent leurs caches de shaders et de pipelines pour ces portages. Voir le [point 3](#ce-que-jlvi-ajoute).
- **Cartes Intel Arc : expérimental, non testé.** JLVI 0.6.1 reprend le réglage par défaut de larp-amd pour Intel, mais nous testons seulement sur NVIDIA et n'avons pas de carte Intel. Les retours des possesseurs d'Intel Arc sont les bienvenus, sur [Discord](https://discord.gg/W9fQn59dgT) ou dans un ticket.

**Le lanceur, 0.3.0**

- **Mises à jour depuis GitHub.** Tout se trouve dans la section **Mises à jour** de la page **Paramètres**. À l'ouverture de la fenêtre, le lanceur demande à GitHub la dernière version de ce dépôt ; coupez **Rechercher des mises à jour au démarrage** et il ne le demande plus que lorsque vous cliquez sur **Rechercher des mises à jour**. Une version plus récente fait paraître la pastille **Mise à jour disponible** dans la barre latérale. **Télécharger et vérifier** récupère le zip de la version et son `SHA256SUMS.txt` dans `%LOCALAPPDATA%\JLVI\mises-a-jour\<version>\` : le zip doit correspondre à sa ligne de `SHA256SUMS.txt` et, quand GitHub la donne, à l'empreinte que GitHub calcule lui-même, sinon il est supprimé. Le bouton d'installation le décompresse, après une confirmation, dans un nouveau dossier `JLVI-<version>` à côté de l'actuel, jamais par-dessus un dossier existant : l'ancienne version, vos profils, vos copies de sauvegardes et vos caches restent tels quels. **Mettre à jour le profil…** fait ensuite pointer un profil vers le nouveau paquet, et **Ouvrir le nouveau lanceur…** démarre le nouveau lanceur depuis son nouveau dossier, chacun après une confirmation. Rien de ce qui est téléchargé n'est lancé sans votre demande.
- **Assistant d'import des sauvegardes.** Vous venez d'un autre lanceur ? **Importer mes sauvegardes d'un autre lanceur…** (page **Profils**, et proposé après la première configuration quand de telles sauvegardes sont trouvées) liste les sauvegardes laissées sur ce PC par vodka, vodka-rdna, LarpCity, larp, MiniXS, larp-amd, VIctory, Darner et d'autres lanceurs, ou prend un dossier que vous choisissez, puis les copie en trois étapes dans un profil qui n'a pas encore de copie des sauvegardes, ou dans un nouveau profil, et vérifie chaque fichier. Vos sauvegardes d'origine sont seulement lues, jamais modifiées, et une copie existante n'est jamais écrasée.

La liste complète, avec chaque auteur crédité, est dans `CHANGELOG.md`.

---

## Le lanceur

Écrit pour JLVI dans un espace de travail Rust (`jlvi-core`, `jlvi-cli`, `jlvi-ui`), avec une fenêtre (`jlvi-lanceur.exe`) et une ligne de commande (`jlvi-launcher.exe`). Il garde plusieurs profils et refuse de démarrer plutôt que de risquer vos sauvegardes ou un paquet abîmé.

| Fonction | Ce qu'elle fait |
|---|---|
| **Douze gardes avant le démarrage** | Pas administrateur, aucune autre session en cours, une copie des sauvegardes plutôt que les vraies, exécutables et DLL du paquet inchangés depuis leur enregistrement, shaders chauds pour le pilote actuel, assez de place libre, et d'autres. |
| **Une copie des sauvegardes par profil** | Le titre joue sur une copie vérifiée sous `%LOCALAPPDATA%\JLVI`, jamais sur l'original, que JLVI ne fait que lire. |
| **Assistant d'import des sauvegardes** · *nouveau dans la 0.3.0* | **Importer mes sauvegardes d'un autre lanceur…** trouve les sauvegardes de vodka, LarpCity, larp, MiniXS, larp-amd, VIctory et d'autres, ou prend un dossier que vous choisissez, et les copie dans un profil avec la même copie vérifiée. Les originaux sont seulement lus. |
| **Mises à jour depuis GitHub** · *nouveau dans la 0.3.0* | **Paramètres > Mises à jour** : consulte les versions de ce dépôt au lancement (**Rechercher des mises à jour au démarrage**, allumé par défaut) ou sur **Rechercher des mises à jour** ; ne télécharge que sur votre clic ; vérifie le SHA-256 d'après `SHA256SUMS.txt` ; installe dans un nouveau dossier à côté de l'actuel. |
| **Examen du PC** | Examen en lecture seule du processeur et d'AVX2, de la carte graphique et du pilote, de la mémoire, des écrans et de la place libre, puis réglages proposés avec leurs raisons. |
| **Suivi de la chauffe et bilans de session** | Note quand le cache de shaders est chaud et donne le bilan de chaque session en images réelles par seconde. |
| **Préréglage du protocole du PortWatch Lab** | Écrit d'un seul coup, avec vérification, la sortie 4K rendue en 1440p (DLSS, FSR ou XeSS Qualité), la génération d'images coupée, la limite à 60 images/s, le lancer de rayons actif et la qualité Series X, puis dit si le profil est conforme. |
| **Rapport du Lab** | Tiré du journal de la session, prêt à copier dans le formulaire du Lab. Rien n'est envoyé. |
| **Vérification avant de tester** | Contrôle en lecture seule du runtime Visual C++, du runtime D3D12 Agility, du mode d'affichage 4K, de la place libre et d'AVX2. |
| **Copie assainie du journal** | Retire d'un journal de session le dossier de votre profil Windows, votre nom d'utilisateur et le nom du PC avant de le partager. |
| **Rejoindre notre Discord** | Un bouton dans la fenêtre, à côté du logo de JLVI. |

> [!NOTE]
> **Ce qui passe par le réseau.** La couche `jlvi.exe` n'a ni mise à jour automatique, ni télémétrie, ni code réseau ; le titre qui tourne dessus n'atteint que la boucle locale. Le lanceur n'a pas de télémétrie non plus. Depuis la 0.3.0, son seul accès au réseau est la vérification des mises à jour : il lit les versions de ce dépôt sur GitHub et n'envoie rien sur vous ni sur votre PC. La recherche au lancement se coupe dans **Paramètres > Mises à jour**. Chaque téléchargement est vérifié par son SHA-256 avant usage, et rien n'est installé sans votre accord. La ligne de commande `jlvi-launcher.exe` n'a toujours aucun code réseau. Jusqu'au lanceur 0.2.0, le lanceur n'avait aucun accès au réseau.

Quelques idées viennent de MiniXS-Launcher (mode portable), du lanceur de vodka (diagnostic de sortie, aperçu de la taille de rendu), de larpcity #1879 (mode sans échec) et de larp-amd #1029 (garde des archives), crédités dans le README du lanceur. Mode d'emploi : [QUICKSTART.md](QUICKSTART.md) (en anglais) et `lanceur/docs/fr/testeurs-lab.md`.

---

## État

Couche **0.6.1** (vodka v0.7.1 fusionnée dans JLVI 0.6.0, plus des portages de larp-amd 4.7 à 4.7.3) · lanceur **0.3.0** · version publique précédente : v0.6.0.

| Domaine | État | Remarques |
|---|---|---|
| Recompilateur de shaders de console (vers DXIL, shaders HLSL de remplacement) | Fonctionne | Traductions gardées sur le disque. vodka v0.7.1 change la traduction : le cache est refait une fois au premier démarrage après la mise à jour. Les programmes de calcul qui bouclent partagent un budget de boucles par invocation. Les shaders de remplacement sont dans `shaders/replace/` et compilés avec DXC pendant la construction. |
| Rendu D3D12 (pipelines, signatures racines, tas de descripteurs, barrières améliorées, ressources en tuiles) | Fonctionne | Manifeste de pipelines « chaud » au démarrage ; règle `access_covers` corrigée pour les barrières fusionnées. |
| Lancer de rayons DXR | Fonctionne, actif | Les tuiles de lancer de rayons ne sont plus retirées tant que leur tampon vit : c'est la correction des pertes de la carte de JLVI 0.5.2, gardée dans la 0.6.1. |
| Instructions AMD seules sur processeur Intel | Fonctionne | Réécrites en code natif au chargement, avant la première instruction du titre. |
| Processeurs hybrides (cœurs P et E) | Actif | Le travail de fond va sur les cœurs E ; les fils du titre gardent les cœurs P. |
| Mise à l'échelle et génération d'images (DLSS, FSR, XeSS, Reflex) | Hérité de vodka | Les bibliothèques des fabricants ne sont pas dans ce dépôt ; `scripts\get-runtimes.ps1`, facultatif, les récupère chez leurs éditeurs avec des empreintes SHA-256 fixées. |
| Cartes Radeon (RDNA 2 et suivantes) | Expérimental | Code de vodka-rdna, de VGLALALA, arrivé par vodka v0.7.0 et v0.7.1 et par les portages de vodka-rdna et de larp-amd propres à JLVI (voir `CHANGELOG.md`). Non testé par JLVI : nous testons seulement sur NVIDIA. |
| Cartes Intel Arc | Expérimental, non testé | Nouveau dans la 0.6.1 : le réglage par défaut de larp-amd pour les cartes Intel est repris (`LARP_NO_LIVE_QUADS=1` sur une carte Intel, ce qui évite un plantage connu du compilateur de shaders d'Intel). Nous n'avons pas de carte Intel et personne n'a encore fait tourner JLVI sur Intel Arc. Les retours sont les bienvenus. |
| Lanceur | 0.3.0, utilisable | Tout ce que faisait la 0.2.0 (profils, douze gardes avant chaque démarrage, une copie des sauvegardes par profil, suivi de la chauffe, bilans de session, examen du PC en lecture seule, préréglage du protocole du PortWatch Lab, rapport du Lab et vérification avant de tester), plus les mises à jour depuis GitHub et l'assistant d'import des sauvegardes. |
| Validation de stabilité de 0.6.1 | Réussie, 10 sur 10 | 10 démarrages propres d'affilée sur une RTX 4060 Laptop, neuf sessions de 6 minutes et une de 30 minutes dans le monde, après une chauffe partie d'un cache de shaders vide : aucune perte de la carte graphique, ni au démarrage ni en jeu ; les 58 interrupteurs lus dans le journal étaient dans l'état attendu ; mémoire vidéo au plus 6 787 Mio. Une version de JLVI ne sort qu'après une telle série ; 0.5.2, 0.5.3 et 0.6.0 ont aussi passé chacune 10 sur 10. |
| Vitesse de 0.6.1 | 32,7 images réelles/s dans le monde, 29,4 en cinématique | Moyenne des 10 passages de la validation sur notre banc (limite à 60, réglages d'image allégés du banc). Dans le monde, de 28,7 à 34,8 : les trois premiers passages, juste après la reconstruction du cache de shaders pour le nouveau traducteur, de 28,7 à 30,4, les sept suivants de 32,7 à 34,8. Ce n'est pas une série A/B : ces chiffres ne classent pas 0.6.1 face à 0.6.0 ni face à un autre build. Voir [Résultats mesurés](#résultats-mesurés). |

---

## Comparaison avec les autres builds

JLVI 0.6.1 à côté des cinq builds en tête du classement du PortWatch Lab. Chaque case repose sur le code, la documentation ou les notes de version du projet, sur les données publiques de PortWatch, ou sur notre propre mesure ; « non documenté » veut dire que nous n'avons rien trouvé, ni dans un sens ni dans l'autre. Les corrections sont les bienvenues dans un ticket.

| | **JLVI 0.6.1** | vodka v0.7.1 | larp-amd 4.7.3 | LarpCity v1.3.1 | vodka-rdna v1.4.0 | MiniXS v2.2.1 |
|---|---|---|---|---|---|---|
| Dérivé de | vodka v0.7.1 | larp (build CNF) | LarpCity | VIctory, par le larp de CNF | vodka 0.6.1 | LarpCity |
| Licence | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later |
| NVIDIA | **Oui (testé)** | Oui (testé) | Oui | Oui | Non visé | Oui |
| AMD Radeon | Expérimental | Expérimental | Oui (cible principale) | Oui (build à part) | Oui (RX 7900 XTX testée) | Oui |
| Intel Arc | Expérimental (non testé) | Non vérifié | Oui | Série B seulement | non documenté | Cité par son lanceur |
| Rang · score PortWatch Lab¹ | Non classé (proposé) | 1 · 93,3 | 2 · 91,2 | 3 · 90,5 | 4 · 89,8 | 5 · 88,5 |
| Images/s PortWatch Lab, RT activé² | Aucun rapport pour l'instant | 26,8 | 24,6 | 23,5 | 27,5 | 24,7 |
| Images/s moyennes sur notre PC, protocole du Lab³ | 11,2 | non mesuré | non mesuré | non mesuré | non mesuré | non mesuré |
| Correction des pertes du GPU en lancer de rayons, validée sur RTX 40 | **Oui (10 démarrages sur 10)**⁴ | non documenté⁵ | non documenté⁵ | non documenté⁵ | non documenté⁵ | Correction de JLVI depuis v2.2.0, validation non documentée¹⁰ |
| Instructions réservées aux processeurs AMD réécrites au chargement (processeurs Intel) | **Oui (33 emplacements)** | Partiel⁶ | Partiel⁶ | Non⁷ | Partiel⁶ | Non⁷ |
| Lanceur | Oui | Oui | Oui⁸ | Scripts⁸ | Oui | Oui (MiniXS-Launcher) |
| Accès réseau du lanceur | Mises à jour seulement, depuis les versions GitHub de ce dépôt¹¹ | Oui | Oui | non documenté⁸ | Oui | Oui |
| Mise à jour du lanceur par lui-même | Vérifie au lancement (réglage qui se coupe) ; télécharge et installe sur votre clic¹¹ | Oui⁹ | Sur demande | Manuelle | Oui⁹ | Oui⁹ |
| Copie des sauvegardes par profil | **Oui** | Non | non documenté⁸ | Non | Non | Non |
| Vérifications avant le lancement | **Oui (12)** | Oui | Avertissements | Oui | Oui | Oui |
| Préréglage du protocole du Lab en un clic | Oui | Non | non documenté⁸ | non documenté⁸ | Non | Oui |
| Rapport à copier pour le Lab | Oui | Non | non documenté⁸ | non documenté⁸ | Non | Oui |
| Dernière version | 0.6.1 (celle-ci) | 14/12/2026 | 13/12/2026 | 11/12/2026 | 13/12/2026 | 14/12/2026 |

<details>
<summary><b>Notes et méthode</b> (notes 1 à 11, sources)</summary>

1. Relevé dans les données publiques de PortWatch telles qu'écrites le 14/12/2026 à 12:22 UTC, et classé selon la règle du site : builds en test, chacun dans son meilleur mode de lancer de rayons parmi ceux qui ont au moins 25 testeurs et toutes leurs parties mesurées. Ce mode est RT coupé pour vodka, larp-amd, LarpCity et MiniXS, RT activé pour vodka-rdna. JLVI est proposé au Lab mais n'a encore aucun testeur : il n'a donc ni rang ni chiffre du Lab.
2. Images/s du Lab avec le lancer de rayons activé, tirées des rapports des testeurs et ramenées par le Lab à son PC de référence (classe RTX 4070 / Ryzen 7 7700X, 1440p mis à l'échelle en 4K, sans génération d'images).
3. Notre propre mesure, une session par build, sur un seul PC : Intel Core i5-12450H, GeForce RTX 4060 Laptop (8 Go), 48 Go de RAM. Protocole du Lab : sortie 3840x2160, rendu 2560x1440 en DLSS Qualité, lancer de rayons activé, sans génération d'images, qualité Series X, limite à 60 images/s, environ 5 minutes dans le monde ; le chiffre est la moyenne de toutes les lignes « dans le monde » du journal de la session. JLVI 0.6.1 : 11,2 images/s (de 8,2 à 19,6), au plus 7,59 Go de mémoire vidéo et 12,7 Go de RAM, aucun plantage. JLVI 0.6.0, mesurée de la même façon : 11,1 images/s (de 6,3 à 14,5) ; une session chacune, ce qui ne classe pas les deux versions. Sur le même PC, au même protocole et avec le même script, nous avons mesuré trois builds hors de ce top 5 : kestrel-next 0.20.0, 8,8 images/s ; thanos-larp 5.6.1, 8,4 ; clancy-larp 1.8.3, 8,1. Les chiffres du Lab (ligne du dessus) sont ramenés à son PC de référence : les deux lignes ne se comparent pas.
4. Depuis 0.5.2, JLVI ne retire plus les tuiles d'un tampon de lancer de rayons tant que ce tampon existe (`LARP_RT_DEFER_UNMAP`, `never` par défaut). 0.5.2, 0.5.3, 0.6.0 et 0.6.1 ont chacune fait 10 démarrages de suite sans perte du GPU sur une RTX 4060 Laptop, chaque série avec une partie de 30 minutes.
5. Ces builds documentent d'autres parades contre les pertes du GPU : un profil du pilote NVIDIA qui agrandit le tas de shaders (lancé par l'utilisateur ou appliqué par le programme, avec les droits d'administrateur) et, pour plusieurs d'entre eux, des corrections du lancer de rayons dans le code. Nous n'avons trouvé aucune correction qu'ils présentent comme validée sur RTX 40 avec le lancer de rayons activé.
6. Les boucles de mise à zéro par `clzero` sont réécrites au chargement de l'exécutable ; les autres instructions sont traitées quand elles provoquent une exception (émulées, ou corrigées sur place à la première exception).
7. Traitées quand elles provoquent une exception : émulées par un gestionnaire d'exceptions, certains emplacements étant corrigés sur place à la première exception. La branche principale de LarpCity en corrige davantage de cette façon depuis v1.3.1.
8. LarpCity lance le titre par des scripts fournis dans son paquet de version, et le lanceur de larp-amd est fourni dans son paquet de version. Nous n'avons pas trouvé leur source dans les dépôts des projets : pour ces cases, nous n'avons lu que la documentation et les notes de version. Les deux couches elles-mêmes (`larp.exe`) n'ont aucune bibliothèque réseau.
9. Cherche seul une nouvelle version ; l'appliquer demande un clic. MiniXS-Launcher peut aussi l'appliquer sans demander, une option coupée par défaut.
10. Depuis v2.2.0, MiniXS met `LARP_RT_DEFER_UNMAP=never` par défaut ; son code et ses notes de version disent que c'est adapté de JLVI. Ses notes le rangent parmi ses corrections de stabilité du lancer de rayons sur RTX 40/50 ; nous n'avons trouvé aucune série de démarrages documentée pour lui.
11. Depuis le lanceur 0.3.0, la fenêtre demande à l'API des versions de GitHub la dernière version de ce dépôt quand elle s'ouvre (réglage **Rechercher des mises à jour au démarrage**, allumé par défaut, dans **Paramètres > Mises à jour**) et quand vous cliquez sur **Rechercher des mises à jour** ; elle n'envoie rien sur vous ni sur votre PC. Ce n'est qu'après votre clic qu'elle télécharge le zip et le `SHA256SUMS.txt` de cette version ; le zip doit correspondre à sa ligne de `SHA256SUMS.txt` et, quand GitHub la donne, à l'empreinte que GitHub calcule. Après une confirmation, il est décompressé dans un nouveau dossier à côté de l'actuel ; l'ancienne version reste telle quelle, et le nouveau lanceur s'ouvre depuis son nouveau dossier, lui aussi après une confirmation. L'empreinte prouve que le zip est intact et que c'est celui que la version annonce ; elle ne prouve pas qui l'a publié, et les programmes ne sont pas encore signés. Jusqu'au lanceur 0.2.0, le lanceur n'avait aucun accès au réseau. La ligne de commande `jlvi-launcher.exe` n'en a aucun dans la 0.3.0, et la couche `jlvi.exe` n'en a dans aucune version.

Méthode : chiffres de PortWatch tirés du fichier public `data/community.json` du site (écrit à 12:22 UTC et lu à 12:37 UTC le 14/12/2026) ; toutes les autres cases tirées de la dernière version de chaque projet sur GitHub (code, README, notes de version) et du code de JLVI, lus le 13/12/2026, les dernières versions étant vérifiées de nouveau le 14/12/2026 à 12:37 UTC et les cases des deux nouvelles (vodka v0.7.1, MiniXS v2.2.1) relues. Dépôts : skuza-oss/vodka, iceboerg00/larp-amd, larpcity/larp, VGLALALA/vodka-rdna, Androtim/MiniXS et Androtim/MiniXS-Launcher.

</details>

### Preuve face à vodka v0.7.1

N'importe qui peut vérifier ces chiffres avec une copie de vodka v0.7.1 à côté de cet arbre source.

| Vérification | vodka v0.7.1 | JLVI 0.6.1 |
|---|---|---|
| Signatures de nos 26 corrections et interrupteurs (textes exacts dans `crates/`, `apps/`) | 2 sur 26¹ | **26 sur 26** |
| Noms `LARP_*` distincts dans `crates/` et `apps/` | 358 | **484** (126 de plus) |
| Fonctions `#[test]` dans `crates/` et `apps/` | 1 863 | **2 388** |
| Fichiers ajoutés sous `crates/`, `apps/` et `scripts/` | — | 45 |
| Lignes modifiées dans `crates/`, `apps/`, `shaders/`, `scripts/` | — | 180 fichiers, +44 364 / −2 034 |

1. Les deux trouvées dans vodka v0.7.1 sont la règle `access_covers` du point 6, que vodka a maintenant aussi, et le nom `LARP_RECORD_PRIORITY`, que vodka v0.7.1 emploie avec un autre sens (JLVI garde le sien).

La série complète de tests (`cargo test`) sur le commit final de 0.6.1 : 2 282 tests réussis, 0 échec.

---

## Résultats mesurés

> [!NOTE]
> Nos propres chiffres, sur un seul portable, non vérifiés par un tiers. Votre processeur, votre carte, votre pilote, vos réglages et l'état du cache de shaders les changeront.

<details>
<summary><b>Voir les résultats mesurés</b> (série A/B, banc de la 0.6.1, protocole du PortWatch Lab)</summary>

- Machine : Intel Core i5-12450H, NVIDIA GeForce RTX 4060 Laptop (8 Go), 48 Go de RAM.
- Méthode : limite à 60 images/s, même scène, 4 passages par version, versions alternées. Seules les images rendues par le titre comptent (images « réelles ») ; les images générées sont laissées de côté.

| Version | Dans le monde (images réelles/s) | Cinématique (images réelles/s) |
|---|---|---|
| Version de référence basée sur larp | 30,66 | 26,23 |
| JLVI 0.5.2 | **35,33** | **31,97** |

Dans cette série A/B, chaque passage de JLVI 0.5.2 a dépassé chaque passage de la version de référence.

**JLVI 0.6.1 sur le même banc.** Les 10 passages de sa validation, avec la limite à 60 et les réglages d'image allégés du banc, donnent en moyenne **32,7 images réelles/s dans le monde** et **29,4 en cinématique**. Dans le monde, les passages vont de 28,7 à 34,8 : les trois premiers, juste après la reconstruction du cache de shaders pour le traducteur de vodka v0.7.1, de 28,7 à 30,4, et les sept suivants de 32,7 à 34,8. Ce n'est pas une série A/B : aucune version de référence n'a tourné en alternance avec elle, donc ces chiffres ne disent pas si 0.6.1 est plus rapide ou plus lente que 0.6.0, 0.5.2 ou qu'un autre build.

**JLVI 0.6.1 au protocole du PortWatch Lab.** Sur le même PC, au protocole de test du Lab (sortie 3840x2160, rendu 2560x1440 en DLSS Qualité, lancer de rayons activé, sans génération d'images, qualité Series X, limite à 60, environ 5 minutes dans le monde), une session de JLVI 0.6.1 donne en moyenne **11,2 images/s** sur toutes les lignes « dans le monde » de son journal (de 8,2 à 19,6), avec au plus 7,59 Go de mémoire vidéo et 12,7 Go de RAM, sans plantage. Une session de JLVI 0.6.0, mesurée de la même façon, donnait 11,1 images/s (de 6,3 à 14,5) ; une session chacune ne fait pas une série A/B. Trois autres builds, une session chacun sur le même PC avec le même script : kestrel-next 0.20.0, 8,8 images/s ; thanos-larp 5.6.1, 8,4 ; clancy-larp 1.8.3, 8,1. Le protocole demande bien plus au PC que notre banc : sortie 4K, lancer de rayons et qualité Series X, qui veut environ 14,5 Go de mémoire vidéo, sur cette carte de 8 Go.

</details>

---

## Configuration requise

<details>
<summary><b>Voir la configuration requise</b> (Windows 10 ou 11 x64, AVX2, Direct3D 12 avec DXR, 8 Go de mémoire vidéo conseillés)</summary>

| Élément | Ce qu'il faut |
|---|---|
| Windows | Windows 10 ou 11 64 bits, utilisé depuis un compte normal (aucun droit d'administrateur nécessaire ; JLVI refuse de tourner en administrateur). |
| Processeur | Un processeur avec AVX2 : les versions publiées visent `x86-64-v3`. |
| Carte graphique | Une carte et un pilote Direct3D 12 avec Shader Model 6.6, Resource Binding Tier 3 et vagues de 32 voies, plus DXR pour le lancer de rayons. Testé par nous : NVIDIA GeForce RTX série 40 (portable). AMD Radeon : expérimental (code de vodka-rdna, non testé par JLVI). Intel Arc : expérimental (réglage par défaut de larp-amd pour Intel, non testé par JLVI). |
| Mémoire vidéo | 8 Go conseillés. |
| Runtime Visual C++ | Le runtime Microsoft Visual C++ 2015-2022 x64 (« Visual C++ Redistributable », x64) : `jlvi.exe` a besoin de `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` et `MSVCP140.dll`. À prendre sur la page de Microsoft « Latest supported Visual C++ Redistributable downloads ». Sans lui, `jlvi.exe` s'arrête aussitôt sur « VCRUNTIME140_1.dll was not found » ; la vérification avant de tester du lanceur dit s'il est présent. |
| Direct3D 12 Agility SDK | Version 1.620.2 à côté de la couche (`scripts\get-runtimes.ps1` peut la récupérer). |
| Place sur le disque | Environ 20 Go libres sur le disque système : le lanceur y garde le cache de shaders, construit sur votre PC pendant que vous jouez, et la copie de vos sauvegardes, dans `%LOCALAPPDATA%\JLVI`. Il prévient sous 5 Go. |
| WebView2 | Microsoft Edge WebView2 pour la fenêtre du lanceur (déjà présent sur Windows 11 et sur un Windows 10 à jour). |
| Internet | Pour récupérer les bibliothèques tierces et, depuis le lanceur 0.3.0, pour la vérification des mises à jour. La couche elle-même n'a aucun code réseau. |

</details>

---

## Dépannage et FAQ

<details>
<summary><b>Problèmes courants et que faire</b></summary>

| Symptôme | Que faire |
|---|---|
| `jlvi.exe` s'arrête aussitôt : « VCRUNTIME140_1.dll was not found » | Le Microsoft Visual C++ 2015-2022 Redistributable (x64) manque. Prenez-le sur la page de Microsoft « Latest supported Visual C++ Redistributable downloads ». La vérification avant de tester du lanceur dit s'il est présent. |
| Windows SmartScreen : « Windows a protégé votre ordinateur » | Les programmes ne sont pas signés. Cliquez sur **Informations complémentaires**, puis **Exécuter quand même**, seulement pour des fichiers dont vous avez vérifié l'empreinte (`BUILD.txt` donne les empreintes des trois programmes). |
| Le premier démarrage est très long et saccadé | C'est normal : le cache de shaders se construit sur votre PC, ce qui prend 30 à 50 minutes. En venant de la 0.6.0, il est aussi refait une fois, car vodka v0.7.1 change la traduction. Les démarrages suivants réutilisent le cache. |
| L'essai refuse avec « Shaders non prêts » | C'est normal avant la première session. `jouer --jouer-quand-meme` ne passe que ce refus-là. |
| La qualité Series X est refusée sur une carte de 8 Go | C'est la garde de mémoire vidéo : la qualité Series X demande environ 14,5 Go. Confirmez avec `--memoire-video-quand-meme` et attendez-vous à moins d'images par seconde ; c'est le choix du protocole du Lab, pas un défaut. |
| « Jouer » est bloqué après l'ajout ou la mise à jour de bibliothèques | Un fichier changé bloque le démarrage tant que le paquet n'est pas enregistré de nouveau : `jlvi-launcher.exe enregistrer-paquet --profil <profil>`. |
| Le lanceur refuse de démarrer le titre | Ouvrez PowerShell et le lanceur normalement, pas en administrateur : JLVI refuse de tourner avec les droits d'administrateur. L'essai (`essai`) liste chaque contrôle et sa raison. |
| Quel processus choisir dans un overlay ou un outil de mesure des images | Le jeu tourne dans **`jlvi.exe`**. `jlvi-launcher.exe` et `jlvi-lanceur.exe` sont le lanceur, pas le jeu. |

</details>

<details>
<summary><b>Questions fréquentes</b></summary>

**JLVI contient-il le titre ?** Non. Ce dépôt et ses versions ne contiennent aucun fichier, code, ressource, sauvegarde ou cache du jeu, ni aucun binaire de SDK. Il vous faut votre propre copie : le dossier qui contient son exécutable. Rien n'est jamais écrit dans ce dossier.

**Que deviennent mes sauvegardes ?** Chaque profil joue sur une copie vérifiée de vos sauvegardes sous `%LOCALAPPDATA%\JLVI`. Le dossier que vous indiquez au lanceur est seulement lu.

**JLVI va-t-il sur Internet ?** La couche, jamais. Le lanceur, depuis la 0.3.0, lit seulement les versions de ce dépôt sur GitHub pour vous signaler une nouvelle version ; il n'envoie rien sur vous ni sur votre PC et ne télécharge rien sans votre accord. Coupez **Rechercher des mises à jour au démarrage** dans **Paramètres > Mises à jour** et il n'interroge GitHub que lorsque vous cliquez sur **Rechercher des mises à jour**. Voir [Le lanceur](#le-lanceur).

**Pourquoi la limite est-elle à 60 images/s ?** 60 est la plus haute limite que la couche propose ; les valeurs acceptées sont 20, 30, 40 et 60. Le lanceur règle `LARP_FRAME_RATE` dans l'environnement de la couche à chaque lancement.

**Est-ce que ça marche sur AMD Radeon ou Intel Arc ?** Les deux sont expérimentales. La prise en charge des Radeon vient de vodka-rdna ; les Intel Arc reçoivent le réglage par défaut de larp-amd pour Intel. JLVI n'est testé que sur NVIDIA, et nous n'avons pas de carte Intel. Les retours sont les bienvenus.

**JLVI est-il dans le classement du PortWatch Lab ?** JLVI est proposé au Lab mais n'a encore aucun testeur : il n'a donc ni rang ni chiffre du Lab. Le préréglage et le rapport du Lab du lanceur sont là pour faciliter les tests.

**Où sont les journaux ?** Sous `%LOCALAPPDATA%\JLVI\journaux` : un journal par session, `jlvi.log` pour les actions du lanceur, `parties.csv` pour les sessions mesurées et `partage\` pour les copies assainies.

</details>

---

## Ce que JLVI ajoute

Chaque point dit d'où il vient. **JLVI** : écrit pour ce projet. **Portage** : repris d'un commit ou d'une demande de fusion d'un autre projet puis adapté ; l'auteur est crédité et le commit est nommé dans le journal des modifications. Tout changement de stratégie a son propre interrupteur d'environnement `LARP_*`, pour être mesuré seul ou coupé.

<details>
<summary><b>1. Correction des pertes de la carte en lancer de rayons</b> (JLVI)</summary>

JLVI 0.5 perdait la carte graphique (`DXGI_ERROR_DEVICE_REMOVED`) environ un démarrage sur deux. Les traces DRED et nos propres diagnostics du lancer de rayons ont montré la cause : des tuiles d'un tampon de lancer de rayons étaient retirées alors que ce tampon servait encore. `LARP_RT_DEFER_UNMAP` vaut désormais `never` par défaut ; `0` rend l'ancien comportement et `1` diffère le retrait.

- Code : `crates/larp-gpu/src/sparse.rs` (`DEFER_DEFAULT`), diagnostics dans `crates/larp-gpu/src/rtdiag.rs` (`LARP_RT_DIAG`, avec `LARP_D3D12_DRED`).
- Tests : `the_deferred_unmapping_follows_the_variable_else_the_default` et les cinq tests de `rtdiag`.
- Résultat : 10 démarrages sur 10 sans perte pour 0.5.2, 0.5.3, 0.6.0 puis 0.6.1, chaque série avec une session de 30 minutes, sur une RTX 4060 Laptop ; mémoire vidéo au plus 6 787 Mio dans la série de la 0.6.1.

</details>

<details>
<summary><b>2. Corrections de stabilité de MiniXS v2.2.0-rc.5</b> (quatre portages, depuis la 0.6.0)</summary>

MiniXS v2.2.0-rc.5, d'Androtim (commit `9b0b839`), a réuni quatre corrections de stabilité ; JLVI porte chacune sur son propre code et en crédite l'auteur :

- **Constructions de lancer de rayons bornées** (portage de larpcity #6369, de DixonEurAnoos, par MiniXS). Une mise à jour impossible sur place devient une construction complète, qui pouvait écrire au-delà de la plage d'une structure compactée et écraser ses voisines (`0x887A0006`, carte bloquée). Chaque construction est comparée à la plage que le titre a donnée à sa destination ; celle qui déborderait est refusée et notée au journal, et sa structure est reconstruite à l'appel suivant. vodka v0.7.1 a apporté la même règle : JLVI 0.6.1 garde un seul contrôle, celui de vodka, avec la limite de JLVI (la plage du titre, et l'étendue réservée quand il y en a une) et sa ligne de journal. Toujours active (une borne pure). Code : `crates/larp-gpu/src/rt.rs`.
- **Vues sûres** (portage de larpcity #6324, de ZerefDragnee1l, par MiniXS). Ce que D3D12 laisse indéfini devient défini : une vue racine de constantes non posée par le titre lit un tampon de zéros, les tables des cases d'un shader qui prend ses tampons dans le tas de vues reçoivent un tampon de zéros pleine taille, et les vues de sommets et d'index sont coupées aux octets que contient leur copie hôte. Interrupteur `LARP_SAFE_VIEWS` (actif ; `0` le coupe). Code : `crates/larp-gpu/src/draw.rs` et `shadow.rs`.
- **Garde des déplacements de tuiles de géométrie** (portage de MiniXS). `Host::tiles_move` ne tourne que sur les soumissions de la file graphique, et tout ce qu'un déplacement tient reste vivant jusqu'à la fin de sa soumission. Interrupteur `LARP_TILES_MOVE_GUARD` (coupé ; il n'agit qu'avec `LARP_GEOMETRY_CHUNK_HEAPS=1`). Code : `crates/larp-gpu/src/host.rs`.
- **Clic de souris qui restait enfoncé** (portage de MiniXS #671). Un relâchement perdu ne laisse plus viser, tirer, accélérer ou freiner. vodka v0.7.1 a ajouté son propre relâchement des boutons manqués ; JLVI 0.6.1 garde un seul chemin qui fait les deux et tient compte des boutons de souris inversés. Toujours actif (ces chemins ne font que relâcher). Code : `crates/larp-hle/src/modules/gameinput/mnk.rs` et `mouselook.rs`.

</details>

<details>
<summary><b>3. Portages de larp-amd 4.7 à 4.7.3</b> (nouveaux dans la 0.6.1)</summary>

D'iceboerg00/larp-amd (GPL-3.0-or-later), version amd-4.7.3 et notes de 4.7 à 4.7.3. Chaque commit nomme sa source et son auteur, et chaque nouvel interrupteur écrit son état dans le journal au démarrage.

- **Cartes Intel : programmes de pixels traduits sans quads vivants par défaut** (portage). Le compilateur de shaders d'Intel Arc plante sur les programmes de pixels dont les voies tuées continuent avec leur quad (tickets 619, 346 et 433 de larp-amd). Sur une carte dont le fabricant PCI est Intel, `LARP_NO_LIVE_QUADS` vaut maintenant `1` sauf réglage contraire, et le journal le dit. Le réglage est posé là où l'appareil hôte est créé : le cache de traduction d'une carte NVIDIA ou AMD ne change pas. Code : `crates/larp-gpu/src/host.rs`. **Non testé par JLVI : nous n'avons pas de carte Intel.**
- **Mises à jour de lancer de rayons qui gardent leurs drapeaux sur les autres cartes** (portage, `LARP_RT_KEEP_UPDATE_FLAGS`, coupé). Une mise à jour sur place garde les drapeaux de la construction qu'elle met à jour sur toutes les cartes sauf NVIDIA, comme dans larp-amd ; les cartes NVIDIA se comportent comme dans la 0.6.0, interrupteur actif ou non. Code : `crates/larp-gpu/src/rt.rs`.
- **Invites de boutons et souris au repos** (portage, `LARP_PROMPT_MOTION`, coupé). Quand les invites suivent le dernier appareil utilisé, la souris ne compte qu'après 48 points de déplacement en 250 ms, si bien qu'une souris au repos ne fait plus passer les invites de la manette au clavier (ticket 1108 de larp-amd). Code : `crates/larp-hle/src/mouselook.rs`.
- **Fils de traduction en priorité la plus haute sur demande** (portage, `LARP_THIN_PRIORITY=highest`). Une troisième valeur à côté du défaut (au-dessus de la normale) et de `normal` ; le défaut ne change pas. Code : `crates/larp-gpu/src/list/thin.rs`.

</details>

<details>
<summary><b>4. Instructions AMD seules traitées avant le démarrage du titre</b> (JLVI, avec deux portages de larpcity)</summary>

Le processeur de la Xbox Series a `insertq`, `extrq`, `monitorx`, `mwaitx`, `clzero` et `clwb`, qui manquent aux processeurs Intel : chaque usage passait donc par un gestionnaire d'exceptions. JLVI suit le code de l'exécutable depuis sa table de fonctions `.pdata`, ne garde que les emplacements qu'il peut prouver sûrs et les réécrit en code natif avant la première instruction du titre. Sur l'exécutable actuel, cela fait 33 emplacements. La liste est gardée par empreinte SHA-256 de l'exécutable : les démarrages suivants sautent l'analyse.

- Passe au chargement (JLVI) : `crates/larp-loader/src/console_insn/eager/` (`scan.rs`, `list.rs`, `rewrite.rs`), interrupteur `LARP_NATIVE_EAGER`.
- Thunk pour la boucle `clzero` de 15 octets (JLVI) : interrupteur `LARP_PATCH_NATIVE`.
- Réécriture sûre d'un code que d'autres fils peuvent exécuter (JLVI) : écriture en trois temps séparés par `FlushProcessWriteBuffers`, comparée à des modèles de référence de chaque instruction tirés des manuels d'AMD dans `console_insn/verif.rs`.
- Compteur d'exceptions (JLVI) : une ligne `native:` par instruction et par emplacement, `crates/larp-loader/src/native_stats.rs`, interrupteur `LARP_NATIVE_STATS`.
- Aucune réécriture pendant la partie, par défaut (JLVI) : interrupteur `LARP_PATCH_AT_RUNTIME`.
- Portages : le thunk `insertq` en SSE2 de larpcity #5559 et #5616 (`insertq_thunk.rs`, `LARP_PATCH_INSERTQ`) et la correction sur place de `monitorx`/`mwaitx` de larpcity #4581 (`wait_patch.rs`, `LARP_PATCH_WAITS`).

</details>

<details>
<summary><b>5. Budget de boucles des shaders de calcul</b> (portage de larpcity #3007, adapté)</summary>

La première de nos deux corrections des pertes de la carte. Certains programmes de calcul de l'éclairage du monde peuvent tourner sans atteindre leur sortie, et les limites de boucles imbriquées se multiplient. Chaque boucle comptée d'un programme de calcul puise désormais aussi dans un budget par invocation (65 536 passages). JLVI y a ajouté les corrections demandées à la relecture de cette demande de fusion, jamais fusionnée là-bas, et seuls les programmes qui bouclent sont traduits de nouveau. Interrupteur `LARP_SHADER_LOOP_BUDGET` (actif). Code : `crates/larp-shader/src/emit/loop_budget.rs` et `emit/bitcode/loop_budget.rs`.

</details>

<details>
<summary><b>6. Règle de fusion des barrières</b> (portage de vodka #1320, présente aussi dans vodka v0.7.1)</summary>

Quand des barrières sont fusionnées, `access_covers` dans `crates/larp-gpu/src/barriers.rs` ne laisse plus un accès précis tenir lieu de `COMMON`. Toujours actif. Test : `sync_and_access_covers_are_conservative`.

</details>

<details>
<summary><b>7. Fils de fond sur les cœurs E</b> (mise en œuvre JLVI, d'après MiniXS #608)</summary>

Sur les processeurs Intel hybrides, `LARP_CORES_BG` envoie les ouvriers de pipelines, les écritures de blobs et la décompression DirectStorage sur les cœurs E, repérés par la classe d'efficacité que donne Windows et non par numéro de processeur. Les fils du titre gardent les cœurs P. vodka a un `LARP_BG_ECORES` voisin ; JLVI garde une seule mise en œuvre et lit l'interrupteur de vodka quand le sien n'est pas réglé. Code : `crates/larp-hle/src/modules/placement.rs`, avec des tests comme `e_cores_are_found_by_class_not_by_number` et `background_threads_never_share_the_title_cores`.

</details>

<details>
<summary><b>8. Dix-sept interrupteurs de mesure</b> (JLVI 0.5.3, tous coupés)</summary>

Essais côté processeur, certains à nous, d'autres adaptés de larpcity, MiniXS et de demandes de fusion de vodka : `LARP_KEEP_SAMPLER_FALLBACKS`, `LARP_WARM_MANIFEST_SCOPED`, `LARP_VIEW_AGE`, `LARP_CPU_A_LAYER`, `LARP_CPU_A_THREADS`, `LARP_LIST7_BORROW`, `LARP_BLOB_BORROW`, `LARP_PASS_NO_ECHO`, `LARP_LATE_MOST`, `LARP_RECORD_PRIORITY`, `LARP_JOIN_WAKE`, `LARP_SEND_GATES`, `LARP_DRAW_MEMOS`, `LARP_UPLOAD_GROWTH_GATE`, `LARP_COPY_ORDER_LOCKFREE`, `LARP_LOOKED_MEMO`, `LARP_TABLEFILL_CACHE`. Chacun écrit son état dans le journal au démarrage, pour qu'un passage de banc montre ce qui était actif. Ils restent coupés tant qu'une mesure en jeu ne montre pas de gain. Là où vodka v0.7.1 emploie le même nom (`LARP_RECORD_PRIORITY`), JLVI garde son sens et son défaut.

</details>

<details>
<summary><b>9. Travail d'autres projets, crédité</b></summary>

| Source | Ce que JLVI a repris | Interrupteurs |
|---|---|---|
| larpcity / LarpCity | Plus de vingt corrections : passe sur les tas, listes d'enregistrement courtes, comptes des envois, tailles des blocs de travail, durée de vie de XAsync, règles de découpe des grosses soumissions, écritures console qui ne peuvent pas échouer | `LARP_SENDPREP_STRICT`, `LARP_SCRATCH_MIDDLE`, `LARP_UPLOAD_UNRESERVE`, `LARP_TABLE_SIZE_CHECK`, `LARP_RESIDENT_QUERY`, `LARP_SAFECOPY_SMALL` |
| MiniXS (Androtim) | Tas de 32 Mio sur les cartes de 8 Go, D3D12 Tight Alignment pour les textures placées, budget de flux ajusté à la taille de sortie et au lancer de rayons, champ de vision, dispositions de clavier, captures F12 | `LARP_TIGHT_ALIGNMENT`, `LARP_AUTO_STREAM_FIT`, `LARP_FOV_*`, `LARP_KEYBOARD_LAYOUT`, `LARP_SCREENSHOT_DIR` |
| larp-amd (iceboerg00) et ses contributeurs | Un journal écrit sur un fil à part (réécrit), le décodeur BCPack fast-bcpack vérifié bit à bit contre le nôtre et, dans la 0.6.1, les portages du point 3 | `LARP_LOG_ASYNC`, `LARP_FAST_BCPACK`, `LARP_NO_LIVE_QUADS`, `LARP_RT_KEEP_UPDATE_FLAGS`, `LARP_PROMPT_MOTION`, `LARP_THIN_PRIORITY` |
| Frame Pacing Lab (Dimi42FR) | Correction d'un gel et options du régulateur de génération d'images FSR | `LARP_TINT_EXIT`, `LARP_PACER_HIRES`, `LARP_PACER_SMOOTH`, `LARP_PACER_PRIORITY` |
| Demandes de fusion ouvertes de vodka (absentes de v0.7.1) | Corrections de fuites de mémoire vidéo (actives), tas de textures plus serrés, fil de compactage, cibles d'interface en demi-taille, réemploi des relais (coupés) | `LARP_TEXHEAP_TIGHT`, `LARP_FIXED_CHUNK_HEAPS`, `LARP_COMPACT_THREAD`, `LARP_GEOMETRY_CHUNK_HEAPS`, `LARP_UI_HALF`, `LARP_RELAY_REUSE`, `LARP_DRAIN_ASIDE` |

</details>

<details>
<summary><b>10. Choix de sécurité</b> (JLVI)</summary>

- `jlvi.exe` n'a ni mise à jour automatique, ni télémétrie, ni code réseau ; le titre qui tourne dessus n'atteint que la boucle locale (`crates/larp-hle`, `net.rs`).
- Le lanceur n'a pas de télémétrie. Son seul accès au réseau, depuis la 0.3.0, est la vérification des mises à jour : il lit les versions de ce dépôt, ne télécharge rien sans votre accord et vérifie chaque téléchargement par son SHA-256. Jusqu'à la 0.2.0, il n'avait aucun accès au réseau.
- Le lanceur de vodka, qui se met à jour seul, et son script de miroir ne font pas partie de JLVI.
- Les mods ne se chargent que sur demande, avec `LARP_MODS=1`.
- `scripts\build-release.ps1` refuse une copie de travail avec des changements non enregistrés et vérifie que l'exécutable empaqueté porte l'identifiant de construction du commit ; chaque version publie ses sommes SHA-256.

</details>

<details>
<summary><b>11. Le lanceur JLVI</b> (JLVI)</summary>

Écrit pour JLVI dans un espace de travail Rust (`jlvi-core`, `jlvi-cli`, `jlvi-ui`) ; quelques idées viennent de MiniXS-Launcher (mode portable), du lanceur de vodka (diagnostic de sortie, aperçu de la taille de rendu), de larpcity #1879 (mode sans échec) et de larp-amd #1029 (garde des archives), crédités dans son propre README. Il garde plusieurs profils et passe douze gardes avant chaque démarrage : pas administrateur, aucune autre session en cours, une copie des sauvegardes plutôt que les vraies, exécutables et DLL du paquet inchangés depuis leur enregistrement, shaders chauds pour le pilote actuel, assez de place libre, et d'autres. Il donne au titre une copie vérifiée de vos sauvegardes, suit la chauffe des shaders, fait le bilan de chaque session en images réelles par seconde, examine le PC en lecture seule et propose une configuration. Plus de 900 tests Rust, plus des tests d'acceptation PowerShell. Son script de contrôle de sécurité (`outils\verifier-securite.ps1`) refuse toujours les bibliothèques réseau, les appels réseau et les greffons de mise à jour dans le code du lanceur, avec une exception étroite depuis la 0.3.0 : le module des mises à jour (`jlvi-ui\src\mises_a_jour.rs` et les fichiers de `jlvi-ui\src\mises_a_jour\`) peut utiliser le client HTTPS de Windows lui-même, WinHTTP, et l'API des versions GitHub de ce dépôt, rien d'autre. Aucune bibliothèque réseau n'a été ajoutée pour cela.

Depuis la 0.2.0, pour les testeurs du PortWatch Lab : un **préréglage du protocole du Lab** qui écrit d'un seul coup, avec vérification, la sortie 4K rendue en 1440p (DLSS, FSR ou XeSS Qualité), la génération d'images coupée, la limite à 60 images/s, le lancer de rayons actif et la qualité Series X, puis dit si le profil est conforme ; un **rapport du Lab** tiré du journal de la session, prêt à copier dans le formulaire du Lab (rien n'est envoyé) ; une **vérification avant de tester**, en lecture seule, du runtime Visual C++, du runtime D3D12 Agility, du mode d'affichage 4K, de la place libre et d'AVX2. La fenêtre a aussi un bouton **Rejoindre notre Discord** et le logo de JLVI.

Depuis la 0.3.0 : les **mises à jour depuis GitHub** (recherchées au lancement sauf si vous coupez ce réglage, téléchargées seulement à votre demande, contrôlées d'après `SHA256SUMS.txt`, installées dans un nouveau dossier à côté de l'actuel) et un **assistant d'import des sauvegardes** pour vodka, LarpCity, larp, MiniXS, larp-amd, VIctory et d'autres, qui ne fait que lire vos sauvegardes d'origine.

Mode d'emploi : [QUICKSTART.md](QUICKSTART.md) (en anglais) et `lanceur/docs/fr/testeurs-lab.md`.

</details>

---

## Compiler depuis les sources

<details>
<summary><b>Voir comment compiler la couche et le lanceur</b></summary>

Il faut Rust par rustup (la couche fixe la version 1.98.1 dans `rust-toolchain.toml`), les Visual Studio Build Tools avec la charge de travail C++ x64 et le SDK Windows, et un DirectX Shader Compiler (DXC) x64, trouvé par la variable `DXC`, les Windows Kits, le SDK Vulkan ou le `PATH`.

```powershell
# couche, débogage : target\debug\jlvi.exe
cargo build -p larp
# couche, optimisée pour x86-64-v3
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'; cargo build --release -p larp
# paquet de version et SHA256SUMS.txt dans dist\
.\scripts\build-release.ps1
# lanceur
cd lanceur; cargo build --workspace
```

**Organisation du dépôt**

| Chemin | Contenu |
|---|---|
| `apps/` | L'exécutable de la couche (`jlvi.exe`, paquet Cargo `larp`). |
| `crates/` | Chargeur, HLE des appels système du GDK Xbox Series (`larp-hle`), moteur D3D12 (`larp-gpu`), recompilateur de shaders (`larp-shader`), formats, points d'accroche du jeu. |
| `shaders/` | Shaders HLSL de remplacement. |
| `scripts/` | Scripts de construction, d'empaquetage et des bibliothèques. |
| `third-party/` | Code tiers inclus, sous ses propres licences. |
| `lanceur/` | Le lanceur JLVI. |

</details>

## Tests

<details>
<summary><b>Voir comment lancer les tests</b></summary>

- Couche : `cargo test --workspace` à la racine lance plus de 2 200 tests Rust ; `scripts\check-diagnostics.ps1` compile aussi la fonction `diagnostics`. Sur le commit final de 0.6.1 : 2 282 tests réussis, 0 échec.
- Lanceur : `cargo test --workspace` dans `lanceur/` lance plus de 900 tests Rust, et `outils\tester-tout.ps1` ajoute les tests d'acceptation, le contrôle de confidentialité et le contrôle de sécurité, dont la règle réseau n'admet plus que les requêtes WinHTTP du module des mises à jour vers l'API des versions de GitHub.

</details>

---

## Crédits

JLVI repose sur le travail de nombreuses personnes :

- **vodka**, de skuza et ses contributeurs, base directe de la couche ([skuza-oss/vodka](https://github.com/skuza-oss/vodka)), et **vodka-rdna**, de VGLALALA, à l'origine de la prise en charge des Radeon dans vodka.
- **larp** et la communauté **LarpCity** ([larpcity/larp](https://github.com/larpcity/larp)), et **larp (CNF build)**.
- **VIctory**, de Marvisak, et **XCL**, d'ivall.
- **MiniXS**, d'Androtim ([Androtim/MiniXS](https://github.com/Androtim/MiniXS)), avec les corrections de PEVsufferer ; **Revive**, de Szabolcs05 ; **Boxon** ; **DropItLikeItsHot**.
- **larp-amd**, d'iceboerg00 ([iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd)), et les auteurs de ses demandes de fusion.
- **Frame Pacing Lab**, de Dimi42FR ([Dimi42FR/frame-pacing-lab](https://github.com/Dimi42FR/frame-pacing-lab)).
- **Darner**, de TrustNo1 (touches, visée à la souris, HDR10 par bandaid), **Community Enhanced larp**, **iPixzl/larp**, **OceanDrive**, de SpaYco, **GIMZZY**, **VIctory-xmem**, de lobomfz, **jaxe**, de MrEikka, **VI-Ultrawide**, d'outcome, **Tequila**, de recompdev, **larp-weather-fix**, de sov87, **fast-bcpack**, de SergeAx, **Clancy**, de ka1qux, et **Whiskey**, de nerofrizzy (crédités par vodka v0.7.1), et **FFmpeg**, référence du décodeur XMA.
- Code inclus : AMD D3D12 Memory Allocator (MIT), Opus 1.5.2 (BSD), libdeflate 1.27 (MIT).

## Licence

JLVI est sous licence **GPL-3.0-or-later** (voir [LICENSE](LICENSE)). Chaque partie tierce garde sa licence et ses avis. Chaque version binaire est accompagnée de la source complète de ce même build.

---

## Communauté et aide

<p>
  <a href="https://discord.gg/W9fQn59dgT"><img src="https://img.shields.io/badge/Rejoindre-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Rejoindre le Discord"></a>
</p>

Questions, retours de session et annonces des nouvelles versions : rejoignez le serveur Discord du projet sur [discord.gg/W9fQn59dgT](https://discord.gg/W9fQn59dgT). Un signalement de problème avec ses journaux reste à faire dans un ticket GitHub, comme décrit ci-dessous.

> [!TIP]
> Ne prenez JLVI que sur la page [Releases](https://github.com/Alekesiii/JLVI/releases) de ce dépôt, et comparez chaque archive à `SHA256SUMS.txt` avant de l'ouvrir.

## Signaler un problème

Ouvrez un ticket sur [GitHub](https://github.com/Alekesiii/JLVI/issues) avec les versions de la couche et du lanceur, votre processeur, votre carte, votre pilote et ce qui s'est passé. Joignez un journal de session fait avec le bouton **Copier une version assainie** de la page Journal du lanceur (il remplace le dossier de votre profil Windows, votre nom d'utilisateur et le nom du PC) ; relisez-le avant de le joindre. Ne joignez jamais de fichiers du titre, de sauvegardes ni de caches.

---

<p align="center">
  <img src="assets/icon.png" alt="Logo de JLVI" width="64"><br>
  <sub>JLVI est un projet amateur indépendant, sous licence GPL-3.0-or-later. · <a href="#top">Haut de page</a></sub>
</p>
