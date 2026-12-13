//! Protocole de test du PortWatch Lab : un préréglage en un clic pour un profil, et la vérification « conforme / non
//! conforme (pourquoi) » d'après les réglages effectifs du profil.
//!
//! Le protocole (obligatoire pour les testeurs du Lab) : sortie 3840x2160, rendue en 2560x1440 et mise à l'échelle par
//! DLSS Qualité (ou FSR Qualité, ou XeSS Ultra Quality : la même échelle de 1/1,5), sur-échantillonnage du pilote
//! (DSR, VSR) permis pour sortir en 4K sur un écran plus petit, **aucune génération d'images**, ray tracing activé
//! comme sur la Series X (ou coupé, un mode à part), qualité Series X.
//!
//! - [`changements`] : les changements du préréglage pour un profil, à passer à [`Edition::modifier_lot`] ;
//!   [`appliquer`] les écrit, avec les contrôles habituels de l'édition (validation, instantané, écriture atomique).
//!   Le préréglage pose aussi la limite à 60 images/s (le maximum de la couche) et `LARP_MEM_LOG=1`, pour que le
//!   rapport du Lab ([`crate::rapport_lab`]) trouve la mémoire vidéo dans le journal.
//! - [`verifier`] (fonction pure) et [`verifier_profil`] : chaque point du protocole, conforme ou non avec sa raison,
//!   d'après ce que la couche retiendra (variable du profil, puis réglage de la machine, puis `settings.ini` de la
//!   copie, puis la valeur de la couche), comme [`crate::rendu`].
//!
//! Rien n'est lancé ni envoyé : le protocole se vérifie sur le profil, en lecture seule.

use serde::Serialize;

use crate::config::Config;
use crate::edition::{self, Changement, CompteRendu, Echec, Edition};
use crate::environnement::{self, PaquetLancement, ProfilLancement};
use crate::profils::Profil;
use crate::reglages::{self, Releve};
use crate::rendu::{self, Upscaler};
use crate::textes::{texte, texte_avec};

/// Taille de sortie du protocole.
pub const SORTIE: &str = "3840x2160";
/// Taille de sortie du protocole, en pixels.
pub const SORTIE_PIXELS: (u32, u32) = (3840, 2160);
/// Taille de rendu du protocole : 3840x2160 à l'échelle 0,667.
pub const RENDU_PIXELS: (u32, u32) = (2560, 1440);
/// Échelle du protocole : Qualité de DLSS et de FSR, Ultra Quality de XeSS (1/1,5).
pub const ECHELLE: &str = "0.667";
/// Limite d'images posée par le préréglage : le maximum de la couche.
pub const LIMITE_IMAGES: &str = "60";

const RESOLUTION: &str = "LARP_RESOLUTION";
const UPSCALER: &str = "LARP_UPSCALER";
const ECHELLE_VARIABLE: &str = "LARP_UPSCALER_SCALE";
const GENERATION: &str = "LARP_FRAME_GENERATION";
const LIMITE: &str = "LARP_FRAME_RATE";
const RT: &str = "LARP_RT";
const MEMOIRE: &str = "LARP_MEM_LOG";
/// Réglages de qualité que le préréglage remet au niveau du jeu (celui de la Series X) : variable, clé de
/// `settings.ini`, valeur du préréglage, et valeurs qui gardent ce niveau.
const QUALITE: [(&str, &str, &str, &[&str]); 4] = [
    ("LARP_TEXTURE_DETAIL", "texture_detail", "full", &["full", "0"]),
    ("LARP_DRAW_SCALE", "draw_scale", "100%", &["100%", "1", "1.0", "1.00"]),
    (
        "LARP_CROWD_DENSITY",
        "crowd_density",
        "100%",
        &["100%", "1", "1.0", "1.00"],
    ),
    (
        "LARP_TRAFFIC_DENSITY",
        "traffic_density",
        "100%",
        &["100%", "1", "1.0", "1.00"],
    ),
];
const OPTION_CONSOLE: &str = "--console";
const OPTION_BUDGET_FLUX: &str = "--stream-budget";
const CONSOLE_SERIES_X: &str = "series-x";

/// Mode de ray tracing du protocole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeRt {
    /// Ray tracing activé, comme sur la Series X (`LARP_RT=hardware`, ou sans la variable).
    Active,
    /// Ray tracing coupé (`LARP_RT=off`) : un mode à part du protocole.
    Coupe,
}

