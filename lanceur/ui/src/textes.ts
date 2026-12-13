// Textes visibles de la fenêtre. Ils viennent tous de jlvi-core/textes/fr.json, par une commande Rust propre à chaque
// groupe de pages (textes_jouer_profils pour Jouer et Profils, textes_interface pour Shaders, Bilans, Journal et
// Diagnostic) qui rend les clés dont ces pages ont besoin : aucune page n'écrit de texte visible en dur. La coquille
// charge chaque commande une fois au démarrage, dans ce seul magasin. Une clé absente s'affiche comme un texte
// manquant (modèle app.texte_manquant, sinon « [clé] »).

import { appeler } from "./tauri.js";

const textes = new Map<string, string>();

/** Charge les textes rendus par une commande Rust (objet « clé → texte »). */
export async function chargerTextes(commande: string): Promise<void> {
  const recus = await appeler<Record<string, string>>(commande);
  for (const [cle, valeur] of Object.entries(recus)) {
    textes.set(cle, valeur);
  }
}

/** Texte d'une clé. */
export function t(cle: string): string {
  const texte = textes.get(cle);
  if (texte !== undefined) {
    return texte;
  }
  const manquant = textes.get("app.texte_manquant");
  return manquant === undefined ? `[${cle}]` : remplacer(manquant, { cle });
}

/**
 * Texte d'une clé, chaque paramètre {nom} remplacé par sa valeur déjà mise en forme. Comme textes.rs, une valeur
 * insérée n'est jamais relue, et un paramètre sans valeur reste tel quel.
 */
export function tv(cle: string, parametres: Readonly<Record<string, string | number>>): string {
  return remplacer(t(cle), parametres);
}

/** Remplace les paramètres {nom} (nom en [a-z][a-z0-9_]*) en une passe : une valeur n'est jamais relue. */
function remplacer(modele: string, parametres: Readonly<Record<string, string | number>>): string {
  return modele.replace(/\{([a-z][a-z0-9_]*)\}/g, (tout: string, nom: string) => {
    const valeur = Object.hasOwn(parametres, nom) ? parametres[nom] : undefined;
    return valeur === undefined ? tout : String(valeur);
  });
}

/** Entier avec espace insécable des milliers (« 83 521 »). */
export function entierFr(nombre: number): string {
  const chiffres = Math.trunc(Math.abs(nombre)).toString();
  const groupes: string[] = [];
  for (let fin = chiffres.length; fin > 0; fin -= 3) {
    groupes.unshift(chiffres.slice(Math.max(0, fin - 3), fin));
  }
  return (nombre < 0 ? "-" : "") + groupes.join(" ");
}

/** Durée mise en forme : « 12 min 05 s », ou « 1 h 05 min » à partir d'une heure. */
export function duree(secondes: number): string {
  const total = Math.max(0, Math.floor(secondes));
  const deuxChiffres = (n: number): string => n.toString().padStart(2, "0");
  if (total >= 3600) {
    return tv("unite.heures_minutes", {
      heures: entierFr(Math.floor(total / 3600)),
      minutes: deuxChiffres(Math.floor((total % 3600) / 60)),
    });
  }
  return tv("unite.minutes_secondes", {
    minutes: Math.floor(total / 60).toString(),
    secondes: deuxChiffres(total % 60),
  });
}
