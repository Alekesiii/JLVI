//! Commandes de la page Paramètres (jalon 214 b) : le schéma, la lecture et l'édition sûre de `jlvi.json` et des
//! profils, par [`jlvi_core::edition`], comme `jlvi-launcher.exe parametres …` et `profil …`.
//!
//! | Commande | Ce qu'elle fait |
//! |---|---|
//! | [`textes_parametres`] | textes de `fr.json` de la page ([`CLES_PARAMETRES`]) |
//! | [`parametres_schema`] | le schéma : champs de `jlvi.json`, d'un profil, variables connues, textes compris |
//! | [`parametres_lire`] | `jlvi.json` champ par champ, les profils valides et refusés, le fichier d'export proposé |
//! | [`parametres_lire_profil`] | un profil, champ par champ puis variable par variable |
//! | [`parametres_modifier_reglage`], [`parametres_reglage_par_defaut`] | un champ de `jlvi.json` |
//! | [`parametres_modifier_profil`], [`parametres_profil_par_defaut`], [`parametres_modifier_lot`] | un ou plusieurs champs ou variables d'un profil |
//! | [`parametres_creer_profil`], [`parametres_dupliquer_profil`], [`parametres_renommer_profil`], [`parametres_supprimer_profil`] | les profils |
//! | [`parametres_exporter`], [`parametres_importer`] | un fichier JSON avec `jlvi.json` et tous les profils |
//!
//! Chaque commande a sa permission `allow-…` (`build.rs`, `capabilities\principale.json`). Les réglages lus et écrits
//! sont toujours `%LOCALAPPDATA%\JLVI\jlvi.json` (`donnees\jlvi.json` à côté de l'exe en mode portable) et les
//! profils de sa racine : la page ne donne jamais l'emplacement
//! des réglages. Elle donne des valeurs, des noms de profils et, pour l'export et l'import, le chemin d'un fichier
//! `.json` : chacun passe par les refus du cœur (bornes, caractères de contrôle, chemins d'écriture jamais dans le
//! dossier du jeu ni dans de vraies sauvegardes, variables inconnues seulement en mode avancé…) avant toute écriture.
//! Tauri 2 sans plugin n'a pas de boîte de dialogue de fichiers : le chemin se saisit dans un champ, contrôlé par
//! [`edition::chemin_de_fichier_json`].
//!
//! Un échec rend un [`Echec`] (`genre` : `inconnu`, `refus` ou `erreur` ; `message` en français), que la page
//! affiche sous le champ concerné. Le travail se fait hors du fil de la fenêtre.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use jlvi_core::config;
use jlvi_core::edition::{
    self, Changement, CompteRendu, Echec, Edition, FicheProfil, FicheReglages, GenreEchec, NouveauProfil, Schema,
};
use jlvi_core::textes::{self, texte, texte_avec};
use serde::Serialize;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_PARAMETRES: &[&str] = &[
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
];

/// Nom du fichier d'export proposé, sous la racine de JLVI.
pub const EXPORT_PROPOSE: &str = "export-reglages.json";

