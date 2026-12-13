//! Mise en forme des nombres affichés, selon la langue des textes (jalon 213).
//!
//! Une seule règle pour tout le lanceur : le code écrit d'abord le nombre au format machine (`2465.5`, `-0.25`,
//! `83521`), puis [`nombre`] le met en forme dans la langue choisie ([`textes::langue`]) :
//!
//! | Langue | Séparateur décimal | Séparateur des milliers | Exemple |
//! |---|---|---|---|
//! | français | virgule | espace insécable | « 2 465,5 » |
//! | anglais | point | virgule | « 2,465.5 » |
//!
//! Le nombre de décimales, l'arrondi et le signe restent l'affaire de l'appelant, qui les fixe dans le texte machine.
//! Seul l'affichage passe par ici : ce que relisent des outils garde le format machine, quelle que soit la langue
//! (`parties.csv` et le JSON de `play-summary.py` dans [`crate::bilan`], `shaders-chauds.json`, `empreintes.json`).

use std::fmt::Display;

use crate::textes::{self, Langue};

/// Séparateur décimal et séparateur des milliers de la langue.
pub fn separateurs(langue: Langue) -> (char, char) {
    match langue {
        Langue::Francais => (',', '\u{a0}'),
        Langue::Anglais => ('.', ','),
    }
}

/// Séparateur décimal de la langue des textes : `,` en français, `.` en anglais.
pub fn separateur_decimal() -> char {
    separateurs(textes::langue()).0
}

/// Nombre écrit au format machine (`-1234.5`), mis en forme dans la langue des textes : « -1 234,5 » ou « -1,234.5 ».
pub fn nombre(machine: &str) -> String {
    nombre_dans(textes::langue(), machine)
}

/// Comme [`nombre`], dans la langue donnée. Une forme inattendue (`inf`, `nan`, `1e-05`) garde ses chiffres : seul
/// son point décimal change.
pub fn nombre_dans(langue: Langue, machine: &str) -> String {
    let (decimale, milliers) = separateurs(langue);
    let (signe, absolu) = machine.strip_prefix('-').map_or(("", machine), |reste| ("-", reste));
    let (entiere, fraction) = match absolu.split_once('.') {
        Some((entiere, fraction)) => (entiere, Some(fraction)),
        None => (absolu, None),
    };
    let chiffres = |texte: &str| texte.bytes().all(|octet| octet.is_ascii_digit());
    if entiere.is_empty() || !chiffres(entiere) || fraction.is_some_and(|fraction| !chiffres(fraction)) {
        return machine.replace('.', &decimale.to_string());
    }
    let mut sortie = String::with_capacity(machine.len() + entiere.len() / 3 * 2);
    sortie.push_str(signe);
    for (rang, chiffre) in entiere.chars().enumerate() {
        if rang > 0 && (entiere.len() - rang).is_multiple_of(3) {
            sortie.push(milliers);
        }
        sortie.push(chiffre);
    }
    if let Some(fraction) = fraction {
        sortie.push(decimale);
        sortie.push_str(fraction);
    }
    sortie
}

/// Entier mis en forme dans la langue des textes : 83521 donne « 83 521 » ou « 83,521 ».
pub fn entier(n: impl Display) -> String {
    nombre(&n.to_string())
}

/// Comme [`entier`], dans la langue donnée.
pub fn entier_dans(langue: Langue, n: impl Display) -> String {
    nombre_dans(langue, &n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NB: char = '\u{a0}';

    #[test]
    fn francais_virgule_et_espace_insecable() {
        let fr = |machine| nombre_dans(Langue::Francais, machine);
        assert_eq!(fr("29.92"), "29,92");
        assert_eq!(fr("2465"), format!("2{NB}465"));
        assert_eq!(fr("1234567.25"), format!("1{NB}234{NB}567,25"));
        assert_eq!(fr("-1800.5"), format!("-1{NB}800,5"));
        assert_eq!(fr("999"), "999");
        assert_eq!(fr("0.58"), "0,58");
        assert_eq!(fr("25.0"), "25,0");
        assert_eq!(entier_dans(Langue::Francais, 83_521_u64), format!("83{NB}521"));
        assert_eq!(entier_dans(Langue::Francais, -2671_i64), format!("-2{NB}671"));
    }

    #[test]
    fn anglais_point_et_virgule() {
        let en = |machine| nombre_dans(Langue::Anglais, machine);
        assert_eq!(en("29.92"), "29.92");
        assert_eq!(en("2465"), "2,465");
        assert_eq!(en("1234567.25"), "1,234,567.25");
        assert_eq!(en("-1800.5"), "-1,800.5");
        assert_eq!(en("999"), "999");
        assert_eq!(entier_dans(Langue::Anglais, 83_521_usize), "83,521");
        assert_eq!(entier_dans(Langue::Anglais, u64::MAX), "18,446,744,073,709,551,615");
    }

    #[test]
    fn formes_inattendues_gardees() {
        for langue in Langue::TOUTES {
            let decimale = separateurs(langue).0;
            assert_eq!(nombre_dans(langue, "inf"), "inf");
            assert_eq!(nombre_dans(langue, "-inf"), "-inf");
            assert_eq!(nombre_dans(langue, "nan"), "nan");
            assert_eq!(nombre_dans(langue, "1e-05"), "1e-05");
            assert_eq!(nombre_dans(langue, "1.5e-05"), format!("1{decimale}5e-05"));
            assert_eq!(nombre_dans(langue, ""), "");
            assert_eq!(nombre_dans(langue, "-"), "-");
            assert_eq!(nombre_dans(langue, ".5"), format!("{decimale}5"));
        }
    }

    /// Sans choix de langue, les tests parlent français ; [`textes::dans_la_langue`] passe le fil en anglais.
    #[test]
    fn suit_la_langue_des_textes() {
        assert_eq!(nombre("2465.5"), format!("2{NB}465,5"));
        assert_eq!(separateur_decimal(), ',');
        textes::dans_la_langue(Langue::Anglais, || {
            assert_eq!(nombre("2465.5"), "2,465.5");
            assert_eq!(entier(2465), "2,465");
            assert_eq!(separateur_decimal(), '.');
        });
        assert_eq!(entier(2465), format!("2{NB}465"));
    }
}
