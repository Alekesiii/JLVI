//! Tests de la chauffe guidée : suivi en direct sur les journaux de `tests\donnees\chauffe`, mémoire des paquets
//! chauds (lecture, écriture atomique, consultation) et textes.

use super::*;
use crate::config::essais::{DossierTemporaire, temporaires_restants};
use crate::journal::lignes_completes;
use crate::textes::existe;
use std::path::PathBuf;

const NB: char = '\u{a0}';

fn nb(texte: &str) -> String {
    texte.replace('~', &NB.to_string())
}

fn lire_fixture(nom: &str) -> String {
    let chemin = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("donnees")
        .join("chauffe")
        .join(nom);
    fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("{nom} illisible : {e}"))
}

/// Les lignes que dit le suivi en direct pour ces lignes du journal.
fn dites(lignes: &[&str]) -> Vec<String> {
    let mut suivi = SuiviEnDirect::nouveau();
    lignes.iter().filter_map(|ligne| suivi.lire(ligne)).collect()
}

fn en_cours(en_cours: &str, total: &str) -> String {
    nb(&format!("Préparation des shaders~: {en_cours} restants sur {total}…"))
}

/// Une ligne d'images/s horodatée à `s` secondes après 2026-01-01T00:00:00Z, avec `n` pipelines en création.
fn compte(s: u32, n: u32) -> String {
    format!(
        "2026-01-01T00:{:02}:{:02}.000000Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (0.3 ms preparing), 1 \
         draws/frame; dropped per frame: 0 without a host pipeline ({n} being made), 0 indirect executions",
        s / 60,
        s % 60
    )
}

fn annonce(s: u32, listes: u32) -> String {
    format!(
        "2026-01-01T00:{:02}:{:02}.000000Z  INFO larp_gpu::pipeline::make: pipelines: those of the title's creations \
         in earlier runs are queued listed={listes} queued={listes} ms=1900",
        s / 60,
        s % 60
    )
}

// ----- suivi en direct ------------------------------------------------------------------------------------------

#[test]
fn suivi_en_direct_d_un_demarrage_chaud() {
    let texte = lire_fixture("chaud.log");
    let lignes = lignes_completes(&texte);
    assert_eq!(
        dites(&lignes),
        [
            en_cours("83~521", "83~521"),
            en_cours("21~611", "83~521"),
            en_cours("1~272", "83~521"),
            nb("Shaders prêts~: les 83~521 pipelines à refaire sont faits, 16~s après leur annonce."),
        ]
    );
}

#[test]
fn suivi_en_direct_d_un_demarrage_froid_une_ligne_au_plus_toutes_les_5_s() {
    let texte = lire_fixture("froid.log");
    let lignes = lignes_completes(&texte);
    let attendu: Vec<String> = [
        "83~521", "82~576", "82~160", "81~894", "81~707", "81~467", "79~560", "26~425", "21~543", "13~510", "6~338",
        "4~699",
    ]
    .iter()
    .map(|n| en_cours(n, "83~521"))
    .chain([nb(
        "Shaders prêts~: les 83~521 pipelines à refaire sont faits, 1~min~46~s après leur annonce.",
    )])
    .collect();
    // Le compte de 3,9 s après l'annonce (82 868) est tu : moins de 5 s après la ligne de l'annonce.
    assert_eq!(dites(&lignes), attendu);
}

#[test]
fn comptes_chaque_seconde_dits_toutes_les_5_s_et_jamais_deux_fois_le_meme() {
    let mut lignes = vec![annonce(0, 1000)];
    for s in 1..=20 {
        lignes.push(compte(s, 1000 - s * 10));
    }
    // Un compte figé n'est pas redit, même 5 s plus tard.
    lignes.push(compte(26, 800));
    lignes.push(compte(31, 800));
    let lignes: Vec<&str> = lignes.iter().map(String::as_str).collect();
    let dites = dites(&lignes);
    assert_eq!(
        dites,
        [
            en_cours("1~000", "1~000"),
            en_cours("950", "1~000"),
            en_cours("900", "1~000"),
            en_cours("850", "1~000"),
            en_cours("800", "1~000"),
        ]
    );
}

