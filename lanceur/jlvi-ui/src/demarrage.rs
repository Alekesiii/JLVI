//! Vérifications faites au démarrage, avant toute WebView (tâche T30, règle S2).
//!
//! - [`est_eleve`] lit l'élévation du processus (`GetTokenInformation(TokenElevation)`), sans jamais la demander ;
//! - [`prendre_instance`] prend un mutex nommé, propre à la session : un deuxième lancement le trouve déjà pris ;
//! - [`ramener_fenetre`] remet au premier plan la fenêtre déjà ouverte, retrouvée par sa classe Windows ;
//! - [`message`] affiche une boîte de message, la seule interface possible avant la fenêtre ;
//! - [`confirmer`] pose une question Oui / Non, « Non » par défaut (fermeture pendant le travail du lanceur).
//!
//! Le détecteur d'élévation pourra rejoindre `jlvi_core::gardes` avec la tâche T1A (refus avant chaque lancement).

use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IDYES, IsIconic, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK,
    MB_SETFOREGROUND, MB_TASKMODAL, MB_YESNO, MessageBoxW, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

/// Nom du mutex de la fenêtre unique. `Local\` : une instance par session Windows.
pub const NOM_MUTEX: &str = r"Local\JLVI.Lanceur.InstanceUnique";

/// Classe Windows de la fenêtre principale, donnée à Tauri (`window_classname`) et cherchée par [`ramener_fenetre`].
pub const CLASSE_FENETRE: &str = "JLVI.Lanceur.Fenetre";

/// Attente maximale de la fenêtre déjà ouverte, si la première instance est encore en train de démarrer.
const ATTENTE_FENETRE: Duration = Duration::from_secs(3);
const PAS_ATTENTE: Duration = Duration::from_millis(100);

/// Chaîne UTF-16 terminée par un zéro, pour les API `…W`.
fn large(texte: &str) -> Vec<u16> {
    OsStr::new(texte).encode_wide().chain(std::iter::once(0)).collect()
}

/// Indique si le processus courant est élevé. L'erreur est le code Windows (`GetLastError`).
pub fn est_eleve() -> Result<bool, u32> {
    let mut jeton: HANDLE = null_mut();
    // SAFETY: GetCurrentProcess rend un pseudo-handle toujours valide ; `jeton` est une variable locale qui reçoit
    // le handle ouvert en lecture seule (TOKEN_QUERY).
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut jeton) } == 0 {
        // SAFETY: fonction sans argument, lue juste après l'échec.
        return Err(unsafe { GetLastError() });
    }
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut taille: u32 = 0;
    // SAFETY: `jeton` vient d'être ouvert avec TOKEN_QUERY ; le tampon est un TOKEN_ELEVATION local dont la taille
    // exacte est donnée ; `taille` est une variable locale.
    let lu = unsafe {
        GetTokenInformation(
            jeton,
            TokenElevation,
            (&raw mut elevation).cast::<c_void>(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut taille,
        )
    } != 0;
    // SAFETY: fonction sans argument, lue avant CloseHandle qui pourrait la changer.
    let erreur = if lu { 0 } else { unsafe { GetLastError() } };
    // SAFETY: `jeton` est un handle valide ouvert ci-dessus, fermé une seule fois.
    unsafe { CloseHandle(jeton) };
    if lu {
        Ok(elevation.TokenIsElevated != 0)
    } else {
        Err(erreur)
    }
}

/// Résultat de [`prendre_instance`].
pub enum Instance {
    /// Première instance : le verrou est gardé jusqu'à la fin du processus.
    Premiere(Verrou),
    /// Une autre instance tient déjà le mutex.
    DejaOuverte,
    /// Le mutex n'a pas pu être créé (code Windows) : la fenêtre unique n'est pas garantie.
    Erreur(u32),
}

/// Mutex de la fenêtre unique, relâché à sa destruction ou, au plus tard, à la fin du processus.
pub struct Verrou(HANDLE);

impl Drop for Verrou {
    fn drop(&mut self) {
        // SAFETY: le handle vient de CreateMutexW et n'est fermé qu'ici, une seule fois.
        unsafe { CloseHandle(self.0) };
    }
}

/// Prend le mutex de la fenêtre unique ([`NOM_MUTEX`]).
pub fn prendre_instance() -> Instance {
    prendre_instance_nommee(NOM_MUTEX)
}

