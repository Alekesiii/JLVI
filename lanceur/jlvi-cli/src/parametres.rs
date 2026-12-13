//! Commandes `parametres` et `profil` (jalon 214 b) : lire et changer les réglages du lanceur (`jlvi.json`) et les
//! profils, champ par champ, par [`jlvi_core::edition`]. La page Paramètres de la fenêtre appelle les mêmes fonctions
//! du cœur.
//!
//! | Commande | Ce qu'elle fait |
//! |---|---|
//! | `parametres lister` | chaque champ de `jlvi.json`, sa valeur et ses marques (par défaut, avancé, fixe) |
//! | `parametres schema` | le schéma complet en JSON : champs de `jlvi.json`, d'un profil, variables connues |
//! | `parametres lire <cle>` | fiche d'un champ : libellé, description, valeur, défaut, valeurs permises, effet |
//! | `parametres modifier <cle> <valeur>` | change un champ après validation : instantané, puis écriture atomique |
//! | `parametres defaut <cle>` | remet un champ à sa valeur par défaut |
//! | `parametres exporter <fichier> [--remplacer]` | `jlvi.json` et tous les profils valides dans un fichier JSON |
//! | `parametres importer <fichier>` | valide tout le fichier, puis remplace `jlvi.json` (racine gardée) et ajoute ou remplace ses profils |
//! | `profil lire <nom> [<cle>]` | tous les champs et variables d'un profil, ou la fiche d'un seul |
//! | `profil modifier <nom> <cle> <valeur>` | change un champ ou une variable (`variables.LARP_FRAME_RATE`) ; `nom` renomme |
//! | `profil defaut <nom> <cle>` | remet un champ à sa valeur par défaut, ou retire une variable |
//! | `profil creer <nom> --paquet <dossier> --sauvegardes <dossier>` | crée un profil ; options `--exe`, `--famille`, `--libelle`, `--sha256`, `--jeu` |
//! | `profil dupliquer <nom> <nouveau>` | copie un profil, avec sa propre copie des sauvegardes (à importer) |
//! | `profil renommer <nom> <nouveau>` | renomme sans déplacer la copie des sauvegardes ni le cache |
//! | `profil supprimer <nom>` | met le fichier du profil de côté ; sa copie et son cache ne sont pas touchés |
//!
//! `--avance` permet de changer un réglage avancé ou de poser une variable inconnue de JLVI (`modifier`, `defaut`,
//! `importer`). `--json` écrit le résultat en JSON sur la sortie (lecture, fiche, schéma ou compte rendu) et un échec
//! en JSON (`genre`, `cle`, `message`) sur la sortie d'erreur. `--config` choisit `jlvi.json` comme ailleurs. Une
//! valeur qui commence par `--` se donne après `--`.
//!
//! Codes de sortie :
//!
//! | Code | Sens |
//! |---|---|
//! | 0 | réussite, y compris « rien à changer » |
//! | 1 | lecture ou écriture impossible (fichier illisible, disque plein…) |
//! | 2 | ligne de commande incorrecte, réglage ou profil inconnu |
//! | 3 | valeur ou opération refusée (bornes, chemin vers le jeu ou les vraies sauvegardes, variable inconnue, import invalide, JLVI en administrateur) : rien n'a été écrit |

use std::path::{Path, PathBuf};

use jlvi_core::config;
use jlvi_core::edition::{self, CompteRendu, Echec, Edition, GenreEchec, Lecture, NouveauProfil, Redemarrage};
use jlvi_core::textes::{texte, texte_avec};

use crate::analyse::{Commande, LigneDeCommande};
use crate::{Arret, CODE_SUCCES, Sorties, Systeme};

/// Options d'aide reconnues à toute place (comme `analyse.rs`).
const OPTIONS_AIDE: [&str; 4] = ["--aide", "-h", "--help", "/?"];

