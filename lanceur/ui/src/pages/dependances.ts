// Page Dépendances : les composants que la couche charge à côté de l'exe du paquet (Agility SDK, DLSS, Streamline,
// FSR, XeSS, SDL3), lus et comparés aux empreintes SHA-256 que la couche JLVI épingle. C'est l'installation guidée
// de MiniXS-Launcher, sans réseau : JLVI ne télécharge rien, ne lance rien et n'écrit rien. Pour ce qui manque, la
// page montre la commande du script du paquet (scripts\get-runtimes.ps1), que l'on copie et lance soi-même.
//
// Tout vient des commandes de jlvi-ui/src/commandes_dependances.rs, en français (dependances_profil).

import { bouton, chemin, el, encadre, erreurBloc, etiquette, type Ton } from "../dom.js";
import type { Page } from "../coquille.js";
import { appeler, texteErreur } from "../tauri.js";
import { t, tv } from "../textes.js";

/** Commande Rust qui rend les textes de cette page (CLES_DEPENDANCES de commandes_dependances.rs). */
const COMMANDE_TEXTES = "textes_dependances";

/** Un fichier d'un composant (jlvi_core::dependances::EtatFichier). */
interface EtatFichier {
  nom: string;
  present: boolean;
  conforme: boolean | null;
  empreinte: string | null;
}

/** État d'un composant. */
type Etat = "conforme" | "autre_version" | "incomplet" | "absent" | "non_demande";

/** Un composant (jlvi_core::dependances::EtatComposant). */
interface EtatComposant {
  id: string;
  composant: string;
  libelle: string;
  utilite: string;
  dossier: string;
  variable: string | null;
  demande: boolean;
  raison: string;
  etat: Etat;
  texte_etat: string;
  fichiers: EtatFichier[];
}

/** Examen du paquet (jlvi_core::dependances::Examen). */
interface Examen {
  exe: string;
  dossier_exe: string;
  composants: EtatComposant[];
  a_completer: number;
  resume: string;
  script: string | null;
  commande_necessaire: string | null;
  commande_complete: string | null;
}

/** Réponse de dependances_profil. */
interface VueDependances {
  profils: string[];
  profil: string | null;
  examen: Examen | null;
  webview: string;
}

/** Identifiant de la liste des profils. */
const ID_PROFIL = "dependances-profil";

let conteneurActif: HTMLElement | null = null;
let derniereDemande = 0;

/** Ton de l'étiquette d'un composant : un manque compte seulement s'il est demandé par le profil. */
function ton(composant: EtatComposant): Ton {
  switch (composant.etat) {
    case "conforme":
      return "ok";
    case "non_demande":
      return "neutre";
    case "autre_version":
      return composant.demande ? "avert" : "neutre";
    default:
      return composant.demande ? "refus" : "neutre";
  }
}

/** Texte d'un fichier : absent, ou son empreinte et si elle est celle épinglée. */
function texteFichier(fichier: EtatFichier): string {
  if (!fichier.present) {
    return t("dependances.fichier_absent");
  }
  if (fichier.empreinte === null || fichier.conforme === null) {
    return t("dependances.fichier_illisible");
  }
  return tv(fichier.conforme ? "dependances.fichier_conforme" : "dependances.fichier_different", {
    empreinte: fichier.empreinte,
  });
}

/** Une ligne par composant ; ses fichiers sont repliés sous son nom. */
function ligne(composant: EtatComposant): HTMLTableRowElement {
  const fichiers = el(
    "details",
    { classe: "deroule" },
    el("summary", {}, t("dependances.fichiers")),
    el(
      "ul",
      { classe: "puces" },
      ...composant.fichiers.map((fichier) => el("li", {}, chemin(fichier.nom), " ", el("span", { classe: "sous" }, texteFichier(fichier)))),
    ),
  );
  const dossier = el("td", {}, chemin(composant.dossier));
  if (composant.variable !== null) {
    dossier.append(el("p", { classe: "sous" }, tv("dependances.dossier_variable", { variable: composant.variable })));
  }
  return el(
    "tr",
    {},
    el("td", {}, el("strong", {}, composant.libelle), el("p", { classe: "sous" }, composant.utilite), fichiers),
    el("td", { classe: "nowrap" }, etiquette(ton(composant), composant.texte_etat)),
    el("td", {}, composant.demande ? el("strong", {}, composant.raison) : el("span", { classe: "discret" }, composant.raison)),
    dossier,
  );
}

/** Une commande à copier, avec son titre. */
function commande(titre: string, texte: string): HTMLElement {
  const retour = el("p", { classe: "sous", role: "status" });
  return el(
    "div",
    { classe: "section" },
    el("h3", {}, titre),
    el("pre", { classe: "pre" }, el("code", {}, texte)),
    el(
      "div",
      { classe: "actions" },
      bouton(t("commun.copier"), () => {
        void navigator.clipboard
          .writeText(texte)
          .then(() => retour.replaceChildren(t("commun.copie_faite")))
          .catch((erreur: unknown) => retour.replaceChildren(texteErreur(erreur)));
      }),
    ),
    retour,
  );
}

