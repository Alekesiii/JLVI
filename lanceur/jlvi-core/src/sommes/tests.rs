//! Tests de la vérification d'un téléchargement : listes au format des versions réelles (vodka, larp, MiniXS) écrites
//! dans `%TEMP%` avec de faux fichiers téléchargés.

use super::*;

use std::sync::atomic::{AtomicU32, Ordering};

/// Dossier temporaire propre à un test, sous `%TEMP%`, retiré à la fin du test.
struct DossierTemp(PathBuf);

impl DossierTemp {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU32 = AtomicU32::new(0);
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let chemin = std::env::temp_dir().join(format!("jlvi-sommes-{}-{rang}-{nom}", std::process::id()));
        assert!(chemin.starts_with(std::env::temp_dir()));
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }

    fn chemin(&self) -> &Path {
        &self.0
    }
}

impl Drop for DossierTemp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// SHA-256 de « abc » (vecteur de référence) et de la chaîne vide.
const SHA_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const SHA_VIDE: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn empreinte(hex: &str) -> Empreinte {
    Empreinte::lire(hex).unwrap()
}

#[test]
fn formats_des_listes_reelles() {
    // vodka : minuscules, deux espaces, CRLF ; larp : majuscules et une note « (inside both zips) » ; sha256sum en mode
    // binaire (`*`) ; shasum --tag ; BOM et commentaires.
    let contenu = format!(
        "\u{feff}# liste de test\r\n\
         {SHA_ABC}  vodka-win64.zip\r\n\
         {}  larp.exe (inside both zips)\r\n\
         {SHA_VIDE} *VODKA-Setup.exe\r\n\
         SHA256 (MiniXS.exe) = {SHA_ABC}\r\n\
         \r\n\
         pas une ligne d'empreinte\r\n\
         {SHA_ABC} un-seul-espace.zip\r\n\
         {}  court.zip\r\n",
        SHA_ABC.to_uppercase(),
        &SHA_ABC[..60],
    );
    let liste = lire_liste(&contenu);
    let noms: Vec<&str> = liste.entrees.iter().map(|entree| entree.nom.as_str()).collect();
    assert_eq!(
        noms,
        [
            "vodka-win64.zip",
            "larp.exe (inside both zips)",
            "VODKA-Setup.exe",
            "MiniXS.exe"
        ]
    );
    assert_eq!(liste.entrees[1].attendue, empreinte(SHA_ABC));
    assert_eq!(liste.entrees[2].attendue, empreinte(SHA_VIDE));
    assert_eq!(liste.illisibles, 3);
}

#[test]
fn noms_hors_du_dossier_refuses() {
    for nom in [
        "..\\JLVI\\jlvi.json",
        "../secret.txt",
        "a/../../b",
        "C:\\Windows\\win.ini",
        "C:win.ini",
        "\\\\serveur\\partage\\x.zip",
        "\\racine.zip",
        "/racine.zip",
        "x.zip:flux",
        "nul\u{0}.zip",
        "",
        ".",
    ] {
        assert_eq!(chemin_relatif(nom), None, "{nom:?}");
    }
    assert_eq!(chemin_relatif("./x.zip"), Some(PathBuf::from("x.zip")));
    assert_eq!(chemin_relatif("bin/larp.exe"), Some(Path::new("bin").join("larp.exe")));
}

#[test]
fn verification_d_un_telechargement() {
    let temp = DossierTemp::nouveau("liste");
    fs::write(temp.chemin().join("vodka-win64.zip"), b"abc").unwrap();
    fs::write(temp.chemin().join("VODKA-Setup.exe"), b"pas le bon contenu").unwrap();
    fs::create_dir_all(temp.chemin().join("bin")).unwrap();
    fs::write(temp.chemin().join("bin").join("vide.dll"), b"").unwrap();
    fs::create_dir(temp.chemin().join("dossier.zip")).unwrap();
    let liste = temp.chemin().join("SHA256SUMS.txt");
    fs::write(
        &liste,
        format!(
            "{SHA_ABC}  vodka-win64.zip\n{SHA_ABC}  VODKA-Setup.exe\n{SHA_VIDE}  bin/vide.dll\n\
             {SHA_ABC}  larp.exe (inside both zips)\n{SHA_ABC}  ..\\ailleurs.zip\n{SHA_ABC}  dossier.zip\n\
             {SHA_ABC}  nom?interdit.zip\nligne illisible\n"
        ),
    )
    .unwrap();

    let verification = verifier_liste(&liste).unwrap();
    let etats: Vec<(&str, &Etat)> = verification
        .resultats
        .iter()
        .map(|resultat| (resultat.nom.as_str(), &resultat.etat))
        .collect();
    assert_eq!(etats[0], ("vodka-win64.zip", &Etat::Conforme));
    assert_eq!(
        etats[1],
        (
            "VODKA-Setup.exe",
            &Etat::Differente {
                calculee: Empreinte::des_octets(b"pas le bon contenu")
            }
        )
    );
    assert_eq!(etats[2], ("bin/vide.dll", &Etat::Conforme));
    assert_eq!(etats[3], ("larp.exe (inside both zips)", &Etat::Absent));
    assert_eq!(etats[4], ("..\\ailleurs.zip", &Etat::Refuse));
    assert_eq!(etats[5], ("dossier.zip", &Etat::Absent));
    assert_eq!(etats[6], ("nom?interdit.zip", &Etat::Absent));
    assert_eq!(verification.illisibles, 1);
    assert_eq!(verification.verifies(), 3);
    assert_eq!(verification.verdict(), Verdict::Differente);

    // Les lignes affichées : une par fichier, les lignes illisibles, puis le verdict.
    let lignes = verification.lignes();
    assert_eq!(lignes.len(), 9);
    assert!(
        lignes[1].contains("VODKA-Setup.exe") && lignes[1].contains(&SHA_ABC[..16]),
        "{}",
        lignes[1]
    );
    assert_eq!(lignes[8], texte("sommes.verdict.different"));
    assert!(
        lignes.iter().all(|ligne| !ligne.contains("[texte manquant")),
        "{lignes:?}"
    );

    // La liste et les fichiers sont seulement lus.
    assert_eq!(fs::read(temp.chemin().join("vodka-win64.zip")).unwrap(), b"abc");
}

