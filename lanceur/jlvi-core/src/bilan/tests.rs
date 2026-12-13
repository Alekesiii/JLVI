//! Tests du bilan (tâche T18) : oracles de T03 (`tests\donnees\bilan`), oracle réel par `JLVI_JOURNAL_REEL`, port
//! de l'auto-test de `play-summary.py`, les sept comportements relevés à T03, et les briques (arrondis, dates,
//! lecture, CSV). Tout fichier écrit l'est dans un dossier temporaire, effacé à la fin.

use super::*;
use serde_json::json;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

// ----- outils ---------------------------------------------------------------------------------------------------

fn dossier_donnees() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("donnees")
        .join("bilan")
}

fn attendu(base: &str) -> Value {
    let chemin = dossier_donnees().join(format!("{base}.attendu.json"));
    let texte = fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("{} illisible : {e}", chemin.display()));
    serde_json::from_str(&texte).unwrap_or_else(|e| panic!("{} : JSON invalide : {e}", chemin.display()))
}

/// `~` remplacé par l'espace insécable, pour écrire lisiblement les textes attendus.
fn nb(texte: &str) -> String {
    texte.replace('~', "\u{a0}")
}

/// Dossier temporaire propre au test, effacé à la fin (jamais celui du vrai lanceur).
struct DossierTemp(PathBuf);

