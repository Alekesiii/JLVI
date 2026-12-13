// Page À propos (maquette maquettes/a-propos.html) : version, identifiant de construction, licence et crédits, rendus
// par la commande Rust a_propos (commandes_gestion.rs) depuis LICENSE et README.fr.md du dépôt, embarqués à la
// compilation. Rien n'est lu sur le réseau ; « Vérifier un téléchargement » lit seulement les fichiers que
// l'utilisateur désigne. L'onglet est dans le groupe du bas de la barre latérale.
// Deux panneaux ont un bouton qui ouvre une page dans le navigateur, sans requête de JLVI : les versions publiées et
// le serveur Discord du projet (commandes_versions.rs, commandes_communaute.rs).

import type { Page } from "../coquille.js";
import { type Ton, bouton, chemin, el, encadre, erreurBloc, etiquette } from "../dom.js";
import { appeler, attente, messageErreur, t } from "./commun.js";

/** Commande qui rend les textes de cette page et des compléments des autres pages (complements.ts). */
const COMMANDE_TEXTES_COMPLEMENTS = "textes_complements";

/** Réponse de a_propos. */
interface AProposVue {
  nom: string;
  libelle_version: string;
  construction: string;
  licence: string;
  licence_spdx: string;
  texte_licence: string;
  remerciements: string;
  credits: string[];
  aucun_reseau: string;
  /** Racine par défaut, celle de jlvi.json : %LOCALAPPDATA%\JLVI, ou donnees à côté de l'exe en mode portable. */
  donnees: string;
  /** Mode portable : le marqueur et le dossier des données ; null avec la racine habituelle. */
  portable: string | null;
}

/**
 * Réponse de page_des_versions (commandes_versions.rs), textes compris : à la place d'une mise à jour en un clic, un
 * bouton qui ouvre la page des versions du dépôt public dans le navigateur. JLVI ne fait aucune requête.
 */
interface VueVersions {
  titre: string;
  texte: string;
  verification: string;
  bouton: string | null;
  adresse: string | null;
}

/** Panneau des versions publiées ; sans dépôt public (construction de développement), pas de bouton. */
function panneauVersions(vue: VueVersions): HTMLElement {
  const retour = el("p", { classe: "sous", role: "status" });
  const panneau = el("section", "panneau section", el("div", "panneau-tete", el("h2", null, vue.titre)), el("p", null, vue.texte));
  if (vue.bouton !== null && vue.adresse !== null) {
    panneau.append(
      el("p", "sous", chemin(vue.adresse)),
      el(
        "div",
        "actions",
        bouton(vue.bouton, () => {
          void appeler<string>("ouvrir_page_des_versions")
            .then((message) => retour.replaceChildren(message))
            .catch((erreur: unknown) => retour.replaceChildren(messageErreur(erreur)));
        }),
      ),
      retour,
    );
  }
  panneau.append(el("p", "sous", vue.verification));
  return panneau;
}

/** Réponse de verifier_telechargement (commandes_versions.rs) : une ligne par fichier, puis le verdict. */
interface VueVerification {
  titre: string;
  lignes: { texte: string; ton: Ton }[];
  verdict: string;
  ton: Ton;
}

/**
 * « Vérifier un téléchargement » (idée de la proposition vodka #1347) : JLVI relit en entier chaque fichier nommé par
 * SHA256SUMS.txt, ou un seul fichier comparé à l'empreinte collée. Il ne télécharge rien et n'écrit rien ; la page
 * n'envoie qu'un chemin et une empreinte, contrôlés par Rust.
 */
function panneauVerification(): HTMLElement {
  const champChemin = el("input", { type: "text", id: "chemin-sommes", spellcheck: "false" });
  const champEmpreinte = el("input", { type: "text", id: "empreinte-sommes", spellcheck: "false" });
  const resultat = el("div", { role: "status" });
  const verifier = (): void => {
    resultat.replaceChildren(attente());
    const empreinte = champEmpreinte.value.trim();
    void appeler<VueVerification>("verifier_telechargement", {
      chemin: champChemin.value,
      empreinte: empreinte === "" ? null : empreinte,
    })
      .then((vue) => {
        resultat.replaceChildren(
          encadre(
            vue.ton,
            vue.titre,
            el("ul", "puces", ...vue.lignes.map((ligne) => el("li", null, etiquette(ligne.ton, ligne.texte)))),
            el("p", null, vue.verdict),
          ),
        );
      })
      .catch((erreur: unknown) => resultat.replaceChildren(erreurBloc(messageErreur(erreur))));
  };
  return el(
    "section",
    "panneau section",
    el("div", "panneau-tete", el("h2", null, t("sommes.titre"))),
    el("p", "sous", t("sommes.aide")),
    el(
      "div",
      "carte champ",
      el("label", { for: "chemin-sommes" }, el("strong", null, t("sommes.chemin"))),
      el("div", "champ-saisie", champChemin, bouton(t("sommes.verifier"), verifier)),
      el("label", { for: "empreinte-sommes" }, el("strong", null, t("sommes.empreinte"))),
      champEmpreinte,
    ),
    resultat,
  );
}

