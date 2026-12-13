//! `jlvi-launcher.exe` : ligne de commande du lanceur JLVI (tâches T10 et T20). Le nom `jlvi.exe` revient à la couche
//! elle-même.
//!
//! Cette bibliothèque relie les modules de [`jlvi_core`] ; `main.rs` passe seulement la console en UTF-8, appelle
//! [`executer_avec_poste`] avec [`Systeme::reel`] et [`Poste::reel`], et rend le code de sortie. Tous les textes
//! viennent de [`jlvi_core::textes`].
//!
//! | Commande | Ce qu'elle fait |
//! |---|---|
//! | `profils` | liste les profils de `<racine>\profils`, et ceux qui sont refusés avec leur raison |
//! | `essai --profil X` | essai à blanc : chaque garde ([`jlvi_core::gardes`]) avec son verdict, puis les variables, la ligne de commande, le dossier de travail et le journal prévus ; rien n'est lancé ni écrit |
//! | `jouer --profil X` | rattrapage des parties restées sans bilan (`rattrapage`), gardes, préparation de la copie des sauvegardes (copie achevée, famille, forme d'une copie de ce jeu avant de marquer une copie faite avant JLVI, instantané), lancement ([`jlvi_core::lancement`]), surveillance du jeu et du paquet ([`jlvi_core::surveillance`]), suivi de la préparation des shaders dans le journal et mémoire du paquet chaud ([`jlvi_core::chauffe`]), diagnostic de sortie, bilan ([`jlvi_core::bilan`]) et ligne de `parties.csv`, une seule par partie |
//! | `jouer --profil X --essai` | comme `essai` |
//! | `bilan <journal> [--json]` | bilan d'un journal donné, en texte ou dans le JSON de `play-summary.py` |
//! | `bilan --rattraper` | bilan des parties restées sans bilan (console fermée pendant la partie), ajouté une seule fois à `parties.csv` |
//! | `diagnostic [--profil X]` | diagnostic du PC en lecture seule ([`jlvi_core::diagnostic`]) |
//! | `importer-sauvegardes --profil X` | copie vérifiée de la source des sauvegardes vers la copie du profil ([`jlvi_core::sauvegardes`]) |
//! | `enregistrer-paquet --profil X` | relève l'empreinte SHA-256 de tous les exe et DLL du paquet, sous-dossiers compris, dans `<racine>\paquets-enregistres\<NOM>.json` ([`jlvi_core::binaires`]) ; `jouer` l'exige, et refuse tout exe ou DLL modifié, ajouté ou retiré depuis |
//! | `parametres …`, `profil …` | lire et changer `jlvi.json` et les profils, champ par champ, avec validation et instantanés ; créer, dupliquer, renommer, supprimer un profil ; exporter et importer (module `parametres`, ses codes de sortie y sont décrits) |
//! | `preparer-shaders [--profil X]` | dit honnêtement que ce jeu ne se prépare pas hors partie (archives RPF) et que la première partie fait la chauffe, avec l'état mémorisé du paquet ([`jlvi_core::chauffe`]) et le verdict de la garde des shaders ; rien n'est lancé ni écrit. Code 0 si la garde des shaders laisse jouer, 3 sinon |
//! | `machine [--json]` | relevé de ce PC en lecture seule ([`jlvi_core::machine`]) : processeur, cartes graphiques, mémoire, écrans, Windows, disques, dossier du jeu et paquets trouvés ; en JSON avec `--json` |
//! | `touches lister\|lire\|modifier\|defaut\|exporter\|importer\|adapter --profil X` | touches du clavier et de la souris du profil, dans `<racine>\touches\<PROFIL>.ini`, jamais dans le paquet ni le jeu ([`jlvi_core::touches`], module `touches` : options et codes de sortie) ; au lancement, `LARP_MNK_BINDINGS` pointe vers ce fichier s'il existe |
//! | `verifier-sommes <liste>` ou `verifier-sommes <fichier> --sha256 <empreinte>` | vérifie un téléchargement par ses empreintes SHA-256 ([`jlvi_core::sommes`], idée de la proposition vodka #1347), en lecture seule ; ne lit pas les réglages et n'écrit rien. Code 0 si chaque fichier présent est conforme, 3 sinon |
//! | `protocole-lab`, `rapport-lab`, `preparation-lab` | testeurs du PortWatch Lab (module `lab`) : préréglage et vérification du protocole, rapport à copier après une partie, vérification avant de tester ; rien n'est envoyé nulle part |
//! | `configurer [--oui] [--remplacer]` | premier lancement : relevé, configuration recommandée avec ses raisons ([`jlvi_core::recommandation`]) et le `jlvi.json` qui en découle, écrit après confirmation (`--oui` : sans question) ; un `jlvi.json` existant n'est remplacé qu'avec `--remplacer` |
//!
//! `--config <fichier ou dossier>`, avant ou après la commande, choisit `jlvi.json` (par défaut
//! `%LOCALAPPDATA%\JLVI\jlvi.json`, ou `donnees\jlvi.json` à côté de l'exe en mode portable, quand
//! `jlvi-portable.txt` est à côté de lui : [`jlvi_core::portable`], refusé par [`refus_du_mode_portable`] dans un
//! dossier interdit) ; un dossier désigne son `jlvi.json`. Sans `--profil`, c'est le
//! `profil_par_defaut` des réglages. Deux refus de [`jlvi_core::gardes`] se passent, chacun par sa propre option qui
//! tient lieu de confirmation ([`jlvi_core::gardes::Confirmation`]) : `--jouer-quand-meme` passe celui des shaders
//! ([`Verifications::jouer_quand_meme_possible`]), et le bilan est marqué « shaders non prêts » ;
//! `--memoire-video-quand-meme` passe celui de la mémoire vidéo (cible du profil au-delà de 85 % de la carte). Les
//! autres refus bloquent toujours.
//!
//! `--langue <fr, en ou auto>`, avant ou après la commande, choisit la langue des textes ; sans elle, c'est le champ
//! `langue` de `jlvi.json`, sinon l'anglais (`auto` : langue de l'interface de Windows, le français si elle est
//! inconnue). La langue vaut pour tout le processus : `main.rs` la choisit avec [`langue_de_la_ligne`] avant d'appeler
//! [`executer`], qui ne fait que retirer l'option (et refuser une valeur inconnue). Appelé seul, comme dans les
//! tests, [`executer`] parle donc français.
//!
//! Codes de sortie :
//!
//! | Code | Constante | Sens |
//! |---|---|---|
//! | 0 | [`CODE_SUCCES`] | réussite (pour `jouer` : partie finie avec le code 0, dossiers intacts) |
//! | 1 | [`CODE_ERREUR`] | erreur : fichier illisible ou impossible à écrire, lancement impossible, journal illisible, bilan impossible ; pour `bilan --rattraper`, un journal ignoré ou pas rattrapé |
//! | 2 | [`CODE_LIGNE_DE_COMMANDE`] | ligne de commande incorrecte : commande ou option inconnue, valeur manquante, profil inconnu |
//! | 3 | [`CODE_REFUS`] | refus : JLVI lancé en administrateur ou élévation illisible (pour toute commande, avant toute lecture ou écriture), une garde, un profil invalide, une copie inachevée, d'une autre famille ou sans marque et sans la forme d'une copie de ce jeu, une copie déjà présente ; pour `preparer-shaders`, préparation hors partie impossible et paquet pas (ou plus) mémorisé chaud ; pour `configurer`, `jlvi.json` déjà présent sans `--remplacer` ou écriture non confirmée ; pour `importer-sauvegardes`, un conteneur de sauvegarde de la source que la couche ne pourrait pas ouvrir ; pour `verifier-sommes`, un fichier différent, un fichier présent non vérifié, ou rien à vérifier ; rien n'a été lancé ni copié |
//! | 4 | [`CODE_PARTIE_EN_ERREUR`] | partie finie sur un code de sortie du jeu différent de 0 (son diagnostic est affiché) |
//! | 5 | [`CODE_DOSSIERS_MODIFIES`] | le dossier du jeu ou du paquet a changé pendant la partie (S7), ou la copie, le cache ou le dossier de travail ne mène plus au chemin final donné au jeu (une jonction a changé), quel que soit le code du jeu |
//!
//! Rangement sous la racine de JLVI : `journaux\` (journaux de partie, `jlvi.log`, `parties.csv` et son verrou
//! `parties.csv.verrou`), `copies-de-securite\` (instantanés), `surveillance\` (relevés de référence du jeu, du paquet
//! et du dossier de travail), `empreintes.json` (cache des SHA-256, pour l'affichage), `shaders-chauds.json` (mémoire
//! de la chauffe : paquets chauds par empreinte d'exe et pilote NVIDIA, jalon 201) et `paquets-enregistres\`
//! (empreintes des exe et DLL de chaque paquet enregistré), `touches\` (touches des profils, leurs instantanés et leurs
//! exports). Rien n'est jamais écrit dans le dossier du jeu ni dans
//! celui d'un paquet : avant toute écriture, même celle d'un refus dans `jlvi.log` ou d'un rattrapage, `essai`,
//! `jouer`, `importer-sauvegardes`, `enregistrer-paquet` et `bilan --rattraper` vérifient la racine et ces sous-dossiers
//! ([`verifier_ecritures`]).
//!
//! **Interface.** `jlvi-lanceur.exe` (pages Jouer et Profils) fait le même `essai` et le même `jouer` par
//! [`jouer_avec_suivi`] : mêmes gardes, même copie, même lancement, même surveillance et même bilan, sans ligne de
//! commande à analyser. Un [`Suivi`] y reçoit en plus les étapes sous forme de données (verdicts, lancement,
//! avancement de la chauffe, fin, alertes, bilan) ; le texte des deux flux est le même qu'en ligne de commande. La
//! fenêtre et la ligne de commande prennent le même verrou de partie ([`Systeme::verrou_partie`]) : une seule partie
//! à la fois.

