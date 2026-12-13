//! `parties.csv` et fins de fichiers, lus en lecture seule et toujours bornés : une seule version pour la page Bilans
//! (`historique_parties`, `jlvi-ui\src\commandes_lecture.rs`) et la comparaison de deux profils
//! ([`crate::comparaison`], `jlvi-ui\src\commandes_gestion.rs`).
//!
//! - [`lire_borne`] : le texte de `parties.csv` à analyser, au plus son en-tête et ses [`FENETRE_HISTORIQUE`] derniers
//!   octets ;
//! - [`lire_fin`] : les derniers octets d'un fichier (`jlvi.log`, `parties.csv`), première ligne coupée retirée ;
//! - [`enregistrements_csv`] : les enregistrements d'un texte CSV au format du module `csv` de Python.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// Fin de `parties.csv` relue (environ 16 000 parties) : les parties plus anciennes restent dans le fichier.
pub const FENETRE_HISTORIQUE: u64 = 4 * 1024 * 1024;
/// Longueur au plus de l'en-tête de `parties.csv`, lu au début du fichier quand il dépasse sa fenêtre.
pub const ENTETE_HISTORIQUE_MAX: u64 = 64 * 1024;

/// Texte de `parties.csv` à analyser, borné : le fichier entier s'il tient dans [`FENETRE_HISTORIQUE`], sinon sa
/// première ligne (l'en-tête, au plus [`ENTETE_HISTORIQUE_MAX`] octets) puis sa fin ([`lire_fin`]). Le second élément
/// est vrai quand des parties plus anciennes n'ont pas été lues.
pub fn lire_borne(chemin: &Path) -> io::Result<(String, bool)> {
    let fichier = File::open(chemin)?;
    if fichier.metadata()?.len() <= FENETRE_HISTORIQUE {
        let mut octets = Vec::new();
        fichier.take(FENETRE_HISTORIQUE).read_to_end(&mut octets)?;
        return Ok((String::from_utf8_lossy(&octets).into_owned(), false));
    }
    let mut debut = Vec::new();
    fichier.take(ENTETE_HISTORIQUE_MAX).read_to_end(&mut debut)?;
    let fin_entete = debut
        .iter()
        .position(|&octet| matches!(octet, b'\n' | b'\r'))
        .unwrap_or(debut.len());
    let mut texte = String::from_utf8_lossy(&debut[..fin_entete]).into_owned();
    texte.push_str("\r\n");
    let (suite, _) = lire_fin(chemin, FENETRE_HISTORIQUE)?;
    texte.push_str(&suite);
    Ok((texte, true))
}

/// Les `fenetre` derniers octets du fichier, en texte. Si le fichier est plus long, la première ligne, coupée, est
/// retirée, et le second élément est vrai.
pub fn lire_fin(chemin: &Path, fenetre: u64) -> io::Result<(String, bool)> {
    let mut fichier = File::open(chemin)?;
    let taille = fichier.metadata()?.len();
    let debut = taille.saturating_sub(fenetre);
    fichier.seek(SeekFrom::Start(debut))?;
    let mut octets = Vec::new();
    fichier.take(fenetre).read_to_end(&mut octets)?;
    let mut texte = String::from_utf8_lossy(&octets).into_owned();
    if debut > 0 {
        match texte.find('\n') {
            Some(fin) => {
                texte.drain(..=fin);
            }
            None => texte.clear(),
        }
    }
    Ok((texte, debut > 0))
}

/// Enregistrements d'un texte CSV au format du module `csv` de Python (dialecte excel, celui que
/// `bilan::ajouter_historique` écrit) : virgules, champs entre guillemets avec guillemets doublés, fins de ligne
/// `\r\n`, `\n` ou `\r`, même dans un champ entre guillemets. Les lignes vides sont sautées. Rien ne fait échouer la
/// lecture : un guillemet jamais fermé garde la suite du texte dans son champ.
pub fn enregistrements_csv(texte: &str) -> Vec<Vec<String>> {
    let mut enregistrements = Vec::new();
    let mut champs: Vec<String> = Vec::new();
    let mut champ = String::new();
    let mut entre_guillemets = false;
    let mut debut_de_champ = true;
    let mut caracteres = texte.chars().peekable();
    while let Some(c) = caracteres.next() {
        if entre_guillemets {
            if c == '"' {
                if caracteres.peek() == Some(&'"') {
                    caracteres.next();
                    champ.push('"');
                } else {
                    entre_guillemets = false;
                }
            } else {
                champ.push(c);
            }
            continue;
        }
        match c {
            '"' if debut_de_champ => {
                entre_guillemets = true;
                debut_de_champ = false;
            }
            ',' => {
                champs.push(std::mem::take(&mut champ));
                debut_de_champ = true;
            }
            '\r' | '\n' => {
                if c == '\r' && caracteres.peek() == Some(&'\n') {
                    caracteres.next();
                }
                let ligne_vide = champs.is_empty() && champ.is_empty() && debut_de_champ;
                if !ligne_vide {
                    champs.push(std::mem::take(&mut champ));
                    enregistrements.push(std::mem::take(&mut champs));
                }
                debut_de_champ = true;
            }
            _ => {
                champ.push(c);
                debut_de_champ = false;
            }
        }
    }
    if entre_guillemets || !champ.is_empty() || !champs.is_empty() || !debut_de_champ {
        champs.push(champ);
        enregistrements.push(champs);
    }
    enregistrements
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    #[test]
    fn historique_long_borne_a_son_entete_et_sa_fin() {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let chemin = std::env::temp_dir().join(format!("jlvi-historique-{}-{rang}.csv", std::process::id()));
        let mut texte = String::from("log,real_fps\r\n");
        let ligne = "TEST-20261211-100000.log,29.50\r\n";
        while (texte.len() as u64) <= FENETRE_HISTORIQUE + 1024 {
            texte.push_str(ligne);
        }
        texte.push_str("TEST-20261211-235959.log,30.00\r\n");
        fs::write(&chemin, &texte).unwrap();
        let (lu, plus_anciennes) = lire_borne(&chemin).unwrap();
        let _ = fs::remove_file(&chemin);
        assert!(plus_anciennes);
        assert!(lu.len() as u64 <= FENETRE_HISTORIQUE + 64);
        let enregistrements = enregistrements_csv(&lu);
        assert_eq!(enregistrements[0], ["log", "real_fps"]);
        assert_eq!(enregistrements.last().unwrap(), &["TEST-20261211-235959.log", "30.00"]);
        // Aucune ligne coupée : chaque enregistrement a ses deux colonnes.
        assert!(enregistrements.iter().all(|champs| champs.len() == 2));
    }
}
