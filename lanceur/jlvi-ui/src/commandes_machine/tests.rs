//! Tests des commandes de la page Machine, sur une machine inventée et un `jlvi.json` dans un dossier temporaire
//! propre à chaque test : aucun ne lit la vraie machine ni n'écrit les vrais réglages.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use jlvi_core::config::Config;
use jlvi_core::machine::{Carte, Disque, DossierJeu, Ecran, PaquetTrouve, Processeur};
use jlvi_core::textes::existe;

use super::*;

/// Source de la page, relue pour contrôler ses clés.
const PAGE: &str = include_str!("../../../ui/src/pages/machine.ts");
/// Textes de `fr.json`, pour reconnaître une clé citée par la page.
const FR_JSON: &str = include_str!("../../../jlvi-core/textes/fr.json");

/// Portable inventé : RTX 4070 Laptop de 8 Go et carte du processeur, le jeu et un paquet trouvés sur Q:.
fn machine_inventee() -> Machine {
    Machine {
        processeur: Processeur {
            modele: Some("Processeur Hybride Exemple H".to_owned()),
            coeurs: Some(14),
            processeurs_logiques: Some(20),
            coeurs_p: Some(6),
            coeurs_e: Some(8),
            processeurs_e: Some(8),
            avx2: Some(true),
            sse4a: Some(false),
            ..Processeur::default()
        },
        cartes: Some(vec![
            Carte::nouvelle("Intel(R) Iris(R) Xe Graphics", 0x8086, 128, None, false),
            Carte::nouvelle("NVIDIA GeForce RTX 4070 Laptop GPU", 0x10de, 8188, Some("581.57"), true),
        ]),
        memoire_vive_mo: Some(32_500),
        ecrans: Some(vec![Ecran {
            largeur: 2560,
            hauteur: 1600,
            frequence_hz: Some(165),
            principal: true,
        }]),
        windows: Some("11 24H2 (26100.1)".to_owned()),
        disques: Some(vec![Disque {
            racine: "Q:".to_owned(),
            libre_mo: 204_800,
            total_mo: 1_000_000,
        }]),
        jeux: vec![DossierJeu {
            dossier: r"Q:\Jeux\GTA6".to_owned(),
        }],
        paquets: vec![PaquetTrouve {
            dossier: r"Q:\Couches\jlvi\Larp".to_owned(),
            exe: r"bin\larp.exe".to_owned(),
            famille: "jlvi".to_owned(),
            jeu: None,
        }],
        recherche_complete: true,
    }
}

/// Dossier temporaire propre au test, retiré à la fin.
struct Temporaire(PathBuf);

