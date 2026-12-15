//! Réglages du lanceur, `jlvi.json` (tâche T12, règles S1, S6 et S9), et outils communs avec [`crate::profils`].
//!
//! - [`Config`] : racine des données de JLVI, profil par défaut, dossiers protégés communs à tous les profils,
//!   chemin du drapeau du banc (lu seulement, jamais créé), place libre minimale et langue des textes. Le fichier se
//!   cherche par défaut dans `%LOCALAPPDATA%\JLVI\jlvi.json` ([`fichier_config_par_defaut`]), ou dans
//!   `donnees\jlvi.json` à côté de l'exe en mode portable ([`crate::portable`]) ; son champ `racine` dit où vont les
//!   données : ce même dossier par défaut (par. 5.4 du cahier des charges), ou par exemple `D:\JLVI`.
//! - [`Erreur`] : un refus ou une erreur, c'est-à-dire une clé de `textes\fr.json` et ses paramètres. Le texte vient
//!   toujours de [`crate::textes`], dans la langue choisie.
//! - [`langue_choisie`] : la langue des textes au démarrage d'un exe (option, champ `langue`, langue de Windows).
//! - [`ecrire_atomique`] : écriture dans un fichier temporaire du même dossier, puis renommage. Un lecteur voit
//!   l'ancien contenu ou le nouveau, jamais un fichier à moitié écrit, même si l'écriture est interrompue.
//!
//! Format de `jlvi.json`, en UTF-8 sans BOM et en JSON strict. Tout champ absent de ce tableau est refusé, pour
//! qu'une faute de frappe ne passe pas inaperçue.
//!
//! | Champ | Type | Obligatoire | Signification |
//! |---|---|---|---|
//! | `format` | entier | oui | Version du format. Vaut `1`. |
//! | `racine` | chemin absolu | oui | Racine des données de JLVI (par. 5.4). Ni chemin réseau, ni dans un dossier protégé. |
//! | `profil_par_defaut` | texte | non | Nom du profil choisi au démarrage, même règle que le champ `nom` d'un profil ([`est_nom_de_profil`]). |
//! | `dossiers_proteges` | liste de chemins absolus | non | Dossiers protégés communs à tous les profils (S1). |
//! | `drapeau_banc` | chemin absolu | non | Fichier drapeau d'une série du banc, lu seulement (S9). Sans lui, aucun drapeau n'est surveillé. |
//! | `place_libre_minimum_go` | entier | non, par défaut `5` | Avertissement sous ce nombre de Go libres sur le disque du cache (S9). |
//! | `langue` | texte | non, par défaut `en` | Langue des textes : `en`, `fr`, ou `auto` pour la langue de l'interface de Windows (le français si elle n'est ni le français ni l'anglais). L'option `--langue` de `jlvi-launcher.exe` l'emporte ([`langue_choisie`]). |
//! | `dossier_du_jeu` | chemin absolu | non | Dossier du jeu trouvé sur ce PC par `configurer` ([`crate::recommandation`]), proposé aux nouveaux profils. |
//! | `prereglage` | texte | non | Préréglage de l'annexe A conseillé pour ce PC (`leger`, `net`, `qualite`, `sans-generation`, `personnalise`). |
//! | `reglages` | objet, noms et valeurs en texte | non | Réglages de la couche conseillés pour ce PC, dans l'ordre : une variable `LARP_…` ou une option `--…`, et sa valeur ([`Config::reglages`]). |
//! | `mode_diagnostic` | booléen | non, par défaut `false` | Mode diagnostic (lanceur 0.4.0) : la couche écrit un journal détaillé, et ses plantages et minidumps dans `journaux\diagnostic\<profil>` ([`Config::mode_diagnostic`]). |
//!
//! Les trois derniers champs sont écrits par `jlvi-launcher.exe configurer` d'après la machine (jalon 214), et chacun
//! se change à la main ou dans la fenêtre. Un `jlvi.json` existant n'est jamais remplacé sans le demander
//! ([`Config::ecrire_nouveau`]).
//!
//! Les comparaisons de chemins de ce module et de [`crate::profils`] portent sur le texte (casse ignorée). Le
//! chemin final, jonctions suivies, est l'affaire de [`crate::chemins`] (tâche T11), avant chaque lancement.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::reglages::Prereglage;
use crate::textes::{self, ChoixLangue, Langue};

/// Version du format de `jlvi.json`.
pub const FORMAT_CONFIG: u64 = 1;

/// Nom du fichier des réglages du lanceur.
pub const NOM_FICHIER_CONFIG: &str = "jlvi.json";

/// Nom du dossier de JLVI sous `%LOCALAPPDATA%` (racine par défaut).
pub const NOM_DOSSIER_JLVI: &str = "JLVI";

/// Sous-dossier de la racine qui contient les profils.
pub const DOSSIER_PROFILS: &str = "profils";

/// Place libre minimale par défaut sur le disque du cache, en Go (S9).
pub const PLACE_LIBRE_MINIMUM_GO: u64 = 5;

/// Longueur maximale d'un nom de profil ([`est_nom_de_profil`]).
pub const LONGUEUR_NOM_DE_PROFIL: usize = 32;

/// Noms réservés de Windows sans numéro : un fichier ou un dossier de ce nom, avec ou sans extension, désigne un
/// périphérique ([`est_nom_reserve_windows`]).
const NOMS_RESERVES_WINDOWS: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

const CHAMPS_CONFIG: [&str; 11] = [
    "format",
    "racine",
    "profil_par_defaut",
    "dossiers_proteges",
    "drapeau_banc",
    "place_libre_minimum_go",
    "langue",
    "dossier_du_jeu",
    "prereglage",
    "reglages",
    "mode_diagnostic",
];

/// Variables qu'un réglage de `jlvi.json` ne peut pas poser : celles que tiennent les règles de JLVI (S6) et
/// celles du code tiers (S5).
const VARIABLES_INTERDITES_EN_REGLAGE: [&str; 13] = [
    "LARP_DATA_DIR",
    "LARP_CACHE_DIR",
    "LARP_NO_MODS",
    "LARP_MNK_BINDINGS",
    "LARP_MODS_DIR",
    "LARP_MFG_UNLOCKER",
    "LARP_DLSS_INT8",
    "LARP_DLSS_INT8_DIR",
    "LARP_WEATHER_FIX",
    // Tenues par JLVI (lanceur 0.4.0) : liste de la page Mods, et dossier du mode diagnostic.
    "LARP_SCRIPT_HOOKS",
    "LARP_DIAGNOSTIC",
    "LARP_CRASH_LOG",
    "LARP_CRASH_DUMP_DIR",
];
const OBLIGATOIRES_CONFIG: [&str; 2] = ["format", "racine"];

// ---------------------------------------------------------------------------------------------------------------
// Erreurs en français

/// Refus ou erreur en français : une clé de `textes\fr.json`, ses paramètres déjà mis en forme, et parfois une
/// raison (un autre message, rendu dans l'un des paramètres, par exemple `{raison}` de `refus.profil_invalide`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erreur {
    cle: &'static str,
    parametres: Vec<(&'static str, String)>,
    raison: Option<(&'static str, Box<Erreur>)>,
}

impl Erreur {
    /// Message de la clé `cle`, sans paramètre.
    pub fn nouvelle(cle: &'static str) -> Self {
        Self {
            cle,
            parametres: Vec::new(),
            raison: None,
        }
    }

    /// Ajoute le paramètre `{nom}`, déjà mis en forme. La valeur n'est jamais relue (S12).
    #[must_use]
    pub fn avec(mut self, nom: &'static str, valeur: impl Into<String>) -> Self {
        self.parametres.push((nom, valeur.into()));
        self
    }

    /// Ajoute une raison, rendue dans le paramètre `{nom}` (par exemple `raison` ou `detail`).
    #[must_use]
    pub fn avec_raison(mut self, nom: &'static str, raison: Erreur) -> Self {
        self.raison = Some((nom, Box::new(raison)));
        self
    }

    /// Clé du message dans `textes\fr.json`.
    pub fn cle(&self) -> &'static str {
        self.cle
    }

    /// Valeur du paramètre `{nom}`, s'il a été donné.
    pub fn parametre(&self, nom: &str) -> Option<&str> {
        self.parametres.iter().find(|(n, _)| *n == nom).map(|(_, v)| v.as_str())
    }

    /// Raison du refus, s'il y en a une.
    pub fn raison(&self) -> Option<&Erreur> {
        self.raison.as_ref().map(|(_, r)| r.as_ref())
    }

    /// Texte français complet, raison comprise.
    pub fn texte(&self) -> String {
        let raison = self.raison.as_ref().map(|(nom, r)| (*nom, r.texte()));
        let mut parametres: Vec<(&str, &str)> = self.parametres.iter().map(|(n, v)| (*n, v.as_str())).collect();
        if let Some((nom, texte)) = &raison {
            parametres.push((nom, texte.as_str()));
        }
        textes::texte_avec(self.cle, &parametres)
    }
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.texte())
    }
}

impl std::error::Error for Erreur {}

pub(crate) fn erreur_lecture(chemin: &Path, e: &dyn fmt::Display) -> Erreur {
    Erreur::nouvelle("erreur.lecture")
        .avec("chemin", affiche(chemin))
        .avec("detail", e.to_string())
}

pub(crate) fn erreur_ecriture(chemin: &Path, e: &dyn fmt::Display) -> Erreur {
    Erreur::nouvelle("erreur.ecriture")
        .avec("chemin", affiche(chemin))
        .avec("detail", e.to_string())
}

pub(crate) fn champ_manquant(champ: impl Into<String>) -> Erreur {
    Erreur::nouvelle("raison.champ_manquant").avec("champ", champ)
}

pub(crate) fn champ_invalide(champ: impl Into<String>, valeur: impl Into<String>) -> Erreur {
    Erreur::nouvelle("raison.champ_invalide")
        .avec("champ", champ)
        .avec("valeur", valeur)
}

pub(crate) fn chemin_absolu_attendu(champ: impl Into<String>, valeur: impl Into<String>) -> Erreur {
    Erreur::nouvelle("raison.chemin_absolu")
        .avec("champ", champ)
        .avec("valeur", valeur)
}

