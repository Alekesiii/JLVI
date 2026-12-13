//! Commandes de la page des versions (page À propos) : la mise à jour en un clic des autres lanceurs remplacée par un
//! bouton qui OUVRE la page des versions du dépôt public dans le navigateur de l'utilisateur
//! ([`jlvi_core::versions`]). JLVI ne fait aucune requête : il demande seulement à Windows d'ouvrir l'adresse, fixée
//! à la compilation et contrôlée, avec le navigateur par défaut. La page ne donne aucune adresse.
//!
//! Chaque commande a sa permission `allow-…`, générée par `build.rs` (liste `COMMANDES`) et accordée dans
//! `capabilities\principale.json` ; [`COMMANDES_VERSIONS`] les énumère pour les tests.

use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::versions;
use serde::Serialize;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_VERSIONS: &[&str] = &["page_des_versions", "ouvrir_page_des_versions"];

/// Ce que la page À propos affiche des versions publiées, textes compris.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VueVersions {
    pub titre: String,
    /// Ce que fait le bouton, ou pourquoi il n'y en a pas.
    pub texte: String,
    /// Conseil pour vérifier un fichier téléchargé (`SHA256SUMS.txt`).
    pub verification: String,
    /// Libellé du bouton ; `None` : pas de bouton (construction sans dépôt public).
    pub bouton: Option<String>,
    /// Adresse ouverte par le bouton, affichée telle quelle.
    pub adresse: Option<String>,
}

/// Vue de la page des versions de cette construction.
#[tauri::command]
pub fn page_des_versions() -> VueVersions {
    vue(versions::page_des_versions())
}

/// Vue pour cette adresse (tests).
pub fn vue(adresse: Option<String>) -> VueVersions {
    VueVersions {
        titre: texte("versions.titre"),
        texte: match &adresse {
            Some(_) => texte("versions.texte"),
            None => texte("versions.sans_depot"),
        },
        verification: texte("versions.verification"),
        bouton: adresse.as_ref().map(|_| texte("a_propos.page_versions")),
        adresse,
    }
}

/// Ouvre la page des versions dans le navigateur par défaut. Rend le message affiché ensuite.
#[tauri::command]
pub fn ouvrir_page_des_versions() -> Result<String, String> {
    let adresse = versions::page_des_versions().ok_or_else(|| texte("versions.sans_depot"))?;
    ouvrir_dans_le_navigateur(&adresse)?;
    Ok(texte_avec("versions.ouverte", &[("adresse", &adresse)]))
}

/// Demande à Windows d'ouvrir `adresse` (une adresse `https://github.com/…` déjà contrôlée) avec le navigateur par
/// défaut : verbe « open » seulement, sans élévation, sans paramètres ni dossier.
#[cfg(windows)]
fn ouvrir_dans_le_navigateur(adresse: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if versions::page_des_versions_de(adresse.strip_suffix("/releases")).as_deref() != Some(adresse) {
        return Err(texte("versions.sans_depot"));
    }
    let large = |texte: &str| -> Vec<u16> { texte.encode_utf16().chain(Some(0)).collect() };
    let verbe = large("open");
    let cible = large(adresse);
    // SAFETY: deux textes UTF-16 terminés par un zéro, vivants pendant l'appel ; aucun paramètre ni dossier.
    let resultat = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verbe.as_ptr(),
            cible.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW rend une valeur plus grande que 32 en cas de réussite.
    if resultat as usize > 32 {
        Ok(())
    } else {
        Err(texte_avec(
            "versions.echec",
            &[("detail", &(resultat as usize).to_string())],
        ))
    }
}

#[cfg(not(windows))]
fn ouvrir_dans_le_navigateur(_adresse: &str) -> Result<(), String> {
    Err(texte("versions.sans_depot"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jlvi_core::textes::existe;

    #[test]
    fn textes_presents() {
        for cle in [
            "versions.titre",
            "versions.texte",
            "versions.sans_depot",
            "versions.verification",
            "a_propos.page_versions",
            "versions.ouverte",
            "versions.echec",
        ] {
            assert!(existe(cle), "{cle}");
        }
    }

    #[test]
    fn vue_avec_et_sans_depot() {
        let sans = vue(None);
        assert_eq!(sans.bouton, None);
        assert_eq!(sans.adresse, None);
        assert_eq!(sans.texte, texte("versions.sans_depot"));
        let avec = vue(Some("https://github.com/exemple/JLVI/releases".to_owned()));
        assert_eq!(avec.bouton, Some(texte("a_propos.page_versions")));
        assert_eq!(
            avec.adresse.as_deref(),
            Some("https://github.com/exemple/JLVI/releases")
        );
        assert!(avec.verification.contains("SHA256SUMS.txt"), "{}", avec.verification);
    }

    /// Une construction de test n'a pas de dépôt public : rien n'est ouvert.
    #[test]
    fn rien_n_est_ouvert_sans_depot_public() {
        if versions::DEPOT_PUBLIC.is_none() {
            assert_eq!(ouvrir_page_des_versions(), Err(texte("versions.sans_depot")));
            assert_eq!(page_des_versions().bouton, None);
        }
    }

    /// La garde de l'ouverture refuse toute autre adresse que celle des versions d'un dépôt valide.
    #[cfg(windows)]
    #[test]
    fn ouverture_refusee_hors_page_des_versions() {
        for adresse in [
            "https://github.com/exemple/JLVI",
            "file:///C:/Windows/System32/calc.exe",
            "https://example.org/exemple/JLVI/releases",
            r"C:\Windows\System32\calc.exe",
        ] {
            assert_eq!(
                ouvrir_dans_le_navigateur(adresse),
                Err(texte("versions.sans_depot")),
                "{adresse}"
            );
        }
    }
}
