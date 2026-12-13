//! Chauffe guidée des shaders (jalon 201) : suivi en direct pendant la partie et mémoire des paquets chauds.
//!
//! Sur ce dump, la préparation des shaders hors partie est impossible : les archives du jeu sont des RPF, sans
//! conteneur de programmes que la couche sache lire sans jouer. La chauffe se fait donc en jouant : au démarrage, la
//! couche met en file les pipelines des parties précédentes et les refait (voir la section chauffe de
//! [`crate::journal`]). Ce module ajoute deux choses à la lecture du journal du jeu :
//!
//! 1. **Le suivi en direct** ([`SuiviEnDirect`]) : pendant la partie, la console dit « Préparation des shaders :
//!    N restants sur M… », puis « Shaders prêts » dès que toute la file est faite. Pour ne pas inonder la console, une
//!    ligne d'avancement n'est dite qu'au moins [`INTERVALLE_AFFICHAGE_S`] secondes après la précédente (le rythme des
//!    comptes du journal), et seulement si le nombre a changé ; les durées viennent des horodatages du journal, si
//!    bien que le même journal donne toujours les mêmes lignes, lu en direct ou d'un coup.
//! 2. **La mémoire de la chauffe** ([`MemoireChauffe`], fichier [`FICHIER_MEMOIRE`] sous la racine de JLVI) : à la
//!    fin d'une partie dont le verdict est chaud, ou dont toute la file a été refaite ([`chauffe_acquise`]), le
//!    paquet, identifié par l'empreinte SHA-256 de son exe, est noté chaud pour la version du pilote NVIDIA de la
//!    partie. La garde des shaders ([`crate::gardes`]) laisse alors jouer ce paquet ; un autre exe ou un autre pilote
//!    rend la mémoire caduque ([`EtatMemoire`]).
//!
//! Format de `shaders-chauds.json` (UTF-8, JSON, écrit de façon atomique par [`crate::config::ecrire_atomique`]) :
//!
//! ```text
//! {
//!   "format": 1,
//!   "paquets": [
//!     {
//!       "sha256": "<64 caractères hexadécimaux minuscules, la clé>",
//!       "exe": "D:\\JLVI\\paquets\\G7\\bin\\larp.exe",
//!       "pilote_nvidia": "581.57",
//!       "date": "2026-12-11 21:04:05",
//!       "profil": "G7",
//!       "journal": "G7-20261211-203502.log",
//!       "verdict": "chaud",
//!       "file_annoncee": 83521,
//!       "file_faite_apres_s": 16.4
//!     }
//!   ]
//! }
//! ```
//!
//! Une entrée par empreinte : une nouvelle partie chaude du même exe remplace la sienne. `verdict` reprend le verdict
//! du démarrage (`chaud`, `froid` ou `inconnu`) : un démarrage froid dont toute la file a été refaite pendant la partie
//! laisse un paquet chaud pour la partie suivante. Un fichier absent est une mémoire vide ; un fichier illisible est
//! ignoré, puis réécrit à la prochaine partie chaude.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::{self, Erreur};
use crate::journal::{self, EtatChauffe, Horodatage, MotifChauffe, SuiviChauffe, VerdictChauffe};
use crate::textes::{texte, texte_avec};

/// Fichier de la mémoire de la chauffe, sous la racine de JLVI.
pub const FICHIER_MEMOIRE: &str = "shaders-chauds.json";

/// Version du format de [`FICHIER_MEMOIRE`].
pub const FORMAT_MEMOIRE: u64 = 1;

/// Secondes de journal au moins entre deux lignes d'avancement de [`SuiviEnDirect`] : le rythme des comptes de la
/// couche.
pub const INTERVALLE_AFFICHAGE_S: f64 = 5.0;

