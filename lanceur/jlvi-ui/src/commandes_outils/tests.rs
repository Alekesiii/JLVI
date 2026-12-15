//! Tests des commandes du lanceur 0.4.0, dans l'installation temporaire de `jlvi-cli` (`jlvi-cli\tests\commun`) :
//! chemins et noms inventés, jamais les réglages de l'utilisateur, aucun jeu lancé.

use std::fs;

use super::*;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::EtatPc;
use jlvi_core::machine::{Carte, Machine};
use jlvi_core::textes::{Langue, dans_la_langue, existe};

use crate::commun_essais as commun;

use commun::{Installation, PROFIL, ReglagesProfil};

/// Sources des pages, relues pour contrôler leurs clés.
const SOURCES: &[(&str, &str)] = &[
    ("pages/outils.ts", include_str!("../../../ui/src/pages/outils.ts")),
    ("pages/mods.ts", include_str!("../../../ui/src/pages/mods.ts")),
];
const FR_JSON: &str = include_str!("../../../jlvi-core/textes/fr.json");

fn relever_sans_processus(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let mut etat = gardes::relever(profil, config, empreintes);
    etat.processus = Some(Vec::new());
    etat
}

fn installation(nom: &str) -> (Installation, Contexte) {
    let installation = Installation::nouvelle(nom);
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    let contexte = Contexte {
        config: Some(installation.config.clone()),
        relever: relever_sans_processus,
        verrou_partie: installation.verrou.clone(),
    };
    (installation, contexte)
}

/// Machine de 8 Go de mémoire vidéo et 16 Go de mémoire vive : qualité Moyenne.
fn machine_moyenne() -> Machine {
    Machine {
        cartes: Some(vec![Carte::nouvelle(
            "NVIDIA GeForce RTX 4060 Laptop GPU",
            0x10de,
            8188,
            Some("581.57"),
            true,
        )]),
        memoire_vive_mo: Some(16_069),
        ..Machine::default()
    }
}

fn profil_lu(installation: &Installation) -> String {
    fs::read_to_string(installation.racine.join("profils").join(format!("{PROFIL}.json"))).unwrap()
}

// ----- clés et permissions ----------------------------------------------------------------------------------------

