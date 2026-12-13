//! `jlvi-faux-larp.exe` : faux exe de la couche, pour les tests du lanceur JLVI (voir la bibliothèque).
//!
//! Utilisation : `jlvi-faux-larp [--faux-scenario <fichier>] [--faux-vitesse <nombre>] [arguments de la couche]`,
//! ou les variables `JLVI_FAUX_SCENARIO` et `JLVI_FAUX_VITESSE`. Code de sortie : celui du scénario, ou 1 si le
//! scénario manque ou est refusé (message sur la sortie d'erreur).

use std::io;
use std::process;

use jlvi_faux_larp::options::{self, OPTION_SCENARIO, VAR_SCENARIO, VAR_VITESSE};
use jlvi_faux_larp::{Reglages, ecrire_ligne, rejouer, scenario};

/// Code de sortie quand le scénario manque ou est refusé (FORMAT.md, par. 7).
const CODE_REFUS: i32 = 1;

fn refuser(lignes: &[String]) -> ! {
    let mut erreur = io::stderr().lock();
    for ligne in lignes {
        ecrire_ligne(&mut erreur, ligne);
    }
    process::exit(CODE_REFUS);
}

fn main() {
    let options = options::analyser(
        std::env::args_os().skip(1),
        std::env::var_os(VAR_SCENARIO),
        std::env::var_os(VAR_VITESSE),
    )
    .unwrap_or_else(|message| refuser(&[format!("jlvi-faux-larp: {message}")]));

    let Some(chemin) = options.scenario else {
        refuser(&[format!(
            "jlvi-faux-larp: aucun scénario : donne {OPTION_SCENARIO} <fichier> ou la variable {VAR_SCENARIO}"
        )]);
    };
    let scenario = scenario::lire_fichier(&chemin).unwrap_or_else(|problemes| {
        let mut lignes = vec![format!(
            "jlvi-faux-larp: scénario refusé ({}) : {} problème(s)",
            chemin.display(),
            problemes.len()
        )];
        lignes.extend(problemes.into_iter().map(|probleme| format!("  {probleme}")));
        refuser(&lignes)
    });

    let reglages = Reglages {
        vitesse: options.vitesse,
        dossier_jeu: options::dossier_du_jeu(&options.arguments_couche, std::env::current_exe().ok().as_deref()),
    };
    let code = rejouer(&scenario, &reglages, &mut io::stdout().lock(), &mut io::stderr().lock());
    // Le code est rendu tel quel sur 32 bits (FORMAT.md, par. 5) : 0xC0000005 reste 0xC0000005.
    process::exit(code as i32);
}
