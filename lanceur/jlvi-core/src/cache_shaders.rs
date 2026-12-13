//! Suppression du cache des shaders d'un profil : la seule suppression de cache de JLVI, faite à la main, pour un
//! profil entier, après confirmation. Jamais automatiquement, et jamais selon la date des fichiers.
//!
//! 1. [`examiner`] relit le dossier du cache **déclaré par le profil** (`cache`, jetons remplacés) et rend son chemin
//!    final, sa taille et son nombre de fichiers, pour la confirmation. Il refuse :
//!    - un chemin réseau, absent de forme ou dont le chemin final ne se lit pas ;
//!    - un dossier qui est une jonction ou un lien, ou qui passe par l'un d'eux (son chemin final n'est pas celui que
//!      le profil déclare) : supprimer suivrait la jonction vers un autre dossier ;
//!    - un dossier égal au dossier du jeu, d'un paquet, des sauvegardes (vraies sauvegardes, copie du profil,
//!      dossiers protégés), d'un autre lanceur, à l'intérieur de l'un d'eux ou qui le contient
//!      ([`chemins::ListeProtegee`]) ;
//!    - la racine de JLVI ou le dossier de travail du profil, ou un dossier qui les contient ;
//!    - la racine d'un disque, un dossier du système (Windows, Program Files : même à l'intérieur), ou un dossier qui
//!      contient le profil Windows, `AppData`, `ProgramData` ou le dossier temporaire ;
//!    - un cache qui contient lui-même une jonction, un lien ou un autre point d'analyse, ou plus de
//!      [`PROFONDEUR_MAX`] niveaux de dossiers.
//! 2. [`supprimer`] refait tout l'examen, vérifie que le chemin final est **celui qui a été confirmé**, puis supprime
//!    le contenu du dossier, sans jamais suivre un lien (un lien apparu entre-temps arrête tout). Le dossier du cache
//!    lui-même est gardé, vide.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::chemins::{self, CheminFinal, GenreProtege, ListeProtegee, Rapport};
use crate::config::Config;
use crate::profils::Profil;
use crate::textes::texte_avec;

/// Niveaux de dossiers parcourus au plus sous le cache (le cache de la couche en compte trois).
pub const PROFONDEUR_MAX: usize = 32;

/// `FILE_ATTRIBUTE_REPARSE_POINT` : jonction, lien symbolique, fichier dans le nuage…
const ATTRIBUT_POINT_ANALYSE: u32 = 0x400;

/// Le cache tel que l'examen l'a trouvé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamenCache {
    /// Chemin déclaré par le profil, jetons remplacés.
    pub declare: PathBuf,
    /// Chemin final (égal au chemin déclaré, au texte près) ; `None` si le dossier n'existe pas.
    pub dossier: Option<CheminFinal>,
    pub octets: u64,
    pub fichiers: u64,
    pub dossiers: u64,
}

impl ExamenCache {
    /// Vrai s'il existe et contient quelque chose.
    pub fn a_supprimer(&self) -> bool {
        self.dossier.is_some() && (self.fichiers > 0 || self.dossiers > 0)
    }
}

/// Ce que la suppression a fait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suppression {
    /// Chemin final du cache, gardé vide.
    pub dossier: String,
    pub octets: u64,
    pub fichiers: u64,
}