/**
 * Réponse de lien_discord (commandes_communaute.rs), textes compris : un bouton qui ouvre l'invitation au serveur
 * Discord du projet dans le navigateur. JLVI ne fait aucune requête, et la page ne donne aucune adresse.
 */
interface VueDiscord {
  titre: string;
  texte: string;
  bouton: string;
  aide: string;
  adresse: string;
}

/** Panneau de la communauté : le serveur Discord du projet, son adresse et le bouton qui l'ouvre. */
function panneauDiscord(vue: VueDiscord): HTMLElement {
  const retour = el("p", { classe: "sous", role: "status" });
  const rejoindre = bouton(
    vue.bouton,
    () => {
      void appeler<string>("ouvrir_discord")
        .then((message) => retour.replaceChildren(message))
        .catch((erreur: unknown) => retour.replaceChildren(messageErreur(erreur)));
    },
    "btn",
    "discussion",
  );
  rejoindre.title = vue.aide;
  return el(
    "section",
    "panneau section",
    el("div", "panneau-tete", el("h2", null, vue.titre)),
    el("p", null, vue.texte),
    el("p", "sous", chemin(vue.adresse)),
    el("div", "actions", rejoindre),
    retour,
  );
}

/** Texte de la licence, une ligne numérotée par ligne du fichier, dans la console de la fenêtre. */
function texteLicence(texte: string): HTMLElement {
  const lignes = el("ol");
  texte.split("\n").forEach((ligne, rang) => {
    lignes.append(el("li", null, el("span", "num", String(rang + 1)), el("span", "txt", ligne)));
  });
  return el("div", "console", lignes);
}

function rendre(vue: AProposVue): HTMLElement[] {
  return [
    el(
      "div",
      "grille-2",
      el(
        "section",
        "panneau",
        el("div", "panneau-tete", el("h2", null, t("a_propos.titre"))),
        el("p", null, el("strong", null, `${vue.nom} · ${vue.libelle_version}`)),
        el("p", "sous", vue.construction),
        el("p", "sous", vue.aucun_reseau),
        el("p", "sous", vue.donnees),
        vue.portable === null ? null : el("p", "sous", vue.portable),
      ),
      el(
        "section",
        "panneau",
        el("div", "panneau-tete", el("h2", null, t("a_propos.licence_titre"))),
        el("p", null, vue.licence),
        el("p", "sous", vue.licence_spdx),
      ),
    ),
    el(
      "section",
      "panneau section",
      el("div", "panneau-tete", el("h2", null, t("a_propos.credits_titre"))),
      el("p", null, vue.remerciements),
      el("ul", "puces section texte-court", ...vue.credits.map((credit) => el("li", null, credit))),
    ),
    el(
      "section",
      "section",
      el("details", null, el("summary", null, t("a_propos.texte_licence")), texteLicence(vue.texte_licence)),
    ),
  ];
}

export const pageAPropos: Page = {
  id: "a_propos",
  cleOnglet: "onglet.a_propos",
  icone: "info",
  ordre: 95,
  commandeTextes: COMMANDE_TEXTES_COMPLEMENTS,
  afficher(conteneur: HTMLElement): void {
    const zone = el("div", null, attente());
    conteneur.replaceChildren(el("div", "tete-page", el("h1", null, t("onglet.a_propos"))), zone);
    void Promise.all([
      appeler<AProposVue>("a_propos"),
      appeler<VueVersions>("page_des_versions"),
      appeler<VueDiscord>("lien_discord"),
    ])
      .then(([vue, versions, discord]) => {
        const blocs = rendre(vue);
        blocs.splice(1, 0, panneauVersions(versions), panneauVerification(), panneauDiscord(discord));
        zone.replaceChildren(...blocs);
      })
      .catch((erreur: unknown) => zone.replaceChildren(erreurBloc(messageErreur(erreur))));
  },
};
