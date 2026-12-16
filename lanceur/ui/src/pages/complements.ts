// Compléments des pages (commandes Rust de jlvi-ui/src/commandes_partie.rs et commandes_gestion.rs) : arrêt du jeu
// et dernier bloc de 5 s (Jouer), préparation des shaders et suppression du cache (Shaders), comparaison de deux
// profils (Bilans), journal de partie en direct et copie assainie (Journal), nouveau profil et import (Profils).
//
// Chaque page n'appelle qu'une ou deux fonctions de ce fichier, qui construisent leur partie avec les composants de
// toute la fenêtre (../dom.ts, icônes SVG de ../icones.ts) et ses classes : panneaux, barres d'outils, fiches, console,
// boîtes de dialogue. Les textes viennent de fr.json (commande textes_complements, clés listées dans
// commandes_gestion.rs), les nombres et les chemins sont déjà mis en forme par Rust. Hors assistant de création, aucun chemin ni numéro de
// processus n'est envoyé à Rust : seulement un nom de profil, un nom de journal, le contenu d'un fichier de profil
// choisi, et le dossier montré à la confirmation.

import { allerA } from "../coquille.js";
import { type Enfant, type Ton, ajouter, bouton, cellule, chemin, el, encadre, erreurBloc, etiquette } from "../dom.js";
import { appeler, attente, messageErreur, t, tAvec } from "./commun.js";
import { choisirProfil, listerProfils } from "./lanceur.js";
import type { ProfilVue, EtatPartie, LigneVue, ListeProfils } from "./lanceur.js";
import { confirmer } from "./vues-lanceur.js";
import { boutonImportSauvegardes } from "./import-sauvegardes.js";

/** Attente entre la demande de fermeture et l'arrêt forcé (commandes_partie::DELAI_FERMETURE). */
const DELAI_FERMETURE_S = 15;
/** Relecture du journal en direct, en millisecondes. */
const RELECTURE_JOURNAL_MS = 5000;
/** Lignes du journal en direct gardées à l'écran. */
const LIGNES_AFFICHEES_MAX = 1000;
/** Taille maximale d'un fichier de profil importé (nouveaux_profils::TAILLE_IMPORT_MAX). */
const TAILLE_IMPORT_MAX = 256 * 1024;

/** Encadré d'un message, avec son ton. */
function message(ton: Ton, texte: string): HTMLElement {
  return encadre(ton, null, el("p", null, texte));
}

/** Montre `contenu` dans une zone de résultat, séparée de ce qui la précède (classe section). */
function remplir(zone: HTMLElement, ...contenu: readonly Enfant[]): void {
  zone.className = "section";
  zone.replaceChildren();
  ajouter(zone, ...contenu);
}

/** Liste déroulante. */
function liste(id: string, options: readonly { valeur: string; texte: string }[]): HTMLSelectElement {
  const choix = el("select", { id });
  for (const option of options) {
    choix.append(el("option", { value: option.valeur }, option.texte));
  }
  return choix;
}

/**
 * Boîte de dialogue modale (classe boite, comme la confirmation de la fenêtre) : un titre, un contenu, puis les
 * boutons Annuler et `principal`. Rend la fonction qui la ferme.
 */
function dialogue(titre: string, contenu: readonly Enfant[], principal: HTMLButtonElement | null): () => void {
  const boite = el("dialog", "boite");
  const fermer = (): void => {
    boite.close();
    boite.remove();
  };
  const annuler = bouton(t("commun.annuler"), fermer);
  boite.append(el("h3", null, titre));
  ajouter(boite, ...contenu, el("div", "actions", annuler, principal));
  boite.addEventListener("cancel", (evenement) => {
    evenement.preventDefault();
    fermer();
  });
  document.body.append(boite);
  boite.showModal();
  annuler.focus();
  return fermer;
}

// ----- Jouer : partie en cours ------------------------------------------------------------------------------------

/** Réponse de arreter_jeu. */
interface ArretVue {
  texte: string;
  forcee: boolean;
  deja_termine: boolean;
}

/** Réponse de dernier_bloc_partie. */
interface DernierBlocVue {
  texte: string;
  ips: string | null;
  objets: string | null;
}

/** État gardé entre deux relectures de la page Jouer (elle redessine la partie toutes les 5 s). */
const arret = {
  enCours: false,
  /** Début (secondes depuis 1970) de la partie arrêtée, et ce que l'arrêt a dit. */
  partie: null as number | null,
  texte: null as string | null,
  ton: "info" as Ton,
  dernierBloc: null as string | null,
  /** Zone de suivi affichée en dernier, où l'issue de l'arrêt s'écrit sans attendre la relecture. */
  zone: null as HTMLElement | null,
};

/** Bouton « Arrêter le jeu… », à droite du bandeau de la partie en cours ; rien tant que le jeu n'est pas lancé. */
export function boutonArreterJeu(partie: EtatPartie): HTMLButtonElement | null {
  if (partie.pid === null) {
    return null;
  }
  const b = bouton(t("partie.bouton_arreter"), () => void arreterLeJeu(partie), "btn btn-danger", "arreter");
  b.id = "arreter-jeu";
  b.disabled = arret.enCours;
  return b;
}

/** Dernier bloc de 5 s et suivi de l'arrêt, dans le bandeau de la partie en cours. */
export function actionsPartieEnCours(partie: EtatPartie): HTMLElement {
  if (arret.partie !== null && arret.partie !== partie.debut_unix) {
    arret.partie = null;
    arret.texte = null;
    arret.dernierBloc = null;
  }
  const ligneBloc = el("p", null, arret.dernierBloc ?? t("partie.dernier_bloc_attente"));
  const zone = el("div", { "aria-live": "polite" }, ligneBloc);
  arret.zone = zone;
  if (partie.pid !== null) {
    void appeler<DernierBlocVue | null>("dernier_bloc_partie")
      .then((vue) => {
        if (vue !== null) {
          arret.dernierBloc = vue.texte;
          ligneBloc.textContent = vue.texte;
        }
      })
      .catch(() => undefined);
  }
  if (arret.enCours) {
    zone.append(enCoursArret());
  }
  const fin = dernierArret(partie);
  if (fin !== null) {
    zone.append(fin);
  }
  return zone;
}

