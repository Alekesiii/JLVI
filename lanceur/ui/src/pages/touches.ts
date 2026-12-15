// Page Touches (en anglais « Controls ») : les touches du clavier et de la souris que la couche donne au jeu, profil
// par profil, et les réglages de la souris. Tout passe par les commandes de jlvi-ui/src/commandes_touches.rs, qui
// écrivent seulement dans <racine>\touches\<PROFIL>.ini (jamais dans le paquet ni le jeu) : la page ne donne jamais de
// chemin, seulement un nom de profil, d'action ou de réglage, une valeur, ou le contenu d'un fichier choisi.
//
// Pour chaque action : ses touches en puces, « Changer » (attend l'appui d'une touche ou d'un bouton de la souris,
// Échap annule), « Ajouter une touche », « Retirer », « Valeur du paquet ». Le nom d'une touche appuyée est celui
// que la couche lira (touches-saisie.ts : touche virtuelle de Windows, keyCode sous WebView2).
//
// En tête : la lecture des lettres par la couche (KeyboardLayout : automatique, par position, AZERTY, QWERTZ) et le
// clavier de l'utilisateur, avec « Adapter les lettres », grisé quand la couche lit par position (jamais de double
// échange). Ajouter ou retirer une touche part du fichier tel qu'il est sur le disque (le menu F10 du jeu a pu le
// réécrire), et la page relit le fichier quand la fenêtre revient au premier plan.

import type { Page } from "../coquille.js";
import { type Enfant, ajouter, bouton, el, encadre, erreurBloc, etiquette, segment } from "../dom.js";
import { icone } from "../icones.js";
import { appeler, texteErreur } from "../tauri.js";
import { t, tv } from "../textes.js";
import {
  type Disposition,
  detecterDisposition,
  nomDeLaMolette,
  nomDeLaTouche,
  nomDuBouton,
  toucheImprimee,
} from "./touches-saisie.js";
import { sectionSchemasTouches } from "./outils.js";
import { confirmer } from "./vues-lanceur.js";

/** Commande Rust qui rend les textes de la page (CLES_TOUCHES de commandes_touches.rs). */
const COMMANDE_TEXTES = "textes_touches";
/** Taille maximale d'un fichier importé (jlvi_core::touches::TAILLE_MAX). */
const TAILLE_IMPORT_MAX = 64 * 1024;

/** Ce que la page dit d'une disposition autre que le QWERTY du paquet. */
const TEXTES_DISPOSITION: Readonly<Record<Exclude<Disposition, "qwerty">, string>> = {
  azerty: "touches.disposition.azerty",
  qwertz: "touches.disposition.qwertz",
};

/** Lettres échangées pour adapter les touches du paquet à une disposition. */
const ECHANGES: Readonly<Record<Exclude<Disposition, "qwerty">, string>> = {
  azerty: "touches.echanges.azerty",
  qwertz: "touches.echanges.qwertz",
};

interface ToucheVue {
  nom: string;
  precision: string | null;
  conflit: boolean;
}

interface ActionVue {
  cle: string;
  libelle: string;
  description: string;
  une_seule: boolean;
  touches: ToucheVue[];
  valeur: string;
  paquet: string;
  modifiee: boolean;
}

interface ChoixVue {
  valeur: string;
  libelle: string;
}

interface ReglageVue {
  cle: string;
  libelle: string;
  description: string;
  genre: "nombre" | "interrupteur" | "choix";
  valeur: string;
  valeur_affichee: string;
  paquet: string;
  modifie: boolean;
  min: number | null;
  max: number | null;
  pas: number | null;
  choix: ChoixVue[];
}

interface GroupeVue {
  id: string;
  libelle: string;
  actions: ActionVue[];
  reglages: ReglageVue[];
}

interface DispositionVue {
  fichier: string;
  variable: string | null;
  effective: string;
  choix: ChoixVue[];
  adaptee: "azerty" | "qwertz" | null;
  adapter_possible: boolean;
  double_echange: boolean;
}

