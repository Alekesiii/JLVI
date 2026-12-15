//! Tests du module `touches` : fichier gardé à l'identique, valeurs, analyse comme la couche, conflits, écritures
//! sous la racine seulement (jamais dans le paquet ni à travers une jonction), lancement, renommage et suppression,
//! disposition du clavier, et catalogue comparé à `mnk.rs` de la couche quand `JLVI_COUCHE_MNK` le donne.
//!
//! Tout se passe dans des dossiers temporaires de `%TEMP%` : aucun test ne touche un vrai paquet, une vraie racine ni
//! le jeu. Les jonctions sont créées sans administrateur (`chemins::tests::jonction`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use super::*;
use crate::chemins::GenreProtege;
use crate::chemins::tests::jonction;
use crate::profils::{Famille, Paquet};
use crate::textes::existe;

/// `bindings.ini` du paquet de test : celui de la couche, avec des commentaires, une section et des CRLF.
fn texte_du_paquet() -> String {
    let mut texte = String::from("# Touches du paquet de test\r\n[clavier]\r\n");
    for ligne in catalogue::FICHIER_DE_LA_COUCHE.lines().skip(2) {
        texte.push_str(ligne);
        if ligne.starts_with("Headlights") {
            texte.push_str("   # phares");
        }
        texte.push_str("\r\n");
    }
    texte
}

/// Dossier temporaire retiré à la fin du test ; ses jonctions sont retirées d'abord, sans suivre leur cible.
struct Banc {
    base: PathBuf,
    jonctions: Vec<PathBuf>,
}

impl Banc {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("jlvi-touches-{nom}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("paquet").join("bin")).unwrap();
        fs::create_dir_all(base.join("jlvi")).unwrap();
        fs::create_dir_all(base.join("jeu")).unwrap();
        fs::write(base.join("paquet").join("bin").join("larp.exe"), b"MZ faux").unwrap();
        fs::write(base.join("paquet").join(NOM_FICHIER_COUCHE), texte_du_paquet()).unwrap();
        Self {
            base,
            jonctions: Vec::new(),
        }
    }

    fn paquet(&self) -> PathBuf {
        self.base.join("paquet")
    }

    fn racine(&self) -> PathBuf {
        self.base.join("jlvi")
    }

    fn jonction(&mut self, lien: &Path, cible: &Path) {
        jonction::creer(lien, cible).expect("jonction (sans administrateur)");
        self.jonctions.push(lien.to_path_buf());
    }

    fn profil(&self) -> Profil {
        Profil {
            nom: "G7".to_owned(),
            libelle: "G7 (essai)".to_owned(),
            origine: None,
            paquet: Paquet {
                dossier: self.paquet().to_string_lossy().into_owned(),
                exe: r"bin\larp.exe".to_owned(),
                famille: Famille::Larp,
                sha256_debut: "0000000000000000".to_owned(),
                sha256: None,
                options_connues: None,
                dll_attendues: None,
            },
            jeu: Some(self.base.join("jeu").to_string_lossy().into_owned()),
            donnees: r"{racine}\donnees\{nom}".to_owned(),
            source_des_sauvegardes: self.base.join("vraies").to_string_lossy().into_owned(),
            dossiers_proteges: None,
            cache: r"{racine}\cache\{nom}".to_owned(),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: Some(0),
            prefixe_journal: None,
            variables: Vec::new(),
            arguments: Vec::new(),
            code_tiers: None,
            notes: None,
        }
    }

    /// Dossiers protégés du profil, comme `gardes::proteges_des_donnees` : jeu, paquet, sauvegardes.
    fn proteges(&self) -> ListeProtegee {
        let mut liste = ListeProtegee::nouvelle();
        liste
            .ajouter(GenreProtege::Sauvegardes, self.base.join("vraies"))
            .ajouter(GenreProtege::Jeu, self.base.join("jeu"))
            .ajouter(GenreProtege::Paquet, self.paquet());
        liste
    }

    fn appliquer(&self, profil: &Profil, changement: Changement) -> Result<CompteRendu, Echec> {
        appliquer(
            &Ecriture {
                racine: &self.racine(),
                profil,
                proteges: &self.proteges(),
            },
            &changement,
        )
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        for lien in self.jonctions.iter().rev() {
            let _ = fs::remove_dir(lien);
        }
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn poser(cle: &str, valeur: &str) -> Changement {
    Changement::Poser {
        cle: cle.to_owned(),
        valeur: valeur.to_owned(),
    }
}

/// Contenu et date de chaque fichier d'un dossier, sous-dossiers compris : un dossier protégé doit rester intact.
fn etat_du_dossier(dossier: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    let mut etat = Vec::new();
    let mut pile = vec![dossier.to_path_buf()];
    while let Some(courant) = pile.pop() {
        for entree in fs::read_dir(&courant).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                pile.push(chemin);
            } else {
                let date = fs::metadata(&chemin).unwrap().modified().unwrap();
                etat.push((chemin.clone(), fs::read(&chemin).unwrap(), date));
            }
        }
    }
    etat.sort_by(|a, b| a.0.cmp(&b.0));
    etat
}

fn action(cle: &str) -> &'static Action {
    action_nommee(cle).unwrap_or_else(|| panic!("action {cle}"))
}

fn reglage(cle: &str) -> &'static Reglage {
    reglage_nomme(cle).unwrap_or_else(|| panic!("réglage {cle}"))
}

// ---------------------------------------------------------------------------------------------------------------
// Fichier
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn le_fichier_se_relit_a_l_identique() {
    for texte in [
        String::new(),
        texte_du_paquet(),
        catalogue::FICHIER_DE_LA_COUCHE.to_owned(),
        "\u{feff}MoveUp = W\nA = Shift, Enter".to_owned(),
        "\r\n\n# seul commentaire\r\nlignes mêlées\nX = Space\r\n  [section]  \n".to_owned(),
    ] {
        assert_eq!(Fichier::lire(&texte).texte(), texte);
    }
}

#[test]
fn poser_garde_commentaires_ordre_et_fins_de_ligne() {
    let texte = texte_du_paquet();
    let mut fichier = Fichier::lire(&texte);
    fichier.poser("Headlights", &["headlights"], "J");
    fichier.poser("MoveUp", &[], "Z, Up");
    let apres = fichier.texte();
    let attendu = texte
        .replace("Headlights = H   # phares", "Headlights = J # phares")
        .replace("MoveUp = W\r\n", "MoveUp = Z, Up\r\n");
    assert_eq!(apres, attendu);
    // Une clé absente est ajoutée à la fin, avec la fin de ligne du fichier.
    fichier.poser("Sprint", &[], "none");
    fichier.retirer("Sprint", &[]);
    fichier.poser("Enabled", &[], "1");
    assert!(
        fichier
            .texte()
            .ends_with("LookLeft = J\r\nLookRight = L\r\nEnabled = 1\r\n")
    );
    // Sans fin de ligne finale, la dernière ligne en reçoit une avant l'ajout.
    let mut court = Fichier::lire("# début\nMoveUp = W");
    court.poser("MoveDown", &[], "S");
    assert_eq!(court.texte(), "# début\nMoveUp = W\nMoveDown = S\n");
}

