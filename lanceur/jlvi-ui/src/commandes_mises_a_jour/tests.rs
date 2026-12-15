//! Tests des commandes des mises à jour, dans l'installation temporaire de `jlvi-cli` (`jlvi-cli\tests\commun`) :
//! aucune requête (faux transport), aucun vrai téléchargement, aucune vraie installation.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;

use super::*;
use crate::commun_essais as commun;
use crate::mises_a_jour::{ADRESSE_API, Adresse, Reponse};
use jlvi_core::config::Config;
use jlvi_core::empreintes::{CacheEmpreintes, Empreinte};
use jlvi_core::gardes::{self, EtatPc};
use jlvi_core::textes::existe;

use commun::{Installation, PROFIL, ReglagesProfil};

const SOURCE_TS: &str = include_str!("../../../ui/src/pages/mises-a-jour.ts");
const FR_JSON: &str = include_str!("../../../jlvi-core/textes/fr.json");
const API_060: &str = include_str!("../mises_a_jour/api-v0.6.0.json");

fn relever_sans_processus(profil: &Profil, config: &Config, empreintes: &mut CacheEmpreintes) -> EtatPc {
    let mut etat = gardes::relever(profil, config, empreintes);
    etat.processus = Some(Vec::new());
    etat
}

fn contexte(installation: &Installation) -> Contexte {
    Contexte {
        config: Some(installation.config.clone()),
        relever: relever_sans_processus,
        verrou_partie: installation.verrou.clone(),
    }
}

/// Faux transport : rend la réponse figée de l'API pour son adresse, et compte les requêtes.
#[derive(Default)]
struct FausseApi {
    requetes: usize,
}