interface TouchesVue {
  profils: string[];
  profil: string | null;
  aucun_profil: string | null;
  personnalise: boolean;
  fichier: string;
  base: string;
  instantanes: string;
  remarques: string[];
  disposition: DispositionVue | null;
  partie_en_cours: boolean;
  groupes: GroupeVue[];
  conflits: string[];
  problemes: { message: string; bloquant: boolean }[];
  noms: { touche: number; nom: string }[];
  message: string | null;
}

interface ExportVue {
  fichier: string;
  message: string;
  texte: string;
}

/** Boîte de dialogue modale : titre, contenu, Annuler et le bouton principal ; rend la fonction qui la ferme. */
function dialogue(titre: string, contenu: readonly Enfant[], principal: HTMLButtonElement): () => void {
  const boite = el("dialog", "boite");
  const fermer = (): void => {
    boite.close();
    boite.remove();
  };
  const annuler = bouton(t("commun.annuler"), fermer);
  boite.append(el("h3", null, titre));
  ajouter(boite, ...contenu, el("div", "actions", annuler, principal));
  boite.addEventListener("cancel", (evenement) => {
    evenement.preventDefault();
    fermer();
  });
  document.body.append(boite);
  boite.showModal();
  annuler.focus();
  return fermer;
}

class EcranTouches {
  private actif = true;
  private vue: TouchesVue | null = null;
  private groupe = "a_pied";
  private disposition: Disposition = "qwerty";
  private detectee = false;
  /** Noms des touches pour la couche, par touche virtuelle. */
  private noms = new Map<number, string>();
  /** Caractère imprimé des touches saisies pendant cette visite, quand il diffère de leur nom. */
  private readonly imprimees = new Map<string, string>();
  /** Arrête la saisie en cours, s'il y en a une. */
  private arreterSaisie: (() => void) | null = null;
  private message: { ton: "ok" | "refus" | "info"; texte: string; extra?: HTMLElement } | null = null;
  /** Une commande est en cours : la relecture au retour de la fenêtre attend. */
  private occupe = false;
  /** Relit le fichier du disque quand la fenêtre revient au premier plan (après une partie, le menu F10 a pu l'écrire). */
  private readonly relire = (): void => {
    const profil = this.vue?.profil ?? null;
    if (this.actif && !this.occupe && this.arreterSaisie === null && profil !== null && document.visibilityState === "visible") {
      void this.charger(() => appeler<TouchesVue>("lire_touches", { profil }));
    }
  };

  constructor(private readonly conteneur: HTMLElement) {}

  async demarrer(): Promise<void> {
    this.conteneur.append(el("p", { classe: "sous attente", role: "status" }, t("commun.patienter")));
    // La disposition du clavier et les touches se lisent ensemble ; la première ne fait jamais attendre la page.
    const [disposition] = await Promise.all([
      detecterDisposition(),
      this.charger(() => appeler<TouchesVue>("lire_touches", {}), false),
    ]);
    if (disposition !== null) {
      this.disposition = disposition;
      this.detectee = true;
    }
    if (this.actif) {
      this.dessiner();
      window.addEventListener("focus", this.relire);
      document.addEventListener("visibilitychange", this.relire);
    }
  }

  quitter(): void {
    this.actif = false;
    this.arreterSaisie?.();
    window.removeEventListener("focus", this.relire);
    document.removeEventListener("visibilitychange", this.relire);
  }

  /** Appelle une commande qui rend la vue, puis redessine (sauf `redessiner` faux) ; une erreur s'affiche en haut de la
   *  page. */
  private async charger(commande: () => Promise<TouchesVue>, redessiner = true): Promise<void> {
    this.occupe = true;
    try {
      const vue = await commande();
      if (!this.actif) {
        return;
      }
      this.vue = vue;
      this.noms = new Map(vue.noms.map((n) => [n.touche, n.nom]));
      if (vue.message !== null) {
        this.message = { ton: "ok", texte: vue.message };
      }
    } catch (erreur) {
      this.message = { ton: "refus", texte: texteErreur(erreur) };
    } finally {
      this.occupe = false;
    }
    if (this.actif && redessiner) {
      this.dessiner();
    }
  }

