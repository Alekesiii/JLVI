//! Mises à jour de JLVI depuis le dépôt GitHub public du projet (lanceur 0.3.0, demande de l'utilisateur du 14/12).
//!
//! Jusqu'au lanceur 0.2.0, JLVI n'avait aucun accès réseau (règle S4). Ce module en est la seule exception, étroite :
//! `outils\verifier-securite.ps1` n'accepte les API WinHTTP et l'adresse de l'API des versions de GitHub que dans ce
//! fichier et dans le dossier `mises_a_jour\`, et nulle part ailleurs dans le dépôt.
//!
//! - **Vérifier** ([`rechercher`]) : une seule requête HTTPS GET vers [`ADRESSE_API`] (hôte et chemin constants), au
//!   démarrage de la fenêtre si le réglage est allumé ([`lire_reglage`], allumé par défaut) et quand l'utilisateur
//!   clique sur « Rechercher des mises à jour ». Réglage coupé : aucune requête au démarrage. La réponse
//!   ([`lire_reponse_api`]) est comparée ([`Version`], SemVer) à la version du lanceur et à celle de la couche des
//!   profils JLVI ([`version_de_couche`]).
//! - **Télécharger et vérifier** ([`telecharger`], après un clic) : `SHA256SUMS.txt` puis le zip de la version dans
//!   `<racine>\mises-a-jour\<version>\`, tailles bornées ([`TAILLE_MAX_ZIP`]) et égales à celles que l'API annonce.
//!   L'empreinte SHA-256 du zip doit être celle de sa ligne de `SHA256SUMS.txt` et, quand l'API la donne (champ
//!   `digest`, calculé par GitHub), celle-là aussi : toute différence supprime le fichier.
//!   Limite : `SHA256SUMS.txt` et le zip viennent de la même page des versions. L'empreinte prouve que le zip est
//!   intact et que c'est celui que la page annonce, pas qui l'a publié : un compte GitHub compromis changerait les deux.
//! - **Installer** ([`installer`], après confirmation) : le zip vérifié est décompressé ([`zip`]) dans un dossier
//!   neuf à côté de l'ancienne installation ([`destination_proposee`]), jamais par-dessus, jamais dans un dossier
//!   protégé (jeu, vraies sauvegardes, paquets, autres lanceurs : [`proteges_pour_installer`]). Rien n'est exécuté :
//!   seul le nouveau lanceur peut être ouvert ensuite, après une autre confirmation et la vérification de son
//!   empreinte ([`verifier_nouveau_lanceur`]).
//!
//! Chaque adresse, la première comme chaque redirection, passe par [`adresse_autorisee`] **avant** sa requête :
//! - [`HOTE_API`] avec le seul chemin [`CHEMIN_API`] pour la recherche ;
//! - [`HOTE_DEPOT`] avec `/Alekesiii/JLVI/releases/download/<étiquette>/<fichier>` pour les fichiers de la version ;
//! - les hôtes où GitHub range ces fichiers et vers lesquels il redirige ([`HOTES_FICHIERS`] :
//!   `release-assets.githubusercontent.com`, relevé le 14/12/2026 sur la version v0.6.0, et
//!   `objects.githubusercontent.com`, l'ancien), chemin `/github-production-release-asset/…` seulement.
//!
//! Le transport ([`Transport`]) est WinHTTP ([`reseau`]) : HTTPS seulement (TLS 1.2 ou 1.3, certificats vérifiés par
//! Windows), sans redirection automatique, sans témoin ni authentification, mandataire du système. Les tests le
//! remplacent par un faux : aucun test ne fait de requête.

pub mod reseau;
// Sous Linux, l'archive se décompresse à la main : le lecteur de zip ne sert que sous Windows.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod zip;

/// Transport réel des requêtes : la pile HTTPS de Windows ([`reseau`]). Les autres modules ne connaissent que lui.
pub fn transport_reel() -> impl Transport + Send {
    reseau::WinHttp
}

use std::cmp::Ordering;
#[cfg(windows)]
use std::fs::File;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as OrdreAtomique};

use jlvi_core::chemins::{GenreProtege, ListeProtegee};
use jlvi_core::config::{self, Config};
use jlvi_core::empreintes::{self, Empreinte};
use jlvi_core::gardes;
use jlvi_core::machine::recherche;
use jlvi_core::profils::{Famille, Profil};
use jlvi_core::sommes::{self, Verdict};
use jlvi_core::textes::{texte, texte_avec};

// ---------------------------------------------------------------------------------------------------------------
// Constantes : les seules adresses permises
// ---------------------------------------------------------------------------------------------------------------

/// Compte GitHub du dépôt public.
pub const COMPTE: &str = "Alekesiii";
/// Dépôt GitHub public.
pub const DEPOT: &str = "JLVI";
/// Hôte de l'API de GitHub : la recherche ne demande que lui.
pub const HOTE_API: &str = "api.github.com";
/// Seul chemin demandé à l'API : la dernière version publiée du dépôt (ni brouillon ni préversion).
pub const CHEMIN_API: &str = "/repos/Alekesiii/JLVI/releases/latest";
/// Adresse complète de la recherche.
pub const ADRESSE_API: &str = "https://api.github.com/repos/Alekesiii/JLVI/releases/latest";
/// Hôte du dépôt : adresse de téléchargement des fichiers d'une version (`browser_download_url`).
pub const HOTE_DEPOT: &str = "github.com";
/// Début du chemin des fichiers d'une version sur [`HOTE_DEPOT`].
const DEBUT_TELECHARGEMENT: &str = "/Alekesiii/JLVI/releases/download/";
/// Hôtes où GitHub range les fichiers des versions (redirection depuis [`HOTE_DEPOT`]).
pub const HOTES_FICHIERS: [&str; 2] = ["release-assets.githubusercontent.com", "objects.githubusercontent.com"];
/// Début du chemin d'un fichier sur [`HOTES_FICHIERS`].
const DEBUT_FICHIERS: &str = "/github-production-release-asset/";
/// Longueur maximale d'une adresse (les adresses signées de GitHub font environ 1 000 caractères).
const LONGUEUR_ADRESSE_MAX: usize = 4096;