/// Clés de `fr.json` que la page demande par [`textes_parametres`]. Les libellés, descriptions, types et effets des
/// champs viennent du schéma, déjà en français. Un test relit `ui\src\pages\parametres.ts` : toute clé qu'elle cite
/// figure ici, et chaque clé d'ici y est citée.
pub const CLES_PARAMETRES: &[&str] = &[
    "app.texte_manquant",
    "onglet.parametres",
    "commun.annuler",
    "commun.oui",
    "commun.non",
    "commun.patienter",
    "parametres.valeur.absente",
    "parametres.valeur.langue.en",
    "parametres.valeur.langue.fr",
    "parametres.valeur.langue.auto",
    "parametres.marque.defaut",
    "parametres.marque.avance",
    "parametres.marque.fixe",
    "parametres.marque.code_tiers",
    "parametres.marque.tenue",
    "parametres.marque.inconnue",
    "parametres.page.titre",
    "parametres.page.introduction",
    "parametres.page.mode_avance",
    "parametres.page.avertissement_avance",
    "parametres.page.section_reglages",
    "parametres.page.fichier_reglages",
    "parametres.page.section_profil",
    "parametres.page.choisir_profil",
    "parametres.page.aucun_profil",
    "parametres.page.refuse",
    "parametres.page.section_variables",
    "parametres.page.variables_aide",
    "parametres.page.ajouter_variable",
    "parametres.page.nom_variable",
    "parametres.page.autre_variable",
    "parametres.page.valeur_variable",
    "parametres.page.ajouter",
    "parametres.page.enregistrer",
    "parametres.page.valeur_defaut",
    "parametres.page.retirer",
    "parametres.page.permis",
    "parametres.page.defaut",
    "parametres.page.effet",
    "parametres.page.une_par_ligne",
    "parametres.page.une_par_ligne_reglage",
    "parametres.page.proposer_configuration",
    "parametres.page.touches",
    "parametres.page.enregistre",
    "parametres.page.instantane",
    "parametres.page.mis_de_cote",
    "parametres.page.inchange",
    "parametres.page.creer",
    "parametres.page.dupliquer",
    "parametres.page.renommer",
    "parametres.page.supprimer",
    "parametres.page.creer_titre",
    "parametres.page.creer_aide",
    "parametres.page.creer_bouton",
    "parametres.page.dupliquer_titre",
    "parametres.page.dupliquer_aide",
    "parametres.page.dupliquer_bouton",
    "parametres.page.renommer_titre",
    "parametres.page.renommer_aide",
    "parametres.page.renommer_bouton",
    "parametres.page.nouveau_nom",
    "parametres.page.supprimer_titre",
    "parametres.page.supprimer_texte",
    "parametres.page.supprimer_bouton",
    "parametres.page.section_echange",
    "parametres.page.echange_aide",
    "parametres.page.chemin_aide",
    "parametres.page.chemin_export",
    "parametres.page.chemin_import",
    "parametres.page.remplacer",
    "parametres.page.exporter",
    "parametres.page.importer",
    "parametres.page.importer_titre",
    "parametres.page.importer_texte",
    "parametres.page.importer_bouton",
    "parametres.page.exporte",
    "parametres.page.importe",
];

/// Ce que la page lit à l'ouverture.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParametresVue {
    /// `jlvi.json`, champ par champ.
    pub reglages: FicheReglages,
    /// Racine de JLVI.
    pub racine: String,
    /// Dossier des profils.
    pub dossier_profils: String,
    /// Profils valides, dans l'ordre de leurs fichiers.
    pub profils: Vec<String>,
    /// Fichiers de profils refusés, avec leur raison.
    pub refuses: Vec<ProfilRefuse>,
    /// Profil par défaut de `jlvi.json`, s'il y en a un.
    pub profil_par_defaut: Option<String>,
    /// Fichier d'export proposé : `<racine>\export-reglages.json`.
    pub export_propose: String,
}

/// Un fichier de profil refusé à la lecture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfilRefuse {
    pub fichier: String,
    pub raison: String,
}

// ---------------------------------------------------------------------------------------------------------------
// Travail, sur des réglages donnés (les tests passent ceux d'une installation temporaire)
// ---------------------------------------------------------------------------------------------------------------

fn ouvrir(fichier: &Path) -> Result<Edition, Echec> {
    Edition::ouvrir(fichier)
}

/// `jlvi.json`, les profils et le fichier d'export proposé.
pub fn lire(fichier: &Path) -> Result<ParametresVue, Echec> {
    let edition = ouvrir(fichier)?;
    let lecture = edition.profils()?;
    let racine = &edition.config().racine;
    Ok(ParametresVue {
        reglages: edition.fiche_reglages(),
        racine: racine.display().to_string(),
        dossier_profils: edition.config().dossier_profils().display().to_string(),
        profils: lecture.profils.iter().map(|profil| profil.nom.clone()).collect(),
        refuses: lecture
            .erreurs
            .iter()
            .map(|(chemin, erreur)| ProfilRefuse {
                fichier: chemin.file_name().map_or_else(
                    || chemin.display().to_string(),
                    |nom| nom.to_string_lossy().into_owned(),
                ),
                raison: erreur.texte(),
            })
            .collect(),
        profil_par_defaut: edition.config().profil_par_defaut.clone(),
        export_propose: racine.join(EXPORT_PROPOSE).display().to_string(),
    })
}

