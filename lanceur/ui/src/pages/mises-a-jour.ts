// Section « Mises à jour » de la page Paramètres et pastille « Mise à jour disponible » de la barre latérale
// (commandes de jlvi-ui/src/commandes_mises_a_jour.rs). Le seul accès réseau de JLVI est fait par Rust, vers le dépôt
// GitHub public du projet : la page, elle, reste sans réseau (CSP de tauri.conf.json) et ne donne jamais d'adresse ni
// de chemin. Les notes de version sont insérées comme du texte, jamais comme du HTML. Télécharger, installer, mettre à
// jour un profil et ouvrir le nouveau lanceur demandent chacun un clic, et les trois derniers une confirmation.

import { allerA } from "../coquille.js";
import { type Ton, bouton, chemin, el, element, encadre, erreurBloc, etiquette, jauge } from "../dom.js";
import { icone } from "../icones.js";
import { chargerTextes } from "../textes.js";
import { appeler, attente, messageErreur, t, tAvec } from "./commun.js";
import { confirmer } from "./vues-lanceur.js";

/** Commande qui rend les textes de cette section. */
const COMMANDE_TEXTES = "textes_mises_a_jour";
/** Relecture du téléchargement en cours, en millisecondes. */
const PERIODE_SUIVI = 500;

/** Une ligne de détail (lanceur, couche d'un profil), avec son ton. */
interface LigneVue {
  texte: string;
  ton: Ton;
}

/** Réponse de rechercher_mises_a_jour. */
interface VueRecherche {
  etat: "coupee" | "a_jour" | "disponible";
  message: string;
  version: string | null;
  titre: string | null;
  notes: string | null;
  page: string | null;
  date: string | null;
  details: LigneVue[];
  bouton_telecharger: string | null;
  dossier: string | null;
}

/** Réponse de telecharger_mise_a_jour et de suivre_telechargement. */
interface VueTelechargement {
  etape: "aucun" | "en_cours" | "verifie" | "echec";
  message: string;
  pourcent: number;
  destination: string | null;
  bouton_installer: string | null;
}

/** Un profil JLVI que l'installation propose de mettre à jour. */
interface ProfilVue {
  profil: string;
  texte: string;
  bouton: string;
}

/** Réponse de installer_mise_a_jour. */
interface VueInstallation {
  version: string;
  dossier: string;
  message: string;
  profils_titre: string;
  profils_aide: string;
  profils: ProfilVue[];
  lanceur: string | null;
  lanceur_titre: string;
  lanceur_aide: string;
  bouton_lanceur: string | null;
}

/** Réponse de etat_mises_a_jour (aucune requête). */
interface VueEtat {
  auto: boolean;
  reseau: string;
  dossier: string;
  recherche: VueRecherche | null;
  telechargement: VueTelechargement;
  installation: VueInstallation | null;
}

/** Les trois zones de la section, redessinées chacune à son tour. */
interface Zones {
  recherche: HTMLElement;
  telechargement: HTMLElement;
  installation: HTMLElement;
}

let textesCharges = false;
/** Version trouvée par la dernière recherche, pour le titre de la confirmation d'installation. */
let versionTrouvee = "";
/** Relecture du téléchargement en cours. */
let minuterie: number | null = null;
/** Vrai si la pastille a été cliquée : la section se montre dès qu'elle est dessinée. */
let montrerLaSection = false;

async function chargerLesTextes(): Promise<void> {
  if (!textesCharges) {
    await chargerTextes(COMMANDE_TEXTES);
    textesCharges = true;
  }
}

/**
 * Recherche au démarrage de la fenêtre : Rust ne fait la requête que si le réglage est allumé (sinon, aucune), et une
 * seule fois par session. Une version plus récente fait paraître la pastille. Un échec reste silencieux ici : la
 * section le dira au prochain clic sur « Rechercher des mises à jour ».
 */
export async function rechercherAuDemarrage(): Promise<void> {
  try {
    await chargerLesTextes();
    const vue = await appeler<VueRecherche>("rechercher_mises_a_jour", { demarrage: true });
    if (vue.etat === "disponible") {
      afficherPastille();
    }
  } catch {
    // Hors ligne ou GitHub injoignable : rien à montrer au démarrage.
  }
}

/** Pastille discrète au-dessus du lien Discord ; elle mène à la section Mises à jour de la page Paramètres. */
function afficherPastille(): void {
  if (document.getElementById("pastille-maj") !== null) {
    return;
  }
  const pastille = el(
    "button",
    { type: "button", classe: "pastille-maj", id: "pastille-maj", title: t("maj.pastille_aide") },
    icone("relire"),
    el("span", "libelle", t("maj.pastille")),
  );
  pastille.addEventListener("click", () => {
    montrerLaSection = true;
    allerA("parametres");
  });
  element("communaute").before(pastille);
}

