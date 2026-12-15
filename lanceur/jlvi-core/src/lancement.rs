//! Lancement d'une partie et diagnostic de sortie (tâche T19, fonctions 7 et 8 du par. 4.1, règle S11).
//!
//! - [`lancer`] démarre l'exe du paquet avec sa sortie standard et sa sortie d'erreur dans **le même** journal, un
//!   fichier neuf du dossier donné, jamais écrasé (`-2`, `-3`… en cas de collision). Le journal est ouvert en ajout
//!   et donné tel quel au processus : JLVI ne relaie aucune ligne, donc rien n'est perdu s'il se ferme, et les
//!   lignes restent dans l'ordre où le jeu les écrit.
//! - [`Partie`] attend la fin ([`Partie::attendre`], ou [`Partie::fin_si_terminee`] sans bloquer) et rend le code
//!   de sortie avec son diagnostic en français ([`Fin`]). La fin est notée à la suite du journal : les lignes
//!   `[jlvi]` du diagnostic, puis le marqueur `[jlvi:fin]`.
//! - Fermer le lanceur ne tue jamais le jeu (S11). Abandonner la [`Partie`] le laisse tourner ; le processus est
//!   sorti, si Windows le permet, de l'objet de tâche du lanceur ; il a sa propre console cachée et son propre
//!   groupe, donc ni Ctrl+C ni la fermeture de la console de `jlvi-launcher.exe` ne l'atteignent.
//! - L'arrêt forcé passe seulement par [`Partie::demander_arret`] puis [`DemandeArret::confirmer`] : jamais
//!   d'arrêt silencieux, et l'arrêt est noté dans le journal.
//! - [`parties_sans_bilan`] trouve les journaux restés sans marqueur de fin (lanceur fermé pendant la partie) et dit
//!   si le jeu y écrit encore ; [`clore_journal`] marque un tel journal une fois son bilan fait.
//!
//! Forme d'un journal de partie :
//!
//! ```text
//! [jlvi:debut] 2026-12-11T10:00:00Z
//! [jlvi] <en-tête donné par l'appelant : profil, paquet, empreinte, variables posées, ligne de commande>
//! <lignes du jeu : sortie standard et sortie d'erreur mêlées, dans l'ordre d'écriture>
//! [jlvi] <diagnostic en français>
//! [jlvi:fin] code=0xC0000005 2026-12-11T10:01:03Z
//! ```
//!
//! Le diagnostic est un port de `diagnose_exit`, `diagnose_exit_code`, `diagnose_panic` et `read_recent_crash_tail`
//! du lanceur vodka (`launcher\src-tauri\src\process.rs`, GPL-3.0), avec les textes de la famille `sortie` de
//! `fr.json`. Les lignes du jeu et de `crashes.log` sont des données (S12) : elles sont recopiées, jamais
//! interprétées.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::textes::{texte, texte_avec};

/// Première ligne d'un journal de partie, suivie de l'heure UTC du lancement.
const MARQUE_DEBUT: &str = "[jlvi:debut]";
/// Dernière ligne écrite par JLVI à la fin de la partie : `[jlvi:fin] code=<code> <heure UTC>`.
const MARQUE_FIN: &str = "[jlvi:fin]";
/// Préfixe des lignes écrites par JLVI dans le journal (en-tête et diagnostic).
const PREFIXE: &str = "[jlvi]";
/// Début commun des trois marques ci-dessus : ces lignes ne viennent pas du jeu.
const PREFIXE_LIGNES_JLVI: &str = "[jlvi";
const CLE_CODE: &str = "code=";
/// Code de la marque de fin quand la partie a fini sans que JLVI voie son code (lanceur fermé entre-temps).
const CODE_INCONNU: &str = "inconnu";
/// Code de la marque de fin quand le jeu n'a pas pu être lancé.
const CODE_AUCUN: &str = "aucun";

/// Taille lue à la fin d'un journal pour y chercher la marque de fin, et à la fin de `crashes.log`.
const TAILLE_FIN: u64 = 64 * 1024;
/// Nombre de lignes de `crashes.log` recopiées dans le diagnostic (comme vodka).
const LIGNES_CRASHES: usize = 24;
/// Dossier du titre dans le dossier de données de la copie, où la couche écrit `crashes.log`.
const DOSSIER_TITRE: &str = "7952987A";
/// Tolérance sur la date de `crashes.log` : le système de fichiers date les écritures au tic d'horloge près.
const TOLERANCE_DATE_CRASHES: Duration = Duration::from_secs(2);
/// Longueur gardée du message d'une panique (comme vodka).
const LONGUEUR_PANIQUE: usize = 160;
/// Nombre de lignes du rapport de plantage gardées : `unhandled exception` puis `title said:` (comme vodka).
const LIGNES_PLANTAGE: usize = 4;
/// Nombre de noms essayés quand le journal existe déjà (`nom.log`, `nom-2.log` … `nom-999.log`).
const COLLISIONS_MAX: u32 = 999;
/// Code de sortie posé par [`Child::kill`] (`TerminateProcess(…, 1)`).
const CODE_ARRET_FORCE: u32 = 1;
/// Sous-commande larp qui règle le tas de shaders NVIDIA. Elle écrit : elle est seulement montrée à l'utilisateur.
const SOUS_COMMANDE_TAS_SHADERS: &str = "nv-profile --mb 2048"; // jlvi-sécurité : lecture seule (texte affiché)

/// `D3D12_ERROR_INVALID_REDIST` (`winerror.h`) : « The D3D12 SDK version configuration of the host exe is invalid ».
/// Rendu par D3D12 quand le runtime que l'exe demande (`D3D12SDKVersion`, `D3D12SDKPath` : voir [`crate::d3d12`]) ne
/// peut pas être pris, le plus souvent parce que `D3D12Core.dll` manque à côté de l'exe.
pub const CODE_RUNTIME_D3D12_INVALIDE: u32 = 0x887E_0003;
/// Le même code écrit en hexadécimal (sans `0x`, en minuscules), en entier signé (un HRESULT écrit comme un `i32`)
/// et en entier non signé.
const RUNTIME_D3D12_HEXADECIMAL: &str = "887e0003";
const RUNTIME_D3D12_SIGNE: &str = "-2005008381";
const RUNTIME_D3D12_NON_SIGNE: &str = "2289958915";

// Codes repris des diagnostics du lanceur vodka 0.6.1 à 0.6.3 (`launcher\src-tauri\src\process.rs`, `diagnose_run`),
// chacun vérifié dans `winerror.h` ou `ntstatus.h` du SDK Windows 10.0.26100 avant d'en écrire le texte.

/// `DXGI_ERROR_DEVICE_RESET` (`winerror.h`) : « The GPU will not respond to more commands, most likely because some
/// other application submitted invalid commands. The calling application should re-create the device and continue. »
pub const CODE_CARTE_REINITIALISEE: u32 = 0x887A_0007;
/// Le même code écrit en hexadécimal, en entier signé et en entier non signé (comme 0x887E0003).
const CARTE_REINITIALISEE_HEXADECIMAL: &str = "887a0007";
const CARTE_REINITIALISEE_SIGNE: &str = "-2005270521";
const CARTE_REINITIALISEE_NON_SIGNE: &str = "2289696775";
/// `STATUS_ILLEGAL_INSTRUCTION` (`ntstatus.h`) : « An attempt was made to execute an illegal instruction. » Sur un
/// processeur Intel, c'est le cas d'une instruction SSE4a de la console (`insertq`, `extrq`) que la couche n'a pas
/// remplacée, ou d'une couche compilée pour un autre processeur.
pub const CODE_INSTRUCTION_ILLEGALE: u32 = 0xC000_001D;
/// `STATUS_BREAKPOINT` (`ntstatus.h`) : « A breakpoint has been reached. » Le jeu s'arrête ainsi sur ses propres
/// assertions (`int3`).
pub const CODE_POINT_D_ARRET: u32 = 0x8000_0003;
/// `ERROR_COMMITMENT_LIMIT` (`winerror.h`) : « The paging file is too small for this operation to complete. » La couche
/// l'écrit `os error 1455` dans le journal.
pub const ERREUR_FICHIER_ECHANGE: u32 = 1455;
/// Code de sortie de larp quand il refuse la carte graphique au démarrage, avant tout dessin : `EXIT_UNSUPPORTED_GPU`
/// de `crates\larp-gpu\src\host.rs` chez larpcity (pas de DXR, ou ni `SV_Barycentrics` ni mesh shaders SM 6.6, avec la
/// ligne `host device: unsupported GPU`), que le lanceur vodka 0.6.3 explique aussi (« Unsupported GPU (exit 78) »).
pub const CODE_CARTE_REFUSEE: u32 = 78;
/// Début du nom de l'image du jeu chargée par la couche (`larp-image-<empreinte>.dll`, `crates\larp-loader\src\
/// prepare.rs`) : les adresses de [`ASSERTIONS_CONNUES`] sont des décalages dans cette image.
const DEBUT_IMAGE_DU_JEU: &str = "larp-image-";
/// Assertions du jeu (0x80000003) à des adresses connues de son image, relevées par vodka 0.6.1 à 0.6.3, et la clé
/// du conseil qui va avec. Une autre adresse donne `sortie.assertion.autre`.
const ASSERTIONS_CONNUES: [(u64, &str); 8] = [
    (0x03E4_2541, "sortie.assertion.ttdb"),
    (0x0223_7178, "sortie.assertion.appdata0"),
    (0x0223_7320, "sortie.assertion.appdata0"),
    (0x0221_9650, "sortie.assertion.dlaa_series_s"),
    (0x01CE_6E13, "sortie.assertion.rpf_abime"),
    (0x029D_EFB1, "sortie.assertion.rpf_abime"),
    (0x0221_5C35, "sortie.assertion.chien_de_garde"),
    (0x023C_F683, "sortie.assertion.chien_de_garde"),
];
// Messages de réparation repris du lanceur vodka 0.7.0 (`launcher\src-tauri\src\process.rs`, `Diagnostics`,
// `diagnose_run`) et de sa proposition #1327 ; code réécrit, textes de fr.json.

/// Décalages du chien de garde de 30 s du jeu dans son image, relevés par vodka : en 0x80000003 comme en 0xC0000005.
const DECALAGES_CHIEN_DE_GARDE: [u64; 2] = [0x0221_5C35, 0x023C_F683];
/// Début et fin de la ligne d'arrêt du jeu après des lectures impossibles de `packs.rpf` (vodka 0.7.0, #927), en
/// minuscules : `larp: unhandled exception 0x80000003 at larp-image-<16 hexadécimaux>.dll+0x4da6315`.
const ARRET_PACKS_DEBUT: &str = "larp: unhandled exception 0x80000003 at larp-image-";
const ARRET_PACKS_FIN: &str = ".dll+0x4da6315";
/// Lignes de la couche au plus entre le premier de deux échecs de lecture de `packs.rpf` et l'arrêt du jeu (vodka 0.7.0 :
/// la pile d'une exception « first-chance » peut compter 40 lignes).
const LIGNES_PACKS_MAX: u64 = 64;
/// Erreur finale de la couche quand elle ne connaît pas la version de l'exe du jeu (vodka 0.7.0, `StartupError::
/// GameBuild`), en minuscules.
const ERREUR_VERSION_DU_JEU: &str =
    "error: no table of the pieces' functions for this build (pieces): streamed buffers cannot be bound";
/// Message de D3D12 quand la configuration du runtime demandé par l'exe est refusée, en minuscules : la couche l'écrit
/// parfois sans le code 0x887E0003 (vodka 0.7.0, `StartupError::Agility`).
const MESSAGE_RUNTIME_D3D12: &str = "the d3d12 sdk version configuration of the host exe is invalid";
/// `STATUS_STACK_BUFFER_OVERRUN` (`ntstatus.h`), l'arrêt rapide (`__fastfail`) : la couche s'arrête ainsi, entre autres,
/// sur un import qu'elle ne fournit pas (vodka #1327).
pub const CODE_ARRET_RAPIDE: u32 = 0xC000_0409;
/// Longueur au plus de `DLL!fonction` relu dans le piège d'un import (comme vodka #1327).
const LONGUEUR_IMPORT_MAX: usize = 240;

/// Début d'une ligne de rapport de plantage de la couche, après `larp: ` (`crates\larp-loader\src\crash.rs`). Une
/// exception « first-chance » ou une ligne de pile (`#1  module+0x…`) n'en est pas une.
const EXCEPTION_NON_GEREE: &str = "unhandled exception ";
/// Longueur au plus du jeton `module+0x…` relu (comme vodka).
const LONGUEUR_SITE_MAX: usize = 120;

/// Ce qu'il faut pour lancer une partie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Demande {
    /// Exe du paquet (ou `jlvi-faux-larp` dans les tests).
    pub exe: PathBuf,
    /// Arguments, passés tels quels (S12).
    pub arguments: Vec<OsString>,
    /// Dossier de travail du processus ; vide : celui du lanceur.
    pub dossier_travail: PathBuf,
    /// Environnement complet du processus (celui de `environnement.rs`), ou `None` pour hériter de celui du
    /// lanceur sans changement.
    pub environnement: Option<Vec<(OsString, OsString)>>,
    /// Dossier des journaux de partie, créé s'il manque.
    pub dossier_journaux: PathBuf,
    /// Nom du journal (`G7-20261211-210405.log`), sans dossier. S'il existe déjà, JLVI essaie `-2`, `-3`…
    pub nom_journal: String,
    /// Lignes d'en-tête (textes `journal.entete.*` déjà remplis), écrites avant le lancement avec le préfixe `[jlvi]`.
    pub entete: Vec<String>,
    /// Dossier de données de la copie (`LARP_DATA_DIR`), pour la fin de `crashes.log` dans le diagnostic.
    pub dossier_donnees: Option<PathBuf>,
    /// Commande du tas de shaders à montrer quand la carte « décroche » ([`commande_tas_shaders_larp`] pour la
    /// famille larp) ; `None` si le paquet n'en a pas de sûre.
    pub commande_tas_shaders: Option<String>,
}

impl Demande {
    /// Demande minimale : l'exe lancé sans argument depuis son dossier, l'environnement du lanceur, aucun en-tête.
    pub fn nouvelle(
        exe: impl Into<PathBuf>,
        dossier_journaux: impl Into<PathBuf>,
        nom_journal: impl Into<String>,
    ) -> Self {
        let exe = exe.into();
        let dossier_travail = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        Self {
            exe,
            arguments: Vec::new(),
            dossier_travail,
            environnement: None,
            dossier_journaux: dossier_journaux.into(),
            nom_journal: nom_journal.into(),
            entete: Vec::new(),
            dossier_donnees: None,
            commande_tas_shaders: None,
        }
    }
}

/// Échec de [`lancer`]. Le texte affiché ([`fmt::Display`]) vient de `fr.json`.
#[derive(Debug)]
pub enum ErreurLancement {
    /// Le nom du journal n'est pas un simple nom de fichier.
    NomJournalInvalide { nom: String },
    /// L'exe n'existe pas.
    ExeIntrouvable { exe: PathBuf },
    /// Le dossier ou le fichier du journal n'a pas pu être créé ou écrit.
    Journal { chemin: PathBuf, source: io::Error },
    /// Windows a refusé de lancer l'exe ; le journal le note et reçoit sa marque de fin.
    Lancement { exe: PathBuf, source: io::Error },
}

impl fmt::Display for ErreurLancement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::NomJournalInvalide { nom } => texte_avec("erreur.interne", &[("detail", &format!("{nom:?}"))]),
            Self::ExeIntrouvable { exe } => texte_avec("refus.exe_absent", &[("exe", &exe.display().to_string())]),
            Self::Journal { chemin, source } => texte_avec(
                "erreur.ecriture",
                &[
                    ("chemin", &chemin.display().to_string()),
                    ("detail", &source.to_string()),
                ],
            ),
            Self::Lancement { exe, source } => texte_avec(
                "erreur.interne",
                &[("detail", &format!("{}\u{a0}: {source}", exe.display()))],
            ),
        };
        f.write_str(&message)
    }
}

impl std::error::Error for ErreurLancement {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Journal { source, .. } | Self::Lancement { source, .. } => Some(source),
            Self::NomJournalInvalide { .. } | Self::ExeIntrouvable { .. } => None,
        }
    }
}

/// Cause retenue par le diagnostic de sortie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Code 0.
    Normale,
    /// Arrêt par le bouton « Arrêter le jeu… », après confirmation.
    ArretForce,
    /// Panique Rust de la couche (ligne `panicked at`), quel que soit le code (101, 0xC0000409…).
    Panique,
    /// 0xC0000005.
    ViolationAcces,
    /// 0x887A0005 ou 0x887A0006 : la carte graphique a « décroché ».
    CarteDecrochee,
    /// 0x887E0003 ([`CODE_RUNTIME_D3D12_INVALIDE`]), en code de sortie ou cité dans le journal : le runtime D3D12 que
    /// demande l'exe n'a pas pu être pris. Il l'emporte sur une panique et sur le code de sortie, qui en découlent.
    RuntimeD3d12Invalide,
    /// 0xE06D7363.
    ExceptionCpp,
    /// 0x887A0007 ([`CODE_CARTE_REINITIALISEE`]), en code de sortie ou cité dans le journal.
    CarteReinitialisee,
    /// Erreur 1455 ([`ERREUR_FICHIER_ECHANGE`]), en code de sortie ou dite dans le journal : le fichier d'échange est
    /// trop petit.
    FichierEchange,
    /// `LLVM ERROR: out of memory` dans le journal : le compilateur de shaders a manqué de mémoire.
    MemoireCompilateur,
    /// Code 78 ([`CODE_CARTE_REFUSEE`]) ou `host device: unsupported GPU` dans le journal.
    CarteRefusee,
    /// 0xC000001D ([`CODE_INSTRUCTION_ILLEGALE`]), en code de sortie ou en dernière exception non gérée du journal.
    InstructionIllegale,
    /// 0x80000003 ([`CODE_POINT_D_ARRET`]) : une assertion du jeu, avec un conseil si son adresse est connue.
    AssertionJeu,
    /// Code 1, et pour dernière ligne de la couche l'erreur de démarrage d'une version de l'exe du jeu qu'elle ne
    /// connaît pas (vodka 0.7.0) : il faut un autre dossier du jeu, ou une autre version du paquet.
    VersionDuJeu,
    /// 0xC0000409 ([`CODE_ARRET_RAPIDE`]) juste après le piège d'un import que la couche ne fournit pas
    /// (`larp: unimplemented import DLL!fonction called`, vodka #1327).
    ImportNonResolu,
    /// Tout autre code.
    CodeInconnu,
}