#[test]
fn rien_avant_l_annonce_et_rien_apres_shaders_prets() {
    let lignes = [
        compte(1, 500),
        "[jlvi] Profil : TEST".to_owned(),
        annonce(2, 0),
        compte(3, 0),
        annonce(4, 9),
    ];
    let lignes: Vec<&str> = lignes.iter().map(String::as_str).collect();
    assert_eq!(
        dites(&lignes),
        [nb("Shaders prêts~: aucun pipeline des parties précédentes à refaire.")]
    );
    assert_eq!(dites(&lignes[..2]), Vec::<String>::new());
}

#[test]
fn la_fin_de_file_annoncee_dit_shaders_prets() {
    let lignes = [
        annonce(0, 50),
        compte(5, 20),
        "2026-01-01T00:00:08.500000Z  INFO larp_gpu::pipeline::make: pipelines: every queued one is made, the title \
         gets its input made=50"
            .to_owned(),
        compte(10, 0),
    ];
    let lignes: Vec<&str> = lignes.iter().map(String::as_str).collect();
    let mut suivi = SuiviEnDirect::nouveau();
    let dites: Vec<String> = lignes.iter().filter_map(|l| suivi.lire(l)).collect();
    assert_eq!(
        dites,
        [
            en_cours("50", "50"),
            en_cours("20", "50"),
            nb("Shaders prêts~: les 50 pipelines à refaire sont faits, 8~s après leur annonce."),
        ]
    );
    assert!(chauffe_acquise(&suivi.etat()));
}

#[test]
fn chauffe_acquise_si_chaud_ou_file_entierement_faite() {
    let etat = |nom: &str| journal::etat_chauffe(lignes_completes(&lire_fixture(nom)));
    // Démarrage chaud.
    let chaud = etat("chaud.log");
    assert_eq!(chaud.verdict, VerdictChauffe::Chaud);
    assert!(chauffe_acquise(&chaud));
    // Démarrage froid, mais toute la file a été refaite pendant la partie : le paquet est chaud pour la suivante.
    let froid = etat("froid.log");
    assert_eq!(froid.verdict, VerdictChauffe::Froid);
    assert!(froid.tous_faits_apres_s.is_some());
    assert!(chauffe_acquise(&froid));
    // Le même démarrage froid, partie fermée à 60 s : la file n'est pas finie.
    let texte = lire_fixture("froid.log");
    let coupe: Vec<&str> = lignes_completes(&texte).into_iter().take(12).collect();
    let froid_coupe = journal::etat_chauffe(&coupe);
    assert_eq!(froid_coupe.verdict, VerdictChauffe::Froid);
    assert_eq!(froid_coupe.restants, Some(21_543));
    assert!(!chauffe_acquise(&froid_coupe));
    // Pas d'annonce : rien à mémoriser.
    let sans = etat("inconnu-sans-annonce.log");
    assert_eq!(sans.file_annoncee, None);
    assert!(!chauffe_acquise(&sans));
}

// ----- mémoire ------------------------------------------------------------------------------------------------

const SHA_A: &str = "aaaaaaaaaaaaaaaabbbbbbbbbbbbbbbbccccccccccccccccdddddddddddddddd";
const SHA_B: &str = "1111111111111111222222222222222233333333333333334444444444444444";

fn exe() -> PathBuf {
    PathBuf::from(r"X:\JLVI\paquets\G7\bin\larp.exe")
}

