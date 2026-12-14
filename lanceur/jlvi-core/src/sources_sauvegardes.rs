//! Recherche, en lecture seule, des dossiers de sauvegardes laissés sur ce PC par d'autres lanceurs (idée du lanceur
//! vodka 0.7.0, `find_saves` de `pcsetup.rs`) : la page Profils et l'assistant « Importer mes sauvegardes d'un autre
//! lanceur » les proposent comme source de la copie d'un profil.
//!
//! Où l'on cherche (rien d'autre n'est ouvert), dans cet ordre (un dossier trouvé deux fois garde le premier nom de
//! lanceur) :
//! - les dossiers nommés par l'environnement de la session : `LARP_DATA_DIR` et `VICTORY_DATA_DIR` ;
//! - le lanceur vodka : son dossier sous `%APPDATA%` ([`DOSSIER_VODKA`]), son `launcher-config.json`
//!   (`paths.dataDir`, et le `data` de `paths.gameDir`), son `data` et lui-même ; de même pour vodka-rdna
//!   ([`DOSSIER_VODKA_RDNA`]) et pour leur base sous le dossier des données utilisateur du dump quand il existe
//!   ([`Emplacements::bases_vodka`]) ;
//! - sous `%LOCALAPPDATA%` : `larp\data` (larp.exe, vodka.exe, MiniXS, larp-amd lancés sans lanceur), `victory\data`
//!   et ses `data-…` (VIctory, FoxHound, MiniXS Launcher), les dossiers de données du `config.json` du MiniXS Launcher
//!   (`minivi-launcher`, et `portable-data` de son dossier d'installation), `darner\data` ; puis chaque dossier dont le
//!   nom contient un mot de [`MOTS_DES_LANCEURS`], lui-même, son `data`, et le `data` de chacun de ses sous-dossiers ;
//! - le `data` du dossier de chaque jeu (le lanceur vodka y met ses données quand ce dossier existe) ;
//! - le `data` de chaque paquet de couche trouvé (les paquets LarpCity et larp-amd ont leur `data` à côté de `bin`).
//!
//! Un dossier n'est retenu que s'il a des sauvegardes d'histoire lisibles ([`examen_sauvegardes::examiner`]), et
//! jamais s'il est sous la racine de JLVI (les copies des profils) ou s'il passe par un lien ou une jonction. Les
//! sources sont classées de la sauvegarde la plus récente à la plus ancienne. Rien n'est écrit, rien n'est suivi ; un
//! fichier de réglages d'un autre lanceur n'est lu que s'il est un simple fichier d'au plus 1 Mio.
//!
//! [`examiner_dossier_choisi`] vérifie un dossier donné à la main (« Choisir un dossier… ») avec les mêmes règles.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::examen_sauvegardes::{self, Examen};
use crate::textes::{texte, texte_avec};

