//! Mods et script hooks d'un profil (lanceur 0.4.0) : les fichiers `.dll` et `.asi` que l'utilisateur pose lui-même
//! dans le dossier de mods du profil, activés un par un, et donnés à la couche par `LARP_SCRIPT_HOOKS`.
//!
//! Idée reprise du gestionnaire « Mods & Script Hooks » du lanceur de vodka-rdna v1.4.1-pre.2 (GPL-3.0,
//! `launcher\src-tauri\src\mods.rs` et `process.rs`) : chaque hook reste dans son propre dossier, où il lit ses
//! fichiers `.ini` et ses `.asi`, et la couche le charge avant le jeu ; `LARP_SCRIPT_HOOKS` est une liste de chemins
//! complets séparés par `;` (`std::env::join_paths` de Windows).
//!
//! Règles de JLVI :
//! - **la prise en charge est allumée par défaut, avec zéro mod** : le dossier `<racine>\mods\<PROFIL>` est créé vide
//!   ([`preparer_dossier`]), et rien n'est donné à la couche tant que l'utilisateur n'y a pas posé un fichier et ne
//!   l'a pas activé ([`activer`]) ; une liste vide ne pose pas la variable ;
//! - JLVI ne télécharge rien, ne copie rien et ne lance rien : il lit le dossier et écrit seulement son fichier d'état
//!   `<racine>\mods\<PROFIL>.json` (écriture atomique, racine et sous-dossier vérifiés avant, ni lien ni jonction) ;
//! - `LARP_NO_MODS=1` reste posée (S5) : la couche ne parcourt aucun dossier de mods d'elle-même, elle ne charge que
//!   la liste explicite ; au lancement ([`pour_lancement`]), chaque fichier activé est relu, et seul celui dont le
//!   chemin final est dans le dossier du profil passe (un lien ou une jonction vers ailleurs est refusé) ;
//! - un fichier est désigné par son chemin relatif au dossier du profil : `hook.dll`, ou `MonMod\hook.dll` (un
//!   sous-dossier par mod, un seul niveau), sans `..`, sans lecteur, sans `;`.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::chemins::{self, ListeProtegee};
use crate::config::{self, est_nom_de_profil};
use crate::textes::texte_avec;

/// Sous-dossier de la racine où vivent les dossiers de mods des profils.
pub const DOSSIER: &str = "mods";
/// Variable qui donne à la couche la liste des hooks activés.
pub const VARIABLE: &str = "LARP_SCRIPT_HOOKS";
/// Version du format du fichier d'état.
pub const FORMAT_ETAT: u32 = 1;
/// Fichiers listés au plus.
pub const FICHIERS_MAX: usize = 500;
/// Mods activés au plus.
pub const ACTIFS_MAX: usize = 64;
/// Taille maximale du fichier d'état lu.
const TAILLE_ETAT_MAX: u64 = 64 * 1024;
/// Extensions reconnues, en minuscules.
const EXTENSIONS: [&str; 2] = ["dll", "asi"];

/// État des mods d'un profil, tel qu'il est écrit dans `<racine>\mods\<PROFIL>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Etat {
    pub format: u32,
    /// Prise en charge des mods : allumée par défaut. Éteinte, aucun mod n'est donné à la couche.
    pub prise_en_charge: bool,
    /// Fichiers activés, relatifs au dossier du profil, dans l'ordre de chargement.
    pub actifs: Vec<String>,
}

impl Default for Etat {
    fn default() -> Self {
        Self {
            format: FORMAT_ETAT,
            prise_en_charge: true,
            actifs: Vec::new(),
        }
    }
}

/// Un fichier trouvé dans le dossier de mods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModTrouve {
    /// Chemin relatif au dossier du profil (`hook.dll`, `MonMod\hook.dll`).
    pub relatif: String,
    /// Nom du fichier.
    pub nom: String,
    /// `dll` ou `asi`.
    pub extension: String,
    /// Sous-dossier du mod, vide à la racine du dossier.
    pub sous_dossier: String,
    /// Taille en octets.
    pub taille: u64,
    pub actif: bool,
}