impl ModeRt {
    /// `on` ou `off` (ligne de commande, fenêtre), casse ignorée.
    pub fn depuis(texte: &str) -> Option<Self> {
        match texte.trim().to_ascii_lowercase().as_str() {
            "on" | "1" | "hardware" => Some(ModeRt::Active),
            "off" | "0" => Some(ModeRt::Coupe),
            _ => None,
        }
    }

    /// Valeur de `LARP_RT`.
    pub fn valeur(self) -> &'static str {
        match self {
            ModeRt::Active => "hardware",
            ModeRt::Coupe => "off",
        }
    }

    /// « RT On » ou « RT Off », comme le formulaire du Lab.
    pub fn libelle(self) -> String {
        texte(self.cle())
    }

    /// Clé du libellé.
    pub fn cle(self) -> &'static str {
        match self {
            ModeRt::Active => "protocole_lab.mode.rt_active",
            ModeRt::Coupe => "protocole_lab.mode.rt_coupe",
        }
    }
}

/// Mise à l'échelle permise par le protocole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpscalerLab {
    Dlss,
    Fsr,
    Xess,
}

impl UpscalerLab {
    /// `dlss`, `fsr` ou `xess`, casse ignorée.
    pub fn depuis(texte: &str) -> Option<Self> {
        match texte.trim().to_ascii_lowercase().as_str() {
            "dlss" => Some(UpscalerLab::Dlss),
            "fsr" => Some(UpscalerLab::Fsr),
            "xess" => Some(UpscalerLab::Xess),
            _ => None,
        }
    }

    /// Valeur de `LARP_UPSCALER`.
    pub fn valeur(self) -> &'static str {
        match self {
            UpscalerLab::Dlss => "dlss",
            UpscalerLab::Fsr => "fsr",
            UpscalerLab::Xess => "xess",
        }
    }

    /// Nom et mode, comme le formulaire du Lab les demande : « DLSS Quality », « FSR Quality », « XeSS Ultra Quality ».
    pub fn libelle(self) -> String {
        texte(match self {
            UpscalerLab::Dlss => "protocole_lab.upscaler.dlss",
            UpscalerLab::Fsr => "protocole_lab.upscaler.fsr",
            UpscalerLab::Xess => "protocole_lab.upscaler.xess",
        })
    }
}

/// Changements du préréglage du protocole pour ce profil, dans l'ordre : sortie, mise à l'échelle, échelle, génération
/// d'images coupée, limite à 60, ray tracing, qualité du jeu, mémoire vidéo dans le journal, puis les arguments avec
/// la console Series X et sans `--stream-budget`. Sans `upscaler`, celui du profil s'il est permis, sinon DLSS.
pub fn changements(profil: &Profil, rt: ModeRt, upscaler: Option<UpscalerLab>) -> Vec<Changement> {
    let upscaler = upscaler
        .or_else(|| profil.variable(UPSCALER).and_then(UpscalerLab::depuis))
        .unwrap_or(UpscalerLab::Dlss);
    let variable = |nom: &str, valeur: &str| Changement::valeur(format!("variables.{nom}"), valeur);
    let mut liste = vec![
        variable(RESOLUTION, SORTIE),
        variable(UPSCALER, upscaler.valeur()),
        variable(ECHELLE_VARIABLE, ECHELLE),
        variable(GENERATION, "off"),
        variable(LIMITE, LIMITE_IMAGES),
        variable(RT, rt.valeur()),
    ];
    liste.extend(QUALITE.iter().map(|(nom, _, valeur, _)| variable(nom, valeur)));
    liste.push(variable(MEMOIRE, "1"));
    let arguments = arguments_series_x(&profil.arguments);
    if arguments != profil.arguments {
        let json = serde_json::to_string(&arguments).unwrap_or_default();
        liste.push(Changement::valeur("arguments", json));
    }
    // Le préréglage n'allume jamais une variable à risque (`LARP_WEATHER_FIX`, perte de la carte graphique) ; il ne
    // touche pas non plus celle que le profil a déjà, dont la page et `jouer` donnent l'avertissement.
    liste.retain(|changement| !edition::allume_un_risque(changement));
    liste
}

