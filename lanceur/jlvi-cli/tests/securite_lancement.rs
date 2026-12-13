//! Ce qui est vérifié avant une partie doit être exactement ce qui est lancé (revue de sécurité, points I1, I2, I3, M3
//! et M5) : chaque test rejoue un scénario d'attaque sur une installation temporaire, avec le faux paquet.
//!
//! - I1 : une jonction de la copie redirigée entre les gardes et le lancement ; la couche reçoit les chemins finals.
//! - I2 : un exe remplacé à taille et date égales, que le cache d'empreintes ne voit pas ; l'exe lancé est le fichier
//!   vérifié, par son chemin final.
//! - I3 : un paquet jamais enregistré, une DLL d'un sous-dossier remplacée, un chemin DLSS hors du paquet.
//! - M3 : un profil sans empreinte complète.
//! - M5 : deux parties en même temps.
//!
//! Comme `partie.rs`, le relevé des gardes est le vrai, sans la liste des processus (une partie ou une série du banc
//! peut tourner sur le PC pendant les tests).

mod commun;

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

use commun::{EXE_DU_PAQUET, Installation, PROFIL, ReglagesProfil, jonction};
use jlvi_cli::{CODE_REFUS, CODE_SUCCES, Systeme, executer};
use jlvi_core::chemins;
use jlvi_core::config::Config;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::{self, EtatPc};
use jlvi_core::profils::Profil;

/// Relevé réel de l'état du PC, sans les processus qui tournent, avec une carte de 8 Go (comme `partie.rs`).
fn relever_sans_processus(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let mut etat = gardes::relever(profil, config, empreintes);
    etat.processus = Some(Vec::new());
    etat.memoire_video_mo = Some(8 * 1024);
    etat
}

struct Execution {
    code: u8,
    sortie: String,
    erreur: String,
}

impl Execution {
    fn tout(&self) -> String {
        format!(
            "code {}\n--- sortie ---\n{}\n--- erreur ---\n{}",
            self.code, self.sortie, self.erreur
        )
    }
}

fn lancer_avec(
    installation: &Installation,
    arguments: &[&str],
    relever: &dyn Fn(&Profil, &Config, &mut CacheEmpreintes) -> EtatPc,
) -> Execution {
    lancer_avec_verrou(installation, arguments, relever, &installation.verrou)
}

/// Comme [`lancer_avec`], avec le nom du verrou de partie donné.
fn lancer_avec_verrou(
    installation: &Installation,
    arguments: &[&str],
    relever: &dyn Fn(&Profil, &Config, &mut CacheEmpreintes) -> EtatPc,
    verrou_partie: &str,
) -> Execution {
    let systeme = Systeme {
        config_par_defaut: None,
        relever,
        verrou_partie,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = executer(&installation.arguments(arguments), &systeme, &mut sortie, &mut erreur);
    Execution {
        code,
        sortie: String::from_utf8(sortie).unwrap(),
        erreur: String::from_utf8(erreur).unwrap(),
    }
}

fn lancer(installation: &Installation, arguments: &[&str]) -> Execution {
    lancer_avec(installation, arguments, &relever_sans_processus)
}

fn final_de(chemin: &Path) -> String {
    chemins::chemin_final(chemin)
        .unwrap_or_else(|e| panic!("chemin final de {} : {e}", chemin.display()))
        .texte()
        .to_owned()
}

/// Valeur d'une ligne `[jlvi] <debut><valeur>` de l'en-tête du journal de la partie.
fn ligne_d_entete(journal: &str, debut: &str) -> String {
    let debut = format!("[jlvi] {debut}");
    journal
        .lines()
        .find_map(|ligne| ligne.strip_prefix(debut.as_str()))
        .unwrap_or_else(|| panic!("ligne « {debut} » absente du journal :\n{journal}"))
        .trim_end()
        .to_owned()
}

/// Contenu de chaque fichier d'un dossier, pour vérifier qu'il n'a pas changé.
fn contenu_du_dossier(dossier: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut contenu = Vec::new();
    let mut a_lire = vec![dossier.to_path_buf()];
    while let Some(courant) = a_lire.pop() {
        for entree in fs::read_dir(&courant).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                a_lire.push(chemin);
            } else {
                contenu.push((chemin.clone(), fs::read(&chemin).unwrap()));
            }
        }
    }
    contenu.sort();
    contenu
}

