//! Tests des commandes de lecture, sur des fichiers inventés dans un dossier temporaire propre à chaque test.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use jlvi_core::textes::existe;

use super::*;

/// Clés que le module emploie lui-même, hors [`CLES_INTERFACE`].
const CLES_RUST: &[&str] = &[
    "erreur.interne",
    "erreur.lecture",
    "erreur.reglages_introuvables",
    "unite.date_heure",
    "unite.minutes_secondes",
    "unite.pourcent",
    "unite.ms",
    "bilans.date_utc",
    "bilans.saccades_sur",
    "bilans.moyenne",
    "bilans.ecart",
    "bilans.journal_refuse",
    "bilans.methode_entree",
    "bilans.methode_blocs",
    "bilans.methode_calcul",
    "bilans.methode_banc",
    "diagnostic.conseil_vram",
    "journal.action.refus",
    "journal.action.lancement",
    "journal.action.fin",
    "journal.action.copie",
    "journal.action.suppression",
    "shaders.chauffe.aucun_journal",
    "shaders.chauffe.journal",
    "shaders.chauffe.refaits",
    "shaders.chauffe.releve",
    "shaders.chauffe.ligne_en_cours",
];

/// Sources TypeScript des pages, relues pour vérifier leurs clés de texte.
const SOURCES_TS: &[(&str, &str)] = &[
    ("main.ts", include_str!("../../../ui/src/main.ts")),
    ("pages/commun.ts", include_str!("../../../ui/src/pages/commun.ts")),
    ("pages/bilans.ts", include_str!("../../../ui/src/pages/bilans.ts")),
    (
        "pages/diagnostic.ts",
        include_str!("../../../ui/src/pages/diagnostic.ts"),
    ),
    ("pages/journal.ts", include_str!("../../../ui/src/pages/journal.ts")),
    ("pages/shaders.ts", include_str!("../../../ui/src/pages/shaders.ts")),
];

const FR_JSON: &str = include_str!("../../../jlvi-core/textes/fr.json");

/// En-tête de `play-summary.py` (`HISTORY_FIELDS`), sans les quatre colonnes du lanceur.
const ENTETE_ANCIEN: &str = "log,world_entered_utc,measured_s,real_fps,block_median,block_slowest,hold30_pct,blocks,\
                             longest_drop_s,blocks_with_100ms,worst_frame_ms,draws_mean,menu_blocks,window,alt_enter,render";

/// Dossier temporaire propre au test (sous `%TEMP%`), retiré à la fin du test. Il tient lieu de racine de JLVI.
struct DossierEssai {
    racine: PathBuf,
}

