//! Examen des conteneurs de sauvegarde du jeu, en lecture seule (repris du lanceur vodka 0.7.0,
//! `launcher\src-tauri\src\save_import.rs` et `crates\larp-hle\src\modules\xgamesave\layout.rs`, #886 : « Stop imports
//! with unreadable save containers and show which ones need another backup », et « rank imports by the newest
//! readable save »). Le code est réécrit ici ; seule la disposition des fichiers, celle de la couche, est reprise.
//!
//! Disposition (couches larp, vodka et JLVI) : `<données>\7952987A\saves\<utilisateur>\<configuration>\<conteneur>`.
//!
//! - Un conteneur est un dossier `<nom lisible>~<16 chiffres hexadécimaux>` : le nom exact rendu sûr (lettres, chiffres,
//!   `-` et `_` gardés, tout autre octet écrit `%XX`), coupé à 100 caractères, puis le FNV-1a 64 bits du nom exact. Il
//!   contient des versions `v<N>` (N sans zéro en tête). Une version est complète si son `manifest` se lit (chaînes
//!   précédées de leur longueur en u32 petit-boutiste : nom du conteneur, nom affiché, puis noms des blobs), si ce nom
//!   donne bien le dossier du conteneur, si `blobs` (le nombre de blobs en u32, écrit avant le manifeste depuis vodka
//!   0.7.0), quand il existe, vaut le nombre de noms, et si chaque blob `0`, `1`… est un fichier. La couche prend la
//!   plus haute version complète ; une version `v<N>.new` n'est pas commise et ne compte pas.
//! - Un conteneur dont un numéro de version est pris mais dont aucune version n'est complète est **inutilisable** : la
//!   couche refuse de l'ouvrir, et son prochain enregistrement peut échouer. Un fichier posé à la place du dossier d'un
//!   conteneur aussi.
//! - L'ancien format, d'avant les versions (`SARC0001` ou `Player` au nom encodé, ses blobs et `.display`), est encore
//!   migré par la couche : il est inutilisable si un blob n'est pas un simple fichier, si l'ensemble dépasse le quota
//!   de 256 Mio, ou si `.display` ne se lit pas comme du texte, sauf quand une version complète du même nom le
//!   remplace déjà.
//!
//! Une sauvegarde d'histoire lisible est un conteneur `SARC…` complet dont le premier blob n'est pas vide (pour l'ancien
//! format : au moins un blob non vide) ; sa date est celle de son manifeste (pour l'ancien format : celle de son blob
//! non vide le plus récent).
//!
//! Rien n'est écrit, rien n'est suivi : un lien ou une jonction n'est jamais un dossier de sauvegarde. La copie de
//! [`crate::sauvegardes`] les refuse de toute façon.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::journal;
use crate::sauvegardes;

/// Dossier du titre dans le dossier de données d'une couche.
pub const DOSSIER_TITRE: &str = "7952987A";
/// Dossier des sauvegardes dans celui du titre.
pub const DOSSIER_SAUVEGARDES: &str = "saves";

/// Manifeste d'une version de conteneur.
const MANIFESTE: &str = "manifest";
/// Nombre de blobs d'une version (u32 petit-boutiste), écrit avant le manifeste depuis vodka 0.7.0.
const NOMBRE_DE_BLOBS: &str = "blobs";
/// Nom affiché d'un conteneur de l'ancien format.
const NOM_AFFICHE_ANCIEN: &str = ".display";
/// Partie lisible du nom d'un dossier de conteneur, au plus.
const LISIBLE: usize = 100;
/// Quota de la couche par utilisateur et par titre, comme documenté par la plateforme.
const QUOTA: u64 = 256 << 20;
/// Début du nom d'un conteneur d'histoire.
const DEBUT_HISTOIRE: &str = "SARC";

/// Attribut Windows d'un point d'analyse (lien symbolique, jonction).
#[cfg(windows)]
const ATTRIBUT_POINT_D_ANALYSE: u32 = 0x400;

