//! Garde-fous avant lancement (tâche T1A, règles S1 à S10, fonction 9 du par. 4.1 du cahier des charges).
//!
//! Avant chaque partie et chaque essai à blanc, le module rend une liste ordonnée de verdicts ([`Verifications`]) :
//! permis, avertissement ou refus, chacun avec son texte français de [`crate::textes`]. « Jouer » n'est permis que
//! sans aucun refus ([`Verifications::jouer_permis`]).
//!
//! Deux temps, pour que chaque garde se teste seule avec des faux :
//! 1. [`relever`] lit l'état du PC pour un profil en appelant les modules existants, et le range dans [`EtatPc`] :
//!    élévation ([`diagnostic::est_eleve`]), processus ([`processus_en_cours`]), drapeau du banc
//!    ([`Config::drapeau_banc_effectif`], lu seulement), dossier du jeu ([`Profil::dossier_jeu`]), chemins finals des
//!    dossiers ([`ListeProtegee`]), empreinte de l'exe ([`CacheEmpreintes::verifier_exe`]), DLL à côté de l'exe
//!    ([`dll_du_dossier`]), runtime D3D12 du paquet ([`d3d12::etat_runtime`]), exe et DLL du paquet comparés à son
//!    enregistrement ([`binaires::verifier_avec_cache`]), état des shaders ([`shaders::etat_des_shaders`]), version du
//!    pilote NVIDIA ([`diagnostic::pilote_nvidia`]), mémoire de la chauffe ([`chauffe::MemoireChauffe::charger`]), place
//!    libre ([`diagnostic::place_libre`]) et mémoire vidéo de la carte rapide ([`memoire_video_mo`]). Rien n'est écrit,
//!    ni créé, ni supprimé.
//! 2. [`decider`] transforme cet état en verdicts, sans aucun appel au système.
//!
//! [`verifier_avant_lancement`] enchaîne les deux.
//!
//! **Pour jouer, ce qui est vérifié est ce qui est lancé** (revue de sécurité, points I1 et I2). Le relevé passe par
//! le cache d'empreintes, ce qui convient à l'affichage ; la commande qui lance une partie remplace ensuite l'empreinte
//! de l'exe et la comparaison des binaires par celles du paquet verrouillé ([`retenir_le_paquet_verrouille`] : fichiers
//! ouverts une fois, hachés en entier, gardés ouverts jusqu'à la création du processus). Elle donne à la couche les
//! chemins finals de la copie, du cache et du dossier de travail relevés ici ([`EtatPc::donnees`]…), et refait leur
//! vérification juste avant le lancement ([`reverifier_dossiers`]), puis après la partie ([`dossiers_changes`]).
//!
//! | Garde | Règle | Refus | Avertissement |
//! |---|---|---|---|
//! | [`Garde::Administrateur`] | S2 | élévation présente, ou illisible | — |
//! | [`Garde::JeuOuvert`] | S9 | un processus `larp*`, `vodka*`, `jlvi*`, `MiniXS*` ou `victory*` tourne (le lanceur lui-même excepté), ou la liste des processus ne se lit pas | — |
//! | [`Garde::SerieDuBanc`] | S9 | le drapeau du banc existe, ou sa présence ne se lit pas | — |
//! | [`Garde::Sauvegardes`] | S1 | dossier du jeu illisible ; copie des sauvegardes refusée par son chemin final | — |
//! | [`Garde::Dossiers`] | S6, S7 | isolement du profil ([`Profil::verifier_isolement`]) ; cache ou dossier de travail refusé par son chemin final | — |
//! | [`Garde::EmpreinteExe`] | S10 | exe absent, illisible ou différent de l'empreinte relevée à l'enregistrement | profil sans empreinte complète (`sha256`) : seuls 16 caractères sont comparés, et jouer est refusé par la commande |
//! | [`Garde::Dll`] | S5 | DLL absente de `dll_attendues` ; sans cette liste, l'une de [`DLL_DETOURNEES`] | autre DLL, quand le profil n'a pas de liste ; `D3D12Core.dll` absent alors que l'exe le demande ([`d3d12`]) |
//! | [`Garde::Binaires`] | S5, S10 | paquet jamais enregistré, enregistrement illisible, exe ou DLL modifié, ajouté ou retiré (sous-dossiers compris), lien ou jonction dans le paquet | — |
//! | [`Garde::Shaders`] | par. 4.1, fonction 4 ; jalon 201 | cache illisible ; sinon, paquet ni mémorisé chaud pour ce pilote ([`chauffe_memorisee`]) ni assez de pipelines ([`shaders`]) | — |
//! | [`Garde::Place`] | S9 | — | moins de `place_libre_minimum_go` sur le disque du cache, ou place inconnue |
//! | [`Garde::MemoireVideo`] | Frame Pacing Lab | cible de mémoire vidéo du profil ([`cible_memoire`]) au-delà de 85 % de la carte ([`juger_memoire_video`]) | mémoire vidéo inconnue |
//! | [`Garde::ArchivesJeu`] | larp-amd #1029 | dossier du jeu inconnu ; une archive de [`ARCHIVES_INDISPENSABLES`] absente, vide, illisible, ou rangée dans un sous-dossier au lieu d'être à côté de l'exe du titre ([`archives_du_jeu`], lecture seule) | — |
//!
//! **Dossiers protégés, profil par profil.** La liste protégée d'un profil réunit sa propre source et ses
//! `dossiers_proteges` ([`Profil::proteges`]), les dossiers protégés communs de [`Config`], le dossier du jeu, celui du
//! paquet et les dossiers des autres lanceurs. Elle ne contient jamais les sources des autres profils : la source de
//! VODKA est la copie où joue G7 (`play-g7-data`), si bien qu'une liste commune ferait refuser G7. Le cache et le
//! dossier de travail ne sont pas comparés au dossier du paquet, que `FORMAT.md` permet (`{paquet}\cache`,
//! `{paquet}`) pour rester identique aux scripts actuels.
//!
//! Deux refus peuvent être passés, chacun par sa propre confirmation explicite ([`Confirmation`],
//! [`Verifications::jouer_permis_avec`]) : celui des shaders par « Jouer quand même… » (`--jouer-quand-meme`), celui
//! de la mémoire vidéo par `--memoire-video-quand-meme`. Tous les autres bloquent. L'interface ne propose encore que
//! le premier, et seulement quand il est le seul refus ([`Verifications::jouer_quand_meme_possible`]).
//!
//! **Mémoire vidéo.** La règle reprend celle du pack Frame Pacing Lab (cible de la carte bornée à 85 % de sa mémoire
//! vidéo), après son échec sur une carte de 8 Go : 14 500 Mo visés, 3 à 4 images par seconde. La cible d'un profil
//! vient de ses arguments et de ses variables ([`cible_memoire`]) ; la mémoire vidéo, de la carte rapide vue par DXGI
//! ([`memoire_video_mo`]). Inconnue, elle ne fait jamais refuser : la garde avertit seulement.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::binaires::{self, ErreurBinaires, PaquetVerrouille};
use crate::chauffe::{self, EtatMemoire, MemoireChauffe};
use crate::chemins::{self, CheminFinal, GenreProtege, ListeProtegee, Refus};
use crate::config::{self, Config};
use crate::d3d12::{self, EtatRuntime};
use crate::diagnostic;
use crate::empreintes::{CacheEmpreintes, Empreinte, EmpreinteAttendue, ErreurEmpreinte};
use crate::profils::Profil;
use crate::shaders::{self, EtatShaders, RaisonDuChangement};
use crate::textes::{texte, texte_avec};

/// Début des noms d'exe interdits pendant une partie, casse ignorée (S9) : la couche, ses variantes et les autres
/// lanceurs.
pub const PROCESSUS_INTERDITS: [&str; 5] = ["larp", "vodka", "jlvi", "minixs", "victory"];

/// Exe du lanceur lui-même (ligne de commande et interface), exclus du motif `jlvi*`, casse ignorée.
pub const EXE_DU_LANCEUR: [&str; 2] = ["jlvi-launcher.exe", "jlvi-lanceur.exe"];

/// DLL qui détournent le chargement d'un exe, refusées à côté de l'exe même quand le profil n'a pas de liste
/// `dll_attendues` (exemples de S5).
pub const DLL_DETOURNEES: [&str; 4] = ["winmm.dll", "version.dll", "dxgi.dll", "hid.dll"];

/// Octets d'un « Go » affiché (2^30, comme le diagnostic et le Gestionnaire des tâches).
const OCTETS_PAR_GO: u64 = 1 << 30;

/// Part de la mémoire vidéo de la carte que la cible d'un profil ne doit pas dépasser, en pourcent : la règle du pack
/// Frame Pacing Lab (`fix-nvidia-device-lost.ps1` : cible de la carte = 85 % de sa mémoire vidéo).
pub const PART_MAX_MEMOIRE_VIDEO_POURCENT: u64 = 85;

/// Cible du préréglage console Series X, en Mo (2^20 octets, comme la couche) : les 13,5 Gio de mémoire du titre de la
/// Series X (10 Gio + 3,5 Gio, `console.rs` de la couche), comptés comme le fait le préréglage Series X par défaut du
/// pack Frame Pacing Lab (`LARP_CARD_TARGET_MB=14500`). `--stream-budget` n'y change rien : la réserve de flux de la
/// Series X n'est pas connue.
pub const CIBLE_SERIES_X_MO: u64 = 14_500;

/// Cible du préréglage console Series S avec tout son budget de flux, en Mo : le plus haut relevé en vraie partie
/// (console Series S, budget de flux 3977, carte de 8 Go : 6 190 Mo), arrondi.
pub const CIBLE_SERIES_S_MO: u64 = 6_200;

/// Budget de flux de la Series S, en Mo, tel que la couche le dit (`title_mb=3977`). `--stream-budget` au-dessus n'y
/// change rien ; en dessous, la différence est retirée de [`CIBLE_SERIES_S_MO`].
pub const BUDGET_FLUX_SERIES_S_MO: u64 = 3_977;

/// Option de larp (et de JLVI) qui donne la mémoire vidéo que la couche se donne, en Mo.
const OPTION_BUDGET_CARTE: &str = "--card-budget";
/// Variable du pack Frame Pacing Lab qui donne la cible de la carte, en Mo.
const VARIABLE_CIBLE_CARTE: &str = "LARP_CARD_TARGET_MB";
/// Option de larp qui choisit la console que voit le titre (Series X sans elle).
const OPTION_CONSOLE: &str = "--console";
/// Option de larp qui abaisse le budget de flux des textures et de la géométrie, en Mo.
const OPTION_BUDGET_FLUX: &str = "--stream-budget";

// ---------------------------------------------------------------------------------------------------------------
// Verdicts
// ---------------------------------------------------------------------------------------------------------------

/// Statut d'une vérification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Statut {
    /// La vérification passe.
    Permis,
    /// Signalé, sans bloquer « Jouer ».
    Avertissement,
    /// « Jouer » est grisé.
    Refus,
}

impl Statut {
    /// Libellé affiché : « OK », « Avertissement » ou « Refus ».
    pub fn libelle(self) -> String {
        texte(match self {
            Statut::Permis => "statut.ok",
            Statut::Avertissement => "statut.avertissement",
            Statut::Refus => "statut.refus",
        })
    }
}

/// Garde-fou vérifié, dans l'ordre de la liste affichée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Garde {
    /// JLVI ne tourne pas en administrateur (S2).
    Administrateur,
    /// Aucun jeu ni autre lanceur ouvert (S9).
    JeuOuvert,
    /// Aucune série du banc en cours (S9).
    SerieDuBanc,
    /// La copie des sauvegardes n'est pas un dossier protégé (S1).
    Sauvegardes,
    /// Cache et dossier de travail propres à JLVI, hors du jeu et des dossiers protégés (S6, S7).
    Dossiers,
    /// Exe du paquet conforme à l'empreinte relevée à son enregistrement (S10).
    EmpreinteExe,
    /// Aucune DLL inconnue à côté de l'exe du paquet (S5).
    Dll,
    /// Exe et DLL du paquet, sous-dossiers compris, conformes à son enregistrement (S5, S10).
    Binaires,
    /// Shaders prêts (par. 4.1, fonction 4).
    Shaders,
    /// Place libre sur le disque du cache (S9).
    Place,
    /// Cible de mémoire vidéo du profil sous 85 % de la carte.
    MemoireVideo,
    /// Archives indispensables du jeu présentes à leur place (larp-amd #1029).
    ArchivesJeu,
}

impl Garde {
    /// Toutes les gardes, dans l'ordre des verdicts de [`decider`].
    pub const TOUTES: [Garde; 12] = [
        Garde::Administrateur,
        Garde::JeuOuvert,
        Garde::SerieDuBanc,
        Garde::Sauvegardes,
        Garde::Dossiers,
        Garde::EmpreinteExe,
        Garde::Dll,
        Garde::Binaires,
        Garde::Shaders,
        Garde::Place,
        Garde::MemoireVideo,
        Garde::ArchivesJeu,
    ];

    /// Confirmation explicite qui passe un refus de cette garde ; `None` : son refus bloque toujours.
    pub fn confirmation(self) -> Option<Confirmation> {
        match self {
            Garde::Shaders => Some(Confirmation::ShadersPasPrets),
            Garde::MemoireVideo => Some(Confirmation::MemoireVideo),
            _ => None,
        }
    }
}

/// Confirmation explicite qui passe le refus d'une garde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    /// « Jouer quand même… » (`--jouer-quand-meme`) : passe le refus des shaders ; le bilan est marqué « shaders non
    /// prêts ».
    ShadersPasPrets,
    /// `--memoire-video-quand-meme` : passe le refus de la mémoire vidéo.
    MemoireVideo,
}

/// Verdict d'une garde, avec son texte français.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub garde: Garde,
    pub statut: Statut,
    /// Clé du texte dans `fr.json`.
    pub cle: &'static str,
    /// Texte complet, paramètres remplacés.
    pub texte: String,
    /// Explication plus longue à afficher sous un refus, s'il y en a une.
    pub aide: Option<String>,
}

impl Verdict {
    fn permis(garde: Garde, cle: &'static str, parametres: &[(&str, &str)]) -> Self {
        Self::nouveau(garde, Statut::Permis, cle, texte_avec(cle, parametres), None)
    }

    fn avertissement(garde: Garde, cle: &'static str, parametres: &[(&str, &str)]) -> Self {
        Self::nouveau(garde, Statut::Avertissement, cle, texte_avec(cle, parametres), None)
    }

    fn refus(garde: Garde, cle: &'static str, message: String, aide: Option<String>) -> Self {
        Self::nouveau(garde, Statut::Refus, cle, message, aide)
    }

    fn nouveau(garde: Garde, statut: Statut, cle: &'static str, message: String, aide: Option<String>) -> Self {
        Self {
            garde,
            statut,
            cle,
            texte: message,
            aide,
        }
    }
}

/// Liste ordonnée des verdicts, une ligne par garde, dans l'ordre de [`Garde::TOUTES`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verifications {
    pub verdicts: Vec<Verdict>,
}

impl Verifications {
    /// « Jouer » est permis : aucun refus.
    pub fn jouer_permis(&self) -> bool {
        self.refus().next().is_none()
    }

    /// Le seul refus est celui des shaders : l'interface peut proposer « Jouer quand même… », avec confirmation, et
    /// le bilan sera marqué « shaders non prêts » (par. 4.1, fonction 4).
    pub fn jouer_quand_meme_possible(&self) -> bool {
        let mut refus = self.refus().peekable();
        refus.peek().is_some() && refus.all(|verdict| verdict.garde == Garde::Shaders)
    }

    /// Les refus, dans l'ordre.
    pub fn refus(&self) -> impl Iterator<Item = &Verdict> {
        self.verdicts.iter().filter(|verdict| verdict.statut == Statut::Refus)
    }

    /// Les refus que les confirmations données ne passent pas, dans l'ordre.
    pub fn refus_restants<'a>(&'a self, confirmations: &'a [Confirmation]) -> impl Iterator<Item = &'a Verdict> + 'a {
        self.refus().filter(|verdict| {
            !verdict
                .garde
                .confirmation()
                .is_some_and(|confirmation| confirmations.contains(&confirmation))
        })
    }

    /// « Jouer » est permis avec ces confirmations : chaque refus est passé par l'une d'elles.
    pub fn jouer_permis_avec(&self, confirmations: &[Confirmation]) -> bool {
        self.refus_restants(confirmations).next().is_none()
    }

    /// Avec les confirmations données (celle de `garde` mise à part), il reste au moins un refus, et tous sont de
    /// `garde` : sa confirmation suffirait. Sans confirmation et pour les shaders, c'est
    /// [`Verifications::jouer_quand_meme_possible`].
    pub fn seule_garde_restante(&self, garde: Garde, confirmations: &[Confirmation]) -> bool {
        let autres: Vec<Confirmation> = confirmations
            .iter()
            .copied()
            .filter(|&confirmation| Some(confirmation) != garde.confirmation())
            .collect();
        let mut restants = self.refus_restants(&autres).peekable();
        restants.peek().is_some() && restants.all(|verdict| verdict.garde == garde)
    }

    /// Les avertissements, dans l'ordre.
    pub fn avertissements(&self) -> impl Iterator<Item = &Verdict> {
        self.verdicts
            .iter()
            .filter(|verdict| verdict.statut == Statut::Avertissement)
    }

    /// Verdict d'une garde.
    pub fn verdict(&self, garde: Garde) -> Option<&Verdict> {
        self.verdicts.iter().find(|verdict| verdict.garde == garde)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// État du PC
// ---------------------------------------------------------------------------------------------------------------

/// Un processus qui tourne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Processus {
    pub pid: u32,
    /// Nom de l'exe, tel que Windows le donne (`larp.exe`).
    pub exe: String,
}

