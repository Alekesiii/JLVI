//! Refus de l'administrateur par `jlvi_cli::executer` et `jlvi_cli::jouer_avec_suivi` (règle S2, revue de sécurité
//! M4), avec une élévation injectée (`Systeme::est_eleve`) : en administrateur, ou si l'élévation ne se lit pas, chaque
//! commande est refusée avant de lire ses arguments, ses réglages ou ses profils, et rien n'est écrit sous la racine
//! (ni `jlvi.log`, ni copie, ni instantané, ni journal). Le relevé de l'état du PC n'est même pas fait.

mod commun;

use std::fs;
use std::path::{Path, PathBuf};

use commun::{Installation, PROFIL, ReglagesProfil};
use jlvi_cli::{CODE_REFUS, OptionsPartie, Suivi, Systeme, executer, jouer_avec_suivi};
use jlvi_core::config::Config;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::EtatPc;
use jlvi_core::profils::Profil;
use jlvi_core::textes::texte;

fn releve_interdit(_: &Profil, _: &Config, _: &mut CacheEmpreintes) -> EtatPc {
    panic!("état du PC relevé alors que JLVI devait refuser l'administrateur");
}

struct Execution {
    code: u8,
    sortie: String,
    erreur: String,
}

fn lancer(arguments: &[String], est_eleve: fn() -> Option<bool>) -> Execution {
    let verrou = commun::verrou_unique();
    let systeme = Systeme {
        config_par_defaut: None,
        relever: &releve_interdit,
        verrou_partie: &verrou,
        est_eleve,
    };
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = executer(arguments, &systeme, &mut sortie, &mut erreur);
    Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    }
}

/// Tous les fichiers et dossiers sous `dossier`, triés.
fn contenu(dossier: &Path) -> Vec<PathBuf> {
    let mut trouves = Vec::new();
    let mut a_voir = vec![dossier.to_path_buf()];
    while let Some(courant) = a_voir.pop() {
        for entree in fs::read_dir(&courant).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                a_voir.push(chemin.clone());
            }
            trouves.push(chemin);
        }
    }
    trouves.sort();
    trouves
}

/// Installation où `jouer` serait refusé par une garde (empreinte de l'exe différente) et noterait ce refus dans
/// `jlvi.log` ; la copie des sauvegardes n'existe pas encore, donc `importer-sauvegardes` la créerait.
fn installation(nom: &str) -> Installation {
    let installation = Installation::nouvelle(nom);
    installation.ecrire_profil(&ReglagesProfil {
        sha256: Some("0123456789abcdef".repeat(4)),
        ..ReglagesProfil::scenario("01-demarrage-normal.txt")
    });
    installation
}

/// Chaque commande, même `--aide` et `--version`, et même une ligne de commande incorrecte.
fn commandes() -> Vec<Vec<&'static str>> {
    vec![
        vec!["jouer", "--profil", PROFIL],
        vec!["essai", "--profil", PROFIL],
        vec!["importer-sauvegardes", "--profil", PROFIL],
        vec!["preparer-shaders", "--profil", PROFIL],
        vec!["diagnostic", "--profil", PROFIL],
        vec!["profils"],
        vec!["--version"],
        vec!["--aide"],
        vec!["commande-inconnue"],
    ]
}

fn verifier_refus(elevation: fn() -> Option<bool>, message: &str, nom: &str) {
    let installation = installation(nom);
    let avant = contenu(&installation.dossier);
    for commande in commandes() {
        let execution = lancer(&installation.arguments(&commande), elevation);
        let tout = format!(
            "{commande:?} : code {}\n--- sortie ---\n{}\n--- erreur ---\n{}",
            execution.code, execution.sortie, execution.erreur
        );
        assert_eq!(execution.code, CODE_REFUS, "{tout}");
        assert!(execution.sortie.is_empty(), "{tout}");
        assert!(execution.erreur.starts_with(message), "{tout}");
        assert_eq!(
            contenu(&installation.dossier),
            avant,
            "écriture malgré le refus : {tout}"
        );
    }
    assert!(!installation.journaux().exists());
    assert!(!installation.copie().exists());
    assert!(!installation.racine.join("copies-de-securite").exists());
}

