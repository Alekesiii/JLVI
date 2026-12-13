//! Tests des commandes de la page Touches, dans l'installation temporaire de `jlvi-cli` (`jlvi-cli\tests\commun`) :
//! chemins et noms inventés, jamais les réglages de l'utilisateur, aucun jeu lancé.

use std::fs;
use std::path::PathBuf;

use super::*;
use jlvi_core::config::Config;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::EtatPc;
use jlvi_core::textes::existe;

use crate::commun_essais as commun;

use commun::{Installation, PROFIL, ReglagesProfil};

/// Source de la page, relue pour contrôler ses clés.
const PAGE: &str = include_str!("../../../ui/src/pages/touches.ts");
/// Textes de `fr.json`, pour reconnaître une clé citée par la page.
const FR_JSON: &str = include_str!("../../../jlvi-core/textes/fr.json");

const PAQUET_BINDINGS: &str = "# paquet\r\nMoveUp = W\r\nHeadlights = H\r\nA = Shift, Enter\r\nSensitivity = 0.135\r\n";

fn relever_sans_processus(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let mut etat = gardes::relever(profil, config, empreintes);
    etat.processus = Some(Vec::new());
    etat
}

fn installation(nom: &str) -> (Installation, Contexte) {
    let installation = Installation::nouvelle(nom);
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    fs::write(installation.paquet.join("bindings.ini"), PAQUET_BINDINGS).unwrap();
    let contexte = Contexte {
        config: Some(installation.config.clone()),
        relever: relever_sans_processus,
        verrou_partie: installation.verrou.clone(),
    };
    (installation, contexte)
}

fn fichier(installation: &Installation) -> PathBuf {
    installation.racine.join("touches").join(format!("{PROFIL}.ini"))
}

fn action<'a>(vue: &'a TouchesVue, cle: &str) -> &'a ActionVue {
    vue.groupes
        .iter()
        .flat_map(|g| &g.actions)
        .find(|a| a.cle == cle)
        .unwrap_or_else(|| panic!("action {cle}"))
}

fn reglage<'a>(vue: &'a TouchesVue, cle: &str) -> &'a ReglageVue {
    vue.groupes
        .iter()
        .flat_map(|g| &g.reglages)
        .find(|r| r.cle == cle)
        .unwrap_or_else(|| panic!("réglage {cle}"))
}

#[test]
fn lecture_groupes_valeurs_du_paquet_et_noms() {
    let (installation, contexte) = installation("ui-touches-lire");
    let vue = lire(&contexte, None, None).unwrap();
    assert_eq!(vue.profil.as_deref(), Some(PROFIL));
    assert_eq!(vue.profils, [PROFIL]);
    assert!(!vue.personnalise);
    assert!(
        vue.fichier.contains(&fichier(&installation).display().to_string()),
        "{}",
        vue.fichier
    );
    assert!(vue.base.contains("bindings.ini du paquet"), "{}", vue.base);
    let ids: Vec<&str> = vue.groupes.iter().map(|g| g.id).collect();
    assert_eq!(ids, ["a_pied", "vehicule", "avion", "camera", "menus", "souris"]);
    let compte: usize = vue.groupes.iter().map(|g| g.actions.len()).sum();
    assert_eq!(compte, touches::ACTIONS.len());
    let a = action(&vue, "A");
    assert_eq!(a.valeur, "Shift, Enter");
    assert_eq!(a.paquet, "Paquet\u{a0}: Shift, Enter");
    assert!(!a.modifiee && !a.une_seule);
    assert!(action(&vue, "Headlights").une_seule);
    let tir = action(&vue, "RT");
    assert!(tir.touches.is_empty(), "absente du paquet de test : aucune touche");
    let sensibilite = reglage(&vue, "Sensitivity");
    assert_eq!(
        (
            sensibilite.genre,
            sensibilite.valeur.as_str(),
            sensibilite.valeur_affichee.as_str()
        ),
        ("nombre", "0.135", "0,135")
    );
    assert_eq!((sensibilite.min, sensibilite.max), (Some(0.02), Some(0.5)));
    assert_eq!(reglage(&vue, "InvertY").valeur_affichee, "Désactivé");
    assert_eq!(reglage(&vue, "Prompts").choix.len(), 4);
    assert!(vue.noms.iter().any(|n| n.touche == 0x20 && n.nom == "Space"));
    assert!(vue.noms.iter().any(|n| n.touche == b'Z' && n.nom == "Z"));
    assert!(vue.conflits.is_empty() && vue.problemes.is_empty());
    assert!(!vue.partie_en_cours);
    assert!(lire(&contexte, None, Some(PROFIL)).unwrap().partie_en_cours);
}

