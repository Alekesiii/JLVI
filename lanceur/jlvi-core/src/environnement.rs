//! Environnement, arguments et dossier de travail d'un lancement (tâche T15, règles S5, S6 et S12).
//!
//! [`construire`] est une fonction pure : profil + contexte → [`Lancement`] (variables, environnement complet,
//! arguments, dossier de travail, exe), ou un [`Refus`] en français. Elle ne lit ni le disque ni l'environnement du
//! processus : l'appelant lui donne la racine de JLVI, la première ligne de `game-dir.txt` (voir [`lire_game_dir`]),
//! les réglages demandés en plus du profil et l'environnement hérité.
//!
//! Règles appliquées (cahier des charges, par. 3 et annexe B ; `exemples\profils\FORMAT.md`) :
//! - toute variable héritée dont le nom commence par `LARP_`, `VICTORY_` ou `MINIVI_` est effacée, casse ignorée
//!   comme le fait Windows ;
//! - les variables du profil sont posées dans l'ordre du fichier, jetons remplacés, et passées telles quelles (S12) ;
//! - `LARP_DATA_DIR` et `LARP_CACHE_DIR` valent toujours les chemins explicites de `donnees` et `cache` : une autre
//!   valeur dans le profil est refusée, une absence est complétée (S6) ;
//! - `LARP_NO_MODS=1` est toujours posée ; les variables de code tiers ([`VARIABLES_CODE_TIERS`]) sont refusées,
//!   sauf si le profil a `code_tiers`, et sont alors listées dans [`Lancement::code_tiers`] (S5) ; il en va de même
//!   des chemins de code ([`VARIABLES_CHEMIN_DE_CODE`] : DLSS, FSR, Streamline) qui ne mènent pas dans le dossier du
//!   paquet, comparés par leur chemin final quand l'appelant le donne ([`Contexte::dans_le_paquet`]) ;
//! - `LARP_ULTRAWIDE=0` est ajoutée pour les familles de base vodka (`vodka`, `jlvi`) si le profil ne la pose pas ;
//! - un réglage demandé en plus du profil (préréglage, interface, ligne de commande) ne passe que s'il figure dans
//!   `paquet.options_connues` ; une variable tenue par les règles de JLVI ne peut pas être changée ainsi.
//!
//! `LARP_MNK_BINDINGS` : si le profil a ses touches propres dans JLVI (`<racine>\touches\<PROFIL>.ini`, module
//! `touches`), l'appelant donne leur chemin final ([`Contexte::touches`]) et JLVI tient la variable : elle pointe vers
//! ce fichier, et une valeur du profil est remplacée. Sinon, elle n'est posée que si le profil la demande, et
//! seulement sous `donnees` : le test doré exige que G7 donne les variables de `jouer-g7-keep.ps1` avec pour seul
//! ajout `LARP_NO_MODS=1` (voir FORMAT.md).
//!
//! Les contrôles qui demandent le disque (chemin final, dossiers protégés, chemin réseau) restent à `chemins.rs` et
//! `gardes.rs`. **Pour jouer, la couche reçoit les chemins finals que les gardes ont vérifiés** (revue de sécurité,
//! point I1) : l'appelant les donne dans [`Contexte::finals`], et ils remplacent alors les chemins du profil dans
//! `LARP_DATA_DIR`, `LARP_CACHE_DIR`, le dossier de travail et les jetons `{paquet}`, `{donnees}` et `{cache}`. Les
//! chemins du profil, jetons remplacés, restent dans [`Lancement::du_profil`].

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::PathBuf;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};

use crate::edition;
use crate::fonctions_couche::FonctionsCouche;
use crate::textes;

/// Préfixes des familles de variables effacées de l'environnement hérité (annexe B), casse ignorée.
pub const PREFIXES_EFFACES: [&str; 3] = ["LARP_", "VICTORY_", "MINIVI_"];

/// Variables qui chargent du code tiers (S5) : refusées sauf si le profil a `code_tiers`.
pub const VARIABLES_CODE_TIERS: [&str; 6] = [
    "LARP_MODS_DIR",
    "LARP_MFG_UNLOCKER",
    "LARP_DLSS_INT8",
    "LARP_DLSS_INT8_DIR",
    "LARP_WEATHER_FIX",
    // Liste de script hooks (lanceur 0.4.0) : posée par JLVI depuis la page Mods ; écrite à la main dans un profil,
    // c'est du code tiers.
    "LARP_SCRIPT_HOOKS",
];

/// Variables qui désignent un dossier de DLL chargées par la couche (S5, revue de sécurité, point I3) : du code tiers,
/// sauf si leur chemin mène dans le dossier du paquet, dont les exe et DLL sont enregistrés et vérifiés.
pub const VARIABLES_CHEMIN_DE_CODE: [&str; 3] = ["LARP_DLSS_PATH", "LARP_FSR_PATH", "LARP_STREAMLINE_DIR"];

const DATA_DIR: &str = "LARP_DATA_DIR";
const CACHE_DIR: &str = "LARP_CACHE_DIR";
const NO_MODS: &str = "LARP_NO_MODS";
const MNK_BINDINGS: &str = "LARP_MNK_BINDINGS";
const ULTRAWIDE: &str = "LARP_ULTRAWIDE";
/// Champ de vision de la couche JLVI : `0` laisse le jeu sans crochet.
const FOV: &str = "LARP_FOV";
/// Synchro du menu F10 vers JLVI, et le fichier où la couche l'écrit (module `synchro_f10`).
const SYNCHRO: &str = "LARP_LAUNCHER_SYNC";
const CHEMIN_SYNCHRO: &str = "LARP_F10_SYNC_PATH";
/// Captures F12 : jamais dans le dossier du jeu ni dans le paquet.
const CAPTURES: &str = "LARP_SCREENSHOT_DIR";
/// Mode diagnostic de la couche (lanceur 0.4.0) : journal détaillé, plantages et minidumps dans le dossier du profil.
const DIAGNOSTIC: &str = "LARP_DIAGNOSTIC";
const JOURNAL_PLANTAGES: &str = "LARP_CRASH_LOG";
const MINIDUMPS: &str = "LARP_CRASH_DUMP_DIR";
/// Nom du journal des plantages dans le dossier de diagnostic du profil.
pub const NOM_JOURNAL_PLANTAGES: &str = "crashes.log";
/// Script hooks activés dans la page Mods (module `mods`).
const SCRIPT_HOOKS: &str = "LARP_SCRIPT_HOOKS";

/// Variables tenues par les règles de JLVI : un réglage demandé en plus du profil ne peut pas les changer.
const RESERVEES: [&str; 6] = [DATA_DIR, CACHE_DIR, NO_MODS, MNK_BINDINGS, SYNCHRO, CHEMIN_SYNCHRO];

/// Familles de paquets connues (FORMAT.md, champ `paquet.famille`).
const FAMILLES: [&str; 4] = ["larp", "vodka", "jlvi", "minixs"];

/// Familles de base vodka, qui reçoivent `LARP_ULTRAWIDE=0` (annexe B).
const FAMILLES_BASE_VODKA: [&str; 2] = ["vodka", "jlvi"];

/// Vue d'un profil limitée à ce que demande un lancement (champs de `exemples\profils\FORMAT.md`).
///
/// Elle se lit directement depuis le JSON d'un profil ; les autres champs sont ignorés ici. La validation complète
/// du profil (champs inconnus, empreinte, dossiers protégés…) est celle de `profils.rs` (T12). Les chemins restent
/// des textes, pour que les jetons et la citation suivent exactement le profil.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProfilLancement {
    /// Identifiant court, utilisé dans `{nom}` et `{travail}`.
    pub nom: String,
    /// Paquet de la couche.
    pub paquet: PaquetLancement,
    /// Dossier du jeu ; absent, c'est la première ligne de `game-dir.txt` du paquet ([`Contexte::jeu_lu`]).
    #[serde(default)]
    pub jeu: Option<String>,
    /// Copie des sauvegardes, qui devient `LARP_DATA_DIR`.
    pub donnees: String,
    /// Cache des shaders, qui devient `LARP_CACHE_DIR`.
    pub cache: String,
    /// Dossier courant du processus ; absent, `{travail}`.
    #[serde(default)]
    pub dossier_de_travail: Option<String>,
    /// Variables du profil, dans l'ordre du fichier.
    #[serde(deserialize_with = "variables_dans_l_ordre")]
    pub variables: Vec<(String, String)>,
    /// Arguments de l'exe, un par élément, sans guillemets.
    pub arguments: Vec<String>,
    /// Autorise les variables de code tiers (S5).
    #[serde(default)]
    pub code_tiers: bool,
}

/// Champs du paquet utiles au lancement.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PaquetLancement {
    /// Dossier du paquet (`{paquet}`).
    pub dossier: String,
    /// Exe de la couche, relatif au paquet.
    pub exe: String,
    /// `larp`, `vodka`, `jlvi` ou `minixs`.
    pub famille: String,
    /// Variables (`LARP_…`) et options (`--…`) que le paquet accepte en plus du profil.
    #[serde(default)]
    pub options_connues: Vec<String>,
}

/// Chemins finals vérifiés par les gardes, donnés à la couche à la place de ceux du profil (revue de sécurité, point
/// I1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheminsFinals<'a> {
    /// Chemin final du dossier du paquet (`{paquet}`, et l'exe).
    pub paquet: &'a str,
    /// Chemin final de la copie des sauvegardes (`LARP_DATA_DIR`, `{donnees}`).
    pub donnees: &'a str,
    /// Chemin final du cache (`LARP_CACHE_DIR`, `{cache}`).
    pub cache: &'a str,
    /// Chemin final du dossier de travail.
    pub travail: &'a str,
}

/// Les trois dossiers du profil, jetons remplacés, tels qu'écrits dans le profil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossiersDuProfil {
    pub donnees: PathBuf,
    pub cache: PathBuf,
    pub travail: PathBuf,
}

/// Ce que l'appelant fournit en plus du profil. Rien n'y est lu sur le disque.
#[derive(Clone, Copy, Default)]
pub struct Contexte<'a> {
    /// Racine des données de JLVI (`{racine}`), par exemple `D:\JLVI`.
    pub racine: &'a str,
    /// Première ligne de `game-dir.txt` du paquet, lue par l'appelant ; sert si le profil n'a pas de champ `jeu`.
    pub jeu_lu: Option<&'a str>,
    /// Réglages demandés en plus du profil (préréglage, interface) : `(variable ou option, valeur)`. Chacun doit
    /// figurer dans `paquet.options_connues`. Une option `--…` prend toujours une valeur.
    pub reglages: &'a [(String, String)],
    /// Environnement hérité, par exemple `std::env::vars_os().collect()`.
    pub herite: &'a [(OsString, OsString)],
    /// Chemins finals vérifiés par les gardes ; `None` : les chemins du profil, jetons remplacés.
    pub finals: Option<CheminsFinals<'a>>,
    /// Dit si une valeur de [`VARIABLES_CHEMIN_DE_CODE`] mène dans le dossier du paquet, par son chemin final (lu par
    /// l'appelant) ; `None` : comparaison du texte, sans `..`.
    pub dans_le_paquet: Option<&'a dyn Fn(&str) -> bool>,
    /// Chemin final du fichier des touches du profil (`<racine>\touches\<PROFIL>.ini`), donné seulement s'il existe
    /// (module `touches`) : `LARP_MNK_BINDINGS` pointe alors vers lui, tenue par JLVI.
    pub touches: Option<&'a str>,
    /// Fonctions que l'exe de la couche sait lire ([`crate::fonctions_couche::relever`]) : JLVI ne pose `LARP_FOV=0`,
    /// `LARP_LAUNCHER_SYNC=1` et `LARP_F10_SYNC_PATH` qu'à une couche qui les lit. Par défaut, aucune.
    pub fonctions: FonctionsCouche,
    /// Mode diagnostic (`mode_diagnostic` de `jlvi.json`, éteint par défaut) : dossier absolu du profil où la couche
    /// écrit son journal des plantages (`LARP_CRASH_LOG`) et ses minidumps (`LARP_CRASH_DUMP_DIR`). JLVI pose aussi
    /// `LARP_DIAGNOSTIC=1`. Chaque variable n'est posée qu'à une couche qui la lit.
    pub diagnostic: Option<&'a str>,
    /// Script hooks activés dans la page Mods (module `mods`) : chemins finals, posés dans `LARP_SCRIPT_HOOKS` (séparés
    /// par `;`) pour une couche qui la lit. Vide : la variable n'est pas posée et rien n'est chargé.
    pub script_hooks: &'a [String],
}

