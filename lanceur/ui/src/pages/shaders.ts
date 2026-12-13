// Page Shaders (maquette maquettes/shaders.html) : où en est la chauffe des shaders d'après le dernier journal de
// partie, lu par la commande Rust chauffe_shaders, même pendant que le jeu l'écrit. Relu toutes les 5 s tant que la
// page est affichée et la fenêtre visible ; rien n'est écrit ni lancé.

import { type Ton, bouton, el, erreurBloc, etiquette, jauge } from "../dom.js";
import { COMMANDE_TEXTES, appeler, attente, messageErreur, t, type Page } from "./commun.js";
import { sectionShaders } from "./complements.js";

type Verdict = "chaud" | "froid" | "inconnu";

/** Réponse de chauffe_shaders (commandes_lecture::ChauffeShaders). */
interface ChauffeShaders {
  journal: string | null;
  sous_titre: string | null;
  verdict: Verdict;
  texte: string;
  refaits: string | null;
  pourcent_refaits: number | null;
  releve: string | null;
  ligne_en_cours: string | null;
}

const VERDICTS: Readonly<Record<Verdict, { readonly ton: Ton; readonly cle: string }>> = {
  chaud: { ton: "ok", cle: "shaders.chauffe.verdict_chaud" },
  froid: { ton: "refus", cle: "shaders.chauffe.verdict_froid" },
  inconnu: { ton: "neutre", cle: "shaders.chauffe.verdict_inconnu" },
};

/** Intervalle des relectures, en millisecondes. */
const RELECTURE_MS = 5000;

let zoneActive: HTMLElement | null = null;
let minuterie: number | undefined;
let enCours = false;

function rendre(zone: HTMLElement, chauffe: ChauffeShaders): void {
  const verdict = VERDICTS[chauffe.verdict];
  const contenu: HTMLElement[] = [];
  if (chauffe.sous_titre !== null) {
    contenu.push(el("p", { classe: "sous" }, chauffe.sous_titre));
  }
  contenu.push(el("p", { classe: "etat-chauffe" }, etiquette(verdict.ton, t(verdict.cle)), el("span", {}, chauffe.texte)));
  if (chauffe.refaits !== null && chauffe.pourcent_refaits !== null) {
    contenu.push(
      el(
        "div",
        { classe: "ligne chauffe-avancement" },
        jauge(chauffe.pourcent_refaits, "progression", chauffe.refaits),
        el("span", { classe: "n" }, chauffe.refaits),
      ),
    );
  }
  if (chauffe.releve !== null) {
    contenu.push(el("p", { classe: "sous" }, chauffe.releve));
  }
  if (chauffe.ligne_en_cours !== null) {
    contenu.push(el("p", { classe: "sous discret" }, chauffe.ligne_en_cours));
  }
  contenu.push(el("p", { classe: "sous discret note-relecture" }, t("shaders.chauffe.relecture")));
  zone.replaceChildren(...contenu);
}

async function relire(): Promise<void> {
  const zone = zoneActive;
  if (zone === null || enCours) {
    return;
  }
  enCours = true;
  try {
    const chauffe = await appeler<ChauffeShaders>("chauffe_shaders");
    if (zoneActive === zone) {
      rendre(zone, chauffe);
    }
  } catch (erreur: unknown) {
    if (zoneActive === zone) {
      zone.replaceChildren(erreurBloc(messageErreur(erreur)));
    }
  } finally {
    enCours = false;
  }
}

function arreter(): void {
  if (minuterie !== undefined) {
    window.clearInterval(minuterie);
    minuterie = undefined;
  }
}

export const pageShaders: Page = {
  id: "shaders",
  cleOnglet: "onglet.shaders",
  ordre: 30,
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur: HTMLElement): void {
    arreter();
    const zone = el("div", { "aria-live": "polite" }, attente());
    zoneActive = zone;
    conteneur.replaceChildren(
      el("div", { classe: "tete-page" }, el("h1", {}, t("onglet.shaders"))),
      el(
        "section",
        { classe: "panneau" },
        el(
          "div",
          { classe: "panneau-tete" },
          el("h2", {}, t("shaders.chauffe.titre")),
          bouton(t("commun.relire"), () => void relire(), "btn", "relire"),
        ),
        zone,
      ),
    );
    conteneur.append(sectionShaders());
    void relire();
    minuterie = window.setInterval(() => {
      if (!document.hidden) {
        void relire();
      }
    }, RELECTURE_MS);
  },
  quitter(): void {
    arreter();
    zoneActive = null;
  },
};