const ACTIONS_PARAMETRES: [&str; 7] = ["lister", "schema", "lire", "modifier", "defaut", "exporter", "importer"];
const ACTIONS_PROFIL: [&str; 7] = [
    "lire",
    "modifier",
    "defaut",
    "creer",
    "dupliquer",
    "renommer",
    "supprimer",
];

/// Ce que demande une ligne `parametres …` ou `profil …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Demande {
    pub(crate) action: Action,
    /// `--json` : résultat et échec en JSON.
    pub(crate) json: bool,
    /// `--avance` : réglages avancés et variables inconnues permis.
    pub(crate) avance: bool,
    /// `--remplacer` : `exporter` peut remplacer un fichier.
    pub(crate) remplacer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    Lister,
    Schema,
    Lire { cle: String },
    Modifier { cle: String, valeur: String },
    Defaut { cle: String },
    Exporter { fichier: PathBuf },
    Importer { fichier: PathBuf },
    ProfilLire { nom: String, cle: Option<String> },
    ProfilModifier { nom: String, cle: String, valeur: String },
    ProfilDefaut { nom: String, cle: String },
    ProfilCreer(NouveauProfil),
    ProfilDupliquer { nom: String, nouveau: String },
    ProfilRenommer { nom: String, nouveau: String },
    ProfilSupprimer { nom: String },
}

// ---------------------------------------------------------------------------------------------------------------
// Lecture de la ligne de commande
// ---------------------------------------------------------------------------------------------------------------

/// `parametres …` : les réglages du lanceur (`jlvi.json`).
const COMMANDE_PARAMETRES: &str = "parametres";
/// `profil …` : un profil.
const COMMANDE_PROFIL: &str = "profil";
/// Les deux commandes de ce module, dans l'ordre de l'aide.
pub(crate) const COMMANDES: [&str; 2] = [COMMANDE_PARAMETRES, COMMANDE_PROFIL];

/// Lit `parametres …` ou `profil …` ; `None` pour toute autre commande. `config` : `--config` donné avant la commande.
pub(crate) fn analyser(
    commande: &str,
    reste: &[String],
    config: Option<PathBuf>,
) -> Option<Result<LigneDeCommande, Arret>> {
    if !COMMANDES.contains(&commande) {
        return None;
    }
    let profil = commande == COMMANDE_PROFIL;
    Some(analyser_reglages(commande, profil, reste, config))
}

