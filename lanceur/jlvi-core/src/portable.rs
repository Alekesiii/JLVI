//! Mode portable (12/12) : un fichier marqueur à côté des exe de JLVI met toutes ses données à côté d'eux.
//!
//! Idée reprise de MiniXS-Launcher v0.2.19 (Androtim, GPL-3.0, PR #26 : `portable.txt` ou `--portable`, données
//! dans `portable-data`), avec les règles de JLVI :
//!
//! - **Marqueur** : le fichier [`MARQUEUR`] (`jlvi-portable.txt`) dans le dossier de l'exe qui démarre,
//!   `jlvi-lanceur.exe` ou `jlvi-launcher.exe` (côte à côte dans le zip d'une version). Son contenu n'est pas lu. Le
//!   zip le contient (`outils\empaqueter-version.ps1`) ; l'installateur ne le pose jamais (`outils\installateur\
//!   jlvi.nsi`). Sans lui, rien ne change : la racine par défaut reste `%LOCALAPPDATA%\JLVI`.
//! - **Emplacement** : la racine par défaut et `jlvi.json` vont dans [`DOSSIER_DONNEES`] (`donnees`), à côté de l'exe :
//!   `<dossier de l'exe>\donnees\jlvi.json`. Le champ `racine` d'un `jlvi.json` déjà là garde son sens ; un fichier
//!   absent donne pour racine `<dossier de l'exe>\donnees`. La fenêtre y garde aussi les données de sa WebView.
//! - **Gardes**, au démarrage de chaque exe, avant de lire les réglages et avant toute écriture ([`emplacement`]) :
//!   `donnees` n'est ni un lien ni une jonction, ni sur le réseau, et il n'est ni dans le dossier du jeu (l'exe du
//!   titre dans le dossier de l'exe ou l'un de ses parents), ni dans un paquet de couche (l'exe d'une couche dans l'un
//!   d'eux), ni dans les dossiers des autres lanceurs (où sont leurs sauvegardes), ni dans un dossier protégé ou le
//!   dossier du jeu que cite le `jlvi.json` déjà là, ni sous Windows ou Program Files (on n'y écrit qu'en
//!   administrateur). Un refus arrête l'exe sans rien écrire, au lieu de prendre en silence `%LOCALAPPDATA%\JLVI`.
//!   Ensuite, les gardes de racine habituelles s'appliquent à cette racine comme à toute autre, profil par profil,
//!   avant chaque écriture ([`ListeProtegee::verifier_racine`]).
//! - **Aucun réseau** : un exe lancé depuis un chemin réseau ne cherche pas de marqueur (rien n'est ouvert) et garde
//!   la racine habituelle.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

use crate::chemins::{self, GenreProtege, ListeProtegee, Rapport, Refus};
use crate::config::{self, NOM_DOSSIER_JLVI, NOM_FICHIER_CONFIG};
use crate::machine::recherche;
use crate::textes::{texte, texte_avec};

/// Fichier marqueur du mode portable, à côté des exe de JLVI.
pub const MARQUEUR: &str = "jlvi-portable.txt";

/// Dossier des données en mode portable, à côté des exe de JLVI : la racine par défaut et `jlvi.json`.
pub const DOSSIER_DONNEES: &str = "donnees";

/// Aide de chaque refus du mode portable : ce qu'est ce mode, et comment en sortir.
pub const AIDE_PORTABLE: &str = "aide.portable";

/// Variables d'environnement des dossiers de Windows et des programmes : on n'y écrit qu'en administrateur, ce que
/// JLVI n'est jamais.
#[cfg_attr(not(windows), allow(dead_code))]
const VARIABLES_SYSTEME: [&str; 5] = [
    "SystemRoot",
    "windir",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
];

/// Où sont les données de JLVI pour l'exe en cours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Emplacement {
    /// Racine habituelle : `%LOCALAPPDATA%\JLVI`.
    Habituel {
        /// `%LOCALAPPDATA%\JLVI`.
        racine: PathBuf,
    },
    /// Mode portable : `<dossier de l'exe>\donnees`.
    Portable {
        /// `<dossier de l'exe>\donnees`.
        racine: PathBuf,
        /// `<dossier de l'exe>\jlvi-portable.txt`.
        marqueur: PathBuf,
    },
}

impl Emplacement {
    /// Racine par défaut : celle que prend un `jlvi.json` absent, et le dossier de `jlvi.json`.
    pub fn racine(&self) -> &Path {
        match self {
            Self::Habituel { racine } | Self::Portable { racine, .. } => racine,
        }
    }

