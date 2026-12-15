//! Touches du clavier et de la souris d'un profil : le fichier `bindings.ini` que lit la couche.
//!
//! - [`Fichier`] : lecture et écriture du texte de `bindings.ini` qui gardent tout le reste octet pour octet
//!   (commentaires `#`, sections, ordre des lignes, lignes inconnues, BOM, fin de chaque ligne). Une valeur changée
//!   remplace la première ligne de sa clé (alias compris) et retire les suivantes, comme le menu F10 de la couche ;
//!   une clé absente est ajoutée à la fin.
//! - [`catalogue`] : les noms de touches, les actions et les réglages que la couche accepte, avec leurs valeurs
//!   permises ; libellés et descriptions dans `fr.json` (`touches.action.<nom>.*`, `touches.reglage.<nom>.*`).
//! - [`analyser`] : ce que la couche ferait du fichier. Un nom de touche inconnu, une liste pour une action à une seule
//!   touche, une valeur illisible ou une ligne sans `=` lui font **refuser le fichier entier** (clavier et souris
//!   éteints) : ces problèmes sont bloquants, et JLVI n'écrit jamais un tel fichier.
//! - [`conflits`] : une même touche sur deux actions qui agissent en même temps, et les raccourcis de la couche ;
//!   ce sont des avertissements, rien n'est refusé.
//!
//! Stockage : jamais dans le dossier du paquet ni du jeu (S7). Les touches d'un profil vivent dans
//! `<racine>\touches\<PROFIL>.ini` ([`fichier_du_profil`]), créé à la première modification à partir de la base du
//! profil ([`Base`] : le `bindings.ini` que la couche lirait sans JLVI, souvent celui du paquet). Chaque écriture
//! passe par [`ListeProtegee::verifier_racine`] (racine ni dans un dossier protégé, sous-dossiers ni liens ni
//! jonctions), refuse un fichier qui serait un lien, prend un instantané de l'ancienne version dans
//! `<racine>\touches\instantanes` (un par minute au plus, jamais retiré) et écrit de façon atomique
//! ([`config::ecrire_atomique`]). Au lancement, si le fichier du profil existe, `LARP_MNK_BINDINGS` pointe vers son
//! chemin final ([`fichier_pour_lancement`], module `environnement`).
//!
//! **Pendant une partie**, la couche ne relit pas ce fichier : elle le lit une fois au démarrage (`store()` de
//! `mnk.rs`, un `OnceLock`) et ne relit que ses propres changements du menu F10 (`mutate_key` → `sync_live`, qui
//! incrémente `CONFIG_REV`). Un changement fait ici vaut donc pour la partie suivante. Un changement fait en jeu
//! (F10 → Controls) réécrit le fichier entier depuis la copie que la couche a lue au lancement : il efface ce qui a
//! été changé ici entre-temps.

pub mod catalogue;

use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::chemins::{self, CheminFinal, ListeProtegee, Refus};
use crate::config;
use crate::journal::Horodatage;
use crate::profils::Profil;
use crate::textes::{texte, texte_avec};

pub use catalogue::{
    ACTIONS, Action, Disposition, Genre, Groupe, Nature, Portee, REGLAGES, Reglage, action_nommee, nom_de_touche,
    reglage_nomme, touche_virtuelle,
};

/// Sous-dossier de la racine où vivent les touches des profils.
pub const DOSSIER: &str = "touches";
/// Sous-dossier des instantanés et des fichiers mis de côté, sous [`DOSSIER`].
#[cfg(windows)]
pub const DOSSIER_INSTANTANES: &str = r"touches\instantanes";
/// Sous Linux, avec des barres obliques.
#[cfg(not(windows))]
pub const DOSSIER_INSTANTANES: &str = "touches/instantanes";
/// Sous-dossier des exports de la fenêtre, sous [`DOSSIER`].
#[cfg(windows)]
pub const DOSSIER_EXPORTS: &str = r"touches\exports";
/// Sous Linux, avec des barres obliques.
#[cfg(not(windows))]
pub const DOSSIER_EXPORTS: &str = "touches/exports";
/// Nom du fichier que la couche cherche.
pub const NOM_FICHIER_COUCHE: &str = "bindings.ini";
/// Variable qui donne à la couche le chemin du fichier des touches.
pub const VARIABLE: &str = "LARP_MNK_BINDINGS";
/// Taille maximale d'un fichier de touches lu ou importé.
pub const TAILLE_MAX: usize = 64 * 1024;

/// BOM UTF-8, gardé s'il est présent.
const BOM: char = '\u{feff}';

// ---------------------------------------------------------------------------------------------------------------
// Échec
// ---------------------------------------------------------------------------------------------------------------

/// Genre d'un échec, qui choisit le code de sortie de `jlvi-launcher.exe touches`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenreEchec {
    /// Valeur demandée refusée (action inconnue, nom de touche inconnu, valeur hors bornes) : code 2.
    Valeur,
    /// Refus de sécurité ou fichier refusé (chemin protégé, lien, import invalide) : code 3, rien n'est écrit.
    Refus,
    /// Lecture ou écriture impossible : code 1.
    Erreur,
}

/// Échec d'une opération sur les touches, avec son message en français.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Echec {
    pub genre: GenreEchec,
    pub message: String,
}

impl Echec {
    fn valeur(message: String) -> Self {
        Self {
            genre: GenreEchec::Valeur,
            message,
        }
    }

    fn refus(message: String) -> Self {
        Self {
            genre: GenreEchec::Refus,
            message,
        }
    }

    fn erreur(message: String) -> Self {
        Self {
            genre: GenreEchec::Erreur,
            message,
        }
    }

    fn chemin(refus: Refus) -> Self {
        let message = match refus.texte_aide() {
            Some(aide) => format!("{}\n{aide}", refus.message),
            None => refus.message,
        };
        Self::refus(message)
    }

    fn config(erreur: &config::Erreur) -> Self {
        Self::erreur(erreur.texte())
    }
}

impl fmt::Display for Echec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Echec {}

fn erreur_lecture(chemin: &Path, detail: &dyn fmt::Display) -> Echec {
    Echec::erreur(texte_avec(
        "erreur.lecture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &detail.to_string()),
        ],
    ))
}

fn erreur_ecriture(chemin: &Path, detail: &dyn fmt::Display) -> Echec {
    Echec::erreur(texte_avec(
        "erreur.ecriture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &detail.to_string()),
        ],
    ))
}

// ---------------------------------------------------------------------------------------------------------------
// Le fichier
// ---------------------------------------------------------------------------------------------------------------

/// Une ligne du fichier, sans sa fin, et sa fin telle quelle (`\r\n`, `\n`, ou rien pour la dernière).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ligne {
    texte: String,
    fin: String,
}

/// Une ligne `clé = valeur` lue comme la couche la lit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entree {
    /// Numéro de ligne, à partir de 1.
    pub ligne: usize,
    /// Clé telle qu'écrite, espaces retirés.
    pub cle: String,
    /// Valeur telle qu'écrite, espaces retirés (sans le commentaire).
    pub valeur: String,
}

/// Texte de `bindings.ini`, gardé ligne par ligne.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fichier {
    bom: bool,
    lignes: Vec<Ligne>,
}

/// Partie « code » d'une ligne, comme la couche la lit : avant le premier `#`, espaces retirés.
fn code_de(ligne: &str) -> &str {
    ligne.split('#').next().unwrap_or("").trim()
}

/// Ligne `clé = valeur` (`Some(Ok)`), ligne ignorée par la couche (`None` : vide, commentaire, section), ou ligne
/// sans `=` (`Some(Err)`), que la couche refuse.
fn entree_de(ligne: &str) -> Option<Result<(&str, &str), ()>> {
    let code = code_de(ligne);
    if code.is_empty() || (code.starts_with('[') && code.ends_with(']')) {
        return None;
    }
    Some(
        code.split_once('=')
            .map(|(cle, valeur)| (cle.trim(), valeur.trim()))
            .ok_or(()),
    )
}

impl Fichier {
    /// Lit un texte. Rien n'est perdu : [`Fichier::texte`] le rend à l'identique.
    pub fn lire(texte: &str) -> Self {
        let bom = texte.starts_with(BOM);
        let corps = texte.trim_start_matches(BOM);
        let lignes = corps
            .split_inclusive('\n')
            .map(|morceau| {
                let (texte, fin) = if let Some(sans) = morceau.strip_suffix("\r\n") {
                    (sans, "\r\n")
                } else if let Some(sans) = morceau.strip_suffix('\n') {
                    (sans, "\n")
                } else {
                    (morceau, "")
                };
                Ligne {
                    texte: texte.to_owned(),
                    fin: fin.to_owned(),
                }
            })
            .collect();
        Self { bom, lignes }
    }

    /// Le texte du fichier.
    pub fn texte(&self) -> String {
        let mut sortie = String::new();
        if self.bom {
            sortie.push(BOM);
        }
        for ligne in &self.lignes {
            sortie.push_str(&ligne.texte);
            sortie.push_str(&ligne.fin);
        }
        sortie
    }

