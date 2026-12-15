//! Tests des mises à jour, sans aucune requête : la réponse de l'API est figée (`api-v0.6.0.json`, relevée le
//! 14/12/2026, champs d'auteur retirés), le transport est un faux qui note chaque adresse demandée, et les zips sont
//! fabriqués ici. Tout est écrit dans des dossiers temporaires.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::AtomicU64;
use std::time::{SystemTime, UNIX_EPOCH};

use super::zip::{ErreurZip, crc32, extraire};
use super::*;

/// Réponse réelle de `GET /repos/Alekesiii/JLVI/releases/latest` du 14/12/2026.
const API_060: &str = include_str!("api-v0.6.0.json");
/// Empreinte du zip 0.6.0 publiée (`SHA256SUMS.txt` et champ `digest`).
const SHA_ZIP_060: &str = "40464be3808a13537c1021a7a1f723c28c89b09d890f1fc21961f7e92dac1b8b";
const ADRESSE_ZIP_060: &str = "https://github.com/Alekesiii/JLVI/releases/download/v0.6.0/JLVI-0.6.0-windows-x64.zip";
const ADRESSE_STOCKAGE: &str = "https://release-assets.githubusercontent.com/github-production-release-asset/1494920226/7ca998cb?sp=r&sv=2018-11-09&sig=abc%3D";

/// Dossier temporaire retiré à la fin du test.
struct Temporaire(PathBuf);

impl Temporaire {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let rang = COMPTEUR.fetch_add(1, OrdreAtomique::Relaxed);
        let dossier = std::env::temp_dir().join(format!("jlvi-maj-{nom}-{}-{rang}-{nanos}", std::process::id()));
        fs::create_dir_all(&dossier).unwrap();
        Self(dossier)
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// ----- faux transport -----------------------------------------------------------------------------------------------

/// Faux transport : une réponse par adresse ; note chaque adresse demandée.
#[derive(Default)]
struct Faux {
    reponses: HashMap<String, Result<FausseReponse, String>>,
    demandees: Vec<String>,
}

#[derive(Clone)]
enum FausseReponse {
    Corps(Vec<u8>),
    Redirection(String),
}

impl Faux {
    fn corps(mut self, adresse: &str, corps: &[u8]) -> Self {
        self.reponses
            .insert(adresse.to_owned(), Ok(FausseReponse::Corps(corps.to_vec())));
        self
    }

