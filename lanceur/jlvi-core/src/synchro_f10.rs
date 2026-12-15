//! Synchro du menu F10 vers JLVI : les réglages changés en jeu reviennent dans le profil.
//!
//! Une couche qui la connaît (`larp-hle\src\settings\sync.rs` de la couche JLVI, repris de MiniXS v2.1.2) reçoit de
//! JLVI `LARP_LAUNCHER_SYNC=1` et `LARP_F10_SYNC_PATH=<racine>\f10-sync\<PROFIL>.json` ([`fichier_du_profil`],
//! module `environnement`). Elle n'y verrouille plus les réglages que fixe une variable du profil, et y écrit à chaque
//! changement fait dans F10, par un `.tmp` renommé, les changements de la partie :
//!
//! ```json
//! {"version": 1, "updated_unix_ms": 1765540800000,
//!  "changes": {"fov_third_on_foot": "100"},
//!  "env": {"LARP_FOV_THIRD_ON_FOOT": "100"}}
//! ```
//!
//! `changes` nomme chaque réglage par sa clé de `settings.ini` (que F10 a déjà écrit dans la copie des sauvegardes) ;
//! `env` donne la valeur que prend la variable du réglage, `""` pour la retirer.
//!
//! [`synchroniser`] lit ce fichier quand la partie est finie (et avant une partie, s'il en reste un d'une partie dont
//! JLVI n'a pas vu la fin), contrôle tout avant d'écrire, reporte les variables de `env` dans le profil par
//! [`Edition::modifier_lot`] (un instantané de l'ancienne version, une écriture atomique), puis met le fichier de côté
//! dans `<racine>\f10-sync\lus` (les [`GARDES`] plus récents de chaque profil y restent). Refusé, et dit :
//! - un fichier plus grand que [`TAILLE_MAX`], un lien, un texte illisible, un JSON qui n'est pas ce format ou d'une
//!   autre version : rien n'est reporté, le fichier est mis de côté ;
//! - une variable que JLVI ne connaît pas, de mode avancé, tenue ou posée par JLVI, de code tiers, un chemin, ou une
//!   valeur qui n'est pas de son type ([`edition::changement_de_synchro`], les refus de la page Paramètres) : elle seule
//!   est écartée, les autres sont reportées.
//!
//! Rien n'est jamais écrit dans le dossier du jeu ni dans un paquet : seulement le profil, ses instantanés et
//! `<racine>\f10-sync`, contrôlés comme les autres dossiers de la racine ([`ListeProtegee::verifier_racine`]).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::chemins::ListeProtegee;
use crate::config::{self, Json};
use crate::edition::{self, Changement, Edition};
use crate::gardes;
use crate::textes::{texte, texte_avec};

/// Sous-dossier de la racine où la couche écrit les changements de F10, un fichier par profil.
pub const DOSSIER: &str = "f10-sync";
/// Sous-dossier où les fichiers lus sont mis de côté.
#[cfg(windows)]
pub const DOSSIER_LUS: &str = r"f10-sync\lus";
/// Sous Linux, avec des barres obliques.
#[cfg(not(windows))]
pub const DOSSIER_LUS: &str = "f10-sync/lus";
/// Taille maximale d'un fichier lu.
pub const TAILLE_MAX: u64 = 64 * 1024;
/// Fichiers lus gardés par profil dans [`DOSSIER_LUS`].
pub const GARDES: usize = 50;
/// Version du format lu.
pub const VERSION: u64 = 1;

/// Fichier de la synchro d'un profil : `<racine>\f10-sync\<PROFIL>.json`.
pub fn fichier_du_profil(racine: &Path, profil: &str) -> PathBuf {
    racine.join(DOSSIER).join(format!("{profil}.json"))
}

/// Le contenu d'un fichier de la synchro.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Synchro {
    /// Dernier changement, en millisecondes depuis 1970.
    pub mis_a_jour_ms: u64,
    /// Réglages de `settings.ini` changés, dans l'ordre du fichier.
    pub changements: Vec<(String, String)>,
    /// Variables et leur nouvelle valeur (`""` : retirée), dans l'ordre du fichier.
    pub variables: Vec<(String, String)>,
}

