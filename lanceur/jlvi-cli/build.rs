//! Script de construction de `jlvi-launcher.exe` (revue de sécurité I4), pour la cible Windows MSVC seulement :
//!
//! - manifeste Windows `jlvi-launcher.manifest` embarqué dans l'exe (niveau `asInvoker`, jamais d'élévation demandée,
//!   règle S2) : `/MANIFEST:EMBED` et `/MANIFESTINPUT`, avec `/MANIFESTUAC:NO` pour que l'éditeur de liens n'ajoute
//!   pas un second `requestedExecutionLevel` à celui du fichier ;
//! - `/DEPENDENTLOADFLAG:0x800` (`LOAD_LIBRARY_SEARCH_SYSTEM32`) : les DLL importées par l'exe, résolues par Windows
//!   avant `main`, sont cherchées dans System32 seulement, jamais à côté de l'exe.
//!
//! Le chemin du manifeste ne sert qu'à l'édition de liens : seul son contenu entre dans l'exe.
//! `outils\verifier-binaires.ps1` relit l'exe construit.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=jlvi-launcher.manifest");
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !windows_msvc {
        return;
    }
    let dossier = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR est posé par cargo");
    let manifeste = Path::new(&dossier).join("jlvi-launcher.manifest");
    assert!(manifeste.is_file(), "jlvi-cli : {} absent", manifeste.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifeste.display());
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}