impl fmt::Debug for Contexte<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Contexte")
            .field("racine", &self.racine)
            .field("jeu_lu", &self.jeu_lu)
            .field("reglages", &self.reglages)
            .field("herite", &self.herite.len())
            .field("finals", &self.finals)
            .field("dans_le_paquet", &self.dans_le_paquet.is_some())
            .field("touches", &self.touches)
            .field("fonctions", &self.fonctions)
            .field("diagnostic", &self.diagnostic)
            .field("script_hooks", &self.script_hooks)
            .finish()
    }
}

/// Qui a demandé une variable posée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origine {
    /// Le champ `variables` du profil.
    Profil,
    /// Un réglage demandé en plus du profil ([`Contexte::reglages`]).
    Reglage,
    /// Les règles de JLVI (S5, S6, annexe B) : l'essai à blanc les montre sous « ajouts de JLVI ».
    Jlvi,
}

/// Une variable posée pour le processus de la couche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    /// Nom, en majuscules.
    pub nom: String,
    /// Valeur, jetons remplacés, passée telle quelle.
    pub valeur: String,
    /// Origine de la variable.
    pub origine: Origine,
}

/// Tout ce qu'il faut pour lancer la couche, sans rien avoir lancé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lancement {
    /// Exe de la couche : `paquet.dossier` joint à `paquet.exe`.
    pub exe: PathBuf,
    /// Variables posées par JLVI, dans l'ordre : profil (réglages remplacés sur place), réglages ajoutés, ajouts de
    /// JLVI.
    pub variables: Vec<Variable>,
    /// Noms des variables héritées effacées (familles de [`PREFIXES_EFFACES`]).
    pub effacees: Vec<OsString>,
    /// Environnement complet du processus : l'hérité sans ces familles, puis [`Lancement::variables`]. À donner
    /// après `env_clear()`.
    pub environnement: Vec<(OsString, OsString)>,
    /// Arguments de l'exe, un par élément, sans guillemets.
    pub arguments: Vec<String>,
    /// Dossier courant du processus : le chemin final vérifié s'il est donné ([`Contexte::finals`]).
    pub dossier_de_travail: PathBuf,
    /// Dossier du jeu résolu (`{jeu}`).
    pub jeu: PathBuf,
    /// Copie des sauvegardes donnée à la couche (`LARP_DATA_DIR`) : le chemin final vérifié s'il est donné.
    pub donnees: PathBuf,
    /// Cache donné à la couche (`LARP_CACHE_DIR`) : le chemin final vérifié s'il est donné.
    pub cache: PathBuf,
    /// Copie, cache et dossier de travail tels qu'écrits dans le profil, jetons remplacés.
    pub du_profil: DossiersDuProfil,
    /// Variables de code tiers posées (profil avec `code_tiers`) : l'interface marque le profil « modifié : code
    /// tiers ». Vide pour un profil ordinaire.
    pub code_tiers: Vec<String>,
}

impl Lancement {
    /// Variables posées, en `(nom, valeur)`.
    pub fn variables_posees(&self) -> Vec<(&str, &str)> {
        self.variables
            .iter()
            .map(|v| (v.nom.as_str(), v.valeur.as_str()))
            .collect()
    }

    /// Avertissements des variables à risque allumées pour cette partie (`LARP_WEATHER_FIX=1` : perte de la carte
    /// graphique), dans la langue des textes ([`edition::avertissements_risque`]) ; vide pour un lancement ordinaire.
    pub fn avertissements_risque(&self) -> Vec<String> {
        edition::avertissements_risque(self.variables_posees())
    }

    /// Arguments joints en une ligne, cités selon les règles de Windows (guillemets si un argument est vide ou
    /// contient une espace, une tabulation ou un guillemet). Sert à l'affichage (essai à blanc, journal) ; le
    /// lancement passe [`Lancement::arguments`] tels quels.
    pub fn ligne_de_commande(&self) -> String {
        let mut ligne = String::new();
        for (i, argument) in self.arguments.iter().enumerate() {
            if i > 0 {
                ligne.push(' ');
            }
            citer(argument, &mut ligne);
        }
        ligne
    }
}

/// Refus de construire un lancement, avec son message en français ([`Refus::message`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refus {
    /// Un champ du profil, du contexte ou un réglage a une valeur invalide.
    ChampInvalide {
        /// Nom du profil.
        profil: String,
        /// Champ en cause (`variables`, `donnees`, `paquet.exe`, `racine`…).
        champ: String,
        /// Valeur refusée, telle quelle.
        valeur: String,
    },
    /// Un champ obligatoire manque ou est vide.
    ChampManquant {
        /// Nom du profil.
        profil: String,
        /// Champ manquant.
        champ: String,
    },
    /// Aucun dossier de données : la couche retomberait sur un dossier partagé (S1, S6).
    DossierVide {
        /// Nom du profil.
        profil: String,
    },
    /// Réglage absent de `paquet.options_connues`.
    OptionInconnue {
        /// Nom du profil.
        profil: String,
        /// Variable ou option demandée.
        option: String,
    },
    /// Variable de code tiers sans `code_tiers` dans le profil (S5).
    CodeTiers {
        /// Nom du profil.
        profil: String,
        /// Variable en cause.
        variable: String,
    },
}

impl Refus {
    /// Message en français, pris dans `textes\fr.json`.
    pub fn message(&self) -> String {
        match self {
            Refus::ChampInvalide { profil, champ, valeur } => {
                let raison = textes::texte_avec("raison.champ_invalide", &[("champ", champ), ("valeur", valeur)]);
                textes::texte_avec("refus.profil_invalide", &[("profil", profil), ("raison", &raison)])
            }
            Refus::ChampManquant { profil, champ } => {
                let raison = textes::texte_avec("raison.champ_manquant", &[("champ", champ)]);
                textes::texte_avec("refus.profil_invalide", &[("profil", profil), ("raison", &raison)])
            }
            Refus::DossierVide { profil } => textes::texte_avec("refus.dossier_vide", &[("profil", profil)]),
            Refus::OptionInconnue { profil, option } => {
                textes::texte_avec("refus.option_inconnue", &[("profil", profil), ("variable", option)])
            }
            Refus::CodeTiers { profil, variable } => {
                textes::texte_avec("refus.code_tiers", &[("profil", profil), ("variable", variable)])
            }
        }
    }
}

impl fmt::Display for Refus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for Refus {}

/// Première ligne de `game-dir.txt`, BOM accepté et espaces retirés, comme les scripts actuels. `None` si elle est
/// vide.
pub fn lire_game_dir(contenu: &str) -> Option<&str> {
    let contenu = contenu.strip_prefix('\u{feff}').unwrap_or(contenu);
    let ligne = contenu.lines().next()?.trim();
    (!ligne.is_empty()).then_some(ligne)
}

/// Indique si une variable héritée appartient aux familles effacées (casse ignorée, comme Windows).
pub fn est_effacee(nom: &OsStr) -> bool {
    let nom = nom.to_string_lossy();
    PREFIXES_EFFACES.iter().any(|prefixe| {
        nom.get(..prefixe.len())
            .is_some_and(|debut| debut.eq_ignore_ascii_case(prefixe))
    })
}

/// Réglages de `jlvi.json` (ceux que `configurer` conseille pour la machine, [`crate::config::Config::reglages`]) à
/// passer pour ce profil comme [`Contexte::reglages`], dans leur ordre. Ne passent que :
/// - des variables `LARP_…` (jamais une option `--…` : la console, le budget de flux et les autres options restent
///   celles du profil) ;
/// - citées dans `paquet.options_connues` du profil ;
/// - ni tenues par JLVI ([`RESERVEES`]), ni de code tiers ([`VARIABLES_CODE_TIERS`]), ni un chemin de code
///   ([`VARIABLES_CHEMIN_DE_CODE`], qui doit mener dans le paquet du profil), ni à risque ([`edition::a_risque`] :
///   `LARP_WEATHER_FIX`, qu'aucune recommandation ne pose) ;
/// - que le profil ne pose pas lui-même : le profil dit exactement ce qui est lancé, et sa valeur l'emporte.
///
/// Fonction pure.
pub fn reglages_de_la_machine(profil: &ProfilLancement, reglages: &[(String, String)]) -> Vec<(String, String)> {
    let mut retenus: Vec<(String, String)> = Vec::new();
    for (nom, valeur) in reglages {
        let permis = nom.starts_with("LARP_")
            && nom_de_variable_valide(nom)
            && !RESERVEES.contains(&nom.as_str())
            && !VARIABLES_CODE_TIERS.contains(&nom.as_str())
            && !edition::a_risque(nom)
            && !VARIABLES_CHEMIN_DE_CODE.contains(&nom.as_str())
            && profil.paquet.options_connues.iter().any(|connue| connue == nom)
            && !profil.variables.iter().any(|(pose, _)| pose.eq_ignore_ascii_case(nom))
            && !retenus.iter().any(|(deja, _)| deja == nom)
            && !valeur.is_empty();
        if permis {
            retenus.push((nom.clone(), valeur.clone()));
        }
    }
    retenus
}

