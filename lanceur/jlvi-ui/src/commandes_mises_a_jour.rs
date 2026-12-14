//! Commandes de la section « Mises à jour » de la page Paramètres et de la pastille « Mise à jour disponible »
//! ([`crate::mises_a_jour`] fait le travail ; ce module garde l'état de la session et met en forme pour la page).
//!
//! | Commande | Permission | Ce qu'elle fait |
//! |---|---|---|
//! | [`textes_mises_a_jour`] | `allow-textes-mises-a-jour` | textes de la section ([`CLES_MISES_A_JOUR`]) |
//! | [`etat_mises_a_jour`] | `allow-etat-mises-a-jour` | réglage, dernière recherche, téléchargement et installation de la session ; aucune requête |
//! | [`reglage_mises_a_jour`] | `allow-reglage-mises-a-jour` | allume ou coupe la recherche au démarrage (`<racine>\mises-a-jour\reglage.json`) |
//! | [`rechercher_mises_a_jour`] | `allow-rechercher-mises-a-jour` | une requête à l'API des versions ; au démarrage, seulement si le réglage est allumé, et une fois par session |
//! | [`telecharger_mise_a_jour`] | `allow-telecharger-mise-a-jour` | télécharge et vérifie la version trouvée, en tâche de fond |
//! | [`suivre_telechargement`] | `allow-suivre-telechargement` | où en est le téléchargement (barre de progression) |
//! | [`annuler_telechargement`] | `allow-annuler-telechargement` | arrête le téléchargement ; le fichier partiel est supprimé |
//! | [`installer_mise_a_jour`] | `allow-installer-mise-a-jour` | après confirmation, décompresse la version vérifiée dans un dossier neuf |
//! | [`mettre_a_jour_profil`] | `allow-mettre-a-jour-profil` | après confirmation, fait viser le nouveau paquet à un profil JLVI et l'enregistre |
//! | [`ouvrir_nouveau_lanceur`] | `allow-ouvrir-nouveau-lanceur` | après confirmation, ferme cette fenêtre et ouvre le lanceur installé, son empreinte vérifiée |
//!
//! La page ne donne jamais d'adresse ni de chemin : au plus un nom de profil, un booléen, et pour l'installation le
//! dossier qu'on lui a montré, seulement comparé à celui que JLVI recalcule.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jlvi_core::VERSION;
use jlvi_core::config::Config;
use jlvi_core::edition::{Changement, Edition};
use jlvi_core::nombres;
use jlvi_core::profils::{self, Famille, Profil};
use jlvi_core::textes::{texte, texte_avec};
use serde::Serialize;

use crate::commandes_gestion::enregistrer_paquet_de;
use crate::commandes_jouer::{Contexte, EtatJouer};
use crate::commandes_partie::refuser_pendant_une_partie;
use crate::mises_a_jour::{self, Installe, Recherche, Telecharge, Transport, Version, VersionPubliee};

/// Commandes de ce module, dans l'ordre de `build.rs`.
#[cfg(test)]
pub const COMMANDES_MISES_A_JOUR: &[&str] = &[
    "textes_mises_a_jour",
    "etat_mises_a_jour",
    "reglage_mises_a_jour",
    "rechercher_mises_a_jour",
    "telecharger_mise_a_jour",
    "suivre_telechargement",
    "annuler_telechargement",
    "installer_mise_a_jour",
    "mettre_a_jour_profil",
    "ouvrir_nouveau_lanceur",
];

/// Textes de `fr.json` demandés par `ui\src\pages\mises-a-jour.ts`. Un test relit ce fichier : chaque clé citée est
/// ici, et chaque clé d'ici est citée.
pub const CLES_MISES_A_JOUR: &[&str] = &[
    "maj.titre",
    "maj.introduction",
    "maj.reglage_auto",
    "maj.reglage_aide",
    "maj.bouton_rechercher",
    "maj.pastille",
    "maj.pastille_aide",
    "maj.notes_titre",
    "maj.notes_aide",
    "maj.limites",
    "maj.telechargement.titre",
    "maj.installation.confirmation_titre",
    "maj.installation.confirmation",
    "maj.installation.confirmer",
    "maj.profil.confirmation_titre",
    "maj.profil.confirmation",
    "maj.profil.confirmer",
    "maj.lanceur.confirmation_titre",
    "maj.lanceur.confirmation",
    "maj.lanceur.confirmer",
    "commun.annuler",
];