#[test]
fn cles_des_pages_declarees() {
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    let cles_fr = fr.as_object().unwrap();
    let mut citees: Vec<&str> = Vec::new();
    for (fichier, source) in SOURCES {
        for chaine in source.split('"').skip(1).step_by(2) {
            if cles_fr.contains_key(chaine) {
                assert!(CLES_OUTILS.contains(&chaine), "{fichier} cite {chaine}, absente de CLES_OUTILS");
                citees.push(chaine);
            }
        }
        assert!(
            source.chars().all(|c| (c as u32) < 0x2600 || matches!(c, '…' | '—' | '«' | '»')),
            "caractère hors du texte ordinaire dans {fichier}"
        );
    }
    for cle in CLES_OUTILS {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
        assert!(citees.contains(cle), "{cle} est dans CLES_OUTILS mais aucune page ne la cite");
    }
    assert_eq!(textes_outils().len(), CLES_OUTILS.len());
    // Clés employées par le Rust de ce module.
    for cle in [
        "qualite.page.appliquee",
        "qualite.page.forcee",
        "diagnostic.mode.allume_message",
        "diagnostic.mode.eteint_message",
        "diagnostic.rapport.fait",
        "mods.refus.confirmation",
        "mods.ecrit.active",
        "mods.ecrit.desactive",
        "mods.ecrit.prise_en_charge_allumee",
        "mods.ecrit.prise_en_charge_eteinte",
        "parametres.diagnostic.applique",
        "profils.config_introuvable",
    ] {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
}

#[test]
fn une_permission_par_commande() {
    let construction = include_str!("../../build.rs");
    let principal = include_str!("../main.rs");
    let capacite: serde_json::Value = serde_json::from_str(include_str!("../../capabilities/principale.json")).unwrap();
    let accordees: Vec<&str> = capacite["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    for commande in COMMANDES_OUTILS {
        assert!(construction.contains(&format!("\"{commande}\"")), "{commande} absente de build.rs");
        assert!(
            principal.contains(&format!("commandes_outils::{commande}")),
            "{commande} absente de generate_handler!"
        );
        let permission = format!("allow-{}", commande.replace('_', "-"));
        assert!(accordees.contains(&permission.as_str()), "{permission} non accordée");
    }
}

// ----- qualité selon le matériel ------------------------------------------------------------------------------

#[test]
fn qualite_proposee_puis_appliquee_au_profil() {
    let (installation, contexte) = installation("ui-outils-qualite");
    dans_la_langue(Langue::Francais, || {
        let vue = qualites_de(&contexte, &machine_moyenne()).unwrap();
        assert_eq!(vue.proposition.identifiant, Some("medium"));
        assert_eq!(vue.profils, [PROFIL]);
        assert_eq!(vue.profil.as_deref(), Some(PROFIL));

        // Au-dessus de la machine : refusé sans forçage, rien n'est écrit.
        let avant = profil_lu(&installation);
        let refus = appliquer_qualite_avec(&contexte, &machine_moyenne(), PROFIL, "ultra", false).unwrap_err();
        assert!(refus.contains("Moyenne"), "{refus}");
        assert_eq!(profil_lu(&installation), avant);
        assert!(appliquer_qualite_avec(&contexte, &machine_moyenne(), PROFIL, "epique", true).is_err());

        let message = appliquer_qualite_avec(&contexte, &machine_moyenne(), PROFIL, "medium", false).unwrap();
        assert!(message.contains("Moyenne") && message.contains(PROFIL), "{message}");
        let profil = profil_lu(&installation);
        assert!(profil.contains("\"LARP_UPSCALER_SCALE\": \"0.58\""), "{profil}");
        assert!(profil.contains("\"LARP_RESOLUTION\": \"1080p\""), "{profil}");
        assert!(profil.contains("\"LARP_TEXTURE_DETAIL\": \"full\""), "{profil}");

        // Forcée : appliquée, avec l'avertissement ; Ultra retire la définition (celle de l'écran).
        let message = appliquer_qualite_avec(&contexte, &machine_moyenne(), PROFIL, "ultra", true).unwrap();
        assert!(message.contains(&texte("qualite.page.forcee")), "{message}");
        let profil = profil_lu(&installation);
        assert!(!profil.contains("LARP_RESOLUTION"), "{profil}");
        assert!(profil.contains("\"LARP_UPSCALER_SCALE\": \"0.667\""), "{profil}");
    });
}

// ----- mode diagnostic, vérifications, rapport ----------------------------------------------------------------

#[test]
fn mode_diagnostic_eteint_par_defaut_puis_allume() {
    let (installation, contexte) = installation("ui-outils-diagnostic");
    let vue = mode_diagnostic(&contexte, None).unwrap();
    assert!(!vue.actif);
    assert!(vue.dossier.ends_with(r"journaux\diagnostic"), "{}", vue.dossier);
    let vue = mode_diagnostic(&contexte, Some(true)).unwrap();
    assert!(vue.actif && vue.message.is_some());
    assert!(fs::read_to_string(&installation.config).unwrap().contains("\"mode_diagnostic\": true"));
    let vue = mode_diagnostic(&contexte, Some(false)).unwrap();
    assert!(!vue.actif);
    assert!(!fs::read_to_string(&installation.config).unwrap().contains("mode_diagnostic"));
}

#[test]
fn verifications_du_cache_du_profil() {
    let (_installation, contexte) = installation("ui-outils-pc");
    let vue = verifier_pc(&contexte, None).unwrap();
    assert_eq!(vue.profil.as_deref(), Some(PROFIL));
    assert_eq!(vue.verifications.len(), 2);
    assert!(vue.verifications.iter().all(|v| ["ok", "avert", "info"].contains(&v.statut)));
}

#[test]
fn rapport_dans_le_dossier_choisi_jamais_dans_le_jeu() {
    let (installation, contexte) = installation("ui-outils-rapport");
    fs::create_dir_all(installation.journaux()).unwrap();
    fs::write(installation.journaux().join("jlvi.log"), "Démarrage par l'utilisateur Camille\n").unwrap();
    let destination = installation.dossier.join("bureau");
    fs::create_dir_all(&destination).unwrap();
    let assainisseur = Assainisseur::nouveau().avec_utilisateur("Camille");
    let vue = rapport(&contexte, &destination.display().to_string(), assainisseur.clone(), "machine").unwrap();
    assert!(Path::new(&vue.fichier).is_file());
    assert!(vue.message.contains(&vue.fichier));
    let octets = fs::read(&vue.fichier).unwrap();
    assert!(!String::from_utf8_lossy(&octets).contains("Camille"));
    // Dans le dossier du jeu ou dans le paquet : refus, rien n'est écrit.
    for interdit in [&installation.jeu, &installation.paquet] {
        let avant = fs::read_dir(interdit).unwrap().count();
        assert!(rapport(&contexte, &interdit.display().to_string(), assainisseur.clone(), "").is_err());
        assert_eq!(fs::read_dir(interdit).unwrap().count(), avant);
    }
    assert!(rapport(&contexte, "relatif", assainisseur, "").is_err());
}

#[test]
fn dossier_propose_pour_le_rapport() {
    let (installation, _contexte) = installation("ui-outils-propose");
    assert_eq!(dossier_propose(None), "");
    let base = installation.dossier.join("utilisateur");
    fs::create_dir_all(base.join("Documents")).unwrap();
    assert_eq!(dossier_propose(Some(&base)), base.join("Documents").display().to_string());
    fs::create_dir_all(base.join("Desktop")).unwrap();
    assert_eq!(dossier_propose(Some(&base)), base.join("Desktop").display().to_string());
}

// ----- mods ---------------------------------------------------------------------------------------------------

#[test]
fn mods_dossier_cree_vide_puis_activation_confirmee() {
    let (installation, contexte) = installation("ui-outils-mods");
    let vue = vue_mods(&contexte, None, None).unwrap();
    assert_eq!(vue.profil.as_deref(), Some(PROFIL));
    let liste = vue.liste.unwrap();
    assert!(liste.prise_en_charge && liste.mods.is_empty());
    let dossier = installation.racine.join("mods").join(PROFIL);
    assert!(dossier.is_dir());
    // Le faux paquet ne lit pas LARP_SCRIPT_HOOKS : la page le dira.
    assert!(!vue.couche_compatible);

    fs::write(dossier.join("hook.dll"), b"MZ").unwrap();
    // Sans confirmation de l'avertissement : refus.
    assert!(activer(&contexte, PROFIL, "hook.dll", true, false).is_err());
    let vue = activer(&contexte, PROFIL, "hook.dll", true, true).unwrap();
    assert!(vue.liste.as_ref().unwrap().mods[0].actif);
    assert!(vue.message.is_some());
    let vue = regler_mods(&contexte, PROFIL, false).unwrap();
    assert!(!vue.liste.unwrap().prise_en_charge);
    let vue = activer(&contexte, PROFIL, "hook.dll", false, false).unwrap();
    assert!(!vue.liste.unwrap().mods[0].actif);
    assert!(activer(&contexte, PROFIL, "..\\x.dll", true, true).is_err());
}

// ----- touches et préréglages de diagnostic -------------------------------------------------------------------

#[test]
fn schema_de_touches_et_variables_de_diagnostic() {
    let (installation, contexte) = installation("ui-outils-touches");
    fs::write(installation.paquet.join("bindings.ini"), "A = Shift, Enter\r\nB = R, Backspace\r\n").unwrap();
    let message = schema_touches(&contexte, PROFIL, "standard").unwrap();
    assert!(!message.is_empty());
    let touches = fs::read_to_string(installation.racine.join("touches").join(format!("{PROFIL}.ini"))).unwrap();
    assert!(touches.contains("A = Space, Enter"), "{touches}");
    assert!(touches.contains("SprintMode = hold"), "{touches}");
    assert!(schema_touches(&contexte, PROFIL, "autre").is_err());

    let message = variables_diagnostic(&contexte, PROFIL, "plantage_carte").unwrap();
    assert!(message.contains("LARP_D3D12_DRED"), "{message}");
    assert!(profil_lu(&installation).contains("\"LARP_D3D12_DRED\": \"1\""));
    assert!(variables_diagnostic(&contexte, PROFIL, "PATH").is_err());
}