/// Ce que l'examen a trouvé.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Examen {
    /// Sauvegardes d'histoire lisibles.
    pub histoires: u64,
    /// Date de la plus récente, en secondes depuis le 1er janvier 1970 (temps universel) ; `None` sans histoire.
    pub plus_recente: Option<u64>,
    /// Noms des conteneurs inutilisables (`SARC0000`, `Player`…), triés, sans doublon.
    pub inutilisables: Vec<String>,
}

/// Examine les sauvegardes du dossier de données `donnees` (`<donnees>\7952987A\saves`), en lecture seule.
///
/// Sans dossier `saves` (pas encore de sauvegarde, ou une autre disposition), l'examen est vide : rien à refuser. Une
/// lecture impossible d'un dossier d'utilisateur ou de configuration est une erreur : un dossier qu'on ne peut pas
/// lire ne doit pas passer pour vide.
pub fn examiner(donnees: &Path) -> io::Result<Examen> {
    let sauvegardes = donnees.join(DOSSIER_TITRE).join(DOSSIER_SAUVEGARDES);
    let mut examen = Examen::default();
    if !vrai_dossier(&sauvegardes) {
        return Ok(examen);
    }
    for utilisateur in sous_dossiers(&sauvegardes)? {
        for configuration in sous_dossiers(&utilisateur)? {
            examiner_configuration(&configuration, &mut examen)?;
        }
    }
    examen.inutilisables.sort_unstable();
    examen.inutilisables.dedup();
    Ok(examen)
}

/// Les conteneurs d'un dossier `<utilisateur>\<configuration>`.
fn examiner_configuration(configuration: &Path, examen: &mut Examen) -> io::Result<()> {
    for entree in fs::read_dir(configuration)? {
        let entree = entree?;
        let chemin = entree.path();
        let Some(nom_du_dossier) = entree.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if let Some(lisible) = nom_versionne(&nom_du_dossier) {
            let nom = nom_ancien(lisible).unwrap_or_else(|| lisible.to_owned());
            let meta = fs::symlink_metadata(&chemin)?;
            let inutilisable = if meta.is_dir() && !est_lien(&meta) {
                match version_courante(&chemin) {
                    Ok(Some((version, manifeste))) => {
                        if let Some(date) = date_d_histoire_versionnee(&nom_du_dossier, &version, &manifeste) {
                            compter_histoire(examen, date);
                        }
                        false
                    }
                    Ok(None) => false,
                    Err(_) => true,
                }
            } else {
                // Un fichier (ou un lien) à la place du dossier du conteneur bloque son prochain enregistrement. Une
                // copie de secours au nom seulement semblable n'occupe pas ce chemin.
                nom_de_dossier_du_conteneur(&nom).eq_ignore_ascii_case(&nom_du_dossier)
            };
            if inutilisable {
                examen.inutilisables.push(nom);
            }
        } else if let Some(nom) = nom_de_sauvegarde_ancienne(&nom_du_dossier) {
            match ancien_valide(configuration, &chemin, &nom) {
                Ok(Remplace::Oui) => {}
                Ok(Remplace::Non(ancien)) => {
                    if nom.starts_with(DEBUT_HISTOIRE)
                        && let Some(date) = date_d_histoire_ancienne(&ancien)
                    {
                        compter_histoire(examen, date);
                    }
                }
                Err(_) => examen.inutilisables.push(nom),
            }
        }
    }
    Ok(())
}

fn compter_histoire(examen: &mut Examen, date: u64) {
    examen.histoires += 1;
    examen.plus_recente = Some(examen.plus_recente.map_or(date, |plus_recente| plus_recente.max(date)));
}

// ---------------------------------------------------------------------------------------------------------------
// Noms
// ---------------------------------------------------------------------------------------------------------------

/// Le nom rendu sûr pour un nom de fichier : lettres, chiffres, `-` et `_` gardés, tout autre octet écrit `%XX`.
pub fn nom_de_fichier(nom: &str) -> String {
    nom.bytes()
        .map(|octet| match octet {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => char::from(octet).to_string(),
            _ => format!("%{octet:02X}"),
        })
        .collect()
}

