//! Le processus du jeu sous Linux (même interface que `processus.rs` sous Windows) : le chef du groupe lancé par JLVI
//! (`linux/run.sh`, puis umu-run ou Wine, puis l'exe de la couche), vu par son numéro et sa date de démarrage.
//!
//! La date de démarrage (`/proc/<pid>/stat`, champ 22) est lue à l'ouverture : si le numéro est repris par un autre
//! processus, la date diffère et rien n'est envoyé. Il n'y a pas de fenêtre à qui demander la fermeture sous Wine
//! ([`ProcessusArretable::demander_fermeture`] rend 0) ; l'arrêt forcé est d'abord demandé au déroulé de la partie
//! (`SIGTERM` puis `SIGKILL` à tout le groupe), puis fait ici par `SIGKILL` au groupe après [`SECOURS`].

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use jlvi_core::arret::ProcessusArretable;

/// Attente de l'arrêt par le déroulé de la partie avant l'arrêt de secours.
pub const SECOURS: Duration = Duration::from_secs(5);
const PAS: Duration = Duration::from_millis(100);

/// Le processus du jeu (chef de son groupe).
#[derive(Debug)]
pub struct ProcessusJeu {
    pid: u32,
    /// Date de démarrage lue à l'ouverture (en tops d'horloge depuis le démarrage du système).
    debut: u64,
    arret_demande: AtomicBool,
}

/// État (`R`, `S`, `Z`…) et date de démarrage du processus `pid`, lus dans `/proc/<pid>/stat`.
fn lire_stat(pid: u32) -> Option<(char, u64)> {
    let texte = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Le nom (champ 2) est entre parenthèses et peut contenir des espaces : on lit après la dernière parenthèse.
    let reste = &texte[texte.rfind(')')? + 1..];
    let mut champs = reste.split_whitespace();
    let etat = champs.next()?.chars().next()?;
    // Après le champ 3 (état), le champ 22 (date de démarrage) est le 19e.
    let debut = champs.nth(18)?.parse().ok()?;
    Some((etat, debut))
}

impl ProcessusJeu {
    /// Garde le numéro et la date de démarrage du processus `pid`.
    pub fn ouvrir(pid: u32) -> Result<Self, String> {
        let (_, debut) = lire_stat(pid).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound).to_string())?;
        Ok(Self {
            pid,
            debut,
            arret_demande: AtomicBool::new(false),
        })
    }

    #[cfg(test)]
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Vrai quand l'arrêt forcé du jeu est demandé au déroulé de la partie.
    pub fn arret_force_demande(&self) -> bool {
        self.arret_demande.load(Ordering::SeqCst)
    }

    /// Vrai si c'est encore notre processus, et qu'il n'est pas fini (zombie compris : fini, pas encore relevé).
    fn vivant(&self) -> bool {
        matches!(lire_stat(self.pid), Some((etat, debut)) if debut == self.debut && etat != 'Z' && etat != 'X')
    }
}

impl ProcessusArretable for ProcessusJeu {
    fn termine(&self) -> bool {
        !self.vivant()
    }

    fn demander_fermeture(&self) -> usize {
        0
    }

    fn attendre(&self, delai: Duration) -> bool {
        let fin = Instant::now() + delai;
        loop {
            if !self.vivant() {
                return true;
            }
            if Instant::now() >= fin {
                return false;
            }
            std::thread::sleep(PAS);
        }
    }

    fn terminer(&self) -> io::Result<()> {
        self.arret_demande.store(true, Ordering::SeqCst);
        if self.attendre(SECOURS) {
            return Ok(());
        }
        let groupe = i32::try_from(self.pid).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        if !self.vivant() || groupe <= 1 {
            return Ok(());
        }
        // SAFETY: kill(2) vers le groupe du jeu (numéro négatif), que JLVI a créé au lancement ; aucun pointeur.
        if unsafe { libc::kill(-groupe, libc::SIGKILL) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_du_processus_courant() {
        let (etat, debut) = lire_stat(std::process::id()).unwrap();
        assert!(matches!(etat, 'R' | 'S' | 'D'), "{etat}");
        assert!(debut > 0);
        assert!(lire_stat(u32::MAX).is_none());
    }

    #[test]
    fn un_processus_fini_est_vu_termine() {
        let mut enfant = std::process::Command::new("true").spawn().unwrap();
        let processus = ProcessusJeu::ouvrir(enfant.id()).unwrap_or_else(|_| {
            // Déjà fini et relevé ? Impossible : l'enfant n'est relevé que par wait() ci-dessous.
            panic!("processus introuvable")
        });
        assert!(processus.attendre(Duration::from_secs(5)), "zombie vu comme fini");
        assert_eq!(processus.demander_fermeture(), 0);
        enfant.wait().unwrap();
        assert!(processus.termine());
    }
}
