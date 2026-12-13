//! Ce que l'exe d'une couche sait lire, relevé dans ses octets, en lecture seule.
//!
//! JLVI ne pose ses propres variables (`LARP_FOV=0`, `LARP_LAUNCHER_SYNC=1`, `LARP_F10_SYNC_PATH`) qu'à une couche qui
//! les lit : une variable `LARP_…` que la couche ignore entre dans l'identité de son manifeste chaud et le ferait
//! refaire une fois (démarrage lourd, comparaison faussée). Une couche lit une variable par son nom, écrit en clair
//! dans son exe : chercher ce nom suffit, sans rien lancer.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// Nom dont la présence dit que la couche a le champ de vision (`larp-hle\src\fov.rs`).
const MARQUE_FOV: &[u8] = b"LARP_FOV_THIRD_ON_FOOT";
/// Noms dont la présence dit que la couche a la synchro du menu F10 (`larp-hle\src\settings\sync.rs`).
const MARQUES_SYNCHRO: [&[u8]; 2] = [b"LARP_LAUNCHER_SYNC", b"LARP_F10_SYNC_PATH"];
/// Taille des morceaux lus.
const MORCEAU: usize = 1 << 20;

/// Les fonctions d'une couche que JLVI règle lui-même au lancement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FonctionsCouche {
    /// Champ de vision : sans aucune vue choisie, JLVI passe `LARP_FOV=0` (le crochet n'est pas posé).
    pub champ_de_vision: bool,
    /// Synchro du menu F10 vers le profil (module `synchro_f10`).
    pub synchro_f10: bool,
}

/// Ce que lit la couche de cet exe ; un exe illisible ne sait rien lire (aucune variable n'est ajoutée).
pub fn relever(exe: &Path) -> FonctionsCouche {
    chercher(exe).unwrap_or_default()
}

fn chercher(exe: &Path) -> io::Result<FonctionsCouche> {
    let mut fichier = File::open(exe)?;
    let mut trouves = [false; 3];
    let motifs: [&[u8]; 3] = [MARQUE_FOV, MARQUES_SYNCHRO[0], MARQUES_SYNCHRO[1]];
    let recouvrement = motifs.iter().map(|m| m.len()).max().unwrap_or(1) - 1;
    let mut tampon = vec![0u8; MORCEAU + recouvrement];
    let mut garde = 0usize;
    loop {
        let lus = fichier.read(&mut tampon[garde..])?;
        if lus == 0 {
            break;
        }
        let fenetre = &tampon[..garde + lus];
        for (trouve, motif) in trouves.iter_mut().zip(motifs) {
            *trouve = *trouve || contient(fenetre, motif);
        }
        if trouves.iter().all(|t| *t) {
            break;
        }
        // Les derniers octets restent en tête : un nom coupé entre deux morceaux est trouvé au suivant.
        let reste = fenetre.len().min(recouvrement);
        let debut = fenetre.len() - reste;
        tampon.copy_within(debut..debut + reste, 0);
        garde = reste;
    }
    Ok(FonctionsCouche {
        champ_de_vision: trouves[0],
        synchro_f10: trouves[1] && trouves[2],
    })
}

/// `motif` apparaît dans `octets`.
fn contient(octets: &[u8], motif: &[u8]) -> bool {
    let Some((&premier, suite)) = motif.split_first() else {
        return true;
    };
    let mut depart = 0;
    while let Some(position) = octets[depart..].iter().position(|&b| b == premier) {
        let debut = depart + position;
        if octets[debut + 1..].starts_with(suite) {
            return true;
        }
        depart = debut + 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::essais::DossierTemporaire;

    #[test]
    fn noms_trouves_meme_coupes_entre_deux_morceaux() {
        let dossier = DossierTemporaire::nouveau("fonctions-couche");
        let exe = dossier.chemin().join("larp.exe");
        // Un nom à cheval sur la fin de la première lecture (un morceau et le recouvrement), les autres plus loin.
        let premiere_lecture = MORCEAU + MARQUE_FOV.len() - 1;
        let mut octets = vec![b'L'; premiere_lecture - 7];
        octets.extend_from_slice(b"LARP_FOV_THIRD_ON_FOOT\0");
        octets.extend_from_slice(&[0u8; 300]);
        octets.extend_from_slice(b"LARP_LAUNCHER_SYNC\0LARP_F10_SYNC_PATH\0");
        std::fs::write(&exe, &octets).unwrap();
        assert_eq!(
            relever(&exe),
            FonctionsCouche {
                champ_de_vision: true,
                synchro_f10: true
            }
        );
        // Une couche sans ces fonctions (JLVI 0.4, vodka, larp) : rien.
        std::fs::write(&exe, b"MZ LARP_FOV LARP_LAUNCHER LARP_F10_SYNC_PATH").unwrap();
        assert_eq!(
            relever(&exe),
            FonctionsCouche {
                champ_de_vision: false,
                synchro_f10: false
            }
        );
        assert_eq!(
            relever(&dossier.chemin().join("absent.exe")),
            FonctionsCouche::default()
        );
        assert!(contient(b"xxLARP_FOVyy", b"LARP_FOV"));
        assert!(!contient(b"LARP_FO", b"LARP_FOV"));
    }
}
