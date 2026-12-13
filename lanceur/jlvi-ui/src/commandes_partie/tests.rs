//! Tests des compléments Jouer et Shaders, sans le vrai jeu : l'installation temporaire de `jlvi-cli`
//! (`jlvi-cli\tests\commun`), dont le paquet lance `jlvi-faux-larp` sous un nom neutre. L'arrêt du jeu est essayé sur
//! ce faux jeu seulement, lancé par la partie du test.

use std::fs;
use std::thread;
use std::time::Instant;

use super::*;
use crate::commandes_jouer::{EtatPartie, lancer};
use jlvi_cli::{CODE_PARTIE_EN_ERREUR, CODE_REFUS, CODE_SUCCES};
use jlvi_core::arret::ProcessusArretable;
use jlvi_core::config::Config;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::{self, EtatPc};
use jlvi_core::textes::existe;

use crate::commun_essais as commun;

use commun::{Installation, PROFIL, ReglagesProfil};

fn relever_sans_processus(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let mut etat = gardes::relever(profil, config, empreintes);
    etat.processus = Some(Vec::new());
    etat
}

fn contexte(installation: &Installation) -> Contexte {
    Contexte {
        config: Some(installation.config.clone()),
        relever: relever_sans_processus,
        verrou_partie: installation.verrou.clone(),
    }
}