/// Taille maximale de la réponse de l'API (environ 10 Kio en vrai).
pub const TAILLE_MAX_API: u64 = 1024 * 1024;
/// Taille maximale de `SHA256SUMS.txt` (201 octets pour la v0.6.0).
pub const TAILLE_MAX_SOMMES: u64 = 64 * 1024;
/// Taille maximale du zip d'une version (18,4 Mio pour la v0.6.0).
pub const TAILLE_MAX_ZIP: u64 = 512 * 1024 * 1024;
/// Redirections suivies au plus pour un fichier (GitHub en fait une).
pub const REDIRECTIONS_MAX: usize = 3;
/// Longueur maximale des notes de version gardées (texte brut).
pub const NOTES_MAX: usize = 20_000;

/// Sous-dossier de la racine JLVI des mises à jour : réglage et téléchargements.
pub const DOSSIER_MISES_A_JOUR: &str = "mises-a-jour";
/// Réglage de la recherche au démarrage, dans [`DOSSIER_MISES_A_JOUR`].
pub const FICHIER_REGLAGE: &str = "reglage.json";
/// Liste des empreintes publiée avec chaque version.
pub const NOM_SOMMES: &str = "SHA256SUMS.txt";
/// Suffixe d'un fichier en cours de téléchargement ou d'un dossier en cours de décompression.
const SUFFIXE_PARTIEL: &str = ".partiel";
/// Nouveau lanceur dans une installation, et sa liste d'empreintes.
pub const LANCEUR_INSTALLE: &str = r"launcher\jlvi-lanceur.exe";
const EMPREINTES_LANCEUR: &str = r"launcher\empreintes-sha256.txt";

// ---------------------------------------------------------------------------------------------------------------
// Adresses
// ---------------------------------------------------------------------------------------------------------------

/// Adresse HTTPS lue et contrôlée : hôte en minuscules (sans port ni identifiants), chemin avec sa requête.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adresse {
    hote: String,
    chemin: String,
}

/// Ce que doit être une adresse : l'API, ou un fichier d'une version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    Api,
    Fichier,
}

impl Adresse {
    /// Lit `https://hote/chemin?requete`. Refuse tout autre schéma, un port, des identifiants (`@`), un fragment
    /// (`#`), une barre oblique inverse, un blanc ou un caractère de contrôle, et une adresse trop longue.
    pub fn lire(texte_adresse: &str) -> Option<Self> {
        if texte_adresse.len() > LONGUEUR_ADRESSE_MAX
            || !texte_adresse.is_ascii()
            || texte_adresse
                .bytes()
                .any(|octet| octet.is_ascii_control() || matches!(octet, b' ' | b'\\' | b'#' | b'@'))
        {
            return None;
        }
        let reste = texte_adresse.strip_prefix("https://")?;
        let fin_hote = reste.find(['/', '?']).unwrap_or(reste.len());
        let (hote, chemin) = reste.split_at(fin_hote);
        let hote_valide = !hote.is_empty()
            && hote.len() <= 253
            && hote
                .bytes()
                .all(|octet| octet.is_ascii_lowercase() || octet.is_ascii_digit() || matches!(octet, b'.' | b'-'))
            && !hote.starts_with(['.', '-'])
            && !hote.ends_with(['.', '-'])
            && !hote.contains("..");
        if !hote_valide || !chemin.starts_with('/') {
            return None;
        }
        Some(Self {
            hote: hote.to_owned(),
            chemin: chemin.to_owned(),
        })
    }

    /// Hôte, en minuscules.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn hote(&self) -> &str {
        &self.hote
    }

    /// Chemin avec sa requête (`/a/b?x=1`).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn chemin(&self) -> &str {
        &self.chemin
    }

    /// Adresse complète.
    pub fn texte(&self) -> String {
        format!("https://{}{}", self.hote, self.chemin)
    }
}

/// Vrai si l'adresse est permise pour cet usage (voir l'en-tête du module) ; rien d'autre ne passe.
pub fn adresse_autorisee(adresse: &Adresse, usage: Usage) -> bool {
    match usage {
        Usage::Api => adresse.hote == HOTE_API && adresse.chemin == CHEMIN_API,
        Usage::Fichier if adresse.hote == HOTE_DEPOT => adresse
            .chemin
            .strip_prefix(DEBUT_TELECHARGEMENT)
            .and_then(|reste| reste.split_once('/'))
            .is_some_and(|(etiquette, nom)| etiquette_valide(etiquette) && nom_de_fichier_valide(nom)),
        Usage::Fichier => {
            HOTES_FICHIERS.contains(&adresse.hote.as_str())
                && adresse
                    .chemin
                    .strip_prefix(DEBUT_FICHIERS)
                    .is_some_and(|reste| !reste.is_empty() && !reste.contains("/../") && !reste.starts_with(".."))
        }
    }
}

/// Étiquette d'une version : `v` suivi d'une version SemVer, 64 caractères au plus.
fn etiquette_valide(etiquette: &str) -> bool {
    etiquette.len() <= 64 && etiquette.strip_prefix('v').and_then(Version::lire).is_some()
}

/// Nom d'un fichier de version : lettres, chiffres, `.`, `-` et `_`, 128 caractères au plus, ni `.` ni `..`.
fn nom_de_fichier_valide(nom: &str) -> bool {
    (1..=128).contains(&nom.len())
        && nom
            .bytes()
            .all(|octet| octet.is_ascii_alphanumeric() || matches!(octet, b'.' | b'-' | b'_'))
        && nom != "."
        && nom != ".."
}