/// Drapeau du banc à surveiller, et sa présence.
#[derive(Debug)]
pub struct EtatDrapeau {
    pub chemin: PathBuf,
    /// `Ok(true)` si le fichier existe ; une erreur si sa présence ne se lit pas.
    pub present: io::Result<bool>,
}

/// Place libre du disque du cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtatPlace {
    /// Dossier dont le disque est mesuré : le chemin final du cache s'il est connu (une jonction peut mener sur un
    /// autre disque), sinon le chemin du profil.
    pub chemin: PathBuf,
    /// Octets libres, ou `None` si la place ne se lit pas.
    pub libre: Option<u64>,
}

/// État du PC pour un profil : tout ce que [`decider`] juge, relevé par [`relever`] ou fabriqué par les tests.
#[derive(Debug)]
pub struct EtatPc {
    /// Élévation du processus ([`diagnostic::est_eleve`]) ; `None` si elle ne se lit pas.
    pub eleve: Option<bool>,
    /// Processus qui tournent ; `None` si la liste ne se lit pas.
    pub processus: Option<Vec<Processus>>,
    /// Numéro du processus du lanceur, exclu de la recherche des processus interdits.
    pub pid_lanceur: u32,
    /// Drapeau du banc, s'il y en a un à surveiller.
    pub drapeau_banc: Option<EtatDrapeau>,
    /// Dossier du jeu du profil ([`Profil::dossier_jeu`]).
    pub jeu: Result<PathBuf, config::Erreur>,
    /// Copie des sauvegardes, vérifiée par [`ListeProtegee::verifier_dossier`] avec [`proteges_des_donnees`].
    pub donnees: Result<CheminFinal, Refus>,
    /// Cache des shaders, vérifié par [`ListeProtegee::verifier_destination`] avec [`proteges_du_cache`].
    pub cache: Result<CheminFinal, Refus>,
    /// Dossier de travail, vérifié comme le cache.
    pub travail: Result<CheminFinal, Refus>,
    /// Empreinte de l'exe du paquet ([`CacheEmpreintes::verifier_exe`]).
    pub empreinte_exe: Result<Empreinte, ErreurEmpreinte>,
    /// DLL à côté de l'exe du paquet ([`dll_du_dossier`]).
    pub dll: io::Result<Vec<String>>,
    /// Exe et DLL du paquet comparés à son enregistrement : nombre de fichiers conformes
    /// ([`binaires::verifier_avec_cache`], ou [`retenir_le_paquet_verrouille`] pour jouer).
    pub binaires: Result<usize, ErreurBinaires>,
    /// Runtime D3D12 du paquet : demandé par l'exe, et `D3D12Core.dll` présent ou non ([`d3d12::etat_runtime`]).
    pub runtime_d3d12: EtatRuntime,
    /// Contrôle « shaders prêts » ([`shaders::etat_des_shaders`]).
    pub shaders: io::Result<EtatShaders>,
    /// Version du pilote NVIDIA ([`diagnostic::pilote_nvidia`]) ; `None` sans carte NVIDIA ou si elle ne se lit pas.
    pub pilote_nvidia: Option<String>,
    /// Mémoire de la chauffe (`<racine>\shaders-chauds.json`, [`chauffe::MemoireChauffe::charger`]).
    pub memoire_chauffe: Result<MemoireChauffe, config::Erreur>,
    /// Place libre sur le disque du cache.
    pub place: EtatPlace,
    /// Mémoire vidéo dédiée de la carte rapide, en Mo ([`memoire_video_mo`]) ; `None` si elle ne se lit pas.
    pub memoire_video_mo: Option<u64>,
    /// Archives indispensables du dossier du jeu ([`archives_du_jeu`]) ; `None` si le dossier du jeu n'est pas connu.
    pub archives_jeu: Option<Vec<ArchiveJeu>>,
}

// ---------------------------------------------------------------------------------------------------------------
// Relevé
// ---------------------------------------------------------------------------------------------------------------

/// Vérifie tout pour le profil : [`relever`], puis [`decider`].
pub fn verifier_avant_lancement(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> Verifications {
    decider(profil, config, &relever(profil, config, empreintes))
}

/// Relève l'état du PC pour le profil, en lecture seule, en appelant les modules existants.
///
/// L'exe du paquet est relu en entier si le cache d'empreintes ne le connaît pas (S10). Le drapeau du banc est
/// seulement testé, jamais créé ni ouvert.
pub fn relever(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let racine = config.racine.as_path();
    let jeu = profil.dossier_jeu();
    let jeu_lu = jeu.as_ref().ok().map(PathBuf::as_path);

    let [donnees, cache, travail] = verifier_dossiers(profil, config, jeu_lu);
    let chemin_cache = profil.chemin_cache(racine);

    let exe = exe_du_paquet(profil);
    let empreinte_exe =
        empreinte_attendue(profil).and_then(|attendue| empreintes.verifier_exe(&exe, &attendue, &profil.nom));
    let dll = match exe.parent() {
        Some(dossier) => dll_du_dossier(dossier),
        None => Err(io::ErrorKind::NotFound.into()),
    };
    let binaires = binaires::verifier_avec_cache(profil, racine, empreintes);
    let runtime_d3d12 = d3d12::etat_runtime(&exe);
    let shaders = shaders::etat_des_shaders(&chemin_cache, profil.seuil_pipelines());
    let disque_du_cache = match &cache {
        Ok(final_du_cache) => final_du_cache.chemin().to_path_buf(),
        Err(_) => chemin_cache,
    };
    let place = EtatPlace {
        libre: diagnostic::place_libre(&disque_du_cache),
        chemin: disque_du_cache,
    };
    // Archives indispensables du jeu, en lecture seule (larp-amd #1029).
    let archives_jeu = jeu_lu.map(archives_du_jeu);

    EtatPc {
        eleve: diagnostic::est_eleve(),
        processus: processus_en_cours(),
        pid_lanceur: std::process::id(),
        drapeau_banc: config.drapeau_banc_effectif().map(|chemin| EtatDrapeau {
            present: chemin.try_exists(),
            chemin,
        }),
        jeu,
        donnees,
        cache,
        travail,
        empreinte_exe,
        dll,
        binaires,
        runtime_d3d12,
        shaders,
        pilote_nvidia: diagnostic::pilote_nvidia(),
        memoire_chauffe: MemoireChauffe::charger(&racine.join(chauffe::FICHIER_MEMOIRE)),
        place,
        memoire_video_mo: diagnostic::adaptateurs().and_then(|cartes| memoire_video_mo(&cartes)),
        archives_jeu,
    }
}

/// Copie des sauvegardes, cache et dossier de travail du profil, chacun vérifié par son chemin final (S1, S6, S7) :
/// la copie avec [`proteges_des_donnees`] et doit exister, le cache et le dossier de travail avec
/// [`proteges_du_cache`].
pub fn verifier_dossiers(profil: &Profil, config: &Config, jeu: Option<&Path>) -> [Result<CheminFinal, Refus>; 3] {
    let racine = config.racine.as_path();
    let pour_les_donnees = proteges_des_donnees(profil, config, jeu);
    let pour_le_cache = proteges_du_cache(profil, config, jeu);
    [
        pour_les_donnees.verifier_dossier(&profil.nom, &profil.chemin_donnees(racine)),
        pour_le_cache.verifier_destination(&profil.nom, &profil.chemin_cache(racine)),
        pour_le_cache.verifier_destination(&profil.nom, &profil.chemin_travail(racine)),
    ]
}

/// Les trois dossiers du profil (copie, cache, dossier de travail), tels qu'écrits dans le profil.
fn dossiers_du_profil(profil: &Profil, config: &Config) -> [PathBuf; 3] {
    let racine = config.racine.as_path();
    [
        profil.chemin_donnees(racine),
        profil.chemin_cache(racine),
        profil.chemin_travail(racine),
    ]
}

/// Juste avant le lancement : refait [`verifier_dossiers`] et exige les mêmes chemins finals que ceux relevés par les
/// gardes, que la couche va recevoir (revue de sécurité, point I1). Un dossier refusé rend son refus ; une jonction
/// qui mène ailleurs depuis les gardes rend `refus.chemin_final_change`.
pub fn reverifier_dossiers(profil: &Profil, config: &Config, etat: &EtatPc) -> Result<(), Refus> {
    let jeu = etat.jeu.as_ref().ok().map(PathBuf::as_path);
    let maintenant = verifier_dossiers(profil, config, jeu);
    let verifies = [&etat.donnees, &etat.cache, &etat.travail];
    for ((actuel, verifie), donne) in maintenant
        .into_iter()
        .zip(verifies)
        .zip(dossiers_du_profil(profil, config))
    {
        let actuel = actuel?;
        let verifie = verifie.as_ref().map_err(Clone::clone)?;
        if actuel != *verifie {
            let cle = "refus.chemin_final_change";
            return Err(Refus {
                cle,
                aide: None,
                message: texte_avec(
                    cle,
                    &[
                        ("chemin", &affiche(&donne)),
                        ("chemin_final", actuel.texte()),
                        ("chemin_verifie", verifie.texte()),
                    ],
                ),
            });
        }
    }
    Ok(())
}

/// Après la partie : texte d'une alerte pour chaque dossier (copie, cache, dossier de travail) dont le chemin final
/// n'est plus celui que la couche a reçu (une jonction a changé pendant la partie, revue de sécurité, point I1).
pub fn dossiers_changes(profil: &Profil, config: &Config, etat: &EtatPc) -> Vec<String> {
    let verifies = [&etat.donnees, &etat.cache, &etat.travail];
    let mut alertes = Vec::new();
    for (donne, verifie) in dossiers_du_profil(profil, config).into_iter().zip(verifies) {
        let Ok(verifie) = verifie else { continue };
        let actuel = match chemins::chemin_final_au_mieux(&donne) {
            Ok(actuel) if actuel == *verifie => continue,
            Ok(actuel) => actuel.texte().to_owned(),
            Err(erreur) => erreur.to_string(),
        };
        alertes.push(texte_avec(
            "avertissement.chemin_final_change",
            &[
                ("chemin", &affiche(&donne)),
                ("chemin_final", &actuel),
                ("chemin_verifie", verifie.texte()),
            ],
        ));
    }
    alertes
}

/// Pour jouer : remplace dans l'état relevé l'empreinte de l'exe et la comparaison des binaires par celles du paquet
/// verrouillé, hachés en entier sans cache (revue de sécurité, points I2 et I3). La décision porte alors sur les
/// fichiers qui seront lancés.
pub fn retenir_le_paquet_verrouille(profil: &Profil, config: &Config, etat: &mut EtatPc, paquet: &PaquetVerrouille) {
    etat.empreinte_exe = paquet.empreinte_exe(profil);
    etat.binaires = paquet.comparer(profil, &config.racine);
}

/// Mémoire vidéo dédiée de la carte rapide (celle que Windows donne aux jeux), en Mo de 2^20 octets, d'après les
/// cartes relevées par DXGI ([`diagnostic::adaptateurs`]) ; `None` sans carte, ou si sa mémoire dédiée est nulle.
///
/// C'est le seul point d'entrée de la mémoire vidéo pour les gardes : une autre détection de la machine peut le
/// remplacer sans toucher à la règle ([`juger_memoire_video`]).
pub fn memoire_video_mo(cartes: &[diagnostic::Adaptateur]) -> Option<u64> {
    cartes
        .iter()
        .find(|carte| carte.rapide)
        .map(|carte| carte.memoire_dediee >> 20)
        .filter(|&mo| mo > 0)
}

// ---------------------------------------------------------------------------------------------------------------
// Archives indispensables du jeu
// ---------------------------------------------------------------------------------------------------------------

/// Archives du jeu sans lesquelles il s'arrête sur une de ses assertions (0x80000003) sans rien afficher, relatives à
/// son dossier : `appdata0.rpf`, à côté de l'exe du titre (larp-amd #1029 de Jgmro : `int3` à `+0x2237178`, code
/// -2147483645), et `ttdb_graphics.ttpf` (vodka 0.6.1 à 0.6.3 : assertion à `+0x3E42541`). Les deux sont dans un dump
/// complet du jeu, là où les attend l'exe du titre.
#[cfg(windows)]
pub const ARCHIVES_INDISPENSABLES: [&str; 2] = ["appdata0.rpf", r"data\ttdb\graphics\ttdb_graphics.ttpf"];
/// Les mêmes archives, avec les barres de Linux.
#[cfg(not(windows))]
pub const ARCHIVES_INDISPENSABLES: [&str; 2] = ["appdata0.rpf", "data/ttdb/graphics/ttdb_graphics.ttpf"];

/// État d'une archive indispensable, relevé en lecture seule ([`archives_du_jeu`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EtatArchive {
    /// Un fichier non vide à sa place.
    Presente,
    /// Absente de sa place ; `ailleurs` : trouvée dans ce sous-dossier direct du dossier du jeu (l'exe du titre n'est
    /// alors pas à côté de ses archives).
    Absente { ailleurs: Option<PathBuf> },
    /// Un fichier de 0 octet.
    Vide,
    /// Sa présence ne se lit pas (message du système).
    Illisible(String),
}

/// Une archive indispensable et son état.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveJeu {
    /// Chemin relatif au dossier du jeu ([`ARCHIVES_INDISPENSABLES`]).
    pub chemin: &'static str,
    pub etat: EtatArchive,
}

/// Relève les archives indispensables du dossier du jeu, **en lecture seule** : `metadata` de chaque archive et, pour
/// une archive de la racine qui manque, `read_dir` du dossier du jeu pour la chercher un niveau plus bas. Rien n'est
/// créé, ouvert en écriture, déplacé ni supprimé ; les liens et jonctions ne sont pas suivis dans cette recherche.
pub fn archives_du_jeu(jeu: &Path) -> Vec<ArchiveJeu> {
    ARCHIVES_INDISPENSABLES
        .iter()
        .map(|&chemin| ArchiveJeu {
            chemin,
            etat: etat_archive(jeu, chemin),
        })
        .collect()
}

fn etat_archive(jeu: &Path, chemin: &str) -> EtatArchive {
    match fs::metadata(jeu.join(chemin)) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => EtatArchive::Presente,
        Ok(meta) if meta.is_file() => EtatArchive::Vide,
        Ok(_) => EtatArchive::Absente { ailleurs: None },
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => EtatArchive::Absente {
            ailleurs: archive_dans_un_sous_dossier(jeu, chemin),
        },
        Err(erreur) => EtatArchive::Illisible(erreur.to_string()),
    }
}

/// Sous-dossier direct du dossier du jeu qui contient l'archive `nom` (une archive de la racine seulement), le premier
/// par ordre alphabétique.
fn archive_dans_un_sous_dossier(jeu: &Path, nom: &str) -> Option<PathBuf> {
    if nom.contains(['\\', '/']) {
        return None;
    }
    let mut sous_dossiers: Vec<PathBuf> = fs::read_dir(jeu)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entree| entree.file_type().is_ok_and(|genre| genre.is_dir()))
        .map(|entree| entree.path())
        .collect();
    sous_dossiers.sort();
    sous_dossiers
        .into_iter()
        .find(|dossier| fs::metadata(dossier.join(nom)).is_ok_and(|meta| meta.is_file()))
}

// ---------------------------------------------------------------------------------------------------------------
// Cible de mémoire vidéo d'un profil
// ---------------------------------------------------------------------------------------------------------------

/// Ce qui fixe la mémoire vidéo que vise un profil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrigineCible {
    /// `--card-budget N` dans les arguments (option de larp et de JLVI).
    OptionBudgetCarte,
    /// `LARP_CARD_TARGET_MB=N` dans les variables (pack Frame Pacing Lab).
    VariableCibleCarte,
    /// `--console series-x`, ou aucune console : larp prend la Series X par défaut.
    ConsoleSeriesX,
    /// `--console series-s`, avec le budget de flux de `--stream-budget` s'il y en a un.
    ConsoleSeriesS { budget_flux_mo: Option<u64> },
}

impl OrigineCible {
    /// Texte affiché dans `{origine_cible}`.
    pub fn texte(self) -> String {
        match self {
            OrigineCible::OptionBudgetCarte => texte("memoire_video.origine.option_carte"),
            OrigineCible::VariableCibleCarte => texte("memoire_video.origine.variable_carte"),
            OrigineCible::ConsoleSeriesX => texte("memoire_video.origine.series_x"),
            OrigineCible::ConsoleSeriesS { budget_flux_mo: None } => texte("memoire_video.origine.series_s"),
            OrigineCible::ConsoleSeriesS {
                budget_flux_mo: Some(budget),
            } => texte_avec(
                "memoire_video.origine.series_s_flux",
                &[("valeur", &budget.to_string())],
            ),
        }
    }
}

