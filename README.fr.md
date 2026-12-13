<p align="center"><img src="assets/banner.png" alt="JLVI : couche D3D12 et lanceur libres" width="100%"></p>

# JLVI

[English](README.md) · **Français**

JLVI fait tourner, sur un PC Windows, un titre Xbox Series de la génération actuelle, conçu avec le GDK de Microsoft, à partir d'une copie de ce titre qui vous appartient. Deux programmes partagent ce dépôt :

- **la couche** (`jlvi.exe`), écrite en Rust sous licence GPL-3.0-or-later. Elle charge l'exécutable du titre en mémoire, répond à ses appels système de console (HLE), recompile ses shaders de console en DXIL et dessine chaque image avec Direct3D 12 ;
- **le lanceur** (`lanceur/`), un petit programme Rust et Tauri qui vérifie le PC, le dossier du titre et le paquet de la couche avant chaque démarrage, fait jouer le titre sur une copie de vos sauvegardes et écrit un bilan à la fin de la session. Il ne contient aucun code réseau.

La couche descend de vodka, de skuza, un membre de la famille larp, et JLVI 0.6.0 contient vodka v0.7.0 en entier. Ce n'est pas une copie renommée. La section [Ce que JLVI ajoute](#ce-que-jlvi-ajoute) donne, pour chaque partie que nous avons écrite ou reprise, le fichier source, l'interrupteur qui la commande, les tests qui la couvrent et ce que nous avons mesuré. Quand une partie vient d'un autre projet, ce projet est nommé sur la même ligne.

> **This repository contains no game files, code, assets, saves, caches or SDK binaries.**
> Ce dépôt ne contient aucun fichier, code, ressource, sauvegarde ou cache du jeu, ni aucun binaire de SDK. Utilisez votre propre copie du titre, obtenue légalement. JLVI ne la fournit pas, ne la récupère pas et n'écrit jamais dans son dossier.
> JLVI est un projet amateur indépendant, sans lien avec le développeur ou l'éditeur du titre, ni avec les auteurs des projets sur lesquels il s'appuie (crédités plus bas, chacun garde sa licence).

## Sommaire

