//! Tests de l'assistant d'import, dans l'installation temporaire de `jlvi-cli` (`jlvi-cli\tests\commun`) : faux
//! `%LOCALAPPDATA%` et sauvegardes inventées sous `%TEMP%`, jamais les vraies sauvegardes ni un vrai dossier de jeu.

use std::collections::BTreeSet;

use super::*;
use jlvi_core::config::Config;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::{self, EtatPc};
use jlvi_core::profils::Profil;
use jlvi_core::textes::existe;

use crate::commun_essais as commun;

use commun::{Installation, PROFIL, ReglagesProfil};

const SOURCE_TS: &str = include_str!("../../../ui/src/pages/import-sauvegardes.ts");
const FR_JSON: &str = include_str!("../../../jlvi-core/textes/fr.json");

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

/// Une histoire complète `SARC0001` (version `v1`, un blob non vide) au format de la couche, dans le dossier de données
/// `donnees`.
fn histoire(donnees: &Path) {
    let dossier = donnees
        .join("7952987A")
        .join("saves")
        .join("0009000000000001")
        .join("default")
        .join(examen_sauvegardes::nom_de_dossier_du_conteneur("SARC0001"))
        .join("v1");
    fs::create_dir_all(&dossier).unwrap();
    let mut manifeste = Vec::new();
    for chaine in ["SARC0001", "", "blob0"] {
        manifeste.extend_from_slice(&u32::try_from(chaine.len()).unwrap().to_le_bytes());
        manifeste.extend_from_slice(chaine.as_bytes());
    }
    fs::write(dossier.join("manifest"), manifeste).unwrap();
    fs::write(dossier.join("blobs"), 1u32.to_le_bytes()).unwrap();
    fs::write(dossier.join("0"), b"histoire").unwrap();
}

/// Installation avec le profil TEST (sans copie) et les sauvegardes d'un autre lanceur dans le `larp\data` d'un faux
/// `%LOCALAPPDATA%` ; rend aussi les sources trouvées.
fn installation_avec_source(nom: &str) -> (Installation, PathBuf, Vec<SourceTrouvee>) {
    let installation = Installation::nouvelle(nom);
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let larp = installation.dossier.join("Local").join("larp").join("data");
    histoire(&larp);
    let config = contexte(&installation).charger_config().unwrap();
    let emplacements = Emplacements {
        local: Some(installation.dossier.join("Local")),
        ..Emplacements::default()
    };
    let sources = chercher(&config, emplacements).unwrap();
    (installation, larp, sources)
}

fn demande(source: DemandeSource, profil: Option<&str>, nouveau: Option<(&str, &str)>) -> DemandeImport {
    DemandeImport {
        source,
        profil: profil.map(str::to_owned),
        nouveau: nouveau.map(|(modele, nom)| DemandeNouveauProfil {
            paquet: None,
            jeu: None,
            modele: modele.to_owned(),
            nom: nom.to_owned(),
            libelle: String::new(),
        }),
    }
}

fn trouvee(rang: usize, dossier: &Path) -> DemandeSource {
    DemandeSource {
        rang: Some(rang),
        dossier: dossier.display().to_string(),
    }
}

fn manuelle(dossier: &Path) -> DemandeSource {
    DemandeSource {
        rang: None,
        dossier: dossier.display().to_string(),
    }
}

// ----- Textes et commandes ---------------------------------------------------------------------------------------

/// Chaînes entre guillemets droits d'un fichier TypeScript.
fn chaines(source: &str) -> Vec<String> {
    let mut chaines = Vec::new();
    let mut reste = source;
    while let Some(debut) = reste.find('"') {
        reste = &reste[debut + 1..];
        let Some(fin) = reste.find(['"', '\n']) else {
            break;
        };
        if reste[fin..].starts_with('"') {
            chaines.push(reste[..fin].to_owned());
        }
        reste = &reste[fin + 1..];
    }
    chaines
}

