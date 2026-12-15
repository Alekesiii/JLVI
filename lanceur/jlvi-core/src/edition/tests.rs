//! Tests de `edition.rs` (jalon 214 b). Tout se passe dans des dossiers temporaires de `%TEMP%` : une racine de JLVI,
//! un faux jeu, un faux paquet et de fausses « vraies sauvegardes » ; aucun test ne touche au vrai jeu ni à de vrais
//! réglages.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::config::essais::{DossierTemporaire, cles_citees, temporaires_restants};
use crate::textes;

/// Les profils d'exemple du dépôt.
const EXEMPLES: [(&str, &str); 6] = [
    ("g7.json", include_str!("../../../exemples/profils/g7.json")),
    ("h2.json", include_str!("../../../exemples/profils/h2.json")),
    ("h4.json", include_str!("../../../exemples/profils/h4.json")),
    ("h6.json", include_str!("../../../exemples/profils/h6.json")),
    (
        "fpl-leger.json",
        include_str!("../../../exemples/profils/fpl-leger.json"),
    ),
    ("vodka.json", include_str!("../../../exemples/profils/vodka.json")),
];

const FORMAT_MD: &str = include_str!("../../../exemples/profils/FORMAT.md");
/// Traduction française de `FORMAT.md` : mêmes tableaux, titres en français.
const FORMAT_FR_MD: &str = include_str!("../../../exemples/profils/FORMAT.fr.md");

/// Installation complète dans un dossier temporaire : racine (avec `jlvi.json` et le profil `TEST`, profil par
/// défaut), faux jeu, faux paquet et fausses vraies sauvegardes.
struct Installation {
    _dossier: DossierTemporaire,
    base: PathBuf,
    racine: PathBuf,
    config: PathBuf,
    jeu: PathBuf,
    paquet: PathBuf,
    sauvegardes: PathBuf,
}

impl Installation {
    fn nouvelle(nom: &str) -> Self {
        let dossier = DossierTemporaire::nouveau(&format!("edition-{nom}"));
        let base = dossier.chemin().to_path_buf();
        let racine = base.join("racine");
        let jeu = base.join("jeu");
        let paquet = base.join("paquet");
        let sauvegardes = base.join("vraies-sauvegardes");
        for sous_dossier in [
            racine.join("profils"),
            jeu.clone(),
            paquet.join("bin"),
            sauvegardes.join("7952987A"),
        ] {
            fs::create_dir_all(sous_dossier).unwrap();
        }
        fs::write(jeu.join("game_scarlett_master.exe"), "faux jeu").unwrap();
        fs::write(paquet.join("bin").join("larp.exe"), "faux exe de la couche").unwrap();
        fs::write(sauvegardes.join("7952987A").join("settings.ini"), "upscaler=dlss\n").unwrap();
        let config = racine.join(config::NOM_FICHIER_CONFIG);
        let mut reglages = Config::nouvelle(&racine);
        reglages.drapeau_banc = Some(base.join("aucune-serie.flag"));
        reglages.profil_par_defaut = Some("TEST".to_owned());
        reglages.ecrire(&config).unwrap();
        let installation = Self {
            _dossier: dossier,
            base,
            racine,
            config,
            jeu,
            paquet,
            sauvegardes,
        };
        profils::ecrire_profil(
            &installation.racine.join("profils"),
            &installation.profil("TEST"),
            Some(&installation.racine),
        )
        .unwrap();
        installation
    }

    /// Profil valide de ce nom, sur le faux paquet et le faux jeu.
    fn profil(&self, nom: &str) -> Profil {
        let sha = empreintes::empreinte_fichier(&self.paquet.join(EXE_PAR_DEFAUT))
            .unwrap()
            .complete();
        Profil {
            nom: nom.to_owned(),
            libelle: format!("Profil {nom}"),
            origine: None,
            paquet: Paquet {
                dossier: chemin_texte(&self.paquet),
                exe: EXE_PAR_DEFAUT.to_owned(),
                famille: Famille::Larp,
                sha256_debut: sha[..16].to_owned(),
                sha256: Some(sha),
                options_connues: None,
                dll_attendues: None,
            },
            jeu: Some(chemin_texte(&self.jeu)),
            donnees: DONNEES_PAR_DEFAUT.to_owned(),
            source_des_sauvegardes: chemin_texte(&self.sauvegardes),
            dossiers_proteges: None,
            cache: r"{racine}\cache\{nom}".to_owned(),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: Some(0),
            prefixe_journal: None,
            variables: vec![
                ("LARP_CACHE_DIR".to_owned(), "{cache}".to_owned()),
                ("LARP_DATA_DIR".to_owned(), "{donnees}".to_owned()),
                ("LARP_FRAME_RATE".to_owned(), "30".to_owned()),
            ],
            arguments: ARGUMENTS_PAR_DEFAUT.iter().map(|a| (*a).to_owned()).collect(),
            code_tiers: None,
            notes: None,
        }
    }

    fn edition(&self) -> Edition {
        Edition::ouvrir(&self.config).expect("ouverture des réglages")
    }

    fn fichier_profil(&self, nom: &str) -> PathBuf {
        self.racine
            .join("profils")
            .join(format!("{}.json", nom.to_ascii_lowercase()))
    }

    fn instantanes(&self) -> Vec<PathBuf> {
        let dossier = self.racine.join(DOSSIER_INSTANTANES);
        let mut liste: Vec<PathBuf> = match fs::read_dir(&dossier) {
            Ok(entrees) => entrees.flatten().map(|e| e.path()).collect(),
            Err(_) => Vec::new(),
        };
        liste.sort();
        liste
    }
}

/// Tout l'arbre d'un dossier : chemin relatif → contenu (`None` pour un dossier).
fn arbre(dossier: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn parcourir(base: &Path, dossier: &Path, sortie: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        let Ok(entrees) = fs::read_dir(dossier) else { return };
        for entree in entrees.flatten() {
            let chemin = entree.path();
            let relatif = chemin.strip_prefix(base).unwrap().to_path_buf();
            if chemin.is_dir() {
                sortie.insert(relatif, None);
                parcourir(base, &chemin, sortie);
            } else {
                sortie.insert(relatif, Some(fs::read(&chemin).unwrap()));
            }
        }
    }
    let mut sortie = BTreeMap::new();
    parcourir(dossier, dossier, &mut sortie);
    sortie
}

fn refus(resultat: Result<CompteRendu, Echec>) -> Echec {
    let echec = resultat.expect_err("l'opération devait être refusée");
    assert!(!echec.message.contains("[texte manquant"), "{}", echec.message);
    echec
}

fn verifier_refus(resultat: Result<CompteRendu, Echec>, cle: &str) -> Echec {
    let echec = refus(resultat);
    assert_eq!(echec.genre, GenreEchec::Refus, "{echec:?}");
    assert_eq!(echec.cle, cle, "{}", echec.message);
    echec
}

// ---------------------------------------------------------------------------------------------------------------
// Textes
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn chaque_cle_citee_existe_dans_fr_json() {
    let source = include_str!("../edition.rs");
    let cles = cles_citees(source);
    assert!(cles.len() >= 15, "clés trouvées : {cles:?}");
    for cle in cles {
        assert!(textes::existe(&cle), "clé absente de fr.json : {cle}");
    }
    // Les autres familles citées telles quelles.
    for famille in ["\"parametres.", "\"avertissement.", "\"commun.", "\"app."] {
        let mut reste = source;
        while let Some(debut) = reste.find(famille) {
            let apres = &reste[debut + 1..];
            let fin = apres.find('"').unwrap();
            let cle = &apres[..fin];
            let gabarit =
                cle.ends_with('.') || cle.contains('{') || matches!(cle, "parametres.reglages" | "parametres.profil");
            if !gabarit {
                assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
            }
            reste = &apres[fin..];
        }
    }
}

