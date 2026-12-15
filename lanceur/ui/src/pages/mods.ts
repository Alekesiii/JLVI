// Onglet Mods (lanceur 0.4.0) : les fichiers .dll et .asi que l'utilisateur pose lui-même dans le dossier de mods du
// profil, activés un par un, et donnés à la couche par LARP_SCRIPT_HOOKS. La prise en charge est allumée par défaut,
// avec zéro mod : le dossier est créé vide, et rien n'est chargé tant qu'un fichier n'est pas activé. Activer un
// fichier passe par l'avertissement (code tiers, jeu en ligne, à tes risques). JLVI ne télécharge rien, ne copie rien
// et ne lance rien : il lit le dossier et écrit seulement son état (jlvi-ui/src/commandes_outils.rs, jlvi_core::mods).

import type { Page } from "../coquille.js";
import { bouton, chemin, el, encadre, erreurBloc, etiquette, segment } from "../dom.js";
import { appeler, texteErreur } from "../tauri.js";
import { t, tv } from "../textes.js";

/** Commande Rust qui rend les textes de cette page et des sections de outils.ts (CLES_OUTILS). */
const COMMANDE_TEXTES = "textes_outils";

interface ModVue {
  relatif: string;
  nom: string;
  extension: string;
  sous_dossier: string;
  taille: number;
  actif: boolean;
}

interface ListeVue {
  dossier: string;
  prise_en_charge: boolean;
  mods: ModVue[];
  absents: string[];
  coupee: boolean;
}

interface ModsVue {
  profils: string[];
  profil: string | null;
  liste: ListeVue | null;
  couche_compatible: boolean;
  message: string | null;
}

let conteneurActif: HTMLElement | null = null;
let derniereDemande = 0;

/** Taille en Ko, au moins 1. */
function ko(octets: number): number {
  return Math.max(1, Math.round(octets / 1024));
}

async function charger(appel: () => Promise<ModsVue>): Promise<void> {
  const conteneur = conteneurActif;
  if (conteneur === null) {
    return;
  }
  const numero = ++derniereDemande;
  try {
    const vue = await appel();
    if (numero === derniereDemande && conteneurActif === conteneur) {
      dessiner(conteneur, vue, null);
    }
  } catch (erreur) {
    if (numero === derniereDemande && conteneurActif === conteneur) {
      const zone = conteneur.querySelector<HTMLElement>("#mods-message");
      if (zone === null) {
        conteneur.append(erreurBloc(texteErreur(erreur)));
      } else {
        zone.replaceChildren(erreurBloc(texteErreur(erreur)));
      }
    }
  }
}

/** Confirmation avant d'activer un fichier : l'avertissement, en entier, puis « Activer ». */
function confirmerActivation(zone: HTMLElement, profil: string, mod: ModVue): void {
  zone.replaceChildren(
    encadre(
      "avert",
      t("mods.page.confirmer_titre"),
      el("p", null, tv("mods.page.confirmer_texte", { fichier: mod.relatif, profil })),
      el("p", "sous texte-court", t("mods.page.avertissement")),
      el(
        "div",
        "actions",
        bouton(
          t("mods.page.confirmer_bouton"),
          () =>
            void charger(() =>
              appeler<ModsVue>("activer_mod", { profil, fichier: mod.relatif, actif: true, confirme: true }),
            ),
          "btn btn-danger",
        ),
        bouton(t("commun.annuler"), () => zone.replaceChildren(), "btn"),
      ),
    ),
  );
}

function tableau(profil: string, liste: ListeVue, zone: HTMLElement): HTMLElement {
  const lignes = liste.mods.map((mod) =>
    el(
      "tr",
      null,
      el("td", null, el("code", null, mod.nom)),
      el("td", mod.sous_dossier === "" ? "discret" : null, mod.sous_dossier === "" ? "—" : mod.sous_dossier),
      el("td", "nowrap", tv("mods.page.taille_ko", { nombre: ko(mod.taille) })),
      el("td", null, mod.actif ? etiquette("avert", t("mods.page.actif")) : etiquette("neutre", t("mods.page.inactif"))),
      el(
        "td",
        null,
        mod.actif
          ? bouton(
              t("mods.page.desactiver"),
              () =>
                void charger(() =>
                  appeler<ModsVue>("activer_mod", { profil, fichier: mod.relatif, actif: false, confirme: false }),
                ),
              "btn btn-petit",
            )
          : bouton(t("mods.page.activer"), () => confirmerActivation(zone, profil, mod), "btn btn-petit"),
      ),
    ),
  );
  return el(
    "div",
    "defile",
    el(
      "table",
      null,
      el(
        "thead",
        null,
        el(
          "tr",
          null,
          el("th", { scope: "col" }, t("mods.page.colonne_fichier")),
          el("th", { scope: "col" }, t("mods.page.colonne_dossier")),
          el("th", { scope: "col" }, t("mods.page.colonne_taille")),
          el("th", { scope: "col" }, t("mods.page.colonne_etat")),
          el("th", { scope: "col" }, ""),
        ),
      ),
      el("tbody", null, ...lignes),
    ),
  );
}

