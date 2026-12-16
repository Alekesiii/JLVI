//! Édition sûre des réglages : `jlvi.json` et les profils (jalon 214 b, page Paramètres et `jlvi-launcher.exe`).
//!
//! - Le schéma : [`CHAMPS_REGLAGES`] (`jlvi.json`), [`CHAMPS_PROFIL`] (chaque champ d'un profil, ceux de `paquet`
//!   compris) et [`VARIABLES`] (les variables `LARP_*` que JLVI connaît). Chaque entrée dit son type et ses bornes ou
//!   valeurs permises ([`Genre`]), sa valeur par défaut ([`Defaut`]), l'effet d'un changement ([`Redemarrage`]) et
//!   la marque « avancé ». Libellés et descriptions sont des clés de `textes\fr.json` : `parametres.reglages.<clé>.*`,
//!   `parametres.profil.<clé>.*` et `parametres.variable.<nom en minuscules>`. [`schema`] rend tout, textes compris.
//! - [`Edition`] : les opérations sûres. Lire, modifier un champ avec validation, revenir à la valeur par défaut,
//!   créer, dupliquer, renommer et supprimer un profil, exporter et importer une configuration (un fichier JSON).
//!
//! Règles :
//! - une valeur est contrôlée avant toute écriture : type, bornes ou valeurs permises, aucun caractère de contrôle,
//!   puis le fichier entier (`Config::valider`, `Profil::valider`, une copie des sauvegardes par profil) ;
//! - un chemin où JLVI ou la couche écrit (racine, copie des sauvegardes, cache, dossier de travail, variable de
//!   chemin d'écriture, instantanés, fichier exporté) n'est jamais dans le dossier du jeu ni dans de vraies
//!   sauvegardes : comparaison sur le texte, puis sur le chemin final, jonctions suivies ([`crate::chemins`]) ;
//! - une variable n'est posée que si JLVI la connaît ([`VARIABLES`]), sinon en mode avancé seulement ; un champ ou une
//!   variable marqué « avancé » ne change qu'en mode avancé ; une valeur n'a jamais de caractère de contrôle ;
//! - chaque écriture est atomique ([`config::ecrire_atomique`]) et précédée d'un instantané de l'ancienne version,
//!   dans `<racine>\instantanes-reglages` ([`DOSSIER_INSTANTANES`]), où les 50 plus récents de chaque fichier sont
//!   gardés ([`elaguer_instantanes`] : seuls des instantanés créés par JLVI dans ce dossier sont retirés) ;
//! - supprimer un profil met son fichier de côté dans ce même dossier : sa copie des sauvegardes et son cache ne sont
//!   jamais touchés ;
//! - un import est validé en entier (réglages, chaque profil, copies distinctes, chemins) avant la première
//!   écriture ; la racine de JLVI reste celle de ce PC.
//!
//! Le retour aux recommandations du module `machine` passera par [`Edition::modifier_lot`], qui applique plusieurs
//! changements d'un profil en une seule validation et une seule écriture.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::ser::{SerializeMap, SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};

use crate::binaires::{self, Enregistrement};
use crate::chemins::{self, GenreProtege, ListeProtegee};
use crate::config::{self, Config, Erreur, Json, Objet, chemin_texte};
use crate::empreintes::{self, Empreinte};
use crate::gardes;
use crate::journal::Horodatage;
use crate::profils::{self, Famille, LectureProfils, Paquet, Prereglage, Profil};
use crate::reglages::Prereglage as ReglagesPrereglage;
use crate::textes::{ChoixLangue, texte, texte_avec};
use crate::touches;

/// Dossier des instantanés des réglages, sous la racine : anciennes versions de `jlvi.json` et des profils, et
/// fichiers des profils supprimés ou renommés.
pub const DOSSIER_INSTANTANES: &str = "instantanes-reglages";

/// Instantanés gardés par fichier dans [`DOSSIER_INSTANTANES`] : les plus récents. Après chaque instantané, les plus
/// anciens du même fichier sont retirés, et seulement eux (voir [`elaguer_instantanes`]).
pub const INSTANTANES_GARDES_PAR_FICHIER: usize = 50;

/// Version du format d'un export.
pub const FORMAT_EXPORT: u64 = 1;

/// Valeur du champ `contenu` d'un export.
pub const CONTENU_EXPORT: &str = "jlvi-export";

/// Copie des sauvegardes d'un profil créé par JLVI.
pub const DONNEES_PAR_DEFAUT: &str = r"{racine}\donnees\{nom}";

/// Exe de la couche par défaut, relatif au paquet.
#[cfg(windows)]
pub const EXE_PAR_DEFAUT: &str = r"bin\larp.exe";
/// Sous Linux, avec des barres obliques.
#[cfg(not(windows))]
pub const EXE_PAR_DEFAUT: &str = "bin/larp.exe";

/// Longueur maximale d'une valeur de variable, en caractères.
pub const LONGUEUR_VALEUR: usize = 1000;

/// Début du nom d'un fichier de profil mis de côté par une suppression.
const MARQUE_SUPPRIME: &str = "supprime-";
/// Début du nom d'un fichier de profil mis de côté par un renommage.
const MARQUE_RENOMME: &str = "renomme-";
/// Début du nom de l'enregistrement d'un paquet (`paquets-enregistres\<NOM>.json`) mis de côté par la suppression
/// de son profil.
const MARQUE_ENREGISTREMENT_SUPPRIME: &str = "supprime-enregistrement-";
/// Début du nom de l'ancien enregistrement d'un paquet, mis de côté par le renommage de son profil.
const MARQUE_ENREGISTREMENT_RENOMME: &str = "renomme-enregistrement-";
/// Début du nom d'un enregistrement orphelin qui portait déjà le nouveau nom d'un profil renommé.
const MARQUE_ENREGISTREMENT_REMPLACE: &str = "remplace-enregistrement-";

/// Sous-dossiers de la racine où l'édition écrit, vérifiés avant toute écriture avec la racine elle-même
/// ([`ListeProtegee::verifier_racine`] : ni lien ni jonction, ni dans un dossier protégé, ni le contenant).
pub const SOUS_DOSSIERS_EDITION: [&str; 3] = [
    config::DOSSIER_PROFILS,
    DOSSIER_INSTANTANES,
    binaires::DOSSIER_ENREGISTREMENTS,
];

/// Champs du paquet dont le changement demande d'enregistrer de nouveau le paquet (`enregistrer-paquet`).
const CHAMPS_DU_PAQUET_ENREGISTRE: [&str; 4] = ["paquet.dossier", "paquet.exe", "paquet.sha256_debut", "paquet.sha256"];

const CHAMPS_EXPORT: [&str; 5] = ["format", "contenu", "version", "reglages", "profils"];
const OBLIGATOIRES_EXPORT: [&str; 4] = ["format", "contenu", "reglages", "profils"];

/// Arguments d'un profil créé par JLVI, et valeur par défaut du champ `arguments`.
const ARGUMENTS_PAR_DEFAUT: [&str; 5] = ["run", profils::TITRE_DU_JEU, "--execute", "--console", "series-s"];

/// Variables obligatoires (S6), et valeur par défaut du champ `variables`.
const VARIABLES_OBLIGATOIRES: [(&str, &str); 2] = [("LARP_CACHE_DIR", "{cache}"), ("LARP_DATA_DIR", "{donnees}")];

/// Variables d'un profil créé par JLVI, comme les lanceurs actuels (annexe B).
const VARIABLES_NOUVEAU_PROFIL: [(&str, &str); 4] = [
    ("LARP_CACHE_DIR", "{cache}"),
    ("LARP_DATA_DIR", "{donnees}"),
    ("LARP_DLSS_PATH", r"{paquet}\bin\dlss"),
    ("LARP_FSR_PATH", r"{paquet}\bin\fsr"),
];

/// Jetons permis au début d'un chemin de variable.
const DEBUTS_VARIABLE: &[&str] = &["paquet", "jeu", "donnees", "cache", "racine", "travail"];

// ---------------------------------------------------------------------------------------------------------------
// Schéma
// ---------------------------------------------------------------------------------------------------------------

/// Fichier d'un champ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cible {
    /// `jlvi.json`.
    Reglages,
    /// Un profil, `<racine>\profils\<nom>.json`.
    Profil,
}

/// Effet d'un changement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Redemarrage {
    /// Pris en compte tout de suite (affichage, indication).
    #[default]
    Aucun,
    /// Pris en compte à la prochaine partie : relancer le jeu s'il tourne.
    Partie,
    /// Pris en compte au prochain démarrage de JLVI (la racine).
    Lanceur,
}

impl Redemarrage {
    /// Texte de l'effet (`parametres.redemarrage.*`).
    pub fn texte(self) -> String {
        texte(match self {
            Redemarrage::Aucun => "parametres.redemarrage.aucun",
            Redemarrage::Partie => "parametres.redemarrage.partie",
            Redemarrage::Lanceur => "parametres.redemarrage.lanceur",
        })
    }
}

/// Type d'un champ ou d'une variable, avec ses bornes ou ses valeurs permises. Un champ simple se saisit tel quel ;
/// une liste se saisit en liste JSON (`["a", "b"]`) et les variables en objet JSON.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "genre", rename_all = "snake_case")]
pub enum Genre {
    /// Entier en chiffres, sans signe plus.
    Entier { minimum: i64, maximum: i64 },
    /// Nombre avec un point décimal (`0.5`, `-1.25`).
    Decimal { minimum: f64, maximum: f64 },
    /// `true` ou `false`.
    Booleen,
    /// `0` ou `1` (variable).
    Interrupteur,
    /// Texte non vide.
    Texte { longueur_max: usize },
    /// Nom court : lettres sans accent, chiffres, `-` et `_`, jamais un nom réservé de Windows.
    Nom { longueur_max: usize },
    /// Nom de profil : la règle unique [`config::est_nom_de_profil`].
    NomDeProfil,
    /// Une valeur de la liste, casse comprise.
    Choix { valeurs: &'static [&'static str] },
    /// Une valeur de la liste, ou un entier dans les bornes.
    ChoixOuEntier {
        valeurs: &'static [&'static str],
        minimum: i64,
        maximum: i64,
    },
    /// Une valeur de la liste, ou un nombre dans les bornes.
    ChoixOuDecimal {
        valeurs: &'static [&'static str],
        minimum: f64,
        maximum: f64,
    },
    /// `<largeur>x<hauteur>`, ou une valeur de la liste.
    Resolution { valeurs: &'static [&'static str] },
    /// Empreinte SHA-256 en hexadécimal minuscule.
    Empreinte { longueur: usize },
    /// Chemin absolu sur un disque.
    Chemin,
    /// Chemin absolu, ou qui commence par l'un des jetons `debuts` (`{racine}`…).
    CheminModele { debuts: &'static [&'static str] },
    /// Chemin d'une variable : absolu ou qui commence par un jeton du profil ; `ecriture` : la couche y écrit.
    CheminVariable { ecriture: bool },
    /// Valeur unique, posée par JLVI.
    Imposee { valeur: &'static str },
    /// Chemin relatif au paquet, finissant par `.exe`.
    Exe,
    /// Liste de chemins absolus.
    ListeDeChemins,
    /// Liste de textes non vides.
    ListeDeTextes,
    /// Liste de variables `LARP_…` ou d'options `--…`.
    ListeOptions,
    /// Liste de noms de fichiers `.dll`.
    ListeDll,
    /// Arguments de l'exe.
    Arguments,
    /// Objet JSON des variables, dans l'ordre.
    Variables,
    /// Objet JSON des réglages de la couche de `jlvi.json`, dans l'ordre : une variable `LARP_…` ou une option `--…`,
    /// et sa valeur.
    Reglages,
}

impl Genre {
    /// Ce que ce type attend, en français (`parametres.genre.*`).
    pub fn texte(&self) -> String {
        self.description().texte()
    }

    fn description(&self) -> Erreur {
        let liste = |valeurs: &[&str]| valeurs.join(", ");
        let jetons = |debuts: &[&str]| debuts.iter().map(|d| format!("{{{d}}}")).collect::<Vec<_>>().join(", ");
        match *self {
            Genre::Entier { minimum, maximum } => Erreur::nouvelle("parametres.genre.entier")
                .avec("minimum", minimum.to_string())
                .avec("maximum", maximum.to_string()),
            Genre::Decimal { minimum, maximum } => Erreur::nouvelle("parametres.genre.decimal")
                .avec("minimum", minimum.to_string())
                .avec("maximum", maximum.to_string()),
            Genre::Booleen => Erreur::nouvelle("parametres.genre.booleen"),
            Genre::Interrupteur => Erreur::nouvelle("parametres.genre.interrupteur"),
            Genre::Texte { longueur_max } => {
                Erreur::nouvelle("parametres.genre.texte").avec("maximum", longueur_max.to_string())
            }
            Genre::Nom { longueur_max } => {
                Erreur::nouvelle("parametres.genre.nom").avec("maximum", longueur_max.to_string())
            }
            Genre::NomDeProfil => Erreur::nouvelle("parametres.genre.nom_de_profil")
                .avec("maximum", config::LONGUEUR_NOM_DE_PROFIL.to_string()),
            Genre::Choix { valeurs } => Erreur::nouvelle("parametres.genre.choix").avec("liste", liste(valeurs)),
            Genre::ChoixOuEntier {
                valeurs,
                minimum,
                maximum,
            } => Erreur::nouvelle("parametres.genre.choix_ou_entier")
                .avec("liste", liste(valeurs))
                .avec("minimum", minimum.to_string())
                .avec("maximum", maximum.to_string()),
            Genre::ChoixOuDecimal {
                valeurs,
                minimum,
                maximum,
            } => Erreur::nouvelle("parametres.genre.choix_ou_decimal")
                .avec("liste", liste(valeurs))
                .avec("minimum", minimum.to_string())
                .avec("maximum", maximum.to_string()),
            Genre::Resolution { valeurs } => {
                Erreur::nouvelle("parametres.genre.resolution").avec("liste", liste(valeurs))
            }
            Genre::Empreinte { longueur } => {
                Erreur::nouvelle("parametres.genre.empreinte").avec("nombre", longueur.to_string())
            }
            Genre::Chemin => Erreur::nouvelle("parametres.genre.chemin"),
            Genre::CheminModele { debuts } => {
                Erreur::nouvelle("parametres.genre.chemin_modele").avec("liste", jetons(debuts))
            }
            Genre::CheminVariable { ecriture: false } => {
                Erreur::nouvelle("parametres.genre.chemin_variable").avec("liste", jetons(DEBUTS_VARIABLE))
            }
            Genre::CheminVariable { ecriture: true } => Erreur::nouvelle("parametres.genre.chemin_ecriture").avec(
                "liste",
                jetons(
                    &DEBUTS_VARIABLE
                        .iter()
                        .copied()
                        .filter(|d| *d != "jeu")
                        .collect::<Vec<_>>(),
                ),
            ),
            Genre::Imposee { valeur } => Erreur::nouvelle("parametres.genre.imposee").avec("valeur", valeur),
            Genre::Exe => Erreur::nouvelle("parametres.genre.exe"),
            Genre::ListeDeChemins => Erreur::nouvelle("parametres.genre.liste_chemins"),
            Genre::ListeDeTextes => Erreur::nouvelle("parametres.genre.liste_textes"),
            Genre::ListeOptions => Erreur::nouvelle("parametres.genre.liste_options"),
            Genre::ListeDll => Erreur::nouvelle("parametres.genre.liste_dll"),
            Genre::Arguments => Erreur::nouvelle("parametres.genre.arguments"),
            Genre::Variables => Erreur::nouvelle("parametres.genre.variables"),
            Genre::Reglages => Erreur::nouvelle("parametres.genre.reglages"),
        }
    }

    /// Vrai pour un type qui se saisit en liste JSON.
    fn est_liste(&self) -> bool {
        matches!(
            self,
            Genre::ListeDeChemins | Genre::ListeDeTextes | Genre::ListeOptions | Genre::ListeDll | Genre::Arguments
        )
    }
}

/// Valeur par défaut d'un champ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "genre", content = "valeur", rename_all = "snake_case")]
pub enum Defaut {
    /// Champ obligatoire sans valeur par défaut : à donner.
    Aucun,
    /// Champ facultatif : non posé, JLVI ou la couche prend sa propre valeur (voir la description).
    Absent,
    /// Calculée par JLVI : dossier de `jlvi.json`, nom court, empreinte de l'exe, cache par empreinte.
    Calcule,
    Entier(u64),
    Booleen(bool),
    Texte(&'static str),
    Liste(&'static [&'static str]),
    Variables(&'static [(&'static str, &'static str)]),
}

impl Defaut {
    /// La valeur, si elle est connue d'avance.
    pub fn valeur(self) -> Valeur {
        match self {
            Defaut::Aucun | Defaut::Absent | Defaut::Calcule => Valeur::Absente,
            Defaut::Entier(n) => Valeur::Entier(n),
            Defaut::Booleen(b) => Valeur::Booleen(b),
            Defaut::Texte(t) => Valeur::Texte(t.to_owned()),
            Defaut::Liste(liste) => Valeur::Liste(liste.iter().map(|t| (*t).to_owned()).collect()),
            Defaut::Variables(liste) => {
                Valeur::Variables(liste.iter().map(|(n, v)| ((*n).to_owned(), (*v).to_owned())).collect())
            }
        }
    }

    /// Texte de la valeur par défaut.
    pub fn texte(self) -> String {
        match self {
            Defaut::Aucun => texte("parametres.defaut.aucun"),
            Defaut::Absent => texte("parametres.defaut.absent"),
            Defaut::Calcule => texte("parametres.defaut.calcule"),
            autre => autre.valeur().texte(),
        }
    }
}

/// Un champ de `jlvi.json` ou d'un profil.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Champ {
    /// Nom du champ ; `paquet.<champ>` pour un champ de l'objet `paquet` d'un profil.
    pub cle: &'static str,
    pub genre: Genre,
    pub obligatoire: bool,
    pub defaut: Defaut,
    pub redemarrage: Redemarrage,
    /// Ne change qu'en mode avancé.
    pub avance: bool,
    /// Faux pour `format`, qui ne change jamais.
    pub modifiable: bool,
    /// Chemin où JLVI ou la couche écrit : jamais le dossier du jeu ni de vraies sauvegardes.
    pub ecriture: bool,
}

const fn champ(cle: &'static str, genre: Genre, obligatoire: bool, defaut: Defaut, redemarrage: Redemarrage) -> Champ {
    Champ {
        cle,
        genre,
        obligatoire,
        defaut,
        redemarrage,
        avance: false,
        modifiable: true,
        ecriture: false,
    }
}

impl Champ {
    const fn en_avance(mut self) -> Self {
        self.avance = true;
        self
    }

    const fn fixe(mut self) -> Self {
        self.modifiable = false;
        self
    }

    const fn d_ecriture(mut self) -> Self {
        self.ecriture = true;
        self
    }

    /// Un changement de ce champ déplace un chemin d'écriture ou la liste des dossiers protégés.
    fn touche_aux_chemins(&self) -> bool {
        self.ecriture
            || matches!(
                self.cle,
                "jeu" | "source_des_sauvegardes" | "dossiers_proteges" | "paquet.dossier" | "variables"
            )
    }
}

