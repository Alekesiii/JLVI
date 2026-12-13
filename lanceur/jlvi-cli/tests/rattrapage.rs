//! Parties restées sans bilan (console fermée pendant la partie) et copie des sauvegardes faite avant JLVI, de bout
//! en bout par `jlvi_cli::executer`, dans une installation temporaire de `%TEMP%` (`commun::Installation`) avec le
//! faux paquet. Aucun test ne lance le vrai jeu ni ne lit de vraies sauvegardes.
//!
//! Comme dans `partie.rs`, le relevé de l'état du PC est le vrai, sans la liste des processus.

mod commun;

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use commun::{Installation, PROFIL, ReglagesProfil};
use jlvi_cli::{CODE_ERREUR, CODE_REFUS, CODE_SUCCES, Systeme, executer};
use jlvi_core::chauffe::{FICHIER_MEMOIRE, MemoireChauffe};
use jlvi_core::config::Config;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::{self, EtatPc};
use jlvi_core::profils::Profil;
use jlvi_core::textes::{texte, texte_avec};

/// Relevé réel de l'état du PC, sans les processus qui tournent, avec une carte de 8 Go : la carte graphique du PC
/// de test ne doit rien décider.
fn relever_sans_processus(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let mut etat = gardes::relever(profil, config, empreintes);
    etat.processus = Some(Vec::new());
    etat.memoire_video_mo = Some(8 * 1024);
    etat
}

struct Execution {
    code: u8,
    sortie: String,
    erreur: String,
}

