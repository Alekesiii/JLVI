//! Rattrapage des parties restées sans bilan : la console de `jlvi-launcher.exe` a été fermée pendant la partie. Le
//! jeu a continué (S11), mais ni sa fin, ni son bilan, ni sa ligne de `parties.csv` n'ont été faits.
//!
//! Le rattrapage est fait au début de chaque `jouer` (pas d'un essai, qui n'écrit rien) et par `bilan --rattraper`.
//! Règles :
//!
//! 1. **Candidats** : les journaux de partie du dossier des journaux qui commencent par `[jlvi:debut]` et n'ont pas de
//!    marque de fin ([`lancement::parties_sans_bilan`]). Un journal où le jeu écrit encore est laissé pour plus tard.
//!    Un journal dont la fin a été notée a eu son bilan quand la partie s'est finie : il n'est jamais repris.
//! 2. **Infos de la ligne** : le profil et l'empreinte SHA-256 de l'exe sont lus dans l'en-tête `[jlvi]` du journal ;
//!    le profil, s'il y manque, dans la ligne « Lancement de …, journal … » de `jlvi.log`. Le préréglage et « shaders
//!    prêts » sont lus aussi dans l'en-tête des journaux qui les ont (sinon ces colonnes restent vides, jamais
//!    devinées). Sans profil ou sans empreinte, le journal est ignoré avec un message : rien n'est écrit, ni dans
//!    `parties.csv` ni dans le journal.
//! 3. **Une seule fois** : sous le verrou de `parties.csv` ([`VerrouHistorique`]), la ligne n'est ajoutée que si la
//!    colonne `log` n'a pas déjà ce journal, puis le journal est clos ([`lancement::clore_journal`] : note
//!    `partie.sans_bilan` et marque de fin au code inconnu), ce qui le retire des candidats. Si la clôture échoue après
//!    l'ajout, le rattrapage suivant trouve la ligne, n'ajoute rien et clôt le journal. La fin normale d'une partie
//!    ajoute sa ligne sous le même verrou et avec le même contrôle : une partie n'a jamais deux lignes.
//! 4. **Échec** (journal illisible, `parties.csv` impossible à écrire) : message, le journal n'est pas clos et sera
//!    repris au rattrapage suivant.
//!
//! Chaque partie rattrapée est notée dans `jlvi.log`.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use jlvi_core::bilan::{self, AjoutHistorique, AjoutUnique, InfosPartie, VerrouHistorique};
use jlvi_core::journal::{self, Horodatage, NOM_JOURNAL_LANCEUR};
use jlvi_core::lancement;
use jlvi_core::reglages;
use jlvi_core::textes::{self, texte, texte_avec};

use crate::commandes::afficher_bilan;
use crate::{FICHIER_HISTORIQUE, Sorties, erreur_ecriture, noter};

/// Taille lue au début d'un journal pour son en-tête : il tient en quelques lignes, variables comprises.
const TAILLE_ENTETE: u64 = 64 * 1024;
/// Première ligne d'un journal de partie de JLVI (voir [`lancement`]).
const MARQUE_DEBUT: &str = "[jlvi:debut]";
/// Préfixe des lignes d'en-tête écrites par JLVI.
const PREFIXE_ENTETE: &str = "[jlvi] ";
/// Début commun des lignes écrites par JLVI (en-tête, marques) : les autres viennent du jeu.
const PREFIXE_JLVI: &str = "[jlvi";
/// Longueur maximale d'un nom de profil relu.
const LONGUEUR_MAX_PROFIL: usize = 64;

/// Ce qu'a donné un rattrapage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Compte {
    /// Parties rattrapées : bilan fait, ligne ajoutée s'il y a lieu, journal clos.
    pub(crate) rattrapees: u64,
    /// Parties encore en cours, laissées pour plus tard.
    pub(crate) en_cours: u64,
    /// Journaux ignorés ou en échec : rien n'y a été clos.
    pub(crate) problemes: u64,
}

