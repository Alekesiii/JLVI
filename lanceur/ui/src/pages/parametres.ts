// Page Paramètres (jalon 214 b) : tous les réglages de jlvi.json et du profil choisi, construits depuis le schéma du
// cœur (jlvi_core::edition, commande parametres_schema) : sections Réglages de JLVI, Profil choisi et Variables.
// Chaque champ montre son libellé, sa description, sa valeur, ses valeurs permises, sa valeur par défaut et l'effet d'un
// changement ; « Enregistrer » et « Valeur par défaut » passent par les refus du cœur, dont le message s'affiche sous le
// champ. Le mode avancé montre les champs avancés, avec un avertissement. Les profils se créent, se dupliquent, se
// renomment et se suppriment (avec confirmation) ; la configuration s'exporte et s'importe par un chemin de fichier
// .json saisi, contrôlé par le cœur (Tauri sans plugin n'a pas de boîte de dialogue de fichiers).

import { type Page, allerA } from "../coquille.js";
import { bouton, chemin, el, encadre, etiquette } from "../dom.js";
import { appeler, texteErreur } from "../tauri.js";
import { t, tv } from "../textes.js";
import { quitterMisesAJour, sectionMisesAJour } from "./mises-a-jour.js";
import { sectionVariablesDiagnostic } from "./outils.js";
import { confirmer } from "./vues-lanceur.js";

/** Commande Rust qui rend les textes de la page (clés listées dans jlvi-ui/src/commandes_parametres.rs). */
const COMMANDE_TEXTES = "textes_parametres";

// ----- Ce que rend jlvi_core::edition (sérialisé par serde) ------------------------------------------------------

/** Valeur d'un champ : null s'il n'est pas posé, liste de textes, ou objet des variables dans leur ordre. */
type Valeur = null | string | number | boolean | readonly string[] | Readonly<Record<string, string>>;

interface Genre {
  readonly genre: string;
  readonly minimum?: number;
  readonly maximum?: number;
  readonly valeurs?: readonly string[];
}

interface Description {
  readonly cle: string;
  readonly cible: "reglages" | "profil";
  readonly libelle: string;
  readonly cle_libelle: string | null;
  readonly description: string;
  readonly genre: Genre;
  readonly texte_genre: string;
  readonly obligatoire: boolean;
  readonly defaut_possible: boolean;
  readonly defaut: Valeur;
  readonly texte_defaut: string;
  readonly redemarrage: "aucun" | "partie" | "lanceur";
  readonly texte_redemarrage: string;
  readonly avance: boolean;
  readonly modifiable: boolean;
  readonly ecriture: boolean;
  readonly code_tiers: boolean;
  readonly tenue: boolean;
  readonly connue: boolean;
  /** Valeur proposée à l'ajout de la variable (dossier des captures sous la racine de JLVI). */
  readonly suggestion: string | null;
}

interface Lecture extends Description {
  readonly valeur: Valeur;
  readonly texte_valeur: string;
  readonly est_defaut: boolean;
}

interface Schema {
  readonly reglages: readonly Description[];
  readonly profil: readonly Description[];
  readonly variables: readonly Description[];
}

interface FicheProfil {
  readonly nom: string;
  readonly fichier: string;
  readonly champs: readonly Lecture[];
  readonly variables: readonly Lecture[];
}

interface ParametresVue {
  readonly reglages: { readonly fichier: string; readonly champs: readonly Lecture[] };
  readonly racine: string;
  readonly dossier_profils: string;
  readonly profils: readonly string[];
  readonly refuses: readonly { readonly fichier: string; readonly raison: string }[];
  readonly profil_par_defaut: string | null;
  readonly export_propose: string;
}

interface CompteRendu {
  readonly ecrits: readonly string[];
  readonly instantanes: readonly string[];
  readonly mis_de_cote: readonly string[];
  readonly avertissements: readonly string[];
  readonly redemarrage: "aucun" | "partie" | "lanceur";
  readonly nombre: number;
}

/** Texte d'un échec rendu par une commande : son message français. */
function messageEchec(erreur: unknown): string {
  if (typeof erreur === "object" && erreur !== null && "message" in erreur) {
    const message = (erreur as { message: unknown }).message;
    if (typeof message === "string") {
      return message;
    }
  }
  return texteErreur(erreur);
}

/** Bloc d'erreur annoncé tout de suite. */
function blocErreur(message: string): HTMLElement {
  return el("div", { classe: "encadre refus", role: "alert" }, el("p", null, message));
}

// ----- Saisie d'un champ ------------------------------------------------------------------------------------------

/** Contrôle de saisie d'un champ, et lecture de la saisie telle que le cœur l'attend. */
interface Saisie {
  readonly element: HTMLElement;
  lire(): string;
}