/** Ce que l'arrêt de cette partie a dit, à garder sous son résultat ; null si elle n'a pas été arrêtée ici. */
export function dernierArret(partie: EtatPartie): HTMLElement | null {
  if (arret.texte === null || arret.partie !== partie.debut_unix) {
    return null;
  }
  return message(arret.ton, arret.texte);
}

function enCoursArret(): HTMLElement {
  return el("p", { classe: "sous", role: "status" }, tAvec("partie.arret.en_cours", { secondes: DELAI_FERMETURE_S }));
}

async function arreterLeJeu(partie: EtatPartie): Promise<void> {
  const accord = await confirmer(
    t("confirmation.arreter_jeu.titre"),
    tAvec("partie.arret.confirmation", { secondes: DELAI_FERMETURE_S }),
    t("confirmation.arreter_jeu.bouton"),
  );
  if (!accord || arret.enCours) {
    return;
  }
  arret.enCours = true;
  arret.partie = partie.debut_unix;
  arret.texte = null;
  document.getElementById("arreter-jeu")?.setAttribute("disabled", "");
  arret.zone?.append(enCoursArret());
  try {
    const vue = await appeler<ArretVue>("arreter_jeu");
    arret.texte = vue.texte;
    arret.ton = vue.forcee ? "avert" : "ok";
  } catch (erreur: unknown) {
    arret.texte = messageErreur(erreur);
    arret.ton = "refus";
  } finally {
    arret.enCours = false;
  }
  if (arret.zone?.isConnected === true) {
    arret.zone.querySelector('[role="status"]')?.remove();
    arret.zone.append(message(arret.ton, arret.texte));
  }
}

// ----- Shaders : préparation et suppression du cache -------------------------------------------------------------

/** Réponse de preparer_shaders. */
interface PreparationVue {
  profil: string;
  lignes: LigneVue[];
  code: number;
  rien_a_preparer: boolean;
}

/** Réponse de examiner_cache_shaders. */
interface ExamenCacheVue {
  profil: string;
  dossier: string;
  a_supprimer: boolean;
  taille_go: string;
  fichiers: string;
  detail: string;
  confirmation: string | null;
}

/** Réponse de supprimer_cache_shaders. */
interface SuppressionVue {
  texte: string;
  dossier: string;
}

/** Panneau « préparer les shaders d'un profil, ou supprimer son cache après confirmation ». */
export function sectionShaders(): HTMLElement {
  const resultat = el("div", { "aria-live": "polite" });
  const outils = el("div", "barre-outils");
  const panneau = el(
    "section",
    "panneau section",
    el("div", "panneau-tete", el("h2", null, t("shaders.outils.titre"))),
    outils,
    el("p", "sous texte-court", t("shaders.cache.aide")),
    resultat,
  );
  void appeler<ListeProfils>("lister_profils")
    .then((profils) => {
      if (profils.profils.length === 0) {
        return;
      }
      const choix = liste(
        "shaders-profil",
        profils.profils.map((profil) => ({ valeur: profil.nom, texte: `${profil.nom} — ${profil.libelle}` })),
      );
      const preparer = bouton(t("shaders.bouton_preparer"), () => void preparerShaders(choix.value, resultat), "btn", "chauffe");
      preparer.id = "preparer-shaders";
      const supprimer = bouton(t("shaders.cache.bouton"), () => void supprimerCache(choix.value, resultat), "btn btn-danger");
      supprimer.id = "supprimer-cache";
      outils.append(el("label", { for: "shaders-profil" }, t("jouer.profil")), choix, preparer, supprimer);
    })
    .catch((erreur: unknown) => resultat.replaceChildren(erreurBloc(messageErreur(erreur))));
  return panneau;
}

async function preparerShaders(profil: string, resultat: HTMLElement): Promise<void> {
  resultat.replaceChildren(attente());
  try {
    const vue = await appeler<PreparationVue>("preparer_shaders", { profil });
    const titre = tAvec("shaders.preparation.titre", { profil: vue.profil });
    remplir(
      resultat,
      encadre(
        vue.rien_a_preparer ? "ok" : "avert",
        titre,
        ...vue.lignes.filter((ligne) => ligne.texte !== titre).map((ligne) => el("p", null, ligne.texte)),
      ),
    );
  } catch (erreur: unknown) {
    resultat.replaceChildren(erreurBloc(messageErreur(erreur)));
  }
}

async function supprimerCache(profil: string, resultat: HTMLElement): Promise<void> {
  resultat.replaceChildren(attente());
  let examen: ExamenCacheVue;
  try {
    examen = await appeler<ExamenCacheVue>("examiner_cache_shaders", { profil });
  } catch (erreur: unknown) {
    resultat.replaceChildren(erreurBloc(messageErreur(erreur)));
    return;
  }
  remplir(resultat, message("info", examen.detail));
  if (!examen.a_supprimer || examen.confirmation === null) {
    return;
  }
  const accord = await confirmer(
    t("confirmation.supprimer_cache.titre"),
    examen.confirmation,
    t("confirmation.supprimer_cache.bouton"),
  );
  if (!accord) {
    return;
  }
  resultat.replaceChildren(attente());
  try {
    const fait = await appeler<SuppressionVue>("supprimer_cache_shaders", { profil, dossier: examen.dossier });
    remplir(resultat, message("ok", fait.texte));
  } catch (erreur: unknown) {
    resultat.replaceChildren(erreurBloc(messageErreur(erreur)));
  }
}