#[test]
fn poser_remplace_la_premiere_ligne_et_retire_les_suivantes_alias_compris() {
    let mut fichier =
        Fichier::lire("YawLeft = Q # lacet\nA = Shift\nA = Enter # entrée\naircraft_yaw_left = E\nB = R\n");
    let lacet = action("AircraftYawLeft");
    fichier.poser(lacet.cle, lacet.alias, "Z");
    fichier.poser("A", &[], "Space");
    assert_eq!(
        fichier.texte(),
        "AircraftYawLeft = Z # lacet\nA = Space\n# entrée\nB = R\n"
    );
    fichier.retirer("B", &[]);
    fichier.retirer("A", &[]);
    assert_eq!(fichier.texte(), "AircraftYawLeft = Z # lacet\n# entrée\n");
}

#[test]
fn valeurs_lues_comme_la_couche() {
    let fichier = Fichier::lire(
        "A = shift\nA = enter, lmb\nHandbrake = Space\nHandbrake = none\nFocus = Mouse4\nyawleft = q\n\
         Sensitivity = 0.2\nSensitivity = 0.25\nVehicleAutoCenter = stock\nInvertY = yes\nMouseSensitivity = 0.002\n",
    );
    let a = fichier.touches_de(action("A"));
    assert_eq!(a.noms, ["Shift", "Enter", "Mouse1"]);
    assert_eq!(a.virtuelles, [16, 13, 1]);
    assert!(a.presente);
    assert_eq!(a.texte(), "Shift, Enter, Mouse1");
    // Une seule touche : la dernière ligne l'emporte.
    assert!(fichier.touches_de(action("Handbrake")).noms.is_empty());
    // Focus posé : la valeur de la couche (CapsLock) ne s'ajoute pas.
    assert_eq!(fichier.touches_de(action("Focus")).noms, ["Mouse4"]);
    assert_eq!(fichier.touches_de(action("AircraftYawLeft")).noms, ["Q"]);
    // Absentes : la valeur de la couche.
    let phares = fichier.touches_de(action("Headlights"));
    assert_eq!((phares.noms.clone(), phares.presente), (vec!["H".to_owned()], false));
    assert!(fichier.touches_de(action("LookUp")).noms.is_empty());
    assert_eq!(fichier.touches_de(action("LookUp")).texte(), "none");
    assert_eq!(fichier.valeur_de(reglage("Sensitivity")), ("0.25".to_owned(), true));
    assert_eq!(fichier.valeur_de(reglage("VehicleAutoCenter")), ("on".to_owned(), true));
    assert_eq!(fichier.valeur_de(reglage("InvertY")), ("1".to_owned(), true));
    assert_eq!(fichier.valeur_de(reglage("AimSensitivity")), ("0.002".to_owned(), true));
    assert_eq!(fichier.valeur_de(reglage("SprintMode")), ("tap".to_owned(), false));
}

// ---------------------------------------------------------------------------------------------------------------
// Analyse et validation
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn le_fichier_de_la_couche_et_celui_du_paquet_sont_sans_probleme_ni_conflit() {
    for texte in [catalogue::FICHIER_DE_LA_COUCHE.to_owned(), texte_du_paquet()] {
        let fichier = Fichier::lire(&texte);
        assert_eq!(analyser(&fichier), Vec::new());
        assert_eq!(conflits(&fichier), Vec::new());
    }
}

#[test]
fn problemes_comme_la_couche() {
    let fichier = Fichier::lire(
        "# ok\n[section]\nsans egal\nA = Shift, Truc\nHandbrake = Space, Q\nInvertY = peut-être\n\
         Sensitivity = 0.9\nInconnue = W\nHeadlights = H\nHeadlights = J\nSprintMode = holdls\nX = 0x20, 0XDD\n",
    );
    let problemes = analyser(&fichier);
    let resume: Vec<(usize, GenreProbleme, bool)> = problemes
        .iter()
        .map(|p| (p.ligne, p.genre.clone(), p.bloquant()))
        .collect();
    assert_eq!(
        resume,
        vec![
            (3, GenreProbleme::SansEgal, true),
            (4, GenreProbleme::ToucheInconnue("Truc".to_owned()), true),
            (5, GenreProbleme::PlusieursTouches, true),
            (6, GenreProbleme::ValeurInvalide, true),
            (7, GenreProbleme::HorsBornes, false),
            (8, GenreProbleme::CleInconnue, false),
            (10, GenreProbleme::Doublon, false),
        ]
    );
    for probleme in &problemes {
        let message = probleme.message();
        assert!(message.starts_with(&format!("Ligne {}", probleme.ligne)), "{message}");
        assert!(
            !message.contains("texte manquant") && !message.contains('{'),
            "{message}"
        );
    }
}