impl DossierEssai {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let racine = std::env::temp_dir().join(format!("jlvi-ui-lecture-{}-{rang}-{nom}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        fs::create_dir_all(racine.join(DOSSIER_JOURNAUX)).expect("dossier temporaire");
        Self { racine }
    }

    fn emplacements(&self) -> Emplacements {
        Emplacements::depuis_racine(self.racine.clone())
    }

    fn journaux(&self) -> PathBuf {
        self.racine.join(DOSSIER_JOURNAUX)
    }

    /// Écrit `contenu` dans `journaux\<nom>` et rend son chemin.
    fn ecrire(&self, nom: &str, contenu: &[u8]) -> PathBuf {
        let chemin = self.journaux().join(nom);
        fs::write(&chemin, contenu).expect("écriture de test");
        chemin
    }

    fn ajouter(&self, nom: &str, contenu: &[u8]) {
        let mut fichier = fs::OpenOptions::new()
            .append(true)
            .open(self.journaux().join(nom))
            .expect("ouverture de test");
        fichier.write_all(contenu).expect("ajout de test");
    }
}

impl Drop for DossierEssai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn horodatage(jour: u8, heure: u8, minute: u8, seconde: u8) -> Horodatage {
    Horodatage::nouveau(2026, 12, jour, heure, minute, seconde).expect("horodatage de test")
}

/// Ligne de `parties.csv` au format courant (20 colonnes).
fn ligne_courante(log: &str, ips: &str, profil: &str, prereglage: &str, prets: &str) -> String {
    format!(
        "{log},2026-12-10T11:52:00,153,{ips},25.1,12.7,13,30,118,8,2671,2360,0,1792x971,2,960x544,{profil},\
         9914372c572606bd0123456789abcdef0123456789abcdef0123456789abcdef,{prereglage},{prets}\r\n"
    )
}

fn entete_courant() -> String {
    format!("{}\r\n", bilan::COLONNES_HISTORIQUE.join(","))
}

// ----- clés et permissions ----------------------------------------------------------------------------------------

#[test]
fn cles_utilisees_presentes() {
    let absentes: Vec<&str> = CLES_INTERFACE
        .iter()
        .chain(CLES_RUST)
        .copied()
        .filter(|cle| !existe(cle))
        .collect();
    assert!(absentes.is_empty(), "clés absentes de fr.json : {absentes:?}");
    let uniques: BTreeSet<&str> = CLES_INTERFACE.iter().copied().collect();
    assert_eq!(uniques.len(), CLES_INTERFACE.len(), "clé en double dans CLES_INTERFACE");
}

#[test]
fn textes_interface_complets() {
    let textes = textes_interface();
    assert_eq!(textes.len(), CLES_INTERFACE.len());
    for (cle, texte) in &textes {
        // Le modèle du texte manquant contient lui-même ces mots : seules les autres clés sont vérifiées.
        if *cle != "app.texte_manquant" {
            assert!(!texte.contains("[texte manquant"), "{cle} : {texte}");
        }
    }
    assert_eq!(textes["onglet.bilans"], "Bilans");
    assert_eq!(textes["app.texte_manquant"], "[texte manquant\u{a0}: {cle}]");
}

/// Chaînes entre guillemets doubles d'une source TypeScript, hors commentaires et autres chaînes.
fn chaines_ts(source: &str) -> Vec<String> {
    let mut chaines = Vec::new();
    let mut caracteres = source.chars().peekable();
    while let Some(c) = caracteres.next() {
        match c {
            '/' if caracteres.peek() == Some(&'/') => {
                for d in caracteres.by_ref() {
                    if d == '\n' {
                        break;
                    }
                }
            }
            '/' if caracteres.peek() == Some(&'*') => {
                caracteres.next();
                let mut precedent = ' ';
                for d in caracteres.by_ref() {
                    if precedent == '*' && d == '/' {
                        break;
                    }
                    precedent = d;
                }
            }
            '"' | '\'' | '`' => {
                let mut chaine = String::new();
                while let Some(d) = caracteres.next() {
                    match d {
                        '\\' => {
                            if let Some(e) = caracteres.next() {
                                chaine.push(e);
                            }
                        }
                        _ if d == c => break,
                        _ => chaine.push(d),
                    }
                }
                if c == '"' {
                    chaines.push(chaine);
                }
            }
            _ => {}
        }
    }
    chaines
}

fn forme_de_cle(texte: &str) -> bool {
    let segments: Vec<&str> = texte.split('.').collect();
    segments.len() >= 2
        && segments.iter().all(|s| {
            let mut c = s.chars();
            matches!(c.next(), Some('a'..='z')) && c.all(|x| matches!(x, 'a'..='z' | '0'..='9' | '_'))
        })
}

/// Toute clé de texte citée par une page (une chaîne de la forme `famille.nom` dont la famille existe dans
/// `fr.json`) figure dans [`CLES_INTERFACE`] : sinon la page afficherait « [texte manquant…] ».
#[test]
fn cles_des_pages_declarees() {
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    let familles: BTreeSet<&str> = fr
        .as_object()
        .unwrap()
        .keys()
        .filter_map(|cle| cle.split('.').next())
        .collect();
    let mut citees = 0;
    for (fichier, source) in SOURCES_TS {
        for chaine in chaines_ts(source) {
            let famille = chaine.split('.').next().unwrap_or_default();
            if forme_de_cle(&chaine) && familles.contains(famille) {
                citees += 1;
                assert!(
                    CLES_INTERFACE.contains(&chaine.as_str()),
                    "{fichier} cite la clé {chaine}, absente de CLES_INTERFACE"
                );
            }
        }
    }
    assert!(
        citees >= 30,
        "trop peu de clés trouvées dans les pages ({citees}) : la relecture est-elle cassée ?"
    );
}

/// Chaque commande a sa permission, accordée par la capacité, et figure dans `build.rs` et dans `main.rs`.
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
    for commande in COMMANDES_LECTURE {
        assert!(
            construction.contains(&format!("\"{commande}\"")),
            "{commande} absente de build.rs"
        );
        assert!(
            principal.contains(&format!("commandes_lecture::{commande}")),
            "{commande} absente de generate_handler!"
        );
        let permission = format!("allow-{}", commande.replace('_', "-"));
        assert!(accordees.contains(&permission.as_str()), "{permission} non accordée");
        let toml = manifeste
            .join("permissions")
            .join("autogenerated")
            .join(format!("{commande}.toml"));
        let contenu = fs::read_to_string(&toml).unwrap_or_else(|e| panic!("{} : {e}", toml.display()));
        assert!(
            contenu.contains(&format!("commands.allow = [\"{commande}\"]")),
            "{contenu}"
        );
    }
}

// ----- emplacements -----------------------------------------------------------------------------------------------

#[test]
fn emplacements_tires_des_reglages() {
    let essai = DossierEssai::nouveau("reglages");
    let racine = essai.racine.join("donnees-jlvi");
    let reglages = essai.racine.join("jlvi.json");
    let json = serde_json::json!({ "format": 1, "racine": racine.display().to_string() });
    fs::write(&reglages, json.to_string()).unwrap();
    let emplacements = Emplacements::depuis_reglages(&reglages).unwrap();
    assert_eq!(emplacements.journaux, racine.join("journaux"));
    assert_eq!(emplacements.historique(), racine.join("journaux").join("parties.csv"));
    assert_eq!(emplacements.journal_lanceur(), racine.join("journaux").join("jlvi.log"));

    // Réglages absents : la racine est le dossier du fichier, rien n'est écrit.
    let absent = essai.racine.join("autre").join("jlvi.json");
    let defaut = Emplacements::depuis_reglages(&absent).unwrap();
    assert_eq!(defaut.racine, essai.racine.join("autre"));
    assert!(!absent.exists());

    // Réglages invalides : refus en français.
    fs::write(&reglages, "{\"format\": 1}").unwrap();
    let erreur = Emplacements::depuis_reglages(&reglages).unwrap_err();
    assert!(erreur.starts_with("Les réglages du lanceur sont invalides"), "{erreur}");
}

// ----- historique des parties -------------------------------------------------------------------------------------

#[test]
fn historique_absent_ou_vide() {
    let essai = DossierEssai::nouveau("historique-vide");
    let absent = historique(&essai.emplacements()).unwrap();
    assert!(!absent.present);
    assert!(absent.parties.is_empty() && absent.moyennes.is_empty());
    assert!(absent.fichier.ends_with("parties.csv"));

    essai.ecrire(FICHIER_HISTORIQUE, b"");
    let vide = historique(&essai.emplacements()).unwrap();
    assert!(vide.present && vide.parties.is_empty() && !vide.entete_ancien);

    essai.ecrire(FICHIER_HISTORIQUE, entete_courant().as_bytes());
    let entete_seul = historique(&essai.emplacements()).unwrap();
    assert!(entete_seul.present && entete_seul.parties.is_empty() && !entete_seul.entete_ancien);
}