// ----- Bilans : comparer deux profils ----------------------------------------------------------------------------

/** Un profil d'une comparaison. */
interface ResumeVue {
  profil: string;
  parties: number;
  ecartees: number;
  vraies_ips: string;
  tenue: string;
}

/** Réponse de comparer_profils. */
interface ComparaisonVue {
  fichier: string;
  present: boolean;
  profils: string[];
  prereglages: { identifiant: string; nom: string }[];
  resultat: { a: ResumeVue; b: ResumeVue; verdict: string; suffisant: boolean } | null;
}

/** Libellé de la vue « Comparer deux profils » dans le groupe à bascule de la page Bilans. */
export function libelleVueComparaison(): string {
  return t("bilans.comparaison.vue");
}

/** Vue « Comparer deux profils » de la page Bilans, d'après parties.csv. */
export function vueComparaison(): HTMLElement {
  const zone = el("div", { "aria-live": "polite" }, attente());
  void appeler<ComparaisonVue>("comparer_profils", {})
    .then((vue) => dessinerComparaison(zone, vue))
    .catch((erreur: unknown) => zone.replaceChildren(erreurBloc(messageErreur(erreur))));
  return el("div", null, el("p", "sous texte-court", t("bilans.comparer_profils")), zone);
}

function dessinerComparaison(zone: HTMLElement, vue: ComparaisonVue): void {
  if (vue.profils.length < 2) {
    zone.replaceChildren(el("div", "section", message("info", t("bilans.comparaison.trop_peu_profils"))));
    return;
  }
  const options = vue.profils.map((profil) => ({ valeur: profil, texte: profil }));
  const a = liste("comparaison-a", options);
  const b = liste("comparaison-b", options);
  b.selectedIndex = 1;
  const prereglage = liste("comparaison-prereglage", [
    { valeur: "", texte: t("bilans.comparaison.tous") },
    ...vue.prereglages.map((choix) => ({ valeur: choix.identifiant, texte: choix.nom })),
  ]);
  const resultat = el("div");
  const comparer = async (): Promise<void> => {
    try {
      const parametres: Record<string, string> = { a: a.value, b: b.value };
      if (prereglage.value !== "") {
        parametres["prereglage"] = prereglage.value;
      }
      const lu = await appeler<ComparaisonVue>("comparer_profils", parametres);
      resultat.replaceChildren(...tableauComparaison(lu));
    } catch (erreur: unknown) {
      resultat.replaceChildren(erreurBloc(messageErreur(erreur)));
    }
  };
  for (const choix of [a, b, prereglage]) {
    choix.addEventListener("change", () => void comparer());
  }
  zone.replaceChildren(
    el(
      "div",
      "barre-outils section",
      el("label", { for: "comparaison-a" }, t("bilans.comparaison.comparer")),
      a,
      el("label", { for: "comparaison-b" }, t("bilans.comparaison.avec")),
      b,
      el("label", { for: "comparaison-prereglage" }, t("bilans.comparaison.prereglage")),
      prereglage,
    ),
    resultat,
  );
  void comparer();
}

function tableauComparaison(vue: ComparaisonVue): HTMLElement[] {
  const r = vue.resultat;
  if (r === null) {
    return [];
  }
  const ligne = (profil: ResumeVue): HTMLElement =>
    el(
      "tr",
      null,
      cellule(profil.profil),
      cellule(String(profil.parties), "n"),
      cellule(String(profil.ecartees), "n"),
      cellule(profil.vraies_ips === "—" ? "" : profil.vraies_ips, "n"),
      cellule(profil.tenue === "—" ? "" : profil.tenue, "n"),
    );
  const colonne = (cle: string, classe: string): HTMLElement => el("th", { scope: "col", classe }, t(cle));
  return [
    el(
      "div",
      "defile",
      el(
        "table",
        null,
        el("caption", null, t("bilans.comparaison.regle")),
        el(
          "thead",
          null,
          el(
            "tr",
            null,
            colonne("bilans.comparaison.colonne_profil", ""),
            colonne("bilans.comparaison.colonne_parties", "n"),
            colonne("bilans.comparaison.colonne_ecartees", "n"),
            colonne("bilans.comparaison.colonne_vraies_ips", "n"),
            colonne("bilans.comparaison.colonne_tenue", "n"),
          ),
        ),
        el("tbody", null, ligne(r.a), ligne(r.b)),
      ),
    ),
    el("div", "section", message(r.suffisant ? "info" : "avert", r.verdict)),
  ];
}

// ----- Journal : partie en direct et copie assainie --------------------------------------------------------------

/** Réponse de suivre_journal. */
interface SuiteJournalVue {
  dossier: string;
  journal: string | null;
  en_cours: boolean;
  lignes: string[];
  debut_coupe: boolean;
  reprise: boolean;
  lignes_sautees: number;
  reste: number;
}

/** Réponse de copie_assainie. */
interface CopieAssainieVue {
  fichier: string;
  message: string;
  remplacements: string;
  coupee: string | null;
  texte: string | null;
}

const direct = {
  minuterie: undefined as number | undefined,
  suivre: true,
  journal: null as string | null,
  console: null as HTMLOListElement | null,
  infos: null as HTMLElement | null,
  /** Numéro de la prochaine ligne affichée ; null si le début du journal n'a pas été lu. */
  numero: null as number | null,
  enCours: false,
};

