//! Configuration recommandée pour une machine, et premier lancement (jalon 214).
//!
//! Les règles sont des **données** : `jlvi-core\textes\recommandations.json`, intégré au binaire à la compilation
//! ([`regles`]). Pour une [`Machine`], [`recommander`] choisit d'abord la carte graphique (la carte dédiée qui a le
//! plus de mémoire vidéo, sinon celle du processeur), puis essaie dans l'ordre les cas de chaque décision (console et
//! budget de flux, définition, mise à l'échelle, échelle, génération d'images, préréglage, textures, cœurs E, limite
//! d'images) et garde le premier dont les conditions valent ; enfin il relève les avertissements et les notes dont
//! les conditions valent. Chaque décision a sa raison en français (`recommandation.raison.*` de `textes\fr.json`).
//! Une condition sur une valeur inconnue ne vaut pas : le dernier cas de chaque décision, sans condition, est le plus
//! prudent. Tout est pur : rien n'est lu ni écrit.
//!
//! Premier lancement ([`proposer`], puis [`ecrire_proposition`]) : la configuration recommandée devient un
//! [`Config`] (`jlvi.json`) dont la racine est le dossier du fichier, avec le dossier du jeu trouvé, le préréglage et
//! les réglages de la couche ([`Config::reglages`]). Elle n'est écrite qu'à la demande, de façon atomique, et un
//! `jlvi.json` existant n'est jamais remplacé sans `remplacer`. `jlvi-launcher.exe configurer` et la fenêtre passent
//! par ces deux fonctions.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::chemins::{self, GenreProtege, ListeProtegee};
use crate::config::{self, Config, Erreur, est_nom_de_reglage, est_valeur_de_reglage};
use crate::environnement::variables_dans_l_ordre;
use crate::machine::{self, Carte, FabricantCarte, Gamme, Machine};
use crate::reglages::Prereglage;
use crate::textes::{self, texte, texte_avec};

/// Règles embarquées à la compilation.
const REGLES_JSON: &str = include_str!("../textes/recommandations.json");

/// Version du format des règles.
pub const FORMAT_REGLES: u32 = 1;

/// Nom de la décision du choix de la carte, faite avant les règles.
pub const DECISION_CARTE: &str = "carte";

/// Nom donné aux refus des chemins d'une proposition, faute de profil (le paramètre `{profil}` de certains refus).
const CONFIGURATION: &str = "jlvi.json";

/// Réglages qu'une règle ne peut jamais poser (S5, S6) : les mêmes que ceux refusés dans `jlvi.json`, et toute
/// variable à risque ([`crate::edition::a_risque`] : `LARP_WEATHER_FIX`, retiré par MiniXS après des pertes de la
/// carte graphique), quelle que soit sa valeur.
fn reglage_permis(nom: &str, valeur: &str) -> bool {
    // Racine fictive complète sur ce système, seulement pour la validation.
    let mut essai = Config::nouvelle(if cfg!(windows) { r"X:\JLVI" } else { "/x/JLVI" });
    essai.reglages = vec![(nom.to_owned(), valeur.to_owned())];
    est_nom_de_reglage(nom)
        && est_valeur_de_reglage(valeur)
        && !crate::edition::a_risque(nom)
        && essai.valider(Path::new("jlvi.json")).is_ok()
}

// ---------------------------------------------------------------------------------------------------------------
// Règles en données
// ---------------------------------------------------------------------------------------------------------------

/// Les règles de `recommandations.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regles {
    pub format: u32,
    /// D'où viennent les règles (texte libre, pour le lecteur).
    pub source: String,
    /// Mode d'emploi du fichier (texte libre, pour le lecteur).
    #[serde(default)]
    pub lisez_moi: Vec<String>,
    /// Décisions, dans l'ordre d'évaluation.
    pub decisions: Vec<RegleDecision>,
    pub avertissements: Vec<RegleTexte>,
    pub notes: Vec<RegleTexte>,
}