#[test]
fn historique_du_plus_recent_au_plus_ancien() {
    let essai = DossierEssai::nouveau("historique-courant");
    let contenu = [
        entete_courant(),
        ligne_courante("G7-20261210-125100.log", "24.46", "G7 keep", "leger", "oui"),
        ligne_courante("H4-20261211-142201.log", "25.08", "H4 keep", "net", "oui"),
        ligne_courante("H6-20261211-164012-2.log", "17.85", "H6 keep", "personnalise", "non"),
    ]
    .concat();
    essai.ecrire(FICHIER_HISTORIQUE, contenu.as_bytes());
    let h = historique(&essai.emplacements()).unwrap();
    assert!(h.present && !h.entete_ancien);
    let journaux: Vec<&str> = h.parties.iter().map(|p| p.journal.as_str()).collect();
    assert_eq!(
        journaux,
        [
            "H6-20261211-164012-2.log",
            "H4-20261211-142201.log",
            "G7-20261210-125100.log"
        ]
    );
    let g7 = &h.parties[2];
    assert_eq!(g7.date, "10/12/2026 à 12:51");
    assert_eq!(g7.profil, "G7 keep");
    assert_eq!(g7.prereglage, "Léger");
    assert_eq!(g7.paquet, "9914372c572606bd");
    assert_eq!(g7.shaders_prets, Some(true));
    assert_eq!(g7.temps_mesure, "2\u{a0}min\u{a0}33\u{a0}s");
    assert_eq!(g7.vraies_ips, "24,46");
    assert_eq!(g7.vraies_ips_valeur, Some(24.46));
    assert_eq!(g7.mediane, "25,1");
    assert_eq!(g7.plus_lent, "12,7");
    assert_eq!(g7.tenue, "13\u{a0}%");
    assert_eq!(g7.saccades, "8 sur 30");
    assert_eq!(g7.pire_image, "2\u{a0}671\u{a0}ms");
    assert_eq!(g7.fenetre, "1792x971");
    assert!(g7.detail_possible);
    assert_eq!(h.parties[0].shaders_prets, Some(false));
    assert_eq!(h.parties[0].prereglage, "Personnalisé");
    assert!(h.parties[0].detail_possible);
}

/// Un `parties.csv` commencé par `play-summary.py` (16 colonnes) se lit par le nom des colonnes ; le profil vient
/// du nom du journal.
#[test]
fn historique_d_un_ancien_format() {
    let essai = DossierEssai::nouveau("historique-ancien");
    let contenu = format!(
        "{ENTETE_ANCIEN}\r\n\
         G7-20261210-125100.log,2026-12-10T11:52:00,153,24.46,25.1,12.7,13,30,118,8,2671,2360,0,1792x971,2,960x544\r\n\
         journal-du-banc.log,2026-12-09T08:05:30,90,28.4,28.5,27.0,60,18,10,0,95,,1,,0,\r\n"
    );
    essai.ecrire(FICHIER_HISTORIQUE, contenu.as_bytes());
    let h = historique(&essai.emplacements()).unwrap();
    assert!(h.present && h.entete_ancien);
    assert_eq!(h.parties.len(), 2);
    let banc = &h.parties[0];
    assert_eq!(banc.journal, "journal-du-banc.log");
    assert!(
        !banc.detail_possible,
        "un nom qui n'est pas celui d'un journal de partie n'ouvre aucun détail"
    );
    assert_eq!(banc.date, "09/12/2026 à 08:05 (UTC)");
    assert_eq!(banc.profil, "");
    assert_eq!(banc.prereglage, "");
    assert_eq!(banc.paquet, "");
    assert_eq!(banc.shaders_prets, None);
    assert_eq!(banc.vraies_ips, "28,4");
    assert_eq!(banc.temps_mesure, "1\u{a0}min\u{a0}30\u{a0}s");
    assert_eq!(banc.fenetre, "");
    let g7 = &h.parties[1];
    assert_eq!(g7.profil, "G7");
    assert_eq!(g7.date, "10/12/2026 à 12:51");
    assert_eq!(g7.shaders_prets, None);
    assert!(h.moyennes.is_empty(), "une seule partie par profil : aucune moyenne");
}

#[test]
fn historique_aux_lignes_abimees() {
    let essai = DossierEssai::nouveau("historique-abime");
    let contenu = [
        "\u{feff}".to_owned(),
        entete_courant(),
        "\r\n".to_owned(),
        // Champs entre guillemets, avec virgule, guillemet doublé et fin de ligne.
        "\"G7-20261210-125100.log\",2026-12-10T11:52:00,abc,\"24.46\",,,,,,,,,,\"1792x971, \"\"a\"\"\r\nb\",,,\"G7, keep\",,,\r\n"
            .to_owned(),
        // Ligne courte, caractère de contrôle, et une ligne qui finit au milieu (sans fin de ligne).
        "x\u{7}-20261210-125100.log,,\r\n".to_owned(),
        "H4-20261211-142201.log,,60,2".to_owned(),
    ]
    .concat();
    essai.ecrire(FICHIER_HISTORIQUE, contenu.as_bytes());
    let h = historique(&essai.emplacements()).unwrap();
    assert!(!h.entete_ancien, "le BOM et les blancs de l'en-tête sont ignorés");
    assert_eq!(h.parties.len(), 3);
    let coupee = &h.parties[0];
    assert_eq!(coupee.journal, "H4-20261211-142201.log");
    assert_eq!(coupee.temps_mesure, "1\u{a0}min\u{a0}00\u{a0}s");
    assert_eq!(coupee.vraies_ips, "2,0");
    let controle = &h.parties[1];
    assert_eq!(controle.journal, "x\u{fffd}-20261210-125100.log");
    assert!(!controle.detail_possible);
    let guillemets = &h.parties[2];
    assert_eq!(guillemets.profil, "G7, keep");
    assert_eq!(guillemets.vraies_ips, "24,46");
    assert_eq!(guillemets.temps_mesure, "", "valeur illisible : vide");
    assert_eq!(guillemets.fenetre, "1792x971, \"a\"\u{fffd}\u{fffd}b");
}

