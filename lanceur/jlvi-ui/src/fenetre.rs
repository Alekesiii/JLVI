//! Fenêtre principale et dossier de données de la WebView (tâche T30, règles S4 et S6).
//!
//! - Les données de WebView2 vont dans `<racine JLVI>\webview` ([`dossier_webview`]), jamais dans le dossier d'un
//!   autre lanceur ni dans le dossier par défaut de Tauri (`%LOCALAPPDATA%\<identifiant>`).
//! - La racine est la racine par défaut du par. 5.4, `%LOCALAPPDATA%\JLVI`, ou en mode portable le dossier `donnees`
//!   à côté de l'exe (`jlvi_core::portable` : `jlvi-portable.txt` à côté de `jlvi-lanceur.exe`). Un mode portable
//!   refusé à cet endroit arrête la fenêtre avant toute écriture ([`racine_par_defaut`]).
//! - La page ne peut naviguer que dans nos pages embarquées ([`navigation_permise`]) et ne peut ouvrir aucune autre
//!   fenêtre : un lien ou un `window.open` vers une adresse extérieure est refusé.

use std::path::{Path, PathBuf};

use jlvi_core::portable;
use jlvi_core::textes::texte;
use tauri::webview::NewWindowResponse;
use tauri::{App, Url, WebviewUrl, WebviewWindowBuilder};

use crate::demarrage::CLASSE_FENETRE;

/// Étiquette de la fenêtre principale, citée par `capabilities\principale.json`.
pub const ETIQUETTE: &str = "principale";

/// Taille de départ et taille minimale de la fenêtre, en pixels logiques.
const TAILLE: (f64, f64) = (1100.0, 720.0);
const TAILLE_MIN: (f64, f64) = (720.0, 480.0);

/// Racine par défaut de JLVI ([`portable::emplacement`]) : `%LOCALAPPDATA%\JLVI`, ou `donnees` à côté de l'exe en
/// mode portable. Erreur : le message complet du refus, suivi de son aide (mode portable interdit à cet endroit, ou
/// `%LOCALAPPDATA%` absente ou relative).
pub fn racine_par_defaut() -> Result<PathBuf, String> {
    racine_de(portable::emplacement())
}

fn racine_de(emplacement: Result<portable::Emplacement, jlvi_core::chemins::Refus>) -> Result<PathBuf, String> {
    emplacement
        .map(|emplacement| emplacement.racine().to_path_buf())
        .map_err(|refus| portable::message_du_refus(&refus))
}

/// Dossier des données de WebView2 sous la racine JLVI (par. 5.4).
pub fn dossier_webview(racine: &Path) -> PathBuf {
    racine.join("webview")
}

// Origine exacte des ressources intégrées de Tauri sur chaque plateforme.
#[cfg(windows)]
const SCHEMA_PAGES: &str = "http";
#[cfg(windows)]
const HOTE_PAGES: &str = "tauri.localhost";
#[cfg(target_os = "linux")]
const SCHEMA_PAGES: &str = "tauri";
#[cfg(target_os = "linux")]
const HOTE_PAGES: &str = "localhost";

/// Seules les pages intégrées sans port ni identifiants et la page vide sont permises.
pub fn navigation_permise(adresse: &Url) -> bool {
    match adresse.scheme() {
        SCHEMA_PAGES => {
            adresse.host_str() == Some(HOTE_PAGES)
                && adresse.port().is_none()
                && adresse.username().is_empty()
                && adresse.password().is_none()
        }
        "about" => adresse.path() == "blank",
        _ => false,
    }
}