/// Ce que montre la page Mods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Liste {
    /// Dossier de mods du profil.
    pub dossier: String,
    pub prise_en_charge: bool,
    pub mods: Vec<ModTrouve>,
    /// Fichiers activés qui ne sont plus dans le dossier.
    pub absents: Vec<String>,
    /// La liste a été coupée à [`FICHIERS_MAX`].
    pub coupee: bool,
}

/// Hooks donnés à la couche pour une partie.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HooksPartie {
    /// Chemins finals des fichiers activés et présents, dans l'ordre.
    pub chemins: Vec<String>,
    /// Fichiers activés absents (ignorés).
    pub absents: Vec<String>,
}

impl HooksPartie {
    /// Valeur de `LARP_SCRIPT_HOOKS`, ou `None` sans hook.
    pub fn valeur(&self) -> Option<String> {
        (!self.chemins.is_empty()).then(|| self.chemins.join(";"))
    }
}

/// `<racine>\mods\<PROFIL>`.
pub fn dossier_du_profil(racine: &Path, profil: &str) -> PathBuf {
    racine.join(DOSSIER).join(profil)
}

/// `<racine>\mods\<PROFIL>.json`.
pub fn fichier_etat(racine: &Path, profil: &str) -> PathBuf {
    racine.join(DOSSIER).join(format!("{profil}.json"))
}

fn refus(cle: &str, parametres: &[(&str, &str)]) -> String {
    texte_avec(cle, parametres)
}

fn erreur_lecture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.lecture",
        &[("chemin", &chemin.display().to_string()), ("detail", &erreur.to_string())],
    )
}

fn erreur_ecriture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.ecriture",
        &[("chemin", &chemin.display().to_string()), ("detail", &erreur.to_string())],
    )
}

fn verifier_profil(profil: &str) -> Result<(), String> {
    if est_nom_de_profil(profil) {
        Ok(())
    } else {
        Err(refus("mods.refus.profil", &[("profil", profil)]))
    }
}

/// Extension reconnue d'un nom de fichier (`dll` ou `asi`), casse ignorée.
pub fn extension_reconnue(nom: &str) -> Option<&'static str> {
    let (_, extension) = nom.rsplit_once('.')?;
    EXTENSIONS
        .into_iter()
        .find(|connue| connue.eq_ignore_ascii_case(extension))
}

/// Contrôle un chemin relatif reçu (de la page ou du fichier d'état) : un ou deux morceaux ordinaires, extension
/// `.dll` ou `.asi`, sans `;` ni caractère de contrôle. Rend la forme écrite avec `\`.
pub fn relatif_valide(relatif: &str) -> Option<String> {
    if relatif.is_empty()
        || relatif.len() > 260
        || relatif.contains([';', ':', '"', '*', '?', '<', '>', '|'])
        || relatif.chars().any(char::is_control)
    {
        return None;
    }
    let morceaux: Vec<&str> = relatif.split(['\\', '/']).collect();
    if morceaux.is_empty() || morceaux.len() > 2 {
        return None;
    }
    for morceau in &morceaux {
        let mut composants = Path::new(morceau).components();
        if !matches!(composants.next(), Some(Component::Normal(_))) || composants.next().is_some() {
            return None;
        }
        if morceau.trim() != *morceau || morceau.ends_with('.') {
            return None;
        }
    }
    extension_reconnue(morceaux.last()?)?;
    Some(morceaux.join("\\"))
}

/// Lit l'état du profil ; un fichier absent donne l'état par défaut (prise en charge allumée, aucun mod actif).
pub fn lire_etat(racine: &Path, profil: &str) -> Result<Etat, String> {
    verifier_profil(profil)?;
    let fichier = fichier_etat(racine, profil);
    let infos = match fs::symlink_metadata(&fichier) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Etat::default()),
        Err(e) => return Err(erreur_lecture(&fichier, &e)),
        Ok(infos) => infos,
    };
    if infos.file_type().is_symlink() || !infos.is_file() || infos.len() > TAILLE_ETAT_MAX {
        return Err(refus("mods.refus.etat_invalide", &[("fichier", &fichier.display().to_string())]));
    }
    let texte = fs::read_to_string(&fichier).map_err(|e| erreur_lecture(&fichier, &e))?;
    let etat: Etat = serde_json::from_str(&texte)
        .map_err(|_| refus("mods.refus.etat_invalide", &[("fichier", &fichier.display().to_string())]))?;
    let valide = etat.format == FORMAT_ETAT
        && etat.actifs.len() <= ACTIFS_MAX
        && etat
            .actifs
            .iter()
            .all(|relatif| relatif_valide(relatif).as_deref() == Some(relatif.as_str()));
    if !valide {
        return Err(refus("mods.refus.etat_invalide", &[("fichier", &fichier.display().to_string())]));
    }
    Ok(etat)
}

