//! Recherche, en lecture seule, des dossiers de sauvegardes laissés sur ce PC par d'autres lanceurs (idée du lanceur
//! vodka 0.7.0, `find_saves` de `pcsetup.rs`) : la page Profils les propose comme source de la copie d'un profil.
//!
//! Où l'on cherche (rien d'autre n'est ouvert) :
//! - sous `%LOCALAPPDATA%`, chaque dossier dont le nom contient un mot de [`MOTS_DES_LANCEURS`] (larp, vodka,
//!   victory…), lui-même, son sous-dossier `data`, et le `data` de chacun de ses sous-dossiers (comme vodka) ;
//! - le dossier du lanceur vodka sous `%APPDATA%` ([`DOSSIER_VODKA`]) et son `data` (ses données par défaut) ;
//! - le `data` du dossier de chaque jeu des profils (vodka y met ses données quand ce dossier existe).
//!
//! Un dossier n'est retenu que s'il a des sauvegardes d'histoire lisibles ([`examen_sauvegardes::examiner`]), et
//! jamais s'il est sous la racine de JLVI (les copies des profils) ou s'il passe par un lien ou une jonction. Les
//! sources sont classées de la sauvegarde la plus récente à la plus ancienne. Rien n'est écrit, rien n'est suivi.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::examen_sauvegardes::{self, Examen};
use crate::textes::{texte, texte_avec};

/// Mots cherchés dans les noms des dossiers de `%LOCALAPPDATA%` (casse ignorée). `americas` et `gta` viennent de
/// vodka 0.7.0 ; les autres sont les familles de paquets que JLVI connaît.
pub const MOTS_DES_LANCEURS: &[&str] = &["larp", "vodka", "victory", "minixs", "americas", "gta"];
/// Dossier de données du lanceur vodka sous `%APPDATA%` (comme [`crate::chemins::dossiers_des_autres_lanceurs`]).
pub const DOSSIER_VODKA: &str = "app.skuza.vodka"; // jlvi-securite: lecture seule
/// Sous-dossier de données d'un lanceur (`LARP_DATA_DIR` par défaut de larp et vodka).
pub const SOUS_DOSSIER_DONNEES: &str = "data";
/// Au plus ce nombre de sources rendues (les plus récentes).
pub const SOURCES_MAX: usize = 24;
/// Au plus ce nombre de dossiers examinés : une recherche ne doit pas lire tout un disque.
pub const CANDIDATS_MAX: usize = 256;

/// Un dossier de sauvegardes trouvé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTrouvee {
    /// Le dossier à donner comme `source_des_sauvegardes` (celui qui contient `7952987A`).
    pub dossier: PathBuf,
    pub examen: Examen,
}

/// Où chercher, lu dans l'environnement : `%LOCALAPPDATA%` et `%APPDATA%`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Emplacements {
    pub local: Option<PathBuf>,
    pub itinerant: Option<PathBuf>,
    /// Dossiers des jeux des profils.
    pub jeux: Vec<PathBuf>,
}

impl Emplacements {
    /// `%LOCALAPPDATA%` et `%APPDATA%` de la session, et les dossiers de jeu donnés.
    pub fn de_la_session(jeux: Vec<PathBuf>) -> Self {
        let lire = |nom: &str| {
            std::env::var_os(nom)
                .filter(|valeur| !valeur.is_empty())
                .map(PathBuf::from)
        };
        Emplacements {
            local: lire("LOCALAPPDATA"),
            itinerant: lire("APPDATA"),
            jeux,
        }
    }
}