/// Le nom derrière un nom de fichier de [`nom_de_fichier`] ; `None` pour un autre nom (avec un point, `%` mal formé,
/// UTF-8 invalide).
fn decoder(fichier: &str) -> Option<String> {
    if fichier.contains('.') {
        return None;
    }
    let mut sortie = Vec::new();
    let mut octets = fichier.bytes();
    while let Some(octet) = octets.next() {
        if octet == b'%' {
            let hexadecimal = [octets.next()?, octets.next()?];
            sortie.push(u8::from_str_radix(std::str::from_utf8(&hexadecimal).ok()?, 16).ok()?);
        } else {
            sortie.push(octet);
        }
    }
    String::from_utf8(sortie).ok()
}

/// Le nom d'un fichier de l'ancien format : seul un nom que [`nom_de_fichier`] redonne (casse ignorée) en est un, pas
/// « mes notes » ni `a%41`.
fn nom_ancien(fichier: &str) -> Option<String> {
    let nom = decoder(fichier)?;
    nom_de_fichier(&nom).eq_ignore_ascii_case(fichier).then_some(nom)
}

/// Nom du dossier d'un conteneur : le nom rendu sûr, coupé à 100 caractères, puis `~` et le FNV-1a 64 bits du nom
/// exact, en hexadécimal minuscule sur 16 chiffres.
pub fn nom_de_dossier_du_conteneur(nom: &str) -> String {
    let empreinte = nom.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |empreinte, octet| {
        (empreinte ^ u64::from(octet)).wrapping_mul(0x100_0000_01b3)
    });
    let mut lisible = nom_de_fichier(nom);
    lisible.truncate(LISIBLE); // ASCII seulement : la coupe tombe entre deux caractères.
    format!("{lisible}~{empreinte:016x}")
}

/// La partie lisible d'un nom de dossier de conteneur `<lisible>~<16 hexadécimaux>` ; `None` pour un autre nom.
fn nom_versionne(nom: &str) -> Option<&str> {
    let (lisible, empreinte) = nom.rsplit_once('~')?;
    (empreinte.len() == 16 && empreinte.bytes().all(|octet| octet.is_ascii_hexdigit())).then_some(lisible)
}

/// Un dossier de l'ancien format : `Player`, ou `SARC` suivi de quatre chiffres.
fn nom_de_sauvegarde_ancienne(fichier: &str) -> Option<String> {
    let nom = nom_ancien(fichier)?;
    let emplacement = nom
        .strip_prefix(DEBUT_HISTOIRE)
        .is_some_and(|chiffres| chiffres.len() == 4 && chiffres.bytes().all(|octet| octet.is_ascii_digit()));
    (nom == "Player" || emplacement).then_some(nom)
}

/// Numéro d'une version `v<N>` (sans zéro en tête) ; `None` pour `v0`, `v09`, `v3.new`…
fn numero_de_version(nom: &str) -> Option<u64> {
    let chiffres = nom.strip_prefix('v')?;
    if chiffres.is_empty() || chiffres.starts_with('0') || !chiffres.bytes().all(|octet| octet.is_ascii_digit()) {
        return None;
    }
    chiffres.parse().ok()
}

// ---------------------------------------------------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------------------------------------------------

/// Manifeste lu d'une version complète.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Manifeste {
    nom: String,
    blobs: Vec<String>,
}

/// Chaînes précédées de leur longueur (u32 petit-boutiste) : nom, nom affiché, puis les blobs. `None` si le contenu
/// est coupé, n'est pas de l'UTF-8 ou n'a pas au moins le nom et le nom affiché.
fn lire_manifeste(octets: &[u8]) -> Option<Manifeste> {
    let mut chaines = Vec::new();
    let mut reste = octets;
    while !reste.is_empty() {
        let (longueur, suite) = reste.split_first_chunk::<4>()?;
        let longueur = usize::try_from(u32::from_le_bytes(*longueur)).ok()?;
        chaines.push(String::from_utf8(suite.get(..longueur)?.to_vec()).ok()?);
        reste = &suite[longueur..];
    }
    let mut chaines = chaines.into_iter();
    let nom = chaines.next()?;
    let _nom_affiche = chaines.next()?;
    Some(Manifeste {
        nom,
        blobs: chaines.collect(),
    })
}