/// Une décision et ses cas, essayés dans l'ordre.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegleDecision {
    pub decision: String,
    pub cas: Vec<Cas>,
}

/// Un cas : ses conditions, ce qu'il pose, et sa raison.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cas {
    #[serde(default)]
    pub si: Condition,
    /// Variables `LARP_…` et options `--…` posées, dans l'ordre du fichier.
    #[serde(default, deserialize_with = "variables_dans_l_ordre")]
    pub reglages: Vec<(String, String)>,
    /// Identifiant d'un préréglage de l'annexe A (`net`, `sans-generation`…).
    #[serde(default)]
    pub prereglage: Option<String>,
    /// Clé du texte de la raison dans `textes\fr.json`.
    pub raison: String,
    /// D'où vient le cas (texte libre, pour le lecteur).
    #[serde(default)]
    pub source: Option<String>,
}

/// Un avertissement ou une note, et ses conditions.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegleTexte {
    #[serde(default)]
    pub si: Condition,
    /// Clé du texte dans `textes\fr.json`.
    pub texte: String,
}

/// Conditions d'un cas, toutes nécessaires ; une condition absente vaut toujours. Voir `lisez_moi` dans
/// `recommandations.json`. `_min` : au moins ; `_sous` : strictement moins.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub fabricants: Option<Vec<String>>,
    pub gammes: Option<Vec<String>>,
    pub integree: Option<bool>,
    pub aucune_carte: Option<bool>,
    pub carte_windows_differente: Option<bool>,
    pub vram_mo_min: Option<u64>,
    pub vram_mo_sous: Option<u64>,
    pub ram_mo_min: Option<u64>,
    pub ram_mo_sous: Option<u64>,
    pub processeurs_min: Option<u32>,
    pub processeurs_sous: Option<u32>,
    pub processeurs_e_min: Option<u32>,
    pub coeurs_e_min: Option<u32>,
    pub coeurs_connus: Option<bool>,
    pub avx2: Option<bool>,
    pub sse4a: Option<bool>,
    pub frequence_connue: Option<bool>,
    pub frequence_hz_min: Option<u32>,
    pub frequence_hz_sous: Option<u32>,
    pub frequence_multiple_de: Option<u32>,
    pub hauteur_ecran_min: Option<u32>,
    pub place_libre_mo_sous: Option<u64>,
    pub jeu_trouve: Option<bool>,
    /// Réglages déjà décidés par les décisions précédentes, à valeur égale.
    pub reglages: Option<BTreeMap<String, String>>,
    /// Réglage qu'aucune décision précédente n'a posé.
    pub sans_reglage: Option<String>,
}

/// Les règles embarquées. Le test `regles_embarquees_valides` garantit qu'elles se lisent et sont complètes.
pub fn regles() -> &'static Regles {
    static REGLES: OnceLock<Regles> = OnceLock::new();
    REGLES.get_or_init(|| {
        regles_depuis_texte(REGLES_JSON)
            .expect("jlvi-core : textes\\recommandations.json illisible (voir son lisez_moi)")
    })
}

/// Lit et contrôle des règles. L'erreur est un message technique, pour les tests et le relecteur des règles.
pub fn regles_depuis_texte(texte: &str) -> Result<Regles, String> {
    let regles: Regles = serde_json::from_str(texte).map_err(|e| e.to_string())?;
    regles.controler()?;
    Ok(regles)
}

