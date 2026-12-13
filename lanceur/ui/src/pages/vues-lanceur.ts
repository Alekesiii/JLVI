// Morceaux d'écran communs aux pages Jouer et Profils, dessinés comme dans maquettes/jouer.html et profils.html :
// résumé et liste des vérifications, détail d'un essai à blanc, bilan d'une partie, déroulé en texte, confirmation.
// Les éléments de base (el, bouton, étiquettes, encadrés, jauges) viennent de ../dom.ts, comme pour toute la fenêtre.

import { type Ton, bouton, el, encadre, etiquette, iconeTon, jauge } from "../dom.js";
import { t, tv } from "../textes.js";
import type { BilanVue, EssaiVue, LigneVue, StatutVerdict, VerdictVue } from "./lanceur.js";

/** Ton de chaque statut de garde. */
const TONS: Readonly<Record<StatutVerdict, Ton>> = {
  permis: "ok",
  avertissement: "avert",
  refus: "refus",
};

/** Ordre de la liste : refus d'abord, puis avertissements, puis conformes. */
const RANG: Readonly<Record<StatutVerdict, number>> = { refus: 0, avertissement: 1, permis: 2 };

/** Ton d'un statut de garde (conforme, avertissement, refus). */
export function tonDe(statut: StatutVerdict): Ton {
  return TONS[statut];
}

/** Verdict d'une garde, s'il est dans l'essai. */
export function verdictDe(essai: EssaiVue, garde: string): VerdictVue | undefined {
  return essai.verdicts.find((verdict) => verdict.garde === garde);
}

/**
 * Résumé des vérifications : une barre d'un segment par garde (conformes, puis avertissements, puis refus), et les
 * trois comptes en étiquettes (« conformes : 8 », « avertissements : 1 », « refus : 0 »). La barre est décorative :
 * les comptes la disent en mots.
 */
export function resumeVerifications(essai: EssaiVue): HTMLElement {
  const barre = el("div", { classe: "barre-gardes", "aria-hidden": "true" });
  for (const verdict of [...essai.verdicts].sort((a, b) => RANG[b.statut] - RANG[a.statut])) {
    barre.append(el("span", TONS[verdict.statut]));
  }
  const compte = (ton: Ton, nombre: number, texte: string): HTMLElement =>
    etiquette(nombre > 0 ? ton : "neutre", texte);
  return el(
    "div",
    "resume-gardes",
    barre,
    el(
      "div",
      "comptes",
      compte("ok", essai.conformes, tv("jouer.compte.conformes", { nombre: essai.conformes })),
      compte("avert", essai.avertissements, tv("jouer.compte.avertissements", { nombre: essai.avertissements })),
      compte("refus", essai.refus, tv("jouer.compte.refus", { nombre: essai.refus })),
    ),
  );
}

/**
 * Liste des 12 vérifications. Un refus montre son explication et, s'il y en a, les actions données par actionsRefus
 * (par exemple « Jouer quand même… » sous le refus des shaders).
 */
export function listeVerifications(
  verdicts: readonly VerdictVue[],
  actionsRefus?: (verdict: VerdictVue) => HTMLElement | null,
): HTMLUListElement {
  const liste = el("ul", "verifs");
  const tries = [...verdicts].sort((a, b) => RANG[a.statut] - RANG[b.statut]);
  for (const verdict of tries) {
    const ton = TONS[verdict.statut];
    const regle = el("span", "regle", verdict.regle);
    if (verdict.statut === "permis") {
      liste.append(el("li", ton, iconeTon(ton), el("span", null, verdict.texte), regle));
      continue;
    }
    const corps = el(
      "div",
      null,
      verdict.statut === "refus" ? el("strong", null, verdict.texte) : verdict.texte,
      verdict.aide === null ? null : el("p", "sous", verdict.aide),
      verdict.statut === "refus" && actionsRefus !== undefined ? actionsRefus(verdict) : null,
    );
    liste.append(el("li", ton, iconeTon(ton), corps, regle));
  }
  return liste;
}

/** Phrase près du bouton Jouer : pourquoi on peut jouer, ou ce qui bloque. */
export function phraseVerdict(essai: EssaiVue): HTMLParagraphElement {
  if (essai.jouer_permis) {
    return el(
      "p",
      "verdict",
      el("strong", null, t("jouer.verdict_permis")),
      essai.avertissements > 0 ? ` ${t("jouer.verdict_avertissement")}` : null,
    );
  }
  if (essai.quand_meme_possible) {
    return el("p", "verdict", el("strong", null, t("jouer.verdict_quand_meme")));
  }
  if (essai.refus === 0 && essai.raison !== null) {
    return el("p", "verdict", el("strong", null, tv("essai.arret_ici", { raison: essai.raison })));
  }
  return el("p", "verdict", el("strong", null, t("jouer.bouton_grise")));
}

