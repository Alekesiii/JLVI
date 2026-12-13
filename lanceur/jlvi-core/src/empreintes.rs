//! Empreintes SHA-256 (tâche T13, règle S10).
//!
//! - [`empreinte_fichier`] et [`empreinte_lecteur`] calculent le SHA-256 **en flux**, par blocs de
//!   [`TAILLE_BLOC`] octets : le fichier n'est jamais chargé entier en mémoire.
//! - [`CacheEmpreintes`] évite de relire un exe de 27 Mo à chaque **affichage** des vérifications (essai, état des
//!   shaders) : une empreinte est réutilisée tant que la taille, la date de modification, l'identifiant du fichier
//!   (volume et numéro de fichier) et sa date de changement n'ont pas changé, et au plus [`VALIDITE_CACHE`] (un jour)
//!   après son calcul. Le cache s'enregistre en JSON ([`CacheEmpreintes::enregistrer`], écriture atomique) pour
//!   servir d'un lancement de `jlvi-launcher.exe` à l'autre. **La décision de jouer ne s'en sert jamais** : l'exe et
//!   les DLL du paquet sont alors ouverts verrouillés et hachés en entier ([`crate::binaires::verrouiller`]).
//! - [`Empreinte::abregee`] donne l'affichage sur 16 caractères ; [`EmpreinteAttendue`] lit l'empreinte relevée à
//!   l'enregistrement du paquet (`sha256_debut` sur 16 caractères ou `sha256` sur 64, voir
//!   `exemples\profils\FORMAT.md`).
//! - [`CacheEmpreintes::verifier_exe`] compare l'exe à l'empreinte attendue : une différence donne
//!   [`ErreurEmpreinte::Differente`], dont le message de refus en français vient de `refus.empreinte_exe`. Un refus
//!   repose toujours sur une lecture complète du fichier, jamais sur le seul cache.
//!
//! Limite acceptée pour l'affichage : un fichier modifié sans changer ni sa taille, ni ses dates, ni son identifiant
//! (dates remises par un programme) garde son ancienne empreinte dans le cache jusqu'au recalcul complet quotidien.
//! « Jouer » n'est pas concerné (revue de sécurité, point I2).
//!
//! Test d'acceptation : vecteurs connus ; un fichier modifié d'un octet est refusé.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config;
use crate::textes::{texte, texte_avec};

/// Taille des blocs lus pendant le calcul : 256 Kio, quelle que soit la taille du fichier.
pub const TAILLE_BLOC: usize = 256 * 1024;

/// Nombre de caractères de l'affichage abrégé d'une empreinte (règle S10, `sha256_debut` des profils).
pub const LONGUEUR_ABREGEE: usize = 16;

/// Nombre de caractères hexadécimaux d'une empreinte SHA-256 complète.
pub const LONGUEUR_COMPLETE: usize = 64;

/// Durée de validité d'une empreinte en cache : au-delà, le fichier est relu en entier (une fois par jour, S10).
pub const VALIDITE_CACHE: Duration = Duration::from_secs(24 * 60 * 60);

/// Empreinte SHA-256 complète (32 octets).
///
/// Elle s'affiche ([`fmt::Display`]) et s'enregistre en JSON sous ses 64 caractères hexadécimaux minuscules.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Empreinte([u8; 32]);

impl Empreinte {
    /// Empreinte d'octets déjà en mémoire.
    pub fn des_octets(donnees: &[u8]) -> Self {
        Self::du_condensat(Sha256::digest(donnees).as_slice())
    }

    /// Lit une empreinte complète : 64 caractères hexadécimaux, majuscules acceptées, espaces de bord ignorés.
    pub fn lire(texte: &str) -> Result<Self, ErreurEmpreinte> {
        lire_hex::<32>(texte.trim()).map(Self).ok_or(ErreurEmpreinte::MalFormee)
    }

    /// Les 32 octets de l'empreinte.
    pub fn octets(&self) -> &[u8; 32] {
        &self.0
    }

    /// Les 64 caractères hexadécimaux minuscules (paramètre `{sha_complet}` des textes).
    pub fn complete(&self) -> String {
        en_hex(&self.0)
    }

    /// Les 16 premiers caractères hexadécimaux minuscules (paramètres `{sha}` et `{sha_attendu}`, règle S10).
    pub fn abregee(&self) -> String {
        en_hex(&self.0[..LONGUEUR_ABREGEE / 2])
    }

    fn du_condensat(condensat: &[u8]) -> Self {
        let mut octets = [0u8; 32];
        octets.copy_from_slice(condensat);
        Self(octets)
    }
}

impl fmt::Display for Empreinte {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.complete())
    }
}

impl fmt::Debug for Empreinte {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Empreinte({})", self.complete())
    }
}

impl FromStr for Empreinte {
    type Err = ErreurEmpreinte;

    fn from_str(texte: &str) -> Result<Self, Self::Err> {
        Self::lire(texte)
    }
}

impl TryFrom<String> for Empreinte {
    type Error = ErreurEmpreinte;

    fn try_from(texte: String) -> Result<Self, Self::Error> {
        Self::lire(&texte)
    }
}

impl From<Empreinte> for String {
    fn from(empreinte: Empreinte) -> Self {
        empreinte.complete()
    }
}

/// Empreinte attendue d'un fichier : complète (64 caractères) ou réduite à son début (16 caractères).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EmpreinteAttendue {
    /// Empreinte complète (`sha256` du profil, ou valeur collée dans « Vérifier un fichier téléchargé… »).
    Complete(Empreinte),
    /// Les 8 premiers octets, soit les 16 premiers caractères (`sha256_debut` du profil).
    Debut([u8; LONGUEUR_ABREGEE / 2]),
}