- [État](#état)
- [Ce que JLVI ajoute](#ce-que-jlvi-ajoute)
- [Comparaison avec les autres builds](#comparaison-avec-les-autres-builds)
- [Preuve face à vodka v0.7.0](#preuve-face-à-vodka-v070)
- [Résultats mesurés](#résultats-mesurés)
- [Configuration requise](#configuration-requise)
- [Premier démarrage](#premier-démarrage)
- [Compiler depuis les sources](#compiler-depuis-les-sources)
- [Tests](#tests)
- [Crédits et licences](#crédits-et-licences)
- [Communauté](#communauté)
- [Signaler un problème](#signaler-un-problème)

## État

Couche **0.6.0** (vodka v0.7.0 fusionnée dans JLVI 0.5.4) · lanceur **0.2.0** · version publique précédente : v0.5.3.

| Domaine | État | Remarques |
|---|---|---|
| Recompilateur de shaders de console (vers DXIL, shaders HLSL de remplacement) | Fonctionne | Traductions gardées sur le disque. Les programmes de calcul qui bouclent partagent un budget de boucles par invocation. |
| Rendu D3D12 (pipelines, signatures racines, tas de descripteurs, barrières améliorées, ressources en tuiles) | Fonctionne | Manifeste de pipelines « chaud » au démarrage ; règle `access_covers` corrigée pour les barrières fusionnées. |
| Lancer de rayons DXR | Fonctionne, actif | Les tuiles de lancer de rayons ne sont plus retirées tant que leur tampon vit : c'est la correction des pertes de la carte de JLVI 0.5.2. |
| Instructions AMD seules sur processeur Intel | Fonctionne | Réécrites en code natif au chargement, avant la première instruction du titre. |
| Processeurs hybrides (cœurs P et E) | Actif | Le travail de fond va sur les cœurs E ; les fils du titre gardent les cœurs P. |
| Mise à l'échelle et génération d'images (DLSS, FSR, XeSS, Reflex) | Hérité de vodka | Les bibliothèques des fabricants ne sont pas dans ce dépôt ; `scripts\get-runtimes.ps1`, facultatif, les récupère chez leurs éditeurs avec des empreintes SHA-256 fixées. |
| Cartes Radeon (RDNA 2 et suivantes) | Expérimental | Code de vodka-rdna, de VGLALALA, arrivé par vodka v0.7.0 et par les portages de vodka-rdna propres à JLVI 0.6.0 (voir `CHANGELOG.md`). Non testé par JLVI : nous testons seulement sur NVIDIA. Les cartes Intel ne sont pas prises en charge. |
| Lanceur | 0.2.0, utilisable | Profils, douze gardes avant chaque démarrage, une copie des sauvegardes par profil, suivi de la chauffe, bilans de session, examen du PC en lecture seule, préréglage du protocole du PortWatch Lab, rapport du Lab et vérification avant de tester. |
| Validation de stabilité de 0.6.0 | Réussie, 10 sur 10 | 10 démarrages propres d'affilée sur une RTX 4060 Laptop, neuf sessions de 6 minutes et une de 30 minutes dans le monde : aucune perte de la carte graphique, ni au démarrage ni en jeu ; les 55 interrupteurs lus dans le journal étaient dans l'état attendu ; mémoire vidéo au plus 6 892 Mio. Une version de JLVI ne sort qu'après une telle série ; 0.5.2 et 0.5.3 ont aussi passé chacune 10 sur 10. |
| Vitesse de 0.6.0 | 33,9 images réelles/s dans le monde, 30,0 en cinématique | Moyenne des 10 passages de la validation sur notre banc (limite à 60, réglages d'image allégés du banc, même banc que les séries précédentes) ; dans le monde, de 32,6 à 34,4. Ce n'est pas une série A/B : ces chiffres ne classent pas 0.6.0 face à 0.5.2 ni face à un autre build, et aucune série A/B n'a encore été faite pour 0.6.0. Voir [Résultats mesurés](#résultats-mesurés). |

## Ce que JLVI ajoute

Chaque point dit d'où il vient. **JLVI** : écrit pour ce projet. **Portage** : repris d'un commit ou d'une demande de fusion d'un autre projet puis adapté ; l'auteur est crédité et le commit est nommé dans le journal des modifications. Tout changement de stratégie a son propre interrupteur d'environnement `LARP_*`, pour être mesuré seul ou coupé.

1. **Correction des pertes de la carte en lancer de rayons (JLVI).** JLVI 0.5 perdait la carte graphique (`DXGI_ERROR_DEVICE_REMOVED`) environ un démarrage sur deux. Les traces DRED et nos diagnostics ont montré la cause : des tuiles d'un tampon de lancer de rayons étaient retirées alors que ce tampon servait encore. `LARP_RT_DEFER_UNMAP` vaut désormais `never` par défaut. Code : `crates/larp-gpu/src/sparse.rs`, diagnostics `crates/larp-gpu/src/rtdiag.rs` (`LARP_RT_DIAG`). Tests : `the_deferred_unmapping_follows_the_variable_else_the_default` et les cinq tests de `rtdiag`. Résultat : 10 démarrages sur 10 sans perte pour 0.5.2, puis pour 0.5.3, chaque série avec une session de 30 minutes, sur une RTX 4060 Laptop ; mémoire vidéo au plus 6 674 Mio, sans dérive sur les 30 minutes.
2. **Corrections de stabilité de MiniXS v2.2.0-rc.5 (quatre portages, nouveaux dans la 0.6.0).** MiniXS v2.2.0-rc.5, d'Androtim (commit `9b0b839`), a réuni quatre corrections de stabilité ; JLVI porte chacune sur son propre code et en crédite l'auteur. **Constructions de lancer de rayons bornées** (portage de larpcity #6369, de DixonEurAnoos, par MiniXS) : une mise à jour impossible sur place devient une construction complète, qui pouvait écrire au-delà de la plage d'une structure compactée et écraser ses voisines (`0x887A0006`, carte bloquée) ; chaque construction est maintenant comparée à la plage que le titre a donnée à sa destination, celle qui déborderait est refusée et notée au journal, et sa structure est reconstruite à l'appel suivant. Toujours active (une borne pure). Code : `crates/larp-gpu/src/rt.rs`, test `a_build_never_writes_past_the_range_the_title_gave_it`. **Vues sûres** (portage de larpcity #6324, de ZerefDragnee1l, par MiniXS) : ce que D3D12 laisse indéfini devient défini (vue racine de constantes non posée lue comme des zéros, tables des cases du tas de vues liées à un tampon de zéros pleine taille, vues de sommets et d'index coupées aux octets de leur copie hôte). `LARP_SAFE_VIEWS` (actif ; `0` le coupe), `crates/larp-gpu/src/draw.rs` et `shadow.rs`, cinq tests. **Garde des déplacements de tuiles de géométrie** (portage de MiniXS) : `Host::tiles_move` seulement sur les soumissions de la file graphique, et tout ce qu'un déplacement tient reste vivant jusqu'à la fin de sa soumission. `LARP_TILES_MOVE_GUARD` (coupé ; n'agit qu'avec `LARP_GEOMETRY_CHUNK_HEAPS=1`), `crates/larp-gpu/src/host.rs`. **Clic de souris qui restait enfoncé** (portage de MiniXS #671) : un relâchement perdu ne laisse plus viser, tirer, accélérer ou freiner ; le sondage relâche les boutons que Windows dit levés, l'entrée brute les relâche aussi, et chaque `WM_*BUTTONUP` relâche d'abord. Toujours actif (ces chemins ne font que relâcher). Code : `crates/larp-hle/src/modules/gameinput/mnk.rs` et `mouselook.rs`, deux tests.
3. **Instructions AMD du processeur Xbox Series traitées avant le démarrage du titre (JLVI, avec deux portages de larpcity).** `insertq`, `extrq`, `monitorx`, `mwaitx`, `clzero` et `clwb` manquent aux processeurs Intel et passaient chacune par une exception. JLVI suit le code de l'exécutable depuis sa table `.pdata`, ne garde que les emplacements sûrs et les réécrit en code natif avant la première instruction du titre : 33 emplacements sur l'exécutable actuel, liste gardée par empreinte SHA-256. Passe au chargement : `crates/larp-loader/src/console_insn/eager/`, `LARP_NATIVE_EAGER`, 23 tests ; boucle `clzero` de 15 octets : `LARP_PATCH_NATIVE` ; réécriture sûre du code en cours d'exécution et modèles de référence tirés des manuels d'AMD : `console_insn/verif.rs`, 25 tests ; compteur `native:` : `native_stats.rs`, `LARP_NATIVE_STATS` ; aucune réécriture en cours de partie par défaut : `LARP_PATCH_AT_RUNTIME`. Portages : `insertq` en SSE2 (larpcity #5559 et #5616, `LARP_PATCH_INSERTQ`, 9 tests) et `monitorx`/`mwaitx` corrigés sur place (larpcity #4581, `LARP_PATCH_WAITS`, 15 tests).
4. **Budget de boucles des shaders de calcul (portage de larpcity #3007, adapté).** La première de nos deux corrections des pertes de la carte : chaque boucle comptée d'un programme de calcul puise aussi dans un budget par invocation (65 536 passages). JLVI y a ajouté les corrections demandées à la relecture de cette demande, jamais fusionnée là-bas. `LARP_SHADER_LOOP_BUDGET` (actif), `crates/larp-shader/src/emit/loop_budget.rs`, 16 tests.
5. **Règle de fusion des barrières (portage de vodka #1320, absente de v0.7.0).** `access_covers` (`crates/larp-gpu/src/barriers.rs`) ne laisse plus un accès précis couvrir `COMMON`. Toujours actif. Test : `sync_and_access_covers_are_conservative`.
6. **Fils de fond sur les cœurs E (mise en œuvre JLVI, d'après MiniXS #608).** `LARP_CORES_BG` : ouvriers de pipelines, écritures de blobs et décompression DirectStorage sur les cœurs E, repérés par la classe d'efficacité que donne Windows. vodka 0.6.0 a un `LARP_BG_ECORES` voisin, lu quand le nôtre n'est pas réglé. Code : `crates/larp-hle/src/modules/placement.rs`, tests dont `e_cores_are_found_by_class_not_by_number`.
7. **Dix-sept interrupteurs de mesure (JLVI 0.5.3, tous coupés).** Essais côté processeur, certains à nous, d'autres adaptés de larpcity, MiniXS et de demandes de fusion de vodka (`LARP_VIEW_AGE`, `LARP_CPU_A_LAYER`, `LARP_JOIN_WAKE`, `LARP_SEND_GATES`, `LARP_TABLEFILL_CACHE`…). Chacun écrit son état dans le journal au démarrage.
8. **Travail d'autres projets, crédité.** larpcity (plus de vingt corrections : `LARP_SENDPREP_STRICT`, `LARP_SCRATCH_MIDDLE`, `LARP_UPLOAD_UNRESERVE`…), MiniXS (tas de 32 Mio sur les cartes de 8 Go, Tight Alignment, budget de flux ajusté, champ de vision, dispositions de clavier, captures F12), larp-amd (journal sur un fil à part, réécrit ; décodeur fast-bcpack vérifié bit à bit contre le nôtre), Frame Pacing Lab (correction d'un gel, options du régulateur de génération d'images FSR), demandes de fusion ouvertes de vodka (fuites de mémoire vidéo, tas de textures, fil de compactage ; coupés par défaut sauf les fuites).
9. **Choix de sécurité (JLVI).** Pas de mise à jour automatique, pas de télémétrie, pas de code réseau dans `jlvi.exe` ; le titre n'atteint que la boucle locale. Le lanceur de vodka, qui se met à jour seul, ne fait pas partie de JLVI. Les mods ne se chargent qu'avec `LARP_MODS=1`.
10. **Le lanceur JLVI (JLVI).** Écrit pour JLVI ; quelques idées viennent de MiniXS-Launcher, du lanceur de vodka, de larpcity #1879 et de larp-amd #1029, crédités dans son propre README. Douze gardes avant chaque démarrage, copie vérifiée des sauvegardes, suivi de la chauffe, bilans en images réelles par seconde, examen du PC en lecture seule, configuration proposée, jamais administrateur, aucune bibliothèque réseau (refusée par son script de contrôle). Plus de 800 tests Rust. Nouveau dans la 0.2.0, pour les testeurs du PortWatch Lab : un **préréglage du protocole du Lab** qui écrit d'un seul coup, avec vérification, la sortie 4K rendue en 1440p (DLSS, FSR ou XeSS Qualité), la génération d'images coupée, la limite à 60 images/s, le lancer de rayons actif et la qualité Series X, puis dit si le profil est conforme ; un **rapport du Lab** tiré du journal de la session, prêt à copier dans le formulaire du Lab (rien n'est envoyé) ; une **vérification avant de tester**, en lecture seule, du runtime Visual C++, du runtime D3D12 Agility, du mode d'affichage 4K, de la place libre et d'AVX2. La fenêtre gagne aussi un bouton **Rejoindre notre Discord** et le nouveau logo de JLVI. Mode d'emploi : [QUICKSTART.md](QUICKSTART.md) (en anglais) et `lanceur/docs/fr/testeurs-lab.md`.

## Comparaison avec les autres builds

JLVI 0.6.0 à côté des cinq builds en tête du classement du PortWatch Lab. Chaque case repose sur le code, la documentation ou les notes de version du projet, sur les données publiques de PortWatch, ou sur notre propre mesure ; « non documenté » veut dire que nous n'avons rien trouvé, ni dans un sens ni dans l'autre. Les corrections sont les bienvenues dans une issue.

| | JLVI 0.6.0 | vodka v0.7.0 | LarpCity v1.3.1 | vodka-rdna v1.4.0 | MiniXS v2.1.2 | larp-amd 4.7.3 |
|---|---|---|---|---|---|---|
| Dérivé de | vodka v0.7.0 | larp (build CNF) | VIctory, par le larp de CNF | vodka 0.6.1 | LarpCity | LarpCity |
| Licence | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later | GPL-3.0-or-later |
| NVIDIA | Oui (testé) | Oui (testé) | Oui | Non visé | Oui | Oui |
| AMD Radeon | Expérimental | Expérimental | Oui (build à part) | Oui (RX 7900 XTX testée) | Oui | Oui (cible principale) |
| Intel Arc | Non pris en charge | Non vérifié | Série B seulement | non documenté | Cité par son lanceur | Oui |
| Rang · score PortWatch Lab¹ | Non classé (proposé) | 1 · 93,6 | 2 · 90,4 | 3 · 89,2 | 4 · 88,7 | 5 · 88,2 |
| Images/s PortWatch Lab, RT activé² | Aucun rapport pour l'instant | 26,9 | 24,0 | 27,4 | 25,3 | 24,5 |
| Images/s moyennes sur notre PC, protocole du Lab³ | 11,1 | non mesuré | non mesuré | non mesuré | non mesuré | non mesuré |
| Correction des pertes du GPU en lancer de rayons, validée sur RTX 40 | Oui (10 démarrages sur 10)⁴ | non documenté⁵ | non documenté⁵ | non documenté⁵ | non documenté⁵ | non documenté⁵ |
| Instructions réservées aux processeurs AMD réécrites au chargement (processeurs Intel) | Oui (33 emplacements) | Partiel⁶ | Non⁷ | Partiel⁶ | Non⁷ | Partiel⁶ |
| Lanceur | Oui | Oui | Scripts⁸ | Oui | Oui (MiniXS-Launcher) | Oui⁸ |
| Accès réseau du lanceur | Aucun | Oui | non documenté⁸ | Oui | Oui | Oui |
| Mise à jour du lanceur par lui-même | Aucune | Oui⁹ | Manuelle | Oui⁹ | Oui⁹ | Sur demande |
| Copie des sauvegardes par profil | Oui | Non | Non | Non | Non | non documenté⁸ |
| Vérifications avant le lancement | Oui (12) | Oui | Oui | Oui | Oui | Avertissements |
| Préréglage du protocole du Lab en un clic | Oui | Non | non documenté⁸ | Non | Oui | non documenté⁸ |
| Rapport à copier pour le Lab | Oui | Non | non documenté⁸ | Non | Oui | non documenté⁸ |
| Dernière version | 0.6.0 (celle-ci) | 12/12/2026 | 11/12/2026 | 13/12/2026 | 11/12/2026 | 13/12/2026 |

1. Relevé dans les données publiques de PortWatch telles qu'écrites le 13/12/2026 à 22:52 UTC, et classé selon la règle du site : builds en test, chacun dans son meilleur mode de lancer de rayons parmi ceux qui ont au moins 25 testeurs et toutes leurs parties mesurées. Ce mode est RT coupé pour vodka, LarpCity, MiniXS et larp-amd, RT activé pour vodka-rdna. JLVI est proposé au Lab mais n'a encore aucun testeur : il n'a donc ni rang ni chiffre du Lab.
2. Images/s du Lab avec le lancer de rayons activé, tirées des rapports des testeurs et ramenées par le Lab à son PC de référence (classe RTX 4070 / Ryzen 7 7700X, 1440p mis à l'échelle en 4K, sans génération d'images).
3. Notre propre mesure, une session par build, sur un seul PC : Intel Core i5-12450H, GeForce RTX 4060 Laptop (8 Go), 48 Go de RAM. Protocole du Lab : sortie 3840x2160, rendu 2560x1440 en DLSS Qualité, lancer de rayons activé, sans génération d'images, qualité Series X, limite à 60 images/s, environ 5 minutes dans le monde ; le chiffre est la moyenne de toutes les lignes « dans le monde » du journal de la session. JLVI 0.6.0 : 11,1 images/s (de 6,3 à 14,5), au plus 7,57 Go de mémoire vidéo et 12,9 Go de RAM, aucun plantage. Sur le même PC, au même protocole et avec le même script, nous avons mesuré trois builds hors de ce top 5 : kestrel-next 0.20.0, 8,8 images/s ; thanos-larp 5.6.1, 8,4 ; clancy-larp 1.8.3, 8,1. Les chiffres du Lab (ligne du dessus) sont ramenés à son PC de référence : les deux lignes ne se comparent pas.
4. Depuis 0.5.2, JLVI ne retire plus les tuiles d'un tampon de lancer de rayons tant que ce tampon existe (`LARP_RT_DEFER_UNMAP`, `never` par défaut). 0.5.2, 0.5.3 et 0.6.0 ont chacune fait 10 démarrages de suite sans perte du GPU sur une RTX 4060 Laptop, chaque série avec une partie de 30 minutes.
5. Ces builds documentent d'autres parades contre les pertes du GPU : un profil du pilote NVIDIA qui agrandit le tas de shaders (lancé par l'utilisateur ou appliqué par le programme, avec les droits d'administrateur) et, pour plusieurs d'entre eux, des corrections du lancer de rayons dans le code. Nous n'avons trouvé aucune correction qu'ils présentent comme validée sur RTX 40 avec le lancer de rayons activé.
6. Les boucles de mise à zéro par `clzero` sont réécrites au chargement de l'exécutable ; les autres instructions sont traitées quand elles provoquent une exception (émulées, ou corrigées sur place à la première exception).
7. Traitées quand elles provoquent une exception : émulées par un gestionnaire d'exceptions, certains emplacements étant corrigés sur place à la première exception. La branche principale de LarpCity en corrige davantage de cette façon depuis v1.3.1.
8. LarpCity lance le titre par des scripts fournis dans son paquet de version, et le lanceur de larp-amd est fourni dans son paquet de version. Nous n'avons pas trouvé leur source dans les dépôts des projets : pour ces cases, nous n'avons lu que la documentation et les notes de version. Les deux couches elles-mêmes (`larp.exe`) n'ont aucune bibliothèque réseau.
9. Cherche seul une nouvelle version ; l'appliquer demande un clic. MiniXS-Launcher peut aussi l'appliquer sans demander, une option coupée par défaut.

Méthode : chiffres de PortWatch tirés du fichier public `data/community.json` du site (écrit à 22:52 UTC et lu à 23:05 UTC le 13/12/2026) ; toutes les autres cases tirées de la dernière version de chaque projet sur GitHub (code, README, notes de version) et du code de JLVI, lus le 13/12/2026, les dernières versions étant vérifiées de nouveau à 23:06 UTC. Dépôts : skuza-oss/vodka, larpcity/larp, Androtim/MiniXS et Androtim/MiniXS-Launcher, VGLALALA/vodka-rdna, iceboerg00/larp-amd.

## Preuve face à vodka v0.7.0

N'importe qui peut vérifier ces chiffres avec une copie de vodka v0.7.0 à côté de cet arbre source.

| Vérification | vodka v0.7.0 | JLVI 0.6.0 |
|---|---|---|
| Signatures de nos 26 corrections et interrupteurs (textes exacts dans `crates/`, `apps/`) | 0 sur 26 | 26 sur 26 |
| Noms `LARP_*` distincts dans `crates/` et `apps/` | 316 | 443 (127 de plus) |
| Fonctions `#[test]` dans `crates/` et `apps/` | 1 350 | 1 874 |
| Fichiers ajoutés sous `crates/`, `apps/` et `scripts/` | — | 46 |
| Lignes modifiées dans `crates/`, `apps/`, `shaders/`, `scripts/` | — | 182 fichiers, +44 764 / −1 995 |

La série complète de tests (`cargo test`) sur le commit final de 0.6.0 : 1 827 tests réussis, 0 échec ; la fonction `diagnostics` se compile toujours.

## Résultats mesurés

Nos propres chiffres, sur un seul portable, non vérifiés par un tiers : Intel Core i5-12450H, NVIDIA GeForce RTX 4060 Laptop (8 Go), 48 Go de RAM ; limite à 60 images/s, même scène, 4 passages par version, versions alternées ; seules les images rendues par le titre comptent.

| Version | Dans le monde (images réelles/s) | Cinématique (images réelles/s) |
|---|---|---|
| Version de référence basée sur larp | 30,66 | 26,23 |
| JLVI 0.5.2 | **35,33** | **31,97** |

Dans cette série A/B, chaque passage de JLVI 0.5.2 a dépassé chaque passage de la version de référence.

**JLVI 0.6.0 sur le même banc.** Les 10 passages de sa validation, avec la limite à 60 et les réglages d'image allégés du banc, donnent en moyenne **33,9 images réelles/s dans le monde** (passages de 32,6 à 34,4) et **30,0 en cinématique**. Ce n'est pas une série A/B : aucune version de référence n'a tourné en alternance avec elle, donc ces chiffres ne disent pas si 0.6.0 est plus rapide ou plus lente que 0.5.2 ou qu'un autre build.

**JLVI 0.6.0 au protocole du PortWatch Lab.** Sur le même PC, au protocole de test du Lab (sortie 3840x2160, rendu 2560x1440 en DLSS Qualité, lancer de rayons activé, sans génération d'images, qualité Series X, limite à 60, environ 5 minutes dans le monde), une session de JLVI 0.6.0 donne en moyenne **11,1 images/s** sur toutes les lignes « dans le monde » de son journal (de 6,3 à 14,5), avec au plus 7,57 Go de mémoire vidéo et 12,9 Go de RAM, sans plantage. Trois autres builds, une session chacun sur le même PC avec le même script : kestrel-next 0.20.0, 8,8 images/s ; thanos-larp 5.6.1, 8,4 ; clancy-larp 1.8.3, 8,1. Le protocole demande bien plus au PC que notre banc : sortie 4K, lancer de rayons et qualité Series X, qui veut environ 14,5 Go de mémoire vidéo, sur cette carte de 8 Go.

## Configuration requise

Windows 10 ou 11 64 bits, compte normal ; processeur avec AVX2 (`x86-64-v3`) ; carte Direct3D 12 avec Shader Model 6.6, Resource Binding Tier 3, vagues de 32 voies et DXR (testé : NVIDIA GeForce RTX série 40 pour portable ; AMD Radeon : expérimental, code de vodka-rdna, non testé par JLVI ; cartes Intel non prises en charge) ; 8 Go de mémoire vidéo conseillés ; runtime Microsoft Visual C++ 2015-2022 x64 (« Visual C++ Redistributable », x64 : `jlvi.exe` a besoin de `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` et `MSVCP140.dll`), à prendre sur la page de Microsoft « Latest supported Visual C++ Redistributable downloads » ; sans lui, `jlvi.exe` s'arrête aussitôt sur « VCRUNTIME140_1.dll was not found », et la vérification avant de tester du lanceur dit s'il est installé ; Agility SDK 1.620.2 à côté de la couche (`scripts\get-runtimes.ps1`) ; plusieurs Go libres pour le cache de shaders ; WebView2 pour la fenêtre du lanceur.

## Premier démarrage

1. Prendre les archives sur la page [Releases](https://github.com/Alekesiii/JLVI/releases) et comparer chacune à `SHA256SUMS.txt` (`Get-FileHash -Algorithm SHA256 <fichier>`). Écarter tout fichier dont l'empreinte diffère.
2. Décompresser la couche dans un dossier à elle, hors du dossier du titre ; lancer `scripts\get-runtimes.ps1` si vous voulez l'Agility SDK et les bibliothèques de mise à l'échelle.
3. Ouvrir le lanceur : il examine le PC, propose des réglages et demande le dossier du titre et celui de la couche.
4. La première session remplit le cache de shaders : démarrage long et saccades. Le lanceur note quand le paquet est chaud.

## Compiler depuis les sources

Rust par rustup (version fixée dans `rust-toolchain.toml`), Visual Studio Build Tools (C++ x64, SDK Windows) et DXC x64.

```powershell
cargo build -p larp
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'; cargo build --release -p larp
.\scripts\build-release.ps1
cd lanceur; cargo build --workspace
```

## Tests

- Couche : `cargo test --workspace` à la racine, plus de 1 700 tests Rust ; `scripts\check-diagnostics.ps1` compile aussi la fonction `diagnostics`.
- Lanceur : `cargo test --workspace` dans `lanceur/`, plus de 800 tests Rust ; `outils\tester-tout.ps1` ajoute les contrôles d'acceptation, d'absence de réseau et de confidentialité.

## Crédits et licences

Merci à **vodka** (skuza et ses contributeurs, base directe de la couche) et **vodka-rdna** (VGLALALA) ; **larp** et la communauté **LarpCity** ; **larp (CNF build)** ; **VIctory** (Marvisak) et **XCL** (ivall) ; **MiniXS** (Androtim, avec les corrections de PEVsufferer) ; **Revive** (Szabolcs05) ; **Boxon** ; **DropItLikeItsHot** ; **larp-amd** (iceboerg00 et les auteurs de ses demandes de fusion) ; **Frame Pacing Lab** (Dimi42FR) ; **Darner** (TrustNo1) ; **Community Enhanced larp** ; **iPixzl/larp** ; **OceanDrive** (SpaYco) ; **GIMZZY** ; **VIctory-xmem** (lobomfz) ; **jaxe** (MrEikka) ; **VI-Ultrawide** (outcome) ; **Tequila** (recompdev) ; **larp-weather-fix** (sov87) ; **fast-bcpack** (SergeAx) ; **FFmpeg** (référence du décodeur XMA). Code inclus : AMD D3D12 Memory Allocator (MIT), Opus 1.5.2 (BSD), libdeflate 1.27 (MIT).

JLVI est sous licence **GPL-3.0-or-later** (voir [LICENSE](LICENSE)). Chaque partie tierce garde sa licence et ses avis. Chaque version binaire est accompagnée de la source complète de ce même build.

## Communauté

Questions, retours de session et annonces des nouvelles versions : rejoignez le serveur Discord du projet sur [discord.gg/W9fQn59dgT](https://discord.gg/W9fQn59dgT). Un signalement de problème avec ses journaux reste à faire dans un ticket GitHub, comme décrit ci-dessous.

## Signaler un problème

Ouvrez un ticket sur [GitHub](https://github.com/Alekesiii/JLVI/issues) avec les versions de la couche et du lanceur, votre processeur, votre carte, votre pilote et ce qui s'est passé. Joignez un journal de session fait avec le bouton **Copier une version assainie** de la page Journal du lanceur (il remplace le dossier de votre profil Windows, votre nom d'utilisateur et le nom du PC) ; relisez-le avant de le joindre. Ne joignez jamais de fichiers du titre, de sauvegardes ni de caches.
