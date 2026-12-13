//! Commandes de la page Machine et du premier lancement (jalon 214) : relevé de ce PC, configuration recommandée,
//! puis écriture de `jlvi.json` sur un clic seulement.
//!
//! Tout le travail est celui de `jlvi-launcher.exe machine` et `configurer` : [`jlvi_core::machine`] pour le relevé,
//! [`jlvi_core::recommandation`] pour la proposition ([`recommandation::proposer_avec_racine`]) et l'écriture
//! ([`recommandation::ecrire_proposition`], atomique). La page ne donne jamais le chemin de `jlvi.json` : c'est
//! toujours `%LOCALAPPDATA%\JLVI\jlvi.json`, ou `donnees\jlvi.json` à côté de l'exe en mode portable
//! ([`EtatMachine::reel`], [`jlvi_core::portable`]). Elle peut seulement proposer une autre racine,
//! refusée comme dans `configurer` (chemin réseau, relatif, dans le jeu ou dans un paquet).
//!
//! Ce qui est écrit est exactement la dernière proposition affichée : chaque proposition reçoit un numéro, gardé ici
//! avec elle, et [`enregistrer_configuration`] refuse un autre numéro. Un `jlvi.json` existant n'est remplacé
//! qu'avec `remplacer`, que la page n'envoie qu'après une confirmation. Chaque écriture est notée dans `jlvi.log`.
//!
//! Chaque commande a sa permission `allow-…`, générée par `build.rs` (liste `COMMANDES`) et accordée dans
//! `capabilities\principale.json` ; [`COMMANDES_MACHINE`] les énumère pour les tests.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use jlvi_core::config::{self, Erreur};
use jlvi_core::journal::JournalLanceur;
use jlvi_core::machine::{self, Machine};
use jlvi_core::recommandation::{self, DecisionAffichee, Ecriture, Proposition};
use jlvi_core::textes::{texte, texte_avec};
use serde::Serialize;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_MACHINE: &[&str] = &[
    "textes_machine",
    "etat_configuration",
    "releve_machine",
    "proposer_configuration",
    "enregistrer_configuration",
];

/// Clés de `fr.json` que la page Machine (`ui\src\pages\machine.ts`) demande par [`textes_machine`]. Le test
/// `cles_de_la_page_declarees` relit la page : chaque clé citée doit être ici, et chaque clé d'ici citée.
pub const CLES_MACHINE: &[&str] = &[
    "onglet.machine",
    "commun.patienter",
    "commun.relire",
    "commun.annuler",
    "machine.titre",
    "machine.page.lecture_seule",
    "machine.page.premier_titre",
    "machine.page.premier_texte",
    "machine.page.existe_texte",
    "machine.page.releve_titre",
    "machine.page.proposition_titre",
    "machine.page.colonne_element",
    "machine.page.colonne_valeur",
    "machine.page.colonne_reglage",
    "machine.page.colonne_propose",
    "machine.page.colonne_raison",
    "machine.page.paquets",
    "machine.page.avertissements",
    "machine.page.notes",
    "machine.page.racine",
    "machine.page.json_titre",
    "machine.page.enregistrer",
    "machine.page.autre_racine",
    "machine.page.racine_libelle",
    "machine.page.racine_proposer",
    "machine.page.proposer",
    "machine.page.remplacer",
    "machine.page.remplacer_confirmer",
    "machine.page.remplacer_texte",
];

/// Dossier des journaux sous la racine (le même que `jlvi_cli::DOSSIER_JOURNAUX`).
const DOSSIER_JOURNAUX: &str = "journaux";
/// Longueur maximale d'une racine reçue de la page, en caractères.
const LONGUEUR_RACINE_MAX: usize = 1024;
/// Paquets trouvés nommés au plus dans la vue ; les autres sont comptés.
const PAQUETS_MAX: usize = 50;

// ---------------------------------------------------------------------------------------------------------------
// État
// ---------------------------------------------------------------------------------------------------------------

/// Ce que les commandes gardent et demandent au système ; les tests le remplacent (fichier temporaire, machine
/// inventée).
pub struct EtatMachine {
    /// `jlvi.json` à écrire ; `None` si son emplacement est inconnu (`%LOCALAPPDATA%` absent).
    fichier: Option<PathBuf>,
    /// Relevé de la machine ([`machine::relever`] pour le vrai système).
    relever: fn() -> Machine,
    /// Dernière proposition affichée, avec son numéro.
    derniere: Mutex<(u64, Option<Proposition>)>,
}

impl EtatMachine {
    /// Le vrai système : `%LOCALAPPDATA%\JLVI\jlvi.json` (ou `donnees\jlvi.json` en mode portable) et le vrai relevé.
    pub fn reel() -> Self {
        Self::nouveau(config::fichier_config_par_defaut(), machine::relever)
    }

