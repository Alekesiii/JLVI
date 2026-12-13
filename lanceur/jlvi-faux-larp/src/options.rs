//! Options du faux exe et dossier du faux jeu (FORMAT.md, par. 4 et 7).
//!
//! Le faux exe reçoit les mêmes arguments que la vraie couche. Ses propres réglages passent par des variables
//! d'environnement, qui n'appartiennent à aucune famille effacée par le lanceur (`LARP_*`, `VICTORY_*`,
//! `MINIVI_*`), ou par deux options qui ne peuvent pas venir d'un profil :
//!
//! | Réglage | Option | Variable | Défaut |
//! |---|---|---|---|
//! | scénario à rejouer | `--faux-scenario <fichier>` | `JLVI_FAUX_SCENARIO` | aucun : refus |
//! | facteur qui divise les délais | `--faux-vitesse <nombre>` | `JLVI_FAUX_VITESSE` | 1 |
//!
//! L'option l'emporte sur la variable. Les autres arguments restent ceux de la couche.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// Variable d'environnement du scénario à rejouer.
pub const VAR_SCENARIO: &str = "JLVI_FAUX_SCENARIO";
/// Variable d'environnement du facteur de vitesse.
pub const VAR_VITESSE: &str = "JLVI_FAUX_VITESSE";
/// Option du scénario à rejouer.
pub const OPTION_SCENARIO: &str = "--faux-scenario";
/// Option du facteur de vitesse.
pub const OPTION_VITESSE: &str = "--faux-vitesse";
/// Facteur de vitesse le plus petit accepté (rejeu 100 fois plus lent).
pub const VITESSE_MIN: f64 = 0.01;
/// Facteur de vitesse le plus grand accepté (rejeu un million de fois plus rapide).
pub const VITESSE_MAX: f64 = 1_000_000.0;

/// Sous-commandes de la couche dont l'argument suivant désigne le jeu.
const SOUS_COMMANDES_AVEC_JEU: &[&str] = &["run", "prepare-shaders", "translate"];

/// Réglages lus sur la ligne de commande et dans l'environnement.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub scenario: Option<PathBuf>,
    pub vitesse: f64,
    /// Arguments destinés à la couche, sans les options du faux exe.
    pub arguments_couche: Vec<OsString>,
}

/// Lit les options du faux exe. `env_scenario` et `env_vitesse` sont les valeurs des variables d'environnement.
pub fn analyser(
    arguments: impl IntoIterator<Item = OsString>,
    env_scenario: Option<OsString>,
    env_vitesse: Option<OsString>,
) -> Result<Options, String> {
    let mut scenario: Option<OsString> = None;
    let mut vitesse: Option<OsString> = None;
    let mut arguments_couche = Vec::new();
    let mut arguments = arguments.into_iter();

    while let Some(argument) = arguments.next() {
        let texte = argument.to_string_lossy();
        let (nom, valeur_collee) = match texte.split_once('=') {
            Some((nom, valeur)) => (nom.to_owned(), Some(OsString::from(valeur))),
            None => (texte.into_owned(), None),
        };
        let place = match nom.as_str() {
            OPTION_SCENARIO => &mut scenario,
            OPTION_VITESSE => &mut vitesse,
            _ => {
                arguments_couche.push(argument);
                continue;
            }
        };
        let valeur = valeur_collee
            .or_else(|| arguments.next())
            .ok_or_else(|| format!("il manque la valeur de l'option {nom}"))?;
        *place = Some(valeur);
    }

    let scenario = scenario
        .or(env_scenario)
        .filter(|valeur| !valeur.is_empty())
        .map(PathBuf::from);
    let vitesse = match vitesse.or(env_vitesse).filter(|valeur| !valeur.is_empty()) {
        Some(valeur) => lire_vitesse(&valeur.to_string_lossy())?,
        None => 1.0,
    };
    Ok(Options {
        scenario,
        vitesse,
        arguments_couche,
    })
}

/// Lit un facteur de vitesse : `1000`, `2.5` ou `2,5`, de [`VITESSE_MIN`] à [`VITESSE_MAX`].
pub fn lire_vitesse(texte: &str) -> Result<f64, String> {
    let valeur: f64 = texte.trim().replace(',', ".").parse().unwrap_or(f64::NAN);
    if (VITESSE_MIN..=VITESSE_MAX).contains(&valeur) {
        Ok(valeur)
    } else {
        Err(format!(
            "vitesse invalide « {texte} » : un nombre de 0,01 à 1 000 000 est attendu (par exemple 10 ou 2,5)"
        ))
    }
}

