//! Bilan de fin de partie en vraies images/s (tâche T18, fonction 6 du par. 4.1).
//!
//! Port fidèle de `play-summary.py` du 10/12 (`summarize`, `display_of`, `text`, `add_history`), avec les fonctions
//! qu'il emprunte : `pacing` de `layer-fps.py`, `pace_blocks` et `window_from_lines` de `compare-layers.py` :
//! - entrée dans le monde à la première ligne d'images/s à 500 objets ou plus, mesure 30 s après ;
//! - blocs entre deux lignes de rythme (`times between presents over N frames` de larp, `frame times: N frames` de
//!   VIctory) ; un bloc de menu ou de pause (une ligne d'images/s à moins de 300 objets dans la seconde qui suit sa
//!   fin) est écarté et compté à part ;
//! - vraies images/s = images des blocs gardés / secondes des blocs gardés ; tenue des 30 (29,5 i/s ou plus),
//!   plus longue chute, blocs avec une image de 100 ms ou plus, pire image, objets par image, fenêtre, rendu DLSS
//!   et bascules Alt+Entrée ;
//! - fin de la partie (`card_lost` et `end_text`, ajoutés au script le 13/12) : la carte graphique perdue, d'après
//!   la règle unique du banc ([`REGLE_PERTE_CARTE`]), avec son code, le nombre de lignes et l'heure de la première ;
//!   le texte du bilan finit toujours par cette ligne.
//!
//! Comportements du script repris tels quels (relevés à T03) :
//! 1. une partie de plus de 2 min sans ligne de rythme donne « moins de 40 s dans le monde » ;
//! 2. une pire image de 99,9 ms s'affiche « 100 ms » sans compter de bloc à 100 ms ;
//! 3. tous les arrondis se font au pair le plus proche, comme `round` de Python (42,5 → 42 ; 12,5 % → 12 ;
//!    24,25 → 24,2), d'après la valeur binaire exacte ([`f64::round`] arrondirait 42,5 à 43) ;
//! 4. deux lignes de rythme à la même heure : la seconde donne les images et la pire image du bloc ;
//! 5. la moyenne des objets compte aussi les lignes d'images/s écrites après la dernière ligne de rythme ;
//! 6. les bascules Alt+Entrée sont comptées sans filtre d'heure ;
//! 7. au format VIctory, les blocs durent 1 s, mais le texte dit « blocs de 5 s ».
//!
//! Fidélité au chiffre près :
//! - les expressions régulières du script sont réécrites à la main (aucune crate regex), avec les classes Unicode
//!   de Python 3.12 (`\s`, `\d`, `str.isdigit`, NFKD) tirées de Python lui-même (module `unicode_python`) ;
//! - la somme des durées suit `sum` de Python 3.12 (compensation de Neumaier) ; les dates suivent `strptime`,
//!   `timedelta` et `strftime` ;
//! - le journal se lit comme `open(..., encoding="utf-8", errors="replace").readlines()` ([`lire_journal`]) ; un
//!   journal de plus de [`TAILLE_MAX_JOURNAL`] octets n'est pas lu ([`ErreurBilan::TropGros`]) : il serait chargé en
//!   entier en mémoire ;
//! - là où le script s'arrêterait sur une exception (date impossible, nombre illisible ou démesuré), [`resumer`]
//!   rend une [`ErreurBilan`].
//!
//! Le texte du bilan vient de `textes\fr.json` ([`texte_bilan`]), avec virgule décimale et espace insécable des
//! milliers. `parties.csv` garde le format machine du script ([`ajouter_historique`]) et respecte un en-tête ancien.
//! Le lanceur y ajoute par [`VerrouHistorique::ajouter_une_fois`] : sous un verrou entre lanceurs, jamais deux lignes
//! pour un même journal (colonne `log`, [`historique_contient`]), même quand une partie restée sans bilan est
//! rattrapée.
//!
//! Test d'acceptation : égalité exacte avec le champ `resultat` de chaque `tests\donnees\bilan\*.attendu.json`, et
//! avec `reel.attendu.json` sur le vrai journal quand la variable `JLVI_JOURNAL_REEL` en donne le chemin (il est lu
//! sur place, jamais copié).

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use serde_json::{Map, Value};

use crate::textes;

mod unicode_python;

/// Objets par image à partir desquels une ligne d'images/s marque l'entrée dans le monde (`WORLD_DRAWS`).
pub const OBJETS_ENTREE_MONDE: u64 = 500;
/// Secondes après l'entrée dans le monde où la mesure commence (`MEASURE_AFTER_S`).
pub const MESURE_APRES_S: i64 = 30;
/// Sous ce nombre d'objets par image, un bloc est un menu ou une pause (`MENU_DRAWS`).
pub const OBJETS_MENU: u64 = 300;
/// Un bloc tient les 30 i/s à partir de ce rythme (`HOLD_FPS` de `compare-layers.py`).
pub const TENUE_IPS: f64 = 29.5;
/// Pire image à partir de laquelle un bloc compte comme une saccade, en millisecondes.
pub const SACCADE_MS: f64 = 100.0;
/// Taille au-delà de laquelle un journal n'est pas lu pour un bilan, qui le charge en entier en mémoire : une partie
/// de plusieurs heures en écrit quelques Mo.
pub const TAILLE_MAX_JOURNAL: u64 = 256 * 1024 * 1024;
/// Colonnes de `parties.csv` : celles de `play-summary.py` (`HISTORY_FIELDS`), puis les quatre du lanceur.
pub const COLONNES_HISTORIQUE: [&str; 20] = [
    "log",
    "world_entered_utc",
    "measured_s",
    "real_fps",
    "block_median",
    "block_slowest",
    "hold30_pct",
    "blocks",
    "longest_drop_s",
    "blocks_with_100ms",
    "worst_frame_ms",
    "draws_mean",
    "menu_blocks",
    "window",
    "alt_enter",
    "render",
    "profil",
    "paquet_sha",
    "prereglage",
    "shaders_prets",
];

/// Borne haute des heures lues par [`rythme`] dans le bilan (`lf.pacing(lines, frm, "9999")`).
const JUSQUA_TOUT: &str = "9999";
/// Plus grand champ que lit le module `csv` de Python (`csv.field_size_limit()`).
const LIMITE_CHAMP_CSV: usize = 131_072;

// ----- résultats ------------------------------------------------------------------------------------------------

/// Une ligne de rythme (`lf.pacing`) : images depuis la ligne d'avant, médiane, 95e et 99e centiles, pire image (ms),
/// et heure de la ligne en secondes depuis le 01/01/2000 (fraction gardée).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LigneRythme {
    pub images: u128,
    pub mediane_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub pire_ms: f64,
    pub secondes: f64,
}

/// Un bloc entre deux lignes de rythme (`cl.pace_blocks`) : rythme, durée, début et fin (secondes depuis 2000).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlocRythme {
    pub ips: f64,
    pub duree_s: f64,
    pub debut_s: f64,
    pub fin_s: f64,
}

/// D'où vient la taille de la fenêtre (`window_from`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFenetre {
    /// La génération d'images nomme la fenêtre telle qu'elle est (`frame generation`).
    GenerationImages,
    /// Seule la création de la chaîne d'échange en donne la taille (`swap chain`) : un redimensionnement n'y est pas.
    ChaineEchange,
}

impl SourceFenetre {
    /// Valeur du script (`"frame generation"` ou `"swap chain"`).
    pub fn valeur_script(self) -> &'static str {
        match self {
            SourceFenetre::GenerationImages => "frame generation",
            SourceFenetre::ChaineEchange => "swap chain",
        }
    }
}

/// Affichage pendant la mesure (`display_of`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affichage {
    /// Dernière fenêtre jusqu'à la fin de la mesure (`window`), par exemple `1792x971`.
    pub fenetre: Option<String>,
    /// Présente si et seulement si `fenetre` l'est (`window_from`).
    pub source_fenetre: Option<SourceFenetre>,
    /// Toutes les bascules Alt+Entrée du journal, sans filtre d'heure (`alt_enter`).
    pub bascules_alt_entree: usize,
    /// Mode de la dernière bascule, sans accents comme dans le script (`display_last`), par exemple `Fenetre`.
    pub dernier_mode: Option<String>,
    /// Le même, tel que la couche l'a écrit (`Fenêtre`), pour le texte français.
    pub dernier_mode_ecrit: Option<String>,
    /// Dernière taille de rendu DLSS jusqu'à la fin de la mesure (`render`).
    pub rendu: Option<String>,
}

/// Chiffres d'une partie mesurée (les clés de `summarize` quand `real_fps` y est).
#[derive(Debug, Clone, PartialEq)]
pub struct Mesure {
    /// `measured_s` : secondes des blocs gardés, arrondies.
    pub secondes_mesurees: i64,
    /// `real_fps` : vraies images/s, à 2 décimales.
    pub vraies_ips: f64,
    /// `block_median` : médiane des blocs gardés, à 1 décimale.
    pub mediane_blocs: f64,
    /// `block_slowest` : bloc gardé le plus lent, à 1 décimale.
    pub bloc_plus_lent: f64,
    /// `hold30_pct` : part des blocs gardés à 29,5 i/s ou plus, en % entier.
    pub tenue_pct: i64,
    /// `held` : blocs gardés à 29,5 i/s ou plus.
    pub blocs_tenus: usize,
    /// `blocks` : blocs gardés.
    pub blocs: usize,
    /// `longest_drop_s` : plus longue suite de blocs sous 29,5 i/s, en secondes arrondies.
    pub plus_longue_chute_s: i64,
    /// `blocks_with_100ms` : blocs gardés avec une image de 100 ms ou plus.
    pub blocs_100ms: usize,
    /// `worst_frame_ms` : pire image des blocs gardés, arrondie.
    pub pire_image_ms: i64,
    /// `draws_mean` : objets par image en moyenne (lignes d'images/s à 300 objets ou plus depuis le début de la
    /// mesure, y compris après la dernière ligne de rythme), ou `None` sans telle ligne.
    pub objets_moyen: Option<i64>,
    /// `menu_blocks` : blocs de menu ou de pause écartés.
    pub blocs_menu: usize,
    /// Fenêtre, bascules et rendu.
    pub affichage: Affichage,
}

/// Perte de la carte graphique nommée par le journal (`card_loss` du script, 13/12) : la règle unique du banc
/// ([`REGLE_PERTE_CARTE`]) trouvée dans au moins une ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerteCarte {
    /// `code` : le texte que la règle reconnaît dans la première de ces lignes (`0x887A0005`, `DEVICE_REMOVED`…).
    pub code: String,
    /// `at` : heure UTC `HH:MM:SS` en tête de cette première ligne, ou vide si elle n'en a pas (une panique).
    pub heure_utc: String,
    /// `lines` : lignes du journal qui nomment la perte.
    pub lignes: usize,
}

