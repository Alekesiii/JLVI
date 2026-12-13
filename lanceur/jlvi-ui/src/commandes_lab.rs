//! Commandes des testeurs du PortWatch Lab : préréglage du protocole d'un profil (page Profils), rapport du Lab d'une
//! partie (page Bilans) et vérification avant de tester (page Profils). Tout passe par `jlvi_core` : `protocole_lab`,
//! `rapport_lab` et `preparation_lab`. Rien n'est envoyé nulle part : le rapport est rendu en texte, la page le copie.

use std::path::Path;

use jlvi_core::edition::Edition;
use jlvi_core::journal;
use jlvi_core::machine::recherche;
use jlvi_core::preparation_lab::{self, Point};
use jlvi_core::protocole_lab::{self, ModeRt, UpscalerLab};
use jlvi_core::rapport_lab::{self, Contexte as ContexteRapport, Rapport};
use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::version_affichee;
use serde::Serialize;

use crate::commandes_jouer::{Contexte, EtatJouer};

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_LAB: &[&str] = &["appliquer_protocole_lab", "rapport_lab", "preparation_lab"];

/// Le rapport du Lab d'une partie, prêt à copier.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RapportVue {
    pub journal: String,
    /// Le bloc de texte, en anglais.
    pub texte: String,
    pub rapport: Rapport,
}

/// La vérification avant de tester.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreparationVue {
    pub profil: Option<String>,
    pub points: Vec<Point>,
}

/// Applique le préréglage du protocole du Lab au profil (`rt` : `on` ou `off` ; `upscaler` : `dlss`, `fsr`, `xess`,
/// sinon celui du profil s'il est permis, sinon DLSS) et rend le message à afficher.
#[tauri::command(rename_all = "snake_case")]
pub async fn appliquer_protocole_lab(
    etat: tauri::State<'_, EtatJouer>,
    profil: String,
    rt: String,
    upscaler: Option<String>,
) -> Result<String, String> {
    let contexte = etat.contexte.clone();
    en_tache_de_fond(move || appliquer(&contexte, &profil, &rt, upscaler.as_deref())).await
}

/// Le rapport du Lab d'un journal de partie du dossier des journaux (un nom de journal, comme `detail_bilan`).
#[tauri::command]
pub async fn rapport_lab(etat: tauri::State<'_, EtatJouer>, journal: String) -> Result<RapportVue, String> {
    let contexte = etat.contexte.clone();
    en_tache_de_fond(move || rapport(&contexte, &journal)).await
}

/// La vérification avant de tester, pour le profil donné (sinon le profil par défaut, s'il y en a un).
#[tauri::command]
pub async fn preparation_lab(
    etat: tauri::State<'_, EtatJouer>,
    profil: Option<String>,
) -> Result<PreparationVue, String> {
    let contexte = etat.contexte.clone();
    en_tache_de_fond(move || Ok(preparation(&contexte, profil.as_deref()))).await
}

async fn en_tache_de_fond<T: Send + 'static>(
    travail: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

/// Applique le préréglage ; le message dit ce qui a été écrit, ou que rien ne l'a été.
pub fn appliquer(contexte: &Contexte, profil: &str, rt: &str, upscaler: Option<&str>) -> Result<String, String> {
    let rt = ModeRt::depuis(rt).ok_or_else(|| texte_avec("cli.lab.rt_inconnu", &[("valeur", rt)]))?;
    let upscaler = match upscaler.filter(|valeur| !valeur.is_empty()) {
        Some(valeur) => Some(
            UpscalerLab::depuis(valeur).ok_or_else(|| texte_avec("cli.lab.upscaler_inconnu", &[("valeur", valeur)]))?,
        ),
        None => None,
    };
    let fichier = contexte
        .config
        .as_deref()
        .ok_or_else(|| texte("profils.config_introuvable"))?;
    let mut edition = Edition::ouvrir(fichier).map_err(|echec| echec.message)?;
    let compte = protocole_lab::appliquer(&mut edition, profil, rt, upscaler).map_err(|echec| echec.message)?;
    let cle = if compte.inchange() {
        "protocole_lab.inchange"
    } else {
        "protocole_lab.applique"
    };
    let mut message = texte_avec(cle, &[("valeur", &rt.libelle()), ("profil", profil)]);
    for avertissement in compte.avertissements {
        message.push('\n');
        message.push_str(&avertissement);
    }
    Ok(message)
}