/// Mémoire vidéo que vise un profil, en Mo de 2^20 octets (comme la couche).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CibleMemoire {
    pub mo: u64,
    pub origine: OrigineCible,
}

/// Mémoire vidéo que vise un profil d'après ses arguments (ceux d'avant `--`, qui vont à la couche) et ses variables :
/// 1. une cible explicite, `--card-budget N` ou `LARP_CARD_TARGET_MB=N`, la plus haute des deux si les deux sont là ;
/// 2. sinon le préréglage console : Series X, ou aucune console, [`CIBLE_SERIES_X_MO`] ; Series S,
///    [`CIBLE_SERIES_S_MO`] moins ce que `--stream-budget` retire à [`BUDGET_FLUX_SERIES_S_MO`].
///
/// Une valeur qui n'est pas un nombre entier positif est ignorée : la couche la refuserait d'elle-même.
pub fn cible_memoire(arguments: &[String], variables: &[(String, String)]) -> CibleMemoire {
    let option = nombre_mo(valeur_option(arguments, OPTION_BUDGET_CARTE)).map(|mo| CibleMemoire {
        mo,
        origine: OrigineCible::OptionBudgetCarte,
    });
    let variable = variables
        .iter()
        .rev()
        .find(|(nom, _)| nom.eq_ignore_ascii_case(VARIABLE_CIBLE_CARTE))
        .and_then(|(_, valeur)| nombre_mo(Some(valeur)))
        .map(|mo| CibleMemoire {
            mo,
            origine: OrigineCible::VariableCibleCarte,
        });
    if let Some(explicite) = [option, variable].into_iter().flatten().max_by_key(|cible| cible.mo) {
        return explicite;
    }
    let series_s =
        valeur_option(arguments, OPTION_CONSOLE).is_some_and(|console| console.eq_ignore_ascii_case("series-s"));
    if !series_s {
        return CibleMemoire {
            mo: CIBLE_SERIES_X_MO,
            origine: OrigineCible::ConsoleSeriesX,
        };
    }
    let budget_flux_mo = nombre_mo(valeur_option(arguments, OPTION_BUDGET_FLUX));
    let retire = budget_flux_mo.map_or(0, |budget| BUDGET_FLUX_SERIES_S_MO.saturating_sub(budget));
    CibleMemoire {
        mo: CIBLE_SERIES_S_MO - retire,
        origine: OrigineCible::ConsoleSeriesS { budget_flux_mo },
    }
}

/// Valeur de la dernière `option` d'avant `--`, écrite `--option valeur` ou `--option=valeur`.
fn valeur_option<'a>(arguments: &'a [String], option: &str) -> Option<&'a str> {
    let fin = arguments
        .iter()
        .position(|argument| argument == "--")
        .unwrap_or(arguments.len());
    let avant = &arguments[..fin];
    let mut valeur = None;
    for (rang, argument) in avant.iter().enumerate() {
        if argument == option {
            valeur = avant.get(rang + 1).map(String::as_str);
        } else if let Some(collee) = argument.strip_prefix(option).and_then(|reste| reste.strip_prefix('=')) {
            valeur = Some(collee);
        }
    }
    valeur
}

/// Nombre entier positif de Mo, ou `None`.
fn nombre_mo(valeur: Option<&str>) -> Option<u64> {
    valeur?.trim().parse::<u64>().ok().filter(|&mo| mo > 0)
}

/// Règle de la garde de la mémoire vidéo, sans aucun appel au système : la cible du profil comparée à la mémoire
/// vidéo de la carte, toutes deux en Mo.
/// - mémoire vidéo inconnue (ou nulle) : avertissement, jamais de refus ;
/// - cible au-delà de [`PART_MAX_MEMOIRE_VIDEO_POURCENT`] % de la carte : refus, que seule la confirmation
///   [`Confirmation::MemoireVideo`] passe ;
/// - sinon : permis.
pub fn juger_memoire_video(cible: CibleMemoire, memoire_video_mo: Option<u64>) -> Verdict {
    let garde = Garde::MemoireVideo;
    let cible_mo = nombre_fr(cible.mo);
    let origine = cible.origine.texte();
    let Some(carte) = memoire_video_mo.filter(|&mo| mo > 0) else {
        return Verdict::avertissement(
            garde,
            "avertissement.memoire_video_inconnue",
            &[("cible_mo", &cible_mo), ("origine_cible", &origine)],
        );
    };
    let carte_mo = nombre_fr(carte);
    let part = u128::from(PART_MAX_MEMOIRE_VIDEO_POURCENT);
    if u128::from(cible.mo) * 100 <= u128::from(carte) * part {
        return Verdict::permis(
            garde,
            "verif.memoire_video",
            &[
                ("cible_mo", &cible_mo),
                ("vram_mo", &carte_mo),
                ("origine_cible", &origine),
            ],
        );
    }
    let pourcent = u64::try_from(u128::from(cible.mo) * 100 / u128::from(carte)).unwrap_or(u64::MAX);
    let max_mo = u64::try_from(u128::from(carte) * part / 100).unwrap_or(u64::MAX);
    let cle = "refus.memoire_video";
    let message = texte_avec(
        cle,
        &[
            ("cible_mo", &cible_mo),
            ("origine_cible", &origine),
            ("pourcent", &nombre_fr(pourcent)),
            ("vram_mo", &carte_mo),
            ("max_mo", &nombre_fr(max_mo)),
        ],
    );
    Verdict::refus(garde, cle, message, Some(texte("aide.memoire_video")))
}

/// Ce que la mémoire de la chauffe dit du paquet du profil, avec l'empreinte de son exe et le pilote NVIDIA relevés.
pub fn chauffe_memorisee(profil: &Profil, etat: &EtatPc) -> EtatMemoire {
    match &etat.memoire_chauffe {
        Ok(memoire) => memoire.consulter(
            etat.empreinte_exe.as_ref().ok().map(Empreinte::complete).as_deref(),
            &exe_du_paquet(profil),
            etat.pilote_nvidia.as_deref(),
        ),
        Err(erreur) => EtatMemoire::Illisible(erreur.texte()),
    }
}

/// Dossiers protégés pour la copie des sauvegardes du profil (S1, S7) : dossiers des autres lanceurs, source et
/// `dossiers_proteges` du profil, dossiers protégés communs de la configuration, dossier du jeu (s'il est connu) et
/// dossier du paquet. Jamais les sources des autres profils.
pub fn proteges_des_donnees(profil: &Profil, config: &Config, jeu: Option<&Path>) -> ListeProtegee {
    let mut liste = proteges_du_cache(profil, config, jeu);
    liste.ajouter(GenreProtege::Paquet, &profil.paquet.dossier);
    liste
}

/// Dossiers protégés pour le cache et le dossier de travail du profil (S6, S7) : ceux de [`proteges_des_donnees`],
/// sauf le dossier du paquet, que `FORMAT.md` permet pour le cache et le dossier de travail.
pub fn proteges_du_cache(profil: &Profil, config: &Config, jeu: Option<&Path>) -> ListeProtegee {
    let mut liste = ListeProtegee::avec_autres_lanceurs();
    for protege in profil
        .proteges()
        .into_iter()
        .chain(config.dossiers_proteges.iter().cloned())
    {
        liste.ajouter(GenreProtege::Sauvegardes, protege);
    }
    if let Some(jeu) = jeu {
        liste.ajouter(GenreProtege::Jeu, jeu);
    }
    liste
}

/// Exe de la couche : `paquet.exe` sous `paquet.dossier`.
pub fn exe_du_paquet(profil: &Profil) -> PathBuf {
    Path::new(&profil.paquet.dossier).join(&profil.paquet.exe)
}

/// Empreinte attendue de l'exe : `sha256` complet s'il est relevé, sinon `sha256_debut`.
fn empreinte_attendue(profil: &Profil) -> Result<EmpreinteAttendue, ErreurEmpreinte> {
    let paquet = &profil.paquet;
    EmpreinteAttendue::lire(paquet.sha256.as_deref().unwrap_or(&paquet.sha256_debut))
}

/// Noms des DLL (`*.dll`, casse ignorée) du premier niveau d'un dossier, sous-dossiers exclus, triés sans tenir
/// compte de la casse. Lecture seule.
pub fn dll_du_dossier(dossier: &Path) -> io::Result<Vec<String>> {
    let mut dll = Vec::new();
    for entree in fs::read_dir(dossier)? {
        let entree = entree?;
        if entree.file_type()?.is_dir() {
            continue;
        }
        let nom = entree.file_name().to_string_lossy().into_owned();
        if nom.to_lowercase().ends_with(".dll") {
            dll.push(nom);
        }
    }
    dll.sort_by_key(|nom| nom.to_lowercase());
    Ok(dll)
}

/// Processus qui tournent, par un instantané ToolHelp en lecture seule ; `None` si l'instantané échoue.
///
/// Le diagnostic (T1B) ne rend que les surimpressions et les remappeurs ; S9 demande tous les noms.
pub fn processus_en_cours() -> Option<Vec<Processus>> {
    systeme::processus()
}

/// Processus interdit pendant une partie (S9) : nom commençant par l'un de [`PROCESSUS_INTERDITS`], casse ignorée,
/// sauf le lanceur lui-même ([`EXE_DU_LANCEUR`] ou le numéro `pid_lanceur`).
pub fn processus_interdit(processus: &Processus, pid_lanceur: u32) -> bool {
    if processus.pid == pid_lanceur {
        return false;
    }
    let exe = processus.exe.to_lowercase();
    // Sous Linux, le lanceur s'appelle jlvi-launcher et jlvi-lanceur, sans `.exe`.
    let lanceur = EXE_DU_LANCEUR.contains(&exe.as_str())
        || (cfg!(not(windows)) && EXE_DU_LANCEUR.iter().any(|nom| nom.strip_suffix(".exe") == Some(exe.as_str())));
    !lanceur && PROCESSUS_INTERDITS.iter().any(|debut| exe.starts_with(debut))
}

// ---------------------------------------------------------------------------------------------------------------
// Décision
// ---------------------------------------------------------------------------------------------------------------

/// Verdicts du profil d'après l'état du PC, dans l'ordre de [`Garde::TOUTES`]. Aucun appel au système.
pub fn decider(profil: &Profil, config: &Config, etat: &EtatPc) -> Verifications {
    Verifications {
        verdicts: vec![
            garde_administrateur(etat.eleve),
            garde_jeu_ouvert(etat.processus.as_deref(), etat.pid_lanceur),
            garde_serie_du_banc(etat.drapeau_banc.as_ref()),
            garde_sauvegardes(&etat.jeu, &etat.donnees),
            garde_dossiers(profil, config, etat),
            garde_empreinte(profil, &etat.empreinte_exe),
            garde_dll(profil, &etat.dll, &etat.runtime_d3d12),
            garde_binaires(&etat.binaires),
            garde_shaders(profil, config, etat),
            garde_place(config, &etat.place),
            juger_memoire_video(
                cible_memoire(&profil.arguments, &profil.variables),
                etat.memoire_video_mo,
            ),
            garde_archives(&etat.jeu, etat.archives_jeu.as_deref()),
        ],
    }
}

fn garde_administrateur(eleve: Option<bool>) -> Verdict {
    let garde = Garde::Administrateur;
    let aide = || Some(texte("aide.administrateur"));
    match eleve {
        Some(false) => Verdict::permis(garde, "verif.administrateur", &[]),
        Some(true) => Verdict::refus(garde, "refus.administrateur", texte("refus.administrateur"), aide()),
        None => Verdict::refus(
            garde,
            "refus.elevation_inconnue",
            texte("refus.elevation_inconnue"),
            aide(),
        ),
    }
}

fn garde_jeu_ouvert(processus: Option<&[Processus]>, pid_lanceur: u32) -> Verdict {
    let garde = Garde::JeuOuvert;
    let Some(processus) = processus else {
        return Verdict::refus(
            garde,
            "refus.processus_illisibles",
            texte("refus.processus_illisibles"),
            None,
        );
    };
    let interdits: Vec<String> = processus
        .iter()
        .filter(|p| processus_interdit(p, pid_lanceur))
        .map(|p| format!("{} ({})", p.exe, p.pid))
        .collect();
    if interdits.is_empty() {
        Verdict::permis(garde, "verif.jeu_ouvert", &[])
    } else {
        let cle = "refus.jeu_ouvert";
        Verdict::refus(
            garde,
            cle,
            texte_avec(cle, &[("processus", &interdits.join(", "))]),
            None,
        )
    }
}

fn garde_serie_du_banc(drapeau: Option<&EtatDrapeau>) -> Verdict {
    let garde = Garde::SerieDuBanc;
    let aide = || Some(texte("aide.drapeau_banc"));
    let Some(drapeau) = drapeau else {
        return Verdict::permis(garde, "verif.serie_banc", &[]);
    };
    match &drapeau.present {
        Ok(false) => Verdict::permis(garde, "verif.serie_banc", &[]),
        Ok(true) => {
            let cle = "refus.drapeau_banc";
            Verdict::refus(
                garde,
                cle,
                texte_avec(cle, &[("drapeau", &affiche(&drapeau.chemin))]),
                aide(),
            )
        }
        Err(erreur) => Verdict::refus(garde, "erreur.lecture", erreur_lecture(&drapeau.chemin, erreur), aide()),
    }
}

fn garde_sauvegardes(jeu: &Result<PathBuf, config::Erreur>, donnees: &Result<CheminFinal, Refus>) -> Verdict {
    let garde = Garde::Sauvegardes;
    if let Err(erreur) = jeu {
        return Verdict::refus(garde, erreur.cle(), erreur.texte(), None);
    }
    match donnees {
        Ok(_) => Verdict::permis(garde, "verif.sauvegardes", &[]),
        Err(refus) => verdict_du_refus(garde, refus),
    }
}

fn garde_dossiers(profil: &Profil, config: &Config, etat: &EtatPc) -> Verdict {
    let garde = Garde::Dossiers;
    let jeu = etat.jeu.as_ref().ok().map(PathBuf::as_path);
    if let Err(erreur) = profil.verifier_isolement(Some(&config.racine), jeu, &config.dossiers_proteges) {
        return Verdict::refus(garde, erreur.cle(), erreur.texte(), None);
    }
    for dossier in [&etat.cache, &etat.travail] {
        if let Err(refus) = dossier {
            return verdict_du_refus(garde, refus);
        }
    }
    Verdict::permis(garde, "verif.dossiers", &[])
}

fn garde_empreinte(profil: &Profil, empreinte: &Result<Empreinte, ErreurEmpreinte>) -> Verdict {
    let garde = Garde::EmpreinteExe;
    let erreur = match empreinte {
        // Seuls 16 caractères comparés : jouer exige l'empreinte complète (revue de sécurité, point M3).
        Ok(_) if profil.paquet.sha256.is_none() => {
            return Verdict::avertissement(garde, "avertissement.empreinte_abregee", &[("profil", &profil.nom)]);
        }
        Ok(_) => return Verdict::permis(garde, "verif.empreinte_exe", &[]),
        Err(erreur) => erreur,
    };
    let (cle, message) = match erreur {
        ErreurEmpreinte::Differente { .. } => ("refus.empreinte_exe", erreur.message()),
        ErreurEmpreinte::ExeAbsent { .. } => ("refus.exe_absent", erreur.message()),
        ErreurEmpreinte::Lecture { .. } => ("erreur.lecture", erreur.message()),
        ErreurEmpreinte::Ecriture { .. } => ("erreur.ecriture", erreur.message()),
        // `message` donne alors le morceau de phrase `raison.sha_mal_forme`, à placer dans le refus du profil.
        ErreurEmpreinte::MalFormee => {
            let cle = "refus.profil_invalide";
            (
                cle,
                texte_avec(cle, &[("profil", &profil.nom), ("raison", &erreur.message())]),
            )
        }
    };
    Verdict::refus(garde, cle, message, erreur.aide())
}

