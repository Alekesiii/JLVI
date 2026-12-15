//! Dépendances d'un paquet (runtimes) : ce qui est là, ce qui manque, et comment l'obtenir. C'est l'installation
//! guidée de MiniXS-Launcher, refaite SANS réseau et SANS écriture : JLVI lit les fichiers attendus à côté de l'exe du
//! paquet, compare leur empreinte SHA-256 à celles que `scripts\get-runtimes.ps1` de la couche JLVI épingle, et dit
//! pour chaque composant s'il est présent, d'une autre version, incomplet ou absent.
//!
//! Rien n'est téléchargé, lancé ni écrit (règles S4, S7 et S12) : pour ce qui manque, [`examiner`] rend la commande à
//! lancer soi-même (le script du paquet, s'il en a un), avec ses seuls composants manquants. Ce script télécharge
//! depuis internet et écrit dans le dossier du paquet ; ensuite le paquet est à enregistrer de nouveau, puisque ses
//! DLL ont changé (S5, S10).
//!
//! Composants vérifiés : ceux du paquet de la couche JLVI (`get-runtimes.ps1`), sauf les deux qui chargent du code
//! tiers (MFG-Unlocker et l'accélérateur INT8 de DLSS), que JLVI n'active jamais par défaut (S5). Un composant
//! présent avec une autre empreinte n'est pas une erreur : un autre paquet (larpcity, vodka) peut livrer une autre
//! version, que la couche charge aussi.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::d3d12::{self, EtatRuntime};
use crate::empreintes::{self, Empreinte};
use crate::profils::Profil;
use crate::textes::{texte, texte_avec};

/// Script des runtimes du paquet, cherché à côté de l'exe puis à la racine du paquet.
#[cfg(windows)]
pub const SCRIPT_RUNTIMES: &str = r"scripts\get-runtimes.ps1";
/// Sous Linux, avec des barres obliques.
#[cfg(not(windows))]
pub const SCRIPT_RUNTIMES: &str = "scripts/get-runtimes.ps1";
/// Taille lue au plus du script (il fait environ 15 Kio).
const TAILLE_MAX_SCRIPT: u64 = 1 << 20;
/// Taille au plus d'un fichier dont l'empreinte est calculée (`nvngx_dlss.dll` fait environ 50 Mio).
const TAILLE_MAX_FICHIER: u64 = 1 << 30;

/// Un fichier d'un composant et son empreinte SHA-256 épinglée (hexadécimal, casse quelconque).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FichierRuntime {
    pub nom: &'static str,
    pub sha256: &'static str,
}

/// Un composant attendu à côté de l'exe du paquet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Runtime {
    /// Identifiant, aussi dans les clés de `fr.json` (`dependances.utilite.<id>`).
    pub id: &'static str,
    /// Nom du composant pour `get-runtimes.ps1 -Components`.
    pub composant: &'static str,
    /// Éditeur, produit et version épinglée.
    pub libelle: &'static str,
    /// Sous-dossier de l'exe où la couche le cherche ; `None` : à côté de l'exe.
    pub sous_dossier: Option<&'static str>,
    /// Variable du profil qui donne un autre dossier à la couche.
    pub variable: Option<&'static str>,
    /// Fichiers que la couche charge (les licences livrées avec ne sont pas vérifiées).
    pub fichiers: &'static [FichierRuntime],
}

const fn f(nom: &'static str, sha256: &'static str) -> FichierRuntime {
    FichierRuntime { nom, sha256 }
}