    /// Les lignes `clé = valeur`, dans l'ordre ; une ligne sans `=` n'y est pas (voir [`analyser`]).
    pub fn entrees(&self) -> Vec<Entree> {
        self.lignes
            .iter()
            .enumerate()
            .filter_map(|(i, ligne)| match entree_de(&ligne.texte) {
                Some(Ok((cle, valeur))) => Some(Entree {
                    ligne: i + 1,
                    cle: cle.to_owned(),
                    valeur: valeur.to_owned(),
                }),
                _ => None,
            })
            .collect()
    }

    /// Lignes de la clé `cle` ou de ses alias, casse ignorée.
    fn entrees_de(&self, cle: &str, alias: &[&str]) -> Vec<Entree> {
        self.entrees()
            .into_iter()
            .filter(|entree| est_la_cle(&entree.cle, cle, alias))
            .collect()
    }

    /// Fin de ligne du fichier : `\r\n` si une ligne finit ainsi, sinon `\n`.
    fn fin_de_ligne(&self) -> &'static str {
        if self.lignes.iter().any(|ligne| ligne.fin == "\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// Pose `cle = valeur` : la première ligne de la clé (ou d'un alias) est remplacée, son commentaire de fin de
    /// ligne gardé ; les lignes suivantes de la même clé sont retirées (leur commentaire reste, seul sur sa ligne). Une
    /// clé absente est ajoutée à la fin.
    pub fn poser(&mut self, cle: &str, alias: &[&str], valeur: &str) {
        let mut posee = false;
        let mut retirees = Vec::new();
        for (i, ligne) in self.lignes.iter_mut().enumerate() {
            let Some(Ok((ecrite, _))) = entree_de(&ligne.texte) else {
                continue;
            };
            if !est_la_cle(ecrite, cle, alias) {
                continue;
            }
            let commentaire = ligne.texte.find('#').map(|debut| ligne.texte[debut..].to_owned());
            if posee {
                match commentaire {
                    Some(commentaire) => ligne.texte = commentaire,
                    None => retirees.push(i),
                }
            } else {
                let retrait: String = ligne.texte.chars().take_while(|c| c.is_whitespace()).collect();
                ligne.texte = match commentaire {
                    Some(commentaire) => format!("{retrait}{cle} = {valeur} {commentaire}"),
                    None => format!("{retrait}{cle} = {valeur}"),
                };
                posee = true;
            }
        }
        self.retirer_lignes(&retirees);
        if !posee {
            let fin = self.fin_de_ligne();
            if let Some(derniere) = self.lignes.last_mut()
                && derniere.fin.is_empty()
            {
                derniere.fin = fin.to_owned();
            }
            self.lignes.push(Ligne {
                texte: format!("{cle} = {valeur}"),
                fin: fin.to_owned(),
            });
        }
    }

    /// Retire les lignes de la clé (alias compris) : la couche prend alors sa valeur par défaut. Un commentaire de fin
    /// de ligne reste, seul sur sa ligne.
    pub fn retirer(&mut self, cle: &str, alias: &[&str]) {
        let mut retirees = Vec::new();
        for (i, ligne) in self.lignes.iter_mut().enumerate() {
            let Some(Ok((ecrite, _))) = entree_de(&ligne.texte) else {
                continue;
            };
            if est_la_cle(ecrite, cle, alias) {
                match ligne.texte.find('#') {
                    Some(debut) => ligne.texte = ligne.texte[debut..].to_owned(),
                    None => retirees.push(i),
                }
            }
        }
        self.retirer_lignes(&retirees);
    }

    /// Retire des lignes, données par indices croissants.
    fn retirer_lignes(&mut self, indices: &[usize]) {
        for &i in indices.iter().rev() {
            self.lignes.remove(i);
        }
    }

    /// Touches de l'action telles que la couche les lit, et si une ligne la pose. Une action à plusieurs touches
    /// cumule toutes ses lignes ; une action à une touche prend la dernière. Sans ligne, la valeur de la couche
    /// ([`Action::si_absente`]). Un nom illisible est gardé tel quel (voir [`analyser`]).
    pub fn touches_de(&self, action: &Action) -> ValeurAction {
        let lignes = self.entrees_de(action.cle, action.alias);
        let presente = !lignes.is_empty();
        let valeurs: Vec<&str> = match action.nature {
            _ if !presente => vec![action.si_absente],
            Nature::Plusieurs => lignes.iter().map(|entree| entree.valeur.as_str()).collect(),
            Nature::Une => lignes.last().map(|entree| entree.valeur.as_str()).into_iter().collect(),
        };
        let mut noms = Vec::new();
        let mut virtuelles = Vec::new();
        for valeur in valeurs {
            if est_sans_touche(valeur) {
                continue;
            }
            for morceau in valeur.split(',') {
                match touche_virtuelle(morceau) {
                    Some(touche) => {
                        if !virtuelles.contains(&touche) {
                            virtuelles.push(touche);
                            noms.push(nom_de_touche(touche));
                        }
                    }
                    None => noms.push(morceau.trim().to_owned()),
                }
            }
        }
        ValeurAction {
            noms,
            virtuelles,
            presente,
        }
    }

    /// Valeur du réglage telle que la couche la lit (la dernière ligne), et si une ligne la pose ; sans ligne, la
    /// valeur de la couche ([`Reglage::si_absent`]). Une valeur connue est rendue sous sa forme écrite par JLVI.
    pub fn valeur_de(&self, reglage: &Reglage) -> (String, bool) {
        match self.entrees_de(reglage.cle, reglage.alias).last() {
            Some(entree) => (
                normaliser_reglage(reglage, &entree.valeur).unwrap_or_else(|| entree.valeur.clone()),
                true,
            ),
            None => (reglage.si_absent.to_owned(), false),
        }
    }

    /// Disposition dont « Adapter les lettres » a échangé les lettres, d'après sa marque ([`MARQUE_ADAPTATION`]).
    pub fn adaptation(&self) -> Option<Disposition> {
        self.lignes.iter().find_map(|ligne| {
            let reste = ligne.texte.trim_start().strip_prefix(MARQUE_ADAPTATION)?;
            let identifiant = reste.split_whitespace().next()?;
            Disposition::depuis(identifiant).filter(|d| *d != Disposition::Qwerty)
        })
    }

    /// Pose la marque de l'adaptation en tête du fichier (après le BOM), ou la retire (`None`).
    fn marquer_adaptation(&mut self, disposition: Option<Disposition>) {
        self.lignes
            .retain(|ligne| !ligne.texte.trim_start().starts_with(MARQUE_ADAPTATION));
        if let Some(disposition) = disposition.filter(|d| *d != Disposition::Qwerty) {
            let fin = self.fin_de_ligne().to_owned();
            self.lignes.insert(
                0,
                Ligne {
                    texte: format!(
                        "{MARQUE_ADAPTATION} {} (letters swapped by the JLVI launcher; keep KeyboardLayout = auto)",
                        disposition.identifiant()
                    ),
                    fin,
                },
            );
        }
    }

    /// Échange les lettres de chaque action posée par le fichier pour `disposition` (un échange se défait en le
    /// refaisant) ; rend les changements, `MoveUp W → Z`.
    fn echanger_lettres(&mut self, disposition: Disposition) -> Vec<String> {
        let mut changees = Vec::new();
        for action in ACTIONS {
            let valeur = self.touches_de(action);
            if !valeur.presente {
                continue;
            }
            let echangees: Vec<String> = valeur
                .noms
                .iter()
                .map(|nom| match touche_virtuelle(nom) {
                    Some(lettre) if lettre.is_ascii_uppercase() => {
                        nom_de_touche(disposition.lettre_a_la_place_de(lettre))
                    }
                    _ => nom.clone(),
                })
                .collect();
            if echangees != valeur.noms {
                self.poser(action.cle, action.alias, &echangees.join(", "));
                changees.push(format!(
                    "{} {} → {}",
                    action.cle,
                    valeur.noms.join(", "),
                    echangees.join(", ")
                ));
            }
        }
        changees
    }
}

/// Début de la ligne de commentaire que « Adapter les lettres » laisse en tête du fichier : la couche l'ignore et son
/// menu F10 la garde ; JLVI y lit quelle disposition a été appliquée, pour ne jamais échanger deux fois.
pub const MARQUE_ADAPTATION: &str = "# JLVI-adapted-letters:";
/// Réglage de `bindings.ini` qui dit à la couche comment lire les lettres.
pub const REGLAGE_DISPOSITION: &str = "KeyboardLayout";
/// Variable qui l'emporte sur [`REGLAGE_DISPOSITION`].
pub const VARIABLE_DISPOSITION: &str = "LARP_KEYBOARD_LAYOUT";

/// Comment la couche lira les lettres du fichier : [`REGLAGE_DISPOSITION`] du fichier, et la variable du profil, qui
/// l'emporte quand sa valeur est l'une des siennes (`auto`, `physical`, `azerty`, `qwertz`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LectureDesLettres {
    /// Valeur du fichier (sa valeur si absente : `auto`).
    pub fichier: String,
    /// Valeur de la variable du profil, si elle est posée et lisible.
    pub variable: Option<String>,
    /// Celle qui vaut.
    pub effective: String,
}

impl LectureDesLettres {
    /// Vrai pour `auto` : la couche lit la lettre imprimée sur la touche, et le bouton « Adapter » a un sens.
    pub fn par_lettres_imprimees(&self) -> bool {
        self.effective == "auto"
    }
}