// ---------------------------------------------------------------------------------------------------------------
// État de la session
// ---------------------------------------------------------------------------------------------------------------

/// Où en est le téléchargement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EtapeTelechargement {
    Aucun,
    EnCours,
    Verifie,
    Echec,
}

#[derive(Debug, Clone)]
struct Progres {
    etape: EtapeTelechargement,
    fichier: String,
    fait: u64,
    total: u64,
    message: String,
    telecharge: Option<(Telecharge, Version)>,
}

impl Default for Progres {
    fn default() -> Self {
        Self {
            etape: EtapeTelechargement::Aucun,
            fichier: String::new(),
            fait: 0,
            total: 0,
            message: String::new(),
            telecharge: None,
        }
    }
}

/// État gardé par Tauri pour toute la session.
#[derive(Default)]
pub struct EtatMisesAJour {
    /// Dernière version trouvée par une recherche.
    publiee: Mutex<Option<VersionPubliee>>,
    /// Dernière recherche, telle que la page l'a reçue.
    recherche: Mutex<Option<VueRecherche>>,
    /// Vrai une fois la recherche du démarrage faite (une seule par session).
    demarrage_fait: AtomicBool,
    progres: Arc<Mutex<Progres>>,
    annuler: Arc<AtomicBool>,
    installe: Mutex<Option<Installe>>,
    /// Lanceur à ouvrir quand cette fenêtre se ferme ([`ouvrir_nouveau_lanceur`], lu par `main`).
    relance: Mutex<Option<PathBuf>>,
}

fn verrou<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl EtatMisesAJour {
    /// Lanceur à ouvrir à la fermeture, s'il a été demandé et confirmé.
    pub fn relance(&self) -> Option<PathBuf> {
        verrou(&self.relance).take()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Vues
// ---------------------------------------------------------------------------------------------------------------

/// Une ligne de détail, avec son ton (`ok`, `avert`, `info`, `neutre`, comme `Ton` de `ui\src\dom.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LigneVue {
    pub texte: String,
    pub ton: &'static str,
}

/// Résultat d'une recherche, textes compris.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VueRecherche {
    /// `coupee` (réglage coupé, aucune requête), `a_jour` ou `disponible`.
    pub etat: &'static str,
    pub message: String,
    pub version: Option<String>,
    pub titre: Option<String>,
    /// Notes de la version, en texte brut : la page les insère comme du texte.
    pub notes: Option<String>,
    pub page: Option<String>,
    pub date: Option<String>,
    /// Lanceur, puis couche de chaque profil JLVI.
    pub details: Vec<LigneVue>,
    /// Libellé du bouton de téléchargement (avec la taille), quand une mise à jour est disponible.
    pub bouton_telecharger: Option<String>,
    /// Dossier où iront les fichiers.
    pub dossier: Option<String>,
}

/// Où en est le téléchargement, textes compris.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VueTelechargement {
    pub etape: EtapeTelechargement,
    pub message: String,
    /// De 0 à 100.
    pub pourcent: u32,
    /// Quand le zip est vérifié : le dossier où il sera installé, à montrer dans la confirmation.
    pub destination: Option<String>,
    /// Libellé du bouton d'installation, quand le zip est vérifié.
    pub bouton_installer: Option<String>,
}

/// Un profil JLVI que l'installation propose de mettre à jour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfilVue {
    pub profil: String,
    pub texte: String,
    pub bouton: String,
}

/// Ce que l'installation a fait, et la suite proposée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VueInstallation {
    pub version: String,
    pub dossier: String,
    pub message: String,
    pub profils_titre: String,
    pub profils_aide: String,
    pub profils: Vec<ProfilVue>,
    /// Le nouveau lanceur, s'il y en a un dans l'installation.
    pub lanceur: Option<String>,
    pub lanceur_titre: String,
    pub lanceur_aide: String,
    pub bouton_lanceur: Option<String>,
}

