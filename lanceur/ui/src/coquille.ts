// Coquille de la fenêtre : barre latérale (nom, onglets), page affichée et barre d'état. Chaque page s'enregistre dans
// main.ts (un bloc par page) avec sa place dans les onglets ; un onglet n'apparaît que si sa page est enregistrée. La
// page affichée est aussi dans l'adresse (#bilans) : une adresse « #identifiant » ouvre sa page.
//
// La barre latérale a deux groupes : les écrans du lanceur en haut, et en bas les pages d'ordre 90 et plus (la place
// d'une page Paramètres). Sous 60em de large, elle se replie en une colonne d'icônes, le libellé restant lu par les
// lecteurs d'écran et donné en infobulle. Tout en bas, hors des onglets (et donc des raccourcis Ctrl+1 à Ctrl+0), le
// bouton qui ouvre l'invitation au serveur Discord du projet dans le navigateur.

import { el, element } from "./dom.js";
import { type NomIcone, icone } from "./icones.js";
import { HORS_JLVI, appeler, dansJlvi, texteErreur } from "./tauri.js";
import { chargerTextes, t, tv } from "./textes.js";

/** Une page de la fenêtre. */
export interface Page {
  /** Identifiant, pour allerA() et l'adresse de la page (#bilans). */
  readonly id: string;
  /** Place de l'onglet, de haut en bas, comme dans les maquettes : Jouer 10, Profils 20, Shaders 30, Bilans 40,
   *  Journal 50, Diagnostic 60 (À propos 70). À partir de 90 (Paramètres), l'onglet va en bas de la barre. */
  readonly ordre: number;
  /** Clé du libellé de l'onglet (onglet.*). */
  readonly cleOnglet: string;
  /** Icône de l'onglet ; sans elle, celle de ICONES_ONGLETS pour cet identifiant, sinon une page. */
  readonly icone?: NomIcone;
  /** Commande Rust qui rend les textes de la page, chargés une fois au démarrage. */
  readonly commandeTextes: string;
  /** Dessine la page dans le conteneur, vidé avant chaque affichage. */
  afficher(conteneur: HTMLElement, parametres: Readonly<Record<string, string>>): void | Promise<void>;
  /** Appelée quand une autre page est affichée : arrêter les relectures en cours. */
  quitter?(): void;
}

/** Réponse de la commande identite_jlvi (jlvi-ui/src/commandes.rs). */
interface Identite {
  nom: string;
  version: string;
  libelle_version: string;
  /** Langue des textes (« fr » ou « en ») : attribut lang de la page. */
  langue: string;
  /** Mode portable (jlvi-portable.txt à côté de l'exe) : libellé de la barre d'état et détail en infobulle ; null avec
   *  la racine habituelle. */
  portable: { libelle: string; detail: string } | null;
}

/** Partie de la réponse de lister_profils (commandes_jouer.rs) lue par la barre d'état : la racine de JLVI. */
interface RacineJlvi {
  racine: string;
}

/** Partie de la réponse de lien_discord (commandes_communaute.rs) lue par la barre latérale. */
interface LienDiscord {
  /** Libellé du bouton. */
  bouton: string;
  /** Infobulle : l'adresse ouverte. */
  aide: string;
}

/** Ordre à partir duquel un onglet va dans le groupe du bas de la barre latérale. */
const ORDRE_GROUPE_BAS = 90;

/** Icône de l'onglet de chaque page connue, y compris celles à venir (Paramètres, À propos). */
const ICONES_ONGLETS: Readonly<Record<string, NomIcone>> = {
  jouer: "jouer",
  profils: "profils",
  shaders: "chauffe",
  bilans: "bilans",
  journal: "journal",
  diagnostic: "diagnostic",
  parametres: "reglages",
  a_propos: "info",
};

const pages: Page[] = [];
const boutonsOnglets = new Map<string, HTMLButtonElement>();
let courante: Page | null = null;

/** Enregistre une page ; l'ordre d'enregistrement n'importe pas. */
export function enregistrerPage(page: Page): void {
  pages.push(page);
  pages.sort((a, b) => a.ordre - b.ordre);
}

/** Affiche une page, avec ses paramètres (par exemple le profil à choisir). */
export function allerA(id: string, parametres: Readonly<Record<string, string>> = {}): void {
  const page = pages.find((candidate) => candidate.id === id);
  if (page === undefined) {
    return;
  }
  courante?.quitter?.();
  courante = page;
  if (location.hash !== `#${id}`) {
    // Sans nouvelle entrée d'historique ni événement hashchange : l'adresse suit seulement la page affichée.
    history.replaceState(null, "", `#${id}`);
  }
  for (const [idOnglet, onglet] of boutonsOnglets) {
    if (idOnglet === id) {
      onglet.setAttribute("aria-current", "page");
    } else {
      onglet.removeAttribute("aria-current");
    }
  }
  const contenu = element("contenu");
  contenu.replaceChildren();
  contenu.scrollTop = 0;
  void page.afficher(contenu, parametres);
}