#[test]
fn csv_comme_le_module_de_python() {
    assert!(enregistrements_csv("").is_empty());
    assert_eq!(enregistrements_csv("a,b\r\n\r\nc"), [vec!["a", "b"], vec!["c"]]);
    assert_eq!(enregistrements_csv("\"\"\r\n"), [vec![""]]);
    assert_eq!(enregistrements_csv("a,\r\n"), [vec!["a", ""]]);
    assert_eq!(
        enregistrements_csv("\"a\"\"b\",\"c\nd\"\re"),
        [vec!["a\"b", "c\nd"], vec!["e"]]
    );
    assert_eq!(enregistrements_csv("\"ouvert,jamais"), [vec!["ouvert,jamais"]]);
    assert_eq!(enregistrements_csv("\"a\"b,c"), [vec!["ab", "c"]]);
}

#[test]
fn moyennes_des_parties_comparables() {
    let essai = DossierEssai::nouveau("moyennes");
    let contenu = [
        entete_courant(),
        ligne_courante("G7-20261209-100000.log", "20.0", "G7 keep", "leger", "oui"),
        ligne_courante("G7-20261210-100000.log", "24.93", "G7 keep", "leger", "oui"),
        ligne_courante("G7-20261210-125100.log", "24.46", "G7 keep", "leger", ""),
        ligne_courante("G7-20261211-100000.log", "10.0", "G7 keep", "leger", "non"),
        ligne_courante("G7-20261211-110500.log", "24.71", "G7 keep", "net", "oui"),
        ligne_courante("H4-20261211-142201.log", "25.08", "H4 keep", "leger", "oui"),
    ]
    .concat();
    essai.ecrire(FICHIER_HISTORIQUE, contenu.as_bytes());
    let h = historique(&essai.emplacements()).unwrap();
    assert_eq!(h.moyennes.len(), 1, "H4 keep n'a qu'une partie : {:?}", h.moyennes);
    let g7 = &h.moyennes[0];
    assert_eq!(g7.profil, "G7 keep");
    assert_eq!(g7.nombre, 3);
    // (24,71 + 24,46 + 24,93) / 3 = 24,70 ; la partie aux shaders non prêts et la plus ancienne sont écartées.
    assert_eq!(
        g7.texte,
        "Moyenne des 3 dernières parties de G7 keep\u{a0}: 24,70 vraies images/s"
    );
    assert_eq!(
        g7.texte_ecart,
        "Dernière partie\u{a0}: +0,01\u{a0}i/s par rapport à la moyenne de G7 keep"
    );
}

// ----- détail d'un bilan ------------------------------------------------------------------------------------------

#[test]
fn detail_d_un_bilan() {
    let essai = DossierEssai::nouveau("detail");
    let nom = "G7-20261201-200000.log";
    essai.ecrire(nom, include_bytes!("../../../tests/donnees/bilan/monde-stable.log"));
    let d = detail(&essai.emplacements(), nom).unwrap();
    assert_eq!(d.journal, nom);
    assert_eq!(d.vraies_ips.as_deref(), Some("29,92"));
    assert_eq!(d.tenue_pct, Some(92));
    assert_eq!(d.lignes[0], format!("Bilan de la partie ({nom}), mesuré comme au banc"));
    assert!(d.lignes.len() >= 7, "{:?}", d.lignes);
    assert_eq!(d.methode.len(), 4);
    assert!(d.methode[0].contains("30\u{a0}s"), "{}", d.methode[0]);
    assert!(d.methode[1].contains("300 objets"), "{}", d.methode[1]);

    // Partie fermée dans les menus : une seule phrase, pas de chiffre, puis la fin de la partie.
    let menus = "G7-20261201-210000.log";
    essai.ecrire(
        menus,
        include_bytes!("../../../tests/donnees/bilan/menus-seulement.log"),
    );
    let d = detail(&essai.emplacements(), menus).unwrap();
    assert_eq!(d.vraies_ips, None);
    assert_eq!(d.lignes.len(), 2, "{:?}", d.lignes);
    assert!(d.lignes[0].contains("pas d'entrée dans le monde"), "{:?}", d.lignes);
    assert_eq!(
        d.lignes[1],
        "Fin de partie\u{a0}: aucune perte de la carte graphique dans le journal"
    );
}

#[test]
fn detail_refuse_tout_autre_nom() {
    let essai = DossierEssai::nouveau("detail-refus");
    essai.ecrire("jlvi.log", b"2026-12-11 21:04:05  Lancement\n");
    essai.ecrire(FICHIER_HISTORIQUE, entete_courant().as_bytes());
    let ailleurs = essai.racine.join("G7-20261201-200000.log");
    fs::write(&ailleurs, b"hors du dossier des journaux").unwrap();
    let ailleurs = ailleurs.display().to_string();
    fs::create_dir_all(essai.journaux().join("H4-20261201-200000.log")).unwrap();
    let refusables = [
        "",
        "jlvi.log",
        "parties.csv",
        "..\\G7-20261201-200000.log",
        "../G7-20261201-200000.log",
        "sous/G7-20261201-200000.log",
        ailleurs.as_str(),
        "C:G7-20261201-200000.log",
        "G7-20261201-200000.log:flux",
        "G7-20261201-200000.log\u{0}",
        ".G7-20261201-200000.log",
        "G7-20261301-200000.log",
        "H4-20261201-200000.log",
    ];
    for nom in refusables {
        let erreur = detail(&essai.emplacements(), nom).unwrap_err();
        assert!(erreur.starts_with("Refus\u{a0}:"), "{nom:?} : {erreur}");
    }
}