  private profil(): string {
    return this.vue?.profil ?? "";
  }

  private modifier(cle: string, valeur: string, operation?: "ajouter" | "retirer"): void {
    const profil = this.profil();
    void this.charger(() => appeler<TouchesVue>("modifier_touche", { profil, cle, valeur, operation: operation ?? null }));
  }

  private remettre(cle: string): void {
    const profil = this.profil();
    void this.charger(() => appeler<TouchesVue>("remettre_touches", { profil, cle, confirme: false }));
  }

  // ----- Dessin -------------------------------------------------------------------------------------------------

  private dessiner(): void {
    this.arreterSaisie?.();
    const vue = this.vue;
    const tete = el("div", "tete-page", el("h1", null, t("touches.titre")));
    this.conteneur.replaceChildren(tete);
    if (vue === null) {
      this.conteneur.append(this.zoneMessage());
      return;
    }
    if (vue.profil === null) {
      this.conteneur.append(encadre("info", null, el("p", null, vue.aucun_profil ?? "")));
      return;
    }
    tete.append(this.choixProfil(vue), this.outils());
    const profil = vue.profil;
    this.conteneur.append(
      this.encadreFichier(vue),
      this.ligneDisposition(vue),
      // Lanceur 0.4.0 : schémas Classique et Standard des touches à pied, posés d'un clic.
      sectionSchemasTouches(profil, (message, ton) => {
        this.message = { ton, texte: message };
        void this.charger(() => appeler<TouchesVue>("lire_touches", { profil }));
      }),
      this.zoneMessage(),
      ...this.alertes(vue),
      this.groupes(vue),
    );
  }

  private choixProfil(vue: TouchesVue): HTMLElement {
    const choix = el("select", { id: "touches-profil" });
    for (const nom of vue.profils) {
      const option = el("option", { value: nom }, nom);
      option.selected = nom === vue.profil;
      choix.append(option);
    }
    choix.addEventListener("change", () => {
      this.message = null;
      void this.charger(() => appeler<TouchesVue>("lire_touches", { profil: choix.value }));
    });
    return el("div", "ligne", el("label", { for: "touches-profil" }, t("jouer.profil")), choix);
  }

  private outils(): HTMLElement {
    return el(
      "div",
      "actions",
      bouton(t("touches.bouton.exporter"), () => void this.exporter(), "btn btn-petit"),
      bouton(t("touches.bouton.importer"), () => this.importer(), "btn btn-petit"),
      bouton(t("touches.bouton.tout_remettre"), () => void this.toutRemettre(), "btn btn-petit btn-danger"),
    );
  }

  /** Ce qui vaut quand, toujours visible ; le fichier, la base et le reste, dépliables. */
  private encadreFichier(vue: TouchesVue): HTMLElement {
    const details = el(
      "details",
      null,
      el("summary", null, t("touches.details")),
      el("p", "sous", t("touches.intro")),
      el("p", "sous", vue.fichier),
      el("p", "sous", vue.base),
      el("p", "sous", t("touches.en_direct_ecrase")),
    );
    return encadre("info", null, el("p", null, t("touches.en_direct")), details);
  }