    /// `jlvi.json` lu par défaut : `<racine>\jlvi.json`.
    pub fn fichier_config(&self) -> PathBuf {
        self.racine().join(NOM_FICHIER_CONFIG)
    }

    /// Le marqueur trouvé, en mode portable seulement.
    pub fn marqueur(&self) -> Option<&Path> {
        match self {
            Self::Habituel { .. } => None,
            Self::Portable { marqueur, .. } => Some(marqueur),
        }
    }

    /// Vrai en mode portable.
    pub fn est_portable(&self) -> bool {
        matches!(self, Self::Portable { .. })
    }
}

/// Ce que [`emplacement_depuis`] demande au système ; les tests en donnent un faux.
#[derive(Debug, Clone, Default)]
pub struct Environnement {
    /// Chemin de l'exe en cours (`std::env::current_exe`).
    pub exe: Option<PathBuf>,
    /// `%LOCALAPPDATA%`.
    pub local_app_data: Option<OsString>,
    /// Dossiers de données des autres lanceurs ([`chemins::dossiers_des_autres_lanceurs`]).
    pub autres_lanceurs: Vec<PathBuf>,
    /// Dossiers de Windows et des programmes ([`VARIABLES_SYSTEME`]).
    pub dossiers_systeme: Vec<PathBuf>,
}

impl Environnement {
    /// Le vrai système.
    #[cfg(windows)]
    pub fn reel() -> Self {
        Self {
            exe: std::env::current_exe().ok(),
            local_app_data: std::env::var_os("LOCALAPPDATA"),
            autres_lanceurs: chemins::dossiers_des_autres_lanceurs(),
            dossiers_systeme: VARIABLES_SYSTEME
                .iter()
                .filter_map(std::env::var_os)
                .filter(|valeur| !valeur.is_empty())
                .map(PathBuf::from)
                .collect(),
        }
    }