#[test]
fn detail_d_un_journal_absent() {
    let essai = DossierEssai::nouveau("detail-absent");
    let erreur = detail(&essai.emplacements(), "G7-20261201-200000.log").unwrap_err();
    assert!(erreur.starts_with("Impossible de lire "), "{erreur}");
    assert!(erreur.contains("G7-20261201-200000.log"), "{erreur}");
}

// ----- diagnostic -------------------------------------------------------------------------------------------------

/// Le vrai relevé du PC, en lecture seule : des lignes en français, « inconnu » pour ce qui ne se lit pas.
#[test]
fn diagnostic_en_lecture_seule() {
    let essai = DossierEssai::nouveau("diagnostic");
    let d = diagnostic_du_pc(Some(&essai.emplacements()));
    assert!(d.lignes.len() >= 10, "{:?}", d.lignes);
    assert_eq!(d.lignes[0].libelle, "Carte graphique");
    assert!(d.lignes.iter().any(|l| l.libelle == "JLVI"));
    for ligne in &d.lignes {
        assert!(
            !ligne.valeur.is_empty() && !ligne.valeur.contains("[texte manquant"),
            "{ligne:?}"
        );
        if !ligne.connue {
            assert_eq!(ligne.valeur, "inconnu");
        }
    }
    if let Some(conseil) = &d.conseil {
        assert!(conseil.starts_with("Avec "), "{conseil}");
    }
    let sans_reglages = diagnostic_du_pc(None);
    assert_eq!(sans_reglages.lignes.len(), d.lignes.len());
}

/// Le diagnostic donne, pour chaque profil, la taille de rendu calculée d'après sa sortie et son échelle (vodka
/// 0.6.3), en lisant les profils et les réglages du lanceur sans rien écrire.
#[test]
fn diagnostic_donne_la_taille_de_rendu_de_chaque_profil() {
    let installation = crate::commun_essais::Installation::nouvelle("diagnostic-rendu");
    let mut reglages = crate::commun_essais::ReglagesProfil::scenario("03-partie-3-minutes.txt");
    reglages.variables = vec![
        ("LARP_UPSCALER".to_owned(), "dlss".to_owned()),
        ("LARP_UPSCALER_SCALE".to_owned(), "0.5".to_owned()),
        ("LARP_RESOLUTION".to_owned(), "1920x1080".to_owned()),
    ];
    installation.ecrire_profil(&reglages);
    let emplacements = Emplacements::depuis_reglages(&installation.config).unwrap();
    let d = diagnostic_du_pc(Some(&emplacements));
    let rendu: Vec<&LigneDiagnostic> = d
        .lignes
        .iter()
        .filter(|ligne| ligne.libelle.starts_with("Rendu · "))
        .collect();
    assert_eq!(rendu.len(), 1, "{:?}", d.lignes);
    assert_eq!(rendu[0].libelle, "Rendu · TEST");
    assert!(rendu[0].connue);
    assert!(
        rendu[0]
            .valeur
            .starts_with("rendu 960x544 pour une sortie 1920x1080, échelle 0,5 (DLSS)"),
        "{}",
        rendu[0].valeur
    );
    // Le jeu garde sa propre mise à l'échelle : le libellé TAAU, sans taille calculée.
    reglages.variables = vec![("LARP_UPSCALER".to_owned(), "off".to_owned())];
    installation.ecrire_profil(&reglages);
    let config = Config::charger_ou_defaut(&installation.config).unwrap();
    let taau = lignes_de_rendu(&config, Some((2560, 1440)));
    assert!(taau[0].valeur.starts_with("TAAU"), "{}", taau[0].valeur);
    // Le diagnostic n'a rien écrit : ni le profil, ni sa copie (dont settings.ini est seulement cherché).
    let profil = installation.racine.join("profils").join("test.json");
    let apres = fs::read(&profil).unwrap();
    let _ = lignes_de_rendu(&config, None);
    assert_eq!(fs::read(&profil).unwrap(), apres);
    assert!(!installation.copie().exists());
}

// ----- journal du lanceur -----------------------------------------------------------------------------------------

#[test]
fn journal_du_lanceur_absent() {
    let essai = DossierEssai::nouveau("lanceur-absent");
    let j = actions_du_lanceur(&essai.emplacements()).unwrap();
    assert!(!j.present && j.entrees.is_empty() && !j.plus_anciennes);
    assert!(j.fichier.ends_with("jlvi.log"));
}