  /**
   * La lecture des lettres par la couche (KeyboardLayout du fichier, sauf si LARP_KEYBOARD_LAYOUT du profil l'emporte),
   * puis le clavier de l'utilisateur et « Adapter les lettres ». Le bouton est grisé quand la couche lit par position :
   * les lettres sont déjà à leur place, les échanger les déplacerait deux fois.
   */
  private ligneDisposition(vue: TouchesVue): HTMLElement {
    const section = el("section", "section");
    const disposition = vue.disposition;
    if (disposition === null) {
      return section;
    }
    const lecture = el("select", { id: "touches-lecture" });
    for (const option of disposition.choix) {
      const element = el("option", { value: option.valeur }, option.libelle);
      element.selected = option.valeur === (disposition.variable ?? disposition.fichier);
      lecture.append(element);
    }
    lecture.disabled = disposition.variable !== null;
    lecture.addEventListener("change", () => this.modifier("KeyboardLayout", lecture.value));
    section.append(
      el(
        "div",
        "barre-outils",
        el("label", { for: "touches-lecture", classe: "discret" }, t("touches.disposition.lecture")),
        lecture,
        disposition.adaptee === null
          ? null
          : etiquette("info", tv("touches.disposition.adaptee", { valeur: disposition.adaptee.toUpperCase() })),
      ),
    );
    if (disposition.variable !== null) {
      section.append(el("p", "sous texte-court", tv("touches.disposition.variable", { valeur: disposition.variable })));
    }
    section.append(el("p", "sous texte-court", t("touches.disposition.lecture_aide")));
    if (disposition.double_echange) {
      section.append(el("div", "section", encadre("avert", null, el("p", null, t("touches.disposition.double_echange")))));
    }

    const options = (["qwerty", "azerty", "qwertz"] as const).map((valeur) => ({
      valeur,
      texte: valeur.toUpperCase(),
    }));
    const choix = segment(t("touches.disposition.titre"), options, this.disposition, (valeur) => {
      this.disposition = valeur;
      this.dessiner();
    });
    const ligne = el(
      "div",
      "barre-outils",
      el("span", "discret", t("touches.disposition.clavier")),
      choix,
      this.detectee ? etiquette("info", t("touches.disposition.detectee")) : null,
    );
    if (this.disposition !== "qwerty") {
      const adapter = bouton(
        tv("touches.bouton.adapter", { valeur: this.disposition.toUpperCase() }),
        () => void this.adapter(),
        "btn btn-petit",
        "clavier",
      );
      adapter.disabled = !disposition.adapter_possible || disposition.adaptee === this.disposition;
      if (!disposition.adapter_possible) {
        adapter.title = t("touches.disposition.adapter_inutile");
      }
      ligne.append(adapter);
    }
    const adaptee = disposition.adaptee;
    if (adaptee !== null) {
      ligne.append(bouton(t("touches.bouton.remettre_qwerty"), () => void this.remettreQwerty(adaptee), "btn btn-petit"));
    }
    const clavier = el("div", "section", ligne);
    section.append(clavier);
    let texte: string | null = null;
    if (!disposition.adapter_possible) {
      texte = t("touches.disposition.adapter_inutile");
    } else if (this.disposition !== "qwerty") {
      texte = t(TEXTES_DISPOSITION[this.disposition]);
    } else if (!this.detectee) {
      texte = t("touches.disposition.inconnue");
    }
    if (texte !== null) {
      clavier.append(el("p", "sous texte-court", texte));
    }
    return section;
  }

  private zoneMessage(): HTMLElement {
    const zone = el("div", { "aria-live": "polite" });
    const message = this.message;
    if (message !== null) {
      zone.className = "section";
      zone.append(
        message.ton === "refus"
          ? erreurBloc(message.texte)
          : encadre(message.ton, null, el("p", null, message.texte), message.extra ?? null),
      );
    }
    return zone;
  }

  private alertes(vue: TouchesVue): HTMLElement[] {
    const alertes: HTMLElement[] = [];
    if (vue.partie_en_cours) {
      alertes.push(encadre("avert", null, el("p", null, t("touches.partie_en_cours"))));
    }
    for (const remarque of vue.remarques) {
      alertes.push(encadre("avert", null, el("p", null, remarque)));
    }
    if (vue.problemes.length > 0) {
      const bloquant = vue.problemes.some((p) => p.bloquant);
      alertes.push(
        encadre(
          bloquant ? "refus" : "avert",
          t("touches.problemes.titre"),
          bloquant ? el("p", null, t("touches.problemes.bloquant")) : null,
          el("ul", "puces", ...vue.problemes.map((p) => el("li", null, p.message))),
        ),
      );
    }
    if (vue.conflits.length > 0) {
      alertes.push(
        encadre(
          "avert",
          t("touches.conflits.titre"),
          el("ul", "puces", ...vue.conflits.map((conflit) => el("li", null, conflit))),
        ),
      );
    }
    return alertes.map((alerte) => el("div", "section", alerte));
  }