#[test]
fn verdicts() {
    let resultat = |etat: Etat| Resultat {
        nom: "x.zip".to_owned(),
        attendue: empreinte(SHA_ABC),
        etat,
    };
    let verification = |etats: Vec<Etat>| Verification {
        liste: Some(PathBuf::from("SHA256SUMS.txt")),
        resultats: etats.into_iter().map(resultat).collect(),
        illisibles: 0,
    };
    assert_eq!(
        verification(vec![Etat::Conforme, Etat::Absent]).verdict(),
        Verdict::Conforme
    );
    assert_eq!(
        verification(vec![Etat::Absent, Etat::Absent]).verdict(),
        Verdict::RienAVerifier
    );
    assert_eq!(
        verification(vec![Etat::Conforme, Etat::Refuse]).verdict(),
        Verdict::Incomplete
    );
    let illisible = Etat::Illisible {
        detail: "accès refusé".to_owned(),
    };
    assert_eq!(
        verification(vec![Etat::Conforme, illisible]).verdict(),
        Verdict::Incomplete
    );
    let differente = Etat::Differente {
        calculee: empreinte(SHA_VIDE),
    };
    assert_eq!(
        verification(vec![Etat::Refuse, differente]).verdict(),
        Verdict::Differente
    );
    assert_eq!(
        verification(vec![Etat::Conforme]).texte_du_verdict(),
        texte_avec("sommes.verdict.conforme", &[("nombre", "1")])
    );
    assert_eq!(
        verification(Vec::new()).texte_du_verdict(),
        texte("sommes.verdict.rien")
    );
}

#[test]
fn un_seul_fichier_et_une_empreinte_collee() {
    let temp = DossierTemp::nouveau("unique");
    let fichier = temp.chemin().join("JLVI-setup.exe");
    fs::write(&fichier, b"abc").unwrap();

    let identique = verifier_un_fichier(&fichier, &format!("  {}  ", SHA_ABC.to_uppercase())).unwrap();
    assert_eq!(identique.liste, None);
    assert_eq!(identique.verdict(), Verdict::Conforme);
    assert_eq!(
        identique.lignes().last().unwrap(),
        &texte("a_propos.empreintes_identiques")
    );
    let differente = verifier_un_fichier(&fichier, SHA_VIDE).unwrap();
    assert_eq!(differente.verdict(), Verdict::Differente);
    assert_eq!(
        differente.lignes().last().unwrap(),
        &texte("a_propos.empreintes_differentes")
    );

    assert_eq!(
        verifier_un_fichier(&fichier, "0123456789abcdef"),
        Err(ErreurSommes::EmpreinteMalFormee)
    );
    assert_eq!(
        ErreurSommes::EmpreinteMalFormee.message(),
        texte("a_propos.empreinte_mal_formee")
    );
    assert_eq!(
        verifier_un_fichier(temp.chemin(), SHA_ABC),
        Err(ErreurSommes::PasUnFichier {
            chemin: temp.chemin().to_path_buf()
        })
    );
}

#[test]
fn listes_refusees() {
    let temp = DossierTemp::nouveau("refus");
    let absente = temp.chemin().join("absente.txt");
    assert_eq!(
        verifier_liste(&absente),
        Err(ErreurSommes::PasUnFichier { chemin: absente })
    );
    assert!(matches!(
        verifier_liste(temp.chemin()),
        Err(ErreurSommes::PasUnFichier { .. })
    ));
    let vide = temp.chemin().join("vide.txt");
    fs::write(&vide, "rien de lisible\n").unwrap();
    assert_eq!(verifier_liste(&vide), Err(ErreurSommes::Vide { chemin: vide.clone() }));
    let grande = temp.chemin().join("grande.zip");
    fs::write(&grande, vec![b'x'; usize::try_from(TAILLE_MAX_LISTE).unwrap() + 1]).unwrap();
    let refus = verifier_liste(&grande).unwrap_err();
    assert_eq!(refus, ErreurSommes::TropGrande { chemin: grande });
    for erreur in [refus, ErreurSommes::Vide { chemin: vide }] {
        let message = erreur.message();
        assert!(!message.contains("[texte manquant"), "{message}");
        assert!(!message.contains('{'), "{message}");
    }
}

#[test]
fn textes_presents() {
    for cle in [
        "sommes.conforme",
        "sommes.differente",
        "sommes.absent",
        "sommes.refuse",
        "sommes.illisible",
        "sommes.lignes_illisibles",
        "sommes.verdict.conforme",
        "sommes.verdict.different",
        "sommes.verdict.incomplet",
        "sommes.verdict.rien",
        "sommes.erreur.pas_un_fichier",
        "sommes.erreur.trop_grande",
        "sommes.erreur.vide",
        "a_propos.empreintes_identiques",
        "a_propos.empreintes_differentes",
        "a_propos.empreinte_mal_formee",
        "erreur.lecture",
    ] {
        assert!(crate::textes::existe(cle), "clé absente de fr.json : {cle}");
    }
}
