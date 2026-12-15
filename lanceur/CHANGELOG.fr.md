# Journal des changements du lanceur JLVI

Version anglaise : [CHANGELOG.md](CHANGELOG.md).

## 0.4.0

Fonctions reprises du lanceur de **vodka-rdna** (`VGLALALA/vodka-rdna`, GPL-3.0), versions v1.4.1-pre.1 et
v1.4.1-pre.2 (commit `20b03d55a`), adaptées aux règles de JLVI : rien n'est écrit sans un clic, rien ne demande les
droits d'administrateur, rien n'est téléchargé, et le lanceur ne parle toujours qu'à son propre dépôt GitHub.

- **Qualité graphique selon le matériel** (page Machine) : Basse, Moyenne, Haute et Ultra, proposées d'après la mémoire
  vidéo et la mémoire vive lues sur ce PC (seuils de vodka-rdna : 8 Go / 16 Go pour Moyenne, 12 Go / 16 Go pour Haute,
  16 Go / 32 Go pour Ultra), avec une explication claire. Une qualité au-dessus du PC ne s'applique qu'avec la case
  « Forcer » et son avertissement. Une qualité ne pose que la définition, l'échelle de rendu et le détail des textures
  du profil choisi ; la génération d'images, la mise à l'échelle et la limite à 60 images par seconde restent celles
  du profil. D'après les préréglages selon le matériel de vodka-rdna (`presets.rs`).
- **Mode diagnostic** (page Diagnostic, et `mode_diagnostic` dans Paramètres), éteint par défaut : la couche reçoit
  `LARP_DIAGNOSTIC=1`, et écrit son journal des plantages (`LARP_CRASH_LOG`) et ses vidages mémoire
  (`LARP_CRASH_DUMP_DIR`) dans `journaux\diagnostic\<profil>`. Chaque variable n'est posée qu'à une couche qui la lit.
  La page Jouer montre « Mode diagnostic actif » pendant la partie. D'après le Diagnostic Mode de vodka-rdna.
- **Préparer un rapport** (page Diagnostic) : un zip des journaux assainis (aucun chemin personnel, nom d'utilisateur,
  nom du PC ni adresse électronique), du bilan des parties et d'un relevé non personnel du matériel, enregistré dans le
  dossier choisi. Rien n'est envoyé. Les vidages mémoire sont exclus (ils peuvent contenir des données personnelles).
  Le zip est écrit sans bibliothèque de plus. D'après le « Zip Logs for a Report » de vodka-rdna (`report.rs`).
- **Onglet Mods** : liste les fichiers `.dll` et `.asi` du dossier de mods du profil (`<racine>\mods\<profil>`, un
  sous-dossier par mod), chacun activé un par un après un avertissement clair (code tiers, jamais en ligne, à tes
  risques). La prise en charge est allumée par défaut avec zéro mod : le dossier est créé vide et rien n'est chargé tant
  qu'un fichier n'est pas activé. La liste va à la couche par `LARP_SCRIPT_HOOKS` (chemins complets séparés par `;`),
  seulement pour une couche qui la lit ; `LARP_NO_MODS=1` reste posée. Un `LARP_SCRIPT_HOOKS` écrit à la main dans un
  profil est du code tiers (`code_tiers`). D'après le gestionnaire « Mods & Script Hooks » de vodka-rdna (`mods.rs`).
- **Variables d'environnement personnalisées** : l'éditeur de la page Paramètres existait déjà (avec le refus des
  variables système et réservées comme `PATH`) ; il gagne des préréglages de diagnostic d'un clic (`LARP_LOG`,
  `LARP_D3D12_DRED`, `LARP_D3D12_DEBUG`). D'après les préréglages de variables de vodka-rdna (#82).
- **Vérifications du PC** (page Diagnostic), en lecture seule : le type du disque du cache (NVMe, SSD SATA, disque dur,
  avec un conseil pour un disque dur) et l'exclusion du dossier du cache de l'analyse en temps réel de Microsoft
  Defender. JLVI vérifie et explique comment ajouter l'exclusion soi-même ; il ne l'applique jamais (il faudrait les
  droits d'administrateur). D'après les vérifications « PC Setup » de vodka-rdna (`pcsetup.rs`).
- **Schémas de touches** (page Touches) : schémas à pied « Classique » et « Standard » d'un clic, à côté de l'adaptation
  AZERTY. D'après les préréglages de touches de vodka-rdna (#81).

Non repris de vodka-rdna : la synchronisation automatique des shaders de remplacement depuis un autre dépôt (JLVI ne se
connecte qu'à son propre dépôt), et l'exclusion automatique de Defender (il faudrait les droits d'administrateur).
