//! Tests de `dependances.rs` : un faux paquet dans `%TEMP%`, avec de faux composants dont les empreintes sont
//! calculées ici (une table de test remplace celle de la couche). Rien n'est lancé ni téléchargé.

use std::fs;
use std::path::Path;

use super::*;
use crate::config::essais::DossierTemporaire;
use crate::d3d12::essais::{Dossier, faux_exe};
use crate::profils;
use crate::textes;

/// Profil dont le paquet est `paquet`, avec ces variables en plus.
fn profil(paquet: &Path, variables: &[(&str, &str)]) -> Profil {
    let mut lignes = vec![
        r#""LARP_CACHE_DIR": "{cache}""#.to_owned(),
        r#""LARP_DATA_DIR": "{donnees}""#.to_owned(),
    ];
    for (nom, valeur) in variables {
        lignes.push(format!("{}: {}", json(nom), json(valeur)));
    }
    let texte = format!(
        r#"{{
  "format": 1,
  "nom": "DEP",
  "libelle": "Essai des dépendances",
  "paquet": {{
    "dossier": {dossier},
    "exe": "bin\\larp.exe",
    "famille": "jlvi",
    "sha256_debut": "0123456789abcdef"
  }},
  "jeu": "X:\\Jeu",
  "donnees": "X:\\copies\\dep",
  "source_des_sauvegardes": "X:\\Jeu\\data",
  "cache": "X:\\caches\\dep",
  "variables": {{ {variables} }},
  "arguments": ["run", "{{jeu}}\\game_scarlett_master.exe", "--execute", "--console", "series-s"]
}}"#,
        dossier = json(&paquet.display().to_string()),
        variables = lignes.join(", ")
    );
    profils::lire_texte(&texte, Path::new("DEP.json")).expect("profil d'essai")
}

fn json(texte: &str) -> String {
    serde_json::to_string(texte).unwrap()
}

/// Empreinte en majuscules, comme dans `get-runtimes.ps1`.
fn sha(octets: &[u8]) -> &'static str {
    Box::leak(
        Empreinte::des_octets(octets)
            .complete()
            .to_ascii_uppercase()
            .into_boxed_str(),
    )
}

/// Table de test : D3D12 (un fichier), un composant de deux fichiers dans `deux\` avec sa variable, un composant
/// à côté de l'exe.
fn table() -> Vec<Runtime> {
    let fichiers_deux: &'static [FichierRuntime] = Box::leak(
        vec![
            FichierRuntime {
                nom: "un.dll",
                sha256: sha(b"un"),
            },
            FichierRuntime {
                nom: "deux.dll",
                sha256: sha(b"deux"),
            },
        ]
        .into_boxed_slice(),
    );
    let fichiers_d3d12: &'static [FichierRuntime] = Box::leak(
        vec![FichierRuntime {
            nom: "D3D12Core.dll",
            sha256: sha(b"d3d12"),
        }]
        .into_boxed_slice(),
    );
    let fichiers_sdl: &'static [FichierRuntime] = Box::leak(
        vec![FichierRuntime {
            nom: "SDL3.dll",
            sha256: sha(b"sdl"),
        }]
        .into_boxed_slice(),
    );
    vec![
        Runtime {
            id: "d3d12",
            composant: "D3D12",
            libelle: "Agility",
            sous_dossier: Some("D3D12"),
            variable: None,
            fichiers: fichiers_d3d12,
        },
        Runtime {
            id: "dlss",
            composant: "DLSS",
            libelle: "Deux fichiers",
            sous_dossier: Some("deux"),
            variable: Some("LARP_DLSS_PATH"),
            fichiers: fichiers_deux,
        },
        Runtime {
            id: "sdl3",
            composant: "SDL3",
            libelle: "SDL",
            sous_dossier: None,
            variable: None,
            fichiers: fichiers_sdl,
        },
    ]
}

/// Faux paquet : `bin\larp.exe` (qui demande le runtime D3D12 du paquet si `d3d12`), sans aucun composant.
fn paquet(nom: &str, d3d12: bool) -> (DossierTemporaire, std::path::PathBuf) {
    let dossier = DossierTemporaire::nouveau(nom);
    let bin = dossier.chemin().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let exe = if d3d12 {
        faux_exe(true, &["D3D12SDKVersion", "D3D12SDKPath"], Dossier::Texte(r".\D3D12\"))
    } else {
        faux_exe(true, &["autre"], Dossier::Texte(""))
    };
    fs::write(bin.join("larp.exe"), exe).unwrap();
    (dossier, bin)
}

const SCRIPT: &str = r#"[CmdletBinding(SupportsShouldProcess)]
param(
    [string]$Destination = (Join-Path $PSScriptRoot '..'),
    [ValidateSet('D3D12', 'DLSS', 'DLSSRR', 'Streamline', 'MFG', 'FSR', 'XeSS', 'SDL3')]
    [string[]]$Components = @('D3D12', 'DLSS'),
    [switch]$Help
)
"#;

fn composant<'a>(examen: &'a Examen, id: &str) -> &'a EtatComposant {
    examen.composants.iter().find(|c| c.id == id).unwrap()
}

