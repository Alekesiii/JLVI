//! Nouveaux profils créés depuis la fenêtre : copie d'un profil existant ou d'un exemple du dépôt, et import d'un
//! fichier de profil (page Profils).
//!
//! - [`verifier_nom`] : le nom d'un nouveau profil suit `FORMAT.md` (1 à 32 caractères ASCII, lettres, chiffres, `-`
//!   et `_`, en commençant par une lettre ou un chiffre), n'est pas un nom réservé de Windows (`CON`, `NUL`, `COM1`…),
//!   et aucun fichier `<nom>.json` n'existe déjà : JLVI ne remplace jamais un profil.
//! - [`creer`] : le nouveau profil reprend tout le modèle (paquet, empreinte, variables, arguments, cache), avec son
//!   propre nom, son libellé et **sa propre copie des sauvegardes** (`{racine}\donnees\{nom}`) : deux profils ne
//!   jouent jamais sur la même copie (S1). Le préfixe des journaux revient au nom. Il est validé puis écrit par
//!   [`profils::ecrire_profil`] (écriture atomique).
//! - [`examiner_import`] : un profil importé revient à lancer l'exe qu'il désigne. L'examen valide le fichier comme
//!   un profil de `<racine>\profils`, puis rend l'exe complet et son empreinte déclarée, et relève l'empreinte de cet
//!   exe s'il est sur le disque (lecture seule), pour que la fenêtre les montre **avant** l'enregistrement.
//! - [`importer`] : refait l'examen et enregistre, seulement si aucun profil de ce nom n'existe.
//!
//! Les exemples du dépôt (`exemples\profils\*.json`) sont embarqués à la compilation : [`exemples`].

use std::path::{Path, PathBuf};

use crate::config::{est_nom_court, est_nom_reserve_windows};
use crate::empreintes;
use crate::profils::{self, Profil};
use crate::textes::{texte, texte_avec};

/// Longueur maximale d'un nom de profil (`FORMAT.md`).
pub const LONGUEUR_NOM_MAX: usize = 32;
/// Taille maximale d'un fichier de profil importé.
pub const TAILLE_IMPORT_MAX: usize = 256 * 1024;
/// Copie des sauvegardes d'un nouveau profil.
pub const DONNEES_NOUVEAU_PROFIL: &str = r"{racine}\donnees\{nom}";

/// Exemples du dépôt : (identifiant, contenu de `exemples\profils\<identifiant>.json`).
const EXEMPLES: [(&str, &str); 6] = [
    ("fpl-leger", include_str!("../../exemples/profils/fpl-leger.json")),
    ("g7", include_str!("../../exemples/profils/g7.json")),
    ("h2", include_str!("../../exemples/profils/h2.json")),
    ("h4", include_str!("../../exemples/profils/h4.json")),
    ("h6", include_str!("../../exemples/profils/h6.json")),
    ("vodka", include_str!("../../exemples/profils/vodka.json")),
];

/// Les exemples du dépôt, validés : (identifiant, profil). Un exemple invalide est laissé de côté (un test vérifie
/// qu'il n'y en a aucun).
pub fn exemples() -> Vec<(&'static str, Profil)> {
    EXEMPLES
        .iter()
        .filter_map(|(identifiant, contenu)| {
            profils::lire_texte(contenu, Path::new(&format!("{identifiant}.json")))
                .ok()
                .map(|profil| (*identifiant, profil))
        })
        .collect()
}

/// Fichier d'un profil de ce nom dans `dossier` (`<nom en minuscules>.json`).
pub fn fichier_du_profil(dossier: &Path, nom: &str) -> PathBuf {
    dossier.join(format!("{}.json", nom.to_ascii_lowercase()))
}

/// Vérifie le nom d'un nouveau profil (voir le module).
pub fn verifier_nom(nom: &str, dossier_profils: &Path) -> Result<(), String> {
    verifier_forme(nom)?;
    let fichier = fichier_du_profil(dossier_profils, nom);
    if fichier.exists() {
        return Err(texte_avec(
            "refus.nom_profil.existe",
            &[("profil", nom), ("fichier", &fichier.display().to_string())],
        ));
    }
    Ok(())
}

fn verifier_forme(nom: &str) -> Result<(), String> {
    if !est_nom_court(nom, LONGUEUR_NOM_MAX) {
        let affiche: String = nom
            .chars()
            .take(LONGUEUR_NOM_MAX + 8)
            .map(|c| if c.is_control() { '\u{FFFD}' } else { c })
            .collect();
        return Err(texte_avec("refus.nom_profil.forme", &[("valeur", &affiche)]));
    }
    if est_nom_reserve_windows(nom) {
        return Err(texte_avec("refus.nom_profil.reserve", &[("valeur", nom)]));
    }
    Ok(())
}

/// Le nouveau profil tiré de `modele` (voir le module), sans validation.
pub fn deriver(modele: &Profil, nom: &str, libelle: &str) -> Profil {
    let mut nouveau = modele.clone();
    nouveau.nom = nom.to_owned();
    nouveau.libelle = match libelle.trim() {
        "" => modele.libelle.clone(),
        libelle => libelle.to_owned(),
    };
    nouveau.origine = Some(texte_avec("profils.creation.origine", &[("profil", &modele.nom)]));
    nouveau.donnees = DONNEES_NOUVEAU_PROFIL.to_owned();
    nouveau.prefixe_journal = None;
    nouveau
}

