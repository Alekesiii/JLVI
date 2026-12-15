//! Profils de jeu, `<racine>\profils\<nom>.json` (tâche T12, règles S1, S5 et S6).
//!
//! - [`lire_profil`] lit un profil et le valide selon `exemples\profils\FORMAT.md`, avec les mêmes règles que
//!   `outils\tester-profils.ps1` : champs obligatoires, aucun champ inconnu ni en double, types, puis valeurs (nom,
//!   paquet, empreinte, chemins et jetons, variables, arguments), code tiers (S5), `LARP_DATA_DIR` et
//!   `LARP_CACHE_DIR` (S6), et isolement des dossiers où la couche écrit (S1, S7), comparé sur le texte. Le premier
//!   problème trouvé est rendu en français ([`Erreur`], textes de `textes\fr.json`).
//! - [`ecrire_profil`] valide puis écrit le profil de façon atomique ([`crate::config::ecrire_atomique`]).
//! - Une copie des sauvegardes par profil, et par famille de paquet : [`verifier_copies_distinctes`] refuse deux
//!   profils sur la même copie (ou l'une dans l'autre) ; la marque [`MARQUE_FAMILLE`], posée dans la copie par
//!   [`marquer_famille_copie`], fait ensuite refuser un paquet d'une autre famille ([`verifier_famille_copie`]).
//!   Une copie sans marque (faite avant JLVI) n'est marquée qu'après [`verifier_forme_copie`] : sinon elle est
//!   refusée sans être touchée.
//! - [`Profil::developper`] remplace les jetons `{paquet}`, `{jeu}`, `{donnees}`, `{cache}`, `{racine}`, `{nom}` et
//!   `{travail}` en une seule passe : une valeur insérée n'est jamais relue (S12).
//!
//! Le chemin final (jonctions suivies) et les dossiers partagés avec d'autres lanceurs restent l'affaire de
//! [`crate::chemins`] (T11) et de [`crate::gardes`] (T1A), avant chaque lancement.

use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{
    self, Erreur, Json, Objet, Relation, champ_invalide, champ_manquant, chemin_absolu_attendu, chemin_texte,
    est_chemin_absolu, est_chemin_reseau, est_nom_court, est_nom_de_profil, est_nom_reserve_windows,
    nom_de_profil_invalide, relation,
};

/// Version du format des profils.
pub const FORMAT_PROFIL: u64 = 1;

/// Seuil par défaut du contrôle « shaders prêts » (`pipelines_minimum`).
pub const PIPELINES_MINIMUM_PAR_DEFAUT: u64 = 50_000;

/// Dossier de travail par défaut (`dossier_de_travail`).
pub const TRAVAIL_PAR_DEFAUT: &str = "{travail}";

/// Deuxième argument obligatoire : l'exe du jeu.
pub const TITRE_DU_JEU: &str = r"{jeu}\game_scarlett_master.exe";

/// Fichier du paquet qui donne le dossier du jeu quand le profil n'a pas de champ `jeu`.
pub const FICHIER_DOSSIER_JEU: &str = "game-dir.txt";

/// Marque posée dans une copie des sauvegardes : la famille de paquet pour laquelle la copie a été faite.
pub const MARQUE_FAMILLE: &str = ".jlvi-famille";

/// Jetons permis (voir `FORMAT.md`).
pub const JETONS: [&str; 7] = ["paquet", "jeu", "donnees", "cache", "racine", "nom", "travail"];

/// Variables de code tiers, interdites sans `"code_tiers": true` (S5).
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

const CHAMPS: [&str; 18] = [
    "format",
    "nom",
    "libelle",
    "origine",
    "paquet",
    "jeu",
    "donnees",
    "source_des_sauvegardes",
    "dossiers_proteges",
    "cache",
    "dossier_de_travail",
    "prereglage",
    "pipelines_minimum",
    "prefixe_journal",
    "variables",
    "arguments",
    "code_tiers",
    "notes",
];
const OBLIGATOIRES: [&str; 9] = [
    "format",
    "nom",
    "libelle",
    "paquet",
    "donnees",
    "source_des_sauvegardes",
    "cache",
    "variables",
    "arguments",
];
const CHAMPS_PAQUET: [&str; 7] = [
    "dossier",
    "exe",
    "famille",
    "sha256_debut",
    "sha256",
    "options_connues",
    "dll_attendues",
];
const OBLIGATOIRES_PAQUET: [&str; 4] = ["dossier", "exe", "famille", "sha256_debut"];

/// Famille d'un paquet : elle décide des réglages par défaut et des interdits (annexe B du cahier des charges).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Famille {
    Larp,
    Vodka,
    Jlvi,
    Minixs,
}

impl Famille {
    /// Toutes les familles, dans l'ordre de `FORMAT.md`.
    pub const TOUTES: [Famille; 4] = [Famille::Larp, Famille::Vodka, Famille::Jlvi, Famille::Minixs];

    /// Nom de la famille dans les profils.
    pub fn nom(self) -> &'static str {
        match self {
            Famille::Larp => "larp",
            Famille::Vodka => "vodka",
            Famille::Jlvi => "jlvi",
            Famille::Minixs => "minixs",
        }
    }

    /// Famille de ce nom, casse comprise.
    pub fn depuis_nom(nom: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|f| f.nom() == nom)
    }
}

/// Préréglage de l'annexe A auquel correspondent les variables et les arguments (indication en v1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prereglage {
    Leger,
    Net,
    Qualite,
    SansGeneration,
    Personnalise,
}

impl Prereglage {
    /// Tous les préréglages, dans l'ordre de l'annexe A.
    pub const TOUS: [Prereglage; 5] = [
        Prereglage::Leger,
        Prereglage::Net,
        Prereglage::Qualite,
        Prereglage::SansGeneration,
        Prereglage::Personnalise,
    ];

    /// Nom du préréglage dans les profils.
    pub fn nom(self) -> &'static str {
        match self {
            Prereglage::Leger => "leger",
            Prereglage::Net => "net",
            Prereglage::Qualite => "qualite",
            Prereglage::SansGeneration => "sans-generation",
            Prereglage::Personnalise => "personnalise",
        }
    }

    /// Préréglage de ce nom, casse comprise.
    pub fn depuis_nom(nom: &str) -> Option<Self> {
        Self::TOUS.into_iter().find(|p| p.nom() == nom)
    }
}

/// Paquet de la couche (`paquet` du profil). Les chemins restent des textes, tels qu'écrits dans le profil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paquet {
    /// Dossier du paquet, ouvert en lecture seule (S7).
    pub dossier: String,
    /// Exe de la couche, relatif au paquet (`bin\larp.exe`).
    pub exe: String,
    pub famille: Famille,
    /// Début attendu de l'empreinte SHA-256 de l'exe : 16 caractères hexadécimaux minuscules.
    pub sha256_debut: String,
    /// Empreinte complète relevée à l'enregistrement : 64 caractères hexadécimaux minuscules.
    pub sha256: Option<String>,
    /// Variables (`LARP_…`) ou options (`--…`) que le paquet accepte.
    pub options_connues: Option<Vec<String>>,
    /// DLL présentes à côté de l'exe lors de l'enregistrement (S5).
    pub dll_attendues: Option<Vec<String>>,
}

/// Profil de jeu validé. Les champs suivent `FORMAT.md` ; un champ facultatif absent vaut `None`, et les méthodes
/// donnent sa valeur par défaut. Les chemins modèles (`donnees`, `cache`, `dossier_de_travail`) gardent leurs jetons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profil {
    pub nom: String,
    pub libelle: String,
    pub origine: Option<String>,
    pub paquet: Paquet,
    pub jeu: Option<String>,
    pub donnees: String,
    pub source_des_sauvegardes: String,
    pub dossiers_proteges: Option<Vec<String>>,
    pub cache: String,
    pub dossier_de_travail: Option<String>,
    pub prereglage: Option<Prereglage>,
    pub pipelines_minimum: Option<u64>,
    pub prefixe_journal: Option<String>,
    /// Variables d'environnement, dans l'ordre du fichier.
    pub variables: Vec<(String, String)>,
    pub arguments: Vec<String>,
    pub code_tiers: Option<bool>,
    pub notes: Option<Vec<String>>,
}

/// État de la marque de famille d'une copie des sauvegardes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatCopie {
    /// La copie porte la marque de la famille du paquet du profil.
    Marquee,
    /// La copie ne porte aucune marque (copie faite avant JLVI, par exemple par les scripts actuels).
    NonMarquee,
}

/// Résultat de la lecture d'un dossier de profils : les profils valides, et les fichiers refusés avec leur raison.
#[derive(Debug, Default)]
pub struct LectureProfils {
    pub profils: Vec<Profil>,
    pub erreurs: Vec<(PathBuf, Erreur)>,
}

// ---------------------------------------------------------------------------------------------------------------
// Lecture

/// Lit et valide un profil. Le nom du fichier sans `.json` doit être égal au champ `nom` (casse ignorée).
pub fn lire_profil(fichier: &Path) -> Result<Profil, Erreur> {
    let octets = fs::read(fichier).map_err(|e| config::erreur_lecture(fichier, &e))?;
    let texte = String::from_utf8(octets).map_err(|e| config::erreur_lecture(fichier, &e))?;
    lire_texte(&texte, fichier)
}

/// Valide un profil déjà lu ; `fichier` sert aux messages et au contrôle du nom.
pub fn lire_texte(texte: &str, fichier: &Path) -> Result<Profil, Erreur> {
    let json = config::analyser_json(texte, fichier)?;
    let tige = fichier
        .file_stem()
        .map(|t| t.to_string_lossy().into_owned())
        .unwrap_or_default();
    let profil = depuis_json(&json).map_err(|raison| {
        let nom = match &json {
            Json::Objet(champs) => champs
                .iter()
                .find(|(champ, _)| champ == "nom")
                .and_then(|(_, valeur)| valeur.comme_texte())
                .filter(|nom| !nom.trim().is_empty()),
            _ => None,
        };
        invalide(nom.unwrap_or(&tige), raison)
    })?;
    profil.valider()?;
    if !profil.nom.eq_ignore_ascii_case(&tige) {
        let nom_fichier = fichier
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Err(profil.invalide(
            Erreur::nouvelle("raison.nom_fichier")
                .avec("valeur", profil.nom.as_str())
                .avec("fichier", nom_fichier),
        ));
    }
    Ok(profil)
}

/// Lit tous les `*.json` du dossier, dans l'ordre des noms de fichiers.
///
/// Un profil invalide va dans `erreurs`. Si deux profils ont la même copie des sauvegardes (ou l'une dans l'autre),
/// le second dans l'ordre des fichiers est refusé (`raison.copie_partagee`). `racine` sert à développer
/// `{racine}` ; sans elle, deux copies sous `{racine}` se comparent sur leur modèle.
pub fn lire_dossier(dossier: &Path, racine: Option<&Path>) -> Result<LectureProfils, Erreur> {
    let mut fichiers: Vec<PathBuf> = fs::read_dir(dossier)
        .map_err(|e| config::erreur_lecture(dossier, &e))?
        .filter_map(Result::ok)
        .map(|entree| entree.path())
        .filter(|chemin| chemin.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) && chemin.is_file())
        .collect();
    fichiers.sort();
    let mut lus = Vec::new();
    let mut erreurs = Vec::new();
    for fichier in fichiers {
        match lire_profil(&fichier) {
            Ok(profil) => lus.push((fichier, profil)),
            Err(erreur) => erreurs.push((fichier, erreur)),
        }
    }
    let mut conflits = {
        let profils: Vec<&Profil> = lus.iter().map(|(_, p)| p).collect();
        conflits_de_copie(&profils, racine)
    };
    let mut profils = Vec::new();
    for (i, (fichier, profil)) in lus.into_iter().enumerate() {
        match conflits.iter().position(|(j, _)| *j == i) {
            Some(k) => erreurs.push((fichier, conflits.swap_remove(k).1)),
            None => profils.push(profil),
        }
    }
    Ok(LectureProfils { profils, erreurs })
}