fn reglage_de_disposition() -> &'static Reglage {
    reglage_nomme(REGLAGE_DISPOSITION).expect("KeyboardLayout est au catalogue")
}

/// La lecture des lettres pour ce profil et ce fichier (fonction `resolve` de `gameinput\layout.rs`).
pub fn lecture_des_lettres(profil: &Profil, fichier: &Fichier) -> LectureDesLettres {
    let reglage = reglage_de_disposition();
    let (dans_le_fichier, _) = fichier.valeur_de(reglage);
    let dans_le_fichier = normaliser_reglage(reglage, &dans_le_fichier).unwrap_or_else(|| reglage.si_absent.to_owned());
    let variable = profil
        .variable(VARIABLE_DISPOSITION)
        .and_then(|valeur| normaliser_reglage(reglage, valeur));
    LectureDesLettres {
        effective: variable.clone().unwrap_or_else(|| dans_le_fichier.clone()),
        fichier: dans_le_fichier,
        variable,
    }
}

/// Disposition dont les lettres du fichier en vigueur sont échangées : celle de la marque ; sinon, pour un fichier
/// adapté avant la marque, l'AZERTY si `MoveUp` et `MoveLeft` ont Z et Q là où la base du profil a W et A.
pub fn disposition_adaptee(etat: &Etat) -> Option<Disposition> {
    if let Some(disposition) = etat.courant.adaptation() {
        return Some(disposition);
    }
    let echangee = |cle: &str, qwerty: u8| {
        let Some(action) = action_nommee(cle) else {
            return false;
        };
        let courant = etat.courant.touches_de(action);
        let base = etat.base.fichier.touches_de(action);
        let azerty = Disposition::Azerty.lettre_a_la_place_de(qwerty);
        courant.presente
            && base.virtuelles.contains(&qwerty)
            && courant.virtuelles.contains(&azerty)
            && !courant.virtuelles.contains(&qwerty)
    };
    (echangee("MoveUp", b'W') && echangee("MoveLeft", b'A')).then_some(Disposition::Azerty)
}

/// Avant une partie : si la couche lira les lettres par position (fichier ou variable) alors que le bouton « Adapter »
/// les a échangées (le menu F10 ou un import a pu changer le mode), les lettres sont remises comme sur un clavier
/// QWERTY, avec un instantané. `None` : rien à corriger (ou aucun fichier propre au profil).
pub fn corriger_double_echange(ecriture: &Ecriture<'_>) -> Result<Option<CompteRendu>, Echec> {
    let etat = lire(ecriture.profil, ecriture.racine)?;
    if !etat.personnalise
        || lecture_des_lettres(ecriture.profil, &etat.courant).par_lettres_imprimees()
        || disposition_adaptee(&etat).is_none()
    {
        return Ok(None);
    }
    appliquer(ecriture, &Changement::Adapter(Disposition::Qwerty)).map(Some)
}

/// Touches d'une action lues dans un fichier.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ValeurAction {
    /// Noms des touches, sous la forme écrite par JLVI (un nom illisible reste tel quel).
    pub noms: Vec<String>,
    /// Touches virtuelles lisibles, sans doublon.
    pub virtuelles: Vec<u8>,
    /// Une ligne du fichier pose l'action.
    pub presente: bool,
}

impl ValeurAction {
    /// Valeur à écrire : les noms joints par « , », ou `none`.
    pub fn texte(&self) -> String {
        if self.noms.is_empty() {
            "none".to_owned()
        } else {
            self.noms.join(", ")
        }
    }
}

fn est_la_cle(ecrite: &str, cle: &str, alias: &[&str]) -> bool {
    ecrite.eq_ignore_ascii_case(cle) || alias.iter().any(|a| ecrite.eq_ignore_ascii_case(a))
}

/// Valeur qui ne pose aucune touche, comme `is_unbound` de la couche.
fn est_sans_touche(valeur: &str) -> bool {
    matches!(
        valeur.trim().to_ascii_lowercase().as_str(),
        "" | "none" | "unbound" | "off"
    )
}

/// Interrupteur lu comme la couche (`flag`).
fn interrupteur(valeur: &str) -> Option<bool> {
    match valeur.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// Nombre lu comme la couche : décimal fini et strictement positif. JLVI accepte aussi la virgule décimale à la
/// saisie, et écrit toujours le point.
fn nombre(valeur: &str) -> Option<f64> {
    let valeur = valeur.trim().replace(',', ".");
    valeur.parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0)
}

/// Écriture d'un nombre : au plus `decimales` décimales, zéros de fin retirés.
fn ecrire_nombre(valeur: f64, decimales: usize) -> String {
    let texte = format!("{valeur:.decimales$}");
    if texte.contains('.') {
        texte.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        texte
    }
}

/// Forme écrite par JLVI d'une valeur de réglage que la couche lit (`1`/`0`, nombre au point décimal, valeur de choix
/// canonique), ou `None` si la couche la refuserait. Les bornes ne sont pas contrôlées ici.
fn normaliser_reglage(reglage: &Reglage, valeur: &str) -> Option<String> {
    match reglage.genre {
        Genre::Interrupteur => interrupteur(valeur).map(|v| if v { "1" } else { "0" }.to_owned()),
        Genre::Nombre { decimales, .. } => nombre(valeur).map(|v| ecrire_nombre(v, decimales.max(6))),
        Genre::Choix { valeurs, alias } => {
            let valeur = valeur.trim().to_ascii_lowercase();
            valeurs
                .iter()
                .find(|v| **v == valeur)
                .copied()
                .or_else(|| alias.iter().find(|(a, _)| *a == valeur).map(|(_, v)| *v))
                .map(str::to_owned)
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Analyse : ce que la couche ferait du fichier
// ---------------------------------------------------------------------------------------------------------------

/// Genre d'un problème du fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenreProbleme {
    /// Ligne non vide sans `=` : la couche refuse le fichier.
    SansEgal,
    /// Nom de touche inconnu : la couche refuse le fichier.
    ToucheInconnue(String),
    /// Plusieurs touches pour une action qui n'en prend qu'une : la couche refuse le fichier.
    PlusieursTouches,
    /// Valeur de réglage illisible : la couche refuse le fichier.
    ValeurInvalide,
    /// Valeur de `KeyboardLayout` ou `ScrollScopeZoom` que la couche ne prend pas : elle l'ignore (sa valeur si
    /// absente), le reste du fichier vaut.
    ValeurIgnoree,
    /// Nombre hors des bornes que la couche applique en jeu : elle le lit, mais le ramène dans ses bornes.
    HorsBornes,
    /// Clé inconnue : la couche l'ignore.
    CleInconnue,
    /// Réglage ou action à une touche posé plusieurs fois : la couche garde la dernière ligne.
    Doublon,
}

/// Un problème du fichier, avec sa ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probleme {
    pub ligne: usize,
    pub cle: String,
    pub valeur: String,
    pub genre: GenreProbleme,
}

impl Probleme {
    /// La couche refuserait le fichier entier : clavier et souris éteints.
    pub fn bloquant(&self) -> bool {
        matches!(
            self.genre,
            GenreProbleme::SansEgal
                | GenreProbleme::ToucheInconnue(_)
                | GenreProbleme::PlusieursTouches
                | GenreProbleme::ValeurInvalide
        )
    }

    /// Message en français.
    pub fn message(&self) -> String {
        let ligne = self.ligne.to_string();
        let parametres = |cle: &'static str, extra: &[(&str, &str)]| {
            let mut tous: Vec<(&str, &str)> = vec![("ligne", &ligne), ("cle", &self.cle), ("valeur", &self.valeur)];
            tous.extend_from_slice(extra);
            texte_avec(cle, &tous)
        };
        match &self.genre {
            GenreProbleme::SansEgal => parametres("touches.probleme.sans_egal", &[]),
            GenreProbleme::ToucheInconnue(nom) => parametres("touches.probleme.touche_inconnue", &[("touche", nom)]),
            GenreProbleme::PlusieursTouches => parametres("touches.probleme.plusieurs_touches", &[]),
            GenreProbleme::ValeurInvalide => parametres("touches.probleme.valeur_invalide", &[]),
            GenreProbleme::ValeurIgnoree => parametres("touches.probleme.valeur_ignoree", &[]),
            GenreProbleme::HorsBornes => parametres("touches.probleme.hors_bornes", &[]),
            GenreProbleme::CleInconnue => parametres("touches.probleme.cle_inconnue", &[]),
            GenreProbleme::Doublon => parametres("touches.probleme.doublon", &[]),
        }
    }
}

