//! Copies des sauvegardes et instantanés (tâche T14, règles S1 et S8 du cahier des charges).
//!
//! Règle absolue : le lanceur ne joue jamais sur les vraies sauvegardes, seulement sur une copie. Ce module fait
//! ces copies, et ne fait que lire leur source :
//!
//! - [`importer_sauvegardes`] examine d'abord les conteneurs de sauvegarde de la source ([`crate::examen_sauvegardes`],
//!   repris de vodka 0.7.0, #886) : un conteneur que la couche ne pourrait pas ouvrir arrête l'import avant toute
//!   écriture, avec son nom. Il copie ensuite la source dans `<destination>.partiel`, vérifie la copie fichier par
//!   fichier (même liste, mêmes tailles, même SHA-256), relit l'empreinte de la source pour s'assurer qu'elle n'a pas
//!   bougé, examine de nouveau les conteneurs de la copie, puis renomme `.partiel` en `<destination>` en un seul coup.
//!   La source n'est ouverte qu'en lecture : elle n'est jamais déplacée, modifiée ni supprimée. Une copie arrêtée ou
//!   fausse laisse le dossier `.partiel` pour examen, et `<destination>` n'existe pas : aucun profil à moitié fait ;
//! - [`prendre_instantane`] copie de même la copie d'un profil vers
//!   `<racine>\copies-de-securite\<profil>-AAAAMMJJ-HHMMSS\`, et pose le marqueur `.jlvi-copie` avant le
//!   renommage : un instantané visible porte toujours son marqueur ;
//! - [`restaurer_instantane`] copie et vérifie l'instantané à côté de la copie en place, puis range la copie en
//!   place dans `copies-de-securite` comme instantané de l'état présent (marqué), et seulement alors met la copie
//!   restaurée à sa place : une restauration est toujours précédée d'un instantané, et rien n'est effacé ;
//! - [`supprimer_instantane`] est la seule fonction du module qui supprime (règle S8). Elle refuse tout dossier qui
//!   n'est pas directement dans `<racine>\copies-de-securite`, qui est un lien ou une jonction, qui contient un lien
//!   ou une jonction, ou qui ne porte pas le marqueur `.jlvi-copie`.
//!
//! Rien n'est jamais écrasé : un dossier de destination déjà présent donne une erreur. Les imports interrompus sont conservés à part. Les liens
//! symboliques et les jonctions rencontrés dans une arborescence sont refusés, jamais suivis. Un lien ou une jonction
//! à la place de `copies-de-securite` lui-même est refusé aussi ([`Erreur::DossierInstantanesLien`]) : rien n'y est
//! écrit, listé, restauré ni supprimé, car il mènerait ailleurs que sous la racine (dossier du jeu, vraies
//! sauvegardes…). Un fichier
//! `.jlvi-copie` à la racine d'une arborescence est une donnée de JLVI : il n'est jamais copié ni compté.
//!
//! L'horodatage des instantanés est donné par l'appelant ([`Horodatage`], heure locale), pour que ce module reste
//! sans dépendance au système. Le SHA-256 est calculé ici, en flux, avec la crate `sha2` ; il sera mis en commun
//! avec le module `empreintes` (T13) à l'intégration.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::ops::ControlFlow;
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::config;
use crate::examen_sauvegardes;
use crate::textes;

/// Nom du fichier marqueur posé à la racine de chaque instantané.
pub const MARQUEUR: &str = ".jlvi-copie";

/// Suffixe du dossier de travail d'une copie, renommé en un seul coup une fois la copie vérifiée.
pub const SUFFIXE_PARTIEL: &str = ".partiel";

/// Dossier des instantanés, directement sous la racine de JLVI.
pub const DOSSIER_INSTANTANES: &str = "copies-de-securite";

/// Taille du tampon de lecture, de copie et de calcul du SHA-256.
const TAILLE_TAMPON: usize = 64 * 1024;

/// Un renommage refusé parce qu'un fichier est encore ouvert (antivirus, indexation) est retenté.
const ESSAIS_RENOMMAGE: u32 = 20;
const PAUSE_RENOMMAGE: Duration = Duration::from_millis(50);

/// Rang maximal d'un instantané pris dans la même seconde (`-2`, `-3`… jusqu'à `-999`).
const RANG_MAX: u32 = 999;

// Codes d'erreur Windows dont le message système, dans la langue du PC, sert de `{detail}` aux textes.
const ERREUR_ACCES_REFUSE: i32 = 5;
const ERREUR_DONNEES_INVALIDES: i32 = 13;
const ERREUR_PARTAGE: i32 = 32;
const ERREUR_DEJA_EXISTANT: i32 = 183;
const ERREUR_ANNULEE: i32 = 1223;
const ERREUR_POINT_D_ANALYSE: i32 = 4395;

/// Erreur d'une opération sur les sauvegardes. [`Erreur::message`] donne le texte français à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Erreur {
    /// Lecture impossible (source, copie ou instantané) ; `detail` est le message système.
    Lecture { chemin: PathBuf, detail: String },
    /// Écriture impossible (dossier `.partiel`, marqueur, renommage) ; `detail` est le message système.
    Ecriture { chemin: PathBuf, detail: String },
    /// Le dossier existe déjà : rien n'est écrasé. C'est aussi le cas d'un `.partiel` laissé par un échec.
    DejaPresent { chemin: PathBuf },
    /// Un lien symbolique ou une jonction dans l'arborescence : refusé, jamais suivi.
    LienRefuse { chemin: PathBuf },
    /// La destination est dans la source (ou est la source) : la copie écrirait dans les sauvegardes lues.
    DansLaSource { chemin: PathBuf, source: PathBuf },
    /// Chemin refusé : relatif, avec `..`, lien, hors de la racine de JLVI ou dans `copies-de-securite`.
    CheminRefuse { chemin: PathBuf },
    /// La copie du profil n'existe pas.
    CopieAbsente { chemin: PathBuf },
    /// Ce n'est pas un instantané de ce profil : hors de `copies-de-securite`, lien, nom inattendu ou sans marqueur.
    InstantaneInvalide { chemin: PathBuf },
    /// Le nom du profil ne peut pas servir de nom de dossier.
    ProfilInvalide { profil: String },
    /// La copie diffère de la source (fichier en trop ou manquant, taille ou SHA-256) ; `chemin` est relatif.
    VerificationEchouee { chemin: PathBuf },
    /// La source a changé pendant la copie.
    SourceModifiee,
    /// La copie a été arrêtée par l'appelant (suivi d'avancement).
    Interrompue,
    /// Suppression refusée (règle S8).
    SuppressionRefusee { chemin: PathBuf },
    /// `<racine>\copies-de-securite` est un lien ou une jonction : il mènerait ailleurs que sous la racine.
    DossierInstantanesLien { chemin: PathBuf },
    /// Des conteneurs de sauvegarde que la couche ne pourrait pas ouvrir ([`examen_sauvegardes`]) : leurs noms, triés.
    ConteneursInutilisables { noms: Vec<String> },
}

impl Erreur {
    /// Texte français de l'erreur, pris dans `textes\fr.json`.
    pub fn message(&self) -> String {
        match self {
            Erreur::Lecture { chemin, detail } => avec_chemin("erreur.lecture", chemin, detail),
            Erreur::Ecriture { chemin, detail } => avec_chemin("erreur.ecriture", chemin, detail),
            Erreur::DejaPresent { chemin } => {
                avec_chemin("erreur.ecriture", chemin, &message_systeme(ERREUR_DEJA_EXISTANT))
            }
            Erreur::LienRefuse { chemin } => {
                avec_chemin("erreur.lecture", chemin, &message_systeme(ERREUR_POINT_D_ANALYSE))
            }
            Erreur::DansLaSource { chemin, source } => textes::texte_avec(
                "refus.dans_dossier_protege",
                &[("chemin_final", &affiche(chemin)), ("protege", &affiche(source))],
            ),
            Erreur::CheminRefuse { chemin } => {
                avec_chemin("erreur.ecriture", chemin, &message_systeme(ERREUR_ACCES_REFUSE))
            }
            Erreur::CopieAbsente { chemin } => {
                textes::texte_avec("refus.dossier_absent", &[("chemin", &affiche(chemin))])
            }
            Erreur::InstantaneInvalide { chemin } => {
                avec_chemin("erreur.lecture", chemin, &message_systeme(ERREUR_DONNEES_INVALIDES))
            }
            Erreur::ProfilInvalide { profil } => {
                let raison = textes::texte_avec("raison.champ_invalide", &[("champ", "nom"), ("valeur", profil)]);
                textes::texte_avec("refus.profil_invalide", &[("profil", profil), ("raison", &raison)])
            }
            Erreur::VerificationEchouee { chemin } => {
                textes::texte_avec("import.echec", &[("detail", &affiche(chemin))])
            }
            Erreur::SourceModifiee => textes::texte("import.source_modifiee"),
            Erreur::Interrompue => textes::texte_avec("import.echec", &[("detail", &message_systeme(ERREUR_ANNULEE))]),
            Erreur::SuppressionRefusee { chemin } => {
                textes::texte_avec("refus.suppression", &[("chemin", &affiche(chemin))])
            }
            Erreur::DossierInstantanesLien { chemin } => {
                textes::texte_avec("refus.lien_sous_racine", &[("chemin", &affiche(chemin))])
            }
            Erreur::ConteneursInutilisables { noms } => {
                textes::texte_avec("import.conteneurs_inutilisables", &[("liste", &noms.join(", "))])
            }
        }
    }
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for Erreur {}

/// Étape d'une copie, passée au suivi d'avancement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etape {
    /// Copie des fichiers vers le dossier `.partiel` (texte `import.copie`).
    Copie,
    /// Relecture de la copie : tailles et SHA-256 (texte `import.verification`).
    Verification,
}

/// Une entrée de l'empreinte d'une arborescence, avec son chemin relatif à la racine de l'arborescence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entree {
    Dossier {
        chemin: PathBuf,
    },
    Fichier {
        chemin: PathBuf,
        taille: u64,
        sha256: [u8; 32],
    },
}

/// Empreinte d'une arborescence : dossiers et fichiers triés par chemin, avec taille et SHA-256 de chaque fichier.
/// Le marqueur `.jlvi-copie` à la racine n'en fait pas partie.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Empreinte {
    pub entrees: Vec<Entree>,
}

impl Empreinte {
    /// Nombre de fichiers.
    pub fn fichiers(&self) -> u64 {
        self.entrees
            .iter()
            .filter(|e| matches!(e, Entree::Fichier { .. }))
            .count() as u64
    }

    /// Nombre de dossiers, la racine non comprise.
    pub fn dossiers(&self) -> u64 {
        self.entrees
            .iter()
            .filter(|e| matches!(e, Entree::Dossier { .. }))
            .count() as u64
    }

    /// Taille totale des fichiers, en octets.
    pub fn octets(&self) -> u64 {
        self.entrees
            .iter()
            .map(|e| match e {
                Entree::Fichier { taille, .. } => *taille,
                Entree::Dossier { .. } => 0,
            })
            .sum()
    }
}

/// Bilan d'une copie vérifiée.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RapportCopie {
    pub fichiers: u64,
    pub dossiers: u64,
    pub octets: u64,
}

