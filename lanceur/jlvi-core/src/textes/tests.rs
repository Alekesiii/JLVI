//! Tests des textes : lecture de `fr.json` et `en.json`, parité stricte des deux fichiers, règles d'écriture de
//! l'anglais, choix de la langue et repli sur le français.

use std::collections::{BTreeSet, HashMap};

use super::*;
use crate::config::Json;

/// Entrées d'un fichier de textes, dans l'ordre du fichier et doublons compris.
fn entrees(nom: &str, json: &str) -> Vec<(String, String)> {
    let valeur: Json = serde_json::from_str(json).unwrap_or_else(|e| panic!("{nom} doit être un JSON valide : {e}"));
    let Json::Objet(champs) = valeur else {
        panic!("{nom} doit être un objet plat « clé → texte »");
    };
    champs
        .into_iter()
        .map(|(cle, valeur)| match valeur {
            Json::Texte(texte) => (cle, texte),
            _ => panic!("{nom} : la clé {cle} doit avoir une chaîne"),
        })
        .collect()
}

/// Paramètres `{nom}` d'un texte.
fn parametres(texte: &str) -> BTreeSet<&str> {
    let mut noms = BTreeSet::new();
    let mut reste = texte;
    while let Some(debut) = reste.find('{') {
        let apres = &reste[debut + 1..];
        match apres.find('}').map(|fin| &apres[..fin]) {
            Some(nom) if est_nom_de_parametre(nom) => {
                noms.insert(nom);
                reste = &apres[nom.len() + 1..];
            }
            _ => reste = apres,
        }
    }
    noms
}

/// Écarts entre la référence et sa traduction : clés manquantes, clés en trop et paramètres différents, un écart
/// par ligne, dans l'ordre de la référence.
fn ecarts_de_parite(reference: &[(String, String)], traduction: &[(String, String)]) -> Vec<String> {
    let traduits: HashMap<&str, &str> = traduction.iter().map(|(c, t)| (c.as_str(), t.as_str())).collect();
    let references: HashMap<&str, &str> = reference.iter().map(|(c, t)| (c.as_str(), t.as_str())).collect();
    let mut ecarts = Vec::new();
    for (cle, texte) in reference {
        match traduits.get(cle.as_str()) {
            None => ecarts.push(format!("clé absente de en.json : {cle}")),
            Some(traduit) => {
                let (attendus, trouves) = (parametres(texte), parametres(traduit));
                if attendus != trouves {
                    ecarts.push(format!(
                        "paramètres différents pour {cle} : fr.json {attendus:?}, en.json {trouves:?}"
                    ));
                }
            }
        }
    }
    for (cle, _) in traduction {
        if !references.contains_key(cle.as_str()) {
            ecarts.push(format!("clé de en.json absente de fr.json : {cle}"));
        }
    }
    ecarts
}

/// Clés présentes plusieurs fois.
fn doublons(entrees: &[(String, String)]) -> Vec<&str> {
    let mut vues = BTreeSet::new();
    let mut doubles: Vec<&str> = entrees
        .iter()
        .filter(|(cle, _)| !vues.insert(cle.as_str()))
        .map(|(cle, _)| cle.as_str())
        .collect();
    doubles.dedup();
    doubles
}

fn table(entrees: &[(&str, &str)]) -> HashMap<String, String> {
    entrees
        .iter()
        .map(|(c, t)| ((*c).to_owned(), (*t).to_owned()))
        .collect()
}

fn paires(entrees: &[(&str, &str)]) -> Vec<(String, String)> {
    entrees
        .iter()
        .map(|(c, t)| ((*c).to_owned(), (*t).to_owned()))
        .collect()
}

#[test]
fn fr_json_se_lit() {
    let objet = entrees("fr.json", FR_JSON);
    assert!(!objet.is_empty());
    for (cle, texte) in &objet {
        assert!(!texte.trim().is_empty(), "fr.json : la clé {cle} a un texte vide");
    }
    assert_eq!(Langue::Francais.table().len(), objet.len());
}