/// Diagnostic de sortie, en français, prêt à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub cause: Cause,
    /// Phrases du diagnostic, puis, s'il y a lieu, `sortie.fin_crashes_log` et les lignes de `crashes.log` telles
    /// quelles.
    pub lignes: Vec<String>,
}

impl Diagnostic {
    /// Les lignes réunies par des sauts de ligne.
    pub fn texte(&self) -> String {
        self.lignes.join("\n")
    }
}

/// Une ligne remarquable du journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace {
    /// Numéro de la ligne dans le journal, à partir de 1 (pour la surligner).
    pub ligne: u64,
    pub texte: String,
}

/// Lignes du journal qui servent au diagnostic (port de `RunReport` de vodka).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Traces {
    /// Première panique Rust : `panicked at <fichier>:<ligne>:<colonne>:`, suivie de son message.
    pub panique: Option<Trace>,
    /// Rapport de plantage de la couche : `unhandled exception …` puis jusqu'à trois lignes `title said:`.
    pub plantage: Vec<Trace>,
    /// Première ligne qui cite 0x887E0003 ([`CODE_RUNTIME_D3D12_INVALIDE`]), en hexadécimal ou en décimal.
    pub runtime_d3d12: Option<Trace>,
    /// **Dernière** ligne `unhandled exception <code> at <module>+0x<décalage>` du jeu : c'est elle qui a arrêté le
    /// processus ([`site_exception`] la relit).
    pub derniere_exception: Option<Trace>,
    /// Première ligne qui dit le fichier d'échange trop petit (`os error 1455`, `paging file is too small`,
    /// `windows commit limit reached`).
    pub fichier_echange: Option<Trace>,
    /// Première ligne `LLVM ERROR: out of memory`.
    pub memoire_llvm: Option<Trace>,
    /// Première ligne qui cite 0x887A0007 ([`CODE_CARTE_REINITIALISEE`]) ou `DXGI_ERROR_DEVICE_RESET`.
    pub carte_reinitialisee: Option<Trace>,
    /// Première ligne `host device: unsupported GPU` (refus de la carte, code 78).
    pub carte_refusee: Option<Trace>,
    /// Dernière ligne de la couche quand c'est l'erreur d'une version de l'exe du jeu qu'elle ne connaît pas
    /// ([`Cause::VersionDuJeu`]).
    pub version_du_jeu: Option<Trace>,
    /// Dernier piège d'un import non fourni, `larp: unimplemented import DLL!fonction called`, sans exception non gérée
    /// après lui ([`Cause::ImportNonResolu`]).
    pub import_non_resolu: Option<Trace>,
    /// Dernière exception non gérée quand c'est l'arrêt du jeu qui suit deux lectures impossibles de `packs.rpf`
    /// (vodka 0.7.0, #927) : le conseil devient « vérifie les fichiers du jeu ».
    pub packs_rpf: Option<Trace>,
}

/// Lieu d'une exception non gérée, relu dans sa ligne de rapport : `unhandled exception 0x80000003 at
/// larp-image-0123456789abcdef.dll+0x2237178`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteException {
    /// Code de l'exception (0x80000003).
    pub code: u32,
    /// Module, tel qu'écrit (`larp-image-0123456789abcdef.dll`, `larp.exe`).
    pub module: String,
    /// Décalage dans le module.
    pub decalage: u64,
}

impl SiteException {
    /// `module+0x<décalage>` en minuscules hexadécimales, comme la couche l'écrit.
    pub fn texte(&self) -> String {
        format!("{}+0x{:x}", self.module, self.decalage)
    }

    /// Le module est l'image du jeu chargée par la couche (`larp-image-….dll`).
    pub fn dans_l_image_du_jeu(&self) -> bool {
        let module = self.module.to_ascii_lowercase();
        module.starts_with(DEBUT_IMAGE_DU_JEU) && module.ends_with(".dll")
    }
}

/// Fin d'une partie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fin {
    /// Code de sortie sur 32 bits (0xC0000005 reste 0xC0000005).
    pub code: u32,
    /// Vrai si la partie a été arrêtée par [`DemandeArret::confirmer`].
    pub arret_force: bool,
    pub diagnostic: Diagnostic,
    pub traces: Traces,
    /// Journal de la partie.
    pub journal: PathBuf,
    /// Faux si la fin n'a pas pu être écrite dans le journal : il sera alors vu comme sans fin.
    pub journal_clos: bool,
}

/// Une partie lancée. L'abandonner (la laisser tomber, ou [`Partie::abandonner`]) ne tue pas le jeu (S11).
#[derive(Debug)]
pub struct Partie {
    enfant: Child,
    journal: PathBuf,
    debut: SystemTime,
    dossier_donnees: Option<PathBuf>,
    commande_tas_shaders: Option<String>,
    fin: Option<Fin>,
}

impl Partie {
    /// Numéro du processus du jeu.
    pub fn pid(&self) -> u32 {
        self.enfant.id()
    }

    /// Journal de la partie.
    pub fn journal(&self) -> &Path {
        &self.journal
    }

    /// Rend la fin si le jeu est terminé, sans attendre. La fin n'est écrite qu'une fois dans le journal.
    pub fn fin_si_terminee(&mut self) -> io::Result<Option<Fin>> {
        if let Some(fin) = &self.fin {
            return Ok(Some(fin.clone()));
        }
        match self.enfant.try_wait()? {
            Some(statut) => Ok(Some(self.terminer(statut, false))),
            None => Ok(None),
        }
    }

    /// Attend la fin du jeu.
    pub fn attendre(mut self) -> io::Result<Fin> {
        if let Some(fin) = self.fin.take() {
            return Ok(fin);
        }
        let statut = self.enfant.wait()?;
        Ok(self.terminer(statut, false))
    }

    /// Prépare l'arrêt forcé : la demande donne les textes de la confirmation à montrer, et n'arrête le jeu que par
    /// [`DemandeArret::confirmer`]. La laisser tomber revient à annuler.
    pub fn demander_arret(&mut self) -> DemandeArret<'_> {
        DemandeArret { partie: self }
    }

    /// Ferme le lanceur sans toucher au jeu : il continue d'écrire dans son journal, qui restera sans marque de fin
    /// jusqu'à [`clore_journal`].
    pub fn abandonner(self) {
        drop(self);
    }

    fn terminer(&mut self, statut: ExitStatus, arret_force: bool) -> Fin {
        let code = statut.code().unwrap_or(-1) as u32;
        let traces = lire_traces(&self.journal).unwrap_or_default();
        let fin_crashes = match &self.dossier_donnees {
            Some(dossier) if code != 0 && !arret_force => fin_de_crashes_log(dossier, self.debut),
            _ => Vec::new(),
        };
        let diagnostic = diagnostiquer(
            code,
            arret_force,
            &traces,
            &fin_crashes,
            &nom_de_fichier(&self.journal),
            self.commande_tas_shaders.as_deref(),
        );
        // Pic de mémoire vive du processus du jeu, relu sur son handle encore ouvert (le processus est fini : seuls
        // ses compteurs se lisent), avant le diagnostic : le rapport du Lab le reprend (`rapport_lab`).
        let mut lignes: Vec<String> = memoire_du_processus(&self.enfant)
            .map(|memoire| memoire.ligne())
            .into_iter()
            .collect();
        lignes.extend(lignes_jlvi(&diagnostic.lignes));
        lignes.push(marque_fin(&code_affiche(code)));
        let journal_clos = ajouter_au_journal(&self.journal, &lignes).is_ok();
        let fin = Fin {
            code,
            arret_force,
            diagnostic,
            traces,
            journal: self.journal.clone(),
            journal_clos,
        };
        self.fin = Some(fin.clone());
        fin
    }
}

/// Début de la ligne du pic de mémoire vive du processus du jeu, écrite par JLVI à la fin de la partie, avant le
/// diagnostic : `[jlvi:memoire] pic_ram_mo=<Mo> pic_engage_mo=<Mo>` (Mo de 2^20 octets).
pub const MARQUE_MEMOIRE: &str = "[jlvi:memoire]";

/// Pic de mémoire vive du processus du jeu (l'exe de la couche, `jlvi.exe` ou `larp.exe`, où le jeu tourne), lu par
/// `K32GetProcessMemoryInfo` sur le handle de l'enfant à la fin de la partie : rien n'est ouvert ni écrit dans le
/// processus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoireProcessus {
    /// Plus grand ensemble de travail (mémoire vive physique utilisée), en octets.
    pub pic_travail_octets: u64,
    /// Plus grande mémoire engagée (privée), en octets.
    pub pic_engage_octets: u64,
}

impl MemoireProcessus {
    /// La ligne `[jlvi:memoire] …` du journal.
    pub fn ligne(&self) -> String {
        format!(
            "{MARQUE_MEMOIRE} pic_ram_mo={} pic_engage_mo={}",
            self.pic_travail_octets >> 20,
            self.pic_engage_octets >> 20
        )
    }
}

/// Relit une ligne `[jlvi:memoire]` : (pic de mémoire vive, pic de mémoire engagée) en Mo ; `None` si ce n'en est pas
/// une.
pub fn lire_ligne_memoire(ligne: &str) -> Option<(u64, Option<u64>)> {
    let reste = ligne.trim_end().strip_prefix(MARQUE_MEMOIRE)?;
    let mut ram = None;
    let mut engage = None;
    for mot in reste.split_whitespace() {
        if let Some(valeur) = mot.strip_prefix("pic_ram_mo=") {
            ram = valeur.parse().ok();
        } else if let Some(valeur) = mot.strip_prefix("pic_engage_mo=") {
            engage = valeur.parse().ok();
        }
    }
    ram.map(|ram| (ram, engage))
}

/// Pic de mémoire du processus de l'enfant ; `None` si Windows ne le donne pas.
#[cfg(windows)]
fn memoire_du_processus(enfant: &Child) -> Option<MemoireProcessus> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};

    let taille = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
    // SAFETY: structure de données simple, remplie de zéros avant l'appel.
    let mut compteurs: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    compteurs.cb = taille;
    // SAFETY: le handle de l'enfant reste ouvert tant que `enfant` vit ; la structure et sa taille sont les nôtres.
    let lu = unsafe { K32GetProcessMemoryInfo(enfant.as_raw_handle(), &mut compteurs, taille) } != 0;
    (lu && compteurs.PeakWorkingSetSize > 0).then(|| MemoireProcessus {
        pic_travail_octets: compteurs.PeakWorkingSetSize as u64,
        pic_engage_octets: compteurs.PeakPagefileUsage as u64, // jlvi-securite: lecture seule (compteur du processus)
    })
}

#[cfg(not(windows))]
fn memoire_du_processus(_enfant: &Child) -> Option<MemoireProcessus> {
    None
}

/// Demande d'arrêt forcé en attente de confirmation (`confirmation.arreter_jeu.*`).
#[derive(Debug)]
pub struct DemandeArret<'a> {
    partie: &'a mut Partie,
}

impl DemandeArret<'_> {
    /// Titre de la fenêtre de confirmation.
    pub fn titre(&self) -> String {
        texte("confirmation.arreter_jeu.titre")
    }

    /// Texte de la confirmation : il rappelle que la progression non sauvegardée sera perdue.
    pub fn texte(&self) -> String {
        texte("confirmation.arreter_jeu.texte")
    }

    /// Libellé du bouton qui confirme.
    pub fn bouton(&self) -> String {
        texte("confirmation.arreter_jeu.bouton")
    }

    /// Arrête le jeu, attend que son processus soit vraiment fini, et note l'arrêt dans le journal. Si le jeu s'est
    /// terminé seul entre-temps, c'est cette fin-là qui est rendue.
    pub fn confirmer(self) -> io::Result<Fin> {
        let partie = self.partie;
        if let Some(fin) = partie.fin_si_terminee()? {
            return Ok(fin);
        }
        #[cfg(not(windows))]
        arreter_le_groupe(partie.enfant.id());
        // Sous Linux, l'enfant peut déjà être fini par le signal du groupe : kill() échoue alors sans dommage.
        let tue = partie.enfant.kill();
        if cfg!(windows) {
            tue?;
        }
        let statut = partie.enfant.wait()?;
        // Sous Linux, un enfant tué par un signal n'a pas de code de sortie : c'est l'arrêt forcé.
        let arret_force = statut.code().map(|code| code as u32) == Some(CODE_ARRET_FORCE)
            || (cfg!(not(windows)) && statut.code().is_none());
        Ok(partie.terminer(statut, arret_force))
    }
}

/// Lance l'exe de la demande, sa sortie standard et sa sortie d'erreur dans un même journal neuf.
pub fn lancer(demande: &Demande) -> Result<Partie, ErreurLancement> {
    verifier_nom_journal(&demande.nom_journal)?;
    if !demande.exe.is_file() {
        return Err(ErreurLancement::ExeIntrouvable {
            exe: demande.exe.clone(),
        });
    }
    fs::create_dir_all(&demande.dossier_journaux).map_err(|source| ErreurLancement::Journal {
        chemin: demande.dossier_journaux.clone(),
        source,
    })?;
    let debut = SystemTime::now();
    let (journal, mut fichier) = creer_journal(&demande.dossier_journaux, &demande.nom_journal)?;
    let erreur_journal = |source| ErreurLancement::Journal {
        chemin: journal.clone(),
        source,
    };

    let mut entete = vec![format!("{MARQUE_DEBUT} {}", horodatage_utc(debut))];
    entete.extend(lignes_jlvi(&demande.entete));
    fichier
        .write_all(texte_des_lignes(&entete).as_bytes())
        .and_then(|()| fichier.flush())
        .map_err(erreur_journal)?;
    let sortie = fichier.try_clone().map_err(erreur_journal)?;

    let mut commande = commande_de_lancement(&demande.exe, &demande.arguments);
    commande
        .stdin(Stdio::null())
        .stdout(Stdio::from(sortie))
        .stderr(Stdio::from(fichier));
    if !demande.dossier_travail.as_os_str().is_empty() {
        commande.current_dir(&demande.dossier_travail);
    }
    if let Some(environnement) = &demande.environnement {
        commande.env_clear();
        commande.envs(environnement.iter().map(|(nom, valeur)| (nom, valeur)));
    }
    let resultat = demarrer(&mut commande);
    // Ferme tout de suite les poignées du journal gardées par la commande : seul le jeu doit l'avoir ouvert.
    drop(commande);
    match resultat {
        Ok(enfant) => Ok(Partie {
            enfant,
            journal,
            debut,
            dossier_donnees: demande.dossier_donnees.clone(),
            commande_tas_shaders: demande.commande_tas_shaders.clone(),
            fin: None,
        }),
        Err(source) => {
            let erreur = ErreurLancement::Lancement {
                exe: demande.exe.clone(),
                source,
            };
            let mut lignes = lignes_jlvi(&[erreur.to_string()]);
            lignes.push(marque_fin(CODE_AUCUN));
            let _ = ajouter_au_journal(&journal, &lignes);
            Err(erreur)
        }
    }
}

/// Démarre le processus détaché du lanceur (S11) : propre groupe (Ctrl+C), propre console cachée (fermeture de la
/// console du lanceur), et hors de l'objet de tâche du lanceur quand celui-ci le permet. Une tâche qui refuse la
/// sortie fait échouer `CreateProcess` avec ERROR_ACCESS_DENIED : le lancement est alors refait sans la demander.
#[cfg(windows)]
fn demarrer(commande: &mut Command) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;

    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const ERROR_ACCESS_DENIED: i32 = 5;

    let drapeaux = CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
    commande.creation_flags(drapeaux | CREATE_BREAKAWAY_FROM_JOB);
    match commande.spawn() {
        Err(erreur) if erreur.raw_os_error() == Some(ERROR_ACCESS_DENIED) => {
            commande.creation_flags(drapeaux);
            commande.spawn()
        }
        resultat => resultat,
    }
}

/// Sous Linux : le processus a son propre groupe (Ctrl+C du terminal du lanceur ne l'atteint pas, et l'arrêt forcé vise
/// tout le groupe : script, umu-run, Proton ou Wine, et l'exe de la couche).
#[cfg(not(windows))]
fn demarrer(commande: &mut Command) -> io::Result<Child> {
    use std::os::unix::process::CommandExt;

    commande.process_group(0);
    commande.spawn()
}

/// Script qui lance un exe Windows de la couche sous Proton ou Wine, dans le dossier `linux` du paquet
/// (`<paquet>/linux/run.sh`).
pub const SCRIPT_LINUX: &str = "run.sh";
/// Dossier du script [`SCRIPT_LINUX`] dans le paquet.
pub const DOSSIER_SCRIPTS_LINUX: &str = "linux";
/// Option de [`SCRIPT_LINUX`] qui lance l'exe donné avec ses arguments, chemins traduits pour Wine.
pub const OPTION_EXEC_LINUX: &str = "--exec";