/// Date et heure locales d'un instantané, données par l'appelant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Horodatage {
    annee: u16,
    mois: u8,
    jour: u8,
    heure: u8,
    minute: u8,
    seconde: u8,
}

impl Horodatage {
    /// Horodatage valide (année de 1970 à 9999, date du calendrier, heure de 00:00:00 à 23:59:59), sinon `None`.
    pub fn nouveau(annee: u16, mois: u8, jour: u8, heure: u8, minute: u8, seconde: u8) -> Option<Self> {
        let valide = (1970..=9999).contains(&annee)
            && (1..=12).contains(&mois)
            && jour >= 1
            && jour <= jours_du_mois(annee, mois)
            && heure < 24
            && minute < 60
            && seconde < 60;
        valide.then_some(Self {
            annee,
            mois,
            jour,
            heure,
            minute,
            seconde,
        })
    }

    /// Lit `AAAAMMJJ-HHMMSS`.
    pub fn depuis_texte(texte: &str) -> Option<Self> {
        let octets = texte.as_bytes();
        if octets.len() != 15 || octets[8] != b'-' {
            return None;
        }
        if !octets.iter().enumerate().all(|(i, o)| i == 8 || o.is_ascii_digit()) {
            return None;
        }
        let nombre = |debut: usize, fin: usize| texte[debut..fin].parse::<u16>().ok();
        Self::nouveau(
            nombre(0, 4)?,
            u8::try_from(nombre(4, 6)?).ok()?,
            u8::try_from(nombre(6, 8)?).ok()?,
            u8::try_from(nombre(9, 11)?).ok()?,
            u8::try_from(nombre(11, 13)?).ok()?,
            u8::try_from(nombre(13, 15)?).ok()?,
        )
    }

    /// Date au format JJ/MM/AAAA (paramètre `{date}` des textes).
    pub fn date_affichee(&self) -> String {
        format!("{:02}/{:02}/{:04}", self.jour, self.mois, self.annee)
    }

    /// Heure au format HH:MM (paramètre `{heure}` des textes).
    pub fn heure_affichee(&self) -> String {
        format!("{:02}:{:02}", self.heure, self.minute)
    }
}

impl fmt::Display for Horodatage {
    /// Format des noms de dossiers : `AAAAMMJJ-HHMMSS`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            self.annee, self.mois, self.jour, self.heure, self.minute, self.seconde
        )
    }
}

fn jours_du_mois(annee: u16, mois: u8) -> u8 {
    match mois {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (annee.is_multiple_of(4) && !annee.is_multiple_of(100)) || annee.is_multiple_of(400) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Un instantané : `<racine>\copies-de-securite\<profil>-AAAAMMJJ-HHMMSS[-rang]`, avec son marqueur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instantane {
    pub dossier: PathBuf,
    pub horodatage: Horodatage,
    /// 1 pour le premier instantané de la seconde, puis 2, 3… (suffixe `-2`, `-3`…).
    pub rang: u32,
}

/// Bilan d'une restauration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restauration {
    /// Instantané de l'état présent, pris juste avant la restauration.
    pub instantane_prealable: Instantane,
    /// Copie vérifiée de l'instantané restauré.
    pub copie: RapportCopie,
}

/// Chemin du dossier de travail d'une copie : `<destination>.partiel`.
pub fn chemin_partiel(destination: &Path) -> PathBuf {
    let propre: PathBuf = destination.components().collect();
    let mut nom = propre.into_os_string();
    nom.push(SUFFIXE_PARTIEL);
    PathBuf::from(nom)
}

/// Empreinte d'une arborescence (taille et SHA-256 de chaque fichier). Ne fait que lire, et refuse les liens et
/// les jonctions. Le marqueur `.jlvi-copie` à la racine est ignoré.
pub fn empreinte_arborescence(dossier: &Path) -> Result<Empreinte, Erreur> {
    let mut tampon = vec![0u8; TAILLE_TAMPON];
    let mut entrees = Vec::new();
    for element in lister(dossier)? {
        match element {
            Element::Dossier(chemin) => entrees.push(Entree::Dossier { chemin }),
            Element::Fichier(chemin, _) => {
                let (taille, sha256) = sha256_fichier(&dossier.join(&chemin), &mut tampon)?;
                entrees.push(Entree::Fichier { chemin, taille, sha256 });
            }
        }
    }
    Ok(Empreinte { entrees })
}

// The active import owns its counter. Callers can poll by destination without scanning the saves.
type Compteur = std::sync::Arc<std::sync::atomic::AtomicU64>;
static IMPORTS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<PathBuf, Compteur>>> =
    std::sync::LazyLock::new(Default::default);
thread_local! { static LOCAL: std::cell::RefCell<Option<Compteur>> = const { std::cell::RefCell::new(None) }; }
pub fn octets_traites(destination: &Path) -> Option<u64> {
    IMPORTS
        .lock()
        .ok()?
        .get(destination)
        .map(|v| v.load(std::sync::atomic::Ordering::Relaxed))
}
struct Activite(PathBuf, Option<Compteur>);
impl Activite {
    fn commencer(destination: &Path) -> Self {
        let valeur = Compteur::default();
        IMPORTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(destination.into(), valeur.clone());
        Self(destination.into(), LOCAL.replace(Some(valeur)))
    }
}
impl Drop for Activite {
    fn drop(&mut self) {
        LOCAL.replace(self.1.take());
        IMPORTS.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.0);
    }
}
fn octets_lus(n: usize) {
    LOCAL.with_borrow(|v| {
        if let Some(v) = v {
            v.fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        }
    });
}

