//! Tests des compléments Bilans, Journal, Profils et À propos, dans l'installation temporaire de `jlvi-cli`
//! (`jlvi-cli\tests\commun`) : chemins et noms inventés, jamais les réglages ni les journaux de l'utilisateur.

use std::collections::BTreeSet;
use std::io::Write;
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::commandes_jouer::{EtatJouer, lancer};
use jlvi_cli::CODE_SUCCES;
use jlvi_core::config::Config;
use jlvi_core::empreintes::CacheEmpreintes;
use jlvi_core::gardes::{self, EtatPc};
use jlvi_core::profils::Profil;
use jlvi_core::textes::existe;

use crate::commun_essais as commun;

use commun::{Installation, PROFIL, ReglagesProfil};

/// Pages qui demandent les textes des compléments.
const SOURCES_TS: [(&str, &str); 2] = [
    (
        "pages/complements.ts",
        include_str!("../../../ui/src/pages/complements.ts"),
    ),
    ("pages/a-propos.ts", include_str!("../../../ui/src/pages/a-propos.ts")),
];

const FR_JSON: &str = include_str!("../../../jlvi-core/textes/fr.json");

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
fn cles_des_pages_declarees_et_toutes_citees() {
    let fr: serde_json::Value = serde_json::from_str(FR_JSON).unwrap();
    let familles: BTreeSet<&str> = fr
        .as_object()
        .unwrap()
        .keys()
        .filter_map(|cle| cle.split('.').next())
        .collect();
    let mut citees = BTreeSet::new();
    for (fichier, source) in SOURCES_TS {
        for chaine in chaines(source) {
            let famille = chaine.split('.').next().unwrap_or_default();
            if forme_de_cle(&chaine) && familles.contains(famille) {
                assert!(
                    CLES_COMPLEMENTS.contains(&chaine.as_str()),
                    "{fichier} cite la clé {chaine}, absente de CLES_COMPLEMENTS"
                );
                citees.insert(chaine);
            }
        }
    }
    for cle in CLES_COMPLEMENTS {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
        assert!(
            citees.contains(*cle),
            "{cle} est dans CLES_COMPLEMENTS mais aucune page ne la cite"
        );
    }
    let textes = textes_complements();
    assert_eq!(
        textes.len(),
        CLES_COMPLEMENTS.len(),
        "clé en double dans CLES_COMPLEMENTS"
    );
    assert!(textes.values().all(|texte| !texte.contains("[texte manquant")));
}

