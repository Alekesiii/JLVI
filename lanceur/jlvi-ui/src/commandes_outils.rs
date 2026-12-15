//! Commandes du lanceur 0.4.0 : qualité selon le matériel (page Machine), mode diagnostic, rapport et vérifications du
//! PC (page Diagnostic), mods et script hooks (onglet Mods), schémas de touches (page Touches) et préréglages de
//! diagnostic (page Paramètres). Fonctions reprises du lanceur de vodka-rdna v1.4.1-pre.1 et pre.2 (GPL-3.0), sans
//! leur synchronisation des shaders depuis un autre dépôt ni rien qui demande l'administrateur.
//!
//! | Commande | Ce qu'elle fait |
//! |---|---|
//! | [`textes_outils`] | textes de `fr.json` de ces pages ([`CLES_OUTILS`]) |
//! | [`qualites_machine`] | qualité proposée selon la mémoire vidéo et vive ([`jlvi_core::qualites`]) ; rien n'est écrit |
//! | [`appliquer_qualite`] | pose les variables d'une qualité dans un profil ; au-dessus de la machine, seulement forcée |
//! | [`etat_mode_diagnostic`], [`regler_mode_diagnostic`] | champ `mode_diagnostic` de `jlvi.json` |
//! | [`verifications_pc`] | disque du cache et exclusion de l'antivirus, en lecture seule ([`jlvi_core::verifications_pc`]) |
//! | [`dossier_rapport_propose`], [`preparer_rapport`] | zip des journaux assainis dans le dossier choisi ; rien n'est envoyé |
//! | [`lister_mods`], [`activer_mod`], [`prise_en_charge_mods`] | dossier de mods du profil ([`jlvi_core::mods`]) |
//! | [`appliquer_schema_touches`] | schéma Classique ou Standard des touches à pied ([`jlvi_core::touches::Schema`]) |
//! | [`appliquer_variables_diagnostic`] | un préréglage de diagnostic dans un profil ([`edition::PREREGLAGES_DIAGNOSTIC`]) |
//!
//! Chaque commande a sa permission `allow-…` (`build.rs`, `capabilities\principale.json`). La page ne donne jamais
//! l'emplacement des réglages ; elle donne des noms de profils, des identifiants, et pour le rapport le dossier choisi,
//! contrôlé par le cœur (ni réseau, ni jeu, ni paquet, ni vraies sauvegardes).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use jlvi_core::chemins::ListeProtegee;
use jlvi_core::config::Config;
use jlvi_core::edition::{self, Edition};
use jlvi_core::fonctions_couche;
use jlvi_core::gardes;
use jlvi_core::journal::Assainisseur;
use jlvi_core::machine;
use jlvi_core::mods;
use jlvi_core::profils::{self, Profil};
use jlvi_core::qualites::{self, Qualite};
use jlvi_core::rapport_probleme;
use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::touches::{Changement as ChangementTouches, Schema};
use jlvi_core::verifications_pc::{self, Verification};
use serde::Serialize;

use crate::commandes_gestion::en_tache_de_fond;
use crate::commandes_jouer::{Contexte, EtatJouer};
use crate::commandes_partie::trouver_profil;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_OUTILS: &[&str] = &[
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
];

