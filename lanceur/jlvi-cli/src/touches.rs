//! `jlvi-launcher.exe touches …` : les touches du clavier et de la souris d'un profil ([`jlvi_core::touches`]).
//!
//! | Sous-commande | Ce qu'elle fait |
//! |---|---|
//! | `lister --profil X` | chaque action et chaque réglage avec sa valeur, groupe par groupe, la valeur du paquet quand elle diffère, puis les conflits et les problèmes du fichier ; rien n'est écrit |
//! | `lire --profil X [--cle K]` | le fichier en vigueur tel quel, ou la valeur d'une action ou d'un réglage ; rien n'est écrit |
//! | `modifier --profil X --cle K --valeur V` | pose une action (touches séparées par des virgules, ou `none`) ou un réglage |
//! | `defaut --profil X --cle K` ou `--tout` | remet une action, un réglage ou tout le fichier comme le paquet |
//! | `exporter --profil X [--fichier F.ini] [--remplacer]` | écrit le fichier en vigueur dans `F` (hors des dossiers protégés), ou sur la sortie |
//! | `importer --profil X --fichier F` | remplace les touches du profil par `F`, vérifié en entier avant toute écriture |
//! | `adapter --profil X --disposition azerty\|qwertz\|qwerty` | échange les lettres pour une disposition du clavier, une seule fois ; `qwerty` les remet comme dans le paquet |
//!
//! Les écritures vont dans `<racine>\touches\<PROFIL>.ini` seulement, après [`crate::verifier_ecritures`] (racine et
//! sous-dossiers, dont `touches`) puis les contrôles du module du cœur (instantané, écriture atomique). Codes de
//! sortie : 0 réussite, 1 lecture ou écriture impossible, 2 ligne de commande ou valeur refusée (action, touche ou
//! valeur inconnue, hors bornes), 3 refus (administrateur, chemin protégé, lien ou jonction, fichier importé
//! invalide) : rien n'est écrit.

use std::path::{Path, PathBuf};

use jlvi_core::gardes;
use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::touches::{self, Changement, Disposition, Echec, Ecriture, GenreEchec, Groupe};

use crate::analyse::{Commande, LigneDeCommande};
use crate::{Arret, CODE_SUCCES, Sorties, Systeme, charger_config, choisir_profil, verifier_ecritures};

/// Sous-commande de `touches`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SousCommande {
    Lister,
    Lire,
    Modifier,
    Defaut,
    Exporter,
    Importer,
    Adapter,
}

impl SousCommande {
    fn depuis(nom: &str) -> Option<Self> {
        Some(match nom {
            "lister" => Self::Lister,
            "lire" => Self::Lire,
            "modifier" => Self::Modifier,
            "defaut" => Self::Defaut,
            "exporter" => Self::Exporter,
            "importer" => Self::Importer,
            "adapter" => Self::Adapter,
            _ => return None,
        })
    }

    fn nom(self) -> &'static str {
        match self {
            Self::Lister => "lister",
            Self::Lire => "lire",
            Self::Modifier => "modifier",
            Self::Defaut => "defaut",
            Self::Exporter => "exporter",
            Self::Importer => "importer",
            Self::Adapter => "adapter",
        }
    }

    /// Options à valeur que la sous-commande accepte (en plus de `--profil` et `--config`).
    fn accepte(self, option: &str) -> bool {
        matches!(
            (self, option),
            (Self::Lire | Self::Modifier | Self::Defaut, "--cle")
                | (Self::Modifier, "--valeur")
                | (Self::Defaut, "--tout")
                | (Self::Exporter | Self::Importer, "--fichier")
                | (Self::Exporter, "--remplacer")
                | (Self::Adapter, "--disposition")
        )
    }
}

/// Une commande `touches` lue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Demande {
    pub(crate) sous: SousCommande,
    pub(crate) profil: Option<String>,
    pub(crate) cle: Option<String>,
    pub(crate) valeur: Option<String>,
    pub(crate) tout: bool,
    pub(crate) fichier: Option<PathBuf>,
    pub(crate) remplacer: bool,
    pub(crate) disposition: Option<String>,
}

/// Nom de la commande de ce module.
pub(crate) const COMMANDE: &str = "touches";