impl Execution {
    fn tout(&self) -> String {
        format!(
            "code {}\n--- sortie ---\n{}\n--- erreur ---\n{}",
            self.code, self.sortie, self.erreur
        )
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

fn historique(installation: &Installation) -> PathBuf {
    installation.journaux().join("parties.csv")
}

/// Version du pilote NVIDIA posée dans le relevé, comme dans `partie.rs` : la chauffe mémorisée ne dépend pas de la
/// carte du PC de test.
const PILOTE: &str = "581.57";

/// Comme [`lancer`], avec [`PILOTE`] pour version du pilote NVIDIA relevée, et la ligne de commande telle quelle
/// (sans `--config` ajouté à la fin).
fn lancer_avec_pilote(installation: &Installation, arguments: &[String]) -> Execution {
    let relever = |profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes| -> EtatPc {
        let mut etat = relever_sans_processus(profil, config, empreintes);
        etat.pilote_nvidia = Some(PILOTE.to_owned());
        etat
    };
    let systeme = Systeme {
        config_par_defaut: None,
        relever: &relever,
        verrou_partie: &installation.verrou,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = executer(arguments, &systeme, &mut sortie, &mut erreur);
    Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    }
}

/// `--config <racine de JLVI>` placé avant la commande : le dossier désigne son `jlvi.json`.
fn config_avant(installation: &Installation, commande: &[&str]) -> Vec<String> {
    let mut arguments = vec!["--config".to_owned(), installation.racine.display().to_string()];
    arguments.extend(commande.iter().map(|argument| (*argument).to_owned()));
    arguments
}

/// « Préparation des shaders : N restants sur 83 521… », avec les espaces insécables.
fn restants(n: &str) -> String {
    format!(
        "Préparation des shaders\u{a0}: {} restants sur 83\u{a0}521…",
        n.replace(' ', "\u{a0}")
    )
}

/// Le seul journal de partie apparu depuis `avant`.
fn nouveau_journal(installation: &Installation, avant: &[PathBuf]) -> PathBuf {
    let mut nouveaux: Vec<PathBuf> = installation
        .journaux_de_partie()
        .into_iter()
        .filter(|journal| !avant.contains(journal))
        .collect();
    assert_eq!(nouveaux.len(), 1, "{nouveaux:?}");
    nouveaux.remove(0)
}

/// Ce que laisse une console fermée pendant la partie : le journal s'arrête sur la dernière ligne du jeu, sans
/// diagnostic ni marque de fin.
fn couper_la_fin(journal: &Path) {
    let texte = fs::read_to_string(journal).unwrap();
    let mut lignes: Vec<&str> = texte.split_inclusive('\n').collect();
    assert!(
        lignes.last().is_some_and(|ligne| ligne.starts_with("[jlvi:fin] ")),
        "{texte}"
    );
    while lignes.last().is_some_and(|ligne| ligne.starts_with("[jlvi")) {
        lignes.pop();
    }
    assert!(lignes.len() > 20, "{texte}");
    fs::write(journal, lignes.concat()).unwrap();
}

/// En-tête complet d'un journal de partie du profil de test, comme `jouer` l'écrit (sans les variables).
fn entete_complet(installation: &Installation) -> Vec<String> {
    vec![
        texte_avec("journal.entete.profil", &[("profil", PROFIL)]),
        texte_avec(
            "journal.entete.paquet",
            &[("paquet", &installation.paquet.display().to_string())],
        ),
        texte_avec("journal.entete.empreinte", &[("sha_complet", &installation.sha)]),
        texte_avec("journal.entete.prereglage", &[("prereglage", "Léger")]),
        texte_avec("journal.entete.shaders_prets", &[("valeur", &texte("commun.non"))]),
    ]
}

/// Journal d'une partie finie sans bilan : marque de début, en-tête donné, puis les lignes du journal de bilan
/// `monde-stable.log` (29,92 vraies images/s), sans marque de fin.
fn partie_interrompue(installation: &Installation, nom: &str, entete: &[String]) -> PathBuf {
    partie_interrompue_de(installation, nom, entete, "monde-stable.log")
}

/// Comme [`partie_interrompue`], avec les lignes du journal de bilan `jeu` (`tests\donnees\bilan`).
fn partie_interrompue_de(installation: &Installation, nom: &str, entete: &[String], jeu: &str) -> PathBuf {
    let journaux = installation.journaux();
    fs::create_dir_all(&journaux).unwrap();
    let mut texte = String::from("[jlvi:debut] 2026-12-10T19:00:00Z\n");
    for ligne in entete {
        texte.push_str("[jlvi] ");
        texte.push_str(ligne);
        texte.push('\n');
    }
    let jeu = fs::read_to_string(commun::journal_de_bilan(jeu)).unwrap();
    texte.push_str(&jeu);
    if !texte.ends_with('\n') {
        texte.push('\n');
    }
    let chemin = journaux.join(nom);
    fs::write(&chemin, texte).unwrap();
    chemin
}

/// Tout ce que contient un dossier : chemin relatif, contenu (vide pour un dossier) et date de modification.
fn etat_dossier(dossier: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    fn parcourir(racine: &Path, dossier: &Path, etat: &mut Vec<(PathBuf, Vec<u8>, SystemTime)>) {
        for entree in fs::read_dir(dossier).unwrap() {
            let chemin = entree.unwrap().path();
            let meta = fs::symlink_metadata(&chemin).unwrap();
            let relatif = chemin.strip_prefix(racine).unwrap().to_path_buf();
            if meta.is_dir() {
                etat.push((relatif, Vec::new(), meta.modified().unwrap()));
                parcourir(racine, &chemin, etat);
            } else {
                etat.push((relatif, fs::read(&chemin).unwrap(), meta.modified().unwrap()));
            }
        }
    }
    let mut etat = Vec::new();
    parcourir(dossier, dossier, &mut etat);
    etat.sort_by(|a, b| a.0.cmp(&b.0));
    etat
}

#[test]
fn partie_interrompue_rattrapee_une_seule_fois() {
    let installation = Installation::nouvelle("rattrapage");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));

