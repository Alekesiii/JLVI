//! Tas de shaders NVIDIA relu dans le dernier journal de partie d'un profil
//! ([`jlvi_core::diagnostic::lire_tas_shaders`]), sur des journaux inventés écrits dans un dossier temporaire. Ce test
//! est ici, et non dans `diagnostic.rs`, parce que ce module ne doit contenir aucune écriture, même de test.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use jlvi_core::diagnostic::{LectureTasShaders, TasShaders, lire_tas_shaders};

const NB: char = '\u{a0}';

/// Dossier temporaire sous `%TEMP%`, retiré à la fin du test.
struct Temporaire(PathBuf);

impl Temporaire {
    fn nouveau(nom: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let chemin = std::env::temp_dir().join(format!("jlvi-tas-{nom}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }

    fn chemin(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn tas_shaders_du_dernier_journal_du_profil() {
    let dossier = Temporaire::nouveau("journaux");
    let journaux = dossier.chemin();
    let ecrire = |nom: &str, lignes: &[&str]| fs::write(journaux.join(nom), lignes.join("\n")).expect(nom);
    // Le plus ancien journal de G7 parle d'un tas par défaut ; le plus récent (même seconde, rang 2) dit qu'il est
    // réglé. Une ligne écrite par JLVI, un autre profil plus récent et les autres fichiers ne comptent pas.
    ecrire(
        "G7-20261210-125100.log",
        &["nvidia         shader heap: 512 MiB, the driver's default"],
    );
    ecrire("G7-20261211-210405.log", &["INFO démarrage"]);
    ecrire(
        "G7-20261211-210405-2.log",
        &[
            "[jlvi:debut] 2026-12-11T21:04:05Z",
            "[jlvi] NVIDIA driver profile: the shader heap setting could not be written",
            "INFO démarrage",
            "INFO larp_gpu::pilote: NVIDIA driver profile: the shader heap setting is set value=0x40000000",
        ],
    );
    ecrire(
        "H6-20261212-080000.log",
        &["WARN NVIDIA driver profile: the shader heap setting is not set, and writing it needs administrator rights"],
    );
    ecrire(
        "jlvi.log",
        &["NVIDIA driver profile: the shader heap setting could not be written"],
    );
    ecrire("parties.csv", &["profil,date"]);

    let lu = lire_tas_shaders(journaux, "G7");
    assert_eq!(
        lu,
        LectureTasShaders::Lu {
            journal: "G7-20261211-210405-2.log".to_owned(),
            ligne: 4,
            etat: TasShaders::Regle { taille_mo: None },
        }
    );
    assert!(!lu.a_regler());
    let ligne = lu.ligne("larp.exe");
    assert_eq!(ligne.libelle, "Tas de shaders NVIDIA");
    assert_eq!(
        ligne.valeur,
        "réglé dans le profil du pilote · pour larp.exe, d'après G7-20261211-210405-2.log"
    );
    assert!(ligne.connue);

    let h6 = lire_tas_shaders(journaux, "H6");
    assert!(h6.a_regler());
    assert_eq!(
        h6.ligne("jlvi.exe").valeur,
        format!(
            "non réglé{NB}: l'écrire demande les droits d'administrateur · pour jlvi.exe, d'après \
             H6-20261212-080000.log"
        )
    );

    // Un journal qui n'en dit rien ; aucun journal pour ce profil ; un dossier des journaux absent.
    ecrire("G7-20261213-090000.log", &["INFO démarrage", "INFO fin"]);
    let absent = lire_tas_shaders(journaux, "G7");
    assert_eq!(
        absent,
        LectureTasShaders::Absent {
            journal: "G7-20261213-090000.log".to_owned()
        }
    );
    assert!(!absent.ligne("larp.exe").connue);
    assert!(absent.ligne("larp.exe").valeur.contains("G7-20261213-090000.log"));
    assert_eq!(lire_tas_shaders(journaux, "VODKA"), LectureTasShaders::AucunJournal);
    assert_eq!(
        lire_tas_shaders(&journaux.join("absent"), "G7"),
        LectureTasShaders::AucunJournal
    );
    assert_eq!(
        LectureTasShaders::AucunJournal.ligne("larp.exe").valeur,
        format!("aucune partie jouée avec ce profil{NB}: rien à relire")
    );
    let taille = LectureTasShaders::Lu {
        journal: "G7.log".to_owned(),
        ligne: 1,
        etat: TasShaders::Regle { taille_mo: Some(2048) },
    };
    assert_eq!(
        taille.ligne("larp-111-nvidia-memfix.exe").valeur,
        format!("réglé à 2{NB}048{NB}Mo · pour larp-111-nvidia-memfix.exe, d'après G7.log")
    );
    let defaut = LectureTasShaders::Lu {
        journal: "G7.log".to_owned(),
        ligne: 1,
        etat: TasShaders::ParDefaut { taille_mo: 512 },
    };
    assert!(defaut.a_regler());
    assert_eq!(
        defaut.ligne("larp.exe").valeur,
        format!("taille par défaut du pilote (512{NB}Mo) · pour larp.exe, d'après G7.log")
    );
}
