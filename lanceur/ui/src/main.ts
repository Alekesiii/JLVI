// Fenêtre du lanceur JLVI : coquille (barre du nom, onglets, page, pied) et enregistrement des pages, un bloc par page
// pour que des pages ajoutées en parallèle se fusionnent sans se toucher. L'ordre des onglets vient de Page.ordre, pas
// de l'ordre des blocs. Aucun accès réseau : la seule sortie des pages est l'IPC de Tauri vers nos commandes (CSP de
// tauri.conf.json, capacité capabilities/principale.json) ; la recherche des mises à jour est faite par Rust, vers le
// seul dépôt GitHub public du projet. L'API vient de window.__TAURI__ (withGlobalTauri), sans paquet npm.

import { demarrer, enregistrerPage } from "./coquille.js";

// ----- Page Jouer : profil, vérifications, Jouer, partie en cours, dernière partie --------------------------------
import { pageJouer } from "./pages/jouer.js";
enregistrerPage(pageJouer);
// ----- fin de la page Jouer --------------------------------------------------------------------------------------

// ----- Page Profils : profils valides et refusés, fiche, essai à blanc -------------------------------------------
import { pageProfils } from "./pages/profils.js";
enregistrerPage(pageProfils);
// ----- fin de la page Profils ------------------------------------------------------------------------------------

// ----- Pages de consultation (Shaders, Bilans, Journal, Diagnostic), en lecture seule -----------------------------
import { pageBilans } from "./pages/bilans.js";
import { pageDiagnostic } from "./pages/diagnostic.js";
import { pageJournal } from "./pages/journal.js";
import { pageShaders } from "./pages/shaders.js";
for (const page of [pageShaders, pageBilans, pageJournal, pageDiagnostic]) {
  enregistrerPage(page);
}
// ----- fin des pages de consultation -----------------------------------------------------------------------------

// ----- Page Paramètres : jlvi.json et profils, depuis le schéma du cœur, en bas de la barre latérale --------------
import { pageParametres } from "./pages/parametres.js";
enregistrerPage(pageParametres);
// ----- fin de la page Paramètres ---------------------------------------------------------------------------------
// ----- Page À propos (version, licence, crédits) ; elle charge aussi les textes des compléments des autres pages --
import { pageAPropos } from "./pages/a-propos.js";
enregistrerPage(pageAPropos);
// ----- fin de la page À propos -----------------------------------------------------------------------------------

// ----- Page Dépendances : composants du paquet (DLSS, FSR, Agility SDK…), lus sans réseau ni écriture ------------
import { pageDependances } from "./pages/dependances.js";
enregistrerPage(pageDependances);
// ----- fin de la page Dépendances --------------------------------------------------------------------------------

// ----- Page Machine : relevé de ce PC et configuration recommandée ; premier lancement sans jlvi.json ----------
import { pageMachine, premierLancement } from "./pages/machine.js";
enregistrerPage(pageMachine);
// ----- fin de la page Machine ------------------------------------------------------------------------------------

// ----- Page Touches : touches du clavier et de la souris de chaque profil, en bas de la barre latérale ----------
import { pageTouches } from "./pages/touches.js";
enregistrerPage(pageTouches);
// ----- fin de la page Touches ------------------------------------------------------------------------------------
// ----- Onglet Mods (lanceur 0.4.0) : mods et script hooks du profil, activés un par un ; ses textes servent aussi
// aux sections ajoutées aux pages Machine, Diagnostic, Jouer, Touches et Paramètres (pages/outils.ts) ------------
import { pageMods } from "./pages/mods.js";
enregistrerPage(pageMods);
// ----- fin de l'onglet Mods --------------------------------------------------------------------------------------
// ----- Raccourcis Ctrl+1 à Ctrl+9 et Ctrl+0 des onglets (repris de MiniXS-Launcher) ---------------------------------------
import { installerRaccourcisOnglets } from "./raccourcis.js";
installerRaccourcisOnglets();
// ----- fin des raccourcis ----------------------------------------------------------------------------------------

// ----- Mises à jour : recherche au démarrage si le réglage est allumé (sinon aucune requête), pastille ---------------
import { rechercherAuDemarrage } from "./pages/mises-a-jour.js";
// ----- fin des mises à jour --------------------------------------------------------------------------------------

// Sans jlvi.json, la fenêtre s'ouvre sur la page Machine (premier lancement) ; rien n'y est écrit sans un clic. Puis,
// une fois la fenêtre dessinée, la recherche des mises à jour du démarrage.
void premierLancement().finally(() => void demarrer().then(() => rechercherAuDemarrage()));

export {};