impl Regles {
    /// Contrôle tout ce que serde ne voit pas : format, textes présents dans `fr.json`, réglages permis, préréglages
    /// et gammes connus, un dernier cas sans condition pour chaque décision, décisions uniques.
    pub fn controler(&self) -> Result<(), String> {
        if self.format != FORMAT_REGLES {
            return Err(format!("format {} au lieu de {FORMAT_REGLES}", self.format));
        }
        let cle_connue = |cle: &str| {
            if textes::existe(cle) {
                Ok(())
            } else {
                Err(format!("texte absent de fr.json : {cle}"))
            }
        };
        let mut vues = vec![DECISION_CARTE];
        for decision in &self.decisions {
            let nom = decision.decision.as_str();
            if vues.contains(&nom) {
                return Err(format!("décision en double : {nom}"));
            }
            vues.push(nom);
            cle_connue(&format!("recommandation.decision.{nom}"))?;
            match decision.cas.last() {
                Some(dernier) if dernier.si == Condition::default() => {}
                _ => return Err(format!("{nom} : le dernier cas doit être sans condition")),
            }
            for cas in &decision.cas {
                cle_connue(&cas.raison)?;
                cas.si.controler()?;
                for (reglage, valeur) in &cas.reglages {
                    if !reglage_permis(reglage, valeur) {
                        return Err(format!("{nom} : réglage refusé {reglage}={valeur}"));
                    }
                }
                if let Some(p) = &cas.prereglage
                    && Prereglage::depuis_identifiant(p).is_none()
                {
                    return Err(format!("{nom} : préréglage inconnu {p}"));
                }
            }
        }
        for regle in self.avertissements.iter().chain(&self.notes) {
            cle_connue(&regle.texte)?;
            regle.si.controler()?;
        }
        Ok(())
    }
}

impl Condition {
    fn controler(&self) -> Result<(), String> {
        for gamme in self.gammes.iter().flatten() {
            if !Gamme::TOUTES.iter().any(|g| g.identifiant() == gamme) {
                return Err(format!("gamme inconnue : {gamme}"));
            }
        }
        for fabricant in self.fabricants.iter().flatten() {
            let connus = [
                FabricantCarte::Nvidia,
                FabricantCarte::Amd,
                FabricantCarte::Intel,
                FabricantCarte::Autre,
            ];
            if !connus.iter().any(|f| f.identifiant() == fabricant) {
                return Err(format!("fabricant inconnu : {fabricant}"));
            }
        }
        if self.frequence_multiple_de.is_some_and(|m| m < 2) {
            return Err("frequence_multiple_de doit valoir 2 ou plus".to_owned());
        }
        for nom in self.reglages.iter().flat_map(BTreeMap::keys).chain(&self.sans_reglage) {
            if !est_nom_de_reglage(nom) {
                return Err(format!("réglage mal nommé : {nom}"));
            }
        }
        Ok(())
    }

