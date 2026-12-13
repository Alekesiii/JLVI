//! Aide au rapport du PortWatch Lab : après une partie, ce que le formulaire du Lab demande, tiré du journal de la
//! partie (et de son bilan), prêt à copier en texte anglais. **Rien n'est envoyé nulle part** : le testeur copie le
//! bloc lui-même.
//!
//! Ce que le journal donne ([`analyser`], fonction pure) :
//! - **étape la plus avancée** ([`Etape`]) : aucune ligne du jeu (ne démarre pas), des lignes mais aucune image (l'exe
//!   tourne), une image (ligne d'images/s ou chaîne d'échange), des images pendant [`SECONDES_MENU`] s sans le monde
//!   (menu principal), une ligne d'images/s à [`OBJETS_DANS_LE_MONDE`] objets par image ou plus (dans le monde), et
//!   « jouable » : au moins [`JOUABLE_MINUTES`] min dans le monde, à [`JOUABLE_IPS`] images/s ou plus en moyenne, sans
//!   plantage ;
//! - **temps joué** : de la marque `[jlvi:debut]` à la marque `[jlvi:fin]` (sinon à la dernière ligne datée) ; **temps
//!   dans le monde** : les écarts entre deux lignes d'images/s dans le monde qui se suivent, chacun compté au plus
//!   [`ECART_MAX_S`] s (une pause ou un chargement entre deux ne compte pas) ;
//! - **plantages** : une exception non gérée ou une panique dans le journal, ou un code de sortie d'erreur Windows
//!   (0x80000000 et plus) dans la marque de fin ; un arrêt forcé (code 1) ou une fin normale n'en sont pas ;
//! - **images/s moyenne, plus basse et plus haute** : celles des lignes d'images/s dans le monde (une par seconde) ;
//! - **mémoire vidéo** : le pic de « the card's own (memory) in use N » des lignes de mémoire de la couche, écrites
//!   avec `LARP_MEM_LOG=1` (posée par le préréglage du Lab, module `protocole_lab`) ;
//! - **mémoire vive du processus du jeu** : la ligne `[jlvi:memoire]` que JLVI écrit à la fin de la partie
//!   ([`crate::lancement::MARQUE_MEMOIRE`], pic de l'ensemble de travail lu sur le handle du processus) ;
//! - **mise à l'échelle et ray tracing** : les variables posées, relues dans l'en-tête `[jlvi]` du journal.
//!
//! Le texte du rapport ([`Rapport::texte`]) est toujours en anglais, comme le formulaire du Lab, quelle que soit la
//! langue de l'interface.

use std::path::Path;

use serde::Serialize;

use crate::bilan::{self, ErreurBilan};
use crate::lancement;
use crate::textes::{Langue, dans_la_langue, texte, texte_avec};

/// Objets par image à partir desquels une ligne d'images/s est « dans le monde » (le protocole du Lab).
pub const OBJETS_DANS_LE_MONDE: u64 = 1000;
/// Écart le plus long compté entre deux lignes d'images/s dans le monde, en secondes.
pub const ECART_MAX_S: f64 = 5.0;
/// Secondes d'images sans le monde à partir desquelles le jeu a atteint son menu principal.
pub const SECONDES_MENU: f64 = 20.0;
/// Minutes dans le monde pour « jouable ».
pub const JOUABLE_MINUTES: f64 = 10.0;
/// Images/s moyennes dans le monde pour « jouable ».
pub const JOUABLE_IPS: f64 = 20.0;

const MARQUE_DEBUT: &str = "[jlvi:debut]";
const MARQUE_FIN: &str = "[jlvi:fin]";
const PREFIXE_JLVI: &str = "[jlvi]";
const DEBUT_LIGNES_JLVI: &str = "[jlvi";

/// Étape la plus avancée, dans l'ordre du formulaire du Lab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Etape {
    NeDemarrePas,
    ExeLance,
    PremiereImage,
    MenuPrincipal,
    DansLeMonde,
    Jouable,
}

impl Etape {
    /// Libellé du formulaire (« Doesn't start », « Exe runs », « First frame », « Main menu », « In the world »,
    /// « Playable » en anglais).
    pub fn libelle(self) -> String {
        texte(match self {
            Etape::NeDemarrePas => "rapport_lab.etape.ne_demarre_pas",
            Etape::ExeLance => "rapport_lab.etape.exe_lance",
            Etape::PremiereImage => "rapport_lab.etape.premiere_image",
            Etape::MenuPrincipal => "rapport_lab.etape.menu",
            Etape::DansLeMonde => "rapport_lab.etape.monde",
            Etape::Jouable => "rapport_lab.etape.jouable",
        })
    }
}

