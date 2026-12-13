//! Tests de bout en bout de `jlvi-launcher.exe parametres …` et `profil …` (jalon 214 b) : vrai processus, installation
//! temporaire (`commun::Installation`), codes de sortie, textes en UTF-8, et refus qui n'écrivent rien. Aucun test ne
//! lit les réglages de l'utilisateur ni ne lance le jeu.

mod commun;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use commun::{Installation, PROFIL, ReglagesProfil};

/// `jlvi-launcher.exe --langue fr <arguments>` : les textes attendus sont français, quelle que soit la langue par
/// défaut (l'anglais, jalon 213), et la langue ne fait pas lire les réglages de l'utilisateur.
fn jlvi(arguments: &[String]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jlvi-launcher"))
        .args(["--langue", "fr"])
        .args(arguments)
        .output()
        .expect("jlvi-launcher.exe doit se lancer")
}

fn texte(octets: &[u8]) -> String {
    String::from_utf8(octets.to_vec()).expect("la sortie de jlvi-launcher.exe doit être en UTF-8")
}

/// Les deux flux, pour les messages d'échec.
fn tout(sortie: &Output) -> String {
    format!(
        "code {:?}\n--- sortie ---\n{}\n--- erreur ---\n{}",
        sortie.status.code(),
        texte(&sortie.stdout),
        texte(&sortie.stderr)
    )
}

/// Tout l'arbre d'un dossier : chemin relatif → contenu (`None` pour un dossier).
fn arbre(dossier: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn parcourir(base: &Path, dossier: &Path, sortie: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        let Ok(entrees) = fs::read_dir(dossier) else { return };
        for entree in entrees.flatten() {
            let chemin = entree.path();
            let relatif = chemin.strip_prefix(base).unwrap().to_path_buf();
            if chemin.is_dir() {
                sortie.insert(relatif, None);
                parcourir(base, &chemin, sortie);
            } else {
                sortie.insert(relatif, Some(fs::read(&chemin).unwrap()));
            }
        }
    }
    let mut sortie = BTreeMap::new();
    parcourir(dossier, dossier, &mut sortie);
    sortie
}

/// Installation avec le profil de test, sa copie des sauvegardes et son cache.
fn installation(nom: &str) -> Installation {
    let installation = Installation::nouvelle(&format!("parametres-{nom}"));
    installation.ecrire_profil(&ReglagesProfil::scenario("01-demarrage-normal.txt"));
    installation.creer_copie();
    fs::create_dir_all(installation.racine.join("cache").join(PROFIL).join("pipelines")).unwrap();
    fs::write(
        installation
            .racine
            .join("cache")
            .join(PROFIL)
            .join("pipelines")
            .join("blob.bin"),
        b"cache",
    )
    .unwrap();
    installation
}

fn fichier_profil(installation: &Installation, nom: &str) -> PathBuf {
    installation
        .racine
        .join("profils")
        .join(format!("{}.json", nom.to_ascii_lowercase()))
}