mod analyse;
mod commandes;
mod configurer;
mod enregistrer;
mod jouer;
mod lab;
mod parametres;
mod rattrapage;
mod touches;

use std::io::Write;
use std::path::{Path, PathBuf};

use jlvi_core::bilan::Resultat;
use jlvi_core::binaires;
use jlvi_core::config::{self, Config};
use jlvi_core::diagnostic;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::environnement::Lancement;
use jlvi_core::gardes::{self, EtatPc, Verifications};
use jlvi_core::journal::{EtatChauffe, JournalLanceur};
use jlvi_core::lancement::Fin;
use jlvi_core::machine::{self, Machine};
use jlvi_core::portable::{self, Emplacement};
use jlvi_core::profils::{self, LectureProfils, Profil};
use jlvi_core::sauvegardes;
use jlvi_core::textes::{Langue, texte, texte_avec};
use jlvi_core::verrou;
use jlvi_core::version_affichee;

use crate::analyse::{Commande, OptionsJouer};

/// Réussite.
pub const CODE_SUCCES: u8 = 0;
/// Erreur : lecture, écriture, lancement ou bilan impossible.
pub const CODE_ERREUR: u8 = 1;
/// Ligne de commande incorrecte ou profil inconnu.
pub const CODE_LIGNE_DE_COMMANDE: u8 = 2;
/// Refus (garde, profil invalide, copie, préparation des shaders hors partie impossible) : rien n'a été lancé ni
/// copié.
pub const CODE_REFUS: u8 = 3;
/// Partie finie sur un code de sortie du jeu différent de 0.
pub const CODE_PARTIE_EN_ERREUR: u8 = 4;
/// Dossier du jeu ou du paquet modifié pendant la partie (S7).
pub const CODE_DOSSIERS_MODIFIES: u8 = 5;

/// Dossier des journaux sous la racine : journaux de partie, `jlvi.log` et `parties.csv`.
pub const DOSSIER_JOURNAUX: &str = "journaux";
/// Historique des parties mesurées, dans le dossier des journaux.
pub const FICHIER_HISTORIQUE: &str = "parties.csv";
/// Cache des empreintes SHA-256 des exe (S10), sous la racine.
pub const FICHIER_EMPREINTES: &str = "empreintes.json";
/// Relevés de référence de la surveillance (jeu, paquet, dossier de travail), sous la racine.
pub const DOSSIER_SURVEILLANCE: &str = "surveillance";
/// Nombre d'instantanés gardés par profil dans `copies-de-securite` (par. 4.2 du cahier des charges).
pub const INSTANTANES_GARDES: usize = 20;
/// Sous-dossiers de la racine où le lanceur écrit, vérifiés avant toute écriture ([`verifier_ecritures`]).
pub const SOUS_DOSSIERS_ECRITS: [&str; 5] = [
    DOSSIER_JOURNAUX,
    sauvegardes::DOSSIER_INSTANTANES,
    DOSSIER_SURVEILLANCE,
    binaires::DOSSIER_ENREGISTREMENTS,
    jlvi_core::touches::DOSSIER,
];

/// Retrait des lignes de détail (aide d'un refus, lignes du bilan, variables).
const RETRAIT: &str = "  ";

/// Relevé de l'état du PC pour un profil, comme [`gardes::relever`].
pub type Releveur<'a> = &'a dyn Fn(&Profil, &Config, &mut CacheEmpreintes) -> EtatPc;

