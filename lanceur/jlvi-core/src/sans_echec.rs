//! Mode sans échec (idée de larpcity #1879, `1e91703c`) : lancer un profil avec les réglages les plus prudents, quand
//! une partie plante au démarrage, **sans modifier le profil**.
//!
//! [`profil_sans_echec`] rend une copie du profil en mémoire, jamais écrite sur le disque :
//! - **variables imposées** ([`VARIABLES_IMPOSEES`]) : pas de génération d'images (`LARP_FRAME_GENERATION=off`), pas de
//!   ray tracing (`LARP_RT=off`, lu par la couche dans `rt.rs`), une fenêtre plutôt que le plein écran
//!   (`LARP_DISPLAY_MODE=windowed`), les mods coupés (`LARP_NO_MODS=1`) et pas de correctifs ultralarges
//!   (`LARP_ULTRAWIDE=0`) ;
//! - **variables retirées** : le code tiers (variables `code_tiers` du catalogue, et `code_tiers` du profil), celles
//!   qui ne se changent qu'en mode avancé ([`edition::VARIABLES`], `avance`), celles que le catalogue ne connaît pas
//!   (posées en mode avancé), `LARP_MODS` et toute variable `LARP_EXP_…` (expérimentale) ;
//! - **gardées** : les autres variables du catalogue (image, commandes, jeu), `LARP_DATA_DIR`, `LARP_CACHE_DIR`,
//!   `LARP_MNK_BINDINGS` (les touches ne sont pas expérimentales), et tous les arguments.
//!
//! L'appelant n'ajoute pas les réglages de la machine (`jlvi.json`), qui pourraient remettre la génération d'images.
//! `LARP_RT` entre dans l'identité du manifeste chaud de la couche (`manifest.rs`, liste `KEPT`) : le premier démarrage
//! sans échec peut donc préparer des pipelines plus longtemps qu'une partie normale. Une partie sans échec n'entre pas
//! dans `parties.csv` : ses images par seconde ne se comparent pas à celles du profil.

use crate::edition;
use crate::profils::Profil;
use crate::textes::{texte, texte_avec};

/// Variables posées par le mode sans échec, à la place de celles du profil, dans cet ordre.
pub const VARIABLES_IMPOSEES: [(&str, &str); 5] = [
    ("LARP_FRAME_GENERATION", "off"),
    ("LARP_RT", "off"),
    ("LARP_DISPLAY_MODE", "windowed"),
    ("LARP_NO_MODS", "1"),
    ("LARP_ULTRAWIDE", "0"),
];

/// Variables gardées même si le catalogue ne les change qu'en mode avancé : tenues par JLVI, ou sans risque.
pub const VARIABLES_GARDEES: [&str; 3] = ["LARP_DATA_DIR", "LARP_CACHE_DIR", "LARP_MNK_BINDINGS"];

/// Variables qui chargent les mods de la couche : toujours retirées.
const VARIABLES_DES_MODS: [&str; 2] = ["LARP_MODS", "LARP_MODS_DIR"];

/// Début du nom des variables expérimentales de la couche.
const DEBUT_EXPERIMENTALE: &str = "LARP_EXP_";

/// Ce que le mode sans échec a changé pour cette partie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changements {
    /// Noms des variables du profil retirées, dans l'ordre du profil.
    pub retirees: Vec<String>,
    /// Le profil autorisait le code tiers : il ne l'autorise plus pour cette partie.
    pub code_tiers_coupe: bool,
}

