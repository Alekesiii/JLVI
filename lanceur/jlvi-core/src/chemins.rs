//! Chemins finals et dossiers interdits (tâche T11, règles S1, S6 et S7 du cahier des charges).
//!
//! - [`chemin_final`] rend le chemin final d'un fichier ou d'un dossier qui existe, tel que Windows le résout :
//!   jonctions, liens symboliques, lecteurs `subst` et noms courts suivis. C'est le port de la classe `G7FinalPath`
//!   de `jouer-g7-keep.ps1` : `CreateFileW` sans aucun accès demandé (attributs seulement), tout partage, dossier
//!   ouvert en sémantique de sauvegarde, puis `GetFinalPathNameByHandleW` ; les préfixes `\\?\` et `\\?\UNC\` sont
//!   retirés.
//! - [`chemin_final_au_mieux`] fait de même pour un chemin qui n'existe pas encore : chemin final du plus proche
//!   parent qui existe, suivi du reste tel quel.
//! - [`CheminFinal::rapport`] compare deux chemins finals sans tenir compte de la casse, composant par composant :
//!   égal, dedans ou contenant (`data2` n'est pas dans `data`).
//! - [`ListeProtegee`] tient les dossiers protégés : vraies sauvegardes et sources des copies, dossier du jeu,
//!   dossiers des paquets et dossiers des autres lanceurs ([`dossiers_des_autres_lanceurs`]).
//!   [`ListeProtegee::verifier_dossier`] (avant un lancement) et [`ListeProtegee::verifier_destination`] (avant une
//!   création) refusent, avec un message de [`crate::textes`], un dossier égal à l'un d'eux, à l'intérieur ou qui le
//!   contient, ainsi qu'un chemin vide, incomplet, réseau, absent ou dont le chemin final ne se lit pas.
//!   [`ListeProtegee::verifier_racine`] vérifie, avant toute écriture, la racine de JLVI et les sous-dossiers où le
//!   lanceur écrit : ni dans un dossier protégé, ni lien, ni jonction.
//!
//! Aucun accès réseau : un chemin UNC ou sur un lecteur réseau est refusé sur son seul texte, avant toute ouverture,
//! et un dossier protégé sur le réseau n'est comparé que par son texte. Rien n'est écrit : le module ouvre seulement
//! des poignées sans accès pour lire des chemins.
//!
//! L'appelant passe de préférence à la couche le chemin final rendu par la vérification plutôt que le chemin
//! d'origine, qui peut traverser une jonction.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};

use crate::textes;

/// Dossier `UserData` à la racine d'un disque, dossier de données d'un autre lanceur (règle S1). `{disque}` devient
/// la lettre du disque du chemin vérifié ([`JETON_DISQUE`]) : le dossier est protégé sur chaque disque, sans lettre
/// propre à un PC.
const DOSSIER_USERDATA: &str = r"{disque}\UserData"; // jlvi-securite: lecture seule
/// Jeton d'un dossier protégé à la racine de chaque disque, remplacé par la lettre du disque du chemin vérifié.
const JETON_DISQUE: &str = "{disque}";
/// Dossier de vodka sous `%APPDATA%` (règle S1).
const DOSSIER_VODKA: &str = "app.skuza.vodka"; // jlvi-securite: lecture seule
/// Dossiers de larp et de victory sous `%LOCALAPPDATA%` (règle S1).
const DOSSIERS_LOCAUX: [&str; 2] = ["larp", "victory"];

/// Erreur Windows `ERROR_INVALID_NAME`.
const ERREUR_NOM_INVALIDE: i32 = 123;
/// Erreur Windows `ERROR_NOT_SUPPORTED`, rendue pour un chemin réseau, qui n'est jamais ouvert.
const ERREUR_NON_PRISE_EN_CHARGE: i32 = 50;
/// Erreur Windows `ERROR_NOT_READY` : lecteur sans disque.
const ERREUR_LECTEUR_PAS_PRET: i32 = 21;
/// Erreur Windows `ERROR_CANT_RESOLVE_FILENAME`, rendue pour une jonction ou un lien dont la cible n'existe pas.
const ERREUR_LIEN_SANS_CIBLE: i32 = 1921;

// ---------------------------------------------------------------------------------------------------------------
// Chemin final
// ---------------------------------------------------------------------------------------------------------------

