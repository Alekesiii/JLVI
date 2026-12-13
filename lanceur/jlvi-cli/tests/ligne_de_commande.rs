//! Tests de `jlvi-launcher.exe` lancé comme un vrai processus : sortie en UTF-8, codes de sortie et textes.
//!
//! Les commandes qui lisent des réglages reçoivent toujours `--config` vers une installation temporaire
//! (`commun::Installation`) : aucun test ne lit les réglages de l'utilisateur ni ne lance le vrai jeu. Les gardes
//! tournent ici avec le vrai état du PC ; les refus testés (empreinte de l'exe) ne dépendent pas de ce qui tourne.
//!
//! [`jlvi`] passe toujours `--langue fr` : les textes attendus sont français quelle que soit la langue de Windows du
//! PC qui lance les tests, et la langue ne fait pas lire les réglages de l'utilisateur. Les tests de la langue
//! elle-même passent par [`jlvi_brut`].

mod commun;

use std::fs;
use std::process::{Command, Output};

use commun::{Installation, PROFIL, ReglagesProfil};
use jlvi_core::textes::{self, Langue};
use jlvi_core::{bilan, gardes};

/// `jlvi-launcher.exe --langue fr <arguments>`.
fn jlvi(arguments: &[String]) -> Output {
    let mut avec_langue = vec!["--langue".to_owned(), "fr".to_owned()];
    avec_langue.extend_from_slice(arguments);
    jlvi_brut(&avec_langue)
}

/// `jlvi-launcher.exe <arguments>`, sans option ajoutée.
fn jlvi_brut(arguments: &[String]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jlvi-launcher"))
        .args(arguments)
        .output()
        .expect("jlvi-launcher.exe doit se lancer")
}

fn chaines(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|argument| (*argument).to_owned()).collect()
}

fn jlvi_sans_config(arguments: &[&str]) -> Output {
    let arguments: Vec<String> = arguments.iter().map(|argument| (*argument).to_owned()).collect();
    jlvi(&arguments)
}

fn texte(octets: &[u8]) -> String {
    String::from_utf8(octets.to_vec()).expect("la sortie de jlvi-launcher.exe doit être en UTF-8")
}

/// Les deux flux, pour les messages d'échec.
fn tout(sortie: &Output) -> String {
    format!(
        "code {:?}\n--- sortie ---\n{}\n--- erreur ---\n{}",
        sortie.status.code(),
        texte(&sortie.stdout),
        texte(&sortie.stderr)
    )
}

#[test]
fn version() {
    let sortie = jlvi_sans_config(&["--version"]);
    assert_eq!(sortie.status.code(), Some(0));
    assert_eq!(
        texte(&sortie.stdout).trim_end(),
        format!("JLVI {}", jlvi_core::version_affichee())
    );
    assert!(texte(&sortie.stdout).starts_with(&format!("JLVI {}", env!("CARGO_PKG_VERSION"))));
    assert!(sortie.stderr.is_empty());
}

#[test]
fn aide_sans_argument_en_utf8() {
    let sortie = jlvi_sans_config(&[]);
    assert_eq!(sortie.status.code(), Some(0));
    let aide = texte(&sortie.stdout);
    assert!(
        aide.contains("Utilisation\u{a0}: jlvi-launcher.exe <commande> [options]"),
        "aide : {aide}"
    );
    assert!(aide.contains("compatibilité"), "aide : {aide}");
    assert!(aide.contains("Codes de sortie\u{a0}: 0 réussite"), "aide : {aide}");
    assert_eq!(aide, texte(&jlvi_sans_config(&["--aide"]).stdout));
}

#[test]
fn commande_inconnue() {
    let sortie = jlvi_sans_config(&["lancer-tout"]);
    assert_eq!(sortie.status.code(), Some(2));
    assert!(sortie.stdout.is_empty());
    assert!(texte(&sortie.stderr).starts_with("Commande inconnue\u{a0}: lancer-tout."));
}

