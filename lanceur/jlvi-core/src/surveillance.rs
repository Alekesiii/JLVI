//! Surveillance du dossier du jeu, du paquet et du dossier de travail (tâche T1D, règle S7).
//!
//! Avant et après chaque partie, JLVI relève trois dossiers, puis compare les deux relevés :
//! - **jeu** : les fichiers du jeu seulement. Ce que l'utilisateur range dans le dossier du jeu
//!   ([`EXCLUSIONS_JEU`] : `opti`, `launcher GTA6`, ses notes `*.md`…) n'est ni lu ni comparé ;
//! - **paquet** : tout le dossier du paquet (premier niveau, `bin\` et le reste) ;
//! - **dossier de travail** de la couche : seuls les fichiers qui y apparaissent sont signalés.
//!
//! Un changement dans le jeu ou le paquet enfreint la règle S7 : l'interface le montre en rouge, même quand le code
//! de sortie vaut 0. Un nouveau fichier dans le dossier de travail est un simple avertissement.
//!
//! **Coût.** Un relevé ne lit que la liste des dossiers : Windows y donne la taille et la date de chaque fichier
//! sans l'ouvrir. Le contenu n'est relu que pour les fichiers clés ([`EMPREINTES_JEU`] : exe et DLL du premier
//! niveau, `MicrosoftGame.config` ; [`EMPREINTES_PAQUET`]), par la fonction d'empreinte fournie (le SHA-256 de
//! `empreintes`, tâche T13). Une empreinte est reprise du relevé de référence tant que la taille et la date du
//! fichier n'ont pas changé : un dossier de jeu de dizaines de Go se relève sans être relu. Passer `None` comme
//! référence force le recalcul (par exemple une fois par jour, comme pour S10).
//!
//! Les liens symboliques et les jonctions sont notés, jamais suivis : le relevé reste dans son dossier. Le module ne
//! fait que lire. Le relevé de référence se garde en JSON ([`Releve::en_json`]) dans la racine JLVI, jamais dans le
//! dossier du jeu ni dans celui d'un paquet.
//!
//! Déroulement d'une partie :
//!
//! ```text
//! let surveillance = Surveillance::avant_partie(cibles, &references, Some(&sha256))?;
//! // … lancement de la couche et attente de la fin du jeu …
//! let constat = surveillance.apres_partie(Some(&sha256))?;
//! for alerte in constat.alertes() { /* en rouge si alerte.rouge */ }
//! ```
//!
//! Test d'acceptation : le faux paquet qui écrit dans le faux jeu (scénario `06-ecriture-dossier-jeu.txt`)
//! déclenche l'alerte, qui nomme le fichier modifié et le fichier ajouté.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::textes;

/// Séparateur des chemins relatifs d'un relevé.
const SEPARATEUR: char = '\\';

/// Nombre de changements nommés dans une alerte ; les suivants sont seulement comptés.
pub const CHANGEMENTS_NOMMES_MAX: usize = 10;

/// Motifs ignorés dans le dossier du jeu : ce qui appartient à l'utilisateur et non au jeu.
///
/// `opti` et `launcher GTA6` viennent de la règle S7. `.claude` et les notes `*.md` (avec leurs copies
/// `*.md.bak…`) sont écrits par les sessions de l'utilisateur pendant qu'il joue. D'autres motifs s'ajoutent avec
/// [`Cible::en_ignorant`].
pub const EXCLUSIONS_JEU: &[&str] = &["opti", "launcher GTA6", ".claude", "*.md", "*.md.bak*"];

/// Fichiers du jeu dont le contenu est relu (S7) : exe et DLL du premier niveau, dont `game_scarlett_master.exe`,
/// et `MicrosoftGame.config`.
pub const EMPREINTES_JEU: &[&str] = &["*.exe", "*.dll", "MicrosoftGame.config"];

/// Fichiers du paquet dont le contenu est relu : exe et DLL du premier niveau et de `bin\`.
pub const EMPREINTES_PAQUET: &[&str] = &["*.exe", "*.dll", "bin\\*.exe", "bin\\*.dll"];

/// Fonction d'empreinte du contenu d'un fichier (le SHA-256 de `empreintes` en production).
pub type FonctionEmpreinte<'a> = &'a dyn Fn(&Path) -> io::Result<String>;

/// Dossier surveillé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Zone {
    /// Dossier du jeu : rien ne doit y être écrit (S7).
    Jeu,
    /// Dossier du paquet : rien ne doit y être écrit (S7).
    Paquet,
    /// Dossier de travail de la couche : les nouveaux fichiers sont signalés.
    Travail,
}

impl Zone {
    /// Indique si un changement dans cette zone enfreint la règle S7 (alerte en rouge).
    pub fn est_protegee(self) -> bool {
        !matches!(self, Zone::Travail)
    }
}

/// Ce qu'il faut relever : une zone, sa racine et ses règles.
///
/// Les motifs sont relatifs à la racine, avec `\` ou `/` entre les noms, sans distinction de casse. `*` remplace
/// une suite de caractères et `?` un caractère, sans jamais franchir un séparateur : `*.md` ne vise que le premier
/// niveau, `bin\*.dll` les DLL de `bin\`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cible {
    pub zone: Zone,
    pub racine: PathBuf,
    /// Fichiers et dossiers ignorés : ni relevés ni parcourus.
    pub exclusions: Vec<String>,
    /// Fichiers dont le contenu est relu par la fonction d'empreinte.
    pub empreintes: Vec<String>,
}

impl Cible {
    /// Dossier du jeu, avec [`EXCLUSIONS_JEU`] et [`EMPREINTES_JEU`].
    pub fn jeu(racine: impl Into<PathBuf>) -> Self {
        Self::nouvelle(Zone::Jeu, racine.into(), EXCLUSIONS_JEU, EMPREINTES_JEU)
    }

    /// Dossier du paquet, sans exclusion, avec [`EMPREINTES_PAQUET`].
    pub fn paquet(racine: impl Into<PathBuf>) -> Self {
        Self::nouvelle(Zone::Paquet, racine.into(), &[], EMPREINTES_PAQUET)
    }