/// Ce que les commandes demandent au système et que les tests peuvent remplacer.
pub struct Systeme<'a> {
    /// Réglages lus quand `--config` manque ; `None` oblige à donner `--config`.
    pub config_par_defaut: Option<PathBuf>,
    /// Relevé de l'état du PC avant un lancement ([`gardes::relever`] pour le vrai système).
    pub relever: Releveur<'a>,
    /// Nom du verrou d'une partie, commun à la fenêtre et à la ligne de commande
    /// ([`verrou::NOM_VERROU_PARTIE`] pour le vrai système ; un nom propre à chaque test, qui jouent en parallèle).
    pub verrou_partie: &'a str,
    /// Élévation du processus : `Some(true)` en administrateur, `None` si elle ne se lit pas
    /// ([`diagnostic::est_eleve`] pour le vrai système). Lue en premier par [`executer`].
    pub est_eleve: fn() -> Option<bool>,
}

impl Systeme<'static> {
    /// Le vrai système : `%LOCALAPPDATA%\JLVI\jlvi.json` (ou `donnees\jlvi.json` à côté de l'exe en mode portable,
    /// [`config::fichier_config_par_defaut`]), [`gardes::relever`], [`verrou::NOM_VERROU_PARTIE`] et
    /// [`diagnostic::est_eleve`].
    pub fn reel() -> Self {
        Self {
            config_par_defaut: config::fichier_config_par_defaut(),
            relever: &gardes::relever,
            verrou_partie: verrou::NOM_VERROU_PARTIE,
            est_eleve: diagnostic::est_eleve,
        }
    }
}

/// Ce que `machine` et `configurer` demandent au poste, et que les tests remplacent : le relevé de la machine et la
/// réponse de l'utilisateur à la question de `configurer`. L'élévation (règle S2) est celle du [`Systeme`], refusée
/// au début d'[`executer`] comme pour toute commande.
pub struct Poste<'a> {
    /// Relevé de la machine ([`machine::relever`] pour le vrai poste).
    pub relever_machine: &'a dyn Fn() -> Machine,
    /// Une ligne tapée par l'utilisateur ; `None` en fin d'entrée ou sans console.
    pub repondre: &'a dyn Fn() -> Option<String>,
}

impl Poste<'static> {
    /// Le vrai poste : relevé réel, et la réponse lue sur l'entrée de la console.
    pub fn reel() -> Self {
        Self {
            relever_machine: &machine::relever,
            repondre: &lire_une_ligne,
        }
    }

    /// Comme [`Poste::reel`], sans personne pour répondre : `configurer` n'écrit alors qu'avec `--oui`.
    pub fn sans_reponse() -> Self {
        Self {
            repondre: &aucune_reponse,
            ..Self::reel()
        }
    }
}

/// Une ligne de l'entrée standard, ou `None` en fin d'entrée.
fn lire_une_ligne() -> Option<String> {
    let mut ligne = String::new();
    match std::io::stdin().read_line(&mut ligne) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(ligne),
    }
}

fn aucune_reponse() -> Option<String> {
    None
}

/// Ce qu'une interface suit d'un `essai` ou d'un `jouer` lancé par [`jouer_avec_suivi`], en plus du texte des deux
/// flux. Les méthodes sont appelées dans l'ordre du déroulé, chacune au plus une fois par commande (sauf
/// [`Suivi::chauffe`], une fois par ligne d'avancement, et [`Suivi::alerte`], une fois par alerte) ; par défaut, elles
/// ne font rien.
pub trait Suivi {
    /// Verdicts des gardes du profil, avant toute décision. `confirmation` est le texte de la confirmation de
    /// « Jouer quand même… », donné seulement quand le seul refus est celui des shaders.
    fn verifications(&mut self, _profil: &Profil, _verifications: &Verifications, _confirmation: Option<&str>) {}
    /// Lancement préparé : variables, arguments et dossier de travail, avec la ligne de commande telle qu'affichée.
    fn lancement_prepare(&mut self, _lancement: &Lancement, _commande: &str) {}
    /// Refus avant le lancement (garde, ou lancement impossible à préparer) : rien n'a été lancé.
    fn refus(&mut self, _raison: &str) {}
    /// Arrêt de la commande sur une erreur ou un refus plus tardif (copie inachevée, lancement impossible…), avec
    /// son code de sortie et son message, aussi écrit sur la sortie d'erreur.
    fn arret(&mut self, _code: u8, _message: &str) {}
    /// Le jeu est lancé.
    fn partie_lancee(&mut self, _pid: u32, _journal: &Path) {}
    /// Demandé à chaque regard sur le jeu pendant la partie : vrai quand l'interface veut l'arrêt forcé (« Arrêter le
    /// jeu… », une fois la demande de fermeture restée sans effet). Le jeu est alors arrêté par
    /// [`jlvi_core::lancement::Partie::demander_arret`] : sa fin est celle d'un arrêt forcé, notée comme telle dans le
    /// journal (`sortie.arret_force`), et non un simple code 1.
    fn arret_force_demande(&mut self) -> bool {
        false
    }
    /// Avancement de la préparation des shaders pendant la partie, lu au fil du journal du jeu : la ligne que la
    /// console dit au même moment (« Préparation des shaders : N restants sur M… », puis une fois « Shaders
    /// prêts… »), une au plus toutes les 5 s de journal, et l'état de la chauffe lu jusque-là.
    fn chauffe(&mut self, _avancement: &str, _etat: &EtatChauffe) {}
    /// Le jeu est terminé : code de sortie et diagnostic.
    fn partie_terminee(&mut self, _fin: &Fin) {}
    /// Alerte de la surveillance des dossiers ; `rouge` si le jeu ou le paquet a changé (S7).
    fn alerte(&mut self, _texte: &str, _rouge: bool) {}
    /// Bilan du journal de la partie.
    fn bilan(&mut self, _journal: &Path, _resultat: &Resultat) {}
    /// Réglages changés en jeu (menu F10) relus après la partie, ou avant elle s'il en restait d'une partie dont JLVI
    /// n'a pas vu la fin, et reportés dans le profil ([`jlvi_core::synchro_f10`]).
    fn synchro_f10(&mut self, _rapport: &jlvi_core::synchro_f10::Rapport) {}
}

/// Aucun suivi : celui de la ligne de commande.
pub struct SansSuivi;

impl Suivi for SansSuivi {}

/// Options d'un `essai` ou d'un `jouer` demandé par une interface ([`jouer_avec_suivi`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OptionsPartie {
    /// Nom du profil, casse ignorée (comme `--profil`).
    pub profil: String,
    /// Réglages à lire (comme `--config`) ; sinon ceux du [`Systeme`].
    pub config: Option<PathBuf>,
    /// Essai à blanc : rien n'est lancé ni écrit.
    pub essai: bool,
    /// « Jouer quand même » : comme `--jouer-quand-meme`, passe le **seul** refus des shaders.
    pub quand_meme: bool,
    /// Mode sans échec : comme `--sans-echec`, le profil est lancé avec les réglages les plus prudents, sans être
    /// modifié ([`jlvi_core::sans_echec`]).
    pub sans_echec: bool,
}