    /// La condition vaut pour ces faits et ces réglages déjà décidés.
    fn vaut(&self, faits: &Faits<'_>, decides: &[(String, String)]) -> bool {
        fn min<T: PartialOrd + Copy>(seuil: Option<T>, fait: Option<T>) -> bool {
            seuil.is_none_or(|s| fait.is_some_and(|f| f >= s))
        }
        fn sous<T: PartialOrd + Copy>(seuil: Option<T>, fait: Option<T>) -> bool {
            seuil.is_none_or(|s| fait.is_some_and(|f| f < s))
        }
        fn egal(attendu: Option<bool>, fait: Option<bool>) -> bool {
            attendu.is_none_or(|a| fait == Some(a))
        }
        let dans = |liste: &Option<Vec<String>>, fait: Option<&str>| {
            liste
                .as_ref()
                .is_none_or(|l| fait.is_some_and(|f| l.iter().any(|x| x == f)))
        };
        let decide = |nom: &str| decides.iter().rev().find(|(n, _)| n == nom).map(|(_, v)| v.as_str());
        let multiple = self.frequence_multiple_de.is_none_or(|m| {
            faits.frequence_hz.is_some_and(|f| {
                let reste = f % m;
                reste <= 1 || m - reste <= 1
            })
        });
        dans(&self.fabricants, faits.carte.map(|c| c.fabricant.identifiant()))
            && dans(&self.gammes, faits.carte.map(|c| c.gamme.identifiant()))
            && egal(self.integree, faits.carte.map(|c| c.integree))
            && egal(self.aucune_carte, Some(faits.carte.is_none()))
            && egal(self.carte_windows_differente, Some(faits.carte_windows_differente))
            && min(self.vram_mo_min, faits.vram_mo())
            && sous(self.vram_mo_sous, faits.vram_mo())
            && min(self.ram_mo_min, faits.machine.memoire_vive_mo)
            && sous(self.ram_mo_sous, faits.machine.memoire_vive_mo)
            && min(self.processeurs_min, faits.machine.processeur.processeurs_logiques)
            && sous(self.processeurs_sous, faits.machine.processeur.processeurs_logiques)
            && min(self.processeurs_e_min, faits.machine.processeur.processeurs_e)
            && min(self.coeurs_e_min, faits.machine.processeur.coeurs_e)
            && egal(self.coeurs_connus, Some(faits.machine.processeur.coeurs_e.is_some()))
            && egal(self.avx2, faits.machine.processeur.avx2)
            && egal(self.sse4a, faits.machine.processeur.sse4a)
            && egal(self.frequence_connue, Some(faits.frequence_hz.is_some()))
            && min(self.frequence_hz_min, faits.frequence_hz)
            && sous(self.frequence_hz_sous, faits.frequence_hz)
            && multiple
            && min(self.hauteur_ecran_min, faits.hauteur_ecran)
            && sous(self.place_libre_mo_sous, faits.place_libre_mo)
            && egal(self.jeu_trouve, Some(!faits.machine.jeux.is_empty()))
            && self
                .reglages
                .as_ref()
                .is_none_or(|voulus| voulus.iter().all(|(nom, valeur)| decide(nom) == Some(valeur.as_str())))
            && self.sans_reglage.as_deref().is_none_or(|nom| decide(nom).is_none())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Recommandation
// ---------------------------------------------------------------------------------------------------------------

/// Une raison, un avertissement ou une note : sa clé dans `fr.json` et son texte français, paramètres remplacés.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Raison {
    pub cle: String,
    pub texte: String,
}

/// Une décision prise pour cette machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decision {
    /// Nom de la décision (`carte`, `console`, `upscaler`…).
    pub decision: String,
    /// Réglages posés, dans l'ordre : `(variable LARP_… ou option --…, valeur)`. Vide : rien n'est posé, la couche
    /// garde son choix.
    pub reglages: Vec<(String, String)>,
    pub prereglage: Option<Prereglage>,
    pub raison: Raison,
}

/// Une décision prête à afficher ([`Recommandation::decisions_affichees`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DecisionAffichee {
    pub libelle: String,
    pub valeur: String,
    pub raison: String,
    /// La valeur est faite de réglages de la couche (`LARP_…=…`, `--…`), à montrer comme du texte technique.
    pub reglage: bool,
}

/// La configuration recommandée pour une machine, avec ses raisons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recommandation {
    /// Rang de la carte choisie dans `Machine::cartes`.
    pub carte: Option<usize>,
    /// Nom de la carte choisie.
    pub nom_carte: Option<String>,
    pub prereglage: Prereglage,
    /// Décisions, dans l'ordre : la carte, puis celles des règles.
    pub decisions: Vec<Decision>,
    pub avertissements: Vec<Raison>,
    pub notes: Vec<Raison>,
    /// Premier dossier du jeu trouvé.
    pub dossier_du_jeu: Option<String>,
}

impl Recommandation {
    /// Tous les réglages de la couche, dans l'ordre des décisions.
    pub fn reglages(&self) -> Vec<(String, String)> {
        self.decisions.iter().flat_map(|d| d.reglages.iter().cloned()).collect()
    }

    /// Valeur recommandée d'un réglage (`LARP_UPSCALER`, `--console`…), s'il est posé.
    pub fn valeur(&self, reglage: &str) -> Option<&str> {
        self.decisions
            .iter()
            .flat_map(|d| &d.reglages)
            .rev()
            .find(|(nom, _)| nom == reglage)
            .map(|(_, valeur)| valeur.as_str())
    }

