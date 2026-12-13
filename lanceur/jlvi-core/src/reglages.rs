//! Préréglages graphiques et `settings.ini` de la copie (tâche T17, fonction 3 du par. 4.1, annexe A).
//!
//! - [`reecrire`] : réécriture pure du contenu de `settings.ini`. Seules les clés **déjà présentes** changent, et
//!   seulement la valeur de leur dernière ligne active (celle que la couche retient). Tout le reste est gardé octet
//!   pour octet : commentaires de ligne et de fin de ligne, sections, lignes inconnues, doublons plus anciens, BOM et
//!   fin de chaque ligne (CRLF, LF, ou rien pour la dernière). Une clé absente n'est **jamais ajoutée** : elle
//!   revient dans [`Reecriture::cles_absentes`] (avertissement `prereglage.cle_absente`). Le contenu est traité en
//!   octets : un commentaire qui n'est pas en UTF-8 reste tel quel.
//! - [`appliquer`] : lecture, réécriture, puis écriture **atomique** (fichier temporaire dans le même dossier,
//!   `sync_all`, relecture de l'original, puis renommage par-dessus). Rien n'est écrit si rien ne change, et rien
//!   n'est créé si le fichier est absent : la couche l'écrit en entier à la première partie.
//! - [`Prereglage`] : les préréglages de l'annexe A et leurs valeurs `settings.ini`.
//! - [`temoin`] : le témoin « modifié en jeu (F10) ». Il relève les écarts entre la copie et les valeurs du
//!   préréglage, et les clés changées depuis la dernière écriture du lanceur : le [`Releve`] rendu par [`appliquer`],
//!   gardé par l'appelant (il se sérialise) et redonné ici.
//!
//! Le chemin donné à [`appliquer`] doit être celui de la copie, déjà contrôlé par le module `chemins` (règle S1) :
//! ce module n'écrit que ce fichier et un fichier temporaire à côté de lui.
//!
//! Origine : la logique de réécriture (lignes `clé = valeur`, commentaires `;` et `#`, sections, dernière occurrence
//! active, BOM, écriture atomique) et l'esprit des tests sont adaptés de `launcher/src-tauri/src/settings.rs` du
//! lanceur vodka (GPL-3.0). Différences : aucune clé ajoutée, aucune ligne retirée, fin de chaque ligne gardée, et
//! valeurs contrôlées d'après le commentaire `Values:` écrit par la couche au-dessus de chaque clé, au lieu de la
//! table des réglages de vodka.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

use crate::textes;

/// Dossier du titre dans le dossier de données de la couche (`LARP_DATA_DIR`).
pub const DOSSIER_TITRE: &str = "7952987A";

/// Nom du fichier des réglages du titre et de la couche.
pub const NOM_FICHIER: &str = "settings.ini";

/// BOM UTF-8, gardé s'il est présent.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Valeur qui laisse celle du titre (ou de la couche) : elle équivaut à une clé absente.
const DEFAUT: &str = "default";

/// Écart numérique sous lequel deux valeurs sont égales (« 0.25 » et « 0.250 », « -1 » et « -1.0 »).
const TOLERANCE: f64 = 1e-6;

/// Chemin de `settings.ini` dans un dossier de données : `<données>\7952987A\settings.ini`.
pub fn chemin_settings(dossier_donnees: &Path) -> PathBuf {
    dossier_donnees.join(DOSSIER_TITRE).join(NOM_FICHIER)
}

// ---------------------------------------------------------------------------------------------------------------
// Préréglages de l'annexe A
// ---------------------------------------------------------------------------------------------------------------

/// Réglages du titre de l'« image légère » (annexe A, colonne `settings.ini` de Léger, après « titre : »).
const IMAGE_LEGERE: [(&str, &str); 16] = [
    ("directional_shadow_quality", "low"),
    ("local_shadow_quality", "low"),
    ("mirror_quality", "low"),
    ("particle_quality", "low"),
    ("reflection_quality", "low"),
    ("bvh_quality", "low"),
    ("decal_quality", "low"),
    ("grass_lod", "0.25"),
    ("lod_scale", "0.25"),
    ("shadow_grass_shadows", "low"),
    ("shadow_long_shadows", "off"),
    ("shadow_particle_shadows", "off"),
    ("tree_quality", "low"),
    ("imposter_quality", "low"),
    ("vehicle_lod_bias", "-1"),
    ("water_reflection_ssr", "off"),
];

/// Préréglage graphique de l'annexe A. Il se sérialise par son [`identifiant`](Prereglage::identifiant), celui du
/// champ `prereglage` des profils (`exemples\profils\FORMAT.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Prereglage {
    /// Series S, 30 i/s, DLSS Performance, génération 2x, image légère.
    Leger,
    /// Comme Léger dans `settings.ini` ; l'échelle 0,58 vient de `LARP_UPSCALER_SCALE` (module `environnement`).
    Net,
    /// Comme Léger dans `settings.ini` ; l'échelle 0,667 vient de `LARP_UPSCALER_SCALE` (module `environnement`).
    Qualite,
    /// Comme Léger, avec `frame_generation=off`.
    SansGeneration,
    /// Valeurs propres au profil, données telles quelles à [`appliquer`].
    #[default]
    Personnalise,
}

impl Prereglage {
    /// Les cinq préréglages, dans l'ordre d'affichage.
    pub const TOUS: [Prereglage; 5] = [
        Prereglage::Leger,
        Prereglage::Net,
        Prereglage::Qualite,
        Prereglage::SansGeneration,
        Prereglage::Personnalise,
    ];

    /// Identifiant du champ `prereglage` des profils : `leger`, `net`, `qualite`, `sans-generation`, `personnalise`.
    pub fn identifiant(self) -> &'static str {
        match self {
            Prereglage::Leger => "leger",
            Prereglage::Net => "net",
            Prereglage::Qualite => "qualite",
            Prereglage::SansGeneration => "sans-generation",
            Prereglage::Personnalise => "personnalise",
        }
    }

    /// Préréglage d'un identifiant de profil, ou `None` s'il est inconnu.
    pub fn depuis_identifiant(identifiant: &str) -> Option<Prereglage> {
        Prereglage::TOUS.into_iter().find(|p| p.identifiant() == identifiant)
    }

    /// Segment des clés `prereglage.<segment>.*` de `fr.json`.
    fn segment_textes(self) -> &'static str {
        match self {
            Prereglage::SansGeneration => "sans_generation",
            autre => autre.identifiant(),
        }
    }

    /// Nom affiché (« Léger », « Net »…).
    pub fn nom(self) -> String {
        textes::texte(&format!("prereglage.{}.nom", self.segment_textes()))
    }

    /// Nom affiché dans chaque langue (« Léger », « Light »), pour relire un nom écrit dans un journal.
    pub fn noms(self) -> Vec<String> {
        textes::modeles(&format!("prereglage.{}.nom", self.segment_textes()))
    }

    /// Description affichée sous le nom.
    pub fn description(self) -> String {
        textes::texte(&format!("prereglage.{}.description", self.segment_textes()))
    }

    /// Valeurs `settings.ini` du préréglage (annexe A), à donner à [`appliquer`] et à [`temoin`]. Personnalisé n'en a
    /// aucune : ce sont les valeurs du profil qui sont données à leur place.
    pub fn valeurs(self) -> Vec<(&'static str, &'static str)> {
        let generation = match self {
            Prereglage::Personnalise => return Vec::new(),
            Prereglage::SansGeneration => "off",
            Prereglage::Leger | Prereglage::Net | Prereglage::Qualite => "2x",
        };
        let mut valeurs = vec![
            ("upscaler", "dlss"),
            ("upscaler_mode", "performance"),
            ("frame_generation", generation),
            ("frame_generator", "dlss"),
        ];
        valeurs.extend(IMAGE_LEGERE);
        valeurs
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------------------------------------------

/// Erreur de lecture ou d'écriture de `settings.ini`. Son texte, en français, vient de [`crate::textes`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErreurReglages {
    /// Le fichier n'a pas pu être lu (`erreur.lecture`).
    Lecture { chemin: PathBuf, detail: String },
    /// Le fichier n'a pas pu être écrit (`erreur.ecriture`) : l'original est resté tel quel.
    Ecriture { chemin: PathBuf, detail: String },
    /// Valeur refusée (`prereglage.valeur_invalide`) : vide, avec un caractère de contrôle, `;` ou `#`, ou absente
    /// de la liste `Values:` de la clé. Rien n'est écrit.
    ValeurInvalide { cle: String, valeur: String },
    /// Le fichier a changé entre la lecture et l'écriture, sans doute par le jeu
    /// (`prereglage.change_pendant_ecriture`). Rien n'est écrit.
    ChangePendantEcriture { chemin: PathBuf },
}

