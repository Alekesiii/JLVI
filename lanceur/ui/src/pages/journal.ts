// Page Journal (maquette maquettes/journal.html, état « Actions du lanceur ») : les dernières lignes de jlvi.log,
// la plus récente en premier, filtrables par sorte d'action. Lecture seule : commande Rust journal_lanceur.

import { bouton, el, encadre, erreurBloc, etiquette, segment } from "../dom.js";
import { COMMANDE_TEXTES, appeler, attente, messageErreur, t, tAvec, type Page } from "./commun.js";
import { quitterJournalDirect, sectionJournalDirect } from "./complements.js";

/** Sorte d'une action, déduite par Rust du début du message (commandes_lecture::genre_action). */
type Genre = "refus" | "lancement" | "fin" | "copie" | "suppression" | "autre";

/** Une action de jlvi.log (commandes_lecture::EntreeJournal). */
interface EntreeJournal {
  quand: string;
  genre: Genre;
  message: string;
}

/** Réponse de journal_lanceur. */
interface JournalDuLanceur {
  fichier: string;
  present: boolean;
  entrees: EntreeJournal[];
  plus_anciennes: boolean;
}

type Filtre = "tout" | "refus" | "copies" | "lancements";

/** Sortes gardées par chaque filtre ; null garde tout. */
const GENRES_DU_FILTRE: Readonly<Record<Filtre, readonly Genre[] | null>> = {
  tout: null,
  refus: ["refus"],
  copies: ["copie", "suppression"],
  lancements: ["lancement", "fin"],
};

const LIBELLES_GENRE: Readonly<Record<Genre, string>> = {
  refus: "journal.genre_refus",
  lancement: "journal.genre_lancement",
  fin: "journal.genre_fin",
  copie: "journal.genre_copie",
  suppression: "journal.genre_suppression",
  autre: "journal.genre_autre",
};

let filtre: Filtre = "tout";
let journal: JournalDuLanceur | null = null;
let conteneurActif: HTMLElement | null = null;
let derniereDemande = 0;

function entete(fichier: string): HTMLElement {
  return el(
    "div",
    { classe: "bloc-tete" },
    el(
      "div",
      {},
      el("h2", {}, t("journal.actions_titre")),
      fichier !== "" && el("p", { classe: "sous" }, tAvec("journal.actions_aide", { fichier })),
    ),
    el(
      "div",
      { classe: "ligne" },
      segment<Filtre>(
        t("journal.actions_titre"),
        [
          { valeur: "tout", texte: t("journal.filtre_tout") },
          { valeur: "refus", texte: t("journal.filtre_refus") },
          { valeur: "copies", texte: t("journal.filtre_copies") },
          { valeur: "lancements", texte: t("journal.filtre_lancements") },
        ],
        filtre,
        (choisi) => {
          filtre = choisi;
          rendre();
        },
      ),
      bouton(t("commun.relire"), () => void relire(), "btn", "relire"),
    ),
  );
}

function rendre(): void {
  const conteneur = conteneurActif;
  if (conteneur === null || journal === null) {
    return;
  }
  const titre = el("div", { classe: "tete-page" }, el("h1", {}, t("onglet.journal")));
  if (journal.entrees.length === 0) {
    conteneur.replaceChildren(
      titre,
      entete(journal.fichier),
      encadre("info", null, el("p", {}, tAvec("journal.actions_aucune", { fichier: journal.fichier }))),
    );
    return;
  }
  const gardes = GENRES_DU_FILTRE[filtre];
  const lignes = el("tbody");
  for (const entree of journal.entrees) {
    if (gardes !== null && !gardes.includes(entree.genre)) {
      continue;
    }
    const action = t(LIBELLES_GENRE[entree.genre]);
    lignes.append(
      el(
        "tr",
        {},
        el("td", { classe: "nowrap" }, entree.quand),
        el("td", { classe: "nowrap" }, entree.genre === "refus" ? etiquette("refus", action) : action),
        el("td", { classe: "pre" }, entree.message),
      ),
    );
  }
  const tableau = el(
    "div",
    { classe: "defile" },
    el(
      "table",
      {},
      el(
        "thead",
        {},
        el(
          "tr",
          {},
          el("th", { scope: "col" }, t("journal.colonne_quand")),
          el("th", { scope: "col" }, t("journal.colonne_action")),
          el("th", { scope: "col" }, t("journal.colonne_detail")),
        ),
      ),
      lignes,
    ),
  );
  conteneur.replaceChildren(titre, entete(journal.fichier), tableau);
  if (journal.plus_anciennes) {
    conteneur.append(
      el(
        "p",
        { classe: "sous" },
        tAvec("journal.actions_plus_anciennes", {
          nombre: String(journal.entrees.length),
          fichier: journal.fichier,
        }),
      ),
    );
  }
}

async function relire(): Promise<void> {
  const conteneur = conteneurActif;
  if (conteneur === null) {
    return;
  }
  const numero = ++derniereDemande;
  conteneur.replaceChildren(el("div", { classe: "tete-page" }, el("h1", {}, t("onglet.journal"))), entete(""), attente());
  try {
    const lu = await appeler<JournalDuLanceur>("journal_lanceur");
    if (numero === derniereDemande && conteneurActif === conteneur) {
      journal = lu;
      rendre();
    }
  } catch (erreur: unknown) {
    if (numero === derniereDemande && conteneurActif === conteneur) {
      conteneur.replaceChildren(
        el("div", { classe: "tete-page" }, el("h1", {}, t("onglet.journal"))),
        entete(""),
        erreurBloc(messageErreur(erreur)),
      );
    }
  }
}

export const pageJournal: Page = {
  id: "journal",
  cleOnglet: "onglet.journal",
  ordre: 50,
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur: HTMLElement): void {
    const page = el("div");
    conteneur.replaceChildren(page, sectionJournalDirect());
    conteneurActif = page;
    void relire();
  },
  quitter(): void {
    conteneurActif = null;
    derniereDemande++;
    quitterJournalDirect();
  },
};
