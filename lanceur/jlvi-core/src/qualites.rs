//! Qualités graphiques proposées selon le matériel : Basse, Moyenne, Haute et Ultra (lanceur 0.4.0).
//!
//! Idée et seuils repris du lanceur de vodka-rdna v1.4.1-pre.2 (GPL-3.0, `launcher\src-tauri\src\presets.rs`,
//! « hardware-gated graphics presets ») : chaque qualité demande une mémoire vidéo et une mémoire vive minimales, et la
//! plus haute que la machine atteint est proposée. Les seuils sont ceux de vodka-rdna, en Gio comme Windows les donne
//! (une carte de 8 Go en annonce environ 7,9 ; 32 Go de mémoire vive en donnent environ 30,9) ; la page montre les
//! nombres ronds ([`Qualite::vram_affichee_go`], [`Qualite::ram_affichee_go`]).
//!
//! Différences avec vodka-rdna :
//! - une qualité ne touche que quatre variables du profil, par [`crate::edition::Edition::modifier_lot`] (validation,
//!   instantané, écriture atomique) : la définition (`LARP_RESOLUTION`), l'échelle de rendu (`LARP_UPSCALER_SCALE`)
//!   et le détail des textures (`LARP_TEXTURE_DETAIL`). La génération d'images, la limite d'images (60 au plus), la
//!   mise à l'échelle et la console restent celles du profil : elles dépendent de la génération de la carte, que la
//!   seule mémoire ne dit pas ;
//! - une qualité au-dessus de celle de la machine n'est appliquée qu'avec un forçage explicite ([`resoudre`]), que la
//!   page ne propose qu'après un avertissement ;
//! - rien n'est écrit sans un clic : [`proposer`] est pur.

use serde::Serialize;

use crate::edition::Changement;
use crate::machine::{Carte, Machine};
use crate::nombres;
use crate::recommandation::choisir_carte;
use crate::textes::{texte, texte_avec};

/// Mio par Gio.
const MIO_PAR_GIO: f64 = 1024.0;

/// Les quatre qualités, de la plus légère à la plus lourde.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Qualite {
    Basse,
    Moyenne,
    Haute,
    Ultra,
}

impl Qualite {
    /// Les quatre qualités, dans l'ordre.
    pub const TOUTES: [Qualite; 4] = [Qualite::Basse, Qualite::Moyenne, Qualite::Haute, Qualite::Ultra];

    /// Identifiant : `low`, `medium`, `high`, `ultra` (ceux de vodka-rdna).
    pub fn identifiant(self) -> &'static str {
        match self {
            Qualite::Basse => "low",
            Qualite::Moyenne => "medium",
            Qualite::Haute => "high",
            Qualite::Ultra => "ultra",
        }
    }

    /// Qualité d'un identifiant, casse ignorée.
    pub fn depuis_identifiant(identifiant: &str) -> Option<Qualite> {
        Qualite::TOUTES
            .into_iter()
            .find(|q| q.identifiant().eq_ignore_ascii_case(identifiant.trim()))
    }

    /// Nom affiché (`qualite.<id>.nom`).
    pub fn nom(self) -> String {
        texte(&format!("qualite.{}.nom", self.identifiant()))
    }

    /// Ce que la qualité change, en une phrase (`qualite.<id>.description`).
    pub fn description(self) -> String {
        texte(&format!("qualite.{}.description", self.identifiant()))
    }

    /// Mémoire vidéo minimale, en Gio, telle que Windows la donne.
    pub fn vram_min_gio(self) -> f64 {
        match self {
            Qualite::Basse => 0.0,
            Qualite::Moyenne => 7.0,
            Qualite::Haute => 11.0,
            Qualite::Ultra => 15.0,
        }
    }

    /// Mémoire vive minimale, en Gio, telle que Windows la donne.
    pub fn ram_min_gio(self) -> f64 {
        match self {
            Qualite::Basse => 0.0,
            Qualite::Moyenne | Qualite::Haute => 15.0,
            Qualite::Ultra => 30.0,
        }
    }

    /// Mémoire vidéo demandée, en nombre rond (affichage).
    pub fn vram_affichee_go(self) -> u32 {
        match self {
            Qualite::Basse => 0,
            Qualite::Moyenne => 8,
            Qualite::Haute => 12,
            Qualite::Ultra => 16,
        }
    }

    /// Mémoire vive demandée, en nombre rond (affichage).
    pub fn ram_affichee_go(self) -> u32 {
        match self {
            Qualite::Basse => 0,
            Qualite::Moyenne | Qualite::Haute => 16,
            Qualite::Ultra => 32,
        }
    }

    /// Variables du profil que la qualité pose (`Some`) ou retire pour laisser la valeur de la couche (`None`).
    pub fn variables(self) -> [(&'static str, Option<&'static str>); 3] {
        let (definition, echelle, textures) = match self {
            Qualite::Basse => (Some("1080p"), "performance", "2 levels down"),
            Qualite::Moyenne => (Some("1080p"), "balanced", "full"),
            Qualite::Haute => (Some("1440p"), "quality", "full"),
            // Ultra : la définition de l'écran (variable retirée).
            Qualite::Ultra => (None, "quality", "full"),
        };
        [
            ("LARP_RESOLUTION", definition),
            ("LARP_UPSCALER_SCALE", Some(echelle)),
            ("LARP_TEXTURE_DETAIL", Some(textures)),
        ]
    }

    /// Les changements du profil, pour [`crate::edition::Edition::modifier_lot`].
    pub fn changements(self) -> Vec<Changement> {
        self.variables()
            .into_iter()
            .map(|(nom, valeur)| {
                let cle = format!("variables.{nom}");
                match valeur {
                    Some(valeur) => Changement::valeur(cle, valeur),
                    None => Changement::defaut(cle),
                }
            })
            .collect()
    }
}