/// Ce que la page demande d'écrire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Demande {
    ModifierReglage {
        cle: String,
        saisie: String,
        avance: bool,
    },
    ReglageParDefaut {
        cle: String,
        avance: bool,
    },
    ModifierProfil {
        profil: String,
        cle: String,
        saisie: String,
        avance: bool,
    },
    ProfilParDefaut {
        profil: String,
        cle: String,
        avance: bool,
    },
    ModifierLot {
        profil: String,
        changements: Vec<Changement>,
        avance: bool,
    },
    CreerProfil(NouveauProfil),
    DupliquerProfil {
        profil: String,
        nouveau: String,
    },
    RenommerProfil {
        profil: String,
        nouveau: String,
    },
    SupprimerProfil {
        profil: String,
    },
    Exporter {
        fichier: String,
        remplacer: bool,
    },
    Importer {
        fichier: String,
        avance: bool,
    },
}

/// Fait la demande sur les réglages `fichier` : tout passe par [`Edition`], et les chemins d'export et d'import d'abord
/// par [`edition::chemin_de_fichier_json`].
pub fn faire(fichier: &Path, demande: Demande) -> Result<CompteRendu, Echec> {
    let mut edition = ouvrir(fichier)?;
    match demande {
        Demande::ModifierReglage { cle, saisie, avance } => edition.modifier_reglage(&cle, &saisie, avance),
        Demande::ReglageParDefaut { cle, avance } => edition.reglage_par_defaut(&cle, avance),
        Demande::ModifierProfil {
            profil,
            cle,
            saisie,
            avance,
        } => edition.modifier_profil(&profil, &cle, &saisie, avance),
        Demande::ProfilParDefaut { profil, cle, avance } => edition.champ_profil_par_defaut(&profil, &cle, avance),
        Demande::ModifierLot {
            profil,
            changements,
            avance,
        } => edition.modifier_lot(&profil, &changements, avance),
        Demande::CreerProfil(nouveau) => edition.creer_profil(&nouveau),
        Demande::DupliquerProfil { profil, nouveau } => edition.dupliquer_profil(&profil, &nouveau),
        Demande::RenommerProfil { profil, nouveau } => edition.renommer_profil(&profil, &nouveau),
        Demande::SupprimerProfil { profil } => edition.supprimer_profil(&profil),
        Demande::Exporter { fichier, remplacer } => {
            edition.exporter(&edition::chemin_de_fichier_json(&fichier)?, remplacer)
        }
        Demande::Importer { fichier, avance } => edition.importer(&edition::chemin_de_fichier_json(&fichier)?, avance),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes Tauri
// ---------------------------------------------------------------------------------------------------------------

/// `%LOCALAPPDATA%\JLVI\jlvi.json` (`donnees\jlvi.json` en mode portable), toujours : la page ne le choisit pas.
fn reglages_du_lanceur() -> Result<PathBuf, Echec> {
    config::fichier_config_par_defaut().ok_or_else(|| Echec {
        genre: GenreEchec::Erreur,
        cle: "erreur.reglages_introuvables",
        message: texte("erreur.reglages_introuvables"),
    })
}

/// Fait `travail` hors du fil de la fenêtre ; une tâche interrompue donne `erreur.interne`.
async fn en_arriere_plan<T, F>(travail: F) -> Result<T, Echec>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, Echec> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| Echec {
            genre: GenreEchec::Erreur,
            cle: "erreur.interne",
            message: texte_avec("erreur.interne", &[("detail", &erreur.to_string())]),
        })?
}

async fn ecrire(demande: Demande) -> Result<CompteRendu, Echec> {
    en_arriere_plan(move || faire(&reglages_du_lanceur()?, demande)).await
}

/// Textes de [`CLES_PARAMETRES`], depuis `fr.json` embarqué. Aucun paramètre.
#[tauri::command]
pub fn textes_parametres() -> BTreeMap<&'static str, String> {
    CLES_PARAMETRES.iter().map(|&cle| (cle, texte(cle))).collect()
}

/// Le schéma complet, textes compris.
#[tauri::command]
pub fn parametres_schema() -> Schema {
    edition::schema()
}

/// `jlvi.json` champ par champ, et les profils de sa racine.
#[tauri::command]
pub async fn parametres_lire() -> Result<ParametresVue, Echec> {
    en_arriere_plan(|| lire(&reglages_du_lanceur()?)).await
}

/// Un profil, champ par champ puis variable par variable.
#[tauri::command]
pub async fn parametres_lire_profil(profil: String) -> Result<FicheProfil, Echec> {
    en_arriere_plan(move || ouvrir(&reglages_du_lanceur()?)?.fiche_profil(&profil)).await
}