/** Types qui se saisissent en liste, une valeur par ligne, envoyée en liste JSON. */
const GENRES_LISTE = new Set(["liste_de_chemins", "liste_de_textes", "liste_options", "liste_dll", "arguments"]);

/** Liste déroulante ; une valeur non posée apparaît en tête, choisie et non sélectionnable. */
function liste(libelle: string, options: readonly (readonly [string, string])[], valeur: string | null): Saisie {
  const select = el("select", { "aria-label": libelle });
  if (valeur === null) {
    const absente = el("option", { value: "", disabled: "", selected: "" }, t("parametres.valeur.absente"));
    select.append(absente);
  }
  for (const [code, texte] of options) {
    const option = el("option", { value: code }, texte);
    if (code === valeur) {
      option.selected = true;
    }
    select.append(option);
  }
  return { element: select, lire: () => select.value };
}

/** Libellés des valeurs des champs à choix qui en ont (la langue) ; les autres choix s'affichent tels quels. */
const LIBELLES_CHOIX: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  langue: {
    en: "parametres.valeur.langue.en",
    fr: "parametres.valeur.langue.fr",
    auto: "parametres.valeur.langue.auto",
  },
};

/** Libellé d'une valeur de choix : son texte s'il en a un, sinon la valeur elle-même. */
function libelleChoix(cle: string, valeur: string): string {
  const cleTexte = LIBELLES_CHOIX[cle]?.[valeur];
  return cleTexte === undefined ? valeur : t(cleTexte);
}

/**
 * Après l'écriture d'un champ de jlvi.json : si c'est la langue et qu'elle a changé, la fenêtre se recharge sur cette
 * page, dans la nouvelle langue (le cœur l'a déjà choisie pour tout le processus). Les autres champs passent tels quels.
 */
async function apresLangue(cle: string, ecriture: Promise<CompteRendu>): Promise<CompteRendu> {
  const compte = await ecriture;
  if (cle === "langue" && compte.ecrits.length > 0) {
    location.reload();
  }
  return compte;
}

/** Le contrôle de saisie qui convient au type du champ, rempli avec sa valeur actuelle. */
function saisiePour(lecture: Lecture): Saisie {
  const genre = lecture.genre;
  const valeur = lecture.valeur;
  const texteValeur = typeof valeur === "string" || typeof valeur === "number" ? String(valeur) : null;
  if (genre.genre === "choix" && genre.valeurs !== undefined) {
    return liste(lecture.libelle, genre.valeurs.map((v) => [v, libelleChoix(lecture.cle, v)] as const), texteValeur);
  }
  if (genre.genre === "booleen") {
    const actuelle = typeof valeur === "boolean" ? String(valeur) : null;
    return liste(lecture.libelle, [["true", t("commun.oui")], ["false", t("commun.non")]], actuelle);
  }
  if (genre.genre === "interrupteur") {
    return liste(lecture.libelle, [["0", "0"], ["1", "1"]], texteValeur);
  }
  if (genre.genre === "reglages") {
    // Un réglage par ligne, « NOM=valeur », envoyé en objet JSON dans l'ordre des lignes.
    const paires = typeof valeur === "object" && valeur !== null && !Array.isArray(valeur) ? Object.entries(valeur) : [];
    const zone = el("textarea", { rows: String(Math.min(8, Math.max(3, paires.length + 1))), "aria-label": lecture.libelle });
    zone.value = paires.map(([nom, texte]) => `${nom}=${String(texte)}`).join("\n");
    return {
      element: zone,
      lire: () => {
        const objet: Record<string, string> = {};
        for (const ligne of zone.value.split(/\r?\n/)) {
          const egal = ligne.indexOf("=");
          if (ligne.trim() !== "" && egal > 0) {
            objet[ligne.slice(0, egal).trim()] = ligne.slice(egal + 1).trim();
          }
        }
        return JSON.stringify(objet);
      },
    };
  }
  if (GENRES_LISTE.has(genre.genre)) {
    const lignes = Array.isArray(valeur) ? (valeur as readonly string[]) : [];
    const zone = el("textarea", { rows: String(Math.min(8, Math.max(3, lignes.length + 1))), "aria-label": lecture.libelle });
    zone.value = lignes.join("\n");
    return {
      element: zone,
      lire: () =>
        JSON.stringify(
          zone.value
            .split(/\r?\n/)
            .map((ligne) => ligne.trim())
            .filter((ligne) => ligne !== ""),
        ),
    };
  }
  const champ = el("input", { type: "text", spellcheck: "false", "aria-label": lecture.libelle });
  if (genre.genre === "entier") {
    champ.inputMode = "numeric";
  }
  champ.value = texteValeur ?? "";
  return { element: champ, lire: () => champ.value };
}