/** Panneau du journal de la partie (en cours, sinon la plus récente), relu en direct : seule la suite est lue. */
export function sectionJournalDirect(): HTMLElement {
  quitterJournalDirect();
  const lignesConsole = el("ol");
  const infos = el("div", { "aria-live": "polite" });
  const assainie = el("div", { "aria-live": "polite" });
  direct.console = lignesConsole;
  direct.infos = infos;
  direct.journal = null;
  const caseSuivre = el("input", { type: "checkbox", id: "suivre-journal" });
  caseSuivre.checked = direct.suivre;
  caseSuivre.addEventListener("change", () => {
    direct.suivre = caseSuivre.checked;
    if (direct.suivre) {
      void lireLaSuite(false);
    }
  });
  const copier = bouton(t("journal.copie_assainie"), () => void copieAssainie(assainie), "btn", "page");
  copier.id = "copie-assainie";
  const panneau = el(
    "section",
    "panneau section",
    el("div", "panneau-tete", el("h2", null, t("journal.direct.titre"))),
    el(
      "div",
      "barre-outils",
      el("label", { classe: "option", for: "suivre-journal" }, caseSuivre, t("journal.direct.suivre")),
      copier,
    ),
    infos,
    el("div", "console", lignesConsole),
    el("p", "sous", t("journal.direct.aide")),
    assainie,
  );
  void lireLaSuite(true);
  direct.minuterie = window.setInterval(() => {
    if (direct.suivre && !document.hidden) {
      void lireLaSuite(false);
    }
  }, RELECTURE_JOURNAL_MS);
  return panneau;
}

/** Arrête les relectures (page quittée). */
export function quitterJournalDirect(): void {
  if (direct.minuterie !== undefined) {
    window.clearInterval(direct.minuterie);
    direct.minuterie = undefined;
  }
  direct.console = null;
  direct.infos = null;
}

async function lireLaSuite(debut: boolean): Promise<void> {
  const lignesConsole = direct.console;
  const infos = direct.infos;
  if (lignesConsole === null || infos === null || direct.enCours) {
    return;
  }
  direct.enCours = true;
  try {
    const suite = await appeler<SuiteJournalVue>("suivre_journal", { debut });
    if (direct.console !== lignesConsole) {
      return;
    }
    if (suite.journal === null) {
      infos.replaceChildren(el("p", "sous", tAvec("journal.direct.aucun", { dossier: suite.dossier })));
      return;
    }
    if (debut || suite.journal !== direct.journal || suite.reprise) {
      lignesConsole.replaceChildren();
      direct.numero = suite.debut_coupe || suite.reprise ? null : 1;
    }
    direct.journal = suite.journal;
    const notes: HTMLElement[] = [el("p", "sous", tAvec("journal.direct.journal", { journal: suite.journal }))];
    if (suite.debut_coupe) {
      notes.push(el("p", "sous", t("journal.direct.debut_coupe")));
    }
    if (suite.reprise) {
      notes.push(el("p", "sous", t("journal.direct.reprise")));
    }
    if (suite.lignes_sautees > 0) {
      notes.push(el("p", "sous", tAvec("journal.direct.lignes_sautees", { nombre: suite.lignes_sautees })));
      direct.numero = null;
    }
    infos.replaceChildren(...notes);
    for (const ligne of suite.lignes) {
      const numero = direct.numero === null ? "" : String(direct.numero++);
      lignesConsole.append(el("li", null, el("span", "num", numero), el("span", "txt", ligne)));
    }
    while (lignesConsole.childElementCount > LIGNES_AFFICHEES_MAX) {
      lignesConsole.firstElementChild?.remove();
    }
  } catch (erreur: unknown) {
    infos.replaceChildren(erreurBloc(messageErreur(erreur)));
  } finally {
    direct.enCours = false;
  }
}

async function copieAssainie(zone: HTMLElement): Promise<void> {
  const journal = direct.journal;
  if (journal === null) {
    return;
  }
  zone.replaceChildren(attente());
  try {
    const copie = await appeler<CopieAssainieVue>("copie_assainie", { journal });
    const contenu: HTMLElement[] = [
      el("p", null, copie.message),
      el("p", null, copie.remplacements),
      el("p", "sous", t("journal.assainie.aide")),
    ];
    if (copie.coupee !== null) {
      contenu.push(el("p", "sous", copie.coupee));
    }
    const texte = copie.texte;
    if (texte === null) {
      contenu.push(el("p", "sous", t("journal.assainie.trop_longue")));
    } else {
      const retour = el("p", { classe: "sous", role: "status" });
      contenu.push(
        el(
          "div",
          "actions",
          bouton(t("commun.copier"), () => {
            void navigator.clipboard
              .writeText(texte)
              .then(() => retour.replaceChildren(t("commun.copie_faite")))
              .catch((erreur: unknown) => retour.replaceChildren(messageErreur(erreur)));
          }),
        ),
        retour,
      );
    }
    remplir(zone, encadre("ok", null, ...contenu));
  } catch (erreur: unknown) {
    remplir(zone, erreurBloc(messageErreur(erreur)));
  }
}

// ----- Profils : nouveau profil et import ------------------------------------------------------------------------

/** Réponse de modeles_de_profil. */
interface ModelesVue {
  modeles: { identifiant: string; libelle: string }[];
  aide: string;
}

/** Réponse de creer_profil et de importer_profil. */
interface ProfilCreeVue {
  profil: string;
  fichier: string;
  message: string;
}

/** Réponse de examiner_import_profil. */
interface ExamenImportVue {
  profil: string;
  libelle: string;
  avertissement: string;
  exe: string;
  empreinte: string;
  empreinte_relevee: string | null;
  verdict_empreinte: string | null;
  conforme: boolean | null;
  releve_impossible: string | null;
  refus: string | null;
  confirmation: string;
}

/** Réponse de enregistrer_paquet. */
interface PaquetEnregistreVue {
  profil: string;
  fichiers: number;
  message: string;
}

/**
 * « Enregistrer le paquet… », sous la fiche du paquet d'un profil : confirmation avec le dossier du paquet, puis le
 * nombre d'exe et de DLL relevés, ou le refus (exe qui ne correspond pas au profil, lien dans le paquet…).
 */