/// Crée le dossier de mods du profil s'il manque (vide), après les vérifications de la racine (S1, S7 : ni dans le
/// jeu, ni dans un paquet, ni de vraies sauvegardes ; `mods` ni lien ni jonction). Rend son chemin.
pub fn preparer_dossier(racine: &Path, profil: &str, proteges: &ListeProtegee) -> Result<PathBuf, String> {
    verifier_profil(profil)?;
    let final_racine = proteges
        .verifier_racine(profil, racine, &[DOSSIER])
        .map_err(|refus| refus.message)?;
    let dossier = dossier_du_profil(racine, profil);
    if let Ok(infos) = fs::symlink_metadata(&dossier)
        && (infos.file_type().is_symlink() || !infos.is_dir())
    {
        return Err(refus("mods.refus.lien", &[("dossier", &dossier.display().to_string())]));
    }
    fs::create_dir_all(&dossier).map_err(|e| erreur_ecriture(&dossier, &e))?;
    let final_dossier = chemins::chemin_final(&dossier).map_err(|e| erreur_lecture(&dossier, &e))?;
    if !final_dossier.est_dans(&final_racine) {
        return Err(refus("mods.refus.lien", &[("dossier", &dossier.display().to_string())]));
    }
    Ok(dossier)
}

/// Fichiers `.dll` et `.asi` du dossier du profil : à sa racine et dans ses sous-dossiers directs (un mod par
/// sous-dossier). Les liens, jonctions et fichiers cachés derrière un lien sont ignorés. Rien n'est écrit.
pub fn lister(racine: &Path, profil: &str) -> Result<Liste, String> {
    let etat = lire_etat(racine, profil)?;
    let dossier = dossier_du_profil(racine, profil);
    let mut mods = Vec::new();
    let mut coupee = false;
    let mut ajouter = |mods: &mut Vec<ModTrouve>, sous_dossier: &str, chemin: &Path, taille: u64| {
        let Some(nom) = chemin.file_name().and_then(|n| n.to_str()) else {
            return;
        };
        let relatif = if sous_dossier.is_empty() {
            nom.to_owned()
        } else {
            format!("{sous_dossier}\\{nom}")
        };
        let Some(relatif) = relatif_valide(&relatif) else {
            return;
        };
        if mods.len() >= FICHIERS_MAX {
            coupee = true;
            return;
        }
        mods.push(ModTrouve {
            nom: nom.to_owned(),
            extension: extension_reconnue(nom).unwrap_or_default().to_owned(),
            sous_dossier: sous_dossier.to_owned(),
            taille,
            actif: etat.actifs.iter().any(|a| a.eq_ignore_ascii_case(&relatif)),
            relatif,
        });
    };
    match fs::read_dir(&dossier) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(erreur_lecture(&dossier, &e)),
        Ok(entrees) => {
            let mut entrees: Vec<_> = entrees.flatten().collect();
            entrees.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
            for entree in entrees {
                let Ok(infos) = fs::symlink_metadata(entree.path()) else {
                    continue;
                };
                if infos.file_type().is_symlink() {
                    continue;
                }
                if infos.is_file() {
                    ajouter(&mut mods, "", &entree.path(), infos.len());
                } else if infos.is_dir() {
                    let Some(sous_dossier) = entree.file_name().to_str().map(str::to_owned) else {
                        continue;
                    };
                    let Ok(sous) = fs::read_dir(entree.path()) else {
                        continue;
                    };
                    let mut sous: Vec<_> = sous.flatten().collect();
                    sous.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
                    for fichier in sous {
                        if let Ok(infos) = fs::symlink_metadata(fichier.path())
                            && infos.is_file()
                            && !infos.file_type().is_symlink()
                        {
                            ajouter(&mut mods, &sous_dossier, &fichier.path(), infos.len());
                        }
                    }
                }
            }
        }
    }
    let absents = etat
        .actifs
        .iter()
        .filter(|a| !mods.iter().any(|m| m.relatif.eq_ignore_ascii_case(a)))
        .cloned()
        .collect();
    Ok(Liste {
        dossier: dossier.display().to_string(),
        prise_en_charge: etat.prise_en_charge,
        mods,
        absents,
        coupee,
    })
}