/// Chemin final d'un fichier ou d'un dossier, résolu par Windows.
///
/// Le texte n'a ni préfixe `\\?\` ni barre oblique inverse finale, sauf pour une racine comme `C:\`. L'égalité et
/// les comparaisons ignorent la casse, comme le système de fichiers de Windows.
#[derive(Clone, Debug)]
pub struct CheminFinal {
    texte: String,
}

/// Position d'un chemin par rapport à un autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rapport {
    /// Les deux chemins désignent le même dossier.
    Egal,
    /// Le premier chemin est à l'intérieur du second.
    Dedans,
    /// Le premier chemin contient le second.
    Contient,
}

impl CheminFinal {
    /// Normalise un chemin final lu (ou un chemin complet pris tel quel) : préfixes et barres finales retirés.
    fn depuis_texte(texte: &str) -> Self {
        let mut texte = retirer_prefixe(texte);
        while texte.ends_with('\\') && !est_racine_de_disque(&texte) {
            texte.pop();
        }
        Self { texte }
    }

    /// Le chemin final en texte.
    pub fn texte(&self) -> &str {
        &self.texte
    }

    /// Le chemin final, à passer à la couche ou à ouvrir.
    pub fn chemin(&self) -> &Path {
        Path::new(&self.texte)
    }

    /// Indique un chemin réseau (`\\serveur\partage\…`).
    pub fn est_reseau(&self) -> bool {
        self.texte.starts_with(r"\\")
    }

    /// Position de ce chemin par rapport à `autre`, sans tenir compte de la casse, composant par composant.
    pub fn rapport(&self, autre: &CheminFinal) -> Option<Rapport> {
        let (moi, lui) = (self.cle(), autre.cle());
        match apres_prefixe(moi, lui) {
            Some("") => Some(Rapport::Egal),
            Some(reste) if reste.starts_with('\\') => Some(Rapport::Dedans),
            _ => match apres_prefixe(lui, moi) {
                Some(reste) if reste.starts_with('\\') => Some(Rapport::Contient),
                _ => None,
            },
        }
    }

    /// Même dossier que `autre`.
    pub fn egal(&self, autre: &CheminFinal) -> bool {
        self.rapport(autre) == Some(Rapport::Egal)
    }

    /// À l'intérieur de `parent`, sans lui être égal.
    pub fn est_dans(&self, parent: &CheminFinal) -> bool {
        self.rapport(parent) == Some(Rapport::Dedans)
    }

    /// Contient `enfant`, sans lui être égal.
    pub fn contient(&self, enfant: &CheminFinal) -> bool {
        self.rapport(enfant) == Some(Rapport::Contient)
    }

    /// Texte sans aucune barre finale (`C:` pour `C:\`), pour les comparaisons.
    fn cle(&self) -> &str {
        self.texte.trim_end_matches('\\')
    }
}

impl PartialEq for CheminFinal {
    fn eq(&self, autre: &Self) -> bool {
        self.egal(autre)
    }
}

impl Eq for CheminFinal {}

impl fmt::Display for CheminFinal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.texte)
    }
}

impl AsRef<Path> for CheminFinal {
    fn as_ref(&self) -> &Path {
        self.chemin()
    }
}

/// Chemin final d'un fichier ou d'un dossier qui existe (port de `G7FinalPath.Of`).
///
/// Un chemin relatif est complété par le dossier courant. Un chemin réseau n'est jamais ouvert : il donne l'erreur
/// Windows `ERROR_NOT_SUPPORTED` ; un chemin de périphérique (`\\.\…`, `\\?\Volume…`) donne `ERROR_INVALID_NAME`.
pub fn chemin_final(chemin: &Path) -> io::Result<CheminFinal> {
    let absolu = std::path::absolute(chemin)?;
    match forme(&absolu) {
        Forme::Disque => natif::chemin_final_brut(&absolu).map(|(texte, _)| CheminFinal::depuis_texte(&texte)),
        Forme::Reseau => Err(io::Error::from_raw_os_error(ERREUR_NON_PRISE_EN_CHARGE)),
        Forme::Incomplet => Err(io::Error::from_raw_os_error(ERREUR_NOM_INVALIDE)),
    }
}