/// Importe les sauvegardes par copie vérifiée : `source` → `<destination>.partiel` → `destination`.
///
/// Les conteneurs de sauvegarde de la source sont examinés avant toute écriture, et ceux de la copie avant son
/// renommage ([`examen_sauvegardes::examiner`]) : un conteneur que la couche ne pourrait pas ouvrir donne
/// [`Erreur::ConteneursInutilisables`] (repris de vodka 0.7.0, #886).
///
/// `suivi(étape, fait, total)` est appelé avant chaque fichier, puis une fois à la fin de chaque étape
/// (`fait == total`) ; il rend `ControlFlow::Break(())` pour arrêter. Après un arrêt ou un échec, `destination`
/// n'existe pas et le dossier `.partiel` est laissé pour examen : un nouvel import le met de côté sans écraser ses fichiers.
pub fn importer_sauvegardes<F>(source: &Path, destination: &Path, mut suivi: F) -> Result<RapportCopie, Erreur>
where
    F: FnMut(Etape, u64, u64) -> ControlFlow<()>,
{
    let destination: PathBuf = destination.components().collect();
    let source_resolue = canonique(source)?;
    let destination_resolue = chemin_resolu(&destination)?;
    if destination_resolue.starts_with(&source_resolue) {
        return Err(Erreur::DansLaSource {
            chemin: destination,
            source: source.to_path_buf(),
        });
    }
    let identite = Sha256::digest(destination_resolue.to_string_lossy().to_lowercase().as_bytes());
    let identite: String = identite.iter().map(|octet| format!("{octet:02x}")).collect();
    let _verrou = crate::verrou::VerrouPartie::prendre(&format!(r"Local\JLVI.Import.{identite}")).map_err(|e| {
        Erreur::Ecriture {
            chemin: destination.clone(),
            detail: match e {
                crate::verrou::ErreurVerrou::Pris => textes::texte("import.occupe"),
                _ => e.message(),
            },
        }
    })?;
    if existe(&destination) {
        return Err(Erreur::DejaPresent { chemin: destination });
    }
    let _activite = Activite::commencer(&destination);
    let partiel = chemin_partiel(&destination);
    verifier_conteneurs(source)?;
    if existe(&partiel) {
        // Never follow a link, move the source, or reuse any bytes of an interrupted copy.
        let meta = fs::symlink_metadata(&partiel).map_err(|e| lecture_impossible(&partiel, &e))?;
        #[cfg(windows)]
        let lien = {
            use std::os::windows::fs::MetadataExt;
            meta.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let lien = meta.is_symlink();
        if lien || !meta.is_dir() {
            return Err(Erreur::DejaPresent { chemin: partiel });
        }
        let ancien = canonique(&partiel)?;
        if source_resolue.starts_with(&ancien) || ancien.starts_with(&source_resolue) {
            return Err(Erreur::DansLaSource {
                chemin: partiel,
                source: source.to_path_buf(),
            });
        }
        let mut archive = None;
        for i in 1..=9999 {
            let mut nom = partiel.as_os_str().to_owned();
            nom.push(format!("-{i}"));
            let candidat = PathBuf::from(nom);
            if !existe(&candidat) {
                archive = Some(candidat);
                break;
            }
        }
        let archive = archive.ok_or_else(|| Erreur::DejaPresent {
            chemin: partiel.clone(),
        })?;
        renommer(&partiel, &archive)?;
    }
    let rapport = copier_verifie(source, &partiel, &mut suivi)?;
    // La copie est identique à la source relue pendant la copie ; elle est examinée de nouveau, au cas où la source
    // aurait changé entre le premier examen et la copie.
    verifier_conteneurs(&partiel)?;
    renommer(&partiel, &destination)?;
    Ok(rapport)
}

/// Refus si un conteneur de sauvegarde de `dossier` est inutilisable ([`examen_sauvegardes::examiner`]).
fn verifier_conteneurs(dossier: &Path) -> Result<(), Erreur> {
    let examen = examen_sauvegardes::examiner(dossier).map_err(|e| lecture_impossible(dossier, &e))?;
    if examen.inutilisables.is_empty() {
        Ok(())
    } else {
        Err(Erreur::ConteneursInutilisables {
            noms: examen.inutilisables,
        })
    }
}

/// Prend un instantané de la copie d'un profil dans `<racine>\copies-de-securite\<profil>-<horodatage>`.
///
/// La copie doit être un vrai dossier sous la racine, hors de `copies-de-securite`. L'instantané est copié et
/// vérifié dans un dossier `.partiel`, marqué, puis renommé.
pub fn prendre_instantane(
    racine: &Path,
    profil: &str,
    copie: &Path,
    horodatage: Horodatage,
) -> Result<Instantane, Erreur> {
    verifier_profil(profil)?;
    let dossier = dossier_des_instantanes(racine)?;
    verifier_copie(racine, copie)?;
    fs::create_dir_all(&dossier).map_err(|e| ecriture(&dossier, &e))?;
    let (final_, rang) = nom_libre(&dossier, profil, horodatage)?;
    let partiel = chemin_partiel(&final_);
    copier_verifie(copie, &partiel, &mut |_, _, _| ControlFlow::Continue(()))?;
    ecrire_marqueur(&partiel, profil, horodatage)?;
    renommer(&partiel, &final_)?;
    Ok(Instantane {
        dossier: final_,
        horodatage,
        rang,
    })
}

/// Instantanés d'un profil, du plus ancien au plus récent. Seuls comptent les vrais dossiers marqués dont le nom
/// est `<profil>-AAAAMMJJ-HHMMSS[-rang]`.
pub fn lister_instantanes(racine: &Path, profil: &str) -> Result<Vec<Instantane>, Erreur> {
    verifier_profil(profil)?;
    let dossier = dossier_des_instantanes(racine)?;
    let lecture = match fs::read_dir(&dossier) {
        Ok(lecture) => lecture,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(lecture_impossible(&dossier, &e)),
    };
    let mut instantanes = Vec::new();
    for entree in lecture {
        let entree = entree.map_err(|e| lecture_impossible(&dossier, &e))?;
        let genre = entree.file_type().map_err(|e| lecture_impossible(&entree.path(), &e))?;
        if genre.is_symlink() || !genre.is_dir() {
            continue;
        }
        let nom = entree.file_name();
        let Some((horodatage, rang)) = nom.to_str().and_then(|nom| analyser_nom(nom, profil)) else {
            continue;
        };
        let chemin = entree.path();
        if porte_marqueur(&chemin) {
            instantanes.push(Instantane {
                dossier: chemin,
                horodatage,
                rang,
            });
        }
    }
    instantanes.sort_by_key(|i| (i.horodatage, i.rang));
    Ok(instantanes)
}

/// Restaure un instantané du profil dans sa copie, toujours précédé d'un instantané de l'état présent.
///
/// 1. L'instantané est copié et vérifié dans `<copie>.partiel` ; la copie en place n'est pas touchée.
/// 2. La copie en place est renommée en `<racine>\copies-de-securite\<profil>-<horodatage>`, puis marquée :
///    c'est l'instantané préalable, rien n'est effacé.
/// 3. `<copie>.partiel` est renommé en `<copie>`.
///
/// Si l'étape 2 ou 3 échoue, la copie d'avant est remise à sa place.
pub fn restaurer_instantane(
    racine: &Path,
    profil: &str,
    copie: &Path,
    instantane: &Path,
    horodatage: Horodatage,
) -> Result<Restauration, Erreur> {
    verifier_profil(profil)?;
    let dossier = dossier_des_instantanes(racine)?;
    let copie: PathBuf = copie.components().collect();
    verifier_copie(racine, &copie)?;
    verifier_instantane(racine, profil, instantane)?;

    let partiel = chemin_partiel(&copie);
    let rapport = copier_verifie(instantane, &partiel, &mut |_, _, _| ControlFlow::Continue(()))?;

    let (prealable, rang) = nom_libre(&dossier, profil, horodatage)?;
    renommer(&copie, &prealable)?;
    if let Err(erreur) = ecrire_marqueur(&prealable, profil, horodatage) {
        // Le retour en arrière est tenté ; l'erreur d'origine reste celle qui est rendue.
        let _ = renommer(&prealable, &copie);
        return Err(erreur);
    }
    if let Err(erreur) = renommer(&partiel, &copie) {
        // La copie d'avant reprend sa place, avec son marqueur, qui est ignoré hors de copies-de-securite.
        let _ = renommer(&prealable, &copie);
        return Err(erreur);
    }
    Ok(Restauration {
        instantane_prealable: Instantane {
            dossier: prealable,
            horodatage,
            rang,
        },
        copie: rapport,
    })
}

/// Supprime un instantané : la seule suppression du module (règle S8).
///
/// Refus, sans rien toucher, si le dossier n'est pas directement dans `<racine>\copies-de-securite` (chemins
/// finaux), s'il est un lien ou une jonction, s'il en contient un, ou s'il ne porte pas le marqueur `.jlvi-copie`.
pub fn supprimer_instantane(racine: &Path, instantane: &Path) -> Result<(), Erreur> {
    let refus = || Erreur::SuppressionRefusee {
        chemin: instantane.to_path_buf(),
    };
    let Ok(meta) = fs::symlink_metadata(instantane) else {
        return Err(refus());
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(refus());
    }
    if !dans_dossier_instantanes(racine, instantane).unwrap_or(false) || !porte_marqueur(instantane) {
        return Err(refus());
    }
    match lister(instantane) {
        Ok(_) => {}
        Err(Erreur::LienRefuse { .. }) => return Err(refus()),
        Err(autre) => return Err(autre),
    }
    fs::remove_dir_all(instantane).map_err(|e| ecriture(instantane, &e))
}

// ---------------------------------------------------------------------------------------------------------------
// Copie vérifiée
// ---------------------------------------------------------------------------------------------------------------

/// Copie `source` dans le dossier neuf `partiel`, vérifie la copie, et vérifie que la source n'a pas bougé.
fn copier_verifie(
    source: &Path,
    partiel: &Path,
    suivi: &mut dyn FnMut(Etape, u64, u64) -> ControlFlow<()>,
) -> Result<RapportCopie, Erreur> {
    let avant = empreinte_arborescence(source)?;
    let total = avant.fichiers();
    let rapport = RapportCopie {
        fichiers: total,
        dossiers: avant.dossiers(),
        octets: avant.octets(),
    };
    creer_dossier_neuf(partiel)?;
    let mut tampon = vec![0u8; TAILLE_TAMPON];

    let mut fait = 0;
    for entree in &avant.entrees {
        match entree {
            Entree::Dossier { chemin } => {
                let dossier = partiel.join(chemin);
                fs::create_dir(&dossier).map_err(|e| ecriture(&dossier, &e))?;
            }
            Entree::Fichier { chemin, taille, sha256 } => {
                if suivi(Etape::Copie, fait, total).is_break() {
                    return Err(Erreur::Interrompue);
                }
                let copie = copier_fichier(&source.join(chemin), &partiel.join(chemin), &mut tampon)?;
                if copie != (*taille, *sha256) {
                    return Err(Erreur::SourceModifiee);
                }
                fait += 1;
            }
        }
    }
    if suivi(Etape::Copie, fait, total).is_break() {
        return Err(Erreur::Interrompue);
    }

    // Vérification : même liste de dossiers et de fichiers, mêmes tailles, puis SHA-256 fichier par fichier.
    let liste = lister(partiel)?;
    if let Some(chemin) = premier_ecart(&avant, &liste) {
        return Err(Erreur::VerificationEchouee { chemin });
    }
    let mut fait = 0;
    for entree in &avant.entrees {
        if let Entree::Fichier { chemin, taille, sha256 } = entree {
            if suivi(Etape::Verification, fait, total).is_break() {
                return Err(Erreur::Interrompue);
            }
            if sha256_fichier(&partiel.join(chemin), &mut tampon)? != (*taille, *sha256) {
                return Err(Erreur::VerificationEchouee { chemin: chemin.clone() });
            }
            fait += 1;
        }
    }
    if suivi(Etape::Verification, fait, total).is_break() {
        return Err(Erreur::Interrompue);
    }

    // La source n'a pas bougé pendant la copie : même empreinte qu'au début.
    if empreinte_arborescence(source)? != avant {
        return Err(Erreur::SourceModifiee);
    }
    Ok(rapport)
}

/// Premier chemin où la liste de la copie diffère de l'empreinte de la source (genre, chemin ou taille).
fn premier_ecart(avant: &Empreinte, liste: &[Element]) -> Option<PathBuf> {
    for (i, entree) in avant.entrees.iter().enumerate() {
        let attendu = match entree {
            Entree::Dossier { chemin } => Element::Dossier(chemin.clone()),
            Entree::Fichier { chemin, taille, .. } => Element::Fichier(chemin.clone(), *taille),
        };
        match liste.get(i) {
            Some(trouve) if *trouve == attendu => {}
            Some(trouve) => return Some(trouve.chemin().min(attendu.chemin()).to_path_buf()),
            None => return Some(attendu.chemin().to_path_buf()),
        }
    }
    liste
        .get(avant.entrees.len())
        .map(|en_trop| en_trop.chemin().to_path_buf())
}

/// Copie un fichier dans un fichier neuf, en calculant son SHA-256 au passage ; garde sa date de modification.
fn copier_fichier(source: &Path, cible: &Path, tampon: &mut [u8]) -> Result<(u64, [u8; 32]), Erreur> {
    let mut entree = File::open(source).map_err(|e| lecture_impossible(source, &e))?;
    let date = entree
        .metadata()
        .and_then(|m| m.modified())
        .map_err(|e| lecture_impossible(source, &e))?;
    let mut sortie = File::create_new(cible).map_err(|e| ecriture(cible, &e))?;
    let mut calcul = Sha256::new();
    let mut taille = 0u64;
    loop {
        let lus = match entree.read(tampon) {
            Ok(0) => break,
            Ok(lus) => lus,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(lecture_impossible(source, &e)),
        };
        octets_lus(lus);
        calcul.update(&tampon[..lus]);
        sortie.write_all(&tampon[..lus]).map_err(|e| ecriture(cible, &e))?;
        taille += lus as u64;
    }
    sortie.set_modified(date).map_err(|e| ecriture(cible, &e))?;
    sortie.sync_all().map_err(|e| ecriture(cible, &e))?;
    Ok((taille, en_tableau(&calcul.finalize())))
}

/// Taille et SHA-256 d'un fichier, lu en flux.
fn sha256_fichier(chemin: &Path, tampon: &mut [u8]) -> Result<(u64, [u8; 32]), Erreur> {
    let mut fichier = File::open(chemin).map_err(|e| lecture_impossible(chemin, &e))?;
    let mut calcul = Sha256::new();
    let mut taille = 0u64;
    loop {
        let lus = match fichier.read(tampon) {
            Ok(0) => break,
            Ok(lus) => lus,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(lecture_impossible(chemin, &e)),
        };
        octets_lus(lus);
        calcul.update(&tampon[..lus]);
        taille += lus as u64;
    }
    Ok((taille, en_tableau(&calcul.finalize())))
}

fn en_tableau(resultat: &[u8]) -> [u8; 32] {
    let mut tableau = [0u8; 32];
    tableau.copy_from_slice(resultat);
    tableau
}

// ---------------------------------------------------------------------------------------------------------------
// Parcours d'une arborescence
// ---------------------------------------------------------------------------------------------------------------

/// Un élément d'une arborescence, sans empreinte : chemin relatif, et taille pour un fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Element {
    Dossier(PathBuf),
    Fichier(PathBuf, u64),
}

impl Element {
    fn chemin(&self) -> &Path {
        match self {
            Element::Dossier(chemin) | Element::Fichier(chemin, _) => chemin,
        }
    }
}

/// Liste triée de l'arborescence ; un dossier vient avant son contenu. Refuse les liens et les jonctions.
fn lister(racine: &Path) -> Result<Vec<Element>, Erreur> {
    let mut elements = Vec::new();
    parcourir(racine, Path::new(""), &mut elements)?;
    elements.sort_by(|a, b| a.chemin().cmp(b.chemin()));
    Ok(elements)
}