/// Les arguments avec `--console series-x` (à la place de la console donnée, ou ajoutée avant `--`) et sans
/// `--stream-budget`, dans les arguments qui vont à la couche (avant `--`).
pub fn arguments_series_x(arguments: &[String]) -> Vec<String> {
    let fin = arguments.iter().position(|a| a == "--").unwrap_or(arguments.len());
    let (avant, apres) = arguments.split_at(fin);
    let mut sortie = Vec::with_capacity(arguments.len() + 2);
    let mut console = false;
    let mut suite = avant.iter();
    while let Some(argument) = suite.next() {
        if argument == OPTION_CONSOLE {
            suite.next();
            if !console {
                sortie.push(OPTION_CONSOLE.to_owned());
                sortie.push(CONSOLE_SERIES_X.to_owned());
                console = true;
            }
        } else if argument.starts_with(&format!("{OPTION_CONSOLE}=")) {
            if !console {
                sortie.push(OPTION_CONSOLE.to_owned());
                sortie.push(CONSOLE_SERIES_X.to_owned());
                console = true;
            }
        } else if argument == OPTION_BUDGET_FLUX {
            suite.next();
        } else if argument.starts_with(&format!("{OPTION_BUDGET_FLUX}=")) {
            continue;
        } else {
            sortie.push(argument.clone());
        }
    }
    if !console {
        sortie.push(OPTION_CONSOLE.to_owned());
        sortie.push(CONSOLE_SERIES_X.to_owned());
    }
    sortie.extend(apres.iter().cloned());
    sortie
}

/// Applique le préréglage du protocole au profil `nom` : une seule validation et une seule écriture (instantané de
/// l'ancienne version, écriture atomique), refusée en entier au moindre problème. Les arguments sont un champ avancé :
/// le préréglage les change quand même, avec la même validation.
pub fn appliquer(
    edition: &mut Edition,
    nom: &str,
    rt: ModeRt,
    upscaler: Option<UpscalerLab>,
) -> Result<CompteRendu, Echec> {
    let profil = edition.lire_profil(nom)?;
    edition.modifier_lot(&profil.nom, &changements(&profil, rt, upscaler), true)
}

/// Un point du protocole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Point {
    /// `sortie`, `upscaler`, `rendu`, `generation`, `console`, `budget`, `qualite` ou `rt`.
    pub id: &'static str,
    pub conforme: bool,
    /// Ce qui est vu, et ce qu'il faut changer quand le point n'est pas conforme.
    pub texte: String,
}

/// Vérification du protocole pour un profil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Verification {
    /// Tous les points sont conformes.
    pub conforme: bool,
    /// Mode de ray tracing retenu.
    pub mode_rt: ModeRt,
    /// Mise à l'échelle retenue, si elle est permise par le protocole.
    pub upscaler: Option<UpscalerLab>,
    /// « Lab protocol: compliant (RT On) » ou « Lab protocol: not compliant (2 points) ».
    pub titre: String,
    pub points: Vec<Point>,
    /// Remarques qui ne rendent pas le profil non conforme (limite d'images, mémoire vidéo dans le journal).
    pub notes: Vec<String>,
}

impl Verification {
    /// Le titre, les points non conformes (puis les conformes), et les notes : une ligne chacun.
    pub fn lignes(&self) -> Vec<String> {
        let mut lignes = vec![self.titre.clone()];
        let marque = |point: &Point| {
            let cle = if point.conforme {
                "protocole_lab.marque.conforme"
            } else {
                "protocole_lab.marque.non_conforme"
            };
            texte_avec(cle, &[("detail", &point.texte)])
        };
        lignes.extend(self.points.iter().filter(|p| !p.conforme).map(marque));
        lignes.extend(self.points.iter().filter(|p| p.conforme).map(marque));
        lignes.extend(
            self.notes
                .iter()
                .map(|note| texte_avec("protocole_lab.marque.note", &[("detail", note)])),
        );
        lignes
    }

    /// Les raisons de la non-conformité, en une phrase (vide si le profil est conforme).
    pub fn raisons(&self) -> Vec<String> {
        self.points
            .iter()
            .filter(|p| !p.conforme)
            .map(|p| p.texte.clone())
            .collect()
    }
}

/// Une valeur que la couche retiendra : la variable (profil, puis réglages de la machine), sinon la clé de
/// `settings.ini`.
fn effective<'a>(
    variables: &'a [(String, String)],
    reglages: Option<&'a Releve>,
    nom: &str,
    cle: &str,
) -> Option<&'a str> {
    variables
        .iter()
        .find(|(pose, _)| pose.eq_ignore_ascii_case(nom))
        .map(|(_, valeur)| valeur.as_str())
        .or_else(|| reglages.and_then(|r| r.get(cle)).map(String::as_str))
        .map(str::trim)
        .filter(|valeur| !valeur.is_empty())
}