/// Résultat de [`resumer`] : le dictionnaire de `summarize`.
#[derive(Debug, Clone, PartialEq)]
pub struct Resultat {
    /// `world_entered_utc` : heure UTC de l'entrée dans le monde (`AAAA-MM-JJTHH:MM:SS`), ou `None` (jeu fermé
    /// dans les menus).
    pub entree_monde_utc: Option<String>,
    /// Les chiffres, ou `None` (pas d'entrée dans le monde, ou aucun bloc à mesurer après le début de la mesure).
    pub mesure: Option<Mesure>,
    /// `card_lost` : la perte de la carte graphique, ou `None` (`{}`) si le journal n'en nomme aucune. Le script rend
    /// aussi `None` quand il ne peut pas lire sa règle dans `card-lost.sh` ; ici elle est fixée dans le code.
    pub perte_carte: Option<PerteCarte>,
}

impl Resultat {
    /// Le dictionnaire de `summarize` en JSON, mêmes clés et mêmes types (entier ou flottant) que le script.
    pub fn vers_json(&self) -> Value {
        let mut objet = Map::new();
        objet.insert(
            "world_entered_utc".into(),
            chaine_ou_null(self.entree_monde_utc.as_deref()),
        );
        if let Some(m) = &self.mesure {
            objet.insert("measured_s".into(), Value::from(m.secondes_mesurees));
            objet.insert("real_fps".into(), Value::from(m.vraies_ips));
            objet.insert("block_median".into(), Value::from(m.mediane_blocs));
            objet.insert("block_slowest".into(), Value::from(m.bloc_plus_lent));
            objet.insert("hold30_pct".into(), Value::from(m.tenue_pct));
            objet.insert("held".into(), Value::from(m.blocs_tenus));
            objet.insert("blocks".into(), Value::from(m.blocs));
            objet.insert("longest_drop_s".into(), Value::from(m.plus_longue_chute_s));
            objet.insert("blocks_with_100ms".into(), Value::from(m.blocs_100ms));
            objet.insert("worst_frame_ms".into(), Value::from(m.pire_image_ms));
            objet.insert("draws_mean".into(), m.objets_moyen.map_or(Value::Null, Value::from));
            objet.insert("menu_blocks".into(), Value::from(m.blocs_menu));
            let a = &m.affichage;
            objet.insert("window".into(), chaine_ou_null(a.fenetre.as_deref()));
            objet.insert("alt_enter".into(), Value::from(a.bascules_alt_entree));
            objet.insert("render".into(), chaine_ou_null(a.rendu.as_deref()));
            if let Some(source) = a.source_fenetre {
                objet.insert("window_from".into(), Value::from(source.valeur_script()));
            }
            if let Some(mode) = &a.dernier_mode {
                objet.insert("display_last".into(), Value::from(mode.as_str()));
            }
        }
        // Ajouté par summarize dans tous les cas, après les chiffres : {} sans perte.
        let mut perte = Map::new();
        if let Some(p) = &self.perte_carte {
            perte.insert("code".into(), Value::from(p.code.as_str()));
            perte.insert("at".into(), Value::from(p.heure_utc.as_str()));
            perte.insert("lines".into(), Value::from(p.lignes));
        }
        objet.insert("card_lost".into(), Value::Object(perte));
        Value::Object(objet)
    }
}

fn chaine_ou_null(valeur: Option<&str>) -> Value {
    valeur.map_or(Value::Null, Value::from)
}