/// Écrit l'état, après les vérifications de la racine ; atomique.
fn ecrire_etat(racine: &Path, profil: &str, etat: &Etat, proteges: &ListeProtegee) -> Result<(), String> {
    proteges
        .verifier_racine(profil, racine, &[DOSSIER])
        .map_err(|refus| refus.message)?;
    let fichier = fichier_etat(racine, profil);
    if let Ok(infos) = fs::symlink_metadata(&fichier)
        && (infos.file_type().is_symlink() || !infos.is_file())
    {
        return Err(refus("mods.refus.etat_invalide", &[("fichier", &fichier.display().to_string())]));
    }
    proteges
        .verifier_destination(profil, &fichier)
        .map_err(|refus| refus.message)?;
    let texte = serde_json::to_string_pretty(etat).map_err(|e| erreur_ecriture(&fichier, &io::Error::other(e)))?;
    if let Some(dossier) = fichier.parent() {
        fs::create_dir_all(dossier).map_err(|e| erreur_ecriture(dossier, &e))?;
    }
    config::ecrire_atomique(&fichier, texte.as_bytes()).map_err(|e| e.texte())
}

/// Active ou désactive un fichier du dossier. Il doit être dans la liste relue ([`lister`]) pour être activé ;
/// désactiver un fichier absent le retire de l'état. Rend la liste à jour.
pub fn activer(
    racine: &Path,
    profil: &str,
    relatif: &str,
    actif: bool,
    proteges: &ListeProtegee,
) -> Result<Liste, String> {
    let relatif = relatif_valide(relatif).ok_or_else(|| refus("mods.refus.fichier", &[("fichier", relatif)]))?;
    let liste = lister(racine, profil)?;
    let mut etat = lire_etat(racine, profil)?;
    if actif {
        let Some(trouve) = liste.mods.iter().find(|m| m.relatif.eq_ignore_ascii_case(&relatif)) else {
            return Err(refus("mods.refus.fichier", &[("fichier", &relatif)]));
        };
        if !etat.actifs.iter().any(|a| a.eq_ignore_ascii_case(&trouve.relatif)) {
            if etat.actifs.len() >= ACTIFS_MAX {
                return Err(refus("mods.refus.trop", &[("nombre", &ACTIFS_MAX.to_string())]));
            }
            etat.actifs.push(trouve.relatif.clone());
        }
    } else {
        etat.actifs.retain(|a| !a.eq_ignore_ascii_case(&relatif));
    }
    ecrire_etat(racine, profil, &etat, proteges)?;
    lister(racine, profil)
}

/// Allume ou éteint la prise en charge des mods du profil (les fichiers activés restent notés).
pub fn regler_prise_en_charge(
    racine: &Path,
    profil: &str,
    prise_en_charge: bool,
    proteges: &ListeProtegee,
) -> Result<Liste, String> {
    let mut etat = lire_etat(racine, profil)?;
    etat.prise_en_charge = prise_en_charge;
    ecrire_etat(racine, profil, &etat, proteges)?;
    lister(racine, profil)
}