/// Dernière valeur d'une option d'avant `--`, écrite `--option valeur` ou `--option=valeur`.
fn valeur_option<'a>(arguments: &'a [String], option: &str) -> Option<&'a str> {
    let fin = arguments.iter().position(|a| a == "--").unwrap_or(arguments.len());
    let mut valeur = None;
    let mut suite = arguments[..fin].iter();
    while let Some(argument) = suite.next() {
        if argument == option {
            valeur = suite.next().map(String::as_str);
        } else if let Some(collee) = argument.strip_prefix(option).and_then(|reste| reste.strip_prefix('=')) {
            valeur = Some(collee);
        }
    }
    valeur
}

/// Vérifie le protocole d'après les valeurs données (fonction pure) : `variables`, celles du profil puis les
/// réglages de la machine qu'il reçoit ; `arguments`, ceux du profil ; `reglages`, `settings.ini` de la copie.
pub fn verifier(variables: &[(String, String)], arguments: &[String], reglages: Option<&Releve>) -> Verification {
    let mut points = Vec::new();
    let mut point = |id: &'static str, conforme: bool, texte: String| points.push(Point { id, conforme, texte });

    // Sortie.
    let sortie = effective(variables, reglages, RESOLUTION, "resolution");
    match sortie.map(|valeur| (valeur, rendu::sortie_de(valeur))) {
        Some((_, Some(taille))) if taille == SORTIE_PIXELS => {
            point(
                "sortie",
                true,
                texte_avec("protocole_lab.point.sortie_ok", &[("taille_sortie", SORTIE)]),
            );
        }
        Some((valeur, _)) => point(
            "sortie",
            false,
            texte_avec(
                "protocole_lab.point.sortie",
                &[("valeur", valeur), ("taille_sortie", SORTIE)],
            ),
        ),
        None => point(
            "sortie",
            false,
            texte_avec("protocole_lab.point.sortie_absente", &[("taille_sortie", SORTIE)]),
        ),
    }

    // Mise à l'échelle et taille de rendu.
    let upscaler_texte = effective(variables, reglages, UPSCALER, "upscaler");
    let upscaler = upscaler_texte.and_then(|valeur| match valeur.to_ascii_lowercase().as_str() {
        "1" => Some(UpscalerLab::Dlss),
        "2" => Some(UpscalerLab::Fsr),
        "3" => Some(UpscalerLab::Xess),
        autre => UpscalerLab::depuis(autre),
    });
    match (upscaler, upscaler_texte) {
        (Some(permis), _) => point(
            "upscaler",
            true,
            texte_avec("protocole_lab.point.upscaler_ok", &[("upscaler", &permis.libelle())]),
        ),
        (None, Some(valeur)) => point(
            "upscaler",
            false,
            texte_avec("protocole_lab.point.upscaler", &[("valeur", valeur)]),
        ),
        (None, None) => point("upscaler", false, texte("protocole_lab.point.upscaler_absent")),
    }
    let apercu = rendu::apercu(variables, arguments, reglages, None, false);
    let echelle = format!("{:.3}", apercu.echelle);
    match (apercu.upscaler, apercu.rendu) {
        (Upscaler::Taau, _) => point("rendu", false, texte("protocole_lab.point.rendu_taau")),
        (_, Some(taille)) if taille == RENDU_PIXELS => point(
            "rendu",
            true,
            texte_avec(
                "protocole_lab.point.rendu_ok",
                &[("rendu", &format!("{}x{}", taille.0, taille.1)), ("echelle", &echelle)],
            ),
        ),
        (_, Some(taille)) => point(
            "rendu",
            false,
            texte_avec(
                "protocole_lab.point.rendu",
                &[
                    ("rendu", &format!("{}x{}", taille.0, taille.1)),
                    ("echelle", &echelle),
                    ("attendu", &format!("{}x{}", RENDU_PIXELS.0, RENDU_PIXELS.1)),
                ],
            ),
        ),
        (_, None) => point(
            "rendu",
            false,
            texte_avec(
                "protocole_lab.point.rendu_inconnu",
                &[("attendu", &format!("{}x{}", RENDU_PIXELS.0, RENDU_PIXELS.1))],
            ),
        ),
    }

    // Génération d'images : coupée sans la variable ni la clé (valeur de la couche).
    let generation = effective(variables, reglages, GENERATION, "frame_generation").unwrap_or("off");
    if matches!(generation.to_ascii_lowercase().as_str(), "off" | "0") {
        point("generation", true, texte("protocole_lab.point.generation_ok"));
    } else {
        point(
            "generation",
            false,
            texte_avec("protocole_lab.point.generation", &[("valeur", generation)]),
        );
    }

    // Console : larp prend la Series X sans console donnée.
    match valeur_option(arguments, OPTION_CONSOLE) {
        Some(console) if !console.eq_ignore_ascii_case(CONSOLE_SERIES_X) => point(
            "console",
            false,
            texte_avec("protocole_lab.point.console", &[("console", console)]),
        ),
        _ => point("console", true, texte("protocole_lab.point.console_ok")),
    }
    if let Some(budget) = valeur_option(arguments, OPTION_BUDGET_FLUX) {
        point(
            "budget",
            false,
            texte_avec("protocole_lab.point.budget", &[("valeur", budget)]),
        );
    }

    // Qualité du jeu : texture, distance d'affichage, foule et circulation.
    let baisses: Vec<String> = QUALITE
        .iter()
        .filter_map(|(nom, cle, _, gardes)| {
            let valeur = effective(variables, reglages, nom, cle)?;
            (!gardes.iter().any(|garde| garde.eq_ignore_ascii_case(valeur))).then(|| format!("{nom}={valeur}"))
        })
        .collect();
    if baisses.is_empty() {
        point("qualite", true, texte("protocole_lab.point.qualite_ok"));
    } else {
        point(
            "qualite",
            false,
            texte_avec("protocole_lab.point.qualite", &[("liste", &baisses.join(", "))]),
        );
    }

    // Ray tracing : les deux modes sont permis ; une valeur inconnue est lue « hardware » par la couche.
    let mode_rt = match effective(variables, None, RT, "") {
        Some(valeur) if valeur.eq_ignore_ascii_case("off") => ModeRt::Coupe,
        _ => ModeRt::Active,
    };
    let cle_rt = match mode_rt {
        ModeRt::Active => "protocole_lab.point.rt_active",
        ModeRt::Coupe => "protocole_lab.point.rt_coupe",
    };
    point("rt", true, texte(cle_rt));

    // Notes : limite d'images et mémoire vidéo dans le journal.
    let mut notes = Vec::new();
    match effective(variables, reglages, LIMITE, "frame_rate") {
        Some(limite) if limite == LIMITE_IMAGES => {}
        Some(limite) => notes.push(texte_avec(
            "protocole_lab.note.limite",
            &[("valeur", limite), ("maximum", LIMITE_IMAGES)],
        )),
        None => notes.push(texte_avec(
            "protocole_lab.note.limite_absente",
            &[("maximum", LIMITE_IMAGES)],
        )),
    }
    if effective(variables, None, MEMOIRE, "") != Some("1") {
        notes.push(texte("protocole_lab.note.memoire"));
    }

    let non_conformes = points.iter().filter(|p| !p.conforme).count();
    let titre = if non_conformes == 0 {
        texte_avec("protocole_lab.conforme", &[("valeur", &mode_rt.libelle())])
    } else {
        texte_avec("protocole_lab.non_conforme", &[("nombre", &non_conformes.to_string())])
    };
    Verification {
        conforme: non_conformes == 0,
        mode_rt,
        upscaler,
        titre,
        points,
        notes,
    }
}