/// Commande qui lance `exe` avec `arguments`. Sous Windows, l'exe lui-même. Sous Linux, un exe Windows (`.exe`) passe
/// par `<dossier de l'exe>/linux/run.sh --exec <exe> <arguments…>` : le script choisit Proton (umu-run) ou Wine,
/// traduit les chemins Linux des arguments et des variables `LARP_*` en chemins `Z:\…`, puis lance l'exe. Le script
/// est lancé par son chemin, jamais par un interpréteur nommé dans le code.
pub fn commande_de_lancement(exe: &Path, arguments: &[OsString]) -> Command {
    match script_linux_pour(exe) {
        Some(script) => {
            let mut commande = Command::new(script);
            commande.arg(OPTION_EXEC_LINUX).arg(exe).args(arguments);
            commande
        }
        None => {
            let mut commande = Command::new(exe);
            commande.args(arguments);
            commande
        }
    }
}

/// Le script Linux qui lance `exe`, ou `None` s'il se lance lui-même (Windows, ou exe natif sous Linux).
///
/// Seul un vrai programme Windows (en-tête `MZ`) passe par le script : un programme Linux nommé `.exe` (le faux jeu
/// des tests) se lance lui-même.
pub fn script_linux_pour(exe: &Path) -> Option<PathBuf> {
    if cfg!(windows) || !exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return None;
    }
    let mut entete = [0u8; 2];
    let programme_windows = File::open(exe).and_then(|mut f| f.read_exact(&mut entete)).is_ok() && &entete == b"MZ";
    if !programme_windows {
        return None;
    }
    Some(exe.parent()?.join(DOSSIER_SCRIPTS_LINUX).join(SCRIPT_LINUX))
}

/// Arrête tout le groupe du processus `pid` (sous Linux) : `SIGTERM`, puis `SIGKILL` à ce qui reste après un court
/// délai. Le groupe est celui posé par [`demarrer`] : le jeu, Wine ou Proton et le script, jamais le lanceur.
#[cfg(not(windows))]
fn arreter_le_groupe(pid: u32) {
    let Ok(groupe) = i32::try_from(pid) else { return };
    if groupe <= 1 {
        return;
    }
    // SAFETY: kill(2) avec un numéro de groupe négatif ne touche que ce groupe ; aucun pointeur.
    unsafe { libc::kill(-groupe, libc::SIGTERM) };
    let fin = std::time::Instant::now() + Duration::from_millis(1500);
    while std::time::Instant::now() < fin {
        // SAFETY: signal 0 : simple test d'existence du groupe.
        if unsafe { libc::kill(-groupe, 0) } != 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // SAFETY: même groupe, arrêt immédiat de ce qui reste.
    unsafe { libc::kill(-groupe, libc::SIGKILL) };
}

/// Le nom du journal doit être un simple nom de fichier, sans dossier, lecteur ni flux secondaire.
fn verifier_nom_journal(nom: &str) -> Result<(), ErreurLancement> {
    let simple = !nom.trim().is_empty()
        && !nom.contains(['/', '\\', ':'])
        && Path::new(nom).file_name().is_some_and(|fichier| fichier == nom);
    if simple {
        Ok(())
    } else {
        Err(ErreurLancement::NomJournalInvalide { nom: nom.to_owned() })
    }
}

/// Crée le journal sans jamais écraser un fichier existant : `nom.log`, puis `nom-2.log`, `nom-3.log`…
fn creer_journal(dossier: &Path, nom: &str) -> Result<(PathBuf, File), ErreurLancement> {
    let (base, extension) = match nom.rfind('.') {
        Some(point) if point > 0 => nom.split_at(point),
        _ => (nom, ""),
    };
    for numero in 1..=COLLISIONS_MAX {
        let candidat = if numero == 1 {
            nom.to_owned()
        } else {
            format!("{base}-{numero}{extension}")
        };
        let chemin = dossier.join(candidat);
        match OpenOptions::new().append(true).create_new(true).open(&chemin) {
            Ok(fichier) => return Ok((chemin, fichier)),
            Err(erreur) if erreur.kind() == io::ErrorKind::AlreadyExists => {}
            Err(source) => return Err(ErreurLancement::Journal { chemin, source }),
        }
    }
    Err(ErreurLancement::Journal {
        chemin: dossier.join(nom),
        source: io::Error::from(io::ErrorKind::AlreadyExists),
    })
}

/// Code de sortie tel qu'affiché (`{code}`) : en décimal s'il est petit, sinon en hexadécimal sur 8 chiffres.
pub fn code_affiche(code: u32) -> String {
    if code <= 0xFFFF {
        code.to_string()
    } else {
        format!("0x{code:08X}")
    }
}

/// Relit un code écrit par [`code_affiche`].
fn lire_code(texte: &str) -> Option<u32> {
    match texte.strip_prefix("0x").or_else(|| texte.strip_prefix("0X")) {
        Some(hexadecimal) => u32::from_str_radix(hexadecimal, 16).ok(),
        None => texte.parse().ok(),
    }
}

/// Commande du tas de shaders NVIDIA pour un exe de la famille larp, à lancer soi-même dans une console
/// PowerShell en administrateur (`sortie.carte_decrochee_aide`). JLVI la montre seulement, il ne la lance jamais
/// (S3). Un chemin avec des espaces ou des caractères spéciaux est écrit `& '…'`.
pub fn commande_tas_shaders_larp(exe: &Path) -> String {
    let chemin = exe.display().to_string();
    let simple = !chemin.is_empty()
        && chemin
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '\\' | '/' | ':' | '.' | '_' | '-'));
    if simple {
        format!("{chemin} {SOUS_COMMANDE_TAS_SHADERS}")
    } else {
        format!("& '{}' {SOUS_COMMANDE_TAS_SHADERS}", chemin.replace('\'', "''"))
    }
}

/// Diagnostic de sortie en français (port de `diagnose_exit`, `diagnose_panic` et `diagnose_exit_code` de vodka).
///
/// L'arrêt forcé et le code 0 passent d'abord ; ensuite 0x887E0003, en code ou cité dans le journal (le runtime D3D12
/// du paquet n'a pas pu être pris : la panique ou l'exception qui suit en découle, et son message est gardé) ; puis
/// les causes reprises de vodka 0.6.1 à 0.6.3, par le code ou le journal ([`cause_explicite`] : carte graphique,
/// fichier d'échange, mémoire de LLVM, carte refusée, instruction illégale, assertion du jeu), le message d'une
/// panique gardé à la suite ; puis une panique de la couche l'emporte sur le code (elle finit aussi par 101 ou
/// 0xC0000409, qui ne doivent pas passer pour un problème de mémoire). `fin_crashes` (lignes de `crashes.log` écrites pendant la partie) est ajoutée après
/// le texte, sauf pour une fin normale ou forcée.
pub fn diagnostiquer(
    code: u32,
    arret_force: bool,
    traces: &Traces,
    fin_crashes: &[String],
    journal: &str,
    commande_tas_shaders: Option<&str>,
) -> Diagnostic {
    let code_texte = code_affiche(code);
    let (cause, mut lignes) = if arret_force {
        (Cause::ArretForce, vec![texte("sortie.arret_force")])
    } else if code == 0 {
        (Cause::Normale, vec![texte("sortie.normale")])
    } else if code == CODE_RUNTIME_D3D12_INVALIDE || traces.runtime_d3d12.is_some() {
        let mut lignes = vec![texte("sortie.runtime_d3d12"), texte("sortie.runtime_d3d12_aide")];
        if let Some(panique) = &traces.panique {
            let message = abreger(&panique.texte, LONGUEUR_PANIQUE);
            lignes.push(texte_avec("sortie.panique", &[("message", &message)]));
        }
        (Cause::RuntimeD3d12Invalide, lignes)
    } else if let Some((cause, mut lignes)) = cause_explicite(code, traces, commande_tas_shaders) {
        // La cause l'emporte sur une panique (vodka 0.6.3 : une panique peut avoir été rattrapée avant), dont le
        // message est gardé.
        if let Some(panique) = &traces.panique {
            let message = abreger(&panique.texte, LONGUEUR_PANIQUE);
            lignes.push(texte_avec("sortie.panique", &[("message", &message)]));
        }
        (cause, lignes)
    } else if let Some(panique) = &traces.panique {
        let message = abreger(&panique.texte, LONGUEUR_PANIQUE);
        (
            Cause::Panique,
            vec![texte_avec("sortie.panique", &[("message", &message)])],
        )
    } else {
        match code {
            0xC000_0005 => {
                let mut lignes = vec![texte("sortie.violation_acces")];
                lignes.extend(conseil_violation_acces(traces));
                (Cause::ViolationAcces, lignes)
            }
            0xE06D_7363 => (
                Cause::ExceptionCpp,
                vec![texte_avec("sortie.exception_cpp", &[("code", &code_texte)])],
            ),
            _ => (
                Cause::CodeInconnu,
                vec![texte_avec(
                    "sortie.code_inconnu",
                    &[("code", &code_texte), ("journal", journal)],
                )],
            ),
        }
    };
    if !matches!(cause, Cause::Normale | Cause::ArretForce) && !fin_crashes.is_empty() {
        lignes.push(texte("sortie.fin_crashes_log"));
        lignes.extend(fin_crashes.iter().cloned());
    }
    Diagnostic { cause, lignes }
}

/// Causes dites par le code de sortie ou par le journal, qui l'emportent sur une panique (vodka 0.6.1 à 0.7.0), dans
/// l'ordre : version de l'exe du jeu inconnue de la couche (code 1, sans panique ni exception, erreur finale de la
/// couche), import non fourni (0xC0000409 juste après son piège, vodka #1327), carte graphique (0x887A0005 à
/// 0x887A0007), fichier d'échange (1455), mémoire de LLVM, carte refusée (78), instruction illégale (0xC000001D) et
/// assertion du jeu (0x80000003). Ces deux dernières se reconnaissent aussi à la dernière exception non gérée du
/// journal, sauf si le code de sortie est une autre exception connue. Une assertion précédée de deux lectures
/// impossibles de `packs.rpf` conseille de vérifier les fichiers du jeu (vodka 0.7.0, #927).
fn cause_explicite(code: u32, traces: &Traces, commande_tas_shaders: Option<&str>) -> Option<(Cause, Vec<String>)> {
    if code == 1
        && traces.panique.is_none()
        && traces.derniere_exception.is_none()
        && let Some(trace) = &traces.version_du_jeu
    {
        let message = abreger(&trace.texte, LONGUEUR_PANIQUE);
        return Some((
            Cause::VersionDuJeu,
            vec![
                texte_avec("sortie.version_du_jeu", &[("message", &message)]),
                texte("sortie.version_du_jeu_aide"),
            ],
        ));
    }
    if code == CODE_ARRET_RAPIDE
        && let Some(import) = traces
            .import_non_resolu
            .as_ref()
            .and_then(|trace| import_non_resolu(&trace.texte))
    {
        return Some((
            Cause::ImportNonResolu,
            vec![
                texte_avec("sortie.import_non_resolu", &[("detail", import)]),
                texte("sortie.import_non_resolu_aide"),
            ],
        ));
    }
    let site = traces
        .derniere_exception
        .as_ref()
        .and_then(|trace| site_exception(&trace.texte));
    let autre_exception_en_code = matches!(code, 0xC000_0005 | 0xE06D_7363);
    let exception = |attendue: u32| {
        code == attendue || (!autre_exception_en_code && site.as_ref().is_some_and(|site| site.code == attendue))
    };
    let lieu = |attendue: u32| {
        site.as_ref()
            .filter(|site| site.code == attendue)
            .map(|site| texte_avec("sortie.lieu", &[("site", &site.texte())]))
    };
    if matches!(code, 0x887A_0005 | 0x887A_0006) {
        let mut lignes = vec![texte("sortie.carte_decrochee")];
        if let Some(commande) = commande_tas_shaders {
            lignes.push(texte_avec("sortie.carte_decrochee_aide", &[("commande", commande)]));
        }
        return Some((Cause::CarteDecrochee, lignes));
    }
    if code == CODE_CARTE_REINITIALISEE || traces.carte_reinitialisee.is_some() {
        return Some((Cause::CarteReinitialisee, vec![texte("sortie.carte_reinitialisee")]));
    }
    if code == ERREUR_FICHIER_ECHANGE || traces.fichier_echange.is_some() {
        return Some((Cause::FichierEchange, vec![texte("sortie.fichier_echange")]));
    }
    if traces.memoire_llvm.is_some() {
        return Some((Cause::MemoireCompilateur, vec![texte("sortie.memoire_compilateur")]));
    }
    if code == CODE_CARTE_REFUSEE || traces.carte_refusee.is_some() {
        return Some((Cause::CarteRefusee, vec![texte("sortie.carte_refusee")]));
    }
    if exception(CODE_INSTRUCTION_ILLEGALE) {
        let mut lignes = vec![texte("sortie.instruction_illegale")];
        lignes.extend(lieu(CODE_INSTRUCTION_ILLEGALE));
        return Some((Cause::InstructionIllegale, lignes));
    }
    if exception(CODE_POINT_D_ARRET) {
        let conseil = if code == CODE_POINT_D_ARRET && traces.packs_rpf.is_some() {
            "sortie.assertion.packs_rpf"
        } else {
            site.as_ref()
                .filter(|site| site.code == CODE_POINT_D_ARRET && site.dans_l_image_du_jeu())
                .and_then(|site| {
                    ASSERTIONS_CONNUES
                        .iter()
                        .find(|(decalage, _)| *decalage == site.decalage)
                })
                .map_or("sortie.assertion.autre", |(_, cle)| *cle)
        };
        let mut lignes = vec![texte("sortie.assertion_jeu")];
        lignes.extend(lieu(CODE_POINT_D_ARRET));
        lignes.push(texte(conseil));
        return Some((Cause::AssertionJeu, lignes));
    }
    None
}

/// Lieu et conseil d'une violation d'accès (0xC0000005) selon le module où le jeu s'est arrêté, repris de
/// `diagnose_run` de vodka 0.6.3 et 0.7.0 : chien de garde de 30 s du jeu, compilateur de shaders d'AMD, pilote NVIDIA
/// ou génération d'images, code du jeu lui-même. Rien pour un autre module (la couche elle-même, par exemple).
fn conseil_violation_acces(traces: &Traces) -> Vec<String> {
    let Some(site) = traces
        .derniere_exception
        .as_ref()
        .and_then(|trace| site_exception(&trace.texte))
        .filter(|site| site.code == 0xC000_0005)
    else {
        return Vec::new();
    };
    let module = site.module.to_ascii_lowercase();
    let cle = if site.dans_l_image_du_jeu() && DECALAGES_CHIEN_DE_GARDE.contains(&site.decalage) {
        "sortie.assertion.chien_de_garde"
    } else if module == "amdxc64.dll" {
        "sortie.violation.compilateur_amd"
    } else if module == "nvwgf2umx.dll" || module == "sl.interposer.dll" || module.contains("mfgunlocker") {
        "sortie.violation.pilote_nvidia"
    } else if site.dans_l_image_du_jeu() {
        "sortie.violation.code_du_jeu"
    } else {
        return Vec::new();
    };
    vec![texte_avec("sortie.lieu", &[("site", &site.texte())]), texte(cle)]
}

/// `DLL!fonction` d'une ligne de piège d'import de la couche, exactement `larp: unimplemented import DLL!fonction
/// called` (vodka #1327) ; `None` pour toute autre ligne, un avertissement de la couche ou une ligne citée par le jeu.
fn import_non_resolu(ligne: &str) -> Option<&str> {
    let import = ligne
        .trim()
        .strip_prefix("larp: unimplemented import ")?
        .strip_suffix(" called")?;
    let (dll, fonction) = import.split_once('!')?;
    let valide = !dll.is_empty()
        && !fonction.is_empty()
        && !fonction.contains('!')
        && import.len() <= LONGUEUR_IMPORT_MAX
        && import.bytes().all(|octet| octet.is_ascii_graphic());
    valide.then_some(import)
}

/// Une lecture de `packs.rpf` dite par la couche (vodka 0.7.0, #927).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LecturePacks {
    /// Échec définitif d'une lecture compressée de `packs.rpf`, à ce décalage dans l'archive.
    Echec(u64),
    /// Autre requête en échec : les échecs relevés avant elle ne comptent plus.
    AutreEchec,
    /// Lecture reprise avec succès, au décalage dit s'il se lit.
    Reprise(Option<u64>),
}

/// Lit une ligne de la couche (en minuscules, sans espaces autour) : `dstorage: request failed: zlib (…) options=0x1
/// archive="packs.rpf" offset=<n> … hr=0x8007000d`, ou `dstorage: retried archive read with zlib-rs
/// archive="packs.rpf" offset=<n> … recovered=true`. L'horodatage de tête du journal de la couche est retiré d'abord.
fn lecture_packs(minuscules: &str) -> Option<LecturePacks> {
    let ligne = minuscules
        .split_once(' ')
        .filter(|(horodatage, _)| horodatage.ends_with('z') && horodatage.starts_with(|c: char| c.is_ascii_digit()))
        .map_or(minuscules, |(_, reste)| reste.trim_start());
    if let Some(raison) = ligne.strip_prefix("warn larp_hle::modules::dstorage: dstorage: request failed: ") {
        let decalage = raison
            .strip_prefix("zlib (")
            .and_then(|suite| suite.split_once(") options="))
            .and_then(|(_, champs)| champs.strip_prefix("0x1 archive=\"packs.rpf\" offset="))
            .and_then(|champs| champs.strip_suffix(" hr=0x8007000d"))
            .and_then(|champs| champs.split_once(' '))
            .and_then(|(decalage, _)| decalage.parse::<u64>().ok());
        return Some(decalage.map_or(LecturePacks::AutreEchec, LecturePacks::Echec));
    }
    let champs = ligne.strip_prefix(
        "warn larp_hle::modules::dstorage::inflate_cache: dstorage: retried archive read with zlib-rs \
         archive=\"packs.rpf\" offset=",
    )?;
    champs.ends_with(" recovered=true").then(|| {
        LecturePacks::Reprise(
            champs
                .split_once(' ')
                .and_then(|(decalage, _)| decalage.parse::<u64>().ok()),
        )
    })
}