/// Mots cherchés dans les noms des dossiers de `%LOCALAPPDATA%` (casse ignorée). `americas` et `gta` viennent de
/// vodka 0.7.0 ; les autres sont les familles de paquets et les lanceurs que JLVI connaît.
pub const MOTS_DES_LANCEURS: &[&str] = &[
    "larp", "vodka", "victory", "foxhound", "minixs", "minivi", "darner", "americas", "gta",
];
/// Dossier de données du lanceur vodka sous `%APPDATA%` (comme [`crate::chemins::dossiers_des_autres_lanceurs`]).
pub const DOSSIER_VODKA: &str = "app.skuza.vodka"; // jlvi-securite: lecture seule
/// Dossier de données du lanceur vodka-rdna sous `%APPDATA%`.
pub const DOSSIER_VODKA_RDNA: &str = "app.vglalala.vodka-rdna";
/// Réglages des lanceurs vodka et vodka-rdna, dans leur dossier de données.
pub const CONFIG_VODKA: &str = "launcher-config.json";
/// Dossier du MiniXS Launcher sous `%LOCALAPPDATA%`, et son fichier de réglages.
pub const DOSSIER_MINIXS: &str = "minivi-launcher";
pub const CONFIG_MINIXS: &str = "config.json";
/// Dossiers d'installation du MiniXS Launcher sous `%LOCALAPPDATA%` ; en mode portable, ses données sont dans
/// `portable-data`.
pub const INSTALLATIONS_MINIXS: &[&str] = &["MiniXS Launcher", "MiniVI Launcher"];
pub const DONNEES_PORTABLES_MINIXS: &str = "portable-data";
/// Sous-dossier de données d'un lanceur (`LARP_DATA_DIR` par défaut de larp et vodka).
pub const SOUS_DOSSIER_DONNEES: &str = "data";
/// Variables d'environnement qui nomment un dossier de données.
pub const VARIABLES_DONNEES: &[&str] = &["LARP_DATA_DIR", "VICTORY_DATA_DIR"];
/// Au plus ce nombre de sources rendues (les plus récentes).
pub const SOURCES_MAX: usize = 24;
/// Au plus ce nombre de dossiers examinés : une recherche ne doit pas lire tout un disque.
pub const CANDIDATS_MAX: usize = 512;
/// Fichier de réglages d'un autre lanceur lu au plus.
pub const TAILLE_CONFIG_MAX: u64 = 1 << 20;
/// Profils du MiniXS Launcher lus au plus.
pub const PROFILS_MINIXS_MAX: usize = 64;
/// Au plus ce nombre de fichiers comptés dans une source (au-delà, le compte est donné comme minimum).
pub const FICHIERS_COMPTES_MAX: u64 = 200_000;

/// Le lanceur d'où vient une source : il donne seulement son nom affiché.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lanceur {
    /// Le `larp\data` de `%LOCALAPPDATA%` : larp.exe, vodka.exe, MiniXS ou larp-amd lancés sans lanceur.
    Larp,
    LarpCity,
    /// Le `data` d'un paquet de couche trouvé sur ce PC (LarpCity, larp-amd).
    Paquet,
    Vodka,
    VodkaRdna,
    /// Le `data` d'un dossier du jeu (lanceur vodka).
    DossierDuJeu,
    /// Le dossier `victory` de `%LOCALAPPDATA%` : VIctory, FoxHound, MiniXS Launcher.
    Victory,
    MiniXS,
    Darner,
    Americas,
    /// Dossier nommé par `LARP_DATA_DIR` ou `VICTORY_DATA_DIR`.
    Variable,
    /// Dossier de `%LOCALAPPDATA%` au nom de jeu (`gta`…), lanceur inconnu.
    Autre,
    /// Dossier choisi à la main.
    Manuel,
}

impl Lanceur {
    /// Tous les lanceurs (pour les tests des textes).
    pub const TOUS: [Lanceur; 13] = [
        Lanceur::Larp,
        Lanceur::LarpCity,
        Lanceur::Paquet,
        Lanceur::Vodka,
        Lanceur::VodkaRdna,
        Lanceur::DossierDuJeu,
        Lanceur::Victory,
        Lanceur::MiniXS,
        Lanceur::Darner,
        Lanceur::Americas,
        Lanceur::Variable,
        Lanceur::Autre,
        Lanceur::Manuel,
    ];