    fn redirection(mut self, adresse: &str, vers: &str) -> Self {
        self.reponses
            .insert(adresse.to_owned(), Ok(FausseReponse::Redirection(vers.to_owned())));
        self
    }
}

impl Transport for Faux {
    fn obtenir(
        &mut self,
        adresse: &Adresse,
        limite: u64,
        sortie: &mut dyn Write,
        suivi: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Reponse, String> {
        let texte_adresse = adresse.texte();
        self.demandees.push(texte_adresse.clone());
        match self.reponses.get(&texte_adresse).cloned() {
            None => Err(format!("faux transport : adresse inconnue {texte_adresse}")),
            Some(Err(erreur)) => Err(erreur),
            Some(Ok(FausseReponse::Redirection(vers))) => Ok(Reponse::Redirection(vers)),
            Some(Ok(FausseReponse::Corps(corps))) => {
                if corps.len() as u64 > limite {
                    return Err("trop grand".to_owned());
                }
                for (rang, morceau) in corps.chunks(7).enumerate() {
                    sortie.write_all(morceau).unwrap();
                    let fait = ((rang * 7) + morceau.len()) as u64;
                    if !suivi(fait, Some(corps.len() as u64)) {
                        return Err(texte("maj.telechargement.annule"));
                    }
                }
                Ok(Reponse::Corps {
                    taille: corps.len() as u64,
                })
            }
        }
    }
}

/// Transport qui échoue au premier appel : prouve qu'aucune requête n'est faite.
struct Interdit;

impl Transport for Interdit {
    fn obtenir(
        &mut self,
        adresse: &Adresse,
        _limite: u64,
        _sortie: &mut dyn Write,
        _suivi: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Reponse, String> {
        panic!("aucune requête ne devait être faite (demandée : {})", adresse.texte());
    }
}

/// Nom de l'archive de la version inventée 9.9.9 sur ce système : le zip Windows, ou l'archive Linux.
const NOM_999: &str = if cfg!(windows) { "JLVI-9.9.9-windows-x64.zip" } else { "JLVI-9.9.9-linux-x86_64.tar.gz" };

// ----- réponse de l'API ---------------------------------------------------------------------------------------------

/// Sous Linux, la réponse figée de la v0.6.0 n'a pas d'archive Linux : refusée sans rien télécharger ; avec une
/// archive Linux ajoutée, lue comme le zip sous Windows.
#[cfg(not(windows))]
#[test]
fn reponse_de_l_api_sous_linux() {
    let erreur = lire_reponse_api(API_060).unwrap_err();
    assert!(erreur.contains("JLVI-0.6.0-linux-x86_64.tar.gz"), "{erreur}");
    let avec_linux = reponse_modifiee(|json| {
        json["assets"].as_array_mut().unwrap().push(serde_json::json!({
            "name": "JLVI-0.6.0-linux-x86_64.tar.gz",
            "size": 1234,
            "browser_download_url":
                "https://github.com/Alekesiii/JLVI/releases/download/v0.6.0/JLVI-0.6.0-linux-x86_64.tar.gz",
            "digest": format!("sha256:{SHA_ZIP_060}"),
        }));
    });
    let publiee = lire_reponse_api(&avec_linux).unwrap();
    assert_eq!(publiee.zip.nom, "JLVI-0.6.0-linux-x86_64.tar.gz");
    assert_eq!(publiee.zip.taille, 1234);
    assert_eq!(publiee.zip.empreinte_api, Some(Empreinte::lire(SHA_ZIP_060).unwrap()));
    assert_eq!(publiee.version_lanceur, Version::lire("0.2.0"));
}

/// Sous Linux, l'archive vérifiée n'est pas décompressée par le lanceur : le message donne le fichier.
#[cfg(not(windows))]
#[test]
fn installation_a_la_main_sous_linux() {
    let base = Temporaire::nouveau("linux-main");
    let archive = base.0.join(NOM_999);
    fs::write(&archive, b"archive").unwrap();
    let version = Version::lire("9.9.9").unwrap();
    let erreur = installer(&archive, &base.0.join("neuf"), &version, &ListeProtegee::nouvelle()).unwrap_err();
    assert!(erreur.contains(&archive.display().to_string()), "{erreur}");
    assert!(erreur.contains("tar -xzf"), "{erreur}");
    assert!(!base.0.join("neuf").exists());
}

#[cfg(windows)]
#[test]
fn reponse_reelle_de_l_api_lue() {
    let publiee = lire_reponse_api(API_060).unwrap();
    assert_eq!(publiee.etiquette, "v0.6.0");
    assert_eq!(publiee.version, Version::lire("0.6.0").unwrap());
    assert_eq!(publiee.titre, "JLVI 0.6.0");
    assert_eq!(publiee.page, "https://github.com/Alekesiii/JLVI/releases/tag/v0.6.0");
    assert_eq!(publiee.date, "2026-12-13");
    assert!(publiee.notes.starts_with("# JLVI 0.6.0"), "{}", publiee.notes);
    assert!(publiee.notes.contains("SHA256SUMS.txt"));
    assert!(!publiee.notes.contains('\r'));
    assert_eq!(publiee.zip.nom, "JLVI-0.6.0-windows-x64.zip");
    assert_eq!(publiee.zip.taille, 19_309_207);
    assert_eq!(publiee.zip.adresse, ADRESSE_ZIP_060);
    assert_eq!(publiee.zip.empreinte_api, Some(Empreinte::lire(SHA_ZIP_060).unwrap()));
    assert_eq!(publiee.sommes.nom, "SHA256SUMS.txt");
    assert_eq!(publiee.sommes.taille, 201);
    assert_eq!(
        publiee.sommes.adresse,
        "https://github.com/Alekesiii/JLVI/releases/download/v0.6.0/SHA256SUMS.txt"
    );
    assert_eq!(publiee.version_lanceur, Version::lire("0.2.0"));
}

/// Modifie la réponse figée (JSON) pour un cas de refus.
fn reponse_modifiee(modifier: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut json: serde_json::Value = serde_json::from_str(API_060).unwrap();
    modifier(&mut json);
    json.to_string()
}

#[test]
fn reponses_refusees() {
    let cas: Vec<(&str, String)> = vec![
        ("pas du JSON", "<html>".to_owned()),
        ("brouillon", reponse_modifiee(|j| j["draft"] = true.into())),
        ("préversion", reponse_modifiee(|j| j["prerelease"] = true.into())),
        ("étiquette sans v", reponse_modifiee(|j| j["tag_name"] = "0.6.0".into())),
        (
            "étiquette préversion",
            reponse_modifiee(|j| j["tag_name"] = "v0.7.0-rc.1".into()),
        ),
        (
            "étiquette avec chemin",
            reponse_modifiee(|j| j["tag_name"] = "v0.6.0/../x".into()),
        ),
        (
            "page d'un autre dépôt",
            reponse_modifiee(|j| j["html_url"] = "https://github.com/autre/JLVI/releases/tag/v0.6.0".into()),
        ),
        (
            "fichier d'un autre dépôt",
            reponse_modifiee(|j| {
                j["assets"][0]["browser_download_url"] =
                    "https://example.org/Alekesiii/JLVI/releases/download/v0.6.0/JLVI-0.6.0-windows-x64.zip".into();
            }),
        ),
        (
            "sans zip",
            reponse_modifiee(|j| j["assets"][0]["name"] = "autre.zip".into()),
        ),
        (
            "sans SHA256SUMS.txt",
            reponse_modifiee(|j| j["assets"][2]["name"] = "SUMS.txt".into()),
        ),
        (
            "sans fichiers",
            reponse_modifiee(|j| j["assets"] = serde_json::Value::Null),
        ),
    ];
    for (raison, contenu) in cas {
        assert!(lire_reponse_api(&contenu).is_err(), "{raison} : acceptée");
    }
}

#[test]
fn notes_en_texte_brut() {
    let notes = texte_brut("a\r\nb\u{202e}c\u{0007}<script>alert(1)</script>\u{200b}", 100);
    assert_eq!(notes, "a\nbc<script>alert(1)</script>");
    assert_eq!(texte_brut(&"x".repeat(50), 10).len(), 10);
}

// ----- versions -----------------------------------------------------------------------------------------------------

#[test]
fn comparaison_semver() {
    // Ordre de l'exemple de SemVer 2.0 (par. 11), puis des versions finales.
    let ordre = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0",
        "1.0.1",
        "1.2.0",
        "1.10.0",
        "2.0.0",
    ];
    for paire in ordre.windows(2) {
        let (a, b) = (Version::lire(paire[0]).unwrap(), Version::lire(paire[1]).unwrap());
        assert!(a < b, "{a} < {b}");
        assert!(b > a);
    }
    assert!(Version::lire("0.2.0").unwrap() < Version::lire("0.3.0").unwrap());
    assert!(Version::lire("0.9.0").unwrap() < Version::lire("0.10.0").unwrap());
    assert_eq!(
        Version::lire("v0.6.0")
            .unwrap()
            .cmp(&Version::lire("0.6.0+build.7").unwrap()),
        Ordering::Equal
    );
    for refusee in [
        "", "1", "1.2", "1.2.3.4", "01.2.3", "1.02.3", "1.2.3-", "1.2.3-01", "1.2.3+", "a.b.c", "1.2.3 x", "-1.2.3",
    ] {
        assert_eq!(Version::lire(refusee), None, "{refusee}");
    }
    assert_eq!(Version::lire_souple("0.5"), Version::lire("0.5.0"));
    assert_eq!(Version::lire_souple("v1.2.3"), Version::lire("1.2.3"));
    assert_eq!(Version::lire_souple("0.x"), None);
    assert!(Version::lire("0.7.0-rc.1").unwrap().est_preversion());
}

#[test]
fn version_de_la_couche_lue_dans_build_txt() {
    assert_eq!(version_de_couche("JLVI 0.6.0 - Windows x64"), Version::lire("0.6.0"));
    assert_eq!(version_de_couche("JLVI 0.5 (vodka 0.6.3)"), Version::lire("0.5.0"));
    assert_eq!(version_de_couche("jlvi v0.5.3, 2026-12-13"), Version::lire("0.5.3"));
    for autre in ["vodka v0.5.5", "MiniXS v2.2.0", "JLVI", "JLVI inconnue", ""] {
        assert_eq!(version_de_couche(autre), None, "{autre}");
    }
}

// ----- adresses -----------------------------------------------------------------------------------------------------

#[test]
fn liste_des_adresses_permises() {
    let permise =
        |adresse: &str, usage: Usage| Adresse::lire(adresse).is_some_and(|lue| adresse_autorisee(&lue, usage));
    assert!(permise(ADRESSE_API, Usage::Api));
    assert!(permise(ADRESSE_ZIP_060, Usage::Fichier));
    assert!(permise(
        "https://github.com/Alekesiii/JLVI/releases/download/v0.6.0/SHA256SUMS.txt",
        Usage::Fichier
    ));
    assert!(permise(ADRESSE_STOCKAGE, Usage::Fichier));
    assert!(permise(
        "https://objects.githubusercontent.com/github-production-release-asset/1/2?x=1",
        Usage::Fichier
    ));
    for (refusee, usage) in [
        ("http://api.github.com/repos/Alekesiii/JLVI/releases/latest", Usage::Api),
        ("https://api.github.com/repos/Alekesiii/JLVI/releases", Usage::Api),
        (
            "https://api.github.com/repos/Alekesiii/JLVI/releases/latest?x=1",
            Usage::Api,
        ),
        ("https://api.github.com/repos/autre/JLVI/releases/latest", Usage::Api),
        (
            "https://api.github.com:8443/repos/Alekesiii/JLVI/releases/latest",
            Usage::Api,
        ),
        (
            // Identifiants avant l'hôte (écrits en deux morceaux : ce n'est pas une adresse de courriel).
            concat!("https://x", "@", "api.github.com/repos/Alekesiii/JLVI/releases/latest"),
            Usage::Api,
        ),
        (
            "https://API.GITHUB.COM/repos/Alekesiii/JLVI/releases/latest",
            Usage::Api,
        ),
        (
            "https://api.github.com.example.org/repos/Alekesiii/JLVI/releases/latest",
            Usage::Api,
        ),
        (
            "https://api.github.com/repos/Alekesiii/JLVI/releases/latest#x",
            Usage::Api,
        ),
        (ADRESSE_ZIP_060, Usage::Api),
        (ADRESSE_API, Usage::Fichier),
        (
            "https://github.com/autre/JLVI/releases/download/v0.6.0/JLVI-0.6.0-windows-x64.zip",
            Usage::Fichier,
        ),
        (
            "https://github.com/Alekesiii/JLVI/releases/download/v0.6.0/../../x.zip",
            Usage::Fichier,
        ),
        (
            "https://github.com/Alekesiii/JLVI/releases/download/v0.6.0/a/b.zip",
            Usage::Fichier,
        ),
        (
            "https://github.com/Alekesiii/JLVI/releases/download/main/x.zip",
            Usage::Fichier,
        ),
        (
            "https://github.com/Alekesiii/JLVI/releases/download/v0.6.0/x.zip?y=1",
            Usage::Fichier,
        ),
        (
            "https://github.com/Alekesiii/JLVI/archive/refs/heads/main.zip",
            Usage::Fichier,
        ),
        ("https://release-assets.githubusercontent.com/autre/1", Usage::Fichier),
        (
            "https://release-assets.githubusercontent.com/github-production-release-asset/",
            Usage::Fichier,
        ),
        (
            "https://raw.githubusercontent.com/github-production-release-asset/1",
            Usage::Fichier,
        ),
        ("https://example.org/github-production-release-asset/1", Usage::Fichier),
        ("https://github.com\\@example.org/x", Usage::Fichier),
        ("https://github.com /Alekesiii", Usage::Fichier),
        ("file:///C:/Windows/System32/calc.exe", Usage::Fichier),
        ("javascript:alert(1)", Usage::Fichier),
        ("", Usage::Api),
    ] {
        assert!(!permise(refusee, usage), "{refusee} permise pour {usage:?}");
    }
}

#[test]
fn une_adresse_refusee_n_est_jamais_demandee() {
    // Redirection vers un hôte hors de la liste : refusée avant toute requête vers lui.
    let mut faux =
        Faux::default().redirection(ADRESSE_ZIP_060, "https://example.org/github-production-release-asset/1");
    let mut sortie = Vec::new();
    let erreur = obtenir(
        &mut faux,
        ADRESSE_ZIP_060,
        Usage::Fichier,
        1000,
        &mut sortie,
        &mut |_, _| true,
    )
    .unwrap_err();
    assert_eq!(
        erreur,
        texte_avec(
            "maj.erreur.adresse_refusee",
            &[("adresse", "https://example.org/github-production-release-asset/1")]
        )
    );
    assert_eq!(faux.demandees, [ADRESSE_ZIP_060]);
    // Redirection en HTTP clair : refusée aussi.
    let mut faux = Faux::default().redirection(
        ADRESSE_ZIP_060,
        "http://release-assets.githubusercontent.com/github-production-release-asset/1",
    );
    assert!(
        obtenir(
            &mut faux,
            ADRESSE_ZIP_060,
            Usage::Fichier,
            1000,
            &mut sortie,
            &mut |_, _| true
        )
        .is_err()
    );
    assert_eq!(faux.demandees.len(), 1);
    // L'API ne peut pas rediriger vers un fichier, ni ailleurs.
    let mut faux = Faux::default().redirection(ADRESSE_API, ADRESSE_ZIP_060);
    assert!(obtenir(&mut faux, ADRESSE_API, Usage::Api, 1000, &mut sortie, &mut |_, _| true).is_err());
    assert_eq!(faux.demandees, [ADRESSE_API]);
    // Une adresse de départ hors de la liste n'est pas demandée du tout.
    let mut faux = Faux::default();
    assert!(
        obtenir(
            &mut faux,
            "https://example.org/",
            Usage::Fichier,
            1000,
            &mut sortie,
            &mut |_, _| true
        )
        .is_err()
    );
    assert!(faux.demandees.is_empty());
}

#[test]
fn redirections_permises_et_bornees() {
    let mut faux = Faux::default()
        .redirection(ADRESSE_ZIP_060, ADRESSE_STOCKAGE)
        .corps(ADRESSE_STOCKAGE, b"contenu");
    let mut sortie = Vec::new();
    let recu = obtenir(
        &mut faux,
        ADRESSE_ZIP_060,
        Usage::Fichier,
        1000,
        &mut sortie,
        &mut |_, _| true,
    )
    .unwrap();
    assert_eq!((recu, sortie.as_slice()), (7, b"contenu".as_slice()));
    assert_eq!(faux.demandees, [ADRESSE_ZIP_060, ADRESSE_STOCKAGE]);
    // Une boucle de redirections s'arrête après REDIRECTIONS_MAX.
    let mut faux = Faux::default()
        .redirection(ADRESSE_ZIP_060, ADRESSE_STOCKAGE)
        .redirection(ADRESSE_STOCKAGE, ADRESSE_ZIP_060);
    let erreur = obtenir(
        &mut faux,
        ADRESSE_ZIP_060,
        Usage::Fichier,
        1000,
        &mut sortie,
        &mut |_, _| true,
    )
    .unwrap_err();
    assert_eq!(
        erreur,
        texte_avec("maj.erreur.redirections", &[("nombre", &REDIRECTIONS_MAX.to_string())])
    );
    assert_eq!(faux.demandees.len(), REDIRECTIONS_MAX + 1);
}

// ----- recherche et réglage -----------------------------------------------------------------------------------------

#[test]
fn reglage_coupe_aucune_requete() {
    let racine = Temporaire::nouveau("reglage");
    // Sans fichier : allumé.
    assert!(lire_reglage(&racine.0));
    ecrire_reglage(&racine.0, false).unwrap();
    assert!(!lire_reglage(&racine.0));
    // Coupé, au démarrage : le transport n'est jamais appelé.
    assert_eq!(rechercher(&mut Interdit, &racine.0, true), Ok(Recherche::Coupee));
    // Coupé, mais clic sur « Rechercher des mises à jour » : une requête, vers l'API seulement.
    let mut faux = Faux::default().corps(ADRESSE_API, API_060.as_bytes());
    let Ok(Recherche::Trouvee(publiee)) = rechercher(&mut faux, &racine.0, false) else {
        panic!("recherche manuelle refusée");
    };
    assert_eq!(publiee.etiquette, "v0.6.0");
    assert_eq!(faux.demandees, [ADRESSE_API]);
    // Rallumé : recherche au démarrage.
    ecrire_reglage(&racine.0, true).unwrap();
    assert!(lire_reglage(&racine.0));
    let mut faux = Faux::default().corps(ADRESSE_API, API_060.as_bytes());
    assert!(matches!(
        rechercher(&mut faux, &racine.0, true),
        Ok(Recherche::Trouvee(_))
    ));
    assert_eq!(faux.demandees, [ADRESSE_API]);
    // Fichier mal formé : coupé (dans le doute, aucune requête).
    let fichier = dossier_mises_a_jour(&racine.0).join(FICHIER_REGLAGE);
    for contenu in ["", "{", "{\"verifier_au_demarrage\": \"oui\"}", "[]"] {
        fs::write(&fichier, contenu).unwrap();
        assert!(!lire_reglage(&racine.0), "{contenu}");
        assert_eq!(rechercher(&mut Interdit, &racine.0, true), Ok(Recherche::Coupee));
    }
}

#[test]
fn reponse_trop_grande_ou_illisible_refusee() {
    let racine = Temporaire::nouveau("illisible");
    let mut faux = Faux::default().corps(ADRESSE_API, &[0xFF, 0xFE, 0x00]);
    assert!(rechercher(&mut faux, &racine.0, false).is_err());
    let enorme = vec![b' '; (TAILLE_MAX_API + 1) as usize];
    let mut faux = Faux::default().corps(ADRESSE_API, &enorme);
    assert!(rechercher(&mut faux, &racine.0, false).is_err());
}

// ----- téléchargement -----------------------------------------------------------------------------------------------

/// Version publiée inventée (`v9.9.9`) avec ce zip, et le faux transport qui la sert.
fn publication(zip: &[u8], sommes: &str, empreinte_api: Option<Empreinte>) -> (VersionPubliee, Faux) {
    let version = Version::lire("9.9.9").unwrap();
    let nom_zip = VersionPubliee::nom_du_zip(&version);
    let adresse_zip = adresse_de_fichier("v9.9.9", &nom_zip).unwrap();
    let adresse_sommes = adresse_de_fichier("v9.9.9", NOM_SOMMES).unwrap();
    let publiee = VersionPubliee {
        etiquette: "v9.9.9".to_owned(),
        version,
        titre: "JLVI 9.9.9".to_owned(),
        notes: String::new(),
        page: "https://github.com/Alekesiii/JLVI/releases/tag/v9.9.9".to_owned(),
        date: "2026-12-14".to_owned(),
        zip: FichierPublie {
            nom: nom_zip,
            taille: zip.len() as u64,
            adresse: adresse_zip.clone(),
            empreinte_api,
        },
        sommes: FichierPublie {
            nom: NOM_SOMMES.to_owned(),
            taille: sommes.len() as u64,
            adresse: adresse_sommes.clone(),
            empreinte_api: Some(Empreinte::des_octets(sommes.as_bytes())),
        },
        version_lanceur: Version::lire("9.0.0"),
    };
    let faux = Faux::default()
        .redirection(&adresse_zip, ADRESSE_STOCKAGE)
        .corps(ADRESSE_STOCKAGE, zip)
        .corps(&adresse_sommes, sommes.as_bytes());
    (publiee, faux)
}

fn contenu_du_dossier(dossier: &Path) -> Vec<String> {
    let mut noms: Vec<String> = fs::read_dir(dossier)
        .map(|entrees| {
            entrees
                .map(|entree| entree.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    noms.sort();
    noms
}

#[test]
fn telechargement_verifie() {
    let racine = Temporaire::nouveau("telechargement");
    let zip = zip_de(&[("a.txt", b"bonjour", 8)]);
    let empreinte = Empreinte::des_octets(&zip);
    let sommes = format!("{}  {NOM_999}\n", empreinte.complete());
    let (publiee, mut faux) = publication(&zip, &sommes, Some(empreinte));
    let mut etapes = Vec::new();
    let telecharge = telecharger(
        &mut faux,
        &publiee,
        &racine.0,
        &AtomicBool::new(false),
        &mut |fichier, fait, total| etapes.push((fichier.to_owned(), fait, total)),
    )
    .unwrap();
    assert_eq!(telecharge.empreinte, empreinte);
    assert_eq!(telecharge.dossier, racine.0.join("mises-a-jour").join("9.9.9"));
    assert_eq!(fs::read(&telecharge.zip).unwrap(), zip);
    assert_eq!(
        contenu_du_dossier(&telecharge.dossier),
        [NOM_999, "SHA256SUMS.txt"]
    );
    assert_eq!(
        etapes.last().unwrap(),
        &(publiee.zip.nom.clone(), zip.len() as u64, zip.len() as u64)
    );
    // Déjà téléchargé et conforme : gardé, le zip n'est pas redemandé.
    let demandes_avant = faux.demandees.len();
    telecharger(
        &mut faux,
        &publiee,
        &racine.0,
        &AtomicBool::new(false),
        &mut |_, _, _| {},
    )
    .unwrap();
    assert_eq!(faux.demandees.len(), demandes_avant + 1, "{:?}", faux.demandees);
}

#[test]
fn empreinte_fausse_refusee_et_fichier_supprime() {
    let zip = zip_de(&[("a.txt", b"bonjour", 8)]);
    let bonne = Empreinte::des_octets(&zip);
    let fausse = Empreinte::des_octets(b"autre chose");
    let ligne = |empreinte: &Empreinte| format!("{}  {NOM_999}\n", empreinte.complete());
    let differente = texte_avec(
        "maj.erreur.empreinte",
        &[
            ("fichier", NOM_999),
            ("sha", &bonne.abregee()),
            ("sha_attendu", &fausse.abregee()),
        ],
    );
    let sans_ligne = texte_avec(
        "maj.erreur.sommes_sans_ligne",
        &[("fichier", NOM_999)],
    );
    for (cas, sommes, api, attendu) in [
        ("SHA256SUMS.txt faux", ligne(&fausse), Some(bonne), &differente),
        ("empreinte de l'API fausse", ligne(&bonne), Some(fausse), &differente),
        ("SHA256SUMS.txt faux, API muette", ligne(&fausse), None, &differente),
        (
            "sans ligne pour le zip",
            format!("{}  autre.zip\n", bonne.complete()),
            None,
            &sans_ligne,
        ),
    ] {
        let racine = Temporaire::nouveau("empreinte");
        let (publiee, mut faux) = publication(&zip, &sommes, api);
        let erreur = telecharger(
            &mut faux,
            &publiee,
            &racine.0,
            &AtomicBool::new(false),
            &mut |_, _, _| {},
        )
        .unwrap_err();
        assert_eq!(&erreur, attendu, "{cas}");
        let dossier = racine.0.join("mises-a-jour").join("9.9.9");
        assert_eq!(contenu_du_dossier(&dossier), ["SHA256SUMS.txt"], "{cas} : zip resté");
    }
}

#[test]
fn taille_differente_ou_annulation_refusees() {
    let zip = zip_de(&[("a.txt", b"bonjour", 8)]);
    let empreinte = Empreinte::des_octets(&zip);
    let sommes = format!("{}  {NOM_999}\n", empreinte.complete());
    // L'API annonce une autre taille.
    let racine = Temporaire::nouveau("taille");
    let (mut publiee, mut faux) = publication(&zip, &sommes, None);
    publiee.zip.taille += 1;
    assert!(
        telecharger(
            &mut faux,
            &publiee,
            &racine.0,
            &AtomicBool::new(false),
            &mut |_, _, _| {}
        )
        .is_err()
    );
    assert_eq!(
        contenu_du_dossier(&racine.0.join("mises-a-jour").join("9.9.9")),
        ["SHA256SUMS.txt"]
    );
    // Annulé pendant le téléchargement.
    let racine = Temporaire::nouveau("annule");
    let (publiee, mut faux) = publication(&zip, &sommes, None);
    let annuler = AtomicBool::new(false);
    let erreur = telecharger(&mut faux, &publiee, &racine.0, &annuler, &mut |fichier, _, _| {
        if fichier == NOM_999 {
            annuler.store(true, OrdreAtomique::Relaxed);
        }
    })
    .unwrap_err();
    assert_eq!(erreur, texte("maj.telechargement.annule"));
    assert_eq!(
        contenu_du_dossier(&racine.0.join("mises-a-jour").join("9.9.9")),
        ["SHA256SUMS.txt"]
    );
    // Trop grand pour la limite : refusé avant toute requête du zip.
    let racine = Temporaire::nouveau("limite");
    let (mut publiee, mut faux) = publication(&zip, &sommes, None);
    publiee.zip.taille = TAILLE_MAX_ZIP + 1;
    assert!(
        telecharger(
            &mut faux,
            &publiee,
            &racine.0,
            &AtomicBool::new(false),
            &mut |_, _, _| {}
        )
        .is_err()
    );
    assert!(
        !faux.demandees.iter().any(|adresse| adresse.ends_with(NOM_999)),
        "{:?}",
        faux.demandees
    );
}

// ----- zip ----------------------------------------------------------------------------------------------------------

/// Zip fabriqué ici : (nom, contenu, méthode 0 ou 8).
fn zip_de(entrees: &[(&str, &[u8], u16)]) -> Vec<u8> {
    zip_avec(entrees, |_, _| {})
}

/// Comme [`zip_de`], avec une retouche de chaque en-tête central (`retoucher(rang, en-tête)`) pour les cas refusés.
fn zip_avec(entrees: &[(&str, &[u8], u16)], retoucher: impl Fn(usize, &mut Vec<u8>)) -> Vec<u8> {
    let mut zip = Vec::new();
    let mut central = Vec::new();
    for (rang, (nom, contenu, methode)) in entrees.iter().enumerate() {
        let donnees = if *methode == 8 {
            miniz_oxide::deflate::compress_to_vec(contenu, 6)
        } else {
            contenu.to_vec()
        };
        let crc = crc32(contenu);
        let position = zip.len() as u32;
        let mut local = Vec::new();
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes());
        local.extend_from_slice(&0x0800u16.to_le_bytes());
        local.extend_from_slice(&methode.to_le_bytes());
        local.extend_from_slice(&[0, 0, 0x21, 0]);
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&(donnees.len() as u32).to_le_bytes());
        local.extend_from_slice(&(contenu.len() as u32).to_le_bytes());
        local.extend_from_slice(&(nom.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(nom.as_bytes());
        zip.extend_from_slice(&local);
        zip.extend_from_slice(&donnees);
        let mut entete = Vec::new();
        entete.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        entete.extend_from_slice(&20u16.to_le_bytes());
        entete.extend_from_slice(&20u16.to_le_bytes());
        entete.extend_from_slice(&0x0800u16.to_le_bytes());
        entete.extend_from_slice(&methode.to_le_bytes());
        entete.extend_from_slice(&[0, 0, 0x21, 0]);
        entete.extend_from_slice(&crc.to_le_bytes());
        entete.extend_from_slice(&(donnees.len() as u32).to_le_bytes());
        entete.extend_from_slice(&(contenu.len() as u32).to_le_bytes());
        entete.extend_from_slice(&(nom.len() as u16).to_le_bytes());
        entete.extend_from_slice(&[0; 4]);
        entete.extend_from_slice(&[0; 2]);
        entete.extend_from_slice(&[0; 2]);
        entete.extend_from_slice(&[0; 4]);
        entete.extend_from_slice(&position.to_le_bytes());
        entete.extend_from_slice(nom.as_bytes());
        retoucher(rang, &mut entete);
        central.extend_from_slice(&entete);
    }
    let debut = zip.len() as u32;
    zip.extend_from_slice(&central);
    zip.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    zip.extend_from_slice(&[0; 4]);
    zip.extend_from_slice(&(entrees.len() as u16).to_le_bytes());
    zip.extend_from_slice(&(entrees.len() as u16).to_le_bytes());
    zip.extend_from_slice(&(central.len() as u32).to_le_bytes());
    zip.extend_from_slice(&debut.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip
}

#[test]
fn zip_simple_decompresse() {
    let gros: Vec<u8> = (0..300_000u32).map(|n| (n % 251) as u8).collect();
    let zip = zip_de(&[
        ("jlvi.exe", &gros, 8),
        ("launcher/", b"", 0),
        ("launcher/version.txt", b"JLVI 9.9.9\r\n", 0),
        ("shader-replace/a.dxil", b"", 8),
        ("README.md", "é à ü".as_bytes(), 8),
    ]);
    let dossier = Temporaire::nouveau("zip");
    assert_eq!(extraire(Cursor::new(&zip), &dossier.0), Ok(4));
    assert_eq!(fs::read(dossier.0.join("jlvi.exe")).unwrap(), gros);
    assert_eq!(
        fs::read(dossier.0.join(r"launcher\version.txt")).unwrap(),
        b"JLVI 9.9.9\r\n"
    );
    assert_eq!(fs::read(dossier.0.join(r"shader-replace\a.dxil")).unwrap(), b"");
    assert_eq!(fs::read_to_string(dossier.0.join("README.md")).unwrap(), "é à ü");
}

#[test]
fn zip_dangereux_refuse() {
    for nom in [
        "../x.txt",
        "a/../../x.txt",
        "/x.txt",
        "a\\b.txt",
        "C:x.txt",
        "a/./b.txt",
        "a//b.txt",
        "fichier.txt:flux",
        "CON",
        "dossier/nul.txt",
        "com1.log",
        "fin.",
        "fin ",
        "a\u{7}b",
        "a?b",
    ] {
        let zip = zip_de(&[(nom, b"x", 0)]);
        let dossier = Temporaire::nouveau("zip-nom");
        assert_eq!(
            extraire(Cursor::new(&zip), &dossier.0),
            Err(ErreurZip::Nom(nom.to_owned())),
            "{nom}"
        );
        assert!(contenu_du_dossier(&dossier.0).is_empty(), "{nom} : écrit quand même");
    }
    let cas: Vec<(&str, Vec<u8>, ErreurZip)> = vec![
        (
            "doublon par la casse",
            zip_de(&[("a.txt", b"1", 0), ("A.TXT", b"2", 0)]),
            ErreurZip::Doublon("A.TXT".to_owned()),
        ),
        (
            "fichier qui est aussi un dossier",
            zip_de(&[("a", b"1", 0), ("a/b.txt", b"2", 0)]),
            ErreurZip::Doublon("a/b.txt".to_owned()),
        ),
        (
            "CRC faux",
            zip_avec(&[("a.txt", b"abc", 8)], |_, entete| entete[16] ^= 1),
            ErreurZip::Altere("a.txt".to_owned()),
        ),
        (
            "taille annoncée fausse",
            zip_avec(&[("a.txt", b"abc", 8)], |_, entete| entete[24] = 2),
            ErreurZip::Altere("a.txt".to_owned()),
        ),
        (
            "chiffré",
            zip_avec(&[("a.txt", b"abc", 0)], |_, entete| entete[8] |= 1),
            ErreurZip::Chiffre("a.txt".to_owned()),
        ),
        (
            "méthode inconnue",
            zip_avec(&[("a.txt", b"abc", 0)], |_, entete| entete[10] = 12),
            ErreurZip::Methode("a.txt".to_owned()),
        ),
        (
            "zip64",
            zip_avec(&[("a.txt", b"abc", 0)], |_, entete| {
                entete[24..28].copy_from_slice(&[0xFF; 4])
            }),
            ErreurZip::Format,
        ),
        (
            "pas un zip",
            b"ceci n'est pas un zip, mais un texte assez long".to_vec(),
            ErreurZip::Format,
        ),
        ("vide", Vec::new(), ErreurZip::Format),
    ];
    for (raison, zip, attendu) in cas {
        let dossier = Temporaire::nouveau("zip-refus");
        assert_eq!(extraire(Cursor::new(&zip), &dossier.0), Err(attendu), "{raison}");
    }
    // Tronqué : la fin du répertoire central manque.
    let zip = zip_de(&[("a.txt", b"abc", 8)]);
    let dossier = Temporaire::nouveau("zip-tronque");
    assert_eq!(
        extraire(Cursor::new(&zip[..zip.len() - 5]), &dossier.0),
        Err(ErreurZip::Format)
    );
    // Données deflate abîmées.
    let mut zip = zip_de(&[("a.txt", &[7u8; 5000], 8)]);
    zip[31 + 5] ^= 0xFF;
    let dossier = Temporaire::nouveau("zip-deflate");
    assert!(extraire(Cursor::new(&zip), &dossier.0).is_err());
}

// ----- installation -------------------------------------------------------------------------------------------------

/// Zip d'une version factice : la couche, le lanceur et sa liste d'empreintes.
fn zip_de_version(lanceur: &[u8], liste_lanceur: &[u8]) -> Vec<u8> {
    let liste = format!(
        "{}  jlvi-lanceur.exe\n",
        Empreinte::des_octets(liste_lanceur).complete()
    );
    zip_de(&[
        ("BUILD.txt", b"JLVI 9.9.9 - Windows x64\r\n", 8),
        ("jlvi.exe", b"MZ fausse couche", 8),
        ("launcher/jlvi-lanceur.exe", lanceur, 8),
        ("launcher/empreintes-sha256.txt", liste.as_bytes(), 0),
    ])
}

#[cfg(windows)]
#[test]
fn installation_dans_un_dossier_neuf() {
    let base = Temporaire::nouveau("installation");
    let zip = base.0.join("version.zip");
    fs::write(&zip, zip_de_version(b"MZ lanceur", b"MZ lanceur")).unwrap();
    let ancienne = base.0.join("JLVI-0.6.0");
    fs::create_dir_all(ancienne.join("launcher")).unwrap();
    fs::write(ancienne.join("jlvi.exe"), b"ancienne").unwrap();
    let version = Version::lire("9.9.9").unwrap();
    let racine = base.0.join("racine");
    let destination = destination_proposee(Some(&ancienne), &racine, &version);
    assert_eq!(destination, base.0.join("JLVI-9.9.9"));
    let mut proteges = ListeProtegee::nouvelle();
    proteges.ajouter(GenreProtege::Paquet, &ancienne);
    let installe = installer(&zip, &destination, &version, &proteges).unwrap();
    assert_eq!(installe.fichiers, 4);
    assert_eq!(fs::read(destination.join("jlvi.exe")).unwrap(), b"MZ fausse couche");
    assert_eq!(
        fs::read(ancienne.join("jlvi.exe")).unwrap(),
        b"ancienne",
        "ancienne version touchée"
    );
    assert!(!partiel_de(&destination).exists());
    assert_eq!(
        verifier_nouveau_lanceur(&destination),
        Ok(destination.join(r"launcher\jlvi-lanceur.exe"))
    );
    // Jamais par-dessus : le dossier existe maintenant ; la destination proposée suivante prend un autre nom.
    assert_eq!(
        installer(&zip, &destination, &version, &proteges),
        Err(texte_avec(
            "maj.erreur.destination_existe",
            &[("dossier", &destination.display().to_string())]
        ))
    );
    assert_eq!(
        destination_proposee(Some(&ancienne), &racine, &version),
        base.0.join("JLVI-9.9.9-2")
    );
    // Sans installation connue : sous la racine.
    assert_eq!(
        destination_proposee(None, &racine, &version),
        racine.join("versions").join("JLVI-9.9.9")
    );
}

#[cfg(windows)]
#[test]
fn installation_refusee_dans_un_dossier_protege() {
    let base = Temporaire::nouveau("protege");
    let zip = base.0.join("version.zip");
    fs::write(&zip, zip_de_version(b"MZ", b"MZ")).unwrap();
    let jeu = base.0.join("jeu");
    let sauvegardes = base.0.join("sauvegardes");
    let paquet = base.0.join("paquet");
    for dossier in [&jeu, &sauvegardes, &paquet] {
        fs::create_dir_all(dossier).unwrap();
    }
    let mut proteges = ListeProtegee::nouvelle();
    proteges
        .ajouter(GenreProtege::Jeu, &jeu)
        .ajouter(GenreProtege::Sauvegardes, &sauvegardes)
        .ajouter(GenreProtege::Paquet, &paquet);
    let version = Version::lire("9.9.9").unwrap();
    for destination in [
        jeu.join("JLVI-9.9.9"),
        sauvegardes.join("JLVI-9.9.9"),
        paquet.join("JLVI-9.9.9"),
        jeu.clone(),
        base.0.clone(),
    ] {
        assert!(
            installer(&zip, &destination, &version, &proteges).is_err(),
            "{}",
            destination.display()
        );
    }
    assert_eq!(contenu_du_dossier(&jeu), Vec::<String>::new());
    assert_eq!(contenu_du_dossier(&paquet), Vec::<String>::new());
    // Un chemin réseau est refusé sur son texte.
    assert!(installer(&zip, Path::new(r"\\serveur\partage\JLVI-9.9.9"), &version, &proteges).is_err());
}

#[cfg(windows)]
#[test]
fn installation_ratee_ne_laisse_rien() {
    let base = Temporaire::nouveau("ratee");
    let zip = base.0.join("version.zip");
    fs::write(&zip, zip_de(&[("a.txt", b"1", 0), ("../b.txt", b"2", 0)])).unwrap();
    let destination = base.0.join("JLVI-9.9.9");
    let version = Version::lire("9.9.9").unwrap();
    assert!(installer(&zip, &destination, &version, &ListeProtegee::nouvelle()).is_err());
    assert_eq!(contenu_du_dossier(&base.0), ["version.zip"]);
}

#[cfg(windows)]
#[test]
fn lanceur_modifie_jamais_ouvert() {
    let base = Temporaire::nouveau("lanceur");
    let zip = base.0.join("version.zip");
    // La liste annonce l'empreinte d'un autre contenu que celui du lanceur.
    fs::write(&zip, zip_de_version(b"MZ lanceur change", b"MZ lanceur")).unwrap();
    let destination = base.0.join("JLVI-9.9.9");
    let version = Version::lire("9.9.9").unwrap();
    installer(&zip, &destination, &version, &ListeProtegee::nouvelle()).unwrap();
    assert!(verifier_nouveau_lanceur(&destination).is_err());
    // Sans lanceur du tout.
    let sans = base.0.join("sans-lanceur");
    fs::create_dir_all(&sans).unwrap();
    assert_eq!(verifier_nouveau_lanceur(&sans), Err(texte("maj.lanceur.absent")));
}

#[test]
fn installation_actuelle_trouvee() {
    let base = Temporaire::nouveau("actuelle");
    let jlvi = base.0.join("JLVI-0.6.0");
    fs::create_dir_all(jlvi.join("launcher")).unwrap();
    fs::write(jlvi.join("jlvi.exe"), b"MZ").unwrap();
    let exe = jlvi.join("launcher").join("jlvi-lanceur.exe");
    assert_eq!(installation_actuelle(Some(&exe), &[]), Some(jlvi.clone()));
    // Un exe hors d'un dossier launcher (construction de développement) : rien, sans profil JLVI.
    assert_eq!(installation_actuelle(Some(&base.0.join("jlvi-lanceur.exe")), &[]), None);
    assert_eq!(installation_actuelle(None, &[]), None);
}

/// Essai sur un vrai zip de version, désigné par `JLVI_ZIP_REEL` (jamais téléchargé par le test) : décompression
/// complète dans un dossier temporaire et vérification du lanceur. Lancé à la main : `cargo test -- --ignored`.
#[cfg(windows)]
#[test]
#[ignore = "demande un vrai zip de version (JLVI_ZIP_REEL)"]
fn vrai_zip_de_version() {
    let Some(zip) = std::env::var_os("JLVI_ZIP_REEL").map(PathBuf::from) else {
        eprintln!("[saut] vrai zip : JLVI_ZIP_REEL absent");
        return;
    };
    // Avec SHA256SUMS.txt à côté, et si c'est le zip 0.6.0 : la vérification complète, contre la liste et contre
    // l'empreinte de la réponse figée de l'API.
    let sommes = zip.with_file_name(NOM_SOMMES);
    if zip.file_name().is_some_and(|nom| nom == "JLVI-0.6.0-windows-x64.zip") && sommes.is_file() {
        let publiee = lire_reponse_api(API_060).unwrap();
        let empreinte = verifier_zip(&zip, &fs::read_to_string(&sommes).unwrap(), &publiee.zip).unwrap();
        assert_eq!(empreinte.complete(), SHA_ZIP_060);
        eprintln!(
            "vrai zip : empreinte vérifiée contre SHA256SUMS.txt et l'API ({})",
            empreinte.abregee()
        );
    }
    let base = Temporaire::nouveau("reel");
    let destination = base.0.join("JLVI-reel");
    let version = Version::lire("0.6.0").unwrap();
    let installe = installer(&zip, &destination, &version, &ListeProtegee::avec_autres_lanceurs()).unwrap();
    eprintln!("vrai zip : {} fichiers décompressés", installe.fichiers);
    assert!(destination.join("jlvi.exe").is_file());
    verifier_nouveau_lanceur(&destination).unwrap();
}

/// Essai réel de la recherche, en lecture seule : une requête GET à l'API des versions de GitHub par le vrai
/// transport, sans rien télécharger ni installer. Lancé à la main avec `JLVI_ESSAI_RESEAU=1` et `-- --ignored`.
#[test]
#[ignore = "fait une vraie requête à GitHub (JLVI_ESSAI_RESEAU=1)"]
fn vraie_recherche_sur_github() {
    if std::env::var_os("JLVI_ESSAI_RESEAU").is_none() {
        eprintln!("[saut] vraie recherche : JLVI_ESSAI_RESEAU absent");
        return;
    }
    let racine = Temporaire::nouveau("reseau");
    let Recherche::Trouvee(publiee) = rechercher(&mut transport_reel(), &racine.0, false).unwrap() else {
        panic!("recherche manuelle coupée");
    };
    eprintln!(
        "vraie recherche : {} ({}), zip {} octets, digest {}, lanceur {:?}",
        publiee.etiquette,
        publiee.titre,
        publiee.zip.taille,
        publiee
            .zip
            .empreinte_api
            .as_ref()
            .map(Empreinte::abregee)
            .unwrap_or_default(),
        publiee.version_lanceur.as_ref().map(Version::texte)
    );
    assert!(publiee.version >= Version::lire("0.6.0").unwrap());
    // Rien n'a été écrit : ni réglage, ni téléchargement.
    assert!(contenu_du_dossier(&racine.0).is_empty());
}
