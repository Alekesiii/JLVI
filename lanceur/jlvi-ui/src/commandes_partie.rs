//! Compléments des pages Jouer et Shaders : arrêter la partie en cours, son dernier bloc de 5 s, préparer les shaders
//! hors partie, et supprimer le cache des shaders d'un profil.
//!
//! | Commande | Permission | Ce qu'elle fait |
//! |---|---|---|
//! | [`arreter_jeu`] | `allow-arreter-jeu` | arrête le jeu lancé par **cette** fenêtre : demande de fermeture, puis arrêt forcé après [`DELAI_FERMETURE`], dit en clair ([`jlvi_core::arret`]) |
//! | [`dernier_bloc_partie`] | `allow-dernier-bloc-partie` | dernier bloc de 5 s de la partie en cours, lu dans la fin de son journal |
//! | [`preparer_shaders`] | `allow-preparer-shaders` | `preparer-shaders --profil X` de `jlvi-launcher.exe`, même déroulé et même texte ; rien n'est lancé ni écrit |
//! | [`examiner_cache_shaders`] | `allow-examiner-cache-shaders` | dossier, taille et fichiers du cache déclaré par un profil, pour la confirmation ([`jlvi_core::cache_shaders`]) |
//! | [`supprimer_cache_shaders`] | `allow-supprimer-cache-shaders` | supprime ce cache, seulement s'il est encore le dossier montré à la confirmation |
//!
//! Aucune commande ne prend de chemin ni de numéro de processus : l'arrêt passe par la poignée prise au lancement du
//! jeu par la partie de cette session ([`ProcessusJeu`], dans [`crate::commandes_jouer`]), la page ne donne au plus
//! qu'un nom de profil, et pour la suppression le chemin final qu'elle a montré, seulement comparé à celui que Rust
//! relit.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jlvi_cli::{DOSSIER_JOURNAUX, Systeme};
use jlvi_core::arret::{self, Issue};
use jlvi_core::bilan;
use jlvi_core::cache_shaders;
use jlvi_core::comparaison::decimales_fr;
use jlvi_core::config::Config;
use jlvi_core::journal::JournalLanceur;
use jlvi_core::profils::{self, Profil};
use jlvi_core::suite_journal::{self, Bornes};
use jlvi_core::textes::{texte, texte_avec};
use serde::Serialize;

use crate::commandes_jouer::{Contexte, EtatJouer, LigneVue};

#[cfg(windows)]
mod processus;
// Sous Linux : numéro et date de démarrage du chef du groupe, arrêt par signaux au groupe.
#[cfg(not(windows))]
#[path = "commandes_partie/processus_linux.rs"]
mod processus;

pub use processus::ProcessusJeu;

/// Commandes de ce module, dans l'ordre de `build.rs`.
#[cfg(test)]
pub const COMMANDES_PARTIE: &[&str] = &[
    "arreter_jeu",
    "dernier_bloc_partie",
    "preparer_shaders",
    "examiner_cache_shaders",
    "supprimer_cache_shaders",
];

/// Attente entre la demande de fermeture et l'arrêt forcé.
pub const DELAI_FERMETURE: Duration = Duration::from_secs(15);
/// Fin du journal relue pour le dernier bloc de 5 s.
const FIN_DE_JOURNAL: u64 = 256 * 1024;
/// Longueur maximale d'un nom de profil reçu de la page.
const LONGUEUR_NOM_MAX: usize = 256;

/// Poignée du processus du jeu de la partie en cours, partagée entre la partie et [`arreter_jeu`].
pub type ProcessusPartage = Arc<Mutex<Option<Result<Arc<ProcessusJeu>, String>>>>;

/// Un arrêt à la fois.
#[derive(Debug, Default)]
pub struct EtatArret {
    en_cours: Arc<AtomicBool>,
}

// ---------------------------------------------------------------------------------------------------------------
// Vues
// ---------------------------------------------------------------------------------------------------------------