#[test]
fn en_administrateur_tout_est_refuse_sans_rien_ecrire() {
    verifier_refus(|| Some(true), &texte("refus.administrateur"), "admin");
    let execution = lancer(&["--version".to_owned()], || Some(true));
    assert!(
        execution.erreur.contains(&texte("aide.administrateur")),
        "{}",
        execution.erreur
    );
}

/// L'entrée de la fenêtre : refus avant tout, donné aussi au suivi, sans rien écrire.
#[test]
fn jouer_avec_suivi_refuse_aussi_l_administrateur() {
    #[derive(Default)]
    struct Arrets(Vec<(u8, String)>);
    impl Suivi for Arrets {
        fn arret(&mut self, code: u8, message: &str) {
            self.0.push((code, message.to_owned()));
        }
    }
    for (elevation, message) in [
        ((|| Some(true)) as fn() -> Option<bool>, texte("refus.administrateur")),
        (|| None, texte("refus.elevation_inconnue")),
    ] {
        let installation = installation("suivi-admin");
        let avant = contenu(&installation.dossier);
        let systeme = Systeme {
            config_par_defaut: None,
            relever: &releve_interdit,
            verrou_partie: &installation.verrou,
            est_eleve: elevation,
        };
        for essai in [false, true] {
            let options = OptionsPartie {
                profil: PROFIL.to_owned(),
                config: Some(installation.config.clone()),
                essai,
                quand_meme: false,
                sans_echec: false,
            };
            let (mut sortie, mut erreur, mut arrets) = (Vec::new(), Vec::new(), Arrets::default());
            let code = jouer_avec_suivi(&options, &systeme, &mut sortie, &mut erreur, &mut arrets);
            let erreur = String::from_utf8(erreur).unwrap();
            assert_eq!(code, CODE_REFUS, "{erreur}");
            assert!(sortie.is_empty());
            assert!(erreur.starts_with(&message), "{erreur}");
            assert_eq!(arrets.0.len(), 1);
            assert_eq!(arrets.0[0].0, CODE_REFUS);
            assert_eq!(contenu(&installation.dossier), avant, "écriture malgré le refus");
        }
    }
}

#[test]
fn elevation_illisible_refusee_aussi() {
    verifier_refus(|| None, &texte("refus.elevation_inconnue"), "elevation-illisible");
}

/// Témoin : la même installation, sans élévation, va jusqu'à la garde, qui refuse et note le refus dans `jlvi.log`.
/// C'est donc bien le contrôle de l'élévation qui empêchait l'écriture ci-dessus.
#[test]
fn sans_elevation_la_commande_va_jusqu_a_la_garde() {
    let installation = installation("temoin");
    let execution = {
        let systeme = Systeme {
            config_par_defaut: None,
            relever: &|profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes| {
                let mut etat = jlvi_core::gardes::relever(profil, config, empreintes);
                etat.processus = Some(Vec::new());
                etat
            },
            verrou_partie: &installation.verrou,
            est_eleve: || Some(false),
        };
        let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
        let code = executer(
            &installation.arguments(&["jouer", "--profil", PROFIL]),
            &systeme,
            &mut sortie,
            &mut erreur,
        );
        Execution {
            code,
            sortie: String::from_utf8(sortie).unwrap(),
            erreur: String::from_utf8(erreur).unwrap(),
        }
    };
    let tout = format!(
        "--- sortie ---\n{}\n--- erreur ---\n{}",
        execution.sortie, execution.erreur
    );
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(!execution.erreur.contains(&texte("refus.administrateur")), "{tout}");
    assert!(
        installation
            .lire("journaux\\jlvi.log")
            .contains(&format!("Refus pour {PROFIL}")),
        "{tout}"
    );
}
