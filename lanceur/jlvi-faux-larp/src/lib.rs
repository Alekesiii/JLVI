//! Faux exe de la couche, pour tester le lanceur JLVI sans jeu (tâche T10).
//!
//! `jlvi-faux-larp` rejoue un scénario de `tests\donnees\scenarios` (format dans `FORMAT.md` à côté) : il écrit
//! chaque ligne sur sa sortie standard ou sa sortie d'erreur au délai voulu, remplace le jeton `{h}` par
//! l'horodatage de la couche, exécute les directives `ecrire` dans le dossier du faux jeu seulement, puis se
//! termine avec le code de la ligne `exit`.
//!
//! - [`scenario`] : lecture et contrôle, avec les règles et les messages de `outils\tester-scenarios.ps1` ;
//! - [`horodatage`] : jeton `{h}` ;
//! - [`ecriture`] : directive `ecrire` et ses garde-fous (marqueur `.jlvi-faux-jeu`, chemin final) ;
//! - [`options`] : scénario, vitesse et dossier du faux jeu.
//!
//! Le faux exe n'a aucun code réseau, ne lance aucun programme et n'écrit que dans un dossier marqué comme faux
//! jeu (règles S4, S7 et S12).

pub mod ecriture;
pub mod horodatage;
pub mod options;
pub mod scenario;

use std::io::Write;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::scenario::{Action, Flux, Scenario};

/// Jeton remplacé par l'horodatage de la ligne.
pub const JETON_HORODATAGE: &str = "{h}";

/// Réglages d'un rejeu.
#[derive(Debug, Clone, PartialEq)]
pub struct Reglages {
    /// Facteur qui divise les délais (1 = temps réel). Les horodatages `{h}` n'en dépendent pas.
    pub vitesse: f64,
    /// Dossier du faux jeu, base des directives `ecrire`.
    pub dossier_jeu: Option<PathBuf>,
}

/// Rejoue le scénario et rend son code de sortie. Les lignes vont dans `sortie` et `erreur`, vidées après chaque
/// ligne ; une écriture qui échoue (flux fermé) n'arrête pas le rejeu.
pub fn rejouer(scenario: &Scenario, reglages: &Reglages, sortie: &mut dyn Write, erreur: &mut dyn Write) -> u32 {
    let depart = Instant::now();
    let depart_horloge = SystemTime::now();
    for etape in &scenario.etapes {
        attendre(depart, etape.delai_ms, reglages.vitesse);
        match &etape.action {
            Action::Ligne { flux, texte } => {
                let ligne = if texte.contains(JETON_HORODATAGE) {
                    texte.replace(
                        JETON_HORODATAGE,
                        &horodatage::horodatage(depart_horloge, etape.delai_ms),
                    )
                } else {
                    texte.clone()
                };
                let destination: &mut dyn Write = match flux {
                    Flux::Sortie => &mut *sortie,
                    Flux::Erreur => &mut *erreur,
                };
                ecrire_ligne(destination, &ligne);
            }
            Action::Ecrire { chemin } => {
                if let Err(raison) = ecriture::ecrire(reglages.dossier_jeu.as_deref(), chemin, etape.delai_ms) {
                    ecrire_ligne(erreur, &format!("jlvi-faux-larp: écriture refusée : {raison}"));
                }
            }
        }
    }
    scenario.code_sortie
}

/// Attend l'instant `depart + delai_ms / vitesse`.
fn attendre(depart: Instant, delai_ms: u64, vitesse: f64) {
    let cible = Duration::try_from_secs_f64(delai_ms as f64 / 1000.0 / vitesse).unwrap_or(Duration::ZERO);
    if let Some(reste) = cible.checked_sub(depart.elapsed()) {
        thread::sleep(reste);
    }
}

/// Écrit la ligne suivie d'un saut de ligne LF, puis vide le flux.
pub fn ecrire_ligne(flux: &mut dyn Write, ligne: &str) {
    let _ = flux
        .write_all(ligne.as_bytes())
        .and_then(|()| flux.write_all(b"\n"))
        .and_then(|()| flux.flush());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejeu_en_memoire() {
        let texte = "# titre : essai\n# code attendu : 0xC0000005\n# durée : 0,0 s\n\
                     0\tsortie\tPROGRESS 0/1\n10\terreur\t{h}  INFO a {}\n20\tecrire\tx.txt\nexit\t0xC0000005\n";
        let scenario = scenario::analyser(texte.as_bytes()).unwrap();
        let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
        let debut = Instant::now();
        let code = rejouer(
            &scenario,
            &Reglages {
                vitesse: 1.0,
                dossier_jeu: None,
            },
            &mut sortie,
            &mut erreur,
        );
        assert!(debut.elapsed() >= Duration::from_millis(20));
        assert_eq!(code, 0xC000_0005);
        assert_eq!(String::from_utf8(sortie).unwrap(), "PROGRESS 0/1\n");
        let erreur = String::from_utf8(erreur).unwrap();
        let lignes: Vec<&str> = erreur.lines().collect();
        assert_eq!(lignes.len(), 2, "{erreur}");
        assert_eq!(lignes[0].len(), 27 + "  INFO a {}".len());
        assert!(lignes[0].ends_with("Z  INFO a {}"), "{}", lignes[0]);
        assert!(lignes[1].starts_with("jlvi-faux-larp: écriture refusée : dossier du faux jeu inconnu"));
    }
}
