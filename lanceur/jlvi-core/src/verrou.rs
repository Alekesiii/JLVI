//! Une seule partie à la fois (revue de sécurité, point M5 ; règle S9).
//!
//! La garde « jeu ouvert » ([`crate::gardes`]) ignore les exe du lanceur lui-même (`jlvi-launcher.exe`,
//! `jlvi-lanceur.exe`) : elle ne voit donc pas une partie que lance l'autre porte de JLVI (la fenêtre pendant que la
//! ligne de commande joue, ou l'inverse). [`VerrouPartie`] est un mutex nommé de Windows, [`NOM_VERROU_PARTIE`]
//! (`Local\JLVI.Partie`, propre à la session), que **toute** commande qui lance une partie prend avant de préparer la
//! copie et garde jusqu'à la fin du bilan : une seconde partie est refusée clairement, et les fichiers d'état réécrits
//! après une partie (`empreintes.json`, `shaders-chauds.json`) ne sont jamais lus puis réécrits par deux parties à la
//! fois.
//!
//! Le verrou est aussi exclusif dans le processus lui-même : un mutex de Windows se reprend sans attendre depuis le fil
//! qui le tient, ce qui laisserait la fenêtre lancer deux parties depuis le même fil.

use std::fmt;
use std::io;
use std::sync::Mutex;

use crate::textes::{texte, texte_avec};

/// Nom du mutex de la partie en cours, commun à la fenêtre et à la ligne de commande.
pub const NOM_VERROU_PARTIE: &str = r"Local\JLVI.Partie";

/// Noms des verrous tenus par ce processus.
static TENUS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Pourquoi le verrou n'a pas été pris.
#[derive(Debug)]
pub enum ErreurVerrou {
    /// Une partie est déjà en cours (dans ce processus ou un autre).
    Pris,
    /// Le mutex ne s'est pas ouvert : on ne peut pas savoir si une partie est en cours.
    Systeme(io::Error),
}

impl ErreurVerrou {
    /// Clé du texte dans `fr.json`.
    pub fn cle(&self) -> &'static str {
        match self {
            Self::Pris => "refus.partie_en_cours",
            Self::Systeme(_) => "refus.verrou_illisible",
        }
    }

    /// Refus en français : il dit quoi faire.
    pub fn message(&self) -> String {
        match self {
            Self::Pris => texte(self.cle()),
            Self::Systeme(erreur) => texte_avec(self.cle(), &[("detail", &erreur.to_string())]),
        }
    }
}

impl fmt::Display for ErreurVerrou {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ErreurVerrou {}

/// Verrou de la partie en cours : rendu à Windows quand la valeur est abandonnée. Il reste sur le fil qui l'a pris
/// (un mutex de Windows appartient à son fil).
#[derive(Debug)]
pub struct VerrouPartie {
    nom: String,
    poignee: systeme::Poignee,
}

impl VerrouPartie {
    /// Prend le verrou `nom` sans attendre ([`NOM_VERROU_PARTIE`] en dehors des tests). Refus [`ErreurVerrou::Pris`]
    /// si une partie le tient déjà, dans ce processus ou un autre.
    pub fn prendre(nom: &str) -> Result<Self, ErreurVerrou> {
        let mut tenus = TENUS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if tenus.iter().any(|tenu| tenu.eq_ignore_ascii_case(nom)) {
            return Err(ErreurVerrou::Pris);
        }
        let poignee = systeme::prendre(nom)?;
        tenus.push(nom.to_owned());
        Ok(Self {
            nom: nom.to_owned(),
            poignee,
        })
    }

    /// Nom du mutex.
    pub fn nom(&self) -> &str {
        &self.nom
    }
}

impl Drop for VerrouPartie {
    fn drop(&mut self) {
        systeme::rendre(&self.poignee);
        let mut tenus = TENUS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(rang) = tenus.iter().position(|tenu| tenu.eq_ignore_ascii_case(&self.nom)) {
            tenus.swap_remove(rang);
        }
    }
}

#[cfg(windows)]
mod systeme {
    use std::io;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

    use super::ErreurVerrou;

    /// Poignée du mutex, fermée par [`rendre`].
    #[derive(Debug)]
    pub(super) struct Poignee(HANDLE);

    pub(super) fn prendre(nom: &str) -> Result<Poignee, ErreurVerrou> {
        let nom: Vec<u16> = nom.encode_utf16().chain([0]).collect();
        // SAFETY: `nom` est une chaîne large terminée par zéro, vivante pendant l'appel ; pas d'attributs de sécurité
        // (ceux du processus), pas de propriété initiale : elle est demandée juste après, sans attendre.
        let poignee = unsafe { CreateMutexW(std::ptr::null(), 0, nom.as_ptr()) };
        if poignee.is_null() {
            return Err(ErreurVerrou::Systeme(io::Error::last_os_error()));
        }
        // SAFETY: `poignee` vient de CreateMutexW ; attente nulle.
        match unsafe { WaitForSingleObject(poignee, 0) } {
            // Un verrou abandonné (partie précédente arrêtée net) est pris normalement : sa partie est finie.
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Poignee(poignee)),
            attente => {
                let erreur = io::Error::last_os_error();
                // SAFETY: `poignee` vient de CreateMutexW et n'est fermée qu'ici.
                unsafe { CloseHandle(poignee) };
                if attente == WAIT_TIMEOUT {
                    Err(ErreurVerrou::Pris)
                } else {
                    Err(ErreurVerrou::Systeme(erreur))
                }
            }
        }
    }