impl EmpreinteAttendue {
    /// Lit 16 ou 64 caractères hexadécimaux, majuscules acceptées, espaces de bord ignorés.
    ///
    /// Toute autre longueur, ou un caractère non hexadécimal, donne [`ErreurEmpreinte::MalFormee`].
    pub fn lire(texte: &str) -> Result<Self, ErreurEmpreinte> {
        let texte = texte.trim();
        if texte.len() == LONGUEUR_ABREGEE {
            lire_hex::<{ LONGUEUR_ABREGEE / 2 }>(texte)
                .map(Self::Debut)
                .ok_or(ErreurEmpreinte::MalFormee)
        } else {
            Empreinte::lire(texte).map(Self::Complete)
        }
    }

    /// Indique si l'empreinte calculée est celle attendue (égalité complète, ou mêmes 16 premiers caractères).
    pub fn correspond(&self, empreinte: &Empreinte) -> bool {
        match self {
            Self::Complete(attendue) => attendue == empreinte,
            Self::Debut(debut) => empreinte.0.starts_with(debut),
        }
    }

    /// Les 16 premiers caractères attendus (paramètre `{sha_attendu}`).
    pub fn abregee(&self) -> String {
        match self {
            Self::Complete(attendue) => attendue.abregee(),
            Self::Debut(debut) => en_hex(debut),
        }
    }
}

impl fmt::Display for EmpreinteAttendue {
    /// 64 caractères pour une empreinte complète, 16 pour un début.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Complete(attendue) => fmt::Display::fmt(attendue, f),
            Self::Debut(debut) => f.write_str(&en_hex(debut)),
        }
    }
}

impl FromStr for EmpreinteAttendue {
    type Err = ErreurEmpreinte;

    fn from_str(texte: &str) -> Result<Self, Self::Err> {
        Self::lire(texte)
    }
}

/// Erreurs et refus du module ; [`ErreurEmpreinte::message`] donne le texte français à afficher.
#[derive(Debug)]
pub enum ErreurEmpreinte {
    /// Le texte n'est pas une empreinte : ni 16 ni 64 caractères hexadécimaux.
    MalFormee,
    /// Le fichier n'a pas pu être lu (absent, verrouillé, droits…).
    Lecture { chemin: PathBuf, erreur: io::Error },
    /// Le cache n'a pas pu être enregistré.
    Ecriture { chemin: PathBuf, erreur: io::Error },
    /// L'exe du paquet est introuvable : refus.
    ExeAbsent { exe: PathBuf },
    /// L'exe du paquet n'a pas l'empreinte relevée à son enregistrement : refus (S10).
    Differente {
        exe: PathBuf,
        profil: String,
        calculee: Empreinte,
        attendue: EmpreinteAttendue,
    },
}

impl ErreurEmpreinte {
    /// Message en français.
    ///
    /// Pour [`ErreurEmpreinte::MalFormee`], c'est le morceau de phrase `raison.sha_mal_forme`, à placer dans
    /// `{raison}` (par exemple dans `refus.profil_invalide`). L'écran À propos affiche plutôt
    /// `a_propos.empreinte_mal_formee`.
    pub fn message(&self) -> String {
        match self {
            Self::MalFormee => texte("raison.sha_mal_forme"),
            Self::Lecture { chemin, erreur } => texte_avec(
                "erreur.lecture",
                &[
                    ("chemin", &chemin.display().to_string()),
                    ("detail", &erreur.to_string()),
                ],
            ),
            Self::Ecriture { chemin, erreur } => texte_avec(
                "erreur.ecriture",
                &[
                    ("chemin", &chemin.display().to_string()),
                    ("detail", &erreur.to_string()),
                ],
            ),
            Self::ExeAbsent { exe } => texte_avec("refus.exe_absent", &[("exe", &exe.display().to_string())]),
            Self::Differente {
                exe,
                profil,
                calculee,
                attendue,
            } => texte_avec(
                "refus.empreinte_exe",
                &[
                    ("exe", &exe.display().to_string()),
                    ("profil", profil),
                    ("sha", &calculee.abregee()),
                    ("sha_attendu", &attendue.abregee()),
                ],
            ),
        }
    }

    /// Explication affichée sous le refus, s'il y en a une (`aide.empreinte_exe`).
    pub fn aide(&self) -> Option<String> {
        match self {
            Self::Differente { .. } => Some(texte("aide.empreinte_exe")),
            _ => None,
        }
    }
}

impl fmt::Display for ErreurEmpreinte {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ErreurEmpreinte {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Lecture { erreur, .. } | Self::Ecriture { erreur, .. } => Some(erreur),
            _ => None,
        }
    }
}

/// SHA-256 de tout ce que rend le lecteur, lu par blocs de [`TAILLE_BLOC`] octets.
pub fn empreinte_lecteur<R: Read>(mut lecteur: R) -> io::Result<Empreinte> {
    let mut hacheur = Sha256::new();
    let mut bloc = vec![0u8; TAILLE_BLOC];
    loop {
        match lecteur.read(&mut bloc) {
            Ok(0) => break,
            Ok(lus) => hacheur.update(&bloc[..lus]),
            Err(erreur) if erreur.kind() == io::ErrorKind::Interrupted => continue,
            Err(erreur) => return Err(erreur),
        }
    }
    Ok(Empreinte::du_condensat(hacheur.finalize().as_slice()))
}

/// SHA-256 d'un fichier, lu en flux, sans cache (enregistrement d'un paquet, « Vérifier un fichier téléchargé… »).
pub fn empreinte_fichier(chemin: &Path) -> Result<Empreinte, ErreurEmpreinte> {
    let erreur_lecture = |erreur| ErreurEmpreinte::Lecture {
        chemin: chemin.to_path_buf(),
        erreur,
    };
    let fichier = File::open(chemin).map_err(erreur_lecture)?;
    empreinte_lecteur(fichier).map_err(erreur_lecture)
}

