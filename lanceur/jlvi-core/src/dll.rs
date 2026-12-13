//! Chargement des DLL de Windows, depuis System32 seulement (revue de sécurité I4).
//!
//! Le chargeur de Windows cherche une DLL qui n'est pas une « KnownDLL » d'abord dans le dossier de l'exe. Le zip de
//! JLVI s'extrait souvent dans « Téléchargements » : une `dxgi.dll` qui s'y trouverait déjà serait chargée au
//! démarrage de `jlvi-launcher.exe`. D'où quatre protections :
//!
//! - [`restreindre_recherche`], en toute première ligne de `main` des deux exe : `SetDefaultDllDirectories` avec
//!   `LOAD_LIBRARY_SEARCH_SYSTEM32` **seul**. Tout chargement fait ensuite sans chemin complet (par JLVI, par Tauri, par
//!   le chargeur de WebView2 ou par Windows lui-même) ne cherche plus que dans System32 : ni le dossier de l'exe, ni le
//!   dossier courant, ni le PATH. Le dossier de l'exe (`LOAD_LIBRARY_SEARCH_APPLICATION_DIR`) est volontairement
//!   écarté : c'est précisément là qu'une DLL étrangère peut attendre, et JLVI n'y livre aucune DLL (deux exe
//!   seulement ; le chargeur de WebView2 est lié statiquement par `webview2-com-sys`, et le moteur de WebView2 est
//!   chargé par son chemin complet) ;
//! - [`fonction`] : adresse d'une fonction d'une DLL de System32, chargée à la demande par
//!   `LoadLibraryExW(…, LOAD_LIBRARY_SEARCH_SYSTEM32)` et jamais libérée. `dxgi.dll` et `powrprof.dll`
//!   ([`crate::diagnostic`]) ne sont ainsi plus importées par les exe : la recherche n'a jamais lieu à côté d'eux ;
//! - les imports qui restent, résolus par Windows avant `main`, sont limités à System32 par l'option d'édition de liens
//!   `/DEPENDENTLOADFLAG:0x800`, posée par le `build.rs` de chaque exe ;
//! - le runtime C est lié statiquement (`.cargo\config.toml`, `+crt-static`) : plus de `VCRUNTIME140.dll`.
//!
//! `outils\verifier-binaires.ps1` relit les exe construits (imports, drapeau, manifeste `asInvoker`).

/// Fonction exportée, telle que la rend `GetProcAddress`. L'appelant la convertit vers sa vraie signature.
pub type FonctionBrute = unsafe extern "system" fn() -> isize;

/// Limite toute recherche de DLL à venir à System32 (`SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)`). Rend
/// le code Windows en cas d'échec ; l'exe s'arrête alors plutôt que de continuer sans cette protection.
///
/// Effet sur tout le processus et sans retour : à appeler une fois, au tout début de `main`.
pub fn restreindre_recherche() -> Result<(), u32> {
    systeme::restreindre_recherche()
}

/// Adresse de `nom` dans `dll`, chargée depuis System32 seulement ; `None` si la DLL ou la fonction manque. La DLL
/// reste chargée jusqu'à la fin du processus : les objets qu'elle rend (interfaces COM de DXGI) peuvent lui survivre.
pub fn fonction(dll: &str, nom: &std::ffi::CStr) -> Option<FonctionBrute> {
    systeme::fonction(dll, nom)
}

