//! Choix de la langue du processus (jalon 213). Ce fichier est un processus de test à part, avec un seul test : le
//! choix vaut pour tout le processus, et les tests de la bibliothèque, eux, gardent le français.

use std::path::Path;

use jlvi_core::config::Config;
use jlvi_core::textes::{self, Langue};

#[test]
fn la_langue_choisie_vaut_pour_tout_le_processus() {
    // Français tant que rien n'est choisi.
    assert_eq!(textes::langue(), Langue::Francais);
    assert_eq!(textes::texte("app.titre"), "JLVI — lanceur");

    textes::choisir_langue(Langue::Anglais);
    assert_eq!(textes::langue(), Langue::Anglais);
    assert_eq!(textes::texte("app.titre"), "JLVI — launcher");
    assert_eq!(
        textes::texte_avec("cli.profil_inconnu", &[("profil", "X"), ("liste", "G7, H6")]),
        "Unknown profile: X. Registered profiles: G7, H6."
    );
    assert_eq!(
        textes::texte("aucune.cle_pareille"),
        "[missing text: aucune.cle_pareille]"
    );
    // Les refus et erreurs, avec leur raison, suivent aussi.
    let erreur = Config::depuis_texte(r#"{ "format": 1 }"#, Path::new(r"X:\JLVI\jlvi.json")).unwrap_err();
    assert_eq!(
        erreur.texte(),
        "The launcher settings are invalid (X:\\JLVI\\jlvi.json, the field racine is missing)."
    );
    // Dans un autre fil aussi : les commandes Tauri de la page tournent hors du fil principal.
    std::thread::spawn(|| assert_eq!(textes::texte("onglet.jouer"), "Play"))
        .join()
        .expect("le fil doit voir l'anglais");
    // Une langue donnée explicitement ne dépend pas du choix du processus.
    assert_eq!(textes::texte_dans(Langue::Francais, "onglet.jouer"), "Jouer");

    textes::choisir_langue(Langue::Francais);
    assert_eq!(textes::texte("onglet.jouer"), "Jouer");
}