// ---------------------------------------------------------------------------------------------------------------
// I1 : chemins finals de la copie, du cache et du dossier de travail
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn la_couche_recoit_les_chemins_finals_et_non_les_jonctions_du_profil() {
    let installation = Installation::nouvelle("i1-finals");
    installation.creer_copie();
    let cache = installation.racine.join("cache").join(PROFIL);
    let travail = installation.racine.join("travail").join(PROFIL);
    for dossier in [&cache, &travail] {
        fs::create_dir_all(dossier).unwrap();
    }
    let liens = [
        (installation.dossier.join("lien-copie"), installation.copie()),
        (installation.dossier.join("lien-cache"), cache.clone()),
        (installation.dossier.join("lien-travail"), travail.clone()),
    ];
    for (lien, cible) in &liens {
        jonction::creer(lien, cible).unwrap();
    }
    installation.ecrire_profil(&ReglagesProfil {
        donnees: Some(liens[0].0.clone()),
        cache: Some(liens[1].0.clone()),
        dossier_de_travail: Some(liens[2].0.clone()),
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });

    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    let journaux = installation.journaux_de_partie();
    assert_eq!(journaux.len(), 1, "{tout}");
    let journal = fs::read_to_string(&journaux[0]).unwrap();
    assert_eq!(
        ligne_d_entete(&journal, "  LARP_DATA_DIR="),
        final_de(&installation.copie()),
        "{journal}"
    );
    assert_eq!(
        ligne_d_entete(&journal, "  LARP_CACHE_DIR="),
        final_de(&cache),
        "{journal}"
    );
    assert_eq!(
        ligne_d_entete(&journal, "Dossier de travail\u{a0}: "),
        final_de(&travail),
        "{journal}"
    );
    for (lien, _) in &liens {
        jonction::retirer(lien);
    }
}

