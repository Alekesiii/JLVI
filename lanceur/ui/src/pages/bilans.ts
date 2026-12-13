// Page Bilans (maquette maquettes/bilans.html) : le bilan d'une partie, et toutes les parties de parties.csv.
// Les données viennent des commandes Rust historique_parties et detail_bilan, déjà mises en forme en français ;
// la page ne donne à Rust que le nom d'un journal, pris dans la colonne log de parties.csv.

import { bouton, cellule, el, encadre, erreurBloc, etiquette, jauge, segment } from "../dom.js";
import { COMMANDE_TEXTES, appeler, attente, messageErreur, t, tAvec, type Page } from "./commun.js";
import { libelleVueComparaison, vueComparaison } from "./complements.js";

/** Une partie de parties.csv (commandes_lecture::Partie). */
interface Partie {
  journal: string;
  detail_possible: boolean;
  date: string;
  profil: string;
  prereglage: string;
  paquet: string;
  shaders_prets: boolean | null;
  temps_mesure: string;
  vraies_ips: string;
  vraies_ips_valeur: number | null;
  mediane: string;
  plus_lent: string;
  tenue: string;
  saccades: string;
  pire_image: string;
  fenetre: string;
}

/** Moyenne des dernières parties comparables d'un profil (commandes_lecture::MoyenneProfil). */
interface MoyenneProfil {
  profil: string;
  nombre: number;
  texte: string;
  texte_ecart: string;
}

/** Réponse de historique_parties. */
interface Historique {
  fichier: string;
  present: boolean;
  entete_ancien: boolean;
  parties: Partie[];
  moyennes: MoyenneProfil[];
}

/** Réponse de detail_bilan. */
interface DetailBilan {
  journal: string;
  lignes: string[];
  vraies_ips: string | null;
  tenue_pct: number | null;
  methode: string[];
}

type Vue = "partie" | "historique" | "comparaison";

/** État de la page, gardé d'un affichage à l'autre. */
const etat: {
  vue: Vue;
  historique: Historique | null;
  choisie: Partie | null;
  profil: string;
  masquer: boolean;
} = { vue: "partie", historique: null, choisie: null, profil: "", masquer: false };

let conteneurActif: HTMLElement | null = null;
/** Numéro de la dernière lecture demandée : la réponse d'une lecture plus ancienne est ignorée. */
let derniereDemande = 0;

function entete(): HTMLElement {
  return el(
    "div",
    { classe: "tete-page" },
    el("h1", {}, t("onglet.bilans")),
    segment<Vue>(
      t("bilans.titre"),
      [
        { valeur: "partie", texte: t("bilans.vue_partie") },
        { valeur: "historique", texte: t("bilans.vue_historique") },
        { valeur: "comparaison", texte: libelleVueComparaison() },
      ],
      etat.vue,
      (vue) => {
        etat.vue = vue;
        rendre();
      },
    ),
    bouton(t("commun.relire"), () => void relire(), "btn", "relire"),
  );
}

async function relire(): Promise<void> {
  const conteneur = conteneurActif;
  if (conteneur === null) {
    return;
  }
  const numero = ++derniereDemande;
  conteneur.replaceChildren(entete(), attente());
  try {
    const historique = await appeler<Historique>("historique_parties");
    if (numero !== derniereDemande || conteneurActif !== conteneur) {
      return;
    }
    etat.historique = historique;
    const avant = etat.choisie?.journal;
    etat.choisie =
      historique.parties.find((p) => p.detail_possible && p.journal === avant) ??
      historique.parties.find((p) => p.detail_possible) ??
      null;
    rendre();
  } catch (erreur: unknown) {
    if (numero === derniereDemande && conteneurActif === conteneur) {
      conteneur.replaceChildren(entete(), erreurBloc(messageErreur(erreur)));
    }
  }
}

function rendre(): void {
  const conteneur = conteneurActif;
  const historique = etat.historique;
  if (conteneur === null || historique === null) {
    return;
  }
  const corps = el("div");
  conteneur.replaceChildren(entete(), corps);
  if (etat.vue === "comparaison") {
    corps.append(vueComparaison());
    return;
  }
  if (historique.parties.length === 0) {
    corps.append(
      encadre("info", null, el("p", {}, t("bilans.aucun"))),
      el("p", { classe: "sous section" }, tAvec("bilans.source", { fichier: historique.fichier })),
    );
    return;
  }
  if (etat.vue === "partie") {
    vuePartie(corps);
  } else {
    vueHistorique(corps, historique);
  }
}

// ----- bilan d'une partie -----------------------------------------------------------------------------------------

