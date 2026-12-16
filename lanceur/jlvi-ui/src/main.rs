//! `jlvi-lanceur.exe` : interface Tauri 2 du lanceur JLVI (tâche T30 du cahier des charges, par. 3, 5.2 et 6.2).
//!
//! Ordre du démarrage, avant toute WebView :
//! 0. recherche des DLL limitée à System32 ([`jlvi_core::dll::restreindre_recherche`], revue de sécurité I4) : ni le
//!    dossier de l'exe, ni le dossier courant, ni le PATH. Le chargeur de WebView2 est lié statiquement et charge le
//!    moteur de WebView2 par son chemin complet : il n'a besoin d'aucune DLL à côté de l'exe ;
//!    puis langue des textes : champ `langue` de `jlvi.json`, sinon l'anglais ; `auto` y prend la langue de Windows
//!    (jalon 213) ;
//! 1. refus si le processus est élevé (règle S2) : message dans la langue choisie, code de sortie 3, rien d'autre
//!    n'est fait ;
//! 2. fenêtre unique par mutex nommé, sans plugin : un deuxième lancement ramène la fenêtre ouverte au premier plan
//!    et s'arrête ;
//! 3. données de la WebView dans `<racine JLVI>\webview` (règle S6).
//!
//! La page (dossier `ui\`) n'a droit qu'aux commandes Rust de ce paquet (`capabilities\principale.json`), sous une
//! CSP sans aucune origine distante (`tauri.conf.json`) : la page elle-même ne joint jamais le réseau. Aucun plugin.
//! Le seul code réseau de JLVI est la recherche des mises à jour, en Rust ([`mises_a_jour`], HTTPS de Windows), vers les seules
//! adresses du dépôt GitHub public du projet (exception étroite à la règle S4, vérifiée par
//! `outils\verifier-securite.ps1`).
//!
//! Après « Ouvrir le nouveau lanceur » (mise à jour installée), la fenêtre se ferme ; à la fin de l'application, le
//! verrou de la fenêtre unique est rendu, puis le nouveau `jlvi-lanceur.exe` est lancé, sans argument ni élévation.
//!
//! Codes de sortie : 0 normal (ou fenêtre déjà ouverte), 1 erreur de démarrage, 3 refus en administrateur.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(windows, target_os = "linux")))]
compile_error!("jlvi-lanceur vise Windows (WebView2) et Linux (WebKitGTK).");

mod commandes;
mod commandes_jouer;
#[cfg(windows)]
mod demarrage;
// Sous Linux : refus de root, verrou flock de la fenêtre unique, boîtes de dialogue GTK.
#[cfg(not(windows))]
#[path = "demarrage_linux.rs"]
mod demarrage;
mod fenetre;

// Pages de consultation (Bilans, Diagnostic, Journal, Shaders), en lecture seule.
mod commandes_lecture;

// Compléments : arrêt du jeu, shaders, comparaison, journal en direct, nouveaux profils, À propos.
mod commandes_gestion;
mod commandes_partie;
// Assistant « Importer mes sauvegardes d'un autre lanceur » (vodka, LarpCity, MiniXS, larp-amd, VIctory…).
mod commandes_import;

// Installation temporaire des tests de bout en bout de jlvi-cli (faux paquet jlvi-faux-larp), partagée par les tests
// des commandes : un seul chargement du fichier.
#[cfg(test)]
#[path = "../../jlvi-cli/tests/commun/mod.rs"]
mod commun_essais;
// Page Machine et premier lancement : relevé de ce PC et configuration recommandée (jalon 214).
mod commandes_machine;
// Page Touches : touches du clavier et de la souris de chaque profil (bindings.ini de la couche).
mod commandes_touches;

// Page Paramètres : lecture et édition sûre de jlvi.json et des profils (jlvi_core::edition).
mod commandes_parametres;

