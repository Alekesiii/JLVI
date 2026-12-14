# Valider les maquettes du lanceur JLVI (tâche T05)

[English](VALIDATION.md) · **Français**

> Traduction française. La version de référence est [VALIDATION.md](VALIDATION.md), en anglais.

Ces maquettes sont **statiques** : rien n'est relié, aucun bouton n'agit. Seuls les boutons « États » du bandeau en
pointillés, au-dessus de chaque fenêtre, changent ce qui est affiché. Les données sont des exemples. Deux valeurs
sont réelles : le début de l'empreinte de G7 keep (`9914372c572606bd`) et le bilan de la partie du 10/12/2026 à
12:51 (24,46 vraies images/s ; médiane 25,1 ; le plus lent 12,7). Le dossier du jeu est masqué exprès : il apparaît
comme `‹dossier du jeu›`.

## 1. Ouvrir

Double-clic sur `maquettes\index.html` : la page s'ouvre dans Edge. Il n'y a rien à installer ni à compiler, et aucun
accès à Internet. On passe d'un écran à l'autre par les onglets de la fenêtre, ou par le sommaire.

## 2. Régler les trois tailles

Sur l'écran 2560x1440, il faut regarder chaque écran à 100 %, 125 % et 150 %.

- **Méthode exacte** : Paramètres de Windows, Système, Écran, Échelle : 100 %, puis 125 %, puis 150 %. Dans Edge,
  remets le zoom à 100 % avec `Ctrl+0`.
- **Méthode rapide**, sans toucher à Windows : utilise le zoom d'Edge (`Ctrl` et `+`, `Ctrl` et `-`).
  - Windows à 100 % : zoom d'Edge à 100 %, 125 % et 150 %.
  - Windows à 150 % : zoom d'Edge à 67 % (soit 100 %), 80 % (soit 120 %, le plus proche de 125 %) et 100 % (soit
    150 %).

