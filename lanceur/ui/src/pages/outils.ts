// Sections du lanceur 0.4.0 ajoutées aux pages existantes, toutes servies par jlvi-ui/src/commandes_outils.rs :
// qualité selon le matériel (page Machine), mode diagnostic, vérifications du PC et rapport (page Diagnostic),
// étiquettes de la partie en cours (page Jouer), schémas des touches (page Touches) et préréglages de diagnostic (page
// Paramètres). Les textes viennent de textes_outils (CLES_OUTILS), chargés au démarrage par l'onglet Mods.
//
// Rien n'est écrit sans un clic, et rien ne part sur le réseau : le rapport est un fichier local dans le dossier choisi.
// Les vérifications du PC lisent seulement ; JLVI ne demande jamais les droits d'administrateur.

import { bouton, chemin, el, encadre, erreurBloc, etiquette, segment, type Ton } from "../dom.js";
import { appeler, texteErreur } from "../tauri.js";
import { t, tv } from "../textes.js";

// ----- Page Machine : qualité selon le matériel --------------------------------------------------------------------

interface QualiteVue {
  identifiant: string;
  nom: string;
  description: string;
  demande: string;
  reglages: string[];
  permise: boolean;
  proposee: boolean;
}

interface QualitesVue {
  proposition: { identifiant: string | null; explication: string; qualites: QualiteVue[] };
  profils: string[];
  profil: string | null;
}

/** Section « Qualité graphique selon le matériel » : proposée, forçable, appliquée à un profil sur un clic. */
export function sectionQualites(): HTMLElement {
  const section = el("section", { classe: "section", id: "qualites" });
  void dessinerQualites(section);
  return section;
}

async function dessinerQualites(section: HTMLElement): Promise<void> {
  section.replaceChildren(el("h2", null, t("qualite.page.titre")), el("p", "sous attente", t("commun.patienter")));
  let vue: QualitesVue;
  try {
    vue = await appeler<QualitesVue>("qualites_machine");
  } catch (erreur) {
    section.replaceChildren(el("h2", null, t("qualite.page.titre")), erreurBloc(texteErreur(erreur)));
    return;
  }
  const resultat = el("div", { "aria-live": "polite" });
  let forcer = false;
  let choisie = vue.proposition.identifiant ?? "low";
  const lignes = el("tbody");
  const tableau = el(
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
          el("th", { scope: "col" }, t("qualite.page.colonne_qualite")),
          el("th", { scope: "col" }, t("qualite.page.colonne_demande")),
          el("th", { scope: "col" }, t("qualite.page.colonne_reglages")),
        ),
      ),
      lignes,
    ),
  );
  const choix = el("div", "actions");
  const dessinerChoix = (): void => {
    lignes.replaceChildren(
      ...vue.proposition.qualites.map((qualite) =>
        el(
          "tr",
          null,
          el(
            "td",
            "nowrap",
            el("strong", null, qualite.nom),
            " ",
            qualite.proposee ? etiquette("ok", t("qualite.page.proposee")) : null,
            qualite.permise ? null : etiquette("avert", t("qualite.page.au_dessus")),
            el("p", "sous texte-court", qualite.description),
          ),
          el("td", null, qualite.demande),
          el("td", null, el("ul", "puces", ...qualite.reglages.map((r) => el("li", null, el("code", null, r))))),
        ),
      ),
    );
    const options = vue.proposition.qualites
      .filter((qualite) => qualite.permise || forcer)
      .map((qualite) => ({ valeur: qualite.identifiant, texte: qualite.nom }));
    if (!options.some((option) => option.valeur === choisie)) {
      choisie = vue.proposition.identifiant ?? "low";
    }
    choix.replaceChildren(
      segment(t("qualite.page.titre"), options, choisie, (valeur) => {
        choisie = valeur;
        dessinerChoix();
      }),
    );
  };
  const caseForcer = el("input", { type: "checkbox", id: "qualite-forcer" });
  caseForcer.addEventListener("change", () => {
    forcer = caseForcer.checked;
    dessinerChoix();
  });
  const profils = el("select", { id: "qualite-profil" });
  for (const nom of vue.profils) {
    const option = el("option", { value: nom }, nom);
    option.selected = nom === vue.profil;
    profils.append(option);
  }
  const appliquer = bouton(
    t("qualite.page.appliquer"),
    () =>
      void (async () => {
        appliquer.disabled = true;
        try {
          const message = await appeler<string>("appliquer_qualite", { profil: profils.value, qualite: choisie, forcer });
          resultat.replaceChildren(encadre("ok", null, el("p", null, message)));
        } catch (erreur) {
          resultat.replaceChildren(erreurBloc(texteErreur(erreur)));
        } finally {
          appliquer.disabled = false;
        }
      })(),
    "btn btn-primaire",
  );
  dessinerChoix();
  section.replaceChildren(
    el("h2", null, t("qualite.page.titre")),
    el("p", "sous texte-court", t("qualite.page.aide")),
    encadre("info", null, el("p", null, vue.proposition.explication)),
    tableau,
    choix,
    el(
      "div",
      "ligne",
      caseForcer,
      el("label", { for: "qualite-forcer" }, t("qualite.page.forcer")),
    ),
    el("p", "sous texte-court", t("qualite.page.forcer_aide")),
    vue.profils.length === 0
      ? encadre("info", null, el("p", null, t("qualite.page.aucun_profil")))
      : el(
          "div",
          "actions",
          el("label", { for: "qualite-profil" }, t("qualite.page.profil")),
          profils,
          appliquer,
        ),
    resultat,
  );
}

