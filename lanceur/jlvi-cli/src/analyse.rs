//! Lecture de la ligne de commande : la commande, ses options et ses arguments.
//!
//! Une option à valeur s'écrit `--option valeur` ou `--option=valeur`. `--config` est permise avec toute commande,
//! avant elle (`--config <dossier> essai --profil G7`) comme après ; donnée deux fois, la dernière l'emporte. Les
//! autres options ne valent que pour les commandes qui les annoncent dans l'aide. `--aide` partout affiche l'aide.
//! `--langue` aussi est permise partout : [`retirer_langue`] la retire avant [`analyser`].

use std::path::PathBuf;

use jlvi_core::gardes::Confirmation;
use jlvi_core::textes::{ChoixLangue, texte, texte_avec};

use crate::Arret;

/// Options d'aide reconnues à toute place.
const OPTIONS_AIDE: [&str; 4] = ["--aide", "-h", "--help", "/?"];
/// Options de version reconnues en tête.
const OPTIONS_VERSION: [&str; 3] = ["version", "--version", "-V"];

/// Options de `essai` et `jouer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OptionsJouer {
    /// `--profil` ; sinon le profil par défaut des réglages.
    pub(crate) profil: Option<String>,
    /// Essai à blanc (`essai`, ou `jouer --essai`) : rien n'est lancé ni écrit.
    pub(crate) essai: bool,
    /// `--jouer-quand-meme` : passe le seul refus des shaders.
    pub(crate) quand_meme: bool,
    /// `--memoire-video-quand-meme` : passe le seul refus de la mémoire vidéo.
    pub(crate) memoire_video_quand_meme: bool,
    /// `--sans-echec` : le profil est lancé avec les réglages les plus prudents ([`jlvi_core::sans_echec`]), sans
    /// être modifié.
    pub(crate) sans_echec: bool,
}

impl OptionsJouer {
    /// Confirmations explicites données par les options ([`jlvi_core::gardes::Confirmation`]).
    pub(crate) fn confirmations(&self) -> Vec<Confirmation> {
        let mut confirmations = Vec::new();
        if self.quand_meme {
            confirmations.push(Confirmation::ShadersPasPrets);
        }
        if self.memoire_video_quand_meme {
            confirmations.push(Confirmation::MemoireVideo);
        }
        confirmations
    }
}

/// Ce que demande la ligne de commande.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Commande {
    Aide,
    Version,
    Profils,
    Jouer(OptionsJouer),
    Bilan {
        journal: PathBuf,
        json: bool,
    },
    /// `bilan --rattraper` : les parties restées sans bilan.
    Rattraper,
    Diagnostic {
        profil: Option<String>,
    },
    ImporterSauvegardes {
        profil: Option<String>,
    },
    PreparerShaders {
        profil: Option<String>,
    },
    /// `machine` : relevé de ce PC, en texte ou en JSON (`--json`).
    Machine {
        json: bool,
    },
    /// `configurer` : configuration recommandée, écrite après confirmation (`--oui` sans question), un `jlvi.json`
    /// existant remplacé seulement avec `--remplacer`.
    Configurer {
        oui: bool,
        remplacer: bool,
    },
    EnregistrerPaquet {
        profil: Option<String>,
    },
    /// `verifier-sommes <liste>` ou `verifier-sommes <fichier> --sha256 <empreinte>` : vérification d'un
    /// téléchargement par ses empreintes SHA-256, en lecture seule (idée de la proposition vodka #1347).
    VerifierSommes {
        chemin: PathBuf,
        sha256: Option<String>,
    },
    Parametres(crate::parametres::Demande),
    /// `touches …` : touches du clavier et de la souris d'un profil (module `touches`).
    Touches(crate::touches::Demande),
    /// `protocole-lab`, `rapport-lab`, `preparation-lab` : testeurs du PortWatch Lab (module `lab`).
    Lab(crate::lab::Demande),
}

/// La commande et l'option commune `--config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LigneDeCommande {
    pub(crate) commande: Commande,
    pub(crate) config: Option<PathBuf>,
}