/// Construit le lancement d'un profil : variables, environnement complet, arguments et dossier de travail.
///
/// Fonction pure : le résultat ne dépend que du profil et du contexte.
pub fn construire(profil: &ProfilLancement, contexte: &Contexte<'_>) -> Result<Lancement, Refus> {
    let nom = profil.nom.as_str();
    let invalide = |champ: &str, valeur: &str| Refus::ChampInvalide {
        profil: nom.to_owned(),
        champ: champ.to_owned(),
        valeur: valeur.to_owned(),
    };
    let manquant = |champ: &str| Refus::ChampManquant {
        profil: nom.to_owned(),
        champ: champ.to_owned(),
    };

    // 1. Champs de base.
    if nom.is_empty() {
        return Err(manquant("nom"));
    }
    if !nom_de_profil_valide(nom) {
        return Err(invalide("nom", nom));
    }
    let paquet = &profil.paquet;
    if !FAMILLES.contains(&paquet.famille.as_str()) {
        return Err(invalide("paquet.famille", &paquet.famille));
    }
    exiger_absolu(&paquet.dossier, "paquet.dossier", &invalide)?;
    if !exe_valide(&paquet.exe) {
        return Err(invalide("paquet.exe", &paquet.exe));
    }
    exiger_absolu(contexte.racine, "racine", &invalide)?;
    let jeu = match (&profil.jeu, contexte.jeu_lu) {
        (Some(jeu), _) => jeu.clone(),
        (None, Some(lu)) => lu.to_owned(),
        (None, None) => return Err(manquant("jeu")),
    };
    exiger_absolu(&jeu, "jeu", &invalide)?;

    // 2. Dossiers, dans l'ordre où leurs jetons sont définis.
    let mut valeurs = Valeurs {
        paquet: &paquet.dossier,
        jeu: &jeu,
        racine: contexte.racine,
        nom,
        donnees: String::new(),
        cache: String::new(),
        travail: String::new(),
    };
    if profil.donnees.trim().is_empty() {
        return Err(Refus::DossierVide { profil: nom.to_owned() });
    }
    let donnees = remplacer(&profil.donnees, "donnees", JETONS_DONNEES, &valeurs, &invalide)?;
    exiger_absolu(&donnees, "donnees", &invalide)?;
    valeurs.donnees = donnees.clone();
    if profil.cache.trim().is_empty() {
        return Err(manquant("cache"));
    }
    let cache = remplacer(&profil.cache, "cache", JETONS_CACHE, &valeurs, &invalide)?;
    exiger_absolu(&cache, "cache", &invalide)?;
    valeurs.cache = cache.clone();
    valeurs.travail = joindre(&joindre(contexte.racine, "travail"), nom);
    let modele_travail = profil.dossier_de_travail.as_deref().unwrap_or("{travail}");
    let dossier = remplacer(
        modele_travail,
        "dossier_de_travail",
        JETONS_TRAVAIL,
        &valeurs,
        &invalide,
    )?;
    exiger_absolu(&dossier, "dossier_de_travail", &invalide)?;
    let du_profil = DossiersDuProfil {
        donnees: PathBuf::from(&donnees),
        cache: PathBuf::from(&cache),
        travail: PathBuf::from(&dossier),
    };
    // Pour jouer : les chemins finals vérifiés par les gardes remplacent ceux du profil (I1).
    let (donnees, cache, dossier) = match contexte.finals {
        Some(finals) => {
            for (champ, chemin) in [
                ("paquet.dossier", finals.paquet),
                ("donnees", finals.donnees),
                ("cache", finals.cache),
                ("dossier_de_travail", finals.travail),
            ] {
                exiger_absolu(chemin, champ, &invalide)?;
            }
            valeurs.paquet = finals.paquet;
            (
                finals.donnees.to_owned(),
                finals.cache.to_owned(),
                finals.travail.to_owned(),
            )
        }
        None => (donnees, cache, dossier),
    };
    valeurs.donnees = donnees.clone();
    valeurs.cache = cache.clone();
    let paquet_donne = valeurs.paquet;

    // 3. Variables et arguments du profil, dans l'ordre du fichier, passés tels quels une fois les jetons remplacés.
    let mut variables: Vec<Variable> = Vec::with_capacity(profil.variables.len() + 4);
    for (nom_variable, modele) in &profil.variables {
        if !nom_de_variable_valide(nom_variable) || variables.iter().any(|v| v.nom == *nom_variable) {
            return Err(invalide("variables", nom_variable));
        }
        let valeur = remplacer(modele, "variables", JETONS_TOUS, &valeurs, &invalide)?;
        variables.push(Variable {
            nom: nom_variable.clone(),
            // Une échelle de rendu nommée part en nombre : la couche ne lit que lui (profil écrit à la main).
            valeur: edition::valeur_pour_la_couche(nom_variable, &valeur),
            origine: Origine::Profil,
        });
    }
    if profil.arguments.is_empty() {
        return Err(manquant("arguments"));
    }
    let mut arguments = profil
        .arguments
        .iter()
        .map(|argument| remplacer(argument, "arguments", JETONS_TOUS, &valeurs, &invalide))
        .collect::<Result<Vec<_>, _>>()?;

    // 4. Réglages demandés en plus du profil : options connues seulement.
    for (option, valeur) in contexte.reglages {
        if !paquet.options_connues.iter().any(|connue| connue == option) {
            return Err(Refus::OptionInconnue {
                profil: nom.to_owned(),
                option: option.clone(),
            });
        }
        if option.starts_with("--") {
            if option.len() <= 2 || valeur.is_empty() {
                return Err(invalide("options_connues", option));
            }
            appliquer_option(&mut arguments, option, valeur);
        } else {
            if !nom_de_variable_valide(option) || RESERVEES.contains(&option.as_str()) {
                return Err(invalide("options_connues", option));
            }
            // Une échelle de rendu nommée (recommandation de la machine) part en nombre : la couche ne lit que lui.
            let valeur = edition::valeur_pour_la_couche(option, valeur);
            match variables.iter_mut().find(|v| v.nom == *option) {
                Some(variable) => {
                    variable.valeur = valeur;
                    variable.origine = Origine::Reglage;
                }
                None => variables.push(Variable {
                    nom: option.clone(),
                    valeur,
                    origine: Origine::Reglage,
                }),
            }
        }
    }

    // 5. Code tiers (S5) : `LARP_NO_MODS` différent de 1 en fait partie, comme un chemin de code hors du paquet.
    let dans_le_paquet = |valeur: &str| match contexte.dans_le_paquet {
        Some(dans_le_paquet) => dans_le_paquet(valeur),
        None => {
            (est_dedans(valeur, paquet_donne) || meme_texte(valeur, paquet_donne))
                && !valeur.split(['\\', '/']).any(|morceau| morceau == "..")
        }
    };
    let code_tiers: Vec<String> = variables
        .iter()
        .filter(|v| {
            VARIABLES_CODE_TIERS.contains(&v.nom.as_str())
                || (v.nom == NO_MODS && v.valeur != "1")
                || (VARIABLES_CHEMIN_DE_CODE.contains(&v.nom.as_str()) && !dans_le_paquet(&v.valeur))
        })
        .map(|v| v.nom.clone())
        .collect();
    if let Some(variable) = code_tiers.first().filter(|_| !profil.code_tiers) {
        if variable == NO_MODS {
            return Err(invalide(
                "variables",
                &format!("{NO_MODS}={}", valeur_de(&variables, NO_MODS)),
            ));
        }
        return Err(Refus::CodeTiers {
            profil: nom.to_owned(),
            variable: variable.clone(),
        });
    }

    // 6. Variables tenues par JLVI (S5, S6, annexe B).
    poser_chemin(&mut variables, DATA_DIR, &donnees, &invalide)?;
    poser_chemin(&mut variables, CACHE_DIR, &cache, &invalide)?;
    match contexte.touches {
        // Touches propres au profil dans JLVI : la variable est tenue par JLVI, une valeur du profil remplacée.
        Some(touches) => {
            exiger_absolu(touches, "touches", &invalide)?;
            variables.retain(|v| v.nom != MNK_BINDINGS);
            variables.push(ajout_jlvi(MNK_BINDINGS, touches));
        }
        None => {
            if let Some(bindings) = variables.iter().find(|v| v.nom == MNK_BINDINGS)
                && !est_dedans(&bindings.valeur, &donnees)
            {
                return Err(invalide("variables", &format!("{MNK_BINDINGS}={}", bindings.valeur)));
            }
        }
    }
    if !variables.iter().any(|v| v.nom == NO_MODS) {
        variables.push(ajout_jlvi(NO_MODS, "1"));
    }
    if FAMILLES_BASE_VODKA.contains(&paquet.famille.as_str()) && !variables.iter().any(|v| v.nom == ULTRAWIDE) {
        variables.push(ajout_jlvi(ULTRAWIDE, "0"));
    }
    // Captures F12 : un dossier dans le jeu ou dans le paquet est refusé (la page Paramètres le refuse déjà, sur le
    // chemin final ; ici sur le texte, pour un profil écrit à la main).
    if let Some(captures) = variables.iter().find(|v| v.nom == CAPTURES)
        && [jeu.as_str(), paquet_donne, paquet.dossier.as_str()]
            .iter()
            .any(|dossier| meme_texte(&captures.valeur, dossier) || est_dedans(&captures.valeur, dossier))
    {
        return Err(invalide("variables", &format!("{CAPTURES}={}", captures.valeur)));
    }
    // Fonctions de la couche JLVI reprises de MiniXS v2.1.2, seulement pour une couche qui les lit.
    poser_fonctions(&mut variables, contexte.fonctions, contexte.racine, nom);
    // Mode diagnostic et script hooks (lanceur 0.4.0), seulement pour une couche qui les lit.
    if let Some(dossier) = contexte.diagnostic {
        exiger_absolu(dossier, "diagnostic", &invalide)?;
        poser_diagnostic(&mut variables, contexte.fonctions, dossier);
    }
    if profil.paquet.famille == "jlvi" {
        for v in &mut variables {
            if v.nom == "LARP_RESOLUTION"
                && let Some((largeur, hauteur)) = crate::rendu::sortie_de(&v.valeur)
            {
                v.valeur = format!("{largeur}x{hauteur}");
            }
        }
    }
    let mut code_tiers = code_tiers;
    if !contexte.script_hooks.is_empty() && contexte.fonctions.script_hooks {
        for hook in contexte.script_hooks {
            exiger_absolu(hook, "script_hooks", &invalide)?;
            if hook.contains(';') {
                return Err(invalide("script_hooks", hook));
            }
        }
        variables.retain(|v| v.nom != SCRIPT_HOOKS);
        variables.push(ajout_jlvi(SCRIPT_HOOKS, &contexte.script_hooks.join(";")));
        if !code_tiers.iter().any(|v| v == SCRIPT_HOOKS) {
            code_tiers.push(SCRIPT_HOOKS.to_owned());
        }
    }

    // 7. Aucun caractère nul : Windows couperait la valeur sans rien dire.
    let exe = joindre(paquet_donne, &paquet.exe);
    if let Some(variable) = variables.iter().find(|v| v.valeur.contains('\0')) {
        return Err(invalide("variables", &variable.nom));
    }
    for (champ, texte) in [("jeu", &jeu), ("dossier_de_travail", &dossier), ("paquet.exe", &exe)] {
        if texte.contains('\0') {
            return Err(invalide(champ, texte));
        }
    }
    if let Some(argument) = arguments.iter().find(|a| a.contains('\0')) {
        return Err(invalide("arguments", argument));
    }

    // 8. Environnement complet : l'hérité sans les familles effacées, puis les variables posées.
    let mut effacees = Vec::new();
    let mut environnement = Vec::with_capacity(contexte.herite.len() + variables.len());
    for (cle, valeur) in contexte.herite {
        if est_effacee(cle) {
            effacees.push(cle.clone());
        } else {
            environnement.push((cle.clone(), valeur.clone()));
        }
    }
    environnement.extend(
        variables
            .iter()
            .map(|v| (OsString::from(&v.nom), OsString::from(&v.valeur))),
    );

    Ok(Lancement {
        exe: PathBuf::from(exe),
        variables,
        effacees,
        environnement,
        arguments,
        dossier_de_travail: PathBuf::from(dossier),
        jeu: PathBuf::from(jeu),
        donnees: PathBuf::from(donnees),
        cache: PathBuf::from(cache),
        du_profil,
        code_tiers,
    })
}

/// Jetons des profils (FORMAT.md, tableau « Jetons »).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Jeton {
    Paquet,
    Jeu,
    Donnees,
    Cache,
    Racine,
    Nom,
    Travail,
}

impl Jeton {
    fn depuis(nom: &str) -> Option<Jeton> {
        Some(match nom {
            "paquet" => Jeton::Paquet,
            "jeu" => Jeton::Jeu,
            "donnees" => Jeton::Donnees,
            "cache" => Jeton::Cache,
            "racine" => Jeton::Racine,
            "nom" => Jeton::Nom,
            "travail" => Jeton::Travail,
            _ => return None,
        })
    }
}

const JETONS_DONNEES: &[Jeton] = &[Jeton::Racine, Jeton::Nom];
const JETONS_CACHE: &[Jeton] = &[Jeton::Racine, Jeton::Paquet, Jeton::Nom];
const JETONS_TRAVAIL: &[Jeton] = &[Jeton::Travail, Jeton::Paquet, Jeton::Racine, Jeton::Nom];
const JETONS_TOUS: &[Jeton] = &[
    Jeton::Paquet,
    Jeton::Jeu,
    Jeton::Donnees,
    Jeton::Cache,
    Jeton::Racine,
    Jeton::Nom,
    Jeton::Travail,
];

/// Valeurs des jetons ; `donnees`, `cache` et `travail` sont remplies au fur et à mesure.
struct Valeurs<'a> {
    paquet: &'a str,
    jeu: &'a str,
    racine: &'a str,
    nom: &'a str,
    donnees: String,
    cache: String,
    travail: String,
}

impl Valeurs<'_> {
    fn de(&self, jeton: Jeton) -> &str {
        match jeton {
            Jeton::Paquet => self.paquet,
            Jeton::Jeu => self.jeu,
            Jeton::Donnees => &self.donnees,
            Jeton::Cache => &self.cache,
            Jeton::Racine => self.racine,
            Jeton::Nom => self.nom,
            Jeton::Travail => &self.travail,
        }
    }
}

/// Remplace les jetons permis du modèle, en une seule passe : une valeur n'est jamais relue (S12). Un jeton inconnu
/// ou non permis dans ce champ, ou une accolade seule, est refusé. Comme `Join-Path`, une valeur qui finit par une
/// barre suivie d'une barre dans le modèle n'en garde qu'une.
fn remplacer(
    modele: &str,
    champ: &str,
    permis: &[Jeton],
    valeurs: &Valeurs<'_>,
    invalide: &dyn Fn(&str, &str) -> Refus,
) -> Result<String, Refus> {
    let mut sortie = String::with_capacity(modele.len());
    let mut reste = modele;
    while let Some(i) = reste.find(['{', '}']) {
        if reste[i..].starts_with('}') {
            return Err(invalide(champ, modele));
        }
        sortie.push_str(&reste[..i]);
        let apres = &reste[i + 1..];
        let fin = apres.find('}').ok_or_else(|| invalide(champ, modele))?;
        let jeton = Jeton::depuis(&apres[..fin])
            .filter(|jeton| permis.contains(jeton))
            .ok_or_else(|| invalide(champ, modele))?;
        reste = &apres[fin + 1..];
        let mut valeur = valeurs.de(jeton);
        if valeur.ends_with(['\\', '/']) && reste.starts_with(['\\', '/']) {
            valeur = &valeur[..valeur.len() - 1];
        }
        sortie.push_str(valeur);
    }
    sortie.push_str(reste);
    // Sous Linux, un chemin complet obtenu d'un modèle écrit pour Windows prend des barres obliques.
    Ok(crate::config::chemin_local(sortie))
}