    /// Dossier de travail de la couche, sans exclusion ni empreinte.
    pub fn travail(racine: impl Into<PathBuf>) -> Self {
        Self::nouvelle(Zone::Travail, racine.into(), &[], &[])
    }

    /// Ajoute des motifs ignorés (par exemple d'autres dossiers de l'utilisateur dans le dossier du jeu).
    pub fn en_ignorant<I, S>(mut self, motifs: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.exclusions.extend(motifs.into_iter().map(Into::into));
        self
    }

    fn nouvelle(zone: Zone, racine: PathBuf, exclusions: &[&str], empreintes: &[&str]) -> Self {
        Self {
            zone,
            racine,
            exclusions: exclusions.iter().map(|motif| (*motif).to_owned()).collect(),
            empreintes: empreintes.iter().map(|motif| (*motif).to_owned()).collect(),
        }
    }
}

/// Nature d'une entrée relevée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Genre {
    Fichier,
    Dossier,
    /// Lien symbolique ou jonction : noté, jamais suivi.
    Lien,
}

/// Ce qu'un relevé retient d'un fichier, d'un dossier ou d'un lien.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entree {
    pub genre: Genre,
    /// Taille en octets (0 pour un dossier).
    pub taille: u64,
    /// Date de modification en nanosecondes depuis 1970 (absente pour un dossier : elle change à chaque ajout).
    pub modifie_ns: Option<i64>,
    /// Empreinte du contenu, pour les fichiers clés seulement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empreinte: Option<String>,
}

/// Relevé d'une zone à un instant donné.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Releve {
    pub zone: Zone,
    pub racine: PathBuf,
    /// Faux si la racine n'existait pas : le relevé est alors vide.
    pub present: bool,
    /// Entrées par chemin relatif à la racine (noms séparés par `\`).
    pub entrees: BTreeMap<String, Entree>,
    /// Chemins relatifs qui n'ont pas pu être lus (dossier, métadonnées ou empreinte), triés. Une entrée sous l'un
    /// d'eux n'est jamais déclarée ajoutée ni supprimée.
    pub illisibles: Vec<String>,
    /// Nombre de fichiers dont le contenu a été relu pour ce relevé (non enregistré).
    #[serde(skip)]
    pub empreintes_calculees: usize,
}

impl Releve {
    /// Nombre de fichiers relevés.
    pub fn nombre_fichiers(&self) -> usize {
        self.entrees
            .values()
            .filter(|entree| entree.genre == Genre::Fichier)
            .count()
    }

    /// Taille totale des fichiers relevés, en octets.
    pub fn taille_totale(&self) -> u64 {
        self.entrees.values().map(|entree| entree.taille).sum()
    }

    /// Relevé en JSON, pour le garder comme référence dans la racine JLVI.
    pub fn en_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Relit un relevé de référence gardé en JSON.
    pub fn depuis_json(texte: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(texte)
    }
}

/// Relève une zone sans rien écrire.
///
/// Seules les métadonnées sont lues, sauf pour les fichiers clés de la cible : leur empreinte est reprise de
/// `reference` (même zone et même racine) quand la taille et la date n'ont pas changé, sinon elle est calculée par
/// `empreinte`. Sans fonction d'empreinte, la comparaison repose sur la taille et la date.
///
/// Une racine absente donne un relevé vide marqué `present: false`. Une racine illisible pour une autre raison est
/// une erreur ; un sous-dossier illisible est seulement noté dans [`Releve::illisibles`].
pub fn relever(
    cible: &Cible,
    reference: Option<&Releve>,
    empreinte: Option<FonctionEmpreinte<'_>>,
) -> io::Result<Releve> {
    let mut releve = Releve {
        zone: cible.zone,
        racine: cible.racine.clone(),
        present: true,
        entrees: BTreeMap::new(),
        illisibles: Vec::new(),
        empreintes_calculees: 0,
    };
    let reference =
        reference.filter(|reference| reference.zone == cible.zone && meme_chemin(&reference.racine, &cible.racine));
    let exclusions = normaliser_motifs(&cible.exclusions);
    let empreintes = normaliser_motifs(&cible.empreintes);

    let lecture_racine = match fs::read_dir(&cible.racine) {
        Ok(lecture) => lecture,
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => {
            releve.present = false;
            return Ok(releve);
        }
        Err(erreur) => return Err(erreur),
    };

    // Parcours en profondeur sans récursion : dossiers restant à lire, avec leur chemin relatif.
    let mut a_lire: Vec<(PathBuf, String)> = Vec::new();
    let mut lecture_courante = Some((lecture_racine, String::new()));
    loop {
        let (lecture, prefixe) = match lecture_courante.take() {
            Some(lecture) => lecture,
            None => match a_lire.pop() {
                None => break,
                Some((dossier, relatif)) => match fs::read_dir(&dossier) {
                    Ok(lecture) => (lecture, relatif),
                    Err(_) => {
                        releve.illisibles.push(relatif);
                        continue;
                    }
                },
            },
        };
        for element in lecture {
            let Ok(element) = element else {
                releve.illisibles.push(prefixe.clone());
                continue;
            };
            let nom = element.file_name().to_string_lossy().into_owned();
            let relatif = if prefixe.is_empty() {
                nom
            } else {
                format!("{prefixe}{SEPARATEUR}{nom}")
            };
            let relatif_minuscule = relatif.to_lowercase();
            if exclusions.iter().any(|motif| correspond(motif, &relatif_minuscule)) {
                continue;
            }
            // Sous Windows, le type et les métadonnées viennent de la liste du dossier : aucun fichier n'est ouvert.
            let (Ok(type_fichier), Ok(metadonnees)) = (element.file_type(), element.metadata()) else {
                releve.illisibles.push(relatif);
                continue;
            };
            let genre = if type_fichier.is_symlink() {
                Genre::Lien
            } else if type_fichier.is_dir() {
                Genre::Dossier
            } else {
                Genre::Fichier
            };
            let mut entree = Entree {
                genre,
                taille: if genre == Genre::Dossier { 0 } else { metadonnees.len() },
                modifie_ns: if genre == Genre::Dossier {
                    None
                } else {
                    metadonnees.modified().ok().map(en_nanosecondes)
                },
                empreinte: None,
            };
            match genre {
                Genre::Dossier => a_lire.push((element.path(), relatif.clone())),
                Genre::Fichier if empreintes.iter().any(|motif| correspond(motif, &relatif_minuscule)) => {
                    entree.empreinte = empreinte_reprise(reference, &relatif, &entree);
                    if entree.empreinte.is_none()
                        && let Some(calculer) = empreinte
                    {
                        match calculer(&element.path()) {
                            Ok(valeur) => {
                                entree.empreinte = Some(valeur);
                                releve.empreintes_calculees += 1;
                            }
                            Err(_) => releve.illisibles.push(relatif.clone()),
                        }
                    }
                }
                Genre::Fichier | Genre::Lien => {}
            }
            releve.entrees.insert(relatif, entree);
        }
    }
    releve.illisibles.sort();
    releve.illisibles.dedup();
    Ok(releve)
}

