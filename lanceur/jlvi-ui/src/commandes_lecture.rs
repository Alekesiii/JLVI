//! Commandes des pages de consultation : Bilans, Diagnostic, Journal et Shaders (tâche T30). Lecture seule.
//!
//! Chaque commande a sa permission `allow-…`, générée par `build.rs` (liste `COMMANDES`) et accordée dans
//! `capabilities\principale.json` ; `COMMANDES_LECTURE` les énumère pour les tests.
//!
//! Règles communes :
//! - rien n'est écrit, créé ni lancé : les fichiers sont seulement ouverts en lecture (le partage reste permis, le
//!   jeu peut écrire son journal pendant qu'il est lu) ;
//! - les chemins viennent des réglages du lanceur (`jlvi.json`, [`Config`]) : `<racine>\journaux`, avec
//!   `parties.csv`, `jlvi.log` et les journaux de partie. La page ne donne jamais de chemin. Son seul paramètre, le
//!   journal dont elle veut le bilan, doit être le nom nu d'un journal de partie (`<profil>-AAAAMMJJ-HHMMSS[-rang].log`)
//!   et désigner un fichier ordinaire du dossier des journaux ([`journal_de_partie`]) ;
//! - un fichier lu est une donnée (règle S12) : rien n'en est interprété ni exécuté, la page l'affiche en texte ;
//! - les textes viennent de `fr.json`, et les nombres sont mis en forme ici (virgule décimale, espace insécable des
//!   milliers) ;
//! - le travail se fait hors du fil de la fenêtre ([`en_arriere_plan`]) : un journal de plusieurs Mo ou le relevé du
//!   diagnostic ne gèle pas l'interface ;
//! - chaque lecture est bornée : la fin de `jlvi.log` et de `parties.csv` (avec l'en-tête de celui-ci), le début d'un
//!   journal de partie pour la chauffe, relu ensuite par sa suite seulement ([`chauffe`]), et un bilan refuse un
//!   journal démesuré (`bilan::TAILLE_MAX_JOURNAL`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use jlvi_core::bilan::{self, MESURE_APRES_S, OBJETS_MENU};
use jlvi_core::config::{self, Config};
use jlvi_core::diagnostic::{self, UsageDisque};
// Lecteur borné de parties.csv et de la fin d'un fichier, règle du nom d'un journal de partie : ceux de jlvi-core,
// partagés avec les compléments (commandes_gestion.rs).
use jlvi_core::historique::{self, enregistrements_csv, lire_fin};
use jlvi_core::journal::nom_de_journal_permis;
use jlvi_core::journal::{
    self, Horodatage, JournalLanceur, NomJournalPartie, SuiteDuJournal, SuiviChauffe, VerdictChauffe,
};
use jlvi_core::nombres;
use jlvi_core::profils;
use jlvi_core::reglages::Prereglage;
use jlvi_core::rendu;
use jlvi_core::shaders;
use jlvi_core::textes::{self, texte, texte_avec};
use serde::Serialize;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_LECTURE: &[&str] = &[
    "historique_parties",
    "detail_bilan",
    "diagnostic_pc",
    "journal_lanceur",
    "chauffe_shaders",
    "textes_interface",
];

/// Dossier des journaux sous la racine (le même que `jlvi_cli::DOSSIER_JOURNAUX`).
const DOSSIER_JOURNAUX: &str = "journaux";
/// Historique des parties mesurées, dans le dossier des journaux (le même que `jlvi_cli::FICHIER_HISTORIQUE`).
const FICHIER_HISTORIQUE: &str = "parties.csv";

/// Parties comparables d'un profil comptées dans sa moyenne : les plus récentes.
const PARTIES_MOYENNE: usize = 3;
/// Fin de `jlvi.log` relue : les entrées plus anciennes restent dans le fichier.
const FENETRE_JOURNAL_LANCEUR: u64 = 256 * 1024;
/// Entrées de `jlvi.log` rendues au plus.
const ENTREES_JOURNAL_MAX: usize = 500;
/// Journaux de partie dont la page Shaders garde la lecture en cours ([`chauffe`]).
const JOURNAUX_SUIVIS: usize = 8;
/// Longueur au plus d'une valeur de `parties.csv` affichée (en caractères).
const LONGUEUR_CHAMP_MAX: usize = 120;
/// Caractères de l'empreinte du paquet affichés.
const LONGUEUR_EMPREINTE: usize = 16;
/// Mémoire vidéo à partir de laquelle le conseil Series S ne s'affiche pas : 15 Go, une carte de 16 Go en montrant un
/// peu moins (même seuil que la règle de la console dans `jlvi-core\textes\recommandations.json`).
const VRAM_CONSEIL_MAX: u64 = 15 * (1 << 30);