/// Aucune DLL inconnue à côté de l'exe (S5), puis le runtime D3D12 du paquet : `D3D12Core.dll` absent alors que l'exe
/// le demande donne un avertissement (le jeu peut s'arrêter dès le démarrage sur 0x887E0003), présent est dit dans le
/// verdict permis.
fn garde_dll(profil: &Profil, dll: &io::Result<Vec<String>>, runtime: &EtatRuntime) -> Verdict {
    let garde = Garde::Dll;
    let presentes: Vec<&str> = match dll {
        Ok(presentes) => presentes.iter().map(String::as_str).collect(),
        Err(erreur) => {
            let dossier = exe_du_paquet(profil)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            return Verdict::refus(garde, "erreur.lecture", erreur_lecture(&dossier, erreur), None);
        }
    };
    let refus_dll = |inconnues: &[&str]| {
        let cle = "refus.dll_inconnue";
        let message = texte_avec(cle, &[("dll", &inconnues.join(", "))]);
        Verdict::refus(garde, cle, message, Some(texte("aide.dll_inconnue")))
    };
    // DLL présentes jamais relevées (profil sans `dll_attendues`) : signalées, sans bloquer.
    let non_relevees: Vec<&str> = match &profil.paquet.dll_attendues {
        Some(attendues) => {
            let attendues: Vec<&str> = attendues.iter().map(String::as_str).collect();
            let inconnues: Vec<&str> = presentes
                .into_iter()
                .filter(|nom| !contient_sans_casse(&attendues, nom))
                .collect();
            if !inconnues.is_empty() {
                return refus_dll(&inconnues);
            }
            Vec::new()
        }
        None => {
            let (detournees, autres): (Vec<&str>, Vec<&str>) = presentes
                .into_iter()
                .partition(|nom| contient_sans_casse(&DLL_DETOURNEES, nom));
            if !detournees.is_empty() {
                return refus_dll(&detournees);
            }
            autres
        }
    };
    let non_relevees = (!non_relevees.is_empty())
        .then(|| texte_avec("avertissement.dll_non_relevees", &[("dll", &non_relevees.join(", "))]));
    match (runtime, non_relevees) {
        (EtatRuntime::Absent(chemin), non_relevees) => {
            let cle = "avertissement.d3d12core_absent";
            let mut message = texte_avec(cle, &[("chemin", &affiche(chemin))]);
            if let Some(non_relevees) = non_relevees {
                message.push(' ');
                message.push_str(&non_relevees);
            }
            Verdict::nouveau(garde, Statut::Avertissement, cle, message, None)
        }
        (_, Some(non_relevees)) => Verdict::nouveau(
            garde,
            Statut::Avertissement,
            "avertissement.dll_non_relevees",
            non_relevees,
            None,
        ),
        (EtatRuntime::Present(_), None) => Verdict::permis(garde, "verif.dll_d3d12core", &[]),
        (EtatRuntime::NonDemande | EtatRuntime::Inconnu, None) => Verdict::permis(garde, "verif.dll", &[]),
    }
}

fn garde_binaires(binaires: &Result<usize, ErreurBinaires>) -> Verdict {
    let garde = Garde::Binaires;
    match binaires {
        Ok(nombre) => {
            let fichiers = nombre_fr(u64::try_from(*nombre).unwrap_or(u64::MAX));
            Verdict::permis(garde, "verif.binaires", &[("fichiers", &fichiers)])
        }
        Err(erreur) => Verdict::refus(garde, erreur.cle(), erreur.message(), erreur.aide()),
    }
}

/// Shaders prêts : contrôle désactivé (seuil à 0), sinon paquet mémorisé chaud pour ce pilote (jalon 201), sinon
/// assez de pipelines dans le cache. Un refus explique un nouveau dossier de pipelines et une mémoire caduque (autre
/// exe, autre pilote) ; un cache illisible, ou un nouveau dossier de pipelines pour une autre carte, est refusé même
/// si le paquet est mémorisé chaud.
fn garde_shaders(profil: &Profil, config: &Config, etat_pc: &EtatPc) -> Verdict {
    let garde = Garde::Shaders;
    let etat = match &etat_pc.shaders {
        Ok(etat) => etat,
        Err(erreur) => {
            let cache = profil.chemin_cache(&config.racine);
            let aide = Some(texte("aide.shaders_pas_prets"));
            return Verdict::refus(garde, "erreur.lecture", erreur_lecture(&cache, erreur), aide);
        }
    };
    if etat.verdict == shaders::Verdict::ControleDesactive {
        return Verdict::permis(garde, "verif.shaders_sans_controle", &[]);
    }
    let memoire = chauffe_memorisee(profil, etat_pc);
    // Un nouveau dossier de pipelines pour une autre carte (la carte intégrée choisie à la place de la carte NVIDIA)
    // n'est pas couvert par la mémoire, qui vaut pour le pilote NVIDIA.
    let autre_carte = etat
        .changement
        .as_ref()
        .is_some_and(|changement| changement.raison == RaisonDuChangement::Carte);
    if !autre_carte && let EtatMemoire::Valide(paquet) = &memoire {
        let (date, _) = paquet.date_et_heure();
        return Verdict::permis(
            garde,
            "verif.shaders_chauds",
            &[("pilote", &paquet.pilote_nvidia), ("date", &date)],
        );
    }
    let pipelines = nombre_fr(etat.pipelines);
    let seuil = nombre_fr(etat.seuil);
    let nombres = [("pipelines", pipelines.as_str()), ("seuil", seuil.as_str())];
    if etat.jouer_permis() {
        return Verdict::permis(garde, "verif.shaders", &nombres);
    }
    let cle = match etat.changement.as_ref().map(|changement| changement.raison) {
        Some(RaisonDuChangement::Pilote | RaisonDuChangement::Inconnue) => "refus.shaders_pas_prets_nouveau_pilote",
        Some(RaisonDuChangement::Carte) | None => "refus.shaders_pas_prets",
    };
    let mut aide = texte("aide.shaders_pas_prets");
    if let Some(changement) = &etat.changement {
        aide = format!("{} {aide}", shaders::texte_changement(changement));
    }
    // Une mémoire caduque ou illisible est dite ; l'absence de mémoire, elle, n'apprend rien de plus que le refus.
    if !matches!(memoire, EtatMemoire::Aucune { .. } | EtatMemoire::EmpreinteInconnue) {
        aide = format!("{} {aide}", memoire.texte());
    }
    Verdict::refus(garde, cle, texte_avec(cle, &nombres), Some(aide))
}

fn garde_place(config: &Config, place: &EtatPlace) -> Verdict {
    let garde = Garde::Place;
    let disque = disque_de(&place.chemin);
    let minimum_go = nombre_fr(config.place_libre_minimum_go);
    match place.libre {
        None => Verdict::avertissement(
            garde,
            "avertissement.place_inconnue",
            &[("disque", &disque), ("minimum_go", &minimum_go)],
        ),
        Some(libre) if libre < config.place_libre_minimum_go.saturating_mul(OCTETS_PAR_GO) => Verdict::avertissement(
            garde,
            "avertissement.place_disque",
            &[
                ("libre_go", &go(libre)),
                ("disque", &disque),
                ("minimum_go", &minimum_go),
            ],
        ),
        Some(libre) => Verdict::permis(garde, "verif.place", &[("libre_go", &go(libre)), ("disque", &disque)]),
    }
}

/// Archives indispensables du jeu (larp-amd #1029) : la première qui manque, est vide, illisible ou rangée dans un
/// sous-dossier est refusée, sans confirmation possible ; sans dossier du jeu connu, elles ne sont pas vérifiées et
/// c'est un refus aussi.
fn garde_archives(jeu: &Result<PathBuf, config::Erreur>, archives: Option<&[ArchiveJeu]>) -> Verdict {
    let garde = Garde::ArchivesJeu;
    let Some(archives) = archives else {
        let cle = "refus.archives_jeu_inconnues";
        return Verdict::refus(garde, cle, texte(cle), None);
    };
    let jeu = jeu.as_ref().map(|jeu| affiche(jeu)).unwrap_or_default();
    for archive in archives {
        let fichier = archive.chemin;
        let (cle, message) = match &archive.etat {
            EtatArchive::Presente => continue,
            EtatArchive::Absente { ailleurs: None } => {
                let cle = "refus.archives_jeu";
                (cle, texte_avec(cle, &[("fichier", fichier), ("jeu", &jeu)]))
            }
            EtatArchive::Absente {
                ailleurs: Some(dossier),
            } => {
                let cle = "refus.archives_jeu_ailleurs";
                (
                    cle,
                    texte_avec(cle, &[("fichier", fichier), ("dossier", &affiche(dossier))]),
                )
            }
            EtatArchive::Vide => {
                let cle = "refus.archives_jeu_vide";
                (cle, texte_avec(cle, &[("fichier", fichier), ("jeu", &jeu)]))
            }
            EtatArchive::Illisible(detail) => {
                let cle = "refus.archives_jeu_illisible";
                (cle, texte_avec(cle, &[("fichier", fichier), ("detail", detail)]))
            }
        };
        return Verdict::refus(garde, cle, message, Some(texte("aide.archives_jeu")));
    }
    Verdict::permis(garde, "verif.archives_jeu", &[])
}

/// Refus d'un chemin ([`crate::chemins`]) rendu tel quel, avec son explication.
fn verdict_du_refus(garde: Garde, refus: &Refus) -> Verdict {
    Verdict::refus(garde, refus.cle, refus.message.clone(), refus.texte_aide())
}

/// Nom présent dans la liste, casse ignorée comme le fait Windows.
fn contient_sans_casse(liste: &[&str], nom: &str) -> bool {
    let nom = nom.to_lowercase();
    liste.iter().any(|connu| connu.to_lowercase() == nom)
}

fn erreur_lecture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.lecture",
        &[("chemin", &affiche(chemin)), ("detail", &erreur.to_string())],
    )
}

fn affiche(chemin: &Path) -> String {
    chemin.display().to_string()
}

/// Lettre du disque avec ses deux-points (`C:`), ou le chemin entier s'il ne commence pas par une lettre de disque.
fn disque_de(chemin: &Path) -> String {
    let complet = chemin.to_string_lossy();
    if let [lettre, b':', ..] = complet.as_bytes()
        && lettre.is_ascii_alphabetic()
    {
        return format!("{}:", lettre.to_ascii_uppercase() as char);
    }
    complet.into_owned()
}

/// Octets en Go avec une décimale arrondie vers le bas (« 4,9 », jamais « 5 » pour 4,99), sans « ,0 » final, dans
/// la langue des textes (« 4.9 » en anglais).
fn go(octets: u64) -> String {
    let dixiemes = u128::from(octets) * 10 / u128::from(OCTETS_PAR_GO);
    let entier = u64::try_from(dixiemes / 10).unwrap_or(u64::MAX);
    match dixiemes % 10 {
        0 => crate::nombres::entier(entier),
        decimale => crate::nombres::nombre(&format!("{entier}.{decimale}")),
    }
}

/// Nombre entier mis en forme dans la langue des textes : « 50 000 » ou « 50,000 » (règle 5 de `textes\README.md`).
fn nombre_fr(nombre: u64) -> String {
    crate::nombres::entier(nombre)
}

// ---------------------------------------------------------------------------------------------------------------
// Liste des processus, en lecture seule
// ---------------------------------------------------------------------------------------------------------------

#[cfg(windows)]
mod systeme {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };

    use super::Processus;

    /// Poignée de l'instantané, fermée à la fin.
    struct Instantane(HANDLE);

    impl Drop for Instantane {
        fn drop(&mut self) {
            // SAFETY: poignée ouverte par `processus`, fermée une seule fois ici.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub(super) fn processus() -> Option<Vec<Processus>> {
        // SAFETY: drapeaux constants ; la poignée rendue est fermée par `Instantane`.
        let poignee = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if poignee == INVALID_HANDLE_VALUE || poignee.is_null() {
            return None;
        }
        let instantane = Instantane(poignee);
        let mut entree = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: poignée valide ; `entree` porte sa taille dans `dwSize` et vit pendant l'appel.
        let mut encore = unsafe { Process32FirstW(instantane.0, &mut entree) } != 0;
        if !encore {
            return None;
        }
        let mut liste = Vec::new();
        while encore {
            let nom = &entree.szExeFile;
            let fin = nom.iter().position(|&c| c == 0).unwrap_or(nom.len());
            liste.push(Processus {
                pid: entree.th32ProcessID,
                exe: String::from_utf16_lossy(&nom[..fin]),
            });
            // SAFETY: comme pour Process32FirstW.
            encore = unsafe { Process32NextW(instantane.0, &mut entree) } != 0;
        }
        Some(liste)
    }
}

/// Sous Linux : les processus lus dans `/proc`. Le nom d'exe est celui de la ligne de commande (`argv[0]`, dernier
/// composant après `/` ou `\`) s'il finit par `.exe` : sous Wine ou Proton, la couche apparaît ainsi
/// (`Z:\…\jlvi.exe`, `C:\…\larp.exe`). Sinon, le nom du noyau (`/proc/<pid>/comm`, 15 caractères au plus).
#[cfg(not(windows))]
mod systeme {
    use super::Processus;

    /// Nom d'exe d'après la ligne de commande brute (`argv` séparés par des zéros) et le nom du noyau.
    pub(super) fn nom_de_processus(ligne: &[u8], comm: &str) -> String {
        let premier = ligne.split(|o| *o == 0).next().unwrap_or_default();
        let premier = String::from_utf8_lossy(premier);
        let dernier = premier.rsplit(['/', '\\']).next().unwrap_or_default();
        if dernier.to_ascii_lowercase().ends_with(".exe") {
            dernier.to_owned()
        } else {
            comm.trim().to_owned()
        }
    }