  private groupes(vue: TouchesVue): HTMLElement {
    const options = vue.groupes.map((groupe) => ({ valeur: groupe.id, texte: groupe.libelle }));
    if (!vue.groupes.some((groupe) => groupe.id === this.groupe)) {
      this.groupe = vue.groupes[0]?.id ?? "";
    }
    const choix = segment(t("touches.groupes"), options, this.groupe, (valeur) => {
      this.groupe = valeur;
      this.dessiner();
    });
    choix.classList.add("segment-large");
    const groupe = vue.groupes.find((g) => g.id === this.groupe);
    const liste = el("ul", { classe: "touches-liste", "aria-label": groupe?.libelle ?? "" });
    for (const action of groupe?.actions ?? []) {
      liste.append(this.ligneAction(action));
    }
    for (const reglage of groupe?.reglages ?? []) {
      liste.append(this.ligneReglage(reglage));
    }
    const tete = el(
      "div",
      "barre-outils",
      choix,
      vue.conflits.length === 0 ? etiquette("ok", t("touches.conflits.aucun")) : null,
    );
    return el("section", "section", tete, liste);
  }

  // ----- Actions --------------------------------------------------------------------------------------------------

  private ligneAction(action: ActionVue): HTMLElement {
    const ligne = el("li", { classe: "touche-ligne", "data-cle": action.cle });
    const puces = el("div", "puces-touches");
    if (action.touches.length === 0) {
      puces.append(el("span", "discret", t("touches.aucune_touche")));
    }
    for (const touche of action.touches) {
      puces.append(this.puce(action, touche));
    }
    const statut = el("p", { classe: "sous", role: "status" });
    const actions = el("div", "actions");
    actions.append(
      bouton(t("touches.bouton.changer"), () => this.saisir(action, false, ligne, statut, actions), "btn btn-petit", "clavier"),
    );
    if (!action.une_seule) {
      actions.append(
        bouton(t("touches.bouton.ajouter"), () => this.saisir(action, true, ligne, statut, actions), "btn btn-petit"),
      );
    }
    if (action.touches.length > 0) {
      actions.append(bouton(t("touches.bouton.retirer"), () => this.modifier(action.cle, "none"), "btn btn-petit"));
    }
    if (action.modifiee) {
      actions.append(bouton(t("touches.bouton.paquet"), () => this.remettre(action.cle), "btn btn-petit"));
    }
    ligne.append(
      el(
        "div",
        null,
        el(
          "div",
          "ligne",
          el("strong", null, action.libelle),
          el("code", null, action.cle),
          action.modifiee ? etiquette("info", t("touches.modifiee")) : null,
          action.une_seule ? el("span", "compte", t("touches.une_seule")) : null,
        ),
        el("p", "sous", action.description),
      ),
      el("div", null, puces, el("p", "sous", action.paquet), statut, actions),
    );
    return ligne;
  }

  private puce(action: ActionVue, touche: ToucheVue): HTMLElement {
    const puce = el(
      "span",
      `etiq ${touche.conflit ? "avert" : "neutre"} puce-touche`,
      touche.conflit ? icone("avert") : null,
      el("kbd", null, touche.nom),
      touche.precision === null ? null : el("span", "discret", touche.precision),
    );
    const imprimee = this.imprimees.get(touche.nom);
    if (imprimee !== undefined) {
      puce.title = tv("touches.imprimee", { valeur: imprimee });
    }
    if (action.touches.length > 1) {
      const retirer = el("button", {
        type: "button",
        classe: "puce-retirer",
        "aria-label": tv("touches.bouton.retirer_touche", { touche: touche.nom }),
        title: tv("touches.bouton.retirer_touche", { touche: touche.nom }),
      });
      retirer.append(icone("refus"));
      retirer.addEventListener("click", () => this.modifier(action.cle, touche.nom, "retirer"));
      puce.append(retirer);
    }
    return puce;
  }