/// Genre de commande, pour savoir quelles options elle accepte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Genre {
    Profils,
    Essai,
    Jouer,
    Bilan,
    Diagnostic,
    Importer,
    PreparerShaders,
    Machine,
    Configurer,
    EnregistrerPaquet,
    VerifierSommes,
}

/// Commandes lues par ce module, avec leur genre, dans l'ordre de l'aide : les seules qu'[`analyser`] accepte en plus
/// de celles des modules `parametres`, `touches` et `lab` (test `chaque_commande_acceptee_est_annoncee_dans_l_aide`).
const COMMANDES: [(&str, Genre); 11] = [
    ("jouer", Genre::Jouer),
    ("essai", Genre::Essai),
    ("bilan", Genre::Bilan),
    ("diagnostic", Genre::Diagnostic),
    ("profils", Genre::Profils),
    ("importer-sauvegardes", Genre::Importer),
    ("preparer-shaders", Genre::PreparerShaders),
    ("enregistrer-paquet", Genre::EnregistrerPaquet),
    ("machine", Genre::Machine),
    ("configurer", Genre::Configurer),
    ("verifier-sommes", Genre::VerifierSommes),
];

/// Noms des commandes lues par ce module ([`COMMANDES`]).
#[cfg(test)]
pub(crate) fn noms_des_commandes() -> impl Iterator<Item = &'static str> {
    COMMANDES.iter().map(|(nom, _)| *nom)
}

impl Genre {
    fn accepte_profil(self) -> bool {
        !matches!(
            self,
            Genre::Profils | Genre::Bilan | Genre::Machine | Genre::Configurer | Genre::VerifierSommes
        )
    }
}

/// Option générale, permise avant la commande comme après elle.
const OPTION_CONFIG: &str = "--config";