/// Tout ce que la section affiche à son ouverture ; aucune requête n'est faite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VueEtat {
    /// Réglage « Rechercher des mises à jour au démarrage ».
    pub auto: bool,
    /// Ce que JLVI fait sur le réseau, dit honnêtement.
    pub reseau: String,
    pub dossier: String,
    pub recherche: Option<VueRecherche>,
    pub telechargement: VueTelechargement,
    pub installation: Option<VueInstallation>,
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes
// ---------------------------------------------------------------------------------------------------------------

/// Textes de la section ([`CLES_MISES_A_JOUR`]).
#[tauri::command]
pub fn textes_mises_a_jour() -> std::collections::BTreeMap<&'static str, String> {
    CLES_MISES_A_JOUR.iter().map(|&cle| (cle, texte(cle))).collect()
}

async fn en_tache_de_fond<T: Send + 'static>(
    travail: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

/// État de la section, sans requête.
#[tauri::command]
pub async fn etat_mises_a_jour(
    jouer: tauri::State<'_, EtatJouer>,
    etat: tauri::State<'_, EtatMisesAJour>,
) -> Result<VueEtat, String> {
    let contexte = jouer.contexte().clone();
    let recherche = verrou(&etat.recherche).clone();
    let progres = verrou(&etat.progres).clone();
    let installe = verrou(&etat.installe).clone();
    en_tache_de_fond(move || etat_de(&contexte, recherche, &progres, installe.as_ref())).await
}

/// Allume ou coupe la recherche au démarrage.
#[tauri::command]
pub async fn reglage_mises_a_jour(jouer: tauri::State<'_, EtatJouer>, auto: bool) -> Result<String, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || reglage_de(&contexte, auto)).await
}

/// Recherche la dernière version : une requête HTTPS à l'API des versions de GitHub. Au démarrage (`demarrage`),
/// seulement si le réglage est allumé, et une seule fois par session.
#[tauri::command]
pub async fn rechercher_mises_a_jour(
    jouer: tauri::State<'_, EtatJouer>,
    etat: tauri::State<'_, EtatMisesAJour>,
    demarrage: bool,
) -> Result<VueRecherche, String> {
    if demarrage && etat.demarrage_fait.swap(true, Ordering::SeqCst) {
        // Déjà faite dans cette session (page rechargée) : aucune nouvelle requête, la dernière recherche s'il y en a.
        return Ok(verrou(&etat.recherche).clone().unwrap_or_else(vue_coupee));
    }
    let contexte = jouer.contexte().clone();
    let (vue, publiee) =
        en_tache_de_fond(move || recherche_de(&contexte, &mut mises_a_jour::transport_reel(), demarrage)).await?;
    if let Some(publiee) = publiee {
        *verrou(&etat.publiee) = Some(publiee);
    }
    if vue.etat != "coupee" {
        *verrou(&etat.recherche) = Some(vue.clone());
    }
    Ok(vue)
}

/// Télécharge et vérifie la version trouvée par la dernière recherche, en tâche de fond.
#[tauri::command]
pub async fn telecharger_mise_a_jour(
    jouer: tauri::State<'_, EtatJouer>,
    etat: tauri::State<'_, EtatMisesAJour>,
) -> Result<VueTelechargement, String> {
    let publiee = verrou(&etat.publiee)
        .clone()
        .ok_or_else(|| texte("maj.erreur.aucune_recherche"))?;
    let racine = jouer.contexte().charger_config()?.racine;
    {
        let mut progres = verrou(&etat.progres);
        if progres.etape == EtapeTelechargement::EnCours {
            return Err(texte("maj.erreur.deja_en_cours"));
        }
        *progres = Progres {
            etape: EtapeTelechargement::EnCours,
            message: texte_avec("maj.telechargement.debut", &[("version", publiee.version.texte())]),
            ..Progres::default()
        };
    }
    etat.annuler.store(false, Ordering::SeqCst);
    let progres = Arc::clone(&etat.progres);
    let annuler = Arc::clone(&etat.annuler);
    tauri::async_runtime::spawn_blocking(move || {
        let suivi_progres = Arc::clone(&progres);
        let mut suivi = move |fichier: &str, fait: u64, total: u64| {
            let mut progres = verrou(&suivi_progres);
            progres.fichier = fichier.to_owned();
            progres.fait = fait;
            progres.total = total;
        };
        let resultat = mises_a_jour::telecharger(
            &mut mises_a_jour::transport_reel(),
            &publiee,
            &racine,
            &annuler,
            &mut suivi,
        );
        let mut progres = verrou(&progres);
        match resultat {
            Ok(telecharge) => {
                progres.etape = EtapeTelechargement::Verifie;
                progres.message = message_verifie(&telecharge);
                progres.telecharge = Some((telecharge, publiee.version.clone()));
            }
            Err(erreur) => {
                progres.etape = EtapeTelechargement::Echec;
                progres.message = erreur;
            }
        }
    });
    Ok(vue_telechargement(&verrou(&etat.progres), None))
}

