//! Diagnostics en lecture seule (tâche T1B, fonction 11 du par. 4.1, règle S3).
//!
//! Ce module lit seulement, sans aucune API d'écriture (contrôlé par `outils\verifier-securite.ps1` et par le test
//! `aucune_api_d_ecriture_dans_ce_fichier`) :
//! - cartes graphiques par DXGI : nom, mémoire vidéo dédiée, version du pilote (NVIDIA au format 581.57), et la
//!   carte rapide d'un portable à deux cartes ;
//! - mémoire vive totale et libre ; place libre des disques fixes, et des disques du cache, des données et du jeu ;
//! - registre lu par `RegGetValueW` seulement : fichier d'échange, planification GPU matérielle (HAGS), GPU préféré
//!   de l'exe du paquet, version de Windows ;
//! - secteur ou batterie, mode d'alimentation de Windows 11 et mode de gestion de l'alimentation actif ;
//! - logiciels en surimpression et remappeurs de manette qui tournent (liste des processus) ;
//! - définition et fréquence de l'écran principal ; élévation du processus (règle S2).
//!
//! Une valeur qui ne se lit pas vaut `None`, puis « inconnu » à l'affichage : rien ne panique. JLVI ne corrige
//! rien : le diagnostic dit ce qu'il voit, et c'est l'utilisateur qui agit s'il le veut (par. 3, S3).
//!
//! Repris du lanceur vodka (GPL-3.0, `launcher\src-tauri\src\pcsetup.rs`) et adapté : `facts()` (cartes DXGI,
//! filtre des cartes virtuelles, version NVIDIA), l'analyse de la valeur du fichier d'échange, et les listes
//! `REMAPPERS` et `OVERLAYS`. Contrairement à la page « PC Setup » de vodka, rien n'est jamais écrit.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use crate::journal;
use crate::textes::{texte, texte_avec};

/// Octets d'un « Go » affiché (2^30, comme vodka et le Gestionnaire des tâches).
const OCTETS_PAR_GO: f64 = (1u64 << 30) as f64;

/// Code Win32 `ERROR_FILE_NOT_FOUND` : la clé ou la valeur du registre n'existe pas.
const ERREUR_ABSENTE: u32 = 2;

/// Identifiant PCI de NVIDIA.
const FABRICANT_NVIDIA: u32 = 0x10de;

// ---------------------------------------------------------------------------------------------------------------
// Valeurs lues
// ---------------------------------------------------------------------------------------------------------------

/// Une carte graphique vue par DXGI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adaptateur {
    /// Nom donné par le pilote, par exemple « NVIDIA GeForce RTX 4060 Laptop GPU ».
    pub nom: String,
    /// Identifiant PCI du fabricant : 0x10DE NVIDIA, 0x1002 AMD, 0x8086 Intel.
    pub fabricant: u32,
    /// Mémoire vidéo dédiée, en octets.
    pub memoire_dediee: u64,
    /// Version du pilote : « 581.57 » pour NVIDIA, « a.b.c.d » pour les autres ; `None` si elle ne se lit pas.
    pub pilote: Option<String>,
    /// Carte rapide : celle que Windows donne en premier aux jeux (hautes performances), ou à défaut celle qui a le
    /// plus de mémoire vidéo. Une seule par relevé.
    pub rapide: bool,
}

/// Mémoire vive, en octets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memoire {
    pub totale: u64,
    pub libre: u64,
}

/// Dossier d'un profil dont on veut connaître le disque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageDisque {
    Cache,
    Donnees,
    Jeu,
}

/// Un disque et sa place, en octets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disque {
    /// Racine du volume sans barre finale : « C: », ou un dossier de montage.
    pub racine: String,
    /// Place libre pour l'utilisateur courant (quotas compris).
    pub libre: u64,
    pub total: u64,
    /// Dossiers du profil qui sont sur ce disque.
    pub usages: Vec<UsageDisque>,
}

/// Réglage du fichier d'échange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Echange {
    GereParWindows,
    /// Tailles fixes sur un ou plusieurs disques : la somme des tailles maximales des fichiers distincts, en Mo (comme
    /// vodka 0.6.3 : Windows peut utiliser tous les fichiers d'échange à la fois), et leur nombre.
    TailleFixe {
        max_mo: u64,
        fichiers: usize,
    },
    Desactive,
}

/// Planification du processeur graphique à accélération matérielle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hags {
    Activee,
    Desactivee,
    /// Valeur absente du registre : Windows garde son choix par défaut.
    NonReglee,
}

/// GPU préféré d'un exe, réglé dans Paramètres > Affichage > Graphiques.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuPrefere {
    Windows,
    Economie,
    Performances,
}

/// Source d'alimentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alimentation {
    Secteur,
    Batterie { pourcent: Option<u8> },
}

/// Mode d'alimentation de Windows 11 (Paramètres > Système > Alimentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeAlimentation {
    MeilleuresPerformances,
    Equilibre,
    EfficaciteEnergetique,
    /// Le mode de gestion actif n'est pas « Utilisation normale » : Windows n'offre pas le curseur, et c'est le mode
    /// de gestion qui décide.
    DecideParLePlan,
}

/// Famille d'un logiciel qui peut gêner le jeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SorteProcessus {
    /// Surimpression qui s'accroche à la présentation des images.
    Surimpression,
    /// Remappeur de manette, qui peut échanger ou doubler des boutons.
    Remappeur,
}

/// Un processus connu pour gêner, qui tourne au moment du relevé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessusGenant {
    /// Nom de l'exe tel que Windows le donne.
    pub exe: String,
    /// Nom du logiciel.
    pub logiciel: &'static str,
    pub pid: u32,
    pub sorte: SorteProcessus,
}

/// Mode de l'écran principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ecran {
    pub largeur: u32,
    pub hauteur: u32,
    /// `None` si Windows donne la fréquence « par défaut du matériel » (0 ou 1).
    pub frequence_hz: Option<u32>,
}

/// Une ligne du diagnostic, prête à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligne {
    pub libelle: String,
    /// Valeur en français, ou « inconnu ».
    pub valeur: String,
    /// `false` quand la valeur n'a pas pu être lue.
    pub connue: bool,
}

/// Tout ce que le diagnostic a lu. Chaque champ vaut `None` quand la lecture a échoué.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Releve {
    pub adaptateurs: Option<Vec<Adaptateur>>,
    pub memoire: Option<Memoire>,
    pub disques: Option<Vec<Disque>>,
    pub echange: Option<Echange>,
    pub hags: Option<Hags>,
    /// `None` : aucun exe demandé, donc pas de ligne. `Some(None)` : demandé mais illisible.
    pub gpu_prefere: Option<Option<GpuPrefere>>,
    /// Par exemple « 11 23H2 (22631.4602) ».
    pub windows: Option<String>,
    pub alimentation: Option<Alimentation>,
    pub mode_alimentation: Option<ModeAlimentation>,
    /// Nom du mode de gestion de l'alimentation actif, tel que Windows le donne (« Utilisation normale »).
    pub plan_alimentation: Option<String>,
    pub processus: Option<Vec<ProcessusGenant>>,
    pub ecran: Option<Ecran>,
    pub eleve: Option<bool>,
}

// ---------------------------------------------------------------------------------------------------------------
// Lectures
// ---------------------------------------------------------------------------------------------------------------

/// Relève tout le diagnostic. `emplacements` donne les dossiers du profil (cache, données, jeu) dont on veut le
/// disque ; `exe_paquet` ajoute la ligne du GPU préféré de cet exe.
pub fn relever(emplacements: &[(UsageDisque, &Path)], exe_paquet: Option<&Path>) -> Releve {
    Releve {
        adaptateurs: adaptateurs(),
        memoire: memoire(),
        disques: disques(emplacements),
        echange: echange(),
        hags: hags(),
        gpu_prefere: exe_paquet.map(gpu_prefere),
        windows: version_windows(),
        alimentation: alimentation(),
        mode_alimentation: mode_alimentation(),
        plan_alimentation: plan_alimentation(),
        processus: processus_genants(),
        ecran: ecran(),
        eleve: est_eleve(),
    }
}

/// Cartes graphiques matérielles, la carte rapide marquée. `None` si DXGI ne répond pas.
pub fn adaptateurs() -> Option<Vec<Adaptateur>> {
    systeme::adaptateurs()
}

/// Version du pilote NVIDIA (« 581.57 »), lue comme la ligne « Carte graphique » du diagnostic : celle de la carte
/// rapide si elle est NVIDIA, sinon de la première carte NVIDIA. `None` sans carte NVIDIA, ou si DXGI ou la version
/// ne se lisent pas. Lecture seule.
pub fn pilote_nvidia() -> Option<String> {
    adaptateurs().and_then(|cartes| pilote_nvidia_de(&cartes))
}

fn pilote_nvidia_de(cartes: &[Adaptateur]) -> Option<String> {
    let nvidia = |carte: &&Adaptateur| carte.fabricant == FABRICANT_NVIDIA && carte.pilote.is_some();
    cartes
        .iter()
        .filter(nvidia)
        .find(|carte| carte.rapide)
        .or_else(|| cartes.iter().find(nvidia))
        .and_then(|carte| carte.pilote.clone())
}

/// Mémoire vive totale et libre.
pub fn memoire() -> Option<Memoire> {
    systeme::memoire()
}

/// Disques fixes, plus le disque de chaque emplacement, avec les usages de chacun.
pub fn disques(emplacements: &[(UsageDisque, &Path)]) -> Option<Vec<Disque>> {
    let mut liste = systeme::disques_fixes().unwrap_or_default();
    for &(usage, chemin) in emplacements {
        let Some(racine) = systeme::racine_du_volume(chemin) else {
            continue;
        };
        let nom = racine.trim_end_matches('\\').to_owned();
        match liste.iter_mut().find(|d| d.racine.eq_ignore_ascii_case(&nom)) {
            Some(disque) => {
                if !disque.usages.contains(&usage) {
                    disque.usages.push(usage);
                }
            }
            None => {
                if let Some((libre, total)) = systeme::place(&racine) {
                    liste.push(Disque {
                        racine: nom,
                        libre,
                        total,
                        usages: vec![usage],
                    });
                }
            }
        }
    }
    (!liste.is_empty()).then_some(liste)
}

/// Place libre, en octets, du disque qui contient `chemin` (le dossier peut ne pas exister encore).
pub fn place_libre(chemin: &Path) -> Option<u64> {
    let racine = systeme::racine_du_volume(chemin)?;
    systeme::place(&racine).map(|(libre, _)| libre)
}

/// Réglage du fichier d'échange, lu dans le registre.
pub fn echange() -> Option<Echange> {
    systeme::echange()
}

/// Planification GPU matérielle, lue dans le registre.
pub fn hags() -> Option<Hags> {
    systeme::hags()
}

/// GPU préféré de `exe` (chemin complet), lu dans le registre de l'utilisateur.
pub fn gpu_prefere(exe: &Path) -> Option<GpuPrefere> {
    systeme::gpu_prefere(exe)
}

/// Version de Windows, par exemple « 11 23H2 (22631.4602) ».
pub fn version_windows() -> Option<String> {
    systeme::version_windows()
}

/// Secteur ou batterie.
pub fn alimentation() -> Option<Alimentation> {
    systeme::alimentation()
}

/// Mode d'alimentation de Windows 11.
pub fn mode_alimentation() -> Option<ModeAlimentation> {
    systeme::mode_alimentation()
}

/// Nom du mode de gestion de l'alimentation actif.
pub fn plan_alimentation() -> Option<String> {
    systeme::plan_alimentation()
}

/// Surimpressions et remappeurs connus qui tournent.
pub fn processus_genants() -> Option<Vec<ProcessusGenant>> {
    systeme::processus_genants()
}

/// Définition et fréquence de l'écran principal.
pub fn ecran() -> Option<Ecran> {
    systeme::ecran()
}

/// `Some(true)` si le processus tourne en administrateur (élévation UAC), ce que JLVI refuse (règle S2).
pub fn est_eleve() -> Option<bool> {
    systeme::est_eleve()
}

// ---------------------------------------------------------------------------------------------------------------
// Affichage en français
// ---------------------------------------------------------------------------------------------------------------

