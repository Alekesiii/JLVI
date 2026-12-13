//! Commandes de la page des versions (page À propos) : la mise à jour en un clic des autres lanceurs remplacée par un
//! bouton qui OUVRE la page des versions du dépôt public dans le navigateur de l'utilisateur
//! ([`jlvi_core::versions`]). JLVI ne fait aucune requête : il demande seulement à Windows d'ouvrir l'adresse, fixée
//! à la compilation et contrôlée, avec le navigateur par défaut. La page ne donne aucune adresse.
//!
//! « Vérifier un téléchargement » ([`verifier_telechargement`], idée de la proposition vodka #1347) : au lieu de
//! vérifier une mise à jour qu'il aurait téléchargée, JLVI relit, à la demande, ce que l'utilisateur a téléchargé
//! lui-même ([`jlvi_core::sommes`]) : chaque fichier nommé par `SHA256SUMS.txt`, ou un seul fichier comparé à une
//! empreinte collée. Lecture seule, hors du fil de la fenêtre ; la page n'envoie qu'un chemin complet et une empreinte.
//!
//! Chaque commande a sa permission `allow-…`, générée par `build.rs` (liste `COMMANDES`) et accordée dans
//! `capabilities\principale.json` ; [`COMMANDES_VERSIONS`] les énumère pour les tests.

use std::path::Path;

use jlvi_core::sommes::{self, Etat, Verdict};
use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::versions;
use serde::Serialize;

use crate::navigateur;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_VERSIONS: &[&str] = &[
    "page_des_versions",
    "ouvrir_page_des_versions",
    "verifier_telechargement",
];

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
    navigateur::ouvrir(&adresse)?;
    Ok(texte_avec("versions.ouverte", &[("adresse", &adresse)]))
}

/// Une ligne du résultat d'une vérification, avec son ton (`ok`, `refus`, `avert` ou `neutre`, comme `Ton` de
/// `ui\src\dom.ts`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LigneVerification {
    pub texte: String,
    pub ton: &'static str,
}

/// Résultat de « Vérifier un téléchargement » : un titre, une ligne par fichier, puis le verdict et son ton.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VueVerification {
    pub titre: String,
    pub lignes: Vec<LigneVerification>,
    pub verdict: String,
    pub ton: &'static str,
}

/// Vérifie un téléchargement, en lecture seule et hors du fil de la fenêtre (un zip de plusieurs centaines de Mo se
/// relit en entier) : la liste `chemin` (`SHA256SUMS.txt`), ou, avec `empreinte`, le seul fichier `chemin`.
#[tauri::command]
pub async fn verifier_telechargement(chemin: String, empreinte: Option<String>) -> Result<VueVerification, String> {
    tauri::async_runtime::spawn_blocking(move || verification(&chemin, empreinte.as_deref()))
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

/// Ce que fait [`verifier_telechargement`], sans Tauri (tests). Le chemin doit être complet : un chemin relatif
/// dépendrait du dossier courant de la fenêtre. Des guillemets autour (« Copier en tant que chemin » de
/// l'Explorateur) sont retirés.
pub fn verification(chemin: &str, empreinte: Option<&str>) -> Result<VueVerification, String> {
    let chemin = chemin.trim().trim_matches('"');
    let fichier = Path::new(chemin);
    if chemin.is_empty() || !fichier.is_absolute() {
        return Err(texte("sommes.erreur.chemin_relatif"));
    }
    let verification = match empreinte.map(str::trim).filter(|empreinte| !empreinte.is_empty()) {
        Some(empreinte) => sommes::verifier_un_fichier(fichier, empreinte),
        None => sommes::verifier_liste(fichier),
    }
    .map_err(|erreur| erreur.message())?;
    let mut lignes: Vec<LigneVerification> = verification
        .resultats
        .iter()
        .map(|resultat| LigneVerification {
            texte: resultat.texte(),
            ton: match resultat.etat {
                Etat::Conforme => "ok",
                Etat::Differente { .. } => "refus",
                Etat::Absent => "neutre",
                Etat::Refuse | Etat::Illisible { .. } => "avert",
            },
        })
        .collect();
    if verification.illisibles > 0 {
        lignes.push(LigneVerification {
            texte: texte_avec(
                "sommes.lignes_illisibles",
                &[("nombre", &verification.illisibles.to_string())],
            ),
            ton: "neutre",
        });
    }
    Ok(VueVerification {
        titre: texte_avec("sommes.titre_resultat", &[("fichier", chemin)]),
        lignes,
        verdict: verification.texte_du_verdict(),
        ton: match verification.verdict() {
            Verdict::Conforme => "ok",
            Verdict::Differente => "refus",
            Verdict::Incomplete | Verdict::RienAVerifier => "avert",
        },
    })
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
            "sommes.erreur.chemin_relatif",
            "sommes.titre_resultat",
            "sommes.lignes_illisibles",
        ] {
            assert!(existe(cle), "{cle}");
        }
    }

    /// « Vérifier un téléchargement » : chemin complet exigé, une liste avec un fichier conforme, un différent et un
    /// absent, puis un seul fichier et son empreinte collée.
    #[test]
    fn verification_d_un_telechargement() {
        for relatif in ["", "SHA256SUMS.txt", r"Telechargements\SHA256SUMS.txt", "\"\""] {
            assert_eq!(
                verification(relatif, None),
                Err(texte("sommes.erreur.chemin_relatif")),
                "{relatif}"
            );
        }
        let dossier = std::env::temp_dir().join(format!("jlvi-ui-sommes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        std::fs::write(dossier.join("bon.zip"), b"abc").unwrap();
        std::fs::write(dossier.join("mauvais.zip"), b"abd").unwrap();
        let liste = dossier.join("SHA256SUMS.txt");
        std::fs::write(
            &liste,
            format!("{abc}  bon.zip\n{abc}  mauvais.zip\n{abc}  absent.zip\nnote\n"),
        )
        .unwrap();
        // Guillemets de « Copier en tant que chemin ».
        let vue = verification(&format!("\"{}\"", liste.display()), Some("  ")).unwrap();
        let tons: Vec<&str> = vue.lignes.iter().map(|ligne| ligne.ton).collect();
        assert_eq!(tons, ["ok", "refus", "neutre", "neutre"]);
        assert_eq!(vue.ton, "refus");
        assert_eq!(vue.verdict, texte("sommes.verdict.different"));
        assert!(vue.titre.contains("SHA256SUMS.txt"), "{}", vue.titre);

        let seul = dossier.join("bon.zip").display().to_string();
        let identique = verification(&seul, Some(abc)).unwrap();
        assert_eq!(identique.ton, "ok");
        assert_eq!(identique.verdict, texte("a_propos.empreintes_identiques"));
        assert_eq!(
            verification(&seul, Some("pas une empreinte")),
            Err(texte("a_propos.empreinte_mal_formee"))
        );
        let _ = std::fs::remove_dir_all(&dossier);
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
}