#[test]
fn cles_utilisees_par_rust_presentes() {
    for cle in [
        "app.nom",
        "a_propos.version",
        "a_propos.construction",
        "a_propos.construction_dev",
        "a_propos.licence",
        "a_propos.licence_spdx",
        "a_propos.credits",
        "a_propos.reseau",
        "unite.pourcent",
        "bilans.journal_refuse",
        "journal.assainie.ecrite",
        "journal.assainie.remplacements",
        "journal.assainie.coupee",
        "journal.assainie.marque",
        "profils.creation.existant",
        "profils.creation.exemple",
        "profils.creation.aide",
        "profils.creation.cree",
        "refus.modele_inconnu",
        "profils.import.empreinte",
        "profils.import.empreinte_debut",
        "profils.import.empreinte_relevee",
        "profils.import.conforme",
        "profils.import.different",
        "profils.import.confirmation",
        "profils.import.exe",
        "profils.import.enregistre",
        "profils.import.non_confirme",
        "erreur.interne",
        "erreur.lecture",
        "erreur.ecriture",
    ]
    .iter()
    .chain(jlvi_core::comparaison::CLES_TEXTE)
    .chain(jlvi_core::nouveaux_profils::CLES_TEXTE)
    {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
}

/// Chaque commande des compléments a sa permission, accordée par la capacité, et figure dans `build.rs` et dans
/// `main.rs`.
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
    let commandes = crate::commandes_partie::COMMANDES_PARTIE
        .iter()
        .map(|commande| ("commandes_partie", *commande))
        .chain(
            COMMANDES_GESTION
                .iter()
                .map(|commande| ("commandes_gestion", *commande)),
        );
    for (module, commande) in commandes {
        assert!(
            construction.contains(&format!("\"{commande}\"")),
            "{commande} absente de build.rs"
        );
        assert!(
            principal.contains(&format!("{module}::{commande}")),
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

// ----- Bilans ------------------------------------------------------------------------------------------------------

#[test]
fn comparaison_de_deux_profils_d_apres_parties_csv() {
    let installation = Installation::nouvelle("ui-comparaison");
    let contexte = contexte(&installation);
    let vide = comparer(&contexte, None, None, None).unwrap();
    assert!(!vide.present && vide.profils.is_empty() && vide.resultat.is_none());

    fs::create_dir_all(installation.journaux()).unwrap();
    fs::write(
        installation.journaux().join("parties.csv"),
        "log,real_fps,hold30_pct,profil,prereglage,shaders_prets\r\n\
         G7-20261210-125100.log,24.46,15,G7,leger,oui\r\n\
         G7-20261211-110500.log,24.94,17,G7,leger,oui\r\n\
         H4-20261211-142201.log,25.08,17,H4,leger,oui\r\n\
         H4-20261211-150000.log,12.50,0,H4,net,non\r\n",
    )
    .unwrap();
    let liste = comparer(&contexte, None, None, None).unwrap();
    assert!(liste.present);
    assert_eq!(liste.profils, ["G7", "H4"]);
    let prereglages: Vec<(&str, &str)> = liste
        .prereglages
        .iter()
        .map(|choix| (choix.identifiant.as_str(), choix.nom.as_str()))
        .collect();
    assert_eq!(prereglages, [("leger", "Léger"), ("net", "Net")]);

    let vue = comparer(&contexte, Some("G7"), Some("H4"), Some("leger")).unwrap();
    let resultat = vue.resultat.expect("comparaison");
    assert_eq!(resultat.a.vraies_ips, "24,70");
    assert_eq!(resultat.a.tenue, "16\u{a0}%");
    assert_eq!((resultat.a.parties, resultat.b.parties, resultat.b.ecartees), (2, 1, 0));
    assert!(!resultat.suffisant);
    assert!(
        resultat.verdict.starts_with("H4 devant G7 de 0,38"),
        "{}",
        resultat.verdict
    );
    // Tous les préréglages : la partie de H4 aux shaders non prêts est écartée, pas comptée.
    let tous = comparer(&contexte, Some("G7"), Some("H4"), Some(""))
        .unwrap()
        .resultat
        .unwrap();
    assert_eq!((tous.b.parties, tous.b.ecartees), (1, 1));
    // Un profil sans partie : pas de moyenne.
    let sans = comparer(&contexte, Some("G7"), Some("H6"), None)
        .unwrap()
        .resultat
        .unwrap();
    assert_eq!(sans.b.vraies_ips, "—");
    assert!(sans.verdict.contains("H6"), "{}", sans.verdict);
    assert!(comparer(&contexte, Some("G7\u{7}"), Some("H4"), None).is_err());
}

// ----- Journal -----------------------------------------------------------------------------------------------------

#[test]
fn journal_en_direct_seulement_la_suite() {
    let installation = Installation::nouvelle("ui-direct");
    installation.creer_copie();
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let etat = EtatJouer::avec(contexte(&installation));
    let direct = EtatJournalDirect::default();

    // Aucun journal.
    let choix = choisir_journal(&etat).unwrap();
    let (vue, position) = lire_suite(&choix, direct.position(&choix.chemin, true)).unwrap();
    assert_eq!(vue.journal, None);
    assert_eq!(position, None);

    // Le journal de partie le plus récent, d'après son nom.
    let journaux = installation.journaux();
    fs::create_dir_all(&journaux).unwrap();
    fs::write(journaux.join("TEST-20261210-100000.log"), "ancien\n").unwrap();
    let recent = journaux.join("TEST-20261211-100000.log");
    fs::write(&recent, "un\ndeux\n").unwrap();
    fs::write(journaux.join("jlvi.log"), "pas un journal de partie\n").unwrap();
    let choix = choisir_journal(&etat).unwrap();
    assert_eq!(choix.chemin, recent);
    let (vue, position) = lire_suite(&choix, direct.position(&choix.chemin, true)).unwrap();
    assert_eq!(vue.journal.as_deref(), Some("TEST-20261211-100000.log"));
    assert_eq!(vue.lignes, ["un", "deux"]);
    assert!(!vue.en_cours);
    direct.retenir(position.unwrap());

    // Seule la suite est lue, depuis la position retenue.
    fs::OpenOptions::new()
        .append(true)
        .open(&recent)
        .unwrap()
        .write_all(b"trois\n")
        .unwrap();
    let (vue, position) = lire_suite(&choix, direct.position(&choix.chemin, false)).unwrap();
    assert_eq!(vue.lignes, ["trois"]);
    direct.retenir(position.unwrap());
    // « debut » repart de la fin : la fenêtre initiale relit tout ce petit journal.
    let (vue, _) = lire_suite(&choix, direct.position(&choix.chemin, true)).unwrap();
    assert_eq!(vue.lignes, ["un", "deux", "trois"]);

    // Avec une partie dans la session, c'est son journal qui est suivi.
    lancer(&etat, PROFIL, false, None).unwrap();
    let debut = Instant::now();
    let partie = loop {
        let partie = etat.partie_courante().unwrap();
        if !partie.en_cours {
            break partie;
        }
        assert!(debut.elapsed() < Duration::from_secs(60), "partie trop longue");
        thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(partie.code, Some(CODE_SUCCES));
    let choix = choisir_journal(&etat).unwrap();
    assert_eq!(Some(choix.chemin.display().to_string()), partie.journal);
}

#[test]
fn copie_assainie_d_un_journal_de_partie() {
    let installation = Installation::nouvelle("ui-assainie");
    let contexte = contexte(&installation);
    let journaux = installation.journaux();
    fs::create_dir_all(&journaux).unwrap();
    let identite = Identite {
        profil_windows: Some(r"C:\Users\user".to_owned()),
        utilisateur: Some("user".to_owned()),
        pc: Some("POSTE-ESSAI".to_owned()),
    };
    fs::write(
        journaux.join("TEST-20261211-100000.log"),
        "[jlvi] Paquet : C:\\Users\\user\\JLVI\\paquet\nsession de user sur POSTE-ESSAI\n",
    )
    .unwrap();
    let copie = copier_assaini(&contexte, "TEST-20261211-100000.log", &identite).unwrap();
    let fichier = journaux.join("partage").join("TEST-20261211-100000-assaini.log");
    assert_eq!(PathBuf::from(&copie.fichier), fichier);
    let ecrit = fs::read_to_string(&fichier).unwrap();
    assert_eq!(
        ecrit,
        "[jlvi] Paquet : <PROFIL_WINDOWS>\\JLVI\\paquet\nsession de <UTILISATEUR> sur <PC>\n"
    );
    assert_eq!(copie.texte.as_deref(), Some(ecrit.as_str()));
    assert_eq!(copie.coupee, None);
    assert!(
        copie.message.contains("TEST-20261211-100000-assaini.log"),
        "{}",
        copie.message
    );
    assert_eq!(
        copie.remplacements,
        "Remplacements\u{a0}: <PROFIL_WINDOWS>\u{a0}: 1 · <UTILISATEUR>\u{a0}: 1 · <PC>\u{a0}: 1"
    );
    // Le journal lui-même n'est pas touché.
    assert!(
        fs::read_to_string(journaux.join("TEST-20261211-100000.log"))
            .unwrap()
            .contains("POSTE-ESSAI")
    );

    // Un long journal : son début et sa fin, avec la marque entre les deux.
    let long = journaux.join("TEST-20261211-110000.log");
    let mut contenu = b"debut user\n".to_vec();
    contenu.extend(std::iter::repeat_n(b'x', 9 * 1024 * 1024));
    contenu.extend_from_slice(b"\nfin sur POSTE-ESSAI\n");
    fs::write(&long, &contenu).unwrap();
    let copie = copier_assaini(&contexte, "TEST-20261211-110000.log", &identite).unwrap();
    assert!(copie.coupee.is_some());
    let ecrit = fs::read_to_string(&copie.fichier).unwrap();
    assert_eq!(copie.texte.as_deref(), Some(ecrit.as_str()));
    assert!(ecrit.starts_with("debut <UTILISATEUR>\n[jlvi] "), "{}", &ecrit[..80]);
    assert!(ecrit.ends_with("fin sur <PC>\n"));

    // Refus : autre chose qu'un nom nu de journal de partie, ou un dossier.
    fs::create_dir_all(journaux.join("TEST-20261211-120000.log")).unwrap();
    for refuse in [
        "..\\TEST-20261211-100000.log",
        "jlvi.log",
        "parties.csv",
        "C:TEST-20261211-100000.log",
        "TEST-20261211-120000.log",
    ] {
        let refus = copier_assaini(&contexte, refuse, &identite).unwrap_err();
        assert!(refus.starts_with("Refus"), "{refuse} : {refus}");
    }
    assert!(copier_assaini(&contexte, "TEST-20261211-130000.log", &identite).is_err());
}

// ----- Profils -----------------------------------------------------------------------------------------------------

#[test]
fn nouveau_profil_depuis_un_profil_ou_un_exemple() {
    let installation = Installation::nouvelle("ui-creation");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);

    let modeles = modeles(&contexte).unwrap();
    let identifiants: Vec<&str> = modeles
        .modeles
        .iter()
        .map(|modele| modele.identifiant.as_str())
        .collect();
    assert_eq!(identifiants[0], "profil:TEST");
    assert!(identifiants.contains(&"exemple:g7"), "{identifiants:?}");
    assert!(modeles.modeles[0].libelle.contains("Profil de test"));
    assert!(modeles.aide.contains("donnees"), "{}", modeles.aide);

    let cree = creer(&contexte, "profil:test", "TEST2", "Deuxième profil").unwrap();
    assert_eq!(cree.profil, "TEST2");
    assert!(cree.message.starts_with("Profil TEST2 créé"), "{}", cree.message);
    let relu = profils::lire_profil(Path::new(&cree.fichier)).unwrap();
    assert_eq!(relu.libelle, "Deuxième profil");
    assert_eq!(relu.donnees, nouveaux_profils::DONNEES_NOUVEAU_PROFIL);
    let depuis_exemple = creer(&contexte, "exemple:g7", "G8", "").unwrap();
    assert_eq!(
        depuis_exemple.fichier,
        installation
            .racine
            .join("profils")
            .join("g8.json")
            .display()
            .to_string()
    );

    // Les trois profils sont valides, chacun sur sa copie.
    let lecture = profils::lire_dossier(&installation.racine.join("profils"), Some(&installation.racine)).unwrap();
    assert_eq!(lecture.profils.len(), 3, "{:?}", lecture.erreurs);

    for (modele, nom) in [
        ("exemple:inconnu", "G9"),
        ("profil:ABSENT", "G9"),
        ("autre", "G9"),
        ("exemple:g7", "G8"),
        ("exemple:g7", "nom invalide"),
        ("exemple:g7", "NUL"),
    ] {
        let refus = creer(&contexte, modele, nom, "").unwrap_err();
        assert!(refus.starts_with("Refus"), "{modele} {nom} : {refus}");
    }
}

#[test]
fn import_d_un_profil_apres_examen_et_confirmation() {
    let installation = Installation::nouvelle("ui-import");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);
    let modele = installation.lire("profils\\test.json");
    let contenu = modele.replace("\"nom\": \"TEST\"", "\"nom\": \"IMPORTE\"");
    assert_ne!(contenu, modele);

    let examen = examiner_import(&contexte, &contenu).unwrap();
    assert_eq!(examen.profil, "IMPORTE");
    assert!(examen.avertissement.contains("exe"), "{}", examen.avertissement);
    assert!(examen.exe.contains("couche-factice.exe"), "{}", examen.exe);
    assert!(examen.empreinte.contains(&installation.sha), "{}", examen.empreinte);
    assert_eq!(examen.conforme, Some(true));
    assert_eq!(
        examen.verdict_empreinte.as_deref(),
        Some(texte("profils.import.conforme").as_str())
    );
    assert_eq!(examen.refus, None);
    assert!(examen.confirmation.contains("IMPORTE") && examen.confirmation.contains("couche-factice.exe"));
    assert!(!installation.racine.join("profils").join("importe.json").exists());

    // Sans confirmation : refusé, rien n'est écrit.
    assert_eq!(
        importer(&contexte, &contenu, false).unwrap_err(),
        texte("profils.import.non_confirme")
    );
    assert!(!installation.racine.join("profils").join("importe.json").exists());

    let importe = importer(&contexte, &contenu, true).unwrap();
    assert_eq!(importe.profil, "IMPORTE");
    assert!(installation.racine.join("profils").join("importe.json").is_file());
    // Une deuxième fois : le nom est pris, jamais remplacé.
    assert!(examiner_import(&contexte, &contenu).unwrap().refus.is_some());
    assert!(importer(&contexte, &contenu, true).unwrap_err().contains("existe déjà"));
    // Le profil existant TEST ne peut pas être importé par-dessus.
    assert!(importer(&contexte, &modele, true).unwrap_err().contains("existe déjà"));
    assert!(examiner_import(&contexte, "pas du JSON").is_err());
}

#[test]
fn enregistrement_du_paquet_d_un_profil() {
    let installation = Installation::nouvelle("ui-enregistrer-paquet");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);

    let vue = enregistrer_paquet_de(&contexte, "test").unwrap();
    assert_eq!(vue.profil, PROFIL);
    assert!(vue.fichiers >= 1, "{vue:?}");
    assert!(vue.message.starts_with("Paquet de TEST enregistré"), "{}", vue.message);
    assert!(vue.message.contains(&vue.fichiers.to_string()), "{}", vue.message);
    let enregistrement = jlvi_core::binaires::fichier_enregistrement(&installation.racine, PROFIL);
    assert!(enregistrement.is_file());
    assert!(
        installation
            .lire("journaux\\jlvi.log")
            .contains("Paquet de TEST enregistré")
    );

    // L'exe ne correspond plus au sha256 du profil : refus clair, rien n'est enregistré de nouveau.
    fs::remove_file(&enregistrement).unwrap();
    installation.ecrire_profil(&ReglagesProfil {
        sha256: Some("ab".repeat(32)),
        ..ReglagesProfil::scenario("03-partie-3-minutes.txt")
    });
    let refus = enregistrer_paquet_de(&contexte, PROFIL).unwrap_err();
    assert!(refus.starts_with("Refus"), "{refus}");
    assert!(refus.contains("SHA-256"), "{refus}");
    assert!(!enregistrement.exists());

    // Un nom pris pour une option, ou un profil inconnu : refusés.
    assert!(enregistrer_paquet_de(&contexte, "--config").is_err());
    assert!(enregistrer_paquet_de(&contexte, "G7").is_err());
}

#[test]
fn enregistrement_refuse_un_lien_dans_le_paquet() {
    let installation = Installation::nouvelle("ui-paquet-lien");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);
    let ailleurs = installation.dossier.join("ailleurs");
    fs::create_dir_all(&ailleurs).unwrap();
    commun::jonction::creer(&installation.paquet.join("lien"), &ailleurs).unwrap();
    // L'installation de test enregistre déjà son paquet : l'enregistrement est retiré pour voir qu'aucun n'est refait.
    let _ = fs::remove_file(jlvi_core::binaires::fichier_enregistrement(
        &installation.racine,
        PROFIL,
    ));
    let refus = enregistrer_paquet_de(&contexte, PROFIL).unwrap_err();
    assert!(refus.starts_with("Refus"), "{refus}");
    assert!(refus.contains("lien"), "{refus}");
    assert!(!jlvi_core::binaires::fichier_enregistrement(&installation.racine, PROFIL).exists());
}

