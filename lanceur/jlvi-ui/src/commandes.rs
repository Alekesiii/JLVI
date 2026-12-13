//! Commandes Rust appelables par la page (tâche T30).
//!
//! Ce sont les seules portes de la page vers le système : chacune a sa permission `allow-…` (générée par
//! `build.rs`) et doit être accordée dans `capabilities\principale.json`. Elles appellent `jlvi_core`, rien d'autre.

use jlvi_core::portable::{self, Emplacement};
use jlvi_core::textes::{self, texte, texte_avec};
use jlvi_core::{VERSION, version_affichee};
use serde::Serialize;

/// Mode portable de la fenêtre (`jlvi-portable.txt` à côté de `jlvi-lanceur.exe`), dit dans la barre d'état et la
/// page À propos.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct VuePortable {
    /// Libellé court de la barre d'état (`app.mode_portable`).
    pub libelle: String,
    /// Le marqueur et le dossier des données (`app.detail_portable`), en infobulle et sur la page À propos.
    pub detail: String,
}

/// [`VuePortable`] d'un emplacement ; `None` hors du mode portable.
pub fn vue_portable(emplacement: &Emplacement) -> Option<VuePortable> {
    let marqueur = emplacement.marqueur()?;
    Some(VuePortable {
        libelle: texte("app.mode_portable"),
        detail: texte_avec(
            "app.detail_portable",
            &[
                ("fichier", &marqueur.display().to_string()),
                ("dossier", &emplacement.racine().display().to_string()),
            ],
        ),
    })
}

/// Nom et version du lanceur, affichés par la page.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Identite {
    /// Nom du produit (`app.nom`).
    pub nom: String,
    /// Version brute, par exemple `0.1.0`.
    pub version: String,
    /// Libellé affiché (`a_propos.version`), par exemple « Version 0.1.0 », ou « Version 0.1.0 (ef2b323-2026-12-11) »
    /// pour une version publiée (`jlvi_core::IDENTIFIANT_VERSION`).
    pub libelle_version: String,
    /// Code de la langue des textes (`fr` ou `en`), pour l'attribut `lang` de la page.
    pub langue: &'static str,
    /// Mode portable : libellé et détail pour la barre d'état ; `None` avec la racine habituelle.
    pub portable: Option<VuePortable>,
}

/// Rend le nom et la version de JLVI.
#[tauri::command]
pub fn identite_jlvi() -> Identite {
    if cfg!(debug_assertions) {
        eprintln!("jlvi-lanceur : la page a appelé identite_jlvi");
    }
    Identite {
        nom: texte("app.nom"),
        version: VERSION.to_owned(),
        libelle_version: texte_avec("a_propos.version", &[("version", &version_affichee())]),
        langue: textes::langue().code(),
        portable: portable::emplacement().ok().as_ref().and_then(vue_portable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn identite_en_francais() {
        let identite = identite_jlvi();
        assert_eq!(identite.nom, "JLVI");
        assert_eq!(identite.version, VERSION);
        assert_eq!(identite.libelle_version, format!("Version {}", version_affichee()));
        assert!(identite.libelle_version.starts_with(&format!("Version {VERSION}")));
        assert_eq!(identite.langue, "fr");
        // L'exe des tests n'a pas de jlvi-portable.txt à côté de lui.
        assert_eq!(identite.portable, None);
    }

    #[test]
    fn mode_portable_dit_dans_les_deux_langues() {
        let habituel = Emplacement::Habituel {
            racine: PathBuf::from(r"C:\Utilisateur\AppData\Local\JLVI"),
        };
        assert_eq!(vue_portable(&habituel), None);
        let emplacement = Emplacement::Portable {
            racine: PathBuf::from(r"D:\Outils\JLVI\donnees"),
            marqueur: PathBuf::from(r"D:\Outils\JLVI\jlvi-portable.txt"),
        };
        let vue = vue_portable(&emplacement).expect("mode portable");
        assert_eq!(vue.libelle, "mode portable");
        assert!(vue.detail.starts_with("Mode portable"), "{}", vue.detail);
        assert!(vue.detail.contains(r"D:\Outils\JLVI\jlvi-portable.txt"), "{}", vue.detail);
        assert!(vue.detail.contains(r"D:\Outils\JLVI\donnees"), "{}", vue.detail);
        let anglais = textes::dans_la_langue(textes::Langue::Anglais, || vue_portable(&emplacement)).unwrap();
        assert_eq!(anglais.libelle, "portable mode");
        assert!(anglais.detail.contains(r"D:\Outils\JLVI\donnees"), "{}", anglais.detail);
    }

    #[test]
    fn identite_suit_la_langue() {
        let identite = textes::dans_la_langue(textes::Langue::Anglais, identite_jlvi);
        assert_eq!(identite.langue, "en");
        assert_eq!(identite.nom, "JLVI");
        assert!(identite.libelle_version.starts_with("Version "));
    }
}