/// Ce que le journal d'une partie dit pour le Lab.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Analyse {
    /// Marque `[jlvi:debut]`, en secondes depuis 2000.
    pub debut_s: Option<i64>,
    /// Marque `[jlvi:fin]`, en secondes depuis 2000.
    pub fin_s: Option<i64>,
    /// Code de la marque de fin, tel qu'écrit (`0`, `0xC0000005`, `inconnu`, `aucun`).
    pub code_fin: Option<String>,
    /// Dernière heure lue sur une ligne du jeu, en secondes depuis 2000.
    pub derniere_heure_s: Option<i64>,
    /// Lignes non vides écrites par le jeu (hors lignes `[jlvi…]`).
    pub lignes_du_jeu: usize,
    /// Une image a été présentée (ligne d'images/s ou chaîne d'échange).
    pub premiere_image: bool,
    /// Secondes entre la première et la dernière ligne d'images/s.
    pub secondes_avec_images: f64,
    /// Images/s des lignes dans le monde, dans l'ordre.
    pub ips_monde: Vec<f64>,
    /// Secondes dans le monde.
    pub secondes_monde: f64,
    /// Pic de la mémoire vidéo du processus, en Mo.
    pub vram_max_mo: Option<u64>,
    /// Pic de la mémoire vive du processus du jeu, en Mo.
    pub ram_max_mo: Option<u64>,
    /// Variables posées, relues dans l'en-tête du journal.
    pub variables: Vec<(String, String)>,
    /// Arguments de la ligne de commande de l'en-tête (celle qui cite `--console`), découpés aux espaces.
    pub arguments: Vec<String>,
    /// Une exception non gérée ou une panique dans le journal.
    pub exception: bool,
}

/// Analyse les lignes d'un journal de partie (fonction pure).
pub fn analyser<S: AsRef<str>>(lignes: &[S]) -> Analyse {
    let mut analyse = Analyse::default();
    let mut premiere_ips: Option<f64> = None;
    let mut derniere_ips: Option<f64> = None;
    let mut precedente_monde: Option<f64> = None;
    for brute in lignes {
        let ligne = brute.as_ref().trim_end_matches(['\r', '\n']);
        if let Some(reste) = ligne.strip_prefix(MARQUE_DEBUT) {
            analyse.debut_s = bilan::secondes_de_l_horodatage(reste);
            continue;
        }
        if let Some(reste) = ligne.strip_prefix(MARQUE_FIN) {
            let mut mots = reste.split_whitespace();
            analyse.code_fin = mots.next().and_then(|mot| mot.strip_prefix("code=")).map(str::to_owned);
            analyse.fin_s = mots.next().and_then(bilan::secondes_de_l_horodatage);
            continue;
        }
        if let Some((ram, _)) = lancement::lire_ligne_memoire(ligne) {
            analyse.ram_max_mo = Some(analyse.ram_max_mo.map_or(ram, |pic| pic.max(ram)));
            continue;
        }
        if let Some(reste) = ligne.strip_prefix(PREFIXE_JLVI) {
            if let Some((nom, valeur)) = reste.trim().split_once('=')
                && nom.starts_with("LARP_")
                && nom
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            {
                analyse.variables.push((nom.to_owned(), valeur.to_owned()));
            } else if analyse.arguments.is_empty()
                && reste.contains("--console")
                && let Some((_, commande)) = reste.split_once(':')
            {
                analyse.arguments = commande.split_whitespace().map(str::to_owned).collect();
            }
            continue;
        }
        if ligne.starts_with(DEBUT_LIGNES_JLVI) || ligne.trim().is_empty() {
            continue;
        }
        analyse.lignes_du_jeu += 1;
        if let Some(heure) = bilan::secondes_de_l_horodatage(ligne) {
            analyse.derniere_heure_s = Some(heure);
        }
        if ligne.contains("unhandled exception ") || ligne.contains("panicked at ") {
            analyse.exception = true;
        }
        if ligne.contains("swap chain") {
            analyse.premiere_image = true;
        }
        if let Some(mo) = vram_de_la_ligne(ligne) {
            analyse.vram_max_mo = Some(analyse.vram_max_mo.map_or(mo, |pic| pic.max(mo)));
        }
        if let Some(seconde) = bilan::ligne_par_seconde(ligne) {
            analyse.premiere_image = true;
            premiere_ips.get_or_insert(seconde.secondes);
            derniere_ips = Some(seconde.secondes);
            if seconde.objets >= OBJETS_DANS_LE_MONDE {
                analyse.ips_monde.push(seconde.ips);
                if let Some(avant) = precedente_monde {
                    analyse.secondes_monde += (seconde.secondes - avant).clamp(0.0, ECART_MAX_S);
                }
                precedente_monde = Some(seconde.secondes);
            } else {
                precedente_monde = None;
            }
        }
    }
    if let (Some(premiere), Some(derniere)) = (premiere_ips, derniere_ips) {
        analyse.secondes_avec_images = (derniere - premiere).max(0.0);
    }
    analyse
}