// Page Dépendances : composants du paquet et commande pour obtenir ce qui manque, sans réseau (jlvi_core::dependances).
mod commandes_dependances;
// Page des versions publiées (À propos) : ouverte dans le navigateur, sans requête de JLVI (jlvi_core::versions).
mod commandes_versions;
// Testeurs du PortWatch Lab : préréglage du protocole, rapport à copier, vérification avant de tester (jlvi_core).
mod commandes_lab;
// Serveur Discord du projet (À propos et barre latérale) : invitation ouverte dans le navigateur (jlvi_core::communaute).
mod commandes_communaute;
// Ouverture d'une page dans le navigateur par défaut, pour ces deux boutons seulement : liste blanche fermée.
mod navigateur;
// Mises à jour depuis le dépôt GitHub public (lanceur 0.3.0) : le seul code réseau, dans mises_a_jour.rs et
// mises_a_jour\, et ses commandes (section Mises à jour de la page Paramètres, pastille de la barre latérale).
mod commandes_mises_a_jour;
mod mises_a_jour;
// Lanceur 0.4.0 : qualité selon le matériel, mode diagnostic, rapport, vérifications du PC, onglet Mods, schémas de
// touches et préréglages de diagnostic (fonctions reprises du lanceur de vodka-rdna v1.4.1-pre.1 et pre.2).
mod commandes_outils;

use std::process::ExitCode;

use jlvi_core::config;
use jlvi_core::textes::{self, texte, texte_avec};

use demarrage::{Genre, Instance};

/// Code de sortie d'une erreur de démarrage.
const CODE_ERREUR: u8 = 1;
/// Code de sortie du refus en administrateur.
const CODE_ADMINISTRATEUR: u8 = 3;

/// Texte du refus en administrateur, avec son explication.
fn texte_refus_administrateur() -> String {
    format!("{}\n\n{}", texte("refus.administrateur"), texte("aide.administrateur"))
}

fn erreur_de_demarrage(detail: &str) -> ExitCode {
    eprintln!("jlvi-lanceur : {detail}");
    demarrage::message(&texte("app.titre"), detail, Genre::Erreur);
    ExitCode::from(CODE_ERREUR)
}

