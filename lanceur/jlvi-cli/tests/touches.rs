//! `jlvi-launcher.exe touches …` de bout en bout, sur une installation temporaire : lecture, première modification
//! qui crée `<racine>\touches\TEST.ini` sans toucher au paquet, `LARP_MNK_BINDINGS` posée par l'essai seulement si ce
//! fichier existe, valeurs refusées (code 2) et import invalide refusé (code 3) sans rien écrire, export, et refus en
//! administrateur. Aucun test ne lance le jeu.

mod commun;

use std::fs;
use std::path::{Path, PathBuf};

use commun::{Installation, PROFIL, ReglagesProfil};
use jlvi_cli::{CODE_ERREUR, CODE_LIGNE_DE_COMMANDE, CODE_REFUS, CODE_SUCCES, Systeme, executer};
use jlvi_core::touches;

const PAQUET_BINDINGS: &str = "# paquet de test\r\nMoveUp = W\r\nHeadlights = H # phares\r\nA = Shift, Enter\r\n";

fn installation(nom: &str) -> Installation {
    let installation = Installation::nouvelle(nom);
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    fs::write(installation.paquet.join("bindings.ini"), PAQUET_BINDINGS).unwrap();
    installation
}

fn fichier_des_touches(installation: &Installation) -> PathBuf {
    installation.racine.join("touches").join(format!("{PROFIL}.ini"))
}

/// Contenu de chaque fichier d'un dossier, sous-dossiers compris.
fn contenu_du_dossier(dossier: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut contenu = Vec::new();
    let mut pile = vec![dossier.to_path_buf()];
    while let Some(courant) = pile.pop() {
        for entree in fs::read_dir(&courant).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                pile.push(chemin);
            } else {
                contenu.push((chemin.clone(), fs::read(&chemin).unwrap()));
            }
        }
    }
    contenu.sort();
    contenu
}

/// Ligne `LARP_MNK_BINDINGS=…` de l'essai, s'il y en a une.
fn variable_de_l_essai(installation: &Installation) -> Option<String> {
    let (code, sortie, erreur) = installation.executer(&["essai", "--profil", PROFIL]);
    assert!(code == CODE_SUCCES || code == CODE_REFUS, "{code} {sortie} {erreur}");
    sortie
        .lines()
        .map(str::trim)
        .find(|ligne| ligne.starts_with("LARP_MNK_BINDINGS="))
        .map(str::to_owned)
}

#[test]
fn larp_mnk_bindings_seulement_si_le_fichier_du_profil_existe() {
    let installation = installation("touches-variable");
    let paquet_avant = contenu_du_dossier(&installation.paquet);
    assert_eq!(variable_de_l_essai(&installation), None);

    let (code, sortie, erreur) = installation.executer(&[
        "touches",
        "modifier",
        "--profil",
        PROFIL,
        "--cle",
        "Headlights",
        "--valeur",
        "j",
    ]);
    assert_eq!(code, CODE_SUCCES, "{sortie}{erreur}");
    assert!(sortie.contains("Phares (Headlights) = J."), "{sortie}");
    assert!(sortie.contains("prochaine partie"), "{sortie}");
    let fichier = fichier_des_touches(&installation);
    assert_eq!(
        fs::read_to_string(&fichier).unwrap(),
        PAQUET_BINDINGS.replace("Headlights = H # phares", "Headlights = J # phares")
    );
    assert_eq!(
        contenu_du_dossier(&installation.paquet),
        paquet_avant,
        "le paquet reste intact"
    );

    let variable = variable_de_l_essai(&installation).expect("LARP_MNK_BINDINGS posée");
    let final_ = touches::fichier_pour_lancement(&installation.racine, PROFIL)
        .unwrap()
        .unwrap();
    assert!(
        variable.starts_with(&format!("LARP_MNK_BINDINGS={} ", final_.texte())),
        "{variable}"
    );
    assert!(variable.ends_with("(ajout de JLVI)"), "{variable}");
}

#[test]
fn lister_lire_et_valeurs_refusees() {
    let installation = installation("touches-lister");
    let (code, sortie, _) = installation.executer(&["touches", "lister", "--profil", PROFIL]);
    assert_eq!(code, CODE_SUCCES);
    assert!(sortie.starts_with(&format!("Touches du profil {PROFIL}")), "{sortie}");
    assert!(sortie.contains("Headlights = H — Phares"), "{sortie}");
    assert!(sortie.contains("MoveDown = none — Reculer"), "{sortie}");
    assert!(sortie.contains("bindings.ini du paquet"), "{sortie}");
    let (code, sortie, _) = installation.executer(&["touches", "lire", "--profil", PROFIL, "--cle", "a"]);
    assert_eq!((code, sortie.trim()), (CODE_SUCCES, "Shift, Enter"));
    let (code, sortie, _) = installation.executer(&["touches", "exporter", "--profil", PROFIL]);
    assert_eq!(
        (code, sortie.replace("\r\n", "\n")),
        (CODE_SUCCES, PAQUET_BINDINGS.replace("\r\n", "\n"))
    );

    for (cle, valeur) in [
        ("MoveUp", "W, Truc"),
        ("Headlights", "H, J"),
        ("Sensitivity", "9"),
        ("Inconnue", "W"),
    ] {
        let (code, _, erreur) = installation.executer(&[
            "touches", "modifier", "--profil", PROFIL, "--cle", cle, "--valeur", valeur,
        ]);
        assert_eq!(code, CODE_LIGNE_DE_COMMANDE, "{cle} = {valeur} : {erreur}");
        assert!(erreur.starts_with("Refus"), "{erreur}");
    }
    assert!(!installation.racine.join("touches").exists(), "rien n'est écrit");
    let (code, _, erreur) = installation.executer(&["touches", "effacer", "--profil", PROFIL]);
    assert_eq!(code, CODE_LIGNE_DE_COMMANDE, "{erreur}");
}