/// Lit un fichier de la synchro ; `Err` donne la raison, en français.
pub fn analyser(texte_json: &str) -> Result<Synchro, String> {
    let invalide = |detail: &str| texte_avec("synchro_f10.raison.format", &[("detail", detail)]);
    // Le lecteur de JLVI garde l'ordre des champs : les variables sont reportées dans l'ordre du fichier.
    let valeur = config::analyser_json(texte_json.trim_start_matches('\u{feff}'), Path::new(DOSSIER))
        .map_err(|erreur| invalide(&erreur.texte()))?;
    let Json::Objet(champs) = valeur else {
        return Err(invalide("version, changes, env"));
    };
    let champ = |nom: &str| champs.iter().find(|(cle, _)| cle == nom).map(|(_, valeur)| valeur);
    let nombre = |nom: &str| match champ(nom) {
        Some(Json::Nombre(n)) => n.as_u64(),
        _ => None,
    };
    if nombre("version") != Some(VERSION) {
        let version = match champ("version") {
            Some(Json::Nombre(n)) => n.to_string(),
            Some(Json::Texte(t)) => montrer(t),
            _ => String::new(),
        };
        return Err(texte_avec("synchro_f10.raison.version", &[("version", &version)]));
    }
    let paires = |nom: &str, obligatoire: bool| -> Result<Vec<(String, String)>, String> {
        match champ(nom) {
            None if !obligatoire => Ok(Vec::new()),
            Some(Json::Objet(paires)) => paires
                .iter()
                .map(|(cle, valeur)| {
                    valeur
                        .comme_texte()
                        .map(|texte| (cle.clone(), texte.to_owned()))
                        .ok_or_else(|| invalide(&format!("{nom}.{}", montrer(cle))))
                })
                .collect(),
            _ => Err(invalide(nom)),
        }
    };
    Ok(Synchro {
        mis_a_jour_ms: nombre("updated_unix_ms").unwrap_or(0),
        changements: paires("changes", true)?,
        variables: paires("env", false)?,
    })
}

/// Ce que [`synchroniser`] a fait.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rapport {
    pub profil: String,
    /// Le fichier lu.
    pub fichier: PathBuf,
    /// Réglages de `settings.ini` changés en jeu, tels que la couche les nomme.
    pub changements: Vec<(String, String)>,
    /// Variables posées ou changées dans le profil.
    pub posees: Vec<(String, String)>,
    /// Variables retirées du profil.
    pub retirees: Vec<String>,
    /// Variables déjà à cette valeur dans le profil.
    pub inchangees: Vec<String>,
    /// Variables écartées : nom, valeur, raison.
    pub refusees: Vec<(String, String, String)>,
    /// Ancienne version du profil.
    pub instantanes: Vec<PathBuf>,
    /// Fichier lu, mis de côté.
    pub mis_de_cote: Option<PathBuf>,
    /// Fichier refusé en entier : la raison (rien n'est reporté).
    pub erreur: Option<String>,
    /// Avertissements de l'écriture du profil.
    pub avertissements: Vec<String>,
}

impl Rapport {
    /// Le profil a changé.
    pub fn profil_modifie(&self) -> bool {
        !self.posees.is_empty() || !self.retirees.is_empty()
    }

