//! Vérification d'un téléchargement par son empreinte SHA-256, en lecture seule et sans réseau.
//!
//! Idée reprise de la proposition vodka #1347 (« verify a signed SHA256SUMS.txt before installing an update ») : le
//! lanceur vodka télécharge ses mises à jour et les compare à `SHA256SUMS.txt`. JLVI ne télécharge rien et ne se met
//! jamais à jour (S4) : c'est l'utilisateur qui télécharge un paquet de couche ou une version de JLVI. Ce module lui
//! permet de vérifier ce qu'il a téléchargé, sans PowerShell :
//!
//! - [`verifier_liste`] lit une liste d'empreintes (`SHA256SUMS.txt`, `MiniXS.exe.sha256`…) et relit en entier chaque
//!   fichier qu'elle nomme, dans le dossier de la liste : conforme, différent, absent, refusé ou illisible ;
//! - [`verifier_un_fichier`] compare un seul fichier à une empreinte collée.
//!
//! Formats lus : `<64 hexadécimaux>  <nom>` et `<64 hexadécimaux> *<nom>` (`sha256sum`, casse de l'empreinte ignorée),
//! et `SHA256 (<nom>) = <64 hexadécimaux>` (`shasum --tag`) ; BOM, fins de ligne CRLF, lignes vides et commentaires
//! `#` ignorés. Une autre ligne est comptée illisible. Un nom est relatif au dossier de la liste : un chemin absolu, un
//! lecteur, `..`, un flux NTFS (`:`), un caractère de contrôle ou un lien (le fichier ou un dossier sur son chemin)
//! sont refusés sans être lus. Un nom qui n'est pas un fichier de ce dossier (`larp.exe (inside both zips)`, note de
//! la liste de larp) est absent : il n'est pas vérifié, ce n'est pas un échec.
//!
//! La signature de la liste que propose #1347 (Ed25519 sur `SHA256SUMS.txt`) n'est pas vérifiée : il faudrait la clé
//! publique de chaque auteur de paquet. Une liste prouve qu'un fichier est intact, pas qui l'a publié ; elle doit
//! venir de la même page des versions que le fichier.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use crate::empreintes::{self, Empreinte, ErreurEmpreinte};
use crate::nombres;
use crate::textes::{texte, texte_avec};

/// Taille au plus d'une liste d'empreintes lue : 1 Mio (une liste réelle fait quelques centaines d'octets).
pub const TAILLE_MAX_LISTE: u64 = 1024 * 1024;
/// Entrées au plus vérifiées dans une liste ; les suivantes sont comptées illisibles.
pub const ENTREES_MAX: usize = 4096;
/// Longueur d'une empreinte SHA-256 en hexadécimal.
const LONGUEUR_HEX: usize = 64;
/// `ERROR_INVALID_NAME` (`winerror.h`) : un nom que Windows refuse (`?`, `*`…) ne peut pas être un fichier présent.
const ERREUR_NOM_INVALIDE: i32 = 123;
/// Attribut Windows d'un point d'analyse (lien symbolique, jonction).
#[cfg(windows)]
const ATTRIBUT_POINT_D_ANALYSE: u32 = 0x400;

/// Une ligne lue d'une liste : le nom du fichier, tel qu'écrit, et son empreinte annoncée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entree {
    pub nom: String,
    pub attendue: Empreinte,
}

/// Une liste lue : ses entrées, et le nombre de lignes sans empreinte lisible.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Liste {
    pub entrees: Vec<Entree>,
    pub illisibles: usize,
}

/// Lit le texte d'une liste d'empreintes. Ne lit aucun fichier.
pub fn lire_liste(contenu: &str) -> Liste {
    let mut liste = Liste::default();
    let contenu = contenu.strip_prefix('\u{feff}').unwrap_or(contenu);
    for ligne in contenu.lines() {
        let ligne = ligne.trim();
        if ligne.is_empty() || ligne.starts_with('#') {
            continue;
        }
        match lire_ligne(ligne) {
            Some(entree) if liste.entrees.len() < ENTREES_MAX => liste.entrees.push(entree),
            _ => liste.illisibles += 1,
        }
    }
    liste
}