/// Ce qui empêche un bilan.
#[derive(Debug)]
pub enum ErreurBilan {
    /// Le journal ne se lit pas (absent, droits…) : le script sort alors avec le code 2.
    Lecture(io::Error),
    /// Une ligne que le script ne saurait pas convertir (date impossible, nombre illisible ou trop long) : il
    /// s'arrêterait sur une exception. `numero` compte à partir de 1 ; `contenu` est la ligne, codes ANSI retirés.
    Ligne { numero: usize, contenu: String },
    /// Une heure calculée hors des années 1 à 9999 (début ou fin de la mesure) : le script s'arrêterait aussi.
    Calendrier { horodatage: String },
    /// Un chiffre du bilan infini ou démesuré (OverflowError du script) ; `champ` est sa clé (`worst_frame_ms`…).
    Demesure { champ: &'static str },
    /// Le journal dépasse [`TAILLE_MAX_JOURNAL`] (`maximum`) : il n'est pas lu.
    TropGros { taille: u64, maximum: u64 },
}

impl ErreurBilan {
    /// Texte français de l'erreur (`bilan.journal_illisible`, ou `bilan.journal_trop_gros`), pour le journal donné.
    pub fn texte(&self, journal: &str) -> String {
        if let ErreurBilan::TropGros { taille, maximum } = self {
            const MO: u64 = 1024 * 1024;
            return textes::texte_avec(
                "bilan.journal_trop_gros",
                &[
                    ("journal", journal),
                    (
                        "taille_mo",
                        &entier_fr(i64::try_from(taille.div_ceil(MO)).unwrap_or(i64::MAX)),
                    ),
                    ("limite_mo", &entier_fr(i64::try_from(maximum / MO).unwrap_or(i64::MAX))),
                ],
            );
        }
        let detail = match self {
            ErreurBilan::Lecture(e) => e.to_string(),
            ErreurBilan::Ligne { contenu, .. } => contenu.clone(),
            ErreurBilan::Calendrier { horodatage } => horodatage.clone(),
            ErreurBilan::Demesure { champ } => (*champ).to_string(),
            ErreurBilan::TropGros { .. } => String::new(),
        };
        textes::texte_avec("bilan.journal_illisible", &[("journal", journal), ("detail", &detail)])
    }
}

fn erreur_ligne(indice: usize, texte: &str) -> ErreurBilan {
    let contenu: String = texte.trim_end_matches(['\n', '\r']).chars().take(300).collect();
    ErreurBilan::Ligne {
        numero: indice + 1,
        contenu,
    }
}

// ----- lecture du journal ---------------------------------------------------------------------------------------

/// Lit un journal comme `open(chemin, encoding="utf-8", errors="replace").readlines()` : octets illisibles
/// remplacés par U+FFFD, BOM gardé, fins de ligne `\r\n` et `\r` changées en `\n`, chaque ligne avec son `\n`.
pub fn lire_journal(chemin: &Path) -> io::Result<Vec<String>> {
    lire_journal_borne(chemin, TAILLE_MAX_JOURNAL).map_err(|erreur| match erreur {
        ErreurBilan::Lecture(e) => e,
        autre => io::Error::new(io::ErrorKind::InvalidData, autre.texte(&chemin.display().to_string())),
    })
}

/// Comme [`lire_journal`], au plus `maximum` octets : un journal plus gros est refusé d'après sa taille, avant toute
/// lecture ([`ErreurBilan::TropGros`]), et la lecture s'arrête aussi à `maximum` si le fichier grossit entre-temps.
fn lire_journal_borne(chemin: &Path, maximum: u64) -> Result<Vec<String>, ErreurBilan> {
    let fichier = fs::File::open(chemin).map_err(ErreurBilan::Lecture)?;
    let taille = fichier.metadata().map_err(ErreurBilan::Lecture)?.len();
    if taille > maximum {
        return Err(ErreurBilan::TropGros { taille, maximum });
    }
    let mut octets = Vec::new();
    fichier
        .take(maximum.saturating_add(1))
        .read_to_end(&mut octets)
        .map_err(ErreurBilan::Lecture)?;
    if octets.len() as u64 > maximum {
        return Err(ErreurBilan::TropGros {
            taille: octets.len() as u64,
            maximum,
        });
    }
    Ok(decouper_lignes(&String::from_utf8_lossy(&octets)))
}

/// Découpe un texte en lignes comme la lecture en mode texte de Python (`\n`, `\r\n` et `\r` finissent une ligne,
/// rendue avec `\n`).
pub fn decouper_lignes(texte: &str) -> Vec<String> {
    let mut lignes = Vec::new();
    let mut courante = String::new();
    let mut caracteres = texte.chars().peekable();
    while let Some(c) = caracteres.next() {
        match c {
            '\r' | '\n' => {
                if c == '\r' && caracteres.peek() == Some(&'\n') {
                    caracteres.next();
                }
                courante.push('\n');
                lignes.push(std::mem::take(&mut courante));
            }
            _ => courante.push(c),
        }
    }
    if !courante.is_empty() {
        lignes.push(courante);
    }
    lignes
}

/// Lit le journal et en fait le bilan (le `main` du script sans `--history`).
pub fn bilan_du_journal(chemin: &Path) -> Result<Resultat, ErreurBilan> {
    let lignes = lire_journal_borne(chemin, TAILLE_MAX_JOURNAL)?;
    resumer(&lignes)
}

// ----- le bilan (summarize) -------------------------------------------------------------------------------------

/// Un bloc et ce que le bilan en garde : rythme, durée, ligne de rythme de sa fin (`by_end`), menu ou pause.
struct Bloc {
    ips: f64,
    duree: f64,
    ligne: LigneRythme,
    menu: bool,
}

/// Le bilan d'une partie (`summarize`) d'après les lignes de son journal (chacune avec sa fin de ligne, comme
/// [`lire_journal`] les rend).
pub fn resumer<S: AsRef<str>>(lignes: &[S]) -> Result<Resultat, ErreurBilan> {
    // summarize = _measure, plus card_lost dans tous les cas.
    let perte_carte = perte_de_carte(lignes);
    let Some((indice_entree, entree)) = entree_monde(lignes) else {
        return Ok(Resultat {
            entree_monde_utc: None,
            mesure: None,
            perte_carte,
        });
    };
    let secondes_entree = lire_horodatage(&entree)
        .ok_or_else(|| erreur_ligne(indice_entree, &sans_ansi(lignes[indice_entree].as_ref())))?;
    let depuis = ecrire_horodatage(secondes_entree + MESURE_APRES_S).ok_or_else(|| ErreurBilan::Calendrier {
        horodatage: entree.clone(),
    })?;
    let p = rythme(lignes, &depuis, JUSQUA_TOUT)?;
    // by_end = {x[5]: x for x in p} : à la même heure, la dernière ligne l'emporte.
    let mut par_fin: HashMap<u64, usize> = HashMap::new();
    for (k, ligne) in p.iter().enumerate() {
        par_fin.insert(cle_flottant(ligne.secondes), k);
    }
    let fl = lignes_ips(lignes, &depuis)?;
    let blocs: Vec<Bloc> = blocs_rythme(&p)
        .into_iter()
        .map(|b| Bloc {
            ips: b.ips,
            duree: b.duree_s,
            ligne: p[par_fin[&cle_flottant(b.fin_s)]],
            menu: fl
                .iter()
                .any(|&(s, d)| b.debut_s + 1.0 < s && s <= b.fin_s + 1.0 && d < u128::from(OBJETS_MENU)),
        })
        .collect();
    let gardes: Vec<&Bloc> = blocs.iter().filter(|b| !b.menu).collect();
    let sans_mesure = Resultat {
        entree_monde_utc: Some(entree),
        mesure: None,
        perte_carte,
    };
    if gardes.is_empty() {
        return Ok(sans_mesure);
    }

    let mut ips: Vec<f64> = gardes.iter().map(|b| b.ips).collect();
    ips.sort_by(f64::total_cmp);
    let tenus = ips.iter().filter(|&&f| f >= TENUE_IPS).count();
    let mut plus_longue = 0.0_f64;
    let mut chute = 0.0_f64;
    for b in &blocs {
        chute = if b.menu || b.ips >= TENUE_IPS {
            0.0
        } else {
            chute + b.duree
        };
        plus_longue = plus_longue.max(chute);
    }
    let objets_jeu: Vec<u128> = fl
        .iter()
        .map(|&(_, d)| d)
        .filter(|&d| d >= u128::from(OBJETS_MENU))
        .collect();
    let n = ips.len();
    let secondes = somme_python(gardes.iter().map(|b| b.duree));
    let images = gardes
        .iter()
        .try_fold(0_u128, |somme, b| somme.checked_add(b.ligne.images))
        .ok_or(ErreurBilan::Demesure { champ: "real_fps" })?;
    let mediane = if n % 2 == 1 {
        ips[n / 2]
    } else {
        (ips[n / 2 - 1] + ips[n / 2]) / 2.0
    };
    let pire = gardes.iter().map(|b| b.ligne.pire_ms).fold(f64::NEG_INFINITY, f64::max);
    let pire_image_ms = arrondi_entier(pire).ok_or(ErreurBilan::Demesure {
        champ: "worst_frame_ms",
    })?;
    let objets_moyen = if objets_jeu.is_empty() {
        None
    } else {
        // int / int de Python : le même flottant tant que la somme reste sous 2^53 (des milliards de parties).
        let somme = objets_jeu.iter().try_fold(0_u128, |s, &d| s.checked_add(d));
        let moyenne = somme.and_then(|s| arrondi_entier(s as f64 / objets_jeu.len() as f64));
        Some(moyenne.ok_or(ErreurBilan::Demesure { champ: "draws_mean" })?)
    };
    let fin = gardes
        .iter()
        .map(|b| b.ligne.secondes)
        .fold(f64::NEG_INFINITY, f64::max);
    let jusqua = horodatage_de_secondes(fin).ok_or_else(|| ErreurBilan::Calendrier {
        horodatage: depuis.clone(),
    })?;
    let mesure = Mesure {
        secondes_mesurees: arrondi_entier(secondes).ok_or(ErreurBilan::Demesure { champ: "measured_s" })?,
        vraies_ips: arrondi_python(images as f64 / secondes, 2),
        mediane_blocs: arrondi_python(mediane, 1),
        bloc_plus_lent: arrondi_python(ips[0], 1),
        tenue_pct: arrondi_entier((100 * tenus) as f64 / n as f64).unwrap_or(0),
        blocs_tenus: tenus,
        blocs: n,
        plus_longue_chute_s: arrondi_entier(plus_longue).ok_or(ErreurBilan::Demesure {
            champ: "longest_drop_s",
        })?,
        blocs_100ms: gardes.iter().filter(|b| b.ligne.pire_ms >= SACCADE_MS).count(),
        pire_image_ms,
        objets_moyen,
        blocs_menu: blocs.len() - gardes.len(),
        affichage: affichage(lignes, &jusqua),
    };
    Ok(Resultat {
        mesure: Some(mesure),
        ..sans_mesure
    })
}

/// Règle unique « la carte graphique a été perdue » du banc (`CARD_LOST_RE` de `bench\card-lost.sh`, relue par
/// `play-summary.py` du 13/12) : `0x887A000[4-7]|DEVICE_(REMOVED|HUNG|RESET)`, sensible à la casse. Réécrite à la main
/// dans [`perte_dans_la_ligne`] (aucune crate regex) ; ce texte sert aux tests et à la documentation.
pub const REGLE_PERTE_CARTE: &str = "0x887A000[4-7]|DEVICE_(REMOVED|HUNG|RESET)";

/// `card_loss` : la perte de la carte graphique d'après toutes les lignes du journal (codes de couleur compris, comme
/// le script les cherche), ou `None` si aucune ne la nomme.
fn perte_de_carte<S: AsRef<str>>(lignes: &[S]) -> Option<PerteCarte> {
    let mut premiere: Option<(&str, String)> = None;
    let mut nombre = 0;
    for brute in lignes {
        let ligne = brute.as_ref();
        if let Some(code) = perte_dans_la_ligne(ligne) {
            nombre += 1;
            if premiere.is_none() {
                premiere = Some((ligne, code.to_owned()));
            }
        }
    }
    let (ligne, code) = premiere?;
    Some(PerteCarte {
        code,
        heure_utc: heure_en_tete(&sans_ansi(ligne)).unwrap_or_default().to_owned(),
        lignes: nombre,
    })
}

/// `LOST.search(ligne).group(0)` : le premier texte, de gauche à droite, que reconnaît [`REGLE_PERTE_CARTE`]. Les deux
/// branches commencent par des caractères ASCII différents (`0` et `D`) : à une position donnée, une seule peut
/// convenir, et la recherche octet par octet trouve la même position que celle du script, caractère par caractère.
fn perte_dans_la_ligne(ligne: &str) -> Option<&str> {
    let octets = ligne.as_bytes();
    (0..octets.len()).find_map(|i| {
        let reste = &octets[i..];
        let longueur = if reste.starts_with(b"0x887A000") && matches!(reste.get(9), Some(b'4'..=b'7')) {
            10
        } else if let Some(suite) = reste.strip_prefix(b"DEVICE_") {
            7 + [&b"REMOVED"[..], b"HUNG", b"RESET"]
                .iter()
                .find(|mot| suite.starts_with(mot))?
                .len()
        } else {
            return None;
        };
        // Seuls des octets ASCII ont été reconnus : les bornes tombent entre deux caractères.
        ligne.get(i..i + longueur)
    })
}

/// `re.match(r"\s*\d{4}-\d\d-\d\dT(\d\d:\d\d:\d\d)", texte)` : l'heure `HH:MM:SS` de l'horodatage en tête de la
/// ligne (espaces de tête sautés), ou `None`.
fn heure_en_tete(texte: &str) -> Option<&str> {
    let debut = sauter(texte, 0, est_espace);
    let fin = debut + horodatage(&texte[debut..])?;
    // La date n'a que des chiffres et des tirets : le premier « T » est celui qui la sépare de l'heure.
    texte[debut..fin].split_once('T').map(|(_, heure)| heure)
}

/// Clé d'une heure dans `by_end` : les bits du flottant, -0,0 confondu avec 0,0 comme dans un dictionnaire Python.
fn cle_flottant(x: f64) -> u64 {
    if x == 0.0 { 0.0_f64.to_bits() } else { x.to_bits() }
}

/// `world_start` : (indice de la ligne, heure) de la première ligne d'images/s à 500 objets ou plus.
fn entree_monde<S: AsRef<str>>(lignes: &[S]) -> Option<(usize, String)> {
    for (k, brute) in lignes.iter().enumerate() {
        let texte = sans_ansi(brute.as_ref());
        if let Some(m) = ligne_ips(&texte) {
            // Un nombre trop long pour u128 reste un entier de Python, donc au-dessus du seuil.
            if entier_python(m.objets).is_none_or(|d| d >= u128::from(OBJETS_ENTREE_MONDE)) {
                return Some((k, m.horodatage.to_string()));
            }
        }
    }
    None
}

/// `fps_lines` : (heure en secondes depuis 2000 avec sa fraction, objets par image) des lignes d'images/s à partir
/// de `depuis`.
fn lignes_ips<S: AsRef<str>>(lignes: &[S], depuis: &str) -> Result<Vec<(f64, u128)>, ErreurBilan> {
    let mut sortie = Vec::new();
    for (k, brute) in lignes.iter().enumerate() {
        let texte = sans_ansi(brute.as_ref());
        let Some(m) = ligne_ips(&texte) else { continue };
        if m.horodatage < depuis {
            continue;
        }
        let erreur = || erreur_ligne(k, &texte);
        let secondes = lire_horodatage(m.horodatage).ok_or_else(erreur)?;
        let fraction = match fraction_apres_horodatage(&texte) {
            Some(f) => flottant_python(f).ok_or_else(erreur)?,
            None => 0.0,
        };
        let objets = entier_python(m.objets).ok_or_else(erreur)?;
        sortie.push((secondes as f64 + fraction, objets));
    }
    Ok(sortie)
}

/// `lf.pacing` : les lignes de rythme dont l'heure (texte `AAAA-MM-JJTHH:MM:SS`) est dans `[depuis, jusqua]`, en
/// comparaison de textes comme le script.
pub fn rythme<S: AsRef<str>>(lignes: &[S], depuis: &str, jusqua: &str) -> Result<Vec<LigneRythme>, ErreurBilan> {
    let mut sortie = Vec::new();
    for (k, brute) in lignes.iter().enumerate() {
        let texte = sans_ansi(brute.as_ref());
        let Some(m) = ligne_rythme_brute(&texte) else { continue };
        if !(depuis..=jusqua).contains(&m.horodatage) {
            continue;
        }
        let erreur = || erreur_ligne(k, &texte);
        let secondes = lire_horodatage(m.horodatage).ok_or_else(erreur)?;
        let images = entier_python(m.images).ok_or_else(erreur)?;
        let mut nombres = [0.0_f64; 4];
        for (n, t) in nombres.iter_mut().zip(m.nombres) {
            *n = flottant_python(t).ok_or_else(erreur)?;
        }
        let fraction = match m.fraction {
            Some(f) => flottant_python(f).ok_or_else(erreur)?,
            None => 0.0,
        };
        sortie.push(LigneRythme {
            images,
            mediane_ms: nombres[0],
            p95_ms: nombres[1],
            p99_ms: nombres[2],
            pire_ms: nombres[3],
            secondes: secondes as f64 + fraction,
        });
    }
    Ok(sortie)
}

/// `cl.pace_blocks` : un bloc par paire de lignes de rythme qui se suivent avec une heure croissante ; son rythme
/// est le nombre d'images de la seconde ligne divisé par le temps écoulé depuis la première.
pub fn blocs_rythme(p: &[LigneRythme]) -> Vec<BlocRythme> {
    (1..p.len())
        .filter(|&i| p[i].secondes > p[i - 1].secondes)
        .map(|i| {
            let duree = p[i].secondes - p[i - 1].secondes;
            BlocRythme {
                ips: p[i].images as f64 / duree,
                duree_s: duree,
                debut_s: p[i - 1].secondes,
                fin_s: p[i].secondes,
            }
        })
        .collect()
}

/// Le dernier bloc de 5 s d'un journal, même en cours d'écriture (partie en cours) : son rythme, et les objets par
/// image de la dernière ligne d'images/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DernierBloc {
    /// Images de la dernière ligne de rythme divisées par le temps écoulé depuis celle d'avant (comme
    /// [`blocs_rythme`]).
    pub ips: f64,
    pub objets: Option<u128>,
}

