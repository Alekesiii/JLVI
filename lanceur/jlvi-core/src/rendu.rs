//! Aperçu de la taille de rendu d'un profil (repris du lanceur vodka 0.6.3 : aperçu de chaque mode DLSS et libellé
//! « Game Default (TAAU) » quand le jeu garde sa propre mise à l'échelle).
//!
//! [`apercu`] est une fonction pure : variables et arguments du profil, valeurs de `settings.ini` de la copie et
//! écran principal → [`Apercu`], dont [`Apercu::texte`] donne la phrase affichée (« rendu 960x544 pour une sortie
//! 1920x1080, échelle 0,5 (DLSS) »). [`apercu_du_profil`] relit en plus `settings.ini` de la copie, **en lecture
//! seule**.
//!
//! Ce que la couche retient, dans l'ordre (`crates\larp-hle\src\settings.rs`, `env` : une variable posée l'emporte sur
//! `settings.ini`, qui l'emporte sur la valeur de la couche) :
//! - **mise à l'échelle** : `LARP_UPSCALER`, sinon la clé `upscaler`, sinon celle de la couche (DLSS si la carte l'a,
//!   sinon FSR). `off` laisse au jeu sa propre mise à l'échelle (TAAU) : le jeu choisit alors sa taille de rendu, et
//!   l'échelle du profil ne sert pas ;
//! - **échelle** : `LARP_UPSCALER_SCALE`, sinon la clé `upscaler_mode`, sinon 0,5 (performance). Les couches vodka et
//!   JLVI ne lisent dans la variable qu'un nombre de 0,33 à 1 ; un nom (`quality`) n'y est lu que par larp, mais JLVI
//!   écrit et donne au lancement une échelle nommée en nombre ([`crate::edition::valeur_pour_la_couche`]) ;
//! - **sortie** : `LARP_RESOLUTION`, sinon la clé `resolution`, sinon l'écran principal (supposé) ;
//! - **Series S** (`--console series-s`) : une échelle native (0,98 et plus) est rendue en Qualité, 2/3 (`dlss.rs`).
//!
//! Taille de rendu (`render_size`/`scaled_size` de `crates\larp-gpu\src\dlss.rs`, vodka 0.6.3) : chaque côté vaut la
//! sortie fois l'échelle, arrondi au multiple de [`GRILLE`] pixels le plus proche, sans dépasser la sortie ; en DLAA
//! (DLSS à l'échelle 1), c'est la taille exacte de la sortie.

use crate::config::Config;
use crate::environnement::{self, PaquetLancement, ProfilLancement};
use crate::profils::{Famille, Profil};
use crate::reglages::{self, Releve};
use crate::textes::{texte, texte_avec};

/// Côté des tuiles de rendu : chaque côté réduit est arrondi au multiple de 16 pixels le plus proche (`GRID` de
/// `crates\larp-gpu\src\dlss.rs`, couche JLVI et vodka 0.6.3).
pub const GRILLE: u32 = 16;

/// Échelle de la couche quand rien ne la fixe : performance (`ASKED_SCALE` de `dlss.rs`).
pub const ECHELLE_PAR_DEFAUT: f64 = 0.5;

/// À partir de cette échelle, le rendu est natif (DLAA) : `NATIVE` de `dlss.rs`.
const ECHELLE_NATIVE: f64 = 0.98;

/// Échelle Qualité, que la couche prend à la place du natif en console Series S.
const ECHELLE_QUALITE: f64 = 2.0 / 3.0;

/// Échelles nommées de la couche (`upscaler_mode` de `crates\larp-game\src\settings.rs`).
pub const ECHELLES_NOMMEES: [(&str, f64); 6] = [
    ("native", 1.0),
    ("ultra quality", 0.77),
    ("quality", 2.0 / 3.0),
    ("balanced", 0.58),
    ("performance", 0.5),
    ("ultra performance", 1.0 / 3.0),
];

/// Sorties nommées que le lanceur accepte dans `LARP_RESOLUTION` (catalogue des variables), et leur taille.
const SORTIES_NOMMEES: [(&str, (u32, u32)); 6] = [
    ("4k", (3840, 2160)),
    ("2160p", (3840, 2160)),
    ("1440p", (2560, 1440)),
    ("1080p", (1920, 1080)),
    ("936p", (1664, 936)),
    ("720p", (1280, 720)),
];