fn analyser_reglages(
    commande: &str,
    profil: bool,
    reste: &[String],
    mut config: Option<PathBuf>,
) -> Result<LigneDeCommande, Arret> {
    let mut positionnels: Vec<String> = Vec::new();
    let (mut json, mut avance, mut remplacer) = (false, false, false);
    let mut options_creer: Vec<(String, String)> = Vec::new();
    let mut apres_tiret = false;
    let mut arguments = reste.iter();
    while let Some(argument) = arguments.next() {
        if apres_tiret {
            positionnels.push(argument.clone());
            continue;
        }
        if argument == "--" {
            apres_tiret = true;
            continue;
        }
        if OPTIONS_AIDE.contains(&argument.as_str()) {
            return Ok(LigneDeCommande {
                commande: Commande::Aide,
                config,
            });
        }
        if !argument.starts_with("--") {
            positionnels.push(argument.clone());
            continue;
        }
        let (option, collee) = match argument.split_once('=') {
            Some((option, valeur)) => (option, Some(valeur)),
            None => (argument.as_str(), None),
        };
        let mut valeur = || -> Result<String, Arret> {
            collee
                .map(str::to_owned)
                .or_else(|| arguments.next().cloned())
                .filter(|valeur| !valeur.is_empty())
                .ok_or_else(|| Arret::ligne(texte_avec("cli.option_sans_valeur", &[("option", option)])))
        };
        match option {
            "--config" => config = Some(PathBuf::from(valeur()?)),
            "--json" if collee.is_none() => json = true,
            "--avance" if collee.is_none() => avance = true,
            "--remplacer" if collee.is_none() => remplacer = true,
            "--paquet" | "--sauvegardes" | "--exe" | "--famille" | "--libelle" | "--sha256" | "--jeu" if profil => {
                let lue = valeur()?;
                options_creer.push((option.to_owned(), lue));
            }
            _ => {
                return Err(Arret::ligne(texte_avec(
                    "cli.option_inconnue",
                    &[("commande", commande), ("option", argument)],
                )));
            }
        }
    }

    let actions: &[&str] = if profil { &ACTIONS_PROFIL } else { &ACTIONS_PARAMETRES };
    let liste = actions.join(", ");
    let Some(action) = positionnels.first().cloned() else {
        return Err(Arret::ligne(texte_avec(
            "cli.parametres.action_manquante",
            &[("commande", commande), ("liste", &liste)],
        )));
    };
    if !actions.contains(&action.as_str()) {
        return Err(Arret::ligne(texte_avec(
            "cli.parametres.action_inconnue",
            &[("commande", commande), ("valeur", &action), ("liste", &liste)],
        )));
    }
    let complete = format!("{commande} {action}");
    let arguments = &positionnels[1..];
    // Nombre d'arguments attendus (minimum, maximum) et utilisation affichée s'il en manque.
    let (minimum, maximum, utilisation) = match (profil, action.as_str()) {
        (false, "lister" | "schema") => (0, 0, complete.clone()),
        (false, "lire" | "defaut") => (1, 1, format!("{complete} <cle>")),
        (false, "modifier") => (2, 2, format!("{complete} <cle> <valeur>")),
        (false, _) => (1, 1, format!("{complete} <fichier>")),
        (true, "lire") => (1, 2, format!("{complete} <nom> [<cle>]")),
        (true, "modifier") => (3, 3, format!("{complete} <nom> <cle> <valeur>")),
        (true, "defaut") => (2, 2, format!("{complete} <nom> <cle>")),
        (true, "creer") => (
            1,
            1,
            format!("{complete} <nom> --paquet <dossier> --sauvegardes <dossier>"),
        ),
        (true, "dupliquer" | "renommer") => (2, 2, format!("{complete} <nom> <nouveau>")),
        (true, _) => (1, 1, format!("{complete} <nom>")),
    };
    if arguments.len() < minimum {
        return Err(Arret::ligne(texte_avec(
            "cli.parametres.argument_manquant",
            &[("commande", &utilisation)],
        )));
    }
    if let Some(en_trop) = arguments.get(maximum) {
        return Err(Arret::ligne(texte_avec(
            "cli.argument_en_trop",
            &[("commande", &complete), ("valeur", en_trop)],
        )));
    }
    // Options permises par action.
    let option_refusee = |option: &str| {
        Arret::ligne(texte_avec(
            "cli.option_inconnue",
            &[("commande", &complete), ("option", option)],
        ))
    };
    let avance_permis = matches!(action.as_str(), "modifier" | "defaut") || (!profil && action == "importer");
    if avance && !avance_permis {
        return Err(option_refusee("--avance"));
    }
    if remplacer && (profil || action != "exporter") {
        return Err(option_refusee("--remplacer"));
    }
    if let Some((option, _)) = options_creer.first()
        && action != "creer"
    {
        return Err(option_refusee(option));
    }

    let a = |i: usize| arguments[i].clone();
    let action = match (profil, action.as_str()) {
        (false, "lister") => Action::Lister,
        (false, "schema") => Action::Schema,
        (false, "lire") => Action::Lire { cle: a(0) },
        (false, "modifier") => Action::Modifier {
            cle: a(0),
            valeur: a(1),
        },
        (false, "defaut") => Action::Defaut { cle: a(0) },
        (false, "exporter") => Action::Exporter {
            fichier: PathBuf::from(a(0)),
        },
        (false, _) => Action::Importer {
            fichier: PathBuf::from(a(0)),
        },
        (true, "lire") => Action::ProfilLire {
            nom: a(0),
            cle: arguments.get(1).cloned(),
        },
        (true, "modifier") => Action::ProfilModifier {
            nom: a(0),
            cle: a(1),
            valeur: a(2),
        },
        (true, "defaut") => Action::ProfilDefaut { nom: a(0), cle: a(1) },
        (true, "creer") => Action::ProfilCreer(nouveau_profil(a(0), &options_creer, &utilisation)?),
        (true, "dupliquer") => Action::ProfilDupliquer {
            nom: a(0),
            nouveau: a(1),
        },
        (true, "renommer") => Action::ProfilRenommer {
            nom: a(0),
            nouveau: a(1),
        },
        (true, _) => Action::ProfilSupprimer { nom: a(0) },
    };
    Ok(LigneDeCommande {
        commande: Commande::Parametres(Demande {
            action,
            json,
            avance,
            remplacer,
        }),
        config,
    })
}