/// [`DernierBloc`] des lignes données (par exemple la fin du journal), ou `None` sans deux lignes de rythme d'heure
/// croissante. Une ligne illisible est sautée : rien n'arrête la lecture.
pub fn dernier_bloc<S: AsRef<str>>(lignes: &[S]) -> Option<DernierBloc> {
    let rythmes: Vec<LigneRythme> = lignes
        .iter()
        .filter_map(|ligne| rythme(std::slice::from_ref(ligne), "", JUSQUA_TOUT).ok())
        .flatten()
        .collect();
    let bloc = blocs_rythme(&rythmes).pop()?;
    let objets = lignes.iter().rev().find_map(|ligne| {
        let texte = sans_ansi(ligne.as_ref());
        ligne_ips(&texte).map(|m| entier_python(m.objets))
    });
    Some(DernierBloc {
        ips: bloc.ips,
        objets: objets.flatten(),
    })
}

/// `display_of` : fenêtre et rendu jusqu'à `jusqua`, et toutes les bascules Alt+Entrée.
fn affichage<S: AsRef<str>>(lignes: &[S], jusqua: &str) -> Affichage {
    let mut rendu = None;
    let mut bascules: Vec<String> = Vec::new();
    for brute in lignes {
        let texte = sans_ansi(brute.as_ref());
        if let Some(mode) = chercher_alt_entree(&texte) {
            bascules.push(mode.to_string());
            continue;
        }
        if apres(&texte, jusqua) {
            continue;
        }
        if let Some(r) = chercher_rendu(&texte) {
            rendu = Some(r.to_string());
        }
    }
    let fenetre = fenetre_des_lignes(lignes, Some(jusqua));
    let source_fenetre = fenetre.as_ref().map(|f| {
        // Seule la ligne de la génération d'images (« frames shown in a », lue avant le retrait des codes ANSI)
        // nomme la fenêtre telle qu'elle est.
        let nommees: Vec<&str> = lignes
            .iter()
            .map(|l| l.as_ref())
            .filter(|l| l.contains("frames shown in a"))
            .collect();
        if fenetre_des_lignes(&nommees, Some(jusqua)).as_ref() == Some(f) {
            SourceFenetre::GenerationImages
        } else {
            SourceFenetre::ChaineEchange
        }
    });
    let dernier_mode_ecrit = bascules.last().cloned();
    Affichage {
        fenetre,
        source_fenetre,
        bascules_alt_entree: bascules.len(),
        dernier_mode: dernier_mode_ecrit.as_deref().map(ascii_fr),
        dernier_mode_ecrit,
        rendu,
    }
}

/// `cl.window_from_lines` : `LxH` de la dernière ligne de fenêtre (`frames shown in a LxH window` ou
/// `swap chain: presenting to a window width=L height=H`), codes ANSI retirés ; avec `jusqua`, les lignes d'une
/// heure plus tardive sont écartées.
pub fn fenetre_des_lignes<S: AsRef<str>>(lignes: &[S], jusqua: Option<&str>) -> Option<String> {
    let mut fenetre = None;
    for brute in lignes {
        let texte = sans_ansi(brute.as_ref());
        if let Some(j) = jusqua
            && apres(&texte, j)
        {
            continue;
        }
        if let Some((l, h)) = chercher_fenetre_generation(&texte).or_else(|| chercher_fenetre_chaine(&texte)) {
            fenetre = Some(format!("{l}x{h}"));
        }
    }
    fenetre
}

/// `text[:4].isdigit() and text[:19] > until` : la ligne commence par une heure plus tardive que `jusqua`.
fn apres(texte: &str, jusqua: &str) -> bool {
    let mut vus = 0;
    for c in texte.chars().take(4) {
        if !est_chiffre_isdigit(c) {
            return false;
        }
        vus += 1;
    }
    if vus == 0 {
        return false;
    }
    let fin = texte.char_indices().nth(19).map_or(texte.len(), |(k, _)| k);
    &texte[..fin] > jusqua
}

// ----- lecture des lignes (les expressions régulières du script) ------------------------------------------------

/// `lf.ANSI.sub("", texte)` : retire les codes de couleur `ESC [ [0-9;]* m`.
fn sans_ansi(texte: &str) -> Cow<'_, str> {
    if !texte.contains('\u{1b}') {
        return Cow::Borrowed(texte);
    }
    let octets = texte.as_bytes();
    let mut sortie = Vec::with_capacity(octets.len());
    let mut i = 0;
    while i < octets.len() {
        if octets[i] == 0x1b && octets.get(i + 1) == Some(&b'[') {
            let mut j = i + 2;
            while j < octets.len() && (octets[j].is_ascii_digit() || octets[j] == b';') {
                j += 1;
            }
            if octets.get(j) == Some(&b'm') {
                i = j + 1;
                continue;
            }
        }
        sortie.push(octets[i]);
        i += 1;
    }
    // Seuls des octets ASCII entiers ont été retirés : le texte reste de l'UTF-8 valide.
    Cow::Owned(String::from_utf8(sortie).unwrap_or_default())
}

/// Le caractère à la position `i` (en octets) et la position suivante.
fn caractere(t: &str, i: usize) -> Option<(char, usize)> {
    t.get(i..)?.chars().next().map(|c| (c, i + c.len_utf8()))
}

/// Avance tant que les caractères sont de la classe (motif `X*`).
fn sauter(t: &str, mut i: usize, classe: impl Fn(char) -> bool) -> usize {
    while let Some((c, j)) = caractere(t, i) {
        if !classe(c) {
            break;
        }
        i = j;
    }
    i
}

/// Motif `X+` : au moins un caractère de la classe, puis tous ceux qui suivent.
fn au_moins_un(t: &str, i: usize, classe: impl Fn(char) -> bool) -> Option<usize> {
    let j = sauter(t, i, classe);
    (j > i).then_some(j)
}

fn litteral(t: &str, i: usize, lit: &str) -> Option<usize> {
    t.get(i..)?.starts_with(lit).then(|| i + lit.len())
}

fn non_espace(c: char) -> bool {
    !est_espace(c)
}

fn nombre_ou_point(c: char) -> bool {
    c == '.' || est_decimal(c)
}

/// `^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d` : fin de l'heure en tête de ligne.
fn horodatage(t: &str) -> Option<usize> {
    let mut i = 0;
    for &forme in b"dddd-dd-ddTdd:dd:dd" {
        let (c, j) = caractere(t, i)?;
        let bon = if forme == b'd' {
            est_decimal(c)
        } else {
            c == char::from(forme)
        };
        if !bon {
            return None;
        }
        i = j;
    }
    Some(i)
}

/// `(\.\d+)?` juste après l'heure (`FRACTION` du script, et le groupe 2 de `lf.PACE`).
fn fraction_apres_horodatage(t: &str) -> Option<&str> {
    let debut = horodatage(t)?;
    let chiffres = litteral(t, debut, ".")?;
    au_moins_un(t, chiffres, est_decimal).map(|fin| &t[debut..fin])
}

/// `\S*\s+INFO\s+` après l'heure, puis `\S+` suivi de `suite` (qui finit par une espace) : position après `suite`.
///
/// `\S+` prend toute la suite de caractères non blancs, et seule sa fin peut porter `suite` sans l'espace finale.
fn entete_info(t: &str, apres_heure: usize, suite: &str) -> Option<usize> {
    let mut i = sauter(t, apres_heure, non_espace);
    i = au_moins_un(t, i, est_espace)?;
    i = litteral(t, i, "INFO")?;
    i = au_moins_un(t, i, est_espace)?;
    let fin_jeton = sauter(t, i, non_espace);
    let corps = &suite.as_bytes()[..suite.len() - 1];
    let debut_corps = fin_jeton.checked_sub(corps.len())?;
    let octets = t.as_bytes();
    let bon = debut_corps > i && &octets[debut_corps..fin_jeton] == corps && octets.get(fin_jeton) == Some(&b' ');
    bon.then_some(fin_jeton + 1)
}

/// Une ligne d'images/s (`lf.LINE`) : son heure (groupe 1), ses images/s (groupe 2) et ses objets par image (groupe 4).
struct LigneIps<'a> {
    horodatage: &'a str,
    ips: &'a str,
    objets: &'a str,
}

/// Une ligne d'images/s de la couche, relue pour le rapport du Lab ([`crate::rapport_lab`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LigneParSeconde {
    /// Heure de la ligne en secondes depuis le 01/01/2000, fraction gardée.
    pub secondes: f64,
    /// Images par seconde.
    pub ips: f64,
    /// Objets dessinés par image.
    pub objets: u64,
}

/// La ligne d'images/s de la couche (`… INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (…), 2400 draws/frame…`), codes
/// ANSI retirés ; `None` pour toute autre ligne ou une ligne dont un nombre ne se lit pas.
pub fn ligne_par_seconde(ligne: &str) -> Option<LigneParSeconde> {
    let texte = sans_ansi(ligne);
    let m = ligne_ips(&texte)?;
    let fraction = match fraction_apres_horodatage(&texte) {
        Some(f) => flottant_python(f)?,
        None => 0.0,
    };
    Some(LigneParSeconde {
        secondes: lire_horodatage(m.horodatage)? as f64 + fraction,
        ips: flottant_python(m.ips).filter(|ips| ips.is_finite())?,
        objets: m.objets.parse().unwrap_or(u64::MAX),
    })
}

/// Secondes depuis le 01/01/2000 d'une heure `AAAA-MM-JJTHH:MM:SS` (suivie ou non d'une fraction et de `Z`), comme les
/// lignes de la couche et les marques de JLVI l'écrivent ; `None` si elle ne se lit pas.
pub fn secondes_de_l_horodatage(texte: &str) -> Option<i64> {
    let texte = sans_ansi(texte.trim());
    let fin = horodatage(&texte)?;
    lire_horodatage(&texte[..fin])
}

/// `lf.LINE.match` : `^(heure)\S*\s+INFO\s+\S+::host: ([\d.]+) fps, ([\d.]+) ms/frame \(.*?\), (\d+) draws/frame`.
fn ligne_ips(t: &str) -> Option<LigneIps<'_>> {
    let fin_heure = horodatage(t)?;
    let mut i = entete_info(t, fin_heure, "::host: ")?;
    let debut_ips = i;
    i = au_moins_un(t, i, nombre_ou_point)?;
    let ips = &t[debut_ips..i];
    i = litteral(t, i, " fps, ")?;
    i = au_moins_un(t, i, nombre_ou_point)?;
    i = litteral(t, i, " ms/frame (")?;
    // `.*?\), (\d+) draws/frame` : la première « ), » suivie d'un nombre et de « draws/frame », sans passer une fin
    // de ligne (`.` ne la prend pas).
    let limite = t[i..].find('\n').map_or(t.len(), |k| i + k);
    let mut k = i;
    while let Some(p) = t[k..limite].find("), ") {
        let debut = k + p + 3;
        if let Some(fin) = au_moins_un(t, debut, est_decimal)
            && litteral(t, fin, " draws/frame").is_some()
        {
            return Some(LigneIps {
                horodatage: &t[..fin_heure],
                ips,
                objets: &t[debut..fin],
            });
        }
        k += p + 1;
    }
    None
}

