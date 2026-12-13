# JLVI

[English](README.md) · **Français**

JLVI est une couche de compatibilité Direct3D 12 libre (GPL-3.0-or-later), écrite en Rust, qui fait tourner sur un PC Windows un titre Xbox Series de génération actuelle construit avec le Microsoft GDK. La couche appartient à la famille larp : c'est un fork de vodka. Elle charge le code du titre, répond à ses appels système de console, recompile ses shaders en DXIL et pilote un rendu D3D12. À côté, le lanceur JLVI, une petite application Tauri, vérifie le dossier du jeu, le paquet de la couche, la copie des sauvegardes et le PC avant tout démarrage, puis écrit un bilan après chaque partie.

> **Ce dépôt ne contient aucun fichier, code, ressource, sauvegarde, cache ni binaire de SDK du jeu.**
> Vous devez posséder le jeu et fournir votre propre copie. JLVI ne le fournit pas, ne le télécharge pas et ne le modifie jamais.
> JLVI est un projet indépendant, sans lien avec le développeur ni l'éditeur du jeu, ni avec les projets dont il reprend le code (cités plus bas, chacun garde sa licence).

## État

Couche en version 0.5.3, lanceur en version 0.1.0. Les deux sont jeunes.

| Élément | État | Notes |
|---|---|---|
| Recompilateur de shaders (DXIL, remplacements HLSL) | Fonctionne | Traductions en cache sur disque. Les programmes de calcul qui bouclent partagent un budget de boucles par invocation (`LARP_SHADER_LOOP_BUDGET`, actif), ce qui a supprimé un blocage de la carte à l'entrée dans le monde. |
| Moteur D3D12 (pipelines, root signatures, descripteurs, barrières, résidence) | Fonctionne | Manifeste de pipelines « chaud », tables de descripteurs, barrières améliorées, ressources en tuiles, streaming des textures sous un budget de mémoire vidéo. La 0.5.3 corrige `access_covers` (fusion des barrières). |
| Lancer de rayons (DXR) | Actif, gardé | Correction de la perte de la carte (0.5.2) : les tuiles du lancer de rayons ne sont plus retirées tant que leur tampon existe. `LARP_RT_DEFER_UNMAP` vaut `never` par défaut (`0` : ancien comportement). |
| Instructions AMD de la console sur processeur Intel (SSE4a `insertq`/`extrq`, `monitorx`/`mwaitx`, `clzero`, `clwb`) | Fonctionne | Les sites sont trouvés et réécrits en code natif au chargement, avant que le titre ne tourne, donc sans exception ; un site douteux reste émulé par le gestionnaire d'exceptions. |
| Cœurs P et E des processeurs hybrides | Actif | Les fils du titre restent sur les cœurs P ; les ouvriers de pipelines et la décompression DirectStorage vont sur les cœurs E (`LARP_CORES_BG`). |
| Upscalers | Disponibles | DLSS (Super Resolution, Ray Reconstruction), FSR, XeSS ou le TAAU du jeu. Les bibliothèques des fabricants ne sont pas dans le dépôt : `scripts\get-runtimes.ps1` les télécharge chez eux, avec des empreintes SHA-256 fixées. |
| Génération et rythme des images | Disponibles | Génération d'images DLSS (Streamline), FSR avec son propre régulateur, XeSS ; NVIDIA Reflex. Frame Warp est expérimental et coupé. |
| Clavier et souris | Fonctionne | Touches natives (`bindings.ini`, menu F10), visée 1:1, dispositions AZERTY/QWERTZ (`LARP_KEYBOARD_LAYOUT`), champ de vision réglable ; manettes et DualSense. |
| Lanceur (`lanceur/`) | 0.1.0, utilisable | Profils, douze gardes avant chaque lancement, copie des sauvegardes par profil, suivi du préchauffage des shaders, bilans en vraies images/s, diagnostic du PC en lecture seule. Aucun code réseau, jamais en administrateur, interface en anglais avec traduction française. |
| Expérimental ou coupé par défaut | Coupé | Mods (`LARP_MODS=1`), Frame Warp, DLAA Series S, les demandes de fusion vodka portées, les 17 nouveaux réglages de la 0.5.3. Chacun reste coupé tant qu'une mesure en jeu ne le justifie pas. |

## Ce que JLVI ajoute à vodka

Base vodka v0.5.5, avec v0.6.0, v0.6.1 et v0.6.3 fusionnées. Le [journal des changements](CHANGELOG.md) cite la source de chaque modification.