impl Releve {
    /// Lignes du diagnostic, dans l'ordre de l'écran (maquette du par. 5.6). Une valeur absente donne « inconnu ».
    pub fn lignes(&self) -> Vec<Ligne> {
        let inconnu = texte("commun.inconnu");
        let mut lignes = Vec::new();

        let cartes: &[Adaptateur] = self.adaptateurs.as_deref().unwrap_or_default();
        let rang_rapide = cartes.iter().position(|a| a.rapide).unwrap_or(0);
        let valeur_carte = |a: &Adaptateur| {
            texte_avec(
                "diagnostic.carte.valeur",
                &[
                    ("carte", &a.nom),
                    ("vram_go", &go(a.memoire_dediee)),
                    ("pilote", a.pilote.as_deref().unwrap_or(&inconnu)),
                ],
            )
        };
        lignes.push(ligne(
            "diagnostic.carte.libelle",
            cartes.get(rang_rapide).map(valeur_carte),
            &inconnu,
        ));
        for (_, autre) in cartes.iter().enumerate().filter(|(rang, _)| *rang != rang_rapide) {
            lignes.push(ligne(
                "diagnostic.autre_carte.libelle",
                Some(valeur_carte(autre)),
                &inconnu,
            ));
        }

        let memoire = self.memoire.map(|m| {
            texte_avec(
                "diagnostic.memoire.valeur",
                &[("total_go", &go(m.totale)), ("libre_go", &go(m.libre))],
            )
        });
        lignes.push(ligne("diagnostic.memoire.libelle", memoire, &inconnu));

        let disques = self.disques.as_ref().filter(|d| !d.is_empty()).map(|d| {
            d.iter()
                .map(valeur_disque)
                .collect::<Vec<_>>()
                .join(&texte("diagnostic.disques.separateur"))
        });
        lignes.push(ligne("diagnostic.disques.libelle", disques, &inconnu));

        let echange = self.echange.map(|e| match e {
            Echange::GereParWindows => texte("diagnostic.echange.gere"),
            Echange::TailleFixe { max_mo, fichiers } if fichiers > 1 => texte_avec(
                "diagnostic.echange.fixe_total",
                &[
                    ("taille_mo", &nombre_fr(max_mo as f64, 0)),
                    ("fichiers", &fichiers.to_string()),
                ],
            ),
            Echange::TailleFixe { max_mo, .. } => texte_avec(
                "diagnostic.echange.fixe",
                &[("taille_mo", &nombre_fr(max_mo as f64, 0))],
            ),
            Echange::Desactive => texte("diagnostic.echange.aucun"),
        });
        lignes.push(ligne("diagnostic.echange.libelle", echange, &inconnu));

        let hags = self.hags.map(|h| match h {
            Hags::Activee => texte("diagnostic.hags.activee"),
            Hags::Desactivee => texte("diagnostic.hags.desactivee"),
            Hags::NonReglee => texte("diagnostic.hags.non_reglee"),
        });
        lignes.push(ligne("diagnostic.hags.libelle", hags, &inconnu));

        if let Some(lecture) = self.gpu_prefere {
            let valeur = lecture.map(|g| match g {
                GpuPrefere::Windows => texte("diagnostic.gpu_prefere.windows"),
                GpuPrefere::Economie => texte("diagnostic.gpu_prefere.economie"),
                GpuPrefere::Performances => texte("diagnostic.gpu_prefere.performances"),
            });
            lignes.push(ligne("diagnostic.gpu_prefere.libelle", valeur, &inconnu));
        }

        let alimentation = self.alimentation.map(|a| match a {
            Alimentation::Secteur => texte("diagnostic.alimentation.secteur"),
            Alimentation::Batterie { pourcent } => {
                let pourcent = pourcent.map_or_else(|| inconnu.clone(), |p| p.to_string());
                texte_avec("diagnostic.alimentation.batterie", &[("pourcent", &pourcent)])
            }
        });
        lignes.push(ligne("diagnostic.alimentation.libelle", alimentation, &inconnu));

        let mode = self.mode_alimentation.map(|m| match m {
            ModeAlimentation::MeilleuresPerformances => texte("diagnostic.mode_alimentation.performances"),
            ModeAlimentation::Equilibre => texte("diagnostic.mode_alimentation.equilibre"),
            ModeAlimentation::EfficaciteEnergetique => texte("diagnostic.mode_alimentation.economie"),
            ModeAlimentation::DecideParLePlan => texte("diagnostic.mode_alimentation.par_plan"),
        });
        lignes.push(ligne("diagnostic.mode_alimentation.libelle", mode, &inconnu));
        lignes.push(ligne(
            "diagnostic.plan_alimentation.libelle",
            self.plan_alimentation.clone(),
            &inconnu,
        ));

        let liste = |sorte: SorteProcessus, cle_aucun: &str| {
            self.processus.as_ref().map(|tous| {
                let noms: Vec<String> = tous
                    .iter()
                    .filter(|p| p.sorte == sorte)
                    .map(|p| format!("{} ({})", p.exe, p.pid))
                    .collect();
                if noms.is_empty() {
                    texte(cle_aucun)
                } else {
                    noms.join(", ")
                }
            })
        };
        lignes.push(ligne(
            "diagnostic.surimpressions.libelle",
            liste(SorteProcessus::Surimpression, "commun.aucune"),
            &inconnu,
        ));
        lignes.push(ligne(
            "diagnostic.remappeurs.libelle",
            liste(SorteProcessus::Remappeur, "commun.aucun"),
            &inconnu,
        ));

        let ecran = self.ecran.map(|e| {
            let frequence = e.frequence_hz.map_or_else(|| inconnu.clone(), |f| f.to_string());
            texte_avec(
                "diagnostic.ecran.valeur",
                &[
                    ("taille_sortie", &format!("{}x{}", e.largeur, e.hauteur)),
                    ("valeur", &frequence),
                ],
            )
        });
        lignes.push(ligne("diagnostic.ecran.libelle", ecran, &inconnu));

        let windows = self
            .windows
            .as_ref()
            .map(|v| texte_avec("diagnostic.windows.valeur", &[("version", v)]));
        lignes.push(ligne("diagnostic.windows.libelle", windows, &inconnu));

        let jlvi = self.eleve.map(|eleve| {
            if eleve {
                texte("diagnostic.jlvi.administrateur")
            } else {
                texte("diagnostic.jlvi.normal")
            }
        });
        lignes.push(ligne("diagnostic.jlvi.libelle", jlvi, &inconnu));

        lignes
    }
}

fn ligne(cle_libelle: &str, valeur: Option<String>, inconnu: &str) -> Ligne {
    Ligne {
        libelle: texte(cle_libelle),
        connue: valeur.is_some(),
        valeur: valeur.unwrap_or_else(|| inconnu.to_owned()),
    }
}

fn valeur_disque(disque: &Disque) -> String {
    let libre = go(disque.libre);
    if disque.usages.is_empty() {
        return texte_avec(
            "diagnostic.disques.libre",
            &[("disque", &disque.racine), ("libre_go", &libre)],
        );
    }
    let usages: Vec<String> = disque
        .usages
        .iter()
        .map(|u| match u {
            UsageDisque::Cache => texte("diagnostic.disques.usage_cache"),
            UsageDisque::Donnees => texte("diagnostic.disques.usage_donnees"),
            UsageDisque::Jeu => texte("diagnostic.disques.usage_jeu"),
        })
        .collect();
    texte_avec(
        "diagnostic.disques.valeur",
        &[
            ("disque", &disque.racine),
            ("libre_go", &libre),
            ("usage", &usages.join(", ")),
        ],
    )
}

/// Octets en Go avec une décimale, sans « ,0 » final : « 8 », « 15,7 », « 1 024,5 ».
fn go(octets: u64) -> String {
    nombre_fr(octets as f64 / OCTETS_PAR_GO, 1)
}

/// Nombre positif mis en forme dans la langue des textes (« 1 024,5 » ou « 1,024.5 »), décimales nulles retirées.
pub(crate) fn nombre_fr(valeur: f64, decimales: usize) -> String {
    let brut = format!("{:.*}", decimales, valeur.max(0.0));
    let machine = match brut.split_once('.') {
        Some((entier, fraction)) if fraction.bytes().all(|chiffre| chiffre == b'0') => entier,
        _ => brut.as_str(),
    };
    crate::nombres::nombre(machine)
}

// ---------------------------------------------------------------------------------------------------------------
// Analyses pures (testées sans le système)
// ---------------------------------------------------------------------------------------------------------------

/// Version du pilote à partir de la version du pilote en mode utilisateur `a.b.c.d` rendue par DXGI.
fn version_pilote(fabricant: u32, umd: u64) -> String {
    if fabricant == FABRICANT_NVIDIA {
        return version_nvidia(umd);
    }
    format!(
        "{}.{}.{}.{}",
        umd >> 48,
        (umd >> 32) & 0xffff,
        (umd >> 16) & 0xffff,
        umd & 0xffff
    )
}

/// Repris de vodka (`nvidia_version`) : le dernier chiffre de `c` et les quatre de `d` (32.0.15.8157 → 581.57).
fn version_nvidia(umd: u64) -> String {
    let c = ((umd >> 16) & 0xffff) as u32;
    let d = (umd & 0xffff) as u32;
    let joint = (c % 10) * 10_000 + d;
    format!("{}.{:02}", joint / 100, joint % 100)
}

/// Marque la carte rapide : celle que Windows met en tête pour les hautes performances (`rang_prefere`), sinon
/// celle qui a le plus de mémoire vidéo dédiée.
fn marquer_rapide(cartes: &mut [Adaptateur], rang_prefere: Option<usize>) {
    let rang = rang_prefere.filter(|&r| r < cartes.len()).or_else(|| {
        cartes
            .iter()
            .enumerate()
            .max_by_key(|(_, a)| a.memoire_dediee)
            .map(|(r, _)| r)
    });
    for (r, carte) in cartes.iter_mut().enumerate() {
        carte.rapide = Some(r) == rang;
    }
}

/// Repris de vodka 0.6.3 et adapté (`pcsetup.rs`) : entrées de la valeur du fichier d'échange (« C:\x.sys 4096
/// 8192 »). Une entrée qui commence par « ? » (tous les disques) ou sans taille non nulle est gérée par Windows ;
/// aucune entrée : désactivé. Sinon, les tailles maximales des fichiers **distincts** (chemin comparé sans la casse ni
/// le préfixe `\??\`) s'additionnent : Windows utilise tous les fichiers d'échange à la fois.
fn analyser_echange(entrees: &[String]) -> Echange {
    let entrees: Vec<&str> = entrees.iter().map(|e| e.trim()).filter(|e| !e.is_empty()).collect();
    if entrees.is_empty() {
        return Echange::Desactive;
    }
    let mut fichiers: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for entree in entrees {
        let Some((chemin, maximum)) = fichier_d_echange_fixe(entree) else {
            return Echange::GereParWindows;
        };
        let limite = fichiers.entry(chemin.to_lowercase()).or_insert(0);
        *limite = (*limite).max(maximum);
    }
    Echange::TailleFixe {
        max_mo: fichiers
            .values()
            .fold(0, |total, &maximum| total.saturating_add(maximum)),
        fichiers: fichiers.len(),
    }
}