    // Une vraie partie avec le faux paquet, pour avoir son journal et la ligne que la fin normale écrit.
    let partie = lancer(&installation, &["jouer", "--profil", PROFIL]);
    assert_eq!(partie.code, CODE_SUCCES, "{}", partie.tout());
    let texte_historique = fs::read_to_string(historique(&installation)).unwrap();
    let lignes: Vec<&str> = texte_historique.lines().collect();
    assert_eq!(lignes.len(), 2, "{texte_historique}");
    let (entete_csv, ligne_normale) = (lignes[0].to_owned(), lignes[1].to_owned());
    let journal = installation.journaux_de_partie().remove(0);
    let nom = journal.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        fs::read_to_string(&journal)
            .unwrap()
            .contains("[jlvi] Shaders prêts au lancement\u{a0}: inconnu\n"),
        "l'en-tête donne les shaders prêts"
    );

    // Console fermée pendant la partie : ni fin notée, ni ligne dans parties.csv.
    couper_la_fin(&journal);
    fs::write(historique(&installation), format!("{entete_csv}\r\n")).unwrap();

    let premier = lancer(&installation, &["bilan", "--rattraper"]);
    let tout = premier.tout();
    assert_eq!(premier.code, CODE_SUCCES, "{tout}");
    assert!(premier.erreur.is_empty(), "{tout}");
    assert!(
        premier
            .sortie
            .contains(&format!(" sans bilan ({nom})\u{a0}: bilan fait maintenant.\n")),
        "{tout}"
    );
    assert!(
        premier.sortie.contains("Vraies images par seconde\u{a0}: 29,02"),
        "{tout}"
    );
    assert!(premier.sortie.contains("Ligne ajoutée à "), "{tout}");
    assert!(
        premier.sortie.ends_with("Parties sans bilan rattrapées\u{a0}: 1.\n"),
        "{tout}"
    );
    // La ligne rattrapée est exactement celle de la fin normale (profil, empreinte, préréglage, shaders lus dans
    // l'en-tête du journal).
    let apres = fs::read_to_string(historique(&installation)).unwrap();
    assert_eq!(apres, format!("{entete_csv}\r\n{ligne_normale}\r\n"));
    // Le journal est clos : note du rattrapage, puis marque de fin au code inconnu.
    let clos = fs::read(&journal).unwrap();
    let texte_clos = String::from_utf8_lossy(&clos);
    let fin: Vec<&str> = texte_clos.lines().rev().take(2).collect();
    assert!(fin[0].starts_with("[jlvi:fin] code=inconnu "), "{fin:?}");
    assert!(
        fin[1].ends_with(&format!("sans bilan ({nom})\u{a0}: bilan fait maintenant.")),
        "{fin:?}"
    );
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains(&format!("Bilan rattrapé pour {PROFIL}, journal {nom}")),
        "{jlvi_log}"
    );

    // Deuxième rattrapage de suite : rien à faire, aucune ligne en double, rien de réécrit.
    let second = lancer(&installation, &["bilan", "--rattraper"]);
    let tout = second.tout();
    assert_eq!(second.code, CODE_SUCCES, "{tout}");
    assert!(
        second.sortie.starts_with("Aucune partie sans bilan à rattraper dans "),
        "{tout}"
    );
    assert_eq!(fs::read_to_string(historique(&installation)).unwrap(), apres);
    assert_eq!(fs::read(&journal).unwrap(), clos);

    // Rattrapage arrêté entre l'ajout de la ligne et la clôture du journal : la ligne n'est pas refaite.
    couper_la_fin(&journal);
    let reprise = lancer(&installation, &["bilan", "--rattraper"]);
    let tout = reprise.tout();
    assert_eq!(reprise.code, CODE_SUCCES, "{tout}");
    assert!(
        reprise.sortie.contains(&format!(
            "{nom} a déjà sa ligne dans parties.csv\u{a0}: la partie est close sans nouvelle ligne."
        )),
        "{tout}"
    );
    assert_eq!(fs::read_to_string(historique(&installation)).unwrap(), apres);
    let texte_repris = fs::read_to_string(&journal).unwrap();
    assert!(
        texte_repris
            .lines()
            .last()
            .unwrap()
            .starts_with("[jlvi:fin] code=inconnu "),
        "{texte_repris}"
    );
}