/// Chemin final d'un fichier déjà ouvert, lu sur sa poignée (`GetFinalPathNameByHandleW`) : c'est le fichier que la
/// poignée tient, même si une jonction de son chemin a changé depuis l'ouverture. Rien n'est rouvert.
pub fn chemin_final_du_fichier(fichier: &fs::File) -> io::Result<CheminFinal> {
    natif::chemin_final_de_poignee(fichier).map(|texte| CheminFinal::depuis_texte(&texte))
}

/// Chemin final au mieux, pour un chemin qui peut ne pas exister : chemin final du plus proche parent qui existe,
/// suivi du reste tel quel. Un chemin réseau ou de périphérique est seulement mis en forme, sans rien ouvrir.
pub fn chemin_final_au_mieux(chemin: &Path) -> io::Result<CheminFinal> {
    let absolu = std::path::absolute(chemin)?;
    Ok(match forme(&absolu) {
        Forme::Disque => resoudre(&absolu).chemin,
        Forme::Reseau | Forme::Incomplet => CheminFinal::depuis_texte(&absolu.to_string_lossy()),
    })
}

/// Vrai pour un chemin complet sur un disque de ce PC (`D:\…`, `\\?\D:\…`) : ni chemin réseau (UNC ou lecteur réseau),
/// ni chemin relatif ou de périphérique. Seuls le texte et le genre du lecteur sont lus : rien n'est ouvert.
pub fn est_chemin_local(chemin: &Path) -> bool {
    matches!(forme(chemin), Forme::Disque)
}

/// Retire `\\?\UNC\` (remplacé par `\\`) ou `\\?\` du début d'un chemin final.
fn retirer_prefixe(texte: &str) -> String {
    if let Some(reste) = sans_prefixe(texte, r"\\?\UNC\") {
        format!(r"\\{reste}")
    } else if let Some(reste) = sans_prefixe(texte, r"\\?\") {
        reste.to_owned()
    } else {
        texte.to_owned()
    }
}

fn sans_prefixe<'a>(texte: &'a str, prefixe: &str) -> Option<&'a str> {
    let debut = texte.get(..prefixe.len())?;
    debut.eq_ignore_ascii_case(prefixe).then(|| &texte[prefixe.len()..])
}

/// `C:\` et ses pareilles.
fn est_racine_de_disque(texte: &str) -> bool {
    let octets = texte.as_bytes();
    octets.len() == 3 && octets[0].is_ascii_alphabetic() && &octets[1..] == b":\\"
}

/// Majuscule simple d'un caractère, comme la table de casse de NTFS : un caractère dont la majuscule compte plusieurs
/// caractères (ß) reste tel quel.
fn majuscule(c: char) -> char {
    let mut majuscules = c.to_uppercase();
    match (majuscules.next(), majuscules.next()) {
        (Some(m), None) => m,
        _ => c,
    }
}

/// Reste de `texte` après `prefixe`, comparés sans casse ; `None` si `texte` ne commence pas par `prefixe`.
fn apres_prefixe<'a>(texte: &'a str, prefixe: &str) -> Option<&'a str> {
    let mut caracteres = texte.chars();
    for attendu in prefixe.chars() {
        let lu = caracteres.next()?;
        if majuscule(lu) != majuscule(attendu) {
            return None;
        }
    }
    Some(caracteres.as_str())
}

/// Forme d'un chemin donné, lue sur son texte et sur le type de son lecteur, sans rien ouvrir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Forme {
    /// Chemin complet sur un disque de ce PC : `D:\…` ou `\\?\D:\…`.
    Disque,
    /// Chemin UNC (`\\serveur\partage`, `//serveur/partage`, `\\?\UNC\…`) ou lecteur réseau.
    Reseau,
    /// Chemin relatif (`donnees`, `C:donnees`, `\donnees`), chemin de périphérique (`\\.\…`, `\\?\Volume…`), ou
    /// chemin `\\?\` avec `.` ou `..` (Windows ne les retire pas).
    Incomplet,
}

fn forme(chemin: &Path) -> Forme {
    let mut composants = chemin.components();
    match composants.next() {
        Some(Component::Prefix(prefixe)) => match prefixe.kind() {
            Prefix::Disk(lettre) => {
                if composants.next() == Some(Component::RootDir) {
                    forme_du_lecteur(lettre)
                } else {
                    Forme::Incomplet
                }
            }
            Prefix::VerbatimDisk(lettre) => {
                if composants.any(|c| matches!(c, Component::CurDir | Component::ParentDir)) {
                    Forme::Incomplet
                } else {
                    forme_du_lecteur(lettre)
                }
            }
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => Forme::Reseau,
            Prefix::Verbatim(_) | Prefix::DeviceNS(_) => Forme::Incomplet,
        },
        _ => Forme::Incomplet,
    }
}

