//! Tests des règles de recommandation sur des machines inventées (aucune donnée d'un vrai PC), chacune avec la
//! recommandation attendue, puis du premier lancement dans un dossier temporaire.

use super::*;
use crate::config::essais::{DossierTemporaire, temporaires_restants};
use crate::machine::{Disque, DossierJeu, Ecran, FabricantProcesseur, Processeur};

const NVIDIA: u32 = 0x10de;
const AMD: u32 = 0x1002;
const INTEL: u32 = 0x8086;

fn r(nom: &str, valeur: &str) -> (String, String) {
    (nom.to_owned(), valeur.to_owned())
}

/// Processeur inventé : `p` cœurs P à `logiques_p` processeurs logiques chacun, `e` cœurs E à un seul.
fn processeur(modele: &str, p: u32, logiques_p: u32, e: u32, avx2: bool, sse4a: bool) -> Processeur {
    Processeur {
        modele: Some(modele.to_owned()),
        fabricant: Some(if sse4a {
            FabricantProcesseur::Amd
        } else {
            FabricantProcesseur::Intel
        }),
        coeurs: Some(p + e),
        processeurs_logiques: Some(p * logiques_p + e),
        coeurs_p: Some(p),
        coeurs_e: Some(e),
        processeurs_e: Some(e),
        avx2: Some(avx2),
        sse4a: Some(sse4a),
    }
}

fn ecran(largeur: u32, hauteur: u32, frequence: u32, principal: bool) -> Ecran {
    Ecran {
        largeur,
        hauteur,
        frequence_hz: Some(frequence),
        principal,
    }
}

/// Machine inventée, avec un disque Q: de 200 Go libres et le jeu trouvé sur Q:.
fn machine(processeur: Processeur, cartes: Vec<Carte>, ram_mo: u64, ecrans: Vec<Ecran>) -> Machine {
    Machine {
        processeur,
        cartes: Some(cartes),
        memoire_vive_mo: Some(ram_mo),
        ecrans: Some(ecrans),
        windows: Some("11 24H2 (26100.1)".to_owned()),
        disques: Some(vec![Disque {
            racine: "Q:".to_owned(),
            libre_mo: 204_800,
            total_mo: 1_000_000,
        }]),
        jeux: vec![DossierJeu {
            dossier: r"Q:\Jeux\GTA6".to_owned(),
        }],
        paquets: Vec::new(),
        recherche_complete: true,
    }
}

fn racine() -> PathBuf {
    PathBuf::from(r"Q:\JLVI")
}

/// Recommandation, avec les contrôles communs à toutes les machines : chaque texte existe et a tous ses paramètres.
fn recommander_controle(machine: &Machine) -> Recommandation {
    let reco = recommander(machine, Some(&racine()));
    let mut textes: Vec<&str> = reco.decisions.iter().map(|d| d.raison.texte.as_str()).collect();
    textes.extend(reco.avertissements.iter().chain(&reco.notes).map(|r| r.texte.as_str()));
    for t in textes {
        assert!(
            !t.contains('{') && !t.contains("[texte manquant"),
            "texte incomplet : {t}"
        );
    }
    for ligne in reco.lignes() {
        assert!(!ligne.contains("[texte manquant") && !ligne.contains('{'), "{ligne}");
    }
    // Aucune variable à risque (LARP_WEATHER_FIX) n'est jamais recommandée.
    for (nom, valeur) in reco.reglages() {
        assert!(!crate::edition::a_risque(&nom), "{nom}={valeur} recommandée");
    }
    // Chaque réglage recommandé passerait la validation de jlvi.json.
    let mut config = Config::nouvelle(racine());
    config.reglages = reco.reglages();
    config
        .valider(Path::new(r"Q:\JLVI\jlvi.json"))
        .expect("réglages recommandés valides");
    reco
}

fn raison(reco: &Recommandation, decision: &str) -> String {
    reco.decision(decision)
        .unwrap_or_else(|| panic!("décision {decision} absente"))
        .raison
        .cle
        .clone()
}