#[test]
fn jonction_de_la_copie_redirigee_entre_les_gardes_et_le_lancement_refusee() {
    let installation = Installation::nouvelle("i1-redirigee");
    installation.creer_copie();
    let lien = installation.dossier.join("lien-copie");
    jonction::creer(&lien, &installation.copie()).unwrap();
    installation.ecrire_profil(&ReglagesProfil {
        donnees: Some(lien.clone()),
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let vraies = contenu_du_dossier(&installation.source);

    // Les gardes voient la copie ; aussitôt après, la jonction mène aux vraies sauvegardes.
    let source = installation.source.clone();
    let vers_les_vraies = |profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes| {
        let etat = relever_sans_processus(profil, config, empreintes);
        jonction::rediriger(&lien, &source);
        etat
    };
    let execution = lancer_avec(&installation, &["jouer", "--profil", PROFIL], &vers_les_vraies);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");
    assert!(tout.contains("mène à tes vraies sauvegardes"), "{tout}");
    assert_eq!(contenu_du_dossier(&installation.source), vraies, "{tout}");

    // Une jonction redirigée vers un dossier qui n'est pas protégé est refusée elle aussi : ce n'est plus le dossier
    // vérifié.
    jonction::rediriger(&lien, &installation.copie());
    let autre = installation.dossier.join("autre-copie");
    fs::create_dir_all(autre.join("7952987A")).unwrap();
    let vers_un_autre = |profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes| {
        let etat = relever_sans_processus(profil, config, empreintes);
        jonction::rediriger(&lien, &autre);
        etat
    };
    let execution = lancer_avec(&installation, &["jouer", "--profil", PROFIL], &vers_un_autre);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_REFUS, "{tout}");
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");
    assert!(tout.contains("ne mène plus au dossier vérifié"), "{tout}");
    jonction::retirer(&lien);
}

// ---------------------------------------------------------------------------------------------------------------
// I2 : l'exe vérifié est celui qui est lancé
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn exe_remplace_a_taille_et_date_egales_refuse_malgre_le_cache() {
    let installation = Installation::nouvelle("i2-cache");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let premiere = lancer(&installation, &["jouer", "--profil", PROFIL]);
    assert_eq!(premiere.code, CODE_SUCCES, "{}", premiere.tout());
    assert!(installation.racine.join("empreintes.json").is_file());

    // Un octet du message du stub DOS (« …cannot be run in DOS mode »), jamais exécuté sous Windows : l'exe reste
    // lançable, sa taille ne change pas, et sa date est remise comme avant.
    let exe = installation.paquet.join(EXE_DU_PAQUET);
    let date = fs::metadata(&exe).unwrap().modified().unwrap();
    let mut octets = fs::read(&exe).unwrap();
    let position = octets
        .windows(8)
        .position(|morceau| morceau == b"DOS mode")
        .expect("stub DOS de l'exe");
    octets[position] = b'd';
    fs::write(&exe, &octets).unwrap();
    OpenOptions::new()
        .write(true)
        .open(&exe)
        .unwrap()
        .set_modified(date)
        .unwrap();
    assert_eq!(fs::metadata(&exe).unwrap().modified().unwrap(), date);
    assert_eq!(fs::metadata(&exe).unwrap().len(), octets.len() as u64);

    let seconde = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = seconde.tout();
    assert_eq!(seconde.code, CODE_REFUS, "{tout}");
    assert!(tout.contains("n'est pas celui enregistré pour TEST"), "{tout}");
    assert_eq!(installation.journaux_de_partie().len(), 1, "{tout}");
}

#[test]
fn l_exe_lance_est_le_fichier_verifie_par_son_chemin_final() {
    let installation = Installation::nouvelle("i2-final");
    installation.creer_copie();
    let lien = installation.dossier.join("lien-paquet");
    jonction::creer(&lien, &installation.paquet).unwrap();
    installation.ecrire_profil(&ReglagesProfil {
        paquet: Some(lien.clone()),
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let execution = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = execution.tout();
    assert_eq!(execution.code, CODE_SUCCES, "{tout}");
    let journal = fs::read_to_string(&installation.journaux_de_partie()[0]).unwrap();
    let commande = ligne_d_entete(&journal, "Ligne de commande\u{a0}: ");
    let exe_final = final_de(&installation.paquet.join(EXE_DU_PAQUET));
    assert!(
        commande.starts_with(&exe_final) || commande.starts_with(&format!("\"{exe_final}\"")),
        "{commande}\nattendu : {exe_final}"
    );
    jonction::retirer(&lien);
}

// ---------------------------------------------------------------------------------------------------------------
// I3 : tous les exe et DLL du paquet, enregistrés puis comparés avant chaque partie
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn paquet_non_enregistre_puis_dll_d_un_sous_dossier_remplacee_refuses() {
    let installation = Installation::nouvelle("i3-binaires");
    installation.creer_copie();
    let streamline = installation.paquet.join("bin").join("streamline");
    fs::create_dir_all(&streamline).unwrap();
    let interposer = streamline.join("sl.interposer.dll");
    fs::write(&interposer, b"MZ interposer v1").unwrap();
    installation.ecrire_profil_sans_enregistrer(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));

    // 1. Jamais enregistré : refus, qui dit comment enregistrer.
    let refus = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = refus.tout();
    assert_eq!(refus.code, CODE_REFUS, "{tout}");
    assert!(
        tout.contains("jlvi-launcher.exe enregistrer-paquet --profil TEST"),
        "{tout}"
    );
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");

    // 2. Enregistrement : l'exe et la DLL du sous-dossier, sous la racine de JLVI.
    let (code, sortie, erreur) = installation.enregistrer_paquet();
    assert_eq!(code, CODE_SUCCES, "{sortie}\n{erreur}");
    let enregistrement = installation
        .racine
        .join("paquets-enregistres")
        .join(format!("{PROFIL}.json"));
    let texte = fs::read_to_string(&enregistrement).expect("enregistrement du paquet");
    assert!(texte.contains("sl.interposer.dll"), "{texte}");
    assert!(texte.contains(&installation.sha), "{texte}");

    // 3. Partie permise.
    let partie = lancer(&installation, &["jouer", "--profil", PROFIL]);
    assert_eq!(partie.code, CODE_SUCCES, "{}", partie.tout());

    // 4. La DLL du sous-dossier remplacée (même taille) : refus qui la nomme et dit quoi faire.
    fs::write(&interposer, b"MZ interposer v2").unwrap();
    let refus = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = refus.tout();
    assert_eq!(refus.code, CODE_REFUS, "{tout}");
    assert!(tout.contains(r"bin\streamline\sl.interposer.dll (modifié)"), "{tout}");
    assert!(tout.contains("enregistrer-paquet --profil TEST"), "{tout}");
    assert_eq!(installation.journaux_de_partie().len(), 1, "{tout}");

    // 5. Une DLL ajoutée ailleurs dans le paquet est refusée aussi.
    fs::write(&interposer, b"MZ interposer v1").unwrap();
    fs::create_dir_all(installation.paquet.join("plugins")).unwrap();
    fs::write(installation.paquet.join("plugins").join("extra.dll"), b"MZ extra").unwrap();
    let refus = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = refus.tout();
    assert_eq!(refus.code, CODE_REFUS, "{tout}");
    assert!(tout.contains(r"plugins\extra.dll (ajouté)"), "{tout}");

    // 6. Mise à jour voulue : enregistrer de nouveau, puis jouer.
    let (code, sortie, erreur) = installation.enregistrer_paquet();
    assert_eq!(code, CODE_SUCCES, "{sortie}\n{erreur}");
    let partie = lancer(&installation, &["jouer", "--profil", PROFIL]);
    assert_eq!(partie.code, CODE_SUCCES, "{}", partie.tout());
}

#[test]
fn un_chemin_dlss_dont_le_chemin_final_sort_du_paquet_est_du_code_tiers() {
    let installation = Installation::nouvelle("i3-dlss");
    installation.creer_copie();
    let ailleurs = installation.dossier.join("dlss-ailleurs");
    fs::create_dir_all(&ailleurs).unwrap();
    let avec_dlss = |valeur: &str| ReglagesProfil {
        variables: vec![("LARP_DLSS_PATH".to_owned(), valeur.to_owned())],
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    };

    // Hors du paquet : code tiers, refusé sans code_tiers.
    installation.ecrire_profil(&avec_dlss(&ailleurs.display().to_string()));
    let refus = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = refus.tout();
    assert_eq!(refus.code, CODE_REFUS, "{tout}");
    assert!(
        tout.contains("la variable LARP_DLSS_PATH active du code tiers"),
        "{tout}"
    );
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");

    // Sous le paquet : permis.
    let dlss = installation.paquet.join("bin").join("dlss");
    fs::create_dir_all(&dlss).unwrap();
    installation.ecrire_profil(&avec_dlss(r"{paquet}\bin\dlss"));
    let partie = lancer(&installation, &["jouer", "--profil", PROFIL]);
    assert_eq!(partie.code, CODE_SUCCES, "{}", partie.tout());

    // Sous le paquet par son texte, mais une jonction mène ailleurs : code tiers.
    fs::remove_dir(&dlss).unwrap();
    jonction::creer(&dlss, &ailleurs).unwrap();
    installation.ecrire_profil(&avec_dlss(r"{paquet}\bin\dlss"));
    let refus = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = refus.tout();
    assert_eq!(refus.code, CODE_REFUS, "{tout}");
    assert!(
        tout.contains("la variable LARP_DLSS_PATH active du code tiers"),
        "{tout}"
    );
    assert_eq!(installation.journaux_de_partie().len(), 1, "{tout}");
    jonction::retirer(&dlss);
}

// ---------------------------------------------------------------------------------------------------------------
// M3 : empreinte complète exigée pour jouer
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn sans_empreinte_complete_jouer_refuse_et_l_essai_avertit() {
    let installation = Installation::nouvelle("m3-sha256");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        sans_sha256_complet: true,
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let essai = lancer(&installation, &["essai", "--profil", PROFIL]);
    let tout = essai.tout();
    assert_eq!(essai.code, CODE_SUCCES, "{tout}");
    assert!(tout.contains("[Avertissement] Empreinte complète absente"), "{tout}");
    assert!(tout.contains("Jouer sera refusé"), "{tout}");

    let refus = lancer(&installation, &["jouer", "--profil", PROFIL]);
    let tout = refus.tout();
    assert_eq!(refus.code, CODE_REFUS, "{tout}");
    assert!(
        tout.contains("n'a pas l'empreinte complète de l'exe (champ sha256)"),
        "{tout}"
    );
    assert!(installation.journaux_de_partie().is_empty(), "{tout}");
    assert!(!installation.racine.join("copies-de-securite").exists(), "{tout}");
}

// ---------------------------------------------------------------------------------------------------------------
// M5 : une seule partie à la fois, quelle que soit la porte (fenêtre ou ligne de commande)
// ---------------------------------------------------------------------------------------------------------------

/// Rejoue le scénario `facteur` fois plus vite seulement (1 000 par défaut).
fn ralentir(installation: &Installation, facteur: u32) {
    let profil = installation.racine.join("profils").join("test.json");
    let texte = fs::read_to_string(&profil).unwrap();
    let ralenti = texte.replace(
        "\"--faux-vitesse\", \"1000\"",
        &format!("\"--faux-vitesse\", \"{facteur}\""),
    );
    assert_ne!(texte, ralenti, "option --faux-vitesse absente du profil de test");
    fs::write(&profil, ralenti).unwrap();
}

#[test]
fn verrou_de_partie_deja_pris_refuse_avant_la_copie() {
    let installation = Installation::nouvelle("m5-pris");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    std::thread::scope(|portee| {
        // Un autre fil tient le verrou (comme la fenêtre pendant sa partie) jusqu'à ce qu'on le lui rende.
        let (pris, rendre) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        let nom = installation.verrou.clone();
        portee.spawn(move || {
            let verrou = jlvi_core::verrou::VerrouPartie::prendre(&nom).expect("verrou libre");
            pris.0.send(()).unwrap();
            rendre.1.recv().unwrap();
            drop(verrou);
        });
        pris.1.recv().unwrap();
        let refus = lancer(&installation, &["jouer", "--profil", PROFIL]);
        let tout = refus.tout();
        assert_eq!(refus.code, CODE_REFUS, "{tout}");
        assert!(tout.contains("une partie est déjà en cours dans JLVI"), "{tout}");
        assert!(installation.journaux_de_partie().is_empty(), "{tout}");
        assert!(!installation.racine.join("copies-de-securite").exists(), "{tout}");
        rendre.0.send(()).unwrap();
    });
    let partie = lancer(&installation, &["jouer", "--profil", PROFIL]);
    assert_eq!(partie.code, CODE_SUCCES, "{}", partie.tout());
}

#[test]
fn deux_parties_en_meme_temps_la_seconde_est_refusee() {
    let premiere_installation = Installation::nouvelle("m5-premiere");
    premiere_installation.creer_copie();
    premiere_installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    ralentir(&premiere_installation, 40);
    let seconde_installation = Installation::nouvelle("m5-seconde");
    seconde_installation.creer_copie();
    seconde_installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));

    std::thread::scope(|portee| {
        let premiere = portee.spawn(|| lancer(&premiere_installation, &["jouer", "--profil", PROFIL]));
        // La seconde partie est demandée pendant la première (son journal existe, sa fin n'y est pas encore).
        let debut = std::time::Instant::now();
        while premiere_installation.journaux_de_partie().is_empty() {
            assert!(debut.elapsed().as_secs() < 60, "la première partie n'a pas démarré");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Même verrou que la première : comme la fenêtre et la ligne de commande sur un même PC.
        let seconde = lancer_avec_verrou(
            &seconde_installation,
            &["jouer", "--profil", PROFIL],
            &relever_sans_processus,
            &premiere_installation.verrou,
        );
        let journal = fs::read_to_string(&premiere_installation.journaux_de_partie()[0]).unwrap();
        let tout = seconde.tout();
        assert!(
            !journal.contains("[jlvi:fin]"),
            "la première partie était finie : test sans objet\n{tout}"
        );
        assert_eq!(seconde.code, CODE_REFUS, "{tout}");
        assert!(tout.contains("une partie est déjà en cours dans JLVI"), "{tout}");
        assert!(seconde_installation.journaux_de_partie().is_empty(), "{tout}");
        let premiere = premiere.join().expect("première partie");
        assert_eq!(premiere.code, CODE_SUCCES, "{}", premiere.tout());
    });
}
