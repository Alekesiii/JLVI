import { boutonAssistant } from "./complements.js";
// Page Machine (jalon 214) : relevé de ce PC en lecture seule, et configuration recommandée avec la raison de chaque
// réglage. Au premier lancement (aucun jlvi.json), la fenêtre s'ouvre ici (premierLancement, appelée par main.ts) :
// la proposition s'affiche tout de suite, et rien n'est écrit sans un clic sur « Enregistrer cette configuration ».
// Si des réglages existent, une proposition ne les remplace qu'après une confirmation.
//
// Tout vient des commandes de jlvi-ui/src/commandes_machine.rs, en français : relevé (releve_machine), proposition
// (proposer_configuration, avec une autre racine si on la choisit) et écriture de la dernière proposition affichée,
// désignée par son numéro (enregistrer_configuration). La page ne donne jamais le chemin de jlvi.json.

import { bouton, chemin, el, encadre, erreurBloc } from "../dom.js";
import type { Page } from "../coquille.js";
import { appeler, texteErreur } from "../tauri.js";
import { t, tv } from "../textes.js";
import { propositionImport } from "./import-sauvegardes.js";
import { sectionQualites } from "./outils.js";

/** Commande Rust qui rend les textes de cette page (CLES_MACHINE de commandes_machine.rs). */
const COMMANDE_TEXTES = "textes_machine";

/** Réponse de etat_configuration. */
interface EtatConfiguration {
  existe: boolean;
  fichier: string;
}

/** Une ligne du relevé, déjà en français. */
interface LigneMachine {
  libelle: string;
  valeur: string;
  connue: boolean;
}

/** Réponse de releve_machine. */
interface VueMachine {
  lignes: LigneMachine[];
  paquets: string[];
  nombre_paquets: number;
}

/** Une décision : libellé, valeur proposée, raison. */
interface Decision {
  libelle: string;
  valeur: string;
  raison: string;
  reglage: boolean;
}

/** Réponse de proposer_configuration. */
interface VueProposition {
  numero: number;
  fichier: string;
  racine: string;
  existe: boolean;
  machine: VueMachine;
  decisions: Decision[];
  reglages: string;
  avertissements: string[];
  notes: string[];
  json: string;
}

/** Réponse de enregistrer_configuration. */
interface VueEcriture {
  fichier: string;
  remplacee: boolean;
  message: string;
}

/** Identifiant du champ de la racine. */
const ID_RACINE = "racine-jlvi";

let conteneurActif: HTMLElement | null = null;
let derniereDemande = 0;

/** Avant le démarrage de la coquille : sans jlvi.json, la fenêtre s'ouvre sur cette page. */
export async function premierLancement(): Promise<void> {
  try {
    const etat = await appeler<EtatConfiguration>("etat_configuration");
    if (!etat.existe) {
      history.replaceState(null, "", "#machine");
    }
  } catch {
    // Emplacement des réglages inconnu : la page le dira quand on l'ouvrira.
  }
}

/** Tableau à deux ou trois colonnes, dans un conteneur qui défile. */
function tableau(entetes: readonly string[], lignes: readonly HTMLTableRowElement[]): HTMLElement {
  return el(
    "div",
    { classe: "defile" },
    el("table", {}, el("thead", {}, el("tr", {}, ...entetes.map((e) => el("th", { scope: "col" }, e)))), el("tbody", {}, ...lignes)),
  );
}

/** Le relevé : une ligne par élément, puis les paquets trouvés, repliés. */
function releve(machine: VueMachine): HTMLElement {
  const lignes = machine.lignes.map((ligne) =>
    el("tr", {}, el("td", { classe: "nowrap" }, ligne.libelle), el("td", ligne.connue ? {} : { classe: "discret" }, ligne.valeur)),
  );
  const bloc = el(
    "section",
    { classe: "section" },
    el("h2", {}, t("machine.page.releve_titre")),
    tableau([t("machine.page.colonne_element"), t("machine.page.colonne_valeur")], lignes),
  );
  if (machine.nombre_paquets > 0) {
    bloc.append(
      el(
        "details",
        { classe: "deroule" },
        el("summary", {}, tv("machine.page.paquets", { nombre: machine.nombre_paquets })),
        el("ul", { classe: "puces" }, ...machine.paquets.map((paquet) => el("li", {}, chemin(paquet)))),
      ),
    );
  }
  return bloc;
}