/// Clés de `fr.json` que les pages demandent par [`textes_interface`]. Le test `cles_des_pages_declarees` relit les
/// sources TypeScript : toute clé citée par une page doit figurer ici.
pub const CLES_INTERFACE: &[&str] = &[
    "app.navigation",
    "app.texte_manquant",
    "onglet.shaders",
    "onglet.bilans",
    "onglet.journal",
    "onglet.diagnostic",
    "commun.patienter",
    "commun.relire",
    "bilan.libelle.date",
    "bilan.libelle.profil",
    "bilan.libelle.prereglage",
    "bilan.libelle.temps_mesure",
    "bilan.libelle.vraies_ips",
    "bilan.libelle.mediane",
    "bilan.libelle.plus_lent",
    "bilan.libelle.tenue",
    "bilan.libelle.saccades",
    "bilan.libelle.pire_image",
    "bilan.libelle.fenetre",
    "bilan.libelle.shaders_prets",
    "bilan.shaders_non_prets",
    // Rapport du PortWatch Lab d'une partie (page Bilans).
    "rapport_lab.bouton",
    "rapport_lab.fenetre_titre",
    "rapport_lab.aide_copie",
    "commun.copier",
    "commun.copie_faite",
    "bilans.titre",
    "bilans.vue_partie",
    "bilans.vue_historique",
    "bilans.filtre",
    "bilans.tous_les_profils",
    "bilans.masquer_non_comparables",
    "bilans.aucun",
    "bilans.legende",
    "bilans.source",
    "bilans.entete_ancien",
    "bilans.voir",
    "bilans.aucune_partie_choisie",
    "bilans.etiquette_prets",
    "bilans.etiquette_non_prets",
    "bilans.sous_titre_prereglage",
    "bilans.sous_titre_paquet",
    "bilans.methode_titre",
    "diagnostic.titre",
    "diagnostic.lecture_seule",
    "diagnostic.relire",
    "diagnostic.colonne_element",
    "diagnostic.colonne_valeur",
    "diagnostic.conseils_titre",
    "journal.actions_titre",
    "journal.actions_aide",
    "journal.actions_aucune",
    "journal.actions_plus_anciennes",
    "journal.filtre_tout",
    "journal.filtre_refus",
    "journal.filtre_copies",
    "journal.filtre_lancements",
    "journal.colonne_quand",
    "journal.colonne_action",
    "journal.colonne_detail",
    "journal.genre_refus",
    "journal.genre_lancement",
    "journal.genre_fin",
    "journal.genre_copie",
    "journal.genre_suppression",
    "journal.genre_autre",
    "shaders.chauffe.titre",
    "shaders.chauffe.relecture",
    "shaders.chauffe.verdict_chaud",
    "shaders.chauffe.verdict_froid",
    "shaders.chauffe.verdict_inconnu",
];

// ---------------------------------------------------------------------------------------------------------------
// Emplacements, tirés des réglages du lanceur
// ---------------------------------------------------------------------------------------------------------------

/// Dossiers lus par ces commandes. Ils viennent de `jlvi.json`, jamais de la page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emplacements {
    racine: PathBuf,
    journaux: PathBuf,
    /// Réglages lus (pour les profils du diagnostic) ; `None` quand seule la racine est connue.
    config: Option<Config>,
}

impl Emplacements {
    /// Ceux du lanceur : les réglages de `%LOCALAPPDATA%\JLVI\jlvi.json` (`donnees\jlvi.json` en mode portable), ou
    /// les réglages par défaut s'il manque.
    fn du_lanceur() -> Result<Self, String> {
        let fichier = config::fichier_config_par_defaut().ok_or_else(|| texte("erreur.reglages_introuvables"))?;
        Self::depuis_reglages(&fichier)
    }

    /// Ceux des réglages `fichier` (lus, jamais écrits ; un fichier absent donne la racine de son dossier).
    fn depuis_reglages(fichier: &Path) -> Result<Self, String> {
        let config = Config::charger_ou_defaut(fichier).map_err(|erreur| erreur.texte())?;
        let mut emplacements = Self::depuis_racine(config.racine.clone());
        emplacements.config = Some(config);
        Ok(emplacements)
    }

    fn depuis_racine(racine: PathBuf) -> Self {
        let journaux = racine.join(DOSSIER_JOURNAUX);
        Self {
            racine,
            journaux,
            config: None,
        }
    }

    fn historique(&self) -> PathBuf {
        self.journaux.join(FICHIER_HISTORIQUE)
    }

    fn journal_lanceur(&self) -> PathBuf {
        JournalLanceur::dans(&self.journaux).chemin().to_path_buf()
    }
}

