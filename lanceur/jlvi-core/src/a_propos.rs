//! Écran À propos : version, identifiant de construction, licence et crédits, tirés des fichiers du dépôt à la
//! compilation (rien n'est lu sur le disque à l'exécution).
//!
//! - la licence : l'identifiant SPDX du paquet (`license` de `Cargo.toml`) et le texte complet de `LICENSE` ;
//! - les crédits : la section des crédits du README de la langue des textes, en texte simple (sans mise en forme
//!   Markdown) : « Credits and license » de `README.md` en anglais, « Crédits et licence » de sa traduction
//!   `README.fr.md` en français (jalon 213).

use crate::textes::{self, Langue};
use crate::{IDENTIFIANT_VERSION, VERSION};

/// Identifiant SPDX de la licence (`GPL-3.0-or-later`).
pub const LICENCE_SPDX: &str = env!("CARGO_PKG_LICENSE");
/// Texte complet de la licence (`LICENSE` du dépôt).
pub const TEXTE_LICENCE: &str = include_str!("../../LICENSE");
/// `README.md` du dépôt, en anglais (la référence), d'où viennent les crédits en anglais.
const LISEZMOI_EN: &str = include_str!("../../README.md");
/// Titre de la section des crédits dans `README.md`.
const TITRE_CREDITS_EN: &str = "## Credits and license";
/// `README.fr.md` du dépôt (traduction française de `README.md`), d'où viennent les crédits en français.
const LISEZMOI: &str = include_str!("../../README.fr.md");
/// Titre de la section des crédits dans `README.fr.md`.
const TITRE_CREDITS: &str = "## Crédits et licence";

/// Version du lanceur (`0.1.0`).
pub fn version() -> &'static str {
    VERSION
}

/// Identifiant d'une version publiée (`v0.2.0-2026-12-20`), `None` pour une construction de développement.
pub fn identifiant_construction() -> Option<&'static str> {
    IDENTIFIANT_VERSION
        .map(str::trim)
        .filter(|identifiant| !identifiant.is_empty())
}

/// Les crédits : les paragraphes et les puces de la section des crédits du README de la langue des textes
/// (`README.md` en anglais, `README.fr.md` en français), en texte simple.
pub fn credits() -> Vec<String> {
    match textes::langue() {
        Langue::Anglais => credits_de(LISEZMOI_EN, TITRE_CREDITS_EN),
        Langue::Francais => credits_de(LISEZMOI, TITRE_CREDITS),
    }
}

fn credits_de(lisezmoi: &str, titre: &str) -> Vec<String> {
    let Some(debut) = lisezmoi.find(titre) else {
        return Vec::new();
    };
    let section = &lisezmoi[debut + titre.len()..];
    let section = section.find("\n## ").map_or(section, |fin| &section[..fin]);
    // Un paragraphe peut tenir sur plusieurs lignes : elles sont réunies ; une puce commence un nouvel élément.
    let mut elements: Vec<String> = Vec::new();
    let mut courant = String::new();
    for ligne in section.lines().map(str::trim) {
        let nouvelle_puce = ligne.starts_with("- ");
        if ligne.is_empty() || nouvelle_puce {
            if !courant.is_empty() {
                elements.push(std::mem::take(&mut courant));
            }
            if ligne.is_empty() {
                continue;
            }
        }
        if !courant.is_empty() {
            courant.push(' ');
        }
        courant.push_str(&texte_simple(ligne));
    }
    if !courant.is_empty() {
        elements.push(courant);
    }
    elements
}

/// Retire la mise en forme Markdown d'une ligne : gras, code, liens (`[texte](cible)` devient `texte`).
fn texte_simple(ligne: &str) -> String {
    let sans_marques = ligne.replace("**", "").replace('`', "");
    let mut sortie = String::with_capacity(sans_marques.len());
    let mut reste = sans_marques.as_str();
    while let Some(ouvrant) = reste.find('[') {
        let Some(fermant) = reste[ouvrant..].find("](").map(|k| ouvrant + k) else {
            break;
        };
        let Some(fin_lien) = reste[fermant..].find(')').map(|k| fermant + k) else {
            break;
        };
        sortie.push_str(&reste[..ouvrant]);
        sortie.push_str(&reste[ouvrant + 1..fermant]);
        reste = &reste[fin_lien + 1..];
    }
    sortie.push_str(reste);
    sortie
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn licence_du_depot() {
        assert_eq!(LICENCE_SPDX, "GPL-3.0-or-later");
        assert!(TEXTE_LICENCE.contains("GNU GENERAL PUBLIC LICENSE"));
        assert!(TEXTE_LICENCE.contains("Version 3"));
        assert_eq!(version(), VERSION);
        if let Some(identifiant) = identifiant_construction() {
            assert!(!identifiant.is_empty());
        }
    }

    /// Les crédits viennent du README de la langue des textes : `README.fr.md` en français, `README.md` en anglais.
    #[test]
    fn credits_tires_du_lisezmoi() {
        for (langue, merci) in [(Langue::Francais, "Merci"), (Langue::Anglais, "Thanks")] {
            let credits = textes::dans_la_langue(langue, credits);
            assert!(credits.len() >= 3, "{langue:?} : {credits:?}");
            let tout = credits.join("\n");
            assert!(tout.contains(merci), "{langue:?} : {tout}");
            for projet in ["vodka", "larp", "MiniXS"] {
                assert!(tout.contains(projet), "crédit absent ({langue:?}) : {projet}\n{tout}");
            }
            assert!(
                !tout.contains("**") && !tout.contains('`') && !tout.contains("]("),
                "{tout}"
            );
            assert!(!tout.contains("## "), "{tout}");
        }
    }

    #[test]
    fn mise_en_forme_retiree() {
        let lisezmoi = "# Titre\n\n## Crédits et licence\n\nJLVI est sous **GPL** : voir [LICENSE](LICENSE). Suite\n\
                        du paragraphe.\n\n- **vodka**, par `x` :\n  la base.\n- larp\n\n## Contribuer\n\nautre\n";
        assert_eq!(
            credits_de(lisezmoi, TITRE_CREDITS),
            [
                "JLVI est sous GPL : voir LICENSE. Suite du paragraphe.",
                "- vodka, par x : la base.",
                "- larp",
            ]
        );
        assert!(credits_de("sans section", TITRE_CREDITS).is_empty());
        assert!(credits_de(lisezmoi, TITRE_CREDITS_EN).is_empty());
    }
}