/// Clés de `fr.json` utilisées par ce module (vérifiées par les tests).
pub const CLES_TEXTE: &[&str] = &[
    "shaders.chauffe.direct.en_cours",
    "shaders.chauffe.direct.prets",
    "shaders.chauffe.direct.rien_a_refaire",
    "shaders.memoire.chaud",
    "shaders.memoire.aucune",
    "shaders.memoire.autre_pilote",
    "shaders.memoire.autre_exe",
    "shaders.memoire.pilote_inconnu",
    "shaders.memoire.empreinte_inconnue",
    "shaders.memoire.illisible",
    "shaders.memoire.format_inconnu",
    "erreur.lecture",
    "erreur.ecriture",
    "erreur.json",
    "erreur.bom",
];

// ---------------------------------------------------------------------------------------------------------------
// Suivi en direct
// ---------------------------------------------------------------------------------------------------------------

/// Ce que la console dit de la chauffe pendant la partie, ligne du journal du jeu après ligne du journal.
///
/// Pur : ni fichier, ni horloge du PC. [`SuiviEnDirect::lire`] reçoit chaque ligne complète du journal et rend le
/// texte à afficher, s'il y en a un :
/// - à l'annonce de la file : « Préparation des shaders : M restants sur M… » ;
/// - à chaque compte `(N being made)` lu au moins [`INTERVALLE_AFFICHAGE_S`] secondes (de journal) après la ligne
///   d'avancement précédente, si N a changé : « Préparation des shaders : N restants sur M… » ;
/// - une seule fois, dès que toute la file est faite (premier compte à 0, ou ligne `every queued one is made`) :
///   « Shaders prêts » ; ou, si l'annonce ne met rien en file (`listed=0`), « Shaders prêts : aucun pipeline… ».
///
/// Après « Shaders prêts », plus rien n'est dit. [`SuiviEnDirect::etat`] donne l'état complet, avec le verdict de
/// [`crate::journal::SuiviChauffe`].
#[derive(Clone, Debug, Default)]
pub struct SuiviEnDirect {
    suivi: SuiviChauffe,
    /// Secondes après l'annonce de la dernière ligne d'avancement dite.
    dernier_affiche_s: Option<f64>,
    /// Nombre de la dernière ligne d'avancement dite.
    dernier_en_cours: Option<u32>,
    prets: bool,
}

impl SuiviEnDirect {
    /// Rien de lu.
    pub fn nouveau() -> Self {
        Self::default()
    }

    /// Lit une ligne complète du journal du jeu ; rend le texte à afficher, s'il y en a un.
    pub fn lire(&mut self, ligne: &str) -> Option<String> {
        self.suivi.lire(ligne);
        if self.prets {
            return None;
        }
        let etat = self.suivi.etat();
        let total = etat.file_annoncee?;
        let total_texte = milliers(total);
        if total == 0 {
            self.prets = true;
            return Some(texte("shaders.chauffe.direct.rien_a_refaire"));
        }
        if let Some(apres_s) = file_faite_apres_s(&etat) {
            self.prets = true;
            return Some(texte_avec(
                "shaders.chauffe.direct.prets",
                &[("total", &total_texte), ("duree", &journal::duree_lisible(apres_s))],
            ));
        }
        // Avant le premier compte, toute la file reste à faire.
        let (en_cours, instant_s) = etat.restants.zip(etat.duree_depuis_annonce_s).unwrap_or((total, 0.0));
        if let Some(avant_s) = self.dernier_affiche_s {
            let assez_tard = instant_s - avant_s >= INTERVALLE_AFFICHAGE_S;
            if !assez_tard || self.dernier_en_cours == Some(en_cours) {
                return None;
            }
        }
        self.dernier_affiche_s = Some(instant_s);
        self.dernier_en_cours = Some(en_cours);
        Some(texte_avec(
            "shaders.chauffe.direct.en_cours",
            &[("en_cours", &milliers(en_cours)), ("total", &total_texte)],
        ))
    }

    /// L'état de la chauffe d'après les lignes lues jusqu'ici.
    pub fn etat(&self) -> EtatChauffe {
        self.suivi.etat()
    }
}