/// Mémoire vidéo du processus dans une ligne de mémoire de la couche : le nombre qui suit « in use » après « the
/// card's own » (`the card's own memory in use 5102 of a budget of 7188`, `the card's own in use 5102 MB`, `the card's
/// own: budget 7188 MB, in use 5102 MB`), en Mo.
fn vram_de_la_ligne(ligne: &str) -> Option<u64> {
    let debut = ligne.find("the card's own")?;
    let reste = &ligne[debut..];
    let apres = &reste[reste.find("in use ")? + "in use ".len()..];
    let chiffres: String = apres.chars().take_while(char::is_ascii_digit).collect();
    chiffres.parse().ok()
}

impl Analyse {
    /// Valeur d'une variable posée (la dernière de l'en-tête).
    pub fn variable(&self, nom: &str) -> Option<&str> {
        self.variables
            .iter()
            .rev()
            .find(|(pose, _)| pose.eq_ignore_ascii_case(nom))
            .map(|(_, valeur)| valeur.as_str())
    }

    /// Plantages : 0 ou 1 (une partie finit une fois) ; `None` si la fin n'est pas connue (lanceur fermé pendant la
    /// partie, sans trace de plantage).
    pub fn plantages(&self) -> Option<u32> {
        if self.exception {
            return Some(1);
        }
        let code = self.code_fin.as_deref()?;
        if code == "inconnu" {
            return None;
        }
        let valeur = match code.strip_prefix("0x").or_else(|| code.strip_prefix("0X")) {
            Some(hexa) => u32::from_str_radix(hexa, 16).ok(),
            None => code.parse::<u32>().ok(),
        };
        Some(u32::from(valeur.is_some_and(|valeur| valeur >= 0x8000_0000)))
    }

    /// Minutes jouées : du début à la fin de la partie, sinon à la dernière ligne datée du jeu.
    pub fn minutes_jouees(&self) -> Option<f64> {
        let debut = self.debut_s?;
        let fin = self.fin_s.or(self.derniere_heure_s)?;
        Some((fin - debut).max(0) as f64 / 60.0)
    }

    /// Moyenne, plus basse et plus haute des images/s dans le monde.
    pub fn ips(&self) -> Option<(f64, f64, f64)> {
        if self.ips_monde.is_empty() {
            return None;
        }
        let somme: f64 = self.ips_monde.iter().sum();
        let minimum = self.ips_monde.iter().copied().fold(f64::INFINITY, f64::min);
        let maximum = self.ips_monde.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Some((somme / self.ips_monde.len() as f64, minimum, maximum))
    }

    /// Étape la plus avancée.
    pub fn etape(&self) -> Etape {
        if self.lignes_du_jeu == 0 {
            return Etape::NeDemarrePas;
        }
        if !self.premiere_image {
            return Etape::ExeLance;
        }
        let Some((moyenne, _, _)) = self.ips() else {
            return if self.secondes_avec_images >= SECONDES_MENU {
                Etape::MenuPrincipal
            } else {
                Etape::PremiereImage
            };
        };
        let jouable = self.secondes_monde >= JOUABLE_MINUTES * 60.0
            && moyenne >= JOUABLE_IPS
            && self.plantages().is_some_and(|plantages| plantages == 0);
        if jouable { Etape::Jouable } else { Etape::DansLeMonde }
    }
}