/// Dossier du faux jeu, trouvé comme pour la vraie couche : l'argument de jeu qui suit `run`, `prepare-shaders` ou
/// `translate` (l'exe du jeu ou son dossier), sinon la première ligne de `game-dir.txt` à côté de l'exe ou dans le
/// dossier parent (celui du paquet quand l'exe est dans `bin\`).
pub fn dossier_du_jeu(arguments_couche: &[OsString], exe: Option<&Path>) -> Option<PathBuf> {
    let position = arguments_couche.iter().position(|argument| {
        argument
            .to_str()
            .is_some_and(|texte| SOUS_COMMANDES_AVEC_JEU.contains(&texte))
    });
    if let Some(position) = position {
        let argument_de_jeu = arguments_couche[position + 1..]
            .iter()
            .find(|argument| !argument.to_string_lossy().starts_with('-'));
        if let Some(argument_de_jeu) = argument_de_jeu {
            return Some(jeu_depuis_argument(Path::new(argument_de_jeu)));
        }
    }
    let dossier_exe = exe?.parent()?;
    [Some(dossier_exe), dossier_exe.parent()]
        .into_iter()
        .flatten()
        .find_map(|dossier| lire_game_dir(&dossier.join("game-dir.txt")))
}

/// L'argument de jeu est l'exe du jeu (on garde son dossier) ou le dossier lui-même.
fn jeu_depuis_argument(argument: &Path) -> PathBuf {
    let est_un_exe = argument
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if argument.is_dir() || !(argument.is_file() || est_un_exe) {
        return argument.to_path_buf();
    }
    match argument.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// Première ligne de `game-dir.txt` (BOM accepté, espaces retirés), si elle n'est pas vide.
fn lire_game_dir(fichier: &Path) -> Option<PathBuf> {
    let contenu = fs::read_to_string(fichier).ok()?;
    let contenu = contenu.strip_prefix('\u{feff}').unwrap_or(&contenu);
    let ligne = contenu.lines().next()?.trim();
    (!ligne.is_empty()).then(|| PathBuf::from(ligne))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(liste: &[&str]) -> Vec<OsString> {
        liste.iter().map(OsString::from).collect()
    }

    #[test]
    fn options_et_variables() {
        let options = analyser(
            os(&[
                "run",
                "X:\\jeu\\game_scarlett_master.exe",
                "--faux-vitesse",
                "2,5",
                "--execute",
            ]),
            Some("depuis-env.txt".into()),
            Some("10".into()),
        )
        .unwrap();
        assert_eq!(options.scenario, Some(PathBuf::from("depuis-env.txt")));
        assert_eq!(options.vitesse, 2.5);
        assert_eq!(
            options.arguments_couche,
            os(&["run", "X:\\jeu\\game_scarlett_master.exe", "--execute"])
        );

        let options = analyser(os(&["--faux-scenario=a.txt"]), Some("b.txt".into()), None).unwrap();
        assert_eq!(options.scenario, Some(PathBuf::from("a.txt")));
        assert_eq!(options.vitesse, 1.0);
        assert!(options.arguments_couche.is_empty());

        assert_eq!(
            analyser(os(&[]), Some("".into()), Some("".into())).unwrap().scenario,
            None
        );
        assert!(
            analyser(os(&["--faux-scenario"]), None, None)
                .unwrap_err()
                .contains("il manque la valeur")
        );
        assert!(
            analyser(os(&[]), None, Some("vite".into()))
                .unwrap_err()
                .contains("vitesse invalide")
        );
    }

    #[test]
    fn vitesses() {
        assert_eq!(lire_vitesse("1000"), Ok(1000.0));
        assert_eq!(lire_vitesse(" 0,5 "), Ok(0.5));
        for mauvaise in ["0", "-2", "abc", "NaN", "inf", "1e9", "0,001"] {
            assert!(lire_vitesse(mauvaise).is_err(), "{mauvaise}");
        }
    }

    #[test]
    fn dossier_depuis_les_arguments() {
        let jeu = dossier_du_jeu(&os(&["run", "X:\\faux\\game_scarlett_master.exe", "--execute"]), None);
        assert_eq!(jeu, Some(PathBuf::from("X:\\faux")));
        let jeu = dossier_du_jeu(&os(&["prepare-shaders", "--pipelines", "X:\\faux-jeu"]), None);
        assert_eq!(jeu, Some(PathBuf::from("X:\\faux-jeu")));
        assert_eq!(dossier_du_jeu(&os(&["config"]), None), None);
    }

    #[test]
    fn dossier_depuis_game_dir_txt() {
        let paquet = std::env::temp_dir().join(format!("jlvi-faux-larp-u-paquet-{}", std::process::id()));
        let bin = paquet.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(paquet.join("game-dir.txt"), "\u{feff}  X:\\faux jeu  \r\nautre\r\n").unwrap();
        let jeu = dossier_du_jeu(&os(&["config"]), Some(&bin.join("larp.exe")));
        let _ = fs::remove_dir_all(&paquet);
        assert_eq!(jeu, Some(PathBuf::from("X:\\faux jeu")));
    }
}