impl Compte {
    /// Aucune partie sans bilan trouvée.
    pub(crate) fn rien(&self) -> bool {
        *self == Compte::default()
    }
}

/// Rattrape les parties restées sans bilan du dossier des journaux (règles en tête du module). Rien n'est affiché
/// quand il n'y en a aucune.
pub(crate) fn rattraper(journaux: &Path, sorties: &mut Sorties<'_>) -> Compte {
    let mut compte = Compte::default();
    let parties = match lancement::parties_sans_bilan(journaux) {
        Ok(parties) => parties,
        Err(erreur) => {
            sorties.erreur(&texte_avec(
                "cli.rattrapage.impossible",
                &[("detail", &erreur.to_string())],
            ));
            compte.problemes += 1;
            return compte;
        }
    };
    for partie in parties {
        if partie.en_cours {
            sorties.ligne(&texte_avec(
                "cli.rattrapage.en_cours",
                &[("journal", &nom_de_fichier(&partie.journal))],
            ));
            compte.en_cours += 1;
        } else if rattraper_une(journaux, &partie.journal, sorties) {
            compte.rattrapees += 1;
        } else {
            compte.problemes += 1;
        }
    }
    compte
}

/// Rattrape une partie finie sans bilan. Vrai si son journal est maintenant clos.
fn rattraper_une(journaux: &Path, journal: &Path, sorties: &mut Sorties<'_>) -> bool {
    let nom = nom_de_fichier(journal);
    let chemin = journal.display().to_string();
    let historique = journaux.join(FICHIER_HISTORIQUE);
    let date = date_de_la_partie(&nom);

    // Ligne déjà là (rattrapage arrêté entre l'ajout et la clôture) : la clôture seule.
    match bilan::historique_contient(&historique, &nom) {
        Ok(false) => {}
        Ok(true) => {
            let clos = VerrouHistorique::prendre(&historique)
                .map_err(|erreur| erreur_ecriture(&historique, &erreur))
                .and_then(|_verrou| {
                    lancement::clore_journal(journal, &date).map_err(|erreur| erreur_ecriture(journal, &erreur))
                });
            return match clos {
                Ok(_) => {
                    sorties.ligne(&texte_avec("cli.rattrapage.deja_dans_historique", &[("journal", &nom)]));
                    true
                }
                Err(message) => {
                    sorties.erreur(&message);
                    false
                }
            };
        }
        Err(erreur) => {
            sorties.erreur(&erreur_lecture(&historique, &erreur));
            return false;
        }
    }

    let entete = match lire_entete(journal) {
        Ok(entete) => entete,
        Err(erreur) => {
            sorties.erreur(&erreur_lecture(journal, &erreur));
            return false;
        }
    };
    let profil = entete.profil.clone().or_else(|| profil_dans_jlvi_log(journaux, &nom));
    let (Some(profil), Some(paquet_sha)) = (profil, entete.empreinte.clone()) else {
        sorties.erreur(&texte_avec("cli.rattrapage.entete_illisible", &[("journal", &chemin)]));
        return false;
    };
    let infos = InfosPartie {
        profil,
        paquet_sha,
        prereglage: entete.prereglage.unwrap_or_default(),
        shaders_prets: entete.shaders_prets,
    };
    let resultat = match bilan::bilan_du_journal(journal) {
        Ok(resultat) => resultat,
        Err(erreur) => {
            sorties.erreur(&erreur.texte(&chemin));
            return false;
        }
    };

    sorties.ligne(&texte_avec("partie.sans_bilan", &[("date", &date), ("journal", &nom)]));
    afficher_bilan(sorties, &chemin, &resultat);
    if infos.shaders_prets == Some(false) {
        sorties.ligne(&texte("bilan.shaders_non_prets"));
    }
    // Partie sans échec : son bilan est dit, mais elle n'entre pas dans parties.csv ; le journal est clos.
    if entete.sans_echec {
        sorties.ligne(&texte_avec(
            "bilan.sans_echec_hors_historique",
            &[("fichier", &historique.display().to_string())],
        ));
        if let Err(erreur) = lancement::clore_journal(journal, &date) {
            sorties.erreur(&erreur_ecriture(journal, &erreur));
            return false;
        }
        let action = texte_avec(
            "journal.action.rattrapage",
            &[("profil", &infos.profil), ("journal", &nom)],
        );
        noter(sorties, journaux, &action);
        return true;
    }

    // Sous le verrou : la ligne au plus une fois, puis la clôture du journal.
    let verrou = match VerrouHistorique::prendre(&historique) {
        Ok(verrou) => verrou,
        Err(erreur) => {
            sorties.erreur(&erreur_ecriture(&historique, &erreur));
            return false;
        }
    };
    let ajout = match verrou.ajouter_une_fois(&chemin, &resultat, &infos) {
        Ok(ajout) => ajout,
        Err(erreur) => {
            sorties.erreur(&erreur_ecriture(&historique, &erreur));
            return false;
        }
    };
    let clos = lancement::clore_journal(journal, &date);
    drop(verrou);
    afficher_ajout(sorties, &historique, &nom, &ajout);
    if let Err(erreur) = clos {
        sorties.erreur(&erreur_ecriture(journal, &erreur));
        return false;
    }
    let action = texte_avec(
        "journal.action.rattrapage",
        &[("profil", &infos.profil), ("journal", &nom)],
    );
    noter(sorties, journaux, &action);
    true
}