/// Examine le cache du profil (voir le module). Rend le refus en français.
pub fn examiner(profil: &Profil, config: &Config) -> Result<ExamenCache, String> {
    let declare = profil.chemin_cache(&config.racine);
    let texte_declare = declare.display().to_string();
    if texte_declare.starts_with(r"\\") || texte_declare.starts_with("//") {
        return Err(texte_avec("refus.chemin_reseau", &[("chemin", &texte_declare)]));
    }
    let absent = ExamenCache {
        declare: declare.clone(),
        dossier: None,
        octets: 0,
        fichiers: 0,
        dossiers: 0,
    };
    let infos = match fs::symlink_metadata(&declare) {
        Ok(infos) => infos,
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => return Ok(absent),
        Err(erreur) => return Err(erreur_lecture(&declare, &erreur)),
    };
    let illisible = |erreur: io::Error| {
        texte_avec(
            "refus.chemin_final_illisible",
            &[("chemin", &texte_declare), ("detail", &erreur.to_string())],
        )
    };
    if est_lien(&infos) {
        let cible = chemins::chemin_final(&declare).map_or_else(|_| texte_declare.clone(), |c| c.texte().to_owned());
        return Err(refus_jonction(&texte_declare, &cible));
    }
    if !infos.is_dir() {
        return Err(texte_avec(
            "refus.suppression_cache.pas_un_dossier",
            &[("chemin", &texte_declare)],
        ));
    }
    let final_ = chemins::chemin_final(&declare).map_err(illisible)?;
    let absolu = std::path::absolute(&declare).map_err(illisible)?;
    if !meme_texte(final_.texte(), &absolu.to_string_lossy()) {
        return Err(refus_jonction(&texte_declare, final_.texte()));
    }

    // Dossiers protégés : jeu, paquet, sauvegardes, autres lanceurs (égal, dedans ou contenant).
    let mut proteges = ListeProtegee::avec_autres_lanceurs();
    if let Ok(jeu) = profil.dossier_jeu() {
        proteges.ajouter(GenreProtege::Jeu, jeu);
    }
    proteges.ajouter(GenreProtege::Paquet, &profil.paquet.dossier);
    for sauvegardes in profil.proteges() {
        proteges.ajouter(GenreProtege::Sauvegardes, sauvegardes);
    }
    proteges.ajouter(GenreProtege::Sauvegardes, profil.chemin_donnees(&config.racine));
    for dossier in &config.dossiers_proteges {
        proteges.ajouter(GenreProtege::Sauvegardes, dossier);
    }
    proteges
        .verifier_dossier(&profil.nom, &declare)
        .map_err(|refus| match refus.texte_aide() {
            Some(aide) => format!("{} {aide}", refus.message),
            None => refus.message,
        })?;

    // Dossiers de JLVI : ni la racine ni le dossier de travail, ni un dossier qui les contient.
    for dossier in [config.racine.clone(), profil.chemin_travail(&config.racine)] {
        if let Ok(autre) = chemins::chemin_final_au_mieux(&dossier)
            && matches!(final_.rapport(&autre), Some(Rapport::Egal | Rapport::Contient))
        {
            return Err(texte_avec(
                "refus.suppression_cache.dossier_jlvi",
                &[("chemin", final_.texte()), ("dossier", autre.texte())],
            ));
        }
    }
    verifier_dossiers_du_systeme(&final_)?;

    let mut examen = ExamenCache {
        dossier: None,
        ..absent
    };
    parcourir(final_.chemin(), 0, &mut examen)?;
    examen.dossier = Some(final_);
    Ok(examen)
}

/// Supprime le contenu du cache du profil, après un nouvel examen ; `dossier_confirme` est le chemin final montré à
/// la confirmation. Le dossier lui-même est gardé, vide.
pub fn supprimer(profil: &Profil, config: &Config, dossier_confirme: &str) -> Result<Suppression, String> {
    let examen = examiner(profil, config)?;
    let Some(dossier) = examen.dossier else {
        return Err(texte_avec(
            "shaders.cache.absent",
            &[
                ("profil", &profil.nom),
                ("dossier", &examen.declare.display().to_string()),
            ],
        ));
    };
    if !meme_texte(dossier.texte(), dossier_confirme) {
        return Err(texte_avec(
            "refus.suppression_cache.change",
            &[("chemin", dossier.texte())],
        ));
    }
    let mut fait = Suppression {
        dossier: dossier.texte().to_owned(),
        octets: 0,
        fichiers: 0,
    };
    if let Err(erreur) = vider(dossier.chemin(), 0, &mut fait) {
        return Err(texte_avec(
            "shaders.cache.partiel",
            &[("detail", &erreur), ("fichiers", &fait.fichiers.to_string())],
        ));
    }
    Ok(fait)
}

/// Compte le contenu ; refuse tout lien ou point d'analyse, et une profondeur au-delà de [`PROFONDEUR_MAX`].
fn parcourir(dossier: &Path, profondeur: usize, examen: &mut ExamenCache) -> Result<(), String> {
    if profondeur > PROFONDEUR_MAX {
        return Err(texte_avec(
            "refus.suppression_cache.trop_profond",
            &[("nombre", &PROFONDEUR_MAX.to_string())],
        ));
    }
    let entrees = fs::read_dir(dossier).map_err(|erreur| erreur_lecture(dossier, &erreur))?;
    for entree in entrees {
        let entree = entree.map_err(|erreur| erreur_lecture(dossier, &erreur))?;
        let chemin = entree.path();
        let infos = fs::symlink_metadata(&chemin).map_err(|erreur| erreur_lecture(&chemin, &erreur))?;
        if est_lien(&infos) {
            return Err(texte_avec(
                "refus.suppression_cache.lien_interieur",
                &[("chemin", &chemin.display().to_string())],
            ));
        }
        if infos.is_dir() {
            examen.dossiers += 1;
            parcourir(&chemin, profondeur + 1, examen)?;
        } else {
            examen.fichiers += 1;
            examen.octets += infos.len();
        }
    }
    Ok(())
}