#[test]
fn jouer_rattrape_d_abord_les_parties_sans_bilan() {
    let installation = Installation::nouvelle("rattrapage-jouer");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let nom = "TEST-20261210-200000.log";
    let journal = partie_interrompue(&installation, nom, &entete_complet(&installation));
    let avant = fs::read(&journal).unwrap();

    // Un essai n'écrit rien : pas de rattrapage.
    let essai = lancer(&installation, &["essai", "--profil", PROFIL]);
    assert_eq!(essai.code, CODE_SUCCES, "{}", essai.tout());
    assert!(!essai.sortie.contains("sans bilan"), "{}", essai.tout());
    assert_eq!(fs::read(&journal).unwrap(), avant);
    assert!(!historique(&installation).exists());

    let partie = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    let rattrapee = partie
        .sortie
        .find(&format!(
            "Partie du 10/12/2026 sans bilan ({nom})\u{a0}: bilan fait maintenant."
        ))
        .expect("partie rattrapée");
    let verifications = partie.sortie.find("Vérifications avant lancement").unwrap();
    assert!(rattrapee < verifications, "{tout}");
    assert!(
        partie.sortie.contains("Vraies images par seconde\u{a0}: 29,92"),
        "{tout}"
    );
    assert!(partie.sortie.contains("Shaders non prêts au lancement"), "{tout}");
    assert!(
        partie.sortie.contains("Vraies images par seconde\u{a0}: 29,02"),
        "{tout}"
    );

    let texte_historique = fs::read_to_string(historique(&installation)).unwrap();
    let lignes: Vec<&str> = texte_historique.lines().collect();
    assert_eq!(lignes.len(), 3, "{texte_historique}");
    assert!(lignes[1].starts_with(&format!("{nom},")), "{texte_historique}");
    assert!(
        lignes[1].ends_with(&format!(",{PROFIL},{},leger,non", installation.sha)),
        "{texte_historique}"
    );
    assert!(lignes[2].starts_with("TEST-"), "{texte_historique}");
    assert!(lignes[2].contains(",29.02,"), "{texte_historique}");
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains(&format!("Bilan rattrapé pour {PROFIL}, journal {nom}")),
        "{jlvi_log}"
    );
}