/// Où en est le téléchargement ; une fois le zip vérifié, le dossier d'installation proposé.
#[tauri::command]
pub async fn suivre_telechargement(
    jouer: tauri::State<'_, EtatJouer>,
    etat: tauri::State<'_, EtatMisesAJour>,
) -> Result<VueTelechargement, String> {
    let progres = verrou(&etat.progres).clone();
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || Ok(vue_telechargement_avec_destination(&contexte, &progres))).await
}

/// Arrête le téléchargement en cours.
#[tauri::command]
pub fn annuler_telechargement(etat: tauri::State<'_, EtatMisesAJour>) {
    etat.annuler.store(true, Ordering::SeqCst);
}

/// Installe la version téléchargée et vérifiée, après confirmation, dans le dossier montré (`dossier`), qui doit être
/// encore celui que JLVI propose.
#[tauri::command]
pub async fn installer_mise_a_jour(
    jouer: tauri::State<'_, EtatJouer>,
    etat: tauri::State<'_, EtatMisesAJour>,
    dossier: String,
    confirme: bool,
) -> Result<VueInstallation, String> {
    if !confirme {
        return Err(texte("maj.erreur.non_confirme"));
    }
    refuser_pendant_une_partie(&jouer)?;
    let (telecharge, version) = verrou(&etat.progres)
        .telecharge
        .clone()
        .ok_or_else(|| texte("maj.erreur.non_telecharge"))?;
    let contexte = jouer.contexte().clone();
    let (vue, installe) = en_tache_de_fond(move || {
        installer_de(
            &contexte,
            &telecharge,
            &version,
            &dossier,
            std::env::current_exe().ok().as_deref(),
        )
    })
    .await?;
    *verrou(&etat.installe) = Some(installe);
    Ok(vue)
}

/// Fait viser le nouveau paquet au profil JLVI `profil` (chemin, empreinte de l'exe), puis enregistre le paquet.
#[tauri::command]
pub async fn mettre_a_jour_profil(
    jouer: tauri::State<'_, EtatJouer>,
    etat: tauri::State<'_, EtatMisesAJour>,
    profil: String,
    confirme: bool,
) -> Result<String, String> {
    if !confirme {
        return Err(texte("maj.erreur.non_confirme"));
    }
    refuser_pendant_une_partie(&jouer)?;
    let installe = verrou(&etat.installe)
        .clone()
        .ok_or_else(|| texte("maj.erreur.non_installe"))?;
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || mettre_a_jour_profil_de(&contexte, &profil, &installe.dossier, true)).await
}

/// Ferme cette fenêtre et ouvre le lanceur installé, après confirmation et la vérification de son empreinte. Refusé
/// pendant une partie : ce lanceur la surveille et en fera le bilan.
#[tauri::command]
pub fn ouvrir_nouveau_lanceur(
    app: tauri::AppHandle,
    jouer: tauri::State<'_, EtatJouer>,
    etat: tauri::State<'_, EtatMisesAJour>,
    confirme: bool,
) -> Result<String, String> {
    if !confirme {
        return Err(texte("maj.erreur.non_confirme"));
    }
    refuser_pendant_une_partie(&jouer)?;
    let installe = verrou(&etat.installe)
        .clone()
        .ok_or_else(|| texte("maj.erreur.non_installe"))?;
    let exe = mises_a_jour::verifier_nouveau_lanceur(&installe.dossier)?;
    *verrou(&etat.relance) = Some(exe);
    app.exit(0);
    Ok(texte("maj.lanceur.ouvert"))
}

// ---------------------------------------------------------------------------------------------------------------
// Travail, sans Tauri (tests)
// ---------------------------------------------------------------------------------------------------------------