/// Ce que l'arrêt a fait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArretVue {
    /// La demande de fermeture, puis la fin : « … Il était encore ouvert 15 s plus tard : JLVI l'a arrêté de force. »
    pub texte: String,
    pub forcee: bool,
    pub deja_termine: bool,
}

/// Dernier bloc de 5 s de la partie en cours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DernierBlocVue {
    /// `partie.dernier_bloc`, sans les objets s'ils manquent, ou `partie.dernier_bloc_attente`.
    pub texte: String,
    /// Images/s du bloc, une décimale (« 29,7 »).
    pub ips: Option<String>,
    pub objets: Option<String>,
}

/// Préparation des shaders hors partie, comme `jlvi-launcher.exe preparer-shaders`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreparationVue {
    pub profil: String,
    pub lignes: Vec<LigneVue>,
    /// Code de sortie de la commande : 0 rien à préparer, 3 préparation hors partie impossible.
    pub code: u8,
    pub rien_a_preparer: bool,
}

/// Le cache d'un profil, pour la confirmation de sa suppression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExamenCacheVue {
    pub profil: String,
    /// Chemin final du cache (ou chemin déclaré s'il n'existe pas) : à redonner tel quel à
    /// [`supprimer_cache_shaders`].
    pub dossier: String,
    pub a_supprimer: bool,
    pub taille_go: String,
    pub fichiers: String,
    /// `shaders.cache.detail`, ou pourquoi il n'y a rien à supprimer.
    pub detail: String,
    /// Texte de la confirmation (`confirmation.supprimer_cache.texte`), seulement s'il y a quelque chose à supprimer.
    pub confirmation: Option<String>,
}

/// Ce que la suppression a fait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SuppressionVue {
    pub texte: String,
    pub dossier: String,
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes Tauri
// ---------------------------------------------------------------------------------------------------------------

/// Arrête le jeu de la partie en cours de cette fenêtre (voir le module).
#[tauri::command]
pub async fn arreter_jeu(
    jouer: tauri::State<'_, EtatJouer>,
    arret: tauri::State<'_, EtatArret>,
) -> Result<ArretVue, String> {
    let prepare = preparer_arret(&jouer, &arret)?;
    en_tache_de_fond(move || prepare.executer(DELAI_FERMETURE)).await
}

/// Dernier bloc de 5 s de la partie en cours ; `None` sans partie en cours.
#[tauri::command]
pub async fn dernier_bloc_partie(jouer: tauri::State<'_, EtatJouer>) -> Result<Option<DernierBlocVue>, String> {
    let journal = journal_de_la_partie_en_cours(&jouer);
    en_tache_de_fond(move || dernier_bloc(journal.as_deref())).await
}

/// `preparer-shaders --profil <profil>` : rien n'est lancé ni écrit.
#[tauri::command]
pub async fn preparer_shaders(jouer: tauri::State<'_, EtatJouer>, profil: String) -> Result<PreparationVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || preparer(&contexte, &profil)).await
}

/// Examen du cache des shaders d'un profil : rien n'est supprimé.
#[tauri::command]
pub async fn examiner_cache_shaders(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
) -> Result<ExamenCacheVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || examiner_cache(&contexte, &profil)).await
}

/// Suppression confirmée du cache des shaders d'un profil ; `dossier` est le chemin final montré à la confirmation.
#[tauri::command]
pub async fn supprimer_cache_shaders(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
    dossier: String,
) -> Result<SuppressionVue, String> {
    refuser_pendant_une_partie(&jouer)?;
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || supprimer_cache(&contexte, &profil, &dossier)).await
}

/// Travail hors du fil de la fenêtre.
async fn en_tache_de_fond<T: Send + 'static>(
    travail: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

// ---------------------------------------------------------------------------------------------------------------
// Arrêt du jeu
// ---------------------------------------------------------------------------------------------------------------