fn main() -> ExitCode {
    // 0. Avant tout le reste : toute DLL chargée désormais sans chemin complet vient de System32.
    let restriction = jlvi_core::dll::restreindre_recherche();
    // Puis la langue des textes (jalon 213), avant le premier message : champ `langue` de jlvi.json, sinon l'anglais ;
    // `auto` y prend la langue de Windows. Les commandes `textes_*` de la page passent par `texte` et suivent ce choix.
    textes::choisir_langue(config::langue_choisie(
        None,
        config::fichier_config_par_defaut().as_deref(),
        textes::langue_du_systeme,
    ));
    if let Err(code) = restriction {
        return erreur_de_demarrage(&texte_avec("erreur.dll_systeme", &[("code", &code.to_string())]));
    }

    // 1. Jamais en administrateur. Si l'élévation ne se lit pas, refus aussi : rien n'est fait sans certitude.
    match demarrage::est_eleve() {
        Ok(false) => {}
        Ok(true) => {
            eprintln!("jlvi-lanceur : {}", texte("refus.administrateur"));
            demarrage::message(&texte("app.titre"), &texte_refus_administrateur(), Genre::Erreur);
            return ExitCode::from(CODE_ADMINISTRATEUR);
        }
        Err(code) => {
            let raison = texte_avec("raison.elevation_illisible", &[("code", &code.to_string())]);
            let detail = format!("{}\n\n({raison})", texte_refus_administrateur());
            eprintln!("jlvi-lanceur : {detail}");
            demarrage::message(&texte("app.titre"), &detail, Genre::Erreur);
            return ExitCode::from(CODE_ADMINISTRATEUR);
        }
    }

    // 2. Fenêtre unique. Le verrou vit jusqu'à la fin de l'application (rendu plus tôt pour ouvrir un nouveau lanceur).
    let mut verrou = match demarrage::prendre_instance() {
        Instance::Premiere(verrou) => Some(verrou),
        Instance::DejaOuverte => {
            eprintln!("jlvi-lanceur : {}", texte("app.deja_ouvert"));
            if !demarrage::ramener_fenetre() {
                demarrage::message(&texte("app.titre"), &texte("app.deja_ouvert"), Genre::Information);
            }
            return ExitCode::SUCCESS;
        }
        Instance::Erreur(code) => {
            // La fenêtre unique est un confort, pas une règle de sécurité : on continue, et on le note.
            eprintln!("jlvi-lanceur : mutex de la fenêtre unique indisponible (code Windows {code})");
            None
        }
    };

    // 3. Données de la WebView sous la racine JLVI : %LOCALAPPDATA%\JLVI, ou donnees à côté de l'exe en mode portable
    //    (jlvi-portable.txt à côté de lui). Un mode portable interdit à cet endroit arrête tout, sans rien écrire.
    let donnees_webview = match fenetre::racine_par_defaut() {
        Ok(racine) => fenetre::dossier_webview(&racine),
        Err(detail) => return erreur_de_demarrage(&detail),
    };

    let application = tauri::Builder::default()
        // Pages Jouer et Profils : réglages et profils de la racine, partie en tâche de fond.
        .manage(commandes_jouer::EtatJouer::reel())
        // Compléments : un arrêt du jeu à la fois, position du journal suivi en direct.
        .manage(commandes_partie::EtatArret::default())
        .manage(commandes_gestion::EtatJournalDirect::default())
        // Page Machine : `jlvi.json` à écrire, relevé de ce PC et dernière proposition affichée.
        .manage(commandes_machine::EtatMachine::reel())
        // Mises à jour : dernière recherche, téléchargement et installation de la session.
        .manage(commandes_mises_a_jour::EtatMisesAJour::default())
        // Fermer pendant une copie de sécurité ou un bilan demande confirmation (revue M10).
        .on_window_event(commandes_jouer::evenement_fenetre)
        .invoke_handler(tauri::generate_handler![
            commandes::identite_jlvi,
            // Pages Jouer et Profils.
            commandes_jouer::textes_jouer_profils,
            commandes_jouer::lister_profils,
            commandes_jouer::essayer_profil,
            commandes_jouer::lancer_partie,
            commandes_jouer::etat_partie,
            commandes_jouer::bilan_derniere_partie,
            // Pages de consultation, en lecture seule.
            commandes_lecture::historique_parties,
            commandes_lecture::detail_bilan,
            commandes_lecture::diagnostic_pc,
            commandes_lecture::journal_lanceur,
            commandes_lecture::chauffe_shaders,
            commandes_lecture::textes_interface,
            // Fin des pages de consultation.
            // Compléments de Jouer et de Shaders.
            commandes_partie::arreter_jeu,
            commandes_partie::dernier_bloc_partie,
            commandes_partie::preparer_shaders,
            commandes_partie::examiner_cache_shaders,
            commandes_partie::supprimer_cache_shaders,
            // Compléments de Bilans, Journal, Profils et À propos.
            commandes_gestion::comparer_profils,
            commandes_gestion::suivre_journal,
            commandes_gestion::copie_assainie,
            commandes_gestion::assistant_dossiers,
            commandes_gestion::progression_import,
            commandes_gestion::preparer_donnees,
            commandes_gestion::installer_module,
            commandes_gestion::modeles_de_profil,
            commandes_gestion::creer_profil,
            commandes_gestion::examiner_import_profil,
            commandes_gestion::importer_profil,
            commandes_gestion::enregistrer_paquet,
            commandes_gestion::sources_de_sauvegardes,
            commandes_gestion::choisir_source_de_sauvegardes,
            commandes_gestion::importer_sauvegardes,
            commandes_gestion::a_propos,
            commandes_gestion::textes_complements,
            // Fin des compléments.
            // Assistant d'import des sauvegardes d'un autre lanceur.
            commandes_import::textes_import,
            commandes_import::assistant_import,
            commandes_import::assistant_import_dossier,
            commandes_import::assistant_import_faire,
            // Fin de l'assistant d'import.
            // Page Machine et premier lancement.
            commandes_machine::textes_machine,
            commandes_machine::etat_configuration,
            commandes_machine::releve_machine,
            commandes_machine::proposer_configuration,
            commandes_machine::enregistrer_configuration,
            // Fin de la page Machine.
            // Page Paramètres.
            commandes_parametres::textes_parametres,
            commandes_parametres::parametres_schema,
            commandes_parametres::parametres_lire,
            commandes_parametres::parametres_lire_profil,
            commandes_parametres::parametres_modifier_reglage,
            commandes_parametres::parametres_reglage_par_defaut,
            commandes_parametres::parametres_modifier_profil,
            commandes_parametres::parametres_profil_par_defaut,
            commandes_parametres::parametres_modifier_lot,
            commandes_parametres::parametres_creer_profil,
            commandes_parametres::parametres_dupliquer_profil,
            commandes_parametres::parametres_renommer_profil,
            commandes_parametres::parametres_supprimer_profil,
            commandes_parametres::parametres_exporter,
            commandes_parametres::parametres_importer,
            // Fin de la page Paramètres.
            // Page Touches.
            commandes_touches::textes_touches,
            commandes_touches::lire_touches,
            commandes_touches::modifier_touche,
            commandes_touches::remettre_touches,
            commandes_touches::adapter_touches,
            commandes_touches::exporter_touches,
            commandes_touches::importer_touches,
            // Fin de la page Touches.
            // Page Dépendances.
            commandes_dependances::textes_dependances,
            commandes_dependances::dependances_profil,
            // Fin de la page Dépendances.
            // Page des versions (À propos).
            commandes_versions::page_des_versions,
            commandes_versions::ouvrir_page_des_versions,
            commandes_versions::verifier_telechargement,
            // Fin de la page des versions.
            // Testeurs du PortWatch Lab (src\commandes_lab.rs).
            commandes_lab::appliquer_protocole_lab,
            commandes_lab::rapport_lab,
            commandes_lab::preparation_lab,
            // Fin des testeurs du Lab.
            // Serveur Discord du projet (À propos et barre latérale).
            commandes_communaute::lien_discord,
            commandes_communaute::ouvrir_discord,
            // Fin du serveur Discord.
            // Mises à jour (src\commandes_mises_a_jour.rs).
            commandes_mises_a_jour::textes_mises_a_jour,
            commandes_mises_a_jour::etat_mises_a_jour,
            commandes_mises_a_jour::reglage_mises_a_jour,
            commandes_mises_a_jour::rechercher_mises_a_jour,
            commandes_mises_a_jour::telecharger_mise_a_jour,
            commandes_mises_a_jour::suivre_telechargement,
            commandes_mises_a_jour::annuler_telechargement,
            commandes_mises_a_jour::installer_mise_a_jour,
            commandes_mises_a_jour::mettre_a_jour_profil,
            commandes_mises_a_jour::ouvrir_nouveau_lanceur,
            // Fin des mises à jour.
            // Lanceur 0.4.0.
            commandes_outils::textes_outils,
            commandes_outils::qualites_machine,
            commandes_outils::appliquer_qualite,
            commandes_outils::etat_mode_diagnostic,
            commandes_outils::regler_mode_diagnostic,
            commandes_outils::verifications_pc,
            commandes_outils::dossier_rapport_propose,
            commandes_outils::preparer_rapport,
            commandes_outils::lister_mods,
            commandes_outils::activer_mod,
            commandes_outils::prise_en_charge_mods,
            commandes_outils::appliquer_schema_touches,
            commandes_outils::appliquer_variables_diagnostic,
            // Fin du lanceur 0.4.0.
        ])
        .setup(move |app| fenetre::creer(app, donnees_webview))
        .build(tauri::generate_context!());
    let application = match application {
        Ok(application) => application,
        Err(erreur) => {
            return erreur_de_demarrage(&texte_avec("erreur.interne", &[("detail", &erreur.to_string())]));
        }
    };
    application.run(move |app, evenement| {
        if let tauri::RunEvent::Exit = evenement {
            use tauri::Manager;
            if let Some(exe) = app.state::<commandes_mises_a_jour::EtatMisesAJour>().relance() {
                // Le verrou de la fenêtre unique est rendu d'abord : sinon le nouveau lanceur se croirait en double.
                drop(verrou.take());
                ouvrir_nouveau_lanceur(&exe);
            }
        }
    });
    ExitCode::SUCCESS
}