    /// Identifiant stable (`larp`, `vodka`…), pour la page.
    pub fn identifiant(self) -> &'static str {
        match self {
            Lanceur::Larp => "larp",
            Lanceur::LarpCity => "larpcity",
            Lanceur::Paquet => "paquet",
            Lanceur::Vodka => "vodka",
            Lanceur::VodkaRdna => "vodka-rdna",
            Lanceur::DossierDuJeu => "dossier-du-jeu",
            Lanceur::Victory => "victory",
            Lanceur::MiniXS => "minixs",
            Lanceur::Darner => "darner",
            Lanceur::Americas => "americas",
            Lanceur::Variable => "variable",
            Lanceur::Autre => "autre",
            Lanceur::Manuel => "manuel",
        }
    }

    /// Clé du nom affiché.
    pub fn cle_texte(self) -> &'static str {
        match self {
            Lanceur::Larp => "import.lanceur.larp",
            Lanceur::LarpCity => "import.lanceur.larpcity",
            Lanceur::Paquet => "import.lanceur.paquet",
            Lanceur::Vodka => "import.lanceur.vodka",
            Lanceur::VodkaRdna => "import.lanceur.vodka_rdna",
            Lanceur::DossierDuJeu => "import.lanceur.dossier_du_jeu",
            Lanceur::Victory => "import.lanceur.victory",
            Lanceur::MiniXS => "import.lanceur.minixs",
            Lanceur::Darner => "import.lanceur.darner",
            Lanceur::Americas => "import.lanceur.americas",
            Lanceur::Variable => "import.lanceur.variable",
            Lanceur::Autre => "import.lanceur.autre",
            Lanceur::Manuel => "import.lanceur.manuel",
        }
    }

    /// Nom affiché, dans la langue des textes.
    pub fn nom(self) -> String {
        texte(self.cle_texte())
    }

    /// Lanceur deviné sur le nom d'un dossier de `%LOCALAPPDATA%` (casse ignorée).
    pub fn d_apres_le_nom(nom: &str) -> Self {
        let nom = nom.to_lowercase();
        if nom.contains("larpcity") {
            Lanceur::LarpCity
        } else if nom.contains("vodka") && nom.contains("rdna") {
            Lanceur::VodkaRdna
        } else if nom.contains("vodka") {
            Lanceur::Vodka
        } else if nom.contains("victory") || nom.contains("foxhound") {
            Lanceur::Victory
        } else if nom.contains("minixs") || nom.contains("minivi") {
            Lanceur::MiniXS
        } else if nom.contains("darner") {
            Lanceur::Darner
        } else if nom.contains("americas") {
            Lanceur::Americas
        } else if nom.contains("larp") {
            Lanceur::Larp
        } else {
            Lanceur::Autre
        }
    }
}

/// Un dossier de sauvegardes trouvé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTrouvee {
    /// Le dossier à donner comme `source_des_sauvegardes` (celui qui contient `7952987A`).
    pub dossier: PathBuf,
    pub examen: Examen,
    /// Le lanceur qui l'a laissé.
    pub lanceur: Lanceur,
    /// Fichiers sous `7952987A`, au plus [`FICHIERS_COMPTES_MAX`] ; `fichiers_complet` est faux au-delà.
    pub fichiers: u64,
    pub fichiers_complet: bool,
}

/// Où chercher, lu dans l'environnement : `%LOCALAPPDATA%`, `%APPDATA%`, les dossiers de jeu et de paquet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Emplacements {
    pub local: Option<PathBuf>,
    pub itinerant: Option<PathBuf>,
    /// Dossiers des jeux (profils, recherche de la page Machine).
    pub jeux: Vec<PathBuf>,
    /// Dossiers des paquets de couche trouvés sur ce PC : leur `data`.
    pub paquets: Vec<PathBuf>,
    /// Dossiers de données nommés par l'environnement ([`VARIABLES_DONNEES`]).
    pub variables: Vec<PathBuf>,
    /// Bases des lanceurs vodka hors de `%APPDATA%`, avec leur lanceur.
    pub bases_vodka: Vec<(PathBuf, Lanceur)>,
}

/// Dossier des données utilisateur que les lanceurs vodka préfèrent quand il existe.
const USERDATA: &str = r"F:\UserData"; // jlvi-securite: lecture seule (base des lanceurs vodka, jamais écrite)