#[test]
fn parametres_lister_lire_et_schema() {
    let installation = installation("lister");
    let sortie = jlvi(&installation.arguments(&["parametres", "lister"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let resultat = texte(&sortie.stdout);
    assert!(resultat.starts_with("Réglages du lanceur ("), "{}", tout(&sortie));
    assert!(resultat.contains("  format = 1 · fixe"), "{}", tout(&sortie));
    assert!(
        resultat.contains("  place_libre_minimum_go = 5 · par défaut"),
        "{}",
        tout(&sortie)
    );
    assert!(resultat.contains("  drapeau_banc = "), "{}", tout(&sortie));

    let sortie = jlvi(&installation.arguments(&["parametres", "lire", "racine"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let fiche = texte(&sortie.stdout);
    assert!(fiche.starts_with("Racine des données de JLVI (racine)"), "{fiche}");
    assert!(
        fiche.contains("Effet\u{a0}: prend effet au prochain démarrage de JLVI"),
        "{fiche}"
    );
    assert!(fiche.contains("Valeurs permises\u{a0}: un chemin complet"), "{fiche}");

    let sortie = jlvi(&installation.arguments(&["parametres", "lire", "racin"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
    assert_eq!(texte(&sortie.stderr).trim_end(), "Réglage inconnu\u{a0}: racin.");

    let sortie = jlvi(&installation.arguments(&["parametres", "lister", "--json"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let json = texte(&sortie.stdout);
    assert!(json.starts_with("{\"fichier\":"), "{json}");
    assert!(json.contains("\"cle\":\"place_libre_minimum_go\""), "{json}");

    // Le schéma ne demande pas de réglages : il se lit même sans --config valide.
    let sortie = jlvi(&["parametres".to_owned(), "schema".to_owned()]);
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let schema = texte(&sortie.stdout);
    for morceau in [
        "\"reglages\":[",
        "\"profil\":[",
        "\"variables\":[",
        "\"cle\":\"variables.LARP_FRAME_RATE\"",
        "\"genre\":{\"genre\":\"choix\",\"valeurs\":[\"20\",\"30\",\"40\",\"60\"]}",
    ] {
        assert!(schema.contains(morceau), "{morceau} absent du schéma");
    }
    // Lire n'écrit rien.
    assert!(!installation.racine.join("instantanes-reglages").exists());
}

#[test]
fn profil_modifier_valide_ou_refuse_sans_rien_ecrire() {
    let installation = installation("modifier");
    let fichier = fichier_profil(&installation, PROFIL);
    let avant = arbre(&installation.dossier);

    // Refus (code 3) : hors bornes, variable inconnue, chemin vers le jeu, réglage avancé.
    for (arguments, debut) in [
        (
            vec!["profil", "modifier", PROFIL, "variables.LARP_FRAME_RATE", "0"],
            "Refus\u{a0}: 0 ne convient pas pour variables.LARP_FRAME_RATE (il faut l'une de ces valeurs",
        ),
        (
            // (13/12) un entier que la couche refuse (elle n'accepte que 20, 30, 40 ou 60) : avant, il etait accepte
            vec!["profil", "modifier", PROFIL, "variables.LARP_FRAME_RATE", "144"],
            "Refus\u{a0}: 144 ne convient pas pour variables.LARP_FRAME_RATE (il faut l'une de ces valeurs",
        ),
        (
            vec!["profil", "modifier", PROFIL, "variables.LARP_TRUC", "1"],
            "Refus\u{a0}: LARP_TRUC n'est pas une variable connue de JLVI.",
        ),
        (
            vec!["profil", "modifier", PROFIL, "code_tiers", "true"],
            "Refus\u{a0}: code_tiers est un réglage avancé.",
        ),
        (
            vec!["parametres", "modifier", "place_libre_minimum_go", "99999"],
            "Refus\u{a0}: 99999 ne convient pas pour place_libre_minimum_go",
        ),
    ] {
        let sortie = jlvi(&installation.arguments(&arguments));
        assert_eq!(sortie.status.code(), Some(3), "{arguments:?} : {}", tout(&sortie));
        assert!(
            texte(&sortie.stderr).starts_with(debut),
            "{arguments:?} : {}",
            tout(&sortie)
        );
    }
    let cache_dans_le_jeu = installation.jeu.join("cache").display().to_string();
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", PROFIL, "cache", &cache_dans_le_jeu]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stderr).contains("dans le dossier du jeu"),
        "{}",
        tout(&sortie)
    );
    let copie_sur_les_sauvegardes = installation.source.display().to_string();
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", PROFIL, "donnees", &copie_sur_les_sauvegardes]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));

    // Inconnu (code 2) : profil, clé.
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", "G9", "libelle", "x"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stderr).starts_with("Profil inconnu\u{a0}: G9. Profils enregistrés\u{a0}: TEST."),
        "{}",
        tout(&sortie)
    );
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", PROFIL, "donees", "x"]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
    assert_eq!(arbre(&installation.dossier), avant, "un refus ne doit rien écrire");

    // Réussite (code 0) : la valeur est écrite, l'ancienne version gardée.
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", PROFIL, "variables.LARP_FRAME_RATE", "40"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let resultat = texte(&sortie.stdout);
    assert!(resultat.contains("Enregistré\u{a0}: "), "{resultat}");
    assert!(resultat.contains("Ancienne version gardée\u{a0}: "), "{resultat}");
    assert!(
        resultat.contains("Effet\u{a0}: prend effet à la prochaine partie."),
        "{resultat}"
    );
    assert!(
        fs::read_to_string(&fichier)
            .unwrap()
            .contains("\"LARP_FRAME_RATE\": \"40\"")
    );
    // La même valeur : rien à changer.
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", PROFIL, "variables.LARP_FRAME_RATE", "40"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(texte(&sortie.stdout).starts_with("Rien à changer"), "{}", tout(&sortie));
    // Variable inconnue en mode avancé, puis retirée par defaut ; une valeur négative passe telle quelle.
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", PROFIL, "variables.LARP_TRUC", "1", "--avance"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let sortie = jlvi(&installation.arguments(&["profil", "defaut", PROFIL, "variables.LARP_TRUC"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", PROFIL, "variables.LARP_EXPOSURE", "-0.5"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let profil = fs::read_to_string(&fichier).unwrap();
    assert!(!profil.contains("LARP_TRUC"), "{profil}");
    assert!(profil.contains("\"LARP_EXPOSURE\": \"-0.5\""), "{profil}");

    // En JSON : le compte rendu sur la sortie, l'échec sur la sortie d'erreur.
    let sortie = jlvi(&installation.arguments(&["parametres", "modifier", "place_libre_minimum_go", "8", "--json"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(texte(&sortie.stdout).starts_with("{\"ecrits\":["), "{}", tout(&sortie));
    let sortie = jlvi(&installation.arguments(&["parametres", "modifier", "place_libre_minimum_go", "x", "--json"]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stderr).starts_with("{\"genre\":\"refus\",\"cle\":\"refus.valeur_refusee\",\"message\":"),
        "{}",
        tout(&sortie)
    );
}

#[test]
fn profil_lire_creer_dupliquer_renommer_supprimer() {
    let installation = installation("profils");
    let sortie = jlvi(&installation.arguments(&["profil", "lire", "test"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let fiche = texte(&sortie.stdout);
    assert!(fiche.starts_with("Profil TEST ("), "{fiche}");
    assert!(
        fiche.contains("  variables.LARP_DATA_DIR = {donnees} · par défaut, tenue par JLVI"),
        "{fiche}"
    );
    assert!(fiche.contains("  pipelines_minimum = 0"), "{fiche}");
    let sortie = jlvi(&installation.arguments(&["profil", "lire", PROFIL, "variables.LARP_REFLEX"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(texte(&sortie.stdout).starts_with("LARP_REFLEX (variables.LARP_REFLEX)"));

    // Créer : l'empreinte est relevée sur l'exe du faux paquet.
    let paquet = installation.paquet.display().to_string();
    let source = installation.source.display().to_string();
    let jeu = installation.jeu.display().to_string();
    let creer = [
        "profil",
        "creer",
        "NEUF",
        "--paquet",
        &paquet,
        "--exe",
        commun::EXE_DU_PAQUET,
        "--sauvegardes",
        &source,
        "--jeu",
        &jeu,
    ];
    let sortie = jlvi(&installation.arguments(&creer));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stdout).starts_with("Profil NEUF créé."),
        "{}",
        tout(&sortie)
    );
    assert!(
        texte(&sortie.stderr).contains("La copie des sauvegardes de NEUF n'existe pas encore"),
        "{}",
        tout(&sortie)
    );
    let neuf = fs::read_to_string(fichier_profil(&installation, "NEUF")).unwrap();
    assert!(
        neuf.contains(&format!("\"sha256\": \"{}\"", installation.sha)),
        "{neuf}"
    );
    let sortie = jlvi(&installation.arguments(&creer));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));

    // Dupliquer, renommer.
    let sortie = jlvi(&installation.arguments(&["profil", "dupliquer", PROFIL, "COPIE"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(texte(&sortie.stdout).starts_with("Profil COPIE créé à partir de TEST."));
    let sortie = jlvi(&installation.arguments(&["profil", "renommer", "COPIE", "AUTRE"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(texte(&sortie.stdout).starts_with("Profil COPIE renommé en AUTRE."));
    assert!(fichier_profil(&installation, "AUTRE").is_file());
    assert!(!fichier_profil(&installation, "COPIE").exists());

    // Supprimer : le fichier est mis de côté, la copie des sauvegardes et le cache restent.
    let copie_avant = arbre(&installation.copie());
    let cache_avant = arbre(&installation.racine.join("cache"));
    assert!(!copie_avant.is_empty() && !cache_avant.is_empty());
    let sortie = jlvi(&installation.arguments(&["profil", "supprimer", PROFIL]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let resultat = texte(&sortie.stdout);
    assert!(
        resultat.starts_with("Profil TEST retiré de la liste des profils."),
        "{resultat}"
    );
    assert!(
        resultat.contains("Sa copie des sauvegardes et son cache ne sont pas touchés."),
        "{resultat}"
    );
    assert!(!fichier_profil(&installation, PROFIL).exists());
    assert_eq!(arbre(&installation.copie()), copie_avant);
    assert_eq!(arbre(&installation.racine.join("cache")), cache_avant);
    let sortie = jlvi(&installation.arguments(&["profil", "supprimer", PROFIL]));
    assert_eq!(sortie.status.code(), Some(2), "{}", tout(&sortie));
}

#[test]
fn exporter_puis_importer() {
    let installation = installation("export");
    let export = installation.dossier.join("export.json");
    let export_texte = export.display().to_string();
    let sortie = jlvi(&installation.arguments(&["parametres", "exporter", &export_texte]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(texte(&sortie.stdout).starts_with("Réglages et profils exportés dans "));
    let sortie = jlvi(&installation.arguments(&["parametres", "exporter", &export_texte]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));
    let sortie = jlvi(&installation.arguments(&["parametres", "exporter", &export_texte, "--remplacer"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    // Vers le dossier du jeu : refusé.
    let dans_le_jeu = installation.jeu.join("export.json").display().to_string();
    let sortie = jlvi(&installation.arguments(&["parametres", "exporter", &dans_le_jeu]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));
    assert!(!installation.jeu.join("export.json").exists());

    // Un import invalide ne change rien.
    let invalide = installation.dossier.join("invalide.json");
    let contenu = fs::read_to_string(&export)
        .unwrap()
        .replace("\"LARP_FRAME_RATE\": \"30\"", "\"LARP_FRAME_RATE\": \"0\"");
    fs::write(&invalide, contenu).unwrap();
    let avant = arbre(&installation.racine);
    let sortie = jlvi(&installation.arguments(&["parametres", "importer", &invalide.display().to_string()]));
    assert_eq!(sortie.status.code(), Some(3), "{}", tout(&sortie));
    assert!(
        texte(&sortie.stderr).contains("refusé, rien n'a été écrit"),
        "{}",
        tout(&sortie)
    );
    assert_eq!(arbre(&installation.racine), avant);

    // L'export, réimporté, remet le profil tel qu'il était.
    let fichier = fichier_profil(&installation, PROFIL);
    let profil_exporte = jlvi_core::profils::lire_profil(&fichier).unwrap();
    let sortie = jlvi(&installation.arguments(&["profil", "modifier", PROFIL, "libelle", "Autre nom"]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    let sortie = jlvi(&installation.arguments(&["parametres", "importer", &export_texte]));
    assert_eq!(sortie.status.code(), Some(0), "{}", tout(&sortie));
    assert!(texte(&sortie.stdout).starts_with("Import de "), "{}", tout(&sortie));
    assert_eq!(jlvi_core::profils::lire_profil(&fichier).unwrap(), profil_exporte);
}

#[test]
fn erreurs_de_ligne_de_commande_des_reglages() {
    let installation = installation("ligne");
    for (arguments, debut) in [
        (
            vec!["parametres"],
            "Il manque l'action\u{a0}: jlvi-launcher.exe parametres suivi de lister, schema",
        ),
        (vec!["profil", "effacer"], "Action inconnue pour profil\u{a0}: effacer."),
        (
            vec!["profil", "modifier", PROFIL, "libelle"],
            "Il manque un argument\u{a0}: jlvi-launcher.exe profil modifier <nom> <cle> <valeur>",
        ),
        (
            vec!["parametres", "lister", "--avance"],
            "Option inconnue pour parametres lister\u{a0}: --avance.",
        ),
    ] {
        let sortie = jlvi(&installation.arguments(&arguments));
        assert_eq!(sortie.status.code(), Some(2), "{arguments:?} : {}", tout(&sortie));
        assert!(
            texte(&sortie.stderr).starts_with(debut),
            "{arguments:?} : {}",
            tout(&sortie)
        );
        assert!(sortie.stdout.is_empty());
    }
    // L'aide générale annonce les commandes de réglage et leurs codes de sortie.
    let aide = texte(&jlvi(&["--aide".to_owned()]).stdout);
    assert!(aide.contains("Réglages\u{a0}: parametres, profil"), "{aide}");
    assert!(
        aide.contains("Codes de sortie de parametres et profil\u{a0}: 0 réussite"),
        "{aide}"
    );
}