/// Lit les arguments (sans le nom de l'exe).
pub(crate) fn analyser(arguments: &[String]) -> Result<LigneDeCommande, Arret> {
    let simple = |commande| Ok(LigneDeCommande { commande, config: None });
    // Options générales placées avant la commande (`--config <fichier> essai …`).
    let mut config = None;
    let mut debut = 0;
    while let Some(argument) = arguments.get(debut) {
        let collee = match argument.split_once('=') {
            Some((OPTION_CONFIG, valeur)) => Some(valeur),
            _ if argument == OPTION_CONFIG => None,
            _ => break,
        };
        let valeur = collee.or_else(|| arguments.get(debut + 1).map(String::as_str));
        match valeur.filter(|valeur| !valeur.is_empty()) {
            Some(valeur) => config = Some(PathBuf::from(valeur)),
            None => {
                return Err(Arret::ligne(texte_avec(
                    "cli.option_sans_valeur",
                    &[("option", OPTION_CONFIG)],
                )));
            }
        }
        debut += if collee.is_some() { 1 } else { 2 };
    }
    let arguments = &arguments[debut..];
    let Some(premier) = arguments.first().map(String::as_str) else {
        return simple(Commande::Aide);
    };
    if premier == "aide" || OPTIONS_AIDE.contains(&premier) {
        return simple(Commande::Aide);
    }
    if OPTIONS_VERSION.contains(&premier) {
        return simple(Commande::Version);
    }
    // `parametres …` et `profil …` : module `parametres`.
    if let Some(ligne) = crate::parametres::analyser(premier, &arguments[1..], config.clone()) {
        return ligne;
    }
    // `touches …` : module `touches`.
    if let Some(ligne) = crate::touches::analyser(premier, &arguments[1..], config.clone()) {
        return ligne;
    }
    // `protocole-lab`, `rapport-lab`, `preparation-lab` : module `lab`.
    if let Some(ligne) = crate::lab::analyser(premier, &arguments[1..], config.clone()) {
        return ligne;
    }
    let Some(genre) = COMMANDES
        .iter()
        .find(|(nom, _)| *nom == premier)
        .map(|(_, genre)| *genre)
    else {
        return Err(Arret::ligne(texte_avec(
            "cli.commande_inconnue",
            &[("commande", premier)],
        )));
    };

    let mut profil = None;
    let mut essai = genre == Genre::Essai;
    let mut quand_meme = false;
    let mut memoire_video_quand_meme = false;
    let mut sans_echec = false;
    let mut json = false;
    let mut oui = false;
    let mut remplacer = false;
    let mut rattraper = false;
    let mut sha256 = None;
    let mut positionnels = Vec::new();
    let mut reste = arguments[1..].iter();
    while let Some(argument) = reste.next() {
        if OPTIONS_AIDE.contains(&argument.as_str()) {
            return simple(Commande::Aide);
        }
        let (option, collee) = match argument.split_once('=') {
            Some((option, valeur)) if option.starts_with("--") => (option, Some(valeur)),
            _ => (argument.as_str(), None),
        };
        let mut valeur = || -> Result<String, Arret> {
            collee
                .map(str::to_owned)
                .or_else(|| reste.next().cloned())
                .filter(|valeur| !valeur.is_empty())
                .ok_or_else(|| Arret::ligne(texte_avec("cli.option_sans_valeur", &[("option", option)])))
        };
        match option {
            OPTION_CONFIG => config = Some(PathBuf::from(valeur()?)),
            "--profil" if genre.accepte_profil() => profil = Some(valeur()?),
            "--essai" if genre == Genre::Jouer && collee.is_none() => essai = true,
            "--jouer-quand-meme" if matches!(genre, Genre::Jouer | Genre::Essai) && collee.is_none() => {
                quand_meme = true;
            }
            "--memoire-video-quand-meme" if matches!(genre, Genre::Jouer | Genre::Essai) && collee.is_none() => {
                memoire_video_quand_meme = true;
            }
            "--sans-echec" if matches!(genre, Genre::Jouer | Genre::Essai) && collee.is_none() => sans_echec = true,
            "--json" if matches!(genre, Genre::Bilan | Genre::Machine) && collee.is_none() => json = true,
            "--oui" if genre == Genre::Configurer && collee.is_none() => oui = true,
            "--remplacer" if genre == Genre::Configurer && collee.is_none() => remplacer = true,
            "--rattraper" if genre == Genre::Bilan && collee.is_none() => rattraper = true,
            "--sha256" if genre == Genre::VerifierSommes => sha256 = Some(valeur()?),
            _ if option.starts_with('-') && option.len() > 1 => {
                return Err(Arret::ligne(texte_avec(
                    "cli.option_inconnue",
                    &[("commande", premier), ("option", argument)],
                )));
            }
            _ => positionnels.push(argument.clone()),
        }
    }

    let en_trop = |valeur: &str| {
        Arret::ligne(texte_avec(
            "cli.argument_en_trop",
            &[("commande", premier), ("valeur", valeur)],
        ))
    };
    let commande = match genre {
        // `bilan --rattraper` ne prend ni journal ni `--json`.
        Genre::Bilan if rattraper => match positionnels.first() {
            Some(journal) => return Err(en_trop(journal)),
            None if json => return Err(en_trop("--json")),
            None => Commande::Rattraper,
        },
        Genre::Bilan => match positionnels.as_slice() {
            [] => return Err(Arret::ligne(texte("cli.journal_manquant"))),
            [journal] => Commande::Bilan {
                journal: PathBuf::from(journal),
                json,
            },
            [_, suivant, ..] => return Err(en_trop(suivant)),
        },
        Genre::VerifierSommes => match positionnels.as_slice() {
            [] => return Err(Arret::ligne(texte("cli.liste_manquante"))),
            [chemin] => Commande::VerifierSommes {
                chemin: PathBuf::from(chemin),
                sha256,
            },
            [_, suivant, ..] => return Err(en_trop(suivant)),
        },
        _ if !positionnels.is_empty() => return Err(en_trop(&positionnels[0])),
        Genre::Profils => Commande::Profils,
        Genre::Essai | Genre::Jouer => Commande::Jouer(OptionsJouer {
            profil,
            essai,
            quand_meme,
            memoire_video_quand_meme,
            sans_echec,
        }),
        Genre::Diagnostic => Commande::Diagnostic { profil },
        Genre::Importer => Commande::ImporterSauvegardes { profil },
        Genre::PreparerShaders => Commande::PreparerShaders { profil },
        Genre::Machine => Commande::Machine { json },
        Genre::Configurer => Commande::Configurer { oui, remplacer },
        Genre::EnregistrerPaquet => Commande::EnregistrerPaquet { profil },
    };
    Ok(LigneDeCommande { commande, config })
}