/// Hooks à donner à la couche pour une partie : les fichiers activés et présents, par leur chemin final, s'il est
/// dans le dossier du profil. Rien sans prise en charge, sans dossier ou sans fichier activé. Rien n'est écrit.
pub fn pour_lancement(racine: &Path, profil: &str) -> Result<HooksPartie, String> {
    let etat = lire_etat(racine, profil)?;
    if !etat.prise_en_charge || etat.actifs.is_empty() {
        return Ok(HooksPartie::default());
    }
    let dossier = dossier_du_profil(racine, profil);
    match fs::symlink_metadata(&dossier) {
        Err(_) => {
            return Ok(HooksPartie {
                chemins: Vec::new(),
                absents: etat.actifs.clone(),
            });
        }
        Ok(infos) if infos.file_type().is_symlink() || !infos.is_dir() => {
            return Err(refus("mods.refus.lien", &[("dossier", &dossier.display().to_string())]));
        }
        Ok(_) => {}
    }
    let final_dossier = chemins::chemin_final(&dossier).map_err(|e| erreur_lecture(&dossier, &e))?;
    let mut hooks = HooksPartie::default();
    for relatif in &etat.actifs {
        let chemin = dossier.join(relatif);
        let present = fs::symlink_metadata(&chemin).is_ok_and(|infos| infos.is_file() && !infos.file_type().is_symlink());
        if !present {
            hooks.absents.push(relatif.clone());
            continue;
        }
        let final_fichier = chemins::chemin_final(&chemin).map_err(|e| erreur_lecture(&chemin, &e))?;
        if !final_fichier.est_dans(&final_dossier) || final_fichier.texte().contains(';') {
            return Err(refus("mods.refus.lien", &[("dossier", &chemin.display().to_string())]));
        }
        hooks.chemins.push(final_fichier.texte().to_owned());
    }
    Ok(hooks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::essais::DossierTemporaire;

    fn racine(nom: &str) -> DossierTemporaire {
        DossierTemporaire::nouveau(nom)
    }

    #[test]
    fn chemins_relatifs_controles() {
        assert_eq!(relatif_valide("hook.dll").as_deref(), Some("hook.dll"));
        assert_eq!(relatif_valide("MonMod/Plugin.ASI").as_deref(), Some("MonMod\\Plugin.ASI"));
        for refuse in [
            "",
            "hook.exe",
            "..\\hook.dll",
            "a\\b\\hook.dll",
            "C:\\hook.dll",
            "a;b.dll",
            "\\hook.dll",
            "dossier\\",
            "hook.dll.",
            " hook.dll",
            "ho\u{1}ok.dll",
            "x\\..\\hook.dll",
            ".",
        ] {
            assert_eq!(relatif_valide(refuse), None, "{refuse:?}");
        }
        assert_eq!(extension_reconnue("A.Dll"), Some("dll"));
        assert_eq!(extension_reconnue("sans"), None);
    }

    #[test]
    fn par_defaut_prise_en_charge_allumee_et_zero_mod() {
        let dossier = racine("mods-defaut");
        let racine = dossier.chemin();
        assert_eq!(lire_etat(racine, "G7").unwrap(), Etat::default());
        assert!(Etat::default().prise_en_charge && Etat::default().actifs.is_empty());
        // Dossier préparé vide : la liste est vide, rien n'est donné à la couche.
        let cree = preparer_dossier(racine, "G7", &ListeProtegee::nouvelle()).unwrap();
        assert!(cree.is_dir());
        assert_eq!(fs::read_dir(&cree).unwrap().count(), 0);
        let liste = lister(racine, "G7").unwrap();
        assert!(liste.prise_en_charge && liste.mods.is_empty() && liste.absents.is_empty());
        assert_eq!(pour_lancement(racine, "G7").unwrap(), HooksPartie::default());
        assert_eq!(HooksPartie::default().valeur(), None);
        // Préparer deux fois ne change rien.
        preparer_dossier(racine, "G7", &ListeProtegee::nouvelle()).unwrap();
        assert!(!fichier_etat(racine, "G7").exists(), "aucun état écrit sans un choix");
    }

    #[test]
    fn activation_un_par_un_puis_liste_pour_la_couche() {
        let dossier = racine("mods-activer");
        let racine = dossier.chemin();
        let proteges = ListeProtegee::nouvelle();
        let mods = preparer_dossier(racine, "G7", &proteges).unwrap();
        fs::write(mods.join("Hook.dll"), b"MZ").unwrap();
        fs::write(mods.join("lisez-moi.txt"), b"texte").unwrap();
        fs::create_dir_all(mods.join("MonMod")).unwrap();
        fs::write(mods.join("MonMod").join("plugin.asi"), b"MZ!").unwrap();
        fs::create_dir_all(mods.join("MonMod").join("trop-profond")).unwrap();
        fs::write(mods.join("MonMod").join("trop-profond").join("x.dll"), b"MZ").unwrap();

        let liste = lister(racine, "G7").unwrap();
        let relatifs: Vec<&str> = liste.mods.iter().map(|m| m.relatif.as_str()).collect();
        assert_eq!(relatifs, ["Hook.dll", "MonMod\\plugin.asi"]);
        assert!(liste.mods.iter().all(|m| !m.actif));
        assert_eq!(liste.mods[1].sous_dossier, "MonMod");
        assert_eq!(liste.mods[1].taille, 3);

        // Un fichier hors de la liste ou mal formé est refusé, rien n'est écrit.
        assert!(activer(racine, "G7", "absent.dll", true, &proteges).is_err());
        assert!(activer(racine, "G7", "..\\x.dll", true, &proteges).is_err());
        assert!(!fichier_etat(racine, "G7").exists());

        let liste = activer(racine, "G7", "monmod/PLUGIN.asi", true, &proteges).unwrap();
        assert!(liste.mods[1].actif && !liste.mods[0].actif);
        let hooks = pour_lancement(racine, "G7").unwrap();
        assert_eq!(hooks.chemins.len(), 1);
        assert!(hooks.chemins[0].ends_with("MonMod\\plugin.asi"), "{:?}", hooks.chemins);
        activer(racine, "G7", "Hook.dll", true, &proteges).unwrap();
        let hooks = pour_lancement(racine, "G7").unwrap();
        assert_eq!(hooks.chemins.len(), 2);
        assert_eq!(hooks.valeur().unwrap().matches(';').count(), 1);

        // Prise en charge éteinte : rien pour la couche, les choix restent notés.
        let liste = regler_prise_en_charge(racine, "G7", false, &proteges).unwrap();
        assert!(!liste.prise_en_charge && liste.mods.iter().all(|m| m.actif));
        assert_eq!(pour_lancement(racine, "G7").unwrap(), HooksPartie::default());
        regler_prise_en_charge(racine, "G7", true, &proteges).unwrap();

        // Un fichier activé puis retiré du dossier est ignoré et signalé.
        fs::remove_file(mods.join("Hook.dll")).unwrap();
        let hooks = pour_lancement(racine, "G7").unwrap();
        assert_eq!(hooks.chemins.len(), 1);
        assert_eq!(hooks.absents, ["Hook.dll"]);
        assert_eq!(lister(racine, "G7").unwrap().absents, ["Hook.dll"]);
        // Désactiver le retire.
        let liste = activer(racine, "G7", "Hook.dll", false, &proteges).unwrap();
        assert!(liste.absents.is_empty());
    }

    #[test]
    fn etat_invalide_refuse() {
        let dossier = racine("mods-etat");
        let racine = dossier.chemin();
        fs::create_dir_all(racine.join(DOSSIER)).unwrap();
        for contenu in [
            "pas du json",
            r#"{"format":2,"prise_en_charge":true,"actifs":[]}"#,
            r#"{"format":1,"prise_en_charge":true,"actifs":["..\\x.dll"]}"#,
            r#"{"format":1,"prise_en_charge":true,"actifs":["x.exe"]}"#,
            r#"{"format":1,"prise_en_charge":true,"actifs":[],"autre":1}"#,
        ] {
            fs::write(fichier_etat(racine, "G7"), contenu).unwrap();
            assert!(lire_etat(racine, "G7").is_err(), "{contenu}");
            assert!(pour_lancement(racine, "G7").is_err(), "{contenu}");
        }
        assert!(lire_etat(racine, "..\\x").is_err());
    }

    #[test]
    fn racine_dans_un_dossier_protege_refusee() {
        let dossier = racine("mods-protege");
        let racine = dossier.chemin();
        let mut proteges = ListeProtegee::nouvelle();
        proteges.ajouter(chemins::GenreProtege::Jeu, racine);
        assert!(preparer_dossier(racine, "G7", &proteges).is_err());
        assert!(!racine.join(DOSSIER).exists());
    }
}
