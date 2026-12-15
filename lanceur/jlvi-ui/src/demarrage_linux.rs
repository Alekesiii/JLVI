//! Vérifications faites au démarrage, sous Linux (même interface que `demarrage.rs` sous Windows, règle S2).
//!
//! - [`est_eleve`] : refus de `root` (identifiant effectif 0), l'équivalent de l'administrateur ;
//! - [`prendre_instance`] : verrou `flock` exclusif sur un fichier de `$XDG_RUNTIME_DIR` (dossier propre à la session,
//!   droits 0700), sinon du dossier temporaire au nom de l'utilisateur numérique. Le verrou tombe avec le processus ;
//! - [`ramener_fenetre`] : impossible sans gestionnaire de fenêtres commun à X11 et Wayland, rend `false` (le message
//!   « déjà ouvert » s'affiche alors) ;
//! - [`message`] et [`confirmer`] : boîtes de dialogue GTK (déjà chargé par la fenêtre), et la sortie d'erreur.

use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::PathBuf;

use gtk::prelude::*;

/// Classe de la fenêtre principale (même nom que sous Windows ; Tauri ne s'en sert que sous Windows).
pub const CLASSE_FENETRE: &str = "JLVI.Lanceur.Fenetre";

/// Nom du fichier de verrou de la fenêtre unique.
pub const NOM_VERROU: &str = "jlvi-lanceur.lock";

/// Vrai si le processus tourne en `root` (identifiant effectif 0). Ne peut pas échouer sous Linux.
pub fn est_eleve() -> Result<bool, u32> {
    // SAFETY: geteuid(2) n'a pas d'argument et ne peut pas échouer.
    Ok(unsafe { libc::geteuid() } == 0)
}

/// Résultat de [`prendre_instance`].
pub enum Instance {
    /// Première instance : le verrou est gardé jusqu'à la fin du processus.
    Premiere(Verrou),
    /// Une autre instance tient déjà le verrou.
    DejaOuverte,
    /// Le verrou n'a pas pu être créé (code errno) : la fenêtre unique n'est pas garantie.
    Erreur(u32),
}

/// Fichier verrouillé ; le verrou tombe à sa fermeture ou à la fin du processus.
pub struct Verrou(#[allow(dead_code)] File);

/// Dossier du verrou : `$XDG_RUNTIME_DIR` s'il est absolu, sinon le dossier temporaire.
fn dossier_du_verrou() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute() && d.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

/// Prend le verrou de la fenêtre unique.
pub fn prendre_instance() -> Instance {
    // SAFETY: getuid(2) n'a pas d'argument et ne peut pas échouer.
    let uid = unsafe { libc::getuid() };
    prendre_instance_nommee(&dossier_du_verrou().join(format!("{uid}-{NOM_VERROU}")))
}

fn prendre_instance_nommee(chemin: &std::path::Path) -> Instance {
    // O_NOFOLLOW : un lien symbolique posé à la place du verrou n'est pas suivi ; droits 0600.
    let fichier = match OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(chemin)
    {
        Ok(fichier) => fichier,
        Err(erreur) => return Instance::Erreur(erreur.raw_os_error().unwrap_or(0) as u32),
    };
    // SAFETY: descripteur valide tenu par `fichier` ; flock(2) sans pointeur.
    if unsafe { libc::flock(fichier.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        Instance::Premiere(Verrou(fichier))
    } else {
        let erreur = std::io::Error::last_os_error();
        if erreur.raw_os_error() == Some(libc::EWOULDBLOCK) {
            Instance::DejaOuverte
        } else {
            Instance::Erreur(erreur.raw_os_error().unwrap_or(0) as u32)
        }
    }
}

/// Sous Linux, la fenêtre déjà ouverte n'est pas ramenée (pas de moyen commun à X11 et Wayland) : `false`.
pub fn ramener_fenetre() -> bool {
    false
}

/// Genre de boîte de message.
#[derive(Clone, Copy)]
pub enum Genre {
    Information,
    Erreur,
}

/// Initialise GTK si ce n'est pas déjà fait (avant la fenêtre) ; faux sans session graphique.
fn gtk_pret() -> bool {
    gtk::is_initialized_main_thread() || gtk::init().is_ok()
}

/// Affiche une boîte de message modale et attend qu'elle soit fermée ; sans session graphique, rien de plus que la
/// sortie d'erreur (où l'appelant a déjà écrit le message).
pub fn message(titre: &str, texte: &str, genre: Genre) {
    if !gtk_pret() {
        return;
    }
    let genre = match genre {
        Genre::Information => gtk::MessageType::Info,
        Genre::Erreur => gtk::MessageType::Error,
    };
    let boite = gtk::MessageDialog::new(
        None::<&gtk::Window>,
        gtk::DialogFlags::MODAL,
        genre,
        gtk::ButtonsType::Ok,
        texte,
    );
    boite.set_title(titre);
    boite.run();
    boite.close();
}

/// Pose une question Oui / Non, « Non » par défaut. Vrai seulement pour « Oui » ; sans session graphique : non.
pub fn confirmer(titre: &str, texte: &str) -> bool {
    if !gtk_pret() {
        return false;
    }
    let boite = gtk::MessageDialog::new(
        None::<&gtk::Window>,
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Warning,
        gtk::ButtonsType::YesNo,
        texte,
    );
    boite.set_title(titre);
    boite.set_default_response(gtk::ResponseType::No);
    let reponse = boite.run();
    boite.close();
    reponse == gtk::ResponseType::Yes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_processus_de_test_n_est_pas_root_ou_le_dit() {
        // Les tests ne tournent pas en root, sauf dans une machine de construction : la réponse suit geteuid.
        // SAFETY: geteuid(2) sans argument.
        assert_eq!(est_eleve(), Ok(unsafe { libc::geteuid() } == 0));
    }

    #[test]
    fn un_deuxieme_verrou_du_meme_nom_est_refuse() {
        let chemin = std::env::temp_dir().join(format!("jlvi-test-verrou-{}.lock", std::process::id()));
        let premier = prendre_instance_nommee(&chemin);
        assert!(matches!(premier, Instance::Premiere(_)));
        assert!(matches!(prendre_instance_nommee(&chemin), Instance::DejaOuverte));
        drop(premier);
        assert!(matches!(prendre_instance_nommee(&chemin), Instance::Premiere(_)));
        let _ = std::fs::remove_file(chemin);
    }

    #[test]
    fn un_lien_a_la_place_du_verrou_n_est_pas_suivi() {
        let dossier = std::env::temp_dir().join(format!("jlvi-test-verrou-lien-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        std::os::unix::fs::symlink(dossier.join("cible"), dossier.join("v.lock")).unwrap();
        assert!(matches!(prendre_instance_nommee(&dossier.join("v.lock")), Instance::Erreur(_)));
        assert!(!dossier.join("cible").exists());
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