/// Profils valides de la racine (aucun si le dossier manque).
fn profils_de(config: &Config) -> Vec<Profil> {
    let dossier = config.dossier_profils();
    if !dossier.is_dir() {
        return Vec::new();
    }
    profils::lire_dossier(&dossier, Some(&config.racine))
        .map(|lecture| lecture.profils)
        .unwrap_or_default()
}

fn vue_coupee() -> VueRecherche {
    VueRecherche {
        etat: "coupee",
        message: texte("maj.coupee"),
        version: None,
        titre: None,
        notes: None,
        page: None,
        date: None,
        details: Vec::new(),
        bouton_telecharger: None,
        dossier: None,
    }
}

/// Recherche avec ce transport ; rend la vue et la version trouvée.
pub fn recherche_de(
    contexte: &Contexte,
    transport: &mut dyn Transport,
    au_demarrage: bool,
) -> Result<(VueRecherche, Option<VersionPubliee>), String> {
    let config = contexte.charger_config()?;
    match mises_a_jour::rechercher(transport, &config.racine, au_demarrage)? {
        Recherche::Coupee => Ok((vue_coupee(), None)),
        Recherche::Trouvee(publiee) => {
            let lanceur = Version::lire(VERSION).ok_or_else(|| texte_avec("erreur.interne", &[("detail", VERSION)]))?;
            let vue = vue_recherche(&publiee, &profils_de(&config), &lanceur, &config.racine);
            Ok((vue, Some(*publiee)))
        }
    }
}

/// Compare la version publiée au lanceur et à la couche de chaque profil JLVI.
pub fn vue_recherche(publiee: &VersionPubliee, profils: &[Profil], lanceur: &Version, racine: &Path) -> VueRecherche {
    let nouvelle = publiee.version.texte();
    let mut details = Vec::new();
    let lanceur_plus_recent = publiee.version_lanceur.as_ref().is_some_and(|publie| publie > lanceur);
    details.push(match &publiee.version_lanceur {
        Some(publie) => LigneVue {
            texte: texte_avec(
                if lanceur_plus_recent {
                    "maj.lanceur.plus_recent"
                } else {
                    "maj.lanceur.a_jour"
                },
                &[("actuelle", lanceur.texte()), ("nouvelle", publie.texte())],
            ),
            ton: if lanceur_plus_recent { "avert" } else { "ok" },
        },
        None => LigneVue {
            texte: texte_avec("maj.lanceur.inconnu", &[("actuelle", lanceur.texte())]),
            ton: "neutre",
        },
    });
    let mut couche_ancienne = false;
    let jlvi: Vec<&Profil> = profils
        .iter()
        .filter(|profil| profil.paquet.famille == Famille::Jlvi)
        .collect();
    if jlvi.is_empty() {
        details.push(LigneVue {
            texte: texte("maj.couche.aucun_profil"),
            ton: "neutre",
        });
    }
    for profil in jlvi {
        let nom = profil.nom.as_str();
        details.push(match mises_a_jour::version_de_couche_du_profil(profil) {
            Some(actuelle) if actuelle < publiee.version => {
                couche_ancienne = true;
                LigneVue {
                    texte: texte_avec(
                        "maj.couche.plus_ancienne",
                        &[("profil", nom), ("actuelle", actuelle.texte()), ("nouvelle", nouvelle)],
                    ),
                    ton: "avert",
                }
            }
            Some(actuelle) => LigneVue {
                texte: texte_avec("maj.couche.a_jour", &[("profil", nom), ("actuelle", actuelle.texte())]),
                ton: "ok",
            },
            None => LigneVue {
                texte: texte_avec("maj.couche.inconnue", &[("profil", nom)]),
                ton: "neutre",
            },
        });
    }
    let disponible = lanceur_plus_recent || couche_ancienne;
    let taille_mo = mo(publiee.zip.taille);
    VueRecherche {
        etat: if disponible { "disponible" } else { "a_jour" },
        message: texte_avec(
            if disponible { "maj.disponible" } else { "maj.a_jour" },
            &[("version", nouvelle)],
        ),
        version: Some(nouvelle.to_owned()),
        titre: Some(publiee.titre.clone()),
        notes: Some(publiee.notes.clone()),
        page: Some(publiee.page.clone()),
        date: (!publiee.date.is_empty()).then(|| texte_avec("maj.publiee_le", &[("date", &publiee.date)])),
        details,
        bouton_telecharger: Some(texte_avec("maj.bouton_telecharger", &[("taille_mo", &taille_mo)])),
        dossier: Some(texte_avec(
            "maj.telechargement.dossier",
            &[(
                "dossier",
                &mises_a_jour::dossier_de_version(racine, &publiee.version)
                    .display()
                    .to_string(),
            )],
        )),
    }
}

