//! Commandes des pages Jouer et Profils : la fenêtre branchée sur le vrai lanceur.
//!
//! Le déroulé d'un essai à blanc et d'une partie est celui de `jlvi-launcher.exe`, appelé par
//! [`jlvi_cli::jouer_avec_suivi`] : mêmes gardes, même copie des sauvegardes et même instantané, même lancement, même
//! surveillance, même bilan et même ligne de `parties.csv`. Ce module n'en recopie rien : il garde ce que le [`Suivi`]
//! lui donne, sous une forme que la page affiche telle quelle (textes déjà en français, nombres déjà mis en forme).
//!
//! | Commande | Permission | Ce qu'elle fait |
//! |---|---|---|
//! | [`textes_jouer_profils`] | `allow-textes-jouer-profils` | textes de `fr.json` des deux pages ([`CLES_PAGES`]) |
//! | [`lister_profils`] | `allow-lister-profils` | profils valides de `<racine>\profils`, et fichiers refusés avec leur raison |
//! | [`essayer_profil`] | `allow-essayer-profil` | essai à blanc : les 12 gardes avec leur verdict, puis ce qui serait lancé ; rien n'est lancé ni écrit |
//! | [`lancer_partie`] | `allow-lancer-partie` | `jouer` en tâche de fond, sans bloquer la fenêtre, une partie à la fois ; en mode sans échec si la page le demande (`--sans-echec`) |
//! | [`etat_partie`] | `allow-etat-partie` | la partie en cours, ou la dernière de cette session |
//! | [`bilan_derniere_partie`] | `allow-bilan-derniere-partie` | bilan de la partie de la session, sinon du journal de partie le plus récent |
//!
//! Aucune commande ne prend de chemin ni de programme à lancer : la page donne au plus un nom de profil, cherché parmi
//! les profils de la racine comme `--profil`, et le choix « Jouer quand même », que seul le refus des shaders laisse
//! passer ([`Verifications::jouer_quand_meme_possible`], comme `--jouer-quand-meme`). Pendant la partie, la fenêtre est
//! réduite, puis ramenée à la fin. Fermer JLVI ne ferme pas le jeu (S11) ; fermer la fenêtre pendant le travail du
//! lanceur hors du jeu (copie de sécurité avant le lancement, bilan après la fin) demande confirmation
//! ([`evenement_fenetre`]).

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use jlvi_cli::{CODE_ERREUR, CODE_SUCCES, DOSSIER_JOURNAUX, OptionsPartie, Suivi, Systeme, jouer_avec_suivi};
use jlvi_core::bilan::{self, Mesure, Resultat};
use jlvi_core::config::{self, Config};
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::environnement::{self, Lancement, Origine};
use jlvi_core::gardes::{self, EtatPc, Garde, Statut, Verifications};
use jlvi_core::journal::{self, EtatChauffe, Horodatage};
use jlvi_core::lancement::{self, EtatJournal, Fin};
use jlvi_core::machine::recherche;
use jlvi_core::profils::{self, LectureProfils, Profil};
use jlvi_core::protocole_lab;
use jlvi_core::reglages;
use jlvi_core::sauvegardes;
use jlvi_core::textes::{texte, texte_avec};
use serde::Serialize;
use tauri::Manager;

use crate::commandes_partie::{ProcessusJeu, ProcessusPartage};

/// Textes de `fr.json` affichés par les pages Jouer et Profils (`ui\src\pages\`), rendus par [`textes_jouer_profils`].
/// Un test vérifie que chacune existe, et que les pages n'en demandent pas d'autre.
pub const CLES_PAGES: &[&str] = &[
    "app.nom",
    "app.navigation",
    "app.reseau",
    "onglet.jouer",
    "onglet.profils",
    "commun.annuler",
    "commun.aucun",
    "unite.minutes_secondes",
    "unite.heures_minutes",
    "unite.pourcent",
    "unite.ms",
    "jouer.profil",
    "jouer.paquet",
    "jouer.sauvegardes",
    "jouer.image",
    "jouer.shaders",
    "jouer.verifications",
    "jouer.exe_empreinte",
    "jouer.paquet_conforme",
    "jouer.une_copie",
    "jouer.vraies_protegees",
    "jouer.bouton_jouer",
    "jouer.bouton_essai",
    "jouer.bouton_jouer_quand_meme",
    "jouer.bouton_sans_echec",
    "jouer.aide_sans_echec",
    "jouer.rendu",
    "jouer.bouton_grise",
    "jouer.code_tiers",
    "jouer.aucune_partie",
    "jouer.compte.conformes",
    "jouer.compte.avertissements",
    "jouer.compte.refus",
    "jouer.verdict_permis",
    "jouer.verdict_avertissement",
    "jouer.verdict_quand_meme",
    "jouer.pendant_partie",
    "jouer.une_seule_partie",
    "jouer.verification_en_cours",
    "jouer.mediane_plus_lent",
    "verif.administrateur",
    "bilan.libelle.vraies_ips",
    "bilan.libelle.blocs",
    "bilan.libelle.tenue",
    "bilan.libelle.pire_image",
    "bilan.libelle.fenetre",
    "bilan.affichage.fenetre_non_notee",
    "bilan.shaders_non_prets",
    "confirmation.jouer_quand_meme.titre",
    "confirmation.jouer_quand_meme.bouton",
    "confirmation.sans_echec.titre",
    "confirmation.sans_echec.texte",
    "confirmation.sans_echec.bouton",
    "partie.lancement",
    "partie.en_cours",
    "partie.journal",
    "partie.fermer_jlvi",
    "partie.terminee",
    "partie.refusee",
    "partie.en_cours_ailleurs",
    "partie.deroule",
    "partie.alertes",
    "partie.synchro_f10",
    "essai.fin",
    "essai.arret_ici",
    "essai.variables",
    "essai.commande",
    "essai.dossier_travail",
    "essai.journal",
    "essai.variables_effacees",
    "essai.colonne.variable",
    "essai.colonne.valeur",
    "essai.colonne.origine",
    "essai.origine.profil",
    "essai.origine.reglage",
    "essai.origine.jlvi",
    "avertissement.code_tiers",
    "prereglage.titre",
    "profils.titre",
    "profils.liste",
    "profils.par_defaut",
    "profils.refuse",
    "profils.refuses_titre",
    "profils.aucun",
    "profils.lecture_seule",
    "profils.jeu_voit_copie",
    "profils.famille",
    "profils.options_connues",
    "profils.source_protegee",
    "profils.dossiers_proteges",
    "profils.racine",
    "profils.section_lancement",
    "profils.libelle.dossier",
    "profils.libelle.exe",
    "profils.libelle.couche",
    "profils.couche_inconnue",
    "profils.libelle.empreinte",
    "profils.libelle.dll",
    "profils.libelle.copie",
    "profils.libelle.jeu",
    "profils.libelle.cache",
    "profils.libelle.travail",
    "profils.libelle.variables",
    "profils.libelle.arguments",
    "profils.libelle.seuil",
    "profils.libelle.notes",
    "profils.dll_aide",
    // Testeurs du PortWatch Lab (fiche du profil).
    "protocole_lab.titre",
    "protocole_lab.aide",
    "protocole_lab.choix_upscaler",
    "protocole_lab.bouton_rt_active",
    "protocole_lab.bouton_rt_coupe",
    "preparation_lab.titre",
    "preparation_lab.aide",
    "preparation_lab.bouton",
    "profils.dll_non_relevees",
    "profils.jeu_game_dir",
    "profils.seuil",
    "profils.jouer_avec",
    "profils.essai_titre",
    "profils.proteges_aide",
    "verif.shaders_sans_controle",
    "instantanes.titre",
    "instantanes.gardes",
    "instantanes.aucun",
];