/// Rattrapage et chauffe ensemble. Une partie interrompue (console fermée) est rattrapée au début d'une partie de
/// chauffe, avant les gardes ; la partie de chauffe est ensuite suivie au fil de son journal, son paquet est mémorisé
/// chaud, et sa fin normale passe par le contrôle « une seule ligne » sans jamais être prise pour une partie sans
/// bilan. Puis une partie jouée grâce à cette mémoire (« shaders prêts » à oui dans son en-tête), interrompue à son
/// tour, est rattrapée avec exactement la ligne que sa fin normale avait écrite. `--config` y désigne aussi le
/// dossier de la racine, placé avant la commande.
#[test]
fn partie_interrompue_rattrapee_au_debut_d_une_partie_chaude_memorisee() {
    let installation = Installation::nouvelle("rattrapage-chauffe");
    installation.creer_copie();
    let memoire = installation.racine.join(FICHIER_MEMOIRE);
    let sha_abrege = installation.sha[..16].to_owned();
    let profil_avec = |scenario: &str| ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario(scenario)
    };
    installation.ecrire_profil(&profil_avec("10-chauffe-chaude.txt"));
    let nom = "TEST-20261210-200000.log";
    let interrompue = partie_interrompue(&installation, nom, &entete_complet(&installation));

    // 1. Partie de chauffe : le rattrapage d'abord, puis les gardes, puis la partie suivie au fil de son journal et
    //    la mémoire du paquet chaud.
    let avant = installation.journaux_de_partie();
    let partie = lancer_avec_pilote(
        &installation,
        &installation.arguments(&["jouer", "--profil", PROFIL, "--jouer-quand-meme"]),
    );
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    assert!(partie.erreur.is_empty(), "{tout}");
    let position = |attendu: &str| {
        partie
            .sortie
            .find(attendu)
            .unwrap_or_else(|| panic!("« {attendu} » absent\n{tout}"))
    };
    let etapes = [
        position(&format!(
            "Partie du 10/12/2026 sans bilan ({nom})\u{a0}: bilan fait maintenant."
        )),
        position("Vraies images par seconde\u{a0}: 29,92"),
        position("Ligne ajoutée à "),
        position("Vérifications avant lancement"),
        position("Jeu lancé (processus "),
        position(&restants("83 521")),
        position(&restants("21 611")),
        position(&restants("1 272")),
        position("Shaders prêts\u{a0}: les 83\u{a0}521 pipelines à refaire sont faits, 16\u{a0}s après leur annonce."),
        position("Partie terminée — code de sortie 0."),
        position(&format!(
            "Paquet mémorisé chaud pour le pilote {PILOTE} ({})\u{a0}: la garde des shaders",
            memoire.display()
        )),
    ];
    assert!(etapes.windows(2).all(|paire| paire[0] < paire[1]), "{etapes:?}\n{tout}");
    assert_eq!(partie.sortie.matches("Ligne ajoutée à ").count(), 1, "{tout}");
    assert!(!partie.sortie.contains("Le jeu écrit encore"), "{tout}");

    // La partie interrompue a sa ligne, une seule ; la partie de chauffe (rien à mesurer) n'en a pas.
    let apres_chauffe = fs::read_to_string(historique(&installation)).unwrap();
    let lignes: Vec<&str> = apres_chauffe.lines().collect();
    assert_eq!(lignes.len(), 2, "{apres_chauffe}");
    assert!(lignes[1].starts_with(&format!("{nom},")), "{apres_chauffe}");
    assert!(
        lignes[1].ends_with(&format!(",{PROFIL},{},leger,non", installation.sha)),
        "{apres_chauffe}"
    );
    // Le journal interrompu est clos ; celui de la chauffe a sa fin normale et aucune note de rattrapage.
    let clos = fs::read_to_string(&interrompue).unwrap();
    assert!(
        clos.lines().last().unwrap().starts_with("[jlvi:fin] code=inconnu "),
        "{clos}"
    );
    let journal_chaud = nouveau_journal(&installation, &avant);
    let nom_chaud = journal_chaud.file_name().unwrap().to_string_lossy().into_owned();
    let texte_chaud = fs::read_to_string(&journal_chaud).unwrap();
    assert!(
        texte_chaud.lines().last().unwrap().starts_with("[jlvi:fin] code=0 "),
        "{texte_chaud}"
    );
    assert!(!texte_chaud.contains("sans bilan"), "{texte_chaud}");
    // La mémoire de la chauffe vient de la partie suivie, jamais de la partie rattrapée.
    let lue = MemoireChauffe::charger(&memoire).expect("mémoire de la chauffe");
    assert_eq!(lue.paquets.len(), 1, "{lue:?}");
    let paquet = &lue.paquets[0];
    assert_eq!(
        (paquet.journal.as_str(), paquet.pilote_nvidia.as_str()),
        (nom_chaud.as_str(), PILOTE)
    );
    assert_eq!(
        (paquet.sha256.as_str(), paquet.verdict.as_str()),
        (installation.sha.as_str(), "chaud")
    );
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    let rattrapage = jlvi_log
        .find(&format!("Bilan rattrapé pour {PROFIL}, journal {nom}"))
        .expect("rattrapage noté");
    let lancement = jlvi_log
        .find(&format!("Lancement de {PROFIL}, journal {nom_chaud}"))
        .expect("lancement noté");
    let chauffe = jlvi_log
        .find(&format!(
            "Paquet de {PROFIL} mémorisé chaud pour le pilote {PILOTE} (SHA-256 {sha_abrege})"
        ))
        .expect("chauffe notée");
    assert!(rattrapage < lancement && lancement < chauffe, "{jlvi_log}");

    // 2. Plus rien à rattraper : la fin normale de la partie de chauffe a été notée.
    let rien = lancer_avec_pilote(&installation, &config_avant(&installation, &["bilan", "--rattraper"]));
    let tout = rien.tout();
    assert_eq!(rien.code, CODE_SUCCES, "{tout}");
    assert!(
        rien.sortie.starts_with("Aucune partie sans bilan à rattraper dans "),
        "{tout}"
    );
    assert_eq!(fs::read_to_string(historique(&installation)).unwrap(), apres_chauffe);
    assert_eq!(fs::read_to_string(&journal_chaud).unwrap(), texte_chaud);

    // 3. Partie mesurée jouée grâce à la mémoire, sans --jouer-quand-meme : « shaders prêts » à oui.
    installation.ecrire_profil(&profil_avec("03-partie-3-minutes.txt"));
    let avant = installation.journaux_de_partie();
    let partie = lancer_avec_pilote(
        &installation,
        &config_avant(&installation, &["jouer", "--profil", PROFIL]),
    );
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    assert!(
        partie.sortie.contains(&format!(
            "[OK] shaders chauds\u{a0}: paquet mémorisé chaud pour le pilote {PILOTE} (partie du "
        )),
        "{tout}"
    );
    assert!(!partie.sortie.contains("sans bilan"), "{tout}");
    let journal_mesure = nouveau_journal(&installation, &avant);
    assert!(
        fs::read_to_string(&journal_mesure)
            .unwrap()
            .contains("[jlvi] Shaders prêts au lancement\u{a0}: Oui\n"),
        "l'en-tête donne les shaders prêts d'après la mémoire de la chauffe"
    );
    let apres_mesure = fs::read_to_string(historique(&installation)).unwrap();
    let ligne_normale = apres_mesure.lines().last().unwrap().to_owned();
    assert_eq!(apres_mesure, format!("{apres_chauffe}{ligne_normale}\r\n"));
    assert!(
        ligne_normale.ends_with(&format!(",{PROFIL},{},leger,oui", installation.sha)),
        "{apres_mesure}"
    );
    let memoire_avant = fs::read(&memoire).unwrap();

    // 4. Cette partie, interrompue à son tour, est rattrapée avec la même ligne (shaders prêts lus dans l'en-tête) ;
    //    la mémoire de la chauffe n'est pas touchée par le rattrapage.
    couper_la_fin(&journal_mesure);
    fs::write(historique(&installation), &apres_chauffe).unwrap();
    let reprise = lancer_avec_pilote(&installation, &config_avant(&installation, &["bilan", "--rattraper"]));
    let tout = reprise.tout();
    assert_eq!(reprise.code, CODE_SUCCES, "{tout}");
    assert!(
        reprise.sortie.ends_with("Parties sans bilan rattrapées\u{a0}: 1.\n"),
        "{tout}"
    );
    assert_eq!(fs::read_to_string(historique(&installation)).unwrap(), apres_mesure);
    assert_eq!(fs::read(&memoire).unwrap(), memoire_avant);
}