/// Mise à l'échelle retenue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upscaler {
    Dlss,
    Fsr,
    Xess,
    DittoSr,
    /// `off` : la mise à l'échelle du jeu lui-même (TAAU).
    Taau,
    /// Rien ne la fixe : DLSS si la carte l'a, sinon FSR (choix de la couche).
    ParDefaut,
}

impl Upscaler {
    /// La valeur de `LARP_UPSCALER` ou de la clé `upscaler` ; `None` pour une valeur que la couche ne connaît pas.
    fn depuis(valeur: &str) -> Option<Self> {
        Some(match valeur.trim().to_ascii_lowercase().as_str() {
            "off" | "0" => Upscaler::Taau,
            "dlss" | "1" => Upscaler::Dlss,
            "fsr" | "2" => Upscaler::Fsr,
            "xess" | "3" => Upscaler::Xess,
            "dittosr" => Upscaler::DittoSr,
            _ => return None,
        })
    }

    fn cle(self) -> &'static str {
        match self {
            Upscaler::Dlss => "rendu.upscaler.dlss",
            Upscaler::Fsr => "rendu.upscaler.fsr",
            Upscaler::Xess => "rendu.upscaler.xess",
            Upscaler::DittoSr => "rendu.upscaler.dittosr",
            Upscaler::Taau => "rendu.upscaler.taau",
            Upscaler::ParDefaut => "rendu.upscaler.par_defaut",
        }
    }
}

/// D'où vient la taille de sortie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrigineSortie {
    /// `LARP_RESOLUTION`.
    Profil,
    /// La clé `resolution` de `settings.ini`.
    Reglages,
    /// Rien ne la fixe : l'écran principal, supposé.
    Ecran,
}

/// Aperçu de la taille de rendu d'un profil.
#[derive(Debug, Clone, PartialEq)]
pub struct Apercu {
    pub upscaler: Upscaler,
    /// Taille de sortie, et d'où elle vient ; `None` si rien ne la donne.
    pub sortie: Option<((u32, u32), OrigineSortie)>,
    /// Échelle retenue (après la règle Series S).
    pub echelle: f64,
    /// L'échelle native demandée en console Series S a été remplacée par Qualité.
    pub natif_series_s: bool,
    /// Valeur de `LARP_UPSCALER_SCALE` que la couche ne lit pas (un nom, pour vodka et JLVI).
    pub echelle_ignoree: Option<String>,
    /// Taille de rendu ; `None` en TAAU (le jeu la choisit) ou sans sortie connue.
    pub rendu: Option<(u32, u32)>,
}

impl Apercu {
    /// La phrase affichée : « rendu 960x544 pour une sortie 1920x1080, échelle 0,5 (DLSS) », suivie de ses notes.
    pub fn texte(&self) -> String {
        let upscaler = texte(self.upscaler.cle());
        let echelle = echelle_affichee(self.echelle);
        let mut phrase = match (self.upscaler, self.sortie, self.rendu) {
            (Upscaler::Taau, Some((sortie, _)), _) => {
                texte_avec("rendu.apercu_taau", &[("taille_sortie", &taille(sortie))])
            }
            (Upscaler::Taau, None, _) => texte("rendu.apercu_taau_sans_sortie"),
            (_, Some((sortie, _)), Some(rendu)) => texte_avec(
                "rendu.apercu",
                &[
                    ("rendu", &taille(rendu)),
                    ("taille_sortie", &taille(sortie)),
                    ("echelle", &echelle),
                    ("upscaler", &upscaler),
                ],
            ),
            _ => texte_avec(
                "rendu.apercu_sans_sortie",
                &[("echelle", &echelle), ("upscaler", &upscaler)],
            ),
        };
        let mut notes = Vec::new();
        if matches!(self.sortie, Some((_, OrigineSortie::Ecran))) {
            notes.push(texte("rendu.note.ecran"));
        }
        if self.upscaler != Upscaler::Taau {
            if self.natif_series_s {
                notes.push(texte("rendu.note.series_s"));
            }
            if let Some(valeur) = &self.echelle_ignoree {
                notes.push(texte_avec("rendu.note.echelle_ignoree", &[("valeur", valeur)]));
            }
        }
        let separateur = texte("rendu.separateur");
        for note in notes {
            phrase.push_str(&separateur);
            phrase.push_str(&note);
        }
        phrase
    }
}