/// Un morceau de motif fixe : texte exact, ou groupe `(\d+)`, `([\d.]+)`, `[\d.]+` (non gardé).
enum Pas {
    Texte(&'static str),
    Entier,
    Nombre,
    NombreIgnore,
}

/// Suit les morceaux à partir de `i` ; chaque groupe prend tous les caractères de sa classe (le texte qui le suit
/// commence toujours par un autre caractère, ou rien ne le suit). Rend les groupes gardés.
fn suivre<'a>(t: &'a str, mut i: usize, pas: &[Pas]) -> Option<Vec<&'a str>> {
    let mut groupes = Vec::new();
    for morceau in pas {
        match morceau {
            Pas::Texte(lit) => i = litteral(t, i, lit)?,
            Pas::Entier => {
                let fin = au_moins_un(t, i, est_decimal)?;
                groupes.push(&t[i..fin]);
                i = fin;
            }
            Pas::Nombre | Pas::NombreIgnore => {
                let fin = au_moins_un(t, i, nombre_ou_point)?;
                if matches!(morceau, Pas::Nombre) {
                    groupes.push(&t[i..fin]);
                }
                i = fin;
            }
        }
    }
    Some(groupes)
}

/// Ligne de rythme de larp (première branche de `lf.PACE`).
const RYTHME_LARP: &[Pas] = &[
    Pas::Texte("times between presents over "),
    Pas::Entier,
    Pas::Texte(" frames: shortest "),
    Pas::NombreIgnore,
    Pas::Texte(" ms, median "),
    Pas::Nombre,
    Pas::Texte(", 95th percentile "),
    Pas::Nombre,
    Pas::Texte(", 99th "),
    Pas::Nombre,
    Pas::Texte(", longest "),
    Pas::Nombre,
];

/// Ligne de rythme de VIctory (seconde branche de `lf.PACE`).
const RYTHME_VICTORY: &[Pas] = &[
    Pas::Texte("frame times: "),
    Pas::Entier,
    Pas::Texte(" frames, median "),
    Pas::Nombre,
    Pas::Texte(" ms, p95 "),
    Pas::Nombre,
    Pas::Texte(", p99 "),
    Pas::Nombre,
    Pas::Texte(", longest "),
    Pas::Nombre,
];

/// Une ligne de rythme avant conversion : heure, fraction, images, puis médiane, 95e, 99e et pire image.
struct LigneRythmeBrute<'a> {
    horodatage: &'a str,
    fraction: Option<&'a str>,
    images: &'a str,
    nombres: [&'a str; 4],
}

/// `lf.PACE.match` : `^(heure)(\.\d+)?\S*\s+INFO\s+\S+: (?:times between presents…|frame times…)`.
fn ligne_rythme_brute(t: &str) -> Option<LigneRythmeBrute<'_>> {
    let fin_heure = horodatage(t)?;
    let fraction = fraction_apres_horodatage(t);
    let apres_fraction = fin_heure + fraction.map_or(0, str::len);
    let i = entete_info(t, apres_fraction, ": ")?;
    let g = suivre(t, i, RYTHME_LARP).or_else(|| suivre(t, i, RYTHME_VICTORY))?;
    Some(LigneRythmeBrute {
        horodatage: &t[..fin_heure],
        fraction,
        images: g[0],
        nombres: [g[1], g[2], g[3], g[4]],
    })
}

/// Première occurrence de `prefixe` suivie des morceaux `pas` (motif cherché n'importe où, comme `re.search`).
fn chercher<'a>(t: &'a str, prefixe: &str, pas: &[Pas]) -> Option<Vec<&'a str>> {
    t.match_indices(prefixe)
        .find_map(|(p, _)| suivre(t, p + prefixe.len(), pas))
}

/// `RENDER.search` : `feature made render=(\d+x\d+)`.
fn chercher_rendu(t: &str) -> Option<&str> {
    const PREFIXE: &str = "feature made render=";
    t.match_indices(PREFIXE).find_map(|(p, _)| {
        let debut = p + PREFIXE.len();
        let g = suivre(t, debut, &[Pas::Entier, Pas::Texte("x"), Pas::Entier])?;
        Some(&t[debut..debut + g[0].len() + 1 + g[1].len()])
    })
}

/// `WINDOW_SHOWN.search` : `frames shown in a (\d+)x(\d+) window`.
fn chercher_fenetre_generation(t: &str) -> Option<(&str, &str)> {
    chercher(
        t,
        "frames shown in a ",
        &[Pas::Entier, Pas::Texte("x"), Pas::Entier, Pas::Texte(" window")],
    )
    .map(|g| (g[0], g[1]))
}

/// `WINDOW_SWAP.search` : `swap chain: presenting to a window width=(\d+) height=(\d+)`.
fn chercher_fenetre_chaine(t: &str) -> Option<(&str, &str)> {
    chercher(
        t,
        "swap chain: presenting to a window width=",
        &[Pas::Entier, Pas::Texte(" height="), Pas::Entier],
    )
    .map(|g| (g[0], g[1]))
}

/// `ALT_ENTER.search` : `Alt\+Enter: display_mode -> (.+?) \(kept` (le mode, au moins un caractère, jusqu'à la
/// première « (kept », sans passer une fin de ligne).
fn chercher_alt_entree(t: &str) -> Option<&str> {
    const PREFIXE: &str = "Alt+Enter: display_mode -> ";
    t.match_indices(PREFIXE).find_map(|(p, _)| {
        let debut = p + PREFIXE.len();
        let limite = t[debut..].find('\n').map_or(t.len(), |k| debut + k);
        let (_, apres_premier) = caractere(t, debut).filter(|&(c, _)| c != '\n')?;
        t[apres_premier..limite]
            .find(" (kept")
            .map(|k| &t[debut..apres_premier + k])
    })
}

// ----- classes de caractères et nombres de Python ---------------------------------------------------------------

/// `\s` de Python (et `str.isspace`).
fn est_espace(c: char) -> bool {
    unicode_python::ESPACES.binary_search(&u32::from(c)).is_ok()
}

/// Indice de la plage qui contient `code`.
fn plage(plages: &[(u32, u32)], code: u32) -> Option<usize> {
    let k = plages.partition_point(|&(debut, _)| debut <= code).checked_sub(1)?;
    (code <= plages[k].1).then_some(k)
}

/// Valeur d'un chiffre de `\d` (chiffre décimal de n'importe quelle écriture), comme `int()` la lit.
fn valeur_decimale(c: char) -> Option<u32> {
    if c.is_ascii() {
        return c.to_digit(10);
    }
    let code = u32::from(c);
    plage(unicode_python::DECIMAUX, code).map(|k| (code - unicode_python::DECIMAUX[k].0) % 10)
}

fn est_decimal(c: char) -> bool {
    valeur_decimale(c).is_some()
}

/// `str.isdigit` de Python (chiffres décimaux, exposants, chiffres cerclés…).
fn est_chiffre_isdigit(c: char) -> bool {
    plage(unicode_python::CHIFFRES_ISDIGIT, u32::from(c)).is_some()
}

/// `int(texte)` pour un texte de chiffres `\d` ; `None` au-delà de u128.
fn entier_python(texte: &str) -> Option<u128> {
    let mut valeur: u128 = 0;
    for c in texte.chars() {
        valeur = valeur.checked_mul(10)?.checked_add(u128::from(valeur_decimale(c)?))?;
    }
    Some(valeur)
}

/// `float(texte)` pour un texte de chiffres `\d` et de points : `None` là où Python lève ValueError (`.`, `1.2.3`).
/// Python et Rust arrondissent tous deux correctement, et rendent l'infini au-delà du plus grand flottant.
fn flottant_python(texte: &str) -> Option<f64> {
    let mut ascii = String::with_capacity(texte.len() + 2);
    let (mut points, mut chiffres) = (0, 0);
    for c in texte.chars() {
        if c == '.' {
            points += 1;
            ascii.push('.');
        } else {
            ascii.push(char::from_digit(valeur_decimale(c)?, 10)?);
            chiffres += 1;
        }
    }
    if points > 1 || chiffres == 0 {
        return None;
    }
    if ascii.starts_with('.') {
        ascii.insert(0, '0');
    }
    if ascii.ends_with('.') {
        ascii.push('0');
    }
    ascii.parse().ok()
}

/// `ascii_fr` : NFKD puis caractères ASCII seulement (`Plein écran` → `Plein ecran`, `Fenêtre` → `Fenetre`).
pub fn ascii_fr(texte: &str) -> String {
    let table = unicode_python::NFKD_ASCII;
    let mut sortie = String::with_capacity(texte.len());
    for c in texte.chars() {
        if c.is_ascii() {
            sortie.push(c);
            continue;
        }
        let code = u32::from(c);
        let k = table.partition_point(|&(debut, ..)| debut <= code);
        if let Some(&(debut, fin, remplacement, suite)) = k.checked_sub(1).map(|k| &table[k])
            && code <= fin
        {
            if suite {
                let premier = remplacement.chars().next().map_or(0, u32::from);
                sortie.extend(char::from_u32(premier + code - debut));
            } else {
                sortie.push_str(remplacement);
            }
        }
    }
    sortie
}

/// `sum` de Python 3.12 sur des flottants (somme compensée de Neumaier), partie de l'entier 0.
fn somme_python(valeurs: impl IntoIterator<Item = f64>) -> f64 {
    let mut valeurs = valeurs.into_iter();
    let Some(premiere) = valeurs.next() else { return 0.0 };
    let mut somme = 0.0 + premiere;
    let mut compensation = 0.0_f64;
    for x in valeurs {
        let t = somme + x;
        if somme.abs() >= x.abs() {
            compensation += (somme - t) + x;
        } else {
            compensation += (x - t) + somme;
        }
        somme = t;
    }
    if compensation != 0.0 && compensation.is_finite() {
        somme += compensation;
    }
    somme
}

/// `round(x)` de Python : entier le plus proche, au pair pour une moitié exacte ; `None` pour un infini ou au-delà
/// de i64 (Python lèverait OverflowError, ou rendrait un entier démesuré).
fn arrondi_entier(x: f64) -> Option<i64> {
    let r = x.round_ties_even();
    // 2^63 s'écrit exactement en f64 : tout r plus petit en valeur absolue tient dans un i64.
    (r.is_finite() && r.abs() < 9_223_372_036_854_775_808.0).then_some(r as i64)
}

/// `round(x, chiffres)` de Python : arrondi de la valeur binaire exacte à `chiffres` décimales, au pair pour une
/// moitié exacte (24,25 → 24,2 ; 2,675 → 2,67 car 2,675 vaut en fait 2,67499…), puis retour au flottant le plus
/// proche du résultat décimal.
fn arrondi_python(x: f64, chiffres: u32) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let bits = x.abs().to_bits();
    let exposant_biaise = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1_u64 << 52) - 1);
    let (mantisse, exposant) = if exposant_biaise == 0 {
        (fraction, -1074)
    } else {
        (fraction | (1_u64 << 52), exposant_biaise - 1075)
    };
    if exposant >= 0 {
        return x; // un entier : rien après la virgule
    }
    let decalage = exposant.unsigned_abs();
    let n = u128::from(mantisse) * 10_u128.pow(chiffres); // < 2^60 pour 2 chiffres
    let q = if decalage >= 64 {
        0 // n < 2^60 < 2^(decalage - 1) : moins d'une demie
    } else {
        let q0 = n >> decalage;
        let reste = n & ((1_u128 << decalage) - 1);
        let demi = 1_u128 << (decalage - 1);
        if reste > demi || (reste == demi && q0 & 1 == 1) {
            q0 + 1
        } else {
            q0
        }
    };
    let valeur: f64 = format!("{q}e-{chiffres}").parse().unwrap_or(0.0);
    valeur.copysign(x)
}