/// Entrées sur plusieurs lignes, sorte de chaque action, et dernière ligne coupée en plein milieu laissée de côté.
#[test]
fn journal_du_lanceur_coupe_en_pleine_ligne() {
    let essai = DossierEssai::nouveau("lanceur");
    let lanceur = JournalLanceur::dans(essai.journaux());
    let refus = texte_avec(
        "journal.action.refus",
        &[("profil", "H6 keep"), ("raison", "shaders non prêts")],
    );
    let lancement = texte_avec(
        "journal.action.lancement",
        &[("profil", "G7 keep"), ("journal", "G7-20261211-210405.log")],
    );
    let copie = texte_avec(
        "journal.action.copie",
        &[("source", "la source"), ("destination", "la copie")],
    );
    lanceur.ajouter_a(horodatage(11, 16, 39, 58), &refus).unwrap();
    lanceur
        .ajouter_a(horodatage(11, 16, 40, 0), "Alerte\npremière suite\nseconde suite")
        .unwrap();
    lanceur.ajouter_a(horodatage(11, 21, 4, 4), &copie).unwrap();
    lanceur.ajouter_a(horodatage(11, 21, 4, 5), &lancement).unwrap();
    essai.ajouter("jlvi.log", "2026-12-11 21:16:05  Fin de partie de G7 k".as_bytes());

    let j = actions_du_lanceur(&essai.emplacements()).unwrap();
    assert!(j.present && !j.plus_anciennes);
    let genres: Vec<&str> = j.entrees.iter().map(|e| e.genre).collect();
    assert_eq!(
        genres,
        ["lancement", "copie", "autre", "refus"],
        "la ligne coupée n'est pas lue"
    );
    assert_eq!(j.entrees[0].quand, "11/12/2026 à 21:04:05");
    assert_eq!(j.entrees[0].message, lancement);
    assert_eq!(j.entrees[2].message, "Alerte\npremière suite\nseconde suite");
    assert_eq!(j.entrees[3].message, refus);

    // La ligne finie à l'écriture suivante est lue.
    essai.ajouter("jlvi.log", "eep, code 0\n".as_bytes());
    let j = actions_du_lanceur(&essai.emplacements()).unwrap();
    assert_eq!(j.entrees[0].genre, "fin");
    assert_eq!(j.entrees[0].quand, "11/12/2026 à 21:16:05");
}

#[test]
fn journal_du_lanceur_long_garde_la_fin() {
    let essai = DossierEssai::nouveau("lanceur-long");
    let lanceur = JournalLanceur::dans(essai.journaux());
    let mut contenu = String::new();
    for rang in 0..8000 {
        let quand = horodatage(1 + (rang / 1000) as u8, 10, (rang / 60 % 60) as u8, (rang % 60) as u8);
        contenu.push_str(&format!("{}  Action numéro {rang}\n", quand.pour_journal()));
    }
    essai.ecrire("jlvi.log", contenu.as_bytes());
    lanceur
        .ajouter_a(horodatage(20, 12, 0, 0), "Dernière action\nsa suite")
        .unwrap();
    let j = actions_du_lanceur(&essai.emplacements()).unwrap();
    assert!(j.plus_anciennes);
    assert_eq!(j.entrees.len(), ENTREES_JOURNAL_MAX);
    assert_eq!(j.entrees[0].message, "Dernière action\nsa suite");
    assert_eq!(j.entrees[1].message, "Action numéro 7999");
    assert!(
        j.entrees.iter().all(|e| !e.quand.is_empty()),
        "aucun morceau de ligne en tête de fenêtre"
    );
}

// ----- chauffe des shaders ----------------------------------------------------------------------------------------

#[test]
fn chauffe_sans_journal_de_partie() {
    let essai = DossierEssai::nouveau("chauffe-vide");
    essai.ecrire("jlvi.log", b"2026-12-11 21:04:05  Lancement\n");
    let c = chauffe(&essai.emplacements()).unwrap();
    assert_eq!(c.journal, None);
    assert_eq!(c.verdict, "inconnu");
    assert!(c.texte.starts_with("Aucun journal de partie dans "), "{}", c.texte);

    // Dossier des journaux absent : pas d'erreur non plus.
    fs::remove_dir_all(essai.journaux()).unwrap();
    assert_eq!(chauffe(&essai.emplacements()).unwrap().journal, None);
}

/// Le dernier journal se choisit par l'heure de son nom, puis son rang, jamais par la date du fichier.
#[test]
fn chauffe_du_dernier_journal_par_son_nom() {
    let essai = DossierEssai::nouveau("chauffe-dernier");
    let chaud = include_bytes!("../../../tests/donnees/chauffe/chaud.log");
    let froid = include_bytes!("../../../tests/donnees/chauffe/froid.log");
    essai.ecrire("G7-20261211-210405-2.log", chaud);
    essai.ecrire("G7-20261211-210405.log", froid);
    essai.ecrire("H4-20261211-142201.log", froid);
    essai.ecrire("G7-20261211-210406.txt", froid);
    let c = chauffe(&essai.emplacements()).unwrap();
    assert_eq!(c.journal.as_deref(), Some("G7-20261211-210405-2.log"));
    assert_eq!(c.verdict, "chaud");
    assert!(c.texte.starts_with("Shaders chauds"), "{}", c.texte);
    assert_eq!(
        c.sous_titre.as_deref(),
        Some("Journal\u{a0}: G7-20261211-210405-2.log · G7 · 11/12/2026 à 21:04")
    );
    assert!(c.refaits.is_some() && c.pourcent_refaits.is_some(), "{c:?}");
    assert_eq!(
        c.releve.as_deref(),
        Some("Dernier relevé du jeu\u{a0}: 83\u{a0}521 pipelines des parties précédentes.")
    );
    assert_eq!(c.ligne_en_cours, None);

    essai.ecrire("H6-20261211-220000.log", froid);
    assert_eq!(chauffe(&essai.emplacements()).unwrap().verdict, "froid");
}

/// Journal du jeu en cours d'écriture, coupé au milieu de l'annonce : `listed=830` n'est pas lu pour 83 042.
#[test]
fn chauffe_d_un_journal_coupe_en_pleine_ligne() {
    let essai = DossierEssai::nouveau("chauffe-coupe");
    let nom = "G7-20261211-210405.log";
    let debut = "2026-01-21T18:00:00.000000Z  INFO larp_gpu::pipeline::make: title's watchdog: fed while pipelines are being made\n\
                 2026-01-21T18:00:01.000000Z  INFO larp_gpu::pipeline::make: pipelines: those of the title's creations in earlier runs are queued listed=830";
    essai.ecrire(nom, debut.as_bytes());
    let c = chauffe(&essai.emplacements()).unwrap();
    assert_eq!(c.verdict, "inconnu");
    assert_eq!(c.texte, texte("shaders.chauffe.sans_annonce"));
    assert_eq!(c.ligne_en_cours, Some(texte("shaders.chauffe.ligne_en_cours")));
    assert_eq!(c.releve, None);

    essai.ajouter(nom, b"42 queued=83042\n");
    let c = chauffe(&essai.emplacements()).unwrap();
    assert_eq!(c.verdict, "inconnu");
    assert!(c.texte.contains("83\u{a0}042"), "{}", c.texte);
    assert_eq!(c.ligne_en_cours, None);
    assert_eq!(
        c.releve.as_deref(),
        Some("Dernier relevé du jeu\u{a0}: 83\u{a0}042 pipelines des parties précédentes.")
    );
}

