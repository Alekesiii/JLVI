//! Tests des commandes de la page Dépendances, sur l'installation temporaire de `jlvi-cli` (`jlvi-cli\tests\commun`) :
//! faux jeu, faux paquet et racine dans `%TEMP%`. Rien n'est lancé ni téléchargé, et rien n'est écrit.

use std::fs;

use jlvi_core::config::Config;
use jlvi_core::dependances::Etat;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::{self, EtatPc};
use jlvi_core::profils::Profil;
use jlvi_core::textes::existe;

use super::*;
use crate::commun_essais as commun;

use commun::{Installation, PROFIL, ReglagesProfil, etat_arborescence};

/// Source de la page, relue pour contrôler ses clés.
const PAGE: &str = include_str!("../../../ui/src/pages/dependances.ts");
/// Textes de `fr.json`, pour reconnaître une clé citée par la page.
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

#[test]
fn chaque_cle_existe_dans_fr_json() {
    for cle in CLES_DEPENDANCES
        .iter()
        .chain(&["dependances.webview", "dependances.webview_inconnu"])
    {
        assert!(existe(cle), "{cle} absente de fr.json");
    }
    let textes = textes_dependances();
    assert_eq!(textes.len(), CLES_DEPENDANCES.len());
    assert_eq!(textes["onglet.dependances"], "Dépendances");
}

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
    for cle in &citees {
        assert!(
            CLES_DEPENDANCES.contains(cle),
            "dependances.ts cite {cle}, absente de CLES_DEPENDANCES"
        );
    }
    for cle in CLES_DEPENDANCES {
        assert!(
            citees.contains(cle),
            "{cle} est dans CLES_DEPENDANCES mais la page ne la cite pas"
        );
    }
    // Aucun emoji dans la page, et aucune exécution : la page ne lance rien, elle copie seulement la commande.
    assert!(
        PAGE.chars()
            .all(|c| (c as u32) < 0x2600 || matches!(c, '…' | '—' | '«' | '»' | '’')),
        "caractère hors du texte ordinaire"
    );
    for interdit in [
        "innerHTML",
        "eval(",
        "new Function",
        "fetch(",
        concat!("XMLHttp", "Request"),
        concat!("Web", "Socket"),
    ] {
        assert!(!PAGE.contains(interdit), "{interdit} dans dependances.ts");
    }
}

#[test]
fn phrase_de_webview() {
    assert_eq!(
        phrase_webview(Some(" 158.0.4370.61 ".to_owned())),
        texte_avec("dependances.webview", &[("version", "158.0.4370.61")])
    );
    assert_eq!(
        phrase_webview(Some(String::new())),
        texte("dependances.webview_inconnu")
    );
    assert_eq!(phrase_webview(None), texte("dependances.webview_inconnu"));
}

#[test]
fn profil_examine_sans_rien_ecrire() {
    let installation = Installation::nouvelle("dependances");
    let mut reglages = ReglagesProfil::scenario("01-demarrage-normal.txt");
    reglages.variables = vec![("LARP_UPSCALER".to_owned(), "dlss".to_owned())];
    installation.ecrire_profil(&reglages);
    // Le script du paquet : la commande le reprend, avec le dossier de l'exe.
    let scripts = installation.paquet.join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(
        scripts.join("get-runtimes.ps1"),
        "param(\n  [string]$Destination = '.',\n  [ValidateSet('D3D12', 'DLSS', 'FSR')]\n  [string[]]$Components\n)\n",
    )
    .unwrap();
    let avant_paquet = etat_arborescence(&installation.paquet);
    let avant_racine = etat_arborescence(&installation.racine);

    let vue = dependances_de(&contexte(&installation), None, "moteur".to_owned()).unwrap();
    assert_eq!(vue.profils, [PROFIL]);
    assert_eq!(vue.profil.as_deref(), Some(PROFIL));
    assert_eq!(vue.webview, "moteur");
    let examen = vue.examen.expect("examen du paquet");
    let dlss = examen.composants.iter().find(|c| c.id == "dlss").unwrap();
    assert!(dlss.demande);
    assert_eq!(dlss.etat, Etat::Absent);
    assert!(examen.a_completer >= 1);
    let commande = examen.commande_necessaire.expect("commande pour DLSS");
    assert!(commande.ends_with(" -Components DLSS"), "{commande}");
    assert!(
        commande.contains(&installation.paquet.join("bin").display().to_string()),
        "{commande}"
    );

    // Le même profil demandé par son nom, en minuscules.
    let vue = dependances_de(
        &contexte(&installation),
        Some(&PROFIL.to_ascii_lowercase()),
        String::new(),
    )
    .unwrap();
    assert_eq!(vue.profil.as_deref(), Some(PROFIL));

    // Rien n'a été écrit, ni dans le paquet, ni dans la racine.
    assert_eq!(etat_arborescence(&installation.paquet), avant_paquet);
    assert_eq!(etat_arborescence(&installation.racine), avant_racine);
}

#[test]
fn profil_inconnu_refuse_et_racine_sans_profil() {
    let installation = Installation::nouvelle("dependances-vide");
    let vue = dependances_de(&contexte(&installation), None, String::new()).unwrap();
    assert!(vue.profils.is_empty());
    assert_eq!(vue.profil, None);
    assert_eq!(vue.examen, None);
    let erreur = dependances_de(&contexte(&installation), Some("ABSENT"), String::new()).unwrap_err();
    assert!(erreur.contains("ABSENT"), "{erreur}");
    let erreur = dependances_de(&contexte(&installation), Some("--config"), String::new()).unwrap_err();
    assert!(!erreur.is_empty());
}
