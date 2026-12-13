//! Tests du mode portable. Tout se passe dans des dossiers temporaires de `%TEMP%` : le « jeu » n'est qu'un fichier
//! vide nommé comme l'exe du titre, le « paquet » un fichier vide nommé comme l'exe d'une couche, et les autres
//! lanceurs comme Windows sont de faux dossiers donnés par l'[`Environnement`]. Aucun test ne lit le vrai
//! `%LOCALAPPDATA%` ni n'écrit hors de son dossier.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::chemins::tests::jonction;
use crate::config::essais::DossierTemporaire;
use crate::textes;

/// Crée `chemin` (fichier vide) et ses dossiers parents.
fn toucher(chemin: &Path) {
    fs::create_dir_all(chemin.parent().expect("parent")).expect("dossier");
    fs::write(chemin, b"").expect("fichier");
}

/// Copie de JLVI dans `dossier` (l'exe n'a pas besoin d'exister : seul son dossier compte), avec le marqueur.
fn copie_portable(dossier: &Path) -> PathBuf {
    toucher(&dossier.join(MARQUEUR));
    dossier.join("jlvi-lanceur.exe")
}

/// Environnement de test : l'exe donné, `%LOCALAPPDATA%` sous le dossier temporaire, aucun autre lanceur ni dossier
/// de Windows.
fn environnement(temporaire: &Path, exe: PathBuf) -> Environnement {
    Environnement {
        exe: Some(exe),
        local_app_data: Some(temporaire.join("Local").into_os_string()),
        autres_lanceurs: Vec::new(),
        dossiers_systeme: Vec::new(),
    }
}

fn refus(resultat: Result<Emplacement, Refus>) -> Refus {
    match resultat {
        Ok(emplacement) => panic!("un refus est attendu, emplacement accepté : {emplacement:?}"),
        Err(refus) => refus,
    }
}

/// Refus du mode portable : clé, aide propre au mode portable, raison dans le message, et rien de créé.
fn verifier_refus_portable(refus: &Refus, cle: &str, raison: Option<&str>, racine: &Path) {
    assert_eq!(refus.cle, cle, "{}", refus.message);
    assert_eq!(refus.aide, Some("aide.portable"), "{}", refus.message);
    if let Some(raison) = raison {
        assert!(refus.message.contains(&textes::texte(raison)), "{}", refus.message);
    }
    assert!(message_du_refus(refus).contains(MARQUEUR), "{}", message_du_refus(refus));
    assert!(!racine.exists(), "le dossier donnees ne doit pas être créé : {}", racine.display());
}

#[test]
fn cles_presentes_dans_les_deux_langues() {
    for cle in [
        "refus.racine",
        "refus.lien_sous_racine",
        "aide.racine",
        "aide.portable",
        "raison.dossier_systeme",
        "raison.localappdata_absente",
        "raison.localappdata_relatif",
        "raison.dans_dossier_jeu",
        "raison.dans_dossier_paquet",
        "raison.dossier_partage",
        "raison.dossier_protege",
    ] {
        assert!(textes::existe(cle), "clé absente : {cle}");
    }
    for langue in [textes::Langue::Francais, textes::Langue::Anglais] {
        let aide = textes::dans_la_langue(langue, || textes::texte("aide.portable"));
        assert!(aide.contains(MARQUEUR) && aide.contains(DOSSIER_DONNEES), "{langue:?} : {aide}");
    }
}

#[test]
fn sans_marqueur_racine_habituelle() {
    let dossier = DossierTemporaire::nouveau("portable-habituel");
    let t = dossier.chemin();
    let exe = t.join("JLVI").join("jlvi-lanceur.exe");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    let emplacement = emplacement_depuis(&environnement(t, exe)).expect("racine habituelle");
    let attendue = t.join("Local").join("JLVI");
    assert_eq!(emplacement, Emplacement::Habituel { racine: attendue.clone() });
    assert_eq!(emplacement.fichier_config(), attendue.join("jlvi.json"));
    assert!(!emplacement.est_portable());
    assert_eq!(emplacement.marqueur(), None);
    // Un dossier nommé comme le marqueur n'en est pas un.
    fs::create_dir_all(t.join("JLVI").join(MARQUEUR)).unwrap();
    let exe = t.join("JLVI").join("jlvi-lanceur.exe");
    assert!(!emplacement_depuis(&environnement(t, exe)).unwrap().est_portable());
    // Sans exe connu : racine habituelle.
    let mut sans_exe = environnement(t, PathBuf::new());
    sans_exe.exe = None;
    assert!(!emplacement_depuis(&sans_exe).unwrap().est_portable());
}