/// La partie laisse le paquet chaud : verdict chaud au démarrage, ou toute la file des pipelines à refaire faite
/// pendant la partie (premier compte à 0, ou ligne `every queued one is made`), même après un démarrage froid.
pub fn chauffe_acquise(etat: &EtatChauffe) -> bool {
    etat.file_annoncee.is_some() && (etat.verdict == VerdictChauffe::Chaud || file_faite_apres_s(etat).is_some())
}

// ---------------------------------------------------------------------------------------------------------------
// Mémoire des paquets chauds
// ---------------------------------------------------------------------------------------------------------------

/// Un paquet noté chaud, pour une version du pilote NVIDIA.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaquetChaud {
    /// Empreinte SHA-256 complète de l'exe du paquet, en minuscules : la clé.
    pub sha256: String,
    /// Exe du paquet tel que le profil le désigne : sert à dire « l'exe a changé » quand une autre empreinte le
    /// remplace.
    #[serde(default)]
    pub exe: String,
    /// Version du pilote NVIDIA de la partie, au format de [`crate::diagnostic`] (« 581.57 »).
    pub pilote_nvidia: String,
    /// Date et heure locales de la fin de la partie, `AAAA-MM-JJ HH:MM:SS`.
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub profil: String,
    /// Nom du journal de la partie.
    #[serde(default)]
    pub journal: String,
    /// Verdict du démarrage : `chaud`, `froid` ou `inconnu`.
    #[serde(default)]
    pub verdict: String,
    /// Pipelines à refaire annoncés au démarrage (`listed=`).
    #[serde(default)]
    pub file_annoncee: u32,
    /// Secondes entre l'annonce et la fin de la file, si elle a été vue.
    #[serde(default)]
    pub file_faite_apres_s: Option<f64>,
}

impl PaquetChaud {
    /// L'entrée d'une partie qui finit maintenant (heure locale du PC).
    pub fn de_la_partie(
        sha256: &str,
        exe: &Path,
        pilote_nvidia: &str,
        profil: &str,
        journal: &str,
        etat: &EtatChauffe,
    ) -> Self {
        let verdict = match etat.verdict {
            VerdictChauffe::Chaud => "chaud",
            VerdictChauffe::Froid => "froid",
            VerdictChauffe::Inconnu => "inconnu",
        };
        Self {
            sha256: sha256.to_ascii_lowercase(),
            exe: exe.display().to_string(),
            pilote_nvidia: pilote_nvidia.to_owned(),
            date: Horodatage::maintenant().pour_journal(),
            profil: profil.to_owned(),
            journal: journal.to_owned(),
            verdict: verdict.to_owned(),
            file_annoncee: etat.file_annoncee.unwrap_or(0),
            file_faite_apres_s: match etat.motif {
                MotifChauffe::RienARefaire => Some(0.0),
                _ => file_faite_apres_s(etat),
            },
        }
    }

    /// Date et heure de la partie pour l'affichage : (`JJ/MM/AAAA`, `HH:MM`). Une date d'une autre forme est rendue
    /// telle quelle, sans heure.
    pub fn date_et_heure(&self) -> (String, String) {
        date_et_heure(&self.date)
    }
}

/// Secondes entre l'annonce et la fin de la file : le premier compte à 0 ou la ligne `every queued one is made`, le
/// plus tôt des deux.
fn file_faite_apres_s(etat: &EtatChauffe) -> Option<f64> {
    match (etat.tous_faits_apres_s, etat.fin_annoncee_apres_s) {
        (Some(compte), Some(ligne)) => Some(compte.min(ligne)),
        (compte, ligne) => compte.or(ligne),
    }
}

/// Ce que la mémoire dit du paquet d'un profil.
#[derive(Clone, Debug, PartialEq)]
pub enum EtatMemoire {
    /// Le paquet est chaud pour le pilote actuel : la garde des shaders le laisse jouer.
    Valide(PaquetChaud),
    /// Aucune chauffe mémorisée pour cet exe (empreinte complète donnée).
    Aucune { sha256: String },
    /// Chauffe mémorisée pour cet exe, mais avec un autre pilote (version actuelle donnée) : caduque.
    AutrePilote { memoire: PaquetChaud, pilote: String },
    /// Chauffe mémorisée pour cet exe, mais la version du pilote NVIDIA ne se lit pas : inutilisable.
    PiloteInconnu(PaquetChaud),
    /// Chauffe mémorisée pour le même exe (même chemin) avec une autre empreinte : l'exe a changé, caduque.
    AutreExe(PaquetChaud),
    /// L'empreinte de l'exe ne se lit pas : la mémoire ne peut pas être consultée.
    EmpreinteInconnue,
    /// La mémoire ne se lit pas (texte de l'erreur) : elle est ignorée.
    Illisible(String),
}