/// Ce que le testeur ou le lanceur sait en plus du journal.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contexte {
    /// Version de la couche (première ligne de `BUILD.txt` du paquet), si elle est connue.
    pub version_couche: Option<String>,
    /// Version du lanceur.
    pub version_lanceur: String,
    /// Le PC en une ligne : processeur, carte graphique et mémoire vidéo, mémoire vive, Windows.
    pub pc: Option<String>,
    /// Titre de la vérification du protocole du profil, en anglais (`Lab protocol: compliant (RT On)`).
    pub protocole: Option<String>,
    /// Vraies images/s du bilan de la partie (mesure du banc), si elle a pu être faite.
    pub vraies_ips: Option<f64>,
    /// Nom du journal de la partie.
    pub journal: String,
}

/// Le rapport prêt à copier.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rapport {
    pub etape: Etape,
    pub minutes_jouees: Option<f64>,
    pub minutes_monde: f64,
    pub plantages: Option<u32>,
    pub ips_moyenne: Option<f64>,
    pub ips_minimum: Option<f64>,
    pub ips_maximum: Option<f64>,
    pub vram_go: Option<f64>,
    pub ram_go: Option<f64>,
    /// Le bloc de texte, en anglais, une ligne par champ du formulaire.
    pub texte: String,
}

/// Le rapport d'après l'analyse du journal et le contexte ; le texte est en anglais.
pub fn rapport(analyse: &Analyse, contexte: &Contexte) -> Rapport {
    let ips = analyse.ips();
    let go = |mo: u64| (mo as f64 / 1024.0 * 10.0).round() / 10.0;
    let mut rapport = Rapport {
        etape: analyse.etape(),
        minutes_jouees: analyse.minutes_jouees(),
        minutes_monde: analyse.secondes_monde / 60.0,
        plantages: analyse.plantages(),
        ips_moyenne: ips.map(|(moyenne, _, _)| moyenne),
        ips_minimum: ips.map(|(_, minimum, _)| minimum),
        ips_maximum: ips.map(|(_, _, maximum)| maximum),
        vram_go: analyse.vram_max_mo.map(go),
        ram_go: analyse.ram_max_mo.map(go),
        texte: String::new(),
    };
    rapport.texte = dans_la_langue(Langue::Anglais, || {
        // Sans vérification donnée : celle des réglages de la partie elle-même, relus dans l'en-tête du journal.
        let mut contexte = contexte.clone();
        if contexte.protocole.is_none() && !analyse.variables.is_empty() {
            let verification = crate::protocole_lab::verifier(&analyse.variables, &analyse.arguments, None);
            let mut titre = verification.titre.clone();
            if !verification.conforme {
                titre = format!("{titre}: {}", verification.raisons().join(" "));
            }
            contexte.protocole = Some(titre);
        }
        texte_du_rapport(analyse, &contexte, &rapport)
    });
    rapport
}

/// Le PC en une ligne, pour le formulaire du Lab : processeur, carte graphique rapide et sa mémoire vidéo, mémoire
/// vive, Windows. Lecture seule ; `None` si rien ne se lit.
pub fn pc_en_une_ligne() -> Option<String> {
    let mut morceaux = Vec::new();
    if let Some(modele) = crate::machine::processeur().modele {
        morceaux.push(modele.trim().to_owned());
    }
    if let Some(cartes) = crate::diagnostic::adaptateurs()
        && let Some(carte) = cartes.iter().find(|carte| carte.rapide).or(cartes.first())
    {
        morceaux.push(format!(
            "{} ({:.0} GB)",
            carte.nom.trim(),
            carte.memoire_dediee as f64 / f64::from(1u32 << 30)
        ));
    }
    if let Some(memoire) = crate::diagnostic::memoire() {
        morceaux.push(format!("{:.0} GB RAM", memoire.totale as f64 / f64::from(1u32 << 30)));
    }
    if let Some(windows) = crate::diagnostic::version_windows() {
        // « 11 23H2 (22631.6199) » : le nom du système devant, comme le formulaire l'attend.
        morceaux.push(if windows.starts_with("Windows") {
            windows
        } else {
            format!("Windows {windows}")
        });
    }
    (!morceaux.is_empty()).then(|| morceaux.join(", "))
}

