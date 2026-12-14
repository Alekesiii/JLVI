//! Relevé de la machine pour que JLVI se règle seul (jalon 214), en lecture seule, sans réseau ni administrateur.
//!
//! [`Machine`] décrit ce que la configuration automatique ([`crate::recommandation`]) doit savoir de ce PC :
//! - le processeur : modèle, cœurs physiques et processeurs logiques, cœurs P et E d'après la classe d'efficacité que
//!   Windows donne à chaque cœur (jamais d'après leurs numéros), AVX2 et SSE4a ;
//! - toutes les cartes graphiques : fabricant, nom, gamme ([`Gamme`]), mémoire vidéo dédiée, pilote, carte du
//!   processeur (intégrée) ou dédiée, et celle que Windows donne aux jeux ;
//! - la mémoire vive, les écrans (définition, fréquence, écran principal), la version de Windows, la place libre de
//!   chaque disque fixe ;
//! - les dossiers du jeu et les paquets de couche trouvés dans les emplacements usuels ([`recherche`]).
//!
//! Le relevé ([`relever`]) passe par une fine couche Windows : cartes (DXGI), mémoire, disques et version de Windows
//! viennent de [`crate::diagnostic`] ; les cœurs de `GetLogicalProcessorInformationEx` ; les écrans de
//! `EnumDisplayDevicesW` et `EnumDisplaySettingsW` ; le modèle, AVX2 et SSE4a de l'instruction CPUID. Le reste (comptes
//! des cœurs, carte intégrée, gamme, lecture de la réponse de Windows, affichage) est pur et testé sur des machines
//! inventées. Une valeur illisible vaut `None` (« inconnu ») : rien ne panique, et rien n'est jamais écrit
//! (test `aucune_api_d_ecriture_dans_ce_fichier`).
//!
//! `Machine` se sérialise : `jlvi-launcher.exe machine --json` et la fenêtre la reçoivent telle quelle
//! ([`Machine::vers_json`]).

pub mod recherche;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::diagnostic::{self, Ligne};
use crate::textes::{texte, texte_avec};

/// Octets par Mo (2^20, comme le Gestionnaire des tâches).
const OCTETS_PAR_MO: u64 = 1 << 20;

/// Identifiants PCI des fabricants de cartes graphiques.
const PCI_NVIDIA: u32 = 0x10de;
const PCI_AMD: u32 = 0x1002;
const PCI_INTEL: u32 = 0x8086;

/// Sous cette mémoire dédiée, une carte Intel est celle du processeur : les Arc dédiées ont 4 Go et plus, les cartes
/// des processeurs (Iris Xe, UHD, Arc des Core Ultra) 128 à 512 Mo.
const INTEGREE_INTEL_MO: u64 = 2048;

/// Sous cette mémoire dédiée, une carte AMD sans « RX », « Pro » ni « W » numéroté dans son nom est celle du processeur
/// (« AMD Radeon(TM) Graphics », « Radeon 780M ») ; le BIOS lui réserve 512 Mo à 4 Go.
const INTEGREE_AMD_MO: u64 = 4096;

// ---------------------------------------------------------------------------------------------------------------
// Description de la machine
// ---------------------------------------------------------------------------------------------------------------

/// Fabricant d'un processeur, d'après CPUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabricantProcesseur {
    Intel,
    Amd,
    Autre,
}

/// Le processeur. Chaque champ vaut `None` quand il ne se lit pas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Processeur {
    /// Modèle donné par le processeur lui-même, par exemple « AMD Ryzen 7 7800X3D 8-Core Processor ».
    pub modele: Option<String>,
    pub fabricant: Option<FabricantProcesseur>,
    /// Cœurs physiques.
    pub coeurs: Option<u32>,
    /// Processeurs logiques (deux par cœur avec l'hyperthreading).
    pub processeurs_logiques: Option<u32>,
    /// Cœurs de la classe d'efficacité la plus haute (tous les cœurs, sur un processeur sans cœurs E).
    pub coeurs_p: Option<u32>,
    /// Cœurs d'une classe d'efficacité plus basse que la plus haute : 0 sur un processeur aux cœurs tous pareils.
    pub coeurs_e: Option<u32>,
    /// Processeurs logiques des cœurs E.
    pub processeurs_e: Option<u32>,
    pub avx2: Option<bool>,
    /// SSE4a (processeurs AMD) : `insertq` et `extrq`, que le processeur de la console a.
    pub sse4a: Option<bool>,
}

/// Fabricant d'une carte graphique, d'après son identifiant PCI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabricantCarte {
    Nvidia,
    Amd,
    Intel,
    Autre,
}