impl EtatMemoire {
    /// Le paquet est mémorisé chaud pour le pilote actuel.
    pub fn est_valide(&self) -> bool {
        matches!(self, EtatMemoire::Valide(_))
    }

    /// La phrase française qui dit ce que la mémoire sait du paquet.
    pub fn texte(&self) -> String {
        match self {
            EtatMemoire::Valide(paquet) => {
                let (date, heure) = date_et_heure(&paquet.date);
                texte_avec(
                    "shaders.memoire.chaud",
                    &[
                        ("pilote", &paquet.pilote_nvidia),
                        ("date", &date),
                        ("heure", &heure),
                        ("journal", &paquet.journal),
                    ],
                )
            }
            EtatMemoire::Aucune { sha256 } => texte_avec("shaders.memoire.aucune", &[("sha", &abregee(sha256))]),
            EtatMemoire::AutrePilote { memoire, pilote } => texte_avec(
                "shaders.memoire.autre_pilote",
                &[("pilote_memorise", &memoire.pilote_nvidia), ("pilote", pilote)],
            ),
            EtatMemoire::PiloteInconnu(memoire) => texte_avec(
                "shaders.memoire.pilote_inconnu",
                &[("pilote_memorise", &memoire.pilote_nvidia)],
            ),
            EtatMemoire::AutreExe(memoire) => {
                let (date, _) = date_et_heure(&memoire.date);
                texte_avec(
                    "shaders.memoire.autre_exe",
                    &[("date", &date), ("sha", &abregee(&memoire.sha256))],
                )
            }
            EtatMemoire::EmpreinteInconnue => texte("shaders.memoire.empreinte_inconnue"),
            EtatMemoire::Illisible(detail) => texte_avec("shaders.memoire.illisible", &[("detail", detail)]),
        }
    }
}

/// La mémoire de la chauffe : les paquets notés chauds, une entrée par empreinte d'exe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemoireChauffe {
    pub format: u64,
    #[serde(default)]
    pub paquets: Vec<PaquetChaud>,
}

impl Default for MemoireChauffe {
    fn default() -> Self {
        Self {
            format: FORMAT_MEMOIRE,
            paquets: Vec::new(),
        }
    }
}

impl MemoireChauffe {
    /// Lit la mémoire, en lecture seule. Un fichier absent donne une mémoire vide ; un fichier illisible, en JSON
    /// invalide ou d'un autre format donne une erreur en français.
    pub fn charger(fichier: &Path) -> Result<Self, Erreur> {
        let octets = match fs::read(fichier) {
            Ok(octets) => octets,
            Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(erreur) => return Err(config::erreur_lecture(fichier, &erreur)),
        };
        let affiche = fichier.display().to_string();
        if octets.starts_with(&[0xEF, 0xBB, 0xBF]) {
            return Err(Erreur::nouvelle("erreur.bom").avec("fichier", affiche));
        }
        let memoire: Self = serde_json::from_slice(&octets).map_err(|erreur| {
            Erreur::nouvelle("erreur.json")
                .avec("fichier", affiche.clone())
                .avec("ligne", erreur.line().to_string())
                .avec("detail", erreur.to_string())
        })?;
        if memoire.format != FORMAT_MEMOIRE {
            return Err(Erreur::nouvelle("shaders.memoire.format_inconnu")
                .avec("fichier", affiche)
                .avec("valeur", memoire.format.to_string()));
        }
        Ok(memoire)
    }