/** Étiquettes d'un champ : par défaut, avancé, fixe, code tiers, tenue par JLVI, inconnue. */
function marques(lecture: Lecture): HTMLElement[] {
  const marques: HTMLElement[] = [];
  if (lecture.est_defaut && lecture.modifiable) {
    marques.push(etiquette("neutre", t("parametres.marque.defaut")));
  }
  if (lecture.avance) {
    marques.push(etiquette("avert", t("parametres.marque.avance")));
  }
  if (!lecture.modifiable) {
    marques.push(etiquette("neutre", t("parametres.marque.fixe")));
  }
  if (lecture.code_tiers) {
    marques.push(etiquette("avert", t("parametres.marque.code_tiers")));
  }
  if (lecture.tenue) {
    marques.push(etiquette("info", t("parametres.marque.tenue")));
  }
  if (!lecture.connue) {
    marques.push(etiquette("avert", t("parametres.marque.inconnue")));
  }
  return marques;
}

/** Ce qu'un champ sait faire : enregistrer une saisie, revenir à la valeur par défaut (ou retirer la variable). */
interface ActionsChamp {
  enregistrer(saisie: string): Promise<CompteRendu>;
  defaut(): Promise<CompteRendu>;
  /** « Retirer » au lieu de « Valeur par défaut » (variable du profil). */
  readonly retirer: boolean;
  /** Faux : le champ est montré sans contrôle (avancé hors du mode avancé). */
  readonly modifiable: boolean;
}

// ----- Page ---------------------------------------------------------------------------------------------------------

class EcranParametres {
  private actif = true;
  private avance = false;
  private schema: Schema | null = null;
  private vue: ParametresVue | null = null;
  private fiche: FicheProfil | null = null;
  private profil: string | null = null;
  private erreurProfil: string | null = null;

  private readonly zoneAvertissement = el("div");
  private readonly zoneEtat = el("div", { role: "status" });
  private readonly zoneReglages = el("section", { classe: "section", id: "parametres-reglages" });
  private readonly zoneProfil = el("section", { classe: "section", id: "parametres-profil" });
  private readonly zoneVariables = el("section", { classe: "section", id: "parametres-variables" });
  private readonly zoneEchange = el("section", { classe: "bloc", id: "parametres-echange" });

  constructor(private readonly conteneur: HTMLElement) {}

  async demarrer(): Promise<void> {
    const interrupteur = el("input", { type: "checkbox", id: "mode-avance" });
    interrupteur.addEventListener("change", () => {
      this.avance = interrupteur.checked;
      this.dessiner();
    });
    this.conteneur.append(
      el(
        "div",
        "tete-page",
        el("h1", null, t("parametres.page.titre")),
        // Les touches du clavier et de la souris ont leur page (bindings.ini de la couche, par profil).
        bouton(t("parametres.page.touches"), () => allerA("touches"), "btn btn-petit", "clavier"),
        el("label", { classe: "option", for: "mode-avance" }, interrupteur, t("parametres.page.mode_avance")),
      ),
      el("p", "sous texte-court", t("parametres.page.introduction")),
      this.zoneAvertissement,
      this.zoneEtat,
      el("p", { classe: "sous attente", role: "status" }, t("commun.patienter")),
    );
    try {
      this.schema = await appeler<Schema>("parametres_schema");
      await this.relire();
    } catch (erreur) {
      if (this.actif) {
        this.conteneur.replaceChildren(el("div", "tete-page", el("h1", null, t("parametres.page.titre"))), blocErreur(messageEchec(erreur)));
      }
      return;
    }
    if (!this.actif) {
      return;
    }
    this.conteneur.querySelector(".attente")?.remove();
    // Section Mises à jour (mises-a-jour.ts) : réglage de la recherche au démarrage, recherche, téléchargement vérifié
    // et installation, après un clic.
    this.conteneur.append(this.zoneReglages, this.zoneProfil, this.zoneVariables, this.zoneEchange, sectionMisesAJour());
    this.dessiner();
  }

  quitter(): void {
    this.actif = false;
    quitterMisesAJour();
  }

  /** Relit jlvi.json, les profils et la fiche du profil choisi. */
  private async relire(): Promise<void> {
    const vue = await appeler<ParametresVue>("parametres_lire");
    this.vue = vue;
    if (this.profil === null || !vue.profils.includes(this.profil)) {
      const parDefaut = vue.profils.find((nom) => nom.toLowerCase() === (vue.profil_par_defaut ?? "").toLowerCase());
      this.profil = parDefaut ?? vue.profils[0] ?? null;
    }
    await this.relireProfil();
  }