#[test]
fn en_json_se_lit() {
    let objet = entrees("en.json", EN_JSON);
    assert!(!objet.is_empty());
    for (cle, texte) in &objet {
        assert!(!texte.trim().is_empty(), "en.json : la clé {cle} a un texte vide");
    }
    assert_eq!(Langue::Anglais.table().len(), objet.len());
}

#[test]
fn aucune_cle_en_double() {
    for (nom, json) in [("fr.json", FR_JSON), ("en.json", EN_JSON)] {
        let lues = entrees(nom, json);
        let doubles = doublons(&lues);
        assert!(doubles.is_empty(), "{nom} : clés en double {doubles:?}");
    }
}

/// Même ensemble de clés et mêmes paramètres par clé dans `fr.json` et `en.json`. Après l'ajout d'une clé à
/// `fr.json`, `outils\synchroniser-textes.ps1` liste ce qui manque à `en.json`.
#[test]
fn parite_stricte_fr_en() {
    let ecarts = ecarts_de_parite(&entrees("fr.json", FR_JSON), &entrees("en.json", EN_JSON));
    assert!(
        ecarts.is_empty(),
        "fr.json et en.json ne sont pas synchronisés ({} écarts ; voir outils\\synchroniser-textes.ps1) :\n  {}",
        ecarts.len(),
        ecarts.join("\n  ")
    );
    assert_eq!(Langue::Francais.table().len(), Langue::Anglais.table().len());
}

#[test]
fn le_controle_de_parite_liste_chaque_ecart() {
    let reference = paires(&[("a.un", "Un {x}"), ("a.deux", "Deux {x} et {y}"), ("a.trois", "Trois")]);
    let traduction = paires(&[
        ("a.deux", "Two {y} and {z}"),
        ("a.trois", "Three {x}"),
        ("a.quatre", "Four"),
    ]);
    assert_eq!(
        ecarts_de_parite(&reference, &traduction),
        vec![
            "clé absente de en.json : a.un".to_owned(),
            "paramètres différents pour a.deux : fr.json {\"x\", \"y\"}, en.json {\"y\", \"z\"}".to_owned(),
            "paramètres différents pour a.trois : fr.json {}, en.json {\"x\"}".to_owned(),
            "clé de en.json absente de fr.json : a.quatre".to_owned(),
        ]
    );
    // Un paramètre placé ailleurs, ou répété, reste le même paramètre.
    let traduction = paires(&[("a.un", "{x} one {x}"), ("a.deux", "{y} two {x}"), ("a.trois", "Three")]);
    assert!(ecarts_de_parite(&reference, &traduction).is_empty());
    assert_eq!(
        doublons(&paires(&[("a.b", "1"), ("a.c", "2"), ("a.b", "3")])),
        vec!["a.b"]
    );
    assert_eq!(parametres("{a} {B} {_c} {d-e} {f_1} {"), BTreeSet::from(["a", "f_1"]));
}

/// Mots témoins d'un texte resté en français dans `en.json`.
const MOTS_FRANCAIS: [&str; 22] = [
    "le", "la", "les", "des", "du", "une", "est", "pour", "dans", "avec", "pas", "sur", "mais", "et", "ou", "tu",
    "ton", "tes", "ne", "qui", "que", "aux",
];

