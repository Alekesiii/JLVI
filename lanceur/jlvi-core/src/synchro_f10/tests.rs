//! Tests de la synchro du menu F10 : format lu comme la couche l'écrit, report dans le profil avec instantané et les
//! refus de la page Paramètres, fichier mis de côté, jamais hors de la racine. Tout se passe dans `%TEMP%`.

use std::fs;
use std::path::PathBuf;

use super::*;
use crate::chemins::tests::jonction;
use crate::config::Config;
use crate::config::essais::DossierTemporaire;
use crate::profils::{self, Famille, Paquet, Profil};

/// Racine de JLVI avec le profil `TEST`, faux jeu et faux paquet.
struct Banc {
    dossier: DossierTemporaire,
    racine: PathBuf,
    jlvi_json: PathBuf,
}

impl Banc {
    fn nouveau(nom: &str) -> Self {
        let dossier = DossierTemporaire::nouveau(&format!("synchro-f10-{nom}"));
        let base = dossier.chemin().to_path_buf();
        let racine = base.join("racine");
        for sous_dossier in [
            racine.join("profils"),
            base.join("jeu"),
            base.join("paquet").join("bin"),
            base.join("vraies"),
        ] {
            fs::create_dir_all(sous_dossier).unwrap();
        }
        fs::write(base.join("paquet").join("bin").join("larp.exe"), "faux").unwrap();
        let jlvi_json = racine.join(config::NOM_FICHIER_CONFIG);
        Config::nouvelle(&racine).ecrire(&jlvi_json).unwrap();
        let profil = Profil {
            nom: "TEST".to_owned(),
            libelle: "Profil de test".to_owned(),
            origine: None,
            paquet: Paquet {
                dossier: base.join("paquet").display().to_string(),
                exe: r"bin\larp.exe".to_owned(),
                famille: Famille::Jlvi,
                sha256_debut: "0000000000000000".to_owned(),
                sha256: None,
                options_connues: None,
                dll_attendues: None,
            },
            jeu: Some(base.join("jeu").display().to_string()),
            donnees: r"{racine}\donnees\{nom}".to_owned(),
            source_des_sauvegardes: base.join("vraies").display().to_string(),
            dossiers_proteges: None,
            cache: r"{racine}\cache\{nom}".to_owned(),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: Some(0),
            prefixe_journal: None,
            variables: vec![
                ("LARP_CACHE_DIR".to_owned(), "{cache}".to_owned()),
                ("LARP_DATA_DIR".to_owned(), "{donnees}".to_owned()),
                ("LARP_FRAME_RATE".to_owned(), "30".to_owned()),
                ("LARP_SHARPENING".to_owned(), "0.5".to_owned()),
            ],
            arguments: ["run", profils::TITRE_DU_JEU, "--execute", "--console", "series-s"]
                .iter()
                .map(|a| (*a).to_owned())
                .collect(),
            code_tiers: None,
            notes: None,
        };
        profils::ecrire_profil(&racine.join("profils"), &profil, Some(&racine)).unwrap();
        Self {
            dossier,
            racine,
            jlvi_json,
        }
    }

    fn edition(&self) -> Edition {
        Edition::ouvrir(&self.jlvi_json).unwrap()
    }

    fn ecrire_synchro(&self, texte_json: &str) -> PathBuf {
        let fichier = fichier_du_profil(&self.racine, "TEST");
        fs::create_dir_all(fichier.parent().unwrap()).unwrap();
        fs::write(&fichier, texte_json).unwrap();
        fichier
    }

    fn variables(&self) -> Vec<(String, String)> {
        self.edition().lire_profil("TEST").unwrap().variables
    }