    /// Un état pour ce `jlvi.json` et ce relevé.
    pub fn nouveau(fichier: Option<PathBuf>, relever: fn() -> Machine) -> Self {
        Self {
            fichier,
            relever,
            derniere: Mutex::new((0, None)),
        }
    }

    fn fichier(&self) -> Result<PathBuf, String> {
        self.fichier
            .clone()
            .ok_or_else(|| texte("erreur.reglages_introuvables"))
    }

    fn derniere(&self) -> std::sync::MutexGuard<'_, (u64, Option<Proposition>)> {
        // Un verrou empoisonné garde une proposition entière : elle reste utilisable.
        self.derniere.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Vues rendues à la page
// ---------------------------------------------------------------------------------------------------------------

/// Où en sont les réglages : la page choisit l'écran de premier lancement si `jlvi.json` manque.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EtatConfiguration {
    /// `jlvi.json` existe.
    pub existe: bool,
    /// Son chemin, pour l'affichage.
    pub fichier: String,
}

/// Une ligne du relevé, déjà en français.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LigneMachine {
    pub libelle: String,
    pub valeur: String,
    /// Faux quand la valeur n'a pas pu être lue.
    pub connue: bool,
}

/// Le relevé, en résumé lisible : une ligne par élément, les paquets trouvés à part.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VueMachine {
    pub lignes: Vec<LigneMachine>,
    /// Paquets trouvés (« dossier · exe · famille »), au plus [`PAQUETS_MAX`].
    pub paquets: Vec<String>,
    /// Nombre de paquets trouvés.
    pub nombre_paquets: usize,
}

/// La proposition affichée : relevé, décisions avec leurs raisons, avertissements, notes et `jlvi.json` à écrire.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VueProposition {
    /// À renvoyer à [`enregistrer_configuration`].
    pub numero: u64,
    pub fichier: String,
    pub racine: String,
    /// `jlvi.json` existe déjà : seul un remplacement confirmé l'écrira.
    pub existe: bool,
    pub machine: VueMachine,
    pub decisions: Vec<DecisionAffichee>,
    /// « Réglages de la couche : … ».
    pub reglages: String,
    pub avertissements: Vec<String>,
    pub notes: Vec<String>,
    /// Le texte exact de `jlvi.json` qui sera écrit.
    pub json: String,
}

/// Ce que [`enregistrer_configuration`] a fait.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VueEcriture {
    pub fichier: String,
    pub remplacee: bool,
    /// Message à afficher, en français.
    pub message: String,
}

fn vue_machine(machine: &Machine) -> VueMachine {
    let libelle_paquet = texte("machine.paquet.libelle");
    let mut lignes = Vec::new();
    let mut paquets = Vec::new();
    for ligne in machine.lignes() {
        if ligne.libelle == libelle_paquet && !machine.paquets.is_empty() {
            if paquets.len() < PAQUETS_MAX {
                paquets.push(ligne.valeur);
            }
            continue;
        }
        lignes.push(LigneMachine {
            libelle: ligne.libelle,
            valeur: ligne.valeur,
            connue: ligne.connue,
        });
    }
    VueMachine {
        lignes,
        paquets,
        nombre_paquets: machine.paquets.len(),
    }
}