/// Adresse de téléchargement d'un fichier de la version `etiquette`, construite ici (jamais prise telle quelle dans
/// la réponse de l'API).
pub fn adresse_de_fichier(etiquette: &str, nom: &str) -> Option<String> {
    (etiquette_valide(etiquette) && nom_de_fichier_valide(nom))
        .then(|| format!("https://{HOTE_DEPOT}{DEBUT_TELECHARGEMENT}{etiquette}/{nom}"))
}

// ---------------------------------------------------------------------------------------------------------------
// Versions SemVer
// ---------------------------------------------------------------------------------------------------------------

/// Identifiant de préversion SemVer : numérique ou texte.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Identifiant {
    Nombre(u64),
    Texte(String),
}

/// Version SemVer 2.0 : `MAJEUR.MINEUR.CORRECTIF[-préversion][+construction]` ; la construction est ignorée dans
/// les comparaisons, comme le veut SemVer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub majeur: u64,
    pub mineur: u64,
    pub correctif: u64,
    pre: Vec<Identifiant>,
    texte: String,
}

impl Version {
    /// Lit une version SemVer stricte, avec ou sans `v` devant.
    pub fn lire(texte_version: &str) -> Option<Self> {
        let texte_version = texte_version.trim();
        let sans_v = texte_version.strip_prefix(['v', 'V']).unwrap_or(texte_version);
        if sans_v.is_empty() || sans_v.len() > 64 {
            return None;
        }
        let (avant_construction, construction) = match sans_v.split_once('+') {
            Some((avant, construction)) => (avant, Some(construction)),
            None => (sans_v, None),
        };
        if let Some(construction) = construction
            && !identifiants_valides(construction)
        {
            return None;
        }
        let (noyau, pre) = match avant_construction.split_once('-') {
            Some((noyau, pre)) => (noyau, Some(pre)),
            None => (avant_construction, None),
        };
        let mut nombres = noyau.split('.');
        let (Some(majeur), Some(mineur), Some(correctif), None) =
            (nombres.next(), nombres.next(), nombres.next(), nombres.next())
        else {
            return None;
        };
        let pre = match pre {
            None => Vec::new(),
            Some(pre) if identifiants_valides(pre) => pre
                .split('.')
                .map(|morceau| match nombre_semver(morceau) {
                    Some(nombre) => Identifiant::Nombre(nombre),
                    None => Identifiant::Texte(morceau.to_owned()),
                })
                .collect(),
            Some(_) => return None,
        };
        if pre
            .iter()
            .any(|id| matches!(id, Identifiant::Texte(t) if t.bytes().all(|o| o.is_ascii_digit())))
        {
            // Identifiant numérique avec un zéro de tête : refusé par SemVer.
            return None;
        }
        Some(Self {
            majeur: nombre_semver(majeur)?,
            mineur: nombre_semver(mineur)?,
            correctif: nombre_semver(correctif)?,
            pre,
            texte: sans_v.to_owned(),
        })
    }

    /// Lit une version écrite plus librement, comme dans `BUILD.txt` (`0.5`, `0.6.0`) : deux ou trois nombres, le
    /// correctif manquant valant 0.
    pub fn lire_souple(texte_version: &str) -> Option<Self> {
        Self::lire(texte_version).or_else(|| {
            let texte_version = texte_version.trim();
            let sans_v = texte_version.strip_prefix(['v', 'V']).unwrap_or(texte_version);
            let (majeur, mineur) = sans_v.split_once('.')?;
            Self::lire(&format!("{majeur}.{mineur}.0"))
        })
    }

    /// Préversion (`-rc.1`…).
    pub fn est_preversion(&self) -> bool {
        !self.pre.is_empty()
    }

    /// Texte de la version, sans le `v`.
    pub fn texte(&self) -> &str {
        &self.texte
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.texte)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, autre: &Self) -> Option<Ordering> {
        Some(self.cmp(autre))
    }
}

/// Précédence SemVer : noyau numérique, puis une préversion passe avant la version finale, puis identifiant par
/// identifiant (les numériques avant les textes, les textes en ASCII), le plus court avant.
impl Ord for Version {
    fn cmp(&self, autre: &Self) -> Ordering {
        (self.majeur, self.mineur, self.correctif)
            .cmp(&(autre.majeur, autre.mineur, autre.correctif))
            .then_with(|| match (self.pre.is_empty(), autre.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&autre.pre) {
                        let ordre = match (a, b) {
                            (Identifiant::Nombre(x), Identifiant::Nombre(y)) => x.cmp(y),
                            (Identifiant::Nombre(_), Identifiant::Texte(_)) => Ordering::Less,
                            (Identifiant::Texte(_), Identifiant::Nombre(_)) => Ordering::Greater,
                            (Identifiant::Texte(x), Identifiant::Texte(y)) => x.cmp(y),
                        };
                        if ordre != Ordering::Equal {
                            return ordre;
                        }
                    }
                    self.pre.len().cmp(&autre.pre.len())
                }
            })
    }
}

/// Nombre SemVer : chiffres seulement, sans zéro de tête (sauf `0`).
fn nombre_semver(texte_nombre: &str) -> Option<u64> {
    if texte_nombre.is_empty()
        || !texte_nombre.bytes().all(|octet| octet.is_ascii_digit())
        || (texte_nombre.len() > 1 && texte_nombre.starts_with('0'))
    {
        return None;
    }
    texte_nombre.parse().ok()
}

/// Identifiants séparés par des points : lettres, chiffres et tirets, jamais vides.
fn identifiants_valides(texte_ids: &str) -> bool {
    texte_ids.split('.').all(|morceau| {
        !morceau.is_empty()
            && morceau
                .bytes()
                .all(|octet| octet.is_ascii_alphanumeric() || octet == b'-')
    })
}