// ----- Profils : sauvegardes ---------------------------------------------------------------------------------------

/// Une histoire complète `SARC0001` (version `v1`, un blob non vide) au format de la couche, dans le dossier de données
/// `donnees`.
fn histoire(donnees: &Path) {
    let dossier = donnees
        .join("7952987A")
        .join("saves")
        .join("0009000000000001")
        .join("default")
        .join(jlvi_core::examen_sauvegardes::nom_de_dossier_du_conteneur("SARC0001"))
        .join("v1");
    fs::create_dir_all(&dossier).unwrap();
    let mut manifeste = Vec::new();
    for chaine in ["SARC0001", "", "blob0"] {
        manifeste.extend_from_slice(&u32::try_from(chaine.len()).unwrap().to_le_bytes());
        manifeste.extend_from_slice(chaine.as_bytes());
    }
    fs::write(dossier.join("manifest"), manifeste).unwrap();
    fs::write(dossier.join("blobs"), 1u32.to_le_bytes()).unwrap();
    fs::write(dossier.join("0"), b"histoire").unwrap();
}

#[test]
fn sauvegardes_trouvees_choisies_puis_importees() {
    let installation = Installation::nouvelle("ui-sauvegardes");
    installation.ecrire_profil(&ReglagesProfil::scenario("03-partie-3-minutes.txt"));
    let contexte = contexte(&installation);
    // Sauvegardes d'un autre lanceur dans un faux %LOCALAPPDATA%, et une copie de profil sous la racine de JLVI.
    let local = installation.dossier.join("Local");
    let larp = local.join("larp").join("data");
    histoire(&larp);
    histoire(&installation.racine.join("donnees").join("AUTRE"));
    let emplacements = sources_sauvegardes::Emplacements {
        local: Some(local.clone()),
        itinerant: None,
        jeux: vec![installation.racine.join("donnees").join("AUTRE")],
        ..sources_sauvegardes::Emplacements::default()
    };
    let vue = sources_de(&contexte, PROFIL, &emplacements).unwrap();
    assert_eq!(vue.profil, PROFIL);
    assert_eq!(vue.sources.len(), 1, "{vue:?}");
    assert_eq!(vue.sources[0].dossier, larp.display().to_string());
    assert!(!vue.sources[0].est_la_source);
    assert!(vue.sources[0].resume.contains('1'), "{}", vue.sources[0].resume);
    assert!(vue.message.contains('1'), "{}", vue.message);

    // Liste changée ou rang inconnu : refus, le profil n'est pas écrit.
    let profil_avant = installation.lire("profils\\test.json");
    let refus = choisir_source(&contexte, PROFIL, 0, r"C:\ailleurs", &emplacements).unwrap_err();
    assert_eq!(refus, texte("profils.sauvegardes.source_changee"));
    assert!(choisir_source(&contexte, PROFIL, 3, &vue.sources[0].dossier, &emplacements).is_err());
    assert_eq!(installation.lire("profils\\test.json"), profil_avant);

    // Source choisie : écrite dans le profil, et montrée comme source actuelle.
    let choisie = choisir_source(&contexte, PROFIL, 0, &vue.sources[0].dossier, &emplacements).unwrap();
    assert_eq!(choisie.dossier, larp.display().to_string());
    assert!(choisie.message.contains(&choisie.dossier), "{}", choisie.message);
    let relue = sources_de(&contexte, PROFIL, &emplacements).unwrap();
    assert!(relue.sources[0].est_la_source);

    // Import : copie vérifiée, sauvegardes d'histoire comptées, source intacte.
    let source_avant = commun::etat_arborescence(&larp);
    let import = importer_sauvegardes_de(&contexte, PROFIL).unwrap();
    assert!(
        import.lignes.iter().any(|ligne| ligne.contains(&jlvi_core::sources_sauvegardes::resume(
            &jlvi_core::examen_sauvegardes::examiner(&larp).unwrap()
        ))),
        "{import:?}"
    );
    assert!(installation.copie().join("7952987A").join("saves").is_dir());
    assert_eq!(commun::etat_arborescence(&larp), source_avant);

    // Un second import échoue sans rien toucher : JLVI n'écrase jamais une copie.
    let copie_avant = commun::etat_arborescence(&installation.copie());
    let refus = importer_sauvegardes_de(&contexte, PROFIL).unwrap_err();
    assert!(refus.contains(&installation.copie().display().to_string()), "{refus}");
    assert_eq!(commun::etat_arborescence(&installation.copie()), copie_avant);
    assert!(importer_sauvegardes_de(&contexte, "G7").is_err());
}

// ----- À propos ----------------------------------------------------------------------------------------------------

#[test]
fn a_propos_version_licence_et_credits() {
    let vue = a_propos();
    assert_eq!(vue.nom, "JLVI");
    assert_eq!(vue.version, jlvi_core::VERSION);
    assert!(vue.libelle_version.starts_with("Version "));
    assert!(!vue.construction.is_empty() && !vue.construction.contains("[texte manquant"));
    assert_eq!(
        vue.identifiant.is_some(),
        jlvi_core::IDENTIFIANT_VERSION.is_some_and(|i| !i.trim().is_empty())
    );
    assert!(vue.licence_spdx.ends_with("GPL-3.0-or-later"), "{}", vue.licence_spdx);
    assert!(vue.texte_licence.contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(!vue.texte_licence.contains('\r'));
    assert!(vue.credits.len() >= 3);
    assert!(vue.credits.iter().all(|credit| !credit.starts_with("- ")));
    assert!(vue.credits.iter().any(|credit| credit.contains("vodka")));
}