/// `<empreinte>  <nom>`, `<empreinte> *<nom>` ou `SHA256 (<nom>) = <empreinte>`.
fn lire_ligne(ligne: &str) -> Option<Entree> {
    if let Some(reste) = ligne.strip_prefix("SHA256 (") {
        let (nom, empreinte) = reste.rsplit_once(") = ")?;
        return entree(nom, empreinte);
    }
    let empreinte = ligne.get(..LONGUEUR_HEX)?;
    let reste = ligne.get(LONGUEUR_HEX..)?;
    let nom = reste.strip_prefix("  ").or_else(|| reste.strip_prefix(" *"))?;
    entree(nom, empreinte)
}

fn entree(nom: &str, empreinte: &str) -> Option<Entree> {
    if nom.is_empty() || empreinte.len() != LONGUEUR_HEX || !empreinte.bytes().all(|octet| octet.is_ascii_hexdigit()) {
        return None;
    }
    Some(Entree {
        nom: nom.to_owned(),
        attendue: Empreinte::lire(empreinte).ok()?,
    })
}

/// Chemin relatif sûr d'un nom de la liste ; `None` pour un nom absolu, avec un lecteur ou un flux NTFS (`:`), `..`,
/// un caractère de contrôle, ou vide. Un `./` de tête est permis.
fn chemin_relatif(nom: &str) -> Option<PathBuf> {
    let nom = nom
        .strip_prefix("./")
        .or_else(|| nom.strip_prefix(".\\"))
        .unwrap_or(nom);
    if nom.is_empty() || nom.contains(':') || nom.chars().any(char::is_control) {
        return None;
    }
    let mut chemin = PathBuf::new();
    for composant in Path::new(nom).components() {
        match composant {
            Component::Normal(partie) => chemin.push(partie),
            Component::Prefix(_) | Component::RootDir | Component::CurDir | Component::ParentDir => return None,
        }
    }
    (!chemin.as_os_str().is_empty()).then_some(chemin)
}

/// Ce qu'a donné un fichier de la liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Etat {
    /// Relu en entier : l'empreinte est celle annoncée.
    Conforme,
    /// Relu en entier : l'empreinte n'est pas celle annoncée.
    Differente { calculee: Empreinte },
    /// Pas de fichier de ce nom dans le dossier de la liste : non vérifié.
    Absent,
    /// Nom refusé (chemin absolu, `..`, lecteur, flux) ou lien sur son chemin : non lu.
    Refuse,
    /// Présent, mais la lecture a échoué : non vérifié ; `detail` est le message système.
    Illisible { detail: String },
}

/// Un fichier de la liste et ce qu'il a donné.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resultat {
    pub nom: String,
    pub attendue: Empreinte,
    pub etat: Etat,
}

impl Resultat {
    /// Ligne affichée pour ce fichier.
    pub fn texte(&self) -> String {
        let fichier = ("fichier", self.nom.as_str());
        match &self.etat {
            Etat::Conforme => texte_avec("sommes.conforme", &[fichier]),
            Etat::Differente { calculee } => texte_avec(
                "sommes.differente",
                &[
                    fichier,
                    ("sha", &calculee.abregee()),
                    ("sha_attendu", &self.attendue.abregee()),
                ],
            ),
            Etat::Absent => texte_avec("sommes.absent", &[fichier]),
            Etat::Refuse => texte_avec("sommes.refuse", &[fichier]),
            Etat::Illisible { detail } => texte_avec("sommes.illisible", &[fichier, ("detail", detail)]),
        }
    }
}

/// Verdict d'une vérification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Au moins un fichier vérifié, et tous ceux qui sont présents ont l'empreinte annoncée.
    Conforme,
    /// Au moins un fichier n'a pas l'empreinte annoncée : ne pas l'utiliser.
    Differente,
    /// Aucun fichier différent, mais un fichier présent n'a pas pu être vérifié (illisible, ou refusé).
    Incomplete,
    /// Aucun fichier nommé n'est dans le dossier : rien n'a été vérifié.
    RienAVerifier,
}

/// Résultat d'une vérification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verification {
    /// La liste lue ; `None` pour un seul fichier comparé à une empreinte collée.
    pub liste: Option<PathBuf>,
    pub resultats: Vec<Resultat>,
    /// Lignes de la liste sans empreinte lisible, ignorées.
    pub illisibles: usize,
}

impl Verification {
    /// Fichiers relus en entier (conformes ou différents).
    pub fn verifies(&self) -> usize {
        self.resultats
            .iter()
            .filter(|resultat| matches!(resultat.etat, Etat::Conforme | Etat::Differente { .. }))
            .count()
    }