    /// Écrit la mémoire de façon atomique (fichier temporaire du même dossier, puis renommage) ; le dossier est créé
    /// s'il manque.
    pub fn enregistrer(&self, fichier: &Path) -> Result<(), Erreur> {
        if let Some(dossier) = fichier.parent().filter(|dossier| !dossier.as_os_str().is_empty()) {
            fs::create_dir_all(dossier).map_err(|erreur| config::erreur_ecriture(dossier, &erreur))?;
        }
        let mut contenu =
            serde_json::to_vec_pretty(self).map_err(|erreur| config::erreur_ecriture(fichier, &erreur))?;
        contenu.push(b'\n');
        config::ecrire_atomique(fichier, &contenu)
    }

    /// Note le paquet chaud : son entrée remplace celle de la même empreinte.
    pub fn noter(&mut self, paquet: PaquetChaud) {
        self.paquets
            .retain(|autre| !autre.sha256.eq_ignore_ascii_case(&paquet.sha256));
        self.paquets.push(paquet);
    }

    /// Ce que la mémoire dit du paquet dont l'exe est `exe`, d'empreinte complète `sha256` (`None` si elle ne se lit
    /// pas), avec la version actuelle du pilote NVIDIA (`None` si elle ne se lit pas).
    pub fn consulter(&self, sha256: Option<&str>, exe: &Path, pilote: Option<&str>) -> EtatMemoire {
        let Some(sha256) = sha256 else {
            return EtatMemoire::EmpreinteInconnue;
        };
        if let Some(paquet) = self
            .paquets
            .iter()
            .find(|paquet| paquet.sha256.eq_ignore_ascii_case(sha256))
        {
            return match pilote {
                None => EtatMemoire::PiloteInconnu(paquet.clone()),
                Some(pilote) if pilote == paquet.pilote_nvidia => EtatMemoire::Valide(paquet.clone()),
                Some(pilote) => EtatMemoire::AutrePilote {
                    memoire: paquet.clone(),
                    pilote: pilote.to_owned(),
                },
            };
        }
        let exe = normaliser(&exe.display().to_string());
        let meme_exe = self
            .paquets
            .iter()
            .filter(|paquet| !paquet.exe.is_empty() && normaliser(&paquet.exe) == exe)
            .max_by(|a, b| a.date.cmp(&b.date));
        match meme_exe {
            Some(paquet) => EtatMemoire::AutreExe(paquet.clone()),
            None => EtatMemoire::Aucune {
                sha256: sha256.to_ascii_lowercase(),
            },
        }
    }
}

/// Chemin en minuscules, `\` pour séparateur, sans séparateur final : comparaison de texte comme Windows.
fn normaliser(chemin: &str) -> String {
    chemin.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Les 16 premiers caractères d'une empreinte (affichage de la règle S10).
fn abregee(sha256: &str) -> String {
    sha256.chars().take(crate::empreintes::LONGUEUR_ABREGEE).collect()
}

/// `AAAA-MM-JJ HH:MM:SS` → (`JJ/MM/AAAA`, `HH:MM`) ; un texte d'une autre forme est rendu tel quel, sans heure.
fn date_et_heure(date: &str) -> (String, String) {
    let o = date.as_bytes();
    let chiffres = |de: usize, a: usize| {
        o.get(de..a)
            .is_some_and(|morceau| morceau.iter().all(u8::is_ascii_digit))
    };
    let forme = o.len() >= 16
        && o[4] == b'-'
        && o[7] == b'-'
        && o[10] == b' '
        && o[13] == b':'
        && chiffres(0, 4)
        && chiffres(5, 7)
        && chiffres(8, 10)
        && chiffres(11, 13)
        && chiffres(14, 16);
    if !forme {
        return (date.to_owned(), String::new());
    }
    (
        format!("{}/{}/{}", &date[8..10], &date[5..7], &date[0..4]),
        date[11..16].to_owned(),
    )
}

/// Entier mis en forme dans la langue des textes : « 83 521 » ou « 83,521 ».
fn milliers(n: u32) -> String {
    crate::nombres::entier(n)
}

#[cfg(test)]
mod tests;