/// Donne une valeur à un champ de `jlvi.json`.
#[tauri::command]
pub async fn parametres_modifier_reglage(cle: String, saisie: String, avance: bool) -> Result<CompteRendu, Echec> {
    let langue = cle == CLE_LANGUE;
    let compte = ecrire(Demande::ModifierReglage { cle, saisie, avance }).await?;
    apres_ecriture_de_la_langue(langue)?;
    Ok(compte)
}

/// Remet un champ de `jlvi.json` à sa valeur par défaut.
#[tauri::command]
pub async fn parametres_reglage_par_defaut(cle: String, avance: bool) -> Result<CompteRendu, Echec> {
    let langue = cle == CLE_LANGUE;
    let compte = ecrire(Demande::ReglageParDefaut { cle, avance }).await?;
    apres_ecriture_de_la_langue(langue)?;
    Ok(compte)
}

/// Champ de `jlvi.json` de la langue des textes (jalon 213).
const CLE_LANGUE: &str = "langue";

/// Après l'écriture du champ `langue` : le processus prend tout de suite la langue écrite, et la page se recharge
/// (`parametres.ts`) pour redemander ses textes. Un import qui change la langue vaut au prochain démarrage.
fn apres_ecriture_de_la_langue(langue: bool) -> Result<(), Echec> {
    if langue {
        let fichier = reglages_du_lanceur()?;
        textes::choisir_langue(config::langue_choisie(None, Some(&fichier), textes::langue_du_systeme));
    }
    Ok(())
}

/// Donne une valeur à un champ ou à une variable d'un profil.
#[tauri::command]
pub async fn parametres_modifier_profil(
    profil: String,
    cle: String,
    saisie: String,
    avance: bool,
) -> Result<CompteRendu, Echec> {
    ecrire(Demande::ModifierProfil {
        profil,
        cle,
        saisie,
        avance,
    })
    .await
}

/// Remet un champ d'un profil à sa valeur par défaut, ou retire une variable.
#[tauri::command]
pub async fn parametres_profil_par_defaut(profil: String, cle: String, avance: bool) -> Result<CompteRendu, Echec> {
    ecrire(Demande::ProfilParDefaut { profil, cle, avance }).await
}

/// Plusieurs changements d'un profil, en une seule validation et une seule écriture.
#[tauri::command]
pub async fn parametres_modifier_lot(
    profil: String,
    changements: Vec<Changement>,
    avance: bool,
) -> Result<CompteRendu, Echec> {
    ecrire(Demande::ModifierLot {
        profil,
        changements,
        avance,
    })
    .await
}

/// Crée un profil.
#[tauri::command]
pub async fn parametres_creer_profil(nouveau: NouveauProfil) -> Result<CompteRendu, Echec> {
    ecrire(Demande::CreerProfil(nouveau)).await
}

/// Copie un profil sous un nouveau nom.
#[tauri::command]
pub async fn parametres_dupliquer_profil(profil: String, nouveau: String) -> Result<CompteRendu, Echec> {
    ecrire(Demande::DupliquerProfil { profil, nouveau }).await
}

/// Renomme un profil.
#[tauri::command]
pub async fn parametres_renommer_profil(profil: String, nouveau: String) -> Result<CompteRendu, Echec> {
    ecrire(Demande::RenommerProfil { profil, nouveau }).await
}

/// Supprime un profil de la liste (son fichier est mis de côté ; sa copie et son cache ne sont pas touchés).
#[tauri::command]
pub async fn parametres_supprimer_profil(profil: String) -> Result<CompteRendu, Echec> {
    ecrire(Demande::SupprimerProfil { profil }).await
}

/// Exporte `jlvi.json` et les profils dans le fichier `.json` donné.
#[tauri::command]
pub async fn parametres_exporter(fichier: String, remplacer: bool) -> Result<CompteRendu, Echec> {
    ecrire(Demande::Exporter { fichier, remplacer }).await
}

/// Importe le fichier `.json` donné, validé en entier avant d'écrire.
#[tauri::command]
pub async fn parametres_importer(fichier: String, avance: bool) -> Result<CompteRendu, Echec> {
    ecrire(Demande::Importer { fichier, avance }).await
}

#[cfg(test)]
mod tests;