  private async relireProfil(): Promise<void> {
    this.fiche = null;
    this.erreurProfil = null;
    if (this.profil === null) {
      return;
    }
    try {
      this.fiche = await appeler<FicheProfil>("parametres_lire_profil", { profil: this.profil });
    } catch (erreur) {
      this.erreurProfil = messageEchec(erreur);
    }
  }

  private dessiner(): void {
    if (!this.actif) {
      return;
    }
    this.zoneAvertissement.replaceChildren(
      this.avance ? encadre("avert", t("parametres.page.mode_avance"), el("p", null, t("parametres.page.avertissement_avance"))) : "",
    );
    this.dessinerReglages();
    this.dessinerProfil();
    this.dessinerVariables();
    this.dessinerEchange();
  }

  // ----- Compte rendu d'une écriture --------------------------------------------------------------------------

  /** Compte rendu d'une écriture : titre facultatif, fichiers écrits, anciennes versions gardées, effet, avertissements. */
  private compteRendu(compte: CompteRendu, titre: string | null): HTMLElement[] {
    const lignes: HTMLElement[] = titre === null ? [] : [el("p", null, el("strong", null, titre))];
    if (compte.ecrits.length === 0 && compte.mis_de_cote.length === 0) {
      lignes.push(el("p", null, t("parametres.page.inchange")));
    }
    for (const fichier of compte.ecrits) {
      lignes.push(el("p", null, tv("parametres.page.enregistre", { fichier })));
    }
    for (const fichier of compte.instantanes) {
      lignes.push(el("p", "sous", tv("parametres.page.instantane", { fichier })));
    }
    for (const fichier of compte.mis_de_cote) {
      lignes.push(el("p", "sous", tv("parametres.page.mis_de_cote", { fichier })));
    }
    const effet = this.texteEffet(compte.redemarrage);
    if (effet !== null && compte.ecrits.length > 0) {
      lignes.push(el("p", "sous", tv("parametres.page.effet", { valeur: effet })));
    }
    return [
      el("div", { classe: "encadre ok", role: "status" }, ...lignes),
      ...compte.avertissements.map((texte) => encadre("avert", null, el("p", null, texte))),
    ];
  }

  /** Montre le compte rendu là où l'action a été faite (l'élément `data-ancre` redessiné), sinon en haut de la page. */
  private montrerCompteRendu(compte: CompteRendu, ancre: string, titre: string | null = null): void {
    const cible = this.conteneur.querySelector(`[data-ancre="${CSS.escape(ancre)}"]`) ?? this.zoneEtat;
    this.zoneEtat.replaceChildren();
    cible.append(...this.compteRendu(compte, titre));
  }

  /** Texte de l'effet d'un changement, pris dans le schéma (le même pour tous les champs de même effet). */
  private texteEffet(redemarrage: CompteRendu["redemarrage"]): string | null {
    const schema = this.schema;
    if (schema === null || redemarrage === "aucun") {
      return null;
    }
    const tous = [...schema.reglages, ...schema.profil, ...schema.variables];
    return tous.find((description) => description.redemarrage === redemarrage)?.texte_redemarrage ?? null;
  }

  /** Fait une écriture, puis relit et redessine ; un échec s'affiche dans `zoneErreur`, la réussite près de `ancre`. */
  private async ecrire(
    action: () => Promise<CompteRendu>,
    zoneErreur: HTMLElement,
    ancre: string,
    titre: ((compte: CompteRendu) => string) | null = null,
  ): Promise<boolean> {
    zoneErreur.replaceChildren();
    try {
      const compte = await action();
      if (!this.actif) {
        return true;
      }
      await this.relire();
      this.dessiner();
      this.montrerCompteRendu(compte, ancre, titre === null ? null : titre(compte));
      return true;
    } catch (erreur) {
      if (this.actif) {
        zoneErreur.replaceChildren(blocErreur(messageEchec(erreur)));
      }
      return false;
    }
  }

  // ----- Un champ ---------------------------------------------------------------------------------------------