/// Version de la couche d'après la première ligne de `BUILD.txt` d'un paquet JLVI (`JLVI 0.6.0 - Windows x64`,
/// `JLVI 0.5 (vodka 0.6.3)`) : le mot qui suit `JLVI`.
pub fn version_de_couche(ligne: &str) -> Option<Version> {
    let mut mots = ligne.split_whitespace();
    if !mots.next()?.eq_ignore_ascii_case("JLVI") {
        return None;
    }
    Version::lire_souple(mots.next()?.trim_end_matches([',', ';', ':']))
}

// ---------------------------------------------------------------------------------------------------------------
// Réponse de l'API
// ---------------------------------------------------------------------------------------------------------------

/// Un fichier d'une version publiée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FichierPublie {
    pub nom: String,
    /// Taille annoncée par l'API, en octets.
    pub taille: u64,
    /// Adresse de téléchargement, construite par [`adresse_de_fichier`].
    pub adresse: String,
    /// Empreinte SHA-256 calculée par GitHub (champ `digest`, `sha256:<hex>`), si l'API la donne.
    pub empreinte_api: Option<Empreinte>,
}

/// La dernière version publiée, telle que l'API la décrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionPubliee {
    /// Étiquette git (`v0.6.0`).
    pub etiquette: String,
    /// Version de JLVI (de la couche) : l'étiquette sans le `v`.
    pub version: Version,
    /// Titre de la version (`JLVI 0.6.0`), en texte brut.
    pub titre: String,
    /// Notes de la version (champ `body`), en texte brut : jamais interprétées en HTML ([`texte_brut`]).
    pub notes: String,
    /// Page de la version sur GitHub (`https://github.com/Alekesiii/JLVI/releases/tag/v0.6.0`).
    pub page: String,
    /// Date de publication, `AAAA-MM-JJ`.
    pub date: String,
    /// Zip de la version : `JLVI-<version>-windows-x64.zip`.
    pub zip: FichierPublie,
    /// `SHA256SUMS.txt`.
    pub sommes: FichierPublie,
    /// Version du lanceur contenu, lue dans le nom de l'installateur (`JLVI-launcher-<x.y.z>-windows-x64-setup.exe`).
    pub version_lanceur: Option<Version>,
}

impl VersionPubliee {
    /// Nom attendu du zip d'une version.
    #[cfg(windows)]
    pub fn nom_du_zip(version: &Version) -> String {
        format!("JLVI-{version}-windows-x64.zip")
    }

    /// Sous Linux : l'archive Linux de la version (`JLVI-<version>-linux-x86_64.tar.gz`), téléchargée et vérifiée
    /// comme le zip ; elle est ensuite décompressée à la main (le lanceur ne l'installe pas).
    #[cfg(not(windows))]
    pub fn nom_du_zip(version: &Version) -> String {
        format!("JLVI-{version}-linux-x86_64.tar.gz")
    }
}

/// Lit la réponse de `GET /repos/Alekesiii/JLVI/releases/latest`. Refuse un brouillon, une préversion, une
/// étiquette qui n'est pas `v<SemVer>`, une page hors du dépôt, et une version sans son zip ou sans `SHA256SUMS.txt`.
pub fn lire_reponse_api(contenu: &str) -> Result<VersionPubliee, String> {
    let illisible = |detail: &str| texte_avec("maj.erreur.reponse_illisible", &[("detail", detail)]);
    let json: serde_json::Value = serde_json::from_str(contenu).map_err(|erreur| illisible(&erreur.to_string()))?;
    let champ_texte = |nom: &str| -> Result<String, String> {
        json.get(nom)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| illisible(nom))
    };
    let etiquette = champ_texte("tag_name")?;
    let version = etiquette
        .strip_prefix('v')
        .filter(|_| etiquette_valide(&etiquette))
        .and_then(Version::lire)
        .ok_or_else(|| {
            texte_avec(
                "maj.erreur.version_illisible",
                &[("valeur", &texte_brut(&etiquette, 80))],
            )
        })?;
    let vrai = |nom: &str| json.get(nom).and_then(serde_json::Value::as_bool).unwrap_or(false);
    if vrai("draft") || vrai("prerelease") || version.est_preversion() {
        return Err(texte_avec("maj.erreur.brouillon", &[("version", version.texte())]));
    }
    let page_attendue = format!("https://{HOTE_DEPOT}/{COMPTE}/{DEPOT}/releases/tag/{etiquette}");
    let page = champ_texte("html_url")?;
    if page != page_attendue {
        return Err(texte_avec(
            "maj.erreur.adresse_refusee",
            &[("adresse", &texte_brut(&page, 200))],
        ));
    }
    let titre = json
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(|titre| texte_brut(titre, 200))
        .filter(|titre| !titre.is_empty())
        .unwrap_or_else(|| format!("JLVI {version}"));
    let notes = json
        .get("body")
        .and_then(serde_json::Value::as_str)
        .map(|notes| texte_brut(notes, NOTES_MAX))
        .unwrap_or_default();
    let date = json
        .get("published_at")
        .and_then(serde_json::Value::as_str)
        .and_then(|date| date.get(..10))
        .filter(|date| date.bytes().all(|o| o.is_ascii_digit() || o == b'-'))
        .unwrap_or_default()
        .to_owned();
    let fichiers = json
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| illisible("assets"))?;
    let trouver = |nom_voulu: &str| -> Result<FichierPublie, String> {
        let fichier = fichiers
            .iter()
            .find(|fichier| fichier.get("name").and_then(serde_json::Value::as_str) == Some(nom_voulu))
            .ok_or_else(|| {
                texte_avec(
                    "maj.erreur.fichier_absent",
                    &[("version", version.texte()), ("fichier", nom_voulu)],
                )
            })?;
        let taille = fichier
            .get("size")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| illisible("size"))?;
        let adresse = adresse_de_fichier(&etiquette, nom_voulu).ok_or_else(|| illisible("name"))?;
        // L'adresse annoncée doit être celle que nous construisons : sinon, la réponse vise un autre dépôt.
        if let Some(annoncee) = fichier.get("browser_download_url").and_then(serde_json::Value::as_str)
            && annoncee != adresse
        {
            return Err(texte_avec(
                "maj.erreur.adresse_refusee",
                &[("adresse", &texte_brut(annoncee, 200))],
            ));
        }
        let empreinte_api = fichier
            .get("digest")
            .and_then(serde_json::Value::as_str)
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .and_then(|hex| Empreinte::lire(hex).ok());
        Ok(FichierPublie {
            nom: nom_voulu.to_owned(),
            taille,
            adresse,
            empreinte_api,
        })
    };
    let zip = trouver(&VersionPubliee::nom_du_zip(&version))?;
    let sommes = trouver(NOM_SOMMES)?;
    let version_lanceur = fichiers
        .iter()
        .filter_map(|fichier| fichier.get("name").and_then(serde_json::Value::as_str))
        .find_map(|nom| {
            nom.strip_prefix("JLVI-launcher-")
                .and_then(|reste| reste.strip_suffix("-windows-x64-setup.exe"))
                .and_then(Version::lire)
        });
    Ok(VersionPubliee {
        etiquette,
        version,
        titre,
        notes,
        page,
        date,
        zip,
        sommes,
        version_lanceur,
    })
}