/// Composants de la couche JLVI et leurs empreintes, recopiés de son `scripts\get-runtimes.ps1` (couche jlvi-v0.1,
/// commit 59ee90b) : mêmes versions, mêmes fichiers, mêmes empreintes.
pub const RUNTIMES: &[Runtime] = &[
    Runtime {
        id: "d3d12",
        composant: "D3D12",
        libelle: "Microsoft Direct3D 12 Agility SDK 1.620.2",
        sous_dossier: Some("D3D12"),
        variable: None,
        fichiers: &[f(
            "D3D12Core.dll",
            "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0",
        )],
    },
    Runtime {
        id: "dlss",
        composant: "DLSS",
        libelle: "NVIDIA DLSS 310.9.16",
        sous_dossier: Some("dlss"),
        variable: Some("LARP_DLSS_PATH"),
        fichiers: &[f(
            "nvngx_dlss.dll",
            "D00B5B0AB29C3CA101B70C3A5ECB3A01B7EF33766A3383A28A18623083E6123E",
        )],
    },
    Runtime {
        id: "dlssrr",
        composant: "DLSSRR",
        libelle: "NVIDIA DLSS Ray Reconstruction 310.9.16",
        sous_dossier: Some("dlss"),
        variable: Some("LARP_DLSS_PATH"),
        fichiers: &[f(
            "nvngx_dlssd.dll",
            "B49435AE346F227FEAFE7BBE937D88277EA0EE7323975EC06488F377FDB46CEE",
        )],
    },
    Runtime {
        id: "streamline",
        composant: "Streamline",
        libelle: "NVIDIA Streamline 2.14.16",
        sous_dossier: Some("streamline"),
        variable: Some("LARP_STREAMLINE_DIR"),
        fichiers: &[
            f(
                "sl.interposer.dll",
                "B1D7395AEBD7B9722841D64DCF7433680020B6A8E421F851C16D5BA0C2182EDF",
            ),
            f(
                "sl.common.dll",
                "38EEA3B4209AFC455636EA372B5933D65FCC13BECEC6C84D101DCFC4D8648F75",
            ),
            f(
                "sl.dlss_g.dll",
                "3ED9538DF724993BEA8A050195A6A78B9C8C8A566D5B05ADE477AAB3C390E90F",
            ),
            f(
                "sl.reflex.dll",
                "443577E869352436FF7EC8F4D9C90418D3E95368436CE219261E0F4F07A38122",
            ),
            f(
                "sl.pcl.dll",
                "5698C38E722318681F215C9FE68E45B9BEDD51378ACC699D8EEE26E961E57770",
            ),
            f(
                "nvngx_dlssg.dll",
                "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7",
            ),
        ],
    },
    Runtime {
        id: "fsr",
        composant: "FSR",
        libelle: "AMD FidelityFX SDK 2.4.0",
        sous_dossier: Some("fsr"),
        variable: Some("LARP_FSR_PATH"),
        fichiers: &[
            f(
                "amd_fidelityfx_loader_dx12.dll",
                "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB",
            ),
            f(
                "amd_fidelityfx_upscaler_dx12.dll",
                "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE",
            ),
            f(
                "amd_fidelityfx_framegeneration_dx12.dll",
                "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6",
            ),
        ],
    },
    Runtime {
        id: "xess",
        composant: "XeSS",
        libelle: "Intel XeSS SDK 3.0.2",
        sous_dossier: Some("xess"),
        variable: Some("LARP_XESS_PATH"),
        fichiers: &[
            f(
                "libxess.dll",
                "251659DD84A3E84DE67C886A4186E01F3ECA49B00641906FE38BB6B807E5D5B7",
            ),
            f(
                "libxess_fg.dll",
                "EC5E0C65E075570C6EDE72618BB666D0BE0C2E10B2EA9762C0FE8CB8E375AB27",
            ),
            f(
                "libxell.dll",
                "D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7",
            ),
        ],
    },
    Runtime {
        id: "sdl3",
        composant: "SDL3",
        libelle: "SDL3 3.4.20",
        sous_dossier: None,
        variable: None,
        fichiers: &[f(
            "SDL3.dll",
            "66844F10251CC1C10619ED5D8E4E3224F564900EE6D69BA87D63DE782ADDAE40",
        )],
    },
];

/// État d'un composant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Etat {
    /// Tous ses fichiers sont là, avec les empreintes épinglées.
    Conforme,
    /// Tous ses fichiers sont là, au moins un avec une autre empreinte (une autre version).
    AutreVersion,
    /// Une partie de ses fichiers manque.
    Incomplet,
    /// Aucun de ses fichiers n'est là.
    Absent,
    /// L'exe ne le demande pas (runtime D3D12 de Windows).
    NonDemande,
}

/// Un fichier d'un composant, tel que lu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EtatFichier {
    pub nom: String,
    pub present: bool,
    /// Empreinte égale à celle épinglée ; `None` si le fichier manque ou ne se lit pas.
    pub conforme: Option<bool>,
    /// Début de l'empreinte lue (16 caractères), pour la comparer à la main.
    pub empreinte: Option<String>,
}

