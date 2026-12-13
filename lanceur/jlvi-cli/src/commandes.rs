//! Commandes `profils`, `bilan`, `bilan --rattraper`, `diagnostic`, `importer-sauvegardes`, `preparer-shaders` et
//! `verifier-sommes`.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use jlvi_core::bilan::{self, Resultat};
use jlvi_core::diagnostic::{self, UsageDisque};
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::examen_sauvegardes;
use jlvi_core::gardes::{self, Garde, Statut};
use jlvi_core::lancement;
use jlvi_core::profils::{self, Famille, Profil};
use jlvi_core::reglages;
use jlvi_core::sauvegardes::{self, Etape};
use jlvi_core::sommes::{self, ErreurSommes, Verdict};
use jlvi_core::textes::{texte, texte_avec};

use crate::{
    Arret, CODE_ERREUR, CODE_REFUS, CODE_SUCCES, DOSSIER_JOURNAUX, FICHIER_EMPREINTES, Sorties, Systeme,
    charger_config, choisir_profil, lire_profils, noter, rattrapage, verifier_ecritures,
    verifier_ecritures_de_la_racine,
};

/// `profils` : les profils valides, le profil par défaut marqué, puis les fichiers refusés avec leur raison.
pub(crate) fn profils(config: Option<&Path>, systeme: &Systeme<'_>, sorties: &mut Sorties<'_>) -> Result<u8, Arret> {
    let config = charger_config(config, systeme)?;
    let dossier = config.dossier_profils();
    let lecture = lire_profils(&config)?;
    let dossier_texte = dossier.display().to_string();
    if lecture.profils.is_empty() && lecture.erreurs.is_empty() {
        sorties.ligne(&texte_avec("cli.profils.aucun", &[("dossier", &dossier_texte)]));
        return Ok(CODE_SUCCES);
    }
    sorties.ligne(&texte_avec("cli.profils.titre", &[("dossier", &dossier_texte)]));
    for profil in &lecture.profils {
        let par_defaut = config
            .profil_par_defaut
            .as_deref()
            .is_some_and(|nom| nom.eq_ignore_ascii_case(&profil.nom));
        let cle = if par_defaut {
            "cli.profils.ligne_par_defaut"
        } else {
            "cli.profils.ligne"
        };
        sorties.detail(&texte_avec(
            cle,
            &[
                ("profil", &profil.nom),
                ("libelle", &profil.libelle),
                ("famille", profil.paquet.famille.nom()),
                ("prereglage", &nom_du_prereglage(profil)),
            ],
        ));
    }
    for (fichier, erreur) in &lecture.erreurs {
        let nom = fichier
            .file_name()
            .map(|nom| nom.to_string_lossy().into_owned())
            .unwrap_or_default();
        sorties.detail(&texte_avec(
            "cli.profils.refuse",
            &[("fichier", &nom), ("raison", &erreur.texte())],
        ));
    }
    Ok(CODE_SUCCES)
}

/// Nom affiché du préréglage du profil (« Léger », « Personnalisé »…).
pub(crate) fn nom_du_prereglage(profil: &Profil) -> String {
    let identifiant = profil.prereglage_choisi().nom();
    reglages::Prereglage::depuis_identifiant(identifiant).map_or_else(|| identifiant.to_owned(), |p| p.nom())
}

/// `bilan <journal>` : le bilan d'un journal donné, en français, ou le JSON de `play-summary.py` avec `--json`.
pub(crate) fn bilan(journal: &Path, json: bool, sorties: &mut Sorties<'_>) -> Result<u8, Arret> {
    let nom = journal.display().to_string();
    let resultat = bilan::bilan_du_journal(journal).map_err(|erreur| Arret::erreur(erreur.texte(&nom)))?;
    if json {
        sorties.ligne(&resultat.vers_json().to_string());
    } else {
        afficher_bilan(sorties, &nom, &resultat);
    }
    Ok(CODE_SUCCES)
}

