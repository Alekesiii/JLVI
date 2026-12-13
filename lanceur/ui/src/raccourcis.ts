// Raccourcis clavier des onglets, repris de MiniXS-Launcher : Ctrl+1 à Ctrl+9 ouvrent le premier au neuvième onglet de
// la barre latérale, dans l'ordre affiché (groupe du haut puis groupe du bas), et Ctrl+0 le dixième (Touches). Les touches sont lues par leur place (Digit1, Numpad1…), pas par leur
// caractère : ils marchent aussi en AZERTY, où Ctrl+1 donne « & ». Aucune autre touche n'est prise.

/** Rang d'onglet (0 à 9) d'une touche de chiffre : 1 à 9 pour les neuf premiers, 0 pour le dixième ; sinon null. */
export function rangDeTouche(code: string): number | null {
  const trouve = /^(?:Digit|Numpad)([0-9])$/.exec(code);
  if (trouve === null) {
    return null;
  }
  const chiffre = Number(trouve[1]);
  return chiffre === 0 ? 9 : chiffre - 1;
}

/** Installe les raccourcis, une fois, après le dessin des onglets. */
export function installerRaccourcisOnglets(): void {
  document.addEventListener("keydown", (evenement: KeyboardEvent) => {
    if (!evenement.ctrlKey || evenement.altKey || evenement.shiftKey || evenement.metaKey) {
      return;
    }
    const rang = rangDeTouche(evenement.code);
    if (rang === null) {
      return;
    }
    const onglet = document.querySelectorAll<HTMLButtonElement>("#onglets .onglet").item(rang);
    if (onglet === null) {
      return;
    }
    evenement.preventDefault();
    onglet.click();
    onglet.focus();
  });
}