    /// Lignes à montrer, en français.
    pub fn lignes(&self) -> Vec<String> {
        let mut lignes = Vec::new();
        let fichier = self.fichier.display().to_string();
        if let Some(erreur) = &self.erreur {
            lignes.push(texte_avec(
                "synchro_f10.refuse",
                &[("fichier", &fichier), ("raison", erreur)],
            ));
        } else {
            let changements = if self.changements.is_empty() {
                texte("commun.aucun")
            } else {
                liste(self.changements.iter().map(|(cle, valeur)| format!("{cle} = {valeur}")))
            };
            lignes.push(texte_avec(
                "synchro_f10.changements",
                &[("profil", &self.profil), ("liste", &changements)],
            ));
            if self.profil_modifie() {
                let posees = self.posees.iter().map(|(nom, valeur)| format!("{nom}={valeur}"));
                let retirees = self
                    .retirees
                    .iter()
                    .map(|nom| texte_avec("synchro_f10.retiree", &[("variable", nom)]));
                lignes.push(texte_avec(
                    "synchro_f10.reportes",
                    &[("profil", &self.profil), ("liste", &liste(posees.chain(retirees)))],
                ));
            } else if self.refusees.is_empty() {
                lignes.push(texte_avec("synchro_f10.rien_a_reporter", &[("profil", &self.profil)]));
            }
            if !self.inchangees.is_empty() {
                lignes.push(texte_avec(
                    "synchro_f10.inchangees",
                    &[("liste", &self.inchangees.join(", "))],
                ));
            }
            for (nom, valeur, raison) in &self.refusees {
                lignes.push(texte_avec(
                    "synchro_f10.variable_refusee",
                    &[("variable", nom), ("valeur", valeur), ("raison", raison)],
                ));
            }
            for instantane in &self.instantanes {
                lignes.push(texte_avec(
                    "synchro_f10.instantane",
                    &[("fichier", &instantane.display().to_string())],
                ));
            }
            lignes.extend(self.avertissements.iter().cloned());
        }
        if let Some(mis_de_cote) = &self.mis_de_cote {
            lignes.push(texte_avec(
                "synchro_f10.mis_de_cote",
                &[("fichier", &mis_de_cote.display().to_string())],
            ));
        }
        lignes
    }
}

/// Texte d'une liste, éléments joints par des virgules.
fn liste(elements: impl Iterator<Item = String>) -> String {
    elements.collect::<Vec<_>>().join(", ")
}

/// Texte d'une valeur lue dans le fichier, pour un message : caractères de contrôle remplacés, longueur bornée.
fn montrer(valeur: &str) -> String {
    const LONGUEUR: usize = 120;
    let mut sortie: String = valeur
        .chars()
        .take(LONGUEUR)
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect();
    if valeur.chars().count() > LONGUEUR {
        sortie.push('…');
    }
    sortie
}

/// Lit le fichier de la synchro du profil `nom` s'il y en a un, reporte ses variables dans le profil et le met de
/// côté (règles en tête du module). `None` : aucun fichier. Une erreur de lecture ou d'écriture est dans
/// [`Rapport::erreur`] ou [`Rapport::avertissements`] : la synchro ne fait jamais échouer une partie.
pub fn synchroniser(edition: &mut Edition, nom: &str) -> Option<Rapport> {
    let racine = edition.config().racine.clone();
    let profil = edition.lire_profil(nom).ok()?;
    let fichier = fichier_du_profil(&racine, &profil.nom);
    let infos = fs::symlink_metadata(&fichier).ok()?;
    let mut rapport = Rapport {
        profil: profil.nom.clone(),
        fichier: fichier.clone(),
        ..Rapport::default()
    };
    let jeu = profil.dossier_jeu().ok();
    let proteges = gardes::proteges_des_donnees(&profil, edition.config(), jeu.as_deref());
    if let Err(refus) = verifier_dossiers(&proteges, &profil.nom, &racine) {
        rapport.erreur = Some(refus);
        return Some(rapport);
    }
    if infos.file_type().is_symlink() || !infos.is_file() {
        // Un lien ou un dossier à la place du fichier : rien n'est lu ni déplacé.
        rapport.erreur = Some(texte_avec(
            "refus.lien_sous_racine",
            &[("chemin", &fichier.display().to_string())],
        ));
        return Some(rapport);
    }
    match lire(&fichier).and_then(|texte_json| analyser(&texte_json)) {
        Err(raison) => rapport.erreur = Some(raison),
        Ok(synchro) => reporter(edition, &profil.nom, &synchro, &mut rapport),
    }
    match mettre_de_cote(&racine, &fichier, &profil.nom) {
        Ok(chemin) => rapport.mis_de_cote = Some(chemin),
        Err(message) => rapport.avertissements.push(message),
    }
    Some(rapport)
}

/// La racine et `f10-sync` (avec `lus`) : ni liens ni jonctions, ni dans un dossier protégé.
fn verifier_dossiers(proteges: &ListeProtegee, profil: &str, racine: &Path) -> Result<(), String> {
    proteges
        .verifier_racine(profil, racine, &[DOSSIER, DOSSIER_LUS])
        .map(|_| ())
        .map_err(|refus| match refus.texte_aide() {
            Some(aide) => format!("{} {aide}", refus.message),
            None => refus.message,
        })
}