/// Ce que la couche ferait de chaque ligne : les problèmes, dans l'ordre des lignes.
pub fn analyser(fichier: &Fichier) -> Vec<Probleme> {
    let mut problemes = Vec::new();
    let mut vues: Vec<&'static str> = Vec::new();
    for (i, ligne) in fichier.lignes.iter().enumerate() {
        let numero = i + 1;
        let (cle, valeur) = match entree_de(&ligne.texte) {
            None => continue,
            Some(Err(())) => {
                problemes.push(Probleme {
                    ligne: numero,
                    cle: code_de(&ligne.texte).to_owned(),
                    valeur: String::new(),
                    genre: GenreProbleme::SansEgal,
                });
                continue;
            }
            Some(Ok(entree)) => entree,
        };
        let probleme = |genre| Probleme {
            ligne: numero,
            cle: cle.to_owned(),
            valeur: valeur.to_owned(),
            genre,
        };
        if let Some(action) = action_nommee(cle) {
            if let Some(genre) = probleme_de_touches(action, valeur) {
                problemes.push(probleme(genre));
            } else if action.nature == Nature::Une && vues.contains(&action.cle) {
                problemes.push(probleme(GenreProbleme::Doublon));
            }
            vues.push(action.cle);
        } else if let Some(reglage) = reglage_nomme(cle) {
            match normaliser_reglage(reglage, valeur) {
                None if reglage.invalide_ignoree => problemes.push(probleme(GenreProbleme::ValeurIgnoree)),
                None => problemes.push(probleme(GenreProbleme::ValeurInvalide)),
                Some(_) if hors_bornes(reglage, valeur) => problemes.push(probleme(GenreProbleme::HorsBornes)),
                Some(_) if vues.contains(&reglage.cle) => problemes.push(probleme(GenreProbleme::Doublon)),
                Some(_) => {}
            }
            vues.push(reglage.cle);
        } else {
            problemes.push(probleme(GenreProbleme::CleInconnue));
        }
    }
    problemes
}

/// Ce que la couche refuserait dans les touches d'une action.
fn probleme_de_touches(action: &Action, valeur: &str) -> Option<GenreProbleme> {
    if est_sans_touche(valeur) {
        return None;
    }
    let morceaux: Vec<&str> = valeur.split(',').collect();
    if action.nature == Nature::Une && morceaux.len() > 1 {
        return Some(GenreProbleme::PlusieursTouches);
    }
    morceaux
        .iter()
        .find(|morceau| touche_virtuelle(morceau).is_none())
        .map(|morceau| GenreProbleme::ToucheInconnue(morceau.trim().to_owned()))
}

fn hors_bornes(reglage: &Reglage, valeur: &str) -> bool {
    match (reglage.genre, nombre(valeur)) {
        (Genre::Nombre { min, max, .. }, Some(v)) => v < min - 1e-12 || v > max + 1e-12,
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Conflits
// ---------------------------------------------------------------------------------------------------------------

/// Paires d'actions qui partagent une touche dans le fichier de la couche : un partage voulu par ses auteurs
/// (frein à main et saut, plongée et accroupi…), jamais signalé.
const PAIRES_VOULUES: [(&str, &str); 6] = [
    ("Handbrake", "X"),
    ("SwitchShoulder", "X"),
    ("Dive", "LS"),
    ("VehicleAim", "LT"),
    ("AircraftYawLeft", "RB"),
    ("AircraftYawRight", "DpadRight"),
];

/// Genre d'un conflit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenreConflit {
    /// Une touche sur plusieurs actions qui agissent en même temps.
    Partage,
    /// Une touche que la couche prend aussi pour elle (clé de texte du raccourci).
    Raccourci(&'static str),
}

/// Un avertissement de conflit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflit {
    /// Nom de la touche.
    pub touche: String,
    /// Noms des actions concernées (`MoveUp`…), dans l'ordre du catalogue.
    pub actions: Vec<&'static str>,
    pub genre: GenreConflit,
}

impl Conflit {
    /// Message en français.
    pub fn message(&self) -> String {
        let libelles: Vec<String> = self
            .actions
            .iter()
            .map(|cle| texte_avec("touches.conflit.action", &[("action", &libelle_action(cle))]))
            .collect();
        match self.genre {
            GenreConflit::Partage => texte_avec(
                "touches.conflit.partage",
                &[("touche", &self.touche), ("liste", &libelles.join(", "))],
            ),
            GenreConflit::Raccourci(raccourci) => texte_avec(
                "touches.conflit.raccourci",
                &[
                    ("touche", &self.touche),
                    ("action", &libelles.join(", ")),
                    ("detail", &texte(raccourci)),
                ],
            ),
        }
    }
}

/// Contextes où une action agit.
fn contextes(action: &Action) -> u8 {
    match action.portee {
        Portee::Manette => u8::MAX,
        Portee::Prioritaire(c) | Portee::Native(c) => c,
    }
}

fn paire_voulue(a: &str, b: &str) -> bool {
    PAIRES_VOULUES
        .iter()
        .any(|(x, y)| (*x == a && *y == b) || (*x == b && *y == a))
}

/// Les conflits du fichier : une touche partagée par deux actions qui agissent dans un même contexte (sauf un
/// partage voulu par la couche, [`PAIRES_VOULUES`]), et une touche que la couche prend aussi pour elle.
pub fn conflits(fichier: &Fichier) -> Vec<Conflit> {
    let valeurs: Vec<(&Action, ValeurAction)> = ACTIONS.iter().map(|a| (a, fichier.touches_de(a))).collect();
    let mut trouves: Vec<Conflit> = Vec::new();
    for (i, (a, touches_a)) in valeurs.iter().enumerate() {
        for (b, touches_b) in &valeurs[i + 1..] {
            if contextes(a) & contextes(b) == 0 || paire_voulue(a.cle, b.cle) {
                continue;
            }
            for &touche in &touches_a.virtuelles {
                if !touches_b
                    .virtuelles
                    .iter()
                    .any(|&autre| catalogue::se_recouvrent(touche, autre))
                {
                    continue;
                }
                let nom = nom_de_touche(touche);
                match trouves
                    .iter_mut()
                    .find(|c| c.genre == GenreConflit::Partage && c.touche == nom)
                {
                    Some(conflit) => {
                        for cle in [a.cle, b.cle] {
                            if !conflit.actions.contains(&cle) {
                                conflit.actions.push(cle);
                            }
                        }
                    }
                    None => trouves.push(Conflit {
                        touche: nom,
                        actions: vec![a.cle, b.cle],
                        genre: GenreConflit::Partage,
                    }),
                }
            }
        }
    }
    for conflit in &mut trouves {
        conflit
            .actions
            .sort_by_key(|cle| ACTIONS.iter().position(|a| a.cle == *cle));
    }
    for (action, touches) in &valeurs {
        for &touche in &touches.virtuelles {
            if let Some(raccourci) = catalogue::raccourci_de_la_couche(touche) {
                trouves.push(Conflit {
                    touche: nom_de_touche(touche),
                    actions: vec![action.cle],
                    genre: GenreConflit::Raccourci(raccourci),
                });
            }
        }
    }
    trouves
}

// ---------------------------------------------------------------------------------------------------------------
// Textes du catalogue
// ---------------------------------------------------------------------------------------------------------------

/// Libellé d'une action (`touches.action.<nom>.libelle`).
pub fn libelle_action(cle: &str) -> String {
    texte(&format!("touches.action.{}.libelle", catalogue::segment_de_texte(cle)))
}

/// Description d'une action (`touches.action.<nom>.description`).
pub fn description_action(cle: &str) -> String {
    texte(&format!(
        "touches.action.{}.description",
        catalogue::segment_de_texte(cle)
    ))
}

/// Libellé d'un réglage (`touches.reglage.<nom>.libelle`).
pub fn libelle_reglage(cle: &str) -> String {
    texte(&format!("touches.reglage.{}.libelle", catalogue::segment_de_texte(cle)))
}

/// Description d'un réglage (`touches.reglage.<nom>.description`).
pub fn description_reglage(cle: &str) -> String {
    texte(&format!(
        "touches.reglage.{}.description",
        catalogue::segment_de_texte(cle)
    ))
}

/// Libellé d'une valeur de choix (`touches.choix.<réglage>.<valeur>`).
pub fn libelle_choix(reglage: &str, valeur: &str) -> String {
    texte(&format!(
        "touches.choix.{}.{valeur}",
        catalogue::segment_de_texte(reglage)
    ))
}

/// Libellé d'un groupe (`touches.groupe.<id>`).
pub fn libelle_groupe(groupe: Groupe) -> String {
    texte(&format!("touches.groupe.{}", groupe.identifiant()))
}

/// Précision d'une touche de la souris (« clic gauche »), pour l'affichage.
pub fn precision_souris(touche: u8) -> Option<String> {
    let cle = match touche {
        1 => "touches.souris.mouse1",
        2 => "touches.souris.mouse2",
        4 => "touches.souris.mouse3",
        5 => "touches.souris.mouse4",
        6 => "touches.souris.mouse5",
        catalogue::MOLETTE_HAUT => "touches.souris.wheel_up",
        catalogue::MOLETTE_BAS => "touches.souris.wheel_down",
        _ => return None,
    };
    Some(texte(cle))
}

/// Toutes les clés de texte du catalogue (actions, réglages, choix, groupes, souris, raccourcis).
pub fn cles_du_catalogue() -> Vec<String> {
    let mut cles = Vec::new();
    for action in ACTIONS {
        let segment = catalogue::segment_de_texte(action.cle);
        cles.push(format!("touches.action.{segment}.libelle"));
        cles.push(format!("touches.action.{segment}.description"));
    }
    for reglage in REGLAGES {
        let segment = catalogue::segment_de_texte(reglage.cle);
        cles.push(format!("touches.reglage.{segment}.libelle"));
        cles.push(format!("touches.reglage.{segment}.description"));
        if let Genre::Choix { valeurs, .. } = reglage.genre {
            cles.extend(valeurs.iter().map(|v| format!("touches.choix.{segment}.{v}")));
        }
    }
    cles.extend(
        Groupe::TOUS
            .iter()
            .map(|g| format!("touches.groupe.{}", g.identifiant())),
    );
    for souris in [
        "mouse1",
        "mouse2",
        "mouse3",
        "mouse4",
        "mouse5",
        "wheel_up",
        "wheel_down",
    ] {
        cles.push(format!("touches.souris.{souris}"));
    }
    for raccourci in ["f5", "f6", "f7", "f8", "f9", "f10", "crochets"] {
        cles.push(format!("touches.raccourci.{raccourci}"));
    }
    cles
}

// ---------------------------------------------------------------------------------------------------------------
// Valeurs demandées
// ---------------------------------------------------------------------------------------------------------------

/// Valeur à écrire pour une action, contrôlée : chaque nom est connu de la couche, une seule touche pour une action
/// qui n'en prend qu'une, aucun doublon ; `none` (ou vide) retire toutes les touches.
pub fn valeur_d_action(action: &Action, demandee: &str) -> Result<String, Echec> {
    if est_sans_touche(demandee) {
        return Ok("none".to_owned());
    }
    let mut noms: Vec<String> = Vec::new();
    let mut vues: Vec<u8> = Vec::new();
    for morceau in demandee.split(',') {
        let touche = touche_virtuelle(morceau).ok_or_else(|| {
            Echec::valeur(texte_avec(
                "touches.refus.touche_inconnue",
                &[("touche", morceau.trim()), ("action", action.cle)],
            ))
        })?;
        if !vues.contains(&touche) {
            vues.push(touche);
            noms.push(nom_de_touche(touche));
        }
    }
    if action.nature == Nature::Une && noms.len() > 1 {
        return Err(Echec::valeur(texte_avec(
            "touches.refus.une_seule",
            &[("action", action.cle), ("valeur", demandee.trim())],
        )));
    }
    Ok(noms.join(", "))
}

/// Valeur à écrire pour un réglage, contrôlée : interrupteur, nombre dans ses bornes, ou valeur permise.
pub fn valeur_de_reglage(reglage: &Reglage, demandee: &str) -> Result<String, Echec> {
    let invalide = |cle: &'static str, permis: String| {
        Echec::valeur(texte_avec(
            cle,
            &[("cle", reglage.cle), ("valeur", demandee.trim()), ("liste", &permis)],
        ))
    };
    match reglage.genre {
        Genre::Interrupteur => interrupteur(demandee)
            .map(|v| if v { "1" } else { "0" }.to_owned())
            .ok_or_else(|| invalide("touches.refus.valeur_invalide", "1, 0".to_owned())),
        Genre::Nombre {
            min, max, decimales, ..
        } => {
            let bornes = format!("{} … {}", ecrire_nombre(min, decimales), ecrire_nombre(max, decimales));
            let v = nombre(demandee).ok_or_else(|| invalide("touches.refus.valeur_invalide", bornes.clone()))?;
            if v < min - 1e-12 || v > max + 1e-12 {
                return Err(invalide("touches.refus.hors_bornes", bornes));
            }
            Ok(ecrire_nombre(v, decimales))
        }
        Genre::Choix { valeurs, .. } => normaliser_reglage(reglage, demandee)
            .ok_or_else(|| invalide("touches.refus.valeur_invalide", valeurs.join(", "))),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Base du profil et état
// ---------------------------------------------------------------------------------------------------------------

/// D'où vient la base d'un profil : le fichier que la couche lirait sans JLVI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrigineBase {
    /// La variable `LARP_MNK_BINDINGS` du profil (sous sa copie des sauvegardes).
    Variable,
    /// `bindings.ini` du paquet (à côté du dossier `bin` de l'exe).
    Paquet,
    /// `bindings.ini` à côté de l'exe.
    Exe,
    /// `<copie des sauvegardes>\larp\bindings.ini` (`LARP_DATA_DIR`).
    Donnees,
    /// Aucun fichier : le fichier par défaut de la couche ([`catalogue::FICHIER_DE_LA_COUCHE`]).
    Couche,
}

/// Base d'un profil : les valeurs « du paquet ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub origine: OrigineBase,
    /// Le fichier lu, sauf pour [`OrigineBase::Couche`].
    pub chemin: Option<PathBuf>,
    pub fichier: Fichier,
}