pub(crate) fn affiche(chemin: &Path) -> String {
    chemin.display().to_string()
}

// ---------------------------------------------------------------------------------------------------------------
// JSON lu dans l'ordre du fichier

/// Valeur JSON qui garde l'ordre et les doublons des champs, pour refuser un champ en double et poser les
/// variables d'un profil dans l'ordre du fichier, sans dépendance de plus.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Nul,
    Booleen(bool),
    Nombre(serde_json::Number),
    Texte(String),
    Liste(Vec<Json>),
    Objet(Vec<(String, Json)>),
}

impl Json {
    pub(crate) fn comme_texte(&self) -> Option<&str> {
        match self {
            Json::Texte(t) => Some(t),
            _ => None,
        }
    }

    pub(crate) fn texte(t: impl Into<String>) -> Self {
        Json::Texte(t.into())
    }

    pub(crate) fn liste_de_textes(liste: &[String]) -> Self {
        Json::Liste(liste.iter().map(|t| Json::texte(t.as_str())).collect())
    }

    /// Texte JSON indenté, terminé par une fin de ligne.
    pub(crate) fn vers_texte(&self) -> Result<String, Erreur> {
        serde_json::to_string_pretty(self)
            .map(|mut t| {
                t.push('\n');
                t
            })
            .map_err(|e| Erreur::nouvelle("erreur.interne").avec("detail", e.to_string()))
    }
}

struct VisiteurJson;

impl<'de> Visitor<'de> for VisiteurJson {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("une valeur JSON")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Json, E> {
        Ok(Json::Booleen(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Json, E> {
        Ok(Json::Nombre(v.into()))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Json, E> {
        Ok(Json::Nombre(v.into()))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Json, E> {
        serde_json::Number::from_f64(v)
            .map(Json::Nombre)
            .ok_or_else(|| E::invalid_value(de::Unexpected::Float(v), &self))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Json, E> {
        Ok(Json::Texte(v.to_owned()))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<Json, E> {
        Ok(Json::Texte(v))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Nul)
    }

    fn visit_none<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Nul)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut liste = Vec::new();
        while let Some(element) = seq.next_element::<Json>()? {
            liste.push(element);
        }
        Ok(Json::Liste(liste))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut champs = Vec::new();
        while let Some((cle, valeur)) = map.next_entry::<String, Json>()? {
            champs.push((cle, valeur));
        }
        Ok(Json::Objet(champs))
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(VisiteurJson)
    }
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Json::Nul => serializer.serialize_unit(),
            Json::Booleen(b) => serializer.serialize_bool(*b),
            Json::Nombre(n) => n.serialize(serializer),
            Json::Texte(t) => serializer.serialize_str(t),
            Json::Liste(liste) => {
                let mut seq = serializer.serialize_seq(Some(liste.len()))?;
                for element in liste {
                    seq.serialize_element(element)?;
                }
                seq.end()
            }
            Json::Objet(champs) => {
                let mut map = serializer.serialize_map(Some(champs.len()))?;
                for (cle, valeur) in champs {
                    map.serialize_entry(cle, valeur)?;
                }
                map.end()
            }
        }
    }
}

/// Lit un fichier JSON en UTF-8 sans BOM.
pub(crate) fn lire_fichier_json(chemin: &Path) -> Result<Json, Erreur> {
    let octets = fs::read(chemin).map_err(|e| erreur_lecture(chemin, &e))?;
    let texte = String::from_utf8(octets).map_err(|e| erreur_lecture(chemin, &e))?;
    analyser_json(&texte, chemin)
}

/// Analyse un texte JSON ; `chemin` ne sert qu'aux messages.
pub(crate) fn analyser_json(texte: &str, chemin: &Path) -> Result<Json, Erreur> {
    if texte.starts_with('\u{feff}') {
        return Err(Erreur::nouvelle("erreur.bom").avec("fichier", affiche(chemin)));
    }
    serde_json::from_str::<Json>(texte).map_err(|e| {
        Erreur::nouvelle("erreur.json")
            .avec("fichier", affiche(chemin))
            .avec("ligne", e.line().to_string())
            .avec("detail", e.to_string())
    })
}

/// Objet JSON en cours de lecture : chaque erreur rendue est une raison (`raison.*`) qui nomme le champ complet
/// (`paquet.sha256_debut`, `variables.LARP_DATA_DIR`…).
pub(crate) struct Objet<'a> {
    prefixe: String,
    champs: &'a [(String, Json)],
}

impl<'a> Objet<'a> {
    /// Le document entier, qui doit être un objet.
    pub(crate) fn racine(valeur: &'a Json) -> Result<Self, Erreur> {
        match valeur {
            Json::Objet(champs) => Ok(Self {
                prefixe: String::new(),
                champs,
            }),
            _ => Err(Erreur::nouvelle("raison.pas_un_objet")),
        }
    }

    /// Nom complet d'un champ de cet objet.
    pub(crate) fn nom(&self, champ: &str) -> String {
        format!("{}{}", self.prefixe, champ)
    }

    /// Refuse un champ en double, un champ inconnu, puis un champ obligatoire absent, dans cet ordre.
    pub(crate) fn controler(&self, connus: &[&str], obligatoires: &[&str]) -> Result<(), Erreur> {
        self.controler_doubles()?;
        if let Some((cle, _)) = self.champs.iter().find(|(cle, _)| !connus.contains(&cle.as_str())) {
            return Err(Erreur::nouvelle("raison.champ_inconnu").avec("champ", self.nom(cle)));
        }
        match obligatoires.iter().find(|champ| self.valeur(champ).is_none()) {
            Some(champ) => Err(champ_manquant(self.nom(champ))),
            None => Ok(()),
        }
    }

    /// Refuse un champ présent deux fois.
    pub(crate) fn controler_doubles(&self) -> Result<(), Erreur> {
        for (i, (cle, _)) in self.champs.iter().enumerate() {
            if self.champs[..i].iter().any(|(autre, _)| autre == cle) {
                return Err(Erreur::nouvelle("raison.champ_double").avec("champ", self.nom(cle)));
            }
        }
        Ok(())
    }

    /// Champs dans l'ordre du fichier.
    pub(crate) fn entrees(&self) -> &'a [(String, Json)] {
        self.champs
    }

    pub(crate) fn valeur(&self, champ: &str) -> Option<&'a Json> {
        self.champs.iter().find(|(cle, _)| cle == champ).map(|(_, v)| v)
    }

    pub(crate) fn texte(&self, champ: &str) -> Result<Option<&'a str>, Erreur> {
        match self.valeur(champ) {
            None => Ok(None),
            Some(Json::Texte(t)) => Ok(Some(t)),
            Some(_) => Err(Erreur::nouvelle("raison.type_texte").avec("champ", self.nom(champ))),
        }
    }

    pub(crate) fn texte_obligatoire(&self, champ: &str) -> Result<&'a str, Erreur> {
        self.texte(champ)?.ok_or_else(|| champ_manquant(self.nom(champ)))
    }

    /// Entier positif ou nul.
    pub(crate) fn entier(&self, champ: &str) -> Result<Option<u64>, Erreur> {
        match self.valeur(champ) {
            None => Ok(None),
            Some(Json::Nombre(n)) if n.as_u64().is_some() => Ok(n.as_u64()),
            Some(_) => Err(Erreur::nouvelle("raison.type_entier").avec("champ", self.nom(champ))),
        }
    }

    pub(crate) fn booleen(&self, champ: &str) -> Result<Option<bool>, Erreur> {
        match self.valeur(champ) {
            None => Ok(None),
            Some(Json::Booleen(b)) => Ok(Some(*b)),
            Some(_) => Err(Erreur::nouvelle("raison.type_booleen").avec("champ", self.nom(champ))),
        }
    }

    /// Liste de textes (éventuellement vides : le contrôle des valeurs vient ensuite).
    pub(crate) fn liste_de_textes(&self, champ: &str) -> Result<Option<Vec<String>>, Erreur> {
        let type_faux = || Erreur::nouvelle("raison.type_liste").avec("champ", self.nom(champ));
        match self.valeur(champ) {
            None => Ok(None),
            Some(Json::Liste(liste)) => liste
                .iter()
                .map(|e| e.comme_texte().map(str::to_owned).ok_or_else(type_faux))
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Some(_) => Err(type_faux()),
        }
    }

    pub(crate) fn objet(&self, champ: &str) -> Result<Option<Objet<'a>>, Erreur> {
        match self.valeur(champ) {
            None => Ok(None),
            Some(Json::Objet(champs)) => Ok(Some(Objet {
                prefixe: format!("{}.", self.nom(champ)),
                champs,
            })),
            Some(_) => Err(Erreur::nouvelle("raison.type_objet").avec("champ", self.nom(champ))),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Chemins, comparés sur le texte

/// Sous Linux, un chemin des réglages ou d'un profil écrit avec des barres obliques inverses (modèles de profil venus
/// de Windows, comme `{jeu}\game_scarlett_master.exe`) prend des barres obliques ; ailleurs, le texte reste tel quel.
/// Seul un texte qui commence par `/` (un chemin complet) est touché.
pub fn chemin_local(texte: String) -> String {
    if cfg!(windows) || !texte.starts_with('/') || !texte.contains('\\') {
        texte
    } else {
        texte.replace('\\', "/")
    }
}

/// Sous Linux : chemin complet qui commence par `/`, puis des segments non vides, sans `.` ni `..`, sans caractère de
/// contrôle, barre oblique inverse ni accolade.
#[cfg(not(windows))]
pub(crate) fn est_chemin_absolu(chemin: &str) -> bool {
    let Some(reste) = chemin.strip_prefix('/') else {
        return false;
    };
    reste.is_empty()
        || reste.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && !segment.chars().any(|c| c.is_control() || matches!(c, '\\' | '{' | '}'))
        })
}