/// Un composant, tel que lu à côté de l'exe du paquet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EtatComposant {
    pub id: String,
    pub composant: String,
    pub libelle: String,
    /// À quoi il sert (`dependances.utilite.<id>`).
    pub utilite: String,
    /// Dossier où la couche le cherche.
    pub dossier: String,
    /// Variable du profil qui a donné ce dossier.
    pub variable: Option<String>,
    /// Le profil s'en sert (réglage qui le demande, ou exe qui demande son runtime D3D12).
    pub demande: bool,
    /// Pourquoi il est demandé, ou qu'il est facultatif.
    pub raison: String,
    pub etat: Etat,
    pub texte_etat: String,
    pub fichiers: Vec<EtatFichier>,
}

/// Ce que [`examiner`] rend pour un profil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Examen {
    /// Exe du paquet.
    pub exe: String,
    /// Son dossier, où `get-runtimes.ps1` pose les composants.
    pub dossier_exe: String,
    pub composants: Vec<EtatComposant>,
    /// Composants demandés par le profil et pas conformes (absents, incomplets ou d'une autre version).
    pub a_completer: usize,
    /// Phrase de bilan.
    pub resume: String,
    /// `get-runtimes.ps1` du paquet, s'il en a un.
    pub script: Option<String>,
    /// Commande pour les composants demandés et absents ou incomplets ; `None` s'il n'y en a pas ou sans script.
    pub commande_necessaire: Option<String>,
    /// Commande pour tout composant absent, incomplet ou d'une autre version ; `None` s'il n'y en a pas ou sans
    /// script.
    pub commande_complete: Option<String>,
}

/// Examine les dépendances du paquet de `profil` : lecture seule, rien n'est lancé ni écrit.
pub fn examiner(profil: &Profil, racine: &Path) -> Examen {
    examiner_avec(profil, racine, RUNTIMES)
}

/// [`examiner`] avec une autre table de composants (tests).
pub fn examiner_avec(profil: &Profil, racine: &Path, table: &[Runtime]) -> Examen {
    let exe = Path::new(&profil.paquet.dossier).join(&profil.paquet.exe);
    let dossier_exe = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let jeu = profil.dossier_jeu().unwrap_or_default();
    let d3d12 = d3d12::etat_runtime(&exe);
    let composants: Vec<EtatComposant> = table
        .iter()
        .map(|runtime| examiner_composant(runtime, profil, racine, &jeu, &dossier_exe, &d3d12))
        .collect();
    let a_completer = composants
        .iter()
        .filter(|c| c.demande && c.etat != Etat::Conforme && c.etat != Etat::NonDemande)
        .count();
    let resume = if a_completer == 0 {
        texte("dependances.resume.complet")
    } else {
        texte_avec(
            "dependances.resume.a_completer",
            &[("nombre", &a_completer.to_string())],
        )
    };
    let script = trouver_script(profil, &dossier_exe);
    let (commande_necessaire, commande_complete) = match &script {
        Some(script) => commandes(script, &dossier_exe, &composants),
        None => (None, None),
    };
    Examen {
        exe: exe.display().to_string(),
        dossier_exe: dossier_exe.display().to_string(),
        composants,
        a_completer,
        resume,
        script: script.map(|s| s.chemin.display().to_string()),
        commande_necessaire,
        commande_complete,
    }
}

fn examiner_composant(
    runtime: &Runtime,
    profil: &Profil,
    racine: &Path,
    jeu: &Path,
    dossier_exe: &Path,
    d3d12: &EtatRuntime,
) -> EtatComposant {
    let (dossier, variable) = dossier_du_composant(runtime, profil, racine, jeu, dossier_exe, d3d12);
    let (demande, raison) = demande_par_le_profil(runtime, profil, d3d12);
    let fichiers: Vec<EtatFichier> = runtime
        .fichiers
        .iter()
        .map(|fichier| lire_fichier(&dossier.join(fichier.nom), fichier))
        .collect();
    let presents = fichiers.iter().filter(|f| f.present).count();
    let etat = if runtime.id == "d3d12" && *d3d12 == EtatRuntime::NonDemande && presents == 0 {
        Etat::NonDemande
    } else if presents == 0 {
        Etat::Absent
    } else if presents < fichiers.len() {
        Etat::Incomplet
    } else if fichiers.iter().all(|f| f.conforme == Some(true)) {
        Etat::Conforme
    } else {
        Etat::AutreVersion
    };
    let texte_etat = match etat {
        Etat::Conforme => texte("dependances.etat.conforme"),
        Etat::AutreVersion => texte("dependances.etat.autre_version"),
        Etat::Incomplet => texte_avec(
            "dependances.etat.incomplet",
            &[
                ("presents", &presents.to_string()),
                ("total", &fichiers.len().to_string()),
            ],
        ),
        Etat::Absent => texte("dependances.etat.absent"),
        Etat::NonDemande => texte("dependances.etat.non_demande"),
    };
    EtatComposant {
        id: runtime.id.to_owned(),
        composant: runtime.composant.to_owned(),
        libelle: runtime.libelle.to_owned(),
        utilite: texte(&format!("dependances.utilite.{}", runtime.id)),
        dossier: dossier.display().to_string(),
        variable,
        demande,
        raison,
        etat,
        texte_etat,
        fichiers,
    }
}

