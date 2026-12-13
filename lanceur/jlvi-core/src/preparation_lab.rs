//! Vérification avant la partie pour les testeurs du PortWatch Lab, en lecture seule, chaque problème avec sa
//! solution en clair :
//! - **runtime Visual C++ 2015-2022 x64** : `vcruntime140.dll`, `vcruntime140_1.dll` et `msvcp140.dll` dans System32 ;
//! - **runtime D3D12 Agility à côté de la couche** : `D3D12Core.dll` là où l'exe du paquet le demande
//!   ([`crate::d3d12`]) ; sinon `scripts\get-runtimes.ps1` du paquet, à lancer soi-même ;
//! - **sortie 3840x2160** : un mode 3840x2160 dans la liste des modes de l'écran principal, sinon DSR (NVIDIA) ou VSR
//!   (AMD), le sur-échantillonnage du pilote que le protocole permet ;
//! - **place pour le cache des shaders** : la place libre du disque du cache du profil, contre `place_libre_minimum_go`
//!   de `jlvi.json` (le seuil de la garde de la place) ;
//! - **processeur AVX2**.
//!
//! [`juger`] est pur (testé sur des constats inventés) ; [`relever`] lit le système : existence de fichiers, en-tête
//! de l'exe du paquet, modes de l'écran (`EnumDisplaySettingsW`), place libre, CPUID. Rien n'est écrit, lancé ni
//! téléchargé.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::Config;
use crate::d3d12::{self, EtatRuntime};
use crate::diagnostic;
use crate::gardes;
use crate::machine;
use crate::profils::Profil;
use crate::textes::{texte, texte_avec};

/// DLL du runtime Visual C++ 2015-2022 x64 cherchées dans System32.
pub const DLL_VISUAL_CPP: [&str; 3] = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"];

/// Ce que le système a montré.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constats {
    /// DLL de [`DLL_VISUAL_CPP`] absentes de System32 ; `None` si System32 ne se trouve pas.
    pub dll_manquantes: Option<Vec<String>>,
    /// Runtime D3D12 du paquet ; `None` sans profil.
    pub runtime_d3d12: Option<EtatRuntime>,
    /// Le paquet a `scripts\get-runtimes.ps1`.
    pub script_runtimes: Option<PathBuf>,
    /// Modes de l'écran principal (largeur, hauteur) ; `None` s'ils ne se lisent pas.
    pub modes: Option<Vec<(u32, u32)>>,
    /// Place libre du disque du cache, en octets, et ce disque ; `None` sans profil ou si elle ne se lit pas.
    pub place_cache: Option<(u64, PathBuf)>,
    /// Place minimale, en Go.
    pub place_minimum_go: u64,
    /// AVX2 ; `None` s'il ne se lit pas.
    pub avx2: Option<bool>,
}

/// État d'un point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Etat {
    Pret,
    AFaire,
    Inconnu,
}

/// Un point de la vérification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Point {
    /// `visual_cpp`, `d3d12`, `sortie_4k`, `place`, `avx2`.
    pub id: &'static str,
    pub etat: Etat,
    /// Ce qui est vu.
    pub texte: String,
    /// La solution en clair, quand il y a quelque chose à faire (ou à vérifier).
    pub solution: Option<String>,
}