Pour vérifier aussi la taille minimale de la fenêtre (1040x700), rétrécis la fenêtre d'Edge : la mise en page passe
sur une colonne, sans barre de défilement horizontale (sauf à l'intérieur des grands tableaux).

## 3. Ce qu'il faut regarder à chaque taille

Coche ce qui convient, note le reste.

### Partout

- [ ] Le texte se lit sans effort, y compris les petits textes gris (chemins, remarques, codes S1 à S10).
- [ ] Aucun texte coupé, superposé ou qui déborde de la fenêtre ; pas de défilement horizontal de la page.
- [ ] Les trois états se distinguent sans hésiter : **vert** coché (conforme), **ambre** avec triangle
      (avertissement, on peut jouer), **rouge** avec croix (refus, Jouer bloqué). Chaque état a aussi un mot.
- [ ] Tout est en français, avec la typographie française : espace avant « : ; ? », guillemets « », virgule
      décimale (24,46), espace dans les milliers (83 521). Restent en anglais seulement les noms techniques
      (DLSS, SHA-256, `LARP_*`, noms de fichiers) et les lignes brutes de la couche dans l'écran Journal.
- [ ] Aucun nom ni logo de jeu ou d'éditeur. L'outil a l'air d'un outil technique, pas d'un jeu.
- [ ] La barre du bas de la fenêtre rappelle toujours : racine `D:\JLVI`, réseau : GitHub seulement, pour les mises à jour, pas en administrateur.

### Jouer (`jouer.html`)

- [ ] **Prêt à jouer** : on voit d'un coup d'œil le profil, le paquet avec son empreinte « conforme », la copie des
      sauvegardes (« une copie ») et le dossier des vraies sauvegardes protégées, le préréglage, les shaders prêts.
- [ ] La liste des vérifications et le bouton Jouer forment un bloc clair ; la phrase au-dessus du bouton dit
      pourquoi on peut jouer.
- [ ] Le dernier bilan (24,46 vraies images/s) ressort sans écraser le reste.
- [ ] **Refus** : la ligne rouge est la première de la liste, avec sa raison et ses deux actions ; le bouton Jouer est
      grisé ; la confirmation « Jouer quand même » dit bien ce qu'on risque. Les six « autres refus » sont lisibles.
- [ ] **Partie en cours** : le bandeau dit que fermer JLVI ne ferme pas le jeu ; « Arrêter le jeu… » est en rouge,
      avec une confirmation qui parle de la progression perdue.
- [ ] **Essai à blanc** : la commande, le dossier de travail et les 12 variables se lisent ; on comprend que rien
      n'a été lancé.
- [ ] **Administrateur** : le refus est sans ambiguïté, et dit comment relancer.

### Profils (`profils.html`)

- [ ] La fiche montre bien que le paquet est **en lecture seule**, que le jeu ne voit **que la copie**, et que la source
      est **protégée** et inchangée.
- [ ] Le témoin « modifié en jeu (F10) » et le bouton « Réappliquer » sont visibles sans être alarmants.
- [ ] **Nouveau profil** : les étapes se suivent ; la barre de copie, le dossier `.partiel` et le contrôle de la
      source sont compréhensibles.
- [ ] **Dossier refusé** : on comprend pourquoi la jonction est refusée, et quoi faire à la place.

### Shaders (`shaders.html`)

- [ ] Le tableau des profils se lit d'une ligne à l'autre ; H6 keep et VODKA ressortent en rouge.
- [ ] L'explication du changement de pilote est claire, et dit que l'ancien dossier n'est pas supprimé.
- [ ] **Préparation** : étape, pourcentage, nombre, temps écoulé et restant, bouton Arrêter, rappel « CPU à fond ».
- [ ] **Suppression** : la confirmation montre le dossier, la taille, et le bouton dit ce qu'il supprime.

### Bilans (`bilans.html`)

- [ ] Le bilan reprend exactement les chiffres réels de la partie du 10/12 à 12:51.
- [ ] Le tableau de `parties.csv` reste lisible ; la partie grisée « non prêts » et la ligne « réelle » se repèrent.
- [ ] La comparaison dit honnêtement qu'une seule partie ne suffit pas à conclure.

### Journal (`journal.html`)

- [ ] L'en-tête en français (profil, empreinte, variables, ligne de commande) se distingue des lignes brutes.
- [ ] **Plantage** : la ligne d'erreur ressort en rouge, et le diagnostic en français donne la marche à suivre sans
      que JLVI lance quoi que ce soit.
- [ ] **Actions du lanceur** et **copie assainie** : on voit les refus et les remplacements `<UTILISATEUR>`, `<PC>`,
      `<DOSSIER_DU_JEU>`.

### Diagnostic (`diagnostic.html`)

- [ ] Le titre « rien n'est modifié sur ton PC » est bien visible ; chaque valeur dit où elle a été lue.
- [ ] La commande `nv-profile --mb 2048` est présentée comme une action **à faire soi-même**.

### À propos (`a-propos.html`)

- [ ] La version, la licence et l'empreinte complète de `jlvi-lanceur.exe` sont lisibles ; les longues empreintes
      passent à la ligne sans déborder.
- [ ] Les deux boutons (page des versions, vérification d'un fichier) disent clairement que JLVI ne télécharge rien.

## 4. Points à trancher

1. **Tutoiement** : les textes tutoient, comme le cahier (« branche le secteur », « ferme-le »). À garder ?
2. **Codes S1 à S10** en gris à droite des vérifications : utiles pour faire le lien avec le cahier, ou à retirer ?
3. **Deux colonnes** sur l'écran Jouer quand la fenêtre est large (réglages à gauche, vérifications et Jouer à
   droite), une seule en dessous d'environ 1100 px : cela convient-il ?
4. **Polices** : Bahnschrift pour les titres et les chiffres, Segoe UI pour le texte, Cascadia Mono ou Consolas pour
   les chemins. Toutes sont déjà dans Windows.
5. **Lignes brutes en anglais** dans le journal : le cahier les garde telles quelles, avec une explication en français
   à côté. À confirmer.

## 5. Ce qui a déjà été vérifié par l'agent

- Aucune adresse `http` ni `https`, aucune ressource distante : une seule feuille de style locale, aucune police ni
  image chargée, aucun script externe. Le seul JavaScript, en ligne, bascule les états ; sans lui, tous les états
  s'affichent l'un sous l'autre.
- Les huit pages HTML sont bien formées (balises fermées, aucun bloc dans un paragraphe), en `lang="fr"` et UTF-8.
- Typographie française appliquée et contrôlée par script ; mots anglais visibles recherchés : seuls restent des
  noms techniques et les lignes brutes de la couche.
- Captures faites à 150 % (1707 px de large), à 100 % (2560 px) et à 1040 px : pas de débordement constaté.
