//! Commandes des testeurs du PortWatch Lab :
//! - `protocole-lab [--profil X] [--rt on|off] [--upscaler dlss|fsr|xess]` : vérifie le protocole du Lab pour le profil
//!   ([`jlvi_core::protocole_lab`]) ; avec `--rt`, applique d'abord le préréglage du Lab (une écriture du profil, avec
//!   instantané, par [`jlvi_core::edition::Edition`]). Code 0 si le profil est conforme, 3 sinon ;
//! - `rapport-lab [<journal>] [--profil X]` : le rapport du Lab d'un journal de partie, par défaut le dernier du profil
//!   ([`jlvi_core::rapport_lab`]), en anglais, prêt à copier. Rien n'est envoyé nulle part ;
//! - `preparation-lab [--profil X]` : vérification en lecture seule avant de tester ([`jlvi_core::preparation_lab`]).
//!   Code 0 si tout est prêt, 3 s'il reste quelque chose à faire.

use std::path::{Path, PathBuf};

use jlvi_core::edition::Edition;
use jlvi_core::journal;
use jlvi_core::machine::recherche;
use jlvi_core::preparation_lab::{self, Etat};
use jlvi_core::profils::Profil;
use jlvi_core::protocole_lab::{self, ModeRt, UpscalerLab};
use jlvi_core::rapport_lab::{self, Contexte};
use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::version_affichee;

use crate::analyse::{Commande, LigneDeCommande};
use crate::{
    Arret, CODE_REFUS, CODE_SUCCES, DOSSIER_JOURNAUX, Sorties, Systeme, charger_config, chemin_config, choisir_profil,
};

/// Ce que demande une commande du Lab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Demande {
    Protocole {
        profil: Option<String>,
        rt: Option<ModeRt>,
        upscaler: Option<UpscalerLab>,
    },
    Rapport {
        profil: Option<String>,
        journal: Option<PathBuf>,
    },
    Preparation {
        profil: Option<String>,
    },
}

/// Les trois commandes du Lab, dans l'ordre de l'aide.
pub(crate) const COMMANDES: [&str; 3] = ["protocole-lab", "rapport-lab", "preparation-lab"];

/// Lit `protocole-lab`, `rapport-lab` et `preparation-lab` ([`COMMANDES`]) ; `None` pour une autre commande.
pub(crate) fn analyser(
    premier: &str,
    arguments: &[String],
    config: Option<PathBuf>,
) -> Option<Result<LigneDeCommande, Arret>> {
    if !COMMANDES.contains(&premier) {
        return None;
    }
    Some(analyser_lab(premier, arguments, config))
}