/// Fait `travail` hors du fil de la fenêtre ; une tâche interrompue donne `erreur.interne`.
async fn en_arriere_plan<T, F>(travail: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

fn erreur_lecture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.lecture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes
// ---------------------------------------------------------------------------------------------------------------

/// Historique des parties (`parties.csv`), de la plus récente à la plus ancienne.
#[tauri::command]
pub async fn historique_parties() -> Result<Historique, String> {
    en_arriere_plan(|| historique(&Emplacements::du_lanceur()?)).await
}

/// Bilan détaillé d'une partie, refait d'après son journal. `journal` est le nom nu d'un journal de partie du
/// dossier des journaux (colonne `log` de `parties.csv`) : tout autre texte est refusé.
#[tauri::command]
pub async fn detail_bilan(journal: String) -> Result<DetailBilan, String> {
    en_arriere_plan(move || detail(&Emplacements::du_lanceur()?, &journal)).await
}

/// Diagnostic du PC, en lecture seule (`jlvi_core::diagnostic`).
#[tauri::command]
pub async fn diagnostic_pc() -> Result<DiagnosticPc, String> {
    en_arriere_plan(|| Ok(diagnostic_du_pc(Emplacements::du_lanceur().ok().as_ref()))).await
}

/// Dernières actions du lanceur (`jlvi.log`), de la plus récente à la plus ancienne.
#[tauri::command]
pub async fn journal_lanceur() -> Result<JournalDuLanceur, String> {
    en_arriere_plan(|| actions_du_lanceur(&Emplacements::du_lanceur()?)).await
}

/// État de la chauffe des shaders d'après le dernier journal de partie, même en cours d'écriture.
#[tauri::command]
pub async fn chauffe_shaders() -> Result<ChauffeShaders, String> {
    en_arriere_plan(|| chauffe(&Emplacements::du_lanceur()?)).await
}

/// Textes des pages : les clés de [`CLES_INTERFACE`], depuis `fr.json` embarqué. Aucun paramètre.
#[tauri::command]
pub fn textes_interface() -> BTreeMap<&'static str, String> {
    CLES_INTERFACE.iter().map(|&cle| (cle, texte(cle))).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Historique des parties : parties.csv
// ---------------------------------------------------------------------------------------------------------------

/// `parties.csv` lu pour la page Bilans.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Historique {
    /// Chemin de `parties.csv`, pour l'affichage.
    pub fichier: String,
    /// Le fichier existe.
    pub present: bool,
    /// Son en-tête n'est pas celui d'aujourd'hui ([`bilan::COLONNES_HISTORIQUE`]) : fichier commencé par
    /// `play-summary.py` ou une version plus ancienne. Ses colonnes sont lues par leur nom.
    pub entete_ancien: bool,
    /// Parties, de la plus récente à la plus ancienne (chaque partie est ajoutée à la fin du fichier).
    pub parties: Vec<Partie>,
    /// Des parties plus anciennes restent dans le fichier sans être lues ([`historique::FENETRE_HISTORIQUE`]).
    pub plus_anciennes: bool,
    /// Moyenne des dernières parties comparables de chaque profil qui en a au moins deux.
    pub moyennes: Vec<MoyenneProfil>,
}

/// Une ligne de `parties.csv`, mise en forme. Une valeur absente ou illisible est vide.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Partie {
    /// Nom du journal (colonne `log`).
    pub journal: String,
    /// Le nom est celui d'un journal de partie : [`detail_bilan`] l'accepte.
    pub detail_possible: bool,
    /// Début de la partie (heure locale du nom du journal), sinon entrée dans le monde en temps universel.
    pub date: String,
    /// Profil (colonne `profil`, sinon le début du nom du journal).
    pub profil: String,
    /// Nom affiché du préréglage.
    pub prereglage: String,
    /// Début de l'empreinte SHA-256 du paquet.
    pub paquet: String,
    /// Shaders prêts au lancement : `null` si inconnu (colonne absente, contrôle désactivé).
    pub shaders_prets: Option<bool>,
    pub temps_mesure: String,
    pub vraies_ips: String,
    /// Vraies images/s en nombre, pour les calculs de la page.
    pub vraies_ips_valeur: Option<f64>,
    pub mediane: String,
    pub plus_lent: String,
    pub tenue: String,
    pub saccades: String,
    pub pire_image: String,
    pub fenetre: String,
}

/// Moyenne des dernières parties comparables d'un profil (shaders prêts ou inconnus).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MoyenneProfil {
    pub profil: String,
    /// Parties comptées (2 à [`PARTIES_MOYENNE`]).
    pub nombre: usize,
    /// `bilans.moyenne`.
    pub texte: String,
    /// `bilans.ecart` : la dernière partie par rapport à cette moyenne.
    pub texte_ecart: String,
}

fn historique(emplacements: &Emplacements) -> Result<Historique, String> {
    let chemin = emplacements.historique();
    let fichier = chemin.display().to_string();
    let (texte, plus_anciennes) = match historique::lire_borne(&chemin) {
        Ok(lu) => lu,
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => {
            return Ok(Historique {
                fichier,
                present: false,
                entete_ancien: false,
                parties: Vec::new(),
                plus_anciennes: false,
                moyennes: Vec::new(),
            });
        }
        Err(erreur) => return Err(erreur_lecture(&chemin, &erreur)),
    };
    let mut enregistrements = enregistrements_csv(texte.strip_prefix('\u{feff}').unwrap_or(&texte)).into_iter();
    let entete: Vec<String> = enregistrements
        .next()
        .unwrap_or_default()
        .into_iter()
        .map(|colonne| colonne.trim().to_owned())
        .collect();
    let entete_ancien = !entete.is_empty() && entete.iter().map(String::as_str).ne(bilan::COLONNES_HISTORIQUE);
    let mut parties: Vec<Partie> = enregistrements
        .map(|champs| {
            partie(&LigneCsv {
                entete: &entete,
                champs: &champs,
            })
        })
        .collect();
    parties.reverse();
    let moyennes = moyennes(&parties);
    Ok(Historique {
        fichier,
        present: true,
        entete_ancien,
        parties,
        plus_anciennes,
        moyennes,
    })
}

/// Une ligne de `parties.csv` et l'en-tête du fichier : les valeurs se lisent par le nom de leur colonne.
struct LigneCsv<'a> {
    entete: &'a [String],
    champs: &'a [String],
}

impl LigneCsv<'_> {
    fn valeur(&self, colonne: &str) -> &str {
        self.entete
            .iter()
            .position(|nom| nom == colonne)
            .and_then(|rang| self.champs.get(rang))
            .map_or("", |valeur| valeur.trim())
    }
}