/// Une variable que JLVI connaît.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Variable {
    pub nom: &'static str,
    pub genre: Genre,
    /// Valeur de la couche quand la variable n'est pas posée, si elle est connue ; pour une variable tenue par
    /// JLVI, la valeur qu'il pose.
    pub defaut: Option<&'static str>,
    /// Ne change qu'en mode avancé.
    pub avance: bool,
    /// Charge du code tiers : seulement dans un profil qui a `code_tiers` (S5).
    pub code_tiers: bool,
    /// Tenue par JLVI (`LARP_DATA_DIR`, `LARP_CACHE_DIR`, `LARP_NO_MODS`, `LARP_F10_SYNC_PATH`).
    pub tenue: bool,
    /// Valeur proposée quand la page ajoute la variable (un dossier sous la racine de JLVI pour un chemin d'écriture).
    pub suggestion: Option<&'static str>,
    /// Clé de `fr.json` de l'avertissement montré quand la variable est allumée ([`allumee`]) : un risque connu pour
    /// la partie (`LARP_WEATHER_FIX` : perte de la carte graphique). Une telle variable n'est jamais posée par une
    /// recommandation ni par un préréglage ([`a_risque`], [`allume_un_risque`]).
    pub risque: Option<&'static str>,
}

const fn var(nom: &'static str, genre: Genre) -> Variable {
    Variable {
        nom,
        genre,
        defaut: None,
        avance: false,
        code_tiers: false,
        tenue: false,
        suggestion: None,
        risque: None,
    }
}

impl Variable {
    const fn couche(mut self, defaut: &'static str) -> Self {
        self.defaut = Some(defaut);
        self
    }

    const fn suggere(mut self, valeur: &'static str) -> Self {
        self.suggestion = Some(valeur);
        self
    }

    const fn en_avance(mut self) -> Self {
        self.avance = true;
        self
    }

    const fn tiers(mut self) -> Self {
        self.code_tiers = true;
        self.avance = true;
        self
    }

    const fn par_jlvi(mut self, valeur: &'static str) -> Self {
        self.tenue = true;
        self.defaut = Some(valeur);
        self
    }

    const fn a_risque(mut self, avertissement: &'static str) -> Self {
        self.risque = Some(avertissement);
        self
    }

    /// La couche écrit dans le chemin de cette variable.
    pub fn ecrit(&self) -> bool {
        matches!(self.genre, Genre::CheminVariable { ecriture: true })
    }
}

const CHOIX_FAMILLE: &[&str] = &["larp", "vodka", "jlvi", "minixs"];
const CHOIX_PREREGLAGE: &[&str] = &["leger", "net", "qualite", "sans-generation", "personnalise"];
/// Valeurs du champ `langue`, dans l'ordre de [`ChoixLangue::TOUS`] (test `choix_de_langue_du_schema`).
const CHOIX_LANGUE: &[&str] = &["en", "fr", "auto"];
const DEBUTS_DONNEES: &[&str] = &["racine"];
const DEBUTS_CACHE: &[&str] = &["racine", "paquet"];
const DEBUTS_TRAVAIL: &[&str] = &["travail", "racine", "paquet"];

/// Champs de `jlvi.json`, dans l'ordre du format (`config.rs`).
pub const CHAMPS_REGLAGES: &[Champ] = &[
    champ(
        "format",
        Genre::Entier { minimum: 1, maximum: 1 },
        true,
        Defaut::Entier(config::FORMAT_CONFIG),
        Redemarrage::Aucun,
    )
    .fixe(),
    champ("racine", Genre::Chemin, true, Defaut::Calcule, Redemarrage::Lanceur).d_ecriture(),
    champ(
        "profil_par_defaut",
        Genre::NomDeProfil,
        false,
        Defaut::Absent,
        Redemarrage::Aucun,
    ),
    champ(
        "dossiers_proteges",
        Genre::ListeDeChemins,
        false,
        Defaut::Liste(&[]),
        Redemarrage::Aucun,
    ),
    champ("drapeau_banc", Genre::Chemin, false, Defaut::Absent, Redemarrage::Aucun).en_avance(),
    champ(
        "place_libre_minimum_go",
        Genre::Entier {
            minimum: 0,
            maximum: 2000,
        },
        false,
        Defaut::Entier(config::PLACE_LIBRE_MINIMUM_GO),
        Redemarrage::Aucun,
    ),
    // Langue des textes (jalon 213) : `en` par défaut ; `auto` suit la langue de l'interface de Windows. La fenêtre
    // change de langue tout de suite (elle se recharge) ; la ligne de commande, à sa prochaine commande.
    champ(
        "langue",
        Genre::Choix { valeurs: CHOIX_LANGUE },
        false,
        Defaut::Texte("en"),
        Redemarrage::Aucun,
    ),
    // Champs posés par `configurer` (page Machine) : dossier du jeu, préréglage et réglages conseillés pour ce PC.
    champ(
        "dossier_du_jeu",
        Genre::Chemin,
        false,
        Defaut::Absent,
        Redemarrage::Aucun,
    ),
    champ(
        "prereglage",
        Genre::Choix {
            valeurs: CHOIX_PREREGLAGE,
        },
        false,
        Defaut::Absent,
        Redemarrage::Aucun,
    ),
    champ("reglages", Genre::Reglages, false, Defaut::Absent, Redemarrage::Partie).en_avance(),
    // Mode diagnostic (lanceur 0.4.0) : éteint par défaut ; vaut à la partie suivante.
    champ(
        "mode_diagnostic",
        Genre::Booleen,
        false,
        Defaut::Booleen(false),
        Redemarrage::Partie,
    ),
];

/// Champs d'un profil, dans l'ordre de `exemples\profils\FORMAT.md` ; ceux de `paquet` sont nommés `paquet.<champ>`.
pub const CHAMPS_PROFIL: &[Champ] = &[
    champ(
        "format",
        Genre::Entier { minimum: 1, maximum: 1 },
        true,
        Defaut::Entier(profils::FORMAT_PROFIL),
        Redemarrage::Aucun,
    )
    .fixe(),
    champ("nom", Genre::NomDeProfil, true, Defaut::Aucun, Redemarrage::Partie),
    champ(
        "libelle",
        Genre::Texte { longueur_max: 200 },
        true,
        Defaut::Calcule,
        Redemarrage::Aucun,
    ),
    champ(
        "origine",
        Genre::Texte { longueur_max: 500 },
        false,
        Defaut::Absent,
        Redemarrage::Aucun,
    ),
    champ(
        "paquet.dossier",
        Genre::Chemin,
        true,
        Defaut::Aucun,
        Redemarrage::Partie,
    ),
    champ(
        "paquet.exe",
        Genre::Exe,
        true,
        Defaut::Texte(EXE_PAR_DEFAUT),
        Redemarrage::Partie,
    ),
    champ(
        "paquet.famille",
        Genre::Choix { valeurs: CHOIX_FAMILLE },
        true,
        Defaut::Texte("larp"),
        Redemarrage::Partie,
    )
    .en_avance(),
    champ(
        "paquet.sha256_debut",
        Genre::Empreinte { longueur: 16 },
        true,
        Defaut::Calcule,
        Redemarrage::Partie,
    )
    .en_avance(),
    champ(
        "paquet.sha256",
        Genre::Empreinte { longueur: 64 },
        false,
        Defaut::Absent,
        Redemarrage::Partie,
    )
    .en_avance(),
    champ(
        "paquet.options_connues",
        Genre::ListeOptions,
        false,
        Defaut::Absent,
        Redemarrage::Partie,
    )
    .en_avance(),
    champ(
        "paquet.dll_attendues",
        Genre::ListeDll,
        false,
        Defaut::Absent,
        Redemarrage::Partie,
    )
    .en_avance(),
    champ("jeu", Genre::Chemin, false, Defaut::Absent, Redemarrage::Partie),
    champ(
        "donnees",
        Genre::CheminModele { debuts: DEBUTS_DONNEES },
        true,
        Defaut::Texte(DONNEES_PAR_DEFAUT),
        Redemarrage::Partie,
    )
    .d_ecriture(),
    champ(
        "source_des_sauvegardes",
        Genre::Chemin,
        true,
        Defaut::Aucun,
        Redemarrage::Aucun,
    ),
    champ(
        "dossiers_proteges",
        Genre::ListeDeChemins,
        false,
        Defaut::Liste(&[]),
        Redemarrage::Partie,
    ),
    champ(
        "cache",
        Genre::CheminModele { debuts: DEBUTS_CACHE },
        true,
        Defaut::Calcule,
        Redemarrage::Partie,
    )
    .d_ecriture(),
    champ(
        "dossier_de_travail",
        Genre::CheminModele { debuts: DEBUTS_TRAVAIL },
        false,
        Defaut::Texte(profils::TRAVAIL_PAR_DEFAUT),
        Redemarrage::Partie,
    )
    .d_ecriture()
    .en_avance(),
    champ(
        "prereglage",
        Genre::Choix {
            valeurs: CHOIX_PREREGLAGE,
        },
        false,
        Defaut::Texte("personnalise"),
        Redemarrage::Aucun,
    ),
    champ(
        "pipelines_minimum",
        Genre::Entier {
            minimum: 0,
            maximum: 10_000_000,
        },
        false,
        Defaut::Entier(profils::PIPELINES_MINIMUM_PAR_DEFAUT),
        Redemarrage::Partie,
    ),
    champ(
        "prefixe_journal",
        Genre::Nom { longueur_max: 64 },
        false,
        Defaut::Absent,
        Redemarrage::Partie,
    )
    .en_avance(),
    champ(
        "variables",
        Genre::Variables,
        true,
        Defaut::Variables(&VARIABLES_OBLIGATOIRES),
        Redemarrage::Partie,
    )
    .en_avance(),
    champ(
        "arguments",
        Genre::Arguments,
        true,
        Defaut::Liste(&ARGUMENTS_PAR_DEFAUT),
        Redemarrage::Partie,
    )
    .en_avance(),
    champ(
        "code_tiers",
        Genre::Booleen,
        false,
        Defaut::Booleen(false),
        Redemarrage::Partie,
    )
    .en_avance(),
    champ("notes", Genre::ListeDeTextes, false, Defaut::Absent, Redemarrage::Aucun),
];

const INTERRUPTEUR: Genre = Genre::Interrupteur;
const LECTURE: Genre = Genre::CheminVariable { ecriture: false };
const ECRITURE: Genre = Genre::CheminVariable { ecriture: true };
const MARCHE_ARRET: Genre = Genre::Choix {
    valeurs: &["0", "off", "1", "on"],
};

/// Distance d'affichage de la couche JLVI (`DRAW_SCALE` de `larp-game\src\settings.rs`).
const CHOIX_DISTANCE: &[&str] = &[
    "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%", "125%", "150%",
];
/// Densités de la foule et de la circulation (`DENSITY_SCALE` de `larp-game\src\settings.rs`).
const CHOIX_DENSITE: &[&str] = &[
    "0%", "10%", "25%", "40%", "50%", "65%", "75%", "85%", "100%", "125%", "150%",
];
/// Champ de vision de la couche JLVI, en degrés horizontaux à 16:9 (`FOV` de `larp-game\src\settings.rs`, repris de
/// MiniXS v2.1.2) ; sans la variable, la vue du jeu.
pub const CHOIX_FOV: &[&str] = &["80", "85", "90", "95", "100", "105", "110", "115", "120"];
/// Les quatre vues du champ de vision, dans l'ordre du menu F10 : sans aucune d'elles, JLVI passe `LARP_FOV=0`.
pub const VARIABLES_FOV: [&str; 4] = [
    "LARP_FOV_THIRD_ON_FOOT",
    "LARP_FOV_THIRD_VEHICLE",
    "LARP_FOV_FIRST_ON_FOOT",
    "LARP_FOV_FIRST_VEHICLE",
];
/// Lecture des lettres de `bindings.ini` par la couche (`LARP_KEYBOARD_LAYOUT`, `KeyboardLayout`).
pub const CHOIX_DISPOSITION: &[&str] = &["auto", "physical", "azerty", "qwertz"];
/// Échelles de rendu nommées et le nombre que la couche lit : la couche JLVI, comme vodka, ne lit qu'un nombre de 0.33
/// à 1 dans `LARP_UPSCALER_SCALE` et ignore un nom. Un nom saisi (page Paramètres, recommandation de la machine) est
/// écrit, et donné à la couche, en nombre ([`valeur_pour_la_couche`]).
pub const ECHELLES_NOMMEES: [(&str, &str); 7] = [
    ("native", "1.0"),
    ("dlaa", "1.0"),
    ("ultra quality", "0.77"),
    ("quality", "0.667"),
    ("balanced", "0.58"),
    ("performance", "0.5"),
    ("ultra performance", "0.33"),
];

/// La valeur telle que la couche la lit : une échelle nommée de `LARP_UPSCALER_SCALE` devient son nombre
/// ([`ECHELLES_NOMMEES`], casse et espaces autour ignorés) ; toute autre valeur reste telle quelle.
pub fn valeur_pour_la_couche(nom: &str, valeur: &str) -> String {
    if nom == "LARP_UPSCALER_SCALE"
        && let Some((_, nombre)) = ECHELLES_NOMMEES
            .iter()
            .find(|(nomme, _)| nomme.eq_ignore_ascii_case(valeur.trim()))
    {
        return (*nombre).to_owned();
    }
    valeur.to_owned()
}

/// Ancien nom d'une variable et son nom retenu : JLVI pose aussi l'ancien au lancement, pour une couche qui ne lit que
/// lui. Curseur caché à la manette : `LARP_HIDE_PAD_CURSOR` (vodka 0.6.3), `LARP_GAMEPAD_HIDE_CURSOR` (MiniXS v2.1.2,
/// branche `fonctions-minixs` de la couche).
pub const ALIAS_DE_VARIABLES: [(&str, &str); 1] = [("LARP_GAMEPAD_HIDE_CURSOR", "LARP_HIDE_PAD_CURSOR")];
/// Fichier où la couche écrit les changements du menu F10 pour JLVI (`LARP_F10_SYNC_PATH`, module `synchro_f10`).
pub const CHEMIN_SYNCHRO_F10: &str = r"{racine}\f10-sync\{nom}.json";

const fn entier(minimum: i64, maximum: i64) -> Genre {
    Genre::Entier { minimum, maximum }
}

const fn decimal(minimum: f64, maximum: f64) -> Genre {
    Genre::Decimal { minimum, maximum }
}

const fn choix(valeurs: &'static [&'static str]) -> Genre {
    Genre::Choix { valeurs }
}