impl DossierTemp {
    fn nouveau(nom: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let chemin = std::env::temp_dir().join(format!("jlvi-t18-{nom}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&chemin).expect("dossier temporaire");
        DossierTemp(chemin)
    }
}

impl Drop for DossierTemp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Compare le bilan d'un journal de T03 au champ `resultat` de son attendu, et le nombre de lignes du texte
/// français à celui du texte du script.
fn verifier_oracle(base: &str) -> Resultat {
    let att = attendu(base);
    let journal = att["journal"].as_str().expect("champ journal");
    let r = bilan_du_journal(&dossier_donnees().join(journal)).unwrap_or_else(|e| panic!("{base} : {e:?}"));
    assert_eq!(
        r.vers_json(),
        att["resultat"],
        "{base} : résultat différent de play-summary.py"
    );
    let sortie = att["sortie"].as_array().expect("champ sortie");
    assert_eq!(
        texte_bilan(journal, &r).len(),
        sortie.len(),
        "{base} : nombre de lignes du texte"
    );
    r
}

// ----- oracles de T03 -------------------------------------------------------------------------------------------

#[test]
fn bilan_oracle_cas_limites() {
    verifier_oracle("cas-limites");
}

#[test]
fn bilan_oracle_changement_de_fenetre() {
    verifier_oracle("changement-de-fenetre");
}

#[test]
fn bilan_oracle_chute_de_rythme() {
    verifier_oracle("chute-de-rythme");
}

#[test]
fn bilan_oracle_demarrage_interrompu() {
    verifier_oracle("demarrage-interrompu");
}

#[test]
fn bilan_oracle_format_victory() {
    verifier_oracle("format-victory");
}

#[test]
fn bilan_oracle_menus_seulement() {
    verifier_oracle("menus-seulement");
}

#[test]
fn bilan_oracle_monde_sans_rythme() {
    verifier_oracle("monde-sans-rythme");
}

#[test]
fn bilan_oracle_monde_stable() {
    verifier_oracle("monde-stable");
}

#[test]
fn bilan_oracle_partie_trop_courte() {
    verifier_oracle("partie-trop-courte");
}

#[test]
fn bilan_oracle_pause() {
    verifier_oracle("pause");
}

/// Chaque attendu de T03 a son test ci-dessus (le réel a le sien).
#[test]
fn bilan_oracles_tous_couverts() {
    let couverts = [
        "cas-limites",
        "changement-de-fenetre",
        "chute-de-rythme",
        "demarrage-interrompu",
        "format-victory",
        "menus-seulement",
        "monde-sans-rythme",
        "monde-stable",
        "partie-trop-courte",
        "pause",
        "reel",
    ];
    let mut trouves: Vec<String> = fs::read_dir(dossier_donnees())
        .expect("dossier des oracles")
        .filter_map(|e| {
            e.ok()?
                .file_name()
                .to_str()?
                .strip_suffix(".attendu.json")
                .map(String::from)
        })
        .collect();
    trouves.sort();
    assert_eq!(trouves, couverts);
}

/// Oracle réel : la partie G7 + keep du 10/12 à 12:51, lue sur place à l'emplacement donné par `JLVI_JOURNAL_REEL`
/// (jamais copiée). Sans la variable, le test le dit et passe.
#[test]
fn bilan_oracle_reel() {
    let Some(chemin) = std::env::var_os("JLVI_JOURNAL_REEL") else {
        eprintln!("JLVI_JOURNAL_REEL absente : oracle réel non vérifié");
        return;
    };
    let att = attendu("reel");
    let r = bilan_du_journal(Path::new(&chemin)).unwrap_or_else(|e| panic!("journal réel : {e:?}"));
    assert_eq!(
        r.vers_json(),
        att["resultat"],
        "journal réel : résultat différent de play-summary.py"
    );
    let journal = Path::new(&chemin).to_string_lossy().into_owned();
    let lignes = texte_bilan(&journal, &r);
    let voulu = [
        nb("Bilan de la partie (jouer-g7-keep-20261210-1251.log), mesuré comme au banc"),
        nb("Temps mesuré dans le monde~: 2~min~33~s (à partir de 30~s après l'entrée dans le monde)"),
        nb("Vraies images par seconde~: 24,46 (blocs de 5~s~: médiane 25,1~; le plus lent 12,7)"),
        nb("Tenue des 30~i/s~: 13~% des blocs (4 sur 30)~; plus longue chute~: 118~s"),
        nb("Saccades~: 8 blocs de 5~s sur 30 avec une image de 100~ms ou plus~; pire image~: 2~671~ms"),
        nb("Objets dessinés par image~: 2~360 en moyenne"),
    ];
    assert_eq!(&lignes[..6], &voulu[..]);
    assert!(lignes[6].starts_with(&nb(
        "Affichage~: fenêtre de jeu 1792x971~; 2 bascules Alt+Entrée, fini en Fen"
    )));
    assert!(lignes[6].ends_with(&nb("~; rendu DLSS 960x544")), "{}", lignes[6]);
    assert_eq!(
        lignes[7],
        nb("Fin de partie~: aucune perte de la carte graphique dans le journal")
    );
    assert_eq!(lignes.len(), 8);
}

/// Comparaison facultative avec un lot de journaux et de résultats produits par `play-summary.py`
/// (`<nom>.log` et `<nom>.json` dans le dossier donné par `JLVI_BILAN_DIFFERENTIEL`). Un `.json` de la forme
/// `{"exception": "ValueError"}` (le script s'est arrêté) demande une [`ErreurBilan`]. Sans la variable, le test
/// passe sans rien lire.
#[test]
fn bilan_differentiel_facultatif() {
    let Some(dossier) = std::env::var_os("JLVI_BILAN_DIFFERENTIEL") else {
        return;
    };
    let mut compares = 0;
    let mut ecarts = Vec::new();
    for entree in fs::read_dir(&dossier).expect("dossier du lot") {
        let chemin = entree.expect("entrée").path();
        if chemin.extension().and_then(|e| e.to_str()) != Some("log") {
            continue;
        }
        let voulu: Value = serde_json::from_str(&fs::read_to_string(chemin.with_extension("json")).expect("json"))
            .expect("json valide");
        let obtenu = match bilan_du_journal(&chemin) {
            Ok(r) => r.vers_json(),
            Err(ErreurBilan::Lecture(e)) => json!({ "lecture": e.to_string() }),
            Err(_) => voulu
                .get("exception")
                .map_or(json!({ "exception": null }), |_| voulu.clone()),
        };
        if obtenu != voulu {
            ecarts.push(format!("{} : obtenu {obtenu}, voulu {voulu}", chemin.display()));
        }
        compares += 1;
    }
    eprintln!(
        "lot différentiel : {compares} journaux comparés, {} écarts",
        ecarts.len()
    );
    assert!(ecarts.is_empty(), "{}", ecarts.join("\n"));
}

// ----- auto-test de play-summary.py, porté ----------------------------------------------------------------------

fn ligne_ips_test(heure: &str, objets: u64) -> String {
    format!(
        "2026-12-10T{heure}.1Z  INFO larp_gpu::host: 25.0 fps, 40.0 ms/frame (5.0 ms preparing: copies 0.1 ms 0.2 MB), \
         {objets} draws/frame; dropped per frame: 0 without a host pipeline (0 being made)"
    )
}

fn ligne_rythme_test(heure: &str, images: u32, pire: &str) -> String {
    format!(
        "\x1b[2m2026-12-10T{heure}.0Z\x1b[0m  INFO larp_gpu::host: times between presents over {images} frames: \
         shortest 30.0 ms, median 33.3, 95th percentile 40.0, 99th 50.0, longest {pire}; change from one to the next: \
         median 0.3 ms"
    )
}

fn menu_test() -> Vec<String> {
    vec![
        ligne_ips_test("11:50:00", 9),
        ligne_rythme_test("11:50:00", 150, "34.0"),
        ligne_rythme_test("11:50:05", 150, "34.0"),
    ]
}

fn monde_test() -> Vec<String> {
    let mut monde = vec![
        ligne_ips_test("11:51:00", 2000),
        ligne_rythme_test("11:51:05", 50, "2600.0"),
        ligne_rythme_test("11:51:30", 150, "34.0"),
        ligne_rythme_test("11:51:35", 150, "34.0"),
        ligne_rythme_test("11:51:40", 100, "120.0"),
        ligne_rythme_test("11:51:45", 150, "34.0"),
        ligne_rythme_test("11:51:50", 150, "34.0"),
        ligne_ips_test("11:51:50", 3000),
    ];
    monde.extend(
        [
            "settings       Alt+Enter: display_mode -> Plein \u{e9}cran (kept for the next start)",
            "settings       Alt+Enter: display_mode -> Fen\u{ea}tre (kept for the next start)",
            "2026-12-10T11:50:30.0Z \x1b[32m INFO\x1b[0m larp_gpu::host: swap chain: presenting to a window \
             \x1b[3mwidth\x1b[0m\x1b[2m=\x1b[0m1920 \x1b[3mheight\x1b[0m\x1b[2m=\x1b[0m1080",
            "2026-12-10T11:51:10.0Z  INFO larp_gpu::dlss: DLSS: feature made render=960x544 output=1920x1080 \
             perf_quality=0",
            "2026-12-10T11:51:20.0Z  WARN larp_gpu::host: frame generation is making 1920x1080 frames shown in a \
             1792x971 window, which scales them down",
            "2026-12-10T11:59:00.0Z  INFO larp_gpu::host: swap chain: presenting to a window width=2560 height=1351 \
             format=28",
        ]
        .map(String::from),
    );
    monde
}

fn pause_test() -> Vec<String> {
    let a_la_demie = |heure: &str, objets: u64| {
        ligne_ips_test(heure, objets).replace(&format!("T{heure}.1Z"), &format!("T{heure}.5Z"))
    };
    vec![
        ligne_rythme_test("11:51:55", 150, "34.0"),
        a_la_demie("11:51:55", 10),
        ligne_rythme_test("11:52:00", 150, "34.0"),
        a_la_demie("11:52:00", 12),
        ligne_rythme_test("11:52:05", 150, "34.0"),
        a_la_demie("11:52:05", 10),
        ligne_rythme_test("11:52:10", 100, "120.0"),
        a_la_demie("11:52:10", 2500),
    ]
}

fn concat(morceaux: &[Vec<String>]) -> Vec<String> {
    morceaux.concat()
}

#[test]
fn bilan_auto_test_du_script() {
    // Le script compare `_measure` ; `resumer` est `summarize`, qui y ajoute `card_lost` ({} : aucune perte).
    let r = resumer(&concat(&[menu_test(), monde_test()])).expect("bilan");
    let voulu = json!({"world_entered_utc": "2026-12-10T11:51:00", "measured_s": 20, "real_fps": 27.5,
        "block_median": 30.0, "block_slowest": 20.0, "hold30_pct": 75, "held": 3, "blocks": 4, "longest_drop_s": 5,
        "blocks_with_100ms": 1, "worst_frame_ms": 120, "draws_mean": 3000, "menu_blocks": 0, "window": "1792x971",
        "window_from": "frame generation", "alt_enter": 2, "display_last": "Fenetre", "render": "960x544",
        "card_lost": {}});
    assert_eq!(r.vers_json(), voulu);
    // Le pic de chargement avant le début de la mesure est écarté ; les lignes des menus aussi.
    assert_eq!(
        resumer(&menu_test()).expect("menus").vers_json(),
        json!({"world_entered_utc": null, "card_lost": {}})
    );
    let un_seul = resumer(&concat(&[menu_test(), monde_test()[..3].to_vec()])).expect("une ligne");
    assert!(
        un_seul.mesure.is_none(),
        "une seule ligne de rythme après le début : aucun chiffre"
    );
    // Une pause : ses blocs (menus à ~10 objets, 30 i/s) sont écartés et comptés à part.
    let rp = resumer(&concat(&[menu_test(), monde_test(), pause_test()])).expect("pause");
    let voulu_p = json!({"world_entered_utc": "2026-12-10T11:51:00", "measured_s": 25, "real_fps": 26.0,
        "block_median": 30.0, "block_slowest": 20.0, "hold30_pct": 60, "held": 3, "blocks": 5, "longest_drop_s": 5,
        "blocks_with_100ms": 2, "worst_frame_ms": 120, "draws_mean": 2750, "menu_blocks": 3, "window": "1792x971",
        "window_from": "frame generation", "alt_enter": 2, "display_last": "Fenetre", "render": "960x544",
        "card_lost": {}});
    assert_eq!(rp.vers_json(), voulu_p);
    let texte_pause = texte_bilan("x.log", &rp);
    // L'avant-dernière ligne : les blocs écartés ; la dernière dit toujours comment la partie a fini.
    assert_eq!(
        texte_pause.iter().rev().nth(1).map(String::as_str),
        Some(nb("3 blocs de menu ou de pause écartés (moins de 300 objets par image)").as_str())
    );
    let texte = texte_bilan("x.log", &r);
    for voulu_t in [
        nb("Vraies images par seconde~: 27,5"),
        nb("Tenue des 30~i/s~: 75~% des blocs (3 sur 4)"),
        nb("pire image~: 120~ms"),
        nb("Affichage~: fenêtre de jeu 1792x971~; 2 bascules Alt+Entrée, fini en Fenêtre~; rendu DLSS 960x544"),
    ] {
        assert!(
            texte.iter().any(|l| l.contains(&voulu_t)),
            "pas de « {voulu_t} » dans {texte:?}"
        );
    }
    // Un bloc se dit au singulier, et la ligne des saccades dit sur combien de blocs.
    let mut un = r.clone();
    if let Some(m) = un.mesure.as_mut() {
        m.blocs_menu = 1;
    }
    let texte_un = texte_bilan("x.log", &un);
    assert!(texte_un.contains(&nb(
        "Saccades~: 1 bloc de 5~s sur 4 avec une image de 100~ms ou plus~; pire image~: 120~ms"
    )));
    assert!(texte_un.contains(&nb("1 bloc de menu ou de pause écarté (moins de 300 objets par image)")));
    // Une taille lue seulement à la création de la chaîne d'échange est dite telle.
    let mut cree = r.clone();
    if let Some(m) = cree.mesure.as_mut() {
        m.affichage.fenetre = Some("1920x1080".into());
        m.affichage.source_fenetre = Some(SourceFenetre::ChaineEchange);
    }
    assert!(
        texte_bilan("x.log", &cree)
            .iter()
            .any(|l| l.contains("fenêtre de jeu 1920x1080 (taille à la création)"))
    );
    assert!(!texte.iter().any(|l| l.contains("taille à la création")));
    assert_eq!(TENUE_IPS, 29.5);
    // (13/12) La fin de la partie : une carte perdue est nommée (dans le monde et avant lui), une partie propre est
    // dite propre.
    let perdue = "\x1b[2m2026-12-13T05:20:01.123456Z\x1b[0m ERROR larp_gpu::host: present error=Some(Error { code: \
                  HRESULT(0x887A0005) })"
        .to_string();
    for (cas, lignes) in [
        ("dans le monde", concat(&[menu_test(), monde_test(), vec![perdue.clone()]])),
        ("avant le monde", concat(&[menu_test(), vec![perdue.clone()]])),
    ] {
        let texte = texte_bilan("x.log", &resumer(&lignes).expect(cas));
        assert_eq!(
            texte.last().map(String::as_str),
            Some(
                nb("Fin de partie~: la carte graphique a été perdue (0x887A0005, 1 ligne, première à 05:20:01~UTC)~: \
                    partie à signaler")
                .as_str()
            ),
            "carte perdue {cas}"
        );
    }
    assert_eq!(
        texte.last().map(String::as_str),
        Some(nb("Fin de partie~: aucune perte de la carte graphique dans le journal").as_str())
    );
}

/// La règle des pertes du banc (`CARD_LOST_RE`) : chaque code reconnu tel quel, la première ligne qui en nomme un
/// donne le code et l'heure, toutes les lignes sont comptées ; rien d'autre n'est une perte.
#[test]
fn perte_de_la_carte_graphique() {
    assert_eq!(REGLE_PERTE_CARTE, "0x887A000[4-7]|DEVICE_(REMOVED|HUNG|RESET)");
    for (ligne, code) in [
        ("x 0x887A0004 y", "0x887A0004"),
        ("0x887A0007", "0x887A0007"),
        ("DXGI_ERROR_DEVICE_REMOVED (0x887A0005)", "DEVICE_REMOVED"),
        ("0x887A0006 puis DEVICE_HUNG", "0x887A0006"),
        ("état DEVICE_RESET", "DEVICE_RESET"),
        ("DEVICE_DEVICE_HUNG", "DEVICE_HUNG"),
    ] {
        assert_eq!(perte_dans_la_ligne(ligne), Some(code), "{ligne}");
    }
    for ligne in [
        "",
        "0x887A0003",
        "0x887A0008",
        "0x887a0005",
        "0x887A000",
        "device removed",
        "DEVICE_REMOVE",
        "DEVICE_",
        "DEVICE_LOST",
    ] {
        assert_eq!(perte_dans_la_ligne(ligne), None, "{ligne}");
    }
    let lignes = [
        "2026-12-13T05:00:00.0Z  INFO larp_gpu::host: rien\n",
        "\x1b[2m2026-12-13T05:20:01.5Z\x1b[0m ERROR larp_gpu::host: present HRESULT(0x887A0006)\n",
        "  2026-12-13T05:20:02.0Z ERROR DXGI_ERROR_DEVICE_REMOVED\n",
        "device removed: DXGI_ERROR_DEVICE_HUNG\n",
    ];
    assert_eq!(
        perte_de_carte(&lignes),
        Some(PerteCarte {
            code: "0x887A0006".into(),
            heure_utc: "05:20:01".into(),
            lignes: 3,
        })
    );
    // Des espaces avant l'heure sont sautés ; sans heure en tête, « at » est vide.
    assert_eq!(perte_de_carte(&lignes[2..]).map(|p| (p.heure_utc, p.lignes)), Some(("05:20:02".into(), 2)));
    assert_eq!(perte_de_carte(&lignes[3..]).map(|p| p.heure_utc), Some(String::new()));
    assert_eq!(perte_de_carte(&lignes[..1]), None);
    // Plusieurs lignes, avec et sans heure : le pluriel.
    let r = resumer(&lignes).expect("bilan");
    assert_eq!(
        r.vers_json()["card_lost"],
        json!({"code": "0x887A0006", "at": "05:20:01", "lines": 3})
    );
    assert_eq!(
        texte_fin(&r),
        nb("Fin de partie~: la carte graphique a été perdue (0x887A0006, 3 lignes, première à 05:20:01~UTC)~: \
            partie à signaler")
    );
    let sans_heure = resumer(&lignes[3..]).expect("bilan");
    assert_eq!(
        texte_fin(&sans_heure),
        nb("Fin de partie~: la carte graphique a été perdue (DEVICE_HUNG, 1 ligne)~: partie à signaler")
    );
    let mut deux = sans_heure.clone();
    if let Some(p) = deux.perte_carte.as_mut() {
        p.lignes = 2;
    }
    assert_eq!(
        texte_fin(&deux),
        nb("Fin de partie~: la carte graphique a été perdue (DEVICE_HUNG, 2 lignes)~: partie à signaler")
    );
}

#[test]
fn bilan_texte_complet_pause() {
    let r = verifier_oracle("pause");
    let voulu = [
        "Bilan de la partie (pause.log), mesuré comme au banc",
        "Temps mesuré dans le monde~: 0~min~41~s (à partir de 30~s après l'entrée dans le monde)",
        "Vraies images par seconde~: 26,57 (blocs de 5~s~: médiane 26,3~; le plus lent 22,5)",
        "Tenue des 30~i/s~: 38~% des blocs (3 sur 8)~; plus longue chute~: 10~s",
        "Saccades~: 2 blocs de 5~s sur 8 avec une image de 100~ms ou plus~; pire image~: 180~ms",
        "Objets dessinés par image~: 2~546 en moyenne",
        "Affichage~: fenêtre de jeu 1792x971~; 2 bascules Alt+Entrée, fini en Fenêtre~; rendu DLSS 960x544",
        "4 blocs de menu ou de pause écartés (moins de 300 objets par image)",
        "Fin de partie~: aucune perte de la carte graphique dans le journal",
    ]
    .map(nb);
    let chemin = dossier_donnees().join("pause.log").to_string_lossy().into_owned();
    assert_eq!(texte_bilan(&chemin, &r), voulu);
}

#[test]
fn bilan_textes_sans_mesure() {
    let r = verifier_oracle("demarrage-interrompu");
    assert_eq!(
        texte_bilan(r"journaux\demarrage-interrompu.log", &r),
        [
            nb(
                "Bilan de la partie (demarrage-interrompu.log)~: pas d'entrée dans le monde (jeu fermé dans les menus), rien à mesurer."
            ),
            nb("Fin de partie~: la carte graphique a été perdue (DEVICE_REMOVED, 1 ligne)~: partie à signaler"),
        ]
    );
    let vide = Resultat {
        entree_monde_utc: Some(String::new()),
        mesure: None,
        perte_carte: None,
    };
    assert!(texte_bilan("x.log", &vide)[0].contains("pas d'entrée dans le monde"));
}

#[test]
fn bilan_cles_de_texte_presentes() {
    for cle in CLES_TEXTE {
        assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
    }
}

// ----- les sept comportements relevés à T03 ---------------------------------------------------------------------

/// 1. Plus de 2 min dans le monde sans ligne de rythme : « moins de 40 s dans le monde ».
#[test]
fn comportement_1_monde_sans_rythme() {
    let r = verifier_oracle("monde-sans-rythme");
    assert_eq!(
        texte_bilan("monde-sans-rythme.log", &r),
        [
            nb("Bilan de la partie (monde-sans-rythme.log)~: moins de 40~s dans le monde, rien à mesurer."),
            nb("Fin de partie~: aucune perte de la carte graphique dans le journal"),
        ]
    );
}

/// 2. Une pire image de 99,9 ms s'affiche « 100 ms » sans compter de bloc à 100 ms.
#[test]
fn comportement_2_pire_image_99_9() {
    let r = verifier_oracle("monde-stable");
    let m = r.mesure.as_ref().expect("mesure");
    assert_eq!((m.pire_image_ms, m.blocs_100ms), (100, 0));
    assert!(texte_bilan("monde-stable.log", &r).contains(&nb(
        "Saccades~: 0 bloc de 5~s sur 12 avec une image de 100~ms ou plus~; pire image~: 100~ms"
    )));
}

/// 3. Tous les arrondis au pair le plus proche, comme `round` de Python (valeurs calculées par Python 3.12).
#[test]
fn comportement_3_arrondis_de_python() {
    let cas: &[(f64, f64, f64, i64)] = &[
        (2.675, 2.7, 2.67, 3),
        (24.25, 24.2, 24.25, 24),
        (12.25, 12.2, 12.25, 12),
        (0.125, 0.1, 0.12, 0),
        (0.375, 0.4, 0.38, 0),
        (1.005, 1.0, 1.0, 1),
        (26.565, 26.6, 26.57, 27),
        (29.915, 29.9, 29.91, 30),
        (-0.125, -0.1, -0.12, 0),
        (1e-300, 0.0, 0.0, 0),
        (123456789.125, 123456789.1, 123456789.12, 123456789),
        (20.985, 21.0, 20.98, 21),
        (24.455, 24.5, 24.45, 24),
        (0.05, 0.1, 0.05, 0),
        (0.15, 0.1, 0.15, 0),
        (0.25, 0.2, 0.25, 0),
        (0.35, 0.3, 0.35, 0),
        (2.5, 2.5, 2.5, 2),
        (3.5, 3.5, 3.5, 4),
        (42.5, 42.5, 42.5, 42),
        (12.5, 12.5, 12.5, 12),
        (650.5, 650.5, 650.5, 650),
        (120.5, 120.5, 120.5, 120),
        (24.5, 24.5, 24.5, 24),
        (
            1000000000000000.2,
            1000000000000000.2,
            1000000000000000.2,
            1000000000000000,
        ),
        (
            4503599627370495.5,
            4503599627370495.5,
            4503599627370495.5,
            4503599627370496,
        ),
        (99.95, 100.0, 99.95, 100),
        (99.949999, 99.9, 99.95, 100),
    ];
    for &(x, un, deux, entier) in cas {
        assert_eq!(arrondi_python(x, 1).to_bits(), un.to_bits(), "round({x}, 1)");
        assert_eq!(arrondi_python(x, 2).to_bits(), deux.to_bits(), "round({x}, 2)");
        assert_eq!(arrondi_entier(x), Some(entier), "round({x})");
    }
    assert_eq!(arrondi_entier(f64::INFINITY), None);
    // f64::round donnerait 43 : la fonction de Rust n'est pas celle du script.
    assert_eq!(42.5_f64.round(), 43.0);
    let r = verifier_oracle("cas-limites");
    let m = r.mesure.as_ref().expect("mesure");
    assert_eq!(
        (m.secondes_mesurees, m.tenue_pct, m.mediane_blocs, m.bloc_plus_lent),
        (42, 12, 24.2, 12.2)
    );
    assert_eq!(
        (m.plus_longue_chute_s, m.pire_image_ms, m.objets_moyen),
        (24, 120, Some(650))
    );
}

/// 4. Deux lignes de rythme à la même heure : la seconde donne les images et la pire image du bloc ; le rythme
///    du bloc vient de la première.
#[test]
fn comportement_4_meme_heure_la_seconde_l_emporte() {
    let lignes = [
        ligne_ips_test("12:00:00", 2000),
        ligne_rythme_test("12:00:30", 150, "34.0"),
        ligne_rythme_test("12:00:35", 150, "34.0"),
        ligne_rythme_test("12:00:35", 100, "250.0"),
        ligne_rythme_test("12:00:40", 150, "34.0"),
    ];
    let r = resumer(&lignes).expect("bilan");
    let j = r.vers_json();
    assert_eq!(
        (&j["blocks"], &j["held"], &j["hold30_pct"]),
        (&json!(2), &json!(2), &json!(100))
    );
    assert_eq!(
        (&j["real_fps"], &j["worst_frame_ms"], &j["blocks_with_100ms"]),
        (&json!(25.0), &json!(250), &json!(1))
    );
}

/// 5. La moyenne des objets compte aussi les lignes d'images/s après la dernière ligne de rythme.
#[test]
fn comportement_5_objets_apres_le_dernier_rythme() {
    let lignes = [
        ligne_ips_test("12:00:00", 2000),
        ligne_rythme_test("12:00:30", 150, "34.0"),
        ligne_rythme_test("12:00:35", 150, "34.0"),
        ligne_ips_test("12:00:35", 1000),
        ligne_ips_test("12:01:30", 5000),
    ];
    let r = resumer(&lignes).expect("bilan");
    assert_eq!(r.mesure.as_ref().and_then(|m| m.objets_moyen), Some(3000));
}

/// 6. Les bascules Alt+Entrée sont comptées sans filtre d'heure ; le rendu, lui, s'arrête à la fin de la mesure.
#[test]
fn comportement_6_bascules_sans_filtre_d_heure() {
    let lignes = [
        ligne_ips_test("12:00:00", 2000),
        ligne_rythme_test("12:00:30", 150, "34.0"),
        ligne_rythme_test("12:00:35", 150, "34.0"),
        "2026-12-10T12:00:31.0Z  INFO larp_gpu::dlss: DLSS: feature made render=960x544 output=1920x1080".into(),
        "settings       Alt+Enter: display_mode -> Plein \u{e9}cran (kept for the next start)".into(),
        "2026-12-10T13:00:00.0Z  INFO larp::settings: Alt+Enter: display_mode -> Fen\u{ea}tre (kept for the next start)"
            .into(),
        "2026-12-10T13:00:01.0Z  INFO larp_gpu::dlss: DLSS: feature made render=1280x720 output=1920x1080".into(),
    ];
    let r = resumer(&lignes).expect("bilan");
    let a = &r.mesure.as_ref().expect("mesure").affichage;
    assert_eq!(a.bascules_alt_entree, 2);
    assert_eq!(a.dernier_mode.as_deref(), Some("Fenetre"));
    assert_eq!(a.dernier_mode_ecrit.as_deref(), Some("Fen\u{ea}tre"));
    assert_eq!(a.rendu.as_deref(), Some("960x544"));
    assert_eq!(a.fenetre, None);
}

/// 7. Au format VIctory : des blocs de 1 s, mais le texte dit « blocs de 5 s ».
#[test]
fn comportement_7_victory_blocs_de_1_s() {
    let r = verifier_oracle("format-victory");
    let m = r.mesure.as_ref().expect("mesure");
    assert_eq!((m.secondes_mesurees, m.blocs), (20, 20));
    let texte = texte_bilan("format-victory.log", &r);
    assert_eq!(
        texte[2],
        nb("Vraies images par seconde~: 28,1 (blocs de 5~s~: médiane 30,0~; le plus lent 18,0)")
    );
    assert_eq!(
        texte[6],
        nb("Affichage~: fenêtre non notée~; aucune bascule Alt+Entrée")
    );
}

// ----- erreurs (là où le script s'arrêterait) -------------------------------------------------------------------

#[test]
fn erreurs_la_ou_le_script_s_arreterait() {
    // Seconde 60 dans la mesure : strptime la refuse.
    let seconde_60 = [
        ligne_ips_test("12:00:00", 2000),
        ligne_rythme_test("12:00:60", 150, "34.0"),
    ];
    match resumer(&seconde_60) {
        Err(ErreurBilan::Ligne { numero: 2, contenu }) => assert!(contenu.contains("12:00:60")),
        autre => panic!("attendu une erreur de ligne : {autre:?}"),
    }
    // Nombre illisible : float("1.2.3").
    let nombre = [
        ligne_ips_test("12:00:00", 2000),
        ligne_rythme_test("12:00:30", 150, "1.2.3"),
    ];
    assert!(matches!(resumer(&nombre), Err(ErreurBilan::Ligne { numero: 2, .. })));
    // Hors de la mesure, une date impossible n'est jamais convertie : pas d'erreur.
    let hors = [
        "2026-02-30T00:00:00.0Z  INFO larp_gpu::host: times between presents over 150 frames: shortest 30.0 ms, \
         median 33.3, 95th percentile 40.0, 99th 50.0, longest 34.0"
            .to_string(),
        ligne_ips_test("12:00:00", 2000),
    ];
    assert_eq!(
        resumer(&hors).expect("bilan").vers_json(),
        json!({"world_entered_utc": "2026-12-10T12:00:00", "card_lost": {}})
    );
    // Entrée dans le monde à une date impossible.
    let entree = ["2026-04-31T12:00:00.1Z  INFO larp_gpu::host: 25.0 fps, 40.0 ms/frame (x), 2000 draws/frame"];
    assert!(matches!(resumer(&entree), Err(ErreurBilan::Ligne { numero: 1, .. })));
    let texte = ErreurBilan::Ligne {
        numero: 1,
        contenu: "abc".into(),
    }
    .texte("x.log");
    assert_eq!(texte, nb("Bilan de la partie~: journal illisible (x.log, abc)."));
    let dossier = DossierTemp::nouveau("absent");
    assert!(matches!(
        bilan_du_journal(&dossier.0.join("jamais.log")),
        Err(ErreurBilan::Lecture(_))
    ));
}

// ----- lecture des lignes ---------------------------------------------------------------------------------------

#[test]
fn lecture_comme_python() {
    assert_eq!(decouper_lignes("a\r\nb\rc\nd"), ["a\n", "b\n", "c\n", "d"]);
    assert_eq!(decouper_lignes("\r\r\n\n"), ["\n", "\n", "\n"]);
    assert!(decouper_lignes("").is_empty());
    let dossier = DossierTemp::nouveau("lecture");
    let chemin = dossier.0.join("j.log");
    fs::write(&chemin, b"\xef\xbb\xbfa\r\nb\xff\rc").expect("écriture");
    assert_eq!(
        lire_journal(&chemin).expect("lecture"),
        ["\u{feff}a\n", "b\u{fffd}\n", "c"]
    );
}

#[test]
fn motifs_comme_les_expressions_regulieres() {
    // `\S+::host: ` : le jeton doit finir par « ::host: » suivi d'une espace.
    assert!(ligne_ips("2026-12-10T12:00:00Z INFO a::host: 25.0 fps, 40.0 ms/frame (x), 9 draws/frame").is_some());
    assert!(ligne_ips("2026-12-10T12:00:00Z INFO ::host: 25.0 fps, 40.0 ms/frame (x), 9 draws/frame").is_none());
    assert!(ligne_ips("2026-12-10T12:00:00Z INFO a::host:\t25.0 fps, 40.0 ms/frame (x), 9 draws/frame").is_none());
    // `.*?\), (\d+) draws/frame` : la première « ), » qui convient, même après une autre.
    let m = ligne_ips("2026-12-10T12:00:00Z\u{a0}INFO\u{2003}b::host: 1. fps, .5 ms/frame (a), b), 42 draws/frame")
        .expect("ligne");
    assert_eq!((m.horodatage, m.objets), ("2026-12-10T12:00:00", "42"));
    // Chiffres d'une autre écriture : `\d` de Python les prend, `int()` les lit.
    let arabe = "\u{662}\u{660}\u{662}\u{666}-12-10T12:00:00Z INFO a::host: 1 fps, 2 ms/frame (x), \u{665}\u{660}\u{660} draws/frame";
    let m = ligne_ips(arabe).expect("ligne");
    assert_eq!(entier_python(m.objets), Some(500));
    assert_eq!(lire_horodatage(m.horodatage), lire_horodatage("2026-12-10T12:00:00"));
    // VIctory, larp, fraction et codes ANSI.
    let v = ligne_rythme_brute(
        "2026-12-01T21:30:16.25Z INFO victory_gpu::frame_times: frame times: 30 frames, median \
         33.3 ms, p95 40.0, p99 41.0, longest 150.0; 0 over 50 ms",
    )
    .expect("victory");
    assert_eq!((v.fraction, v.images, v.nombres[3]), (Some(".25"), "30", "150.0"));
    assert_eq!(sans_ansi("\x1b[\x1b[0mm a\x1b[1;2m"), "\x1b[m a");
    // Alt+Entrée : au moins un caractère, jusqu'à la première « (kept ».
    assert_eq!(
        chercher_alt_entree("Alt+Enter: display_mode ->  (kept) (kept"),
        Some(" (kept)")
    );
    assert_eq!(chercher_alt_entree("Alt+Enter: display_mode -> (kept"), None);
    assert_eq!(
        chercher_rendu("feature made render=12x feature made render=960x544 o"),
        Some("960x544")
    );
    assert_eq!(
        chercher_fenetre_generation("frames shown in a 1792x971 window"),
        Some(("1792", "971"))
    );
    assert_eq!(
        fenetre_des_lignes(
            &["2026-12-10T12:00:00Z swap chain: presenting to a window width=1920 height=1080 f"],
            None
        ),
        Some("1920x1080".into())
    );
    // `text[:4].isdigit() and text[:19] > until`.
    assert!(apres("2026-12-10T12:00:01.5Z x", "2026-12-10T12:00:00"));
    assert!(!apres("2026-12-10T12:00:00.5Z x", "2026-12-10T12:00:00"));
    assert!(!apres("settings x", "2026"));
    assert!(!apres("", "2026"));
    assert!(apres("\u{b2}\u{b3}\u{b9}\u{2070}", "2026"));
}

#[test]
fn nombres_comme_python() {
    assert_eq!(flottant_python(".5"), Some(0.5));
    assert_eq!(flottant_python("5."), Some(5.0));
    assert_eq!(flottant_python("."), None);
    assert_eq!(flottant_python("1.2.3"), None);
    assert_eq!(flottant_python(&"9".repeat(400)), Some(f64::INFINITY));
    assert_eq!(entier_python("007"), Some(7));
    assert_eq!(entier_python(&"9".repeat(40)), None);
    for (x, voulu) in [
        (25.0, "25.0"),
        (24.46, "24.46"),
        (1e16, "1e+16"),
        (1.5e-5, "1.5e-05"),
        (0.0001, "0.0001"),
        (0.00001, "1e-05"),
        (123456789012345.6, "123456789012345.6"),
        (1e22, "1e+22"),
        (5e-324, "5e-324"),
        (0.1 + 0.2, "0.30000000000000004"),
        (1234.5, "1234.5"),
        (1e15, "1000000000000000.0"),
        (9999999999999998.0, "9999999999999998.0"),
        (-0.0, "-0.0"),
    ] {
        assert_eq!(repr_python(x), voulu);
    }
    assert_eq!(nombre_fr(24.46), "24,46");
    assert_eq!(nombre_fr(1234.5), nb("1~234,5"));
    assert_eq!(entier_fr(2671), nb("2~671"));
    assert_eq!(entier_fr(-1234567), nb("-1~234~567"));
    assert_eq!(entier_fr(999), "999");
    // sum() de Python 3.12 (compensée).
    assert_eq!(somme_python([0.1; 10]), 1.0);
    assert_eq!(somme_python([1e16, 1.0, -1e16]), 1.0);
    assert_eq!(somme_python([0.1, 0.2, 0.3]), 0.6);
}

#[test]
fn dates_comme_python() {
    assert_eq!(lire_horodatage("2000-01-01T00:00:00"), Some(0));
    assert_eq!(lire_horodatage("2026-12-10T11:51:00"), Some(850_218_660));
    assert_eq!(lire_horodatage("2024-02-29T00:00:00"), Some(762_480_000));
    for impossible in [
        "2026-02-29T00:00:00",
        "2026-04-31T00:00:00",
        "0000-01-01T00:00:00",
        "2026-13-01T00:00:00",
        "2026-00-01T00:00:00",
        "2026-12-10T24:00:00",
        "2026-12-10T12:60:00",
        "2026-12-10T12:00:60",
        "2026-12-10T12:00:61",
        "2026-12-0\u{665}T12:00:00",
    ] {
        assert_eq!(lire_horodatage(impossible), None, "{impossible}");
    }
    assert_eq!(
        lire_horodatage("2026-12-1\u{665}T1\u{665}:0\u{665}:0\u{665}"),
        lire_horodatage("2026-12-15T15:05:05")
    );
    assert_eq!(
        ecrire_horodatage(850_218_660 + 30).as_deref(),
        Some("2026-12-10T11:51:30")
    );
    assert_eq!(ecrire_horodatage(-1).as_deref(), Some("1999-12-31T23:59:59"));
    assert_eq!(
        ecrire_horodatage(lire_horodatage("9999-12-31T23:59:59").unwrap_or(0) + 1),
        None
    );
    // (datetime(2000, 1, 1) + timedelta(seconds=x)).strftime(...), valeurs de Python 3.12.
    for (x, voulu) in [
        (0.9999995, "2000-01-01T00:00:01"),
        (1.4999995, "2000-01-01T00:00:01"),
        (0.0000005, "2000-01-01T00:00:00"),
        (0.0000015, "2000-01-01T00:00:00"),
        (-0.5, "1999-12-31T23:59:59"),
        (-0.0000005, "2000-01-01T00:00:00"),
        (1e9 + 0.9999996, "2031-09-09T01:46:41"),
        (849613462.9999995, "2026-12-03T11:44:23"),
        (849613462.5, "2026-12-03T11:44:22"),
        (123.4567894, "2000-01-01T00:02:03"),
    ] {
        assert_eq!(
            horodatage_de_secondes(x).as_deref(),
            Some(voulu),
            "timedelta(seconds={x})"
        );
    }
}

#[test]
fn ascii_fr_comme_nfkd() {
    assert_eq!(ascii_fr("Plein \u{e9}cran"), "Plein ecran");
    assert_eq!(ascii_fr("Fen\u{ea}tre sans bordure"), "Fenetre sans bordure");
    assert_eq!(ascii_fr("\u{152}uvre \u{c6} \u{df}"), "uvre  ");
    assert_eq!(ascii_fr("\u{fb01}n\u{a0}\u{2460}\u{ff21}\u{bd}\u{2026}"), "fin 1A12...");
    assert_eq!(ascii_fr("\u{1d400}\u{1d401}"), "AB");
    assert_eq!(ascii_fr("P\u{142}ny \u{4e2d}"), "Pny ");
}

#[test]
fn nom_de_base_comme_ntpath() {
    assert_eq!(nom_de_base(r"C:\a\b\jeu.log"), "jeu.log");
    assert_eq!(nom_de_base("C:/a/b/jeu.log"), "jeu.log");
    assert_eq!(nom_de_base("C:jeu.log"), "jeu.log");
    assert_eq!(nom_de_base("jeu.log"), "jeu.log");
    assert_eq!(nom_de_base(r"C:\a\"), "");
    assert_eq!(nom_de_base(r"\\serveur\partage"), "");
    assert_eq!(nom_de_base(r"\\serveur\partage\j.log"), "j.log");
}

// ----- parties.csv ----------------------------------------------------------------------------------------------

fn lire_csv(chemin: &Path) -> Vec<Vec<String>> {
    let texte = fs::read_to_string(chemin).expect("csv");
    assert!(!texte.starts_with('\u{feff}'), "pas de BOM");
    texte
        .split_terminator("\r\n")
        .map(|l| l.split(',').map(String::from).collect())
        .collect()
}

#[test]
fn historique_comme_le_script() {
    let dossier = DossierTemp::nouveau("historique");
    let r = resumer(&concat(&[menu_test(), monde_test()])).expect("bilan");
    let menus = resumer(&menu_test()).expect("menus");
    let h = dossier.0.join("parties.csv");
    let infos = InfosPartie::default();
    let premiere = ajouter_historique(&h, r"C:\x\a.log", &r, &infos).expect("a");
    assert_eq!(
        premiere,
        AjoutHistorique::Ajoutee {
            colonnes: COLONNES_HISTORIQUE.map(String::from).to_vec(),
            entete_ancien: false
        }
    );
    assert_eq!(
        ajouter_historique(&h, "b.log", &menus, &infos).expect("b"),
        AjoutHistorique::NonMesuree
    );
    ajouter_historique(&h, "c.log", &r, &infos).expect("c");
    let lignes = lire_csv(&h);
    assert_eq!(lignes[0], COLONNES_HISTORIQUE);
    assert_eq!(
        lignes.iter().skip(1).map(|l| l[0].as_str()).collect::<Vec<_>>(),
        ["a.log", "c.log"]
    );
    assert_eq!(
        lignes[1],
        [
            "a.log",
            "2026-12-10T11:51:00",
            "20",
            "27.5",
            "30.0",
            "20.0",
            "75",
            "4",
            "5",
            "1",
            "120",
            "3000",
            "0",
            "1792x971",
            "2",
            "960x544",
            "",
            "",
            "",
            ""
        ]
    );
    // Un fichier commencé avec un en-tête ancien : la ligne suit ses colonnes.
    let ancien = dossier.0.join("ancien.csv");
    fs::write(&ancien, "log,real_fps,hold30_pct\r\n").expect("ancien");
    let ajout = ajouter_historique(&ancien, "d.log", &r, &infos).expect("d");
    assert!(matches!(
        ajout,
        AjoutHistorique::Ajoutee {
            entete_ancien: true,
            ..
        }
    ));
    assert_eq!(
        lire_csv(&ancien),
        [["log", "real_fps", "hold30_pct"], ["d.log", "27.5", "75"]]
    );
    // L'en-tête actuel de play-summary.py (16 colonnes) : les colonnes du lanceur sont laissées de côté.
    let script = dossier.0.join("script.csv");
    fs::write(&script, format!("{}\r\n", COLONNES_HISTORIQUE[..16].join(","))).expect("script");
    let avec_infos = InfosPartie {
        profil: "G7 keep".into(),
        paquet_sha: "9914372c572606bd".into(),
        prereglage: "Léger".into(),
        shaders_prets: Some(false),
    };
    ajouter_historique(&script, "e.log", &r, &avec_infos).expect("e");
    assert_eq!(lire_csv(&script)[1].len(), 16);
    // Fichier nouveau avec les infos du lanceur, et une valeur à mettre entre guillemets.
    let infos_csv = dossier.0.join("infos.csv");
    let virgule = InfosPartie {
        profil: "G7, \"keep\"".into(),
        shaders_prets: Some(true),
        ..avec_infos.clone()
    };
    ajouter_historique(&infos_csv, "f.log", &r, &virgule).expect("f");
    let texte = fs::read_to_string(&infos_csv).expect("infos");
    assert!(
        texte.ends_with(",960x544,\"G7, \"\"keep\"\"\",9914372c572606bd,Léger,oui\r\n"),
        "{texte}"
    );
    // Colonnes d'un en-tête ancien que le script connaît aussi (held, window_from, display_last).
    let rares = dossier.0.join("rares.csv");
    fs::write(&rares, "held,window_from,display_last,inconnue\n").expect("rares");
    ajouter_historique(&rares, "g.log", &r, &infos).expect("g");
    assert_eq!(
        fs::read_to_string(&rares).expect("rares"),
        "held,window_from,display_last,inconnue\n3,frame generation,Fenetre,\r\n"
    );
    // Fichier vide : traité comme nouveau.
    let vide = dossier.0.join("vide.csv");
    fs::write(&vide, "").expect("vide");
    ajouter_historique(&vide, "h.log", &r, &infos).expect("h");
    assert_eq!(lire_csv(&vide)[0], COLONNES_HISTORIQUE);
}

#[test]
fn historique_une_seule_ligne_par_journal() {
    let dossier = DossierTemp::nouveau("une-fois");
    let r = resumer(&concat(&[menu_test(), monde_test()])).expect("bilan");
    let menus = resumer(&menu_test()).expect("menus");
    let h = dossier.0.join("parties.csv");
    let infos = InfosPartie::default();
    assert!(!historique_contient(&h, "a.log").expect("absent"), "fichier absent");

    let verrou = VerrouHistorique::prendre(&h).expect("verrou");
    assert_eq!(verrou.historique(), h.as_path());
    assert!(matches!(
        verrou.ajouter_une_fois(r"C:\journaux\A.log", &r, &infos).expect("a"),
        AjoutUnique::Fait(AjoutHistorique::Ajoutee { .. })
    ));
    // Même journal (casse ou dossier différents) : rien n'est ajouté.
    assert_eq!(
        verrou.ajouter_une_fois("a.LOG", &r, &infos).expect("a bis"),
        AjoutUnique::DejaPresente
    );
    assert_eq!(
        verrou.ajouter_une_fois("menus.log", &menus, &infos).expect("menus"),
        AjoutUnique::Fait(AjoutHistorique::NonMesuree)
    );
    assert!(matches!(
        verrou.ajouter_une_fois("b.log", &r, &infos).expect("b"),
        AjoutUnique::Fait(AjoutHistorique::Ajoutee { .. })
    ));
    drop(verrou);
    let lignes = lire_csv(&h);
    assert_eq!(
        lignes.iter().skip(1).map(|l| l[0].as_str()).collect::<Vec<_>>(),
        ["A.log", "b.log"]
    );
    assert!(historique_contient(&h, r"X:\ailleurs\b.log").expect("b"));
    assert!(!historique_contient(&h, "c.log").expect("c"));
    assert!(!historique_contient(&h, r"C:\journaux\").expect("dossier seul"));
    assert!(dossier.0.join("parties.csv.verrou").is_file());

    // Colonne log ailleurs, champ entre guillemets sur deux lignes, BOM : la colonne est bien lue.
    let ancien = dossier.0.join("ancien.csv");
    fs::write(
        &ancien,
        "\u{feff}real_fps,log\r\n\"27,5\",\"x\r\ny.log\"\r\n27.5,d.log\r\n",
    )
    .expect("ancien");
    assert!(historique_contient(&ancien, "d.log").expect("d"));
    assert!(historique_contient(&ancien, "x\r\ny.log").expect("x"));
    assert!(!historique_contient(&ancien, "27.5").expect("autre colonne"));
    // Sans colonne log : aucun journal ; pas de l'UTF-8 : refusé comme par ajouter_historique.
    let sans_log = dossier.0.join("sans-log.csv");
    fs::write(&sans_log, "real_fps\r\nd.log\r\n").expect("sans log");
    assert!(!historique_contient(&sans_log, "d.log").expect("sans log"));
    let latin = dossier.0.join("latin.csv");
    fs::write(&latin, b"log\r\n\xe9.log\r\n").expect("latin");
    assert_eq!(
        historique_contient(&latin, "x.log").unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[cfg(windows)]
#[test]
fn verrou_de_l_historique_exclusif_entre_lanceurs() {
    let dossier = DossierTemp::nouveau("verrou");
    let h = dossier.0.join("parties.csv");
    let premier = VerrouHistorique::prendre(&h).expect("premier verrou");
    let attente = std::time::Duration::from_millis(150);
    let debut = std::time::Instant::now();
    let refus = VerrouHistorique::prendre_en_attendant(&h, attente).expect_err("verrou déjà tenu");
    assert_eq!(refus.raw_os_error(), Some(32), "{refus}");
    assert!(debut.elapsed() >= attente);
    drop(premier);
    VerrouHistorique::prendre_en_attendant(&h, attente).expect("verrou rendu");
}

#[test]
fn csv_comme_le_module_de_python() {
    assert_eq!(premier_enregistrement_csv("").expect("vide"), None);
    assert_eq!(
        premier_enregistrement_csv("\r\nlog\r\n").expect("ligne vide"),
        Some(vec![])
    );
    assert_eq!(
        premier_enregistrement_csv("a,b").expect("sans fin"),
        Some(vec!["a".into(), "b".into()])
    );
    assert_eq!(
        premier_enregistrement_csv("a,\r\n").expect("vide final"),
        Some(vec!["a".into(), String::new()])
    );
    assert_eq!(
        premier_enregistrement_csv("\"a,b\",\"c\r\nd\",\"e\"\"f\"x,g\rsuite").expect("guillemets"),
        Some(vec!["a,b".into(), "c\r\nd".into(), "e\"fx".into(), "g".into()])
    );
    assert_eq!(
        premier_enregistrement_csv("\"ouvert").expect("ouvert"),
        Some(vec!["ouvert".into()])
    );
    assert_eq!(
        premier_enregistrement_csv("\u{feff}log,x\n").expect("bom"),
        Some(vec!["\u{feff}log".into(), "x".into()])
    );
    assert!(premier_enregistrement_csv(&"a".repeat(LIMITE_CHAMP_CSV + 1)).is_err());
    assert!(premier_enregistrement_csv(&"a".repeat(LIMITE_CHAMP_CSV)).is_ok());
    assert_eq!(ligne_csv(&[""]), "\"\"\r\n");
    assert_eq!(ligne_csv(&["", ""]), ",\r\n");
    assert_eq!(ligne_csv(&["a b", "c\nd", "e"]), "a b,\"c\nd\",e\r\n");
}

/// Jalon 213 : le bilan affiché suit la langue des textes (« 29,92 » ou « 29.92 », « 2 465 » ou « 2,465 »), mais ce
/// que relisent des outils n'en dépend jamais : la ligne de `parties.csv` et le JSON de `play-summary.py` sont les
/// mêmes octets en français et en anglais.
#[test]
fn formats_machine_independants_de_la_langue() {
    use crate::textes::{Langue, dans_la_langue};
    let journal = dossier_donnees().join("monde-stable.log");
    let r = bilan_du_journal(&journal).expect("bilan du journal de test");
    let infos = InfosPartie {
        profil: "G7".into(),
        paquet_sha: "9914372c572606bd".repeat(4),
        prereglage: "leger".into(),
        shaders_prets: Some(true),
    };
    let dossier = DossierTemp::nouveau("langues");
    let ecrire = |langue: Langue| {
        dans_la_langue(langue, || {
            let csv = dossier.0.join(format!("parties-{}.csv", langue.code()));
            ajouter_historique(&csv, "G7-20261211-210405.log", &r, &infos).expect("ligne de parties.csv");
            let json = r.vers_json().to_string();
            let texte = texte_bilan("G7-20261211-210405.log", &r).join("\n");
            (fs::read(&csv).expect("parties.csv relu"), json, texte)
        })
    };
    let (csv_fr, json_fr, texte_fr) = ecrire(Langue::Francais);
    let (csv_en, json_en, texte_en) = ecrire(Langue::Anglais);
    assert_eq!(csv_fr, csv_en, "parties.csv ne doit pas dépendre de la langue");
    assert_eq!(json_fr, json_en, "le JSON ne doit pas dépendre de la langue");
    let csv = String::from_utf8(csv_fr).unwrap();
    assert!(csv.contains(",29.92,") && csv.contains(",oui"), "{csv}");
    assert!(json_fr.contains("\"real_fps\":29.92"), "{json_fr}");
    // L'affichage, lui, suit la langue.
    assert!(
        texte_fr.contains("Vraies images par seconde\u{a0}: 29,92 "),
        "{texte_fr}"
    );
    assert!(texte_fr.contains(&nb("2~465 en moyenne")), "{texte_fr}");
    assert!(texte_en.contains("Real frames per second: 29.92 "), "{texte_en}");
    assert!(texte_en.contains("2,465 on average"), "{texte_en}");
}

/// Revue M8 : un journal démesuré (fichier creux de 300 Mo : rien n'est écrit sur le disque) n'est pas chargé en
/// mémoire. Le bilan est refusé d'après sa taille, avant toute lecture, avec un message qui dit la taille et la
/// limite.
#[cfg(windows)]
#[test]
fn journal_demesure_refuse_sans_etre_lu() {
    let dossier = DossierTemp::nouveau("journal-demesure");
    let chemin = dossier.0.join("G7-20261211-120000.log");
    let debut = b"2026-12-11T12:00:00.000000Z  INFO larp: debut\n";
    crate::config::essais::fichier_creux(&chemin, 300 * 1024 * 1024, &[(0, debut)]);
    let erreur = bilan_du_journal(&chemin).expect_err("journal de 300 Mo refusé");
    let texte = erreur.texte("G7-20261211-120000.log");
    assert!(texte.contains("G7-20261211-120000.log"), "{texte}");
    assert!(texte.contains("300\u{a0}Mo"), "{texte}");
    assert!(texte.contains("256\u{a0}Mo"), "{texte}");
    // Juste sous la limite, le journal se lit (ici, une partie sans entrée dans le monde).
    let petit = dossier.0.join("G7-20261211-130000.log");
    crate::config::essais::fichier_creux(&petit, 4 * 1024 * 1024, &[(0, debut)]);
    assert!(bilan_du_journal(&petit).expect("journal de 4 Mo lu").mesure.is_none());
}

// ----- dernier bloc de 5 s (partie en cours) ----------------------------------------------------------------------

#[test]
fn dernier_bloc_d_une_partie_en_cours() {
    let rythme = |heure: &str, images: u32| {
        format!(
            "{heure}  INFO larp_gpu::host: times between presents over {images} frames: shortest 32.4 ms, median 33.3, \
             95th percentile 33.8, 99th 34.0, longest 34.4; change from one to the next: median 0.3 ms, 95th \
             percentile 1.0, largest 1.5"
        )
    };
    let ips = |heure: &str, objets: u32| {
        format!(
            "\u{1b}[2m{heure}\u{1b}[0m  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (5.0 ms preparing: copies 0.1 ms \
             0.2 MB; 0.0 ms on the GPU; 0.1 ms copying back 0.0 MB), {objets} draws/frame; dropped per frame: 0 \
             without a host pipeline (0 being made), 0 indirect executions; the card about 72% busy"
        )
    };
    let mut lignes = vec![
        "ligne coupée au début de la lecture".to_owned(),
        rythme("2026-12-11T10:00:05.000000Z", 150),
        ips("2026-12-11T10:00:05.001000Z", 2259),
    ];
    // Une seule ligne de rythme : pas encore de bloc.
    assert_eq!(dernier_bloc(&lignes), None);
    lignes.push(rythme("2026-12-11T10:00:10.000000Z", 149));
    lignes.push(ips("2026-12-11T10:00:10.001000Z", 2380));
    lignes.push("2026-12-11T10:00:10.5Z  INFO larp_gpu::host: times between presents over x frames".to_owned());
    let bloc = dernier_bloc(&lignes).expect("dernier bloc");
    assert!((bloc.ips - 29.8).abs() < 1e-9, "{bloc:?}");
    assert_eq!(bloc.objets, Some(2380));
    // Sans ligne d'images/s : le rythme seul.
    let sans_objets: Vec<String> = lignes.iter().filter(|l| !l.contains(" fps, ")).cloned().collect();
    assert_eq!(dernier_bloc(&sans_objets).map(|b| b.objets), Some(None));
}