fn paquet(sha: &str, pilote: &str, date: &str) -> PaquetChaud {
    PaquetChaud {
        sha256: sha.to_owned(),
        exe: exe().display().to_string(),
        pilote_nvidia: pilote.to_owned(),
        date: date.to_owned(),
        profil: "G7".to_owned(),
        journal: "G7-20261211-203502.log".to_owned(),
        verdict: "chaud".to_owned(),
        file_annoncee: 83_521,
        file_faite_apres_s: Some(16.4),
    }
}

#[test]
fn consulter_la_memoire() {
    let mut memoire = MemoireChauffe::default();
    assert_eq!(
        memoire.consulter(Some(SHA_A), &exe(), Some("581.57")),
        EtatMemoire::Aucune {
            sha256: SHA_A.to_owned()
        }
    );
    memoire.noter(paquet(SHA_A, "581.57", "2026-12-11 21:04:05"));
    let valide = memoire.consulter(Some(&SHA_A.to_uppercase()), &exe(), Some("581.57"));
    assert!(valide.est_valide(), "{valide:?}");
    assert_eq!(
        valide.texte(),
        nb(
            "Paquet mémorisé chaud pour le pilote 581.57 après la partie du 11/12/2026 à 21:04 \
            (G7-20261211-203502.log)."
        )
    );
    // Un autre pilote rend la mémoire caduque.
    let autre_pilote = memoire.consulter(Some(SHA_A), &exe(), Some("590.12"));
    assert!(!autre_pilote.est_valide());
    assert_eq!(
        autre_pilote.texte(),
        nb(
            "Chauffe mémorisée pour le pilote 581.57, mais le pilote est maintenant 590.12~: elle ne vaut plus, la \
            chauffe est à refaire en jouant."
        )
    );
    // Pilote illisible : inutilisable.
    let inconnu = memoire.consulter(Some(SHA_A), &exe(), None);
    assert!(matches!(inconnu, EtatMemoire::PiloteInconnu(_)), "{inconnu:?}");
    // Un autre exe au même chemin (casse et séparateurs ignorés) : l'exe a changé.
    let autre_exe = memoire.consulter(
        Some(SHA_B),
        Path::new("x:/jlvi/PAQUETS/g7/bin/larp.exe"),
        Some("581.57"),
    );
    assert!(matches!(autre_exe, EtatMemoire::AutreExe(_)), "{autre_exe:?}");
    assert_eq!(
        autre_exe.texte(),
        nb(
            "Chauffe mémorisée le 11/12/2026 pour un autre exe (SHA-256 aaaaaaaaaaaaaaaa)~: l'exe du paquet a changé, \
            la chauffe est à refaire en jouant."
        )
    );
    // Un autre exe ailleurs : rien de mémorisé pour lui.
    assert_eq!(
        memoire.consulter(
            Some(SHA_B),
            Path::new(r"X:\JLVI\paquets\H6\bin\larp.exe"),
            Some("581.57")
        ),
        EtatMemoire::Aucune {
            sha256: SHA_B.to_owned()
        }
    );
    assert_eq!(
        memoire.consulter(None, &exe(), Some("581.57")),
        EtatMemoire::EmpreinteInconnue
    );
    // Noter de nouveau la même empreinte remplace son entrée.
    memoire.noter(paquet(&SHA_A.to_uppercase(), "590.12", "2026-12-12 10:00:00"));
    assert_eq!(memoire.paquets.len(), 1);
    assert!(memoire.consulter(Some(SHA_A), &exe(), Some("590.12")).est_valide());
    memoire.noter(paquet(SHA_B, "590.12", "2026-12-12 11:00:00"));
    assert_eq!(memoire.paquets.len(), 2);
}

