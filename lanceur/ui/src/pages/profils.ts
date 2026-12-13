// Page Profils (maquettes/profils.html, état « fiche d'un profil ») : les profils valides de la racine et les fichiers
// refusés avec leur raison, la fiche du profil choisi (paquet en lecture seule, copie des sauvegardes, cache et
// lancement, instantanés), son essai à blanc avec les 12 vérifications, et les dossiers protégés.

import { type Page, allerA } from "../coquille.js";
import { bouton, chemin, el, encadre, etiquette } from "../dom.js";
import { texteErreur } from "../tauri.js";
import { t, tv } from "../textes.js";
import {
  COMMANDE_TEXTES,
  type EssaiVue,
  type ListeProfils,
  type ProfilVue,
  choisirProfil,
  essayerProfil,
  listerProfils,
  profilAMontrer,
} from "./lanceur.js";
import { detailsEssai, listeVerifications, phraseVerdict, resumeVerifications } from "./vues-lanceur.js";
import { actionsProfils, enregistrementPaquet, messageProfilAjoute } from "./complements.js";

/** Ligne de fiche : libellé et valeur. */
function ligneFiche(libelle: string, ...valeur: (Node | string | null)[]): HTMLElement[] {
  return [el("dt", null, libelle), el("dd", null, ...valeur)];
}

/** Titre de section avec sa précision (« ouvert en lecture seule »). */
function titreSection(titre: string, precision: string | null = null): HTMLElement {
  return el("h2", null, titre, precision === null ? null : el("span", "compte", precision));
}

class EcranProfils {
  private actif = true;
  private liste: ListeProfils | null = null;
  private profil: ProfilVue | undefined;
  private essai: EssaiVue | null = null;
  private numeroEssai = 0;

  private readonly zoneListe = el("div", "volet-liste");
  private readonly zoneFiche = el("div", "volet-fiche");
  private readonly zoneEssai = el("div", "zone-essai");

  constructor(private readonly conteneur: HTMLElement) {}

  async demarrer(demande: string | undefined): Promise<void> {
    this.conteneur.append(el("div", "tete-page", el("h1", null, t("profils.titre")), actionsProfils()), el("div", null, messageProfilAjoute()));
    try {
      this.liste = await listerProfils();
    } catch (erreur) {
      this.conteneur.append(encadre("refus", null, el("p", null, texteErreur(erreur))));
      return;
    }
    if (!this.actif) {
      return;
    }
    const liste = this.liste;
    this.profil = profilAMontrer(liste, demande);
    this.conteneur.append(el("div", "deux-volets", this.zoneListe, this.zoneFiche), this.dossiersProteges(liste));
    this.dessinerListe();
    this.dessinerFiche();
  }

  quitter(): void {
    this.actif = false;
  }

  // ----- Liste des profils -------------------------------------------------------------------------------------

  private dessinerListe(): void {
    const liste = this.liste;
    if (liste === null) {
      return;
    }
    this.zoneListe.replaceChildren();
    if (liste.profils.length === 0) {
      this.zoneListe.append(encadre("info", null, el("p", null, tv("profils.aucun", { dossier: liste.dossier }))));
    } else {
      const ul = el("ul", "liste-profils");
      ul.setAttribute("aria-label", t("profils.liste"));
      for (const profil of liste.profils) {
        const item = el(
          "button",
          "profil-item",
          el("span", "nom-profil", profil.nom),
          el("span", "sous", profil.libelle),
          profil.par_defaut ? etiquette("info", t("profils.par_defaut")) : null,
        );
        item.type = "button";
        item.addEventListener("click", () => this.choisir(profil));
        if (profil.nom === this.profil?.nom) {
          item.setAttribute("aria-current", "true");
        }
        ul.append(el("li", null, item));
      }
      this.zoneListe.append(ul);
    }
    if (liste.refuses.length > 0) {
      const refuses = el("ul", "liste-refuses");
      for (const refuse of liste.refuses) {
        refuses.append(
          el(
            "li",
            null,
            el(
              "div",
              "encadre refus",
              el("span", "titre-encadre", refuse.fichier),
              etiquette("refus", t("profils.refuse")),
              el("p", "sous", refuse.raison),
            ),
          ),
        );
      }
      this.zoneListe.append(el("section", "section", el("h2", null, t("profils.refuses_titre")), refuses));
    }
  }