/// Taille de rendu pour cette sortie et cette échelle : chaque côté arrondi au multiple de [`GRILLE`] le plus proche,
/// au moins une tuile et sans dépasser la sortie ; en DLAA (DLSS, ou le choix de la couche, à l'échelle 1), la taille
/// exacte de la sortie (`scaled_size` de vodka 0.6.3).
pub fn taille_de_rendu(sortie: (u32, u32), echelle: f64, upscaler: Upscaler) -> (u32, u32) {
    let dlaa = matches!(upscaler, Upscaler::Dlss | Upscaler::ParDefaut) && (echelle - 1.0).abs() < f64::EPSILON;
    let unite = if dlaa { 1 } else { GRILLE };
    let cote = |sortie: u32| -> u32 {
        let lignes = (f64::from(sortie) * echelle / f64::from(unite)).round();
        let lignes = if lignes.is_finite() && lignes > 0.0 {
            lignes as u32
        } else {
            0
        };
        lignes.min(sortie / unite).max(1) * unite
    };
    (cote(sortie.0), cote(sortie.1))
}

/// Échelle écrite en nombre (`0.58`, de 0,33 à 1), ou, si `noms` (larp), par son nom (`balanced`).
pub fn echelle_de(valeur: &str, noms: bool) -> Option<f64> {
    let valeur = valeur.trim();
    if noms
        && let Some((_, echelle)) = ECHELLES_NOMMEES
            .iter()
            .find(|(nom, _)| nom.eq_ignore_ascii_case(valeur))
    {
        return Some(*echelle);
    }
    valeur
        .parse::<f64>()
        .ok()
        .filter(|echelle| echelle.is_finite() && (0.33..=1.0).contains(echelle))
}

/// Taille de sortie écrite `1920x1080`, ou nommée (`1080p`, `4k`).
pub fn sortie_de(valeur: &str) -> Option<(u32, u32)> {
    let valeur = valeur.trim();
    if let Some((_, taille)) = SORTIES_NOMMEES.iter().find(|(nom, _)| nom.eq_ignore_ascii_case(valeur)) {
        return Some(*taille);
    }
    let (largeur, hauteur) = valeur.split_once(['x', 'X'])?;
    let largeur = largeur.trim().parse::<u32>().ok()?;
    let hauteur = hauteur.trim().parse::<u32>().ok()?;
    (largeur > 0 && hauteur > 0).then_some((largeur, hauteur))
}

/// La console demandée par les arguments (`--console series-s` ou `--console=series-s`, la dernière l'emporte) est la
/// Series S.
fn console_series_s(arguments: &[String]) -> bool {
    let mut series_s = false;
    let mut suite = arguments.iter().map(String::as_str);
    while let Some(argument) = suite.next() {
        let valeur = match argument.split_once('=') {
            Some(("--console", valeur)) => Some(valeur),
            _ if argument == "--console" => suite.next(),
            _ => None,
        };
        if let Some(valeur) = valeur {
            series_s = valeur.trim().eq_ignore_ascii_case("series-s");
        }
    }
    series_s
}

/// Aperçu d'après les valeurs données (fonction pure). `variables` : celles du profil, puis les réglages de la machine
/// qui s'y ajoutent ; `noms_d_echelle` : la couche lit un nom dans `LARP_UPSCALER_SCALE` (famille larp).
pub fn apercu(
    variables: &[(String, String)],
    arguments: &[String],
    reglages: Option<&Releve>,
    ecran: Option<(u32, u32)>,
    noms_d_echelle: bool,
) -> Apercu {
    let variable = |nom: &str| {
        variables
            .iter()
            .find(|(pose, _)| pose.eq_ignore_ascii_case(nom))
            .map(|(_, valeur)| valeur.as_str())
    };
    let reglage = |cle: &str| reglages.and_then(|releve| releve.get(cle)).map(String::as_str);
    // Une valeur que la couche ne lit pas laisse la suivante décider, comme dans `env` de la couche.
    let upscaler = variable("LARP_UPSCALER")
        .and_then(Upscaler::depuis)
        .or_else(|| reglage("upscaler").and_then(Upscaler::depuis))
        .unwrap_or(Upscaler::ParDefaut);
    let mut echelle_ignoree = None;
    let mut echelle = None;
    if let Some(valeur) = variable("LARP_UPSCALER_SCALE") {
        // Comme au lancement : une échelle nommée part en nombre (module `environnement`).
        let valeur = crate::edition::valeur_pour_la_couche("LARP_UPSCALER_SCALE", valeur);
        let valeur = valeur.as_str();
        echelle = echelle_de(valeur, noms_d_echelle);
        if echelle.is_none() && echelle_de(valeur, true).is_some() {
            echelle_ignoree = Some(valeur.trim().to_owned());
        }
    }
    let echelle = echelle
        .or_else(|| reglage("upscaler_mode").and_then(|valeur| echelle_de(valeur, true)))
        .unwrap_or(ECHELLE_PAR_DEFAUT);
    let natif_series_s = echelle >= ECHELLE_NATIVE && console_series_s(arguments);
    let echelle = if natif_series_s { ECHELLE_QUALITE } else { echelle };
    let sortie = variable("LARP_RESOLUTION")
        .and_then(sortie_de)
        .map(|sortie| (sortie, OrigineSortie::Profil))
        .or_else(|| {
            reglage("resolution")
                .and_then(sortie_de)
                .map(|sortie| (sortie, OrigineSortie::Reglages))
        })
        .or_else(|| {
            ecran
                .filter(|&(largeur, hauteur)| largeur > 0 && hauteur > 0)
                .map(|sortie| (sortie, OrigineSortie::Ecran))
        });
    let rendu = match (upscaler, sortie) {
        (Upscaler::Taau, _) | (_, None) => None,
        (_, Some((sortie, _))) => Some(taille_de_rendu(sortie, echelle, upscaler)),
    };
    Apercu {
        upscaler,
        sortie,
        echelle,
        natif_series_s,
        echelle_ignoree,
        rendu,
    }
}