/// Lit `touches …` ; `None` si la commande n'est pas `touches` ([`COMMANDE`]).
pub(crate) fn analyser(
    premier: &str,
    arguments: &[String],
    config: Option<PathBuf>,
) -> Option<Result<LigneDeCommande, Arret>> {
    (premier == COMMANDE).then(|| analyser_touches(arguments, config))
}

fn analyser_touches(arguments: &[String], mut config: Option<PathBuf>) -> Result<LigneDeCommande, Arret> {
    let nom = arguments.first().map(String::as_str).unwrap_or_default();
    if matches!(nom, "--aide" | "-h" | "--help" | "/?") {
        return Ok(LigneDeCommande {
            commande: Commande::Aide,
            config,
        });
    }
    let sous = SousCommande::depuis(nom).ok_or_else(|| {
        Arret::ligne(texte_avec(
            "cli.touches.sous_commande",
            &[("valeur", if nom.is_empty() { "—" } else { nom })],
        ))
    })?;
    let mut demande = Demande {
        sous,
        profil: None,
        cle: None,
        valeur: None,
        tout: false,
        fichier: None,
        remplacer: false,
        disposition: None,
    };
    let commande = format!("touches {}", sous.nom());
    let mut reste = arguments[1..].iter();
    while let Some(argument) = reste.next() {
        if matches!(argument.as_str(), "--aide" | "-h" | "--help" | "/?") {
            return Ok(LigneDeCommande {
                commande: Commande::Aide,
                config,
            });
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
            "--config" => config = Some(PathBuf::from(valeur()?)),
            "--profil" => demande.profil = Some(valeur()?),
            "--tout" | "--remplacer" if sous.accepte(option) && collee.is_none() => {
                if option == "--tout" {
                    demande.tout = true;
                } else {
                    demande.remplacer = true;
                }
            }
            "--cle" if sous.accepte(option) => demande.cle = Some(valeur()?),
            "--valeur" if sous.accepte(option) => demande.valeur = Some(valeur()?),
            "--fichier" if sous.accepte(option) => demande.fichier = Some(PathBuf::from(valeur()?)),
            "--disposition" if sous.accepte(option) => demande.disposition = Some(valeur()?),
            _ if option.starts_with('-') && option.len() > 1 => {
                return Err(Arret::ligne(texte_avec(
                    "cli.option_inconnue",
                    &[("commande", &commande), ("option", argument)],
                )));
            }
            _ => {
                return Err(Arret::ligne(texte_avec(
                    "cli.argument_en_trop",
                    &[("commande", &commande), ("valeur", argument)],
                )));
            }
        }
    }
    let manque = |option: &str| {
        Arret::ligne(texte_avec(
            "cli.touches.option_manquante",
            &[("option", option), ("commande", sous.nom())],
        ))
    };
    match sous {
        SousCommande::Modifier if demande.cle.is_none() => return Err(manque("--cle")),
        SousCommande::Modifier if demande.valeur.is_none() => return Err(manque("--valeur")),
        SousCommande::Defaut if demande.cle.is_none() == !demande.tout => return Err(manque("--cle ou --tout")),
        SousCommande::Importer if demande.fichier.is_none() => return Err(manque("--fichier")),
        SousCommande::Adapter if demande.disposition.is_none() => return Err(manque("--disposition")),
        _ => {}
    }
    Ok(LigneDeCommande {
        commande: Commande::Touches(demande),
        config,
    })
}

/// Code de sortie d'un échec du module du cœur.
fn arret(echec: Echec) -> Arret {
    match echec.genre {
        GenreEchec::Valeur => Arret::ligne(echec.message),
        GenreEchec::Refus => Arret::refus(echec.message),
        GenreEchec::Erreur => Arret::erreur(echec.message),
    }
}