/// Les points, dans l'ordre de la vérification.
pub fn juger(constats: &Constats) -> Vec<Point> {
    let mut points = Vec::new();
    let mut point = |id, etat, texte: String, solution: Option<String>| {
        points.push(Point {
            id,
            etat,
            texte,
            solution,
        })
    };

    match &constats.dll_manquantes {
        Some(manquantes) if manquantes.is_empty() => {
            point("visual_cpp", Etat::Pret, texte("preparation_lab.vcpp.ok"), None)
        }
        Some(manquantes) => point(
            "visual_cpp",
            Etat::AFaire,
            texte_avec("preparation_lab.vcpp.manque", &[("liste", &manquantes.join(", "))]),
            Some(texte("preparation_lab.vcpp.solution")),
        ),
        None => point(
            "visual_cpp",
            Etat::Inconnu,
            texte("preparation_lab.vcpp.inconnu"),
            Some(texte("preparation_lab.vcpp.solution")),
        ),
    }

    let script = constats
        .script_runtimes
        .as_ref()
        .map(|chemin| chemin.display().to_string());
    let solution_d3d12 = || match &script {
        Some(chemin) => texte_avec("preparation_lab.d3d12.solution_script", &[("chemin", chemin)]),
        None => texte("preparation_lab.d3d12.solution"),
    };
    match &constats.runtime_d3d12 {
        None => point("d3d12", Etat::Inconnu, texte("preparation_lab.d3d12.sans_profil"), None),
        Some(EtatRuntime::NonDemande) => point("d3d12", Etat::Pret, texte("preparation_lab.d3d12.windows"), None),
        Some(EtatRuntime::Present(chemin)) => point(
            "d3d12",
            Etat::Pret,
            texte_avec("preparation_lab.d3d12.ok", &[("chemin", &chemin.display().to_string())]),
            None,
        ),
        Some(EtatRuntime::Absent(chemin)) => point(
            "d3d12",
            Etat::AFaire,
            texte_avec(
                "preparation_lab.d3d12.manque",
                &[("chemin", &chemin.display().to_string())],
            ),
            Some(solution_d3d12()),
        ),
        Some(EtatRuntime::Inconnu) => point(
            "d3d12",
            Etat::Inconnu,
            texte("preparation_lab.d3d12.inconnu"),
            Some(solution_d3d12()),
        ),
    }

    match &constats.modes {
        Some(modes) if modes.contains(&crate::protocole_lab::SORTIE_PIXELS) => {
            point("sortie_4k", Etat::Pret, texte("preparation_lab.sortie.ok"), None);
        }
        Some(modes) => {
            let plus_grand = modes.iter().copied().max_by_key(|&(l, h)| u64::from(l) * u64::from(h));
            let plus_grand =
                plus_grand.map_or_else(|| texte("rapport_lab.valeur.inconnu"), |(l, h)| format!("{l}x{h}"));
            point(
                "sortie_4k",
                Etat::AFaire,
                texte_avec("preparation_lab.sortie.manque", &[("taille_sortie", &plus_grand)]),
                Some(texte("preparation_lab.sortie.solution")),
            );
        }
        None => point(
            "sortie_4k",
            Etat::Inconnu,
            texte("preparation_lab.sortie.inconnu"),
            Some(texte("preparation_lab.sortie.solution")),
        ),
    }

    let minimum = constats.place_minimum_go;
    match &constats.place_cache {
        Some((libre, disque)) => {
            let libre_go = (libre >> 30).to_string();
            let disque = disque.display().to_string();
            let parametres = [
                ("libre_go", libre_go.as_str()),
                ("disque", disque.as_str()),
                ("minimum_go", &minimum.to_string()),
            ];
            if *libre >= minimum.saturating_mul(1 << 30) {
                point(
                    "place",
                    Etat::Pret,
                    texte_avec("preparation_lab.place.ok", &parametres),
                    None,
                );
            } else {
                point(
                    "place",
                    Etat::AFaire,
                    texte_avec("preparation_lab.place.manque", &parametres),
                    Some(texte_avec("preparation_lab.place.solution", &parametres)),
                );
            }
        }
        None => point("place", Etat::Inconnu, texte("preparation_lab.place.inconnu"), None),
    }

    match constats.avx2 {
        Some(true) => point("avx2", Etat::Pret, texte("preparation_lab.avx2.ok"), None),
        Some(false) => point(
            "avx2",
            Etat::AFaire,
            texte("preparation_lab.avx2.manque"),
            Some(texte("preparation_lab.avx2.solution")),
        ),
        None => point("avx2", Etat::Inconnu, texte("preparation_lab.avx2.inconnu"), None),
    }
    points
}

/// Les DLL de [`DLL_VISUAL_CPP`] absentes de ce dossier (System32).
pub fn dll_absentes(system32: &Path) -> Vec<String> {
    DLL_VISUAL_CPP
        .iter()
        .filter(|dll| !system32.join(dll).is_file())
        .map(|dll| (*dll).to_owned())
        .collect()
}

/// System32 de ce Windows (`%SystemRoot%\System32`), s'il existe.
fn system32() -> Option<PathBuf> {
    let racine = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir"))?;
    let dossier = PathBuf::from(racine).join("System32");
    dossier.is_dir().then_some(dossier)
}

/// Place libre du premier dossier existant en remontant depuis `chemin` (le cache peut ne pas exister encore).
fn place_du_disque(chemin: &Path) -> Option<(u64, PathBuf)> {
    chemin
        .ancestors()
        .find_map(|dossier| diagnostic::place_libre(dossier).map(|libre| (libre, dossier.to_path_buf())))
}

/// Relève ce PC, et le paquet et le cache du profil s'il est donné. Lecture seule.
pub fn relever(profil: Option<&Profil>, config: Option<&Config>) -> Constats {
    let mut constats = Constats {
        dll_manquantes: system32().map(|dossier| dll_absentes(&dossier)),
        modes: modes_de_l_ecran(),
        avx2: machine::processeur().avx2,
        place_minimum_go: config.map_or(20, |config| config.place_libre_minimum_go),
        ..Constats::default()
    };
    if let (Some(profil), Some(config)) = (profil, config) {
        let exe = gardes::exe_du_paquet(profil);
        constats.runtime_d3d12 = Some(d3d12::etat_runtime(&exe));
        let script = Path::new(&profil.paquet.dossier).join(crate::dependances::SCRIPT_RUNTIMES);
        constats.script_runtimes = script.is_file().then_some(script);
        constats.place_cache = place_du_disque(&profil.chemin_cache(&config.racine));
    }
    constats
}

