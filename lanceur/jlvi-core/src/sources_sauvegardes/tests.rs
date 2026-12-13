//! Tests de la recherche des sources de sauvegardes : faux `%LOCALAPPDATA%`, `%APPDATA%` et dossier de jeu sous
//! `%TEMP%`, avec des sauvegardes au format de la couche (comme les tests d'`examen_sauvegardes`).

use super::*;

use std::fs::File;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, UNIX_EPOCH};

struct DossierTemp(PathBuf);

impl DossierTemp {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU32 = AtomicU32::new(0);
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let chemin = std::env::temp_dir().join(format!("jlvi-sources-{}-{rang}-{nom}", std::process::id()));
        assert!(chemin.starts_with(std::env::temp_dir()));
        let _ = fs::remove_dir_all(&chemin);
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }

    fn chemin(&self) -> &Path {
        &self.0
    }
}

impl Drop for DossierTemp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ecrire(chemin: &Path, contenu: &[u8]) {
    fs::create_dir_all(chemin.parent().unwrap()).unwrap();
    fs::write(chemin, contenu).unwrap();
}

/// Une histoire complète `SARC0001` (version `v1`, un blob non vide) dans le dossier de données `donnees`, datée de
/// `secondes` depuis 1970.
fn histoire(donnees: &Path, secondes: u64) {
    let dossier = donnees
        .join(examen_sauvegardes::DOSSIER_TITRE)
        .join(examen_sauvegardes::DOSSIER_SAUVEGARDES)
        .join("0009000000000001")
        .join("default")
        .join(examen_sauvegardes::nom_de_dossier_du_conteneur("SARC0001"))
        .join("v1");
    let mut manifeste = Vec::new();
    for chaine in ["SARC0001", "", "blob0"] {
        manifeste.extend_from_slice(&u32::try_from(chaine.len()).unwrap().to_le_bytes());
        manifeste.extend_from_slice(chaine.as_bytes());
    }
    ecrire(&dossier.join("manifest"), &manifeste);
    ecrire(&dossier.join("blobs"), &1u32.to_le_bytes());
    ecrire(&dossier.join("0"), b"histoire");
    let fichier = File::options().write(true).open(dossier.join("manifest")).unwrap();
    fichier
        .set_modified(UNIX_EPOCH + Duration::from_secs(secondes))
        .unwrap();
}

/// Arborescence de tous les fichiers sous `dossier`, avec taille et date : rien ne doit changer pendant la recherche.
fn etat(dossier: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut fichiers = Vec::new();
    let mut a_voir = vec![dossier.to_path_buf()];
    while let Some(courant) = a_voir.pop() {
        for entree in fs::read_dir(&courant).unwrap() {
            let entree = entree.unwrap();
            let meta = entree.metadata().unwrap();
            if meta.is_dir() {
                a_voir.push(entree.path());
            } else {
                fichiers.push((entree.path(), meta.len(), meta.modified().unwrap()));
            }
        }
    }
    fichiers.sort();
    fichiers
}

#[test]
fn sources_des_autres_lanceurs_classees_de_la_plus_recente() {
    let temp = DossierTemp::nouveau("classement");
    let local = temp.chemin().join("Local");
    let itinerant = temp.chemin().join("Roaming");
    let jeu = temp.chemin().join("Jeux").join("GTA6");
    // larp : son dossier, puis data ; LarpCity : un sous-dossier, puis data ; vodka : son dossier sous le faux APPDATA.
    histoire(&local.join("larp").join("data"), 1_700_000_000);
    histoire(&local.join("LarpCity").join("v3").join("data"), 1_765_000_000);
    histoire(&itinerant.join(DOSSIER_VODKA), 1_750_000_000);
    histoire(&jeu.join("data"), 1_760_000_000);
    // Un dossier sans mot de lanceur n'est pas ouvert, même avec des sauvegardes.
    histoire(&local.join("AutreJeu").join("data"), 1_766_000_000);
    // Un dossier de lanceur sans sauvegarde d'histoire n'est pas proposé.
    fs::create_dir_all(local.join("victory").join("data").join("7952987A").join("saves")).unwrap();
    let avant = etat(temp.chemin());

    let emplacements = Emplacements {
        local: Some(local.clone()),
        itinerant: Some(itinerant.clone()),
        jeux: vec![jeu.clone()],
    };
    let sources = chercher(&emplacements, &[]);
    let dossiers: Vec<&Path> = sources.iter().map(|source| source.dossier.as_path()).collect();
    assert_eq!(
        dossiers,
        [
            local.join("LarpCity").join("v3").join("data").as_path(),
            jeu.join("data").as_path(),
            itinerant.join(DOSSIER_VODKA).as_path(),
            local.join("larp").join("data").as_path(),
        ]
    );
    assert!(sources.iter().all(|source| source.examen.histoires == 1));
    assert_eq!(sources[0].examen.plus_recente, Some(1_765_000_000));
    // Lecture seule.
    assert_eq!(etat(temp.chemin()), avant);
}