/// Exécute une commande `touches`.
pub(crate) fn executer(
    demande: &Demande,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let config = charger_config(config, systeme)?;
    let profil = choisir_profil(&config, demande.profil.as_deref())?;
    let jeu = profil.dossier_jeu().ok();
    match demande.sous {
        SousCommande::Lister => {
            let etat = touches::lire(&profil, &config.racine).map_err(arret)?;
            lister(sorties, &profil, &etat);
            return Ok(CODE_SUCCES);
        }
        SousCommande::Lire => {
            let etat = touches::lire(&profil, &config.racine).map_err(arret)?;
            match &demande.cle {
                Some(cle) => sorties.ligne(&valeur_de(&etat.courant, cle)?),
                None => sorties.ligne(etat.courant.texte().trim_end_matches(['\r', '\n'])),
            }
            return Ok(CODE_SUCCES);
        }
        SousCommande::Exporter if demande.fichier.is_none() => {
            let etat = touches::lire(&profil, &config.racine).map_err(arret)?;
            sorties.ligne(etat.courant.texte().trim_end_matches(['\r', '\n']));
            return Ok(CODE_SUCCES);
        }
        _ => {}
    }
    // Écritures : racine et sous-dossiers vérifiés d'abord, comme pour toute commande qui écrit (S1, S7).
    verifier_ecritures(&config, &profil, jeu.as_deref())?;
    let proteges = gardes::proteges_des_donnees(&profil, &config, jeu.as_deref());
    let ecriture = Ecriture {
        racine: &config.racine,
        profil: &profil,
        proteges: &proteges,
    };
    let changement = match demande.sous {
        SousCommande::Exporter => {
            let fichier = demande.fichier.as_deref().unwrap_or(Path::new(""));
            let ecrit = touches::exporter_vers(&ecriture, fichier, demande.remplacer).map_err(arret)?;
            sorties.ligne(&texte_avec(
                "touches.ecrit.exporte",
                &[("profil", &profil.nom), ("fichier", &ecrit.display().to_string())],
            ));
            return Ok(CODE_SUCCES);
        }
        SousCommande::Modifier => Changement::Poser {
            cle: demande.cle.clone().unwrap_or_default(),
            valeur: demande.valeur.clone().unwrap_or_default(),
        },
        SousCommande::Defaut => match &demande.cle {
            Some(cle) => Changement::Defaut { cle: cle.clone() },
            None => Changement::ToutDefaut,
        },
        SousCommande::Importer => {
            let fichier = demande.fichier.as_deref().unwrap_or(Path::new(""));
            let contenu = touches::lire_fichier(fichier).map_err(arret)?.texte();
            Changement::Importer { contenu }
        }
        SousCommande::Adapter => {
            let demandee = demande.disposition.as_deref().unwrap_or_default();
            match Disposition::depuis(demandee) {
                Some(disposition) => Changement::Adapter(disposition),
                None => {
                    return Err(Arret::ligne(texte_avec(
                        "touches.refus.disposition",
                        &[("valeur", demandee)],
                    )));
                }
            }
        }
        SousCommande::Lister | SousCommande::Lire => unreachable!("lecture traitée plus haut"),
    };
    let compte = touches::appliquer(&ecriture, &changement).map_err(arret)?;
    sorties.ligne(&compte.message);
    if !compte.inchange {
        sorties.ligne(&texte("touches.ecrit.prochaine_partie"));
    }
    Ok(CODE_SUCCES)
}

/// Valeur d'une action ou d'un réglage du fichier, telle que la couche la lit.
fn valeur_de(fichier: &touches::Fichier, cle: &str) -> Result<String, Arret> {
    if let Some(action) = touches::action_nommee(cle) {
        return Ok(fichier.touches_de(action).texte());
    }
    if let Some(reglage) = touches::reglage_nomme(cle) {
        return Ok(fichier.valeur_de(reglage).0);
    }
    Err(Arret::ligne(texte_avec("touches.refus.cle_inconnue", &[("cle", cle)])))
}