/// Ligne d'arrêt du jeu sur `packs.rpf` illisible (en minuscules, sans espaces autour) : le point d'arrêt
/// `0x80000003` à `larp-image-<16 hexadécimaux>.dll+0x4da6315`, rien après.
fn est_arret_packs(minuscules: &str) -> bool {
    minuscules
        .strip_prefix(ARRET_PACKS_DEBUT)
        .and_then(|site| site.strip_suffix(ARRET_PACKS_FIN))
        .is_some_and(|empreinte| empreinte.len() == 16 && empreinte.bytes().all(|octet| octet.is_ascii_hexdigit()))
}

/// Début d'un rapport de plantage de la couche (en minuscules, sans espaces autour), comme vodka 0.7.0 les compte :
/// exception non gérée, panne de la carte, limite de mémoire de Windows, mémoire de LLVM.
fn est_debut_de_plantage(minuscules: &str) -> bool {
    minuscules.starts_with("larp: unhandled exception ")
        || minuscules.starts_with("larp: host gpu failure:")
        || minuscules.starts_with("larp: windows commit limit reached")
        || minuscules.starts_with("llvm error: out of memory")
}

/// Garde les `longueur` premiers caractères, avec « … » si le texte est coupé.
fn abreger(texte: &str, longueur: usize) -> String {
    let mut court: String = texte.chars().take(longueur).collect();
    if court.len() < texte.len() {
        court.push('…');
    }
    court
}

/// Lit tout le journal, ligne par ligne, et relève la première panique, le rapport de plantage de la couche et la
/// première ligne qui cite 0x887E0003. Les lignes écrites par JLVI sont ignorées ; les octets invalides en UTF-8 sont
/// remplacés.
///
/// Repris de vodka 0.7.0 : la dernière ligne de la couche si c'est l'erreur d'une version du jeu inconnue, le dernier
/// piège d'un import non fourni (#1327), et l'arrêt du jeu qui suit de près deux lectures impossibles de `packs.rpf`
/// (#927). vodka mesure ce « de près » en temps, pendant la partie ; le journal relu ensuite n'a pas toujours d'heure :
/// JLVI le mesure en lignes de la couche ([`LIGNES_PACKS_MAX`]).
pub fn lire_traces(journal: &Path) -> io::Result<Traces> {
    let mut lecteur = BufReader::new(File::open(journal)?);
    let mut traces = Traces::default();
    let mut octets = Vec::new();
    let mut numero = 0u64;
    let mut message_de_panique_a_suivre = false;
    // Lectures de packs.rpf : les deux derniers échecs (rang parmi les lignes de la couche, décalage dans l'archive),
    // relevés jusqu'au premier rapport de plantage, comme vodka 0.7.0.
    let mut echecs_packs: [Option<(u64, u64)>; 2] = [None; 2];
    let mut lignes_de_la_couche = 0u64;
    let mut plantage_vu = false;
    let mut derniere_ligne: Option<Trace> = None;
    loop {
        octets.clear();
        if lecteur.read_until(b'\n', &mut octets)? == 0 {
            break;
        }
        numero += 1;
        let ligne = String::from_utf8_lossy(&octets);
        let ligne = ligne.trim_end_matches(['\n', '\r']);
        if ligne.starts_with(PREFIXE_LIGNES_JLVI) {
            continue;
        }
        if std::mem::take(&mut message_de_panique_a_suivre)
            && let Some(panique) = traces.panique.as_mut()
            && !ligne.trim().is_empty()
        {
            panique.texte.push(' ');
            panique.texte.push_str(ligne.trim());
        }
        let minuscules = ligne.to_ascii_lowercase();
        if traces.panique.is_none()
            && let Some(position) = minuscules.find("panicked at ")
        {
            let texte = ligne[position..].trim().to_owned();
            // Depuis Rust 1.73, le message suit sur la ligne d'après : `panicked at fichier:ligne:colonne:`.
            message_de_panique_a_suivre = texte.ends_with(':');
            traces.panique = Some(Trace { ligne: numero, texte });
        }
        let debut_du_rapport = traces.plantage.is_empty() && minuscules.contains("larp: unhandled exception");
        let suite_du_rapport = !traces.plantage.is_empty()
            && traces.plantage.len() < LIGNES_PLANTAGE
            && minuscules.trim_start().starts_with("title said:");
        if debut_du_rapport || suite_du_rapport {
            let texte = ligne.trim();
            let texte = texte.strip_prefix("larp: ").unwrap_or(texte).to_owned();
            traces.plantage.push(Trace { ligne: numero, texte });
        }
        let trace = || {
            Some(Trace {
                ligne: numero,
                texte: ligne.trim().to_owned(),
            })
        };
        if traces.runtime_d3d12.is_none() && cite_runtime_d3d12_invalide(&minuscules) {
            traces.runtime_d3d12 = trace();
        }
        // Codes repris de vodka 0.6.1 à 0.6.3 : la dernière exception non gérée, puis la première ligne de chaque cause.
        if est_exception_non_geree(ligne) {
            traces.derniere_exception = trace();
            // Une exception non gérée après le piège d'un import : c'est elle qui a arrêté le jeu (vodka #1327).
            traces.import_non_resolu = None;
        } else if import_non_resolu(ligne).is_some() {
            traces.import_non_resolu = trace();
        }
        // vodka 0.7.0 : lectures de packs.rpf avant le premier rapport de plantage, et la dernière ligne de la couche.
        let nette = minuscules.trim();
        if !nette.is_empty() {
            derniere_ligne = trace();
            if est_debut_de_plantage(nette) {
                let [ancien, _] = std::mem::take(&mut echecs_packs);
                let proche = ancien.is_some_and(|(rang, _)| lignes_de_la_couche - rang < LIGNES_PACKS_MAX);
                traces.packs_rpf = if proche && est_arret_packs(nette) {
                    trace()
                } else {
                    None
                };
                plantage_vu = true;
            } else if !plantage_vu {
                lignes_de_la_couche += 1;
                match lecture_packs(nette) {
                    Some(LecturePacks::Echec(decalage)) => {
                        echecs_packs = [echecs_packs[1], Some((lignes_de_la_couche, decalage))];
                    }
                    Some(LecturePacks::AutreEchec) => echecs_packs = [None; 2],
                    Some(LecturePacks::Reprise(decalage)) => {
                        // Plusieurs lectures du même fichier peuvent être en cours : seule la reprise d'un des échecs
                        // relevés (ou d'un décalage illisible) les efface.
                        if decalage.is_none() || echecs_packs.iter().flatten().any(|echec| Some(echec.1) == decalage) {
                            echecs_packs = [None; 2];
                        }
                    }
                    None => {}
                }
            }
        }
        if traces.fichier_echange.is_none() && cite_fichier_echange(&minuscules) {
            traces.fichier_echange = trace();
        }
        if traces.memoire_llvm.is_none() && minuscules.contains("llvm error: out of memory") {
            traces.memoire_llvm = trace();
        }
        if traces.carte_reinitialisee.is_none() && cite_carte_reinitialisee(&minuscules) {
            traces.carte_reinitialisee = trace();
        }
        if traces.carte_refusee.is_none() && minuscules.contains("host device: unsupported gpu") {
            traces.carte_refusee = trace();
        }
    }
    traces.version_du_jeu = derniere_ligne.filter(|trace| trace.texte.to_ascii_lowercase() == ERREUR_VERSION_DU_JEU);
    Ok(traces)
}

/// La ligne (en minuscules) cite 0x887E0003 : en hexadécimal (`0x887E0003`, `HRESULT(0x887e0003)`, `887E0003`), en
/// entier signé (`-2005008381`) ou non signé (`2289958915`). Le nombre doit être isolé : `0x1887E0003` ou
/// `22899589150` ne comptent pas. Le message de D3D12 seul (`The D3D12 SDK version configuration of the host exe is
/// invalid`), que la couche écrit parfois sans le code, compte aussi (vodka 0.7.0).
fn cite_runtime_d3d12_invalide(minuscules: &str) -> bool {
    let decimal = |c: char| c.is_ascii_digit();
    contient_isole(minuscules, RUNTIME_D3D12_HEXADECIMAL, |c| c.is_ascii_hexdigit())
        || contient_isole(minuscules, RUNTIME_D3D12_SIGNE, decimal)
        || contient_isole(minuscules, RUNTIME_D3D12_NON_SIGNE, |c| decimal(c) || c == '-')
        || minuscules.contains(MESSAGE_RUNTIME_D3D12)
}

/// La ligne (en minuscules) dit le fichier d'échange trop petit : `os error 1455` (le nombre isolé), le message de
/// Windows `paging file is too small`, ou `windows commit limit reached` (vodka 0.6.3), ou `ERROR_COMMITMENT_LIMIT`.
fn cite_fichier_echange(minuscules: &str) -> bool {
    contient_isole(minuscules, "os error 1455", |c| c.is_ascii_digit())
        || minuscules.contains("paging file is too small")
        || minuscules.contains("windows commit limit reached")
        || minuscules.contains("error_commitment_limit")
}

/// La ligne (en minuscules) cite 0x887A0007 ([`CODE_CARTE_REINITIALISEE`]) : en hexadécimal, en entier signé ou non
/// signé, le nombre isolé comme pour 0x887E0003, ou par son nom `DXGI_ERROR_DEVICE_RESET`.
fn cite_carte_reinitialisee(minuscules: &str) -> bool {
    let decimal = |c: char| c.is_ascii_digit();
    contient_isole(minuscules, CARTE_REINITIALISEE_HEXADECIMAL, |c| c.is_ascii_hexdigit())
        || contient_isole(minuscules, CARTE_REINITIALISEE_SIGNE, decimal)
        || contient_isole(minuscules, CARTE_REINITIALISEE_NON_SIGNE, |c| decimal(c) || c == '-')
        || minuscules.contains("dxgi_error_device_reset")
}

/// Lieu de l'exception d'une ligne de rapport `[larp: ]unhandled exception <code> at <module>+0x<décalage>[ …]`
/// (port de `fault_site` de vodka 0.6.3) ; `None` pour toute autre ligne.
pub fn site_exception(ligne: &str) -> Option<SiteException> {
    let ligne = ligne.trim();
    let ligne = ligne.strip_prefix("larp: ").unwrap_or(ligne);
    let debut = ligne.get(..EXCEPTION_NON_GEREE.len())?;
    if !debut.eq_ignore_ascii_case(EXCEPTION_NON_GEREE) {
        return None;
    }
    let (code, lieu) = ligne[EXCEPTION_NON_GEREE.len()..].split_once(" at ")?;
    let code = code.trim();
    let hexadecimal = code.strip_prefix("0x").or_else(|| code.strip_prefix("0X"))?;
    let code = u32::from_str_radix(hexadecimal, 16).ok()?;
    let jeton = lieu.split_whitespace().next()?;
    if jeton.len() > LONGUEUR_SITE_MAX {
        return None;
    }
    let (module, decalage) = jeton.rsplit_once("+0x")?;
    if module.is_empty() || decalage.is_empty() || !decalage.bytes().all(|octet| octet.is_ascii_hexdigit()) {
        return None;
    }
    Some(SiteException {
        code,
        module: module.to_owned(),
        decalage: u64::from_str_radix(decalage, 16).ok()?,
    })
}

/// La ligne est une ligne de rapport `[larp: ]unhandled exception …` (casse ignorée).
fn est_exception_non_geree(ligne: &str) -> bool {
    let ligne = ligne.trim_start();
    ligne
        .strip_prefix("larp: ")
        .unwrap_or(ligne)
        .get(..EXCEPTION_NON_GEREE.len())
        .is_some_and(|debut| debut.eq_ignore_ascii_case(EXCEPTION_NON_GEREE))
}

/// `texte` contient `motif` sans caractère `colle` juste avant ni juste après.
fn contient_isole(texte: &str, motif: &str, colle: impl Fn(char) -> bool) -> bool {
    texte.match_indices(motif).any(|(debut, _)| {
        let avant = texte[..debut].chars().next_back();
        let apres = texte[debut + motif.len()..].chars().next();
        !avant.is_some_and(&colle) && !apres.is_some_and(&colle)
    })
}

/// Dernières lignes de `<données>\7952987A\crashes.log`, s'il a été écrit pendant la partie (port de
/// `read_recent_crash_tail` de vodka, qui prenait les 120 dernières secondes).
fn fin_de_crashes_log(dossier_donnees: &Path, debut: SystemTime) -> Vec<String> {
    let chemin = dossier_donnees.join(DOSSIER_TITRE).join("crashes.log");
    let depuis = debut.checked_sub(TOLERANCE_DATE_CRASHES).unwrap_or(debut);
    let recent = fs::metadata(&chemin)
        .and_then(|meta| meta.modified())
        .is_ok_and(|date| date >= depuis);
    if !recent {
        return Vec::new();
    }
    let Ok(texte) = lire_fin_de_fichier(&chemin, TAILLE_FIN) else {
        return Vec::new();
    };
    let lignes: Vec<String> = texte
        .lines()
        .map(str::trim_end)
        .filter(|ligne| !ligne.is_empty())
        .map(str::to_owned)
        .collect();
    let premiere = lignes.len().saturating_sub(LIGNES_CRASHES);
    lignes[premiere..].to_vec()
}

/// État d'un fichier du dossier des journaux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatJournal {
    /// Le jeu écrit encore dans ce journal (partie en cours, peut-être lancée par un JLVI fermé depuis).
    EnCours,
    /// Le jeu a fini mais sa fin n'a pas été notée : partie restée sans bilan.
    SansFin,
    /// Fin notée, avec le code de sortie s'il est connu.
    Termine { code: Option<u32> },
    /// Ce n'est pas un journal de partie de JLVI (`jlvi.log`, autre fichier).
    Etranger,
}

/// Lit l'état d'un journal : marque de début, fichier encore ouvert en écriture par le jeu, marque de fin.
pub fn etat_journal(chemin: &Path) -> io::Result<EtatJournal> {
    if !commence_par_la_marque_de_debut(chemin)? {
        return Ok(EtatJournal::Etranger);
    }
    if ouvert_en_ecriture(chemin)? {
        return Ok(EtatJournal::EnCours);
    }
    let fin = lire_fin_de_fichier(chemin, TAILLE_FIN)?;
    let code = fin.lines().rev().find_map(lire_marque_fin);
    Ok(match code {
        Some(code) => EtatJournal::Termine { code },
        None => EtatJournal::SansFin,
    })
}

/// Journal de partie sans marque de fin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartieSansFin {
    pub journal: PathBuf,
    /// Vrai si le jeu y écrit encore : son bilan attendra la fin de la partie.
    pub en_cours: bool,
}

/// Journaux de partie (`*.log` du dossier, sans les sous-dossiers) restés sans marque de fin, par ordre de nom. Un
/// dossier absent n'en contient aucun.
pub fn parties_sans_bilan(dossier: &Path) -> io::Result<Vec<PartieSansFin>> {
    let entrees = match fs::read_dir(dossier) {
        Ok(entrees) => entrees,
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(erreur) => return Err(erreur),
    };
    let mut journaux = Vec::new();
    for entree in entrees {
        let entree = entree?;
        let chemin = entree.path();
        let est_un_journal = chemin
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("log"));
        if est_un_journal && entree.file_type()?.is_file() {
            journaux.push(chemin);
        }
    }
    journaux.sort();
    let mut sans_fin = Vec::new();
    for journal in journaux {
        let en_cours = match etat_journal(&journal)? {
            EtatJournal::EnCours => true,
            EtatJournal::SansFin => false,
            EtatJournal::Termine { .. } | EtatJournal::Etranger => continue,
        };
        sans_fin.push(PartieSansFin { journal, en_cours });
    }
    Ok(sans_fin)
}

/// Marque la fin d'une partie restée sans bilan, une fois son bilan fait : la ligne `partie.sans_bilan` (avec
/// `date` au format JJ/MM/AAAA), puis une marque de fin au code inconnu. Rend faux, sans rien écrire, si le
/// journal n'est pas sans fin (jeu encore en cours, fin déjà notée, ou autre fichier).
pub fn clore_journal(journal: &Path, date: &str) -> io::Result<bool> {
    if etat_journal(journal)? != EtatJournal::SansFin {
        return Ok(false);
    }
    let note = texte_avec(
        "partie.sans_bilan",
        &[("date", date), ("journal", &nom_de_fichier(journal))],
    );
    let mut lignes = lignes_jlvi(&[note]);
    lignes.push(marque_fin(CODE_INCONNU));
    ajouter_au_journal(journal, &lignes)?;
    Ok(true)
}

/// Lignes préfixées par `[jlvi]`, une par ligne de texte (un texte sur plusieurs lignes est découpé).
fn lignes_jlvi(textes: &[String]) -> Vec<String> {
    textes
        .iter()
        .flat_map(|texte| texte.lines())
        .map(|ligne| format!("{PREFIXE} {ligne}"))
        .collect()
}

fn marque_fin(code: &str) -> String {
    format!("{MARQUE_FIN} {CLE_CODE}{code} {}", horodatage_utc(SystemTime::now()))
}