/// `repr(x)` de Python : chiffres les plus courts qui redonnent le flottant, exposant hors de [1e-4, 1e16[.
fn repr_python(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let scientifique = format!("{x:e}"); // « -2.446e1 » : les chiffres les plus courts
    let (mantisse, exposant) = scientifique.split_once('e').unwrap_or((&scientifique, "0"));
    let exposant: i32 = exposant.parse().unwrap_or(0);
    let (signe, mantisse) = mantisse.strip_prefix('-').map_or(("", mantisse), |m| ("-", m));
    let chiffres: String = mantisse.chars().filter(char::is_ascii_digit).collect();
    let point = exposant + 1; // position de la virgule dans `chiffres`
    let corps = if point > -4 && point <= 16 {
        let point_u = point.unsigned_abs() as usize;
        if point <= 0 {
            format!("0.{}{chiffres}", "0".repeat(point_u))
        } else if point_u >= chiffres.len() {
            format!("{chiffres}{}.0", "0".repeat(point_u - chiffres.len()))
        } else {
            format!("{}.{}", &chiffres[..point_u], &chiffres[point_u..])
        }
    } else {
        let reste = if chiffres.len() > 1 {
            format!(".{}", &chiffres[1..])
        } else {
            String::new()
        };
        let signe_exposant = if exposant < 0 { '-' } else { '+' };
        format!(
            "{}{reste}e{signe_exposant}{:02}",
            &chiffres[..1],
            exposant.unsigned_abs()
        )
    };
    format!("{signe}{corps}")
}

// ----- dates (strptime, strftime, timedelta) --------------------------------------------------------------------

/// Jours depuis le 01/01/1970 du calendrier grégorien proleptique.
fn jours_depuis_civil(annee: i64, mois: i64, jour: i64) -> i64 {
    let a = if mois <= 2 { annee - 1 } else { annee };
    let ere = a.div_euclid(400);
    let annee_ere = a - ere * 400;
    let mois_mars = (mois + 9) % 12;
    let jour_annee = (153 * mois_mars + 2) / 5 + jour - 1;
    let jour_ere = annee_ere * 365 + annee_ere / 4 - annee_ere / 100 + jour_annee;
    ere * 146_097 + jour_ere - 719_468
}

fn civil_depuis_jours(jours: i64) -> (i64, i64, i64) {
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let jour_ere = z - ere * 146_097;
    let annee_ere = (jour_ere - jour_ere / 1460 + jour_ere / 36_524 - jour_ere / 146_096) / 365;
    let jour_annee = jour_ere - (365 * annee_ere + annee_ere / 4 - annee_ere / 100);
    let mois_mars = (5 * jour_annee + 2) / 153;
    let jour = jour_annee - (153 * mois_mars + 2) / 5 + 1;
    let mois = if mois_mars < 10 { mois_mars + 3 } else { mois_mars - 9 };
    (ere * 400 + annee_ere + i64::from(mois <= 2), mois, jour)
}

