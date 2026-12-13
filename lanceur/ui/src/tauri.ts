// Accès aux commandes Rust de jlvi-lanceur.exe. L'API vient de window.__TAURI__ (withGlobalTauri), sans paquet npm.
// La page n'a droit qu'aux commandes que capabilities/principale.json accorde, et sa seule sortie est l'IPC de Tauri
// (CSP de tauri.conf.json) : aucun accès réseau.

/** Partie de l'API globale de Tauri utilisée par les pages. */
interface ApiTauri {
  core: {
    invoke<T>(commande: string, parametres?: Record<string, unknown>): Promise<T>;
  };
}

declare global {
  interface Window {
    readonly __TAURI__?: ApiTauri;
  }
}

/** Message quand la page est ouverte hors de JLVI : les textes de fr.json sont alors inaccessibles. */
export const HORS_JLVI = "Page ouverte hors de JLVI : les commandes du lanceur sont indisponibles.";

/** Vrai si la page tourne dans la fenêtre de JLVI (et non ouverte seule dans un navigateur). */
export function dansJlvi(): boolean {
  return window.__TAURI__ !== undefined;
}

/** Appelle une commande Rust. Une erreur rendue par Rust est un texte français : la promesse est rejetée avec lui. */
export async function appeler<T>(commande: string, parametres?: Record<string, unknown>): Promise<T> {
  const api = window.__TAURI__;
  if (api === undefined) {
    throw new Error(HORS_JLVI);
  }
  return api.core.invoke<T>(commande, parametres);
}

/** Texte d'une erreur rejetée par appeler(). */
export function texteErreur(erreur: unknown): string {
  if (typeof erreur === "string") {
    return erreur;
  }
  if (erreur instanceof Error) {
    return erreur.message;
  }
  return String(erreur);
}
