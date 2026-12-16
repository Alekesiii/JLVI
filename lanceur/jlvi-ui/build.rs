//! Script de construction de `jlvi-lanceur.exe` (tâche T30).
//!
//! - Manifeste Windows `jlvi-lanceur.manifest` : niveau `asInvoker`, jamais d'élévation demandée (règle S2), et
//!   contrôles communs v6 comme le manifeste par défaut de Tauri.
//! - `/DEPENDENTLOADFLAG:0x800` (`LOAD_LIBRARY_SEARCH_SYSTEM32`, revue de sécurité I4) : les DLL importées par l'exe
//!   (dont `dwmapi.dll`, qui n'est pas une KnownDLL), résolues par Windows avant `main`, sont cherchées dans System32
//!   seulement, jamais à côté de l'exe. `outils\verifier-binaires.ps1` relit l'exe construit.
//! - Manifeste des commandes de l'application : chaque commande Rust reçoit une permission `allow-…`, et la page
//!   n'appelle que celles que `capabilities\principale.json` accorde.
//! - Configuration, CSP et capacités relues dans `tauri.conf.json` et `capabilities\`.
//! - `ui\dist` (clé `frontendDist`) : s'il manque, comme dans un clone neuf sans Node, il est rempli avec
//!   `ui\public` et un `main.js` de remplacement qui dit que l'interface n'est pas construite. Sans cela,
//!   `tauri::generate_context!` refuse de compiler et `cargo test --workspace` échoue. `pnpm build` dans `ui\`
//!   vide le dossier et le remplace par la vraie interface.

use std::fs;
use std::path::Path;

/// Commandes Rust exposées à la page : la liste doit suivre `tauri::generate_handler!` dans `src\main.rs`.
const COMMANDES: &[&str] = &[
    "identite_jlvi",
    // Pages Jouer et Profils (src\commandes_jouer.rs).
    "textes_jouer_profils",
    "lister_profils",
    "essayer_profil",
    "lancer_partie",
    "etat_partie",
    "bilan_derniere_partie",
    // Pages de consultation, en lecture seule (src\commandes_lecture.rs).
    "historique_parties",
    "detail_bilan",
    "diagnostic_pc",
    "journal_lanceur",
    "chauffe_shaders",
    "textes_interface",
    // Fin des pages de consultation.
    // Compléments de Jouer et de Shaders (src\commandes_partie.rs).
    "arreter_jeu",
    "dernier_bloc_partie",
    "preparer_shaders",
    "examiner_cache_shaders",
    "supprimer_cache_shaders",
    // Compléments de Bilans, Journal, Profils et À propos (src\commandes_gestion.rs).
    "comparer_profils",
    "suivre_journal",
    "copie_assainie",
    "assistant_dossiers",
    "progression_import",
    "preparer_donnees",
    "installer_module",
    "modeles_de_profil",
    "creer_profil",
    "examiner_import_profil",
    "importer_profil",
    "enregistrer_paquet",
    "sources_de_sauvegardes",
    "choisir_source_de_sauvegardes",
    "importer_sauvegardes",
    "a_propos",
    "textes_complements",
    // Fin des compléments.
    // Assistant d'import des sauvegardes d'un autre lanceur (src\commandes_import.rs).
    "textes_import",
    "assistant_import",
    "assistant_import_dossier",
    "assistant_import_faire",
    // Fin de l'assistant d'import.
    // Page Machine et premier lancement (src\commandes_machine.rs).
    "textes_machine",
    "etat_configuration",
    "releve_machine",
    "proposer_configuration",
    "enregistrer_configuration",
    // Fin de la page Machine.
    // Page Paramètres (src\commandes_parametres.rs).
    "textes_parametres",
    "parametres_schema",
    "parametres_lire",
    "parametres_lire_profil",
    "parametres_modifier_reglage",
    "parametres_reglage_par_defaut",
    "parametres_modifier_profil",
    "parametres_profil_par_defaut",
    "parametres_modifier_lot",
    "parametres_creer_profil",
    "parametres_dupliquer_profil",
    "parametres_renommer_profil",
    "parametres_supprimer_profil",
    "parametres_exporter",
    "parametres_importer",
    // Fin de la page Paramètres.
    // Page Touches (src\commandes_touches.rs).
    "textes_touches",
    "lire_touches",
    "modifier_touche",
    "remettre_touches",
    "adapter_touches",
    "exporter_touches",
    "importer_touches",
    // Fin de la page Touches.
    // Page Dépendances (src\commandes_dependances.rs).
    "textes_dependances",
    "dependances_profil",
    // Fin de la page Dépendances.
    // Page des versions, dans À propos (src\commandes_versions.rs).
    "page_des_versions",
    "ouvrir_page_des_versions",
    "verifier_telechargement",
    // Fin de la page des versions.
    // Testeurs du PortWatch Lab (src\commandes_lab.rs).
    "appliquer_protocole_lab",
    "rapport_lab",
    "preparation_lab",
    // Fin des testeurs du Lab.
    // Serveur Discord du projet, dans À propos et la barre latérale (src\commandes_communaute.rs).
    "lien_discord",
    "ouvrir_discord",
    // Fin du serveur Discord.
    // Mises à jour depuis le dépôt GitHub public (src\commandes_mises_a_jour.rs).
    "textes_mises_a_jour",
    "etat_mises_a_jour",
    "reglage_mises_a_jour",
    "rechercher_mises_a_jour",
    "telecharger_mise_a_jour",
    "suivre_telechargement",
    "annuler_telechargement",
    "installer_mise_a_jour",
    "mettre_a_jour_profil",
    "ouvrir_nouveau_lanceur",
    // Fin des mises à jour.
    // Lanceur 0.4.0 : qualité selon le matériel, mode diagnostic, rapport, vérifications du PC, mods, schémas de
    // touches, préréglages de diagnostic (src\commandes_outils.rs).
    "textes_outils",
    "qualites_machine",
    "appliquer_qualite",
    "etat_mode_diagnostic",
    "regler_mode_diagnostic",
    "verifications_pc",
    "dossier_rapport_propose",
    "preparer_rapport",
    "lister_mods",
    "activer_mod",
    "prise_en_charge_mods",
    "appliquer_schema_touches",
    "appliquer_variables_diagnostic",
    // Fin du lanceur 0.4.0.
];