  private champ(lecture: Lecture, actions: ActionsChamp): HTMLElement {
    const zoneErreur = el("div");
    const ancre = `${lecture.cible}:${lecture.cle}`;
    // Le libellé d'une variable est son nom : sa clé n'est pas répétée.
    const tete = el(
      "div",
      "champ-tete",
      el("strong", null, lecture.libelle),
      lecture.cle_libelle === null ? null : el("code", null, lecture.cle),
      ...marques(lecture),
    );
    const bloc = el("div", { classe: "carte champ", "data-ancre": ancre }, tete, el("p", "sous texte-court", lecture.description));
    // Une valeur imposée (LARP_DATA_DIR, LARP_CACHE_DIR) n'a qu'une seule valeur possible : elle se montre.
    if (lecture.modifiable && actions.modifiable && lecture.genre.genre !== "imposee") {
      const saisie = saisiePour(lecture);
      const boutons: HTMLButtonElement[] = [];
      const occuper = async (action: () => Promise<CompteRendu>): Promise<void> => {
        boutons.forEach((b) => (b.disabled = true));
        await this.ecrire(action, zoneErreur, ancre);
        boutons.forEach((b) => (b.disabled = false));
      };
      boutons.push(
        bouton(t("parametres.page.enregistrer"), () => void occuper(() => actions.enregistrer(saisie.lire())), "btn btn-primaire btn-petit"),
      );
      if (lecture.defaut_possible) {
        boutons.push(
          bouton(
            t(actions.retirer ? "parametres.page.retirer" : "parametres.page.valeur_defaut"),
            () => void occuper(() => actions.defaut()),
            "btn btn-petit",
          ),
        );
      }
      bloc.append(el("div", "champ-saisie", saisie.element, ...boutons));
      if (GENRES_LISTE.has(lecture.genre.genre)) {
        bloc.append(el("p", "champ-regle", t("parametres.page.une_par_ligne")));
      } else if (lecture.genre.genre === "reglages") {
        bloc.append(el("p", "champ-regle", t("parametres.page.une_par_ligne_reglage")));
      }
    } else {
      bloc.append(el("p", null, el("span", "chemin", lecture.texte_valeur)));
    }
    bloc.append(
      el(
        "div",
        "champ-regles",
        el("span", null, tv("parametres.page.permis", { valeur: lecture.texte_genre })),
        el("span", null, tv("parametres.page.defaut", { valeur: lecture.texte_defaut })),
        el("span", null, tv("parametres.page.effet", { valeur: lecture.texte_redemarrage })),
      ),
      zoneErreur,
    );
    return bloc;
  }

  /** Un champ est montré s'il n'est pas avancé, ou en mode avancé ; un champ fixe, seulement en mode avancé. */
  private montre(lecture: Lecture): boolean {
    return this.avance || (!lecture.avance && lecture.modifiable);
  }

  // ----- Sections ---------------------------------------------------------------------------------------------

  private dessinerReglages(): void {
    const vue = this.vue;
    if (vue === null) {
      return;
    }
    const avance = this.avance;
    this.zoneReglages.replaceChildren(
      el("h2", null, t("parametres.page.section_reglages")),
      el("p", "sous", tv("parametres.page.fichier_reglages", { fichier: vue.reglages.fichier })),
      // La page Machine relève ce PC et propose dossier du jeu, préréglage et réglages de la couche (champs ci-dessous).
      el(
        "div",
        "actions",
        bouton(t("parametres.page.proposer_configuration"), () => allerA("machine", { proposer: "1" }), "btn", "machine"),
      ),
      el(
        "div",
        "champs",
        ...vue.reglages.champs
          .filter((lecture) => this.montre(lecture))
          .map((lecture) =>
            this.champ(lecture, {
              enregistrer: (saisie) =>
                apresLangue(lecture.cle, appeler<CompteRendu>("parametres_modifier_reglage", { cle: lecture.cle, saisie, avance })),
              defaut: () =>
                apresLangue(lecture.cle, appeler<CompteRendu>("parametres_reglage_par_defaut", { cle: lecture.cle, avance })),
              retirer: false,
              modifiable: true,
            }),
          ),
      ),
    );
  }