#[test]
fn regles_embarquees_valides() {
    let regles = regles();
    assert_eq!(regles.format, FORMAT_REGLES);
    let noms: Vec<&str> = regles.decisions.iter().map(|d| d.decision.as_str()).collect();
    assert_eq!(
        noms,
        [
            "console",
            "budget_flux",
            "definition",
            "upscaler",
            "echelle",
            "generation",
            "prereglage",
            "textures",
            "coeurs_e",
            "images_par_seconde"
        ]
    );
    assert!(!regles.lisez_moi.is_empty() && !regles.source.is_empty());
    // Chaque cas a sa raison, et chaque condition de `lisez_moi` est bien un champ de `Condition`.
    let lisez_moi = regles.lisez_moi.join(" ");
    for champ in [
        "fabricants",
        "gammes",
        "integree",
        "aucune_carte",
        "carte_windows_differente",
        "vram_mo_min",
        "vram_mo_sous",
        "ram_mo_sous",
        "processeurs_sous",
        "processeurs_e_min",
        "coeurs_e_min",
        "coeurs_connus",
        "avx2",
        "sse4a",
        "frequence_connue",
        "frequence_hz_sous",
        "frequence_multiple_de",
        "hauteur_ecran_min",
        "place_libre_mo_sous",
        "jeu_trouve",
        "sans_reglage",
    ] {
        assert!(lisez_moi.contains(champ), "{champ} absent du lisez_moi");
        let json = format!(r#"{{ "{champ}": null }}"#);
        assert!(
            serde_json::from_str::<Condition>(&json).is_ok(),
            "{champ} n'est pas une condition"
        );
    }
}

#[test]
fn regles_invalides_refusees() {
    let base: serde_json::Value = serde_json::from_str(REGLES_JSON).unwrap();
    let essai = |modifier: &dyn Fn(&mut serde_json::Value)| {
        let mut regles = base.clone();
        modifier(&mut regles);
        regles_depuis_texte(&regles.to_string())
    };
    assert!(essai(&|_| {}).is_ok());
    let cas0 = |r: &mut serde_json::Value| r["decisions"][0]["cas"][0].clone();
    let erreur = essai(&|r| r["decisions"][0]["cas"][0]["si"]["vram_go_min"] = 8.into()).unwrap_err();
    assert!(erreur.contains("vram_go_min"), "{erreur}");
    let erreur = essai(&|r| {
        let premier = cas0(r);
        r["decisions"][0]["cas"] = serde_json::json!([premier]);
    })
    .unwrap_err();
    assert!(erreur.contains("dernier cas"), "{erreur}");
    let erreur =
        essai(&|r| r["decisions"][0]["cas"][1]["raison"] = "recommandation.raison.absente".into()).unwrap_err();
    assert!(erreur.contains("recommandation.raison.absente"), "{erreur}");
    let erreur =
        essai(&|r| r["decisions"][0]["cas"][1]["reglages"] = serde_json::json!({ "LARP_NO_MODS": "1" })).unwrap_err();
    assert!(erreur.contains("LARP_NO_MODS"), "{erreur}");
    let erreur = essai(&|r| r["decisions"][0]["cas"][1]["reglages"] = serde_json::json!({ "LARP_DATA_DIR": "Q:\\x" }))
        .unwrap_err();
    assert!(erreur.contains("LARP_DATA_DIR"), "{erreur}");
    let erreur = essai(&|r| r["avertissements"][0]["si"] = serde_json::json!({ "gammes": ["rtx99"] })).unwrap_err();
    assert!(erreur.contains("rtx99"), "{erreur}");
    let erreur = essai(&|r| r["decisions"][1]["decision"] = "console".into()).unwrap_err();
    assert!(erreur.contains("double"), "{erreur}");
    let erreur = essai(&|r| r["decisions"][6]["cas"][0]["prereglage"] = "ultra".into()).unwrap_err();
    assert!(erreur.contains("ultra"), "{erreur}");
    assert!(essai(&|r| r["format"] = 2.into()).is_err());
}

/// `LARP_WEATHER_FIX` (perte de la carte graphique, retiré par MiniXS) : aucune règle ne peut le poser, à aucune
/// valeur, et aucune règle embarquée ne pose une variable à risque.
#[test]
fn aucune_recommandation_ne_pose_une_variable_a_risque() {
    let a_risque: Vec<&str> = crate::edition::VARIABLES
        .iter()
        .filter(|v| v.risque.is_some())
        .map(|v| v.nom)
        .collect();
    assert_eq!(a_risque, ["LARP_WEATHER_FIX"]);
    for nom in &a_risque {
        for valeur in ["1", "0"] {
            assert!(!reglage_permis(nom, valeur), "{nom}={valeur}");
        }
    }
    let base: serde_json::Value = serde_json::from_str(REGLES_JSON).unwrap();
    for nom in &a_risque {
        // Une règle qui la poserait, dans n'importe quelle décision, rend les règles illisibles.
        let mut reglage = serde_json::Map::new();
        reglage.insert((*nom).to_owned(), "1".into());
        for decision in 0..base["decisions"].as_array().unwrap().len() {
            let mut regles = base.clone();
            regles["decisions"][decision]["cas"][0]["reglages"] = serde_json::Value::Object(reglage.clone());
            let erreur = regles_depuis_texte(&regles.to_string()).unwrap_err();
            assert!(erreur.contains(nom), "{erreur}");
        }
    }
    for decision in &regles().decisions {
        for cas in &decision.cas {
            for (nom, _) in &cas.reglages {
                assert!(!crate::edition::a_risque(nom), "{} : {nom}", decision.decision);
            }
        }
    }
}

/// Portable inventé : processeur Intel hybride (6 P + 8 E), carte Intel du processeur et RTX 4070 Laptop de 8 Go,
/// écran de 165 Hz.
#[test]
fn portable_intel_hybride_et_rtx_40_de_8_go() {
    let m = machine(
        processeur("Processeur Hybride Exemple H", 6, 2, 8, true, false),
        vec![
            Carte::nouvelle("Intel(R) Iris(R) Xe Graphics", INTEL, 128, None, false),
            Carte::nouvelle("NVIDIA GeForce RTX 4070 Laptop GPU", NVIDIA, 8188, Some("581.57"), true),
        ],
        32_500,
        vec![ecran(2560, 1600, 165, true)],
    );
    let reco = recommander_controle(&m);
    assert_eq!(reco.carte, Some(1));
    assert_eq!(raison(&reco, "carte"), "recommandation.raison.carte_dediee");
    assert_eq!(
        reco.reglages(),
        [
            r("--console", "series-s"),
            r("LARP_UPSCALER", "dlss"),
            r("LARP_UPSCALER_SCALE", "balanced"),
            r("LARP_FRAME_GENERATION", "2x"),
            r("LARP_FRAME_GENERATOR", "dlss"),
            r("LARP_TEXTURE_DETAIL", "1 level down"),
            r("LARP_CORES_BG", "1"),
            r("LARP_FRAME_RATE", "60"),
        ]
    );
    assert_eq!(reco.prereglage, Prereglage::Net);
    assert_eq!(
        raison(&reco, "budget_flux"),
        "recommandation.raison.budget_tiers_de_la_carte"
    );
    assert_eq!(raison(&reco, "generation"), "recommandation.raison.generation_dlss");
    assert_eq!(raison(&reco, "coeurs_e"), "recommandation.raison.coeurs_e_utilises");
    assert_eq!(
        raison(&reco, "images_par_seconde"),
        "recommandation.raison.ips_maximum"
    );
    assert!(reco.cles_avertissements().is_empty(), "{:?}", reco.avertissements);
    assert_eq!(reco.cles_notes(), ["recommandation.note.sans_sse4a"]);
    let coeurs = &reco.decision("coeurs_e").unwrap().raison.texte;
    assert!(coeurs.contains("8 cœurs E (8 processeurs logiques)"), "{coeurs}");
    let generation = &reco.decision("generation").unwrap().raison.texte;
    assert!(
        generation.starts_with("NVIDIA GeForce RTX 4070 Laptop GPU est une RTX 40 ou 50 avec 8\u{a0}Go"),
        "{generation}"
    );
    assert_eq!(reco.dossier_du_jeu.as_deref(), Some(r"Q:\Jeux\GTA6"));
}

/// Bureau inventé : Ryzen 8 cœurs sans cœurs E (avec la carte de son processeur), Radeon RX 7900 GRE de 16 Go,
/// écran 4K à 60 Hz.
#[test]
fn bureau_amd_ryzen_et_radeon_de_16_go() {
    let m = machine(
        processeur("Processeur Bureau Exemple X3D", 8, 2, 0, true, true),
        vec![
            Carte::nouvelle("AMD Radeon RX 7900 GRE", AMD, 16_368, Some("32.0.12011.1036"), true),
            Carte::nouvelle("AMD Radeon(TM) Graphics", AMD, 512, None, false),
        ],
        32_500,
        vec![ecran(3840, 2160, 60, true)],
    );
    let reco = recommander_controle(&m);
    assert_eq!(reco.carte, Some(0));
    assert_eq!(raison(&reco, "carte"), "recommandation.raison.carte_dediee");
    assert_eq!(
        reco.reglages(),
        [
            r("--console", "series-x"),
            r("LARP_UPSCALER", "fsr"),
            r("LARP_UPSCALER_SCALE", "quality"),
            r("LARP_FRAME_GENERATION", "2x"),
            r("LARP_FRAME_GENERATOR", "fsr"),
            r("LARP_FRAME_RATE", "60"),
        ]
    );
    assert_eq!(reco.prereglage, Prereglage::Personnalise);
    assert_eq!(raison(&reco, "budget_flux"), "recommandation.raison.budget_du_jeu");
    assert_eq!(raison(&reco, "definition"), "recommandation.raison.definition_4k");
    assert_eq!(raison(&reco, "textures"), "recommandation.raison.textures_pleines");
    assert_eq!(raison(&reco, "coeurs_e"), "recommandation.raison.coeurs_e_aucun");
    assert_eq!(
        raison(&reco, "images_par_seconde"),
        "recommandation.raison.ips_maximum"
    );
    assert!(reco.cles_avertissements().is_empty(), "{:?}", reco.avertissements);
    assert_eq!(reco.cles_notes(), ["recommandation.note.base_vodka_nvidia"]);
}

/// Portable inventé sans carte dédiée : seulement la carte Intel du processeur.
#[test]
fn intel_seule_avec_la_carte_du_processeur() {
    let m = machine(
        processeur("Processeur Ultraportable Exemple U", 2, 2, 8, true, false),
        vec![Carte::nouvelle("Intel(R) Iris(R) Xe Graphics", INTEL, 128, None, true)],
        15_800,
        vec![ecran(1920, 1080, 60, true)],
    );
    let reco = recommander_controle(&m);
    assert_eq!(raison(&reco, "carte"), "recommandation.raison.carte_integree_seule");
    assert_eq!(
        reco.reglages(),
        [
            r("--console", "series-s"),
            r("LARP_UPSCALER", "fsr"),
            r("LARP_UPSCALER_SCALE", "performance"),
            r("LARP_FRAME_GENERATION", "off"),
            r("LARP_TEXTURE_DETAIL", "2 levels down"),
            r("LARP_CORES_BG", "1"),
            r("LARP_FRAME_RATE", "60"),
        ]
    );
    assert_eq!(raison(&reco, "upscaler"), "recommandation.raison.upscaler_fsr_integree");
    assert_eq!(reco.prereglage, Prereglage::Personnalise);
    assert_eq!(
        reco.cles_avertissements(),
        [
            "recommandation.avertissement.carte_integree",
            "recommandation.avertissement.vram"
        ]
    );
    assert_eq!(
        reco.cles_notes(),
        [
            "recommandation.note.sans_sse4a",
            "recommandation.note.base_vodka_nvidia"
        ]
    );
}

/// Carte de 4 Go : une RTX 3050 de portable, puis une GTX sans lancer de rayons.
#[test]
fn carte_de_4_go() {
    let rtx = machine(
        processeur("Processeur Portable Exemple 6 cœurs", 6, 2, 0, true, true),
        vec![Carte::nouvelle(
            "NVIDIA GeForce RTX 3050 Laptop GPU",
            NVIDIA,
            4096,
            None,
            true,
        )],
        15_900,
        vec![ecran(1920, 1080, 144, true)],
    );
    let reco = recommander_controle(&rtx);
    assert_eq!(raison(&reco, "carte"), "recommandation.raison.carte_seule");
    assert_eq!(
        reco.reglages(),
        [
            r("--console", "series-s"),
            r("LARP_UPSCALER", "dlss"),
            r("LARP_UPSCALER_SCALE", "performance"),
            r("LARP_FRAME_GENERATION", "off"),
            r("LARP_TEXTURE_DETAIL", "2 levels down"),
            r("LARP_FRAME_RATE", "60"),
        ]
    );
    assert_eq!(raison(&reco, "generation"), "recommandation.raison.generation_rtx20_30");
    assert_eq!(reco.prereglage, Prereglage::SansGeneration);
    assert_eq!(reco.cles_avertissements(), ["recommandation.avertissement.vram"]);
    let vram = &reco.avertissements[0].texte;
    assert!(vram.contains("(4\u{a0}Go)"), "{vram}");

    // Même machine avec une RTX 4050 de 6 Go : génération coupée, la mémoire étant trop juste.
    let mut rtx40 = rtx.clone();
    rtx40.cartes = Some(vec![Carte::nouvelle(
        "NVIDIA GeForce RTX 4050 Laptop GPU",
        NVIDIA,
        6141,
        None,
        true,
    )]);
    let reco = recommander_controle(&rtx40);
    assert_eq!(reco.valeur("LARP_FRAME_GENERATION"), Some("off"));
    assert_eq!(
        raison(&reco, "generation"),
        "recommandation.raison.generation_memoire_juste"
    );
    assert_eq!(reco.prereglage, Prereglage::SansGeneration);

    // GTX de 4 Go : rien qui ne marcherait pas sur elle, et l'avertissement qui le dit.
    let mut gtx = rtx.clone();
    gtx.cartes = Some(vec![Carte::nouvelle(
        "NVIDIA GeForce GTX 1650",
        NVIDIA,
        4096,
        None,
        true,
    )]);
    let reco = recommander_controle(&gtx);
    assert_eq!(reco.valeur("LARP_UPSCALER"), None);
    assert_eq!(reco.valeur("LARP_UPSCALER_SCALE"), None);
    assert_eq!(reco.valeur("LARP_FRAME_GENERATION"), Some("off"));
    assert_eq!(raison(&reco, "upscaler"), "recommandation.raison.upscaler_aucun");
    assert_eq!(reco.prereglage, Prereglage::Personnalise);
    assert_eq!(
        reco.cles_avertissements(),
        [
            "recommandation.avertissement.carte_non_prise_en_charge",
            "recommandation.avertissement.vram"
        ]
    );
}

/// Processeurs sans cœurs E, ou avec trop peu de cœurs E pour y ranger les tâches de fond.
#[test]
fn processeur_sans_coeurs_e() {
    let m = machine(
        processeur("Processeur Bureau Exemple 8 cœurs", 8, 1, 0, true, false),
        vec![Carte::nouvelle(
            "NVIDIA GeForce RTX 2070 SUPER",
            NVIDIA,
            8192,
            None,
            true,
        )],
        16_300,
        vec![ecran(1920, 1080, 60, true)],
    );
    let reco = recommander_controle(&m);
    assert_eq!(reco.valeur("LARP_CORES_BG"), None);
    assert_eq!(raison(&reco, "coeurs_e"), "recommandation.raison.coeurs_e_aucun");
    assert_eq!(
        reco.reglages(),
        [
            r("--console", "series-s"),
            r("LARP_UPSCALER", "dlss"),
            r("LARP_UPSCALER_SCALE", "balanced"),
            r("LARP_FRAME_GENERATION", "off"),
            r("LARP_TEXTURE_DETAIL", "1 level down"),
            r("LARP_FRAME_RATE", "60"),
        ]
    );
    // DLSS équilibré sans génération : aucun préréglage de JLVI ne correspond.
    assert_eq!(reco.prereglage, Prereglage::Personnalise);
    assert_eq!(
        reco.cles_avertissements(),
        ["recommandation.avertissement.peu_de_processeurs"]
    );

    // 4 cœurs P et 2 cœurs E : il en faudrait 4 pour y déplacer les tâches de fond.
    let mut peu = m.clone();
    peu.processeur = processeur("Processeur Hybride Exemple 6 cœurs", 4, 2, 2, true, false);
    let reco = recommander_controle(&peu);
    assert_eq!(reco.valeur("LARP_CORES_BG"), None);
    assert_eq!(raison(&reco, "coeurs_e"), "recommandation.raison.coeurs_e_trop_peu");

    // Cœurs illisibles : rien n'est déplacé, et la raison le dit.
    let mut inconnu = m.clone();
    inconnu.processeur.coeurs_e = None;
    inconnu.processeur.processeurs_e = None;
    let reco = recommander_controle(&inconnu);
    assert_eq!(reco.valeur("LARP_CORES_BG"), None);
    assert_eq!(raison(&reco, "coeurs_e"), "recommandation.raison.coeurs_e_inconnus");
}

/// Processeur sans AVX2, petite carte et peu de mémoire : tous les avertissements qui s'appliquent.
#[test]
fn processeur_sans_avx2() {
    let m = machine(
        processeur("Processeur Ancien Exemple 2 cœurs", 2, 2, 0, false, false),
        vec![Carte::nouvelle("NVIDIA GeForce GTX 1050 Ti", NVIDIA, 4096, None, true)],
        8_000,
        vec![ecran(1366, 768, 60, true)],
    );
    let reco = recommander_controle(&m);
    assert_eq!(
        reco.cles_avertissements(),
        [
            "recommandation.avertissement.carte_non_prise_en_charge",
            "recommandation.avertissement.vram",
            "recommandation.avertissement.sans_avx2",
            "recommandation.avertissement.memoire_vive",
            "recommandation.avertissement.peu_de_processeurs",
        ]
    );
    let avx2 = reco
        .avertissements
        .iter()
        .find(|a| a.cle.ends_with("sans_avx2"))
        .unwrap();
    assert!(avx2.texte.starts_with("Processeur sans AVX2"), "{}", avx2.texte);
    // AVX2 inconnu (processeur non x86-64) : pas d'avertissement, faute de savoir.
    let mut inconnu = m.clone();
    inconnu.processeur.avx2 = None;
    let reco = recommander_controle(&inconnu);
    assert!(
        !reco
            .cles_avertissements()
            .contains(&"recommandation.avertissement.sans_avx2")
    );
}

/// Deux écrans : seul l'écran principal compte, même s'il n'est pas le premier.
#[test]
fn deux_ecrans_l_ecran_principal_decide() {
    let m = machine(
        processeur("Processeur Bureau Exemple 16 cœurs", 16, 2, 0, true, true),
        vec![Carte::nouvelle(
            "NVIDIA GeForce RTX 4080",
            NVIDIA,
            16_376,
            Some("581.57"),
            true,
        )],
        65_000,
        vec![ecran(1920, 1080, 60, false), ecran(2560, 1440, 144, true)],
    );
    let reco = recommander_controle(&m);
    assert_eq!(
        reco.reglages(),
        [
            r("--console", "series-x"),
            r("LARP_RESOLUTION", "2560x1440"),
            r("LARP_UPSCALER", "dlss"),
            r("LARP_UPSCALER_SCALE", "quality"),
            r("LARP_FRAME_GENERATION", "2x"),
            r("LARP_FRAME_GENERATOR", "dlss"),
            r("LARP_FRAME_RATE", "60"),
        ]
    );
    assert_eq!(reco.prereglage, Prereglage::Qualite);
    assert_eq!(
        raison(&reco, "images_par_seconde"),
        "recommandation.raison.ips_maximum"
    );
    let definition = &reco.decision("definition").unwrap().raison.texte;
    assert!(definition.contains("2560x1440"), "{definition}");
    let ips = &reco.decision("images_par_seconde").unwrap().raison.texte;
    assert!(ips.starts_with("Écran à 144\u{a0}Hz"), "{ips}");

    // L'autre écran devient le principal : 60 Hz et 1080 lignes (sortie 1920x1080) ; 60 i/s, le maximum de la couche.
    let mut inverse = m.clone();
    inverse.ecrans = Some(vec![ecran(1920, 1080, 60, true), ecran(2560, 1440, 144, false)]);
    let reco = recommander_controle(&inverse);
    assert_eq!(reco.valeur("LARP_RESOLUTION"), Some("1920x1080"));
    assert_eq!(
        raison(&reco, "images_par_seconde"),
        "recommandation.raison.ips_maximum"
    );

    // (13/12) Toujours 60 i/s, le maximum que la couche accepte (20, 30, 40, 60) : avant, 50 Hz donnait 25, que la couche refuse.
    for (frequence, attendu, cle) in [
        (Some(50), "60", "ips_maximum"),
        (Some(59), "60", "ips_maximum"),
        (Some(119), "60", "ips_maximum"),
        (Some(75), "60", "ips_maximum"),
        (None, "60", "ips_frequence_inconnue"),
    ] {
        let mut un = m.clone();
        un.ecrans = Some(vec![Ecran {
            frequence_hz: frequence,
            ..ecran(2560, 1440, 0, true)
        }]);
        let reco = recommander_controle(&un);
        assert_eq!(reco.valeur("LARP_FRAME_RATE"), Some(attendu), "{frequence:?}");
        assert_eq!(
            raison(&reco, "images_par_seconde"),
            format!("recommandation.raison.{cle}")
        );
    }
}

/// Machine dont rien ne s'est lu : la recommandation prudente, sans panique.
#[test]
fn machine_illisible_recommandation_prudente() {
    let reco = recommander_controle(&Machine::default());
    assert_eq!(reco.carte, None);
    assert_eq!(raison(&reco, "carte"), "recommandation.raison.aucune_carte");
    assert_eq!(
        reco.reglages(),
        [
            r("--console", "series-s"),
            r("LARP_FRAME_GENERATION", "off"),
            r("LARP_TEXTURE_DETAIL", "2 levels down"),
            r("LARP_FRAME_RATE", "60"),
        ]
    );
    assert_eq!(reco.prereglage, Prereglage::Personnalise);
    assert_eq!(raison(&reco, "coeurs_e"), "recommandation.raison.coeurs_e_inconnus");
    assert_eq!(raison(&reco, "echelle"), "recommandation.raison.echelle_sans_upscaler");
    assert_eq!(
        reco.cles_avertissements(),
        ["recommandation.avertissement.aucune_carte"]
    );
    assert_eq!(reco.cles_notes(), ["recommandation.note.jeu_introuvable"]);
}

/// Windows donne aux jeux la carte du processeur, et la racine prévue est sur un disque presque plein.
#[test]
fn carte_donnee_aux_jeux_et_place_libre() {
    let mut m = machine(
        processeur("Processeur Hybride Exemple H", 6, 2, 8, true, false),
        vec![
            Carte::nouvelle("Intel(R) Iris(R) Xe Graphics", INTEL, 128, None, true),
            Carte::nouvelle("NVIDIA GeForce RTX 4070 SUPER", NVIDIA, 12_282, None, false),
        ],
        32_500,
        vec![ecran(1920, 1080, 60, true)],
    );
    m.disques.as_mut().unwrap()[0].libre_mo = 10_240;
    let reco = recommander_controle(&m);
    assert_eq!(reco.carte, Some(1));
    assert_eq!(
        reco.cles_avertissements(),
        [
            "recommandation.avertissement.carte_windows",
            "recommandation.avertissement.place_libre"
        ]
    );
    let place = &reco.avertissements[1].texte;
    assert!(place.starts_with("Seulement 10\u{a0}Go libres sur Q:"), "{place}");
    // Racine sur un disque inconnu : pas d'avertissement de place, faute de savoir.
    let reco = recommander(&m, Some(Path::new(r"R:\JLVI")));
    assert!(
        !reco
            .cles_avertissements()
            .contains(&"recommandation.avertissement.place_libre")
    );
}

#[test]
fn choix_de_la_carte() {
    let dediee = |nom: &str, mo, jeux| Carte::nouvelle(nom, NVIDIA, mo, None, jeux);
    assert_eq!(choisir_carte(&[]), None);
    // Deux cartes dédiées : la plus grande mémoire, puis celle que Windows donne aux jeux, puis la première.
    let cartes = [dediee("A", 8188, false), dediee("B", 12_282, false)];
    assert_eq!(
        choisir_carte(&cartes),
        Some((1, "recommandation.raison.carte_plus_de_memoire"))
    );
    let cartes = [dediee("A", 8188, false), dediee("B", 8188, true)];
    assert_eq!(choisir_carte(&cartes).map(|c| c.0), Some(1));
    let cartes = [dediee("A", 8188, false), dediee("B", 8188, false)];
    assert_eq!(choisir_carte(&cartes).map(|c| c.0), Some(0));
    // La carte du processeur passe après toute carte dédiée, même avec plus de mémoire réservée.
    let cartes = [
        Carte::nouvelle("AMD Radeon 780M Graphics", AMD, 4096, None, true),
        dediee("NVIDIA GeForce RTX 4050 Laptop GPU", 2048, false),
    ];
    assert_eq!(choisir_carte(&cartes), Some((1, "recommandation.raison.carte_dediee")));
}

#[test]
fn premier_lancement_ecrit_seulement_a_la_demande_et_jamais_par_dessus() {
    let dossier = DossierTemporaire::nouveau("machine-premier-lancement");
    let fichier = dossier.chemin().join("JLVI").join(config::NOM_FICHIER_CONFIG);
    let m = machine(
        processeur("Processeur Hybride Exemple H", 6, 2, 8, true, false),
        vec![Carte::nouvelle(
            "NVIDIA GeForce RTX 4070 Laptop GPU",
            NVIDIA,
            8188,
            None,
            true,
        )],
        32_500,
        vec![ecran(2560, 1600, 165, true)],
    );
    let proposition = proposer(&fichier, m.clone()).expect("proposition");
    assert!(!proposition.existe);
    assert!(!fichier.exists(), "proposer n'écrit rien");
    assert_eq!(proposition.config.racine, dossier.chemin().join("JLVI"));
    assert_eq!(proposition.config.dossier_du_jeu, Some(PathBuf::from(r"Q:\Jeux\GTA6")));
    assert_eq!(proposition.config.prereglage, Some(Prereglage::Net));
    assert_eq!(proposition.config.reglages, proposition.recommandation.reglages());

    assert_eq!(ecrire_proposition(&proposition, false), Ok(Ecriture::Creee));
    let ecrite = Config::lire(&fichier).expect("jlvi.json relu");
    assert_eq!(ecrite, proposition.config);
    let contenu = fs::read(&fichier).unwrap();
    assert!(temporaires_restants(fichier.parent().unwrap()).is_empty());

    // Sans remplacer : refus, et le fichier reste tel quel, même pour une autre machine.
    let mut autre = m.clone();
    autre.cartes = Some(vec![Carte::nouvelle("AMD Radeon RX 7900 GRE", AMD, 16_368, None, true)]);
    let seconde = proposer(&fichier, autre).expect("proposition");
    assert!(seconde.existe);
    let refus = ecrire_proposition(&seconde, false).unwrap_err();
    assert_eq!(refus.cle(), "refus.config_existe");
    assert!(refus.texte().contains("--remplacer"), "{refus}");
    assert_eq!(fs::read(&fichier).unwrap(), contenu);
    // Le fichier apparu entre la proposition et l'écriture n'est pas remplacé non plus.
    assert_eq!(
        ecrire_proposition(&proposition, false).unwrap_err().cle(),
        "refus.config_existe"
    );

    // Avec remplacer : écrit, de façon atomique.
    assert_eq!(ecrire_proposition(&seconde, true), Ok(Ecriture::Remplacee));
    let remplacee = Config::lire(&fichier).unwrap();
    assert_eq!(remplacee.reglages.first(), Some(&r("--console", "series-x")));
    assert!(temporaires_restants(fichier.parent().unwrap()).is_empty());

    // Racine relative : refusée avant toute écriture.
    let erreur = proposer(Path::new(r"relatif\jlvi.json"), m).unwrap_err();
    assert_eq!(erreur.cle(), "erreur.reglages");
}

#[test]
fn chaque_cle_citee_existe_dans_fr_json() {
    for source in [include_str!("../recommandation.rs"), REGLES_JSON] {
        let mut reste = source;
        while let Some(debut) = reste.find("\"recommandation.") {
            let apres = &reste[debut + 1..];
            let fin = apres.find('"').unwrap_or(apres.len());
            let cle = &apres[..fin];
            if !cle.ends_with('.') && !cle.contains('{') {
                assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
            }
            reste = &apres[fin..];
        }
    }
    for cle in [
        "refus.config_existe",
        "commun.inconnu",
        "commun.aucune",
        "erreur.reglages",
    ] {
        assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
    }
}

/// Recommandation pour la vraie machine : seule sa forme est vérifiée (elle tourne sur tout PC, celui de la CI
/// compris). Le détail s'affiche avec `cargo test -p jlvi-core recommandation_de_ce_pc -- --nocapture`.
#[test]
fn recommandation_de_ce_pc_bien_formee() {
    let machine = crate::machine::relever();
    let racine = config::racine_par_defaut();
    let reco = recommander(&machine, racine.as_deref());
    let noms: Vec<&str> = reco.decisions.iter().map(|d| d.decision.as_str()).collect();
    assert_eq!(noms.len(), regles().decisions.len() + 1, "{noms:?}");
    assert_eq!(noms[0], DECISION_CARTE);
    assert!(reco.valeur("--console").is_some() && reco.valeur("LARP_FRAME_RATE").is_some());
    if let Some(rang) = reco.carte {
        assert!(machine.cartes.as_ref().is_some_and(|c| rang < c.len()));
    }
    let mut config = Config::nouvelle(r"X:\JLVI");
    config.reglages = reco.reglages();
    config
        .valider(Path::new(r"X:\JLVI\jlvi.json"))
        .expect("réglages valides");
    for ligne in reco.lignes() {
        assert!(!ligne.contains("[texte manquant") && !ligne.contains('{'), "{ligne}");
        println!("{ligne}");
    }
}

/// Une autre racine que le dossier de `jlvi.json` : le fichier reste à sa place, et la place libre se lit sur le
/// disque de la racine choisie. Une racine dans le jeu ou dans un paquet trouvé est refusée.
#[test]
fn autre_racine_choisie() {
    let mut m = machine(
        processeur("Processeur Hybride Exemple H", 6, 2, 8, true, false),
        vec![Carte::nouvelle(
            "NVIDIA GeForce RTX 4070 Laptop GPU",
            NVIDIA,
            8188,
            None,
            true,
        )],
        32_500,
        vec![ecran(2560, 1600, 165, true)],
    );
    m.disques.as_mut().unwrap().push(Disque {
        racine: "R:".to_owned(),
        libre_mo: 5_000,
        total_mo: 500_000,
    });
    m.paquets.push(crate::machine::PaquetTrouve {
        dossier: r"Q:\Couches\jlvi\Larp".to_owned(),
        exe: r"bin\larp.exe".to_owned(),
        famille: "jlvi".to_owned(),
        jeu: None,
    });
    let fichier = Path::new(r"Q:\JLVI\jlvi.json");
    let proposition = proposer_avec_racine(fichier, Path::new(r"R:\Donnees JLVI"), m.clone()).expect("racine permise");
    assert_eq!(proposition.fichier, fichier);
    assert_eq!(proposition.config.racine, PathBuf::from(r"R:\Donnees JLVI"));
    assert!(
        proposition
            .recommandation
            .cles_avertissements()
            .contains(&"recommandation.avertissement.place_libre")
    );
    for (racine, raison) in [
        (r"Q:\Jeux\GTA6", "raison.dans_dossier_jeu"),
        (r"q:\jeux\gta6\JLVI", "raison.dans_dossier_jeu"),
        (r"Q:\Couches\jlvi\Larp\donnees", "raison.dans_dossier_paquet"),
    ] {
        let erreur = proposer_avec_racine(fichier, Path::new(racine), m.clone()).unwrap_err();
        assert_eq!(erreur.cle(), "refus.racine", "{racine}");
        assert_eq!(erreur.raison().map(Erreur::cle), Some(raison), "{racine}");
    }
    // Une racine qui contient le jeu reste permise : JLVI n'écrit que dans ses sous-dossiers.
    assert!(proposer_avec_racine(fichier, Path::new(r"Q:\Jeux"), m.clone()).is_ok());
    let reseau = proposer_avec_racine(fichier, Path::new(r"\\serveur\JLVI"), m).unwrap_err();
    assert_eq!(reseau.cle(), "refus.racine");
}

/// Avant d'écrire : la racine, ses sous-dossiers et le dossier de `jlvi.json` sont vérifiés d'après les chemins finals
/// contre les jeux et les paquets trouvés (et les dossiers des autres lanceurs).
#[test]
fn ecritures_verifiees_contre_les_jeux_et_les_paquets_trouves() {
    let dossier = DossierTemporaire::nouveau("machine-ecritures");
    let paquet = dossier.chemin().join("Couches").join("Larp");
    fs::create_dir_all(&paquet).unwrap();
    let mut m = machine(
        processeur("Processeur Hybride Exemple H", 6, 2, 8, true, false),
        vec![Carte::nouvelle(
            "NVIDIA GeForce RTX 4070 Laptop GPU",
            NVIDIA,
            8188,
            None,
            true,
        )],
        32_500,
        vec![ecran(2560, 1600, 165, true)],
    );
    m.paquets.push(crate::machine::PaquetTrouve {
        dossier: paquet.display().to_string(),
        exe: r"bin\larp.exe".to_owned(),
        famille: "larp".to_owned(),
        jeu: None,
    });
    let sous = ["journaux", "copies-de-securite"];

    let bonne = proposer(
        &dossier.chemin().join("JLVI").join(config::NOM_FICHIER_CONFIG),
        m.clone(),
    )
    .unwrap();
    assert_eq!(verifier_ecritures(&bonne, &sous).map_err(|r| r.message), Ok(()));

    // jlvi.json rangé dans le paquet, la racine ailleurs : refusé, et rien n'est écrit.
    let fichier = paquet.join(config::NOM_FICHIER_CONFIG);
    let dans_le_paquet = proposer_avec_racine(&fichier, &dossier.chemin().join("Racine"), m.clone()).unwrap();
    let refus = verifier_ecritures(&dans_le_paquet, &sous).unwrap_err();
    assert!(refus.message.starts_with("Refus"), "{}", refus.message);
    assert!(!fichier.exists());

    // Une racine qui contient le paquet reste permise (le lanceur n'écrit que dans ses sous-dossiers)…
    let autour = proposer_avec_racine(&dossier.chemin().join("jlvi.json"), dossier.chemin(), m.clone()).unwrap();
    assert_eq!(verifier_ecritures(&autour, &sous).map_err(|r| r.message), Ok(()));
    // … mais pas un sous-dossier écrit qui serait le paquet lui-même.
    let refus = verifier_ecritures(&autour, &["Couches"]).unwrap_err();
    assert!(refus.message.starts_with("Refus"), "{}", refus.message);
    let liste = dossiers_proteges(&autour);
    assert!(liste.dossiers().iter().any(|d| d.genre == GenreProtege::Paquet));
    assert!(liste.dossiers().iter().any(|d| d.genre == GenreProtege::Jeu));
}