// ----- Page Diagnostic : mode diagnostic, vérifications du PC, rapport ------------------------------------------

interface ModeDiagnosticVue {
  actif: boolean;
  dossier: string;
  message: string | null;
}

interface VerificationVue {
  titre: string;
  statut: "ok" | "avert" | "info";
  texte: string;
  conseil: string | null;
}

interface VerificationsVue {
  profil: string | null;
  verifications: VerificationVue[];
}

interface RapportVue {
  fichier: string;
  message: string;
}

/** Les trois sections ajoutées à la page Diagnostic. */
export function sectionsDiagnostic(): HTMLElement[] {
  const mode = el("section", { classe: "section", id: "mode-diagnostic" });
  const pc = el("section", { classe: "section", id: "verifications-pc" });
  const rapport = el("section", { classe: "section", id: "rapport" });
  void dessinerMode(mode, null);
  void dessinerVerifications(pc);
  void dessinerRapport(rapport);
  return [mode, pc, rapport];
}

async function dessinerMode(section: HTMLElement, changer: boolean | null): Promise<void> {
  let vue: ModeDiagnosticVue;
  try {
    vue =
      changer === null
        ? await appeler<ModeDiagnosticVue>("etat_mode_diagnostic")
        : await appeler<ModeDiagnosticVue>("regler_mode_diagnostic", { actif: changer });
  } catch (erreur) {
    section.replaceChildren(el("h2", null, t("diagnostic.mode.titre")), erreurBloc(texteErreur(erreur)));
    return;
  }
  section.replaceChildren(
    el(
      "div",
      "bloc-tete",
      el(
        "div",
        null,
        el("h2", null, t("diagnostic.mode.titre"), " ", vue.actif ? etiquette("avert", t("diagnostic.mode.allume")) : etiquette("neutre", t("diagnostic.mode.eteint"))),
        el("p", "sous texte-court", tv("diagnostic.mode.aide", { dossier: vue.dossier })),
      ),
      bouton(
        vue.actif ? t("diagnostic.mode.eteindre") : t("diagnostic.mode.allumer"),
        () => void dessinerMode(section, !vue.actif),
        vue.actif ? "btn" : "btn btn-primaire",
      ),
    ),
    vue.message === null ? "" : encadre("ok", null, el("p", null, vue.message)),
  );
}

async function dessinerVerifications(section: HTMLElement): Promise<void> {
  section.replaceChildren(el("h2", null, t("diagnostic.pc.titre")), el("p", "sous attente", t("commun.patienter")));
  try {
    const vue = await appeler<VerificationsVue>("verifications_pc", { profil: null });
    const contenu: HTMLElement[] = [
      el("h2", null, t("diagnostic.pc.titre")),
      el("p", "sous texte-court", t("diagnostic.pc.aide")),
    ];
    if (vue.profil === null) {
      contenu.push(encadre("info", null, el("p", null, t("diagnostic.pc.aucun_profil"))));
    } else {
      contenu.push(el("p", "sous", tv("diagnostic.pc.profil", { profil: vue.profil })));
      for (const verification of vue.verifications) {
        const ton: Ton = verification.statut;
        contenu.push(
          encadre(
            ton,
            verification.titre,
            el("p", null, verification.texte),
            verification.conseil === null ? "" : el("p", "sous texte-court", verification.conseil),
          ),
        );
      }
    }
    section.replaceChildren(...contenu);
  } catch (erreur) {
    section.replaceChildren(el("h2", null, t("diagnostic.pc.titre")), erreurBloc(texteErreur(erreur)));
  }
}

