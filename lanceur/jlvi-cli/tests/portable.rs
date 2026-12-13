//! Mode portable de `jlvi-launcher.exe`, lancé comme un vrai processus : l'exe est copié dans un dossier temporaire de
//! `%TEMP%`, à côté de `jlvi-portable.txt`. Aucun test ne lit les réglages de l'utilisateur : chaque copie a son
//! marqueur, et lit donc `donnees\jlvi.json` à côté d'elle, ou s'arrête sur un refus avant de rien lire ; le « jeu »
//! n'est qu'un fichier vide nommé comme l'exe du titre.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use jlvi_core::machine::recherche::EXE_DU_TITRE;
use jlvi_core::portable::{DOSSIER_DONNEES, MARQUEUR};

/// Dossier temporaire retiré à la fin du test.
struct Temporaire(PathBuf);

impl Temporaire {
    fn nouveau(nom: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let chemin = std::env::temp_dir().join(format!("jlvi-cli-portable-{nom}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Copie de `jlvi-launcher.exe` dans `dossier`, avec le marqueur du mode portable à côté.
fn copie_portable(dossier: &Path) -> PathBuf {
    fs::create_dir_all(dossier).unwrap();
    let exe = dossier.join("jlvi-launcher.exe");
    fs::copy(env!("CARGO_BIN_EXE_jlvi-launcher"), &exe).expect("copie de jlvi-launcher.exe");
    fs::write(dossier.join(MARQUEUR), "").unwrap();
    exe
}

fn lancer(exe: &Path, arguments: &[&str]) -> Output {
    Command::new(exe)
        .args(["--langue", "fr"])
        .args(arguments)
        .output()
        .expect("la copie de jlvi-launcher.exe doit se lancer")
}

fn texte(octets: &[u8]) -> String {
    String::from_utf8(octets.to_vec()).expect("sortie en UTF-8")
}

fn tout(sortie: &Output) -> String {
    format!(
        "code {:?}\n--- sortie ---\n{}\n--- erreur ---\n{}",
        sortie.status.code(),
        texte(&sortie.stdout),
        texte(&sortie.stderr)
    )
}

#[test]
fn marqueur_a_cote_de_l_exe_donne_la_racine_donnees() {
    let t = Temporaire::nouveau("accepte");
    let copie = t.0.join("JLVI");
    let exe = copie_portable(&copie);
    let sortie = lancer(&exe, &["profils"]);
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let attendu = copie.join(DOSSIER_DONNEES).join("profils");
    assert!(
        texte(&sortie.stdout).contains(&attendu.display().to_string()),
        "profils de {} attendus\n{}",
        attendu.display(),
        tout(&sortie)
    );
    // Lister les profils n'écrit rien, pas même le dossier donnees.
    assert!(!copie.join(DOSSIER_DONNEES).exists());
}

#[test]
fn copie_portable_dans_le_dossier_du_jeu_refusee_sans_rien_ecrire() {
    let t = Temporaire::nouveau("jeu");
    let jeu = t.0.join("Jeu");
    fs::create_dir_all(&jeu).unwrap();
    fs::write(jeu.join(EXE_DU_TITRE), "").unwrap();
    let copie = jeu.join("JLVI");
    let exe = copie_portable(&copie);
    for arguments in [&["profils"][..], &["--version"], &["essai", "--profil", "TEST"]] {
        let sortie = lancer(&exe, arguments);
        assert_eq!(sortie.status.code(), Some(3), "{arguments:?}\n{}", tout(&sortie));
        let erreur = texte(&sortie.stderr);
        assert!(erreur.contains("dans le dossier du jeu"), "{arguments:?}\n{}", tout(&sortie));
        assert!(erreur.contains(MARQUEUR), "l'aide du mode portable suit le refus\n{}", tout(&sortie));
        assert!(sortie.stdout.is_empty(), "{}", tout(&sortie));
        assert!(!copie.join(DOSSIER_DONNEES).exists(), "rien ne doit être écrit");
    }
    // --config choisit lui-même les réglages : le mode portable n'est pas en jeu.
    let ailleurs = t.0.join("Ailleurs");
    fs::create_dir_all(&ailleurs).unwrap();
    let ailleurs_texte = ailleurs.display().to_string();
    let sortie = lancer(&exe, &["--config", &ailleurs_texte, "profils"]);
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(!copie.join(DOSSIER_DONNEES).exists());
}