/// Texte brut affichable : caractères de contrôle (sauf fin de ligne et tabulation) et caractères de mise en forme
/// invisibles (sens d'écriture, espaces sans chasse) retirés, fins de ligne `\r\n` ramenées à `\n`, coupé à `max`
/// caractères. La page l'insère comme du texte (`textContent`), jamais comme du HTML : une balise reste du texte.
pub fn texte_brut(texte_source: &str, max: usize) -> String {
    texte_source
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| {
            (*c == '\n' || *c == '\t' || !c.is_control())
                && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
        })
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

// ---------------------------------------------------------------------------------------------------------------
// Transport et redirections
// ---------------------------------------------------------------------------------------------------------------

/// Réponse d'une requête : le corps a été écrit, ou le serveur redirige.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reponse {
    /// Statut 200 : `taille` octets écrits dans la sortie.
    Corps { taille: u64 },
    /// Statut 301, 302, 303, 307 ou 308, avec l'en-tête `Location`.
    Redirection(String),
}

/// Fait une requête HTTPS GET. [`reseau::WinHttp`] en vrai ; les tests en donnent un faux.
pub trait Transport {
    /// Demande `adresse` (déjà contrôlée), écrit le corps dans `sortie` sans dépasser `limite` octets, et appelle
    /// `suivi(fait, total)` après chaque bloc ; `suivi` rend `false` pour arrêter (annulation).
    fn obtenir(
        &mut self,
        adresse: &Adresse,
        limite: u64,
        sortie: &mut dyn Write,
        suivi: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Reponse, String>;
}

/// Demande `adresse` et suit au plus [`REDIRECTIONS_MAX`] redirections. Chaque adresse passe par
/// [`adresse_autorisee`] avant sa requête : une adresse refusée n'est jamais demandée.
pub fn obtenir(
    transport: &mut dyn Transport,
    adresse: &str,
    usage: Usage,
    limite: u64,
    sortie: &mut dyn Write,
    suivi: &mut dyn FnMut(u64, Option<u64>) -> bool,
) -> Result<u64, String> {
    let mut courante = adresse.to_owned();
    for _ in 0..=REDIRECTIONS_MAX {
        let lue = Adresse::lire(&courante)
            .filter(|lue| adresse_autorisee(lue, usage))
            .ok_or_else(|| {
                texte_avec(
                    "maj.erreur.adresse_refusee",
                    &[("adresse", &texte_brut(&courante, 200))],
                )
            })?;
        match transport.obtenir(&lue, limite, sortie, suivi)? {
            Reponse::Corps { taille } => return Ok(taille),
            Reponse::Redirection(suivante) => courante = suivante,
        }
    }
    Err(texte_avec(
        "maj.erreur.redirections",
        &[("nombre", &REDIRECTIONS_MAX.to_string())],
    ))
}

/// Résultat d'une recherche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recherche {
    /// Recherche au démarrage avec le réglage coupé : aucune requête n'a été faite.
    Coupee,
    /// La dernière version publiée.
    Trouvee(Box<VersionPubliee>),
}

/// Recherche de la dernière version : au démarrage (`au_demarrage`), seulement si le réglage de `racine` est allumé ;
/// sinon le [`Transport`] n'est jamais appelé.
pub fn rechercher(transport: &mut dyn Transport, racine: &Path, au_demarrage: bool) -> Result<Recherche, String> {
    if au_demarrage && !lire_reglage(racine) {
        return Ok(Recherche::Coupee);
    }
    let mut corps = Vec::new();
    obtenir(
        transport,
        ADRESSE_API,
        Usage::Api,
        TAILLE_MAX_API,
        &mut corps,
        &mut |_, _| true,
    )?;
    let contenu = String::from_utf8(corps)
        .map_err(|erreur| texte_avec("maj.erreur.reponse_illisible", &[("detail", &erreur.to_string())]))?;
    lire_reponse_api(&contenu).map(|publiee| Recherche::Trouvee(Box::new(publiee)))
}

// ---------------------------------------------------------------------------------------------------------------
// Réglage
// ---------------------------------------------------------------------------------------------------------------