impl Changements {
    /// Lignes qui disent le mode et ses changements (sortie de `jouer`, journal du lanceur).
    pub fn lignes(&self) -> Vec<String> {
        let imposees: Vec<String> = VARIABLES_IMPOSEES
            .iter()
            .map(|(nom, valeur)| format!("{nom}={valeur}"))
            .collect();
        let mut lignes = vec![
            texte("sans_echec.titre"),
            texte_avec("sans_echec.imposees", &[("liste", &imposees.join(", "))]),
        ];
        lignes.push(if self.retirees.is_empty() {
            texte("sans_echec.aucune_retiree")
        } else {
            texte_avec("sans_echec.retirees", &[("liste", &self.retirees.join(", "))])
        });
        if self.code_tiers_coupe {
            lignes.push(texte("sans_echec.code_tiers_coupe"));
        }
        lignes
    }
}

/// Copie du profil pour une partie sans échec, et ce qui a changé. Le profil donné n'est pas touché.
pub fn profil_sans_echec(profil: &Profil) -> (Profil, Changements) {
    let mut retirees = Vec::new();
    let mut variables = Vec::with_capacity(profil.variables.len() + VARIABLES_IMPOSEES.len());
    for (nom, valeur) in &profil.variables {
        // Une variable imposée est remplacée par sa valeur prudente, posée plus bas.
        if VARIABLES_IMPOSEES
            .iter()
            .any(|(imposee, _)| imposee.eq_ignore_ascii_case(nom))
        {
            continue;
        }
        if gardee(nom) {
            variables.push((nom.clone(), valeur.clone()));
        } else {
            retirees.push(nom.clone());
        }
    }
    variables.extend(
        VARIABLES_IMPOSEES
            .iter()
            .map(|(nom, valeur)| ((*nom).to_owned(), (*valeur).to_owned())),
    );
    let mut copie = profil.clone();
    copie.variables = variables;
    copie.code_tiers = None;
    let changements = Changements {
        retirees,
        code_tiers_coupe: profil.avec_code_tiers(),
    };
    (copie, changements)
}