    pub(super) fn processus() -> Option<Vec<Processus>> {
        let mut liste = Vec::new();
        for entree in std::fs::read_dir("/proc").ok()?.flatten() {
            let Some(pid) = entree.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
                continue;
            };
            let comm = std::fs::read_to_string(entree.path().join("comm")).unwrap_or_default();
            let ligne = std::fs::read(entree.path().join("cmdline")).unwrap_or_default();
            let exe = nom_de_processus(&ligne, &comm);
            if !exe.is_empty() {
                liste.push(Processus { pid, exe });
            }
        }
        Some(liste)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn noms_sous_wine_et_natifs() {
            assert_eq!(nom_de_processus(b"Z:\\jeux\\JLVI\\jlvi.exe\0run\0", "jlvi.exe"), "jlvi.exe");
            assert_eq!(nom_de_processus(b"C:\\larp\\LARP.EXE\0", "LARP.EXE"), "LARP.EXE");
            assert_eq!(nom_de_processus(b"/usr/bin/bash\0-c\0", "bash"), "bash");
            assert_eq!(nom_de_processus(b"", "kworker/0:1"), "kworker/0:1");
            let moi = processus().unwrap();
            assert!(moi.iter().any(|p| p.pid == std::process::id()));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chemins::chemin_final_au_mieux;
    use crate::profils::{Famille, Paquet};
    use crate::shaders::{ChangementDeDossier, Disposition, DossierBlobs, Verdict as VerdictShaders};

    /// Contenu du faux exe de la couche.
    const FAUX_EXE: &[u8] = b"MZ faux larp.exe pour les tests de gardes.rs";

    /// Profil de test : tout sous `base` (paquet, jeu, vraies sauvegardes), copie et cache sous `{racine}`.
    fn profil_dans(base: &Path) -> Profil {
        let sous = |nom: &str| base.join(nom).to_string_lossy().into_owned();
        let empreinte = Empreinte::des_octets(FAUX_EXE);
        Profil {
            nom: "G7".to_owned(),
            libelle: "G7 keep (essai)".to_owned(),
            origine: None,
            paquet: Paquet {
                dossier: sous("paquet"),
                exe: r"bin\larp.exe".to_owned(),
                famille: Famille::Larp,
                sha256_debut: empreinte.abregee(),
                sha256: Some(empreinte.complete()),
                options_connues: None,
                dll_attendues: Some(vec!["msvcp140.dll".to_owned()]),
            },
            jeu: Some(sous("jeu")),
            donnees: r"{racine}\donnees\{nom}".to_owned(),
            source_des_sauvegardes: sous("vraies"),
            dossiers_proteges: None,
            cache: r"{racine}\cache\{nom}".to_owned(),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: Some(3),
            prefixe_journal: None,
            variables: vec![
                ("LARP_CACHE_DIR".to_owned(), "{cache}".to_owned()),
                ("LARP_DATA_DIR".to_owned(), "{donnees}".to_owned()),
            ],
            arguments: [
                "run",
                r"{jeu}\game_scarlett_master.exe",
                "--execute",
                "--console",
                "series-s",
            ]
            .map(str::to_owned)
            .to_vec(),
            code_tiers: None,
            notes: None,
        }
    }

    fn config_dans(base: &Path) -> Config {
        let mut config = Config::nouvelle(base.join("jlvi"));
        config.drapeau_banc = Some(base.join("banc").join("series-running.flag"));
        config
    }

    fn final_de(chemin: &Path) -> CheminFinal {
        chemin_final_au_mieux(chemin).expect("chemin final au mieux")
    }

    /// État où tout passe, entièrement fabriqué : aucun appel au système.
    fn etat_permis(profil: &Profil, config: &Config) -> EtatPc {
        let racine = config.racine.as_path();
        EtatPc {
            eleve: Some(false),
            processus: Some(vec![proces(4, "System"), proces(812, "explorer.exe")]),
            pid_lanceur: 9000,
            drapeau_banc: Some(EtatDrapeau {
                chemin: config.drapeau_banc.clone().expect("drapeau de test"),
                present: Ok(false),
            }),
            jeu: Ok(PathBuf::from(profil.jeu.clone().expect("jeu de test"))),
            donnees: Ok(final_de(&profil.chemin_donnees(racine))),
            cache: Ok(final_de(&profil.chemin_cache(racine))),
            travail: Ok(final_de(&profil.chemin_travail(racine))),
            empreinte_exe: Ok(Empreinte::des_octets(FAUX_EXE)),
            dll: Ok(vec!["msvcp140.dll".to_owned()]),
            binaires: Ok(2),
            runtime_d3d12: EtatRuntime::NonDemande,
            shaders: Ok(etat_shaders(3, 3, VerdictShaders::Prets)),
            pilote_nvidia: Some("581.57".to_owned()),
            memoire_chauffe: Ok(MemoireChauffe::default()),
            place: EtatPlace {
                chemin: profil.chemin_cache(racine),
                libre: Some(41 * OCTETS_PAR_GO + OCTETS_PAR_GO / 4),
            },
            memoire_video_mo: Some(8 * 1024),
            archives_jeu: Some(archives([EtatArchive::Presente, EtatArchive::Presente])),
        }
    }

    /// Les archives indispensables avec ces états, dans l'ordre de [`ARCHIVES_INDISPENSABLES`].
    fn archives(etats: [EtatArchive; 2]) -> Vec<ArchiveJeu> {
        ARCHIVES_INDISPENSABLES
            .iter()
            .zip(etats)
            .map(|(&chemin, etat)| ArchiveJeu { chemin, etat })
            .collect()
    }

    /// Crée les archives indispensables (non vides) dans un faux dossier du jeu.
    fn ecrire_archives(jeu: &Path) {
        for chemin in ARCHIVES_INDISPENSABLES {
            let fichier = jeu.join(chemin);
            fs::create_dir_all(fichier.parent().expect("dossier")).expect("dossier de l'archive");
            fs::write(&fichier, b"RPF7 fausse archive").expect("archive");
        }
    }

    /// Mémoire où l'exe du faux paquet (au chemin du profil) est chaud pour `pilote`.
    fn memoire_chaude(profil: &Profil, sha: &str, pilote: &str) -> MemoireChauffe {
        let mut memoire = MemoireChauffe::default();
        memoire.noter(chauffe::PaquetChaud {
            sha256: sha.to_owned(),
            exe: exe_du_paquet(profil).display().to_string(),
            pilote_nvidia: pilote.to_owned(),
            date: "2026-12-11 21:04:05".to_owned(),
            profil: profil.nom.clone(),
            journal: "G7-20261211-203502.log".to_owned(),
            verdict: "chaud".to_owned(),
            file_annoncee: 83_521,
            file_faite_apres_s: Some(16.4),
        });
        memoire
    }

    /// Profil, configuration et état permis sur une base fictive (aucun dossier lu).
    fn cas_de_base() -> (Profil, Config, EtatPc) {
        let base = Path::new(r"X:\essai-gardes");
        let profil = profil_dans(base);
        let config = config_dans(base);
        let etat = etat_permis(&profil, &config);
        (profil, config, etat)
    }

    fn etat_shaders(seuil: u64, pipelines: u64, verdict: VerdictShaders) -> EtatShaders {
        EtatShaders {
            seuil,
            pipelines,
            dossier: None,
            changement: None,
            verdict,
        }
    }

    fn proces(pid: u32, exe: &str) -> Processus {
        Processus {
            pid,
            exe: exe.to_owned(),
        }
    }

    /// Vérifie que seule `garde` a le statut `statut`, toutes les autres étant permises, et rend son verdict.
    fn seul_en_defaut(verifications: &Verifications, garde: Garde, statut: Statut) -> Verdict {
        for verdict in &verifications.verdicts {
            if verdict.garde == garde {
                assert_eq!(verdict.statut, statut, "{verdict:?}");
            } else {
                assert_eq!(verdict.statut, Statut::Permis, "autre garde en défaut : {verdict:?}");
            }
        }
        assert_eq!(verifications.jouer_permis(), statut != Statut::Refus);
        verifications.verdict(garde).expect("verdict de la garde").clone()
    }

    // ----- Tout permis -------------------------------------------------------------------------------------------

    #[test]
    fn tout_est_permis() {
        let (profil, config, etat) = cas_de_base();
        let verifications = decider(&profil, &config, &etat);
        let ordre: Vec<Garde> = verifications.verdicts.iter().map(|v| v.garde).collect();
        assert_eq!(ordre, Garde::TOUTES);
        for verdict in &verifications.verdicts {
            assert_eq!(verdict.statut, Statut::Permis, "{verdict:?}");
            assert!(verdict.cle.starts_with("verif."), "{verdict:?}");
            assert!(!verdict.texte.is_empty() && !verdict.texte.contains('{'), "{verdict:?}");
            assert_eq!(verdict.aide, None);
        }
        assert!(verifications.jouer_permis());
        assert!(!verifications.jouer_quand_meme_possible());
        assert_eq!(
            verifications.refus().count() + verifications.avertissements().count(),
            0
        );
        let place = verifications.verdict(Garde::Place).expect("place");
        assert_eq!(place.texte, "41,2\u{a0}Go libres sur X:");
        let shaders = verifications.verdict(Garde::Shaders).expect("shaders");
        assert_eq!(shaders.texte, "shaders prêts\u{a0}: 3 pipelines (seuil 3)");
        let memoire = verifications.verdict(Garde::MemoireVideo).expect("mémoire vidéo");
        assert_eq!(
            memoire.texte,
            "mémoire vidéo\u{a0}: 6\u{a0}200\u{a0}Mo visés sur 8\u{a0}192\u{a0}Mo (console Series S)"
        );
    }

    // ----- Archives indispensables du jeu (larp-amd #1029) -------------------------------------------------------

    #[test]
    fn douze_gardes_la_derniere_pour_les_archives_du_jeu() {
        assert_eq!(Garde::TOUTES.len(), 12);
        assert_eq!(Garde::TOUTES[11], Garde::ArchivesJeu);
        // Son refus ne se passe jamais par une confirmation.
        assert_eq!(Garde::ArchivesJeu.confirmation(), None);
        let (profil, config, etat) = cas_de_base();
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::ArchivesJeu, Statut::Permis);
        assert_eq!(verdict.cle, "verif.archives_jeu");
    }

    #[test]
    fn archive_absente_vide_ailleurs_ou_illisible_refusee() {
        let jeu = r"X:\essai-gardes\jeu";
        let ailleurs = PathBuf::from(r"X:\essai-gardes\jeu\Content");
        let cas = [
            (
                [EtatArchive::Absente { ailleurs: None }, EtatArchive::Presente],
                "refus.archives_jeu",
                texte_avec("refus.archives_jeu", &[("fichier", "appdata0.rpf"), ("jeu", jeu)]),
            ),
            (
                [EtatArchive::Vide, EtatArchive::Presente],
                "refus.archives_jeu_vide",
                texte_avec("refus.archives_jeu_vide", &[("fichier", "appdata0.rpf"), ("jeu", jeu)]),
            ),
            (
                [
                    EtatArchive::Absente {
                        ailleurs: Some(ailleurs.clone()),
                    },
                    EtatArchive::Presente,
                ],
                "refus.archives_jeu_ailleurs",
                texte_avec(
                    "refus.archives_jeu_ailleurs",
                    &[
                        ("fichier", "appdata0.rpf"),
                        ("dossier", &ailleurs.display().to_string()),
                    ],
                ),
            ),
            (
                [
                    EtatArchive::Presente,
                    EtatArchive::Illisible("Accès refusé.".to_owned()),
                ],
                "refus.archives_jeu_illisible",
                texte_avec(
                    "refus.archives_jeu_illisible",
                    &[
                        ("fichier", r"data\ttdb\graphics\ttdb_graphics.ttpf"),
                        ("detail", "Accès refusé."),
                    ],
                ),
            ),
        ];
        for (etats, cle, message) in cas {
            let (profil, config, mut etat) = cas_de_base();
            etat.archives_jeu = Some(archives(etats));
            let verifications = decider(&profil, &config, &etat);
            let verdict = seul_en_defaut(&verifications, Garde::ArchivesJeu, Statut::Refus);
            assert_eq!((verdict.cle, &verdict.texte), (cle, &message));
            assert!(verdict.texte.contains("s'arrêterait sans message"), "{}", verdict.texte);
            assert_eq!(verdict.aide, Some(texte("aide.archives_jeu")));
            // Aucune confirmation ne le passe.
            assert!(!verifications.jouer_permis_avec(&[Confirmation::ShadersPasPrets, Confirmation::MemoireVideo]));
        }
        // Dossier du jeu inconnu : les archives ne sont pas vérifiées, et c'est un refus.
        let (profil, config, mut etat) = cas_de_base();
        etat.jeu = Err(config::Erreur::nouvelle("erreur.lecture")
            .avec("chemin", r"X:\essai-gardes\paquet\game-dir.txt")
            .avec("detail", "absent"));
        etat.archives_jeu = None;
        let verifications = decider(&profil, &config, &etat);
        let verdict = verifications.verdict(Garde::ArchivesJeu).expect("verdict");
        assert_eq!(
            (verdict.statut, verdict.cle),
            (Statut::Refus, "refus.archives_jeu_inconnues")
        );
    }

    #[test]
    fn archives_du_jeu_relevees_en_lecture_seule() {
        let dossier = crate::config::essais::DossierTemporaire::nouveau("t1a-archives");
        let jeu = dossier.chemin().join("jeu");
        fs::create_dir_all(&jeu).expect("jeu");
        let contenu = |jeu: &Path| -> Vec<(PathBuf, u64)> {
            let mut vus = Vec::new();
            let mut a_voir = vec![jeu.to_path_buf()];
            while let Some(d) = a_voir.pop() {
                for entree in fs::read_dir(&d).expect("lecture") {
                    let chemin = entree.expect("entrée").path();
                    if chemin.is_dir() {
                        a_voir.push(chemin.clone());
                    }
                    vus.push((chemin.clone(), fs::metadata(&chemin).expect("meta").len()));
                }
            }
            vus.sort();
            vus
        };
        let etats = |jeu: &Path| -> Vec<EtatArchive> {
            let avant = contenu(jeu);
            let releve = archives_du_jeu(jeu);
            assert_eq!(contenu(jeu), avant, "le relevé a changé le dossier du jeu");
            assert_eq!(
                releve.iter().map(|a| a.chemin).collect::<Vec<_>>(),
                ARCHIVES_INDISPENSABLES
            );
            releve.into_iter().map(|a| a.etat).collect()
        };
        let absente = EtatArchive::Absente { ailleurs: None };
        assert_eq!(etats(&jeu), [absente.clone(), absente.clone()]);
        // L'exe du titre posé un niveau trop haut : appdata0.rpf est dans un sous-dossier, qui est nommé.
        let content = jeu.join("Content");
        fs::create_dir_all(&content).expect("Content");
        fs::write(content.join("appdata0.rpf"), b"RPF7").expect("archive");
        assert_eq!(
            etats(&jeu)[0],
            EtatArchive::Absente {
                ailleurs: Some(content.clone())
            }
        );
        fs::write(jeu.join("appdata0.rpf"), b"").expect("archive vide");
        assert_eq!(etats(&jeu)[0], EtatArchive::Vide);
        fs::write(jeu.join("appdata0.rpf"), b"RPF7 archive").expect("archive");
        assert_eq!(etats(&jeu), [EtatArchive::Presente, absente]);
        ecrire_archives(&jeu);
        assert_eq!(etats(&jeu), [EtatArchive::Presente, EtatArchive::Presente]);
    }

    // ----- S2 : élévation ----------------------------------------------------------------------------------------