impl Emplacements {
    /// `%LOCALAPPDATA%`, `%APPDATA%`, `LARP_DATA_DIR`, `VICTORY_DATA_DIR` et les bases vodka de la session, et les
    /// dossiers de jeu donnés.
    pub fn de_la_session(jeux: Vec<PathBuf>) -> Self {
        let lire = |nom: &str| {
            std::env::var_os(nom)
                .filter(|valeur| !valeur.is_empty())
                .map(PathBuf::from)
        };
        let variables = VARIABLES_DONNEES
            .iter()
            .filter_map(|nom| std::env::var(nom).ok())
            .filter_map(|valeur| chemin_absolu(valeur.trim().trim_matches('"')))
            .collect();
        let mut bases_vodka = Vec::new();
        let userdata = Path::new(USERDATA);
        if vrai_dossier(userdata) {
            bases_vodka.push((userdata.join("larp-launcher"), Lanceur::Vodka));
            bases_vodka.push((userdata.join("vodka-rdna-launcher"), Lanceur::VodkaRdna));
        }
        Emplacements {
            local: lire("LOCALAPPDATA"),
            itinerant: lire("APPDATA"),
            jeux,
            paquets: Vec::new(),
            variables,
            bases_vodka,
        }
    }
}

/// Les dossiers à examiner, avec leur lanceur, dans l'ordre du module (voir son en-tête).
pub fn candidats(emplacements: &Emplacements) -> Vec<(PathBuf, Lanceur)> {
    let mut candidats = Vec::new();
    for dossier in &emplacements.variables {
        candidats.push((dossier.clone(), Lanceur::Variable));
    }
    let mut bases_vodka = Vec::new();
    if let Some(itinerant) = &emplacements.itinerant {
        bases_vodka.push((itinerant.join(DOSSIER_VODKA), Lanceur::Vodka));
        bases_vodka.push((itinerant.join(DOSSIER_VODKA_RDNA), Lanceur::VodkaRdna));
    }
    bases_vodka.extend(emplacements.bases_vodka.iter().cloned());
    for (base, lanceur) in bases_vodka {
        for dossier in donnees_de_vodka(&base.join(CONFIG_VODKA)) {
            candidats.push((dossier, lanceur));
        }
        candidats.push((base.join(SOUS_DOSSIER_DONNEES), lanceur));
        candidats.push((base, lanceur));
    }
    if let Some(local) = &emplacements.local {
        candidats.push((local.join("larp").join(SOUS_DOSSIER_DONNEES), Lanceur::Larp));
        let victory = local.join("victory");
        candidats.push((victory.join(SOUS_DOSSIER_DONNEES), Lanceur::Victory));
        for sous in sous_dossiers(&victory) {
            // Dossiers de données des profils du MiniXS Launcher : `data-profile2`…
            if sous
                .file_name()
                .is_some_and(|nom| nom.to_string_lossy().to_lowercase().starts_with(SOUS_DOSSIER_DONNEES))
            {
                candidats.push((sous, Lanceur::Victory));
            }
        }
        for dossier in donnees_de_minixs(&local.join(DOSSIER_MINIXS).join(CONFIG_MINIXS)) {
            candidats.push((dossier, Lanceur::MiniXS));
        }
        for installation in INSTALLATIONS_MINIXS {
            let portable = local.join(installation).join(DONNEES_PORTABLES_MINIXS);
            for dossier in donnees_de_minixs(&portable.join(CONFIG_MINIXS)) {
                candidats.push((dossier, Lanceur::MiniXS));
            }
            candidats.push((portable.join(SOUS_DOSSIER_DONNEES), Lanceur::MiniXS));
        }
        candidats.push((local.join("darner").join(SOUS_DOSSIER_DONNEES), Lanceur::Darner));
        for dossier in sous_dossiers(local) {
            let nom = dossier
                .file_name()
                .map(|nom| nom.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !MOTS_DES_LANCEURS.iter().any(|mot| nom.contains(mot)) {
                continue;
            }
            let lanceur = Lanceur::d_apres_le_nom(&nom);
            candidats.push((dossier.clone(), lanceur));
            candidats.push((dossier.join(SOUS_DOSSIER_DONNEES), lanceur));
            for sous in sous_dossiers(&dossier) {
                if !sous
                    .file_name()
                    .is_some_and(|nom| nom.eq_ignore_ascii_case(SOUS_DOSSIER_DONNEES))
                {
                    candidats.push((sous.join(SOUS_DOSSIER_DONNEES), lanceur));
                }
            }
        }
    }
    for jeu in &emplacements.jeux {
        candidats.push((jeu.join(SOUS_DOSSIER_DONNEES), Lanceur::DossierDuJeu));
    }
    for paquet in &emplacements.paquets {
        candidats.push((paquet.join(SOUS_DOSSIER_DONNEES), Lanceur::Paquet));
    }
    candidats
}

/// Cherche les sources ; `exclus` : dossiers dont rien ne doit être proposé (la racine de JLVI).
pub fn chercher(emplacements: &Emplacements, exclus: &[PathBuf]) -> Vec<SourceTrouvee> {
    let exclus: Vec<String> = exclus.iter().map(|dossier| cle(dossier)).collect();
    let mut vus = BTreeSet::new();
    let mut sources = Vec::new();
    for (candidat, lanceur) in candidats(emplacements).into_iter().take(CANDIDATS_MAX) {
        let cle_candidat = cle(&candidat);
        if !vus.insert(cle_candidat.clone()) {
            continue;
        }
        if exclus.iter().any(|exclu| sous(&cle_candidat, exclu)) {
            continue;
        }
        if !sans_lien(&candidat) || !chemin_sans_lien(&candidat) {
            continue;
        }
        let Ok(examen) = examen_sauvegardes::examiner(&candidat) else {
            continue;
        };
        if examen.histoires > 0 {
            sources.push(SourceTrouvee {
                dossier: candidat,
                examen,
                lanceur,
                fichiers: 0,
                fichiers_complet: true,
            });
        }
    }
    sources.sort_by(|a, b| {
        b.examen
            .plus_recente
            .cmp(&a.examen.plus_recente)
            .then_with(|| a.dossier.cmp(&b.dossier))
    });
    sources.truncate(SOURCES_MAX);
    for source in &mut sources {
        (source.fichiers, source.fichiers_complet) = compter_fichiers(&source.dossier);
    }
    sources
}

/// Vérifie un dossier choisi à la main et en fait une source : le dossier de données lui-même (qui contient
/// `7952987A`), son dossier `7952987A`, ou un dossier qui contient `data\7952987A` (dossier d'un paquet). Refusé, avec
/// la raison : chemin relatif, dossier absent, lien ou jonction (sur le chemin ou dedans), pas de `7952987A`, dans la
/// racine de JLVI, sauvegardes illisibles, conteneur que la couche ne pourrait pas ouvrir, aucune sauvegarde
/// d'histoire. Rien n'est écrit.
pub fn examiner_dossier_choisi(saisie: &Path, exclus: &[PathBuf]) -> Result<SourceTrouvee, String> {
    let affiche = saisie.display().to_string();
    if !saisie.is_absolute() || saisie.components().any(|composant| composant == Component::ParentDir) {
        return Err(texte_avec("import.manuel.relatif", &[("dossier", &affiche)]));
    }
    let Ok(meta) = fs::symlink_metadata(saisie) else {
        return Err(texte_avec("import.manuel.absent", &[("dossier", &affiche)]));
    };
    if est_lien(&meta) || !chemin_sans_lien(saisie) {
        return Err(texte_avec("import.manuel.lien", &[("dossier", &affiche)]));
    }
    if !meta.is_dir() {
        return Err(texte_avec("import.manuel.pas_une_source", &[("dossier", &affiche)]));
    }
    let titre = examen_sauvegardes::DOSSIER_TITRE;
    let dossier = if saisie.file_name().is_some_and(|nom| nom.eq_ignore_ascii_case(titre)) {
        saisie.parent().map(Path::to_path_buf).unwrap_or_default()
    } else if fs::symlink_metadata(saisie.join(titre)).is_ok() {
        saisie.to_path_buf()
    } else if fs::symlink_metadata(saisie.join(SOUS_DOSSIER_DONNEES).join(titre)).is_ok() {
        saisie.join(SOUS_DOSSIER_DONNEES)
    } else {
        return Err(texte_avec("import.manuel.pas_une_source", &[("dossier", &affiche)]));
    };
    verifier_source(&dossier, Lanceur::Manuel, exclus)
}

/// Revérifie une source (trouvée ou choisie) juste avant de s'en servir, avec les règles de [`examiner_dossier_choisi`]
/// sur le dossier exact.
pub fn verifier_source(dossier: &Path, lanceur: Lanceur, exclus: &[PathBuf]) -> Result<SourceTrouvee, String> {
    let affiche = dossier.display().to_string();
    if !dossier.is_absolute() || dossier.components().any(|composant| composant == Component::ParentDir) {
        return Err(texte_avec("import.manuel.relatif", &[("dossier", &affiche)]));
    }
    let cle_dossier = cle(dossier);
    if exclus.iter().any(|exclu| sous(&cle_dossier, &cle(exclu))) {
        return Err(texte_avec("import.manuel.jlvi", &[("dossier", &affiche)]));
    }
    let titre = dossier.join(examen_sauvegardes::DOSSIER_TITRE);
    if fs::symlink_metadata(dossier).is_err() || fs::symlink_metadata(&titre).is_err() {
        return Err(texte_avec("import.manuel.pas_une_source", &[("dossier", &affiche)]));
    }
    let sauvegardes = titre.join(examen_sauvegardes::DOSSIER_SAUVEGARDES);
    if !chemin_sans_lien(dossier)
        || !vrai_dossier(dossier)
        || !vrai_dossier(&titre)
        || fs::symlink_metadata(&sauvegardes).is_ok_and(|meta| est_lien(&meta))
    {
        return Err(texte_avec("import.manuel.lien", &[("dossier", &affiche)]));
    }
    let examen = examen_sauvegardes::examiner(dossier).map_err(|erreur| {
        texte_avec(
            "import.manuel.illisible",
            &[("dossier", &affiche), ("detail", &erreur.to_string())],
        )
    })?;
    if !examen.inutilisables.is_empty() {
        return Err(texte_avec(
            "import.manuel.inutilisables",
            &[("dossier", &affiche), ("liste", &examen.inutilisables.join(", "))],
        ));
    }
    if examen.histoires == 0 {
        return Err(texte_avec("import.manuel.aucune_histoire", &[("dossier", &affiche)]));
    }
    let (fichiers, fichiers_complet) = compter_fichiers(dossier);
    Ok(SourceTrouvee {
        dossier: dossier.to_path_buf(),
        examen,
        lanceur,
        fichiers,
        fichiers_complet,
    })
}

/// Fichiers sous `<donnees>\7952987A`, sans suivre de lien ni de jonction, au plus [`FICHIERS_COMPTES_MAX`] ; le
/// booléen est faux si le compte s'est arrêté sur cette borne.
pub fn compter_fichiers(donnees: &Path) -> (u64, bool) {
    let mut nombre = 0;
    let mut a_voir = vec![donnees.join(examen_sauvegardes::DOSSIER_TITRE)];
    while let Some(dossier) = a_voir.pop() {
        if !vrai_dossier(&dossier) {
            continue;
        }
        let Ok(entrees) = fs::read_dir(&dossier) else {
            continue;
        };
        for entree in entrees.filter_map(Result::ok) {
            let chemin = entree.path();
            let Ok(meta) = fs::symlink_metadata(&chemin) else {
                continue;
            };
            if meta.is_dir() {
                a_voir.push(chemin);
            } else if meta.is_file() {
                nombre += 1;
                if nombre >= FICHIERS_COMPTES_MAX {
                    return (nombre, false);
                }
            }
        }
    }
    (nombre, true)
}

/// Le résumé d'un examen, dans la langue des textes : « Sauvegardes d'histoire lisibles : N ; la plus récente date
/// du … » (mêmes textes que l'import en ligne de commande).
pub fn resume(examen: &Examen) -> String {
    if examen.histoires == 0 {
        return texte("import.histoires.aucune");
    }
    let nombre = examen.histoires.to_string();
    match examen.plus_recente.and_then(examen_sauvegardes::date_et_heure_locales) {
        Some((date, heure)) => texte_avec(
            "import.histoires.recente",
            &[("nombre", &nombre), ("date", &date), ("heure", &heure)],
        ),
        None => texte_avec("import.histoires.nombre", &[("nombre", &nombre)]),
    }
}

/// Même dossier pour Windows : composants normaux, casse ignorée, séparateurs unifiés.
pub fn cle(chemin: &Path) -> String {
    let mut morceaux = Vec::new();
    for composant in chemin.components() {
        match composant {
            Component::Prefix(prefixe) => morceaux.push(prefixe.as_os_str().to_string_lossy().to_lowercase()),
            Component::Normal(nom) => morceaux.push(nom.to_string_lossy().to_lowercase()),
            Component::ParentDir => {
                morceaux.pop();
            }
            Component::RootDir | Component::CurDir => {}
        }
    }
    morceaux.join("\\")
}

/// Clés de `fr.json` employées par ce module (avec celles de [`Lanceur::cle_texte`]).
pub const CLES_TEXTE: &[&str] = &[
    "import.histoires.aucune",
    "import.histoires.nombre",
    "import.histoires.recente",
    "import.manuel.relatif",
    "import.manuel.absent",
    "import.manuel.lien",
    "import.manuel.pas_une_source",
    "import.manuel.jlvi",
    "import.manuel.illisible",
    "import.manuel.inutilisables",
    "import.manuel.aucune_histoire",
];

/// `chemin` est `dossier` ou sous lui (clés de [`cle`]).
fn sous(chemin: &str, dossier: &str) -> bool {
    !dossier.is_empty()
        && (chemin == dossier
            || chemin
                .strip_prefix(dossier)
                .is_some_and(|reste| reste.starts_with('\\')))
}

/// Un chemin absolu tiré d'un texte (variable d'environnement, réglage d'un autre lanceur) : non vide, sans caractère
/// de contrôle, sans `..`, au plus 1 024 caractères ; `None` sinon.
fn chemin_absolu(texte: &str) -> Option<PathBuf> {
    let texte = texte.trim();
    if texte.is_empty() || texte.chars().count() > 1024 || texte.chars().any(char::is_control) {
        return None;
    }
    let chemin = PathBuf::from(texte);
    (chemin.is_absolute() && !chemin.components().any(|composant| composant == Component::ParentDir)).then_some(chemin)
}

/// Un fichier JSON de réglages d'un autre lanceur : un simple fichier (ni lien ni jonction) d'au plus
/// [`TAILLE_CONFIG_MAX`] octets ; `None` s'il manque ou ne se lit pas.
fn lire_json(fichier: &Path) -> Option<serde_json::Value> {
    let meta = fs::symlink_metadata(fichier).ok()?;
    if !meta.is_file() || est_lien(&meta) || meta.len() > TAILLE_CONFIG_MAX {
        return None;
    }
    let octets = fs::read(fichier).ok()?;
    let texte = String::from_utf8(octets).ok()?;
    serde_json::from_str(texte.trim_start_matches('\u{feff}')).ok()
}

/// Texte d'un champ JSON, en chemin absolu.
fn champ_chemin(valeur: &serde_json::Value, chemin: &[&str]) -> Option<PathBuf> {
    let mut courant = valeur;
    for cle in chemin {
        courant = courant.get(cle)?;
    }
    chemin_absolu(courant.as_str()?)
}

/// Dossiers de données d'un `launcher-config.json` des lanceurs vodka : `paths.dataDir`, et le `data` de
/// `paths.gameDir` (le lanceur y range ses données quand ce dossier existe).
fn donnees_de_vodka(fichier: &Path) -> Vec<PathBuf> {
    let Some(config) = lire_json(fichier) else {
        return Vec::new();
    };
    let mut dossiers = Vec::new();
    if let Some(dossier) = champ_chemin(&config, &["paths", "dataDir"]) {
        dossiers.push(dossier);
    }
    if let Some(jeu) = champ_chemin(&config, &["paths", "gameDir"]) {
        dossiers.push(jeu.join(SOUS_DOSSIER_DONNEES));
    }
    dossiers
}

/// Dossiers de données d'un `config.json` du MiniXS Launcher : `data_dir` des réglages et de chaque profil, et le
/// `data` de leur `data_root_dir`.
fn donnees_de_minixs(fichier: &Path) -> Vec<PathBuf> {
    let Some(config) = lire_json(fichier) else {
        return Vec::new();
    };
    let mut reglages = vec![config.get("launch_settings")];
    if let Some(profils) = config.get("profiles").and_then(serde_json::Value::as_array) {
        reglages.extend(
            profils
                .iter()
                .take(PROFILS_MINIXS_MAX)
                .map(|profil| profil.get("settings")),
        );
    }
    let mut dossiers = Vec::new();
    for reglage in reglages.into_iter().flatten() {
        if let Some(dossier) = champ_chemin(reglage, &["data_dir"]) {
            dossiers.push(dossier);
        }
        if let Some(racine) = champ_chemin(reglage, &["data_root_dir"]) {
            dossiers.push(racine.join(SOUS_DOSSIER_DONNEES));
        }
    }
    dossiers
}

/// Sous-dossiers réels (ni lien ni jonction) de `dossier`, triés ; vide si `dossier` ne se lit pas.
fn sous_dossiers(dossier: &Path) -> Vec<PathBuf> {
    let Ok(entrees) = fs::read_dir(dossier) else {
        return Vec::new();
    };
    let mut dossiers: Vec<PathBuf> = entrees
        .filter_map(Result::ok)
        .map(|entree| entree.path())
        .filter(|chemin| vrai_dossier(chemin))
        .collect();
    dossiers.sort();
    dossiers
}

/// Lien symbolique ou point d'analyse (jonction).
fn est_lien(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT : lien symbolique ou jonction.
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}

/// Un dossier, pas un lien ni une jonction (ni un fichier).
fn vrai_dossier(chemin: &Path) -> bool {
    fs::symlink_metadata(chemin).is_ok_and(|meta| meta.file_type().is_dir() && !est_lien(&meta))
}

/// Le candidat et son dossier `7952987A` sont de vrais dossiers : une source qui passe par un lien ou une jonction
/// mènerait ailleurs que ce que la page montre. Avec [`chemin_sans_lien`] (aucun parent n'en est un), une source
/// trouvée passe aussi la revérification de [`verifier_source`].
fn sans_lien(candidat: &Path) -> bool {
    vrai_dossier(candidat) && vrai_dossier(&candidat.join(examen_sauvegardes::DOSSIER_TITRE))
}

/// Ni le chemin ni aucun de ses parents (hors la racine du disque) n'est un lien ou une jonction : pour un dossier
/// choisi à la main.
fn chemin_sans_lien(chemin: &Path) -> bool {
    chemin
        .ancestors()
        .filter(|parent| parent.parent().is_some())
        .all(|parent| fs::symlink_metadata(parent).is_ok_and(|meta| !est_lien(&meta)))
}

#[cfg(test)]
mod tests;