/// `touches lister` : fichier, base, puis chaque groupe, les conflits et les problèmes.
fn lister(sorties: &mut Sorties<'_>, profil: &jlvi_core::profils::Profil, etat: &touches::Etat) {
    sorties.ligne(&texte_avec("cli.touches.titre", &[("profil", &profil.nom)]));
    let fichier = etat.fichier.display().to_string();
    let cle = if etat.personnalise {
        "touches.fichier.personnalise"
    } else {
        "touches.fichier.paquet"
    };
    sorties.detail(&texte_avec(cle, &[("profil", &profil.nom), ("fichier", &fichier)]));
    sorties.detail(&etat.base.description());
    for remarque in touches::remarques_du_profil(profil) {
        sorties.detail(&remarque);
    }
    let base = &etat.base.fichier;
    for groupe in Groupe::TOUS {
        sorties.ligne(&texte_avec(
            "cli.touches.groupe",
            &[("libelle", &touches::libelle_groupe(groupe))],
        ));
        for action in touches::ACTIONS.iter().filter(|a| a.groupe == groupe) {
            let valeur = etat.courant.touches_de(action).texte();
            let paquet = base.touches_de(action).texte();
            sorties.detail(&ligne(
                action.cle,
                &valeur,
                &touches::libelle_action(action.cle),
                &paquet,
            ));
        }
        for reglage in touches::REGLAGES.iter().filter(|r| r.groupe == groupe) {
            let (valeur, _) = etat.courant.valeur_de(reglage);
            let (paquet, _) = base.valeur_de(reglage);
            let mut texte_ligne = ligne(reglage.cle, &valeur, &touches::libelle_reglage(reglage.cle), &paquet);
            if let touches::Genre::Choix { valeurs, .. } = reglage.genre {
                texte_ligne.push_str(" · ");
                texte_ligne.push_str(&texte_avec("cli.touches.permis", &[("liste", &valeurs.join(", "))]));
            }
            sorties.detail(&texte_ligne);
        }
    }
    let conflits = etat.conflits();
    if !conflits.is_empty() {
        sorties.ligne(&texte("cli.touches.conflits"));
        for conflit in conflits {
            sorties.detail(&conflit.message());
        }
    }
    let problemes = etat.problemes();
    if !problemes.is_empty() {
        sorties.ligne(&texte("cli.touches.problemes"));
        for probleme in problemes {
            sorties.detail(&probleme.message());
        }
    }
}

fn ligne(cle: &str, valeur: &str, libelle: &str, paquet: &str) -> String {
    if valeur == paquet {
        texte_avec(
            "cli.touches.ligne",
            &[("cle", cle), ("valeur", valeur), ("libelle", libelle)],
        )
    } else {
        texte_avec(
            "cli.touches.ligne_modifiee",
            &[
                ("cle", cle),
                ("valeur", valeur),
                ("libelle", libelle),
                ("defaut", paquet),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CODE_LIGNE_DE_COMMANDE;

    fn lire(liste: &[&str]) -> Result<LigneDeCommande, Arret> {
        let arguments: Vec<String> = liste.iter().map(|argument| (*argument).to_owned()).collect();
        crate::analyse::analyser(&arguments)
    }

    #[test]
    fn sous_commandes_et_options() {
        let ligne = lire(&[
            "touches",
            "modifier",
            "--profil",
            "G7",
            "--cle=MoveUp",
            "--valeur",
            "Z, Up",
        ])
        .unwrap();
        let Commande::Touches(demande) = ligne.commande else {
            panic!("commande touches attendue");
        };
        assert_eq!(demande.sous, SousCommande::Modifier);
        assert_eq!(demande.profil.as_deref(), Some("G7"));
        assert_eq!(demande.cle.as_deref(), Some("MoveUp"));
        assert_eq!(demande.valeur.as_deref(), Some("Z, Up"));
        let ligne = lire(&["--config", r"C:\Jeux\JLVI", "touches", "defaut", "--tout"]).unwrap();
        assert_eq!(ligne.config, Some(PathBuf::from(r"C:\Jeux\JLVI")));
        assert!(matches!(ligne.commande, Commande::Touches(Demande { tout: true, .. })));
        for refusee in [
            &["touches"][..],
            &["touches", "effacer"],
            &["touches", "modifier", "--cle", "MoveUp"],
            &["touches", "modifier", "--valeur", "W"],
            &["touches", "defaut"],
            &["touches", "defaut", "--cle", "A", "--tout"],
            &["touches", "lister", "--valeur", "W"],
            &["touches", "importer"],
            &["touches", "adapter"],
            &["touches", "lister", "en-trop"],
            &["touches", "exporter", "--remplacer=oui"],
        ] {
            let arret = lire(refusee).unwrap_err();
            assert_eq!(arret.code, CODE_LIGNE_DE_COMMANDE, "{refusee:?}");
            assert!(!arret.message.contains("texte manquant"), "{}", arret.message);
        }
        assert!(matches!(lire(&["touches", "--aide"]).unwrap().commande, Commande::Aide));
    }
}