  private dessinerProfil(): void {
    const vue = this.vue;
    const zone = this.zoneProfil;
    zone.replaceChildren(el("h2", null, t("parametres.page.section_profil")));
    if (vue === null) {
      return;
    }
    const zoneErreur = el("div");
    const outils = el("div", "barre-outils");
    if (vue.profils.length > 0) {
      const choix = el("select", { id: "profil-parametres" });
      for (const nom of vue.profils) {
        const option = el("option", { value: nom }, nom);
        option.selected = nom === this.profil;
        choix.append(option);
      }
      choix.addEventListener("change", () => void this.choisirProfil(choix.value));
      outils.append(el("label", { for: "profil-parametres" }, t("parametres.page.choisir_profil")), choix);
    }
    outils.append(bouton(t("parametres.page.creer"), () => this.dialogueCreer(), "btn", "profils"));
    const profil = this.profil;
    if (profil !== null) {
      outils.append(
        bouton(t("parametres.page.dupliquer"), () => this.dialogueNom("dupliquer", profil), "btn"),
        bouton(t("parametres.page.renommer"), () => this.dialogueNom("renommer", profil), "btn"),
        bouton(t("parametres.page.supprimer"), () => void this.supprimer(profil, zoneErreur), "btn btn-danger"),
      );
    }
    zone.append(outils, zoneErreur, el("div", { "data-ancre": "profil" }));
    if (vue.profils.length === 0) {
      zone.append(encadre("info", null, el("p", null, tv("parametres.page.aucun_profil", { dossier: vue.dossier_profils }))));
    }
    for (const refuse of vue.refuses) {
      zone.append(encadre("refus", null, el("p", null, tv("parametres.page.refuse", { fichier: refuse.fichier, raison: refuse.raison }))));
    }
    if (this.erreurProfil !== null) {
      zone.append(blocErreur(this.erreurProfil));
    }
    const fiche = this.fiche;
    if (fiche === null) {
      return;
    }
    const avance = this.avance;
    zone.append(
      el("p", "sous", chemin(fiche.fichier)),
      el(
        "div",
        "champs",
        ...fiche.champs
          .filter((lecture) => lecture.cle !== "variables" && this.montre(lecture))
          .map((lecture) =>
            this.champ(lecture, {
              enregistrer: (saisie) =>
                appeler<CompteRendu>("parametres_modifier_profil", { profil: fiche.nom, cle: lecture.cle, saisie, avance }),
              defaut: () => appeler<CompteRendu>("parametres_profil_par_defaut", { profil: fiche.nom, cle: lecture.cle, avance }),
              retirer: false,
              modifiable: true,
            }),
          ),
      ),
    );
  }

  private dessinerVariables(): void {
    const zone = this.zoneVariables;
    const fiche = this.fiche;
    const schema = this.schema;
    if (fiche === null || schema === null) {
      zone.replaceChildren();
      return;
    }
    const avance = this.avance;
    zone.replaceChildren(
      el("h2", null, t("parametres.page.section_variables"), " ", el("span", "compte", fiche.nom)),
      el("p", "sous texte-court", t("parametres.page.variables_aide")),
      el(
        "div",
        "champs",
        ...fiche.variables.map((lecture) =>
          this.champ(lecture, {
            enregistrer: (saisie) =>
              appeler<CompteRendu>("parametres_modifier_profil", { profil: fiche.nom, cle: lecture.cle, saisie, avance }),
            defaut: () => appeler<CompteRendu>("parametres_profil_par_defaut", { profil: fiche.nom, cle: lecture.cle, avance }),
            retirer: !lecture.tenue,
            modifiable: avance || (!lecture.avance && lecture.connue),
          }),
        ),
      ),
      this.ajoutVariable(fiche, schema),
      // Lanceur 0.4.0 : préréglages de diagnostic, posés d'un clic dans ce profil.
      sectionVariablesDiagnostic(fiche.nom, (message, ton) => {
        void this.relireProfil().then(() => {
          this.dessiner();
          this.zoneVariables.prepend(encadre(ton, null, el("p", null, message)));
        });
      }),
    );
  }

  /** Ajout d'une variable : une variable connue absente du profil, ou en mode avancé n'importe quel nom. */
  private ajoutVariable(fiche: FicheProfil, schema: Schema): HTMLElement {
    const posees = new Set(fiche.variables.map((lecture) => lecture.cle));
    const proposees = schema.variables.filter((d) => !posees.has(d.cle) && !d.tenue && (this.avance || !d.avance));
    const choix = el("select", { id: "variable-a-ajouter", "aria-label": t("parametres.page.nom_variable") });
    for (const description of proposees) {
      choix.append(el("option", { value: description.cle }, description.libelle));
    }
    if (this.avance) {
      choix.append(el("option", { value: "" }, t("parametres.page.autre_variable")));
    }
    const nomLibre = el("input", {
      type: "text",
      spellcheck: "false",
      "aria-label": t("parametres.page.nom_variable"),
      placeholder: t("parametres.page.nom_variable"),
    });
    const valeur = el("input", {
      type: "text",
      spellcheck: "false",
      "aria-label": t("parametres.page.valeur_variable"),
      placeholder: t("parametres.page.valeur_variable"),
    });
    const aide = el("p", "champ-regle");
    const zoneErreur = el("div");
    const decrire = (): void => {
      const description = proposees.find((d) => d.cle === choix.value);
      nomLibre.hidden = description !== undefined;
      valeur.value = description?.suggestion ?? "";
      aide.replaceChildren(
        description === undefined
          ? ""
          : el(
              "span",
              null,
              description.description,
              " ",
              tv("parametres.page.permis", { valeur: description.texte_genre }),
            ),
      );
    };
    choix.addEventListener("change", decrire);
    decrire();
    const avance = this.avance;
    const ajouter = bouton(
      t("parametres.page.ajouter"),
      () => {
        const cle = choix.value !== "" ? choix.value : `variables.${nomLibre.value.trim()}`;
        void this.ecrire(
          () => appeler<CompteRendu>("parametres_modifier_profil", { profil: fiche.nom, cle, saisie: valeur.value, avance }),
          zoneErreur,
          `profil:${cle}`,
        );
      },
      "btn btn-petit",
    );
    return el(
      "div",
      "carte champ",
      el("div", "champ-tete", el("strong", null, t("parametres.page.ajouter_variable"))),
      el("div", "champ-saisie", choix, nomLibre, valeur, ajouter),
      aide,
      zoneErreur,
    );
  }