/// Crée la fenêtre principale. Le dossier des données de la WebView est créé s'il manque.
pub fn creer(app: &mut App, donnees_webview: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&donnees_webview)?;
    WebviewWindowBuilder::new(app, ETIQUETTE, WebviewUrl::App("index.html".into()))
        // `http://tauri.localhost` : le seul schéma que `navigation_permise` accepte (SCHEMA_PAGES).
        .use_https_scheme(false)
        .title(texte("app.titre"))
        .inner_size(TAILLE.0, TAILLE.1)
        .min_inner_size(TAILLE_MIN.0, TAILLE_MIN.1)
        .window_classname(CLASSE_FENETRE)
        .data_directory(donnees_webview)
        .on_navigation(navigation_permise)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(texte: &str) -> Url {
        texte.parse().expect("adresse de test invalide")
    }

    #[test]
    fn navigation_limitee_a_nos_pages() {
        #[cfg(target_os = "linux")]
        {
            assert!(navigation_permise(&url("tauri://localhost/index.html")));
            assert!(navigation_permise(&url("about:blank")));
            assert!(!navigation_permise(&url("http://tauri.localhost/")));
        }
        #[cfg(windows)]
        for permise in [
            "http://tauri.localhost/index.html",
            "http://tauri.localhost/",
            "http://tauri.localhost",
            "HTTP://TAURI.LOCALHOST/index.html",
            "http://tauri.localhost/sous/page.html?x=1#ancre",
            // Port par défaut de http : l'analyseur d'adresses l'efface, c'est la même origine.
            "http://tauri.localhost:80/index.html",
            "about:blank",
        ] {
            assert!(
                navigation_permise(&url(permise)),
                "navigation refusée à tort : {permise}"
            );
        }
        for refusee in [
            // M7 : un port, même sur notre hôte, mène ailleurs que nos pages.
            "http://tauri.localhost:8080/index.html",
            "http://tauri.localhost:1/",
            "http://tauri.localhost:443/",
            // Schéma https : Tauri ne l'utilise pas ici (use_https_scheme(false)).
            "https://tauri.localhost/",
            "https://tauri.localhost:8443/",
            "tauri://localhost:8080/",
            "tauri://user@localhost/",
            "tauri://localhost.example.com/",
            #[cfg(windows)]
            "tauri://localhost/index.html",
            // Identifiants dans l'adresse.
            "http://quelquun@tauri.localhost/",
            "http://a:b@tauri.localhost/",
            // Autres hôtes et schémas.
            "https://example.com/",
            "http://localhost:1420/",
            "http://localhost/",
            "http://127.0.0.1/",
            "http://tauri.localhost.example.com/",
            "http://tauri.localhost./",
            "http://xtauri.localhost/",
            "http://ipc.localhost/identite_jlvi",
            "http://asset.localhost/",
            "file:///C:/Windows/win.ini",
            "ws://tauri.localhost/",
            "about:srcdoc",
            "javascript:alert(1)",
            "data:text/html,<p>x</p>",
            "blob:http://tauri.localhost/0e1d",
        ] {
            assert!(
                !navigation_permise(&url(refusee)),
                "navigation permise à tort : {refusee}"
            );
        }
    }

    fn emplacement(local_app_data: Option<&str>, exe: &str) -> Result<portable::Emplacement, jlvi_core::chemins::Refus> {
        portable::emplacement_depuis(&portable::Environnement {
            exe: Some(PathBuf::from(exe)),
            local_app_data: local_app_data.map(Into::into),
            ..portable::Environnement::default()
        })
    }

    #[test]
    fn donnees_webview_sous_la_racine_jlvi() {
        // Exe sans marqueur (chemin réseau : le marqueur n'y est même pas cherché) : racine habituelle.
        let exe = r"\\serveur-absent\partage\jlvi-lanceur.exe";
        let racine = racine_de(emplacement(Some(r"C:\Utilisateur\AppData\Local"), exe)).unwrap();
        assert_eq!(racine, PathBuf::from(r"C:\Utilisateur\AppData\Local\JLVI"));
        assert_eq!(
            dossier_webview(&racine),
            PathBuf::from(r"C:\Utilisateur\AppData\Local\JLVI\webview")
        );
        // Mode portable : la WebView garde ses données dans donnees\webview, à côté de l'exe.
        let racine = racine_de(Ok(portable::Emplacement::Portable {
            racine: PathBuf::from(r"D:\Outils\JLVI\donnees"),
            marqueur: PathBuf::from(r"D:\Outils\JLVI\jlvi-portable.txt"),
        }))
        .unwrap();
        assert_eq!(dossier_webview(&racine), PathBuf::from(r"D:\Outils\JLVI\donnees\webview"));
    }

    #[test]
    fn racine_refusee_sans_chemin_absolu() {
        let exe = r"\\serveur-absent\partage\jlvi-lanceur.exe";
        let refus = racine_de(emplacement(None, exe)).unwrap_err();
        assert!(refus.contains("la variable LOCALAPPDATA est absente"), "{refus}");
        let refus = racine_de(emplacement(Some(r"relatif\AppData"), exe)).unwrap_err();
        assert!(refus.contains(r"LOCALAPPDATA n'est pas un chemin absolu (relatif\AppData)"), "{refus}");
        // La raison suit la langue des textes.
        let anglais = jlvi_core::textes::dans_la_langue(jlvi_core::textes::Langue::Anglais, || {
            racine_de(emplacement(None, exe))
        });
        assert!(anglais.unwrap_err().contains("the LOCALAPPDATA variable is missing"));
    }
}