/// `bilan --rattraper` : bilan des parties restées sans bilan du dossier des journaux, ajouté une seule fois à
/// `parties.csv` ([`rattrapage`]). Code 1 si un journal a été ignoré ou n'a pas pu être rattrapé. Refus (code 3), sans
/// rien écrire, si la racine ou l'un de ses sous-dossiers d'écriture est refusé pour un profil
/// ([`verifier_ecritures_de_la_racine`]).
pub(crate) fn rattraper(config: Option<&Path>, systeme: &Systeme<'_>, sorties: &mut Sorties<'_>) -> Result<u8, Arret> {
    let config = charger_config(config, systeme)?;
    verifier_ecritures_de_la_racine(&config)?;
    let journaux = config.racine.join(DOSSIER_JOURNAUX);
    let compte = rattrapage::rattraper(&journaux, sorties);
    if compte.rien() {
        sorties.ligne(&texte_avec(
            "cli.rattrapage.aucune",
            &[("dossier", &journaux.display().to_string())],
        ));
    } else {
        sorties.ligne(&texte_avec(
            "cli.rattrapage.faites",
            &[("nombre", &entier(compte.rattrapees))],
        ));
    }
    Ok(if compte.problemes > 0 { CODE_ERREUR } else { CODE_SUCCES })
}

/// Le texte du bilan : le titre, puis les détails en retrait.
pub(crate) fn afficher_bilan(sorties: &mut Sorties<'_>, journal: &str, resultat: &Resultat) {
    let mut lignes = bilan::texte_bilan(journal, resultat).into_iter();
    if let Some(titre) = lignes.next() {
        sorties.ligne(&titre);
    }
    for ligne in lignes {
        sorties.detail(&ligne);
    }
}

/// `diagnostic [--profil X]` : le diagnostic en lecture seule ; avec un profil, les disques de son cache, de sa copie
/// et du jeu, le GPU préféré de son exe, et le tas de shaders NVIDIA tel que la couche l'a dit dans la dernière partie
/// du profil ([`diagnostic::lire_tas_shaders`]), pour le nom exact de l'exe du paquet. Quand il n'est pas réglé, la
/// marche à suivre est donnée pour la famille larp ; JLVI ne règle jamais rien (S3).
pub(crate) fn diagnostic(
    profil: Option<&str>,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let mut emplacements: Vec<(UsageDisque, PathBuf)> = Vec::new();
    let mut exe = None;
    let mut tas_shaders = None;
    if let Some(nom) = profil {
        let config = charger_config(config, systeme)?;
        let profil = choisir_profil(&config, Some(nom))?;
        emplacements.push((UsageDisque::Cache, profil.chemin_cache(&config.racine)));
        emplacements.push((UsageDisque::Donnees, profil.chemin_donnees(&config.racine)));
        if let Ok(jeu) = profil.dossier_jeu() {
            emplacements.push((UsageDisque::Jeu, jeu));
        }
        let chemin_exe = gardes::exe_du_paquet(&profil);
        let nom_exe = chemin_exe
            .file_name()
            .map(|nom| nom.to_string_lossy().into_owned())
            .unwrap_or_default();
        let lecture = diagnostic::lire_tas_shaders(&config.racine.join(DOSSIER_JOURNAUX), profil.prefixe());
        let marche_a_suivre = (lecture.a_regler() && profil.paquet.famille == Famille::Larp).then(|| {
            texte_avec(
                "diagnostic.tas_shaders.marche_a_suivre",
                &[("commande", &lancement::commande_tas_shaders_larp(&chemin_exe))],
            )
        });
        tas_shaders = Some((lecture.ligne(&nom_exe), marche_a_suivre));
        exe = Some(chemin_exe);
    }
    let emplacements: Vec<(UsageDisque, &Path)> = emplacements
        .iter()
        .map(|(usage, chemin)| (*usage, chemin.as_path()))
        .collect();
    let releve = diagnostic::relever(&emplacements, exe.as_deref());
    sorties.ligne(&texte("diagnostic.titre"));
    sorties.ligne(&texte("diagnostic.lecture_seule"));
    for ligne in releve.lignes() {
        sorties.detail(&texte_avec(
            "cli.ligne_diagnostic",
            &[("libelle", &ligne.libelle), ("valeur", &ligne.valeur)],
        ));
    }
    if let Some((ligne, marche_a_suivre)) = tas_shaders {
        sorties.detail(&texte_avec(
            "cli.ligne_diagnostic",
            &[("libelle", &ligne.libelle), ("valeur", &ligne.valeur)],
        ));
        if let Some(marche_a_suivre) = marche_a_suivre {
            sorties.detail(&marche_a_suivre);
        }
    }
    Ok(CODE_SUCCES)
}