/// Dossier où la couche cherche le composant : celui que donne la variable du profil, sinon le dossier exporté par
/// l'exe (D3D12), sinon le sous-dossier habituel de l'exe.
fn dossier_du_composant(
    runtime: &Runtime,
    profil: &Profil,
    racine: &Path,
    jeu: &Path,
    dossier_exe: &Path,
    d3d12: &EtatRuntime,
) -> (PathBuf, Option<String>) {
    if let Some(nom) = runtime.variable
        && let Some(valeur) = profil.variable(nom)
    {
        let developpe = profil.developper(valeur, racine, jeu);
        let chemin = PathBuf::from(developpe.trim());
        if chemin.is_absolute() {
            return (chemin, Some(nom.to_owned()));
        }
    }
    if runtime.id == "d3d12"
        && let EtatRuntime::Present(chemin) | EtatRuntime::Absent(chemin) = d3d12
        && let Some(dossier) = chemin.parent()
    {
        return (dossier.to_path_buf(), None);
    }
    match runtime.sous_dossier {
        Some(sous) => (dossier_exe.join(sous), None),
        None => (dossier_exe.to_path_buf(), None),
    }
}

/// Valeur d'une variable du profil, en minuscules et sans espaces autour.
fn valeur(profil: &Profil, nom: &str) -> Option<String> {
    profil.variable(nom).map(|v| v.trim().to_ascii_lowercase())
}

/// La génération d'images est demandée (`LARP_FRAME_GENERATION` posée et différente de off ou 0).
fn generation_demandee(profil: &Profil) -> bool {
    valeur(profil, "LARP_FRAME_GENERATION").is_some_and(|v| !matches!(v.as_str(), "off" | "0" | ""))
}

/// Le profil se sert-il de ce composant, et pourquoi ? D'après ses variables (ou la demande de l'exe pour D3D12).
fn demande_par_le_profil(runtime: &Runtime, profil: &Profil, d3d12: &EtatRuntime) -> (bool, String) {
    let par = |nom: &str, attendu: &[&str]| -> Option<String> {
        let v = valeur(profil, nom)?;
        attendu
            .contains(&v.as_str())
            .then(|| texte_avec("dependances.raison.variable", &[("variable", nom), ("valeur", &v)]))
    };
    let generateur = |nom: &str| -> Option<String> {
        if generation_demandee(profil) {
            par("LARP_FRAME_GENERATOR", &[nom])
        } else {
            None
        }
    };
    let raison = match runtime.id {
        "d3d12" => match d3d12 {
            EtatRuntime::Present(_) | EtatRuntime::Absent(_) => Some(texte("dependances.raison.d3d12")),
            _ => None,
        },
        "dlss" => par("LARP_UPSCALER", &["dlss"]),
        "dlssrr" => par("LARP_RR", &["on", "1"]),
        "streamline" => generateur("dlss"),
        "fsr" => par("LARP_UPSCALER", &["fsr"]).or_else(|| generateur("fsr")),
        "xess" => par("LARP_UPSCALER", &["xess"]).or_else(|| generateur("xess")),
        "sdl3" => par("LARP_DS_SDL", &["1"]),
        _ => None,
    };
    match raison {
        Some(raison) => (true, raison),
        None => (false, texte("dependances.raison.facultatif")),
    }
}

