//! Parties de bout en bout par `jlvi_cli::executer`, avec le faux paquet (`jlvi-faux-larp` copié dans une
//! installation temporaire) et les scénarios du dépôt rejoués 1 000 fois plus vite.
//!
//! Tout est réel (réglages, profil, gardes, copie et instantané, environnement, lancement, surveillance, bilan,
//! `parties.csv`, `jlvi.log`) sauf la liste des processus et la mémoire vidéo : une partie ou une série du banc peut
//! tourner sur le PC pendant les tests, et la garde « jeu ouvert » refuserait alors le lancement ; la carte graphique
//! du PC de test ne doit rien décider. Le relevé de [`gardes::relever`] est donc gardé tel quel, avec une liste de
//! processus vide et une carte de 8 Go. Les refus par l'exe lui-même sont testés dans `ligne_de_commande.rs`.

mod commun;

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use commun::{EXE_DU_PAQUET, Installation, PROFIL, ReglagesProfil};
use jlvi_cli::{
    CODE_DOSSIERS_MODIFIES, CODE_PARTIE_EN_ERREUR, CODE_REFUS, CODE_SUCCES, INSTANTANES_GARDES, OptionsPartie, Suivi,
    Systeme, executer, jouer_avec_suivi,
};
use jlvi_core::bilan::Resultat;
use jlvi_core::chauffe::{FICHIER_MEMOIRE, MemoireChauffe};
use jlvi_core::config::Config;
use jlvi_core::empreintes::{self, CacheEmpreintes};
use jlvi_core::environnement::Lancement;
use jlvi_core::gardes::{self, EtatPc, Verifications};
use jlvi_core::journal::EtatChauffe;
use jlvi_core::lancement::{self, Fin};
use jlvi_core::profils::Profil;

/// Mémoire vidéo posée dans le relevé, en Mo : une carte de 8 Go.
const MEMOIRE_VIDEO_MO: u64 = 8 * 1024;

/// Relevé réel de l'état du PC, sans les processus qui tournent, avec une carte de 8 Go.
fn relever_sans_processus(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let mut etat = gardes::relever(profil, config, empreintes);
    etat.processus = Some(Vec::new());
    etat.memoire_video_mo = Some(MEMOIRE_VIDEO_MO);
    etat
}

/// Comme [`lancer`], avec `memoire_video_mo` pour mémoire vidéo relevée (`None` : illisible).
fn lancer_avec_memoire_video(
    installation: &Installation,
    arguments: &[&str],
    memoire_video_mo: Option<u64>,
) -> Execution {
    let relever = move |profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes| -> EtatPc {
        let mut etat = relever_sans_processus(profil, config, empreintes);
        etat.memoire_video_mo = memoire_video_mo;
        etat
    };
    let systeme = Systeme {
        config_par_defaut: None,
        relever: &relever,
        verrou_partie: &installation.verrou,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = executer(&installation.arguments(arguments), &systeme, &mut sortie, &mut erreur);
    Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    }
}

struct Execution {
    code: u8,
    sortie: String,
    erreur: String,
}

impl Execution {
    /// Les deux flux, pour les messages d'échec.
    fn tout(&self) -> String {
        format!("--- sortie ---\n{}\n--- erreur ---\n{}", self.sortie, self.erreur)
    }
}

fn lancer(installation: &Installation, arguments: &[&str]) -> Execution {
    let systeme = Systeme {
        config_par_defaut: None,
        relever: &relever_sans_processus,
        verrou_partie: &installation.verrou,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = executer(&installation.arguments(arguments), &systeme, &mut sortie, &mut erreur);
    Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    }
}

/// Version du pilote NVIDIA posée dans le relevé : la chauffe mémorisée ne dépend pas de la carte du PC de test.
const PILOTE: &str = "581.57";

/// Comme [`lancer`], avec `pilote` pour version du pilote NVIDIA relevée (`None` : illisible), et une sortie qui note,
/// pour chaque ligne d'avancement des shaders, si le jeu tournait encore quand elle a été écrite.
fn lancer_avec_pilote(installation: &Installation, arguments: &[&str], pilote: Option<&str>) -> (Execution, Vec<bool>) {
    let pilote = pilote.map(str::to_owned);
    let relever = move |profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes| -> EtatPc {
        let mut etat = relever_sans_processus(profil, config, empreintes);
        etat.pilote_nvidia = pilote.clone();
        etat
    };
    let systeme = Systeme {
        config_par_defaut: None,
        relever: &relever,
        verrou_partie: &installation.verrou,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let mut sortie = SortieSuivie {
        installation,
        anciens: installation.journaux_de_partie(),
        octets: Vec::new(),
        pendant_la_partie: Vec::new(),
    };
    let mut erreur = Vec::new();
    let code = executer(&installation.arguments(arguments), &systeme, &mut sortie, &mut erreur);
    let execution = Execution {
        code,
        sortie: String::from_utf8(sortie.octets).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    };
    (execution, sortie.pendant_la_partie)
}

/// Sortie de `jlvi-launcher.exe` qui regarde, à chaque ligne d'avancement des shaders, si le journal de la partie a
/// déjà sa marque de fin : sans elle, le jeu tournait encore et la ligne a été dite pendant la partie.
struct SortieSuivie<'a> {
    installation: &'a Installation,
    /// Journaux des parties précédentes, à ne pas regarder.
    anciens: Vec<std::path::PathBuf>,
    octets: Vec<u8>,
    pendant_la_partie: Vec<bool>,
}