/// Affiche ce qu'a donné l'ajout à `parties.csv` (rien pour une partie non mesurée, comme le script).
pub(crate) fn afficher_ajout(sorties: &mut Sorties<'_>, historique: &Path, journal: &str, ajout: &AjoutUnique) {
    let fichier = historique.display().to_string();
    match ajout {
        AjoutUnique::Fait(AjoutHistorique::NonMesuree) => {}
        AjoutUnique::Fait(AjoutHistorique::Ajoutee { entete_ancien, .. }) => {
            sorties.ligne(&texte_avec("bilan.ligne_ajoutee", &[("fichier", &fichier)]));
            if *entete_ancien {
                sorties.ligne(&texte_avec("bilan.entete_ancien", &[("fichier", &fichier)]));
            }
        }
        AjoutUnique::DejaPresente => sorties.ligne(&texte_avec(
            "bilan.ligne_deja_presente",
            &[("fichier", &fichier), ("journal", journal)],
        )),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// En-tête du journal
// ---------------------------------------------------------------------------------------------------------------

/// Ce que l'en-tête `[jlvi]` d'un journal de partie dit de la partie (écrit par `jouer`, voir
/// `jouer::entete_de_la_partie`). Une valeur absente ou mal formée vaut `None` : elle n'est jamais devinée.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Entete {
    pub(crate) profil: Option<String>,
    /// Empreinte SHA-256 complète de l'exe, en minuscules.
    pub(crate) empreinte: Option<String>,
    /// Identifiant du préréglage (`leger`…), comme dans `parties.csv`.
    pub(crate) prereglage: Option<String>,
    pub(crate) shaders_prets: Option<bool>,
    /// Partie lancée en mode sans échec (`journal.entete.sans_echec`) : son bilan n'entre pas dans `parties.csv`.
    pub(crate) sans_echec: bool,
}

/// Lit l'en-tête au début du journal.
pub(crate) fn lire_entete(journal: &Path) -> io::Result<Entete> {
    let mut octets = Vec::new();
    File::open(journal)?.take(TAILLE_ENTETE).read_to_end(&mut octets)?;
    Ok(entete_du_texte(&String::from_utf8_lossy(&octets)))
}

/// En-tête d'un début de journal : après `[jlvi:debut]`, les lignes `[jlvi] …` jusqu'à la première ligne du jeu.
/// Chaque ligne est comparée aux modèles `journal.entete.*` de chaque langue ([`textes::modeles`]) : un journal
/// écrit en anglais se relit quand JLVI parle français, et l'inverse. Les valeurs sont des données, jamais
/// interprétées (S12).
pub(crate) fn entete_du_texte(debut: &str) -> Entete {
    let mut entete = Entete::default();
    let mut lignes = debut.lines();
    if !lignes.next().is_some_and(|ligne| ligne.starts_with(MARQUE_DEBUT)) {
        return entete;
    }
    let modeles_profil = textes::modeles("journal.entete.profil");
    let modeles_empreinte = textes::modeles("journal.entete.empreinte");
    let modeles_prereglage = textes::modeles("journal.entete.prereglage");
    let modeles_shaders = textes::modeles("journal.entete.shaders_prets");
    let modeles_sans_echec = textes::modeles("journal.entete.sans_echec");
    for ligne in lignes {
        let Some(contenu) = ligne.strip_prefix(PREFIXE_ENTETE) else {
            if ligne.starts_with(PREFIXE_JLVI) {
                continue;
            }
            break;
        };
        if modeles_sans_echec.iter().any(|modele| modele == contenu) {
            entete.sans_echec = true;
        } else if entete.profil.is_none()
            && let Some(valeur) = valeur_selon_un(&modeles_profil, "profil", contenu)
        {
            entete.profil = profil_valide(&valeur);
        } else if entete.empreinte.is_none()
            && let Some(valeur) = valeur_selon_un(&modeles_empreinte, "sha_complet", contenu)
        {
            entete.empreinte = empreinte_valide(&valeur);
        } else if entete.prereglage.is_none()
            && let Some(valeur) = valeur_selon_un(&modeles_prereglage, "prereglage", contenu)
        {
            entete.prereglage = prereglage_lu(&valeur);
        } else if entete.shaders_prets.is_none()
            && let Some(valeur) = valeur_selon_un(&modeles_shaders, "valeur", contenu)
        {
            entete.shaders_prets = shaders_lus(&valeur);
        }
    }
    entete
}

/// Valeur du paramètre `{param}` d'un modèle de `fr.json` dans `ligne`, si la ligne suit le modèle.
fn valeur_selon(modele: &str, param: &str, ligne: &str) -> Option<String> {
    let (avant, apres) = modele.split_once(&format!("{{{param}}}"))?;
    ligne.strip_prefix(avant)?.strip_suffix(apres).map(str::to_owned)
}

/// Comme [`valeur_selon`], avec le premier modèle que suit `ligne` parmi ceux de chaque langue.
fn valeur_selon_un(modeles: &[String], param: &str, ligne: &str) -> Option<String> {
    modeles.iter().find_map(|modele| valeur_selon(modele, param, ligne))
}

fn profil_valide(valeur: &str) -> Option<String> {
    let valeur = valeur.trim();
    let valide =
        !valeur.is_empty() && valeur.chars().count() <= LONGUEUR_MAX_PROFIL && !valeur.chars().any(char::is_control);
    valide.then(|| valeur.to_owned())
}

fn empreinte_valide(valeur: &str) -> Option<String> {
    let valeur = valeur.trim().to_ascii_lowercase();
    (valeur.len() == 64 && valeur.bytes().all(|octet| octet.is_ascii_hexdigit())).then_some(valeur)
}

/// Identifiant du préréglage d'après son nom affiché dans l'une des langues (« Léger », « Light ») ou son
/// identifiant (`leger`).
fn prereglage_lu(valeur: &str) -> Option<String> {
    let valeur = valeur.trim();
    reglages::Prereglage::TOUS
        .into_iter()
        .find(|prereglage| prereglage.identifiant() == valeur || prereglage.noms().iter().any(|nom| nom == valeur))
        .map(|prereglage| prereglage.identifiant().to_owned())
}

/// Oui ou non, dans l'une des langues.
fn shaders_lus(valeur: &str) -> Option<bool> {
    let valeur = valeur.trim();
    let dit = |cle: &str| textes::modeles(cle).iter().any(|modele| modele == valeur);
    if dit("commun.oui") {
        Some(true)
    } else if dit("commun.non") {
        Some(false)
    } else {
        None
    }
}

/// Profil de la dernière ligne « Lancement de <profil>, journal <nom> » de `jlvi.log`, écrite dans l'une des langues.
fn profil_dans_jlvi_log(journaux: &Path, nom: &str) -> Option<String> {
    let octets = fs::read(journaux.join(NOM_JOURNAL_LANCEUR)).ok()?;
    let contenu = String::from_utf8_lossy(&octets);
    let modeles = textes::modeles_avec("journal.action.lancement", &[("journal", nom)]);
    contenu
        .lines()
        .rev()
        .find_map(|ligne| {
            // `AAAA-MM-JJ HH:MM:SS  message` ; une ligne de suite commence par des espaces et ne suit aucun modèle.
            let (_, message) = ligne.split_once("  ")?;
            valeur_selon_un(&modeles, "profil", message)
        })
        .and_then(|profil| profil_valide(&profil))
}

/// Date de la partie (JJ/MM/AAAA) d'après le nom de son journal (`<préfixe>-AAAAMMJJ-HHMMSS.log`), sinon celle
/// d'aujourd'hui.
fn date_de_la_partie(nom: &str) -> String {
    let horodatage = journal::lire_nom_journal_partie(nom).map_or_else(Horodatage::maintenant, |nom| nom.horodatage);
    // `AAAA-MM-JJ HH:MM:SS`, en ASCII.
    let texte = horodatage.pour_journal();
    format!("{}/{}/{}", &texte[8..10], &texte[5..7], &texte[..4])
}

fn nom_de_fichier(chemin: &Path) -> String {
    chemin
        .file_name()
        .map(|nom| nom.to_string_lossy().into_owned())
        .unwrap_or_else(|| chemin.display().to_string())
}

fn erreur_lecture(chemin: &Path, erreur: &dyn std::fmt::Display) -> String {
    texte_avec(
        "erreur.lecture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use jlvi_core::textes::{Langue, existe};

    const SHA: &str = "9914372c572606bd0123456789abcdef0123456789abcdef0123456789abcdef";

    fn ligne(cle: &str, parametres: &[(&str, &str)]) -> String {
        format!("{PREFIXE_ENTETE}{}", texte_avec(cle, parametres))
    }

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "cli.rattrapage.impossible",
            "cli.rattrapage.en_cours",
            "cli.rattrapage.deja_dans_historique",
            "cli.rattrapage.entete_illisible",
            "partie.sans_bilan",
            "bilan.shaders_non_prets",
            "bilan.ligne_ajoutee",
            "bilan.entete_ancien",
            "bilan.ligne_deja_presente",
            "journal.action.rattrapage",
            "journal.action.lancement",
            "journal.entete.profil",
            "journal.entete.empreinte",
            "journal.entete.prereglage",
            "journal.entete.shaders_prets",
            "journal.entete.sans_echec",
            "bilan.sans_echec_hors_historique",
            "commun.oui",
            "commun.non",
            "erreur.lecture",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn entete_complet_relu() {
        let debut = [
            "[jlvi:debut] 2026-12-11T10:00:00Z".to_owned(),
            ligne("journal.entete.profil", &[("profil", "G7")]),
            ligne("journal.entete.paquet", &[("paquet", r"D:\JLVI\paquets\G7")]),
            ligne("journal.entete.empreinte", &[("sha_complet", &SHA.to_uppercase())]),
            ligne("journal.entete.prereglage", &[("prereglage", "Sans génération")]),
            ligne("journal.entete.shaders_prets", &[("valeur", &texte("commun.non"))]),
            ligne("journal.entete.variables", &[]),
            // Une variable dont la valeur ressemble à une ligne d'en-tête n'est pas relue.
            format!("{PREFIXE_ENTETE}  LARP_X=Profil\u{a0}: AUTRE"),
            "game line 1".to_owned(),
            ligne("journal.entete.profil", &[("profil", "APRES")]),
        ]
        .join("\r\n");
        assert_eq!(
            entete_du_texte(&debut),
            Entete {
                profil: Some("G7".into()),
                empreinte: Some(SHA.into()),
                prereglage: Some("sans-generation".into()),
                shaders_prets: Some(false),
                sans_echec: false,
            }
        );
    }

    #[test]
    fn partie_sans_echec_reconnue_dans_l_entete() {
        for langue in [Langue::Francais, Langue::Anglais] {
            let debut = [
                "[jlvi:debut] 2026-12-12T10:00:00Z".to_owned(),
                ligne("journal.entete.profil", &[("profil", "G7")]),
                ligne("journal.entete.empreinte", &[("sha_complet", SHA)]),
                format!(
                    "{PREFIXE_ENTETE}{}",
                    textes::texte_dans(langue, "journal.entete.sans_echec")
                ),
                ligne("journal.entete.variables", &[]),
            ]
            .join("\n");
            let lu = entete_du_texte(&debut);
            assert!(lu.sans_echec, "{langue:?}");
            assert_eq!(lu.profil.as_deref(), Some("G7"));
        }
        // Le texte dans une ligne du jeu ou dans la valeur d'une variable ne compte pas.
        let jeu = [
            "[jlvi:debut] 2026-12-12T10:00:00Z".to_owned(),
            format!("{PREFIXE_ENTETE}  LARP_X={}", texte("journal.entete.sans_echec")),
            texte("journal.entete.sans_echec"),
        ]
        .join("\n");
        assert!(!entete_du_texte(&jeu).sans_echec);
    }

    #[test]
    fn entete_incomplet_ou_etranger() {
        // Journal d'avant les lignes préréglage et shaders : ces deux valeurs restent inconnues.
        let ancien = [
            "[jlvi:debut] 2026-12-11T10:00:00Z".to_owned(),
            ligne("journal.entete.profil", &[("profil", "TEST")]),
            ligne("journal.entete.empreinte", &[("sha_complet", SHA)]),
            ligne("journal.entete.prereglage", &[("prereglage", "Inconnu")]),
            ligne("journal.entete.shaders_prets", &[("valeur", "peut-être")]),
        ]
        .join("\n");
        let lu = entete_du_texte(&ancien);
        assert_eq!(lu.profil.as_deref(), Some("TEST"));
        assert_eq!(lu.empreinte.as_deref(), Some(SHA));
        assert_eq!((lu.prereglage, lu.shaders_prets), (None, None));
        // Empreinte tronquée, profil vide : non lus.
        let abime = [
            "[jlvi:debut] x".to_owned(),
            ligne("journal.entete.profil", &[("profil", "  ")]),
            ligne("journal.entete.empreinte", &[("sha_complet", &SHA[..16])]),
        ]
        .join("\n");
        assert_eq!(entete_du_texte(&abime), Entete::default());
        // Sans marque de début : ce n'est pas un journal de partie de JLVI.
        let sans_debut = ligne("journal.entete.profil", &[("profil", "G7")]);
        assert_eq!(entete_du_texte(&sans_debut), Entete::default());
        assert_eq!(entete_du_texte(""), Entete::default());
    }

    #[test]
    fn modeles_et_dates() {
        assert_eq!(
            valeur_selon(
                "Lancement de {profil}, journal X.log",
                "profil",
                "Lancement de G7 keep, journal X.log"
            ),
            Some("G7 keep".into())
        );
        assert_eq!(
            valeur_selon(
                "Lancement de {profil}, journal X.log",
                "profil",
                "Lancement de G7, journal Y.log"
            ),
            None
        );
        assert_eq!(valeur_selon("sans paramètre", "profil", "sans paramètre"), None);
        assert_eq!(prereglage_lu("Léger").as_deref(), Some("leger"));
        assert_eq!(prereglage_lu("net").as_deref(), Some("net"));
        assert_eq!(shaders_lus(&texte("commun.oui")), Some(true));
        assert_eq!(shaders_lus(&texte("commun.inconnu")), None);
        assert_eq!(date_de_la_partie("TEST-20261211-213005.log"), "11/12/2026");
        assert_eq!(date_de_la_partie("jouer-g7-keep-20260102-080000-2.log"), "02/01/2026");
        assert_eq!(date_de_la_partie("autre.log").len(), 10);
        // Noms affichés et oui/non de l'autre langue.
        assert_eq!(prereglage_lu("Light").as_deref(), Some("leger"));
        assert_eq!(prereglage_lu("No generation").as_deref(), Some("sans-generation"));
        assert_eq!(shaders_lus("Yes"), Some(true));
        assert_eq!(shaders_lus("Non"), Some(false));
    }

    /// En-tête d'un journal de partie écrit par JLVI dans `langue` (comme `jouer::entete_de_la_partie`).
    fn entete_ecrit_en(langue: Langue) -> String {
        let ligne = |cle: &str, parametres: &[(&str, &str)]| {
            format!("{PREFIXE_ENTETE}{}", textes::texte_avec_dans(langue, cle, parametres))
        };
        let net = textes::texte_dans(langue, "prereglage.net.nom");
        let non = textes::texte_dans(langue, "commun.non");
        [
            "[jlvi:debut] 2026-12-11T10:00:00Z".to_owned(),
            ligne("journal.entete.profil", &[("profil", "G7 keep")]),
            ligne("journal.entete.paquet", &[("paquet", r"X:\paquet")]),
            ligne("journal.entete.empreinte", &[("sha_complet", SHA)]),
            ligne("journal.entete.prereglage", &[("prereglage", &net)]),
            ligne("journal.entete.shaders_prets", &[("valeur", &non)]),
            "première ligne du jeu".to_owned(),
        ]
        .join("\n")
    }

    /// Un journal écrit en anglais se relit quand JLVI parle français, et l'inverse.
    #[test]
    fn entete_ecrit_dans_une_langue_relu_dans_l_autre() {
        assert_ne!(entete_ecrit_en(Langue::Francais), entete_ecrit_en(Langue::Anglais));
        let attendu = Entete {
            profil: Some("G7 keep".to_owned()),
            empreinte: Some(SHA.to_owned()),
            prereglage: Some("net".to_owned()),
            shaders_prets: Some(false),
            sans_echec: false,
        };
        for ecrit in Langue::TOUTES {
            let journal = entete_ecrit_en(ecrit);
            for lu in Langue::TOUTES {
                let entete = textes::dans_la_langue(lu, || entete_du_texte(&journal));
                assert_eq!(entete, attendu, "écrit en {ecrit:?}, relu en {lu:?}");
            }
        }
    }

    /// La ligne « Lancement de <profil>, journal <nom> » de `jlvi.log` se relit dans chaque langue.
    #[test]
    fn ligne_de_lancement_relue_dans_chaque_langue() {
        let dossier = std::env::temp_dir().join(format!("jlvi-rattrapage-langues-{}", std::process::id()));
        fs::create_dir_all(&dossier).unwrap();
        let nom = "H6-20261211-210405.log";
        for ecrit in Langue::TOUTES {
            let message = textes::texte_avec_dans(
                ecrit,
                "journal.action.lancement",
                &[("profil", "H6 keep"), ("journal", nom)],
            );
            fs::write(
                dossier.join(NOM_JOURNAL_LANCEUR),
                format!("2026-12-11 21:04:05  {message}\n"),
            )
            .unwrap();
            for lu in Langue::TOUTES {
                let profil = textes::dans_la_langue(lu, || profil_dans_jlvi_log(&dossier, nom));
                assert_eq!(profil.as_deref(), Some("H6 keep"), "écrit en {ecrit:?}, relu en {lu:?}");
            }
            assert_eq!(profil_dans_jlvi_log(&dossier, "autre.log"), None);
        }
        // Dossier créé par ce test lui-même, sous %TEMP%.
        let _ = fs::remove_dir_all(&dossier);
    }
}