/// Aperçu d'un profil : ses variables, les réglages de la machine qu'il reçoit ([`environnement::reglages_de_la_machine`]),
/// `settings.ini` de sa copie (relu en lecture seule, absent ou illisible : ignoré) et l'écran principal donné.
pub fn apercu_du_profil(profil: &Profil, config: &Config, ecran: Option<(u32, u32)>) -> Apercu {
    let vue = ProfilLancement {
        nom: profil.nom.clone(),
        paquet: PaquetLancement {
            dossier: profil.paquet.dossier.clone(),
            exe: profil.paquet.exe.clone(),
            famille: profil.paquet.famille.nom().to_owned(),
            options_connues: profil.paquet.options_connues.clone().unwrap_or_default(),
        },
        jeu: profil.jeu.clone(),
        donnees: profil.donnees.clone(),
        cache: profil.cache.clone(),
        dossier_de_travail: profil.dossier_de_travail.clone(),
        variables: profil.variables.clone(),
        arguments: profil.arguments.clone(),
        code_tiers: profil.avec_code_tiers(),
    };
    let mut variables = profil.variables.clone();
    variables.extend(environnement::reglages_de_la_machine(&vue, &config.reglages));
    let settings = reglages::lire_releve(&reglages::chemin_settings(&profil.chemin_donnees(&config.racine))).ok();
    apercu(
        &variables,
        &profil.arguments,
        settings.as_ref(),
        ecran,
        profil.paquet.famille == Famille::Larp,
    )
}

/// Échelle affichée, dans la langue des textes : « 0,5 », « 0,667 », « 0,58 ».
fn echelle_affichee(echelle: f64) -> String {
    let brut = format!("{echelle:.3}");
    let court = brut.trim_end_matches('0').trim_end_matches('.');
    crate::nombres::nombre(court)
}