#[cfg(windows)]
mod systeme {
    use std::ffi::CStr;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW, SetDefaultDllDirectories,
    };

    use super::FonctionBrute;

    pub(super) fn restreindre_recherche() -> Result<(), u32> {
        // SAFETY: fonction sans pointeur ; le drapeau est une des valeurs que la documentation accepte.
        if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } != 0 {
            Ok(())
        } else {
            // SAFETY: fonction sans argument, lue juste après l'échec.
            Err(unsafe { GetLastError() })
        }
    }

    pub(super) fn fonction(dll: &str, nom: &CStr) -> Option<FonctionBrute> {
        let large: Vec<u16> = dll.encode_utf16().chain(Some(0)).collect();
        // SAFETY: nom UTF-16 terminé par un nul, vivant pendant l'appel ; aucun fichier ouvert (pointeur nul) ;
        // recherche limitée à System32, jamais à côté de l'exe.
        let module = unsafe { LoadLibraryExW(large.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if module.is_null() {
            return None;
        }
        // SAFETY: `module` est valide et n'est jamais libéré ; nom ASCII terminé par un nul.
        unsafe { GetProcAddress(module, nom.as_ptr().cast()) }
    }
}

#[cfg(not(windows))]
mod systeme {
    //! Hors de Windows, rien à restreindre ni à charger.
    use std::ffi::CStr;

    use super::FonctionBrute;

    pub(super) fn restreindre_recherche() -> Result<(), u32> {
        Ok(())
    }

    pub(super) fn fonction(_dll: &str, _nom: &CStr) -> Option<FonctionBrute> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Foundation::{ERROR_BAD_EXE_FORMAT, ERROR_MOD_NOT_FOUND, FreeLibrary, GetLastError};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW, LoadLibraryW};
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    use super::*;

    fn large(texte: &str) -> Vec<u16> {
        texte.encode_utf16().chain(Some(0)).collect()
    }

    fn system32() -> PathBuf {
        let mut tampon = [0u16; 512];
        // SAFETY: le tampon a la longueur passée, en caractères.
        let n = unsafe { GetSystemDirectoryW(tampon.as_mut_ptr(), tampon.len() as u32) } as usize;
        assert!(n > 0 && n < tampon.len(), "GetSystemDirectoryW a échoué");
        PathBuf::from(OsString::from_wide(&tampon[..n]))
    }

    /// Chemin complet du module `dll` déjà chargé dans ce processus.
    fn chemin_du_module(dll: &str) -> Option<PathBuf> {
        let nom = large(dll);
        // SAFETY: nom UTF-16 terminé par un nul ; la poignée rendue n'est pas comptée (rien à libérer).
        let module = unsafe { GetModuleHandleW(nom.as_ptr()) };
        if module.is_null() {
            return None;
        }
        let mut tampon = [0u16; 1024];
        // SAFETY: `module` est chargé ; le tampon a la longueur passée, en caractères.
        let n = unsafe { GetModuleFileNameW(module, tampon.as_mut_ptr(), tampon.len() as u32) } as usize;
        (n > 0 && n < tampon.len()).then(|| PathBuf::from(OsString::from_wide(&tampon[..n])))
    }

    fn meme_dossier(a: &Path, b: &Path) -> bool {
        a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
    }

    #[test]
    fn dxgi_et_powrprof_viennent_de_system32() {
        let system32 = system32();
        for (dll, nom) in [
            ("dxgi.dll", c"CreateDXGIFactory1"),
            ("powrprof.dll", c"PowerGetActiveScheme"),
            ("powrprof.dll", c"PowerReadFriendlyName"),
        ] {
            assert!(fonction(dll, nom).is_some(), "{dll} : {nom:?} introuvable");
            let chemin = chemin_du_module(dll).unwrap_or_else(|| panic!("{dll} n'est pas chargée"));
            let dossier = chemin.parent().expect("chemin de module sans dossier");
            assert!(
                meme_dossier(dossier, &system32),
                "{dll} chargée depuis {}",
                chemin.display()
            );
        }
    }

    #[test]
    fn dll_ou_fonction_absente() {
        assert!(fonction("jlvi-dll-qui-n-existe-pas.dll", c"Rien").is_none());
        assert!(fonction("kernel32.dll", c"JlviFonctionQuiNExistePas").is_none());
        assert!(fonction("kernel32.dll", c"GetTickCount64").is_some());
    }

    /// Une DLL posée à côté de l'exe : trouvée par la recherche par défaut de Windows, introuvable une fois la
    /// recherche restreinte. Le fichier n'est pas une DLL (texte) : rien n'est jamais exécuté. Le test restreint la
    /// recherche pour tout le processus de test, ce qui est sans effet sur les autres tests (System32 suffit).
    #[test]
    fn restreindre_ecarte_le_dossier_de_l_exe() {
        let exe = std::env::current_exe().expect("chemin de l'exe de test");
        let nom = format!("jlvi-test-dll-posee-{}.dll", std::process::id());
        let posee = exe.parent().expect("dossier de l'exe de test").join(&nom);
        std::fs::write(&posee, "pas une DLL").expect("écriture de la fausse DLL");
        let charger = || -> u32 {
            let large: Vec<u16> = std::ffi::OsStr::new(&nom).encode_wide().chain(Some(0)).collect();
            // SAFETY: nom UTF-16 terminé par un nul ; un fichier qui n'est pas une image est refusé par Windows sans
            // rien exécuter ; une poignée rendue malgré tout est libérée.
            let module = unsafe { LoadLibraryW(large.as_ptr()) };
            if module.is_null() {
                // SAFETY: fonction sans argument, lue juste après l'échec.
                unsafe { GetLastError() }
            } else {
                // SAFETY: poignée rendue par LoadLibraryW, libérée une fois.
                unsafe { FreeLibrary(module) };
                0
            }
        };
        let avant = charger();
        let restreinte = restreindre_recherche();
        let apres = charger();
        let _ = std::fs::remove_file(&posee);
        assert_eq!(
            avant, ERROR_BAD_EXE_FORMAT,
            "sans restriction, la DLL posée devait être trouvée (puis refusée)"
        );
        assert_eq!(restreinte, Ok(()));
        assert_eq!(
            apres, ERROR_MOD_NOT_FOUND,
            "restreinte à System32, la DLL posée ne doit plus être trouvée"
        );
    }
}