/// Exécute la ligne de commande (sans le nom de l'exe) et rend le code de sortie. Les résultats vont dans `sortie`,
/// les erreurs et les refus qui arrêtent la commande dans `erreur`. Les textes sont dans la langue déjà choisie pour
/// le processus ([`langue_de_la_ligne`]) : `--langue` est seulement retirée ici.
///
/// Refus d'abord (code [`CODE_REFUS`]) si JLVI tourne en administrateur ou si l'élévation ne se lit pas (règle S2),
/// comme la fenêtre : avant la lecture des arguments, des réglages et des profils, et avant toute écriture
/// (`jlvi.log`, copies, instantanés, journaux).
///
/// Personne ne répond : `configurer` n'écrit qu'avec `--oui` ([`Poste::sans_reponse`] ; voir [`executer_avec_poste`]).
pub fn executer(arguments: &[String], systeme: &Systeme<'_>, sortie: &mut dyn Write, erreur: &mut dyn Write) -> u8 {
    executer_avec_poste(arguments, systeme, &Poste::sans_reponse(), sortie, erreur)
}

/// Comme [`executer`], avec ce poste pour `machine` et `configurer`.
pub fn executer_avec_poste(
    arguments: &[String],
    systeme: &Systeme<'_>,
    poste: &Poste<'_>,
    sortie: &mut dyn Write,
    erreur: &mut dyn Write,
) -> u8 {
    let mut suivi = SansSuivi;
    let mut sorties = Sorties {
        sortie,
        erreur,
        suivi: &mut suivi,
    };
    if let Err(arret) = refuser_administrateur(systeme) {
        return sorties.conclure(Err(arret));
    }
    let resultat = analyse::retirer_langue(arguments).and_then(|(_, autres)| analyse::analyser(&autres));
    let resultat = resultat.and_then(|ligne| {
        let config = ligne.config.as_deref();
        match ligne.commande {
            Commande::Aide => {
                sorties.ligne(&texte_aide());
                Ok(CODE_SUCCES)
            }
            Commande::Version => {
                sorties.ligne(&texte_version());
                Ok(CODE_SUCCES)
            }
            Commande::Profils => commandes::profils(config, systeme, &mut sorties),
            Commande::Jouer(options) => jouer::essai_ou_jouer(&options, config, systeme, &mut sorties),
            Commande::Bilan { journal, json } => commandes::bilan(&journal, json, &mut sorties),
            Commande::Rattraper => commandes::rattraper(config, systeme, &mut sorties),
            Commande::Diagnostic { profil } => commandes::diagnostic(profil.as_deref(), config, systeme, &mut sorties),
            Commande::ImporterSauvegardes { profil } => {
                commandes::importer_sauvegardes(profil.as_deref(), config, systeme, &mut sorties)
            }
            Commande::PreparerShaders { profil } => {
                commandes::preparer_shaders(profil.as_deref(), config, systeme, &mut sorties)
            }
            Commande::Machine { json } => configurer::machine(json, poste, &mut sorties),
            Commande::Configurer { oui, remplacer } => {
                configurer::configurer(oui, remplacer, config, systeme, poste, &mut sorties)
            }
            Commande::EnregistrerPaquet { profil } => {
                enregistrer::enregistrer_paquet(profil.as_deref(), config, systeme, &mut sorties)
            }
            Commande::Parametres(demande) => parametres::executer(&demande, config, systeme, &mut sorties),
            Commande::Touches(demande) => touches::executer(&demande, config, systeme, &mut sorties),
            Commande::VerifierSommes { chemin, sha256 } => {
                commandes::verifier_sommes(&chemin, sha256.as_deref(), &mut sorties)
            }
            Commande::Lab(demande) => lab::executer(&demande, config, systeme, &mut sorties),
        }
    });
    sorties.conclure(resultat)
}

/// `essai` (`options.essai`) ou `jouer` pour une interface : le même déroulé que `jlvi-launcher.exe essai` ou
/// `jouer --profil X [--jouer-quand-meme]`, avec les mêmes flux et le même code de sortie, et les étapes données
/// en plus à `suivi`. Bloque jusqu'à la fin de la partie : l'interface l'appelle hors de son fil principal.
///
/// Comme [`executer`], refus d'abord (code [`CODE_REFUS`], donné aussi à [`Suivi::arret`]) en administrateur ou si
/// l'élévation ne se lit pas, avant toute lecture et toute écriture.
pub fn jouer_avec_suivi(
    options: &OptionsPartie,
    systeme: &Systeme<'_>,
    sortie: &mut dyn Write,
    erreur: &mut dyn Write,
    suivi: &mut dyn Suivi,
) -> u8 {
    let mut sorties = Sorties { sortie, erreur, suivi };
    if let Err(arret) = refuser_administrateur(systeme) {
        return sorties.conclure(Err(arret));
    }
    let options_jouer = OptionsJouer {
        profil: Some(options.profil.clone()),
        essai: options.essai,
        quand_meme: options.quand_meme,
        // La fenêtre ne propose pas encore de passer le refus de la mémoire vidéo : il la bloque.
        memoire_video_quand_meme: false,
        sans_echec: options.sans_echec,
    };
    let resultat = jouer::essai_ou_jouer(&options_jouer, options.config.as_deref(), systeme, &mut sorties);
    sorties.conclure(resultat)
}

/// Refus si le processus est élevé (avec l'explication) ou si son élévation ne se lit pas : rien sans certitude.
fn refuser_administrateur(systeme: &Systeme<'_>) -> Result<(), Arret> {
    match (systeme.est_eleve)() {
        Some(false) => Ok(()),
        Some(true) => Err(Arret::refus(format!(
            "{}\n{RETRAIT}{}",
            texte("refus.administrateur"),
            texte("aide.administrateur")
        ))),
        None => Err(Arret::refus(texte("refus.elevation_inconnue"))),
    }
}