/// Octets en Mo, une décimale, dans la langue des textes.
fn mo(octets: u64) -> String {
    nombres::nombre(&format!("{:.1}", octets as f64 / (1024.0 * 1024.0)))
}

fn message_verifie(telecharge: &Telecharge) -> String {
    texte_avec(
        "maj.telechargement.verifie",
        &[
            ("fichier", &telecharge.zip.display().to_string()),
            ("sha", &telecharge.empreinte.abregee()),
        ],
    )
}

fn vue_telechargement(progres: &Progres, destination: Option<String>) -> VueTelechargement {
    let pourcent = (progres.fait.min(progres.total) * 100)
        .checked_div(progres.total)
        .map_or(0, |pourcent| pourcent as u32);
    let message = match progres.etape {
        EtapeTelechargement::EnCours if progres.total > 0 => texte_avec(
            "maj.telechargement.en_cours",
            &[
                ("fichier", &progres.fichier),
                ("fait", &mo(progres.fait)),
                ("total", &mo(progres.total)),
            ],
        ),
        _ => progres.message.clone(),
    };
    VueTelechargement {
        etape: progres.etape,
        message,
        pourcent: if progres.etape == EtapeTelechargement::Verifie {
            100
        } else {
            pourcent
        },
        bouton_installer: destination.as_ref().map(|_| texte("maj.bouton_installer")),
        destination,
    }
}

fn vue_telechargement_avec_destination(contexte: &Contexte, progres: &Progres) -> VueTelechargement {
    let destination = progres.telecharge.as_ref().and_then(|(_, version)| {
        let config = contexte.charger_config().ok()?;
        let profils = profils_de(&config);
        let exe = std::env::current_exe().ok();
        let actuelle = mises_a_jour::installation_actuelle(exe.as_deref(), &profils);
        Some(
            mises_a_jour::destination_proposee(actuelle.as_deref(), &config.racine, version)
                .display()
                .to_string(),
        )
    });
    vue_telechargement(progres, destination)
}

fn etat_de(
    contexte: &Contexte,
    recherche: Option<VueRecherche>,
    progres: &Progres,
    installe: Option<&Installe>,
) -> Result<VueEtat, String> {
    let config = contexte.charger_config()?;
    let installation = installe.map(|installe| vue_installation(&config, installe));
    Ok(VueEtat {
        auto: mises_a_jour::lire_reglage(&config.racine),
        reseau: texte("maj.reseau"),
        dossier: mises_a_jour::dossier_mises_a_jour(&config.racine).display().to_string(),
        recherche,
        telechargement: vue_telechargement_avec_destination(contexte, progres),
        installation,
    })
}

/// Écrit le réglage de la recherche au démarrage.
pub fn reglage_de(contexte: &Contexte, auto: bool) -> Result<String, String> {
    let config = contexte.charger_config()?;
    mises_a_jour::ecrire_reglage(&config.racine, auto)?;
    Ok(texte(if auto {
        "maj.reglage_allume"
    } else {
        "maj.reglage_coupe"
    }))
}

/// Installe `telecharge` dans le dossier proposé, s'il est encore `dossier_montre`.
pub fn installer_de(
    contexte: &Contexte,
    telecharge: &Telecharge,
    version: &Version,
    dossier_montre: &str,
    exe_courant: Option<&Path>,
) -> Result<(VueInstallation, Installe), String> {
    let config = contexte.charger_config()?;
    let profils = profils_de(&config);
    let actuelle = mises_a_jour::installation_actuelle(exe_courant, &profils);
    let destination = mises_a_jour::destination_proposee(actuelle.as_deref(), &config.racine, version);
    if destination.display().to_string() != dossier_montre {
        return Err(texte("maj.erreur.destination_changee"));
    }
    let proteges = mises_a_jour::proteges_pour_installer(&config, &profils, actuelle.as_deref());
    let installe = mises_a_jour::installer(&telecharge.zip, &destination, version, &proteges)?;
    Ok((vue_installation(&config, &installe), installe))
}