fn taille(taille: (u32, u32)) -> String {
    format!("{}x{}", taille.0, taille.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables(liste: &[(&str, &str)]) -> Vec<(String, String)> {
        liste.iter().map(|(n, v)| ((*n).to_owned(), (*v).to_owned())).collect()
    }

    fn releve(liste: &[(&str, &str)]) -> Releve {
        liste.iter().map(|(n, v)| ((*n).to_owned(), (*v).to_owned())).collect()
    }

    const ECRAN: Option<(u32, u32)> = Some((2560, 1440));

    #[test]
    fn tailles_de_rendu_arrondies_a_16_pixels() {
        let cas = [
            ((1920, 1080), 0.5, Upscaler::Dlss, (960, 544)),
            ((1920, 1080), 2.0 / 3.0, Upscaler::Dlss, (1280, 720)),
            ((1920, 1080), 0.58, Upscaler::Fsr, (1120, 624)),
            ((3440, 1440), 0.58, Upscaler::Dlss, (2000, 832)),
            ((3840, 2160), 1.0 / 3.0, Upscaler::Dlss, (1280, 720)),
            ((2560, 1440), 0.77, Upscaler::Dlss, (1968, 1104)),
            // DLAA : la taille exacte de la sortie, même quand elle n'est pas un multiple de 16 (vodka 0.6.3).
            ((1920, 1080), 1.0, Upscaler::Dlss, (1920, 1080)),
            ((1920, 1080), 1.0, Upscaler::ParDefaut, (1920, 1080)),
            // Natif en FSR : arrondi à 16, sans dépasser la sortie.
            ((1920, 1080), 1.0, Upscaler::Fsr, (1920, 1072)),
            ((8, 8), 0.5, Upscaler::Dlss, (16, 16)),
        ];
        for (sortie, echelle, upscaler, attendu) in cas {
            assert_eq!(
                taille_de_rendu(sortie, echelle, upscaler),
                attendu,
                "{sortie:?} {echelle} {upscaler:?}"
            );
        }
    }

    #[test]
    fn echelles_et_sorties_lues() {
        assert_eq!(echelle_de("0.58", false), Some(0.58));
        assert_eq!(echelle_de(" 1 ", false), Some(1.0));
        assert_eq!(echelle_de("0.2", false), None);
        assert_eq!(echelle_de("1.5", false), None);
        assert_eq!(echelle_de("balanced", false), None);
        assert_eq!(echelle_de("Balanced", true), Some(0.58));
        assert_eq!(echelle_de("ultra performance", true), Some(1.0 / 3.0));
        assert_eq!(echelle_de("NaN", true), None);
        assert_eq!(sortie_de("1920x1080"), Some((1920, 1080)));
        assert_eq!(sortie_de("2560X1600"), Some((2560, 1600)));
        assert_eq!(sortie_de("1440p"), Some((2560, 1440)));
        assert_eq!(sortie_de("4K"), Some((3840, 2160)));
        for faux in ["", "1920", "0x1080", "1920x", "x", "grand"] {
            assert_eq!(sortie_de(faux), None, "{faux}");
        }
        assert_eq!(echelle_affichee(0.5), "0,5");
        assert_eq!(echelle_affichee(2.0 / 3.0), "0,667");
        assert_eq!(echelle_affichee(1.0), "1");
    }

    #[test]
    fn apercu_du_profil_avec_ses_variables() {
        let profil = variables(&[
            ("LARP_UPSCALER", "dlss"),
            ("LARP_UPSCALER_SCALE", "0.5"),
            ("LARP_RESOLUTION", "1920x1080"),
        ]);
        let a = apercu(&profil, &[], None, ECRAN, false);
        assert_eq!(a.upscaler, Upscaler::Dlss);
        assert_eq!(a.sortie, Some(((1920, 1080), OrigineSortie::Profil)));
        assert_eq!(a.rendu, Some((960, 544)));
        assert_eq!(
            a.texte(),
            texte_avec(
                "rendu.apercu",
                &[
                    ("rendu", "960x544"),
                    ("taille_sortie", "1920x1080"),
                    ("echelle", "0,5"),
                    ("upscaler", &texte("rendu.upscaler.dlss")),
                ]
            )
        );
        assert!(
            a.texte()
                .starts_with("rendu 960x544 pour une sortie 1920x1080, échelle 0,5"),
            "{}",
            a.texte()
        );
    }

    #[test]
    fn variable_puis_settings_ini_puis_couche() {
        // Rien de posé : la couche (DLSS si la carte l'a, échelle 0,5) et l'écran principal, supposé.
        let a = apercu(&[], &[], None, ECRAN, false);
        assert_eq!(
            (a.upscaler, a.sortie, a.echelle, a.rendu),
            (
                Upscaler::ParDefaut,
                Some(((2560, 1440), OrigineSortie::Ecran)),
                0.5,
                Some((1280, 720))
            )
        );
        assert!(a.texte().contains(&texte("rendu.note.ecran")), "{}", a.texte());
        // settings.ini de la copie.
        let settings = releve(&[
            ("upscaler", "fsr"),
            ("upscaler_mode", "quality"),
            ("resolution", "1920x1080"),
        ]);
        let a = apercu(&[], &[], Some(&settings), ECRAN, false);
        assert_eq!(
            (a.upscaler, a.sortie, a.rendu),
            (
                Upscaler::Fsr,
                Some(((1920, 1080), OrigineSortie::Reglages)),
                Some((1280, 720))
            )
        );
        // La variable l'emporte sur settings.ini.
        let profil = variables(&[("LARP_UPSCALER_SCALE", "0.58"), ("LARP_RESOLUTION", "1080p")]);
        let a = apercu(&profil, &[], Some(&settings), ECRAN, false);
        assert_eq!((a.echelle, a.rendu), (0.58, Some((1120, 624))));
        // Un nom dans la variable : lu par larp ; vodka et JLVI ne lisent qu'un nombre, et JLVI le leur donne en nombre
        // (`edition::valeur_pour_la_couche`, au lancement comme à l'écriture) : aucune note.
        let nom = variables(&[("LARP_UPSCALER_SCALE", "balanced"), ("LARP_RESOLUTION", "1920x1080")]);
        assert_eq!(apercu(&nom, &[], Some(&settings), ECRAN, true).echelle, 0.58);
        let converti = apercu(&nom, &[], Some(&settings), ECRAN, false);
        assert_eq!((converti.echelle, converti.echelle_ignoree.as_deref()), (0.58, None));
        assert!(
            !converti
                .texte()
                .contains(&texte_avec("rendu.note.echelle_ignoree", &[("valeur", "balanced")])),
            "{}",
            converti.texte()
        );
    }

    #[test]
    fn taau_du_jeu_sans_taille_de_rendu() {
        for valeur in ["off", "OFF", "0"] {
            let a = apercu(&variables(&[("LARP_UPSCALER", valeur)]), &[], None, ECRAN, false);
            assert_eq!((a.upscaler, a.rendu), (Upscaler::Taau, None));
            assert!(a.texte().contains("TAAU"), "{}", a.texte());
            assert_eq!(
                a.texte(),
                format!(
                    "{}{}{}",
                    texte_avec("rendu.apercu_taau", &[("taille_sortie", "2560x1440")]),
                    texte("rendu.separateur"),
                    texte("rendu.note.ecran")
                )
            );
        }
        let settings = releve(&[("upscaler", "off")]);
        assert_eq!(apercu(&[], &[], Some(&settings), None, false).upscaler, Upscaler::Taau);
        assert_eq!(
            apercu(&[], &[], Some(&settings), None, false).texte(),
            texte("rendu.apercu_taau_sans_sortie")
        );
    }

    #[test]
    fn natif_en_series_s_rendu_en_qualite() {
        let profil = variables(&[("LARP_UPSCALER_SCALE", "1.0"), ("LARP_RESOLUTION", "1920x1080")]);
        let arguments: Vec<String> = ["run", "x.exe", "--console", "series-s"].map(str::to_owned).to_vec();
        let a = apercu(&profil, &arguments, None, None, false);
        assert!(a.natif_series_s);
        assert_eq!((a.echelle, a.rendu), (2.0 / 3.0, Some((1280, 720))));
        assert!(a.texte().contains(&texte("rendu.note.series_s")), "{}", a.texte());
        let colle: Vec<String> = ["--console=series-s"].map(str::to_owned).to_vec();
        assert!(apercu(&profil, &colle, None, None, false).natif_series_s);
        let series_x: Vec<String> = ["--console", "series-x"].map(str::to_owned).to_vec();
        let a = apercu(&profil, &series_x, None, None, false);
        assert_eq!((a.natif_series_s, a.rendu), (false, Some((1920, 1080))));
    }

    #[test]
    fn sortie_inconnue() {
        let a = apercu(&variables(&[("LARP_UPSCALER", "dlss")]), &[], None, None, false);
        assert_eq!((a.sortie, a.rendu), (None, None));
        assert_eq!(
            a.texte(),
            texte_avec(
                "rendu.apercu_sans_sortie",
                &[("echelle", "0,5"), ("upscaler", &texte("rendu.upscaler.dlss"))]
            )
        );
    }

    #[test]
    fn les_textes_utilises_existent() {
        for cle in [
            "rendu.apercu",
            "rendu.apercu_sans_sortie",
            "rendu.apercu_taau",
            "rendu.apercu_taau_sans_sortie",
            "rendu.separateur",
            "rendu.note.ecran",
            "rendu.note.series_s",
            "rendu.note.echelle_ignoree",
            "rendu.upscaler.dlss",
            "rendu.upscaler.fsr",
            "rendu.upscaler.xess",
            "rendu.upscaler.dittosr",
            "rendu.upscaler.taau",
            "rendu.upscaler.par_defaut",
        ] {
            assert!(crate::textes::existe(cle), "clé absente : {cle}");
        }
    }
}