fn analyser_lab(premier: &str, arguments: &[String], mut config: Option<PathBuf>) -> Result<LigneDeCommande, Arret> {
    let mut profil = None;
    let mut rt = None;
    let mut upscaler = None;
    let mut positionnels: Vec<String> = Vec::new();
    let mut reste = arguments.iter();
    while let Some(argument) = reste.next() {
        if matches!(argument.as_str(), "--aide" | "-h" | "--help" | "/?") {
            return Ok(LigneDeCommande {
                commande: Commande::Aide,
                config,
            });
        }
        let (option, collee) = match argument.split_once('=') {
            Some((option, valeur)) if option.starts_with("--") => (option, Some(valeur.to_owned())),
            _ => (argument.as_str(), None),
        };
        let mut valeur = || -> Result<String, Arret> {
            collee
                .clone()
                .or_else(|| reste.next().cloned())
                .filter(|valeur| !valeur.is_empty())
                .ok_or_else(|| Arret::ligne(texte_avec("cli.option_sans_valeur", &[("option", option)])))
        };
        match option {
            "--config" => config = Some(PathBuf::from(valeur()?)),
            "--profil" => profil = Some(valeur()?),
            "--rt" if premier == "protocole-lab" => {
                let texte_rt = valeur()?;
                rt = Some(
                    ModeRt::depuis(&texte_rt)
                        .ok_or_else(|| Arret::ligne(texte_avec("cli.lab.rt_inconnu", &[("valeur", &texte_rt)])))?,
                );
            }
            "--upscaler" if premier == "protocole-lab" => {
                let texte_upscaler = valeur()?;
                upscaler = Some(UpscalerLab::depuis(&texte_upscaler).ok_or_else(|| {
                    Arret::ligne(texte_avec("cli.lab.upscaler_inconnu", &[("valeur", &texte_upscaler)]))
                })?);
            }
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
    let demande = match premier {
        "protocole-lab" => {
            if let Some(premier_positionnel) = positionnels.first() {
                return Err(en_trop(premier_positionnel));
            }
            if upscaler.is_some() && rt.is_none() {
                return Err(Arret::ligne(texte("cli.lab.upscaler_sans_rt")));
            }
            Demande::Protocole { profil, rt, upscaler }
        }
        "rapport-lab" => match positionnels.as_slice() {
            [] => Demande::Rapport { profil, journal: None },
            [journal] => Demande::Rapport {
                profil,
                journal: Some(PathBuf::from(journal)),
            },
            [_, suivant, ..] => return Err(en_trop(suivant)),
        },
        _ => {
            if let Some(premier_positionnel) = positionnels.first() {
                return Err(en_trop(premier_positionnel));
            }
            Demande::Preparation { profil }
        }
    };
    Ok(LigneDeCommande {
        commande: Commande::Lab(demande),
        config,
    })
}

/// Exécute une commande du Lab.
pub(crate) fn executer(
    demande: &Demande,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    match demande {
        Demande::Protocole { profil, rt, upscaler } => {
            protocole(profil.as_deref(), *rt, *upscaler, config, systeme, sorties)
        }
        Demande::Rapport { profil, journal } => {
            rapport(profil.as_deref(), journal.as_deref(), config, systeme, sorties)
        }
        Demande::Preparation { profil } => preparation(profil.as_deref(), config, systeme, sorties),
    }
}

fn protocole(
    nom: Option<&str>,
    rt: Option<ModeRt>,
    upscaler: Option<UpscalerLab>,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let reglages = charger_config(config, systeme)?;
    let profil = choisir_profil(&reglages, nom)?;
    if let Some(rt) = rt {
        let fichier = chemin_config(config, systeme).ok_or_else(|| Arret::ligne(texte("cli.config_introuvable")))?;
        let mut edition = Edition::ouvrir(&fichier).map_err(|echec| Arret::erreur(echec.message))?;
        let compte = protocole_lab::appliquer(&mut edition, &profil.nom, rt, upscaler).map_err(|echec| Arret {
            code: if echec.genre == jlvi_core::edition::GenreEchec::Refus {
                CODE_REFUS
            } else {
                crate::CODE_ERREUR
            },
            message: echec.message,
        })?;
        let cle = if compte.inchange() {
            "protocole_lab.inchange"
        } else {
            "protocole_lab.applique"
        };
        sorties.ligne(&texte_avec(cle, &[("valeur", &rt.libelle()), ("profil", &profil.nom)]));
        for avertissement in &compte.avertissements {
            sorties.detail(avertissement);
        }
    }
    // Relu après l'écriture : la vérification porte sur le profil tel qu'il est maintenant.
    let reglages = charger_config(config, systeme)?;
    let profil = choisir_profil(&reglages, Some(&profil.nom))?;
    let verification = protocole_lab::verifier_profil(&profil, &reglages);
    let mut lignes = verification.lignes().into_iter();
    if let Some(titre) = lignes.next() {
        sorties.ligne(&titre);
    }
    for ligne in lignes {
        sorties.detail(&ligne);
    }
    Ok(if verification.conforme { CODE_SUCCES } else { CODE_REFUS })
}

/// Le dernier journal de partie du profil dans le dossier des journaux, d'après l'heure de son nom.
fn dernier_journal(journaux: &Path, profil: &Profil) -> Option<PathBuf> {
    let prefixe = profil.prefixe().to_ascii_lowercase();
    let mut dernier: Option<(PathBuf, journal::NomJournalPartie)> = None;
    for entree in std::fs::read_dir(journaux).ok()?.flatten() {
        let nom = entree.file_name().to_string_lossy().into_owned();
        if !journal::nom_de_journal_permis(&nom) {
            continue;
        }
        let Some(lu) = journal::lire_nom_journal_partie(&nom) else {
            continue;
        };
        if lu.profil.to_ascii_lowercase() != prefixe {
            continue;
        }
        let plus_recent = dernier
            .as_ref()
            .is_none_or(|(_, d)| (d.horodatage, d.rang) < (lu.horodatage, lu.rang));
        if plus_recent {
            dernier = Some((entree.path(), lu));
        }
    }
    dernier.map(|(chemin, _)| chemin)
}

fn rapport(
    nom: Option<&str>,
    journal: Option<&Path>,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    // Le profil donne la version de la couche et le dossier des journaux ; un journal donné se lit sans lui.
    let reglages = charger_config(config, systeme).ok();
    let profil = match (&reglages, journal, nom) {
        (Some(reglages), _, Some(nom)) => Some(choisir_profil(reglages, Some(nom))?),
        (Some(reglages), None, None) => Some(choisir_profil(reglages, None)?),
        (Some(reglages), Some(_), None) => choisir_profil(reglages, None).ok(),
        (None, _, _) => None,
    };
    let chemin = match journal {
        Some(journal) => journal.to_path_buf(),
        None => {
            let (Some(reglages), Some(profil)) = (&reglages, &profil) else {
                return Err(Arret::ligne(texte("cli.config_introuvable")));
            };
            let journaux = reglages.racine.join(DOSSIER_JOURNAUX);
            dernier_journal(&journaux, profil).ok_or_else(|| {
                Arret::erreur(texte_avec(
                    "cli.lab.aucun_journal",
                    &[("dossier", &journaux.display().to_string())],
                ))
            })?
        }
    };
    let nom_journal = chemin.file_name().map_or_else(
        || chemin.display().to_string(),
        |nom| nom.to_string_lossy().into_owned(),
    );
    let contexte = Contexte {
        version_couche: profil
            .as_ref()
            .and_then(|profil| recherche::version_du_paquet(Path::new(&profil.paquet.dossier))),
        version_lanceur: version_affichee(),
        pc: rapport_lab::pc_en_une_ligne(),
        protocole: None,
        vraies_ips: None,
        journal: nom_journal.clone(),
    };
    let rapport = rapport_lab::rapport_du_journal(&chemin, &contexte)
        .map_err(|erreur| Arret::erreur(erreur.texte(&chemin.display().to_string())))?;
    sorties.ligne(&texte_avec("cli.lab.rapport_titre", &[("journal", &nom_journal)]));
    sorties.ligne("");
    sorties.ligne(&rapport.texte);
    Ok(CODE_SUCCES)
}

fn preparation(
    nom: Option<&str>,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let reglages = charger_config(config, systeme).ok();
    let profil = match (&reglages, nom) {
        (Some(reglages), Some(nom)) => Some(choisir_profil(reglages, Some(nom))?),
        (Some(reglages), None) => choisir_profil(reglages, None).ok(),
        (None, _) => None,
    };
    let constats = preparation_lab::relever(profil.as_ref(), reglages.as_ref());
    let points = preparation_lab::juger(&constats);
    sorties.ligne(&texte("preparation_lab.titre"));
    sorties.ligne(&texte("preparation_lab.aide"));
    for ligne in preparation_lab::lignes(&points) {
        sorties.detail(&ligne);
    }
    Ok(if points.iter().any(|point| point.etat == Etat::AFaire) {
        CODE_REFUS
    } else {
        CODE_SUCCES
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lire(arguments: &[&str]) -> Result<LigneDeCommande, Arret> {
        let arguments: Vec<String> = arguments.iter().map(|a| (*a).to_owned()).collect();
        analyser(&arguments[0], &arguments[1..], None).expect("commande du Lab")
    }

    #[test]
    fn lignes_de_commande_du_lab() {
        assert_eq!(
            lire(&["protocole-lab", "--profil", "G7", "--rt", "off", "--upscaler=xess"])
                .unwrap()
                .commande,
            Commande::Lab(Demande::Protocole {
                profil: Some("G7".into()),
                rt: Some(ModeRt::Coupe),
                upscaler: Some(UpscalerLab::Xess),
            })
        );
        assert_eq!(
            lire(&["protocole-lab"]).unwrap().commande,
            Commande::Lab(Demande::Protocole {
                profil: None,
                rt: None,
                upscaler: None
            })
        );
        assert_eq!(
            lire(&["rapport-lab", r"X:\JLVI\journaux\G7-20261213-100000.log"])
                .unwrap()
                .commande,
            Commande::Lab(Demande::Rapport {
                profil: None,
                journal: Some(PathBuf::from(r"X:\JLVI\journaux\G7-20261213-100000.log")),
            })
        );
        assert_eq!(
            lire(&["preparation-lab", "--profil=G7"]).unwrap().commande,
            Commande::Lab(Demande::Preparation {
                profil: Some("G7".into())
            })
        );
        let ligne = lire(&["rapport-lab", "--config", r"X:\JLVI"]).unwrap();
        assert_eq!(ligne.config, Some(PathBuf::from(r"X:\JLVI")));
        assert!(analyser("profils", &[], None).is_none());
    }

    #[test]
    fn refus_de_la_ligne_de_commande() {
        for (arguments, morceau) in [
            (&["protocole-lab", "--rt", "peut-etre"][..], "peut-etre"),
            (&["protocole-lab", "--rt", "on", "--upscaler", "dittosr"][..], "dittosr"),
            (&["protocole-lab", "--upscaler", "dlss"][..], "--rt"),
            (&["rapport-lab", "a.log", "b.log"][..], "b.log"),
            (&["preparation-lab", "--rt", "on"][..], "--rt"),
            (&["preparation-lab", "x"][..], "x"),
        ] {
            let arret = lire(arguments).unwrap_err();
            assert_eq!(arret.code, crate::CODE_LIGNE_DE_COMMANDE, "{arguments:?}");
            assert!(arret.message.contains(morceau), "{arguments:?} : {}", arret.message);
        }
    }

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "cli.aide.protocole_lab",
            "cli.aide.rapport_lab",
            "cli.aide.preparation_lab",
            "cli.lab.rt_inconnu",
            "cli.lab.upscaler_inconnu",
            "cli.lab.upscaler_sans_rt",
            "cli.lab.aucun_journal",
            "cli.lab.rapport_titre",
            "protocole_lab.applique",
            "protocole_lab.inchange",
            "preparation_lab.titre",
            "preparation_lab.aide",
        ] {
            assert!(jlvi_core::textes::existe(cle), "clé absente : {cle}");
        }
    }
}