fn forme_du_lecteur(lettre: u8) -> Forme {
    if natif::lecteur_reseau(lettre) {
        Forme::Reseau
    } else {
        Forme::Disque
    }
}

/// Résultat de [`resoudre`].
struct Resolution {
    /// Chemin final au mieux.
    chemin: CheminFinal,
    /// Erreur de l'ouverture du chemin lui-même (`None` s'il a été résolu), ou erreur `ERROR_CANT_RESOLVE_FILENAME`
    /// si une jonction ou un lien du chemin mène à une cible absente.
    erreur: Option<io::Error>,
    /// Le chemin lui-même existe, et c'est un dossier.
    dossier: bool,
}

/// Chemin final du plus proche parent qui existe, suivi du reste tel quel. `absolu` est complet, sur un disque.
fn resoudre(absolu: &Path) -> Resolution {
    let mut reste: Vec<String> = Vec::new();
    let mut erreur: Option<io::Error> = None;
    for ancetre in absolu.ancestors() {
        match natif::chemin_final_brut(ancetre) {
            Ok((texte, dossier)) => {
                let mut texte = CheminFinal::depuis_texte(&texte).texte;
                for nom in reste.iter().rev() {
                    if !texte.ends_with('\\') {
                        texte.push('\\');
                    }
                    texte.push_str(nom);
                }
                return Resolution {
                    chemin: CheminFinal::depuis_texte(&texte),
                    dossier: dossier && erreur.is_none(),
                    erreur,
                };
            }
            Err(e) => {
                // Absent par le chemin final, mais présent sans suivre les liens : jonction ou lien sans cible. Le
                // reste du chemin ne peut pas être suivi, et le résultat ne doit pas passer pour un dossier absent.
                if est_absent(&e) && fs::symlink_metadata(ancetre).is_ok() {
                    erreur = Some(io::Error::from_raw_os_error(ERREUR_LIEN_SANS_CIBLE));
                } else if erreur.is_none() {
                    erreur = Some(e);
                }
                match ancetre.file_name() {
                    Some(nom) => reste.push(nom.to_string_lossy().into_owned()),
                    None => break,
                }
            }
        }
    }
    Resolution {
        chemin: CheminFinal::depuis_texte(&absolu.to_string_lossy()),
        erreur: Some(erreur.unwrap_or_else(|| io::ErrorKind::NotFound.into())),
        dossier: false,
    }
}