/// Une empreinte en cache, avec ce qui la rend valable.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
struct Entree {
    taille: u64,
    modifie: SystemTime,
    /// Volume et numéro du fichier : un autre fichier mis à la même place n'a pas le même. Absent d'un cache écrit
    /// avant la revue de sécurité : l'entrée n'est alors plus valable.
    #[serde(default)]
    identifiant: Option<String>,
    /// Date de changement (`ChangeTime`), que Windows avance à chaque écriture, même quand la date de modification
    /// est remise.
    #[serde(default)]
    change: Option<i64>,
    calcule: SystemTime,
    empreinte: Empreinte,
}

impl Entree {
    /// Même taille, mêmes dates, même identifiant, et calculée il y a moins d'un jour (horloge reculée : non
    /// valable).
    fn valable(&self, signature: &Signature, maintenant: SystemTime) -> bool {
        self.taille == signature.taille
            && self.modifie == signature.modifie
            && self.identifiant.is_some()
            && self.identifiant == signature.identifiant
            && self.change.is_some()
            && self.change == signature.change
            && maintenant
                .duration_since(self.calcule)
                .is_ok_and(|age| age < VALIDITE_CACHE)
    }
}

/// Taille, dates et identifiant d'un fichier ouvert.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Signature {
    taille: u64,
    modifie: SystemTime,
    identifiant: Option<String>,
    change: Option<i64>,
}

impl Signature {
    /// `None` si le système ne donne pas de date de modification : le fichier n'est alors jamais mis en cache.
    fn du_fichier(fichier: &File) -> io::Result<Option<Self>> {
        let meta = fichier.metadata()?;
        let (identifiant, change) = systeme::identite(fichier);
        Ok(meta.modified().ok().map(|modifie| Self {
            taille: meta.len(),
            modifie,
            identifiant,
            change,
        }))
    }
}

/// Cache des empreintes par (chemin, taille, date de modification), valable un jour (S10).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CacheEmpreintes {
    entrees: HashMap<PathBuf, Entree>,
    /// Nombre de lectures complètes faites par ce cache depuis sa création (non enregistré).
    #[serde(skip)]
    calculs: u64,
}

impl CacheEmpreintes {
    /// Cache vide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Recharge un cache enregistré par [`CacheEmpreintes::enregistrer`].
    ///
    /// Un fichier absent, illisible ou abîmé donne un cache vide : les empreintes seront simplement recalculées.
    pub fn charger(fichier: &Path) -> Self {
        std::fs::read(fichier)
            .ok()
            .and_then(|contenu| serde_json::from_slice(&contenu).ok())
            .unwrap_or_default()
    }

    /// Enregistre le cache en JSON, de façon atomique ([`config::ecrire_atomique`] : fichier temporaire neuf du même
    /// dossier, jamais un fichier déjà là, puis renommage). Le dossier doit exister.
    pub fn enregistrer(&self, fichier: &Path) -> Result<(), ErreurEmpreinte> {
        let erreur_ecriture = |erreur| ErreurEmpreinte::Ecriture {
            chemin: fichier.to_path_buf(),
            erreur,
        };
        let contenu = serde_json::to_vec_pretty(self).map_err(|erreur| erreur_ecriture(erreur.into()))?;
        config::ecrire_atomique(fichier, &contenu).map_err(|erreur| {
            let detail = erreur.parametre("detail").map_or_else(|| erreur.texte(), str::to_owned);
            erreur_ecriture(io::Error::other(detail))
        })
    }

    /// Met en cache l'empreinte d'un fichier calculée ailleurs en entier, depuis la poignée `fichier` encore ouverte
    /// (et verrouillée en écriture) : l'affichage qui suit ne relit pas le fichier.
    pub fn noter(&mut self, chemin: &Path, fichier: &File, empreinte: Empreinte) {
        if let Ok(Some(signature)) = Signature::du_fichier(fichier) {
            self.inserer(cle_du_chemin(chemin), signature, SystemTime::now(), empreinte);
        }
    }

    fn inserer(&mut self, cle: PathBuf, signature: Signature, maintenant: SystemTime, empreinte: Empreinte) {
        self.entrees.insert(
            cle,
            Entree {
                taille: signature.taille,
                modifie: signature.modifie,
                identifiant: signature.identifiant,
                change: signature.change,
                calcule: maintenant,
                empreinte,
            },
        );
    }

    /// Nombre d'empreintes en cache.
    pub fn len(&self) -> usize {
        self.entrees.len()
    }

    /// Indique si le cache est vide.
    pub fn is_empty(&self) -> bool {
        self.entrees.is_empty()
    }

    /// Retire l'empreinte d'un fichier : le prochain appel le relira en entier.
    pub fn oublier(&mut self, chemin: &Path) {
        self.entrees.remove(&cle_du_chemin(chemin));
    }

    /// Empreinte d'un fichier, prise dans le cache si sa taille et sa date n'ont pas changé depuis moins d'un jour,
    /// sinon recalculée en flux et mise en cache.
    pub fn empreinte(&mut self, chemin: &Path) -> Result<Empreinte, ErreurEmpreinte> {
        self.empreinte_au(chemin, SystemTime::now())
    }

    /// Vérifie l'exe du paquet avant une partie (S10) : rend son empreinte si elle est celle attendue.
    ///
    /// Refus : [`ErreurEmpreinte::ExeAbsent`] si l'exe manque, [`ErreurEmpreinte::Differente`] si l'empreinte
    /// diffère. Une empreinte du cache qui ne correspond pas est recalculée avant de refuser.
    pub fn verifier_exe(
        &mut self,
        exe: &Path,
        attendue: &EmpreinteAttendue,
        profil: &str,
    ) -> Result<Empreinte, ErreurEmpreinte> {
        self.verifier_exe_au(exe, attendue, profil, SystemTime::now())
    }