/// Cherche les sources ; `exclus` : dossiers dont rien ne doit être proposé (la racine de JLVI).
pub fn chercher(emplacements: &Emplacements, exclus: &[PathBuf]) -> Vec<SourceTrouvee> {
    let mut candidats = Vec::new();
    if let Some(local) = &emplacements.local {
        for dossier in sous_dossiers(local) {
            let nom = dossier
                .file_name()
                .map(|nom| nom.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !MOTS_DES_LANCEURS.iter().any(|mot| nom.contains(mot)) {
                continue;
            }
            candidats.push(dossier.clone());
            candidats.push(dossier.join(SOUS_DOSSIER_DONNEES));
            for sous in sous_dossiers(&dossier) {
                if !sous
                    .file_name()
                    .is_some_and(|nom| nom.eq_ignore_ascii_case(SOUS_DOSSIER_DONNEES))
                {
                    candidats.push(sous.join(SOUS_DOSSIER_DONNEES));
                }
            }
        }
    }
    if let Some(itinerant) = &emplacements.itinerant {
        let vodka = itinerant.join(DOSSIER_VODKA);
        candidats.push(vodka.join(SOUS_DOSSIER_DONNEES));
        candidats.push(vodka);
    }
    for jeu in &emplacements.jeux {
        candidats.push(jeu.join(SOUS_DOSSIER_DONNEES));
    }

    let exclus: Vec<String> = exclus.iter().map(|dossier| cle(dossier)).collect();
    let mut vus = BTreeSet::new();
    let mut sources = Vec::new();
    for candidat in candidats.into_iter().take(CANDIDATS_MAX) {
        let cle_candidat = cle(&candidat);
        if !vus.insert(cle_candidat.clone()) {
            continue;
        }
        if exclus.iter().any(|exclu| sous(&cle_candidat, exclu)) {
            continue;
        }
        if !sans_lien(&candidat) {
            continue;
        }
        let Ok(examen) = examen_sauvegardes::examiner(&candidat) else {
            continue;
        };
        if examen.histoires > 0 {
            sources.push(SourceTrouvee {
                dossier: candidat,
                examen,
            });
        }
    }
    sources.sort_by(|a, b| {
        b.examen
            .plus_recente
            .cmp(&a.examen.plus_recente)
            .then_with(|| a.dossier.cmp(&b.dossier))
    });
    sources.truncate(SOURCES_MAX);
    sources
}

/// Le résumé d'un examen, dans la langue des textes : « Sauvegardes d'histoire lisibles : N ; la plus récente date
/// du … » (mêmes textes que l'import en ligne de commande).
pub fn resume(examen: &Examen) -> String {
    if examen.histoires == 0 {
        return texte("import.histoires.aucune");
    }
    let nombre = examen.histoires.to_string();
    match examen
        .plus_recente
        .and_then(examen_sauvegardes::date_et_heure_locales)
    {
        Some((date, heure)) => texte_avec(
            "import.histoires.recente",
            &[("nombre", &nombre), ("date", &date), ("heure", &heure)],
        ),
        None => texte_avec("import.histoires.nombre", &[("nombre", &nombre)]),
    }
}

/// Même dossier pour Windows : composants normaux, casse ignorée, séparateurs unifiés.
pub fn cle(chemin: &Path) -> String {
    let mut morceaux = Vec::new();
    for composant in chemin.components() {
        match composant {
            Component::Prefix(prefixe) => morceaux.push(prefixe.as_os_str().to_string_lossy().to_lowercase()),
            Component::Normal(nom) => morceaux.push(nom.to_string_lossy().to_lowercase()),
            Component::ParentDir => {
                morceaux.pop();
            }
            Component::RootDir | Component::CurDir => {}
        }
    }
    morceaux.join("\\")
}

/// `chemin` est `dossier` ou sous lui (clés de [`cle`]).
fn sous(chemin: &str, dossier: &str) -> bool {
    !dossier.is_empty()
        && (chemin == dossier
            || chemin
                .strip_prefix(dossier)
                .is_some_and(|reste| reste.starts_with('\\')))
}

/// Sous-dossiers réels (ni lien ni jonction) de `dossier`, triés ; vide si `dossier` ne se lit pas.
fn sous_dossiers(dossier: &Path) -> Vec<PathBuf> {
    let Ok(entrees) = fs::read_dir(dossier) else {
        return Vec::new();
    };
    let mut dossiers: Vec<PathBuf> = entrees
        .filter_map(Result::ok)
        .map(|entree| entree.path())
        .filter(|chemin| vrai_dossier(chemin))
        .collect();
    dossiers.sort();
    dossiers
}

/// Un dossier, pas un lien ni une jonction (ni un fichier).
fn vrai_dossier(chemin: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(chemin) else {
        return false;
    };
    if !meta.file_type().is_dir() || meta.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT : lien symbolique ou jonction.
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    true
}

/// Le candidat et son dossier `7952987A` sont de vrais dossiers : une source qui passe par un lien ou une jonction
/// mènerait ailleurs que ce que la page montre.
fn sans_lien(candidat: &Path) -> bool {
    vrai_dossier(candidat) && vrai_dossier(&candidat.join(examen_sauvegardes::DOSSIER_TITRE))
}

#[cfg(test)]
mod tests;