  private dessinerEchange(): void {
    const vue = this.vue;
    if (vue === null) {
      return;
    }
    const versExport = el("input", { type: "text", id: "chemin-export", spellcheck: "false" });
    versExport.value = vue.export_propose;
    const remplacer = el("input", { type: "checkbox", id: "remplacer-export" });
    const depuisImport = el("input", { type: "text", id: "chemin-import", spellcheck: "false" });
    const erreurExport = el("div");
    const erreurImport = el("div");
    const avance = this.avance;
    this.zoneEchange.replaceChildren(
      el("h2", null, t("parametres.page.section_echange")),
      el("p", "sous texte-court", t("parametres.page.echange_aide")),
      el("div", { "data-ancre": "echange" }),
      el(
        "div",
        "grille-2",
        el(
          "div",
          "carte champ",
          el("label", { for: "chemin-export" }, el("strong", null, t("parametres.page.chemin_export"))),
          el(
            "div",
            "champ-saisie",
            versExport,
            bouton(
              t("parametres.page.exporter"),
              () =>
                void this.ecrire(
                  () => appeler<CompteRendu>("parametres_exporter", { fichier: versExport.value, remplacer: remplacer.checked }),
                  erreurExport,
                  "echange",
                  (compte) => tv("parametres.page.exporte", { fichier: compte.ecrits[0] ?? versExport.value, nombre: compte.nombre }),
                ),
              "btn btn-petit",
            ),
          ),
          el("label", { classe: "option", for: "remplacer-export" }, remplacer, t("parametres.page.remplacer")),
          erreurExport,
        ),
        el(
          "div",
          "carte champ",
          el("label", { for: "chemin-import" }, el("strong", null, t("parametres.page.chemin_import"))),
          el(
            "div",
            "champ-saisie",
            depuisImport,
            bouton(t("parametres.page.importer"), () => void this.importer(depuisImport.value, avance, erreurImport), "btn btn-petit"),
          ),
          erreurImport,
        ),
      ),
      el("p", "champ-regle", t("parametres.page.chemin_aide")),
    );
  }

  // ----- Actions sur les profils ------------------------------------------------------------------------------

  private async choisirProfil(nom: string): Promise<void> {
    this.profil = nom;
    await this.relireProfil();
    this.dessiner();
  }

  private async supprimer(profil: string, zoneErreur: HTMLElement): Promise<void> {
    const ok = await confirmer(
      tv("parametres.page.supprimer_titre", { profil }),
      t("parametres.page.supprimer_texte"),
      t("parametres.page.supprimer_bouton"),
    );
    if (ok) {
      await this.ecrire(() => appeler<CompteRendu>("parametres_supprimer_profil", { profil }), zoneErreur, "profil");
    }
  }

  private async importer(fichier: string, avance: boolean, zoneErreur: HTMLElement): Promise<void> {
    const ok = await confirmer(t("parametres.page.importer_titre"), t("parametres.page.importer_texte"), t("parametres.page.importer_bouton"));
    if (ok) {
      await this.ecrire(() => appeler<CompteRendu>("parametres_importer", { fichier, avance }), zoneErreur, "echange", (compte) =>
        tv("parametres.page.importe", { nombre: compte.nombre }),
      );
    }
  }