/// La plus haute qualité que permettent cette mémoire vidéo et cette mémoire vive (en Gio).
pub fn maximum(vram_gio: f64, ram_gio: f64) -> Qualite {
    Qualite::TOUTES
        .into_iter()
        .rev()
        .find(|q| vram_gio >= q.vram_min_gio() && ram_gio >= q.ram_min_gio())
        .unwrap_or(Qualite::Basse)
}

/// Refus d'une qualité demandée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusQualite {
    /// Identifiant inconnu.
    Inconnue,
    /// Au-dessus de la qualité de la machine, sans forçage.
    AuDessus { maximum: Qualite },
}

impl RefusQualite {
    /// Message dans la langue des textes.
    pub fn message(&self, demandee: &str) -> String {
        match self {
            RefusQualite::Inconnue => texte_avec("qualite.refus.inconnue", &[("valeur", demandee)]),
            RefusQualite::AuDessus { maximum } => {
                texte_avec("qualite.refus.au_dessus", &[("prereglage", &maximum.nom())])
            }
        }
    }
}

/// Qualité à appliquer : celle demandée, refusée au-dessus de `maximum` sans `forcer`.
pub fn resoudre(demandee: &str, maximum: Qualite, forcer: bool) -> Result<Qualite, RefusQualite> {
    let qualite = Qualite::depuis_identifiant(demandee).ok_or(RefusQualite::Inconnue)?;
    if qualite > maximum && !forcer {
        return Err(RefusQualite::AuDessus { maximum });
    }
    Ok(qualite)
}

/// Une qualité vue par la page.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct QualiteVue {
    pub identifiant: &'static str,
    pub nom: String,
    pub description: String,
    /// « 8 Go de mémoire vidéo et 16 Go de mémoire vive », ou « aucun minimum ».
    pub demande: String,
    /// Ce que la qualité pose, variable par variable (« LARP_RESOLUTION = 1080p »).
    pub reglages: Vec<String>,
    /// Permise par la machine (sinon, seulement forcée).
    pub permise: bool,
    pub proposee: bool,
}

/// Proposition de la page Machine.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Proposition {
    /// Qualité proposée ; `None` si la mémoire vidéo ou la mémoire vive ne se lit pas.
    pub proposee: Option<Qualite>,
    /// Identifiant de la qualité proposée (pour la page).
    pub identifiant: Option<&'static str>,
    /// Carte retenue, mémoire vidéo et vive lues, en Gio.
    pub carte: Option<String>,
    pub vram_gio: Option<f64>,
    pub ram_gio: Option<f64>,
    /// Pourquoi cette qualité, en une phrase.
    pub explication: String,
    pub qualites: Vec<QualiteVue>,
}

/// Mémoire vidéo de la carte retenue (celle des recommandations : la dédiée qui a le plus de mémoire), en Gio.
fn carte_retenue(cartes: &[Carte]) -> Option<&Carte> {
    choisir_carte(cartes).map(|(rang, _)| &cartes[rang])
}

fn gio(mio: u64) -> f64 {
    mio as f64 / MIO_PAR_GIO
}

