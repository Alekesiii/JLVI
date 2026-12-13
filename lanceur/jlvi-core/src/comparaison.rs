//! Comparaison de deux profils d'après l'historique des parties (`parties.csv`), pour la page Bilans.
//!
//! Règle de calcul ([`comparer`]) :
//! - une partie compte pour un profil si sa colonne `profil` (sinon le début du nom de son journal) est ce profil,
//!   casse ignorée, et si elle a des vraies images/s (`real_fps`) ;
//! - elle est **écartée** si ses shaders n'étaient pas prêts (`shaders_prets` = `non`) : elle compte de la
//!   compilation, pas le jeu. Une valeur inconnue (colonne absente, contrôle désactivé) est gardée, comme les moyennes
//!   de la page Bilans ;
//! - avec un préréglage choisi, seules les parties de ce préréglage (colonne `prereglage`) comptent ;
//! - pour chaque profil : nombre de parties comptées, nombre de parties écartées, moyenne des vraies images/s et
//!   moyenne de la tenue des 30 i/s (`hold30_pct`, part des blocs de 5 s à 29,5 i/s ou plus) ;
//! - l'écart est la moyenne de B moins celle de A, et son pourcentage se rapporte au profil derrière ; sous
//!   [`ECART_NUL`] i/s, c'est une égalité ;
//! - moins de [`PARTIES_MIN`] parties comptées d'un côté : trop peu pour conclure, et le verdict le dit.
//!
//! `parties.csv` est lu au format du module `csv` de Python ([`enregistrements_csv`], le même que la page Bilans),
//! borné par [`crate::historique::lire_borne`]. Ses colonnes se lisent par leur nom : un en-tête ancien convient.

use crate::bilan;
use crate::historique::enregistrements_csv;
use crate::journal;
use crate::textes::texte_avec;

/// Parties comptées en dessous desquelles un profil ne permet pas de conclure.
pub const PARTIES_MIN: usize = 2;
/// Écart (en vraies images/s) en dessous duquel deux moyennes sont égales : moins que le centième affiché.
pub const ECART_NUL: f64 = 0.005;

/// Une ligne utile de `parties.csv`.
#[derive(Debug, Clone, PartialEq)]
pub struct PartieHistorique {
    pub profil: String,
    /// Identifiant du préréglage (`leger`, `net`…), vide s'il est inconnu.
    pub prereglage: String,
    pub vraies_ips: Option<f64>,
    /// Part des blocs à 29,5 i/s ou plus, en %.
    pub tenue_pct: Option<f64>,
    /// `None` : inconnu.
    pub shaders_prets: Option<bool>,
}

/// Ce que donne un profil.
#[derive(Debug, Clone, PartialEq)]
pub struct ResumeProfil {
    pub profil: String,
    /// Parties comptées.
    pub parties: usize,
    /// Parties écartées : shaders non prêts.
    pub ecartees: usize,
    pub moyenne_ips: Option<f64>,
    pub moyenne_tenue_pct: Option<f64>,
}

/// Comparaison de deux profils.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparaison {
    pub a: ResumeProfil,
    pub b: ResumeProfil,
    /// Moyenne de B moins celle de A, si les deux ont des parties comptées.
    pub ecart: Option<f64>,
    /// Chacun a au moins [`PARTIES_MIN`] parties comptées.
    pub suffisant: bool,
}

/// Lit les parties de `parties.csv` (texte complet, BOM accepté). Une ligne sans profil est laissée de côté.
pub fn lire_historique(texte: &str) -> Vec<PartieHistorique> {
    let texte = texte.strip_prefix('\u{feff}').unwrap_or(texte);
    let mut enregistrements = enregistrements_csv(texte).into_iter();
    let entete: Vec<String> = enregistrements
        .next()
        .unwrap_or_default()
        .into_iter()
        .map(|colonne| colonne.trim().to_owned())
        .collect();
    let rang = |nom: &str| entete.iter().position(|colonne| colonne == nom);
    let (log, profil, prereglage, ips, tenue, prets) = (
        rang("log"),
        rang("profil"),
        rang("prereglage"),
        rang("real_fps"),
        rang("hold30_pct"),
        rang("shaders_prets"),
    );
    enregistrements
        .filter_map(|champs| {
            let valeur = |rang: Option<usize>| rang.and_then(|k| champs.get(k)).map_or("", |v| v.trim());
            let profil = match valeur(profil) {
                "" => journal::lire_nom_journal_partie(valeur(log))?.profil,
                profil => profil.to_owned(),
            };
            Some(PartieHistorique {
                profil,
                prereglage: valeur(prereglage).to_owned(),
                vraies_ips: nombre(valeur(ips)),
                tenue_pct: nombre(valeur(tenue)),
                shaders_prets: match valeur(prets) {
                    "oui" => Some(true),
                    "non" => Some(false),
                    _ => None,
                },
            })
        })
        .collect()
}