    pub fn verdict(&self) -> Verdict {
        let etats = || self.resultats.iter().map(|resultat| &resultat.etat);
        if etats().any(|etat| matches!(etat, Etat::Differente { .. })) {
            Verdict::Differente
        } else if etats().any(|etat| matches!(etat, Etat::Illisible { .. } | Etat::Refuse)) {
            Verdict::Incomplete
        } else if self.verifies() > 0 {
            Verdict::Conforme
        } else {
            Verdict::RienAVerifier
        }
    }

    /// Phrase du verdict. Pour un seul fichier, celles de « Vérifier un fichier téléchargé » de la page À propos.
    pub fn texte_du_verdict(&self) -> String {
        match (self.verdict(), self.liste.is_some()) {
            (Verdict::Conforme, false) => texte("a_propos.empreintes_identiques"),
            (Verdict::Differente, false) => texte("a_propos.empreintes_differentes"),
            (Verdict::Conforme, true) => texte_avec(
                "sommes.verdict.conforme",
                &[("nombre", &nombres::entier(self.verifies()))],
            ),
            (Verdict::Differente, true) => texte("sommes.verdict.different"),
            (Verdict::Incomplete, _) => texte("sommes.verdict.incomplet"),
            (Verdict::RienAVerifier, _) => texte("sommes.verdict.rien"),
        }
    }

    /// Une ligne par fichier, puis les lignes illisibles s'il y en a, puis le verdict.
    pub fn lignes(&self) -> Vec<String> {
        let mut lignes: Vec<String> = self.resultats.iter().map(Resultat::texte).collect();
        if self.illisibles > 0 {
            lignes.push(texte_avec(
                "sommes.lignes_illisibles",
                &[("nombre", &nombres::entier(self.illisibles))],
            ));
        }
        lignes.push(self.texte_du_verdict());
        lignes
    }
}

/// Ce qui empêche la vérification elle-même ; [`ErreurSommes::message`] donne le texte à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurSommes {
    /// Lecture impossible ; `detail` est le message système.
    Lecture { chemin: PathBuf, detail: String },
    /// Ce n'est pas un simple fichier (dossier, lien, jonction, absent).
    PasUnFichier { chemin: PathBuf },
    /// Plus grand que [`TAILLE_MAX_LISTE`] : ce n'est pas une liste d'empreintes.
    TropGrande { chemin: PathBuf },
    /// Aucune ligne d'empreinte lisible.
    Vide { chemin: PathBuf },
    /// L'empreinte collée n'a pas 64 caractères hexadécimaux.
    EmpreinteMalFormee,
}

impl ErreurSommes {
    pub fn message(&self) -> String {
        let chemin = |chemin: &Path| chemin.display().to_string();
        match self {
            Self::Lecture { chemin: lu, detail } => {
                texte_avec("erreur.lecture", &[("chemin", &chemin(lu)), ("detail", detail)])
            }
            Self::PasUnFichier { chemin: lu } => texte_avec("sommes.erreur.pas_un_fichier", &[("chemin", &chemin(lu))]),
            Self::TropGrande { chemin: lu } => texte_avec(
                "sommes.erreur.trop_grande",
                &[
                    ("chemin", &chemin(lu)),
                    ("limite_mo", &nombres::entier(TAILLE_MAX_LISTE / (1024 * 1024))),
                ],
            ),
            Self::Vide { chemin: lu } => texte_avec("sommes.erreur.vide", &[("chemin", &chemin(lu))]),
            Self::EmpreinteMalFormee => texte("a_propos.empreinte_mal_formee"),
        }
    }
}

impl std::fmt::Display for ErreurSommes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ErreurSommes {}

/// Vérifie chaque fichier nommé par la liste `liste`, dans le dossier de la liste. Ne fait que lire.
pub fn verifier_liste(liste: &Path) -> Result<Verification, ErreurSommes> {
    let meta = simple_fichier(liste)?;
    if meta.len() > TAILLE_MAX_LISTE {
        return Err(ErreurSommes::TropGrande {
            chemin: liste.to_path_buf(),
        });
    }
    let octets = fs::read(liste).map_err(|erreur| lecture(liste, &erreur))?;
    let lue = lire_liste(&String::from_utf8_lossy(&octets));
    if lue.entrees.is_empty() {
        return Err(ErreurSommes::Vide {
            chemin: liste.to_path_buf(),
        });
    }
    let dossier = liste.parent().unwrap_or_else(|| Path::new(""));
    let resultats = lue
        .entrees
        .into_iter()
        .map(|entree| Resultat {
            etat: etat_du_fichier(dossier, &entree),
            nom: entree.nom,
            attendue: entree.attendue,
        })
        .collect();
    Ok(Verification {
        liste: Some(liste.to_path_buf()),
        resultats,
        illisibles: lue.illisibles,
    })
}