#[test]
fn chaque_texte_du_schema_existe() {
    let schema = schema();
    let toutes = schema.reglages.iter().chain(&schema.profil).chain(&schema.variables);
    for description in toutes {
        for cle in description.cle_libelle.iter().chain([&description.cle_description]) {
            assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
        }
        for texte in [
            &description.libelle,
            &description.description,
            &description.texte_genre,
            &description.texte_defaut,
            &description.texte_redemarrage,
        ] {
            assert!(!texte.trim().is_empty(), "{}", description.cle);
            assert!(!texte.contains("[texte manquant"), "{} : {texte}", description.cle);
        }
    }
    for redemarrage in [Redemarrage::Aucun, Redemarrage::Partie, Redemarrage::Lanceur] {
        assert!(!redemarrage.texte().contains("[texte manquant"));
    }
    // Les clés de description des variables n'ont pas de variable en trop dans fr.json.
    let source = include_str!("../../textes/fr.json");
    for ligne in source.lines() {
        if let Some(reste) = ligne.trim_start().strip_prefix("\"parametres.variable.") {
            let nom = reste.split('"').next().unwrap().to_ascii_uppercase();
            assert!(
                variable_connue(&nom).is_some(),
                "description d'une variable hors du schéma : {nom}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Le schéma correspond aux vraies structures
// ---------------------------------------------------------------------------------------------------------------

fn cles(champs: &[Champ]) -> Vec<&'static str> {
    champs.iter().map(|c| c.cle).collect()
}

/// Clés d'un objet JSON lu dans l'ordre, l'objet `paquet` aplati en `paquet.<champ>`.
fn cles_json(texte: &str) -> Vec<String> {
    let json = config::analyser_json(texte, Path::new("essai.json")).unwrap();
    let Json::Objet(champs) = json else {
        panic!("objet attendu")
    };
    let mut cles = Vec::new();
    for (cle, valeur) in champs {
        match (cle.as_str(), valeur) {
            ("paquet", Json::Objet(sous)) => cles.extend(sous.into_iter().map(|(s, _)| format!("paquet.{s}"))),
            _ => cles.push(cle),
        }
    }
    cles
}

/// Première colonne des lignes de tableau « | `champ` |… », dans l'ordre.
fn colonne_des_tableaux<'a>(lignes: impl Iterator<Item = &'a str>) -> Vec<String> {
    lignes
        .filter_map(|ligne| ligne.strip_prefix("| `"))
        .filter_map(|reste| reste.split_once('`').map(|(champ, _)| champ.to_owned()))
        .collect()
}

#[test]
fn le_schema_de_jlvi_json_suit_config_rs() {
    // Déstructuration complète : un champ ajouté à Config ou retiré casse la compilation de ce test.
    let Config {
        racine: _,
        profil_par_defaut: _,
        dossiers_proteges: _,
        drapeau_banc: _,
        place_libre_minimum_go: _,
        langue: _,
        dossier_du_jeu: _,
        prereglage: _,
        reglages: _,
        mode_diagnostic: _,
    } = Config::nouvelle(r"X:\JLVI");
    let attendus = [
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
    assert_eq!(cles(CHAMPS_REGLAGES), attendus);

    // Tous les champs posés : jlvi.json écrit exactement les champs du schéma, dans son ordre.
    let mut config = Config::nouvelle(r"X:\JLVI");
    config.profil_par_defaut = Some("G7".to_owned());
    config.dossiers_proteges = vec![PathBuf::from(r"X:\sauvegardes")];
    config.drapeau_banc = Some(PathBuf::from(r"X:\banc\series-running.flag"));
    // `en`, la valeur par défaut, n'est pas écrite : le français l'est.
    config.langue = crate::textes::ChoixLangue::Fixe(crate::textes::Langue::Francais);
    config.dossier_du_jeu = Some(PathBuf::from(r"X:\Jeux\GTA6"));
    config.prereglage = Some(crate::reglages::Prereglage::Net);
    config.reglages = vec![("LARP_FRAME_RATE".to_owned(), "40".to_owned())];
    config.mode_diagnostic = true;
    config.valider(Path::new(r"X:\JLVI\jlvi.json")).unwrap();
    assert_eq!(cles_json(&config.vers_json().unwrap()), attendus);

    // Le tableau du format, dans la documentation de config.rs.
    let documentation = include_str!("../config.rs")
        .lines()
        .filter_map(|ligne| ligne.strip_prefix("//! "));
    assert_eq!(colonne_des_tableaux(documentation), attendus);

    // Chaque champ se lit et se repose à l'identique par son entrée du schéma.
    for champ in CHAMPS_REGLAGES {
        let valeur = valeur_reglage(&config, champ.cle);
        assert_ne!(valeur, Valeur::Absente, "{}", champ.cle);
        if champ.modifiable {
            let mut copie = config.clone();
            poser_reglage(&mut copie, champ.cle, valeur).unwrap();
            assert_eq!(copie, config, "{}", champ.cle);
        }
    }
}

/// Jalon 213 : la langue se choisit dans la page Paramètres parmi `en`, `fr` et `auto`, `en` par défaut, sans mode
/// avancé, et le changement vaut tout de suite.
#[test]
fn choix_de_langue_du_schema() {
    use crate::textes::ChoixLangue;
    let champ = CHAMPS_REGLAGES
        .iter()
        .find(|champ| champ.cle == "langue")
        .expect("champ langue");
    assert_eq!(champ.genre, Genre::Choix { valeurs: CHOIX_LANGUE });
    assert_eq!(
        CHOIX_LANGUE.to_vec(),
        ChoixLangue::TOUS.map(ChoixLangue::code).to_vec(),
        "ordre des valeurs"
    );
    assert_eq!(champ.defaut, Defaut::Texte(ChoixLangue::PAR_DEFAUT.code()));
    assert!(!champ.avance && champ.modifiable && !champ.obligatoire);
    assert_eq!(champ.redemarrage, Redemarrage::Aucun);
    for code in CHOIX_LANGUE {
        let mut config = Config::nouvelle(r"X:\JLVI");
        poser_reglage(&mut config, "langue", Valeur::Texte((*code).to_owned())).unwrap();
        assert_eq!(config.langue.code(), *code);
        assert_eq!(valeur_reglage(&config, "langue"), Valeur::Texte((*code).to_owned()));
        poser_reglage(&mut config, "langue", Valeur::Absente).unwrap();
        assert_eq!(config.langue, ChoixLangue::PAR_DEFAUT);
    }
    assert!(poser_reglage(&mut Config::nouvelle(r"X:\JLVI"), "langue", Valeur::Texte("de".into())).is_err());
}

/// Profil où chaque champ facultatif est posé. Le littéral est complet : un champ ajouté à `Profil` ou à `Paquet`
/// casse la compilation de ce test.
fn profil_complet() -> Profil {
    Profil {
        nom: "G7".to_owned(),
        libelle: "G7 keep".to_owned(),
        origine: Some("essai".to_owned()),
        paquet: Paquet {
            dossier: r"X:\paquets\g7\Larp".to_owned(),
            exe: EXE_PAR_DEFAUT.to_owned(),
            famille: Famille::Larp,
            sha256_debut: "9914372c572606bd".to_owned(),
            sha256: Some("9914372c572606bd1797cd53f616930229df0caab53c5009e12e48408c683900".to_owned()),
            options_connues: Some(vec!["LARP_PRIORITY_BOOST".to_owned()]),
            dll_attendues: Some(vec!["msvcp140.dll".to_owned()]),
        },
        jeu: Some(r"X:\Jeux\GTA6".to_owned()),
        donnees: DONNEES_PAR_DEFAUT.to_owned(),
        source_des_sauvegardes: r"X:\vraies-sauvegardes".to_owned(),
        dossiers_proteges: Some(vec![r"X:\autres-sauvegardes".to_owned()]),
        cache: r"{racine}\cache\{nom}".to_owned(),
        dossier_de_travail: Some(profils::TRAVAIL_PAR_DEFAUT.to_owned()),
        prereglage: Some(Prereglage::Leger),
        pipelines_minimum: Some(50_000),
        prefixe_journal: Some("jouer-g7-keep".to_owned()),
        variables: VARIABLES_OBLIGATOIRES
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect(),
        arguments: ARGUMENTS_PAR_DEFAUT.iter().map(|a| (*a).to_owned()).collect(),
        code_tiers: Some(false),
        notes: Some(vec!["note".to_owned()]),
    }
}

#[test]
fn le_schema_des_profils_suit_profils_rs_et_format_md() {
    let profil = profil_complet();
    profil.valider().expect("le profil complet est valide");
    let schema: Vec<String> = cles(CHAMPS_PROFIL).into_iter().map(str::to_owned).collect();

    // Le fichier écrit a exactement les champs du schéma, dans son ordre.
    assert_eq!(cles_json(&profil.vers_json().unwrap()), schema);

    // Les deux tableaux de FORMAT.md (anglais, la référence) et de sa traduction FORMAT.fr.md : champs du profil,
    // puis champs de paquet, rangés à la place de `paquet`.
    for (fichier, texte, titre_profil, titre_paquet) in [
        ("FORMAT.md", FORMAT_MD, "## Profile fields", "### Fields of `paquet`"),
        (
            "FORMAT.fr.md",
            FORMAT_FR_MD,
            "## Champs du profil",
            "### Champs de `paquet`",
        ),
    ] {
        let mut section = "";
        let mut documentes = Vec::new();
        for ligne in texte.lines() {
            if ligne.starts_with('#') {
                section = ligne;
                continue;
            }
            let Some(champ) = colonne_des_tableaux(std::iter::once(ligne)).pop() else {
                continue;
            };
            if section.starts_with(titre_profil) {
                documentes.push(champ);
            } else if section.starts_with(titre_paquet) {
                let place = documentes.iter().position(|c| c == "paquet").unwrap() + 1;
                let deja = documentes.iter().filter(|c| c.starts_with("paquet.")).count();
                documentes.insert(place + deja, format!("paquet.{champ}"));
            }
        }
        documentes.retain(|c| c != "paquet");
        assert_eq!(documentes, schema, "{fichier}");
    }

    // Chaque champ se lit et se repose à l'identique par son entrée du schéma.
    for champ in CHAMPS_PROFIL {
        let valeur = valeur_profil(&profil, champ.cle);
        assert_ne!(valeur, Valeur::Absente, "{}", champ.cle);
        if champ.modifiable {
            let mut copie = profil.clone();
            poser_profil(&mut copie, champ.cle, valeur).unwrap();
            assert_eq!(copie, profil, "{}", champ.cle);
        }
    }

    // Les valeurs permises suivent les énumérations et les jetons de profils.rs.
    let familles: Vec<&str> = Famille::TOUTES.iter().map(|f| f.nom()).collect();
    assert_eq!(CHOIX_FAMILLE, familles.as_slice());
    let prereglages: Vec<&str> = Prereglage::TOUS.iter().map(|p| p.nom()).collect();
    assert_eq!(CHOIX_PREREGLAGE, prereglages.as_slice());
    for debut in DEBUTS_DONNEES
        .iter()
        .chain(DEBUTS_CACHE)
        .chain(DEBUTS_TRAVAIL)
        .chain(DEBUTS_VARIABLE)
    {
        assert!(profils::JETONS.contains(debut), "{debut}");
    }
}

#[test]
fn les_variables_connues_couvrent_les_exemples_et_le_code_tiers() {
    let mut noms: Vec<&str> = VARIABLES.iter().map(|v| v.nom).collect();
    for nom in &noms {
        assert!(est_nom_de_variable(nom), "{nom}");
    }
    noms.sort_unstable();
    let avant = noms.len();
    noms.dedup();
    assert_eq!(noms.len(), avant, "variable en double dans VARIABLES");

    for nom in profils::VARIABLES_CODE_TIERS
        .iter()
        .chain(&crate::environnement::VARIABLES_CODE_TIERS)
    {
        let variable = variable_connue(nom).unwrap_or_else(|| panic!("{nom} inconnue"));
        assert!(variable.code_tiers && variable.avance, "{nom}");
    }
    for variable in VARIABLES.iter().filter(|v| v.code_tiers) {
        assert!(
            profils::VARIABLES_CODE_TIERS.contains(&variable.nom),
            "{}",
            variable.nom
        );
    }
    for nom in ["LARP_DATA_DIR", "LARP_CACHE_DIR", "LARP_NO_MODS"] {
        assert!(variable_connue(nom).is_some_and(|v| v.tenue), "{nom}");
    }
    // Chaque valeur par défaut d'une variable convient à son type.
    for variable in VARIABLES {
        if let Some(defaut) = variable.defaut {
            assert!(conforme(&variable.genre, defaut), "{} : {defaut}", variable.nom);
        }
    }

    // Chaque variable des profils d'exemple est connue et sa valeur convient à son type ; chaque option connue d'un
    // paquet qui est une variable est connue aussi.
    for (fichier, texte) in EXEMPLES {
        let profil = profils::lire_texte(texte, Path::new(fichier)).expect(fichier);
        for (nom, valeur) in &profil.variables {
            assert!(variable_connue(nom).is_some(), "{fichier} : {nom} inconnue");
            valider_variable(nom, valeur, true).unwrap_or_else(|e| panic!("{fichier} : {}", e.message));
        }
        for option in profil.paquet.options_connues.iter().flatten() {
            if option.starts_with("LARP_") {
                assert!(variable_connue(option).is_some(), "{fichier} : {option}");
            }
        }
    }
}

/// Réglages que la couche JLVI lit dans l'environnement et que les autres lanceurs exposent (lanceur de vodka,
/// MiniXS-Launcher) : chacun est au catalogue, avec les valeurs que la couche accepte (relevées dans son code :
/// `larp-game\src\settings.rs` et `larp-hle\src\settings.rs` pour les réglages du menu F10, `mouselook.rs`,
/// `placement.rs`, `pipeline\make.rs`, `pacing.rs`, `gameinput\*.rs` et `kernel.rs` pour les autres). Les réglages
/// qui décident où et comment le jeu tourne sont en mode avancé.
#[test]
fn les_reglages_de_la_couche_jlvi_sont_au_catalogue() {
    // (nom, avancé, valeurs acceptées, valeurs refusées)
    let attendus: &[(&str, bool, &[&str], &[&str])] = &[
        ("LARP_UPSCALER", false, &["xess", "dlss", "off"], &["XESS", "xess2"]),
        ("LARP_FRAME_GENERATOR", false, &["xess", "dlss", "fsr"], &["intel"]),
        ("LARP_SHARPENER", false, &["rcas", "cas"], &["on", "RCAS"]),
        ("LARP_RR", false, &["on", "off", "1", "0"], &["yes"]),
        ("LARP_DEPTH_OF_FIELD", false, &["on", "off"], &["maybe"]),
        ("LARP_VIGNETTE", false, &["on", "off"], &["2"]),
        ("LARP_AIM_VIGNETTE", false, &["off", "1"], &["no"]),
        ("LARP_DARK_EDGES", false, &["off", "on"], &["half"]),
        ("LARP_HEAT_HAZE", false, &["off", "0"], &["low"]),
        (
            "LARP_DRAW_SCALE",
            false,
            &["60%", "100%", "0.75", "1.5"],
            &["10%", "0.1", "2", "180%"],
        ),
        (
            "LARP_CROWD_DENSITY",
            false,
            &["0%", "50%", "150%", "0.85"],
            &["200%", "1.6", "-1"],
        ),
        ("LARP_TRAFFIC_DENSITY", false, &["25%", "100%", "0"], &["beaucoup"]),
        ("LARP_MOUSE_RAW_THREAD", false, &["1", "0", "on", "off"], &["auto"]),
        (
            "LARP_GAME_LANGUAGE",
            false,
            &["auto", "fr-FR", "en-US", "pt_BR"],
            &["fr FR", "fr/FR"],
        ),
        ("LARP_DUALSENSE", false, &["auto", "native", "1", "0"], &["2", "sdl"]),
        // Réglages du lanceur vodka 0.7.0 (parité, 13/12).
        ("LARP_VSYNC", false, &["0", "1", "on", "off"], &["2", "true2"]),
        ("LARP_PANEL_SCALE", false, &["75%", "100%", "200%"], &["50%", "1.0"]),
        ("LARP_XESS_FG", false, &["2", "3", "4"], &["1", "5", "2x"]),
        ("LARP_ASYNC_COMPUTE", true, &["0", "1", "on", "off"], &["auto"]),
        ("LARP_SUBRENDER_WORKERS", true, &["5", "6", "8"], &["4", "9"]),
        ("LARP_MIP_BIAS", true, &["auto", "-0.5", "0", "1.25"], &["-17", "16", "sharp"]),
        ("LARP_DSTORAGE_CACHE_GB", true, &["0", "4", "256"], &["-1", "4097"]),
        ("LARP_D3D12_DRED", true, &["0", "1"], &["on2"]),
        ("LARP_DS_HAPTICS", false, &["auto", "on", "off"], &["fort"]),
        ("LARP_DS_TOUCHPAD", false, &["full", "map", "split", "off"], &["half"]),
        (
            "LARP_DS_TRIGGER_STRENGTH",
            false,
            &["strong", "medium", "weak", "off"],
            &["max"],
        ),
        (
            "LARP_DS_LIGHTBAR",
            false,
            &["blue", "red", "amber", "magenta", "white", "off"],
            &["vert", "#12345"],
        ),
        ("LARP_HAPTICS_GAIN_DB", true, &["0", "-6.5", "24"], &["30", "-25"]),
        ("LARP_DS_SDL", true, &["0", "1"], &["on"]),
        ("LARP_CORES", true, &["fast", "title", "free"], &["all", "ccd0"]),
        ("LARP_CORES_BG", true, &["1", "0", "on", "off"], &["e"]),
        ("LARP_LAZY_PIPELINES", true, &["0", "1"], &["true2"]),
        ("LARP_IN_WORLD_PIPELINE_WORKERS", true, &["1", "3", "64"], &["0", "65"]),
        ("LARP_HIDE_PIPELINE_BANNER", true, &["0", "1", "on", "off"], &["hide"]),
        ("LARP_PACER_HIRES", true, &["0", "1"], &["max"]),
        ("LARP_PACER_SMOOTH", true, &["0", "1"], &["7/8"]),
        ("LARP_PACER_PRIORITY", true, &["0", "1"], &["high"]),
        ("LARP_TINT_EXIT", true, &["1", "0"], &["auto"]),
    ];
    for (nom, avance, bonnes, mauvaises) in attendus {
        let variable = variable_connue(nom).unwrap_or_else(|| panic!("{nom} absente du catalogue"));
        assert_eq!(variable.avance, *avance, "{nom} : mode avancé");
        assert!(!variable.code_tiers && !variable.tenue, "{nom}");
        for valeur in *bonnes {
            assert!(conforme(&variable.genre, valeur), "{nom} : {valeur} devrait convenir");
            valider_variable(nom, valeur, true).unwrap_or_else(|e| panic!("{nom}={valeur} : {}", e.message));
        }
        for valeur in *mauvaises {
            assert!(
                !conforme(&variable.genre, valeur),
                "{nom} : {valeur} ne devrait pas convenir"
            );
        }
        // Chaque réglage a sa description en français.
        let cle = cle_description_variable(nom);
        assert!(textes::existe(&cle), "{cle} absente de fr.json");
        if *avance {
            assert!(
                valider_variable(nom, bonnes[0], false).is_err(),
                "{nom} demande le mode avancé"
            );
        }
    }
    // Les réglages qui refont la préparation des shaders au démarrage suivant le disent dans leur description.
    for nom in [
        "LARP_DEPTH_OF_FIELD",
        "LARP_VIGNETTE",
        "LARP_DARK_EDGES",
        "LARP_HEAT_HAZE",
    ] {
        let description = textes::texte(&cle_description_variable(nom));
        assert!(description.contains("démarrage suivant"), "{nom} : {description}");
    }
}

/// Fonctions de la couche JLVI ajoutées le 12/12 : jeu repris de MiniXS v2.1.2 (champ de vision, disposition du
/// clavier, zoom de lunette, sommeil de Reflex, curseur caché à la manette, captures F12, synchro F10), interrupteurs
/// de vodka 0.6.1 à 0.6.3, réglages larpcity des gardes et des soumissions, journal sur un fil à part. Chacun est au
/// catalogue avec les valeurs que la couche lit (relevées dans son code), et ceux qui décident comment la couche tourne
/// sont en mode avancé.
#[test]
fn les_fonctions_de_la_couche_sont_au_catalogue() {
    // (nom, avancé, valeurs acceptées, valeurs refusées)
    let attendus: &[(&str, bool, &[&str], &[&str])] = &[
        (
            "LARP_FOV_THIRD_ON_FOOT",
            false,
            &["80", "95", "120"],
            &["79", "101", "125", "default", "90.0"],
        ),
        ("LARP_FOV_THIRD_VEHICLE", false, &["85", "110"], &["130", "0"]),
        ("LARP_FOV_FIRST_ON_FOOT", false, &["100", "105"], &["102"]),
        ("LARP_FOV_FIRST_VEHICLE", false, &["90", "115"], &["75"]),
        ("LARP_FOV", true, &["0", "1", "off", "on"], &["auto", "2"]),
        (
            "LARP_KEYBOARD_LAYOUT",
            false,
            &["auto", "physical", "azerty", "qwertz"],
            &["AZERTY", "fr", "dvorak"],
        ),
        ("LARP_SCROLL_SCOPE_ZOOM", false, &["0", "1", "on", "off"], &["yes", "2"]),
        ("LARP_HIDE_PAD_CURSOR", false, &["0", "1", "on", "off"], &["auto"]),
        ("LARP_GAMEPAD_HIDE_CURSOR", true, &["0", "1"], &["auto"]),
        ("LARP_REFLEX_SLEEP", true, &["0", "1", "off", "on"], &["boost"]),
        ("LARP_LAUNCHER_SYNC", true, &["0", "1"], &["sync"]),
        ("LARP_UPLOAD_ARENA_SHARED", true, &["0", "1", "off", "on"], &["2"]),
        ("LARP_UPLOAD_ARENA_AHEAD", true, &["0", "off"], &["no"]),
        ("LARP_HEAP_GROW_ONE", true, &["1", "0"], &["one"]),
        ("LARP_UPLOAD_HEAP_RETAIN", true, &["1", "off"], &["8"]),
        ("LARP_ASYNC_RESIDENT", true, &["0", "on"], &["async"]),
        ("LARP_MIPS_READ_POOL", true, &["0", "1"], &["pool"]),
        ("LARP_TEXTURE_ALLOC_INFO_CACHE", true, &["0", "1"], &["cache"]),
        ("LARP_TEXHEAP_FAST_SEARCH", true, &["0", "1"], &["fast"]),
        ("LARP_SHADOW_SLABS", true, &["0", "1"], &["slabs"]),
        (
            "LARP_INFLATE_CACHE_MB",
            true,
            &["0", "192", "2048"],
            &["2049", "-1", "auto"],
        ),
        (
            "LARP_SEND_AS_PREPARED",
            true,
            &["0", "off", "1", "on", "report"],
            &["live", "2"],
        ),
        ("LARP_SEND_AS_PREPARED_PARTS", true, &["2", "3"], &["1", "4"]),
        (
            "LARP_SEND_AS_PREPARED_MIN_WEIGHT",
            true,
            &["96", "512"],
            &["0", "-5", "lourd"],
        ),
        (
            "LARP_GUARD_HOT",
            true,
            &["0", "20", "adaptive"],
            &["-1", "10001", "auto"],
        ),
        ("LARP_SENDPREP_STRICT", true, &["0", "1", "off", "on"], &["vodka"]),
        ("LARP_RESIDENT_QUERY", true, &["0", "1"], &["query"]),
        ("LARP_TABLE_SIZE_CHECK", true, &["0", "1"], &["check"]),
        ("LARP_LOG_ASYNC", true, &["0", "1", "off", "on"], &["fil"]),
    ];
    for (nom, avance, bonnes, mauvaises) in attendus {
        let variable = variable_connue(nom).unwrap_or_else(|| panic!("{nom} absente du catalogue"));
        assert_eq!(variable.avance, *avance, "{nom} : mode avancé");
        assert!(!variable.code_tiers && !variable.tenue, "{nom}");
        for valeur in *bonnes {
            assert!(conforme(&variable.genre, valeur), "{nom} : {valeur} devrait convenir");
            valider_variable(nom, valeur, true).unwrap_or_else(|e| panic!("{nom}={valeur} : {}", e.message));
        }
        for valeur in *mauvaises {
            assert!(
                !conforme(&variable.genre, valeur),
                "{nom} : {valeur} ne devrait pas convenir"
            );
        }
        let cle = cle_description_variable(nom);
        assert!(textes::existe(&cle), "{cle} absente de fr.json");
        if *avance {
            assert!(
                valider_variable(nom, bonnes[0], false).is_err(),
                "{nom} demande le mode avancé"
            );
        }
    }
    // Les interrupteurs de vodka et le journal sur un fil à part sont actifs sans la variable.
    for nom in [
        "LARP_UPLOAD_ARENA_SHARED",
        "LARP_UPLOAD_ARENA_AHEAD",
        "LARP_HEAP_GROW_ONE",
        "LARP_UPLOAD_HEAP_RETAIN",
        "LARP_ASYNC_RESIDENT",
        "LARP_MIPS_READ_POOL",
        "LARP_TEXTURE_ALLOC_INFO_CACHE",
        "LARP_TEXHEAP_FAST_SEARCH",
        "LARP_SHADOW_SLABS",
        "LARP_SEND_AS_PREPARED",
        "LARP_SENDPREP_STRICT",
        "LARP_RESIDENT_QUERY",
        "LARP_TABLE_SIZE_CHECK",
        "LARP_LOG_ASYNC",
        "LARP_REFLEX_SLEEP",
    ] {
        assert_eq!(variable_connue(nom).and_then(|v| v.defaut), Some("1"), "{nom}");
    }
    // Le chemin de la synchro F10 est tenu par JLVI : jamais proposé à l'ajout, jamais dans le dossier du jeu.
    let synchro = variable_connue("LARP_F10_SYNC_PATH").expect("LARP_F10_SYNC_PATH absente du catalogue");
    assert!(synchro.tenue && synchro.ecrit(), "{synchro:?}");
    assert!(textes::existe(&cle_description_variable("LARP_F10_SYNC_PATH")));
}

/// La couche JLVI démarre sans bordure (`startup_borderless` de `host.rs`, `display_mode` de `larp-game`) : la page
/// Paramètres le dit, au lieu de « windowed ».
#[test]
fn le_mode_d_affichage_de_la_couche_est_sans_bordure() {
    let variable = variable_connue("LARP_DISPLAY_MODE").unwrap();
    assert_eq!(variable.defaut, Some("borderless"));
    let description = schema()
        .variables
        .into_iter()
        .find(|d| d.cle == "variables.LARP_DISPLAY_MODE")
        .unwrap();
    assert!(
        description.texte_defaut.contains("borderless"),
        "{}",
        description.texte_defaut
    );
}

/// `LARP_PIPELINE_CACHE_DIR` n'est lue par aucune couche de la famille vodka ni par JLVI (larpcity #512/#1023 jamais
/// repris) : le catalogue ne la propose plus. Un profil qui la pose garde sa valeur, en mode avancé seulement.
#[test]
fn le_dossier_des_pipelines_que_la_couche_ne_lit_pas_est_retire() {
    assert!(variable_connue("LARP_PIPELINE_CACHE_DIR").is_none());
    assert!(valider_variable("LARP_PIPELINE_CACHE_DIR", r"D:\pipelines", false).is_err());
    assert!(valider_variable("LARP_PIPELINE_CACHE_DIR", r"D:\pipelines", true).is_ok());
}

/// Captures F12 (`LARP_SCREENSHOT_DIR`) : la page propose un dossier sous la racine de JLVI, propre au profil ; un
/// dossier dans le jeu, dans un paquet ou dans de vraies sauvegardes est refusé, sans rien écrire.
#[test]
fn dossier_des_captures_sous_la_racine_jamais_dans_le_jeu_ni_un_paquet() {
    let installation = Installation::nouvelle("captures");
    let mut edition = installation.edition();
    let variable = variable_connue("LARP_SCREENSHOT_DIR").expect("LARP_SCREENSHOT_DIR absente du catalogue");
    assert!(!variable.avance && variable.ecrit(), "{variable:?}");
    let suggestion = variable.suggestion.expect("une suggestion sous la racine");
    assert!(suggestion.starts_with("{racine}"), "{suggestion}");
    let description = schema()
        .variables
        .into_iter()
        .find(|d| d.cle == "variables.LARP_SCREENSHOT_DIR")
        .unwrap();
    assert_eq!(description.suggestion, Some(suggestion));

    let jeu = chemin_texte(&installation.jeu);
    let paquet = chemin_texte(&installation.paquet);
    let sauvegardes = chemin_texte(&installation.sauvegardes);
    let avant = arbre(&installation.base);
    for saisie in [
        format!(r"{jeu}\captures"),
        r"{jeu}\captures".to_owned(),
        format!(r"{paquet}\captures"),
        r"{paquet}\captures".to_owned(),
        format!(r"{sauvegardes}\captures"),
    ] {
        let echec = refus(edition.modifier_profil("TEST", "variables.LARP_SCREENSHOT_DIR", &saisie, false));
        assert_eq!(echec.genre, GenreEchec::Refus, "{saisie} : {echec:?}");
    }
    assert_eq!(arbre(&installation.base), avant);
    edition
        .modifier_profil("TEST", "variables.LARP_SCREENSHOT_DIR", suggestion, false)
        .unwrap_or_else(|e| panic!("{suggestion} : {}", e.message));
}

/// La couche JLVI, comme vodka, ne lit qu'un nombre dans `LARP_UPSCALER_SCALE` : une échelle nommée saisie dans un
/// profil ou dans les réglages de `jlvi.json` (recommandation de la machine) est écrite en nombre.
#[test]
fn echelle_de_rendu_nommee_ecrite_en_nombre() {
    let installation = Installation::nouvelle("echelle");
    let mut edition = installation.edition();
    let valeur = |edition: &Edition| {
        edition
            .lire_profil("TEST")
            .unwrap()
            .variable("LARP_UPSCALER_SCALE")
            .map(str::to_owned)
    };
    for (saisie, attendu) in [
        ("quality", "0.667"),
        ("balanced", "0.58"),
        ("performance", "0.5"),
        ("ultra performance", "0.33"),
        ("dlaa", "1.0"),
        ("native", "1.0"),
        ("0.75", "0.75"),
    ] {
        edition
            .modifier_profil("TEST", "variables.LARP_UPSCALER_SCALE", saisie, false)
            .unwrap_or_else(|e| panic!("{saisie} : {}", e.message));
        assert_eq!(valeur(&edition).as_deref(), Some(attendu), "{saisie}");
        // Chaque nombre écrit est lu par la couche (0.33 à 1).
        assert!(
            conforme(
                &Genre::Decimal {
                    minimum: 0.33,
                    maximum: 1.0
                },
                attendu
            ),
            "{attendu}"
        );
    }
    for (_, nombre) in ECHELLES_NOMMEES {
        assert!(
            conforme(
                &Genre::Decimal {
                    minimum: 0.33,
                    maximum: 1.0
                },
                nombre
            ),
            "{nombre}"
        );
    }
    edition
        .modifier_reglage(
            "reglages",
            r#"{"LARP_UPSCALER_SCALE": "balanced", "LARP_UPSCALER": "dlss"}"#,
            true,
        )
        .unwrap();
    assert_eq!(
        edition.config().reglages,
        [
            ("LARP_UPSCALER_SCALE".to_owned(), "0.58".to_owned()),
            ("LARP_UPSCALER".to_owned(), "dlss".to_owned())
        ]
    );
    assert_eq!(valeur_pour_la_couche("LARP_UPSCALER_SCALE", " Quality "), "0.667");
    assert_eq!(valeur_pour_la_couche("LARP_UPSCALER", "quality"), "quality");
}

#[test]
fn schema_complet_et_en_json() {
    let schema = schema();
    assert_eq!(schema.reglages.len(), CHAMPS_REGLAGES.len());
    assert_eq!(schema.profil.len(), CHAMPS_PROFIL.len());
    assert_eq!(schema.variables.len(), VARIABLES.len());
    let json = serde_json::to_value(&schema).unwrap();
    let racine = &json["reglages"][1];
    assert_eq!(racine["cle"], "racine");
    assert_eq!(racine["genre"]["genre"], "chemin");
    assert_eq!(racine["redemarrage"], "lanceur");
    assert_eq!(racine["libelle"], "Racine des données de JLVI");
    assert_eq!(racine["defaut_possible"], true);
    let nom = json["profil"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["cle"] == "nom")
        .unwrap();
    assert_eq!(nom["defaut_possible"], false, "le nom n'a pas de valeur par défaut");
    let seuil = json["profil"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["cle"] == "pipelines_minimum")
        .unwrap();
    assert_eq!(seuil["genre"]["genre"], "entier");
    assert_eq!(seuil["genre"]["maximum"], 10_000_000);
    assert_eq!(seuil["defaut"], 50_000);
    let echelle = json["variables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["cle"] == "variables.LARP_UPSCALER_SCALE")
        .unwrap();
    assert_eq!(echelle["genre"]["genre"], "choix_ou_decimal");
    assert_eq!(echelle["genre"]["minimum"], 0.33);
    // Ce que la page envoie se lit en JSON.
    let lot: Vec<Changement> =
        serde_json::from_str(r#"[{"cle": "pipelines_minimum", "saisie": "0"}, {"cle": "libelle", "saisie": null}]"#)
            .unwrap();
    assert_eq!(
        lot,
        [
            Changement::valeur("pipelines_minimum", "0"),
            Changement::defaut("libelle")
        ]
    );
    let nouveau: NouveauProfil =
        serde_json::from_str(r#"{"nom": "NEUF", "paquet": "X:\\paquet", "source_des_sauvegardes": "X:\\s"}"#).unwrap();
    assert_eq!(nouveau.paquet, r"X:\paquet");
    assert_eq!(nouveau.exe, None);
    // L'objet des variables garde son ordre en JSON.
    let variables = Valeur::Variables(vec![("LARP_Z".into(), "1".into()), ("LARP_A".into(), "2".into())]);
    assert_eq!(variables.texte(), r#"{"LARP_Z":"1","LARP_A":"2"}"#);
}

// ---------------------------------------------------------------------------------------------------------------
// Lecture
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn lecture_des_reglages_et_d_un_profil() {
    let installation = Installation::nouvelle("lecture");
    let edition = installation.edition();
    let reglages = edition.lire_reglages();
    assert_eq!(reglages.len(), CHAMPS_REGLAGES.len());
    let place = edition.lire_reglage("place_libre_minimum_go").unwrap();
    assert_eq!(place.valeur, Valeur::Entier(5));
    assert!(place.est_defaut);
    assert_eq!(
        edition.lire_reglage("racine").unwrap().valeur,
        Valeur::Texte(chemin_texte(&installation.racine))
    );
    let inconnu = edition.lire_reglage("racin").unwrap_err();
    assert_eq!(
        (inconnu.genre, inconnu.cle),
        (GenreEchec::Inconnu, "refus.reglage_inconnu")
    );

    let fiche = edition.fiche_profil("test").unwrap();
    assert_eq!(fiche.nom, "TEST");
    assert_eq!(fiche.champs.len(), CHAMPS_PROFIL.len());
    let variables: Vec<&str> = fiche.variables.iter().map(|l| l.description.cle.as_str()).collect();
    assert_eq!(
        variables,
        [
            "variables.LARP_CACHE_DIR",
            "variables.LARP_DATA_DIR",
            "variables.LARP_FRAME_RATE"
        ]
    );
    let cadence = edition.lire_champ_profil("TEST", "variables.LARP_FRAME_RATE").unwrap();
    assert_eq!(cadence.valeur, Valeur::Texte("30".into()));
    let reflex = edition.lire_champ_profil("TEST", "variables.LARP_REFLEX").unwrap();
    assert_eq!(reflex.valeur, Valeur::Absente);
    assert!(reflex.est_defaut);
    let inconnue = edition.lire_champ_profil("TEST", "variables.LARP_TRUC").unwrap_err();
    assert_eq!(inconnue.genre, GenreEchec::Inconnu);
    let absent = edition.fiche_profil("G9").unwrap_err();
    assert_eq!(
        (absent.genre, absent.cle),
        (GenreEchec::Inconnu, "refus.profil_inconnu")
    );
    assert!(absent.message.contains("TEST"), "{}", absent.message);
    // La lecture n'écrit rien.
    assert!(installation.instantanes().is_empty());
}

// ---------------------------------------------------------------------------------------------------------------
// Modification, refus et instantanés
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn instantane_de_l_ancienne_version_avant_chaque_ecriture() {
    let installation = Installation::nouvelle("instantane");
    let mut edition = installation.edition();
    let avant_config = fs::read(&installation.config).unwrap();
    let compte = edition.modifier_reglage("place_libre_minimum_go", "12", false).unwrap();
    assert_eq!(compte.ecrits, std::slice::from_ref(&installation.config));
    assert_eq!(compte.instantanes.len(), 1);
    assert_eq!(fs::read(&compte.instantanes[0]).unwrap(), avant_config);
    assert!(compte.instantanes[0].starts_with(installation.racine.join(DOSSIER_INSTANTANES)));
    assert_eq!(Config::lire(&installation.config).unwrap().place_libre_minimum_go, 12);

    let fichier = installation.fichier_profil("TEST");
    let avant_profil = fs::read(&fichier).unwrap();
    let compte = edition
        .modifier_profil("TEST", "variables.LARP_FRAME_RATE", "40", false)
        .unwrap();
    assert_eq!(compte.redemarrage, Redemarrage::Partie);
    assert_eq!(compte.instantanes.len(), 1);
    assert_eq!(fs::read(&compte.instantanes[0]).unwrap(), avant_profil);
    let relu = profils::lire_profil(&fichier).unwrap();
    assert_eq!(relu.variable("LARP_FRAME_RATE"), Some("40"));
    // Deux instantanés de suite ne s'écrasent pas.
    assert_eq!(installation.instantanes().len(), 2);

    // Rien à changer : ni écriture ni instantané.
    let compte = edition
        .modifier_profil("TEST", "variables.LARP_FRAME_RATE", "40", false)
        .unwrap();
    assert!(compte.inchange());
    assert_eq!(installation.instantanes().len(), 2);
    // Aucun fichier temporaire d'écriture atomique ne traîne.
    for dossier in [
        installation.racine.clone(),
        installation.racine.join("profils"),
        installation.racine.join(DOSSIER_INSTANTANES),
    ] {
        assert!(temporaires_restants(&dossier).is_empty(), "{}", dossier.display());
    }
}

#[test]
fn valeur_hors_bornes_ou_mal_formee_refusee_sans_rien_ecrire() {
    let installation = Installation::nouvelle("bornes");
    let mut edition = installation.edition();
    let avant = arbre(&installation.base);
    for saisie in ["2001", "-1", "abc", "1.5", "", " 5", "+5"] {
        verifier_refus(
            edition.modifier_reglage("place_libre_minimum_go", saisie, false),
            "refus.valeur_refusee",
        );
    }
    verifier_refus(
        edition.modifier_reglage("profil_par_defaut", "G7 keep", false),
        "refus.valeur_refusee",
    );
    verifier_refus(
        edition.modifier_reglage("racine", r"racine\relative", false),
        "refus.valeur_refusee",
    );
    verifier_refus(
        edition.modifier_reglage("dossiers_proteges", r"X:\pas-une-liste", false),
        "refus.valeur_refusee",
    );
    verifier_refus(
        edition.modifier_reglage("dossiers_proteges", r#"["relatif"]"#, false),
        "refus.valeur_refusee",
    );
    let trop_long = "x".repeat(201);
    for (cle, saisie) in [
        ("pipelines_minimum", "10000001"),
        ("pipelines_minimum", "beaucoup"),
        ("variables.LARP_FRAME_RATE", "0"),
        ("variables.LARP_FRAME_RATE", "1001"),
        ("variables.LARP_FRAME_RATE", "30.5"),
        ("variables.LARP_REFLEX", "max"),
        ("variables.LARP_REFLEX", "ON"),
        ("variables.LARP_UPSCALER_SCALE", "0.2"),
        ("variables.LARP_UPSCALER_SCALE", "1e3"),
        ("variables.LARP_RESOLUTION", "1920*1080"),
        ("variables.LARP_RESOLUTION", "8x8"),
        ("variables.LARP_TRAINER", "oui"),
        ("variables.LARP_DATA_DIR", r"X:\ailleurs"),
        ("prereglage", "rapide"),
        ("libelle", "  "),
        ("libelle", trop_long.as_str()),
    ] {
        let echec = verifier_refus(
            edition.modifier_profil("TEST", cle, saisie, false),
            "refus.valeur_refusee",
        );
        assert!(echec.message.contains("il faut"), "{}", echec.message);
    }
    let echec = refus(edition.modifier_profil("TEST", "variables.LARP_FRAME_RATE", "0", false));
    assert_eq!(
        echec.message,
        "Refus\u{a0}: 0 ne convient pas pour variables.LARP_FRAME_RATE (il faut l'une de ces valeurs\u{a0}: 20, 30, 40, 60). Rien \
         n'a été écrit."
    );
    // Le format ne change pas, un champ avancé demande le mode avancé, un champ obligatoire sans défaut en garde.
    verifier_refus(edition.modifier_reglage("format", "1", true), "refus.reglage_fixe");
    verifier_refus(
        edition.modifier_reglage("drapeau_banc", r"X:\banc.flag", false),
        "refus.reglage_avance",
    );
    verifier_refus(
        edition.modifier_profil("TEST", "code_tiers", "true", false),
        "refus.reglage_avance",
    );
    verifier_refus(
        edition.champ_profil_par_defaut("TEST", "source_des_sauvegardes", false),
        "refus.reglage_sans_defaut",
    );
    // Une valeur permise par son type, mais refusée par le profil entier (pas de --console).
    verifier_refus(
        edition.modifier_profil(
            "TEST",
            "arguments",
            r#"["run", "{jeu}\\game_scarlett_master.exe"]"#,
            true,
        ),
        "refus.profil_invalide",
    );
    // Une clé inconnue.
    let inconnue = refus(edition.modifier_profil("TEST", "donees", r"X:\x", false));
    assert_eq!(inconnue.genre, GenreEchec::Inconnu);
    assert_eq!(arbre(&installation.base), avant, "un refus ne doit rien écrire");

    // Les valeurs permises passent.
    for (cle, saisie) in [
        ("variables.LARP_UPSCALER_SCALE", "0.58"),
        ("variables.LARP_UPSCALER_SCALE", "quality"),
        ("variables.LARP_RESOLUTION", "2560x1440"),
        ("variables.LARP_EXPOSURE", "-1.5"),
        ("variables.LARP_TEXTURE_DETAIL", "1 level down"),
        ("pipelines_minimum", "80000"),
        ("prereglage", "sans-generation"),
    ] {
        edition
            .modifier_profil("TEST", cle, saisie, false)
            .unwrap_or_else(|e| panic!("{cle} = {saisie} : {}", e.message));
    }
}

#[test]
fn chemin_vers_le_jeu_ou_les_vraies_sauvegardes_refuse() {
    let installation = Installation::nouvelle("chemins");
    let mut edition = installation.edition();
    let jeu = chemin_texte(&installation.jeu);
    let sauvegardes = chemin_texte(&installation.sauvegardes);
    let paquet = chemin_texte(&installation.paquet);
    let avant = arbre(&installation.base);

    // Copie des sauvegardes, cache, dossier de travail, chemins d'écriture des variables : jamais dans le jeu ni dans
    // de vraies sauvegardes.
    for (cle, saisie) in [
        ("donnees", format!(r"{jeu}\copie")),
        ("donnees", sauvegardes.clone()),
        ("donnees", format!(r"{sauvegardes}\7952987A")),
        ("donnees", chemin_texte(&installation.base)),
        ("donnees", format!(r"{paquet}\copie")),
        ("cache", format!(r"{jeu}\cache")),
        ("cache", jeu.clone()),
        ("cache", format!(r"{sauvegardes}\cache")),
        ("dossier_de_travail", jeu.clone()),
        ("variables.LARP_SCREENSHOT_DIR", format!(r"{jeu}\captures")),
        ("variables.LARP_SCREENSHOT_DIR", format!(r"{sauvegardes}\captures")),
        ("variables.LARP_SCREENSHOT_DIR", r"{jeu}\captures".to_owned()),
        ("variables.LARP_STREAMLINE_LOG", format!(r"{jeu}\journaux")),
    ] {
        let echec = refus(edition.modifier_profil("TEST", cle, &saisie, true));
        assert_eq!(echec.genre, GenreEchec::Refus, "{cle} = {saisie} : {echec:?}");
    }
    assert_eq!(arbre(&installation.base), avant);

    // Un dossier protégé commun protège aussi.
    let autre = installation.base.join("autres-sauvegardes");
    fs::create_dir_all(&autre).unwrap();
    let liste = format!("[{}]", serde_json::to_string(&chemin_texte(&autre)).unwrap());
    edition.modifier_reglage("dossiers_proteges", &liste, false).unwrap();
    let avant_profil = fs::read(installation.fichier_profil("TEST")).unwrap();
    refus(edition.modifier_profil("TEST", "donnees", &chemin_texte(&autre.join("copie")), false));
    assert_eq!(fs::read(installation.fichier_profil("TEST")).unwrap(), avant_profil);

    // La racine de JLVI : ni dans le jeu, ni sur les vraies sauvegardes, ni dans le paquet.
    for (racine, raison) in [
        (format!(r"{jeu}\JLVI"), "raison.dans_dossier_jeu"),
        (jeu.clone(), "raison.dans_dossier_jeu"),
        (sauvegardes.clone(), "raison.dossier_protege"),
        (format!(r"{paquet}\JLVI"), "raison.dans_dossier_paquet"),
    ] {
        let echec = verifier_refus(edition.modifier_reglage("racine", &racine, false), "refus.racine");
        let attendu = textes::texte(raison);
        assert!(echec.message.contains(&attendu), "{racine} : {}", echec.message);
    }
    // L'export non plus.
    let echec = refus(edition.exporter(&installation.jeu.join("export.json"), false));
    assert_eq!(echec.cle, "refus.dans_dossier_jeu", "{}", echec.message);
    refus(edition.exporter(&installation.sauvegardes.join("export.json"), false));

    // Rien n'a été écrit dans le jeu, le paquet, les sauvegardes ni le profil : seuls jlvi.json et ses instantanés
    // ont changé, avec le dossier ajouté par le test.
    let hors_reglages = |arbre: BTreeMap<PathBuf, Option<Vec<u8>>>| -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        arbre
            .into_iter()
            .filter(|(chemin, _)| {
                !chemin.starts_with("racine") || chemin.starts_with(Path::new("racine").join("profils"))
            })
            .collect()
    };
    let mut attendu = hors_reglages(avant);
    attendu.insert(PathBuf::from("autres-sauvegardes"), None);
    assert_eq!(hors_reglages(arbre(&installation.base)), attendu);

    // Une racine qui contient le jeu et les sauvegardes reste permise : JLVI n'écrit que dans ses propres
    // sous-dossiers.
    let compte = edition
        .modifier_reglage("racine", &chemin_texte(&installation.base), false)
        .unwrap();
    assert_eq!(compte.redemarrage, Redemarrage::Lanceur);
    assert_eq!(compte.avertissements.len(), 1, "{:?}", compte.avertissements);
}

/// `LARP_WEATHER_FIX` (perte de la carte graphique, retiré par MiniXS-Launcher v0.2.21) : gardé au catalogue, en code
/// tiers et à risque. Un profil qui autorise le code tiers peut l'allumer, et le compte rendu (ligne de commande, page
/// Paramètres) en donne l'avertissement, une seule fois ; rien quand il est éteint. Aucun profil d'exemple ne l'allume.
#[test]
fn allumer_la_meteo_donne_l_avertissement_du_risque() {
    for variable in VARIABLES.iter().filter(|v| v.risque.is_some()) {
        assert!(variable.code_tiers && variable.avance, "{}", variable.nom);
        let cle = variable.risque.unwrap();
        assert!(textes::existe(cle), "{cle}");
        assert!(
            textes::texte(&cle_description_variable(variable.nom)).contains("0x887A0006"),
            "la description de {} dit le risque",
            variable.nom
        );
    }
    assert!(a_risque("LARP_WEATHER_FIX") && a_risque("larp_weather_fix"));
    assert!(!a_risque("LARP_MFG_UNLOCKER") && !a_risque("LARP_RT"));
    for (fichier, texte) in EXEMPLES {
        let profil = profils::lire_texte(texte, Path::new(fichier)).expect(fichier);
        let paires = profil.variables.iter().map(|(n, v)| (n.as_str(), v.as_str()));
        assert!(avertissements_risque(paires).is_empty(), "{fichier}");
    }

    let installation = Installation::nouvelle("meteo");
    let mut edition = installation.edition();
    edition.modifier_profil("TEST", "code_tiers", "true", true).unwrap();
    let attendu = texte_avec("avertissement.meteo_perte_carte", &[("variable", "LARP_WEATHER_FIX")]);
    let compte = edition
        .modifier_profil("TEST", "variables.LARP_WEATHER_FIX", "1", true)
        .unwrap();
    assert_eq!(compte.avertissements, [attendu]);
    // Déjà allumée : rien n'est écrit ni redit ; un autre changement ne la redit pas non plus.
    let compte = edition
        .modifier_profil("TEST", "variables.LARP_WEATHER_FIX", "1", true)
        .unwrap();
    assert!(compte.inchange() && compte.avertissements.is_empty());
    let compte = edition
        .modifier_profil("TEST", "variables.LARP_FRAME_RATE", "60", false)
        .unwrap();
    assert!(compte.avertissements.is_empty(), "{:?}", compte.avertissements);
    // Éteinte : aucun avertissement.
    let compte = edition
        .modifier_profil("TEST", "variables.LARP_WEATHER_FIX", "0", true)
        .unwrap();
    assert!(compte.avertissements.is_empty(), "{:?}", compte.avertissements);
}

#[test]
fn variable_inconnue_refusee_sauf_en_mode_avance() {
    let installation = Installation::nouvelle("variables");
    let mut edition = installation.edition();
    let avant = arbre(&installation.base);
    verifier_refus(
        edition.modifier_profil("TEST", "variables.LARP_TRUC", "1", false),
        "refus.variable_inconnue",
    );
    verifier_refus(
        edition.modifier_profil("TEST", "variables.larp_frame_rate", "30", true),
        "refus.nom_de_variable",
    );
    verifier_refus(
        edition.modifier_profil("TEST", "variables.PATH", r"C:\", true),
        "refus.nom_de_variable",
    );
    // Variable connue mais avancée : mode avancé exigé.
    verifier_refus(
        edition.modifier_profil("TEST", "variables.LARP_PIPELINE_WAIT_MS", "8", false),
        "refus.reglage_avance",
    );
    // Caractère de contrôle : refusé même en mode avancé, et jamais recopié dans le message.
    for valeur in ["1\n", "a\rb", "x\u{0}", "\t"] {
        let echec = verifier_refus(
            edition.modifier_profil("TEST", "variables.LARP_TRUC", valeur, true),
            "refus.valeur_refusee",
        );
        assert!(echec.message.contains("caractère de contrôle"), "{}", echec.message);
        assert!(!echec.message.contains(['\n', '\r', '\u{0}', '\t']));
    }
    verifier_refus(
        edition.modifier_profil("TEST", "libelle", "deux\nlignes", false),
        "refus.valeur_refusee",
    );
    // Code tiers : refusé sans code_tiers, même en mode avancé.
    verifier_refus(
        edition.modifier_profil("TEST", "variables.LARP_WEATHER_FIX", "1", true),
        "refus.profil_invalide",
    );
    // L'objet complet est un champ avancé, et chaque variable changée y est contrôlée.
    verifier_refus(
        edition.modifier_profil("TEST", "variables", r#"{"LARP_CACHE_DIR": "{cache}"}"#, false),
        "refus.reglage_avance",
    );
    verifier_refus(
        edition.modifier_profil(
            "TEST",
            "variables",
            r#"{"LARP_CACHE_DIR": "{cache}", "LARP_DATA_DIR": "{donnees}", "LARP_FRAME_RATE": "9999"}"#,
            true,
        ),
        "refus.valeur_refusee",
    );
    assert_eq!(arbre(&installation.base), avant);

    // En mode avancé, la variable inconnue est posée telle quelle, à la suite.
    edition
        .modifier_profil("TEST", "variables.LARP_TRUC", "valeur libre", true)
        .unwrap();
    edition
        .modifier_profil("TEST", "variables.LARP_PIPELINE_WAIT_MS", "8", true)
        .unwrap();
    let profil = profils::lire_profil(&installation.fichier_profil("TEST")).unwrap();
    let noms: Vec<&str> = profil.variables.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        noms,
        [
            "LARP_CACHE_DIR",
            "LARP_DATA_DIR",
            "LARP_FRAME_RATE",
            "LARP_TRUC",
            "LARP_PIPELINE_WAIT_MS"
        ]
    );
    // Retirer une variable ne demande jamais le mode avancé ; LARP_DATA_DIR reste tenue par JLVI.
    edition
        .champ_profil_par_defaut("TEST", "variables.LARP_TRUC", false)
        .unwrap();
    edition
        .champ_profil_par_defaut("TEST", "variables.LARP_DATA_DIR", false)
        .unwrap();
    let profil = profils::lire_profil(&installation.fichier_profil("TEST")).unwrap();
    assert_eq!(profil.variable("LARP_TRUC"), None);
    assert_eq!(profil.variable("LARP_DATA_DIR"), Some("{donnees}"));
}

#[test]
fn retour_aux_valeurs_par_defaut() {
    let installation = Installation::nouvelle("defaut");
    let mut edition = installation.edition();
    edition.modifier_reglage("place_libre_minimum_go", "9", false).unwrap();
    edition.reglage_par_defaut("place_libre_minimum_go", false).unwrap();
    assert_eq!(edition.config().place_libre_minimum_go, config::PLACE_LIBRE_MINIMUM_GO);
    edition.reglage_par_defaut("profil_par_defaut", false).unwrap();
    assert_eq!(Config::lire(&installation.config).unwrap().profil_par_defaut, None);
    // La racine revient au dossier de jlvi.json.
    edition.reglage_par_defaut("racine", false).unwrap();
    assert_eq!(edition.config().racine, installation.racine);

    let changements = [
        Changement::defaut("pipelines_minimum"),
        Changement::defaut("variables.LARP_FRAME_RATE"),
        Changement::defaut("libelle"),
        Changement::valeur("prereglage", "net"),
    ];
    edition.modifier_lot("TEST", &changements, false).unwrap();
    let profil = profils::lire_profil(&installation.fichier_profil("TEST")).unwrap();
    assert_eq!(profil.pipelines_minimum, None);
    assert_eq!(profil.seuil_pipelines(), profils::PIPELINES_MINIMUM_PAR_DEFAUT);
    assert_eq!(profil.variable("LARP_FRAME_RATE"), None);
    assert_eq!(profil.libelle, "TEST");
    assert_eq!(profil.prereglage, Some(Prereglage::Net));

    // Le début de l'empreinte remis par défaut est relevé sur l'exe actuel, en mode avancé seulement.
    let exe = installation.paquet.join(EXE_PAR_DEFAUT);
    fs::write(&exe, "nouvel exe").unwrap();
    verifier_refus(
        edition.champ_profil_par_defaut("TEST", "paquet.sha256_debut", false),
        "refus.reglage_avance",
    );
    edition
        .champ_profil_par_defaut("TEST", "paquet.sha256_debut", true)
        .unwrap();
    let profil = profils::lire_profil(&installation.fichier_profil("TEST")).unwrap();
    let empreinte = empreintes::empreinte_fichier(&exe).unwrap();
    assert_eq!(profil.paquet.sha256_debut, empreinte.abregee());
    assert_eq!(profil.paquet.sha256, Some(empreinte.complete()));

    // Un lot dont un changement est refusé n'écrit rien.
    let avant = fs::read(installation.fichier_profil("TEST")).unwrap();
    let lot = [
        Changement::valeur("pipelines_minimum", "100"),
        Changement::valeur("variables.LARP_FRAME_RATE", "5000"),
    ];
    verifier_refus(edition.modifier_lot("TEST", &lot, false), "refus.valeur_refusee");
    assert_eq!(fs::read(installation.fichier_profil("TEST")).unwrap(), avant);
}

// ---------------------------------------------------------------------------------------------------------------
// Profils : créer, dupliquer, renommer, supprimer
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn creer_un_profil() {
    let installation = Installation::nouvelle("creer");
    let mut edition = installation.edition();
    let nouveau = NouveauProfil {
        nom: "NEUF".to_owned(),
        paquet: chemin_texte(&installation.paquet),
        source_des_sauvegardes: chemin_texte(&installation.sauvegardes),
        jeu: Some(chemin_texte(&installation.jeu)),
        ..NouveauProfil::default()
    };
    let compte = edition.creer_profil(&nouveau).unwrap();
    assert_eq!(compte.ecrits, [installation.fichier_profil("NEUF")]);
    assert_eq!(compte.avertissements.len(), 2, "{:?}", compte.avertissements);
    assert!(
        compte.avertissements[0].contains("importe-la"),
        "la copie est à importer"
    );
    assert!(
        compte.avertissements[1].contains("enregistrer-paquet --profil NEUF"),
        "le paquet est à enregistrer"
    );
    let profil = profils::lire_profil(&installation.fichier_profil("NEUF")).unwrap();
    let empreinte = empreintes::empreinte_fichier(&installation.paquet.join(EXE_PAR_DEFAUT)).unwrap();
    assert_eq!(profil.paquet.sha256, Some(empreinte.complete()));
    assert_eq!(
        profil.cache,
        format!(r"{{racine}}\cache\{{nom}}-{}", empreinte.abregee())
    );
    assert_eq!(profil.donnees, DONNEES_PAR_DEFAUT);
    assert_eq!(profil.libelle, "NEUF");
    assert_eq!(profil.variable("LARP_DLSS_PATH"), Some(r"{paquet}\bin\dlss"));

    verifier_refus(edition.creer_profil(&nouveau), "refus.profil_existe");
    let mut meme_nom = nouveau.clone();
    meme_nom.nom = "neuf".to_owned();
    verifier_refus(edition.creer_profil(&meme_nom), "refus.profil_existe");
    // La règle unique des noms de profil : ni chemin, ni nom réservé de Windows, ni plus de 32 caractères.
    for nom in [r"..\evasion", "CON", "nul", "Com1", "LPT9", "a b", &"x".repeat(33)] {
        let mut mauvais_nom = nouveau.clone();
        mauvais_nom.nom = nom.to_owned();
        verifier_refus(edition.creer_profil(&mauvais_nom), "refus.valeur_refusee");
    }
    verifier_refus(edition.renommer_profil("NEUF", "AUX"), "refus.valeur_refusee");
    verifier_refus(
        edition.modifier_reglage("profil_par_defaut", "NUL", false),
        "refus.valeur_refusee",
    );
    let mut sans_exe = nouveau.clone();
    sans_exe.nom = "SANS-EXE".to_owned();
    sans_exe.exe = Some(r"bin\absent.exe".to_owned());
    verifier_refus(edition.creer_profil(&sans_exe), "refus.exe_absent");
    let mut source_dans_la_copie = nouveau.clone();
    source_dans_la_copie.nom = "BOUCLE".to_owned();
    source_dans_la_copie.source_des_sauvegardes = chemin_texte(&installation.racine.join("donnees").join("BOUCLE"));
    refus(edition.creer_profil(&source_dans_la_copie));
    // Un paquet installé dans le dossier du jeu est permis (pack Frame Pacing Lab) : JLVI n'y écrit rien.
    let mut paquet_dans_le_jeu = nouveau.clone();
    paquet_dans_le_jeu.nom = "PACK".to_owned();
    paquet_dans_le_jeu.paquet = jeu_texte(&installation);
    paquet_dans_le_jeu.sha256 = Some("0123456789abcdef".to_owned());
    paquet_dans_le_jeu.source_des_sauvegardes = chemin_texte(&installation.jeu.join("data"));
    let avant_jeu = arbre(&installation.jeu);
    edition.creer_profil(&paquet_dans_le_jeu).unwrap();
    assert_eq!(arbre(&installation.jeu), avant_jeu);
}

fn jeu_texte(installation: &Installation) -> String {
    chemin_texte(&installation.jeu)
}

#[test]
fn dupliquer_donne_une_copie_des_sauvegardes_a_soi() {
    let installation = Installation::nouvelle("dupliquer");
    let mut edition = installation.edition();
    // Le modèle a une copie fixe : celle du profil dupliqué ne peut pas être la même.
    let copie_fixe = chemin_texte(&installation.base.join("copie-fixe"));
    edition.modifier_profil("TEST", "donnees", &copie_fixe, false).unwrap();
    edition
        .modifier_profil("TEST", "prefixe_journal", "jouer-test", true)
        .unwrap();
    let compte = edition.dupliquer_profil("TEST", "TEST-2").unwrap();
    assert_eq!(compte.ecrits, [installation.fichier_profil("TEST-2")]);
    let modele = profils::lire_profil(&installation.fichier_profil("TEST")).unwrap();
    let copie = profils::lire_profil(&installation.fichier_profil("TEST-2")).unwrap();
    assert_eq!(copie.donnees, DONNEES_PAR_DEFAUT);
    assert_ne!(
        copie.chemin_donnees(&installation.racine),
        modele.chemin_donnees(&installation.racine)
    );
    assert_eq!(copie.cache, modele.cache);
    assert_eq!(copie.prefixe_journal, None);
    assert_eq!(copie.libelle, "Profil TEST (copie)");
    assert_eq!(copie.origine.as_deref(), Some("copie du profil TEST"));
    verifier_refus(edition.dupliquer_profil("TEST", "test-2"), "refus.profil_existe");
    let inconnu = refus(edition.dupliquer_profil("AUCUN", "X"));
    assert_eq!(inconnu.genre, GenreEchec::Inconnu);
}

#[test]
fn renommer_garde_la_copie_le_cache_et_le_profil_par_defaut() {
    let installation = Installation::nouvelle("renommer");
    let mut edition = installation.edition();
    let avant = profils::lire_profil(&installation.fichier_profil("TEST")).unwrap();
    let ancien_contenu = fs::read(installation.fichier_profil("TEST")).unwrap();
    let compte = edition.renommer_profil("test", "ESSAI").unwrap();
    assert!(!installation.fichier_profil("TEST").exists());
    let apres = profils::lire_profil(&installation.fichier_profil("ESSAI")).unwrap();
    assert_eq!(apres.nom, "ESSAI");
    assert_eq!(apres.donnees, r"{racine}\donnees\TEST");
    assert_eq!(apres.cache, r"{racine}\cache\TEST");
    assert_eq!(
        apres.chemin_donnees(&installation.racine),
        avant.chemin_donnees(&installation.racine)
    );
    assert_eq!(
        apres.chemin_cache(&installation.racine),
        avant.chemin_cache(&installation.racine)
    );
    assert_eq!(edition.config().profil_par_defaut.as_deref(), Some("ESSAI"));
    assert_eq!(
        Config::lire(&installation.config).unwrap().profil_par_defaut.as_deref(),
        Some("ESSAI")
    );
    // L'ancien fichier est gardé tel quel parmi les instantanés.
    let mis_de_cote = compte
        .instantanes
        .iter()
        .find(|c| c.to_string_lossy().ends_with("-renomme-test.json"))
        .expect("ancien fichier gardé");
    assert_eq!(fs::read(mis_de_cote).unwrap(), ancien_contenu);
    // Par la clé nom aussi.
    edition.modifier_profil("ESSAI", "nom", "FINAL", false).unwrap();
    assert!(installation.fichier_profil("FINAL").is_file());
    // Vers un nom déjà pris : refusé, rien ne bouge.
    edition.dupliquer_profil("FINAL", "AUTRE").unwrap();
    verifier_refus(edition.renommer_profil("FINAL", "autre"), "refus.profil_existe");
    assert!(installation.fichier_profil("FINAL").is_file());
}

#[test]
fn supprimer_un_profil_ne_touche_ni_sa_copie_ni_son_cache() {
    let installation = Installation::nouvelle("supprimer");
    let mut edition = installation.edition();
    // Copie des sauvegardes, cache, dossier de travail et instantané des sauvegardes du profil.
    for (dossier, fichier) in [
        (
            installation.racine.join("donnees").join("TEST").join("7952987A"),
            "settings.ini",
        ),
        (
            installation.racine.join("cache").join("TEST").join("pipelines"),
            "blob.bin",
        ),
        (installation.racine.join("travail").join("TEST"), "trace.txt"),
        (
            installation
                .racine
                .join("copies-de-securite")
                .join("TEST-20261211-120000"),
            "settings.ini",
        ),
    ] {
        fs::create_dir_all(&dossier).unwrap();
        fs::write(dossier.join(fichier), b"contenu a garder").unwrap();
    }
    let avant = arbre(&installation.racine);
    let fichier = installation.fichier_profil("TEST");
    let contenu = fs::read(&fichier).unwrap();

    let compte = edition.supprimer_profil("Test").unwrap();
    assert!(!fichier.exists());
    assert_eq!(compte.mis_de_cote.len(), 1);
    assert!(compte.mis_de_cote[0].to_string_lossy().ends_with("-supprime-test.json"));
    assert_eq!(fs::read(&compte.mis_de_cote[0]).unwrap(), contenu);
    // Il était le profil par défaut : jlvi.json n'en a plus.
    assert_eq!(Config::lire(&installation.config).unwrap().profil_par_defaut, None);

    let apres = arbre(&installation.racine);
    for (chemin, contenu) in &avant {
        let profil_ou_reglages =
            chemin.starts_with("profils") || chemin.as_path() == Path::new(config::NOM_FICHIER_CONFIG);
        if !profil_ou_reglages {
            assert_eq!(apres.get(chemin), Some(contenu), "{} a changé", chemin.display());
        }
    }
    let nouveaux: Vec<&PathBuf> = apres.keys().filter(|c| !avant.contains_key(*c)).collect();
    assert!(
        nouveaux.iter().all(|c| c.starts_with(DOSSIER_INSTANTANES)),
        "seuls des instantanés apparaissent : {nouveaux:?}"
    );
    let inconnu = refus(edition.supprimer_profil("TEST"));
    assert_eq!(inconnu.genre, GenreEchec::Inconnu);
}

/// Les touches propres au profil (`touches\<NOM>.ini`, page Touches) suivent son renommage et sont mises de côté à sa
/// suppression, jamais effacées ; changer `LARP_MNK_BINDINGS` à la main alors que JLVI la tient est signalé.
#[test]
fn les_touches_suivent_le_profil_renomme_puis_supprime() {
    let installation = Installation::nouvelle("touches");
    let mut edition = installation.edition();
    let touches = installation.racine.join("touches");
    fs::create_dir_all(&touches).unwrap();
    fs::write(touches.join("TEST.ini"), "Headlights = J\n").unwrap();
    let compte = edition.renommer_profil("TEST", "ESSAI").unwrap();
    assert!(!touches.join("TEST.ini").exists());
    assert_eq!(
        fs::read_to_string(touches.join("ESSAI.ini")).unwrap(),
        "Headlights = J\n"
    );
    assert!(
        compte.ecrits.contains(&touches.join("ESSAI.ini")),
        "{:?}",
        compte.ecrits
    );

    let compte = edition
        .modifier_profil("ESSAI", "variables.LARP_MNK_BINDINGS", r"{donnees}\bindings.ini", true)
        .unwrap();
    assert!(
        compte
            .avertissements
            .iter()
            .any(|a| a.contains("LARP_MNK_BINDINGS") && a.contains("ESSAI.ini")),
        "{:?}",
        compte.avertissements
    );

    let compte = edition.supprimer_profil("ESSAI").unwrap();
    assert!(!touches.join("ESSAI.ini").exists());
    let de_cote = compte
        .mis_de_cote
        .iter()
        .find(|c| c.starts_with(touches.join("instantanes")))
        .expect("touches mises de côté");
    assert_eq!(fs::read_to_string(de_cote).unwrap(), "Headlights = J\n");
}

#[test]
fn un_profil_invalide_peut_etre_supprime() {
    let installation = Installation::nouvelle("supprimer-invalide");
    let fichier = installation.racine.join("profils").join("casse.json");
    fs::write(&fichier, "{ \"format\": 1 }").unwrap();
    let mut edition = installation.edition();
    let echec = refus(edition.modifier_profil("casse", "libelle", "x", false));
    assert_eq!(echec.genre, GenreEchec::Refus);
    edition.supprimer_profil("casse").unwrap();
    assert!(!fichier.exists());
}

// ---------------------------------------------------------------------------------------------------------------
// Export et import
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn export_puis_import_rend_l_etat_exporte() {
    let installation = Installation::nouvelle("aller-retour");
    let mut edition = installation.edition();
    edition.dupliquer_profil("TEST", "SECOND").unwrap();
    let export = installation.base.join("export.json");
    let compte = edition.exporter(&export, false).unwrap();
    assert_eq!(compte.nombre, 2);
    let texte = fs::read_to_string(&export).unwrap();
    assert!(texte.contains("\"contenu\": \"jlvi-export\""), "{texte}");
    verifier_refus(edition.exporter(&export, false), "refus.export_existe");

    let reglages_exportes = fs::read(&installation.config).unwrap();
    let test_exporte = fs::read(installation.fichier_profil("TEST")).unwrap();
    edition.modifier_reglage("place_libre_minimum_go", "42", false).unwrap();
    edition
        .modifier_profil("TEST", "variables.LARP_FRAME_RATE", "60", false)
        .unwrap();
    edition.dupliquer_profil("TEST", "TROISIEME").unwrap();

    let compte = edition.importer(&export, false).unwrap();
    assert_eq!(compte.nombre, 2);
    assert_eq!(fs::read(&installation.config).unwrap(), reglages_exportes);
    assert_eq!(fs::read(installation.fichier_profil("TEST")).unwrap(), test_exporte);
    // Un profil absent de l'export reste là.
    assert!(installation.fichier_profil("TROISIEME").is_file());
    // Chaque ancienne version a son instantané : jlvi.json, TEST et SECOND.
    assert_eq!(compte.instantanes.len(), 3, "{:?}", compte.instantanes);
    assert_eq!(edition.config().place_libre_minimum_go, config::PLACE_LIBRE_MINIMUM_GO);

    // Remplacer un export existant : permis avec « remplacer », après un instantané.
    let compte = edition.exporter(&export, true).unwrap();
    assert_eq!(compte.instantanes.len(), 1);
}

#[test]
fn import_garde_la_racine_de_ce_pc() {
    let installation = Installation::nouvelle("import-racine");
    let mut edition = installation.edition();
    let export = installation.base.join("export.json");
    edition.exporter(&export, false).unwrap();
    let racine_json = serde_json::to_string(&chemin_texte(&installation.racine)).unwrap();
    let texte = fs::read_to_string(&export)
        .unwrap()
        .replace(&racine_json, r#""X:\\ailleurs\\JLVI""#);
    assert!(texte.contains("ailleurs"));
    fs::write(&export, texte).unwrap();
    edition.importer(&export, false).unwrap();
    assert_eq!(Config::lire(&installation.config).unwrap().racine, installation.racine);
}

#[test]
fn import_d_un_fichier_invalide_refuse_sans_rien_ecrire() {
    let installation = Installation::nouvelle("import-invalide");
    let mut edition = installation.edition();
    let export = installation.base.join("valide.json");
    edition.exporter(&export, false).unwrap();
    let valide = fs::read_to_string(&export).unwrap();
    let jeu_json = serde_json::to_string(&chemin_texte(&installation.jeu.join("copie"))).unwrap();
    let sauvegardes_json = serde_json::to_string(&chemin_texte(&installation.sauvegardes)).unwrap();
    let profil_test = profils::lire_profil(&installation.fichier_profil("TEST"))
        .unwrap()
        .vers_json()
        .unwrap();
    let dans_l_export = profil_test.trim_end().replace('\n', "\n    ");
    let double = format!("{profil_test},\n{}", profil_test.replace("\"TEST\"", "\"test\""));
    let copie_par_defaut = "\"{racine}\\\\donnees\\\\{nom}\"";
    let cadence = "\"LARP_FRAME_RATE\": \"30\"";
    let cas: Vec<(&str, String)> = vec![
        ("pas du JSON", "ceci n'est pas du JSON".to_owned()),
        ("BOM", format!("\u{feff}{valide}")),
        ("liste", "[1, 2]".to_owned()),
        ("autre contenu", valide.replace("jlvi-export", "autre-chose")),
        ("autre format", valide.replacen("\"format\": 1,", "\"format\": 2,", 1)),
        (
            "champ inconnu",
            valide.replacen("\"format\": 1,", "\"format\": 1,\n  \"intrus\": true,", 1),
        ),
        (
            "réglages invalides",
            valide.replace("\"place_libre_minimum_go\": 5", "\"place_libre_minimum_go\": -5"),
        ),
        ("profil invalide", valide.replace("\"libelle\": \"Profil TEST\",", "")),
        ("profil en double", valide.replace(&dans_l_export, &double)),
        (
            "variable inconnue",
            valide.replace(cadence, "\"LARP_FRAME_RATE\": \"30\", \"LARP_TRUC\": \"1\""),
        ),
        (
            "valeur hors bornes",
            valide.replace(cadence, "\"LARP_FRAME_RATE\": \"0\""),
        ),
        ("copie dans le jeu", valide.replace(copie_par_defaut, &jeu_json)),
        (
            "copie sur les vraies sauvegardes",
            valide.replace(copie_par_defaut, &sauvegardes_json),
        ),
        (
            "profil par défaut inconnu",
            valide.replace("\"profil_par_defaut\": \"TEST\"", "\"profil_par_defaut\": \"G9\""),
        ),
        ("profils absents", valide.replace("\"profils\"", "\"profiles\"")),
    ];
    let avant = arbre(&installation.base);
    let fichier = installation.base.join("import.json");
    for (nom, contenu) in &cas {
        assert_ne!(contenu, &valide, "{nom} : le cas ne change rien au fichier valide");
        fs::write(&fichier, contenu).unwrap();
        let mut attendu = avant.clone();
        attendu.insert(PathBuf::from("import.json"), Some(contenu.clone().into_bytes()));
        let echec = refus(edition.importer(&fichier, false));
        assert_eq!(echec.genre, GenreEchec::Refus, "{nom} : {echec:?}");
        assert_eq!(echec.cle, "refus.import", "{nom} : {}", echec.message);
        assert!(
            echec.message.contains("rien n'a été écrit"),
            "{nom} : {}",
            echec.message
        );
        assert_eq!(
            arbre(&installation.base),
            attendu,
            "{nom} : l'import refusé a écrit quelque chose"
        );
    }
    // La variable inconnue passe en mode avancé.
    let (_, avec_inconnue) = cas.iter().find(|(nom, _)| *nom == "variable inconnue").unwrap();
    fs::write(&fichier, avec_inconnue).unwrap();
    edition.importer(&fichier, true).unwrap();
    let profil = profils::lire_profil(&installation.fichier_profil("TEST")).unwrap();
    assert_eq!(profil.variable("LARP_TRUC"), Some("1"));
    // Un fichier absent est une erreur de lecture, pas un refus.
    let absent = refus(edition.importer(&installation.base.join("absent.json"), false));
    assert_eq!(absent.genre, GenreEchec::Erreur);
}

// ---------------------------------------------------------------------------------------------------------------
// Élagage des instantanés
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn instantanes_limites_aux_50_plus_recents_par_fichier() {
    let installation = Installation::nouvelle("elagage");
    let dossier = installation.racine.join(DOSSIER_INSTANTANES);
    fs::create_dir_all(&dossier).unwrap();
    // 60 anciens instantanés de jlvi.json, 3 du profil, l'ancien fichier d'un profil supprimé ; et ce que l'élagage
    // ne doit jamais toucher : un fichier d'un autre nom, un dossier et un fichier hors du dossier qui ont un nom
    // d'instantané de jlvi.json.
    let ancien = |rang: u32, fichier: &str| format!("20200101-000000-{rang:03}-{fichier}");
    for rang in 1..=60 {
        fs::write(dossier.join(ancien(rang, "jlvi.json")), format!("ancien {rang}")).unwrap();
    }
    for rang in 1..=3 {
        fs::write(dossier.join(ancien(rang, "test.json")), "profil").unwrap();
    }
    fs::write(dossier.join(ancien(1, "supprime-test.json")), "profil supprimé").unwrap();
    fs::write(dossier.join("notes.txt"), "à garder").unwrap();
    fs::write(
        dossier.join("20200101-000000-01-jlvi.json"),
        "rang trop court : pas un instantané",
    )
    .unwrap();
    fs::create_dir_all(dossier.join(ancien(0, "jlvi.json"))).unwrap();
    fs::write(installation.racine.join(ancien(0, "jlvi.json")), "hors du dossier").unwrap();

    // Une écriture : son instantané, puis l'élagage des instantanés de jlvi.json seulement.
    let mut edition = installation.edition();
    let compte = edition.modifier_reglage("place_libre_minimum_go", "7", false).unwrap();
    let nouveau = compte.instantanes[0].clone();
    assert!(nouveau.is_file());
    let restants: Vec<String> = fs::read_dir(&dossier)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|nom| nom.ends_with("-jlvi.json") && nom.len() == "20200101-000000-001-jlvi.json".len())
        .filter(|nom| dossier.join(nom).is_file())
        .collect();
    assert_eq!(restants.len(), INSTANTANES_GARDES_PAR_FICHIER, "{restants:?}");
    for rang in 1..=11 {
        assert!(
            !dossier.join(ancien(rang, "jlvi.json")).exists(),
            "rang {rang} aurait dû être retiré"
        );
    }
    for rang in 12..=60 {
        assert!(
            dossier.join(ancien(rang, "jlvi.json")).is_file(),
            "rang {rang} retiré à tort"
        );
    }
    for rang in 1..=3 {
        assert!(dossier.join(ancien(rang, "test.json")).is_file());
    }
    assert!(dossier.join(ancien(1, "supprime-test.json")).is_file());
    assert!(dossier.join("notes.txt").is_file());
    assert!(dossier.join("20200101-000000-01-jlvi.json").is_file());
    assert!(dossier.join(ancien(0, "jlvi.json")).is_dir());
    assert!(installation.racine.join(ancien(0, "jlvi.json")).is_file());

    // Le découpage des noms : seuls ceux de nom_libre() sont des instantanés.
    assert_eq!(
        lire_nom_instantane("20261211-153012-001-supprime-g7.json"),
        Some(("20261211-153012", 1, "supprime-g7.json"))
    );
    assert_eq!(
        lire_nom_instantane("20261211-153012-1000-g7.json"),
        Some(("20261211-153012", 1000, "g7.json"))
    );
    for faux in [
        "notes.txt",
        "2026121-153012-001-g7.json",
        "20261211-15301-001-g7.json",
        "20261211-153012-001-",
        "20261211-153012-0a1-g7.json",
    ] {
        assert_eq!(lire_nom_instantane(faux), None, "{faux}");
    }
    // Un dossier absent : rien à faire.
    assert!(elaguer_instantanes(&installation.base.join("absent"), "jlvi.json").is_empty());
}

#[test]
fn chemin_d_un_fichier_d_export_ou_d_import() {
    for bon in [r"D:\JLVI\export-reglages.json", r"C:\a b\Export.JSON", r"X:\x.json"] {
        assert_eq!(chemin_de_fichier_json(bon).unwrap(), PathBuf::from(bon), "{bon}");
    }
    for mauvais in [
        "",
        "export.json",
        r"..\export.json",
        r"\\serveur\partage\export.json",
        "//serveur/partage/export.json",
        r"D:\JLVI\export.txt",
        r"D:\JLVI\.json",
        r"D:\JLVI\",
        r"D:\JLVI\a\..\export.json",
        "D:\\JLVI\\ex\nport.json",
        r"D:\JLVI\export.json\",
    ] {
        let echec = chemin_de_fichier_json(mauvais).expect_err(mauvais);
        assert_eq!(
            (echec.genre, echec.cle),
            (GenreEchec::Refus, "refus.valeur_refusee"),
            "{mauvais}"
        );
        assert!(!echec.message.contains('\n'));
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Enregistrement du paquet (paquets-enregistres)
// ---------------------------------------------------------------------------------------------------------------

/// Écrit un enregistrement de paquet minimal pour ce profil, comme `enregistrer-paquet`.
fn enregistrer_paquet(installation: &Installation, profil: &str) -> PathBuf {
    let fichier = binaires::fichier_enregistrement(&installation.racine, profil);
    fs::create_dir_all(fichier.parent().unwrap()).unwrap();
    let texte = format!(
        r#"{{ "format": 1, "profil": "{profil}", "paquet": "X:\\paquet", "date": "2026-12-12 10:00:00", "binaires": [] }}"#
    );
    fs::write(&fichier, texte).unwrap();
    fichier
}

#[test]
fn l_enregistrement_du_paquet_suit_le_profil() {
    let installation = Installation::nouvelle("enregistrement");
    let mut edition = installation.edition();
    let ancien = enregistrer_paquet(&installation, "TEST");

    // Renommer : l'enregistrement est réécrit sous le nouveau nom, l'ancien fichier mis de côté.
    let compte = edition.renommer_profil("TEST", "ESSAI").unwrap();
    let nouveau = binaires::fichier_enregistrement(&installation.racine, "ESSAI");
    assert!(!ancien.exists());
    let relu = Enregistrement::charger(&nouveau, "ESSAI").unwrap();
    assert_eq!(relu.profil, "ESSAI");
    assert!(compte.ecrits.contains(&nouveau), "{compte:?}");
    assert!(
        compte
            .mis_de_cote
            .iter()
            .any(|c| c.to_string_lossy().ends_with("-renomme-enregistrement-TEST.json")),
        "{compte:?}"
    );
    assert!(compte.avertissements.is_empty(), "{:?}", compte.avertissements);

    // Changer le paquet dans le profil : il faut l'enregistrer de nouveau.
    let compte = edition
        .modifier_profil("ESSAI", "paquet.exe", r"bin\autre.exe", false)
        .unwrap();
    assert!(
        compte
            .avertissements
            .iter()
            .any(|a| a.contains("enregistre-le de nouveau")),
        "{:?}",
        compte.avertissements
    );
    let compte = edition
        .modifier_profil("ESSAI", "libelle", "Autre libellé", false)
        .unwrap();
    assert!(compte.avertissements.is_empty(), "{:?}", compte.avertissements);

    // Supprimer : l'enregistrement est mis de côté avec le profil.
    let compte = edition.supprimer_profil("ESSAI").unwrap();
    assert!(!nouveau.exists());
    assert_eq!(compte.mis_de_cote.len(), 2, "{compte:?}");
    assert!(
        compte
            .mis_de_cote
            .iter()
            .any(|c| c.to_string_lossy().ends_with("-supprime-enregistrement-ESSAI.json"))
    );
}

#[test]
fn renommer_vers_un_nom_qui_a_un_enregistrement_orphelin() {
    let installation = Installation::nouvelle("enregistrement-orphelin");
    let mut edition = installation.edition();
    enregistrer_paquet(&installation, "TEST");
    let orphelin = enregistrer_paquet(&installation, "FINAL");
    fs::write(&orphelin, "pas du JSON").unwrap();
    let compte = edition.renommer_profil("TEST", "FINAL").unwrap();
    // L'orphelin est mis de côté tel quel, puis remplacé par l'enregistrement du profil renommé.
    let remplace = compte
        .mis_de_cote
        .iter()
        .find(|c| c.to_string_lossy().ends_with("-remplace-enregistrement-FINAL.json"))
        .expect("orphelin mis de côté");
    assert_eq!(fs::read_to_string(remplace).unwrap(), "pas du JSON");
    assert_eq!(Enregistrement::charger(&orphelin, "FINAL").unwrap().profil, "FINAL");

    // Un enregistrement illisible ne bloque pas le renommage : mis de côté, avec l'avertissement.
    fs::write(&orphelin, "illisible").unwrap();
    let compte = edition.renommer_profil("FINAL", "AUTRE").unwrap();
    assert!(!orphelin.exists());
    assert!(!binaires::fichier_enregistrement(&installation.racine, "AUTRE").exists());
    assert!(
        compte
            .avertissements
            .iter()
            .any(|a| a.contains("enregistrer-paquet --profil AUTRE")),
        "{:?}",
        compte.avertissements
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Champs de jlvi.json posés par la page Machine
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn dossier_du_jeu_prereglage_et_reglages_de_ce_pc() {
    let installation = Installation::nouvelle("machine");
    let mut edition = installation.edition();
    edition
        .modifier_reglage("dossier_du_jeu", &chemin_texte(&installation.jeu), false)
        .unwrap();
    edition.modifier_reglage("prereglage", "net", false).unwrap();
    verifier_refus(
        edition.modifier_reglage("prereglage", "rapide", false),
        "refus.valeur_refusee",
    );
    verifier_refus(
        edition.modifier_reglage("dossier_du_jeu", "jeu", false),
        "refus.valeur_refusee",
    );

    // Les réglages de la couche : champ avancé, objet dans l'ordre, variable connue contrôlée, variables tenues par
    // JLVI et code tiers refusés par la règle de jlvi.json.
    let reglages = r#"{"LARP_FRAME_RATE": "40", "--stream-budget": "3977", "LARP_REFLEX": "boost"}"#;
    verifier_refus(
        edition.modifier_reglage("reglages", reglages, false),
        "refus.reglage_avance",
    );
    edition.modifier_reglage("reglages", reglages, true).unwrap();
    let relue = Config::lire(&installation.config).unwrap();
    assert_eq!(relue.dossier_du_jeu, Some(installation.jeu.clone()));
    assert_eq!(relue.prereglage, Some(crate::reglages::Prereglage::Net));
    assert_eq!(
        relue.reglages,
        [
            ("LARP_FRAME_RATE".to_owned(), "40".to_owned()),
            ("--stream-budget".to_owned(), "3977".to_owned()),
            ("LARP_REFLEX".to_owned(), "boost".to_owned()),
        ]
    );
    let avant = fs::read(&installation.config).unwrap();
    for refuse in [
        r#"{"LARP_FRAME_RATE": "0"}"#,
        r#"{"LARP_DATA_DIR": "X:\ailleurs"}"#,
        r#"{"LARP_MODS_DIR": "X:\mods"}"#, // jlvi-securite: lecture seule (refus attendu : code tiers)
        r#"{"pas-un-reglage": "1"}"#,
        r#"{"LARP_X": "a
b"}"#,
        r#"["LARP_FRAME_RATE", "40"]"#,
    ] {
        let echec = refus(edition.modifier_reglage("reglages", refuse, true));
        assert_eq!(echec.genre, GenreEchec::Refus, "{refuse} : {echec:?}");
    }
    assert_eq!(
        fs::read(&installation.config).unwrap(),
        avant,
        "un refus ne doit rien écrire"
    );
    // Valeur par défaut : retirés.
    for cle in ["dossier_du_jeu", "prereglage", "reglages"] {
        edition.reglage_par_defaut(cle, true).unwrap();
    }
    let relue = Config::lire(&installation.config).unwrap();
    assert_eq!(
        (relue.dossier_du_jeu, relue.prereglage, relue.reglages.len()),
        (None, None, 0)
    );
}

/// Préréglages de diagnostic (lanceur 0.4.0) : des variables connues, valides en mode avancé, jamais du code tiers, à
/// risque ou tenues par JLVI ; chacun a son libellé.
#[test]
fn prereglages_de_diagnostic_surs() {
    for (identifiant, variable, valeur) in PREREGLAGES_DIAGNOSTIC {
        let connue = variable_connue(variable).expect("variable connue");
        assert!(!connue.code_tiers && !connue.tenue && connue.risque.is_none(), "{variable}");
        valider_variable(variable, valeur, true).unwrap_or_else(|e| panic!("{variable}={valeur} : {}", e.message));
        let changement = prereglage_diagnostic(identifiant).unwrap();
        assert_eq!(changement.cle, format!("variables.{variable}"));
        assert!(!allume_un_risque(&changement));
        assert!(crate::textes::existe(&format!("parametres.diagnostic.{identifiant}")));
    }
    assert!(prereglage_diagnostic("PATH").is_none());
    // Une variable système ou réservée est refusée, même en mode avancé.
    for nom in ["PATH", "PATHEXT", "COMSPEC", "SystemRoot", "TEMP", "Path"] {
        assert!(valider_variable(nom, r"C:\x", true).is_err(), "{nom}");
    }
}

#[test]
#[cfg(windows)]
fn relier_un_profil_a_une_compilation_locale() {
    let installation = Installation::nouvelle("relier");
    let mut edition = installation.edition();
    let dossier = installation.base.join("JLVI local");
    fs::create_dir(&dossier).unwrap();
    let chemin = dossier.join("jlvi.exe");
    let fichier = installation.fichier_profil("TEST");
    let avant = fs::read(&fichier).unwrap();
    let changements = [
        Changement::valeur("paquet.dossier", dossier.to_str().unwrap()),
        Changement::valeur("paquet.exe", "jlvi.exe"),
        Changement::valeur("paquet.famille", "jlvi"),
        Changement::defaut("paquet.options_connues"),
        Changement::defaut("paquet.dll_attendues"),
        Changement::defaut("paquet.sha256_debut"),
        Changement::defaut("dossier_de_travail"),
        Changement::valeur("jeu", installation.jeu.to_str().unwrap()),
        Changement::valeur("source_des_sauvegardes", installation.sauvegardes.to_str().unwrap()),
    ];
    assert!(edition.modifier_lot("TEST", &changements, true).is_err());
    assert_eq!(fs::read(&fichier).unwrap(), avant);
    fs::write(&chemin, b"local build").unwrap();
    let compte = edition.modifier_lot("TEST", &changements, true).unwrap();
    assert!(!compte.instantanes.is_empty());
    let profil = profils::lire_profil(&fichier).unwrap();
    assert_eq!(profil.paquet.exe, "jlvi.exe");
    assert_eq!(profil.paquet.famille, Famille::Jlvi);
    assert_eq!(
        profil.paquet.sha256,
        Some(empreintes::empreinte_fichier(&chemin).unwrap().complete())
    );
}