fn jours_du_mois(annee: i64, mois: i64) -> i64 {
    match mois {
        2 if annee % 4 == 0 && (annee % 100 != 0 || annee % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Jours du 01/01/1970 au 01/01/2000.
const JOURS_2000: i64 = 10_957;

/// `datetime.strptime(h, "%Y-%m-%dT%H:%M:%S")` moins le 01/01/2000, en secondes, pour une heure déjà de la forme
/// `\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d`. Suit les motifs de `_strptime` (le mois, le jour, l'heure, les minutes et les
/// secondes commencent par un chiffre ASCII) et les refus de `datetime` (année 0, 31 avril, seconde 60…).
fn lire_horodatage(h: &str) -> Option<i64> {
    let c: Vec<char> = h.chars().collect();
    if c.len() != 19 {
        return None;
    }
    let v = |k: usize| valeur_decimale(c[k]).map(i64::from);
    let ascii = |k: usize| i64::from(u32::from(c[k]) - u32::from('0'));
    let annee = ((v(0)? * 10 + v(1)?) * 10 + v(2)?) * 10 + v(3)?;
    let mois = match (c[5], c[6]) {
        ('1', '0'..='2') | ('0', '1'..='9') => ascii(5) * 10 + ascii(6),
        _ => return None,
    };
    let jour = match (c[8], c[9]) {
        ('3', '0' | '1') | ('0', '1'..='9') => ascii(8) * 10 + ascii(9),
        ('1' | '2', x) if est_decimal(x) => ascii(8) * 10 + v(9)?,
        _ => return None,
    };
    let heure = match (c[11], c[12]) {
        ('2', '0'..='3') => 20 + ascii(12),
        ('0' | '1', x) if est_decimal(x) => ascii(11) * 10 + v(12)?,
        _ => return None,
    };
    let minute = match (c[14], c[15]) {
        ('0'..='5', x) if est_decimal(x) => ascii(14) * 10 + v(15)?,
        _ => return None,
    };
    // « 6[01] » passe le motif de %S, mais datetime refuse les secondes 60 et 61.
    let seconde = match (c[17], c[18]) {
        ('0'..='5', x) if est_decimal(x) => ascii(17) * 10 + v(18)?,
        _ => return None,
    };
    if annee < 1 || jour > jours_du_mois(annee, mois) {
        return None;
    }
    Some((jours_depuis_civil(annee, mois, jour) - JOURS_2000) * 86_400 + heure * 3600 + minute * 60 + seconde)
}

/// `strftime("%Y-%m-%dT%H:%M:%S")` d'une heure en secondes depuis le 01/01/2000 ; `None` hors des années 1 à 9999
/// (OverflowError de Python).
fn ecrire_horodatage(secondes: i64) -> Option<String> {
    let (annee, mois, jour) = civil_depuis_jours(JOURS_2000 + secondes.div_euclid(86_400));
    let dans_le_jour = secondes.rem_euclid(86_400);
    (1..=9999).contains(&annee).then(|| {
        format!(
            "{annee:04}-{mois:02}-{jour:02}T{:02}:{:02}:{:02}",
            dans_le_jour / 3600,
            dans_le_jour / 60 % 60,
            dans_le_jour % 60
        )
    })
}

/// `(datetime(2000, 1, 1) + timedelta(seconds=x)).strftime(FMT)` : `timedelta` ramène x à la microseconde (au pair
/// pour une moitié exacte, à sa façon), puis `strftime` tronque à la seconde.
fn horodatage_de_secondes(x: f64) -> Option<String> {
    if !x.is_finite() || x.abs() >= 1e15 {
        return None;
    }
    // accum() de _datetimemodule.c : partie entière exacte, partie fractionnaire en flottant.
    let partie_entiere = x.trunc();
    let fraction = x - partie_entiere;
    let mut micro = partie_entiere as i128 * 1_000_000;
    let mut reste = 0.0_f64;
    if fraction != 0.0 {
        let d = 1_000_000.0 * fraction;
        let entiere = d.trunc();
        micro += entiere as i128;
        reste = d - entiere;
    }
    if reste != 0.0 {
        let mut entier = reste.round(); // round() de C : moitié loin de zéro
        if (entier - reste).abs() == 0.5 {
            let impair = (micro & 1) as f64;
            entier = 2.0 * ((reste + impair) * 0.5).round() - impair;
        }
        micro += entier as i128;
    }
    ecrire_horodatage(i64::try_from(micro.div_euclid(1_000_000)).ok()?)
}

// ----- texte du bilan -------------------------------------------------------------------------------------------

/// `os.path.basename` de Windows (`ntpath`) : ce qui suit le lecteur, la racine et le dernier `\` ou `/`.
pub fn nom_de_base(chemin: &str) -> &str {
    let reste = &chemin[racine_ntpath(chemin)..];
    reste.rfind(['\\', '/']).map_or(reste, |k| &reste[k + 1..])
}

/// Longueur (en octets) du lecteur et de la racine selon `ntpath.splitroot` de Python 3.12.
fn racine_ntpath(p: &str) -> usize {
    let normal = p.replace('/', "\\");
    let o = normal.as_bytes();
    if o.first() == Some(&b'\\') {
        if o.get(1) != Some(&b'\\') {
            return 1;
        }
        // UNC (\\serveur\partage, \\?\UNC\serveur\partage) ou périphérique (\\.\nom) : deux morceaux après le préfixe.
        let debut = if normal.get(..8).is_some_and(|d| d.eq_ignore_ascii_case("\\\\?\\UNC\\")) {
            8
        } else {
            2
        };
        let Some(k) = normal[debut..].find('\\').map(|k| debut + k) else {
            return p.len();
        };
        let Some(k2) = normal[k + 1..].find('\\').map(|x| k + 1 + x) else {
            return p.len();
        };
        return k2 + 1;
    }
    let mut caracteres = p.char_indices();
    match (caracteres.next(), caracteres.next()) {
        (Some(_), Some((k, ':'))) => {
            let apres = k + 1;
            if o.get(apres) == Some(&b'\\') { apres + 1 } else { apres }
        }
        _ => 0,
    }
}

/// Nombre tel que le script l'écrit (`repr`), mis en forme dans la langue des textes ([`crate::nombres`]) :
/// 24.46 → « 24,46 » ou « 24.46 » ; 25.0 → « 25,0 » ; 1234.5 → « 1 234,5 » ou « 1,234.5 ». Pour l'affichage
/// seulement : `parties.csv` et le JSON gardent `repr` tel quel.
pub fn nombre_fr(x: f64) -> String {
    crate::nombres::nombre(&repr_python(x))
}

/// Entier mis en forme dans la langue des textes : 2671 → « 2 671 » ou « 2,671 ».
pub fn entier_fr(n: i64) -> String {
    crate::nombres::entier(n)
}

fn entier_usize_fr(n: usize) -> String {
    crate::nombres::entier(n)
}

/// Clés de `fr.json` que ce module utilise (vérifiées par les tests).
pub const CLES_TEXTE: &[&str] = &[
    "bilan.titre",
    "bilan.temps_mesure",
    "bilan.vraies_ips",
    "bilan.tenue",
    "bilan.saccades.un",
    "bilan.saccades.plusieurs",
    "bilan.objets",
    "bilan.objets_non_notes",
    "bilan.affichage.ligne",
    "bilan.affichage.separateur",
    "bilan.affichage.fenetre",
    "bilan.affichage.fenetre_creation",
    "bilan.affichage.fenetre_non_notee",
    "bilan.affichage.bascules.aucune",
    "bilan.affichage.bascules.un",
    "bilan.affichage.bascules.plusieurs",
    "bilan.affichage.rendu",
    "bilan.menu_ecartes.un",
    "bilan.menu_ecartes.plusieurs",
    "bilan.pas_de_monde",
    "bilan.trop_court",
    "bilan.fin.aucune_perte",
    "bilan.fin.carte_perdue.un",
    "bilan.fin.carte_perdue.plusieurs",
    "bilan.fin.carte_perdue.un_heure",
    "bilan.fin.carte_perdue.plusieurs_heure",
    "bilan.journal_illisible",
    "unite.minutes_secondes",
];

/// Texte français du bilan (`text` du script), une entrée par ligne : le titre, puis les détails (sans retrait :
/// l'interface les met en forme), et toujours en dernier la fin de la partie ([`texte_fin`]). `journal` est le
/// chemin ou le nom du journal ; seul son nom est cité. Le singulier vaut pour 0 et 1, comme dans le script.
pub fn texte_bilan(journal: &str, r: &Resultat) -> Vec<String> {
    let nom = nom_de_base(journal);
    if r.entree_monde_utc.as_deref().is_none_or(str::is_empty) {
        return vec![
            textes::texte_avec("bilan.pas_de_monde", &[("journal", nom)]),
            texte_fin(r),
        ];
    }
    let Some(m) = &r.mesure else {
        let min_s = (MESURE_APRES_S + 10).to_string();
        return vec![
            textes::texte_avec("bilan.trop_court", &[("journal", nom), ("min_s", &min_s)]),
            texte_fin(r),
        ];
    };
    let duree = textes::texte_avec(
        "unite.minutes_secondes",
        &[
            ("minutes", &entier_fr(m.secondes_mesurees.div_euclid(60))),
            ("secondes", &format!("{:02}", m.secondes_mesurees.rem_euclid(60))),
        ],
    );
    let blocs = entier_usize_fr(m.blocs);
    let mut lignes = vec![
        textes::texte_avec("bilan.titre", &[("journal", nom)]),
        textes::texte_avec(
            "bilan.temps_mesure",
            &[("duree", &duree), ("apres_s", &MESURE_APRES_S.to_string())],
        ),
        textes::texte_avec(
            "bilan.vraies_ips",
            &[
                ("vraies_ips", &nombre_fr(m.vraies_ips)),
                ("mediane", &nombre_fr(m.mediane_blocs)),
                ("plus_lent", &nombre_fr(m.bloc_plus_lent)),
            ],
        ),
        textes::texte_avec(
            "bilan.tenue",
            &[
                ("tenue_pct", &entier_fr(m.tenue_pct)),
                ("tenus", &entier_usize_fr(m.blocs_tenus)),
                ("blocs", &blocs),
                ("chute_s", &entier_fr(m.plus_longue_chute_s)),
            ],
        ),
        textes::texte_avec(
            if m.blocs_100ms <= 1 {
                "bilan.saccades.un"
            } else {
                "bilan.saccades.plusieurs"
            },
            &[
                ("blocs_100ms", &entier_usize_fr(m.blocs_100ms)),
                ("blocs", &blocs),
                ("pire_ms", &entier_fr(m.pire_image_ms)),
            ],
        ),
        match m.objets_moyen {
            Some(o) => textes::texte_avec("bilan.objets", &[("objets_moyen", &entier_fr(o))]),
            None => textes::texte("bilan.objets_non_notes"),
        },
        texte_affichage(&m.affichage),
    ];
    if m.blocs_menu > 0 {
        lignes.push(textes::texte_avec(
            if m.blocs_menu == 1 {
                "bilan.menu_ecartes.un"
            } else {
                "bilan.menu_ecartes.plusieurs"
            },
            &[
                ("blocs_menu", &entier_usize_fr(m.blocs_menu)),
                ("seuil_menu", &OBJETS_MENU.to_string()),
            ],
        ));
    }
    lignes.push(texte_fin(r));
    lignes
}

/// `end_text` (13/12) : la dernière ligne du bilan, comment la partie a fini. Une carte graphique perdue est nommée,
/// avec son code, le nombre de lignes et l'heure UTC de la première quand elle est connue.
pub fn texte_fin(r: &Resultat) -> String {
    let Some(perte) = &r.perte_carte else {
        return textes::texte("bilan.fin.aucune_perte");
    };
    let cle = match (perte.lignes <= 1, perte.heure_utc.is_empty()) {
        (true, true) => "bilan.fin.carte_perdue.un",
        (false, true) => "bilan.fin.carte_perdue.plusieurs",
        (true, false) => "bilan.fin.carte_perdue.un_heure",
        (false, false) => "bilan.fin.carte_perdue.plusieurs_heure",
    };
    textes::texte_avec(
        cle,
        &[
            ("code_perte", perte.code.as_str()),
            ("lignes", &entier_usize_fr(perte.lignes)),
            ("heure_utc", perte.heure_utc.as_str()),
        ],
    )
}

/// `display_text` : fenêtre, bascules Alt+Entrée et rendu DLSS.
fn texte_affichage(a: &Affichage) -> String {
    let mut elements = vec![match &a.fenetre {
        Some(f) if a.source_fenetre == Some(SourceFenetre::ChaineEchange) => {
            textes::texte_avec("bilan.affichage.fenetre_creation", &[("fenetre", f)])
        }
        Some(f) => textes::texte_avec("bilan.affichage.fenetre", &[("fenetre", f)]),
        None => textes::texte("bilan.affichage.fenetre_non_notee"),
    }];
    let mode = a.dernier_mode_ecrit.as_deref().unwrap_or_default();
    let bascules = entier_usize_fr(a.bascules_alt_entree);
    let parametres = [("bascules", bascules.as_str()), ("mode_final", mode)];
    elements.push(match a.bascules_alt_entree {
        0 => textes::texte("bilan.affichage.bascules.aucune"),
        1 => textes::texte_avec("bilan.affichage.bascules.un", &parametres),
        _ => textes::texte_avec("bilan.affichage.bascules.plusieurs", &parametres),
    });
    if let Some(rendu) = &a.rendu {
        elements.push(textes::texte_avec("bilan.affichage.rendu", &[("rendu", rendu)]));
    }
    let separateur = textes::texte("bilan.affichage.separateur");
    textes::texte_avec("bilan.affichage.ligne", &[("elements", &elements.join(&separateur))])
}

// ----- parties.csv (add_history) --------------------------------------------------------------------------------

/// Ce que le lanceur ajoute aux colonnes du script dans `parties.csv`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InfosPartie {
    /// Nom du profil (`profil`).
    pub profil: String,
    /// Empreinte SHA-256 du paquet (`paquet_sha`).
    pub paquet_sha: String,
    /// Préréglage (`prereglage`).
    pub prereglage: String,
    /// Shaders prêts au lancement (`shaders_prets` : `oui`, `non`, ou vide si inconnu).
    pub shaders_prets: Option<bool>,
}

/// Issue de [`ajouter_historique`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AjoutHistorique {
    /// Partie non mesurée : rien n'est écrit, comme dans le script.
    NonMesuree,
    /// Une ligne ajoutée sous `colonnes` ; `entete_ancien` quand ce ne sont pas [`COLONNES_HISTORIQUE`] (la ligne
    /// suit alors les colonnes du fichier, et une colonne qu'il n'a pas est laissée de côté).
    Ajoutee { colonnes: Vec<String>, entete_ancien: bool },
}

/// `add_history` : ajoute la ligne d'une partie mesurée à `chemin` (`parties.csv`), avec l'en-tête si le fichier est
/// absent ou vide ; un fichier commencé avec un en-tête ancien garde ses colonnes. Format du module `csv` de Python
/// (virgules, guillemets au besoin, fins de ligne `\r\n`, UTF-8 sans BOM) et nombres au format machine (`27.5`).
///
/// `journal` est le chemin ou le nom du journal : seul son nom va dans la colonne `log`. Un fichier existant qui
/// n'est pas de l'UTF-8 est refusé (`InvalidData`), comme le script s'arrêterait en le lisant.
pub fn ajouter_historique(
    chemin: &Path,
    journal: &str,
    r: &Resultat,
    infos: &InfosPartie,
) -> io::Result<AjoutHistorique> {
    if r.mesure.is_none() {
        return Ok(AjoutHistorique::NonMesuree);
    }
    let courantes = || {
        COLONNES_HISTORIQUE
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<String>>()
    };
    let nouveau = fs::metadata(chemin).map(|m| m.len() == 0).unwrap_or(true);
    let colonnes = if nouveau {
        courantes()
    } else {
        let octets = fs::read(chemin)?;
        let texte = std::str::from_utf8(&octets).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        premier_enregistrement_csv(texte)?
            .filter(|champs| !champs.is_empty())
            .unwrap_or_else(courantes)
    };
    let mut valeurs = match r.vers_json() {
        Value::Object(objet) => objet,
        _ => Map::new(),
    };
    valeurs.insert("log".into(), Value::from(nom_de_base(journal)));
    valeurs.insert("profil".into(), Value::from(infos.profil.as_str()));
    valeurs.insert("paquet_sha".into(), Value::from(infos.paquet_sha.as_str()));
    valeurs.insert("prereglage".into(), Value::from(infos.prereglage.as_str()));
    let prets = infos.shaders_prets.map(|p| if p { "oui" } else { "non" });
    valeurs.insert("shaders_prets".into(), chaine_ou_null(prets));
    let mut contenu = String::new();
    if nouveau {
        contenu.push_str(&ligne_csv(&colonnes.iter().map(String::as_str).collect::<Vec<_>>()));
    }
    let cellules: Vec<String> = colonnes.iter().map(|c| valeur_csv(valeurs.get(c))).collect();
    contenu.push_str(&ligne_csv(&cellules.iter().map(String::as_str).collect::<Vec<_>>()));
    let mut fichier = fs::OpenOptions::new().append(true).create(true).open(chemin)?;
    fichier.write_all(contenu.as_bytes())?;
    let entete_ancien = colonnes.iter().map(String::as_str).ne(COLONNES_HISTORIQUE);
    Ok(AjoutHistorique::Ajoutee {
        colonnes,
        entete_ancien,
    })
}

/// `str(valeur)` de Python dans une cellule : `None` vide, flottant par `repr`.
fn valeur_csv(valeur: Option<&Value>) -> String {
    match valeur {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => i.to_string(),
            (None, Some(u), _) => u.to_string(),
            (None, None, Some(f)) => repr_python(f),
            _ => n.to_string(),
        },
        Some(Value::Bool(b)) => String::from(if *b { "True" } else { "False" }),
        Some(autre) => autre.to_string(),
    }
}