/// Le rapport d'un journal du dossier des journaux ; le profil du nom du journal donne la version de la couche.
pub fn rapport(contexte: &Contexte, nom: &str) -> Result<RapportVue, String> {
    let refus = || texte_avec("bilans.journal_refuse", &[("journal", nom)]);
    if !journal::nom_de_journal_permis(nom) {
        return Err(refus());
    }
    let config = contexte.charger_config()?;
    let chemin = config.racine.join(jlvi_cli::DOSSIER_JOURNAUX).join(nom);
    match std::fs::symlink_metadata(&chemin) {
        Ok(infos) if infos.file_type().is_file() => {}
        _ => return Err(refus()),
    }
    let profil = journal::lire_nom_journal_partie(nom).and_then(|lu| {
        let dossier = config.dossier_profils();
        jlvi_core::profils::lire_dossier(&dossier, Some(&config.racine))
            .ok()?
            .profils
            .into_iter()
            .find(|profil| profil.prefixe().eq_ignore_ascii_case(&lu.profil))
    });
    let contexte_rapport = ContexteRapport {
        version_couche: profil
            .as_ref()
            .and_then(|profil| recherche::version_du_paquet(Path::new(&profil.paquet.dossier))),
        version_lanceur: version_affichee(),
        pc: rapport_lab::pc_en_une_ligne(),
        protocole: None,
        vraies_ips: None,
        journal: nom.to_owned(),
    };
    let rapport = rapport_lab::rapport_du_journal(&chemin, &contexte_rapport).map_err(|erreur| erreur.texte(nom))?;
    Ok(RapportVue {
        journal: nom.to_owned(),
        texte: rapport.texte.clone(),
        rapport,
    })
}

/// La vérification avant de tester : ce PC, et le paquet et le cache du profil s'il se trouve.
pub fn preparation(contexte: &Contexte, nom: Option<&str>) -> PreparationVue {
    let config = contexte.charger_config().ok();
    let profil = config.as_ref().and_then(|config| {
        let nom = nom.or(config.profil_par_defaut.as_deref())?;
        jlvi_core::profils::lire_dossier(&config.dossier_profils(), Some(&config.racine))
            .ok()?
            .profils
            .into_iter()
            .find(|profil| profil.nom.eq_ignore_ascii_case(nom))
    });
    let constats = preparation_lab::relever(profil.as_ref(), config.as_ref());
    PreparationVue {
        profil: profil.map(|profil| profil.nom),
        points: preparation_lab::juger(&constats),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sans jlvi.json connu : rien ne se lit ni ne s'écrit.
    fn sans_reglages() -> Contexte {
        Contexte {
            config: None,
            relever: jlvi_core::gardes::relever,
            verrou_partie: "jlvi-test-lab".to_owned(),
        }
    }

    #[test]
    fn noms_de_journal_refuses() {
        let contexte = sans_reglages();
        for nom in [r"..\jlvi.json", "a/b.log", ""] {
            assert!(rapport(&contexte, nom).is_err(), "{nom}");
        }
    }

    #[test]
    fn valeurs_refusees_avant_toute_lecture() {
        let contexte = sans_reglages();
        assert!(
            appliquer(&contexte, "G7", "peut-etre", None)
                .unwrap_err()
                .contains("peut-etre")
        );
        assert!(
            appliquer(&contexte, "G7", "on", Some("dittosr"))
                .unwrap_err()
                .contains("dittosr")
        );
        // Sans jlvi.json connu : refus, rien n'est écrit.
        assert_eq!(
            appliquer(&contexte, "G7", "on", None).unwrap_err(),
            texte("profils.config_introuvable")
        );
    }

    #[test]
    fn preparation_sans_reglages() {
        let vue = preparation(&sans_reglages(), None);
        assert_eq!(vue.profil, None);
        assert_eq!(vue.points.len(), 5);
    }
}