/// Première ligne du `main.js` de remplacement : la construction d'une version publiée la cherche pour refuser
/// une interface non construite.
const MARQUE_REMPLACEMENT: &str = "// JLVI : page de remplacement écrite par jlvi-ui/build.rs (ui/dist manquait).";

const MAIN_JS_REMPLACEMENT: &str = "\
// JLVI : page de remplacement écrite par jlvi-ui/build.rs (ui/dist manquait).
// Pour la vraie interface : dans ui/, lancer « pnpm install » puis « pnpm build », puis recompiler jlvi-ui.
document.body.textContent =
  \"Interface non construite : dans le dossier ui, lancez « pnpm build », puis recompilez jlvi-ui.\";
";

fn copier_dossier(source: &Path, cible: &Path) {
    fs::create_dir_all(cible).unwrap_or_else(|e| panic!("jlvi-ui : création de {} impossible : {e}", cible.display()));
    let entrees =
        fs::read_dir(source).unwrap_or_else(|e| panic!("jlvi-ui : lecture de {} impossible : {e}", source.display()));
    for entree in entrees {
        let entree = entree.unwrap_or_else(|e| panic!("jlvi-ui : lecture de {} impossible : {e}", source.display()));
        let chemin = entree.path();
        let destination = cible.join(entree.file_name());
        if chemin.is_dir() {
            copier_dossier(&chemin, &destination);
        } else {
            fs::copy(&chemin, &destination)
                .unwrap_or_else(|e| panic!("jlvi-ui : copie de {} impossible : {e}", chemin.display()));
        }
    }
}

/// Remplit `ui\dist` s'il n'a pas de page d'accueil ; ne touche jamais à un `ui\dist` déjà construit.
fn preparer_dist_si_absent() {
    let crate_ui = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR est posé par cargo");
    let ui = Path::new(&crate_ui).join("..").join("ui");
    let dist = ui.join("dist");
    println!("cargo:rerun-if-changed={}", ui.join("public").display());
    println!("cargo:rerun-if-changed={}", dist.join("index.html").display());
    if dist.join("index.html").is_file() {
        return;
    }
    copier_dossier(&ui.join("public"), &dist);
    let main_js = dist.join("main.js");
    if !main_js.exists() {
        fs::write(&main_js, MAIN_JS_REMPLACEMENT)
            .unwrap_or_else(|e| panic!("jlvi-ui : écriture de {} impossible : {e}", main_js.display()));
    }
    debug_assert!(MAIN_JS_REMPLACEMENT.starts_with(MARQUE_REMPLACEMENT));
    println!(
        "cargo:warning=jlvi-ui : ui/dist manquait ; page de remplacement écrite. Vraie interface : pnpm build dans ui/."
    );
}

fn main() {
    println!("cargo:rerun-if-changed=jlvi-lanceur.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    preparer_dist_si_absent();
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("jlvi-lanceur.manifest"));
    let attributs = tauri_build::Attributes::new()
        .windows_attributes(windows)
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDES));
    if let Err(erreur) = tauri_build::try_build(attributs) {
        panic!("jlvi-ui : échec de tauri-build : {erreur:#}");
    }
}
