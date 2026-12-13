//! Commandes de la page Dépendances : l'installation guidée des dépendances de MiniXS-Launcher, refaite sans réseau
//! et sans écriture ([`jlvi_core::dependances`]).
//!
//! La page choisit un profil ; JLVI lit les composants attendus à côté de l'exe de son paquet (DLL et empreintes
//! SHA-256), dit ce qui manque et à quoi cela sert, et rend la commande du script du paquet
//! (`scripts\get-runtimes.ps1`) que l'utilisateur peut copier et lancer lui-même. JLVI ne lance jamais ce script
//! (règle S12 : aucun interpréteur lancé par le lanceur), ne télécharge rien (S4) et n'écrit rien dans le paquet (S7).
//!
//! Chaque commande a sa permission `allow-…`, générée par `build.rs` (liste `COMMANDES`) et accordée dans
//! `capabilities\principale.json` ; [`COMMANDES_DEPENDANCES`] les énumère pour les tests.

use std::collections::BTreeMap;

use jlvi_core::dependances::{self, Examen};
use jlvi_core::profils::{self, LectureProfils};
use jlvi_core::textes::{texte, texte_avec};
use serde::Serialize;

use crate::commandes_jouer::{Contexte, EtatJouer};
use crate::commandes_partie::trouver_profil;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_DEPENDANCES: &[&str] = &["textes_dependances", "dependances_profil"];

/// Clés de `fr.json` que la page Dépendances (`ui\src\pages\dependances.ts`) demande par [`textes_dependances`]. Le
/// test `cles_de_la_page_declarees` relit la page : chaque clé citée doit être ici, et chaque clé d'ici citée.
pub const CLES_DEPENDANCES: &[&str] = &[
    "onglet.dependances",
    "commun.patienter",
    "commun.relire",
    "commun.copier",
    "commun.copie_faite",
    "dependances.titre",
    "dependances.lecture_seule",
    "dependances.profil",
    "dependances.aucun_profil",
    "dependances.colonne_composant",
    "dependances.colonne_etat",
    "dependances.colonne_usage",
    "dependances.colonne_dossier",
    "dependances.exe",
    "dependances.fichiers",
    "dependances.fichier_absent",
    "dependances.fichier_conforme",
    "dependances.fichier_different",
    "dependances.fichier_illisible",
    "dependances.dossier_variable",
    "dependances.obtenir_titre",
    "dependances.script",
    "dependances.internet",
    "dependances.reenregistrer",
    "dependances.sans_script",
    "dependances.commande_necessaire",
    "dependances.commande_complete",
    "dependances.rien_a_obtenir",
    "dependances.tiers",
];

/// Ce que la page affiche.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VueDependances {
    /// Profils valides de la racine, pour le choix.
    pub profils: Vec<String>,
    /// Profil examiné ; `None` s'il n'y a aucun profil.
    pub profil: Option<String>,
    /// Examen de son paquet.
    pub examen: Option<Examen>,
    /// Version du moteur WebView2 de cette fenêtre, en phrase.
    pub webview: String,
}

/// Textes de la page : les clés de [`CLES_DEPENDANCES`], depuis `fr.json` embarqué.
#[tauri::command]
pub fn textes_dependances() -> BTreeMap<&'static str, String> {
    CLES_DEPENDANCES.iter().map(|&cle| (cle, texte(cle))).collect()
}

/// Dépendances du paquet de `profil` (sinon du profil par défaut, sinon du premier profil). Lecture seule.
#[tauri::command]
pub async fn dependances_profil(
    jouer: tauri::State<'_, EtatJouer>,
    profil: Option<String>,
) -> Result<VueDependances, String> {
    let contexte = jouer.contexte().clone();
    let webview = phrase_webview(tauri::webview_version().ok());
    tauri::async_runtime::spawn_blocking(move || dependances_de(&contexte, profil.as_deref(), webview))
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

/// Phrase de la version de WebView2.
pub fn phrase_webview(version: Option<String>) -> String {
    match version.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()) {
        Some(version) => texte_avec("dependances.webview", &[("version", &version)]),
        None => texte("dependances.webview_inconnu"),
    }
}

/// Le travail de [`dependances_profil`], hors de Tauri (tests).
pub fn dependances_de(contexte: &Contexte, demande: Option<&str>, webview: String) -> Result<VueDependances, String> {
    let config = contexte.charger_config()?;
    let dossier = config.dossier_profils();
    let lecture = if dossier.is_dir() {
        profils::lire_dossier(&dossier, Some(&config.racine)).map_err(|erreur| erreur.texte())?
    } else {
        LectureProfils::default()
    };
    let noms: Vec<String> = lecture.profils.iter().map(|profil| profil.nom.clone()).collect();
    let connu = |nom: &str| noms.iter().any(|n| n.eq_ignore_ascii_case(nom));
    // Le profil demandé est toujours examiné (un nom inconnu est refusé par trouver_profil) ; sans demande, le
    // profil par défaut s'il existe, sinon le premier.
    let choisi = match demande {
        Some(nom) => Some(nom.to_owned()),
        None => config
            .profil_par_defaut
            .clone()
            .filter(|nom| connu(nom))
            .or_else(|| noms.first().cloned()),
    };
    let Some(choisi) = choisi else {
        return Ok(VueDependances {
            profils: noms,
            profil: None,
            examen: None,
            webview,
        });
    };
    let (profil, config) = trouver_profil(contexte, &choisi)?;
    let examen = dependances::examiner(&profil, &config.racine);
    Ok(VueDependances {
        profils: noms,
        profil: Some(profil.nom),
        examen: Some(examen),
        webview,
    })
}

#[cfg(test)]
mod tests;