fn parcourir(racine: &Path, relatif: &Path, elements: &mut Vec<Element>) -> Result<(), Erreur> {
    let dossier = racine.join(relatif);
    let lecture = fs::read_dir(&dossier).map_err(|e| lecture_impossible(&dossier, &e))?;
    for entree in lecture {
        let entree = entree.map_err(|e| lecture_impossible(&dossier, &e))?;
        let nom = entree.file_name();
        if relatif.as_os_str().is_empty() && est_marqueur(&nom) {
            continue;
        }
        let chemin = entree.path();
        let genre = entree.file_type().map_err(|e| lecture_impossible(&chemin, &e))?;
        let enfant = relatif.join(&nom);
        if genre.is_symlink() {
            return Err(Erreur::LienRefuse { chemin });
        } else if genre.is_dir() {
            elements.push(Element::Dossier(enfant.clone()));
            parcourir(racine, &enfant, elements)?;
        } else if genre.is_file() {
            let taille = entree.metadata().map_err(|e| lecture_impossible(&chemin, &e))?.len();
            elements.push(Element::Fichier(enfant, taille));
        } else {
            return Err(Erreur::LienRefuse { chemin });
        }
    }
    Ok(())
}

/// Le nom est celui du marqueur (Windows ne distingue pas les majuscules dans les noms de fichiers).
fn est_marqueur(nom: &OsStr) -> bool {
    nom.to_str().is_some_and(|nom| nom.eq_ignore_ascii_case(MARQUEUR))
}

// ---------------------------------------------------------------------------------------------------------------
// Contrôles des chemins
// ---------------------------------------------------------------------------------------------------------------

/// Le nom du profil peut servir de nom de dossier : même règle que le champ `nom` d'un profil
/// ([`config::est_nom_de_profil`] : lettres sans accent, chiffres, `-` et `_`, 32 caractères au plus, aucun nom réservé
/// de Windows comme CON, NUL ou COM1).
fn verifier_profil(profil: &str) -> Result<(), Erreur> {
    if config::est_nom_de_profil(profil) {
        Ok(())
    } else {
        Err(Erreur::ProfilInvalide {
            profil: profil.to_string(),
        })
    }
}

/// `<racine>\copies-de-securite`, refusé s'il est un lien ou une jonction : il mènerait ailleurs que sous la racine
/// (dossier du jeu, vraies sauvegardes…), et des instantanés y seraient écrits, listés ou supprimés.
fn dossier_des_instantanes(racine: &Path) -> Result<PathBuf, Erreur> {
    let dossier = racine.join(DOSSIER_INSTANTANES);
    match fs::symlink_metadata(&dossier) {
        Ok(infos) if infos.file_type().is_symlink() => Err(Erreur::DossierInstantanesLien { chemin: dossier }),
        _ => Ok(dossier),
    }
}

/// La copie d'un profil est un vrai dossier, strictement sous la racine, hors de `copies-de-securite`.
fn verifier_copie(racine: &Path, copie: &Path) -> Result<(), Erreur> {
    let refus = || Erreur::CheminRefuse {
        chemin: copie.to_path_buf(),
    };
    let racine_resolue = canonique(racine)?;
    let meta = match fs::symlink_metadata(copie) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(Erreur::CopieAbsente {
                chemin: copie.to_path_buf(),
            });
        }
        Err(e) => return Err(lecture_impossible(copie, &e)),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(refus());
    }
    let copie_resolue = canonique(copie)?;
    let instantanes = racine.join(DOSSIER_INSTANTANES);
    let instantanes_resolu = if existe(&instantanes) {
        canonique(&instantanes)?
    } else {
        racine_resolue.join(DOSSIER_INSTANTANES)
    };
    if copie_resolue == racine_resolue
        || !copie_resolue.starts_with(&racine_resolue)
        || copie_resolue.starts_with(&instantanes_resolu)
        || instantanes_resolu.starts_with(&copie_resolue)
    {
        return Err(refus());
    }
    Ok(())
}

/// C'est un instantané de ce profil : vrai dossier, directement dans `copies-de-securite`, nom attendu, marqué.
fn verifier_instantane(racine: &Path, profil: &str, instantane: &Path) -> Result<(), Erreur> {
    let invalide = || Erreur::InstantaneInvalide {
        chemin: instantane.to_path_buf(),
    };
    let meta = fs::symlink_metadata(instantane).map_err(|e| lecture_impossible(instantane, &e))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(invalide());
    }
    let nom_attendu = instantane
        .file_name()
        .and_then(OsStr::to_str)
        .and_then(|nom| analyser_nom(nom, profil))
        .is_some();
    if !nom_attendu || !dans_dossier_instantanes(racine, instantane)? || !porte_marqueur(instantane) {
        return Err(invalide());
    }
    Ok(())
}

/// Le chemin est directement dans `<racine>\copies-de-securite`, en chemins finaux. Un `copies-de-securite` qui est
/// lui-même un lien ou une jonction est refusé ([`dossier_des_instantanes`]).
fn dans_dossier_instantanes(racine: &Path, chemin: &Path) -> Result<bool, Erreur> {
    let dossier = dossier_des_instantanes(racine)?;
    let dossier_resolu = match fs::canonicalize(&dossier) {
        Ok(resolu) => resolu,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(lecture_impossible(&dossier, &e)),
    };
    let chemin_resolu = canonique(chemin)?;
    Ok(chemin_resolu.parent() == Some(dossier_resolu.as_path()))
}

/// Le dossier porte le marqueur : un vrai fichier `.jlvi-copie` à sa racine.
fn porte_marqueur(dossier: &Path) -> bool {
    fs::symlink_metadata(dossier.join(MARQUEUR)).is_ok_and(|meta| meta.is_file())
}

/// Lit `<profil>-AAAAMMJJ-HHMMSS[-rang]` ; le rang vaut 1 sans suffixe, et le suffixe va de 2 à 999.
fn analyser_nom(nom: &str, profil: &str) -> Option<(Horodatage, u32)> {
    let reste = nom.strip_prefix(profil)?.strip_prefix('-')?;
    let horodatage = Horodatage::depuis_texte(reste.get(..15)?)?;
    let suite = reste.get(15..)?;
    if suite.is_empty() {
        return Some((horodatage, 1));
    }
    let chiffres = suite.strip_prefix('-')?;
    if chiffres.is_empty() || chiffres.len() > 3 || chiffres.starts_with('0') {
        return None;
    }
    if !chiffres.bytes().all(|o| o.is_ascii_digit()) {
        return None;
    }
    let rang: u32 = chiffres.parse().ok()?;
    (rang >= 2).then_some((horodatage, rang))
}

fn nom_instantane(profil: &str, horodatage: Horodatage, rang: u32) -> String {
    if rang <= 1 {
        format!("{profil}-{horodatage}")
    } else {
        format!("{profil}-{horodatage}-{rang}")
    }
}