/// `importer-sauvegardes --profil X` : copie vérifiée de `source_des_sauvegardes` vers la copie du profil, qui ne doit
/// pas exister, puis marque de la famille du paquet dans la copie. La source n'est que lue.
///
/// Refus (code 3) : JLVI en administrateur (S2), dossier du jeu illisible (comme la garde des sauvegardes : sans lui,
/// le jeu sortirait des dossiers protégés), racine ou sous-dossier où le lanceur écrit refusé
/// ([`verifier_ecritures`]), copie refusée par l'isolement du profil ou par son chemin final (S1, S7), copie déjà
/// présente, dans la source ou sur un chemin refusé, conteneur de sauvegarde de la source que la couche ne pourrait
/// pas ouvrir ([`examen_sauvegardes`], repris de vodka 0.7.0). Rien n'est écrit avant ces refus.
///
/// Après la copie, le nombre de sauvegardes d'histoire lisibles de la copie et la date de la plus récente sont
/// affichés (vodka 0.7.0 classe ainsi les sources d'import) : une copie sans histoire signale une source mal choisie.
pub(crate) fn importer_sauvegardes(
    profil: Option<&str>,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let config = charger_config(config, systeme)?;
    let profil = choisir_profil(&config, profil)?;
    // Déjà refusé par `executer` ; redit ici, juste avant la copie, au cas où cette commande serait appelée autrement.
    match (systeme.est_eleve)() {
        Some(false) => {}
        Some(true) => return Err(Arret::refus(texte("refus.administrateur"))),
        None => return Err(Arret::refus(texte("refus.elevation_inconnue"))),
    }
    let source = PathBuf::from(&profil.source_des_sauvegardes);
    let destination = profil.chemin_donnees(&config.racine);
    let jeu = profil.dossier_jeu().map_err(|erreur| Arret::refus(erreur.texte()))?;
    verifier_ecritures(&config, &profil, Some(&jeu))?;
    profil
        .verifier_isolement(Some(&config.racine), Some(&jeu), &config.dossiers_proteges)
        .map_err(|erreur| Arret::refus(erreur.texte()))?;
    gardes::proteges_des_donnees(&profil, &config, Some(&jeu))
        .verifier_destination(&profil.nom, &destination)
        .map_err(|refus| Arret::refus(refus.message))?;

    let source_texte = source.display().to_string();
    let destination_texte = destination.display().to_string();
    let action = texte_avec(
        "journal.action.copie",
        &[("source", &source_texte), ("destination", &destination_texte)],
    );
    sorties.ligne(&texte("import.titre"));
    sorties.ligne(&action);
    let rapport = sauvegardes::importer_sauvegardes(&source, &destination, |etape, fait, total| {
        if fait == total {
            let cle = match etape {
                Etape::Copie => "import.copie",
                Etape::Verification => "import.verification",
            };
            let (fait, total) = (entier(fait), entier(total));
            sorties.detail(&texte_avec(cle, &[("fait", &fait), ("total", &total)]));
        }
        ControlFlow::Continue(())
    })
    .map_err(|erreur| {
        let code = match erreur {
            sauvegardes::Erreur::DejaPresent { .. }
            | sauvegardes::Erreur::DansLaSource { .. }
            | sauvegardes::Erreur::CheminRefuse { .. }
            | sauvegardes::Erreur::ConteneursInutilisables { .. } => CODE_REFUS,
            _ => CODE_ERREUR,
        };
        Arret {
            code,
            message: erreur.message(),
        }
    })?;
    profils::marquer_famille_copie(&destination, profil.paquet.famille)
        .map_err(|erreur| Arret::erreur(erreur.texte()))?;
    sorties.ligne(&texte_avec(
        "import.terminee",
        &[("dossier", &destination_texte), ("fichiers", &entier(rapport.fichiers))],
    ));
    if let Some(resume) = resume_des_histoires(&destination) {
        sorties.ligne(&resume);
    }
    sorties.ligne(&texte_avec(
        "cli.famille_marquee",
        &[("famille", profil.paquet.famille.nom())],
    ));
    noter(sorties, &config.racine.join(DOSSIER_JOURNAUX), &action);
    Ok(CODE_SUCCES)
}