#[test]
fn localappdata_absente_ou_relative_refusee() {
    let dossier = DossierTemporaire::nouveau("portable-localappdata");
    let t = dossier.chemin();
    let mut env = environnement(t, t.join("jlvi-lanceur.exe"));
    env.local_app_data = None;
    let r = refus(emplacement_depuis(&env));
    assert_eq!(r.cle, "refus.racine");
    assert_eq!(r.aide, Some("aide.racine"));
    assert!(r.message.contains(&textes::texte("raison.localappdata_absente")), "{}", r.message);
    env.local_app_data = Some(r"relatif\AppData".into());
    let r = refus(emplacement_depuis(&env));
    assert!(r.message.contains(r"relatif\AppData"), "{}", r.message);
    // La raison suit la langue des textes.
    env.local_app_data = None;
    let anglais = textes::dans_la_langue(textes::Langue::Anglais, || refus(emplacement_depuis(&env)));
    assert!(anglais.message.contains("the LOCALAPPDATA variable is missing"), "{}", anglais.message);
}

#[test]
fn marqueur_a_cote_de_l_exe_met_les_donnees_a_cote() {
    let dossier = DossierTemporaire::nouveau("portable-marqueur");
    let t = dossier.chemin();
    let copie = t.join("Outils").join("JLVI");
    let exe = copie_portable(&copie);
    let emplacement = emplacement_depuis(&environnement(t, exe)).expect("mode portable accepté");
    let racine = copie.join(DOSSIER_DONNEES);
    assert_eq!(
        emplacement,
        Emplacement::Portable {
            racine: racine.clone(),
            marqueur: copie.join(MARQUEUR),
        }
    );
    assert!(emplacement.est_portable());
    assert_eq!(emplacement.racine(), racine);
    assert_eq!(emplacement.fichier_config(), racine.join("jlvi.json"));
    assert_eq!(emplacement.marqueur(), Some(copie.join(MARQUEUR).as_path()));
    // Rien n'est créé : le dossier donnees vient à la première écriture, après les gardes.
    assert!(!racine.exists());
    // Un dossier donnees déjà là, avec un jlvi.json sans dossier protégé : toujours accepté.
    fs::create_dir_all(&racine).unwrap();
    fs::write(
        racine.join("jlvi.json"),
        format!(r#"{{ "format": 1, "racine": {} }}"#, json(&racine)),
    )
    .unwrap();
    let exe = copie.join("jlvi-launcher.exe");
    assert!(emplacement_depuis(&environnement(t, exe)).unwrap().est_portable());
}

#[test]
fn copie_dans_le_dossier_du_jeu_refusee() {
    let dossier = DossierTemporaire::nouveau("portable-jeu");
    let t = dossier.chemin();
    let jeu = t.join("Jeux").join("GTA6");
    toucher(&jeu.join(recherche::EXE_DU_TITRE));
    // Dans un sous-dossier du jeu, puis à côté de l'exe du titre.
    for copie in [jeu.join("JLVI"), jeu.clone()] {
        let exe = copie_portable(&copie);
        let r = refus(emplacement_depuis(&environnement(t, exe)));
        verifier_refus_portable(&r, "refus.racine", Some("raison.dans_dossier_jeu"), &copie.join(DOSSIER_DONNEES));
    }
    // Le dossier du jeu cité par le jlvi.json déjà là, même si le reste de ce fichier est refusé.
    let ailleurs = t.join("Ailleurs");
    let exe = copie_portable(&ailleurs);
    toucher(&ailleurs.join(DOSSIER_DONNEES).join("jlvi.json"));
    fs::write(
        ailleurs.join(DOSSIER_DONNEES).join("jlvi.json"),
        format!(r#"{{ "format": 99, "dossier_du_jeu": {} }}"#, json(&ailleurs)),
    )
    .unwrap();
    let r = refus(emplacement_depuis(&environnement(t, exe)));
    assert_eq!(r.cle, "refus.racine", "{}", r.message);
    assert!(r.message.contains(&textes::texte("raison.dans_dossier_jeu")), "{}", r.message);
}

#[test]
fn copie_dans_un_paquet_refusee() {
    let dossier = DossierTemporaire::nouveau("portable-paquet");
    let t = dossier.chemin();
    // Paquet JLVI (jlvi.exe à plat) et paquet larp (bin\larp.exe).
    let jlvi = t.join("Couches").join("jlvi-0.2").join("Larp");
    toucher(&jlvi.join("jlvi.exe"));
    let larp = t.join("Couches").join("larp-1.3").join("Larp");
    toucher(&larp.join("bin").join("larp.exe"));
    for copie in [jlvi.join("outils"), larp.clone()] {
        let exe = copie_portable(&copie);
        let r = refus(emplacement_depuis(&environnement(t, exe)));
        verifier_refus_portable(&r, "refus.racine", Some("raison.dans_dossier_paquet"), &copie.join(DOSSIER_DONNEES));
    }
    // Les exe de JLVI eux-mêmes ne font pas d'un dossier un paquet.
    let propre = t.join("JLVI");
    toucher(&propre.join("jlvi-launcher.exe"));
    toucher(&propre.join("jlvi-lanceur.exe"));
    let exe = copie_portable(&propre);
    assert!(emplacement_depuis(&environnement(t, exe)).unwrap().est_portable());
}

#[test]
fn copie_dans_les_sauvegardes_ou_un_autre_lanceur_refusee() {
    let dossier = DossierTemporaire::nouveau("portable-sauvegardes");
    let t = dossier.chemin();
    // Dossier de données d'un autre lanceur (où il garde ses sauvegardes).
    let larp = t.join("Local").join("larp");
    let copie = larp.join("JLVI");
    let exe = copie_portable(&copie);
    let mut env = environnement(t, exe);
    env.autres_lanceurs = vec![larp.clone()];
    let r = refus(emplacement_depuis(&env));
    verifier_refus_portable(&r, "refus.racine", Some("raison.dossier_partage"), &copie.join(DOSSIER_DONNEES));
    // Dossier protégé (vraies sauvegardes) cité par le jlvi.json du dossier donnees.
    let sauvegardes = t.join("Sauvegardes");
    let copie = sauvegardes.join("JLVI");
    let exe = copie_portable(&copie);
    let racine = copie.join(DOSSIER_DONNEES);
    fs::create_dir_all(&racine).unwrap();
    fs::write(
        racine.join("jlvi.json"),
        format!(
            r#"{{ "format": 1, "racine": {}, "dossiers_proteges": [{}] }}"#,
            json(&racine),
            json(&sauvegardes)
        ),
    )
    .unwrap();
    let r = refus(emplacement_depuis(&environnement(t, exe)));
    assert_eq!(r.cle, "refus.racine", "{}", r.message);
    assert_eq!(r.aide, Some("aide.portable"));
    assert!(r.message.contains(&textes::texte("raison.dossier_protege")), "{}", r.message);
}

#[test]
fn copie_sous_windows_ou_program_files_refusee() {
    let dossier = DossierTemporaire::nouveau("portable-systeme");
    let t = dossier.chemin();
    let programmes = t.join("Program Files");
    let copie = programmes.join("JLVI");
    let exe = copie_portable(&copie);
    let mut env = environnement(t, exe);
    env.dossiers_systeme = vec![t.join("Windows"), programmes.clone()];
    let r = refus(emplacement_depuis(&env));
    verifier_refus_portable(&r, "refus.racine", Some("raison.dossier_systeme"), &copie.join(DOSSIER_DONNEES));
    // Un dossier voisin au nom proche n'est pas dedans.
    let voisin = t.join("Program Files Perso").join("JLVI");
    let exe = copie_portable(&voisin);
    env.exe = Some(exe);
    assert!(emplacement_depuis(&env).unwrap().est_portable());
}

#[test]
fn dossier_donnees_en_jonction_refuse() {
    let dossier = DossierTemporaire::nouveau("portable-jonction");
    let t = dossier.chemin();
    let ailleurs = t.join("Ailleurs");
    fs::create_dir_all(&ailleurs).unwrap();
    let copie = t.join("JLVI");
    let exe = copie_portable(&copie);
    let lien = copie.join(DOSSIER_DONNEES);
    jonction::creer(&lien, &ailleurs).expect("jonction (sans administrateur)");
    let resultat = emplacement_depuis(&environnement(t, exe));
    // La jonction est retirée avant toute assertion, sans suivre sa cible.
    let _ = fs::remove_dir(&lien);
    let r = refus(resultat);
    assert_eq!(r.cle, "refus.lien_sous_racine", "{}", r.message);
    assert_eq!(r.aide, Some("aide.portable"));
}

#[test]
fn exe_sur_le_reseau_ne_cherche_pas_de_marqueur() {
    let dossier = DossierTemporaire::nouveau("portable-reseau");
    let t = dossier.chemin();
    // Aucun accès : le chemin UNC n'est jamais ouvert, et la racine reste l'habituelle.
    let env = environnement(t, PathBuf::from(r"\\serveur-absent\partage\JLVI\jlvi-lanceur.exe"));
    let emplacement = emplacement_depuis(&env).expect("racine habituelle");
    assert!(!emplacement.est_portable());
    assert_eq!(emplacement.racine(), t.join("Local").join("JLVI"));
}

/// Chemin en texte JSON, entre guillemets.
fn json(chemin: &Path) -> String {
    serde_json::to_string(&chemin.to_string_lossy()).unwrap()
}