  /** Boîte de dialogue à champs ; `valider` rend le nom du profil à choisir ensuite, ou lève l'échec à afficher. */
  private dialogue(
    titre: string,
    aide: string,
    champs: readonly { readonly id: string; readonly libelle: string; readonly controle: HTMLInputElement | HTMLSelectElement }[],
    libelleValider: string,
    valider: () => Promise<{ compte: CompteRendu; profil: string }>,
  ): void {
    const dialogue = el("dialog", "boite");
    const zoneErreur = el("div");
    const fermer = (): void => {
      dialogue.close();
      dialogue.remove();
    };
    const annuler = bouton(t("commun.annuler"), fermer);
    const confirmerBouton = bouton(
      libelleValider,
      () => {
        confirmerBouton.disabled = true;
        zoneErreur.replaceChildren();
        valider()
          .then(async ({ compte, profil }) => {
            fermer();
            this.profil = profil;
            await this.relire();
            this.dessiner();
            this.montrerCompteRendu(compte, "profil");
          })
          .catch((erreur: unknown) => {
            confirmerBouton.disabled = false;
            zoneErreur.replaceChildren(blocErreur(messageEchec(erreur)));
          });
      },
      "btn btn-primaire",
    );
    dialogue.append(
      el("h3", null, titre),
      el("p", "sous", aide),
      el(
        "div",
        "formulaire",
        ...champs.map((champ) => {
          champ.controle.id = champ.id;
          return el("label", { for: champ.id }, champ.libelle, champ.controle);
        }),
      ),
      zoneErreur,
      el("div", "actions", annuler, confirmerBouton),
    );
    dialogue.addEventListener("cancel", (evenement) => {
      evenement.preventDefault();
      fermer();
    });
    document.body.append(dialogue);
    dialogue.showModal();
    champs[0]?.controle.focus();
  }

  /** Libellé d'un champ de profil, pris dans le schéma. */
  private libelleProfil(cle: string): string {
    return this.schema?.profil.find((description) => description.cle === cle)?.libelle ?? cle;
  }

  private dialogueCreer(): void {
    const texte = (): HTMLInputElement => el("input", { type: "text", spellcheck: "false" });
    const nom = texte();
    const paquet = texte();
    const exe = texte();
    exe.value = "bin\\larp.exe";
    const sauvegardes = texte();
    const jeu = texte();
    const famille = el("select");
    const valeurs = this.schema?.profil.find((d) => d.cle === "paquet.famille")?.genre.valeurs ?? [];
    for (const valeur of valeurs) {
      famille.append(el("option", { value: valeur }, valeur));
    }
    const facultatif = (controle: HTMLInputElement): string | null => (controle.value.trim() === "" ? null : controle.value);
    this.dialogue(
      t("parametres.page.creer_titre"),
      t("parametres.page.creer_aide"),
      [
        { id: "nouveau-nom", libelle: this.libelleProfil("nom"), controle: nom },
        { id: "nouveau-paquet", libelle: this.libelleProfil("paquet.dossier"), controle: paquet },
        { id: "nouveau-exe", libelle: this.libelleProfil("paquet.exe"), controle: exe },
        { id: "nouveau-famille", libelle: this.libelleProfil("paquet.famille"), controle: famille },
        { id: "nouveau-sauvegardes", libelle: this.libelleProfil("source_des_sauvegardes"), controle: sauvegardes },
        { id: "nouveau-jeu", libelle: this.libelleProfil("jeu"), controle: jeu },
      ],
      t("parametres.page.creer_bouton"),
      async () => {
        const nouveau = {
          nom: nom.value,
          libelle: null,
          paquet: paquet.value,
          exe: facultatif(exe),
          famille: famille.value === "" ? null : famille.value,
          sha256: null,
          source_des_sauvegardes: sauvegardes.value,
          jeu: facultatif(jeu),
        };
        const compte = await appeler<CompteRendu>("parametres_creer_profil", { nouveau });
        return { compte, profil: nom.value };
      },
    );
  }

  private dialogueNom(action: "dupliquer" | "renommer", profil: string): void {
    const nouveau = el("input", { type: "text", spellcheck: "false" });
    const dupliquer = action === "dupliquer";
    this.dialogue(
      tv(dupliquer ? "parametres.page.dupliquer_titre" : "parametres.page.renommer_titre", { profil }),
      t(dupliquer ? "parametres.page.dupliquer_aide" : "parametres.page.renommer_aide"),
      [{ id: "nouveau-nom-profil", libelle: t("parametres.page.nouveau_nom"), controle: nouveau }],
      t(dupliquer ? "parametres.page.dupliquer_bouton" : "parametres.page.renommer_bouton"),
      async () => {
        const commande = dupliquer ? "parametres_dupliquer_profil" : "parametres_renommer_profil";
        const compte = await appeler<CompteRendu>(commande, { profil, nouveau: nouveau.value });
        return { compte, profil: nouveau.value };
      },
    );
  }
}

let ecran: EcranParametres | null = null;

export const pageParametres: Page = {
  id: "parametres",
  ordre: 90,
  cleOnglet: "onglet.parametres",
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur) {
    ecran?.quitter();
    const nouvel = new EcranParametres(conteneur);
    ecran = nouvel;
    return nouvel.demarrer();
  },
  quitter() {
    ecran?.quitter();
    ecran = null;
  },
};