/// Refuse deux profils sur la même copie des sauvegardes, ou une copie dans une autre (S1 : chaque profil joue sur
/// sa propre copie). Rend une erreur par profil en conflit avec un profil qui le précède dans la liste.
pub fn verifier_copies_distinctes(profils: &[Profil], racine: Option<&Path>) -> Vec<Erreur> {
    let profils: Vec<&Profil> = profils.iter().collect();
    conflits_de_copie(&profils, racine)
        .into_iter()
        .map(|(_, e)| e)
        .collect()
}

fn conflits_de_copie(profils: &[&Profil], racine: Option<&Path>) -> Vec<(usize, Erreur)> {
    let racine = racine.map(chemin_texte);
    let copies: Vec<String> = profils
        .iter()
        .map(|p| p.developper_chemin(&p.donnees, racine.as_deref()))
        .collect();
    let mut conflits = Vec::new();
    for (i, profil) in profils.iter().enumerate() {
        let autres: Vec<&str> = profils[..i]
            .iter()
            .zip(&copies)
            .filter(|(_, copie)| relation(&copies[i], copie).is_some())
            .map(|(autre, _)| autre.nom.as_str())
            .collect();
        if !autres.is_empty() {
            let raison = Erreur::nouvelle("raison.copie_partagee")
                .avec("chemin", copies[i].as_str())
                .avec("liste", autres.join(", "));
            conflits.push((i, profil.invalide(raison)));
        }
    }
    conflits
}

fn invalide(profil: &str, raison: Erreur) -> Erreur {
    Erreur::nouvelle("refus.profil_invalide")
        .avec("profil", profil)
        .avec_raison("raison", raison)
}