fn vue_installation(config: &Config, installe: &Installe) -> VueInstallation {
    let dossier = installe.dossier.display().to_string();
    let profils = profils_de(config)
        .into_iter()
        .filter(|profil| profil.paquet.famille == Famille::Jlvi)
        .filter(|profil| installe.dossier.join(&profil.paquet.exe).is_file())
        .filter(|profil| !Path::new(&profil.paquet.dossier).eq(&installe.dossier))
        .map(|profil| ProfilVue {
            texte: texte_avec(
                "maj.profil.ligne",
                &[("profil", &profil.nom), ("paquet", &profil.paquet.dossier)],
            ),
            bouton: texte_avec("maj.bouton_profil", &[("profil", &profil.nom)]),
            profil: profil.nom,
        })
        .collect();
    let lanceur = installe.dossier.join(mises_a_jour::LANCEUR_INSTALLE);
    let lanceur = lanceur.is_file().then(|| lanceur.display().to_string());
    VueInstallation {
        version: installe.version.texte().to_owned(),
        message: texte_avec(
            "maj.installation.faite",
            &[
                ("version", installe.version.texte()),
                ("dossier", &dossier),
                ("fichiers", &installe.fichiers.to_string()),
            ],
        ),
        dossier,
        profils_titre: texte("maj.installation.profils_titre"),
        profils_aide: texte("maj.installation.profils_aide"),
        profils,
        lanceur_titre: texte("maj.lanceur.titre"),
        lanceur_aide: match &lanceur {
            Some(exe) => texte_avec("maj.lanceur.aide", &[("fichier", exe)]),
            None => texte("maj.lanceur.absent"),
        },
        bouton_lanceur: lanceur.as_ref().map(|_| texte("maj.bouton_lanceur")),
        lanceur,
    }
}

/// Fait viser le paquet `dossier` au profil `nom` : `paquet.dossier`, puis l'empreinte relevée sur l'exe
/// (`paquet.sha256_debut` et `paquet.sha256`), en une seule écriture contrôlée de la page Paramètres ; puis
/// enregistre le paquet (`enregistrer-paquet`). `seulement_jlvi` refuse un profil d'une autre famille.
pub fn mettre_a_jour_profil_de(
    contexte: &Contexte,
    nom: &str,
    dossier: &Path,
    seulement_jlvi: bool,
) -> Result<String, String> {
    let (profil, _) = crate::commandes_partie::trouver_profil(contexte, nom)?;
    if seulement_jlvi && profil.paquet.famille != Famille::Jlvi {
        return Err(texte_avec(
            "maj.erreur.profil_famille",
            &[("profil", &profil.nom), ("famille", profil.paquet.famille.nom())],
        ));
    }
    let exe = dossier.join(&profil.paquet.exe);
    if !exe.is_file() {
        return Err(texte_avec(
            "maj.erreur.exe_absent",
            &[("exe", &exe.display().to_string())],
        ));
    }
    let fichier = contexte
        .config
        .as_deref()
        .ok_or_else(|| texte("profils.config_introuvable"))?;
    let mut edition = Edition::ouvrir(fichier).map_err(|echec| echec.message)?;
    edition
        .modifier_lot(
            &profil.nom,
            &[
                Changement::valeur("paquet.dossier", dossier.display().to_string()),
                Changement::defaut("paquet.sha256_debut"),
            ],
            true,
        )
        .map_err(|echec| echec.message)?;
    let enregistre = enregistrer_paquet_de(contexte, &profil.nom)?;
    let (relu, _) = crate::commandes_partie::trouver_profil(contexte, &profil.nom)?;
    Ok(texte_avec(
        "maj.profil.fait",
        &[
            ("profil", &relu.nom),
            ("paquet", &relu.paquet.dossier),
            ("sha", &relu.paquet.sha256_debut),
            ("fichiers", &enregistre.fichiers.to_string()),
        ],
    ))
}

#[cfg(test)]
mod tests;