#[test]
fn paquet_vide_tout_absent_et_d3d12_demande_par_l_exe() {
    let (dossier, bin) = paquet("dep-vide", true);
    let p = profil(dossier.chemin(), &[]);
    let examen = examiner_avec(&p, Path::new(r"X:\JLVI"), &table());
    let d3d12 = composant(&examen, "d3d12");
    assert_eq!(d3d12.etat, Etat::Absent);
    assert!(d3d12.demande, "l'exe exporte D3D12SDKVersion");
    assert_eq!(d3d12.dossier, bin.join("D3D12").display().to_string());
    let dlss = composant(&examen, "dlss");
    assert_eq!(dlss.etat, Etat::Absent);
    assert!(!dlss.demande);
    assert_eq!(dlss.dossier, bin.join("deux").display().to_string());
    assert_eq!(composant(&examen, "sdl3").dossier, bin.display().to_string());
    assert_eq!(examen.a_completer, 1);
    assert_eq!(examen.dossier_exe, bin.display().to_string());
    // Sans script dans le paquet : aucune commande, rien d'inventé.
    assert_eq!(examen.script, None);
    assert_eq!(examen.commande_necessaire, None);
    assert_eq!(examen.commande_complete, None);
    for c in &examen.composants {
        assert!(!c.texte_etat.contains("[texte manquant"), "{}", c.texte_etat);
        assert!(!c.raison.contains("[texte manquant"), "{}", c.raison);
    }
}

#[test]
fn exe_sans_runtime_d3d12_non_demande() {
    let (dossier, _bin) = paquet("dep-sans-d3d12", false);
    let p = profil(dossier.chemin(), &[]);
    let examen = examiner_avec(&p, Path::new(r"X:\JLVI"), &table());
    let d3d12 = composant(&examen, "d3d12");
    assert_eq!(d3d12.etat, Etat::NonDemande);
    assert!(!d3d12.demande);
    assert_eq!(examen.a_completer, 0);
    assert_eq!(examen.resume, textes::texte("dependances.resume.complet"));
}

#[test]
fn conforme_autre_version_et_incomplet() {
    let (dossier, bin) = paquet("dep-etats", true);
    fs::create_dir_all(bin.join("D3D12")).unwrap();
    fs::write(bin.join("D3D12").join("D3D12Core.dll"), b"d3d12").unwrap();
    fs::create_dir_all(bin.join("deux")).unwrap();
    fs::write(bin.join("deux").join("un.dll"), b"un").unwrap();
    fs::write(bin.join("SDL3.dll"), b"autre version").unwrap();
    let p = profil(dossier.chemin(), &[("LARP_UPSCALER", "dlss"), ("LARP_DS_SDL", "1")]);
    let examen = examiner_avec(&p, Path::new(r"X:\JLVI"), &table());

    let d3d12 = composant(&examen, "d3d12");
    assert_eq!(d3d12.etat, Etat::Conforme);
    assert_eq!(
        d3d12.fichiers[0].empreinte.as_deref(),
        Some(&sha(b"d3d12").to_ascii_lowercase()[..16])
    );

    let dlss = composant(&examen, "dlss");
    assert_eq!(dlss.etat, Etat::Incomplet);
    assert!(dlss.demande);
    assert!(dlss.raison.contains("LARP_UPSCALER"), "{}", dlss.raison);
    assert!(
        dlss.texte_etat.contains('1') && dlss.texte_etat.contains('2'),
        "{}",
        dlss.texte_etat
    );
    assert_eq!(dlss.fichiers[0].conforme, Some(true));
    assert!(!dlss.fichiers[1].present);

    let sdl = composant(&examen, "sdl3");
    assert_eq!(sdl.etat, Etat::AutreVersion);
    assert!(sdl.demande);
    assert_eq!(sdl.fichiers[0].conforme, Some(false));

    // DLSS incomplet et SDL3 d'une autre version : deux composants demandés à compléter.
    assert_eq!(examen.a_completer, 2);
    assert!(examen.resume.contains('2'), "{}", examen.resume);
}

#[test]
fn dossier_donne_par_la_variable_du_profil() {
    let (dossier, bin) = paquet("dep-variable", false);
    let ailleurs = dossier.chemin().join("ailleurs");
    fs::create_dir_all(&ailleurs).unwrap();
    fs::write(ailleurs.join("un.dll"), b"un").unwrap();
    fs::write(ailleurs.join("deux.dll"), b"deux").unwrap();
    let p = profil(dossier.chemin(), &[("LARP_DLSS_PATH", r"{paquet}\ailleurs")]);
    let examen = examiner_avec(&p, Path::new(r"X:\JLVI"), &table());
    let dlss = composant(&examen, "dlss");
    assert_eq!(dlss.dossier, ailleurs.display().to_string());
    assert_eq!(dlss.variable.as_deref(), Some("LARP_DLSS_PATH"));
    assert_eq!(dlss.etat, Etat::Conforme);
    assert!(!bin.join("deux").exists());
}