/// Variables que JLVI connaît : celles des profils d'exemple et des paquets connus (larp, vodka, pack Frame Pacing
/// Lab), avec leur type d'après la documentation de larp (`docs\environment-variables.md`). Toute autre variable
/// ne se pose qu'en mode avancé.
pub const VARIABLES: &[Variable] = &[
    // Tenues par JLVI (S5, S6).
    var("LARP_DATA_DIR", Genre::Imposee { valeur: "{donnees}" }).par_jlvi("{donnees}"),
    var("LARP_CACHE_DIR", Genre::Imposee { valeur: "{cache}" }).par_jlvi("{cache}"),
    var("LARP_NO_MODS", INTERRUPTEUR).par_jlvi("1"),
    var("LARP_MNK_BINDINGS", ECRITURE).en_avance(),
    // Image et affichage.
    // (13/12) la couche n'accepte que 20, 30, 40 ou 60 (`frame_rate` = `frameRateLimit` du jeu) : un autre entier
    // etait refuse par la couche sans rien dire, et la limite enregistree par le jeu (souvent 30) s'appliquait.
    var("LARP_FRAME_RATE", choix(&["20", "30", "40", "60"])),
    var(
        "LARP_RESOLUTION",
        Genre::Resolution {
            valeurs: &["4k", "2160p", "1440p", "1080p", "936p", "720p"],
        },
    ),
    var(
        "LARP_DISPLAY_MODE",
        choix(&[
            "windowed",
            "borderless",
            "fullscreen",
            "exclusive",
            "borderless-fullscreen",
        ]),
    )
    // La couche JLVI démarre sans bordure (`startup_borderless` de `host.rs`).
    .couche("borderless"),
    var("LARP_ULTRAWIDE", INTERRUPTEUR),
    var("LARP_NO_TEARING", INTERRUPTEUR).couche("0"),
    // VSync explicite (vodka 0.7.0, `host.rs`, `vsync_requested` : 1, on ou true).
    var("LARP_VSYNC", MARCHE_ARRET).couche("0"),
    var("LARP_HDR", INTERRUPTEUR).couche("0"),
    var("LARP_HDR_MAX_NITS", entier(200, 10_000)),
    var("LARP_HDR_PAPER_WHITE", entier(80, 500)).couche("150"),
    var("LARP_EXPOSURE", decimal(-2.0, 2.0)).couche("0.0"),
    var("LARP_HUD_SCALE", choix(&["50%", "75%", "100%", "125%", "150%"])).couche("100%"),
    var("LARP_HUD_PLACEMENT", choix(&["centered", "screen edges"])).couche("centered"),
    var(
        "LARP_PERF_OVERLAY",
        choix(&["0", "off", "mini", "small", "1", "medium"]),
    )
    .couche("off"),
    // Taille du panneau de mesures F9 (vodka 0.7.0, `larp-game\src\settings.rs`, `PANEL_SCALES`).
    var("LARP_PANEL_SCALE", choix(&["75%", "100%", "125%", "150%", "200%"])).couche("100%"),
    var("LARP_MATCH_MONITOR", INTERRUPTEUR).en_avance(),
    // Mise à l'échelle et génération d'images.
    var("LARP_UPSCALER", choix(&["off", "dlss", "fsr", "xess", "dittosr"])),
    var(
        "LARP_UPSCALER_SCALE",
        Genre::ChoixOuDecimal {
            valeurs: &[
                "native",
                "dlaa",
                "ultra quality",
                "quality",
                "balanced",
                "performance",
                "ultra performance",
            ],
            minimum: 0.33,
            maximum: 1.0,
        },
    )
    .couche("0.5"),
    var(
        "LARP_SHARPENING",
        Genre::ChoixOuDecimal {
            valeurs: &["off"],
            minimum: 0.0,
            maximum: 1.0,
        },
    )
    .couche("off"),
    var(
        "LARP_DLSS_PRESET",
        choix(&[
            "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O",
        ]),
    )
    .couche("M"),
    var("LARP_FRAME_GENERATION", choix(&["off", "2x", "3x", "4x", "5x", "6x"])).couche("off"),
    var("LARP_FRAME_GENERATOR", choix(&["dlss", "fsr", "xess", "mvfg", "ditto"])),
    // Multiplicateur de la génération d'images XeSS (`LARP_XESS_FG=2..4`, `xefg.rs`), posé par vodka 0.7.0 quand le
    // générateur est XeSS.
    var("LARP_XESS_FG", choix(&["2", "3", "4"])),
    var("LARP_FG_BACKEND", choix(&["ngx", "streamline"]))
        .couche("ngx")
        .en_avance(),
    var("LARP_REFLEX", choix(&["off", "on", "boost"])).couche("on"),
    var("LARP_TEXTURE_DETAIL", choix(&["full", "1 level down", "2 levels down"])).couche("full"),
    // Réglages du menu F10 de la couche JLVI que l'on peut aussi poser au lancement (`larp-game\src\settings.rs`,
    // champ `env`, lus par `larp-hle\src\settings.rs`, fonction `env`) : filtre de netteté, Ray Reconstruction,
    // effets d'écran, distance d'affichage et densités (ces trois derniers soulagent le processeur).
    var("LARP_SHARPENER", choix(&["rcas", "cas"])).couche("rcas"),
    var("LARP_RR", MARCHE_ARRET),
    // Ray tracing de la couche (`larp-gpu\src\rt.rs`, `off`) : `off` trace contre une TLAS vide ; sans la variable,
    // le matériel. Protocole PortWatch Lab : RT On comme la Series X, ou Off en mode séparé (module `protocole_lab`).
    var("LARP_RT", choix(&["hardware", "off"])).couche("hardware"),
    // Ligne du compte de la mémoire toutes les 10 s au niveau info (`larp-gpu\src\hostmem.rs`, `mem_log_enabled`),
    // avec la mémoire vidéo du processus comptée par le système : le rapport du Lab y lit le pic (module
    // `rapport_lab`). Hors de l'identité du manifeste chaud (`RUNTIME_ONLY` de `manifest.rs`).
    var("LARP_MEM_LOG", INTERRUPTEUR).couche("0"),
    var("LARP_DEPTH_OF_FIELD", MARCHE_ARRET).couche("on"),
    var("LARP_VIGNETTE", MARCHE_ARRET).couche("on"),
    var("LARP_AIM_VIGNETTE", MARCHE_ARRET).couche("on"),
    var("LARP_DARK_EDGES", MARCHE_ARRET).couche("on"),
    var("LARP_HEAT_HAZE", MARCHE_ARRET).couche("on"),
    var(
        "LARP_DRAW_SCALE",
        Genre::ChoixOuDecimal {
            valeurs: CHOIX_DISTANCE,
            minimum: 0.2,
            maximum: 1.5,
        },
    )
    .couche("100%"),
    var(
        "LARP_CROWD_DENSITY",
        Genre::ChoixOuDecimal {
            valeurs: CHOIX_DENSITE,
            minimum: 0.0,
            maximum: 1.5,
        },
    )
    .couche("100%"),
    var(
        "LARP_TRAFFIC_DENSITY",
        Genre::ChoixOuDecimal {
            valeurs: CHOIX_DENSITE,
            minimum: 0.0,
            maximum: 1.5,
        },
    )
    .couche("100%"),
    // Champ de vision (`larp-hle\src\fov.rs`, repris de MiniXS v2.1.2, larpcity #3929) : sans aucune des quatre vues,
    // JLVI passe `LARP_FOV=0` à une couche qui la connaît, et le jeu n'est pas modifié.
    var(VARIABLES_FOV[0], choix(CHOIX_FOV)),
    var(VARIABLES_FOV[1], choix(CHOIX_FOV)),
    var(VARIABLES_FOV[2], choix(CHOIX_FOV)),
    var(VARIABLES_FOV[3], choix(CHOIX_FOV)),
    var("LARP_FOV", MARCHE_ARRET).en_avance(),
    // Captures F12 en PNG (`larp-gpu\src\screenshot.rs`) : sans la variable, F12 n'est pas pris.
    var("LARP_SCREENSHOT_DIR", ECRITURE).suggere(r"{racine}\captures\{nom}"),
    var("LARP_DLSS_PATH", LECTURE),
    var("LARP_FSR_PATH", LECTURE),
    var("LARP_STREAMLINE_DIR", LECTURE).en_avance(),
    var("LARP_XESS_PATH", LECTURE).en_avance(),
    var("LARP_CARD_TARGET_MB", entier(512, 65_536)).en_avance(),
    // Commandes.
    var("LARP_CONTROLS", choix(&["auto", "mnk", "pad"])).couche("auto"),
    var("LARP_PROMPTS", choix(&["auto", "playstation", "keys", "xbox"])).couche("auto"),
    var("LARP_MOUSE_SENS", decimal(0.05, 10.0)).couche("1.0"),
    var("LARP_MOUSE_INVERT_Y", INTERRUPTEUR).couche("0"),
    var("LARP_VEHICLE_AUTO_CENTER", choix(&["1", "on", "auto", "0", "off"])).couche("1"),
    var("LARP_DS_TRIGGERS", choix(&["0", "off", "1", "on", "2", "3"])),
    var("LARP_FIRST_PERSON", INTERRUPTEUR).couche("0"),
    // Jeu repris de MiniXS v2.1.2 (`gameinput\layout.rs`, `mnk.rs`, `padcursor.rs`) : lecture des lettres de
    // `bindings.ini` (la variable l'emporte sur `KeyboardLayout`), zoom de lunette à la molette, curseur caché à la
    // manette (nom de vodka 0.6.3 ; l'ancien nom de MiniXS est posé avec lui au lancement).
    var("LARP_KEYBOARD_LAYOUT", choix(CHOIX_DISPOSITION)).couche("auto"),
    var("LARP_SCROLL_SCOPE_ZOOM", MARCHE_ARRET).couche("0"),
    var("LARP_HIDE_PAD_CURSOR", MARCHE_ARRET).couche("0"),
    var("LARP_GAMEPAD_HIDE_CURSOR", MARCHE_ARRET).couche("0").en_avance(),
    // Souris et manettes PlayStation de la couche JLVI (`mouselook.rs`, `gameinput\playstation.rs`, `haptics.rs`,
    // `touchpad.rs`, `sdl.rs`).
    var("LARP_MOUSE_RAW_THREAD", MARCHE_ARRET).couche("1"),
    // `native` (vodka 0.7.0, choix « Native » de PlayStation input) : lecture directe, sans SDL.
    var("LARP_DUALSENSE", choix(&["auto", "native", "1", "0"])).couche("auto"),
    var("LARP_DS_HAPTICS", choix(&["auto", "1", "on", "0", "off"])).couche("auto"),
    var("LARP_DS_TOUCHPAD", choix(&["full", "map", "split", "0", "off"])).couche("full"),
    var("LARP_DS_TRIGGER_STRENGTH", choix(&["strong", "medium", "weak", "off"])).couche("strong"),
    var(
        "LARP_DS_LIGHTBAR",
        choix(&["blue", "red", "amber", "magenta", "white", "off"]),
    )
    .couche("blue"),
    var("LARP_HAPTICS_GAIN_DB", decimal(-24.0, 24.0)).en_avance(),
    var("LARP_DS_SDL", INTERRUPTEUR).couche("0").en_avance(),
    // Jeu.
    var("LARP_SKIP_INTRO", INTERRUPTEUR).couche("0"),
    var("LARP_SKIP_BINK", choix(&["0", "1", "all"])).couche("0"),
    var(
        "LARP_LANGUAGE",
        choix(&[
            "auto", "en", "de", "fr", "es", "it", "pl", "pt-BR", "ru", "tr", "zh-CN", "zh-TW",
        ]),
    )
    .couche("auto"),
    var("LARP_TRAINER", INTERRUPTEUR).couche("0"),
    var("LARP_AUDIO_LOCK", INTERRUPTEUR).couche("0"),
    var("LARP_PRIORITY_BOOST", choix(&["keep", "1", "report", "0", "off"])).couche("off"),
    // Langue du jeu lui-même (`kernel.rs`) : une étiquette de langue comme fr-FR ; auto garde celle de Windows.
    var("LARP_GAME_LANGUAGE", Genre::Nom { longueur_max: 32 }).couche("auto"),
    // Pipelines et mémoire.
    var("LARP_PIPELINE_WAIT_MS", entier(0, 1000)).couche("0").en_avance(),
    var("LARP_PIPELINE_RAM_FIX", INTERRUPTEUR).en_avance(),
    var("LARP_PIPELINE_RESIDENT_MAX", entier(1, 1_000_000)).en_avance(),
    var("LARP_ISOLATED_COMPUTE_COMPILE", INTERRUPTEUR).en_avance(),
    var("LARP_COPY_SLAB", INTERRUPTEUR).en_avance(),
    var("LARP_OPT_ASYNC_WORLD_PSOS", INTERRUPTEUR).en_avance(),
    var("LARP_KEEP_DRAWN_PIPELINES", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_WARM_MANIFEST", choix(&["0", "off", "1", "on", "verify"]))
        .couche("on")
        .en_avance(),
    var(
        "LARP_PRELOAD_THREADS",
        Genre::ChoixOuEntier {
            valeurs: &["low", "medium", "high", "max"],
            minimum: 1,
            maximum: 32,
        },
    )
    .en_avance(),
    var("LARP_DSTORAGE_WORKERS", entier(1, 64)).en_avance(),
    var("LARP_KEPT_MIPS_MB", entier(64, 4096)).en_avance(),
    var("LARP_SESSION_WATCH", MARCHE_ARRET).couche("on").en_avance(),
    var("LARP_TITLE_MEMORY", choix(&["process", "title"]))
        .couche("process")
        .en_avance(),
    // Interrupteurs de vodka 0.6.1 à 0.6.3 (`perf_flags.rs`, `mips.rs`, `texheap.rs`, `ownedslab.rs`) : chacun actif
    // sans la variable, coupé par 0 ou off, pour une comparaison sans recompiler ; et le cache de décompression des
    // lectures DirectStorage (`dstorage\inflate_cache.rs`), en Mo, selon la mémoire sans la variable.
    var("LARP_UPLOAD_ARENA_SHARED", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_UPLOAD_ARENA_AHEAD", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_HEAP_GROW_ONE", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_UPLOAD_HEAP_RETAIN", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_ASYNC_RESIDENT", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_MIPS_READ_POOL", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_TEXTURE_ALLOC_INFO_CACHE", MARCHE_ARRET)
        .couche("1")
        .en_avance(),
    var("LARP_TEXHEAP_FAST_SEARCH", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_SHADOW_SLABS", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_INFLATE_CACHE_MB", entier(0, 2048)).en_avance(),
    // Soumissions envoyées dès leur préparation (`host\sendprep.rs`) et blocs gardés laissés ouverts (`watch.rs`) ;
    // `adaptive` seulement pour une couche qui a repris larpcity #5857.
    var("LARP_SEND_AS_PREPARED", choix(&["0", "off", "1", "on", "report"]))
        .couche("1")
        .en_avance(),
    var("LARP_SEND_AS_PREPARED_PARTS", entier(2, 3)).en_avance(),
    var("LARP_SEND_AS_PREPARED_MIN_WEIGHT", entier(1, 1_000_000)).en_avance(),
    // Règles de coupe de larpcity #3326 (`host\sendprep.rs`), `QueryWorkingSetEx` avant `VirtualQuery` (#4991,
    // `console_insn.rs`) et contrôle des tailles d'une table avant de la bâtir depuis la précédente (fe21e45c,
    // `draw.rs`) : chacun actif sans la variable, coupé par 0 ou off.
    var("LARP_SENDPREP_STRICT", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_RESIDENT_QUERY", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_TABLE_SIZE_CHECK", MARCHE_ARRET).couche("1").en_avance(),
    var(
        "LARP_GUARD_HOT",
        Genre::ChoixOuEntier {
            valeurs: &["adaptive"],
            minimum: 0,
            maximum: 10_000,
        },
    )
    .couche("0")
    .en_avance(),
    // Sommeil du pilote avant chaque tick du jeu (Reflex, `reflex.rs`) : coupé pour une comparaison.
    var("LARP_REFLEX_SLEEP", MARCHE_ARRET).couche("1").en_avance(),
    // Placement des fils et préparation des pipelines de la couche JLVI (`placement.rs`, `pipeline\make.rs`).
    var("LARP_CORES", choix(&["fast", "title", "free"]))
        .couche("fast")
        .en_avance(),
    var("LARP_CORES_BG", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_LAZY_PIPELINES", MARCHE_ARRET).couche("0").en_avance(),
    // Réglages avancés du lanceur vodka 0.7.0 (onglet Avancé) : file de calcul asynchrone, fils de rendu (5 laisse le
    // jeu tel quel), biais de mip des textures (`auto` : conseil de NVIDIA pour DLSS ; bornes de Direct3D 12) et
    // plafond du cache DirectStorage, en Go.
    var("LARP_ASYNC_COMPUTE", MARCHE_ARRET).en_avance(),
    var("LARP_SUBRENDER_WORKERS", entier(5, 8)).en_avance(),
    var(
        "LARP_MIP_BIAS",
        Genre::ChoixOuDecimal {
            valeurs: &["auto"],
            minimum: -16.0,
            maximum: 15.99,
        },
    )
    .en_avance(),
    var("LARP_DSTORAGE_CACHE_GB", entier(0, 4096)).en_avance(),
    var("LARP_IN_WORLD_PIPELINE_WORKERS", entier(1, 64)).en_avance(),
    var("LARP_HIDE_PIPELINE_BANNER", MARCHE_ARRET).couche("0").en_avance(),
    // Rythmeur de la génération d'images FSR et sortie du teinteur, repris du pack Frame Pacing Lab (`pacing.rs`,
    // `apps\larp\src\hooks.rs`).
    var("LARP_PACER_HIRES", MARCHE_ARRET).couche("0").en_avance(),
    var("LARP_PACER_SMOOTH", MARCHE_ARRET).couche("0").en_avance(),
    var("LARP_PACER_PRIORITY", MARCHE_ARRET).couche("0").en_avance(),
    var("LARP_TINT_EXIT", MARCHE_ARRET).couche("1").en_avance(),
    // Synchro du menu F10 vers JLVI (`larp-hle\src\settings\sync.rs`) : JLVI pose 1 et le chemin du fichier pour une
    // couche qui les connaît, lit le fichier à la fin de la partie et en reporte les changements dans le profil.
    var("LARP_LAUNCHER_SYNC", MARCHE_ARRET).couche("0").en_avance(),
    var("LARP_F10_SYNC_PATH", ECRITURE)
        .par_jlvi(CHEMIN_SYNCHRO_F10)
        .en_avance(),
    // Diagnostic.
    var("LARP_LOG", Genre::Texte { longueur_max: 200 }).en_avance(),
    // Mode diagnostic de la couche (lanceur 0.4.0, repris de vodka-rdna v1.4.1-pre.2) : posé par JLVI quand
    // `mode_diagnostic` est allumé dans jlvi.json ; le profil peut aussi le poser en mode avancé.
    var("LARP_DIAGNOSTIC", INTERRUPTEUR).couche("0").en_avance(),
    var("LARP_CRASH_LOG", ECRITURE).en_avance(),
    var("LARP_CRASH_DUMP_DIR", ECRITURE).en_avance(),
    // Journal écrit par un fil à part : le fil du jeu ne l'attend plus.
    var("LARP_LOG_ASYNC", MARCHE_ARRET).couche("1").en_avance(),
    var("LARP_D3D12_DEBUG", INTERRUPTEUR).couche("0").en_avance(),
    // Détails d'un plantage de la carte graphique (DRED, vodka 0.7.0 « GPU crash details ») : peut coûter des images.
    var("LARP_D3D12_DRED", INTERRUPTEUR).couche("0").en_avance(),
    var("LARP_STREAMLINE_LOG", ECRITURE).en_avance(),
    // Code tiers (S5) : seulement avec « code_tiers » à true.
    var("LARP_MODS_DIR", LECTURE).tiers(),
    var("LARP_MFG_UNLOCKER", INTERRUPTEUR).couche("0").tiers(),
    var("LARP_DLSS_INT8", INTERRUPTEUR).tiers(),
    var("LARP_DLSS_INT8_DIR", LECTURE).tiers(),
    // Script hooks (lanceur 0.4.0) : posé par JLVI depuis la page Mods ; écrit à la main, c'est du code tiers.
    var("LARP_SCRIPT_HOOKS", Genre::Texte { longueur_max: LONGUEUR_VALEUR }).tiers(),
    // Correctif de la météo (sov87/larp-weather-fix) : MiniXS l'a retiré (MiniXS v2.2.0-rc.4 #668, MiniXS-Launcher
    // v0.2.21 #32) après des plantages 0x887A0006, la carte graphique perdue. JLVI le garde, sans jamais le
    // recommander ni le poser par un préréglage, et avertit quand il est allumé.
    var("LARP_WEATHER_FIX", INTERRUPTEUR)
        .couche("0")
        .tiers()
        .a_risque("avertissement.meteo_perte_carte"),
];

/// Préréglages de diagnostic de la page Paramètres (lanceur 0.4.0) : un clic pose une variable utile pour comprendre
/// un plantage, dans le profil choisi. Idée des boutons de variables du lanceur de vodka-rdna v1.4.1-pre.1 (#82) ;
/// seulement des variables connues de JLVI, jamais du code tiers ni une variable à risque. Chaque entrée :
/// `(identifiant, variable, valeur)` ; le libellé est `parametres.diagnostic.<identifiant>`.
pub const PREREGLAGES_DIAGNOSTIC: [(&str, &str, &str); 3] = [
    ("journal_detaille", "LARP_LOG", "info,larp=debug"),
    ("plantage_carte", "LARP_D3D12_DRED", "1"),
    ("debogage_d3d12", "LARP_D3D12_DEBUG", "1"),
];

/// Le changement d'un préréglage de diagnostic, ou `None` pour un identifiant inconnu.
pub fn prereglage_diagnostic(identifiant: &str) -> Option<Changement> {
    PREREGLAGES_DIAGNOSTIC
        .iter()
        .find(|(id, _, _)| *id == identifiant)
        .map(|(_, variable, valeur)| Changement::valeur(format!("variables.{variable}"), *valeur))
}

/// Variable connue de ce nom (casse comprise).
pub fn variable_connue(nom: &str) -> Option<&'static Variable> {
    VARIABLES.iter().find(|v| v.nom == nom)
}

/// Variable connue qui fait courir un risque à la partie quand elle est allumée ([`Variable::risque`] :
/// `LARP_WEATHER_FIX`), casse ignorée comme Windows. Aucune recommandation ni aucun préréglage ne la pose.
pub fn a_risque(nom: &str) -> bool {
    VARIABLES
        .iter()
        .any(|v| v.risque.is_some() && v.nom.eq_ignore_ascii_case(nom))
}

/// Valeur qui allume une variable à risque : `1`, espaces ignorées, comme la couche la lit (`weather.rs` de la couche
/// JLVI : `v.trim() == "1"`).
pub fn allumee(valeur: &str) -> bool {
    valeur.trim() == "1"
}

/// Avertissements des variables à risque allumées parmi `variables` (nom, valeur), dans leur ordre et dans la langue
/// des textes : vide si aucune ne l'est. Pour la ligne de commande (`jouer`, `essai`, changement d'un profil) et pour
/// la fenêtre (page Jouer, essai à blanc, page Paramètres).
pub fn avertissements_risque<'a>(variables: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<String> {
    variables
        .into_iter()
        .filter_map(|(nom, valeur)| {
            let variable = VARIABLES.iter().find(|v| v.nom.eq_ignore_ascii_case(nom))?;
            let cle = variable.risque?;
            allumee(valeur).then(|| texte_avec(cle, &[("variable", variable.nom)]))
        })
        .collect()
}