/// Premier nom libre (ni le dossier ni son `.partiel` n'existent) pour un instantané de cette seconde.
fn nom_libre(dossier: &Path, profil: &str, horodatage: Horodatage) -> Result<(PathBuf, u32), Erreur> {
    for rang in 1..=RANG_MAX {
        let chemin = dossier.join(nom_instantane(profil, horodatage, rang));
        if !existe(&chemin) && !existe(&chemin_partiel(&chemin)) {
            return Ok((chemin, rang));
        }
    }
    Err(Erreur::DejaPresent {
        chemin: dossier.join(nom_instantane(profil, horodatage, 1)),
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Petites opérations sur le disque
// ---------------------------------------------------------------------------------------------------------------

/// Le chemin existe, ou on ne peut pas savoir qu'il n'existe pas (prudence : on n'écrase jamais).
fn existe(chemin: &Path) -> bool {
    match fs::symlink_metadata(chemin) {
        Ok(_) => true,
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}

/// Chemin final d'un chemin existant (jonctions suivies).
fn canonique(chemin: &Path) -> Result<PathBuf, Erreur> {
    fs::canonicalize(chemin).map_err(|e| lecture_impossible(chemin, &e))
}

/// Chemin final d'un chemin absolu qui n'existe peut-être pas encore : son plus proche parent existant est résolu,
/// puis la suite est ajoutée. Refuse un chemin relatif ou qui contient `..`.
fn chemin_resolu(chemin: &Path) -> Result<PathBuf, Erreur> {
    let a_des_points = chemin
        .components()
        .any(|c| matches!(c, Component::CurDir | Component::ParentDir));
    if !chemin.is_absolute() || a_des_points {
        return Err(Erreur::CheminRefuse {
            chemin: chemin.to_path_buf(),
        });
    }
    let mut existant = chemin;
    let mut suite = Vec::new();
    loop {
        match fs::canonicalize(existant) {
            Ok(mut resolu) => {
                resolu.extend(suite.iter().rev());
                return Ok(resolu);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => match (existant.parent(), existant.file_name()) {
                (Some(parent), Some(nom)) => {
                    suite.push(nom.to_os_string());
                    existant = parent;
                }
                _ => return Err(lecture_impossible(chemin, &e)),
            },
            Err(e) => return Err(lecture_impossible(existant, &e)),
        }
    }
}

/// Crée un dossier qui n'existait pas (ses parents sont créés au besoin) ; refuse s'il existe déjà.
fn creer_dossier_neuf(chemin: &Path) -> Result<(), Erreur> {
    if existe(chemin) {
        return Err(Erreur::DejaPresent {
            chemin: chemin.to_path_buf(),
        });
    }
    if let Some(parent) = chemin.parent() {
        fs::create_dir_all(parent).map_err(|e| ecriture(parent, &e))?;
    }
    fs::create_dir(chemin).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => Erreur::DejaPresent {
            chemin: chemin.to_path_buf(),
        },
        _ => ecriture(chemin, &e),
    })
}

/// Renomme en un seul coup, sans jamais écraser ; retente un court moment si un fichier est encore ouvert.
fn renommer(de: &Path, vers: &Path) -> Result<(), Erreur> {
    if existe(vers) {
        return Err(Erreur::DejaPresent {
            chemin: vers.to_path_buf(),
        });
    }
    let mut essai = 1;
    loop {
        match fs::rename(de, vers) {
            Ok(()) => return Ok(()),
            Err(e)
                if essai < ESSAIS_RENOMMAGE
                    && matches!(e.raw_os_error(), Some(ERREUR_ACCES_REFUSE | ERREUR_PARTAGE))
                    && !existe(vers) =>
            {
                essai += 1;
                thread::sleep(PAUSE_RENOMMAGE);
            }
            Err(e) => return Err(ecriture(vers, &e)),
        }
    }
}

/// Pose le marqueur `.jlvi-copie` (une petite fiche : version de JLVI, profil, horodatage).
fn ecrire_marqueur(dossier: &Path, profil: &str, horodatage: Horodatage) -> Result<(), Erreur> {
    let chemin = dossier.join(MARQUEUR);
    let contenu = format!("JLVI {}\nprofil={profil}\nhorodatage={horodatage}\n", crate::VERSION);
    let mut fichier = File::create(&chemin).map_err(|e| ecriture(&chemin, &e))?;
    fichier
        .write_all(contenu.as_bytes())
        .map_err(|e| ecriture(&chemin, &e))?;
    fichier.sync_all().map_err(|e| ecriture(&chemin, &e))
}

// ---------------------------------------------------------------------------------------------------------------
// Textes
// ---------------------------------------------------------------------------------------------------------------

fn lecture_impossible(chemin: &Path, erreur: &io::Error) -> Erreur {
    Erreur::Lecture {
        chemin: chemin.to_path_buf(),
        detail: detail_systeme(erreur),
    }
}

fn ecriture(chemin: &Path, erreur: &io::Error) -> Erreur {
    Erreur::Ecriture {
        chemin: chemin.to_path_buf(),
        detail: detail_systeme(erreur),
    }
}

fn avec_chemin(cle: &str, chemin: &Path, detail: &str) -> String {
    textes::texte_avec(cle, &[("chemin", &affiche(chemin)), ("detail", detail)])
}

/// Chemin à afficher, sans le préfixe `\\?\` des chemins finaux.
fn affiche(chemin: &Path) -> String {
    let texte = chemin.display().to_string();
    match texte.strip_prefix(r"\\?\UNC\") {
        Some(reste) => format!(r"\\{reste}"),
        None => texte.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(texte),
    }
}

/// Message système d'un code d'erreur Windows, dans la langue du PC.
fn message_systeme(code: i32) -> String {
    detail_systeme(&io::Error::from_raw_os_error(code))
}

/// Message d'une erreur d'entrée-sortie, tel quel, sans « (os error N) » ni point final.
fn detail_systeme(erreur: &io::Error) -> String {
    let texte = erreur.to_string();
    let texte = match texte.rfind(" (os error ") {
        Some(position) => &texte[..position],
        None => texte.as_str(),
    };
    texte
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::SystemTime;

    /// Dossier temporaire propre à un test, sous `%TEMP%`, retiré à la fin du test.
    struct DossierTemp(PathBuf);

    impl DossierTemp {
        fn nouveau(nom: &str) -> Self {
            static COMPTEUR: AtomicU32 = AtomicU32::new(0);
            let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
            let chemin = std::env::temp_dir().join(format!("jlvi-t14-{}-{rang}-{nom}", std::process::id()));
            assert!(chemin.starts_with(std::env::temp_dir()));
            fs::create_dir_all(&chemin).unwrap();
            Self(chemin)
        }

        fn chemin(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for DossierTemp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn ecrire(chemin: &Path, contenu: &[u8]) {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, contenu).unwrap();
    }

    fn octets_pseudo_aleatoires(nombre: usize, graine: u32) -> Vec<u8> {
        let mut etat = graine;
        (0..nombre)
            .map(|_| {
                etat = etat.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (etat >> 16) as u8
            })
            .collect()
    }

    /// Fausses sauvegardes : sous-dossiers, dossier vide, fichier vide, fichier plus grand que le tampon, accents.
    fn fausse_source(dossier: &Path) {
        ecrire(
            &dossier.join("7952987A").join("profile.sav"),
            &octets_pseudo_aleatoires(1000, 1),
        );
        ecrire(
            &dossier.join("7952987A").join("slot1.sav"),
            &octets_pseudo_aleatoires(200_000, 2),
        );
        ecrire(&dossier.join("7952987A").join("vide.sav"), b"");
        ecrire(
            &dossier.join("7952987A").join("sous dossier é").join("données.bin"),
            b"\x00\x01\x02",
        );
        ecrire(
            &dossier.join("settings.ini"),
            b"\xef\xbb\xbf[general]\r\nupscaler_mode=dlss\r\n",
        );
        fs::create_dir_all(dossier.join("dossier vide")).unwrap();
    }

    /// Chemin relatif, dossier ou non, taille, date de modification, lecture seule.
    type EtatEntree = (PathBuf, bool, u64, SystemTime, bool);

    /// État disque d'une arborescence, racine comprise : dates de modification et attribut lecture seule compris.
    fn etat_disque(dossier: &Path) -> Vec<EtatEntree> {
        fn parcourir(racine: &Path, chemin: &Path, sortie: &mut Vec<EtatEntree>) {
            let meta = fs::symlink_metadata(chemin).unwrap();
            let relatif = chemin.strip_prefix(racine).unwrap().to_path_buf();
            sortie.push((
                relatif,
                meta.is_dir(),
                meta.len(),
                meta.modified().unwrap(),
                meta.permissions().readonly(),
            ));
            if meta.is_dir() {
                for entree in fs::read_dir(chemin).unwrap() {
                    parcourir(racine, &entree.unwrap().path(), sortie);
                }
            }
        }
        let mut sortie = Vec::new();
        parcourir(dossier, dossier, &mut sortie);
        sortie.sort_by(|a, b| a.0.cmp(&b.0));
        sortie
    }

    fn continuer(_: Etape, _: u64, _: u64) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn horodatage(texte: &str) -> Horodatage {
        Horodatage::depuis_texte(texte).unwrap()
    }

    fn hex(octets: &[u8; 32]) -> String {
        octets.iter().map(|o| format!("{o:02x}")).collect()
    }

    #[test]
    fn sha256_vecteurs_connus() {
        let temp = DossierTemp::nouveau("vecteurs");
        let mut tampon = vec![0u8; TAILLE_TAMPON];
        let vecteurs: [(&[u8], &str); 2] = [
            (b"", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            (
                b"abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
        ];
        for (i, (contenu, attendu)) in vecteurs.iter().enumerate() {
            let chemin = temp.chemin().join(format!("v{i}"));
            ecrire(&chemin, contenu);
            let (taille, sha) = sha256_fichier(&chemin, &mut tampon).unwrap();
            assert_eq!(taille, contenu.len() as u64);
            assert_eq!(hex(&sha), *attendu);
        }
        // Un million de « a » : lu en plusieurs tampons.
        let chemin = temp.chemin().join("million");
        ecrire(&chemin, &vec![b'a'; 1_000_000]);
        let (_, sha) = sha256_fichier(&chemin, &mut tampon).unwrap();
        assert_eq!(
            hex(&sha),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn import_laisse_la_source_intacte_et_copie_tout() {
        let temp = DossierTemp::nouveau("import");
        let source = temp.chemin().join("vraies sauvegardes");
        fausse_source(&source);
        let destination = temp.chemin().join("racine").join("donnees").join("G7");

        let empreinte_avant = empreinte_arborescence(&source).unwrap();
        let disque_avant = etat_disque(&source);
        let mut appels = Vec::new();
        let rapport = importer_sauvegardes(&source, &destination, |etape, fait, total| {
            appels.push((etape, fait, total));
            ControlFlow::Continue(())
        })
        .unwrap();

        // Source inchangée : même empreinte (tailles, SHA-256) et mêmes dates, rien d'ajouté ni de retiré.
        assert_eq!(empreinte_arborescence(&source).unwrap(), empreinte_avant);
        assert_eq!(etat_disque(&source), disque_avant);

        // Copie complète et identique, renommée : plus de dossier .partiel.
        assert_eq!(empreinte_arborescence(&destination).unwrap(), empreinte_avant);
        assert!(!chemin_partiel(&destination).exists());
        assert_eq!(
            rapport,
            RapportCopie {
                fichiers: 5,
                dossiers: 3,
                octets: empreinte_avant.octets()
            }
        );
        assert!(destination.join("dossier vide").is_dir());

        // Suivi : chaque fichier puis la fin, pour chaque étape.
        assert_eq!(appels.len(), 12);
        assert_eq!(appels[0], (Etape::Copie, 0, 5));
        assert_eq!(appels[5], (Etape::Copie, 5, 5));
        assert_eq!(appels[11], (Etape::Verification, 5, 5));
    }

    #[test]
    fn import_concurrent_et_source_dans_partiel_refuses() {
        let temp = DossierTemp::nouveau("double-import");
        let source = temp.chemin().join("source");
        fausse_source(&source);
        let cible = temp.chemin().join("JLVI");
        let partiel = chemin_partiel(&cible);
        let mut tentative = false;
        importer_sauvegardes(&source, &cible, |etape, _, _| {
            if etape == Etape::Copie && !tentative {
                tentative = true;
                assert!(importer_sauvegardes(&source, &cible, continuer).is_err());
                assert!(partiel.exists());
            }
            ControlFlow::Continue(())
        })
        .unwrap();
        assert!(tentative && cible.is_dir());
        let autre = temp.chemin().join("autre");
        let dedans = chemin_partiel(&autre).join("source");
        fausse_source(&dedans);
        assert!(importer_sauvegardes(&dedans, &autre, continuer).is_err());
        assert!(dedans.is_dir());
        let dernier = temp.chemin().join("fichier");
        fs::write(chemin_partiel(&dernier), b"garder").unwrap();
        assert!(importer_sauvegardes(&source, &dernier, continuer).is_err());
        assert_eq!(fs::read(chemin_partiel(&dernier)).unwrap(), b"garder");
    }

    #[test]
    fn import_interrompu_ne_laisse_aucun_profil_a_moitie_fait() {
        let temp = DossierTemp::nouveau("interrompu");
        let source = temp.chemin().join("source");
        fausse_source(&source);
        let destination = temp.chemin().join("donnees").join("G7");
        let empreinte_avant = empreinte_arborescence(&source).unwrap();
        let disque_avant = etat_disque(&source);

        // Arrêt au milieu de la copie : deux fichiers sur cinq copiés.
        let resultat = importer_sauvegardes(&source, &destination, |etape, fait, _| {
            if etape == Etape::Copie && fait == 2 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        assert_eq!(resultat, Err(Erreur::Interrompue));
        assert!(!destination.exists(), "aucun profil à moitié fait");
        let partiel = chemin_partiel(&destination);
        assert!(partiel.is_dir(), "le dossier .partiel est laissé pour examen");
        assert_eq!(empreinte_arborescence(&source).unwrap(), empreinte_avant);
        assert_eq!(etat_disque(&source), disque_avant);

        let avant = empreinte_arborescence(&partiel).unwrap();
        let premier = destination.with_file_name("G7.partiel-1");
        fs::create_dir(&premier).unwrap();
        fs::write(premier.join("temoin"), b"conserver").unwrap();
        importer_sauvegardes(&source, &destination, continuer).unwrap();
        assert_eq!(fs::read(premier.join("temoin")).unwrap(), b"conserver");
        assert_eq!(
            empreinte_arborescence(&destination.with_file_name("G7.partiel-2")).unwrap(),
            avant
        );
        assert!(!partiel.exists());
        assert_eq!(empreinte_arborescence(&destination).unwrap(), empreinte_avant);
        assert_eq!(etat_disque(&source), disque_avant);
    }

    /// Repris de vodka 0.7.0 (#886) : un conteneur de sauvegarde que la couche ne pourrait pas ouvrir arrête l'import
    /// avant toute écriture, avec son nom, même à côté d'une histoire lisible.
    #[test]
    fn import_refuse_un_conteneur_de_sauvegarde_inutilisable() {
        let temp = DossierTemp::nouveau("conteneur");
        let source = temp.chemin().join("source");
        fausse_source(&source);
        let configuration = source
            .join("7952987A")
            .join("saves")
            .join("0009000000000001")
            .join("default");
        // Une histoire complète, puis un conteneur dont la seule version a perdu son blob.
        let manifeste = |nom: &str| {
            let mut octets = Vec::new();
            for chaine in [nom, "", "blob0"] {
                octets.extend_from_slice(&u32::try_from(chaine.len()).unwrap().to_le_bytes());
                octets.extend_from_slice(chaine.as_bytes());
            }
            octets
        };
        for nom in ["SARC0001", "SARC0000"] {
            let version = configuration
                .join(examen_sauvegardes::nom_de_dossier_du_conteneur(nom))
                .join("v1");
            ecrire(&version.join("manifest"), &manifeste(nom));
            ecrire(&version.join("0"), b"histoire");
        }
        let abime = configuration
            .join(examen_sauvegardes::nom_de_dossier_du_conteneur("SARC0000"))
            .join("v1")
            .join("0");
        fs::remove_file(abime).unwrap();
        let destination = temp.chemin().join("donnees").join("G7");
        let disque_avant = etat_disque(&source);

        let resultat = importer_sauvegardes(&source, &destination, continuer);
        let erreur = Erreur::ConteneursInutilisables {
            noms: vec!["SARC0000".to_owned()],
        };
        assert_eq!(resultat, Err(erreur.clone()));
        // Rien n'est écrit : ni copie, ni dossier .partiel, et la source n'a pas bougé.
        assert!(!destination.exists());
        assert!(!chemin_partiel(&destination).exists());
        assert!(!temp.chemin().join("donnees").exists());
        assert_eq!(etat_disque(&source), disque_avant);
        // Le message nomme le conteneur et dit quoi faire.
        let message = erreur.message();
        assert!(message.contains("SARC0000"), "{message}");
        assert!(message.contains("source_des_sauvegardes"), "{message}");
        assert!(!message.contains("[texte manquant"), "{message}");
    }

    #[cfg(windows)]
    #[test]
    fn import_coupe_par_un_fichier_verrouille_au_milieu() {
        use std::os::windows::fs::OpenOptionsExt;

        let temp = DossierTemp::nouveau("verrou");
        let source = temp.chemin().join("source");
        fausse_source(&source);
        let destination = temp.chemin().join("donnees").join("G7");
        let empreinte_avant = empreinte_arborescence(&source).unwrap();
        let dernier = empreinte_avant
            .entrees
            .iter()
            .rev()
            .find_map(|e| match e {
                Entree::Fichier { chemin, .. } => Some(source.join(chemin)),
                Entree::Dossier { .. } => None,
            })
            .unwrap();

        // Après deux fichiers copiés, le dernier fichier est ouvert sans partage : sa lecture échouera.
        let mut verrou = None;
        let resultat = importer_sauvegardes(&source, &destination, |etape, fait, _| {
            if etape == Etape::Copie && fait == 2 && verrou.is_none() {
                verrou = Some(fs::OpenOptions::new().read(true).share_mode(0).open(&dernier).unwrap());
            }
            ControlFlow::Continue(())
        });
        drop(verrou);
        assert!(
            matches!(resultat, Err(Erreur::Lecture { ref chemin, .. }) if *chemin == dernier),
            "{resultat:?}"
        );
        assert!(!destination.exists(), "aucun profil à moitié fait");
        assert_eq!(empreinte_arborescence(&source).unwrap(), empreinte_avant);
    }

    #[test]
    fn verification_detecte_une_copie_alteree() {
        let temp = DossierTemp::nouveau("alteree");
        let source = temp.chemin().join("source");
        fausse_source(&source);
        let destination = temp.chemin().join("donnees").join("G7");
        let partiel = chemin_partiel(&destination);
        let fichier = Path::new("7952987A").join("profile.sav");

        // Pendant la vérification, un octet de la copie change (même taille) : la copie est refusée.
        let resultat = importer_sauvegardes(&source, &destination, |etape, fait, _| {
            if etape == Etape::Verification && fait == 0 {
                let chemin = partiel.join(&fichier);
                let mut contenu = fs::read(&chemin).unwrap();
                contenu[10] ^= 0xff;
                fs::write(&chemin, contenu).unwrap();
            }
            ControlFlow::Continue(())
        });
        assert_eq!(resultat, Err(Erreur::VerificationEchouee { chemin: fichier }));
        assert!(!destination.exists());

        // Un fichier en trop dans la copie est aussi refusé.
        let destination = temp.chemin().join("donnees").join("H6");
        let partiel = chemin_partiel(&destination);
        let resultat = importer_sauvegardes(&source, &destination, |etape, fait, _| {
            if etape == Etape::Copie && fait == 5 {
                ecrire(&partiel.join("intrus.txt"), b"x");
            }
            ControlFlow::Continue(())
        });
        assert_eq!(
            resultat,
            Err(Erreur::VerificationEchouee {
                chemin: PathBuf::from("intrus.txt")
            })
        );
        assert!(!destination.exists());
    }

    #[test]
    fn import_refuse_une_destination_dans_la_source_ou_deja_la() {
        let temp = DossierTemp::nouveau("refus-import");
        let source = temp.chemin().join("source");
        fausse_source(&source);
        let disque_avant = etat_disque(&source);

        for destination in [
            source.clone(),
            source.join("copie"),
            source.join("7952987A").join("neuf").join("G7"),
        ] {
            let resultat = importer_sauvegardes(&source, &destination, continuer);
            assert!(matches!(resultat, Err(Erreur::DansLaSource { .. })), "{resultat:?}");
        }
        assert_eq!(etat_disque(&source), disque_avant, "rien n'a été créé dans la source");

        // Destination relative ou avec « .. » : refusée.
        let relative = PathBuf::from("donnees").join("G7");
        assert!(matches!(
            importer_sauvegardes(&source, &relative, continuer),
            Err(Erreur::CheminRefuse { .. })
        ));
        let detour = temp.chemin().join("donnees").join("..").join("source").join("x");
        assert!(matches!(
            importer_sauvegardes(&source, &detour, continuer),
            Err(Erreur::CheminRefuse { .. })
        ));

        // Destination déjà là : rien n'est écrasé.
        let destination = temp.chemin().join("donnees").join("G7");
        ecrire(&destination.join("garde.txt"), b"ne pas toucher");
        let resultat = importer_sauvegardes(&source, &destination, continuer);
        assert_eq!(
            resultat,
            Err(Erreur::DejaPresent {
                chemin: destination.clone()
            })
        );
        assert_eq!(fs::read(destination.join("garde.txt")).unwrap(), b"ne pas toucher");
        assert!(!chemin_partiel(&destination).exists());
        assert_eq!(etat_disque(&source), disque_avant);
    }

    /// Création d'une jonction (`mklink /J`) pour les tests : elle ne demande aucun privilège, contrairement à un
    /// lien symbolique, et c'est le lien qu'on rencontre en pratique. Écrite dans un dossier temporaire seulement.
    #[cfg(windows)]
    mod jonction {
        use std::ffi::{OsStr, c_void};
        use std::io;
        use std::os::windows::ffi::OsStrExt;
        use std::path::Path;
        use std::ptr::null_mut;

        type Poignee = *mut c_void;
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const OPEN_EXISTING: u32 = 3;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
        const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateFileW(
                nom: *const u16,
                acces: u32,
                partage: u32,
                securite: *mut c_void,
                disposition: u32,
                attributs: u32,
                modele: Poignee,
            ) -> Poignee;
            fn DeviceIoControl(
                poignee: Poignee,
                code: u32,
                entree: *const c_void,
                taille_entree: u32,
                sortie: *mut c_void,
                taille_sortie: u32,
                rendus: *mut u32,
                recouvrement: *mut c_void,
            ) -> i32;
            fn CloseHandle(poignee: Poignee) -> i32;
        }

        fn large(texte: &OsStr) -> Vec<u16> {
            texte.encode_wide().collect()
        }

        /// Crée `lien`, jonction vers le dossier absolu `cible`.
        pub fn creer(lien: &Path, cible: &Path) -> io::Result<()> {
            std::fs::create_dir(lien)?;
            let substitut = large(format!(r"\??\{}", cible.display()).as_ref());
            let affiche = large(cible.as_os_str());
            let taille_donnees = 8 + (substitut.len() + affiche.len() + 2) * 2;
            let mut tampon = Vec::with_capacity(8 + taille_donnees);
            tampon.extend(IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
            for valeur in [
                taille_donnees,
                0,
                0,
                substitut.len() * 2,
                (substitut.len() + 1) * 2,
                affiche.len() * 2,
            ] {
                tampon.extend((valeur as u16).to_le_bytes());
            }
            for unite in substitut.iter().chain(&[0]).chain(&affiche).chain(&[0]) {
                tampon.extend(unite.to_le_bytes());
            }
            let mut nom = large(lien.as_os_str());
            nom.push(0);
            let drapeaux = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
            // SAFETY: `nom` est une chaîne large terminée par un zéro, vivante pendant l'appel ; les autres
            // pointeurs sont nuls, ce que CreateFileW accepte.
            let poignee = unsafe {
                CreateFileW(
                    nom.as_ptr(),
                    GENERIC_WRITE,
                    0,
                    null_mut(),
                    OPEN_EXISTING,
                    drapeaux,
                    null_mut(),
                )
            };
            if poignee.is_null() || poignee as isize == -1 {
                return Err(io::Error::last_os_error());
            }
            let mut rendus = 0u32;
            // SAFETY: la poignée est valide ; `tampon` est un REPARSE_DATA_BUFFER complet de `tampon.len()` octets,
            // vivant pendant l'appel ; aucune sortie n'est demandée et l'appel est synchrone.
            let reussi = unsafe {
                DeviceIoControl(
                    poignee,
                    FSCTL_SET_REPARSE_POINT,
                    tampon.as_ptr().cast(),
                    tampon.len() as u32,
                    null_mut(),
                    0,
                    &mut rendus,
                    null_mut(),
                )
            };
            let erreur = io::Error::last_os_error();
            // SAFETY: la poignée vient de CreateFileW et n'est fermée qu'ici.
            unsafe { CloseHandle(poignee) };
            if reussi == 0 { Err(erreur) } else { Ok(()) }
        }
    }

    #[cfg(windows)]
    #[test]
    fn import_refuse_une_jonction_dans_la_source() {
        let temp = DossierTemp::nouveau("jonction");
        let source = temp.chemin().join("source");
        fausse_source(&source);
        let ailleurs = temp.chemin().join("ailleurs");
        ecrire(&ailleurs.join("x.sav"), b"x");
        jonction::creer(&source.join("7952987A").join("lien"), &ailleurs).unwrap();
        assert_eq!(
            fs::read(source.join("7952987A").join("lien").join("x.sav")).unwrap(),
            b"x"
        );
        let disque_avant = etat_disque(&ailleurs);

        let destination = temp.chemin().join("donnees").join("G7");
        let resultat = importer_sauvegardes(&source, &destination, continuer);
        assert_eq!(
            resultat,
            Err(Erreur::LienRefuse {
                chemin: source.join("7952987A").join("lien")
            })
        );
        assert!(!destination.exists() && !chemin_partiel(&destination).exists());
        assert_eq!(etat_disque(&ailleurs), disque_avant);
    }

    /// Racine de JLVI avec la copie du profil G7 : `<racine>\donnees\G7`.
    fn racine_avec_copie(temp: &DossierTemp) -> (PathBuf, PathBuf) {
        let racine = temp.chemin().join("racine");
        let copie = racine.join("donnees").join("G7");
        ecrire(&copie.join("7952987A").join("profile.sav"), b"etat 1");
        ecrire(
            &copie.join("7952987A").join("slot1.sav"),
            &octets_pseudo_aleatoires(70_000, 3),
        );
        ecrire(&copie.join("settings.ini"), b"upscaler_mode=dlss\r\n");
        (racine, copie)
    }

    #[test]
    fn instantane_marque_verifie_et_liste() {
        let temp = DossierTemp::nouveau("instantane");
        let (racine, copie) = racine_avec_copie(&temp);
        let empreinte_copie = empreinte_arborescence(&copie).unwrap();
        let disque_copie = etat_disque(&copie);
        let h = horodatage("20261211-210405");

        let premier = prendre_instantane(&racine, "G7", &copie, h).unwrap();
        let attendu = racine.join(DOSSIER_INSTANTANES).join("G7-20261211-210405");
        assert_eq!(
            premier,
            Instantane {
                dossier: attendu.clone(),
                horodatage: h,
                rang: 1
            }
        );
        assert!(attendu.join(MARQUEUR).is_file());
        assert_eq!(empreinte_arborescence(&attendu).unwrap(), empreinte_copie);
        assert_eq!(etat_disque(&copie), disque_copie, "la copie n'est que lue");
        assert!(!chemin_partiel(&attendu).exists());

        // Même seconde : suffixe -2. Un autre profil n'est pas listé avec G7.
        let second = prendre_instantane(&racine, "G7", &copie, h).unwrap();
        assert_eq!(
            second.dossier,
            racine.join(DOSSIER_INSTANTANES).join("G7-20261211-210405-2")
        );
        assert_eq!(second.rang, 2);
        let copie_h6 = racine.join("donnees").join("H6");
        ecrire(&copie_h6.join("a.sav"), b"h6");
        prendre_instantane(&racine, "H6", &copie_h6, horodatage("20261210-125100")).unwrap();

        // Un dossier sans marqueur n'est pas un instantané.
        fs::create_dir_all(racine.join(DOSSIER_INSTANTANES).join("G7-20261209-080000")).unwrap();
        let liste = lister_instantanes(&racine, "G7").unwrap();
        assert_eq!(liste, vec![premier, second]);
        assert_eq!(lister_instantanes(&racine, "H6").unwrap().len(), 1);
        assert_eq!(lister_instantanes(&temp.chemin().join("rien"), "G7").unwrap(), vec![]);

        // La copie doit être sous la racine, hors de copies-de-securite.
        let dehors = temp.chemin().join("dehors");
        ecrire(&dehors.join("a.sav"), b"a");
        assert!(matches!(
            prendre_instantane(&racine, "G7", &dehors, h),
            Err(Erreur::CheminRefuse { .. })
        ));
        assert!(matches!(
            prendre_instantane(&racine, "G7", &racine, h),
            Err(Erreur::CheminRefuse { .. })
        ));
        let resultat = prendre_instantane(&racine, "G7", &attendu, h);
        assert!(matches!(resultat, Err(Erreur::CheminRefuse { .. })));
        let absente = racine.join("donnees").join("H4");
        assert_eq!(
            prendre_instantane(&racine, "H4", &absente, h),
            Err(Erreur::CopieAbsente { chemin: absente })
        );
    }

    #[test]
    fn restauration_precedee_d_un_instantane_de_l_etat_present() {
        let temp = DossierTemp::nouveau("restauration");
        let (racine, copie) = racine_avec_copie(&temp);
        let etat_1 = empreinte_arborescence(&copie).unwrap();
        let instantane = prendre_instantane(&racine, "G7", &copie, horodatage("20261211-200000")).unwrap();

        // La partie change la copie : un fichier modifié, un ajouté, un retiré.
        ecrire(&copie.join("7952987A").join("profile.sav"), b"etat 2, plus long");
        ecrire(&copie.join("7952987A").join("slot2.sav"), b"nouvelle partie");
        fs::remove_file(copie.join("settings.ini")).unwrap();
        let etat_2 = empreinte_arborescence(&copie).unwrap();
        assert_ne!(etat_1, etat_2);
        let disque_instantane = etat_disque(&instantane.dossier);

        let h = horodatage("20261211-210000");
        let restauration = restaurer_instantane(&racine, "G7", &copie, &instantane.dossier, h).unwrap();

        // L'instantané préalable existe, est marqué, listé, et garde exactement l'état d'avant la restauration.
        let prealable = racine.join(DOSSIER_INSTANTANES).join("G7-20261211-210000");
        let attendu = Instantane {
            dossier: prealable.clone(),
            horodatage: h,
            rang: 1,
        };
        assert_eq!(restauration.instantane_prealable, attendu);
        assert!(prealable.join(MARQUEUR).is_file());
        assert_eq!(empreinte_arborescence(&prealable).unwrap(), etat_2);

        // La copie est revenue à l'état de l'instantané, sans marqueur ; l'instantané restauré n'a pas bougé.
        assert_eq!(empreinte_arborescence(&copie).unwrap(), etat_1);
        assert!(!copie.join(MARQUEUR).exists());
        assert_eq!(etat_disque(&instantane.dossier), disque_instantane);
        assert!(!chemin_partiel(&copie).exists());
        assert_eq!(restauration.copie.fichiers, etat_1.fichiers());
        let liste = lister_instantanes(&racine, "G7").unwrap();
        assert_eq!(liste, vec![instantane, attendu]);

        // Restaurer l'instantané préalable rend l'état 2, et prend encore un instantané avant.
        let retour = restaurer_instantane(&racine, "G7", &copie, &prealable, h).unwrap();
        assert_eq!(retour.instantane_prealable.rang, 2);
        assert_eq!(
            empreinte_arborescence(&retour.instantane_prealable.dossier).unwrap(),
            etat_1
        );
        assert_eq!(empreinte_arborescence(&copie).unwrap(), etat_2);
    }

    #[test]
    fn restauration_refusee_sans_rien_toucher() {
        let temp = DossierTemp::nouveau("restauration-refus");
        let (racine, copie) = racine_avec_copie(&temp);
        let h = horodatage("20261211-210000");
        let instantane = prendre_instantane(&racine, "G7", &copie, horodatage("20261211-200000")).unwrap();
        let dossier_instantanes = racine.join(DOSSIER_INSTANTANES);

        // Instantané d'un autre profil, non marqué, hors de copies-de-securite ou imbriqué : refusé.
        let autre = dossier_instantanes.join("H6-20261211-200000");
        ecrire(&autre.join(MARQUEUR), b"");
        ecrire(&autre.join("a.sav"), b"h6");
        let non_marque = dossier_instantanes.join("G7-20261211-190000");
        ecrire(&non_marque.join("a.sav"), b"?");
        let dehors = temp.chemin().join("G7-20261211-180000");
        ecrire(&dehors.join(MARQUEUR), b"");
        let imbrique = instantane.dossier.join("G7-20261211-170000");
        ecrire(&imbrique.join(MARQUEUR), b"");
        let disque_copie = etat_disque(&copie);
        let disque_instantanes = etat_disque(&dossier_instantanes);
        for faux in [&autre, &non_marque, &dehors, &imbrique] {
            let resultat = restaurer_instantane(&racine, "G7", &copie, faux, h);
            assert_eq!(resultat, Err(Erreur::InstantaneInvalide { chemin: faux.clone() }));
        }

        // Copie hors de la racine (par exemple de vraies sauvegardes) : refusée, rien n'est renommé.
        let vraies = temp.chemin().join("vraies");
        ecrire(&vraies.join("a.sav"), b"vraies");
        let disque_vraies = etat_disque(&vraies);
        let resultat = restaurer_instantane(&racine, "G7", &vraies, &instantane.dossier, h);
        assert_eq!(resultat, Err(Erreur::CheminRefuse { chemin: vraies.clone() }));
        assert_eq!(etat_disque(&vraies), disque_vraies);

        // Sans copie en place, pas d'instantané préalable possible : refus.
        let absente = racine.join("donnees").join("H4");
        let resultat = restaurer_instantane(&racine, "G7", &absente, &instantane.dossier, h);
        assert_eq!(resultat, Err(Erreur::CopieAbsente { chemin: absente }));

        // Un .partiel laissé par un échec : refus, la copie reste en place et aucun instantané n'est pris.
        let partiel = chemin_partiel(&copie);
        fs::create_dir_all(&partiel).unwrap();
        let resultat = restaurer_instantane(&racine, "G7", &copie, &instantane.dossier, h);
        assert_eq!(resultat, Err(Erreur::DejaPresent { chemin: partiel }));

        assert_eq!(etat_disque(&copie), disque_copie);
        assert_eq!(etat_disque(&dossier_instantanes), disque_instantanes);
    }

    #[test]
    fn suppression_refusee_hors_des_dossiers_marques() {
        let temp = DossierTemp::nouveau("suppression");
        let (racine, copie) = racine_avec_copie(&temp);
        let instantane = prendre_instantane(&racine, "G7", &copie, horodatage("20261211-200000")).unwrap();
        let dossier_instantanes = racine.join(DOSSIER_INSTANTANES);

        let non_marque = dossier_instantanes.join("G7-20261211-190000");
        ecrire(&non_marque.join("a.sav"), b"a");
        let marque_dans_donnees = racine.join("donnees").join("H6");
        ecrire(&marque_dans_donnees.join(MARQUEUR), b"");
        let marque_hors_racine = temp.chemin().join("ailleurs");
        ecrire(&marque_hors_racine.join(MARQUEUR), b"");
        let imbrique = instantane.dossier.join("sous");
        ecrire(&imbrique.join(MARQUEUR), b"");
        let marqueur_dossier = dossier_instantanes.join("G7-20261211-180000");
        fs::create_dir_all(marqueur_dossier.join(MARQUEUR)).unwrap();
        let fichier = dossier_instantanes.join("G7-20261211-170000");
        ecrire(&fichier, b"un fichier");
        ecrire(&dossier_instantanes.join(MARQUEUR), b"");
        let absent = dossier_instantanes.join("G7-20261211-160000");

        let refuses = [
            non_marque.clone(),
            marque_dans_donnees.clone(),
            marque_hors_racine.clone(),
            imbrique.clone(),
            marqueur_dossier,
            fichier,
            dossier_instantanes.clone(),
            racine.clone(),
            copie.clone(),
            absent,
            dossier_instantanes.join(".."),
        ];
        for chemin in &refuses {
            let avant = chemin.exists().then(|| etat_disque(chemin));
            let resultat = supprimer_instantane(&racine, chemin);
            assert_eq!(
                resultat,
                Err(Erreur::SuppressionRefusee { chemin: chemin.clone() }),
                "{chemin:?}"
            );
            assert_eq!(
                chemin.exists().then(|| etat_disque(chemin)),
                avant,
                "{chemin:?} a changé"
            );
        }

        // Même dossier marqué, mais racine donnée fausse : refus.
        let resultat = supprimer_instantane(&copie, &instantane.dossier);
        assert_eq!(
            resultat,
            Err(Erreur::SuppressionRefusee {
                chemin: instantane.dossier.clone()
            })
        );

        // Témoin : un vrai instantané marqué, directement dans copies-de-securite, est supprimé.
        fs::remove_dir_all(&imbrique).unwrap();
        supprimer_instantane(&racine, &instantane.dossier).unwrap();
        assert!(!instantane.dossier.exists());
        assert!(copie.is_dir() && non_marque.is_dir() && marque_dans_donnees.is_dir() && marque_hors_racine.is_dir());
    }

    #[cfg(windows)]
    #[test]
    fn jonctions_refusees_pour_la_suppression_et_la_restauration() {
        let temp = DossierTemp::nouveau("suppression-jonction");
        let (racine, copie) = racine_avec_copie(&temp);
        let instantane = prendre_instantane(&racine, "G7", &copie, horodatage("20261211-200000")).unwrap();
        // Une cible marquée hors de la racine, qui joue le rôle de vraies sauvegardes.
        let cible = temp.chemin().join("cible marquee");
        ecrire(&cible.join(MARQUEUR), b"");
        ecrire(&cible.join("precieux.sav"), b"precieux");
        let disque_cible = etat_disque(&cible);

        // Jonction dans copies-de-securite, au nom d'un instantané, vers la cible marquée : refus.
        let lien = racine.join(DOSSIER_INSTANTANES).join("G7-20261211-190000");
        jonction::creer(&lien, &cible).unwrap();
        assert!(lien.join("precieux.sav").is_file());
        assert_eq!(
            supprimer_instantane(&racine, &lien),
            Err(Erreur::SuppressionRefusee { chemin: lien.clone() })
        );
        assert_eq!(lister_instantanes(&racine, "G7").unwrap(), vec![instantane.clone()]);
        let resultat = restaurer_instantane(&racine, "G7", &copie, &lien, horodatage("20261211-210000"));
        assert_eq!(resultat, Err(Erreur::InstantaneInvalide { chemin: lien.clone() }));

        // Vrai instantané qui contient une jonction : refus, rien n'est supprimé ni d'un côté ni de l'autre.
        jonction::creer(&instantane.dossier.join("lien"), &cible).unwrap();
        let resultat = supprimer_instantane(&racine, &instantane.dossier);
        assert_eq!(
            resultat,
            Err(Erreur::SuppressionRefusee {
                chemin: instantane.dossier.clone()
            })
        );
        assert!(instantane.dossier.join("settings.ini").is_file());

        // Copie du profil remplacée par une jonction vers la cible : ni instantané ni restauration.
        let copie_h6 = racine.join("donnees").join("H6");
        jonction::creer(&copie_h6, &cible).unwrap();
        let h = horodatage("20261211-220000");
        let resultat = prendre_instantane(&racine, "H6", &copie_h6, h);
        assert_eq!(
            resultat,
            Err(Erreur::CheminRefuse {
                chemin: copie_h6.clone()
            })
        );
        let resultat = restaurer_instantane(&racine, "G7", &copie_h6, &instantane.dossier, h);
        assert_eq!(
            resultat,
            Err(Erreur::CheminRefuse {
                chemin: copie_h6.clone()
            })
        );

        assert_eq!(
            etat_disque(&cible),
            disque_cible,
            "la cible des jonctions n'a pas changé"
        );
    }

    /// Revue M1 : `copies-de-securite` remplacé par une jonction vers le dossier du jeu. Aucun instantané n'y est
    /// écrit, et rien n'y est listé, restauré ni supprimé à travers elle : un faux instantané marqué, posé dans le
    /// jeu, aurait sinon le nom et le marqueur attendus.
    #[cfg(windows)]
    #[test]
    fn jonction_a_la_place_de_copies_de_securite_refusee() {
        let temp = DossierTemp::nouveau("instantanes-jonction");
        let (racine, copie) = racine_avec_copie(&temp);
        let jeu = temp.chemin().join("jeu");
        ecrire(&jeu.join("game_scarlett_master.exe"), b"faux jeu");
        let piege = jeu.join("G7-20261211-190000");
        ecrire(&piege.join(MARQUEUR), b"");
        ecrire(&piege.join("precieux.bin"), b"precieux");
        let disque_jeu = etat_disque(&jeu);
        let dossier = racine.join(DOSSIER_INSTANTANES);
        jonction::creer(&dossier, &jeu).unwrap();
        let h = horodatage("20261211-200000");

        let pris = prendre_instantane(&racine, "G7", &copie, h);
        assert!(pris.is_err(), "instantané écrit à travers la jonction : {pris:?}");
        assert!(
            lister_instantanes(&racine, "G7").is_err(),
            "liste lue à travers la jonction"
        );
        let a_travers = dossier.join("G7-20261211-190000");
        assert!(supprimer_instantane(&racine, &a_travers).is_err());
        assert!(restaurer_instantane(&racine, "G7", &copie, &a_travers, h).is_err());
        assert_eq!(etat_disque(&jeu), disque_jeu, "rien n'a changé dans le dossier du jeu");
        for erreur in [pris.unwrap_err(), lister_instantanes(&racine, "G7").unwrap_err()] {
            let message = erreur.message();
            assert!(message.contains(&dossier.display().to_string()), "{message}");
            assert!(message.contains("jonction"), "{message}");
        }
    }

    #[test]
    fn suppression_confinee_a_une_seule_fonction() {
        let source = include_str!("sauvegardes.rs");
        let code = source.split(concat!("#[cfg", "(test)]")).next().unwrap();
        let mut positions = Vec::new();
        for motif in [concat!("remove", "_dir"), concat!("remove", "_file")] {
            positions.extend(code.match_indices(motif).map(|(i, _)| i));
        }
        assert_eq!(positions.len(), 1, "une seule suppression dans le module, hors tests");
        let debut = code.find("pub fn supprimer_instantane(").unwrap();
        let fin = debut + code[debut..].find("\n}").unwrap();
        assert!(
            debut < positions[0] && positions[0] < fin,
            "la suppression doit être dans supprimer_instantane"
        );
    }

    #[test]
    fn horodatages_et_noms() {
        let h = horodatage("20240229-235959");
        assert_eq!(h.to_string(), "20240229-235959");
        assert_eq!(h.date_affichee(), "29/02/2024");
        assert_eq!(h.heure_affichee(), "23:59");
        for faux in [
            "20230229-120000",
            "20261301-000000",
            "20261211-240000",
            "2026121-2104050",
            "20261211_210405",
            "",
        ] {
            assert_eq!(Horodatage::depuis_texte(faux), None, "{faux}");
        }
        assert!(Horodatage::nouveau(2026, 12, 31, 0, 0, 0).is_some());
        assert!(Horodatage::nouveau(2026, 11, 31, 0, 0, 0).is_none());
        assert!(horodatage("20261211-210405") < horodatage("20261211-210406"));

        assert_eq!(
            analyser_nom("G7 keep-20261211-210405", "G7 keep"),
            Some((horodatage("20261211-210405"), 1))
        );
        assert_eq!(
            analyser_nom("G7-20261211-210405-12", "G7"),
            Some((horodatage("20261211-210405"), 12))
        );
        for faux in [
            "G7-20261211-210405-1",
            "G7-20261211-210405-02",
            "G7-20261211-210405-x",
            "G7x-20261211-210405",
        ] {
            assert_eq!(analyser_nom(faux, "G7"), None, "{faux}");
        }
        assert_eq!(analyser_nom("G7-H6-20261211-210405", "G7"), None);
        let partiel = chemin_partiel(Path::new(r"D:\JLVI\donnees\G7 keep\"));
        assert_eq!(partiel, PathBuf::from(r"D:\JLVI\donnees\G7 keep.partiel"));
    }

    #[test]
    fn profils_invalides_refuses() {
        let temp = DossierTemp::nouveau("profils");
        let (racine, copie) = racine_avec_copie(&temp);
        let h = horodatage("20261211-210405");
        // La règle des noms de profil est celle des profils et de jlvi.json (`config::est_nom_de_profil`) : la plus
        // stricte. Espaces, points, accents, `+` et noms réservés de Windows sont refusés.
        for faux in [
            "",
            "..",
            ".",
            r"..\..\x",
            "a/b",
            "G7:",
            " G7",
            "G7 ",
            "G7.",
            "CON",
            "nul.txt",
            "COM1",
            "a\tb",
            "G7 keep",
            "FPL-léger",
            "COM0",
            "lpt9",
            "Aux",
            "G7+keep",
            "G7.keep",
            "-G7",
            "abcdefghijklmnopqrstuvwxyz0123456",
        ] {
            let attendu = Err(Erreur::ProfilInvalide {
                profil: faux.to_string(),
            });
            assert_eq!(
                prendre_instantane(&racine, faux, &copie, h).map(|_| ()),
                attendu,
                "{faux:?}"
            );
            assert_eq!(lister_instantanes(&racine, faux).map(|_| ()), attendu, "{faux:?}");
        }
        for bon in [
            "G7",
            "G7-keep",
            "FPL_leger",
            "COM10",
            "CONSOLE",
            "abcdefghijklmnopqrstuvwxyz012345",
        ] {
            assert_eq!(verifier_profil(bon), Ok(()), "{bon}");
        }
        assert!(!racine.join(DOSSIER_INSTANTANES).exists(), "aucun instantané pris");
    }

    #[test]
    fn messages_en_francais() {
        for cle in [
            "erreur.lecture",
            "erreur.ecriture",
            "refus.dans_dossier_protege",
            "refus.dossier_absent",
            "raison.champ_invalide",
            "refus.profil_invalide",
            "import.echec",
            "import.source_modifiee",
            "refus.suppression",
        ] {
            assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
        }
        let chemin = PathBuf::from(r"D:\JLVI\donnees\G7");
        let erreurs = [
            Erreur::Lecture {
                chemin: chemin.clone(),
                detail: "Accès refusé".into(),
            },
            Erreur::Ecriture {
                chemin: chemin.clone(),
                detail: "Accès refusé".into(),
            },
            Erreur::DejaPresent { chemin: chemin.clone() },
            Erreur::LienRefuse { chemin: chemin.clone() },
            Erreur::DansLaSource {
                chemin: chemin.clone(),
                source: PathBuf::from(r"\\?\D:\sauvegardes"),
            },
            Erreur::CheminRefuse { chemin: chemin.clone() },
            Erreur::CopieAbsente { chemin: chemin.clone() },
            Erreur::InstantaneInvalide { chemin: chemin.clone() },
            Erreur::ProfilInvalide { profil: "a/b".into() },
            Erreur::VerificationEchouee {
                chemin: PathBuf::from(r"7952987A\profile.sav"),
            },
            Erreur::SourceModifiee,
            Erreur::Interrompue,
            Erreur::SuppressionRefusee { chemin: chemin.clone() },
        ];
        for erreur in &erreurs {
            let message = erreur.to_string();
            assert!(
                !message.is_empty() && !message.contains("texte manquant"),
                "{erreur:?} : {message}"
            );
            assert!(
                !message.contains('{') && !message.contains("os error"),
                "{erreur:?} : {message}"
            );
            assert!(!message.contains(r"\\?\"), "{erreur:?} : {message}");
        }
        assert_eq!(
            Erreur::SuppressionRefusee { chemin }.message(),
            "Refus de suppression\u{a0}: D:\\JLVI\\donnees\\G7 est hors de la racine de JLVI ou ne porte pas le \
             marqueur .jlvi-copie."
        );
    }
}