/// Crée le profil `nom` à partir de `modele` dans `dossier_profils` ; rend le profil écrit et son fichier.
pub fn creer(
    dossier_profils: &Path,
    racine: &Path,
    modele: &Profil,
    nom: &str,
    libelle: &str,
) -> Result<(Profil, PathBuf), String> {
    verifier_nom(nom, dossier_profils)?;
    let nouveau = deriver(modele, nom, libelle);
    let fichier = profils::ecrire_profil(dossier_profils, &nouveau, Some(racine)).map_err(|erreur| erreur.texte())?;
    Ok((nouveau, fichier))
}

/// Ce que la fenêtre montre avant d'enregistrer un profil importé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamenImport {
    pub profil: Profil,
    /// Exe que le profil fera lancer : dossier du paquet et exe.
    pub exe: PathBuf,
    /// Empreinte déclarée : `sha256` complet s'il y est, sinon `sha256_debut`.
    pub empreinte_declaree: String,
    /// Empreinte SHA-256 relevée sur l'exe, s'il a pu être lu.
    pub empreinte_relevee: Option<String>,
    /// Pourquoi l'empreinte n'a pas été relevée (exe absent, illisible).
    pub releve_impossible: Option<String>,
    /// Un profil de ce nom existe déjà : l'import sera refusé.
    pub existe_deja: Option<String>,
}

impl ExamenImport {
    /// L'empreinte relevée commence par l'empreinte déclarée ; `None` si rien n'a été relevé.
    pub fn conforme(&self) -> Option<bool> {
        self.empreinte_relevee
            .as_ref()
            .map(|relevee| relevee.starts_with(&self.empreinte_declaree.to_ascii_lowercase()))
    }
}

/// Examine un fichier de profil à importer (contenu texte), comme s'il était `<dossier_profils>\<nom>.json`.
pub fn examiner_import(contenu: &str, dossier_profils: &Path) -> Result<ExamenImport, String> {
    if contenu.len() > TAILLE_IMPORT_MAX {
        return Err(texte_avec(
            "refus.import_profil.trop_grand",
            &[("nombre", &(TAILLE_IMPORT_MAX / 1024).to_string())],
        ));
    }
    let nom = serde_json::from_str::<serde_json::Value>(contenu.trim_start_matches('\u{feff}'))
        .ok()
        .and_then(|valeur| valeur.get("nom").and_then(serde_json::Value::as_str).map(str::to_owned));
    let fichier = match nom {
        Some(nom) => {
            verifier_forme(&nom)?;
            fichier_du_profil(dossier_profils, &nom)
        }
        // Sans nom lisible, la validation dit ce qui ne va pas.
        None => dossier_profils.join("profil-importe.json"),
    };
    let profil = profils::lire_texte(contenu, &fichier).map_err(|erreur| erreur.texte())?;
    let existe_deja = verifier_nom(&profil.nom, dossier_profils).err();
    let exe = Path::new(&profil.paquet.dossier).join(&profil.paquet.exe);
    let empreinte_declaree = profil
        .paquet
        .sha256
        .clone()
        .unwrap_or_else(|| profil.paquet.sha256_debut.clone());
    let (empreinte_relevee, releve_impossible) = if exe.is_file() {
        match empreintes::empreinte_fichier(&exe) {
            Ok(empreinte) => (Some(empreinte.complete()), None),
            Err(erreur) => (None, Some(erreur.message())),
        }
    } else {
        (
            None,
            Some(texte_avec(
                "profils.import.exe_absent",
                &[("exe", &exe.display().to_string())],
            )),
        )
    };
    Ok(ExamenImport {
        profil,
        exe,
        empreinte_declaree,
        empreinte_relevee,
        releve_impossible,
        existe_deja,
    })
}

/// Enregistre un profil importé après un nouvel examen : refusé si un profil de ce nom existe déjà.
pub fn importer(contenu: &str, dossier_profils: &Path, racine: &Path) -> Result<(Profil, PathBuf), String> {
    let examen = examiner_import(contenu, dossier_profils)?;
    if let Some(refus) = examen.existe_deja {
        return Err(refus);
    }
    let fichier =
        profils::ecrire_profil(dossier_profils, &examen.profil, Some(racine)).map_err(|erreur| erreur.texte())?;
    Ok((examen.profil, fichier))
}

/// Avertissement montré avant tout import.
pub fn avertissement_import() -> String {
    texte("profils.import.avertissement")
}

/// Clés de `fr.json` employées par ce module.
pub const CLES_TEXTE: &[&str] = &[
    "refus.nom_profil.existe",
    "refus.nom_profil.forme",
    "refus.nom_profil.reserve",
    "refus.import_profil.trop_grand",
    "profils.creation.origine",
    "profils.import.exe_absent",
    "profils.import.avertissement",
];

#[cfg(test)]
mod tests;