/// Erreur d'un chemin qui n'existe pas (fichier, dossier ou lecteur absent, lecteur sans disque).
fn est_absent(erreur: &io::Error) -> bool {
    matches!(erreur.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
        || erreur.raw_os_error() == Some(ERREUR_LECTEUR_PAS_PRET)
}

#[cfg(windows)]
mod natif {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_NAME_NORMALIZED, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW,
        GetFileInformationByHandle, GetFinalPathNameByHandleW, OPEN_EXISTING, VOLUME_NAME_DOS,
    };

    use super::ERREUR_NOM_INVALIDE;

    /// `DRIVE_REMOTE` de `GetDriveTypeW`.
    const LECTEUR_RESEAU: u32 = 4;
    /// Au-delà, le préfixe `\\?\` lève la limite de `MAX_PATH` (260, moins la place d'un nom 8.3 pour un dossier).
    const LONGUEUR_SANS_PREFIXE: usize = 240;

    /// Poignée fermée à la fin de sa portée.
    struct Poignee(HANDLE);

    impl Drop for Poignee {
        fn drop(&mut self) {
            // SAFETY: la poignée vient de CreateFileW, elle est valide et n'est fermée qu'ici.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Indique un lecteur réseau, sans rien ouvrir.
    pub(super) fn lecteur_reseau(lettre: u8) -> bool {
        let racine = [u16::from(lettre), u16::from(b':'), u16::from(b'\\'), 0];
        // SAFETY: `racine` est une chaîne large terminée par zéro, vivante pendant l'appel.
        unsafe { GetDriveTypeW(racine.as_ptr()) == LECTEUR_RESEAU }
    }

    /// Chemin final brut (avec son préfixe `\\?\`) et nature de dossier d'un chemin complet sur un disque.
    pub(super) fn chemin_final_brut(chemin: &Path) -> io::Result<(String, bool)> {
        let mut nom: Vec<u16> = chemin.as_os_str().encode_wide().collect();
        if nom.contains(&0) {
            return Err(io::Error::from_raw_os_error(ERREUR_NOM_INVALIDE));
        }
        if nom.len() >= LONGUEUR_SANS_PREFIXE && !nom.starts_with(&[u16::from(b'\\'), u16::from(b'\\')]) {
            // Le chemin est déjà complet et normalisé (std::path::absolute) : le préfixe ne change pas son sens.
            nom.splice(0..0, r"\\?\".encode_utf16());
        }
        nom.push(0);
        // Aucun accès demandé (attributs seulement), tout partage, sémantique de sauvegarde pour ouvrir un dossier ;
        // sans FILE_FLAG_OPEN_REPARSE_POINT, les jonctions et les liens sont suivis.
        // SAFETY: `nom` est une chaîne large terminée par zéro, vivante pendant l'appel ; ni attributs de sécurité ni
        // modèle.
        let brute = unsafe {
            CreateFileW(
                nom.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                ptr::null_mut(),
            )
        };
        if brute == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let poignee = Poignee(brute);
        let texte = chemin_final_brut_de(poignee.0)?;
        let mut infos = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `poignee` est valide ; `infos` est une structure à nous, vivante pendant l'appel.
        if unsafe { GetFileInformationByHandle(poignee.0, &mut infos) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((texte, infos.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0))
    }

    /// Chemin final brut (avec son préfixe `\\?\`) du fichier que tient `fichier`.
    pub(super) fn chemin_final_de_poignee(fichier: &std::fs::File) -> io::Result<String> {
        chemin_final_brut_de(fichier.as_raw_handle() as HANDLE)
    }

    /// `GetFinalPathNameByHandleW` sur une poignée valide.
    fn chemin_final_brut_de(poignee: HANDLE) -> io::Result<String> {
        let mut tampon = vec![0u16; 512];
        // Deux passages suffisent : le second reçoit la taille demandée par le premier. Les suivants couvrent un
        // chemin renommé entre deux appels.
        for _ in 0..4 {
            let taille = u32::try_from(tampon.len()).unwrap_or(u32::MAX);
            // SAFETY: l'appelant garantit que `poignee` est valide pendant l'appel ; `tampon` compte `taille` unités
            // et vit pendant l'appel.
            let rendu = unsafe {
                GetFinalPathNameByHandleW(
                    poignee,
                    tampon.as_mut_ptr(),
                    taille,
                    FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
                )
            };
            let rendu = rendu as usize;
            if rendu == 0 {
                return Err(io::Error::last_os_error());
            }
            if rendu < tampon.len() {
                tampon.truncate(rendu);
                return String::from_utf16(&tampon).map_err(|_| io::Error::from_raw_os_error(ERREUR_NOM_INVALIDE));
            }
            // Tampon trop petit : `rendu` est la taille demandée, zéro final compris.
            tampon.resize(rendu, 0);
        }
        Err(io::Error::from_raw_os_error(ERREUR_NOM_INVALIDE))
    }
}

#[cfg(not(windows))]
mod natif {
    use std::io;
    use std::path::Path;

    pub(super) fn lecteur_reseau(_lettre: u8) -> bool {
        false
    }

    pub(super) fn chemin_final_brut(_chemin: &Path) -> io::Result<(String, bool)> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(super) fn chemin_final_de_poignee(_fichier: &std::fs::File) -> io::Result<String> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Dossiers protégés et refus
// ---------------------------------------------------------------------------------------------------------------

/// Refus d'un chemin, avec son message en français.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refus {
    /// Clé du message dans `fr.json` (famille `refus`).
    pub cle: &'static str,
    /// Clé de l'explication plus longue à afficher sous le refus (famille `aide`), s'il y en a une.
    pub aide: Option<&'static str>,
    /// Message complet, en français.
    pub message: String,
}

impl Refus {
    fn nouveau(cle: &'static str, aide: Option<&'static str>, parametres: &[(&str, &str)]) -> Self {
        Self {
            cle,
            aide,
            message: textes::texte_avec(cle, parametres),
        }
    }

    /// Texte de l'explication plus longue, s'il y en a une.
    pub fn texte_aide(&self) -> Option<String> {
        self.aide.map(textes::texte)
    }
}

impl fmt::Display for Refus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refus {}

/// Genre d'un dossier protégé : il choisit le message du refus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenreProtege {
    /// Vraies sauvegardes : source d'une copie, ou dossier ajouté par l'utilisateur (règle S1).
    Sauvegardes,
    /// Dossier du jeu (règle S7).
    Jeu,
    /// Dossier d'un paquet de la couche (règle S7).
    Paquet,
    /// Dossier de données d'un autre lanceur, partagé avec lui (règles S1 et S6).
    AutreLanceur,
}

/// Un dossier protégé, tel qu'il a été donné.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DossierProtege {
    /// Genre du dossier.
    pub genre: GenreProtege,
    /// Chemin donné, résolu en chemin final au mieux à chaque vérification.
    pub chemin: PathBuf,
}

/// Liste des dossiers protégés.
///
/// Un dossier vérifié est refusé s'il est égal à l'un d'eux, à l'intérieur ou s'il le contient, d'après les chemins
/// finals. Les dossiers protégés sont résolus à chaque vérification, au mieux : un dossier qui n'existe pas encore
/// reste protégé par son chemin, et une jonction ajoutée depuis est suivie.
#[derive(Clone, Debug, Default)]
pub struct ListeProtegee {
    dossiers: Vec<DossierProtege>,
}

impl ListeProtegee {
    /// Liste vide.
    pub fn nouvelle() -> Self {
        Self::default()
    }

    /// Liste qui contient déjà les dossiers des autres lanceurs ([`dossiers_des_autres_lanceurs`]).
    pub fn avec_autres_lanceurs() -> Self {
        let mut liste = Self::nouvelle();
        for dossier in dossiers_des_autres_lanceurs() {
            liste.ajouter(GenreProtege::AutreLanceur, dossier);
        }
        liste
    }

    /// Ajoute un dossier protégé. Un chemin vide est ignoré : il ne désigne aucun dossier.
    pub fn ajouter(&mut self, genre: GenreProtege, chemin: impl Into<PathBuf>) -> &mut Self {
        let chemin = chemin.into();
        if !chemin.as_os_str().is_empty() {
            self.dossiers.push(DossierProtege { genre, chemin });
        }
        self
    }

    /// Les dossiers protégés, dans l'ordre d'ajout.
    pub fn dossiers(&self) -> &[DossierProtege] {
        &self.dossiers
    }

    /// Vérifie un dossier qui doit exister, comme le dossier de données avant un lancement (règles S1, S6, S7).
    ///
    /// Rend son chemin final, ou le refus : chemin vide (`refus.dossier_vide`, avec le nom du profil), incomplet
    /// (`refus.chemin_interdit`), réseau (`refus.chemin_reseau`, sans rien ouvrir), égal à un dossier protégé, à
    /// l'intérieur ou qui le contient (message selon son genre), absent ou qui n'est pas un dossier
    /// (`refus.dossier_absent`), ou chemin final illisible (`refus.chemin_final_illisible`).
    pub fn verifier_dossier(&self, profil: &str, chemin: &Path) -> Result<CheminFinal, Refus> {
        self.verifier(profil, chemin, true)
    }

    /// Vérifie un dossier qui peut ne pas exister encore, comme une destination de copie, une racine, un cache ou un
    /// dossier de journaux : mêmes refus que [`Self::verifier_dossier`], sauf l'absence. Le chemin final rendu passe
    /// par le plus proche parent qui existe.
    pub fn verifier_destination(&self, profil: &str, chemin: &Path) -> Result<CheminFinal, Refus> {
        self.verifier(profil, chemin, false)
    }

    fn verifier(&self, profil: &str, chemin: &Path, doit_exister: bool) -> Result<CheminFinal, Refus> {
        let donne = chemin.to_string_lossy();
        if donne.trim().is_empty() {
            return Err(Refus::nouveau("refus.dossier_vide", None, &[("profil", profil)]));
        }
        match forme(chemin) {
            Forme::Disque => {}
            Forme::Reseau => return Err(refus_reseau(&donne)),
            Forme::Incomplet => {
                let raison = textes::texte("raison.chemin_incomplet");
                return Err(Refus::nouveau(
                    "refus.chemin_interdit",
                    None,
                    &[("chemin", &donne), ("raison", &raison)],
                ));
            }
        }
        let absolu = std::path::absolute(chemin).map_err(|e| refus_illisible(&donne, &e))?;
        let resolution = resoudre(&absolu);
        if resolution.chemin.est_reseau() {
            return Err(refus_reseau(&donne));
        }
        self.comparer(&donne, &resolution.chemin)?;
        match resolution.erreur {
            None if resolution.dossier || !doit_exister => Ok(resolution.chemin),
            Some(erreur) if !est_absent(&erreur) => Err(refus_illisible(&donne, &erreur)),
            _ if doit_exister => Err(Refus::nouveau("refus.dossier_absent", None, &[("chemin", &donne)])),
            _ => Ok(resolution.chemin),
        }
    }

    /// Premier dossier protégé égal au chemin final, qui le contient ou qu'il contient.
    fn comparer(&self, donne: &str, final_donne: &CheminFinal) -> Result<(), Refus> {
        for protege in &self.dossiers {
            let Some((dossier, final_protege)) = final_du_protege(protege, final_donne) else {
                continue;
            };
            if let Some(rapport) = final_donne.rapport(&final_protege) {
                return Err(refus_protege(protege.genre, &dossier, rapport, donne, final_donne));
            }
        }
        Ok(())
    }

    /// Vérifie, avant toute écriture, la racine de JLVI et ses `sous_dossiers` où le lanceur écrit (`journaux`,
    /// `copies-de-securite`, `surveillance`), règles S1 et S7 :
    /// - la racine est refusée (`refus.racine`, avec `aide.racine`) si elle est égale à un dossier protégé ou à
    ///   l'intérieur ; elle peut en contenir un (des paquets rangés sous la racine), car le lanceur n'écrit que dans
    ///   ses sous-dossiers et ses propres fichiers ;
    /// - un sous-dossier est refusé s'il est un lien ou une jonction (`refus.lien_sous_racine`) : il mènerait
    ///   ailleurs que sous la racine. Il est ensuite vérifié comme une destination ([`Self::verifier_destination`]).
    ///
    /// Rend le chemin final de la racine. Rien n'est créé ni écrit.
    pub fn verifier_racine(&self, profil: &str, racine: &Path, sous_dossiers: &[&str]) -> Result<CheminFinal, Refus> {
        // Mêmes refus qu'une destination (vide, incomplet, réseau, illisible), avant la comparaison propre à la racine.
        let final_racine = ListeProtegee::nouvelle().verifier_destination(profil, racine)?;
        let donne = racine.to_string_lossy();
        for protege in &self.dossiers {
            let Some((_, final_protege)) = final_du_protege(protege, &final_racine) else {
                continue;
            };
            if matches!(
                final_racine.rapport(&final_protege),
                Some(Rapport::Egal | Rapport::Dedans)
            ) {
                let raison = textes::texte(match protege.genre {
                    GenreProtege::Sauvegardes => "raison.dossier_protege",
                    GenreProtege::Jeu => "raison.dans_dossier_jeu",
                    GenreProtege::Paquet => "raison.dans_dossier_paquet",
                    GenreProtege::AutreLanceur => "raison.dossier_partage",
                });
                return Err(Refus::nouveau(
                    "refus.racine",
                    Some("aide.racine"),
                    &[("dossier", &donne), ("raison", &raison)],
                ));
            }
        }
        for nom in sous_dossiers {
            let chemin = racine.join(nom);
            if fs::symlink_metadata(&chemin).is_ok_and(|infos| infos.file_type().is_symlink()) {
                return Err(Refus::nouveau(
                    "refus.lien_sous_racine",
                    None,
                    &[("chemin", &chemin.to_string_lossy())],
                ));
            }
            self.verifier_destination(profil, &chemin)?;
        }
        Ok(final_racine)
    }
}

/// Le dossier protégé tel qu'il s'applique à `final_donne` (jeton [`JETON_DISQUE`] remplacé par la lettre de son
/// disque), et son chemin final au mieux. `None` si le jeton ne s'applique pas (chemin sans lettre de disque) ou si
/// le chemin ne se met pas en forme (seul un chemin vide échoue, et `ajouter` les écarte).
fn final_du_protege(protege: &DossierProtege, final_donne: &CheminFinal) -> Option<(String, CheminFinal)> {
    let texte = protege.chemin.to_string_lossy();
    let dossier = match texte.strip_prefix(JETON_DISQUE) {
        Some(reste) => {
            let octets = final_donne.texte().as_bytes();
            if octets.len() < 2 || !octets[0].is_ascii_alphabetic() || octets[1] != b':' {
                return None;
            }
            format!("{}{reste}", &final_donne.texte()[..2])
        }
        None => texte.into_owned(),
    };
    let final_protege = chemin_final_au_mieux(Path::new(&dossier)).ok()?;
    Some((dossier, final_protege))
}

fn refus_protege(
    genre: GenreProtege,
    dossier: &str,
    rapport: Rapport,
    donne: &str,
    final_donne: &CheminFinal,
) -> Refus {
    let final_texte = final_donne.texte();
    let contient = rapport == Rapport::Contient;
    match genre {
        GenreProtege::Sauvegardes => match rapport {
            Rapport::Egal => Refus::nouveau(
                "refus.vraies_sauvegardes",
                Some("aide.vraies_sauvegardes"),
                &[("chemin", donne), ("chemin_final", final_texte)],
            ),
            Rapport::Dedans => Refus::nouveau(
                "refus.dans_dossier_protege",
                Some("aide.dossier_protege"),
                &[("chemin_final", final_texte), ("protege", dossier)],
            ),
            Rapport::Contient => Refus::nouveau(
                "refus.contient_dossier_protege",
                Some("aide.dossier_protege"),
                &[("chemin_final", final_texte), ("protege", dossier)],
            ),
        },
        GenreProtege::Jeu => {
            let cle = if contient {
                "refus.contient_dossier_jeu"
            } else {
                "refus.dans_dossier_jeu"
            };
            Refus::nouveau(cle, None, &[("chemin", donne), ("jeu", dossier)])
        }
        GenreProtege::Paquet => {
            let cle = if contient {
                "refus.contient_dossier_paquet"
            } else {
                "refus.dans_dossier_paquet"
            };
            Refus::nouveau(cle, None, &[("chemin", donne), ("paquet", dossier)])
        }
        GenreProtege::AutreLanceur => {
            let cle = if contient {
                "refus.contient_dossier_partage"
            } else {
                "refus.dossier_partage"
            };
            Refus::nouveau(cle, None, &[("chemin", donne), ("dossier", dossier)])
        }
    }
}

fn refus_reseau(donne: &str) -> Refus {
    Refus::nouveau("refus.chemin_reseau", None, &[("chemin", donne)])
}

fn refus_illisible(donne: &str, erreur: &io::Error) -> Refus {
    Refus::nouveau(
        "refus.chemin_final_illisible",
        None,
        &[("chemin", donne), ("detail", &erreur.to_string())],
    )
}

/// Dossiers de données des autres lanceurs, lus dans l'environnement (règle S1) : larp et victory sous
/// `%LOCALAPPDATA%`, vodka sous `%APPDATA%`, et le dossier `UserData` à la racine de chaque disque ([`JETON_DISQUE`]).
/// Rien n'est ouvert.
pub fn dossiers_des_autres_lanceurs() -> Vec<PathBuf> {
    autres_lanceurs_depuis(std::env::var_os("LOCALAPPDATA"), std::env::var_os("APPDATA"))
}

fn autres_lanceurs_depuis(local: Option<OsString>, itinerant: Option<OsString>) -> Vec<PathBuf> {
    let mut dossiers = Vec::new();
    if let Some(local) = local.filter(|valeur| !valeur.is_empty()) {
        let local = PathBuf::from(local);
        dossiers.extend(DOSSIERS_LOCAUX.iter().map(|nom| local.join(nom)));
    }
    if let Some(itinerant) = itinerant.filter(|valeur| !valeur.is_empty()) {
        dossiers.push(PathBuf::from(itinerant).join(DOSSIER_VODKA));
    }
    dossiers.push(PathBuf::from(DOSSIER_USERDATA));
    dossiers
}

#[cfg(all(test, windows))]
pub(crate) mod tests;