/// Clés de `fr.json` demandées par `ui\src\pages\outils.ts` et `ui\src\pages\mods.ts`. Un test relit ces deux
/// fichiers : chaque clé citée est ici, et chaque clé d'ici est citée.
pub const CLES_OUTILS: &[&str] = &[
    "onglet.mods",
    "commun.annuler",
    "commun.patienter",
    // Page Machine : qualité selon le matériel.
    "qualite.page.titre",
    "qualite.page.aide",
    "qualite.page.profil",
    "qualite.page.proposee",
    "qualite.page.au_dessus",
    "qualite.page.appliquer",
    "qualite.page.forcer",
    "qualite.page.forcer_aide",
    "qualite.page.aucun_profil",
    "qualite.page.colonne_qualite",
    "qualite.page.colonne_demande",
    "qualite.page.colonne_reglages",
    // Page Diagnostic : mode diagnostic, vérifications du PC, rapport.
    "diagnostic.mode.titre",
    "diagnostic.mode.aide",
    "diagnostic.mode.allume",
    "diagnostic.mode.eteint",
    "diagnostic.mode.allumer",
    "diagnostic.mode.eteindre",
    "diagnostic.pc.titre",
    "diagnostic.pc.aide",
    "diagnostic.pc.profil",
    "diagnostic.pc.aucun_profil",
    "diagnostic.rapport.titre",
    "diagnostic.rapport.aide",
    "diagnostic.rapport.dossier",
    "diagnostic.rapport.bouton",
    // Page Jouer : partie en cours.
    "diagnostic.mode.partie_active",
    "mods.partie.actifs",
    // Page Touches : schémas.
    "touches.schema.titre",
    "touches.schema.aide",
    "touches.schema.classique.nom",
    "touches.schema.classique.description",
    "touches.schema.standard.nom",
    "touches.schema.standard.description",
    // Page Paramètres : préréglages de diagnostic.
    "parametres.diagnostic.titre",
    "parametres.diagnostic.aide",
    "parametres.diagnostic.journal_detaille",
    "parametres.diagnostic.plantage_carte",
    "parametres.diagnostic.debogage_d3d12",
    // Onglet Mods.
    "mods.page.titre",
    "mods.page.intro",
    "mods.page.avertissement_titre",
    "mods.page.avertissement",
    "mods.page.profil",
    "mods.page.dossier",
    "mods.page.prise_en_charge",
    "mods.page.prise_en_charge_aide",
    "mods.page.allumer",
    "mods.page.eteindre",
    "mods.page.eteinte",
    "mods.page.aucun",
    "mods.page.aucun_profil",
    "mods.page.relire",
    "mods.page.colonne_fichier",
    "mods.page.colonne_dossier",
    "mods.page.colonne_taille",
    "mods.page.colonne_etat",
    "mods.page.actif",
    "mods.page.inactif",
    "mods.page.activer",
    "mods.page.desactiver",
    "mods.page.absents",
    "mods.page.coupee",
    "mods.page.sans_couche",
    "mods.page.taille_ko",
    "mods.page.confirmer_titre",
    "mods.page.confirmer_texte",
    "mods.page.confirmer_bouton",
];

/// Longueur maximale d'un texte reçu de la page (nom de profil, identifiant, nom de fichier), en caractères.
const LONGUEUR_MAX: usize = 300;
/// Longueur maximale du dossier choisi pour le rapport.
const LONGUEUR_DOSSIER_MAX: usize = 1024;

fn recu(texte_recu: &str, maximum: usize) -> Result<String, String> {
    let texte_recu = texte_recu.trim();
    if texte_recu.is_empty() || texte_recu.chars().count() > maximum || texte_recu.chars().any(char::is_control) {
        return Err(texte_avec("erreur.interne", &[("detail", "saisie")]));
    }
    Ok(texte_recu.to_owned())
}

fn fichier_config(contexte: &Contexte) -> Result<PathBuf, String> {
    contexte
        .config
        .clone()
        .ok_or_else(|| texte("profils.config_introuvable"))
}

/// Profils valides de la racine, et le profil à montrer : celui demandé, sinon le profil par défaut, sinon le premier.
fn profils_et_choix(contexte: &Contexte, demande: Option<&str>) -> Result<(Vec<Profil>, Config, Option<String>), String> {
    let config = contexte.charger_config()?;
    let dossier = config.dossier_profils();
    let lecture = if dossier.is_dir() {
        profils::lire_dossier(&dossier, Some(&config.racine)).map_err(|erreur| erreur.texte())?
    } else {
        profils::LectureProfils::default()
    };
    let noms: Vec<&str> = lecture.profils.iter().map(|p| p.nom.as_str()).collect();
    let choisi = demande
        .filter(|d| !d.trim().is_empty())
        .and_then(|d| noms.iter().find(|n| n.eq_ignore_ascii_case(d.trim())))
        .or_else(|| {
            config
                .profil_par_defaut
                .as_deref()
                .and_then(|d| noms.iter().find(|n| n.eq_ignore_ascii_case(d)))
        })
        .or_else(|| noms.first())
        .map(|n| (*n).to_owned());
    Ok((lecture.profils, config, choisi))
}