impl Base {
    /// Phrase qui dit d'où viennent les valeurs du paquet.
    pub fn description(&self) -> String {
        let fichier = self
            .chemin
            .as_ref()
            .map(|chemin| chemin.display().to_string())
            .unwrap_or_default();
        let cle = match self.origine {
            OrigineBase::Variable => "touches.base.variable",
            OrigineBase::Paquet => "touches.base.paquet",
            OrigineBase::Exe => "touches.base.exe",
            OrigineBase::Donnees => "touches.base.donnees",
            OrigineBase::Couche => "touches.base.couche",
        };
        texte_avec(cle, &[("fichier", &fichier)])
    }
}

/// Fichier des touches d'un profil : `<racine>\touches\<PROFIL>.ini`.
pub fn fichier_du_profil(racine: &Path, profil: &str) -> PathBuf {
    racine.join(DOSSIER).join(format!("{profil}.ini"))
}

/// Lit un fichier de touches : au plus [`TAILLE_MAX`] octets, en UTF-8 (BOM permis), comme la couche
/// (`read_to_string`). Lecture seule.
pub fn lire_fichier(chemin: &Path) -> Result<Fichier, Echec> {
    let mut octets = Vec::new();
    fs::File::open(chemin)
        .and_then(|fichier| fichier.take(TAILLE_MAX as u64 + 1).read_to_end(&mut octets))
        .map_err(|e| erreur_lecture(chemin, &e))?;
    if octets.len() > TAILLE_MAX {
        return Err(Echec::refus(texte_avec(
            "touches.refus.trop_grand",
            &[
                ("fichier", &chemin.display().to_string()),
                ("nombre", &(TAILLE_MAX / 1024).to_string()),
            ],
        )));
    }
    let texte = String::from_utf8(octets).map_err(|_| {
        Echec::refus(texte_avec(
            "touches.refus.illisible",
            &[("fichier", &chemin.display().to_string())],
        ))
    })?;
    Ok(Fichier::lire(&texte))
}

/// Base d'un profil : le `bindings.ini` que la couche lirait sans JLVI, dans son ordre de recherche
/// (`resolve_bindings_path` de `mnk.rs`) : la variable `LARP_MNK_BINDINGS` du profil, puis `bindings.ini` du paquet
/// (l'exe étant dans `bin`), à côté de l'exe, sous `<copie>\larp` ; sinon le fichier par défaut de la couche.
/// Lecture seule.
pub fn base_du_profil(profil: &Profil, racine: &Path) -> Result<Base, Echec> {
    let couche = || Base {
        origine: OrigineBase::Couche,
        chemin: None,
        fichier: Fichier::lire(catalogue::FICHIER_DE_LA_COUCHE),
    };
    let lue = |origine, chemin: PathBuf| -> Result<Base, Echec> {
        Ok(Base {
            origine,
            fichier: lire_fichier(&chemin)?,
            chemin: Some(chemin),
        })
    };
    if let Some(modele) = profil.variable(VARIABLE) {
        let jeu = profil.dossier_jeu().unwrap_or_default();
        let chemin = PathBuf::from(profil.developper(modele, racine, &jeu));
        return if chemin.is_file() {
            lue(OrigineBase::Variable, chemin)
        } else {
            Ok(couche())
        };
    }
    let exe = Path::new(&profil.paquet.dossier).join(&profil.paquet.exe);
    let dossier_exe = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let dans_bin = dossier_exe
        .file_name()
        .is_some_and(|nom| nom.to_string_lossy().eq_ignore_ascii_case("bin"));
    let mut candidats = Vec::new();
    if dans_bin && let Some(paquet) = dossier_exe.parent() {
        candidats.push((OrigineBase::Paquet, paquet.join(NOM_FICHIER_COUCHE)));
    }
    candidats.push((OrigineBase::Exe, dossier_exe.join(NOM_FICHIER_COUCHE)));
    candidats.push((
        OrigineBase::Donnees,
        profil.chemin_donnees(racine).join("larp").join(NOM_FICHIER_COUCHE),
    ));
    match candidats.into_iter().find(|(_, chemin)| chemin.is_file()) {
        Some((origine, chemin)) => lue(origine, chemin),
        None => Ok(couche()),
    }
}

/// Touches d'un profil : son fichier s'il existe, sinon sa base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Etat {
    pub profil: String,
    /// `<racine>\touches\<PROFIL>.ini`.
    pub fichier: PathBuf,
    /// Le fichier du profil existe : JLVI tient `LARP_MNK_BINDINGS`.
    pub personnalise: bool,
    pub base: Base,
    /// Les touches en vigueur : le fichier du profil, sinon la base.
    pub courant: Fichier,
}

impl Etat {
    /// Problèmes du fichier en vigueur.
    pub fn problemes(&self) -> Vec<Probleme> {
        analyser(&self.courant)
    }