/// `base\morceau` (`base/morceau` sous Linux), sans doubler la barre si `base` finit déjà par une barre.
fn joindre(base: &str, morceau: &str) -> String {
    if base.ends_with(['\\', '/']) {
        format!("{base}{morceau}")
    } else {
        format!("{base}{}{morceau}", std::path::MAIN_SEPARATOR)
    }
}

/// Sous Linux : un chemin complet commence par `/` (un seul).
#[cfg(not(windows))]
fn est_absolu(chemin: &str) -> bool {
    chemin.starts_with('/') && !chemin.starts_with("//")
}

/// Chemin absolu de Windows : `X:\…` (ou `X:/…`), ou `\\serveur\…`. Les chemins réseau sont refusés plus tard par
/// `chemins.rs` (S1), sur le chemin final.
#[cfg(windows)]
fn est_absolu(chemin: &str) -> bool {
    let o = chemin.as_bytes();
    let barre = |b: u8| b == b'\\' || b == b'/';
    o.len() >= 3 && ((o[0].is_ascii_alphabetic() && o[1] == b':' && barre(o[2])) || (barre(o[0]) && barre(o[1])))
}

fn exiger_absolu(chemin: &str, champ: &str, invalide: &dyn Fn(&str, &str) -> Refus) -> Result<(), Refus> {
    if est_absolu(chemin) {
        Ok(())
    } else {
        Err(invalide(champ, chemin))
    }
}

/// Mêmes caractères, casse ignorée sous Windows, gardée sous Linux.
fn meme_casse(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// Même texte de chemin, casse (sous Windows) et barre finale ignorées.
fn meme_texte(a: &str, b: &str) -> bool {
    meme_casse(a.trim_end_matches(['\\', '/']), b.trim_end_matches(['\\', '/']))
}

/// Indique si `chemin` est sous `dossier` (casse ignorée sous Windows, au moins un niveau plus bas).
fn est_dedans(chemin: &str, dossier: &str) -> bool {
    let dossier = dossier.trim_end_matches(['\\', '/']);
    chemin.len() > dossier.len() + 1
        && chemin.is_char_boundary(dossier.len())
        && meme_casse(&chemin[..dossier.len()], dossier)
        && chemin[dossier.len()..].starts_with(['\\', '/'])
}

/// Nom de profil (FORMAT.md) : 1 à 32 lettres sans accent, chiffres, `-` ou `_`. Il sert dans des chemins.
fn nom_de_profil_valide(nom: &str) -> bool {
    (1..=32).contains(&nom.len()) && nom.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Nom de variable du profil : une famille de [`PREFIXES_EFFACES`] suivie d'au moins un caractère, en majuscules,
/// chiffres et `_`.
fn nom_de_variable_valide(nom: &str) -> bool {
    PREFIXES_EFFACES
        .iter()
        .any(|prefixe| nom.len() > prefixe.len() && nom.starts_with(prefixe))
        && nom
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// Exe relatif au paquet, qui finit par `.exe` et ne remonte pas (`..`).
fn exe_valide(exe: &str) -> bool {
    let fin = exe.len().saturating_sub(4);
    let finit_par_exe = exe.len() > 4 && exe.is_char_boundary(fin) && exe[fin..].eq_ignore_ascii_case(".exe");
    finit_par_exe
        && !exe.contains(':')
        && exe
            .split(['\\', '/'])
            .all(|morceau| !morceau.is_empty() && morceau != "..")
}

fn valeur_de<'v>(variables: &'v [Variable], nom: &str) -> &'v str {
    variables
        .iter()
        .find(|v| v.nom == nom)
        .map_or("", |v| v.valeur.as_str())
}

/// Ce que JLVI pose pour les fonctions de la couche ([`Contexte::fonctions`]) :
/// - champ de vision : sans aucune des quatre vues (ni `LARP_FOV` dans le profil), `LARP_FOV=0` : le crochet n'est pas
///   posé, le jeu n'est pas modifié ;
/// - synchro du menu F10 : `LARP_LAUNCHER_SYNC=1` si le profil ne la coupe pas, et toujours le chemin de JLVI,
///   `<racine>\f10-sync\<PROFIL>.json` (une valeur du profil est remplacée) ;
/// - curseur caché à la manette : l'ancien nom (`LARP_GAMEPAD_HIDE_CURSOR`) suit le nouveau, pour une couche qui ne lit
///   que lui.
fn poser_fonctions(variables: &mut Vec<Variable>, fonctions: FonctionsCouche, racine: &str, nom: &str) {
    let posee = |variables: &[Variable], cherchee: &str| variables.iter().any(|v| v.nom == cherchee);
    if fonctions.champ_de_vision
        && !posee(variables, FOV)
        && !edition::VARIABLES_FOV.iter().any(|vue| posee(variables, vue))
    {
        variables.push(ajout_jlvi(FOV, "0"));
    }
    if fonctions.synchro_f10 {
        let active = match variables.iter().find(|v| v.nom == SYNCHRO) {
            Some(synchro) => !matches!(
                synchro.valeur.trim().to_ascii_lowercase().as_str(),
                "0" | "off" | "false" | "no" | ""
            ),
            None => {
                variables.push(ajout_jlvi(SYNCHRO, "1"));
                true
            }
        };
        variables.retain(|v| v.nom != CHEMIN_SYNCHRO);
        if active {
            let fichier = joindre(&joindre(racine, crate::synchro_f10::DOSSIER), &format!("{nom}.json"));
            variables.push(ajout_jlvi(CHEMIN_SYNCHRO, &fichier));
        }
    }
    for (ancien, nouveau) in edition::ALIAS_DE_VARIABLES {
        if !posee(variables, ancien)
            && let Some(valeur) = variables.iter().find(|v| v.nom == nouveau).map(|v| v.valeur.clone())
        {
            variables.push(ajout_jlvi(ancien, &valeur));
        }
    }
}

/// Mode diagnostic : `LARP_DIAGNOSTIC=1`, et le journal des plantages et les minidumps dans `dossier`, chacun pour une
/// couche qui le lit. Une valeur du profil est remplacée : le dossier du profil est tenu par JLVI.
fn poser_diagnostic(variables: &mut Vec<Variable>, fonctions: FonctionsCouche, dossier: &str) {
    if fonctions.diagnostic {
        variables.retain(|v| v.nom != DIAGNOSTIC);
        variables.push(ajout_jlvi(DIAGNOSTIC, "1"));
    }
    if fonctions.journal_plantages {
        variables.retain(|v| v.nom != JOURNAL_PLANTAGES);
        variables.push(ajout_jlvi(JOURNAL_PLANTAGES, &joindre(dossier, NOM_JOURNAL_PLANTAGES)));
    }
    if fonctions.minidumps {
        variables.retain(|v| v.nom != MINIDUMPS);
        variables.push(ajout_jlvi(MINIDUMPS, dossier));
    }
}

/// Le lancement est en mode diagnostic : JLVI a posé `LARP_DIAGNOSTIC`, le journal des plantages ou les minidumps.
pub fn en_mode_diagnostic(lancement: &Lancement) -> bool {
    lancement
        .variables
        .iter()
        .any(|v| v.origine == Origine::Jlvi && [DIAGNOSTIC, JOURNAL_PLANTAGES, MINIDUMPS].contains(&v.nom.as_str()))
}

/// Nombre de script hooks donnés à la couche par JLVI.
pub fn script_hooks_poses(lancement: &Lancement) -> usize {
    lancement
        .variables
        .iter()
        .find(|v| v.origine == Origine::Jlvi && v.nom == SCRIPT_HOOKS)
        .map_or(0, |v| v.valeur.split(';').filter(|h| !h.is_empty()).count())
}

fn ajout_jlvi(nom: &str, valeur: &str) -> Variable {
    Variable {
        nom: nom.to_owned(),
        valeur: valeur.to_owned(),
        origine: Origine::Jlvi,
    }
}

/// `LARP_DATA_DIR` ou `LARP_CACHE_DIR` : la valeur du profil doit être le chemin explicite ; absente, elle est
/// ajoutée par JLVI (S6).
fn poser_chemin(
    variables: &mut Vec<Variable>,
    nom: &str,
    chemin: &str,
    invalide: &dyn Fn(&str, &str) -> Refus,
) -> Result<(), Refus> {
    match variables.iter().find(|v| v.nom == nom) {
        Some(variable) if variable.valeur == chemin => Ok(()),
        Some(variable) => Err(invalide("variables", &format!("{nom}={}", variable.valeur))),
        None => {
            variables.push(ajout_jlvi(nom, chemin));
            Ok(())
        }
    }
}

/// Pose une option de ligne de commande de la couche : sa valeur est remplacée si l'option est déjà avant `--`,
/// sinon l'option est insérée juste avant `--` (ou à la fin), comme `jouer-fpl-leger.ps1` pour `--stream-budget`.
fn appliquer_option(arguments: &mut Vec<String>, option: &str, valeur: &str) {
    let separateur = arguments.iter().position(|a| a == "--").unwrap_or(arguments.len());
    let avec_egal = format!("{option}=");
    let trouve = arguments[..separateur]
        .iter()
        .position(|a| a == option || a.starts_with(&avec_egal));
    match trouve {
        Some(i) if arguments[i] != option => arguments[i] = format!("{avec_egal}{valeur}"),
        Some(i) if i + 1 < separateur => arguments[i + 1] = valeur.to_owned(),
        Some(i) => arguments.insert(i + 1, valeur.to_owned()),
        None => {
            arguments.splice(separateur..separateur, [option.to_owned(), valeur.to_owned()]);
        }
    }
}

/// Cite un argument selon les règles de `CommandLineToArgvW`.
fn citer(argument: &str, ligne: &mut String) {
    if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
        ligne.push_str(argument);
        return;
    }
    ligne.push('"');
    let mut barres = 0usize;
    for c in argument.chars() {
        match c {
            '\\' => {
                barres += 1;
                ligne.push('\\');
            }
            '"' => {
                ligne.extend(std::iter::repeat_n('\\', barres + 1));
                ligne.push('"');
                barres = 0;
            }
            _ => {
                barres = 0;
                ligne.push(c);
            }
        }
    }
    ligne.extend(std::iter::repeat_n('\\', barres));
    ligne.push('"');
}

/// Lit l'objet `variables` en gardant l'ordre du fichier (sans la fonction `preserve_order` de serde_json).
pub(crate) fn variables_dans_l_ordre<'de, D: Deserializer<'de>>(lecteur: D) -> Result<Vec<(String, String)>, D::Error> {
    struct Visiteur;
    impl<'de> Visitor<'de> for Visiteur {
        type Value = Vec<(String, String)>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("un objet de variables, noms et valeurs en texte")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut objet: A) -> Result<Self::Value, A::Error> {
            let mut variables = Vec::with_capacity(objet.size_hint().unwrap_or(0));
            while let Some(paire) = objet.next_entry::<String, String>()? {
                variables.push(paire);
            }
            Ok(variables)
        }
    }
    lecteur.deserialize_map(Visiteur)
}

#[cfg(test)]
mod tests {
    use super::*;

    const G7: &str = include_str!("../../exemples/profils/g7.json");
    const H2: &str = include_str!("../../exemples/profils/h2.json");
    const H4: &str = include_str!("../../exemples/profils/h4.json");
    const H6: &str = include_str!("../../exemples/profils/h6.json");
    const VODKA: &str = include_str!("../../exemples/profils/vodka.json");
    const FPL: &str = include_str!("../../exemples/profils/fpl-leger.json");

    /// Racine et dossiers du jeu fictifs : aucun test ne lit le disque.
    const RACINE: &str = r"E:\JLVI-test";
    const JEU_AVEC_ESPACES: &str = r"E:\Jeux Xbox\GTA VI";
    const JEU_SANS_ESPACE: &str = r"E:\Jeux\GTAVI";