fn texte_du_rapport(analyse: &Analyse, contexte: &Contexte, rapport: &Rapport) -> String {
    let inconnu = texte("rapport_lab.valeur.inconnu");
    let un = |x: f64| format!("{x:.1}");
    let version = match &contexte.version_couche {
        Some(couche) => texte_avec(
            "rapport_lab.valeur.version",
            &[("version", couche), ("valeur", &contexte.version_lanceur)],
        ),
        None => texte_avec(
            "rapport_lab.valeur.version_sans_couche",
            &[("valeur", &contexte.version_lanceur)],
        ),
    };
    let upscaler = analyse.variable("LARP_UPSCALER").map(str::to_ascii_lowercase);
    let echelle = analyse
        .variable("LARP_UPSCALER_SCALE")
        .and_then(|valeur| valeur.trim().parse::<f64>().ok());
    let upscaler = match (upscaler.as_deref(), echelle) {
        (Some(nom @ ("dlss" | "fsr" | "xess")), Some(echelle)) => {
            let cle = match (nom, (echelle - 2.0 / 3.0).abs() < 0.01) {
                ("dlss", true) => "protocole_lab.upscaler.dlss",
                ("fsr", true) => "protocole_lab.upscaler.fsr",
                ("xess", true) => "protocole_lab.upscaler.xess",
                _ => "",
            };
            if cle.is_empty() {
                texte_avec(
                    "rapport_lab.valeur.upscaler_echelle",
                    &[
                        ("upscaler", &nom.to_ascii_uppercase()),
                        ("echelle", &format!("{echelle}")),
                    ],
                )
            } else {
                texte(cle)
            }
        }
        (Some(nom), _) => nom.to_owned(),
        (None, _) => inconnu.clone(),
    };
    let rt = match analyse.variable("LARP_RT") {
        Some(valeur) if valeur.trim().eq_ignore_ascii_case("off") => texte("rapport_lab.valeur.rt_off"),
        _ => texte("rapport_lab.valeur.rt_on"),
    };
    let sans_monde = texte("rapport_lab.valeur.pas_de_monde");
    let ips = |valeur: Option<f64>| valeur.map_or_else(|| sans_monde.clone(), un);
    let mut notes = Vec::new();
    if let Some(protocole) = &contexte.protocole {
        notes.push(protocole.clone());
    }
    if !analyse.ips_monde.is_empty() {
        notes.push(texte_avec(
            "rapport_lab.note.monde",
            &[
                ("minutes", &un(rapport.minutes_monde)),
                ("objets", &OBJETS_DANS_LE_MONDE.to_string()),
                ("nombre", &analyse.ips_monde.len().to_string()),
            ],
        ));
    }
    if let Some(vraies) = contexte.vraies_ips {
        notes.push(texte_avec(
            "rapport_lab.note.bilan",
            &[("vraies_ips", &format!("{vraies:.2}"))],
        ));
    }
    if let Some(code) = &analyse.code_fin {
        notes.push(texte_avec("rapport_lab.note.code", &[("code", code)]));
    }
    notes.push(texte_avec(
        "rapport_lab.note.jouable",
        &[
            ("minutes", &format!("{JOUABLE_MINUTES:.0}")),
            ("ips", &format!("{JOUABLE_IPS:.0}")),
        ],
    ));
    notes.push(texte_avec(
        "rapport_lab.note.journal",
        &[("journal", &contexte.journal)],
    ));

    [
        texte("rapport_lab.titre"),
        texte_avec("rapport_lab.champ.build", &[("valeur", "JLVI")]),
        texte_avec(
            "rapport_lab.champ.pc",
            &[("valeur", contexte.pc.as_deref().unwrap_or(&inconnu))],
        ),
        texte_avec("rapport_lab.champ.version", &[("version", &version)]),
        texte_avec("rapport_lab.champ.upscaler", &[("upscaler", &upscaler)]),
        texte_avec("rapport_lab.champ.rt", &[("valeur", &rt)]),
        texte_avec("rapport_lab.champ.etape", &[("etape", &rapport.etape.libelle())]),
        texte_avec(
            "rapport_lab.champ.minutes",
            &[("minutes", &rapport.minutes_jouees.map_or_else(|| inconnu.clone(), un))],
        ),
        texte_avec(
            "rapport_lab.champ.plantages",
            &[(
                "nombre",
                &rapport.plantages.map_or_else(|| inconnu.clone(), |n| n.to_string()),
            )],
        ),
        texte_avec("rapport_lab.champ.ips_moyenne", &[("ips", &ips(rapport.ips_moyenne))]),
        texte_avec(
            "rapport_lab.champ.ips_minimum",
            &[("minimum", &ips(rapport.ips_minimum))],
        ),
        texte_avec(
            "rapport_lab.champ.ips_maximum",
            &[("maximum", &ips(rapport.ips_maximum))],
        ),
        texte_avec(
            "rapport_lab.champ.vram",
            &[(
                "vram_go",
                &rapport
                    .vram_go
                    .map_or_else(|| texte("rapport_lab.valeur.vram_absente"), un),
            )],
        ),
        texte_avec(
            "rapport_lab.champ.ram",
            &[(
                "valeur",
                &rapport
                    .ram_go
                    .map_or_else(|| texte("rapport_lab.valeur.ram_absente"), un),
            )],
        ),
        texte_avec(
            "rapport_lab.champ.temps_images",
            &[("valeur", &texte("rapport_lab.valeur.aucun_temps_images"))],
        ),
        texte_avec(
            "rapport_lab.champ.capture",
            &[("valeur", &texte("rapport_lab.valeur.capture"))],
        ),
        texte_avec("rapport_lab.champ.notes", &[("liste", &notes.join(" "))]),
    ]
    .join("\n")
}