/// La variable du profil reste pour une partie sans échec.
fn gardee(nom: &str) -> bool {
    if VARIABLES_GARDEES.contains(&nom) {
        return true;
    }
    if VARIABLES_DES_MODS.contains(&nom) || nom.to_ascii_uppercase().starts_with(DEBUT_EXPERIMENTALE) {
        return false;
    }
    edition::variable_connue(nom).is_some_and(|variable| !variable.avance && !variable.code_tiers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profils::{Famille, Paquet};

    fn profil(variables: &[(&str, &str)], code_tiers: bool) -> Profil {
        Profil {
            nom: "G7".to_owned(),
            libelle: "G7 keep".to_owned(),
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
            variables: variables
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
            arguments: [
                "run",
                r"{jeu}\game_scarlett_master.exe",
                "--execute",
                "--console",
                "series-s",
            ]
            .map(str::to_owned)
            .to_vec(),
            code_tiers: Some(code_tiers),
            notes: None,
        }
    }

    fn valeur<'a>(profil: &'a Profil, nom: &str) -> Option<&'a str> {
        profil.variables.iter().find(|(n, _)| n == nom).map(|(_, v)| v.as_str())
    }

    #[test]
    fn reglages_prudents_imposes_sans_toucher_au_profil() {
        let original = profil(
            &[
                ("LARP_DATA_DIR", "{donnees}"),
                ("LARP_CACHE_DIR", "{cache}"),
                ("LARP_FRAME_GENERATION", "2x"),
                ("LARP_UPSCALER", "dlss"),
                ("LARP_DISPLAY_MODE", "borderless"),
                ("LARP_PRIORITY_BOOST", "keep"),
                ("LARP_CORES", "fast"),
                ("LARP_PIPELINE_WAIT_MS", "4"),
                ("LARP_MFG_UNLOCKER", "1"),
                ("LARP_MODS", "1"),
                ("LARP_EXP_LOG_THREAD", "1"),
                ("LARP_RT", "hardware"),
                ("LARP_INCONNUE", "1"),
                ("LARP_MNK_BINDINGS", r"{donnees}\bindings.ini"),
            ],
            true,
        );
        let copie_avant = original.clone();
        let (sans_echec, changements) = profil_sans_echec(&original);
        assert_eq!(original, copie_avant, "le profil donné ne change pas");
        // Imposées, chacune une seule fois.
        for (nom, attendue) in VARIABLES_IMPOSEES {
            assert_eq!(valeur(&sans_echec, nom), Some(attendue), "{nom}");
            assert_eq!(
                sans_echec.variables.iter().filter(|(n, _)| n == nom).count(),
                1,
                "{nom}"
            );
        }
        // Gardées : catalogue hors mode avancé, et les variables tenues par JLVI ou sans risque.
        for (nom, attendue) in [
            ("LARP_DATA_DIR", "{donnees}"),
            ("LARP_CACHE_DIR", "{cache}"),
            ("LARP_UPSCALER", "dlss"),
            ("LARP_PRIORITY_BOOST", "keep"),
            ("LARP_MNK_BINDINGS", r"{donnees}\bindings.ini"),
        ] {
            assert_eq!(valeur(&sans_echec, nom), Some(attendue), "{nom}");
        }
        // Retirées : avancées, code tiers, mods, expérimentales, inconnues.
        assert_eq!(
            changements.retirees,
            [
                "LARP_CORES",
                "LARP_PIPELINE_WAIT_MS",
                "LARP_MFG_UNLOCKER",
                "LARP_MODS",
                "LARP_EXP_LOG_THREAD",
                "LARP_INCONNUE",
            ]
        );
        for nom in &changements.retirees {
            assert_eq!(valeur(&sans_echec, nom), None, "{nom}");
        }
        assert!(changements.code_tiers_coupe);
        assert!(!sans_echec.avec_code_tiers());
        // Le reste du profil est le même : paquet, dossiers, arguments.
        assert_eq!(sans_echec.paquet, original.paquet);
        assert_eq!(sans_echec.arguments, original.arguments);
        assert_eq!(
            (&sans_echec.donnees, &sans_echec.cache),
            (&original.donnees, &original.cache)
        );
    }

    #[test]
    fn lignes_du_mode_sans_echec() {
        let (_, changements) = profil_sans_echec(&profil(&[("LARP_CORES", "fast")], false));
        let lignes = changements.lignes();
        assert_eq!(lignes[0], texte("sans_echec.titre"));
        assert_eq!(
            lignes[1],
            texte_avec(
                "sans_echec.imposees",
                &[(
                    "liste",
                    "LARP_FRAME_GENERATION=off, LARP_RT=off, LARP_DISPLAY_MODE=windowed, LARP_NO_MODS=1, LARP_ULTRAWIDE=0"
                )]
            )
        );
        assert_eq!(lignes[2], texte_avec("sans_echec.retirees", &[("liste", "LARP_CORES")]));
        assert_eq!(lignes.len(), 3);
        let (_, rien) = profil_sans_echec(&profil(&[("LARP_UPSCALER", "dlss")], true));
        let lignes = rien.lignes();
        assert_eq!(lignes[2], texte("sans_echec.aucune_retiree"));
        assert_eq!(lignes[3], texte("sans_echec.code_tiers_coupe"));
    }

    #[test]
    fn variables_du_catalogue_avancees_ou_de_code_tiers_retirees() {
        // Chaque variable avancée ou de code tiers du catalogue est retirée, sauf celles gardées exprès.
        for variable in edition::VARIABLES {
            let nom = variable.nom;
            if VARIABLES_IMPOSEES.iter().any(|(n, _)| *n == nom) {
                continue;
            }
            let (copie, _) = profil_sans_echec(&profil(&[(nom, "1")], false));
            let gardee = valeur(&copie, nom).is_some();
            let attendue = VARIABLES_GARDEES.contains(&nom)
                || (!variable.avance && !variable.code_tiers && !VARIABLES_DES_MODS.contains(&nom));
            assert_eq!(gardee, attendue, "{nom}");
        }
    }
}