/// Le changement allumerait une variable à risque (`variables.LARP_WEATHER_FIX` à `1`) : un préréglage le retire.
pub fn allume_un_risque(changement: &Changement) -> bool {
    changement.cle.strip_prefix("variables.").is_some_and(a_risque) && changement.saisie.as_deref().is_some_and(allumee)
}

/// Champ de `jlvi.json` de ce nom.
pub fn champ_reglage(cle: &str) -> Option<&'static Champ> {
    CHAMPS_REGLAGES.iter().find(|c| c.cle == cle)
}

/// Champ d'un profil de ce nom (`paquet.exe`…). Les variables (`variables.LARP_…`) sont dans [`VARIABLES`].
pub fn champ_profil(cle: &str) -> Option<&'static Champ> {
    CHAMPS_PROFIL.iter().find(|c| c.cle == cle)
}

// ---------------------------------------------------------------------------------------------------------------
// Valeurs, descriptions, lectures, échecs
// ---------------------------------------------------------------------------------------------------------------

/// Valeur d'un champ, telle qu'elle est (ou serait) écrite dans le fichier. En JSON : `null`, un texte, un entier,
/// un booléen, une liste de textes, ou un objet des variables dans leur ordre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Valeur {
    /// Champ non posé.
    Absente,
    Texte(String),
    Entier(u64),
    Booleen(bool),
    Liste(Vec<String>),
    Variables(Vec<(String, String)>),
}

impl Valeur {
    /// Texte de la valeur, tel qu'il se saisit : texte tel quel, liste ou objet en JSON compact.
    pub fn texte(&self) -> String {
        match self {
            Valeur::Absente => texte("parametres.valeur.absente"),
            Valeur::Texte(t) => t.clone(),
            Valeur::Entier(n) => n.to_string(),
            Valeur::Booleen(b) => b.to_string(),
            Valeur::Liste(_) | Valeur::Variables(_) => serde_json::to_string(self).unwrap_or_default(),
        }
    }
}

impl Serialize for Valeur {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Valeur::Absente => serializer.serialize_unit(),
            Valeur::Texte(t) => serializer.serialize_str(t),
            Valeur::Entier(n) => serializer.serialize_u64(*n),
            Valeur::Booleen(b) => serializer.serialize_bool(*b),
            Valeur::Liste(liste) => {
                let mut seq = serializer.serialize_seq(Some(liste.len()))?;
                for element in liste {
                    seq.serialize_element(element)?;
                }
                seq.end()
            }
            Valeur::Variables(variables) => {
                let mut map = serializer.serialize_map(Some(variables.len()))?;
                for (nom, valeur) in variables {
                    map.serialize_entry(nom, valeur)?;
                }
                map.end()
            }
        }
    }
}

/// Description d'un champ ou d'une variable pour la page Paramètres : le schéma, textes compris.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Description {
    /// Clé du champ (`racine`, `paquet.exe`, `variables.LARP_FRAME_RATE`).
    pub cle: String,
    pub cible: Cible,
    pub libelle: String,
    /// Clé de `fr.json` du libellé ; aucune pour une variable, dont le libellé est son nom.
    pub cle_libelle: Option<String>,
    pub description: String,
    pub cle_description: String,
    pub genre: Genre,
    /// Ce que le champ attend, en français.
    pub texte_genre: String,
    pub obligatoire: bool,
    /// Faux pour un champ obligatoire sans valeur par défaut (`nom`, `paquet.dossier`…) : « revenir à la valeur par
    /// défaut » y est refusé.
    pub defaut_possible: bool,
    /// Valeur par défaut connue d'avance (`null` sinon : voir `texte_defaut`).
    pub defaut: Valeur,
    pub texte_defaut: String,
    pub redemarrage: Redemarrage,
    pub texte_redemarrage: String,
    pub avance: bool,
    pub modifiable: bool,
    pub ecriture: bool,
    pub code_tiers: bool,
    /// Variable tenue par JLVI.
    pub tenue: bool,
    /// Faux pour une variable que JLVI ne connaît pas.
    pub connue: bool,
    /// Valeur proposée à l'ajout d'une variable ([`Variable::suggestion`]).
    pub suggestion: Option<&'static str>,
}

/// Un champ et sa valeur actuelle.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lecture {
    #[serde(flatten)]
    pub description: Description,
    pub valeur: Valeur,
    pub texte_valeur: String,
    /// Valeur non posée, ou égale à la valeur par défaut.
    pub est_defaut: bool,
}

/// Un profil lu, champ par champ, puis variable par variable dans l'ordre du fichier.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FicheProfil {
    pub nom: String,
    pub fichier: PathBuf,
    pub champs: Vec<Lecture>,
    pub variables: Vec<Lecture>,
}

/// `jlvi.json` lu champ par champ.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FicheReglages {
    pub fichier: PathBuf,
    pub champs: Vec<Lecture>,
}

/// Le schéma complet, pour la page Paramètres.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Schema {
    pub format: u64,
    pub reglages: Vec<Description>,
    pub profil: Vec<Description>,
    pub variables: Vec<Description>,
}

/// Le schéma complet, textes compris.
pub fn schema() -> Schema {
    Schema {
        format: 1,
        reglages: CHAMPS_REGLAGES
            .iter()
            .map(|c| description_champ(Cible::Reglages, c))
            .collect(),
        profil: CHAMPS_PROFIL
            .iter()
            .map(|c| description_champ(Cible::Profil, c))
            .collect(),
        variables: VARIABLES.iter().map(|v| description_variable(Some(v), v.nom)).collect(),
    }
}

/// Texte JSON compact d'une valeur du module (schéma, lecture, fiche, compte rendu, échec), pour la ligne de
/// commande et la page.
pub fn en_json<T: Serialize + ?Sized>(valeur: &T) -> String {
    serde_json::to_string(valeur).unwrap_or_default()
}

/// Ce qu'une opération a fait.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CompteRendu {
    /// Fichiers écrits (atomiquement).
    pub ecrits: Vec<PathBuf>,
    /// Instantanés pris avant d'écrire (anciennes versions).
    pub instantanes: Vec<PathBuf>,
    /// Fichiers de profils mis de côté (suppression).
    pub mis_de_cote: Vec<PathBuf>,
    /// Avertissements, en français.
    pub avertissements: Vec<String>,
    /// Effet le plus fort des changements.
    pub redemarrage: Redemarrage,
    /// Profils exportés ou importés.
    pub nombre: usize,
}

impl CompteRendu {
    /// Vrai si rien n'a été écrit ni mis de côté (la valeur était déjà celle demandée).
    pub fn inchange(&self) -> bool {
        self.ecrits.is_empty() && self.mis_de_cote.is_empty()
    }
}

/// Genre d'un échec : il décide du code de sortie de `jlvi-launcher.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GenreEchec {
    /// Réglage ou profil inconnu : rien n'a été lu ni écrit.
    Inconnu,
    /// Valeur ou opération refusée : rien n'a été écrit.
    Refus,
    /// Lecture ou écriture impossible.
    Erreur,
}

/// Échec d'une opération, avec son message en français.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Echec {
    pub genre: GenreEchec,
    /// Clé du message dans `fr.json`.
    pub cle: &'static str,
    pub message: String,
}

impl Echec {
    fn de(genre: GenreEchec, erreur: &Erreur) -> Self {
        Self {
            genre,
            cle: erreur.cle(),
            message: erreur.texte(),
        }
    }

    fn inconnu(erreur: Erreur) -> Self {
        Self::de(GenreEchec::Inconnu, &erreur)
    }

    fn refus(erreur: Erreur) -> Self {
        Self::de(GenreEchec::Refus, &erreur)
    }

    fn erreur(erreur: Erreur) -> Self {
        Self::de(GenreEchec::Erreur, &erreur)
    }

    /// Une erreur de lecture, d'écriture ou interne (`erreur.*`) reste une erreur ; tout autre message est un refus.
    fn classer(erreur: Erreur) -> Self {
        if erreur.cle().starts_with("erreur.") {
            Self::erreur(erreur)
        } else {
            Self::refus(erreur)
        }
    }

    /// Refus d'un chemin par [`crate::chemins`].
    fn chemin(refus: chemins::Refus) -> Self {
        let message = match refus.texte_aide() {
            Some(aide) => format!("{} {aide}", refus.message),
            None => refus.message,
        };
        Self {
            genre: GenreEchec::Refus,
            cle: refus.cle,
            message,
        }
    }

    fn interne(detail: &str) -> Self {
        Self::erreur(Erreur::nouvelle("erreur.interne").avec("detail", detail))
    }
}

impl fmt::Display for Echec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Echec {}

/// Un changement d'un champ de profil, pour [`Edition::modifier_lot`]. En JSON (page Paramètres) :
/// `{"cle": "pipelines_minimum", "saisie": "0"}`, avec `saisie` à `null` pour revenir à la valeur par défaut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changement {
    /// Clé du champ (`pipelines_minimum`, `variables.LARP_FRAME_RATE`…).
    pub cle: String,
    /// Valeur saisie ; `None` : revenir à la valeur par défaut.
    pub saisie: Option<String>,
}

impl Changement {
    /// Donner cette valeur au champ.
    pub fn valeur(cle: impl Into<String>, saisie: impl Into<String>) -> Self {
        Self {
            cle: cle.into(),
            saisie: Some(saisie.into()),
        }
    }

    /// Remettre le champ à sa valeur par défaut.
    pub fn defaut(cle: impl Into<String>) -> Self {
        Self {
            cle: cle.into(),
            saisie: None,
        }
    }
}

/// Ce qu'il faut pour créer un profil ; le reste prend les valeurs d'un profil créé par JLVI. Se lit aussi en JSON,
/// les champs facultatifs pouvant manquer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauProfil {
    pub nom: String,
    /// Par défaut, le nom.
    pub libelle: Option<String>,
    /// Dossier du paquet.
    pub paquet: String,
    /// Par défaut [`EXE_PAR_DEFAUT`].
    pub exe: Option<String>,
    /// Par défaut `larp`.
    pub famille: Option<String>,
    /// Empreinte attendue de l'exe, 16 ou 64 caractères ; par défaut relevée sur l'exe (lecture seule).
    pub sha256: Option<String>,
    /// Source de la copie des sauvegardes.
    pub source_des_sauvegardes: String,
    /// Dossier du jeu ; par défaut `game-dir.txt` du paquet.
    pub jeu: Option<String>,
}

fn description_champ(cible: Cible, champ: &Champ) -> Description {
    let famille = match cible {
        Cible::Reglages => "parametres.reglages",
        Cible::Profil => "parametres.profil",
    };
    let cle_libelle = format!("{famille}.{}.libelle", champ.cle);
    let cle_description = format!("{famille}.{}.description", champ.cle);
    Description {
        cle: champ.cle.to_owned(),
        cible,
        libelle: texte(&cle_libelle),
        cle_libelle: Some(cle_libelle),
        description: texte(&cle_description),
        cle_description,
        genre: champ.genre,
        texte_genre: champ.genre.texte(),
        obligatoire: champ.obligatoire,
        defaut_possible: champ.modifiable && !(champ.obligatoire && champ.defaut == Defaut::Aucun),
        defaut: champ.defaut.valeur(),
        texte_defaut: champ.defaut.texte(),
        redemarrage: champ.redemarrage,
        texte_redemarrage: champ.redemarrage.texte(),
        avance: champ.avance,
        modifiable: champ.modifiable,
        ecriture: champ.ecriture,
        code_tiers: false,
        tenue: false,
        connue: true,
        suggestion: None,
    }
}

/// Clé de `fr.json` de la description d'une variable connue.
pub fn cle_description_variable(nom: &str) -> String {
    format!("parametres.variable.{}", nom.to_ascii_lowercase())
}

fn description_variable(variable: Option<&Variable>, nom: &str) -> Description {
    let cle = format!("variables.{nom}");
    match variable {
        Some(v) => {
            let cle_description = cle_description_variable(v.nom);
            let texte_defaut = match v.defaut {
                Some(valeur) if v.tenue => valeur.to_owned(),
                Some(valeur) => texte_avec("parametres.defaut.couche", &[("valeur", valeur)]),
                None => texte("parametres.defaut.absent"),
            };
            Description {
                cle,
                cible: Cible::Profil,
                libelle: v.nom.to_owned(),
                cle_libelle: None,
                description: texte(&cle_description),
                cle_description,
                genre: v.genre,
                texte_genre: v.genre.texte(),
                obligatoire: matches!(v.genre, Genre::Imposee { .. }),
                defaut_possible: true,
                defaut: v.defaut.map_or(Valeur::Absente, |d| Valeur::Texte(d.to_owned())),
                texte_defaut,
                redemarrage: Redemarrage::Partie,
                texte_redemarrage: Redemarrage::Partie.texte(),
                avance: v.avance,
                modifiable: true,
                ecriture: v.ecrit(),
                code_tiers: v.code_tiers,
                tenue: v.tenue,
                connue: true,
                suggestion: v.suggestion,
            }
        }
        None => {
            let genre = Genre::Texte {
                longueur_max: LONGUEUR_VALEUR,
            };
            Description {
                cle,
                cible: Cible::Profil,
                libelle: nom.to_owned(),
                cle_libelle: None,
                description: texte("parametres.variable_inconnue"),
                cle_description: "parametres.variable_inconnue".to_owned(),
                genre,
                texte_genre: genre.texte(),
                obligatoire: false,
                defaut_possible: true,
                defaut: Valeur::Absente,
                texte_defaut: texte("parametres.defaut.absent"),
                redemarrage: Redemarrage::Partie,
                texte_redemarrage: Redemarrage::Partie.texte(),
                avance: true,
                modifiable: true,
                ecriture: false,
                code_tiers: false,
                tenue: false,
                connue: false,
                suggestion: None,
            }
        }
    }
}

fn lecture_champ(cible: Cible, champ: &Champ, valeur: Valeur) -> Lecture {
    let concrete = champ.defaut.valeur();
    let est_defaut =
        (valeur == Valeur::Absente && !champ.obligatoire) || (concrete != Valeur::Absente && valeur == concrete);
    Lecture {
        description: description_champ(cible, champ),
        texte_valeur: valeur.texte(),
        valeur,
        est_defaut,
    }
}

fn lecture_variable(profil: &Profil, nom: &str) -> Result<Lecture, Echec> {
    let connue = variable_connue(nom);
    let posee = profil.variable(nom);
    if connue.is_none() && posee.is_none() {
        return Err(reglage_inconnu(&format!("variables.{nom}")));
    }
    let valeur = posee.map_or(Valeur::Absente, |v| Valeur::Texte(v.to_owned()));
    let est_defaut = match (posee, connue.and_then(|v| v.defaut)) {
        (None, _) => true,
        (Some(posee), Some(defaut)) => posee == defaut,
        (Some(_), None) => false,
    };
    Ok(Lecture {
        description: description_variable(connue, nom),
        texte_valeur: valeur.texte(),
        valeur,
        est_defaut,
    })
}

fn reglage_inconnu(cle: &str) -> Echec {
    Echec::inconnu(Erreur::nouvelle("refus.reglage_inconnu").avec("champ", montrer(cle)))
}

/// Texte d'une valeur dans un message : caractères de contrôle remplacés, longueur bornée (S12 : jamais relu).
fn montrer(valeur: &str) -> String {
    const LONGUEUR: usize = 120;
    let mut sortie: String = valeur
        .chars()
        .take(LONGUEUR)
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect();
    if valeur.chars().count() > LONGUEUR {
        sortie.push('…');
    }
    sortie
}

// ---------------------------------------------------------------------------------------------------------------
// Contrôle des valeurs saisies
// ---------------------------------------------------------------------------------------------------------------

fn valeur_refusee(cle: &str, valeur: &str, raison: Erreur) -> Echec {
    Echec::refus(
        Erreur::nouvelle("refus.valeur_refusee")
            .avec("champ", montrer(cle))
            .avec("valeur", montrer(valeur))
            .avec_raison("raison", raison),
    )
}

fn attendu(genre: &Genre) -> Erreur {
    Erreur::nouvelle("raison.attendu").avec_raison("attendu", genre.description())
}

/// Refuse un caractère de contrôle (retour à la ligne, tabulation, nul…).
fn controler_caracteres(cle: &str, valeur: &str) -> Result<(), Echec> {
    if valeur.chars().any(char::is_control) {
        Err(valeur_refusee(
            cle,
            valeur,
            Erreur::nouvelle("raison.caractere_controle"),
        ))
    } else {
        Ok(())
    }
}

fn lire_entier(texte: &str) -> Option<i64> {
    let chiffres = texte.strip_prefix('-').unwrap_or(texte);
    if chiffres.is_empty() || chiffres.len() > 18 || !chiffres.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    texte.parse().ok()
}

fn lire_decimal(texte: &str) -> Option<f64> {
    let sans_signe = texte.strip_prefix('-').unwrap_or(texte);
    let (entiere, fraction) = match sans_signe.split_once('.') {
        Some((entiere, fraction)) => (entiere, Some(fraction)),
        None => (sans_signe, None),
    };
    let chiffres = |t: &str| !t.is_empty() && t.len() <= 18 && t.bytes().all(|b| b.is_ascii_digit());
    if !chiffres(entiere) || fraction.is_some_and(|f| !chiffres(f)) {
        return None;
    }
    texte.parse().ok()
}

fn dans_les_bornes<T: PartialOrd>(valeur: Option<T>, minimum: T, maximum: T) -> bool {
    valeur.is_some_and(|v| minimum <= v && v <= maximum)
}

fn est_resolution(texte: &str) -> bool {
    texte.split_once('x').is_some_and(|(largeur, hauteur)| {
        [largeur, hauteur]
            .iter()
            .all(|cote| !cote.starts_with('-') && dans_les_bornes(lire_entier(cote), 16, 16_384))
    })
}

/// Chemin absolu, ou qui commence par l'un des jetons `debuts`, avec `{nom}` permis ensuite (même règle que
/// `profils.rs`).
fn est_chemin_modele(valeur: &str, debuts: &[&str]) -> bool {
    if config::est_chemin_reseau(valeur) {
        return false;
    }
    let mut texte = valeur.to_owned();
    for debut in debuts {
        if let Some(reste) = texte.strip_prefix(&format!("{{{debut}}}")) {
            texte = if cfg!(not(windows)) {
                // Sous Linux, le dossier remplacé est un chemin complet (`/x`), et les barres du modèle valent `/`.
                format!("/x{}", reste.replace('\\', "/"))
            } else if reste.is_empty() {
                r"X:\".to_owned()
            } else {
                format!("X:{reste}")
            };
            break;
        }
    }
    config::est_chemin_absolu(&texte.replace("{nom}", "x"))
}