/** Bouton d'onglet : icône et libellé ; le libellé sert aussi d'infobulle quand la barre est repliée. */
function boutonOnglet(page: Page): HTMLButtonElement {
  const libelle = t(page.cleOnglet);
  const onglet = el(
    "button",
    { type: "button", classe: "onglet", title: libelle },
    icone(page.icone ?? ICONES_ONGLETS[page.id] ?? "page"),
    el("span", "libelle", libelle),
  );
  onglet.addEventListener("click", () => allerA(page.id));
  return onglet;
}

/** Charge les textes, dessine les onglets, la barre latérale et la barre d'état, puis affiche la page de l'adresse ou
 *  la première. */
export async function demarrer(): Promise<void> {
  if (!dansJlvi()) {
    // Hors de JLVI, aucun texte de fr.json ni aucune commande : rien d'autre ne peut s'afficher.
    element("contenu").replaceChildren(el("p", "sous", HORS_JLVI));
    return;
  }
  for (const commande of new Set(pages.map((page) => page.commandeTextes))) {
    try {
      await chargerTextes(commande);
    } catch {
      // Commande refusée : les clés de ces pages s'affichent comme des textes manquants.
    }
  }
  const onglets = element("onglets");
  onglets.setAttribute("aria-label", t("app.navigation"));
  const haut = el("div", "onglets-groupe");
  const bas = el("div", "onglets-groupe onglets-bas");
  for (const page of pages) {
    const onglet = boutonOnglet(page);
    boutonsOnglets.set(page.id, onglet);
    (page.ordre >= ORDRE_GROUPE_BAS ? bas : haut).append(onglet);
  }
  onglets.replaceChildren(haut, bas);
  void dessinerIdentite();
  void dessinerCommunaute();
  window.addEventListener("hashchange", () => allerA(location.hash.slice(1)));
  const demandee = pages.find((page) => page.id === location.hash.slice(1)) ?? pages[0];
  if (demandee !== undefined) {
    allerA(demandee.id);
  }
}

/** Élément de la barre d'état : icône et texte. */
function itemPied(classe: string, nomIcone: NomIcone, texte: string): HTMLElement {
  return el("span", `pied-item ${classe}`, icone(nomIcone), el("span", "pied-texte", texte));
}

/** Nom de la barre latérale ; barre d'état : garde de l'administrateur, aucun réseau, mode portable s'il est actif,
 *  racine de JLVI, nom et version. */
async function dessinerIdentite(): Promise<void> {
  const pied = element("pied");
  const gardes = el(
    "div",
    "pied-gardes",
    itemPied("ok", "bouclier", t("verif.administrateur")),
    itemPied("ok", "hors-ligne", t("app.aucun_reseau")),
  );
  const version = el("div", "pied-version", el("span", "pied-nom", t("app.nom")));
  pied.replaceChildren(gardes, version);
  try {
    const identite = await appeler<Identite>("identite_jlvi");
    document.documentElement.lang = identite.langue;
    element("nom").textContent = identite.nom;
    version.replaceChildren(el("span", "pied-nom", identite.nom), el("span", null, identite.libelle_version));
    if (identite.portable !== null) {
      const portable = itemPied("portable", "info", identite.portable.libelle);
      portable.title = identite.portable.detail;
      gardes.append(portable);
    }
  } catch {
    // Sans identité, le nom de fr.json reste affiché.
  }
  try {
    const { racine } = await appeler<RacineJlvi>("lister_profils");
    const item = itemPied("racine", "dossier", tv("profils.racine", { dossier: racine }));
    item.title = racine;
    gardes.append(item);
  } catch {
    // Racine illisible : la page Profils dit pourquoi.
  }
}

/** Bas de la barre latérale : le bouton qui ouvre l'invitation au serveur Discord du projet dans le navigateur. JLVI ne
 *  fait aucune requête, et la commande n'a aucun paramètre : la page ne donne jamais d'adresse. Un échec s'affiche sous
 *  le bouton ; la réussite est seulement annoncée aux lecteurs d'écran (le navigateur s'ouvre). */
async function dessinerCommunaute(): Promise<void> {
  const zone = element("communaute");
  let lien: LienDiscord;
  try {
    lien = await appeler<LienDiscord>("lien_discord");
  } catch {
    // Commande refusée : pas de bouton.
    return;
  }
  const retour = el("p", { classe: "communaute-retour", role: "status" });
  const ouvrir = el(
    "button",
    { type: "button", classe: "lien-communaute", title: lien.aide },
    icone("discussion"),
    el("span", "libelle", lien.bouton),
  );
  ouvrir.addEventListener("click", () => {
    void appeler<string>("ouvrir_discord")
      .then((message) => {
        retour.className = "communaute-retour cache-visuel";
        retour.replaceChildren(message);
      })
      .catch((erreur: unknown) => {
        retour.className = "communaute-retour refus";
        retour.replaceChildren(texteErreur(erreur));
      });
  });
  zone.replaceChildren(ouvrir, retour);
}