/** Les décisions, chacune avec sa raison, puis les avertissements et les notes. */
function decisions(vue: VueProposition): HTMLElement[] {
  const lignes = vue.decisions.map((d) =>
    el("tr", {}, el("td", { classe: "nowrap" }, d.libelle), el("td", {}, d.reglage ? el("code", {}, d.valeur) : d.valeur), el("td", {}, d.raison)),
  );
  const blocs: HTMLElement[] = [
    el(
      "section",
      { classe: "section" },
      el("h2", {}, t("machine.page.proposition_titre")),
      el("p", { classe: "sous" }, tv("machine.page.racine", { dossier: vue.racine })),
      tableau([t("machine.page.colonne_reglage"), t("machine.page.colonne_propose"), t("machine.page.colonne_raison")], lignes),
      el("p", { classe: "sous" }, vue.reglages),
    ),
  ];
  if (vue.avertissements.length > 0) {
    blocs.push(
      encadre("avert", t("machine.page.avertissements"), el("ul", { classe: "puces" }, ...vue.avertissements.map((a) => el("li", {}, a)))),
    );
  }
  if (vue.notes.length > 0) {
    blocs.push(encadre("info", t("machine.page.notes"), el("ul", { classe: "puces" }, ...vue.notes.map((n) => el("li", {}, n)))));
  }
  blocs.push(
    el("details", { classe: "deroule" }, el("summary", {}, t("machine.page.json_titre")), el("pre", { classe: "pre" }, el("code", {}, vue.json))),
  );
  return blocs;
}

/** Écrit la proposition affichée ; `remplacer` seulement après la confirmation. */
async function enregistrer(zone: HTMLElement, vue: VueProposition, remplacer: boolean): Promise<void> {
  try {
    const ecrit = await appeler<VueEcriture>("enregistrer_configuration", { numero: vue.numero, remplacer });
    // Premier lancement : des sauvegardes d'un autre lanceur trouvées, et aucun profil n'a de copie ? L'assistant
    // d'import se propose ici.
    zone.replaceChildren(encadre("ok", null, el("p", {}, ecrit.message)), boutonAssistant(), propositionImport());
  } catch (erreur: unknown) {
    zone.replaceChildren(erreurBloc(texteErreur(erreur)));
  }
}

/** Les boutons de la proposition : enregistrer (ou remplacer après confirmation), et choisir une autre racine. */
function actions(vue: VueProposition): HTMLElement {
  const resultat = el("div", { "aria-live": "polite" });
  const choixRacine = el("div", { classe: "section" });
  const ouvrirRacine = (): void => {
    const champ = el("input", { type: "text", id: ID_RACINE, value: vue.racine, spellcheck: "false" });
    choixRacine.replaceChildren(
      el("label", { for: ID_RACINE }, t("machine.page.racine_libelle")),
      el(
        "div",
        { classe: "actions" },
        champ,
        bouton(t("machine.page.racine_proposer"), () => void afficher({ racine: champ.value }), "btn", "relire"),
        bouton(t("commun.annuler"), () => choixRacine.replaceChildren(), "btn"),
      ),
    );
    champ.focus();
  };
  const principal = vue.existe
    ? bouton(
        t("machine.page.remplacer"),
        () =>
          resultat.replaceChildren(
            encadre(
              "avert",
              null,
              el("p", {}, tv("machine.page.remplacer_texte", { fichier: vue.fichier })),
              el(
                "div",
                { classe: "actions" },
                bouton(t("machine.page.remplacer_confirmer"), () => void enregistrer(resultat, vue, true), "btn btn-danger"),
                bouton(t("commun.annuler"), () => resultat.replaceChildren(), "btn"),
              ),
            ),
          ),
        "btn btn-danger",
      )
    : bouton(t("machine.page.enregistrer"), () => void enregistrer(resultat, vue, false), "btn btn-primaire");
  return el(
    "div",
    { classe: "section" },
    el("div", { classe: "actions" }, principal, bouton(t("machine.page.autre_racine"), ouvrirRacine, "btn", "dossier")),
    choixRacine,
    resultat,
  );
}