/** Ce que l'essai à blanc aurait lancé : commande, dossier de travail, journal prévu, variables. */
export function detailsEssai(essai: EssaiVue): HTMLElement {
  const section = el("section", "section essai");
  section.append(encadre("info", t("essai.fin")));
  if (essai.raison !== null && !essai.jouer_permis) {
    section.append(encadre("refus", null, el("p", null, tv("essai.arret_ici", { raison: essai.raison }))));
  }
  const lancement = essai.lancement;
  if (lancement !== null) {
    if (lancement.code_tiers.length > 0) {
      section.append(
        encadre("avert", null, el("p", null, tv("avertissement.code_tiers", { variable: lancement.code_tiers.join(", ") }))),
      );
    }
    // Variable à risque allumée (LARP_WEATHER_FIX=1) : perte de la carte graphique possible.
    for (const risque of lancement.risques) {
      section.append(encadre("avert", null, el("p", null, risque)));
    }
    const commande = el("div", "section commande-essai");
    commande.append(
      el("p", null, tv("essai.commande", { commande: lancement.commande })),
      el("p", null, tv("essai.dossier_travail", { dossier: lancement.dossier_de_travail })),
    );
    if (lancement.journal_prevu !== null) {
      commande.append(el("p", null, tv("essai.journal", { journal: lancement.journal_prevu })));
    }
    section.append(commande);

    const corps = el("tbody");
    for (const variable of lancement.variables) {
      corps.append(
        el(
          "tr",
          null,
          el("td", null, el("code", null, variable.nom)),
          el("td", null, el("span", "chemin", variable.valeur)),
          el("td", null, origineVariable(variable.origine)),
        ),
      );
    }
    const tableau = el(
      "table",
      null,
      el(
        "thead",
        null,
        el(
          "tr",
          null,
          entete(t("essai.colonne.variable")),
          entete(t("essai.colonne.valeur")),
          entete(t("essai.colonne.origine")),
        ),
      ),
      corps,
    );
    const variables = el("div", "section", el("h2", null, t("essai.variables")), el("div", "defile", tableau));
    if (lancement.effacees.length > 0) {
      variables.append(el("p", "sous", tv("essai.variables_effacees", { liste: lancement.effacees.join(", ") })));
    }
    section.append(variables);
  }
  section.append(deroule(essai.lignes));
  return section;
}

function origineVariable(origine: "profil" | "reglage" | "jlvi"): string {
  switch (origine) {
    case "profil":
      return t("essai.origine.profil");
    case "reglage":
      return t("essai.origine.reglage");
    case "jlvi":
      return t("essai.origine.jlvi");
  }
}

function entete(texte: string): HTMLTableCellElement {
  const cellule = el("th", null, texte);
  cellule.scope = "col";
  return cellule;
}

/** Texte complet de jlvi-launcher.exe, replié par défaut. */
export function deroule(lignes: readonly LigneVue[]): HTMLDetailsElement {
  const liste = el("ol");
  lignes.forEach((ligne, rang) => {
    liste.append(
      el("li", ligne.erreur ? "erreur" : null, el("span", "num", String(rang + 1)), el("span", "txt", ligne.texte)),
    );
  });
  return el("details", "deroule", el("summary", null, t("partie.deroule")), el("div", "console", liste));
}

/** Bilan d'une partie : le chiffre clé et les mesures, ou la phrase du bilan si la partie n'est pas mesurée. */
export function vueBilan(bilan: BilanVue): HTMLElement {
  const bloc = el("div");
  if (bilan.en_cours) {
    bloc.append(el("p", null, tv("partie.en_cours_ailleurs", { journal: bilan.journal })));
    return bloc;
  }
  const mesure = bilan.mesure;
  if (mesure === null) {
    for (const ligne of bilan.lignes) {
      bloc.append(el("p", null, ligne));
    }
    return bloc;
  }
  const mesures = el(
    "dl",
    "mesures",
    el(
      "div",
      null,
      el("dt", null, t("bilan.libelle.blocs")),
      el("dd", null, tv("jouer.mediane_plus_lent", { mediane: mesure.mediane, plus_lent: mesure.plus_lent })),
    ),
    el(
      "div",
      null,
      el("dt", null, t("bilan.libelle.tenue")),
      el("dd", null, tv("unite.pourcent", { valeur: mesure.tenue_pct }), jauge(mesure.tenue_pct, "jauge", null)),
    ),
    el(
      "div",
      null,
      el("dt", null, t("bilan.libelle.pire_image")),
      el("dd", null, tv("unite.ms", { valeur: mesure.pire_ms })),
    ),
    el(
      "div",
      null,
      el("dt", null, t("bilan.libelle.fenetre")),
      el("dd", null, mesure.fenetre ?? t("bilan.affichage.fenetre_non_notee")),
    ),
  );
  bloc.append(
    el(
      "div",
      "resume-partie",
      el(
        "p",
        "chiffre-cle",
        el("span", "valeur", mesure.vraies_ips),
        el("span", "libelle", t("bilan.libelle.vraies_ips")),
      ),
      mesures,
    ),
  );
  if (bilan.shaders_non_prets) {
    bloc.append(encadre("avert", null, el("p", null, t("bilan.shaders_non_prets"))));
  }
  return bloc;
}

/** Confirmation modale ; rend vrai si l'utilisateur confirme. */
export function confirmer(titre: string, texte: string, libelleConfirmer: string): Promise<boolean> {
  return new Promise((resoudre) => {
    const dialogue = el("dialog", "boite");
    const fermer = (reponse: boolean): void => {
      dialogue.close();
      dialogue.remove();
      resoudre(reponse);
    };
    const annuler = bouton(t("commun.annuler"), () => fermer(false));
    dialogue.append(
      el("h3", null, titre),
      el("p", null, texte),
      el("div", "actions", annuler, bouton(libelleConfirmer, () => fermer(true), "btn btn-danger")),
    );
    dialogue.addEventListener("cancel", (evenement) => {
      evenement.preventDefault();
      fermer(false);
    });
    document.body.append(dialogue);
    dialogue.showModal();
    annuler.focus();
  });
}