// ---------------------------------------------------------------------------------------------------------------
// Vues
// ---------------------------------------------------------------------------------------------------------------

/// Qualité selon le matériel, pour la page Machine.
#[derive(Debug, Clone, Serialize)]
pub struct QualitesVue {
    pub proposition: qualites::Proposition,
    pub profils: Vec<String>,
    pub profil: Option<String>,
}

/// État du mode diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModeDiagnosticVue {
    pub actif: bool,
    /// Dossier où vont les plantages (`<racine>\journaux\diagnostic`).
    pub dossier: String,
    pub message: Option<String>,
}

/// Vérifications du PC pour le cache d'un profil.
#[derive(Debug, Clone, Serialize)]
pub struct VerificationsVue {
    pub profil: Option<String>,
    pub verifications: Vec<Verification>,
}

/// Rapport écrit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RapportVue {
    pub fichier: String,
    pub message: String,
}

/// Onglet Mods.
#[derive(Debug, Clone, Serialize)]
pub struct ModsVue {
    pub profils: Vec<String>,
    pub profil: Option<String>,
    pub liste: Option<mods::Liste>,
    /// L'exe de la couche du profil lit `LARP_SCRIPT_HOOKS`.
    pub couche_compatible: bool,
    pub message: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes Tauri
// ---------------------------------------------------------------------------------------------------------------

/// Textes de [`CLES_OUTILS`].
#[tauri::command]
pub fn textes_outils() -> HashMap<&'static str, String> {
    CLES_OUTILS.iter().map(|cle| (*cle, texte(cle))).collect()
}

/// Qualité proposée pour ce PC, et les profils où l'appliquer.
#[tauri::command]
pub async fn qualites_machine(etat: tauri::State<'_, EtatJouer>) -> Result<QualitesVue, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || qualites_de(&contexte, &machine::relever_dans(&[]))).await
}

/// Pose une qualité dans un profil.
#[tauri::command]
pub async fn appliquer_qualite(
    etat: tauri::State<'_, EtatJouer>,
    profil: String,
    qualite: String,
    forcer: bool,
) -> Result<String, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || {
        let machine = machine::relever_dans(&[]);
        appliquer_qualite_avec(&contexte, &machine, &profil, &qualite, forcer)
    })
    .await
}

/// Le mode diagnostic de `jlvi.json`.
#[tauri::command]
pub async fn etat_mode_diagnostic(etat: tauri::State<'_, EtatJouer>) -> Result<ModeDiagnosticVue, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || mode_diagnostic(&contexte, None)).await
}

/// Allume ou éteint le mode diagnostic.
#[tauri::command]
pub async fn regler_mode_diagnostic(
    etat: tauri::State<'_, EtatJouer>,
    actif: bool,
) -> Result<ModeDiagnosticVue, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || mode_diagnostic(&contexte, Some(actif))).await
}

/// Disque du cache et exclusion de l'antivirus pour le cache d'un profil.
#[tauri::command]
pub async fn verifications_pc(
    etat: tauri::State<'_, EtatJouer>,
    profil: Option<String>,
) -> Result<VerificationsVue, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || verifier_pc(&contexte, profil.as_deref())).await
}

/// Dossier proposé pour le rapport : le Bureau, sinon les Documents, sinon le dossier de l'utilisateur.
#[tauri::command]
pub fn dossier_rapport_propose() -> String {
    dossier_propose(std::env::var_os("USERPROFILE").map(PathBuf::from).as_deref())
}

/// Écrit le rapport dans le dossier choisi.
#[tauri::command]
pub async fn preparer_rapport(etat: tauri::State<'_, EtatJouer>, dossier: String) -> Result<RapportVue, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || {
        rapport(
            &contexte,
            &dossier,
            Assainisseur::depuis_environnement(),
            &rapport_probleme::releve_machine(),
        )
    })
    .await
}