/// Nombre d'instantanés gardés par profil, cité par la page Profils.
const INSTANTANES_GARDES: usize = jlvi_cli::INSTANTANES_GARDES;
/// Lignes de texte gardées pour une partie : les plus anciennes sont retirées au-delà.
const LIGNES_MAX: usize = 500;
/// Longueur maximale d'un nom de profil reçu de la page.
const LONGUEUR_NOM_MAX: usize = 256;

// ---------------------------------------------------------------------------------------------------------------
// Contexte et état
// ---------------------------------------------------------------------------------------------------------------

/// Relevé de l'état du PC avant un lancement ([`gardes::relever`] pour le vrai système).
pub type Releve = fn(&Profil, &Config, &mut CacheEmpreintes) -> EtatPc;

/// Ce que les commandes demandent au système ; les tests le remplacent (réglages d'une installation temporaire,
/// relevé sans la liste des processus).
#[derive(Clone)]
pub struct Contexte {
    /// `jlvi.json` lu par les commandes (`%LOCALAPPDATA%\JLVI\jlvi.json`, ou `donnees\jlvi.json` en mode portable) ;
    /// `None` si son emplacement est inconnu.
    pub config: Option<PathBuf>,
    /// Relevé de l'état du PC donné à `jlvi_cli`.
    pub relever: Releve,
    /// Verrou de partie, commun à la fenêtre et à la ligne de commande ([`jlvi_core::verrou::NOM_VERROU_PARTIE`]) :
    /// une seule partie à la fois, d'où qu'elle soit lancée. Les tests, qui jouent en parallèle, ont chacun le leur.
    pub verrou_partie: String,
}

impl Contexte {
    /// Le vrai système, comme `jlvi-launcher.exe` sans `--config`.
    pub fn reel() -> Self {
        Self {
            config: config::fichier_config_par_defaut(),
            relever: gardes::relever,
            verrou_partie: jlvi_core::verrou::NOM_VERROU_PARTIE.to_owned(),
        }
    }

    pub(crate) fn charger_config(&self) -> Result<Config, String> {
        let fichier = self
            .config
            .as_deref()
            .ok_or_else(|| texte("profils.config_introuvable"))?;
        Config::charger_ou_defaut(fichier).map_err(|erreur| erreur.texte())
    }

    /// `essai` ou `jouer` de `jlvi_cli`, avec ce contexte pour système.
    fn jouer(
        &self,
        options: &OptionsPartie,
        sortie: &mut dyn Write,
        erreur: &mut dyn Write,
        suivi: &mut dyn Suivi,
    ) -> u8 {
        let relever = self.relever;
        // L'élévation réelle : la fenêtre a déjà refusé l'administrateur au démarrage, jlvi_cli la relit avant tout.
        let systeme = Systeme {
            config_par_defaut: self.config.clone(),
            relever: &relever,
            verrou_partie: &self.verrou_partie,
            est_eleve: jlvi_core::diagnostic::est_eleve,
        };
        jouer_avec_suivi(options, &systeme, sortie, erreur, suivi)
    }
}

/// Ce que la fenêtre fait pendant une partie : réduite au lancement du jeu, ramenée à la fin.
pub trait Fenetre: Send {
    fn reduire(&self);
    fn ramener(&self);
}

/// La fenêtre principale de Tauri.
struct FenetreTauri(tauri::WebviewWindow);

impl Fenetre for FenetreTauri {
    fn reduire(&self) {
        let _ = self.0.minimize();
    }

    fn ramener(&self) {
        let _ = self.0.unminimize();
    }
}

/// État gardé par Tauri : le contexte, et la partie de cette session (en cours, ou la dernière).
pub struct EtatJouer {
    /// Lu aussi par les commandes des testeurs du Lab (`commandes_lab`).
    pub(crate) contexte: Contexte,
    partie: Arc<Mutex<Option<EtatPartie>>>,
    /// Poignée du processus du jeu, prise à son lancement et rendue à sa fin : seul ce processus peut être arrêté
    /// par « Arrêter le jeu… » ([`crate::commandes_partie`]).
    processus: ProcessusPartage,
}

impl EtatJouer {
    /// L'état du vrai lanceur.
    pub fn reel() -> Self {
        Self::avec(Contexte::reel())
    }

    pub fn avec(contexte: Contexte) -> Self {
        Self {
            contexte,
            partie: Arc::default(),
            processus: Arc::default(),
        }
    }

    /// Le contexte des commandes (réglages lus, relevé du PC).
    pub(crate) fn contexte(&self) -> &Contexte {
        &self.contexte
    }

    /// La partie de cette session (en cours, ou la dernière), comme [`etat_partie`].
    pub(crate) fn partie_courante(&self) -> Option<EtatPartie> {
        instantane_partie(self)
    }

    /// Le processus du jeu lancé par la partie en cours : `None` avant son lancement et après sa fin, l'erreur si sa
    /// poignée n'a pas pu être prise.
    pub(crate) fn processus_du_jeu(&self) -> Option<Result<Arc<ProcessusJeu>, String>> {
        verrouiller(&self.processus).clone()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Vues rendues à la page
// ---------------------------------------------------------------------------------------------------------------

/// Une ligne de texte de `jlvi-launcher.exe` (sortie ou erreur).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LigneVue {
    pub texte: String,
    /// Vrai pour la sortie d'erreur.
    pub erreur: bool,
}

/// Verdict d'une garde.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerdictVue {
    /// Identifiant stable de la garde (`administrateur`, `jeu_ouvert`…).
    pub garde: &'static str,
    /// Règles du cahier des charges (`S2`, `S9`…), vide pour les shaders.
    pub regle: &'static str,
    /// `permis`, `avertissement` ou `refus`.
    pub statut: &'static str,
    /// « OK », « Avertissement » ou « Refus ».
    pub libelle_statut: String,
    pub texte: String,
    pub aide: Option<String>,
}

/// Une variable qui serait posée pour la couche.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VariableVue {
    pub nom: String,
    pub valeur: String,
    /// `profil`, `reglage` ou `jlvi`.
    pub origine: &'static str,
}

/// Ce qui serait lancé (essai à blanc).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LancementVue {
    /// Exe et arguments sur une ligne, comme dans le journal.
    pub commande: String,
    pub exe: String,
    pub dossier_de_travail: String,
    pub donnees: String,
    pub cache: String,
    pub variables: Vec<VariableVue>,
    pub effacees: Vec<String>,
    pub code_tiers: Vec<String>,
    /// Avertissements des variables à risque allumées (`LARP_WEATHER_FIX=1` : perte de la carte graphique), déjà dans
    /// la langue des textes ; vide d'ordinaire.
    pub risques: Vec<String>,
    pub journal_prevu: Option<String>,
}