  private choisir(profil: ProfilVue): void {
    this.profil = profil;
    this.essai = null;
    this.numeroEssai++;
    choisirProfil(profil.nom);
    this.dessinerListe();
    this.dessinerFiche();
  }

  // ----- Fiche -------------------------------------------------------------------------------------------------

  private dessinerFiche(): void {
    const profil = this.profil;
    const zone = this.zoneFiche;
    zone.replaceChildren();
    if (profil === undefined) {
      return;
    }

    const empreinte = profil.sha256 ?? `${profil.sha256_debut}…`;
    const dll =
      profil.dll_attendues === null
        ? [el("span", null, t("profils.dll_non_relevees"))]
        : [
            el("span", null, ...profil.dll_attendues.flatMap((nom, rang) => (rang === 0 ? [chemin(nom)] : [", ", chemin(nom)]))),
            el("p", "sous", t("profils.dll_aide")),
          ];
    zone.append(
      el(
        "div",
        "fiche-tete",
        el("div", null, el("h2", "nom-profil", profil.nom), el("p", "sous texte-court", profil.libelle)),
        el(
          "div",
          "actions",
          bouton(t("jouer.bouton_essai"), () => void this.faireEssai(), "btn", "essai"),
          bouton(t("profils.jouer_avec"), () => allerA("jouer", { profil: profil.nom }), "btn btn-primaire", "jouer"),
        ),
      ),
    );
    zone.append(
      el(
        "section",
        "section",
        titreSection(t("jouer.paquet"), t("profils.lecture_seule")),
        el(
          "dl",
          "fiche",
          ...ligneFiche(t("profils.libelle.dossier"), chemin(profil.paquet)),
          ...ligneFiche(
            t("profils.libelle.exe"),
            chemin(profil.exe),
            el("span", "sous en-ligne", tv("profils.famille", { famille: profil.famille })),
            profil.options_connues.length === 0
              ? null
              : el("p", "sous", tv("profils.options_connues", { liste: profil.options_connues.join(", ") })),
          ),
          ...ligneFiche(
            t("profils.libelle.couche"),
            profil.version_couche === null
              ? el("span", "discret", t("profils.couche_inconnue"))
              : el("strong", null, profil.version_couche),
          ),
          ...ligneFiche(t("profils.libelle.empreinte"), el("span", "empreinte", empreinte)),
          ...ligneFiche(t("profils.libelle.dll"), ...dll),
        ),
        enregistrementPaquet(profil.nom, profil.paquet),
      ),
    );

    zone.append(
      el(
        "section",
        "section",
        titreSection(t("jouer.sauvegardes"), t("profils.jeu_voit_copie")),
        el(
          "dl",
          "fiche",
          ...ligneFiche(
            t("profils.libelle.copie"),
            el("div", "ligne", chemin(profil.donnees), etiquette("info", t("jouer.une_copie"))),
            el("p", "sous", tv("profils.source_protegee", { dossier: profil.source })),
          ),
          ...ligneFiche(
            t("prereglage.titre"),
            el("strong", null, profil.prereglage),
            profil.prereglage_description === "" ? null : el("p", "sous", profil.prereglage_description),
          ),
          ...ligneFiche(t("jouer.rendu"), el("span", "apercu-rendu", profil.apercu_rendu)),
        ),
      ),
    );

    const variables =
      profil.variables.length === 0
        ? t("commun.aucun")
        : el("div", "variables", ...profil.variables.map(([nom, valeur]) => el("div", null, el("code", null, `${nom}=${valeur}`))));
    zone.append(
      el(
        "section",
        "section",
        titreSection(t("profils.section_lancement")),
        el(
          "dl",
          "fiche serree",
          ...ligneFiche(t("profils.libelle.jeu"), profil.jeu === null ? el("span", "discret", t("profils.jeu_game_dir")) : chemin(profil.jeu)),
          ...ligneFiche(t("profils.libelle.cache"), chemin(profil.cache)),
          ...ligneFiche(t("profils.libelle.travail"), chemin(profil.dossier_de_travail)),
          ...ligneFiche(
            t("profils.libelle.variables"),
            variables,
            profil.code_tiers ? etiquette("avert", t("jouer.code_tiers")) : null,
          ),
          ...ligneFiche(t("profils.libelle.arguments"), el("code", null, profil.arguments.join(" "))),
          ...ligneFiche(
            t("profils.libelle.seuil"),
            profil.seuil_pipelines === 0 ? t("verif.shaders_sans_controle") : tv("profils.seuil", { seuil: profil.seuil }),
          ),
          ...(profil.notes.length > 0
            ? ligneFiche(t("profils.libelle.notes"), ...profil.notes.map((note) => el("p", null, note)))
            : []),
        ),
      ),
    );

    zone.append(this.zoneEssai);
    this.dessinerEssai();
    zone.append(this.instantanes(profil));
  }