  /**
   * Attend l'appui d'une touche ou d'un bouton de la souris pour l'action : il remplace ses touches (« Changer ») ou
   * s'y ajoute (« Ajouter une touche »). Échap annule. Pendant la saisie, la fenêtre ne fait rien d'autre de la
   * touche (pas de défilement, pas de menu, pas de retour arrière avec les boutons latéraux de la souris).
   */
  private saisir(action: ActionVue, ajout: boolean, ligne: HTMLElement, statut: HTMLElement, actions: HTMLElement): void {
    this.arreterSaisie?.();
    ligne.classList.add("en-capture");
    statut.textContent = tv("touches.capture", { action: action.libelle });
    for (const b of actions.querySelectorAll("button")) {
      b.disabled = true;
    }
    let boutonTenu: string | null = null;
    const finir = (nom: string | null): void => {
      arreter();
      if (nom === null) {
        this.message = { ton: "info", texte: t("touches.capture_annulee") };
        this.dessiner();
        return;
      }
      // Ajouter part des touches sur le disque (Rust les relit) ; Changer les remplace par la touche appuyée.
      if (ajout) {
        this.modifier(action.cle, nom, "ajouter");
      } else {
        this.modifier(action.cle, nom);
      }
    };
    const clavier = (evenement: KeyboardEvent): void => {
      evenement.preventDefault();
      evenement.stopPropagation();
      if (evenement.repeat) {
        return;
      }
      if (evenement.key === "Escape") {
        finir(null);
        return;
      }
      const nom = nomDeLaTouche(evenement, this.noms);
      if (nom === null) {
        statut.textContent = t("touches.capture_inconnue");
        return;
      }
      const imprimee = toucheImprimee(evenement, nom);
      if (imprimee !== null) {
        this.imprimees.set(nom, imprimee);
      }
      finir(nom);
    };
    const enfonce = (evenement: MouseEvent): void => {
      evenement.preventDefault();
      evenement.stopPropagation();
      boutonTenu = nomDuBouton(evenement.button);
    };
    // Le bouton est retenu à l'appui et la saisie finit au relâchement : le relâchement d'un bouton latéral ne
    // ramène ainsi jamais la page en arrière.
    const relache = (evenement: MouseEvent): void => {
      evenement.preventDefault();
      evenement.stopPropagation();
      if (boutonTenu !== null) {
        finir(boutonTenu);
      }
    };
    const molette = (evenement: WheelEvent): void => {
      evenement.preventDefault();
      const nom = nomDeLaMolette(evenement.deltaY);
      if (nom !== null) {
        finir(nom);
      }
    };
    const bloquer = (evenement: Event): void => {
      evenement.preventDefault();
      evenement.stopPropagation();
    };
    const perdu = (): void => finir(null);
    const options = { capture: true, passive: false } as const;
    window.addEventListener("keydown", clavier, true);
    window.addEventListener("keyup", bloquer, true);
    window.addEventListener("contextmenu", bloquer, true);
    window.addEventListener("blur", perdu);
    // Le clic sur « Changer » est fini : la saisie de la souris commence après lui.
    const depart = window.setTimeout(() => {
      window.addEventListener("mousedown", enfonce, true);
      window.addEventListener("mouseup", relache, true);
      window.addEventListener("click", bloquer, true);
      window.addEventListener("auxclick", bloquer, true);
      window.addEventListener("wheel", molette, options);
    }, 0);
    const arreter = (): void => {
      window.clearTimeout(depart);
      window.removeEventListener("keydown", clavier, true);
      window.removeEventListener("keyup", bloquer, true);
      window.removeEventListener("contextmenu", bloquer, true);
      window.removeEventListener("blur", perdu);
      window.removeEventListener("mousedown", enfonce, true);
      window.removeEventListener("mouseup", relache, true);
      // Le clic qui suit le relâchement est encore bloqué, puis la page redevient normale.
      window.setTimeout(() => {
        window.removeEventListener("click", bloquer, true);
        window.removeEventListener("auxclick", bloquer, true);
      }, 0);
      window.removeEventListener("wheel", molette, options);
      ligne.classList.remove("en-capture");
      this.arreterSaisie = null;
    };
    this.arreterSaisie = arreter;
  }