#[test]
fn journal_sans_entete_lisible_ignore_avec_un_message() {
    let installation = Installation::nouvelle("rattrapage-entete");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    // Aucune ligne d'en-tête : ni profil ni empreinte.
    let illisible = partie_interrompue(&installation, "TEST-20261210-200000.log", &[]);
    // Empreinte seule : le profil est retrouvé dans jlvi.log.
    let sans_profil = partie_interrompue(
        &installation,
        "TEST-20261210-210000.log",
        &entete_complet(&installation)[1..],
    );
    fs::write(
        installation.journaux().join("jlvi.log"),
        "2026-12-10 21:00:00  Lancement de TEST, journal TEST-20261210-210000.log\n",
    )
    .unwrap();
    let avant = fs::read(&illisible).unwrap();

    for _ in 0..2 {
        let execution = lancer(&installation, &["bilan", "--rattraper"]);
        let tout = execution.tout();
        assert_eq!(execution.code, CODE_ERREUR, "{tout}");
        assert!(
            execution.erreur.contains(&format!(
                "Journal {} ignoré\u{a0}: son en-tête ne donne pas le profil et l'empreinte du paquet.",
                illisible.display()
            )),
            "{tout}"
        );
        // Le journal illisible n'est pas touché, et n'a pas de ligne.
        assert_eq!(fs::read(&illisible).unwrap(), avant);
        let texte_historique = fs::read_to_string(historique(&installation)).unwrap();
        let lignes: Vec<&str> = texte_historique.lines().collect();
        assert_eq!(lignes.len(), 2, "{texte_historique}");
        assert!(lignes[1].starts_with("TEST-20261210-210000.log,"), "{texte_historique}");
        assert!(
            lignes[1].ends_with(&format!(",{PROFIL},{},leger,non", installation.sha)),
            "{texte_historique}"
        );
    }
    assert!(
        fs::read_to_string(&sans_profil)
            .unwrap()
            .lines()
            .last()
            .unwrap()
            .starts_with("[jlvi:fin] code=inconnu ")
    );
}