/// Supprime le contenu de `dossier`, sans jamais suivre un lien ; s'arrête à la première erreur.
fn vider(dossier: &Path, profondeur: usize, fait: &mut Suppression) -> Result<(), String> {
    if profondeur > PROFONDEUR_MAX {
        return Err(texte_avec(
            "refus.suppression_cache.trop_profond",
            &[("nombre", &PROFONDEUR_MAX.to_string())],
        ));
    }
    let entrees = fs::read_dir(dossier).map_err(|erreur| erreur_lecture(dossier, &erreur))?;
    for entree in entrees {
        let entree = entree.map_err(|erreur| erreur_lecture(dossier, &erreur))?;
        let chemin = entree.path();
        let infos = fs::symlink_metadata(&chemin).map_err(|erreur| erreur_lecture(&chemin, &erreur))?;
        if est_lien(&infos) {
            return Err(texte_avec(
                "refus.suppression_cache.lien_interieur",
                &[("chemin", &chemin.display().to_string())],
            ));
        }
        if infos.is_dir() {
            vider(&chemin, profondeur + 1, fait)?;
            fs::remove_dir(&chemin).map_err(|erreur| erreur_suppression(&chemin, &erreur))?;
        } else {
            supprimer_fichier(&chemin, &infos).map_err(|erreur| erreur_suppression(&chemin, &erreur))?;
            fait.fichiers += 1;
            fait.octets += infos.len();
        }
    }
    Ok(())
}

/// Supprime un fichier ; un fichier en lecture seule perd cet attribut avant.
fn supprimer_fichier(chemin: &Path, infos: &fs::Metadata) -> io::Result<()> {
    match fs::remove_file(chemin) {
        Err(erreur) if erreur.kind() == io::ErrorKind::PermissionDenied && infos.permissions().readonly() => {
            let mut permissions = infos.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(chemin, permissions)?;
            fs::remove_file(chemin)
        }
        resultat => resultat,
    }
}

/// Lien symbolique, jonction ou autre point d'analyse (lu sans le suivre).
fn est_lien(infos: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if infos.file_attributes() & ATTRIBUT_POINT_ANALYSE != 0 {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = ATTRIBUT_POINT_ANALYSE;
    infos.file_type().is_symlink()
}

/// Deux chemins de même texte, casse, barres et barre finale ignorées.
fn meme_texte(a: &str, b: &str) -> bool {
    let normal = |texte: &str| texte.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    normal(a) == normal(b)
}

/// Racine de disque, dossiers du système et dossiers de l'utilisateur.
fn verifier_dossiers_du_systeme(final_: &CheminFinal) -> Result<(), String> {
    let refus = |dossier: &str| {
        texte_avec(
            "refus.suppression_cache.systeme",
            &[("chemin", final_.texte()), ("dossier", dossier)],
        )
    };
    let texte = final_.texte().trim_end_matches('\\');
    if texte.len() <= 2 || final_.chemin().parent().is_none() {
        return Err(refus(final_.texte()));
    }
    // Ni dedans, ni égal, ni contenant.
    for variable in [
        "SystemRoot",
        "windir",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
    ] {
        if let Some(dossier) = dossier_d_environnement(variable)
            && final_.rapport(&dossier).is_some()
        {
            return Err(refus(dossier.texte()));
        }
    }
    // Ni égal, ni contenant (un cache sous `%LOCALAPPDATA%\JLVI` reste permis).
    for variable in [
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "ProgramData",
        "PUBLIC",
        "TEMP",
        "TMP",
    ] {
        if let Some(dossier) = dossier_d_environnement(variable)
            && matches!(final_.rapport(&dossier), Some(Rapport::Egal | Rapport::Contient))
        {
            return Err(refus(dossier.texte()));
        }
    }
    Ok(())
}

fn dossier_d_environnement(variable: &str) -> Option<CheminFinal> {
    let valeur = std::env::var_os(variable).filter(|valeur| !valeur.is_empty())?;
    chemins::chemin_final_au_mieux(Path::new(&valeur)).ok()
}

fn refus_jonction(chemin: &str, cible: &str) -> String {
    texte_avec(
        "refus.suppression_cache.jonction",
        &[("chemin", chemin), ("chemin_final", cible)],
    )
}

fn erreur_lecture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.lecture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

fn erreur_suppression(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.ecriture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

/// Clés de `fr.json` employées par ce module.
pub const CLES_TEXTE: &[&str] = &[
    "refus.chemin_reseau",
    "refus.chemin_final_illisible",
    "refus.suppression_cache.pas_un_dossier",
    "refus.suppression_cache.jonction",
    "refus.suppression_cache.lien_interieur",
    "refus.suppression_cache.dossier_jlvi",
    "refus.suppression_cache.systeme",
    "refus.suppression_cache.trop_profond",
    "refus.suppression_cache.change",
    "shaders.cache.absent",
    "shaders.cache.partiel",
    "erreur.lecture",
    "erreur.ecriture",
];

#[cfg(test)]
mod tests;