function dessiner(conteneur: HTMLElement, vue: ModsVue, erreur: string | null): void {
  const tete = el("div", "tete-page", el("h1", null, t("mods.page.titre")));
  const message = el("div", { id: "mods-message", "aria-live": "polite" });
  if (erreur !== null) {
    message.append(erreurBloc(erreur));
  } else if (vue.message !== null) {
    message.append(encadre("ok", null, el("p", null, vue.message)));
  }
  const avertissement = encadre(
    "avert",
    t("mods.page.avertissement_titre"),
    el("p", null, t("mods.page.avertissement")),
  );
  conteneur.replaceChildren(tete, el("p", "sous texte-court", t("mods.page.intro")), avertissement);
  if (vue.profil === null || vue.liste === null) {
    conteneur.append(encadre("info", null, el("p", null, t("mods.page.aucun_profil"))), message);
    return;
  }
  const profil = vue.profil;
  const liste = vue.liste;
  const choix = el("select", { id: "mods-profil" });
  for (const nom of vue.profils) {
    const option = el("option", { value: nom }, nom);
    option.selected = nom === profil;
    choix.append(option);
  }
  choix.addEventListener("change", () => void charger(() => appeler<ModsVue>("lister_mods", { profil: choix.value })));
  tete.append(
    el("div", "ligne", el("label", { for: "mods-profil" }, t("mods.page.profil")), choix),
    bouton(t("mods.page.relire"), () => void charger(() => appeler<ModsVue>("lister_mods", { profil })), "btn", "relire"),
  );
  const priseEnCharge = segment(
    t("mods.page.prise_en_charge"),
    [
      { valeur: "oui", texte: t("mods.page.allumer") },
      { valeur: "non", texte: t("mods.page.eteindre") },
    ],
    liste.prise_en_charge ? "oui" : "non",
    (valeur) =>
      void charger(() => appeler<ModsVue>("prise_en_charge_mods", { profil, actif: valeur === "oui" })),
  );
  const zoneConfirmation = el("div", { "aria-live": "polite" });
  const blocs: (HTMLElement | string)[] = [
    el("p", "sous", t("mods.page.dossier"), " ", chemin(liste.dossier)),
    el(
      "div",
      "barre-outils",
      el("span", "discret", t("mods.page.prise_en_charge")),
      priseEnCharge,
    ),
    el("p", "sous texte-court", t("mods.page.prise_en_charge_aide")),
  ];
  if (!liste.prise_en_charge) {
    blocs.push(encadre("info", null, el("p", null, t("mods.page.eteinte"))));
  }
  if (!vue.couche_compatible) {
    blocs.push(encadre("info", null, el("p", null, t("mods.page.sans_couche"))));
  }
  blocs.push(
    liste.mods.length === 0
      ? encadre("info", null, el("p", null, t("mods.page.aucun")))
      : tableau(profil, liste, zoneConfirmation),
  );
  if (liste.absents.length > 0) {
    blocs.push(encadre("avert", null, el("p", null, tv("mods.page.absents", { liste: liste.absents.join(", ") }))));
  }
  if (liste.coupee) {
    blocs.push(el("p", "sous", tv("mods.page.coupee", { nombre: liste.mods.length })));
  }
  conteneur.append(message, el("section", "section", ...blocs), zoneConfirmation);
}

export const pageMods: Page = {
  id: "mods",
  cleOnglet: "onglet.mods",
  // Groupe du bas, après Touches : les raccourcis Ctrl+1 à Ctrl+0 des dix premiers onglets ne bougent pas.
  ordre: 93,
  icone: "composants",
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur: HTMLElement): void {
    conteneurActif = conteneur;
    conteneur.replaceChildren(
      el("div", "tete-page", el("h1", null, t("mods.page.titre"))),
      el("p", "sous attente", t("commun.patienter")),
    );
    void charger(() => appeler<ModsVue>("lister_mods", { profil: null }));
  },
  quitter(): void {
    conteneurActif = null;
    derniereDemande++;
  },
};