/// Profils de l'historique, chacun une fois, dans l'ordre de leur première partie.
pub fn profils(parties: &[PartieHistorique]) -> Vec<String> {
    let mut vus: Vec<String> = Vec::new();
    for partie in parties {
        if !vus.iter().any(|vu| vu.eq_ignore_ascii_case(&partie.profil)) {
            vus.push(partie.profil.clone());
        }
    }
    vus
}

/// Préréglages (identifiants) de l'historique, chacun une fois, dans l'ordre de leur première partie.
pub fn prereglages(parties: &[PartieHistorique]) -> Vec<String> {
    let mut vus: Vec<String> = Vec::new();
    for partie in parties.iter().filter(|partie| !partie.prereglage.is_empty()) {
        if !vus.contains(&partie.prereglage) {
            vus.push(partie.prereglage.clone());
        }
    }
    vus
}

/// Compare les profils `a` et `b` (voir la règle du module) ; `prereglage` est un identifiant, ou `None` pour tous.
pub fn comparer(parties: &[PartieHistorique], a: &str, b: &str, prereglage: Option<&str>) -> Comparaison {
    let a = resumer(parties, a, prereglage);
    let b = resumer(parties, b, prereglage);
    let ecart = a.moyenne_ips.zip(b.moyenne_ips).map(|(a, b)| b - a);
    let suffisant = a.parties >= PARTIES_MIN && b.parties >= PARTIES_MIN;
    Comparaison { a, b, ecart, suffisant }
}

fn resumer(parties: &[PartieHistorique], profil: &str, prereglage: Option<&str>) -> ResumeProfil {
    let siennes: Vec<&PartieHistorique> = parties
        .iter()
        .filter(|partie| partie.profil.eq_ignore_ascii_case(profil))
        .filter(|partie| prereglage.is_none_or(|choisi| partie.prereglage == choisi))
        .filter(|partie| partie.vraies_ips.is_some())
        .collect();
    let ecartees = siennes
        .iter()
        .filter(|partie| partie.shaders_prets == Some(false))
        .count();
    let comptees: Vec<&&PartieHistorique> = siennes
        .iter()
        .filter(|partie| partie.shaders_prets != Some(false))
        .collect();
    // Le nom tel qu'il est écrit dans l'historique, sinon tel qu'il est demandé.
    let nom = parties
        .iter()
        .find(|partie| partie.profil.eq_ignore_ascii_case(profil))
        .map_or(profil, |partie| partie.profil.as_str());
    ResumeProfil {
        profil: nom.to_owned(),
        parties: comptees.len(),
        ecartees,
        moyenne_ips: moyenne(comptees.iter().filter_map(|partie| partie.vraies_ips)),
        moyenne_tenue_pct: moyenne(comptees.iter().filter_map(|partie| partie.tenue_pct)),
    }
}

fn moyenne(valeurs: impl Iterator<Item = f64>) -> Option<f64> {
    let (somme, nombre) = valeurs.fold((0.0, 0usize), |(somme, nombre), valeur| (somme + valeur, nombre + 1));
    (nombre > 0).then(|| somme / nombre as f64)
}