/// Mods du profil ; le dossier est créé vide s'il manque.
#[tauri::command]
pub async fn lister_mods(etat: tauri::State<'_, EtatJouer>, profil: Option<String>) -> Result<ModsVue, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || vue_mods(&contexte, profil.as_deref(), None)).await
}

/// Active ou désactive un mod ; activer demande la confirmation de l'avertissement.
#[tauri::command]
pub async fn activer_mod(
    etat: tauri::State<'_, EtatJouer>,
    profil: String,
    fichier: String,
    actif: bool,
    confirme: bool,
) -> Result<ModsVue, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || activer(&contexte, &profil, &fichier, actif, confirme)).await
}

/// Allume ou éteint la prise en charge des mods du profil.
#[tauri::command]
pub async fn prise_en_charge_mods(
    etat: tauri::State<'_, EtatJouer>,
    profil: String,
    actif: bool,
) -> Result<ModsVue, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || regler_mods(&contexte, &profil, actif)).await
}

/// Pose le schéma Classique ou Standard dans les touches du profil.
#[tauri::command]
pub async fn appliquer_schema_touches(
    etat: tauri::State<'_, EtatJouer>,
    profil: String,
    schema: String,
) -> Result<String, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || schema_touches(&contexte, &profil, &schema)).await
}

/// Pose un préréglage de diagnostic dans un profil.
#[tauri::command]
pub async fn appliquer_variables_diagnostic(
    etat: tauri::State<'_, EtatJouer>,
    profil: String,
    prereglage: String,
) -> Result<String, String> {
    let contexte = etat.contexte().clone();
    en_tache_de_fond(move || variables_diagnostic(&contexte, &profil, &prereglage)).await
}

// ---------------------------------------------------------------------------------------------------------------
// Travail
// ---------------------------------------------------------------------------------------------------------------

/// Qualités pour une machine donnée.
pub fn qualites_de(contexte: &Contexte, machine: &machine::Machine) -> Result<QualitesVue, String> {
    let (profils, _, choisi) = profils_et_choix(contexte, None)?;
    Ok(QualitesVue {
        proposition: qualites::proposer(machine),
        profils: profils.into_iter().map(|p| p.nom).collect(),
        profil: choisi,
    })
}

/// Pose les variables d'une qualité dans un profil ; refus au-dessus de la machine sans `forcer`.
pub fn appliquer_qualite_avec(
    contexte: &Contexte,
    machine: &machine::Machine,
    profil: &str,
    qualite: &str,
    forcer: bool,
) -> Result<String, String> {
    let profil = recu(profil, LONGUEUR_MAX)?;
    let maximum = qualites::proposer(machine).proposee.unwrap_or(Qualite::Basse);
    let choisie = qualites::resoudre(qualite, maximum, forcer).map_err(|refus| refus.message(qualite))?;
    let (profil, _) = trouver_profil(contexte, &profil)?;
    let mut edition = Edition::ouvrir(&fichier_config(contexte)?).map_err(|echec| echec.message)?;
    edition
        .modifier_lot(&profil.nom, &choisie.changements(), false)
        .map_err(|echec| echec.message)?;
    let mut message = texte_avec(
        "qualite.page.appliquee",
        &[("prereglage", &choisie.nom()), ("profil", &profil.nom)],
    );
    if choisie > maximum {
        message.push(' ');
        message.push_str(&texte("qualite.page.forcee"));
    }
    Ok(message)
}

/// Lit (et règle si `actif` est donné) le mode diagnostic.
pub fn mode_diagnostic(contexte: &Contexte, actif: Option<bool>) -> Result<ModeDiagnosticVue, String> {
    let message = match actif {
        Some(actif) => {
            let mut edition = Edition::ouvrir(&fichier_config(contexte)?).map_err(|echec| echec.message)?;
            edition
                .modifier_reglage("mode_diagnostic", if actif { "true" } else { "false" }, false)
                .map_err(|echec| echec.message)?;
            Some(texte(if actif {
                "diagnostic.mode.allume_message"
            } else {
                "diagnostic.mode.eteint_message"
            }))
        }
        None => None,
    };
    let config = contexte.charger_config()?;
    Ok(ModeDiagnosticVue {
        actif: config.mode_diagnostic,
        dossier: config
            .racine
            .join(rapport_probleme::DOSSIER_JOURNAUX)
            .join(rapport_probleme::DOSSIER_DIAGNOSTIC)
            .display()
            .to_string(),
        message,
    })
}