fn lire_fichier(chemin: &Path, attendu: &FichierRuntime) -> EtatFichier {
    let mut etat = EtatFichier {
        nom: attendu.nom.to_owned(),
        present: false,
        conforme: None,
        empreinte: None,
    };
    let Ok(meta) = fs::metadata(chemin) else {
        return etat;
    };
    if !meta.is_file() {
        return etat;
    }
    etat.present = true;
    if meta.len() > TAILLE_MAX_FICHIER {
        return etat;
    }
    if let Ok(empreinte) = empreintes::empreinte_fichier(chemin) {
        etat.conforme = Some(meme_empreinte(&empreinte, attendu.sha256));
        etat.empreinte = Some(empreinte.abregee());
    }
    etat
}

fn meme_empreinte(empreinte: &Empreinte, attendue: &str) -> bool {
    empreinte.complete().eq_ignore_ascii_case(attendue)
}

/// `get-runtimes.ps1` trouvé dans le paquet, avec ce qu'il accepte.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Script {
    chemin: PathBuf,
    /// Noms acceptés par `-Components` (son `ValidateSet`).
    composants: Vec<String>,
    /// Le script prend `-Destination`.
    destination: bool,
}

fn trouver_script(profil: &Profil, dossier_exe: &Path) -> Option<Script> {
    let candidats = [
        dossier_exe.join(SCRIPT_RUNTIMES),
        Path::new(&profil.paquet.dossier).join(SCRIPT_RUNTIMES),
    ];
    candidats.into_iter().find_map(|chemin| {
        let meta = fs::metadata(&chemin).ok()?;
        if !meta.is_file() || meta.len() > TAILLE_MAX_SCRIPT {
            return None;
        }
        let octets = fs::read(&chemin).ok()?;
        let texte = String::from_utf8_lossy(&octets);
        let (composants, destination) = parametres_du_script(&texte)?;
        Some(Script {
            chemin,
            composants,
            destination,
        })
    })
}

/// Noms de `-Components` (le `ValidateSet` qui précède `$Components`) et présence de `-Destination`. Le texte du
/// script est une donnée : seuls des noms faits de lettres et de chiffres sont gardés (S12).
fn parametres_du_script(texte: &str) -> Option<(Vec<String>, bool)> {
    let fin = texte.find("$Components")?;
    let avant = &texte[..fin];
    let debut = avant.rfind("ValidateSet(")? + "ValidateSet(".len();
    let liste = &avant[debut..];
    let liste = &liste[..liste.find(')')?];
    let composants: Vec<String> = liste
        .split(',')
        .map(|nom| nom.trim().trim_matches(['\'', '"']).to_owned())
        .filter(|nom| !nom.is_empty() && nom.len() <= 32 && nom.bytes().all(|b| b.is_ascii_alphanumeric()))
        .collect();
    if composants.is_empty() {
        return None;
    }
    Some((composants, texte.contains("$Destination")))
}

/// Les deux commandes à lancer soi-même : composants demandés et absents ou incomplets, puis tous les composants
/// non conformes. Seuls les composants que le script connaît y entrent.
fn commandes(script: &Script, dossier_exe: &Path, composants: &[EtatComposant]) -> (Option<String>, Option<String>) {
    let connus = |c: &&EtatComposant| script.composants.iter().any(|n| n.eq_ignore_ascii_case(&c.composant));
    let necessaires: Vec<&str> = composants
        .iter()
        .filter(|c| c.demande && matches!(c.etat, Etat::Absent | Etat::Incomplet))
        .filter(connus)
        .map(|c| c.composant.as_str())
        .collect();
    let tous: Vec<&str> = composants
        .iter()
        .filter(|c| matches!(c.etat, Etat::Absent | Etat::Incomplet | Etat::AutreVersion))
        .filter(connus)
        .map(|c| c.composant.as_str())
        .collect();
    let commande = |noms: &[&str]| -> Option<String> {
        if noms.is_empty() {
            return None;
        }
        let mut ligne = format!(
            "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\"",
            script.chemin.display()
        );
        if script.destination {
            ligne.push_str(&format!(" -Destination \"{}\"", dossier_exe.display()));
        }
        ligne.push_str(&format!(" -Components {}", noms.join(",")));
        Some(ligne)
    };
    (commande(&necessaires), commande(&tous))
}

#[cfg(test)]
mod tests;