/// Résultat d'un essai à blanc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EssaiVue {
    /// Nom du profil, tel qu'enregistré.
    pub profil: Option<String>,
    pub libelle: Option<String>,
    /// Les 12 gardes, dans l'ordre.
    pub verdicts: Vec<VerdictVue>,
    pub conformes: usize,
    pub avertissements: usize,
    pub refus: usize,
    /// « Jouer » serait permis : aucun refus, lancement préparé.
    pub jouer_permis: bool,
    /// Le seul refus est celui des shaders : « Jouer quand même… » est proposé.
    pub quand_meme_possible: bool,
    /// Texte de la confirmation de « Jouer quand même… ».
    pub confirmation: Option<String>,
    /// Ce qui arrête l'essai : premier refus, lancement impossible à préparer, profil inconnu…
    pub raison: Option<String>,
    pub lancement: Option<LancementVue>,
    /// Texte complet, comme `jlvi-launcher.exe essai`.
    pub lignes: Vec<LigneVue>,
    pub code: u8,
}

/// Fin du jeu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FinVue {
    /// Code de sortie affiché (`0`, `0xC0000005`).
    pub code: String,
    pub normale: bool,
    pub diagnostic: Vec<String>,
    /// Raccourci de réparation de la cause ([`raccourci_de_reparation`]) ; `None` s'il n'y en a pas.
    pub raccourci: Option<RaccourciVue>,
}

/// Raccourci de réparation montré sous le diagnostic de fin (repris de vodka 0.7.0, qui propose de réparer Direct3D 12
/// ou de choisir un dossier du jeu pris en charge quand le démarrage échoue) : un bouton qui ouvre la page de la
/// fenêtre où agir. Il ne change rien lui-même.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RaccourciVue {
    /// Identifiant de la page dans `ui\src\pages` (`dependances`, `parametres`, `diagnostic`).
    pub page: &'static str,
    /// Libellé du bouton.
    pub libelle: String,
}

/// Raccourci de réparation d'une cause de fin : Dépendances pour le runtime D3D12 refusé (`D3D12Core.dll` du paquet),
/// Paramètres pour une version de l'exe du jeu que la couche ne connaît pas (champ `jeu` du profil), Diagnostic pour le
/// fichier d'échange trop petit ; aucun pour les autres causes.
pub fn raccourci_de_reparation(cause: lancement::Cause) -> Option<RaccourciVue> {
    let (page, cle) = match cause {
        lancement::Cause::RuntimeD3d12Invalide => ("dependances", "sortie.raccourci.dependances"),
        lancement::Cause::VersionDuJeu => ("parametres", "sortie.raccourci.parametres"),
        lancement::Cause::FichierEchange => ("diagnostic", "sortie.raccourci.diagnostic"),
        _ => return None,
    };
    Some(RaccourciVue {
        page,
        libelle: texte(cle),
    })
}

/// Avancement de la préparation des shaders pendant la partie, tel que la console le dit au même moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChauffeVue {
    /// Dernière ligne dite : « Préparation des shaders : N restants sur M… », puis « Shaders prêts… ».
    pub texte: String,
    /// Pipelines à refaire annoncés au démarrage.
    pub total: Option<u32>,
    /// Pipelines encore en création au dernier compte lu (aucun compte juste après l'annonce : tous restent à faire).
    pub restants: Option<u32>,
    /// Toute la file est faite (compte à 0, ligne `every queued one is made`, ou rien à refaire).
    pub prets: bool,
}

/// Alerte de la surveillance des dossiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AlerteVue {
    pub texte: String,
    /// Le jeu ou le paquet a changé (S7).
    pub rouge: bool,
}

/// Chiffres d'une partie mesurée, mis en forme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MesureVue {
    pub duree: String,
    pub vraies_ips: String,
    pub mediane: String,
    pub plus_lent: String,
    pub tenue_pct: i64,
    pub pire_ms: String,
    pub fenetre: Option<String>,
    pub blocs: usize,
}

/// Bilan d'une partie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BilanVue {
    /// Nom du journal.
    pub journal: String,
    pub profil: Option<String>,
    /// Début de la partie, « 10/12/2026 à 12:51 », lu dans le nom du journal.
    pub date: Option<String>,
    /// « Dernière partie — … mesurées », pour une partie mesurée.
    pub titre: Option<String>,
    /// Texte du bilan, comme `jlvi-launcher.exe bilan` (titre, puis détails).
    pub lignes: Vec<String>,
    pub mesure: Option<MesureVue>,
    pub shaders_non_prets: bool,
    /// Le jeu écrit encore dans ce journal (partie lancée hors de cette fenêtre) : pas de bilan avant la fin.
    pub en_cours: bool,
}

/// Réglages changés en jeu (menu F10), relus par JLVI : ce qui est passé dans le profil, ce qui est écarté.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SynchroVue {
    pub profil: String,
    /// Le profil a changé.
    pub profil_modifie: bool,
    /// Le fichier, ou une variable, a été refusé.
    pub refus: bool,
    /// Le compte rendu, comme la console le dit.
    pub lignes: Vec<String>,
}

/// Une partie lancée par [`lancer_partie`], telle que la page la suit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EtatPartie {
    pub profil: String,
    pub quand_meme: bool,
    /// Demande de la partie, en secondes depuis 1970.
    pub debut_unix: u64,
    /// Lancement du jeu, en secondes depuis 1970.
    pub lancee_unix: Option<u64>,
    /// Le déroulé n'est pas fini (vérifications, partie ou bilan).
    pub en_cours: bool,
    pub verdicts: Vec<VerdictVue>,
    pub pid: Option<u32>,
    pub journal: Option<String>,
    /// Taille du journal en Mo, mise en forme (« 3,1 »).
    pub journal_taille_mo: Option<String>,
    /// Avancement de la préparation des shaders, mis à jour pendant la partie.
    pub chauffe: Option<ChauffeVue>,
    pub fin: Option<FinVue>,
    pub alertes: Vec<AlerteVue>,
    pub bilan: Option<BilanVue>,
    /// Réglages changés en jeu (menu F10) reportés dans le profil, ou refusés ([`jlvi_core::synchro_f10`]).
    pub synchro_f10: Option<SynchroVue>,
    /// Refus avant le lancement : rien n'a été lancé.
    pub refus: Option<String>,
    /// Arrêt sur une erreur ou un refus plus tardif.
    pub arret: Option<String>,
    /// Code de sortie de `jouer` (0 à 5), à la fin du déroulé.
    pub code: Option<u8>,
    pub lignes: Vec<LigneVue>,
    /// Mode diagnostic actif pour cette partie (lanceur 0.4.0) : la page Jouer le montre.
    pub mode_diagnostic: bool,
    /// Mods (script hooks) donnés à la couche pour cette partie.
    pub mods_actifs: usize,
}