async function dessinerRapport(section: HTMLElement): Promise<void> {
  let propose = "";
  try {
    propose = await appeler<string>("dossier_rapport_propose");
  } catch {
    // Aucun dossier proposé : l'utilisateur en tape un.
  }
  const champ = el("input", { type: "text", id: "rapport-dossier", value: propose, spellcheck: "false" });
  const resultat = el("div", { "aria-live": "polite" });
  const preparer = bouton(
    t("diagnostic.rapport.bouton"),
    () =>
      void (async () => {
        preparer.disabled = true;
        resultat.replaceChildren(el("p", "sous attente", t("commun.patienter")));
        try {
          const vue = await appeler<RapportVue>("preparer_rapport", { dossier: champ.value });
          resultat.replaceChildren(encadre("ok", null, el("p", null, vue.message), el("p", null, chemin(vue.fichier))));
        } catch (erreur) {
          resultat.replaceChildren(erreurBloc(texteErreur(erreur)));
        } finally {
          preparer.disabled = false;
        }
      })(),
    "btn btn-primaire",
  );
  section.replaceChildren(
    el("h2", null, t("diagnostic.rapport.titre")),
    el("p", "sous texte-court", t("diagnostic.rapport.aide")),
    el("label", { for: "rapport-dossier" }, t("diagnostic.rapport.dossier")),
    el("div", "actions", champ, preparer),
    resultat,
  );
}

// ----- Page Jouer : partie en cours --------------------------------------------------------------------------------

/** Ce que la page Jouer montre de la partie en cours : mode diagnostic actif, mods donnés au jeu. */
export function etiquettesPartie(partie: { mode_diagnostic?: boolean; mods_actifs?: number }): HTMLElement | null {
  const etiquettes: HTMLElement[] = [];
  if (partie.mode_diagnostic === true) {
    etiquettes.push(etiquette("avert", t("diagnostic.mode.partie_active")));
  }
  if ((partie.mods_actifs ?? 0) > 0) {
    etiquettes.push(etiquette("avert", tv("mods.partie.actifs", { nombre: partie.mods_actifs ?? 0 })));
  }
  return etiquettes.length === 0 ? null : el("p", "barre-outils", ...etiquettes);
}

// ----- Page Touches : schémas Classique et Standard ---------------------------------------------------------------

/** Les deux schémas des touches à pied, posés d'un clic dans le profil ; `apres` reçoit le compte rendu. */
export function sectionSchemasTouches(profil: string, apres: (message: string, ton: "ok" | "refus") => void): HTMLElement {
  const schema = (identifiant: "classique" | "standard", cleNom: string, cleDescription: string): HTMLElement =>
    el(
      "div",
      "carte",
      el("h3", null, t(cleNom)),
      el("p", "sous texte-court", t(cleDescription)),
      bouton(
        t(cleNom),
        () =>
          void appeler<string>("appliquer_schema_touches", { profil, schema: identifiant }).then(
            (message) => apres(message, "ok"),
            (erreur: unknown) => apres(texteErreur(erreur), "refus"),
          ),
        "btn btn-petit",
      ),
    );
  return el(
    "section",
    "section",
    el("h2", null, t("touches.schema.titre")),
    el("p", "sous texte-court", t("touches.schema.aide")),
    el(
      "div",
      "grille-2",
      schema("classique", "touches.schema.classique.nom", "touches.schema.classique.description"),
      schema("standard", "touches.schema.standard.nom", "touches.schema.standard.description"),
    ),
  );
}

// ----- Page Paramètres : préréglages de diagnostic -------------------------------------------------------------

/** Boutons des préréglages de diagnostic pour le profil ; `apres` reçoit le compte rendu, puis la page se relit. */
export function sectionVariablesDiagnostic(profil: string, apres: (message: string, ton: "ok" | "refus") => void): HTMLElement {
  const prereglages: readonly [string, string][] = [
    ["journal_detaille", t("parametres.diagnostic.journal_detaille")],
    ["plantage_carte", t("parametres.diagnostic.plantage_carte")],
    ["debogage_d3d12", t("parametres.diagnostic.debogage_d3d12")],
  ];
  return el(
    "div",
    "section",
    el("h3", null, t("parametres.diagnostic.titre")),
    el("p", "sous texte-court", t("parametres.diagnostic.aide")),
    el(
      "div",
      "actions",
      ...prereglages.map(([identifiant, libelle]) =>
        bouton(
          libelle,
          () =>
            void appeler<string>("appliquer_variables_diagnostic", { profil, prereglage: identifiant }).then(
              (message) => apres(message, "ok"),
              (erreur: unknown) => apres(texteErreur(erreur), "refus"),
            ),
          "btn btn-petit",
        ),
      ),
    ),
  );
}