/// Dossier des mises à jour sous la racine.
pub fn dossier_mises_a_jour(racine: &Path) -> PathBuf {
    racine.join(DOSSIER_MISES_A_JOUR)
}

/// Réglage « Rechercher des mises à jour au démarrage » : allumé si le fichier n'existe pas ; un fichier illisible ou
/// mal formé le coupe (dans le doute, aucune requête).
pub fn lire_reglage(racine: &Path) -> bool {
    let fichier = dossier_mises_a_jour(racine).join(FICHIER_REGLAGE);
    match fs::read(&fichier) {
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => true,
        Err(_) => false,
        Ok(octets) if octets.len() > 4096 => false,
        Ok(octets) => serde_json::from_slice::<serde_json::Value>(&octets)
            .ok()
            .and_then(|json| json.get("verifier_au_demarrage").and_then(serde_json::Value::as_bool))
            .unwrap_or(false),
    }
}

/// Écrit le réglage, de façon atomique, après la vérification de la racine (ni dossier protégé, ni lien).
pub fn ecrire_reglage(racine: &Path, allume: bool) -> Result<(), String> {
    verifier_racine(racine)?;
    let dossier = dossier_mises_a_jour(racine);
    fs::create_dir_all(&dossier).map_err(|erreur| erreur_ecriture(&dossier, &erreur))?;
    let contenu = format!("{{\n  \"format\": 1,\n  \"verifier_au_demarrage\": {allume}\n}}\n");
    config::ecrire_atomique(&dossier.join(FICHIER_REGLAGE), contenu.as_bytes()).map_err(|erreur| erreur.texte())
}

/// Racine et sous-dossier des mises à jour vérifiés avant toute écriture (règles S1 et S7).
fn verifier_racine(racine: &Path) -> Result<(), String> {
    ListeProtegee::avec_autres_lanceurs()
        .verifier_racine("", racine, &[DOSSIER_MISES_A_JOUR])
        .map(|_| ())
        .map_err(|refus| refus.message)
}

// ---------------------------------------------------------------------------------------------------------------
// Téléchargement et vérification
// ---------------------------------------------------------------------------------------------------------------

/// Ce que [`telecharger`] laisse : le zip vérifié et sa liste d'empreintes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Telecharge {
    pub dossier: PathBuf,
    pub zip: PathBuf,
    pub sommes: PathBuf,
    pub empreinte: Empreinte,
}

/// Où en est un téléchargement : fichier, octets reçus et total.
pub type Suivi<'a> = &'a mut dyn FnMut(&str, u64, u64);

/// Dossier de téléchargement d'une version : `<racine>\mises-a-jour\<version>`.
pub fn dossier_de_version(racine: &Path, version: &Version) -> PathBuf {
    dossier_mises_a_jour(racine).join(version.texte())
}

/// Télécharge `SHA256SUMS.txt` puis le zip de `publiee` dans [`dossier_de_version`], et vérifie le zip
/// ([`verifier_zip`]). Un zip déjà là et conforme est gardé sans nouveau téléchargement. `annuler` arrête le
/// téléchargement ; un fichier partiel ou refusé est supprimé.
pub fn telecharger(
    transport: &mut dyn Transport,
    publiee: &VersionPubliee,
    racine: &Path,
    annuler: &AtomicBool,
    suivi: Suivi<'_>,
) -> Result<Telecharge, String> {
    verifier_racine(racine)?;
    let dossier = dossier_de_version(racine, &publiee.version);
    fs::create_dir_all(&dossier).map_err(|erreur| erreur_ecriture(&dossier, &erreur))?;
    let sommes = dossier.join(NOM_SOMMES);
    let zip = dossier.join(&publiee.zip.nom);

    let mut contenu_sommes = Vec::new();
    telecharger_fichier(
        transport,
        &publiee.sommes,
        TAILLE_MAX_SOMMES,
        &mut contenu_sommes,
        annuler,
        suivi,
    )?;
    if let Some(attendue) = &publiee.sommes.empreinte_api
        && Empreinte::des_octets(&contenu_sommes) != *attendue
    {
        return Err(texte_avec(
            "maj.erreur.empreinte",
            &[
                ("fichier", NOM_SOMMES),
                ("sha", &Empreinte::des_octets(&contenu_sommes).abregee()),
                ("sha_attendu", &attendue.abregee()),
            ],
        ));
    }
    let texte_sommes = String::from_utf8_lossy(&contenu_sommes).into_owned();
    config::ecrire_atomique(&sommes, &contenu_sommes).map_err(|erreur| erreur.texte())?;

    // Un zip déjà téléchargé et conforme est gardé ; sinon il est supprimé et téléchargé de nouveau.
    if zip.is_file() {
        match verifier_zip(&zip, &texte_sommes, &publiee.zip) {
            Ok(empreinte) => {
                return Ok(Telecharge {
                    dossier,
                    zip,
                    sommes,
                    empreinte,
                });
            }
            Err(_) => fs::remove_file(&zip).map_err(|erreur| erreur_ecriture(&zip, &erreur))?,
        }
    }
    let partiel = dossier.join(format!("{}{SUFFIXE_PARTIEL}", publiee.zip.nom));
    let _ = fs::remove_file(&partiel);
    let resultat = (|| {
        let mut fichier = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partiel)
            .map_err(|erreur| erreur_ecriture(&partiel, &erreur))?;
        telecharger_fichier(transport, &publiee.zip, TAILLE_MAX_ZIP, &mut fichier, annuler, suivi)?;
        fichier
            .sync_all()
            .map_err(|erreur| erreur_ecriture(&partiel, &erreur))?;
        drop(fichier);
        verifier_zip(&partiel, &texte_sommes, &publiee.zip)
    })();
    match resultat {
        Ok(empreinte) => {
            fs::rename(&partiel, &zip).map_err(|erreur| erreur_ecriture(&zip, &erreur))?;
            Ok(Telecharge {
                dossier,
                zip,
                sommes,
                empreinte,
            })
        }
        Err(erreur) => {
            let _ = fs::remove_file(&partiel);
            Err(erreur)
        }
    }
}

