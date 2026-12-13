// Outils communs des pages de consultation (Shaders, Bilans, Journal, Diagnostic ; tâche T30) : commande des textes,
// appel des commandes Rust et textes de fr.json, partagés avec toute la fenêtre (tauri.ts, textes.ts). La
// construction du DOM (el, bouton, étiquettes, encadrés, jauges...) est celle de toute la fenêtre : ../dom.ts.

import { el } from "../dom.js";
import { t, tv } from "../textes.js";

/** Une page de la fenêtre, avec son onglet : celle de la coquille. */
export type { Page } from "../coquille.js";

/** Commande Rust qui rend les textes de ces pages (clés listées dans jlvi-ui/src/commandes_lecture.rs). */
export const COMMANDE_TEXTES = "textes_interface";

// ----- commandes Rust et textes, ceux de toute la fenêtre ---------------------------------------------------------

/** appeler() : une commande Rust de jlvi-ui, rejetée avec le message français de Rust ; messageErreur() : son texte. */
export { appeler, texteErreur as messageErreur } from "../tauri.js";

/** t() : texte d'une clé ; tAvec() : avec ses paramètres {nom} remplacés, comme jlvi_core::textes::texte_avec. */
export { t, tv as tAvec };

/** « Un instant… », pendant une lecture. */
export function attente(): HTMLElement {
  return el("p", { classe: "sous attente", role: "status" }, t("commun.patienter"));
}