export function enregistrementPaquet(profil: string, paquet: string, variables: [string, string][] = []): HTMLElement {
  const resultat = el("div", { "aria-live": "polite" });
  const enregistrer = bouton(
    t("profils.enregistrer_paquet"),
    () => void enregistrerPaquet(profil, paquet, resultat),
    "btn",
    "bouclier",
  );
  enregistrer.id = "enregistrer-paquet";
  const choix = (valeurs: string[]): HTMLSelectElement => {
    const liste = el("select", {});
    for (const valeur of valeurs) liste.append(el("option", {value: valeur}, valeur));
    return liste;
  };
  const sortie = choix(["1080p", "1440p", "2160p", "720p"]);
  const echelle = choix(["0.667", "1", "0.77", "0.58", "0.5"]);
  const moteur = choix(["DLSS", "FSR", "XeSS"]);
  const config = new Map(variables);
  const definir = (liste: HTMLSelectElement, value: string | undefined) => {
    if (!value) return;
    if (!Array.from(liste.options).some(o => o.value === value)) liste.append(el("option",{value},value));
    liste.value=value;
  };
  definir(sortie,config.get("LARP_RESOLUTION"));
  definir(echelle,config.get("LARP_UPSCALER_SCALE"));
  definir(moteur,config.get("LARP_UPSCALER")?.toUpperCase());
  const prediction = el("output", {"aria-live":"polite"});
  const dimensions: Record<string, [number, number]> = {"4k":[3840,2160],"2160p":[3840,2160],"1440p":[2560,1440],"1080p":[1920,1080],"720p":[1280,720]};
  const afficher = () => {
    const taille = dimensions[sortie.value] ?? sortie.value.split("x").map(Number);
    const facteur = Number(echelle.value);
    prediction.textContent = taille.length === 2 && taille.every(Number.isFinite) && facteur > 0
      ? "≈ " + taille.map(v => Math.round(v*facteur/8)*8).join(" × ") + " → " + taille.join(" × ") : "";
  };
  sortie.addEventListener("change",afficher);
  echelle.addEventListener("change",afficher);
  afficher();
  const modules = choix(["DLSS", "FSR", "XeSS", "SDL3"]);
  const appliquer = bouton(t("assistant.apply"), async () => {
    appliquer.disabled = true;
    try {
      await appeler("parametres_modifier_lot", {profil, avance:true, changements:[
        {cle:"variables.LARP_RESOLUTION",saisie:sortie.value},
        {cle:"variables.LARP_UPSCALER",saisie:moteur.value.toLowerCase()},
        {cle:"variables.LARP_UPSCALER_SCALE",saisie:echelle.value},
        ...(["DLSS","FSR","XESS"].map(n => ({cle:"variables.LARP_"+n+"_PATH",saisie:"{paquet}\\"+n.toLowerCase()}))),
      ]});
      resultat.replaceChildren(el("p", null,t("assistant.saved")));
    } catch (e) { resultat.replaceChildren(erreurBloc(messageErreur(e))); }
    finally { appliquer.disabled=false; }
  });
  const installer = bouton(t("assistant.module"), async () => {
    installer.disabled=true;
    resultat.replaceChildren(attente());
    try {
      await appeler("installer_module",{profil,module:modules.value});
      resultat.replaceChildren(el("p",null,t("assistant.installed")));
    } catch(e) { resultat.replaceChildren(erreurBloc(messageErreur(e))); }
    finally { installer.disabled=false; }
  });
  return el("div", null, el("div", "actions", enregistrer), el("p", "sous texte-court", t("profils.paquet.aide")),
    el("div","actions",el("label",null,t("assistant.display"),sortie),el("label",null,"Upscaler",moteur),
    el("label",null,t("assistant.scale"),echelle),prediction,appliquer),el("div","actions",modules,installer),resultat);
}

async function enregistrerPaquet(profil: string, paquet: string, resultat: HTMLElement): Promise<void> {
  const accord = await confirmer(
    tAvec("profils.paquet.confirmation_titre", { profil }),
    tAvec("profils.paquet.confirmation", { profil, paquet }),
    t("profils.paquet.confirmer"),
  );
  if (!accord) {
    return;
  }
  resultat.replaceChildren(attente());
  try {
    const vue = await appeler<PaquetEnregistreVue>("enregistrer_paquet", { profil });
    remplir(resultat, message("ok", vue.message));
  } catch (erreur: unknown) {
    remplir(resultat, erreurBloc(messageErreur(erreur)));
  }
}

interface SourceSauvegardesVue {
  rang: number;
  dossier: string;
  resume: string;
  est_la_source: boolean;
}

interface SourcesSauvegardesVue {
  profil: string;
  sources: SourceSauvegardesVue[];
  message: string;
}

interface SourceChoisieVue {
  profil: string;
  dossier: string;
  message: string;
}

interface ImportSauvegardesVue {
  profil: string;
  lignes: string[];
}

/**
 * Sous la copie des sauvegardes d'un profil (idée du lanceur vodka 0.7.0) : « Importer les sauvegardes… » (copie
 * vérifiée de la source, après confirmation, comme `importer-sauvegardes`) et « Chercher des sauvegardes sur ce PC »
 * (dossiers d'autres lanceurs, en lecture seule, de la sauvegarde la plus récente à la plus ancienne), chacun avec
 * « Prendre comme source ». La page ne rend que le nom du profil, et pour une source son rang et le dossier montré.
 */
export function importSauvegardes(profil: string, source: string, copie: string): HTMLElement {
  const resultat = el("div", { "aria-live": "polite" });
  const liste = el("div", { "aria-live": "polite" });
  const importer = bouton(
    t("profils.sauvegardes.importer"),
    () => void importerSauvegardes(profil, source, copie, resultat),
    "btn",
    "dossier",
  );
  importer.id = "importer-sauvegardes";
  const chercher = bouton(t("profils.sauvegardes.chercher"), () => void chercherSources(profil, liste, resultat), "btn", "essai");
  chercher.id = "chercher-sauvegardes";
  return el(
    "div",
    null,
    el("div", "actions", importer, chercher),
    el("p", "sous texte-court", t("profils.sauvegardes.aide")),
    el("p", "sous texte-court", t("profils.sauvegardes.recherche_aide")),
    liste,
    resultat,
  );
}