/// Le rapport d'un journal de partie (lu en lecture seule, borné comme le bilan) ; les vraies images/s du bilan sont
/// ajoutées au contexte si le bilan se fait.
pub fn rapport_du_journal(chemin: &Path, contexte: &Contexte) -> Result<Rapport, ErreurBilan> {
    let lignes = bilan::lire_journal(chemin).map_err(ErreurBilan::Lecture)?;
    let mut contexte = contexte.clone();
    if contexte.vraies_ips.is_none() {
        contexte.vraies_ips = bilan::resumer(&lignes)
            .ok()
            .and_then(|resultat| resultat.mesure.map(|mesure| mesure.vraies_ips));
    }
    Ok(rapport(&analyser(&lignes), &contexte))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPS: &str = "\u{1b}[2m{h}\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mlarp_gpu::host\u{1b}[0m\u{1b}[2m:\u{1b}[0m {ips} fps, 33.3 ms/frame (4.2 ms preparing: copies 0.1 ms 0.2 MB; 0.0 ms on the GPU; 0.1 ms copying back 0.0 MB), {objets} draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions";

    fn ligne_ips(heure: &str, ips: f64, objets: u64) -> String {
        FPS.replace("{h}", heure)
            .replace("{ips}", &format!("{ips:.1}"))
            .replace("{objets}", &objets.to_string())
    }

    fn heure(seconde: u32) -> String {
        format!("2026-12-13T10:{:02}:{:02}.500000Z", seconde / 60, seconde % 60)
    }

    /// Un journal : en-tête, menus pendant `menus` s, puis `monde` s dans le monde, puis la fin.
    fn journal(menus: u32, monde: u32, ips: f64, fin: &str) -> Vec<String> {
        let mut lignes = vec![
            "[jlvi:debut] 2026-12-13T10:00:00Z".to_owned(),
            "[jlvi] Profile: LAB".to_owned(),
            "[jlvi] Variables set:".to_owned(),
            "[jlvi]   LARP_UPSCALER=dlss".to_owned(),
            "[jlvi]   LARP_UPSCALER_SCALE=0.667".to_owned(),
            "[jlvi]   LARP_RT=off".to_owned(),
            "2026-12-13T10:00:01.000000Z  INFO larp_gpu::host: swap chain 3840x2160 on a 2560x1440 monitor".to_owned(),
        ];
        for s in 0..menus {
            lignes.push(ligne_ips(&heure(2 + s), 60.0, 10));
        }
        for s in 0..monde {
            let vitesse = if s == 0 {
                ips - 10.0
            } else if s == 1 {
                ips + 10.0
            } else {
                ips
            };
            lignes.push(ligne_ips(&heure(2 + menus + s), vitesse, 2400));
            if s % 10 == 0 {
                lignes.push(format!(
                    "{}  INFO larp_gpu::hostmem: the layer's memory on the host device, MB: …; the system's count: the card's own memory in use {} of a budget of 7188, the PC's shared with the card in use 900 of 23651",
                    heure(2 + menus + s),
                    6000 + s
                ));
            }
        }
        lignes.push("[jlvi:memoire] pic_ram_mo=11264 pic_engage_mo=13000".to_owned());
        lignes.push("[jlvi] The game ended normally.".to_owned());
        let fin_s = 2 + menus + monde;
        lignes.push(format!(
            "[jlvi:fin] code={fin} 2026-12-13T10:{:02}:{:02}Z",
            fin_s / 60,
            fin_s % 60
        ));
        lignes
    }

    #[test]
    fn partie_jouable_mesuree() {
        let analyse = analyser(&journal(30, 700, 31.0, "0"));
        assert_eq!(analyse.ips_monde.len(), 700);
        assert!(
            (analyse.secondes_monde - 699.0).abs() < 1e-6,
            "{}",
            analyse.secondes_monde
        );
        assert_eq!(analyse.plantages(), Some(0));
        assert_eq!(analyse.etape(), Etape::Jouable);
        let (moyenne, minimum, maximum) = analyse.ips().unwrap();
        assert!((moyenne - 31.0).abs() < 1e-9);
        assert_eq!((minimum, maximum), (21.0, 41.0));
        assert_eq!(analyse.vram_max_mo, Some(6690));
        assert_eq!(analyse.ram_max_mo, Some(11_264));
        assert_eq!(analyse.variable("LARP_RT"), Some("off"));

        let rapport = rapport(
            &analyse,
            &Contexte {
                version_couche: Some("jlvi-0.5.3".to_owned()),
                version_lanceur: "0.2.0".to_owned(),
                pc: Some("i5-12450H, RTX 4060 Laptop (8 GB), 16 GB RAM".to_owned()),
                protocole: Some("Lab protocol: compliant (RT Off)".to_owned()),
                vraies_ips: Some(30.12),
                journal: "LAB-20261213-100000.log".to_owned(),
            },
        );
        assert_eq!(rapport.vram_go, Some(6.5));
        assert_eq!(rapport.ram_go, Some(11.0));
        let texte = rapport.texte;
        // Toujours en anglais, une ligne par champ du formulaire.
        for attendu in [
            "Build: JLVI",
            "Upscaler: DLSS Quality",
            "Ray tracing: Off",
            "Furthest step: Playable",
            "Time played (min): 12.2",
            "Crashes: 0",
            "Average fps: 31.0",
            "Lowest fps: 21.0",
            "Highest fps: 41.0",
            "Video memory used (GB): 6.5",
            "(GB): 11.0",
            "Lab protocol: compliant (RT Off)",
            "30.12",
            "LAB-20261213-100000.log",
        ] {
            assert!(texte.contains(attendu), "« {attendu} » absent de :\n{texte}");
        }
        assert_eq!(texte.lines().count(), 17, "{texte}");
        assert!(!texte.contains(['é', 'è', 'à', '\u{a0}']), "{texte}");
    }

    #[test]
    fn etapes_du_formulaire() {
        // Rien du jeu : ne démarre pas.
        let rien = analyser(&[
            "[jlvi:debut] 2026-12-13T10:00:00Z",
            "[jlvi:fin] code=aucun 2026-12-13T10:00:00Z",
        ]);
        assert_eq!(rien.etape(), Etape::NeDemarrePas);
        // Des lignes, aucune image.
        let exe = analyser(&[
            "[jlvi:debut] 2026-12-13T10:00:00Z",
            "2026-12-13T10:00:01Z  INFO larp: loading",
        ]);
        assert_eq!(exe.etape(), Etape::ExeLance);
        assert_eq!(exe.plantages(), None);
        // Quelques secondes d'images : première image ; trente : menu principal.
        assert_eq!(analyser(&journal(5, 0, 0.0, "0")).etape(), Etape::PremiereImage);
        assert_eq!(analyser(&journal(30, 0, 0.0, "0")).etape(), Etape::MenuPrincipal);
        // Dans le monde, trop peu ou trop lent ou planté : pas jouable.
        assert_eq!(analyser(&journal(30, 120, 31.0, "0")).etape(), Etape::DansLeMonde);
        assert_eq!(analyser(&journal(30, 700, 15.0, "0")).etape(), Etape::DansLeMonde);
        let plante = analyser(&journal(30, 700, 31.0, "0xC0000005"));
        assert_eq!(plante.plantages(), Some(1));
        assert_eq!(plante.etape(), Etape::DansLeMonde);
        // Arrêt forcé (code 1) : pas un plantage.
        assert_eq!(analyser(&journal(30, 700, 31.0, "1")).plantages(), Some(0));
        // Exception dans le journal, même sans fin connue.
        let mut lignes = journal(1, 1, 30.0, "inconnu");
        assert_eq!(analyser(&lignes).plantages(), None);
        lignes.insert(9, "larp: unhandled exception 0xc0000005 at larp.exe+0x1234".to_owned());
        assert_eq!(analyser(&lignes).plantages(), Some(1));
    }

    #[test]
    fn pauses_hors_du_temps_dans_le_monde() {
        // Deux passages dans le monde séparés par un menu : l'écart de 60 s n'est pas compté.
        let mut lignes = vec!["[jlvi:debut] 2026-12-13T10:00:00Z".to_owned()];
        for s in 0..10 {
            lignes.push(ligne_ips(&heure(s), 30.0, 2000));
        }
        lignes.push(ligne_ips(&heure(40), 60.0, 50));
        for s in 70..80 {
            lignes.push(ligne_ips(&heure(s), 30.0, 2000));
        }
        let analyse = analyser(&lignes);
        assert!(
            (analyse.secondes_monde - 18.0).abs() < 1e-6,
            "{}",
            analyse.secondes_monde
        );
        // Une ligne sous 1 000 objets n'est pas dans le monde.
        assert_eq!(analyse.ips_monde.len(), 20);
    }

    #[test]
    fn memoire_video_des_trois_formes_de_ligne() {
        for (ligne, attendu) in [
            (
                "x the system's count: the card's own memory in use 5102 of a budget of 7188",
                Some(5102),
            ),
            (
                "x card memory, the system's count: the card's own in use 5102 MB of a budget of 7188 MB",
                Some(5102),
            ),
            (
                "x video memory as the system counts it, now: the card's own: budget 7188 MB, in use 4900 MB",
                Some(4900),
            ),
            ("x the PC's shared with the card in use 900 of 23651", None),
        ] {
            assert_eq!(vram_de_la_ligne(ligne), attendu, "{ligne}");
        }
    }

    #[test]
    fn protocole_relu_dans_l_en_tete_du_journal() {
        let mut lignes = journal(30, 60, 30.0, "0");
        lignes.insert(
            6,
            r"[jlvi] Command line: run X:\jeu\game.exe --execute --console series-s".to_owned(),
        );
        let analyse = analyser(&lignes);
        assert_eq!(analyse.arguments.last().map(String::as_str), Some("series-s"));
        let texte = rapport(&analyse, &Contexte::default()).texte;
        assert!(texte.contains("Lab protocol: not compliant"), "{texte}");
        assert!(texte.contains("--console series-x"), "{texte}");
        // Les réglages complets du préréglage : conforme, en RT Off.
        for (rang, ligne) in [
            "[jlvi]   LARP_RESOLUTION=3840x2160",
            "[jlvi]   LARP_FRAME_GENERATION=off",
            "[jlvi]   LARP_FRAME_RATE=60",
            "[jlvi]   LARP_MEM_LOG=1",
        ]
        .into_iter()
        .enumerate()
        {
            lignes.insert(3 + rang, ligne.to_owned());
        }
        let derniere = lignes.iter().position(|l| l.contains("--console")).unwrap();
        lignes[derniere] = lignes[derniere].replace("series-s", "series-x");
        let texte = rapport(&analyser(&lignes), &Contexte::default()).texte;
        assert!(texte.contains("Lab protocol: compliant (RT Off)"), "{texte}");
    }

    #[test]
    fn rapport_sans_mesures() {
        let analyse = analyser(&[
            "[jlvi:debut] 2026-12-13T10:00:00Z",
            "2026-12-13T10:00:01Z  INFO larp: start",
        ]);
        let rapport = rapport(&analyse, &Contexte::default());
        assert_eq!(rapport.etape, Etape::ExeLance);
        assert!(rapport.texte.contains("Furthest step: Exe runs"), "{}", rapport.texte);
        assert!(rapport.texte.contains("Upscaler: unknown"), "{}", rapport.texte);
        assert!(rapport.texte.contains("LARP_MEM_LOG=1"), "{}", rapport.texte);
    }
}