#[test]
fn commandes_avec_le_script_du_paquet_seulement_ce_qui_manque() {
    let (dossier, bin) = paquet("dep-script", true);
    fs::create_dir_all(dossier.chemin().join("scripts")).unwrap();
    let script = dossier.chemin().join(SCRIPT_RUNTIMES);
    fs::write(&script, SCRIPT).unwrap();
    // SDL3 d'une autre version : seulement dans la commande complète.
    fs::write(bin.join("SDL3.dll"), b"autre version").unwrap();
    let p = profil(dossier.chemin(), &[("LARP_UPSCALER", "dlss")]);
    let examen = examiner_avec(&p, Path::new(r"X:\JLVI"), &table());
    assert_eq!(examen.script.as_deref(), Some(script.display().to_string().as_str()));
    let attendu = |composants: &str| {
        format!(
            "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\" -Destination \"{}\" -Components {composants}",
            script.display(),
            bin.display()
        )
    };
    assert_eq!(examen.commande_necessaire, Some(attendu("D3D12,DLSS")));
    assert_eq!(examen.commande_complete, Some(attendu("D3D12,DLSS,SDL3")));

    // Tout est là : aucune commande.
    fs::create_dir_all(bin.join("D3D12")).unwrap();
    fs::write(bin.join("D3D12").join("D3D12Core.dll"), b"d3d12").unwrap();
    fs::create_dir_all(bin.join("deux")).unwrap();
    fs::write(bin.join("deux").join("un.dll"), b"un").unwrap();
    fs::write(bin.join("deux").join("deux.dll"), b"deux").unwrap();
    fs::write(bin.join("SDL3.dll"), b"sdl").unwrap();
    let examen = examiner_avec(&p, Path::new(r"X:\JLVI"), &table());
    assert_eq!(examen.commande_necessaire, None);
    assert_eq!(examen.commande_complete, None);
    assert_eq!(examen.a_completer, 0);
}

#[test]
fn script_lu_comme_une_donnee() {
    assert_eq!(
        parametres_du_script(SCRIPT),
        Some((
            ["D3D12", "DLSS", "DLSSRR", "Streamline", "MFG", "FSR", "XeSS", "SDL3"]
                .map(str::to_owned)
                .to_vec(),
            true
        ))
    );
    // Un nom qui n'est pas fait de lettres et de chiffres n'est jamais repris dans une commande.
    let piege = "[ValidateSet('DLSS', 'X;Remove-Item C:\\', 'a b')]\n[string[]]$Components";
    assert_eq!(parametres_du_script(piege), Some((vec!["DLSS".to_owned()], false)));
    assert_eq!(parametres_du_script("param([string]$Destination)"), None);
    assert_eq!(parametres_du_script("[ValidateSet()] $Components"), None);
}

#[test]
fn generation_d_images_et_raisons() {
    let (dossier, _bin) = paquet("dep-raisons", false);
    let table = RUNTIMES;
    let examen = examiner_avec(
        &profil(
            dossier.chemin(),
            &[
                ("LARP_UPSCALER", "fsr"),
                ("LARP_FRAME_GENERATOR", "dlss"),
                ("LARP_FRAME_GENERATION", "2x"),
                ("LARP_RR", "on"),
            ],
        ),
        Path::new(r"X:\JLVI"),
        table,
    );
    let demandes: Vec<&str> = examen
        .composants
        .iter()
        .filter(|c| c.demande)
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(demandes, ["dlssrr", "streamline", "fsr"]);
    // Générateur choisi mais génération coupée : Streamline n'est pas demandé.
    let examen = examiner_avec(
        &profil(
            dossier.chemin(),
            &[("LARP_FRAME_GENERATOR", "dlss"), ("LARP_FRAME_GENERATION", "off")],
        ),
        Path::new(r"X:\JLVI"),
        table,
    );
    assert!(!composant(&examen, "streamline").demande);
    assert_eq!(
        composant(&examen, "streamline").raison,
        textes::texte("dependances.raison.facultatif")
    );
}

/// La table de la couche : identifiants uniques, chaque utilité a son texte, empreintes de 64 caractères
/// hexadécimaux, aucun composant de code tiers (S5).
#[test]
fn table_de_la_couche_bien_formee() {
    let mut ids: Vec<&str> = RUNTIMES.iter().map(|r| r.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), RUNTIMES.len());
    for runtime in RUNTIMES {
        assert!(
            textes::existe(&format!("dependances.utilite.{}", runtime.id)),
            "{}",
            runtime.id
        );
        assert!(
            !matches!(runtime.composant, "MFG" | "DLSSINT8"),
            "code tiers : {}",
            runtime.composant
        );
        assert!(!runtime.fichiers.is_empty());
        for fichier in runtime.fichiers {
            assert_eq!(fichier.sha256.len(), 64, "{}", fichier.nom);
            assert!(fichier.sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{}", fichier.nom);
            assert!(fichier.nom.to_ascii_lowercase().ends_with(".dll"), "{}", fichier.nom);
        }
        if let Some(variable) = runtime.variable {
            assert!(crate::edition::variable_connue(variable).is_some(), "{variable}");
        }
    }
}