impl Comparaison {
    /// Verdict en français : qui est devant et de combien, ou l'égalité, puis, s'il le faut, le manque de parties.
    pub fn verdict(&self) -> String {
        let (a, b) = (&self.a, &self.b);
        if a.parties == 0 || b.parties == 0 {
            let sans = if a.parties == 0 { a } else { b };
            return texte_avec("bilans.comparaison.aucune", &[("profil", &sans.profil)]);
        }
        let mut phrases = Vec::new();
        match (self.ecart, a.moyenne_ips, b.moyenne_ips) {
            (Some(ecart), Some(moyenne_a), Some(moyenne_b)) if ecart.abs() >= ECART_NUL => {
                let (devant, derriere, base) = if ecart > 0.0 {
                    (b, a, moyenne_a)
                } else {
                    (a, b, moyenne_b)
                };
                let pourcent = if base > 0.0 { ecart.abs() / base * 100.0 } else { 0.0 };
                phrases.push(texte_avec(
                    "bilans.comparaison.devant",
                    &[
                        ("profil", &devant.profil),
                        ("autre", &derriere.profil),
                        ("ecart_ips", &decimales_fr(ecart.abs(), 2)),
                        ("ecart_pct", &decimales_fr(pourcent, 1)),
                    ],
                ));
            }
            (_, Some(moyenne), _) => phrases.push(texte_avec(
                "bilans.comparaison.egalite",
                &[
                    ("profil", &a.profil),
                    ("autre", &b.profil),
                    ("vraies_ips", &decimales_fr(moyenne, 2)),
                ],
            )),
            _ => {}
        }
        if !self.suffisant {
            let court = if a.parties < PARTIES_MIN { a } else { b };
            phrases.push(texte_avec(
                "bilans.comparaison.trop_peu",
                &[("profil", &court.profil), ("nombre", &court.parties.to_string())],
            ));
        }
        phrases.join(" ")
    }
}

/// Nombre à `n` décimales, virgule décimale et espace insécable des milliers : 24.7 → « 24,70 ».
pub fn decimales_fr(x: f64, n: usize) -> String {
    let brut = format!("{:.*}", n, x.abs());
    let (entiere, fraction) = brut.split_once('.').unwrap_or((&brut, ""));
    let entiere = entiere
        .parse::<i64>()
        .map_or_else(|_| entiere.to_owned(), bilan::entier_fr);
    let signe = if x < 0.0 && brut.bytes().any(|o| matches!(o, b'1'..=b'9')) {
        "-"
    } else {
        ""
    };
    if fraction.is_empty() {
        format!("{signe}{entiere}")
    } else {
        format!("{signe}{entiere},{fraction}")
    }
}