/** Comment obtenir ce qui manque : les commandes du script du paquet, ou les éditeurs à défaut. */
function obtenir(examen: Examen): HTMLElement {
  const bloc = el("section", { classe: "panneau section" }, el("div", { classe: "panneau-tete" }, el("h2", {}, t("dependances.obtenir_titre"))));
  if (examen.commande_necessaire === null && examen.commande_complete === null) {
    bloc.append(el("p", {}, t("dependances.rien_a_obtenir")));
  } else if (examen.script !== null) {
    bloc.append(
      el("p", {}, t("dependances.script")),
      encadre("avert", null, el("p", {}, t("dependances.internet")), el("p", {}, t("dependances.reenregistrer"))),
    );
    if (examen.commande_necessaire !== null) {
      bloc.append(commande(t("dependances.commande_necessaire"), examen.commande_necessaire));
    }
    if (examen.commande_complete !== null && examen.commande_complete !== examen.commande_necessaire) {
      bloc.append(commande(t("dependances.commande_complete"), examen.commande_complete));
    }
  } else {
    bloc.append(encadre("info", null, el("p", {}, t("dependances.sans_script"))));
  }
  bloc.append(el("p", { classe: "sous" }, t("dependances.tiers")));
  return bloc;
}

/** Le tableau des composants, le bilan et la marche à suivre. */
function rendre(vue: VueDependances, examen: Examen): HTMLElement[] {
  const corps = el("tbody", {}, ...examen.composants.map(ligne));
  return [
    encadre(examen.a_completer === 0 ? "ok" : "avert", null, el("p", {}, examen.resume)),
    el("p", { classe: "sous" }, tv("dependances.exe", { exe: examen.exe })),
    el(
      "div",
      { classe: "defile section" },
      el(
        "table",
        {},
        el(
          "thead",
          {},
          el(
            "tr",
            {},
            el("th", { scope: "col" }, t("dependances.colonne_composant")),
            el("th", { scope: "col" }, t("dependances.colonne_etat")),
            el("th", { scope: "col" }, t("dependances.colonne_usage")),
            el("th", { scope: "col" }, t("dependances.colonne_dossier")),
          ),
        ),
        corps,
      ),
    ),
    obtenir(examen),
    el("p", { classe: "sous" }, vue.webview),
  ];
}

/** Liste des profils, le profil examiné choisi. */
function choixProfil(vue: VueDependances): HTMLElement {
  const choix = el("select", { id: ID_PROFIL });
  for (const nom of vue.profils) {
    const option = el("option", { value: nom }, nom);
    option.selected = nom === vue.profil;
    choix.append(option);
  }
  choix.addEventListener("change", () => void relire(choix.value));
  const libelle = el("label", {}, t("dependances.profil"));
  libelle.htmlFor = ID_PROFIL;
  return el("div", { classe: "barre-outils" }, libelle, choix);
}

async function relire(profil: string | null): Promise<void> {
  const conteneur = conteneurActif;
  if (conteneur === null) {
    return;
  }
  const numero = ++derniereDemande;
  const zone = el("div", { "aria-live": "polite" }, el("p", { classe: "sous attente", role: "status" }, t("commun.patienter")));
  conteneur.replaceChildren(
    el("div", { classe: "tete-page" }, el("h1", {}, t("onglet.dependances"))),
    el(
      "div",
      { classe: "bloc-tete" },
      el("div", {}, el("h2", {}, t("dependances.titre")), el("p", { classe: "sous texte-court" }, t("dependances.lecture_seule"))),
      bouton(t("commun.relire"), () => void relire(profil), "btn", "relire"),
    ),
    zone,
  );
  try {
    const vue = await appeler<VueDependances>("dependances_profil", { profil });
    if (numero !== derniereDemande || conteneurActif !== conteneur) {
      return;
    }
    if (vue.profil === null || vue.examen === null) {
      zone.replaceChildren(encadre("info", null, el("p", {}, t("dependances.aucun_profil"))), el("p", { classe: "sous" }, vue.webview));
      return;
    }
    zone.replaceChildren(choixProfil(vue), ...rendre(vue, vue.examen));
  } catch (erreur: unknown) {
    if (numero === derniereDemande && conteneurActif === conteneur) {
      zone.replaceChildren(erreurBloc(texteErreur(erreur)));
    }
  }
}

export const pageDependances: Page = {
  id: "dependances",
  cleOnglet: "onglet.dependances",
  ordre: 62,
  icone: "composants",
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur: HTMLElement): void {
    conteneurActif = conteneur;
    void relire(null);
  },
  quitter(): void {
    conteneurActif = null;
    derniereDemande++;
  },
};