    /// La décision de ce nom.
    pub fn decision(&self, nom: &str) -> Option<&Decision> {
        self.decisions.iter().find(|d| d.decision == nom)
    }

    /// Clés des avertissements, pour les tests et la fenêtre.
    pub fn cles_avertissements(&self) -> Vec<&str> {
        self.avertissements.iter().map(|a| a.cle.as_str()).collect()
    }

    /// Clés des notes.
    pub fn cles_notes(&self) -> Vec<&str> {
        self.notes.iter().map(|n| n.cle.as_str()).collect()
    }

    /// Chaque décision mise en forme pour l'affichage, dans l'ordre : son libellé (« Génération d'images »), sa valeur
    /// (« LARP_FRAME_GENERATION=2x, LARP_FRAME_GENERATOR=dlss », le nom de la carte ou du préréglage, ou « rien
    /// n'est posé… ») et sa raison.
    pub fn decisions_affichees(&self) -> Vec<DecisionAffichee> {
        self.decisions
            .iter()
            .map(|decision| {
                let valeur = if decision.decision == DECISION_CARTE {
                    self.nom_carte.clone().unwrap_or_else(|| texte("commun.aucune"))
                } else if let Some(prereglage) = decision.prereglage {
                    prereglage.nom()
                } else if decision.reglages.is_empty() {
                    texte("recommandation.laisse")
                } else {
                    decision
                        .reglages
                        .iter()
                        .map(|(nom, valeur)| texte_reglage(nom, valeur))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                DecisionAffichee {
                    libelle: texte(&format!("recommandation.decision.{}", decision.decision)),
                    valeur,
                    raison: decision.raison.texte.clone(),
                    reglage: !decision.reglages.is_empty(),
                }
            })
            .collect()
    }

    /// La ligne des réglages de la couche : « Réglages de la couche : --console series-s, LARP_UPSCALER=dlss… ».
    pub fn texte_reglages(&self) -> String {
        let reglages = self.reglages();
        if reglages.is_empty() {
            texte("recommandation.aucun_reglage")
        } else {
            let liste: Vec<String> = reglages.iter().map(|(n, v)| texte_reglage(n, v)).collect();
            texte_avec("recommandation.reglages", &[("liste", &liste.join(", "))])
        }
    }

    /// Lignes en français : chaque décision avec sa valeur et sa raison, les réglages de la couche, puis les
    /// avertissements et les notes, chacun précédé de son titre. Les lignes de détail commencent par deux espaces.
    pub fn lignes(&self) -> Vec<String> {
        let mut lignes = vec![texte("recommandation.decisions")];
        for decision in self.decisions_affichees() {
            lignes.push(format!(
                "  {}",
                texte_avec(
                    "recommandation.ligne",
                    &[
                        ("libelle", &decision.libelle),
                        ("valeur", &decision.valeur),
                        ("raison", &decision.raison),
                    ],
                )
            ));
        }
        lignes.push(self.texte_reglages());
        for (titre, liste) in [
            ("recommandation.avertissements", &self.avertissements),
            ("recommandation.notes", &self.notes),
        ] {
            if !liste.is_empty() {
                lignes.push(texte(titre));
                lignes.extend(liste.iter().map(|r| format!("  {}", r.texte)));
            }
        }
        lignes
    }
}

/// `LARP_UPSCALER=dlss`, ou `--console series-s`.
fn texte_reglage(nom: &str, valeur: &str) -> String {
    if nom.starts_with("--") {
        format!("{nom} {valeur}")
    } else {
        format!("{nom}={valeur}")
    }
}

/// Ce que les règles regardent.
struct Faits<'a> {
    machine: &'a Machine,
    carte: Option<&'a Carte>,
    carte_windows_differente: bool,
    frequence_hz: Option<u32>,
    hauteur_ecran: Option<u32>,
    place_libre_mo: Option<u64>,
    disque_racine: Option<String>,
}