/// Métadonnées d'un élément d'une version : un lien ou une jonction arrête l'examen comme la couche (une version liée
/// ne doit jamais passer pour la plus récente).
fn meta_d_element(chemin: &Path) -> io::Result<Metadata> {
    let meta = fs::symlink_metadata(chemin)?;
    if est_lien(&meta) {
        return Err(io::Error::new(ErrorKind::InvalidData, "lien dans une sauvegarde"));
    }
    Ok(meta)
}

/// Contenu d'un fichier d'une version, qui doit être un simple fichier.
fn lire_element(chemin: &Path) -> io::Result<Vec<u8>> {
    if !meta_d_element(chemin)?.is_file() {
        return Err(io::Error::new(ErrorKind::InvalidData, "élément de sauvegarde invalide"));
    }
    fs::read(chemin)
}

/// Le manifeste d'une version complète ; `None` pour une version coupée (manifeste absent ou illisible, nombre de
/// blobs différent, autre conteneur, blob manquant), qui laisse la couche prendre une version plus ancienne. Une
/// erreur de lecture arrête l'examen du conteneur.
fn manifeste_complet(version: &Path) -> io::Result<Option<Manifeste>> {
    if !meta_d_element(version)?.is_dir() {
        return Ok(None);
    }
    let octets = match lire_element(&version.join(MANIFESTE)) {
        Ok(octets) => octets,
        Err(erreur) if erreur.kind() == ErrorKind::NotFound => return Ok(None),
        Err(erreur) => return Err(erreur),
    };
    let Some(manifeste) = lire_manifeste(&octets) else {
        return Ok(None);
    };
    // Un manifeste coupé juste à la fin d'un nom se lit encore : le nombre de blobs écrit avant lui le trahit (#528).
    let nombre = u32::try_from(manifeste.blobs.len()).unwrap_or(u32::MAX);
    match lire_element(&version.join(NOMBRE_DE_BLOBS)) {
        Ok(compte) if compte == nombre.to_le_bytes() => {}
        Ok(_) => return Ok(None),
        Err(erreur) if erreur.kind() == ErrorKind::NotFound => {}
        Err(erreur) => return Err(erreur),
    }
    let dossier_attendu = nom_de_dossier_du_conteneur(&manifeste.nom);
    let dossier = version.parent().and_then(Path::file_name).and_then(|nom| nom.to_str());
    if !dossier.is_some_and(|dossier| dossier.eq_ignore_ascii_case(&dossier_attendu)) {
        return Ok(None);
    }
    let mut complete = true;
    for rang in 0..manifeste.blobs.len() {
        match meta_d_element(&version.join(rang.to_string())) {
            Ok(meta) => complete &= meta.is_file(),
            Err(erreur) if erreur.kind() == ErrorKind::NotFound => complete = false,
            Err(erreur) => return Err(erreur),
        }
    }
    Ok(complete.then_some(manifeste))
}

/// La plus haute version complète d'un conteneur, comme la couche la choisit ; `None` si aucun numéro de version n'est
/// pris (première écriture pas encore commise). Erreur si un numéro est pris mais qu'aucune version n'est complète.
fn version_courante(conteneur: &Path) -> io::Result<Option<(PathBuf, Manifeste)>> {
    let mut versions = Vec::new();
    for entree in fs::read_dir(conteneur)? {
        let entree = entree?;
        if let Some(numero) = entree.file_name().to_str().and_then(numero_de_version) {
            versions.push((numero, entree.path()));
        }
    }
    if versions.is_empty() {
        return Ok(None);
    }
    versions.sort_unstable_by_key(|(numero, _)| std::cmp::Reverse(*numero));
    for (_, version) in versions {
        if let Some(manifeste) = manifeste_complet(&version)? {
            return Ok(Some((version, manifeste)));
        }
    }
    Err(io::Error::new(ErrorKind::InvalidData, "aucune version complète"))
}

/// Date d'une histoire au nouveau format : conteneur `SARC…`, au moins un blob, premier blob non vide.
fn date_d_histoire_versionnee(nom_du_dossier: &str, version: &Path, manifeste: &Manifeste) -> Option<u64> {
    if !nom_du_dossier.starts_with(DEBUT_HISTOIRE)
        || manifeste.blobs.is_empty()
        || !fichier_non_vide(&version.join("0"))
    {
        return None;
    }
    date_de_modification(&version.join(MANIFESTE))
}