/// Port de vodka 0.6.3 (`pcsetup.rs`) : chemin et taille maximale (Mo) d'une entrée de taille fixe, ou `None`
/// pour une entrée gérée par Windows. Les tailles se lisent par la droite : un chemin avec des espaces reste entier.
fn fichier_d_echange_fixe(entree: &str) -> Option<(&str, u64)> {
    let entree = entree.trim_start_matches(r"\??\");
    if entree.starts_with('?') {
        return None;
    }
    let (debut, maximum) = entree.rsplit_once(char::is_whitespace)?;
    let maximum = maximum.parse::<u64>().ok()?;
    let debut = debut.trim_end();
    let (chemin, initiale) = debut
        .rsplit_once(char::is_whitespace)
        .and_then(|(chemin, taille)| taille.parse::<u64>().ok().map(|initiale| (chemin.trim_end(), initiale)))
        .unwrap_or((debut, 0));
    (initiale != 0 || maximum != 0).then_some((chemin, maximum))
}

/// Valeur de préférence graphique d'un exe : des paires `cle=valeur;`, dont la préférence de GPU 0, 1 ou 2.
fn analyser_gpu_prefere(donnee: &str) -> Option<GpuPrefere> {
    for paire in donnee.split(';') {
        let Some((cle, valeur)) = paire.split_once('=') else {
            continue;
        };
        if cle.trim().eq_ignore_ascii_case("GpuPreference") {
            return match valeur.trim() {
                "0" => Some(GpuPrefere::Windows),
                "1" => Some(GpuPrefere::Economie),
                "2" => Some(GpuPrefere::Performances),
                _ => None,
            };
        }
    }
    Some(GpuPrefere::Windows)
}

/// Lecture de la valeur HAGS : 2 activée, 1 désactivée, absente non réglée ; autre valeur ou erreur : inconnu.
fn hags_depuis(lecture: Result<u32, u32>) -> Option<Hags> {
    match lecture {
        Ok(2) => Some(Hags::Activee),
        Ok(1) => Some(Hags::Desactivee),
        Err(ERREUR_ABSENTE) => Some(Hags::NonReglee),
        _ => None,
    }
}

/// `GetSystemPowerStatus` : secteur 1 ou 0 (255 inconnu), pourcentage de 0 à 100 (255 inconnu).
fn alimentation_depuis(secteur: u8, pourcent: u8) -> Option<Alimentation> {
    match secteur {
        1 => Some(Alimentation::Secteur),
        0 => Some(Alimentation::Batterie {
            pourcent: (pourcent <= 100).then_some(pourcent),
        }),
        _ => None,
    }
}

/// GUID du mode de gestion « Utilisation normale » : le seul où Windows offre le curseur du mode d'alimentation.
const PLAN_UTILISATION_NORMALE: u128 = 0x381b4222_f694_41f0_9685_ff5bb260df2e;

/// Mode d'alimentation d'après le mode de gestion actif (`plan`) et la surcouche que Windows lui applique.
fn mode_depuis(plan: u128, surcouche: Option<u128>) -> Option<ModeAlimentation> {
    if plan != PLAN_UTILISATION_NORMALE {
        return Some(ModeAlimentation::DecideParLePlan);
    }
    surcouche.and_then(mode_depuis_guid)
}

/// Mode d'alimentation d'après le GUID de surcouche du curseur.
fn mode_depuis_guid(guid: u128) -> Option<ModeAlimentation> {
    match guid {
        0 | 0x3af9b8d9_7c97_431d_ad78_34a8bfea439f => Some(ModeAlimentation::Equilibre),
        0xded574b5_45a0_4f42_8737_46345c09c238 => Some(ModeAlimentation::MeilleuresPerformances),
        0x961cc777_2547_4f9d_8174_7d86181b8a7a => Some(ModeAlimentation::EfficaciteEnergetique),
        _ => None,
    }
}

/// « 11 23H2 (22631.4602) » : Windows 11 à partir de la version 22000.
fn format_version_windows(version: &str, affichee: Option<&str>, revision: Option<u32>) -> Option<String> {
    let numero: u32 = version.trim().parse().ok()?;
    let majeure = if numero >= 22_000 { "11" } else { "10" };
    let complete = match revision {
        Some(r) => format!("{numero}.{r}"),
        None => numero.to_string(),
    };
    Some(match affichee.map(str::trim).filter(|a| !a.is_empty()) {
        Some(a) => format!("{majeure} {a} ({complete})"),
        None => format!("{majeure} ({complete})"),
    })
}

/// Repris de vodka (`REMAPPERS`), complété : remappeurs de manette.
const REMAPPEURS: &[(&str, &str)] = &[
    ("ds4windows.exe", "DS4Windows"),
    ("dsx.exe", "DSX"),
    ("rewasd.exe", "reWASD"),
    ("rewasdengine.exe", "reWASD"),
    ("x360ce.exe", "x360ce"),
    ("joytokey.exe", "JoyToKey"),
    ("antimicrox.exe", "AntiMicroX"),
    ("inputmapper.exe", "InputMapper"),
];

/// Repris de vodka (`OVERLAYS`), complété : surimpressions qui s'accrochent à l'image du jeu.
const SURIMPRESSIONS: &[(&str, &str)] = &[
    ("rtss.exe", "RivaTuner Statistics Server"),
    ("msiafterburner.exe", "MSI Afterburner"),
    ("nvidia overlay.exe", "surimpression NVIDIA"),
    ("gamebar.exe", "Xbox Game Bar"),
    ("gameoverlayui.exe", "surimpression Steam"),
    ("gameoverlayui64.exe", "surimpression Steam"),
    ("overwolf.exe", "Overwolf"),
    ("medal.exe", "Medal"),
    ("losslessscaling.exe", "Lossless Scaling"),
];

fn processus_connu(exe: &str) -> Option<(&'static str, SorteProcessus)> {
    let exe = exe.to_lowercase();
    let chercher = |liste: &[(&str, &'static str)]| liste.iter().find(|(nom, _)| *nom == exe).map(|(_, l)| *l);
    chercher(SURIMPRESSIONS)
        .map(|l| (l, SorteProcessus::Surimpression))
        .or_else(|| chercher(REMAPPEURS).map(|l| (l, SorteProcessus::Remappeur)))
}

// ---------------------------------------------------------------------------------------------------------------
// Tas de shaders NVIDIA, relu dans le dernier journal de partie d'un profil
// ---------------------------------------------------------------------------------------------------------------

/// Ce qu'une couche a dit du tas de shaders NVIDIA au démarrage d'une partie. Le pilote range ce réglage par nom
/// d'exe : la ligne vaut pour l'exe qui a écrit le journal, celui du paquet. JLVI le relit seulement, sans jamais
/// le régler ni lire le profil du pilote lui-même (S3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TasShaders {
    /// Réglé dans le profil du pilote : « NVIDIA driver profile: the shader heap setting is set » (couche JLVI), ou
    /// « shader heap: N MiB, from the driver profile » (larp), avec la taille.
    Regle { taille_mo: Option<u64> },
    /// Écrit par la couche pendant la partie : sûr à partir de la partie suivante.
    Ecrit,
    /// Non réglé : l'écrire demande les droits d'administrateur, ou a échoué.
    NonRegle { administrateur: bool },
    /// Taille par défaut du pilote : « shader heap: 512 MiB, the driver's default » (larp), ou le conseil du pack
    /// Frame Pacing Lab (« Le tas de shaders NVIDIA est à 512 Mio par défaut »).
    ParDefaut { taille_mo: u64 },
}

impl TasShaders {
    /// Le tas n'est pas réglé pour cet exe : une marche à suivre peut être montrée.
    pub fn a_regler(self) -> bool {
        matches!(self, TasShaders::NonRegle { .. } | TasShaders::ParDefaut { .. })
    }

    fn texte(self) -> String {
        match self {
            TasShaders::Regle { taille_mo: Some(mo) } => texte_avec(
                "diagnostic.tas_shaders.regle",
                &[("taille_mo", &nombre_fr(mo as f64, 0))],
            ),
            TasShaders::Regle { taille_mo: None } => texte("diagnostic.tas_shaders.regle_profil"),
            TasShaders::Ecrit => texte("diagnostic.tas_shaders.ecrit"),
            TasShaders::NonRegle { administrateur: true } => texte("diagnostic.tas_shaders.non_regle_administrateur"),
            TasShaders::NonRegle { administrateur: false } => texte("diagnostic.tas_shaders.non_regle"),
            TasShaders::ParDefaut { taille_mo } => texte_avec(
                "diagnostic.tas_shaders.par_defaut",
                &[("taille_mo", &nombre_fr(taille_mo as f64, 0))],
            ),
        }
    }
}

/// Ce que dit une ligne de journal du tas de shaders NVIDIA, ou `None`. Les codes de couleur du terminal sont
/// ignorés ; la ligne est une donnée (S12), seulement reconnue.
pub fn tas_shaders_de_la_ligne(ligne: &str) -> Option<TasShaders> {
    let ligne = sans_couleurs(ligne).to_lowercase();
    if let Some(position) = ligne.find("nvidia driver profile:") {
        let reste = &ligne[position..];
        return if reste.contains("needs administrator rights") {
            Some(TasShaders::NonRegle { administrateur: true })
        } else if reste.contains("could not be written") {
            Some(TasShaders::NonRegle { administrateur: false })
        } else if reste.contains("was written") {
            Some(TasShaders::Ecrit)
        } else if reste.contains("setting is set") {
            Some(TasShaders::Regle { taille_mo: None })
        } else {
            None
        };
    }
    if let Some(position) = ligne.find("shader heap: ") {
        let reste = &ligne[position + "shader heap: ".len()..];
        let taille_mo = premier_nombre(reste);
        return if reste.contains("from the driver profile") {
            Some(TasShaders::Regle { taille_mo })
        } else if reste.contains("the driver's default") {
            taille_mo.map(|taille_mo| TasShaders::ParDefaut { taille_mo })
        } else {
            None
        };
    }
    let debut = "tas de shaders nvidia est à ";
    let position = ligne.find(debut)?;
    let reste = &ligne[position + debut.len()..];
    if !reste.contains("par défaut") {
        return None;
    }
    premier_nombre(reste).map(|taille_mo| TasShaders::ParDefaut { taille_mo })
}

/// La ligne sans ses séquences de couleur du terminal (`ESC [ … m`).
fn sans_couleurs(ligne: &str) -> String {
    let mut sortie = String::with_capacity(ligne.len());
    let mut caracteres = ligne.chars();
    while let Some(c) = caracteres.next() {
        if c == '\u{1b}' {
            for suite in caracteres.by_ref() {
                if suite.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        sortie.push(c);
    }
    sortie
}

/// Nombre entier au début du texte, espaces de tête ignorés.
fn premier_nombre(texte: &str) -> Option<u64> {
    let chiffres: String = texte.trim_start().chars().take_while(char::is_ascii_digit).collect();
    chiffres.parse().ok()
}

/// Ce que le dernier journal de partie d'un profil dit du tas de shaders NVIDIA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LectureTasShaders {
    /// Aucun journal de partie pour ce profil.
    AucunJournal,
    /// Le dernier journal (son nom) n'en dit rien.
    Absent { journal: String },
    /// Le dernier journal (son nom) en parle, à cette ligne (la dernière qui en parle).
    Lu {
        journal: String,
        ligne: u64,
        etat: TasShaders,
    },
    /// Le dossier des journaux ou le journal ne se lit pas.
    Illisible { detail: String },
}

impl LectureTasShaders {
    /// Le tas n'est pas réglé d'après le dernier journal.
    pub fn a_regler(&self) -> bool {
        matches!(self, LectureTasShaders::Lu { etat, .. } if etat.a_regler())
    }

    /// Ligne « Tas de shaders NVIDIA » du diagnostic, pour `exe`, le nom de fichier de l'exe du paquet.
    pub fn ligne(&self, exe: &str) -> Ligne {
        let (valeur, connue) = match self {
            LectureTasShaders::AucunJournal => (texte("diagnostic.tas_shaders.aucun_journal"), false),
            LectureTasShaders::Absent { journal } => (
                texte_avec("diagnostic.tas_shaders.absent", &[("journal", journal)]),
                false,
            ),
            LectureTasShaders::Lu { journal, etat, .. } => (
                texte_avec(
                    "diagnostic.tas_shaders.valeur",
                    &[("valeur", &etat.texte()), ("exe", exe), ("journal", journal)],
                ),
                true,
            ),
            LectureTasShaders::Illisible { detail } => {
                (texte_avec("diagnostic.valeur_illisible", &[("detail", detail)]), false)
            }
        };
        Ligne {
            libelle: texte("diagnostic.tas_shaders.libelle"),
            valeur,
            connue,
        }
    }
}

/// Ce que le dernier journal de partie du profil (préfixe `prefixe`, dans `dossier_journaux`) dit du tas de shaders
/// NVIDIA. Le dernier journal est choisi par l'heure et le rang de son nom, jamais par la date du fichier. Lecture
/// seule ; les lignes écrites par JLVI (`[jlvi…`) sont ignorées.
pub fn lire_tas_shaders(dossier_journaux: &Path, prefixe: &str) -> LectureTasShaders {
    let illisible = |chemin: &Path, erreur: io::Error| LectureTasShaders::Illisible {
        detail: format!("{} ({erreur})", chemin.display()),
    };
    let journal = match dernier_journal_du_profil(dossier_journaux, prefixe) {
        Ok(Some(journal)) => journal,
        Ok(None) => return LectureTasShaders::AucunJournal,
        Err(erreur) => return illisible(dossier_journaux, erreur),
    };
    let nom = journal
        .file_name()
        .map(|nom| nom.to_string_lossy().into_owned())
        .unwrap_or_default();
    match tas_shaders_du_journal(&journal) {
        Ok(Some((ligne, etat))) => LectureTasShaders::Lu {
            journal: nom,
            ligne,
            etat,
        },
        Ok(None) => LectureTasShaders::Absent { journal: nom },
        Err(erreur) => illisible(&journal, erreur),
    }
}

/// Dernière ligne du journal qui parle du tas de shaders, avec son numéro (à partir de 1).
fn tas_shaders_du_journal(journal: &Path) -> io::Result<Option<(u64, TasShaders)>> {
    let mut lecteur = BufReader::new(File::open(journal)?);
    let mut octets = Vec::new();
    let mut numero = 0u64;
    let mut trouve = None;
    loop {
        octets.clear();
        if lecteur.read_until(b'\n', &mut octets)? == 0 {
            return Ok(trouve);
        }
        numero += 1;
        let ligne = String::from_utf8_lossy(&octets);
        if ligne.starts_with("[jlvi") {
            continue;
        }
        if let Some(etat) = tas_shaders_de_la_ligne(&ligne) {
            trouve = Some((numero, etat));
        }
    }
}

/// Le journal de partie le plus récent du profil, d'après l'heure et le rang de son nom. Un dossier absent n'en
/// contient aucun.
fn dernier_journal_du_profil(dossier: &Path, prefixe: &str) -> io::Result<Option<PathBuf>> {
    // Le profil tel que les noms de journaux l'écrivent (caractères interdits remplacés).
    let Some(profil) = journal::nom_journal_partie(prefixe, journal::Horodatage::maintenant(), 1)
        .ok()
        .and_then(|nom| journal::lire_nom_journal_partie(&nom))
        .map(|nom| nom.profil)
    else {
        return Ok(None);
    };
    let entrees = match fs::read_dir(dossier) {
        Ok(entrees) => entrees,
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(erreur) => return Err(erreur),
    };
    let mut dernier: Option<(PathBuf, journal::NomJournalPartie)> = None;
    for entree in entrees {
        let entree = entree?;
        if !entree.file_type()?.is_file() {
            continue;
        }
        let Some(lu) = entree
            .file_name()
            .to_str()
            .and_then(journal::lire_nom_journal_partie)
            .filter(|lu| lu.profil == profil)
        else {
            continue;
        };
        let plus_recent = dernier
            .as_ref()
            .is_none_or(|(_, d)| (d.horodatage, d.rang) < (lu.horodatage, lu.rang));
        if plus_recent {
            dernier = Some((entree.path(), lu));
        }
    }
    Ok(dernier.map(|(chemin, _)| chemin))
}

// ---------------------------------------------------------------------------------------------------------------
// Appels à Windows, en lecture seule
// ---------------------------------------------------------------------------------------------------------------

#[cfg(windows)]
mod systeme {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{NonNull, null, null_mut};

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumePathNameW,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::Registry as registre;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::core::GUID;

    use super::{
        Adaptateur, Alimentation, Disque, Echange, Ecran, GpuPrefere, Hags, Memoire, ModeAlimentation, ProcessusGenant,
    };
    use crate::dll::{self, FonctionBrute};

    // ----- Registre : RegGetValueW seulement, qui ouvre la clé en lecture -----------------------------------------

    /// Ruche de la machine, lue seulement.
    const RUCHE_MACHINE: HKEY = registre::HKEY_LOCAL_MACHINE; // jlvi-securite: lecture seule
    const CLE_GRAPHIQUE: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
    const VALEUR_HAGS: &str = "HwSchMode"; // jlvi-securite: lecture seule
    const CLE_MEMOIRE: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
    const VALEUR_ECHANGE: &str = "PagingFiles"; // jlvi-securite: lecture seule
    const CLE_GPU: &str = r"Software\Microsoft\DirectX\UserGpuPreferences"; // jlvi-securite: lecture seule
    const CLE_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

    fn large(texte: &str) -> Vec<u16> {
        texte.encode_utf16().chain(Some(0)).collect()
    }

    fn large_chemin(chemin: &Path) -> Vec<u16> {
        chemin.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    fn jusqu_au_nul(tampon: &[u16]) -> String {
        let fin = tampon.iter().position(|&c| c == 0).unwrap_or(tampon.len());
        String::from_utf16_lossy(&tampon[..fin])
    }

    /// Lit un DWORD. L'erreur est le code Win32 (`ERROR_FILE_NOT_FOUND` si la clé ou la valeur manque).
    pub(super) fn lire_dword(racine: HKEY, cle: &str, valeur: &str) -> Result<u32, u32> {
        let (cle, valeur) = (large(cle), large(valeur));
        let mut donnee: u32 = 0;
        let mut taille = size_of::<u32>() as u32;
        // SAFETY: chaînes terminées par un nul ; `donnee` et `taille` vivent pendant l'appel, et `taille` donne la
        // place de `donnee`.
        let code = unsafe {
            RegGetValueW(
                racine,
                cle.as_ptr(),
                valeur.as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&raw mut donnee).cast(),
                &mut taille,
            )
        };
        if code == ERROR_SUCCESS { Ok(donnee) } else { Err(code) }
    }

    /// Lit une valeur texte (`RRF_RT_REG_SZ` ou `RRF_RT_REG_MULTI_SZ`) en UTF-16, nuls compris.
    fn lire_utf16(racine: HKEY, cle: &str, valeur: &[u16], type_attendu: REG_ROUTINE_FLAGS) -> Result<Vec<u16>, u32> {
        let cle = large(cle);
        let mut octets: u32 = 0;
        // SAFETY: chaînes terminées par un nul ; sans tampon, RegGetValueW donne seulement la taille dans `octets`.
        let code = unsafe {
            RegGetValueW(
                racine,
                cle.as_ptr(),
                valeur.as_ptr(),
                type_attendu,
                null_mut(),
                null_mut(),
                &mut octets,
            )
        };
        if code != ERROR_SUCCESS {
            return Err(code);
        }
        // La valeur peut grandir entre deux appels : trois essais au plus.
        for _ in 0..3 {
            let mut tampon = vec![0u16; (octets as usize).div_ceil(2) + 1];
            let mut place = u32::try_from(tampon.len() * 2).map_err(|_| ERROR_MORE_DATA)?;
            // SAFETY: `tampon` a `place` octets et vit pendant l'appel ; chaînes terminées par un nul.
            let code = unsafe {
                RegGetValueW(
                    racine,
                    cle.as_ptr(),
                    valeur.as_ptr(),
                    type_attendu,
                    null_mut(),
                    tampon.as_mut_ptr().cast(),
                    &mut place,
                )
            };
            match code {
                ERROR_SUCCESS => {
                    tampon.truncate((place as usize / 2).min(tampon.len()));
                    return Ok(tampon);
                }
                ERROR_MORE_DATA => octets = place,
                autre => return Err(autre),
            }
        }
        Err(ERROR_MORE_DATA)
    }

    pub(super) fn lire_texte(racine: HKEY, cle: &str, valeur: &str) -> Result<String, u32> {
        lire_utf16(racine, cle, &large(valeur), RRF_RT_REG_SZ).map(|t| jusqu_au_nul(&t))
    }

    pub(super) fn hags() -> Option<Hags> {
        super::hags_depuis(lire_dword(RUCHE_MACHINE, CLE_GRAPHIQUE, VALEUR_HAGS))
    }

    pub(super) fn echange() -> Option<Echange> {
        let brut = lire_utf16(RUCHE_MACHINE, CLE_MEMOIRE, &large(VALEUR_ECHANGE), RRF_RT_REG_MULTI_SZ).ok()?;
        let entrees: Vec<String> = brut
            .split(|&c| c == 0)
            .filter(|e| !e.is_empty())
            .map(String::from_utf16_lossy)
            .collect();
        Some(super::analyser_echange(&entrees))
    }

    pub(super) fn gpu_prefere(exe: &Path) -> Option<GpuPrefere> {
        match lire_utf16(HKEY_CURRENT_USER, CLE_GPU, &large_chemin(exe), RRF_RT_REG_SZ) {
            Ok(donnee) => super::analyser_gpu_prefere(&jusqu_au_nul(&donnee)),
            Err(ERROR_FILE_NOT_FOUND) => Some(GpuPrefere::Windows),
            Err(_) => None,
        }
    }

    pub(super) fn version_windows() -> Option<String> {
        let version = lire_texte(RUCHE_MACHINE, CLE_VERSION, "CurrentBuildNumber").ok()?;
        let affichee = lire_texte(RUCHE_MACHINE, CLE_VERSION, "DisplayVersion")
            .or_else(|_| lire_texte(RUCHE_MACHINE, CLE_VERSION, "ReleaseId"))
            .ok();
        let revision = lire_dword(RUCHE_MACHINE, CLE_VERSION, "UBR").ok();
        super::format_version_windows(&version, affichee.as_deref(), revision)
    }

    // ----- Mémoire, disques ------------------------------------------------------------------------------------

    pub(super) fn memoire() -> Option<Memoire> {
        let mut etat = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `etat` porte sa taille dans `dwLength`, comme l'API le demande, et vit pendant l'appel.
        let lu = unsafe { GlobalMemoryStatusEx(&mut etat) } != 0;
        lu.then_some(Memoire {
            totale: etat.ullTotalPhys,
            libre: etat.ullAvailPhys,
        })
    }

    /// `DRIVE_FIXED` de `GetDriveTypeW`.
    const DISQUE_FIXE: u32 = 3;

    pub(super) fn disques_fixes() -> Option<Vec<Disque>> {
        // SAFETY: fonction sans argument.
        let masque = unsafe { GetLogicalDrives() };
        if masque == 0 {
            return None;
        }
        let mut liste = Vec::new();
        for (rang, lettre) in ('A'..='Z').enumerate() {
            if masque & (1 << rang) == 0 {
                continue;
            }
            let racine = format!("{lettre}:\\");
            let racine_large = large(&racine);
            // SAFETY: chaîne terminée par un nul.
            if unsafe { GetDriveTypeW(racine_large.as_ptr()) } != DISQUE_FIXE {
                continue;
            }
            if let Some((libre, total)) = place(&racine) {
                liste.push(Disque {
                    racine: format!("{lettre}:"),
                    libre,
                    total,
                    usages: Vec::new(),
                });
            }
        }
        Some(liste)
    }

    /// Place libre pour l'utilisateur et taille du volume de `racine` (« C:\ »), en octets.
    pub(super) fn place(racine: &str) -> Option<(u64, u64)> {
        let racine = large(racine);
        let (mut libre, mut total) = (0u64, 0u64);
        // SAFETY: chaîne terminée par un nul ; sorties valides pendant l'appel ; le dernier total n'est pas demandé.
        let lu = unsafe { GetDiskFreeSpaceExW(racine.as_ptr(), &mut libre, &mut total, null_mut()) } != 0;
        lu.then_some((libre, total))
    }

    /// Racine du volume qui contient `chemin` (« C:\ »), même si le dossier n'existe pas encore.
    pub(super) fn racine_du_volume(chemin: &Path) -> Option<String> {
        let chemin = large_chemin(chemin);
        let mut tampon = [0u16; 1024];
        // SAFETY: chaîne terminée par un nul ; `tampon` a la longueur passée, en caractères.
        let lu = unsafe { GetVolumePathNameW(chemin.as_ptr(), tampon.as_mut_ptr(), tampon.len() as u32) } != 0;
        lu.then(|| jusqu_au_nul(&tampon)).filter(|r| !r.is_empty())
    }

    // ----- Alimentation ----------------------------------------------------------------------------------------

    pub(super) fn alimentation() -> Option<Alimentation> {
        let mut etat = SYSTEM_POWER_STATUS::default();
        // SAFETY: `etat` est une sortie valide pendant l'appel.
        if unsafe { GetSystemPowerStatus(&mut etat) } == 0 {
            return None;
        }
        super::alimentation_depuis(etat.ACLineStatus, etat.BatteryLifePercent)
    }

    fn guid_en_u128(guid: &GUID) -> u128 {
        (u128::from(guid.data1) << 96)
            | (u128::from(guid.data2) << 80)
            | (u128::from(guid.data3) << 64)
            | u128::from(u64::from_be_bytes(guid.data4))
    }

    // powrprof.dll n'est pas une KnownDLL : elle n'est jamais importée par l'exe (le chargeur la chercherait d'abord à
    // côté de lui), mais chargée au premier besoin depuis System32 seulement (crate::dll, revue de sécurité I4).

    /// `DWORD PowerGetActiveScheme(HKEY, GUID**)`.
    type LirePlanActif = unsafe extern "system" fn(HKEY, *mut *mut GUID) -> u32;
    /// `DWORD PowerReadFriendlyName(HKEY, const GUID*, const GUID*, const GUID*, UCHAR*, DWORD*)`.
    type LireNomLisible =
        unsafe extern "system" fn(HKEY, *const GUID, *const GUID, *const GUID, *mut u8, *mut u32) -> u32;
    /// `DWORD PowerGetEffectiveOverlayScheme(GUID*)`, exportée par powrprof.dll depuis Windows 10 1709.
    type LireSurcouche = unsafe extern "system" fn(*mut GUID) -> u32;

    /// Appelle `lire` avec le GUID du mode de gestion de l'alimentation actif, puis rend sa mémoire à Windows.
    fn avec_plan_actif<T>(lire: impl FnOnce(&GUID) -> T) -> Option<T> {
        let brute = dll::fonction("powrprof.dll", c"PowerGetActiveScheme")?;
        // SAFETY: l'export porte la signature `LirePlanActif` ; seules les signatures diffèrent.
        let plan_actif = unsafe { std::mem::transmute::<FonctionBrute, LirePlanActif>(brute) };
        let mut guid: *mut GUID = null_mut();
        // SAFETY: première clé réservée, nulle comme la documentation le demande ; `guid` reçoit un tampon alloué
        // par Windows, rendu plus bas par LocalFree.
        if unsafe { plan_actif(null_mut(), &mut guid) } != ERROR_SUCCESS || guid.is_null() {
            return None;
        }
        // SAFETY: `guid` n'est pas nul et pointe sur le GUID alloué par PowerGetActiveScheme, vivant jusqu'à LocalFree.
        let resultat = lire(unsafe { &*guid });
        // SAFETY: `guid` vient de PowerGetActiveScheme, qui demande LocalFree ; il n'est plus utilisé ensuite.
        unsafe { LocalFree(guid.cast()) };
        Some(resultat)
    }

    pub(super) fn plan_alimentation() -> Option<String> {
        avec_plan_actif(nom_du_plan).flatten()
    }

    fn nom_du_plan(guid: &GUID) -> Option<String> {
        let brute = dll::fonction("powrprof.dll", c"PowerReadFriendlyName")?;
        // SAFETY: l'export porte la signature `LireNomLisible` ; seules les signatures diffèrent.
        let nom_lisible = unsafe { std::mem::transmute::<FonctionBrute, LireNomLisible>(brute) };
        let mut octets: u32 = 0;
        // SAFETY: `guid` est valide ; sans tampon, seule la taille est rendue dans `octets`.
        let code = unsafe { nom_lisible(null_mut(), guid, null(), null(), null_mut(), &mut octets) };
        if code != ERROR_SUCCESS || octets == 0 {
            return None;
        }
        let mut tampon = vec![0u16; (octets as usize).div_ceil(2) + 1];
        let mut place = u32::try_from(tampon.len() * 2).ok()?;
        // SAFETY: `tampon` a `place` octets et vit pendant l'appel ; `guid` est valide.
        let code = unsafe { nom_lisible(null_mut(), guid, null(), null(), tampon.as_mut_ptr().cast(), &mut place) };
        (code == ERROR_SUCCESS)
            .then(|| jusqu_au_nul(&tampon))
            .filter(|n| !n.trim().is_empty())
    }

    pub(super) fn mode_alimentation() -> Option<ModeAlimentation> {
        let plan = avec_plan_actif(guid_en_u128)?;
        super::mode_depuis(plan, lire_surcouche())
    }

    /// GUID de la surcouche que Windows applique au mode de gestion actif (curseur de Windows 11).
    fn lire_surcouche() -> Option<u128> {
        let brute = dll::fonction("powrprof.dll", c"PowerGetEffectiveOverlayScheme")?;
        // SAFETY: l'export porte la signature `LireSurcouche` ; seules les signatures diffèrent.
        let lire = unsafe { std::mem::transmute::<FonctionBrute, LireSurcouche>(brute) };
        let mut guid = GUID::default();
        // SAFETY: `guid` est une sortie valide pendant l'appel.
        let code = unsafe { lire(&mut guid) };
        (code == ERROR_SUCCESS).then(|| guid_en_u128(&guid))
    }

    // ----- Processus, écran, élévation -------------------------------------------------------------------------

    /// Poignée fermée à la fin.
    struct Poignee(HANDLE);

    impl Drop for Poignee {
        fn drop(&mut self) {
            // SAFETY: poignée ouverte par ce module, fermée une seule fois ici.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub(super) fn processus_genants() -> Option<Vec<ProcessusGenant>> {
        // SAFETY: drapeaux constants ; la poignée rendue est fermée par `Poignee`.
        let instantane = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if instantane == INVALID_HANDLE_VALUE || instantane.is_null() {
            return None;
        }
        let instantane = Poignee(instantane);
        let mut entree = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: poignée valide ; `entree` porte sa taille dans `dwSize`.
        let mut encore = unsafe { Process32FirstW(instantane.0, &mut entree) } != 0;
        if !encore {
            return None;
        }
        let mut trouves = Vec::new();
        while encore {
            let exe = jusqu_au_nul(&entree.szExeFile);
            if let Some((logiciel, sorte)) = super::processus_connu(&exe) {
                trouves.push(ProcessusGenant {
                    exe,
                    logiciel,
                    pid: entree.th32ProcessID,
                    sorte,
                });
            }
            // SAFETY: comme pour Process32FirstW.
            encore = unsafe { Process32NextW(instantane.0, &mut entree) } != 0;
        }
        Some(trouves)
    }

    pub(super) fn ecran() -> Option<Ecran> {
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: nom nul = écran principal ; `mode` porte sa taille dans `dmSize` et vit pendant l'appel.
        let lu = unsafe { EnumDisplaySettingsW(null(), ENUM_CURRENT_SETTINGS, &mut mode) } != 0;
        (lu && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0).then_some(Ecran {
            largeur: mode.dmPelsWidth,
            hauteur: mode.dmPelsHeight,
            frequence_hz: (mode.dmDisplayFrequency > 1).then_some(mode.dmDisplayFrequency),
        })
    }

    pub(super) fn est_eleve() -> Option<bool> {
        let mut jeton: HANDLE = null_mut();
        // SAFETY: pseudo-poignée du processus courant ; accès en lecture du jeton seulement ; fermé par `Poignee`.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut jeton) } == 0 {
            return None;
        }
        let jeton = Poignee(jeton);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut rendu = 0u32;
        // SAFETY: `elevation` est une sortie de la taille passée ; jeton ouvert avec TOKEN_QUERY.
        let lu = unsafe {
            GetTokenInformation(
                jeton.0,
                TokenElevation,
                (&raw mut elevation).cast(),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut rendu,
            )
        } != 0;
        lu.then_some(elevation.TokenIsElevated != 0)
    }

    // ----- Cartes graphiques par DXGI (interfaces COM déclarées à la main, windows-sys n'en a pas) --------------

    const IID_FABRIQUE1: GUID = GUID::from_u128(0x770aae78_f26f_4dba_a829_253c83d1b387);
    const IID_FABRIQUE6: GUID = GUID::from_u128(0xc1b6694f_ff09_44a9_b03c_77900a0a1d17);
    const IID_ADAPTATEUR1: GUID = GUID::from_u128(0x29038f61_3839_4626_91fd_086879011a05);
    /// IDXGIDevice : `CheckInterfaceSupport` rend avec lui la version du pilote en mode utilisateur.
    const IID_PERIPHERIQUE: GUID = GUID::from_u128(0x54ec77fa_1377_44e6_8c32_88fd5f44c84c);
    const PREFERENCE_HAUTES_PERFORMANCES: i32 = 2;
    const CARTE_LOGICIELLE: u32 = 2;
    /// Au plus seize cartes : la boucle s'arrête de toute façon à la première erreur.
    const CARTES_MAX: u32 = 16;

    /// `HRESULT CreateDXGIFactory1(REFIID, void**)`. dxgi.dll n'est pas une KnownDLL : jamais importée par l'exe (le
    /// chargeur la chercherait d'abord à côté de lui), elle est chargée au premier besoin depuis System32 seulement
    /// (crate::dll, revue de sécurité I4).
    type CreerFabrique = unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> i32;

    /// DXGI_ADAPTER_DESC1.
    #[repr(C)]
    struct DescriptionAdaptateur1 {
        description: [u16; 128],
        fabricant: u32,
        peripherique: u32,
        sous_systeme: u32,
        revision: u32,
        memoire_video_dediee: usize,
        _memoire_systeme_dediee: usize,
        _memoire_systeme_partagee: usize,
        luid_bas: u32,
        luid_haut: i32,
        drapeaux: u32,
    }

    /// IUnknown.
    #[repr(C)]
    struct TableInconnu {
        query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
        _add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
    }

    /// IDXGIFactory1 : IUnknown, 4 méthodes de IDXGIObject, 5 de IDXGIFactory, puis EnumAdapters1.
    #[repr(C)]
    struct TableFabrique1 {
        _inconnu: TableInconnu,
        _objet_et_fabrique: [usize; 9],
        enum_adapters1: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32,
    }

    /// IDXGIFactory6 : IUnknown, les emplacements 3 à 28 (IDXGIObject à IDXGIFactory5), puis
    /// EnumAdapterByGpuPreference à l'emplacement 29.
    #[repr(C)]
    struct TableFabrique6 {
        _inconnu: TableInconnu,
        _fabriques_1_a_5: [usize; 26],
        enum_adapter_by_gpu_preference:
            unsafe extern "system" fn(*mut c_void, u32, i32, *const GUID, *mut *mut c_void) -> i32,
    }

    /// IDXGIAdapter1 : IUnknown, 4 méthodes de IDXGIObject, EnumOutputs, GetDesc, CheckInterfaceSupport, GetDesc1.
    #[repr(C)]
    struct TableAdaptateur1 {
        _inconnu: TableInconnu,
        _objet_et_adaptateur: [usize; 6],
        check_interface_support: unsafe extern "system" fn(*mut c_void, *const GUID, *mut i64) -> i32,
        get_desc1: unsafe extern "system" fn(*mut c_void, *mut DescriptionAdaptateur1) -> i32,
    }

    /// Interface COM dont ce module détient une référence, rendue par `Release` à la fin.
    struct Com(NonNull<c_void>);

    impl Com {
        fn depuis(brut: *mut c_void) -> Option<Self> {
            NonNull::new(brut).map(Self)
        }

        fn brut(&self) -> *mut c_void {
            self.0.as_ptr()
        }

        /// Table des méthodes. Contrat : `T` est la table de l'interface réellement portée par ce pointeur.
        unsafe fn table<T>(&self) -> &T {
            // SAFETY: un pointeur d'interface COM pointe sur le pointeur de sa table ; `T` suit le contrat ci-dessus.
            unsafe { &**self.0.as_ptr().cast::<*const T>() }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: toute interface COM commence par IUnknown, et ce module détient une référence à rendre.
            unsafe { (self.table::<TableInconnu>().release)(self.brut()) };
        }
    }

    fn description(adaptateur: &Com) -> Option<DescriptionAdaptateur1> {
        // SAFETY: structure faite d'entiers seulement : zéro partout est une valeur valide.
        let mut desc: DescriptionAdaptateur1 = unsafe { std::mem::zeroed() };
        // SAFETY: `adaptateur` est un IDXGIAdapter1 ; `desc` est une sortie valide.
        let hr = unsafe { (adaptateur.table::<TableAdaptateur1>().get_desc1)(adaptateur.brut(), &mut desc) };
        (hr >= 0).then_some(desc)
    }

    fn version_umd(adaptateur: &Com) -> Option<u64> {
        let mut umd = 0i64;
        // SAFETY: `adaptateur` est un IDXGIAdapter1 ; IID et sortie valides. Même méthode que vodka et Chromium.
        let hr = unsafe {
            (adaptateur.table::<TableAdaptateur1>().check_interface_support)(
                adaptateur.brut(),
                &IID_PERIPHERIQUE,
                &mut umd,
            )
        };
        (hr >= 0).then_some(umd as u64)
    }

    fn luid_de(desc: &DescriptionAdaptateur1) -> i64 {
        (i64::from(desc.luid_haut) << 32) | i64::from(desc.luid_bas)
    }

    /// LUID de la première carte « hautes performances » selon Windows (IDXGIFactory6, Windows 10 1803 et plus).
    fn luid_hautes_performances(fabrique: &Com) -> Option<i64> {
        let mut brut = null_mut();
        // SAFETY: QueryInterface de IUnknown ; IID et sortie valides ; la référence rendue est gardée par `Com`.
        let hr =
            unsafe { (fabrique.table::<TableInconnu>().query_interface)(fabrique.brut(), &IID_FABRIQUE6, &mut brut) };
        if hr < 0 {
            return None;
        }
        let fabrique6 = Com::depuis(brut)?;
        let mut brut = null_mut();
        // SAFETY: `fabrique6` est un IDXGIFactory6 ; IID et sortie valides.
        let hr = unsafe {
            (fabrique6.table::<TableFabrique6>().enum_adapter_by_gpu_preference)(
                fabrique6.brut(),
                0,
                PREFERENCE_HAUTES_PERFORMANCES,
                &IID_ADAPTATEUR1,
                &mut brut,
            )
        };
        if hr < 0 {
            return None;
        }
        let adaptateur = Com::depuis(brut)?;
        description(&adaptateur).map(|d| luid_de(&d))
    }

    pub(super) fn adaptateurs() -> Option<Vec<Adaptateur>> {
        let brute = dll::fonction("dxgi.dll", c"CreateDXGIFactory1")?;
        // SAFETY: l'export porte la signature `CreerFabrique` ; seules les signatures diffèrent.
        let creer_fabrique = unsafe { std::mem::transmute::<FonctionBrute, CreerFabrique>(brute) };
        let mut brut = null_mut();
        // SAFETY: IID de IDXGIFactory1 et sortie valides ; la référence rendue est gardée par `Com`.
        if unsafe { creer_fabrique(&IID_FABRIQUE1, &mut brut) } < 0 {
            return None;
        }
        let fabrique = Com::depuis(brut)?;
        let luid_rapide = luid_hautes_performances(&fabrique);
        let mut cartes = Vec::new();
        let mut identites = Vec::new();
        let mut luids: Vec<(i64, usize)> = Vec::new();
        for rang in 0..CARTES_MAX {
            let mut brut = null_mut();
            // SAFETY: `fabrique` est un IDXGIFactory1 ; sortie valide ; DXGI_ERROR_NOT_FOUND après la dernière carte.
            let hr = unsafe { (fabrique.table::<TableFabrique1>().enum_adapters1)(fabrique.brut(), rang, &mut brut) };
            if hr < 0 {
                break;
            }
            let Some(adaptateur) = Com::depuis(brut) else {
                break;
            };
            let Some(desc) = description(&adaptateur) else {
                continue;
            };
            // Repris de vodka : ni carte logicielle, ni carte virtuelle sans mémoire vidéo (Parsec, bureau à
            // distance), qui ne sont pas un choix pour un jeu.
            if desc.drapeaux & CARTE_LOGICIELLE != 0 {
                continue;
            }
            if desc.memoire_video_dediee == 0 && !matches!(desc.fabricant, 0x10de | 0x1002 | 0x8086) {
                continue;
            }
            // DXGI peut montrer la même puce sous plusieurs LUID (la carte Intel d'un portable à deux cartes, vue ici
            // trois fois) : une seule ligne par identité PCI, chaque LUID menant à elle.
            let identite = (desc.fabricant, desc.peripherique, desc.sous_systeme, desc.revision);
            if let Some(rang_connu) = identites.iter().position(|&i| i == identite) {
                luids.push((luid_de(&desc), rang_connu));
                continue;
            }
            identites.push(identite);
            luids.push((luid_de(&desc), cartes.len()));
            cartes.push(Adaptateur {
                nom: jusqu_au_nul(&desc.description).trim().to_owned(),
                fabricant: desc.fabricant,
                memoire_dediee: desc.memoire_video_dediee as u64,
                pilote: version_umd(&adaptateur).map(|umd| super::version_pilote(desc.fabricant, umd)),
                rapide: false,
            });
        }
        let rang_prefere = luid_rapide.and_then(|l| luids.iter().find(|(x, _)| *x == l).map(|&(_, r)| r));
        super::marquer_rapide(&mut cartes, rang_prefere);
        Some(cartes)
    }
}

#[cfg(not(windows))]
mod systeme {
    //! Sous Linux : cartes graphiques lues dans `/sys/class/drm` (fabricant PCI, mémoire vidéo des pilotes amdgpu et
    //! radeon) et `/proc/driver/nvidia` (nom et version du pilote propriétaire), mémoire dans `/proc/meminfo`, place
    //! des disques par `statvfs`, montage d'un dossier dans `/proc/self/mountinfo`, nom du système dans
    //! `/etc/os-release` et refus de `root`. Les réglages propres à Windows (fichier d'échange, HAGS, GPU préféré,
    //! alimentation, écran) restent « inconnu ». Rien n'est écrit ni lancé.
    use std::fs;
    use std::path::Path;

    use super::{
        Adaptateur, Alimentation, Disque, Echange, Ecran, GpuPrefere, Hags, Memoire, ModeAlimentation, ProcessusGenant,
    };

    fn lire(chemin: impl AsRef<Path>) -> Option<String> {
        fs::read_to_string(chemin).ok().map(|t| t.trim().to_owned())
    }

    fn hexa(texte: &str) -> Option<u32> {
        u32::from_str_radix(texte.trim().trim_start_matches("0x"), 16).ok()
    }

    /// Nom et version du pilote NVIDIA propriétaire pour la carte d'adresse PCI `adresse` (`0000:01:00.0`).
    fn nvidia(adresse: &str) -> (Option<String>, Option<String>) {
        let modele = lire(format!("/proc/driver/nvidia/gpus/{adresse}/information")).and_then(|texte| {
            texte
                .lines()
                .find_map(|l| l.strip_prefix("Model:").map(|m| m.trim().to_owned()))
        });
        (modele, lire("/sys/module/nvidia/version"))
    }

    /// Nom lisible d'un fabricant PCI.
    fn nom_fabricant(fabricant: u32) -> &'static str {
        match fabricant {
            0x10DE => "NVIDIA",
            0x1002 => "AMD",
            0x8086 => "Intel",
            _ => "GPU",
        }
    }

    pub(super) fn adaptateurs() -> Option<Vec<Adaptateur>> {
        let mut cartes = Vec::new();
        let mut entrees: Vec<_> = fs::read_dir("/sys/class/drm").ok()?.flatten().collect();
        entrees.sort_by_key(|e| e.file_name());
        for entree in entrees {
            let nom = entree.file_name().to_string_lossy().into_owned();
            // card0, card1… seulement (pas card0-HDMI-A-1 ni renderD128).
            if !nom.strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|o| o.is_ascii_digit())) {
                continue;
            }
            let peripherique = entree.path().join("device");
            let Some(fabricant) = lire(peripherique.join("vendor")).and_then(|t| hexa(&t)) else {
                continue;
            };
            let modele = lire(peripherique.join("device")).and_then(|t| hexa(&t)).unwrap_or(0);
            let adresse = fs::canonicalize(&peripherique)
                .ok()
                .and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            let pilote = fs::read_link(peripherique.join("driver"))
                .ok()
                .and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned()));
            let (nom_nvidia, version_nvidia) = if fabricant == 0x10DE { nvidia(&adresse) } else { (None, None) };
            let nom = nom_nvidia.unwrap_or_else(|| {
                format!(
                    "{} {fabricant:04X}:{modele:04X}{}",
                    nom_fabricant(fabricant),
                    pilote.as_deref().map(|p| format!(" ({p})")).unwrap_or_default()
                )
            });
            let memoire_dediee = lire(peripherique.join("mem_info_vram_total"))
                .and_then(|t| t.parse().ok())
                .unwrap_or(0);
            cartes.push(Adaptateur {
                nom,
                fabricant,
                memoire_dediee,
                pilote: version_nvidia,
                rapide: false,
            });
        }
        // Carte rapide : celle qui a le plus de mémoire vidéo, à défaut la première qui n'est pas Intel.
        let rapide = cartes
            .iter()
            .enumerate()
            .max_by_key(|(rang, c)| (c.memoire_dediee, c.fabricant != 0x8086, std::cmp::Reverse(*rang)))
            .map(|(rang, _)| rang);
        if let Some(rang) = rapide {
            cartes[rang].rapide = true;
        }
        Some(cartes)
    }

    pub(super) fn memoire() -> Option<Memoire> {
        let texte = fs::read_to_string("/proc/meminfo").ok()?;
        let valeur = |cle: &str| -> Option<u64> {
            texte.lines().find_map(|l| {
                let reste = l.strip_prefix(cle)?.strip_prefix(':')?;
                reste.split_whitespace().next()?.parse::<u64>().ok().map(|ko| ko * 1024)
            })
        };
        Some(Memoire {
            totale: valeur("MemTotal")?,
            libre: valeur("MemAvailable").or_else(|| valeur("MemFree"))?,
        })
    }

    /// Montages lus dans `/proc/self/mountinfo` : (point de montage, type).
    fn montages() -> Vec<(String, String)> {
        let Ok(texte) = fs::read_to_string("/proc/self/mountinfo") else {
            return Vec::new();
        };
        texte
            .lines()
            .filter_map(|ligne| {
                let (avant, apres) = ligne.split_once(" - ")?;
                let point = avant.split(' ').nth(4)?.replace("\\040", " ");
                Some((point, apres.split(' ').next()?.to_owned()))
            })
            .collect()
    }

    /// Systèmes de fichiers d'un disque où l'on peut ranger des données (pas /proc, /sys, tmpfs…).
    const SYSTEMES_DISQUE: &[&str] = &["ext4", "ext3", "btrfs", "xfs", "f2fs", "zfs", "ntfs3", "ntfs", "fuseblk", "vfat", "exfat"];

    pub(super) fn disques_fixes() -> Option<Vec<Disque>> {
        let mut disques: Vec<Disque> = Vec::new();
        for (point, type_) in montages() {
            if !SYSTEMES_DISQUE.contains(&type_.as_str()) || disques.iter().any(|d| d.racine == point) {
                continue;
            }
            if let Some((libre, total)) = place(&point) {
                disques.push(Disque {
                    racine: point,
                    libre,
                    total,
                    usages: Vec::new(),
                });
            }
        }
        Some(disques)
    }

    pub(super) fn place(racine: &str) -> Option<(u64, u64)> {
        let nom = std::ffi::CString::new(racine).ok()?;
        // SAFETY: structure de données simple remplie par statvfs ; le nom est une chaîne C vivante pendant l'appel.
        let mut infos: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: voir ci-dessus ; statvfs ne garde aucun pointeur.
        if unsafe { libc::statvfs(nom.as_ptr(), &mut infos) } != 0 {
            return None;
        }
        let bloc = infos.f_frsize as u64;
        Some((infos.f_bavail as u64 * bloc, infos.f_blocks as u64 * bloc))
    }

    pub(super) fn racine_du_volume(chemin: &Path) -> Option<String> {
        // Un dossier pas encore créé est sur le disque de son plus proche parent qui existe.
        let final_ = chemin.ancestors().find_map(|parent| fs::canonicalize(parent).ok())?;
        let texte = final_.to_str()?;
        montages()
            .into_iter()
            .map(|(point, _)| point)
            .filter(|point| {
                point == "/"
                    || texte == point
                    || (texte.starts_with(point.as_str()) && texte.as_bytes().get(point.len()) == Some(&b'/'))
            })
            .max_by_key(String::len)
    }

    pub(super) fn echange() -> Option<Echange> {
        None
    }
    pub(super) fn hags() -> Option<Hags> {
        None
    }
    pub(super) fn gpu_prefere(_exe: &Path) -> Option<GpuPrefere> {
        None
    }
    /// Sous Linux : le nom du système (`PRETTY_NAME` de `/etc/os-release`) et la version du noyau.
    pub(super) fn version_windows() -> Option<String> {
        let nom = fs::read_to_string("/etc/os-release").ok().and_then(|texte| {
            texte.lines().find_map(|l| {
                l.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_owned())
            })
        });
        let noyau = lire("/proc/sys/kernel/osrelease");
        match (nom, noyau) {
            (Some(nom), Some(noyau)) => Some(format!("{nom}, Linux {noyau}")),
            (Some(nom), None) => Some(nom),
            (None, Some(noyau)) => Some(format!("Linux {noyau}")),
            (None, None) => None,
        }
    }
    pub(super) fn alimentation() -> Option<Alimentation> {
        None
    }
    pub(super) fn mode_alimentation() -> Option<ModeAlimentation> {
        None
    }
    pub(super) fn plan_alimentation() -> Option<String> {
        None
    }
    pub(super) fn processus_genants() -> Option<Vec<ProcessusGenant>> {
        None
    }
    pub(super) fn ecran() -> Option<Ecran> {
        None
    }
    /// Sous Linux, « élevé » veut dire `root` (identifiant effectif 0).
    pub(super) fn est_eleve() -> Option<bool> {
        // SAFETY: geteuid(2) n'a pas d'argument et ne peut pas échouer.
        Some(unsafe { libc::geteuid() } == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NB: char = '\u{a0}';

    fn carte(nom: &str, fabricant: u32, go: u64, rapide: bool) -> Adaptateur {
        Adaptateur {
            nom: nom.to_owned(),
            fabricant,
            memoire_dediee: go << 30,
            pilote: Some("581.57".to_owned()),
            rapide,
        }
    }

    /// Un relevé où tout est lu, pour vérifier chaque texte.
    fn releve_complet() -> Releve {
        Releve {
            adaptateurs: Some(vec![
                carte("Intel(R) UHD Graphics", 0x8086, 0, false),
                carte("NVIDIA GeForce RTX 4060 Laptop GPU", FABRICANT_NVIDIA, 8, true),
            ]),
            memoire: Some(Memoire {
                totale: 16 << 30,
                libre: (62 << 30) / 10,
            }),
            disques: Some(vec![
                Disque {
                    racine: "C:".to_owned(),
                    libre: 1_100 << 30,
                    total: 2_000 << 30,
                    usages: vec![UsageDisque::Cache, UsageDisque::Jeu],
                },
                Disque {
                    racine: "D:".to_owned(),
                    libre: 41 << 30,
                    total: 500 << 30,
                    usages: Vec::new(),
                },
            ]),
            echange: Some(Echange::TailleFixe {
                max_mo: 16_384,
                fichiers: 1,
            }),
            hags: Some(Hags::NonReglee),
            gpu_prefere: Some(Some(GpuPrefere::Performances)),
            windows: Some("11 23H2 (22631.4602)".to_owned()),
            alimentation: Some(Alimentation::Batterie { pourcent: Some(46) }),
            mode_alimentation: Some(ModeAlimentation::MeilleuresPerformances),
            plan_alimentation: Some("Utilisation normale".to_owned()),
            processus: Some(vec![ProcessusGenant {
                exe: "RTSS.exe".to_owned(),
                logiciel: "RivaTuner Statistics Server",
                pid: 4120,
                sorte: SorteProcessus::Surimpression,
            }]),
            ecran: Some(Ecran {
                largeur: 1920,
                hauteur: 1080,
                frequence_hz: Some(144),
            }),
            eleve: Some(true),
        }
    }

    fn valeur<'a>(lignes: &'a [Ligne], cle_libelle: &str) -> &'a str {
        let libelle = texte(cle_libelle);
        &lignes
            .iter()
            .find(|l| l.libelle == libelle)
            .unwrap_or_else(|| panic!("ligne absente : {libelle}"))
            .valeur
    }

    #[test]
    fn releve_vide_donne_inconnu_partout_sans_panique() {
        let lignes = Releve::default().lignes();
        assert!(lignes.len() >= 12);
        for l in &lignes {
            assert_eq!(l.valeur, "inconnu", "ligne {}", l.libelle);
            assert!(!l.connue);
            assert!(!l.libelle.trim().is_empty());
        }
        // Sans exe demandé, pas de ligne du GPU préféré ; demandé mais illisible : « inconnu ».
        assert!(
            !lignes
                .iter()
                .any(|l| l.libelle == texte("diagnostic.gpu_prefere.libelle"))
        );
        let releve = Releve {
            gpu_prefere: Some(None),
            ..Releve::default()
        };
        assert_eq!(valeur(&releve.lignes(), "diagnostic.gpu_prefere.libelle"), "inconnu");
    }

    #[test]
    fn releve_complet_tous_les_textes_existent() {
        let lignes = releve_complet().lignes();
        for l in &lignes {
            assert!(l.connue, "ligne {}", l.libelle);
            assert!(
                !l.valeur.contains("texte manquant") && !l.libelle.contains("texte manquant"),
                "{l:?}"
            );
            assert!(!l.valeur.contains('{') && !l.valeur.contains('}'), "{l:?}");
        }
        assert_eq!(
            valeur(&lignes, "diagnostic.carte.libelle"),
            format!("NVIDIA GeForce RTX 4060 Laptop GPU · 8{NB}Go · pilote 581.57")
        );
        assert_eq!(
            valeur(&lignes, "diagnostic.autre_carte.libelle"),
            format!("Intel(R) UHD Graphics · 0{NB}Go · pilote 581.57")
        );
        assert_eq!(
            valeur(&lignes, "diagnostic.memoire.libelle"),
            format!("16{NB}Go, 6,2{NB}Go libres")
        );
        assert_eq!(
            valeur(&lignes, "diagnostic.disques.libelle"),
            format!("C: 1{NB}100{NB}Go libres (cache, jeu) · D: 41{NB}Go libres")
        );
        assert_eq!(
            valeur(&lignes, "diagnostic.echange.libelle"),
            format!("taille fixe 16{NB}384{NB}Mo")
        );
        assert_eq!(
            valeur(&lignes, "diagnostic.hags.libelle"),
            "non réglée (choix par défaut de Windows)"
        );
        assert_eq!(valeur(&lignes, "diagnostic.gpu_prefere.libelle"), "hautes performances");
        assert_eq!(
            valeur(&lignes, "diagnostic.alimentation.libelle"),
            format!("batterie (46{NB}%)")
        );
        assert_eq!(
            valeur(&lignes, "diagnostic.mode_alimentation.libelle"),
            "meilleures performances"
        );
        assert_eq!(
            valeur(&lignes, "diagnostic.plan_alimentation.libelle"),
            "Utilisation normale"
        );
        assert_eq!(valeur(&lignes, "diagnostic.surimpressions.libelle"), "RTSS.exe (4120)");
        assert_eq!(valeur(&lignes, "diagnostic.remappeurs.libelle"), "aucun");
        assert_eq!(
            valeur(&lignes, "diagnostic.ecran.libelle"),
            format!("1920x1080 à 144{NB}Hz")
        );
        assert_eq!(
            valeur(&lignes, "diagnostic.windows.libelle"),
            "version 11 23H2 (22631.4602)"
        );
        assert!(valeur(&lignes, "diagnostic.jlvi.libelle").starts_with("en administrateur"));
    }

    #[test]
    fn autres_variantes_ont_un_texte() {
        let mut releve = releve_complet();
        releve.processus = Some(Vec::new());
        releve.eleve = Some(false);
        releve.alimentation = Some(Alimentation::Secteur);
        releve.echange = Some(Echange::GereParWindows);
        let lignes = releve.lignes();
        assert_eq!(valeur(&lignes, "diagnostic.surimpressions.libelle"), "aucune");
        assert_eq!(valeur(&lignes, "diagnostic.jlvi.libelle"), "pas en administrateur");
        assert_eq!(valeur(&lignes, "diagnostic.alimentation.libelle"), "secteur");
        assert_eq!(valeur(&lignes, "diagnostic.echange.libelle"), "géré par Windows");
        for (h, attendu) in [(Hags::Activee, "activée"), (Hags::Desactivee, "désactivée")] {
            releve.hags = Some(h);
            assert_eq!(valeur(&releve.lignes(), "diagnostic.hags.libelle"), attendu);
        }
        for m in [
            ModeAlimentation::Equilibre,
            ModeAlimentation::EfficaciteEnergetique,
            ModeAlimentation::DecideParLePlan,
        ] {
            releve.mode_alimentation = Some(m);
            assert!(releve.lignes().iter().all(|l| !l.valeur.contains("texte manquant")));
        }
        for g in [GpuPrefere::Windows, GpuPrefere::Economie] {
            releve.gpu_prefere = Some(Some(g));
            assert!(releve.lignes().iter().all(|l| !l.valeur.contains("texte manquant")));
        }
        releve.echange = Some(Echange::Desactive);
        releve.ecran = Some(Ecran {
            largeur: 2560,
            hauteur: 1440,
            frequence_hz: None,
        });
        let lignes = releve.lignes();
        assert_eq!(valeur(&lignes, "diagnostic.echange.libelle"), "désactivé");
        assert_eq!(
            valeur(&lignes, "diagnostic.ecran.libelle"),
            format!("2560x1440 à inconnu{NB}Hz")
        );
    }

    #[test]
    fn nombres_a_la_francaise() {
        assert_eq!(nombre_fr(1234.56, 1), format!("1{NB}234,6"));
        assert_eq!(nombre_fr(8.0, 1), "8");
        assert_eq!(nombre_fr(0.04, 1), "0");
        assert_eq!(nombre_fr(16_384.0, 0), format!("16{NB}384"));
        assert_eq!(nombre_fr(-3.0, 1), "0");
        assert_eq!(go(8_585_740_288), "8");
        assert_eq!(go(16_869_486_592), "15,7");
    }

    #[test]
    fn versions_de_pilote() {
        let umd = |a: u64, b: u64, c: u64, d: u64| (a << 48) | (b << 32) | (c << 16) | d;
        assert_eq!(version_nvidia(umd(32, 0, 15, 8157)), "581.57");
        assert_eq!(version_nvidia(umd(32, 0, 15, 7216)), "572.16");
        assert_eq!(version_pilote(FABRICANT_NVIDIA, umd(32, 0, 15, 6094)), "560.94");
        assert_eq!(version_pilote(0x8086, umd(31, 0, 101, 5186)), "31.0.101.5186");
    }

    #[test]
    fn pilote_nvidia_de_la_carte_rapide_sinon_de_la_premiere_nvidia() {
        let mut intel = carte("Intel(R) UHD Graphics", 0x8086, 0, true);
        intel.pilote = Some("31.0.101.5186".to_owned());
        let mut ancienne = carte("NVIDIA GeForce GTX 1050", FABRICANT_NVIDIA, 4, false);
        ancienne.pilote = Some("572.16".to_owned());
        let rtx = carte("NVIDIA GeForce RTX 4060 Laptop GPU", FABRICANT_NVIDIA, 8, false);
        // La carte rapide est Intel : la première carte NVIDIA donne la version.
        assert_eq!(
            pilote_nvidia_de(&[intel.clone(), ancienne.clone(), rtx.clone()]),
            Some("572.16".to_owned())
        );
        // La carte rapide est NVIDIA : c'est la sienne.
        let mut rapide = rtx.clone();
        rapide.rapide = true;
        intel.rapide = false;
        assert_eq!(
            pilote_nvidia_de(&[intel.clone(), ancienne, rapide]),
            Some("581.57".to_owned())
        );
        // Sans carte NVIDIA, ou sans version lisible : rien.
        assert_eq!(pilote_nvidia_de(std::slice::from_ref(&intel)), None);
        let mut sans_version = rtx;
        sans_version.pilote = None;
        assert_eq!(pilote_nvidia_de(&[intel, sans_version]), None);
    }

    #[test]
    fn carte_rapide_d_un_portable_a_deux_cartes() {
        let mut cartes = vec![
            carte("Intel(R) UHD Graphics", 0x8086, 0, false),
            carte("NVIDIA GeForce RTX 4060 Laptop GPU", FABRICANT_NVIDIA, 8, false),
        ];
        marquer_rapide(&mut cartes, None);
        assert_eq!(cartes.iter().map(|c| c.rapide).collect::<Vec<_>>(), [false, true]);
        marquer_rapide(&mut cartes, Some(0));
        assert_eq!(cartes.iter().map(|c| c.rapide).collect::<Vec<_>>(), [true, false]);
        marquer_rapide(&mut cartes, Some(7));
        assert_eq!(cartes.iter().map(|c| c.rapide).collect::<Vec<_>>(), [false, true]);
        marquer_rapide(&mut [], None);
    }

    #[test]
    fn analyse_du_fichier_d_echange() {
        // Le nom du fichier ne compte pas : seuls le disque (« ? » pour tous) et les tailles sont lus.
        let entrees = |l: &[&str]| l.iter().map(|e| (*e).to_owned()).collect::<Vec<_>>();
        assert_eq!(analyser_echange(&entrees(&[])), Echange::Desactive);
        assert_eq!(analyser_echange(&entrees(&["  "])), Echange::Desactive);
        assert_eq!(
            analyser_echange(&entrees(&["?:\\echange.sys"])),
            Echange::GereParWindows
        );
        assert_eq!(
            analyser_echange(&entrees(&["C:\\echange.sys 0 0"])),
            Echange::GereParWindows
        );
        assert_eq!(
            analyser_echange(&entrees(&["C:\\echange.sys"])),
            Echange::GereParWindows
        );
        // Deux disques : les deux fichiers servent à la fois, leurs tailles maximales s'additionnent.
        assert_eq!(
            analyser_echange(&entrees(&["C:\\echange.sys 4096 8192", "D:\\echange.sys 1024 16384"])),
            Echange::TailleFixe {
                max_mo: 24_576,
                fichiers: 2
            }
        );
    }

    #[test]
    fn fichiers_d_echange_de_tous_les_disques_additionnes() {
        // Cas des tests de vodka 0.6.3 (fichiers comptés une fois, total saturé), avec des noms de fichier neutres.
        let entrees = |l: &[&str]| l.iter().map(|e| (*e).to_owned()).collect::<Vec<_>>();
        let fixe = |max_mo, fichiers| Echange::TailleFixe { max_mo, fichiers };
        let cas: [(&[&str], Echange); 6] = [
            (
                &["C:\\echange.sys 2048 12288", "D:\\echange.sys 2048 12288"],
                fixe(24_576, 2),
            ),
            // Le même fichier écrit deux fois (casse, préfixe \??\) compte une fois, avec sa plus grande taille.
            (
                &["C:\\echange.sys 16 4096", "\\??\\c:\\ECHANGE.SYS 16 2048"],
                fixe(4_096, 1),
            ),
            // Un chemin avec des espaces : les tailles se lisent par la droite.
            (
                &["D:\\Mes echanges\\un.sys 16 4096", "D:\\Mes echanges\\deux.sys 16 2048"],
                fixe(6_144, 2),
            ),
            (
                &["C:\\p.sys 16 18446744073709551615", "D:\\p.sys 16 4096"],
                fixe(u64::MAX, 2),
            ),
            (
                &["C:\\p.sys 16 4096", "E:\\p.sys 16 1024", "F:\\p.sys 0 512"],
                fixe(5_632, 3),
            ),
            // Un seul fichier géré par Windows suffit : Windows gère.
            (
                &["C:\\echange.sys 16 4096", "D:\\echange.sys 0 0"],
                Echange::GereParWindows,
            ),
        ];
        for (valeur, attendu) in cas {
            assert_eq!(analyser_echange(&entrees(valeur)), attendu, "{valeur:?}");
        }
        // L'affichage dit le total et, s'il y a plusieurs fichiers, leur nombre.
        let mut releve = releve_complet();
        assert_eq!(
            valeur(&releve.lignes(), "diagnostic.echange.libelle"),
            texte_avec("diagnostic.echange.fixe", &[("taille_mo", &format!("16{NB}384"))])
        );
        releve.echange = Some(fixe(24_576, 2));
        assert_eq!(
            valeur(&releve.lignes(), "diagnostic.echange.libelle"),
            texte_avec(
                "diagnostic.echange.fixe_total",
                &[("taille_mo", &format!("24{NB}576")), ("fichiers", "2")]
            )
        );
    }

    #[test]
    fn analyse_du_gpu_prefere() {
        let cas = [
            ("GpuPreference=2;", Some(GpuPrefere::Performances)), // jlvi-securite: lecture seule
            ("SwapEffectUpgradeEnable=1;GpuPreference=1;", Some(GpuPrefere::Economie)), // jlvi-securite: lecture seule
            ("GpuPreference=0;", Some(GpuPrefere::Windows)),      // jlvi-securite: lecture seule
            ("SwapEffectUpgradeEnable=1;", Some(GpuPrefere::Windows)),
            ("GpuPreference=9;", None), // jlvi-securite: lecture seule
        ];
        for (donnee, attendu) in cas {
            assert_eq!(analyser_gpu_prefere(donnee), attendu, "{donnee}");
        }
    }

    #[test]
    fn analyses_hags_alimentation_mode_windows() {
        assert_eq!(hags_depuis(Ok(2)), Some(Hags::Activee));
        assert_eq!(hags_depuis(Ok(1)), Some(Hags::Desactivee));
        assert_eq!(hags_depuis(Ok(7)), None);
        assert_eq!(hags_depuis(Err(ERREUR_ABSENTE)), Some(Hags::NonReglee));
        // Accès refusé ou autre erreur : illisible, donc « inconnu » à l'affichage, sans panique.
        assert_eq!(hags_depuis(Err(5)), None);

        assert_eq!(alimentation_depuis(1, 255), Some(Alimentation::Secteur));
        assert_eq!(
            alimentation_depuis(0, 46),
            Some(Alimentation::Batterie { pourcent: Some(46) })
        );
        assert_eq!(
            alimentation_depuis(0, 255),
            Some(Alimentation::Batterie { pourcent: None })
        );
        assert_eq!(alimentation_depuis(255, 100), None);

        assert_eq!(mode_depuis_guid(0), Some(ModeAlimentation::Equilibre));
        assert_eq!(
            mode_depuis_guid(0xded574b5_45a0_4f42_8737_46345c09c238),
            Some(ModeAlimentation::MeilleuresPerformances)
        );
        assert_eq!(
            mode_depuis_guid(0x961cc777_2547_4f9d_8174_7d86181b8a7a),
            Some(ModeAlimentation::EfficaciteEnergetique)
        );
        assert_eq!(mode_depuis_guid(1), None);
        // Mode de gestion « Performances élevées » : pas de curseur, quelle que soit la surcouche lue.
        let performances_elevees = 0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c;
        assert_eq!(
            mode_depuis(performances_elevees, Some(0)),
            Some(ModeAlimentation::DecideParLePlan)
        );
        assert_eq!(
            mode_depuis(PLAN_UTILISATION_NORMALE, Some(0)),
            Some(ModeAlimentation::Equilibre)
        );
        assert_eq!(mode_depuis(PLAN_UTILISATION_NORMALE, None), None);

        assert_eq!(
            format_version_windows("22631", Some("23H2"), Some(4602)).as_deref(),
            Some("11 23H2 (22631.4602)")
        );
        assert_eq!(
            format_version_windows("19045", None, None).as_deref(),
            Some("10 (19045)")
        );
        assert_eq!(format_version_windows("abc", Some("23H2"), None), None);
    }

    #[test]
    fn processus_reconnus_sans_tenir_compte_de_la_casse() {
        assert_eq!(
            processus_connu("RTSS.exe"),
            Some(("RivaTuner Statistics Server", SorteProcessus::Surimpression))
        );
        assert_eq!(
            processus_connu("DS4Windows.exe"),
            Some(("DS4Windows", SorteProcessus::Remappeur))
        );
        assert_eq!(
            processus_connu("NVIDIA Overlay.exe").map(|p| p.1),
            Some(SorteProcessus::Surimpression)
        );
        assert_eq!(processus_connu("explorer.exe"), None);
    }

    /// Règle S3 : aucune API d'écriture dans ce fichier. Les noms sont coupés en deux pour ne pas se trouver
    /// eux-mêmes ici (et coupés au milieu d'un mot pour ne pas ressembler à une commande `reg` du contrôle).
    #[test]
    fn aucune_api_d_ecriture_dans_ce_fichier() {
        let source = include_str!("diagnostic.rs");
        let interdits = [
            ("RegSet", "Value"),
            ("RegSet", "KeyValue"),
            ("RegCreate", "Key"),
            ("RegDel", "eteKey"),
            ("RegDel", "eteValue"),
            ("RegDel", "eteTree"),
            ("SHSet", "Value"),
            ("SHDelete", "Key"),
            ("Power", "SetActiveScheme"),
            ("Power", "WriteACValueIndex"),
            ("Power", "WriteDCValueIndex"),
            ("Change", "DisplaySettings"),
            ("SetDisplay", "Config"),
            ("Write", "File"),
            ("Delete", "File"),
            ("Command", "::new"),
            ("NvAPI_DRS_", "Set"),
            ("set_", "var"),
            ("fs::", "write"),
        ];
        for (debut, fin) in interdits {
            let nom = format!("{debut}{fin}");
            assert!(
                !source.contains(&nom),
                "API d'écriture trouvée dans diagnostic.rs : {nom}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn tourne_sans_administrateur() {
        assert_eq!(
            est_eleve(),
            Some(false),
            "les tests de JLVI se lancent sans administrateur (règle S2)"
        );
    }

    #[cfg(windows)]
    #[test]
    fn lectures_illisibles_donnent_none() {
        use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

        let cle = r"Software\JLVI\cle-absente-du-test-diagnostic";
        assert_eq!(
            systeme::lire_dword(HKEY_CURRENT_USER, cle, "valeur"),
            Err(ERREUR_ABSENTE)
        );
        assert_eq!(
            systeme::lire_texte(HKEY_CURRENT_USER, cle, "valeur"),
            Err(ERREUR_ABSENTE)
        );
        // Exe jamais réglé dans les préférences graphiques : laissé au choix de Windows.
        assert_eq!(
            gpu_prefere(Path::new(r"C:\jlvi-test-diagnostic\absent\larp.exe")),
            Some(GpuPrefere::Windows)
        );
        // Lettre de disque absente : pas de place lue, et aucune panique.
        let lettre = ('D'..='Z')
            .rev()
            .find(|l| !Path::new(&format!("{l}:\\")).exists())
            .expect("au moins une lettre de disque libre");
        assert_eq!(place_libre(Path::new(&format!("{lettre}:\\jlvi\\absent"))), None);
    }

    /// Relevé réel de ce PC, affiché avec `cargo test -p jlvi-core diagnostic -- --nocapture`.
    #[cfg(windows)]
    #[test]
    fn releve_de_ce_pc() {
        let temp = std::env::temp_dir();
        let releve = relever(
            &[(UsageDisque::Cache, temp.as_path())],
            Some(Path::new(r"C:\jlvi-test\larp.exe")),
        );
        assert!(releve.memoire.is_some(), "la mémoire se lit toujours");
        assert_eq!(releve.eleve, Some(false));
        let disques = releve.disques.as_deref().unwrap_or_default();
        assert!(
            disques.iter().any(|d| d.usages.contains(&UsageDisque::Cache)),
            "{disques:?}"
        );
        if let Some(cartes) = &releve.adaptateurs {
            assert!(
                cartes.is_empty() || cartes.iter().filter(|c| c.rapide).count() == 1,
                "{cartes:?}"
            );
        }
        for l in releve.lignes() {
            assert!(!l.valeur.is_empty() && !l.libelle.is_empty());
            println!("{} : {}", l.libelle, l.valeur);
        }
    }

    // ----- Tas de shaders NVIDIA, d'après le dernier journal de partie ------------------------------------------

    #[test]
    fn tas_shaders_lu_sous_ses_formes() {
        let h = "2026-12-11T10:00:00.000000Z";
        let cas = [
            (
                format!(
                    "{h}  INFO larp_gpu::pilote: NVIDIA driver profile: the shader heap setting is set \
                     setting=0x001abc0f value=0x40000000"
                ),
                Some(TasShaders::Regle { taille_mo: None }),
            ),
            (
                format!(
                    "\u{1b}[2m{h}\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mlarp_gpu::pilote\u{1b}[0m\u{1b}[2m:\
                     \u{1b}[0m NVIDIA driver profile: the shader heap setting was written for this program; the \
                     driver may have read the profile before this, the next start has it for certain"
                ),
                Some(TasShaders::Ecrit),
            ),
            (
                format!(
                    "{h}  WARN larp_gpu::pilote: NVIDIA driver profile: the shader heap setting is not set, and \
                     writing it needs administrator rights: run it as administrator once"
                ),
                Some(TasShaders::NonRegle { administrateur: true }),
            ),
            (
                format!(
                    "{h}  WARN larp_gpu::pilote: NVIDIA driver profile: the shader heap setting could not be \
                     written; set it by hand in this program's profile"
                ),
                Some(TasShaders::NonRegle { administrateur: false }),
            ),
            (
                "nvidia         shader heap: 1024 MiB, from the driver profile".to_owned(),
                Some(TasShaders::Regle { taille_mo: Some(1024) }),
            ),
            (
                "nvidia         shader heap: 512 MiB, the driver's default".to_owned(),
                Some(TasShaders::ParDefaut { taille_mo: 512 }),
            ),
            (
                "[advisor] Le tas de shaders NVIDIA est à 512 Mio par défaut (risque de plantage).".to_owned(),
                Some(TasShaders::ParDefaut { taille_mo: 512 }),
            ),
            (
                format!("{h}  INFO larp_gpu::host: host device: selected high-performance adapter vram_mb=7956"),
                None,
            ),
            (
                format!("{h} DEBUG larp_gpu::pilote: NVIDIA driver profile: nothing set here"),
                None,
            ),
        ];
        for (ligne, attendu) in cas {
            assert_eq!(tas_shaders_de_la_ligne(&ligne), attendu, "{ligne}");
        }
        assert!(TasShaders::ParDefaut { taille_mo: 512 }.a_regler());
        assert!(TasShaders::NonRegle { administrateur: true }.a_regler());
        assert!(!TasShaders::Regle { taille_mo: None }.a_regler());
        assert!(!TasShaders::Ecrit.a_regler());
    }
}