async function importerSauvegardes(profil: string, source: string, copie: string, resultat: HTMLElement): Promise<void> {
  const accord = await confirmer(
    tAvec("profils.sauvegardes.confirmation_titre", { profil }),
    tAvec("profils.sauvegardes.confirmation", { source, destination: copie }),
    t("profils.sauvegardes.confirmer"),
  );
  if (!accord) {
    return;
  }
  resultat.replaceChildren(attente());
  try {
    const vue = await appeler<ImportSauvegardesVue>("importer_sauvegardes", { profil });
    remplir(resultat, encadre("ok", null, ...vue.lignes.map((ligne) => el("p", null, ligne))));
  } catch (erreur: unknown) {
    remplir(resultat, erreurBloc(messageErreur(erreur)));
  }
}

async function chercherSources(profil: string, liste: HTMLElement, resultat: HTMLElement): Promise<void> {
  liste.replaceChildren(attente());
  try {
    const vue = await appeler<SourcesSauvegardesVue>("sources_de_sauvegardes", { profil });
    const lignes = vue.sources.map((source) => {
      const action = source.est_la_source
        ? etiquette("info", t("profils.sauvegardes.est_la_source"))
        : bouton(t("profils.sauvegardes.utiliser"), () => void choisirSource(profil, source, resultat), "btn", "ok");
      return el("li", null, chemin(source.dossier), el("p", "sous", source.resume), action);
    });
    remplir(liste, message(vue.sources.length === 0 ? "info" : "neutre", vue.message), lignes.length === 0 ? null : el("ul", "puces", ...lignes));
  } catch (erreur: unknown) {
    remplir(liste, erreurBloc(messageErreur(erreur)));
  }
}

async function choisirSource(profil: string, source: SourceSauvegardesVue, resultat: HTMLElement): Promise<void> {
  resultat.replaceChildren(attente());
  try {
    const vue = await appeler<SourceChoisieVue>("choisir_source_de_sauvegardes", {
      profil,
      rang: source.rang,
      dossier: source.dossier,
    });
    messageProfils = vue.message;
    allerA("profils", { profil: vue.profil });
  } catch (erreur: unknown) {
    remplir(resultat, erreurBloc(messageErreur(erreur)));
  }
}

/** Message gardé après le rechargement de la page Profils (nouveau profil créé ou importé). */
let messageProfils: string | null = null;

/** Boutons « Nouveau profil… », « Importer un profil… » et « Importer mes sauvegardes d'un autre lanceur… »
 *  (import-sauvegardes.ts), à droite du titre de la page Profils. */
export function actionsProfils(): HTMLElement {
  const nouveau = boutonAssistant();
  const copie = bouton(t("assistant.advanced"), () => void formulaireCreation(), "btn");
  nouveau.id = "nouveau-profil";
  const importer = bouton(t("profils.import.bouton"), () => formulaireImport(), "btn", "dossier");
  importer.id = "importer-profil";
  return el("div", "ligne", nouveau, importer, boutonImportSauvegardes(), copie);
}

/** Message du dernier profil créé ou importé, une seule fois, sous le titre ; null sinon. */
export function messageProfilAjoute(): HTMLElement | null {
  if (messageProfils === null) {
    return null;
  }
  const texte = messageProfils;
  messageProfils = null;
  return el("div", "section", message("ok", texte));
}

/** Profil créé ou importé : la boîte se ferme, la page Profils est relue et le montre. */
function profilAjoute(vue: Pick<ProfilCreeVue, "profil" | "message">, fermer: () => void): void {
  fermer();
  messageProfils = vue.message;
  allerA("profils", { profil: vue.profil });
}

/** Ligne d'une fiche : libellé (lié au champ) et valeur. */
function ligneFiche(id: string, libelle: string, champ: HTMLElement): HTMLElement {
  return el("div", "contents", el("dt", null, el("label", { for: id }, libelle)), el("dd", null, champ));
}


export function boutonAssistant(): HTMLButtonElement {
  return bouton(t("assistant.start"), () => void assistant(), "btn btn-primaire", "dossier");
}

export function aideDossiers(): HTMLElement {
  return el("div", "section", el("p", "sous", t("assistant.fix")),
    bouton(t("assistant.repair"), () => void assistant(), "btn", "dossier"),
    bouton(t("onglet.profils"), () => allerA("profils"), "btn", "profils"));
}

export function relierProfil(profil: ProfilVue): HTMLButtonElement {
  return bouton(t("assistant.link"), () => void assistant(profil), "btn btn-primaire", "dossier");
}