fn partie(ligne: &LigneCsv<'_>) -> Partie {
    // Le nom est jugé tel qu'il est écrit : un nom permis est rendu intact, pour que la page puisse le redonner.
    let brut = ligne.valeur("log");
    let detail_possible = nom_de_journal_permis(brut);
    let journal = if detail_possible {
        brut.to_owned()
    } else {
        affichable(brut, LONGUEUR_CHAMP_MAX)
    };
    let nom = journal::lire_nom_journal_partie(&journal);
    let date = match &nom {
        Some(nom) => date_heure(nom.horodatage),
        None => date_utc(ligne.valeur("world_entered_utc")),
    };
    let profil = match ligne.valeur("profil") {
        "" => nom.as_ref().map(|nom| nom.profil.clone()).unwrap_or_default(),
        profil => profil.to_owned(),
    };
    let prereglage = match ligne.valeur("prereglage") {
        "" => String::new(),
        identifiant => {
            Prereglage::depuis_identifiant(identifiant).map_or_else(|| identifiant.to_owned(), Prereglage::nom)
        }
    };
    let shaders_prets = match ligne.valeur("shaders_prets") {
        "oui" => Some(true),
        "non" => Some(false),
        _ => None,
    };
    let vraies_ips_valeur = nombre(ligne.valeur("real_fps"));
    let blocs = entier(ligne.valeur("blocks"));
    let saccades = match (entier(ligne.valeur("blocks_with_100ms")), blocs) {
        (Some(saccades), Some(blocs)) => texte_avec(
            "bilans.saccades_sur",
            &[
                ("blocs_100ms", &bilan::entier_fr(saccades)),
                ("blocs", &bilan::entier_fr(blocs)),
            ],
        ),
        _ => String::new(),
    };
    Partie {
        detail_possible,
        date,
        profil: affichable(&profil, LONGUEUR_CHAMP_MAX),
        prereglage: affichable(&prereglage, LONGUEUR_CHAMP_MAX),
        paquet: affichable(ligne.valeur("paquet_sha"), LONGUEUR_EMPREINTE),
        shaders_prets,
        temps_mesure: entier(ligne.valeur("measured_s")).map(duree).unwrap_or_default(),
        vraies_ips: vraies_ips_valeur.map(bilan::nombre_fr).unwrap_or_default(),
        vraies_ips_valeur,
        mediane: nombre(ligne.valeur("block_median"))
            .map(bilan::nombre_fr)
            .unwrap_or_default(),
        plus_lent: nombre(ligne.valeur("block_slowest"))
            .map(bilan::nombre_fr)
            .unwrap_or_default(),
        tenue: entier(ligne.valeur("hold30_pct"))
            .map(|pct| texte_avec("unite.pourcent", &[("valeur", &bilan::entier_fr(pct))]))
            .unwrap_or_default(),
        saccades,
        pire_image: entier(ligne.valeur("worst_frame_ms"))
            .map(|ms| texte_avec("unite.ms", &[("valeur", &bilan::entier_fr(ms))]))
            .unwrap_or_default(),
        fenetre: affichable(ligne.valeur("window"), 32),
        journal,
    }
}