/// Code d'une ligne de marque de fin : `Some(None)` pour un code inconnu ou absent, `None` si ce n'en est pas une.
fn lire_marque_fin(ligne: &str) -> Option<Option<u32>> {
    let reste = ligne.strip_prefix(MARQUE_FIN)?;
    let code = reste
        .split_whitespace()
        .next()
        .and_then(|mot| mot.strip_prefix(CLE_CODE))
        .and_then(lire_code);
    Some(code)
}

fn texte_des_lignes(lignes: &[String]) -> String {
    let mut texte = String::new();
    for ligne in lignes {
        texte.push_str(ligne);
        texte.push('\n');
    }
    texte
}

/// Ajoute les lignes à la fin du journal, en une écriture.
fn ajouter_au_journal(journal: &Path, lignes: &[String]) -> io::Result<()> {
    let mut fichier = OpenOptions::new().append(true).open(journal)?;
    fichier.write_all(texte_des_lignes(lignes).as_bytes())?;
    fichier.flush()
}

fn commence_par_la_marque_de_debut(chemin: &Path) -> io::Result<bool> {
    let mut debut = Vec::with_capacity(MARQUE_DEBUT.len());
    File::open(chemin)?
        .take(MARQUE_DEBUT.len() as u64)
        .read_to_end(&mut debut)?;
    Ok(debut == MARQUE_DEBUT.as_bytes())
}

/// Vrai si un processus garde le fichier ouvert en écriture : l'ouvrir en refusant le partage en écriture échoue
/// alors sur ERROR_SHARING_VIOLATION. Le jeu garde son journal ouvert jusqu'à sa fin ; un lecteur ne gêne pas.
#[cfg(windows)]
fn ouvert_en_ecriture(chemin: &Path) -> io::Result<bool> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const ERROR_SHARING_VIOLATION: i32 = 32;

    match OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(chemin) {
        Ok(_) => Ok(false),
        Err(erreur) if erreur.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => Ok(true),
        Err(erreur) => Err(erreur),
    }
}