/// Lance le nouveau `jlvi-lanceur.exe` (vérifié par `mises_a_jour::verifier_nouveau_lanceur`), sans argument, dans
/// son dossier, sans shell ni élévation (son manifeste est `asInvoker`). Un échec est montré dans une boîte de message.
fn ouvrir_nouveau_lanceur(exe: &std::path::Path) {
    let dossier = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
    if let Err(erreur) = std::process::Command::new(exe).current_dir(dossier).spawn() {
        demarrage::message(
            &texte("app.titre"),
            &texte_avec(
                "maj.lanceur.echec",
                &[("fichier", &exe.display().to_string()), ("detail", &erreur.to_string())],
            ),
            Genre::Erreur,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jlvi_core::textes::existe;

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "app.nom",
            "app.titre",
            "app.deja_ouvert",
            "a_propos.version",
            "refus.administrateur",
            "aide.administrateur",
            "refus.racine",
            "raison.elevation_illisible",
            "raison.localappdata_absente",
            "raison.localappdata_relatif",
            "erreur.interne",
            "erreur.dll_systeme",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn refus_administrateur_en_francais() {
        let refus = texte_refus_administrateur();
        assert!(refus.starts_with("JLVI refuse de tourner en administrateur"));
        assert!(!refus.contains("[texte manquant"));
    }

    /// Relit la configuration embarquée : CSP sans origine distante, aucune fenêtre déclarée, pas d'installateur.
    #[test]
    fn configuration_tauri_sure() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let securite = &conf["app"]["security"];
        let csp = securite["csp"].as_str().expect("CSP absente");
        assert!(csp.starts_with("default-src 'self';"), "{csp}");
        for directive in csp.split(';') {
            for source in directive.split_whitespace().skip(1) {
                let locale = source.starts_with('\'') || source == "ipc:" || source == "http://ipc.localhost";
                assert!(locale, "source non locale dans la CSP : {source}");
            }
        }
        assert!(securite.get("devCsp").is_none(), "devCsp remplacerait la CSP en debug");
        assert!(securite.get("dangerousDisableAssetCspModification").is_none());
        assert_eq!(securite["capabilities"], serde_json::json!(["principale"]));
        assert_eq!(conf["app"]["windows"], serde_json::json!([]));
        assert!(conf["build"].get("devUrl").is_none(), "aucun serveur de développement");
        assert_eq!(conf["bundle"]["active"], serde_json::json!(false));
        assert!(conf.get("plugins").is_none(), "aucun plugin");
    }

    /// La seule capacité n'accorde que nos commandes, à la seule fenêtre principale, et jamais à une page distante.
    #[test]
    fn capacite_minimale() {
        let cap: serde_json::Value = serde_json::from_str(include_str!("../capabilities/principale.json")).unwrap();
        assert_eq!(cap["windows"], serde_json::json!([fenetre::ETIQUETTE]));
        let accordees: Vec<&str> = cap["permissions"]
            .as_array()
            .expect("liste de permissions")
            .iter()
            .map(|p| p.as_str().expect("permission sous forme de texte"))
            .collect();
        let mut attendues = vec!["allow-identite-jlvi".to_owned()];
        // Pages Jouer et Profils.
        attendues.extend(
            [
                "allow-textes-jouer-profils",
                "allow-lister-profils",
                "allow-essayer-profil",
                "allow-lancer-partie",
                "allow-etat-partie",
                "allow-bilan-derniere-partie",
            ]
            .map(str::to_owned),
        );
        // Pages de consultation, en lecture seule.
        attendues.extend(
            commandes_lecture::COMMANDES_LECTURE
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin des pages de consultation.
        // Compléments.
        attendues.extend(
            commandes_partie::COMMANDES_PARTIE
                .iter()
                .chain(commandes_gestion::COMMANDES_GESTION)
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin des compléments.
        // Assistant d'import des sauvegardes d'un autre lanceur.
        attendues.extend(
            commandes_import::COMMANDES_IMPORT
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin de l'assistant d'import.
        // Page Machine et premier lancement.
        attendues.extend(
            commandes_machine::COMMANDES_MACHINE
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin de la page Machine.
        // Page Paramètres.
        attendues.extend(
            commandes_parametres::COMMANDES_PARAMETRES
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin de la page Paramètres.
        // Page Touches.
        attendues.extend(
            commandes_touches::COMMANDES_TOUCHES
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin de la page Touches.
        // Page Dépendances et page des versions.
        attendues.extend(
            commandes_dependances::COMMANDES_DEPENDANCES
                .iter()
                .chain(commandes_versions::COMMANDES_VERSIONS)
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin de la page Dépendances et de la page des versions.
        // Testeurs du PortWatch Lab.
        attendues.extend(
            commandes_lab::COMMANDES_LAB
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Serveur Discord du projet.
        attendues.extend(
            commandes_communaute::COMMANDES_COMMUNAUTE
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin du serveur Discord.
        // Mises à jour.
        attendues.extend(
            commandes_mises_a_jour::COMMANDES_MISES_A_JOUR
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Fin des mises à jour.
        // Lanceur 0.4.0.
        attendues.extend(
            commandes_outils::COMMANDES_OUTILS
                .iter()
                .map(|commande| format!("allow-{}", commande.replace('_', "-"))),
        );
        // Même ordre que COMMANDES de build.rs (vérifié par une_permission_par_commande), sans doublon.
        assert_eq!(accordees, attendues, "permissions accordées");
        let mut triees = accordees.clone();
        triees.sort_unstable();
        triees.dedup();
        assert_eq!(triees.len(), accordees.len(), "permission en double");
        assert!(cap.get("remote").is_none());
        assert_ne!(cap["local"], serde_json::json!(false));
    }

    /// Chaque commande de `build.rs` a sa permission `allow-…` dans la capacité, et la capacité ne cite qu'elles :
    /// aucune permission de Tauri ni d'un plugin (fichiers, shell, fenêtre, réseau).
    #[test]
    fn une_permission_par_commande() {
        let build = include_str!("../build.rs");
        let debut = build.find("const COMMANDES").expect("COMMANDES absent de build.rs");
        let fin = debut + build[debut..].find("];").expect("fin de COMMANDES");
        let commandes: Vec<String> = build[debut..fin]
            .lines()
            .skip(1)
            .filter_map(|ligne| ligne.trim().strip_prefix('"'))
            .filter_map(|ligne| ligne.split('"').next())
            .map(|commande| format!("allow-{}", commande.replace('_', "-")))
            .collect();
        let cap: serde_json::Value = serde_json::from_str(include_str!("../capabilities/principale.json")).unwrap();
        let permissions: Vec<String> = cap["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|permission| permission.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(permissions, commandes);
        assert!(permissions.iter().all(|permission| !permission.contains(':')));
    }

    #[test]
    fn manifeste_windows_as_invoker() {
        let manifeste = include_str!("../jlvi-lanceur.manifest");
        assert_eq!(manifeste.matches("requestedExecutionLevel").count(), 1);
        assert!(manifeste.contains(r#"<requestedExecutionLevel level="asInvoker" uiAccess="false" />"#));
    }
}