/** Section « Mises à jour », ajoutée en bas de la page Paramètres. */
export function sectionMisesAJour(): HTMLElement {
  const section = el("section", { classe: "bloc", id: "mises-a-jour" }, attente());
  void dessinerSection(section);
  return section;
}

/** Arrête la relecture du téléchargement (page quittée). */
export function quitterMisesAJour(): void {
  if (minuterie !== null) {
    window.clearInterval(minuterie);
    minuterie = null;
  }
}

async function dessinerSection(section: HTMLElement): Promise<void> {
  try {
    await chargerLesTextes();
    const etat = await appeler<VueEtat>("etat_mises_a_jour");
    remplirSection(section, etat);
  } catch (erreur: unknown) {
    section.replaceChildren(erreurBloc(messageErreur(erreur)));
  }
  if (montrerLaSection) {
    montrerLaSection = false;
    section.scrollIntoView({ block: "start" });
  }
}

function remplirSection(section: HTMLElement, etat: VueEtat): void {
  const auto = el("input", { type: "checkbox", id: "maj-auto" });
  auto.checked = etat.auto;
  const retourReglage = el("p", { classe: "sous", role: "status" });
  auto.addEventListener("change", () => {
    const voulu = auto.checked;
    void appeler<string>("reglage_mises_a_jour", { auto: voulu })
      .then((message) => retourReglage.replaceChildren(message))
      .catch((erreur: unknown) => {
        auto.checked = !voulu;
        retourReglage.replaceChildren(messageErreur(erreur));
      });
  });
  const zones: Zones = {
    recherche: el("div", { "aria-live": "polite" }),
    telechargement: el("div", { "aria-live": "polite" }),
    installation: el("div", { "aria-live": "polite" }),
  };
  const rechercher = bouton(t("maj.bouton_rechercher"), () => void lancerRecherche(zones), "btn", "relire");
  section.replaceChildren(
    el("h2", null, t("maj.titre")),
    el("p", "texte-court", t("maj.introduction")),
    el("p", "sous texte-court", etat.reseau),
    el(
      "div",
      "carte champ",
      el("label", { classe: "option", for: "maj-auto" }, auto, t("maj.reglage_auto")),
      el("p", "sous", t("maj.reglage_aide")),
      retourReglage,
    ),
    el("div", "actions", rechercher),
    zones.recherche,
    zones.telechargement,
    zones.installation,
  );
  if (etat.recherche !== null) {
    dessinerRecherche(zones, etat.recherche);
  }
  if (etat.telechargement.etape !== "aucun") {
    dessinerTelechargement(zones, etat.telechargement);
    if (etat.telechargement.etape === "en_cours") {
      suivre(zones);
    }
  }
  if (etat.installation !== null) {
    dessinerInstallation(zones.installation, etat.installation);
  }
}

async function lancerRecherche(zones: Zones): Promise<void> {
  zones.recherche.replaceChildren(attente());
  try {
    const vue = await appeler<VueRecherche>("rechercher_mises_a_jour", { demarrage: false });
    dessinerRecherche(zones, vue);
    if (vue.etat === "disponible") {
      afficherPastille();
    }
  } catch (erreur: unknown) {
    zones.recherche.replaceChildren(erreurBloc(messageErreur(erreur)));
  }
}

function tonRecherche(vue: VueRecherche): Ton {
  if (vue.etat === "disponible") {
    return "avert";
  }
  return vue.etat === "a_jour" ? "ok" : "neutre";
}

function dessinerRecherche(zones: Zones, vue: VueRecherche): void {
  versionTrouvee = vue.version ?? "";
  const blocs: HTMLElement[] = [
    encadre(
      tonRecherche(vue),
      vue.message,
      vue.titre === null ? null : el("p", null, el("strong", null, vue.titre)),
      vue.date === null ? null : el("p", "sous", vue.date),
      vue.details.length === 0
        ? null
        : el("ul", "puces", ...vue.details.map((ligne) => el("li", null, etiquette(ligne.ton, ligne.texte)))),
      vue.page === null ? null : el("p", "sous", chemin(vue.page)),
    ),
  ];
  if (vue.notes !== null && vue.notes !== "") {
    blocs.push(
      el(
        "details",
        "section",
        el("summary", null, t("maj.notes_titre")),
        el("p", "sous", t("maj.notes_aide")),
        // Texte brut : aucune balise n'est interprétée (textContent).
        el("div", "console notes-maj", el("p", "pre", vue.notes)),
      ),
    );
  }
  if (vue.etat === "disponible" && vue.bouton_telecharger !== null) {
    blocs.push(
      el(
        "div",
        "actions",
        bouton(vue.bouton_telecharger, () => void lancerTelechargement(zones), "btn btn-primaire", "dossier"),
      ),
      vue.dossier === null ? el("span") : el("p", "sous", vue.dossier),
      el("p", "sous texte-court", t("maj.limites")),
    );
  }
  zones.recherche.replaceChildren(...blocs);
}

