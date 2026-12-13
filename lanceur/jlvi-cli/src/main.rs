//! `jlvi-launcher.exe` : ligne de commande du lanceur JLVI (tâches T10 et T20). Le nom `jlvi.exe` revient à la couche
//! elle-même.
//!
//! Les commandes sont dans la bibliothèque `jlvi_cli` (voir sa documentation pour la liste des commandes et des codes
//! de sortie). Cet exe limite d'abord la recherche des DLL à System32 ([`jlvi_core::dll::restreindre_recherche`],
//! revue de sécurité I4), choisit la langue des textes (`jlvi_cli::langue_de_la_ligne` : `--langue`, champ `langue`
//! de `jlvi.json`, sinon l'anglais), refuse le mode portable dans un dossier interdit (`jlvi_cli::refus_du_mode_portable`,
//! code 3), passe la console en UTF-8 (`SetConsoleOutputCP(65001)`) le temps de
//! l'exécution, puisque les textes contiennent des accents et des espaces insécables, appelle
//! `jlvi_cli::executer_avec_poste` avec le vrai système (qui refuse l'administrateur avant tout le reste) et le vrai
//! poste (relevé de la machine, réponse lue sur l'entrée pour `configurer`), puis reprend la page de code d'origine et
//! rend le code de sortie.

use std::io;
use std::process::ExitCode;

use jlvi_core::textes::{self, texte_avec};

fn main() -> ExitCode {
    // Avant tout le reste : toute DLL chargée désormais sans chemin complet vient de System32, jamais du dossier de
    // l'exe (souvent Téléchargements), du dossier courant ni du PATH.
    let restriction = jlvi_core::dll::restreindre_recherche();
    let arguments: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    // Langue des textes (jalon 213), choisie avant le premier message : --langue, champ langue de jlvi.json, sinon
    // l'anglais.
    let systeme = jlvi_cli::Systeme::reel();
    textes::choisir_langue(jlvi_cli::langue_de_la_ligne(
        &arguments,
        &systeme,
        textes::langue_du_systeme,
    ));
    if let Err(code) = restriction {
        eprintln!("{}", texte_avec("erreur.dll_systeme", &[("code", &code.to_string())]));
        return ExitCode::from(jlvi_cli::CODE_ERREUR);
    }
    // Mode portable (jlvi-portable.txt à côté de l'exe) refusé à cet endroit : rien n'est lu ni écrit, sauf si
    // --config choisit lui-même les réglages. Aucun repli en silence sur %LOCALAPPDATA%\JLVI.
    if let Some(refus) = jlvi_cli::refus_du_mode_portable(&arguments, &jlvi_core::portable::emplacement()) {
        let _console = console::Utf8::activer();
        eprintln!("{refus}");
        return ExitCode::from(jlvi_cli::CODE_REFUS);
    }
    let code = {
        let _console = console::Utf8::activer();
        jlvi_cli::executer_avec_poste(
            &arguments,
            &systeme,
            &jlvi_cli::Poste::reel(),
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )
    };
    ExitCode::from(code)
}

/// Console en UTF-8 le temps de l'exécution (`textes\README.md`, règle 9).
#[cfg(windows)]
mod console {
    use windows_sys::Win32::System::Console::{GetConsoleOutputCP, SetConsoleOutputCP};

    /// Page de code UTF-8 de Windows.
    const CP_UTF8: u32 = 65001;

    /// Remet la page de code d'origine de la console quand il est détruit.
    pub struct Utf8 {
        ancienne: Option<u32>,
    }

    impl Utf8 {
        pub fn activer() -> Self {
            // SAFETY: fonction sans argument ; elle rend 0 si le processus n'a pas de console.
            let ancienne = unsafe { GetConsoleOutputCP() };
            if ancienne == 0 || ancienne == CP_UTF8 {
                return Self { ancienne: None };
            }
            // SAFETY: fonction sans pointeur ; elle ne change que la page de code de la console de ce processus.
            let passee = unsafe { SetConsoleOutputCP(CP_UTF8) } != 0;
            Self {
                ancienne: passee.then_some(ancienne),
            }
        }
    }

    impl Drop for Utf8 {
        fn drop(&mut self) {
            if let Some(ancienne) = self.ancienne {
                // SAFETY: comme dans `activer` ; remet la page de code lue au démarrage.
                unsafe {
                    SetConsoleOutputCP(ancienne);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod console {
    pub struct Utf8;

    impl Utf8 {
        pub fn activer() -> Self {
            Utf8
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cle_du_refus_des_dll_presente() {
        assert!(jlvi_core::textes::existe("erreur.dll_systeme"));
    }

    /// Manifeste embarqué par `build.rs` (revue de sécurité I4) : un seul niveau d'exécution, `asInvoker`.
    #[test]
    fn manifeste_windows_as_invoker() {
        let manifeste = include_str!("../jlvi-launcher.manifest");
        assert_eq!(manifeste.matches("requestedExecutionLevel").count(), 1);
        assert!(manifeste.contains(r#"<requestedExecutionLevel level="asInvoker" uiAccess="false" />"#));
    }
}