impl fmt::Display for ErreurReglages {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texte = match self {
            ErreurReglages::Lecture { chemin, detail } => textes::texte_avec(
                "erreur.lecture",
                &[("chemin", &chemin.display().to_string()), ("detail", detail)],
            ),
            ErreurReglages::Ecriture { chemin, detail } => textes::texte_avec(
                "erreur.ecriture",
                &[("chemin", &chemin.display().to_string()), ("detail", detail)],
            ),
            ErreurReglages::ValeurInvalide { cle, valeur } => {
                textes::texte_avec("prereglage.valeur_invalide", &[("cle", cle), ("valeur", valeur)])
            }
            ErreurReglages::ChangePendantEcriture { chemin } => textes::texte_avec(
                "prereglage.change_pendant_ecriture",
                &[("chemin", &chemin.display().to_string())],
            ),
        };
        f.write_str(&texte)
    }
}

impl std::error::Error for ErreurReglages {}

// ---------------------------------------------------------------------------------------------------------------
// Lecture du fichier : lignes, entrées et valeurs permises
// ---------------------------------------------------------------------------------------------------------------

/// Une ligne du fichier : son contenu et sa fin, telle quelle (`\r\n`, `\n`, ou rien pour la dernière).
struct Ligne<'a> {
    contenu: &'a [u8],
    fin: &'a [u8],
}

/// Sépare l'éventuel BOM du reste du contenu.
fn separer_bom(contenu: &[u8]) -> (&[u8], &[u8]) {
    match contenu.strip_prefix(BOM) {
        Some(corps) => (BOM, corps),
        None => (&[], contenu),
    }
}

/// Découpe en lignes en gardant la fin de chacune : leur concaténation redonne exactement `corps`.
fn decouper(corps: &[u8]) -> Vec<Ligne<'_>> {
    let mut lignes = Vec::new();
    let mut reste = corps;
    while !reste.is_empty() {
        let (ligne, suite) = match reste.iter().position(|&octet| octet == b'\n') {
            Some(i) => reste.split_at(i + 1),
            None => (reste, &reste[reste.len()..]),
        };
        let longueur_fin = if ligne.ends_with(b"\r\n") {
            2
        } else if ligne.ends_with(b"\n") {
            1
        } else {
            0
        };
        let (contenu, fin) = ligne.split_at(ligne.len() - longueur_fin);
        lignes.push(Ligne { contenu, fin });
        reste = suite;
    }
    lignes
}

/// Ligne `clé = valeur` active, avec la place de la valeur dans le contenu de la ligne.
struct Entree<'a> {
    cle: &'a [u8],
    valeur: &'a [u8],
    debut_valeur: usize,
    fin_valeur: usize,
}

/// Lit une ligne `clé = valeur ; commentaire`. Commentaires (`;`, `#`), sections (`[…]`), lignes sans `=` et clés
/// vides ne sont pas des entrées.
fn entree(contenu: &[u8]) -> Option<Entree<'_>> {
    let premier = *contenu.trim_ascii_start().first()?;
    if matches!(premier, b';' | b'#' | b'[') {
        return None;
    }
    let egal = contenu.iter().position(|&octet| octet == b'=')?;
    let cle = contenu[..egal].trim_ascii();
    if cle.is_empty() {
        return None;
    }
    let apres = egal + 1;
    let fin_brute = contenu[apres..]
        .iter()
        .position(|&octet| matches!(octet, b';' | b'#'))
        .map_or(contenu.len(), |i| apres + i);
    let brute = &contenu[apres..fin_brute];
    let valeur = brute.trim_ascii();
    let (debut_valeur, fin_valeur) = if valeur.is_empty() {
        (fin_brute, fin_brute)
    } else {
        let debut = apres + (brute.len() - brute.trim_ascii_start().len());
        (debut, debut + valeur.len())
    };
    Some(Entree {
        cle,
        valeur,
        debut_valeur,
        fin_valeur,
    })
}

fn texte_de(octets: &[u8]) -> String {
    String::from_utf8_lossy(octets).into_owned()
}

/// Valeur de la dernière ligne active de chaque clé, `default` compris.
fn valeurs_actives(contenu: &[u8]) -> BTreeMap<String, String> {
    let (_, corps) = separer_bom(contenu);
    decouper(corps)
        .iter()
        .filter_map(|ligne| entree(ligne.contenu))
        .map(|e| (texte_de(e.cle), texte_de(e.valeur)))
        .collect()
}

/// Valeur permise d'une clé, d'après le commentaire `; Values: …` de la couche.
enum Permise {
    Valeur(String),
    Plage(f64, f64),
}

/// Valeurs permises de l'entrée de la ligne `indice`, lues dans le bloc de commentaires juste au-dessus d'elle.
/// `None` : pas de liste, ou une liste descriptive (« a folder's path ») qui ne se contrôle pas.
fn permises(lignes: &[Ligne<'_>], indice: usize) -> Option<Vec<Permise>> {
    for ligne in lignes[..indice].iter().rev() {
        let texte = ligne.contenu.trim_ascii();
        let commentaire = texte.strip_prefix(b";").or_else(|| texte.strip_prefix(b"#"))?;
        if let Some(liste) = commentaire.trim_ascii_start().strip_prefix(b"Values:") {
            return lire_permises(&String::from_utf8_lossy(liste));
        }
    }
    None
}

/// Lit « default, off, 2x, 3x, 4x. Takes effect at once. … » ou « default, 0 to 30. … ».
fn lire_permises(texte: &str) -> Option<Vec<Permise>> {
    let texte = texte.trim();
    let liste = match texte.find(". ") {
        Some(fin) => &texte[..fin],
        None => texte.strip_suffix('.').unwrap_or(texte),
    };
    let mut permises = Vec::new();
    for element in liste.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        if element.contains('\'') || element.starts_with("a ") || element.starts_with("an ") {
            return None;
        }
        match element.split_once(" to ") {
            Some((min, max)) => permises.push(Permise::Plage(nombre(min.trim())?, nombre(max.trim())?)),
            None => permises.push(Permise::Valeur(element.to_owned())),
        }
    }
    (!permises.is_empty()).then_some(permises)
}

fn nombre(texte: &str) -> Option<f64> {
    texte.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Égalité de deux valeurs : sans casse, ou comme nombres (« 0.25 » = « 0.250 », « -1 » = « -1.0 »).
fn valeurs_egales(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || matches!((nombre(a), nombre(b)), (Some(x), Some(y)) if (x - y).abs() < TOLERANCE)
}

fn est_permise(valeur: &str, permises: &[Permise]) -> bool {
    valeur.eq_ignore_ascii_case(DEFAUT)
        || permises.iter().any(|permise| match permise {
            Permise::Valeur(texte) => valeurs_egales(texte, valeur),
            Permise::Plage(min, max) => nombre(valeur).is_some_and(|x| *min <= x && x <= *max),
        })
}

/// Une valeur s'écrit sur une ligne sans casser le fichier : non vide, sans espace autour, sans caractère de
/// contrôle (retour à la ligne compris), sans `;` ni `#` (qui ouvriraient un commentaire).
fn valeur_ecrivable(valeur: &str) -> bool {
    !valeur.is_empty() && valeur.trim() == valeur && !valeur.chars().any(|c| c.is_control() || c == ';' || c == '#')
}

/// Garde une valeur par clé (la dernière donnée l'emporte), dans l'ordre de première apparition.
fn dedoublonner<'a>(valeurs: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut sortie: Vec<(&str, &str)> = Vec::with_capacity(valeurs.len());
    for &(cle, valeur) in valeurs {
        match sortie.iter_mut().find(|(deja, _)| *deja == cle) {
            Some(existante) => existante.1 = valeur,
            None => sortie.push((cle, valeur)),
        }
    }
    sortie
}