fn moyennes(parties: &[Partie]) -> Vec<MoyenneProfil> {
    let mut profils: Vec<&str> = Vec::new();
    for partie in parties {
        if !partie.profil.is_empty() && !profils.contains(&partie.profil.as_str()) {
            profils.push(&partie.profil);
        }
    }
    profils
        .into_iter()
        .filter_map(|profil| {
            let valeurs: Vec<f64> = parties
                .iter()
                .filter(|partie| partie.profil == profil && partie.shaders_prets != Some(false))
                .filter_map(|partie| partie.vraies_ips_valeur)
                .take(PARTIES_MOYENNE)
                .collect();
            if valeurs.len() < 2 {
                return None;
            }
            let moyenne = valeurs.iter().sum::<f64>() / valeurs.len() as f64;
            let nombre = valeurs.len();
            Some(MoyenneProfil {
                profil: profil.to_owned(),
                nombre,
                texte: texte_avec(
                    "bilans.moyenne",
                    &[
                        ("nombre", &nombre.to_string()),
                        ("profil", profil),
                        ("vraies_ips", &decimales_fr(moyenne, 2)),
                    ],
                ),
                texte_ecart: texte_avec(
                    "bilans.ecart",
                    &[("ecart", &ecart_fr(valeurs[0] - moyenne)), ("profil", profil)],
                ),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Détail d'un bilan
// ---------------------------------------------------------------------------------------------------------------

/// Le bilan d'une partie, refait d'après son journal comme à la fin de la partie.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DetailBilan {
    pub journal: String,
    /// Texte du bilan (`bilan::texte_bilan`) : le titre, puis une phrase par chiffre ; une seule phrase pour une
    /// partie non mesurée ; toujours en dernier, la fin de la partie (carte graphique perdue ou non).
    pub lignes: Vec<String>,
    /// Vraies images/s mises en forme, absent pour une partie non mesurée.
    pub vraies_ips: Option<String>,
    /// Part des blocs à 29,5 i/s ou plus, en % entier, pour la jauge.
    pub tenue_pct: Option<i64>,
    /// Comment le chiffre est mesuré, une phrase par point.
    pub methode: Vec<String>,
}

fn detail(emplacements: &Emplacements, journal: &str) -> Result<DetailBilan, String> {
    let chemin = journal_de_partie(emplacements, journal)?;
    let resultat = bilan::bilan_du_journal(&chemin).map_err(|erreur| erreur.texte(journal))?;
    let mesure = resultat.mesure.as_ref();
    Ok(DetailBilan {
        journal: journal.to_owned(),
        lignes: bilan::texte_bilan(journal, &resultat),
        vraies_ips: mesure.map(|m| bilan::nombre_fr(m.vraies_ips)),
        tenue_pct: mesure.map(|m| m.tenue_pct),
        methode: vec![
            texte_avec("bilans.methode_entree", &[("apres_s", &MESURE_APRES_S.to_string())]),
            texte_avec("bilans.methode_blocs", &[("seuil_menu", &OBJETS_MENU.to_string())]),
            texte("bilans.methode_calcul"),
            texte("bilans.methode_banc"),
        ],
    })
}

/// Chemin du journal de partie `nom` dans le dossier des journaux. Refusé si `nom` n'est pas un nom de journal de
/// partie ([`nom_de_journal_permis`]) ou si ce n'est pas un fichier ordinaire (dossier, lien, jonction).
fn journal_de_partie(emplacements: &Emplacements, nom: &str) -> Result<PathBuf, String> {
    let refus = || texte_avec("bilans.journal_refuse", &[("journal", &affichable(nom, 80))]);
    if !nom_de_journal_permis(nom) {
        return Err(refus());
    }
    let chemin = emplacements.journaux.join(nom);
    match fs::symlink_metadata(&chemin) {
        Ok(infos) if infos.file_type().is_file() => Ok(chemin),
        Ok(_) => Err(refus()),
        Err(erreur) => Err(erreur_lecture(&chemin, &erreur)),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Diagnostic
// ---------------------------------------------------------------------------------------------------------------

/// Le diagnostic du PC, prêt à afficher (le titre et la phrase « lecture seule » sont des textes de la page).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DiagnosticPc {
    pub lignes: Vec<LigneDiagnostic>,
    /// Conseil pour une carte de moins de 16 Go (`diagnostic.conseil_vram`) : Series S, budget de flux laissé à la
    /// couche ; jamais appliqué.
    pub conseil: Option<String>,
}

/// Une ligne du diagnostic.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LigneDiagnostic {
    pub libelle: String,
    /// Valeur en français, ou « inconnu ».
    pub valeur: String,
    /// Faux quand la valeur n'a pas pu être lue.
    pub connue: bool,
}

fn diagnostic_du_pc(emplacements: Option<&Emplacements>) -> DiagnosticPc {
    let lieux: Vec<(UsageDisque, &Path)> = emplacements
        .map(|e| vec![(UsageDisque::Donnees, e.racine.as_path())])
        .unwrap_or_default();
    let releve = diagnostic::relever(&lieux, None);
    let conseil = releve
        .adaptateurs
        .as_deref()
        .and_then(|cartes| cartes.iter().find(|carte| carte.rapide).or_else(|| cartes.first()))
        .filter(|carte| carte.memoire_dediee > 0 && carte.memoire_dediee < VRAM_CONSEIL_MAX)
        .map(|carte| {
            let go = carte.memoire_dediee as f64 / (1u64 << 30) as f64;
            texte_avec("diagnostic.conseil_vram", &[("vram_go", &decimales_sans_zero(go, 1))])
        });
    let mut lignes: Vec<LigneDiagnostic> = releve
        .lignes()
        .into_iter()
        .map(|ligne| LigneDiagnostic {
            libelle: ligne.libelle,
            valeur: ligne.valeur,
            connue: ligne.connue,
        })
        .collect();
    if let Some(config) = emplacements.and_then(|emplacements| emplacements.config.as_ref()) {
        let ecran = releve.ecran.map(|ecran| (ecran.largeur, ecran.hauteur));
        lignes.extend(lignes_de_rendu(config, ecran));
    }
    DiagnosticPc { lignes, conseil }
}

/// Lignes « Rendu · <profil> » : l'aperçu de la taille de rendu de chaque profil valide de la racine
/// ([`jlvi_core::rendu::apercu_du_profil`], `settings.ini` de chaque copie relu en lecture seule). Aucune ligne si le
/// dossier des profils ne se lit pas : la page Profils dit déjà pourquoi.
fn lignes_de_rendu(config: &Config, ecran: Option<(u32, u32)>) -> Vec<LigneDiagnostic> {
    let Ok(lecture) = profils::lire_dossier(&config.dossier_profils(), Some(&config.racine)) else {
        return Vec::new();
    };
    lecture
        .profils
        .iter()
        .map(|profil| LigneDiagnostic {
            libelle: texte_avec("diagnostic.rendu.libelle", &[("profil", &profil.nom)]),
            valeur: rendu::apercu_du_profil(profil, config, ecran).texte(),
            connue: true,
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Journal du lanceur : jlvi.log
// ---------------------------------------------------------------------------------------------------------------

/// La fin de `jlvi.log`, pour la page Journal.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct JournalDuLanceur {
    /// Chemin de `jlvi.log`, pour l'affichage.
    pub fichier: String,
    pub present: bool,
    /// Actions, de la plus récente à la plus ancienne.
    pub entrees: Vec<EntreeJournal>,
    /// Des actions plus anciennes restent dans le fichier sans être rendues.
    pub plus_anciennes: bool,
}

/// Une action de `jlvi.log`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EntreeJournal {
    /// Date et heure de l'action, vide pour une ligne sans horodatage.
    pub quand: String,
    /// Sorte d'action, d'après le début du message : `refus`, `lancement`, `fin`, `copie`, `suppression`, `autre`.
    pub genre: &'static str,
    /// Le message, lignes de suite comprises.
    pub message: String,
}

fn actions_du_lanceur(emplacements: &Emplacements) -> Result<JournalDuLanceur, String> {
    let chemin = emplacements.journal_lanceur();
    let fichier = chemin.display().to_string();
    let (texte, coupe_au_debut) = match lire_fin(&chemin, FENETRE_JOURNAL_LANCEUR) {
        Ok(lu) => lu,
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => {
            return Ok(JournalDuLanceur {
                fichier,
                present: false,
                entrees: Vec::new(),
                plus_anciennes: false,
            });
        }
        Err(erreur) => return Err(erreur_lecture(&chemin, &erreur)),
    };
    let mut entrees = entrees_du_journal(&journal::lignes_completes(&texte));
    let mut plus_anciennes = coupe_au_debut;
    if entrees.len() > ENTREES_JOURNAL_MAX {
        entrees.drain(..entrees.len() - ENTREES_JOURNAL_MAX);
        plus_anciennes = true;
    }
    entrees.reverse();
    Ok(JournalDuLanceur {
        fichier,
        present: true,
        entrees,
        plus_anciennes,
    })
}

/// Regroupe les lignes complètes de `jlvi.log` en entrées : `AAAA-MM-JJ HH:MM:SS  message`, puis ses lignes de suite
/// décalées (`journal::JournalLanceur::ajouter_a`). Des lignes de suite sans leur entrée (début de la fenêtre lue)
/// sont laissées de côté.
fn entrees_du_journal(lignes: &[&str]) -> Vec<EntreeJournal> {
    const LARGEUR_HORODATAGE: usize = 19;
    let marge = " ".repeat(LARGEUR_HORODATAGE + 2);
    let mut entrees: Vec<EntreeJournal> = Vec::new();
    for &ligne in lignes {
        if let Some(suite) = ligne.strip_prefix(marge.as_str()) {
            if let Some(derniere) = entrees.last_mut() {
                derniere.message.push('\n');
                derniere.message.push_str(suite);
            }
            continue;
        }
        if ligne.trim().is_empty() {
            continue;
        }
        let (quand, message) = match horodatage_du_journal(ligne) {
            Some(quand) => (quand, &ligne[LARGEUR_HORODATAGE + 2..]),
            None => (String::new(), ligne),
        };
        entrees.push(EntreeJournal {
            quand,
            genre: genre_action(message),
            message: message.to_owned(),
        });
    }
    entrees
}

/// `AAAA-MM-JJ HH:MM:SS  ` en tête de ligne → « JJ/MM/AAAA à HH:MM:SS ».
fn horodatage_du_journal(ligne: &str) -> Option<String> {
    let o = ligne.as_bytes();
    let chiffres = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18];
    let forme = o.len() > 21
        && chiffres.iter().all(|&k| o[k].is_ascii_digit())
        && o[4] == b'-'
        && o[7] == b'-'
        && o[10] == b' '
        && o[13] == b':'
        && o[16] == b':'
        && &o[19..21] == b"  ";
    forme.then(|| {
        texte_avec(
            "unite.date_heure",
            &[
                ("date", &format!("{}/{}/{}", &ligne[8..10], &ligne[5..7], &ligne[0..4])),
                ("heure", &ligne[11..19]),
            ],
        )
    })
}

/// Sorte d'une action, d'après le début fixe des modèles `journal.action.*` (le texte avant leur premier paramètre),
/// dans chaque langue ([`textes::modeles`]) : une ligne écrite en anglais se classe aussi quand JLVI parle français.
fn genre_action(message: &str) -> &'static str {
    const GENRES: [(&str, &str); 5] = [
        ("journal.action.refus", "refus"),
        ("journal.action.lancement", "lancement"),
        ("journal.action.fin", "fin"),
        ("journal.action.copie", "copie"),
        ("journal.action.suppression", "suppression"),
    ];
    for (cle, genre) in GENRES {
        for modele in textes::modeles(cle) {
            let debut = modele.split('{').next().unwrap_or_default();
            if !debut.is_empty() && message.starts_with(debut) {
                return genre;
            }
        }
    }
    "autre"
}

// ---------------------------------------------------------------------------------------------------------------
// Chauffe des shaders : le dernier journal de partie
// ---------------------------------------------------------------------------------------------------------------

/// La chauffe des shaders lue dans le dernier journal de partie.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ChauffeShaders {
    /// Nom du journal lu, absent s'il n'y en a aucun.
    pub journal: Option<String>,
    /// `shaders.chauffe.journal` : journal, profil, date.
    pub sous_titre: Option<String>,
    /// `chaud`, `froid` ou `inconnu`.
    pub verdict: &'static str,
    /// Phrase française de `journal::texte_chauffe`, ou `shaders.chauffe.aucun_journal`.
    pub texte: String,
    /// `shaders.chauffe.refaits` : pipelines de la file déjà refaits au dernier compte.
    pub refaits: Option<String>,
    /// La même part, en % entier, pour la barre.
    pub pourcent_refaits: Option<u8>,
    /// `shaders.chauffe.releve` : dernier `listed=` lu.
    pub releve: Option<String>,
    /// `shaders.chauffe.ligne_en_cours` quand la dernière ligne, sans fin de ligne, a été laissée de côté.
    pub ligne_en_cours: Option<String>,
}

/// Lecture en cours d'un journal de partie par la page Shaders : sa suite seulement est lue à chaque relecture.
struct ChauffeSuivie {
    chemin: PathBuf,
    suite: SuiteDuJournal,
    suivi: SuiviChauffe,
    /// Dernier `listed=` lu jusqu'ici.
    releve: Option<u64>,
}

impl ChauffeSuivie {
    fn nouvelle(chemin: PathBuf) -> Self {
        Self {
            chemin,
            suite: SuiteDuJournal::nouvelle(),
            suivi: SuiviChauffe::nouveau(),
            releve: None,
        }
    }

    /// Lit la suite du journal (au plus ses [`journal::TAILLE_MAX_CHAUFFE`] premiers octets en tout).
    fn lire(&mut self) -> io::Result<u64> {
        let (suivi, releve) = (&mut self.suivi, &mut self.releve);
        self.suite.lire(&self.chemin, journal::TAILLE_MAX_CHAUFFE, |ligne| {
            suivi.lire(ligne);
            if let Some(listes) = shaders::dernier_releve(std::iter::once(ligne)) {
                *releve = Some(listes);
            }
        })
    }
}

/// Lectures en cours de la page Shaders, des plus récentes aux plus anciennes, au plus [`JOURNAUX_SUIVIS`].
static CHAUFFES_SUIVIES: Mutex<Vec<ChauffeSuivie>> = Mutex::new(Vec::new());

/// L'état de la chauffe de `chemin`, d'après sa suite seulement : la lecture reprend à la position mémorisée par la
/// relecture précédente (toutes les 5 s pendant la partie), jamais au début. Un journal plus court que ce qui en a
/// été lu (remplacé) est relu depuis son début.
fn chauffe_suivie(chemin: &Path) -> io::Result<(journal::EtatChauffe, Option<u64>, bool)> {
    let mut suivies = CHAUFFES_SUIVIES.lock().unwrap_or_else(PoisonError::into_inner);
    let mut lecture = match suivies.iter().position(|suivie| suivie.chemin == chemin) {
        Some(rang) => suivies.remove(rang),
        None => ChauffeSuivie::nouvelle(chemin.to_path_buf()),
    };
    match lecture.lire() {
        Ok(_) => {}
        Err(erreur) if erreur.kind() == io::ErrorKind::InvalidData => {
            lecture = ChauffeSuivie::nouvelle(chemin.to_path_buf());
            lecture.lire()?;
        }
        Err(erreur) => return Err(erreur),
    }
    let rendu = (lecture.suivi.etat(), lecture.releve, lecture.suite.ligne_en_cours());
    suivies.insert(0, lecture);
    suivies.truncate(JOURNAUX_SUIVIS);
    Ok(rendu)
}

fn chauffe(emplacements: &Emplacements) -> Result<ChauffeShaders, String> {
    let dossier = &emplacements.journaux;
    let dernier = dernier_journal_de_partie(dossier).map_err(|erreur| erreur_lecture(dossier, &erreur))?;
    let Some((nom, lu)) = dernier else {
        return Ok(ChauffeShaders {
            journal: None,
            sous_titre: None,
            verdict: "inconnu",
            texte: texte_avec(
                "shaders.chauffe.aucun_journal",
                &[("dossier", &dossier.display().to_string())],
            ),
            refaits: None,
            pourcent_refaits: None,
            releve: None,
            ligne_en_cours: None,
        });
    };
    let chemin = dossier.join(&nom);
    let (etat, releve, coupe) = chauffe_suivie(&chemin).map_err(|erreur| erreur_lecture(&chemin, &erreur))?;
    let (date, heure) = date_et_heure(lu.horodatage);
    let refaits = etat
        .file_annoncee
        .filter(|&file| file > 0)
        .zip(etat.restants)
        .map(|(file, restants)| (file, file.saturating_sub(restants)));
    let pourcent_refaits = refaits.map(|(file, faits)| ((u64::from(faits) * 100) / u64::from(file)).min(100) as u8);
    Ok(ChauffeShaders {
        sous_titre: Some(texte_avec(
            "shaders.chauffe.journal",
            &[
                ("journal", &nom),
                ("profil", &lu.profil),
                ("date", &date),
                ("heure", &heure),
            ],
        )),
        journal: Some(nom),
        verdict: match etat.verdict {
            VerdictChauffe::Chaud => "chaud",
            VerdictChauffe::Froid => "froid",
            VerdictChauffe::Inconnu => "inconnu",
        },
        texte: journal::texte_chauffe(&etat),
        refaits: refaits.zip(pourcent_refaits).map(|((file, faits), pourcent)| {
            texte_avec(
                "shaders.chauffe.refaits",
                &[
                    ("fait", &bilan::entier_fr(i64::from(faits))),
                    ("total", &bilan::entier_fr(i64::from(file))),
                    ("pourcent", &pourcent.to_string()),
                ],
            )
        }),
        pourcent_refaits,
        releve: releve.map(|releve| {
            texte_avec(
                "shaders.chauffe.releve",
                &[("releve", &bilan::entier_fr(i64::try_from(releve).unwrap_or(i64::MAX)))],
            )
        }),
        ligne_en_cours: coupe.then(|| texte("shaders.chauffe.ligne_en_cours")),
    })
}

/// Le journal de partie le plus récent du dossier, d'après l'heure et le rang de son nom (jamais la date du
/// fichier). Un dossier absent n'en contient aucun.
fn dernier_journal_de_partie(dossier: &Path) -> io::Result<Option<(String, NomJournalPartie)>> {
    let entrees = match fs::read_dir(dossier) {
        Ok(entrees) => entrees,
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(erreur) => return Err(erreur),
    };
    let mut dernier: Option<(String, NomJournalPartie)> = None;
    for entree in entrees {
        let entree = entree?;
        if !entree.file_type()?.is_file() {
            continue;
        }
        let Ok(nom) = entree.file_name().into_string() else {
            continue;
        };
        if !nom_de_journal_permis(&nom) {
            continue;
        }
        let Some(lu) = journal::lire_nom_journal_partie(&nom) else {
            continue;
        };
        let plus_recent = dernier
            .as_ref()
            .is_none_or(|(_, d)| (d.horodatage, d.rang) < (lu.horodatage, lu.rang));
        if plus_recent {
            dernier = Some((nom, lu));
        }
    }
    Ok(dernier)
}

// ---------------------------------------------------------------------------------------------------------------
// Mise en forme
// ---------------------------------------------------------------------------------------------------------------

/// Texte d'un fichier lu, prêt à afficher : caractères de contrôle remplacés, longueur bornée (règle S12).
fn affichable(valeur: &str, longueur_max: usize) -> String {
    valeur
        .chars()
        .take(longueur_max)
        .map(|c| if c.is_control() { '\u{FFFD}' } else { c })
        .collect()
}

/// Nombre fini d'une cellule (`24.46`).
fn nombre(valeur: &str) -> Option<f64> {
    valeur.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Entier d'une cellule (`153`, ou `153.0`).
fn entier(valeur: &str) -> Option<i64> {
    valeur.parse::<i64>().ok().or_else(|| {
        nombre(valeur)
            .filter(|x| x.fract() == 0.0 && x.abs() < 9.0e15)
            .map(|x| x as i64)
    })
}

/// Durée en minutes et secondes : « 2 min 33 s ».
fn duree(secondes: i64) -> String {
    texte_avec(
        "unite.minutes_secondes",
        &[
            ("minutes", &bilan::entier_fr(secondes.div_euclid(60))),
            ("secondes", &format!("{:02}", secondes.rem_euclid(60))),
        ],
    )
}

/// « JJ/MM/AAAA » et « HH:MM » d'un horodatage.
fn date_et_heure(horodatage: Horodatage) -> (String, String) {
    let t = horodatage.pour_journal(); // AAAA-MM-JJ HH:MM:SS
    (format!("{}/{}/{}", &t[8..10], &t[5..7], &t[0..4]), t[11..16].to_owned())
}

/// « JJ/MM/AAAA à HH:MM ».
fn date_heure(horodatage: Horodatage) -> String {
    let (date, heure) = date_et_heure(horodatage);
    texte_avec("unite.date_heure", &[("date", &date), ("heure", &heure)])
}

/// `world_entered_utc` (`AAAA-MM-JJTHH:MM:SS`) → « JJ/MM/AAAA à HH:MM (UTC) » ; vide si la forme diffère.
fn date_utc(valeur: &str) -> String {
    let o = valeur.as_bytes();
    let forme = o.len() >= 16
        && [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15]
            .iter()
            .all(|&k| o[k].is_ascii_digit())
        && o[4] == b'-'
        && o[7] == b'-'
        && o[10] == b'T'
        && o[13] == b':';
    if !forme {
        return String::new();
    }
    texte_avec(
        "bilans.date_utc",
        &[
            (
                "date",
                &format!("{}/{}/{}", &valeur[8..10], &valeur[5..7], &valeur[0..4]),
            ),
            ("heure", &valeur[11..16]),
        ],
    )
}

/// Nombre à `n` décimales, dans la langue des textes ([`nombres`]) : 24.7 → « 24,70 » ou « 24.70 ».
fn decimales_fr(x: f64, n: usize) -> String {
    let brut = format!("{:.*}", n, x.abs());
    let signe = if x < 0.0 && brut.bytes().any(|o| matches!(o, b'1'..=b'9')) {
        "-"
    } else {
        ""
    };
    nombres::nombre(&format!("{signe}{brut}"))
}

/// Comme [`decimales_fr`], sans décimales nulles : 8.0 → « 8 », 7.5 → « 7,5 » ou « 7.5 ».
fn decimales_sans_zero(x: f64, n: usize) -> String {
    let texte = decimales_fr(x, n);
    match texte.split_once(nombres::separateur_decimal()) {
        Some((entiere, fraction)) if fraction.bytes().all(|o| o == b'0') => entiere.to_owned(),
        _ => texte,
    }
}

/// Écart signé à deux décimales : « +0,38 », « -1,80 », « 0,00 ».
fn ecart_fr(ecart: f64) -> String {
    let texte = decimales_fr(ecart, 2);
    if ecart > 0.0 && texte.bytes().any(|o| matches!(o, b'1'..=b'9')) {
        format!("+{texte}")
    } else {
        texte
    }
}

#[cfg(test)]
mod tests;