// ---------------------------------------------------------------------------------------------------------------
// Ancien format
// ---------------------------------------------------------------------------------------------------------------

/// Blobs d'un dossier de l'ancien format : nom, chemin et taille.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ancien {
    blobs: Vec<(String, PathBuf, u64)>,
}

/// Un dossier de l'ancien format est-il déjà remplacé par une version complète du même nom ?
enum Remplace {
    Oui,
    Non(Ancien),
}

/// Vérifie un dossier de l'ancien format comme la couche avant de le migrer.
fn ancien_valide(configuration: &Path, dossier: &Path, nom: &str) -> io::Result<Remplace> {
    if !vrai_dossier(dossier) {
        return Err(io::Error::new(ErrorKind::InvalidData, "ancien dossier invalide"));
    }
    // La migration laisse l'ancien dossier quand une version commise du même nom existe déjà.
    let conteneur = configuration.join(nom_de_dossier_du_conteneur(nom));
    if conteneur.try_exists()? && version_courante(&conteneur)?.is_some() {
        return Ok(Remplace::Oui);
    }
    contenu_ancien(dossier).map(Remplace::Non)
}

/// Les blobs d'un dossier de l'ancien format : un blob qui n'est pas un simple fichier, un dépassement du quota, deux
/// blobs du même nom ou un `.display` illisible rendent tout le dossier invalide.
fn contenu_ancien(dossier: &Path) -> io::Result<Ancien> {
    let invalide = |raison: &str| io::Error::new(ErrorKind::InvalidData, raison.to_owned());
    let mut blobs = Vec::new();
    let mut reste = QUOTA;
    for entree in fs::read_dir(dossier)? {
        let entree = entree?;
        let Some(blob) = entree.file_name().to_str().and_then(nom_ancien) else {
            continue;
        };
        let chemin = entree.path();
        let meta = fs::symlink_metadata(&chemin)?;
        if !meta.is_file() || est_lien(&meta) || meta.len() > reste {
            return Err(invalide("blob ancien invalide"));
        }
        reste -= meta.len();
        blobs.push((blob, chemin, meta.len()));
    }
    blobs.sort_by(|a, b| a.0.cmp(&b.0));
    if blobs.windows(2).any(|paire| paire[0].0 == paire[1].0) {
        return Err(invalide("blob ancien en double"));
    }
    let affiche = dossier.join(NOM_AFFICHE_ANCIEN);
    match fs::symlink_metadata(&affiche) {
        Ok(meta) if meta.is_file() && !est_lien(&meta) => {
            fs::read_to_string(&affiche)?;
        }
        Ok(_) => return Err(invalide("nom affiché ancien invalide")),
        Err(erreur) if erreur.kind() == ErrorKind::NotFound => {}
        Err(erreur) => return Err(erreur),
    }
    Ok(Ancien { blobs })
}

/// Date d'une histoire de l'ancien format : son blob non vide le plus récent.
fn date_d_histoire_ancienne(ancien: &Ancien) -> Option<u64> {
    ancien
        .blobs
        .iter()
        .filter(|(_, _, taille)| *taille > 0)
        .filter_map(|(_, chemin, _)| date_de_modification(chemin))
        .max()
}

// ---------------------------------------------------------------------------------------------------------------
// Système de fichiers
// ---------------------------------------------------------------------------------------------------------------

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

/// Un vrai dossier, ni lien ni jonction.
fn vrai_dossier(chemin: &Path) -> bool {
    fs::symlink_metadata(chemin).is_ok_and(|meta| meta.is_dir() && !est_lien(&meta))
}

/// Un simple fichier non vide.
fn fichier_non_vide(chemin: &Path) -> bool {
    fs::symlink_metadata(chemin).is_ok_and(|meta| meta.is_file() && !est_lien(&meta) && meta.len() > 0)
}