/// Empreinte de la référence, si le fichier a gardé sa taille et sa date.
fn empreinte_reprise(reference: Option<&Releve>, relatif: &str, entree: &Entree) -> Option<String> {
    let ancienne = reference?.entrees.get(relatif)?;
    let inchange = ancienne.genre == Genre::Fichier
        && ancienne.taille == entree.taille
        && entree.modifie_ns.is_some()
        && ancienne.modifie_ns == entree.modifie_ns;
    if inchange { ancienne.empreinte.clone() } else { None }
}

/// Nature d'un changement entre deux relevés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Changement {
    Ajoute,
    Modifie,
    Supprime,
}

/// Un fichier, un dossier ou un lien qui a changé entre deux relevés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    pub zone: Zone,
    /// Chemin relatif à la racine de la zone.
    pub chemin: String,
    pub changement: Changement,
}

/// Compare deux relevés de la même zone et rend les changements, dans l'ordre des chemins.
///
/// Un fichier ou un lien est modifié si sa taille, sa date ou son empreinte (quand les deux relevés en ont une) a
/// changé. La date d'un dossier est ignorée : seuls comptent son apparition et sa disparition. Rien n'est déclaré
/// ajouté ni supprimé sous un chemin illisible dans l'un des deux relevés.
pub fn comparer(avant: &Releve, apres: &Releve) -> Vec<Difference> {
    let illisibles: Vec<String> = avant
        .illisibles
        .iter()
        .chain(&apres.illisibles)
        .map(|chemin| chemin.to_lowercase())
        .collect();
    let incertain = |chemin: &str| {
        let chemin = chemin.to_lowercase();
        illisibles.iter().any(|illisible| {
            illisible.is_empty()
                || chemin == *illisible
                || chemin
                    .strip_prefix(illisible.as_str())
                    .is_some_and(|reste| reste.starts_with(SEPARATEUR))
        })
    };

    let mut differences = Vec::new();
    for (chemin, ancienne) in &avant.entrees {
        let changement = match apres.entrees.get(chemin) {
            Some(nouvelle) if est_modifiee(ancienne, nouvelle) => Changement::Modifie,
            Some(_) => continue,
            None if incertain(chemin) => continue,
            None => Changement::Supprime,
        };
        differences.push(Difference {
            zone: apres.zone,
            chemin: chemin.clone(),
            changement,
        });
    }
    for chemin in apres.entrees.keys() {
        if !avant.entrees.contains_key(chemin) && !incertain(chemin) {
            differences.push(Difference {
                zone: apres.zone,
                chemin: chemin.clone(),
                changement: Changement::Ajoute,
            });
        }
    }
    differences.sort_by(|a, b| a.chemin.cmp(&b.chemin));
    differences
}

fn est_modifiee(avant: &Entree, apres: &Entree) -> bool {
    if avant.genre != apres.genre {
        return true;
    }
    if avant.genre == Genre::Dossier {
        return false;
    }
    let empreinte_changee = matches!((&avant.empreinte, &apres.empreinte), (Some(a), Some(b)) if a != b);
    avant.taille != apres.taille || avant.modifie_ns != apres.modifie_ns || empreinte_changee
}

/// Alerte en français sur une zone, prête à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alerte {
    pub zone: Zone,
    /// Vrai pour le jeu et le paquet (règle S7) : l'interface l'affiche en rouge.
    pub rouge: bool,
    pub texte: String,
}

/// Alertes des changements, une par zone touchée, dans l'ordre jeu, paquet, travail.
///
/// Le jeu et le paquet nomment chaque fichier modifié, ajouté ou supprimé. Le dossier de travail ne signale que les
/// nouveaux fichiers. Au-delà de [`CHANGEMENTS_NOMMES_MAX`] changements, les suivants sont comptés.
pub fn alertes(differences: &[Difference]) -> Vec<Alerte> {
    let mut alertes = Vec::new();
    for zone in [Zone::Jeu, Zone::Paquet, Zone::Travail] {
        let retenues: Vec<&Difference> = differences
            .iter()
            .filter(|difference| difference.zone == zone)
            .filter(|difference| zone.est_protegee() || difference.changement == Changement::Ajoute)
            .collect();
        if retenues.is_empty() {
            continue;
        }
        let mut morceaux: Vec<String> = retenues
            .iter()
            .take(CHANGEMENTS_NOMMES_MAX)
            .map(|difference| libelle(difference))
            .collect();
        if retenues.len() > CHANGEMENTS_NOMMES_MAX {
            let reste = nombre_fr(retenues.len() - CHANGEMENTS_NOMMES_MAX);
            morceaux.push(textes::texte_avec(
                "avertissement.changements_autres",
                &[("nombre", &reste)],
            ));
        }
        let cle = match zone {
            Zone::Jeu => "avertissement.dossier_jeu_change",
            Zone::Paquet => "avertissement.dossier_paquet_change",
            Zone::Travail => "avertissement.dossier_travail_nouveaux",
        };
        alertes.push(Alerte {
            zone,
            rouge: zone.est_protegee(),
            texte: textes::texte_avec(cle, &[("liste", &morceaux.join(", "))]),
        });
    }
    alertes
}