/// Chemin local absolu : lettre de lecteur, `\`, puis des segments non vides, sans `.` ni `..`, sans espace ni point
/// final, sans caractère interdit par Windows ni accolade (même règle que `outils\tester-profils.ps1`).
#[cfg(windows)]
pub(crate) fn est_chemin_absolu(chemin: &str) -> bool {
    let octets = chemin.as_bytes();
    if octets.len() < 3 || !octets[0].is_ascii_alphabetic() || octets[1] != b':' || octets[2] != b'\\' {
        return false;
    }
    let reste = &chemin[3..];
    reste.is_empty()
        || reste.split('\\').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment.trim_end_matches([' ', '.']) == segment
                && !segment
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '{' | '}'))
        })
}

/// Chemin réseau (`\\serveur\partage`, `//serveur/partage`, `\\?\UNC\…`).
pub(crate) fn est_chemin_reseau(chemin: &str) -> bool {
    let chemin = chemin.trim_start();
    chemin.starts_with(r"\\") || chemin.starts_with("//")
}

/// Position d'un chemin par rapport à un autre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Relation {
    /// Les deux chemins désignent le même dossier.
    Egal,
    /// Le premier est à l'intérieur du second.
    Dedans,
    /// Le premier contient le second.
    Contient,
}

#[cfg(windows)]
fn normaliser(chemin: &str) -> String {
    let mut c = chemin.trim().replace('/', "\\").to_lowercase();
    while c.len() > 1 && c.ends_with('\\') && !c.ends_with(":\\") {
        c.pop();
    }
    c
}

/// Sous Linux : casse gardée, barres obliques inverses lues comme des barres, barre finale retirée (sauf `/`), et les
/// comparaisons de [`relation`] se font sur `\` comme sous Windows.
#[cfg(not(windows))]
fn normaliser(chemin: &str) -> String {
    let mut c = chemin.trim().replace('\\', "/");
    while c.len() > 1 && c.ends_with('/') {
        c.pop();
    }
    c.replace('/', "\\")
}

/// Relation de `a` par rapport à `b`, casse ignorée, ou `None` s'ils sont disjoints.
pub(crate) fn relation(a: &str, b: &str) -> Option<Relation> {
    let a = normaliser(a);
    let b = normaliser(b);
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let avec_barre = |c: &str| {
        if c.ends_with('\\') {
            c.to_owned()
        } else {
            format!("{c}\\")
        }
    };
    if a == b {
        Some(Relation::Egal)
    } else if a.starts_with(&avec_barre(&b)) {
        Some(Relation::Dedans)
    } else if b.starts_with(&avec_barre(&a)) {
        Some(Relation::Contient)
    } else {
        None
    }
}

/// Texte d'un chemin, pour les comparaisons et les messages.
pub(crate) fn chemin_texte(chemin: &Path) -> String {
    chemin.to_string_lossy().into_owned()
}

/// Nom d'un réglage de la couche : une variable `LARP_` suivie de majuscules, de chiffres et de `_`, ou une option
/// `--` suivie de minuscules, de chiffres et de `-` (la forme de `paquet.options_connues`).
pub(crate) fn est_nom_de_reglage(nom: &str) -> bool {
    if let Some(reste) = nom.strip_prefix("LARP_") {
        return !reste.is_empty()
            && reste
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    }
    nom.strip_prefix("--").is_some_and(|reste| {
        reste.starts_with(|c: char| c.is_ascii_lowercase())
            && reste
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    })
}

/// Valeur d'un réglage : un texte non vide, sans espace autour, sans caractère de contrôle ni accolade (aucun jeton :
/// la valeur est passée telle quelle, S12).
pub(crate) fn est_valeur_de_reglage(valeur: &str) -> bool {
    !valeur.is_empty() && valeur.trim() == valeur && !valeur.chars().any(|c| c.is_control() || c == '{' || c == '}')
}

/// Nom court : 1 à `longueur_max` caractères parmi les lettres sans accent, les chiffres, `-` et `_`, le premier
/// étant une lettre ou un chiffre.
pub(crate) fn est_nom_court(nom: &str, longueur_max: usize) -> bool {
    let mut caracteres = nom.chars();
    matches!(caracteres.next(), Some(c) if c.is_ascii_alphanumeric())
        && nom.len() <= longueur_max
        && caracteres.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Nom réservé de Windows, casse ignorée, avec ou sans extension (`NUL`, `nul.txt`, `Com1 .log`) : `CON`, `PRN`,
/// `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM0` à `COM9` et `LPT0` à `LPT9` (et leurs variantes `¹`, `²`, `³`). Un
/// fichier ou un dossier de ce nom désigne un périphérique, jamais le chemin voulu.
pub fn est_nom_reserve_windows(nom: &str) -> bool {
    let base = nom
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if NOMS_RESERVES_WINDOWS.contains(&base.as_str()) {
        return true;
    }
    let mut caracteres = base.chars();
    let debut: String = caracteres.by_ref().take(3).collect();
    let numero: Vec<char> = caracteres.collect();
    matches!(debut.as_str(), "COM" | "LPT")
        && matches!(numero.as_slice(), [c] if c.is_ascii_digit() || matches!(c, '¹' | '²' | '³'))
}

/// Nom de profil : la même règle pour le champ `nom` d'un profil, `profil_par_defaut` de `jlvi.json` et les
/// instantanés ([`crate::sauvegardes`]), car le nom devient un chemin (`{nom}`, `copies-de-securite`,
/// `surveillance`). 1 à [`LONGUEUR_NOM_DE_PROFIL`] caractères parmi les lettres sans accent, les chiffres, `-` et
/// `_`, le premier étant une lettre ou un chiffre, et pas un nom réservé de Windows ([`est_nom_reserve_windows`]).
pub fn est_nom_de_profil(nom: &str) -> bool {
    est_nom_court(nom, LONGUEUR_NOM_DE_PROFIL) && !est_nom_reserve_windows(nom)
}

/// Raison du refus d'un nom de profil (`raison.nom_de_profil`), qui dit la règle.
pub(crate) fn nom_de_profil_invalide(champ: impl Into<String>, valeur: impl Into<String>) -> Erreur {
    Erreur::nouvelle("raison.nom_de_profil")
        .avec("champ", champ)
        .avec("valeur", valeur)
}

// ---------------------------------------------------------------------------------------------------------------
// Écriture atomique

static COMPTEUR_TEMPORAIRES: AtomicU64 = AtomicU64::new(0);

/// Écrit `contenu` dans `chemin` de façon atomique : fichier temporaire `.<nom>.<pid>-<n>.tmp` créé dans le même
/// dossier, écrit, vidé sur le disque, puis renommé par-dessus `chemin`.
///
/// Si l'écriture échoue, le fichier temporaire est retiré et `chemin` garde son ancien contenu (ou reste absent).
/// Un arrêt brutal pendant l'écriture laisse au pire un `.tmp` orphelin, jamais un `chemin` à moitié écrit. Le
/// dossier doit exister : cette fonction ne crée aucun dossier.
pub fn ecrire_atomique(chemin: &Path, contenu: &[u8]) -> Result<(), Erreur> {
    ecrire_atomique_avec(chemin, |fichier| fichier.write_all(contenu))
}

fn ecrire_atomique_avec(chemin: &Path, ecrire: impl FnOnce(&mut File) -> io::Result<()>) -> Result<(), Erreur> {
    let nom = chemin
        .file_name()
        .ok_or_else(|| erreur_ecriture(chemin, &io::Error::from(io::ErrorKind::InvalidInput)))?;
    let dossier = match chemin.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let (temporaire, mut fichier) =
        creer_temporaire(dossier, &nom.to_string_lossy()).map_err(|e| erreur_ecriture(chemin, &e))?;
    let resultat = ecrire(&mut fichier).and_then(|()| fichier.sync_all());
    drop(fichier);
    if let Err(e) = resultat.and_then(|()| renommer(&temporaire, chemin)) {
        // Seul notre propre fichier temporaire est retiré, jamais `chemin`.
        let _ = fs::remove_file(&temporaire);
        return Err(erreur_ecriture(chemin, &e));
    }
    Ok(())
}

/// Comme [`ecrire_atomique`], sans jamais remplacer un fichier existant : rend `Ok(false)`, sans rien écrire, si
/// `chemin` existe déjà.
///
/// Le fichier temporaire, écrit et vidé sur le disque, reçoit `chemin` pour second nom (lien physique) : la création
/// échoue d'elle-même si `chemin` existe, même s'il apparaît entre-temps, et un lecteur voit tout le contenu ou
/// aucun fichier. Le nom temporaire est retiré ensuite. Sur un disque sans liens physiques (FAT32, exFAT), le
/// fichier est renommé après un contrôle d'existence. Le dossier doit exister.
pub fn ecrire_atomique_sans_remplacer(chemin: &Path, contenu: &[u8]) -> Result<bool, Erreur> {
    let nom = chemin
        .file_name()
        .ok_or_else(|| erreur_ecriture(chemin, &io::Error::from(io::ErrorKind::InvalidInput)))?;
    let dossier = match chemin.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let (temporaire, mut fichier) =
        creer_temporaire(dossier, &nom.to_string_lossy()).map_err(|e| erreur_ecriture(chemin, &e))?;
    let ecrit = fichier.write_all(contenu).and_then(|()| fichier.sync_all());
    drop(fichier);
    let resultat = ecrit.and_then(|()| match fs::hard_link(&temporaire, chemin) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(_) if fs::symlink_metadata(chemin).is_ok() => Ok(false),
        // Disque sans liens physiques : contrôle puis renommage, la seule voie possible.
        Err(_) => renommer(&temporaire, chemin).map(|()| true),
    });
    // Seul notre propre nom temporaire est retiré, jamais `chemin` (après un renommage, il n'existe plus).
    let _ = fs::remove_file(&temporaire);
    resultat.map_err(|e| erreur_ecriture(chemin, &e))
}