/// Vérifications pour le cache du profil choisi (ou du profil par défaut).
pub fn verifier_pc(contexte: &Contexte, profil: Option<&str>) -> Result<VerificationsVue, String> {
    let (profils, config, choisi) = profils_et_choix(contexte, profil)?;
    let Some(profil) = choisi.and_then(|nom| profils.into_iter().find(|p| p.nom == nom)) else {
        return Ok(VerificationsVue {
            profil: None,
            verifications: Vec::new(),
        });
    };
    let cache = profil.chemin_cache(&config.racine);
    Ok(VerificationsVue {
        profil: Some(profil.nom.clone()),
        verifications: verifications_pc::verifier(&cache),
    })
}

/// Le Bureau du profil Windows s'il existe, sinon ses Documents, sinon lui-même ; vide sans profil Windows.
pub fn dossier_propose(profil_windows: Option<&Path>) -> String {
    let Some(base) = profil_windows else {
        return String::new();
    };
    ["Desktop", "Documents"]
        .iter()
        .map(|nom| base.join(nom))
        .find(|dossier| dossier.is_dir())
        .unwrap_or_else(|| base.to_path_buf())
        .display()
        .to_string()
}

/// Dossiers protégés de tous les profils et des réglages : le rapport n'est jamais écrit dedans.
fn proteges_de_tous(profils: &[Profil], config: &Config) -> ListeProtegee {
    let mut liste = ListeProtegee::avec_autres_lanceurs();
    for profil in profils {
        let jeu = profil.dossier_jeu().ok();
        for dossier in gardes::proteges_des_donnees(profil, config, jeu.as_deref()).dossiers() {
            liste.ajouter(dossier.genre, dossier.chemin.clone());
        }
    }
    for dossier in &config.dossiers_proteges {
        liste.ajouter(jlvi_core::chemins::GenreProtege::Sauvegardes, dossier.clone());
    }
    liste
}

/// Écrit le rapport dans `dossier`.
pub fn rapport(
    contexte: &Contexte,
    dossier: &str,
    mut assainisseur: Assainisseur,
    machine: &str,
) -> Result<RapportVue, String> {
    let dossier = recu(dossier, LONGUEUR_DOSSIER_MAX)?;
    let (profils, config, _) = profils_et_choix(contexte, None)?;
    for profil in &profils {
        if let Ok(jeu) = profil.dossier_jeu() {
            assainisseur = assainisseur.avec_dossier_du_jeu(jeu);
        }
    }
    let proteges = proteges_de_tous(&profils, &config);
    let fichier = rapport_probleme::ecrire(&config.racine, Path::new(&dossier), &proteges, &assainisseur, machine)?;
    let fichier = fichier.display().to_string();
    Ok(RapportVue {
        message: texte_avec("diagnostic.rapport.fait", &[("fichier", &fichier)]),
        fichier,
    })
}

/// Vue de l'onglet Mods pour le profil demandé (ou le profil par défaut) ; le dossier est préparé.
pub fn vue_mods(contexte: &Contexte, profil: Option<&str>, message: Option<String>) -> Result<ModsVue, String> {
    let (profils, config, choisi) = profils_et_choix(contexte, profil)?;
    let noms = profils.iter().map(|p| p.nom.clone()).collect();
    let Some(profil) = choisi.and_then(|nom| profils.into_iter().find(|p| p.nom == nom)) else {
        return Ok(ModsVue {
            profils: noms,
            profil: None,
            liste: None,
            couche_compatible: false,
            message,
        });
    };
    let jeu = profil.dossier_jeu().ok();
    let proteges = gardes::proteges_des_donnees(&profil, &config, jeu.as_deref());
    mods::preparer_dossier(&config.racine, &profil.nom, &proteges)?;
    let liste = mods::lister(&config.racine, &profil.nom)?;
    let couche_compatible = fonctions_couche::relever(&gardes::exe_du_paquet(&profil)).script_hooks;
    Ok(ModsVue {
        profils: noms,
        profil: Some(profil.nom.clone()),
        liste: Some(liste),
        couche_compatible,
        message,
    })
}