#[test]
fn ecritures_puis_relecture() {
    let (installation, contexte) = installation("ui-touches-ecrire");
    let paquet = fs::read(installation.paquet.join("bindings.ini")).unwrap();
    let vue = ecrire(
        &contexte,
        PROFIL,
        &Changement::Poser {
            cle: "Headlights".to_owned(),
            valeur: "Mouse4".to_owned(),
        },
        None,
    )
    .unwrap();
    assert!(vue.personnalise);
    let message = vue.message.clone().unwrap();
    assert!(
        message.contains("Phares (Headlights) = Mouse4.") && message.contains("prochaine partie"),
        "{message}"
    );
    let phares = action(&vue, "Headlights");
    assert!(phares.modifiee);
    assert_eq!(phares.touches[0].precision.as_deref(), Some("bouton latéral arrière"));
    assert_eq!(
        fs::read(installation.paquet.join("bindings.ini")).unwrap(),
        paquet,
        "paquet intact"
    );

    // Conflit : Y sur la touche de A.
    let vue = ecrire(
        &contexte,
        PROFIL,
        &Changement::Poser {
            cle: "Y".to_owned(),
            valeur: "Enter".to_owned(),
        },
        None,
    )
    .unwrap();
    assert_eq!(vue.conflits.len(), 1, "{:?}", vue.conflits);
    assert!(action(&vue, "Y").touches[0].conflit);

    // Valeurs refusées : rien ne change.
    let avant = fs::read(fichier(&installation)).unwrap();
    for (cle, valeur) in [
        ("Y", "Truc"),
        ("Headlights", "H, J"),
        ("Sensitivity", "2"),
        ("Inconnue", "W"),
    ] {
        let changement = Changement::Poser {
            cle: cle.to_owned(),
            valeur: valeur.to_owned(),
        };
        assert!(ecrire(&contexte, PROFIL, &changement, None).is_err(), "{cle}");
    }
    assert_eq!(fs::read(fichier(&installation)).unwrap(), avant);

    // Valeur du paquet pour une action, puis tout comme le paquet.
    let vue = ecrire(&contexte, PROFIL, &Changement::Defaut { cle: "Y".to_owned() }, None).unwrap();
    assert!(vue.conflits.is_empty());
    ecrire(&contexte, PROFIL, &Changement::ToutDefaut, None).unwrap();
    assert_eq!(fs::read_to_string(fichier(&installation)).unwrap(), PAQUET_BINDINGS);
}

#[test]
fn import_invalide_refuse_et_export_dans_la_racine() {
    let (installation, contexte) = installation("ui-touches-import");
    let invalide = Changement::Importer {
        contenu: "MoveUp = W\nA = Truc\n".to_owned(),
    };
    let erreur = ecrire(&contexte, PROFIL, &invalide, None).unwrap_err();
    assert!(erreur.contains("Rien n'est écrit"), "{erreur}");
    assert!(!fichier(&installation).exists());
    let export = exporter(&contexte, PROFIL).unwrap();
    assert!(
        PathBuf::from(&export.fichier).starts_with(installation.racine.join("touches").join("exports")),
        "{}",
        export.fichier
    );
    assert_eq!(export.texte, PAQUET_BINDINGS);
    assert!(export.message.contains(&export.fichier));
}