// ----- mise en forme ----------------------------------------------------------------------------------------------

#[test]
fn nombres_et_dates_a_la_francaise() {
    assert_eq!(decimales_fr(24.7, 2), "24,70");
    assert_eq!(decimales_fr(1234.5, 1), "1\u{a0}234,5");
    assert_eq!(decimales_fr(-1.8, 2), "-1,80");
    assert_eq!(decimales_fr(-0.001, 2), "0,00");
    assert_eq!(decimales_sans_zero(8.0, 1), "8");
    assert_eq!(decimales_sans_zero(7.5, 1), "7,5");
    assert_eq!(ecart_fr(0.38), "+0,38");
    assert_eq!(ecart_fr(-1.8), "-1,80");
    assert_eq!(ecart_fr(0.001), "0,00");
    assert_eq!(entier("153"), Some(153));
    assert_eq!(entier("153.0"), Some(153));
    assert_eq!(entier("153.5"), None);
    assert_eq!(entier("inf"), None);
    assert_eq!(nombre("NaN"), None);
    assert_eq!(duree(725), "12\u{a0}min\u{a0}05\u{a0}s");
    assert_eq!(date_utc("2026-12-10T11:52:00"), "10/12/2026 à 11:52 (UTC)");
    assert_eq!(date_utc("10/12/2026"), "");
    assert_eq!(date_heure(horodatage(1, 9, 5, 0)), "01/12/2026 à 09:05");
    assert_eq!(
        horodatage_du_journal("2026-12-11 21:04:05  x").as_deref(),
        Some("11/12/2026 à 21:04:05")
    );
    assert_eq!(horodatage_du_journal("2026-12-11 21:04:05 x"), None);
    assert_eq!(affichable("a\u{1b}[31mb", 4), "a\u{fffd}[3");
}

/// Une action de `jlvi.log` écrite en anglais se classe quand JLVI parle français, et l'inverse.
#[test]
fn genre_des_actions_dans_chaque_langue() {
    use jlvi_core::textes::{Langue, dans_la_langue, texte_avec_dans};
    /// Clé du modèle, ses paramètres et le genre attendu.
    type Action = (&'static str, &'static [(&'static str, &'static str)], &'static str);
    let actions: [Action; 5] = [
        ("journal.action.refus", &[("profil", "G7"), ("raison", "x")], "refus"),
        (
            "journal.action.lancement",
            &[("profil", "G7"), ("journal", "G7.log")],
            "lancement",
        ),
        ("journal.action.fin", &[("profil", "G7"), ("code", "0")], "fin"),
        (
            "journal.action.copie",
            &[("source", r"X:\a"), ("destination", r"X:\b")],
            "copie",
        ),
        (
            "journal.action.suppression",
            &[("chemin", r"X:\c"), ("taille_go", "1")],
            "suppression",
        ),
    ];
    for ecrit in Langue::TOUTES {
        for (cle, parametres, genre) in actions {
            let message = texte_avec_dans(ecrit, cle, parametres);
            for lu in Langue::TOUTES {
                let trouve = dans_la_langue(lu, || genre_action(&message));
                assert_eq!(trouve, genre, "{message} (écrit en {ecrit:?}, lu en {lu:?})");
            }
        }
        let marque = texte_avec_dans(
            ecrit,
            "journal.action.marque_famille",
            &[("chemin", r"X:\c"), ("famille", "larp")],
        );
        assert_eq!(genre_action(&marque), "autre", "{marque}");
    }
}

/// Les nombres des pages suivent la langue des textes (`jlvi_core::nombres`).
#[test]
fn nombres_des_pages_dans_chaque_langue() {
    use jlvi_core::textes::{Langue, dans_la_langue};
    let anglais = dans_la_langue(Langue::Anglais, || {
        (
            decimales_fr(24.7, 2),
            decimales_fr(-1234.5, 1),
            decimales_sans_zero(7.5, 1),
            decimales_sans_zero(8.0, 1),
            ecart_fr(-1.8),
            ecart_fr(0.38),
        )
    });
    assert_eq!(
        anglais,
        (
            "24.70".to_owned(),
            "-1,234.5".to_owned(),
            "7.5".to_owned(),
            "8".to_owned(),
            "-1.80".to_owned(),
            "+0.38".to_owned()
        )
    );
    assert_eq!(decimales_fr(-1234.5, 1), "-1\u{a0}234,5");
}

// ----- revue de sécurité : lectures bornées et noms refusés (points M8 et M10) ------------------------------------

/// Fichier creux de `taille` octets : marqué creux (`FSCTL_SET_SPARSE`) puis allongé, ses trous se lisent comme des
/// zéros sans prendre de place ni être écrits sur le disque. Seuls les `morceaux` (position, octets) sont écrits.
fn fichier_creux(chemin: &Path, taille: u64, morceaux: &[(u64, &[u8])]) {
    let mut fichier = File::create(chemin).expect("fichier creux");
    // Sous Linux, un fichier allongé par set_len est creux de lui-même (ext4, btrfs, xfs, tmpfs).
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use std::os::windows::io::AsRawHandle;
        use std::ptr::null_mut;

        const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn DeviceIoControl(
                poignee: *mut c_void,
                code: u32,
                entree: *const c_void,
                taille_entree: u32,
                sortie: *mut c_void,
                taille_sortie: u32,
                rendus: *mut u32,
                recouvrement: *mut c_void,
            ) -> i32;
        }

        let mut rendus = 0u32;
        // SAFETY: la poignée vient du fichier ouvert en écriture, vivant pendant l'appel ; sans tampon d'entrée,
        // FSCTL_SET_SPARSE marque le fichier creux ; aucune sortie n'est demandée et l'appel est synchrone.
        let reussi = unsafe {
            DeviceIoControl(
                fichier.as_raw_handle(),
                FSCTL_SET_SPARSE,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                &mut rendus,
                null_mut(),
            )
        };
        assert_ne!(reussi, 0, "FSCTL_SET_SPARSE : {}", io::Error::last_os_error());
    }
    fichier.set_len(taille).expect("taille du fichier creux");
    for (position, octets) in morceaux {
        fichier.seek(SeekFrom::Start(*position)).unwrap();
        fichier.write_all(octets).unwrap();
    }
}