impl FabricantCarte {
    /// Fabricant d'un identifiant PCI.
    pub fn depuis_pci(identifiant: u32) -> Self {
        match identifiant {
            PCI_NVIDIA => FabricantCarte::Nvidia,
            PCI_AMD => FabricantCarte::Amd,
            PCI_INTEL => FabricantCarte::Intel,
            _ => FabricantCarte::Autre,
        }
    }

    /// Identifiant des règles de recommandation : `nvidia`, `amd`, `intel` ou `autre`.
    pub fn identifiant(self) -> &'static str {
        match self {
            FabricantCarte::Nvidia => "nvidia",
            FabricantCarte::Amd => "amd",
            FabricantCarte::Intel => "intel",
            FabricantCarte::Autre => "autre",
        }
    }
}

/// Gamme d'une carte graphique, lue dans son nom : elle dit ce que la carte sait faire (lancer de rayons, DLSS,
/// génération d'images) et sert aux règles de recommandation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gamme {
    Rtx20,
    Rtx30,
    Rtx40,
    Rtx50,
    /// GeForce GTX : sans lancer de rayons matériel.
    Gtx,
    NvidiaAutre,
    /// Radeon RX 5000 (RDNA 1) : sans lancer de rayons matériel.
    Rx5000,
    Rx6000,
    Rx7000,
    Rx9000,
    /// Radeon d'avant les RX 5000 (RX 580, Vega, Radeon VII).
    RadeonAncienne,
    RadeonIntegree,
    ArcA,
    ArcB,
    IntelIntegree,
    IntelAutre,
    Autre,
}

impl Gamme {
    /// Toutes les gammes.
    pub const TOUTES: [Gamme; 17] = [
        Gamme::Rtx20,
        Gamme::Rtx30,
        Gamme::Rtx40,
        Gamme::Rtx50,
        Gamme::Gtx,
        Gamme::NvidiaAutre,
        Gamme::Rx5000,
        Gamme::Rx6000,
        Gamme::Rx7000,
        Gamme::Rx9000,
        Gamme::RadeonAncienne,
        Gamme::RadeonIntegree,
        Gamme::ArcA,
        Gamme::ArcB,
        Gamme::IntelIntegree,
        Gamme::IntelAutre,
        Gamme::Autre,
    ];

    /// Identifiant des règles de recommandation (`rtx40`, `rx7000`, `arc_b`…), le même qu'en JSON.
    pub fn identifiant(self) -> &'static str {
        match self {
            Gamme::Rtx20 => "rtx20",
            Gamme::Rtx30 => "rtx30",
            Gamme::Rtx40 => "rtx40",
            Gamme::Rtx50 => "rtx50",
            Gamme::Gtx => "gtx",
            Gamme::NvidiaAutre => "nvidia_autre",
            Gamme::Rx5000 => "rx5000",
            Gamme::Rx6000 => "rx6000",
            Gamme::Rx7000 => "rx7000",
            Gamme::Rx9000 => "rx9000",
            Gamme::RadeonAncienne => "radeon_ancienne",
            Gamme::RadeonIntegree => "radeon_integree",
            Gamme::ArcA => "arc_a",
            Gamme::ArcB => "arc_b",
            Gamme::IntelIntegree => "intel_integree",
            Gamme::IntelAutre => "intel_autre",
            Gamme::Autre => "autre",
        }
    }
}

/// Une carte graphique matérielle (les cartes logicielles et virtuelles sont écartées par le relevé DXGI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Carte {
    /// Nom donné par le pilote, par exemple « AMD Radeon RX 7900 GRE ».
    pub nom: String,
    pub fabricant: FabricantCarte,
    /// Identifiant PCI du fabricant (0x10DE NVIDIA, 0x1002 AMD, 0x8086 Intel).
    pub identifiant_pci: u32,
    pub gamme: Gamme,
    /// Mémoire vidéo dédiée, en Mo.
    pub memoire_dediee_mo: u64,
    /// Version du pilote : « 581.57 » pour NVIDIA, « a.b.c.d » pour les autres.
    pub pilote: Option<String>,
    /// Carte du processeur (intégrée), et non carte dédiée.
    pub integree: bool,
    /// Carte que Windows donne aux jeux (hautes performances), ou à défaut celle qui a le plus de mémoire vidéo.
    pub donnee_aux_jeux: bool,
}

impl Carte {
    /// Carte décrite par son nom, l'identifiant PCI de son fabricant, sa mémoire dédiée et son pilote. La gamme et
    /// « intégrée » se déduisent du nom et de la mémoire.
    pub fn nouvelle(
        nom: &str,
        identifiant_pci: u32,
        memoire_dediee_mo: u64,
        pilote: Option<&str>,
        donnee_aux_jeux: bool,
    ) -> Self {
        let fabricant = FabricantCarte::depuis_pci(identifiant_pci);
        let integree = est_integree(fabricant, nom, memoire_dediee_mo);
        Self {
            nom: nom.trim().to_owned(),
            fabricant,
            identifiant_pci,
            gamme: gamme(fabricant, nom, integree),
            memoire_dediee_mo,
            pilote: pilote.map(str::to_owned),
            integree,
            donnee_aux_jeux,
        }
    }
}