/// Le texte du fichier : au plus [`TAILLE_MAX`] octets, en UTF-8.
fn lire(fichier: &Path) -> Result<String, String> {
    let mut octets = Vec::new();
    fs::File::open(fichier)
        .and_then(|ouvert| ouvert.take(TAILLE_MAX + 1).read_to_end(&mut octets))
        .map_err(|e| {
            texte_avec(
                "erreur.lecture",
                &[("chemin", &fichier.display().to_string()), ("detail", &e.to_string())],
            )
        })?;
    if octets.len() as u64 > TAILLE_MAX {
        return Err(texte_avec(
            "synchro_f10.raison.trop_grand",
            &[("nombre", &(TAILLE_MAX / 1024).to_string())],
        ));
    }
    String::from_utf8(octets).map_err(|_| texte_avec("synchro_f10.raison.format", &[("detail", "UTF-8")]))
}

/// Contrôle chaque variable, puis reporte celles qui passent dans le profil, en une seule écriture.
fn reporter(edition: &mut Edition, nom: &str, synchro: &Synchro, rapport: &mut Rapport) {
    rapport.changements = synchro
        .changements
        .iter()
        .map(|(cle, valeur)| (montrer(cle), montrer(valeur)))
        .collect();
    let Ok(profil) = edition.lire_profil(nom) else {
        return;
    };
    let mut changements: Vec<Changement> = Vec::new();
    let mut prevus: Vec<(String, String)> = Vec::new();
    for (variable, valeur) in &synchro.variables {
        if prevus.iter().any(|(deja, _)| deja == variable) {
            continue;
        }
        match edition::changement_de_synchro(variable, valeur) {
            Err(echec) => rapport
                .refusees
                .push((montrer(variable), montrer(valeur), echec.message)),
            Ok(_) if profil.variable(variable).unwrap_or("") == valeur => rapport.inchangees.push(variable.clone()),
            Ok(changement) => {
                changements.push(changement);
                prevus.push((variable.clone(), valeur.clone()));
            }
        }
    }
    if changements.is_empty() {
        return;
    }
    match edition.modifier_lot(nom, &changements, false) {
        Ok(compte) => {
            rapport.instantanes = compte.instantanes;
            rapport.avertissements = compte.avertissements;
            for (variable, valeur) in prevus {
                if valeur.is_empty() {
                    rapport.retirees.push(variable);
                } else {
                    rapport.posees.push((variable, valeur));
                }
            }
        }
        // Le profil entier est refusé (cas qui ne devrait pas arriver après les contrôles) : rien n'est reporté.
        Err(echec) => {
            for (variable, valeur) in prevus {
                rapport
                    .refusees
                    .push((montrer(&variable), montrer(&valeur), echec.message.clone()));
            }
        }
    }
}

/// Déplace le fichier lu dans `<racine>\f10-sync\lus\<AAAAMMJJ-HHMMSS>-<rang>-<PROFIL>.json`, puis garde les
/// [`GARDES`] plus récents de ce profil. Rend le nouveau chemin.
fn mettre_de_cote(racine: &Path, fichier: &Path, profil: &str) -> Result<PathBuf, String> {
    let dossier = racine.join(DOSSIER_LUS);
    fs::create_dir_all(&dossier).map_err(|e| config::erreur_ecriture(&dossier, &e).texte())?;
    let nom = format!("{profil}.json");
    let cible = edition::nom_libre(&dossier, &nom);
    if fs::rename(fichier, &cible).is_err() {
        let contenu = fs::read(fichier).map_err(|e| config::erreur_lecture(fichier, &e).texte())?;
        config::ecrire_atomique(&cible, &contenu).map_err(|e| e.texte())?;
        fs::remove_file(fichier).map_err(|e| config::erreur_ecriture(fichier, &e).texte())?;
    }
    // Les plus anciens au-delà de GARDES, et seulement eux (même règle de noms que les instantanés des réglages).
    edition::elaguer_au_dela(&dossier, &nom, GARDES);
    Ok(cible)
}

#[cfg(test)]
mod tests;
