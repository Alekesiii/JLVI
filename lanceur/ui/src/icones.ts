// Icônes de la fenêtre : un seul jeu, dessiné pour JLVI sur une grille de 24 × 24, trait de 1,75, bouts et angles
// arrondis, couleur du texte (currentColor). Aucun caractère émoji ni symbole de police : chaque icône est un SVG
// construit élément par élément (createElementNS, jamais innerHTML), décoratif (aria-hidden) car un mot
// l'accompagne toujours.

/** Nom d'une icône du jeu. */
export type NomIcone =
  | "jouer"
  | "profils"
  | "chauffe"
  | "bilans"
  | "journal"
  | "diagnostic"
  | "machine"
  | "clavier"
  | "composants"
  | "reglages"
  | "ok"
  | "avert"
  | "refus"
  | "info"
  | "neutre"
  | "bouclier"
  | "hors-ligne"
  | "dossier"
  | "relire"
  | "essai"
  | "page"
  | "arreter"
  | "discussion";

const ESPACE_SVG = "http://www.w3.org/2000/svg";

/** Tracés de chaque icône (attribut d de path), sur la grille 0 0 24 24. */
const TRACES: Readonly<Record<NomIcone, readonly string[]>> = {
  jouer: ["M8 5.6v12.8a1 1 0 0 0 1.53.85l10.04-6.4a1 1 0 0 0 0-1.7L9.53 4.75A1 1 0 0 0 8 5.6z"],
  profils: ["M12 3.5 3.5 8l8.5 4.5L20.5 8 12 3.5z", "M3.5 12.25 12 16.75l8.5-4.5", "M3.5 16.5 12 21l8.5-4.5"],
  chauffe: [
    "M12 21a6.25 6.25 0 0 0 6.25-6.25c0-3.4-2.1-5.9-3.9-7.75-.55 1.95-1.6 3.2-3 3.85.35-3-.65-5.85-2.6-7.35-.3 3.1-2.05 5-3.35 6.85A8.2 8.2 0 0 0 5.75 14.75 6.25 6.25 0 0 0 12 21z",
    "M12 21a2.75 2.75 0 0 1-2.75-2.75c0-1.6 1.2-2.6 2.75-4.25 1.55 1.65 2.75 2.65 2.75 4.25A2.75 2.75 0 0 1 12 21z",
  ],
  bilans: ["M4 20.25h16", "M7 16.5v-5", "M12 16.5V5.75", "M17 16.5V9"],
  journal: ["M9 6.5h11", "M9 12h11", "M9 17.5h11", "M4.5 6.5h.01", "M4.5 12h.01", "M4.5 17.5h.01"],
  diagnostic: [
    "M8 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
    "M10 10h4v4h-4z",
    "M9.5 2.75V6",
    "M14.5 2.75V6",
    "M9.5 18v3.25",
    "M14.5 18v3.25",
    "M2.75 9.5H6",
    "M2.75 14.5H6",
    "M18 9.5h3.25",
    "M18 14.5h3.25",
  ],
  machine: [
    "M5.25 5h13.5A1.25 1.25 0 0 1 20 6.25v9.25H4V6.25A1.25 1.25 0 0 1 5.25 5z",
    "M2.5 19h19",
    "M4 15.5 2.5 19",
    "m20 15.5 1.5 3.5",
    "M10 8.5h4",
  ],
  clavier: [
    "M4.75 6h14.5A1.75 1.75 0 0 1 21 7.75v8.5A1.75 1.75 0 0 1 19.25 18H4.75A1.75 1.75 0 0 1 3 16.25v-8.5A1.75 1.75 0 0 1 4.75 6z",
    "M7 9.75h.01",
    "M10.33 9.75h.01",
    "M13.67 9.75h.01",
    "M17 9.75h.01",
    "M7 12.25h.01",
    "M10.33 12.25h.01",
    "M13.67 12.25h.01",
    "M17 12.25h.01",
    "M8.5 15h7",
  ],
  reglages: [
    "M4 7h8.5",
    "M17.5 7H20",
    "M4 17h2.5",
    "M11.5 17H20",
    "M15 4.75a2.25 2.25 0 1 1 0 4.5 2.25 2.25 0 0 1 0-4.5z",
    "M9 14.75a2.25 2.25 0 1 1 0 4.5 2.25 2.25 0 0 1 0-4.5z",
  ],
  // Paquet de composants (page Dépendances) : un cube vu de trois quarts.
  composants: ["M12 3.25 19.75 7.5v9L12 20.75 4.25 16.5v-9L12 3.25z", "M4.25 7.5 12 11.75l7.75-4.25", "M12 11.75v9"],
  ok: ["M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z", "m8.25 12.25 2.5 2.5 5-5.25"],
  avert: ["M10.3 4.2 2.9 17.3A2 2 0 0 0 4.6 20.25h14.8a2 2 0 0 0 1.7-2.95L13.7 4.2a1.95 1.95 0 0 0-3.4 0z", "M12 9.5v4.25", "M12 17h.01"],
  refus: ["M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z", "m9 9 6 6", "m15 9-6 6"],
  info: ["M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z", "M12 11v5.25", "M12 7.75h.01"],
  neutre: ["M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z", "M8.5 12h7"],
  bouclier: ["M12 3 19 5.75v5.5c0 4.4-2.95 8.05-7 9.75-4.05-1.7-7-5.35-7-9.75v-5.5L12 3z", "m9 12 2.1 2.1L15.25 10"],
  "hors-ligne": [
    "M3.5 3.5l17 17",
    "M8.6 16.1a4.9 4.9 0 0 1 6.1-.6",
    "M5.2 12.6a9.7 9.7 0 0 1 4.3-2.4",
    "M14.6 10.3a9.7 9.7 0 0 1 4.2 2.3",
    "M2 9.1a14.6 14.6 0 0 1 4.1-2.6",
    "M10.7 5.3A14.6 14.6 0 0 1 22 9.1",
    "M12 19.75h.01",
  ],
  dossier: ["M3.5 7.25A2.25 2.25 0 0 1 5.75 5h3.6l2.1 2.25h6.8a2.25 2.25 0 0 1 2.25 2.25v7.25A2.25 2.25 0 0 1 18.25 19H5.75a2.25 2.25 0 0 1-2.25-2.25V7.25z"],
  relire: ["M19.5 11A7.75 7.75 0 0 0 6 6.6L4.5 8", "M4.5 3.75V8h4.25", "M4.5 13A7.75 7.75 0 0 0 18 17.4l1.5-1.4", "M19.5 20.25V16h-4.25"],
  essai: [
    "M9 3.75h6a1 1 0 0 1 1 1v1.5a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1v-1.5a1 1 0 0 1 1-1z",
    "M8 5.5H6.75A1.75 1.75 0 0 0 5 7.25v12A1.75 1.75 0 0 0 6.75 21h10.5A1.75 1.75 0 0 0 19 19.25v-12A1.75 1.75 0 0 0 17.25 5.5H16",
    "m9 14 2.1 2.1 4.15-4.35",
  ],
  page: ["M6.75 3.5h10.5a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2H6.75a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2z", "M8.5 9h7", "M8.5 13h7"],
  arreter: ["M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z", "M9.75 9h4.5a.75.75 0 0 1 .75.75v4.5a.75.75 0 0 1-.75.75h-4.5a.75.75 0 0 1-.75-.75v-4.5A.75.75 0 0 1 9.75 9z"],
  // Discussion (serveur Discord du projet) : deux bulles qui se chevauchent, sans reprendre aucun logo.
  discussion: [
    "M4.75 5h9.5A1.75 1.75 0 0 1 16 6.75v5.5A1.75 1.75 0 0 1 14.25 14H9l-3.5 3v-3h-.75A1.75 1.75 0 0 1 3 12.25v-5.5A1.75 1.75 0 0 1 4.75 5z",
    "M16 9h3.25A1.75 1.75 0 0 1 21 10.75v5.5A1.75 1.75 0 0 1 19.25 18h-.75v3L15 18h-3.25A1.75 1.75 0 0 1 10 16.25V14",
  ],
};

/** Icône SVG décorative ; « plein » la remplit (bouton Jouer). La taille vient de la feuille de style (classe ic). */
export function icone(nom: NomIcone, classes = "ic"): SVGSVGElement {
  const svg = document.createElementNS(ESPACE_SVG, "svg");
  svg.setAttribute("class", classes);
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.75");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  for (const trace of TRACES[nom]) {
    const chemin = document.createElementNS(ESPACE_SVG, "path");
    chemin.setAttribute("d", trace);
    svg.append(chemin);
  }
  return svg;
}