/// Sauvegardes d'histoire lisibles d'une copie et date de la plus récente ([`examen_sauvegardes::examiner`]) ; `None`
/// si la copie ne se relit pas (l'import est déjà fait et vérifié : rien à refuser ici).
fn resume_des_histoires(copie: &Path) -> Option<String> {
    let examen = examen_sauvegardes::examiner(copie).ok()?;
    if examen.histoires == 0 {
        return Some(texte("import.histoires.aucune"));
    }
    let nombre = entier(examen.histoires);
    Some(
        match examen.plus_recente.and_then(examen_sauvegardes::date_et_heure_locales) {
            Some((date, heure)) => texte_avec(
                "import.histoires.recente",
                &[("nombre", &nombre), ("date", &date), ("heure", &heure)],
            ),
            None => texte_avec("import.histoires.nombre", &[("nombre", &nombre)]),
        },
    )
}

/// `preparer-shaders [--profil X]` : sur ce dump, la préparation hors partie est impossible (archives RPF, sans
/// conteneur de programmes lisible sans jouer) ; la commande le dit, puis donne l'état mémorisé du paquet
/// ([`jlvi_core::chauffe`]) et le verdict de la garde des shaders. Rien n'est lancé ni écrit (le relevé est celui de
/// l'essai à blanc).
///
/// Code 0 si la garde des shaders laisse jouer (paquet mémorisé chaud pour ce pilote, assez de pipelines, ou contrôle
/// désactivé) : rien à préparer. Code 3 sinon, avec la commande qui fait la chauffe en jouant.
pub(crate) fn preparer_shaders(
    profil: Option<&str>,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let config = charger_config(config, systeme)?;
    let profil = choisir_profil(&config, profil)?;
    let mut empreintes = CacheEmpreintes::charger(&config.racine.join(FICHIER_EMPREINTES));
    let etat = (systeme.relever)(&profil, &config, &mut empreintes);
    let verifications = gardes::decider(&profil, &config, &etat);
    sorties.ligne(&texte_avec("shaders.preparation.titre", &[("profil", &profil.nom)]));
    sorties.ligne(&texte("cli.preparer.hors_partie"));
    sorties.ligne(&gardes::chauffe_memorisee(&profil, &etat).texte());
    let garde = verifications.verdict(Garde::Shaders);
    if let Some(verdict) = garde {
        sorties.ligne(&format!("[{}] {}", verdict.statut.libelle(), verdict.texte));
    }
    if garde.is_some_and(|verdict| verdict.statut == Statut::Permis) {
        sorties.ligne(&texte("cli.preparer.rien_a_preparer"));
        return Ok(CODE_SUCCES);
    }
    sorties.ligne(&texte_avec("cli.preparer.premiere_partie", &[("profil", &profil.nom)]));
    sorties.erreur(&texte("cli.preparer.impossible"));
    Ok(CODE_REFUS)
}