impl EtatPartie {
    fn nouvelle(profil: &str, quand_meme: bool) -> Self {
        Self {
            profil: profil.to_owned(),
            quand_meme,
            debut_unix: maintenant_unix(),
            lancee_unix: None,
            en_cours: true,
            verdicts: Vec::new(),
            pid: None,
            journal: None,
            journal_taille_mo: None,
            chauffe: None,
            fin: None,
            alertes: Vec::new(),
            bilan: None,
            synchro_f10: None,
            refus: None,
            arret: None,
            code: None,
            lignes: Vec::new(),
            mode_diagnostic: false,
            mods_actifs: 0,
        }
    }
}

/// Un profil valide, pour les pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfilVue {
    pub nom: String,
    pub libelle: String,
    pub origine: Option<String>,
    pub par_defaut: bool,
    pub famille: &'static str,
    pub paquet: String,
    pub exe: String,
    pub sha256_debut: String,
    pub sha256: Option<String>,
    pub options_connues: Vec<String>,
    pub dll_attendues: Option<Vec<String>>,
    /// Version de la couche, première ligne du `BUILD.txt` du paquet ([`recherche::version_du_paquet`]) ; `None`
    /// sans `BUILD.txt` lisible.
    pub version_couche: Option<String>,
    /// Dossier du jeu écrit dans le profil ; `None` : lu dans `game-dir.txt` du paquet.
    pub jeu: Option<String>,
    pub donnees: String,
    pub source: String,
    pub dossiers_proteges: Vec<String>,
    pub cache: String,
    pub dossier_de_travail: String,
    pub prereglage: String,
    pub prereglage_description: String,
    pub seuil_pipelines: u64,
    /// Seuil mis en forme (« 50 000 »).
    pub seuil: String,
    pub variables: Vec<(String, String)>,
    pub arguments: Vec<String>,
    pub code_tiers: bool,
    /// Avertissements des variables à risque que le profil allume (`LARP_WEATHER_FIX=1` : perte de la carte
    /// graphique), déjà dans la langue des textes : la page Jouer les montre avant le lancement. Vide d'ordinaire.
    pub risques: Vec<String>,
    pub notes: Vec<String>,
    /// Noms des instantanés de la copie, du plus récent au plus ancien.
    pub instantanes: Vec<String>,
    /// Aperçu de la taille de rendu ([`jlvi_core::rendu`]) : « rendu 960x544 pour une sortie 1920x1080, échelle 0,5
    /// (DLSS) », ou le libellé TAAU quand le jeu garde sa propre mise à l'échelle.
    pub apercu_rendu: String,
    /// Protocole du PortWatch Lab ([`jlvi_core::protocole_lab`]) d'après les réglages effectifs du profil : conforme
    /// ou non, et pourquoi.
    pub protocole_lab: protocole_lab::Verification,
    /// Les mêmes points en lignes, prêtes à afficher (titre, points à corriger, points conformes, remarques).
    pub protocole_lab_lignes: Vec<String>,
}

/// Un fichier de profil refusé, avec sa raison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfilRefuse {
    pub fichier: String,
    pub raison: String,
}

/// Profils de la racine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListeProfils {
    pub racine: String,
    pub dossier: String,
    pub par_defaut: Option<String>,
    pub profils: Vec<ProfilVue>,
    pub refuses: Vec<ProfilRefuse>,
    /// Dossiers protégés communs (`jlvi.json`), en plus de ceux de chaque profil.
    pub dossiers_proteges: Vec<String>,
    /// Instantanés gardés par profil.
    pub instantanes_gardes: usize,
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes Tauri
// ---------------------------------------------------------------------------------------------------------------

/// Textes de [`CLES_PAGES`], clé par clé.
#[tauri::command]
pub fn textes_jouer_profils() -> HashMap<&'static str, String> {
    CLES_PAGES.iter().map(|cle| (*cle, texte(cle))).collect()
}

/// Profils valides et refusés de la racine.
#[tauri::command]
pub async fn lister_profils(etat: tauri::State<'_, EtatJouer>) -> Result<ListeProfils, String> {
    let contexte = etat.contexte.clone();
    en_tache_de_fond(move || lister(&contexte)).await
}

/// Essai à blanc d'un profil : rien n'est lancé ni écrit.
#[tauri::command]
pub async fn essayer_profil(etat: tauri::State<'_, EtatJouer>, profil: String) -> Result<EssaiVue, String> {
    let contexte = etat.contexte.clone();
    en_tache_de_fond(move || essayer(&contexte, &profil)).await
}

/// Lance `jouer` en tâche de fond et rend tout de suite l'état de la partie.
#[tauri::command(rename_all = "snake_case")]
pub fn lancer_partie(
    etat: tauri::State<'_, EtatJouer>,
    fenetre: tauri::WebviewWindow,
    profil: String,
    quand_meme: bool,
    sans_echec: bool,
) -> Result<EtatPartie, String> {
    lancer_avec(
        &etat,
        &profil,
        quand_meme,
        sans_echec,
        Some(Box::new(FenetreTauri(fenetre))),
    )
}

/// La partie en cours, ou la dernière de cette session ; `None` si aucune partie n'a été demandée.
#[tauri::command]
pub fn etat_partie(etat: tauri::State<'_, EtatJouer>) -> Option<EtatPartie> {
    instantane_partie(&etat)
}

/// Bilan de la dernière partie ; `None` si aucune partie n'a de journal.
#[tauri::command]
pub async fn bilan_derniere_partie(etat: tauri::State<'_, EtatJouer>) -> Result<Option<BilanVue>, String> {
    let contexte = etat.contexte.clone();
    let session = instantane_partie(&etat);
    en_tache_de_fond(move || bilan_derniere(&contexte, session)).await
}

/// Lecture ou relevé hors du fil de la fenêtre.
async fn en_tache_de_fond<T: Send + 'static>(
    travail: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

// ---------------------------------------------------------------------------------------------------------------
// Profils
// ---------------------------------------------------------------------------------------------------------------

/// Profils de `<racine>\profils` ; un dossier absent n'en contient aucun.
pub fn lister(contexte: &Contexte) -> Result<ListeProfils, String> {
    let config = contexte.charger_config()?;
    let dossier = config.dossier_profils();
    let lecture = if dossier.is_dir() {
        profils::lire_dossier(&dossier, Some(&config.racine)).map_err(|erreur| erreur.texte())?
    } else {
        LectureProfils::default()
    };
    let par_defaut = config.profil_par_defaut.clone();
    // Écran principal, lu une fois : la sortie supposée des profils qui ne la fixent pas (aperçu du rendu).
    let ecran = jlvi_core::diagnostic::ecran().map(|ecran| (ecran.largeur, ecran.hauteur));
    let profils = lecture
        .profils
        .iter()
        .map(|profil| vue_profil(profil, &config, ecran))
        .collect();
    let refuses = lecture
        .erreurs
        .iter()
        .map(|(fichier, erreur)| ProfilRefuse {
            fichier: nom_de_fichier(fichier),
            raison: erreur.texte(),
        })
        .collect();
    Ok(ListeProfils {
        racine: config.racine.display().to_string(),
        dossier: dossier.display().to_string(),
        par_defaut,
        profils,
        refuses,
        dossiers_proteges: config
            .dossiers_proteges
            .iter()
            .map(|dossier| dossier.display().to_string())
            .collect(),
        instantanes_gardes: INSTANTANES_GARDES,
    })
}