    /// Conflits du fichier en vigueur.
    pub fn conflits(&self) -> Vec<Conflit> {
        conflits(&self.courant)
    }
}

/// Remarques sur le profil : `LARP_MNK=0` coupe le clavier et la souris, `LARP_PROMPTS` remplace `Prompts`.
pub fn remarques_du_profil(profil: &Profil) -> Vec<String> {
    let mut remarques = Vec::new();
    if profil
        .variable("LARP_MNK")
        .is_some_and(|valeur| interrupteur(valeur) == Some(false))
    {
        remarques.push(texte("touches.remarque.mnk_coupe"));
    }
    if let Some(valeur) = profil.variable("LARP_PROMPTS") {
        remarques.push(texte_avec("touches.remarque.prompts", &[("valeur", valeur)]));
    }
    remarques
}

fn refus_lien(chemin: &Path) -> Echec {
    Echec::refus(texte_avec(
        "refus.lien_sous_racine",
        &[("chemin", &chemin.display().to_string())],
    ))
}

/// Indique si le fichier existe ; refuse un lien, une jonction ou un dossier à sa place.
fn fichier_present(chemin: &Path) -> Result<bool, Echec> {
    match fs::symlink_metadata(chemin) {
        Ok(infos) if infos.file_type().is_symlink() || !infos.is_file() => Err(refus_lien(chemin)),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(erreur_lecture(chemin, &e)),
    }
}

/// Refuse un dossier `touches` qui serait un lien ou une jonction.
fn refuser_dossier_lien(racine: &Path) -> Result<(), Echec> {
    let dossier = racine.join(DOSSIER);
    if fs::symlink_metadata(&dossier).is_ok_and(|infos| infos.file_type().is_symlink()) {
        return Err(refus_lien(&dossier));
    }
    Ok(())
}

/// Les touches d'un profil. Lecture seule.
pub fn lire(profil: &Profil, racine: &Path) -> Result<Etat, Echec> {
    let fichier = fichier_du_profil(racine, &profil.nom);
    let base = base_du_profil(profil, racine)?;
    refuser_dossier_lien(racine)?;
    let personnalise = fichier_present(&fichier)?;
    let courant = if personnalise {
        lire_fichier(&fichier)?
    } else {
        base.fichier.clone()
    };
    Ok(Etat {
        profil: profil.nom.clone(),
        fichier,
        personnalise,
        base,
        courant,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Écriture
// ---------------------------------------------------------------------------------------------------------------

/// Où et pour qui écrire : la racine de JLVI, le profil, et ses dossiers protégés (jeu, paquet, sauvegardes, autres
/// lanceurs : [`crate::gardes::proteges_des_donnees`]).
pub struct Ecriture<'a> {
    pub racine: &'a Path,
    pub profil: &'a Profil,
    pub proteges: &'a ListeProtegee,
}

/// Un changement demandé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changement {
    /// Pose la valeur d'une action (noms de touches séparés par des virgules, ou `none`) ou d'un réglage.
    Poser { cle: String, valeur: String },
    /// Remet une action ou un réglage à la valeur du paquet.
    Defaut { cle: String },
    /// Remet tout le fichier comme celui du paquet.
    ToutDefaut,
    /// Remplace le fichier par un fichier importé, validé en entier avant toute écriture.
    Importer { contenu: String },
    /// Échange les lettres des touches pour une disposition du clavier (voir [`Disposition`]) : une seule fois, la
    /// marque [`MARQUE_ADAPTATION`] le dit ; `Qwerty` défait l'échange. Refusé quand la couche lit les lettres par
    /// position ([`LectureDesLettres::par_lettres_imprimees`]).
    Adapter(Disposition),
    /// Ajoute une touche à celles d'une action, telles qu'elles sont sur le disque.
    AjouterTouche { cle: String, touche: String },
    /// Retire une touche d'une action, telle qu'elle est sur le disque.
    RetirerTouche { cle: String, touche: String },
    /// Pose d'un coup les touches d'un schéma de commandes à pied ([`Schema`]), en une seule écriture.
    Schema(Schema),
}

/// Schéma des commandes à pied (lanceur 0.4.0) : les deux schémas de manette que le jeu propose, rendus au clavier.
/// Repris du lanceur de vodka-rdna v1.4.1-pre.1 (GPL-3.0, `launcher\src\main.ts`, boutons de préréglage des touches,
/// #81) : seules les actions `A`, `B`, `X`, `LS`, `View` et `Sprint` et le réglage `SprintMode` changent ; toutes les
/// autres touches restent celles du fichier. Aucune lettre échangée par « Adapter les lettres » n'est concernée
/// (R, X, V et M sont à la même place en AZERTY et en QWERTZ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schema {
    /// Le schéma par défaut de la couche : Maj pour courir, Espace pour sauter, Ctrl pour s'accroupir, R pour
    /// recharger, course par appuis répétés.
    Classique,
    /// Le schéma « Standard » de la manette : Espace pour sauter, Ctrl pour s'accroupir, R pour recharger, Maj
    /// maintenue pour courir.
    Standard,
}

impl Schema {
    /// Les deux schémas, dans l'ordre de la page.
    pub const TOUS: [Schema; 2] = [Schema::Classique, Schema::Standard];

    /// Identifiant : `classique` ou `standard`.
    pub fn identifiant(self) -> &'static str {
        match self {
            Schema::Classique => "classique",
            Schema::Standard => "standard",
        }
    }

    /// Schéma d'un identifiant.
    pub fn depuis(identifiant: &str) -> Option<Schema> {
        Schema::TOUS.into_iter().find(|s| s.identifiant() == identifiant.trim())
    }

    /// Valeurs posées : `(clé, valeur)` dans l'ordre du fichier de la couche.
    pub fn valeurs(self) -> [(&'static str, &'static str); 7] {
        match self {
            Schema::Classique => [
                ("Sprint", "none"),
                ("SprintMode", "tap"),
                ("A", "Shift, Enter"),
                ("B", "R, Backspace"),
                ("X", "Space, X"),
                ("LS", "Ctrl"),
                ("View", "V, M"),
            ],
            Schema::Standard => [
                ("Sprint", "none"),
                ("SprintMode", "hold"),
                ("A", "Space, Enter"),
                ("B", "Ctrl, Backspace"),
                ("X", "R, X"),
                ("LS", "Shift"),
                ("View", "V, M"),
            ],
        }
    }

    /// Le fichier pose déjà toutes les valeurs de ce schéma.
    pub fn applique(self, fichier: &Fichier) -> bool {
        self.valeurs().into_iter().all(|(cle, valeur)| {
            if let Some(action) = action_nommee(cle) {
                valeur_d_action(action, valeur).is_ok_and(|attendue| {
                    let courant = fichier.touches_de(action);
                    courant.presente && courant.texte().eq_ignore_ascii_case(&attendue)
                })
            } else if let Some(reglage) = reglage_nomme(cle) {
                let (courant, presente) = fichier.valeur_de(reglage);
                presente && courant.eq_ignore_ascii_case(valeur)
            } else {
                false
            }
        })
    }
}

/// Ce qu'une écriture a fait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompteRendu {
    /// Le fichier du profil.
    pub fichier: PathBuf,
    /// Le fichier vient d'être créé.
    pub cree: bool,
    /// Rien n'a changé : rien n'a été écrit.
    pub inchange: bool,
    /// Instantané de l'ancienne version, s'il en a été pris un.
    pub instantane: Option<PathBuf>,
    /// Message en français.
    pub message: String,
}