fn creer_temporaire(dossier: &Path, nom: &str) -> io::Result<(PathBuf, File)> {
    let mut derniere = None;
    for _ in 0..100 {
        let n = COMPTEUR_TEMPORAIRES.fetch_add(1, Ordering::Relaxed);
        let temporaire = dossier.join(format!(".{nom}.{}-{n}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temporaire) {
            Ok(fichier) => return Ok((temporaire, fichier)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => derniere = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(derniere.unwrap_or_else(|| io::Error::from(io::ErrorKind::AlreadyExists)))
}

/// Renommage avec quelques nouvelles tentatives : un antivirus ou un indexeur peut tenir le fichier un instant.
fn renommer(de: &Path, vers: &Path) -> io::Result<()> {
    let mut essai = 0;
    loop {
        match fs::rename(de, vers) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && essai < 10 => {
                essai += 1;
                std::thread::sleep(Duration::from_millis(20 * essai));
            }
            autre => return autre,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Réglages du lanceur

/// Réglages du lanceur, lus dans `jlvi.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Racine des données de JLVI : profils, copies des sauvegardes, caches, journaux (par. 5.4).
    pub racine: PathBuf,
    /// Profil choisi au démarrage.
    pub profil_par_defaut: Option<String>,
    /// Dossiers protégés communs à tous les profils (S1), en plus de ceux de chaque profil.
    pub dossiers_proteges: Vec<PathBuf>,
    /// Drapeau du banc choisi par l'utilisateur ; `None` : aucun drapeau n'est surveillé.
    pub drapeau_banc: Option<PathBuf>,
    /// Avertissement sous ce nombre de Go libres sur le disque du cache (S9).
    pub place_libre_minimum_go: u64,
    /// Langue des textes ; `en` par défaut ([`ChoixLangue::PAR_DEFAUT`]).
    pub langue: ChoixLangue,
    /// Dossier du jeu trouvé sur ce PC par `configurer`, proposé aux nouveaux profils.
    pub dossier_du_jeu: Option<PathBuf>,
    /// Préréglage de l'annexe A conseillé pour ce PC.
    pub prereglage: Option<Prereglage>,
    /// Réglages de la couche conseillés pour ce PC, dans l'ordre : `(variable LARP_… ou option --…, valeur)`, la
    /// forme de [`crate::environnement::Contexte::reglages`], au lancement, filtrés par
    /// [`crate::environnement::reglages_de_la_machine`] : seules passent les variables citées dans `paquet.options_connues`
    /// que le profil ne pose pas. Les variables tenues par JLVI (S6) et celles du code tiers (S5) sont refusées ici.
    pub reglages: Vec<(String, String)>,
    /// Mode diagnostic (lanceur 0.4.0), éteint par défaut : la couche reçoit `LARP_DIAGNOSTIC=1`, et écrit son journal
    /// des plantages (`LARP_CRASH_LOG`) et ses minidumps (`LARP_CRASH_DUMP_DIR`) dans `journaux\diagnostic\<profil>`.
    pub mode_diagnostic: bool,
}

impl Config {
    /// Réglages par défaut pour cette racine.
    pub fn nouvelle(racine: impl Into<PathBuf>) -> Self {
        Self {
            racine: racine.into(),
            profil_par_defaut: None,
            dossiers_proteges: Vec::new(),
            drapeau_banc: None,
            place_libre_minimum_go: PLACE_LIBRE_MINIMUM_GO,
            langue: ChoixLangue::PAR_DEFAUT,
            dossier_du_jeu: None,
            prereglage: None,
            reglages: Vec::new(),
            mode_diagnostic: false,
        }
    }

    /// Lit et valide `fichier`.
    pub fn lire(fichier: &Path) -> Result<Self, Erreur> {
        let json = lire_fichier_json(fichier)?;
        Self::depuis_json(&json, fichier)
    }

    /// Lit `fichier` s'il existe ; sinon rend les réglages par défaut, avec pour racine le dossier du fichier.
    /// Rien n'est écrit.
    pub fn charger_ou_defaut(fichier: &Path) -> Result<Self, Erreur> {
        match fs::metadata(fichier) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let racine = fichier.parent().map(Path::to_path_buf).unwrap_or_default();
                let config = Self::nouvelle(racine);
                config.valider(fichier)?;
                Ok(config)
            }
            _ => Self::lire(fichier),
        }
    }

    /// Lit et valide un texte JSON ; `fichier` ne sert qu'aux messages.
    pub fn depuis_texte(texte: &str, fichier: &Path) -> Result<Self, Erreur> {
        let json = analyser_json(texte, fichier)?;
        Self::depuis_json(&json, fichier)
    }

    fn depuis_json(json: &Json, fichier: &Path) -> Result<Self, Erreur> {
        let config = Self::depuis_objet(json).map_err(|raison| invalide(fichier, raison))?;
        config.valider(fichier)?;
        Ok(config)
    }

    fn depuis_objet(json: &Json) -> Result<Self, Erreur> {
        let objet = Objet::racine(json)?;
        objet.controler(&CHAMPS_CONFIG, &OBLIGATOIRES_CONFIG)?;
        let format = objet.entier("format")?.ok_or_else(|| champ_manquant("format"))?;
        if format != FORMAT_CONFIG {
            return Err(champ_invalide("format", format.to_string()));
        }
        Ok(Self {
            racine: PathBuf::from(objet.texte_obligatoire("racine")?),
            profil_par_defaut: objet.texte("profil_par_defaut")?.map(str::to_owned),
            dossiers_proteges: objet
                .liste_de_textes("dossiers_proteges")?
                .unwrap_or_default()
                .into_iter()
                .map(PathBuf::from)
                .collect(),
            drapeau_banc: objet.texte("drapeau_banc")?.map(PathBuf::from),
            place_libre_minimum_go: objet
                .entier("place_libre_minimum_go")?
                .unwrap_or(PLACE_LIBRE_MINIMUM_GO),
            langue: match objet.texte("langue")? {
                None => ChoixLangue::PAR_DEFAUT,
                Some(code) => ChoixLangue::depuis_code(code).ok_or_else(|| champ_invalide("langue", code))?,
            },
            dossier_du_jeu: objet.texte("dossier_du_jeu")?.map(PathBuf::from),
            prereglage: match objet.texte("prereglage")? {
                None => None,
                Some(nom) => {
                    Some(Prereglage::depuis_identifiant(nom).ok_or_else(|| champ_invalide("prereglage", nom))?)
                }
            },
            reglages: match objet.objet("reglages")? {
                None => Vec::new(),
                Some(reglages) => {
                    reglages.controler_doubles()?;
                    reglages
                        .entrees()
                        .iter()
                        .map(|(nom, valeur)| match valeur {
                            Json::Texte(valeur) => Ok((nom.clone(), valeur.clone())),
                            _ => Err(Erreur::nouvelle("raison.type_texte").avec("champ", reglages.nom(nom))),
                        })
                        .collect::<Result<Vec<_>, _>>()?
                }
            },
            mode_diagnostic: objet.booleen("mode_diagnostic")?.unwrap_or(false),
        })
    }

    /// Valide les valeurs ; `fichier` ne sert qu'aux messages.
    ///
    /// La racine est refusée si c'est un chemin réseau, si elle n'est pas absolue, ou si elle est égale à un dossier
    /// protégé ou à l'intérieur de l'un d'eux (`refus.racine`).
    pub fn valider(&self, fichier: &Path) -> Result<(), Erreur> {
        let racine = chemin_texte(&self.racine);
        let refus_racine = |raison: Erreur| {
            Erreur::nouvelle("refus.racine")
                .avec("dossier", racine.as_str())
                .avec_raison("raison", raison)
        };
        if est_chemin_reseau(&racine) {
            return Err(refus_racine(Erreur::nouvelle("raison.chemin_reseau")));
        }
        if !est_chemin_absolu(&racine) {
            return Err(invalide(fichier, chemin_absolu_attendu("racine", racine.as_str())));
        }
        if let Some(nom) = &self.profil_par_defaut
            && !est_nom_de_profil(nom)
        {
            return Err(invalide(
                fichier,
                nom_de_profil_invalide("profil_par_defaut", nom.as_str()),
            ));
        }
        for protege in &self.dossiers_proteges {
            let protege = chemin_texte(protege);
            if !est_chemin_absolu(&protege) {
                return Err(invalide(fichier, chemin_absolu_attendu("dossiers_proteges", protege)));
            }
            if matches!(relation(&racine, &protege), Some(Relation::Egal | Relation::Dedans)) {
                return Err(refus_racine(Erreur::nouvelle("raison.dossier_protege")));
            }
        }
        if let Some(drapeau) = &self.drapeau_banc {
            let drapeau = chemin_texte(drapeau);
            if !est_chemin_absolu(&drapeau) {
                return Err(invalide(fichier, chemin_absolu_attendu("drapeau_banc", drapeau)));
            }
        }
        if let Some(jeu) = &self.dossier_du_jeu {
            let jeu = chemin_texte(jeu);
            if !est_chemin_absolu(&jeu) {
                return Err(invalide(fichier, chemin_absolu_attendu("dossier_du_jeu", jeu)));
            }
        }
        for (i, (nom, valeur)) in self.reglages.iter().enumerate() {
            let champ = format!("reglages.{nom}");
            if !est_nom_de_reglage(nom) || VARIABLES_INTERDITES_EN_REGLAGE.contains(&nom.as_str()) {
                return Err(invalide(fichier, champ_invalide(champ, nom.as_str())));
            }
            if self.reglages[..i].iter().any(|(autre, _)| autre == nom) {
                return Err(invalide(
                    fichier,
                    Erreur::nouvelle("raison.champ_double").avec("champ", champ),
                ));
            }
            if !est_valeur_de_reglage(valeur) {
                return Err(invalide(fichier, champ_invalide(champ, valeur.as_str())));
            }
        }
        Ok(())
    }

    /// Texte JSON de ces réglages, champs dans l'ordre du format.
    pub fn vers_json(&self) -> Result<String, Erreur> {
        let mut champs = vec![
            ("format".to_owned(), Json::Nombre(FORMAT_CONFIG.into())),
            ("racine".to_owned(), Json::texte(chemin_texte(&self.racine))),
        ];
        if let Some(nom) = &self.profil_par_defaut {
            champs.push(("profil_par_defaut".to_owned(), Json::texte(nom.as_str())));
        }
        let proteges: Vec<String> = self.dossiers_proteges.iter().map(|p| chemin_texte(p)).collect();
        champs.push(("dossiers_proteges".to_owned(), Json::liste_de_textes(&proteges)));
        if let Some(drapeau) = &self.drapeau_banc {
            champs.push(("drapeau_banc".to_owned(), Json::texte(chemin_texte(drapeau))));
        }
        champs.push((
            "place_libre_minimum_go".to_owned(),
            Json::Nombre(self.place_libre_minimum_go.into()),
        ));
        if self.langue != ChoixLangue::PAR_DEFAUT {
            champs.push(("langue".to_owned(), Json::texte(self.langue.code())));
        }
        if let Some(jeu) = &self.dossier_du_jeu {
            champs.push(("dossier_du_jeu".to_owned(), Json::texte(chemin_texte(jeu))));
        }
        if let Some(prereglage) = self.prereglage {
            champs.push(("prereglage".to_owned(), Json::texte(prereglage.identifiant())));
        }
        if !self.reglages.is_empty() {
            let reglages = self
                .reglages
                .iter()
                .map(|(nom, valeur)| (nom.clone(), Json::texte(valeur.as_str())))
                .collect();
            champs.push(("reglages".to_owned(), Json::Objet(reglages)));
        }
        if self.mode_diagnostic {
            champs.push(("mode_diagnostic".to_owned(), Json::Booleen(true)));
        }
        Json::Objet(champs).vers_texte()
    }

    /// Valide puis écrit `fichier` de façon atomique ; son dossier est créé s'il manque.
    pub fn ecrire(&self, fichier: &Path) -> Result<(), Erreur> {
        let texte = self.preparer_ecriture(fichier)?;
        ecrire_atomique(fichier, texte.as_bytes())
    }

    /// Comme [`Config::ecrire`], sans jamais remplacer un `fichier` existant : `Ok(false)` s'il existe déjà, et
    /// rien n'est alors écrit ([`ecrire_atomique_sans_remplacer`]).
    pub fn ecrire_nouveau(&self, fichier: &Path) -> Result<bool, Erreur> {
        let texte = self.preparer_ecriture(fichier)?;
        ecrire_atomique_sans_remplacer(fichier, texte.as_bytes())
    }

    /// Valide, met en texte et crée le dossier de `fichier` s'il manque.
    fn preparer_ecriture(&self, fichier: &Path) -> Result<String, Erreur> {
        self.valider(fichier)?;
        let texte = self.vers_json()?;
        if let Some(dossier) = fichier.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dossier).map_err(|e| erreur_ecriture(dossier, &e))?;
        }
        Ok(texte)
    }

    /// Dossier des profils : `<racine>\profils`.
    pub fn dossier_profils(&self) -> PathBuf {
        self.racine.join(DOSSIER_PROFILS)
    }

    /// Drapeau du banc à surveiller : celui des réglages. Aucun chemin n'est supposé par défaut : le banc est un outil
    /// propre à chaque PC, son drapeau se donne dans `jlvi.json` (champ `drapeau_banc`).
    pub fn drapeau_banc_effectif(&self) -> Option<PathBuf> {
        self.drapeau_banc.clone()
    }
}

fn invalide(fichier: &Path, raison: Erreur) -> Erreur {
    Erreur::nouvelle("erreur.reglages")
        .avec("fichier", affiche(fichier))
        .avec_raison("detail", raison)
}

/// Racine par défaut : `%LOCALAPPDATA%\JLVI`, ou `donnees` à côté de l'exe en mode portable ([`crate::portable`]).
/// `None` si `%LOCALAPPDATA%` manque ou si le mode portable est refusé à cet endroit : l'exe le dit au démarrage.
pub fn racine_par_defaut() -> Option<PathBuf> {
    crate::portable::emplacement()
        .ok()
        .map(|emplacement| emplacement.racine().to_path_buf())
}

/// Emplacement habituel des réglages : `<racine par défaut>\jlvi.json` ([`racine_par_defaut`]).
pub fn fichier_config_par_defaut() -> Option<PathBuf> {
    racine_par_defaut().map(|r| r.join(NOM_FICHIER_CONFIG))
}

// ---------------------------------------------------------------------------------------------------------------
// Langue des textes (jalon 213)

/// Champ `langue` de `fichier`, lu seul et sans contrôler le reste : la langue sert aussi à dire en quoi les
/// réglages sont invalides. `None` si le fichier manque ou ne se lit pas, si le champ manque ou si sa valeur n'est
/// pas `fr`, `en` ou `auto` ; [`Config::lire`] refusera ensuite ce qui doit l'être. Rien n'est écrit.
pub fn langue_des_reglages(fichier: &Path) -> Option<ChoixLangue> {
    let json = lire_fichier_json(fichier).ok()?;
    let code = Objet::racine(&json).ok()?.texte("langue").ok()??;
    ChoixLangue::depuis_code(code)
}

/// Dossiers protégés (`dossiers_proteges`) et dossier du jeu (`dossier_du_jeu`) cités par `fichier`, lus seuls et
/// sans contrôler le reste, comme [`langue_des_reglages`] : le mode portable les protège avant toute lecture des
/// réglages ([`crate::portable`]). Un champ absent ou mal formé, ou un fichier illisible, ne donne rien ;
/// [`Config::lire`] refusera ensuite ce qui doit l'être. Rien n'est écrit.
pub(crate) fn dossiers_cites(fichier: &Path) -> (Vec<PathBuf>, Option<PathBuf>) {
    let Ok(json) = lire_fichier_json(fichier) else {
        return (Vec::new(), None);
    };
    let Ok(objet) = Objet::racine(&json) else {
        return (Vec::new(), None);
    };
    let proteges = objet
        .liste_de_textes("dossiers_proteges")
        .ok()
        .flatten()
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let jeu = objet.texte("dossier_du_jeu").ok().flatten().map(PathBuf::from);
    (proteges, jeu)
}

/// Langue des textes au démarrage d'un exe : `explicite` (option `--langue`), sinon le champ `langue` de `fichier`
/// (les réglages du lanceur), sinon l'anglais ([`ChoixLangue::PAR_DEFAUT`]). `auto`, donné par l'option ou le
/// réglage, prend la langue de l'interface de Windows, donnée par `systeme` ([`textes::langue_du_systeme`] pour le
/// vrai système), et le français si elle est inconnue. `fichier` n'est lu que sans `explicite`, et `systeme` n'est
/// appelé que pour `auto`.
pub fn langue_choisie(
    explicite: Option<ChoixLangue>,
    fichier: Option<&Path>,
    systeme: impl FnOnce() -> Option<Langue>,
) -> Langue {
    match explicite
        .or_else(|| fichier.and_then(langue_des_reglages))
        .unwrap_or_default()
    {
        ChoixLangue::Fixe(langue) => langue,
        ChoixLangue::Auto => ChoixLangue::Auto.resoudre(systeme()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Outils de test partagés avec crate::profils

#[cfg(test)]
pub(crate) mod essais {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Dossier temporaire propre au test, sous `%TEMP%`, retiré à la fin du test.
    pub(crate) struct DossierTemporaire(PathBuf);

    impl DossierTemporaire {
        pub(crate) fn nouveau(nom: &str) -> Self {
            static COMPTEUR: AtomicU64 = AtomicU64::new(0);
            let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
            let chemin = std::env::temp_dir().join(format!("jlvi-t12-{nom}-{}-{n}", std::process::id()));
            fs::create_dir_all(&chemin).expect("dossier temporaire impossible à créer");
            Self(chemin)
        }

        pub(crate) fn chemin(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for DossierTemporaire {
        fn drop(&mut self) {
            // Dossier créé par le test lui-même, sous %TEMP%.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Fichiers temporaires d'écriture atomique (`*.tmp`) restés dans `dossier`.
    pub(crate) fn temporaires_restants(dossier: &Path) -> Vec<String> {
        fs::read_dir(dossier)
            .expect("dossier illisible")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|nom| nom.ends_with(".tmp"))
            .collect()
    }

    /// Clés de textes citées dans un source (`"refus.…"`, `"raison.…"`, `"erreur.…"`).
    pub(crate) fn cles_citees(source: &str) -> Vec<String> {
        let mut cles = Vec::new();
        for famille in ["\"refus.", "\"raison.", "\"erreur."] {
            let mut reste = source;
            while let Some(debut) = reste.find(famille) {
                let apres = &reste[debut + 1..];
                let fin = apres
                    .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.'))
                    .unwrap_or(apres.len());
                if apres[fin..].starts_with('"') && !apres[..fin].ends_with('.') {
                    cles.push(apres[..fin].to_owned());
                }
                reste = &apres[fin..];
            }
        }
        cles.sort();
        cles.dedup();
        cles
    }

    /// Fichier creux de `taille` octets : marqué creux (`FSCTL_SET_SPARSE`) puis allongé, ses trous se lisent comme
    /// des zéros sans prendre de place ni être écrits sur le disque. Seuls les `morceaux` (position, octets) sont
    /// écrits. Sert à simuler un journal de plusieurs centaines de Mo.
    #[cfg(windows)]
    pub(crate) fn fichier_creux(chemin: &Path, taille: u64, morceaux: &[(u64, &[u8])]) {
        use std::ffi::c_void;
        use std::io::{Seek, SeekFrom, Write};
        use std::os::windows::io::AsRawHandle;
        use std::ptr::null_mut;

        const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn DeviceIoControl(
                poignee: *mut c_void,
                code: u32,
                entree: *const c_void,
                taille_entree: u32,
                sortie: *mut c_void,
                taille_sortie: u32,
                rendus: *mut u32,
                recouvrement: *mut c_void,
            ) -> i32;
        }

        let mut fichier = fs::File::create(chemin).expect("fichier creux");
        let mut rendus = 0u32;
        // SAFETY: la poignée vient du fichier ouvert en écriture, vivant pendant l'appel ; sans tampon d'entrée,
        // FSCTL_SET_SPARSE marque le fichier creux ; aucune sortie n'est demandée et l'appel est synchrone.
        let reussi = unsafe {
            DeviceIoControl(
                fichier.as_raw_handle(),
                FSCTL_SET_SPARSE,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                &mut rendus,
                null_mut(),
            )
        };
        assert_ne!(reussi, 0, "FSCTL_SET_SPARSE : {}", std::io::Error::last_os_error());
        fichier.set_len(taille).expect("taille du fichier creux");
        for (position, octets) in morceaux {
            fichier.seek(SeekFrom::Start(*position)).unwrap();
            fichier.write_all(octets).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::essais::{DossierTemporaire, cles_citees, temporaires_restants};
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::thread;

    const FICHIER: &str = r"X:\JLVI\jlvi.json";

    fn refus(texte: &str) -> Erreur {
        Config::depuis_texte(texte, Path::new(FICHIER)).expect_err("les réglages devaient être refusés")
    }

    /// Refus `erreur.reglages` dont la raison a la clé `cle` (et le champ `champ`, s'il est donné).
    fn verifier_raison(erreur: &Erreur, cle: &str, champ: Option<&str>) {
        assert_eq!(erreur.cle(), "erreur.reglages", "{erreur}");
        assert_eq!(erreur.parametre("fichier"), Some(FICHIER));
        let raison = erreur.raison().expect("raison attendue");
        assert_eq!(raison.cle(), cle, "{erreur}");
        if let Some(champ) = champ {
            assert_eq!(raison.parametre("champ"), Some(champ), "{erreur}");
        }
    }

    #[test]
    fn chaque_cle_citee_existe_dans_fr_json() {
        let cles = cles_citees(include_str!("config.rs"));
        assert!(cles.len() >= 15, "clés trouvées : {cles:?}");
        for cle in cles {
            assert!(textes::existe(&cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn config_par_defaut_valide_et_relue_a_l_identique() {
        let dossier = DossierTemporaire::nouveau("config-aller-retour");
        let fichier = dossier.chemin().join("sous-dossier").join(NOM_FICHIER_CONFIG);
        let mut config = Config::nouvelle(dossier.chemin());
        config.profil_par_defaut = Some("G7".to_owned());
        config.dossiers_proteges = vec![PathBuf::from(r"D:\exemple\vraies-sauvegardes")];
        config.drapeau_banc = Some(PathBuf::from(r"D:\exemple\banc\series-running.flag"));
        config.place_libre_minimum_go = 8;
        config.langue = ChoixLangue::Fixe(Langue::Anglais);
        config.ecrire(&fichier).expect("écriture des réglages");
        assert_eq!(Config::lire(&fichier).expect("relecture"), config);
        assert!(temporaires_restants(fichier.parent().unwrap()).is_empty());

        let minimale = Config::nouvelle(dossier.chemin());
        minimale.ecrire(&fichier).expect("réécriture");
        let relue = Config::lire(&fichier).expect("relecture");
        assert_eq!(relue, minimale);
        assert_eq!(relue.place_libre_minimum_go, PLACE_LIBRE_MINIMUM_GO);
        assert_eq!(relue.dossier_profils(), dossier.chemin().join("profils"));
    }

    #[test]
    fn config_minimale_lue_avec_les_valeurs_par_defaut() {
        let config = Config::depuis_texte(r#"{ "format": 1, "racine": "D:\\JLVI" }"#, Path::new(FICHIER)).unwrap();
        assert_eq!(config, Config::nouvelle(r"D:\JLVI"));
        // Revue M11 : aucun drapeau du banc par défaut, il vient seulement de jlvi.json (champ drapeau_banc).
        assert_eq!(config.drapeau_banc_effectif(), None);
    }

    /// Revue M10 : noms réservés de Windows, dans toutes les casses, avec ou sans extension ; la règle des noms de
    /// profil les refuse.
    #[test]
    fn noms_reserves_de_windows() {
        for reserve in [
            "CON",
            "con",
            "Prn",
            "AUX",
            "nul",
            "NUL.txt",
            "nul.tar.gz",
            "Com1 .log",
            "COM0",
            "com9",
            "LPT1",
            "lpt0",
            "COM\u{b9}",
            "LPT\u{b3}",
            "CONIN$",
            "conout$",
            "NUL ",
        ] {
            assert!(est_nom_reserve_windows(reserve), "{reserve:?}");
            assert!(!est_nom_de_profil(reserve), "{reserve:?}");
        }
        for permis in ["CONSOLE", "COM10", "LPT", "NULL", "AUXI", "G7-NUL", "x.NUL", "", "COMA"] {
            assert!(!est_nom_reserve_windows(permis), "{permis:?}");
        }
        for nom in ["G7", "H4_rc4", "FPL-leger", "COM10", "abcdefghijklmnopqrstuvwxyz012345"] {
            assert!(est_nom_de_profil(nom), "{nom}");
        }
    }

    /// Revue M11 : le code ne contient aucun chemin propre au PC de ses auteurs (bureau, banc, lecteur F:).
    #[test]
    fn aucun_chemin_propre_a_un_pc_dans_le_code() {
        for (nom, source) in [
            ("config.rs", include_str!("config.rs")),
            ("chemins.rs", include_str!("chemins.rs")),
        ] {
            let code = source.split(concat!("#[cfg", "(test)]")).next().unwrap();
            for motif in [
                concat!("Gta", " 6"),
                concat!(r"opti\", "bench"),
                concat!(r"F:\", "UserData"),
                concat!(r"Desktop\", "Gta"),
            ] {
                assert!(!code.contains(motif), "{nom} contient « {motif} »");
            }
        }
    }

    #[test]
    fn config_absente_donne_les_valeurs_par_defaut_sans_rien_ecrire() {
        let dossier = DossierTemporaire::nouveau("config-absente");
        let fichier = dossier.chemin().join(NOM_FICHIER_CONFIG);
        let config = Config::charger_ou_defaut(&fichier).expect("valeurs par défaut");
        assert_eq!(config, Config::nouvelle(dossier.chemin()));
        assert!(!fichier.exists(), "charger_ou_defaut ne doit rien écrire");
    }

    #[test]
    fn config_emplacements_par_defaut() {
        if let Some(racine) = racine_par_defaut() {
            assert!(racine.ends_with(NOM_DOSSIER_JLVI));
            assert_eq!(fichier_config_par_defaut(), Some(racine.join(NOM_FICHIER_CONFIG)));
        }
    }

    #[test]
    fn config_reglages_de_la_machine_relus_dans_l_ordre() {
        let dossier = DossierTemporaire::nouveau("config-machine");
        let fichier = dossier.chemin().join(NOM_FICHIER_CONFIG);
        let mut config = Config::nouvelle(dossier.chemin());
        config.dossier_du_jeu = Some(PathBuf::from(r"Q:\Jeux\GTA6"));
        config.prereglage = Some(Prereglage::Net);
        config.reglages = vec![
            ("--console".to_owned(), "series-s".to_owned()),
            ("LARP_UPSCALER".to_owned(), "dlss".to_owned()),
            ("LARP_TEXTURE_DETAIL".to_owned(), "1 level down".to_owned()),
            ("LARP_CORES_BG".to_owned(), "1".to_owned()),
        ];
        config.ecrire(&fichier).expect("écriture");
        assert_eq!(Config::lire(&fichier).expect("relecture"), config);
        let texte = fs::read_to_string(&fichier).unwrap();
        let rang = |motif: &str| texte.find(motif).unwrap_or_else(|| panic!("{motif} absent de {texte}"));
        assert!(rang("--console") < rang("LARP_UPSCALER") && rang("LARP_UPSCALER") < rang("LARP_CORES_BG"));
        assert!(texte.contains("\"prereglage\": \"net\""), "{texte}");
        // Sans ces champs, rien n'est écrit pour eux.
        Config::nouvelle(dossier.chemin()).ecrire(&fichier).unwrap();
        let texte = fs::read_to_string(&fichier).unwrap();
        assert!(!texte.contains("reglages") && !texte.contains("dossier_du_jeu") && !texte.contains("prereglage"));
    }

    #[test]
    fn config_reglages_refuses() {
        let avec = |champs: &str| refus(&format!(r#"{{ "format": 1, "racine": "D:\\J", {champs} }}"#));
        let code_tiers = r#""reglages": { "LARP_MODS_DIR": "Q:\\x" }"#; // jlvi-securite: lecture seule (refus testé)
        for (champs, cle, champ) in [
            (
                r#""reglages": { "LARP_NO_MODS": "1" }"#,
                "raison.champ_invalide",
                "reglages.LARP_NO_MODS",
            ),
            (
                r#""reglages": { "LARP_DATA_DIR": "Q:\\x" }"#,
                "raison.champ_invalide",
                "reglages.LARP_DATA_DIR",
            ),
            (code_tiers, "raison.champ_invalide", "reglages.LARP_MODS_DIR"),
            (
                r#""reglages": { "larp_upscaler": "dlss" }"#,
                "raison.champ_invalide",
                "reglages.larp_upscaler",
            ),
            (
                r#""reglages": { "--Console": "series-s" }"#,
                "raison.champ_invalide",
                "reglages.--Console",
            ),
            (
                r#""reglages": { "VICTORY_X": "1" }"#,
                "raison.champ_invalide",
                "reglages.VICTORY_X",
            ),
            (
                r#""reglages": { "LARP_X": "{jeu}" }"#,
                "raison.champ_invalide",
                "reglages.LARP_X",
            ),
            (
                r#""reglages": { "LARP_X": "" }"#,
                "raison.champ_invalide",
                "reglages.LARP_X",
            ),
            (
                r#""reglages": { "LARP_X": " 1" }"#,
                "raison.champ_invalide",
                "reglages.LARP_X",
            ),
            (r#""reglages": { "LARP_X": 1 }"#, "raison.type_texte", "reglages.LARP_X"),
            (
                r#""reglages": { "LARP_X": "1", "LARP_X": "2" }"#,
                "raison.champ_double",
                "reglages.LARP_X",
            ),
            (r#""reglages": ["LARP_X"]"#, "raison.type_objet", "reglages"),
            (r#""prereglage": "ultra""#, "raison.champ_invalide", "prereglage"),
            (
                r#""dossier_du_jeu": "Jeux\\GTA6""#,
                "raison.chemin_absolu",
                "dossier_du_jeu",
            ),
        ] {
            verifier_raison(&avec(champs), cle, Some(champ));
        }
        assert!(est_nom_de_reglage("LARP_FRAME_RATE") && est_nom_de_reglage("--stream-budget"));
        assert!(!est_nom_de_reglage("LARP_") && !est_nom_de_reglage("--") && !est_nom_de_reglage("--9x"));
    }

    #[test]
    fn ecriture_sans_remplacer_ne_touche_jamais_un_fichier_existant() {
        let dossier = DossierTemporaire::nouveau("atomique-sans-remplacer");
        let fichier = dossier.chemin().join("jlvi.json");
        assert_eq!(ecrire_atomique_sans_remplacer(&fichier, b"premier"), Ok(true));
        assert_eq!(fs::read(&fichier).unwrap(), b"premier");
        assert_eq!(ecrire_atomique_sans_remplacer(&fichier, b"second"), Ok(false));
        assert_eq!(fs::read(&fichier).unwrap(), b"premier");
        assert!(temporaires_restants(dossier.chemin()).is_empty());
        let config = Config::nouvelle(dossier.chemin());
        assert_eq!(config.ecrire_nouveau(&fichier), Ok(false));
        assert_eq!(fs::read(&fichier).unwrap(), b"premier");
        let neuf = dossier.chemin().join("sous").join("jlvi.json");
        assert_eq!(config.ecrire_nouveau(&neuf), Ok(true));
        assert_eq!(Config::lire(&neuf).unwrap(), config);
        assert!(temporaires_restants(dossier.chemin()).is_empty());
        assert!(temporaires_restants(&dossier.chemin().join("sous")).is_empty());
    }

    #[test]
    fn config_champ_manquant() {
        verifier_raison(&refus(r#"{ "format": 1 }"#), "raison.champ_manquant", Some("racine"));
        verifier_raison(
            &refus(r#"{ "racine": "D:\\JLVI" }"#),
            "raison.champ_manquant",
            Some("format"),
        );
    }

    #[test]
    fn config_champ_inconnu_ou_double() {
        let e = refus(r#"{ "format": 1, "racine": "D:\\JLVI", "racin": "D:\\JLVI" }"#);
        verifier_raison(&e, "raison.champ_inconnu", Some("racin"));
        assert_eq!(
            e.texte(),
            "Les réglages du lanceur sont invalides (X:\\JLVI\\jlvi.json, le champ racin est inconnu, peut-être une \
             faute de frappe)."
        );
        let e = refus(r#"{ "format": 1, "racine": "D:\\JLVI", "racine": "E:\\JLVI" }"#);
        verifier_raison(&e, "raison.champ_double", Some("racine"));
    }

    #[test]
    fn config_mauvais_types() {
        verifier_raison(
            &refus(r#"{ "format": "1", "racine": "D:\\J" }"#),
            "raison.type_entier",
            Some("format"),
        );
        verifier_raison(
            &refus(r#"{ "format": 1, "racine": 3 }"#),
            "raison.type_texte",
            Some("racine"),
        );
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "place_libre_minimum_go": -1 }"#);
        verifier_raison(&e, "raison.type_entier", Some("place_libre_minimum_go"));
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "place_libre_minimum_go": 2.5 }"#);
        verifier_raison(&e, "raison.type_entier", Some("place_libre_minimum_go"));
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "dossiers_proteges": "D:\\x" }"#);
        verifier_raison(&e, "raison.type_liste", Some("dossiers_proteges"));
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "dossiers_proteges": [1] }"#);
        verifier_raison(&e, "raison.type_liste", Some("dossiers_proteges"));
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "profil_par_defaut": null }"#);
        verifier_raison(&e, "raison.type_texte", Some("profil_par_defaut"));
        verifier_raison(&refus(r#"[1, 2]"#), "raison.pas_un_objet", None);
    }

    #[test]
    fn config_valeurs_invalides() {
        verifier_raison(
            &refus(r#"{ "format": 2, "racine": "D:\\J" }"#),
            "raison.champ_invalide",
            Some("format"),
        );
        verifier_raison(
            &refus(r#"{ "format": 1, "racine": "JLVI" }"#),
            "raison.chemin_absolu",
            Some("racine"),
        );
        verifier_raison(
            &refus(r#"{ "format": 1, "racine": "" }"#),
            "raison.chemin_absolu",
            Some("racine"),
        );
        // Même règle que le champ nom d'un profil (est_nom_de_profil), avec un message qui la dit : noms réservés de
        // Windows compris (revue M10), avec ou sans extension, dans toutes les casses.
        for nom in [
            "G7 keep",
            "CON",
            "nul",
            "Com1",
            "LPT9",
            "AUX",
            "PRN",
            "COM0",
            "G7.",
            "-G7",
            "FPL-léger",
        ] {
            let texte = format!(r#"{{ "format": 1, "racine": "D:\\J", "profil_par_defaut": "{nom}" }}"#);
            let e = refus(&texte);
            verifier_raison(&e, "raison.nom_de_profil", Some("profil_par_defaut"));
            assert_eq!(e.raison().unwrap().parametre("valeur"), Some(nom));
            assert!(e.texte().contains("CON"), "{e}");
        }
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "dossiers_proteges": ["data"] }"#);
        verifier_raison(&e, "raison.chemin_absolu", Some("dossiers_proteges"));
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "drapeau_banc": "banc.flag" }"#);
        verifier_raison(&e, "raison.chemin_absolu", Some("drapeau_banc"));
    }

    #[test]
    fn config_racine_reseau_ou_protegee_refusee() {
        let e = refus(r#"{ "format": 1, "racine": "\\\\serveur\\partage\\JLVI" }"#);
        assert_eq!(e.cle(), "refus.racine");
        assert_eq!(e.raison().map(Erreur::cle), Some("raison.chemin_reseau"));
        assert_eq!(
            e.texte(),
            "Refus\u{a0}: la racine de JLVI ne peut pas être \\\\serveur\\partage\\JLVI (c'est un chemin réseau)."
        );
        for racine in [r"D:\\Sauvegardes", r"d:\\sauvegardes", r"D:\\Sauvegardes\\JLVI"] {
            let texte = format!(r#"{{ "format": 1, "racine": "{racine}", "dossiers_proteges": ["D:\\Sauvegardes"] }}"#);
            let e = refus(&texte);
            assert_eq!(e.cle(), "refus.racine", "{racine}");
            assert_eq!(e.raison().map(Erreur::cle), Some("raison.dossier_protege"));
        }
        // Une racine qui contient un dossier protégé reste permise : JLVI n'écrit que dans ses sous-dossiers.
        Config::depuis_texte(
            r#"{ "format": 1, "racine": "D:\\", "dossiers_proteges": ["D:\\S"] }"#,
            Path::new(FICHIER),
        )
        .expect("racine D:\\ permise");
    }

    #[test]
    fn config_langue_fr_en_ou_auto() {
        let lue = |langue: &str| {
            let texte = format!(r#"{{ "format": 1, "racine": "D:\\J"{langue} }}"#);
            Config::depuis_texte(&texte, Path::new(FICHIER)).map(|config| config.langue)
        };
        // Sans le champ : l'anglais, la valeur par défaut.
        assert_eq!(lue(""), Ok(ChoixLangue::Fixe(Langue::Anglais)));
        assert_eq!(lue(""), Ok(ChoixLangue::PAR_DEFAUT));
        assert_eq!(lue(r#", "langue": "auto""#), Ok(ChoixLangue::Auto));
        assert_eq!(lue(r#", "langue": "fr""#), Ok(ChoixLangue::Fixe(Langue::Francais)));
        assert_eq!(lue(r#", "langue": "en""#), Ok(ChoixLangue::Fixe(Langue::Anglais)));
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "langue": "de" }"#);
        verifier_raison(&e, "raison.champ_invalide", Some("langue"));
        assert_eq!(e.raison().and_then(|r| r.parametre("valeur")), Some("de"));
        let e = refus(r#"{ "format": 1, "racine": "D:\\J", "langue": 1 }"#);
        verifier_raison(&e, "raison.type_texte", Some("langue"));
        // Écrite seulement quand elle n'est pas `en`, la valeur par défaut.
        let mut config = Config::nouvelle(r"D:\J");
        assert_eq!(config.langue, ChoixLangue::Fixe(Langue::Anglais));
        assert!(!config.vers_json().unwrap().contains("langue"));
        for (choix, ecrit) in [
            (ChoixLangue::Fixe(Langue::Francais), "\"langue\": \"fr\""),
            (ChoixLangue::Auto, "\"langue\": \"auto\""),
        ] {
            config.langue = choix;
            assert!(config.vers_json().unwrap().contains(ecrit), "{choix:?}");
            assert_eq!(
                Config::depuis_texte(&config.vers_json().unwrap(), Path::new(FICHIER)),
                Ok(config.clone())
            );
        }
    }

    #[test]
    fn langue_lue_seule_puis_choisie() {
        let dossier = DossierTemporaire::nouveau("config-langue");
        let ecrire = |nom: &str, texte: &str| {
            let fichier = dossier.chemin().join(nom);
            fs::write(&fichier, texte).unwrap();
            fichier
        };
        let anglais = ecrire("anglais.json", r#"{ "format": 1, "racine": "D:\\J", "langue": "en" }"#);
        // Réglages invalides par ailleurs : la langue se lit quand même, pour dire en anglais ce qui ne va pas.
        let invalide = ecrire(
            "invalide.json",
            r#"{ "format": 1, "racine": "J", "racin": 2, "langue": "en" }"#,
        );
        let inconnue = ecrire("inconnue.json", r#"{ "format": 1, "racine": "D:\\J", "langue": "de" }"#);
        let sans = ecrire("sans.json", r#"{ "format": 1, "racine": "D:\\J" }"#);
        let auto = ecrire("auto.json", r#"{ "format": 1, "racine": "D:\\J", "langue": "auto" }"#);
        let bom = ecrire(
            "bom.json",
            "\u{feff}{ \"format\": 1, \"racine\": \"D:\\\\J\", \"langue\": \"en\" }",
        );
        let casse = ecrire("casse.json", "{ \"langue\": ");
        let absent = dossier.chemin().join("absent.json");

        let en = Some(ChoixLangue::Fixe(Langue::Anglais));
        assert_eq!(langue_des_reglages(&anglais), en);
        assert_eq!(langue_des_reglages(&invalide), en);
        assert!(Config::lire(&invalide).is_err());
        for sans_langue in [&inconnue, &sans, &bom, &casse, &absent, &dossier.chemin().to_path_buf()] {
            assert_eq!(langue_des_reglages(sans_langue), None, "{}", sans_langue.display());
        }

        let (fr, en) = (Langue::Francais, Langue::Anglais);
        let jamais = || -> Option<Langue> { panic!("la langue de Windows ne sert que pour auto") };
        // L'option l'emporte sur les réglages, qui l'emportent sur Windows.
        assert_eq!(langue_choisie(Some(ChoixLangue::Fixe(fr)), Some(&anglais), jamais), fr);
        assert_eq!(langue_choisie(None, Some(&anglais), jamais), en);
        assert_eq!(langue_choisie(Some(ChoixLangue::Auto), Some(&anglais), || Some(fr)), fr);
        // Ni option ni réglage : l'anglais, sans consulter Windows.
        for fichier in [
            Some(sans.as_path()),
            Some(inconnue.as_path()),
            Some(absent.as_path()),
            None,
        ] {
            assert_eq!(langue_choisie(None, fichier, jamais), en);
        }
        // `auto`, dans les réglages : Windows, sinon le français.
        assert_eq!(langue_choisie(None, Some(&auto), || Some(en)), en);
        assert_eq!(langue_choisie(None, Some(&auto), || Some(fr)), fr);
        assert_eq!(langue_choisie(None, Some(&auto), || None), fr);
        assert!(!absent.exists(), "rien n'est écrit");
    }

    #[test]
    fn config_fichier_illisible_bom_ou_json_invalide() {
        let dossier = DossierTemporaire::nouveau("config-illisible");
        let absent = dossier.chemin().join("absent.json");
        assert_eq!(Config::lire(&absent).unwrap_err().cle(), "erreur.lecture");

        let avec_bom = dossier.chemin().join("bom.json");
        fs::write(&avec_bom, "\u{feff}{ \"format\": 1, \"racine\": \"D:\\\\J\" }").unwrap();
        let e = Config::lire(&avec_bom).unwrap_err();
        assert_eq!(e.cle(), "erreur.bom");
        assert!(
            e.texte()
                .ends_with("commence par un BOM\u{a0}: enregistre-le en UTF-8 sans BOM.")
        );

        let e = refus("{\n  \"format\": 1,\n  \"racine\": \"D:\\\\J\",\n}");
        assert_eq!(e.cle(), "erreur.json");
        assert_eq!(e.parametre("ligne"), Some("4"));
    }

    #[test]
    fn chemins_absolus_reseau_et_relations() {
        for bon in [r"D:\", r"D:\JLVI", r"c:\Users\x\AppData\Local\JLVI", r"D:\a b\c-d_e.f"] {
            assert!(est_chemin_absolu(bon), "{bon}");
        }
        for mauvais in [
            "",
            "D:",
            "D:JLVI",
            r"JLVI\x",
            r"\JLVI",
            r"D:\JLVI\",
            r"D:\a\..\b",
            r"D:\a\.\b",
            r"D:\a.\b",
        ] {
            assert!(!est_chemin_absolu(mauvais), "{mauvais}");
        }
        for mauvais in [r"D:\{racine}", r"D:\a b \c", "D:/JLVI", r"D:\a*b", r"\\serveur\partage"] {
            assert!(!est_chemin_absolu(mauvais), "{mauvais}");
        }
        assert!(est_chemin_reseau(r"\\serveur\partage") && est_chemin_reseau("//serveur/partage"));
        assert!(!est_chemin_reseau(r"D:\JLVI"));
        assert_eq!(relation(r"D:\A\b", r"d:\a\B\"), Some(Relation::Egal));
        assert_eq!(relation(r"D:\a\b\c", r"D:\a\b"), Some(Relation::Dedans));
        assert_eq!(relation(r"D:\a", r"D:/a/b"), Some(Relation::Contient));
        assert_eq!(relation(r"D:\", r"D:\a"), Some(Relation::Contient));
        assert_eq!(relation(r"D:\a\bc", r"D:\a\b"), None);
        assert_eq!(relation(r"D:\a", r"E:\a"), None);
        assert!(est_nom_court("G7", 32) && est_nom_court("FPL-leger", 32) && est_nom_court(&"a".repeat(32), 32));
        assert!(!est_nom_court("", 32) && !est_nom_court("-G7", 32) && !est_nom_court("G7 keep", 32));
        assert!(!est_nom_court("é", 32) && !est_nom_court(&"a".repeat(33), 32));
    }

    #[test]
    fn erreur_rendue_en_francais_avec_sa_raison() {
        let e = Erreur::nouvelle("refus.profil_invalide")
            .avec("profil", "G7")
            .avec_raison("raison", champ_manquant("paquet.exe"));
        assert_eq!(
            e.texte(),
            "Refus\u{a0}: le profil G7 est invalide (le champ paquet.exe manque)."
        );
        assert_eq!(e.to_string(), e.texte());
        assert_eq!(e.parametre("profil"), Some("G7"));
        assert_eq!(e.parametre("absent"), None);
        // Une valeur n'est jamais relue (S12).
        let e = Erreur::nouvelle("raison.champ_manquant").avec("champ", "{profil}");
        assert_eq!(e.texte(), "le champ {profil} manque");
    }

    #[test]
    fn ecriture_atomique_remplace_le_contenu_sans_laisser_de_temporaire() {
        let dossier = DossierTemporaire::nouveau("atomique-simple");
        let fichier = dossier.chemin().join("jlvi.json");
        ecrire_atomique(&fichier, b"premier").unwrap();
        assert_eq!(fs::read(&fichier).unwrap(), b"premier");
        ecrire_atomique(&fichier, b"second, plus long").unwrap();
        assert_eq!(fs::read(&fichier).unwrap(), b"second, plus long");
        assert!(temporaires_restants(dossier.chemin()).is_empty());
    }

    #[test]
    fn ecriture_atomique_interrompue_garde_l_ancien_fichier() {
        let dossier = DossierTemporaire::nouveau("atomique-interrompue");
        let fichier = dossier.chemin().join("jlvi.json");
        ecrire_atomique(&fichier, b"ancien contenu complet").unwrap();
        let gros = vec![b'x'; 1 << 20];
        let e = ecrire_atomique_avec(&fichier, |f| {
            f.write_all(&gros[..gros.len() / 2])?;
            Err(io::Error::other("coupure simulée au milieu de l'écriture"))
        })
        .expect_err("l'écriture devait échouer");
        assert_eq!(e.cle(), "erreur.ecriture");
        assert!(e.texte().contains("coupure simulée"), "{e}");
        assert_eq!(fs::read(&fichier).unwrap(), b"ancien contenu complet");
        assert!(temporaires_restants(dossier.chemin()).is_empty());

        // Sans fichier existant, rien n'apparaît.
        let neuf = dossier.chemin().join("neuf.json");
        ecrire_atomique_avec(&neuf, |f| {
            f.write_all(b"{ \"format\": ")?;
            Err(io::Error::other("coupure"))
        })
        .expect_err("l'écriture devait échouer");
        assert!(!neuf.exists());
        assert!(temporaires_restants(dossier.chemin()).is_empty());
    }

    #[test]
    fn ecriture_atomique_dans_un_dossier_absent_ou_sur_un_dossier_echoue_proprement() {
        let dossier = DossierTemporaire::nouveau("atomique-echecs");
        let e = ecrire_atomique(&dossier.chemin().join("absent").join("x.json"), b"x").unwrap_err();
        assert_eq!(e.cle(), "erreur.ecriture");
        assert!(
            !dossier.chemin().join("absent").exists(),
            "aucun dossier ne doit être créé"
        );
        let sous_dossier = dossier.chemin().join("profils");
        fs::create_dir(&sous_dossier).unwrap();
        assert_eq!(
            ecrire_atomique(&sous_dossier, b"x").unwrap_err().cle(),
            "erreur.ecriture"
        );
        assert!(sous_dossier.is_dir());
        assert!(temporaires_restants(dossier.chemin()).is_empty());
    }

    #[test]
    fn ecriture_atomique_un_lecteur_ne_voit_jamais_un_fichier_a_moitie_ecrit() {
        let dossier = DossierTemporaire::nouveau("atomique-lecteur");
        let fichier = dossier.chemin().join("jlvi.json");
        let a = vec![b'a'; 512 * 1024];
        let b = vec![b'b'; 768 * 1024];
        ecrire_atomique(&fichier, &a).unwrap();

        let fin = Arc::new(AtomicBool::new(false));
        let lues = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let lecteur = {
            let (fin, lues, fichier, a, b) = (
                Arc::clone(&fin),
                Arc::clone(&lues),
                fichier.clone(),
                a.clone(),
                b.clone(),
            );
            thread::spawn(move || {
                let mut lectures = 0u32;
                while !fin.load(Ordering::Relaxed) {
                    match fs::read(&fichier) {
                        Ok(contenu) => {
                            assert!(
                                contenu == a || contenu == b,
                                "fichier à moitié écrit : {} octets",
                                contenu.len()
                            );
                            lectures += 1;
                            lues.store(lectures, Ordering::Relaxed);
                        }
                        // Le renommage peut refuser l'ouverture un instant ; le fichier ne disparaît jamais.
                        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {}
                        Err(e) => panic!("lecture impossible : {e}"),
                    }
                }
                lectures
            })
        };
        // Sur un PC chargé, le fil lecteur peut ne démarrer qu'après les 40 écritures : elles attendent sa première
        // lecture (10 s au plus), pour que les lectures suivantes croisent bien les écritures.
        let debut = std::time::Instant::now();
        while lues.load(Ordering::Relaxed) == 0 && debut.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(1));
        }
        for i in 0..40 {
            ecrire_atomique(&fichier, if i % 2 == 0 { &b } else { &a }).expect("écriture atomique");
        }
        fin.store(true, Ordering::Relaxed);
        let lectures = lecteur.join().expect("le lecteur a vu un fichier à moitié écrit");
        assert!(lectures > 0);
        assert_eq!(fs::read(&fichier).unwrap(), a);
        assert!(temporaires_restants(dossier.chemin()).is_empty());
    }
}
