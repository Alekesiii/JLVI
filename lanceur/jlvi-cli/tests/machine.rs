//! Tests de bout en bout de `machine` et `configurer` (jalon 214) avec une machine inventée et des réponses données :
//! aucun test ne lit la vraie machine, sauf celui qui lance le vrai exe et ne vérifie que la forme de sa sortie.
//! Tout s'écrit dans des dossiers temporaires propres à chaque test.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use jlvi_cli::{CODE_LIGNE_DE_COMMANDE, CODE_REFUS, CODE_SUCCES, Poste, Systeme, executer_avec_poste};
use jlvi_core::config::{self, Config};
use jlvi_core::gardes;
use jlvi_core::machine::{Carte, Disque, DossierJeu, Ecran, FabricantProcesseur, Machine, Processeur};
use jlvi_core::reglages::Prereglage;

/// Portable inventé : processeur hybride (6 P + 8 E), carte du processeur et RTX 4070 Laptop de 8 Go.
fn machine_inventee() -> Machine {
    Machine {
        processeur: Processeur {
            modele: Some("Processeur Hybride Exemple H".to_owned()),
            fabricant: Some(FabricantProcesseur::Intel),
            coeurs: Some(14),
            processeurs_logiques: Some(20),
            coeurs_p: Some(6),
            coeurs_e: Some(8),
            processeurs_e: Some(8),
            avx2: Some(true),
            sse4a: Some(false),
        },
        cartes: Some(vec![
            Carte::nouvelle("Intel(R) Iris(R) Xe Graphics", 0x8086, 128, None, false),
            Carte::nouvelle("NVIDIA GeForce RTX 4070 Laptop GPU", 0x10de, 8188, Some("581.57"), true),
        ]),
        memoire_vive_mo: Some(32_500),
        ecrans: Some(vec![Ecran {
            largeur: 2560,
            hauteur: 1600,
            frequence_hz: Some(165),
            principal: true,
        }]),
        windows: Some("11 24H2 (26100.1)".to_owned()),
        disques: Some(vec![Disque {
            racine: "Q:".to_owned(),
            libre_mo: 204_800,
            total_mo: 1_000_000,
        }]),
        jeux: vec![DossierJeu {
            dossier: r"Q:\Jeux\GTA6".to_owned(),
        }],
        paquets: Vec::new(),
        recherche_complete: true,
    }
}

/// Dossier temporaire propre au test, retiré à la fin.
struct Temporaire(PathBuf);