/// Un arrêt accepté, prêt à être fait hors du fil de la fenêtre.
pub struct ArretPrepare {
    processus: Arc<ProcessusJeu>,
    profil: String,
    journaux: Option<PathBuf>,
    _garde: GardeArret,
}

/// Libère [`EtatArret`] à la fin de l'arrêt, même sur une erreur.
struct GardeArret(Arc<AtomicBool>);

impl Drop for GardeArret {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Refuse sans partie en cours de cette session, avant le lancement du jeu, sans poignée sur son processus, ou
/// pendant un autre arrêt.
pub fn preparer_arret(jouer: &EtatJouer, arret: &EtatArret) -> Result<ArretPrepare, String> {
    let partie = jouer
        .partie_courante()
        .filter(|partie| partie.en_cours)
        .ok_or_else(|| texte("partie.arret.refus_aucune"))?;
    if partie.pid.is_none() {
        return Err(texte("partie.arret.refus_pas_lance"));
    }
    let processus = match jouer.processus_du_jeu() {
        None => return Err(texte("partie.arret.refus_pas_lance")),
        Some(Err(detail)) => return Err(texte_avec("partie.arret.refus_poignee", &[("detail", &detail)])),
        Some(Ok(processus)) => processus,
    };
    if arret.en_cours.swap(true, Ordering::SeqCst) {
        return Err(texte_avec(
            "refus.operation_en_cours",
            &[("operation", &texte("operation.arret_jeu"))],
        ));
    }
    let garde = GardeArret(Arc::clone(&arret.en_cours));
    let journaux = jouer
        .contexte()
        .charger_config()
        .ok()
        .map(|config| config.racine.join(DOSSIER_JOURNAUX));
    Ok(ArretPrepare {
        processus,
        profil: partie.profil,
        journaux,
        _garde: garde,
    })
}

impl ArretPrepare {
    /// Demande de fermeture, attente de `delai` au plus, puis arrêt forcé s'il le faut ; noté dans `jlvi.log`.
    pub fn executer(self, delai: Duration) -> Result<ArretVue, String> {
        let issue = arret::arreter(&*self.processus, delai)
            .map_err(|erreur| texte_avec("partie.arret.echec", &[("detail", &erreur.to_string())]))?;
        let texte_issue = issue.texte();
        if let Some(journaux) = &self.journaux {
            let action = texte_avec(
                "journal.action.arret",
                &[("profil", &self.profil), ("raison", &texte_issue)],
            );
            // Le jeu est arrêté : une ligne de jlvi.log impossible à écrire ne change rien à l'issue.
            let _ = JournalLanceur::dans(journaux).ajouter(&action);
        }
        Ok(ArretVue {
            texte: texte_issue,
            forcee: issue.forcee(),
            deja_termine: issue == Issue::DejaTermine,
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Dernier bloc de 5 s
// ---------------------------------------------------------------------------------------------------------------

fn journal_de_la_partie_en_cours(jouer: &EtatJouer) -> Option<PathBuf> {
    jouer
        .partie_courante()
        .filter(|partie| partie.en_cours)
        .and_then(|partie| partie.journal)
        .map(PathBuf::from)
}

/// Dernier bloc de 5 s, lu dans les [`FIN_DE_JOURNAL`] derniers octets du journal (lecture seule, le jeu continue
/// d'écrire).
pub fn dernier_bloc(journal: Option<&Path>) -> Result<Option<DernierBlocVue>, String> {
    let Some(journal) = journal else {
        return Ok(None);
    };
    let bornes = Bornes {
        fenetre_initiale: FIN_DE_JOURNAL,
        lecture_max: FIN_DE_JOURNAL,
        lignes_max: 10_000,
        longueur_ligne_max: 4000,
    };
    let lignes = match suite_journal::lire_suite(journal, None, bornes) {
        Ok(suite) => suite.lignes,
        // Le journal n'est pas encore créé ou pas lisible : pas encore de bloc à dire.
        Err(_) => Vec::new(),
    };
    Ok(Some(match bilan::dernier_bloc(&lignes) {
        Some(bloc) => {
            let ips = decimales_fr(bloc.ips, 1);
            let objets = bloc
                .objets
                .map(|objets| bilan::entier_fr(i64::try_from(objets).unwrap_or(i64::MAX)));
            let texte = match &objets {
                Some(objets) => texte_avec("partie.dernier_bloc", &[("ips", &ips), ("objets", objets)]),
                None => texte_avec("partie.dernier_bloc_sans_objets", &[("ips", &ips)]),
            };
            DernierBlocVue {
                texte,
                ips: Some(ips),
                objets,
            }
        }
        None => DernierBlocVue {
            texte: texte("partie.dernier_bloc_attente"),
            ips: None,
            objets: None,
        },
    }))
}

// ---------------------------------------------------------------------------------------------------------------
// Shaders : préparation et cache
// ---------------------------------------------------------------------------------------------------------------

/// `preparer-shaders --profil <profil>` de `jlvi-launcher.exe`, avec les réglages et le relevé du contexte.
pub fn preparer(contexte: &Contexte, profil: &str) -> Result<PreparationVue, String> {
    let profil = nom_recu(profil)?;
    let relever = contexte.relever;
    // L'élévation réelle, comme pour jouer : jlvi_cli la relit avant tout.
    let systeme = Systeme {
        config_par_defaut: contexte.config.clone(),
        relever: &relever,
        verrou_partie: &contexte.verrou_partie,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let arguments = ["preparer-shaders".to_owned(), "--profil".to_owned(), profil.clone()];
    let mut sortie = Vec::new();
    let mut erreur = Vec::new();
    let code = jlvi_cli::executer(&arguments, &systeme, &mut sortie, &mut erreur);
    let lignes = |octets: &[u8], erreur: bool| -> Vec<LigneVue> {
        String::from_utf8_lossy(octets)
            .lines()
            .map(|ligne| LigneVue {
                texte: ligne.trim_end_matches('\r').to_owned(),
                erreur,
            })
            .collect()
    };
    let mut toutes = lignes(&sortie, false);
    toutes.extend(lignes(&erreur, true));
    Ok(PreparationVue {
        profil,
        lignes: toutes,
        code,
        rien_a_preparer: code == jlvi_cli::CODE_SUCCES,
    })
}

/// Examen du cache du profil (voir [`cache_shaders::examiner`]).
pub fn examiner_cache(contexte: &Contexte, profil: &str) -> Result<ExamenCacheVue, String> {
    let (profil, config) = trouver_profil(contexte, profil)?;
    let examen = cache_shaders::examiner(&profil, &config)?;
    let dossier = examen.dossier.as_ref().map_or_else(
        || examen.declare.display().to_string(),
        |dossier| dossier.texte().to_owned(),
    );
    let taille_go = taille_go(examen.octets);
    let fichiers = bilan::entier_fr(i64::try_from(examen.fichiers).unwrap_or(i64::MAX));
    let a_supprimer = examen.a_supprimer();
    let detail = if examen.dossier.is_none() {
        texte_avec(
            "shaders.cache.absent",
            &[("profil", &profil.nom), ("dossier", &dossier)],
        )
    } else if !a_supprimer {
        texte_avec("shaders.cache.vide", &[("profil", &profil.nom), ("dossier", &dossier)])
    } else {
        texte_avec(
            "shaders.cache.detail",
            &[
                ("dossier", &dossier),
                ("taille_go", &taille_go),
                ("fichiers", &fichiers),
            ],
        )
    };
    let confirmation = a_supprimer.then(|| {
        texte_avec(
            "confirmation.supprimer_cache.texte",
            &[
                ("profil", &profil.nom),
                ("taille_go", &taille_go),
                ("dossier", &dossier),
            ],
        )
    });
    Ok(ExamenCacheVue {
        profil: profil.nom,
        dossier,
        a_supprimer,
        taille_go,
        fichiers,
        detail,
        confirmation,
    })
}

/// Suppression du cache confirmé (voir [`cache_shaders::supprimer`]), notée dans `jlvi.log`.
pub fn supprimer_cache(contexte: &Contexte, profil: &str, dossier: &str) -> Result<SuppressionVue, String> {
    let (profil, config) = trouver_profil(contexte, profil)?;
    let fait = cache_shaders::supprimer(&profil, &config, dossier)?;
    let taille_go = taille_go(fait.octets);
    let action = texte_avec(
        "journal.action.suppression",
        &[("chemin", &fait.dossier), ("taille_go", &taille_go)],
    );
    // La suppression est faite : une ligne de jlvi.log impossible à écrire ne la défait pas.
    let _ = JournalLanceur::dans(config.racine.join(DOSSIER_JOURNAUX)).ajouter(&action);
    Ok(SuppressionVue {
        texte: texte_avec(
            "shaders.cache.supprime",
            &[
                ("profil", &profil.nom),
                ("taille_go", &taille_go),
                (
                    "fichiers",
                    &bilan::entier_fr(i64::try_from(fait.fichiers).unwrap_or(i64::MAX)),
                ),
                ("dossier", &fait.dossier),
            ],
        ),
        dossier: fait.dossier,
    })
}

/// Aucune suppression pendant une partie de cette session.
pub fn refuser_pendant_une_partie(jouer: &EtatJouer) -> Result<(), String> {
    if jouer.partie_courante().is_some_and(|partie| partie.en_cours) {
        return Err(texte_avec(
            "refus.operation_en_cours",
            &[("operation", &texte("operation.partie"))],
        ));
    }
    Ok(())
}

/// Le profil `nom` de la racine, et les réglages.
pub fn trouver_profil(contexte: &Contexte, nom: &str) -> Result<(Profil, Config), String> {
    let nom = nom_recu(nom)?;
    let config = contexte.charger_config()?;
    let dossier = config.dossier_profils();
    let lecture = if dossier.is_dir() {
        profils::lire_dossier(&dossier, Some(&config.racine)).map_err(|erreur| erreur.texte())?
    } else {
        profils::LectureProfils::default()
    };
    let noms: Vec<String> = lecture.profils.iter().map(|profil| profil.nom.clone()).collect();
    let profil = lecture
        .profils
        .into_iter()
        .find(|profil| profil.nom.eq_ignore_ascii_case(&nom))
        .ok_or_else(|| {
            let liste = if noms.is_empty() {
                texte("commun.aucun")
            } else {
                noms.join(", ")
            };
            texte_avec("cli.profil_inconnu", &[("profil", &nom), ("liste", &liste)])
        })?;
    Ok((profil, config))
}

/// Nom de profil reçu de la page : seulement comparé aux profils de la racine, jamais pris pour un chemin ni pour
/// une option de ligne de commande.
fn nom_recu(nom: &str) -> Result<String, String> {
    let nom = nom.trim();
    if nom.is_empty()
        || nom.starts_with('-')
        || nom.chars().count() > LONGUEUR_NOM_MAX
        || nom.chars().any(char::is_control)
    {
        let affiche: String = nom.chars().take(64).filter(|c| !c.is_control()).collect();
        return Err(texte_avec(
            "cli.profil_inconnu",
            &[("profil", &affiche), ("liste", &texte("commun.aucun"))],
        ));
    }
    Ok(nom.to_owned())
}

/// Taille en Go, une décimale.
fn taille_go(octets: u64) -> String {
    decimales_fr(octets as f64 / f64::from(1u32 << 30), 1)
}

#[cfg(test)]
mod tests;