/// Télécharge un fichier publié dans `sortie` : la taille reçue doit être celle que l'API annonce.
fn telecharger_fichier(
    transport: &mut dyn Transport,
    fichier: &FichierPublie,
    limite: u64,
    sortie: &mut dyn Write,
    annuler: &AtomicBool,
    suivi: Suivi<'_>,
) -> Result<(), String> {
    if fichier.taille > limite {
        return Err(texte_avec(
            "maj.erreur.trop_grand",
            &[("limite_mo", &(limite / (1024 * 1024)).max(1).to_string())],
        ));
    }
    let total = fichier.taille;
    let recu = obtenir(
        transport,
        &fichier.adresse,
        Usage::Fichier,
        limite.min(fichier.taille),
        sortie,
        &mut |fait, _| {
            suivi(&fichier.nom, fait, total);
            !annuler.load(OrdreAtomique::Relaxed)
        },
    )?;
    if annuler.load(OrdreAtomique::Relaxed) {
        return Err(texte("maj.telechargement.annule"));
    }
    if recu != fichier.taille {
        return Err(texte_avec(
            "maj.erreur.taille",
            &[
                ("fichier", &fichier.nom),
                ("fait", &recu.to_string()),
                ("total", &fichier.taille.to_string()),
            ],
        ));
    }
    Ok(())
}

/// Vérifie un zip téléchargé : taille annoncée, empreinte SHA-256 égale à sa ligne de `SHA256SUMS.txt` (obligatoire)
/// et à l'empreinte de l'API (quand elle est donnée). Rend l'empreinte. Ne supprime rien : l'appelant le fait.
pub fn verifier_zip(zip: &Path, texte_sommes: &str, attendu: &FichierPublie) -> Result<Empreinte, String> {
    let taille = fs::metadata(zip).map_err(|erreur| erreur_lecture(zip, &erreur))?.len();
    if taille != attendu.taille {
        return Err(texte_avec(
            "maj.erreur.taille",
            &[
                ("fichier", &attendu.nom),
                ("fait", &taille.to_string()),
                ("total", &attendu.taille.to_string()),
            ],
        ));
    }
    let liste = sommes::lire_liste(texte_sommes);
    let ligne = liste
        .entrees
        .iter()
        .find(|entree| entree.nom.trim_start_matches(['*', '.', '/']) == attendu.nom)
        .ok_or_else(|| texte_avec("maj.erreur.sommes_sans_ligne", &[("fichier", &attendu.nom)]))?;
    let empreinte = empreintes::empreinte_fichier(zip).map_err(|erreur| erreur.message())?;
    for attendue in std::iter::once(&ligne.attendue).chain(attendu.empreinte_api.as_ref()) {
        if empreinte != *attendue {
            return Err(texte_avec(
                "maj.erreur.empreinte",
                &[
                    ("fichier", &attendu.nom),
                    ("sha", &empreinte.abregee()),
                    ("sha_attendu", &attendue.abregee()),
                ],
            ));
        }
    }
    Ok(empreinte)
}

// ---------------------------------------------------------------------------------------------------------------
// Installation
// ---------------------------------------------------------------------------------------------------------------

/// Ce que [`installer`] a fait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installe {
    /// Dossier de la nouvelle version.
    pub dossier: PathBuf,
    /// Fichiers écrits.
    pub fichiers: usize,
    /// Version installée.
    pub version: Version,
}

/// Dossier de l'installation en cours d'usage, d'où part [`destination_proposee`] : le dossier qui contient
/// `launcher\jlvi-lanceur.exe` quand le lanceur tourne depuis un zip décompressé, sinon le paquet du premier profil
/// JLVI, sinon `None`.
pub fn installation_actuelle(exe_courant: Option<&Path>, profils: &[Profil]) -> Option<PathBuf> {
    let depuis_zip = exe_courant
        .and_then(Path::parent)
        .filter(|dossier| {
            dossier
                .file_name()
                .is_some_and(|nom| nom.eq_ignore_ascii_case("launcher"))
        })
        .and_then(Path::parent)
        .filter(|dossier| dossier.join("jlvi.exe").is_file())
        .map(Path::to_path_buf);
    depuis_zip.or_else(|| {
        profils
            .iter()
            .find(|profil| profil.paquet.famille == Famille::Jlvi)
            .map(|profil| PathBuf::from(&profil.paquet.dossier))
    })
}

/// Dossier proposé pour la nouvelle version : `JLVI-<version>` à côté de l'installation actuelle
/// ([`installation_actuelle`]), sinon dans `<racine>\versions`. Si ce nom est pris, `JLVI-<version>-2`, `-3`… :
/// jamais un dossier qui existe.
pub fn destination_proposee(actuelle: Option<&Path>, racine: &Path, version: &Version) -> PathBuf {
    let parent = actuelle
        .and_then(Path::parent)
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| racine.join("versions"), Path::to_path_buf);
    let nom = format!("JLVI-{version}");
    let mut candidat = parent.join(&nom);
    let mut rang = 2;
    while (candidat.exists() || partiel_de(&candidat).exists()) && rang < 100 {
        candidat = parent.join(format!("{nom}-{rang}"));
        rang += 1;
    }
    candidat
}