#[test]
fn cles_de_l_assistant_declarees_et_toutes_citees() {
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    let cles_fr: BTreeSet<&str> = fr.as_object().unwrap().keys().map(String::as_str).collect();
    let citees: BTreeSet<String> = chaines(SOURCE_TS)
        .into_iter()
        .filter(|chaine| cles_fr.contains(chaine.as_str()))
        .collect();
    for cle in &citees {
        assert!(
            CLES_IMPORT.contains(&cle.as_str()),
            "import-sauvegardes.ts cite la clé {cle}, absente de CLES_IMPORT"
        );
    }
    for cle in CLES_IMPORT {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
        assert!(
            citees.contains(*cle),
            "{cle} est dans CLES_IMPORT mais la page ne la cite pas"
        );
    }
    let textes = textes_import();
    assert_eq!(textes.len(), CLES_IMPORT.len(), "clé en double dans CLES_IMPORT");
    assert!(textes.values().all(|texte| !texte.contains("[texte manquant")));
    for cle in CLES_RUST {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
    // Aucune commande appelée par la page hors de celles du module (et de celles qu'il réutilise).
    for commande in COMMANDES_IMPORT {
        assert!(SOURCE_TS.contains(&format!("\"{commande}\"")), "{commande}");
    }
}

#[test]
fn commandes_declarees_dans_build_rs() {
    let build = include_str!("../../build.rs");
    for commande in COMMANDES_IMPORT {
        assert!(
            build.contains(&format!("\"{commande}\"")),
            "{commande} absente de build.rs"
        );
    }
}

#[test]
fn entiers_avec_espace_des_milliers() {
    assert_eq!(entier(0), "0");
    assert_eq!(entier(999), "999");
    assert_eq!(entier(1204), "1\u{a0}204");
    assert_eq!(entier(200_000), "200\u{a0}000");
    assert_eq!(entier(1_234_567), "1\u{a0}234\u{a0}567");
}

// ----- Assistant ---------------------------------------------------------------------------------------------------

#[test]
fn assistant_propose_puis_importe_dans_un_profil_sans_copie() {
    let (installation, larp, sources) = installation_avec_source("import-assistant");
    let contexte = contexte(&installation);
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert_eq!(sources[0].dossier, larp);
    assert_eq!(sources[0].lanceur, sources_sauvegardes::Lanceur::Larp);

    // Aucun profil n'a de copie et une source est trouvée : l'assistant se propose.
    let vue = assistant(&contexte, &sources).unwrap();
    assert!(vue.proposer);
    assert_eq!(vue.sources.len(), 1);
    assert_eq!(vue.sources[0].rang, Some(0));
    assert_eq!(vue.sources[0].lanceur_id, "larp");
    assert_eq!(vue.sources[0].dossier, larp.display().to_string());
    assert_eq!(vue.sources[0].histoires, 1);
    assert!(vue.sources[0].fichiers.contains('3'), "{}", vue.sources[0].fichiers);
    assert!(!vue.sources[0].derniere.is_empty());
    assert_eq!(vue.profils.len(), 1);
    assert_eq!(vue.profils[0].nom, PROFIL);
    assert!(!vue.profils[0].copie_existe);
    assert!(
        vue.modeles
            .modeles
            .iter()
            .any(|modele| modele.identifiant == format!("profil:{PROFIL}"))
    );

    // Copie : la source devient celle du profil, la copie est faite et vérifiée, la source n'a pas changé.
    let source_avant = commun::etat_arborescence(&larp);
    let resultat = faire(&contexte, &demande(trouvee(0, &larp), Some(PROFIL), None), &sources).unwrap();
    assert_eq!(resultat.etat, "fait");
    assert_eq!(resultat.profil, PROFIL);
    assert_eq!(
        resultat.message,
        texte_avec("import.assistant.fait", &[("profil", PROFIL)])
    );
    assert!(!resultat.lignes.is_empty());
    assert!(installation.copie().join("7952987A").join("saves").is_dir());
    assert_eq!(commun::etat_arborescence(&larp), source_avant);
    let (profil, _) = trouver_profil(&contexte, PROFIL).unwrap();
    assert_eq!(
        sources_sauvegardes::cle(Path::new(&profil.source_des_sauvegardes)),
        sources_sauvegardes::cle(&larp)
    );

    // Une copie existe désormais : l'assistant ne se propose plus de lui-même.
    assert!(!assistant(&contexte, &sources).unwrap().proposer);
}

#[test]
fn jamais_d_ecrasement_nouveau_profil_propose() {
    let (installation, larp, sources) = installation_avec_source("import-ecrasement");
    let contexte = contexte(&installation);
    installation.creer_copie();
    let copie_avant = commun::etat_arborescence(&installation.copie());
    let profil_avant = installation.lire("profils\\test.json");

    // Le profil a déjà sa copie : rien n'est fait, ni écrit, et la page propose un nouveau profil ou l'annulation.
    let resultat = faire(&contexte, &demande(trouvee(0, &larp), Some(PROFIL), None), &sources).unwrap();
    assert_eq!(resultat.etat, "copie_existe");
    assert!(resultat.lignes.is_empty());
    assert!(
        resultat.message.contains(&installation.copie().display().to_string()),
        "{}",
        resultat.message
    );
    assert_eq!(commun::etat_arborescence(&installation.copie()), copie_avant);
    assert_eq!(installation.lire("profils\\test.json"), profil_avant);
    assert!(assistant(&contexte, &sources).unwrap().profils[0].copie_existe);

    // Nouveau profil d'après TEST : sa propre copie, faite depuis la source choisie.
    let resultat = faire(
        &contexte,
        &demande(trouvee(0, &larp), None, Some(("profil:TEST", "TEST2"))),
        &sources,
    )
    .unwrap();
    assert_eq!(resultat.etat, "fait", "{resultat:?}");
    assert_eq!(resultat.profil, "TEST2");
    let (nouveau, config) = trouver_profil(&contexte, "TEST2").unwrap();
    assert_eq!(
        sources_sauvegardes::cle(Path::new(&nouveau.source_des_sauvegardes)),
        sources_sauvegardes::cle(&larp)
    );
    assert!(
        nouveau
            .chemin_donnees(&config.racine)
            .join("7952987A")
            .join("saves")
            .is_dir()
    );
    // La copie de TEST n'a pas bougé.
    assert_eq!(commun::etat_arborescence(&installation.copie()), copie_avant);

    // Un nom déjà pris : refusé, rien n'est écrit.
    let refus = faire(
        &contexte,
        &demande(trouvee(0, &larp), None, Some(("profil:TEST", "test2"))),
        &sources,
    )
    .unwrap_err();
    assert!(refus.contains("test2") || refus.contains("TEST2"), "{refus}");

    // Un dossier déjà là où irait la copie d'un nouveau profil : refusé, le profil n'est pas créé, le dossier intact.
    let occupe = installation.racine.join("donnees").join("TEST3");
    fs::create_dir_all(&occupe).unwrap();
    fs::write(occupe.join("a-garder.txt"), b"x").unwrap();
    let refus = faire(
        &contexte,
        &demande(trouvee(0, &larp), None, Some(("profil:TEST", "TEST3"))),
        &sources,
    )
    .unwrap_err();
    assert_eq!(
        refus,
        texte_avec(
            "import.assistant.copie_nouveau_existe",
            &[("profil", "TEST3"), ("dossier", &occupe.display().to_string())]
        )
    );
    assert!(!installation.racine.join("profils").join("test3.json").exists());
    assert_eq!(fs::read(occupe.join("a-garder.txt")).unwrap(), b"x");
}

#[test]
fn dossier_choisi_a_la_main_puis_importe() {
    let installation = Installation::nouvelle("import-manuel");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);
    // Paquet LarpCity dézippé n'importe où : on choisit le dossier du paquet, la source est son data.
    let paquet = installation.dossier.join("Telechargements").join("Larp");
    histoire(&paquet.join("data"));
    let source = dossier_choisi(&contexte, &format!("  \"{}\"  ", paquet.display())).unwrap();
    assert_eq!(source.dossier, paquet.join("data"));
    assert_eq!(source.lanceur, sources_sauvegardes::Lanceur::Manuel);
    let resultat = faire(&contexte, &demande(manuelle(&paquet), Some(PROFIL), None), &[]).unwrap();
    assert_eq!(resultat.etat, "fait");
    assert!(installation.copie().join("7952987A").join("saves").is_dir());
}

