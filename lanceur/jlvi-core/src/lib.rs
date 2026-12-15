//! Cœur du lanceur JLVI : toute la logique, sans interface, sans réseau et sans droits d'administrateur.
//!
//! Cahier des charges : `lanceur.md`, tenu hors du dépôt (règles de sécurité S1 à S12 au par. 3,
//! fonctions au par. 4, choix technique au par. 5, tâches au par. 6.2).
//!
//! Chaque module correspond à une tâche de la vague 1 et n'est écrit que par l'agent de cette tâche. Le module
//! [`textes`] (tâche T10) donne tous les textes visibles, en français, depuis `textes\fr.json`.
//!
//! Règles communes (par. 6.1) : rien n'est écrit dans le dossier du jeu, les tests travaillent seulement dans
//! des dossiers temporaires avec le faux paquet (`jlvi-faux-larp`), et tout texte visible vient de [`textes`].

pub mod textes;
// Mise en forme des nombres affichés, selon la langue des textes (jalon 213).
pub mod nombres;

pub mod bilan;
pub mod binaires;
pub mod chauffe;
pub mod chemins;
pub mod config;
pub mod d3d12;
pub mod dependances;
// Sous Linux, une partie des lectures du diagnostic (registre, DXGI, alimentation) ne sert pas.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod diagnostic;
pub mod dll;
pub mod edition;
pub mod empreintes;
pub mod environnement;
pub mod gardes;
pub mod journal;
pub mod lancement;
pub mod machine;
pub mod profils;
pub mod recommandation;
pub mod reglages;
// Aperçu de la taille de rendu d'un profil (repris de vodka 0.6.3, 12/12).
pub mod rendu;
// Mode sans échec : une copie prudente du profil, jamais écrite (idée de larpcity #1879, 12/12).
pub mod sans_echec;
pub mod sauvegardes;
// Examen des conteneurs de sauvegarde avant un import (repris de vodka 0.7.0, #886, 13/12).
pub mod examen_sauvegardes;
// Sources de sauvegardes d'autres lanceurs trouvées sur ce PC, en lecture seule (idée de vodka 0.7.0, `find_saves`).
pub mod sources_sauvegardes;
pub mod shaders;
// Vérification d'un téléchargement par SHA256SUMS.txt, sans réseau (idée de la proposition vodka #1347, 13/12).
pub mod sommes;
pub mod surveillance;
pub mod verrou;
pub mod versions;
// Serveur Discord du projet : invitation fixée à la compilation, ouverte dans le navigateur comme la page des versions.
pub mod communaute;

// Mode portable : jlvi-portable.txt à côté des exe met la racine par défaut et jlvi.json dans donnees, à côté d'eux.
pub mod portable;

// Testeurs du PortWatch Lab : préréglage du protocole et sa vérification, rapport à copier après une partie, et
// vérification avant la partie. Rien n'est envoyé nulle part.
pub mod preparation_lab;
pub mod protocole_lab;
pub mod rapport_lab;

// Compléments de la fenêtre (arrêt du jeu, cache des shaders, comparaison de profils, journal en direct, copie
// assainie, nouveaux profils, À propos) : un module par fonction, sans interface.
pub mod a_propos;
pub mod arret;
pub mod assainir;
pub mod cache_shaders;
pub mod comparaison;
pub mod historique;
pub mod nouveaux_profils;
pub mod suite_journal;

// Touches du clavier et de la souris (bindings.ini de la couche), par profil, sous la racine.
pub mod touches;

// Fonctions de la couche JLVI reprises de MiniXS v2.1.2 : relevé dans l'exe de ce qu'elle lit, et synchro du menu F10
// vers le profil.
pub mod fonctions_couche;
pub mod synchro_f10;

// Lanceur 0.4.0 : qualités selon le matériel, mods et script hooks, rapport de problème, vérifications du PC.
pub mod mods;
pub mod qualites;
pub mod rapport_probleme;
pub mod verifications_pc;

/// Version du lanceur, la même pour les trois paquets de l'espace de travail.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Identifiant d'une version publiée : étiquette git (sinon SHA court du commit) et date du commit, par exemple
/// `v0.2.0-2026-12-20` ou `ef2b323-2026-12-11`. `outils\construire-version.ps1` le pose à la compilation dans la
/// variable `JLVI_IDENTIFIANT_VERSION` ; il est absent (`None`) dans une construction de développement.
pub const IDENTIFIANT_VERSION: Option<&str> = option_env!("JLVI_IDENTIFIANT_VERSION");

/// Version affichée : [`VERSION`], suivie de [`IDENTIFIANT_VERSION`] entre parenthèses pour une version publiée.
pub fn version_affichee() -> String {
    version_avec_identifiant(VERSION, IDENTIFIANT_VERSION)
}

fn version_avec_identifiant(version: &str, identifiant: Option<&str>) -> String {
    match identifiant.map(str::trim).filter(|identifiant| !identifiant.is_empty()) {
        Some(identifiant) => format!("{version} ({identifiant})"),
        None => version.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_affichee_avec_ou_sans_identifiant() {
        assert_eq!(version_avec_identifiant("0.3.0", None), "0.3.0");
        assert_eq!(version_avec_identifiant("0.3.0", Some("  ")), "0.3.0");
        assert_eq!(
            version_avec_identifiant("0.3.0", Some("ef2b323-2026-12-11")),
            "0.3.0 (ef2b323-2026-12-11)"
        );
        assert!(version_affichee().starts_with(VERSION));
    }

    #[test]
    fn la_version_est_au_format_semver() {
        let morceaux: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(morceaux.len(), 3, "version inattendue : {VERSION}");
        for morceau in morceaux {
            assert!(morceau.parse::<u32>().is_ok(), "version inattendue : {VERSION}");
        }
    }
}
