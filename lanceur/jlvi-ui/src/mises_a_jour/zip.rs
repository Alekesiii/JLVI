//! Décompression d'un zip de version vérifié, sans crate de zip : le répertoire central est lu ici, les données
//! « deflate » sont décompressées par `miniz_oxide` (déjà dans `Cargo.lock`, tirée par Tauri), en flux.
//!
//! Prudence, même pour un zip dont l'empreinte est vérifiée :
//! - zip simple seulement : un seul disque, ni zip64, ni chiffrement, méthodes 0 (stockée) et 8 (deflate) ;
//! - noms : relatifs, `/` comme séparateur, ni `\`, ni `:` (lecteur, flux NTFS), ni `.` ou `..`, ni composant vide,
//!   ni caractère de contrôle, ni nom réservé de Windows (`CON`, `NUL`, `COM1`…), ni point ou blanc final ; en UTF-8
//!   (drapeau 11) ou en ASCII ; aucun nom en double, casse ignorée ;
//! - tailles : [`ENTREES_MAX`] entrées, [`TAILLE_FICHIER_MAX`] par fichier, [`TAILLE_TOTALE_MAX`] en tout ; la taille
//!   écrite doit être celle annoncée, et le CRC-32 aussi ;
//! - écriture : chaque fichier est créé (`create_new`), jamais remplacé, sous le dossier donné, qui vient d'être créé.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use jlvi_core::textes::{texte, texte_avec};
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

/// Entrées au plus (180 dans la v0.6.0).
pub const ENTREES_MAX: usize = 20_000;
/// Taille décompressée au plus d'un fichier (28 Mio pour `jlvi.exe` 0.6.0).
pub const TAILLE_FICHIER_MAX: u64 = 1024 * 1024 * 1024;
/// Taille décompressée au plus de tout le zip.
pub const TAILLE_TOTALE_MAX: u64 = 2 * 1024 * 1024 * 1024;
/// Longueur au plus d'un nom d'entrée.
const NOM_MAX: usize = 240;
const BLOC: usize = 64 * 1024;

const SIGNATURE_FIN: u32 = 0x0605_4b50;
const SIGNATURE_CENTRALE: u32 = 0x0201_4b50;
const SIGNATURE_LOCALE: u32 = 0x0403_4b50;
/// Noms réservés de Windows, avec ou sans extension.
const NOMS_RESERVES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Ce qui refuse un zip ; [`ErreurZip::message`] donne la raison à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurZip {
    /// Lecture ou écriture impossible (message système).
    Fichier(String),
    /// Pas un zip simple : tronqué, zip64, plusieurs disques, structure incohérente.
    Format,
    /// Nom d'entrée refusé.
    Nom(String),
    /// Nom en double (casse ignorée).
    Doublon(String),
    /// Entrée chiffrée.
    Chiffre(String),
    /// Méthode de compression autre que 0 ou 8.
    Methode(String),
    /// Trop d'entrées, fichier ou total trop grand.
    TropGrand,
    /// Contenu différent de ce qu'annonce le répertoire central (taille, CRC, données deflate fausses).
    Altere(String),
}

impl ErreurZip {
    pub fn message(&self) -> String {
        let fichier = |nom: &str| -> String { super::texte_brut(nom, 200) };
        match self {
            Self::Fichier(detail) => detail.clone(),
            Self::Format => texte("maj.zip.format"),
            Self::Nom(nom) => texte_avec("maj.zip.nom_refuse", &[("fichier", &fichier(nom))]),
            Self::Doublon(nom) => texte_avec("maj.zip.doublon", &[("fichier", &fichier(nom))]),
            Self::Chiffre(nom) => texte_avec("maj.zip.chiffre", &[("fichier", &fichier(nom))]),
            Self::Methode(nom) => texte_avec("maj.zip.methode", &[("fichier", &fichier(nom))]),
            Self::TropGrand => texte("maj.zip.trop_grand"),
            Self::Altere(nom) => texte_avec("maj.zip.altere", &[("fichier", &fichier(nom))]),
        }
    }
}

impl From<io::Error> for ErreurZip {
    fn from(erreur: io::Error) -> Self {
        if erreur.kind() == io::ErrorKind::UnexpectedEof {
            Self::Format
        } else {
            Self::Fichier(erreur.to_string())
        }
    }
}