// ---------------------------------------------------------------------------------------------------------------
// Réécriture
// ---------------------------------------------------------------------------------------------------------------

/// Résultat de [`reecrire`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reecriture {
    /// Nouveau contenu du fichier (identique à l'ancien si aucune valeur ne change).
    pub contenu: Vec<u8>,
    /// Clés dont la ligne a changé, dans l'ordre du fichier.
    pub cles_reecrites: Vec<String>,
    /// Clés demandées mais absentes du fichier : elles n'ont pas été ajoutées.
    pub cles_absentes: Vec<String>,
}

/// Réécrit le contenu de `settings.ini` avec les valeurs demandées, sans rien ajouter ni retirer.
///
/// Pour chaque clé demandée présente dans le fichier, seule la valeur de sa dernière ligne active change, et
/// seulement si elle diffère (sans casse, ou comme nombre). Une clé absente revient dans
/// [`Reecriture::cles_absentes`]. Une valeur invalide refuse toute la réécriture ([`ErreurReglages::ValeurInvalide`]).
pub fn reecrire(contenu: &[u8], changements: &[(&str, &str)]) -> Result<Reecriture, ErreurReglages> {
    let voulues = dedoublonner(changements);
    let invalide = |cle: &str, valeur: &str| ErreurReglages::ValeurInvalide {
        cle: cle.to_owned(),
        valeur: valeur.to_owned(),
    };
    if let Some(&(cle, valeur)) = voulues.iter().find(|(_, valeur)| !valeur_ecrivable(valeur)) {
        return Err(invalide(cle, valeur));
    }

    let (bom, corps) = separer_bom(contenu);
    let lignes = decouper(corps);
    let entrees: Vec<Option<Entree<'_>>> = lignes.iter().map(|ligne| entree(ligne.contenu)).collect();
    let mut derniere: HashMap<&[u8], (usize, &[u8])> = HashMap::new();
    for (indice, e) in entrees.iter().enumerate() {
        if let Some(e) = e {
            derniere.insert(e.cle, (indice, e.valeur));
        }
    }

    let mut remplacements: HashMap<usize, &str> = HashMap::new();
    let mut cles_absentes = Vec::new();
    for &(cle, valeur) in &voulues {
        let Some(&(indice, actuelle)) = derniere.get(cle.as_bytes()) else {
            cles_absentes.push(cle.to_owned());
            continue;
        };
        if let Some(liste) = permises(&lignes, indice)
            && !est_permise(valeur, &liste)
        {
            return Err(invalide(cle, valeur));
        }
        if !valeurs_egales(&String::from_utf8_lossy(actuelle), valeur) {
            remplacements.insert(indice, valeur);
        }
    }

    let mut sortie = Vec::with_capacity(contenu.len() + 16 * remplacements.len());
    sortie.extend_from_slice(bom);
    let mut cles_reecrites = Vec::with_capacity(remplacements.len());
    for (indice, (ligne, e)) in lignes.iter().zip(&entrees).enumerate() {
        match (remplacements.get(&indice), e) {
            (Some(nouvelle), Some(e)) => {
                let suite = &ligne.contenu[e.fin_valeur..];
                sortie.extend_from_slice(&ligne.contenu[..e.debut_valeur]);
                sortie.extend_from_slice(nouvelle.as_bytes());
                if e.valeur.is_empty() && matches!(suite.first(), Some(b';' | b'#')) {
                    sortie.push(b' ');
                }
                sortie.extend_from_slice(suite);
                cles_reecrites.push(texte_de(e.cle));
            }
            _ => sortie.extend_from_slice(ligne.contenu),
        }
        sortie.extend_from_slice(ligne.fin);
    }
    Ok(Reecriture {
        contenu: sortie,
        cles_reecrites,
        cles_absentes,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Relevé et témoin « modifié en jeu (F10) »
// ---------------------------------------------------------------------------------------------------------------

/// Valeurs actives de `settings.ini` (dernière ligne de chaque clé), sans celles à `default` : une clé à `default`
/// équivaut à une clé absente. Gardé par l'appelant après chaque écriture du lanceur.
pub type Releve = BTreeMap<String, String>;

/// Relevé du contenu de `settings.ini`.
pub fn releve(contenu: &[u8]) -> Releve {
    let mut valeurs = valeurs_actives(contenu);
    valeurs.retain(|_, valeur| !valeur.eq_ignore_ascii_case(DEFAUT));
    valeurs
}

/// Clé du préréglage dont la valeur dans la copie diffère de celle attendue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ecart {
    pub cle: String,
    pub attendue: String,
    pub lue: String,
}

/// Témoin « modifié en jeu (F10) ».
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Temoin {
    /// Clés présentes dont la valeur s'écarte du préréglage, dans l'ordre des valeurs du préréglage.
    pub ecarts: Vec<Ecart>,
    /// Clés dont la valeur a changé depuis la dernière écriture du lanceur, par ordre alphabétique.
    pub changees_depuis_ecriture: Vec<String>,
}

impl Temoin {
    /// Vrai si la copie s'écarte du préréglage ou a changé depuis la dernière écriture du lanceur.
    pub fn modifie_en_jeu(&self) -> bool {
        !self.ecarts.is_empty() || !self.changees_depuis_ecriture.is_empty()
    }

    /// Libellé du témoin (« modifié en jeu (F10) »), seulement s'il est allumé.
    pub fn libelle(&self) -> Option<String> {
        self.modifie_en_jeu().then(|| textes::texte("prereglage.temoin_f10"))
    }

    /// Explication du témoin, seulement s'il est allumé.
    pub fn aide(&self) -> Option<String> {
        self.modifie_en_jeu()
            .then(|| textes::texte("prereglage.temoin_f10_aide"))
    }
}

/// Témoin du contenu de `settings.ini` par rapport aux valeurs du préréglage (ou du profil, pour Personnalisé) et,
/// si elle est donnée, au relevé de la dernière écriture du lanceur. Une clé absente n'est pas un écart : elle est
/// signalée par [`appliquer`].
pub fn temoin(contenu: &[u8], valeurs: &[(&str, &str)], derniere_ecriture: Option<&Releve>) -> Temoin {
    let actives = valeurs_actives(contenu);
    let ecarts = dedoublonner(valeurs)
        .into_iter()
        .filter_map(|(cle, attendue)| {
            let lue = actives.get(cle)?;
            (!valeurs_egales(lue, attendue)).then(|| Ecart {
                cle: cle.to_owned(),
                attendue: attendue.to_owned(),
                lue: lue.clone(),
            })
        })
        .collect();
    let changees_depuis_ecriture = match derniere_ecriture {
        None => Vec::new(),
        Some(avant) => {
            let maintenant = releve(contenu);
            let ou_defaut = |valeur: Option<&String>| valeur.map_or(DEFAUT, String::as_str).to_owned();
            let cles: BTreeSet<&String> = avant.keys().chain(maintenant.keys()).collect();
            cles.into_iter()
                .filter(|cle| !valeurs_egales(&ou_defaut(avant.get(*cle)), &ou_defaut(maintenant.get(*cle))))
                .cloned()
                .collect()
        }
    };
    Temoin {
        ecarts,
        changees_depuis_ecriture,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Fichier : lecture, application atomique
// ---------------------------------------------------------------------------------------------------------------

/// Contenu du fichier, ou `None` s'il n'existe pas.
fn lire(chemin: &Path) -> Result<Option<Vec<u8>>, ErreurReglages> {
    match fs::read(chemin) {
        Ok(contenu) => Ok(Some(contenu)),
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(erreur) => Err(ErreurReglages::Lecture {
            chemin: chemin.to_owned(),
            detail: erreur.to_string(),
        }),
    }
}

/// Relevé du fichier (vide s'il n'existe pas).
pub fn lire_releve(chemin: &Path) -> Result<Releve, ErreurReglages> {
    Ok(lire(chemin)?.map(|contenu| releve(&contenu)).unwrap_or_default())
}

/// Témoin du fichier (éteint s'il n'existe pas), voir [`temoin`].
pub fn lire_temoin(
    chemin: &Path,
    valeurs: &[(&str, &str)],
    derniere_ecriture: Option<&Releve>,
) -> Result<Temoin, ErreurReglages> {
    let contenu = lire(chemin)?.unwrap_or_default();
    Ok(temoin(&contenu, valeurs, derniere_ecriture))
}

/// Résultat de [`appliquer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Application {
    /// Clés dont la ligne a changé, dans l'ordre du fichier.
    pub cles_reecrites: Vec<String>,
    /// Clés absentes du fichier : elles n'ont pas été ajoutées (un avertissement chacune).
    pub cles_absentes: Vec<String>,
    /// Vrai si le fichier a été remplacé (faux s'il était déjà aux bonnes valeurs, ou absent).
    pub fichier_ecrit: bool,
    /// Relevé du fichier après l'application, à garder pour le [`temoin`].
    pub releve: Releve,
}

impl Application {
    /// Message de fin (« Préréglage « Net » appliqué à la copie : 3 clés réécrites dans settings.ini. »).
    pub fn message(&self, prereglage: Prereglage) -> String {
        let nombre = self.cles_reecrites.len();
        let cle = if nombre <= 1 {
            "prereglage.applique.un"
        } else {
            "prereglage.applique.plusieurs"
        };
        textes::texte_avec(
            cle,
            &[("prereglage", &prereglage.nom()), ("nombre", &nombre.to_string())],
        )
    }

    /// Un avertissement par clé absente (`prereglage.cle_absente`).
    pub fn avertissements(&self) -> Vec<String> {
        self.cles_absentes
            .iter()
            .map(|cle| textes::texte_avec("prereglage.cle_absente", &[("cle", cle)]))
            .collect()
    }
}

/// Applique des valeurs au `settings.ini` de la copie : [`reecrire`], puis écriture atomique si le contenu change.
///
/// Un fichier absent n'est pas créé : toutes les clés reviennent alors dans [`Application::cles_absentes`].
pub fn appliquer(chemin: &Path, changements: &[(&str, &str)]) -> Result<Application, ErreurReglages> {
    let Some(avant) = lire(chemin)? else {
        let reecriture = reecrire(&[], changements)?;
        return Ok(Application {
            cles_reecrites: Vec::new(),
            cles_absentes: reecriture.cles_absentes,
            fichier_ecrit: false,
            releve: Releve::new(),
        });
    };
    let reecriture = reecrire(&avant, changements)?;
    let fichier_ecrit = reecriture.contenu != avant;
    if fichier_ecrit {
        ecrire_atomique(chemin, &avant, &reecriture.contenu)?;
    }
    Ok(Application {
        releve: releve(&reecriture.contenu),
        cles_reecrites: reecriture.cles_reecrites,
        cles_absentes: reecriture.cles_absentes,
        fichier_ecrit,
    })
}

/// Remplace `chemin` par `nouveau` de façon atomique, si son contenu est toujours `attendu`.
///
/// Le nouveau contenu est écrit et synchronisé dans un fichier temporaire du même dossier, l'original est relu
/// (s'il a changé, sans doute par le jeu, rien n'est écrit), puis le temporaire est renommé par-dessus l'original.
/// En cas d'échec, le temporaire est supprimé et l'original reste tel quel.
fn ecrire_atomique(chemin: &Path, attendu: &[u8], nouveau: &[u8]) -> Result<(), ErreurReglages> {
    static COMPTEUR: AtomicU32 = AtomicU32::new(0);
    let nom = chemin
        .file_name()
        .map_or_else(|| NOM_FICHIER.into(), |nom| nom.to_string_lossy());
    let temporaire = chemin.with_file_name(format!(
        ".{nom}.jlvi-{}-{}.tmp",
        std::process::id(),
        COMPTEUR.fetch_add(1, Ordering::Relaxed)
    ));
    let echec_ecriture = |erreur: io::Error| ErreurReglages::Ecriture {
        chemin: chemin.to_owned(),
        detail: erreur.to_string(),
    };

    let ecrit = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporaire)
        .and_then(|mut fichier| {
            fichier.write_all(nouveau)?;
            fichier.sync_all()
        });
    let resultat = match ecrit {
        Err(erreur) => Err(echec_ecriture(erreur)),
        Ok(()) => match lire(chemin) {
            Ok(Some(actuel)) if actuel == attendu => fs::rename(&temporaire, chemin).map_err(echec_ecriture),
            Ok(_) => Err(ErreurReglages::ChangePendantEcriture {
                chemin: chemin.to_owned(),
            }),
            Err(erreur) => Err(erreur),
        },
    };
    if resultat.is_err() {
        let _ = fs::remove_file(&temporaire);
    }
    resultat
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Variable qui donne le chemin d'un vrai `settings.ini` (celui de `play-g7-data` pour le test d'acceptation). Il
    /// est seulement lu, puis copié dans un dossier temporaire où le test travaille.
    const VAR_SETTINGS_REEL: &str = "JLVI_SETTINGS_REEL";

    const QUALITES: &str = "default, low, medium, high, ultra";
    const DISTANCES: &str = "default, 0.25, 0.5, 0.75, 1, 1.5, 2, 4";
    const OUI_NON: &str = "default, off, on";

    fn bloc(s: &mut String, cle: &str, permises: &str, valeur: &str) {
        s.push_str(&format!(
            "; Test setting {cle}.\n; Values: {permises}. Takes effect at once.\n{cle} = {valeur}\n\n"
        ));
    }

    /// `settings.ini` de test au format de la couche (fins LF, sans BOM, un commentaire `Values:` au-dessus de chaque
    /// clé), écrit à la main : ce n'est la copie d'aucun fichier de données du jeu, qui ne doit jamais être publié.
    /// Comme dans le `settings.ini` de `play-g7-data`, les 20 clés de « Net » y ont déjà les valeurs de l'annexe A, et
    /// toutes les autres sont à `default`.
    fn settings_de_test() -> String {
        let mut s = String::from(
            "; The compatibility layer's settings for this title (test file written by hand).\n;\n\
             ; `default` leaves the title's own value.\n\n\
             ; Settings whose effect was read in the title's code.\n[picture]\n\n",
        );
        for (cle, permises, valeur) in [
            ("language", "default, en, de, fr", "default"),
            ("frame_rate", "default, 30, 40, 60", "default"),
            ("upscaler", "default, off, dlss, fsr, dittosr", "dlss"),
            (
                "upscaler_mode",
                "default, native, ultra quality, quality, balanced, performance, ultra performance",
                "performance",
            ),
            ("exposure", "default, -2.0, -1.0, -0.25, 0.0, +0.25, +1.0", "default"),
            ("hud_scale", "default, 50%, 75%, 100%", "default"),
            ("frame_generation", "default, off, 2x, 3x, 4x", "2x"),
            ("frame_generator", "default, dlss, fsr, mvfg, ditto", "dlss"),
            ("reflex", "default, off, on, boost", "default"),
            ("motion_blur", OUI_NON, "default"),
            ("gamma", "default, 0 to 30", "default"),
        ] {
            bloc(&mut s, cle, permises, valeur);
        }
        s.push_str(
            "; Untested: settings the title reads whose effect on this host is not known. Quality levels:\n\
             ; low, medium, high, ultra.\n[untested]\n\n",
        );
        for (cle, permises, valeur) in [
            ("directional_shadow_quality", QUALITES, "low"),
            ("global_illumination_quality", QUALITES, "default"),
            ("local_shadow_quality", QUALITES, "low"),
            ("mirror_quality", QUALITES, "low"),
            ("particle_quality", QUALITES, "low"),
            ("reflection_quality", QUALITES, "low"),
            ("bvh_quality", QUALITES, "low"),
            ("decal_quality", QUALITES, "low"),
            ("grass_lod", DISTANCES, "0.25"),
            ("lod_scale", DISTANCES, "0.25"),
            ("shadow_grass_shadows", QUALITES, "low"),
            ("shadow_long_shadows", OUI_NON, "off"),
            ("shadow_particle_shadows", OUI_NON, "off"),
            ("tree_quality", QUALITES, "low"),
            ("imposter_quality", QUALITES, "low"),
            ("vehicle_lod_bias", "default, -1, -0.5, 0, 0.5, 1", "-1"),
            ("water_reflection_ssr", OUI_NON, "off"),
        ] {
            bloc(&mut s, cle, permises, valeur);
        }
        s.push_str(
            "; The layer's own folders, read at the start. Not in the menu.\n[layer]\n\n\
             ; Pipeline cache folder. A path with `;` or `#` in it cannot be written here.\n\
             ; Values: default, a folder's path. Takes effect at the next start.\n\
             pipeline_cache_dir = default\n",
        );
        s
    }

    /// Dossier temporaire supprimé à la fin du test.
    struct Temporaire(PathBuf);

    impl Temporaire {
        fn nouveau(nom: &str) -> Temporaire {
            static N: AtomicU32 = AtomicU32::new(0);
            let chemin = std::env::temp_dir().join(format!(
                "jlvi-t17-{nom}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&chemin);
            fs::create_dir_all(&chemin).expect("création du dossier temporaire");
            Temporaire(chemin)
        }

        /// Écrit `contenu` dans `<temporaire>\7952987A\settings.ini` et rend ce chemin.
        fn settings(&self, contenu: &[u8]) -> PathBuf {
            let chemin = chemin_settings(&self.0);
            fs::create_dir_all(chemin.parent().unwrap()).unwrap();
            fs::write(&chemin, contenu).unwrap();
            chemin
        }

        /// Noms des fichiers du dossier de `settings.ini` (pour vérifier qu'aucun temporaire ne reste).
        fn fichiers(&self) -> Vec<String> {
            let mut noms: Vec<String> = fs::read_dir(self.0.join(DOSSIER_TITRE))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            noms.sort();
            noms
        }
    }

    impl Drop for Temporaire {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn texte(octets: &[u8]) -> &str {
        std::str::from_utf8(octets).unwrap()
    }

    /// Numéro (à partir de 1) de la seule ligne égale à `ligne`.
    fn numero(contenu: &str, ligne: &str) -> usize {
        let numeros: Vec<usize> = contenu
            .split('\n')
            .enumerate()
            .filter(|(_, l)| *l == ligne)
            .map(|(i, _)| i + 1)
            .collect();
        assert_eq!(numeros.len(), 1, "ligne introuvable ou en double : {ligne}");
        numeros[0]
    }

    /// Ligne changée attendue par [`lignes_changees`] : (numéro de `avant` dans `contenu`, avant, après).
    fn changee(contenu: &str, avant: &str, apres: &str) -> (usize, String, String) {
        (numero(contenu, avant), avant.to_owned(), apres.to_owned())
    }

    /// Remplace une ligne entière (présente une seule fois) dans un texte à fins LF.
    fn remplacer_ligne(contenu: &str, ancienne: &str, nouvelle: &str) -> String {
        let motif = format!("\n{ancienne}\n");
        assert_eq!(
            contenu.matches(&motif).count(),
            1,
            "ligne introuvable ou en double : {ancienne}"
        );
        contenu.replacen(&motif, &format!("\n{nouvelle}\n"), 1)
    }

    /// Diff ligne à ligne (lignes coupées sur `\n`, le `\r` éventuel compris) : (numéro, avant, après).
    fn lignes_changees(avant: &[u8], apres: &[u8]) -> Vec<(usize, String, String)> {
        let a: Vec<&[u8]> = avant.split(|&o| o == b'\n').collect();
        let b: Vec<&[u8]> = apres.split(|&o| o == b'\n').collect();
        assert_eq!(a.len(), b.len(), "le nombre de lignes a changé");
        a.iter()
            .zip(&b)
            .enumerate()
            .filter(|(_, (x, y))| x != y)
            .map(|(i, (x, y))| (i + 1, texte_de(x), texte_de(y)))
            .collect()
    }

    fn net() -> Vec<(&'static str, &'static str)> {
        Prereglage::Net.valeurs()
    }

    /// Applique « Net » au fichier (une copie temporaire) et vérifie, ligne à ligne, que seules les lignes prévues
    /// ont changé : la dernière ligne active de chaque clé de « Net » dont la valeur diffère, calculée ici sans le
    /// code du module. Rend le nombre de lignes changées.
    fn verifier_net_lignes_prevues(chemin: &Path) -> usize {
        let avant = fs::read(chemin).unwrap();
        let valeurs = net();
        let application = appliquer(chemin, &valeurs).unwrap();
        let apres = fs::read(chemin).unwrap();

        let lignes: Vec<&str> = texte(&avant).split('\n').collect();
        let mut derniere: HashMap<&str, usize> = HashMap::new();
        for (i, ligne) in lignes.iter().enumerate() {
            let ligne = ligne.trim_start_matches('\u{feff}').trim();
            if ligne.starts_with([';', '#', '[']) {
                continue;
            }
            if let Some((cle, _)) = ligne.split_once('=') {
                derniere.insert(cle.trim(), i);
            }
        }
        let mut prevues = Vec::new();
        for (cle, attendue) in &valeurs {
            let Some(&i) = derniere.get(cle) else { continue };
            let (avant_egal, reste) = lignes[i].split_once('=').unwrap();
            let fin = reste.find([';', '#']).unwrap_or(reste.len());
            let lue = reste[..fin].trim();
            if !valeurs_egales(lue, attendue) {
                let nouvelle = format!("{avant_egal}={}", reste.replacen(lue, attendue, 1));
                prevues.push((i + 1, lignes[i].to_owned(), nouvelle));
            }
        }
        prevues.sort();
        assert_eq!(lignes_changees(&avant, &apres), prevues);
        assert_eq!(application.cles_reecrites.len(), prevues.len());
        assert!(temoin(&apres, &valeurs, Some(&application.releve)).ecarts.is_empty());
        prevues.len()
    }

    #[test]
    fn reglages_textes_utilises_existent() {
        for cle in [
            "erreur.lecture",
            "erreur.ecriture",
            "prereglage.valeur_invalide",
            "prereglage.change_pendant_ecriture",
            "prereglage.applique.un",
            "prereglage.applique.plusieurs",
            "prereglage.cle_absente",
            "prereglage.temoin_f10",
            "prereglage.temoin_f10_aide",
        ] {
            assert!(textes::existe(cle), "texte manquant : {cle}");
        }
        for p in Prereglage::TOUS {
            assert!(
                textes::existe(&format!("prereglage.{}.nom", p.segment_textes())),
                "{p:?}"
            );
            assert!(
                textes::existe(&format!("prereglage.{}.description", p.segment_textes())),
                "{p:?}"
            );
        }
        assert_eq!(Prereglage::Leger.nom(), "Léger");
        assert_eq!(Prereglage::SansGeneration.nom(), "Sans génération");
    }

    #[test]
    fn reglages_identifiants_des_profils() {
        let attendus = ["leger", "net", "qualite", "sans-generation", "personnalise"];
        for (p, id) in Prereglage::TOUS.into_iter().zip(attendus) {
            assert_eq!(p.identifiant(), id);
            assert_eq!(Prereglage::depuis_identifiant(id), Some(p));
            assert_eq!(serde_json::to_string(&p).unwrap(), format!("\"{id}\""));
            assert_eq!(serde_json::from_str::<Prereglage>(&format!("\"{id}\"")).unwrap(), p);
        }
        assert_eq!(Prereglage::depuis_identifiant("sans_generation"), None);
        assert_eq!(Prereglage::default(), Prereglage::Personnalise);
    }

    #[test]
    fn reglages_valeurs_de_l_annexe_a() {
        let leger = Prereglage::Leger.valeurs();
        assert_eq!(leger.len(), 20);
        let cles: BTreeSet<&str> = leger.iter().map(|(cle, _)| *cle).collect();
        assert_eq!(cles.len(), 20, "clé en double");
        for (cle, valeur) in [
            ("upscaler", "dlss"),
            ("upscaler_mode", "performance"),
            ("frame_generation", "2x"),
            ("frame_generator", "dlss"),
            ("grass_lod", "0.25"),
            ("vehicle_lod_bias", "-1"),
            ("water_reflection_ssr", "off"),
        ] {
            assert!(leger.contains(&(cle, valeur)), "{cle}={valeur}");
        }
        assert_eq!(Prereglage::Net.valeurs(), leger);
        assert_eq!(Prereglage::Qualite.valeurs(), leger);
        let sans = Prereglage::SansGeneration.valeurs();
        let differences: Vec<_> = leger.iter().zip(&sans).filter(|(a, b)| a != b).collect();
        assert_eq!(
            differences,
            [(&("frame_generation", "2x"), &("frame_generation", "off"))]
        );
        assert!(Prereglage::Personnalise.valeurs().is_empty());
    }

    /// Fichier déjà aux valeurs de « Net » (comme celui de `play-g7-data`) : aucune ligne ne change, rien n'est écrit.
    #[test]
    fn reglages_net_ne_change_rien_quand_tout_est_deja_bon() {
        let base = settings_de_test();
        let dossier = Temporaire::nouveau("net");
        let chemin = dossier.settings(base.as_bytes());
        let application = appliquer(&chemin, &net()).unwrap();
        assert!(application.cles_reecrites.is_empty());
        assert!(application.cles_absentes.is_empty());
        assert!(!application.fichier_ecrit);
        assert_eq!(fs::read(&chemin).unwrap(), base.as_bytes());
        let attendu: Releve = net().iter().map(|(c, v)| ((*c).to_owned(), (*v).to_owned())).collect();
        assert_eq!(application.releve, attendu);
        assert_eq!(
            application.message(Prereglage::Net),
            "Préréglage «\u{a0}Net\u{a0}» appliqué à la copie\u{a0}: 0 clé réécrite dans settings.ini."
        );
        let t = lire_temoin(&chemin, &net(), Some(&application.releve)).unwrap();
        assert!(!t.modifie_en_jeu(), "{t:?}");
        assert_eq!(t.libelle(), None);
        assert_eq!(dossier.fichiers(), [NOM_FICHIER]);
        assert_eq!(verifier_net_lignes_prevues(&chemin), 0);
    }

    /// « Sans génération » : seule la ligne de `frame_generation` change, et seulement sa valeur.
    #[test]
    fn reglages_sans_generation_ne_change_qu_une_ligne() {
        let base = settings_de_test();
        let dossier = Temporaire::nouveau("sans-gen");
        let chemin = dossier.settings(base.as_bytes());
        let application = appliquer(&chemin, &Prereglage::SansGeneration.valeurs()).unwrap();
        assert_eq!(application.cles_reecrites, ["frame_generation"]);
        assert!(application.fichier_ecrit);
        let apres = fs::read(&chemin).unwrap();
        assert_eq!(
            lignes_changees(base.as_bytes(), &apres),
            [changee(&base, "frame_generation = 2x", "frame_generation = off")]
        );
        assert_eq!(dossier.fichiers(), [NOM_FICHIER], "un fichier temporaire est resté");
        assert!(!temoin(&apres, &Prereglage::SansGeneration.valeurs(), Some(&application.releve)).modifie_en_jeu());
        let t = temoin(&apres, &net(), None);
        assert_eq!(
            t.ecarts,
            [Ecart {
                cle: "frame_generation".into(),
                attendue: "2x".into(),
                lue: "off".into()
            }]
        );
        assert_eq!(t.libelle().as_deref(), Some("modifié en jeu (F10)"));
        // Réappliquer « Net » remet exactement le fichier d'origine.
        appliquer(&chemin, &net()).unwrap();
        assert_eq!(fs::read(&chemin).unwrap(), base.as_bytes());
    }

    /// Changements faits en jeu (F10) : le témoin s'allume, puis « Net » ne remet que les lignes de ses clés ; les
    /// réglages hors préréglage changés en jeu restent.
    #[test]
    fn reglages_net_apres_f10_ne_remet_que_les_lignes_prevues() {
        let base = settings_de_test();
        let mut f10 = base.clone();
        for (ancienne, nouvelle) in [
            ("upscaler_mode = performance", "upscaler_mode = balanced"),
            ("frame_generation = 2x", "frame_generation = off"),
            ("tree_quality = low", "tree_quality = high"),
            ("vehicle_lod_bias = -1", "vehicle_lod_bias = 0"),
            ("motion_blur = default", "motion_blur = on"),
            ("reflex = default", "reflex = boost"),
        ] {
            f10 = remplacer_ligne(&f10, ancienne, nouvelle);
        }
        let dossier = Temporaire::nouveau("f10");
        let chemin = dossier.settings(f10.as_bytes());
        let ecriture_lanceur = releve(base.as_bytes());

        let t = lire_temoin(&chemin, &net(), Some(&ecriture_lanceur)).unwrap();
        assert!(t.modifie_en_jeu());
        let ecarts: Vec<&str> = t.ecarts.iter().map(|e| e.cle.as_str()).collect();
        assert_eq!(
            ecarts,
            ["upscaler_mode", "frame_generation", "tree_quality", "vehicle_lod_bias"]
        );
        assert_eq!(
            t.changees_depuis_ecriture,
            [
                "frame_generation",
                "motion_blur",
                "reflex",
                "tree_quality",
                "upscaler_mode",
                "vehicle_lod_bias"
            ]
        );

        let application = appliquer(&chemin, &net()).unwrap();
        assert_eq!(application.cles_reecrites, ecarts);
        assert_eq!(
            application.message(Prereglage::Net),
            "Préréglage «\u{a0}Net\u{a0}» appliqué à la copie\u{a0}: 4 clés réécrites dans settings.ini."
        );
        let apres = fs::read(&chemin).unwrap();
        assert_eq!(
            lignes_changees(f10.as_bytes(), &apres),
            [
                changee(&f10, "upscaler_mode = balanced", "upscaler_mode = performance"),
                changee(&f10, "frame_generation = off", "frame_generation = 2x"),
                changee(&f10, "tree_quality = high", "tree_quality = low"),
                changee(&f10, "vehicle_lod_bias = 0", "vehicle_lod_bias = -1"),
            ]
        );
        assert_eq!(
            lignes_changees(base.as_bytes(), &apres),
            [
                changee(&base, "reflex = default", "reflex = boost"),
                changee(&base, "motion_blur = default", "motion_blur = on"),
            ]
        );
        let t = lire_temoin(&chemin, &net(), Some(&application.releve)).unwrap();
        assert!(!t.modifie_en_jeu(), "{t:?}");
    }

    /// Test d'acceptation (par. 6.2, T17) : sur une **copie temporaire** du `settings.ini` de `play-g7-data`, « Net » ne
    /// change que les lignes prévues, telles quelles puis après des changements « en jeu » simulés sur la copie.
    /// Lancé quand `JLVI_SETTINGS_REEL` donne le chemin du vrai fichier : il est seulement lu, et doit être identique
    /// avant et après.
    #[test]
    fn reglages_net_sur_une_copie_du_vrai_fichier() {
        let Some(source) = std::env::var_os(VAR_SETTINGS_REEL).map(PathBuf::from) else {
            eprintln!(
                "NOTE : {VAR_SETTINGS_REEL} n'est pas posée : le test sur une copie du vrai settings.ini est sauté."
            );
            return;
        };
        let original = fs::read(&source).expect("lecture du vrai settings.ini");
        let dossier = Temporaire::nouveau("reel");
        let chemin = chemin_settings(&dossier.0);
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::copy(&source, &chemin).expect("copie du vrai settings.ini dans un dossier temporaire");
        assert_eq!(fs::read(&chemin).unwrap(), original);
        let telles_quelles = verifier_net_lignes_prevues(&chemin);

        let mut lignes: Vec<String> = texte(&original).split('\n').map(str::to_owned).collect();
        let mut simulees = 0;
        for ligne in &mut lignes {
            let nouvelle = match ligne.trim() {
                "tree_quality = low" => "tree_quality = high",
                "frame_generation = 2x" => "frame_generation = off",
                "upscaler_mode = performance" => "upscaler_mode = balanced",
                _ => continue,
            };
            let retour = if ligne.ends_with('\r') { "\r" } else { "" };
            *ligne = format!("{nouvelle}{retour}");
            simulees += 1;
        }
        fs::write(&chemin, lignes.join("\n")).unwrap();
        let apres_f10 = verifier_net_lignes_prevues(&chemin);
        assert!(apres_f10 >= simulees, "{apres_f10} < {simulees}");
        assert_eq!(fs::read(&source).unwrap(), original, "le vrai settings.ini a changé");
        eprintln!(
            "copie du vrai settings.ini : {telles_quelles} ligne(s) changée(s) par « Net » ; après {simulees} \
             changement(s) simulé(s) en jeu : {apres_f10}."
        );
    }

    /// BOM et CRLF : gardés, et seules les lignes prévues changent (avec leur CRLF).
    #[test]
    fn reglages_bom_et_crlf_gardes() {
        let base = settings_de_test();
        let crlf = |t: &str| [BOM, t.replace('\n', "\r\n").as_bytes()].concat();
        let origine = crlf(&base);
        let f10 = crlf(&remplacer_ligne(&base, "tree_quality = low", "tree_quality = high"));
        let dossier = Temporaire::nouveau("bom-crlf");
        let chemin = dossier.settings(&f10);

        let application = appliquer(&chemin, &net()).unwrap();
        assert_eq!(application.cles_reecrites, ["tree_quality"]);
        let apres = fs::read(&chemin).unwrap();
        assert!(apres.starts_with(BOM), "BOM perdu");
        assert_eq!(apres, origine, "le fichier doit redevenir l'original octet pour octet");
        assert_eq!(
            lignes_changees(&f10, &apres),
            [(
                numero(&base, "tree_quality = low"),
                "tree_quality = high\r".into(),
                "tree_quality = low\r".into()
            )]
        );
        assert_eq!(
            apres.iter().filter(|&&o| o == b'\n').count(),
            base.matches('\n').count()
        );
        assert!(
            apres.windows(2).filter(|w| w[1] == b'\n').all(|w| w[0] == b'\r'),
            "une fin LF est apparue"
        );

        appliquer(&chemin, &Prereglage::SansGeneration.valeurs()).unwrap();
        let sans = crlf(&remplacer_ligne(
            &base,
            "frame_generation = 2x",
            "frame_generation = off",
        ));
        assert_eq!(fs::read(&chemin).unwrap(), sans);
        assert_eq!(dossier.fichiers(), [NOM_FICHIER]);

        // Clé sur la première ligne, juste après le BOM.
        let r = reecrire(b"\xEF\xBB\xBFupscaler = fsr\r\nupscaler_mode = quality\r\n", &net()).unwrap();
        assert_eq!(
            r.contenu,
            b"\xEF\xBB\xBFupscaler = dlss\r\nupscaler_mode = performance\r\n"
        );
    }

    #[test]
    fn reglages_fins_de_ligne_melees_et_derniere_ligne_sans_fin() {
        let r = reecrire(b"a = 1\r\nb = 2\nc = 3", &[("c", "8"), ("a", "9")]).unwrap();
        assert_eq!(texte(&r.contenu), "a = 9\r\nb = 2\nc = 8");
        assert_eq!(r.cles_reecrites, ["a", "c"]);
        let r = reecrire(b"\n\r\n;x\r\n", &[("a", "1")]).unwrap();
        assert_eq!(r.contenu, b"\n\r\n;x\r\n");
        assert_eq!(reecrire(b"", &[]).unwrap().contenu, b"");
    }

    /// Clé absente : refusée (jamais ajoutée), avec un avertissement ; les autres clés sont appliquées.
    #[test]
    fn reglages_cle_absente_refusee() {
        let base = settings_de_test();
        let sans_arbres = remplacer_ligne(&base, "tree_quality = low", "; tree_quality = low");
        let sans_arbres = remplacer_ligne(&sans_arbres, "upscaler = dlss", "upscaler = off");
        let dossier = Temporaire::nouveau("absente");
        let chemin = dossier.settings(sans_arbres.as_bytes());

        let demandees = [("tree_quality", "low"), ("upscaler", "dlss"), ("cle_inventee", "1")];
        let application = appliquer(&chemin, &demandees).unwrap();
        assert_eq!(application.cles_absentes, ["tree_quality", "cle_inventee"]);
        assert_eq!(application.cles_reecrites, ["upscaler"]);
        let apres = fs::read(&chemin).unwrap();
        assert_eq!(
            lignes_changees(sans_arbres.as_bytes(), &apres),
            [changee(&sans_arbres, "upscaler = off", "upscaler = dlss")]
        );
        assert!(!texte(&apres).contains("cle_inventee"));
        assert!(
            texte(&apres).contains("\n; tree_quality = low\n"),
            "la ligne commentée ne doit pas changer"
        );
        let avertissements = application.avertissements();
        assert_eq!(avertissements.len(), 2);
        assert!(avertissements[0].starts_with("La clé tree_quality est absente du settings.ini de la copie"));
        assert!(avertissements[1].contains("cle_inventee") && avertissements[1].contains("n'a pas été ajoutée"));

        // Le témoin ne compte pas une clé absente comme un écart.
        assert!(temoin(&apres, &net(), None).ecarts.is_empty());

        // Une section ou un commentaire du même nom ne sont pas la clé, ni une ligne sans clé.
        let r = reecrire(
            b"[tree_quality]\n# tree_quality = low\n=low\n",
            &[("tree_quality", "low"), ("", "x")],
        )
        .unwrap();
        assert_eq!(r.contenu, b"[tree_quality]\n# tree_quality = low\n=low\n");
        assert_eq!(r.cles_absentes, ["tree_quality", ""]);

        // Fichier absent : toutes les clés sont absentes, et rien n'est créé.
        let absent = dossier.0.join("vide").join(NOM_FICHIER);
        let application = appliquer(&absent, &net()).unwrap();
        assert_eq!(application.cles_absentes.len(), 20);
        assert!(!application.fichier_ecrit);
        assert!(!absent.exists() && !absent.parent().unwrap().exists());
        assert!(lire_releve(&absent).unwrap().is_empty());
        assert!(
            !lire_temoin(&absent, &net(), Some(&Releve::new()))
                .unwrap()
                .modifie_en_jeu()
        );
    }

    /// Adapté de `round_trip_preserves_comments_sections_and_f10_edits` de vodka : commentaires, sections, doublons,
    /// clés inconnues et retours en jeu gardés ; la réécriture est idempotente.
    #[test]
    fn reglages_commentaires_et_doublons_comme_vodka() {
        let original = concat!(
            "\u{feff}; header\r\n[picture]\r\n",
            "frame_rate = 40 ; cap\r\n",
            "frame_rate = 60 # active\r\n",
            "resolution = 1280x720 ; launch only\r\n",
            "taa = default ; existing note\r\n",
            "upscaler_mode = 0.5\r\n",
            "newer_key = setting\r\n",
            "[untested]\r\n",
            "water_quality = high\r\n",
        );
        let edits = [("frame_rate", "30"), ("taa", "1"), ("motion_blur", "off")];
        let r = reecrire(original.as_bytes(), &edits).unwrap();
        let attendu = original
            .replace("frame_rate = 60 # active", "frame_rate = 30 # active")
            .replace("taa = default ; existing note", "taa = 1 ; existing note");
        assert_eq!(texte(&r.contenu), attendu);
        assert_eq!(r.cles_reecrites, ["frame_rate", "taa"]);
        assert_eq!(r.cles_absentes, ["motion_blur"]);
        let releve = releve(&r.contenu);
        assert_eq!(releve["frame_rate"], "30");
        assert_eq!(releve["taa"], "1");
        assert_eq!(releve["upscaler_mode"], "0.5");
        assert_eq!(releve["newer_key"], "setting");
        assert_eq!(releve["water_quality"], "high");
        let encore = reecrire(&r.contenu, &edits).unwrap();
        assert_eq!(encore.contenu, r.contenu);
        assert!(encore.cles_reecrites.is_empty());

        // Une clé à « default » équivaut à une clé absente dans le relevé et le témoin.
        let avant = super::releve(b"taa = default\nmotion_blur = on\n");
        assert_eq!(avant, Releve::from([("motion_blur".into(), "on".into())]));
        let t = temoin(b"motion_blur = on\nwater_quality = default\n", &[], Some(&avant));
        assert!(!t.modifie_en_jeu(), "{t:?}");
        let t = temoin(b"taa = 1\nmotion_blur = ON\n", &[], Some(&avant));
        assert_eq!(t.changees_depuis_ecriture, ["taa"]);
    }

    /// La mise en forme de la ligne est gardée : espaces autour de `=`, entre la valeur et le commentaire.
    #[test]
    fn reglages_mise_en_forme_gardee() {
        let r = reecrire(b"  k   =    v    ; note  \n", &[("k", "w")]).unwrap();
        assert_eq!(texte(&r.contenu), "  k   =    w    ; note  \n");
        let r = reecrire(b"k=\nl =   ;vide\nm = # rien\n", &[("k", "1"), ("l", "2"), ("m", "3")]).unwrap();
        assert_eq!(texte(&r.contenu), "k=1\nl =   2 ;vide\nm = 3 # rien\n");
        // Valeurs égales sans casse ou comme nombres : la ligne ne change pas.
        let r = reecrire(
            b"a = LOW\nb = 0.250\nc = -1.0\n",
            &[("a", "low"), ("b", "0.25"), ("c", "-1")],
        )
        .unwrap();
        assert!(r.cles_reecrites.is_empty());
        assert_eq!(r.contenu, b"a = LOW\nb = 0.250\nc = -1.0\n");
        // Un commentaire qui n'est pas en UTF-8 reste tel quel.
        let r = reecrire(b"; r\xE9glage\nk = 1\n", &[("k", "2")]).unwrap();
        assert_eq!(r.contenu, b"; r\xE9glage\nk = 2\n");
    }

    /// Valeurs refusées : rien n'est écrit, aucun fichier temporaire ne reste.
    #[test]
    fn reglages_valeurs_controlees() {
        let base = settings_de_test();
        let dossier = Temporaire::nouveau("valeurs");
        let chemin = dossier.settings(base.as_bytes());
        for (cle, valeur) in [
            ("frame_generation", "off;"),
            ("frame_generation", "2x # note"),
            ("frame_generation", "off\nupscaler = fsr"),
            ("frame_generation", ""),
            ("frame_generation", " off"),
            ("frame_generation", "5x"),
            ("upscaler_mode", "balanced-ish"),
            ("gamma", "31"),
            ("gamma", "beaucoup"),
        ] {
            let erreur = appliquer(&chemin, &[("tree_quality", "high"), (cle, valeur)]).unwrap_err();
            assert_eq!(
                erreur,
                ErreurReglages::ValeurInvalide {
                    cle: cle.into(),
                    valeur: valeur.into()
                }
            );
            assert_eq!(fs::read(&chemin).unwrap(), base.as_bytes(), "{cle}={valeur}");
        }
        assert_eq!(dossier.fichiers(), [NOM_FICHIER]);
        assert_eq!(
            ErreurReglages::ValeurInvalide {
                cle: "frame_generation".into(),
                valeur: "5x".into()
            }
            .to_string(),
            "La valeur «\u{a0}5x\u{a0}» n'est pas permise pour la clé frame_generation de settings.ini\u{a0}: rien \
             n'a été écrit."
        );
        // Valeurs permises : liste (sans casse, ou comme nombre), plage « 0 to 30 », `default`, chemin libre.
        let valeurs = [
            ("upscaler_mode", "Ultra Quality"),
            ("gamma", "15"),
            ("grass_lod", "0.5"),
            ("exposure", "+0.25"),
            ("hud_scale", "75%"),
            ("frame_rate", "default"),
            ("pipeline_cache_dir", "cache-de-test/pipelines"),
        ];
        let application = appliquer(&chemin, &valeurs).unwrap();
        assert_eq!(application.cles_reecrites.len(), 6, "{:?}", application.cles_reecrites);
        assert_eq!(application.releve["pipeline_cache_dir"], "cache-de-test/pipelines");
        assert_eq!(application.releve["upscaler_mode"], "Ultra Quality");
        // Sans liste `Values:` au-dessus de la clé, la valeur n'est pas contrôlée (hors caractères interdits).
        assert!(reecrire(b"k = 1\n", &[("k", "n'importe")]).is_ok());
    }

    /// Le fichier a changé entre la lecture et l'écriture : rien n'est écrit, le temporaire est supprimé.
    #[test]
    fn reglages_change_pendant_ecriture() {
        let dossier = Temporaire::nouveau("change");
        let chemin = dossier.settings(b"k = 2\n");
        let erreur = ecrire_atomique(&chemin, b"k = 1\n", b"k = 3\n").unwrap_err();
        assert_eq!(erreur, ErreurReglages::ChangePendantEcriture { chemin: chemin.clone() });
        assert!(erreur.to_string().contains("a changé pendant l'écriture"));
        assert_eq!(fs::read(&chemin).unwrap(), b"k = 2\n");
        assert_eq!(dossier.fichiers(), [NOM_FICHIER]);
        ecrire_atomique(&chemin, b"k = 2\n", b"k = 3\n").unwrap();
        assert_eq!(fs::read(&chemin).unwrap(), b"k = 3\n");
        assert_eq!(dossier.fichiers(), [NOM_FICHIER]);
    }

    #[test]
    fn reglages_erreur_de_lecture_en_francais() {
        let dossier = Temporaire::nouveau("lecture");
        // Un dossier à la place du fichier : la lecture échoue autrement que par « introuvable ».
        let chemin = chemin_settings(&dossier.0);
        fs::create_dir_all(&chemin).unwrap();
        let erreur = appliquer(&chemin, &net()).unwrap_err();
        assert!(matches!(erreur, ErreurReglages::Lecture { .. }), "{erreur:?}");
        assert!(erreur.to_string().starts_with("Impossible de lire "), "{erreur}");
    }

    #[test]
    fn reglages_chemin_settings() {
        assert_eq!(
            chemin_settings(Path::new("donnees")),
            Path::new("donnees").join("7952987A").join("settings.ini")
        );
    }
}