    /// Le vrai système, sous Linux : la racine habituelle va sous `$XDG_DATA_HOME` (par défaut `~/.local/share`), et
    /// les dossiers du système ([`DOSSIERS_SYSTEME_LINUX`]) refusent le mode portable.
    #[cfg(not(windows))]
    pub fn reel() -> Self {
        Self {
            exe: std::env::current_exe().ok(),
            local_app_data: donnees_xdg(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME")),
            autres_lanceurs: chemins::dossiers_des_autres_lanceurs(),
            dossiers_systeme: DOSSIERS_SYSTEME_LINUX.iter().map(PathBuf::from).collect(),
        }
    }
}

/// Dossiers du système sous Linux, où seul `root` écrit : le mode portable y est refusé.
#[cfg(not(windows))]
const DOSSIERS_SYSTEME_LINUX: [&str; 11] =
    ["/usr", "/etc", "/bin", "/sbin", "/lib", "/lib64", "/opt", "/boot", "/proc", "/sys", "/dev"];

/// `$XDG_DATA_HOME` s'il est absolu, sinon `$HOME/.local/share` (spécification XDG) ; `None` sans `HOME` absolu.
#[cfg(not(windows))]
pub fn donnees_xdg(xdg_data_home: Option<OsString>, home: Option<OsString>) -> Option<OsString> {
    let absolu = |valeur: Option<OsString>| valeur.filter(|v| Path::new(v).is_absolute());
    absolu(xdg_data_home).or_else(|| absolu(home).map(|h| Path::new(&h).join(".local").join("share").into_os_string()))
}

/// Emplacement des données pour l'exe en cours ([`emplacement_depuis`] sur le vrai système).
pub fn emplacement() -> Result<Emplacement, Refus> {
    emplacement_depuis(&Environnement::reel())
}

/// Emplacement des données : portable si [`MARQUEUR`] est un fichier à côté de l'exe (sur un disque de ce PC), et
/// alors vérifié comme le dit la documentation du module ; sinon `%LOCALAPPDATA%\JLVI`. Refus : mode portable
/// interdit à cet endroit (aide `aide.portable`), ou `%LOCALAPPDATA%` absente ou relative (`refus.racine`). Rien
/// n'est créé ni écrit ; seuls le marqueur, les parents de l'exe et le `jlvi.json` du dossier `donnees` sont lus.
pub fn emplacement_depuis(environnement: &Environnement) -> Result<Emplacement, Refus> {
    if let Some(dossier) = dossier_portable(environnement.exe.as_deref()) {
        let racine = dossier.join(DOSSIER_DONNEES);
        verifier_portable(&dossier, &racine, environnement)?;
        return Ok(Emplacement::Portable {
            racine,
            marqueur: dossier.join(MARQUEUR),
        });
    }
    racine_habituelle(environnement.local_app_data.as_deref()).map(|racine| Emplacement::Habituel { racine })
}

/// Vrai si `refus` vient des gardes du mode portable (son aide est [`AIDE_PORTABLE`]), et non d'un `%LOCALAPPDATA%`
/// absent ou relatif.
pub fn est_refus_portable(refus: &Refus) -> bool {
    refus.aide == Some(AIDE_PORTABLE)
}

/// Message complet d'un refus, suivi de son aide s'il en a une : ce qu'un exe affiche avant de s'arrêter.
pub fn message_du_refus(refus: &Refus) -> String {
    match refus.texte_aide() {
        Some(aide) => format!("{}\n{aide}", refus.message),
        None => refus.message.clone(),
    }
}

/// Dossier de l'exe s'il porte le marqueur ; jamais cherché sur un chemin réseau, relatif ou de périphérique.
fn dossier_portable(exe: Option<&Path>) -> Option<PathBuf> {
    let dossier = exe?.parent()?;
    if !chemins::est_chemin_local(dossier) {
        return None;
    }
    fs::metadata(dossier.join(MARQUEUR))
        .is_ok_and(|infos| infos.is_file())
        .then(|| dossier.to_path_buf())
}

/// `%LOCALAPPDATA%\JLVI`, si `%LOCALAPPDATA%` est un chemin absolu.
fn racine_habituelle(local_app_data: Option<&OsStr>) -> Result<PathBuf, Refus> {
    let local = local_app_data.filter(|valeur| !valeur.is_empty()).map(PathBuf::from);
    let raison = match local {
        Some(dossier) if dossier.is_absolute() => return Ok(dossier.join(NOM_DOSSIER_JLVI)),
        Some(dossier) => texte_avec(
            "raison.localappdata_relatif",
            &[("chemin", &dossier.display().to_string())],
        ),
        None => texte("raison.localappdata_absente"),
    };
    Err(refus_racine(&format!(r"%LOCALAPPDATA%\{NOM_DOSSIER_JLVI}"), &raison, Some("aide.racine")))
}

/// Les gardes du mode portable, sur `racine` (`<dossier>\donnees`).
fn verifier_portable(dossier: &Path, racine: &Path, environnement: &Environnement) -> Result<(), Refus> {
    let portable = |refus: Refus| Refus {
        aide: Some(AIDE_PORTABLE),
        ..refus
    };
    let donne = racine.to_string_lossy();
    // Un lien ou une jonction mènerait ailleurs qu'à côté de l'exe.
    if fs::symlink_metadata(racine).is_ok_and(|infos| infos.file_type().is_symlink()) {
        return Err(portable(Refus {
            cle: "refus.lien_sous_racine",
            aide: None,
            message: texte_avec("refus.lien_sous_racine", &[("chemin", &donne)]),
        }));
    }
    let mut liste = ListeProtegee::nouvelle();
    for autre in &environnement.autres_lanceurs {
        liste.ajouter(GenreProtege::AutreLanceur, autre.clone());
    }
    for parent in dossier.ancestors() {
        if parent.join(recherche::EXE_DU_TITRE).is_file() {
            liste.ajouter(GenreProtege::Jeu, parent);
        }
        if recherche::est_un_paquet(parent) {
            liste.ajouter(GenreProtege::Paquet, parent);
        }
    }
    // Le jlvi.json déjà là : ses dossiers protégés et son dossier du jeu, lus seuls (même si le reste est refusé).
    let (proteges, jeu) = config::dossiers_cites(&racine.join(NOM_FICHIER_CONFIG));
    for protege in proteges {
        liste.ajouter(GenreProtege::Sauvegardes, protege);
    }
    if let Some(jeu) = jeu {
        liste.ajouter(GenreProtege::Jeu, jeu);
    }
    let final_racine = liste
        .verifier_racine(&texte("app.nom"), racine, &[])
        .map_err(portable)?;
    for systeme in &environnement.dossiers_systeme {
        let Ok(final_systeme) = chemins::chemin_final_au_mieux(systeme) else {
            continue;
        };
        if matches!(
            final_racine.rapport(&final_systeme),
            Some(Rapport::Egal | Rapport::Dedans)
        ) {
            return Err(refus_racine(&donne, &texte("raison.dossier_systeme"), Some(AIDE_PORTABLE)));
        }
    }
    Ok(())
}

fn refus_racine(dossier: &str, raison: &str, aide: Option<&'static str>) -> Refus {
    Refus {
        cle: "refus.racine",
        aide,
        message: texte_avec("refus.racine", &[("dossier", dossier), ("raison", raison)]),
    }
}

#[cfg(all(test, windows))]
mod tests;