/// Un écran branché au bureau, dans son mode actuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ecran {
    pub largeur: u32,
    pub hauteur: u32,
    /// `None` si Windows donne la fréquence « par défaut du matériel ».
    pub frequence_hz: Option<u32>,
    /// Écran principal de Windows.
    pub principal: bool,
}

/// Un disque fixe et sa place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disque {
    /// Lettre suivie de deux-points : « C: ».
    pub racine: String,
    /// Place libre pour l'utilisateur courant, en Mo.
    pub libre_mo: u64,
    pub total_mo: u64,
}

/// Un dossier qui contient le jeu : `MicrosoftGame.config` et l'exe du titre, côte à côte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierJeu {
    pub dossier: String,
}

/// Un paquet de couche trouvé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaquetTrouve {
    /// Dossier du paquet (le champ `paquet.dossier` d'un profil).
    pub dossier: String,
    /// Exe de la couche, relatif au paquet (`bin\larp.exe`, `jlvi.exe`…).
    pub exe: String,
    /// Famille devinée : `jlvi`, `vodka`, `larp` ou `minixs` (première ligne de `BUILD.txt`, sinon nom de l'exe).
    pub famille: String,
    /// Première ligne de `game-dir.txt` du paquet : le dossier du jeu qu'il vise.
    pub jeu: Option<String>,
}

/// Ce que JLVI sait de ce PC. Un champ `None` n'a pas pu être lu ; une liste vide est lue et vide.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    pub processeur: Processeur,
    /// Toutes les cartes graphiques matérielles.
    pub cartes: Option<Vec<Carte>>,
    /// Mémoire vive totale, en Mo.
    pub memoire_vive_mo: Option<u64>,
    /// Écrans branchés au bureau.
    pub ecrans: Option<Vec<Ecran>>,
    /// Version de Windows, par exemple « 11 24H2 (26100.2605) ».
    pub windows: Option<String>,
    /// Disques fixes.
    pub disques: Option<Vec<Disque>>,
    /// Dossiers du jeu trouvés dans les emplacements usuels.
    pub jeux: Vec<DossierJeu>,
    /// Paquets de couche trouvés dans les mêmes emplacements.
    pub paquets: Vec<PaquetTrouve>,
    /// `false` si la recherche s'est arrêtée avant la fin (trop de dossiers ou trop long).
    pub recherche_complete: bool,
}

impl Machine {
    /// L'écran principal, sinon le premier.
    pub fn ecran_principal(&self) -> Option<&Ecran> {
        let ecrans = self.ecrans.as_deref()?;
        ecrans.iter().find(|e| e.principal).or_else(|| ecrans.first())
    }

    /// Le disque qui porte `chemin` (« C:\… » → « C: »), d'après sa lettre.
    pub fn disque_de(&self, chemin: &Path) -> Option<&Disque> {
        let texte = chemin.to_string_lossy();
        let lettre = texte.get(..2).filter(|l| l.ends_with(':'))?;
        self.disques
            .as_deref()?
            .iter()
            .find(|d| d.racine.eq_ignore_ascii_case(lettre))
    }