/// Texte de `--aide`.
pub fn texte_aide() -> String {
    [
        texte("app.titre"),
        texte_avec("a_propos.version", &[("version", &version_affichee())]),
        texte("app.description"),
        String::new(),
        texte("cli.utilisation"),
        texte("cli.commandes"),
        format!("{RETRAIT}{}", texte("cli.aide.profils")),
        format!("{RETRAIT}{}", texte("cli.aide.essai")),
        format!("{RETRAIT}{}", texte("cli.aide.jouer")),
        format!("{RETRAIT}{}", texte("cli.aide.bilan")),
        format!("{RETRAIT}{}", texte("cli.aide.diagnostic")),
        format!("{RETRAIT}{}", texte("cli.aide.importer_sauvegardes")),
        format!("{RETRAIT}{}", texte("cli.aide.preparer_shaders")),
        format!("{RETRAIT}{}", texte("cli.aide.machine")),
        format!("{RETRAIT}{}", texte("cli.aide.configurer")),
        format!("{RETRAIT}{}", texte("cli.aide.enregistrer_paquet")),
        format!("{RETRAIT}{}", texte("cli.aide.verifier_sommes")),
        format!("{RETRAIT}{}", texte("cli.aide.touches")),
        format!("{RETRAIT}{}", texte("cli.aide.protocole_lab")),
        format!("{RETRAIT}{}", texte("cli.aide.rapport_lab")),
        format!("{RETRAIT}{}", texte("cli.aide.preparation_lab")),
        texte("cli.options_generales"),
        format!("{RETRAIT}{}", texte("cli.aide.config")),
        format!("{RETRAIT}{}", texte("cli.aide.langue")),
        format!("{RETRAIT}{}", texte("cli.aide.quand_meme")),
        format!("{RETRAIT}{}", texte("cli.aide.memoire_video_quand_meme")),
        format!("{RETRAIT}{}", texte("cli.aide.sans_echec")),
        texte("cli.aide.codes"),
        texte("cli.commandes_reglages"),
        format!("{RETRAIT}{}", texte("cli.aide.parametres")),
        format!("{RETRAIT}{}", texte("cli.aide.profil")),
        format!("{RETRAIT}{}", texte("cli.aide.avance")),
        texte("cli.aide.reglages_codes"),
        String::new(),
        texte("a_propos.licence"),
        texte("a_propos.aucun_reseau"),
    ]
    .join("\n")
}

/// Refus du mode portable pour cette ligne de commande : le message, suivi de son aide, quand `jlvi-portable.txt` est
/// à côté de l'exe et que le dossier `donnees` est interdit à cet endroit ([`jlvi_core::portable`]). `main.rs` l'écrit
/// et s'arrête avec [`CODE_REFUS`], avant toute lecture des réglages et toute écriture. `None` si l'emplacement est
/// accepté, si `--config` choisit lui-même les réglages, ou si le refus ne vient pas du mode portable
/// (`%LOCALAPPDATA%` illisible : `--config` est alors demandé par la commande, comme avant).
pub fn refus_du_mode_portable(
    arguments: &[String],
    emplacement: &Result<Emplacement, jlvi_core::chemins::Refus>,
) -> Option<String> {
    let refus = emplacement.as_ref().err()?;
    if !portable::est_refus_portable(refus) || analyse::options_de_langue(arguments).1.is_some() {
        return None;
    }
    Some(portable::message_du_refus(refus))
}

/// Texte de `--version`.
pub fn texte_version() -> String {
    format!("{} {}", texte("app.nom"), version_affichee())
}

/// Langue des textes pour cette ligne de commande, à choisir avant [`executer`] : `--langue`, sinon le champ
/// `langue` des réglages (`--config`, fichier ou dossier, sinon ceux du système), sinon l'anglais. `auto` prend
/// `langue_du_systeme` (la langue de l'interface de Windows pour le vrai système), puis le français. Les réglages ne
/// sont lus que sans `--langue`, et seulement leur champ `langue` ; rien n'est écrit. Une ligne incorrecte ne
/// l'empêche pas : son refus sera dans cette langue.
pub fn langue_de_la_ligne(
    arguments: &[String],
    systeme: &Systeme<'_>,
    langue_du_systeme: impl FnOnce() -> Option<Langue>,
) -> Langue {
    let (explicite, fichier) = analyse::options_de_langue(arguments);
    let fichier = match explicite {
        Some(_) => None,
        None => fichier.or_else(|| systeme.config_par_defaut.clone()).map(|fichier| {
            if fichier.is_dir() {
                fichier.join(config::NOM_FICHIER_CONFIG)
            } else {
                fichier
            }
        }),
    };
    config::langue_choisie(explicite, fichier.as_deref(), langue_du_systeme)
}

/// Écrit le texte suivi d'un saut de ligne, puis vide le flux. Une sortie fermée (tube coupé) n'arrête pas
/// `jlvi-launcher.exe` : le texte est simplement perdu.
pub fn ecrire(flux: &mut dyn Write, contenu: &str) {
    let _ = flux
        .write_all(contenu.as_bytes())
        .and_then(|()| flux.write_all(b"\n"))
        .and_then(|()| flux.flush());
}

// ---------------------------------------------------------------------------------------------------------------
// Outils communs aux commandes
// ---------------------------------------------------------------------------------------------------------------

/// Les deux flux de la commande, et son suivi ([`SansSuivi`] en ligne de commande).
pub(crate) struct Sorties<'a> {
    sortie: &'a mut dyn Write,
    erreur: &'a mut dyn Write,
    pub(crate) suivi: &'a mut dyn Suivi,
}

impl Sorties<'_> {
    /// Code de sortie de la commande ; un arrêt écrit son message sur la sortie d'erreur et le donne au suivi.
    fn conclure(&mut self, resultat: Result<u8, Arret>) -> u8 {
        match resultat {
            Ok(code) => code,
            Err(arret) => {
                self.erreur(&arret.message);
                self.suivi.arret(arret.code, &arret.message);
                arret.code
            }
        }
    }

    /// Une ligne de résultat.
    pub(crate) fn ligne(&mut self, texte: &str) {
        ecrire(&mut *self.sortie, texte);
    }

    /// Des lignes de détail, en retrait (un texte sur plusieurs lignes est découpé).
    pub(crate) fn detail(&mut self, texte: &str) {
        for ligne in texte.lines() {
            ecrire(&mut *self.sortie, &format!("{RETRAIT}{ligne}"));
        }
    }

    /// Une ligne d'erreur ou d'avertissement, sur la sortie d'erreur.
    pub(crate) fn erreur(&mut self, texte: &str) {
        ecrire(&mut *self.erreur, texte);
    }
}

/// Arrêt d'une commande : son code de sortie et le message écrit sur la sortie d'erreur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Arret {
    pub(crate) code: u8,
    pub(crate) message: String,
}

impl Arret {
    pub(crate) fn erreur(message: String) -> Self {
        Self {
            code: CODE_ERREUR,
            message,
        }
    }

    pub(crate) fn ligne(message: String) -> Self {
        Self {
            code: CODE_LIGNE_DE_COMMANDE,
            message,
        }
    }

    pub(crate) fn refus(message: String) -> Self {
        Self {
            code: CODE_REFUS,
            message,
        }
    }
}