/// Types et champs : chaque erreur est une raison (`raison.*`).
fn depuis_json(json: &Json) -> Result<Profil, Erreur> {
    let racine = Objet::racine(json)?;
    racine.controler(&CHAMPS, &OBLIGATOIRES)?;
    let paquet = racine.objet("paquet")?.ok_or_else(|| champ_manquant("paquet"))?;
    paquet.controler(&CHAMPS_PAQUET, &OBLIGATOIRES_PAQUET)?;

    let format = racine.entier("format")?.ok_or_else(|| champ_manquant("format"))?;
    if format != FORMAT_PROFIL {
        return Err(champ_invalide("format", format.to_string()));
    }
    let nom = racine.texte_obligatoire("nom")?.to_owned();
    let libelle = racine.texte_obligatoire("libelle")?.to_owned();
    let origine = racine.texte("origine")?.map(str::to_owned);

    let famille = paquet.texte_obligatoire("famille")?;
    let paquet = Paquet {
        dossier: paquet.texte_obligatoire("dossier")?.to_owned(),
        // Sous Linux, `bin\larp.exe` (profil écrit sous Windows) devient `bin/larp.exe`.
        exe: exe_local(paquet.texte_obligatoire("exe")?),
        famille: Famille::depuis_nom(famille).ok_or_else(|| champ_invalide("paquet.famille", famille))?,
        sha256_debut: paquet.texte_obligatoire("sha256_debut")?.to_owned(),
        sha256: paquet.texte("sha256")?.map(str::to_owned),
        options_connues: paquet.liste_de_textes("options_connues")?,
        dll_attendues: paquet.liste_de_textes("dll_attendues")?,
    };

    let jeu = racine.texte("jeu")?.map(str::to_owned);
    let donnees = racine.texte_obligatoire("donnees")?.to_owned();
    let source_des_sauvegardes = racine.texte_obligatoire("source_des_sauvegardes")?.to_owned();
    let dossiers_proteges = racine.liste_de_textes("dossiers_proteges")?;
    let cache = racine.texte_obligatoire("cache")?.to_owned();
    let dossier_de_travail = racine.texte("dossier_de_travail")?.map(str::to_owned);
    let prereglage = match racine.texte("prereglage")? {
        None => None,
        Some(texte) => Some(Prereglage::depuis_nom(texte).ok_or_else(|| champ_invalide("prereglage", texte))?),
    };
    let pipelines_minimum = racine.entier("pipelines_minimum")?;
    let prefixe_journal = racine.texte("prefixe_journal")?.map(str::to_owned);

    let objet_variables = racine.objet("variables")?.ok_or_else(|| champ_manquant("variables"))?;
    objet_variables.controler_doubles()?;
    let variables = objet_variables
        .entrees()
        .iter()
        .map(|(nom, valeur)| match valeur {
            Json::Texte(texte) => Ok((nom.clone(), texte.clone())),
            _ => Err(Erreur::nouvelle("raison.type_texte").avec("champ", objet_variables.nom(nom))),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let arguments = racine
        .liste_de_textes("arguments")?
        .ok_or_else(|| champ_manquant("arguments"))?;
    let code_tiers = racine.booleen("code_tiers")?;
    let notes = racine.liste_de_textes("notes")?;

    Ok(Profil {
        nom,
        libelle,
        origine,
        paquet,
        jeu,
        donnees,
        source_des_sauvegardes,
        dossiers_proteges,
        cache,
        dossier_de_travail,
        prereglage,
        pipelines_minimum,
        prefixe_journal,
        variables,
        arguments,
        code_tiers,
        notes,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Écriture

/// Valide puis écrit le profil dans `<dossier>\<nom en minuscules>.json`, de façon atomique ; le dossier est créé
/// s'il manque.
///
/// Refus : profil invalide ; dossier dans le dossier du jeu ou du paquet du profil (S7) ; copie des sauvegardes déjà
/// prise par un autre profil du dossier (`raison.copie_partagee`). Rend le chemin du fichier écrit.
pub fn ecrire_profil(dossier: &Path, profil: &Profil, racine: Option<&Path>) -> Result<PathBuf, Erreur> {
    profil.valider()?;
    let dossier_texte = chemin_texte(dossier);
    if let Some(jeu) = &profil.jeu
        && matches!(relation(&dossier_texte, jeu), Some(Relation::Egal | Relation::Dedans))
    {
        return Err(refus_dans_jeu(&dossier_texte, jeu));
    }
    if matches!(
        relation(&dossier_texte, &profil.paquet.dossier),
        Some(Relation::Egal | Relation::Dedans)
    ) {
        return Err(refus_dans_paquet(&dossier_texte, &profil.paquet.dossier));
    }
    if dossier.is_dir() {
        let existants = lire_dossier(dossier, racine)?;
        let mut profils: Vec<&Profil> = existants
            .profils
            .iter()
            .filter(|p| !p.nom.eq_ignore_ascii_case(&profil.nom))
            .collect();
        profils.push(profil);
        let dernier = profils.len() - 1;
        if let Some((_, erreur)) = conflits_de_copie(&profils, racine)
            .into_iter()
            .find(|(i, _)| *i == dernier)
        {
            return Err(erreur);
        }
    }
    let texte = profil.vers_json()?;
    fs::create_dir_all(dossier).map_err(|e| config::erreur_ecriture(dossier, &e))?;
    let fichier = dossier.join(format!("{}.json", profil.nom.to_ascii_lowercase()));
    config::ecrire_atomique(&fichier, texte.as_bytes())?;
    Ok(fichier)
}

/// Pose dans la copie des sauvegardes la marque de la famille pour laquelle elle est faite (écriture atomique).
///
/// Seul le fichier [`MARQUE_FAMILLE`] est écrit : un fichier temporaire du même dossier, renommé en
/// `.jlvi-famille`. Aucun fichier de sauvegarde n'est ouvert en écriture, déplacé ni supprimé.
pub fn marquer_famille_copie(dossier_donnees: &Path, famille: Famille) -> Result<(), Erreur> {
    let marque = dossier_donnees.join(MARQUE_FAMILLE);
    config::ecrire_atomique(&marque, format!("{}\n", famille.nom()).as_bytes())
}

/// Vérifie que la copie a été faite pour la famille du paquet du profil : une copie par famille de paquets, car
/// chaque famille écrit `settings.ini` à sa façon. Une marque d'une autre famille donne `refus.famille`.
pub fn verifier_famille_copie(profil: &Profil, dossier_donnees: &Path) -> Result<EtatCopie, Erreur> {
    let marque = dossier_donnees.join(MARQUE_FAMILLE);
    let octets = match fs::read(&marque) {
        Ok(octets) => octets,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(EtatCopie::NonMarquee),
        Err(e) => return Err(config::erreur_lecture(&marque, &e)),
    };
    let texte = decoder_texte(&octets);
    let famille_copie = texte.lines().next().unwrap_or("").trim();
    if famille_copie == profil.paquet.famille.nom() {
        return Ok(EtatCopie::Marquee);
    }
    Err(Erreur::nouvelle("refus.famille")
        .avec("chemin", config::affiche(dossier_donnees))
        .avec("famille_copie", famille_copie.chars().take(64).collect::<String>())
        .avec("profil", profil.nom.as_str())
        .avec("famille", profil.paquet.famille.nom()))
}

/// Vérifie, en lecture seule, qu'une copie sans marque de famille (faite avant JLVI) a la forme d'une copie des
/// sauvegardes de ce jeu, avant d'y poser la marque : un vrai dossier (ni lien ni jonction), qui contient le vrai
/// dossier du titre `7952987A` ([`crate::reglages::DOSSIER_TITRE`]), où la couche range `settings.ini` et les
/// sauvegardes. Sinon `refus.copie_sans_forme` : la copie n'est pas touchée.
pub fn verifier_forme_copie(dossier_donnees: &Path) -> Result<(), Erreur> {
    let vrai_dossier = |chemin: &Path| {
        // `is_dir` d'un lien ou d'une jonction lu sans le suivre est faux : seuls les vrais dossiers passent.
        fs::symlink_metadata(chemin).is_ok_and(|meta| meta.is_dir())
    };
    if vrai_dossier(dossier_donnees) && vrai_dossier(&dossier_donnees.join(crate::reglages::DOSSIER_TITRE)) {
        return Ok(());
    }
    Err(Erreur::nouvelle("refus.copie_sans_forme").avec("chemin", config::affiche(dossier_donnees)))
}

// ---------------------------------------------------------------------------------------------------------------
// Profil

impl Profil {
    /// Seuil du contrôle « shaders prêts » ; `0` désactive le contrôle.
    pub fn seuil_pipelines(&self) -> u64 {
        self.pipelines_minimum.unwrap_or(PIPELINES_MINIMUM_PAR_DEFAUT)
    }

    /// Début du nom des journaux : `prefixe_journal`, sinon `nom`.
    pub fn prefixe(&self) -> &str {
        self.prefixe_journal.as_deref().unwrap_or(&self.nom)
    }

    /// Modèle du dossier de travail : `dossier_de_travail`, sinon `{travail}`.
    pub fn modele_travail(&self) -> &str {
        self.dossier_de_travail.as_deref().unwrap_or(TRAVAIL_PAR_DEFAUT)
    }

    /// Préréglage indiqué, sinon `personnalise`.
    pub fn prereglage_choisi(&self) -> Prereglage {
        self.prereglage.unwrap_or(Prereglage::Personnalise)
    }

    /// Vrai si le profil autorise le code tiers ; l'interface le marque alors « modifié : code tiers » (S5).
    pub fn avec_code_tiers(&self) -> bool {
        self.code_tiers.unwrap_or(false)
    }

    /// Valeur d'une variable du profil, telle qu'écrite (jetons compris).
    pub fn variable(&self, nom: &str) -> Option<&str> {
        self.variables.iter().find(|(n, _)| n == nom).map(|(_, v)| v.as_str())
    }

    /// Dossiers protégés propres au profil : la source de la copie, puis `dossiers_proteges` (S1).
    pub fn proteges(&self) -> Vec<PathBuf> {
        std::iter::once(&self.source_des_sauvegardes)
            .chain(self.dossiers_proteges.iter().flatten())
            .map(PathBuf::from)
            .collect()
    }

    /// Copie des sauvegardes du profil (`LARP_DATA_DIR`), jetons remplacés.
    pub fn chemin_donnees(&self, racine: &Path) -> PathBuf {
        PathBuf::from(self.developper_chemin(&self.donnees, Some(&chemin_texte(racine))))
    }

    /// Cache des shaders du profil (`LARP_CACHE_DIR`), jetons remplacés.
    pub fn chemin_cache(&self, racine: &Path) -> PathBuf {
        PathBuf::from(self.developper_chemin(&self.cache, Some(&chemin_texte(racine))))
    }

    /// Dossier de travail du processus de la couche, jetons remplacés.
    pub fn chemin_travail(&self, racine: &Path) -> PathBuf {
        PathBuf::from(self.developper_chemin(self.modele_travail(), Some(&chemin_texte(racine))))
    }

    /// Remplace tous les jetons d'un texte du profil (variable ou argument), en une seule passe : une valeur insérée
    /// n'est jamais relue (S12). Un jeton inconnu reste tel quel.
    pub fn developper(&self, modele: &str, racine: &Path, jeu: &Path) -> String {
        let racine_texte = chemin_texte(racine);
        let donnees = self.developper_chemin(&self.donnees, Some(&racine_texte));
        let cache = self.developper_chemin(&self.cache, Some(&racine_texte));
        let jeu = chemin_texte(jeu);
        let mut valeurs = self.valeurs_de_base(Some(&racine_texte));
        valeurs.push(("jeu", sans_barre_finale(&jeu).to_owned()));
        valeurs.push(("donnees", donnees));
        valeurs.push(("cache", cache));
        remplacer_jetons(modele, &valeurs)
    }

    /// Dossier du jeu : le champ `jeu`, sinon la première ligne de `game-dir.txt` du paquet (BOM accepté, espaces
    /// retirés), comme les scripts actuels. Lecture seule.
    pub fn dossier_jeu(&self) -> Result<PathBuf, Erreur> {
        if let Some(jeu) = &self.jeu {
            return Ok(PathBuf::from(jeu));
        }
        let fichier = Path::new(&self.paquet.dossier).join(FICHIER_DOSSIER_JEU);
        let octets = fs::read(&fichier).map_err(|e| config::erreur_lecture(&fichier, &e))?;
        let texte = decoder_texte(&octets);
        let ligne = texte.lines().next().unwrap_or("").trim();
        let ligne = if ligne.len() > 3 {
            ligne.trim_end_matches('\\')
        } else {
            ligne
        };
        // Sous Linux, une barre finale aussi (sauf `/`).
        let ligne = if cfg!(windows) || ligne.len() < 2 { ligne } else { ligne.trim_end_matches('/') };
        if ligne.is_empty() {
            return Err(self.invalide(champ_manquant("jeu")));
        }
        if !est_chemin_absolu(ligne) {
            return Err(self.invalide(chemin_absolu_attendu("jeu", ligne)));
        }
        Ok(PathBuf::from(ligne))
    }

    /// Valide les valeurs du profil (types déjà contrôlés à la lecture), puis l'isolement de ses dossiers sur le
    /// texte ([`Profil::verifier_isolement`] sans racine ni dossier du jeu imposés).
    pub fn valider(&self) -> Result<(), Erreur> {
        let invalide = |raison: Erreur| self.invalide(raison);
        if !est_nom_de_profil(&self.nom) {
            return Err(invalide(nom_de_profil_invalide("nom", self.nom.as_str())));
        }
        non_vide("libelle", &self.libelle).map_err(invalide)?;
        if let Some(origine) = &self.origine {
            non_vide("origine", origine).map_err(invalide)?;
        }

        // paquet
        let paquet = &self.paquet;
        absolu("paquet.dossier", &paquet.dossier).map_err(invalide)?;
        if !est_exe_relatif(&paquet.exe) {
            return Err(invalide(champ_invalide("paquet.exe", paquet.exe.as_str())));
        }
        empreinte("paquet.sha256_debut", &paquet.sha256_debut, 16).map_err(invalide)?;
        if let Some(sha256) = &paquet.sha256 {
            empreinte("paquet.sha256", sha256, 64).map_err(invalide)?;
            if !sha256.starts_with(&paquet.sha256_debut) {
                return Err(invalide(
                    Erreur::nouvelle("raison.sha_incoherent").avec("valeur", paquet.sha256_debut.as_str()),
                ));
            }
        }
        for option in paquet.options_connues.iter().flatten() {
            if !(est_nom_de_variable(option) || est_option(option)) {
                return Err(invalide(champ_invalide("paquet.options_connues", option.as_str())));
            }
        }
        for dll in paquet.dll_attendues.iter().flatten() {
            if !est_nom_de_dll(dll) {
                return Err(invalide(champ_invalide("paquet.dll_attendues", dll.as_str())));
            }
        }

        // dossiers
        if let Some(jeu) = &self.jeu {
            absolu("jeu", jeu).map_err(invalide)?;
        }
        if self.donnees.trim().is_empty() {
            return Err(Erreur::nouvelle("refus.dossier_vide").avec("profil", self.nom.as_str()));
        }
        dossier_modele("donnees", &self.donnees, &["racine"]).map_err(|e| self.refus_ou_invalide(e))?;
        absolu("source_des_sauvegardes", &self.source_des_sauvegardes).map_err(invalide)?;
        for protege in self.dossiers_proteges.iter().flatten() {
            absolu("dossiers_proteges", protege).map_err(invalide)?;
        }
        dossier_modele("cache", &self.cache, &["racine", "paquet"]).map_err(|e| self.refus_ou_invalide(e))?;
        dossier_modele(
            "dossier_de_travail",
            self.modele_travail(),
            &["travail", "racine", "paquet"],
        )
        .map_err(|e| self.refus_ou_invalide(e))?;

        // réglages
        if let Some(prefixe) = &self.prefixe_journal
            && (!est_nom_court(prefixe, 64) || est_nom_reserve_windows(prefixe))
        {
            return Err(invalide(champ_invalide("prefixe_journal", prefixe.as_str())));
        }

        self.valider_variables()?;

        // arguments
        if self.arguments.iter().any(|a| a.trim().is_empty()) {
            return Err(invalide(
                Erreur::nouvelle("raison.texte_vide").avec("champ", "arguments"),
            ));
        }
        if !arguments_attendus(&self.arguments) {
            return Err(invalide(Erreur::nouvelle("raison.arguments_attendus")));
        }
        if let Some(argument) = self.arguments.iter().find(|a| !jetons_valides(a)) {
            return Err(invalide(jeton_inconnu("arguments", argument)));
        }
        for note in self.notes.iter().flatten() {
            non_vide("notes", note).map_err(invalide)?;
        }

        self.verifier_isolement(None, None, &[])
    }

    fn valider_variables(&self) -> Result<(), Erreur> {
        let invalide = |raison: Erreur| self.invalide(raison);
        for (nom, valeur) in &self.variables {
            if !est_nom_de_variable(nom) {
                return Err(invalide(champ_invalide("variables", nom.as_str())));
            }
            if !jetons_valides(valeur) {
                return Err(invalide(jeton_inconnu(&format!("variables.{nom}"), valeur)));
            }
            if !self.avec_code_tiers() && VARIABLES_CODE_TIERS.contains(&nom.as_str()) {
                return Err(invalide(
                    Erreur::nouvelle("raison.code_tiers").avec("variable", nom.as_str()),
                ));
            }
        }
        for (nom, attendu) in [("LARP_DATA_DIR", "{donnees}"), ("LARP_CACHE_DIR", "{cache}")] {
            match self.variable(nom) {
                None => return Err(invalide(champ_manquant(format!("variables.{nom}")))),
                Some(valeur) if valeur != attendu => return Err(invalide(variable_imposee(nom, attendu))),
                Some(_) => {}
            }
        }
        if let Some(valeur) = self.variable("LARP_MNK_BINDINGS")
            && !valeur.starts_with(r"{donnees}\")
        {
            return Err(invalide(champ_invalide("variables.LARP_MNK_BINDINGS", valeur)));
        }
        if !self.avec_code_tiers()
            && let Some(valeur) = self.variable("LARP_NO_MODS")
            && valeur != "1"
        {
            return Err(invalide(variable_imposee("LARP_NO_MODS", "1")));
        }
        Ok(())
    }

    /// Isolement des dossiers où la couche écrit, comparé sur le texte (casse ignorée) :
    /// - la copie des sauvegardes n'est ni égale à un dossier protégé (source de la copie, `dossiers_proteges` du
    ///   profil, `proteges_communs`), ni dedans, ni ne le contient ; ni dans le dossier du jeu ou du paquet (S1, S7) ;
    /// - le cache et le dossier de travail ne sont ni dans le dossier du jeu, ni sur un dossier protégé (S6, S7) ;
    /// - le cache et la copie ne se recouvrent pas.
    ///
    /// `jeu` remplace le champ `jeu` du profil (par exemple le dossier lu dans `game-dir.txt`). Sans `racine`, un
    /// chemin sous `{racine}` n'est pas comparé.
    pub fn verifier_isolement(
        &self,
        racine: Option<&Path>,
        jeu: Option<&Path>,
        proteges_communs: &[PathBuf],
    ) -> Result<(), Erreur> {
        let racine = racine.map(chemin_texte);
        let developpe =
            |modele: &str| Some(self.developper_chemin(modele, racine.as_deref())).filter(|c| !c.contains('{'));
        let jeu = jeu.map(chemin_texte).or_else(|| self.jeu.clone());
        let mut proteges: Vec<String> = self.proteges().iter().map(|p| chemin_texte(p)).collect();
        proteges.extend(proteges_communs.iter().map(|p| chemin_texte(p)));

        let donnees = developpe(&self.donnees);
        if let Some(donnees) = &donnees {
            if let Some(jeu) = &jeu {
                match relation(donnees, jeu) {
                    Some(Relation::Egal | Relation::Dedans) => return Err(refus_dans_jeu(donnees, jeu)),
                    Some(Relation::Contient) => return Err(refus_contient(donnees, jeu)),
                    None => {}
                }
            }
            for protege in &proteges {
                match relation(donnees, protege) {
                    Some(Relation::Egal) => {
                        return Err(Erreur::nouvelle("refus.chemin_interdit")
                            .avec("chemin", donnees.as_str())
                            .avec_raison("raison", Erreur::nouvelle("raison.dossier_protege")));
                    }
                    Some(Relation::Dedans) => {
                        return Err(Erreur::nouvelle("refus.dans_dossier_protege")
                            .avec("chemin_final", donnees.as_str())
                            .avec("protege", protege.as_str()));
                    }
                    Some(Relation::Contient) => return Err(refus_contient(donnees, protege)),
                    None => {}
                }
            }
            match relation(donnees, &self.paquet.dossier) {
                Some(Relation::Egal | Relation::Dedans) => {
                    return Err(refus_dans_paquet(donnees, &self.paquet.dossier));
                }
                Some(Relation::Contient) => return Err(refus_contient(donnees, &self.paquet.dossier)),
                None => {}
            }
        }

        for modele in [self.cache.as_str(), self.modele_travail()] {
            let Some(chemin) = developpe(modele) else { continue };
            if let Some(jeu) = &jeu {
                match relation(&chemin, jeu) {
                    Some(Relation::Egal | Relation::Dedans) => return Err(refus_dans_jeu(&chemin, jeu)),
                    Some(Relation::Contient) => return Err(refus_recouvre(&chemin, jeu)),
                    None => {}
                }
            }
            if let Some(protege) = proteges.iter().find(|p| relation(&chemin, p).is_some()) {
                return Err(refus_recouvre(&chemin, protege));
            }
        }

        if let (Some(cache), Some(donnees)) = (developpe(&self.cache), &donnees)
            && relation(&cache, donnees).is_some()
        {
            return Err(self.invalide(Erreur::nouvelle("raison.cache_et_donnees").avec("chemin", cache)));
        }
        Ok(())
    }

    /// Texte JSON du profil, champs dans l'ordre de `FORMAT.md`, variables dans leur ordre.
    pub fn vers_json(&self) -> Result<String, Erreur> {
        let texte = |t: &str| Json::texte(t);
        let p = &self.paquet;
        let mut paquet = vec![
            ("dossier", texte(&p.dossier)),
            ("exe", texte(&p.exe)),
            ("famille", texte(p.famille.nom())),
            ("sha256_debut", texte(&p.sha256_debut)),
        ];
        if let Some(sha256) = &p.sha256 {
            paquet.push(("sha256", texte(sha256)));
        }
        if let Some(options) = &p.options_connues {
            paquet.push(("options_connues", Json::liste_de_textes(options)));
        }
        if let Some(dll) = &p.dll_attendues {
            paquet.push(("dll_attendues", Json::liste_de_textes(dll)));
        }

        let mut champs = vec![
            ("format", Json::Nombre(FORMAT_PROFIL.into())),
            ("nom", texte(&self.nom)),
            ("libelle", texte(&self.libelle)),
        ];
        if let Some(origine) = &self.origine {
            champs.push(("origine", texte(origine)));
        }
        champs.push(("paquet", objet(paquet)));
        if let Some(jeu) = &self.jeu {
            champs.push(("jeu", texte(jeu)));
        }
        champs.push(("donnees", texte(&self.donnees)));
        champs.push(("source_des_sauvegardes", texte(&self.source_des_sauvegardes)));
        if let Some(proteges) = &self.dossiers_proteges {
            champs.push(("dossiers_proteges", Json::liste_de_textes(proteges)));
        }
        champs.push(("cache", texte(&self.cache)));
        if let Some(travail) = &self.dossier_de_travail {
            champs.push(("dossier_de_travail", texte(travail)));
        }
        if let Some(prereglage) = self.prereglage {
            champs.push(("prereglage", texte(prereglage.nom())));
        }
        if let Some(seuil) = self.pipelines_minimum {
            champs.push(("pipelines_minimum", Json::Nombre(seuil.into())));
        }
        if let Some(prefixe) = &self.prefixe_journal {
            champs.push(("prefixe_journal", texte(prefixe)));
        }
        let variables = self.variables.iter().map(|(n, v)| (n.clone(), texte(v))).collect();
        champs.push(("variables", Json::Objet(variables)));
        champs.push(("arguments", Json::liste_de_textes(&self.arguments)));
        if let Some(code_tiers) = self.code_tiers {
            champs.push(("code_tiers", Json::Booleen(code_tiers)));
        }
        if let Some(notes) = &self.notes {
            champs.push(("notes", Json::liste_de_textes(notes)));
        }
        objet(champs).vers_texte()
    }

    fn invalide(&self, raison: Erreur) -> Erreur {
        invalide(&self.nom, raison)
    }

    /// Un refus complet (chemin réseau) reste tel quel ; une raison devient `refus.profil_invalide`.
    fn refus_ou_invalide(&self, erreur: Erreur) -> Erreur {
        if erreur.cle().starts_with("refus.") {
            erreur
        } else {
            self.invalide(erreur)
        }
    }

    /// Jetons `{paquet}`, `{nom}`, et avec une racine `{racine}` et `{travail}`.
    fn valeurs_de_base(&self, racine: Option<&str>) -> Vec<(&'static str, String)> {
        let mut valeurs = vec![
            ("paquet", sans_barre_finale(&self.paquet.dossier).to_owned()),
            ("nom", self.nom.clone()),
        ];
        if let Some(racine) = racine {
            let racine = sans_barre_finale(racine);
            valeurs.push(("racine", racine.to_owned()));
            valeurs.push(("travail", format!(r"{racine}\travail\{}", self.nom)));
        }
        valeurs
    }

    /// Chemin modèle développé ; sans racine, `{racine}` et `{travail}` restent tels quels.
    fn developper_chemin(&self, modele: &str, racine: Option<&str>) -> String {
        remplacer_jetons(modele, &self.valeurs_de_base(racine))
    }
}

fn objet(champs: Vec<(&str, Json)>) -> Json {
    Json::Objet(champs.into_iter().map(|(c, v)| (c.to_owned(), v)).collect())
}

fn refus_dans_jeu(chemin: &str, jeu: &str) -> Erreur {
    Erreur::nouvelle("refus.dans_dossier_jeu")
        .avec("chemin", chemin)
        .avec("jeu", jeu)
}

fn refus_dans_paquet(chemin: &str, paquet: &str) -> Erreur {
    Erreur::nouvelle("refus.dans_dossier_paquet")
        .avec("chemin", chemin)
        .avec("paquet", paquet)
}

fn refus_contient(chemin: &str, protege: &str) -> Erreur {
    Erreur::nouvelle("refus.contient_dossier_protege")
        .avec("chemin_final", chemin)
        .avec("protege", protege)
}

fn refus_recouvre(chemin: &str, protege: &str) -> Erreur {
    Erreur::nouvelle("refus.chemin_interdit")
        .avec("chemin", chemin)
        .avec_raison(
            "raison",
            Erreur::nouvelle("raison.recouvre_protege").avec("protege", protege),
        )
}

fn variable_imposee(variable: &str, valeur: &str) -> Erreur {
    Erreur::nouvelle("raison.variable_imposee")
        .avec("variable", variable)
        .avec("valeur", valeur)
}

fn jeton_inconnu(champ: &str, valeur: &str) -> Erreur {
    Erreur::nouvelle("raison.jeton_inconnu")
        .avec("champ", champ)
        .avec("valeur", valeur)
}

// ---------------------------------------------------------------------------------------------------------------
// Règles de forme

fn non_vide(champ: &str, valeur: &str) -> Result<(), Erreur> {
    if valeur.trim().is_empty() {
        Err(Erreur::nouvelle("raison.texte_vide").avec("champ", champ))
    } else {
        Ok(())
    }
}

fn absolu(champ: &str, valeur: &str) -> Result<(), Erreur> {
    if est_chemin_absolu(valeur) {
        Ok(())
    } else {
        Err(chemin_absolu_attendu(champ, valeur))
    }
}

/// Chemin modèle d'un dossier où la couche écrit : pas de chemin réseau (`refus.chemin_reseau`), et un chemin
/// absolu, ou qui commence par l'un des jetons `debuts`, avec `{nom}` permis ensuite.
fn dossier_modele(champ: &str, valeur: &str, debuts: &[&str]) -> Result<(), Erreur> {
    if est_chemin_reseau(valeur) {
        return Err(Erreur::nouvelle("refus.chemin_reseau").avec("chemin", valeur));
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
    if est_chemin_absolu(&texte.replace("{nom}", "x")) {
        Ok(())
    } else {
        Err(Erreur::nouvelle("raison.chemin_modele")
            .avec("champ", champ)
            .avec("valeur", valeur))
    }
}

/// Empreinte de `longueur` caractères hexadécimaux minuscules : une longueur ou un caractère faux donne
/// `raison.sha_mal_forme` ; des majuscules donnent `raison.champ_invalide` (`FORMAT.md` les veut en minuscules).
fn empreinte(champ: &str, valeur: &str, longueur: usize) -> Result<(), Erreur> {
    if valeur.len() != longueur || !valeur.bytes().all(|b| b.is_ascii_hexdigit()) {
        Err(Erreur::nouvelle("raison.sha_mal_forme"))
    } else if valeur.bytes().any(|b| b.is_ascii_uppercase()) {
        Err(champ_invalide(champ, valeur))
    } else {
        Ok(())
    }
}

fn caractere_interdit(c: char) -> bool {
    c.is_control() || matches!(c, '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '{' | '}')
}

/// Chemin de l'exe relatif au paquet, avec les barres du système (sous Linux, `\` devient `/`).
pub(crate) fn exe_local(exe: &str) -> String {
    if cfg!(windows) { exe.to_owned() } else { exe.replace('\\', "/") }
}

/// Chemin relatif au paquet, sans `.` ni `..`, finissant par `.exe`.
fn est_exe_relatif(exe: &str) -> bool {
    let separateur = if cfg!(windows) { '\\' } else { '/' };
    let dernier = exe.rsplit(separateur).next().unwrap_or("");
    dernier.len() > 4
        && dernier.to_ascii_lowercase().ends_with(".exe")
        && exe
            .split(separateur)
            .all(|s| !s.is_empty() && s != "." && s != ".." && !s.chars().any(caractere_interdit))
}

/// `LARP_…`, `VICTORY_…` ou `MINIVI_…`, en majuscules, chiffres et `_`.
fn est_nom_de_variable(nom: &str) -> bool {
    ["LARP_", "VICTORY_", "MINIVI_"].iter().any(|prefixe| {
        nom.strip_prefix(prefixe).is_some_and(|reste| {
            !reste.is_empty()
                && reste
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
    })
}

/// Option de ligne de commande : `--` puis des minuscules, chiffres et `-`.
fn est_option(option: &str) -> bool {
    option.strip_prefix("--").is_some_and(|reste| {
        reste
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            && reste
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

/// Nom de fichier `.dll`, sans dossier.
fn est_nom_de_dll(nom: &str) -> bool {
    nom.len() > 4
        && nom.to_ascii_lowercase().ends_with(".dll")
        && nom.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
}

/// Chaque `{…}` est un jeton connu, et aucune accolade n'est seule.
fn jetons_valides(texte: &str) -> bool {
    let mut reste = texte;
    while let Some(i) = reste.find(['{', '}']) {
        if reste.as_bytes()[i] == b'}' {
            return false;
        }
        let apres = &reste[i + 1..];
        match apres.find(['{', '}']) {
            Some(fin) if apres.as_bytes()[fin] == b'}' && JETONS.contains(&&apres[..fin]) => reste = &apres[fin + 1..],
            _ => return false,
        }
    }
    true
}

/// `run`, puis l'exe du jeu, puis `--execute` et `--console series-s` ou `--console series-x` quelque part.
fn arguments_attendus(arguments: &[String]) -> bool {
    let console = arguments
        .iter()
        .position(|a| a == "--console")
        .and_then(|i| arguments.get(i + 1))
        .is_some_and(|c| c == "series-s" || c == "series-x");
    arguments.len() >= 2
        && arguments[0] == "run"
        && arguments[1] == TITRE_DU_JEU
        && arguments.iter().any(|a| a == "--execute")
        && console
}

fn sans_barre_finale(chemin: &str) -> &str {
    let sans = chemin.trim_end_matches(['\\', '/']);
    if sans.is_empty() { chemin } else { sans }
}

/// Remplace en une passe les jetons connus de `valeurs` ; un jeton inconnu reste tel quel, et une valeur insérée
/// n'est jamais relue. Un résultat réduit à une lettre de lecteur (`D:`) reçoit sa barre (`D:\`).
fn remplacer_jetons(modele: &str, valeurs: &[(&str, String)]) -> String {
    let mut sortie = String::with_capacity(modele.len());
    let mut reste = modele;
    while let Some(debut) = reste.find('{') {
        sortie.push_str(&reste[..debut]);
        let apres = &reste[debut + 1..];
        let trouve = apres.find('}').and_then(|fin| {
            let nom = &apres[..fin];
            valeurs.iter().find(|(n, _)| *n == nom).map(|(_, v)| (fin, v.as_str()))
        });
        match trouve {
            Some((fin, valeur)) => {
                sortie.push_str(valeur);
                reste = &apres[fin + 1..];
            }
            None => {
                sortie.push('{');
                reste = apres;
            }
        }
    }
    sortie.push_str(reste);
    if sortie.len() == 2 && sortie.as_bytes()[0].is_ascii_alphabetic() && sortie.ends_with(':') {
        sortie.push('\\');
    }
    crate::config::chemin_local(sortie)
}

/// Texte d'un petit fichier : UTF-16 LE avec BOM (sortie par défaut de PowerShell 5.1), sinon UTF-8, BOM retiré.
fn decoder_texte(octets: &[u8]) -> String {
    if let Some(reste) = octets.strip_prefix(&[0xFF, 0xFE]) {
        let unites: Vec<u16> = reste
            .as_chunks::<2>()
            .0
            .iter()
            .map(|paire| u16::from_le_bytes(*paire))
            .collect();
        return String::from_utf16_lossy(&unites);
    }
    let reste = octets.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(octets);
    String::from_utf8_lossy(reste).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::essais::{DossierTemporaire, cles_citees, temporaires_restants};
    use crate::textes;
    use serde_json::{Value, json};

    const EXEMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../exemples/profils");
    const NOMS_EXEMPLES: [&str; 6] = ["g7", "h2", "h4", "h6", "fpl-leger", "vodka"];
    const G7: &str = include_str!("../../exemples/profils/g7.json");
    const FICHIER_G7: &str = r"X:\profils\g7.json";

    fn g7() -> Value {
        serde_json::from_str(G7).expect("g7.json")
    }

    fn exemple(nom: &str) -> Profil {
        lire_profil(&Path::new(EXEMPLES).join(format!("{nom}.json"))).unwrap_or_else(|e| panic!("{nom} : {e}"))
    }

    fn modifie(changer: impl FnOnce(&mut Value)) -> Value {
        let mut valeur = g7();
        changer(&mut valeur);
        valeur
    }

    fn retire(valeur: &mut Value, champ: &str) {
        valeur.as_object_mut().expect("objet").remove(champ);
    }

    fn texte(valeur: &Value) -> String {
        serde_json::to_string_pretty(valeur).expect("JSON")
    }

    fn lire_valeur(valeur: &Value) -> Result<Profil, Erreur> {
        lire_texte(&texte(valeur), Path::new(FICHIER_G7))
    }

    fn refus(valeur: &Value) -> Erreur {
        lire_valeur(valeur).expect_err("le profil devait être refusé")
    }

    fn texte_ou(champ: &Value) -> String {
        champ.as_str().expect("texte").to_owned()
    }

    /// `refus.profil_invalide` dont la raison a la clé `cle` (et le champ `champ`, s'il est donné).
    fn verifier_raison(erreur: &Erreur, cle: &str, champ: Option<&str>) {
        assert_eq!(erreur.cle(), "refus.profil_invalide", "{erreur}");
        let raison = erreur.raison().expect("raison attendue");
        assert_eq!(raison.cle(), cle, "{erreur}");
        if let Some(champ) = champ {
            assert_eq!(raison.parametre("champ"), Some(champ), "{erreur}");
        }
        assert!(!erreur.texte().contains("texte manquant"), "{erreur}");
    }

    #[test]
    fn chaque_cle_citee_existe_dans_fr_json() {
        let cles = cles_citees(include_str!("profils.rs"));
        assert!(cles.len() >= 30, "clés trouvées : {cles:?}");
        for cle in cles {
            assert!(textes::existe(&cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn profils_les_six_exemples_sont_valides() {
        let lecture = lire_dossier(Path::new(EXEMPLES), None).expect("dossier des exemples");
        assert!(lecture.erreurs.is_empty(), "{:?}", lecture.erreurs);
        let mut noms: Vec<String> = lecture.profils.iter().map(|p| p.nom.to_ascii_lowercase()).collect();
        noms.sort();
        let mut attendus = NOMS_EXEMPLES.map(str::to_owned).to_vec();
        attendus.sort();
        assert_eq!(noms, attendus);
        assert!(verifier_copies_distinctes(&lecture.profils, None).is_empty());

        let g7 = exemple("g7");
        assert_eq!(g7.nom, "G7");
        assert_eq!(g7.paquet.famille, Famille::Larp);
        assert_eq!(g7.prereglage_choisi(), Prereglage::Leger);
        assert_eq!(g7.seuil_pipelines(), 50_000);
        assert_eq!(g7.prefixe(), "jouer-g7-keep");
        assert_eq!(g7.modele_travail(), "{paquet}");
        let noms_variables: Vec<&str> = g7.variables.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            noms_variables,
            [
                "LARP_CACHE_DIR",
                "LARP_DATA_DIR",
                "LARP_FRAME_RATE",
                "LARP_DLSS_PATH",
                "LARP_FSR_PATH",
                "LARP_DS_TRIGGERS",
                "LARP_PROMPTS",
                "LARP_TRAINER",
                "LARP_PRIORITY_BOOST"
            ],
            "les variables gardent l'ordre du fichier"
        );
        assert_eq!(g7.arguments.len(), 9);
        assert!(!g7.avec_code_tiers());

        let vodka = exemple("vodka");
        assert_eq!(vodka.paquet.famille, Famille::Vodka);
        assert_eq!((vodka.seuil_pipelines(), vodka.prefixe()), (0, "VODKA"));
        assert_eq!(vodka.proteges().len(), 2);
        assert_eq!(exemple("fpl-leger").modele_travail(), "{travail}");
    }

    #[test]
    fn profils_exemples_reecrits_et_relus_a_l_identique() {
        let dossier = DossierTemporaire::nouveau("profils-aller-retour");
        for nom in NOMS_EXEMPLES {
            let profil = exemple(nom);
            let fichier = ecrire_profil(dossier.chemin(), &profil, None).unwrap_or_else(|e| panic!("{nom} : {e}"));
            assert_eq!(fichier, dossier.chemin().join(format!("{nom}.json")));
            assert_eq!(lire_profil(&fichier).expect("relecture"), profil, "{nom}");
        }
        // Réécrire un profil existant le remplace, sans conflit avec lui-même.
        ecrire_profil(dossier.chemin(), &exemple("g7"), None).expect("réécriture de G7");
        assert_eq!(lire_dossier(dossier.chemin(), None).unwrap().profils.len(), 6);
        assert!(temporaires_restants(dossier.chemin()).is_empty());
    }

    #[test]
    fn profils_champ_manquant() {
        for champ in [
            "format",
            "libelle",
            "paquet",
            "donnees",
            "source_des_sauvegardes",
            "cache",
            "variables",
        ] {
            verifier_raison(
                &refus(&modifie(|v| retire(v, champ))),
                "raison.champ_manquant",
                Some(champ),
            );
        }
        verifier_raison(
            &refus(&modifie(|v| retire(v, "arguments"))),
            "raison.champ_manquant",
            Some("arguments"),
        );
        let e = refus(&modifie(|v| retire(v, "nom")));
        verifier_raison(&e, "raison.champ_manquant", Some("nom"));
        assert_eq!(
            e.parametre("profil"),
            Some("g7"),
            "sans nom, le profil est désigné par son fichier"
        );
        for champ in ["dossier", "exe", "famille", "sha256_debut"] {
            let e = refus(&modifie(|v| retire(&mut v["paquet"], champ)));
            verifier_raison(&e, "raison.champ_manquant", Some(&format!("paquet.{champ}")));
        }
        for variable in ["LARP_DATA_DIR", "LARP_CACHE_DIR"] {
            let e = refus(&modifie(|v| retire(&mut v["variables"], variable)));
            verifier_raison(&e, "raison.champ_manquant", Some(&format!("variables.{variable}")));
        }
        let e = refus(&modifie(|v| retire(&mut v["paquet"], "sha256_debut")));
        assert_eq!(e.parametre("profil"), Some("G7"));
        assert_eq!(
            e.texte(),
            "Refus\u{a0}: le profil G7 est invalide (le champ paquet.sha256_debut manque)."
        );
    }

    #[test]
    fn profils_mauvais_types() {
        let cas: Vec<(&str, Value, &str, &str)> = vec![
            ("format", json!("1"), "raison.type_entier", "format"),
            ("format", json!(1.5), "raison.type_entier", "format"),
            ("nom", json!(7), "raison.type_texte", "nom"),
            ("libelle", Value::Null, "raison.type_texte", "libelle"),
            ("paquet", json!(r"D:\paquet"), "raison.type_objet", "paquet"),
            ("donnees", json!([r"D:\copie"]), "raison.type_texte", "donnees"),
            (
                "dossiers_proteges",
                json!(r"D:\x"),
                "raison.type_liste",
                "dossiers_proteges",
            ),
            (
                "pipelines_minimum",
                json!(-1),
                "raison.type_entier",
                "pipelines_minimum",
            ),
            (
                "pipelines_minimum",
                json!("50000"),
                "raison.type_entier",
                "pipelines_minimum",
            ),
            (
                "pipelines_minimum",
                json!(2.5),
                "raison.type_entier",
                "pipelines_minimum",
            ),
            ("variables", json!([]), "raison.type_objet", "variables"),
            ("arguments", json!("run"), "raison.type_liste", "arguments"),
            ("arguments", json!(["run", 3]), "raison.type_liste", "arguments"),
            ("code_tiers", json!("oui"), "raison.type_booleen", "code_tiers"),
            ("notes", json!("une note"), "raison.type_liste", "notes"),
        ];
        for (champ, valeur, cle, nom_complet) in cas {
            let e = refus(&modifie(|v| v[champ] = valeur.clone()));
            verifier_raison(&e, cle, Some(nom_complet));
        }
        let e = refus(&modifie(|v| {
            v["paquet"]["options_connues"] = json!("LARP_PRIORITY_BOOST")
        }));
        verifier_raison(&e, "raison.type_liste", Some("paquet.options_connues"));
        let e = refus(&modifie(|v| v["paquet"]["dll_attendues"] = json!([1])));
        verifier_raison(&e, "raison.type_liste", Some("paquet.dll_attendues"));
        let e = refus(&modifie(|v| v["paquet"]["sha256"] = json!(true)));
        verifier_raison(&e, "raison.type_texte", Some("paquet.sha256"));
        let e = refus(&modifie(|v| v["variables"]["LARP_FRAME_RATE"] = json!(30)));
        verifier_raison(&e, "raison.type_texte", Some("variables.LARP_FRAME_RATE"));
        assert_eq!(
            e.texte(),
            "Refus\u{a0}: le profil G7 est invalide (le champ variables.LARP_FRAME_RATE doit être un texte entre \
             guillemets)."
        );
        verifier_raison(&refus(&json!(["G7"])), "raison.pas_un_objet", None);
    }

    #[test]
    fn profils_dossier_de_donnees_vide() {
        for vide in ["", "   "] {
            let e = refus(&modifie(|v| v["donnees"] = json!(vide)));
            assert_eq!(e.cle(), "refus.dossier_vide", "{e}");
            assert_eq!(
                e.texte(),
                "Refus\u{a0}: aucun dossier de données n'est indiqué pour G7. Sans lui, la couche jouerait dans un \
                 dossier partagé avec LarpCity."
            );
        }
    }

    #[test]
    fn profils_sha256_debut_qui_ne_fait_pas_16_caracteres_hexadecimaux() {
        let debut = texte_ou(&g7()["paquet"]["sha256_debut"]);
        let mal_formes = [
            debut[..15].to_owned(),
            format!("{debut}0"),
            format!("{}g", &debut[..15]),
            String::new(),
            format!(" {}", &debut[..15]),
        ];
        for mauvais in &mal_formes {
            let e = refus(&modifie(|v| v["paquet"]["sha256_debut"] = json!(mauvais)));
            verifier_raison(&e, "raison.sha_mal_forme", None);
            assert_eq!(
                e.texte(),
                "Refus\u{a0}: le profil G7 est invalide (l'empreinte SHA-256 doit compter 64 caractères \
                 hexadécimaux, ou 16 pour son début).",
                "{mauvais:?}"
            );
        }
        let e = refus(&modifie(|v| {
            v["paquet"]["sha256_debut"] = json!(debut.to_ascii_uppercase())
        }));
        verifier_raison(&e, "raison.champ_invalide", Some("paquet.sha256_debut"));
    }

    #[test]
    fn profils_sha256_complet_mal_forme_ou_incoherent() {
        let complet = texte_ou(&g7()["paquet"]["sha256"]);
        let e = refus(&modifie(|v| v["paquet"]["sha256"] = json!(&complet[..63])));
        verifier_raison(&e, "raison.sha_mal_forme", None);
        let e = refus(&modifie(|v| {
            v["paquet"]["sha256"] = json!(complet.to_ascii_uppercase())
        }));
        verifier_raison(&e, "raison.champ_invalide", Some("paquet.sha256"));
        let autre = format!("0{}", &complet[1..]);
        let e = refus(&modifie(|v| v["paquet"]["sha256"] = json!(autre)));
        verifier_raison(&e, "raison.sha_incoherent", None);
        assert_eq!(e.raison().unwrap().parametre("valeur"), Some(&complet[..16]));
    }

    #[test]
    fn profils_champ_inconnu_ou_en_double() {
        let e = refus(&modifie(|v| v["donees"] = json!(r"D:\copie")));
        verifier_raison(&e, "raison.champ_inconnu", Some("donees"));
        assert_eq!(
            e.texte(),
            "Refus\u{a0}: le profil G7 est invalide (le champ donees est inconnu, peut-être une faute de frappe)."
        );
        let e = refus(&modifie(|v| v["paquet"]["sha"] = json!("x")));
        verifier_raison(&e, "raison.champ_inconnu", Some("paquet.sha"));

        let double = G7.replacen("\"libelle\":", "\"nom\": \"G7\",\n  \"libelle\":", 1);
        let e = lire_texte(&double, Path::new(FICHIER_G7)).unwrap_err();
        verifier_raison(&e, "raison.champ_double", Some("nom"));
        let double = G7.replacen(
            "\"LARP_FRAME_RATE\": \"60\",",
            "\"LARP_FRAME_RATE\": \"60\", \"LARP_FRAME_RATE\": \"30\",",
            1,
        );
        let e = lire_texte(&double, Path::new(FICHIER_G7)).unwrap_err();
        verifier_raison(&e, "raison.champ_double", Some("variables.LARP_FRAME_RATE"));
    }

    #[test]
    fn profils_valeurs_invalides() {
        let cas: Vec<(Value, &str, &str)> = vec![
            (modifie(|v| v["format"] = json!(2)), "raison.champ_invalide", "format"),
            (modifie(|v| v["libelle"] = json!("  ")), "raison.texte_vide", "libelle"),
            (modifie(|v| v["origine"] = json!("")), "raison.texte_vide", "origine"),
            (
                modifie(|v| v["paquet"]["famille"] = json!("steam")),
                "raison.champ_invalide",
                "paquet.famille",
            ),
            (
                modifie(|v| v["paquet"]["famille"] = json!("Larp")),
                "raison.champ_invalide",
                "paquet.famille",
            ),
            (
                modifie(|v| v["prereglage"] = json!("ultra")),
                "raison.champ_invalide",
                "prereglage",
            ),
            (
                modifie(|v| v["paquet"]["dossier"] = json!("Larp")),
                "raison.chemin_absolu",
                "paquet.dossier",
            ),
            (modifie(|v| v["jeu"] = json!("jeu")), "raison.chemin_absolu", "jeu"),
            (
                modifie(|v| v["source_des_sauvegardes"] = json!("data")),
                "raison.chemin_absolu",
                "source_des_sauvegardes",
            ),
            (
                modifie(|v| v["dossiers_proteges"] = json!(["data"])),
                "raison.chemin_absolu",
                "dossiers_proteges",
            ),
            (
                modifie(|v| v["donnees"] = json!(r"donnees\G7")),
                "raison.chemin_modele",
                "donnees",
            ),
            (
                modifie(|v| v["donnees"] = json!(r"{jeu}\G7")),
                "raison.chemin_modele",
                "donnees",
            ),
            (
                modifie(|v| v["donnees"] = json!(r"{paquet}\data")),
                "raison.chemin_modele",
                "donnees",
            ),
            (
                modifie(|v| v["donnees"] = json!(r"D:\copies\{nom")),
                "raison.chemin_modele",
                "donnees",
            ),
            (
                modifie(|v| v["cache"] = json!(r"{travail}\cache")),
                "raison.chemin_modele",
                "cache",
            ),
            (
                modifie(|v| v["dossier_de_travail"] = json!("{jeu}")),
                "raison.chemin_modele",
                "dossier_de_travail",
            ),
            (
                modifie(|v| v["prefixe_journal"] = json!("jouer g7")),
                "raison.champ_invalide",
                "prefixe_journal",
            ),
            (modifie(|v| v["notes"] = json!([""])), "raison.texte_vide", "notes"),
            (
                modifie(|v| v["paquet"]["options_connues"] = json!(["PRIORITY"])),
                "raison.champ_invalide",
                "paquet.options_connues",
            ),
            (
                modifie(|v| v["paquet"]["options_connues"] = json!(["--Lang"])),
                "raison.champ_invalide",
                "paquet.options_connues",
            ),
            (
                modifie(|v| v["paquet"]["dll_attendues"] = json!([r"bin\x.dll"])),
                "raison.champ_invalide",
                "paquet.dll_attendues",
            ),
        ];
        for (valeur, cle, champ) in cas {
            verifier_raison(&refus(&valeur), cle, Some(champ));
        }
        for exe in [
            r"..\larp.exe",
            r"bin\larp.dll",
            r"D:\bin\larp.exe",
            ".exe",
            r"bin\\larp.exe",
            "bin/larp.exe",
        ] {
            let e = refus(&modifie(|v| v["paquet"]["exe"] = json!(exe)));
            verifier_raison(&e, "raison.champ_invalide", Some("paquet.exe"));
        }
        // Le nom devient un chemin ({nom}, copies-de-securite, surveillance) : règle stricte commune avec jlvi.json
        // (config::est_nom_de_profil), noms réservés de Windows refusés (revue M10).
        for nom in [
            "G7 keep",
            "NUL",
            "con",
            "Com1",
            "LPT9",
            "aux",
            "prn",
            "COM0",
            "G7.",
            "G7+",
            "-G7",
            "FPL-léger",
        ] {
            let e = refus(&modifie(|v| v["nom"] = json!(nom)));
            verifier_raison(&e, "raison.nom_de_profil", Some("nom"));
            assert_eq!(e.raison().unwrap().parametre("valeur"), Some(nom), "{e}");
        }
        let e = refus(&modifie(|v| v["nom"] = json!("G7 keep")));
        assert_eq!(e.parametre("profil"), Some("G7 keep"));
        // Un préfixe de journal réservé est refusé aussi.
        let e = refus(&modifie(|v| v["prefixe_journal"] = json!("NUL")));
        verifier_raison(&e, "raison.champ_invalide", Some("prefixe_journal"));

        // Le nom doit être celui du fichier, casse ignorée.
        let e = refus(&modifie(|v| v["nom"] = json!("H2")));
        verifier_raison(&e, "raison.nom_fichier", None);
        assert_eq!(
            e.raison().unwrap().texte(),
            "le nom H2 diffère du nom du fichier g7.json"
        );
        assert_eq!(
            lire_valeur(&modifie(|v| v["nom"] = json!("g7")))
                .expect("casse ignorée")
                .nom,
            "g7"
        );
        // Valeurs permises.
        lire_valeur(&modifie(|v| v["donnees"] = json!(r"D:\copies\{nom}"))).expect("{nom} permis dans donnees");
        lire_valeur(&modifie(|v| v["donnees"] = json!(r"{racine}\donnees\{nom}"))).expect("{racine} permis");
        lire_valeur(&modifie(|v| v["paquet"]["exe"] = json!("larp.EXE"))).expect("exe à la racine du paquet");
    }

    #[test]
    fn profils_chemins_reseau_refuses() {
        for champ in ["donnees", "cache", "dossier_de_travail"] {
            let e = refus(&modifie(|v| v[champ] = json!(r"\\serveur\partage\copie")));
            assert_eq!(e.cle(), "refus.chemin_reseau", "{champ} : {e}");
            assert_eq!(e.parametre("chemin"), Some(r"\\serveur\partage\copie"));
        }
    }

    #[test]
    fn profils_jetons_inconnus_ou_accolade_seule() {
        for mauvais in [
            r"{paquets}\bin\dlss",
            r"{paquet\bin\dlss",
            r"}\bin",
            r"{{paquet}}\bin",
            "{}",
        ] {
            let e = refus(&modifie(|v| v["variables"]["LARP_DLSS_PATH"] = json!(mauvais)));
            verifier_raison(&e, "raison.jeton_inconnu", Some("variables.LARP_DLSS_PATH"));
        }
        let e = refus(&modifie(|v| {
            v["arguments"].as_array_mut().unwrap().push(json!("{inconnu}"))
        }));
        verifier_raison(&e, "raison.jeton_inconnu", Some("arguments"));
        for bon in JETONS {
            lire_valeur(&modifie(|v| {
                v["variables"]["LARP_RESOLUTION"] = json!(format!("{{{bon}}}"))
            }))
            .unwrap_or_else(|e| panic!("{bon} : {e}"));
        }
    }

    #[test]
    fn profils_variables_imposees() {
        let e = refus(&modifie(|v| v["variables"]["larp_frame"] = json!("1")));
        verifier_raison(&e, "raison.champ_invalide", Some("variables"));
        let e = refus(&modifie(|v| v["variables"]["PATH"] = json!(r"C:\x")));
        verifier_raison(&e, "raison.champ_invalide", Some("variables"));

        let e = refus(&modifie(|v| v["variables"]["LARP_DATA_DIR"] = json!(r"D:\autre")));
        verifier_raison(&e, "raison.variable_imposee", None);
        assert_eq!(
            e.raison().unwrap().texte(),
            "la variable LARP_DATA_DIR doit valoir {donnees}"
        );
        let e = refus(&modifie(|v| v["variables"]["LARP_CACHE_DIR"] = json!("{donnees}")));
        assert_eq!(e.raison().unwrap().parametre("variable"), Some("LARP_CACHE_DIR"));

        let e = refus(&modifie(|v| {
            v["variables"]["LARP_MNK_BINDINGS"] = json!(r"D:\bindings.ini")
        }));
        verifier_raison(&e, "raison.champ_invalide", Some("variables.LARP_MNK_BINDINGS"));
        lire_valeur(&modifie(|v| {
            v["variables"]["LARP_MNK_BINDINGS"] = json!(r"{donnees}\bindings.ini")
        }))
        .expect("LARP_MNK_BINDINGS sous {donnees}");

        let e = refus(&modifie(|v| v["variables"]["LARP_NO_MODS"] = json!("0")));
        verifier_raison(&e, "raison.variable_imposee", None);
        assert_eq!(e.raison().unwrap().parametre("valeur"), Some("1"));
        lire_valeur(&modifie(|v| v["variables"]["LARP_NO_MODS"] = json!("1"))).expect("LARP_NO_MODS à 1");
    }

    #[test]
    fn profils_code_tiers_refuse_sans_code_tiers() {
        for variable in VARIABLES_CODE_TIERS {
            let e = refus(&modifie(|v| v["variables"][variable] = json!("1")));
            verifier_raison(&e, "raison.code_tiers", None);
            assert_eq!(e.raison().unwrap().parametre("variable"), Some(variable));

            let permis = modifie(|v| {
                v["variables"][variable] = json!("1");
                v["code_tiers"] = json!(true);
            });
            assert!(lire_valeur(&permis).expect("code tiers demandé").avec_code_tiers());
            let refuse = modifie(|v| {
                v["variables"][variable] = json!("1");
                v["code_tiers"] = json!(false);
            });
            verifier_raison(&refus(&refuse), "raison.code_tiers", None);
        }
    }

    #[test]
    fn profils_arguments_attendus() {
        type Changement = Box<dyn Fn(&mut Vec<Value>)>;
        let cas: Vec<Changement> = vec![
            Box::new(|a| a[0] = json!("lancer")),
            Box::new(|a| a[1] = json!(r"D:\jeu\game_scarlett_master.exe")),
            Box::new(|a| a.retain(|x| x != "--execute")),
            Box::new(|a| {
                let i = a.iter().position(|x| x == "--console").unwrap();
                a[i + 1] = json!("series-z");
            }),
            Box::new(|a| a.retain(|x| x != "series-s")),
            Box::new(|a| {
                a.retain(|x| x != "series-s" && x != "--console");
                a.push(json!("--console"));
            }),
            Box::new(|a| a.truncate(1)),
            Box::new(|a| a.clear()),
        ];
        for (i, changer) in cas.into_iter().enumerate() {
            let e = refus(&modifie(|v| changer(v["arguments"].as_array_mut().unwrap())));
            verifier_raison(&e, "raison.arguments_attendus", None);
            assert!(!e.texte().is_empty(), "cas {i}");
        }
        let e = refus(&modifie(|v| v["arguments"].as_array_mut().unwrap().push(json!(" "))));
        verifier_raison(&e, "raison.texte_vide", Some("arguments"));
        let x = modifie(|v| {
            let a = v["arguments"].as_array_mut().unwrap();
            let i = a.iter().position(|x| x == "series-s").unwrap();
            a[i] = json!("series-x");
        });
        lire_valeur(&x).expect("--console series-x permis");
    }

    #[test]
    fn profils_isolement_de_la_copie_des_sauvegardes() {
        let base = g7();
        let source = texte_ou(&base["source_des_sauvegardes"]);
        let paquet = texte_ou(&base["paquet"]["dossier"]);
        let donnees = texte_ou(&base["donnees"]);

        // Égale à la source, casse et barre finale ignorées.
        for egal in [source.to_lowercase(), source.to_uppercase()] {
            let e = refus(&modifie(|v| v["donnees"] = json!(egal)));
            assert_eq!(e.cle(), "refus.chemin_interdit", "{e}");
            assert_eq!(e.raison().map(Erreur::cle), Some("raison.dossier_protege"));
        }
        let e = refus(&modifie(|v| v["donnees"] = json!(format!(r"{source}\copie"))));
        assert_eq!(e.cle(), "refus.dans_dossier_protege", "{e}");
        assert_eq!(e.parametre("protege"), Some(source.as_str()));
        let parent = source.rsplit_once('\\').unwrap().0.to_owned();
        let e = refus(&modifie(|v| v["donnees"] = json!(parent)));
        assert_eq!(e.cle(), "refus.contient_dossier_protege", "{e}");
        let e = refus(&modifie(|v| {
            v["dossiers_proteges"] = json!([format!(r"{donnees}\vraies")])
        }));
        assert_eq!(e.cle(), "refus.contient_dossier_protege", "{e}");
        assert_eq!(
            e.texte(),
            format!("Refus\u{a0}: le dossier de données {donnees} contient un dossier protégé ({donnees}\\vraies).")
        );

        // Dans le paquet ou dans le dossier du jeu.
        for dans in [paquet.clone(), format!(r"{paquet}\data")] {
            let e = refus(&modifie(|v| v["donnees"] = json!(dans)));
            assert_eq!(e.cle(), "refus.dans_dossier_paquet", "{e}");
        }
        let e = refus(&modifie(|v| {
            v["jeu"] = json!(r"D:\jeu");
            v["donnees"] = json!(r"D:\jeu\data");
        }));
        assert_eq!(e.cle(), "refus.dans_dossier_jeu", "{e}");
        assert_eq!(
            (e.parametre("chemin"), e.parametre("jeu")),
            (Some(r"D:\jeu\data"), Some(r"D:\jeu"))
        );
        let e = refus(&modifie(|v| {
            v["jeu"] = json!(r"D:\copies\jeu");
            v["donnees"] = json!(r"D:\copies");
        }));
        assert_eq!(e.cle(), "refus.contient_dossier_protege", "{e}");
    }

    #[test]
    fn profils_isolement_du_cache_et_du_dossier_de_travail() {
        let base = g7();
        let source = texte_ou(&base["source_des_sauvegardes"]);
        let donnees = texte_ou(&base["donnees"]);
        for champ in ["cache", "dossier_de_travail"] {
            let e = refus(&modifie(|v| {
                v["jeu"] = json!(r"D:\jeu");
                v[champ] = json!(r"D:\jeu\cache");
            }));
            assert_eq!(e.cle(), "refus.dans_dossier_jeu", "{champ} : {e}");
            let e = refus(&modifie(|v| {
                v["jeu"] = json!(r"D:\jeu");
                v[champ] = json!(r"D:\");
            }));
            assert_eq!(e.cle(), "refus.chemin_interdit", "{champ} : {e}");
            assert_eq!(e.raison().map(Erreur::cle), Some("raison.recouvre_protege"));
            let e = refus(&modifie(|v| v[champ] = json!(format!(r"{source}\cache"))));
            assert_eq!(e.cle(), "refus.chemin_interdit", "{champ} : {e}");
            assert_eq!(e.raison().unwrap().parametre("protege"), Some(source.as_str()));
        }
        for cache in [donnees.clone(), format!(r"{donnees}\cache"), donnees.to_uppercase()] {
            let e = refus(&modifie(|v| v["cache"] = json!(cache)));
            verifier_raison(&e, "raison.cache_et_donnees", None);
        }
    }

    #[test]
    fn profils_isolement_avec_racine_jeu_et_dossiers_proteges_communs() {
        let profil = lire_valeur(&modifie(|v| {
            v["donnees"] = json!(r"{racine}\donnees\{nom}");
            v["cache"] = json!(r"{racine}\cache\{nom}");
            retire(v, "dossier_de_travail");
        }))
        .expect("profil sous {racine}");
        let racine = Path::new(r"D:\JLVI");
        profil
            .verifier_isolement(Some(racine), None, &[])
            .expect("rien à redire");
        let communs = [PathBuf::from(r"d:\jlvi\DONNEES")];
        assert!(
            profil.verifier_isolement(None, None, &communs).is_ok(),
            "sans racine, {{racine}} n'est pas comparé"
        );
        let e = profil.verifier_isolement(Some(racine), None, &communs).unwrap_err();
        assert_eq!(e.cle(), "refus.dans_dossier_protege", "{e}");
        let e = profil
            .verifier_isolement(Some(racine), Some(Path::new(r"D:\JLVI\travail")), &[])
            .unwrap_err();
        assert_eq!(e.cle(), "refus.dans_dossier_jeu", "{e}");
        assert_eq!(e.parametre("chemin"), Some(r"D:\JLVI\travail\G7"));

        // FPL-leger : le pack est dans le dossier du jeu, mais ses copies et son dossier de travail n'y sont pas.
        let fpl = exemple("fpl-leger");
        let jeu = PathBuf::from(&fpl.paquet.dossier);
        fpl.verifier_isolement(Some(racine), Some(&jeu), &[])
            .expect("FPL-leger isolé du jeu");
    }

    #[test]
    fn profils_jamais_deux_profils_sur_la_meme_copie() {
        let g7 = exemple("g7");
        let mut g8 = g7.clone();
        g8.nom = "G8".to_owned();
        for copie in [
            g7.donnees.to_uppercase(),
            format!(r"{}\", g7.donnees),
            format!(r"{}\sous", g7.donnees),
        ] {
            g8.donnees = copie.clone();
            let erreurs = verifier_copies_distinctes(&[g7.clone(), g8.clone()], None);
            assert_eq!(erreurs.len(), 1, "{copie}");
            verifier_raison(&erreurs[0], "raison.copie_partagee", None);
            assert_eq!(erreurs[0].parametre("profil"), Some("G8"));
            assert_eq!(erreurs[0].raison().unwrap().parametre("liste"), Some("G7"));
        }

        let mut a = g7.clone();
        a.donnees = r"{racine}\donnees\{nom}".to_owned();
        let mut b = a.clone();
        b.nom = "G8".to_owned();
        assert!(verifier_copies_distinctes(&[a.clone(), b.clone()], None).is_empty());
        assert!(verifier_copies_distinctes(&[a.clone(), b.clone()], Some(Path::new(r"D:\JLVI"))).is_empty());
        b.donnees = r"D:\JLVI\donnees\G7".to_owned();
        assert!(verifier_copies_distinctes(&[a.clone(), b.clone()], None).is_empty());
        assert_eq!(
            verifier_copies_distinctes(&[a, b], Some(Path::new(r"D:\JLVI"))).len(),
            1
        );
    }

    #[test]
    fn profils_lire_dossier_garde_les_valides_et_explique_les_refus() {
        let dossier = DossierTemporaire::nouveau("profils-dossier");
        let d = dossier.chemin();
        fs::write(d.join("g7.json"), G7).unwrap();
        fs::write(d.join("h2.json"), include_str!("../../exemples/profils/h2.json")).unwrap();
        fs::write(d.join("casse.json"), "{ \"format\": 1,").unwrap();
        fs::write(d.join("g8.json"), texte(&modifie(|v| v["nom"] = json!("G8")))).unwrap();
        fs::write(d.join("lisez-moi.txt"), "pas un profil").unwrap();

        let lecture = lire_dossier(d, None).expect("lecture du dossier");
        let noms: Vec<&str> = lecture.profils.iter().map(|p| p.nom.as_str()).collect();
        assert_eq!(noms, ["G7", "H2"]);
        assert_eq!(lecture.erreurs.len(), 2);
        let (fichier, e) = &lecture.erreurs[0];
        assert!(fichier.ends_with("casse.json") && e.cle() == "erreur.json", "{e}");
        let (fichier, e) = &lecture.erreurs[1];
        assert!(fichier.ends_with("g8.json"), "{}", fichier.display());
        verifier_raison(e, "raison.copie_partagee", None);
        assert!(lire_dossier(&d.join("absent"), None).is_err());
    }

    #[test]
    fn profils_ecriture_refusee_sans_rien_ecrire() {
        let dossier = DossierTemporaire::nouveau("profils-ecriture");
        let profils = dossier.chemin().join("profils");
        let g7 = exemple("g7");
        ecrire_profil(&profils, &g7, None).expect("G7 écrit");

        // Même copie qu'un profil déjà enregistré.
        let mut g8 = g7.clone();
        g8.nom = "G8".to_owned();
        let e = ecrire_profil(&profils, &g8, None).unwrap_err();
        verifier_raison(&e, "raison.copie_partagee", None);
        assert!(!profils.join("g8.json").exists());

        // Profil invalide.
        let mut vide = g7.clone();
        vide.nom = "VIDE".to_owned();
        vide.donnees = String::new();
        assert_eq!(
            ecrire_profil(&profils, &vide, None).unwrap_err().cle(),
            "refus.dossier_vide"
        );
        assert!(!profils.join("vide.json").exists());

        // Dossier des profils dans le paquet du profil, ou dans son dossier du jeu.
        let mut dans_paquet = g7.clone();
        dans_paquet.paquet.dossier = chemin_texte(dossier.chemin());
        let e = ecrire_profil(&profils, &dans_paquet, None).unwrap_err();
        assert_eq!(e.cle(), "refus.dans_dossier_paquet", "{e}");
        let mut dans_jeu = g7.clone();
        dans_jeu.jeu = Some(chemin_texte(dossier.chemin()));
        let e = ecrire_profil(&dossier.chemin().join("autre"), &dans_jeu, None).unwrap_err();
        assert_eq!(e.cle(), "refus.dans_dossier_jeu", "{e}");
        assert!(!dossier.chemin().join("autre").exists());

        assert_eq!(lire_dossier(&profils, None).unwrap().profils, [g7]);
        assert!(temporaires_restants(&profils).is_empty());
    }

    #[test]
    fn profils_chemins_et_jetons_developpes() {
        let g7 = exemple("g7");
        let racine = Path::new(r"D:\JLVI");
        let paquet = PathBuf::from(&g7.paquet.dossier);
        assert_eq!(g7.chemin_donnees(racine), PathBuf::from(&g7.donnees));
        assert_eq!(g7.chemin_cache(racine), paquet.join("cache"));
        assert_eq!(g7.chemin_travail(racine), paquet);
        let jeu = Path::new(r"D:\jeu");
        assert_eq!(
            g7.developper(TITRE_DU_JEU, racine, jeu),
            r"D:\jeu\game_scarlett_master.exe"
        );
        assert_eq!(
            g7.developper("{cache}", racine, jeu),
            format!(r"{}\cache", g7.paquet.dossier)
        );
        assert_eq!(
            g7.developper(r"{donnees}\bindings.ini", racine, jeu),
            format!(r"{}\bindings.ini", g7.donnees)
        );
        assert_eq!(g7.developper("{inconnu} {nom", racine, jeu), "{inconnu} {nom");

        let mut sous_racine = g7.clone();
        sous_racine.donnees = r"{racine}\donnees\{nom}".to_owned();
        sous_racine.cache = r"{racine}\cache\{nom}-9914372c572606bd".to_owned();
        sous_racine.dossier_de_travail = None;
        let racine_barre = Path::new(r"D:\JLVI\");
        assert_eq!(
            sous_racine.chemin_donnees(racine_barre),
            PathBuf::from(r"D:\JLVI\donnees\G7")
        );
        assert_eq!(
            sous_racine.chemin_cache(racine_barre),
            PathBuf::from(r"D:\JLVI\cache\G7-9914372c572606bd")
        );
        assert_eq!(
            sous_racine.chemin_travail(racine_barre),
            PathBuf::from(r"D:\JLVI\travail\G7")
        );
        assert_eq!(sous_racine.developper("{travail}", racine, jeu), r"D:\JLVI\travail\G7");
        sous_racine.dossier_de_travail = Some("{racine}".to_owned());
        assert_eq!(sous_racine.chemin_travail(Path::new(r"D:\")), PathBuf::from(r"D:\"));
        // Une valeur insérée n'est jamais relue (S12).
        assert_eq!(
            sous_racine.developper("{racine}", Path::new(r"D:\{nom}"), jeu),
            r"D:\{nom}"
        );
    }

    #[test]
    fn profils_dossier_du_jeu_lu_dans_game_dir_txt() {
        let dossier = DossierTemporaire::nouveau("profils-jeu");
        let mut profil = exemple("g7");
        profil.paquet.dossier = chemin_texte(dossier.chemin());
        let fichier = dossier.chemin().join(FICHIER_DOSSIER_JEU);

        assert_eq!(profil.dossier_jeu().unwrap_err().cle(), "erreur.lecture");
        fs::write(&fichier, "\u{feff}  D:\\exemple\\jeu\\  \r\nautre ligne\r\n").unwrap();
        assert_eq!(profil.dossier_jeu().unwrap(), PathBuf::from(r"D:\exemple\jeu"));
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend("D:\\exemple\\jeu16\r\n".encode_utf16().flat_map(u16::to_le_bytes));
        fs::write(&fichier, utf16).unwrap();
        assert_eq!(profil.dossier_jeu().unwrap(), PathBuf::from(r"D:\exemple\jeu16"));
        fs::write(&fichier, "\r\n").unwrap();
        verifier_raison(&profil.dossier_jeu().unwrap_err(), "raison.champ_manquant", Some("jeu"));
        fs::write(&fichier, "jeu").unwrap();
        verifier_raison(&profil.dossier_jeu().unwrap_err(), "raison.chemin_absolu", Some("jeu"));

        profil.jeu = Some(r"D:\autre\jeu".to_owned());
        assert_eq!(profil.dossier_jeu().unwrap(), PathBuf::from(r"D:\autre\jeu"));
    }

    #[test]
    fn profils_une_copie_par_famille_de_paquet() {
        let dossier = DossierTemporaire::nouveau("profils-famille");
        let copie = dossier.chemin();
        let g7 = exemple("g7");
        let vodka = exemple("vodka");
        assert_eq!(verifier_famille_copie(&g7, copie).unwrap(), EtatCopie::NonMarquee);
        marquer_famille_copie(copie, g7.paquet.famille).expect("marque posée");
        assert_eq!(fs::read_to_string(copie.join(MARQUE_FAMILLE)).unwrap(), "larp\n");
        assert_eq!(verifier_famille_copie(&g7, copie).unwrap(), EtatCopie::Marquee);
        assert_eq!(
            verifier_famille_copie(&exemple("h6"), copie).unwrap(),
            EtatCopie::Marquee
        );
        let e = verifier_famille_copie(&vodka, copie).unwrap_err();
        assert_eq!(e.cle(), "refus.famille");
        assert_eq!(
            e.texte(),
            format!(
                "Refus\u{a0}: la copie {} a été faite pour la famille larp, et le paquet de VODKA est de la famille \
                 vodka. Chaque famille de paquets a sa propre copie.",
                copie.display()
            )
        );
        assert!(temporaires_restants(copie).is_empty());
        assert_eq!(
            marquer_famille_copie(&copie.join("absente"), Famille::Larp)
                .unwrap_err()
                .cle(),
            "erreur.ecriture"
        );
    }

    #[test]
    fn profils_forme_d_une_copie_sans_marque() {
        let dossier = DossierTemporaire::nouveau("profils-forme");
        let copie = dossier.chemin().join("copie");
        // Absente, vide, ou avec un fichier 7952987A au lieu du dossier : pas la forme d'une copie de ce jeu.
        let refus = verifier_forme_copie(&copie).unwrap_err();
        assert_eq!(refus.cle(), "refus.copie_sans_forme");
        assert!(
            refus.texte().starts_with(&format!(
                "Refus\u{a0}: la copie {} n'a pas de marque de famille",
                copie.display()
            )),
            "{}",
            refus.texte()
        );
        fs::create_dir_all(&copie).unwrap();
        assert_eq!(
            verifier_forme_copie(&copie).unwrap_err().cle(),
            "refus.copie_sans_forme"
        );
        fs::write(copie.join("7952987A"), "pas un dossier").unwrap();
        assert_eq!(
            verifier_forme_copie(&copie).unwrap_err().cle(),
            "refus.copie_sans_forme"
        );
        fs::remove_file(copie.join("7952987A")).unwrap();
        // Le dossier du titre, casse ignorée comme Windows : c'est la forme attendue, et rien n'a été écrit.
        fs::create_dir(copie.join("7952987a")).unwrap();
        verifier_forme_copie(&copie).expect("forme d'une copie de ce jeu");
        let mut noms: Vec<String> = fs::read_dir(&copie)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        noms.sort();
        assert_eq!(noms, ["7952987a"]);
    }

    #[test]
    fn profils_valeurs_par_defaut_des_champs_facultatifs() {
        let profil = lire_valeur(&modifie(|v| {
            for champ in [
                "origine",
                "dossier_de_travail",
                "prereglage",
                "pipelines_minimum",
                "prefixe_journal",
                "notes",
            ] {
                retire(v, champ);
            }
            for champ in ["sha256", "options_connues", "dll_attendues"] {
                retire(&mut v["paquet"], champ);
            }
        }))
        .expect("profil minimal");
        assert_eq!(profil.seuil_pipelines(), PIPELINES_MINIMUM_PAR_DEFAUT);
        assert_eq!(profil.prefixe(), "G7");
        assert_eq!(profil.modele_travail(), TRAVAIL_PAR_DEFAUT);
        assert_eq!(profil.prereglage_choisi(), Prereglage::Personnalise);
        assert_eq!(profil.proteges(), [PathBuf::from(&profil.source_des_sauvegardes)]);
        assert_eq!(profil.variable("LARP_DATA_DIR"), Some("{donnees}"));
        assert_eq!(profil.variable("LARP_ABSENTE"), None);
        let relu = lire_texte(&profil.vers_json().unwrap(), Path::new(FICHIER_G7)).unwrap();
        assert_eq!(relu, profil);
        for famille in Famille::TOUTES {
            assert_eq!(Famille::depuis_nom(famille.nom()), Some(famille));
        }
        for prereglage in Prereglage::TOUS {
            assert_eq!(Prereglage::depuis_nom(prereglage.nom()), Some(prereglage));
        }
    }

    #[test]
    fn profils_fichier_absent_bom_ou_json_invalide() {
        let dossier = DossierTemporaire::nouveau("profils-illisibles");
        assert_eq!(
            lire_profil(&dossier.chemin().join("g7.json")).unwrap_err().cle(),
            "erreur.lecture"
        );
        let avec_bom = format!("\u{feff}{G7}");
        assert_eq!(
            lire_texte(&avec_bom, Path::new(FICHIER_G7)).unwrap_err().cle(),
            "erreur.bom"
        );
        let virgule = G7.replacen("\"format\": 1,", "\"format\": 1,,", 1);
        let e = lire_texte(&virgule, Path::new(FICHIER_G7)).unwrap_err();
        assert_eq!((e.cle(), e.parametre("ligne")), ("erreur.json", Some("2")));
        assert!(
            e.texte()
                .starts_with(r"X:\profils\g7.json n'est pas un JSON valide, ligne 2 ("),
            "{e}"
        );
    }
}