/// Une ligne du `csv.writer` de Python (dialecte excel, QUOTE_MINIMAL), avec sa fin `\r\n`.
fn ligne_csv(champs: &[&str]) -> String {
    if let [seul] = champs
        && seul.is_empty()
    {
        return "\"\"\r\n".into(); // un seul champ vide s'écrit entre guillemets
    }
    let mut ligne = champs
        .iter()
        .map(|c| {
            if c.contains([',', '"', '\r', '\n']) {
                format!("\"{}\"", c.replace('"', "\"\""))
            } else {
                c.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    ligne.push_str("\r\n");
    ligne
}

/// État du lecteur `csv` de Python (`_csv.c`, dialecte excel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EtatCsv {
    DebutEnregistrement,
    DebutChamp,
    DansChamp,
    DansGuillemets,
    GuillemetDansGuillemets,
    FinDeLigne,
}

/// `next(csv.reader(fichier), None)` pour un fichier ouvert avec `newline=""` : le premier enregistrement (dialecte
/// excel : guillemets doublés, champ entre guillemets sur plusieurs lignes, `[]` pour une ligne vide), ou `None`
/// pour un texte vide.
fn premier_enregistrement_csv(texte: &str) -> io::Result<Option<Vec<String>>> {
    Ok(enregistrement_csv(texte)?.map(|(champs, _)| champs))
}

/// Comme [`premier_enregistrement_csv`], avec en plus le texte qui suit l'enregistrement, pour lire le suivant.
fn enregistrement_csv(texte: &str) -> io::Result<Option<(Vec<String>, &str)>> {
    let erreur = |message: &str| io::Error::new(io::ErrorKind::InvalidData, format!("csv: {message}"));
    let mut champs: Vec<String> = Vec::new();
    let mut champ = String::new();
    let mut longueur = 0_usize;
    let mut etat = EtatCsv::DebutEnregistrement;
    let mut reste = texte;
    while !reste.is_empty() {
        // Lignes lues avec newline="" : coupées après \n, \r\n ou \r, fins gardées.
        let fin = match reste.find(['\r', '\n']) {
            Some(k) if reste[k..].starts_with("\r\n") => k + 2,
            Some(k) => k + 1,
            None => reste.len(),
        };
        let (ligne, suite) = reste.split_at(fin);
        reste = suite;
        // Chaque caractère, puis la marque de fin de ligne (None).
        for c in ligne.chars().map(Some).chain([None]) {
            let saut = matches!(c, Some('\r' | '\n'));
            let mut garder = |champ: &mut String, longueur: &mut usize| {
                champs.push(std::mem::take(champ));
                *longueur = 0;
            };
            let ajouter = |champ: &mut String, longueur: &mut usize, x: char| {
                if *longueur >= LIMITE_CHAMP_CSV {
                    return Err(erreur("field larger than field limit"));
                }
                champ.push(x);
                *longueur += 1;
                Ok(())
            };
            match (etat, c) {
                (EtatCsv::DebutEnregistrement, None) => {} // ligne vide : enregistrement []
                (EtatCsv::DebutEnregistrement, Some(_)) if saut => etat = EtatCsv::FinDeLigne,
                (EtatCsv::DebutEnregistrement | EtatCsv::DebutChamp, _) => match c {
                    None | Some('\r' | '\n') => {
                        garder(&mut champ, &mut longueur);
                        etat = if c.is_none() {
                            EtatCsv::DebutEnregistrement
                        } else {
                            EtatCsv::FinDeLigne
                        };
                    }
                    Some('"') => etat = EtatCsv::DansGuillemets,
                    Some(',') => {
                        garder(&mut champ, &mut longueur);
                        etat = EtatCsv::DebutChamp;
                    }
                    Some(x) => {
                        ajouter(&mut champ, &mut longueur, x)?;
                        etat = EtatCsv::DansChamp;
                    }
                },
                (EtatCsv::DansChamp, None | Some('\r' | '\n'))
                | (EtatCsv::GuillemetDansGuillemets, None | Some('\r' | '\n')) => {
                    garder(&mut champ, &mut longueur);
                    etat = if c.is_none() {
                        EtatCsv::DebutEnregistrement
                    } else {
                        EtatCsv::FinDeLigne
                    };
                }
                (EtatCsv::DansChamp | EtatCsv::GuillemetDansGuillemets, Some(',')) => {
                    garder(&mut champ, &mut longueur);
                    etat = EtatCsv::DebutChamp;
                }
                (EtatCsv::DansChamp, Some(x)) => ajouter(&mut champ, &mut longueur, x)?,
                (EtatCsv::DansGuillemets, None) => {}
                (EtatCsv::DansGuillemets, Some('"')) => etat = EtatCsv::GuillemetDansGuillemets,
                (EtatCsv::DansGuillemets, Some(x)) => ajouter(&mut champ, &mut longueur, x)?,
                (EtatCsv::GuillemetDansGuillemets, Some('"')) => {
                    ajouter(&mut champ, &mut longueur, '"')?;
                    etat = EtatCsv::DansGuillemets;
                }
                (EtatCsv::GuillemetDansGuillemets, Some(x)) => {
                    ajouter(&mut champ, &mut longueur, x)?;
                    etat = EtatCsv::DansChamp;
                }
                (EtatCsv::FinDeLigne, Some('\r' | '\n')) => {}
                (EtatCsv::FinDeLigne, None) => etat = EtatCsv::DebutEnregistrement,
                (EtatCsv::FinDeLigne, Some(_)) => return Err(erreur("new-line character seen in unquoted field")),
            }
        }
        if etat == EtatCsv::DebutEnregistrement {
            return Ok(Some((champs, reste)));
        }
    }
    // Fin du texte au milieu d'un enregistrement (champ entre guillemets jamais fermé) : le champ en cours compte.
    if longueur != 0 || etat == EtatCsv::DansGuillemets {
        champs.push(champ);
        return Ok(Some((champs, "")));
    }
    Ok(None)
}

// ----- une seule ligne par journal ------------------------------------------------------------------------------

/// Suffixe du fichier verrou de `parties.csv` (`parties.csv.verrou`, à côté de lui). Le fichier reste en place :
/// seule son ouverture exclusive compte.
pub const SUFFIXE_VERROU: &str = ".verrou";
/// Attente maximale du verrou de `parties.csv` tenu par un autre lanceur.
pub const ATTENTE_VERROU: std::time::Duration = std::time::Duration::from_secs(10);
/// Pause entre deux essais de prise du verrou.
const PAUSE_VERROU: std::time::Duration = std::time::Duration::from_millis(50);

/// Vrai si la colonne `log` de `parties.csv` contient déjà ce journal (son nom seul, casse ignorée comme Windows).
/// Un fichier absent, vide ou sans colonne `log` ne contient aucun journal ; un fichier qui n'est pas de l'UTF-8
/// est refusé (`InvalidData`), comme par [`ajouter_historique`].
pub fn historique_contient(chemin: &Path, journal: &str) -> io::Result<bool> {
    let octets = match fs::read(chemin) {
        Ok(octets) => octets,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let texte = std::str::from_utf8(&octets).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let Some((entete, mut reste)) = enregistrement_csv(texte)? else {
        return Ok(false);
    };
    let Some(colonne) = entete
        .iter()
        .position(|nom| nom.trim_start_matches('\u{feff}') == "log")
    else {
        return Ok(false);
    };
    let cherche = nom_de_base(journal).to_lowercase();
    if cherche.is_empty() {
        return Ok(false);
    }
    while let Some((champs, suite)) = enregistrement_csv(reste)? {
        if champs
            .get(colonne)
            .is_some_and(|nom| nom_de_base(nom).to_lowercase() == cherche)
        {
            return Ok(true);
        }
        reste = suite;
    }
    Ok(false)
}

/// Issue de [`VerrouHistorique::ajouter_une_fois`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AjoutUnique {
    /// Le journal n'était pas encore dans `parties.csv` : issue de [`ajouter_historique`].
    Fait(AjoutHistorique),
    /// `parties.csv` a déjà la ligne de ce journal : rien n'est écrit.
    DejaPresente,
}

/// Verrou de `parties.csv` entre lanceurs : le fichier `parties.csv.verrou`, ouvert sans partage. Tant qu'il est
/// tenu, aucun autre lanceur ne vérifie ni n'ajoute de ligne ; Windows le rend à la fin du processus, même après un
/// arrêt brutal. Avec [`VerrouHistorique::ajouter_une_fois`], une partie n'a jamais deux lignes, même si la fin
/// normale et un rattrapage, ou deux rattrapages, traitent le même journal au même moment.
#[derive(Debug)]
pub struct VerrouHistorique {
    historique: std::path::PathBuf,
    _fichier: fs::File,
}

impl VerrouHistorique {
    /// Prend le verrou de `historique` (`parties.csv`), en attendant au plus [`ATTENTE_VERROU`] qu'un autre lanceur
    /// le rende. Le dossier doit exister.
    pub fn prendre(historique: &Path) -> io::Result<Self> {
        Self::prendre_en_attendant(historique, ATTENTE_VERROU)
    }

    /// Comme [`VerrouHistorique::prendre`], avec l'attente maximale donnée.
    pub fn prendre_en_attendant(historique: &Path, attente: std::time::Duration) -> io::Result<Self> {
        let mut nom = historique.as_os_str().to_owned();
        nom.push(SUFFIXE_VERROU);
        let verrou = std::path::PathBuf::from(nom);
        let debut = std::time::Instant::now();
        loop {
            match ouvrir_sans_partage(&verrou) {
                Ok(fichier) => {
                    return Ok(Self {
                        historique: historique.to_path_buf(),
                        _fichier: fichier,
                    });
                }
                Err(e) if est_occupe(&e) && debut.elapsed() < attente => std::thread::sleep(PAUSE_VERROU),
                Err(e) => return Err(e),
            }
        }
    }

    /// `parties.csv` gardé par ce verrou.
    pub fn historique(&self) -> &Path {
        &self.historique
    }

    /// [`ajouter_historique`], sauf si la colonne `log` a déjà ce journal ([`historique_contient`]) : une partie
    /// mesurée n'a jamais deux lignes. Une partie non mesurée ne lit ni n'écrit rien.
    pub fn ajouter_une_fois(&self, journal: &str, r: &Resultat, infos: &InfosPartie) -> io::Result<AjoutUnique> {
        if r.mesure.is_none() {
            return Ok(AjoutUnique::Fait(AjoutHistorique::NonMesuree));
        }
        if historique_contient(&self.historique, journal)? {
            return Ok(AjoutUnique::DejaPresente);
        }
        ajouter_historique(&self.historique, journal, r, infos).map(AjoutUnique::Fait)
    }
}

/// Ouvre (ou crée) le fichier verrou sans partage : un deuxième lanceur échoue alors sur ERROR_SHARING_VIOLATION.
#[cfg(windows)]
fn ouvrir_sans_partage(chemin: &Path) -> io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(chemin)
}

#[cfg(not(windows))]
fn ouvrir_sans_partage(chemin: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(chemin)
}

/// Le verrou est tenu par un autre lanceur (ERROR_SHARING_VIOLATION).
fn est_occupe(erreur: &io::Error) -> bool {
    const ERREUR_PARTAGE: i32 = 32;
    cfg!(windows) && erreur.raw_os_error() == Some(ERREUR_PARTAGE)
}

#[cfg(test)]
mod tests;