    #[test]
    fn administrateur_refuse() {
        let (profil, config, mut etat) = cas_de_base();
        etat.eleve = Some(true);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Administrateur, Statut::Refus);
        assert_eq!(verdict.cle, "refus.administrateur");
        assert_eq!(
            verdict.texte,
            "JLVI refuse de tourner en administrateur\u{a0}: ferme-le et relance-le normalement."
        );
        assert_eq!(verdict.aide, Some(texte("aide.administrateur")));
    }

    #[test]
    fn elevation_illisible_refusee() {
        let (profil, config, mut etat) = cas_de_base();
        etat.eleve = None;
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Administrateur, Statut::Refus);
        assert_eq!(verdict.cle, "refus.elevation_inconnue");
    }

    // ----- S9 : processus ----------------------------------------------------------------------------------------

    #[test]
    fn jeu_ouvert_refuse_avec_nom_et_numero() {
        let (profil, config, mut etat) = cas_de_base();
        etat.processus.as_mut().expect("liste").push(proces(4120, "larp.exe"));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::JeuOuvert, Statut::Refus);
        assert_eq!(verdict.cle, "refus.jeu_ouvert");
        assert!(verdict.texte.contains("(larp.exe (4120))"), "{}", verdict.texte);
    }

    #[test]
    fn chaque_motif_interdit_est_reconnu_sans_tenir_compte_de_la_casse() {
        for exe in [
            "larp.exe",
            "LARP-111-nvidia-memfix.exe",
            "LarpCity.exe",
            "vodka.exe",
            "jlvi.exe",
            "jlvi-faux-larp.exe",
            "MiniXS-Launcher.exe",
            "victory.exe",
        ] {
            assert!(processus_interdit(&proces(77, exe), 1), "{exe} devait être interdit");
        }
        for exe in [
            "notepad.exe",
            "xlarp.exe",
            "msedgewebview2.exe",
            "System",
            "explorer.exe",
        ] {
            assert!(!processus_interdit(&proces(77, exe), 1), "{exe} devait passer");
        }
    }

    #[test]
    fn le_lanceur_s_exclut_du_motif_jlvi() {
        let (profil, config, mut etat) = cas_de_base();
        let pid_lanceur = etat.pid_lanceur;
        let liste = etat.processus.as_mut().expect("liste");
        liste.push(proces(1200, "jlvi-launcher.exe"));
        liste.push(proces(1201, "JLVI-Lanceur.EXE"));
        // Le processus du lanceur, même renommé (par exemple l'exe des tests), est exclu par son numéro.
        liste.push(proces(pid_lanceur, "jlvi_core-0123abcd.exe"));
        assert!(decider(&profil, &config, &etat).jouer_permis());
        // Un autre processus du même nom, lui, est refusé.
        etat.processus
            .as_mut()
            .expect("liste")
            .push(proces(1202, "jlvi_core-0123abcd.exe"));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::JeuOuvert, Statut::Refus);
        assert!(
            verdict.texte.contains("(jlvi_core-0123abcd.exe (1202))"),
            "{}",
            verdict.texte
        );
        assert!(!verdict.texte.contains("jlvi-launcher.exe"), "{}", verdict.texte);
    }

    #[test]
    fn liste_des_processus_illisible_refusee() {
        let (profil, config, mut etat) = cas_de_base();
        etat.processus = None;
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::JeuOuvert, Statut::Refus);
        assert_eq!(verdict.cle, "refus.processus_illisibles");
    }

    // ----- S9 : drapeau du banc ----------------------------------------------------------------------------------

    #[test]
    fn drapeau_du_banc_present_refuse() {
        let (profil, config, mut etat) = cas_de_base();
        etat.drapeau_banc.as_mut().expect("drapeau").present = Ok(true);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::SerieDuBanc, Statut::Refus);
        assert_eq!(verdict.cle, "refus.drapeau_banc");
        assert!(
            verdict.texte.contains(r"X:\essai-gardes\banc\series-running.flag"),
            "{}",
            verdict.texte
        );
        assert_eq!(verdict.aide, Some(texte("aide.drapeau_banc")));
    }

    #[test]
    fn drapeau_illisible_refuse_et_sans_drapeau_permis() {
        let (profil, config, mut etat) = cas_de_base();
        etat.drapeau_banc.as_mut().expect("drapeau").present = Err(io::ErrorKind::PermissionDenied.into());
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::SerieDuBanc, Statut::Refus);
        assert_eq!(verdict.cle, "erreur.lecture");
        // Sans drapeau à surveiller (ni réglage ni %USERPROFILE%), rien ne bloque.
        etat.drapeau_banc = None;
        assert!(decider(&profil, &config, &etat).jouer_permis());
    }

    // ----- S9 : place libre --------------------------------------------------------------------------------------

    #[test]
    fn place_sous_le_seuil_avertit_sans_bloquer() {
        let (profil, config, mut etat) = cas_de_base();
        etat.place.libre = Some(5 * OCTETS_PAR_GO - 1);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Place, Statut::Avertissement);
        assert_eq!(verdict.cle, "avertissement.place_disque");
        assert_eq!(
            verdict.texte,
            "Seulement 4,9\u{a0}Go libres sur X:\u{a0}: le cache des shaders a besoin de place (au moins 5\u{a0}Go \
             conseillés)."
        );
        // Juste au seuil : permis.
        etat.place.libre = Some(5 * OCTETS_PAR_GO);
        assert_eq!(decider(&profil, &config, &etat).avertissements().count(), 0);
    }

    #[test]
    fn seuil_de_place_pris_dans_la_configuration() {
        let (profil, mut config, mut etat) = cas_de_base();
        config.place_libre_minimum_go = 20;
        etat.place.libre = Some(12 * OCTETS_PAR_GO);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Place, Statut::Avertissement);
        assert!(verdict.texte.contains("au moins 20\u{a0}Go"), "{}", verdict.texte);
    }

    #[test]
    fn place_inconnue_avertit() {
        let (profil, config, mut etat) = cas_de_base();
        etat.place.libre = None;
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Place, Statut::Avertissement);
        assert_eq!(verdict.cle, "avertissement.place_inconnue");
        assert!(verdict.texte.contains("X:"), "{}", verdict.texte);
    }

    // ----- S10 : empreinte de l'exe ------------------------------------------------------------------------------

    #[test]
    fn empreinte_differente_refusee() {
        let (profil, config, mut etat) = cas_de_base();
        let attendue = Empreinte::des_octets(FAUX_EXE);
        etat.empreinte_exe = Err(ErreurEmpreinte::Differente {
            exe: exe_du_paquet(&profil),
            profil: profil.nom.clone(),
            calculee: Empreinte::des_octets(b"MZ autre"),
            attendue: EmpreinteAttendue::Complete(attendue),
        });
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::EmpreinteExe, Statut::Refus);
        assert_eq!(verdict.cle, "refus.empreinte_exe");
        assert!(verdict.texte.contains(&attendue.abregee()), "{}", verdict.texte);
        assert_eq!(verdict.aide, Some(texte("aide.empreinte_exe")));
    }

    #[test]
    fn exe_absent_et_empreinte_mal_formee_refuses() {
        let (profil, config, mut etat) = cas_de_base();
        etat.empreinte_exe = Err(ErreurEmpreinte::ExeAbsent {
            exe: exe_du_paquet(&profil),
        });
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::EmpreinteExe, Statut::Refus);
        assert_eq!(verdict.cle, "refus.exe_absent");
        etat.empreinte_exe = Err(ErreurEmpreinte::MalFormee);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::EmpreinteExe, Statut::Refus);
        assert_eq!(verdict.cle, "refus.profil_invalide");
        assert!(
            verdict.texte.contains("G7") && !verdict.texte.contains('{'),
            "{}",
            verdict.texte
        );
    }

    #[test]
    fn sans_empreinte_complete_un_avertissement_qui_annonce_le_refus_de_jouer() {
        let (mut profil, config, etat) = cas_de_base();
        profil.paquet.sha256 = None;
        let verdict = seul_en_defaut(
            &decider(&profil, &config, &etat),
            Garde::EmpreinteExe,
            Statut::Avertissement,
        );
        assert_eq!(verdict.cle, "avertissement.empreinte_abregee");
        assert!(
            verdict.texte.contains("G7") && verdict.texte.contains("sha256"),
            "{}",
            verdict.texte
        );
    }

    // ----- S5, S10 : exe et DLL du paquet enregistrés ------------------------------------------------------------

    #[test]
    fn binaires_non_enregistres_ou_changes_refuses() {
        let (profil, config, mut etat) = cas_de_base();
        let verdict = decider(&profil, &config, &etat);
        let permis = verdict.verdict(Garde::Binaires).expect("binaires");
        assert_eq!(permis.texte, "exe et DLL du paquet conformes à son enregistrement (2)");
        etat.binaires = Err(ErreurBinaires::NonEnregistre {
            profil: profil.nom.clone(),
        });
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Binaires, Statut::Refus);
        assert_eq!(verdict.cle, "refus.paquet_non_enregistre");
        assert!(
            verdict
                .texte
                .contains("jlvi-launcher.exe enregistrer-paquet --profil G7"),
            "{}",
            verdict.texte
        );
        etat.binaires = Err(ErreurBinaires::Ecarts {
            profil: profil.nom.clone(),
            ecarts: vec![binaires::Ecart {
                chemin: r"bin\streamline\sl.interposer.dll".to_owned(),
                changement: binaires::Changement::Modifie,
            }],
        });
        let verifications = decider(&profil, &config, &etat);
        let verdict = seul_en_defaut(&verifications, Garde::Binaires, Statut::Refus);
        assert_eq!(verdict.cle, "refus.binaires_changes");
        assert!(
            verdict.texte.contains(r"bin\streamline\sl.interposer.dll (modifié)"),
            "{}",
            verdict.texte
        );
        assert!(
            verdict.aide.expect("aide").contains("enregistrer-paquet --profil G7"),
            "aide"
        );
        assert!(!verifications.jouer_quand_meme_possible());
    }

    // ----- S1, S6, S7 : chemins ----------------------------------------------------------------------------------

    #[test]
    fn copie_sur_les_vraies_sauvegardes_refusee() {
        let (profil, config, mut etat) = cas_de_base();
        etat.donnees = Err(Refus {
            cle: "refus.vraies_sauvegardes",
            aide: Some("aide.vraies_sauvegardes"),
            message: texte_avec(
                "refus.vraies_sauvegardes",
                &[("chemin", r"X:\jonction"), ("chemin_final", r"X:\essai-gardes\vraies")],
            ),
        });
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Sauvegardes, Statut::Refus);
        assert_eq!(verdict.cle, "refus.vraies_sauvegardes");
        assert!(verdict.texte.contains(r"X:\essai-gardes\vraies"), "{}", verdict.texte);
        assert_eq!(verdict.aide, Some(texte("aide.vraies_sauvegardes")));
    }

    #[test]
    fn dossier_du_jeu_illisible_refuse() {
        let (profil, config, mut etat) = cas_de_base();
        etat.jeu = Err(config::Erreur::nouvelle("erreur.lecture")
            .avec("chemin", r"X:\essai-gardes\paquet\game-dir.txt")
            .avec("detail", "absent"));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Sauvegardes, Statut::Refus);
        assert_eq!(verdict.cle, "erreur.lecture");
        assert!(verdict.texte.contains("game-dir.txt"), "{}", verdict.texte);
    }

    #[test]
    fn cache_ou_dossier_de_travail_refuse() {
        let (profil, config, mut etat) = cas_de_base();
        let refus = Refus {
            cle: "refus.dans_dossier_jeu",
            aide: None,
            message: texte_avec(
                "refus.dans_dossier_jeu",
                &[
                    ("chemin", r"X:\essai-gardes\jeu\cache"),
                    ("jeu", r"X:\essai-gardes\jeu"),
                ],
            ),
        };
        etat.cache = Err(refus.clone());
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dossiers, Statut::Refus);
        assert_eq!(verdict.cle, "refus.dans_dossier_jeu");
        etat.cache = Ok(final_de(&profil.chemin_cache(&config.racine)));
        etat.travail = Err(refus);
        seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dossiers, Statut::Refus);
    }

    #[test]
    fn isolement_du_profil_verifie_avec_la_racine_et_les_protections_communes() {
        let (mut profil, mut config, etat) = cas_de_base();
        // Un dossier protégé commun de la configuration recouvre le cache du profil.
        config
            .dossiers_proteges
            .push(PathBuf::from(r"X:\essai-gardes\jlvi\cache"));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dossiers, Statut::Refus);
        assert!(
            verdict.texte.contains(r"X:\essai-gardes\jlvi\cache"),
            "{}",
            verdict.texte
        );
        // Le cache et la copie qui se recouvrent sous la racine.
        config.dossiers_proteges.clear();
        profil.cache = r"{racine}\donnees\{nom}\cache".to_owned();
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dossiers, Statut::Refus);
        assert!(verdict.texte.contains("se recouvrent"), "{}", verdict.texte);
    }

    #[test]
    fn listes_protegees_propres_a_chaque_profil() {
        let base = Path::new(r"X:\essai-gardes");
        let config = config_dans(base);
        let g7 = profil_dans(base);
        let mut vodka = profil_dans(base);
        vodka.nom = "VODKA".to_owned();
        vodka.paquet.dossier = r"X:\essai-gardes\vodka\paquet".to_owned();
        vodka.source_des_sauvegardes = r"X:\essai-gardes\play-g7-data".to_owned();
        vodka.dossiers_proteges = Some(vec![r"X:\essai-gardes\vraies".to_owned()]);
        let jeu = base.join("jeu");

        let genre = |liste: &ListeProtegee, genre: GenreProtege| -> Vec<PathBuf> {
            liste
                .dossiers()
                .iter()
                .filter(|d| d.genre == genre)
                .map(|d| d.chemin.clone())
                .collect()
        };
        let pour_g7 = proteges_des_donnees(&g7, &config, Some(&jeu));
        assert_eq!(genre(&pour_g7, GenreProtege::Sauvegardes), [base.join("vraies")]);
        assert_eq!(genre(&pour_g7, GenreProtege::Jeu), std::slice::from_ref(&jeu));
        assert_eq!(genre(&pour_g7, GenreProtege::Paquet), [base.join("paquet")]);
        assert!(!genre(&pour_g7, GenreProtege::AutreLanceur).is_empty());
        let pour_vodka = proteges_des_donnees(&vodka, &config, Some(&jeu));
        assert_eq!(
            genre(&pour_vodka, GenreProtege::Sauvegardes),
            [base.join("play-g7-data"), base.join("vraies")]
        );
        // Le cache et le dossier de travail peuvent être dans le paquet (FORMAT.md) : le paquet n'y est pas protégé.
        assert!(genre(&proteges_du_cache(&g7, &config, Some(&jeu)), GenreProtege::Paquet).is_empty());
        // Les dossiers protégés communs vont dans la liste de chaque profil.
        let mut avec_commun = config.clone();
        avec_commun
            .dossiers_proteges
            .push(PathBuf::from(r"X:\autres\sauvegardes"));
        assert!(
            genre(
                &proteges_des_donnees(&g7, &avec_commun, None),
                GenreProtege::Sauvegardes
            )
            .contains(&PathBuf::from(r"X:\autres\sauvegardes"))
        );
    }

    // ----- S5 : DLL ----------------------------------------------------------------------------------------------

    #[test]
    fn dll_inconnue_refusee() {
        let (profil, config, mut etat) = cas_de_base();
        etat.dll = Ok(["MSVCP140.DLL", "winmm.dll", "extra.dll"].map(str::to_owned).to_vec());
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dll, Statut::Refus);
        assert_eq!(verdict.cle, "refus.dll_inconnue");
        assert_eq!(
            verdict.texte,
            "Refus\u{a0}: DLL inconnue à côté de l'exe du paquet (winmm.dll, extra.dll)."
        );
        assert_eq!(verdict.aide, Some(texte("aide.dll_inconnue")));
    }

    #[test]
    fn sans_liste_relevee_les_dll_detournees_sont_refusees_et_les_autres_signalees() {
        let (mut profil, config, mut etat) = cas_de_base();
        profil.paquet.dll_attendues = None;
        etat.dll = Ok(["msvcp140.dll", "DXGI.dll"].map(str::to_owned).to_vec());
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dll, Statut::Refus);
        assert!(verdict.texte.contains("(DXGI.dll)"), "{}", verdict.texte);
        etat.dll = Ok(vec!["msvcp140.dll".to_owned()]);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dll, Statut::Avertissement);
        assert_eq!(verdict.cle, "avertissement.dll_non_relevees");
        assert!(verdict.texte.contains("msvcp140.dll"), "{}", verdict.texte);
        etat.dll = Ok(Vec::new());
        assert!(decider(&profil, &config, &etat).avertissements().next().is_none());
    }

    #[test]
    fn dossier_de_l_exe_illisible_refuse() {
        let (profil, config, mut etat) = cas_de_base();
        etat.dll = Err(io::ErrorKind::NotFound.into());
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dll, Statut::Refus);
        assert_eq!(verdict.cle, "erreur.lecture");
        assert!(
            verdict.texte.contains(r"X:\essai-gardes\paquet\bin"),
            "{}",
            verdict.texte
        );
    }

    // ----- S5 : runtime D3D12 du paquet (D3D12Core.dll) ----------------------------------------------------------

    const RUNTIME: &str = r"X:\essai-gardes\paquet\bin\D3D12\D3D12Core.dll";

    #[test]
    fn d3d12core_absent_alors_que_l_exe_le_demande_avertit() {
        let (profil, config, mut etat) = cas_de_base();
        etat.runtime_d3d12 = EtatRuntime::Absent(PathBuf::from(RUNTIME));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dll, Statut::Avertissement);
        assert_eq!(verdict.cle, "avertissement.d3d12core_absent");
        assert!(
            verdict.texte.starts_with(&format!(
                "D3D12Core.dll est introuvable ({RUNTIME}), alors que l'exe du paquet le demande"
            )),
            "{}",
            verdict.texte
        );
        assert!(verdict.texte.contains("(0x887E0003)"), "{}", verdict.texte);

        // Présent : permis, et dit.
        etat.runtime_d3d12 = EtatRuntime::Present(PathBuf::from(RUNTIME));
        let verifications = decider(&profil, &config, &etat);
        assert!(verifications.jouer_permis());
        let verdict = verifications.verdict(Garde::Dll).expect("dll");
        assert_eq!(verdict.cle, "verif.dll_d3d12core");
        assert_eq!(verdict.texte, "aucune DLL inconnue · D3D12Core.dll présent");

        // Exe qui prend le runtime de Windows, ou qui ne se lit pas : seulement les DLL.
        for runtime in [EtatRuntime::NonDemande, EtatRuntime::Inconnu] {
            etat.runtime_d3d12 = runtime;
            let verifications = decider(&profil, &config, &etat);
            assert_eq!(verifications.verdict(Garde::Dll).expect("dll").cle, "verif.dll");
        }
    }

    #[test]
    fn une_dll_inconnue_l_emporte_sur_d3d12core_absent() {
        let (mut profil, config, mut etat) = cas_de_base();
        etat.runtime_d3d12 = EtatRuntime::Absent(PathBuf::from(RUNTIME));
        etat.dll = Ok(["msvcp140.dll", "winmm.dll"].map(str::to_owned).to_vec());
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dll, Statut::Refus);
        assert_eq!(verdict.cle, "refus.dll_inconnue");

        // Sans liste relevée, les deux avertissements sont dits ensemble.
        profil.paquet.dll_attendues = None;
        etat.dll = Ok(vec!["extra.dll".to_owned()]);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dll, Statut::Avertissement);
        assert_eq!(verdict.cle, "avertissement.d3d12core_absent");
        assert!(verdict.texte.contains(RUNTIME), "{}", verdict.texte);
        assert!(
            verdict
                .texte
                .ends_with(&texte_avec("avertissement.dll_non_relevees", &[("dll", "extra.dll")]))
        );
    }

    // ----- Mémoire vidéo -----------------------------------------------------------------------------------------

    /// Cartes inventées, en Go ; DXGI en donne la mémoire dédiée, ici `Go × 1 024` Mo.
    const CARTES_GO: [u64; 5] = [4, 6, 8, 12, 16];

    fn arguments(liste: &[&str]) -> Vec<String> {
        liste.iter().map(|argument| (*argument).to_owned()).collect()
    }

    /// `run <jeu> --execute`, puis `suite`.
    fn lancement(suite: &[&str]) -> Vec<String> {
        let mut liste = arguments(&["run", r"{jeu}\game_scarlett_master.exe", "--execute"]);
        liste.extend(arguments(suite));
        liste
    }

    fn cible(mo: u64, origine: OrigineCible) -> CibleMemoire {
        CibleMemoire { mo, origine }
    }

    const SERIES_S: OrigineCible = OrigineCible::ConsoleSeriesS { budget_flux_mo: None };

    #[test]
    fn cible_lue_dans_les_arguments_et_les_variables() {
        let sans = Vec::new();
        // Series X, nommée ou par défaut ; le budget de flux n'y change rien.
        for suite in [
            &["--console", "series-x"][..],
            &[][..],
            &["--console=series-x", "--stream-budget", "2000"][..],
        ] {
            assert_eq!(
                cible_memoire(&lancement(suite), &sans),
                cible(14_500, OrigineCible::ConsoleSeriesX),
                "{suite:?}"
            );
        }
        // Series S : tout son budget de flux, ou ce qu'en laisse --stream-budget.
        assert_eq!(
            cible_memoire(&lancement(&["--console", "series-s"]), &sans),
            cible(6_200, SERIES_S)
        );
        let leger = cible_memoire(&lancement(&["--console", "series-s", "--stream-budget", "3977"]), &sans);
        assert_eq!(leger.mo, 6_200);
        assert_eq!(
            cible_memoire(&lancement(&["--console=series-s", "--stream-budget=2500"]), &sans),
            cible(
                4_723,
                OrigineCible::ConsoleSeriesS {
                    budget_flux_mo: Some(2_500)
                }
            )
        );
        let au_dessus = cible_memoire(&lancement(&["--console", "series-s", "--stream-budget", "8000"]), &sans);
        assert_eq!(au_dessus.mo, 6_200);
        // Après `--`, les arguments vont au jeu : ils ne comptent pas.
        let titre = lancement(&["--console", "series-s", "--", "--card-budget", "20000"]);
        assert_eq!(cible_memoire(&titre, &sans), cible(6_200, SERIES_S));

        // Une cible explicite l'emporte sur la console ; la plus haute des deux si les deux sont là.
        let fpl = vec![("LARP_CARD_TARGET_MB".to_owned(), "14500".to_owned())];
        assert_eq!(
            cible_memoire(&lancement(&["--console", "series-s"]), &fpl),
            cible(14_500, OrigineCible::VariableCibleCarte)
        );
        let budget = lancement(&["--console", "series-x", "--card-budget", "6000"]);
        assert_eq!(
            cible_memoire(&budget, &sans),
            cible(6_000, OrigineCible::OptionBudgetCarte)
        );
        assert_eq!(cible_memoire(&budget, &fpl).origine, OrigineCible::VariableCibleCarte);

        // Ce qui n'est pas un nombre entier positif est ignoré ; le nom de variable, casse ignorée.
        let illisible = vec![("larp_card_target_mb".to_owned(), "beaucoup".to_owned())];
        let zero = lancement(&["--console", "series-s", "--card-budget", "0"]);
        assert_eq!(cible_memoire(&zero, &illisible), cible(6_200, SERIES_S));
        let minuscules = vec![("larp_card_target_mb".to_owned(), "9000".to_owned())];
        assert_eq!(
            cible_memoire(&zero, &minuscules),
            cible(9_000, OrigineCible::VariableCibleCarte)
        );
    }

    #[test]
    fn regle_de_la_memoire_video_sur_des_cartes_inventees() {
        use Statut::{Permis as P, Refus as R};
        let cas = [
            // Le préréglage Series X par défaut du pack Frame Pacing Lab : refusé jusqu'à 16 Go.
            (cible(14_500, OrigineCible::ConsoleSeriesX), [R, R, R, R, R]),
            // Series S avec tout son budget de flux : à partir de 8 Go.
            (cible(6_200, SERIES_S), [R, R, P, P, P]),
            // Series S avec un budget de flux de 2 500 Mo : à partir de 6 Go.
            (
                cible(
                    4_723,
                    OrigineCible::ConsoleSeriesS {
                        budget_flux_mo: Some(2_500),
                    },
                ),
                [R, P, P, P, P],
            ),
            // Cible explicite de 7 000 Mo : au-delà des 85 % d'une carte de 8 Go (6 963 Mo).
            (cible(7_000, OrigineCible::OptionBudgetCarte), [R, R, R, P, P]),
            // Cible explicite de 3 000 Mo : partout.
            (cible(3_000, OrigineCible::VariableCibleCarte), [P, P, P, P, P]),
        ];
        for (cible, attendus) in cas {
            for (go, attendu) in CARTES_GO.into_iter().zip(attendus) {
                let verdict = juger_memoire_video(cible, Some(go * 1024));
                assert_eq!(verdict.statut, attendu, "{go} Go, {cible:?} : {}", verdict.texte);
                assert_eq!(verdict.garde, Garde::MemoireVideo);
                assert!(!verdict.texte.contains('{'), "{}", verdict.texte);
                assert_eq!(verdict.aide.is_some(), attendu == R, "{}", verdict.texte);
            }
        }
        // Une carte de 24 Go laisse passer le préréglage Series X.
        let series_x = juger_memoire_video(cible(14_500, OrigineCible::ConsoleSeriesX), Some(24 * 1024));
        assert_eq!(series_x.statut, P);
        // Juste à 85 % : permis ; un Mo de plus : refus.
        let limite = |mo| juger_memoire_video(cible(mo, OrigineCible::OptionBudgetCarte), Some(8 * 1024)).statut;
        assert_eq!((limite(6_963), limite(6_964)), (P, R));
    }

    #[test]
    fn messages_de_la_garde_de_la_memoire_video() {
        let verdict = juger_memoire_video(cible(14_500, OrigineCible::ConsoleSeriesX), Some(8 * 1024));
        assert_eq!(verdict.cle, "refus.memoire_video");
        assert_eq!(
            verdict.texte,
            "Refus\u{a0}: le profil vise 14\u{a0}500\u{a0}Mo de mémoire vidéo (console Series X), soit 177\u{a0}% des \
             8\u{a0}192\u{a0}Mo de la carte\u{a0}; garde-le sous 6\u{a0}963\u{a0}Mo (85\u{a0}%)."
        );
        let aide = verdict.aide.expect("aide");
        assert!(aide.contains("console Series S et budget de flux 3977"), "{aide}");

        let verdict = juger_memoire_video(cible(6_200, SERIES_S), Some(7_956));
        assert_eq!(verdict.cle, "verif.memoire_video");
        assert_eq!(
            verdict.texte,
            "mémoire vidéo\u{a0}: 6\u{a0}200\u{a0}Mo visés sur 7\u{a0}956\u{a0}Mo (console Series S)"
        );

        // Mémoire vidéo inconnue, ou nulle : un avertissement, jamais de refus.
        for inconnue in [None, Some(0)] {
            let verdict = juger_memoire_video(cible(14_500, OrigineCible::ConsoleSeriesX), inconnue);
            assert_eq!(verdict.statut, Statut::Avertissement);
            assert_eq!(verdict.cle, "avertissement.memoire_video_inconnue");
            assert_eq!(
                verdict.texte,
                "Mémoire vidéo de la carte inconnue\u{a0}: la cible de 14\u{a0}500\u{a0}Mo (console Series X) n'est \
                 pas comparée. Sur une carte de 8\u{a0}Go, garde la console Series S et le budget de flux 3977."
            );
        }

        let origines = [
            (OrigineCible::OptionBudgetCarte, "option --card-budget"),
            (OrigineCible::VariableCibleCarte, "variable LARP_CARD_TARGET_MB"),
            (OrigineCible::ConsoleSeriesX, "console Series X"),
            (SERIES_S, "console Series S"),
            (
                OrigineCible::ConsoleSeriesS {
                    budget_flux_mo: Some(2_500),
                },
                "console Series S, budget de flux 2500",
            ),
        ];
        for (origine, attendu) in origines {
            assert_eq!(origine.texte(), attendu);
        }
    }

    /// Le profil de base passé en Series X : le préréglage par défaut du pack Frame Pacing Lab.
    fn en_series_x(profil: &mut Profil) {
        let rang = profil
            .arguments
            .iter()
            .position(|a| a == "series-s")
            .expect("--console series-s");
        profil.arguments[rang] = "series-x".to_owned();
    }

    #[test]
    fn series_x_sur_une_carte_de_8_go_refuse_sauf_confirmation() {
        let (mut profil, config, etat) = cas_de_base();
        en_series_x(&mut profil);
        let verifications = decider(&profil, &config, &etat);
        let verdict = seul_en_defaut(&verifications, Garde::MemoireVideo, Statut::Refus);
        assert_eq!(verdict.cle, "refus.memoire_video");
        // Seule sa propre confirmation le passe ; l'interface ne propose pas « Jouer quand même ».
        assert!(verifications.jouer_permis_avec(&[Confirmation::MemoireVideo]));
        assert!(!verifications.jouer_permis_avec(&[Confirmation::ShadersPasPrets]));
        assert!(!verifications.jouer_quand_meme_possible());
        // Une cible explicite qui tient dans la carte : permis.
        profil
            .variables
            .push(("LARP_CARD_TARGET_MB".to_owned(), "6000".to_owned()));
        assert!(decider(&profil, &config, &etat).jouer_permis());
    }

    #[test]
    fn memoire_video_inconnue_avertit_sans_refuser() {
        let (mut profil, config, mut etat) = cas_de_base();
        en_series_x(&mut profil);
        etat.memoire_video_mo = None;
        let verdict = seul_en_defaut(
            &decider(&profil, &config, &etat),
            Garde::MemoireVideo,
            Statut::Avertissement,
        );
        assert_eq!(verdict.cle, "avertissement.memoire_video_inconnue");
    }

    #[test]
    fn chaque_confirmation_ne_passe_que_son_refus() {
        let (mut profil, config, mut etat) = cas_de_base();
        en_series_x(&mut profil);
        etat.shaders = Ok(etat_shaders(50_000, 12, VerdictShaders::PasPrets));
        let verifications = decider(&profil, &config, &etat);
        assert_eq!(verifications.refus().count(), 2);
        assert!(!verifications.jouer_quand_meme_possible());
        let deux = [Confirmation::ShadersPasPrets, Confirmation::MemoireVideo];
        assert!(verifications.jouer_permis_avec(&deux));
        for une in deux {
            assert!(!verifications.jouer_permis_avec(&[une]));
        }
        let restants: Vec<Garde> = verifications
            .refus_restants(&[Confirmation::MemoireVideo])
            .map(|verdict| verdict.garde)
            .collect();
        assert_eq!(restants, [Garde::Shaders]);
        // Ce qu'il suffirait de confirmer en plus, selon ce qui est déjà confirmé.
        assert!(!verifications.seule_garde_restante(Garde::Shaders, &[]));
        assert!(verifications.seule_garde_restante(Garde::Shaders, &[Confirmation::MemoireVideo]));
        assert!(!verifications.seule_garde_restante(Garde::MemoireVideo, &[]));
        assert!(verifications.seule_garde_restante(Garde::MemoireVideo, &deux));
        // Un refus sans confirmation bloque toujours.
        etat.eleve = Some(true);
        assert!(!decider(&profil, &config, &etat).jouer_permis_avec(&deux));
        assert_eq!(Garde::Administrateur.confirmation(), None);
    }

    #[test]
    fn memoire_video_de_la_carte_rapide() {
        let carte = |nom: &str, mo: u64, rapide| diagnostic::Adaptateur {
            nom: nom.to_owned(),
            fabricant: 0x10de,
            memoire_dediee: mo << 20,
            pilote: None,
            rapide,
        };
        // Portable à deux cartes : celle que Windows donne aux jeux.
        let deux = [
            carte("Intel(R) UHD Graphics", 128, false),
            carte("NVIDIA GeForce", 7_956, true),
        ];
        assert_eq!(memoire_video_mo(&deux), Some(7_956));
        assert_eq!(memoire_video_mo(&[]), None);
        assert_eq!(memoire_video_mo(&[carte("sans mémoire dédiée", 0, true)]), None);
        assert_eq!(memoire_video_mo(&[carte("aucune carte rapide", 4_096, false)]), None);
    }

    // ----- Shaders -----------------------------------------------------------------------------------------------

    fn dossier_blobs(pilote: &str) -> DossierBlobs {
        let nom = format!("blobs-windows-v1-10de2882-{pilote}-plain");
        DossierBlobs {
            chemin: PathBuf::from(r"X:\essai-gardes\jlvi\cache\G7\pipelines").join(&nom),
            nom,
            disposition: Disposition::CarteEtPilote {
                carte: "10de2882".to_owned(),
                pilote: pilote.to_owned(),
            },
            modifie: None,
        }
    }

    #[test]
    fn shaders_pas_prets_refuses_mais_contournables() {
        let (profil, config, mut etat) = cas_de_base();
        etat.shaders = Ok(etat_shaders(50_000, 12_408, VerdictShaders::PasPrets));
        let verifications = decider(&profil, &config, &etat);
        let verdict = seul_en_defaut(&verifications, Garde::Shaders, Statut::Refus);
        assert_eq!(verdict.cle, "refus.shaders_pas_prets");
        assert_eq!(
            verdict.texte,
            "Shaders non prêts\u{a0}: 12\u{a0}408 pipelines sur 50\u{a0}000."
        );
        assert_eq!(verdict.aide, Some(texte("aide.shaders_pas_prets")));
        assert!(verifications.jouer_quand_meme_possible());
        assert!(verifications.seule_garde_restante(Garde::Shaders, &[]));
        assert!(verifications.jouer_permis_avec(&[Confirmation::ShadersPasPrets]));
        assert!(!verifications.jouer_permis_avec(&[Confirmation::MemoireVideo]));
    }

    #[test]
    fn nouveau_pilote_explique() {
        let (profil, config, mut etat) = cas_de_base();
        let nouveau = dossier_blobs("58180");
        let mut shaders = etat_shaders(50_000, 12, VerdictShaders::PasPrets);
        shaders.dossier = Some(nouveau.clone());
        shaders.changement = Some(ChangementDeDossier {
            ancien: dossier_blobs("58157"),
            nouveau,
            raison: RaisonDuChangement::Pilote,
        });
        etat.shaders = Ok(shaders);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        assert_eq!(verdict.cle, "refus.shaders_pas_prets_nouveau_pilote");
        let aide = verdict.aide.expect("aide");
        assert!(aide.starts_with("Nouveau pilote détecté"), "{aide}");
        assert!(aide.ends_with(&texte("aide.shaders_pas_prets")), "{aide}");
    }

    #[test]
    fn aucun_cache_ou_cache_illisible_refuse_et_controle_desactive_permis() {
        let (profil, config, mut etat) = cas_de_base();
        etat.shaders = Ok(etat_shaders(3, 0, VerdictShaders::AucunCache));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        assert_eq!(verdict.cle, "refus.shaders_pas_prets");
        etat.shaders = Err(io::ErrorKind::PermissionDenied.into());
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        assert_eq!(verdict.cle, "erreur.lecture");
        etat.shaders = Ok(etat_shaders(0, 0, VerdictShaders::ControleDesactive));
        let verifications = decider(&profil, &config, &etat);
        assert!(verifications.jouer_permis());
        let verdict = verifications.verdict(Garde::Shaders).expect("shaders");
        assert_eq!(verdict.cle, "verif.shaders_sans_controle");
    }

    #[test]
    fn paquet_memorise_chaud_pour_ce_pilote_passe_la_garde() {
        let (profil, config, mut etat) = cas_de_base();
        let sha = Empreinte::des_octets(FAUX_EXE).complete();
        etat.shaders = Ok(etat_shaders(50_000, 12_408, VerdictShaders::PasPrets));
        etat.memoire_chauffe = Ok(memoire_chaude(&profil, &sha, "581.57"));
        let verifications = decider(&profil, &config, &etat);
        assert!(verifications.jouer_permis());
        let verdict = verifications.verdict(Garde::Shaders).expect("shaders");
        assert_eq!(verdict.cle, "verif.shaders_chauds");
        assert_eq!(
            verdict.texte,
            "shaders chauds\u{a0}: paquet mémorisé chaud pour le pilote 581.57 (partie du 11/12/2026)"
        );
        assert!(chauffe_memorisee(&profil, &etat).est_valide());
        // Même sans aucun cache de pipelines (cache vidé) : le démarrage n'aura rien à refaire.
        etat.shaders = Ok(etat_shaders(50_000, 0, VerdictShaders::AucunCache));
        assert!(decider(&profil, &config, &etat).jouer_permis());
        // Un cache illisible reste refusé.
        etat.shaders = Err(io::ErrorKind::PermissionDenied.into());
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        assert_eq!(verdict.cle, "erreur.lecture");
        // Le contrôle désactivé reste dit comme tel.
        etat.shaders = Ok(etat_shaders(0, 0, VerdictShaders::ControleDesactive));
        let verifications = decider(&profil, &config, &etat);
        assert_eq!(
            verifications.verdict(Garde::Shaders).expect("shaders").cle,
            "verif.shaders_sans_controle"
        );
    }

    #[test]
    fn paquet_memorise_chaud_ne_passe_pas_une_nouvelle_carte() {
        let (profil, config, mut etat) = cas_de_base();
        let sha = Empreinte::des_octets(FAUX_EXE).complete();
        let mut shaders = etat_shaders(50_000, 12, VerdictShaders::PasPrets);
        shaders.changement = Some(ChangementDeDossier {
            ancien: dossier_blobs("58157"),
            nouveau: dossier_blobs("58157"),
            raison: RaisonDuChangement::Carte,
        });
        etat.shaders = Ok(shaders);
        etat.memoire_chauffe = Ok(memoire_chaude(&profil, &sha, "581.57"));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        assert_eq!(verdict.cle, "refus.shaders_pas_prets");
        let aide = verdict.aide.expect("aide");
        assert!(
            aide.starts_with("Paquet mémorisé chaud pour le pilote 581.57"),
            "{aide}"
        );
        assert!(aide.contains("Nouvelle carte graphique détectée"), "{aide}");
        // Un nouveau dossier pour un nouveau pilote, lui, est couvert par une mémoire faite avec ce pilote.
        if let Ok(shaders) = etat.shaders.as_mut()
            && let Some(changement) = shaders.changement.as_mut()
        {
            changement.raison = RaisonDuChangement::Pilote;
        }
        assert!(decider(&profil, &config, &etat).jouer_permis());
    }

    #[test]
    fn memoire_caduque_si_le_pilote_ou_l_exe_change() {
        let (profil, config, mut etat) = cas_de_base();
        let sha = Empreinte::des_octets(FAUX_EXE).complete();
        etat.shaders = Ok(etat_shaders(50_000, 12_408, VerdictShaders::PasPrets));

        // Nouveau pilote : refus, et l'aide dit pourquoi la mémoire ne vaut plus.
        etat.memoire_chauffe = Ok(memoire_chaude(&profil, &sha, "572.16"));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        assert_eq!(verdict.cle, "refus.shaders_pas_prets");
        let aide = verdict.aide.expect("aide");
        assert!(
            aide.starts_with("Chauffe mémorisée pour le pilote 572.16, mais le pilote est maintenant 581.57"),
            "{aide}"
        );
        assert!(aide.ends_with(&texte("aide.shaders_pas_prets")), "{aide}");

        // Pilote illisible : la mémoire ne sert pas.
        etat.memoire_chauffe = Ok(memoire_chaude(&profil, &sha, "581.57"));
        etat.pilote_nvidia = None;
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        assert!(verdict.aide.expect("aide").contains("ne se lit pas"));
        etat.pilote_nvidia = Some("581.57".to_owned());

        // Autre exe au même chemin (nouvelle version du paquet enregistrée) : la mémoire est caduque.
        etat.memoire_chauffe = Ok(memoire_chaude(&profil, &"ab".repeat(32), "581.57"));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        let aide = verdict.aide.expect("aide");
        assert!(aide.contains("pour un autre exe (SHA-256 abababababababab)"), "{aide}");

        // Assez de pipelines : la garde passe par le comptage, mémoire caduque ou non.
        etat.shaders = Ok(etat_shaders(3, 3, VerdictShaders::Prets));
        let verifications = decider(&profil, &config, &etat);
        assert_eq!(
            verifications.verdict(Garde::Shaders).expect("shaders").cle,
            "verif.shaders"
        );

        // Mémoire illisible : ignorée, et dite sous le refus.
        etat.shaders = Ok(etat_shaders(50_000, 12_408, VerdictShaders::PasPrets));
        etat.memoire_chauffe = Err(config::Erreur::nouvelle("erreur.bom").avec("fichier", "shaders-chauds.json"));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Shaders, Statut::Refus);
        assert!(
            verdict
                .aide
                .expect("aide")
                .starts_with("Mémoire de la chauffe ignorée\u{a0}: shaders-chauds.json commence par un BOM")
        );
    }

    #[test]
    fn plusieurs_refus_ne_sont_pas_contournables() {
        let (profil, config, mut etat) = cas_de_base();
        etat.shaders = Ok(etat_shaders(3, 1, VerdictShaders::PasPrets));
        etat.eleve = Some(true);
        let verifications = decider(&profil, &config, &etat);
        assert_eq!(verifications.refus().count(), 2);
        assert!(!verifications.jouer_quand_meme_possible());
    }

    // ----- Textes ------------------------------------------------------------------------------------------------

    #[test]
    fn mise_en_forme_des_nombres_et_des_disques() {
        assert_eq!(nombre_fr(83_521), "83\u{a0}521");
        assert_eq!(nombre_fr(999), "999");
        assert_eq!(go(0), "0");
        assert_eq!(go(8 * OCTETS_PAR_GO), "8");
        assert_eq!(go(1024 * OCTETS_PAR_GO + OCTETS_PAR_GO / 2), "1\u{a0}024,5");
        assert_eq!(disque_de(Path::new(r"d:\JLVI\cache")), "D:");
        assert_eq!(disque_de(Path::new(r"\\serveur\partage")), r"\\serveur\partage");
        assert_eq!(Statut::Refus.libelle(), "Refus");
    }

    #[test]
    fn toutes_les_cles_citees_existent() {
        let source = include_str!("gardes.rs");
        let mut cles = Vec::new();
        for famille in ["verif.", "refus.", "aide.", "avertissement.", "erreur.", "statut."] {
            let motif = format!("\"{famille}");
            let mut reste = source;
            while let Some(debut) = reste.find(&motif) {
                let apres = &reste[debut + 1..];
                let fin = apres
                    .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.'))
                    .unwrap_or(apres.len());
                if apres[fin..].starts_with('"') && !apres[..fin].ends_with('.') {
                    cles.push(&apres[..fin]);
                }
                reste = &apres[fin..];
            }
        }
        assert!(cles.len() > 30, "trop peu de clés trouvées : {cles:?}");
        for cle in cles {
            assert!(crate::textes::existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    // ----- Relevé réel, sur un faux paquet en dossier temporaire -------------------------------------------------

    #[cfg(windows)]
    use crate::config::essais::DossierTemporaire;

    /// Faux paquet, faux jeu, fausses sauvegardes et racine JLVI sous un dossier temporaire.
    #[cfg(windows)]
    fn faux_banc(nom: &str) -> (DossierTemporaire, Profil, Config) {
        let dossier = DossierTemporaire::nouveau(&format!("t1a-{nom}"));
        let base = dossier.chemin();
        let profil = profil_dans(base);
        let config = config_dans(base);
        let bin = base.join("paquet").join("bin");
        fs::create_dir_all(bin.join("D3D12")).expect("bin");
        fs::write(bin.join("larp.exe"), FAUX_EXE).expect("faux exe");
        fs::write(bin.join("msvcp140.dll"), b"MZ dll").expect("dll");
        fs::create_dir_all(base.join("jeu")).expect("jeu");
        ecrire_archives(&base.join("jeu"));
        fs::create_dir_all(base.join("vraies")).expect("vraies sauvegardes");
        fs::create_dir_all(profil.chemin_donnees(&config.racine)).expect("copie");
        let blobs = profil
            .chemin_cache(&config.racine)
            .join("pipelines")
            .join("blobs-windows-v1-10de2882-58157-plain");
        for sous in ["00", "01", "02"] {
            fs::create_dir_all(blobs.join(sous)).expect("sous-dossier de pipelines");
            fs::write(blobs.join(sous).join(format!("{sous}aa")), b"pipeline").expect("pipeline");
        }
        enregistrer_le_paquet(&profil, &config);
        (dossier, profil, config)
    }

    /// Enregistre le faux paquet, comme `jlvi-launcher.exe enregistrer-paquet`.
    #[cfg(windows)]
    fn enregistrer_le_paquet(profil: &Profil, config: &Config) {
        let paquet = binaires::verrouiller(&binaires::PaquetDuProfil::du_profil(profil, &config.racine));
        binaires::Enregistrement::du_paquet(&profil.nom, &paquet, "2026-12-11 21:04:05".to_owned())
            .expect("paquet lisible")
            .enregistrer(&binaires::fichier_enregistrement(&config.racine, &profil.nom))
            .expect("enregistrement");
    }

    /// Vérifie que seules les `gardes` ont le statut `statut`, toutes les autres étant permises.
    #[cfg(windows)]
    fn seules_en_defaut(verifications: &Verifications, gardes: &[Garde], statut: Statut) {
        for verdict in &verifications.verdicts {
            let attendu = if gardes.contains(&verdict.garde) {
                statut
            } else {
                Statut::Permis
            };
            assert_eq!(verdict.statut, attendu, "{verdict:?}");
        }
    }

    /// Relève l'état réel du faux banc, puis remplace ce qui dépend du PC (élévation, autres processus, place) par
    /// des valeurs fixes : le test ne dépend ni d'un jeu ouvert ni du disque.
    #[cfg(windows)]
    fn relever_le_faux_banc(profil: &Profil, config: &Config) -> EtatPc {
        let mut etat = relever(profil, config, &mut CacheEmpreintes::new());
        assert!(etat.place.libre.is_some(), "place libre illisible : {:?}", etat.place);
        assert!(etat.processus.is_some());
        etat.eleve = Some(false);
        etat.processus = Some(Vec::new());
        etat.place.libre = Some(100 * OCTETS_PAR_GO);
        // La carte graphique du PC de test ne doit rien décider : une carte de 8 Go.
        etat.memoire_video_mo = Some(8 * 1024);
        etat
    }

    #[cfg(windows)]
    #[test]
    fn d3d12core_relu_sur_le_faux_banc() {
        use crate::d3d12::essais::{Dossier, faux_exe};

        let (dossier, mut profil, config) = faux_banc("d3d12");
        let bin = dossier.chemin().join("paquet").join("bin");
        // Un exe qui demande le runtime du paquet, enregistré dans le profil (S10).
        let octets = faux_exe(true, &["D3D12SDKVersion", "D3D12SDKPath"], Dossier::Texte(r".\D3D12\"));
        fs::write(bin.join("larp.exe"), &octets).expect("faux exe");
        let empreinte = Empreinte::des_octets(&octets);
        profil.paquet.sha256_debut = empreinte.abregee();
        profil.paquet.sha256 = Some(empreinte.complete());
        // Paquet mis à jour : enregistré de nouveau (revue de sécurité, point I3).
        enregistrer_le_paquet(&profil, &config);

        // Le dossier D3D12 du faux banc est vide.
        let runtime = bin.join("D3D12").join("D3D12Core.dll");
        let etat = relever_le_faux_banc(&profil, &config);
        assert_eq!(etat.runtime_d3d12, EtatRuntime::Absent(runtime.clone()));
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Dll, Statut::Avertissement);
        assert_eq!(verdict.cle, "avertissement.d3d12core_absent");

        fs::write(&runtime, b"MZ runtime").expect("faux runtime");
        enregistrer_le_paquet(&profil, &config);
        let etat = relever_le_faux_banc(&profil, &config);
        assert_eq!(etat.runtime_d3d12, EtatRuntime::Present(runtime));
        let verifications = decider(&profil, &config, &etat);
        assert!(verifications.jouer_permis());
        assert_eq!(
            verifications.verdict(Garde::Dll).expect("dll").cle,
            "verif.dll_d3d12core"
        );
    }

    #[cfg(windows)]
    #[test]
    fn releve_reel_du_faux_banc_tout_permis_puis_chaque_garde_du_disque() {
        let (dossier, profil, config) = faux_banc("releve");
        let base = dossier.chemin();
        let etat = relever_le_faux_banc(&profil, &config);
        assert_eq!(etat.dll.as_ref().expect("dll"), &["msvcp140.dll".to_owned()]);
        let verifications = decider(&profil, &config, &etat);
        let defauts: Vec<&Verdict> = verifications
            .verdicts
            .iter()
            .filter(|v| v.statut != Statut::Permis)
            .collect();
        assert!(defauts.is_empty(), "{defauts:#?}");

        // S5 : une DLL ajoutée dans le faux paquet provoque un refus, de la liste des DLL et de l'enregistrement.
        let winmm = base.join("paquet").join("bin").join("winmm.dll");
        fs::write(&winmm, b"MZ intrus").expect("winmm");
        let etat = relever_le_faux_banc(&profil, &config);
        let verifications = decider(&profil, &config, &etat);
        seules_en_defaut(&verifications, &[Garde::Dll, Garde::Binaires], Statut::Refus);
        let verdict = verifications.verdict(Garde::Dll).expect("dll");
        assert!(verdict.texte.contains("winmm.dll"), "{}", verdict.texte);
        let verdict = verifications.verdict(Garde::Binaires).expect("binaires");
        assert!(verdict.texte.contains(r"bin\winmm.dll (ajouté)"), "{}", verdict.texte);
        fs::remove_file(&winmm).expect("retrait de winmm.dll");

        // S5 : une DLL d'un sous-dossier remplacée n'est vue que par l'enregistrement.
        let d3d12 = base.join("paquet").join("bin").join("D3D12").join("D3D12Core.dll");
        fs::write(&d3d12, b"MZ d3d12 v1").expect("d3d12");
        enregistrer_le_paquet(&profil, &config);
        fs::write(&d3d12, b"MZ d3d12 v2").expect("d3d12 remplacée");
        let etat = relever_le_faux_banc(&profil, &config);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Binaires, Statut::Refus);
        assert!(
            verdict.texte.contains(r"bin\D3D12\D3D12Core.dll (modifié)"),
            "{}",
            verdict.texte
        );
        fs::remove_file(&d3d12).expect("retrait de d3d12");
        enregistrer_le_paquet(&profil, &config);

        // S9 : faux drapeau du banc.
        let drapeau = config.drapeau_banc.clone().expect("drapeau");
        fs::create_dir_all(drapeau.parent().expect("dossier du drapeau")).expect("dossier du drapeau");
        fs::write(&drapeau, b"").expect("faux drapeau");
        let etat = relever_le_faux_banc(&profil, &config);
        seul_en_defaut(&decider(&profil, &config, &etat), Garde::SerieDuBanc, Statut::Refus);
        fs::remove_file(&drapeau).expect("retrait du faux drapeau");

        // Shaders : un seuil au-dessus du nombre de pipelines.
        let mut exigeant = profil.clone();
        exigeant.pipelines_minimum = Some(4);
        let etat = relever_le_faux_banc(&exigeant, &config);
        seul_en_defaut(&decider(&exigeant, &config, &etat), Garde::Shaders, Statut::Refus);

        // S1 : une copie qui n'existe pas est refusée.
        let copie = profil.chemin_donnees(&config.racine);
        fs::remove_dir(&copie).expect("retrait de la copie vide");
        let etat = relever_le_faux_banc(&profil, &config);
        let verdict = seul_en_defaut(&decider(&profil, &config, &etat), Garde::Sauvegardes, Statut::Refus);
        assert_eq!(verdict.cle, "refus.dossier_absent");
        fs::create_dir_all(&copie).expect("copie");

        // S10 : l'exe du faux paquet modifié d'un octet est refusé (cache d'empreintes neuf : relu en entier), par
        // son empreinte et par l'enregistrement.
        let mut modifie = FAUX_EXE.to_vec();
        modifie[0] ^= 1;
        fs::write(base.join("paquet").join("bin").join("larp.exe"), &modifie).expect("exe modifié");
        let etat = relever_le_faux_banc(&profil, &config);
        let verifications = decider(&profil, &config, &etat);
        seules_en_defaut(&verifications, &[Garde::EmpreinteExe, Garde::Binaires], Statut::Refus);
        assert_eq!(
            verifications.verdict(Garde::EmpreinteExe).expect("exe").cle,
            "refus.empreinte_exe"
        );
    }

    #[cfg(windows)]
    #[test]
    fn la_source_de_vodka_est_la_copie_de_g7_sans_refuser_g7() {
        let dossier = DossierTemporaire::nouveau("t1a-vodka");
        let base = dossier.chemin();
        let config = config_dans(base);
        for nom in [
            "vraies",
            "play-g7-data",
            "play-vodka-data",
            "jeu",
            "paquet",
            r"vodka\paquet",
        ] {
            fs::create_dir_all(base.join(nom)).expect("dossier de test");
        }
        let copie_g7 = base.join("play-g7-data");
        let mut g7 = profil_dans(base);
        g7.donnees = copie_g7.to_string_lossy().into_owned();
        let mut vodka = profil_dans(base);
        vodka.nom = "VODKA".to_owned();
        vodka.paquet.dossier = base.join(r"vodka\paquet").to_string_lossy().into_owned();
        vodka.donnees = base.join("play-vodka-data").to_string_lossy().into_owned();
        vodka.source_des_sauvegardes = g7.donnees.clone();
        vodka.dossiers_proteges = Some(vec![base.join("vraies").to_string_lossy().into_owned()]);
        let jeu = base.join("jeu");

        // Chaque profil passe avec sa propre liste.
        let pour_g7 = proteges_des_donnees(&g7, &config, Some(&jeu));
        assert!(pour_g7.verifier_dossier("G7", &copie_g7).is_ok());
        let pour_vodka = proteges_des_donnees(&vodka, &config, Some(&jeu));
        assert!(
            pour_vodka
                .verifier_dossier("VODKA", &base.join("play-vodka-data"))
                .is_ok()
        );
        // VODKA ne peut pas jouer sur la copie de G7, qui est sa source.
        let refus = pour_vodka
            .verifier_dossier("VODKA", &copie_g7)
            .expect_err("source de VODKA");
        assert_eq!(refus.cle, "refus.vraies_sauvegardes");
        // Une liste commune à tous les profils refuserait G7 : c'est ce que les listes par profil évitent.
        let mut commune = ListeProtegee::nouvelle();
        for protege in g7.proteges().into_iter().chain(vodka.proteges()) {
            commune.ajouter(GenreProtege::Sauvegardes, protege);
        }
        assert!(commune.verifier_dossier("G7", &copie_g7).is_err());

        // De bout en bout : le relevé de chaque profil accepte sa copie.
        let etat = relever(&g7, &config, &mut CacheEmpreintes::new());
        assert!(etat.donnees.is_ok(), "{:?}", etat.donnees);
        let etat = relever(&vodka, &config, &mut CacheEmpreintes::new());
        assert!(etat.donnees.is_ok(), "{:?}", etat.donnees);
    }

    #[cfg(windows)]
    #[test]
    fn dll_du_dossier_lit_le_premier_niveau_seulement() {
        let dossier = DossierTemporaire::nouveau("t1a-dll");
        let base = dossier.chemin();
        fs::write(base.join("b.DLL"), b"MZ").expect("b");
        fs::write(base.join("a.dll"), b"MZ").expect("a");
        fs::write(base.join("notes.txt"), b"texte").expect("notes");
        fs::create_dir_all(base.join("dossier.dll").join("c.dll")).expect("sous-dossier");
        assert_eq!(dll_du_dossier(base).expect("lecture"), ["a.dll", "b.DLL"]);
        assert!(dll_du_dossier(&base.join("absent")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn la_liste_des_processus_contient_le_test_lui_meme() {
        let liste = processus_en_cours().expect("instantané des processus");
        let moi = liste
            .iter()
            .find(|p| p.pid == std::process::id())
            .expect("processus du test");
        assert!(moi.exe.to_lowercase().ends_with(".exe"), "{moi:?}");
        assert!(!processus_interdit(moi, std::process::id()));
    }
}