    /// Texte JSON indenté de la machine.
    pub fn vers_json(&self) -> String {
        // Une machine n'a que des textes, des nombres et des booléens : sa mise en JSON ne peut pas échouer.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Relit une machine écrite par [`Machine::vers_json`].
    pub fn depuis_json(texte: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(texte)
    }

    /// Lignes du relevé, en français, dans l'ordre de l'écran. Une valeur absente donne « inconnu ».
    pub fn lignes(&self) -> Vec<Ligne> {
        let inconnu = texte("commun.inconnu");
        let mut lignes = vec![ligne(
            "machine.processeur.libelle",
            texte_processeur(&self.processeur, &inconnu),
        )];

        match self.cartes.as_deref() {
            None => lignes.push(ligne("machine.carte.libelle", None)),
            Some([]) => lignes.push(ligne("machine.carte.libelle", Some(texte("commun.aucune")))),
            Some(cartes) => {
                for carte in cartes {
                    lignes.push(ligne("machine.carte.libelle", Some(texte_carte(carte, &inconnu))));
                }
            }
        }

        lignes.push(ligne(
            "machine.memoire.libelle",
            self.memoire_vive_mo
                .map(|mo| texte_avec("machine.memoire.valeur", &[("total_go", &go(mo))])),
        ));

        match self.ecrans.as_deref() {
            None | Some([]) => lignes.push(ligne("machine.ecran.libelle", None)),
            Some(ecrans) => {
                let principal = self.ecran_principal();
                for ecran in ecrans {
                    let cle = if Some(ecran) == principal {
                        "machine.ecran.libelle"
                    } else {
                        "machine.autre_ecran.libelle"
                    };
                    lignes.push(ligne(cle, Some(texte_ecran(ecran, &inconnu))));
                }
            }
        }

        lignes.push(ligne(
            "diagnostic.windows.libelle",
            self.windows
                .as_ref()
                .map(|v| texte_avec("diagnostic.windows.valeur", &[("version", v)])),
        ));

        let disques = self.disques.as_ref().filter(|d| !d.is_empty()).map(|disques| {
            disques
                .iter()
                .map(|d| {
                    texte_avec(
                        "diagnostic.disques.libre",
                        &[("disque", &d.racine), ("libre_go", &go(d.libre_mo))],
                    )
                })
                .collect::<Vec<_>>()
                .join(&texte("diagnostic.disques.separateur"))
        });
        lignes.push(ligne("diagnostic.disques.libelle", disques));

        if self.jeux.is_empty() {
            lignes.push(ligne("machine.jeu.libelle", Some(texte("machine.jeu.aucun"))));
        }
        for jeu in &self.jeux {
            lignes.push(ligne("machine.jeu.libelle", Some(jeu.dossier.clone())));
        }
        if self.paquets.is_empty() {
            lignes.push(ligne("machine.paquet.libelle", Some(texte("machine.paquet.aucun"))));
        }
        for paquet in &self.paquets {
            let valeur = match &paquet.jeu {
                Some(jeu) => texte_avec(
                    "machine.paquet.valeur_jeu",
                    &[
                        ("paquet", &paquet.dossier),
                        ("exe", &paquet.exe),
                        ("famille", &paquet.famille),
                        ("jeu", jeu),
                    ],
                ),
                None => texte_avec(
                    "machine.paquet.valeur",
                    &[
                        ("paquet", &paquet.dossier),
                        ("exe", &paquet.exe),
                        ("famille", &paquet.famille),
                    ],
                ),
            };
            lignes.push(ligne("machine.paquet.libelle", Some(valeur)));
        }
        if !self.recherche_complete {
            lignes.push(ligne(
                "machine.recherche.libelle",
                Some(texte("machine.recherche.incomplete")),
            ));
        }
        lignes
    }
}

fn ligne(cle_libelle: &str, valeur: Option<String>) -> Ligne {
    Ligne {
        libelle: texte(cle_libelle),
        connue: valeur.is_some(),
        valeur: valeur.unwrap_or_else(|| texte("commun.inconnu")),
    }
}

fn oui_non(valeur: Option<bool>, inconnu: &str) -> String {
    match valeur {
        Some(true) => texte("machine.present"),
        Some(false) => texte("machine.absent"),
        None => inconnu.to_owned(),
    }
}

fn nombre(valeur: Option<u32>, inconnu: &str) -> String {
    valeur.map_or_else(|| inconnu.to_owned(), |n| n.to_string())
}

fn texte_processeur(p: &Processeur, inconnu: &str) -> Option<String> {
    if *p == Processeur::default() {
        return None;
    }
    let modele = p.modele.clone().unwrap_or_else(|| inconnu.to_owned());
    let (avx2, sse4a) = (oui_non(p.avx2, inconnu), oui_non(p.sse4a, inconnu));
    let (coeurs, processeurs) = (nombre(p.coeurs, inconnu), nombre(p.processeurs_logiques, inconnu));
    let mut parametres = vec![
        ("modele", modele.as_str()),
        ("coeurs", coeurs.as_str()),
        ("processeurs", processeurs.as_str()),
        ("avx2", avx2.as_str()),
        ("sse4a", sse4a.as_str()),
    ];
    let (coeurs_p, coeurs_e) = (nombre(p.coeurs_p, inconnu), nombre(p.coeurs_e, inconnu));
    let cle = if p.coeurs_e.is_some_and(|e| e > 0) {
        parametres.push(("coeurs_p", coeurs_p.as_str()));
        parametres.push(("coeurs_e", coeurs_e.as_str()));
        "machine.processeur.valeur_hybride"
    } else {
        "machine.processeur.valeur"
    };
    Some(texte_avec(cle, &parametres))
}

fn texte_carte(carte: &Carte, inconnu: &str) -> String {
    let sorte = match (carte.integree, carte.donnee_aux_jeux) {
        (false, true) => "machine.carte.dediee_jeux",
        (false, false) => "machine.carte.dediee",
        (true, true) => "machine.carte.integree_jeux",
        (true, false) => "machine.carte.integree",
    };
    texte_avec(
        "machine.carte.valeur",
        &[
            ("carte", &carte.nom),
            ("vram_go", &go(carte.memoire_dediee_mo)),
            ("pilote", carte.pilote.as_deref().unwrap_or(inconnu)),
            ("sorte", &texte(sorte)),
        ],
    )
}

fn texte_ecran(ecran: &Ecran, inconnu: &str) -> String {
    let frequence = ecran.frequence_hz.map_or_else(|| inconnu.to_owned(), |f| f.to_string());
    texte_avec(
        "diagnostic.ecran.valeur",
        &[
            ("taille_sortie", &format!("{}x{}", ecran.largeur, ecran.hauteur)),
            ("valeur", &frequence),
        ],
    )
}

/// Mo en Go avec une décimale, à la française, sans « ,0 » final : « 8 », « 15,7 ».
pub(crate) fn go(mo: u64) -> String {
    diagnostic::nombre_fr(mo as f64 / 1024.0, 1)
}

// ---------------------------------------------------------------------------------------------------------------
// Analyses pures
// ---------------------------------------------------------------------------------------------------------------

/// Nom en majuscules, sans « (TM) », « (R) » ni « ® », avec une seule espace entre les mots.
fn nom_normalise(nom: &str) -> String {
    nom.to_uppercase()
        .replace("(TM)", " ")
        .replace("(R)", " ")
        .replace(['®', '™'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Le nombre qui suit le mot `jeton` dans `nom` (déjà normalisé), avec ou sans espace : « RTX 4070 » → 4070,
/// « RX7600 » → 7600. Le mot doit commencer au début du nom ou après une espace.
fn nombre_apres(nom: &str, jeton: &str) -> Option<u32> {
    let mut depart = 0;
    while let Some(trouve) = nom[depart..].find(jeton) {
        let debut = depart + trouve;
        let apres = debut + jeton.len();
        depart = apres;
        if debut > 0 && !nom[..debut].ends_with(' ') {
            continue;
        }
        let reste = nom[apres..].trim_start();
        let chiffres: String = reste.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = chiffres.parse() {
            return Some(n);
        }
    }
    None
}

/// Le mot `jeton` est dans `nom` (déjà normalisé), entier.
fn contient_mot(nom: &str, jeton: &str) -> bool {
    nom.split(|c: char| !c.is_ascii_alphanumeric()).any(|mot| mot == jeton)
}

/// Une carte AMD dédiée se nomme « RX … », « Pro … » ou « W… » (station de travail).
fn amd_nomme_dediee(nom: &str) -> bool {
    contient_mot(nom, "RX")
        || nombre_apres(nom, "RX").is_some()
        || contient_mot(nom, "PRO")
        || nombre_apres(nom, "W").is_some()
}

/// Carte du processeur (intégrée) plutôt que carte dédiée, d'après son fabricant, son nom et sa mémoire dédiée.
pub fn est_integree(fabricant: FabricantCarte, nom: &str, memoire_dediee_mo: u64) -> bool {
    let nom = nom_normalise(nom);
    match fabricant {
        FabricantCarte::Nvidia | FabricantCarte::Autre => false,
        FabricantCarte::Intel => memoire_dediee_mo < INTEGREE_INTEL_MO,
        FabricantCarte::Amd => {
            !amd_nomme_dediee(&nom) && (memoire_dediee_mo < INTEGREE_AMD_MO || contient_mot(&nom, "GRAPHICS"))
        }
    }
}

/// Gamme d'une carte, d'après son fabricant, son nom et le fait qu'elle soit intégrée.
pub fn gamme(fabricant: FabricantCarte, nom: &str, integree: bool) -> Gamme {
    let nom = nom_normalise(nom);
    match fabricant {
        FabricantCarte::Nvidia => gamme_nvidia(&nom),
        FabricantCarte::Amd if integree => Gamme::RadeonIntegree,
        FabricantCarte::Amd => gamme_amd(&nom),
        FabricantCarte::Intel if integree => Gamme::IntelIntegree,
        FabricantCarte::Intel => gamme_intel(&nom),
        FabricantCarte::Autre => Gamme::Autre,
    }
}

fn gamme_nvidia(nom: &str) -> Gamme {
    if nom.contains("GTX") {
        return Gamme::Gtx;
    }
    if !nom.contains("RTX") {
        return Gamme::NvidiaAutre;
    }
    // Cartes professionnelles : l'architecture est dans le nom, pas dans le numéro.
    if contient_mot(nom, "BLACKWELL") {
        return Gamme::Rtx50;
    }
    if contient_mot(nom, "ADA") {
        return Gamme::Rtx40;
    }
    if contient_mot(nom, "QUADRO") || contient_mot(nom, "TITAN") {
        return Gamme::Rtx20;
    }
    match nombre_apres(nom, "RTX") {
        Some(n) if n >= 1000 => match n / 100 {
            ..=20 => Gamme::Rtx20,
            21..=30 => Gamme::Rtx30,
            31..=40 => Gamme::Rtx40,
            _ => Gamme::Rtx50,
        },
        // « RTX A2000 », « RTX A4000 » : Ampere, comme les RTX 30.
        _ if nom.contains("RTX A") => Gamme::Rtx30,
        _ => Gamme::NvidiaAutre,
    }
}

fn gamme_amd(nom: &str) -> Gamme {
    let numero = nombre_apres(nom, "RX").or_else(|| nombre_apres(nom, "W"));
    match numero {
        Some(n) if n >= 1000 => match n / 1000 {
            ..=4 => Gamme::RadeonAncienne,
            5 => Gamme::Rx5000,
            6 => Gamme::Rx6000,
            7 | 8 => Gamme::Rx7000,
            _ => Gamme::Rx9000,
        },
        _ => Gamme::RadeonAncienne,
    }
}

fn gamme_intel(nom: &str) -> Gamme {
    let Some(debut) = nom.find("ARC") else {
        return Gamme::IntelAutre;
    };
    let reste = nom[debut + 3..].trim_start();
    let mut caracteres = reste.chars();
    match (caracteres.next(), caracteres.next()) {
        (Some('A'), Some(c)) if c.is_ascii_digit() => Gamme::ArcA,
        (Some('B'), Some(c)) if c.is_ascii_digit() => Gamme::ArcB,
        _ => Gamme::IntelAutre,
    }
}

/// Comptes des cœurs : `(cœurs, processeurs logiques, cœurs P, cœurs E, processeurs logiques des cœurs E)`, à partir
/// de la classe d'efficacité et du nombre de processeurs logiques de chaque cœur. Un cœur E est un cœur d'une classe
/// plus basse que la plus haute : un processeur aux cœurs tous pareils n'en a aucun.
pub fn compter_coeurs(coeurs: &[(u8, u32)]) -> (u32, u32, u32, u32, u32) {
    let plus_haute = coeurs.iter().map(|&(classe, _)| classe).max().unwrap_or(0);
    let mut comptes = (0, 0, 0, 0, 0);
    for &(classe, logiques) in coeurs {
        comptes.0 += 1;
        comptes.1 += logiques;
        if classe < plus_haute {
            comptes.3 += 1;
            comptes.4 += logiques;
        } else {
            comptes.2 += 1;
        }
    }
    comptes
}

/// Place des champs dans un enregistrement `SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX` de Windows 64 bits (vérifiée
/// contre windows-sys par le test `disposition_de_la_reponse_de_windows`).
const DECALAGE_TAILLE: usize = 4;
const DECALAGE_CLASSE: usize = 9;
const DECALAGE_NOMBRE_GROUPES: usize = 30;
const DECALAGE_GROUPES: usize = 32;
const TAILLE_GROUPE: usize = 16;
/// `RelationProcessorCore`.
const RELATION_COEUR: u32 = 0;

fn lire_u32(octets: &[u8], decalage: usize) -> Option<u32> {
    octets
        .get(decalage..decalage + 4)
        .map(|o| u32::from_le_bytes([o[0], o[1], o[2], o[3]]))
}

/// Lit la réponse de `GetLogicalProcessorInformationEx(RelationProcessorCore)` : pour chaque cœur, sa classe
/// d'efficacité et son nombre de processeurs logiques (bits des masques de ses groupes). `None` si la réponse est
/// tronquée ou incohérente.
pub fn analyser_coeurs(octets: &[u8]) -> Option<Vec<(u8, u32)>> {
    let mut coeurs = Vec::new();
    let mut decalage = 0;
    while decalage < octets.len() {
        let relation = lire_u32(octets, decalage)?;
        let taille = lire_u32(octets, decalage + DECALAGE_TAILLE)? as usize;
        let fin = decalage.checked_add(taille).filter(|&fin| fin <= octets.len())?;
        if taille < DECALAGE_GROUPES {
            return None;
        }
        if relation == RELATION_COEUR {
            let classe = octets[decalage + DECALAGE_CLASSE];
            let debut_nombre = decalage + DECALAGE_NOMBRE_GROUPES;
            let groupes = usize::from(u16::from_le_bytes([octets[debut_nombre], octets[debut_nombre + 1]]));
            let mut logiques = 0;
            for rang in 0..groupes {
                let masque = decalage + DECALAGE_GROUPES + rang * TAILLE_GROUPE;
                let octets_masque = octets
                    .get(masque..masque + 8)
                    .filter(|_| masque + TAILLE_GROUPE <= fin)?;
                let mut lu = [0u8; 8];
                lu.copy_from_slice(octets_masque);
                logiques += u64::from_le_bytes(lu).count_ones();
            }
            coeurs.push((classe, logiques));
        }
        decalage = fin;
    }
    Some(coeurs)
}

/// Fabricant d'après la chaîne de CPUID (fonction 0, registres EBX, EDX, ECX).
pub fn fabricant_processeur(chaine: &str) -> FabricantProcesseur {
    match chaine {
        "GenuineIntel" => FabricantProcesseur::Intel,
        "AuthenticAMD" => FabricantProcesseur::Amd,
        _ => FabricantProcesseur::Autre,
    }
}

/// Texte de registres CPUID, octets dans l'ordre (petit-boutiste), sans les nuls ni les espaces en trop.
pub fn texte_des_registres(registres: &[u32]) -> Option<String> {
    let octets: Vec<u8> = registres.iter().flat_map(|r| r.to_le_bytes()).collect();
    let texte = String::from_utf8_lossy(&octets).replace('\0', " ");
    let texte = texte.split_whitespace().collect::<Vec<_>>().join(" ");
    (!texte.is_empty()).then_some(texte)
}

// ---------------------------------------------------------------------------------------------------------------
// Relevé
// ---------------------------------------------------------------------------------------------------------------

/// Relève la machine, avec la recherche du jeu et des paquets dans les emplacements usuels
/// ([`recherche::bases_usuelles`]). Lecture seule ; prend une à quelques secondes (la recherche est bornée).
pub fn relever() -> Machine {
    let disques = lire_disques();
    let bases = recherche::bases_usuelles(disques.as_deref().unwrap_or_default());
    relever_avec(disques, &bases)
}

/// Seulement la recherche du jeu et des paquets dans les emplacements usuels (pour les sources de sauvegardes de
/// l'assistant d'import). Lecture seule, bornée comme [`relever`].
pub fn rechercher_jeux_et_paquets() -> recherche::Trouvailles {
    let disques = lire_disques();
    recherche::rechercher(&recherche::bases_usuelles(disques.as_deref().unwrap_or_default()))
}

/// Relève la machine en cherchant le jeu et les paquets dans `bases` seulement.
pub fn relever_dans(bases: &[recherche::Base]) -> Machine {
    relever_avec(lire_disques(), bases)
}

fn relever_avec(disques: Option<Vec<Disque>>, bases: &[recherche::Base]) -> Machine {
    let trouvailles = recherche::rechercher(bases);
    Machine {
        processeur: processeur(),
        cartes: diagnostic::adaptateurs().map(|cartes| {
            cartes
                .iter()
                .map(|a| {
                    Carte::nouvelle(
                        &a.nom,
                        a.fabricant,
                        a.memoire_dediee / OCTETS_PAR_MO,
                        a.pilote.as_deref(),
                        a.rapide,
                    )
                })
                .collect()
        }),
        memoire_vive_mo: diagnostic::memoire().map(|m| m.totale / OCTETS_PAR_MO),
        ecrans: ecrans(),
        windows: diagnostic::version_windows(),
        disques,
        jeux: trouvailles.jeux,
        paquets: trouvailles.paquets,
        recherche_complete: trouvailles.complete,
    }
}

fn lire_disques() -> Option<Vec<Disque>> {
    diagnostic::disques(&[]).map(|disques| {
        disques
            .into_iter()
            .map(|d| Disque {
                racine: d.racine,
                libre_mo: d.libre / OCTETS_PAR_MO,
                total_mo: d.total / OCTETS_PAR_MO,
            })
            .collect()
    })
}

/// Le processeur : CPUID pour le modèle et les jeux d'instructions, Windows pour les cœurs.
pub fn processeur() -> Processeur {
    let cpuid = instructions::lire();
    let mut processeur = Processeur {
        modele: cpuid.modele,
        fabricant: cpuid.fabricant,
        avx2: cpuid.avx2,
        sse4a: cpuid.sse4a,
        ..Processeur::default()
    };
    if let Some(coeurs) = systeme::coeurs()
        .and_then(|octets| analyser_coeurs(&octets))
        .filter(|c| !c.is_empty())
    {
        let (tous, logiques, p, e, processeurs_e) = compter_coeurs(&coeurs);
        processeur.coeurs = Some(tous);
        processeur.processeurs_logiques = Some(logiques);
        processeur.coeurs_p = Some(p);
        processeur.coeurs_e = Some(e);
        processeur.processeurs_e = Some(processeurs_e);
    }
    processeur
}

/// Les écrans branchés au bureau ; à défaut, l'écran principal du diagnostic.
pub fn ecrans() -> Option<Vec<Ecran>> {
    systeme::ecrans().filter(|e| !e.is_empty()).or_else(|| {
        diagnostic::ecran().map(|e| {
            vec![Ecran {
                largeur: e.largeur,
                hauteur: e.hauteur,
                frequence_hz: e.frequence_hz,
                principal: true,
            }]
        })
    })
}

/// Ce que dit l'instruction CPUID.
#[derive(Debug, Default)]
struct Cpuid {
    modele: Option<String>,
    fabricant: Option<FabricantProcesseur>,
    avx2: Option<bool>,
    sse4a: Option<bool>,
}

#[cfg(target_arch = "x86_64")]
mod instructions {
    use std::arch::x86_64::__cpuid;

    use super::{Cpuid, fabricant_processeur, texte_des_registres};

    /// Première fonction étendue de CPUID et dernière fonction du modèle (« brand string »).
    const ETENDUE: u32 = 0x8000_0000;
    const MODELE_FIN: u32 = 0x8000_0004;

    pub(super) fn lire() -> Cpuid {
        // CPUID existe sur tout processeur x86-64 et ne fait que lire.
        let base = __cpuid(0);
        let fabricant = texte_des_registres(&[base.ebx, base.edx, base.ecx]).map(|c| fabricant_processeur(&c));
        let modele = (__cpuid(ETENDUE).eax >= MODELE_FIN)
            .then(|| {
                let registres: Vec<u32> = (ETENDUE + 2..=MODELE_FIN)
                    .flat_map(|fonction| {
                        let r = __cpuid(fonction);
                        [r.eax, r.ebx, r.ecx, r.edx]
                    })
                    .collect();
                texte_des_registres(&registres)
            })
            .flatten();
        Cpuid {
            modele,
            fabricant,
            avx2: Some(std::arch::is_x86_feature_detected!("avx2")),
            sse4a: Some(std::arch::is_x86_feature_detected!("sse4a")),
        }
    }
}

#[cfg(not(target_arch = "x86_64"))]
mod instructions {
    //! Hors x86-64, ni modèle ni jeux d'instructions de la console : tout est « inconnu ».
    pub(super) fn lire() -> super::Cpuid {
        super::Cpuid::default()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Appels à Windows, en lecture seule
// ---------------------------------------------------------------------------------------------------------------

#[cfg(all(windows, target_pointer_width = "64"))]
mod systeme {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW,
        ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplaySettingsW,
    };
    use windows_sys::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationProcessorCore};

    use super::Ecran;

    /// Au plus 64 sorties d'affichage : la boucle s'arrête de toute façon à la première absente.
    const SORTIES_MAX: u32 = 64;

    /// Réponse brute de `GetLogicalProcessorInformationEx(RelationProcessorCore)` : un enregistrement par cœur.
    pub(super) fn coeurs() -> Option<Vec<u8>> {
        let mut taille: u32 = 0;
        // SAFETY: sans tampon, Windows rend seulement la taille nécessaire dans `taille` (l'appel « échoue »).
        unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, null_mut(), &mut taille) };
        if taille == 0 {
            return None;
        }
        // Tampon de mots de 8 octets : les enregistrements y sont alignés comme Windows le demande.
        let mut tampon = vec![0u64; (taille as usize).div_ceil(8)];
        // SAFETY: `tampon` a au moins `taille` octets, alignés sur 8, et vit pendant l'appel.
        let lu =
            unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, tampon.as_mut_ptr().cast(), &mut taille) };
        if lu == 0 {
            return None;
        }
        let octets: Vec<u8> = tampon.iter().flat_map(|mot| mot.to_le_bytes()).collect();
        octets.get(..taille as usize).map(<[u8]>::to_vec)
    }