impl Transport for FausseApi {
    fn obtenir(
        &mut self,
        adresse: &Adresse,
        _limite: u64,
        sortie: &mut dyn Write,
        _suivi: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Reponse, String> {
        self.requetes += 1;
        assert_eq!(adresse.texte(), ADRESSE_API);
        sortie.write_all(API_060.as_bytes()).unwrap();
        Ok(Reponse::Corps {
            taille: API_060.len() as u64,
        })
    }
}

/// Chaînes entre guillemets droits d'un fichier TypeScript.
fn chaines(source: &str) -> Vec<String> {
    let mut chaines = Vec::new();
    let mut reste = source;
    while let Some(debut) = reste.find('"') {
        reste = &reste[debut + 1..];
        let Some(fin) = reste.find(['"', '\n']) else {
            break;
        };
        if reste[fin..].starts_with('"') {
            chaines.push(reste[..fin].to_owned());
        }
        reste = &reste[fin + 1..];
    }
    chaines
}

fn forme_de_cle(chaine: &str) -> bool {
    let segments: Vec<&str> = chaine.split('.').collect();
    segments.len() >= 2
        && segments.iter().all(|segment| {
            let mut c = segment.chars();
            matches!(c.next(), Some('a'..='z')) && c.all(|x| matches!(x, 'a'..='z' | '0'..='9' | '_'))
        })
}

#[test]
fn cles_de_la_section_declarees_et_toutes_citees() {
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    let familles: BTreeSet<&str> = fr
        .as_object()
        .unwrap()
        .keys()
        .filter_map(|cle| cle.split('.').next())
        .collect();
    let mut citees = BTreeSet::new();
    for chaine in chaines(SOURCE_TS) {
        let famille = chaine.split('.').next().unwrap_or_default();
        if forme_de_cle(&chaine) && familles.contains(famille) {
            assert!(
                CLES_MISES_A_JOUR.contains(&chaine.as_str()),
                "mises-a-jour.ts cite la clé {chaine}, absente de CLES_MISES_A_JOUR"
            );
            citees.insert(chaine);
        }
    }
    for cle in CLES_MISES_A_JOUR {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
        assert!(
            citees.contains(*cle),
            "{cle} est dans CLES_MISES_A_JOUR mais la page ne la cite pas"
        );
    }
    let textes = textes_mises_a_jour();
    assert_eq!(textes.len(), CLES_MISES_A_JOUR.len(), "clé en double");
    assert!(textes.values().all(|texte| !texte.contains("[texte manquant")));
}

/// Chaque clé `maj.*` citée par le code Rust existe ; chaque clé `maj.*` de `fr.json` est citée quelque part.
#[test]
fn cles_maj_utilisees_et_presentes() {
    let sources = [
        include_str!("../commandes_mises_a_jour.rs"),
        include_str!("../mises_a_jour.rs"),
        include_str!("../mises_a_jour/reseau.rs"),
        include_str!("../mises_a_jour/zip.rs"),
        include_str!("../main.rs"),
        SOURCE_TS,
    ];
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    for cle in fr.as_object().unwrap().keys().filter(|cle| cle.starts_with("maj.")) {
        assert!(
            sources.iter().any(|source| source.contains(&format!("\"{cle}\""))),
            "{cle} n'est citée nulle part"
        );
    }
    for source in sources {
        for chaine in chaines(source) {
            if chaine.starts_with("maj.") && forme_de_cle(&chaine) {
                assert!(existe(&chaine), "clé absente de fr.json : {chaine}");
            }
        }
    }
}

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
    for commande in COMMANDES_MISES_A_JOUR {
        assert!(
            construction.contains(&format!("\"{commande}\"")),
            "{commande} absente de build.rs"
        );
        assert!(
            principal.contains(&format!("commandes_mises_a_jour::{commande}")),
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

// Réponse figée de la v0.6.0 (zip Windows seulement) et installation du zip : sous Windows.
#[cfg(windows)]
#[test]
fn reglage_coupe_aucune_requete_au_demarrage() {
    let installation = Installation::nouvelle("ui-maj-reglage");
    let contexte = contexte(&installation);
    assert_eq!(reglage_de(&contexte, false), Ok(texte("maj.reglage_coupe")));
    let mut api = FausseApi::default();
    let (vue, publiee) = recherche_de(&contexte, &mut api, true).unwrap();
    assert_eq!((vue.etat, publiee, api.requetes), ("coupee", None, 0));
    assert_eq!(vue.message, texte("maj.coupee"));
    // Le clic fait la requête, même réglage coupé.
    let (vue, publiee) = recherche_de(&contexte, &mut api, false).unwrap();
    assert_eq!(api.requetes, 1);
    assert_eq!(vue.version.as_deref(), Some("0.6.0"));
    assert!(publiee.is_some());
    // Rallumé : la recherche du démarrage a lieu.
    assert_eq!(reglage_de(&contexte, true), Ok(texte("maj.reglage_allume")));
    recherche_de(&contexte, &mut api, true).unwrap();
    assert_eq!(api.requetes, 2);
}

// Réponse figée de la v0.6.0 (zip Windows seulement) et installation du zip : sous Windows.
#[cfg(windows)]
#[test]
fn comparaison_avec_le_lanceur_et_la_couche() {
    let installation = Installation::nouvelle("ui-maj-vue");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let config = Config::charger_ou_defaut(&installation.config).unwrap();
    let publiee = mises_a_jour::lire_reponse_api(API_060).unwrap();
    let mut profils = profils_de(&config);
    assert_eq!(profils.len(), 1);
    // Lanceur 0.3.0 et profil larp : rien de plus récent (le lanceur publié est 0.2.0).
    let vue = vue_recherche(
        &publiee,
        &profils,
        &Version::lire("0.3.0").unwrap(),
        &installation.racine,
    );
    assert_eq!(vue.etat, "a_jour");
    assert_eq!(vue.message, texte_avec("maj.a_jour", &[("version", "0.6.0")]));
    assert_eq!(vue.details[1].texte, texte("maj.couche.aucun_profil"));
    // Un lanceur plus ancien que celui publié : disponible.
    let vue = vue_recherche(
        &publiee,
        &profils,
        &Version::lire("0.1.0").unwrap(),
        &installation.racine,
    );
    assert_eq!(vue.etat, "disponible");
    assert!(vue.bouton_telecharger.is_some());
    // Un profil JLVI dont la couche est plus ancienne : disponible ; à jour sinon ; inconnue sans BUILD.txt.
    profils[0].paquet.famille = Famille::Jlvi;
    let build = installation.paquet.join("BUILD.txt");
    let lanceur = Version::lire("0.3.0").unwrap();
    assert_eq!(
        vue_recherche(&publiee, &profils, &lanceur, &installation.racine).details[1].texte,
        texte_avec("maj.couche.inconnue", &[("profil", PROFIL)])
    );
    fs::write(&build, "JLVI 0.5.3 - Windows x64\r\n").unwrap();
    let vue = vue_recherche(&publiee, &profils, &lanceur, &installation.racine);
    assert_eq!(vue.etat, "disponible");
    assert_eq!(
        vue.details[1].texte,
        texte_avec(
            "maj.couche.plus_ancienne",
            &[("profil", PROFIL), ("actuelle", "0.5.3"), ("nouvelle", "0.6.0")]
        )
    );
    fs::write(&build, "JLVI 0.6.0 - Windows x64\r\n").unwrap();
    assert_eq!(
        vue_recherche(&publiee, &profils, &lanceur, &installation.racine).etat,
        "a_jour"
    );
}

/// Zip d'une version factice qui contient l'exe du faux paquet (modifié) et un lanceur avec sa liste d'empreintes.
fn zip_de_version(exe: &[u8]) -> Vec<u8> {
    let lanceur = b"MZ lanceur factice";
    let liste = format!("{}  jlvi-lanceur.exe\n", Empreinte::des_octets(lanceur).complete());
    let entrees: [(&str, &[u8]); 4] = [
        ("BUILD.txt", b"JLVI 9.9.9 - Windows x64\r\n"),
        ("bin/couche-factice.exe", exe),
        ("launcher/jlvi-lanceur.exe", lanceur),
        ("launcher/empreintes-sha256.txt", liste.as_bytes()),
    ];
    // Zip « stocké » minimal (méthode 0), écrit ici.
    let mut zip = Vec::new();
    let mut central = Vec::new();
    for (nom, contenu) in entrees {
        let crc = crc32(contenu);
        let position = zip.len() as u32;
        for (bloc, signature) in [(&mut zip, 0x0403_4b50u32), (&mut central, 0x0201_4b50u32)] {
            bloc.extend_from_slice(&signature.to_le_bytes());
            if signature == 0x0201_4b50 {
                bloc.extend_from_slice(&20u16.to_le_bytes());
            }
            bloc.extend_from_slice(&20u16.to_le_bytes());
            bloc.extend_from_slice(&0x0800u16.to_le_bytes());
            bloc.extend_from_slice(&0u16.to_le_bytes());
            bloc.extend_from_slice(&[0, 0, 0x21, 0]);
            bloc.extend_from_slice(&crc.to_le_bytes());
            bloc.extend_from_slice(&(contenu.len() as u32).to_le_bytes());
            bloc.extend_from_slice(&(contenu.len() as u32).to_le_bytes());
            bloc.extend_from_slice(&(nom.len() as u16).to_le_bytes());
            bloc.extend_from_slice(&0u16.to_le_bytes());
            if signature == 0x0201_4b50 {
                bloc.extend_from_slice(&[0; 10]);
                bloc.extend_from_slice(&position.to_le_bytes());
            }
            bloc.extend_from_slice(nom.as_bytes());
            if signature == 0x0403_4b50 {
                bloc.extend_from_slice(contenu);
            }
        }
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

fn crc32(octets: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &octet in octets {
        crc ^= u32::from(octet);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

// Réponse figée de la v0.6.0 (zip Windows seulement) et installation du zip : sous Windows.
#[cfg(windows)]
#[test]
fn installation_puis_profil_mis_a_jour() {
    let installation = Installation::nouvelle("ui-maj-installation");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);
    let version = Version::lire("9.9.9").unwrap();
    // Le zip « téléchargé et vérifié » : l'exe du faux paquet, changé (même programme, empreinte différente).
    let mut exe = fs::read(installation.paquet.join(commun::EXE_DU_PAQUET)).unwrap();
    exe.extend_from_slice(b"JLVI 9.9.9");
    let dossier_maj = installation.racine.join("mises-a-jour").join("9.9.9");
    fs::create_dir_all(&dossier_maj).unwrap();
    let zip = dossier_maj.join("JLVI-9.9.9-windows-x64.zip");
    fs::write(&zip, zip_de_version(&exe)).unwrap();
    let telecharge = Telecharge {
        dossier: dossier_maj.clone(),
        zip: zip.clone(),
        sommes: dossier_maj.join("SHA256SUMS.txt"),
        empreinte: Empreinte::des_octets(&fs::read(&zip).unwrap()),
    };
    // Sans profil JLVI ni lanceur décompressé : la nouvelle version va sous la racine, dans versions.
    let attendu = installation.racine.join("versions").join("JLVI-9.9.9");
    assert_eq!(
        installer_de(&contexte, &telecharge, &version, "ailleurs", None).unwrap_err(),
        texte("maj.erreur.destination_changee")
    );
    assert!(!attendu.exists());
    let (vue, installe) = installer_de(&contexte, &telecharge, &version, &attendu.display().to_string(), None).unwrap();
    assert_eq!(installe.dossier, attendu);
    assert_eq!(installe.fichiers, 4);
    assert_eq!(
        vue.lanceur,
        Some(attendu.join(r"launcher\jlvi-lanceur.exe").display().to_string())
    );
    assert!(vue.profils.is_empty(), "le profil de test n'est pas de la famille jlvi");
    assert_eq!(
        mises_a_jour::verifier_nouveau_lanceur(&attendu),
        Ok(attendu.join(r"launcher\jlvi-lanceur.exe"))
    );
    // Le paquet d'origine n'a pas bougé.
    assert_eq!(
        Empreinte::des_octets(&fs::read(installation.paquet.join(commun::EXE_DU_PAQUET)).unwrap()).complete(),
        installation.sha
    );

    // Profil d'une autre famille : refusé par la commande.
    assert_eq!(
        mettre_a_jour_profil_de(&contexte, PROFIL, &attendu, true).unwrap_err(),
        texte_avec("maj.erreur.profil_famille", &[("profil", PROFIL), ("famille", "larp")])
    );
    // Paquet sans l'exe du profil : refusé.
    let vide = installation.dossier.join("vide");
    fs::create_dir_all(&vide).unwrap();
    assert!(mettre_a_jour_profil_de(&contexte, PROFIL, &vide, false).is_err());
    // Mise à jour du profil : chemin, empreinte relevée sur le nouvel exe, paquet enregistré.
    let (avant, _) = crate::commandes_partie::trouver_profil(&contexte, PROFIL).unwrap();
    let message = mettre_a_jour_profil_de(&contexte, PROFIL, &attendu, false).unwrap();
    let (apres, _) = crate::commandes_partie::trouver_profil(&contexte, PROFIL).unwrap();
    let empreinte = Empreinte::des_octets(&exe);
    assert_eq!(apres.paquet.dossier, attendu.display().to_string());
    assert_eq!(apres.paquet.sha256_debut, empreinte.abregee());
    assert_eq!(apres.paquet.sha256.as_deref(), Some(empreinte.complete().as_str()));
    assert_ne!(apres.paquet.sha256_debut, avant.paquet.sha256_debut);
    assert_eq!(apres.cache, avant.cache, "le cache du profil ne change pas");
    assert_eq!(apres.donnees, avant.donnees, "la copie des sauvegardes ne change pas");
    assert!(message.contains(&empreinte.abregee()), "{message}");
    // L'enregistrement du paquet a été refait : un essai à blanc passe la garde des binaires.
    let enregistrement = jlvi_core::binaires::fichier_enregistrement(&installation.racine, PROFIL);
    assert!(
        fs::read_to_string(enregistrement)
            .unwrap()
            .contains(&empreinte.complete())
    );
}