/// Une entrée du répertoire central.
#[derive(Debug, Clone)]
struct Entree {
    nom: String,
    relatif: Option<PathBuf>,
    methode: u16,
    crc: u32,
    taille_compressee: u64,
    taille: u64,
    position_locale: u64,
}

fn u16_de(octets: &[u8], position: usize) -> u16 {
    u16::from_le_bytes([octets[position], octets[position + 1]])
}

fn u32_de(octets: &[u8], position: usize) -> u32 {
    u32::from_le_bytes([
        octets[position],
        octets[position + 1],
        octets[position + 2],
        octets[position + 3],
    ])
}

/// Nom d'entrée contrôlé : chemin relatif à créer, ou `None` pour un dossier (nom finissant par `/`).
fn chemin_d_entree(nom: &str) -> Result<Option<PathBuf>, ErreurZip> {
    let refus = || ErreurZip::Nom(nom.to_owned());
    if nom.is_empty()
        || nom.len() > NOM_MAX
        || nom.starts_with('/')
        || nom.contains(['\\', ':'])
        || nom
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err(refus());
    }
    let (corps, dossier) = match nom.strip_suffix('/') {
        Some(corps) => (corps, true),
        None => (nom, false),
    };
    let mut chemin = PathBuf::new();
    for composant in corps.split('/') {
        let base = composant
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_uppercase();
        if composant.is_empty()
            || composant == "."
            || composant == ".."
            || composant.ends_with(['.', ' '])
            || NOMS_RESERVES.contains(&base.as_str())
        {
            return Err(refus());
        }
        chemin.push(composant);
    }
    Ok((!dossier).then_some(chemin))
}