impl Write for SortieSuivie<'_> {
    fn write(&mut self, octets: &[u8]) -> io::Result<usize> {
        let texte = String::from_utf8_lossy(octets);
        if texte.starts_with("Préparation des shaders\u{a0}: ") || texte.starts_with("Shaders prêts") {
            let finie = self
                .installation
                .journaux_de_partie()
                .iter()
                .filter(|journal| !self.anciens.contains(journal))
                .any(|journal| String::from_utf8_lossy(&fs::read(journal).unwrap_or_default()).contains("[jlvi:fin]"));
            self.pendant_la_partie.push(!finie);
        }
        self.octets.extend_from_slice(octets);
        Ok(octets.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Lignes d'avancement de la préparation des shaders dites par `jouer`.
fn avancement(sortie: &str) -> Vec<&str> {
    sortie
        .lines()
        .filter(|ligne| ligne.starts_with("Préparation des shaders\u{a0}: ") || ligne.starts_with("Shaders prêts"))
        .collect()
}

/// « Préparation des shaders : N restants sur 83 521… », avec les espaces insécables.
fn restants(n: &str) -> String {
    format!(
        "Préparation des shaders\u{a0}: {} restants sur 83\u{a0}521…",
        n.replace(' ', "\u{a0}")
    )
}

/// Ralentit le rejeu du faux paquet (1 000 fois plus vite par défaut) : `facteur` fois plus vite seulement.
fn ralentir(installation: &Installation, facteur: u32) {
    let profil = installation.racine.join("profils").join("test.json");
    let texte = fs::read_to_string(&profil).unwrap();
    let ralenti = texte.replace(
        "\"--faux-vitesse\", \"1000\"",
        &format!("\"--faux-vitesse\", \"{facteur}\""),
    );
    assert_ne!(texte, ralenti, "option --faux-vitesse absente du profil de test");
    fs::write(&profil, ralenti).unwrap();
}

#[test]
fn partie_complete_avec_bilan_et_parties_csv() {
    let installation = Installation::nouvelle("partie");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));

    let execution = lancer(&installation, &["jouer", "--profil", "test"]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    let sortie = &execution.sortie;

    // Gardes : toutes affichées, aucune en refus.
    assert!(sortie.contains("Vérifications avant lancement"), "{tout}");
    assert!(sortie.contains("[OK] pas en administrateur"), "{tout}");
    assert!(sortie.contains("[OK] exe du paquet conforme"), "{tout}");
    assert!(sortie.contains("[OK] une copie, pas les vraies sauvegardes"), "{tout}");
    assert!(!sortie.contains("[Refus]"), "{tout}");

    // Copie : instantané pris sous la racine.
    assert!(sortie.contains("Instantané pris\u{a0}: "), "{tout}");
    let instantanes: Vec<_> = fs::read_dir(installation.racine.join("copies-de-securite"))
        .unwrap()
        .map(|entree| entree.unwrap().path())
        .collect();
    assert_eq!(instantanes.len(), 1, "{tout}");
    assert!(instantanes[0].join("7952987A").join("sauvegarde.bin").is_file());

    // Lancement, fin et diagnostic.
    assert!(sortie.contains("Jeu lancé (processus "), "{tout}");
    assert!(sortie.contains("Partie terminée — code de sortie 0."), "{tout}");
    assert!(sortie.contains("Le jeu s'est fermé normalement (code 0)."), "{tout}");
    assert!(
        sortie.contains("Dossier du jeu et dossier du paquet intacts après la partie."),
        "{tout}"
    );

    // Bilan du scénario (vérifié avec play-summary.py, voir l'en-tête du scénario).
    assert!(sortie.contains("Bilan de la partie (TEST-"), "{tout}");
    assert!(sortie.contains("Vraies images par seconde\u{a0}: 29,02"), "{tout}");
    assert!(sortie.contains("Ligne ajoutée à "), "{tout}");

    // Journal de la partie : en-tête, lignes du faux jeu, fin notée.
    let journaux = installation.journaux_de_partie();
    assert_eq!(journaux.len(), 1, "{tout}");
    let journal = fs::read_to_string(&journaux[0]).unwrap();
    assert!(journal.starts_with("[jlvi:debut] "), "{journal}");
    assert!(journal.contains(&format!("[jlvi] Profil\u{a0}: {PROFIL}")), "{journal}");
    assert!(journal.contains(&installation.sha), "{journal}");
    assert!(journal.contains("[jlvi]   LARP_NO_MODS=1"), "{journal}");
    assert!(journal.contains("times between presents over"), "{journal}");
    assert!(journal.contains("[jlvi:fin] code=0 "), "{journal}");

    // parties.csv : en-tête du lanceur et une ligne au format machine.
    let historique = installation.lire("journaux\\parties.csv");
    let lignes: Vec<&str> = historique.lines().collect();
    assert_eq!(lignes.len(), 2, "{historique}");
    assert!(
        lignes[0].starts_with("log,world_entered_utc,measured_s,real_fps,"),
        "{historique}"
    );
    assert!(
        lignes[0].ends_with(",profil,paquet_sha,prereglage,shaders_prets"),
        "{historique}"
    );
    assert!(lignes[1].contains(",29.02,"), "{historique}");
    // Contrôle des shaders désactivé (seuil 0) : colonne shaders_prets vide.
    assert!(
        lignes[1].ends_with(&format!(",{PROFIL},{},leger,", installation.sha)),
        "{historique}"
    );

    // jlvi.log : lancement et fin.
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains(&format!("Lancement de {PROFIL}, journal TEST-")),
        "{jlvi_log}"
    );
    assert!(
        jlvi_log.contains(&format!("Fin de partie de {PROFIL}, code 0")),
        "{jlvi_log}"
    );

    // Références de la surveillance et cache des empreintes gardés sous la racine.
    for zone in ["jeu", "paquet", "travail"] {
        let reference = installation
            .racine
            .join("surveillance")
            .join(format!("{PROFIL}-{zone}.json"));
        assert!(reference.is_file(), "{} absent", reference.display());
    }
    assert!(installation.racine.join("empreintes.json").is_file());
    // Le dossier de travail par défaut ({travail}) a été créé sous la racine, rien n'a été écrit dans le faux jeu.
    assert!(installation.racine.join("travail").join(PROFIL).is_dir());
    let mut fichiers_du_jeu: Vec<String> = fs::read_dir(&installation.jeu)
        .unwrap()
        .map(|entree| entree.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    fichiers_du_jeu.sort();
    assert_eq!(
        fichiers_du_jeu,
        [
            ".jlvi-faux-jeu",
            "MicrosoftGame.config",
            "appdata0.rpf",
            "data",
            "game_scarlett_master.exe"
        ]
    );
}

/// Suivi qui note les étapes reçues.
#[derive(Default)]
struct Etapes(Vec<String>);

impl Suivi for Etapes {
    fn verifications(&mut self, profil: &Profil, verifications: &Verifications, confirmation: Option<&str>) {
        self.0.push(format!(
            "verifications {} {} {}",
            profil.nom,
            verifications.verdicts.len(),
            confirmation.is_some()
        ));
    }

    fn lancement_prepare(&mut self, lancement: &Lancement, commande: &str) {
        assert!(commande.contains(&lancement.ligne_de_commande()));
        self.0.push("lancement_prepare".to_owned());
    }

    fn refus(&mut self, raison: &str) {
        self.0.push(format!("refus {raison}"));
    }

    fn arret(&mut self, code: u8, message: &str) {
        self.0.push(format!("arret {code} {message}"));
    }

    fn partie_lancee(&mut self, _pid: u32, journal: &Path) {
        assert!(journal.is_file());
        self.0.push("partie_lancee".to_owned());
    }

    fn partie_terminee(&mut self, fin: &Fin) {
        self.0.push(format!("partie_terminee {}", fin.code));
    }

    fn alerte(&mut self, _texte: &str, rouge: bool) {
        self.0.push(format!("alerte {rouge}"));
    }

    fn bilan(&mut self, _journal: &Path, resultat: &Resultat) {
        let vraies_ips = resultat.mesure.as_ref().map(|mesure| mesure.vraies_ips);
        self.0.push(format!("bilan {vraies_ips:?}"));
    }
}

fn jouer_suivi(installation: &Installation, options: &OptionsPartie) -> (Execution, Vec<String>) {
    let systeme = Systeme {
        config_par_defaut: Some(installation.config.clone()),
        relever: &relever_sans_processus,
        verrou_partie: &installation.verrou,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let (mut sortie, mut erreur, mut etapes) = (Vec::new(), Vec::new(), Etapes::default());
    let code = jouer_avec_suivi(options, &systeme, &mut sortie, &mut erreur, &mut etapes);
    let execution = Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    };
    (execution, etapes.0)
}

/// Synchro F10 : un fichier resté d'une partie dont JLVI n'a pas vu la fin est reporté dans le profil avant la partie
/// suivante, puis mis de côté ; une couche qui ne connaît ni la synchro ni le champ de vision (le faux paquet) ne reçoit
/// aucune des variables que JLVI pose pour elles.
#[test]
fn reglages_f10_restes_reportes_avant_la_partie() {
    let installation = Installation::nouvelle("synchro-f10");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    let synchro = installation.racine.join("f10-sync").join(format!("{PROFIL}.json"));
    fs::create_dir_all(synchro.parent().unwrap()).unwrap();
    fs::write(
        &synchro,
        r#"{"version": 1, "updated_unix_ms": 1, "changes": {"frame_rate": "60"}, "env": {"LARP_FRAME_RATE": "60", "LARP_DATA_DIR": "D:\\ailleurs"}}"#,
    )
    .unwrap();

    let execution = lancer(&installation, &["jouer", "--profil", "test"]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    assert!(
        execution
            .sortie
            .contains("Changé en jeu (menu F10) pour le profil TEST"),
        "{tout}"
    );
    assert!(execution.sortie.contains("LARP_FRAME_RATE=60"), "{tout}");
    assert!(execution.sortie.contains("Écarté\u{a0}: LARP_DATA_DIR="), "{tout}");
    assert!(!synchro.exists(), "{tout}");
    let lus: Vec<_> = fs::read_dir(installation.racine.join("f10-sync").join("lus"))
        .unwrap()
        .collect();
    assert_eq!(lus.len(), 1, "{tout}");
    let profil = installation.lire(&format!("profils\\{}.json", PROFIL.to_ascii_lowercase()));
    assert!(profil.contains("\"LARP_FRAME_RATE\": \"60\""), "{profil}");
    assert!(
        installation.lire("journaux\\jlvi.log").contains("Synchro F10"),
        "{tout}"
    );
    // La partie a reçu la valeur reportée, et rien pour des fonctions que le faux paquet n'a pas.
    let journal = fs::read_to_string(&installation.journaux_de_partie()[0]).unwrap();
    assert!(journal.contains("LARP_FRAME_RATE=60"), "{journal}");
    for absente in ["LARP_F10_SYNC_PATH", "LARP_LAUNCHER_SYNC", "LARP_FOV="] {
        assert!(!journal.contains(absente), "{absente} : {journal}");
    }
}

#[test]
fn jouer_avec_suivi_donne_les_etapes_et_le_texte_de_la_ligne_de_commande() {
    let installation = Installation::nouvelle("suivi");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));

    // Essai : mêmes lignes qu'en ligne de commande, sauf le journal prévu, daté à la seconde.
    let options = OptionsPartie {
        profil: "test".to_owned(),
        essai: true,
        ..OptionsPartie::default()
    };
    let (essai, etapes) = jouer_suivi(&installation, &options);
    assert_eq!(essai.code, CODE_SUCCES, "{}", essai.tout());
    assert_eq!(etapes, ["verifications TEST 12 false", "lancement_prepare"]);
    let commande = lancer(&installation, &["essai", "--profil", "test"]);
    // Sans le journal prévu (daté à la seconde) ni la place libre (d'autres programmes écrivent sur le disque entre
    // les deux essais).
    let sans_journal = |texte: &str| -> String {
        texte
            .lines()
            .filter(|ligne| !ligne.starts_with("Journal prévu") && !ligne.contains("\u{a0}Go libres sur "))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(sans_journal(&essai.sortie), sans_journal(&commande.sortie));
    assert_eq!(essai.erreur, commande.erreur);

    // Partie : chaque étape, dans l'ordre du déroulé.
    let options = OptionsPartie {
        essai: false,
        ..options
    };
    let (partie, etapes) = jouer_suivi(&installation, &options);
    assert_eq!(partie.code, CODE_SUCCES, "{}", partie.tout());
    assert_eq!(
        etapes,
        [
            "verifications TEST 12 false",
            "lancement_prepare",
            "partie_lancee",
            "partie_terminee 0",
            "bilan Some(29.02)"
        ]
    );
    assert!(
        partie.sortie.contains("Vraies images par seconde\u{a0}: 29,02"),
        "{}",
        partie.tout()
    );
}

#[test]
fn jouer_avec_suivi_refus_et_quand_meme() {
    let installation = Installation::nouvelle("suivi-refus");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let options = OptionsPartie {
        profil: PROFIL.to_owned(),
        ..OptionsPartie::default()
    };
    let (refus, etapes) = jouer_suivi(&installation, &options);
    assert_eq!(refus.code, CODE_REFUS, "{}", refus.tout());
    assert_eq!(etapes.len(), 3, "{etapes:?}");
    assert_eq!(etapes[0], "verifications TEST 12 true");
    assert_eq!(etapes[1], "lancement_prepare");
    assert!(etapes[2].starts_with("refus Shaders non prêts"), "{etapes:?}");
    assert!(installation.journaux_de_partie().is_empty());

    let options = OptionsPartie {
        quand_meme: true,
        ..options
    };
    let (partie, etapes) = jouer_suivi(&installation, &options);
    assert_eq!(partie.code, CODE_SUCCES, "{}", partie.tout());
    assert!(etapes.contains(&"partie_lancee".to_owned()), "{etapes:?}");
    assert!(
        partie.sortie.contains("Les shaders ne sont pas prêts (0 sur 10)."),
        "{}",
        partie.tout()
    );

    // Un profil inconnu arrête la commande : son message va au suivi comme à la sortie d'erreur.
    let options = OptionsPartie {
        profil: "G7".to_owned(),
        ..OptionsPartie::default()
    };
    let (inconnu, etapes) = jouer_suivi(&installation, &options);
    assert_eq!(etapes.len(), 1, "{etapes:?}");
    assert!(
        etapes[0].starts_with(&format!("arret {} Profil inconnu", inconnu.code)),
        "{etapes:?}"
    );
    assert!(
        inconnu.erreur.contains("Profil inconnu\u{a0}: G7."),
        "{}",
        inconnu.tout()
    );
}

/// Suivi qui note le lancement, chaque avancement de la chauffe (ligne dite, pipelines annoncés, restants) et la fin.
#[derive(Default)]
struct AvancementChauffe(Vec<(String, Option<u32>, Option<u32>)>);

impl Suivi for AvancementChauffe {
    fn partie_lancee(&mut self, _pid: u32, _journal: &Path) {
        self.0.push(("partie_lancee".to_owned(), None, None));
    }

    fn chauffe(&mut self, avancement: &str, etat: &EtatChauffe) {
        self.0.push((avancement.to_owned(), etat.file_annoncee, etat.restants));
    }

    fn partie_terminee(&mut self, fin: &Fin) {
        self.0.push((format!("partie_terminee {}", fin.code), None, None));
    }
}

/// L'interface reçoit l'avancement de la chauffe pendant la partie, ligne pour ligne comme la console, avec l'état lu
/// jusque-là : entre le lancement et la fin du jeu, jamais après.
#[test]
fn jouer_avec_suivi_donne_l_avancement_de_la_chauffe() {
    let installation = Installation::nouvelle("suivi-chauffe");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario("10-chauffe-chaude.txt")
    });
    ralentir(&installation, 10);
    let systeme = Systeme {
        config_par_defaut: Some(installation.config.clone()),
        relever: &relever_sans_processus,
        verrou_partie: &installation.verrou,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let options = OptionsPartie {
        profil: PROFIL.to_owned(),
        quand_meme: true,
        ..OptionsPartie::default()
    };
    let (mut sortie, mut erreur, mut suivi) = (Vec::new(), Vec::new(), AvancementChauffe::default());
    let code = jouer_avec_suivi(&options, &systeme, &mut sortie, &mut erreur, &mut suivi);
    let partie = Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    };
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");

    let dites = avancement(&partie.sortie);
    assert_eq!(dites.len(), 4, "{tout}");
    let recus: Vec<&str> = suivi.0.iter().map(|(texte, _, _)| texte.as_str()).collect();
    let mut attendus = vec!["partie_lancee"];
    attendus.extend(&dites);
    attendus.push("partie_terminee 0");
    assert_eq!(recus, attendus, "{tout}");
    let chauffe = &suivi.0[1..=dites.len()];
    assert!(
        chauffe.iter().all(|(_, annoncee, _)| *annoncee == Some(83_521)),
        "{chauffe:?}"
    );
    // À l'annonce, aucun compte n'est encore lu ; ensuite, les restants sont ceux de la ligne dite.
    assert_eq!(chauffe[0].2, None, "{chauffe:?}");
    assert_eq!(chauffe[1].2, Some(21_611), "{chauffe:?}");
    assert_eq!(chauffe[2].2, Some(1_272), "{chauffe:?}");
}