impl Temporaire {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let chemin = std::env::temp_dir().join(format!("jlvi-ui-machine-{nom}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&chemin);
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        // Dossier créé par le test lui-même, sous %TEMP%.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn etat_dans(dossier: &Path) -> EtatMachine {
    EtatMachine::nouveau(
        Some(dossier.join("JLVI").join(config::NOM_FICHIER_CONFIG)),
        machine_inventee,
    )
}

#[test]
fn textes_de_la_page_presents() {
    let textes = textes_machine();
    assert_eq!(textes.len(), CLES_MACHINE.len(), "clé en double dans CLES_MACHINE");
    for (cle, valeur) in &textes {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
        assert!(!valeur.contains("[texte manquant"), "{cle}");
    }
    for cle in [
        "erreur.reglages_introuvables",
        "erreur.interne",
        "machine.paquet.libelle",
        "machine.page.perimee",
        "machine.page.enregistree",
        "machine.page.remplacee",
        "refus.racine",
        "raison.chemin_absolu",
    ] {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
}

/// Chaque clé citée par `ui\src\pages\machine.ts` est dans [`CLES_MACHINE`], et chacune de [`CLES_MACHINE`] y est
/// citée.
#[test]
fn cles_de_la_page_declarees() {
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    let cles_fr = fr.as_object().unwrap();
    let citees: Vec<&str> = PAGE
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|chaine| cles_fr.contains_key(*chaine))
        .collect();
    assert!(
        citees.len() >= 20,
        "trop peu de clés trouvées dans la page : {}",
        citees.len()
    );
    for cle in &citees {
        assert!(
            CLES_MACHINE.contains(cle),
            "machine.ts cite {cle}, absente de CLES_MACHINE"
        );
    }
    for cle in CLES_MACHINE {
        assert!(
            citees.contains(cle),
            "{cle} est dans CLES_MACHINE mais la page ne la cite pas"
        );
    }
    // Aucun emoji dans la page (la porte de l'interface les refuse aussi).
    assert!(
        PAGE.chars()
            .all(|c| (c as u32) < 0x2600 || matches!(c, '…' | '—' | '«' | '»' | '’')),
        "caractère hors du texte ordinaire"
    );
}

#[test]
fn premier_lancement_rien_n_est_ecrit_sans_clic() {
    let dossier = Temporaire::nouveau("premier");
    let etat = etat_dans(&dossier.0);
    let fichier = dossier.0.join("JLVI").join(config::NOM_FICHIER_CONFIG);
    assert_eq!(
        self::etat(&etat),
        Ok(EtatConfiguration {
            existe: false,
            fichier: fichier.display().to_string()
        })
    );

    let vue = proposer(&etat, None, None).expect("proposition");
    assert_eq!(vue.numero, 1);
    assert!(!vue.existe);
    assert_eq!(vue.racine, dossier.0.join("JLVI").display().to_string());
    assert!(!fichier.exists(), "proposer n'écrit rien");
    assert!(!dossier.0.join("JLVI").exists(), "proposer ne crée aucun dossier");
    let libelles: Vec<&str> = vue.decisions.iter().map(|d| d.libelle.as_str()).collect();
    assert_eq!(libelles.first(), Some(&"Carte graphique"));
    assert!(
        vue.decisions
            .iter()
            .all(|d| !d.raison.is_empty() && !d.valeur.is_empty())
    );
    assert!(vue.reglages.contains("LARP_UPSCALER=dlss"), "{}", vue.reglages);
    assert!(vue.json.contains("\"reglages\""), "{}", vue.json);
    assert_eq!(vue.machine.nombre_paquets, 1);
    assert_eq!(vue.machine.paquets.len(), 1);
    assert!(vue.machine.lignes.iter().all(|l| l.libelle != "Paquet de couche"));

    // Un autre numéro que celui de la dernière proposition affichée : rien n'est écrit.
    assert_eq!(enregistrer(&etat, 2, false).unwrap_err(), texte("machine.page.perimee"));
    assert!(!fichier.exists());

    let ecrit = enregistrer(&etat, 1, false).expect("écriture");
    assert!(!ecrit.remplacee);
    assert!(
        ecrit.message.starts_with("Configuration enregistrée"),
        "{}",
        ecrit.message
    );
    let config = Config::lire(&fichier).expect("jlvi.json relu");
    assert_eq!(
        config.vers_json().unwrap(),
        vue.json,
        "le fichier est exactement celui affiché"
    );
    let journal = fs::read_to_string(dossier.0.join("JLVI").join("journaux").join("jlvi.log")).unwrap();
    assert!(journal.contains("Configuration enregistrée"), "{journal}");
    assert!(self::etat(&etat).unwrap().existe);
}

#[test]
fn reglages_existants_remplaces_seulement_sur_confirmation() {
    let dossier = Temporaire::nouveau("remplacer");
    let etat = etat_dans(&dossier.0);
    let fichier = dossier.0.join("JLVI").join(config::NOM_FICHIER_CONFIG);
    let mut ancienne = Config::nouvelle(dossier.0.join("JLVI"));
    ancienne.place_libre_minimum_go = 42;
    ancienne.ecrire(&fichier).unwrap();
    let avant = fs::read(&fichier).unwrap();

    let vue = proposer(&etat, None, None).unwrap();
    assert!(vue.existe);
    let refus = enregistrer(&etat, vue.numero, false).unwrap_err();
    assert!(
        refus.contains("--remplacer") || refus.contains("existe déjà"),
        "{refus}"
    );
    assert_eq!(fs::read(&fichier).unwrap(), avant);

    let ecrit = enregistrer(&etat, vue.numero, true).expect("remplacement confirmé");
    assert!(ecrit.remplacee);
    assert_eq!(Config::lire(&fichier).unwrap().place_libre_minimum_go, 5);
}

#[test]
fn autre_racine_proposee_ou_refusee() {
    let dossier = Temporaire::nouveau("racine");
    let etat = etat_dans(&dossier.0);
    let vue = proposer(&etat, Some(r"  Q:\Donnees JLVI\  "), None).expect("autre racine");
    assert_eq!(vue.racine, r"Q:\Donnees JLVI");
    assert!(vue.json.contains(r#""racine": "Q:\\Donnees JLVI""#), "{}", vue.json);
    for (racine, attendu) in [
        (r"Q:\Jeux\GTA6\JLVI", "dossier du jeu"),
        (r"Q:\Couches\jlvi\Larp", "dossier d'un paquet"),
        ("relatif", "racine"),
        (r"\\serveur\partage", "réseau"),
    ] {
        let refus = proposer(&etat, Some(racine), None).unwrap_err();
        assert!(racine == "relatif" || refus.starts_with("Refus"), "{racine} : {refus}");
        assert!(refus.contains(attendu), "{racine} : {refus}");
    }
    let longue = format!(r"Q:\{}", "a".repeat(2000));
    assert!(proposer(&etat, Some(&longue), None).unwrap_err().starts_with("Refus"));
    assert!(
        proposer(&etat, Some("Q:\\x\u{7}"), None)
            .unwrap_err()
            .starts_with("Refus")
    );
    // Vide : la racine par défaut.
    let defaut = proposer(&etat, Some("   "), None).unwrap();
    assert_eq!(defaut.racine, dossier.0.join("JLVI").display().to_string());
    // Une proposition refusée ne remplace pas la dernière affichée.
    assert_eq!(defaut.numero, 2);
}

#[test]
fn emplacement_des_reglages_inconnu() {
    let etat = EtatMachine::nouveau(None, machine_inventee);
    assert_eq!(self::etat(&etat).unwrap_err(), texte("erreur.reglages_introuvables"));
    assert!(proposer(&etat, None, None).is_err());
}