#[test]
fn import_invalide_refuse_sans_rien_ecrire_puis_import_et_export() {
    let installation = installation("touches-import");
    let invalide = installation.dossier.join("invalide.ini");
    fs::write(&invalide, "MoveUp = W\nA = Shift, Truc\n").unwrap();
    let (code, _, erreur) = installation.executer(&[
        "touches",
        "importer",
        "--profil",
        PROFIL,
        "--fichier",
        &invalide.display().to_string(),
    ]);
    assert_eq!(code, CODE_REFUS, "{erreur}");
    assert!(erreur.contains("Rien n'est écrit"), "{erreur}");
    assert!(!fichier_des_touches(&installation).exists());

    let absent = installation.dossier.join("absent.ini");
    let (code, _, _) = installation.executer(&[
        "touches",
        "importer",
        "--profil",
        PROFIL,
        "--fichier",
        &absent.display().to_string(),
    ]);
    assert_eq!(code, CODE_ERREUR);

    let valide = installation.dossier.join("valide.ini");
    fs::write(&valide, "# à moi\nMoveUp = Z\nMoveLeft = Q\n").unwrap();
    let (code, sortie, erreur) = installation.executer(&[
        "touches",
        "importer",
        "--profil",
        PROFIL,
        "--fichier",
        &valide.display().to_string(),
    ]);
    assert_eq!(code, CODE_SUCCES, "{sortie}{erreur}");
    assert_eq!(
        fs::read_to_string(fichier_des_touches(&installation)).unwrap(),
        "# à moi\nMoveUp = Z\nMoveLeft = Q\n"
    );

    // Export : jamais dans le paquet, jamais par-dessus un fichier sans --remplacer.
    let dans_le_paquet = installation.paquet.join("export.ini");
    let (code, _, _) = installation.executer(&[
        "touches",
        "exporter",
        "--profil",
        PROFIL,
        "--fichier",
        &dans_le_paquet.display().to_string(),
    ]);
    assert_eq!(code, CODE_REFUS);
    assert!(!dans_le_paquet.exists());
    let export = installation.dossier.join("export.ini");
    let exporter = |remplacer: bool| {
        let chemin = export.display().to_string();
        let mut arguments = vec!["touches", "exporter", "--profil", PROFIL, "--fichier", chemin.as_str()];
        if remplacer {
            arguments.push("--remplacer");
        }
        installation.executer(&arguments).0
    };
    assert_eq!(exporter(false), CODE_SUCCES);
    assert_eq!(exporter(false), CODE_REFUS);
    assert_eq!(exporter(true), CODE_SUCCES);
    assert_eq!(
        fs::read_to_string(&export).unwrap(),
        "# à moi\nMoveUp = Z\nMoveLeft = Q\n"
    );

    // Tout remettre comme le paquet, puis adapter à l'AZERTY.
    let (code, _, _) = installation.executer(&["touches", "defaut", "--profil", PROFIL, "--tout"]);
    assert_eq!(code, CODE_SUCCES);
    assert_eq!(
        fs::read_to_string(fichier_des_touches(&installation)).unwrap(),
        PAQUET_BINDINGS
    );
    let (code, sortie, _) =
        installation.executer(&["touches", "adapter", "--profil", PROFIL, "--disposition", "azerty"]);
    assert_eq!(code, CODE_SUCCES, "{sortie}");
    let (_, valeur, _) = installation.executer(&["touches", "lire", "--profil", PROFIL, "--cle", "MoveUp"]);
    assert_eq!(valeur.trim(), "Z");
    // Une seconde fois : rien ne change (jamais de double échange) ; « qwerty » remet les lettres du paquet.
    let (code, _, _) = installation.executer(&["touches", "adapter", "--profil", PROFIL, "--disposition", "azerty"]);
    assert_eq!(code, CODE_SUCCES);
    let (_, valeur, _) = installation.executer(&["touches", "lire", "--profil", PROFIL, "--cle", "MoveUp"]);
    assert_eq!(valeur.trim(), "Z");
    let (code, _, _) = installation.executer(&["touches", "adapter", "--profil", PROFIL, "--disposition", "qwerty"]);
    assert_eq!(code, CODE_SUCCES);
    assert_eq!(
        fs::read_to_string(fichier_des_touches(&installation)).unwrap(),
        PAQUET_BINDINGS
    );
    let (code, _, _) = installation.executer(&["touches", "adapter", "--profil", PROFIL, "--disposition", "dvorak"]);
    assert_eq!(code, CODE_LIGNE_DE_COMMANDE);
}

#[test]
fn touches_refusees_en_administrateur_sans_rien_ecrire() {
    let installation = installation("touches-admin");
    let verrou = commun::verrou_unique();
    let relever = |_: &jlvi_core::profils::Profil,
                   _: &jlvi_core::config::Config,
                   _: &mut jlvi_core::empreintes::CacheEmpreintes|
     -> jlvi_core::gardes::EtatPc { panic!("rien n'est relevé en administrateur") };
    let systeme = Systeme {
        config_par_defaut: None,
        relever: &relever,
        verrou_partie: &verrou,
        est_eleve: || Some(true),
    };
    let arguments = installation.arguments(&[
        "touches",
        "modifier",
        "--profil",
        PROFIL,
        "--cle",
        "Headlights",
        "--valeur",
        "J",
    ]);
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = executer(&arguments, &systeme, &mut sortie, &mut erreur);
    assert_eq!(code, CODE_REFUS);
    assert!(String::from_utf8(erreur).unwrap().contains("administrateur"));
    assert!(!installation.racine.join("touches").exists());
}