/// Règles d'écriture de `en.json` (`textes\README.md`, §6) : typographie anglaise, espace insécable en échappement
/// dans le fichier, aucun accent ni mot témoin d'un texte resté en français.
#[test]
fn en_json_suit_les_regles_d_ecriture_anglaises() {
    assert!(
        !EN_JSON.contains(['\u{a0}', '\u{202f}']),
        "en.json contient une espace insécable en clair : l'écrire \\u00a0"
    );
    let mut fautes = Vec::new();
    for (cle, texte) in entrees("en.json", EN_JSON) {
        let mut faute = |regle: &str| fautes.push(format!("{cle} : {regle}"));
        if texte.contains(['«', '»']) {
            faute("guillemets français « », utiliser “ ”");
        }
        if texte.contains('"') {
            faute("guillemet droit, utiliser “ ”");
        }
        if texte.contains("...") {
            faute("trois points, utiliser « … »");
        }
        if texte.contains('\u{2019}') {
            faute("apostrophe courbe, utiliser l'apostrophe droite");
        }
        if texte.contains("  ") {
            faute("deux espaces de suite");
        }
        for signe in [':', ';', '!', '?'] {
            if texte.contains(&format!(" {signe}")) || texte.contains(&format!("\u{a0}{signe}")) {
                faute("espace avant « : ; ! ? », pas en anglais");
            }
        }
        if texte.contains("\u{a0}%") {
            faute("espace insécable avant « % », pas en anglais");
        }
        let mut sans_parametres = texte.clone();
        for nom in parametres(&texte) {
            sans_parametres = sans_parametres.replace(&format!("{{{nom}}}"), "");
        }
        if sans_parametres.contains(['{', '}']) {
            faute("accolade isolée ou paramètre mal formé");
        }
        if sans_parametres.contains(|c: char| "àâçéèêëîïôûùüÿœæÀÂÇÉÈÊËÎÏÔÛÙÜŸŒÆ".contains(c))
        {
            faute("accent français : texte resté en français ?");
        }
        for mot in sans_parametres.split_whitespace() {
            // Noms techniques (chemins, fichiers, options, champs) : ils restent tels quels. La ponctuation finale
            // d'une phrase ne fait pas d'un mot un nom technique.
            let nu = mot.trim_end_matches(['.', ',', ':', ';', ')']);
            if nu.contains(['\\', '.', '-', '_', '<', '>', '=', '%']) {
                continue;
            }
            let mot = mot.trim_matches(|c: char| !c.is_alphanumeric());
            // Un mot tout en majuscules est un nom technique (AUX, CON, NUL : noms réservés de Windows).
            if !mot.chars().any(char::is_lowercase) {
                continue;
            }
            let mot = mot.to_lowercase();
            if MOTS_FRANCAIS.contains(&mot.as_str()) {
                faute(&format!("mot français « {mot} » : texte resté en français ?"));
            }
        }
    }
    assert!(fautes.is_empty(), "en.json :\n  {}", fautes.join("\n  "));
}

#[test]
fn texte_simple() {
    assert!(existe("app.nom"));
    assert_eq!(texte("app.nom"), "JLVI");
}

#[test]
fn parametres_remplaces() {
    assert_eq!(texte_avec("a_propos.version", &[("version", "0.3.0")]), "Version 0.3.0");
    assert_eq!(
        texte_avec("cli.commande_inconnue", &[("commande", "jouer2")]),
        "Commande inconnue\u{a0}: jouer2. Lance jlvi-launcher.exe sans argument pour en voir la liste."
    );
}

#[test]
fn cle_absente() {
    assert!(!existe("aucune.cle_pareille"));
    assert_eq!(
        texte("aucune.cle_pareille"),
        "[texte manquant\u{a0}: aucune.cle_pareille]"
    );
    assert_eq!(
        texte_dans(Langue::Anglais, "aucune.cle_pareille"),
        "[missing text: aucune.cle_pareille]"
    );
}

#[test]
fn remplacement_sans_relecture() {
    assert_eq!(remplacer("a {x} b {y} {z", &[("x", "{y}"), ("y", "2")]), "a {y} b 2 {z");
    assert_eq!(remplacer("{} {X} {_a} {a-b}", &[("a", "1")]), "{} {X} {_a} {a-b}");
    assert_eq!(remplacer("é{nom}è", &[("nom", "à")]), "éàè");
}

/// Les tests de ce processus n'appellent jamais `choisir_langue` : la langue reste le français, quelle que soit la
/// langue de Windows (le choix lui-même est testé dans `jlvi-core\tests\langue.rs`, un processus à part).
#[test]
fn le_francais_par_defaut() {
    assert_eq!(langue(), Langue::Francais);
    assert_eq!(Langue::default(), Langue::Francais);
    assert_eq!(texte("app.titre"), texte_dans(Langue::Francais, "app.titre"));
}