/// Dossiers que l'installation ne doit ni toucher ni contenir (règles S1 et S7) : dossiers des autres lanceurs,
/// dossiers protégés de `jlvi.json`, dossier du jeu, et pour chaque profil ses vraies sauvegardes, son jeu et son
/// paquet ; plus l'installation actuelle (une version ne s'installe jamais dedans).
pub fn proteges_pour_installer(config: &Config, profils: &[Profil], actuelle: Option<&Path>) -> ListeProtegee {
    let mut liste = ListeProtegee::avec_autres_lanceurs();
    for protege in &config.dossiers_proteges {
        liste.ajouter(GenreProtege::Sauvegardes, protege);
    }
    if let Some(jeu) = &config.dossier_du_jeu {
        liste.ajouter(GenreProtege::Jeu, jeu);
    }
    for profil in profils {
        let jeu = profil.dossier_jeu().ok();
        for protege in gardes::proteges_des_donnees(profil, config, jeu.as_deref()).dossiers() {
            liste.ajouter(protege.genre, &protege.chemin);
        }
    }
    if let Some(actuelle) = actuelle {
        liste.ajouter(GenreProtege::Paquet, actuelle);
    }
    liste
}

fn partiel_de(destination: &Path) -> PathBuf {
    let mut nom = destination.file_name().unwrap_or_default().to_os_string();
    nom.push(SUFFIXE_PARTIEL);
    destination.with_file_name(nom)
}

/// Décompresse le zip vérifié dans `destination`, qui ne doit pas exister : d'abord dans `<destination>.partiel`,
/// renommé à la fin. La destination passe les gardes des dossiers protégés (ni dedans, ni autour) ; le zip est lu par
/// [`zip::extraire`] (noms contrôlés, tailles bornées, CRC vérifiés). Un échec supprime le dossier partiel.
pub fn installer(
    zip_verifie: &Path,
    destination: &Path,
    version: &Version,
    proteges: &ListeProtegee,
) -> Result<Installe, String> {
    // Sous Linux, l'archive vérifiée est décompressée à la main (tar), à côté de l'ancienne installation.
    #[cfg(not(windows))]
    {
        let _ = (destination, version, proteges);
        Err(texte_avec(
            "maj.linux.a_la_main",
            &[("fichier", &zip_verifie.display().to_string())],
        ))
    }
    #[cfg(windows)]
    installer_zip(zip_verifie, destination, version, proteges)
}

#[cfg(windows)]
fn installer_zip(
    zip_verifie: &Path,
    destination: &Path,
    version: &Version,
    proteges: &ListeProtegee,
) -> Result<Installe, String> {
    proteges
        .verifier_destination("", destination)
        .map_err(|refus| refus.message)?;
    let partiel = partiel_de(destination);
    proteges
        .verifier_destination("", &partiel)
        .map_err(|refus| refus.message)?;
    if destination.exists() || partiel.exists() {
        let dossier = if destination.exists() { destination } else { &partiel };
        return Err(texte_avec(
            "maj.erreur.destination_existe",
            &[("dossier", &dossier.display().to_string())],
        ));
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|erreur| erreur_ecriture(parent, &erreur))?;
    }
    // create_dir (et non create_dir_all) : échoue si le dossier est apparu entre-temps.
    fs::create_dir(&partiel).map_err(|erreur| erreur_ecriture(&partiel, &erreur))?;
    let resultat = File::open(zip_verifie)
        .map_err(|erreur| erreur_lecture(zip_verifie, &erreur))
        .and_then(|fichier| {
            zip::extraire(fichier, &partiel)
                .map_err(|erreur| texte_avec("maj.erreur.zip", &[("detail", &erreur.message())]))
        });
    match resultat {
        Ok(fichiers) => {
            fs::rename(&partiel, destination).map_err(|erreur| {
                let _ = fs::remove_dir_all(&partiel);
                erreur_ecriture(destination, &erreur)
            })?;
            Ok(Installe {
                dossier: destination.to_path_buf(),
                fichiers,
                version: version.clone(),
            })
        }
        Err(erreur) => {
            let _ = fs::remove_dir_all(&partiel);
            Err(erreur)
        }
    }
}

/// Vérifie le lanceur d'une installation avant de l'ouvrir : `launcher\jlvi-lanceur.exe` présent, et chaque fichier
/// de `launcher\empreintes-sha256.txt` (venue du zip vérifié) conforme. Rend le chemin de l'exe.
pub fn verifier_nouveau_lanceur(installation: &Path) -> Result<PathBuf, String> {
    let exe = installation.join(LANCEUR_INSTALLE);
    if !exe.is_file() {
        return Err(texte("maj.lanceur.absent"));
    }
    let liste = installation.join(EMPREINTES_LANCEUR);
    let verification = sommes::verifier_liste(&liste)
        .map_err(|erreur| texte_avec("maj.lanceur.empreinte", &[("detail", &erreur.message())]))?;
    let lanceur_verifie = verification.resultats.iter().any(|resultat| {
        resultat.nom.eq_ignore_ascii_case("jlvi-lanceur.exe") && resultat.etat == sommes::Etat::Conforme
    });
    if verification.verdict() != Verdict::Conforme || !lanceur_verifie {
        return Err(texte_avec(
            "maj.lanceur.empreinte",
            &[("detail", &verification.texte_du_verdict())],
        ));
    }
    Ok(exe)
}

/// Version de la couche d'un profil JLVI, lue dans `BUILD.txt` de son paquet ; `None` pour un autre profil ou une
/// version illisible.
pub fn version_de_couche_du_profil(profil: &Profil) -> Option<Version> {
    if profil.paquet.famille != Famille::Jlvi {
        return None;
    }
    recherche::version_du_paquet(Path::new(&profil.paquet.dossier)).and_then(|ligne| version_de_couche(&ligne))
}

/// Message d'une écriture impossible (`erreur.ecriture`).
fn erreur_ecriture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.ecriture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

/// Message d'une lecture impossible (`erreur.lecture`).
fn erreur_lecture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.lecture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

#[cfg(test)]
mod tests;