/// Vérifie le protocole pour un profil : ses variables, les réglages de la machine qu'il reçoit
/// ([`environnement::reglages_de_la_machine`]) et `settings.ini` de sa copie, relu en lecture seule (absent ou
/// illisible : ignoré).
pub fn verifier_profil(profil: &Profil, config: &Config) -> Verification {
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
    verifier(&variables, &profil.arguments, settings.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profils::{Famille, Paquet};

    fn liste(valeurs: &[&str]) -> Vec<String> {
        valeurs.iter().map(|v| (*v).to_owned()).collect()
    }

    fn variables(valeurs: &[(&str, &str)]) -> Vec<(String, String)> {
        valeurs
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn profil(variables_du_profil: &[(&str, &str)], arguments: &[&str]) -> Profil {
        Profil {
            nom: "LAB".to_owned(),
            libelle: "Lab".to_owned(),
            origine: None,
            paquet: Paquet {
                dossier: r"X:\paquet".to_owned(),
                exe: r"bin\larp.exe".to_owned(),
                famille: Famille::Jlvi,
                sha256_debut: "0123456789abcdef".to_owned(),
                sha256: None,
                options_connues: None,
                dll_attendues: None,
            },
            jeu: Some(r"X:\jeu".to_owned()),
            donnees: r"{racine}\donnees\{nom}".to_owned(),
            source_des_sauvegardes: r"X:\vraies".to_owned(),
            dossiers_proteges: None,
            cache: r"{racine}\cache\{nom}".to_owned(),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: None,
            prefixe_journal: None,
            variables: variables(variables_du_profil),
            arguments: liste(arguments),
            code_tiers: None,
            notes: None,
        }
    }

    /// Le profil après les changements du préréglage, appliqués comme le ferait l'édition (sans disque).
    fn apres_prereglage(
        profil: &Profil,
        rt: ModeRt,
        upscaler: Option<UpscalerLab>,
    ) -> (Vec<(String, String)>, Vec<String>) {
        let mut vars = profil.variables.clone();
        let mut args = profil.arguments.clone();
        for changement in changements(profil, rt, upscaler) {
            let saisie = changement.saisie.clone().unwrap();
            if let Some(nom) = changement.cle.strip_prefix("variables.") {
                match vars.iter_mut().find(|(n, _)| n == nom) {
                    Some((_, valeur)) => *valeur = saisie,
                    None => vars.push((nom.to_owned(), saisie)),
                }
            } else {
                assert_eq!(changement.cle, "arguments");
                args = serde_json::from_str(&saisie).unwrap();
            }
        }
        (vars, args)
    }

    const SERIES_S: [&str; 7] = [
        "run",
        r"{jeu}\game_scarlett_master.exe",
        "--execute",
        "--console",
        "series-s",
        "--stream-budget",
        "3977",
    ];

    #[test]
    fn le_prereglage_rend_le_profil_conforme_dans_les_deux_modes() {
        let depart = profil(
            &[
                ("LARP_CACHE_DIR", "{cache}"),
                ("LARP_FRAME_GENERATION", "2x"),
                ("LARP_UPSCALER", "fsr"),
                ("LARP_UPSCALER_SCALE", "0.5"),
                ("LARP_DRAW_SCALE", "60%"),
                ("LARP_FRAME_RATE", "30"),
            ],
            &SERIES_S,
        );
        let avant = verifier(&depart.variables, &depart.arguments, None);
        assert!(!avant.conforme);
        let ids: Vec<&str> = avant.points.iter().filter(|p| !p.conforme).map(|p| p.id).collect();
        assert_eq!(ids, ["sortie", "rendu", "generation", "console", "budget", "qualite"]);
        assert!(avant.titre.contains('6'), "{}", avant.titre);

        for (rt, valeur) in [(ModeRt::Active, "hardware"), (ModeRt::Coupe, "off")] {
            let (vars, args) = apres_prereglage(&depart, rt, None);
            let verification = verifier(&vars, &args, None);
            assert!(verification.conforme, "{:?}", verification.lignes());
            assert_eq!(verification.mode_rt, rt);
            // L'upscaler permis du profil est gardé.
            assert_eq!(verification.upscaler, Some(UpscalerLab::Fsr));
            assert!(verification.notes.is_empty(), "{:?}", verification.notes);
            assert!(vars.contains(&("LARP_RT".to_owned(), valeur.to_owned())));
            assert!(vars.contains(&("LARP_MEM_LOG".to_owned(), "1".to_owned())));
            assert!(vars.contains(&("LARP_FRAME_RATE".to_owned(), "60".to_owned())));
            assert!(vars.contains(&("LARP_CACHE_DIR".to_owned(), "{cache}".to_owned())));
            assert_eq!(
                args,
                liste(&[
                    "run",
                    r"{jeu}\game_scarlett_master.exe",
                    "--execute",
                    "--console",
                    "series-x"
                ])
            );
        }
    }

    /// Le préréglage du Lab n'allume jamais `LARP_WEATHER_FIX` (perte de la carte graphique, retiré par MiniXS), dans
    /// aucun mode, avec aucun upscaler ; il ne touche pas non plus la valeur que le profil a déjà.
    #[test]
    fn le_prereglage_n_allume_jamais_une_variable_a_risque() {
        const CLE: &str = "variables.LARP_WEATHER_FIX";
        let upscalers = [UpscalerLab::Dlss, UpscalerLab::Fsr, UpscalerLab::Xess];
        for deja in [None, Some("0"), Some("1")] {
            let mut variables = vec![("LARP_CACHE_DIR", "{cache}")];
            variables.extend(deja.map(|valeur| ("LARP_WEATHER_FIX", valeur)));
            let depart = profil(&variables, &SERIES_S);
            for rt in [ModeRt::Active, ModeRt::Coupe] {
                for upscaler in [None].into_iter().chain(upscalers.map(Some)) {
                    let liste = changements(&depart, rt, upscaler);
                    let touchee = liste.iter().any(|c| c.cle.eq_ignore_ascii_case(CLE));
                    assert!(!touchee, "{deja:?} {rt:?} {upscaler:?}");
                    let (vars, _) = apres_prereglage(&depart, rt, upscaler);
                    let meteo = vars.iter().find(|(nom, _)| nom == "LARP_WEATHER_FIX");
                    assert_eq!(meteo.map(|(_, v)| v.as_str()), deja, "{rt:?} {upscaler:?}");
                }
            }
        }
        // Le garde-fou lui-même : un changement qui allumerait la variable est reconnu, pas celui qui l'éteint.
        let allume = |changement: Changement| edition::allume_un_risque(&changement);
        assert!(allume(Changement::valeur(CLE, "1")));
        assert!(!allume(Changement::valeur(CLE, "0")));
        assert!(!allume(Changement::defaut(CLE)));
        assert!(!allume(Changement::valeur("variables.LARP_RT", "1")));
    }

    #[test]
    fn upscaler_choisi_ou_dlss_par_defaut() {
        let sans = profil(&[], &SERIES_S);
        let (vars, _) = apres_prereglage(&sans, ModeRt::Active, None);
        assert!(vars.contains(&("LARP_UPSCALER".to_owned(), "dlss".to_owned())));
        let (vars, _) = apres_prereglage(&sans, ModeRt::Active, Some(UpscalerLab::Xess));
        assert!(vars.contains(&("LARP_UPSCALER".to_owned(), "xess".to_owned())));
        // XeSS Ultra Quality : la même échelle 0,667, le même rendu 2560x1440.
        let verification = verifier(&vars, &arguments_series_x(&sans.arguments), None);
        assert!(verification.conforme, "{:?}", verification.lignes());
        assert_eq!(verification.upscaler, Some(UpscalerLab::Xess));
    }

    #[test]
    fn arguments_mis_en_series_x() {
        assert_eq!(
            arguments_series_x(&liste(&[
                "run",
                "x.exe",
                "--console=series-s",
                "--stream-budget=2000",
                "--",
                "-skip"
            ])),
            liste(&["run", "x.exe", "--console", "series-x", "--", "-skip"])
        );
        assert_eq!(
            arguments_series_x(&liste(&["run", "x.exe", "--execute"])),
            liste(&["run", "x.exe", "--execute", "--console", "series-x"])
        );
        let deja = liste(&["run", "x.exe", "--console", "series-x"]);
        assert_eq!(arguments_series_x(&deja), deja);
        // Un profil déjà en Series X sans budget ne reçoit aucun changement d'arguments.
        let p = profil(&[], &["run", "x.exe", "--console", "series-x"]);
        assert!(
            !changements(&p, ModeRt::Active, None)
                .iter()
                .any(|c| c.cle == "arguments")
        );
    }

    #[test]
    fn raisons_de_non_conformite() {
        let args = liste(&["run", "x.exe", "--console", "series-x"]);
        // Sortie et rendu faux, génération d'images, upscaler du jeu.
        let v = verifier(
            &variables(&[
                ("LARP_RESOLUTION", "1440p"),
                ("LARP_UPSCALER", "off"),
                ("LARP_FRAME_GENERATION", "2x"),
                ("LARP_TEXTURE_DETAIL", "1 level down"),
            ]),
            &args,
            None,
        );
        let faux: Vec<&str> = v.points.iter().filter(|p| !p.conforme).map(|p| p.id).collect();
        assert_eq!(faux, ["sortie", "upscaler", "rendu", "generation", "qualite"]);
        assert_eq!(v.raisons().len(), 5);
        assert!(v.raisons()[0].contains("1440p"));
        assert!(v.raisons()[4].contains("LARP_TEXTURE_DETAIL=1 level down"));
        // Mauvaise échelle : rendu 1920x1088 au lieu de 2560x1440.
        let v = verifier(
            &variables(&[
                ("LARP_RESOLUTION", "3840x2160"),
                ("LARP_UPSCALER", "dlss"),
                ("LARP_UPSCALER_SCALE", "0.5"),
            ]),
            &args,
            None,
        );
        let rendu = v.points.iter().find(|p| p.id == "rendu").unwrap();
        assert!(!rendu.conforme && rendu.texte.contains("1920x1088"), "{}", rendu.texte);
        // Rien de posé : la sortie suit l'écran, la couche choisit l'upscaler.
        let v = verifier(&[], &args, None);
        assert!(!v.conforme);
        assert!(v.notes.len() == 2, "{:?}", v.notes);
    }

    #[test]
    fn settings_ini_de_la_copie_compte_sans_variable() {
        let args = liste(&["run", "x.exe", "--console", "series-x"]);
        let mut ini = Releve::new();
        for (cle, valeur) in [
            ("resolution", "3840x2160"),
            ("upscaler", "dlss"),
            ("upscaler_mode", "quality"),
            ("frame_generation", "2x"),
            ("frame_rate", "60"),
        ] {
            ini.insert(cle.to_owned(), valeur.to_owned());
        }
        let v = verifier(&variables(&[("LARP_MEM_LOG", "1")]), &args, Some(&ini));
        let faux: Vec<&str> = v.points.iter().filter(|p| !p.conforme).map(|p| p.id).collect();
        assert_eq!(faux, ["generation"]);
        // La variable l'emporte sur settings.ini.
        let v = verifier(
            &variables(&[("LARP_MEM_LOG", "1"), ("LARP_FRAME_GENERATION", "off")]),
            &args,
            Some(&ini),
        );
        assert!(v.conforme, "{:?}", v.lignes());
        assert!(v.notes.is_empty());
    }

    #[test]
    fn modes_et_upscalers_lus() {
        assert_eq!(ModeRt::depuis("ON"), Some(ModeRt::Active));
        assert_eq!(ModeRt::depuis("off"), Some(ModeRt::Coupe));
        assert_eq!(ModeRt::depuis("peut-etre"), None);
        assert_eq!(UpscalerLab::depuis("XeSS"), Some(UpscalerLab::Xess));
        assert_eq!(UpscalerLab::depuis("dittosr"), None);
        // Chaque valeur posée par le préréglage est permise par le catalogue des variables.
        let p = profil(&[], &SERIES_S);
        for changement in changements(&p, ModeRt::Coupe, Some(UpscalerLab::Fsr)) {
            if let Some(nom) = changement.cle.strip_prefix("variables.") {
                let variable = crate::edition::variable_connue(nom).unwrap_or_else(|| panic!("{nom} inconnue"));
                assert!(!variable.avance, "{nom} ne doit pas demander le mode avancé");
                assert!(
                    crate::edition::valeur_permise(&variable.genre, changement.saisie.as_deref().unwrap()),
                    "{nom}={:?}",
                    changement.saisie
                );
            }
        }
    }

    #[test]
    fn cles_presentes() {
        for cle in [
            "protocole_lab.mode.rt_active",
            "protocole_lab.mode.rt_coupe",
            "protocole_lab.upscaler.dlss",
            "protocole_lab.upscaler.fsr",
            "protocole_lab.upscaler.xess",
            "protocole_lab.conforme",
            "protocole_lab.non_conforme",
            "protocole_lab.marque.conforme",
            "protocole_lab.marque.non_conforme",
            "protocole_lab.marque.note",
            "protocole_lab.point.sortie_ok",
            "protocole_lab.point.sortie",
            "protocole_lab.point.sortie_absente",
            "protocole_lab.point.upscaler_ok",
            "protocole_lab.point.upscaler",
            "protocole_lab.point.upscaler_absent",
            "protocole_lab.point.rendu_taau",
            "protocole_lab.point.rendu_ok",
            "protocole_lab.point.rendu",
            "protocole_lab.point.rendu_inconnu",
            "protocole_lab.point.generation_ok",
            "protocole_lab.point.generation",
            "protocole_lab.point.console_ok",
            "protocole_lab.point.console",
            "protocole_lab.point.budget",
            "protocole_lab.point.qualite_ok",
            "protocole_lab.point.qualite",
            "protocole_lab.point.rt_active",
            "protocole_lab.point.rt_coupe",
            "protocole_lab.note.limite",
            "protocole_lab.note.limite_absente",
            "protocole_lab.note.memoire",
        ] {
            assert!(crate::textes::existe(cle), "clé absente : {cle}");
        }
    }
}