fn vue_proposition(numero: u64, proposition: &Proposition) -> Result<VueProposition, String> {
    let reco = &proposition.recommandation;
    Ok(VueProposition {
        numero,
        fichier: proposition.fichier.display().to_string(),
        racine: proposition.config.racine.display().to_string(),
        existe: proposition.existe,
        machine: vue_machine(&proposition.machine),
        decisions: reco.decisions_affichees(),
        reglages: reco.texte_reglages(),
        avertissements: reco.avertissements.iter().map(|a| a.texte.clone()).collect(),
        notes: reco.notes.iter().map(|n| n.texte.clone()).collect(),
        json: proposition.config.vers_json().map_err(|erreur| erreur.texte())?,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Travail, testable sans Tauri
// ---------------------------------------------------------------------------------------------------------------

/// État des réglages.
pub fn etat(etat: &EtatMachine) -> Result<EtatConfiguration, String> {
    let fichier = etat.fichier()?;
    Ok(EtatConfiguration {
        existe: fichier.exists(),
        fichier: fichier.display().to_string(),
    })
}

/// La racine demandée par la page : un texte court, sans caractère de contrôle ; vide ou absente, la racine par
/// défaut (le dossier de `jlvi.json`).
fn racine_demandee(fichier: &std::path::Path, racine: Option<&str>) -> Result<PathBuf, String> {
    match racine.map(str::trim).filter(|r| !r.is_empty()) {
        None => Ok(fichier.parent().map(PathBuf::from).unwrap_or_default()),
        Some(r) if r.chars().count() > LONGUEUR_RACINE_MAX || r.chars().any(char::is_control) => {
            let debut: String = r.chars().filter(|c| !c.is_control()).take(80).collect();
            let raison = Erreur::nouvelle("raison.chemin_absolu")
                .avec("champ", "racine")
                .avec("valeur", debut.as_str());
            Err(Erreur::nouvelle("refus.racine")
                .avec("dossier", debut)
                .avec_raison("raison", raison)
                .texte())
        }
        Some(r) => Ok(PathBuf::from(r.trim_end_matches('\\'))),
    }
}

/// Relève la machine (seulement si `releve` manque), prépare la proposition pour cette racine et la garde comme
/// dernière affichée.
pub fn proposer(etat: &EtatMachine, racine: Option<&str>, releve: Option<Machine>) -> Result<VueProposition, String> {
    let fichier = etat.fichier()?;
    let racine = racine_demandee(&fichier, racine)?;
    let machine = releve.unwrap_or_else(etat.relever);
    let proposition =
        recommandation::proposer_avec_racine(&fichier, &racine, machine).map_err(|erreur| erreur.texte())?;
    let mut derniere = etat.derniere();
    derniere.0 += 1;
    let vue = vue_proposition(derniere.0, &proposition)?;
    derniere.1 = Some(proposition);
    Ok(vue)
}

/// Écrit la dernière proposition affichée, si `numero` est le sien. Sans `remplacer`, un `jlvi.json` existant n'est
/// jamais touché.
pub fn enregistrer(etat: &EtatMachine, numero: u64, remplacer: bool) -> Result<VueEcriture, String> {
    let derniere = etat.derniere();
    let proposition = match &derniere.1 {
        Some(proposition) if derniere.0 == numero => proposition,
        _ => return Err(texte("machine.page.perimee")),
    };
    // Avant toute écriture : la racine, ses sous-dossiers et le dossier de jlvi.json, d'après les chemins finals (S1,
    // S7), comme `jlvi-launcher.exe configurer`.
    recommandation::verifier_ecritures(proposition, &jlvi_cli::SOUS_DOSSIERS_ECRITS).map_err(|refus| {
        match refus.texte_aide() {
            Some(aide) => format!("{}\n{aide}", refus.message),
            None => refus.message,
        }
    })?;
    let ecriture = recommandation::ecrire_proposition(proposition, remplacer).map_err(|erreur| erreur.texte())?;
    let fichier = proposition.fichier.display().to_string();
    let (cle, remplacee) = match ecriture {
        Ecriture::Creee => ("machine.page.enregistree", false),
        Ecriture::Remplacee => ("machine.page.remplacee", true),
    };
    let message = texte_avec(cle, &[("fichier", &fichier)]);
    // Comme jlvi-launcher.exe : l'écriture est notée dans jlvi.log ; un journal impossible à écrire n'annule rien.
    let _ = JournalLanceur::dans(proposition.config.racine.join(DOSSIER_JOURNAUX)).ajouter(&message);
    Ok(VueEcriture {
        fichier,
        remplacee,
        message,
    })
}

/// Fait `travail` hors du fil de la fenêtre : le relevé lit les disques et peut prendre quelques secondes.
async fn en_arriere_plan<T, F>(travail: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes
// ---------------------------------------------------------------------------------------------------------------

/// Textes de la page Machine : les clés de [`CLES_MACHINE`], depuis `fr.json` embarqué.
#[tauri::command]
pub fn textes_machine() -> BTreeMap<&'static str, String> {
    CLES_MACHINE.iter().map(|&cle| (cle, texte(cle))).collect()
}

/// `jlvi.json` existe-t-il ? Lecture de son existence seulement.
#[tauri::command]
pub fn etat_configuration(etat: tauri::State<'_, EtatMachine>) -> Result<EtatConfiguration, String> {
    self::etat(&etat)
}

/// Relevé de ce PC, en lecture seule.
#[tauri::command]
pub async fn releve_machine(etat: tauri::State<'_, EtatMachine>) -> Result<VueMachine, String> {
    let relever = etat.relever;
    en_arriere_plan(move || Ok(vue_machine(&relever()))).await
}

/// Relève ce PC et propose sa configuration, pour la racine par défaut ou `racine`. Rien n'est écrit.
#[tauri::command]
pub async fn proposer_configuration(
    etat: tauri::State<'_, EtatMachine>,
    racine: Option<String>,
) -> Result<VueProposition, String> {
    let relever = etat.relever;
    let machine = en_arriere_plan(move || Ok(relever())).await?;
    proposer(&etat, racine.as_deref(), Some(machine))
}

/// Écrit la proposition `numero`, la dernière affichée ; `remplacer` seulement après confirmation dans la page.
#[tauri::command]
pub fn enregistrer_configuration(
    etat: tauri::State<'_, EtatMachine>,
    numero: u64,
    remplacer: bool,
) -> Result<VueEcriture, String> {
    enregistrer(&etat, numero, remplacer)
}

#[cfg(test)]
mod tests;