/// Lit les réglages : `--config`, sinon ceux du système. `--config` donne le fichier `jlvi.json` ou son dossier
/// (`--config D:\JLVI` lit `D:\JLVI\jlvi.json`). Un fichier absent donne les réglages par défaut, avec pour racine son
/// dossier ; rien n'est écrit.
pub(crate) fn charger_config(fichier: Option<&Path>, systeme: &Systeme<'_>) -> Result<Config, Arret> {
    let mut fichier = fichier
        .map(Path::to_path_buf)
        .or_else(|| systeme.config_par_defaut.clone())
        .ok_or_else(|| Arret::ligne(texte("cli.config_introuvable")))?;
    if fichier.is_dir() {
        fichier.push(config::NOM_FICHIER_CONFIG);
    }
    Config::charger_ou_defaut(&fichier).map_err(|erreur| Arret::erreur(erreur.texte()))
}

/// Chemin de `jlvi.json` : `--config` (le fichier ou son dossier), sinon celui du système.
pub(crate) fn chemin_config(fichier: Option<&Path>, systeme: &Systeme<'_>) -> Option<PathBuf> {
    let mut fichier = fichier
        .map(Path::to_path_buf)
        .or_else(|| systeme.config_par_defaut.clone())?;
    if fichier.is_dir() {
        fichier.push(config::NOM_FICHIER_CONFIG);
    }
    Some(fichier)
}

/// Profils de `<racine>\profils` ; un dossier absent n'en contient aucun.
pub(crate) fn lire_profils(config: &Config) -> Result<LectureProfils, Arret> {
    let dossier = config.dossier_profils();
    if !dossier.is_dir() {
        return Ok(LectureProfils::default());
    }
    profils::lire_dossier(&dossier, Some(&config.racine)).map_err(|erreur| Arret::erreur(erreur.texte()))
}

/// Profil demandé (`--profil`, sinon `profil_par_defaut`), casse ignorée. Un profil refusé à la lecture donne son
/// refus ; un nom inconnu donne la liste des profils enregistrés.
pub(crate) fn choisir_profil(config: &Config, nom: Option<&str>) -> Result<Profil, Arret> {
    let nom = nom
        .or(config.profil_par_defaut.as_deref())
        .ok_or_else(|| Arret::ligne(texte("cli.profil_manquant")))?;
    let lecture = lire_profils(config)?;
    if let Some(profil) = lecture
        .profils
        .iter()
        .find(|profil| profil.nom.eq_ignore_ascii_case(nom))
    {
        return Ok(profil.clone());
    }
    let refuse = lecture.erreurs.iter().find(|(fichier, _)| {
        fichier
            .file_stem()
            .is_some_and(|tige| tige.to_string_lossy().eq_ignore_ascii_case(nom))
    });
    if let Some((_, erreur)) = refuse {
        return Err(Arret::refus(erreur.texte()));
    }
    let noms: Vec<&str> = lecture.profils.iter().map(|profil| profil.nom.as_str()).collect();
    let liste = if noms.is_empty() {
        texte("commun.aucun")
    } else {
        noms.join(", ")
    };
    Err(Arret::ligne(texte_avec(
        "cli.profil_inconnu",
        &[("profil", nom), ("liste", &liste)],
    )))
}

/// Vérifie, avant toute écriture, la racine de JLVI et ses [`SOUS_DOSSIERS_ECRITS`] contre les dossiers protégés du
/// profil ([`gardes::proteges_des_donnees`] : dossier du jeu s'il est connu, paquet, sources des copies, dossiers
/// protégés, dossiers des autres lanceurs) : racine ni égale à l'un d'eux ni dedans, sous-dossiers ni liens ni
/// jonctions, ni dans l'un d'eux, ni le contenant. Un refus (code 3) n'écrit rien, pas même dans `jlvi.log`.
pub(crate) fn verifier_ecritures(config: &Config, profil: &Profil, jeu: Option<&Path>) -> Result<(), Arret> {
    gardes::proteges_des_donnees(profil, config, jeu)
        .verifier_racine(&profil.nom, &config.racine, &SOUS_DOSSIERS_ECRITS)
        .map(|_| ())
        .map_err(|refus| {
            let message = match refus.texte_aide() {
                Some(aide) => format!("{}\n{aide}", refus.message),
                None => refus.message,
            };
            Arret::refus(message)
        })
}

/// [`verifier_ecritures`] sans profil choisi (`bilan --rattraper`) : la racine et ses sous-dossiers sont vérifiés pour
/// chaque profil valide dont le dossier du jeu se lit. Si aucun ne donne un dossier du jeu lisible, la racine ne peut
/// pas lui être comparée : refus (`refus.racine_sans_jeu`), rien n'est écrit.
pub(crate) fn verifier_ecritures_de_la_racine(config: &Config) -> Result<(), Arret> {
    let lecture = lire_profils(config)?;
    let mut jeu_lu = false;
    for profil in &lecture.profils {
        if let Ok(jeu) = profil.dossier_jeu() {
            verifier_ecritures(config, profil, Some(&jeu))?;
            jeu_lu = true;
        }
    }
    if !jeu_lu {
        return Err(Arret::refus(texte_avec(
            "refus.racine_sans_jeu",
            &[("dossier", &config.dossier_profils().display().to_string())],
        )));
    }
    Ok(())
}

/// Ajoute une action à `jlvi.log`. Un journal du lanceur impossible à écrire est signalé, sans arrêter la commande.
pub(crate) fn noter(sorties: &mut Sorties<'_>, journaux: &Path, message: &str) {
    let journal = JournalLanceur::dans(journaux);
    if let Err(erreur) = journal.ajouter(message) {
        sorties.erreur(&erreur_ecriture(journal.chemin(), &erreur));
    }
}