/// La lecture des lettres est montrée en tête (jamais dans un groupe) ; un mode par position grise « Adapter » ; ajouter et
/// retirer une touche partent du fichier sur le disque ; « qwerty » remet les lettres échangées.
#[test]
fn disposition_et_touches_lues_sur_le_disque() {
    let (installation, contexte) = installation("touches-disposition");
    let vue = lire(&contexte, Some(PROFIL), None).unwrap();
    let disposition = vue.disposition.clone().expect("disposition");
    assert_eq!(
        (
            disposition.effective.as_str(),
            disposition.adapter_possible,
            disposition.adaptee
        ),
        ("auto", true, None)
    );
    assert_eq!(disposition.choix.len(), 4);
    assert!(
        vue.groupes
            .iter()
            .flat_map(|g| &g.reglages)
            .all(|r| r.cle != "KeyboardLayout")
    );
    let vue = ecrire(&contexte, PROFIL, &Changement::Adapter(Disposition::Azerty), None).unwrap();
    assert_eq!(vue.disposition.clone().unwrap().adaptee, Some("azerty"));
    assert_eq!(action(&vue, "MoveUp").valeur, "Z");
    // Le jeu réécrit le fichier (F10) : la page ajoute une touche à ce qui est sur le disque.
    let texte = fs::read_to_string(fichier(&installation))
        .unwrap()
        .replace("MoveUp = Z", "MoveUp = Up");
    fs::write(fichier(&installation), texte).unwrap();
    let vue = ecrire(
        &contexte,
        PROFIL,
        &changement_demande("MoveUp", "Z", Some("ajouter")).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(action(&vue, "MoveUp").valeur, "Up, Z");
    let vue = ecrire(
        &contexte,
        PROFIL,
        &changement_demande("MoveUp", "Up", Some("retirer")).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(action(&vue, "MoveUp").valeur, "Z");
    assert!(changement_demande("MoveUp", "Z", Some("echanger")).is_err());
    // Par position : les lettres sont remises, « Adapter » n'a plus de sens.
    let vue = ecrire(
        &contexte,
        PROFIL,
        &changement_demande("KeyboardLayout", "physical", None).unwrap(),
        None,
    )
    .unwrap();
    let disposition = vue.disposition.clone().unwrap();
    assert_eq!(
        (
            disposition.effective.as_str(),
            disposition.adapter_possible,
            disposition.adaptee
        ),
        ("physical", false, None)
    );
    assert_eq!(action(&vue, "MoveUp").valeur, "W");
    assert!(ecrire(&contexte, PROFIL, &Changement::Adapter(Disposition::Azerty), None).is_err());
}

#[test]
fn texte_recu_borne() {
    assert!(texte_recu("MoveUp").is_ok());
    assert!(texte_recu(&"x".repeat(LONGUEUR_TEXTE_MAX + 1)).is_err());
    assert!(texte_recu("Move\nUp").is_err());
}

/// Chaque clé citée par `ui\src\pages\touches.ts` est dans [`CLES_TOUCHES`], et chacune de [`CLES_TOUCHES`] y est
/// citée et existe dans `fr.json`.
#[test]
fn cles_de_la_page_declarees() {
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    let cles_fr = fr.as_object().unwrap();
    let citees: Vec<&str> = PAGE
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|chaine| cles_fr.contains_key(*chaine))
        .collect();
    assert!(
        citees.len() >= 30,
        "trop peu de clés trouvées dans la page : {}",
        citees.len()
    );
    for cle in &citees {
        assert!(
            CLES_TOUCHES.contains(cle),
            "touches.ts cite {cle}, absente de CLES_TOUCHES"
        );
    }
    for cle in CLES_TOUCHES {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
        assert!(
            citees.contains(cle),
            "{cle} est dans CLES_TOUCHES mais la page ne la cite pas"
        );
    }
    assert!(
        PAGE.chars()
            .all(|c| (c as u32) < 0x2600 || matches!(c, '…' | '—' | '«' | '»')),
        "caractère hors du texte ordinaire"
    );
    assert_eq!(textes_touches().len(), CLES_TOUCHES.len());
}