/// Option générale de la langue des textes, permise avant la commande comme après elle (jalon 213).
pub(crate) const OPTION_LANGUE: &str = "--langue";

/// Retire `--langue <fr, en ou auto>` des arguments, où qu'elle soit (donnée deux fois, la dernière l'emporte), et
/// rend le choix avec les autres arguments, dans leur ordre, pour [`analyser`]. Une valeur absente ou inconnue est
/// refusée. La langue elle-même est appliquée par l'exe avant [`crate::executer`] ([`crate::langue_de_la_ligne`]).
pub(crate) fn retirer_langue(arguments: &[String]) -> Result<(Option<ChoixLangue>, Vec<String>), Arret> {
    let mut langue = None;
    let mut autres = Vec::with_capacity(arguments.len());
    let mut suite = arguments.iter();
    while let Some(argument) = suite.next() {
        let collee = match argument.split_once('=') {
            Some((OPTION_LANGUE, valeur)) => Some(valeur),
            _ if argument == OPTION_LANGUE => None,
            _ => {
                autres.push(argument.clone());
                continue;
            }
        };
        let valeur = collee
            .or_else(|| suite.next().map(String::as_str))
            .filter(|valeur| !valeur.is_empty())
            .ok_or_else(|| Arret::ligne(texte_avec("cli.option_sans_valeur", &[("option", OPTION_LANGUE)])))?;
        let choix = ChoixLangue::depuis_code(valeur).ok_or_else(|| {
            Arret::ligne(texte_avec(
                "cli.langue_inconnue",
                &[("option", OPTION_LANGUE), ("valeur", valeur)],
            ))
        })?;
        langue = Some(choix);
    }
    Ok((langue, autres))
}