/// `verifier-sommes <liste>` ou `verifier-sommes <fichier> --sha256 <empreinte>` : vérifie un téléchargement par ses
/// empreintes SHA-256 ([`sommes`], idée de la proposition vodka #1347), en lecture seule. Les réglages ne sont pas lus
/// et rien n'est écrit, pas même dans `jlvi.log`.
///
/// Code 0 si chaque fichier présent est conforme ; 3 si un fichier diffère, si un fichier présent n'a pas pu être
/// vérifié ou s'il n'y avait rien à vérifier ; 2 pour une empreinte collée mal formée ; 1 si la liste ou le fichier
/// ne se lit pas.
pub(crate) fn verifier_sommes(chemin: &Path, sha256: Option<&str>, sorties: &mut Sorties<'_>) -> Result<u8, Arret> {
    let verification = match sha256 {
        Some(attendue) => sommes::verifier_un_fichier(chemin, attendue),
        None => sommes::verifier_liste(chemin),
    }
    .map_err(|erreur| match erreur {
        ErreurSommes::EmpreinteMalFormee => Arret::ligne(erreur.message()),
        autre => Arret::erreur(autre.message()),
    })?;
    sorties.ligne(&texte_avec(
        "sommes.titre_resultat",
        &[("fichier", &chemin.display().to_string())],
    ));
    let mut lignes = verification.lignes();
    let verdict = lignes.pop().unwrap_or_default();
    for ligne in &lignes {
        sorties.detail(ligne);
    }
    sorties.ligne(&verdict);
    Ok(if verification.verdict() == Verdict::Conforme {
        CODE_SUCCES
    } else {
        CODE_REFUS
    })
}

/// Entier avec espace insécable des milliers.
pub(crate) fn entier(nombre: u64) -> String {
    bilan::entier_fr(i64::try_from(nombre).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jlvi_core::textes::existe;

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "cli.profils.aucun",
            "cli.profils.titre",
            "cli.profils.ligne",
            "cli.profils.ligne_par_defaut",
            "cli.profils.refuse",
            "cli.ligne_diagnostic",
            "cli.famille_marquee",
            "diagnostic.titre",
            "diagnostic.lecture_seule",
            "diagnostic.tas_shaders.marche_a_suivre",
            "refus.administrateur",
            "refus.elevation_inconnue",
            "journal.action.copie",
            "import.titre",
            "import.copie",
            "import.verification",
            "import.terminee",
            "import.conteneurs_inutilisables",
            "import.histoires.aucune",
            "import.histoires.nombre",
            "import.histoires.recente",
            "cli.rattrapage.aucune",
            "cli.rattrapage.faites",
            "shaders.preparation.titre",
            "cli.preparer.hors_partie",
            "cli.preparer.rien_a_preparer",
            "cli.preparer.premiere_partie",
            "cli.preparer.impossible",
            "sommes.titre_resultat",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
        for cle in bilan::CLES_TEXTE {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    #[test]
    fn entiers_a_la_francaise() {
        assert_eq!(entier(12), "12");
        assert_eq!(entier(83_521), "83\u{a0}521");
    }

    /// Résumé des histoires d'une copie : aucune, puis une histoire complète avec sa date (vodka 0.7.0).
    #[test]
    fn resume_des_histoires_de_la_copie() {
        let copie = std::env::temp_dir().join(format!("jlvi-cli-histoires-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&copie);
        std::fs::create_dir_all(&copie).unwrap();
        assert_eq!(resume_des_histoires(&copie), Some(texte("import.histoires.aucune")));
        let version = copie
            .join("7952987A")
            .join("saves")
            .join("0009000000000001")
            .join("default")
            .join(examen_sauvegardes::nom_de_dossier_du_conteneur("SARC0001"))
            .join("v1");
        std::fs::create_dir_all(&version).unwrap();
        let mut manifeste = Vec::new();
        for chaine in ["SARC0001", "", "blob0"] {
            manifeste.extend_from_slice(&u32::try_from(chaine.len()).unwrap().to_le_bytes());
            manifeste.extend_from_slice(chaine.as_bytes());
        }
        std::fs::write(version.join("manifest"), manifeste).unwrap();
        std::fs::write(version.join("0"), b"histoire").unwrap();
        let resume = resume_des_histoires(&copie).unwrap();
        let _ = std::fs::remove_dir_all(&copie);
        assert!(
            resume.starts_with("Sauvegardes d'histoire lisibles\u{a0}: 1\u{a0}; la plus récente date du "),
            "{resume}"
        );
    }
}
