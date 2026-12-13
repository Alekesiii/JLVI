//! Commandes `machine` et `configurer` (jalon 214) : relevé de ce PC, puis configuration recommandée écrite dans
//! `jlvi.json` seulement après confirmation.
//!
//! Tout passe par la bibliothèque : [`jlvi_core::machine`] pour le relevé, [`jlvi_core::recommandation`] pour la
//! recommandation ([`recommandation::proposer`]) et l'écriture ([`recommandation::ecrire_proposition`]), que la
//! fenêtre appelle de la même façon. Le relevé, l'élévation et la réponse de l'utilisateur viennent du [`Poste`],
//! que les tests remplacent par une machine inventée et une réponse donnée.

use std::path::{Path, PathBuf};

use jlvi_core::config;
use jlvi_core::recommandation::{self, Ecriture};
use jlvi_core::textes::{texte, texte_avec};

use crate::{Arret, CODE_SUCCES, DOSSIER_JOURNAUX, Poste, SOUS_DOSSIERS_ECRITS, Sorties, Systeme, noter};

/// `machine [--json]` : le relevé de ce PC, en lecture seule.
pub(crate) fn machine(json: bool, poste: &Poste<'_>, sorties: &mut Sorties<'_>) -> Result<u8, Arret> {
    let machine = (poste.relever_machine)();
    if json {
        sorties.ligne(&machine.vers_json());
        return Ok(CODE_SUCCES);
    }
    sorties.ligne(&texte("machine.titre"));
    for ligne in machine.lignes() {
        sorties.detail(&texte_avec(
            "cli.ligne_diagnostic",
            &[("libelle", &ligne.libelle), ("valeur", &ligne.valeur)],
        ));
    }
    Ok(CODE_SUCCES)
}

/// `configurer [--oui] [--remplacer]` : relève ce PC, montre la configuration recommandée avec ses raisons et le
/// `jlvi.json` qui en découle, puis l'écrit après confirmation (ou d'office avec `--oui`), de façon atomique.
///
/// Refus (code 3), rien n'étant écrit : `jlvi.json` existe déjà sans `--remplacer`, la racine, l'un de ses sous-dossiers
/// ou le dossier de `jlvi.json` touche un dossier protégé ([`recommandation::verifier_ecritures`]), ou l'utilisateur ne
/// confirme pas. L'administrateur est refusé avant, au début d'[`crate::executer`] (S2). Erreur (code 1) : écriture impossible.
pub(crate) fn configurer(
    oui: bool,
    remplacer: bool,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    poste: &Poste<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let fichier = fichier_config(config, systeme)?;
    let machine = (poste.relever_machine)();
    let proposition = recommandation::proposer(&fichier, machine).map_err(|erreur| Arret::refus(erreur.texte()))?;

    sorties.ligne(&texte("recommandation.titre"));
    sorties.ligne(&texte("machine.titre"));
    for ligne in proposition.machine.lignes() {
        sorties.detail(&texte_avec(
            "cli.ligne_diagnostic",
            &[("libelle", &ligne.libelle), ("valeur", &ligne.valeur)],
        ));
    }
    for ligne in proposition.recommandation.lignes() {
        match ligne.strip_prefix("  ") {
            Some(detail) => sorties.detail(detail),
            None => sorties.ligne(&ligne),
        }
    }
    let fichier_texte = fichier.display().to_string();
    sorties.ligne(&texte_avec("cli.configurer.fichier", &[("fichier", &fichier_texte)]));
    let json = proposition
        .config
        .vers_json()
        .map_err(|erreur| Arret::erreur(erreur.texte()))?;
    sorties.detail(json.trim_end());

    if proposition.existe && !remplacer {
        return Err(Arret::refus(texte_avec(
            "cli.configurer.existe",
            &[("fichier", &fichier_texte)],
        )));
    }
    // Avant toute question et toute écriture : la racine, ses sous-dossiers et le dossier de jlvi.json, d'après les
    // chemins finals, contre les dossiers des autres lanceurs, les jeux et les paquets trouvés (S1, S7).
    recommandation::verifier_ecritures(&proposition, &SOUS_DOSSIERS_ECRITS).map_err(|refus| {
        Arret::refus(match refus.texte_aide() {
            Some(aide) => format!("{}\n{aide}", refus.message),
            None => refus.message,
        })
    })?;
    if !oui {
        sorties.ligne(&texte("cli.configurer.question"));
        let confirme = (poste.repondre)()
            .is_some_and(|reponse| matches!(reponse.trim().to_lowercase().as_str(), "o" | "oui" | "y" | "yes"));
        if !confirme {
            return Err(Arret::refus(texte("cli.configurer.rien_ecrit")));
        }
    }
    let ecriture = recommandation::ecrire_proposition(&proposition, remplacer).map_err(|erreur| {
        if erreur.cle() == "refus.config_existe" {
            Arret::refus(erreur.texte())
        } else {
            Arret::erreur(erreur.texte())
        }
    })?;
    let cle = match ecriture {
        Ecriture::Creee => "cli.configurer.ecrite",
        Ecriture::Remplacee => "cli.configurer.remplacee",
    };
    let action = texte_avec(cle, &[("fichier", &fichier_texte)]);
    sorties.ligne(&action);
    noter(sorties, &proposition.config.racine.join(DOSSIER_JOURNAUX), &action);
    Ok(CODE_SUCCES)
}

/// Le `jlvi.json` à écrire : `--config` (fichier, ou dossier qui le contient), sinon l'emplacement habituel, rendu
/// absolu sans rien lire d'autre que la nature du chemin donné. Un chemin qui n'existe pas encore et ne finit pas
/// par `.json` est un dossier à créer : `configurer --config D:\JLVI` écrit `D:\JLVI\jlvi.json`.
fn fichier_config(config: Option<&Path>, systeme: &Systeme<'_>) -> Result<PathBuf, Arret> {
    let mut fichier = config
        .map(Path::to_path_buf)
        .or_else(|| systeme.config_par_defaut.clone())
        .ok_or_else(|| Arret::ligne(texte("cli.config_introuvable")))?;
    let dossier_a_creer = !fichier.exists()
        && fichier
            .extension()
            .is_none_or(|extension| !extension.eq_ignore_ascii_case("json"));
    if fichier.is_dir() || dossier_a_creer {
        fichier.push(config::NOM_FICHIER_CONFIG);
    }
    Ok(std::path::absolute(&fichier).unwrap_or(fichier))
}

#[cfg(test)]
mod tests {
    use jlvi_core::textes::existe;

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "machine.titre",
            "recommandation.titre",
            "cli.ligne_diagnostic",
            "cli.configurer.fichier",
            "cli.configurer.existe",
            "cli.configurer.question",
            "cli.configurer.rien_ecrit",
            "cli.configurer.ecrite",
            "cli.configurer.remplacee",
            "cli.config_introuvable",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }
}