impl Faits<'_> {
    fn vram_mo(&self) -> Option<u64> {
        self.carte.map(|c| c.memoire_dediee_mo)
    }

    /// Paramètres donnés à chaque texte ; un texte ne prend que les siens.
    fn parametres(&self) -> Vec<(&'static str, String)> {
        let inconnu = texte("commun.inconnu");
        let nombre = |n: Option<u32>| n.map_or_else(|| inconnu.clone(), |n| n.to_string());
        let p = &self.machine.processeur;
        let ecran = self.machine.ecran_principal();
        vec![
            ("carte", self.carte.map_or_else(|| inconnu.clone(), |c| c.nom.clone())),
            ("vram_go", self.vram_mo().map_or_else(|| inconnu.clone(), machine::go)),
            (
                "total_go",
                self.machine
                    .memoire_vive_mo
                    .map_or_else(|| inconnu.clone(), machine::go),
            ),
            ("processeurs", nombre(p.processeurs_logiques)),
            ("processeurs_e", nombre(p.processeurs_e)),
            ("coeurs_e", nombre(p.coeurs_e)),
            ("frequence", nombre(self.frequence_hz)),
            (
                "taille_sortie",
                ecran.map_or_else(|| inconnu.clone(), |e| format!("{}x{}", e.largeur, e.hauteur)),
            ),
            ("disque", self.disque_racine.clone().unwrap_or_else(|| inconnu.clone())),
            (
                "libre_go",
                self.place_libre_mo.map_or_else(|| inconnu.clone(), machine::go),
            ),
        ]
    }
}

/// Choix de la carte : la carte dédiée qui a le plus de mémoire vidéo (à égalité, celle que Windows donne aux
/// jeux), sinon celle du processeur. Rend son rang et la clé de la raison.
pub fn choisir_carte(cartes: &[Carte]) -> Option<(usize, &'static str)> {
    let dediees: Vec<usize> = (0..cartes.len()).filter(|&i| !cartes[i].integree).collect();
    let (candidates, cle) = if dediees.is_empty() {
        (
            (0..cartes.len()).collect(),
            "recommandation.raison.carte_integree_seule",
        )
    } else if dediees.len() < cartes.len() {
        (dediees, "recommandation.raison.carte_dediee")
    } else if dediees.len() > 1 {
        (dediees, "recommandation.raison.carte_plus_de_memoire")
    } else {
        (dediees, "recommandation.raison.carte_seule")
    };
    candidates
        .into_iter()
        .max_by_key(|&i| {
            (
                cartes[i].memoire_dediee_mo,
                cartes[i].donnee_aux_jeux,
                std::cmp::Reverse(i),
            )
        })
        .map(|i| (i, cle))
}

/// La configuration recommandée pour `machine`, d'après les règles embarquées. `racine` est la racine de JLVI prévue,
/// dont le disque sert à l'avertissement de place libre.
pub fn recommander(machine: &Machine, racine: Option<&Path>) -> Recommandation {
    recommander_avec(regles(), machine, racine)
}