#[test]
fn plantage_donne_le_code_4_et_son_diagnostic() {
    let installation = Installation::nouvelle("plantage");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("04-plantage-acces-memoire.txt"));

    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_PARTIE_EN_ERREUR, "{tout}");
    assert!(
        execution
            .sortie
            .contains("Partie terminée — code de sortie 0xC0000005."),
        "{tout}"
    );
    assert!(
        execution.sortie.contains("violation d'accès mémoire (0xC0000005)"),
        "{tout}"
    );
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(jlvi_log.contains("code 0xC0000005"), "{jlvi_log}");
}

#[test]
fn ecriture_dans_le_jeu_donne_le_code_5_et_nomme_les_fichiers() {
    let installation = Installation::nouvelle("ecriture");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("06-ecriture-dossier-jeu.txt"));

    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_DOSSIERS_MODIFIES, "{tout}");
    assert!(
        execution
            .sortie
            .contains("[Alerte] Le dossier du jeu a changé pendant la partie\u{a0}: "),
        "{tout}"
    );
    assert!(execution.sortie.contains("MicrosoftGame.config (modifié)"), "{tout}");
    assert!(execution.sortie.contains("jlvi-faux-intrus.dll (ajouté)"), "{tout}");
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains("Le dossier du jeu a changé pendant la partie"),
        "{jlvi_log}"
    );
}