/// Active ou désactive un fichier ; activer demande `confirme` (l'avertissement a été montré).
pub fn activer(contexte: &Contexte, profil: &str, fichier: &str, actif: bool, confirme: bool) -> Result<ModsVue, String> {
    let fichier = recu(fichier, LONGUEUR_MAX)?;
    if actif && !confirme {
        return Err(texte("mods.refus.confirmation"));
    }
    let (profil, config) = trouver_profil(contexte, &recu(profil, LONGUEUR_MAX)?)?;
    let jeu = profil.dossier_jeu().ok();
    let proteges = gardes::proteges_des_donnees(&profil, &config, jeu.as_deref());
    mods::activer(&config.racine, &profil.nom, &fichier, actif, &proteges)?;
    let message = texte_avec(
        if actif {
            "mods.ecrit.active"
        } else {
            "mods.ecrit.desactive"
        },
        &[("fichier", &fichier), ("profil", &profil.nom)],
    );
    vue_mods(contexte, Some(&profil.nom), Some(message))
}

/// Règle la prise en charge des mods du profil.
pub fn regler_mods(contexte: &Contexte, profil: &str, actif: bool) -> Result<ModsVue, String> {
    let (profil, config) = trouver_profil(contexte, &recu(profil, LONGUEUR_MAX)?)?;
    let jeu = profil.dossier_jeu().ok();
    let proteges = gardes::proteges_des_donnees(&profil, &config, jeu.as_deref());
    mods::regler_prise_en_charge(&config.racine, &profil.nom, actif, &proteges)?;
    let message = texte_avec(
        if actif {
            "mods.ecrit.prise_en_charge_allumee"
        } else {
            "mods.ecrit.prise_en_charge_eteinte"
        },
        &[("profil", &profil.nom)],
    );
    vue_mods(contexte, Some(&profil.nom), Some(message))
}

/// Pose un schéma de touches dans le profil.
pub fn schema_touches(contexte: &Contexte, profil: &str, schema: &str) -> Result<String, String> {
    let schema = Schema::depuis(schema).ok_or_else(|| texte_avec("erreur.interne", &[("detail", "schema")]))?;
    let vue = crate::commandes_touches::ecrire(
        contexte,
        &recu(profil, LONGUEUR_MAX)?,
        &ChangementTouches::Schema(schema),
        None,
    )?;
    Ok(vue.message.unwrap_or_default())
}

/// Pose un préréglage de diagnostic dans un profil (variables avancées, d'une liste fermée).
pub fn variables_diagnostic(contexte: &Contexte, profil: &str, prereglage: &str) -> Result<String, String> {
    let changement = edition::prereglage_diagnostic(prereglage.trim())
        .ok_or_else(|| texte_avec("erreur.interne", &[("detail", "prereglage")]))?;
    let (profil, _) = trouver_profil(contexte, &recu(profil, LONGUEUR_MAX)?)?;
    let mut edition = Edition::ouvrir(&fichier_config(contexte)?).map_err(|echec| echec.message)?;
    edition
        .modifier_lot(&profil.nom, std::slice::from_ref(&changement), true)
        .map_err(|echec| echec.message)?;
    let variable = changement.cle.trim_start_matches("variables.").to_owned();
    Ok(texte_avec(
        "parametres.diagnostic.applique",
        &[
            ("variable", &variable),
            ("valeur", changement.saisie.as_deref().unwrap_or_default()),
            ("profil", &profil.nom),
        ],
    ))
}

#[cfg(test)]
mod tests;