#[test]
fn partie_encore_en_cours_laissee_pour_plus_tard() {
    let installation = Installation::nouvelle("rattrapage-en-cours");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let nom = "TEST-20261210-220000.log";
    let journal = partie_interrompue(&installation, nom, &entete_complet(&installation));
    let avant = fs::read(&journal).unwrap();
    // Le jeu garde son journal ouvert en écriture tant qu'il tourne.
    let jeu = OpenOptions::new().append(true).open(&journal).unwrap();

    let execution = lancer(&installation, &["bilan", "--rattraper"]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    assert!(
        execution.sortie.contains(&format!(
            "Le jeu écrit encore dans {nom}\u{a0}: son bilan sera rattrapé"
        )),
        "{tout}"
    );
    assert_eq!(fs::read(&journal).unwrap(), avant);
    assert!(!historique(&installation).exists(), "{tout}");

    // Le jeu fermé, la partie est rattrapée.
    drop(jeu);
    let execution = lancer(&installation, &["bilan", "--rattraper"]);
    assert_eq!(execution.code, CODE_SUCCES, "{}", execution.tout());
    assert!(
        execution.sortie.ends_with("Parties sans bilan rattrapées\u{a0}: 1.\n"),
        "{}",
        execution.tout()
    );
}

#[test]
fn partie_non_mesuree_close_sans_ligne_et_jamais_reprise() {
    let installation = Installation::nouvelle("rattrapage-menus");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let nom = "TEST-20261210-230000.log";
    let journal = partie_interrompue_de(
        &installation,
        nom,
        &entete_complet(&installation),
        "menus-seulement.log",
    );

    let premier = lancer(&installation, &["bilan", "--rattraper"]);
    let tout = premier.tout();
    assert_eq!(premier.code, CODE_SUCCES, "{tout}");
    assert!(premier.sortie.contains("rien à mesurer"), "{tout}");
    assert!(!premier.sortie.contains("Ligne ajoutée"), "{tout}");
    assert!(
        premier.sortie.ends_with("Parties sans bilan rattrapées\u{a0}: 1.\n"),
        "{tout}"
    );
    // Partie non mesurée : aucune ligne, comme play-summary.py ; le journal est clos.
    assert!(
        fs::read_to_string(historique(&installation))
            .unwrap_or_default()
            .lines()
            .all(|ligne| !ligne.starts_with(nom)),
        "{tout}"
    );
    let clos = fs::read(&journal).unwrap();
    assert!(
        String::from_utf8_lossy(&clos)
            .lines()
            .last()
            .unwrap()
            .starts_with("[jlvi:fin] code=inconnu "),
        "{tout}"
    );

    // Elle n'est pas reprise au rattrapage suivant.
    let second = lancer(&installation, &["bilan", "--rattraper"]);
    assert_eq!(second.code, CODE_SUCCES, "{}", second.tout());
    assert!(
        second.sortie.starts_with("Aucune partie sans bilan à rattraper dans "),
        "{}",
        second.tout()
    );
    assert_eq!(fs::read(&journal).unwrap(), clos);
}

#[test]
fn copie_faite_avant_jlvi_marquee_apres_son_instantane() {
    let installation = Installation::nouvelle("copie-ancienne");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let copie = installation.copie();
    let sauvegardes_avant = etat_dossier(&copie.join("7952987A"));
    assert!(!copie.join(".jlvi-famille").exists());

    let partie = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = partie.tout();
    assert_eq!(partie.code, CODE_SUCCES, "{tout}");
    assert!(
        partie.sortie.contains(&format!(
            "La copie {} a été faite avant JLVI\u{a0}: elle est marquée pour la famille de paquets larp.",
            copie.display()
        )),
        "{tout}"
    );
    // La marque est posée, seule : aucun temporaire, aucune sauvegarde touchée.
    assert_eq!(fs::read_to_string(copie.join(".jlvi-famille")).unwrap(), "larp\n");
    let mut racine_copie: Vec<String> = fs::read_dir(&copie)
        .unwrap()
        .map(|entree| entree.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    racine_copie.sort();
    assert_eq!(racine_copie, [".jlvi-famille", "7952987A"], "{tout}");
    assert_eq!(etat_dossier(&copie.join("7952987A")), sauvegardes_avant);
    // L'instantané, pris avant la marque, garde l'état d'avant JLVI.
    let instantanes: Vec<PathBuf> = fs::read_dir(installation.racine.join("copies-de-securite"))
        .unwrap()
        .map(|entree| entree.unwrap().path())
        .collect();
    assert_eq!(instantanes.len(), 1, "{tout}");
    assert!(!instantanes[0].join(".jlvi-famille").exists(), "{tout}");
    assert_eq!(
        fs::read(instantanes[0].join("7952987A").join("sauvegarde.bin")).unwrap(),
        [1u8, 2, 3, 4]
    );
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains("faite avant JLVI, marquée pour la famille larp"),
        "{jlvi_log}"
    );

    // Partie suivante : la copie est marquée, plus de message.
    let suivante = lancer(&installation, &["jouer", "--profil", PROFIL]);
    assert_eq!(suivante.code, CODE_SUCCES, "{}", suivante.tout());
    assert!(!suivante.sortie.contains("faite avant JLVI"), "{}", suivante.tout());
}

#[test]
fn copie_sans_la_forme_attendue_refusee_sans_etre_touchee() {
    let installation = Installation::nouvelle("copie-sans-forme");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    // Un dossier de données qui n'est pas une copie de ce jeu (pas de dossier 7952987A).
    let copie = installation.copie();
    fs::create_dir_all(copie.join("Documents")).unwrap();
    fs::write(copie.join("Documents").join("notes.txt"), "à garder tel quel\r\n").unwrap();
    fs::write(copie.join("photo.jpg"), [0xFFu8, 0xD8, 0xFF, 0xE0, 1, 2, 3]).unwrap();
    let avant = etat_dossier(&copie);

    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(
        execution.erreur.contains(&format!(
            "Refus\u{a0}: la copie {} n'a pas de marque de famille, et elle n'a pas la forme d'une copie des \
             sauvegardes de ce jeu",
            copie.display()
        )),
        "{tout}"
    );
    // Rien n'a été écrit dans la copie, ni instantané, ni partie lancée.
    assert_eq!(etat_dossier(&copie), avant, "{tout}");
    assert!(!copie.join(".jlvi-famille").exists(), "{tout}");
    assert!(!installation.racine.join("copies-de-securite").exists(), "{tout}");
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains(&format!("Refus pour {PROFIL}\u{a0}: Refus\u{a0}: la copie ")),
        "{jlvi_log}"
    );
}