#[test]
fn source_qui_n_en_est_pas_une_refusee_sans_rien_ecrire() {
    let (installation, larp, sources) = installation_avec_source("import-refus");
    let contexte = contexte(&installation);
    let profil_avant = installation.lire("profils\\test.json");

    // Le dossier du jeu n'est pas une source de sauvegardes.
    let refus = faire(
        &contexte,
        &demande(manuelle(&installation.jeu), Some(PROFIL), None),
        &sources,
    )
    .unwrap_err();
    assert_eq!(
        refus,
        texte_avec(
            "import.manuel.pas_une_source",
            &[("dossier", &installation.jeu.display().to_string())]
        )
    );
    // La source du profil de test a un 7952987A mais aucune sauvegarde d'histoire.
    assert!(dossier_choisi(&contexte, &installation.source.display().to_string()).is_err());
    // Une copie de JLVI n'est jamais une source.
    let autre = installation.racine.join("donnees").join("AUTRE");
    histoire(&autre);
    assert_eq!(
        dossier_choisi(&contexte, &autre.display().to_string()).unwrap_err(),
        texte_avec("import.manuel.jlvi", &[("dossier", &autre.display().to_string())])
    );
    // Chemin vide, relatif ou avec un caractère de contrôle.
    assert!(dossier_choisi(&contexte, "").is_err());
    assert!(dossier_choisi(&contexte, r"Larp\data").is_err());
    assert!(dossier_choisi(&contexte, "C:\\a\u{7}b").is_err());
    // Rang inconnu, ou dossier différent de celui de la recherche : la liste a changé.
    for source in [trouvee(3, &larp), trouvee(0, &installation.jeu)] {
        assert_eq!(
            faire(&contexte, &demande(source, Some(PROFIL), None), &sources).unwrap_err(),
            texte("profils.sauvegardes.source_changee")
        );
    }
    // Ni profil ni nouveau profil, ou les deux.
    for (profil, nouveau) in [(None, None), (Some(PROFIL), Some(("profil:TEST", "TEST9")))] {
        assert_eq!(
            faire(&contexte, &demande(trouvee(0, &larp), profil, nouveau), &sources).unwrap_err(),
            texte("import.assistant.choix_profil")
        );
    }
    // Source trouvée, puis devenue invalide avant la copie : revérifiée, refusée.
    fs::remove_dir_all(larp.join("7952987A").join("saves")).unwrap();
    assert!(faire(&contexte, &demande(trouvee(0, &larp), Some(PROFIL), None), &sources).is_err());
    // Rien n'a été écrit.
    assert_eq!(installation.lire("profils\\test.json"), profil_avant);
    assert!(!installation.copie().exists());
}

