//! Tests des commandes de la page Paramètres, sur une installation inventée dans un dossier temporaire propre à chaque
//! test : aucun ne lit ni n'écrit les vrais réglages.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use jlvi_core::config::Config;
use jlvi_core::empreintes;
use jlvi_core::profils::{self, Famille, Paquet, Profil};
use jlvi_core::textes::existe;

use super::*;

const PAGE: &str = include_str!("../../../ui/src/pages/parametres.ts");
const MAIN_TS: &str = include_str!("../../../ui/src/main.ts");
const FR_JSON: &str = include_str!("../../../jlvi-core/textes/fr.json");

/// Installation temporaire : racine avec `jlvi.json` et le profil `TEST`, faux jeu, faux paquet, fausses sauvegardes.
struct Installation {
    base: PathBuf,
    config: PathBuf,
    racine: PathBuf,
    jeu: PathBuf,
}

impl Installation {
    fn nouvelle(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("jlvi-ui-parametres-{nom}-{}-{rang}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let racine = base.join("racine");
        let jeu = base.join("jeu");
        let paquet = base.join("paquet");
        let sauvegardes = base.join("vraies-sauvegardes");
        for dossier in [
            racine.join("profils"),
            jeu.clone(),
            paquet.join("bin"),
            sauvegardes.clone(),
        ] {
            fs::create_dir_all(dossier).unwrap();
        }
        fs::write(paquet.join("bin").join("larp.exe"), "faux exe").unwrap();
        let config = racine.join("jlvi.json");
        let mut reglages = Config::nouvelle(&racine);
        reglages.drapeau_banc = Some(base.join("aucune-serie.flag"));
        reglages.ecrire(&config).unwrap();
        let sha = empreintes::empreinte_fichier(&paquet.join("bin").join("larp.exe"))
            .unwrap()
            .complete();
        let profil = Profil {
            nom: "TEST".to_owned(),
            libelle: "Profil de test".to_owned(),
            origine: None,
            paquet: Paquet {
                dossier: paquet.display().to_string(),
                exe: r"bin\larp.exe".to_owned(),
                famille: Famille::Larp,
                sha256_debut: sha[..16].to_owned(),
                sha256: Some(sha),
                options_connues: None,
                dll_attendues: None,
            },
            jeu: Some(jeu.display().to_string()),
            donnees: r"{racine}\donnees\{nom}".to_owned(),
            source_des_sauvegardes: sauvegardes.display().to_string(),
            dossiers_proteges: None,
            cache: r"{racine}\cache\{nom}".to_owned(),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: Some(0),
            prefixe_journal: None,
            variables: vec![
                ("LARP_CACHE_DIR".to_owned(), "{cache}".to_owned()),
                ("LARP_DATA_DIR".to_owned(), "{donnees}".to_owned()),
            ],
            arguments: [
                "run",
                r"{jeu}\game_scarlett_master.exe",
                "--execute",
                "--console",
                "series-s",
            ]
            .map(str::to_owned)
            .to_vec(),
            code_tiers: None,
            notes: None,
        };
        profils::ecrire_profil(&racine.join("profils"), &profil, Some(&racine)).unwrap();
        Self {
            base,
            config,
            racine,
            jeu,
        }
    }
}

impl Drop for Installation {
    fn drop(&mut self) {
        // Dossier créé par le test lui-même, sous %TEMP%.
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// Chaînes entre guillemets d'une source TypeScript (assez pour les clés de texte, toutes entre guillemets doubles).
fn chaines(source: &str) -> Vec<&str> {
    source.split('"').skip(1).step_by(2).collect()
}

fn forme_de_cle(texte: &str) -> bool {
    let segments: Vec<&str> = texte.split('.').collect();
    segments.len() >= 2
        && segments.iter().all(|s| {
            let mut c = s.chars();
            matches!(c.next(), Some('a'..='z')) && c.all(|x| matches!(x, 'a'..='z' | '0'..='9' | '_'))
        })
}

#[test]
fn cles_de_la_page_declarees_et_presentes() {
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    let familles: BTreeSet<&str> = fr
        .as_object()
        .unwrap()
        .keys()
        .filter_map(|cle| cle.split('.').next())
        .collect();
    let mut citees = BTreeSet::new();
    for chaine in chaines(PAGE) {
        let famille = chaine.split('.').next().unwrap_or_default();
        if forme_de_cle(chaine) && familles.contains(famille) {
            assert!(
                CLES_PARAMETRES.contains(&chaine),
                "parametres.ts cite la clé {chaine}, absente de CLES_PARAMETRES"
            );
            citees.insert(chaine);
        }
    }
    for cle in CLES_PARAMETRES {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
        // Toutes servent à la page, sauf le texte manquant (rendu par textes.ts).
        assert!(
            citees.contains(cle) || *cle == "app.texte_manquant",
            "{cle} n'est citée par aucune ligne de parametres.ts"
        );
    }
    let uniques: BTreeSet<&&str> = CLES_PARAMETRES.iter().collect();
    assert_eq!(uniques.len(), CLES_PARAMETRES.len(), "clé en double");
    assert_eq!(textes_parametres().len(), CLES_PARAMETRES.len());
    for cle in ["erreur.interne", "erreur.reglages_introuvables"] {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
    // La page est enregistrée, en bas de la barre latérale, avec sa commande de textes.
    assert!(MAIN_TS.contains("enregistrerPage(pageParametres);"));
    assert!(PAGE.contains("ordre: 90,"));
    assert!(PAGE.contains("const COMMANDE_TEXTES = \"textes_parametres\";"));
}

/// Chaque commande a sa permission, accordée par la capacité, figure dans `build.rs` et dans `main.rs`, et la page
/// n'en appelle pas d'autre.
#[test]
fn une_permission_par_commande() {
    let construction = include_str!("../../build.rs");
    let principal = include_str!("../main.rs");
    let capacite: serde_json::Value = serde_json::from_str(include_str!("../../capabilities/principale.json")).unwrap();
    let accordees: Vec<&str> = capacite["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    let manifeste = Path::new(env!("CARGO_MANIFEST_DIR"));
    for commande in COMMANDES_PARAMETRES {
        assert!(
            construction.contains(&format!("\"{commande}\",")),
            "{commande} absente de build.rs"
        );
        assert!(
            principal.contains(&format!("commandes_parametres::{commande},")),
            "{commande} absente de generate_handler!"
        );
        let permission = format!("allow-{}", commande.replace('_', "-"));
        assert!(accordees.contains(&permission.as_str()), "{permission} non accordée");
        let fichier = manifeste
            .join("permissions")
            .join("autogenerated")
            .join(format!("{commande}.toml"));
        assert!(fichier.is_file(), "{} absent", fichier.display());
    }
    for chaine in chaines(PAGE) {
        if chaine.starts_with("parametres_") {
            assert!(
                COMMANDES_PARAMETRES.contains(&chaine),
                "la page appelle {chaine}, inconnue"
            );
        }
    }
}

#[test]
fn lire_puis_modifier_sur_une_installation() {
    let installation = Installation::nouvelle("lire");
    let vue = lire(&installation.config).unwrap();
    assert_eq!(vue.profils, ["TEST"]);
    assert!(vue.refuses.is_empty());
    assert_eq!(vue.reglages.champs.len(), edition::CHAMPS_REGLAGES.len());
    assert_eq!(
        vue.export_propose,
        installation.racine.join(EXPORT_PROPOSE).display().to_string()
    );
    let compte = faire(
        &installation.config,
        Demande::ModifierProfil {
            profil: "TEST".into(),
            cle: "variables.LARP_FRAME_RATE".into(),
            saisie: "40".into(),
            avance: false,
        },
    )
    .unwrap();
    assert_eq!(compte.ecrits.len(), 1);
    let fiche = Edition::ouvrir(&installation.config)
        .unwrap()
        .fiche_profil("TEST")
        .unwrap();
    assert!(
        fiche
            .variables
            .iter()
            .any(|l| l.description.cle == "variables.LARP_FRAME_RATE")
    );
    // Le JSON rendu à la page : les champs de la lecture à plat, l'échec avec son genre.
    let json = serde_json::to_value(&vue).unwrap();
    assert_eq!(json["reglages"]["champs"][1]["cle"], "racine");
    assert!(json["reglages"]["champs"][1]["libelle"].is_string());
    let echec = faire(
        &installation.config,
        Demande::ModifierReglage {
            cle: "place_libre_minimum_go".into(),
            saisie: "abc".into(),
            avance: false,
        },
    )
    .unwrap_err();
    assert_eq!(serde_json::to_value(&echec).unwrap()["genre"], "refus");
}

#[test]
fn export_et_import_seulement_par_un_chemin_controle() {
    let installation = Installation::nouvelle("echange");
    let jlvi_avant = fs::read(&installation.config).unwrap();
    // Chemin relatif, réseau, autre extension, caractère de contrôle : refusés avant tout accès.
    for fichier in [
        "export.json",
        r"\\serveur\partage\export.json",
        &installation.racine.join("export.txt").display().to_string(),
        "D:\\a\nb.json",
    ] {
        for demande in [
            Demande::Exporter {
                fichier: fichier.to_owned(),
                remplacer: true,
            },
            Demande::Importer {
                fichier: fichier.to_owned(),
                avance: true,
            },
        ] {
            let echec = faire(&installation.config, demande).unwrap_err();
            assert_eq!(
                (echec.genre, echec.cle),
                (GenreEchec::Refus, "refus.valeur_refusee"),
                "{fichier}"
            );
        }
    }
    // Dans le dossier du jeu : refusé par le cœur, rien n'y est écrit.
    let dans_le_jeu = installation.jeu.join("export.json");
    let echec = faire(
        &installation.config,
        Demande::Exporter {
            fichier: dans_le_jeu.display().to_string(),
            remplacer: false,
        },
    )
    .unwrap_err();
    assert_eq!(echec.genre, GenreEchec::Refus, "{}", echec.message);
    assert!(!dans_le_jeu.exists());
    assert_eq!(fs::read(&installation.config).unwrap(), jlvi_avant);

    // Le fichier proposé : exporté, puis réimporté.
    let propose = lire(&installation.config).unwrap().export_propose;
    let compte = faire(
        &installation.config,
        Demande::Exporter {
            fichier: propose.clone(),
            remplacer: false,
        },
    )
    .unwrap();
    assert_eq!(compte.nombre, 1);
    let compte = faire(
        &installation.config,
        Demande::Importer {
            fichier: propose,
            avance: false,
        },
    )
    .unwrap();
    assert_eq!(compte.nombre, 1);
}

#[test]
fn creer_dupliquer_renommer_supprimer() {
    let installation = Installation::nouvelle("profils");
    let nouveau: NouveauProfil = serde_json::from_value(serde_json::json!({
        "nom": "NEUF",
        "libelle": null,
        "paquet": installation.base.join("paquet").display().to_string(),
        "exe": null,
        "famille": "larp",
        "sha256": null,
        "source_des_sauvegardes": installation.base.join("vraies-sauvegardes").display().to_string(),
        "jeu": installation.jeu.display().to_string(),
    }))
    .unwrap();
    faire(&installation.config, Demande::CreerProfil(nouveau)).unwrap();
    faire(
        &installation.config,
        Demande::DupliquerProfil {
            profil: "NEUF".into(),
            nouveau: "COPIE".into(),
        },
    )
    .unwrap();
    faire(
        &installation.config,
        Demande::RenommerProfil {
            profil: "COPIE".into(),
            nouveau: "AUTRE".into(),
        },
    )
    .unwrap();
    let compte = faire(
        &installation.config,
        Demande::SupprimerProfil { profil: "AUTRE".into() },
    )
    .unwrap();
    assert_eq!(compte.mis_de_cote.len(), 1);
    assert_eq!(lire(&installation.config).unwrap().profils, ["NEUF", "TEST"]);
    let lot = vec![
        Changement::valeur("pipelines_minimum", "100"),
        Changement::valeur("variables.LARP_REFLEX", "boost"),
    ];
    faire(
        &installation.config,
        Demande::ModifierLot {
            profil: "NEUF".into(),
            changements: lot,
            avance: false,
        },
    )
    .unwrap();
    let inconnu = faire(&installation.config, Demande::SupprimerProfil { profil: "G9".into() }).unwrap_err();
    assert_eq!(inconnu.genre, GenreEchec::Inconnu);
}

/// La démonstration de la fenêtre (lue par `ui\outils\demo.mjs`) montre le vrai schéma, dans chaque langue :
/// `ui\demo\schema-demo.json` en français, `ui\demo\schema-demo.en.json` en anglais. En retard : les relever avec
/// `jlvi-launcher.exe --langue fr parametres schema` et `jlvi-launcher.exe --langue en parametres schema`.
#[test]
fn schema_de_la_demonstration_a_jour() {
    use jlvi_core::textes::{Langue, dans_la_langue};
    for (langue, fichier, demo) in [
        (
            Langue::Francais,
            "schema-demo.json",
            include_str!("../../../ui/demo/schema-demo.json"),
        ),
        (
            Langue::Anglais,
            "schema-demo.en.json",
            include_str!("../../../ui/demo/schema-demo.en.json"),
        ),
    ] {
        let demo: serde_json::Value = serde_json::from_str(demo).unwrap();
        let vrai = dans_la_langue(langue, || serde_json::to_value(edition::schema()).unwrap());
        assert!(
            demo == vrai,
            "ui\\demo\\{fichier} ne suit plus le schéma : relève-le avec jlvi-launcher.exe --langue {} parametres schema",
            langue.code()
        );
    }
}
