//! Tests des commandes des pages Jouer et Profils, sans le vrai jeu : l'installation temporaire de `jlvi-cli`
//! (`jlvi-cli\tests\commun`), dont le paquet lance `jlvi-faux-larp` sous un nom neutre et rejoue un scénario du dépôt
//! 1 000 fois plus vite. Tout est réel sauf la liste des processus, vide (une partie ou une série du banc peut tourner
//! sur le PC pendant les tests), comme dans `jlvi-cli\tests\partie.rs`.

use std::time::{Duration, Instant};

use super::*;
use jlvi_cli::{CODE_REFUS, CODE_SUCCES};
use jlvi_core::textes::existe;

use crate::commun_essais as commun;

use commun::{Installation, PROFIL, ReglagesProfil};

/// Fichiers des pages, relus pour vérifier les clés de textes qu'elles demandent.
const SOURCES_DES_PAGES: [(&str, &str); 6] = [
    ("coquille.ts", include_str!("../../../ui/src/coquille.ts")),
    ("textes.ts", include_str!("../../../ui/src/textes.ts")),
    ("pages/jouer.ts", include_str!("../../../ui/src/pages/jouer.ts")),
    ("pages/profils.ts", include_str!("../../../ui/src/pages/profils.ts")),
    (
        "pages/vues-lanceur.ts",
        include_str!("../../../ui/src/pages/vues-lanceur.ts"),
    ),
    ("pages/lanceur.ts", include_str!("../../../ui/src/pages/lanceur.ts")),
];

/// Relevé réel de l'état du PC, sans les processus qui tournent, avec une carte de 8 Go : la carte graphique du PC
/// de test ne doit rien décider.
fn relever_sans_processus(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let mut etat = gardes::relever(profil, config, empreintes);
    etat.processus = Some(Vec::new());
    etat.memoire_video_mo = Some(8 * 1024);
    etat
}

fn contexte(installation: &Installation) -> Contexte {
    Contexte {
        config: Some(installation.config.clone()),
        relever: relever_sans_processus,
        verrou_partie: installation.verrou.clone(),
    }
}