    /// Fiche attendue pour G7, écrite d'après `launcher GTA6\jouer-g7-keep.ps1` (`-Paquet G7`, sans `-Rendu`), au
    /// format de son essai à blanc (lignes 181 et 182 : `  NOM=valeur`, puis `  larp.exe <arguments joints>`) :
    /// - `$pkg` et `$data` : ligne 49 ; `$title = Join-Path $gameDir 'game_scarlett_master.exe'` : ligne 68, où
    ///   `$gameDir` est la première ligne de `game-dir.txt` du paquet, notée ici `<jeu>` ;
    /// - variables : lignes 140 à 150, dans l'ordre du `[ordered]` ; le script efface d'abord `env:LARP_*`
    ///   (ligne 139), JLVI efface aussi `VICTORY_*` et `MINIVI_*` ;
    /// - arguments : ligne 152 ; le script entoure le titre de guillemets parce que `Start-Process` joint la liste
    ///   par des espaces, et Windows les retire en relisant la ligne de commande ;
    /// - exe : `Join-Path $pkg 'bin\larp.exe'`, ligne 65 ; dossier de travail : `Set-Location $pkg`, ligne 188.
    ///
    /// Seule différence voulue (S5, documentée dans `exemples\profils\FORMAT.md`) : la ligne `LARP_NO_MODS=1`,
    /// ajoutée par JLVI après les variables du script.
    const FICHE_G7: &str = r#"
  LARP_CACHE_DIR=D:\JLVI\paquets\v1.2.6rc2-i2289-lodkey-3844-4630\Larp\cache
  LARP_DATA_DIR=D:\JLVI\paquets\play-g7-data
  LARP_FRAME_RATE=60
  LARP_DLSS_PATH=D:\JLVI\paquets\v1.2.6rc2-i2289-lodkey-3844-4630\Larp\bin\dlss
  LARP_FSR_PATH=D:\JLVI\paquets\v1.2.6rc2-i2289-lodkey-3844-4630\Larp\bin\fsr
  LARP_DS_TRIGGERS=1
  LARP_PROMPTS=auto
  LARP_TRAINER=1
  LARP_PRIORITY_BOOST=keep
  LARP_NO_MODS=1
  larp.exe run "<jeu>\game_scarlett_master.exe" --execute --console series-s --stream-budget 3977 -- -skipToIIS
"#;
    const PKG_G7: &str = r"D:\JLVI\paquets\v1.2.6rc2-i2289-lodkey-3844-4630\Larp";

    fn profil(json: &str) -> ProfilLancement {
        serde_json::from_str(json).expect("le profil d'exemple doit se lire")
    }