/// Lit le répertoire central d'un zip simple.
fn lire_repertoire<R: Read + Seek>(zip: &mut R) -> Result<Vec<Entree>, ErreurZip> {
    let longueur = zip.seek(SeekFrom::End(0))?;
    // Fin du répertoire central : 22 octets, plus un commentaire de 65 535 octets au plus.
    let fenetre = longueur.min(22 + 65_535);
    if fenetre < 22 {
        return Err(ErreurZip::Format);
    }
    zip.seek(SeekFrom::Start(longueur - fenetre))?;
    let mut fin = vec![0u8; usize::try_from(fenetre).map_err(|_| ErreurZip::Format)?];
    zip.read_exact(&mut fin)?;
    let position = (0..=fin.len() - 22)
        .rev()
        .find(|&p| u32_de(&fin, p) == SIGNATURE_FIN && p + 22 + usize::from(u16_de(&fin, p + 20)) == fin.len())
        .ok_or(ErreurZip::Format)?;
    let disque = u16_de(&fin, position + 4);
    let disque_central = u16_de(&fin, position + 6);
    let entrees_disque = u16_de(&fin, position + 8);
    let entrees = u16_de(&fin, position + 10);
    let taille_centrale = u32_de(&fin, position + 12);
    let debut_central = u32_de(&fin, position + 16);
    // Zip64 (valeurs à 0xFFFF / 0xFFFFFFFF) et zips sur plusieurs disques : refusés.
    if disque != 0
        || disque_central != 0
        || entrees_disque != entrees
        || entrees == u16::MAX
        || taille_centrale == u32::MAX
        || debut_central == u32::MAX
    {
        return Err(ErreurZip::Format);
    }
    if usize::from(entrees) > ENTREES_MAX {
        return Err(ErreurZip::TropGrand);
    }
    let fin_centrale = u64::from(debut_central) + u64::from(taille_centrale);
    if fin_centrale > longueur - fenetre + position as u64 {
        return Err(ErreurZip::Format);
    }
    zip.seek(SeekFrom::Start(u64::from(debut_central)))?;
    let mut central = vec![0u8; taille_centrale as usize];
    zip.read_exact(&mut central)?;

    let mut liste = Vec::with_capacity(usize::from(entrees));
    let mut vus = HashSet::new();
    let mut total: u64 = 0;
    let mut p = 0usize;
    for _ in 0..entrees {
        if p + 46 > central.len() || u32_de(&central, p) != SIGNATURE_CENTRALE {
            return Err(ErreurZip::Format);
        }
        let drapeaux = u16_de(&central, p + 8);
        let methode = u16_de(&central, p + 10);
        let crc = u32_de(&central, p + 16);
        let taille_compressee = u32_de(&central, p + 20);
        let taille = u32_de(&central, p + 24);
        let longueur_nom = usize::from(u16_de(&central, p + 28));
        let longueur_extra = usize::from(u16_de(&central, p + 30));
        let longueur_commentaire = usize::from(u16_de(&central, p + 32));
        let disque_debut = u16_de(&central, p + 34);
        let position_locale = u32_de(&central, p + 42);
        let suivant = p + 46 + longueur_nom + longueur_extra + longueur_commentaire;
        if suivant > central.len() {
            return Err(ErreurZip::Format);
        }
        let octets_nom = &central[p + 46..p + 46 + longueur_nom];
        let nom = match std::str::from_utf8(octets_nom) {
            // Sans le drapeau 11 (UTF-8), seul un nom ASCII est sûr (sinon, page de code 437).
            Ok(nom) if drapeaux & 0x0800 != 0 || nom.is_ascii() => nom.to_owned(),
            _ => return Err(ErreurZip::Nom(String::from_utf8_lossy(octets_nom).into_owned())),
        };
        if taille_compressee == u32::MAX || taille == u32::MAX || position_locale == u32::MAX || disque_debut != 0 {
            return Err(ErreurZip::Format);
        }
        if drapeaux & 0x0001 != 0 || drapeaux & 0x0040 != 0 {
            return Err(ErreurZip::Chiffre(nom));
        }
        if methode != 0 && methode != 8 {
            return Err(ErreurZip::Methode(nom));
        }
        let relatif = chemin_d_entree(&nom)?;
        let cle = nom.trim_end_matches('/').to_lowercase();
        if !vus.insert(cle) {
            return Err(ErreurZip::Doublon(nom));
        }
        if u64::from(taille) > TAILLE_FICHIER_MAX {
            return Err(ErreurZip::TropGrand);
        }
        total += u64::from(taille);
        if total > TAILLE_TOTALE_MAX {
            return Err(ErreurZip::TropGrand);
        }
        if methode == 0 && taille != taille_compressee {
            return Err(ErreurZip::Altere(nom));
        }
        if relatif.is_none() && taille != 0 {
            return Err(ErreurZip::Nom(nom));
        }
        liste.push(Entree {
            nom,
            relatif,
            methode,
            crc,
            taille_compressee: u64::from(taille_compressee),
            taille: u64::from(taille),
            position_locale: u64::from(position_locale),
        });
        p = suivant;
    }
    // Aucun fichier ne doit être aussi le dossier d'un autre (« a » et « a/b ») : refus, comme un doublon.
    let fichiers: HashSet<String> = liste
        .iter()
        .filter(|entree| entree.relatif.is_some())
        .map(|entree| entree.nom.to_lowercase())
        .collect();
    for entree in &liste {
        let nom = entree.nom.trim_end_matches('/').to_lowercase();
        let mut debut = 0;
        while let Some(barre) = nom[debut..].find('/') {
            if fichiers.contains(&nom[..debut + barre]) {
                return Err(ErreurZip::Doublon(entree.nom.clone()));
            }
            debut += barre + 1;
        }
    }
    Ok(liste)
}

/// Table du CRC-32 (polynôme 0xEDB88320, celui des zips).
fn table_crc() -> [u32; 256] {
    let mut table = [0u32; 256];
    for (rang, case) in table.iter_mut().enumerate() {
        let mut valeur = rang as u32;
        for _ in 0..8 {
            valeur = if valeur & 1 != 0 {
                0xEDB8_8320 ^ (valeur >> 1)
            } else {
                valeur >> 1
            };
        }
        *case = valeur;
    }
    table
}

/// CRC-32 en flux.
struct Crc32 {
    table: [u32; 256],
    valeur: u32,
}

impl Crc32 {
    fn nouveau() -> Self {
        Self {
            table: table_crc(),
            valeur: 0xFFFF_FFFF,
        }
    }

    fn ajouter(&mut self, octets: &[u8]) {
        for &octet in octets {
            self.valeur = self.table[((self.valeur ^ u32::from(octet)) & 0xFF) as usize] ^ (self.valeur >> 8);
        }
    }

    fn fin(&self) -> u32 {
        !self.valeur
    }
}

/// CRC-32 d'un bloc (tests).
#[cfg(test)]
pub fn crc32(octets: &[u8]) -> u32 {
    let mut crc = Crc32::nouveau();
    crc.ajouter(octets);
    crc.fin()
}