#[cfg(windows)]
#[test]
fn source_par_une_jonction_refusee() {
    let installation = Installation::nouvelle("import-jonction");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);
    let vraie = installation.dossier.join("vraie").join("data");
    histoire(&vraie);
    let avant = commun::etat_arborescence(&vraie);
    let jonction = installation.dossier.join("raccourci");
    commun::jonction::creer(&jonction, &vraie).unwrap();
    let profil_avant = installation.lire("profils\\test.json");
    let refus = faire(&contexte, &demande(manuelle(&jonction), Some(PROFIL), None), &[]).unwrap_err();
    assert_eq!(
        refus,
        texte_avec("import.manuel.lien", &[("dossier", &jonction.display().to_string())])
    );
    assert_eq!(installation.lire("profils\\test.json"), profil_avant);
    assert!(!installation.copie().exists());
    commun::jonction::retirer(&jonction);
    assert_eq!(commun::etat_arborescence(&vraie), avant);
}

#[test]
fn import_local_sans_modele_ni_disque_impose() {
    let (installation, larp, sources) = installation_avec_source("import-guide");
    let contexte = contexte(&installation);
    let mut requete = demande(trouvee(0, &larp), None, Some(("jlvi", "LOCAL")));
    let paquet = installation.dossier.join("mon paquet");
    let jeu = installation.dossier.join("mon jeu");
    for dossier in [&paquet, &jeu] {
        std::fs::create_dir(dossier).unwrap();
    }
    std::fs::write(paquet.join("jlvi.exe"), b"test").unwrap();
    requete.nouveau.as_mut().unwrap().paquet = Some(paquet.display().to_string());
    requete.nouveau.as_mut().unwrap().jeu = Some(jeu.display().to_string());
    assert!(faire(&contexte, &requete, &sources).is_err());
    assert!(!installation.racine.join("profils/local.json").exists());
    std::fs::write(jeu.join("game_scarlett_master.exe"), b"test").unwrap();
    let resultat = faire(&contexte, &requete, &sources).unwrap();
    assert_eq!(resultat.etat, "fait", "{resultat:?}");
    let (profil, config) = trouver_profil(&contexte, "LOCAL").unwrap();
    assert_eq!(profil.dossier_jeu().unwrap(), jeu);
    assert!(profil.chemin_donnees(&config.racine).join("7952987A/saves").is_dir());
}