#[test]
fn texte_dans_chaque_langue() {
    assert_eq!(texte_dans(Langue::Francais, "app.titre"), "JLVI — lanceur");
    assert_eq!(texte_dans(Langue::Anglais, "app.titre"), "JLVI — launcher");
    assert_eq!(
        texte_avec_dans(Langue::Anglais, "cli.commande_inconnue", &[("commande", "jouer2")]),
        "Unknown command: jouer2. Run jlvi-launcher.exe without arguments to see the list."
    );
    assert_eq!(
        texte_avec_dans(Langue::Anglais, "unite.go", &[("valeur", "8")]),
        "8\u{a0}GB"
    );
    // Les deux langues annoncent les mêmes commandes (leurs noms restent ceux de la ligne de commande).
    let commandes = |langue| {
        texte_dans(langue, "cli.commandes")
            .split_once(':')
            .map(|(_, liste)| liste.trim().to_owned())
            .unwrap_or_default()
    };
    assert_eq!(commandes(Langue::Anglais), commandes(Langue::Francais));
}

#[test]
fn cle_absente_de_la_traduction_prise_en_francais() {
    let francais = table(&[("a.b", "Bonjour {nom}"), ("a.c", "Seulement en français")]);
    let anglais = table(&[("a.b", "Hello {nom}")]);
    assert_eq!(chercher(&anglais, &francais, "a.b"), Some("Hello {nom}"));
    assert_eq!(chercher(&anglais, &francais, "a.c"), Some("Seulement en français"));
    assert_eq!(chercher(&anglais, &francais, "a.d"), None);
    assert_eq!(chercher(&francais, &francais, "a.c"), Some("Seulement en français"));
}

#[test]
fn modeles_de_chaque_langue() {
    assert_eq!(
        modeles("journal.entete.profil"),
        vec!["Profil\u{a0}: {profil}".to_owned(), "Profile: {profil}".to_owned()]
    );
    // Un texte identique dans les deux langues n'apparaît qu'une fois.
    assert_eq!(modeles("app.nom"), vec!["JLVI".to_owned()]);
    assert!(modeles("aucune.cle_pareille").is_empty());
}

#[test]
fn choix_de_langue_par_son_code() {
    assert_eq!(
        ChoixLangue::depuis_code("fr"),
        Some(ChoixLangue::Fixe(Langue::Francais))
    );
    assert_eq!(ChoixLangue::depuis_code("en"), Some(ChoixLangue::Fixe(Langue::Anglais)));
    assert_eq!(ChoixLangue::depuis_code("auto"), Some(ChoixLangue::Auto));
    assert_eq!(ChoixLangue::depuis_code("EN"), Some(ChoixLangue::Fixe(Langue::Anglais)));
    assert_eq!(ChoixLangue::depuis_code("Auto"), Some(ChoixLangue::Auto));
    for refuse in ["", "de", "english", "français", "fr-FR", " en", "en "] {
        assert_eq!(ChoixLangue::depuis_code(refuse), None, "{refuse:?}");
    }
    for choix in [
        ChoixLangue::Auto,
        ChoixLangue::Fixe(Langue::Francais),
        ChoixLangue::Fixe(Langue::Anglais),
    ] {
        assert_eq!(ChoixLangue::depuis_code(choix.code()), Some(choix));
    }
    // Par défaut : l'anglais ; les trois valeurs permises, dans l'ordre des sélecteurs.
    assert_eq!(ChoixLangue::default(), ChoixLangue::Fixe(Langue::Anglais));
    assert_eq!(ChoixLangue::PAR_DEFAUT, ChoixLangue::Fixe(Langue::Anglais));
    assert_eq!(ChoixLangue::TOUS.map(ChoixLangue::code), ["en", "fr", "auto"]);
}