/// Décompresse le zip `zip` dans `dossier` (qui doit exister et être vide). Rend le nombre de fichiers écrits.
pub fn extraire<R: Read + Seek>(mut zip: R, dossier: &Path) -> Result<usize, ErreurZip> {
    let entrees = lire_repertoire(&mut zip)?;
    let mut fichiers = 0;
    for entree in &entrees {
        let Some(relatif) = &entree.relatif else {
            let chemin = dossier.join(entree.nom.trim_end_matches('/'));
            fs::create_dir_all(&chemin)?;
            continue;
        };
        let cible = dossier.join(relatif);
        if let Some(parent) = cible.parent() {
            fs::create_dir_all(parent)?;
        }
        // En-tête local : 30 octets, puis nom et champ « extra » (longueurs propres à l'en-tête local).
        zip.seek(SeekFrom::Start(entree.position_locale))?;
        let mut entete = [0u8; 30];
        zip.read_exact(&mut entete)?;
        if u32_de(&entete, 0) != SIGNATURE_LOCALE {
            return Err(ErreurZip::Format);
        }
        let saut = u64::from(u16_de(&entete, 26)) + u64::from(u16_de(&entete, 28));
        zip.seek(SeekFrom::Current(i64::try_from(saut).map_err(|_| ErreurZip::Format)?))?;
        let fichier = OpenOptions::new().write(true).create_new(true).open(&cible)?;
        let mut sortie = BufWriter::new(fichier);
        let mut crc = Crc32::nouveau();
        let ecrit = if entree.methode == 0 {
            copier_stockee(&mut zip, entree, &mut sortie, &mut crc)?
        } else {
            decompresser(&mut zip, entree, &mut sortie, &mut crc)?
        };
        sortie.flush()?;
        if ecrit != entree.taille || crc.fin() != entree.crc {
            return Err(ErreurZip::Altere(entree.nom.clone()));
        }
        fichiers += 1;
    }
    Ok(fichiers)
}

fn copier_stockee<R: Read>(
    zip: &mut R,
    entree: &Entree,
    sortie: &mut dyn Write,
    crc: &mut Crc32,
) -> Result<u64, ErreurZip> {
    let mut restant = entree.taille;
    let mut tampon = vec![0u8; BLOC];
    while restant > 0 {
        let n = restant.min(BLOC as u64) as usize;
        zip.read_exact(&mut tampon[..n])?;
        crc.ajouter(&tampon[..n]);
        sortie.write_all(&tampon[..n])?;
        restant -= n as u64;
    }
    Ok(entree.taille)
}

fn decompresser<R: Read>(
    zip: &mut R,
    entree: &Entree,
    sortie: &mut dyn Write,
    crc: &mut Crc32,
) -> Result<u64, ErreurZip> {
    let altere = || ErreurZip::Altere(entree.nom.clone());
    let mut etat = InflateState::new_boxed(DataFormat::Raw);
    let mut entree_tampon = vec![0u8; BLOC];
    let mut sortie_tampon = vec![0u8; BLOC];
    let (mut debut, mut fin) = (0usize, 0usize);
    let mut restant = entree.taille_compressee;
    let mut ecrit: u64 = 0;
    loop {
        if debut == fin && restant > 0 {
            let n = restant.min(BLOC as u64) as usize;
            zip.read_exact(&mut entree_tampon[..n])?;
            debut = 0;
            fin = n;
            restant -= n as u64;
        }
        // Jamais MZFlush::Finish : au premier appel, miniz_oxide exigerait que tout tienne dans le tampon de sortie.
        // La fin du flux est StreamEnd ; une entrée épuisée avant elle est une archive tronquée.
        let resultat = inflate(&mut etat, &entree_tampon[debut..fin], &mut sortie_tampon, MZFlush::None);
        debut += resultat.bytes_consumed;
        let produit = &sortie_tampon[..resultat.bytes_written];
        ecrit += produit.len() as u64;
        if ecrit > entree.taille {
            return Err(altere());
        }
        crc.ajouter(produit);
        sortie.write_all(produit)?;
        match resultat.status {
            Ok(MZStatus::StreamEnd) => break,
            Ok(_) => {}
            // Plus rien à lire ni à écrire avant la fin du flux : données tronquées.
            Err(MZError::Buf) if debut < fin || restant > 0 || resultat.bytes_written > 0 => {}
            Err(_) => return Err(altere()),
        }
        if resultat.bytes_consumed == 0 && resultat.bytes_written == 0 && debut == fin && restant == 0 {
            return Err(altere());
        }
    }
    Ok(ecrit)
}
