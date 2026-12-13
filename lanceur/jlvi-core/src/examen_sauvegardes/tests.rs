//! Tests de l'examen des conteneurs de sauvegarde : fausses sauvegardes écrites dans `%TEMP%`, au format de la couche
//! (cas repris des tests de `save_import.rs` de vodka 0.7.0, réécrits).

use super::*;

use std::fs::File;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// Dossier temporaire propre à un test, sous `%TEMP%`, retiré à la fin du test.
struct DossierTemp(PathBuf);

impl DossierTemp {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU32 = AtomicU32::new(0);
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let chemin = std::env::temp_dir().join(format!("jlvi-examen-{}-{rang}-{nom}", std::process::id()));
        assert!(chemin.starts_with(std::env::temp_dir()));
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

/// Le dossier `<utilisateur>\<configuration>` des conteneurs, sous le dossier de données `donnees`.
fn configuration(donnees: &Path) -> PathBuf {
    donnees
        .join(DOSSIER_TITRE)
        .join(DOSSIER_SAUVEGARDES)
        .join("0009000000000001")
        .join("default")
}

/// Manifeste au format de la couche : nom, nom affiché, puis les blobs, chacun précédé de sa longueur.
fn manifeste(nom: &str, affiche: &str, blobs: &[&str]) -> Vec<u8> {
    let mut octets = Vec::new();
    for chaine in [nom, affiche].into_iter().chain(blobs.iter().copied()) {
        octets.extend_from_slice(&u32::try_from(chaine.len()).unwrap().to_le_bytes());
        octets.extend_from_slice(chaine.as_bytes());
    }
    octets
}

/// Une version complète `version` du conteneur `nom` : manifeste, nombre de blobs et blobs `0`, `1`…
fn ecrire_version(configuration: &Path, nom: &str, version: &str, blobs: &[&str]) -> PathBuf {
    let dossier = configuration.join(nom_de_dossier_du_conteneur(nom)).join(version);
    let noms: Vec<String> = (0..blobs.len()).map(|rang| format!("blob{rang}")).collect();
    let noms: Vec<&str> = noms.iter().map(String::as_str).collect();
    ecrire(&dossier.join(MANIFESTE), &manifeste(nom, "", &noms));
    ecrire(
        &dossier.join(NOMBRE_DE_BLOBS),
        &u32::try_from(blobs.len()).unwrap().to_le_bytes(),
    );
    for (rang, blob) in blobs.iter().enumerate() {
        ecrire(&dossier.join(rang.to_string()), blob.as_bytes());
    }
    dossier
}

/// Date de modification d'un fichier, posée à `secondes` depuis 1970.
fn dater(chemin: &Path, secondes: u64) {
    let fichier = File::options().write(true).open(chemin).unwrap();
    fichier
        .set_modified(UNIX_EPOCH + Duration::from_secs(secondes))
        .unwrap();
}

/// Chemin relatif, dossier ou non, taille et date de chaque élément : l'examen ne doit rien changer.
fn etat(dossier: &Path) -> Vec<(PathBuf, bool, u64, SystemTime)> {
    let mut sortie = Vec::new();
    let mut a_voir = vec![dossier.to_path_buf()];
    while let Some(courant) = a_voir.pop() {
        for entree in fs::read_dir(&courant).unwrap() {
            let chemin = entree.unwrap().path();
            let meta = fs::symlink_metadata(&chemin).unwrap();
            if meta.is_dir() {
                a_voir.push(chemin.clone());
            }
            sortie.push((
                chemin.strip_prefix(dossier).unwrap().to_path_buf(),
                meta.is_dir(),
                meta.len(),
                meta.modified().unwrap(),
            ));
        }
    }
    sortie.sort_by(|a, b| a.0.cmp(&b.0));
    sortie
}

#[test]
fn sans_dossier_de_sauvegardes_l_examen_est_vide() {
    let temp = DossierTemp::nouveau("vide");
    assert_eq!(examiner(temp.chemin()).unwrap(), Examen::default());
    // Un dossier du titre sans `saves`, ou un fichier à la place de `saves` : rien à examiner.
    ecrire(
        &temp.chemin().join(DOSSIER_TITRE).join("settings.ini"),
        b"upscaler=dlss\n",
    );
    assert_eq!(examiner(temp.chemin()).unwrap(), Examen::default());
    ecrire(
        &temp.chemin().join(DOSSIER_TITRE).join(DOSSIER_SAUVEGARDES),
        b"pas un dossier",
    );
    assert_eq!(examiner(temp.chemin()).unwrap(), Examen::default());
    // Un dossier de données absent aussi.
    assert_eq!(examiner(&temp.chemin().join("absent")).unwrap(), Examen::default());
}

#[test]
fn une_histoire_complete_est_comptee_avec_sa_date() {
    let temp = DossierTemp::nouveau("histoire");
    let configuration = configuration(temp.chemin());
    let version = ecrire_version(&configuration, "SARC0001", "v1", &["histoire"]);
    dater(&version.join(MANIFESTE), 1_765_000_000);
    let examen = examiner(temp.chemin()).unwrap();
    assert_eq!(
        examen,
        Examen {
            histoires: 1,
            plus_recente: Some(1_765_000_000),
            inutilisables: Vec::new(),
        }
    );
}

#[test]
fn un_bon_conteneur_ne_masque_pas_les_conteneurs_abimes() {
    // Cas de vodka 0.7.0 (#886) : une histoire lisible à côté d'un `Player` dont la seule version commise est coupée
    // (la suivante n'est pas commise) et d'un `SARC0000` à qui il manque un blob.
    let temp = DossierTemp::nouveau("abimes");
    let configuration = configuration(temp.chemin());
    ecrire_version(&configuration, "SARC0001", "v1", &["histoire"]);
    let player = ecrire_version(&configuration, "Player", "v2", &["reglages"]);
    ecrire(&player.join(MANIFESTE), b"torn");
    ecrire_version(&configuration, "Player", "v3.new", &["pas commise"]);
    let emplacement = ecrire_version(&configuration, "SARC0000", "v1", &["histoire", "suite"]);
    fs::remove_file(emplacement.join("1")).unwrap();

    let avant = etat(temp.chemin());
    let examen = examiner(temp.chemin()).unwrap();
    assert_eq!(examen.inutilisables, ["Player", "SARC0000"]);
    assert_eq!(examen.histoires, 1);
    // L'examen ne fait que lire.
    assert_eq!(etat(temp.chemin()), avant);
}

#[test]
fn une_version_coupee_laisse_prendre_la_precedente() {
    let temp = DossierTemp::nouveau("repli");
    let configuration = configuration(temp.chemin());
    ecrire_version(&configuration, "SARC0002", "v1", &["ancienne"]);
    let coupee = ecrire_version(&configuration, "SARC0002", "v2", &["nouvelle"]);
    fs::remove_file(coupee.join("0")).unwrap();
    let examen = examiner(temp.chemin()).unwrap();
    assert!(examen.inutilisables.is_empty(), "{examen:?}");
    assert_eq!(examen.histoires, 1);
}

#[test]
fn versions_coupees_reconnues_comme_la_couche() {
    let cas: [(&str, fn(&Path)); 5] = [
        // Nombre de blobs différent du manifeste (manifeste coupé juste à la fin d'un nom, #528).
        ("compte", |version: &Path| {
            ecrire(&version.join(NOMBRE_DE_BLOBS), &2u32.to_le_bytes());
        }),
        // Manifeste d'un autre conteneur.
        ("autre", |version: &Path| {
            ecrire(&version.join(MANIFESTE), &manifeste("SARC0009", "", &["blob0"]));
        }),
        // Manifeste absent.
        ("absent", |version: &Path| {
            fs::remove_file(version.join(MANIFESTE)).unwrap()
        }),
        // Manifeste coupé au milieu d'une chaîne.
        ("coupe", |version: &Path| {
            let octets = manifeste("SARC0003", "", &["blob0"]);
            ecrire(&version.join(MANIFESTE), &octets[..octets.len() - 2]);
        }),
        // Un dossier à la place d'un blob.
        ("blob", |version: &Path| {
            fs::remove_file(version.join("0")).unwrap();
            fs::create_dir(version.join("0")).unwrap();
        }),
    ];
    for (nom, abimer) in cas {
        let temp = DossierTemp::nouveau(nom);
        let configuration = configuration(temp.chemin());
        let version = ecrire_version(&configuration, "SARC0003", "v1", &["histoire"]);
        abimer(&version);
        let examen = examiner(temp.chemin()).unwrap();
        assert_eq!(examen.inutilisables, ["SARC0003"], "{nom}");
        assert_eq!(examen.histoires, 0, "{nom}");
    }
}

#[test]
fn une_version_sans_fichier_blobs_reste_lisible() {
    // Les versions écrites avant vodka 0.7.0 n'ont pas le fichier `blobs`.
    let temp = DossierTemp::nouveau("sans-compte");
    let configuration = configuration(temp.chemin());
    let version = ecrire_version(&configuration, "SARC0004", "v7", &["histoire"]);
    fs::remove_file(version.join(NOMBRE_DE_BLOBS)).unwrap();
    let examen = examiner(temp.chemin()).unwrap();
    assert!(examen.inutilisables.is_empty(), "{examen:?}");
    assert_eq!(examen.histoires, 1);
}

#[test]
fn conteneur_sans_version_commise_ni_histoire_vide() {
    let temp = DossierTemp::nouveau("sans-version");
    let configuration = configuration(temp.chemin());
    // Première écriture pas encore commise : seulement `v1.new`.
    ecrire_version(&configuration, "SARC0005", "v1.new", &["en cours"]);
    // Histoire au premier blob vide : lisible, mais pas une sauvegarde d'histoire.
    ecrire_version(&configuration, "SARC0006", "v1", &[""]);
    // Conteneur qui n'est pas une histoire.
    ecrire_version(&configuration, "Player", "v1", &["reglages"]);
    let examen = examiner(temp.chemin()).unwrap();
    assert_eq!(examen, Examen::default());
}

#[test]
fn un_fichier_a_la_place_d_un_conteneur_le_bloque() {
    let temp = DossierTemp::nouveau("fichier");
    let configuration = configuration(temp.chemin());
    ecrire(
        &configuration.join(nom_de_dossier_du_conteneur("SARC0007")),
        b"pas un dossier",
    );
    // Une copie de secours au suffixe semblable n'occupe pas le chemin du conteneur : elle est ignorée.
    ecrire(&configuration.join("SARC0008~0123456789abcdef"), b"copie");
    let examen = examiner(temp.chemin()).unwrap();
    assert_eq!(examen.inutilisables, ["SARC0007"]);
}

#[test]
fn ancien_format_lu_et_verifie() {
    let temp = DossierTemp::nouveau("ancien");
    let configuration = configuration(temp.chemin());
    // Histoire de l'ancien format, avec son nom affiché : lisible, datée de son blob non vide le plus récent.
    let ancien = configuration.join("SARC0010");
    ecrire(&ancien.join("save"), b"histoire");
    ecrire(&ancien.join("extra"), b"");
    ecrire(&ancien.join(NOM_AFFICHE_ANCIEN), "Chapitre 3".as_bytes());
    dater(&ancien.join("save"), 1_700_000_000);
    // Nom affiché illisible (pas de l'UTF-8) : tout le dossier est inutilisable.
    let abime = configuration.join("SARC0011");
    ecrire(&abime.join("save"), b"histoire");
    ecrire(&abime.join(NOM_AFFICHE_ANCIEN), &[0xff, 0xfe, 0x00]);
    // Un dossier au nom qui n'est ni Player ni SARC suivi de quatre chiffres est ignoré.
    ecrire(&configuration.join("Divers").join("x"), b"");
    let examen = examiner(temp.chemin()).unwrap();
    assert_eq!(examen.inutilisables, ["SARC0011"]);
    assert_eq!(examen.histoires, 1);
    assert_eq!(examen.plus_recente, Some(1_700_000_000));
}

#[test]
fn ancien_format_remplace_par_une_version_complete_compte_une_fois() {
    let temp = DossierTemp::nouveau("migre");
    let configuration = configuration(temp.chemin());
    ecrire(&configuration.join("SARC0012").join("save"), b"avant migration");
    ecrire_version(&configuration, "SARC0012", "v1", &["apres migration"]);
    let examen = examiner(temp.chemin()).unwrap();
    assert!(examen.inutilisables.is_empty(), "{examen:?}");
    assert_eq!(examen.histoires, 1);
}

#[test]
fn la_plus_recente_des_histoires_est_retenue() {
    let temp = DossierTemp::nouveau("recente");
    let configuration = configuration(temp.chemin());
    for (nom, date) in [
        ("SARC0001", 1_700_000_000),
        ("SARC0002", 1_765_000_000),
        ("SARC0003", 1_720_000_000),
    ] {
        let version = ecrire_version(&configuration, nom, "v1", &["histoire"]);
        dater(&version.join(MANIFESTE), date);
    }
    // Un second utilisateur compte aussi.
    let autre = temp
        .chemin()
        .join(DOSSIER_TITRE)
        .join(DOSSIER_SAUVEGARDES)
        .join("0009000000000002")
        .join("default");
    ecrire_version(&autre, "SARC0001", "v1", &["histoire"]);
    let examen = examiner(temp.chemin()).unwrap();
    assert_eq!(examen.histoires, 4);
    assert!(examen.plus_recente.unwrap() >= 1_765_000_000);
}

#[test]
fn noms_comme_la_couche() {
    // FNV-1a 64 bits : vecteur de référence de « a ».
    assert_eq!(nom_de_dossier_du_conteneur("a"), "a~af63dc4c8601ec8c");
    assert!(nom_de_dossier_du_conteneur("SARC0001").starts_with("SARC0001~"));
    assert_eq!(nom_de_fichier("SARC/0001.x"), "SARC%2F0001%2Ex");
    // Partie lisible coupée à 100 caractères.
    let long = "x".repeat(150);
    assert_eq!(nom_de_dossier_du_conteneur(&long).len(), 100 + 1 + 16);
    assert_eq!(nom_ancien("SARC0001").as_deref(), Some("SARC0001"));
    assert_eq!(nom_ancien("Player%2Fbis").as_deref(), Some("Player/bis"));
    assert_eq!(nom_ancien("a%41"), None);
    assert_eq!(nom_ancien("notes.txt"), None);
    assert_eq!(nom_de_sauvegarde_ancienne("SARC12345"), None);
    assert_eq!(nom_de_sauvegarde_ancienne("Player").as_deref(), Some("Player"));
    assert_eq!(nom_versionne("SARC0001~0123456789abcdef"), Some("SARC0001"));
    assert_eq!(nom_versionne("SARC0001~0123"), None);
    assert_eq!(numero_de_version("v1"), Some(1));
    assert_eq!(numero_de_version("v42"), Some(42));
    for refuse in ["v0", "v09", "v3.new", "v", "1", "vx"] {
        assert_eq!(numero_de_version(refuse), None, "{refuse}");
    }
    assert_eq!(
        lire_manifeste(&manifeste("SARC0001", "Chapitre", &["a", "b"])),
        Some(Manifeste {
            nom: "SARC0001".into(),
            blobs: vec!["a".into(), "b".into()],
        })
    );
    assert_eq!(lire_manifeste(&manifeste("seul", "", &[])[..8]), None);
}

#[test]
fn dates_affichees() {
    assert_eq!(date_et_heure(0, 0), Some(("01/01/1970".to_owned(), "00:00".to_owned())));
    let secondes = secondes_de_l_horodatage("20261212-210400").unwrap();
    assert_eq!(
        date_et_heure(u64::try_from(secondes).unwrap(), 3600),
        Some(("12/12/2026".to_owned(), "22:04".to_owned()))
    );
    // Aller-retour avec le module journal.
    for instant in [0u64, 951_782_400, 1_765_000_000, 4_102_444_799] {
        let texte = journal::Horodatage::depuis_unix_utc(instant).pour_nom_de_fichier();
        assert_eq!(
            secondes_de_l_horodatage(&texte),
            Some(i64::try_from(instant).unwrap()),
            "{texte}"
        );
    }
    assert_eq!(secondes_de_l_horodatage("2026-12-12"), None);
    assert_eq!(arrondi_au_quart_d_heure(3598), 3600);
    assert_eq!(arrondi_au_quart_d_heure(-3602), -3600);
    assert_eq!(arrondi_au_quart_d_heure(1799), 1800);
    assert_eq!(arrondi_au_quart_d_heure(0), 0);
    // Une date avant 1970 une fois décalée n'est pas affichée.
    assert_eq!(date_et_heure(0, -3600), None);
    assert!(date_et_heure_locales(1_765_000_000).is_some());
}