    fn verifier_exe_au(
        &mut self,
        exe: &Path,
        attendue: &EmpreinteAttendue,
        profil: &str,
        maintenant: SystemTime,
    ) -> Result<Empreinte, ErreurEmpreinte> {
        let exe_absent = |erreur| match erreur {
            ErreurEmpreinte::Lecture { erreur, .. } if erreur.kind() == io::ErrorKind::NotFound => {
                ErreurEmpreinte::ExeAbsent { exe: exe.to_path_buf() }
            }
            autre => autre,
        };
        let calculs_avant = self.calculs;
        let mut calculee = self.empreinte_au(exe, maintenant).map_err(exe_absent)?;
        if !attendue.correspond(&calculee) && self.calculs == calculs_avant {
            self.oublier(exe);
            calculee = self.empreinte_au(exe, maintenant).map_err(exe_absent)?;
        }
        if attendue.correspond(&calculee) {
            Ok(calculee)
        } else {
            Err(ErreurEmpreinte::Differente {
                exe: exe.to_path_buf(),
                profil: profil.to_string(),
                calculee,
                attendue: *attendue,
            })
        }
    }

    fn empreinte_au(&mut self, chemin: &Path, maintenant: SystemTime) -> Result<Empreinte, ErreurEmpreinte> {
        let erreur_lecture = |erreur| ErreurEmpreinte::Lecture {
            chemin: chemin.to_path_buf(),
            erreur,
        };
        let cle = cle_du_chemin(chemin);
        let mut fichier = File::open(chemin).map_err(erreur_lecture)?;
        let avant = Signature::du_fichier(&fichier).map_err(erreur_lecture)?;
        if let (Some(signature), Some(entree)) = (&avant, self.entrees.get(&cle))
            && entree.valable(signature, maintenant)
        {
            return Ok(entree.empreinte);
        }
        let empreinte = empreinte_lecteur(&mut fichier).map_err(erreur_lecture)?;
        self.calculs += 1;
        // Un fichier modifié pendant la lecture n'est pas mis en cache : son empreinte peut mêler deux états.
        let apres = Signature::du_fichier(&fichier).map_err(erreur_lecture)?;
        match (avant, apres) {
            (Some(signature), Some(apres)) if signature == apres => {
                self.inserer(cle, signature, maintenant, empreinte);
            }
            _ => {
                self.entrees.remove(&cle);
            }
        }
        Ok(empreinte)
    }
}

/// Identité d'un fichier ouvert sous Windows : volume et numéro de fichier, date de changement.
#[cfg(windows)]
mod systeme {
    use std::fs::File;
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx,
    };

    /// `(identifiant, date de changement)` ; `None` pour ce qui ne se lit pas (le fichier n'est alors jamais repris
    /// du cache).
    pub(super) fn identite(fichier: &File) -> (Option<String>, Option<i64>) {
        let poignee = fichier.as_raw_handle() as HANDLE;
        let mut infos = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `poignee` vient d'un `File` ouvert, vivant pendant l'appel ; `infos` est une structure à nous.
        let identifiant = (unsafe { GetFileInformationByHandle(poignee, &mut infos) } != 0).then(|| {
            format!(
                "{:08x}-{:08x}{:08x}",
                infos.dwVolumeSerialNumber, infos.nFileIndexHigh, infos.nFileIndexLow
            )
        });
        let mut base = FILE_BASIC_INFO::default();
        // SAFETY: même poignée ; `base` est une structure à nous, de la taille annoncée, vivante pendant l'appel.
        let lue = unsafe {
            GetFileInformationByHandleEx(
                poignee,
                FileBasicInfo,
                (&raw mut base).cast(),
                size_of::<FILE_BASIC_INFO>() as u32,
            )
        } != 0;
        (identifiant, lue.then_some(base.ChangeTime))
    }
}

#[cfg(not(windows))]
mod systeme {
    pub(super) fn identite(_fichier: &std::fs::File) -> (Option<String>, Option<i64>) {
        (None, None)
    }
}

/// Clé du cache : le chemin rendu absolu (sans accès au disque), ou tel quel si c'est impossible.
fn cle_du_chemin(chemin: &Path) -> PathBuf {
    std::path::absolute(chemin).unwrap_or_else(|_| chemin.to_path_buf())
}

fn en_hex(octets: &[u8]) -> String {
    const CHIFFRES: &[u8; 16] = b"0123456789abcdef";
    let mut sortie = String::with_capacity(octets.len() * 2);
    for octet in octets {
        sortie.push(char::from(CHIFFRES[usize::from(octet >> 4)]));
        sortie.push(char::from(CHIFFRES[usize::from(octet & 0x0f)]));
    }
    sortie
}

/// Lit exactement `N` octets écrits en `2 × N` caractères hexadécimaux.
fn lire_hex<const N: usize>(texte: &str) -> Option<[u8; N]> {
    let caracteres = texte.as_bytes();
    if caracteres.len() != 2 * N {
        return None;
    }
    let mut octets = [0u8; N];
    let (paires, _) = caracteres.as_chunks::<2>();
    for (octet, [fort, faible]) in octets.iter_mut().zip(paires) {
        *octet = (chiffre_hex(*fort)? << 4) | chiffre_hex(*faible)?;
    }
    Some(octets)
}