#[test]
fn shaders_non_prets_refuses_sauf_avec_jouer_quand_meme() {
    let installation = Installation::nouvelle("quand-meme");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });

    // Sans l'option : refus des seuls shaders, rien n'est lancé, et l'option est proposée.
    let refus = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = refus.tout();
    assert_eq!(refus.code, CODE_REFUS, "{tout}");
    assert!(refus.sortie.contains("[Refus] Shaders non prêts"), "{tout}");
    assert!(refus.sortie.contains("--jouer-quand-meme"), "{tout}");
    assert!(
        refus.erreur.contains("Jouer est refusé\u{a0}: rien n'a été lancé."),
        "{tout}"
    );
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");
    assert!(!installation.racine.join("copies-de-securite").exists(), "{tout}");
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains(&format!("Refus pour {PROFIL}\u{a0}: Shaders non prêts")),
        "{jlvi_log}"
    );

    // Avec l'option : la partie est jouée, et son bilan marqué « shaders non prêts ».
    let partie = lancer(&installation, &["jouer", "--profil", PROFIL, "--jouer-quand-meme"]);
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    assert!(
        partie.sortie.contains("Les shaders ne sont pas prêts (0 sur 10)."),
        "{tout}"
    );
    assert!(
        partie.sortie.contains("Partie lancée avec des shaders non prêts"),
        "{tout}"
    );
    assert!(partie.sortie.contains("Shaders non prêts au lancement"), "{tout}");
    let historique = installation.lire("journaux\\parties.csv");
    let derniere = historique.lines().last().unwrap_or_default();
    assert!(derniere.ends_with(",leger,non"), "{historique}");
}