#[test]
fn la_racine_de_jlvi_n_est_jamais_proposee() {
    let temp = DossierTemp::nouveau("racine");
    let local = temp.chemin().join("Local");
    // Racine de JLVI sous %LOCALAPPDATA%, avec la copie d'un profil, et un dossier dont le nom contient « larp ».
    let racine = local.join("JLVI-larp");
    histoire(&racine.join("donnees").join("G7"), 1_765_000_000);
    histoire(&racine.join("data"), 1_765_000_000);
    histoire(&local.join("larp").join("data"), 1_700_000_000);
    let emplacements = Emplacements {
        local: Some(local.clone()),
        itinerant: None,
        jeux: Vec::new(),
    };
    let sources = chercher(&emplacements, &[racine.clone()]);
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].dossier, local.join("larp").join("data"));
    // Sans exclusion, la racine serait proposée : c'est bien l'exclusion qui la retire.
    assert_eq!(chercher(&emplacements, &[]).len(), 2);
}

#[test]
fn un_meme_dossier_n_est_propose_qu_une_fois() {
    let temp = DossierTemp::nouveau("doublon");
    let local = temp.chemin().join("Local");
    histoire(&local.join("larp").join("data"), 1_700_000_000);
    let emplacements = Emplacements {
        local: Some(local.clone()),
        itinerant: None,
        // Le même dossier, par le dossier « jeu » d'un profil, autrement écrit.
        jeux: vec![PathBuf::from(format!("{}\\LARP\\.", local.display()))],
    };
    let sources = chercher(&emplacements, &[]);
    assert_eq!(sources.len(), 1);
}

#[test]
fn emplacements_absents_ou_illisibles() {
    let temp = DossierTemp::nouveau("absents");
    let emplacements = Emplacements {
        local: Some(temp.chemin().join("n-existe-pas")),
        itinerant: Some(temp.chemin().join("non-plus")),
        jeux: vec![temp.chemin().join("jeu-absent")],
    };
    assert!(chercher(&emplacements, &[]).is_empty());
    assert!(chercher(&Emplacements::default(), &[]).is_empty());
}

#[cfg(windows)]
#[test]
fn une_jonction_n_est_pas_suivie() {
    let temp = DossierTemp::nouveau("jonction");
    let local = temp.chemin().join("Local");
    let ailleurs = temp.chemin().join("ailleurs");
    histoire(&ailleurs, 1_765_000_000);
    fs::create_dir_all(local.join("larp")).unwrap();
    let jonction = local.join("larp").join("data");
    crate::chemins::tests::jonction::creer(&jonction, &ailleurs).unwrap();
    assert_eq!(examen_sauvegardes::examiner(&jonction).unwrap().histoires, 1);
    let emplacements = Emplacements {
        local: Some(local.clone()),
        itinerant: None,
        jeux: Vec::new(),
    };
    assert!(chercher(&emplacements, &[]).is_empty());
    // La jonction est retirée sans toucher à sa cible.
    fs::remove_dir(&jonction).unwrap();
    assert_eq!(examen_sauvegardes::examiner(&ailleurs).unwrap().histoires, 1);
}

#[test]
fn cles_de_chemins_windows() {
    assert_eq!(cle(Path::new(r"C:\Jeux\Copies\Larp\data")), cle(Path::new(r"c:\jeux\copies\LARP\.\data")));
    assert_eq!(cle(Path::new(r"C:\a\b\..\c")), cle(Path::new(r"C:\a\c")));
    assert!(sous(&cle(Path::new(r"C:\JLVI\donnees\G7")), &cle(Path::new(r"C:\JLVI"))));
    assert!(sous(&cle(Path::new(r"C:\JLVI")), &cle(Path::new(r"C:\JLVI"))));
    assert!(!sous(&cle(Path::new(r"C:\JLVI-bis")), &cle(Path::new(r"C:\JLVI"))));
    assert!(!sous(&cle(Path::new(r"C:\x")), ""));
}

#[test]
fn resume_dans_la_langue_des_textes() {
    let aucune = resume(&Examen::default());
    assert_eq!(aucune, texte("import.histoires.aucune"));
    let une = resume(&Examen {
        histoires: 3,
        plus_recente: None,
        inutilisables: Vec::new(),
    });
    assert_eq!(une, texte_avec("import.histoires.nombre", &[("nombre", "3")]));
    let datee = resume(&Examen {
        histoires: 2,
        plus_recente: Some(1_765_000_000),
        inutilisables: Vec::new(),
    });
    assert!(datee.contains('2'), "{datee}");
    assert_ne!(datee, une);
}