/// « chemin (modifié) » pour le jeu et le paquet ; le chemin seul pour le dossier de travail, dont le texte dit
/// déjà « Nouveaux fichiers ».
fn libelle(difference: &Difference) -> String {
    if !difference.zone.est_protegee() {
        return difference.chemin.clone();
    }
    let cle = match difference.changement {
        Changement::Modifie => "avertissement.changement_modifie",
        Changement::Ajoute => "avertissement.changement_ajoute",
        Changement::Supprime => "avertissement.changement_supprime",
    };
    textes::texte_avec(cle, &[("fichier", &difference.chemin)])
}

/// Surveillance d'une partie : relevés d'avant, gardés jusqu'à la fin du jeu.
#[derive(Debug, Clone)]
pub struct Surveillance {
    cibles: Vec<Cible>,
    avant: Vec<Releve>,
}

impl Surveillance {
    /// Relève chaque cible avant la partie. Les `references` (relevés gardés d'une partie précédente, en JSON par
    /// exemple) évitent de relire les fichiers clés qui n'ont pas changé.
    pub fn avant_partie(
        cibles: Vec<Cible>,
        references: &[Releve],
        empreinte: Option<FonctionEmpreinte<'_>>,
    ) -> io::Result<Self> {
        let avant = cibles
            .iter()
            .map(|cible| {
                let reference = references
                    .iter()
                    .find(|reference| reference.zone == cible.zone && meme_chemin(&reference.racine, &cible.racine));
                relever(cible, reference, empreinte)
            })
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Self { cibles, avant })
    }

    /// Relevés d'avant la partie : ce sont les nouvelles références à garder.
    pub fn releves_avant(&self) -> &[Releve] {
        &self.avant
    }

    /// Relève de nouveau chaque cible après la partie et compare avec l'avant. Seuls les fichiers clés dont la
    /// taille ou la date a changé sont relus.
    pub fn apres_partie(&self, empreinte: Option<FonctionEmpreinte<'_>>) -> io::Result<Constat> {
        let mut releves = Vec::with_capacity(self.cibles.len());
        let mut differences = Vec::new();
        for (cible, avant) in self.cibles.iter().zip(&self.avant) {
            let apres = relever(cible, Some(avant), empreinte)?;
            differences.extend(comparer(avant, &apres));
            releves.push(apres);
        }
        Ok(Constat { releves, differences })
    }
}

/// Résultat de la surveillance d'une partie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constat {
    /// Relevés d'après la partie, dans l'ordre des cibles.
    pub releves: Vec<Releve>,
    /// Tous les changements, zone par zone.
    pub differences: Vec<Difference>,
}

impl Constat {
    /// Vrai si rien n'a changé dans aucune zone.
    pub fn est_intact(&self) -> bool {
        self.differences.is_empty()
    }

    /// Alertes en français, une par zone touchée (voir [`alertes`]).
    pub fn alertes(&self) -> Vec<Alerte> {
        alertes(&self.differences)
    }
}

/// Instant en nanosecondes depuis 1970 (négatif avant).
fn en_nanosecondes(instant: SystemTime) -> i64 {
    match instant.duration_since(UNIX_EPOCH) {
        Ok(duree) => i64::try_from(duree.as_nanos()).unwrap_or(i64::MAX),
        Err(ecart) => i64::try_from(ecart.duration().as_nanos()).map_or(i64::MIN, |nanos| -nanos),
    }
}