#[test]
fn memoire_absente_vide_puis_ecrite_de_facon_atomique_et_relue() {
    let dossier = DossierTemporaire::nouveau("chauffe-memoire");
    let fichier = dossier.chemin().join("racine").join(FICHIER_MEMOIRE);
    assert_eq!(MemoireChauffe::charger(&fichier).unwrap(), MemoireChauffe::default());
    let mut memoire = MemoireChauffe::default();
    memoire.noter(paquet(SHA_A, "581.57", "2026-12-11 21:04:05"));
    memoire.enregistrer(&fichier).expect("écriture de la mémoire");
    let relue = MemoireChauffe::charger(&fichier).expect("relecture");
    assert_eq!(relue, memoire);
    let texte = fs::read_to_string(&fichier).unwrap();
    assert!(texte.contains("\"format\": 1"), "{texte}");
    assert!(texte.contains(&format!("\"sha256\": \"{SHA_A}\"")), "{texte}");
    assert!(texte.contains("\"pilote_nvidia\": \"581.57\""), "{texte}");
    assert!(temporaires_restants(fichier.parent().unwrap()).is_empty());
    // Réécriture : l'ancien contenu est remplacé en entier.
    memoire.noter(paquet(SHA_B, "581.57", "2026-12-11 22:00:00"));
    memoire.enregistrer(&fichier).unwrap();
    assert_eq!(MemoireChauffe::charger(&fichier).unwrap().paquets.len(), 2);
    assert!(temporaires_restants(fichier.parent().unwrap()).is_empty());
}

#[test]
fn memoire_illisible_refusee_en_francais() {
    let dossier = DossierTemporaire::nouveau("chauffe-illisible");
    let fichier = dossier.chemin().join(FICHIER_MEMOIRE);
    fs::write(&fichier, "{ pas du json").unwrap();
    assert_eq!(MemoireChauffe::charger(&fichier).unwrap_err().cle(), "erreur.json");
    fs::write(&fichier, "\u{feff}{\"format\": 1, \"paquets\": []}").unwrap();
    assert_eq!(MemoireChauffe::charger(&fichier).unwrap_err().cle(), "erreur.bom");
    fs::write(&fichier, "{\"format\": 2, \"paquets\": []}").unwrap();
    let erreur = MemoireChauffe::charger(&fichier).unwrap_err();
    assert_eq!(erreur.cle(), "shaders.memoire.format_inconnu");
    let texte = EtatMemoire::Illisible(erreur.texte()).texte();
    assert!(texte.starts_with(&nb("Mémoire de la chauffe ignorée~: ")), "{texte}");
    assert!(texte.contains("format inconnu (2)"), "{texte}");
    // Champs facultatifs absents : la mémoire se lit quand même.
    fs::write(
        &fichier,
        format!("{{\"format\": 1, \"paquets\": [{{\"sha256\": \"{SHA_A}\", \"pilote_nvidia\": \"581.57\"}}]}}"),
    )
    .unwrap();
    let memoire = MemoireChauffe::charger(&fichier).unwrap();
    assert!(memoire.consulter(Some(SHA_A), &exe(), Some("581.57")).est_valide());
}

#[test]
fn paquet_de_la_partie() {
    let texte = lire_fixture("chaud.log");
    let etat = journal::etat_chauffe(lignes_completes(&texte));
    let paquet = PaquetChaud::de_la_partie(&SHA_A.to_uppercase(), &exe(), "581.57", "G7", "G7-1.log", &etat);
    assert_eq!(paquet.sha256, SHA_A);
    assert_eq!(paquet.verdict, "chaud");
    assert_eq!(paquet.file_annoncee, 83_521);
    assert!(paquet.file_faite_apres_s.is_some_and(|s| (s - 16.378).abs() < 1e-6));
    assert_eq!(date_et_heure(&paquet.date).1.len(), 5, "{}", paquet.date);
}

#[test]
fn dates_affichees() {
    assert_eq!(
        date_et_heure("2026-12-11 21:04:05"),
        ("11/12/2026".to_owned(), "21:04".to_owned())
    );
    assert_eq!(date_et_heure("hier"), ("hier".to_owned(), String::new()));
    assert_eq!(abregee(SHA_B), "1111111111111111");
}

#[test]
fn cles_utilisees_presentes() {
    for cle in CLES_TEXTE {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
}
