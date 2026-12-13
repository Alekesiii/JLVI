//! Lecture d'un journal « en direct » pour la page Journal : seulement la suite du fichier, à partir d'une position
//! mémorisée par l'appelant, et toujours bornée.
//!
//! - Première lecture ([`lire_suite`] sans position) : les [`Bornes::fenetre_initiale`] derniers octets seulement ; la
//!   première ligne, coupée, est retirée.
//! - Lectures suivantes : ce qui a été ajouté depuis la position rendue la fois d'avant, au plus
//!   [`Bornes::lecture_max`] octets par appel ; le reste attend l'appel suivant ([`Suite::reste`]).
//! - Seules les lignes complètes sont rendues : une ligne à moitié écrite par le jeu attend sa fin de ligne. Une ligne
//!   plus longue que toute la lecture est rendue coupée.
//! - Un fichier plus court que la position (remplacé, recommencé) est relu depuis sa fin, et [`Suite::reprise`] le
//!   dit.
//! - Chaque ligne est une donnée (S12) : codes de couleur ANSI retirés, caractères de contrôle remplacés, longueur
//!   bornée. Au plus [`Bornes::lignes_max`] lignes par appel, les plus récentes.
//!
//! Le fichier est ouvert en lecture seule, avec le partage permis : le jeu continue d'écrire pendant la lecture.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// Limites d'une lecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bornes {
    /// Octets lus à la fin du fichier à la première lecture.
    pub fenetre_initiale: u64,
    /// Octets lus au plus par appel.
    pub lecture_max: u64,
    /// Lignes rendues au plus par appel (les plus récentes).
    pub lignes_max: usize,
    /// Caractères gardés au plus par ligne.
    pub longueur_ligne_max: usize,
}

impl Default for Bornes {
    fn default() -> Self {
        Self {
            fenetre_initiale: 64 * 1024,
            lecture_max: 512 * 1024,
            lignes_max: 2000,
            longueur_ligne_max: 2000,
        }
    }
}

/// Ce qu'une lecture rend.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Suite {
    /// Lignes complètes lues, dans l'ordre du fichier.
    pub lignes: Vec<String>,
    /// Position à redonner au prochain appel : juste après la dernière fin de ligne lue.
    pub position: u64,
    /// Taille du fichier au moment de la lecture.
    pub taille: u64,
    /// Le début du fichier n'a pas été lu (première lecture d'un long fichier).
    pub debut_coupe: bool,
    /// Le fichier était plus court que la position donnée : il a été relu depuis sa fin.
    pub reprise: bool,
    /// Lignes lues mais non rendues (au-delà de [`Bornes::lignes_max`]).
    pub lignes_sautees: usize,
    /// Octets ajoutés au fichier qui restent à lire au prochain appel.
    pub reste: u64,
}

/// Lit la suite du journal à partir de `position` (ou sa fin, la première fois).
pub fn lire_suite(chemin: &Path, position: Option<u64>, bornes: Bornes) -> io::Result<Suite> {
    let mut fichier = File::open(chemin)?;
    let taille = fichier.metadata()?.len();
    let reprise = position.is_some_and(|position| position > taille);
    let (debut, premiere) = match position {
        Some(position) if position <= taille => (position, false),
        _ => (taille.saturating_sub(bornes.fenetre_initiale), true),
    };
    let a_lire = (taille - debut).min(bornes.lecture_max);
    fichier.seek(SeekFrom::Start(debut))?;
    let mut octets = Vec::new();
    fichier.take(a_lire).read_to_end(&mut octets)?;

    // Première lecture au milieu du fichier : la première ligne est coupée, elle est retirée.
    let mut saut = 0usize;
    let debut_coupe = premiere && debut > 0;
    if debut_coupe {
        match octets.iter().position(|&octet| octet == b'\n') {
            Some(fin) => saut = fin + 1,
            None => saut = octets.len(),
        }
    }
    let utiles = &octets[saut..];
    // Seulement les lignes complètes, sauf une ligne qui remplit toute la lecture.
    let fin = match utiles.iter().rposition(|&octet| octet == b'\n') {
        Some(derniere) => derniere + 1,
        None if utiles.len() as u64 >= bornes.lecture_max => utiles.len(),
        None => 0,
    };
    let bloc = &utiles[..fin];
    let mut lignes: Vec<String> = if bloc.is_empty() {
        Vec::new()
    } else {
        bloc.strip_suffix(b"\n")
            .unwrap_or(bloc)
            .split(|&octet| octet == b'\n')
            .map(|ligne| affichable(&String::from_utf8_lossy(ligne), bornes.longueur_ligne_max))
            .collect()
    };
    let lignes_sautees = lignes.len().saturating_sub(bornes.lignes_max);
    lignes.drain(..lignes_sautees);
    let position = debut + (saut + fin) as u64;
    Ok(Suite {
        lignes,
        position,
        taille,
        debut_coupe,
        reprise,
        lignes_sautees,
        reste: taille.saturating_sub(position),
    })
}

/// Ligne prête à afficher : fin de ligne et codes ANSI retirés, caractères de contrôle (sauf la tabulation)
/// remplacés, au plus `longueur_max` caractères.
pub fn affichable(ligne: &str, longueur_max: usize) -> String {
    let ligne = ligne.strip_suffix('\r').unwrap_or(ligne);
    let mut sortie = String::with_capacity(ligne.len().min(longueur_max * 4));
    let mut caracteres = ligne.chars();
    let mut gardes = 0usize;
    while let Some(c) = caracteres.next() {
        if c == '\u{1b}' {
            // ESC [ paramètres… final (couleurs de la couche), ou ESC suivi d'un seul caractère.
            if caracteres.clone().next() == Some('[') {
                caracteres.next();
                for suivant in caracteres.by_ref() {
                    if ('@'..='~').contains(&suivant) {
                        break;
                    }
                }
            } else {
                caracteres.next();
            }
            continue;
        }
        if gardes == longueur_max {
            sortie.push('…');
            break;
        }
        sortie.push(if c.is_control() && c != '\t' { '\u{FFFD}' } else { c });
        gardes += 1;
    }
    sortie
}