/// Deux racines désignent-elles le même dossier ? Comparaison de texte sans distinction de casse ni de séparateur.
fn meme_chemin(a: &Path, b: &Path) -> bool {
    let normaliser = |chemin: &Path| {
        chemin
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    normaliser(a) == normaliser(b)
}

/// Motifs en minuscules, avec `\` pour séparateur et sans séparateur en tête ni en fin.
fn normaliser_motifs(motifs: &[String]) -> Vec<String> {
    motifs
        .iter()
        .map(|motif| motif.replace('/', "\\").trim_matches('\\').to_lowercase())
        .filter(|motif| !motif.is_empty())
        .collect()
}

/// Le chemin relatif correspond-il au motif ? Même nombre de noms, et chaque nom correspond au sien.
fn correspond(motif: &str, chemin: &str) -> bool {
    let mut noms_motif = motif.split(SEPARATEUR);
    let mut noms_chemin = chemin.split(SEPARATEUR);
    loop {
        match (noms_motif.next(), noms_chemin.next()) {
            (None, None) => return true,
            (Some(modele), Some(nom)) if correspond_nom(modele, nom) => {}
            _ => return false,
        }
    }
}

/// Correspondance d'un nom avec `*` et `?` (retour sur la dernière étoile).
fn correspond_nom(modele: &str, nom: &str) -> bool {
    let modele: Vec<char> = modele.chars().collect();
    let nom: Vec<char> = nom.chars().collect();
    let (mut m, mut n) = (0, 0);
    let mut derniere_etoile: Option<(usize, usize)> = None;
    while n < nom.len() {
        if m < modele.len() && modele[m] == '*' {
            derniere_etoile = Some((m + 1, n));
            m += 1;
        } else if m < modele.len() && (modele[m] == '?' || modele[m] == nom[n]) {
            m += 1;
            n += 1;
        } else if let Some((apres_etoile, debut)) = derniere_etoile {
            derniere_etoile = Some((apres_etoile, debut + 1));
            m = apres_etoile;
            n = debut + 1;
        } else {
            return false;
        }
    }
    modele[m..].iter().all(|&caractere| caractere == '*')
}

/// Nombre mis en forme dans la langue des textes (« 2 671 » ou « 2,671 »).
fn nombre_fr(nombre: usize) -> String {
    crate::nombres::entier(nombre)
}

#[cfg(test)]
mod tests {
    //! Tout se passe dans des dossiers temporaires de `%TEMP%` : faux jeu marqué `.jlvi-faux-jeu`, faux paquet et
    //! faux dossier de travail. Aucun test ne lit le vrai dossier du jeu.

    use super::*;

    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use jlvi_faux_larp::scenario::{self, Action};
    use jlvi_faux_larp::{Reglages, rejouer};

    const MARQUEUR_FAUX_JEU: &str = ".jlvi-faux-jeu";
    /// Rejeu accéléré : 06 (51,9 s) dure environ 52 ms.
    const VITESSE: f64 = 1000.0;
    /// Clés de `textes\fr.json` utilisées par ce module.
    const CLES_TEXTES: &[&str] = &[
        "avertissement.dossier_jeu_change",
        "avertissement.dossier_paquet_change",
        "avertissement.dossier_travail_nouveaux",
        "avertissement.changement_modifie",
        "avertissement.changement_ajoute",
        "avertissement.changement_supprime",
        "avertissement.changements_autres",
    ];

    /// Dossier temporaire supprimé à la fin du test.
    struct Temporaire(PathBuf);

    impl Temporaire {
        fn nouveau(nom: &str) -> Self {
            static COMPTEUR: AtomicUsize = AtomicUsize::new(0);
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let numero = COMPTEUR.fetch_add(1, Ordering::Relaxed);
            let chemin = std::env::temp_dir().join(format!(
                "jlvi-surveillance-t-{nom}-{}-{nanos}-{numero}",
                std::process::id()
            ));
            fs::create_dir_all(&chemin).unwrap();
            Self(chemin)
        }
    }

    impl Drop for Temporaire {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Faux jeu marqué, faux paquet et dossier de travail, avec quelques fichiers de chaque sorte.
    struct Bac {
        _temporaire: Temporaire,
        jeu: PathBuf,
        paquet: PathBuf,
        travail: PathBuf,
    }

    fn ecrire(chemin: &Path, contenu: &[u8]) {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, contenu).unwrap();
    }

    fn bac(nom: &str) -> Bac {
        let temporaire = Temporaire::nouveau(nom);
        let jeu = temporaire.0.join("faux-jeu");
        let paquet = temporaire.0.join("faux-paquet");
        let travail = temporaire.0.join("travail");
        ecrire(&jeu.join(MARQUEUR_FAUX_JEU), b"");
        ecrire(&jeu.join("MicrosoftGame.config"), b"<Game/>\r\n");
        ecrire(&jeu.join("game_scarlett_master.exe"), b"MZ faux exe du jeu");
        ecrire(&jeu.join("Bink2Scarlett.dll"), b"MZ fausse DLL");
        ecrire(&jeu.join("levels.rpf"), b"RPF7 faux niveaux");
        ecrire(&jeu.join("pack").join("pack1.rpf"), b"RPF7 faux pack");
        ecrire(&jeu.join("MODIF.md"), b"# notes de l'utilisateur\n");
        ecrire(&jeu.join("opti").join("bench").join("resultats.csv"), b"serie;ips\n");
        ecrire(
            &jeu.join("launcher GTA6").join("jouer.ps1"),
            b"# lanceur de l'utilisateur\n",
        );
        ecrire(&paquet.join("game-dir.txt"), b"X:\\faux-jeu\r\n");
        ecrire(&paquet.join("bin").join("larp.exe"), b"MZ faux larp");
        ecrire(
            &paquet.join("bin").join("shader-replace").join("a.bin"),
            b"remplacement",
        );
        ecrire(&travail.join("ancien.log"), b"partie precedente\n");
        Bac {
            _temporaire: temporaire,
            jeu,
            paquet,
            travail,
        }
    }

    fn cibles(bac: &Bac) -> Vec<Cible> {
        vec![
            Cible::jeu(&bac.jeu),
            Cible::paquet(&bac.paquet),
            Cible::travail(&bac.travail),
        ]
    }

    /// Empreinte de test (FNV-1a sur 64 bits) : le SHA-256 de T13 la remplace en production.
    fn fnv(chemin: &Path) -> io::Result<String> {
        let mut valeur: u64 = 0xcbf2_9ce4_8422_2325;
        for octet in fs::read(chemin)? {
            valeur ^= u64::from(octet);
            valeur = valeur.wrapping_mul(0x0100_0000_01b3);
        }
        Ok(format!("{valeur:016x}"))
    }

    fn scenario_du_depot(nom: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/donnees/scenarios")
            .join(nom)
    }

    /// Rejoue un scénario avec la bibliothèque de `jlvi-faux-larp`, dans le faux jeu, et rend sa sortie d'erreur.
    fn rejouer_scenario(chemin: &Path, jeu: &Path) -> String {
        let scenario = scenario::lire_fichier(chemin).unwrap_or_else(|problemes| panic!("{problemes:?}"));
        let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
        let reglages = Reglages {
            vitesse: VITESSE,
            dossier_jeu: Some(jeu.to_path_buf()),
        };
        rejouer(&scenario, &reglages, &mut sortie, &mut erreur);
        String::from_utf8(erreur).unwrap()
    }

    fn difference(zone: Zone, chemin: &str, changement: Changement) -> Difference {
        Difference {
            zone,
            chemin: chemin.to_owned(),
            changement,
        }
    }

    #[test]
    fn surveillance_textes_presents() {
        for cle in CLES_TEXTES {
            assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn surveillance_scenario_06_nomme_le_fichier_modifie_et_le_fichier_ajoute() {
        let bac = bac("06");
        let empreinte = |chemin: &Path| fnv(chemin);
        let surveillance = Surveillance::avant_partie(cibles(&bac), &[], Some(&empreinte)).unwrap();
        // Exe, DLL et MicrosoftGame.config du jeu, puis larp.exe du paquet.
        assert_eq!(surveillance.releves_avant()[0].empreintes_calculees, 3);
        assert_eq!(surveillance.releves_avant()[1].empreintes_calculees, 1);

        let erreur = rejouer_scenario(&scenario_du_depot("06-ecriture-dossier-jeu.txt"), &bac.jeu);
        assert!(!erreur.contains("écriture refusée"), "{erreur}");
        assert!(bac.jeu.join("jlvi-faux-intrus.dll").is_file());

        let constat = surveillance.apres_partie(Some(&empreinte)).unwrap();
        assert_eq!(
            constat.differences,
            vec![
                difference(Zone::Jeu, "MicrosoftGame.config", Changement::Modifie),
                difference(Zone::Jeu, "jlvi-faux-intrus.dll", Changement::Ajoute),
            ]
        );
        assert!(!constat.est_intact());
        // Seuls les deux fichiers touchés sont relus après la partie.
        assert_eq!(constat.releves[0].empreintes_calculees, 2);
        assert_eq!(constat.releves[1].empreintes_calculees, 0);
        let config = |releve: &Releve| releve.entrees["MicrosoftGame.config"].empreinte.clone();
        assert_ne!(config(&surveillance.releves_avant()[0]), config(&constat.releves[0]));

        let alertes = constat.alertes();
        assert_eq!(alertes.len(), 1, "{alertes:?}");
        assert_eq!(alertes[0].zone, Zone::Jeu);
        assert!(alertes[0].rouge);
        assert_eq!(
            alertes[0].texte,
            "Le dossier du jeu a changé pendant la partie\u{a0}: MicrosoftGame.config (modifié), \
             jlvi-faux-intrus.dll (ajouté)."
        );
    }

    #[test]
    fn surveillance_scenarios_sans_ecriture_ne_declenchent_rien() {
        let mut joues = Vec::new();
        for fichier in fs::read_dir(scenario_du_depot("")).unwrap() {
            let chemin = fichier.unwrap().path();
            if chemin.extension().is_none_or(|extension| extension != "txt") {
                continue;
            }
            let scenario = scenario::lire_fichier(&chemin).unwrap();
            if scenario
                .etapes
                .iter()
                .any(|etape| matches!(etape.action, Action::Ecrire { .. }))
            {
                continue;
            }
            let bac = bac("sans-ecriture");
            let surveillance = Surveillance::avant_partie(cibles(&bac), &[], Some(&fnv)).unwrap();
            rejouer_scenario(&chemin, &bac.jeu);
            let constat = surveillance.apres_partie(Some(&fnv)).unwrap();
            assert!(
                constat.est_intact(),
                "{}\u{a0}: {:?}",
                chemin.display(),
                constat.differences
            );
            assert!(constat.alertes().is_empty());
            joues.push(chemin);
        }
        // 01 à 05 et 07 à 10 n'écrivent rien.
        assert_eq!(joues.len(), 9, "{joues:?}");
    }

    #[test]
    fn surveillance_ignore_l_utilisateur_mais_voit_les_sous_dossiers_du_jeu() {
        let bac = bac("utilisateur");
        let scenario = bac.jeu.parent().unwrap().join("ecritures.txt");
        fs::write(
            &scenario,
            "# titre : écritures dans les dossiers de l'utilisateur et dans un sous-dossier du jeu\n\
             # code attendu : 0\n# durée : 0,0 s\n\
             0\terreur\tdébut\n\
             10\tecrire\topti\\bench\\resultats.csv\n\
             11\tecrire\tlauncher GTA6\\journal.txt\n\
             12\tecrire\tMODIF.md\n\
             13\tecrire\tMODIF.md.bak-20261211\n\
             14\tecrire\tpack\\nouveau.rpf\n\
             20\terreur\tfin\n\
             exit\t0\n",
        )
        .unwrap();

        let surveillance = Surveillance::avant_partie(cibles(&bac), &[], Some(&fnv)).unwrap();
        let erreur = rejouer_scenario(&scenario, &bac.jeu);
        assert!(!erreur.contains("écriture refusée"), "{erreur}");
        let constat = surveillance.apres_partie(Some(&fnv)).unwrap();

        assert_eq!(
            constat.differences,
            vec![difference(Zone::Jeu, "pack\\nouveau.rpf", Changement::Ajoute)]
        );
        let releve_jeu = &constat.releves[0];
        assert!(
            releve_jeu.entrees.keys().all(|chemin| !chemin.starts_with("opti")
                && !chemin.starts_with("launcher")
                && !chemin.contains(".md")),
            "{:?}",
            releve_jeu.entrees.keys()
        );
    }

    #[test]
    fn surveillance_alertes_du_paquet_et_du_dossier_de_travail() {
        let bac = bac("paquet");
        let surveillance = Surveillance::avant_partie(cibles(&bac), &[], Some(&fnv)).unwrap();
        ecrire(&bac.paquet.join("bin").join("winmm.dll"), b"MZ intrus");
        fs::remove_file(bac.paquet.join("bin").join("shader-replace").join("a.bin")).unwrap();
        ecrire(&bac.travail.join("crash.dmp"), b"vidage");
        // Un fichier déjà présent dans le dossier de travail peut changer sans avertissement.
        ecrire(&bac.travail.join("ancien.log"), b"partie precedente\nnouvelle ligne\n");

        let constat = surveillance.apres_partie(Some(&fnv)).unwrap();
        assert_eq!(
            constat.differences,
            vec![
                difference(Zone::Paquet, "bin\\shader-replace\\a.bin", Changement::Supprime),
                difference(Zone::Paquet, "bin\\winmm.dll", Changement::Ajoute),
                difference(Zone::Travail, "ancien.log", Changement::Modifie),
                difference(Zone::Travail, "crash.dmp", Changement::Ajoute),
            ]
        );
        assert_eq!(
            constat.alertes(),
            vec![
                Alerte {
                    zone: Zone::Paquet,
                    rouge: true,
                    texte: "Le dossier du paquet a changé pendant la partie\u{a0}: \
                            bin\\shader-replace\\a.bin (supprimé), bin\\winmm.dll (ajouté)."
                        .to_owned(),
                },
                Alerte {
                    zone: Zone::Travail,
                    rouge: false,
                    texte: "Nouveaux fichiers dans le dossier de travail\u{a0}: crash.dmp.".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn surveillance_releve_d_un_gros_dossier_reste_rapide() {
        let temporaire = Temporaire::nouveau("gros");
        let jeu = temporaire.0.join("faux-jeu");
        let debut = Instant::now();
        for lot in 0..40 {
            let dossier = jeu.join("pack").join(format!("lot-{lot:02}"));
            fs::create_dir_all(&dossier).unwrap();
            for numero in 0..100 {
                fs::File::create(dossier.join(format!("morceau-{numero:03}.rpf"))).unwrap();
            }
        }
        for numero in 0..20 {
            ecrire(
                &jeu.join(format!("bibliotheque-{numero:02}.dll")),
                format!("MZ {numero}").as_bytes(),
            );
        }
        ecrire(&jeu.join("game_scarlett_master.exe"), &vec![0x4d; 1 << 20]);
        // Gros fichier du jeu : sa taille est relevée sans que son contenu soit lu.
        let gros = fs::File::create(jeu.join("levels.rpf")).unwrap();
        gros.set_len(256 << 20).unwrap();
        drop(gros);
        // Dossier de l'utilisateur : jamais parcouru.
        for numero in 0..500 {
            ecrire(&jeu.join("opti").join(format!("mesure-{numero:03}.csv")), b"");
        }
        let preparation = debut.elapsed();

        let compteur = Cell::new(0usize);
        let empreinte = |chemin: &Path| {
            compteur.set(compteur.get() + 1);
            fnv(chemin)
        };
        let cible = Cible::jeu(&jeu);

        let debut = Instant::now();
        let reference = relever(&cible, None, Some(&empreinte)).unwrap();
        let duree_reference = debut.elapsed();
        assert_eq!(compteur.get(), 21, "seuls l'exe et les DLL sont relus");
        assert_eq!(reference.empreintes_calculees, 21);
        assert_eq!(reference.nombre_fichiers(), 4000 + 20 + 2);
        assert_eq!(reference.taille_totale() >> 20, 257);
        assert!(reference.entrees.keys().all(|chemin| !chemin.starts_with("opti")));

        compteur.set(0);
        let debut = Instant::now();
        let releve = relever(&cible, Some(&reference), Some(&empreinte)).unwrap();
        let duree = debut.elapsed();
        assert_eq!(compteur.get(), 0, "avec la référence, aucun fichier n'est relu");
        assert!(comparer(&reference, &releve).is_empty());

        ecrire(&jeu.join("bibliotheque-07.dll"), b"MZ modifiee");
        let apres = relever(&cible, Some(&releve), Some(&empreinte)).unwrap();
        assert_eq!(compteur.get(), 1, "seule la DLL modifiée est relue");
        assert_eq!(
            comparer(&releve, &apres),
            vec![difference(Zone::Jeu, "bibliotheque-07.dll", Changement::Modifie)]
        );

        eprintln!(
            "gros dossier : préparation {preparation:?}, relevé de référence {duree_reference:?}, \
             relevé avec référence {duree:?} ({} entrées)",
            releve.entrees.len()
        );
        // (12/12) Les compteurs ci-dessus sont la vraie garde (aucun fichier relu avec la référence). Le temps ne
        // sert qu'à attraper un relevé pathologique : 3 s et 5 s échouaient quand une douzaine de compilations
        // chargeaient le PC (porte du 12/12, fusion « fonctions »). JLVI_TESTS_CHRONO_STRICT=1 remet les limites serrées.
        let strict = std::env::var("JLVI_TESTS_CHRONO_STRICT").is_ok_and(|v| v == "1");
        let (limite, limite_reference) = if strict { (3, 5) } else { (30, 60) };
        assert!(duree < Duration::from_secs(limite), "relevé trop lent : {duree:?}");
        assert!(
            duree_reference < Duration::from_secs(limite_reference),
            "relevé de référence trop lent : {duree_reference:?}"
        );
    }

    #[test]
    fn surveillance_reference_gardee_en_json() {
        let bac = bac("json");
        let reference = relever(&Cible::jeu(&bac.jeu), None, Some(&fnv)).unwrap();
        assert_eq!(reference.empreintes_calculees, 3);
        let mut relue = Releve::depuis_json(&reference.en_json().unwrap()).unwrap();
        assert_eq!(relue.empreintes_calculees, 0);
        relue.empreintes_calculees = reference.empreintes_calculees;
        assert_eq!(relue, reference);

        let compteur = Cell::new(0usize);
        let empreinte = |chemin: &Path| {
            compteur.set(compteur.get() + 1);
            fnv(chemin)
        };
        let surveillance = Surveillance::avant_partie(cibles(&bac), &[relue], Some(&empreinte)).unwrap();
        // Le jeu reprend ses empreintes ; seul larp.exe du paquet, sans référence, est relu.
        assert_eq!(compteur.get(), 1);
        assert_eq!(surveillance.releves_avant()[0].empreintes_calculees, 0);
    }

    #[test]
    fn surveillance_comparaison_de_releves() {
        let entree = |genre, taille, modifie_ns, empreinte: Option<&str>| Entree {
            genre,
            taille,
            modifie_ns,
            empreinte: empreinte.map(str::to_owned),
        };
        let releve = |entrees: Vec<(&str, Entree)>, illisibles: Vec<&str>| Releve {
            zone: Zone::Jeu,
            racine: PathBuf::from("X:\\faux-jeu"),
            present: true,
            entrees: entrees
                .into_iter()
                .map(|(chemin, entree)| (chemin.to_owned(), entree))
                .collect(),
            illisibles: illisibles.into_iter().map(str::to_owned).collect(),
            empreintes_calculees: 0,
        };
        let avant = releve(
            vec![
                ("a.dll", entree(Genre::Fichier, 10, Some(1), Some("aa"))),
                ("b.dll", entree(Genre::Fichier, 10, Some(1), Some("bb"))),
                ("c.rpf", entree(Genre::Fichier, 10, Some(1), None)),
                ("d", entree(Genre::Dossier, 0, None, None)),
                ("d\\x.rpf", entree(Genre::Fichier, 5, Some(1), None)),
                ("e", entree(Genre::Dossier, 0, None, None)),
                ("e\\y.rpf", entree(Genre::Fichier, 5, Some(1), None)),
                ("f.rpf", entree(Genre::Fichier, 5, Some(1), None)),
                ("g.dll", entree(Genre::Fichier, 10, Some(1), None)),
            ],
            vec![],
        );
        let apres = releve(
            vec![
                // Même taille et même date, empreinte différente : modifié.
                ("a.dll", entree(Genre::Fichier, 10, Some(1), Some("a2"))),
                // Date différente : modifié.
                ("b.dll", entree(Genre::Fichier, 10, Some(2), Some("bb"))),
                ("c.rpf", entree(Genre::Fichier, 10, Some(1), None)),
                ("d", entree(Genre::Dossier, 0, None, None)),
                ("d\\z.rpf", entree(Genre::Fichier, 5, Some(3), None)),
                // `e` illisible après la partie : son contenu n'est pas déclaré supprimé.
                ("e", entree(Genre::Dossier, 0, None, None)),
                // Un fichier devenu dossier : modifié.
                ("f.rpf", entree(Genre::Dossier, 0, None, None)),
                // Empreinte impossible après la partie : seules la taille et la date comptent.
                ("g.dll", entree(Genre::Fichier, 10, Some(1), None)),
            ],
            vec!["e"],
        );
        assert_eq!(
            comparer(&avant, &apres),
            vec![
                difference(Zone::Jeu, "a.dll", Changement::Modifie),
                difference(Zone::Jeu, "b.dll", Changement::Modifie),
                difference(Zone::Jeu, "d\\x.rpf", Changement::Supprime),
                difference(Zone::Jeu, "d\\z.rpf", Changement::Ajoute),
                difference(Zone::Jeu, "f.rpf", Changement::Modifie),
            ]
        );
        assert!(comparer(&avant, &avant).is_empty());
    }

    #[test]
    fn surveillance_racine_absente_puis_creee() {
        let temporaire = Temporaire::nouveau("absente");
        let jeu = temporaire.0.join("faux-jeu");
        let cible = Cible::jeu(&jeu);
        let avant = relever(&cible, None, Some(&fnv)).unwrap();
        assert!(!avant.present);
        assert!(avant.entrees.is_empty());
        ecrire(&jeu.join("intrus.dll"), b"MZ");
        let apres = relever(&cible, Some(&avant), Some(&fnv)).unwrap();
        assert!(apres.present);
        assert_eq!(
            comparer(&avant, &apres),
            vec![difference(Zone::Jeu, "intrus.dll", Changement::Ajoute)]
        );
    }

    #[test]
    fn surveillance_alerte_tronquee_au_dela_de_dix() {
        let differences: Vec<Difference> = (0..13)
            .map(|numero| difference(Zone::Jeu, &format!("intrus-{numero:02}.dll"), Changement::Ajoute))
            .collect();
        let alertes = alertes(&differences);
        assert_eq!(alertes.len(), 1);
        let texte = &alertes[0].texte;
        assert!(
            texte.contains("intrus-09.dll (ajouté), autres changements\u{a0}: 3."),
            "{texte}"
        );
        assert!(!texte.contains("intrus-10.dll"), "{texte}");
        assert_eq!(nombre_fr(2671), "2\u{a0}671");
        assert_eq!(nombre_fr(83_521), "83\u{a0}521");
        assert_eq!(nombre_fr(1_204_000), "1\u{a0}204\u{a0}000");
        assert_eq!(nombre_fr(999), "999");
    }

    #[test]
    fn surveillance_motifs() {
        let motifs = normaliser_motifs(&[
            "opti".to_owned(),
            "launcher GTA6/".to_owned(),
            "*.md".to_owned(),
            "*.md.bak*".to_owned(),
            "bin/*.dll".to_owned(),
            "MicrosoftGame.config".to_owned(),
            "lot-??".to_owned(),
        ]);
        let vise = |chemin: &str| motifs.iter().any(|motif| correspond(motif, &chemin.to_lowercase()));
        assert!(vise("opti"));
        assert!(vise("OPTI"));
        assert!(vise("launcher GTA6"));
        assert!(vise("MODIF.md"));
        assert!(vise("MODIF.md.bak-20261202-avant-s26"));
        assert!(vise("bin\\SDL3.dll"));
        assert!(vise("MicrosoftGame.Config"));
        assert!(vise("lot-07"));
        assert!(!vise("opti2"));
        assert!(!vise("pack\\opti"));
        assert!(!vise("source\\README.md"));
        assert!(!vise("bin\\sous\\a.dll"));
        assert!(!vise("lot-7"));
        assert!(!vise("Bink2Scarlett.dll"));
        assert!(correspond_nom("*a*b", "xaxxb"));
        assert!(!correspond_nom("*a*b", "xaxxbc"));
        assert!(correspond_nom("**", ""));
        assert!(meme_chemin(Path::new("X:\\Faux-Jeu\\"), Path::new("x:/faux-jeu")));
    }

    /// Un lien symbolique vers un dossier est noté, jamais suivi. Windows ne permet d'en créer qu'en mode
    /// développeur : sans ce droit, le test le dit et s'arrête.
    #[cfg(windows)]
    #[test]
    fn surveillance_ne_suit_pas_les_liens() {
        let temporaire = Temporaire::nouveau("lien");
        let jeu = temporaire.0.join("faux-jeu");
        let dehors = temporaire.0.join("dehors");
        ecrire(&jeu.join("game_scarlett_master.exe"), b"MZ");
        ecrire(&dehors.join("ailleurs.rpf"), b"hors du jeu");
        if let Err(erreur) = std::os::windows::fs::symlink_dir(&dehors, jeu.join("lien")) {
            eprintln!("lien symbolique impossible sans le mode développeur ({erreur}) : test sauté");
            return;
        }
        let releve = relever(&Cible::jeu(&jeu), None, Some(&fnv)).unwrap();
        assert_eq!(releve.entrees["lien"].genre, Genre::Lien);
        assert!(releve.entrees.keys().all(|chemin| !chemin.starts_with("lien\\")));
        fs::remove_dir(jeu.join("lien")).unwrap();
        assert!(
            dehors.join("ailleurs.rpf").is_file(),
            "retirer le lien ne touche pas sa cible"
        );
    }
}
