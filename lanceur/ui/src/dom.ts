// Construction du DOM de toute la fenêtre, en un seul module : éléments, boutons, étiquettes d'état, encadrés,
// jauges, cellules et groupes à bascule. Toutes les pages et la coquille l'utilisent.
//
// Le DOM est construit élément par élément, jamais par innerHTML : chemins, textes de profils, lignes de journal et
// de parties.csv sont des données, insérées comme du texte et jamais interprétées (règle S12). Aucun attribut style
// ni gestionnaire en attribut : la CSP (style-src 'self', script-src 'self') les refuse, et el() aussi. Une largeur
// de jauge passe par l'objet style de l'élément, que la CSP permet. Ce module ne cite aucune clé de texte : les
// libellés lui arrivent déjà traduits.

import { type NomIcone, icone } from "./icones.js";

/** Enfant accepté par el() : un nœud, un texte, ou rien. */
export type Enfant = Node | string | null | undefined | false;

/** Classes d'un élément (texte, ou null pour aucune), ou attributs posés tels quels ; « classe » donne className. */
export type Attributs = string | null | Readonly<Record<string, string>>;

/** Marque d'une valeur absente dans un tableau. */
export const SANS_VALEUR = "—";

/**
 * Crée un élément. Le deuxième argument donne ses classes (texte) ou ses attributs (objet : « classe » donne
 * className, les autres sont posés tels quels, sauf style et on…, refusés). Les textes deviennent des nœuds texte.
 */
export function el<K extends keyof HTMLElementTagNameMap>(
  balise: K,
  attributs: Attributs = null,
  ...enfants: readonly Enfant[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(balise);
  if (typeof attributs === "string") {
    if (attributs !== "") {
      element.className = attributs;
    }
  } else if (attributs !== null) {
    for (const [nom, valeur] of Object.entries(attributs)) {
      if (nom === "style" || nom.toLowerCase().startsWith("on")) {
        throw new Error(`attribut refusé : ${nom}`);
      }
      if (nom === "classe") {
        element.className = valeur;
      } else {
        element.setAttribute(nom, valeur);
      }
    }
  }
  ajouter(element, ...enfants);
  return element;
}

/** Ajoute des enfants à un nœud. */
export function ajouter(parent: Node, ...enfants: readonly Enfant[]): void {
  for (const enfant of enfants) {
    if (enfant === null || enfant === undefined || enfant === false) {
      continue;
    }
    parent.appendChild(typeof enfant === "string" ? document.createTextNode(enfant) : enfant);
  }
}

/** Élément de index.html. */
export function element(id: string): HTMLElement {
  const trouve = document.getElementById(id);
  if (trouve === null) {
    throw new Error(`#${id}`);
  }
  return trouve;
}

/** Bouton (type « button », jamais d'envoi de formulaire) qui appelle `action`, avec une icône facultative. */
export function bouton(texte: string, action: () => void, classe = "btn", nomIcone?: NomIcone): HTMLButtonElement {
  const b = el("button", { type: "button", classe }, nomIcone === undefined ? null : icone(nomIcone), texte);
  b.addEventListener("click", action);
  return b;
}

/** Ton d'une étiquette ou d'un encadré : un état (conforme, avertissement, refus), une information, ou rien. */
export type Ton = "ok" | "avert" | "refus" | "info" | "neutre";

/** Icône de chaque ton : jamais la couleur seule, toujours une forme et un mot. */
const ICONES_TON: Readonly<Record<Ton, NomIcone>> = {
  ok: "ok",
  avert: "avert",
  refus: "refus",
  info: "info",
  neutre: "neutre",
};

/** Icône d'un ton. */
export function iconeTon(ton: Ton): SVGSVGElement {
  return icone(ICONES_TON[ton]);
}

/** Étiquette : icône et mot pour un état ; une information (« profil par défaut ») n'a que son mot. */
export function etiquette(ton: Ton, texte: string): HTMLElement {
  return el("span", `etiq ${ton}`, ton === "info" ? null : iconeTon(ton), texte);
}

/** Encadré de message, avec un titre facultatif. */
export function encadre(ton: Ton, titre: string | null, ...contenu: readonly Enfant[]): HTMLElement {
  return el("div", `encadre ${ton}`, titre === null ? null : el("span", "titre-encadre", titre), ...contenu);
}

/** Encadré de refus ou d'erreur, annoncé tout de suite, avec le message français reçu. */
export function erreurBloc(message: string): HTMLElement {
  return el("div", { classe: "encadre refus", role: "alert" }, el("p", null, message));
}

/** Chemin ou nom de fichier, en police à chasse fixe. */
export function chemin(texte: string): HTMLSpanElement {
  return el("span", "chemin", texte);
}

/** Une option d'un groupe de boutons à bascule. */
export interface OptionSegment<V extends string> {
  readonly valeur: V;
  readonly texte: string;
}

/** Groupe de boutons à bascule (aria-pressed), une seule valeur choisie. */
export function segment<V extends string>(
  libelle: string,
  options: readonly OptionSegment<V>[],
  choisie: V,
  choisir: (valeur: V) => void,
): HTMLElement {
  const groupe = el("div", { classe: "segment", role: "group", "aria-label": libelle });
  for (const option of options) {
    const b = bouton(option.texte, () => choisir(option.valeur), "");
    b.setAttribute("aria-pressed", option.valeur === choisie ? "true" : "false");
    groupe.append(b);
  }
  return groupe;
}

/** Cellule de tableau ; une valeur vide s'affiche « — ». */
export function cellule(valeur: string, classe = ""): HTMLTableCellElement {
  const td = el("td", classe, valeur === "" ? SANS_VALEUR : valeur);
  if (valeur === "") {
    td.classList.add("discret");
  }
  return td;
}

/**
 * Jauge (« jauge ») ou barre de progression (« progression »), de 0 à 100. Avec un libellé, c'est une barre de
 * progression lue par les lecteurs d'écran ; sans (null), elle est décorative, sa valeur étant écrite à côté.
 */
export function jauge(pourcent: number, classe: "jauge" | "progression", libelle: string | null): HTMLElement {
  const borne = Math.max(0, Math.min(100, Math.round(pourcent)));
  const remplissage = el("span");
  remplissage.style.width = `${borne}%`;
  if (libelle === null) {
    return el("div", { classe, "aria-hidden": "true" }, remplissage);
  }
  return el(
    "div",
    {
      classe,
      role: "progressbar",
      "aria-valuemin": "0",
      "aria-valuemax": "100",
      "aria-valuenow": String(borne),
      "aria-label": libelle,
    },
    remplissage,
  );
}