/// Revue M1 : `bilan --rattraper` écrit dans les journaux (clôture) et dans `parties.csv`. Avec `journaux` remplacé
/// par une jonction vers le dossier du jeu, il refuse avant toute écriture : le journal sans bilan posé dans le jeu
/// n'est ni clos ni repris, et aucun `parties.csv` n'y apparaît.
#[test]
fn rattrapage_refuse_une_jonction_vers_le_dossier_du_jeu() {
    let installation = Installation::nouvelle("rattrapage-jonction");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let nom = "TEST-20261210-190000.log";
    let journal = partie_interrompue(&installation, nom, &entete_complet(&installation));
    fs::rename(&journal, installation.jeu.join(nom)).unwrap();
    fs::remove_dir(installation.journaux()).unwrap();
    commun::jonction::creer(&installation.journaux(), &installation.jeu).unwrap();
    let avant = etat_dossier(&installation.jeu);

    let execution = lancer(&installation, &["bilan", "--rattraper"]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(execution.erreur.contains("jonction"), "{tout}");
    assert_eq!(etat_dossier(&installation.jeu), avant, "{tout}");
}

/// Revue M1 : sans dossier du jeu lisible (profil sans champ `jeu`, paquet sans `game-dir.txt`), la racine n'a pas pu
/// être comparée au jeu : `jouer` refuse (garde des sauvegardes) sans rien rattraper ni noter.
#[test]
fn jouer_sans_dossier_du_jeu_lu_ne_rattrape_rien() {
    let installation = Installation::nouvelle("rattrapage-jeu-illisible");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let fichier = installation.racine.join("profils").join("test.json");
    let texte = fs::read_to_string(&fichier).unwrap();
    let ligne_jeu = format!(
        "  \"jeu\": {},\n",
        commun::json(&installation.jeu.display().to_string())
    );
    assert!(texte.contains(&ligne_jeu), "{texte}");
    fs::write(&fichier, texte.replace(&ligne_jeu, "")).unwrap();
    partie_interrompue(
        &installation,
        "TEST-20261210-190000.log",
        &entete_complet(&installation),
    );
    let avant = etat_dossier(&installation.journaux());

    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(execution.sortie.contains("game-dir.txt"), "{tout}");
    assert_eq!(etat_dossier(&installation.journaux()), avant, "{tout}");
}
