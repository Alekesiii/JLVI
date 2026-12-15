// Page Diagnostic (maquette maquettes/diagnostic.html) : ce que JLVI lit du PC, sans rien modifier.
// Les lignes viennent de la commande Rust diagnostic_pc (jlvi_core::diagnostic), déjà en français.

import { bouton, el, erreurBloc } from "../dom.js";
import { COMMANDE_TEXTES, appeler, attente, messageErreur, t, type Page } from "./commun.js";
import { sectionsDiagnostic } from "./outils.js";

/** Une ligne du diagnostic (commandes_lecture::LigneDiagnostic). */
interface LigneDiagnostic {
  libelle: string;
  valeur: string;
  connue: boolean;
}

/** Réponse de diagnostic_pc. */
interface DiagnosticPc {
  lignes: LigneDiagnostic[];
  conseil: string | null;
}

let conteneurActif: HTMLElement | null = null;
let derniereDemande = 0;

function tableau(diagnostic: DiagnosticPc): HTMLElement[] {
  const lignes = el("tbody");
  for (const ligne of diagnostic.lignes) {
    lignes.append(
      el(
        "tr",
        {},
        el("td", { classe: "nowrap" }, ligne.libelle),
        el("td", ligne.connue ? {} : { classe: "discret" }, ligne.valeur),
      ),
    );
  }
  const blocs: HTMLElement[] = [
    el(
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
            el("th", { scope: "col" }, t("diagnostic.colonne_element")),
            el("th", { scope: "col" }, t("diagnostic.colonne_valeur")),
          ),
        ),
        lignes,
      ),
    ),
  ];
  if (diagnostic.conseil !== null) {
    blocs.push(
      el(
        "div",
        { classe: "grille-2 section" },
        el("div", { classe: "carte conseil" }, el("h3", {}, t("diagnostic.conseils_titre")), el("p", {}, diagnostic.conseil)),
      ),
    );
  }
  return blocs;
}

async function relire(): Promise<void> {
  const conteneur = conteneurActif;
  if (conteneur === null) {
    return;
  }
  const numero = ++derniereDemande;
  const zone = el("div", { "aria-live": "polite" }, attente());
  conteneur.replaceChildren(
    el("div", { classe: "tete-page" }, el("h1", {}, t("onglet.diagnostic"))),
    el(
      "div",
      { classe: "bloc-tete" },
      el(
        "div",
        {},
        el("h2", {}, t("diagnostic.titre")),
        el("p", { classe: "sous texte-court" }, t("diagnostic.lecture_seule")),
      ),
      bouton(t("diagnostic.relire"), () => void relire(), "btn", "relire"),
    ),
    zone,
    // Lanceur 0.4.0 : mode diagnostic, vérifications du cache (disque, antivirus) et rapport à joindre.
    ...sectionsDiagnostic(),
  );
  try {
    const diagnostic = await appeler<DiagnosticPc>("diagnostic_pc");
    if (numero === derniereDemande && conteneurActif === conteneur) {
      zone.replaceChildren(...tableau(diagnostic));
    }
  } catch (erreur: unknown) {
    if (numero === derniereDemande && conteneurActif === conteneur) {
      zone.replaceChildren(erreurBloc(messageErreur(erreur)));
    }
  }
}

export const pageDiagnostic: Page = {
  id: "diagnostic",
  cleOnglet: "onglet.diagnostic",
  ordre: 60,
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur: HTMLElement): void {
    conteneurActif = conteneur;
    void relire();
  },
  quitter(): void {
    conteneurActif = null;
    derniereDemande++;
  },
};