    fn lus(&self) -> Vec<PathBuf> {
        fs::read_dir(self.racine.join(DOSSIER_LUS))
            .map(|entrees| entrees.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    }
}

fn sans_texte_manquant(rapport: &Rapport) {
    for ligne in rapport.lignes() {
        assert!(!ligne.contains("[texte manquant"), "{ligne}");
        // Un paramètre de texte resté sans valeur (un jeton de profil comme {donnees} peut être cité, lui).
        for parametre in [
            "{profil}",
            "{liste}",
            "{fichier}",
            "{raison}",
            "{valeur}",
            "{variable}",
            "{detail}",
        ] {
            assert!(!ligne.contains(parametre), "{ligne}");
        }
    }
}

#[test]
fn format_lu_comme_la_couche_l_ecrit() {
    // Le texte exact de `format_sync_json` (larp-hle\src\settings\sync.rs).
    let synchro = analyser(
        "{\n  \"version\": 1,\n  \"updated_unix_ms\": 1765540800000,\n  \"changes\": {\n    \"fov_third_on_foot\": \
         \"100\",\n    \"upscaler_sharpening\": \"default\"\n  },\n  \"env\": {\n    \"LARP_FOV_THIRD_ON_FOOT\": \"100\",\n    \
         \"LARP_SHARPENING\": \"\"\n  }\n}\n",
    )
    .unwrap();
    assert_eq!(synchro.mis_a_jour_ms, 1_765_540_800_000);
    assert_eq!(
        synchro.changements,
        [
            ("fov_third_on_foot".to_owned(), "100".to_owned()),
            ("upscaler_sharpening".to_owned(), "default".to_owned())
        ]
    );
    assert_eq!(
        synchro.variables,
        [
            ("LARP_FOV_THIRD_ON_FOOT".to_owned(), "100".to_owned()),
            ("LARP_SHARPENING".to_owned(), String::new())
        ]
    );
    // Sans `env` (MiniXS) : les changements seuls.
    assert!(
        analyser(r#"{"version": 1, "changes": {"reflex": "boost"}}"#)
            .unwrap()
            .variables
            .is_empty()
    );
    for mauvais in [
        "",
        "[]",
        r#"{"version": 2, "changes": {}}"#,
        r#"{"changes": {}}"#,
        r#"{"version": 1}"#,
        r#"{"version": 1, "changes": {"a": 1}}"#,
        r#"{"version": 1, "changes": {}, "env": ["LARP_FOV"]}"#,
    ] {
        let raison = analyser(mauvais).unwrap_err();
        assert!(!raison.contains("[texte manquant"), "{mauvais} : {raison}");
    }
}

#[test]
fn aucun_fichier_aucun_rapport() {
    let banc = Banc::nouveau("aucun");
    assert_eq!(synchroniser(&mut banc.edition(), "TEST"), None);
    assert_eq!(synchroniser(&mut banc.edition(), "INCONNU"), None);
}

/// Les variables qui passent les refus de la page Paramètres (hors mode avancé) sont reportées en une écriture, avec un
/// instantané de l'ancien profil ; chacune des autres est écartée avec sa raison ; le fichier est mis de côté.
#[test]
fn changements_reportes_dans_le_profil_puis_fichier_mis_de_cote() {
    let banc = Banc::nouveau("report");
    let code_tiers = r#""LARP_MODS_DIR": "D:\\mods","#; // jlvi-securite: lecture seule (refus attendu : code tiers)
    let fichier = banc.ecrire_synchro(&format!(
        "{}{code_tiers}{}",
        r#"{"version": 1, "updated_unix_ms": 1, "changes": {"fov_third_on_foot": "100", "frame_warp": "on"},
            "env": {"LARP_FOV_THIRD_ON_FOOT": "100", "LARP_SHARPENING": "", "LARP_FRAME_RATE": "30",
                    "LARP_FRAME_GENERATION": "2x", "LARP_DATA_DIR": "D:\\ailleurs", "#,
        r#""LARP_PIPELINE_WAIT_MS": "5", "LARP_INCONNUE": "1", "LARP_FOV_FIRST_VEHICLE": "101",
                    "LARP_SCREENSHOT_DIR": "D:\\captures", "LARP_FOV": "1", "LARP_LAUNCHER_SYNC": "0",
                    "LARP_RESOLUTION": "1920x1080\r\n"}}"#,
    ));
    let rapport = synchroniser(&mut banc.edition(), "test").expect("un rapport");
    sans_texte_manquant(&rapport);
    assert_eq!(rapport.erreur, None, "{:?}", rapport.lignes());
    assert_eq!(
        rapport.posees,
        [
            ("LARP_FOV_THIRD_ON_FOOT".to_owned(), "100".to_owned()),
            ("LARP_FRAME_GENERATION".to_owned(), "2x".to_owned())
        ]
    );
    assert_eq!(rapport.retirees, ["LARP_SHARPENING"]);
    assert_eq!(rapport.inchangees, ["LARP_FRAME_RATE"]);
    let refusees: Vec<&str> = rapport.refusees.iter().map(|(nom, _, _)| nom.as_str()).collect();
    assert_eq!(
        refusees,
        [
            "LARP_DATA_DIR",
            "LARP_MODS_DIR",
            "LARP_PIPELINE_WAIT_MS",
            "LARP_INCONNUE",
            "LARP_FOV_FIRST_VEHICLE",
            "LARP_SCREENSHOT_DIR",
            "LARP_FOV",
            "LARP_LAUNCHER_SYNC",
            "LARP_RESOLUTION"
        ]
    );
    assert!(rapport.refusees.iter().all(|(_, valeur, _)| !valeur.contains('\n')));
    // Le profil a changé, son ancienne version est gardée.
    let variables = banc.variables();
    let valeur = |nom: &str| variables.iter().find(|(n, _)| n == nom).map(|(_, v)| v.as_str());
    assert_eq!(valeur("LARP_FOV_THIRD_ON_FOOT"), Some("100"));
    assert_eq!(valeur("LARP_FRAME_GENERATION"), Some("2x"));
    assert_eq!(valeur("LARP_SHARPENING"), None);
    assert_eq!(valeur("LARP_DATA_DIR"), Some("{donnees}"));
    assert_eq!(valeur("LARP_FOV_FIRST_VEHICLE"), None);
    assert_eq!(rapport.instantanes.len(), 1);
    assert!(rapport.instantanes[0].is_file());
    // Le fichier lu est mis de côté sous la racine ; la partie suivante n'en trouve plus.
    assert!(!fichier.exists());
    let mis_de_cote = rapport.mis_de_cote.clone().expect("mis de côté");
    assert!(
        mis_de_cote.starts_with(banc.racine.join(DOSSIER_LUS)),
        "{}",
        mis_de_cote.display()
    );
    assert_eq!(banc.lus(), [mis_de_cote]);
    let lignes = rapport.lignes().join("\n");
    assert!(
        lignes.contains("fov_third_on_foot = 100") && lignes.contains("LARP_FRAME_GENERATION=2x"),
        "{lignes}"
    );
    assert_eq!(synchroniser(&mut banc.edition(), "TEST"), None);
}

/// Un fichier qui n'est pas du format attendu ne change rien, et il est mis de côté pour ne pas revenir.
#[test]
fn fichier_refuse_en_entier_sans_rien_changer() {
    let banc = Banc::nouveau("refuse");
    let avant = banc.variables();
    for mauvais in [
        "pas du json".to_owned(),
        r#"{"version": 3, "changes": {}, "env": {"LARP_FRAME_RATE": "60"}}"#.to_owned(),
        format!(
            r#"{{"version": 1, "changes": {{"x": "{}"}}, "env": {{"LARP_FRAME_RATE": "60"}}}}"#,
            "y".repeat(TAILLE_MAX as usize)
        ),
    ] {
        banc.ecrire_synchro(&mauvais);
        let rapport = synchroniser(&mut banc.edition(), "TEST").expect("un rapport");
        sans_texte_manquant(&rapport);
        assert!(rapport.erreur.is_some(), "{mauvais:.40}");
        assert!(!rapport.profil_modifie());
        assert!(rapport.mis_de_cote.is_some());
        assert_eq!(banc.variables(), avant);
    }
    assert_eq!(banc.lus().len(), 3);
}

/// `f10-sync` qui mène ailleurs par une jonction : rien n'est lu, déplacé ni reporté.
#[test]
fn jamais_a_travers_une_jonction() {
    let banc = Banc::nouveau("jonction");
    let ailleurs = banc.dossier.chemin().join("ailleurs");
    fs::create_dir_all(&ailleurs).unwrap();
    fs::write(
        ailleurs.join("TEST.json"),
        r#"{"version": 1, "changes": {}, "env": {"LARP_FRAME_RATE": "60"}}"#,
    )
    .unwrap();
    let lien = banc.racine.join(DOSSIER);
    jonction::creer(&lien, &ailleurs).expect("jonction (sans administrateur)");
    let avant = banc.variables();
    let rapport = synchroniser(&mut banc.edition(), "TEST").expect("un rapport");
    sans_texte_manquant(&rapport);
    assert!(rapport.erreur.is_some());
    assert_eq!(rapport.mis_de_cote, None);
    assert!(ailleurs.join("TEST.json").is_file());
    assert_eq!(banc.variables(), avant);
    fs::remove_dir(&lien).unwrap();
}