function vuePartie(corps: HTMLElement): void {
  const partie = etat.choisie;
  if (partie === null) {
    corps.append(encadre("info", null, el("p", {}, t("bilans.aucune_partie_choisie"))));
    return;
  }
  const zone = el("section", { "aria-live": "polite" }, attente());
  corps.append(zone);
  const numero = ++derniereDemande;
  appeler<DetailBilan>("detail_bilan", { journal: partie.journal }).then(
    (detail) => {
      if (numero === derniereDemande) {
        zone.replaceChildren(...detailBilan(partie, detail));
      }
    },
    (erreur: unknown) => {
      if (numero === derniereDemande) {
        zone.replaceChildren(erreurBloc(messageErreur(erreur)));
      }
    },
  );
}

function etiquetteShaders(partie: Partie): HTMLElement | null {
  if (partie.shaders_prets === true) {
    return etiquette("ok", t("bilans.etiquette_prets"));
  }
  if (partie.shaders_prets === false) {
    return etiquette("refus", t("bilans.etiquette_non_prets"));
  }
  return null;
}

function detailBilan(partie: Partie, detail: DetailBilan): HTMLElement[] {
  const [titre, ...phrases] = detail.lignes;
  const morceaux = [partie.journal, partie.profil];
  if (partie.prereglage !== "") {
    morceaux.push(tAvec("bilans.sous_titre_prereglage", { prereglage: partie.prereglage }));
  }
  if (partie.paquet !== "") {
    morceaux.push(tAvec("bilans.sous_titre_paquet", { sha: partie.paquet }));
  }
  const prets = etiquetteShaders(partie);
  const tete = el(
    "div",
    { classe: "bloc-tete" },
    el(
      "div",
      {},
      el("h2", {}, titre ?? partie.journal),
      el(
        "ul",
        { classe: "meta" },
        ...morceaux.filter((m) => m !== "").map((m) => el("li", {}, m)),
        prets !== null && el("li", {}, prets),
      ),
    ),
  );
  const blocs: HTMLElement[] = [tete];
  if (detail.vraies_ips !== null) {
    const mesures = el("ul", { classe: "puces" });
    for (const phrase of phrases) {
      mesures.append(el("li", {}, phrase));
    }
    const chiffre = el(
      "p",
      { classe: "chiffre-cle" },
      el("span", { classe: "valeur" }, detail.vraies_ips),
      el("span", { classe: "libelle" }, t("bilan.libelle.vraies_ips")),
    );
    if (detail.tenue_pct !== null) {
      chiffre.append(
        jauge(detail.tenue_pct, "jauge", t("bilan.libelle.tenue")),
        el("span", { classe: "legende", "aria-hidden": "true" }, t("bilan.libelle.tenue")),
      );
    }
    blocs.push(el("div", { classe: "resume-partie section" }, chiffre, mesures));
  } else {
    for (const phrase of phrases) {
      blocs.push(el("p", {}, phrase));
    }
  }
  const encadres = el("div", { classe: "grille-2 section" });
  if (partie.shaders_prets === false) {
    encadres.append(encadre("avert", null, el("p", {}, t("bilan.shaders_non_prets"))));
  }
  const methode = el("ul", { classe: "puces" });
  for (const point of detail.methode) {
    methode.append(el("li", {}, point));
  }
  encadres.append(encadre("neutre", t("bilans.methode_titre"), methode));
  blocs.push(encadres);
  blocs.push(rapportLab(partie));
  return blocs;
}

/** Réponse de rapport_lab : le bloc de texte en anglais, prêt à copier. */
interface RapportLab {
  journal: string;
  texte: string;
}

/** Rapport du PortWatch Lab de la partie : calculé à la demande, montré en texte, copié par le bouton. Rien n'est envoyé. */
function rapportLab(partie: Partie): HTMLElement {
  const zone = el("div", { "aria-live": "polite" });
  const section = el(
    "section",
    { classe: "panneau section" },
    el("h3", {}, t("rapport_lab.fenetre_titre")),
    el("p", { classe: "sous" }, t("rapport_lab.aide_copie")),
  );
  const ouvrir = bouton(t("rapport_lab.bouton"), () => {
    zone.replaceChildren(attente());
    appeler<RapportLab>("rapport_lab", { journal: partie.journal }).then(
      (rapport) => {
        const retour = el("p", { classe: "sous", role: "status" });
        const copier = bouton(t("commun.copier"), () => {
          void navigator.clipboard
            .writeText(rapport.texte)
            .then(() => retour.replaceChildren(t("commun.copie_faite")))
            .catch((erreur: unknown) => retour.replaceChildren(messageErreur(erreur)));
        });
        zone.replaceChildren(
          el("pre", { classe: "pre" }, el("code", {}, rapport.texte)),
          el("div", { classe: "actions" }, copier),
          retour,
        );
      },
      (erreur: unknown) => zone.replaceChildren(erreurBloc(messageErreur(erreur))),
    );
  });
  section.append(el("div", { classe: "actions" }, ouvrir), zone);
  return section;
}