  private instantanes(profil: ProfilVue): HTMLElement {
    const gardes = this.liste?.instantanes_gardes ?? 0;
    const section = el(
      "section",
      "section",
      titreSection(t("instantanes.titre")),
      el("p", "sous", tv("instantanes.gardes", { nombre: gardes })),
    );
    if (profil.instantanes.length === 0) {
      section.append(el("p", "sous", t("instantanes.aucun")));
    } else {
      section.append(el("ul", "puces", ...profil.instantanes.map((nom) => el("li", null, chemin(nom)))));
    }
    return section;
  }

  // ----- Essai à blanc -----------------------------------------------------------------------------------------

  private async faireEssai(): Promise<void> {
    const profil = this.profil;
    if (profil === undefined) {
      return;
    }
    const numero = ++this.numeroEssai;
    this.essai = null;
    this.zoneEssai.replaceChildren(
      el("section", "section", titreSection(t("profils.essai_titre")), el("p", "sous attente", t("jouer.verification_en_cours"))),
    );
    let message: string | null = null;
    try {
      const essai = await essayerProfil(profil.nom);
      if (!this.actif || numero !== this.numeroEssai) {
        return;
      }
      this.essai = essai;
    } catch (erreur) {
      if (!this.actif || numero !== this.numeroEssai) {
        return;
      }
      message = texteErreur(erreur);
    }
    this.dessinerEssai(message);
  }

  private dessinerEssai(message: string | null = null): void {
    this.zoneEssai.replaceChildren();
    const essai = this.essai;
    if (essai === null && message === null) {
      return;
    }
    const section = el("section", "section", titreSection(t("profils.essai_titre")));
    if (message !== null) {
      section.append(encadre("refus", null, el("p", null, message)));
    }
    if (essai !== null) {
      section.append(
        el("div", "panneau sas", phraseVerdict(essai), resumeVerifications(essai), listeVerifications(essai.verdicts)),
      );
      section.append(detailsEssai(essai));
    }
    this.zoneEssai.append(section);
  }

  // ----- Dossiers protégés -------------------------------------------------------------------------------------

  private dossiersProteges(liste: ListeProfils): HTMLElement {
    const proteges: { dossier: string; profils: string[] }[] = [];
    const ajouter = (dossier: string, profil: string | null): void => {
      const deja = proteges.find((protege) => protege.dossier.toLowerCase() === dossier.toLowerCase());
      const entree = deja ?? { dossier, profils: [] };
      if (deja === undefined) {
        proteges.push(entree);
      }
      if (profil !== null && !entree.profils.includes(profil)) {
        entree.profils.push(profil);
      }
    };
    for (const profil of liste.profils) {
      ajouter(profil.source, profil.nom);
      for (const dossier of profil.dossiers_proteges) {
        ajouter(dossier, profil.nom);
      }
    }
    for (const dossier of liste.dossiers_proteges) {
      ajouter(dossier, null);
    }
    const puces = el(
      "ul",
      "liste-proteges",
      ...proteges.map((protege) =>
        el(
          "li",
          null,
          chemin(protege.dossier),
          protege.profils.length > 0 ? el("span", "sous", protege.profils.join(", ")) : null,
        ),
      ),
    );
    return el(
      "section",
      "bloc",
      el("h2", null, t("profils.dossiers_proteges")),
      proteges.length > 0 ? puces : el("p", "sous", t("commun.aucun")),
      el("p", "sous texte-court", t("profils.proteges_aide")),
      el("p", "sous", tv("profils.racine", { dossier: liste.racine })),
    );
  }
}

let ecran: EcranProfils | null = null;

export const pageProfils: Page = {
  id: "profils",
  ordre: 20,
  cleOnglet: "onglet.profils",
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur, parametres) {
    ecran?.quitter();
    const nouvel = new EcranProfils(conteneur);
    ecran = nouvel;
    return nouvel.demarrer(parametres["profil"]);
  },
  quitter() {
    ecran?.quitter();
    ecran = null;
  },
};