/// Les vrais sous-dossiers d'un dossier. Une entrée illisible est une erreur : l'examen ne la saute pas.
fn sous_dossiers(dossier: &Path) -> io::Result<Vec<PathBuf>> {
    let mut dossiers = Vec::new();
    for entree in fs::read_dir(dossier)? {
        let chemin = entree?.path();
        let meta = fs::symlink_metadata(&chemin)?;
        if meta.is_dir() && !est_lien(&meta) {
            dossiers.push(chemin);
        }
    }
    dossiers.sort();
    Ok(dossiers)
}

/// Date de modification, en secondes depuis le 1er janvier 1970.
fn date_de_modification(chemin: &Path) -> Option<u64> {
    fs::metadata(chemin)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|date| date.duration_since(UNIX_EPOCH).ok())
        .map(|duree| duree.as_secs())
}

// ---------------------------------------------------------------------------------------------------------------
// Date affichée
// ---------------------------------------------------------------------------------------------------------------

/// Date (`JJ/MM/AAAA`) et heure (`HH:MM`) locales d'un instant donné en secondes depuis le 1er janvier 1970, avec le
/// décalage horaire actuel du PC (arrondi au quart d'heure) : une date d'une autre saison peut être décalée d'une
/// heure par l'heure d'été. `None` si la date sort du calendrier.
pub fn date_et_heure_locales(secondes: u64) -> Option<(String, String)> {
    let maintenant = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duree| duree.as_secs());
    let locale = secondes_de_l_horodatage(&journal::Horodatage::maintenant().pour_nom_de_fichier());
    let decalage = locale.map_or(0, |locale| locale - i64::try_from(maintenant).unwrap_or(i64::MAX));
    date_et_heure(secondes, arrondi_au_quart_d_heure(decalage))
}

/// Date et heure d'un instant UTC décalé de `decalage` secondes.
fn date_et_heure(secondes: u64, decalage: i64) -> Option<(String, String)> {
    let locale = i64::try_from(secondes).ok()?.checked_add(decalage)?;
    let horodatage = journal::Horodatage::depuis_unix_utc(u64::try_from(locale).ok()?);
    let horodatage = sauvegardes::Horodatage::depuis_texte(&horodatage.pour_nom_de_fichier())?;
    Some((horodatage.date_affichee(), horodatage.heure_affichee()))
}

/// Un décalage horaire est un multiple du quart d'heure : l'écart de quelques secondes entre les deux lectures de
/// l'heure disparaît.
fn arrondi_au_quart_d_heure(secondes: i64) -> i64 {
    const QUART: i64 = 15 * 60;
    (secondes + QUART / 2).div_euclid(QUART) * QUART
}

/// Secondes depuis le 1er janvier 1970 d'un horodatage `AAAAMMJJ-HHMMSS`, lu sans fuseau.
fn secondes_de_l_horodatage(texte: &str) -> Option<i64> {
    let octets = texte.as_bytes();
    if octets.len() != 15 || octets[8] != b'-' {
        return None;
    }
    let nombre = |debut: usize, fin: usize| texte.get(debut..fin)?.parse::<i64>().ok();
    let jours = jours_depuis_1970(nombre(0, 4)?, nombre(4, 6)?, nombre(6, 8)?);
    Some(jours * 86_400 + nombre(9, 11)? * 3600 + nombre(11, 13)? * 60 + nombre(13, 15)?)
}

/// Jours depuis le 1er janvier 1970 d'une date grégorienne (algorithme « days from civil » de Howard Hinnant, domaine
/// public), réciproque de celui du module `journal`.
fn jours_depuis_1970(annee: i64, mois: i64, jour: i64) -> i64 {
    let annee = if mois <= 2 { annee - 1 } else { annee };
    let ere = annee.div_euclid(400);
    let annee_de_l_ere = annee - ere * 400;
    let mois_decale = (mois + 9) % 12;
    let jour_de_l_annee = (153 * mois_decale + 2) / 5 + jour - 1;
    let jour_de_l_ere = annee_de_l_ere * 365 + annee_de_l_ere / 4 - annee_de_l_ere / 100 + jour_de_l_annee;
    ere * 146_097 + jour_de_l_ere - 719_468
}

#[cfg(test)]
mod tests;