#[test]
fn preparer_shaders_dit_que_la_chauffe_se_fait_en_jouant() {
    let installation = Installation::nouvelle("preparer");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario("10-chauffe-chaude.txt")
    });
    let sortie = jlvi(&installation.arguments(&["preparer-shaders", "--profil", PROFIL]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));
    let resultat = texte(&sortie.stdout);
    assert!(
        resultat.contains("Ce jeu ne permet pas de préparer les shaders hors partie\u{a0}: ses archives sont des RPF"),
        "{}",
        tout(&sortie)
    );
    assert!(
        resultat.contains("Aucune chauffe mémorisée pour cet exe (SHA-256 "),
        "{}",
        tout(&sortie)
    );
    assert!(resultat.contains("[Refus] Shaders non prêts"), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stderr).contains("Préparation des shaders hors partie impossible pour ce jeu"),
        "{}",
        tout(&sortie)
    );
    // Rien n'est lancé ni écrit.
    assert!(!installation.journaux().exists());
    assert!(!installation.racine.join("shaders-chauds.json").exists());
    assert!(!installation.racine.join("empreintes.json").exists());
    // Sans --profil ni profil par défaut : ligne de commande incorrecte.
    let sortie = jlvi(&installation.arguments(&["preparer-shaders"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
}

#[test]
fn option_inconnue_ou_sans_valeur() {
    let installation = Installation::nouvelle("options");
    let sortie = jlvi(&installation.arguments(&["jouer", "--vite"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stderr).starts_with("Option inconnue pour jouer\u{a0}: --vite."),
        "{}",
        tout(&sortie)
    );
    let sortie = jlvi(&installation.arguments(&["essai", "--profil"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
}

#[test]
fn profil_inconnu() {
    let installation = Installation::nouvelle("inconnu");
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    let sortie = jlvi(&installation.arguments(&["jouer", "--profil", "ABSENT"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
    assert_eq!(
        texte(&sortie.stderr).trim_end(),
        "Profil inconnu\u{a0}: ABSENT. Profils enregistrés\u{a0}: TEST."
    );
    assert!(installation.journaux_de_partie().is_empty());
}

#[test]
fn essai_affiche_chaque_verdict_et_refuse_une_empreinte_differente() {
    let installation = Installation::nouvelle("essai-refus");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        sha256: Some("0123456789abcdef".repeat(4)),
        ..ReglagesProfil::scenario("01-demarrage-normal.txt")
    });
    let sortie = jlvi(&installation.arguments(&["essai", "--profil", PROFIL]));
    let tout = tout(&sortie);
    assert_eq!(sortie.status.code(), Some(3), "{tout}");
    let resultat = texte(&sortie.stdout);
    assert!(resultat.starts_with("Essai à blanc — rien ne sera lancé\n"), "{tout}");
    assert!(resultat.contains("Profil\u{a0}: TEST — Profil de test\n"), "{tout}");
    assert!(resultat.contains("Vérifications avant lancement\n"), "{tout}");
    // Une ligne par garde, chacune avec son statut.
    let verdicts = resultat
        .lines()
        .filter(|ligne| {
            ["  [OK] ", "  [Avertissement] ", "  [Refus] "]
                .iter()
                .any(|debut| ligne.starts_with(debut))
        })
        .count();
    assert_eq!(verdicts, gardes::Garde::TOUTES.len(), "{tout}");
    assert_eq!(verdicts, 12, "{tout}");
    assert!(
        resultat.contains("  [OK] une copie, pas les vraies sauvegardes\n"),
        "{tout}"
    );
    assert!(resultat.contains("  [Refus] Refus\u{a0}: "), "{tout}");
    assert!(
        resultat.contains("n'est pas celui enregistré pour TEST (SHA-256 "),
        "{tout}"
    );
    assert!(resultat.contains("attendu 0123456789abcdef)"), "{tout}");
    assert!(
        resultat.contains("L'exe du paquet a changé depuis son enregistrement."),
        "{tout}"
    );
    assert!(
        resultat.contains("Un vrai lancement s'arrêterait ici\u{a0}: Refus\u{a0}: "),
        "{tout}"
    );
    assert!(
        resultat.ends_with("Essai à blanc\u{a0}: rien n'a été lancé.\n"),
        "{tout}"
    );
    // Un essai n'écrit rien.
    assert!(!installation.journaux().exists(), "{tout}");
}

/// Ce qu'un essai dit du lancement (profil, variables, ligne de commande, dossier de travail), sans les verdicts des
/// gardes ni le journal prévu : ceux-là suivent l'état du PC (place libre, processus) et l'heure, d'un essai à l'autre.
fn lancement_prevu(sortie: &Output) -> String {
    let complet = texte(&sortie.stdout);
    let mut garde = Vec::new();
    let mut dans_variables = false;
    for ligne in complet.lines() {
        if dans_variables && ligne.starts_with("  ") {
            garde.push(ligne);
            continue;
        }
        dans_variables = ligne.starts_with("Variables qui seraient posées");
        if dans_variables
            || ["Profil", "Ligne de commande", "Dossier de travail"]
                .iter()
                .any(|d| ligne.starts_with(d))
        {
            garde.push(ligne);
        }
    }
    garde.join("\n")
}

#[test]
fn config_donnee_par_son_dossier_avant_la_commande() {
    // `jlvi-launcher.exe --config <dossier> essai --profil X` donne le même essai que `essai … --config <fichier>`.
    let installation = Installation::nouvelle("config-dossier");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    let reference = jlvi(&installation.arguments(&["essai", "--profil", PROFIL]));
    assert!(matches!(reference.status.code(), Some(0 | 3)), "{}", tout(&reference));
    assert!(
        texte(&reference.stdout).contains("  LARP_FRAME_RATE=30\n"),
        "{}",
        tout(&reference)
    );
    let dossier = installation.racine.display().to_string();
    let config = installation.config.display().to_string();
    for arguments in [
        vec!["--config", dossier.as_str(), "essai", "--profil", PROFIL],
        vec!["--config", config.as_str(), "essai", "--profil", PROFIL],
        vec!["essai", "--profil", PROFIL, "--config", dossier.as_str()],
    ] {
        let arguments: Vec<String> = arguments.into_iter().map(str::to_owned).collect();
        let sortie = jlvi(&arguments);
        assert!(
            matches!(sortie.status.code(), Some(0 | 3)),
            "{arguments:?}\n{}",
            tout(&sortie)
        );
        let prevu = lancement_prevu(&sortie);
        assert!(prevu.contains("Ligne de commande"), "{arguments:?}\n{}", tout(&sortie));
        assert_eq!(prevu, lancement_prevu(&reference), "{arguments:?}");
        assert_eq!(texte(&sortie.stderr), texte(&reference.stderr), "{arguments:?}");
    }
    // Un essai n'écrit rien, même pas jlvi.json dans un dossier qui n'en a pas.
    assert!(!installation.journaux().exists());
    let vide = installation.dossier.join("config-vide");
    fs::create_dir_all(&vide).unwrap();
    let vide_texte = vide.display().to_string();
    let sortie = jlvi_sans_config(&["--config", vide_texte.as_str(), "profils"]);
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(!vide.join("jlvi.json").exists());
}

#[test]
fn jouer_refuse_ne_lance_rien_et_note_le_refus() {
    let installation = Installation::nouvelle("jouer-refus");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        sha256: Some("0123456789abcdef".repeat(4)),
        ..ReglagesProfil::scenario("01-demarrage-normal.txt")
    });
    let sortie = jlvi(&installation.arguments(&["jouer", "--profil", PROFIL]));
    let tout = tout(&sortie);
    assert_eq!(sortie.status.code(), Some(3), "{tout}");
    assert!(
        texte(&sortie.stdout).contains("n'est pas celui enregistré pour TEST"),
        "{tout}"
    );
    assert_eq!(
        texte(&sortie.stderr).trim_end(),
        "Jouer est refusé\u{a0}: rien n'a été lancé.",
        "{tout}"
    );
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");
    assert!(!installation.racine.join("copies-de-securite").exists(), "{tout}");
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(
        jlvi_log.contains(&format!("Refus pour {PROFIL}\u{a0}: Refus\u{a0}: ")),
        "{jlvi_log}"
    );
}

#[test]
fn bilan_d_un_journal_donne() {
    let journal = commun::journal_de_bilan("monde-stable.log");
    let chemin = journal.display().to_string();
    let attendu = bilan::bilan_du_journal(&journal).expect("bilan du journal de test");
    let mut texte_attendu = String::new();
    for (rang, ligne) in bilan::texte_bilan(&chemin, &attendu).iter().enumerate() {
        if rang > 0 {
            texte_attendu.push_str("  ");
        }
        texte_attendu.push_str(ligne);
        texte_attendu.push('\n');
    }
    assert!(
        texte_attendu.contains("Vraies images par seconde\u{a0}: 29,92"),
        "{texte_attendu}"
    );

    let sortie = jlvi(&["bilan".to_owned(), chemin.clone()]);
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert_eq!(texte(&sortie.stdout), texte_attendu);

    let sortie = jlvi(&["bilan".to_owned(), chemin, "--json".to_owned()]);
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let json = texte(&sortie.stdout);
    assert_eq!(json.trim_end(), attendu.vers_json().to_string());
    assert!(json.contains("\"real_fps\":29.92"), "{json}");
}

#[test]
fn bilan_d_un_journal_absent() {
    let installation = Installation::nouvelle("bilan-absent");
    let absent = installation.dossier.join("absent.log").display().to_string();
    let sortie = jlvi(&["bilan".to_owned(), absent]);
    assert_eq!(sortie.status.code(), Some(1), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stderr).starts_with("Bilan de la partie\u{a0}: journal illisible ("),
        "{}",
        tout(&sortie)
    );
    let sortie = jlvi_sans_config(&["bilan"]);
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
}

#[test]
fn profils_valides_et_refuses() {
    let installation = Installation::nouvelle("profils");
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    fs::write(
        installation.racine.join("profils").join("casse.json"),
        "{\"format\": 1}",
    )
    .unwrap();
    let sortie = jlvi(&installation.arguments(&["profils"]));
    let tout = tout(&sortie);
    assert_eq!(sortie.status.code(), Some(0), "{tout}");
    let resultat = texte(&sortie.stdout);
    assert!(resultat.starts_with("Profils de "), "{tout}");
    assert!(
        resultat.contains("  TEST — Profil de test · famille larp · préréglage Léger\n"),
        "{tout}"
    );
    assert!(resultat.contains("  casse.json refusé\u{a0}: "), "{tout}");
}

#[test]
fn importer_sauvegardes_puis_refuser_d_ecraser() {
    let installation = Installation::nouvelle("import");
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    let sortie = jlvi(&installation.arguments(&["importer-sauvegardes", "--profil", PROFIL]));
    let tout_import = tout(&sortie);
    assert_eq!(sortie.status.code(), Some(0), "{tout_import}");
    let resultat = texte(&sortie.stdout);
    assert!(resultat.contains("Copie vérifiée dans "), "{tout_import}");
    assert!(resultat.contains("(fichiers\u{a0}: 2)"), "{tout_import}");
    // La source de test n'a pas de conteneur de sauvegarde : l'import le dit, sans refuser (vodka 0.7.0).
    assert!(
        resultat.contains("Aucune sauvegarde d'histoire lisible dans la copie"),
        "{tout_import}"
    );
    let copie = installation.copie();
    assert_eq!(
        fs::read(copie.join("7952987A").join("sauvegarde.bin")).unwrap(),
        [1u8, 2, 3, 4]
    );
    assert_eq!(fs::read_to_string(copie.join(".jlvi-famille")).unwrap(), "larp\n");
    // La source n'a pas bougé.
    assert_eq!(
        fs::read_to_string(installation.source.join("7952987A").join("settings.ini")).unwrap(),
        "upscaler=dlss\n"
    );
    let jlvi_log = installation.lire("journaux\\jlvi.log");
    assert!(jlvi_log.contains("Copie de "), "{jlvi_log}");

    // Une copie déjà présente n'est jamais écrasée.
    let sortie = jlvi(&installation.arguments(&["importer-sauvegardes", "--profil", PROFIL]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));
}

/// `verifier-sommes` (idée de la proposition vodka #1347) : une liste au format de `sha256sum`, puis un seul fichier et
/// son empreinte collée. Les fichiers sont seulement lus ; les réglages ne sont pas lus.
#[test]
fn verifier_sommes_d_un_telechargement() {
    let installation = Installation::nouvelle("sommes");
    let dossier = installation.dossier.join("telechargements");
    fs::create_dir_all(&dossier).unwrap();
    let paquet = dossier.join("paquet.zip");
    fs::write(&paquet, b"abc").unwrap();
    let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let liste = dossier.join("SHA256SUMS.txt");
    fs::write(&liste, format!("{abc}  paquet.zip\r\n{abc}  absent.zip\r\n")).unwrap();
    let liste = liste.display().to_string();

    let sortie = jlvi(&chaines(&["verifier-sommes", &liste]));
    let tout_conforme = tout(&sortie);
    assert_eq!(sortie.status.code(), Some(0), "{tout_conforme}");
    let resultat = texte(&sortie.stdout);
    assert!(resultat.contains("Conforme\u{a0}: paquet.zip"), "{tout_conforme}");
    assert!(resultat.contains("non vérifié\u{a0}: absent.zip"), "{tout_conforme}");
    assert!(resultat.contains("Téléchargement conforme"), "{tout_conforme}");

    // Un fichier différent : code 3.
    fs::write(&paquet, b"abd").unwrap();
    let sortie = jlvi(&chaines(&["verifier-sommes", &liste]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stdout).contains("Différent\u{a0}: paquet.zip"),
        "{}",
        tout(&sortie)
    );

    // Un seul fichier et son empreinte collée ; une empreinte mal formée est une erreur de ligne de commande (code 2).
    fs::write(&paquet, b"abc").unwrap();
    let fichier = paquet.display().to_string();
    let sortie = jlvi(&chaines(&[
        "verifier-sommes",
        &fichier,
        "--sha256",
        &abc.to_uppercase(),
    ]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stdout).contains("Empreintes identiques"),
        "{}",
        tout(&sortie)
    );
    let sortie = jlvi(&chaines(&["verifier-sommes", &fichier, "--sha256", "0123"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
    assert!(texte(&sortie.stderr).contains("64 caractères"), "{}", tout(&sortie));
    // Rien n'a été écrit sous la racine de JLVI.
    assert!(!installation.racine.join("journaux").join("jlvi.log").exists());
}

#[test]
fn langue_anglaise_par_l_option() {
    let sortie = jlvi_brut(&chaines(&["--langue", "en", "--aide"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let aide = texte(&sortie.stdout);
    assert!(aide.contains("Usage: jlvi-launcher.exe <command> [options]"), "{aide}");
    assert!(aide.contains("Exit codes: 0 success"), "{aide}");
    assert!(aide.contains("--langue <fr, en or auto>"), "{aide}");
    assert!(
        !aide.contains("[missing text") && !aide.contains("Utilisation"),
        "{aide}"
    );
    // Avant ou après la commande, et dans les refus de la ligne de commande.
    for arguments in [
        vec!["--langue=en", "lancer-tout"],
        vec!["lancer-tout", "--langue", "en"],
    ] {
        let sortie = jlvi_brut(&chaines(&arguments));
        assert_eq!(sortie.status.code(), Some(2), "{arguments:?}\n{}", tout(&sortie));
        assert!(
            texte(&sortie.stderr).starts_with("Unknown command: lancer-tout."),
            "{arguments:?}\n{}",
            tout(&sortie)
        );
    }
    // --langue fr l'emporte sur une langue donnée avant elle.
    let sortie = jlvi_brut(&chaines(&["--langue", "en", "lancer-tout", "--langue", "fr"]));
    assert!(
        texte(&sortie.stderr).starts_with("Commande inconnue\u{a0}: lancer-tout."),
        "{}",
        tout(&sortie)
    );
}

#[test]
fn langue_des_reglages_sauf_option_contraire() {
    let installation = Installation::nouvelle("langue-reglages");
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    let reglages = fs::read_to_string(&installation.config).unwrap();
    fs::write(
        &installation.config,
        reglages.replacen("\"format\": 1,", "\"format\": 1,\n  \"langue\": \"en\",", 1),
    )
    .unwrap();
    let sortie = jlvi_brut(&installation.arguments(&["profils"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let resultat = texte(&sortie.stdout);
    assert!(resultat.starts_with("Profiles in "), "{}", tout(&sortie));
    assert!(
        resultat.contains("  TEST — Profil de test · family larp · preset Light\n"),
        "{}",
        tout(&sortie)
    );
    // --langue l'emporte sur les réglages.
    let sortie = jlvi(&installation.arguments(&["profils"]));
    assert!(texte(&sortie.stdout).starts_with("Profils de "), "{}", tout(&sortie));
    // Le dossier des réglages, donné à --config, suffit aussi.
    let dossier = installation.racine.display().to_string();
    let sortie = jlvi_brut(&chaines(&["--config", &dossier, "jouer", "--profil", "ABSENT"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
    assert_eq!(
        texte(&sortie.stderr).trim_end(),
        "Unknown profile: ABSENT. Registered profiles: TEST."
    );
}

#[test]
fn anglais_par_defaut_auto_suit_windows_et_valeur_inconnue_refusee() {
    // Un dossier sans jlvi.json : ni option ni réglage, donc l'anglais, quelle que soit la langue de Windows.
    let installation = Installation::nouvelle("langue-defaut");
    let vide = installation.dossier.join("sans-reglages");
    fs::create_dir_all(&vide).unwrap();
    let vide = vide.display().to_string();
    let sortie = jlvi_brut(&chaines(&["--config", &vide, "--aide"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stdout).contains("Usage: jlvi-launcher.exe <command> [options]"),
        "{}",
        tout(&sortie)
    );
    // `auto` dans les réglages : la langue de l'interface de Windows (le français si elle est inconnue).
    let auto = installation.dossier.join("auto");
    fs::create_dir_all(&auto).unwrap();
    fs::write(
        auto.join("jlvi.json"),
        format!(
            "{{ \"format\": 1, \"racine\": {}, \"langue\": \"auto\" }}",
            commun::json(&auto.display().to_string())
        ),
    )
    .unwrap();
    let attendue = textes::langue_du_systeme().unwrap_or(Langue::Francais);
    let sortie = jlvi_brut(&chaines(&["--config", &auto.display().to_string(), "--aide"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stdout).contains(&textes::texte_dans(attendue, "cli.utilisation")),
        "{attendue:?}\n{}",
        tout(&sortie)
    );
    // Une langue inconnue est refusée (en anglais, faute d'autre choix), avec les valeurs permises ; rien n'est
    // écrit.
    let sortie = jlvi_brut(&chaines(&["--config", &vide, "--langue", "de", "profils"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
    assert!(sortie.stdout.is_empty());
    let erreur = texte(&sortie.stderr);
    assert!(
        erreur.starts_with("Unknown language for --langue: de. Allowed values: fr, en, auto."),
        "{erreur}"
    );
    assert!(!installation.dossier.join("sans-reglages").join("jlvi.json").exists());
}

#[test]
fn diagnostic_en_lecture_seule() {
    let sortie = jlvi_sans_config(&["diagnostic"]);
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let resultat = texte(&sortie.stdout);
    assert!(
        resultat.starts_with("Diagnostic — rien n'est modifié sur ton PC\n"),
        "{}",
        tout(&sortie)
    );
    assert!(resultat.contains("  Windows\u{a0}: "), "{}", tout(&sortie));
}