/// Applique un changement au fichier du profil (créé depuis la base au premier changement). Tout est contrôlé avant
/// la première écriture : la valeur, le fichier qui en résulte (aucun problème bloquant, sauf « tout remettre »), la
/// racine et ses sous-dossiers, le fichier lui-même. Rien n'est écrit si rien ne change.
pub fn appliquer(ecriture: &Ecriture<'_>, changement: &Changement) -> Result<CompteRendu, Echec> {
    let etat = lire(ecriture.profil, ecriture.racine)?;
    let Nouveau {
        fichier: nouveau,
        cle: cle_message,
        valeur: valeur_message,
        remise,
    } = nouveau_fichier(ecriture.profil, &etat, changement)?;
    if !matches!(changement, Changement::ToutDefaut)
        && let Some(probleme) = analyser(&nouveau).into_iter().find(Probleme::bloquant)
    {
        let cle = if matches!(changement, Changement::Importer { .. }) {
            "touches.refus.import_invalide"
        } else {
            "touches.refus.fichier_bloque"
        };
        return Err(Echec::refus(texte_avec(cle, &[("detail", &probleme.message())])));
    }
    if let Changement::Importer { .. } = changement
        && nouveau.entrees().iter().all(|e| action_nommee(&e.cle).is_none())
    {
        return Err(Echec::refus(texte("touches.refus.import_vide")));
    }
    let libelle = if action_nommee(&cle_message).is_some() {
        libelle_action(&cle_message)
    } else if reglage_nomme(&cle_message).is_some() {
        libelle_reglage(&cle_message)
    } else {
        String::new()
    };
    let message = |cle: &str| {
        texte_avec(
            cle,
            &[
                ("profil", &ecriture.profil.nom),
                ("cle", &cle_message),
                ("libelle", &libelle),
                ("valeur", &valeur_message),
                ("fichier", &etat.fichier.display().to_string()),
            ],
        )
    };
    if nouveau.texte() == etat.courant.texte() {
        return Ok(CompteRendu {
            fichier: etat.fichier.clone(),
            cree: false,
            inchange: true,
            instantane: None,
            message: message("touches.ecrit.inchange"),
        });
    }
    let sous_dossiers: &[&str] = if etat.personnalise {
        &[DOSSIER, DOSSIER_INSTANTANES]
    } else {
        &[DOSSIER]
    };
    verifier_ecriture(ecriture, sous_dossiers)?;
    let instantane = if etat.personnalise {
        prendre_instantane(ecriture.racine, &etat.fichier, &ecriture.profil.nom)?
    } else {
        None
    };
    ecrire(&etat.fichier, &nouveau.texte())?;
    let cle = match changement {
        Changement::Poser { .. } | Changement::AjouterTouche { .. } | Changement::RetirerTouche { .. } => {
            "touches.ecrit.modifie"
        }
        Changement::Defaut { .. } => "touches.ecrit.defaut",
        Changement::ToutDefaut => "touches.ecrit.tout_defaut",
        Changement::Importer { .. } => "touches.ecrit.importe",
        Changement::Adapter(Disposition::Qwerty) => "",
        Changement::Adapter(_) => "touches.ecrit.adapte",
        Changement::Schema(_) => "touches.ecrit.schema",
    };
    let mut morceaux = Vec::new();
    if !etat.personnalise {
        morceaux.push(message("touches.ecrit.cree"));
    }
    if let Some((disposition, changees)) = &remise {
        morceaux.push(texte_avec(
            "touches.ecrit.remises_qwerty",
            &[
                ("cle", &disposition.identifiant().to_ascii_uppercase()),
                ("valeur", changees),
            ],
        ));
    }
    if !cle.is_empty() {
        morceaux.push(message(cle));
    }
    if let Some(instantane) = &instantane {
        morceaux.push(texte_avec(
            "touches.ecrit.instantane",
            &[("fichier", &instantane.display().to_string())],
        ));
    }
    Ok(CompteRendu {
        fichier: etat.fichier.clone(),
        cree: !etat.personnalise,
        inchange: false,
        instantane,
        message: morceaux.join(" "),
    })
}

/// Le fichier après un changement, la clé et la valeur à citer dans le message, et les lettres remises comme sur un
/// clavier QWERTY en chemin (passage à un mode par position d'un fichier adapté).
struct Nouveau {
    fichier: Fichier,
    cle: String,
    valeur: String,
    remise: Option<(Disposition, String)>,
}

impl Nouveau {
    fn simple(fichier: Fichier, cle: impl Into<String>, valeur: impl Into<String>) -> Self {
        Self {
            fichier,
            cle: cle.into(),
            valeur: valeur.into(),
            remise: None,
        }
    }
}

/// Défait l'échange de lettres de « Adapter » s'il y en a un (marque retirée) : rend la disposition défaite et les
/// changements.
fn remettre_le_qwerty(etat: &Etat, fichier: &mut Fichier) -> Option<(Disposition, String)> {
    let disposition = disposition_adaptee(etat)?;
    let changees = fichier.echanger_lettres(disposition);
    fichier.marquer_adaptation(None);
    Some((disposition, changees.join(" · ")))
}

/// Le fichier après le changement, avec la clé et la valeur à citer dans le message.
fn nouveau_fichier(profil: &Profil, etat: &Etat, changement: &Changement) -> Result<Nouveau, Echec> {
    let mut nouveau = etat.courant.clone();
    let inconnue = |cle: &str| Echec::valeur(texte_avec("touches.refus.cle_inconnue", &[("cle", cle.trim())]));
    let disposition = reglage_de_disposition();
    match changement {
        Changement::Poser { cle, valeur } => {
            if let Some(action) = action_nommee(cle) {
                let valeur = valeur_d_action(action, valeur)?;
                nouveau.poser(action.cle, action.alias, &valeur);
                Ok(Nouveau::simple(nouveau, action.cle, valeur))
            } else if let Some(reglage) = reglage_nomme(cle) {
                let valeur = valeur_de_reglage(reglage, valeur)?;
                // Lire par position un fichier écrit pour le QWERTY : les lettres échangées par « Adapter » sont
                // d'abord remises, dans la même écriture.
                let remise = if reglage.cle == disposition.cle && valeur != "auto" {
                    remettre_le_qwerty(etat, &mut nouveau)
                } else {
                    None
                };
                nouveau.poser(reglage.cle, reglage.alias, &valeur);
                Ok(Nouveau {
                    remise,
                    ..Nouveau::simple(nouveau, reglage.cle, valeur)
                })
            } else {
                Err(inconnue(cle))
            }
        }
        Changement::AjouterTouche { cle, touche } | Changement::RetirerTouche { cle, touche } => {
            let action = action_nommee(cle).ok_or_else(|| inconnue(cle))?;
            let courant = etat.courant.touches_de(action);
            let demandee = touche_virtuelle(touche).ok_or_else(|| {
                Echec::valeur(texte_avec(
                    "touches.refus.touche_inconnue",
                    &[("touche", touche.trim()), ("action", action.cle)],
                ))
            })?;
            let mut noms: Vec<String> = courant.noms.clone();
            if matches!(changement, Changement::AjouterTouche { .. }) {
                noms.push(nom_de_touche(demandee));
            } else {
                noms.retain(|nom| touche_virtuelle(nom) != Some(demandee));
            }
            let valeur = valeur_d_action(action, &noms.join(", "))?;
            nouveau.poser(action.cle, action.alias, &valeur);
            Ok(Nouveau::simple(nouveau, action.cle, valeur))
        }
        Changement::Defaut { cle } => {
            let base = &etat.base.fichier;
            let (nom, alias, valeur) = if let Some(action) = action_nommee(cle) {
                let valeur = base.touches_de(action);
                (action.cle, action.alias, valeur.presente.then(|| valeur.texte()))
            } else if let Some(reglage) = reglage_nomme(cle) {
                let (valeur, presente) = base.valeur_de(reglage);
                (reglage.cle, reglage.alias, presente.then_some(valeur))
            } else {
                return Err(inconnue(cle));
            };
            let remise = match &valeur {
                Some(valeur) if nom == disposition.cle && valeur != "auto" => remettre_le_qwerty(etat, &mut nouveau),
                _ => None,
            };
            let affichee = match &valeur {
                Some(valeur) => {
                    nouveau.poser(nom, alias, valeur);
                    valeur.clone()
                }
                None => {
                    nouveau.retirer(nom, alias);
                    texte("touches.valeur_de_la_couche")
                }
            };
            Ok(Nouveau {
                remise,
                ..Nouveau::simple(nouveau, nom, affichee)
            })
        }
        Changement::ToutDefaut => Ok(Nouveau::simple(etat.base.fichier.clone(), "", "")),
        Changement::Importer { contenu } => {
            if contenu.len() > TAILLE_MAX {
                return Err(Echec::refus(texte_avec(
                    "touches.refus.import_trop_grand",
                    &[("nombre", &(TAILLE_MAX / 1024).to_string())],
                )));
            }
            Ok(Nouveau::simple(Fichier::lire(contenu), "", ""))
        }
        Changement::Schema(schema) => {
            for (cle, valeur) in schema.valeurs() {
                if let Some(action) = action_nommee(cle) {
                    let valeur = valeur_d_action(action, valeur)?;
                    nouveau.poser(action.cle, action.alias, &valeur);
                } else if let Some(reglage) = reglage_nomme(cle) {
                    let valeur = valeur_de_reglage(reglage, valeur)?;
                    nouveau.poser(reglage.cle, reglage.alias, &valeur);
                } else {
                    return Err(inconnue(cle));
                }
            }
            Ok(Nouveau::simple(
                nouveau,
                "",
                texte(&format!("touches.schema.{}.nom", schema.identifiant())),
            ))
        }
        Changement::Adapter(Disposition::Qwerty) => {
            let remise = remettre_le_qwerty(etat, &mut nouveau);
            Ok(Nouveau {
                remise,
                ..Nouveau::simple(nouveau, "", "")
            })
        }
        Changement::Adapter(voulue) => {
            let lecture = lecture_des_lettres(profil, &etat.courant);
            if !lecture.par_lettres_imprimees() {
                return Err(Echec::valeur(texte_avec(
                    "touches.refus.adapter_par_position",
                    &[("valeur", &lecture.effective)],
                )));
            }
            let deja = disposition_adaptee(etat);
            if deja == Some(*voulue) {
                return Ok(Nouveau::simple(nouveau, voulue.identifiant().to_ascii_uppercase(), ""));
            }
            // Une autre adaptation est d'abord défaite : les lettres ne sont échangées qu'une fois.
            let remise = match deja {
                Some(_) => remettre_le_qwerty(etat, &mut nouveau),
                None => None,
            };
            let changees = nouveau.echanger_lettres(*voulue);
            nouveau.marquer_adaptation(Some(*voulue));
            Ok(Nouveau {
                remise,
                ..Nouveau::simple(nouveau, voulue.identifiant().to_ascii_uppercase(), changees.join(" · "))
            })
        }
    }
}