#[test]
fn valeurs_demandees_controlees() {
    assert_eq!(
        valeur_d_action(action("A"), " shift , lmb,SHIFT "),
        Ok("Shift, Mouse1".to_owned())
    );
    assert_eq!(valeur_d_action(action("A"), "none"), Ok("none".to_owned()));
    assert_eq!(valeur_d_action(action("Headlights"), "0x48"), Ok("H".to_owned()));
    assert_eq!(valeur_d_action(action("LookUp"), "0x6b"), Ok("0x6B".to_owned()));
    let inconnue = valeur_d_action(action("A"), "Shift, Truc").unwrap_err();
    assert_eq!(inconnue.genre, GenreEchec::Valeur);
    assert!(inconnue.message.contains("Truc"), "{}", inconnue.message);
    for refusee in ["0x00", "0xFF", "0x", "ÉCHAP", "", " "] {
        assert!(
            valeur_d_action(action("A"), &format!("Q,{refusee}")).is_err(),
            "{refusee}"
        );
    }
    let liste = valeur_d_action(action("Headlights"), "H, J").unwrap_err();
    assert_eq!(liste.genre, GenreEchec::Valeur);
    assert_eq!(valeur_de_reglage(reglage("InvertY"), "on"), Ok("1".to_owned()));
    assert_eq!(valeur_de_reglage(reglage("Sensitivity"), "0,2"), Ok("0.2".to_owned()));
    assert_eq!(
        valeur_de_reglage(reglage("Sensitivity"), "0.30000000000000004"),
        Ok("0.3".to_owned())
    );
    assert_eq!(
        valeur_de_reglage(reglage("AimSensitivity"), "0.00005"),
        Ok("0.00005".to_owned())
    );
    assert_eq!(
        valeur_de_reglage(reglage("Prompts"), "PS"),
        Ok("playstation".to_owned())
    );
    for (cle, refusee) in [
        ("Sensitivity", "0.6"),
        ("Sensitivity", "0.01"),
        ("Sensitivity", "-1"),
        ("Sensitivity", "NaN"),
        ("AimSensitivity", "0.06"),
        ("InvertY", "2"),
        ("SprintMode", "vite"),
    ] {
        let echec = valeur_de_reglage(reglage(cle), refusee).unwrap_err();
        assert_eq!(echec.genre, GenreEchec::Valeur, "{cle} = {refusee}");
        assert!(echec.message.starts_with("Refus"), "{}", echec.message);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Conflits
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn conflits_detectes_et_partages_voulus_ignores() {
    let base = catalogue::FICHIER_DE_LA_COUCHE;
    let avec = |paires: &[(&str, &str)]| {
        let mut fichier = Fichier::lire(base);
        for (cle, valeur) in paires {
            let action = action(cle);
            fichier.poser(action.cle, action.alias, valeur);
        }
        conflits(&fichier)
    };
    // Deux boutons de la manette sur la même touche : conflit.
    let deux_boutons = avec(&[("Y", "R")]);
    assert_eq!(
        deux_boutons,
        vec![Conflit {
            touche: "R".to_owned(),
            actions: vec!["B", "Y"],
            genre: GenreConflit::Partage,
        }]
    );
    let message = deux_boutons[0].message();
    assert!(message.contains("R sert à la fois à"), "{message}");
    assert!(message.contains(&libelle_action("Y")), "{message}");
    // Une touche générale et l'un de ses côtés se recouvrent.
    assert_eq!(avec(&[("Y", "LShift")])[0].actions, vec!["A", "Y"]);
    // Les partages voulus par la couche, même déplacés sur une autre touche, ne sont pas signalés.
    assert_eq!(
        avec(&[("Handbrake", "J"), ("X", "J"), ("LookLeft", "none")]),
        Vec::new()
    );
    // Une action native qui ajoute une touche à un bouton de la manette : conflit.
    assert_eq!(avec(&[("Headlights", "F")])[0].actions, vec!["Y", "Headlights"]);
    // Deux actions de contextes distincts (véhicule et nage) : pas de conflit.
    assert_eq!(
        avec(&[("Headlights", "K"), ("LookDown", "none"), ("Dive", "K")]),
        Vec::new()
    );
    // Deux actions du même contexte : conflit.
    assert_eq!(
        avec(&[("Headlights", "Space")])[0].actions,
        vec!["X", "Handbrake", "Headlights"]
    );
    // Raccourci de la couche.
    let raccourci = avec(&[("Menu", "F10")]);
    assert_eq!(raccourci[0].genre, GenreConflit::Raccourci("touches.raccourci.f10"));
    assert!(raccourci[0].message().contains("F10"), "{}", raccourci[0].message());
}

// ---------------------------------------------------------------------------------------------------------------
// Écritures
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn premiere_modification_cree_le_fichier_du_profil_sans_toucher_le_paquet() {
    let banc = Banc::nouveau("creation");
    let profil = banc.profil();
    let paquet_avant = etat_du_dossier(&banc.paquet());
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert!(!etat.personnalise);
    assert_eq!(etat.base.origine, OrigineBase::Paquet);
    assert_eq!(etat.fichier, banc.racine().join("touches").join("G7.ini"));
    assert!(etat.base.description().contains(&banc.paquet().display().to_string()));

    // Rien ne change : rien n'est créé.
    let rien = banc.appliquer(&profil, poser("MoveUp", "w")).unwrap();
    assert!(rien.inchange);
    assert!(!etat.fichier.exists());

    let compte = banc.appliquer(&profil, poser("Headlights", "j")).unwrap();
    assert!(compte.cree && !compte.inchange && compte.instantane.is_none());
    assert!(
        compte.message.contains("Phares (Headlights) = J."),
        "{}",
        compte.message
    );
    let ecrit = fs::read_to_string(&etat.fichier).unwrap();
    assert_eq!(
        ecrit,
        texte_du_paquet().replace("Headlights = H   # phares", "Headlights = J # phares")
    );
    assert_eq!(etat_du_dossier(&banc.paquet()), paquet_avant, "le paquet reste intact");

    let relu = lire(&profil, &banc.racine()).unwrap();
    assert!(relu.personnalise);
    assert_eq!(relu.courant.touches_de(action("Headlights")).noms, ["J"]);
    // La valeur du paquet reste celle du paquet.
    assert_eq!(relu.base.fichier.touches_de(action("Headlights")).noms, ["H"]);
}

#[test]
fn instantane_puis_valeur_du_paquet_puis_tout_remettre() {
    let banc = Banc::nouveau("instantane");
    let profil = banc.profil();
    banc.appliquer(&profil, poser("A", "Space")).unwrap();
    let fichier = fichier_du_profil(&banc.racine(), "G7");
    let avant = fs::read_to_string(&fichier).unwrap();
    let compte = banc.appliquer(&profil, poser("Sensitivity", "0.2")).unwrap();
    let instantane = compte.instantane.expect("instantané de l'ancienne version");
    assert!(instantane.starts_with(banc.racine().join("touches").join("instantanes")));
    assert_eq!(fs::read_to_string(&instantane).unwrap(), avant);
    assert!(compte.message.contains("Ancienne version gardée"), "{}", compte.message);
    // Un seul instantané par minute : celui d'avant la première modification de la minute reste tel quel.
    let suivant = banc.appliquer(&profil, poser("Sensitivity", "0.25")).unwrap();
    assert_ne!(suivant.instantane.as_ref(), Some(&instantane));
    assert_eq!(fs::read_to_string(&instantane).unwrap(), avant);

    let defaut = banc
        .appliquer(&profil, Changement::Defaut { cle: "a".to_owned() })
        .unwrap();
    assert!(defaut.message.contains("Shift, Enter"), "{}", defaut.message);
    // Absente du paquet : la ligne est retirée, la couche prend sa valeur.
    banc.appliquer(&profil, poser("Enabled", "0")).unwrap();
    banc.appliquer(
        &profil,
        Changement::Defaut {
            cle: "Enabled".to_owned(),
        },
    )
    .unwrap();
    let texte = fs::read_to_string(&fichier).unwrap();
    assert!(!texte.contains("Enabled"), "{texte}");

    banc.appliquer(&profil, Changement::ToutDefaut).unwrap();
    assert_eq!(fs::read_to_string(&fichier).unwrap(), texte_du_paquet());
    assert!(banc.appliquer(&profil, Changement::ToutDefaut).unwrap().inchange);
}

#[test]
fn valeur_refusee_n_ecrit_rien() {
    let banc = Banc::nouveau("refus-valeur");
    let profil = banc.profil();
    for changement in [
        poser("MoveUp", "W, Truc"),
        poser("Headlights", "H, J"),
        poser("Sensitivity", "3"),
        poser("Inconnue", "W"),
        Changement::Defaut {
            cle: "Inconnue".to_owned(),
        },
    ] {
        let echec = banc.appliquer(&profil, changement.clone()).unwrap_err();
        assert_eq!(echec.genre, GenreEchec::Valeur, "{changement:?}");
    }
    assert!(!banc.racine().join("touches").exists());
}

#[test]
fn import_invalide_refuse_sans_rien_ecrire() {
    let banc = Banc::nouveau("import");
    let profil = banc.profil();
    banc.appliquer(&profil, poser("Y", "G")).unwrap();
    let fichier = fichier_du_profil(&banc.racine(), "G7");
    let avant = fs::read(&fichier).unwrap();
    let instantanes = banc.racine().join(DOSSIER_INSTANTANES);
    for contenu in [
        "MoveUp = W\nA = Shift, Truc\n".to_owned(),
        "MoveUp = W\nsans egal\n".to_owned(),
        "# rien de connu\nInconnue = 1\n".to_owned(),
        "x".repeat(TAILLE_MAX + 1),
    ] {
        let echec = banc.appliquer(&profil, Changement::Importer { contenu }).unwrap_err();
        assert_eq!(echec.genre, GenreEchec::Refus, "{}", echec.message);
        assert!(echec.message.contains("Rien n'est écrit"), "{}", echec.message);
        assert_eq!(fs::read(&fichier).unwrap(), avant);
        assert!(!instantanes.exists(), "aucun instantané pour un import refusé");
    }
    let valide = "# importé\r\nMoveUp = Z\r\nMoveLeft = Q\r\n";
    banc.appliquer(
        &profil,
        Changement::Importer {
            contenu: valide.to_owned(),
        },
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&fichier).unwrap(), valide);
}

#[test]
fn jamais_d_ecriture_dans_le_paquet_ni_a_travers_une_jonction() {
    // Racine de JLVI rangée dans le paquet : refus, rien n'est écrit.
    let banc = Banc::nouveau("racine-paquet");
    let profil = banc.profil();
    let racine_dans_paquet = banc.paquet().join("jlvi");
    let paquet_avant = etat_du_dossier(&banc.paquet());
    let echec = appliquer(
        &Ecriture {
            racine: &racine_dans_paquet,
            profil: &profil,
            proteges: &banc.proteges(),
        },
        &poser("Headlights", "J"),
    )
    .unwrap_err();
    assert_eq!(echec.genre, GenreEchec::Refus, "{}", echec.message);
    assert_eq!(etat_du_dossier(&banc.paquet()), paquet_avant);

    // Dossier `touches` qui est une jonction vers le paquet : refus, le paquet reste intact.
    let mut banc = Banc::nouveau("jonction");
    let profil = banc.profil();
    let paquet_avant = etat_du_dossier(&banc.paquet());
    let lien = banc.racine().join("touches");
    let cible = banc.paquet();
    banc.jonction(&lien, &cible);
    let echec = banc.appliquer(&profil, poser("Headlights", "J")).unwrap_err();
    assert_eq!(echec.genre, GenreEchec::Refus, "{}", echec.message);
    assert!(echec.message.contains("lien ou une jonction"), "{}", echec.message);
    assert_eq!(etat_du_dossier(&banc.paquet()), paquet_avant);
    assert!(fichier_pour_lancement(&banc.racine(), "G7").is_err());

    // Dossier des instantanés qui est une jonction : refus avant toute écriture.
    let mut banc = Banc::nouveau("jonction-instantanes");
    let profil = banc.profil();
    banc.appliquer(&profil, poser("Headlights", "J")).unwrap();
    let avant = fs::read(fichier_du_profil(&banc.racine(), "G7")).unwrap();
    let paquet_avant = etat_du_dossier(&banc.paquet());
    let lien = banc.racine().join(DOSSIER_INSTANTANES);
    let cible = banc.paquet();
    banc.jonction(&lien, &cible);
    let echec = banc.appliquer(&profil, poser("Headlights", "K")).unwrap_err();
    assert_eq!(echec.genre, GenreEchec::Refus, "{}", echec.message);
    assert_eq!(fs::read(fichier_du_profil(&banc.racine(), "G7")).unwrap(), avant);
    assert_eq!(etat_du_dossier(&banc.paquet()), paquet_avant);
}

#[test]
fn fichier_pour_lancement_seulement_s_il_existe() {
    let banc = Banc::nouveau("lancement");
    let profil = banc.profil();
    assert_eq!(fichier_pour_lancement(&banc.racine(), "G7").unwrap(), None);
    fs::create_dir_all(banc.racine().join("touches")).unwrap();
    assert_eq!(fichier_pour_lancement(&banc.racine(), "G7").unwrap(), None);
    banc.appliquer(&profil, poser("Headlights", "J")).unwrap();
    let final_ = fichier_pour_lancement(&banc.racine(), "g7")
        .unwrap()
        .expect("fichier du profil");
    assert!(
        final_.texte().to_ascii_lowercase().ends_with(r"\touches\g7.ini"),
        "{final_}"
    );
    assert!(Path::new(final_.texte()).is_absolute());
    assert_eq!(fichier_pour_lancement(&banc.racine(), "H4").unwrap(), None);
}

#[test]
fn base_dans_l_ordre_de_recherche_de_la_couche() {
    let banc = Banc::nouveau("base");
    let mut profil = banc.profil();
    assert_eq!(
        base_du_profil(&profil, &banc.racine()).unwrap().origine,
        OrigineBase::Paquet
    );
    fs::remove_file(banc.paquet().join(NOM_FICHIER_COUCHE)).unwrap();
    fs::write(banc.paquet().join("bin").join(NOM_FICHIER_COUCHE), "MoveUp = I\n").unwrap();
    assert_eq!(
        base_du_profil(&profil, &banc.racine()).unwrap().origine,
        OrigineBase::Exe
    );
    fs::remove_file(banc.paquet().join("bin").join(NOM_FICHIER_COUCHE)).unwrap();
    let couche = base_du_profil(&profil, &banc.racine()).unwrap();
    assert_eq!((couche.origine, couche.chemin), (OrigineBase::Couche, None));
    assert_eq!(couche.fichier.texte(), catalogue::FICHIER_DE_LA_COUCHE);
    let donnees = profil.chemin_donnees(&banc.racine()).join("larp");
    fs::create_dir_all(&donnees).unwrap();
    fs::write(donnees.join(NOM_FICHIER_COUCHE), "MoveUp = K\n").unwrap();
    assert_eq!(
        base_du_profil(&profil, &banc.racine()).unwrap().origine,
        OrigineBase::Donnees
    );
    profil
        .variables
        .push((VARIABLE.to_owned(), r"{donnees}\mes-touches.ini".to_owned()));
    assert_eq!(
        base_du_profil(&profil, &banc.racine()).unwrap().origine,
        OrigineBase::Couche
    );
    fs::write(
        profil.chemin_donnees(&banc.racine()).join("mes-touches.ini"),
        "MoveUp = L\n",
    )
    .unwrap();
    let variable = base_du_profil(&profil, &banc.racine()).unwrap();
    assert_eq!(variable.origine, OrigineBase::Variable);
    assert_eq!(variable.fichier.touches_de(action("MoveUp")).noms, ["L"]);
}

#[test]
fn renommage_et_suppression_du_profil_suivis() {
    let banc = Banc::nouveau("renommage");
    let profil = banc.profil();
    let racine = banc.racine();
    assert_eq!(suivre_renommage(&racine, &banc.proteges(), "G7", "G8").unwrap(), None);
    banc.appliquer(&profil, poser("Headlights", "J")).unwrap();
    let contenu = fs::read(fichier_du_profil(&racine, "G7")).unwrap();
    // Un fichier orphelin portait déjà le nouveau nom : il est mis de côté, jamais écrasé.
    fs::write(fichier_du_profil(&racine, "G8"), "MoveUp = O\n").unwrap();
    let arrivee = suivre_renommage(&racine, &banc.proteges(), "G7", "G8").unwrap();
    assert_eq!(arrivee, Some(fichier_du_profil(&racine, "G8")));
    assert!(!fichier_du_profil(&racine, "G7").exists());
    assert_eq!(fs::read(fichier_du_profil(&racine, "G8")).unwrap(), contenu);
    let de_cote: Vec<String> = fs::read_dir(racine.join(DOSSIER_INSTANTANES))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(de_cote.iter().any(|nom| nom.starts_with("remplace-G8-")), "{de_cote:?}");

    let mis_de_cote = mettre_de_cote(&racine, &banc.proteges(), "G8").unwrap().unwrap();
    assert!(!fichier_du_profil(&racine, "G8").exists());
    assert_eq!(fs::read(&mis_de_cote).unwrap(), contenu);
    assert!(
        mis_de_cote
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("supprime-G8-")
    );
    assert_eq!(mettre_de_cote(&racine, &banc.proteges(), "G8").unwrap(), None);
}

#[test]
fn export_vers_un_fichier_controle() {
    let banc = Banc::nouveau("export");
    let profil = banc.profil();
    let racine = banc.racine();
    let proteges = banc.proteges();
    let ecriture = Ecriture {
        racine: &racine,
        profil: &profil,
        proteges: &proteges,
    };
    let dans_la_racine = exporter_dans_la_racine(&ecriture).unwrap();
    assert!(dans_la_racine.starts_with(banc.racine().join(DOSSIER_EXPORTS)));
    assert_eq!(fs::read_to_string(&dans_la_racine).unwrap(), texte_du_paquet());
    let ailleurs = banc.base.join("mes-touches.ini");
    exporter_vers(&ecriture, &ailleurs, false).unwrap();
    assert_eq!(
        exporter_vers(&ecriture, &ailleurs, false).unwrap_err().genre,
        GenreEchec::Refus
    );
    exporter_vers(&ecriture, &ailleurs, true).unwrap();
    let paquet_avant = etat_du_dossier(&banc.paquet());
    for refuse in [
        banc.paquet().join("export.ini"),
        banc.base.join("jeu").join("export.ini"),
        banc.base.join("jlvi").join("jlvi.json"),
        fichier_du_profil(&racine, "G7"),
    ] {
        let echec = exporter_vers(&ecriture, &refuse, true).unwrap_err();
        assert_eq!(echec.genre, GenreEchec::Refus, "{}", refuse.display());
        assert!(!refuse.exists());
    }
    assert_eq!(etat_du_dossier(&banc.paquet()), paquet_avant);
}

#[test]
fn adapter_les_lettres_a_l_azerty() {
    let banc = Banc::nouveau("azerty");
    let profil = banc.profil();
    let compte = banc
        .appliquer(&profil, Changement::Adapter(Disposition::Azerty))
        .unwrap();
    assert!(compte.message.contains("MoveUp W → Z"), "{}", compte.message);
    let etat = lire(&profil, &banc.racine()).unwrap();
    let noms = |cle: &str| etat.courant.touches_de(action(cle)).noms;
    assert_eq!(noms("MoveUp"), ["Z"]);
    assert_eq!(noms("MoveLeft"), ["Q"]);
    assert_eq!(noms("MoveDown"), ["S"]);
    assert_eq!(noms("MoveRight"), ["D"]);
    assert_eq!(noms("RB"), ["A", "Mouse5"]);
    assert_eq!(noms("AircraftYawLeft"), ["A"]);
    assert_eq!(noms("Headlights"), ["H"]);
    // Les touches gardent leur place : aucun conflit nouveau, aucun problème.
    assert_eq!(etat.conflits(), Vec::new());
    assert_eq!(etat.problemes(), Vec::new());
    // Le fichier garde la marque de l'adaptation : un commentaire, que la couche ignore.
    assert_eq!(disposition_adaptee(&etat), Some(Disposition::Azerty));
    assert_eq!(etat.courant.adaptation(), Some(Disposition::Azerty));
    // Adapter une seconde fois ne change plus rien : jamais de double échange.
    assert!(
        banc.appliquer(&profil, Changement::Adapter(Disposition::Azerty))
            .unwrap()
            .inchange
    );
    // « QWERTY » remet les lettres comme dans le paquet, marque retirée.
    let compte = banc
        .appliquer(&profil, Changement::Adapter(Disposition::Qwerty))
        .unwrap();
    assert!(compte.message.contains("MoveUp Z → W"), "{}", compte.message);
    let fichier = fichier_du_profil(&banc.racine(), "G7");
    assert_eq!(fs::read_to_string(&fichier).unwrap(), texte_du_paquet());
    assert!(
        banc.appliquer(&profil, Changement::Adapter(Disposition::Qwerty))
            .unwrap()
            .inchange
    );
    // Passer d'une adaptation à l'autre défait d'abord la première.
    banc.appliquer(&profil, Changement::Adapter(Disposition::Qwertz))
        .unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(disposition_adaptee(&etat), Some(Disposition::Qwertz));
    banc.appliquer(&profil, Changement::Adapter(Disposition::Azerty))
        .unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(disposition_adaptee(&etat), Some(Disposition::Azerty));
    assert_eq!(etat.courant.touches_de(action("MoveUp")).noms, ["Z"]);
    assert_eq!(Disposition::Qwertz.lettre_a_la_place_de(b'Z'), b'Y');
    assert_eq!(Disposition::depuis(" AZERTY "), Some(Disposition::Azerty));
}

/// Les trois modes « par position » de la couche (`KeyboardLayout`) lisent un fichier écrit pour le QWERTY : y passer
/// remet d'abord les lettres que le bouton « Adapter » avait échangées, en une seule écriture ; « Adapter » est refusé
/// tant que la couche lit par position, et revenir à `auto` ne rééchange rien.
#[test]
fn passer_par_position_remet_d_abord_les_lettres_du_qwerty() {
    let banc = Banc::nouveau("position");
    let profil = banc.profil();
    banc.appliquer(&profil, Changement::Adapter(Disposition::Azerty))
        .unwrap();
    let compte = banc.appliquer(&profil, poser("KeyboardLayout", "position")).unwrap();
    assert!(compte.message.contains("MoveUp Z → W"), "{}", compte.message);
    let etat = lire(&profil, &banc.racine()).unwrap();
    let noms = |etat: &Etat, cle: &str| etat.courant.touches_de(action(cle)).noms;
    assert_eq!(noms(&etat, "MoveUp"), ["W"]);
    assert_eq!(noms(&etat, "MoveLeft"), ["A"]);
    assert_eq!(
        etat.courant.valeur_de(reglage("KeyboardLayout")),
        ("physical".to_owned(), true)
    );
    assert_eq!(disposition_adaptee(&etat), None);
    assert_eq!(lecture_des_lettres(&profil, &etat.courant).effective, "physical");
    // D'un mode par position à un autre : rien n'est échangé.
    banc.appliquer(&profil, poser("KeyboardLayout", "azerty")).unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(noms(&etat, "MoveUp"), ["W"]);
    // « Adapter » est refusé, sans rien écrire.
    let fichier = fichier_du_profil(&banc.racine(), "G7");
    let avant = fs::read(&fichier).unwrap();
    let echec = banc
        .appliquer(&profil, Changement::Adapter(Disposition::Azerty))
        .unwrap_err();
    assert_eq!(echec.genre, GenreEchec::Valeur, "{}", echec.message);
    assert_eq!(fs::read(&fichier).unwrap(), avant);
    // Retour aux lettres imprimées : rien n'est rééchangé, et « Adapter » redevient possible.
    banc.appliquer(&profil, poser("KeyboardLayout", "auto")).unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(noms(&etat, "MoveUp"), ["W"]);
    banc.appliquer(&profil, Changement::Adapter(Disposition::Azerty))
        .unwrap();
    // La valeur du paquet (auto) ne rééchange rien non plus, et un mode par position par « valeur du paquet » non plus.
    banc.appliquer(
        &profil,
        Changement::Defaut {
            cle: "KeyboardLayout".to_owned(),
        },
    )
    .unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(noms(&etat, "MoveUp"), ["Z"]);
}

/// Un fichier adapté par le bouton avant que JLVI n'y laisse sa marque (Z, Q à la place de W, A du paquet) est
/// reconnu : un mode par position le remet aussi en QWERTY.
#[test]
fn adaptation_sans_marque_reconnue_d_apres_le_paquet() {
    let banc = Banc::nouveau("sans-marque");
    let profil = banc.profil();
    banc.appliquer(&profil, poser("MoveUp", "Z")).unwrap();
    banc.appliquer(&profil, poser("MoveLeft", "Q")).unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(etat.courant.adaptation(), None);
    assert_eq!(disposition_adaptee(&etat), Some(Disposition::Azerty));
    banc.appliquer(&profil, poser("KeyboardLayout", "physical")).unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(etat.courant.touches_de(action("MoveUp")).noms, ["W"]);
    assert_eq!(etat.courant.touches_de(action("MoveLeft")).noms, ["A"]);
    // Un seul des deux échangé : rien n'est reconnu.
    let banc = Banc::nouveau("sans-marque-partiel");
    let profil = banc.profil();
    banc.appliquer(&profil, poser("MoveUp", "Z")).unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(disposition_adaptee(&etat), None);
}

/// `LARP_KEYBOARD_LAYOUT` du profil l'emporte sur `KeyboardLayout` du fichier, comme dans la couche ; une valeur qu'elle
/// ne prend pas est ignorée (le fichier vaut).
#[test]
fn la_variable_du_profil_l_emporte_sur_le_fichier() {
    let banc = Banc::nouveau("variable-disposition");
    let mut profil = banc.profil();
    let fichier = Fichier::lire("KeyboardLayout = qwertz\nMoveUp = W\n");
    assert_eq!(lecture_des_lettres(&profil, &fichier).effective, "qwertz");
    profil
        .variables
        .push(("LARP_KEYBOARD_LAYOUT".to_owned(), "physical".to_owned()));
    let lecture = lecture_des_lettres(&profil, &fichier);
    assert_eq!(
        (
            lecture.fichier.as_str(),
            lecture.variable.as_deref(),
            lecture.effective.as_str()
        ),
        ("qwertz", Some("physical"), "physical")
    );
    assert!(!lecture.par_lettres_imprimees());
    let echec = banc
        .appliquer(&profil, Changement::Adapter(Disposition::Azerty))
        .unwrap_err();
    assert_eq!(echec.genre, GenreEchec::Valeur, "{}", echec.message);
    profil.variables[0].1 = "dvorak".to_owned();
    assert_eq!(lecture_des_lettres(&profil, &fichier).effective, "qwertz");
    assert_eq!(lecture_des_lettres(&profil, &Fichier::lire("")).effective, "auto");
}

/// Le menu F10 (ou un import) a pu passer en mode par position un fichier adapté par le bouton : avant la partie,
/// JLVI remet les lettres du QWERTY, avec un instantané ; ensuite il n'y a plus rien à corriger.
#[test]
fn double_echange_corrige_avant_la_partie() {
    let banc = Banc::nouveau("double-echange");
    let profil = banc.profil();
    let ecriture = |profil: &Profil| -> Option<CompteRendu> {
        corriger_double_echange(&Ecriture {
            racine: &banc.racine(),
            profil,
            proteges: &banc.proteges(),
        })
        .unwrap()
    };
    assert_eq!(ecriture(&profil), None, "aucun fichier propre au profil");
    banc.appliquer(&profil, Changement::Adapter(Disposition::Azerty))
        .unwrap();
    assert_eq!(ecriture(&profil), None, "lettres imprimées : rien à corriger");
    // Le menu F10 écrit lui-même la ligne, sans rien rééchanger.
    let fichier = fichier_du_profil(&banc.racine(), "G7");
    let texte = fs::read_to_string(&fichier).unwrap();
    fs::write(&fichier, format!("{texte}KeyboardLayout = physical\r\n")).unwrap();
    let compte = ecriture(&profil).expect("double échange corrigé");
    assert!(compte.message.contains("MoveUp Z → W"), "{}", compte.message);
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(etat.courant.touches_de(action("MoveUp")).noms, ["W"]);
    assert_eq!(disposition_adaptee(&etat), None);
    assert_eq!(ecriture(&profil), None);
}

/// Ajouter ou retirer une touche part du fichier tel qu'il est sur le disque (le menu F10 a pu le réécrire), jamais
/// d'une copie gardée par la page.
#[test]
fn ajouter_et_retirer_une_touche_depuis_le_disque() {
    let banc = Banc::nouveau("disque");
    let profil = banc.profil();
    banc.appliquer(&profil, poser("Sensitivity", "0.2")).unwrap();
    // Le jeu réécrit le fichier pendant que la page est ouverte.
    let fichier = fichier_du_profil(&banc.racine(), "G7");
    let texte = fs::read_to_string(&fichier)
        .unwrap()
        .replace("MoveUp = W", "MoveUp = Up");
    fs::write(&fichier, texte).unwrap();
    banc.appliquer(
        &profil,
        Changement::AjouterTouche {
            cle: "MoveUp".to_owned(),
            touche: "w".to_owned(),
        },
    )
    .unwrap();
    let noms = || {
        lire(&profil, &banc.racine())
            .unwrap()
            .courant
            .touches_de(action("MoveUp"))
            .noms
    };
    assert_eq!(noms(), ["Up", "W"]);
    banc.appliquer(
        &profil,
        Changement::RetirerTouche {
            cle: "MoveUp".to_owned(),
            touche: "UP".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(noms(), ["W"]);
    banc.appliquer(
        &profil,
        Changement::RetirerTouche {
            cle: "MoveUp".to_owned(),
            touche: "W".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(noms(), Vec::<String>::new());
    // Une action à une seule touche n'en prend pas une deuxième.
    let echec = banc
        .appliquer(
            &profil,
            Changement::AjouterTouche {
                cle: "Headlights".to_owned(),
                touche: "J".to_owned(),
            },
        )
        .unwrap_err();
    assert_eq!(echec.genre, GenreEchec::Valeur, "{}", echec.message);
}

/// `KeyboardLayout` et `ScrollScopeZoom` : une valeur que la couche ne prend pas est ignorée par elle (dite au journal),
/// sans refuser le fichier ; JLVI le signale sans le bloquer, et écrit le zoom de lunette en 1 ou 0.
#[test]
fn disposition_et_zoom_de_lunette_comme_la_couche() {
    let fichier = Fichier::lire("KeyboardLayout = dvorak\nScrollScopeZoom = peut-etre\nKeyboardLayout = FR\n");
    let resume: Vec<(usize, GenreProbleme, bool)> = analyser(&fichier)
        .iter()
        .map(|p| (p.ligne, p.genre.clone(), p.bloquant()))
        .collect();
    assert_eq!(
        resume,
        vec![
            (1, GenreProbleme::ValeurIgnoree, false),
            (2, GenreProbleme::ValeurIgnoree, false),
            (3, GenreProbleme::Doublon, false),
        ]
    );
    assert_eq!(
        fichier.valeur_de(reglage("KeyboardLayout")),
        ("azerty".to_owned(), true)
    );
    assert_eq!(valeur_de_reglage(reglage("ScrollScopeZoom"), "on").unwrap(), "1");
    assert!(valeur_de_reglage(reglage("KeyboardLayout"), "dvorak").is_err());
    let banc = Banc::nouveau("lunette");
    let profil = banc.profil();
    banc.appliquer(&profil, poser("scroll_scope_zoom", "1")).unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert_eq!(
        etat.courant.valeur_de(reglage("ScrollScopeZoom")),
        ("1".to_owned(), true)
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Catalogue
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn noms_de_touches_comme_la_couche() {
    assert_eq!(touche_virtuelle("w"), Some(b'W'));
    assert_eq!(touche_virtuelle(" 7 "), Some(b'7'));
    assert_eq!(touche_virtuelle("leftctrl"), Some(0xA2));
    assert_eq!(touche_virtuelle("Menu"), Some(18), "Menu est Alt pour la couche");
    assert_eq!(touche_virtuelle("0x0e"), Some(catalogue::MOLETTE_HAUT));
    for inconnue in ["", "0x", "0x0", "0xFF", "0x100", "Échap", "F13", "ab"] {
        assert_eq!(touche_virtuelle(inconnue), None, "{inconnue}");
    }
    assert_eq!(nom_de_touche(0x63), "Num3");
    assert_eq!(nom_de_touche(0x7B), "F12");
    assert_eq!(nom_de_touche(0x6B), "0x6B");
    // Chaque nom écrit se relit en sa touche.
    for (touche, nom) in catalogue::touches_nommees() {
        assert_eq!(touche_virtuelle(&nom), Some(touche), "{nom}");
    }
    assert_eq!(
        catalogue::touches_nommees().len(),
        26 + 10 + 10 + 12 + catalogue::NOMS_ECRITS.len()
    );
}

#[test]
fn chaque_action_et_reglage_a_ses_textes() {
    assert_eq!(catalogue::segment_de_texte("MoveUp"), "move_up");
    assert_eq!(catalogue::segment_de_texte("AircraftYawLeft"), "aircraft_yaw_left");
    assert_eq!(catalogue::segment_de_texte("LB"), "lb");
    assert_eq!(catalogue::segment_de_texte("InvertY"), "invert_y");
    for cle in cles_du_catalogue() {
        assert!(existe(&cle), "clé absente de fr.json : {cle}");
    }
    for cle in [
        "touches.base.variable",
        "touches.base.paquet",
        "touches.base.exe",
        "touches.base.donnees",
        "touches.base.couche",
        "touches.probleme.sans_egal",
        "touches.probleme.touche_inconnue",
        "touches.probleme.plusieurs_touches",
        "touches.probleme.valeur_invalide",
        "touches.probleme.hors_bornes",
        "touches.probleme.cle_inconnue",
        "touches.probleme.doublon",
        "touches.conflit.partage",
        "touches.conflit.raccourci",
        "touches.conflit.action",
        "touches.refus.cle_inconnue",
        "touches.refus.touche_inconnue",
        "touches.refus.une_seule",
        "touches.refus.valeur_invalide",
        "touches.refus.hors_bornes",
        "touches.refus.fichier_bloque",
        "touches.refus.import_invalide",
        "touches.refus.import_vide",
        "touches.refus.trop_grand",
        "touches.refus.import_trop_grand",
        "touches.refus.illisible",
        "touches.refus.export_existe",
        "touches.refus.export_nom",
        "touches.ecrit.cree",
        "touches.ecrit.modifie",
        "touches.ecrit.defaut",
        "touches.ecrit.tout_defaut",
        "touches.ecrit.importe",
        "touches.ecrit.adapte",
        "touches.ecrit.inchange",
        "touches.ecrit.instantane",
        "touches.valeur_de_la_couche",
        "touches.remarque.mnk_coupe",
        "touches.remarque.prompts",
        "refus.lien_sous_racine",
        "erreur.lecture",
        "erreur.ecriture",
    ] {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
    // Chaque réglage accepte lui-même sa valeur « si absent ».
    for reglage in REGLAGES {
        assert!(
            normaliser_reglage(reglage, reglage.si_absent).is_some(),
            "{}",
            reglage.cle
        );
    }
    // Aucun nom n'est à la fois une action et un réglage.
    for action in ACTIONS {
        assert!(reglage_nomme(action.cle).is_none(), "{}", action.cle);
    }
}

#[test]
fn remarques_du_profil_sur_les_variables() {
    let banc = Banc::nouveau("remarques");
    let mut profil = banc.profil();
    assert!(remarques_du_profil(&profil).is_empty());
    profil.variables.push(("LARP_MNK".to_owned(), "0".to_owned()));
    profil.variables.push(("LARP_PROMPTS".to_owned(), "xbox".to_owned()));
    let remarques = remarques_du_profil(&profil);
    assert_eq!(remarques.len(), 2);
    assert!(remarques[1].contains("LARP_PROMPTS=xbox"), "{}", remarques[1]);
}

/// Compare le catalogue figé à `mnk.rs` de la couche, si `JLVI_COUCHE_MNK` le donne (chemin du fichier `mnk.rs`, ou
/// du dépôt de la couche) : noms de touches acceptés et écrits, actions et réglages lus par `parse`, contrôles du menu
/// F10 et fichier par défaut. Sans la variable, la comparaison est annoncée sautée ; donnée mais introuvable, c'est
/// un échec.
#[test]
fn catalogue_conforme_a_la_couche() {
    let Some(donne) = std::env::var_os("JLVI_COUCHE_MNK") else {
        println!(
            "[saut] catalogue_conforme_a_la_couche : comparaison à mnk.rs sautée : référence absente (JLVI_COUCHE_MNK non donnée)"
        );
        return;
    };
    let mut chemin = PathBuf::from(donne);
    if chemin.is_dir() {
        chemin = chemin.join(r"crates\larp-hle\src\modules\gameinput\mnk.rs");
    }
    let source = fs::read_to_string(&chemin)
        .unwrap_or_else(|e| panic!("JLVI_COUCHE_MNK donnée mais illisible : {} ({e})", chemin.display()))
        .replace("\r\n", "\n");
    comparer_a_la_couche(&source);
}

/// Texte entre `debut` et la première occurrence de `fin` après lui.
fn morceau<'a>(source: &'a str, debut: &str, fin: &str) -> &'a str {
    let depart = source.find(debut).unwrap_or_else(|| panic!("{debut} absent de mnk.rs"));
    let reste = &source[depart..];
    let arret = reste
        .find(fin)
        .unwrap_or_else(|| panic!("fin {fin:?} absente après {debut}"));
    &reste[..arret]
}

/// Chaînes entre guillemets d'un texte, dans l'ordre.
fn chaines(texte: &str) -> Vec<String> {
    texte.split('"').skip(1).step_by(2).map(str::to_owned).collect()
}

/// Valeur d'une expression de touche de `mnk.rs` : `0x41`, `65`, `WHEEL_UP`, `WHEEL_DOWN`.
fn valeur_de_touche(expression: &str) -> u8 {
    let expression = expression.trim().trim_end_matches(',').trim();
    match expression {
        "WHEEL_UP" => catalogue::MOLETTE_HAUT,
        "WHEEL_DOWN" => catalogue::MOLETTE_BAS,
        _ => match expression.strip_prefix("0x") {
            Some(hexa) => u8::from_str_radix(hexa, 16).unwrap_or_else(|_| panic!("{expression}")),
            None => expression.parse().unwrap_or_else(|_| panic!("{expression}")),
        },
    }
}

fn comparer_a_la_couche(source: &str) {
    // 1. Noms acceptés (fonction `key`) : chaque bras `"A" | "B" => valeur,`.
    let corps = morceau(source, "fn key(name: &str)", "\n}");
    let mut acceptes: Vec<(String, u8)> = Vec::new();
    for ligne in corps
        .lines()
        .filter(|l| l.contains("=>") && l.trim_start().starts_with('"'))
    {
        let (noms, valeur) = ligne.split_once("=>").unwrap();
        let valeur = valeur_de_touche(valeur);
        acceptes.extend(chaines(noms).into_iter().map(|nom| (nom, valeur)));
    }
    let mut figes: Vec<(String, u8)> = catalogue::NOMS_ACCEPTES
        .iter()
        .map(|(nom, touche)| ((*nom).to_owned(), *touche))
        .collect();
    acceptes.sort();
    figes.sort();
    assert_eq!(figes, acceptes, "noms de touches acceptés par la couche");

    // 2. Noms écrits (fonction `vk_name`) : chaque bras `N => "Nom".to_owned(),`, plus Num et F.
    let corps = morceau(source, "pub(crate) fn vk_name(vk: u8)", "\n}");
    let mut ecrits: Vec<(u8, String)> = Vec::new();
    for ligne in corps
        .lines()
        .filter(|l| l.contains("=> \"") && l.contains(".to_owned()"))
    {
        let (valeur, nom) = ligne.split_once("=>").unwrap();
        ecrits.push((valeur_de_touche(valeur), chaines(nom).remove(0)));
    }
    let mut figes: Vec<(u8, String)> = catalogue::NOMS_ECRITS
        .iter()
        .map(|(touche, nom)| (*touche, (*nom).to_owned()))
        .collect();
    ecrits.sort();
    figes.sort();
    assert_eq!(figes, ecrits, "noms de touches écrits par la couche");
    assert!(corps.contains(r#"0x60..=0x69 => format!("Num{}", vk - 0x60)"#));
    assert!(corps.contains(r#"0x70..=0x7B => format!("F{}", vk - 0x6F)"#));

    // 3. Actions et réglages lus par `parse` : boutons, axes, et chaque `eq_ignore_ascii_case("…")`.
    let boutons = chaines(morceau(source, "const BUTTONS:", "];"));
    let axes = chaines(morceau(source, "const AXES:", "];"));
    let parse = morceau(source, "fn parse(file: &str)", "\n}");
    let lignes_nommees: Vec<&str> = parse
        .lines()
        .filter(|l| l.contains("eq_ignore_ascii_case(\""))
        .collect();
    let nommes = chaines(&lignes_nommees.join("\n"));
    let bas = |nom: &String| nom.to_ascii_lowercase();
    let mut de_la_couche: Vec<String> = boutons.into_iter().chain(axes).chain(nommes).map(|n| bas(&n)).collect();
    de_la_couche.sort();
    de_la_couche.dedup();
    let mut connus: Vec<String> = ACTIONS
        .iter()
        .flat_map(|a| std::iter::once(a.cle).chain(a.alias.iter().copied()))
        .chain(
            REGLAGES
                .iter()
                .flat_map(|r| std::iter::once(r.cle).chain(r.alias.iter().copied())),
        )
        .map(|n| n.to_ascii_lowercase())
        .collect();
    connus.sort();
    connus.dedup();
    assert_eq!(connus, de_la_couche, "actions et réglages lus par la couche");

    // 4. Les contrôles du menu F10 sont tous des actions connues.
    let controles = morceau(source, "pub(crate) const CONTROLS:", "];");
    for ligne in controles.lines().filter(|l| l.contains("key: \"")) {
        let cle = ligne.split("key: \"").nth(1).unwrap().split('"').next().unwrap();
        assert!(action_nommee(cle).is_some(), "contrôle F10 inconnu : {cle}");
    }

    // 5. Le fichier par défaut de la couche.
    let defaut = morceau(source, "const DEFAULT_BINDINGS_INI: &str = \"\\\n", "\";");
    let defaut = defaut.split_once("\\\n").unwrap().1;
    assert_eq!(
        defaut,
        catalogue::FICHIER_DE_LA_COUCHE,
        "fichier par défaut de la couche"
    );
}

#[test]
fn schemas_classique_et_standard() {
    let banc = Banc::nouveau("schemas");
    let profil = banc.profil();
    let action = |cle: &str| action_nommee(cle).unwrap();
    let compte = banc.appliquer(&profil, Changement::Schema(Schema::Standard)).unwrap();
    assert!(!compte.inchange);
    let etat = lire(&profil, &banc.racine()).unwrap();
    let noms = |cle: &str| etat.courant.touches_de(action(cle)).noms;
    assert_eq!(noms("A"), ["Space", "Enter"]);
    assert_eq!(noms("B"), ["Ctrl", "Backspace"]);
    assert_eq!(noms("X"), ["R", "X"]);
    assert_eq!(noms("LS"), ["Shift"]);
    assert_eq!(noms("View"), ["V", "M"]);
    assert_eq!(etat.courant.valeur_de(reglage_nomme("SprintMode").unwrap()).0, "hold");
    // Les autres touches restent celles du fichier ; le fichier reste lisible par la couche.
    assert_eq!(noms("MoveUp"), ["W"]);
    assert!(etat.problemes().iter().all(|p| !p.bloquant()));
    assert!(Schema::Standard.applique(&etat.courant));
    assert!(!Schema::Classique.applique(&etat.courant));
    // Le même schéma une seconde fois : rien à écrire.
    assert!(banc.appliquer(&profil, Changement::Schema(Schema::Standard)).unwrap().inchange);
    // Retour au schéma classique, celui du fichier par défaut de la couche (sauf View, qui gagne M pour la carte).
    banc.appliquer(&profil, Changement::Schema(Schema::Classique)).unwrap();
    let etat = lire(&profil, &banc.racine()).unwrap();
    assert!(Schema::Classique.applique(&etat.courant));
    assert_eq!(etat.courant.touches_de(action("A")).noms, ["Shift", "Enter"]);
    assert_eq!(etat.courant.valeur_de(reglage_nomme("SprintMode").unwrap()).0, "tap");
    for schema in Schema::TOUS {
        assert_eq!(Schema::depuis(schema.identifiant()), Some(schema));
        assert!(existe(&format!("touches.schema.{}.nom", schema.identifiant())));
        assert!(existe(&format!("touches.schema.{}.description", schema.identifiant())));
        // Chaque valeur est acceptée par le catalogue.
        for (cle, valeur) in schema.valeurs() {
            match action_nommee(cle) {
                Some(a) => assert!(valeur_d_action(a, valeur).is_ok(), "{cle}={valeur}"),
                None => assert!(valeur_de_reglage(reglage_nomme(cle).unwrap(), valeur).is_ok(), "{cle}={valeur}"),
            }
        }
    }
    assert_eq!(Schema::depuis("autre"), None);
}