    pub(super) fn rendre(poignee: &Poignee) {
        // SAFETY: le mutex est tenu par ce fil depuis `prendre` ; la poignée n'est fermée qu'ici, une seule fois
        // (appelée par `Drop`).
        unsafe {
            ReleaseMutex(poignee.0);
            CloseHandle(poignee.0);
        }
    }
}

/// Sous Linux : verrou `flock` exclusif, sans attente, sur un fichier de `$XDG_RUNTIME_DIR` (dossier de la session,
/// droits 0700), à défaut du dossier temporaire, au nom de l'utilisateur numérique et du nom du verrou. Le verrou tombe
/// avec le processus, comme un mutex abandonné sous Windows.
#[cfg(not(windows))]
mod systeme {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    use std::path::PathBuf;

    use super::ErreurVerrou;

    #[derive(Debug)]
    pub(super) struct Poignee(#[allow(dead_code)] File);

    /// Fichier du verrou `nom` (`Local\JLVI.Partie` donne `<uid>-JLVI.Partie.lock`).
    pub(super) fn fichier(nom: &str) -> PathBuf {
        let dossier = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|d| d.is_absolute() && d.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let court = nom.rsplit('\\').next().unwrap_or(nom);
        let propre: String = court
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
            .collect();
        // SAFETY: getuid(2) n'a pas d'argument et ne peut pas échouer.
        let uid = unsafe { libc::getuid() };
        dossier.join(format!("{uid}-{propre}.lock"))
    }

    pub(super) fn prendre(nom: &str) -> Result<Poignee, ErreurVerrou> {
        let fichier = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(fichier(nom))
            .map_err(ErreurVerrou::Systeme)?;
        // SAFETY: descripteur valide tenu par `fichier` ; flock(2) sans pointeur.
        if unsafe { libc::flock(fichier.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Poignee(fichier));
        }
        let erreur = io::Error::last_os_error();
        if erreur.raw_os_error() == Some(libc::EWOULDBLOCK) {
            Err(ErreurVerrou::Pris)
        } else {
            Err(ErreurVerrou::Systeme(erreur))
        }
    }

    /// Le verrou tombe à la fermeture du fichier (destruction de la poignée).
    pub(super) fn rendre(_poignee: &Poignee) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textes::existe;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn nom_de_test() -> String {
        static COMPTEUR: AtomicU32 = AtomicU32::new(0);
        format!(
            r"Local\JLVI.Partie.test-{}-{}",
            std::process::id(),
            COMPTEUR.fetch_add(1, Ordering::Relaxed)
        )
    }

    #[test]
    fn cles_utilisees_presentes() {
        for cle in ["refus.partie_en_cours", "refus.verrou_illisible"] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
        assert_eq!(NOM_VERROU_PARTIE, r"Local\JLVI.Partie");
    }

    #[test]
    fn un_seul_detenteur_puis_libre_apres_la_partie() {
        let nom = nom_de_test();
        let verrou = VerrouPartie::prendre(&nom).expect("verrou libre");
        assert_eq!(verrou.nom(), nom);
        // Même fil : refus (un mutex de Windows se reprendrait sans attendre).
        assert!(matches!(VerrouPartie::prendre(&nom), Err(ErreurVerrou::Pris)));
        // Autre fil : refus.
        let ailleurs = std::thread::scope(|portee| {
            portee
                .spawn(|| VerrouPartie::prendre(&nom).map(drop))
                .join()
                .expect("fil")
        });
        assert!(matches!(ailleurs, Err(ErreurVerrou::Pris)));
        let message = ErreurVerrou::Pris.message();
        assert!(message.starts_with("Refus\u{a0}: "), "{message}");
        drop(verrou);
        // Rendu : libre de nouveau, depuis un autre fil aussi.
        let repris = std::thread::scope(|portee| {
            portee
                .spawn(|| VerrouPartie::prendre(&nom).map(drop))
                .join()
                .expect("fil")
        });
        assert!(repris.is_ok(), "{repris:?}");
        assert!(VerrouPartie::prendre(&nom).is_ok());
    }

    // Mutex abandonné par un fil : sémantique de Windows. Sous Linux, le verrou flock tient jusqu'à la fin du processus.
#[cfg(windows)]
#[test]
    fn verrou_abandonne_par_un_fil_fini_est_repris() {
        let nom = nom_de_test();
        // Le fil prend le verrou puis le laisse tomber sans le rendre proprement (comme une fin brutale).
        std::thread::scope(|portee| {
            portee
                .spawn(|| {
                    let verrou = VerrouPartie::prendre(&nom).expect("verrou libre");
                    std::mem::forget(verrou);
                })
                .join()
                .expect("fil");
        });
        TENUS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|tenu| tenu != &nom);
        assert!(VerrouPartie::prendre(&nom).is_ok());
    }
}