fn prendre_instance_nommee(nom: &str) -> Instance {
    let nom = large(nom);
    // SAFETY: attributs de sécurité par défaut (pointeur nul), pas de propriété initiale, nom UTF-16 terminé par
    // un zéro qui vit jusqu'à la fin de l'appel.
    let handle = unsafe { CreateMutexW(null(), 0, nom.as_ptr()) };
    // SAFETY: fonction sans argument, lue juste après CreateMutexW.
    let erreur = unsafe { GetLastError() };
    if handle.is_null() {
        return Instance::Erreur(erreur);
    }
    if erreur == ERROR_ALREADY_EXISTS {
        // SAFETY: handle valide rendu par CreateMutexW, fermé une seule fois : seule l'autre instance garde le mutex.
        unsafe { CloseHandle(handle) };
        return Instance::DejaOuverte;
    }
    Instance::Premiere(Verrou(handle))
}

/// Remet au premier plan la fenêtre de l'instance déjà ouverte. Rend `false` si elle reste introuvable après
/// [`ATTENTE_FENETRE`] (première instance encore en démarrage).
pub fn ramener_fenetre() -> bool {
    let classe = large(CLASSE_FENETRE);
    let mut attendu = Duration::ZERO;
    loop {
        // SAFETY: nom de classe UTF-16 terminé par un zéro ; titre non filtré (pointeur nul).
        let fenetre = unsafe { FindWindowW(classe.as_ptr(), null()) };
        if !fenetre.is_null() {
            // SAFETY: `fenetre` vient de FindWindowW ; si elle vient de se fermer, ces appels échouent sans effet.
            unsafe {
                if IsIconic(fenetre) != 0 {
                    ShowWindow(fenetre, SW_RESTORE);
                }
                SetForegroundWindow(fenetre);
            }
            return true;
        }
        if attendu >= ATTENTE_FENETRE {
            return false;
        }
        thread::sleep(PAS_ATTENTE);
        attendu += PAS_ATTENTE;
    }
}

/// Genre de boîte de message.
#[derive(Clone, Copy)]
pub enum Genre {
    Information,
    Erreur,
}

/// Affiche une boîte de message modale, sans fenêtre parente, et attend qu'elle soit fermée.
pub fn message(titre: &str, texte: &str, genre: Genre) {
    let titre = large(titre);
    let texte = large(texte);
    let icone = match genre {
        Genre::Information => MB_ICONINFORMATION,
        Genre::Erreur => MB_ICONERROR,
    };
    // SAFETY: pas de fenêtre parente (pointeur nul) ; texte et titre UTF-16 terminés par un zéro, vivants pendant
    // tout l'appel.
    unsafe {
        MessageBoxW(
            null_mut(),
            texte.as_ptr(),
            titre.as_ptr(),
            MB_OK | MB_SETFOREGROUND | icone,
        )
    };
}

/// Pose une question Oui / Non dans une boîte modale pour toutes les fenêtres du lanceur, « Non » par défaut, et
/// attend la réponse. Vrai seulement pour « Oui ».
pub fn confirmer(titre: &str, texte: &str) -> bool {
    let titre = large(titre);
    let texte = large(texte);
    // SAFETY: pas de fenêtre parente (pointeur nul, MB_TASKMODAL rend la boîte modale pour les fenêtres du fil) ;
    // texte et titre UTF-16 terminés par un zéro, vivants pendant tout l'appel.
    let reponse = unsafe {
        MessageBoxW(
            null_mut(),
            texte.as_ptr(),
            titre.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_TASKMODAL | MB_SETFOREGROUND,
        )
    };
    reponse == IDYES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_processus_de_test_n_est_pas_eleve() {
        // Les tests, comme JLVI, ne tournent jamais en administrateur (règle S2).
        assert_eq!(est_eleve(), Ok(false));
    }

    #[test]
    fn un_deuxieme_mutex_du_meme_nom_est_refuse() {
        let nom = format!(r"Local\JLVI.Test.InstanceUnique.{}", std::process::id());
        let premier = prendre_instance_nommee(&nom);
        assert!(matches!(premier, Instance::Premiere(_)));
        assert!(matches!(prendre_instance_nommee(&nom), Instance::DejaOuverte));
        drop(premier);
        assert!(matches!(prendre_instance_nommee(&nom), Instance::Premiere(_)));
    }

    #[test]
    fn chaine_large_terminee_par_un_zero() {
        assert_eq!(large("é"), vec![0xE9, 0]);
    }
}