fn chiffre_hex(caractere: u8) -> Option<u8> {
    match caractere {
        b'0'..=b'9' => Some(caractere - b'0'),
        b'a'..=b'f' => Some(caractere - b'a' + 10),
        b'A'..=b'F' => Some(caractere - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textes::existe;
    use std::fs::{self, OpenOptions};
    use std::io::{Seek, SeekFrom, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Vecteurs de la norme FIPS 180-2.
    const SHA_VIDE: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const SHA_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const SHA_448_BITS: &str = "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1";
    const SHA_MILLION_A: &str = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";

    const HEURE: Duration = Duration::from_secs(60 * 60);

    /// Dossier temporaire propre à un test, sous `%TEMP%`, retiré à la fin du test.
    struct DossierTemp(PathBuf);

    impl DossierTemp {
        fn nouveau(nom: &str) -> Self {
            static COMPTEUR: AtomicUsize = AtomicUsize::new(0);
            let numero = COMPTEUR.fetch_add(1, Ordering::Relaxed);
            let chemin = std::env::temp_dir().join(format!("jlvi-t13-{nom}-{}-{numero}", std::process::id()));
            fs::create_dir_all(&chemin).unwrap();
            Self(chemin)
        }

        fn chemin(&self, nom: &str) -> PathBuf {
            self.0.join(nom)
        }
    }

    impl Drop for DossierTemp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Contenu pseudo-aléatoire reproductible (xorshift).
    fn contenu(taille: usize, graine: u64) -> Vec<u8> {
        let mut x = graine | 1;
        (0..taille)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 24) as u8
            })
            .collect()
    }

    fn date_de(chemin: &Path) -> SystemTime {
        fs::metadata(chemin).unwrap().modified().unwrap()
    }

    fn poser_date(chemin: &Path, date: SystemTime) {
        OpenOptions::new()
            .write(true)
            .open(chemin)
            .unwrap()
            .set_modified(date)
            .unwrap();
    }

    /// Lecteur qui rend de petits morceaux et s'interrompt de temps en temps.
    struct LecteurCapricieux<'a> {
        reste: &'a [u8],
        appels: usize,
    }

    impl Read for LecteurCapricieux<'_> {
        fn read(&mut self, tampon: &mut [u8]) -> io::Result<usize> {
            self.appels += 1;
            if self.appels.is_multiple_of(10) {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            let n = self.reste.len().min(tampon.len()).min(7_777);
            tampon[..n].copy_from_slice(&self.reste[..n]);
            self.reste = &self.reste[n..];
            Ok(n)
        }
    }

    #[test]
    fn empreintes_cles_de_texte_existent() {
        for cle in [
            "refus.empreinte_exe",
            "aide.empreinte_exe",
            "refus.exe_absent",
            "raison.sha_mal_forme",
            "erreur.lecture",
            "erreur.ecriture",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn empreintes_vecteurs_connus() {
        assert_eq!(Empreinte::des_octets(b"").complete(), SHA_VIDE);
        assert_eq!(Empreinte::des_octets(b"abc").complete(), SHA_ABC);
        assert_eq!(
            Empreinte::des_octets(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq").complete(),
            SHA_448_BITS
        );
        assert_eq!(empreinte_lecteur(io::empty()).unwrap().complete(), SHA_VIDE);
        assert_eq!(empreinte_lecteur(&b"abc"[..]).unwrap().complete(), SHA_ABC);
        // Un million de « a », lus en flux sans jamais être en mémoire.
        let million = io::repeat(b'a').take(1_000_000);
        assert_eq!(empreinte_lecteur(million).unwrap().complete(), SHA_MILLION_A);

        let dossier = DossierTemp::nouveau("vecteurs");
        let (vide, abc) = (dossier.chemin("vide.bin"), dossier.chemin("abc.txt"));
        fs::write(&vide, b"").unwrap();
        fs::write(&abc, b"abc").unwrap();
        assert_eq!(empreinte_fichier(&vide).unwrap().complete(), SHA_VIDE);
        assert_eq!(empreinte_fichier(&abc).unwrap().complete(), SHA_ABC);
        let mut cache = CacheEmpreintes::new();
        assert_eq!(cache.empreinte(&vide).unwrap().complete(), SHA_VIDE);
        assert_eq!(cache.empreinte(&abc).unwrap().complete(), SHA_ABC);
    }

    #[test]
    fn empreintes_fichier_de_plusieurs_mo_lu_par_blocs() {
        let dossier = DossierTemp::nouveau("gros");
        let fichier = dossier.chemin("faux-larp.exe");
        // Un peu plus de 5 Mio : ni un multiple du bloc de lecture, ni du bloc SHA-256 de 64 octets.
        let donnees = contenu(5 * 1024 * 1024 + 12_345, 7);
        assert!(donnees.len() > 20 * TAILLE_BLOC);
        fs::write(&fichier, &donnees).unwrap();
        let attendue = Empreinte::des_octets(&donnees);
        assert_eq!(empreinte_fichier(&fichier).unwrap(), attendue);
        assert_eq!(CacheEmpreintes::new().empreinte(&fichier).unwrap(), attendue);
        let capricieux = LecteurCapricieux {
            reste: &donnees,
            appels: 0,
        };
        assert_eq!(empreinte_lecteur(capricieux).unwrap(), attendue);
    }

    #[test]
    fn empreintes_affichage_sur_16_caracteres() {
        let abc = Empreinte::des_octets(b"abc");
        assert_eq!(LONGUEUR_ABREGEE, 16);
        assert_eq!(abc.abregee(), "ba7816bf8f01cfea");
        assert_eq!(abc.complete().len(), LONGUEUR_COMPLETE);
        assert_eq!(abc.to_string(), SHA_ABC);
        assert_eq!(abc.octets()[0], 0xba);
        assert_eq!(format!("{abc:?}"), format!("Empreinte({SHA_ABC})"));
        // Lecture : majuscules (sortie de Get-FileHash) et espaces de bord acceptés.
        assert_eq!(
            Empreinte::lire(&format!(" {}\r\n", SHA_ABC.to_uppercase())).unwrap(),
            abc
        );
        assert_eq!(SHA_ABC.parse::<Empreinte>().unwrap(), abc);
        // JSON : les 64 caractères.
        let json = serde_json::to_string(&abc).unwrap();
        assert_eq!(json, format!("\"{SHA_ABC}\""));
        assert_eq!(serde_json::from_str::<Empreinte>(&json).unwrap(), abc);
        assert!(serde_json::from_str::<Empreinte>("\"ba7816bf8f01cfea\"").is_err());
    }

    #[test]
    fn empreintes_attendue_lue_sur_16_ou_64_caracteres() {
        let abc = Empreinte::des_octets(b"abc");
        assert_eq!(
            EmpreinteAttendue::lire(SHA_ABC).unwrap(),
            EmpreinteAttendue::Complete(abc)
        );
        let debut = EmpreinteAttendue::lire(" BA7816BF8F01CFEA \n").unwrap();
        assert!(matches!(debut, EmpreinteAttendue::Debut(_)));
        assert_eq!(debut.abregee(), "ba7816bf8f01cfea");
        assert_eq!(debut.to_string(), "ba7816bf8f01cfea");
        assert_eq!(EmpreinteAttendue::Complete(abc).to_string(), SHA_ABC);
        assert_eq!(EmpreinteAttendue::Complete(abc).abregee(), "ba7816bf8f01cfea");

        let mal_formees = [
            String::new(),
            "ba7816bf8f01cfe".to_string(),
            "ba7816bf8f01cfea4".to_string(),
            SHA_ABC[..63].to_string(),
            format!("{SHA_ABC}0"),
            "zz7816bf8f01cfea".to_string(),
            "ba7816bf8f01cfé".to_string(),
            "ba78 16bf8f01cfea".to_string(),
            format!("0x{}", &SHA_ABC[..62]),
        ];
        for texte_lu in &mal_formees {
            let erreur = EmpreinteAttendue::lire(texte_lu).unwrap_err();
            assert!(
                matches!(erreur, ErreurEmpreinte::MalFormee),
                "accepté à tort : {texte_lu:?}"
            );
            assert_eq!(erreur.message(), texte("raison.sha_mal_forme"));
            assert!(erreur.aide().is_none());
        }
        // Une empreinte complète ne se contente pas d'un début.
        assert!(matches!(
            Empreinte::lire("ba7816bf8f01cfea"),
            Err(ErreurEmpreinte::MalFormee)
        ));
    }

    #[test]
    fn empreintes_comparaison_complete_ou_debut() {
        let abc = Empreinte::des_octets(b"abc");
        let vide = Empreinte::des_octets(b"");
        let complete = EmpreinteAttendue::Complete(abc);
        let debut: EmpreinteAttendue = "ba7816bf8f01cfea".parse().unwrap();
        assert!(complete.correspond(&abc));
        assert!(debut.correspond(&abc));
        assert!(!complete.correspond(&vide));
        assert!(!debut.correspond(&vide));
        assert!(!EmpreinteAttendue::lire(&SHA_VIDE[..16]).unwrap().correspond(&abc));
    }

    #[test]
    fn empreintes_fichier_modifie_d_un_octet_refuse() {
        let dossier = DossierTemp::nouveau("octet");
        let exe = dossier.chemin("faux-larp.exe");
        let donnees = contenu(3 * 1024 * 1024 + 7, 13);
        fs::write(&exe, &donnees).unwrap();
        let reference = empreinte_fichier(&exe).unwrap();
        let complete = EmpreinteAttendue::Complete(reference);
        let debut = EmpreinteAttendue::lire(&reference.abregee()).unwrap();
        let mut cache = CacheEmpreintes::new();
        assert_eq!(cache.verifier_exe(&exe, &complete, "G7 keep").unwrap(), reference);
        assert_eq!(cache.verifier_exe(&exe, &debut, "G7 keep").unwrap(), reference);

        // Un seul octet change, au milieu ; la taille reste la même. La date est avancée de 2 s pour ne pas
        // dépendre de la précision des dates du disque.
        let date = date_de(&exe);
        let position = donnees.len() / 2;
        {
            let mut fichier = OpenOptions::new().write(true).open(&exe).unwrap();
            fichier.seek(SeekFrom::Start(position as u64)).unwrap();
            fichier.write_all(&[donnees[position] ^ 0x01]).unwrap();
            fichier.set_modified(date + Duration::from_secs(2)).unwrap();
        }
        assert_eq!(fs::metadata(&exe).unwrap().len(), donnees.len() as u64);
        let modifiee = empreinte_fichier(&exe).unwrap();
        assert_ne!(modifiee, reference);

        for attendue in [&complete, &debut] {
            for cache in [&mut cache, &mut CacheEmpreintes::new()] {
                let erreur = cache.verifier_exe(&exe, attendue, "G7 keep").unwrap_err();
                match &erreur {
                    ErreurEmpreinte::Differente { calculee, .. } => assert_eq!(*calculee, modifiee),
                    autre => panic!("refus attendu, obtenu : {autre:?}"),
                }
                let message = erreur.message();
                assert_eq!(
                    message,
                    texte_avec(
                        "refus.empreinte_exe",
                        &[
                            ("exe", &exe.display().to_string()),
                            ("profil", "G7 keep"),
                            ("sha", &modifiee.abregee()),
                            ("sha_attendu", &reference.abregee()),
                        ],
                    )
                );
                assert!(message.starts_with("Refus\u{a0}: "), "{message}");
                assert!(message.contains(&modifiee.abregee()) && message.contains(&reference.abregee()));
                assert_eq!(erreur.to_string(), message);
                assert_eq!(erreur.aide(), Some(texte("aide.empreinte_exe")));
            }
        }
    }

    #[test]
    fn empreintes_cache_reutilise_tant_que_taille_et_date_inchangees() {
        let dossier = DossierTemp::nouveau("cache");
        let fichier = dossier.chemin("faux-larp.exe");
        fs::write(&fichier, contenu(1024 * 1024, 3)).unwrap();
        let mut cache = CacheEmpreintes::new();
        let premiere = cache.empreinte(&fichier).unwrap();
        assert_eq!((cache.calculs, cache.len()), (1, 1));
        for _ in 0..3 {
            assert_eq!(cache.empreinte(&fichier).unwrap(), premiere);
        }
        assert_eq!(
            cache.calculs, 1,
            "le fichier a été relu alors que sa taille et sa date n'ont pas changé"
        );
        cache.oublier(&fichier);
        assert!(cache.is_empty());
        assert_eq!(cache.empreinte(&fichier).unwrap(), premiere);
        assert_eq!(cache.calculs, 2);
    }

    #[test]
    fn empreintes_cache_invalide_quand_la_taille_change() {
        let dossier = DossierTemp::nouveau("taille");
        let fichier = dossier.chemin("faux-larp.exe");
        fs::write(&fichier, b"premier contenu").unwrap();
        let date = date_de(&fichier);
        let mut cache = CacheEmpreintes::new();
        let avant = cache.empreinte(&fichier).unwrap();
        assert_eq!(cache.empreinte(&fichier).unwrap(), avant);
        assert_eq!(cache.calculs, 1);

        // Un octet de plus, et la date remise à l'identique : seule la taille change.
        OpenOptions::new()
            .append(true)
            .open(&fichier)
            .unwrap()
            .write_all(b"!")
            .unwrap();
        poser_date(&fichier, date);
        assert_eq!(date_de(&fichier), date);
        let apres = cache.empreinte(&fichier).unwrap();
        assert_eq!(cache.calculs, 2);
        assert_ne!(apres, avant);
        assert_eq!(apres, Empreinte::des_octets(b"premier contenu!"));
    }

    #[test]
    fn empreintes_cache_invalide_quand_la_date_change() {
        let dossier = DossierTemp::nouveau("date");
        let fichier = dossier.chemin("faux-larp.exe");
        fs::write(&fichier, b"contenu AAAA").unwrap();
        let date = date_de(&fichier);
        let mut cache = CacheEmpreintes::new();
        let avant = cache.empreinte(&fichier).unwrap();
        assert_eq!(cache.calculs, 1);

        // Seule la date change : le fichier est relu.
        poser_date(&fichier, date + Duration::from_secs(1));
        assert_eq!(cache.empreinte(&fichier).unwrap(), avant);
        assert_eq!(cache.calculs, 2);

        // Même taille, date de modification remise, autre contenu : la date de changement a avancé, le fichier est
        // relu (avant la revue de sécurité, point I2, le cache répondait encore).
        fs::write(&fichier, b"contenu BBBB").unwrap();
        poser_date(&fichier, date);
        let apres = cache.empreinte(&fichier).unwrap();
        assert_eq!(cache.calculs, 3);
        assert_eq!(apres, Empreinte::des_octets(b"contenu BBBB"));
    }

    #[test]
    fn empreintes_cache_refait_une_fois_par_jour() {
        let dossier = DossierTemp::nouveau("jour");
        let exe = dossier.chemin("faux-larp.exe");
        fs::write(&exe, b"exe du faux paquet").unwrap();
        let date = date_de(&exe);
        let t0 = SystemTime::now();
        let mut cache = CacheEmpreintes::new();
        let reference = cache.empreinte_au(&exe, t0).unwrap();
        assert_eq!(cache.empreinte_au(&exe, t0 + 23 * HEURE).unwrap(), reference);
        assert_eq!(cache.calculs, 1);

        // Au bout d'un jour, le fichier est relu en entier, même inchangé.
        let attendue = EmpreinteAttendue::Complete(reference);
        assert_eq!(
            cache
                .verifier_exe_au(&exe, &attendue, "H6", t0 + VALIDITE_CACHE)
                .unwrap(),
            reference
        );
        assert_eq!(cache.calculs, 2);

        // Modification furtive (même taille, date de modification remise) : vue tout de suite par la date de
        // changement, et refusée après un seul recalcul. Une courte attente garantit une date de changement
        // différente (Windows date les fichiers au tic d'horloge près).
        std::thread::sleep(Duration::from_millis(50));
        fs::write(&exe, b"exe du faux paquXt").unwrap();
        poser_date(&exe, date);
        let erreur = cache
            .verifier_exe_au(&exe, &attendue, "H6", t0 + VALIDITE_CACHE)
            .unwrap_err();
        assert!(matches!(erreur, ErreurEmpreinte::Differente { .. }));
        assert_eq!(
            cache.calculs, 3,
            "un refus après recalcul ne doit pas relire le fichier une seconde fois"
        );

        // Horloge reculée : l'empreinte en cache n'est plus valable.
        cache.empreinte_au(&exe, t0).unwrap();
        assert_eq!(cache.calculs, 4);
    }

    #[test]
    fn empreintes_refus_toujours_apres_lecture_complete() {
        let dossier = DossierTemp::nouveau("relecture");
        let exe = dossier.chemin("faux-larp.exe");
        fs::write(&exe, b"exe conforme").unwrap();
        let mut cache = CacheEmpreintes::new();
        let reference = cache.empreinte(&exe).unwrap();
        // Cache abîmé : la bonne taille et la bonne date, mais une autre empreinte.
        cache
            .entrees
            .values_mut()
            .for_each(|entree| entree.empreinte = Empreinte::des_octets(b"autre"));
        let attendue = EmpreinteAttendue::Complete(reference);
        assert_eq!(cache.verifier_exe(&exe, &attendue, "G7 keep").unwrap(), reference);
        assert_eq!(cache.calculs, 2);
    }

    #[test]
    fn empreintes_cache_enregistre_et_recharge() {
        let dossier = DossierTemp::nouveau("json");
        let exe = dossier.chemin("faux-larp.exe");
        let fichier_cache = dossier.chemin("empreintes.json");
        fs::write(&exe, contenu(200_000, 5)).unwrap();
        let mut cache = CacheEmpreintes::new();
        let reference = cache.empreinte(&exe).unwrap();
        cache.enregistrer(&fichier_cache).unwrap();
        assert!(!dossier.chemin("empreintes.json.partiel").exists());
        assert!(
            fs::read_to_string(&fichier_cache)
                .unwrap()
                .contains(&reference.complete())
        );

        let mut recharge = CacheEmpreintes::charger(&fichier_cache);
        assert_eq!(recharge.len(), 1);
        assert_eq!(recharge.empreinte(&exe).unwrap(), reference);
        assert_eq!(recharge.calculs, 0, "le cache rechargé aurait dû éviter la relecture");
        // Réécriture par-dessus un cache existant.
        recharge.enregistrer(&fichier_cache).unwrap();
        assert_eq!(CacheEmpreintes::charger(&fichier_cache).len(), 1);

        // Absent ou abîmé : cache vide, sans erreur.
        assert!(CacheEmpreintes::charger(&dossier.chemin("absent.json")).is_empty());
        let abime = dossier.chemin("abime.json");
        fs::write(&abime, "{ pas du json").unwrap();
        assert!(CacheEmpreintes::charger(&abime).is_empty());

        // Dossier absent : erreur d'écriture en français.
        let impossible = dossier.chemin("absent").join("empreintes.json");
        let erreur = cache.enregistrer(&impossible).unwrap_err();
        assert!(matches!(erreur, ErreurEmpreinte::Ecriture { .. }));
        assert!(
            erreur.message().starts_with("Impossible d'écrire "),
            "{}",
            erreur.message()
        );
    }

    /// I2 : un autre fichier mis à la même place, avec la même taille et la même date de modification, n'est pas
    /// repris du cache (son numéro de fichier diffère).
    #[test]
    fn empreintes_cache_ne_reprend_pas_un_autre_fichier_a_la_meme_place() {
        let dossier = DossierTemp::nouveau("remplace");
        let exe = dossier.chemin("faux-larp.exe");
        fs::write(&exe, b"exe d'origine").unwrap();
        let date = date_de(&exe);
        let mut cache = CacheEmpreintes::new();
        let origine = cache.empreinte(&exe).unwrap();
        let remplacant = dossier.chemin("remplacant.exe");
        fs::write(&remplacant, b"exe remplacant").unwrap();
        poser_date(&remplacant, date);
        fs::remove_file(&exe).unwrap();
        fs::rename(&remplacant, &exe).unwrap();
        assert_eq!(date_de(&exe), date);
        let apres = cache.empreinte(&exe).unwrap();
        assert_eq!(cache.calculs, 2);
        assert_ne!(apres, origine);
        assert_eq!(apres, Empreinte::des_octets(b"exe remplacant"));
    }

    /// Un cache écrit avant la revue de sécurité (sans identifiant ni date de changement) n'est plus repris.
    #[test]
    fn empreintes_cache_ancien_sans_identifiant_relu() {
        let dossier = DossierTemp::nouveau("ancien");
        let exe = dossier.chemin("faux-larp.exe");
        fs::write(&exe, b"exe").unwrap();
        let mut cache = CacheEmpreintes::new();
        cache.empreinte(&exe).unwrap();
        for entree in cache.entrees.values_mut() {
            entree.identifiant = None;
            entree.change = None;
        }
        cache.empreinte(&exe).unwrap();
        assert_eq!(cache.calculs, 2);
    }

    /// M6 : un `empreintes.json.partiel` posé d'avance (ici un lien physique vers un autre fichier) n'est jamais
    /// suivi : l'enregistrement écrit dans un fichier temporaire neuf, puis le renomme.
    #[test]
    fn empreintes_enregistrement_ne_suit_pas_un_fichier_partiel_pose_d_avance() {
        let dossier = DossierTemp::nouveau("partiel");
        let victime = dossier.chemin("victime.txt");
        fs::write(&victime, b"ne pas toucher").unwrap();
        fs::hard_link(&victime, dossier.chemin("empreintes.json.partiel")).unwrap();
        let exe = dossier.chemin("faux-larp.exe");
        fs::write(&exe, b"exe").unwrap();
        let mut cache = CacheEmpreintes::new();
        cache.empreinte(&exe).unwrap();
        let fichier = dossier.chemin("empreintes.json");
        cache.enregistrer(&fichier).unwrap();
        assert_eq!(fs::read(&victime).unwrap(), b"ne pas toucher");
        assert_eq!(CacheEmpreintes::charger(&fichier).len(), 1);
    }

    #[test]
    fn empreintes_exe_absent_refuse() {
        let dossier = DossierTemp::nouveau("absent");
        let exe = dossier.chemin("absent.exe");
        let attendue = EmpreinteAttendue::lire(SHA_ABC).unwrap();
        let erreur = CacheEmpreintes::new()
            .verifier_exe(&exe, &attendue, "G7 keep")
            .unwrap_err();
        assert!(matches!(erreur, ErreurEmpreinte::ExeAbsent { .. }));
        assert_eq!(
            erreur.message(),
            texte_avec("refus.exe_absent", &[("exe", &exe.display().to_string())])
        );
        let erreur = empreinte_fichier(&exe).unwrap_err();
        assert!(matches!(erreur, ErreurEmpreinte::Lecture { .. }));
        assert!(
            erreur.message().starts_with("Impossible de lire "),
            "{}",
            erreur.message()
        );
    }
}