async function lancerTelechargement(zones: Zones): Promise<void> {
  try {
    const vue = await appeler<VueTelechargement>("telecharger_mise_a_jour");
    dessinerTelechargement(zones, vue);
    suivre(zones);
  } catch (erreur: unknown) {
    zones.telechargement.replaceChildren(erreurBloc(messageErreur(erreur)));
  }
}

function suivre(zones: Zones): void {
  quitterMisesAJour();
  minuterie = window.setInterval(() => {
    void appeler<VueTelechargement>("suivre_telechargement")
      .then((vue) => {
        dessinerTelechargement(zones, vue);
        if (vue.etape !== "en_cours") {
          quitterMisesAJour();
        }
      })
      .catch(() => quitterMisesAJour());
  }, PERIODE_SUIVI);
}

function dessinerTelechargement(zones: Zones, vue: VueTelechargement): void {
  const blocs: HTMLElement[] = [el("h3", null, t("maj.telechargement.titre"))];
  if (vue.etape === "en_cours") {
    blocs.push(
      jauge(vue.pourcent, "progression", vue.message),
      el("p", { classe: "sous", role: "status" }, vue.message),
      el(
        "div",
        "actions",
        bouton(t("commun.annuler"), () => void appeler("annuler_telechargement"), "btn btn-petit"),
      ),
    );
  } else if (vue.etape === "verifie") {
    blocs.push(encadre("ok", null, el("p", null, vue.message)));
    const destination = vue.destination;
    if (destination !== null && vue.bouton_installer !== null) {
      blocs.push(
        el("p", "sous", chemin(destination)),
        el(
          "div",
          "actions",
          bouton(vue.bouton_installer, () => void installer(zones, destination), "btn btn-primaire", "bouclier"),
        ),
      );
    }
  } else if (vue.etape === "echec") {
    blocs.push(erreurBloc(vue.message));
  }
  zones.telechargement.replaceChildren(...blocs);
}

async function installer(zones: Zones, dossier: string): Promise<void> {
  const accord = await confirmer(
    tAvec("maj.installation.confirmation_titre", { version: versionTrouvee }),
    tAvec("maj.installation.confirmation", { dossier }),
    t("maj.installation.confirmer"),
  );
  if (!accord) {
    return;
  }
  zones.installation.replaceChildren(attente());
  try {
    const vue = await appeler<VueInstallation>("installer_mise_a_jour", { dossier, confirme: true });
    dessinerInstallation(zones.installation, vue);
  } catch (erreur: unknown) {
    zones.installation.replaceChildren(erreurBloc(messageErreur(erreur)));
  }
}

function dessinerInstallation(zone: HTMLElement, vue: VueInstallation): void {
  const blocs: HTMLElement[] = [encadre("ok", null, el("p", null, vue.message))];
  if (vue.profils.length > 0) {
    blocs.push(el("h3", null, vue.profils_titre), el("p", "sous texte-court", vue.profils_aide));
    for (const profil of vue.profils) {
      const retour = el("div", { "aria-live": "polite" });
      blocs.push(
        el(
          "div",
          "carte",
          el("p", null, profil.texte),
          el(
            "div",
            "actions",
            bouton(profil.bouton, () => void mettreAJourProfil(profil.profil, vue.dossier, retour), "btn", "profils"),
          ),
          retour,
        ),
      );
    }
  }
  blocs.push(el("h3", null, vue.lanceur_titre), el("p", "sous texte-court", vue.lanceur_aide));
  if (vue.bouton_lanceur !== null) {
    const retour = el("div", { "aria-live": "polite" });
    blocs.push(el("div", "actions", bouton(vue.bouton_lanceur, () => void ouvrirLanceur(retour), "btn", "jouer")), retour);
  }
  zone.replaceChildren(...blocs);
}

async function mettreAJourProfil(profil: string, paquet: string, retour: HTMLElement): Promise<void> {
  const accord = await confirmer(
    tAvec("maj.profil.confirmation_titre", { profil }),
    tAvec("maj.profil.confirmation", { profil, paquet }),
    t("maj.profil.confirmer"),
  );
  if (!accord) {
    return;
  }
  retour.replaceChildren(attente());
  try {
    const message = await appeler<string>("mettre_a_jour_profil", { profil, confirme: true });
    retour.replaceChildren(encadre("ok", null, el("p", null, message)));
  } catch (erreur: unknown) {
    retour.replaceChildren(erreurBloc(messageErreur(erreur)));
  }
}

async function ouvrirLanceur(retour: HTMLElement): Promise<void> {
  const accord = await confirmer(
    t("maj.lanceur.confirmation_titre"),
    t("maj.lanceur.confirmation"),
    t("maj.lanceur.confirmer"),
  );
  if (!accord) {
    return;
  }
  try {
    const message = await appeler<string>("ouvrir_nouveau_lanceur", { confirme: true });
    retour.replaceChildren(encadre("ok", null, el("p", null, message)));
  } catch (erreur: unknown) {
    retour.replaceChildren(erreurBloc(messageErreur(erreur)));
  }
}