/// Contrôle de la racine et des sous-dossiers écrits (S1, S7), et du fichier du profil, qui ne doit pas être un lien.
fn verifier_ecriture(ecriture: &Ecriture<'_>, sous_dossiers: &[&str]) -> Result<(), Echec> {
    ecriture
        .proteges
        .verifier_racine(&ecriture.profil.nom, ecriture.racine, sous_dossiers)
        .map_err(Echec::chemin)?;
    let fichier = fichier_du_profil(ecriture.racine, &ecriture.profil.nom);
    fichier_present(&fichier)?;
    ecriture
        .proteges
        .verifier_destination(&ecriture.profil.nom, &fichier)
        .map_err(Echec::chemin)?;
    Ok(())
}

/// Écriture atomique, dossier créé au besoin.
fn ecrire(chemin: &Path, contenu: &str) -> Result<(), Echec> {
    if let Some(dossier) = chemin.parent() {
        fs::create_dir_all(dossier).map_err(|e| erreur_ecriture(dossier, &e))?;
    }
    config::ecrire_atomique(chemin, contenu.as_bytes()).map_err(|e| Echec::config(&e))
}

/// Horodatage à la minute (`AAAAMMJJ-HHMM`), pour les instantanés.
fn minute() -> String {
    let mut horodatage = Horodatage::maintenant().pour_nom_de_fichier();
    horodatage.truncate(13);
    horodatage
}

/// Copie l'ancienne version du fichier du profil dans `touches\instantanes\<PROFIL>-AAAAMMJJ-HHMM.ini`. Un instantané
/// de la même minute existe déjà : il garde la version d'avant la première modification de la minute, rien n'est
/// pris. Aucun instantané n'est jamais retiré.
fn prendre_instantane(racine: &Path, fichier: &Path, profil: &str) -> Result<Option<PathBuf>, Echec> {
    let cible = racine
        .join(DOSSIER_INSTANTANES)
        .join(format!("{profil}-{}.ini", minute()));
    if fs::symlink_metadata(&cible).is_ok() {
        return Ok(None);
    }
    let contenu = fs::read(fichier).map_err(|e| erreur_lecture(fichier, &e))?;
    if let Some(dossier) = cible.parent() {
        fs::create_dir_all(dossier).map_err(|e| erreur_ecriture(dossier, &e))?;
    }
    config::ecrire_atomique(&cible, &contenu).map_err(|e| Echec::config(&e))?;
    Ok(Some(cible))
}

/// Nom libre dans un dossier : `<nom>.ini`, sinon `<nom>-2.ini`, `<nom>-3.ini`…
fn nom_libre(dossier: &Path, nom: &str) -> PathBuf {
    let premier = dossier.join(format!("{nom}.ini"));
    if fs::symlink_metadata(&premier).is_err() {
        return premier;
    }
    (2..)
        .map(|n| dossier.join(format!("{nom}-{n}.ini")))
        .find(|chemin| fs::symlink_metadata(chemin).is_err())
        .unwrap_or(premier)
}

/// Déplace un fichier de touches dans `touches\instantanes` sous un nom libre (renommage ; sinon copie atomique puis
/// retrait de l'original, qui est le nôtre).
fn deplacer_de_cote(racine: &Path, fichier: &Path, nom: &str) -> Result<PathBuf, Echec> {
    let dossier = racine.join(DOSSIER_INSTANTANES);
    fs::create_dir_all(&dossier).map_err(|e| erreur_ecriture(&dossier, &e))?;
    let cible = nom_libre(&dossier, nom);
    if fs::rename(fichier, &cible).is_err() {
        let contenu = fs::read(fichier).map_err(|e| erreur_lecture(fichier, &e))?;
        config::ecrire_atomique(&cible, &contenu).map_err(|e| Echec::config(&e))?;
        fs::remove_file(fichier).map_err(|e| erreur_ecriture(fichier, &e))?;
    }
    Ok(cible)
}

/// Le profil `ancien` est renommé `nouveau` : son fichier de touches le suit. Un fichier orphelin qui portait déjà le
/// nouveau nom est d'abord mis de côté. Rien si le profil n'avait pas de touches propres.
pub fn suivre_renommage(
    racine: &Path,
    proteges: &ListeProtegee,
    ancien: &str,
    nouveau: &str,
) -> Result<Option<PathBuf>, Echec> {
    let depart = fichier_du_profil(racine, ancien);
    if !fichier_present(&depart)? {
        return Ok(None);
    }
    proteges
        .verifier_racine(nouveau, racine, &[DOSSIER, DOSSIER_INSTANTANES])
        .map_err(Echec::chemin)?;
    let arrivee = fichier_du_profil(racine, nouveau);
    if !ancien.eq_ignore_ascii_case(nouveau) && fichier_present(&arrivee)? {
        deplacer_de_cote(racine, &arrivee, &format!("remplace-{nouveau}-{}", minute()))?;
    }
    fs::rename(&depart, &arrivee).map_err(|e| erreur_ecriture(&arrivee, &e))?;
    Ok(Some(arrivee))
}

/// Le profil `nom` est supprimé : son fichier de touches est mis de côté dans `touches\instantanes`
/// (`supprime-<PROFIL>-AAAAMMJJ-HHMM.ini`), jamais effacé. Rien si le profil n'avait pas de touches propres.
pub fn mettre_de_cote(racine: &Path, proteges: &ListeProtegee, nom: &str) -> Result<Option<PathBuf>, Echec> {
    let fichier = fichier_du_profil(racine, nom);
    if !fichier_present(&fichier)? {
        return Ok(None);
    }
    proteges
        .verifier_racine(nom, racine, &[DOSSIER, DOSSIER_INSTANTANES])
        .map_err(Echec::chemin)?;
    deplacer_de_cote(racine, &fichier, &format!("supprime-{nom}-{}", minute())).map(Some)
}

/// Exporte les touches en vigueur du profil vers `chemin`, qui ne doit être dans aucun dossier protégé. Un fichier
/// existant n'est remplacé qu'avec `remplacer`.
pub fn exporter_vers(ecriture: &Ecriture<'_>, chemin: &Path, remplacer: bool) -> Result<PathBuf, Echec> {
    let etat = lire(ecriture.profil, ecriture.racine)?;
    let est_ini = chemin
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ini"));
    if !est_ini || chemins::chemin_final_au_mieux(chemin).ok() == chemins::chemin_final_au_mieux(&etat.fichier).ok() {
        return Err(Echec::refus(texte_avec(
            "touches.refus.export_nom",
            &[("fichier", &chemin.display().to_string())],
        )));
    }
    ecriture
        .proteges
        .verifier_destination(&ecriture.profil.nom, chemin)
        .map_err(Echec::chemin)?;
    if fichier_present(chemin)? && !remplacer {
        return Err(Echec::refus(texte_avec(
            "touches.refus.export_existe",
            &[("fichier", &chemin.display().to_string())],
        )));
    }
    ecrire(chemin, &etat.courant.texte())?;
    Ok(chemin.to_path_buf())
}

/// Exporte les touches en vigueur du profil dans `<racine>\touches\exports\<PROFIL>-AAAAMMJJ-HHMMSS.ini`.
pub fn exporter_dans_la_racine(ecriture: &Ecriture<'_>) -> Result<PathBuf, Echec> {
    ecriture
        .proteges
        .verifier_racine(&ecriture.profil.nom, ecriture.racine, &[DOSSIER, DOSSIER_EXPORTS])
        .map_err(Echec::chemin)?;
    let dossier = ecriture.racine.join(DOSSIER_EXPORTS);
    let nom = format!(
        "{}-{}",
        ecriture.profil.nom,
        Horodatage::maintenant().pour_nom_de_fichier()
    );
    exporter_vers(ecriture, &nom_libre(&dossier, &nom), false)
}

/// Fichier des touches à donner à la couche (`LARP_MNK_BINDINGS`) : `None` s'il n'existe pas (la couche cherche
/// alors elle-même, comme sans JLVI) ; sinon son chemin final, après contrôle : ni le dossier `touches` ni le
/// fichier ne sont des liens, et le chemin final reste sous `<racine>\touches`.
pub fn fichier_pour_lancement(racine: &Path, profil: &str) -> Result<Option<CheminFinal>, Echec> {
    let fichier = fichier_du_profil(racine, profil);
    let dossier = racine.join(DOSSIER);
    match fs::symlink_metadata(&dossier) {
        Err(_) => return Ok(None),
        Ok(infos) if infos.file_type().is_symlink() || !infos.is_dir() => return Err(refus_lien(&dossier)),
        Ok(_) => {}
    }
    if !fichier_present(&fichier)? {
        return Ok(None);
    }
    let final_dossier = chemins::chemin_final(&dossier).map_err(|e| erreur_lecture(&dossier, &e))?;
    let final_fichier = chemins::chemin_final(&fichier).map_err(|e| erreur_lecture(&fichier, &e))?;
    if !final_fichier.est_dans(&final_dossier) {
        return Err(refus_lien(&fichier));
    }
    Ok(Some(final_fichier))
}

#[cfg(test)]
mod tests;