/// Propose une qualité pour cette machine. Fonction pure.
pub fn proposer(machine: &Machine) -> Proposition {
    let carte = machine.cartes.as_deref().and_then(carte_retenue);
    let vram_gio = carte.map(|c| gio(c.memoire_dediee_mo));
    let ram_gio = machine.memoire_vive_mo.map(gio);
    let proposee = match (vram_gio, ram_gio) {
        (Some(vram), Some(ram)) => Some(maximum(vram, ram)),
        _ => None,
    };
    let explication = match (proposee, vram_gio, ram_gio) {
        (Some(qualite), Some(vram), Some(ram)) => {
            let suivante = Qualite::TOUTES.into_iter().find(|q| *q > qualite);
            let base = texte_avec(
                "qualite.explication.proposee",
                &[
                    ("prereglage", &qualite.nom()),
                    ("vram_go", &nombres::nombre(&format!("{vram:.1}"))),
                    ("total_go", &nombres::nombre(&format!("{ram:.1}"))),
                ],
            );
            match suivante {
                Some(suivante) => format!(
                    "{base} {}",
                    texte_avec(
                        "qualite.explication.suivante",
                        &[
                            ("prereglage", &suivante.nom()),
                            ("vram_go", &suivante.vram_affichee_go().to_string()),
                            ("total_go", &suivante.ram_affichee_go().to_string()),
                        ],
                    )
                ),
                None => base,
            }
        }
        _ => texte("qualite.explication.inconnue"),
    };
    let qualites = Qualite::TOUTES
        .into_iter()
        .map(|qualite| QualiteVue {
            identifiant: qualite.identifiant(),
            nom: qualite.nom(),
            description: qualite.description(),
            demande: if qualite == Qualite::Basse {
                texte("qualite.demande.aucune")
            } else {
                texte_avec(
                    "qualite.demande.memoires",
                    &[
                        ("vram_go", &qualite.vram_affichee_go().to_string()),
                        ("total_go", &qualite.ram_affichee_go().to_string()),
                    ],
                )
            },
            reglages: qualite
                .variables()
                .into_iter()
                .map(|(nom, valeur)| match valeur {
                    Some(valeur) => format!("{nom} = {valeur}"),
                    None => texte_avec("qualite.reglage_retire", &[("variable", nom)]),
                })
                .collect(),
            // Sans relevé, aucune qualité n'est « permise » : toutes demandent le forçage, sauf Basse.
            permise: proposee.is_some_and(|p| qualite <= p) || qualite == Qualite::Basse,
            proposee: proposee == Some(qualite),
        })
        .collect();
    Proposition {
        proposee,
        identifiant: proposee.map(Qualite::identifiant),
        carte: carte.map(|c| c.nom.clone()),
        vram_gio,
        ram_gio,
        explication,
        qualites,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Carte;

    fn machine(cartes: Vec<Carte>, ram_mo: Option<u64>) -> Machine {
        Machine {
            cartes: Some(cartes),
            memoire_vive_mo: ram_mo,
            ..Machine::default()
        }
    }

    #[test]
    fn seuils_comme_le_materiel_les_annonce() {
        // RTX 4060 Laptop 8 Go (7,9 Gio annoncés) et 16 Go de mémoire vive (15,7 Gio) : Moyenne.
        assert_eq!(maximum(7.9, 15.7), Qualite::Moyenne);
        // 12 Go et 16 Go : Haute ; 16 Go et 32 Go (30,9 Gio) : Ultra.
        assert_eq!(maximum(11.9, 15.8), Qualite::Haute);
        assert_eq!(maximum(15.9, 30.9), Qualite::Ultra);
        // 24 Go de carte mais 16 Go de mémoire vive : Haute (la mémoire vive bloque Ultra).
        assert_eq!(maximum(23.9, 15.8), Qualite::Haute);
        // 6 Go, ou 8 Go avec 8 Go de mémoire vive : Basse.
        assert_eq!(maximum(5.9, 31.0), Qualite::Basse);
        assert_eq!(maximum(7.9, 7.8), Qualite::Basse);
        assert_eq!(maximum(0.0, 0.0), Qualite::Basse);
    }

    #[test]
    fn identifiants_et_ordre() {
        for qualite in Qualite::TOUTES {
            assert_eq!(Qualite::depuis_identifiant(qualite.identifiant()), Some(qualite));
            assert_eq!(
                Qualite::depuis_identifiant(&qualite.identifiant().to_uppercase()),
                Some(qualite)
            );
        }
        assert_eq!(Qualite::depuis_identifiant("epic"), None);
        assert!(Qualite::Basse < Qualite::Moyenne && Qualite::Haute < Qualite::Ultra);
        // Les seuils montent avec la qualité.
        for paire in Qualite::TOUTES.windows(2) {
            assert!(paire[0].vram_min_gio() <= paire[1].vram_min_gio());
            assert!(paire[0].ram_min_gio() <= paire[1].ram_min_gio());
            assert!(paire[0].vram_affichee_go() <= paire[1].vram_affichee_go());
        }
    }

    #[test]
    fn forcage_explicite_au_dessus_de_la_machine() {
        assert_eq!(resoudre("medium", Qualite::Moyenne, false), Ok(Qualite::Moyenne));
        assert_eq!(resoudre("low", Qualite::Moyenne, false), Ok(Qualite::Basse));
        assert_eq!(
            resoudre("ultra", Qualite::Moyenne, false),
            Err(RefusQualite::AuDessus {
                maximum: Qualite::Moyenne
            })
        );
        assert_eq!(resoudre("ultra", Qualite::Moyenne, true), Ok(Qualite::Ultra));
        assert_eq!(resoudre("x", Qualite::Ultra, true), Err(RefusQualite::Inconnue));
        crate::textes::dans_la_langue(crate::textes::Langue::Francais, || {
            assert!(RefusQualite::AuDessus { maximum: Qualite::Moyenne }
                .message("ultra")
                .contains("Moyenne"));
            assert!(RefusQualite::Inconnue.message("x").contains('x'));
        });
    }

    #[test]
    fn changements_valides_pour_l_edition() {
        // Chaque valeur posée est acceptée par le schéma des variables (sans mode avancé), et jamais une variable
        // de code tiers, tenue par JLVI ou à risque. La limite d'images et la génération ne sont jamais touchées.
        for qualite in Qualite::TOUTES {
            for (nom, valeur) in qualite.variables() {
                let variable = crate::edition::variable_connue(nom).expect("variable connue");
                assert!(!variable.avance && !variable.code_tiers && !variable.tenue && variable.risque.is_none());
                if let Some(valeur) = valeur {
                    crate::edition::valider_variable(nom, valeur, false)
                        .unwrap_or_else(|e| panic!("{nom}={valeur} refusée : {}", e.message));
                }
                assert!(!matches!(nom, "LARP_FRAME_RATE" | "LARP_FRAME_GENERATION"));
            }
            assert_eq!(qualite.changements().len(), 3);
        }
        assert!(Qualite::Ultra
            .changements()
            .iter()
            .any(|c| c.cle == "variables.LARP_RESOLUTION" && c.saisie.is_none()));
    }

    #[test]
    fn proposition_d_une_machine() {
        crate::textes::dans_la_langue(crate::textes::Langue::Francais, || {
            let cartes = vec![
                Carte::nouvelle("Intel(R) UHD Graphics", 0x8086, 128, None, false),
                Carte::nouvelle("NVIDIA GeForce RTX 4060 Laptop GPU", 0x10de, 8188, Some("581.57"), true),
            ];
            let proposition = proposer(&machine(cartes, Some(16_069)));
            assert_eq!(proposition.proposee, Some(Qualite::Moyenne));
            assert_eq!(proposition.identifiant, Some("medium"));
            assert_eq!(proposition.carte.as_deref(), Some("NVIDIA GeForce RTX 4060 Laptop GPU"));
            assert!(proposition.explication.contains("Moyenne"), "{}", proposition.explication);
            assert!(proposition.explication.contains("Haute"), "{}", proposition.explication);
            let permises: Vec<bool> = proposition.qualites.iter().map(|q| q.permise).collect();
            assert_eq!(permises, [true, true, false, false]);
            assert_eq!(proposition.qualites.iter().filter(|q| q.proposee).count(), 1);
            assert!(proposition.qualites[3].reglages[0].contains("LARP_RESOLUTION"));

            // Mémoire vive illisible : aucune proposition, seule Basse est permise sans forçage.
            let inconnue = proposer(&machine(Vec::new(), None));
            assert_eq!(inconnue.proposee, None);
            assert!(!inconnue.explication.is_empty());
            let permises: Vec<bool> = inconnue.qualites.iter().map(|q| q.permise).collect();
            assert_eq!(permises, [true, false, false, false]);
        });
    }
}
