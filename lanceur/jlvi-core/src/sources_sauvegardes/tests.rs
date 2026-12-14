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
        ..Emplacements::default()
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
        ..Emplacements::default()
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
        ..Emplacements::default()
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
        ..Emplacements::default()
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
        ..Emplacements::default()
    };
    assert!(chercher(&emplacements, &[]).is_empty());
    // La jonction est retirée sans toucher à sa cible.
    fs::remove_dir(&jonction).unwrap();
    assert_eq!(examen_sauvegardes::examiner(&ailleurs).unwrap().histoires, 1);
}

#[test]
fn cles_de_chemins_windows() {
    assert_eq!(
        cle(Path::new(r"C:\Jeux\Copies\Larp\data")),
        cle(Path::new(r"c:\jeux\copies\LARP\.\data"))
    );
    assert_eq!(cle(Path::new(r"C:\a\b\..\c")), cle(Path::new(r"C:\a\c")));
    assert!(sous(
        &cle(Path::new(r"C:\JLVI\donnees\G7")),
        &cle(Path::new(r"C:\JLVI"))
    ));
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

// ----- Emplacements de chaque lanceur (arborescences factices) ------------------------------------------------------

/// Écrit un fichier JSON (réglages d'un autre lanceur).
fn json(chemin: &Path, valeur: &serde_json::Value) {
    ecrire(chemin, serde_json::to_string_pretty(valeur).unwrap().as_bytes());
}

/// Les sources trouvées, en (dossier, lanceur), triées par dossier.
fn trouvees(emplacements: &Emplacements, exclus: &[PathBuf]) -> Vec<(PathBuf, Lanceur)> {
    let mut sources: Vec<(PathBuf, Lanceur)> = chercher(emplacements, exclus)
        .into_iter()
        .map(|source| (source.dossier, source.lanceur))
        .collect();
    sources.sort();
    sources
}

#[test]
fn chaque_lanceur_connu_est_reconnu_a_son_emplacement() {
    let temp = DossierTemp::nouveau("lanceurs");
    let local = temp.chemin().join("Local");
    let itinerant = temp.chemin().join("Roaming");
    let ailleurs = temp.chemin().join("Ailleurs");
    let mut attendues = Vec::new();
    let mut ajouter = |dossier: PathBuf, lanceur: Lanceur, secondes: u64| {
        histoire(&dossier, secondes);
        attendues.push((dossier, lanceur));
    };
    // larp.exe, vodka.exe, MiniXS ou larp-amd lancés seuls.
    ajouter(local.join("larp").join("data"), Lanceur::Larp, 1_700_000_001);
    // VIctory, FoxHound, MiniXS Launcher, et un deuxième profil du MiniXS Launcher.
    ajouter(local.join("victory").join("data"), Lanceur::Victory, 1_700_000_002);
    ajouter(
        local.join("victory").join("data-profile2"),
        Lanceur::Victory,
        1_700_000_003,
    );
    // Darner.
    ajouter(local.join("darner").join("data"), Lanceur::Darner, 1_700_000_004);
    // LarpCity rangé sous un dossier à son nom, et AmericasLauncher.
    ajouter(local.join("LarpCity").join("data"), Lanceur::LarpCity, 1_700_000_005);
    ajouter(
        local.join("AmericasLauncher").join("data"),
        Lanceur::Americas,
        1_700_000_006,
    );
    // vodka : son data par défaut sous APPDATA, et un dossier de données choisi dans ses réglages.
    let vodka = itinerant.join(DOSSIER_VODKA);
    ajouter(vodka.join("data"), Lanceur::Vodka, 1_700_000_007);
    let vodka_choisi = ailleurs.join("vodka-donnees");
    ajouter(vodka_choisi.clone(), Lanceur::Vodka, 1_700_000_008);
    let jeu_de_vodka = ailleurs.join("Jeu-vodka");
    ajouter(jeu_de_vodka.join("data"), Lanceur::Vodka, 1_700_000_009);
    json(
        &vodka.join(CONFIG_VODKA),
        &serde_json::json!({ "paths": {
            "dataDir": vodka_choisi.display().to_string(),
            "gameDir": jeu_de_vodka.display().to_string(),
        }}),
    );
    // vodka-rdna : son data par défaut.
    ajouter(
        itinerant.join(DOSSIER_VODKA_RDNA).join("data"),
        Lanceur::VodkaRdna,
        1_700_000_010,
    );
    // MiniXS Launcher : data_dir d'un profil, data_root_dir des réglages, et mode portable de son installation.
    let minixs_profil = ailleurs.join("minixs-profil");
    ajouter(minixs_profil.clone(), Lanceur::MiniXS, 1_700_000_011);
    let minixs_racine = ailleurs.join("minixs-racine");
    ajouter(minixs_racine.join("data"), Lanceur::MiniXS, 1_700_000_012);
    json(
        &local.join(DOSSIER_MINIXS).join(CONFIG_MINIXS),
        &serde_json::json!({
            "launch_settings": { "data_root_dir": minixs_racine.display().to_string() },
            "profiles": [
                { "id": "a", "settings": { "data_dir": minixs_profil.display().to_string() } },
                { "id": "b", "settings": { "data_dir": "relatif\\refuse" } },
            ],
        }),
    );
    ajouter(
        local
            .join("MiniXS Launcher")
            .join(DONNEES_PORTABLES_MINIXS)
            .join("data"),
        Lanceur::MiniXS,
        1_700_000_013,
    );
    // Paquet LarpCity ou larp-amd : data à côté de bin.
    let paquet = ailleurs.join("Larp");
    ajouter(paquet.join("data"), Lanceur::Paquet, 1_700_000_014);
    // Lanceur vodka : data du dossier du jeu.
    let jeu = ailleurs.join("GTA6");
    ajouter(jeu.join("data"), Lanceur::DossierDuJeu, 1_700_000_015);
    // LARP_DATA_DIR de la session.
    let variable = ailleurs.join("variable-data");
    ajouter(variable.clone(), Lanceur::Variable, 1_700_000_016);
    // Base vodka hors d'APPDATA (comme celle des données utilisateur du dump).
    let base = ailleurs.join("UserData").join("larp-launcher");
    ajouter(base.join("data"), Lanceur::Vodka, 1_700_000_017);
    let avant = etat(temp.chemin());

    let emplacements = Emplacements {
        local: Some(local.clone()),
        itinerant: Some(itinerant.clone()),
        jeux: vec![jeu],
        paquets: vec![paquet],
        variables: vec![variable],
        bases_vodka: vec![(ailleurs.join("UserData").join("larp-launcher"), Lanceur::Vodka)],
    };
    attendues.sort();
    assert_eq!(trouvees(&emplacements, &[]), attendues);
    let sources = chercher(&emplacements, &[]);
    // De la plus récente à la plus ancienne ; chaque source compte ses fichiers (manifest, blobs, 0).
    assert_eq!(sources[0].examen.plus_recente, Some(1_700_000_017));
    assert!(
        sources
            .iter()
            .all(|source| source.fichiers == 3 && source.fichiers_complet)
    );
    // Lecture seule : ni sauvegarde ni réglage d'un autre lanceur n'a changé.
    assert_eq!(etat(temp.chemin()), avant);
}

#[test]
fn reglages_d_un_autre_lanceur_illisibles_ou_trop_gros_ignores() {
    let temp = DossierTemp::nouveau("reglages");
    let itinerant = temp.chemin().join("Roaming");
    let cible = temp.chemin().join("cible");
    histoire(&cible, 1_700_000_000);
    let config = itinerant.join(DOSSIER_VODKA).join(CONFIG_VODKA);
    let emplacements = Emplacements {
        itinerant: Some(itinerant.clone()),
        ..Emplacements::default()
    };
    // Pas du JSON : ignoré, rien n'est proposé.
    ecrire(&config, b"pas du json");
    assert!(chercher(&emplacements, &[]).is_empty());
    // Chemin relatif ou avec « .. » : ignoré.
    json(&config, &serde_json::json!({ "paths": { "dataDir": "cible" } }));
    assert!(chercher(&emplacements, &[]).is_empty());
    let detour = format!("{}\\x\\..\\cible", temp.chemin().display());
    json(&config, &serde_json::json!({ "paths": { "dataDir": detour } }));
    assert!(chercher(&emplacements, &[]).is_empty());
    // Plus de 1 Mio : pas lu, même valide.
    let mut gros =
        serde_json::to_string(&serde_json::json!({ "paths": { "dataDir": cible.display().to_string() } })).unwrap();
    gros.push_str(&" ".repeat(usize::try_from(TAILLE_CONFIG_MAX).unwrap()));
    ecrire(&config, gros.as_bytes());
    assert!(chercher(&emplacements, &[]).is_empty());
    // Le même, à la bonne taille : trouvé.
    json(
        &config,
        &serde_json::json!({ "paths": { "dataDir": cible.display().to_string() } }),
    );
    assert_eq!(trouvees(&emplacements, &[]), [(cible, Lanceur::Vodka)]);
}

#[test]
fn nom_du_lanceur_d_apres_le_dossier() {
    for (nom, lanceur) in [
        ("larp", Lanceur::Larp),
        ("Larp-1.2", Lanceur::Larp),
        ("LarpCity", Lanceur::LarpCity),
        ("vodka", Lanceur::Vodka),
        ("VODKA-RDNA", Lanceur::VodkaRdna),
        ("victory", Lanceur::Victory),
        ("FoxHound", Lanceur::Victory),
        ("MiniXS Launcher", Lanceur::MiniXS),
        ("minivi-launcher", Lanceur::MiniXS),
        ("darner", Lanceur::Darner),
        ("AmericasLauncher", Lanceur::Americas),
        ("GTA6-saves", Lanceur::Autre),
    ] {
        assert_eq!(Lanceur::d_apres_le_nom(nom), lanceur, "{nom}");
    }
}

#[test]
fn textes_des_lanceurs_et_des_refus_presents() {
    let mut identifiants = BTreeSet::new();
    for lanceur in Lanceur::TOUS {
        assert!(crate::textes::existe(lanceur.cle_texte()), "{}", lanceur.cle_texte());
        assert!(!lanceur.nom().contains("[texte manquant"));
        assert!(identifiants.insert(lanceur.identifiant()));
    }
    for cle in CLES_TEXTE {
        assert!(crate::textes::existe(cle), "{cle}");
    }
}

#[test]
fn fichiers_comptes_sans_suivre_les_liens() {
    let temp = DossierTemp::nouveau("compte");
    let donnees = temp.chemin().join("data");
    histoire(&donnees, 1_700_000_000);
    ecrire(&donnees.join("7952987A").join("settings.ini"), b"x");
    // Hors de 7952987A : pas compté.
    ecrire(&donnees.join("autre.txt"), b"x");
    assert_eq!(compter_fichiers(&donnees), (4, true));
    assert_eq!(compter_fichiers(&temp.chemin().join("absent")), (0, true));
}

// ----- Dossier choisi à la main ---------------------------------------------------------------------------------

#[test]
fn dossier_choisi_a_la_main_accepte_sous_trois_formes() {
    let temp = DossierTemp::nouveau("manuel");
    let paquet = temp.chemin().join("Jeux").join("Larp");
    let donnees = paquet.join("data");
    histoire(&donnees, 1_765_000_000);
    let avant = etat(temp.chemin());
    for saisie in [donnees.clone(), donnees.join("7952987A"), paquet.clone()] {
        let source = examiner_dossier_choisi(&saisie, &[]).unwrap_or_else(|refus| panic!("{saisie:?} : {refus}"));
        assert_eq!(source.dossier, donnees, "{saisie:?}");
        assert_eq!(source.lanceur, Lanceur::Manuel);
        assert_eq!(source.examen.histoires, 1);
        assert_eq!(source.fichiers, 3);
    }
    assert_eq!(etat(temp.chemin()), avant);
}

#[test]
fn dossier_choisi_qui_n_est_pas_une_source_refuse() {
    let temp = DossierTemp::nouveau("pas-source");
    // Relatif ou avec « .. ».
    let refus = examiner_dossier_choisi(Path::new(r"Larp\data"), &[]).unwrap_err();
    assert_eq!(refus, texte_avec("import.manuel.relatif", &[("dossier", r"Larp\data")]));
    let detour = temp.chemin().join("a").join("..").join("b");
    assert!(
        examiner_dossier_choisi(&detour, &[])
            .unwrap_err()
            .contains(&detour.display().to_string())
    );
    // Absent.
    let absent = temp.chemin().join("absent");
    assert_eq!(
        examiner_dossier_choisi(&absent, &[]).unwrap_err(),
        texte_avec("import.manuel.absent", &[("dossier", &absent.display().to_string())])
    );
    // Un dossier quelconque, sans 7952987A.
    let quelconque = temp.chemin().join("Documents");
    ecrire(&quelconque.join("notes.txt"), b"x");
    assert_eq!(
        examiner_dossier_choisi(&quelconque, &[]).unwrap_err(),
        texte_avec(
            "import.manuel.pas_une_source",
            &[("dossier", &quelconque.display().to_string())]
        )
    );
    // Un fichier, pas un dossier.
    assert!(examiner_dossier_choisi(&quelconque.join("notes.txt"), &[]).is_err());
    // Un 7952987A sans sauvegarde d'histoire.
    let vide = temp.chemin().join("vide");
    fs::create_dir_all(vide.join("7952987A").join("saves")).unwrap();
    assert_eq!(
        examiner_dossier_choisi(&vide, &[]).unwrap_err(),
        texte_avec(
            "import.manuel.aucune_histoire",
            &[("dossier", &vide.display().to_string())]
        )
    );
    // Un conteneur que la couche ne pourrait pas ouvrir (numéro de version pris, aucune version complète).
    let abime = temp.chemin().join("abime");
    histoire(&abime, 1_765_000_000);
    let conteneur = abime
        .join("7952987A")
        .join("saves")
        .join("0009000000000001")
        .join("default")
        .join(examen_sauvegardes::nom_de_dossier_du_conteneur("SARC0002"));
    fs::create_dir_all(conteneur.join("v1")).unwrap();
    let refus = examiner_dossier_choisi(&abime, &[]).unwrap_err();
    assert!(refus.contains("SARC0002"), "{refus}");
    // Dans la racine de JLVI (la copie d'un profil).
    let racine = temp.chemin().join("JLVI");
    let copie = racine.join("donnees").join("G7");
    histoire(&copie, 1_765_000_000);
    assert_eq!(
        examiner_dossier_choisi(&copie, std::slice::from_ref(&racine)).unwrap_err(),
        texte_avec("import.manuel.jlvi", &[("dossier", &copie.display().to_string())])
    );
    assert!(examiner_dossier_choisi(&copie, &[]).is_ok());
}

#[cfg(windows)]
#[test]
fn dossier_choisi_par_un_lien_ou_une_jonction_refuse() {
    let temp = DossierTemp::nouveau("manuel-jonction");
    let vrai = temp.chemin().join("vrai");
    histoire(&vrai.join("data"), 1_765_000_000);
    let avant = etat(&vrai);
    // La jonction est le dossier choisi.
    let jonction = temp.chemin().join("raccourci");
    crate::chemins::tests::jonction::creer(&jonction, &vrai.join("data")).unwrap();
    let refus = examiner_dossier_choisi(&jonction, &[]).unwrap_err();
    assert_eq!(
        refus,
        texte_avec("import.manuel.lien", &[("dossier", &jonction.display().to_string())])
    );
    // La jonction est un parent du dossier choisi.
    let parent = temp.chemin().join("parent");
    crate::chemins::tests::jonction::creer(&parent, &vrai).unwrap();
    assert!(
        examiner_dossier_choisi(&parent.join("data"), &[])
            .unwrap_err()
            .contains(&texte_avec(
                "import.manuel.lien",
                &[("dossier", &parent.join("data").display().to_string())]
            ))
    );
    // Le dossier 7952987A est une jonction.
    let autre = temp.chemin().join("autre");
    fs::create_dir_all(&autre).unwrap();
    crate::chemins::tests::jonction::creer(&autre.join("7952987A"), &vrai.join("data").join("7952987A")).unwrap();
    assert_eq!(
        examiner_dossier_choisi(&autre, &[]).unwrap_err(),
        texte_avec("import.manuel.lien", &[("dossier", &autre.display().to_string())])
    );
    // Les jonctions sont retirées sans toucher à leur cible.
    for lien in [jonction, parent, autre.join("7952987A")] {
        fs::remove_dir(&lien).unwrap();
    }
    assert_eq!(etat(&vrai), avant);
}

/// Détection réelle sur ce PC, à la demande seulement (`cargo test -p jlvi-core detection_reelle -- --ignored
/// --nocapture`) : lecture seule, rien n'est copié ni écrit ; montre ce que l'assistant proposerait.
#[test]
#[ignore = "lecture réelle des dossiers de ce PC, à lancer à la main"]
fn detection_reelle_sur_ce_pc() {
    let trouvailles = crate::machine::rechercher_jeux_et_paquets();
    let mut emplacements =
        Emplacements::de_la_session(trouvailles.jeux.iter().map(|jeu| PathBuf::from(&jeu.dossier)).collect());
    emplacements.paquets = trouvailles
        .paquets
        .iter()
        .map(|paquet| PathBuf::from(&paquet.dossier))
        .collect();
    println!(
        "jeux : {}, paquets : {}, recherche complète : {}",
        trouvailles.jeux.len(),
        trouvailles.paquets.len(),
        trouvailles.complete
    );
    let exclus: Vec<PathBuf> = emplacements.local.iter().map(|local| local.join("JLVI")).collect();
    let debut = std::time::Instant::now();
    let sources = chercher(&emplacements, &exclus);
    println!(
        "candidats : {}, sources : {}, en {:?}",
        candidats(&emplacements).len(),
        sources.len(),
        debut.elapsed()
    );
    for source in &sources {
        println!(
            "{} | {} | {} | fichiers {}{}",
            source.lanceur.identifiant(),
            source.dossier.display(),
            resume(&source.examen),
            source.fichiers,
            if source.fichiers_complet { "" } else { "+" }
        );
    }
}

#[cfg(windows)]
#[test]
fn une_jonction_parmi_les_parents_n_est_pas_suivie() {
    let temp = DossierTemp::nouveau("jonction-parent");
    let local = temp.chemin().join("Local");
    let ailleurs = temp.chemin().join("ailleurs");
    histoire(&ailleurs.join("data"), 1_765_000_000);
    fs::create_dir_all(&local).unwrap();
    // `Local\larp` est une jonction : `Local\larp\data` est un vrai dossier, mais on y arrive par la jonction.
    let jonction = local.join("larp");
    crate::chemins::tests::jonction::creer(&jonction, &ailleurs).unwrap();
    let emplacements = Emplacements {
        local: Some(local.clone()),
        ..Emplacements::default()
    };
    assert!(chercher(&emplacements, &[]).is_empty());
    // Détectée ou non, la revérification refuse aussi.
    assert!(verifier_source(&jonction.join("data"), Lanceur::Larp, &[]).is_err());
    fs::remove_dir(&jonction).unwrap();
    assert_eq!(
        examen_sauvegardes::examiner(&ailleurs.join("data")).unwrap().histoires,
        1
    );
}