fn nouveau_profil(nom: String, options: &[(String, String)], utilisation: &str) -> Result<NouveauProfil, Arret> {
    let option = |nom: &str| options.iter().rev().find(|(o, _)| *o == nom).map(|(_, v)| v.clone());
    let manquante = || {
        Arret::ligne(texte_avec(
            "cli.parametres.argument_manquant",
            &[("commande", utilisation)],
        ))
    };
    Ok(NouveauProfil {
        nom,
        libelle: option("--libelle"),
        paquet: option("--paquet").ok_or_else(manquante)?,
        exe: option("--exe"),
        famille: option("--famille"),
        sha256: option("--sha256"),
        source_des_sauvegardes: option("--sauvegardes").ok_or_else(manquante)?,
        jeu: option("--jeu"),
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Exécution
// ---------------------------------------------------------------------------------------------------------------

/// Exécute la demande et rend le code de sortie (voir le tableau du module).
pub(crate) fn executer(
    demande: &Demande,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let arret = |echec: Echec| arret(echec, demande.json);
    if demande.action == Action::Schema {
        sorties.ligne(&edition::en_json(&edition::schema()));
        return Ok(CODE_SUCCES);
    }
    let fichier = fichier_config(config, systeme)?;
    let mut edition = Edition::ouvrir(&fichier).map_err(arret)?;
    let avance = demande.avance;
    let compte = match &demande.action {
        Action::Schema => return Ok(CODE_SUCCES),
        Action::Lister => {
            let fiche = edition.fiche_reglages();
            if demande.json {
                sorties.ligne(&edition::en_json(&fiche));
            } else {
                let fichier = fiche.fichier.display().to_string();
                sorties.ligne(&texte_avec("cli.parametres.titre", &[("fichier", &fichier)]));
                for lecture in &fiche.champs {
                    sorties.detail(&ligne_de_lecture(lecture));
                }
            }
            return Ok(CODE_SUCCES);
        }
        Action::Lire { cle } => {
            let lecture = edition.lire_reglage(cle).map_err(arret)?;
            afficher_fiche(sorties, &lecture, demande.json);
            return Ok(CODE_SUCCES);
        }
        Action::ProfilLire { nom, cle: Some(cle) } => {
            let lecture = edition.lire_champ_profil(nom, cle).map_err(arret)?;
            afficher_fiche(sorties, &lecture, demande.json);
            return Ok(CODE_SUCCES);
        }
        Action::ProfilLire { nom, cle: None } => {
            let fiche = edition.fiche_profil(nom).map_err(arret)?;
            if demande.json {
                sorties.ligne(&edition::en_json(&fiche));
            } else {
                let fichier = fiche.fichier.display().to_string();
                sorties.ligne(&texte_avec(
                    "cli.parametres.profil_titre",
                    &[("profil", &fiche.nom), ("fichier", &fichier)],
                ));
                for lecture in fiche.champs.iter().filter(|l| l.description.cle != "variables") {
                    sorties.detail(&ligne_de_lecture(lecture));
                }
                for lecture in &fiche.variables {
                    sorties.detail(&ligne_de_lecture(lecture));
                }
            }
            return Ok(CODE_SUCCES);
        }
        Action::Modifier { cle, valeur } => edition.modifier_reglage(cle, valeur, avance),
        Action::Defaut { cle } => edition.reglage_par_defaut(cle, avance),
        Action::Exporter { fichier } => edition.exporter(fichier, demande.remplacer),
        Action::Importer { fichier } => edition.importer(fichier, avance),
        Action::ProfilModifier { nom, cle, valeur } => edition.modifier_profil(nom, cle, valeur, avance),
        Action::ProfilDefaut { nom, cle } => edition.champ_profil_par_defaut(nom, cle, avance),
        Action::ProfilCreer(nouveau) => edition.creer_profil(nouveau),
        Action::ProfilDupliquer { nom, nouveau } => edition.dupliquer_profil(nom, nouveau),
        Action::ProfilRenommer { nom, nouveau } => edition.renommer_profil(nom, nouveau),
        Action::ProfilSupprimer { nom } => edition.supprimer_profil(nom),
    }
    .map_err(arret)?;
    if demande.json {
        sorties.ligne(&edition::en_json(&compte));
    } else {
        afficher_compte_rendu(sorties, &demande.action, &compte);
    }
    Ok(CODE_SUCCES)
}

/// `jlvi.json` à lire : `--config` (fichier ou dossier), sinon celui du système.
fn fichier_config(fichier: Option<&Path>, systeme: &Systeme<'_>) -> Result<PathBuf, Arret> {
    let mut fichier = fichier
        .map(Path::to_path_buf)
        .or_else(|| systeme.config_par_defaut.clone())
        .ok_or_else(|| Arret::ligne(texte("cli.config_introuvable")))?;
    if fichier.is_dir() {
        fichier.push(config::NOM_FICHIER_CONFIG);
    }
    Ok(fichier)
}

/// Code de sortie d'un échec : 2 pour un réglage ou un profil inconnu, 3 pour un refus, 1 pour une erreur.
fn arret(echec: Echec, json: bool) -> Arret {
    let message = if json {
        edition::en_json(&echec)
    } else {
        echec.message.clone()
    };
    match echec.genre {
        GenreEchec::Inconnu => Arret::ligne(message),
        GenreEchec::Refus => Arret::refus(message),
        GenreEchec::Erreur => Arret::erreur(message),
    }
}

/// Marques d'une lecture : par défaut (sauf pour un champ fixe), avancé, fixe, code tiers, tenue par JLVI, inconnue.
fn marques(lecture: &Lecture) -> Vec<String> {
    let d = &lecture.description;
    [
        (lecture.est_defaut && d.modifiable, "parametres.marque.defaut"),
        (d.avance, "parametres.marque.avance"),
        (!d.modifiable, "parametres.marque.fixe"),
        (d.code_tiers, "parametres.marque.code_tiers"),
        (d.tenue, "parametres.marque.tenue"),
        (!d.connue, "parametres.marque.inconnue"),
    ]
    .into_iter()
    .filter(|(oui, _)| *oui)
    .map(|(_, cle)| texte(cle))
    .collect()
}

/// `cle = valeur`, suivi des marques s'il y en a.
fn ligne_de_lecture(lecture: &Lecture) -> String {
    let marques = marques(lecture);
    let champ = lecture.description.cle.as_str();
    if marques.is_empty() {
        texte_avec(
            "cli.parametres.ligne",
            &[("champ", champ), ("valeur", &lecture.texte_valeur)],
        )
    } else {
        texte_avec(
            "cli.parametres.ligne_marquee",
            &[
                ("champ", champ),
                ("valeur", &lecture.texte_valeur),
                ("liste", &marques.join(", ")),
            ],
        )
    }
}

/// Fiche d'un champ : libellé et clé, description, valeur, défaut, valeurs permises, effet, marques.
fn afficher_fiche(sorties: &mut Sorties<'_>, lecture: &Lecture, json: bool) {
    if json {
        sorties.ligne(&edition::en_json(lecture));
        return;
    }
    let d = &lecture.description;
    sorties.ligne(&texte_avec(
        "cli.parametres.fiche_titre",
        &[("libelle", &d.libelle), ("champ", &d.cle)],
    ));
    sorties.detail(&d.description);
    for (cle, valeur) in [
        ("cli.parametres.fiche_valeur", &lecture.texte_valeur),
        ("cli.parametres.fiche_defaut", &d.texte_defaut),
        ("cli.parametres.fiche_permis", &d.texte_genre),
        ("cli.parametres.fiche_effet", &d.texte_redemarrage),
    ] {
        sorties.detail(&texte_avec(cle, &[("valeur", valeur)]));
    }
    let marques = marques(lecture);
    if !marques.is_empty() {
        sorties.detail(&texte_avec(
            "cli.parametres.fiche_marques",
            &[("liste", &marques.join(", "))],
        ));
    }
}

/// Ce qu'une écriture a fait : message de l'action, fichiers écrits, instantanés, fichiers mis de côté, effet ; les
/// avertissements vont sur la sortie d'erreur.
fn afficher_compte_rendu(sorties: &mut Sorties<'_>, action: &Action, compte: &CompteRendu) {
    if compte.inchange() {
        sorties.ligne(&texte("cli.parametres.inchange"));
        return;
    }
    let nombre = compte.nombre.to_string();
    let titre = match action {
        Action::ProfilCreer(nouveau) => Some(texte_avec("cli.parametres.cree", &[("profil", &nouveau.nom)])),
        Action::ProfilDupliquer { nom, nouveau } => Some(texte_avec(
            "cli.parametres.duplique",
            &[("profil", nom), ("nouveau", nouveau)],
        )),
        Action::ProfilRenommer { nom, nouveau } => Some(texte_avec(
            "cli.parametres.renomme",
            &[("profil", nom), ("nouveau", nouveau)],
        )),
        Action::ProfilSupprimer { nom } => Some(texte_avec("cli.parametres.supprime", &[("profil", nom)])),
        Action::Exporter { fichier } => Some(texte_avec(
            "cli.parametres.exporte",
            &[("fichier", &fichier.display().to_string()), ("nombre", &nombre)],
        )),
        Action::Importer { fichier } => Some(texte_avec(
            "cli.parametres.importe",
            &[("fichier", &fichier.display().to_string()), ("nombre", &nombre)],
        )),
        _ => None,
    };
    if let Some(titre) = titre {
        sorties.ligne(&titre);
    }
    for (cle, chemins) in [
        ("cli.parametres.enregistre", &compte.ecrits),
        ("cli.parametres.instantane", &compte.instantanes),
        ("cli.parametres.mis_de_cote", &compte.mis_de_cote),
    ] {
        for chemin in chemins {
            sorties.detail(&texte_avec(cle, &[("fichier", &chemin.display().to_string())]));
        }
    }
    if compte.redemarrage != Redemarrage::Aucun {
        sorties.detail(&texte_avec(
            "cli.parametres.effet",
            &[("valeur", &compte.redemarrage.texte())],
        ));
    }
    for avertissement in &compte.avertissements {
        sorties.erreur(avertissement);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CODE_LIGNE_DE_COMMANDE, analyse};
    use jlvi_core::textes::existe;

    fn lire(liste: &[&str]) -> Result<LigneDeCommande, Arret> {
        let arguments: Vec<String> = liste.iter().map(|argument| (*argument).to_owned()).collect();
        analyse::analyser(&arguments)
    }

    fn demande(liste: &[&str]) -> Demande {
        match lire(liste).expect("ligne de commande valide").commande {
            Commande::Parametres(demande) => demande,
            autre => panic!("commande inattendue : {autre:?}"),
        }
    }

    fn refus(liste: &[&str]) -> String {
        let arret = lire(liste).expect_err("ligne de commande refusée");
        assert_eq!(arret.code, CODE_LIGNE_DE_COMMANDE);
        assert!(!arret.message.contains("[texte manquant"), "{}", arret.message);
        arret.message
    }

    #[test]
    fn cles_utilisees_presentes() {
        let source = include_str!("parametres.rs");
        let mut reste = source;
        let mut cles = 0;
        while let Some(debut) = reste.find("\"cli.") {
            let apres = &reste[debut + 1..];
            let fin = apres.find('"').unwrap();
            let cle = &apres[..fin];
            if !cle.ends_with('.') {
                assert!(existe(cle), "clé absente de fr.json : {cle}");
                cles += 1;
            }
            reste = &apres[fin..];
        }
        assert!(cles >= 15, "{cles}");
        for cle in [
            "parametres.marque.defaut",
            "parametres.marque.avance",
            "parametres.marque.fixe",
            "parametres.marque.code_tiers",
            "parametres.marque.tenue",
            "parametres.marque.inconnue",
            "cli.commandes_reglages",
            "cli.aide.parametres",
            "cli.aide.profil",
            "cli.aide.avance",
            "cli.aide.reglages_codes",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn chaque_commande_de_reglage_annoncee_est_connue() {
        let annonce = texte("cli.commandes_reglages");
        let annoncees: Vec<&str> = annonce
            .split_once(':')
            .map(|(_, liste)| liste)
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .collect();
        assert_eq!(annoncees, ["parametres", "profil"]);
        for nom in annoncees {
            // Sans action : la ligne de commande dit les actions, elle ne dit pas « commande inconnue ».
            assert!(refus(&[nom]).starts_with("Il manque l'action"), "{nom}");
        }
        let aide = crate::texte_aide();
        assert!(aide.contains("parametres lister"), "{aide}");
        assert!(aide.contains("profil lire <nom>"), "{aide}");
        assert!(aide.contains("--avance"), "{aide}");
        let codes = texte("cli.aide.reglages_codes");
        for code in ["0 réussite", "1 lecture", "2 ligne", "3 valeur refusée"] {
            assert!(codes.contains(code), "{codes}");
        }
    }

    #[test]
    fn actions_de_parametres() {
        assert_eq!(demande(&["parametres", "lister"]).action, Action::Lister);
        assert_eq!(demande(&["parametres", "schema"]).action, Action::Schema);
        assert_eq!(
            demande(&["parametres", "lire", "racine", "--json"]),
            Demande {
                action: Action::Lire { cle: "racine".into() },
                json: true,
                avance: false,
                remplacer: false,
            }
        );
        let modifier = demande(&["parametres", "modifier", "drapeau_banc", r"X:\banc.flag", "--avance"]);
        assert_eq!(
            modifier.action,
            Action::Modifier {
                cle: "drapeau_banc".into(),
                valeur: r"X:\banc.flag".into()
            }
        );
        assert!(modifier.avance);
        assert_eq!(
            demande(&["parametres", "defaut", "place_libre_minimum_go"]).action,
            Action::Defaut {
                cle: "place_libre_minimum_go".into()
            }
        );
        let exporter = demande(&["parametres", "exporter", r"X:\export.json", "--remplacer"]);
        assert!(exporter.remplacer);
        assert_eq!(
            demande(&["parametres", "importer", r"X:\export.json", "--avance"]).action,
            Action::Importer {
                fichier: r"X:\export.json".into()
            }
        );
        // --config avant ou après la commande.
        let ligne = lire(&["--config", r"X:\JLVI", "parametres", "lister"]).unwrap();
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI")));
        let ligne = lire(&["parametres", "lister", "--config=X:\\JLVI\\jlvi.json"]).unwrap();
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI\jlvi.json")));
        assert_eq!(lire(&["parametres", "--aide"]).unwrap().commande, Commande::Aide);
    }

    #[test]
    fn actions_de_profil() {
        assert_eq!(
            demande(&["profil", "lire", "G7"]).action,
            Action::ProfilLire {
                nom: "G7".into(),
                cle: None
            }
        );
        assert_eq!(
            demande(&["profil", "lire", "G7", "variables.LARP_FRAME_RATE"]).action,
            Action::ProfilLire {
                nom: "G7".into(),
                cle: Some("variables.LARP_FRAME_RATE".into())
            }
        );
        // Une valeur négative est une valeur ; une valeur qui commence par -- se donne après --.
        assert_eq!(
            demande(&["profil", "modifier", "G7", "variables.LARP_EXPOSURE", "-0.5"]).action,
            Action::ProfilModifier {
                nom: "G7".into(),
                cle: "variables.LARP_EXPOSURE".into(),
                valeur: "-0.5".into()
            }
        );
        assert_eq!(
            demande(&["profil", "modifier", "--avance", "--", "G7", "variables.LARP_X", "--y"]).action,
            Action::ProfilModifier {
                nom: "G7".into(),
                cle: "variables.LARP_X".into(),
                valeur: "--y".into()
            }
        );
        let creer = demande(&[
            "profil",
            "creer",
            "NEUF",
            "--paquet",
            r"X:\paquet",
            "--sauvegardes=X:\\sauvegardes",
            "--famille",
            "vodka",
        ]);
        assert_eq!(
            creer.action,
            Action::ProfilCreer(NouveauProfil {
                nom: "NEUF".into(),
                paquet: r"X:\paquet".into(),
                source_des_sauvegardes: r"X:\sauvegardes".into(),
                famille: Some("vodka".into()),
                ..NouveauProfil::default()
            })
        );
        assert_eq!(
            demande(&["profil", "renommer", "G7", "G8"]).action,
            Action::ProfilRenommer {
                nom: "G7".into(),
                nouveau: "G8".into()
            }
        );
        assert_eq!(
            demande(&["profil", "dupliquer", "G7", "G8"]).action,
            Action::ProfilDupliquer {
                nom: "G7".into(),
                nouveau: "G8".into()
            }
        );
        assert_eq!(
            demande(&["profil", "supprimer", "G7"]).action,
            Action::ProfilSupprimer { nom: "G7".into() }
        );
        assert_eq!(
            demande(&["profil", "defaut", "G7", "pipelines_minimum"]).action,
            Action::ProfilDefaut {
                nom: "G7".into(),
                cle: "pipelines_minimum".into()
            }
        );
    }

    #[test]
    fn erreurs_de_ligne_de_commande() {
        assert!(refus(&["parametres"]).contains("lister, schema, lire"));
        assert!(refus(&["profil"]).contains("lire, modifier, defaut, creer"));
        assert!(refus(&["parametres", "effacer"]).starts_with("Action inconnue pour parametres\u{a0}: effacer."));
        assert!(refus(&["parametres", "modifier", "racine"]).contains("parametres modifier <cle> <valeur>"));
        assert!(refus(&["parametres", "lister", "en-trop"]).contains("en-trop"));
        assert!(refus(&["profil", "lire", "G7", "a", "b"]).contains("\u{a0}: b."));
        assert!(refus(&["profil", "creer", "NEUF", "--paquet", r"X:\p"]).contains("--sauvegardes"));
        assert!(refus(&["profil", "lire", "G7", "--avance"]).contains("--avance"));
        assert!(refus(&["parametres", "lister", "--remplacer"]).contains("--remplacer"));
        assert!(refus(&["profil", "lire", "G7", "--paquet", r"X:\p"]).contains("--paquet"));
        assert!(refus(&["parametres", "lister", "--paquet", r"X:\p"]).contains("--paquet"));
        assert!(refus(&["parametres", "lister", "--vite"]).contains("--vite"));
        assert!(refus(&["parametres", "lister", "--json=oui"]).contains("--json=oui"));
        assert!(refus(&["profil", "creer", "NEUF", "--paquet"]).contains("--paquet"));
        assert!(refus(&["parametres", "lister", "--config"]).contains("--config"));
    }
}