/// Sous Linux : vrai si un processus de l'utilisateur tient le fichier ouvert en écriture, d'après `/proc/<pid>/fd`
/// (lien vers le fichier) et `/proc/<pid>/fdinfo` (mode d'ouverture). Les processus d'autres utilisateurs ne se lisent
/// pas et sont ignorés.
#[cfg(not(windows))]
fn ouvert_en_ecriture(chemin: &Path) -> io::Result<bool> {
    let cible = fs::canonicalize(chemin)?;
    for processus in fs::read_dir("/proc")?.flatten() {
        if !processus.file_name().to_string_lossy().bytes().all(|o| o.is_ascii_digit()) {
            continue;
        }
        let Ok(descripteurs) = fs::read_dir(processus.path().join("fd")) else { continue };
        for descripteur in descripteurs.flatten() {
            if fs::read_link(descripteur.path()).ok().as_deref() != Some(cible.as_path()) {
                continue;
            }
            let infos = fs::read_to_string(processus.path().join("fdinfo").join(descripteur.file_name()))
                .unwrap_or_default();
            let drapeaux = infos
                .lines()
                .find_map(|l| l.strip_prefix("flags:"))
                .and_then(|v| u32::from_str_radix(v.trim(), 8).ok())
                .unwrap_or(0);
            // O_WRONLY (1) ou O_RDWR (2).
            if drapeaux & 0o3 != 0 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Les `octets` derniers octets du fichier, en texte (octets invalides remplacés), sans la ligne coupée du début.
fn lire_fin_de_fichier(chemin: &Path, octets: u64) -> io::Result<String> {
    let mut fichier = File::open(chemin)?;
    let taille = fichier.metadata()?.len();
    let depart = taille.saturating_sub(octets);
    fichier.seek(SeekFrom::Start(depart))?;
    let mut tampon = Vec::new();
    fichier.take(octets).read_to_end(&mut tampon)?;
    let mut texte = String::from_utf8_lossy(&tampon).into_owned();
    if depart > 0 {
        match texte.find('\n') {
            Some(saut) => {
                texte.drain(..=saut);
            }
            None => texte.clear(),
        }
    }
    Ok(texte)
}

fn nom_de_fichier(chemin: &Path) -> String {
    chemin
        .file_name()
        .map(|nom| nom.to_string_lossy().into_owned())
        .unwrap_or_else(|| chemin.display().to_string())
}

/// Heure UTC au format `AAAA-MM-JJTHH:MM:SSZ`.
fn horodatage_utc(instant: SystemTime) -> String {
    let secondes = instant
        .duration_since(UNIX_EPOCH)
        .map(|duree| duree.as_secs())
        .unwrap_or(0);
    let (jours, reste) = (secondes / 86_400, secondes % 86_400);
    let (annee, mois, jour) = date_civile(jours);
    format!(
        "{annee:04}-{mois:02}-{jour:02}T{:02}:{:02}:{:02}Z",
        reste / 3600,
        reste % 3600 / 60,
        reste % 60
    )
}

/// Date (année, mois, jour) d'un nombre de jours depuis le 1er janvier 1970 (algorithme `civil_from_days` de Howard
/// Hinnant).
fn date_civile(jours: u64) -> (u64, u64, u64) {
    let z = jours + 719_468;
    let ere = z / 146_097;
    let jour_de_l_ere = z % 146_097;
    let annee_de_l_ere =
        (jour_de_l_ere - jour_de_l_ere / 1460 + jour_de_l_ere / 36_524 - jour_de_l_ere / 146_096) / 365;
    let jour_de_l_annee = jour_de_l_ere - (365 * annee_de_l_ere + annee_de_l_ere / 4 - annee_de_l_ere / 100);
    let mois_decale = (5 * jour_de_l_annee + 2) / 153;
    let jour = jour_de_l_annee - (153 * mois_decale + 2) / 5 + 1;
    let mois = if mois_decale < 10 {
        mois_decale + 3
    } else {
        mois_decale - 9
    };
    let annee = annee_de_l_ere + ere * 400 + u64::from(mois <= 2);
    (annee, mois, jour)
}

#[cfg(test)]
mod tests {
    //! Tests avec le vrai processus `jlvi-faux-larp` et les scénarios de `tests\donnees\scenarios`, rejoués en
    //! accéléré, dans des dossiers temporaires de `%TEMP%` : aucun test ne lance le vrai jeu ni une vraie couche.

    use super::*;
    use crate::textes;
    use std::time::Instant;

    /// Variable qui fait du processus de test un lanceur auxiliaire (voir `aide_lanceur_qui_se_ferme`).
    const VAR_AIDE: &str = "JLVI_T19_AIDE_DOSSIER";
    /// Longueur d'un horodatage `{h}` de la couche : `AAAA-MM-JJTHH:MM:SS.ffffffZ`.
    const LONGUEUR_HORODATAGE: usize = 27;

    /// `target\debug\jlvi-faux-larp.exe`, construit par `cargo test --workspace` (tests de `jlvi-faux-larp`).
    fn faux_larp() -> PathBuf {
        let test = std::env::current_exe().expect("exe du test");
        let debug = test
            .parent()
            .and_then(Path::parent)
            .expect("le test tourne dans target\\debug\\deps");
        let exe = debug.join(format!("jlvi-faux-larp{}", std::env::consts::EXE_SUFFIX));
        assert!(
            exe.is_file(),
            "{} absent : lance cargo test --workspace (ou cargo build -p jlvi-faux-larp)",
            exe.display()
        );
        exe
    }

    fn scenario(nom: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/donnees/scenarios")
            .join(nom)
    }

    /// Dossier temporaire supprimé à la fin du test.
    struct Temporaire(PathBuf);

    impl Temporaire {
        fn nouveau(nom: &str) -> Self {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let chemin = std::env::temp_dir().join(format!("jlvi-t19-{nom}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&chemin).unwrap();
            Self(chemin)
        }
    }

    impl Drop for Temporaire {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn entete_de_test() -> Vec<String> {
        vec![
            texte_avec("journal.entete.profil", &[("profil", "FAUX")]),
            texte_avec("journal.entete.paquet", &[("paquet", "X:\\faux-paquet")]),
        ]
    }

    fn demande(dossier: &Path, scenario: &Path, vitesse: &str, nom: &str) -> Demande {
        Demande {
            arguments: vec![
                "--faux-scenario".into(),
                scenario.into(),
                "--faux-vitesse".into(),
                vitesse.into(),
            ],
            dossier_travail: dossier.to_path_buf(),
            entete: entete_de_test(),
            ..Demande::nouvelle(faux_larp(), dossier.join("journaux"), nom)
        }
    }

    /// Lignes que le scénario écrit (texte brut, `{h}` compris) et code de sa ligne `exit`, relus ici
    /// indépendamment du faux exe.
    fn lignes_du_scenario(chemin: &Path) -> (Vec<String>, String) {
        let contenu = fs::read_to_string(chemin).unwrap();
        let mut lignes = Vec::new();
        let mut code = String::new();
        for ligne in contenu.lines() {
            if ligne.trim().is_empty() || ligne.starts_with('#') {
                continue;
            }
            if let Some(valeur) = ligne.strip_prefix("exit\t") {
                code = valeur.to_owned();
                continue;
            }
            let morceaux: Vec<&str> = ligne.splitn(3, '\t').collect();
            if matches!(morceaux[1], "sortie" | "erreur") {
                lignes.push(morceaux[2].to_owned());
            }
        }
        (lignes, code)
    }

    /// Le journal contient, entre l'en-tête et la fin notée par JLVI, toutes les lignes du scénario dans l'ordre.
    fn verifier_journal_complet(journal: &str, scenario: &Path) {
        let (attendues, _) = lignes_du_scenario(scenario);
        let lues: Vec<&str> = journal
            .lines()
            .filter(|ligne| !ligne.starts_with(PREFIXE_LIGNES_JLVI))
            .collect();
        assert_eq!(lues.len(), attendues.len(), "nombre de lignes du jeu\n{journal}");
        for (attendue, lue) in attendues.iter().zip(&lues) {
            match attendue.split_once("{h}") {
                Some((avant, apres)) => assert!(
                    lue.starts_with(avant)
                        && lue.ends_with(apres)
                        && lue.len() == avant.len() + LONGUEUR_HORODATAGE + apres.len(),
                    "ligne inattendue : {lue}\nattendue : {attendue}"
                ),
                None => assert_eq!(lue, attendue),
            }
        }
    }

    fn lignes_du_journal(journal: &Path) -> Vec<String> {
        fs::read_to_string(journal)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Attend que le jeu ait refermé son journal.
    fn attendre_la_fin_du_jeu(journal: &Path, limite: Duration) {
        let depart = Instant::now();
        while etat_journal(journal).unwrap() == EtatJournal::EnCours {
            assert!(depart.elapsed() < limite, "le faux jeu tourne encore après {limite:?}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn ecrire_scenario(dossier: &Path, nom: &str, contenu: &str) -> PathBuf {
        let chemin = dossier.join(nom);
        fs::write(&chemin, contenu).unwrap();
        chemin
    }

    #[test]
    fn les_textes_utilises_existent() {
        for cle in [
            "sortie.normale",
            "sortie.violation_acces",
            "sortie.carte_decrochee",
            "sortie.carte_decrochee_aide",
            "sortie.runtime_d3d12",
            "sortie.runtime_d3d12_aide",
            "sortie.panique",
            "sortie.exception_cpp",
            "sortie.fin_crashes_log",
            "sortie.code_inconnu",
            "sortie.arret_force",
            "sortie.carte_reinitialisee",
            "sortie.fichier_echange",
            "sortie.memoire_compilateur",
            "sortie.carte_refusee",
            "sortie.instruction_illegale",
            "sortie.assertion_jeu",
            "sortie.assertion.ttdb",
            "sortie.assertion.appdata0",
            "sortie.assertion.dlaa_series_s",
            "sortie.assertion.rpf_abime",
            "sortie.assertion.chien_de_garde",
            "sortie.assertion.autre",
            "sortie.lieu",
            "sortie.version_du_jeu",
            "sortie.version_du_jeu_aide",
            "sortie.import_non_resolu",
            "sortie.import_non_resolu_aide",
            "sortie.assertion.packs_rpf",
            "sortie.violation.compilateur_amd",
            "sortie.violation.pilote_nvidia",
            "sortie.violation.code_du_jeu",
            "confirmation.arreter_jeu.titre",
            "confirmation.arreter_jeu.texte",
            "confirmation.arreter_jeu.bouton",
            "partie.sans_bilan",
            "refus.exe_absent",
            "erreur.ecriture",
            "erreur.interne",
        ] {
            assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn scenario_01_journal_complet_et_fin_normale() {
        let dossier = Temporaire::nouveau("01");
        let chemin_scenario = scenario("01-demarrage-normal.txt");
        let partie = lancer(&demande(&dossier.0, &chemin_scenario, "1000", "FAUX-01.log")).expect("lancement");
        assert!(partie.pid() > 0);
        let journal = dossier.0.join("journaux").join("FAUX-01.log");
        assert_eq!(partie.journal(), journal);

        let fin = partie.attendre().expect("attente");
        assert_eq!(fin.code, 0);
        assert!(!fin.arret_force);
        assert!(fin.journal_clos);
        assert_eq!(fin.journal, journal);
        assert_eq!(fin.diagnostic.cause, Cause::Normale);
        assert_eq!(fin.diagnostic.lignes, vec![texte("sortie.normale")]);
        assert_eq!(fin.traces, Traces::default());

        let lignes = lignes_du_journal(&journal);
        assert!(lignes[0].starts_with("[jlvi:debut] 20"), "{}", lignes[0]);
        let entete: Vec<String> = entete_de_test().iter().map(|l| format!("[jlvi] {l}")).collect();
        assert_eq!(lignes[1..3], entete[..]);
        verifier_journal_complet(&fs::read_to_string(&journal).unwrap(), &chemin_scenario);
        assert_eq!(lignes[lignes.len() - 2], format!("[jlvi] {}", texte("sortie.normale")));
        assert!(lignes[lignes.len() - 1].starts_with("[jlvi:fin] code=0 20"));
        // Pic de mémoire du processus, lu sur son handle après sa fin, juste avant le diagnostic (rapport du Lab).
        #[cfg(windows)]
        {
            let memoire = &lignes[lignes.len() - 3];
            let (ram, engage) = lire_ligne_memoire(memoire).unwrap_or_else(|| panic!("ligne mémoire : {memoire}"));
            assert!(engage.is_some(), "{memoire}");
            assert!(ram < 64 * 1024, "{memoire}");
        }
        assert_eq!(etat_journal(&journal).unwrap(), EtatJournal::Termine { code: Some(0) });
        assert!(parties_sans_bilan(&dossier.0.join("journaux")).unwrap().is_empty());
    }

    #[test]
    fn ligne_memoire_ecrite_puis_relue() {
        let memoire = MemoireProcessus {
            pic_travail_octets: 11_534_336_000,
            pic_engage_octets: 13 << 30,
        };
        assert_eq!(memoire.ligne(), "[jlvi:memoire] pic_ram_mo=11000 pic_engage_mo=13312");
        assert_eq!(lire_ligne_memoire(&memoire.ligne()), Some((11_000, Some(13_312))));
        assert_eq!(lire_ligne_memoire("[jlvi:memoire] pic_ram_mo=12\r\n"), Some((12, None)));
        assert_eq!(lire_ligne_memoire("[jlvi] [jlvi:memoire] pic_ram_mo=12"), None);
        assert_eq!(lire_ligne_memoire("[jlvi:memoire] pic_ram_mo=x"), None);
    }

    #[test]
    fn scenario_04_acces_memoire_avec_fin_de_crashes_log() {
        let dossier = Temporaire::nouveau("04");
        let donnees = dossier.0.join("donnees");
        fs::create_dir_all(donnees.join(DOSSIER_TITRE)).unwrap();
        let chemin_scenario = scenario("04-plantage-acces-memoire.txt");
        let mut demande = demande(&dossier.0, &chemin_scenario, "1000", "FAUX-04.log");
        demande.dossier_donnees = Some(donnees.clone());

        let partie = lancer(&demande).expect("lancement");
        // crashes.log écrit pendant la partie : sa fin entre dans le diagnostic.
        fs::write(
            donnees.join(DOSSIER_TITRE).join("crashes.log"),
            "plantage précédent\r\n\r\nlarp.exe+0x1f3a2c0 read 0x18\r\n",
        )
        .unwrap();
        let fin = partie.attendre().expect("attente");

        assert_eq!(fin.code, 0xC000_0005);
        assert_eq!(fin.diagnostic.cause, Cause::ViolationAcces);
        assert_eq!(
            fin.diagnostic.lignes,
            vec![
                texte("sortie.violation_acces"),
                texte("sortie.fin_crashes_log"),
                "plantage précédent".to_owned(),
                "larp.exe+0x1f3a2c0 read 0x18".to_owned(),
            ]
        );
        let lignes = lignes_du_journal(&fin.journal);
        let plantage = &fin.traces.plantage;
        assert_eq!(plantage.len(), 1);
        assert_eq!(
            plantage[0].texte,
            "unhandled exception 0xc0000005 at larp.exe+0x1f3a2c0 (read 0x18: nothing mapped there)"
        );
        assert_eq!(
            lignes[plantage[0].ligne as usize - 1],
            "larp: unhandled exception 0xc0000005 at larp.exe+0x1f3a2c0 (read 0x18: nothing mapped there)"
        );
        assert_eq!(fin.traces.panique, None);
        verifier_journal_complet(&fs::read_to_string(&fin.journal).unwrap(), &chemin_scenario);
        assert_eq!(
            lignes[lignes.len() - 5],
            format!("[jlvi] {}", texte("sortie.violation_acces"))
        );
        assert!(lignes[lignes.len() - 1].starts_with("[jlvi:fin] code=0xC0000005 "));
        assert_eq!(
            etat_journal(&fin.journal).unwrap(),
            EtatJournal::Termine {
                code: Some(0xC000_0005)
            }
        );
    }

    #[test]
    fn scenario_05_carte_decrochee_avec_marche_a_suivre() {
        let dossier = Temporaire::nouveau("05");
        let donnees = dossier.0.join("donnees");
        fs::create_dir_all(donnees.join(DOSSIER_TITRE)).unwrap();
        // crashes.log d'une partie précédente : il ne doit pas entrer dans le diagnostic.
        let ancien = File::create(donnees.join(DOSSIER_TITRE).join("crashes.log")).unwrap();
        (&ancien).write_all(b"vieux plantage\r\n").unwrap();
        ancien
            .set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
        drop(ancien);
        let chemin_scenario = scenario("05-carte-graphique-perdue.txt");
        let commande = commande_tas_shaders_larp(Path::new("X:\\faux paquet\\larp.exe"));
        let mut demande = demande(&dossier.0, &chemin_scenario, "1000", "FAUX-05.log");
        demande.dossier_donnees = Some(donnees);
        demande.commande_tas_shaders = Some(commande.clone());

        let fin = lancer(&demande).expect("lancement").attendre().expect("attente");

        assert_eq!(fin.code, 0x887A_0005);
        assert_eq!(fin.diagnostic.cause, Cause::CarteDecrochee);
        assert_eq!(
            fin.diagnostic.lignes,
            vec![
                texte("sortie.carte_decrochee"),
                texte_avec("sortie.carte_decrochee_aide", &[("commande", &commande)]),
            ]
        );
        assert!(fin.diagnostic.lignes[1].contains("& 'X:\\faux paquet\\larp.exe' "));
        assert!(fin.diagnostic.lignes[1].contains(" --mb 2048"));
        let contenu = fs::read_to_string(&fin.journal).unwrap();
        assert!(contenu.contains("device removed: L’instance de périphérique GPU a été suspendue."));
        verifier_journal_complet(&contenu, &chemin_scenario);
        let lignes = lignes_du_journal(&fin.journal);
        assert!(lignes[lignes.len() - 1].starts_with("[jlvi:fin] code=0x887A0005 "));
    }

    #[test]
    fn panique_de_la_couche_rapportee_avec_son_message() {
        let dossier = Temporaire::nouveau("panique");
        let chemin_scenario = ecrire_scenario(
            &dossier.0,
            "panique.txt",
            "# titre : panique de la couche\n# code attendu : 101\n# durée : 0,0 s\n\
             0\terreur\t{h}  INFO vodka: démarrage\n\
             0\terreur\tthread 'main' panicked at crates\\larp-gpu\\src\\host.rs:1654:9:\n\
             0\terreur\tindex out of bounds: the len is 3 but the index is 7\n\
             0\terreur\tnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n\
             exit\t101\n",
        );

        let fin = lancer(&demande(&dossier.0, &chemin_scenario, "1", "panique.log"))
            .expect("lancement")
            .attendre()
            .expect("attente");

        assert_eq!(fin.code, 101);
        assert_eq!(fin.diagnostic.cause, Cause::Panique);
        let message =
            "panicked at crates\\larp-gpu\\src\\host.rs:1654:9: index out of bounds: the len is 3 but the index is 7";
        assert_eq!(
            fin.diagnostic.lignes,
            vec![texte_avec("sortie.panique", &[("message", message)])]
        );
        let panique = fin.traces.panique.as_ref().expect("panique relevée");
        let lignes = lignes_du_journal(&fin.journal);
        assert!(lignes[panique.ligne as usize - 1].starts_with("thread 'main' panicked at "));
        verifier_journal_complet(&fs::read_to_string(&fin.journal).unwrap(), &chemin_scenario);
    }

    #[test]
    fn sortie_et_erreur_dans_le_meme_journal_sans_ecraser_l_ancien() {
        let dossier = Temporaire::nouveau("flux");
        let journaux = dossier.0.join("journaux");
        fs::create_dir_all(&journaux).unwrap();
        fs::write(journaux.join("flux.log"), "ancien journal\n").unwrap();
        let chemin_scenario = ecrire_scenario(
            &dossier.0,
            "flux.txt",
            "# titre : sortie et erreur mêlées\n# code attendu : 1\n# durée : 0,0 s\n\
             0\tsortie\tPROGRESS 1/3\n\
             0\terreur\t{h}  WARN un\n\
             0\tsortie\tPROGRESS 2/3\n\
             0\terreur\t{h}  WARN deux\n\
             0\tsortie\tPROGRESS 3/3\n\
             exit\t1\n",
        );

        let fin = lancer(&demande(&dossier.0, &chemin_scenario, "1", "flux.log"))
            .expect("lancement")
            .attendre()
            .expect("attente");

        assert_eq!(fin.journal, journaux.join("flux-2.log"));
        assert_eq!(
            fs::read_to_string(journaux.join("flux.log")).unwrap(),
            "ancien journal\n"
        );
        verifier_journal_complet(&fs::read_to_string(&fin.journal).unwrap(), &chemin_scenario);
        assert_eq!(fin.code, 1);
        assert_eq!(fin.diagnostic.cause, Cause::CodeInconnu);
        assert_eq!(
            fin.diagnostic.lignes,
            vec![texte_avec(
                "sortie.code_inconnu",
                &[("code", "1"), ("journal", "flux-2.log")]
            )]
        );
    }

    #[test]
    fn abandonner_la_partie_ne_tue_pas_le_faux_jeu() {
        let dossier = Temporaire::nouveau("abandon");
        let chemin_scenario = scenario("01-demarrage-normal.txt");
        // 75,9 s rejouées en 3,8 s.
        let partie = lancer(&demande(&dossier.0, &chemin_scenario, "20", "abandon.log")).expect("lancement");
        let journal = partie.journal().to_path_buf();
        partie.abandonner();

        assert_eq!(etat_journal(&journal).unwrap(), EtatJournal::EnCours);
        attendre_la_fin_du_jeu(&journal, Duration::from_secs(60));
        verifier_journal_complet(&fs::read_to_string(&journal).unwrap(), &chemin_scenario);
        assert_eq!(etat_journal(&journal).unwrap(), EtatJournal::SansFin);
    }

    /// Processus auxiliaire de `fermer_le_lanceur_ne_tue_pas_le_faux_jeu` : un lanceur qui lance le faux jeu puis
    /// se ferme aussitôt (le processus de test se termine). Sans la variable, il ne fait rien.
    #[test]
    #[ignore = "processus auxiliaire, lancé par fermer_le_lanceur_ne_tue_pas_le_faux_jeu"]
    fn aide_lanceur_qui_se_ferme() {
        let Some(dossier) = std::env::var_os(VAR_AIDE) else {
            return;
        };
        let dossier = PathBuf::from(dossier);
        // 180,6 s rejouées en 6 s.
        let partie = lancer(&demande(
            &dossier,
            &scenario("03-partie-3-minutes.txt"),
            "30",
            "aide.log",
        ))
        .expect("lancement par le lanceur auxiliaire");
        partie.abandonner();
    }

    #[test]
    fn fermer_le_lanceur_ne_tue_pas_le_faux_jeu() {
        let dossier = Temporaire::nouveau("fermeture");
        let sortie_aide = File::create(dossier.0.join("aide.txt")).unwrap();
        let erreur_aide = sortie_aide.try_clone().unwrap();
        let statut = Command::new(std::env::current_exe().unwrap())
            .args([
                "lancement::tests::aide_lanceur_qui_se_ferme",
                "--exact",
                "--ignored",
                "--test-threads=1",
            ])
            .env(VAR_AIDE, &dossier.0)
            .stdin(Stdio::null())
            .stdout(sortie_aide)
            .stderr(erreur_aide)
            .status()
            .expect("lanceur auxiliaire");
        assert!(
            statut.success(),
            "lanceur auxiliaire : {}",
            fs::read_to_string(dossier.0.join("aide.txt")).unwrap_or_default()
        );

        // Le lanceur est fermé ; le faux jeu tourne encore et écrit son journal.
        let journaux = dossier.0.join("journaux");
        let journal = journaux.join("aide.log");
        assert_eq!(etat_journal(&journal).unwrap(), EtatJournal::EnCours);
        assert_eq!(
            parties_sans_bilan(&journaux).unwrap(),
            vec![PartieSansFin {
                journal: journal.clone(),
                en_cours: true
            }]
        );

        attendre_la_fin_du_jeu(&journal, Duration::from_secs(90));
        verifier_journal_complet(
            &fs::read_to_string(&journal).unwrap(),
            &scenario("03-partie-3-minutes.txt"),
        );
        assert_eq!(etat_journal(&journal).unwrap(), EtatJournal::SansFin);
        assert_eq!(
            parties_sans_bilan(&journaux).unwrap(),
            vec![PartieSansFin {
                journal: journal.clone(),
                en_cours: false
            }]
        );

        // Bilan fait : le journal est clos une seule fois.
        assert!(clore_journal(&journal, "11/12/2026").unwrap());
        assert!(!clore_journal(&journal, "11/12/2026").unwrap());
        assert_eq!(etat_journal(&journal).unwrap(), EtatJournal::Termine { code: None });
        assert!(parties_sans_bilan(&journaux).unwrap().is_empty());
        let lignes = lignes_du_journal(&journal);
        assert_eq!(
            lignes[lignes.len() - 2],
            format!(
                "[jlvi] {}",
                texte_avec("partie.sans_bilan", &[("date", "11/12/2026"), ("journal", "aide.log")])
            )
        );
        assert!(lignes[lignes.len() - 1].starts_with("[jlvi:fin] code=inconnu "));
    }

    #[test]
    fn arret_seulement_apres_confirmation() {
        let dossier = Temporaire::nouveau("arret");
        // Rejeu en temps réel : 180,6 s, arrêté bien avant.
        let mut partie = lancer(&demande(
            &dossier.0,
            &scenario("03-partie-3-minutes.txt"),
            "1",
            "arret.log",
        ))
        .expect("lancement");

        {
            // La demande est montrée puis laissée tomber : « Annuler ».
            let demande_arret = partie.demander_arret();
            assert_eq!(demande_arret.titre(), texte("confirmation.arreter_jeu.titre"));
            assert_eq!(demande_arret.texte(), texte("confirmation.arreter_jeu.texte"));
            assert_eq!(demande_arret.bouton(), texte("confirmation.arreter_jeu.bouton"));
        }
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(partie.fin_si_terminee().unwrap(), None, "annuler n'arrête pas le jeu");
        assert_eq!(etat_journal(partie.journal()).unwrap(), EtatJournal::EnCours);

        let fin = partie.demander_arret().confirmer().expect("arrêt");
        assert!(fin.arret_force);
        assert_eq!(fin.code, CODE_ARRET_FORCE);
        assert_eq!(fin.diagnostic.cause, Cause::ArretForce);
        assert_eq!(fin.diagnostic.lignes, vec![texte("sortie.arret_force")]);
        let lignes = lignes_du_journal(&fin.journal);
        assert_eq!(
            lignes[lignes.len() - 2],
            format!("[jlvi] {}", texte("sortie.arret_force"))
        );
        assert!(lignes[lignes.len() - 1].starts_with("[jlvi:fin] code=1 "));
        assert_eq!(
            etat_journal(&fin.journal).unwrap(),
            EtatJournal::Termine { code: Some(1) }
        );
        assert_eq!(partie.fin_si_terminee().unwrap(), Some(fin.clone()));
        assert_eq!(partie.attendre().unwrap(), fin);
    }

    #[test]
    fn refus_avant_lancement() {
        let dossier = Temporaire::nouveau("refus");
        let journaux = dossier.0.join("journaux");
        let absent = dossier.0.join("absent.exe");
        let erreur = lancer(&Demande::nouvelle(&absent, &journaux, "x.log")).unwrap_err();
        assert!(matches!(erreur, ErreurLancement::ExeIntrouvable { .. }));
        assert_eq!(
            erreur.to_string(),
            texte_avec("refus.exe_absent", &[("exe", &absent.display().to_string())])
        );
        assert!(!journaux.exists(), "aucun journal sans lancement");

        for nom in ["", " ", "..", "a/b.log", "a\\b.log", "c:x.log", "x.log:flux"] {
            let erreur = lancer(&Demande::nouvelle(faux_larp(), &journaux, nom)).unwrap_err();
            assert!(matches!(erreur, ErreurLancement::NomJournalInvalide { .. }), "{nom:?}");
        }

        // Windows refuse l'exe : le journal le dit et reçoit sa marque de fin.
        let pas_un_exe = dossier.0.join("pas-un-exe.exe");
        fs::write(&pas_un_exe, "ceci n'est pas un programme").unwrap();
        let erreur = lancer(&Demande::nouvelle(&pas_un_exe, &journaux, "refus.log")).unwrap_err();
        assert!(matches!(erreur, ErreurLancement::Lancement { .. }), "{erreur:?}");
        let journal = journaux.join("refus.log");
        let lignes = lignes_du_journal(&journal);
        assert_eq!(lignes[1], format!("[jlvi] {erreur}"));
        assert!(lignes[2].starts_with("[jlvi:fin] code=aucun "));
        assert_eq!(etat_journal(&journal).unwrap(), EtatJournal::Termine { code: None });
    }

    #[test]
    fn diagnostics_par_code() {
        let rien = Traces::default();
        let diagnostic = |code, traces: &Traces, commande| diagnostiquer(code, false, traces, &[], "j.log", commande);

        assert_eq!(diagnostic(0, &rien, None).cause, Cause::Normale);
        assert_eq!(diagnostic(0xC000_0005, &rien, None).cause, Cause::ViolationAcces);
        let carte = diagnostic(0x887A_0006, &rien, None);
        assert_eq!(carte.cause, Cause::CarteDecrochee);
        assert_eq!(carte.lignes, vec![texte("sortie.carte_decrochee")]);
        assert_eq!(diagnostic(0x887A_0005, &rien, Some("cmd")).lignes.len(), 2);
        assert_eq!(
            diagnostic(0xE06D_7363, &rien, None).lignes,
            vec![texte_avec("sortie.exception_cpp", &[("code", "0xE06D7363")])]
        );
        assert_eq!(
            diagnostic(77, &rien, None).lignes,
            vec![texte_avec(
                "sortie.code_inconnu",
                &[("code", "77"), ("journal", "j.log")]
            )]
        );

        // La panique l'emporte sur le code, sauf pour une fin normale ; un long message est abrégé.
        let long = format!("panicked at a.rs:1:1: {}", "x".repeat(300));
        let panique = Traces {
            panique: Some(Trace { ligne: 3, texte: long }),
            ..Traces::default()
        };
        assert!(diagnostic(0xC000_0409, &panique, None).lignes[0].ends_with('…'));
        assert_eq!(diagnostic(0xC000_0409, &panique, None).cause, Cause::Panique);
        assert_eq!(diagnostic(0xC000_0005, &panique, None).cause, Cause::Panique);
        assert_eq!(diagnostic(0, &panique, None).cause, Cause::Normale);

        // L'arrêt forcé passe avant tout, sans fin de crashes.log.
        let force = diagnostiquer(1, true, &panique, &["ligne".to_owned()], "j.log", None);
        assert_eq!(force.lignes, vec![texte("sortie.arret_force")]);
        assert_eq!(force.texte(), texte("sortie.arret_force"));
    }

    #[test]
    fn runtime_d3d12_invalide_par_le_code_ou_par_le_journal() {
        let rien = Traces::default();
        let diagnostic = |code, traces: &Traces| diagnostiquer(code, false, traces, &[], "j.log", None);
        let explication = vec![texte("sortie.runtime_d3d12"), texte("sortie.runtime_d3d12_aide")];

        // Le code de sortie lui-même.
        let par_le_code = diagnostic(0x887E_0003, &rien);
        assert_eq!(par_le_code.cause, Cause::RuntimeD3d12Invalide);
        assert_eq!(par_le_code.lignes, explication);
        assert!(
            par_le_code.lignes[0].contains("0x887E0003"),
            "{}",
            par_le_code.lignes[0]
        );

        // Cité dans le journal : il l'emporte sur l'exception C++ qui suit (0xE06D7363), et sur une panique, dont le
        // message est gardé.
        let cite = Traces {
            runtime_d3d12: Some(Trace {
                ligne: 7,
                texte: "error=(0x887E0003)".to_owned(),
            }),
            ..Traces::default()
        };
        assert_eq!(diagnostic(0xE06D_7363, &cite).lignes, explication);
        let avec_panique = Traces {
            panique: Some(Trace {
                ligne: 9,
                texte: "panicked at host.rs:1975:5: no host device".to_owned(),
            }),
            ..cite.clone()
        };
        let diagnostic_panique = diagnostic(101, &avec_panique);
        assert_eq!(diagnostic_panique.cause, Cause::RuntimeD3d12Invalide);
        assert_eq!(
            diagnostic_panique.lignes[2],
            texte_avec(
                "sortie.panique",
                &[("message", "panicked at host.rs:1975:5: no host device")]
            )
        );
        // Une fin normale ou forcée reste ce qu'elle est.
        assert_eq!(diagnostic(0, &cite).cause, Cause::Normale);
        assert_eq!(
            diagnostiquer(1, true, &cite, &[], "j.log", None).cause,
            Cause::ArretForce
        );
    }

    #[test]
    fn code_0x887e0003_lu_sous_ses_formes() {
        for ligne in [
            "host device: skipping adapter (D3D12CreateDevice failed) error=La configuration est invalide. (0x887E0003)",
            "Error { code: HRESULT(0x887e0003), message: \"\" }",
            "D3D12CreateDevice: hr=887E0003",
            "D3D12CreateDevice returned -2005008381",
            "status 2289958915",
        ] {
            assert!(cite_runtime_d3d12_invalide(&ligne.to_ascii_lowercase()), "{ligne}");
        }
        for ligne in [
            "0x1887E0003",
            "0x887E00031",
            "0x887A0005",
            "-20050083811",
            "12289958915",
            "-2289958915",
            "pipelines 2005008381",
        ] {
            assert!(!cite_runtime_d3d12_invalide(&ligne.to_ascii_lowercase()), "{ligne}");
        }

        // Dans un journal : la première ligne du jeu qui le cite, jamais une ligne écrite par JLVI.
        let dossier = Temporaire::nouveau("887e0003");
        let journal = dossier.0.join("j.log");
        fs::write(
            &journal,
            "[jlvi:debut] 2026-12-11T10:00:00Z\n\
             [jlvi] Code 0x887E0003 recopié dans l'en-tête\n\
             INFO démarrage\n\
             WARN D3D12CreateDevice returned -2005008381\n\
             ERROR no host device (0x887E0003)\n",
        )
        .unwrap();
        let traces = lire_traces(&journal).unwrap();
        assert_eq!(
            traces.runtime_d3d12,
            Some(Trace {
                ligne: 4,
                texte: "WARN D3D12CreateDevice returned -2005008381".to_owned()
            })
        );
    }

    #[test]
    fn scenario_runtime_d3d12_absent_diagnostique_depuis_le_journal() {
        let dossier = Temporaire::nouveau("d3d12");
        // Ce que le pack Frame Pacing Lab note sans D3D12Core.dll : 0x887E0003, puis une exception C++.
        let chemin_scenario = ecrire_scenario(
            &dossier.0,
            "d3d12.txt",
            "# titre : runtime D3D12 du paquet absent\n# code attendu : 0xE06D7363\n# durée : 0,0 s\n\
             0\terreur\t{h}  INFO larp: démarrage\n\
             0\terreur\t{h}  INFO larp_gpu::host: host device: skipping adapter (D3D12CreateDevice failed) \
             adapter=Carte factice vendor=0x10de vram_mb=8188 error=La configuration est invalide. (0x887E0003)\n\
             0\terreur\t{h} ERROR larp: no host device\n\
             exit\t0xE06D7363\n",
        );

        let fin = lancer(&demande(&dossier.0, &chemin_scenario, "1", "d3d12.log"))
            .expect("lancement")
            .attendre()
            .expect("attente");

        assert_eq!(fin.code, 0xE06D_7363);
        assert_eq!(fin.diagnostic.cause, Cause::RuntimeD3d12Invalide);
        assert_eq!(
            fin.diagnostic.lignes,
            vec![texte("sortie.runtime_d3d12"), texte("sortie.runtime_d3d12_aide")]
        );
        let trace = fin.traces.runtime_d3d12.as_ref().expect("ligne relevée");
        let lignes = lignes_du_journal(&fin.journal);
        assert!(
            lignes[trace.ligne as usize - 1].ends_with("(0x887E0003)"),
            "{}",
            trace.texte
        );
        verifier_journal_complet(&fs::read_to_string(&fin.journal).unwrap(), &chemin_scenario);
        assert!(lignes[lignes.len() - 1].starts_with("[jlvi:fin] code=0xE06D7363 "));
    }

    /// Une trace à la ligne 5.
    fn trace(texte: &str) -> Option<Trace> {
        Some(Trace {
            ligne: 5,
            texte: texte.to_owned(),
        })
    }

    /// Traces avec pour dernière exception non gérée cette ligne.
    fn avec_exception(ligne: &str) -> Traces {
        Traces {
            derniere_exception: trace(ligne),
            ..Traces::default()
        }
    }

    #[test]
    fn codes_de_vodka_reconnus_par_le_code_de_sortie() {
        let rien = Traces::default();
        let diagnostic = |code| diagnostiquer(code, false, &rien, &[], "j.log", None);
        let cas = [
            (
                0x887A_0007,
                Cause::CarteReinitialisee,
                vec![texte("sortie.carte_reinitialisee")],
            ),
            (1455, Cause::FichierEchange, vec![texte("sortie.fichier_echange")]),
            (78, Cause::CarteRefusee, vec![texte("sortie.carte_refusee")]),
            (
                0xC000_001D,
                Cause::InstructionIllegale,
                vec![texte("sortie.instruction_illegale")],
            ),
            (
                0x8000_0003,
                Cause::AssertionJeu,
                vec![texte("sortie.assertion_jeu"), texte("sortie.assertion.autre")],
            ),
        ];
        for (code, cause, lignes) in cas {
            let lu = diagnostic(code);
            assert_eq!((lu.cause, lu.lignes), (cause, lignes), "code {}", code_affiche(code));
        }
        // Les textes citent le code vérifié dans winerror.h ou ntstatus.h.
        for (cle, code) in [
            ("sortie.carte_reinitialisee", "0x887A0007"),
            ("sortie.fichier_echange", "1455"),
            ("sortie.carte_refusee", "78"),
            ("sortie.instruction_illegale", "0xC000001D"),
            ("sortie.assertion_jeu", "0x80000003"),
        ] {
            assert!(texte(cle).contains(code), "{cle}");
        }
    }

    #[test]
    fn codes_de_vodka_reconnus_dans_le_journal() {
        let diagnostic = |code, traces: &Traces| diagnostiquer(code, false, traces, &[], "j.log", None);
        let cas = [
            (
                Traces {
                    fichier_echange: trace("memory map failed: os error 1455"),
                    ..Traces::default()
                },
                Cause::FichierEchange,
            ),
            (
                Traces {
                    memoire_llvm: trace("LLVM ERROR: out of memory"),
                    ..Traces::default()
                },
                Cause::MemoireCompilateur,
            ),
            (
                Traces {
                    carte_reinitialisee: trace("present failed: 0x887A0007"),
                    ..Traces::default()
                },
                Cause::CarteReinitialisee,
            ),
            (
                Traces {
                    carte_refusee: trace("ERROR larp: host device: unsupported GPU: it reports no DXR"),
                    ..Traces::default()
                },
                Cause::CarteRefusee,
            ),
            (
                avec_exception("larp: unhandled exception 0xc000001d at larp.exe+0x28589f (code 66 0f 79 c1)"),
                Cause::InstructionIllegale,
            ),
            (
                avec_exception("larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x1234"),
                Cause::AssertionJeu,
            ),
        ];
        for (traces, cause) in cas {
            // Le code de sortie ne dit rien (101 : la couche a fini sur sa panique, 0xC0000409 : arrêt rapide).
            for code in [101, 0xC000_0409] {
                assert_eq!(diagnostic(code, &traces).cause, cause, "{traces:?}");
            }
            // Une fin normale ou forcée reste ce qu'elle est.
            assert_eq!(diagnostic(0, &traces).cause, Cause::Normale);
            assert_eq!(
                diagnostiquer(1, true, &traces, &[], "j.log", None).cause,
                Cause::ArretForce
            );
        }
        // Une autre exception connue en code de sortie garde son diagnostic : la dernière exception du journal doit
        // être la même.
        let illegale = avec_exception("larp: unhandled exception 0xc000001d at larp.exe+0x28589f");
        assert_eq!(diagnostic(0xC000_0005, &illegale).cause, Cause::ViolationAcces);
    }

    #[test]
    fn la_cause_l_emporte_sur_une_panique_dont_le_message_est_garde() {
        let panique = Trace {
            ligne: 3,
            texte: "panicked at mips.rs:42:9: os error 1455".to_owned(),
        };
        let ligne_panique = texte_avec("sortie.panique", &[("message", &panique.texte)]);
        let echange = Traces {
            panique: Some(panique.clone()),
            fichier_echange: trace("panicked at mips.rs:42:9: os error 1455"),
            ..Traces::default()
        };
        let d = diagnostiquer(101, false, &echange, &[], "j.log", None);
        assert_eq!(d.cause, Cause::FichierEchange);
        assert_eq!(d.lignes, vec![texte("sortie.fichier_echange"), ligne_panique.clone()]);
        // Les codes de la carte graphique gardent leur sens après une panique (vodka 0.6.3).
        let seule = Traces {
            panique: Some(panique),
            ..Traces::default()
        };
        for code in [0x887A_0005, 0x887A_0006] {
            let d = diagnostiquer(code, false, &seule, &[], "j.log", Some("cmd"));
            assert_eq!(d.cause, Cause::CarteDecrochee);
            assert_eq!(d.lignes.last(), Some(&ligne_panique));
            assert_eq!(d.lignes.len(), 3);
        }
        let d = diagnostiquer(0x887A_0007, false, &seule, &[], "j.log", None);
        assert_eq!(
            (d.cause, d.lignes),
            (
                Cause::CarteReinitialisee,
                vec![texte("sortie.carte_reinitialisee"), ligne_panique]
            )
        );
    }

    #[test]
    fn site_d_une_exception_non_geree() {
        let site = site_exception("larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x2237178");
        assert_eq!(
            site,
            Some(SiteException {
                code: 0x8000_0003,
                module: "larp-image-0123456789abcdef.dll".to_owned(),
                decalage: 0x0223_7178,
            })
        );
        let site = site.unwrap();
        assert!(site.dans_l_image_du_jeu());
        assert_eq!(site.texte(), "larp-image-0123456789abcdef.dll+0x2237178");
        let illegale =
            site_exception("  unhandled exception 0xC000001D at larp.exe+0x28589f (code 66 0f 79 c1)").unwrap();
        assert_eq!((illegale.code, illegale.decalage), (0xC000_001D, 0x0028_589F));
        assert!(!illegale.dans_l_image_du_jeu());
        for autre in [
            "larp: first-chance exception 0x80000003 at larp-image-0123456789abcdef.dll+0x2237178",
            "  #1  larp-image-0123456789abcdef.dll+0x2219650",
            "larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0xxyz",
            "larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll",
            "larp: unhandled exception 80000003 at larp.exe+0x10",
            "larp: unhandled exception 0x80000003 at +0x10",
            "INFO larp: unhandled exception 0x80000003 at larp.exe+0x10",
        ] {
            assert_eq!(site_exception(autre), None, "{autre}");
        }
        let long = format!("larp: unhandled exception 0x80000003 at {}.dll+0x10", "m".repeat(200));
        assert_eq!(site_exception(&long), None);
    }

    #[test]
    fn assertions_aux_adresses_connues_de_vodka() {
        let diagnostic = |traces: &Traces| diagnostiquer(0x8000_0003, false, traces, &[], "j.log", None);
        let image = "larp-image-0123456789abcdef.dll";
        for (decalage, conseil) in [
            ("3e42541", "sortie.assertion.ttdb"),
            ("2237178", "sortie.assertion.appdata0"),
            ("2237320", "sortie.assertion.appdata0"),
            ("2219650", "sortie.assertion.dlaa_series_s"),
            ("1ce6e13", "sortie.assertion.rpf_abime"),
            ("29defb1", "sortie.assertion.rpf_abime"),
            ("2215c35", "sortie.assertion.chien_de_garde"),
            ("23cf683", "sortie.assertion.chien_de_garde"),
            ("22106e0", "sortie.assertion.autre"),
        ] {
            let site = format!("{image}+0x{decalage}");
            let d = diagnostic(&avec_exception(&format!(
                "larp: unhandled exception 0x80000003 at {site}"
            )));
            assert_eq!(d.cause, Cause::AssertionJeu);
            assert_eq!(
                d.lignes,
                vec![
                    texte("sortie.assertion_jeu"),
                    texte_avec("sortie.lieu", &[("site", &site)]),
                    texte(conseil),
                ],
                "{decalage}"
            );
        }
        // Même décalage dans un autre module, ou dernière exception d'un autre code : pas de conseil d'adresse.
        let autre_module = diagnostic(&avec_exception(
            "larp: unhandled exception 0x80000003 at other.dll+0x2237178",
        ));
        assert_eq!(autre_module.lignes[2], texte("sortie.assertion.autre"));
        let autre_code = diagnostic(&avec_exception(&format!(
            "larp: unhandled exception 0xc0000005 at {image}+0x2237178"
        )));
        assert_eq!(
            autre_code.lignes,
            vec![texte("sortie.assertion_jeu"), texte("sortie.assertion.autre")]
        );
    }

    #[test]
    fn instruction_illegale_avec_son_adresse() {
        let traces = avec_exception("larp: unhandled exception 0xc000001d at larp.exe+0x28589f (code 66 0f 79 c1)");
        let d = diagnostiquer(0xC000_001D, false, &traces, &[], "j.log", None);
        assert_eq!(
            d.lignes,
            vec![
                texte("sortie.instruction_illegale"),
                texte_avec("sortie.lieu", &[("site", "larp.exe+0x28589f")]),
            ]
        );
        // Le texte conseille la bonne build et cite les deux causes connues.
        let conseil = texte("sortie.instruction_illegale");
        for mot in ["SSE4a", "Intel", "build", "x86-64"] {
            assert!(conseil.contains(mot), "{mot} : {conseil}");
        }
    }

    #[test]
    fn traces_des_codes_de_vodka_lues_dans_le_journal() {
        let dossier = Temporaire::nouveau("traces-vodka");
        let journal = dossier.0.join("j.log");
        fs::write(
            &journal,
            "[jlvi:debut] 2026-12-12T10:00:00Z\n\
             [jlvi] os error 1455 LLVM ERROR: out of memory 0x887A0007 host device: unsupported GPU\n\
             INFO démarrage\n\
             larp: first-chance exception 0xc000001d at larp.exe+0x10 (code 66 0f 79 c1)\n\
             larp: unhandled exception 0xc0000005 at larp.exe+0x20 (read 0x18: nothing mapped there)\n\
             WARN pool: The paging file is too small for this operation to complete. (os error 1455)\n\
             LLVM ERROR: out of memory\n\
             WARN present: DXGI_ERROR_DEVICE_RESET (0x887A0007)\n\
             ERROR larp: host device: unsupported GPU: it reports no DirectX ray tracing (DXR tier 0.0)\n\
             larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x2237178\n\
               #1  larp-image-0123456789abcdef.dll+0x2219650\n\
             WARN os error 14550 et 2289696775\n",
        )
        .unwrap();
        let traces = lire_traces(&journal).unwrap();
        let ligne = |trace: &Option<Trace>| trace.as_ref().map(|t| t.ligne);
        assert_eq!(ligne(&traces.fichier_echange), Some(6));
        assert_eq!(ligne(&traces.memoire_llvm), Some(7));
        assert_eq!(ligne(&traces.carte_reinitialisee), Some(8));
        assert_eq!(ligne(&traces.carte_refusee), Some(9));
        assert_eq!(
            traces.derniere_exception,
            Some(Trace {
                ligne: 10,
                texte: "larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x2237178".to_owned()
            })
        );
        // Les formes voisines ne comptent pas : un autre nombre, ou une ligne écrite par JLVI.
        for ligne in ["os error 14550", "0x887A00071", "status 22896967750", "error 1455"] {
            assert!(!cite_fichier_echange(&ligne.to_ascii_lowercase()), "{ligne}");
            assert!(!cite_carte_reinitialisee(&ligne.to_ascii_lowercase()), "{ligne}");
        }
        for ligne in ["code -2005270521", "status 2289696775", "hr=887A0007"] {
            assert!(cite_carte_reinitialisee(&ligne.to_ascii_lowercase()), "{ligne}");
        }
    }

    #[test]
    fn scenario_assertion_appdata0_diagnostiquee_depuis_le_journal() {
        let dossier = Temporaire::nouveau("appdata0");
        // Ce que larp-amd #1029 décrit sans appdata0.rpf : un int3 à +0x2237178, code -2147483645 (0x80000003).
        let chemin_scenario = ecrire_scenario(
            &dossier.0,
            "appdata0.txt",
            "# titre : appdata0.rpf absent\n# code attendu : 0x80000003\n# durée : 0,0 s\n\
             0\terreur\t{h}  INFO larp: démarrage\n\
             0\terreur\tlarp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x2237178\n\
             0\terreur\t  #1  larp-image-0123456789abcdef.dll+0x2219650\n\
             exit\t0x80000003\n",
        );
        let fin = lancer(&demande(&dossier.0, &chemin_scenario, "1", "appdata0.log"))
            .expect("lancement")
            .attendre()
            .expect("attente");
        assert_eq!(fin.code, 0x8000_0003);
        assert_eq!(fin.diagnostic.cause, Cause::AssertionJeu);
        assert_eq!(
            fin.diagnostic.lignes,
            vec![
                texte("sortie.assertion_jeu"),
                texte_avec("sortie.lieu", &[("site", "larp-image-0123456789abcdef.dll+0x2237178")]),
                texte("sortie.assertion.appdata0"),
            ]
        );
        let lignes = lignes_du_journal(&fin.journal);
        assert!(
            lignes
                .iter()
                .any(|l| l == &format!("[jlvi] {}", texte("sortie.assertion.appdata0")))
        );
        assert!(lignes[lignes.len() - 1].starts_with("[jlvi:fin] code=0x80000003 "));
    }

    #[test]
    fn codes_et_marques() {
        assert_eq!(code_affiche(0), "0");
        assert_eq!(code_affiche(101), "101");
        assert_eq!(code_affiche(0xC000_0005), "0xC0000005");
        assert_eq!(code_affiche(0x887A_0005), "0x887A0005");
        for code in [0, 1, 78, 101, 0xFFFF, 0x1_0000, 0xC000_0005, u32::MAX] {
            assert_eq!(lire_code(&code_affiche(code)), Some(code));
        }
        assert_eq!(
            lire_marque_fin("[jlvi:fin] code=0xC0000005 2026-12-11T10:00:00Z"),
            Some(Some(0xC000_0005))
        );
        assert_eq!(
            lire_marque_fin("[jlvi:fin] code=inconnu 2026-12-11T10:00:00Z"),
            Some(None)
        );
        assert_eq!(lire_marque_fin("[jlvi] [jlvi:fin] code=0"), None);
        assert_eq!(lire_marque_fin("2026  INFO [jlvi:fin] code=0"), None);
    }

    #[test]
    fn horodatages_utc() {
        assert_eq!(horodatage_utc(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert_eq!(
            horodatage_utc(UNIX_EPOCH + Duration::from_secs(951_868_800)),
            "2000-03-01T00:00:00Z"
        );
        assert_eq!(
            horodatage_utc(UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
            "2023-11-14T22:13:20Z"
        );
    }

    #[test]
    fn commande_du_tas_de_shaders() {
        assert_eq!(
            commande_tas_shaders_larp(Path::new("X:\\Larp\\bin\\larp.exe")),
            format!("X:\\Larp\\bin\\larp.exe {SOUS_COMMANDE_TAS_SHADERS}")
        );
        assert_eq!(
            commande_tas_shaders_larp(Path::new("D:\\larp test\\l'arp.exe")),
            format!("& 'D:\\larp test\\l''arp.exe' {SOUS_COMMANDE_TAS_SHADERS}")
        );
    }

    #[test]
    fn journaux_etrangers_et_fins_coupees() {
        let dossier = Temporaire::nouveau("etrangers");
        fs::write(dossier.0.join("jlvi.log"), "2026-12-11 lancement de G7\n").unwrap();
        fs::write(dossier.0.join("vide.log"), "").unwrap();
        fs::create_dir(dossier.0.join("dossier.log")).unwrap();
        assert_eq!(
            etat_journal(&dossier.0.join("jlvi.log")).unwrap(),
            EtatJournal::Etranger
        );
        assert_eq!(
            etat_journal(&dossier.0.join("vide.log")).unwrap(),
            EtatJournal::Etranger
        );

        // Un long journal sans fin : seule sa fin est lue ; une marque recopiée dans l'en-tête ne compte pas.
        let long = dossier.0.join("long.log");
        let mut contenu = String::from("[jlvi:debut] 2026-12-11T10:00:00Z\n[jlvi] [jlvi:fin] code=0\n");
        contenu.push_str(&"0123456789 ligne du jeu é\n".repeat(10_000));
        fs::write(&long, &contenu).unwrap();
        assert_eq!(etat_journal(&long).unwrap(), EtatJournal::SansFin);
        assert_eq!(
            parties_sans_bilan(&dossier.0).unwrap(),
            vec![PartieSansFin {
                journal: long.clone(),
                en_cours: false
            }]
        );
        assert!(parties_sans_bilan(&dossier.0.join("absent")).unwrap().is_empty());
        assert!(!clore_journal(&dossier.0.join("jlvi.log"), "11/12/2026").unwrap());
    }

    /// Traces d'un journal fait de ces lignes de la couche, après la marque de début et une ligne de JLVI.
    fn traces_du_journal(nom: &str, lignes: &[&str]) -> Traces {
        let dossier = Temporaire::nouveau(nom);
        let journal = dossier.0.join("j.log");
        let mut contenu = String::from("[jlvi:debut] 2026-12-13T10:00:00Z\n[jlvi] En-tête de la partie\n");
        for ligne in lignes {
            contenu.push_str(ligne);
            contenu.push('\n');
        }
        fs::write(&journal, contenu).unwrap();
        lire_traces(&journal).unwrap()
    }

    /// vodka 0.7.0 (`StartupError::GameBuild`) : code 1, et pour dernière ligne de la couche l'erreur d'une version de
    /// l'exe du jeu qu'elle ne connaît pas. Le diagnostic dit de choisir un autre dossier du jeu.
    #[test]
    fn version_du_jeu_inconnue_de_la_couche() {
        const ERREUR: &str =
            "Error: no table of the pieces' functions for this build (pieces): streamed buffers cannot be bound";
        let traces = traces_du_journal("version-jeu", &["2026-12-13T10:00:01Z  INFO larp: démarrage", ERREUR]);
        assert_eq!(traces.version_du_jeu.as_ref().map(|t| t.texte.as_str()), Some(ERREUR));
        let d = diagnostiquer(1, false, &traces, &[], "j.log", None);
        assert_eq!(d.cause, Cause::VersionDuJeu);
        assert_eq!(
            d.lignes,
            vec![
                texte_avec("sortie.version_du_jeu", &[("message", ERREUR)]),
                texte("sortie.version_du_jeu_aide"),
            ]
        );
        assert!(texte("sortie.version_du_jeu_aide").contains("jeu"));

        // Pas la dernière ligne de la couche, un autre code, une panique ou une exception : pas ce diagnostic.
        let suivie = traces_du_journal("version-suivie", &[ERREUR, "Error: missing file"]);
        assert_eq!(suivie.version_du_jeu, None);
        assert_ne!(
            diagnostiquer(101, false, &traces, &[], "j.log", None).cause,
            Cause::VersionDuJeu
        );
        let avec_panique = Traces {
            panique: trace("panicked at host.rs:1:1: boom"),
            ..traces.clone()
        };
        assert_eq!(
            diagnostiquer(1, false, &avec_panique, &[], "j.log", None).cause,
            Cause::Panique
        );
        let exception = Traces {
            derniere_exception: trace("larp: unhandled exception 0xc0000005 at larp.exe+0x20"),
            ..traces.clone()
        };
        assert_ne!(
            diagnostiquer(1, false, &exception, &[], "j.log", None).cause,
            Cause::VersionDuJeu
        );
        // L'arrêt forcé (code 1 aussi) reste ce qu'il est.
        assert_eq!(
            diagnostiquer(1, true, &traces, &[], "j.log", None).cause,
            Cause::ArretForce
        );
    }

    /// vodka 0.7.0 (`StartupError::Agility`) : le message de D3D12 sans le code 0x887E0003 compte aussi.
    #[test]
    fn runtime_d3d12_dit_sans_son_code() {
        let traces = traces_du_journal(
            "agility",
            &["Error: The D3D12 SDK version configuration of the host exe is invalid."],
        );
        assert!(traces.runtime_d3d12.is_some());
        let d = diagnostiquer(1, false, &traces, &[], "j.log", None);
        assert_eq!(d.cause, Cause::RuntimeD3d12Invalide);
        assert!(!cite_runtime_d3d12_invalide("error: the d3d12 sdk version is fine"));
    }

    /// vodka #1327 : 0xC0000409 juste après le piège d'un import non fourni nomme la DLL et la fonction, même après une
    /// panique rattrapée.
    #[test]
    fn import_non_resolu_nomme_la_dll_et_la_fonction() {
        const PIEGE: &str = "larp: unimplemented import libHttpClient.GDK.dll!HCInitialize called";
        let traces = traces_du_journal("import", &["panicked at mips.rs:42:1:", "message rattrapé", PIEGE]);
        let d = diagnostiquer(CODE_ARRET_RAPIDE, false, &traces, &[], "j.log", None);
        assert_eq!(d.cause, Cause::ImportNonResolu);
        assert_eq!(
            d.lignes[..2],
            [
                texte_avec(
                    "sortie.import_non_resolu",
                    &[("detail", "libHttpClient.GDK.dll!HCInitialize")]
                ),
                texte("sortie.import_non_resolu_aide"),
            ]
        );
        // Un autre code ne vient pas du piège.
        assert_ne!(
            diagnostiquer(101, false, &traces, &[], "j.log", None).cause,
            Cause::ImportNonResolu
        );
        // Une exception non gérée après le piège : c'est elle qui a arrêté le jeu.
        let suivie = traces_du_journal(
            "import-suivi",
            &[PIEGE, "larp: unhandled exception 0xc0000409 at other.dll+0x1234"],
        );
        assert_eq!(suivie.import_non_resolu, None);
        assert_eq!(
            diagnostiquer(CODE_ARRET_RAPIDE, false, &suivie, &[], "j.log", None).cause,
            Cause::CodeInconnu
        );
        // Un avertissement, une ligne citée par le jeu ou mal formée ne sont pas un piège.
        for ligne in [
            "WARN larp_loader::thunks: unimplemented import: called, returning 0 dll=x.dll symbol=f",
            "title said: larp: unimplemented import x.dll!f called",
            "larp: unimplemented import x.dll! called",
            "larp: unimplemented import !f called",
            "larp: unimplemented import x.dll!f!g called",
            "larp: unimplemented import x dll!f called",
        ] {
            assert_eq!(import_non_resolu(ligne), None, "{ligne}");
        }
        assert_eq!(import_non_resolu(PIEGE), Some("libHttpClient.GDK.dll!HCInitialize"));
    }

    /// vodka 0.7.0 (#927) : deux lectures impossibles de packs.rpf juste avant l'arrêt du jeu à +0x4da6315 conseillent
    /// de vérifier les fichiers du jeu. Cas repris des tests de `process.rs`, réécrits.
    #[test]
    fn packs_rpf_illisible_avant_l_arret_du_jeu() {
        const ECHEC: &str = "2026-12-12T12:06:13.169408Z  WARN larp_hle::modules::dstorage: dstorage: request failed: \
            zlib (invalid stored block lengths) options=0x1 archive=\"packs.rpf\" offset=4166680592 source_size=426 \
            read=426 destination_size=672 intermediate_size=0 tag=0 name=\"\" hr=0x8007000d";
        const REPRISE: &str = "WARN larp_hle::modules::dstorage::inflate_cache: dstorage: retried archive read with \
            zlib-rs archive=\"packs.rpf\" offset=4166680592 requested=426 read=426 trailer_read=0 digest=abcd \
            changed=false written=672 recovered=true";
        const ARRET: &str = "larp: unhandled exception 0x80000003 at larp-image-b99f876b74d4a77f.dll+0x4da6315";
        let autre = ECHEC.replace("4166680592", "4166681024");
        let reprise_ratee = REPRISE.replace(
            "written=672 recovered=true",
            "recovered=false reason=\"invalid stored block lengths\"",
        );
        let premiere_chance = ARRET.replace("unhandled", "first-chance");

        // Dix échecs comme dans #927, une exception « first-chance » et sa pile de 40 lignes, puis l'arrêt.
        let mut lignes: Vec<&str> = [reprise_ratee.as_str(), ECHEC, reprise_ratee.as_str(), autre.as_str()].repeat(5);
        lignes.push(&premiere_chance);
        lignes.extend(["  #0  larp-image-b99f876b74d4a77f.dll+0x4da6315"; 40]);
        lignes.extend([ARRET, "INFO title: BacktraceBreakpad"]);
        let traces = traces_du_journal("packs", &lignes);
        assert!(traces.packs_rpf.is_some());
        let d = diagnostiquer(CODE_POINT_D_ARRET, false, &traces, &[], "j.log", None);
        assert_eq!(d.cause, Cause::AssertionJeu);
        assert_eq!(
            d.lignes,
            vec![
                texte("sortie.assertion_jeu"),
                texte_avec("sortie.lieu", &[("site", "larp-image-b99f876b74d4a77f.dll+0x4da6315")]),
                texte("sortie.assertion.packs_rpf"),
            ]
        );
        // Un autre code de sortie ne prend pas ce conseil.
        let violation = diagnostiquer(0xC000_0005, false, &traces, &[], "j.log", None);
        assert!(!violation.lignes.contains(&texte("sortie.assertion.packs_rpf")));

        let packs = |nom: &str, lignes: &[&str]| traces_du_journal(nom, lignes).packs_rpf.is_some();
        assert!(packs("packs-deux", &[ECHEC, &autre, ARRET]));
        let autre_reprise = REPRISE.replace("4166680592", "4166668784");
        assert!(packs("packs-autre-reprise", &[ECHEC, &autre, &autre_reprise, ARRET]));
        let loin: Vec<&str> = [ECHEC, autre.as_str()]
            .into_iter()
            .chain(["INFO title: running"; 64])
            .chain([ARRET])
            .collect();
        let decale = ARRET.replace("4da6315", "4da63150");
        let refuses: [(&str, Vec<&str>); 8] = [
            ("packs-seul", vec![ARRET]),
            ("packs-un", vec![ECHEC, ARRET]),
            ("packs-repris", vec![ECHEC, &autre, REPRISE, ARRET]),
            ("packs-premiere", vec![ECHEC, &autre, &premiere_chance]),
            ("packs-apres", vec![ARRET, ECHEC, &autre]),
            ("packs-autre-adresse", vec![ECHEC, &autre, &decale, ARRET]),
            ("packs-suivi", vec![ECHEC, &autre, ARRET, &decale]),
            ("packs-loin", loin),
        ];
        for (nom, lignes) in refuses {
            assert!(!packs(nom, &lignes), "{nom}");
        }
        // Un autre échec ou une autre archive ne compte pas.
        for echec in [
            ECHEC.replace("archive=\"packs.rpf\" ", ""),
            ECHEC.replace("packs.rpf", "other.rpf"),
            ECHEC.replace("options=0x1", "options=0x400001"),
            ECHEC.replace("0x8007000d", "0x80070057"),
            format!("INFO title: {ECHEC}"),
        ] {
            assert!(!packs("packs-variante", &[ECHEC, &echec, ARRET]), "{echec}");
        }
    }

    /// vodka 0.6.3 et 0.7.0 : une violation d'accès dit son lieu et un conseil selon le module ; rien de plus pour la
    /// couche elle-même.
    #[test]
    fn violation_d_acces_selon_le_module() {
        let diagnostic = |ligne: &str| diagnostiquer(0xC000_0005, false, &avec_exception(ligne), &[], "j.log", None);
        for (ligne, site, cle) in [
            (
                "larp: unhandled exception 0xc0000005 at amdxc64.dll+0x1a2b (read 0x0)",
                "amdxc64.dll+0x1a2b",
                "sortie.violation.compilateur_amd",
            ),
            (
                "larp: unhandled exception 0xc0000005 at nvwgf2umx.dll+0x10",
                "nvwgf2umx.dll+0x10",
                "sortie.violation.pilote_nvidia",
            ),
            (
                "larp: unhandled exception 0xc0000005 at sl.interposer.dll+0x20",
                "sl.interposer.dll+0x20",
                "sortie.violation.pilote_nvidia",
            ),
            (
                "larp: unhandled exception 0xc0000005 at MFGUnlocker.dll+0x30",
                "MFGUnlocker.dll+0x30",
                "sortie.violation.pilote_nvidia",
            ),
            (
                "larp: unhandled exception 0xc0000005 at larp-image-0123456789abcdef.dll+0x2215c35",
                "larp-image-0123456789abcdef.dll+0x2215c35",
                "sortie.assertion.chien_de_garde",
            ),
            (
                "larp: unhandled exception 0xc0000005 at larp-image-0123456789abcdef.dll+0x1234",
                "larp-image-0123456789abcdef.dll+0x1234",
                "sortie.violation.code_du_jeu",
            ),
        ] {
            let d = diagnostic(ligne);
            assert_eq!(d.cause, Cause::ViolationAcces);
            assert_eq!(
                d.lignes,
                vec![
                    texte("sortie.violation_acces"),
                    texte_avec("sortie.lieu", &[("site", site)]),
                    texte(cle),
                ],
                "{ligne}"
            );
        }
        // La couche elle-même, ou une autre exception que celle du code : le texte d'avant, seul.
        for ligne in [
            "larp: unhandled exception 0xc0000005 at larp.exe+0x1f3a2c0 (read 0x18: nothing mapped there)",
            "larp: unhandled exception 0xc000001d at amdxc64.dll+0x10",
        ] {
            assert_eq!(
                diagnostic(ligne).lignes,
                vec![texte("sortie.violation_acces")],
                "{ligne}"
            );
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests_linux {
    use super::*;

    #[test]
    fn un_exe_windows_passe_par_run_sh_et_un_programme_linux_non() {
        let dossier = std::env::temp_dir().join(format!("jlvi-lancement-linux-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        fs::create_dir_all(&dossier).unwrap();
        let windows = dossier.join("jlvi.exe");
        fs::write(&windows, b"MZ\x90\x00").unwrap();
        let linux = dossier.join("faux.exe");
        fs::write(&linux, b"\x7fELF").unwrap();
        let arguments = [OsString::from("run"), OsString::from("/jeu/titre.exe")];

        let commande = commande_de_lancement(&windows, &arguments);
        assert_eq!(commande.get_program(), dossier.join("linux").join("run.sh").as_os_str());
        let vus: Vec<_> = commande.get_args().collect();
        assert_eq!(vus, ["--exec", windows.to_str().unwrap(), "run", "/jeu/titre.exe"]);

        let commande = commande_de_lancement(&linux, &arguments);
        assert_eq!(commande.get_program(), linux.as_os_str());
        assert_eq!(commande.get_args().count(), 2);
        assert_eq!(script_linux_pour(&dossier.join("absent.exe")), None);
        let _ = fs::remove_dir_all(&dossier);
    }

    #[test]
    fn journal_ouvert_en_ecriture_vu_dans_proc() {
        let chemin = std::env::temp_dir().join(format!("jlvi-ecriture-{}.log", std::process::id()));
        fs::write(&chemin, b"x").unwrap();
        assert!(!ouvert_en_ecriture(&chemin).unwrap());
        let tenu = OpenOptions::new().append(true).open(&chemin).unwrap();
        assert!(ouvert_en_ecriture(&chemin).unwrap());
        drop(tenu);
        let _lecteur = File::open(&chemin).unwrap();
        assert!(!ouvert_en_ecriture(&chemin).unwrap(), "un lecteur ne compte pas");
        let _ = fs::remove_file(&chemin);
    }
}