#[test]
fn jouer_quand_meme_ne_passe_pas_les_autres_refus() {
    let installation = Installation::nouvelle("autres-refus");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        sha256: Some("ab".repeat(32)),
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let execution = lancer(&installation, &["jouer", "--profil", PROFIL, "--jouer-quand-meme"]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(
        execution
            .sortie
            .contains(&format!("n'est pas celui enregistré pour {PROFIL}")),
        "{tout}"
    );
    assert!(
        execution
            .sortie
            .contains("L'option --jouer-quand-meme ne passe que le refus des shaders"),
        "{tout}"
    );
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");
}

#[test]
fn memoire_video_depassee_refusee_sauf_avec_sa_confirmation() {
    let installation = Installation::nouvelle("memoire-video");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    // Le profil de test vise la console Series S (6 200 Mo) ; une carte de 4 Go en permet 3 481.
    let carte_4_go = Some(4 * 1024);

    // Sans l'option : refus, rien n'est lancé, et l'option est proposée.
    let essai = lancer_avec_memoire_video(&installation, &["essai", "--profil", PROFIL], carte_4_go);
    let tout = essai.tout();
    assert_eq!(essai.code, CODE_REFUS, "{tout}");
    assert!(
        essai.sortie.contains(
            "[Refus] Refus\u{a0}: le profil vise 6\u{a0}200\u{a0}Mo de mémoire vidéo (console Series S), soit \
             151\u{a0}% des 4\u{a0}096\u{a0}Mo de la carte\u{a0}; garde-le sous 3\u{a0}481\u{a0}Mo (85\u{a0}%)."
        ),
        "{tout}"
    );
    assert!(
        essai.sortie.contains("console Series S et budget de flux 3977"),
        "{tout}"
    );
    assert!(
        essai.sortie.contains("relance avec --memoire-video-quand-meme"),
        "{tout}"
    );

    // « Jouer quand même » (shaders) ne la passe pas.
    let shaders = lancer_avec_memoire_video(
        &installation,
        &["jouer", "--profil", PROFIL, "--jouer-quand-meme"],
        carte_4_go,
    );
    let tout = shaders.tout();
    assert_eq!(shaders.code, CODE_REFUS, "{tout}");
    assert!(
        shaders
            .sortie
            .contains("L'option --jouer-quand-meme ne passe que le refus des shaders"),
        "{tout}"
    );
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");

    // Avec sa propre option : la partie est jouée, sans que son bilan soit marqué « shaders non prêts ».
    let partie = lancer_avec_memoire_video(
        &installation,
        &["jouer", "--profil", PROFIL, "--memoire-video-quand-meme"],
        carte_4_go,
    );
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    assert!(
        partie
            .sortie
            .contains("La cible de mémoire vidéo dépasse 85\u{a0}% de la carte"),
        "{tout}"
    );
    assert!(!partie.sortie.contains("shaders non prêts"), "{tout}");
    assert_eq!(installation.journaux_de_partie().len(), 1, "{tout}");
}

#[test]
fn diagnostic_du_profil_relit_le_tas_de_shaders_dans_sa_derniere_partie() {
    let installation = Installation::nouvelle("tas-shaders");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let ligne_tas = |sortie: &str| -> String {
        sortie
            .lines()
            .find(|ligne| ligne.contains("Tas de shaders NVIDIA"))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };

    // Aucune partie jouée : il le dit simplement.
    let sans_partie = lancer(&installation, &["diagnostic", "--profil", PROFIL]);
    assert_eq!(sans_partie.code, CODE_SUCCES, "{}", sans_partie.tout());
    assert_eq!(
        ligne_tas(&sans_partie.sortie),
        "Tas de shaders NVIDIA\u{a0}: aucune partie jouée avec ce profil\u{a0}: rien à relire",
        "{}",
        sans_partie.tout()
    );

    // Un journal inventé où la couche n'a pas pu l'écrire, faute de droits : la ligne, pour le nom de l'exe du
    // paquet, et la marche à suivre de la famille larp, à faire soi-même.
    fs::create_dir_all(installation.journaux()).unwrap();
    fs::write(
        installation.journaux().join("TEST-20261211-210405.log"),
        "[jlvi:debut] 2026-12-11T21:04:05Z\n\
         2026-12-11T21:04:06.000000Z  WARN larp_gpu::pilote: NVIDIA driver profile: the shader heap setting is \
         not set, and writing it needs administrator rights: run it as administrator once\n",
    )
    .unwrap();
    let diagnostic = lancer(&installation, &["diagnostic", "--profil", PROFIL]);
    let tout = diagnostic.tout();
    assert_eq!(diagnostic.code, CODE_SUCCES, "{tout}");
    assert_eq!(
        ligne_tas(&diagnostic.sortie),
        "Tas de shaders NVIDIA\u{a0}: non réglé\u{a0}: l'écrire demande les droits d'administrateur · pour \
         couche-factice.exe, d'après TEST-20261211-210405.log",
        "{tout}"
    );
    assert!(diagnostic.sortie.contains("Marche à suivre\u{a0}: "), "{tout}");
    let commande = lancement::commande_tas_shaders_larp(&installation.paquet.join(EXE_DU_PAQUET));
    assert!(diagnostic.sortie.contains(&commande), "{tout}");
}

#[test]
fn memoire_video_inconnue_avertit_sans_refuser() {
    let installation = Installation::nouvelle("memoire-video-inconnue");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let essai = lancer_avec_memoire_video(&installation, &["essai", "--profil", PROFIL], None);
    let tout = essai.tout();
    assert_eq!(essai.code, CODE_SUCCES, "{tout}");
    assert!(
        essai
            .sortie
            .contains("[Avertissement] Mémoire vidéo de la carte inconnue\u{a0}: la cible de 6\u{a0}200\u{a0}Mo"),
        "{tout}"
    );
    // Avec la carte de 8 Go du relevé de ces tests : permis.
    let essai = lancer(&installation, &["essai", "--profil", PROFIL]);
    assert!(
        essai
            .sortie
            .contains("[OK] mémoire vidéo\u{a0}: 6\u{a0}200\u{a0}Mo visés sur 8\u{a0}192\u{a0}Mo (console Series S)"),
        "{}",
        essai.tout()
    );
}

#[test]
fn copie_absente_refusee_avec_le_conseil_d_import() {
    let installation = Installation::nouvelle("sans-copie");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let execution = lancer(&installation, &["essai", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(
        execution.sortie.contains("[Refus] Refus\u{a0}: le dossier de données "),
        "{tout}"
    );
    assert!(
        execution
            .sortie
            .contains("jlvi-launcher.exe importer-sauvegardes --profil TEST"),
        "{tout}"
    );
    assert!(
        execution.sortie.contains("Un vrai lancement s'arrêterait ici"),
        "{tout}"
    );
    // Un essai n'écrit rien, pas même jlvi.log.
    assert!(!installation.journaux().exists(), "{tout}");
}

#[test]
fn copie_hors_de_la_racine_jouee_sans_instantane() {
    let installation = Installation::nouvelle("hors-racine");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    // Comme un paquet dont la copie des sauvegardes est ailleurs : un chemin complet, hors de la racine de JLVI.
    let copie = installation.dossier.join("copie-hors-racine");
    fs::create_dir_all(copie.join("7952987A")).unwrap();
    let profil = installation.racine.join("profils").join("test.json");
    let texte = fs::read_to_string(&profil).unwrap().replace(
        "\"{racine}\\\\donnees\\\\{nom}\"",
        &commun::json(&copie.display().to_string()),
    );
    fs::write(&profil, texte).unwrap();

    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    assert!(
        execution
            .sortie
            .contains("Pas d'instantané avant la partie\u{a0}: la copie "),
        "{tout}"
    );
    assert!(!installation.racine.join("copies-de-securite").exists(), "{tout}");
    assert!(
        execution.sortie.contains("Vraies images par seconde\u{a0}: 29,02"),
        "{tout}"
    );
}

#[test]
fn essai_montre_ce_qui_serait_lance_sans_rien_lancer() {
    let installation = Installation::nouvelle("essai");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let execution = lancer(&installation, &["jouer", "--profil", PROFIL, "--essai"]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    let sortie = &execution.sortie;
    assert!(sortie.starts_with("Essai à blanc — rien ne sera lancé\n"), "{tout}");
    assert!(sortie.contains("  LARP_FRAME_RATE=30\n"), "{tout}");
    assert!(sortie.contains("  LARP_NO_MODS=1 (ajout de JLVI)\n"), "{tout}");
    assert!(sortie.contains("Ligne de commande\u{a0}: "), "{tout}");
    assert!(
        sortie.contains("run ") && sortie.contains("game_scarlett_master.exe --execute --console series-s"),
        "{tout}"
    );
    assert!(sortie.contains("Journal prévu\u{a0}: "), "{tout}");
    assert!(sortie.ends_with("Essai à blanc\u{a0}: rien n'a été lancé.\n"), "{tout}");
    assert!(!installation.journaux().exists(), "{tout}");
    assert!(!installation.racine.join("copies-de-securite").exists(), "{tout}");
    assert!(!installation.racine.join("empreintes.json").exists(), "{tout}");
}

/// `LARP_WEATHER_FIX=1` (correctif de la météo, retiré par MiniXS après des pertes de la carte graphique) : `essai`
/// l'avertit, sans rien lancer ; à 0, ou en mode sans échec (qui retire le code tiers), aucun avertissement.
#[test]
fn essai_avertit_quand_le_correctif_de_la_meteo_est_allume() {
    let installation = Installation::nouvelle("meteo");
    installation.creer_copie();
    let avertissement = "Attention\u{a0}: LARP_WEATHER_FIX=1 allume le correctif de la météo.";
    let avec = |valeur: &str| ReglagesProfil {
        variables: vec![("LARP_WEATHER_FIX".to_owned(), valeur.to_owned())],
        code_tiers: true,
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    };
    installation.ecrire_profil(&avec("1"));
    let essai = lancer(&installation, &["essai", "--profil", PROFIL]);
    let tout = essai.tout();
    assert_eq!(essai.code, CODE_SUCCES, "{tout}");
    assert!(essai.sortie.contains(avertissement), "{tout}");
    assert!(essai.sortie.contains("perte de la carte graphique"), "{tout}");
    let sans_echec = lancer(&installation, &["essai", "--profil", PROFIL, "--sans-echec"]);
    assert!(!sans_echec.sortie.contains(avertissement), "{}", sans_echec.tout());
    installation.ecrire_profil(&avec("0"));
    let eteint = lancer(&installation, &["essai", "--profil", PROFIL]);
    assert_eq!(eteint.code, CODE_SUCCES, "{}", eteint.tout());
    assert!(!eteint.sortie.contains("LARP_WEATHER_FIX=1"), "{}", eteint.tout());
    assert!(installation.journaux_de_partie().is_empty());
}

#[test]
fn mode_sans_echec_prudent_sans_toucher_au_profil_ni_a_parties_csv() {
    let installation = Installation::nouvelle("sans-echec");
    installation.creer_copie();
    let mut reglages = ReglagesProfil::scenario("03-partie-3-minutes.txt");
    reglages.variables = vec![
        ("LARP_FRAME_GENERATION".to_owned(), "2x".to_owned()),
        ("LARP_CORES".to_owned(), "fast".to_owned()),
    ];
    installation.ecrire_profil(&reglages);
    let fichier_profil = installation.racine.join("profils").join("test.json");
    let profil_avant = fs::read(&fichier_profil).unwrap();

    // L'essai à blanc montre ce qui serait lancé, sans rien lancer ni écrire.
    let essai = lancer(&installation, &["essai", "--profil", "test", "--sans-echec"]);
    let tout = essai.tout();
    assert_eq!(essai.code, CODE_SUCCES, "{tout}");
    assert!(
        essai
            .sortie
            .contains("Mode sans échec\u{a0}: réglages les plus prudents"),
        "{tout}"
    );
    assert!(essai.sortie.contains("LARP_RT=off"), "{tout}");
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");

    let execution = lancer(&installation, &["jouer", "--profil", "test", "--sans-echec"]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    let sortie = &execution.sortie;
    assert!(
        sortie.contains("Mode sans échec\u{a0}: réglages les plus prudents"),
        "{tout}"
    );
    assert!(
        sortie.contains("Retirées du profil pour cette partie\u{a0}: LARP_CORES."),
        "{tout}"
    );

    // Journal : l'en-tête dit le mode, et les variables posées sont les prudentes.
    let journaux = installation.journaux_de_partie();
    assert_eq!(journaux.len(), 1, "{tout}");
    let journal = fs::read_to_string(&journaux[0]).unwrap();
    assert!(
        journal.contains("[jlvi] Mode sans échec (profil inchangé)"),
        "{journal}"
    );
    for variable in [
        "LARP_FRAME_GENERATION=off",
        "LARP_RT=off",
        "LARP_DISPLAY_MODE=windowed",
        "LARP_NO_MODS=1",
        "LARP_ULTRAWIDE=0",
    ] {
        assert!(
            journal.contains(&format!("[jlvi]   {variable}")),
            "{variable}\n{journal}"
        );
    }
    assert!(!journal.contains("LARP_CORES"), "{journal}");
    assert!(!journal.contains("LARP_FRAME_GENERATION=2x"), "{journal}");

    // Le bilan est dit, mais la partie n'entre pas dans parties.csv ; le profil n'a pas changé.
    assert!(sortie.contains("Vraies images par seconde\u{a0}: 29,02"), "{tout}");
    assert!(
        sortie.contains("Partie en mode sans échec\u{a0}: son bilan n'entre pas dans "),
        "{tout}"
    );
    assert!(installation.lire("journaux\\parties.csv").is_empty(), "{tout}");
    assert_eq!(fs::read(&fichier_profil).unwrap(), profil_avant);

    // Une partie normale ensuite garde les réglages du profil et entre dans parties.csv.
    let normale = lancer(&installation, &["jouer", "--profil", "test"]);
    assert_eq!(normale.code, CODE_SUCCES, "{}", normale.tout());
    assert!(!normale.sortie.contains("Mode sans échec"), "{}", normale.tout());
    assert_eq!(installation.lire("journaux\\parties.csv").lines().count(), 2);
}

#[test]
fn copie_d_une_autre_famille_refusee_avant_le_lancement() {
    let installation = Installation::nouvelle("famille");
    installation.creer_copie();
    fs::write(installation.copie().join(".jlvi-famille"), "vodka\n").unwrap();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(execution.erreur.contains("famille vodka"), "{tout}");
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");
}

#[test]
fn les_instantanes_les_plus_anciens_sont_retires() {
    let installation = Installation::nouvelle("instantanes");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    // Des instantanés anciens et marqués, comme ceux que JLVI prend : 20 gardés, le plus ancien retiré.
    let instantanes = installation.racine.join("copies-de-securite");
    for jour in 1..=INSTANTANES_GARDES {
        let dossier = instantanes.join(format!("{PROFIL}-202601{jour:02}-120000"));
        fs::create_dir_all(dossier.join("7952987A")).unwrap();
        fs::write(
            dossier.join(".jlvi-copie"),
            format!("{PROFIL}\n202601{jour:02}-120000\n"),
        )
        .unwrap();
    }
    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    assert!(
        execution
            .sortie
            .contains("Anciens instantanés retirés de copies-de-securite\u{a0}: 1."),
        "{tout}"
    );
    let restants = fs::read_dir(&instantanes).unwrap().count();
    assert_eq!(restants, INSTANTANES_GARDES, "{tout}");
    assert!(
        !instantanes.join(format!("{PROFIL}-20260101-120000")).exists(),
        "{tout}"
    );
}

#[test]
fn chauffe_guidee_partie_froide_puis_chaude_memoire_garde_puis_caduque() {
    let installation = Installation::nouvelle("chauffe");
    installation.creer_copie();
    let memoire = installation.racine.join(FICHIER_MEMOIRE);
    let sha_abrege = installation.sha[..16].to_owned();
    let profil_avec = |scenario: &str| ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario(scenario)
    };

    // 1. Partie froide, fermée avant la fin de la file : l'avancement est dit (une ligne au plus toutes les 5 s de
    //    journal, le compte de 3,9 s après l'annonce est tu), jamais « Shaders prêts », et rien n'est mémorisé.
    installation.ecrire_profil(&profil_avec("09-chauffe-froide-inachevee.txt"));
    let (partie, _) = lancer_avec_pilote(
        &installation,
        &["jouer", "--profil", PROFIL, "--jouer-quand-meme"],
        Some(PILOTE),
    );
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    let attendu: Vec<String> = [
        "83 521", "82 576", "82 160", "81 894", "81 707", "81 467", "79 560", "26 425", "21 543", "13 510", "6 338",
    ]
    .iter()
    .map(|n| restants(n))
    .collect();
    assert_eq!(avancement(&partie.sortie), attendu, "{tout}");
    let lancee = partie.sortie.find("Jeu lancé (processus ").expect("lancement");
    let premiere = partie.sortie.find(&attendu[0]).expect("avancement");
    let terminee = partie.sortie.find("Partie terminée — code de sortie 0.").expect("fin");
    assert!(lancee < premiere && premiere < terminee, "{tout}");
    assert!(
        partie
            .sortie
            .contains("Shaders froids · en création\u{a0}: 81\u{a0}467 sur 83\u{a0}521 (98\u{a0}%), 30\u{a0}s après"),
        "{tout}"
    );
    assert!(
        partie
            .sortie
            .contains("Dernier compte, 56\u{a0}s après l'annonce · en création\u{a0}: 6\u{a0}338 sur 83\u{a0}521."),
        "{tout}"
    );
    assert!(
        partie
            .sortie
            .contains("Chauffe non mémorisée\u{a0}: les pipelines à refaire"),
        "{tout}"
    );
    assert!(!memoire.exists(), "{tout}");

    // 2. Toujours rien de prêt : la garde refuse, et preparer-shaders le dit honnêtement (code 3).
    let (essai, _) = lancer_avec_pilote(&installation, &["essai", "--profil", PROFIL], Some(PILOTE));
    assert_eq!(essai.code, CODE_REFUS, "{}", essai.tout());
    assert!(
        essai
            .sortie
            .contains("[Refus] Shaders non prêts\u{a0}: 0 pipelines sur 10."),
        "{}",
        essai.tout()
    );
    assert!(
        essai.sortie.contains("ce jeu ne se prépare pas hors partie"),
        "{}",
        essai.tout()
    );
    let (preparer, _) = lancer_avec_pilote(&installation, &["preparer-shaders", "--profil", PROFIL], Some(PILOTE));
    let tout = preparer.tout();
    assert_eq!(preparer.code, CODE_REFUS, "{tout}");
    assert!(
        preparer.sortie.starts_with("Préparation des shaders — TEST\n"),
        "{tout}"
    );
    assert!(
        preparer
            .sortie
            .contains("Ce jeu ne permet pas de préparer les shaders hors partie\u{a0}: ses archives sont des RPF"),
        "{tout}"
    );
    assert!(
        preparer.sortie.contains(&format!(
            "Aucune chauffe mémorisée pour cet exe (SHA-256 {sha_abrege})."
        )),
        "{tout}"
    );
    assert!(
        preparer
            .sortie
            .contains("jlvi-launcher.exe jouer --profil TEST --jouer-quand-meme"),
        "{tout}"
    );
    assert!(preparer.erreur.contains("rien n'a été lancé ni écrit"), "{tout}");
    assert!(!memoire.exists(), "{tout}");

    // 3. Partie chaude, rejouée 10 fois plus vite seulement : les lignes d'avancement sont dites pendant la partie,
    //    « Shaders prêts » une seule fois, et le paquet est mémorisé chaud pour ce pilote.
    installation.ecrire_profil(&profil_avec("10-chauffe-chaude.txt"));
    ralentir(&installation, 10);
    let (partie, pendant) = lancer_avec_pilote(
        &installation,
        &["jouer", "--profil", PROFIL, "--jouer-quand-meme"],
        Some(PILOTE),
    );
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    assert_eq!(
        avancement(&partie.sortie),
        [
            restants("83 521"),
            restants("21 611"),
            restants("1 272"),
            "Shaders prêts\u{a0}: les 83\u{a0}521 pipelines à refaire sont faits, 16\u{a0}s après leur annonce."
                .to_owned(),
        ],
        "{tout}"
    );
    assert_eq!(pendant, [true; 4], "lignes dites après la fin du jeu\n{tout}");
    assert!(
        partie.sortie.contains(
            "Shaders chauds · en création\u{a0}: 0 sur 83\u{a0}521 (0\u{a0}%), 34\u{a0}s après l'annonce des pipelines à \
             refaire. Tous les pipelines à refaire étaient faits 18\u{a0}s après leur annonce."
        ),
        "{tout}"
    );
    assert!(
        partie.sortie.contains(&format!(
            "Paquet mémorisé chaud pour le pilote {PILOTE} ({})\u{a0}: la garde des shaders",
            memoire.display()
        )),
        "{tout}"
    );
    let lue = MemoireChauffe::charger(&memoire).expect("mémoire de la chauffe");
    assert_eq!(lue.paquets.len(), 1, "{lue:?}");
    let paquet = &lue.paquets[0];
    assert_eq!(paquet.sha256, installation.sha);
    assert_eq!(paquet.pilote_nvidia, PILOTE);
    assert_eq!(paquet.profil, PROFIL);
    assert_eq!(paquet.verdict, "chaud");
    assert_eq!(paquet.file_annoncee, 83_521);
    assert!(
        paquet.journal.starts_with("TEST-") && paquet.journal.ends_with(".log"),
        "{paquet:?}"
    );
    assert!(paquet.exe.ends_with(EXE_DU_PAQUET), "{paquet:?}");
    let restes: Vec<_> = fs::read_dir(&installation.racine)
        .unwrap()
        .map(|entree| entree.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|nom| nom.ends_with(".tmp"))
        .collect();
    assert!(restes.is_empty(), "écriture atomique : {restes:?}");
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains(&format!(
            "Paquet de {PROFIL} mémorisé chaud pour le pilote {PILOTE} (SHA-256 {sha_abrege})"
        )),
        "{jlvi_log}"
    );

    // 4. La garde passe ensuite sans --jouer-quand-meme, et parties.csv marque les shaders prêts.
    let (essai, _) = lancer_avec_pilote(&installation, &["essai", "--profil", PROFIL], Some(PILOTE));
    let tout = essai.tout();
    assert_eq!(essai.code, CODE_SUCCES, "{tout}");
    assert!(
        essai.sortie.contains(&format!(
            "[OK] shaders chauds\u{a0}: paquet mémorisé chaud pour le pilote {PILOTE} (partie du "
        )),
        "{tout}"
    );
    let (preparer, _) = lancer_avec_pilote(&installation, &["preparer-shaders", "--profil", PROFIL], Some(PILOTE));
    let tout = preparer.tout();
    assert_eq!(preparer.code, CODE_SUCCES, "{tout}");
    assert!(
        preparer.sortie.contains(&format!(
            "Paquet mémorisé chaud pour le pilote {PILOTE} après la partie du "
        )),
        "{tout}"
    );
    assert!(preparer.sortie.contains("Rien à préparer"), "{tout}");
    installation.ecrire_profil(&profil_avec("03-partie-3-minutes.txt"));
    let (partie, _) = lancer_avec_pilote(&installation, &["jouer", "--profil", PROFIL], Some(PILOTE));
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    assert!(!partie.sortie.contains("[Refus]"), "{tout}");
    let historique = installation.lire("journaux\\parties.csv");
    let derniere = historique.lines().last().unwrap_or_default();
    assert!(
        derniere.ends_with(&format!(",{PROFIL},{},leger,oui", installation.sha)),
        "{historique}"
    );

    // 5. Un autre pilote rend la mémoire caduque ; un pilote illisible aussi.
    let (essai, _) = lancer_avec_pilote(&installation, &["essai", "--profil", PROFIL], Some("590.12"));
    let tout = essai.tout();
    assert_eq!(essai.code, CODE_REFUS, "{tout}");
    assert!(
        essai.sortie.contains(&format!(
            "Chauffe mémorisée pour le pilote {PILOTE}, mais le pilote est maintenant 590.12\u{a0}: elle ne vaut plus"
        )),
        "{tout}"
    );
    let (essai, _) = lancer_avec_pilote(&installation, &["essai", "--profil", PROFIL], None);
    assert_eq!(essai.code, CODE_REFUS, "{}", essai.tout());
    assert!(
        essai.sortie.contains("la version du pilote NVIDIA ne se lit pas"),
        "{}",
        essai.tout()
    );

    // 6. Un nouvel exe (paquet mis à jour, puis enregistré de nouveau) rend la mémoire caduque.
    let exe = installation.paquet.join(EXE_DU_PAQUET);
    let mut octets = fs::read(&exe).unwrap();
    octets.extend_from_slice(b"nouvelle version du paquet");
    fs::write(&exe, &octets).unwrap();
    let nouveau = empreintes::empreinte_fichier(&exe).unwrap().complete();
    assert_ne!(nouveau, installation.sha);
    installation.ecrire_profil(&ReglagesProfil {
        sha256: Some(nouveau),
        ..profil_avec("10-chauffe-chaude.txt")
    });
    let (essai, _) = lancer_avec_pilote(&installation, &["essai", "--profil", PROFIL], Some(PILOTE));
    let tout = essai.tout();
    assert_eq!(essai.code, CODE_REFUS, "{tout}");
    assert!(essai.sortie.contains("[OK] exe du paquet conforme"), "{tout}");
    assert!(
        essai.sortie.contains(&format!(
            "pour un autre exe (SHA-256 {sha_abrege})\u{a0}: l'exe du paquet a changé"
        )),
        "{tout}"
    );
    let (preparer, _) = lancer_avec_pilote(&installation, &["preparer-shaders", "--profil", PROFIL], Some(PILOTE));
    assert_eq!(preparer.code, CODE_REFUS, "{}", preparer.tout());
    assert!(
        preparer.sortie.contains("l'exe du paquet a changé"),
        "{}",
        preparer.tout()
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Dossiers où le lanceur écrit (revue de sécurité, points M1 et M2)
// ---------------------------------------------------------------------------------------------------------------

/// Comme [`lancer`], avec `config` pour réglages au lieu de ceux de l'installation.
fn lancer_avec_config(arguments: &[&str], config: &Path) -> Execution {
    let verrou = commun::verrou_unique();
    let systeme = Systeme {
        config_par_defaut: None,
        relever: &relever_sans_processus,
        verrou_partie: &verrou,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let mut liste: Vec<String> = arguments.iter().map(|argument| (*argument).to_owned()).collect();
    liste.push("--config".to_owned());
    liste.push(config.display().to_string());
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = executer(&liste, &systeme, &mut sortie, &mut erreur);
    Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    }
}

/// Revue M1 : une racine placée dans le dossier du jeu est refusée avant toute écriture. Pas même le refus n'est noté
/// dans `journaux\jlvi.log` : rien n'est écrit dans le jeu, pour `jouer` comme pour `essai`.
#[test]
fn racine_dans_le_dossier_du_jeu_refusee_sans_rien_ecrire() {
    let installation = Installation::nouvelle("racine-dans-le-jeu");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let racine = installation.jeu.join("JLVI");
    fs::create_dir_all(racine.join("profils")).unwrap();
    fs::copy(
        installation.racine.join("profils").join("test.json"),
        racine.join("profils").join("test.json"),
    )
    .unwrap();
    let config = racine.join("jlvi.json");
    let drapeau = installation.dossier.join("aucune-serie-du-banc.flag");
    fs::write(
        &config,
        format!(
            "{{ \"format\": 1, \"racine\": {}, \"drapeau_banc\": {} }}\n",
            commun::json(&racine.display().to_string()),
            commun::json(&drapeau.display().to_string())
        ),
    )
    .unwrap();
    let avant = commun::etat_arborescence(&installation.jeu);
    for commande in [["jouer", "--profil", PROFIL], ["essai", "--profil", PROFIL]] {
        let execution = lancer_avec_config(&commande, &config);
        let tout = execution.tout();
        assert_eq!(execution.code, CODE_REFUS, "{tout}");
        assert!(
            execution.erreur.contains("la racine de JLVI ne peut pas être"),
            "{tout}"
        );
        assert!(execution.erreur.contains("dossier du jeu"), "{tout}");
    }
    assert!(
        !racine.join("journaux").exists(),
        "journaux écrits dans le dossier du jeu"
    );
    assert_eq!(
        commun::etat_arborescence(&installation.jeu),
        avant,
        "rien n'a été écrit dans le dossier du jeu"
    );
}

/// Revue M1 : `journaux`, `copies-de-securite` ou `surveillance` remplacé par une jonction vers le dossier du jeu ou
/// vers les vraies sauvegardes : refus avant toute écriture, le jeu n'est pas lancé et la cible reste intacte.
#[test]
fn jonction_sous_la_racine_refusee_avant_toute_ecriture() {
    for (sous_dossier, vers_le_jeu) in [
        ("copies-de-securite", false),
        ("journaux", true),
        ("surveillance", true),
    ] {
        let installation = Installation::nouvelle("jonction-sous-la-racine");
        installation.creer_copie();
        installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
        let cible = if vers_le_jeu {
            installation.jeu.clone()
        } else {
            installation.source.clone()
        };
        let lien = installation.racine.join(sous_dossier);
        commun::jonction::creer(&lien, &cible).unwrap();
        let avant = commun::etat_arborescence(&cible);

        let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
        let tout = execution.tout();
        assert_eq!(execution.code, CODE_REFUS, "{sous_dossier} : {tout}");
        assert!(execution.erreur.contains("jonction"), "{sous_dossier} : {tout}");
        assert!(
            execution.erreur.contains(&lien.display().to_string()),
            "{sous_dossier} : {tout}"
        );
        assert!(!execution.sortie.contains("Jeu lancé"), "{sous_dossier} : {tout}");
        assert_eq!(
            commun::etat_arborescence(&cible),
            avant,
            "{sous_dossier} : rien n'a été écrit à travers la jonction"
        );
    }
}

/// Revue M2 : `importer-sauvegardes` refuse quand le dossier du jeu ne se lit pas (profil sans champ `jeu`, paquet
/// sans `game-dir.txt`), comme la garde des sauvegardes. Sans ce refus, le jeu sortait des dossiers protégés, et une
/// copie placée dans le jeu était acceptée.
#[test]
fn import_refuse_si_le_dossier_du_jeu_ne_se_lit_pas() {
    let installation = Installation::nouvelle("import-jeu-illisible");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let fichier = installation.racine.join("profils").join("test.json");
    let texte = fs::read_to_string(&fichier).unwrap();
    let ligne_jeu = format!(
        "  \"jeu\": {},\n",
        commun::json(&installation.jeu.display().to_string())
    );
    let ligne_donnees = r#""donnees": "{racine}\\donnees\\{nom}""#;
    assert!(texte.contains(&ligne_jeu) && texte.contains(ligne_donnees), "{texte}");
    let copie_dans_le_jeu = installation.jeu.join("copie-jlvi");
    let texte = texte.replace(&ligne_jeu, "").replace(
        ligne_donnees,
        &format!(
            "\"donnees\": {}",
            commun::json(&copie_dans_le_jeu.display().to_string())
        ),
    );
    fs::write(&fichier, texte).unwrap();
    assert!(!installation.paquet.join("game-dir.txt").exists());
    let avant = commun::etat_arborescence(&installation.jeu);

    let execution = lancer(&installation, &["importer-sauvegardes", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(execution.erreur.contains("game-dir.txt"), "{tout}");
    assert!(
        !copie_dans_le_jeu.exists(),
        "copie écrite dans le dossier du jeu : {tout}"
    );
    assert_eq!(commun::etat_arborescence(&installation.jeu), avant, "{tout}");
    assert!(!installation.journaux().exists(), "{tout}");
}