/// `erreur.ecriture` pour ce chemin.
pub(crate) fn erreur_ecriture(chemin: &Path, erreur: &dyn std::fmt::Display) -> String {
    texte_avec(
        "erreur.ecriture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use jlvi_core::chemins::Refus;
    use jlvi_core::textes::existe;

    /// Seul un refus du mode portable arrête l'exe, et `--config` le passe (les réglages sont alors choisis).
    #[test]
    fn refus_du_mode_portable_sauf_avec_config() {
        let refus = |aide: Option<&'static str>| Refus {
            cle: "refus.racine",
            aide,
            message: "Refus : la racine de JLVI ne peut pas être D:\\Jeu\\JLVI\\donnees.".to_owned(),
        };
        let ligne = |arguments: &[&str]| arguments.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
        let portable = Err(refus(Some(portable::AIDE_PORTABLE)));
        let message = refus_du_mode_portable(&ligne(&["profils"]), &portable).expect("refus attendu");
        assert!(message.starts_with("Refus : la racine de JLVI"), "{message}");
        assert!(message.contains(portable::MARQUEUR), "l'aide suit le refus : {message}");
        assert!(refus_du_mode_portable(&ligne(&[]), &portable).is_some());
        for avec_config in [
            &["--config", r"D:\JLVI", "profils"][..],
            &["profils", "--config=D:\\JLVI"],
        ] {
            assert_eq!(
                refus_du_mode_portable(&ligne(avec_config), &portable),
                None,
                "{avec_config:?}"
            );
        }
        // %LOCALAPPDATA% illisible : pas un refus du mode portable (la commande demande --config, comme avant).
        let habituel = Err(refus(Some("aide.racine")));
        assert_eq!(refus_du_mode_portable(&ligne(&["profils"]), &habituel), None);
        let accepte = Ok(Emplacement::Portable {
            racine: PathBuf::from(r"D:\JLVI\donnees"),
            marqueur: PathBuf::from(r"D:\JLVI\jlvi-portable.txt"),
        });
        assert_eq!(refus_du_mode_portable(&ligne(&["profils"]), &accepte), None);
    }

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "app.nom",
            "app.titre",
            "app.description",
            "a_propos.version",
            "a_propos.licence",
            "a_propos.aucun_reseau",
            "cli.utilisation",
            "cli.commandes",
            "cli.options_generales",
            "cli.aide.profils",
            "cli.aide.essai",
            "cli.aide.jouer",
            "cli.aide.quand_meme",
            "cli.aide.memoire_video_quand_meme",
            "cli.aide.sans_echec",
            "cli.aide.bilan",
            "cli.aide.diagnostic",
            "cli.aide.importer_sauvegardes",
            "cli.aide.preparer_shaders",
            "cli.aide.machine",
            "cli.aide.configurer",
            "cli.aide.touches",
            "cli.aide.enregistrer_paquet",
            "cli.aide.verifier_sommes",
            "cli.aide.config",
            "cli.aide.langue",
            "cli.langue_inconnue",
            "cli.aide.codes",
            "cli.config_introuvable",
            "cli.profil_manquant",
            "cli.profil_inconnu",
            "commun.aucun",
            "erreur.ecriture",
            "refus.racine",
            "refus.lien_sous_racine",
            "refus.racine_sans_jeu",
            "aide.racine",
            "refus.administrateur",
            "aide.administrateur",
            "refus.elevation_inconnue",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn aide_et_version_en_francais() {
        let aide = texte_aide();
        assert!(aide.contains("Utilisation\u{a0}: jlvi-launcher.exe"));
        assert!(aide.contains(&format!("Version {}", version_affichee())));
        assert!(aide.contains("--version"));
        assert!(aide.contains("--jouer-quand-meme"));
        assert!(aide.contains("--sans-echec, avec jouer ou essai"));
        assert!(aide.contains("--langue <fr, en ou auto>"));
        assert!(aide.contains("--memoire-video-quand-meme passe le seul refus de la mémoire vidéo"));
        assert!(aide.contains("Codes de sortie\u{a0}: 0 réussite"));
        assert!(!aide.contains("[texte manquant"));
        assert_eq!(texte_version(), format!("JLVI {}", version_affichee()));
    }

    #[test]
    fn l_aide_cite_chaque_code_de_sortie() {
        for langue in Langue::TOUTES {
            let codes = jlvi_core::textes::texte_dans(langue, "cli.aide.codes");
            for code in [
                CODE_SUCCES,
                CODE_ERREUR,
                CODE_LIGNE_DE_COMMANDE,
                CODE_REFUS,
                CODE_PARTIE_EN_ERREUR,
                CODE_DOSSIERS_MODIFIES,
            ] {
                let attendu = if code == 0 {
                    format!(": {code} ")
                } else {
                    format!("· {code} ")
                };
                assert!(
                    codes.contains(&attendu),
                    "code {code} absent de cli.aide.codes ({langue:?}) : {codes}"
                );
            }
        }
    }

    /// Les commandes que la ligne de commande accepte : celles d'`analyse`, puis `touches`, celles du Lab, et les
    /// commandes des réglages (`parametres`, `profil`). Chaque module les tire de la même liste que son analyse.
    fn commandes_acceptees() -> Vec<&'static str> {
        let mut commandes: Vec<&'static str> = analyse::noms_des_commandes().collect();
        commandes.push(touches::COMMANDE);
        commandes.extend(lab::COMMANDES);
        commandes.extend(parametres::COMMANDES);
        commandes
    }

    /// Chaque commande réellement acceptée est annoncée dans l'aide, dans chaque langue : dans la liste du début
    /// (`cli.commandes`, ou `cli.commandes_reglages`), et par une ligne d'aide à son nom. Et rien n'y est annoncé que
    /// l'analyse refuserait.
    #[test]
    fn chaque_commande_acceptee_est_annoncee_dans_l_aide() {
        use jlvi_core::textes::{dans_la_langue, texte_dans};
        let commandes = commandes_acceptees();
        let inconnue = |commande: &str| match analyse::analyser(&[commande.to_owned()]) {
            Err(arret) => arret.message == texte_avec("cli.commande_inconnue", &[("commande", commande)]),
            Ok(_) => false,
        };
        assert!(inconnue("commande-inventee"), "une commande inventée est refusée");
        for commande in &commandes {
            assert!(!inconnue(commande), "{commande} : refusée par l'analyse");
        }
        for langue in Langue::TOUTES {
            let annoncees: Vec<String> = ["cli.commandes", "cli.commandes_reglages"]
                .iter()
                .flat_map(|cle| {
                    let liste = texte_dans(langue, cle);
                    let (_, noms) = liste
                        .split_once(':')
                        .unwrap_or_else(|| panic!("{cle} ({langue:?}) sans « : » : {liste}"));
                    noms.split(',').map(|nom| nom.trim().to_owned()).collect::<Vec<_>>()
                })
                .collect();
            let aide = dans_la_langue(langue, texte_aide);
            for commande in &commandes {
                assert!(
                    annoncees.iter().any(|annoncee| annoncee == commande),
                    "{commande} absente de cli.commandes et de cli.commandes_reglages ({langue:?}) : {annoncees:?}"
                );
                let decrite = aide.lines().any(|ligne| {
                    ligne
                        .strip_prefix(RETRAIT)
                        .and_then(|reste| reste.strip_prefix(commande))
                        .is_some_and(|suite| suite.starts_with([' ', ':', '\u{a0}']))
                });
                assert!(decrite, "{commande} sans ligne d'aide ({langue:?})");
            }
            for annoncee in &annoncees {
                assert!(
                    commandes.contains(&annoncee.as_str()),
                    "{annoncee} annoncée dans l'aide ({langue:?}) mais refusée par l'analyse"
                );
            }
        }
    }

    #[test]
    fn langue_choisie_par_l_option_les_reglages_ou_windows() {
        use jlvi_core::textes::ChoixLangue;
        let (fr, en) = (Langue::Francais, Langue::Anglais);
        let dossier = std::env::temp_dir().join(format!("jlvi-langue-ligne-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        let francais = dossier.join("francais");
        let auto = dossier.join("auto");
        let sans_langue = dossier.join("sans-langue");
        for (racine, langue) in [
            (&francais, ChoixLangue::Fixe(fr)),
            (&auto, ChoixLangue::Auto),
            (&sans_langue, ChoixLangue::PAR_DEFAUT),
        ] {
            std::fs::create_dir_all(racine).unwrap();
            let mut reglages = Config::nouvelle(racine.as_path());
            reglages.langue = langue;
            reglages.ecrire(&racine.join(config::NOM_FICHIER_CONFIG)).unwrap();
        }
        let arguments = |liste: &[&str]| -> Vec<String> { liste.iter().map(|a| (*a).to_owned()).collect() };
        let systeme = |config_par_defaut: Option<PathBuf>| Systeme {
            config_par_defaut,
            relever: &gardes::relever,
            verrou_partie: verrou::NOM_VERROU_PARTIE,
            est_eleve: || Some(false),
        };
        let jamais = || -> Option<Langue> { panic!("la langue de Windows ne sert que pour auto") };
        let par_defaut_francais = systeme(Some(francais.join(config::NOM_FICHIER_CONFIG)));
        let sans_defaut = systeme(None);
        let francais_texte = francais.display().to_string();
        let auto_texte = auto.display().to_string();
        let sans_texte = sans_langue.display().to_string();

        // --langue l'emporte, avant ou après la commande, et les réglages ne sont alors pas lus.
        assert_eq!(
            langue_de_la_ligne(&arguments(&["--langue", "en", "profils"]), &par_defaut_francais, jamais),
            en
        );
        assert_eq!(
            langue_de_la_ligne(&arguments(&["profils", "--langue=fr"]), &sans_defaut, jamais),
            fr
        );
        assert_eq!(
            langue_de_la_ligne(
                &arguments(&["--langue", "auto", "profils"]),
                &par_defaut_francais,
                || Some(en)
            ),
            en
        );
        // Sinon le champ langue des réglages : ceux du système, ou ceux de --config (fichier ou dossier).
        assert_eq!(
            langue_de_la_ligne(&arguments(&["profils"]), &par_defaut_francais, jamais),
            fr
        );
        assert_eq!(
            langue_de_la_ligne(&arguments(&["--config", &francais_texte, "x"]), &sans_defaut, jamais),
            fr
        );
        // `auto` dans les réglages : la langue de Windows, et le français si elle est inconnue.
        let ligne = arguments(&["--config", &auto_texte, "profils"]);
        assert_eq!(langue_de_la_ligne(&ligne, &sans_defaut, || Some(en)), en);
        assert_eq!(langue_de_la_ligne(&ligne, &sans_defaut, || None), fr);
        // Ni option ni réglage : l'anglais, sans consulter Windows.
        for config in [vec!["--config", sans_texte.as_str()], vec![]] {
            let ligne = arguments(&[config.as_slice(), &["profils"]].concat());
            assert_eq!(langue_de_la_ligne(&ligne, &sans_defaut, jamais), en, "{ligne:?}");
        }
        // Une langue inconnue est ignorée ici (executer la refuse ensuite).
        assert_eq!(
            langue_de_la_ligne(&arguments(&["--langue", "de"]), &par_defaut_francais, jamais),
            fr
        );
        // Dossier créé par ce test lui-même, sous %TEMP%.
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn executer_retire_la_langue_sans_la_choisir() {
        let systeme = Systeme {
            config_par_defaut: None,
            relever: &gardes::relever,
            verrou_partie: verrou::NOM_VERROU_PARTIE,
            est_eleve: || Some(false),
        };
        let lancer = |liste: &[&str]| {
            let arguments: Vec<String> = liste.iter().map(|a| (*a).to_owned()).collect();
            let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
            let code = executer(&arguments, &systeme, &mut sortie, &mut erreur);
            (
                code,
                String::from_utf8(sortie).unwrap(),
                String::from_utf8(erreur).unwrap(),
            )
        };
        let (code, sortie, _) = lancer(&["--langue", "en", "--version"]);
        assert_eq!((code, sortie.trim_end()), (CODE_SUCCES, texte_version().as_str()));
        let (code, aide, _) = lancer(&["--aide", "--langue=en"]);
        assert_eq!((code, aide.trim_end()), (CODE_SUCCES, texte_aide().as_str()));
        let (code, sortie, erreur) = lancer(&["--langue", "de", "--version"]);
        assert_eq!(code, CODE_LIGNE_DE_COMMANDE);
        assert!(sortie.is_empty());
        assert!(
            erreur.starts_with("Langue inconnue pour --langue\u{a0}: de."),
            "{erreur}"
        );
        // Les textes restent dans la langue du processus : le français dans les tests.
        assert_eq!(jlvi_core::textes::langue(), Langue::Francais);
    }

    #[test]
    fn sans_config_ni_emplacement_par_defaut() {
        let systeme = Systeme {
            config_par_defaut: None,
            relever: &gardes::relever,
            verrou_partie: verrou::NOM_VERROU_PARTIE,
            est_eleve: diagnostic::est_eleve,
        };
        let arret = charger_config(None, &systeme).unwrap_err();
        assert_eq!(arret.code, CODE_LIGNE_DE_COMMANDE);
        assert!(arret.message.contains("--config"), "{}", arret.message);
    }

    #[test]
    fn config_donnee_par_son_dossier() {
        let systeme = Systeme {
            config_par_defaut: None,
            relever: &gardes::relever,
            verrou_partie: verrou::NOM_VERROU_PARTIE,
            est_eleve: diagnostic::est_eleve,
        };
        let dossier = std::env::temp_dir().join(format!("jlvi-config-dossier-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        // Dossier sans jlvi.json : réglages par défaut, avec ce dossier pour racine ; rien n'est écrit.
        let config = charger_config(Some(&dossier), &systeme).expect("dossier sans jlvi.json");
        assert_eq!(config.racine, dossier);
        assert!(!dossier.join(config::NOM_FICHIER_CONFIG).exists());
        // Dossier avec jlvi.json : ce fichier est lu, comme s'il avait été donné lui-même.
        let fichier = dossier.join(config::NOM_FICHIER_CONFIG);
        let mut attendue = Config::nouvelle(dossier.join("ailleurs"));
        attendue.profil_par_defaut = Some("G7".to_owned());
        attendue.ecrire(&fichier).unwrap();
        assert_eq!(charger_config(Some(&dossier), &systeme), Ok(attendue.clone()));
        assert_eq!(charger_config(Some(&fichier), &systeme), Ok(attendue));
        // Dossier créé par ce test lui-même, sous %TEMP%.
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