/// Compare le fichier `fichier` à l'empreinte collée `attendue` (64 caractères hexadécimaux, majuscules permises).
pub fn verifier_un_fichier(fichier: &Path, attendue: &str) -> Result<Verification, ErreurSommes> {
    let attendue = Empreinte::lire(attendue).map_err(|_| ErreurSommes::EmpreinteMalFormee)?;
    simple_fichier(fichier)?;
    let etat = match empreintes::empreinte_fichier(fichier) {
        Ok(calculee) if calculee == attendue => Etat::Conforme,
        Ok(calculee) => Etat::Differente { calculee },
        Err(erreur) => {
            return Err(ErreurSommes::Lecture {
                chemin: fichier.to_path_buf(),
                detail: detail_de(&erreur),
            });
        }
    };
    let nom = fichier.file_name().map_or_else(
        || fichier.display().to_string(),
        |nom| nom.to_string_lossy().into_owned(),
    );
    Ok(Verification {
        liste: None,
        resultats: vec![Resultat { nom, attendue, etat }],
        illisibles: 0,
    })
}

/// Ce qu'a donné le fichier d'une entrée, cherché sous `dossier` sans suivre de lien.
fn etat_du_fichier(dossier: &Path, entree: &Entree) -> Etat {
    let Some(relatif) = chemin_relatif(&entree.nom) else {
        return Etat::Refuse;
    };
    let mut chemin = dossier.to_path_buf();
    let mut meta = None;
    for partie in relatif.iter() {
        chemin.push(partie);
        match fs::symlink_metadata(&chemin) {
            Ok(lue) if est_lien(&lue) => return Etat::Refuse,
            Ok(lue) => meta = Some(lue),
            Err(erreur) if introuvable(&erreur) => return Etat::Absent,
            Err(erreur) => {
                return Etat::Illisible {
                    detail: erreur.to_string(),
                };
            }
        }
    }
    if !meta.is_some_and(|meta| meta.is_file()) {
        return Etat::Absent;
    }
    match empreintes::empreinte_fichier(&chemin) {
        Ok(calculee) if calculee == entree.attendue => Etat::Conforme,
        Ok(calculee) => Etat::Differente { calculee },
        Err(erreur) => Etat::Illisible {
            detail: detail_de(&erreur),
        },
    }
}

/// Un simple fichier, ni dossier ni lien.
fn simple_fichier(chemin: &Path) -> Result<Metadata, ErreurSommes> {
    let pas_un_fichier = || ErreurSommes::PasUnFichier {
        chemin: chemin.to_path_buf(),
    };
    match fs::symlink_metadata(chemin) {
        Ok(meta) if meta.is_file() && !est_lien(&meta) => Ok(meta),
        Ok(_) => Err(pas_un_fichier()),
        Err(erreur) if introuvable(&erreur) => Err(pas_un_fichier()),
        Err(erreur) => Err(lecture(chemin, &erreur)),
    }
}

/// Absent, ou un nom que Windows refuse : il n'y a pas de tel fichier.
fn introuvable(erreur: &io::Error) -> bool {
    erreur.kind() == ErrorKind::NotFound || erreur.raw_os_error() == Some(ERREUR_NOM_INVALIDE)
}

fn lecture(chemin: &Path, erreur: &io::Error) -> ErreurSommes {
    ErreurSommes::Lecture {
        chemin: chemin.to_path_buf(),
        detail: erreur.to_string(),
    }
}

fn detail_de(erreur: &ErreurEmpreinte) -> String {
    match erreur {
        ErreurEmpreinte::Lecture { erreur, .. } => erreur.to_string(),
        autre => autre.message(),
    }
}

/// Lien symbolique ou point d'analyse (jonction) : jamais suivi.
fn est_lien(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & ATTRIBUT_POINT_D_ANALYSE != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

#[cfg(test)]
mod tests;