impl Temporaire {
    fn nouveau(nom: &str) -> Self {
        let chemin = std::env::temp_dir().join(format!("jlvi-machine-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&chemin);
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        // Dossier créé par ce test lui-même, sous %TEMP%.
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Execution {
    code: u8,
    sortie: String,
    erreur: String,
}

/// Lance la commande avec la machine inventée, cette élévation et `reponse` à la question.
fn lancer(arguments: &[&str], reponse: Option<&str>, est_eleve: fn() -> Option<bool>) -> Execution {
    static COMPTEUR: AtomicU64 = AtomicU64::new(0);
    let verrou = format!(
        "jlvi-test-machine-{}-{}",
        std::process::id(),
        COMPTEUR.fetch_add(1, Ordering::Relaxed)
    );
    let machine = machine_inventee;
    let repondre = move || reponse.map(str::to_owned);
    let poste = Poste {
        relever_machine: &machine,
        repondre: &repondre,
    };
    let systeme = Systeme {
        config_par_defaut: None,
        relever: &gardes::relever,
        verrou_partie: &verrou,
        est_eleve,
    };
    let arguments: Vec<String> = arguments.iter().map(|a| (*a).to_owned()).collect();
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = executer_avec_poste(&arguments, &systeme, &poste, &mut sortie, &mut erreur);
    Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    }
}

fn texte(fichier: &Path) -> String {
    fs::read_to_string(fichier).unwrap()
}

#[test]
fn machine_en_texte_et_en_json() {
    let e = lancer(&["machine"], None, || Some(false));
    assert_eq!(e.code, CODE_SUCCES, "{}", e.erreur);
    assert!(
        e.sortie.starts_with("Machine — relevé de ce PC en lecture seule"),
        "{}",
        e.sortie
    );
    assert!(e.sortie.contains("14 cœurs (6\u{a0}P et 8\u{a0}E)"), "{}", e.sortie);
    assert!(
        e.sortie.contains("NVIDIA GeForce RTX 4070 Laptop GPU · 8\u{a0}Go"),
        "{}",
        e.sortie
    );
    let e = lancer(&["machine", "--json"], None, || Some(false));
    assert_eq!(e.code, CODE_SUCCES);
    assert_eq!(Machine::depuis_json(e.sortie.trim_end()).unwrap(), machine_inventee());
}

#[test]
fn configurer_ecrit_apres_confirmation_et_jamais_par_dessus() {
    let dossier = Temporaire::nouveau("configurer");
    let racine = dossier.0.join("JLVI");
    let fichier = racine.join(config::NOM_FICHIER_CONFIG);
    let config_arg = fichier.display().to_string();

    // Refus de la question : rien n'est écrit, code 3.
    let e = lancer(&["configurer", "--config", &config_arg], Some("n\r\n"), || Some(false));
    assert_eq!(e.code, CODE_REFUS, "{}", e.erreur);
    assert!(
        e.sortie.contains("Configuration recommandée pour ce PC"),
        "{}",
        e.sortie
    );
    assert!(e.sortie.contains("Écrire ce jlvi.json\u{a0}?"), "{}", e.sortie);
    assert!(e.erreur.contains("Rien n'est écrit"), "{}", e.erreur);
    assert!(!fichier.exists() && !racine.exists());
    // Personne pour répondre : rien non plus.
    let e = lancer(&["configurer", "--config", &config_arg], None, || Some(false));
    assert_eq!(e.code, CODE_REFUS);
    assert!(!fichier.exists());

    // « o » : écrit, avec chaque réglage et sa raison montrés avant.
    let e = lancer(&["configurer", "--config", &config_arg], Some("o\r\n"), || Some(false));
    assert_eq!(e.code, CODE_SUCCES, "{}\n{}", e.sortie, e.erreur);
    for attendu in [
        "Console\u{a0}: --console series-s.",
        "Génération d'images\u{a0}: LARP_FRAME_GENERATION=2x, LARP_FRAME_GENERATOR=dlss.",
        "Cœurs E\u{a0}: LARP_CORES_BG=1.",
        "Préréglage\u{a0}: Net.",
        "\"dossier_du_jeu\": \"Q:\\\\Jeux\\\\GTA6\"",
        "Configuration écrite\u{a0}: ",
    ] {
        assert!(e.sortie.contains(attendu), "« {attendu} » absent de :\n{}", e.sortie);
    }
    let ecrite = Config::lire(&fichier).expect("jlvi.json relu");
    assert_eq!(ecrite.racine, racine);
    assert_eq!(ecrite.prereglage, Some(Prereglage::Net));
    assert_eq!(
        ecrite.reglages.first().map(|(n, v)| (n.as_str(), v.as_str())),
        Some(("--console", "series-s"))
    );
    assert!(texte(&racine.join("journaux").join("jlvi.log")).contains("Configuration écrite"));
    let avant = texte(&fichier);

    // Déjà là, sans --remplacer : refus avant toute question, fichier intact, même avec --oui.
    let e = lancer(&["configurer", "--oui", "--config", &config_arg], None, || Some(false));
    assert_eq!(e.code, CODE_REFUS);
    assert!(
        e.erreur.contains("existe déjà") && e.erreur.contains("--remplacer"),
        "{}",
        e.erreur
    );
    assert!(!e.sortie.contains("Écrire ce jlvi.json"), "{}", e.sortie);
    assert_eq!(texte(&fichier), avant);

    // --remplacer --oui : remplacé sans question ; le dossier donné à --config désigne son jlvi.json.
    let mut changee = ecrite.clone();
    changee.place_libre_minimum_go = 42;
    changee.ecrire(&fichier).unwrap();
    let e = lancer(
        &[
            "configurer",
            "--remplacer",
            "--oui",
            "--config",
            &racine.display().to_string(),
        ],
        None,
        || Some(false),
    );
    assert_eq!(e.code, CODE_SUCCES, "{}", e.erreur);
    assert!(e.sortie.contains("Configuration remplacée"), "{}", e.sortie);
    assert!(!e.sortie.contains("Écrire ce jlvi.json"), "{}", e.sortie);
    assert_eq!(Config::lire(&fichier).unwrap(), ecrite);
}

#[test]
fn configurer_dans_un_dossier_qui_n_existe_pas_encore() {
    let dossier = Temporaire::nouveau("configurer-nouveau");
    let racine = dossier.0.join("Nouveau JLVI");
    let e = lancer(
        &["configurer", "--oui", "--config", &racine.display().to_string()],
        None,
        || Some(false),
    );
    assert_eq!(e.code, CODE_SUCCES, "{}", e.erreur);
    let config = Config::lire(&racine.join(config::NOM_FICHIER_CONFIG)).expect("jlvi.json dans le nouveau dossier");
    assert_eq!(config.racine, racine);
}

#[test]
fn configurer_refuse_en_administrateur() {
    let dossier = Temporaire::nouveau("configurer-admin");
    let fichier = dossier.0.join(config::NOM_FICHIER_CONFIG);
    let e = lancer(
        &["configurer", "--oui", "--config", &fichier.display().to_string()],
        None,
        || Some(true),
    );
    assert_eq!(e.code, CODE_REFUS);
    assert!(!fichier.exists());
    let e = lancer(
        &["configurer", "--oui", "--config", &fichier.display().to_string()],
        None,
        || None,
    );
    assert_eq!(e.code, CODE_REFUS);
    assert!(!fichier.exists());
    let e = lancer(&["configurer", "--sans-question"], None, || Some(false));
    assert_eq!(e.code, CODE_LIGNE_DE_COMMANDE);
}

/// Le vrai exe, sur la vraie machine : seule la forme de la sortie compte (il tourne sur tout PC). `configurer` sans
/// réponse (entrée fermée) n'écrit rien.
#[test]
fn le_vrai_exe_releve_la_machine_et_n_ecrit_rien_sans_reponse() {
    let exe = env!("CARGO_BIN_EXE_jlvi-launcher");
    let sortie = Command::new(exe)
        .args(["--langue", "fr", "machine", "--json"])
        .output()
        .expect("jlvi-launcher.exe");
    assert_eq!(sortie.status.code(), Some(0));
    let machine =
        Machine::depuis_json(String::from_utf8(sortie.stdout).unwrap().trim_end()).expect("JSON de la machine");
    assert!(machine.cartes.iter().flatten().all(|c| !c.nom.is_empty()));

    let dossier = Temporaire::nouveau("vrai-exe");
    let fichier = dossier.0.join(config::NOM_FICHIER_CONFIG);
    let sortie = Command::new(exe)
        .args([
            "--langue",
            "fr",
            "configurer",
            "--config",
            &fichier.display().to_string(),
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .expect("jlvi-launcher.exe");
    assert_eq!(sortie.status.code(), Some(i32::from(CODE_REFUS)));
    let texte_sortie = String::from_utf8(sortie.stdout).unwrap();
    assert!(
        texte_sortie.contains("Configuration recommandée pour ce PC"),
        "{texte_sortie}"
    );
    assert!(!fichier.exists());
}