/** Propose la configuration (pour une autre racine si elle est donnée) et l'affiche. */
async function proposer(zone: HTMLElement, racine: string | null, numero: number): Promise<void> {
  zone.replaceChildren(el("p", { classe: "sous attente", role: "status" }, t("commun.patienter")));
  try {
    const vue = await appeler<VueProposition>("proposer_configuration", { racine });
    if (numero !== derniereDemande) {
      return;
    }
    const tete = vue.existe
      ? encadre("info", null, el("p", {}, tv("machine.page.existe_texte", { fichier: vue.fichier })))
      : encadre("info", t("machine.page.premier_titre"), el("p", {}, tv("machine.page.premier_texte", { fichier: vue.fichier })));
    zone.replaceChildren(tete, releve(vue.machine), ...decisions(vue), actions(vue));
  } catch (erreur: unknown) {
    if (numero === derniereDemande) {
      zone.replaceChildren(erreurBloc(texteErreur(erreur)));
    }
  }
}

/** Relevé seul, quand des réglages existent : la proposition se demande par un bouton. */
async function releveSeul(zone: HTMLElement, numero: number): Promise<void> {
  zone.replaceChildren(el("p", { classe: "sous attente", role: "status" }, t("commun.patienter")));
  try {
    const machine = await appeler<VueMachine>("releve_machine");
    if (numero === derniereDemande) {
      zone.replaceChildren(
        releve(machine),
        el(
          "div",
          { classe: "section actions" },
          bouton(t("machine.page.proposer"), () => void afficher({ proposer: "1" }), "btn btn-primaire"),
        ),
      );
    }
  } catch (erreur: unknown) {
    if (numero === derniereDemande) {
      zone.replaceChildren(erreurBloc(texteErreur(erreur)));
    }
  }
}

/** Dessine la page : proposition tout de suite sans jlvi.json (premier lancement) ou sur demande, sinon le relevé. */
async function afficher(parametres: Readonly<Record<string, string>>): Promise<void> {
  const conteneur = conteneurActif;
  if (conteneur === null) {
    return;
  }
  const numero = ++derniereDemande;
  const zone = el("div", { "aria-live": "polite" });
  conteneur.replaceChildren(
    el("div", { classe: "tete-page" }, el("h1", {}, t("onglet.machine"))),
    el(
      "div",
      { classe: "bloc-tete" },
      el("div", {}, el("h2", {}, t("machine.titre")), el("p", { classe: "sous texte-court" }, t("machine.page.lecture_seule"))),
      bouton(t("commun.relire"), () => void afficher(parametres), "btn", "relire"),
    ),
    zone,
    // Lanceur 0.4.0 : qualité graphique proposée selon la mémoire vidéo et vive, appliquée à un profil sur un clic.
    sectionQualites(),
  );
  let existe = true;
  try {
    existe = (await appeler<EtatConfiguration>("etat_configuration")).existe;
  } catch (erreur: unknown) {
    zone.replaceChildren(erreurBloc(texteErreur(erreur)));
    return;
  }
  const racine = parametres["racine"] ?? null;
  if (!existe || racine !== null || parametres["proposer"] === "1") {
    await proposer(zone, racine, numero);
  } else {
    await releveSeul(zone, numero);
  }
}

export const pageMachine: Page = {
  id: "machine",
  cleOnglet: "onglet.machine",
  icone: "machine",
  ordre: 65,
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur: HTMLElement, parametres: Readonly<Record<string, string>>): void {
    conteneurActif = conteneur;
    void afficher(parametres);
  },
  quitter(): void {
    conteneurActif = null;
    derniereDemande++;
  },
};