    fn contexte<'a>(
        jeu: &'a str,
        reglages: &'a [(String, String)],
        herite: &'a [(OsString, OsString)],
    ) -> Contexte<'a> {
        Contexte {
            racine: RACINE,
            jeu_lu: Some(jeu),
            reglages,
            herite,
            ..Contexte::default()
        }
    }

    fn environnement(paires: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        paires
            .iter()
            .map(|(cle, valeur)| (OsString::from(cle), OsString::from(valeur)))
            .collect()
    }

    fn reglages(paires: &[(&str, &str)]) -> Vec<(String, String)> {
        paires
            .iter()
            .map(|(cle, valeur)| ((*cle).to_owned(), (*valeur).to_owned()))
            .collect()
    }

    /// Nombre de variables des familles effacées dans [`herite_sale`].
    const SALES: usize = 9 + VARIABLES_CODE_TIERS.len();

    /// Environnement hérité « sale » : mods et code tiers, données et cache d'un autre lanceur, `LARP_NO_MODS` à 0,
    /// variables des autres familles, en majuscules ou non.
    fn herite_sale() -> Vec<(OsString, OsString)> {
        let mut sale = environnement(&[
            ("PATH", r"C:\Windows\system32;C:\Windows"),
            ("SystemRoot", r"C:\Windows"),
            ("=C:", r"C:\Users\Public"),
            (DATA_DIR, r"D:\JLVI\paquets\v1.2.3\Larp\data"),
            (CACHE_DIR, r"C:\Caches\autre-cache"),
            (NO_MODS, "0"),
            (ULTRAWIDE, "1"),
            ("LARP_UPSCALER_SCALE", "0.9"),
            ("VICTORY_DATA_DIR", r"C:\victory"),
            ("Victory_Mods", "1"),
            ("MINIVI_GAME", r"C:\minivi"),
            ("minivi_fps", "60"),
            ("LARPX_GARDEE", "oui"),
            ("XLARP_GARDEE", "oui"),
        ]);
        for (i, variable) in VARIABLES_CODE_TIERS.iter().enumerate() {
            let cle = if i % 2 == 0 {
                variable.to_string()
            } else {
                variable.to_ascii_lowercase()
            };
            sale.push((OsString::from(cle), OsString::from(r"C:\mods\tiers.dll")));
        }
        sale
    }

    /// Lit une fiche : lignes `NOM=valeur`, puis la ligne `larp.exe <arguments>` où `<jeu>` est remplacé.
    fn lire_fiche(fiche: &str, jeu: &str) -> (Vec<(String, String)>, String) {
        let mut variables = Vec::new();
        let mut commande = String::new();
        for ligne in fiche.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(arguments) = ligne.strip_prefix("larp.exe ") {
                commande = arguments.replace("<jeu>", jeu);
            } else {
                let (nom, valeur) = ligne.split_once('=').expect("ligne NOM=valeur");
                variables.push((nom.to_owned(), valeur.to_owned()));
            }
        }
        (variables, commande)
    }

    /// Découpe une ligne de commande simple (guillemets sans échappement), comme Windows la relit.
    fn decouper(ligne: &str) -> Vec<String> {
        let mut morceaux = Vec::new();
        let mut courant = String::new();
        let mut entre_guillemets = false;
        for c in ligne.chars() {
            match c {
                '"' => entre_guillemets = !entre_guillemets,
                ' ' if !entre_guillemets => morceaux.push(std::mem::take(&mut courant)),
                _ => courant.push(c),
            }
        }
        morceaux.push(courant);
        morceaux
    }

    fn en_paires(lancement: &Lancement) -> Vec<(String, String)> {
        lancement
            .variables_posees()
            .into_iter()
            .map(|(n, v)| (n.to_owned(), v.to_owned()))
            .collect()
    }

    fn ajouts_jlvi(lancement: &Lancement) -> Vec<(&str, &str)> {
        lancement
            .variables
            .iter()
            .filter(|v| v.origine == Origine::Jlvi)
            .map(|v| (v.nom.as_str(), v.valeur.as_str()))
            .collect()
    }

    #[test]
    fn g7_donne_exactement_les_variables_et_les_arguments_du_script() {
        let (attendues, commande) = lire_fiche(FICHE_G7, JEU_AVEC_ESPACES);
        for herite in [Vec::new(), herite_sale()] {
            let lancement = construire(&profil(G7), &contexte(JEU_AVEC_ESPACES, &[], &herite)).unwrap();
            assert_eq!(en_paires(&lancement), attendues);
            assert_eq!(lancement.ligne_de_commande(), commande);
            assert_eq!(lancement.arguments, decouper(&commande));
            assert_eq!(lancement.dossier_de_travail, PathBuf::from(PKG_G7));
            assert_eq!(lancement.exe, PathBuf::from(format!(r"{PKG_G7}\bin\larp.exe")));
            assert_eq!(lancement.donnees, PathBuf::from(r"D:\JLVI\paquets\play-g7-data"));
            assert_eq!(lancement.jeu, PathBuf::from(JEU_AVEC_ESPACES));
            assert!(lancement.code_tiers.is_empty());
            assert_eq!(ajouts_jlvi(&lancement), [(NO_MODS, "1")], "seul ajout de JLVI pour G7");
        }
    }

    #[test]
    fn g7_avec_le_rendu_equilibre_du_script() {
        // `-Rendu equilibre` (lignes 34 et 151) ajoute LARP_UPSCALER_SCALE=0.58 après les variables du script.
        let (mut attendues, _) = lire_fiche(FICHE_G7, JEU_SANS_ESPACE);
        attendues.insert(
            attendues.len() - 1,
            ("LARP_UPSCALER_SCALE".to_owned(), "0.58".to_owned()),
        );
        let demandes = reglages(&[("LARP_UPSCALER_SCALE", "0.58")]);
        let lancement = construire(&profil(G7), &contexte(JEU_SANS_ESPACE, &demandes, &[])).unwrap();
        assert_eq!(en_paires(&lancement), attendues);
        assert_eq!(lancement.variables[attendues.len() - 2].origine, Origine::Reglage);
    }

    /// Les réglages de `jlvi.json` (configuration de la machine) : seules passent les variables connues du paquet que le
    /// profil ne pose pas, jamais une option, une variable tenue par JLVI, de code tiers ou un chemin de code.
    #[test]
    fn reglages_de_la_machine_filtres_puis_poses() {
        let mut g7 = profil(G7);
        for connue in [
            "LARP_NO_MODS",
            "LARP_DATA_DIR",
            "LARP_MODS_DIR",
            "LARP_DLSS_PATH",
            "--console",
        ] {
            g7.paquet.options_connues.push(connue.to_owned());
        }
        let machine = reglages(&[
            ("--console", "series-x"),
            ("LARP_UPSCALER", "dlss"),
            ("LARP_UPSCALER_SCALE", "balanced"),
            ("LARP_PRIORITY_BOOST", "off"),
            ("LARP_NO_MODS", "1"),
            ("LARP_DATA_DIR", r"Q:\autre"),
            ("LARP_MODS_DIR", r"Q:\mods"),
            ("LARP_DLSS_PATH", r"Q:\dlss"),
            ("LARP_UPSCALER_SCALE", "quality"),
            ("larp_frame_rate", "60"),
        ]);
        let retenus = reglages_de_la_machine(&g7, &machine);
        assert_eq!(retenus, reglages(&[("LARP_UPSCALER_SCALE", "balanced")]));

        let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &retenus, &[])).unwrap();
        let scale = lancement
            .variables
            .iter()
            .find(|v| v.nom == "LARP_UPSCALER_SCALE")
            .unwrap();
        // La couche ne lit qu'un nombre : « balanced » part en 0.58.
        assert_eq!((scale.valeur.as_str(), scale.origine), ("0.58", Origine::Reglage));
        let boost = lancement
            .variables
            .iter()
            .find(|v| v.nom == "LARP_PRIORITY_BOOST")
            .unwrap();
        assert_eq!((boost.valeur.as_str(), boost.origine), ("keep", Origine::Profil));
        let console = lancement.arguments.iter().position(|a| a == "--console").unwrap();
        assert_eq!(
            lancement.arguments[console + 1],
            "series-s",
            "la console reste celle du profil"
        );
        assert!(lancement.code_tiers.is_empty());

        // Paquet sans options connues : rien ne passe, le lancement est celui du profil.
        let mut sans = profil(G7);
        sans.paquet.options_connues.clear();
        assert!(reglages_de_la_machine(&sans, &machine).is_empty());
        assert!(reglages_de_la_machine(&profil(G7), &[]).is_empty());
    }

    #[test]
    fn un_environnement_herite_sale_ne_fuit_jamais() {
        let herite = herite_sale();
        for json in [G7, H2, H4, H6, VODKA, FPL] {
            let profil = profil(json);
            let lancement = construire(&profil, &contexte(JEU_SANS_ESPACE, &[], &herite)).unwrap();
            let posees = lancement.variables_posees();
            let mut vues = 0;
            for (cle, valeur) in &lancement.environnement {
                let cle_texte = cle.to_string_lossy();
                if est_effacee(cle) {
                    vues += 1;
                    let posee = posees.iter().find(|(nom, _)| *nom == cle_texte);
                    assert_eq!(
                        posee.map(|(_, v)| OsString::from(v)),
                        Some(valeur.clone()),
                        "{}",
                        profil.nom
                    );
                }
                for variable in VARIABLES_CODE_TIERS {
                    assert!(
                        !cle_texte.eq_ignore_ascii_case(variable),
                        "{} : {variable} a fui",
                        profil.nom
                    );
                }
            }
            assert_eq!(
                vues,
                posees.len(),
                "{} : seules les variables posées restent",
                profil.nom
            );
            assert_eq!(lancement.effacees.len(), SALES, "{}", profil.nom);
            for gardee in ["PATH", "SystemRoot", "=C:", "LARPX_GARDEE", "XLARP_GARDEE"] {
                assert!(
                    lancement.environnement.iter().any(|(c, _)| c == gardee),
                    "{gardee} doit rester"
                );
            }
            assert_eq!(valeur_de(&lancement.variables, NO_MODS), "1");
            assert_eq!(
                valeur_de(&lancement.variables, DATA_DIR),
                lancement.donnees.to_str().unwrap()
            );
            assert_eq!(
                valeur_de(&lancement.variables, CACHE_DIR),
                lancement.cache.to_str().unwrap()
            );
            assert!(lancement.code_tiers.is_empty());
        }
    }

    #[test]
    fn vodka_donne_la_ligne_attendue() {
        let lancement = construire(&profil(VODKA), &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(
            lancement.ligne_de_commande(),
            format!(r"run {JEU_SANS_ESPACE}\game_scarlett_master.exe --execute --console series-s")
        );
        let titre = format!(r"{JEU_SANS_ESPACE}\game_scarlett_master.exe");
        assert_eq!(
            lancement.arguments,
            ["run", titre.as_str(), "--execute", "--console", "series-s"]
        );
        assert_eq!(
            lancement.dossier_de_travail,
            PathBuf::from(format!(r"{RACINE}\travail\VODKA"))
        );
        assert_eq!(
            lancement.cache,
            PathBuf::from(r"D:\JLVI\paquets\vodka-0.5.5\Larp\cache")
        );
        // LARP_NO_MODS et LARP_ULTRAWIDE viennent du profil : ni doublon ni ajout de JLVI.
        let noms: Vec<&str> = lancement.variables.iter().map(|v| v.nom.as_str()).collect();
        assert_eq!(
            noms,
            [
                CACHE_DIR,
                DATA_DIR,
                "LARP_DLSS_PATH",
                "LARP_FSR_PATH",
                NO_MODS,
                ULTRAWIDE,
                "LARP_STREAMLINE_DIR"
            ]
        );
        assert!(lancement.variables.iter().all(|v| v.origine == Origine::Profil));
    }

    #[test]
    fn base_vodka_recoit_ultrawide_a_zero() {
        let mut vodka = profil(VODKA);
        vodka.variables.retain(|(nom, _)| nom != ULTRAWIDE && nom != NO_MODS);
        vodka.paquet.famille = "jlvi".to_owned();
        let lancement = construire(&vodka, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(ajouts_jlvi(&lancement), [(NO_MODS, "1"), (ULTRAWIDE, "0")]);
    }

    #[test]
    fn profil_jlvi_envoie_les_dimensions_a_la_couche() {
        let mut p = profil(H6);
        p.paquet.famille = "jlvi".into();
        for (alias, taille) in [("1440p", "2560x1440"), ("2160p", "3840x2160")] {
            p.variables.retain(|(n, _)| n != "LARP_RESOLUTION");
            p.variables.push(("LARP_RESOLUTION".into(), alias.into()));
            let v = construire(&p, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
            assert!(
                v.variables
                    .iter()
                    .any(|v| v.nom == "LARP_RESOLUTION" && v.valeur == taille)
            );
        }
    }

    #[test]
    fn les_six_profils_d_exemple_se_construisent() {
        for json in [G7, H2, H4, H6, VODKA, FPL] {
            let profil = profil(json);
            let lancement = construire(&profil, &contexte(JEU_SANS_ESPACE, &[], &[]))
                .unwrap_or_else(|refus| panic!("{} : {refus}", profil.nom));
            assert_eq!(lancement.arguments[0], "run");
            assert_eq!(
                lancement.arguments[1],
                format!(r"{JEU_SANS_ESPACE}\game_scarlett_master.exe")
            );
            assert_eq!(lancement.environnement.len(), lancement.variables.len());
        }
    }

    #[test]
    fn fpl_reglages_connus_remplaces_ou_inseres_avant_le_separateur() {
        let demandes = reglages(&[("LARP_FRAME_RATE", "60"), ("--stream-budget", "3977")]);
        let lancement = construire(&profil(FPL), &contexte(JEU_SANS_ESPACE, &demandes, &[])).unwrap();
        // Comme jouer-fpl-leger.ps1 (ligne 90) : --stream-budget juste avant `--`.
        assert_eq!(
            lancement.arguments[2..],
            [
                "--execute",
                "--console",
                "series-s",
                "--stream-budget",
                "3977",
                "--",
                "-skipToIIS"
            ]
        );
        // LARP_FRAME_RATE garde sa place dans l'ordre du profil.
        assert_eq!(lancement.variables[2].nom, "LARP_FRAME_RATE");
        assert_eq!(lancement.variables[2].valeur, "60");
        assert_eq!(lancement.variables[2].origine, Origine::Reglage);
        // Une option déjà présente voit sa valeur remplacée, sans doublon.
        let encore = reglages(&[("--stream-budget", "3977"), ("--stream-budget", "2048")]);
        let lancement = construire(&profil(FPL), &contexte(JEU_SANS_ESPACE, &encore, &[])).unwrap();
        assert_eq!(
            lancement.arguments.iter().filter(|a| *a == "--stream-budget").count(),
            1
        );
        assert!(
            lancement
                .ligne_de_commande()
                .contains("--stream-budget 2048 -- -skipToIIS")
        );
        // Forme `--option=valeur` déjà présente : remplacée sur place.
        let mut fpl = profil(FPL);
        fpl.arguments.insert(5, "--stream-budget=1000".to_owned());
        let un = reglages(&[("--stream-budget", "3977")]);
        let lancement = construire(&fpl, &contexte(JEU_SANS_ESPACE, &un, &[])).unwrap();
        assert_eq!(lancement.arguments[5..], ["--stream-budget=3977", "--", "-skipToIIS"]);
    }

    #[test]
    fn reglage_inconnu_refuse() {
        for (option, valeur) in [
            ("LARP_RESOLUTION", "1920x1080"),
            ("--lang", "fr"),
            ("LARP_FRAME_RATE", "60"),
            (VARIABLES_CODE_TIERS[1], "1"),
            (DATA_DIR, r"D:\ailleurs"),
        ] {
            let demandes = reglages(&[(option, valeur)]);
            let refus = construire(&profil(G7), &contexte(JEU_SANS_ESPACE, &demandes, &[])).unwrap_err();
            let attendu = Refus::OptionInconnue {
                profil: "G7".to_owned(),
                option: option.to_owned(),
            };
            assert_eq!(refus, attendu);
        }
    }

    #[test]
    fn variable_reservee_jamais_changee_par_un_reglage() {
        for reservee in RESERVEES {
            let mut g7 = profil(G7);
            g7.paquet.options_connues.push(reservee.to_owned());
            let demandes = reglages(&[(reservee, r"D:\JLVI\paquets\v1.2.3\Larp\data")]);
            let refus = construire(&g7, &contexte(JEU_SANS_ESPACE, &demandes, &[])).unwrap_err();
            assert!(matches!(refus, Refus::ChampInvalide { ref champ, .. } if champ == "options_connues"));
        }
    }

    #[test]
    fn code_tiers_refuse_sans_accord_du_profil() {
        for variable in VARIABLES_CODE_TIERS {
            let mut g7 = profil(G7);
            g7.variables.push((variable.to_owned(), r"D:\mods".to_owned()));
            let refus = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap_err();
            let attendu = Refus::CodeTiers {
                profil: "G7".to_owned(),
                variable: variable.to_owned(),
            };
            assert_eq!(refus, attendu);
            // Avec `code_tiers`, la variable passe et le profil est marqué.
            g7.code_tiers = true;
            let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
            assert_eq!(lancement.code_tiers, [variable]);
            assert_eq!(valeur_de(&lancement.variables, variable), r"D:\mods");
            assert_eq!(valeur_de(&lancement.variables, NO_MODS), "1");
        }
    }

    /// `LARP_WEATHER_FIX` (perte de la carte graphique, retiré par MiniXS) : jamais passé par un réglage de la machine,
    /// même connu du paquet ; posé par un profil qui autorise le code tiers, le lancement en donne l'avertissement,
    /// dans chaque langue, et seulement à `1`.
    #[test]
    fn variable_a_risque_jamais_par_la_machine_et_avertie_au_lancement() {
        use crate::textes::{Langue, dans_la_langue, texte_avec_dans};
        let mut g7 = profil(G7);
        g7.paquet.options_connues.push("LARP_WEATHER_FIX".to_owned());
        for valeur in ["1", "0"] {
            let machine = reglages(&[("LARP_WEATHER_FIX", valeur), ("LARP_UPSCALER", "dlss")]);
            assert!(reglages_de_la_machine(&g7, &machine).is_empty(), "{valeur}");
        }
        // Lancement ordinaire : aucun avertissement.
        let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert!(lancement.avertissements_risque().is_empty());
        g7.code_tiers = true;
        for (valeur, averti) in [("1", true), (" 1 ", true), ("0", false)] {
            let mut avec = g7.clone();
            avec.variables.push(("LARP_WEATHER_FIX".to_owned(), valeur.to_owned()));
            let lancement = construire(&avec, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
            for langue in Langue::TOUTES {
                let attendu = texte_avec_dans(
                    langue,
                    "avertissement.meteo_perte_carte",
                    &[("variable", "LARP_WEATHER_FIX")],
                );
                let lu = dans_la_langue(langue, || lancement.avertissements_risque());
                let attendus = if averti { vec![attendu] } else { Vec::new() };
                assert_eq!(lu, attendus, "{valeur:?} {langue:?}");
            }
        }
    }

    #[test]
    fn chemin_de_code_hors_du_paquet_est_du_code_tiers() {
        for variable in VARIABLES_CHEMIN_DE_CODE {
            // Dans le paquet : permis, et ce n'est pas du code tiers.
            let mut g7 = profil(G7);
            g7.variables.retain(|(nom, _)| nom != variable);
            g7.variables
                .push((variable.to_owned(), r"{paquet}\bin\dlss".to_owned()));
            let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
            assert!(lancement.code_tiers.is_empty(), "{variable}");
            // Hors du paquet, ou qui en sort par « .. » : refusé sans code_tiers.
            for valeur in [r"D:\dlss-perso", r"{paquet}\..\dlss-perso"] {
                let mut g7 = profil(G7);
                g7.variables.retain(|(nom, _)| nom != variable);
                g7.variables.push((variable.to_owned(), valeur.to_owned()));
                let refus = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap_err();
                assert_eq!(
                    refus,
                    Refus::CodeTiers {
                        profil: "G7".to_owned(),
                        variable: variable.to_owned(),
                    },
                    "{valeur}"
                );
                g7.code_tiers = true;
                let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
                assert_eq!(lancement.code_tiers, [variable], "{valeur}");
            }
        }
        // Le chemin final, lu par l'appelant, décide quand il est donné : ici une jonction mènerait hors du paquet.
        let g7 = profil(G7);
        let jamais = |_: &str| false;
        let refus = construire(
            &g7,
            &Contexte {
                dans_le_paquet: Some(&jamais),
                ..contexte(JEU_SANS_ESPACE, &[], &[])
            },
        )
        .unwrap_err();
        assert!(matches!(refus, Refus::CodeTiers { ref variable, .. } if variable == "LARP_DLSS_PATH"));
    }

    #[test]
    fn la_couche_recoit_les_chemins_finals_verifies() {
        let g7 = profil(G7);
        let finals = CheminsFinals {
            paquet: r"F:\Paquets\G7\Larp",
            donnees: r"F:\Copies\G7",
            cache: r"F:\Caches\G7",
            travail: r"F:\Travail\G7",
        };
        let lancement = construire(
            &g7,
            &Contexte {
                finals: Some(finals),
                ..contexte(JEU_SANS_ESPACE, &[], &[])
            },
        )
        .unwrap();
        assert_eq!(valeur_de(&lancement.variables, DATA_DIR), finals.donnees);
        assert_eq!(valeur_de(&lancement.variables, CACHE_DIR), finals.cache);
        assert_eq!(
            valeur_de(&lancement.variables, "LARP_DLSS_PATH"),
            r"F:\Paquets\G7\Larp\bin\dlss"
        );
        assert_eq!(lancement.donnees, PathBuf::from(finals.donnees));
        assert_eq!(lancement.cache, PathBuf::from(finals.cache));
        assert_eq!(lancement.dossier_de_travail, PathBuf::from(finals.travail));
        assert_eq!(lancement.exe, PathBuf::from(r"F:\Paquets\G7\Larp\bin\larp.exe"));
        // Les chemins du profil, jetons remplacés, restent connus (surveillance, messages).
        let sans = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(lancement.du_profil, sans.du_profil);
        assert_eq!(sans.du_profil.donnees, sans.donnees);
        assert_eq!(sans.du_profil.cache, sans.cache);
        assert_eq!(sans.du_profil.travail, sans.dossier_de_travail);
        // L'environnement complet porte les mêmes valeurs.
        assert!(
            lancement
                .environnement
                .contains(&(OsString::from(DATA_DIR), OsString::from(finals.donnees)))
        );
    }

    #[test]
    fn no_mods_different_de_un_refuse_sauf_code_tiers() {
        let mut g7 = profil(G7);
        g7.variables.push((NO_MODS.to_owned(), "0".to_owned()));
        let refus = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap_err();
        let attendu = format!("{NO_MODS}=0");
        assert!(matches!(refus, Refus::ChampInvalide { ref valeur, .. } if *valeur == attendu));
        g7.code_tiers = true;
        let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(lancement.code_tiers, [NO_MODS]);
    }

    #[test]
    fn chemins_de_donnees_et_de_cache_toujours_explicites() {
        // Une autre valeur que {donnees} ou {cache} contournerait S1 : refus.
        for (nom, valeur) in [
            (DATA_DIR, r"D:\JLVI\paquets\v1.2.3\Larp\data"),
            (CACHE_DIR, r"C:\autre-cache"),
        ] {
            let mut g7 = profil(G7);
            g7.variables.iter_mut().find(|(n, _)| n == nom).unwrap().1 = valeur.to_owned();
            let refus = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap_err();
            assert!(
                matches!(refus, Refus::ChampInvalide { ref champ, .. } if champ == "variables"),
                "{nom}"
            );
        }
        // Absentes du profil, elles sont ajoutées par JLVI avec les chemins résolus.
        let mut g7 = profil(G7);
        g7.variables.retain(|(n, _)| n != DATA_DIR && n != CACHE_DIR);
        let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        let cache = format!(r"{PKG_G7}\cache");
        assert_eq!(
            ajouts_jlvi(&lancement),
            [
                (DATA_DIR, r"D:\JLVI\paquets\play-g7-data"),
                (CACHE_DIR, cache.as_str()),
                (NO_MODS, "1")
            ]
        );
    }

    #[test]
    fn bindings_seulement_sous_les_donnees() {
        let mut g7 = profil(G7);
        g7.variables
            .push((MNK_BINDINGS.to_owned(), r"{donnees}\bindings.ini".to_owned()));
        let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(
            valeur_de(&lancement.variables, MNK_BINDINGS),
            r"D:\JLVI\paquets\play-g7-data\bindings.ini"
        );
        for ailleurs in [
            r"{jeu}\bindings.ini",
            r"D:\JLVI\paquets\play-g7-data-bis\bindings.ini",
            "{donnees}",
        ] {
            let mut g7 = profil(G7);
            g7.variables.push((MNK_BINDINGS.to_owned(), ailleurs.to_owned()));
            assert!(
                construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).is_err(),
                "{ailleurs}"
            );
        }
    }

    /// Touches propres au profil dans JLVI : `LARP_MNK_BINDINGS` pointe vers leur fichier, tenue par JLVI (même si le
    /// profil la pose) ; sans elles, rien ne change.
    #[test]
    fn touches_de_jlvi_tiennent_la_variable() {
        const TOUCHES: &str = r"D:\JLVI\touches\G7.ini";
        let sans = construire(&profil(G7), &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert!(!sans.variables.iter().any(|v| v.nom == MNK_BINDINGS));
        let avec_touches = |g7: &ProfilLancement| {
            construire(
                g7,
                &Contexte {
                    touches: Some(TOUCHES),
                    ..contexte(JEU_SANS_ESPACE, &[], &[])
                },
            )
        };
        let avec = avec_touches(&profil(G7)).unwrap();
        let posee: Vec<&Variable> = avec.variables.iter().filter(|v| v.nom == MNK_BINDINGS).collect();
        assert_eq!(posee.len(), 1);
        assert_eq!((posee[0].valeur.as_str(), posee[0].origine), (TOUCHES, Origine::Jlvi));
        // Le reste du lancement est celui sans touches.
        let autres = |l: &Lancement| -> Vec<(String, String)> {
            l.variables
                .iter()
                .filter(|v| v.nom != MNK_BINDINGS)
                .map(|v| (v.nom.clone(), v.valeur.clone()))
                .collect()
        };
        assert_eq!(autres(&avec), autres(&sans));
        // Une valeur du profil est remplacée : la variable n'est plus modifiable à la main.
        let mut g7 = profil(G7);
        g7.variables
            .push((MNK_BINDINGS.to_owned(), r"{donnees}\bindings.ini".to_owned()));
        let remplacee = avec_touches(&g7).unwrap();
        assert_eq!(valeur_de(&remplacee.variables, MNK_BINDINGS), TOUCHES);
        assert_eq!(remplacee.variables.iter().filter(|v| v.nom == MNK_BINDINGS).count(), 1);
        // Un chemin relatif n'est jamais donné à la couche.
        let mut relatif = Contexte {
            touches: Some(r"touches\G7.ini"),
            ..contexte(JEU_SANS_ESPACE, &[], &[])
        };
        assert!(construire(&profil(G7), &relatif).is_err());
        relatif.touches = None;
        assert!(construire(&profil(G7), &relatif).is_ok());
    }

    #[test]
    fn jetons_inconnus_ou_mal_places_refuses() {
        let cas: [(&str, &str); 6] = [
            ("donnees", r"{racine}\donnees\{inconnu}"),
            ("donnees", r"{jeu}\data"),
            ("donnees", r"D:\copie}"),
            ("cache", r"{donnees}\cache"),
            ("dossier_de_travail", r"{jeu}\travail"),
            ("arguments", "{paquet"),
        ];
        for (champ, modele) in cas {
            let mut g7 = profil(G7);
            match champ {
                "donnees" => g7.donnees = modele.to_owned(),
                "cache" => g7.cache = modele.to_owned(),
                "dossier_de_travail" => g7.dossier_de_travail = Some(modele.to_owned()),
                _ => g7.arguments.push(modele.to_owned()),
            }
            let refus = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap_err();
            let attendu = Refus::ChampInvalide {
                profil: "G7".to_owned(),
                champ: champ.to_owned(),
                valeur: modele.to_owned(),
            };
            assert_eq!(refus, attendu);
        }
    }

    #[test]
    fn valeurs_passees_telles_quelles_sans_relecture() {
        // Un dossier de paquet qui contient un jeton n'est pas relu (S12), et la barre finale n'est pas doublée.
        let mut g7 = profil(G7);
        g7.paquet.dossier = r"D:\paquet{nom}\".to_owned();
        g7.variables
            .push(("LARP_PROMPTS_X".to_owned(), "%USERPROFILE% $env:X `whoami`".to_owned()));
        let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(lancement.cache, PathBuf::from(r"D:\paquet{nom}\cache"));
        assert_eq!(lancement.exe, PathBuf::from(r"D:\paquet{nom}\bin\larp.exe"));
        assert_eq!(
            valeur_de(&lancement.variables, "LARP_PROMPTS_X"),
            "%USERPROFILE% $env:X `whoami`"
        );
    }

    #[test]
    fn dossier_de_travail_par_defaut_et_jeu_du_profil() {
        let mut g7 = profil(G7);
        g7.dossier_de_travail = None;
        g7.jeu = Some(r"F:\Autre jeu".to_owned());
        let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(
            lancement.dossier_de_travail,
            PathBuf::from(format!(r"{RACINE}\travail\G7"))
        );
        assert_eq!(lancement.arguments[1], r"F:\Autre jeu\game_scarlett_master.exe");
        assert_eq!(lancement.ligne_de_commande().split(' ').nth(1), Some(r#""F:\Autre"#));
    }

    /// Modification d'un profil de test.
    type Modificateur<'a> = &'a dyn Fn(&mut ProfilLancement);

    fn refus_de(modifier: Modificateur<'_>, jeu_lu: Option<&str>) -> Refus {
        let mut g7 = profil(G7);
        modifier(&mut g7);
        let contexte = Contexte {
            racine: RACINE,
            jeu_lu,
            ..Contexte::default()
        };
        construire(&g7, &contexte).unwrap_err()
    }

    #[test]
    fn champs_manquants_ou_invalides_refuses() {
        let g7 = || "G7".to_owned();
        let jeu = Some(JEU_SANS_ESPACE);
        assert_eq!(
            refus_de(&|_| {}, None),
            Refus::ChampManquant {
                profil: g7(),
                champ: "jeu".to_owned()
            }
        );
        assert_eq!(
            refus_de(&|p| p.donnees = "  ".to_owned(), jeu),
            Refus::DossierVide { profil: g7() }
        );
        let invalides: [(Modificateur<'_>, &str); 10] = [
            (&|p| p.donnees = "play-g7-data".to_owned(), "donnees"),
            (&|p| p.donnees = "D:play-g7-data".to_owned(), "donnees"),
            (&|p| p.cache = r"\cache".to_owned(), "cache"),
            (&|p| p.paquet.exe = r"..\larp.exe".to_owned(), "paquet.exe"),
            (&|p| p.paquet.exe = r"C:\larp.exe".to_owned(), "paquet.exe"),
            (&|p| p.paquet.exe = r"bin\larp.dll".to_owned(), "paquet.exe"),
            (&|p| p.paquet.famille = "victory".to_owned(), "paquet.famille"),
            (&|p| p.nom = r"..\G7".to_owned(), "nom"),
            (
                &|p| p.variables.push(("larp_frame_rate".to_owned(), "60".to_owned())),
                "variables",
            ),
            (
                &|p| p.variables.push(("LARP_TRAINER".to_owned(), "0".to_owned())),
                "variables",
            ),
        ];
        for (modifier, champ) in invalides {
            match refus_de(modifier, jeu) {
                Refus::ChampInvalide { champ: vu, .. } => assert_eq!(vu, champ),
                autre => panic!("{champ} : refus inattendu {autre:?}"),
            }
        }
        let nul = refus_de(&|p| p.variables.push(("LARP_X".to_owned(), "a\0b".to_owned())), jeu);
        assert!(matches!(nul, Refus::ChampInvalide { ref champ, .. } if champ == "variables"));
        let sans_arguments = refus_de(&|p| p.arguments.clear(), jeu);
        assert!(matches!(sans_arguments, Refus::ChampManquant { ref champ, .. } if champ == "arguments"));
    }

    #[test]
    fn effacement_casse_ignoree() {
        for nom in [
            "LARP_X",
            "larp_x",
            "Larp_Mods_Dir",
            "VICTORY_",
            "victory_a",
            "MINIVI_B",
            "Minivi_c",
        ] {
            assert!(est_effacee(OsStr::new(nom)), "{nom}");
        }
        for nom in ["LARPX", "XLARP_A", "LARP", "VICTORYA", "MINI_VI", "PATH", "=C:", ""] {
            assert!(!est_effacee(OsStr::new(nom)), "{nom}");
        }
    }

    #[test]
    fn game_dir_premiere_ligne_sans_bom_ni_espaces() {
        assert_eq!(
            lire_game_dir("\u{feff}  E:\\Jeux\\GTAVI  \r\nautre\r\n"),
            Some(r"E:\Jeux\GTAVI")
        );
        assert_eq!(lire_game_dir("E:\\Jeux\\GTAVI"), Some(r"E:\Jeux\GTAVI"));
        assert_eq!(lire_game_dir("\u{feff}\r\nE:\\Jeux"), None);
        assert_eq!(lire_game_dir(""), None);
    }

    #[test]
    fn citation_selon_windows() {
        let mut ligne = String::new();
        for argument in ["simple", "", "a b", r"fin\", r"a b\", r#"a"b"#, r#"c:\x\"y"#] {
            citer(argument, &mut ligne);
            ligne.push('|');
        }
        assert_eq!(ligne, r#"simple|""|"a b"|fin\|"a b\\"|"a\"b"|"c:\x\\\"y"|"#);
    }

    #[test]
    fn messages_en_francais() {
        for cle in [
            "refus.profil_invalide",
            "raison.champ_invalide",
            "raison.champ_manquant",
            "refus.dossier_vide",
            "refus.option_inconnue",
            "refus.code_tiers",
        ] {
            assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
        }
        let profil = || "G7".to_owned();
        let code_tiers = Refus::CodeTiers {
            profil: profil(),
            variable: VARIABLES_CODE_TIERS[0].to_owned(),
        };
        let tous = [
            Refus::ChampInvalide {
                profil: profil(),
                champ: "donnees".to_owned(),
                valeur: "x".to_owned(),
            },
            Refus::ChampManquant {
                profil: profil(),
                champ: "jeu".to_owned(),
            },
            Refus::DossierVide { profil: profil() },
            Refus::OptionInconnue {
                profil: profil(),
                option: "--lang".to_owned(),
            },
            code_tiers.clone(),
        ];
        for refus in tous {
            let message = refus.to_string();
            assert!(message.starts_with("Refus\u{a0}:"), "{message}");
            assert!(message.contains("G7"), "{message}");
            assert!(
                !message.contains('{') && !message.contains("texte manquant"),
                "{message}"
            );
        }
        assert_eq!(
            code_tiers.message(),
            format!(
                "Refus\u{a0}: la variable {} active du code tiers, et le profil G7 ne l'autorise pas (champ \
                 code_tiers).",
                VARIABLES_CODE_TIERS[0]
            )
        );
    }

    /// Fonctions de la couche JLVI reprises de MiniXS v2.1.2 : JLVI ne pose `LARP_FOV=0`, `LARP_LAUNCHER_SYNC=1` et le
    /// chemin de la synchro qu'à une couche qui les lit ; G7 et les paquets sans ces fonctions ne reçoivent rien de plus.
    #[test]
    fn fonctions_de_la_couche_posees_seulement_si_elle_les_lit() {
        let toutes = FonctionsCouche {
            champ_de_vision: true,
            synchro_f10: true,
            ..FonctionsCouche::default()
        };
        let avec = |profil: &ProfilLancement, fonctions| {
            construire(
                profil,
                &Contexte {
                    fonctions,
                    ..contexte(JEU_SANS_ESPACE, &[], &[])
                },
            )
            .unwrap()
        };
        let ajouts = |lancement: &Lancement| -> Vec<(String, String)> {
            lancement
                .variables
                .iter()
                .filter(|v| v.origine == Origine::Jlvi && [FOV, SYNCHRO, CHEMIN_SYNCHRO].contains(&v.nom.as_str()))
                .map(|v| (v.nom.clone(), v.valeur.clone()))
                .collect()
        };
        for json in [G7, VODKA] {
            assert_eq!(ajouts(&avec(&profil(json), FonctionsCouche::default())), Vec::new());
        }
        let mut vodka = profil(VODKA);
        assert_eq!(
            ajouts(&avec(&vodka, toutes)),
            [
                (FOV.to_owned(), "0".to_owned()),
                (SYNCHRO.to_owned(), "1".to_owned()),
                (CHEMIN_SYNCHRO.to_owned(), format!(r"{RACINE}\f10-sync\VODKA.json")),
            ]
        );
        // Une vue du champ de vision choisie : le crochet reste ; le profil coupe la synchro : aucun chemin ; une valeur
        // du profil pour le chemin est remplacée par celui de JLVI.
        vodka
            .variables
            .push(("LARP_FOV_FIRST_VEHICLE".to_owned(), "100".to_owned()));
        vodka
            .variables
            .push((CHEMIN_SYNCHRO.to_owned(), r"D:\ailleurs.json".to_owned()));
        let lancement = avec(&vodka, toutes);
        assert_eq!(valeur_de(&lancement.variables, FOV), "");
        assert_eq!(
            valeur_de(&lancement.variables, CHEMIN_SYNCHRO),
            format!(r"{RACINE}\f10-sync\VODKA.json")
        );
        vodka.variables.push((SYNCHRO.to_owned(), "0".to_owned()));
        let lancement = avec(&vodka, toutes);
        assert_eq!(valeur_de(&lancement.variables, SYNCHRO), "0");
        assert!(!lancement.variables.iter().any(|v| v.nom == CHEMIN_SYNCHRO));
        // Seulement le champ de vision.
        let fov_seul = FonctionsCouche {
            champ_de_vision: true,
            synchro_f10: false,
            ..FonctionsCouche::default()
        };
        assert_eq!(
            ajouts(&avec(&profil(VODKA), fov_seul)),
            [(FOV.to_owned(), "0".to_owned())]
        );
        // Un réglage de la machine ne peut pas poser la synchro.
        let mut g7 = profil(G7);
        g7.paquet.options_connues.push(CHEMIN_SYNCHRO.to_owned());
        assert!(reglages_de_la_machine(&g7, &reglages(&[(CHEMIN_SYNCHRO, r"D:\x.json")])).is_empty());
    }

    /// La couche ne lit qu'un nombre dans `LARP_UPSCALER_SCALE` : une échelle nommée d'un profil écrit à la main part en
    /// nombre ; un nombre passe tel quel.
    #[test]
    fn echelle_de_rendu_nommee_donnee_en_nombre() {
        for (valeur, attendue) in [("quality", "0.667"), ("ultra performance", "0.33"), ("0.58", "0.58")] {
            let mut g7 = profil(G7);
            g7.variables.push(("LARP_UPSCALER_SCALE".to_owned(), valeur.to_owned()));
            let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
            assert_eq!(
                valeur_de(&lancement.variables, "LARP_UPSCALER_SCALE"),
                attendue,
                "{valeur}"
            );
        }
    }

    /// Curseur caché à la manette : l'ancien nom de MiniXS suit le nom de vodka 0.6.3, pour une couche qui ne lit que
    /// lui ; posé lui-même par le profil, il est gardé.
    #[test]
    fn ancien_nom_du_curseur_cache_pose_avec_le_nouveau() {
        let mut vodka = profil(VODKA);
        vodka
            .variables
            .push(("LARP_HIDE_PAD_CURSOR".to_owned(), "1".to_owned()));
        let lancement = construire(&vodka, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        let ancien = lancement
            .variables
            .iter()
            .find(|v| v.nom == "LARP_GAMEPAD_HIDE_CURSOR")
            .expect("ancien nom posé");
        assert_eq!((ancien.valeur.as_str(), ancien.origine), ("1", Origine::Jlvi));
        vodka
            .variables
            .push(("LARP_GAMEPAD_HIDE_CURSOR".to_owned(), "0".to_owned()));
        let lancement = construire(&vodka, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(valeur_de(&lancement.variables, "LARP_GAMEPAD_HIDE_CURSOR"), "0");
        assert!(
            construire(&profil(G7), &contexte(JEU_SANS_ESPACE, &[], &[]))
                .unwrap()
                .variables
                .iter()
                .all(|v| v.nom != "LARP_GAMEPAD_HIDE_CURSOR")
        );
    }

    /// Captures F12 : un dossier dans le jeu ou dans le paquet est refusé au lancement, même écrit à la main.
    #[test]
    fn captures_jamais_dans_le_jeu_ni_le_paquet() {
        for dossier in [
            format!(r"{JEU_SANS_ESPACE}\captures"),
            JEU_SANS_ESPACE.to_owned(),
            r"{jeu}\captures".to_owned(),
            r"{paquet}\captures".to_owned(),
            format!(r"{PKG_G7}\captures"),
        ] {
            let mut g7 = profil(G7);
            g7.variables.push((CAPTURES.to_owned(), dossier.clone()));
            let refus = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap_err();
            assert!(
                matches!(refus, Refus::ChampInvalide { ref champ, .. } if champ == "variables"),
                "{dossier} : {refus:?}"
            );
        }
        let mut g7 = profil(G7);
        g7.variables
            .push((CAPTURES.to_owned(), r"{racine}\captures\{nom}".to_owned()));
        let lancement = construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])).unwrap();
        assert_eq!(
            valeur_de(&lancement.variables, CAPTURES),
            format!(r"{RACINE}\captures\G7")
        );
    }

    /// Mode diagnostic (lanceur 0.4.0) : éteint par défaut, rien n'est posé ; allumé, `LARP_DIAGNOSTIC=1`, le journal
    /// des plantages et les minidumps vont dans le dossier du profil, chacun seulement pour une couche qui le lit.
    #[test]
    fn mode_diagnostic_pose_par_jlvi() {
        let dossier = r"E:\JLVI-test\journaux\diagnostic\G7";
        let toutes = FonctionsCouche {
            diagnostic: true,
            journal_plantages: true,
            minidumps: true,
            ..FonctionsCouche::default()
        };
        let avec = |diagnostic: Option<&str>, fonctions| {
            construire(
                &profil(G7),
                &Contexte {
                    fonctions,
                    diagnostic,
                    ..contexte(JEU_SANS_ESPACE, &[], &[])
                },
            )
        };
        let eteint = avec(None, toutes).unwrap();
        assert!(!en_mode_diagnostic(&eteint));
        for nom in [DIAGNOSTIC, JOURNAL_PLANTAGES, MINIDUMPS] {
            assert!(
                eteint.variables.iter().all(|v| v.nom != nom),
                "{nom} posée sans le mode diagnostic"
            );
        }
        let allume = avec(Some(dossier), toutes).unwrap();
        assert!(en_mode_diagnostic(&allume));
        assert_eq!(valeur_de(&allume.variables, DIAGNOSTIC), "1");
        assert_eq!(
            valeur_de(&allume.variables, JOURNAL_PLANTAGES),
            format!(r"{dossier}\{NOM_JOURNAL_PLANTAGES}")
        );
        assert_eq!(valeur_de(&allume.variables, MINIDUMPS), dossier);
        assert!(allume.code_tiers.is_empty());
        // Une couche qui ne lit pas ces variables n'en reçoit aucune.
        let ancienne = avec(Some(dossier), FonctionsCouche::default()).unwrap();
        assert!(!en_mode_diagnostic(&ancienne));
        // Un dossier relatif est refusé.
        assert!(avec(Some("journaux"), toutes).is_err());
    }

    /// Script hooks de la page Mods : une liste vide ne pose rien ; une liste est posée pour une couche qui la lit,
    /// séparée par `;`, et le lancement est marqué « code tiers ». Écrite à la main sans `code_tiers`, elle est refusée.
    #[test]
    fn script_hooks_de_la_page_mods() {
        let fonctions = FonctionsCouche {
            script_hooks: true,
            ..FonctionsCouche::default()
        };
        let hooks = vec![
            r"E:\JLVI-test\mods\G7\a.dll".to_owned(),
            r"E:\JLVI-test\mods\G7\B\b.asi".to_owned(),
        ];
        let avec = |hooks: &[String], fonctions| {
            construire(
                &profil(G7),
                &Contexte {
                    fonctions,
                    script_hooks: hooks,
                    ..contexte(JEU_SANS_ESPACE, &[], &[])
                },
            )
        };
        let vide = avec(&[], fonctions).unwrap();
        assert!(vide.variables.iter().all(|v| v.nom != SCRIPT_HOOKS));
        assert_eq!(script_hooks_poses(&vide), 0);
        assert!(vide.code_tiers.is_empty());
        let deux = avec(&hooks, fonctions).unwrap();
        assert_eq!(valeur_de(&deux.variables, SCRIPT_HOOKS), hooks.join(";"));
        assert_eq!(script_hooks_poses(&deux), 2);
        assert_eq!(deux.code_tiers, [SCRIPT_HOOKS]);
        // LARP_NO_MODS reste à 1 : la couche ne parcourt aucun dossier d'elle-même.
        assert_eq!(valeur_de(&deux.variables, NO_MODS), "1");
        // Couche sans la fonction : rien.
        assert_eq!(
            script_hooks_poses(&avec(&hooks, FonctionsCouche::default()).unwrap()),
            0
        );
        // Chemin relatif ou avec `;` : refus.
        assert!(avec(&["a.dll".to_owned()], fonctions).is_err());
        assert!(avec(&[r"E:\x;y.dll".to_owned()], fonctions).is_err());
        // Posée à la main dans le profil, sans code_tiers : refusée comme le reste du code tiers.
        let mut g7 = profil(G7);
        g7.variables.push((SCRIPT_HOOKS.to_owned(), r"E:\x.dll".to_owned()));
        assert!(matches!(
            construire(&g7, &contexte(JEU_SANS_ESPACE, &[], &[])),
            Err(Refus::CodeTiers { .. })
        ));
    }
}