/// `--langue` et `--config` lues sans rien refuser, partout dans la ligne (la dernière l'emporte) : l'exe choisit la
/// langue avant de lire la ligne, pour que ses refus soient déjà dans cette langue. Une langue inconnue est ignorée
/// ici ; [`retirer_langue`] la refuse ensuite.
pub(crate) fn options_de_langue(arguments: &[String]) -> (Option<ChoixLangue>, Option<PathBuf>) {
    let mut langue = None;
    let mut config = None;
    let mut suite = arguments.iter();
    while let Some(argument) = suite.next() {
        let (option, collee) = match argument.split_once('=') {
            Some((option, valeur)) => (option, Some(valeur)),
            None => (argument.as_str(), None),
        };
        if option != OPTION_LANGUE && option != OPTION_CONFIG {
            continue;
        }
        let Some(valeur) = collee.or_else(|| suite.next().map(String::as_str)) else {
            break;
        };
        if option == OPTION_LANGUE {
            langue = ChoixLangue::depuis_code(valeur).or(langue);
        } else if !valeur.is_empty() {
            config = Some(PathBuf::from(valeur));
        }
    }
    (langue, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CODE_LIGNE_DE_COMMANDE;
    use jlvi_core::textes::existe;

    fn lire(liste: &[&str]) -> Result<LigneDeCommande, Arret> {
        let arguments: Vec<String> = liste.iter().map(|argument| (*argument).to_owned()).collect();
        analyser(&arguments)
    }

    fn commande(liste: &[&str]) -> Commande {
        lire(liste).expect("ligne de commande valide").commande
    }

    fn refus(liste: &[&str]) -> String {
        let arret = lire(liste).expect_err("ligne de commande refusée");
        assert_eq!(arret.code, CODE_LIGNE_DE_COMMANDE);
        arret.message
    }

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "cli.commande_inconnue",
            "cli.option_sans_valeur",
            "cli.option_inconnue",
            "cli.argument_en_trop",
            "cli.journal_manquant",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn aide_et_version() {
        assert_eq!(commande(&[]), Commande::Aide);
        assert_eq!(commande(&["--aide"]), Commande::Aide);
        assert_eq!(commande(&["-h"]), Commande::Aide);
        assert_eq!(commande(&["jouer", "--aide"]), Commande::Aide);
        assert_eq!(commande(&["--version"]), Commande::Version);
    }

    #[test]
    fn jouer_essai_et_options() {
        assert_eq!(
            commande(&["jouer", "--profil", "G7"]),
            Commande::Jouer(OptionsJouer {
                profil: Some("G7".into()),
                ..OptionsJouer::default()
            })
        );
        assert_eq!(
            commande(&["jouer", "--profil=H6", "--essai", "--jouer-quand-meme"]),
            Commande::Jouer(OptionsJouer {
                profil: Some("H6".into()),
                essai: true,
                quand_meme: true,
                memoire_video_quand_meme: false,
                sans_echec: false,
            })
        );
        let memoire = commande(&["essai", "--memoire-video-quand-meme", "--profil", "FPL"]);
        assert_eq!(
            memoire,
            Commande::Jouer(OptionsJouer {
                profil: Some("FPL".into()),
                essai: true,
                quand_meme: false,
                memoire_video_quand_meme: true,
                sans_echec: false,
            })
        );
        assert_eq!(
            commande(&["jouer", "--sans-echec", "--profil", "G7"]),
            Commande::Jouer(OptionsJouer {
                profil: Some("G7".into()),
                sans_echec: true,
                ..OptionsJouer::default()
            })
        );
        assert_eq!(
            commande(&["essai", "--sans-echec"]),
            Commande::Jouer(OptionsJouer {
                essai: true,
                sans_echec: true,
                ..OptionsJouer::default()
            })
        );
        assert!(refus(&["jouer", "--sans-echec=oui"]).contains("--sans-echec=oui"));
        assert!(refus(&["diagnostic", "--sans-echec"]).contains("--sans-echec"));
        let Commande::Jouer(options) = commande(&["jouer", "--jouer-quand-meme", "--memoire-video-quand-meme"]) else {
            panic!("commande jouer attendue");
        };
        assert_eq!(
            options.confirmations(),
            [Confirmation::ShadersPasPrets, Confirmation::MemoireVideo]
        );
        assert!(OptionsJouer::default().confirmations().is_empty());
        assert_eq!(
            commande(&["essai"]),
            Commande::Jouer(OptionsJouer {
                essai: true,
                ..OptionsJouer::default()
            })
        );
        let ligne = lire(&["profils", "--config", r"X:\JLVI\jlvi.json"]).unwrap();
        assert_eq!(ligne.commande, Commande::Profils);
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI\jlvi.json")));
    }

    #[test]
    fn config_avant_la_commande() {
        // `jlvi-launcher.exe --config <dossier> essai --profil X` : l'option générale peut précéder la commande.
        let ligne = lire(&["--config", r"X:\JLVI", "essai", "--profil", "G7"]).unwrap();
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI")));
        assert_eq!(
            ligne.commande,
            Commande::Jouer(OptionsJouer {
                profil: Some("G7".into()),
                essai: true,
                ..OptionsJouer::default()
            })
        );
        let ligne = lire(&["--config=X:\\JLVI\\jlvi.json", "profils"]).unwrap();
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI\jlvi.json")));
        assert_eq!(ligne.commande, Commande::Profils);
        // Donnée deux fois, la dernière l'emporte, comme après la commande.
        let ligne = lire(&["--config", r"X:\A", "profils", "--config", r"X:\B"]).unwrap();
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\B")));
        // Sans commande après elle : l'aide ; avec --version : la version.
        assert_eq!(commande(&["--config", r"X:\JLVI"]), Commande::Aide);
        assert_eq!(commande(&["--config", r"X:\JLVI", "--version"]), Commande::Version);
        assert_eq!(commande(&["--config", r"X:\JLVI", "--aide"]), Commande::Aide);
        // Sa valeur manque toujours de la même façon, et une autre option avant la commande reste inconnue.
        assert!(refus(&["--config"]).contains("--config"));
        assert!(refus(&["--config="]).contains("--config"));
        assert!(refus(&["--profil", "G7", "essai"]).starts_with("Commande inconnue\u{a0}: --profil."));
        assert!(refus(&["--config", r"X:\JLVI", "lancer"]).starts_with("Commande inconnue\u{a0}: lancer."));
    }

    #[test]
    fn bilan_d_un_journal() {
        assert_eq!(
            commande(&["bilan", r"X:\journaux\G7.log", "--json"]),
            Commande::Bilan {
                journal: PathBuf::from(r"X:\journaux\G7.log"),
                json: true,
            }
        );
        assert_eq!(refus(&["bilan"]), texte("cli.journal_manquant"));
        assert!(refus(&["bilan", "a.log", "b.log"]).contains("b.log"));
    }

    #[test]
    fn bilan_rattraper() {
        assert_eq!(commande(&["bilan", "--rattraper"]), Commande::Rattraper);
        let ligne = lire(&["bilan", "--config", r"X:\JLVI\jlvi.json", "--rattraper"]).unwrap();
        assert_eq!(ligne.commande, Commande::Rattraper);
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI\jlvi.json")));
        // `--config` placée avant la commande, ou désignant un dossier, vaut aussi pour `bilan --rattraper`.
        let ligne = lire(&["--config", r"X:\JLVI", "bilan", "--rattraper"]).unwrap();
        assert_eq!(ligne.commande, Commande::Rattraper);
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI")));
        assert!(refus(&["--config", r"X:\JLVI", "--rattraper"]).starts_with("Commande inconnue\u{a0}: --rattraper."));
        assert!(refus(&["preparer-shaders", "--rattraper"]).contains("--rattraper"));
        assert!(refus(&["bilan", "--rattraper", "a.log"]).contains("a.log"));
        assert!(refus(&["bilan", "a.log", "--rattraper"]).contains("a.log"));
        assert!(refus(&["bilan", "--rattraper", "--json"]).contains("--json"));
        assert!(refus(&["bilan", "--rattraper=oui"]).contains("--rattraper=oui"));
        assert!(refus(&["jouer", "--rattraper"]).contains("--rattraper"));
    }

    #[test]
    fn erreurs_de_ligne_de_commande() {
        assert!(refus(&["lancer"]).starts_with("Commande inconnue\u{a0}: lancer."));
        assert!(refus(&["jouer", "--profil"]).contains("--profil"));
        assert!(refus(&["jouer", "--profil="]).contains("--profil"));
        assert!(refus(&["jouer", "--vite"]).contains("--vite"));
        assert!(refus(&["profils", "--profil", "G7"]).contains("--profil"));
        assert!(refus(&["bilan", "a.log", "--essai"]).contains("--essai"));
        assert!(refus(&["essai", "--essai"]).contains("--essai"));
        assert!(refus(&["diagnostic", "G7"]).contains("G7"));
        assert!(refus(&["jouer", "--jouer-quand-meme=oui"]).contains("--jouer-quand-meme=oui"));
        assert!(refus(&["jouer", "--memoire-video-quand-meme=oui"]).contains("--memoire-video-quand-meme=oui"));
        assert!(refus(&["diagnostic", "--memoire-video-quand-meme"]).contains("--memoire-video-quand-meme"));
    }

    #[test]
    fn preparer_shaders_avec_ou_sans_profil() {
        assert_eq!(
            commande(&["preparer-shaders", "--profil", "G7"]),
            Commande::PreparerShaders {
                profil: Some("G7".into())
            }
        );
        assert_eq!(
            commande(&["preparer-shaders"]),
            Commande::PreparerShaders { profil: None }
        );
        assert!(refus(&["preparer-shaders", "--essai"]).contains("--essai"));
        assert!(refus(&["preparer-shaders", "G7"]).contains("G7"));
    }

    #[test]
    fn enregistrer_paquet_avec_son_profil() {
        assert_eq!(
            commande(&["enregistrer-paquet", "--profil", "G7"]),
            Commande::EnregistrerPaquet {
                profil: Some("G7".into())
            }
        );
        assert!(refus(&["enregistrer-paquet", "--essai"]).contains("--essai"));
        assert!(refus(&["enregistrer-paquet", "G7"]).contains("G7"));
    }

    #[test]
    fn verifier_sommes_d_une_liste_ou_d_un_fichier() {
        assert_eq!(
            commande(&["verifier-sommes", r"X:\Telechargements\SHA256SUMS.txt"]),
            Commande::VerifierSommes {
                chemin: PathBuf::from(r"X:\Telechargements\SHA256SUMS.txt"),
                sha256: None,
            }
        );
        let empreinte = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(
            commande(&["verifier-sommes", "--sha256", empreinte, "JLVI-setup.exe"]),
            Commande::VerifierSommes {
                chemin: PathBuf::from("JLVI-setup.exe"),
                sha256: Some(empreinte.to_owned()),
            }
        );
        assert_eq!(refus(&["verifier-sommes"]), texte("cli.liste_manquante"));
        assert!(refus(&["verifier-sommes", "a.txt", "b.txt"]).contains("b.txt"));
        assert!(refus(&["verifier-sommes", "a.txt", "--profil", "G7"]).contains("--profil"));
        assert!(refus(&["verifier-sommes", "a.txt", "--sha256"]).contains("--sha256"));
        assert!(refus(&["diagnostic", "--sha256", empreinte]).contains("--sha256"));
        assert!(existe("cli.liste_manquante"));
    }

    #[test]
    fn chaque_commande_annoncee_est_connue() {
        let annonce = texte("cli.commandes");
        let annoncees: Vec<&str> = annonce
            .split_once(':')
            .map(|(_, liste)| liste)
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .collect();
        // Celles de ce module, `touches` et les trois du Lab (`parametres` et `profil` sont dans cli.commandes_reglages).
        assert_eq!(
            annoncees.len(),
            COMMANDES.len() + 1 + crate::lab::COMMANDES.len(),
            "{annonce}"
        );
        for nom in annoncees {
            let arret = lire(&[nom]);
            let inconnue = matches!(&arret, Err(arret) if arret.message.starts_with("Commande inconnue"));
            assert!(!inconnue, "{nom} annoncée par cli.commandes mais inconnue");
        }
    }

    fn liste(arguments: &[&str]) -> Vec<String> {
        arguments.iter().map(|argument| (*argument).to_owned()).collect()
    }

    #[test]
    fn langue_retiree_avant_ou_apres_la_commande() {
        use jlvi_core::textes::Langue::{Anglais, Francais};
        let retirer = |arguments: &[&str]| retirer_langue(&liste(arguments));
        assert_eq!(
            retirer(&["--langue", "en", "profils"]),
            Ok((Some(ChoixLangue::Fixe(Anglais)), liste(&["profils"])))
        );
        assert_eq!(
            retirer(&["essai", "--profil", "G7", "--langue=fr"]),
            Ok((Some(ChoixLangue::Fixe(Francais)), liste(&["essai", "--profil", "G7"])))
        );
        // Donnée deux fois, la dernière l'emporte ; la casse est ignorée.
        assert_eq!(
            retirer(&["--langue", "auto", "--config", r"X:\J", "jouer", "--langue", "EN"]),
            Ok((Some(ChoixLangue::Fixe(Anglais)), liste(&["--config", r"X:\J", "jouer"])))
        );
        assert_eq!(retirer(&["--langue=auto"]), Ok((Some(ChoixLangue::Auto), Vec::new())));
        assert_eq!(retirer(&["profils"]), Ok((None, liste(&["profils"]))));

        // Une fois retirée, la ligne se lit comme sans elle.
        let (_, autres) = retirer(&["--langue", "en", "--config", r"X:\J", "essai", "--profil", "G7"]).unwrap();
        assert_eq!(
            analyser(&autres),
            lire(&["--config", r"X:\J", "essai", "--profil", "G7"])
        );
        let (_, autres) = retirer(&["--langue", "en"]).unwrap();
        assert_eq!(analyser(&autres).unwrap().commande, Commande::Aide);

        // Une valeur inconnue ou absente est refusée, avec les valeurs permises.
        let refus_langue = |arguments: &[&str]| {
            let arret = retirer(arguments).expect_err("langue refusée");
            assert_eq!(arret.code, CODE_LIGNE_DE_COMMANDE);
            arret.message
        };
        assert_eq!(
            refus_langue(&["--langue", "de", "profils"]),
            "Langue inconnue pour --langue\u{a0}: de. Valeurs permises\u{a0}: fr, en, auto."
        );
        assert!(refus_langue(&["profils", "--langue=english"]).contains("english"));
        assert_eq!(refus_langue(&["profils", "--langue"]), refus_langue(&["--langue="]));
        assert!(refus_langue(&["--langue="]).contains("--langue"));
        assert!(existe("cli.langue_inconnue"));
    }

    #[test]
    fn options_de_langue_lues_sans_rien_refuser() {
        use jlvi_core::textes::Langue::{Anglais, Francais};
        let options = |arguments: &[&str]| options_de_langue(&liste(arguments));
        assert_eq!(options(&[]), (None, None));
        assert_eq!(
            options(&["--langue", "en", "profils"]),
            (Some(ChoixLangue::Fixe(Anglais)), None)
        );
        assert_eq!(
            options(&["profils", "--config", r"X:\A", "--langue=auto"]),
            (Some(ChoixLangue::Auto), Some(PathBuf::from(r"X:\A")))
        );
        // Même sur une ligne refusée ensuite (commande inconnue), la dernière valeur l'emporte.
        assert_eq!(
            options(&["--config=X:\\A", "lancer", "--config", r"X:\B"]),
            (None, Some(PathBuf::from(r"X:\B")))
        );
        // Une langue inconnue est ignorée : la précédente reste.
        assert_eq!(
            options(&["--langue", "fr", "--langue", "de"]),
            (Some(ChoixLangue::Fixe(Francais)), None)
        );
        assert_eq!(options(&["--langue", "de", "profils"]), (None, None));
        assert_eq!(options(&["profils", "--langue"]), (None, None));
        assert_eq!(options(&["--config", "", "profils"]), (None, None));
    }

    #[test]
    fn machine_et_configurer() {
        assert_eq!(commande(&["machine"]), Commande::Machine { json: false });
        assert_eq!(commande(&["machine", "--json"]), Commande::Machine { json: true });
        assert_eq!(
            commande(&["configurer"]),
            Commande::Configurer {
                oui: false,
                remplacer: false
            }
        );
        let ligne = lire(&["--config", r"X:\JLVI", "configurer", "--remplacer", "--oui"]).unwrap();
        assert_eq!(
            ligne.commande,
            Commande::Configurer {
                oui: true,
                remplacer: true
            }
        );
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI")));
        assert!(refus(&["machine", "--profil", "G7"]).contains("--profil"));
        assert!(refus(&["machine", "--oui"]).contains("--oui"));
        assert!(refus(&["configurer", "--json"]).contains("--json"));
        assert!(refus(&["configurer", "--oui=1"]).contains("--oui=1"));
        assert!(refus(&["jouer", "--remplacer"]).contains("--remplacer"));
        assert!(refus(&["configurer", "plus"]).contains("plus"));
    }
}
