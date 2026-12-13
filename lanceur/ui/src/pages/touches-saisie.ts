// Saisie d'une touche pour la page Touches, sans DOM : le nom que la couche donnera à la touche appuyée, et la
// disposition du clavier.
//
// La couche lit les touches virtuelles de Windows (GetAsyncKeyState) : pour une lettre, c'est la touche qui porte cette
// lettre dans la disposition en service (sur un AZERTY, la touche à la place du W d'un QWERTY est la touche Z). Sous
// WebView2 (Chromium), KeyboardEvent.keyCode est cette même touche virtuelle de Windows ; KeyboardEvent.code, lui, est
// la position sur un clavier QWERTY. Le nom vient donc de keyCode, par la table des noms que rend Rust (celle de la
// couche, jlvi_core::touches::catalogue) ; une touche sans nom s'écrit en hexadécimal (0x6B), comme la couche
// l'accepte.

/** Disposition du clavier. */
export type Disposition = "qwerty" | "azerty" | "qwertz";

/** Ce que la page lit d'un appui sur une touche. */
export interface AppuiTouche {
  readonly keyCode: number;
  readonly key: string;
}

/** Touches virtuelles que Windows ne donne pas pour une vraie touche (IME, inconnue). */
const SANS_TOUCHE = new Set([0, 229, 255]);

/** Nom que la couche donne à la touche appuyée, ou null si elle n'en a pas. */
export function nomDeLaTouche(appui: AppuiTouche, noms: ReadonlyMap<number, string>): string | null {
  const touche = appui.keyCode;
  if (!Number.isInteger(touche) || touche < 1 || touche > 254 || SANS_TOUCHE.has(touche)) {
    return null;
  }
  return noms.get(touche) ?? `0x${touche.toString(16).toUpperCase().padStart(2, "0")}`;
}

/** Caractère imprimé sur la touche appuyée, s'il diffère du nom de la couche (ponctuation, chiffres d'un AZERTY). */
export function toucheImprimee(appui: AppuiTouche, nom: string): string | null {
  const imprime = appui.key.length === 1 ? appui.key.toUpperCase() : null;
  return imprime !== null && imprime.trim() !== "" && imprime !== nom ? imprime : null;
}

/** Nom d'un bouton de la souris (MouseEvent.button : 0 gauche, 1 milieu, 2 droit, 3 et 4 latéraux). */
export function nomDuBouton(bouton: number): string | null {
  const noms: Readonly<Record<number, string>> = { 0: "Mouse1", 1: "Mouse3", 2: "Mouse2", 3: "Mouse4", 4: "Mouse5" };
  return noms[bouton] ?? null;
}

/** Nom d'un cran de la molette (WheelEvent.deltaY : négatif vers le haut). */
export function nomDeLaMolette(deltaY: number): string | null {
  if (deltaY < 0) {
    return "WheelUp";
  }
  return deltaY > 0 ? "WheelDown" : null;
}

/** Disposition d'après la carte du clavier (code physique → caractère imprimé), ou null si elle ne se reconnaît pas. */
export function dispositionDepuis(caractere: (code: string) => string | undefined): Disposition | null {
  const lettre = (code: string): string | undefined => caractere(code)?.toLowerCase();
  if (lettre("KeyQ") === "a" && lettre("KeyW") === "z") {
    return "azerty";
  }
  if (lettre("KeyY") === "z" && lettre("KeyZ") === "y") {
    return "qwertz";
  }
  if (lettre("KeyQ") === "q" && lettre("KeyW") === "w" && lettre("KeyY") === "y") {
    return "qwerty";
  }
  return null;
}

/** Partie de l'API Keyboard Map de Chromium utilisée ici. */
interface ClavierNavigateur {
  getLayoutMap(): Promise<{ get(code: string): string | undefined }>;
}

/** Attente la plus longue de la carte du clavier : sans réponse (fenêtre sans le focus), la page ne l'attend pas. */
const ATTENTE_CARTE_MS = 800;

/** Disposition du clavier de l'utilisateur, si WebView2 donne la carte du clavier à temps ; sinon null. */
export async function detecterDisposition(): Promise<Disposition | null> {
  const clavier = (navigator as Navigator & { keyboard?: ClavierNavigateur }).keyboard;
  if (clavier === undefined || typeof clavier.getLayoutMap !== "function") {
    return null;
  }
  const delai = new Promise<null>((resoudre) => {
    window.setTimeout(() => resoudre(null), ATTENTE_CARTE_MS);
  });
  try {
    const carte = await Promise.race([clavier.getLayoutMap(), delai]);
    return carte === null ? null : dispositionDepuis((code) => carte.get(code));
  } catch {
    return null;
  }
}