/// Fenêtre de test : note les appels.
#[derive(Clone, Default)]
struct FenetreDeTest(Arc<Mutex<Vec<&'static str>>>);

impl Fenetre for FenetreDeTest {
    fn reduire(&self) {
        verrouiller(&self.0).push("reduire");
    }

    fn ramener(&self) {
        verrouiller(&self.0).push("ramener");
    }
}

/// Attend la fin du déroulé de la partie (deux minutes au plus).
fn attendre_la_fin(etat: &EtatJouer) -> EtatPartie {
    let debut = Instant::now();
    loop {
        let partie = instantane_partie(etat).expect("une partie a été demandée");
        if !partie.en_cours {
            return partie;
        }
        assert!(
            debut.elapsed() < Duration::from_secs(120),
            "partie trop longue : {partie:#?}"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

fn texte_des_lignes(lignes: &[LigneVue]) -> String {
    lignes
        .iter()
        .map(|ligne| ligne.texte.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Clés demandées par `t("…")`, `tv("…", …)` et `cleOnglet: "…"` dans un fichier TypeScript.
fn cles_demandees(source: &str) -> Vec<String> {
    let mut cles = Vec::new();
    for appel in ["t(\"", "tv(\"", "cleOnglet: \""] {
        let mut reste = source;
        while let Some(position) = reste.find(appel) {
            let avant = reste[..position].chars().next_back();
            reste = &reste[position + appel.len()..];
            if avant.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            if let Some(fin) = reste.find('"') {
                cles.push(reste[..fin].to_owned());
            }
        }
    }
    cles
}

#[test]
fn cles_des_pages_presentes_et_seules_demandees() {
    for cle in CLES_PAGES {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
    let textes = textes_jouer_profils();
    assert_eq!(textes.len(), CLES_PAGES.len(), "clé en double dans CLES_PAGES");
    assert!(textes.values().all(|texte| !texte.contains("[texte manquant")));

    let mut demandees = Vec::new();
    for (fichier, source) in SOURCES_DES_PAGES {
        for cle in cles_demandees(source) {
            assert!(
                CLES_PAGES.contains(&cle.as_str()),
                "{fichier} demande {cle}, absente de CLES_PAGES (commandes_jouer.rs)"
            );
            demandees.push(cle);
        }
    }
    for cle in CLES_PAGES {
        assert!(
            demandees.iter().any(|demandee| demandee == cle),
            "{cle} est dans CLES_PAGES mais aucune page ne la demande"
        );
    }
}

#[test]
fn cles_utilisees_par_rust_presentes() {
    for cle in [
        "profils.config_introuvable",
        "refus.operation_en_cours",
        "operation.partie",
        "erreur.interne",
        "cli.profil_inconnu",
        "commun.aucun",
        "commun.inconnu",
        "jouer.derniere_partie",
        "unite.minutes_secondes",
        "unite.date_heure",
    ] {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
}

#[test]
fn liste_des_profils_valides_et_refuses() {
    let installation = Installation::nouvelle("ui-liste");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    fs::write(installation.racine.join("profils").join("casse.json"), "{ pas du JSON").unwrap();

    let liste = lister(&contexte(&installation)).unwrap();
    assert_eq!(liste.profils.len(), 1, "{liste:#?}");
    let profil = &liste.profils[0];
    assert_eq!(profil.nom, PROFIL);
    assert_eq!(profil.libelle, "Profil de test");
    assert_eq!(profil.famille, "larp");
    assert_eq!(profil.prereglage, "Léger");
    assert_eq!(profil.seuil_pipelines, 0);
    assert_eq!(profil.exe, commun::EXE_DU_PAQUET);
    assert_eq!(profil.sha256.as_deref(), Some(installation.sha.as_str()));
    assert_eq!(PathBuf::from(&profil.donnees), installation.copie());
    assert!(profil.instantanes.is_empty());
    assert!(!profil.par_defaut);

    assert_eq!(liste.refuses.len(), 1, "{liste:#?}");
    assert_eq!(liste.refuses[0].fichier, "casse.json");
    assert!(!liste.refuses[0].raison.is_empty());
    assert!(!liste.refuses[0].raison.contains("[texte manquant"));
    assert_eq!(liste.instantanes_gardes, jlvi_cli::INSTANTANES_GARDES);
}

#[test]
fn liste_vide_sans_dossier_de_profils() {
    let installation = Installation::nouvelle("ui-sans-profils");
    fs::remove_dir_all(installation.racine.join("profils")).unwrap();
    let liste = lister(&contexte(&installation)).unwrap();
    assert!(liste.profils.is_empty() && liste.refuses.is_empty());
    let sans_config = Contexte {
        config: None,
        relever: relever_sans_processus,
        verrou_partie: installation.verrou.clone(),
    };
    assert_eq!(lister(&sans_config).unwrap_err(), texte("profils.config_introuvable"));
}

#[test]
fn essai_rend_les_douze_gardes_en_francais_sans_rien_ecrire() {
    let installation = Installation::nouvelle("ui-essai");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));

    let essai = essayer(&contexte(&installation), "test").unwrap();
    let tout = texte_des_lignes(&essai.lignes);
    assert_eq!(essai.code, CODE_SUCCES, "{tout}");
    assert_eq!(essai.profil.as_deref(), Some(PROFIL));
    let gardes: Vec<&str> = essai.verdicts.iter().map(|verdict| verdict.garde).collect();
    let attendues: Vec<&str> = Garde::TOUTES.iter().map(|garde| identifiant_garde(*garde).0).collect();
    assert_eq!(gardes, attendues);
    assert_eq!(essai.verdicts.len(), 12);
    // La douzième : les archives indispensables du faux jeu sont là (larp-amd #1029).
    assert_eq!(gardes[11], "archives_jeu");
    for verdict in &essai.verdicts {
        assert!(
            !verdict.texte.is_empty() && !verdict.texte.contains("[texte manquant"),
            "{verdict:?}"
        );
        assert_ne!(verdict.statut, "refus", "{verdict:?}");
    }
    assert_eq!(essai.verdicts[0].texte, "pas en administrateur");
    assert_eq!(essai.verdicts[0].libelle_statut, "OK");
    assert_eq!(essai.refus, 0);
    assert_eq!(essai.conformes + essai.avertissements, 12);
    assert!(essai.jouer_permis);
    assert!(!essai.quand_meme_possible);
    assert_eq!(essai.confirmation, None);
    assert_eq!(essai.raison, None);

    let lancement = essai.lancement.expect("lancement préparé");
    assert!(lancement.commande.contains("--faux-scenario"), "{}", lancement.commande);
    let no_mods = lancement
        .variables
        .iter()
        .find(|variable| variable.nom == "LARP_NO_MODS")
        .expect("LARP_NO_MODS posée");
    assert_eq!((no_mods.valeur.as_str(), no_mods.origine), ("1", "jlvi"));
    assert!(lancement.variables.iter().any(|variable| variable.origine == "profil"));
    let journal_prevu = lancement.journal_prevu.expect("journal prévu");
    assert!(journal_prevu.contains("TEST-"), "{journal_prevu}");
    assert!(tout.starts_with("Essai à blanc — rien ne sera lancé"), "{tout}");
    assert!(tout.ends_with("Essai à blanc\u{a0}: rien n'a été lancé."), "{tout}");

    // Un essai n'écrit rien : ni journal, ni instantané, ni cache des empreintes.
    assert!(!installation.journaux().exists());
    assert!(!installation.racine.join("copies-de-securite").exists());
    assert!(!installation.racine.join("empreintes.json").exists());
}

#[test]
fn essai_shaders_non_prets_propose_jouer_quand_meme() {
    let installation = Installation::nouvelle("ui-essai-shaders");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let essai = essayer(&contexte(&installation), PROFIL).unwrap();
    assert_eq!(essai.code, CODE_REFUS);
    assert!(!essai.jouer_permis);
    assert!(essai.quand_meme_possible);
    assert_eq!(essai.refus, 1);
    let shaders = essai
        .verdicts
        .iter()
        .find(|verdict| verdict.garde == "shaders")
        .unwrap();
    assert_eq!(shaders.statut, "refus");
    assert!(shaders.texte.starts_with("Shaders non prêts"), "{}", shaders.texte);
    assert!(shaders.aide.is_some());
    let confirmation = essai.confirmation.expect("texte de la confirmation");
    assert!(confirmation.contains("(0 sur 10)"), "{confirmation}");
    assert!(essai.raison.unwrap().starts_with("Shaders non prêts"));
}

#[test]
fn essai_empreinte_differente_sans_jouer_quand_meme() {
    let installation = Installation::nouvelle("ui-essai-empreinte");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        sha256: Some("ab".repeat(32)),
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let essai = essayer(&contexte(&installation), PROFIL).unwrap();
    assert_eq!(essai.code, CODE_REFUS);
    assert!(!essai.quand_meme_possible);
    assert_eq!(essai.confirmation, None);
    // Empreinte, paquet non enregistré (l'exe n'a pas l'empreinte du profil : enregistrement refusé) et shaders.
    assert_eq!(essai.refus, 3);
    let binaires = essai
        .verdicts
        .iter()
        .find(|verdict| verdict.garde == "binaires")
        .unwrap();
    assert_eq!((binaires.statut, binaires.regle), ("refus", "S5, S10"));
    let empreinte = essai
        .verdicts
        .iter()
        .find(|verdict| verdict.garde == "empreinte_exe")
        .unwrap();
    assert_eq!((empreinte.statut, empreinte.regle), ("refus", "S10"));
}

#[test]
fn essai_profil_inconnu_donne_la_raison() {
    let installation = Installation::nouvelle("ui-essai-inconnu");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let essai = essayer(&contexte(&installation), "G7").unwrap();
    assert!(essai.verdicts.is_empty());
    assert!(!essai.jouer_permis);
    let raison = essai.raison.unwrap();
    assert!(raison.starts_with("Profil inconnu\u{a0}: G7."), "{raison}");
    assert!(raison.contains(PROFIL), "{raison}");
    assert!(essayer(&contexte(&installation), "TEST\u{7}").is_err());
}

/// « Lancer en mode sans échec… » : la partie de la page passe par `jouer --sans-echec`, profil inchangé, et son bilan
/// n'entre pas dans parties.csv.
#[test]
fn partie_en_mode_sans_echec_depuis_la_page() {
    let installation = Installation::nouvelle("ui-sans-echec");
    installation.creer_copie();
    let mut reglages = ReglagesProfil::scenario("03-partie-3-minutes.txt");
    reglages.variables = vec![("LARP_CORES".to_owned(), "fast".to_owned())];
    installation.ecrire_profil(&reglages);
    let profil = installation.racine.join("profils").join("test.json");
    let avant = fs::read(&profil).unwrap();
    let etat = EtatJouer::avec(contexte(&installation));

    let depart = lancer_avec(&etat, "test", false, true, None).unwrap();
    assert!(depart.en_cours);
    let partie = attendre_la_fin(&etat);
    let tout = texte_des_lignes(&partie.lignes);
    assert_eq!(partie.code, Some(CODE_SUCCES), "{tout}");
    assert!(
        tout.contains("Mode sans échec\u{a0}: réglages les plus prudents"),
        "{tout}"
    );
    assert!(
        tout.contains("Retirées du profil pour cette partie\u{a0}: LARP_CORES."),
        "{tout}"
    );
    assert!(
        tout.contains("Partie en mode sans échec\u{a0}: son bilan n'entre pas dans "),
        "{tout}"
    );
    let journal = fs::read_to_string(&installation.journaux_de_partie()[0]).unwrap();
    assert!(journal.contains("[jlvi]   LARP_RT=off"), "{journal}");
    assert!(!journal.contains("LARP_CORES"), "{journal}");
    assert!(installation.lire("journaux\\parties.csv").is_empty(), "{tout}");
    assert_eq!(fs::read(&profil).unwrap(), avant);
}

#[test]
fn partie_en_tache_de_fond_avec_bilan() {
    let installation = Installation::nouvelle("ui-partie");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let etat = EtatJouer::avec(contexte(&installation));
    let fenetre = FenetreDeTest::default();

    let depart = lancer(&etat, "test", false, Some(Box::new(fenetre.clone()))).unwrap();
    assert!(depart.en_cours);
    assert_eq!(depart.code, None);
    // Une seule partie à la fois : la deuxième demande est refusée tant que la première n'est pas finie.
    let refus = lancer(&etat, "test", false, None).unwrap_err();
    assert!(refus.contains("partie en cours"), "{refus}");

    let partie = attendre_la_fin(&etat);
    let tout = texte_des_lignes(&partie.lignes);
    assert_eq!(partie.code, Some(CODE_SUCCES), "{tout}");
    assert_eq!(partie.profil, PROFIL);
    assert_eq!(partie.verdicts.len(), 12);
    assert!(partie.pid.is_some());
    assert!(partie.lancee_unix.is_some());
    let journal = PathBuf::from(partie.journal.as_deref().expect("journal de la partie"));
    assert_eq!(installation.journaux_de_partie(), vec![journal.clone()]);
    assert!(partie.journal_taille_mo.is_some());
    let fin = partie.fin.as_ref().expect("fin du jeu");
    assert_eq!(fin.code, "0");
    assert!(fin.normale);
    assert_eq!(
        fin.diagnostic,
        vec!["Le jeu s'est fermé normalement (code 0).".to_owned()]
    );
    assert!(partie.alertes.is_empty(), "{:?}", partie.alertes);
    assert_eq!(partie.refus, None);
    assert_eq!(partie.arret, None);
    assert!(
        tout.contains("Dossier du jeu et dossier du paquet intacts après la partie."),
        "{tout}"
    );
    // Avancement de la chauffe reçu pendant la partie : la dernière ligne dite, avec la file annoncée du scénario.
    let chauffe = partie.chauffe.as_ref().expect("avancement de la chauffe");
    assert_eq!(chauffe.total, Some(87_581), "{chauffe:?}");
    assert!(
        chauffe.texte.starts_with("Préparation des shaders\u{a0}: ") || chauffe.texte.starts_with("Shaders prêts"),
        "{chauffe:?}"
    );
    assert!(partie.lignes.iter().any(|ligne| ligne.texte == chauffe.texte), "{tout}");

    let bilan = partie.bilan.clone().expect("bilan de la partie");
    let mesure = bilan.mesure.as_ref().expect("partie mesurée");
    assert_eq!(mesure.vraies_ips, "29,02");
    assert_eq!(bilan.profil.as_deref(), Some(PROFIL));
    assert!(!bilan.shaders_non_prets);
    let titre = bilan.titre.as_deref().unwrap();
    assert!(titre.starts_with("Dernière partie — "), "{titre}");
    assert!(titre.contains(&format!(" · {PROFIL} · ")), "{titre}");
    assert!(
        bilan.lignes[0].starts_with("Bilan de la partie (TEST-"),
        "{:?}",
        bilan.lignes
    );

    // La fenêtre a été réduite au lancement, puis ramenée à la fin.
    assert_eq!(*verrouiller(&fenetre.0), vec!["reduire", "ramener"]);
    // Le bilan de la dernière partie est celui de la session.
    let derniere = bilan_derniere(&etat.contexte, instantane_partie(&etat)).unwrap();
    assert_eq!(derniere, Some(bilan));
    // parties.csv a reçu sa ligne, comme en ligne de commande.
    assert!(installation.lire("journaux\\parties.csv").contains(",29.02,"));
    // Une nouvelle partie peut être lancée une fois la première finie.
    lancer(&etat, PROFIL, false, None).unwrap();
    assert_eq!(attendre_la_fin(&etat).code, Some(CODE_SUCCES));
}

#[test]
fn jouer_quand_meme_passe_le_seul_refus_des_shaders() {
    let installation = Installation::nouvelle("ui-quand-meme");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let etat = EtatJouer::avec(contexte(&installation));

    // Sans « quand même » : refus, rien n'est lancé.
    lancer(&etat, PROFIL, false, None).unwrap();
    let refusee = attendre_la_fin(&etat);
    assert_eq!(refusee.code, Some(CODE_REFUS));
    assert!(refusee.refus.as_deref().unwrap().starts_with("Shaders non prêts"));
    assert_eq!(refusee.pid, None);
    assert!(installation.journaux_de_partie().is_empty());

    // Avec : la partie est jouée, et son bilan marqué « shaders non prêts ».
    lancer(&etat, PROFIL, true, None).unwrap();
    let partie = attendre_la_fin(&etat);
    let tout = texte_des_lignes(&partie.lignes);
    assert_eq!(partie.code, Some(CODE_SUCCES), "{tout}");
    assert!(partie.bilan.unwrap().shaders_non_prets);
    assert!(
        installation
            .lire("journaux\\parties.csv")
            .lines()
            .last()
            .unwrap()
            .ends_with(",leger,non")
    );
}

#[test]
fn jouer_quand_meme_ne_passe_pas_les_autres_refus() {
    let installation = Installation::nouvelle("ui-autres-refus");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil {
        pipelines_minimum: 10,
        sha256: Some("ab".repeat(32)),
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let etat = EtatJouer::avec(contexte(&installation));
    lancer(&etat, PROFIL, true, None).unwrap();
    let partie = attendre_la_fin(&etat);
    let tout = texte_des_lignes(&partie.lignes);
    assert_eq!(partie.code, Some(CODE_REFUS), "{tout}");
    assert_eq!(partie.pid, None);
    assert!(partie.refus.unwrap().contains("n'est pas celui enregistré"));
    assert!(
        tout.contains("--jouer-quand-meme ne passe que le refus des shaders"),
        "{tout}"
    );
    assert!(installation.journaux_de_partie().is_empty());
}

#[test]
fn arret_sur_une_copie_inachevee() {
    let installation = Installation::nouvelle("ui-inachevee");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    fs::create_dir_all(sauvegardes::chemin_partiel(&installation.copie())).unwrap();
    let etat = EtatJouer::avec(contexte(&installation));
    lancer(&etat, PROFIL, false, None).unwrap();
    let partie = attendre_la_fin(&etat);
    assert_eq!(partie.code, Some(CODE_REFUS));
    let arret = partie.arret.expect("arrêt");
    assert!(arret.contains("inachevée"), "{arret}");
    assert!(partie.lignes.iter().any(|ligne| ligne.erreur && ligne.texte == arret));
    assert!(installation.journaux_de_partie().is_empty());
}

#[test]
fn bilan_de_la_derniere_partie_lu_sur_le_disque() {
    let installation = Installation::nouvelle("ui-bilan");
    let contexte = contexte(&installation);
    assert_eq!(bilan_derniere(&contexte, None).unwrap(), None);

    let journaux = installation.journaux();
    fs::create_dir_all(&journaux).unwrap();
    let stable = commun::journal_de_bilan("monde-stable.log");
    let menus = commun::journal_de_bilan("menus-seulement.log");
    fs::copy(&menus, journaux.join("TEST-20261130-180000.log")).unwrap();
    fs::copy(&stable, journaux.join("TEST-20261201-200000.log")).unwrap();
    fs::write(journaux.join("jlvi.log"), "pas un journal de partie\n").unwrap();

    let bilan = bilan_derniere(&contexte, None).unwrap().expect("bilan");
    assert_eq!(bilan.journal, "TEST-20261201-200000.log");
    assert_eq!(bilan.profil.as_deref(), Some(PROFIL));
    assert_eq!(bilan.date.as_deref(), Some("01/12/2026 à 20:00"));
    let mesure = bilan.mesure.expect("partie mesurée");
    assert_eq!(mesure.vraies_ips, "29,92");
    assert_eq!(mesure.mediane, "30,0");
    assert_eq!(mesure.plus_lent, "29,4");
    assert_eq!(mesure.tenue_pct, 92);
    assert_eq!(mesure.pire_ms, "100");
    assert_eq!(mesure.duree, "1\u{a0}min\u{a0}00\u{a0}s");
    assert_eq!(mesure.fenetre.as_deref(), Some("1920x1080"));
    assert_eq!(
        bilan.titre.as_deref(),
        Some("Dernière partie — 01/12/2026 à 20:00 · TEST · 1\u{a0}min\u{a0}00\u{a0}s mesurées")
    );
    assert!(!bilan.en_cours);

    // Une partie plus récente, jamais entrée dans le monde : le bilan le dit, sans chiffres.
    fs::copy(&menus, journaux.join("TEST-20261202-090000-2.log")).unwrap();
    let bilan = bilan_derniere(&contexte, None).unwrap().expect("bilan");
    assert_eq!(bilan.journal, "TEST-20261202-090000-2.log");
    assert_eq!(bilan.mesure, None);
    assert_eq!(bilan.titre, None);
    assert!(
        bilan.lignes[0].contains("pas d'entrée dans le monde"),
        "{:?}",
        bilan.lignes
    );

    // Pendant une partie de la session, son journal est laissé de côté : le bilan reste celui d'avant.
    let mut session = EtatPartie::nouvelle(PROFIL, false);
    session.journal = Some(journaux.join("TEST-20261202-090000-2.log").display().to_string());
    let bilan = bilan_derniere(&contexte, Some(session)).unwrap().expect("bilan");
    assert_eq!(bilan.journal, "TEST-20261201-200000.log");
}

#[test]
fn flux_decoupe_en_lignes() {
    let lignes = Arc::new(Mutex::new(Vec::new()));
    let mut flux = Flux::vers_liste(Arc::clone(&lignes), true);
    flux.write_all("première\r\ndeux".as_bytes()).unwrap();
    flux.write_all("ième\n\ntrois".as_bytes()).unwrap();
    flux.finir();
    let textes: Vec<String> = verrouiller(&lignes).iter().map(|ligne| ligne.texte.clone()).collect();
    assert_eq!(textes, ["première", "deuxième", "", "trois"]);
    assert!(verrouiller(&lignes).iter().all(|ligne| ligne.erreur));
}

#[test]
fn mises_en_forme() {
    assert_eq!(taille_mo(0), "0,0");
    assert_eq!(taille_mo(3 * 1024 * 1024 + 110 * 1024), "3,1");
    assert_eq!(taille_mo(2048 * 1024 * 1024), "2\u{a0}048,0");
    assert_eq!(entier(83_521), "83\u{a0}521");
    let horodatage = Horodatage::nouveau(2026, 12, 10, 12, 51, 7).unwrap();
    assert_eq!(date_heure(&horodatage), "10/12/2026 à 12:51");
    assert!(nom_de_profil(&"x".repeat(LONGUEUR_NOM_MAX + 1)).is_err());
    assert_eq!(nom_de_profil("  G7  ").unwrap(), "G7");
}

/// Revue M10 : fermer la fenêtre pendant le travail du lanceur hors du jeu (vérifications, copie de sécurité avant le
/// lancement, bilan après la fin) demande confirmation ; sans partie, pendant le jeu (S11) ou une fois le déroulé
/// fini, la fenêtre se ferme sans question. La fermeture passe bien par `evenement_fenetre`.
#[test]
fn fermeture_confirmee_pendant_le_travail_du_lanceur() {
    assert!(!fermeture_a_confirmer(None));
    let mut partie = EtatPartie::nouvelle(PROFIL, false);
    assert!(
        fermeture_a_confirmer(Some(&partie)),
        "vérifications, copie et instantané"
    );
    partie.lancee_unix = Some(maintenant_unix());
    assert!(
        !fermeture_a_confirmer(Some(&partie)),
        "jeu lancé : fermer ne ferme pas le jeu"
    );
    partie.fin = Some(FinVue {
        code: "0".to_owned(),
        normale: true,
        diagnostic: Vec::new(),
        raccourci: None,
    });
    assert!(fermeture_a_confirmer(Some(&partie)), "bilan et relevés après la fin");
    partie.en_cours = false;
    assert!(!fermeture_a_confirmer(Some(&partie)), "déroulé fini");
    for cle in [
        "confirmation.fermer_pendant_travail.titre",
        "confirmation.fermer_pendant_travail.texte",
    ] {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
    assert!(include_str!("../main.rs").contains(".on_window_event(commandes_jouer::evenement_fenetre)"));
}

/// Raccourcis de réparation (repris de vodka 0.7.0) : chaque page citée existe dans l'interface, son libellé est dans
/// fr.json, et la page Jouer l'ouvre par `allerA`.
#[test]
fn raccourcis_de_reparation_vers_des_pages_existantes() {
    use jlvi_core::lancement::Cause;
    let pages = [
        include_str!("../../../ui/src/pages/dependances.ts"),
        include_str!("../../../ui/src/pages/parametres.ts"),
        include_str!("../../../ui/src/pages/diagnostic.ts"),
    ];
    for (cause, page) in [
        (Cause::RuntimeD3d12Invalide, "dependances"),
        (Cause::VersionDuJeu, "parametres"),
        (Cause::FichierEchange, "diagnostic"),
    ] {
        let raccourci = raccourci_de_reparation(cause).expect("raccourci attendu");
        assert_eq!(raccourci.page, page);
        let identifiant = format!("id: \"{page}\"");
        assert!(pages.iter().any(|source| source.contains(&identifiant)), "{page}");
        assert!(!raccourci.libelle.contains("[texte manquant"), "{}", raccourci.libelle);
    }
    for cause in [
        Cause::Normale,
        Cause::ArretForce,
        Cause::ViolationAcces,
        Cause::ImportNonResolu,
        Cause::CodeInconnu,
    ] {
        assert_eq!(raccourci_de_reparation(cause), None, "{cause:?}");
    }
    for cle in [
        "sortie.raccourci.dependances",
        "sortie.raccourci.parametres",
        "sortie.raccourci.diagnostic",
    ] {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
    assert!(include_str!("../../../ui/src/pages/jouer.ts").contains("allerA(raccourci.page)"));
    assert!(include_str!("../../../ui/src/pages/lanceur.ts").contains("raccourci: RaccourciVue | null;"));
}