/// La configuration recommandée pour `machine`, d'après ces règles.
pub fn recommander_avec(regles: &Regles, machine: &Machine, racine: Option<&Path>) -> Recommandation {
    let cartes = machine.cartes.as_deref().unwrap_or_default();
    let choix = choisir_carte(cartes);
    let carte = choix.map(|(rang, _)| &cartes[rang]);
    let ecran = machine.ecran_principal();
    let disque = racine.and_then(|r| machine.disque_de(r));
    let faits = Faits {
        machine,
        carte,
        carte_windows_differente: carte
            .is_some_and(|choisie| !choisie.donnee_aux_jeux && cartes.iter().any(|c| c.donnee_aux_jeux)),
        frequence_hz: ecran.and_then(|e| e.frequence_hz),
        hauteur_ecran: ecran.map(|e| e.hauteur),
        place_libre_mo: disque.map(|d| d.libre_mo),
        disque_racine: disque.map(|d| d.racine.clone()),
    };
    let parametres = faits.parametres();
    let raison = |cle: &str| {
        let liste: Vec<(&str, &str)> = parametres.iter().map(|(n, v)| (*n, v.as_str())).collect();
        Raison {
            cle: cle.to_owned(),
            texte: texte_avec(cle, &liste),
        }
    };

    let mut decisions = vec![Decision {
        decision: DECISION_CARTE.to_owned(),
        reglages: Vec::new(),
        prereglage: None,
        raison: raison(choix.map_or("recommandation.raison.aucune_carte", |(_, cle)| cle)),
    }];
    let mut decides: Vec<(String, String)> = Vec::new();
    let mut prereglage = Prereglage::Personnalise;
    for regle in &regles.decisions {
        let Some(cas) = regle.cas.iter().find(|cas| cas.si.vaut(&faits, &decides)) else {
            continue;
        };
        decides.extend(cas.reglages.iter().cloned());
        let choisi = cas.prereglage.as_deref().and_then(Prereglage::depuis_identifiant);
        if let Some(p) = choisi {
            prereglage = p;
        }
        decisions.push(Decision {
            decision: regle.decision.clone(),
            reglages: cas.reglages.clone(),
            prereglage: choisi,
            raison: raison(&cas.raison),
        });
    }
    let relever = |liste: &[RegleTexte]| -> Vec<Raison> {
        liste
            .iter()
            .filter(|r| r.si.vaut(&faits, &decides))
            .map(|r| raison(&r.texte))
            .collect()
    };
    Recommandation {
        carte: choix.map(|(rang, _)| rang),
        nom_carte: carte.map(|c| c.nom.clone()),
        prereglage,
        decisions,
        avertissements: relever(&regles.avertissements),
        notes: relever(&regles.notes),
        dossier_du_jeu: machine.jeux.first().map(|j| j.dossier.clone()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Premier lancement
// ---------------------------------------------------------------------------------------------------------------

/// Ce que le premier lancement propose, avant d'écrire quoi que ce soit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposition {
    /// Le `jlvi.json` à écrire.
    pub fichier: PathBuf,
    /// `fichier` existe déjà : il ne sera remplacé qu'à la demande.
    pub existe: bool,
    pub machine: Machine,
    pub recommandation: Recommandation,
    /// Les réglages à écrire : racine = dossier de `fichier`, dossier du jeu, préréglage et réglages recommandés.
    pub config: Config,
}

/// Ce que [`ecrire_proposition`] a fait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ecriture {
    /// `jlvi.json` n'existait pas : il est créé.
    Creee,
    /// `jlvi.json` existait et a été remplacé, comme demandé.
    Remplacee,
}

/// Prépare la configuration recommandée pour `machine`, à écrire dans `fichier` (un chemin absolu), avec pour racine
/// le dossier de `fichier`. Rien n'est écrit ; seule l'existence de `fichier` est lue. Erreur si la racine est
/// refusée ([`proposer_avec_racine`]).
pub fn proposer(fichier: &Path, machine: Machine) -> Result<Proposition, Erreur> {
    let racine = fichier.parent().map(Path::to_path_buf).unwrap_or_default();
    proposer_avec_racine(fichier, &racine, machine)
}

/// Comme [`proposer`], avec une autre racine que le dossier de `fichier` (`jlvi.json` reste à sa place, son champ
/// `racine` dit où vont les données). La racine est refusée (`refus.racine`) si [`Config::valider`] la refuse, ou si
/// elle est un dossier du jeu ou d'un paquet trouvé, ou se trouve dedans : JLVI n'y écrit jamais.
pub fn proposer_avec_racine(fichier: &Path, racine: &Path, machine: Machine) -> Result<Proposition, Erreur> {
    let texte_racine = racine.display().to_string();
    let dedans = |dossier: &str| {
        matches!(
            config::relation(&texte_racine, dossier),
            Some(config::Relation::Egal | config::Relation::Dedans)
        )
    };
    let refus = if machine.jeux.iter().any(|jeu| dedans(&jeu.dossier)) {
        Some("raison.dans_dossier_jeu")
    } else if machine.paquets.iter().any(|paquet| dedans(&paquet.dossier)) {
        Some("raison.dans_dossier_paquet")
    } else {
        None
    };
    if let Some(cle) = refus {
        return Err(Erreur::nouvelle("refus.racine")
            .avec("dossier", texte_racine)
            .avec_raison("raison", Erreur::nouvelle(cle)));
    }
    let racine = racine.to_path_buf();
    let recommandation = recommander(&machine, Some(&racine));
    let mut config = Config::nouvelle(racine);
    config.dossier_du_jeu = recommandation
        .dossier_du_jeu
        .as_deref()
        .map(PathBuf::from)
        .filter(|jeu| config::est_chemin_absolu(&jeu.to_string_lossy()));
    config.prereglage = Some(recommandation.prereglage);
    config.reglages = recommandation.reglages();
    config.valider(fichier)?;
    Ok(Proposition {
        fichier: fichier.to_path_buf(),
        existe: fs::symlink_metadata(fichier).is_ok(),
        machine,
        recommandation,
        config,
    })
}

/// Dossiers protégés pour les écritures d'une proposition, faute de profil : ceux des autres lanceurs, les dossiers du
/// jeu et les paquets trouvés, le dossier du jeu retenu, et les dossiers protégés de la configuration.
pub fn dossiers_proteges(proposition: &Proposition) -> ListeProtegee {
    let mut liste = ListeProtegee::avec_autres_lanceurs();
    for jeu in &proposition.machine.jeux {
        liste.ajouter(GenreProtege::Jeu, &jeu.dossier);
    }
    if let Some(jeu) = &proposition.config.dossier_du_jeu {
        liste.ajouter(GenreProtege::Jeu, jeu);
    }
    for paquet in &proposition.machine.paquets {
        liste.ajouter(GenreProtege::Paquet, &paquet.dossier);
    }
    for protege in &proposition.config.dossiers_proteges {
        liste.ajouter(GenreProtege::Sauvegardes, protege);
    }
    liste
}

/// Vérifie, avant toute écriture (règles S1 et S7), d'après les chemins finals : la racine de la proposition et ses
/// `sous_dossiers` où le lanceur écrira, puis le dossier de `jlvi.json`, contre [`dossiers_proteges`]
/// ([`ListeProtegee::verifier_racine`] pour les deux). Rien n'est créé ni écrit.
pub fn verifier_ecritures(proposition: &Proposition, sous_dossiers: &[&str]) -> Result<(), chemins::Refus> {
    let liste = dossiers_proteges(proposition);
    liste.verifier_racine(CONFIGURATION, &proposition.config.racine, sous_dossiers)?;
    if let Some(dossier) = proposition.fichier.parent().filter(|d| !d.as_os_str().is_empty()) {
        // Le dossier de jlvi.json peut contenir un dossier protégé (seul ce fichier y est écrit), mais n'être ni l'un
        // d'eux ni dedans : la même règle que la racine.
        liste.verifier_racine(CONFIGURATION, dossier, &[])?;
    }
    Ok(())
}

/// Écrit la configuration proposée, de façon atomique. Sans `remplacer`, un `jlvi.json` existant n'est jamais
/// remplacé, même s'il apparaît après [`proposer`] : refus `refus.config_existe`, et rien n'est écrit.
pub fn ecrire_proposition(proposition: &Proposition, remplacer: bool) -> Result<Ecriture, Erreur> {
    let fichier = &proposition.fichier;
    if remplacer {
        let existait = fs::symlink_metadata(fichier).is_ok();
        proposition.config.ecrire(fichier)?;
        return Ok(if existait { Ecriture::Remplacee } else { Ecriture::Creee });
    }
    if proposition.config.ecrire_nouveau(fichier)? {
        Ok(Ecriture::Creee)
    } else {
        Err(Erreur::nouvelle("refus.config_existe").avec("fichier", fichier.display().to_string()))
    }
}

#[cfg(test)]
mod tests;