  // ----- Réglages -------------------------------------------------------------------------------------------------

  private ligneReglage(reglage: ReglageVue): HTMLElement {
    const id = `reglage-${reglage.cle}`;
    let saisie: HTMLElement;
    if (reglage.genre === "nombre") {
      const valeur = el("span", "chiffres", reglage.valeur_affichee);
      const curseur = el("input", {
        id,
        type: "range",
        min: String(reglage.min ?? 0),
        max: String(reglage.max ?? 1),
        step: String(reglage.pas ?? 0.01),
        value: reglage.valeur,
        "aria-label": reglage.libelle,
      });
      // Le séparateur décimal est celui de la valeur mise en forme par Rust, dans la langue choisie.
      const decimal = reglage.valeur_affichee.includes(",") ? "," : ".";
      curseur.addEventListener("input", () => {
        valeur.textContent = curseur.value.replace(".", decimal);
      });
      curseur.addEventListener("change", () => this.modifier(reglage.cle, curseur.value));
      saisie = el("div", "reglage-curseur", curseur, valeur);
    } else if (reglage.genre === "interrupteur") {
      const options = [
        { valeur: "1", texte: t("touches.active") },
        { valeur: "0", texte: t("touches.desactive") },
      ];
      saisie = segment(reglage.libelle, options, reglage.valeur, (valeur) => this.modifier(reglage.cle, valeur));
    } else {
      const choix = el("select", { id, "aria-label": reglage.libelle });
      for (const option of reglage.choix) {
        const element = el("option", { value: option.valeur }, option.libelle);
        element.selected = option.valeur === reglage.valeur;
        choix.append(element);
      }
      choix.addEventListener("change", () => this.modifier(reglage.cle, choix.value));
      saisie = choix;
    }
    const actions = el("div", "actions");
    if (reglage.modifie) {
      actions.append(bouton(t("touches.bouton.paquet"), () => this.remettre(reglage.cle), "btn btn-petit"));
    }
    return el(
      "li",
      { classe: "touche-ligne", "data-cle": reglage.cle },
      el(
        "div",
        null,
        el(
          "div",
          "ligne",
          el("strong", null, reglage.genre === "interrupteur" ? reglage.libelle : el("label", { for: id }, reglage.libelle)),
          el("code", null, reglage.cle),
          reglage.modifie ? etiquette("info", t("touches.modifiee")) : null,
        ),
        el("p", "sous", reglage.description),
      ),
      el("div", null, saisie, el("p", "sous", reglage.paquet), reglage.modifie ? actions : null),
    );
  }

  // ----- Fichier entier ------------------------------------------------------------------------------------------

  private async exporter(): Promise<void> {
    try {
      const vue = await appeler<ExportVue>("exporter_touches", { profil: this.profil() });
      const retour = el("p", { classe: "sous", role: "status" });
      const copier = bouton(t("commun.copier"), () => {
        void navigator.clipboard
          .writeText(vue.texte)
          .then(() => retour.replaceChildren(t("commun.copie_faite")))
          .catch((erreur: unknown) => retour.replaceChildren(texteErreur(erreur)));
      }, "btn btn-petit");
      this.message = {
        ton: "ok",
        texte: vue.message,
        extra: el("div", null, el("p", "sous", t("touches.export.aide")), el("div", "actions", copier), retour),
      };
    } catch (erreur) {
      this.message = { ton: "refus", texte: texteErreur(erreur) };
    }
    this.dessiner();
  }