/// Nombre fini d'une cellule (`24.46`).
fn nombre(valeur: &str) -> Option<f64> {
    valeur.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Clés de `fr.json` employées par ce module.
pub const CLES_TEXTE: &[&str] = &[
    "bilans.comparaison.aucune",
    "bilans.comparaison.devant",
    "bilans.comparaison.egalite",
    "bilans.comparaison.trop_peu",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textes::existe;

    /// Historique inventé, à l'en-tête d'aujourd'hui (colonnes inutiles laissées vides).
    const HISTORIQUE: &str = "\u{feff}log,world_entered_utc,measured_s,real_fps,block_median,block_slowest,hold30_pct,\
blocks,longest_drop_s,blocks_with_100ms,worst_frame_ms,draws_mean,menu_blocks,window,alt_enter,render,profil,paquet_sha,\
prereglage,shaders_prets\r\n\
G7-20261210-125100.log,,,24.46,,,15,,,,,,,,,,G7,,leger,oui\r\n\
G7-20261211-110500.log,,,24.94,,,17,,,,,,,,,,G7,,leger,\r\n\
H4-20261211-142201.log,,,25.08,,,17,,,,,,,,,,H4,,leger,oui\r\n\
H4-20261211-150000.log,,,12.50,,,0,,,,,,,,,,H4,,leger,non\r\n\
H6-20261211-164012.log,,,26.00,,,40,,,,,,,,,,H6,,net,oui\r\n\
H6-20261211-180000.log,,,27.00,,,60,,,,,,,,,,,,net,oui\r\n\
\"journal, coupé.log\",,,,,,,,,,,,,,,,G7,,leger,oui\r\n";

    #[test]
    fn historique_lu_par_le_nom_des_colonnes() {
        let parties = lire_historique(HISTORIQUE);
        assert_eq!(parties.len(), 7);
        assert_eq!(parties[0].profil, "G7");
        assert_eq!(parties[0].vraies_ips, Some(24.46));
        assert_eq!(parties[0].tenue_pct, Some(15.0));
        assert_eq!(parties[1].shaders_prets, None);
        assert_eq!(parties[3].shaders_prets, Some(false));
        // Profil absent : le début du nom du journal.
        assert_eq!(parties[5].profil, "H6");
        assert_eq!(parties[6].vraies_ips, None);
        assert_eq!(profils(&parties), ["G7", "H4", "H6"]);
        assert_eq!(prereglages(&parties), ["leger", "net"]);
        // En-tête ancien, sans les colonnes du lanceur : le profil vient du nom du journal.
        let ancien = lire_historique("log,real_fps,hold30_pct\nG7-20261210-125100.log,24.46,15\nnon-journal,1,1\n");
        assert_eq!(ancien.len(), 1);
        assert_eq!(ancien[0].profil, "G7");
        assert_eq!(ancien[0].prereglage, "");
    }

    #[test]
    fn moyennes_tenue_et_parties_ecartees() {
        let parties = lire_historique(HISTORIQUE);
        let comparaison = comparer(&parties, "g7", "H4", None);
        let (a, b) = (&comparaison.a, &comparaison.b);
        assert_eq!((a.parties, a.ecartees), (2, 0));
        assert!((a.moyenne_ips.unwrap() - 24.70).abs() < 1e-9);
        assert_eq!(a.moyenne_tenue_pct, Some(16.0));
        // La partie aux shaders non prêts de H4 est écartée, pas comptée.
        assert_eq!((b.parties, b.ecartees), (1, 1));
        assert_eq!(b.moyenne_ips, Some(25.08));
        assert!((comparaison.ecart.unwrap() - 0.38).abs() < 1e-9);
        assert!(!comparaison.suffisant);
        let verdict = comparaison.verdict();
        assert!(verdict.starts_with("H4 devant G7 de 0,38"), "{verdict}");
        assert!(verdict.contains("1,5\u{a0}%"), "{verdict}");
        assert!(verdict.contains("trop peu"), "{verdict}");
    }

    #[test]
    fn filtre_par_prereglage_et_verdicts() {
        let parties = lire_historique(HISTORIQUE);
        // Au préréglage Net, G7 n'a aucune partie.
        let net = comparer(&parties, "G7", "H6", Some("net"));
        assert_eq!(net.a.parties, 0);
        assert_eq!(net.b.parties, 2);
        assert_eq!(net.b.moyenne_tenue_pct, Some(50.0));
        assert_eq!(net.ecart, None);
        assert_eq!(
            net.verdict(),
            texte_avec("bilans.comparaison.aucune", &[("profil", "G7")])
        );
        // Deux parties de chaque côté, A devant : le verdict ne parle pas de manque de parties.
        let suffisant = comparer(&parties, "H6", "G7", None);
        assert!(suffisant.suffisant);
        let verdict = suffisant.verdict();
        assert!(verdict.starts_with("H6 devant G7 de 1,80"), "{verdict}");
        assert!(!verdict.contains("trop peu"), "{verdict}");
        // Le même profil des deux côtés : égalité.
        let egal = comparer(&parties, "G7", "G7", None);
        assert_eq!(egal.ecart, Some(0.0));
        assert!(egal.verdict().contains("24,70"), "{}", egal.verdict());
    }

    #[test]
    fn nombres_a_la_francaise_et_csv() {
        assert_eq!(decimales_fr(24.7, 2), "24,70");
        assert_eq!(decimales_fr(1234.5, 1), "1\u{a0}234,5");
        assert_eq!(decimales_fr(-0.001, 2), "0,00");
        assert_eq!(decimales_fr(-1.8, 2), "-1,80");
        assert_eq!(
            enregistrements_csv("a,\"b \"\"c\"\"\",d\r\n\r\ne\n"),
            [vec!["a", "b \"c\"", "d"], vec!["e"]]
        );
    }

    #[test]
    fn cles_presentes() {
        for cle in CLES_TEXTE {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }
}