#[test]
fn choix_de_langue_resolu() {
    let (fr, en) = (Langue::Francais, Langue::Anglais);
    // Une langue fixée l'emporte sur celle de Windows.
    assert_eq!(ChoixLangue::Fixe(en).resoudre(Some(fr)), en);
    assert_eq!(ChoixLangue::Fixe(fr).resoudre(Some(en)), fr);
    assert_eq!(ChoixLangue::Fixe(en).resoudre(None), en);
    // `auto` suit Windows, et retombe sur le français pour une autre langue.
    assert_eq!(ChoixLangue::Auto.resoudre(Some(en)), en);
    assert_eq!(ChoixLangue::Auto.resoudre(Some(fr)), fr);
    assert_eq!(ChoixLangue::Auto.resoudre(None), fr);
}

#[test]
fn langue_de_windows_d_apres_son_identifiant() {
    for (identifiant, attendue) in [
        (0x040c, Some(Langue::Francais)), // fr-FR
        (0x0c0c, Some(Langue::Francais)), // fr-CA
        (0x080c, Some(Langue::Francais)), // fr-BE
        (0x100c, Some(Langue::Francais)), // fr-CH
        (0x0409, Some(Langue::Anglais)),  // en-US
        (0x0809, Some(Langue::Anglais)),  // en-GB
        (0x1009, Some(Langue::Anglais)),  // en-CA
        (0x0407, None),                   // de-DE
        (0x0c0a, None),                   // es-ES
        (0x0411, None),                   // ja-JP
        (0x0000, None),
        (0xffff, None),
    ] {
        assert_eq!(
            langue_depuis_identifiant_windows(identifiant),
            attendue,
            "{identifiant:#06x}"
        );
    }
}

#[test]
fn langue_d_apres_un_nom_de_culture() {
    for (nom, attendue) in [
        ("fr-FR", Some(Langue::Francais)),
        ("fr_CA.UTF-8", Some(Langue::Francais)),
        ("fr", Some(Langue::Francais)),
        ("en-GB", Some(Langue::Anglais)),
        ("en_US@euro", Some(Langue::Anglais)),
        ("EN-us", Some(Langue::Anglais)),
        ("de_DE.UTF-8", None),
        ("C", None),
        ("POSIX", None),
        ("", None),
    ] {
        assert_eq!(langue_depuis_nom(nom), attendue, "{nom:?}");
    }
}

#[test]
fn langue_du_systeme_se_lit_sans_rien_changer() {
    let avant = langue();
    let premiere = langue_du_systeme();
    assert_eq!(langue_du_systeme(), premiere);
    assert_eq!(langue(), avant, "lire la langue de Windows ne choisit rien");
}

#[test]
fn modeles_avec_parametres_remplis() {
    assert_eq!(
        modeles_avec("journal.action.lancement", &[("journal", "G7.log")]),
        vec![
            "Lancement de {profil}, journal G7.log".to_owned(),
            "Starting {profil}, log G7.log".to_owned()
        ]
    );
    assert_eq!(modeles_avec("app.nom", &[]), vec!["JLVI".to_owned()]);
    assert!(modeles_avec("aucune.cle_pareille", &[("x", "1")]).is_empty());
}

/// La langue d'un fil ne change que ce fil, le temps de l'action, et revient même après une panique.
#[test]
fn langue_du_fil_seulement() {
    assert_eq!(langue(), Langue::Francais);
    let dedans = dans_la_langue(Langue::Anglais, || {
        let autre_fil = std::thread::spawn(langue).join().unwrap();
        (langue(), texte("onglet.jouer"), autre_fil)
    });
    assert_eq!(dedans, (Langue::Anglais, "Play".to_owned(), Langue::Francais));
    assert_eq!(langue(), Langue::Francais);
    // Imbriquée, puis interrompue par une panique : la langue d'avant revient à chaque fois.
    dans_la_langue(Langue::Anglais, || {
        dans_la_langue(Langue::Francais, || assert_eq!(texte("onglet.jouer"), "Jouer"));
        assert_eq!(langue(), Langue::Anglais);
        let panique = std::panic::catch_unwind(|| dans_la_langue(Langue::Francais, || panic!("exprès")));
        assert!(panique.is_err());
        assert_eq!(langue(), Langue::Anglais);
    });
    assert_eq!(langue(), Langue::Francais);
}