- **Pertes de la carte corrigées** : budget de boucles par invocation (d'après larpcity PR #3007), puis, en 0.5.2, la correction des tuiles du lancer de rayons, trouvée grâce au diagnostic DRED.
- **Instructions de console en natif** : réécriture au chargement des sites SSE4a et autres, réécritures sûres en trois temps, ligne `native:` qui compte les exceptions restantes.
- **Portages de LarpCity** (plus de vingt correctifs), **de MiniXS** (tas de 32 Mio sur carte de 8 Go, Tight Alignment D3D12, budget de streaming ajusté, champ de vision, captures F12), **de larp-amd** (attente des copies avant les mappages de tuiles, journal asynchrone, décodeur BCPack fast-bcpack) et **de Frame Pacing Lab** (correctif de gel `tint_lookup_exit`, réglages du régulateur FSR).
- **Sécurité** : pas de mise à jour automatique, pas de télémétrie, réseau du titre limité à la boucle locale, mods seulement sur demande.

Chaque changement de stratégie est derrière son propre interrupteur, pour être mesuré seul.

## Résultats mesurés

Ce sont **nos propres mesures sur un seul portable**, pas le protocole d'un site de classement. Vos résultats varieront.

- PC : Intel Core i5-12450H, NVIDIA GeForce RTX 4060 Laptop (8 Go), 48 Go de RAM.
- Conditions : limite à 60 images/s, même scène de banc, 4 passages par version. Les « vraies » images sont celles que le jeu rend, sans la génération d'images.

| Version | Dans le monde (vraies images/s) | Cinématique |
|---|---|---|
| Version de référence basée sur larp | 30,66 | 26,23 |
| JLVI 0.5.2 | **35,33** | **31,97** |

Stabilité : JLVI 0.5 perdait la carte dans 8 démarrages sur 16. JLVI 0.5.2 et JLVI 0.5.3 ont chacune tenu **10 démarrages sur 10 sans perte de la carte**, avec une partie de 30 minutes. Mémoire vidéo maximale pendant la validation de la 0.5.3 : environ 6 800 Mio, stable sur la partie. La série de vitesse propre à la 0.5.3 n'est pas terminée.

## Configuration requise

- Windows 10 ou 11 64 bits, compte normal (pas administrateur).
- Un processeur avec AVX2 (les versions publiées visent `x86-64-v3`).
- Une carte Direct3D 12 (Shader Model 6.6, Resource Binding Tier 3) ; DXR pour le lancer de rayons. **Testé : NVIDIA GeForce RTX série 40 (portable).** Les cartes AMD et Intel ne sont pas testées par nous et ne sont pas prises en charge aujourd'hui.
- 8 Go de mémoire vidéo conseillés.
- L'Agility SDK Direct3D 12 1.620.2 à côté de la couche (`scripts\get-runtimes.ps1`).
- De la place pour le cache de shaders, construit sur votre PC : plusieurs Go.

## Démarrage rapide

1. Téléchargez les archives depuis [Releases](https://github.com/Alekesiii/JLVI/releases) : la couche, puis le lanceur en zip ou en programme d'installation Windows (.exe).
2. Vérifiez-les avec `SHA256SUMS.txt` : `Get-FileHash -Algorithm SHA256 .\<fichier>` doit donner la même empreinte.
3. Décompressez la couche dans un dossier à vous, hors du dossier du jeu.
4. Démarrez le lanceur : il examine votre PC (lecture seule) et propose une configuration ; indiquez votre propre dossier du jeu, acquis légalement.
5. Première partie : le cache de shaders se remplit pendant que vous jouez, le premier démarrage est donc long et saccadé. Le lanceur suit ce préchauffage.

Le lanceur ne modifie jamais les fichiers du jeu, ne demande jamais les droits d'administrateur et n'a aucun accès réseau. Vos vraies sauvegardes ne sont jamais données au jeu : chaque profil joue sur sa propre copie vérifiée.

## Compiler depuis les sources

Rust par rustup (1.98.1, fixé par `rust-toolchain.toml`), Visual Studio Build Tools (C++ x64, Windows SDK) et DXC x64.

```powershell
# couche, à la racine
cargo build -p larp
.\scripts\build-release.ps1
# lanceur
cd lanceur
cargo build --workspace
```

## Tests

- Couche : `cargo test --workspace` (plus de 1 300 tests Rust).
- Lanceur : `cargo test` dans `lanceur/` (plus de 800 tests Rust) et `outils\tester-tout.ps1` (tests d'acceptation, contrôles de sécurité et de confidentialité).

## Organisation du dépôt

La racine contient la couche (`apps/`, `crates/`, `shaders/`, `scripts/`, `third-party/`) ; `lanceur/` contient le lanceur.

## Crédits et licences

Merci à vodka (skuza-oss/vodka), larp et la communauté LarpCity, larp (CNF build), VIctory, XCL, MiniXS (Androtim/MiniXS), larp-amd (iceboerg00/larp-amd), Frame Pacing Lab (Dimi42FR/frame-pacing-lab), Darner (TrustNo1) et à tous les projets cités dans [README.md](README.md#credits-and-licenses). JLVI est sous licence **GPL-3.0-or-later** ; chaque partie tierce garde sa licence.

## Signaler un problème

Ouvrez un ticket sur [GitHub](https://github.com/Alekesiii/JLVI/issues) avec les versions, votre processeur, votre carte et son pilote. Joignez le journal produit par le bouton **Copier une version assainie** du lanceur (page Journal), qui remplace votre dossier de profil Windows, votre nom d'utilisateur et le nom du PC ; relisez-le avant de l'envoyer. Ne joignez jamais de fichiers du jeu, de sauvegardes ni de caches.