/// Modes de l'écran principal (`EnumDisplaySettingsW` sur l'écran par défaut, rang par rang), sans doublon.
#[cfg(windows)]
pub fn modes_de_l_ecran() -> Option<Vec<(u32, u32)>> {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, EnumDisplaySettingsW};

    let mut modes: Vec<(u32, u32)> = Vec::new();
    for rang in 0..4096_u32 {
        // SAFETY: structure de données simple, remplie de zéros, sa taille donnée dans `dmSize`.
        let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
        mode.dmSize = u16::try_from(std::mem::size_of::<DEVMODEW>()).ok()?;
        // SAFETY: nom d'écran nul (l'écran du fil), rang de mode, structure à nous.
        let lu = unsafe { EnumDisplaySettingsW(std::ptr::null(), rang, &mut mode) } != 0;
        if !lu {
            break;
        }
        let taille = (mode.dmPelsWidth, mode.dmPelsHeight);
        if taille.0 > 0 && taille.1 > 0 && !modes.contains(&taille) {
            modes.push(taille);
        }
    }
    (!modes.is_empty()).then_some(modes)
}

#[cfg(not(windows))]
pub fn modes_de_l_ecran() -> Option<Vec<(u32, u32)>> {
    None
}

/// Les points en lignes : état, texte, puis la solution en retrait.
pub fn lignes(points: &[Point]) -> Vec<String> {
    let mut lignes = Vec::new();
    for point in points {
        let cle = match point.etat {
            Etat::Pret => "preparation_lab.marque.pret",
            Etat::AFaire => "preparation_lab.marque.a_faire",
            Etat::Inconnu => "preparation_lab.marque.inconnu",
        };
        lignes.push(texte_avec(cle, &[("detail", &point.texte)]));
        if let Some(solution) = &point.solution {
            lignes.push(format!("  {solution}"));
        }
    }
    lignes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tout_va_bien() -> Constats {
        Constats {
            dll_manquantes: Some(Vec::new()),
            runtime_d3d12: Some(EtatRuntime::Present(PathBuf::from(
                r"X:\paquet\bin\D3D12\D3D12Core.dll",
            ))),
            script_runtimes: None,
            modes: Some(vec![(1920, 1080), (3840, 2160)]),
            place_cache: Some((100 << 30, PathBuf::from(r"D:\"))),
            place_minimum_go: 20,
            avx2: Some(true),
        }
    }

    #[test]
    fn tout_est_pret() {
        let points = juger(&tout_va_bien());
        let ids: Vec<&str> = points.iter().map(|p| p.id).collect();
        assert_eq!(ids, ["visual_cpp", "d3d12", "sortie_4k", "place", "avx2"]);
        assert!(
            points.iter().all(|p| p.etat == Etat::Pret && p.solution.is_none()),
            "{points:?}"
        );
        assert_eq!(lignes(&points).len(), 5);
    }

    #[test]
    fn chaque_probleme_avec_sa_solution() {
        let constats = Constats {
            dll_manquantes: Some(vec!["msvcp140.dll".to_owned()]),
            runtime_d3d12: Some(EtatRuntime::Absent(PathBuf::from(r"X:\paquet\bin\D3D12\D3D12Core.dll"))),
            script_runtimes: Some(PathBuf::from(r"X:\paquet\scripts\get-runtimes.ps1")),
            modes: Some(vec![(1920, 1080), (2560, 1440)]),
            place_cache: Some((5 << 30, PathBuf::from(r"C:\"))),
            place_minimum_go: 20,
            avx2: Some(false),
        };
        let points = juger(&constats);
        assert!(
            points.iter().all(|p| p.etat == Etat::AFaire && p.solution.is_some()),
            "{points:?}"
        );
        assert!(points[0].texte.contains("msvcp140.dll"));
        assert!(points[1].solution.as_deref().unwrap().contains("get-runtimes.ps1"));
        assert!(points[2].texte.contains("2560x1440"), "{}", points[2].texte);
        assert!(points[2].solution.as_deref().unwrap().contains("DSR"));
        assert!(
            points[3].texte.contains('5') && points[3].texte.contains("20"),
            "{}",
            points[3].texte
        );
        assert_eq!(lignes(&points).len(), 10);
    }

    #[test]
    fn inconnus_sans_profil() {
        let points = juger(&Constats::default());
        assert!(points.iter().all(|p| p.etat == Etat::Inconnu), "{points:?}");
    }

    #[test]
    fn dll_cherchees_dans_le_dossier_donne() {
        let dossier = std::env::temp_dir().join(format!("jlvi-preparation-lab-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        std::fs::write(dossier.join("vcruntime140.dll"), b"").unwrap();
        assert_eq!(dll_absentes(&dossier), ["vcruntime140_1.dll", "msvcp140.dll"]);
        std::fs::remove_dir_all(&dossier).unwrap();
    }

    #[test]
    fn releve_de_ce_pc_sans_profil() {
        // Lecture seule ; sur ce PC de développement, System32 et les modes de l'écran se lisent.
        let constats = relever(None, None);
        assert!(constats.runtime_d3d12.is_none() && constats.place_cache.is_none());
        #[cfg(windows)]
        assert!(constats.dll_manquantes.is_some());
        assert_eq!(juger(&constats).len(), 5);
    }
}