fn est_empreinte(valeur: &str, longueur: usize) -> bool {
    valeur.len() == longueur && valeur.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `LARP_…`, `VICTORY_…` ou `MINIVI_…`, en majuscules, chiffres et `_` (comme `profils.rs`).
pub fn est_nom_de_variable(nom: &str) -> bool {
    ["LARP_", "VICTORY_", "MINIVI_"].iter().any(|prefixe| {
        nom.strip_prefix(prefixe).is_some_and(|reste| {
            !reste.is_empty()
                && reste
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
    })
}

/// [`conforme`] pour les tests des autres modules (préréglage du protocole du Lab, `protocole_lab`).
#[cfg(test)]
pub(crate) fn valeur_permise(genre: &Genre, valeur: &str) -> bool {
    conforme(genre, valeur)
}

/// Vrai si le texte convient à ce type simple. Les types qui demandent tout le profil (exe, options, DLL,
/// arguments) sont contrôlés ensuite par `Profil::valider`.
fn conforme(genre: &Genre, valeur: &str) -> bool {
    match *genre {
        Genre::Entier { minimum, maximum } => dans_les_bornes(lire_entier(valeur), minimum, maximum),
        Genre::Decimal { minimum, maximum } => dans_les_bornes(lire_decimal(valeur), minimum, maximum),
        Genre::Booleen => matches!(valeur, "true" | "false"),
        Genre::Interrupteur => matches!(valeur, "0" | "1"),
        Genre::Texte { longueur_max } => !valeur.trim().is_empty() && valeur.chars().count() <= longueur_max,
        Genre::Nom { longueur_max } => {
            config::est_nom_court(valeur, longueur_max) && !config::est_nom_reserve_windows(valeur)
        }
        Genre::NomDeProfil => config::est_nom_de_profil(valeur),
        Genre::Choix { valeurs } => valeurs.contains(&valeur),
        Genre::ChoixOuEntier {
            valeurs,
            minimum,
            maximum,
        } => valeurs.contains(&valeur) || dans_les_bornes(lire_entier(valeur), minimum, maximum),
        Genre::ChoixOuDecimal {
            valeurs,
            minimum,
            maximum,
        } => valeurs.contains(&valeur) || dans_les_bornes(lire_decimal(valeur), minimum, maximum),
        Genre::Resolution { valeurs } => valeurs.contains(&valeur) || est_resolution(valeur),
        Genre::Empreinte { longueur } => est_empreinte(valeur, longueur),
        Genre::Chemin => config::est_chemin_absolu(valeur),
        Genre::CheminModele { debuts } => est_chemin_modele(valeur, debuts),
        Genre::CheminVariable { ecriture } => {
            !(ecriture && valeur.contains("{jeu}"))
                && valeur.chars().count() <= LONGUEUR_VALEUR
                && est_chemin_modele(valeur, DEBUTS_VARIABLE)
        }
        Genre::Imposee { valeur: imposee } => valeur == imposee,
        Genre::Exe => {
            let minuscules = valeur.to_ascii_lowercase();
            minuscules.ends_with(".exe") && !valeur.contains(':') && !valeur.starts_with('\\')
        }
        Genre::ListeDeChemins
        | Genre::ListeDeTextes
        | Genre::ListeOptions
        | Genre::ListeDll
        | Genre::Arguments
        | Genre::Variables
        | Genre::Reglages => false,
    }
}

fn lire_liste(saisie: &str) -> Option<Vec<String>> {
    match config::analyser_json(saisie, Path::new("")).ok()? {
        Json::Liste(elements) => elements.iter().map(|e| e.comme_texte().map(str::to_owned)).collect(),
        _ => None,
    }
}

fn lire_objet(saisie: &str) -> Option<Vec<(String, String)>> {
    match config::analyser_json(saisie, Path::new("")).ok()? {
        Json::Objet(champs) => {
            let mut variables: Vec<(String, String)> = Vec::new();
            for (nom, valeur) in champs {
                if variables.iter().any(|(autre, _)| *autre == nom) {
                    return None;
                }
                variables.push((nom, valeur.comme_texte()?.to_owned()));
            }
            Some(variables)
        }
        _ => None,
    }
}

/// Lit la saisie d'un champ : texte tel quel pour un champ simple, liste ou objet JSON pour un champ composé.
fn lire_saisie(champ: &Champ, saisie: &str) -> Result<Valeur, Echec> {
    let cle = champ.cle;
    let refusee = || valeur_refusee(cle, saisie, attendu(&champ.genre));
    if champ.genre.est_liste() {
        let liste = lire_liste(saisie).ok_or_else(refusee)?;
        for element in &liste {
            controler_caracteres(cle, element)?;
            if element.trim().is_empty() {
                return Err(valeur_refusee(
                    cle,
                    saisie,
                    Erreur::nouvelle("raison.texte_vide").avec("champ", cle),
                ));
            }
            if champ.genre == Genre::ListeDeChemins && !config::est_chemin_absolu(element) {
                return Err(valeur_refusee(cle, element, attendu(&Genre::Chemin)));
            }
        }
        return Ok(Valeur::Liste(liste));
    }
    if champ.genre == Genre::Variables {
        let variables = lire_objet(saisie).ok_or_else(refusee)?;
        return Ok(Valeur::Variables(variables));
    }
    if champ.genre == Genre::Reglages {
        let mut reglages = lire_objet(saisie).ok_or_else(refusee)?;
        for (nom, valeur) in &mut reglages {
            *valeur = valeur_pour_la_couche(nom, valeur);
            let cle_reglage = format!("{cle}.{nom}");
            controler_caracteres(&cle_reglage, nom)?;
            controler_caracteres(&cle_reglage, valeur)?;
            // Une variable connue de JLVI garde son type ; le reste (forme du nom, variables tenues par JLVI ou de
            // code tiers refusées) est la règle de `Config::valider`.
            if let Some(variable) = variable_connue(nom)
                && !conforme(&variable.genre, valeur)
            {
                return Err(valeur_refusee(&cle_reglage, valeur, attendu(&variable.genre)));
            }
        }
        return Ok(Valeur::Variables(reglages));
    }
    controler_caracteres(cle, saisie)?;
    if !conforme(&champ.genre, saisie) {
        return Err(refusee());
    }
    Ok(match champ.genre {
        Genre::Entier { .. } => Valeur::Entier(saisie.parse().map_err(|_| refusee())?),
        Genre::Booleen => Valeur::Booleen(saisie == "true"),
        _ => Valeur::Texte(saisie.to_owned()),
    })
}

/// Chemin d'un fichier d'export ou d'import saisi dans la page : chemin complet sur un disque de ce PC (ni réseau, ni
/// relatif, ni caractère de contrôle), qui finit par `.json`. L'export passe ensuite par les refus de
/// [`Edition::exporter`] (dossier du jeu, vraies sauvegardes…), l'import par la validation complète de
/// [`Edition::importer`].
pub fn chemin_de_fichier_json(saisie: &str) -> Result<PathBuf, Echec> {
    let refus = || valeur_refusee("fichier", saisie, Erreur::nouvelle("raison.fichier_json"));
    controler_caracteres("fichier", saisie)?;
    let json = saisie
        .rsplit_once('.')
        .is_some_and(|(nom, extension)| !nom.ends_with('\\') && extension.eq_ignore_ascii_case("json"));
    if !json || !config::est_chemin_absolu(saisie) {
        return Err(refus());
    }
    Ok(PathBuf::from(saisie))
}

/// Contrôle une variable posée ou changée : nom permis, valeur sans caractère de contrôle, type d'une variable
/// connue ; une variable inconnue ou avancée demande le mode avancé.
pub(crate) fn valider_variable(nom: &str, valeur: &str, avance: bool) -> Result<(), Echec> {
    if !est_nom_de_variable(nom) {
        return Err(Echec::refus(
            Erreur::nouvelle("refus.nom_de_variable").avec("variable", montrer(nom)),
        ));
    }
    let cle = format!("variables.{nom}");
    controler_caracteres(&cle, valeur)?;
    match variable_connue(nom) {
        None if !avance => Err(Echec::refus(
            Erreur::nouvelle("refus.variable_inconnue").avec("variable", nom),
        )),
        None => {
            let genre = Genre::Texte {
                longueur_max: LONGUEUR_VALEUR,
            };
            if conforme(&genre, valeur) {
                Ok(())
            } else {
                Err(valeur_refusee(&cle, valeur, attendu(&genre)))
            }
        }
        Some(variable) => {
            if variable.avance && !avance {
                return Err(Echec::refus(
                    Erreur::nouvelle("refus.reglage_avance").avec("champ", cle),
                ));
            }
            if conforme(&variable.genre, valeur) {
                Ok(())
            } else {
                Err(valeur_refusee(&cle, valeur, attendu(&variable.genre)))
            }
        }
    }
}

/// Variables que JLVI pose lui-même au lancement : le menu F10 ne les change jamais dans un profil.
const POSEES_PAR_JLVI: [&str; 3] = ["LARP_LAUNCHER_SYNC", "LARP_FOV", touches::VARIABLE];

/// Contrôle un changement de variable rendu par le menu F10 (module `synchro_f10`), avant [`Edition::modifier_lot`] :
/// une variable connue, ni avancée, ni tenue ni posée par JLVI, ni de code tiers, ni un chemin, avec une valeur de son
/// type ; `""` la retire. Ce sont les refus de la page Paramètres hors du mode avancé, et un peu plus.
pub fn changement_de_synchro(nom: &str, valeur: &str) -> Result<Changement, Echec> {
    let cle = format!("variables.{nom}");
    if valeur.is_empty() {
        if !est_nom_de_variable(nom) {
            return Err(Echec::refus(
                Erreur::nouvelle("refus.nom_de_variable").avec("variable", montrer(nom)),
            ));
        }
        if variable_connue(nom).is_none() {
            return Err(Echec::refus(
                Erreur::nouvelle("refus.variable_inconnue").avec("variable", nom),
            ));
        }
    } else {
        valider_variable(nom, valeur, false)?;
    }
    let reservee = variable_connue(nom).is_some_and(|v| {
        v.tenue
            || v.code_tiers
            || v.avance
            || POSEES_PAR_JLVI.contains(&v.nom)
            || matches!(v.genre, Genre::CheminVariable { .. } | Genre::Imposee { .. })
    });
    if reservee {
        return Err(Echec::refus(
            Erreur::nouvelle("synchro_f10.refus.variable_reservee").avec("variable", nom),
        ));
    }
    Ok(if valeur.is_empty() {
        Changement::defaut(cle)
    } else {
        Changement::valeur(cle, valeur)
    })
}

/// Contrôle chaque variable nouvelle ou changée d'un objet `variables` complet.
fn valider_variables_changees(avant: &[(String, String)], apres: &Valeur, avance: bool) -> Result<(), Echec> {
    let Valeur::Variables(apres) = apres else {
        return Err(Echec::interne("variables"));
    };
    for (nom, valeur) in apres {
        let inchangee = avant.iter().any(|(n, v)| n == nom && v == valeur);
        if !inchangee {
            valider_variable(nom, valeur, avance)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// Lecture et écriture des champs
// ---------------------------------------------------------------------------------------------------------------

fn texte_ou_absente(texte: Option<&String>) -> Valeur {
    texte.map_or(Valeur::Absente, |t| Valeur::Texte(t.clone()))
}

fn liste_ou_absente(liste: Option<&Vec<String>>) -> Valeur {
    liste.map_or(Valeur::Absente, |l| Valeur::Liste(l.clone()))
}

fn valeur_reglage(config: &Config, cle: &str) -> Valeur {
    match cle {
        "format" => Valeur::Entier(config::FORMAT_CONFIG),
        "racine" => Valeur::Texte(chemin_texte(&config.racine)),
        "profil_par_defaut" => texte_ou_absente(config.profil_par_defaut.as_ref()),
        "dossiers_proteges" => Valeur::Liste(config.dossiers_proteges.iter().map(|p| chemin_texte(p)).collect()),
        "drapeau_banc" => config
            .drapeau_banc
            .as_ref()
            .map_or(Valeur::Absente, |c| Valeur::Texte(chemin_texte(c))),
        "place_libre_minimum_go" => Valeur::Entier(config.place_libre_minimum_go),
        "langue" => Valeur::Texte(config.langue.code().to_owned()),
        "dossier_du_jeu" => config
            .dossier_du_jeu
            .as_ref()
            .map_or(Valeur::Absente, |c| Valeur::Texte(chemin_texte(c))),
        "prereglage" => config
            .prereglage
            .map_or(Valeur::Absente, |p| Valeur::Texte(p.identifiant().to_owned())),
        "reglages" if config.reglages.is_empty() => Valeur::Absente,
        "reglages" => Valeur::Variables(config.reglages.clone()),
        "mode_diagnostic" => Valeur::Booleen(config.mode_diagnostic),
        _ => Valeur::Absente,
    }
}

fn poser_reglage(config: &mut Config, cle: &str, valeur: Valeur) -> Result<(), Echec> {
    match (cle, valeur) {
        ("racine", Valeur::Texte(t)) => config.racine = PathBuf::from(t),
        ("profil_par_defaut", Valeur::Texte(t)) => config.profil_par_defaut = Some(t),
        ("profil_par_defaut", Valeur::Absente) => config.profil_par_defaut = None,
        ("dossiers_proteges", Valeur::Liste(l)) => {
            config.dossiers_proteges = l.into_iter().map(PathBuf::from).collect()
        }
        ("dossiers_proteges", Valeur::Absente) => config.dossiers_proteges = Vec::new(),
        ("drapeau_banc", Valeur::Texte(t)) => config.drapeau_banc = Some(PathBuf::from(t)),
        ("drapeau_banc", Valeur::Absente) => config.drapeau_banc = None,
        ("place_libre_minimum_go", Valeur::Entier(n)) => config.place_libre_minimum_go = n,
        ("place_libre_minimum_go", Valeur::Absente) => config.place_libre_minimum_go = config::PLACE_LIBRE_MINIMUM_GO,
        ("langue", Valeur::Texte(t)) => {
            config.langue = ChoixLangue::depuis_code(&t).ok_or_else(|| Echec::interne(cle))?
        }
        ("langue", Valeur::Absente) => config.langue = ChoixLangue::PAR_DEFAUT,
        ("dossier_du_jeu", Valeur::Texte(t)) => config.dossier_du_jeu = Some(PathBuf::from(t)),
        ("dossier_du_jeu", Valeur::Absente) => config.dossier_du_jeu = None,
        ("prereglage", Valeur::Texte(t)) => {
            config.prereglage = Some(ReglagesPrereglage::depuis_identifiant(&t).ok_or_else(|| Echec::interne(cle))?);
        }
        ("prereglage", Valeur::Absente) => config.prereglage = None,
        ("reglages", Valeur::Variables(v)) => config.reglages = v,
        ("reglages", Valeur::Absente) => config.reglages = Vec::new(),
        ("mode_diagnostic", Valeur::Booleen(b)) => config.mode_diagnostic = b,
        ("mode_diagnostic", Valeur::Absente) => config.mode_diagnostic = false,
        (cle, _) => return Err(Echec::interne(cle)),
    }
    Ok(())
}

fn valeur_profil(profil: &Profil, cle: &str) -> Valeur {
    let paquet = &profil.paquet;
    match cle {
        "format" => Valeur::Entier(profils::FORMAT_PROFIL),
        "nom" => Valeur::Texte(profil.nom.clone()),
        "libelle" => Valeur::Texte(profil.libelle.clone()),
        "origine" => texte_ou_absente(profil.origine.as_ref()),
        "paquet.dossier" => Valeur::Texte(paquet.dossier.clone()),
        "paquet.exe" => Valeur::Texte(paquet.exe.clone()),
        "paquet.famille" => Valeur::Texte(paquet.famille.nom().to_owned()),
        "paquet.sha256_debut" => Valeur::Texte(paquet.sha256_debut.clone()),
        "paquet.sha256" => texte_ou_absente(paquet.sha256.as_ref()),
        "paquet.options_connues" => liste_ou_absente(paquet.options_connues.as_ref()),
        "paquet.dll_attendues" => liste_ou_absente(paquet.dll_attendues.as_ref()),
        "jeu" => texte_ou_absente(profil.jeu.as_ref()),
        "donnees" => Valeur::Texte(profil.donnees.clone()),
        "source_des_sauvegardes" => Valeur::Texte(profil.source_des_sauvegardes.clone()),
        "dossiers_proteges" => liste_ou_absente(profil.dossiers_proteges.as_ref()),
        "cache" => Valeur::Texte(profil.cache.clone()),
        "dossier_de_travail" => texte_ou_absente(profil.dossier_de_travail.as_ref()),
        "prereglage" => profil
            .prereglage
            .map_or(Valeur::Absente, |p| Valeur::Texte(p.nom().to_owned())),
        "pipelines_minimum" => profil.pipelines_minimum.map_or(Valeur::Absente, Valeur::Entier),
        "prefixe_journal" => texte_ou_absente(profil.prefixe_journal.as_ref()),
        "variables" => Valeur::Variables(profil.variables.clone()),
        "arguments" => Valeur::Liste(profil.arguments.clone()),
        "code_tiers" => profil.code_tiers.map_or(Valeur::Absente, Valeur::Booleen),
        "notes" => liste_ou_absente(profil.notes.as_ref()),
        _ => Valeur::Absente,
    }
}

fn poser_profil(profil: &mut Profil, cle: &str, valeur: Valeur) -> Result<(), Echec> {
    let interne = || Echec::interne(cle);
    let texte_facultatif = |valeur: Valeur| match valeur {
        Valeur::Absente => Ok(None),
        Valeur::Texte(t) => Ok(Some(t)),
        _ => Err(interne()),
    };
    let liste_facultative = |valeur: Valeur| match valeur {
        Valeur::Absente => Ok(None),
        Valeur::Liste(l) => Ok(Some(l)),
        _ => Err(interne()),
    };
    let paquet = &mut profil.paquet;
    match (cle, valeur) {
        ("nom", Valeur::Texte(t)) => profil.nom = t,
        ("libelle", Valeur::Texte(t)) => profil.libelle = t,
        ("origine", v) => profil.origine = texte_facultatif(v)?,
        ("paquet.dossier", Valeur::Texte(t)) => paquet.dossier = t,
        ("paquet.exe", Valeur::Texte(t)) => paquet.exe = t,
        ("paquet.famille", Valeur::Texte(t)) => paquet.famille = Famille::depuis_nom(&t).ok_or_else(interne)?,
        ("paquet.sha256_debut", Valeur::Texte(t)) => paquet.sha256_debut = t,
        ("paquet.sha256", v) => paquet.sha256 = texte_facultatif(v)?,
        ("paquet.options_connues", v) => paquet.options_connues = liste_facultative(v)?,
        ("paquet.dll_attendues", v) => paquet.dll_attendues = liste_facultative(v)?,
        ("jeu", v) => profil.jeu = texte_facultatif(v)?,
        ("donnees", Valeur::Texte(t)) => profil.donnees = t,
        ("source_des_sauvegardes", Valeur::Texte(t)) => profil.source_des_sauvegardes = t,
        ("dossiers_proteges", v) => profil.dossiers_proteges = liste_facultative(v)?,
        ("cache", Valeur::Texte(t)) => profil.cache = t,
        ("dossier_de_travail", v) => profil.dossier_de_travail = texte_facultatif(v)?,
        ("prereglage", Valeur::Absente) => profil.prereglage = None,
        ("prereglage", Valeur::Texte(t)) => {
            profil.prereglage = Some(Prereglage::depuis_nom(&t).ok_or_else(interne)?);
        }
        ("pipelines_minimum", Valeur::Absente) => profil.pipelines_minimum = None,
        ("pipelines_minimum", Valeur::Entier(n)) => profil.pipelines_minimum = Some(n),
        ("prefixe_journal", v) => profil.prefixe_journal = texte_facultatif(v)?,
        ("variables", Valeur::Variables(v)) => profil.variables = v,
        ("arguments", Valeur::Liste(l)) => profil.arguments = l,
        ("code_tiers", Valeur::Absente) => profil.code_tiers = None,
        ("code_tiers", Valeur::Booleen(b)) => profil.code_tiers = Some(b),
        ("notes", v) => profil.notes = liste_facultative(v)?,
        _ => return Err(interne()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// Édition
// ---------------------------------------------------------------------------------------------------------------

/// Les réglages d'une installation de JLVI, ouverts pour être lus et changés en sûreté.
#[derive(Debug, Clone)]
pub struct Edition {
    fichier: PathBuf,
    config: Config,
}

impl Edition {
    /// Ouvre `jlvi.json` ; un fichier absent donne les réglages par défaut, avec pour racine son dossier (rien n'est
    /// écrit avant le premier changement).
    pub fn ouvrir(fichier: &Path) -> Result<Self, Echec> {
        let config = Config::charger_ou_defaut(fichier).map_err(Echec::erreur)?;
        Ok(Self {
            fichier: fichier.to_path_buf(),
            config,
        })
    }

    /// Chemin de `jlvi.json`.
    pub fn fichier(&self) -> &Path {
        &self.fichier
    }

    /// Réglages actuels.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Dossier des instantanés : `<racine>\instantanes-reglages`.
    pub fn dossier_instantanes(&self) -> PathBuf {
        self.config.racine.join(DOSSIER_INSTANTANES)
    }

    // ----- lecture ---------------------------------------------------------------------------------------------

    /// Chaque champ de `jlvi.json` avec sa valeur.
    pub fn lire_reglages(&self) -> Vec<Lecture> {
        CHAMPS_REGLAGES
            .iter()
            .map(|c| lecture_champ(Cible::Reglages, c, valeur_reglage(&self.config, c.cle)))
            .collect()
    }

    /// `jlvi.json` champ par champ, avec son chemin.
    pub fn fiche_reglages(&self) -> FicheReglages {
        FicheReglages {
            fichier: self.fichier.clone(),
            champs: self.lire_reglages(),
        }
    }

    /// Un champ de `jlvi.json` ; inconnu : [`GenreEchec::Inconnu`].
    pub fn lire_reglage(&self, cle: &str) -> Result<Lecture, Echec> {
        let champ = champ_reglage(cle).ok_or_else(|| reglage_inconnu(cle))?;
        Ok(lecture_champ(Cible::Reglages, champ, valeur_reglage(&self.config, cle)))
    }

    /// Profils de `<racine>\profils` (un dossier absent n'en contient aucun).
    pub fn profils(&self) -> Result<LectureProfils, Echec> {
        let dossier = self.config.dossier_profils();
        if !dossier.is_dir() {
            return Ok(LectureProfils::default());
        }
        profils::lire_dossier(&dossier, Some(&self.config.racine)).map_err(Echec::erreur)
    }

    /// Un profil, champ par champ puis variable par variable.
    pub fn fiche_profil(&self, nom: &str) -> Result<FicheProfil, Echec> {
        let (fichier, profil) = self.trouver_profil(nom)?;
        Ok(FicheProfil {
            nom: profil.nom.clone(),
            champs: CHAMPS_PROFIL
                .iter()
                .map(|c| lecture_champ(Cible::Profil, c, valeur_profil(&profil, c.cle)))
                .collect(),
            variables: profil
                .variables
                .iter()
                .filter_map(|(nom, _)| lecture_variable(&profil, nom).ok())
                .collect(),
            fichier,
        })
    }

    /// Le profil de ce nom (casse ignorée), lu et validé.
    pub fn lire_profil(&self, nom: &str) -> Result<Profil, Echec> {
        self.trouver_profil(nom).map(|(_, profil)| profil)
    }

    /// Un champ d'un profil, ou une variable (`variables.LARP_FRAME_RATE`, posée ou connue).
    pub fn lire_champ_profil(&self, nom: &str, cle: &str) -> Result<Lecture, Echec> {
        let (_, profil) = self.trouver_profil(nom)?;
        if let Some(variable) = cle.strip_prefix("variables.") {
            return lecture_variable(&profil, variable);
        }
        let champ = champ_profil(cle).ok_or_else(|| reglage_inconnu(cle))?;
        Ok(lecture_champ(Cible::Profil, champ, valeur_profil(&profil, cle)))
    }

    // ----- jlvi.json -------------------------------------------------------------------------------------------

    /// Donne une valeur à un champ de `jlvi.json`, après validation ; instantané puis écriture atomique.
    pub fn modifier_reglage(&mut self, cle: &str, saisie: &str, avance: bool) -> Result<CompteRendu, Echec> {
        self.changer_reglage(cle, Some(saisie), avance)
    }

    /// Remet un champ de `jlvi.json` à sa valeur par défaut (la racine : le dossier de `jlvi.json`).
    pub fn reglage_par_defaut(&mut self, cle: &str, avance: bool) -> Result<CompteRendu, Echec> {
        self.changer_reglage(cle, None, avance)
    }

    fn changer_reglage(&mut self, cle: &str, saisie: Option<&str>, avance: bool) -> Result<CompteRendu, Echec> {
        let champ = champ_reglage(cle).ok_or_else(|| reglage_inconnu(cle))?;
        verifier_permis(champ, avance)?;
        let valeur = match saisie {
            Some(saisie) => lire_saisie(champ, saisie)?,
            None => self.defaut_reglage(champ)?,
        };
        let mut nouvelle = self.config.clone();
        poser_reglage(&mut nouvelle, cle, valeur)?;
        let mut compte = CompteRendu {
            redemarrage: champ.redemarrage,
            ..CompteRendu::default()
        };
        if nouvelle == self.config {
            return Ok(compte);
        }
        nouvelle.valider(&self.fichier).map_err(Echec::refus)?;
        match cle {
            "racine" => {
                self.verifier_nouvelle_racine(&nouvelle)?;
                compte.avertissements.push(texte_avec(
                    "avertissement.racine_changee",
                    &[("dossier", &chemin_texte(&nouvelle.racine))],
                ));
            }
            "profil_par_defaut" => {
                if let Some(nom) = &nouvelle.profil_par_defaut {
                    let (_, profil) = self.trouver_profil(nom).map_err(|e| Echec {
                        genre: GenreEchec::Refus,
                        ..e
                    })?;
                    nouvelle.profil_par_defaut = Some(profil.nom);
                }
            }
            "dossiers_proteges" => {
                let apres = Self {
                    fichier: self.fichier.clone(),
                    config: nouvelle.clone(),
                };
                for profil in self.profils()?.profils {
                    if let Err(echec) = apres.verifier_destinations(&profil) {
                        compte.avertissements.push(texte_avec(
                            "avertissement.profil_refuse_au_lancement",
                            &[("profil", &profil.nom), ("raison", &echec.message)],
                        ));
                    }
                }
            }
            _ => {}
        }
        self.ecrire_config(nouvelle, &mut compte)?;
        Ok(compte)
    }

    fn defaut_reglage(&self, champ: &Champ) -> Result<Valeur, Echec> {
        if !champ.obligatoire {
            return Ok(Valeur::Absente);
        }
        match (champ.cle, champ.defaut) {
            ("racine", _) => Ok(Valeur::Texte(
                self.fichier.parent().map(chemin_texte).unwrap_or_default(),
            )),
            (_, Defaut::Aucun | Defaut::Calcule) => Err(sans_defaut(champ.cle)),
            (_, defaut) => Ok(defaut.valeur()),
        }
    }

    /// La racine est un dossier où JLVI écrit : jamais égale à un dossier protégé (vraies sauvegardes, sources des
    /// copies, dossier d'un jeu ou d'un paquet, dossier d'un autre lanceur) ni à l'intérieur, d'après les chemins
    /// finals. Elle peut en contenir un, puisque JLVI n'écrit que dans ses propres sous-dossiers. Chaque profil de la
    /// nouvelle racine doit encore pouvoir jouer.
    fn verifier_nouvelle_racine(&self, nouvelle: &Config) -> Result<(), Echec> {
        let apres = Self {
            fichier: self.fichier.clone(),
            config: nouvelle.clone(),
        };
        let mut connus = self.profils()?.profils;
        connus.extend(apres.profils()?.profils);
        self.proteges_connus(&connus)
            .verifier_racine(&texte("app.nom"), &nouvelle.racine, &SOUS_DOSSIERS_EDITION)
            .map_err(Echec::chemin)?;
        for profil in apres.profils()?.profils {
            apres.verifier_destinations(&profil)?;
        }
        Ok(())
    }

    fn ecrire_config(&mut self, nouvelle: Config, compte: &mut CompteRendu) -> Result<(), Echec> {
        if let Some(dossier) = self.fichier.parent().filter(|d| !d.as_os_str().is_empty()) {
            self.verifier_ecriture_jlvi(dossier, &[])?;
        }
        let fichier = self.fichier.clone();
        if let Some(instantane) = self.prendre_instantane(&fichier)? {
            compte.instantanes.push(instantane);
        }
        nouvelle.ecrire(&fichier).map_err(Echec::classer)?;
        compte.ecrits.push(fichier);
        self.config = nouvelle;
        Ok(())
    }

    // ----- profils ---------------------------------------------------------------------------------------------

    /// Donne une valeur à un champ d'un profil, ou à une variable (`variables.LARP_FRAME_RATE`). `nom` renomme le
    /// profil ([`Edition::renommer_profil`]).
    pub fn modifier_profil(&mut self, nom: &str, cle: &str, saisie: &str, avance: bool) -> Result<CompteRendu, Echec> {
        self.modifier_lot(nom, &[Changement::valeur(cle, saisie)], avance)
    }

    /// Remet un champ d'un profil à sa valeur par défaut ; une variable est retirée (ou remise à la valeur que JLVI
    /// lui impose).
    pub fn champ_profil_par_defaut(&mut self, nom: &str, cle: &str, avance: bool) -> Result<CompteRendu, Echec> {
        self.modifier_lot(nom, &[Changement::defaut(cle)], avance)
    }

    /// Applique plusieurs changements à un profil : chacun est contrôlé, puis le profil entier, puis il est écrit une
    /// seule fois (instantané, écriture atomique). Un seul refus, et rien n'est écrit.
    pub fn modifier_lot(&mut self, nom: &str, changements: &[Changement], avance: bool) -> Result<CompteRendu, Echec> {
        if let [
            Changement {
                cle,
                saisie: Some(nouveau),
            },
        ] = changements
            && cle == "nom"
        {
            return self.renommer_profil(nom, nouveau);
        }
        let (fichier, ancien) = self.trouver_profil(nom)?;
        let mut profil = ancien.clone();
        let mut compte = CompteRendu::default();
        let mut chemins = false;
        for changement in changements {
            let cle = changement.cle.as_str();
            if let Some(variable) = cle.strip_prefix("variables.") {
                changer_variable(&mut profil, variable, changement.saisie.as_deref(), avance)?;
                chemins |= variable_connue(variable).is_some_and(Variable::ecrit);
                compte.redemarrage = compte.redemarrage.max(Redemarrage::Partie);
                continue;
            }
            let champ = champ_profil(cle).ok_or_else(|| reglage_inconnu(cle))?;
            if champ.cle == "nom" {
                // Un renommage ne se mêle pas à d'autres changements : il déplace le fichier du profil.
                return Err(Echec::refus(
                    Erreur::nouvelle("refus.reglage_fixe").avec("champ", "nom"),
                ));
            }
            verifier_permis(champ, avance)?;
            let valeurs = match &changement.saisie {
                Some(saisie) => {
                    let valeur = lire_saisie(champ, saisie)?;
                    if champ.genre == Genre::Variables {
                        valider_variables_changees(&profil.variables, &valeur, avance)?;
                    }
                    vec![(champ.cle, valeur)]
                }
                None => defaut_profil(champ, &profil)?,
            };
            for (cle, valeur) in valeurs {
                poser_profil(&mut profil, cle, valeur)?;
            }
            chemins |= champ.touche_aux_chemins();
            compte.redemarrage = compte.redemarrage.max(champ.redemarrage);
        }
        if profil == ancien {
            return Ok(compte);
        }
        self.valider_profil(&profil, None, chemins)?;
        self.enregistrer_profil(Some(&fichier), &profil, &mut compte)?;
        // Une variable à risque que ce changement allume (`LARP_WEATHER_FIX=1`) : son avertissement, une fois.
        let deja = avertissements_risque(ancien.variables.iter().map(|(n, v)| (n.as_str(), v.as_str())));
        for avertissement in avertissements_risque(profil.variables.iter().map(|(n, v)| (n.as_str(), v.as_str()))) {
            if !deja.contains(&avertissement) {
                compte.avertissements.push(avertissement);
            }
        }
        if CHAMPS_DU_PAQUET_ENREGISTRE
            .iter()
            .any(|cle| valeur_profil(&profil, cle) != valeur_profil(&ancien, cle))
        {
            compte
                .avertissements
                .push(avertissement_paquet("avertissement.reenregistrer_paquet", &profil.nom));
        }
        // Touches propres au profil (page Touches) : JLVI tient `LARP_MNK_BINDINGS`, la valeur du profil est ignorée.
        let touches = touches::fichier_du_profil(&self.config.racine, &profil.nom);
        if profil.variable(touches::VARIABLE) != ancien.variable(touches::VARIABLE) && touches.is_file() {
            compte.avertissements.push(texte_avec(
                "touches.avertissement.variable_tenue",
                &[("profil", &profil.nom), ("fichier", &touches.display().to_string())],
            ));
        }
        // La couche lira les lettres par position : celles que « Adapter les lettres » avait échangées dans les touches
        // du profil sont remises comme sur un clavier QWERTY (jamais de double échange).
        if profil.variable(touches::VARIABLE_DISPOSITION) != ancien.variable(touches::VARIABLE_DISPOSITION) {
            let jeu = profil.dossier_jeu().ok();
            let proteges = gardes::proteges_des_donnees(&profil, &self.config, jeu.as_deref());
            let ecriture = touches::Ecriture {
                racine: &self.config.racine,
                profil: &profil,
                proteges: &proteges,
            };
            match touches::corriger_double_echange(&ecriture) {
                Ok(Some(corrige)) => compte.avertissements.push(corrige.message),
                Ok(None) => {}
                Err(echec) => compte.avertissements.push(echec.message),
            }
        }
        Ok(compte)
    }

    /// Crée un profil : paquet et source des sauvegardes donnés, le reste comme un profil créé par JLVI (copie
    /// `{racine}\donnees\{nom}`, cache `{racine}\cache\{nom}-<empreinte>`). L'empreinte manquante est relevée sur
    /// l'exe, en lecture seule. La copie des sauvegardes n'est pas créée : c'est l'import.
    pub fn creer_profil(&mut self, nouveau: &NouveauProfil) -> Result<CompteRendu, Echec> {
        self.verifier_nom_libre(&nouveau.nom, None)?;
        let saisie = |cle: &str, valeur: &str| -> Result<String, Echec> {
            let champ = champ_profil(cle).ok_or_else(|| Echec::interne(cle))?;
            match lire_saisie(champ, valeur)? {
                Valeur::Texte(t) => Ok(t),
                _ => Err(Echec::interne(cle)),
            }
        };
        let paquet = saisie("paquet.dossier", &nouveau.paquet)?;
        let exe = saisie("paquet.exe", nouveau.exe.as_deref().unwrap_or(EXE_PAR_DEFAUT))?;
        let famille = saisie("paquet.famille", nouveau.famille.as_deref().unwrap_or("larp"))?;
        let source = saisie("source_des_sauvegardes", &nouveau.source_des_sauvegardes)?;
        let libelle = saisie("libelle", nouveau.libelle.as_deref().unwrap_or(&nouveau.nom))?;
        let jeu = nouveau.jeu.as_deref().map(|jeu| saisie("jeu", jeu)).transpose()?;
        let (sha256_debut, sha256) = match nouveau.sha256.as_deref().map(str::to_ascii_lowercase) {
            Some(sha) if est_empreinte(&sha, 64) => (sha[..16].to_owned(), Some(sha)),
            Some(sha) if est_empreinte(&sha, 16) => (sha, None),
            Some(sha) => {
                return Err(valeur_refusee(
                    "paquet.sha256",
                    &sha,
                    attendu(&Genre::Empreinte { longueur: 64 }),
                ));
            }
            None => {
                let empreinte = empreinte_exe(&paquet, &exe)?;
                (empreinte.abregee(), Some(empreinte.complete()))
            }
        };
        let profil = Profil {
            nom: nouveau.nom.clone(),
            libelle,
            origine: Some(texte("parametres.origine.creation")),
            paquet: Paquet {
                dossier: paquet,
                exe,
                famille: Famille::depuis_nom(&famille).ok_or_else(|| Echec::interne("paquet.famille"))?,
                sha256_debut: sha256_debut.clone(),
                sha256,
                options_connues: None,
                dll_attendues: None,
            },
            jeu,
            donnees: DONNEES_PAR_DEFAUT.to_owned(),
            source_des_sauvegardes: source,
            dossiers_proteges: None,
            cache: cache_par_defaut(&sha256_debut),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: None,
            prefixe_journal: None,
            variables: VARIABLES_NOUVEAU_PROFIL
                .iter()
                .map(|(n, v)| ((*n).to_owned(), if nouveau.exe.as_deref() == Some("jlvi.exe") { v.replace(r"{paquet}\bin\", r"{paquet}\") } else { (*v).to_owned() }))
                .collect(),
            arguments: ARGUMENTS_PAR_DEFAUT.iter().map(|a| (*a).to_owned()).collect(),
            code_tiers: None,
            notes: None,
        };
        self.valider_profil(&profil, None, true)?;
        let mut compte = CompteRendu {
            redemarrage: Redemarrage::Aucun,
            ..CompteRendu::default()
        };
        self.enregistrer_profil(None, &profil, &mut compte)?;
        self.avertir_copie_absente(&profil, &mut compte);
        self.avertir_paquet_non_enregistre(&profil.nom, &mut compte);
        Ok(compte)
    }

    /// Crée `nouveau` comme copie de `nom`. Sa copie des sauvegardes est neuve (`{racine}\donnees\{nom}`, à importer)
    /// sauf si celle du modèle dépend déjà de son nom ; le cache reste le même, puisque l'exe est le même.
    pub fn dupliquer_profil(&mut self, nom: &str, nouveau: &str) -> Result<CompteRendu, Echec> {
        let (_, modele) = self.trouver_profil(nom)?;
        self.verifier_nom_libre(nouveau, None)?;
        let mut copie = modele.clone();
        copie.nom = nouveau.to_owned();
        copie.libelle = texte_avec("parametres.libelle_copie", &[("libelle", &modele.libelle)]);
        copie.origine = Some(texte_avec("parametres.origine.copie", &[("profil", &modele.nom)]));
        copie.prefixe_journal = None;
        if !copie.donnees.contains("{nom}") {
            copie.donnees = DONNEES_PAR_DEFAUT.to_owned();
        }
        self.valider_profil(&copie, None, true)?;
        let mut compte = CompteRendu::default();
        self.enregistrer_profil(None, &copie, &mut compte)?;
        self.avertir_copie_absente(&copie, &mut compte);
        self.avertir_paquet_non_enregistre(&copie.nom, &mut compte);
        Ok(compte)
    }

    /// Renomme un profil. Sa copie des sauvegardes et son cache ne bougent pas (`{nom}` y est remplacé par l'ancien
    /// nom) ; l'ancien fichier est mis de côté (il sert d'instantané) ; le profil par défaut suit.
    pub fn renommer_profil(&mut self, nom: &str, nouveau: &str) -> Result<CompteRendu, Echec> {
        let (fichier, ancien) = self.trouver_profil(nom)?;
        if nouveau == ancien.nom {
            return Ok(CompteRendu::default());
        }
        self.verifier_nom_libre(nouveau, Some(&ancien.nom))?;
        let mut profil = ancien.clone();
        profil.nom = nouveau.to_owned();
        profil.donnees = profil.donnees.replace("{nom}", &ancien.nom);
        profil.cache = profil.cache.replace("{nom}", &ancien.nom);
        if let Some(travail) = &mut profil.dossier_de_travail {
            *travail = travail.replace("{nom}", &ancien.nom);
        }
        self.valider_profil(&profil, Some(&ancien.nom), true)?;
        let mut compte = CompteRendu {
            redemarrage: Redemarrage::Partie,
            ..CompteRendu::default()
        };
        let mis_de_cote = self.mettre_de_cote(&fichier, MARQUE_RENOMME)?;
        if let Err(echec) = self.enregistrer_profil(None, &profil, &mut compte) {
            // Remise en place de l'ancien fichier, déplacé par nous à l'instant.
            let _ = fs::rename(&mis_de_cote, &fichier);
            return Err(echec);
        }
        compte.instantanes.push(mis_de_cote);
        self.renommer_enregistrement(&ancien.nom, &profil.nom, &mut compte);
        self.renommer_touches(&ancien.nom, &profil.nom, &mut compte);
        if self.est_profil_par_defaut(&ancien.nom) {
            let mut nouvelle = self.config.clone();
            nouvelle.profil_par_defaut = Some(profil.nom.clone());
            self.ecrire_config(nouvelle, &mut compte)?;
        }
        Ok(compte)
    }

    /// Supprime un profil de la liste : son fichier est mis de côté dans `instantanes-reglages`, sa copie des
    /// sauvegardes et son cache ne sont jamais touchés. Un profil invalide peut aussi être supprimé. S'il était le
    /// profil par défaut, `jlvi.json` n'en a plus.
    pub fn supprimer_profil(&mut self, nom: &str) -> Result<CompteRendu, Echec> {
        let fichier = self.fichier_du_profil(nom)?.ok_or_else(|| self.profil_inconnu(nom))?;
        let reel = profils::lire_profil(&fichier).map_or_else(|_| nom.to_owned(), |p| p.nom);
        let mut compte = CompteRendu::default();
        let mis_de_cote = self.mettre_de_cote(&fichier, MARQUE_SUPPRIME)?;
        compte.mis_de_cote.push(mis_de_cote);
        let enregistrement = binaires::fichier_enregistrement(&self.config.racine, &reel);
        if fs::symlink_metadata(&enregistrement).is_ok_and(|infos| infos.is_file()) {
            compte
                .mis_de_cote
                .push(self.mettre_de_cote(&enregistrement, MARQUE_ENREGISTREMENT_SUPPRIME)?);
        }
        // Les touches propres au profil (`touches\<NOM>.ini`) sont mises de côté, jamais effacées.
        match touches::mettre_de_cote(&self.config.racine, &self.proteges_connus(&[]), &reel) {
            Ok(Some(fichier)) => compte.mis_de_cote.push(fichier),
            Ok(None) => {}
            Err(echec) => compte.avertissements.push(echec.message),
        }
        if self.est_profil_par_defaut(&reel) {
            let mut nouvelle = self.config.clone();
            nouvelle.profil_par_defaut = None;
            self.ecrire_config(nouvelle, &mut compte)?;
        }
        Ok(compte)
    }

    // ----- export et import ------------------------------------------------------------------------------------

    /// Écrit dans `fichier` un export : `jlvi.json` et chaque profil valide (les profils refusés sont signalés).
    /// Un fichier existant n'est remplacé qu'avec `remplacer`, après un instantané.
    pub fn exporter(&self, fichier: &Path, remplacer: bool) -> Result<CompteRendu, Echec> {
        if !remplacer && fs::symlink_metadata(fichier).is_ok() {
            return Err(Echec::refus(
                Erreur::nouvelle("refus.export_existe").avec("fichier", config::affiche(fichier)),
            ));
        }
        let lecture = self.profils()?;
        self.verifier_ecriture_jlvi(fichier, &lecture.profils)?;
        let mut compte = CompteRendu::default();
        let texte = self.texte_export(&lecture.profils)?;
        if let Some(instantane) = self.prendre_instantane(fichier)? {
            compte.instantanes.push(instantane);
        }
        config::ecrire_atomique(fichier, texte.as_bytes()).map_err(Echec::erreur)?;
        compte.ecrits.push(fichier.to_path_buf());
        compte.nombre = lecture.profils.len();
        compte.avertissements = lecture.erreurs.iter().map(|(_, e)| e.texte()).collect();
        Ok(compte)
    }

    fn texte_export(&self, profils: &[Profil]) -> Result<String, Echec> {
        let reglages = config::analyser_json(&self.config.vers_json().map_err(Echec::erreur)?, &self.fichier)
            .map_err(Echec::erreur)?;
        let mut liste = Vec::new();
        for profil in profils {
            let texte = profil.vers_json().map_err(Echec::erreur)?;
            liste.push(config::analyser_json(&texte, Path::new(&profil.nom)).map_err(Echec::erreur)?);
        }
        Json::Objet(vec![
            ("format".to_owned(), Json::Nombre(FORMAT_EXPORT.into())),
            ("contenu".to_owned(), Json::texte(CONTENU_EXPORT)),
            ("version".to_owned(), Json::texte(crate::VERSION)),
            ("reglages".to_owned(), reglages),
            ("profils".to_owned(), Json::Liste(liste)),
        ])
        .vers_texte()
        .map_err(Echec::erreur)
    }

    /// Importe un export : `jlvi.json` est remplacé (la racine reste celle de ce PC) et chaque profil de l'export
    /// est ajouté ou remplacé ; les autres profils restent. Tout est validé avant la première écriture ; une écriture
    /// qui échoue en route défait les précédentes. Chaque ancienne version a son instantané.
    pub fn importer(&mut self, fichier: &Path, avance: bool) -> Result<CompteRendu, Echec> {
        let (nouvelle, importes) = self.valider_import(fichier, avance)?;
        let mut compte = CompteRendu {
            redemarrage: Redemarrage::Partie,
            nombre: importes.len(),
            ..CompteRendu::default()
        };
        let mut journal = Vec::new();
        if let Err(echec) = self.ecrire_import(nouvelle, &importes, &mut compte, &mut journal) {
            self.defaire(&journal);
            return Err(echec);
        }
        Ok(compte)
    }

    fn valider_import(&self, fichier: &Path, avance: bool) -> Result<(Config, Vec<Profil>), Echec> {
        let refus_import = |detail: String| {
            Echec::refus(
                Erreur::nouvelle("refus.import")
                    .avec("fichier", config::affiche(fichier))
                    .avec("detail", detail),
            )
        };
        let raison_import = |raison: Erreur| refus_import(raison.texte());
        let json = config::lire_fichier_json(fichier).map_err(|e| {
            if e.cle() == "erreur.lecture" {
                Echec::erreur(e)
            } else {
                raison_import(e)
            }
        })?;
        let objet = Objet::racine(&json).map_err(raison_import)?;
        objet
            .controler(&CHAMPS_EXPORT, &OBLIGATOIRES_EXPORT)
            .map_err(raison_import)?;
        let format = objet.entier("format").map_err(raison_import)?;
        let contenu = objet.texte("contenu").map_err(raison_import)?;
        if format != Some(FORMAT_EXPORT) || contenu != Some(CONTENU_EXPORT) {
            return Err(raison_import(Erreur::nouvelle("raison.pas_un_export")));
        }
        objet.texte("version").map_err(raison_import)?;
        let reglages = objet
            .objet("reglages")
            .map_err(raison_import)?
            .and_then(|_| objet.valeur("reglages"))
            .ok_or_else(|| raison_import(config::champ_manquant("reglages")))?;
        let texte_reglages = reglages.vers_texte().map_err(Echec::erreur)?;
        let mut nouvelle = Config::depuis_texte(&texte_reglages, fichier).map_err(raison_import)?;
        nouvelle.racine = self.config.racine.clone();
        nouvelle.valider(&self.fichier).map_err(raison_import)?;

        let Some(Json::Liste(elements)) = objet.valeur("profils") else {
            return Err(raison_import(
                Erreur::nouvelle("raison.type_liste").avec("champ", "profils"),
            ));
        };
        let dossier = self.config.dossier_profils();
        let mut importes: Vec<Profil> = Vec::new();
        for element in elements {
            let nom = match element {
                Json::Objet(champs) => champs
                    .iter()
                    .find(|(champ, _)| champ == "nom")
                    .and_then(|(_, valeur)| valeur.comme_texte())
                    .unwrap_or_default(),
                _ => "",
            };
            let chemin = dossier.join(format!("{}.json", nom.to_ascii_lowercase()));
            let texte = element.vers_texte().map_err(Echec::erreur)?;
            let profil = profils::lire_texte(&texte, &chemin).map_err(raison_import)?;
            if importes.iter().any(|p| p.nom.eq_ignore_ascii_case(&profil.nom)) {
                return Err(raison_import(
                    Erreur::nouvelle("raison.profil_double").avec("profil", profil.nom.as_str()),
                ));
            }
            for (nom, valeur) in &profil.variables {
                valider_variable(nom, valeur, avance).map_err(|e| refus_import(e.message))?;
            }
            importes.push(profil);
        }

        let apres = Self {
            fichier: self.fichier.clone(),
            config: nouvelle.clone(),
        };
        let mut tous: Vec<Profil> = self
            .profils()?
            .profils
            .into_iter()
            .filter(|p| !importes.iter().any(|i| i.nom.eq_ignore_ascii_case(&p.nom)))
            .collect();
        tous.extend(importes.iter().cloned());
        if let Some(conflit) = profils::verifier_copies_distinctes(&tous, Some(&nouvelle.racine))
            .into_iter()
            .next()
        {
            return Err(refus_import(conflit.texte()));
        }
        if let Some(defaut) = &nouvelle.profil_par_defaut {
            let Some(profil) = tous.iter().find(|p| p.nom.eq_ignore_ascii_case(defaut)) else {
                return Err(refus_import(self.profil_inconnu_parmi(defaut, &tous).message));
            };
            nouvelle.profil_par_defaut = Some(profil.nom.clone());
        }
        for profil in &importes {
            apres
                .verifier_destinations(profil)
                .map_err(|e| refus_import(e.message))?;
        }
        self.verifier_ecriture_jlvi(&dossier, &tous)?;
        self.verifier_ecriture_jlvi(&self.dossier_instantanes(), &tous)?;
        if let Some(parent) = self.fichier.parent().filter(|d| !d.as_os_str().is_empty()) {
            self.verifier_ecriture_jlvi(parent, &tous)?;
        }
        Ok((nouvelle, importes))
    }

    fn ecrire_import(
        &mut self,
        nouvelle: Config,
        importes: &[Profil],
        compte: &mut CompteRendu,
        journal: &mut Vec<(PathBuf, Option<Vec<u8>>)>,
    ) -> Result<(), Echec> {
        journal.push((self.fichier.clone(), lire_si_present(&self.fichier)?));
        self.ecrire_config(nouvelle, compte)?;
        let dossier = self.config.dossier_profils();
        fs::create_dir_all(&dossier).map_err(|e| Echec::erreur(config::erreur_ecriture(&dossier, &e)))?;
        for profil in importes {
            let mut avant = None;
            let cible = match self.fichier_du_profil(&profil.nom)? {
                Some(existant) => {
                    avant = profils::lire_profil(&existant).ok();
                    if let Some(instantane) = self.prendre_instantane(&existant)? {
                        compte.instantanes.push(instantane);
                    }
                    existant
                }
                None => dossier.join(format!("{}.json", profil.nom.to_ascii_lowercase())),
            };
            journal.push((cible.clone(), lire_si_present(&cible)?));
            let texte = profil.vers_json().map_err(Echec::erreur)?;
            config::ecrire_atomique(&cible, texte.as_bytes()).map_err(Echec::erreur)?;
            compte.ecrits.push(cible);
            // Le paquet d'un profil importé doit être enregistré sur ce PC, et de nouveau s'il a changé.
            let paquet_change = avant.as_ref().is_some_and(|avant| {
                CHAMPS_DU_PAQUET_ENREGISTRE
                    .iter()
                    .any(|cle| valeur_profil(avant, cle) != valeur_profil(profil, cle))
            });
            if paquet_change && binaires::fichier_enregistrement(&self.config.racine, &profil.nom).is_file() {
                compte
                    .avertissements
                    .push(avertissement_paquet("avertissement.reenregistrer_paquet", &profil.nom));
            } else {
                self.avertir_paquet_non_enregistre(&profil.nom, compte);
            }
        }
        Ok(())
    }

    /// Remet chaque fichier écrit par un import interrompu dans son état d'avant (au mieux).
    fn defaire(&mut self, journal: &[(PathBuf, Option<Vec<u8>>)]) {
        for (chemin, avant) in journal.iter().rev() {
            let _ = match avant {
                Some(contenu) => config::ecrire_atomique(chemin, contenu).map_err(|_| ()),
                // Fichier créé par cet import lui-même.
                None => fs::remove_file(chemin).map_err(|_| ()),
            };
        }
        if let Ok(config) = Config::charger_ou_defaut(&self.fichier) {
            self.config = config;
        }
    }

    // ----- outils ----------------------------------------------------------------------------------------------

    /// Fichier `<racine>\profils\<nom>.json` du profil, casse ignorée, s'il existe (valide ou non).
    fn fichier_du_profil(&self, nom: &str) -> Result<Option<PathBuf>, Echec> {
        let dossier = self.config.dossier_profils();
        let entrees = match fs::read_dir(&dossier) {
            Ok(entrees) => entrees,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Echec::erreur(config::erreur_lecture(&dossier, &e))),
        };
        for entree in entrees.flatten() {
            let chemin = entree.path();
            let est_json = chemin.extension().is_some_and(|x| x.eq_ignore_ascii_case("json"));
            let meme_nom = chemin
                .file_stem()
                .is_some_and(|tige| tige.to_string_lossy().eq_ignore_ascii_case(nom));
            if est_json && meme_nom && chemin.is_file() {
                return Ok(Some(chemin));
            }
        }
        Ok(None)
    }

    /// Le profil de ce nom, lu et validé ; inconnu : [`GenreEchec::Inconnu`] avec la liste des profils.
    fn trouver_profil(&self, nom: &str) -> Result<(PathBuf, Profil), Echec> {
        let fichier = self.fichier_du_profil(nom)?.ok_or_else(|| self.profil_inconnu(nom))?;
        let profil = profils::lire_profil(&fichier).map_err(Echec::classer)?;
        Ok((fichier, profil))
    }

    fn profil_inconnu(&self, nom: &str) -> Echec {
        let profils = self.profils().map(|l| l.profils).unwrap_or_default();
        self.profil_inconnu_parmi(nom, &profils)
    }

    fn profil_inconnu_parmi(&self, nom: &str, profils: &[Profil]) -> Echec {
        let noms: Vec<&str> = profils.iter().map(|p| p.nom.as_str()).collect();
        let liste = if noms.is_empty() {
            texte("commun.aucun")
        } else {
            noms.join(", ")
        };
        Echec::inconnu(
            Erreur::nouvelle("refus.profil_inconnu")
                .avec("profil", montrer(nom))
                .avec("liste", liste),
        )
    }

    /// Le nom est un nom court permis, et aucun autre fichier de profil ne le porte (casse ignorée).
    fn verifier_nom_libre(&self, nom: &str, sauf: Option<&str>) -> Result<(), Echec> {
        let champ = champ_profil("nom").ok_or_else(|| Echec::interne("nom"))?;
        lire_saisie(champ, nom)?;
        let meme_profil = sauf.is_some_and(|ancien| ancien.eq_ignore_ascii_case(nom));
        if !meme_profil && self.fichier_du_profil(nom)?.is_some() {
            return Err(Echec::refus(
                Erreur::nouvelle("refus.profil_existe").avec("profil", nom),
            ));
        }
        Ok(())
    }

    fn est_profil_par_defaut(&self, nom: &str) -> bool {
        self.config
            .profil_par_defaut
            .as_deref()
            .is_some_and(|defaut| defaut.eq_ignore_ascii_case(nom))
    }

    /// Avertit qu'un profil sans enregistrement de paquet (`paquets-enregistres\<NOM>.json`) ne pourra pas jouer avant
    /// `enregistrer-paquet`.
    fn avertir_paquet_non_enregistre(&self, nom: &str, compte: &mut CompteRendu) {
        if !binaires::fichier_enregistrement(&self.config.racine, nom).is_file() {
            compte
                .avertissements
                .push(avertissement_paquet("avertissement.enregistrer_paquet", nom));
        }
    }

    /// L'enregistrement du paquet suit le profil renommé : relu, réécrit sous le nouveau nom (écriture atomique), puis
    /// l'ancien fichier mis de côté. Un enregistrement orphelin qui portait déjà le nouveau nom est d'abord mis de côté.
    /// Un enregistrement illisible, ou une étape qui échoue, est laissé ou mis de côté, avec l'avertissement d'enregistrer
    /// de nouveau le paquet : le profil renommé reste juste, il ne pourra simplement pas jouer avant.
    fn renommer_enregistrement(&self, ancien: &str, nouveau: &str, compte: &mut CompteRendu) {
        let racine = &self.config.racine;
        let source = binaires::fichier_enregistrement(racine, ancien);
        if !fs::symlink_metadata(&source).is_ok_and(|infos| infos.is_file()) {
            return;
        }
        let cible = binaires::fichier_enregistrement(racine, nouveau);
        let meme_fichier = ancien.eq_ignore_ascii_case(nouveau);
        let resultat = (|| -> Result<(), Echec> {
            let Ok(mut enregistrement) = Enregistrement::charger(&source, ancien) else {
                compte
                    .mis_de_cote
                    .push(self.mettre_de_cote(&source, MARQUE_ENREGISTREMENT_RENOMME)?);
                return Err(Echec::interne("enregistrement illisible"));
            };
            self.verifier_ecriture_jlvi(&cible, &[])?;
            if meme_fichier {
                if let Some(instantane) = self.prendre_instantane(&source)? {
                    compte.instantanes.push(instantane);
                }
            } else if fs::symlink_metadata(&cible).is_ok() {
                compte
                    .mis_de_cote
                    .push(self.mettre_de_cote(&cible, MARQUE_ENREGISTREMENT_REMPLACE)?);
            }
            enregistrement.profil = nouveau.to_owned();
            enregistrement.enregistrer(&cible).map_err(Echec::classer)?;
            compte.ecrits.push(cible.clone());
            if !meme_fichier {
                compte
                    .mis_de_cote
                    .push(self.mettre_de_cote(&source, MARQUE_ENREGISTREMENT_RENOMME)?);
            }
            Ok(())
        })();
        if resultat.is_err() {
            compte
                .avertissements
                .push(avertissement_paquet("avertissement.reenregistrer_paquet", nouveau));
        }
    }

    /// Les touches propres au profil renommé (`touches\<NOM>.ini`, module `touches`) le suivent ; un fichier orphelin
    /// qui portait déjà le nouveau nom est mis de côté. Un échec ne défait pas le renommage : il est signalé.
    fn renommer_touches(&self, ancien: &str, nouveau: &str, compte: &mut CompteRendu) {
        match touches::suivre_renommage(&self.config.racine, &self.proteges_connus(&[]), ancien, nouveau) {
            Ok(Some(fichier)) => compte.ecrits.push(fichier),
            Ok(None) => {}
            Err(echec) => compte.avertissements.push(echec.message),
        }
    }

    fn avertir_copie_absente(&self, profil: &Profil, compte: &mut CompteRendu) {
        if !profil.chemin_donnees(&self.config.racine).is_dir() {
            compte
                .avertissements
                .push(texte_avec("avertissement.copie_a_importer", &[("profil", &profil.nom)]));
        }
    }

    /// Contrôles d'un profil avant de l'écrire : le profil entier, une copie des sauvegardes à lui seul (`ignorer` :
    /// l'ancien nom d'un profil renommé), puis, si un chemin a pu changer, ses chemins d'écriture.
    fn valider_profil(&self, profil: &Profil, ignorer: Option<&str>, chemins: bool) -> Result<(), Echec> {
        profil.valider().map_err(Echec::classer)?;
        let mut liste: Vec<Profil> = self
            .profils()?
            .profils
            .into_iter()
            .filter(|p| {
                !p.nom.eq_ignore_ascii_case(&profil.nom) && ignorer.is_none_or(|n| !p.nom.eq_ignore_ascii_case(n))
            })
            .collect();
        liste.push(profil.clone());
        if let Some(conflit) = profils::verifier_copies_distinctes(&liste, Some(&self.config.racine))
            .into_iter()
            .next()
        {
            return Err(Echec::refus(conflit));
        }
        if chemins {
            self.verifier_destinations(profil)?;
        }
        Ok(())
    }

    /// Les dossiers où la couche écrit pour ce profil (copie des sauvegardes, cache, dossier de travail, variables
    /// de chemin d'écriture) ne sont ni dans un dossier de jeu, ni dans de vraies sauvegardes, ni dans un dossier
    /// d'un autre lanceur : sur le texte, puis sur le chemin final ([`gardes::proteges_des_donnees`] et
    /// [`gardes::proteges_du_cache`], avec en plus le dossier du jeu de chaque profil connu). La copie et les variables
    /// de chemin d'écriture ne sont pas non plus dans le paquet.
    fn verifier_destinations(&self, profil: &Profil) -> Result<(), Echec> {
        let racine = self.config.racine.as_path();
        let jeu = profil.dossier_jeu().ok();
        profil
            .verifier_isolement(Some(racine), jeu.as_deref(), &self.config.dossiers_proteges)
            .map_err(Echec::classer)?;
        let mut pour_donnees = gardes::proteges_des_donnees(profil, &self.config, jeu.as_deref());
        let mut pour_cache = gardes::proteges_du_cache(profil, &self.config, jeu.as_deref());
        for autre in self.jeux_connus() {
            pour_donnees.ajouter(GenreProtege::Jeu, autre.clone());
            pour_cache.ajouter(GenreProtege::Jeu, autre);
        }
        pour_donnees
            .verifier_destination(&profil.nom, &profil.chemin_donnees(racine))
            .map_err(Echec::chemin)?;
        pour_cache
            .verifier_destination(&profil.nom, &profil.chemin_cache(racine))
            .map_err(Echec::chemin)?;
        pour_cache
            .verifier_destination(&profil.nom, &profil.chemin_travail(racine))
            .map_err(Echec::chemin)?;
        let jeu_pour_jetons = jeu.unwrap_or_default();
        for (nom, valeur) in &profil.variables {
            if !variable_connue(nom).is_some_and(Variable::ecrit) {
                continue;
            }
            if valeur.contains("{jeu}") {
                return Err(valeur_refusee(
                    &format!("variables.{nom}"),
                    valeur,
                    Erreur::nouvelle("raison.ecriture_dans_le_jeu"),
                ));
            }
            // Un chemin d'écriture d'une variable (captures, touches, journaux) n'est pas non plus dans un paquet :
            // ses exe et DLL sont vérifiés avant chaque partie.
            let chemin = PathBuf::from(profil.developper(valeur, racine, &jeu_pour_jetons));
            pour_donnees
                .verifier_destination(&profil.nom, &chemin)
                .map_err(Echec::chemin)?;
        }
        Ok(())
    }

    /// Dossier du jeu de chaque profil valide (champ `jeu`, sinon `game-dir.txt` du paquet, lu seulement).
    fn jeux_connus(&self) -> Vec<PathBuf> {
        self.profils()
            .map(|l| l.profils)
            .unwrap_or_default()
            .iter()
            .filter_map(|p| p.dossier_jeu().ok())
            .collect()
    }

    /// Tous les dossiers protégés connus : autres lanceurs, dossiers protégés communs, et pour chaque profil valide
    /// (et ceux de `en_plus`) ses dossiers protégés, son jeu et son paquet.
    fn proteges_connus(&self, en_plus: &[Profil]) -> ListeProtegee {
        let mut liste = ListeProtegee::avec_autres_lanceurs();
        for protege in &self.config.dossiers_proteges {
            liste.ajouter(GenreProtege::Sauvegardes, protege.clone());
        }
        let lus = self.profils().map(|l| l.profils).unwrap_or_default();
        for profil in lus.iter().chain(en_plus) {
            for protege in profil.proteges() {
                liste.ajouter(GenreProtege::Sauvegardes, protege);
            }
            if let Ok(jeu) = profil.dossier_jeu() {
                liste.ajouter(GenreProtege::Jeu, jeu);
            }
            liste.ajouter(GenreProtege::Paquet, PathBuf::from(&profil.paquet.dossier));
        }
        liste
    }

    /// Un chemin où JLVI écrit lui-même (dossier des profils, des instantanés, de `jlvi.json`, fichier exporté) n'est
    /// dans aucun dossier protégé connu, d'après son chemin final.
    ///
    /// Avant, la racine et les [`SOUS_DOSSIERS_EDITION`] sont vérifiés comme partout ailleurs dans le lanceur
    /// ([`ListeProtegee::verifier_racine`]) : racine ni égale à un dossier protégé ni dedans, sous-dossiers ni liens ni
    /// jonctions.
    fn verifier_ecriture_jlvi(&self, chemin: &Path, en_plus: &[Profil]) -> Result<(), Echec> {
        let liste = self.proteges_connus(en_plus);
        let nom = texte("app.nom");
        liste
            .verifier_racine(&nom, &self.config.racine, &SOUS_DOSSIERS_EDITION)
            .map_err(Echec::chemin)?;
        liste
            .verifier_destination(&nom, chemin)
            .map(|_| ())
            .map_err(Echec::chemin)
    }

    /// Écrit le profil dans `<racine>\profils` (instantané de l'ancien fichier, écriture atomique).
    fn enregistrer_profil(
        &self,
        fichier_existant: Option<&Path>,
        profil: &Profil,
        compte: &mut CompteRendu,
    ) -> Result<(), Echec> {
        let dossier = self.config.dossier_profils();
        self.verifier_ecriture_jlvi(&dossier, std::slice::from_ref(profil))?;
        if let Some(fichier) = fichier_existant
            && let Some(instantane) = self.prendre_instantane(fichier)?
        {
            compte.instantanes.push(instantane);
        }
        let ecrit = profils::ecrire_profil(&dossier, profil, Some(&self.config.racine)).map_err(Echec::classer)?;
        compte.ecrits.push(ecrit);
        Ok(())
    }

    /// Copie l'ancienne version de `fichier` dans le dossier des instantanés ; rien si le fichier n'existe pas.
    fn prendre_instantane(&self, fichier: &Path) -> Result<Option<PathBuf>, Echec> {
        let Some(contenu) = lire_si_present(fichier)? else {
            return Ok(None);
        };
        let dossier = self.preparer_instantanes()?;
        let nom = nom_de_fichier(fichier);
        let cible = nom_libre(&dossier, &nom);
        config::ecrire_atomique(&cible, &contenu).map_err(Echec::erreur)?;
        elaguer_instantanes(&dossier, &nom);
        Ok(Some(cible))
    }

    /// Déplace le fichier d'un profil dans le dossier des instantanés (même disque : un simple renommage ; sinon
    /// copie atomique puis retrait de l'original).
    fn mettre_de_cote(&self, fichier: &Path, marque: &str) -> Result<PathBuf, Echec> {
        let dossier = self.preparer_instantanes()?;
        let nom = format!("{marque}{}", nom_de_fichier(fichier));
        let cible = nom_libre(&dossier, &nom);
        if fs::rename(fichier, &cible).is_err() {
            let contenu = fs::read(fichier).map_err(|e| Echec::erreur(config::erreur_lecture(fichier, &e)))?;
            config::ecrire_atomique(&cible, &contenu).map_err(Echec::erreur)?;
            fs::remove_file(fichier).map_err(|e| Echec::erreur(config::erreur_ecriture(fichier, &e)))?;
        }
        elaguer_instantanes(&dossier, &nom);
        Ok(cible)
    }

    fn preparer_instantanes(&self) -> Result<PathBuf, Echec> {
        let dossier = self.dossier_instantanes();
        self.verifier_ecriture_jlvi(&dossier, &[])?;
        fs::create_dir_all(&dossier).map_err(|e| Echec::erreur(config::erreur_ecriture(&dossier, &e)))?;
        Ok(dossier)
    }
}

/// Un champ avancé ne change qu'en mode avancé ; `format` ne change jamais.
fn verifier_permis(champ: &Champ, avance: bool) -> Result<(), Echec> {
    if !champ.modifiable {
        return Err(Echec::refus(
            Erreur::nouvelle("refus.reglage_fixe").avec("champ", champ.cle),
        ));
    }
    if champ.avance && !avance {
        return Err(Echec::refus(
            Erreur::nouvelle("refus.reglage_avance").avec("champ", champ.cle),
        ));
    }
    Ok(())
}

/// Avertissement sur l'enregistrement du paquet d'un profil (`avertissement.enregistrer_paquet` ou
/// `avertissement.reenregistrer_paquet`).
fn avertissement_paquet(cle: &str, profil: &str) -> String {
    texte_avec(cle, &[("profil", profil)])
}

fn sans_defaut(cle: &str) -> Echec {
    Echec::refus(Erreur::nouvelle("refus.reglage_sans_defaut").avec("champ", cle))
}

fn cache_par_defaut(sha256_debut: &str) -> String {
    format!(r"{{racine}}\cache\{{nom}}-{sha256_debut}")
}

/// Empreinte de l'exe du paquet, relevée en lecture seule ; un exe illisible donne `refus.exe_absent`.
fn empreinte_exe(paquet: &str, exe: &str) -> Result<Empreinte, Echec> {
    let chemin = Path::new(paquet).join(exe);
    empreintes::empreinte_fichier(&chemin)
        .map_err(|_| Echec::refus(Erreur::nouvelle("refus.exe_absent").avec("exe", config::affiche(&chemin))))
}

/// Valeurs par défaut d'un champ de profil : un champ facultatif est retiré ; le début de l'empreinte est relevé
/// sur l'exe, avec l'empreinte complète.
fn defaut_profil(champ: &Champ, profil: &Profil) -> Result<Vec<(&'static str, Valeur)>, Echec> {
    if !champ.obligatoire {
        return Ok(vec![(champ.cle, Valeur::Absente)]);
    }
    match (champ.cle, champ.defaut) {
        ("libelle", _) => Ok(vec![("libelle", Valeur::Texte(profil.nom.clone()))]),
        ("paquet.sha256_debut", _) => {
            let empreinte = empreinte_exe(&profil.paquet.dossier, &profil.paquet.exe)?;
            Ok(vec![
                ("paquet.sha256_debut", Valeur::Texte(empreinte.abregee())),
                ("paquet.sha256", Valeur::Texte(empreinte.complete())),
            ])
        }
        ("cache", _) => Ok(vec![(
            "cache",
            Valeur::Texte(cache_par_defaut(&profil.paquet.sha256_debut)),
        )]),
        (cle, Defaut::Aucun | Defaut::Calcule) => Err(sans_defaut(cle)),
        (cle, defaut) => Ok(vec![(cle, defaut.valeur())]),
    }
}

/// Pose, change ou retire (saisie absente) une variable du profil. Retirer une variable ne demande jamais le mode
/// avancé ; une variable tenue par JLVI reprend la valeur qu'il lui impose.
fn changer_variable(profil: &mut Profil, nom: &str, saisie: Option<&str>, avance: bool) -> Result<(), Echec> {
    match saisie {
        Some(valeur) => {
            valider_variable(nom, valeur, avance)?;
            // Une échelle nommée est écrite en nombre : la couche ne lit que lui.
            let valeur = valeur_pour_la_couche(nom, valeur);
            let valeur = valeur.as_str();
            match profil.variables.iter_mut().find(|(n, _)| n == nom) {
                Some((_, ancienne)) => valeur.clone_into(ancienne),
                None => profil.variables.push((nom.to_owned(), valeur.to_owned())),
            }
        }
        None => {
            if !est_nom_de_variable(nom) {
                return Err(Echec::refus(
                    Erreur::nouvelle("refus.nom_de_variable").avec("variable", montrer(nom)),
                ));
            }
            match variable_connue(nom).map(|v| v.genre) {
                Some(Genre::Imposee { valeur }) => match profil.variables.iter_mut().find(|(n, _)| n == nom) {
                    Some((_, ancienne)) => valeur.clone_into(ancienne),
                    None => profil.variables.push((nom.to_owned(), valeur.to_owned())),
                },
                _ => profil.variables.retain(|(n, _)| n != nom),
            }
        }
    }
    Ok(())
}

fn lire_si_present(fichier: &Path) -> Result<Option<Vec<u8>>, Echec> {
    match fs::read(fichier) {
        Ok(contenu) => Ok(Some(contenu)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Echec::erreur(config::erreur_lecture(fichier, &e))),
    }
}

fn nom_de_fichier(fichier: &Path) -> String {
    fichier
        .file_name()
        .map_or_else(|| "sans-nom".to_owned(), |n| n.to_string_lossy().into_owned())
}

/// Découpe le nom d'un instantané créé par JLVI, `<AAAAMMJJ>-<HHMMSS>-<rang>-<fichier>` ([`nom_libre`]), en son
/// horodatage, son rang et le fichier dont il garde une version (`jlvi.json`, `g7.json`, `supprime-g7.json`…).
fn lire_nom_instantane(nom: &str) -> Option<(&str, u32, &str)> {
    let chiffres = |texte: &str| !texte.is_empty() && texte.bytes().all(|b| b.is_ascii_digit());
    let (date, reste) = nom.split_at_checked(8)?;
    let (heure, reste) = reste.strip_prefix('-')?.split_at_checked(6)?;
    let (rang, fichier) = reste.strip_prefix('-')?.split_once('-')?;
    if !chiffres(date) || !chiffres(heure) || !chiffres(rang) || rang.len() < 3 || fichier.is_empty() {
        return None;
    }
    Some((&nom[..15], rang.parse().ok()?, fichier))
}

/// Garde les [`INSTANTANES_GARDES_PAR_FICHIER`] instantanés les plus récents de `fichier` dans le dossier des
/// instantanés, et retire les plus anciens. Seuls sont comptés et retirés les fichiers ordinaires de ce dossier même
/// (aucun sous-dossier, aucun lien) dont le nom est celui d'un instantané créé par JLVI pour ce fichier ; rien d'autre
/// n'est jamais touché. Un retrait impossible est laissé pour la prochaine fois. Rend les instantanés retirés.
pub fn elaguer_instantanes(dossier: &Path, fichier: &str) -> Vec<PathBuf> {
    elaguer_au_dela(dossier, fichier, INSTANTANES_GARDES_PAR_FICHIER)
}

/// Comme [`elaguer_instantanes`], en gardant les `gardes` plus récents (fichiers lus de la synchro F10).
pub(crate) fn elaguer_au_dela(dossier: &Path, fichier: &str, gardes: usize) -> Vec<PathBuf> {
    let Ok(entrees) = fs::read_dir(dossier) else {
        return Vec::new();
    };
    let mut instantanes: Vec<((String, u32), PathBuf)> = entrees
        .flatten()
        .filter_map(|entree| {
            let nom = entree.file_name().to_str()?.to_owned();
            let (horodatage, rang, de) = lire_nom_instantane(&nom)?;
            let ordinaire = fs::symlink_metadata(entree.path()).ok()?.file_type().is_file();
            (de == fichier && ordinaire).then(|| ((horodatage.to_owned(), rang), entree.path()))
        })
        .collect();
    instantanes.sort();
    let en_trop = instantanes.len().saturating_sub(gardes);
    instantanes
        .into_iter()
        .take(en_trop)
        .filter_map(|(_, chemin)| fs::remove_file(&chemin).is_ok().then_some(chemin))
        .collect()
}

/// `<AAAAMMJJ-HHMMSS>-<rang>-<nom>` libre dans le dossier : les instantanés se rangent dans l'ordre où ils sont pris.
pub(crate) fn nom_libre(dossier: &Path, nom: &str) -> PathBuf {
    let horodatage = Horodatage::maintenant().pour_nom_de_fichier();
    let mut rang = 1u32;
    loop {
        let chemin = dossier.join(format!("{horodatage}-{rang:03}-{nom}"));
        if fs::symlink_metadata(&chemin).is_err() {
            return chemin;
        }
        rang += 1;
    }
}

#[cfg(test)]
mod tests;