/// Revue M10 : un nom de journal dont le profil finit par un point ou une espace, ou est un nom réservé de Windows
/// (NUL, CON, COM1… dans toutes les casses), est refusé avant de devenir un chemin.
#[test]
fn detail_refuse_les_noms_reserves_de_windows() {
    let essai = DossierEssai::nouveau("detail-reserves");
    for nom in [
        "NUL.-20261211-120000.log",
        "nul.-20261211-120000.log",
        "COM1.-20261211-120000.log",
        "G7.-20261211-120000.log",
        "G7 -20261211-120000.log",
        "CON-20261211-120000.log",
        "aux-20261211-120000-2.log",
        "LPT9-20261211-120000.log",
    ] {
        assert!(!nom_de_journal_permis(nom), "{nom}");
        let erreur = detail(&essai.emplacements(), nom).unwrap_err();
        assert!(erreur.starts_with("Refus\u{a0}:"), "{nom} : {erreur}");
    }
    for nom in [
        "G7-20261211-120000.log",
        "jouer-g7-keep-20261210-125100-2.log",
        "CONSOLE-20261211-120000.log",
    ] {
        assert!(nom_de_journal_permis(nom), "{nom}");
    }
}

/// Revue M8 : la page Shaders relit le journal toutes les 5 s pendant la partie. Seule la suite du fichier est lue,
/// à partir de la position mémorisée : le début n'est jamais relu. Ici, il est réécrit en place à la même longueur,
/// et une relecture complète y trouverait 99 999.
#[test]
fn chauffe_relue_par_la_suite_seulement() {
    let essai = DossierEssai::nouveau("chauffe-suite");
    let nom = "G7-20261211-210405.log";
    let annonce = "2026-01-21T18:00:01.000000Z  INFO larp_gpu::pipeline::make: pipelines: those of the title's creations \
                   in earlier runs are queued listed=83042 queued=83042\n";
    let chemin = essai.ecrire(nom, annonce.as_bytes());
    let c = chauffe(&essai.emplacements()).unwrap();
    assert!(c.texte.contains("83\u{a0}042"), "{}", c.texte);

    let mut fichier = fs::OpenOptions::new().write(true).open(&chemin).unwrap();
    fichier.write_all(annonce.replace("83042", "99999").as_bytes()).unwrap();
    drop(fichier);
    essai.ajouter(
        nom,
        b"2026-01-21T18:00:02.000000Z  INFO larp_gpu::pipeline::make: title's watchdog: fed while pipelines are being made\n",
    );
    let c = chauffe(&essai.emplacements()).unwrap();
    assert!(c.texte.contains("83\u{a0}042"), "début relu : {}", c.texte);
    assert!(!c.texte.contains("99\u{a0}999"), "début relu : {}", c.texte);
    assert_eq!(
        c.releve.as_deref(),
        Some("Dernier relevé du jeu\u{a0}: 83\u{a0}042 pipelines des parties précédentes.")
    );

    // Un autre journal, plus récent, repart de son début.
    essai.ecrire("G7-20261211-220000.log", annonce.replace("83042", "12345").as_bytes());
    let c = chauffe(&essai.emplacements()).unwrap();
    assert!(c.texte.contains("12\u{a0}345"), "{}", c.texte);
}

/// Revue M8 : un `parties.csv` démesuré (fichier creux de 40 Mo : rien n'est écrit sur le disque) n'est pas lu en
/// entier. L'en-tête est lu au début du fichier et les parties à sa fin : la dernière partie est là, le milieu n'est
/// pas lu.
#[test]
fn historique_demesure_lu_par_sa_fin() {
    let essai = DossierEssai::nouveau("historique-demesure");
    let entete = entete_courant();
    let ancienne = ligne_courante("G7-20261210-125100.log", "24.46", "G7", "leger", "oui");
    let recente = ligne_courante("H4-20261211-142201.log", "25.08", "H4", "net", "oui");
    let debut = format!("{entete}{ancienne}");
    let fin = format!("\r\n{recente}");
    let taille: u64 = 40 * 1024 * 1024;
    let chemin = essai.journaux().join(FICHIER_HISTORIQUE);
    fichier_creux(
        &chemin,
        taille,
        &[(0, debut.as_bytes()), (taille - fin.len() as u64, fin.as_bytes())],
    );
    let h = historique(&essai.emplacements()).unwrap();
    assert!(h.present && !h.entete_ancien);
    let journaux: Vec<&str> = h.parties.iter().map(|p| p.journal.as_str()).collect();
    assert_eq!(journaux, ["H4-20261211-142201.log"]);
    assert_eq!(h.parties[0].vraies_ips, "25,08");
}