/// Attend que `condition` soit vraie (une minute au plus).
fn attendre(etat: &EtatJouer, quoi: &str, condition: impl Fn(&EtatPartie) -> bool) -> EtatPartie {
    let debut = Instant::now();
    loop {
        let partie = etat.partie_courante().expect("une partie a été demandée");
        if condition(&partie) {
            return partie;
        }
        assert!(
            debut.elapsed() < Duration::from_secs(60),
            "{quoi} : trop long\n{partie:#?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Scénario d'une partie de 100 minutes, rejoué 100 fois plus vite : deux blocs de 5 s au début, puis une très
/// longue attente que seul l'arrêt du jeu interrompt.
const SCENARIO_LONG: &str = "\
# titre : Partie longue, pour l'arrêt du jeu par JLVI
# code attendu : 0
# durée : 6000,0 s
# attendu :
#   - deux lignes de rythme à 0 s et 5 s (149 images, 2380 objets par image au dernier bloc) ;
#   - puis plus rien : le test arrête le faux jeu bien avant la fin.
0\terreur\t{h}  INFO larp_gpu::host: times between presents over 150 frames: shortest 32.4 ms, median 33.3, 95th percentile 33.8, 99th 34.0, longest 34.4; change from one to the next: median 0.3 ms, 95th percentile 1.0, largest 1.5
1\terreur\t{h}  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (5.0 ms preparing: copies 0.1 ms 0.2 MB; 0.0 ms on the GPU; 0.1 ms copying back 0.0 MB), 2259 draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions; the card about 72% busy
5000\terreur\t{h}  INFO larp_gpu::host: times between presents over 149 frames: shortest 32.4 ms, median 33.3, 95th percentile 33.8, 99th 34.0, longest 34.4; change from one to the next: median 0.3 ms, 95th percentile 1.0, largest 1.5
5001\terreur\t{h}  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (5.0 ms preparing: copies 0.1 ms 0.2 MB; 0.0 ms on the GPU; 0.1 ms copying back 0.0 MB), 2380 draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions; the card about 72% busy
6000000\terreur\t{h}  INFO larp_gpu::host: fin de la partie longue
exit\t0
";

/// Profil de test dont le faux jeu rejoue [`SCENARIO_LONG`].
fn profil_de_partie_longue(installation: &Installation) {
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let scenario = installation.dossier.join("partie-longue.txt");
    fs::write(&scenario, SCENARIO_LONG).unwrap();
    let fichier = installation.racine.join("profils").join("test.json");
    let texte = fs::read_to_string(&fichier).unwrap();
    let repere = commun::json(&commun::scenario("03-partie-3-minutes.txt").display().to_string());
    assert!(texte.contains(&repere) && texte.contains("\"1000\""));
    let texte = texte
        .replace(&repere, &commun::json(&scenario.display().to_string()))
        .replace("\"1000\"", "\"100\"");
    fs::write(&fichier, texte).unwrap();
}

#[test]
fn cles_utilisees_presentes() {
    for cle in [
        "partie.arret.refus_aucune",
        "partie.arret.refus_pas_lance",
        "partie.arret.refus_poignee",
        "partie.arret.echec",
        "refus.operation_en_cours",
        "operation.arret_jeu",
        "operation.partie",
        "journal.action.arret",
        "journal.action.suppression",
        "partie.dernier_bloc",
        "partie.dernier_bloc_sans_objets",
        "partie.dernier_bloc_attente",
        "shaders.cache.absent",
        "shaders.cache.vide",
        "shaders.cache.detail",
        "shaders.cache.supprime",
        "confirmation.supprimer_cache.texte",
        "cli.profil_inconnu",
        "commun.aucun",
        "erreur.interne",
    ]
    .iter()
    .chain(jlvi_core::arret::CLES_TEXTE)
    .chain(cache_shaders::CLES_TEXTE)
    {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
}

#[test]
fn arret_refuse_sans_partie_lancee_par_cette_fenetre() {
    let installation = Installation::nouvelle("ui-arret-sans-partie");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let etat = EtatJouer::avec(contexte(&installation));
    let arret = EtatArret::default();

    // Aucune partie dans cette session : rien n'est arrêté, quel que soit le jeu qui tourne sur le PC.
    let refus = preparer_arret(&etat, &arret).err().expect("refus sans partie");
    assert_eq!(refus, texte("partie.arret.refus_aucune"));

    // Une partie finie : sa poignée est rendue, plus rien n'est arrêtable.
    lancer(&etat, PROFIL, false, None).unwrap();
    let partie = attendre(&etat, "fin de la partie", |partie| !partie.en_cours);
    assert_eq!(partie.code, Some(CODE_SUCCES));
    assert!(etat.processus_du_jeu().is_none());
    let refus = preparer_arret(&etat, &arret).err().expect("refus après la partie");
    assert_eq!(refus, texte("partie.arret.refus_aucune"));
    // Pas de partie en cours : pas de dernier bloc.
    assert_eq!(
        dernier_bloc(journal_de_la_partie_en_cours(&etat).as_deref()).unwrap(),
        None
    );
}

#[test]
fn arret_du_faux_jeu_lance_par_cette_fenetre() {
    let installation = Installation::nouvelle("ui-arret");
    installation.creer_copie();
    profil_de_partie_longue(&installation);
    let etat = EtatJouer::avec(contexte(&installation));
    let arret = EtatArret::default();

    lancer(&etat, PROFIL, false, None).unwrap();
    let partie = attendre(&etat, "lancement du faux jeu", |partie| {
        partie.pid.is_some() || !partie.en_cours
    });
    assert!(partie.en_cours, "{partie:#?}");
    let processus = match etat.processus_du_jeu() {
        Some(Ok(processus)) => processus,
        autre => panic!("poignée du faux jeu : {autre:?}"),
    };
    assert_eq!(Some(processus.pid()), partie.pid);
    assert!(!processus.termine());

    // Dernier bloc de 5 s, lu dans le journal de la partie en cours (les lignes de 5 s arrivent vite).
    let journal = journal_de_la_partie_en_cours(&etat).expect("journal de la partie");
    let debut = Instant::now();
    let bloc = loop {
        let vue = dernier_bloc(Some(&journal)).unwrap().expect("partie en cours");
        if vue.ips.is_some() {
            break vue;
        }
        assert_eq!(vue.texte, texte("partie.dernier_bloc_attente"));
        assert!(debut.elapsed() < Duration::from_secs(30), "aucun bloc lu");
        thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(bloc.ips.as_deref(), Some("29,8"));
    assert_eq!(bloc.objets.as_deref(), Some("2\u{a0}380"));
    assert_eq!(
        bloc.texte,
        "Dernier bloc de 5\u{a0}s\u{a0}: 29,8\u{a0}i/s · 2\u{a0}380 objets par image"
    );

    // Pendant la partie, ni suppression de cache ni second arrêt en même temps.
    assert!(
        refuser_pendant_une_partie(&etat)
            .unwrap_err()
            .contains("partie en cours")
    );
    let prepare = preparer_arret(&etat, &arret).unwrap();
    let refus = preparer_arret(&etat, &arret).err().expect("un arrêt à la fois");
    assert!(refus.contains("arrêt du jeu"), "{refus}");

    // Le faux jeu n'a pas de fenêtre : la demande de fermeture ne peut pas lui parvenir, l'arrêt forcé suit le délai.
    let vue = prepare.executer(Duration::from_millis(300)).unwrap();
    assert!(vue.forcee && !vue.deja_termine, "{vue:?}");
    assert!(
        vue.texte.starts_with(&texte("partie.arret.sans_fenetre")),
        "{}",
        vue.texte
    );
    assert!(vue.texte.contains("de force"), "{}", vue.texte);
    assert!(processus.termine());

    // La partie finit sur le diagnostic de l'arrêt depuis JLVI (pas un simple « code 1 »), avec son bilan, et le
    // journal du jeu le note ; la poignée est rendue.
    let partie = attendre(&etat, "fin après l'arrêt", |partie| !partie.en_cours);
    assert_eq!(partie.code, Some(CODE_PARTIE_EN_ERREUR), "{partie:#?}");
    let fin = partie.fin.as_ref().expect("fin de la partie");
    assert_eq!(fin.diagnostic, vec![texte("sortie.arret_force")], "{fin:?}");
    let journal_du_jeu = fs::read_to_string(&journal).unwrap();
    assert!(
        journal_du_jeu.contains(&texte("sortie.arret_force")),
        "{journal_du_jeu}"
    );
    assert!(etat.processus_du_jeu().is_none());
    assert!(
        installation
            .lire("journaux\\jlvi.log")
            .contains("Arrêt du jeu demandé pour TEST")
    );
    // L'arrêt est fini : un nouvel arrêt n'est plus « en cours », mais il n'y a plus rien à arrêter.
    assert_eq!(
        preparer_arret(&etat, &arret).err().as_deref(),
        Some(texte("partie.arret.refus_aucune").as_str())
    );
}

#[test]
fn dernier_bloc_d_un_journal_sans_rythme() {
    let installation = Installation::nouvelle("ui-dernier-bloc");
    let journal = installation.dossier.join("TEST-20261211-100000.log");
    assert_eq!(
        dernier_bloc(Some(&journal)).unwrap().map(|vue| vue.texte),
        Some(texte("partie.dernier_bloc_attente"))
    );
    fs::write(&journal, "[jlvi:debut] 2026-12-11T10:00:00Z\n").unwrap();
    let vue = dernier_bloc(Some(&journal)).unwrap().unwrap();
    assert_eq!((vue.ips, vue.objets), (None, None));
}

#[test]
fn preparation_des_shaders_comme_la_ligne_de_commande() {
    let installation = Installation::nouvelle("ui-preparer");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);

    // Contrôle des shaders désactivé (seuil 0) : rien à préparer.
    let vue = preparer(&contexte, "test").unwrap();
    assert_eq!(vue.code, CODE_SUCCES, "{:?}", vue.lignes);
    assert!(vue.rien_a_preparer);
    assert_eq!(vue.profil, "test");
    assert!(
        vue.lignes
            .iter()
            .any(|ligne| ligne.texte.starts_with("Rien à préparer")),
        "{:?}",
        vue.lignes
    );

    // Seuil non atteint : la préparation hors partie est dite impossible, rien n'est lancé.
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let vue = preparer(&contexte, PROFIL).unwrap();
    assert_eq!(vue.code, CODE_REFUS);
    assert!(!vue.rien_a_preparer);
    assert!(vue.lignes.iter().any(|ligne| ligne.erreur), "{:?}", vue.lignes);
    assert!(installation.journaux_de_partie().is_empty());

    // Un nom qui serait pris pour une option, ou vide : refusé avant toute lecture.
    for nom in ["--config", "", "TEST\u{7}"] {
        assert!(preparer(&contexte, nom).is_err(), "{nom:?}");
    }
    let inconnu = preparer(&contexte, "G7").unwrap();
    assert_ne!(inconnu.code, CODE_SUCCES);
}

#[test]
fn suppression_du_cache_du_profil_apres_examen() {
    let installation = Installation::nouvelle("ui-cache");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);

    // Pas encore de cache : rien à supprimer.
    let examen = examiner_cache(&contexte, PROFIL).unwrap();
    assert!(!examen.a_supprimer);
    assert_eq!(examen.confirmation, None);
    assert!(examen.detail.contains("n'existe pas"), "{}", examen.detail);

    let cache = installation.racine.join("cache").join(PROFIL);
    let blobs = cache.join("pipelines").join("blobs").join("00");
    fs::create_dir_all(&blobs).unwrap();
    fs::write(blobs.join("a.bin"), [1u8; 2048]).unwrap();
    fs::write(installation.racine.join("cache").join("voisin.bin"), "à garder").unwrap();

    let examen = examiner_cache(&contexte, "test").unwrap();
    assert!(examen.a_supprimer);
    assert_eq!(examen.profil, PROFIL);
    assert_eq!(examen.fichiers, "1");
    assert!(examen.detail.contains(&examen.dossier), "{}", examen.detail);
    let confirmation = examen.confirmation.clone().expect("texte de confirmation");
    assert!(
        confirmation.contains(&examen.dossier) && confirmation.contains(PROFIL),
        "{confirmation}"
    );

    // Un autre dossier que celui de la confirmation : refusé, rien n'est supprimé.
    let autre = installation.racine.join("cache").display().to_string();
    assert!(
        supprimer_cache(&contexte, PROFIL, &autre)
            .unwrap_err()
            .starts_with("Refus")
    );
    assert!(blobs.join("a.bin").is_file());

    let fait = supprimer_cache(&contexte, PROFIL, &examen.dossier).unwrap();
    assert!(fait.texte.starts_with("Cache de TEST supprimé"), "{}", fait.texte);
    assert!(cache.is_dir() && fs::read_dir(&cache).unwrap().count() == 0);
    assert!(installation.racine.join("cache").join("voisin.bin").is_file());
    assert!(
        installation
            .lire("journaux\\jlvi.log")
            .contains("Suppression confirmée de")
    );
    let examen = examiner_cache(&contexte, PROFIL).unwrap();
    assert!(!examen.a_supprimer);
    assert!(examen.detail.contains("déjà vide"), "{}", examen.detail);

    // Profil inconnu, ou nom illisible : refusés.
    assert!(examiner_cache(&contexte, "G7").is_err());
    assert!(supprimer_cache(&contexte, "-x", &examen.dossier).is_err());
}
