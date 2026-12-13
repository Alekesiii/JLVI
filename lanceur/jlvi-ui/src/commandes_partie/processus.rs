//! Le processus du jeu, vu par sa poignée Windows : demande de fermeture à ses fenêtres, attente et arrêt forcé
//! ([`ProcessusArretable`]).
//!
//! La poignée est ouverte par [`ProcessusJeu::ouvrir`] au lancement du jeu, quand le lancement tient encore le
//! processus : elle désigne donc bien le jeu lancé par JLVI. Tant qu'elle est ouverte, Windows ne redonne pas son
//! numéro à un autre processus : la demande de fermeture (aux seules fenêtres de ce numéro) et l'arrêt forcé ne peuvent
//! toucher que lui. Droits demandés : arrêt, attente et lecture limitée, rien d'autre.
//!
//! L'arrêt forcé est d'abord demandé au déroulé de la partie ([`ProcessusJeu::arret_force_demande`], lu par
//! `jlvi_cli::Suivi::arret_force_demande`), qui arrête le jeu par sa propre poignée : la fin est alors celle d'un
//! arrêt forcé, avec son diagnostic et sa marque dans le journal. Si le jeu vit encore [`SECOURS`] plus tard, il est
//! arrêté ici, par la poignée gardée.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use jlvi_core::arret::ProcessusArretable;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess,
    WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};
use windows_sys::core::BOOL;

/// Code de sortie posé par l'arrêt forcé (le même que `std::process::Child::kill`).
const CODE_ARRET_FORCE: u32 = 1;
/// Attente de l'arrêt par le déroulé de la partie (il regarde le jeu toutes les 500 ms) avant l'arrêt de secours.
pub const SECOURS: Duration = Duration::from_secs(5);

/// Poignée du processus du jeu.
#[derive(Debug)]
pub struct ProcessusJeu {
    poignee: HANDLE,
    pid: u32,
    /// L'arrêt forcé est demandé au déroulé de la partie.
    arret_demande: AtomicBool,
}

// SAFETY: une poignée de processus Windows peut servir depuis n'importe quel fil ; elle n'est fermée que par `Drop`.
unsafe impl Send for ProcessusJeu {}
// SAFETY: les appels faits sur la poignée (attente, arrêt) sont sûrs depuis plusieurs fils à la fois.
unsafe impl Sync for ProcessusJeu {}

impl ProcessusJeu {
    /// Ouvre le processus `pid` avec les seuls droits d'arrêt, d'attente et de lecture limitée.
    pub fn ouvrir(pid: u32) -> Result<Self, String> {
        // SAFETY: appel sans pointeur ; la poignée rendue est vérifiée puis gardée jusqu'à `Drop`.
        let poignee = unsafe {
            OpenProcess(
                PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid,
            )
        };
        if poignee.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        Ok(Self {
            poignee,
            pid,
            arret_demande: AtomicBool::new(false),
        })
    }

    /// Numéro du processus (vérifié par les tests).
    #[cfg(test)]
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Vrai quand l'arrêt forcé du jeu est demandé au déroulé de la partie.
    pub fn arret_force_demande(&self) -> bool {
        self.arret_demande.load(Ordering::SeqCst)
    }

    fn attendre_ms(&self, millisecondes: u32) -> bool {
        // SAFETY: `poignee` est ouverte avec le droit d'attente, et vit tant que `self`.
        unsafe { WaitForSingleObject(self.poignee, millisecondes) == WAIT_OBJECT_0 }
    }
}

impl Drop for ProcessusJeu {
    fn drop(&mut self) {
        // SAFETY: `poignee` vient d'OpenProcess et n'est fermée qu'ici.
        unsafe { CloseHandle(self.poignee) };
    }
}

/// Fenêtres visibles d'un processus, relevées par `EnumWindows`.
struct Collecte {
    pid: u32,
    fenetres: Vec<usize>,
}

/// Rappel d'`EnumWindows` : garde les fenêtres visibles du processus cherché.
unsafe extern "system" fn collecter(fenetre: HWND, parametre: LPARAM) -> BOOL {
    // SAFETY: `parametre` est l'adresse d'une `Collecte` vivante pendant tout l'appel synchrone d'`EnumWindows`.
    let collecte = unsafe { &mut *(parametre as *mut Collecte) };
    let mut pid = 0u32;
    // SAFETY: `fenetre` vient d'`EnumWindows` ; `pid` est un entier local.
    unsafe { GetWindowThreadProcessId(fenetre, &mut pid) };
    // SAFETY: `fenetre` vient d'`EnumWindows`.
    if pid == collecte.pid && unsafe { IsWindowVisible(fenetre) } != 0 {
        collecte.fenetres.push(fenetre as usize);
    }
    1
}

impl ProcessusArretable for ProcessusJeu {
    fn termine(&self) -> bool {
        self.attendre_ms(0)
    }

    fn demander_fermeture(&self) -> usize {
        let mut collecte = Collecte {
            pid: self.pid,
            fenetres: Vec::new(),
        };
        // SAFETY: `collecter` respecte la signature attendue ; `collecte` vit pendant l'appel, qui est synchrone.
        unsafe { EnumWindows(Some(collecter), &mut collecte as *mut Collecte as LPARAM) };
        collecte
            .fenetres
            .iter()
            // SAFETY: message de fermeture posté (sans attendre) à une fenêtre du processus ; aucun pointeur passé.
            .filter(|&&fenetre| unsafe { PostMessageW(fenetre as HWND, WM_CLOSE, 0, 0) } != 0)
            .count()
    }

    fn attendre(&self, delai: Duration) -> bool {
        self.attendre_ms(u32::try_from(delai.as_millis()).unwrap_or(u32::MAX - 1))
    }

    fn terminer(&self) -> io::Result<()> {
        // D'abord par le déroulé de la partie, pour que sa fin soit celle d'un arrêt forcé.
        self.arret_demande.store(true, Ordering::SeqCst);
        if self.attendre(SECOURS) {
            return Ok(());
        }
        // SAFETY: `poignee` est ouverte avec le droit d'arrêt, et vit tant que `self`.
        if unsafe { TerminateProcess(self.poignee, CODE_ARRET_FORCE) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