async function assistant(existant?: ProfilVue): Promise<void> {
  const nom = el("input", { id: "assistant-nom", type: "text", maxlength: "32", autocomplete: "off" });
  nom.value = existant?.nom ?? "JLVI";
  nom.readOnly = !!existant;
  const retour = el("div", { "aria-live": "polite" });
  const fiche = el("dl", "fiche serree", ligneFiche(nom.id, t("profils.creation.nom"), nom));
  const dossier = (action: string, chemin: string | null = null) =>
    appeler<string | null>("assistant_dossiers", { action, chemin });
  const etapes = [
    ["paquet", t("assistant.paquet"), t("assistant.paquet_hint"), t("assistant.paquet_error")],
    ["jeu", t("assistant.jeu"), t("assistant.jeu_hint"), t("assistant.jeu_error")],
    ["sauvegardes", t("assistant.sauvegardes"), t("assistant.sauvegardes_hint"), t("assistant.sauvegardes_error")],
  ] as const;
  const champs = etapes.map(([cle, titre, aide, erreur]) => {
    const champ = el("input", { id: "assistant-" + cle, type: "text", spellcheck: "false", autocomplete: "off" });
    const info = el("div", { "aria-live": "polite" });
    function indiquer(ok: boolean): void {
      champ.setAttribute("aria-invalid", String(!ok));
      info.replaceChildren(el("p", ok ? "assistant-ok" : "assistant-erreur", ok ? t(cle === "paquet" ? "assistant.found" : "assistant.ok") : erreur));
    }
    const verifier = async (): Promise<string | null> => {
      const brut = champ.value;
      const valeur = brut.trim().replace(/^"(.*)"$/, "$1");
      const lu = valeur ? await dossier(cle, valeur) : null;
      if (champ.value !== brut) return null;
      if (lu) champ.value = lu;
      indiquer(!!lu);
      return lu;
    };
    const choisir = bouton(t("assistant.browse"), () => {
      void dossier("parcourir").then(async (choix) => {
        if (choix) {
          if (cle === "sauvegardes") { frais.checked = false; champ.disabled = false; }
          champ.value = choix;
          await verifier();
        }
      }).catch((e: unknown) => retour.replaceChildren(erreurBloc(messageErreur(e))));
    }, "btn", "dossier");
    champ.addEventListener("input", () => { champ.removeAttribute("aria-invalid"); info.replaceChildren(); });
    champ.addEventListener("change", () => void verifier().catch(() => indiquer(false)));
    fiche.append(ligneFiche(champ.id, titre, el("div", null, el("div", "ligne", champ, choisir), el("p", "sous", aide), info)));
    return { champ, verifier, indiquer };
  });
  const frais = el("input", { type: "checkbox", id: "assistant-frais" });
  frais.checked = !existant;
  const sourceChamp = champs[2]!.champ;
  sourceChamp.disabled = frais.checked;
  frais.addEventListener("change", () => { sourceChamp.disabled = frais.checked; });
  sourceChamp.addEventListener("input", () => { frais.checked = false; });
  fiche.append(ligneFiche(frais.id, t("assistant.fresh"), frais));
  let fermer: () => void = () => undefined;
  async function creer(): Promise<void> {
    if (principal.disabled || !nom.isConnected) return;
    principal.disabled = true;
    retour.replaceChildren();
    try {
      const profil = nom.value.trim();
      if (!existant && !/^[a-zA-Z0-9_-]{1,32}$/.test(profil)) {
        retour.replaceChildren(erreurBloc(t("assistant.name")));
        nom.focus();
        return;
      }
      const [paquet, jeu, source] = await Promise.all(champs.map((c,i) => i === 2 && frais.checked ? dossier("vide") : c.verifier()));
      if (!paquet || !jeu || !source) {
        champs.find((c) => c.champ.getAttribute("aria-invalid") === "true")?.champ.focus();
        return;
      }
      if (source === jeu || source === paquet) {
        champs[2]?.indiquer(false);
        champs[2]?.champ.focus();
        return;
      }
      if (!nom.isConnected) return;
      retour.replaceChildren(attente());
      const nouveau = { nom: profil, libelle: null, paquet, exe: "jlvi.exe", famille: "jlvi", sha256: null,
        source_des_sauvegardes: source, jeu };
      type Compte = { avertissements: string[] };
      // The editor validates all changes before saving a single snapshot. Never register files automatically.
      const compte = existant
        ? await appeler<Compte>("parametres_modifier_lot", {
            profil, avance: true,
            changements: [
              { cle: "paquet.dossier", saisie: paquet },
              { cle: "paquet.exe", saisie: "jlvi.exe" },
              { cle: "paquet.famille", saisie: "jlvi" },
              { cle: "paquet.options_connues", saisie: null },
              { cle: "paquet.dll_attendues", saisie: null },
              { cle: "paquet.sha256_debut", saisie: null },
              { cle: "dossier_de_travail", saisie: null },
              { cle: "jeu", saisie: jeu },
              { cle: "source_des_sauvegardes", saisie: source },
            ],
          })
        : await appeler<Compte>("parametres_creer_profil", { nouveau });
      choisirProfil(profil);
      const compteur = el("output",{});
      retour.replaceChildren(el("p", null, t("assistant.prepare")), compteur);
      const minuterie = window.setInterval(() => {
        void appeler<number|null>("progression_import",{profil}).then(n => {
          if (n !== null) compteur.textContent = (n / 1048576).toFixed(1) + " MiB";
        }).catch(() => undefined);
      },1400);
      try { await appeler("preparer_donnees", { profil }); }
      catch (err) {
        window.clearInterval(minuterie);
        profilAjoute({ profil, message: t("assistant.retry") + " " + messageErreur(err) }, fermer);
        return;
      }
      window.clearInterval(minuterie);
      profilAjoute({ profil, message: [existant ? t("assistant.changed") : t("assistant.next"), ...compte.avertissements].join(" ") }, fermer);
    } catch (e: unknown) {
      retour.replaceChildren(erreurBloc(typeof e === "object" && e && "message" in e ? String(e.message) : messageErreur(e)));
    } finally {
      principal.disabled = false;
    }
  }
  const principal = bouton(existant ? t("assistant.confirm") : t("profils.creation.bouton"), () => void creer(), "btn btn-primaire");
  fermer = dialogue(existant ? t("assistant.link") : t("assistant.start"), [el("p", "sous", existant ? t("assistant.change") : t("assistant.hint")), fiche, retour], principal);
  fiche.closest("dialog")?.classList.add("assistant-jlvi");
  const premier = champs[0];
  void dossier("detecter").then((valeur) => {
    if (premier && valeur && !premier.champ.value) {
      premier.champ.value = valeur;
      premier.indiquer(true);
    }
  }).catch(() => undefined);
  if (existant) {
    for (const [i, valeur] of [existant.paquet, existant.jeu, existant.source].entries()) {
      const c = champs[i];
      if (!c || !valeur) continue;
      void dossier(etapes[i]![0], valeur).then((lu) => {
        if (lu && !c.champ.value) { c.champ.value = lu; c.indiquer(true); }
      }).catch(() => undefined);
    }
    return;
  }
  void listerProfils().then(({ profils }) => {
    let n = 1;
    const noms = new Set(profils.map((p) => p.nom.toUpperCase()));
    while (noms.has(n === 1 ? "JLVI" : "JLVI-" + n)) n++;
    if (nom.value === "JLVI" && n > 1) nom.value = "JLVI-" + n;
  }).catch(() => undefined);
}