fn vue_profil(profil: &Profil, config: &Config, ecran: Option<(u32, u32)>) -> ProfilVue {
    let racine = &config.racine;
    let par_defaut = config
        .profil_par_defaut
        .as_deref()
        .is_some_and(|nom| nom.eq_ignore_ascii_case(&profil.nom));
    let identifiant = profil.prereglage_choisi().nom();
    let prereglage = reglages::Prereglage::depuis_identifiant(identifiant);
    let mut instantanes: Vec<String> = sauvegardes::lister_instantanes(racine, &profil.nom)
        .map(|liste| {
            liste
                .iter()
                .map(|instantane| nom_de_fichier(&instantane.dossier))
                .collect()
        })
        .unwrap_or_default();
    instantanes.reverse();
    let verification = protocole_lab::verifier_profil(profil, config);
    ProfilVue {
        nom: profil.nom.clone(),
        libelle: profil.libelle.clone(),
        origine: profil.origine.clone(),
        par_defaut,
        famille: profil.paquet.famille.nom(),
        paquet: profil.paquet.dossier.clone(),
        exe: profil.paquet.exe.clone(),
        sha256_debut: profil.paquet.sha256_debut.clone(),
        sha256: profil.paquet.sha256.clone(),
        options_connues: profil.paquet.options_connues.clone().unwrap_or_default(),
        dll_attendues: profil.paquet.dll_attendues.clone(),
        version_couche: recherche::version_du_paquet(Path::new(&profil.paquet.dossier)),
        jeu: profil.jeu.clone(),
        donnees: profil.chemin_donnees(racine).display().to_string(),
        source: profil.source_des_sauvegardes.clone(),
        dossiers_proteges: profil.dossiers_proteges.clone().unwrap_or_default(),
        cache: profil.chemin_cache(racine).display().to_string(),
        dossier_de_travail: profil.chemin_travail(racine).display().to_string(),
        prereglage: prereglage.map_or_else(|| identifiant.to_owned(), reglages::Prereglage::nom),
        prereglage_description: prereglage.map(reglages::Prereglage::description).unwrap_or_default(),
        seuil_pipelines: profil.seuil_pipelines(),
        seuil: entier(profil.seuil_pipelines()),
        variables: profil.variables.clone(),
        arguments: profil.arguments.clone(),
        code_tiers: profil.avec_code_tiers(),
        risques: jlvi_core::edition::avertissements_risque(
            profil
                .variables
                .iter()
                .map(|(nom, valeur)| (nom.as_str(), valeur.as_str())),
        ),
        notes: profil.notes.clone().unwrap_or_default(),
        instantanes,
        apercu_rendu: jlvi_core::rendu::apercu_du_profil(profil, config, ecran).texte(),
        protocole_lab_lignes: verification.lignes(),
        protocole_lab: verification,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Essai à blanc
// ---------------------------------------------------------------------------------------------------------------

/// Ce que l'essai reçoit du déroulé de `jlvi_cli`.
#[derive(Default)]
struct SuiviEssai {
    profil: Option<Profil>,
    verifications: Option<Verifications>,
    confirmation: Option<String>,
    lancement: Option<LancementVue>,
    raison: Option<String>,
}

impl Suivi for SuiviEssai {
    fn verifications(&mut self, profil: &Profil, verifications: &Verifications, confirmation: Option<&str>) {
        self.profil = Some(profil.clone());
        self.verifications = Some(verifications.clone());
        self.confirmation = confirmation.map(str::to_owned);
    }

    fn lancement_prepare(&mut self, lancement: &Lancement, commande: &str) {
        self.lancement = Some(vue_lancement(lancement, commande));
    }

    fn refus(&mut self, raison: &str) {
        self.raison.get_or_insert_with(|| raison.to_owned());
    }

    fn arret(&mut self, _code: u8, message: &str) {
        self.raison.get_or_insert_with(|| message.to_owned());
    }
}

/// Essai à blanc : `jlvi-launcher.exe essai --profil <profil>`, rien n'est lancé ni écrit.
pub fn essayer(contexte: &Contexte, profil: &str) -> Result<EssaiVue, String> {
    let profil = nom_de_profil(profil)?;
    let lignes = Arc::new(Mutex::new(Vec::new()));
    let mut suivi = SuiviEssai::default();
    let options = OptionsPartie {
        profil,
        config: None,
        essai: true,
        quand_meme: false,
        sans_echec: false,
    };
    let code = {
        let mut sortie = Flux::vers_liste(Arc::clone(&lignes), false);
        let mut erreur = Flux::vers_liste(Arc::clone(&lignes), true);
        let code = contexte.jouer(&options, &mut sortie, &mut erreur, &mut suivi);
        sortie.finir();
        erreur.finir();
        code
    };
    let lignes = std::mem::take(&mut *verrouiller(&lignes));
    let verdicts = suivi.verifications.as_ref().map(vues_verdicts).unwrap_or_default();
    let compter = |statut: &str| verdicts.iter().filter(|verdict| verdict.statut == statut).count();
    let (conformes, avertissements, refus) = (compter("permis"), compter("avertissement"), compter("refus"));
    let quand_meme_possible = suivi.lancement.is_some()
        && suivi
            .verifications
            .as_ref()
            .is_some_and(Verifications::jouer_quand_meme_possible);
    let mut lancement = suivi.lancement;
    if let (Some(lancement), Some(profil)) = (lancement.as_mut(), suivi.profil.as_ref())
        && let Ok(config) = contexte.charger_config()
    {
        lancement.journal_prevu = journal::prochain_journal_partie(
            config.racine.join(DOSSIER_JOURNAUX),
            profil.prefixe(),
            Horodatage::maintenant(),
        )
        .ok()
        .map(|chemin| chemin.display().to_string());
    }
    Ok(EssaiVue {
        profil: suivi.profil.as_ref().map(|profil| profil.nom.clone()),
        libelle: suivi.profil.as_ref().map(|profil| profil.libelle.clone()),
        verdicts,
        conformes,
        avertissements,
        refus,
        jouer_permis: code == CODE_SUCCES,
        quand_meme_possible,
        confirmation: suivi.confirmation.filter(|_| quand_meme_possible),
        raison: suivi.raison,
        lancement,
        lignes,
        code,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Partie en tâche de fond
// ---------------------------------------------------------------------------------------------------------------

/// Ce que la partie reçoit du déroulé de `jlvi_cli`, rangé dans l'état partagé avec les commandes.
struct SuiviPartie {
    partage: Arc<Mutex<Option<EtatPartie>>>,
    processus: ProcessusPartage,
    fenetre: Option<Box<dyn Fenetre>>,
    quand_meme: bool,
    /// Une garde a refusé : la partie n'est lancée que par « Jouer quand même » (shaders non prêts).
    refus_de_garde: bool,
    profil: Option<String>,
    reduite: bool,
}

impl SuiviPartie {
    fn modifier(&self, changement: impl FnOnce(&mut EtatPartie)) {
        modifier(&self.partage, changement);
    }
}

impl Suivi for SuiviPartie {
    fn lancement_prepare(&mut self, lancement: &Lancement, _commande: &str) {
        let diagnostic = environnement::en_mode_diagnostic(lancement);
        let mods = environnement::script_hooks_poses(lancement);
        self.modifier(|etat| {
            etat.mode_diagnostic = diagnostic;
            etat.mods_actifs = mods;
        });
    }

    fn verifications(&mut self, profil: &Profil, verifications: &Verifications, _confirmation: Option<&str>) {
        self.refus_de_garde = !verifications.jouer_permis();
        self.profil = Some(profil.nom.clone());
        let nom = profil.nom.clone();
        let verdicts = vues_verdicts(verifications);
        self.modifier(|etat| {
            etat.profil = nom;
            etat.verdicts = verdicts;
        });
    }

    fn refus(&mut self, raison: &str) {
        let raison = raison.to_owned();
        self.modifier(|etat| etat.refus = Some(raison));
    }

    fn arret(&mut self, _code: u8, message: &str) {
        let message = message.to_owned();
        self.modifier(|etat| etat.arret = Some(message));
    }

    fn partie_lancee(&mut self, pid: u32, journal: &Path) {
        // Poignée prise pendant que le lancement tient encore le processus : c'est bien le jeu lancé ici.
        *verrouiller(&self.processus) = Some(ProcessusJeu::ouvrir(pid).map(Arc::new));
        let journal = journal.display().to_string();
        self.modifier(|etat| {
            etat.pid = Some(pid);
            etat.journal = Some(journal);
            etat.lancee_unix = Some(maintenant_unix());
        });
        if let Some(fenetre) = &self.fenetre {
            fenetre.reduire();
            self.reduite = true;
        }
    }

    fn chauffe(&mut self, avancement: &str, etat: &EtatChauffe) {
        let vue = ChauffeVue {
            texte: avancement.to_owned(),
            total: etat.file_annoncee,
            restants: etat.restants,
            prets: etat.file_annoncee == Some(0)
                || etat.tous_faits_apres_s.is_some()
                || etat.fin_annoncee_apres_s.is_some(),
        };
        self.modifier(|partie| partie.chauffe = Some(vue));
    }

    fn arret_force_demande(&mut self) -> bool {
        matches!(&*verrouiller(&self.processus), Some(Ok(processus)) if processus.arret_force_demande())
    }

    fn partie_terminee(&mut self, fin: &Fin) {
        *verrouiller(&self.processus) = None;
        let vue = FinVue {
            code: lancement::code_affiche(fin.code),
            normale: fin.code == 0,
            diagnostic: fin.diagnostic.lignes.clone(),
            raccourci: raccourci_de_reparation(fin.diagnostic.cause),
        };
        self.modifier(|etat| etat.fin = Some(vue));
    }

    fn alerte(&mut self, texte: &str, rouge: bool) {
        let alerte = AlerteVue {
            texte: texte.to_owned(),
            rouge,
        };
        self.modifier(|etat| etat.alertes.push(alerte));
    }

    fn bilan(&mut self, journal: &Path, resultat: &Resultat) {
        let shaders_non_prets = self.quand_meme && self.refus_de_garde;
        let vue = vue_bilan(journal, resultat, self.profil.as_deref(), shaders_non_prets);
        self.modifier(|etat| etat.bilan = Some(vue));
    }

    fn synchro_f10(&mut self, rapport: &jlvi_core::synchro_f10::Rapport) {
        let vue = SynchroVue {
            profil: rapport.profil.clone(),
            profil_modifie: rapport.profil_modifie(),
            refus: rapport.erreur.is_some() || !rapport.refusees.is_empty(),
            lignes: rapport.lignes(),
        };
        self.modifier(|etat| etat.synchro_f10 = Some(vue));
    }
}

/// Fin du déroulé, même sur une panique : la partie n'est plus « en cours », sans quoi plus rien ne pourrait être
/// lancé avant de rouvrir JLVI.
struct FinDuDeroule(Arc<Mutex<Option<EtatPartie>>>);

impl Drop for FinDuDeroule {
    fn drop(&mut self) {
        modifier(&self.0, |etat| {
            if etat.en_cours {
                etat.en_cours = false;
                etat.code.get_or_insert(CODE_ERREUR);
                etat.arret
                    .get_or_insert_with(|| texte_avec("erreur.interne", &[("detail", "fin du suivi de la partie")]));
            }
        });
    }
}

/// Lance `jouer --profil <profil> [--jouer-quand-meme]` dans un fil à part et rend l'état de départ. Refus si une
/// partie de cette session est encore en cours. La page passe par [`lancer_avec`] ; les tests, par ici.
#[cfg(test)]
pub fn lancer(
    etat: &EtatJouer,
    profil: &str,
    quand_meme: bool,
    fenetre: Option<Box<dyn Fenetre>>,
) -> Result<EtatPartie, String> {
    lancer_avec(etat, profil, quand_meme, false, fenetre)
}

/// Comme [`lancer`], et en mode sans échec si `sans_echec` (`jouer --sans-echec` : réglages les plus prudents, profil
/// inchangé, [`jlvi_core::sans_echec`]).
pub fn lancer_avec(
    etat: &EtatJouer,
    profil: &str,
    quand_meme: bool,
    sans_echec: bool,
    fenetre: Option<Box<dyn Fenetre>>,
) -> Result<EtatPartie, String> {
    let profil = nom_de_profil(profil)?;
    let depart = EtatPartie::nouvelle(&profil, quand_meme);
    {
        let mut partie = verrouiller(&etat.partie);
        if partie.as_ref().is_some_and(|partie| partie.en_cours) {
            return Err(texte_avec(
                "refus.operation_en_cours",
                &[("operation", &texte("operation.partie"))],
            ));
        }
        *partie = Some(depart.clone());
    }
    let partage = Arc::clone(&etat.partie);
    let processus = Arc::clone(&etat.processus);
    let contexte = etat.contexte.clone();
    let lance = thread::Builder::new()
        .name("jlvi-partie".to_owned())
        .spawn(move || derouler(&contexte, partage, processus, profil, (quand_meme, sans_echec), fenetre));
    if let Err(erreur) = lance {
        let message = texte_avec("erreur.interne", &[("detail", &erreur.to_string())]);
        modifier(&etat.partie, |partie| {
            partie.en_cours = false;
            partie.arret = Some(message.clone());
        });
        return Err(message);
    }
    Ok(depart)
}

/// Le déroulé de `jouer`, dans le fil de la partie.
fn derouler(
    contexte: &Contexte,
    partage: Arc<Mutex<Option<EtatPartie>>>,
    processus: ProcessusPartage,
    profil: String,
    (quand_meme, sans_echec): (bool, bool),
    fenetre: Option<Box<dyn Fenetre>>,
) {
    let _fin = FinDuDeroule(Arc::clone(&partage));
    let mut suivi = SuiviPartie {
        partage: Arc::clone(&partage),
        processus: Arc::clone(&processus),
        fenetre,
        quand_meme,
        refus_de_garde: false,
        profil: None,
        reduite: false,
    };
    let options = OptionsPartie {
        profil,
        config: None,
        essai: false,
        quand_meme,
        sans_echec,
    };
    let mut sortie = Flux::vers_partie(Arc::clone(&partage), false);
    let mut erreur = Flux::vers_partie(Arc::clone(&partage), true);
    let code = contexte.jouer(&options, &mut sortie, &mut erreur, &mut suivi);
    sortie.finir();
    erreur.finir();
    *verrouiller(&processus) = None;
    modifier(&partage, |etat| {
        etat.code = Some(code);
        etat.en_cours = false;
    });
    if suivi.reduite
        && let Some(fenetre) = &suivi.fenetre
    {
        fenetre.ramener();
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Fermeture de la fenêtre
// ---------------------------------------------------------------------------------------------------------------

/// Fermer la fenêtre arrêterait le travail du lanceur au milieu : le déroulé est en cours et le jeu ne tourne pas
/// (gardes, copie et instantané des sauvegardes avant le lancement ; bilan, `parties.csv` et relevés après la fin).
/// Pendant le jeu, fermer JLVI ne ferme pas le jeu (S11) et ne demande rien.
pub fn fermeture_a_confirmer(partie: Option<&EtatPartie>) -> bool {
    partie.is_some_and(|partie| partie.en_cours && (partie.lancee_unix.is_none() || partie.fin.is_some()))
}

/// Fermeture de la fenêtre demandée (branchée par `Builder::on_window_event` dans `main.rs`) : pendant le travail du
/// lanceur ([`fermeture_a_confirmer`]), elle n'a lieu qu'après confirmation (« Non » par défaut), sinon elle est
/// annulée et le travail continue.
pub fn evenement_fenetre(fenetre: &tauri::Window, evenement: &tauri::WindowEvent) {
    let tauri::WindowEvent::CloseRequested { api, .. } = evenement else {
        return;
    };
    let a_confirmer = fenetre
        .try_state::<EtatJouer>()
        .is_some_and(|etat| fermeture_a_confirmer(verrouiller(&etat.partie).as_ref()));
    if a_confirmer
        && !crate::demarrage::confirmer(
            &texte("confirmation.fermer_pendant_travail.titre"),
            &texte("confirmation.fermer_pendant_travail.texte"),
        )
    {
        api.prevent_close();
    }
}

/// Copie de l'état de la partie, avec la taille du journal lue maintenant.
fn instantane_partie(etat: &EtatJouer) -> Option<EtatPartie> {
    let mut partie = verrouiller(&etat.partie).clone()?;
    partie.journal_taille_mo = partie
        .journal
        .as_deref()
        .and_then(|journal| fs::metadata(journal).ok())
        .map(|meta| taille_mo(meta.len()));
    Some(partie)
}

// ---------------------------------------------------------------------------------------------------------------
// Bilan de la dernière partie
// ---------------------------------------------------------------------------------------------------------------

/// Bilan de la partie de la session si elle est finie et a son bilan ; sinon celui du journal de partie le plus
/// récent de `<racine>\journaux` (lu seulement, rien n'y est écrit), sans le journal de la partie de la session si
/// elle est en cours : la page la montre déjà, et son bilan n'est fait qu'à sa fin.
pub fn bilan_derniere(contexte: &Contexte, session: Option<EtatPartie>) -> Result<Option<BilanVue>, String> {
    let mut exclu = None;
    if let Some(partie) = session {
        if !partie.en_cours
            && let Some(bilan) = partie.bilan
        {
            return Ok(Some(bilan));
        }
        if partie.en_cours {
            exclu = partie
                .journal
                .as_deref()
                .map(|journal| nom_de_fichier(Path::new(journal)));
        }
    }
    let config = contexte.charger_config()?;
    let Some(chemin) = journal_le_plus_recent(&config.racine.join(DOSSIER_JOURNAUX), exclu.as_deref()) else {
        return Ok(None);
    };
    if matches!(lancement::etat_journal(&chemin), Ok(EtatJournal::EnCours)) {
        let lu = journal::lire_nom_journal_partie(&nom_de_fichier(&chemin));
        return Ok(Some(BilanVue {
            journal: nom_de_fichier(&chemin),
            profil: lu.as_ref().map(|nom| nom.profil.clone()),
            date: lu.as_ref().map(|nom| date_heure(&nom.horodatage)),
            titre: None,
            lignes: Vec::new(),
            mesure: None,
            shaders_non_prets: false,
            en_cours: true,
        }));
    }
    let nom = nom_de_fichier(&chemin);
    Ok(Some(match bilan::bilan_du_journal(&chemin) {
        Ok(resultat) => vue_bilan(&chemin, &resultat, None, false),
        Err(erreur) => {
            let lu = journal::lire_nom_journal_partie(&nom);
            BilanVue {
                lignes: vec![erreur.texte(&chemin.display().to_string())],
                journal: nom,
                profil: lu.as_ref().map(|nom| nom.profil.clone()),
                date: lu.as_ref().map(|nom| date_heure(&nom.horodatage)),
                titre: None,
                mesure: None,
                shaders_non_prets: false,
                en_cours: false,
            }
        }
    }))
}

/// Journal de partie (`<profil>-AAAAMMJJ-HHMMSS[-rang].log`) le plus récent du dossier, d'après son nom, sauf
/// `exclu`.
fn journal_le_plus_recent(dossier: &Path, exclu: Option<&str>) -> Option<PathBuf> {
    fs::read_dir(dossier)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entree| entree.file_type().is_ok_and(|genre| genre.is_file()))
        .filter_map(|entree| {
            let nom = entree.file_name().to_string_lossy().into_owned();
            if exclu.is_some_and(|exclu| exclu.eq_ignore_ascii_case(&nom)) {
                return None;
            }
            journal::lire_nom_journal_partie(&nom).map(|lu| ((lu.horodatage, lu.rang), entree.path()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, chemin)| chemin)
}

fn vue_bilan(journal: &Path, resultat: &Resultat, profil: Option<&str>, shaders_non_prets: bool) -> BilanVue {
    let nom = nom_de_fichier(journal);
    let lu = journal::lire_nom_journal_partie(&nom);
    let date = lu.as_ref().map(|nom| date_heure(&nom.horodatage));
    let profil = profil.map(str::to_owned).or_else(|| lu.map(|nom| nom.profil));
    let mesure = resultat.mesure.as_ref().map(vue_mesure);
    let titre = mesure.as_ref().map(|mesure| {
        let inconnu = texte("commun.inconnu");
        texte_avec(
            "jouer.derniere_partie",
            &[
                ("date", date.as_deref().unwrap_or(&inconnu)),
                ("profil", profil.as_deref().unwrap_or(&inconnu)),
                ("duree", &mesure.duree),
            ],
        )
    });
    BilanVue {
        lignes: bilan::texte_bilan(&nom, resultat),
        journal: nom,
        profil,
        date,
        titre,
        mesure,
        shaders_non_prets,
        en_cours: false,
    }
}

fn vue_mesure(mesure: &Mesure) -> MesureVue {
    MesureVue {
        duree: texte_avec(
            "unite.minutes_secondes",
            &[
                ("minutes", &bilan::entier_fr(mesure.secondes_mesurees.div_euclid(60))),
                ("secondes", &format!("{:02}", mesure.secondes_mesurees.rem_euclid(60))),
            ],
        ),
        vraies_ips: bilan::nombre_fr(mesure.vraies_ips),
        mediane: bilan::nombre_fr(mesure.mediane_blocs),
        plus_lent: bilan::nombre_fr(mesure.bloc_plus_lent),
        tenue_pct: mesure.tenue_pct,
        pire_ms: bilan::entier_fr(mesure.pire_image_ms),
        fenetre: mesure.affichage.fenetre.clone(),
        blocs: mesure.blocs,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Outils
// ---------------------------------------------------------------------------------------------------------------

/// Flux texte de `jlvi-launcher.exe`, découpé en lignes pour la page.
struct Flux {
    tampon: Vec<u8>,
    erreur: bool,
    recevoir: Box<dyn FnMut(LigneVue) + Send>,
}

impl Flux {
    fn vers_liste(liste: Arc<Mutex<Vec<LigneVue>>>, erreur: bool) -> Self {
        Self {
            tampon: Vec::new(),
            erreur,
            recevoir: Box::new(move |ligne| verrouiller(&liste).push(ligne)),
        }
    }

    fn vers_partie(partage: Arc<Mutex<Option<EtatPartie>>>, erreur: bool) -> Self {
        Self {
            tampon: Vec::new(),
            erreur,
            recevoir: Box::new(move |ligne| {
                modifier(&partage, |etat| {
                    if etat.lignes.len() >= LIGNES_MAX {
                        etat.lignes.remove(0);
                    }
                    etat.lignes.push(ligne);
                });
            }),
        }
    }

    fn envoyer(&mut self, octets: &[u8]) {
        let texte = String::from_utf8_lossy(octets);
        (self.recevoir)(LigneVue {
            texte: texte.trim_end_matches('\r').to_owned(),
            erreur: self.erreur,
        });
    }

    /// Envoie une dernière ligne restée sans fin de ligne.
    fn finir(&mut self) {
        if !self.tampon.is_empty() {
            let reste = std::mem::take(&mut self.tampon);
            self.envoyer(&reste);
        }
    }
}

impl Write for Flux {
    fn write(&mut self, octets: &[u8]) -> io::Result<usize> {
        self.tampon.extend_from_slice(octets);
        while let Some(fin) = self.tampon.iter().position(|octet| *octet == b'\n') {
            let ligne: Vec<u8> = self.tampon.drain(..=fin).collect();
            self.envoyer(&ligne[..fin]);
        }
        Ok(octets.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn verrouiller<T>(verrou: &Mutex<T>) -> MutexGuard<'_, T> {
    verrou.lock().unwrap_or_else(PoisonError::into_inner)
}

fn modifier(partage: &Mutex<Option<EtatPartie>>, changement: impl FnOnce(&mut EtatPartie)) {
    if let Some(etat) = verrouiller(partage).as_mut() {
        changement(etat);
    }
}

/// Nom de profil reçu de la page : seulement comparé aux profils de la racine, jamais pris pour un chemin.
fn nom_de_profil(profil: &str) -> Result<String, String> {
    let profil = profil.trim();
    if profil.chars().count() > LONGUEUR_NOM_MAX || profil.chars().any(char::is_control) {
        return Err(texte_avec(
            "cli.profil_inconnu",
            &[("profil", "…"), ("liste", &texte("commun.aucun"))],
        ));
    }
    Ok(profil.to_owned())
}

fn vues_verdicts(verifications: &Verifications) -> Vec<VerdictVue> {
    verifications
        .verdicts
        .iter()
        .map(|verdict| {
            let (garde, regle) = identifiant_garde(verdict.garde);
            VerdictVue {
                garde,
                regle,
                statut: match verdict.statut {
                    Statut::Permis => "permis",
                    Statut::Avertissement => "avertissement",
                    Statut::Refus => "refus",
                },
                libelle_statut: verdict.statut.libelle(),
                texte: verdict.texte.clone(),
                aide: verdict.aide.clone(),
            }
        })
        .collect()
}

/// Identifiant de la garde pour la page, et ses règles (tableau de `jlvi_core::gardes`).
fn identifiant_garde(garde: Garde) -> (&'static str, &'static str) {
    match garde {
        Garde::Administrateur => ("administrateur", "S2"),
        Garde::JeuOuvert => ("jeu_ouvert", "S9"),
        Garde::SerieDuBanc => ("serie_du_banc", "S9"),
        Garde::Sauvegardes => ("sauvegardes", "S1"),
        Garde::Dossiers => ("dossiers", "S6, S7"),
        Garde::EmpreinteExe => ("empreinte_exe", "S10"),
        Garde::Dll => ("dll", "S5"),
        Garde::Binaires => ("binaires", "S5, S10"),
        Garde::Shaders => ("shaders", ""),
        Garde::Place => ("place", "S9"),
        Garde::MemoireVideo => ("memoire_video", ""),
        Garde::ArchivesJeu => ("archives_jeu", ""),
    }
}

fn vue_lancement(lancement: &Lancement, commande: &str) -> LancementVue {
    LancementVue {
        commande: commande.to_owned(),
        exe: lancement.exe.display().to_string(),
        dossier_de_travail: lancement.dossier_de_travail.display().to_string(),
        donnees: lancement.donnees.display().to_string(),
        cache: lancement.cache.display().to_string(),
        variables: lancement
            .variables
            .iter()
            .map(|variable| VariableVue {
                nom: variable.nom.clone(),
                valeur: variable.valeur.clone(),
                origine: match variable.origine {
                    Origine::Profil => "profil",
                    Origine::Reglage => "reglage",
                    Origine::Jlvi => "jlvi",
                },
            })
            .collect(),
        effacees: lancement
            .effacees
            .iter()
            .map(|nom| nom.to_string_lossy().into_owned())
            .collect(),
        code_tiers: lancement.code_tiers.clone(),
        risques: lancement.avertissements_risque(),
        journal_prevu: None,
    }
}

fn nom_de_fichier(chemin: &Path) -> String {
    chemin
        .file_name()
        .map(|nom| nom.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// « JJ/MM/AAAA à HH:MM » (`unite.date_heure`).
fn date_heure(horodatage: &Horodatage) -> String {
    // `pour_journal` : « AAAA-MM-JJ HH:MM:SS ».
    let texte = horodatage.pour_journal();
    let (date, heure) = texte.split_once(' ').unwrap_or((&texte, ""));
    let morceaux: Vec<&str> = date.split('-').collect();
    let date = match morceaux.as_slice() {
        [annee, mois, jour] => format!("{jour}/{mois}/{annee}"),
        _ => date.to_owned(),
    };
    texte_avec(
        "unite.date_heure",
        &[("date", &date), ("heure", heure.get(..5).unwrap_or(heure))],
    )
}

/// Entier avec espace insécable des milliers.
fn entier(nombre: u64) -> String {
    bilan::entier_fr(i64::try_from(nombre).unwrap_or(i64::MAX))
}

/// Taille en Mo, une décimale, virgule française.
fn taille_mo(octets: u64) -> String {
    let dixiemes = (octets as f64 / (1024.0 * 1024.0) * 10.0).round() as u64;
    format!("{},{}", entier(dixiemes / 10), dixiemes % 10)
}

fn maintenant_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duree| duree.as_secs())
}

#[cfg(test)]
mod tests;