// ----- toutes les parties -----------------------------------------------------------------------------------------

function vueHistorique(corps: HTMLElement, historique: Historique): void {
  const profils: string[] = [];
  for (const partie of historique.parties) {
    if (partie.profil !== "" && !profils.includes(partie.profil)) {
      profils.push(partie.profil);
    }
  }
  if (!profils.includes(etat.profil)) {
    etat.profil = "";
  }

  const choix = el("select", { id: "bilans-profil" });
  choix.append(el("option", { value: "" }, t("bilans.tous_les_profils")));
  for (const profil of profils) {
    choix.append(el("option", { value: profil }, profil));
  }
  choix.value = etat.profil;
  choix.addEventListener("change", () => {
    etat.profil = choix.value;
    rendre();
  });
  const masquer = el("input", { type: "checkbox" });
  masquer.checked = etat.masquer;
  masquer.addEventListener("change", () => {
    etat.masquer = masquer.checked;
    rendre();
  });
  corps.append(
    el(
      "div",
      { classe: "barre-outils" },
      el("label", { for: "bilans-profil" }, t("bilans.filtre")),
      choix,
      el("label", { classe: "option" }, masquer, t("bilans.masquer_non_comparables")),
    ),
  );

  for (const moyenne of historique.moyennes) {
    if (etat.profil === "" || moyenne.profil === etat.profil) {
      corps.append(encadre("info", moyenne.texte, el("p", {}, moyenne.texte_ecart)));
    }
  }

  const parties = historique.parties.filter(
    (p) => (etat.profil === "" || p.profil === etat.profil) && !(etat.masquer && p.shaders_prets === false),
  );
  const colonnes: readonly [string, boolean][] = [
    [t("bilan.libelle.date"), false],
    [t("bilan.libelle.profil"), false],
    [t("bilan.libelle.prereglage"), false],
    [t("bilan.libelle.temps_mesure"), true],
    [t("bilan.libelle.vraies_ips"), true],
    [t("bilan.libelle.mediane"), true],
    [t("bilan.libelle.plus_lent"), true],
    [t("bilan.libelle.tenue"), true],
    [t("bilan.libelle.saccades"), true],
    [t("bilan.libelle.pire_image"), true],
    [t("bilan.libelle.fenetre"), false],
    [t("bilan.libelle.shaders_prets"), false],
  ];
  const tete = el("tr");
  for (const [libelle, nombre] of colonnes) {
    tete.append(el("th", nombre ? { scope: "col", classe: "n" } : { scope: "col" }, libelle));
  }
  tete.append(el("th", { scope: "col" }, el("span", { classe: "cache-visuel" }, t("bilans.voir"))));

  const lignes = el("tbody");
  for (const partie of parties) {
    const ligne = el(
      "tr",
      partie.shaders_prets === false ? { classe: "ecartee" } : {},
      cellule(partie.date, "nowrap"),
      cellule(partie.profil, "nowrap"),
      cellule(partie.prereglage),
      cellule(partie.temps_mesure, "n"),
      cellule(partie.vraies_ips, "n"),
      cellule(partie.mediane, "n"),
      cellule(partie.plus_lent, "n"),
      cellule(partie.tenue, "n"),
      cellule(partie.saccades, "n"),
      cellule(partie.pire_image, "n"),
      cellule(partie.fenetre),
      el("td", {}, etiquetteShaders(partie)),
      el(
        "td",
        {},
        partie.detail_possible &&
          bouton(
            t("bilans.voir"),
            () => {
              etat.choisie = partie;
              etat.vue = "partie";
              rendre();
            },
            "btn btn-petit",
          ),
      ),
    );
    lignes.append(ligne);
  }
  corps.append(
    el(
      "div",
      { classe: "defile section" },
      el(
        "table",
        {},
        el("caption", {}, tAvec("bilans.legende", { nombre: String(parties.length) })),
        el("thead", {}, tete),
        lignes,
      ),
    ),
  );

  const source = el("p", { classe: "sous" }, tAvec("bilans.source", { fichier: historique.fichier }));
  if (historique.entete_ancien) {
    source.append(" ", t("bilans.entete_ancien"));
  }
  corps.append(source);
}

export const pageBilans: Page = {
  id: "bilans",
  cleOnglet: "onglet.bilans",
  ordre: 40,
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