#[cfg(test)]
mod tests {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    /// Fichier temporaire propre au test, retiré à la fin.
    struct Temporaire(PathBuf);

    impl Temporaire {
        fn nouveau(contenu: &[u8]) -> Self {
            static COMPTEUR: AtomicU64 = AtomicU64::new(0);
            let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
            let chemin = std::env::temp_dir().join(format!("jlvi-suite-{}-{rang}.log", std::process::id()));
            fs::write(&chemin, contenu).unwrap();
            Self(chemin)
        }

        fn ajouter(&self, contenu: &[u8]) {
            OpenOptions::new()
                .append(true)
                .open(&self.0)
                .unwrap()
                .write_all(contenu)
                .unwrap();
        }
    }

    impl Drop for Temporaire {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn bornes(fenetre: u64, lecture: u64) -> Bornes {
        Bornes {
            fenetre_initiale: fenetre,
            lecture_max: lecture,
            ..Bornes::default()
        }
    }

    #[test]
    fn premiere_lecture_puis_seulement_la_suite() {
        let journal = Temporaire::nouveau(b"un\ndeux\ntrois\n");
        let suite = lire_suite(&journal.0, None, Bornes::default()).unwrap();
        assert_eq!(suite.lignes, ["un", "deux", "trois"]);
        assert_eq!(suite.position, 14);
        assert!(!suite.debut_coupe && !suite.reprise);
        assert_eq!(suite.reste, 0);

        // Rien de neuf : rien n'est rendu, la position ne bouge pas.
        let rien = lire_suite(&journal.0, Some(suite.position), Bornes::default()).unwrap();
        assert!(rien.lignes.is_empty());
        assert_eq!(rien.position, 14);

        // Une ligne à moitié écrite attend sa fin de ligne.
        journal.ajouter(b"quatre\ncinq-en-cou");
        let suite = lire_suite(&journal.0, Some(14), Bornes::default()).unwrap();
        assert_eq!(suite.lignes, ["quatre"]);
        assert_eq!(suite.position, 21);
        assert_eq!(suite.reste, 11);
        journal.ajouter(b"rs\r\n");
        let suite = lire_suite(&journal.0, Some(21), Bornes::default()).unwrap();
        assert_eq!(suite.lignes, ["cinq-en-cours"]);
        assert_eq!(suite.position, suite.taille);
    }

    #[test]
    fn premiere_lecture_d_un_long_journal_bornee_a_sa_fin() {
        let mut contenu = Vec::new();
        for numero in 0..1000 {
            contenu.extend_from_slice(format!("ligne {numero:04}\n").as_bytes());
        }
        let journal = Temporaire::nouveau(&contenu);
        let suite = lire_suite(&journal.0, None, bornes(100, 1024)).unwrap();
        assert!(suite.debut_coupe);
        // 100 octets de la fin = 9 lignes de 11 octets et une ligne coupée, retirée.
        assert_eq!(suite.lignes.len(), 9, "{:?}", suite.lignes);
        assert_eq!(suite.lignes.last().unwrap(), "ligne 0999");
        assert_eq!(suite.position, contenu.len() as u64);
    }

    #[test]
    fn lecture_bornee_par_appel_et_lignes_bornees() {
        let journal = Temporaire::nouveau(b"");
        journal.ajouter(&b"abcdefghi\n".repeat(50));
        let suite = lire_suite(&journal.0, Some(0), bornes(0, 95)).unwrap();
        assert_eq!(suite.lignes.len(), 9);
        assert_eq!(suite.position, 90);
        assert_eq!(suite.reste, 410);
        let limitees = lire_suite(
            &journal.0,
            Some(0),
            Bornes {
                lignes_max: 3,
                ..Bornes::default()
            },
        )
        .unwrap();
        assert_eq!(limitees.lignes.len(), 3);
        assert_eq!(limitees.lignes_sautees, 47);
        assert_eq!(limitees.position, 500);

        // Une ligne plus longue que toute la lecture est rendue coupée, et la lecture avance.
        let geant = Temporaire::nouveau(&[b'x'; 300]);
        let suite = lire_suite(&geant.0, Some(0), bornes(0, 100)).unwrap();
        assert_eq!(suite.lignes.len(), 1);
        assert_eq!(suite.position, 100);
    }

    #[test]
    fn fichier_raccourci_relu_depuis_sa_fin() {
        let journal = Temporaire::nouveau(b"neuf\n");
        let suite = lire_suite(&journal.0, Some(5000), Bornes::default()).unwrap();
        assert!(suite.reprise);
        assert_eq!(suite.lignes, ["neuf"]);
        assert_eq!(suite.position, 5);
    }

    #[test]
    fn lignes_assainies_pour_l_affichage() {
        assert_eq!(
            affichable("\u{1b}[2m2026-12-11T10:00:00Z\u{1b}[0m  INFO x\r", 100),
            "2026-12-11T10:00:00Z  INFO x"
        );
        assert_eq!(affichable("a\u{7}b\tc", 100), "a\u{FFFD}b\tc");
        assert_eq!(affichable("abcdef", 3), "abc…");
        assert!(lire_suite(Path::new("Q:\\absent\\journal.log"), None, Bornes::default()).is_err());
    }
}