async function formulaireCreation(): Promise<void> {
  let modeles: ModelesVue;
  try {
    modeles = await appeler<ModelesVue>("modeles_de_profil");
  } catch (erreur: unknown) {
    dialogue(t("profils.creation.titre"), [erreurBloc(messageErreur(erreur))], null);
    return;
  }
  if (!modeles.modeles.length) { void assistant(); return; }
  const modele = liste(
    "nouveau-modele",
    modeles.modeles.map((choix) => ({ valeur: choix.identifiant, texte: choix.libelle })),
  );
  const nom = el("input", { id: "nouveau-nom", type: "text", maxlength: "32", autocomplete: "off", spellcheck: "false" });
  const libelle = el("input", { id: "nouveau-libelle", type: "text", maxlength: "200", autocomplete: "off" });
  const retour = el("div", { "aria-live": "polite" });
  let fermer: () => void = () => undefined;
  const creer = bouton(
    t("profils.creation.bouton"),
    () =>
      void appeler<ProfilCreeVue>("creer_profil", { modele: modele.value, nom: nom.value, libelle: libelle.value })
        .then((cree) => profilAjoute(cree, fermer))
        .catch((erreur: unknown) => retour.replaceChildren(erreurBloc(messageErreur(erreur)))),
    "btn btn-primaire",
  );
  fermer = dialogue(
    t("profils.creation.titre"),
    [
      el(
        "dl",
        "fiche serree",
        ligneFiche("nouveau-modele", t("profils.creation.modele"), modele),
        ligneFiche("nouveau-nom", t("profils.creation.nom"), nom),
        ligneFiche("nouveau-libelle", t("profils.creation.libelle"), libelle),
      ),
      message("avert", t("assistant.warning")),
      el("p", "sous", modeles.aide),
      retour,
    ],
    creer,
  );
  nom.focus();
}

function formulaireImport(): void {
  const fichier = el("input", { id: "import-profil", type: "file", accept: ".json,application/json" });
  const examen = el("div", { "aria-live": "polite" });
  const retour = el("div", { "aria-live": "polite" });
  /** Contenu du fichier examiné, seulement s'il peut être enregistré. */
  let contenuValide: string | null = null;
  let fermer: () => void = () => undefined;
  const enregistrer = bouton(
    t("profils.import.confirmer"),
    () => {
      if (contenuValide === null) {
        return;
      }
      void appeler<ProfilCreeVue>("importer_profil", { contenu: contenuValide, confirme: true })
        .then((importe) => profilAjoute(importe, fermer))
        .catch((erreur: unknown) => retour.replaceChildren(erreurBloc(messageErreur(erreur))));
    },
    "btn btn-primaire",
  );
  enregistrer.disabled = true;
  fermer = dialogue(
    t("profils.import.titre"),
    [
      message("avert", t("profils.import.avertissement")),
      el("p", "section", el("label", { for: "import-profil" }, t("profils.import.choisir")), " ", fichier),
      examen,
      retour,
    ],
    enregistrer,
  );
  fichier.addEventListener("change", () => {
    const choisi = fichier.files?.[0];
    contenuValide = null;
    enregistrer.disabled = true;
    retour.replaceChildren();
    if (choisi !== undefined) {
      void examinerImport(choisi, examen).then((contenu) => {
        contenuValide = contenu;
        enregistrer.disabled = contenu === null;
      });
    }
  });
}

/** Examine le fichier choisi et montre l'exe qu'il fera lancer ; rend son contenu s'il peut être enregistré. */
async function examinerImport(fichier: File, zone: HTMLElement): Promise<string | null> {
  if (fichier.size > TAILLE_IMPORT_MAX) {
    // Rust refuse aussi un contenu plus gros.
    zone.replaceChildren(erreurBloc(tAvec("refus.import_profil.trop_grand", { nombre: TAILLE_IMPORT_MAX / 1024 })));
    return null;
  }
  zone.replaceChildren(attente());
  let contenu: string;
  let vue: ExamenImportVue;
  try {
    contenu = await fichier.text();
    vue = await appeler<ExamenImportVue>("examiner_import_profil", { contenu });
  } catch (erreur: unknown) {
    zone.replaceChildren(erreurBloc(messageErreur(erreur)));
    return null;
  }
  const lignes: HTMLElement[] = [
    el("p", "section", el("strong", null, `${vue.profil} — ${vue.libelle}`)),
    el("p", null, vue.exe),
    el("p", "sous", vue.empreinte),
  ];
  if (vue.empreinte_relevee !== null) {
    lignes.push(el("p", "sous", vue.empreinte_relevee));
  }
  if (vue.verdict_empreinte !== null) {
    lignes.push(el("div", "section", message(vue.conforme === true ? "ok" : "refus", vue.verdict_empreinte)));
  }
  if (vue.releve_impossible !== null) {
    lignes.push(el("div", "section", message("avert", vue.releve_impossible)));
  }
  if (vue.refus !== null) {
    lignes.push(el("div", "section", erreurBloc(vue.refus)));
    zone.replaceChildren(...lignes);
    return null;
  }
  lignes.push(el("p", "section", el("strong", null, vue.confirmation)));
  zone.replaceChildren(...lignes);
  return contenu;
}