    pub(super) fn ecrans() -> Option<Vec<Ecran>> {
        let mut liste = Vec::new();
        for rang in 0..SORTIES_MAX {
            let mut sortie = DISPLAY_DEVICEW {
                cb: size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            // SAFETY: nom nul = sorties de toutes les cartes ; `sortie` porte sa taille dans `cb` et vit pendant l'appel.
            if unsafe { EnumDisplayDevicesW(null(), rang, &mut sortie, 0) } == 0 {
                break;
            }
            if sortie.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0 {
                continue;
            }
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            // SAFETY: `DeviceName` est un nom terminé par un nul rendu par Windows ; `mode` porte sa taille dans
            // `dmSize` et vit pendant l'appel.
            let lu = unsafe { EnumDisplaySettingsW(sortie.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } != 0;
            if !lu || mode.dmPelsWidth == 0 || mode.dmPelsHeight == 0 {
                continue;
            }
            liste.push(Ecran {
                largeur: mode.dmPelsWidth,
                hauteur: mode.dmPelsHeight,
                frequence_hz: (mode.dmDisplayFrequency > 1).then_some(mode.dmDisplayFrequency),
                principal: sortie.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0,
            });
        }
        Some(liste)
    }
}

#[cfg(not(all(windows, target_pointer_width = "64")))]
mod systeme {
    //! Hors de Windows 64 bits, ni cœurs ni écrans ne se lisent : tout est « inconnu ».
    pub(super) fn coeurs() -> Option<Vec<u8>> {
        None
    }

    pub(super) fn ecrans() -> Option<Vec<super::Ecran>> {
        None
    }
}

#[cfg(test)]
mod tests;