  private importer(): void {
    const profil = this.profil();
    const fichier = el("input", { id: "import-touches", type: "file", accept: ".ini,text/plain" });
    const retour = el("div", { "aria-live": "polite" });
    let contenu: string | null = null;
    let fermer: () => void = () => undefined;
    const remplacer = bouton(
      t("confirmation.touches_import.bouton"),
      () => {
        if (contenu === null) {
          return;
        }
        const texte = contenu;
        fermer();
        void this.charger(() => appeler<TouchesVue>("importer_touches", { profil, contenu: texte, confirme: true }));
      },
      "btn btn-danger",
    );
    remplacer.disabled = true;
    fermer = dialogue(
      tv("confirmation.touches_import.titre", { profil }),
      [
        el("p", null, t("confirmation.touches_import.texte")),
        el("p", "sous", t("touches.import.aide")),
        el("p", "section", el("label", { for: "import-touches" }, t("touches.import.choisir")), " ", fichier),
        retour,
      ],
      remplacer,
    );
    fichier.addEventListener("change", () => {
      contenu = null;
      remplacer.disabled = true;
      retour.replaceChildren();
      const choisi = fichier.files?.[0];
      if (choisi === undefined) {
        return;
      }
      if (choisi.size > TAILLE_IMPORT_MAX) {
        retour.replaceChildren(erreurBloc(tv("touches.refus.import_trop_grand", { nombre: TAILLE_IMPORT_MAX / 1024 })));
        return;
      }
      void choisi
        .text()
        .then((texte) => {
          contenu = texte;
          remplacer.disabled = false;
        })
        .catch((erreur: unknown) => retour.replaceChildren(erreurBloc(texteErreur(erreur))));
    });
  }

  private async toutRemettre(): Promise<void> {
    const vue = this.vue;
    if (vue === null) {
      return;
    }
    const profil = this.profil();
    const ok = await confirmer(
      t("confirmation.touches_tout.titre"),
      tv("confirmation.touches_tout.texte", { profil, dossier: vue.instantanes }),
      t("confirmation.touches_tout.bouton"),
    );
    if (ok) {
      await this.charger(() => appeler<TouchesVue>("remettre_touches", { profil, cle: null, confirme: true }));
    }
  }

  private async adapter(): Promise<void> {
    const profil = this.profil();
    const disposition = this.disposition;
    if (disposition === "qwerty") {
      return;
    }
    const valeur = disposition.toUpperCase();
    const ok = await confirmer(
      tv("confirmation.touches_adapter.titre", { valeur }),
      tv("confirmation.touches_adapter.texte", { profil, liste: t(ECHANGES[disposition]) }),
      t("confirmation.touches_adapter.bouton"),
    );
    if (ok) {
      await this.charger(() => appeler<TouchesVue>("adapter_touches", { profil, disposition, confirme: true }));
    }
  }

  /** Remet les lettres échangées par « Adapter les lettres » comme dans le paquet. */
  private async remettreQwerty(adaptee: "azerty" | "qwertz"): Promise<void> {
    const profil = this.profil();
    const ok = await confirmer(
      t("confirmation.touches_qwerty.titre"),
      tv("confirmation.touches_qwerty.texte", { profil, liste: t(ECHANGES[adaptee]) }),
      t("confirmation.touches_qwerty.bouton"),
    );
    if (ok) {
      await this.charger(() => appeler<TouchesVue>("adapter_touches", { profil, disposition: "qwerty", confirme: true }));
    }
  }
}

let ecran: EcranTouches | null = null;

/** La page Touches, en bas de la barre latérale, à côté de Paramètres. */
export const pageTouches: Page = {
  id: "touches",
  ordre: 92,
  cleOnglet: "onglet.touches",
  icone: "clavier",
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur) {
    ecran = new EcranTouches(conteneur);
    return ecran.demarrer();
  },
  quitter() {
    ecran?.quitter();
    ecran = null;
  },
};
