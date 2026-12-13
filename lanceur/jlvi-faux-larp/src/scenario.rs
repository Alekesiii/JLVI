//! Lecture et contrôle d'un scénario (`tests\donnees\scenarios\FORMAT.md`).
//!
//! Les contrôles sont ceux de `outils\tester-scenarios.ps1`, avec les mêmes messages : un scénario refusé par le
//! script est refusé par le faux exe (FORMAT.md, par. 7). Un scénario est une donnée : son texte n'est jamais
//! exécuté (règle S12).

use std::fs;
use std::path::Path;

/// Délai maximal d'une ligne : 24 h. Au-delà, c'est une faute de frappe.
pub const DELAI_MAX_MS: u64 = 86_400_000;

/// Écart toléré entre « # durée : » et le dernier délai : la durée est arrondie à 0,1 s.
const TOLERANCE_DUREE_MS: f64 = 100.0;

/// Codes de sortie connus (FORMAT.md, par. 5, d'après `diagnose_exit_code` de vodka).
pub const CODES_CONNUS: &[(u32, &str)] = &[
    (0, "fin normale"),
    (1, "erreur générale de la couche"),
    (78, "carte sans ray tracing DXR"),
    (101, "panique Rust de la couche"),
    (0xC000_0005, "accès mémoire (0xC0000005)"),
    (0x887A_0005, "carte graphique perdue (0x887A0005)"),
    (0x887A_0006, "carte graphique bloquée (0x887A0006)"),
    (0xC000_0409, "arrêt d'urgence (0xC0000409)"),
    (0x8000_0003, "assertion du jeu (0x80000003)"),
    (0xE06D_7363, "exception C++ non traitée (0xE06D7363)"),
];

/// Noms réservés de Windows, refusés dans le chemin d'une directive `ecrire`.
const NOMS_RESERVES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Flux d'un événement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flux {
    /// Sortie standard.
    Sortie,
    /// Sortie d'erreur.
    Erreur,
}

/// Ce que fait une étape du scénario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Écrire une ligne (le jeton `{h}` est remplacé au moment de l'écriture).
    Ligne { flux: Flux, texte: String },
    /// Directive `ecrire` : ajouter une ligne à un fichier du faux jeu.
    Ecrire { chemin: String },
}

/// Une étape : un événement ou une directive, à son délai depuis le démarrage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Etape {
    /// Millisecondes depuis le démarrage du faux processus.
    pub delai_ms: u64,
    /// Numéro de la ligne dans le fichier, à partir de 1.
    pub ligne: usize,
    pub action: Action,
}

/// Scénario contrôlé, prêt à être rejoué.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    pub titre: String,
    /// Étapes dans l'ordre du fichier, délais croissants au sens large.
    pub etapes: Vec<Etape>,
    /// Code de la ligne `exit`, égal au code attendu de l'en-tête.
    pub code_sortie: u32,
}

/// Lit et contrôle un fichier de scénario. En cas de refus, rend la liste des problèmes, en français.
pub fn lire_fichier(chemin: &Path) -> Result<Scenario, Vec<String>> {
    match fs::read(chemin) {
        Ok(octets) => analyser(&octets),
        Err(erreur) => Err(vec![format!("lecture impossible ({erreur})")]),
    }
}

/// Code de sortie en entier non signé 32 bits : décimal (`0`, `78`) ou `0x` suivi de 8 chiffres hexadécimaux.
pub fn lire_code(texte: &str) -> Option<u32> {
    let octets = texte.as_bytes();
    let decimal = !octets.is_empty()
        && octets.len() <= 10
        && octets.iter().all(u8::is_ascii_digit)
        && (octets[0] != b'0' || octets.len() == 1);
    if decimal {
        return texte.parse::<u32>().ok();
    }
    let hexa = octets.len() == 10
        && octets[0] == b'0'
        && (octets[1] == b'x' || octets[1] == b'X')
        && octets[2..].iter().all(u8::is_ascii_hexdigit);
    if hexa {
        return u32::from_str_radix(&texte[2..], 16).ok();
    }
    None
}

/// Code mis en forme comme dans `tester-scenarios.ps1` : décimal sous 256, sinon `0x` et 8 chiffres.
pub fn format_code(code: u32) -> String {
    if code < 256 {
        code.to_string()
    } else {
        format!("0x{code:08X}")
    }
}

fn format_secondes(ms: u64) -> String {
    format!("{:.1}", ms as f64 / 1000.0).replace('.', ",")
}

/// Raison du refus du chemin d'une directive `ecrire`, ou `None` s'il reste dans le faux jeu (FORMAT.md, par. 4).
pub fn refus_chemin_relatif(chemin: &str) -> Option<String> {
    if chemin.trim().is_empty() {
        return Some("chemin vide".into());
    }
    if chemin.starts_with(['\\', '/']) {
        return Some("chemin absolu (commence par une barre)".into());
    }
    if chemin.contains(':') {
        return Some("deux-points interdit (lecteur ou flux de données secondaire)".into());
    }
    if chemin
        .chars()
        .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | '\u{0}'..='\u{1f}'))
    {
        return Some("caractère interdit dans un nom de fichier Windows".into());
    }
    for partie in chemin.split(['\\', '/']) {
        if partie.is_empty() {
            return Some("séparateur doublé ou en fin de chemin".into());
        }
        if partie == ".." || partie == "." {
            return Some(format!(
                "composant « {partie} » interdit : le chemin doit rester dans le faux jeu"
            ));
        }
        if partie.ends_with([' ', '.']) {
            return Some(format!(
                "nom « {partie} » terminé par un espace ou un point (Windows le tronquerait)"
            ));
        }
        let base = partie.split('.').next().unwrap_or_default().to_uppercase();
        if NOMS_RESERVES.contains(&base.as_str()) {
            return Some(format!("nom réservé de Windows « {partie} »"));
        }
    }
    None
}

/// Valeur d'une ligne d'en-tête `# mot : valeur`, ou `None` si la ligne n'est pas cet en-tête.
fn entete<'a>(ligne: &'a str, mots: &[&str], sensible_a_la_casse: bool) -> Option<&'a str> {
    let reste = ligne.strip_prefix('#')?.trim_start();
    let apres_mot = mots.iter().find_map(|mot| {
        let debut = reste.get(..mot.len())?;
        let egal = if sensible_a_la_casse {
            debut == *mot
        } else {
            debut.to_lowercase() == mot.to_lowercase()
        };
        egal.then(|| &reste[mot.len()..])
    })?;
    Some(apres_mot.trim_start().strip_prefix(':')?.trim_start())
}

/// Lit `75,9 s` (ou `75.9 s`) en tête de la valeur : nombre, espaces facultatifs, `s` puis fin de mot.
fn lire_duree(valeur: &str) -> Option<f64> {
    let fin_entier = valeur.find(|c: char| !c.is_ascii_digit()).unwrap_or(valeur.len());
    if fin_entier == 0 {
        return None;
    }
    let mut fin = fin_entier;
    let reste = &valeur[fin_entier..];
    if let Some(decimales) = reste.strip_prefix([',', '.']) {
        let n = decimales.find(|c: char| !c.is_ascii_digit()).unwrap_or(decimales.len());
        if n > 0 {
            fin = fin_entier + 1 + n;
        }
    }
    let apres = valeur[fin..].trim_start().strip_prefix('s')?;
    if apres.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    valeur[..fin].replace(',', ".").parse().ok()
}

/// Contrôle un scénario déjà lu en octets. En cas de refus, rend la liste des problèmes, en français.
pub fn analyser(octets: &[u8]) -> Result<Scenario, Vec<String>> {
    let octets = octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(octets);
    let Ok(texte) = std::str::from_utf8(octets) else {
        return Err(vec!["le fichier n'est pas en UTF-8 valide".into()]);
    };

    let mut problemes: Vec<String> = Vec::new();
    let mut etapes: Vec<Etape> = Vec::new();
    let mut titre: Option<String> = None;
    let mut code_attendu: Option<u32> = None;
    let mut code_attendu_vu = false;
    let mut duree: Option<f64> = None;
    let mut delai_precedent: Option<u64> = None;
    let mut evenements = 0usize;
    let (mut ligne_exit, mut nb_exit, mut ligne_apres_exit) = (0usize, 0usize, 0usize);
    let mut code_sortie: Option<u32> = None;

    for (indice, brute) in texte.split('\n').enumerate() {
        let n = indice + 1;
        let ligne = brute.trim_end_matches('\r');

        if ligne.trim().is_empty() {
            continue;
        }

        if ligne.starts_with('#') {
            if let Some(valeur) = entete(ligne, &["titre"], false)
                && !valeur.is_empty()
            {
                titre = Some(valeur.trim_end().to_owned());
            }
            if let Some(valeur) = entete(ligne, &["code attendu"], true)
                && let Some(mot) = valeur.split_whitespace().next()
            {
                code_attendu_vu = true;
                code_attendu = lire_code(mot);
                if code_attendu.is_none() {
                    problemes.push(format!("ligne {n} : code attendu illisible « {mot} »"));
                }
            }
            match entete(ligne, &["durée", "duree"], true).and_then(lire_duree) {
                Some(valeur) => duree = Some(valeur),
                None => {
                    if entete(ligne, &["durée", "duree"], false).is_some() {
                        problemes.push(format!(
                            "ligne {n} : durée illisible (attendu par exemple « # durée : 75,9 s »)"
                        ));
                    }
                }
            }
            continue;
        }

        if nb_exit > 0 && ligne_apres_exit == 0 {
            ligne_apres_exit = n;
        }

        if ligne
            .chars()
            .any(|c| matches!(c, '\u{0}'..='\u{8}' | '\u{b}'..='\u{1a}' | '\u{1c}'..='\u{1f}'))
        {
            problemes.push(format!(
                "ligne {n} : caractère de contrôle interdit (seuls la tabulation et ESC sont permis)"
            ));
            continue;
        }

        if let Some(texte_code) = ligne.strip_prefix("exit\t") {
            nb_exit += 1;
            if nb_exit == 1 {
                ligne_exit = n;
            } else {
                problemes.push(format!(
                    "ligne {n} : ligne exit en double (première à la ligne {ligne_exit})"
                ));
            }
            match lire_code(texte_code) {
                None => problemes.push(format!(
                    "ligne {n} : code de sortie mal écrit « {texte_code} » (décimal, ou 0x suivi de 8 chiffres hexadécimaux)"
                )),
                Some(code) if !CODES_CONNUS.iter().any(|(connu, _)| *connu == code) => problemes.push(format!(
                    "ligne {n} : code de sortie inconnu {} (codes connus : voir FORMAT.md)",
                    format_code(code)
                )),
                Some(code) => {
                    if nb_exit == 1 {
                        code_sortie = Some(code);
                    }
                }
            }
            continue;
        }
        if let Some(apres) = ligne.strip_prefix("exit")
            && !apres.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            problemes.push(format!(
                "ligne {n} : ligne exit mal formée (attendu « exit<TAB>code », en minuscules, séparé par une tabulation)"
            ));
            continue;
        }

        let fin_chiffres = ligne.find(|c: char| !c.is_ascii_digit()).unwrap_or(ligne.len());
        let morceaux = (fin_chiffres > 0)
            .then(|| ligne[fin_chiffres..].strip_prefix('\t'))
            .flatten()
            .and_then(|reste| reste.split_once('\t'));
        let Some((flux, reste)) = morceaux else {
            if fin_chiffres > 0 && ligne[fin_chiffres..].starts_with(' ') {
                problemes.push(format!("ligne {n} : séparateur attendu : tabulation, pas espace"));
            } else {
                problemes.push(format!(
                    "ligne {n} : ligne mal formée (attendu « délai_ms<TAB>flux<TAB>texte », un commentaire # ou « exit<TAB>code »)"
                ));
            }
            continue;
        };

        let texte_delai = &ligne[..fin_chiffres];
        let delai = match texte_delai.parse::<u64>() {
            Ok(delai) if texte_delai.len() <= 9 && delai <= DELAI_MAX_MS => delai,
            _ => {
                problemes.push(format!(
                    "ligne {n} : délai hors limites « {texte_delai} » (0 à {DELAI_MAX_MS} ms)"
                ));
                continue;
            }
        };
        if let Some(precedent) = delai_precedent
            && delai < precedent
        {
            problemes.push(format!(
                "ligne {n} : délai {delai} ms inférieur au précédent ({precedent} ms) : les délais comptent depuis le démarrage et ne reculent jamais"
            ));
        }
        if delai_precedent.is_none_or(|precedent| delai > precedent) {
            delai_precedent = Some(delai);
        }

        let action = match flux {
            "sortie" => Action::Ligne {
                flux: Flux::Sortie,
                texte: reste.to_owned(),
            },
            "erreur" => Action::Ligne {
                flux: Flux::Erreur,
                texte: reste.to_owned(),
            },
            "ecrire" => {
                if let Some(raison) = refus_chemin_relatif(reste) {
                    problemes.push(format!("ligne {n} : directive ecrire refusée : {raison}"));
                }
                Action::Ecrire {
                    chemin: reste.to_owned(),
                }
            }
            _ => {
                problemes.push(format!(
                    "ligne {n} : flux inconnu « {flux} » (attendu sortie, erreur ou la directive ecrire)"
                ));
                continue;
            }
        };
        if matches!(action, Action::Ligne { .. }) {
            evenements += 1;
        }
        etapes.push(Etape {
            delai_ms: delai,
            ligne: n,
            action,
        });
    }

    let dernier_delai = delai_precedent.unwrap_or(0);

    if titre.is_none() {
        problemes.push("en-tête : ligne « # titre : … » absente".into());
    }
    if !code_attendu_vu {
        problemes.push("en-tête : ligne « # code attendu : … » absente".into());
    }
    if duree.is_none() {
        problemes.push("en-tête : ligne « # durée : … s » absente".into());
    }
    if evenements == 0 {
        problemes.push("aucun événement (ligne sortie ou erreur)".into());
    }
    if nb_exit == 0 {
        problemes.push("ligne « exit<TAB>code » absente (elle doit être la dernière)".into());
    } else if ligne_apres_exit > 0 {
        problemes.push(format!(
            "ligne {ligne_apres_exit} : ligne après exit (exit doit être la dernière ligne hors commentaires)"
        ));
    }
    if let (Some(attendu), Some(code)) = (code_attendu, code_sortie)
        && attendu != code
    {
        problemes.push(format!(
            "en-tête : code attendu {} différent de la ligne exit ({})",
            format_code(attendu),
            format_code(code)
        ));
    }
    if let Some(duree) = duree
        && (duree * 1000.0 - dernier_delai as f64).abs() > TOLERANCE_DUREE_MS
    {
        problemes.push(format!(
            "en-tête : durée {} s différente du dernier délai ({} s)",
            format!("{duree:.1}").replace('.', ","),
            format_secondes(dernier_delai)
        ));
    }

    match (problemes.is_empty(), titre, code_sortie) {
        (true, Some(titre), Some(code_sortie)) => Ok(Scenario {
            titre,
            etapes,
            code_sortie,
        }),
        _ => {
            if problemes.is_empty() {
                problemes.push("scénario incomplet".into());
            }
            Err(problemes)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const ENTETE: &str = "# titre : essai\n# code attendu : 0\n# durée : 0,1 s\n";

    fn dossier_des_scenarios() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/donnees/scenarios")
    }

    fn problemes(texte: &str) -> Vec<String> {
        analyser(texte.as_bytes()).expect_err("le scénario devait être refusé")
    }

    fn contient(liste: &[String], morceau: &str) -> bool {
        liste.iter().any(|probleme| probleme.contains(morceau))
    }

    #[test]
    fn tous_les_scenarios_du_depot_sont_acceptes() {
        let mut lus = 0;
        for entree in fs::read_dir(dossier_des_scenarios()).expect("dossier des scénarios") {
            let chemin = entree.expect("entrée").path();
            if chemin.extension().is_some_and(|ext| ext == "txt") {
                let scenario = lire_fichier(&chemin).unwrap_or_else(|p| panic!("{} refusé : {p:?}", chemin.display()));
                assert!(!scenario.etapes.is_empty());
                lus += 1;
            }
        }
        assert!(lus >= 8, "seulement {lus} scénarios lus");
    }

    #[test]
    fn details_des_scenarios_connus() {
        let s01 = lire_fichier(&dossier_des_scenarios().join("01-demarrage-normal.txt")).unwrap();
        assert_eq!(s01.titre, "Démarrage normal jusqu'au monde");
        assert_eq!(s01.code_sortie, 0);
        assert_eq!(s01.etapes.last().unwrap().delai_ms, 75_946);
        assert!(
            s01.etapes
                .iter()
                .all(|e| matches!(e.action, Action::Ligne { flux: Flux::Erreur, .. }))
        );

        let s04 = lire_fichier(&dossier_des_scenarios().join("04-plantage-acces-memoire.txt")).unwrap();
        assert_eq!(s04.code_sortie, 0xC000_0005);

        let s06 = lire_fichier(&dossier_des_scenarios().join("06-ecriture-dossier-jeu.txt")).unwrap();
        let chemins: Vec<&str> = s06
            .etapes
            .iter()
            .filter_map(|e| match &e.action {
                Action::Ecrire { chemin } => Some(chemin.as_str()),
                Action::Ligne { .. } => None,
            })
            .collect();
        assert_eq!(chemins, ["MicrosoftGame.config", "jlvi-faux-intrus.dll"]);
    }

    #[test]
    fn scenario_minimal_avec_bom_et_crlf() {
        let texte = format!(
            "\u{feff}{}0\tsortie\tPROGRESS 0/1\r\n100\terreur\t{{h}}\t{{}} fin\r\nexit\t0x887a0005\r\n",
            ENTETE
                .replace("code attendu : 0", "code attendu : 0x887A0005")
                .replace('\n', "\r\n")
        );
        let s = analyser(texte.as_bytes()).unwrap();
        assert_eq!(s.code_sortie, 0x887A_0005);
        assert_eq!(
            s.etapes,
            [
                Etape {
                    delai_ms: 0,
                    ligne: 4,
                    action: Action::Ligne {
                        flux: Flux::Sortie,
                        texte: "PROGRESS 0/1".into()
                    }
                },
                Etape {
                    delai_ms: 100,
                    ligne: 5,
                    action: Action::Ligne {
                        flux: Flux::Erreur,
                        texte: "{h}\t{} fin".into()
                    }
                },
            ]
        );
    }

    #[test]
    fn lignes_mal_formees() {
        assert!(contient(
            &problemes(&format!("{ENTETE}0 erreur texte\nexit\t0\n")),
            "tabulation, pas espace"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\tecran\ttexte\nexit\t0\n")),
            "flux inconnu « ecran »"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}50\terreur\ta\n10\terreur\tb\nexit\t0\n")),
            "inférieur au précédent"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\terreur\ta\u{7}\nexit\t0\n")),
            "caractère de contrôle"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}1234567890\terreur\ta\nexit\t0\n")),
            "délai hors limites"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\terreur\ta\nexit\t0\n100\terreur\tb\n")),
            "ligne après exit"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\terreur\ta\nexit 0\n")),
            "ligne exit mal formée"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\terreur\ta\nexit\t42\n")),
            "code de sortie inconnu 42"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\terreur\ta\nexit\t0xC05\n")),
            "code de sortie mal écrit"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\terreur\ta\nexit\t1\n")),
            "différent de la ligne exit"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\terreur\ta\n")),
            "absente (elle doit être la dernière)"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}0\tecrire\tx.txt\nexit\t0\n")),
            "aucun événement"
        ));
        assert!(contient(
            &problemes(&format!("{ENTETE}5000\terreur\ta\nexit\t0\n")),
            "durée 0,1 s différente du dernier délai (5,0 s)"
        ));
        assert!(contient(
            &problemes("0\terreur\ta\nexit\t0\n"),
            "« # titre : … » absente"
        ));
        assert!(contient(
            &problemes(&ENTETE.replace("0,1 s", "bientôt")),
            "durée illisible"
        ));
        assert_eq!(
            analyser(&[0xC3, 0x28]).unwrap_err(),
            ["le fichier n'est pas en UTF-8 valide"]
        );
    }

    #[test]
    fn chemins_de_ecrire() {
        for bon in [
            "MicrosoftGame.config",
            "jlvi-faux-intrus.dll",
            "sous/dossier\\fichier.txt",
            "CONSOLE.txt",
            ".jlvi",
        ] {
            assert_eq!(refus_chemin_relatif(bon), None, "{bon}");
        }
        for (mauvais, raison) in [
            ("", "chemin vide"),
            ("   ", "chemin vide"),
            ("\\Windows\\x.dll", "chemin absolu"),
            ("/x", "chemin absolu"),
            ("C:\\x", "deux-points"),
            ("a:flux", "deux-points"),
            ("a<b", "caractère interdit"),
            ("a\u{1}b", "caractère interdit"),
            ("..\\dehors.txt", "« .. » interdit"),
            ("sous/../../dehors.txt", "« .. » interdit"),
            ("./x", "« . » interdit"),
            ("a\\\\b", "séparateur doublé"),
            ("a/", "séparateur doublé"),
            ("nom.", "terminé par un espace ou un point"),
            ("nom ", "terminé par un espace ou un point"),
            ("CON", "nom réservé"),
            ("sous/nul.txt", "nom réservé"),
            ("Com1.log", "nom réservé"),
        ] {
            let refus = refus_chemin_relatif(mauvais).unwrap_or_else(|| panic!("{mauvais:?} accepté"));
            assert!(refus.contains(raison), "{mauvais:?} : {refus}");
        }
        assert!(contient(
            &problemes(&format!("{ENTETE}0\terreur\ta\n10\tecrire\t..\\x\nexit\t0\n")),
            "directive ecrire refusée"
        ));
    }

    #[test]
    fn codes() {
        assert_eq!(lire_code("0"), Some(0));
        assert_eq!(lire_code("4294967295"), Some(u32::MAX));
        assert_eq!(lire_code("4294967296"), None);
        assert_eq!(lire_code("078"), None);
        assert_eq!(lire_code("0xc0000005"), Some(0xC000_0005));
        assert_eq!(lire_code("0XC0000005"), Some(0xC000_0005));
        assert_eq!(lire_code("0x5"), None);
        assert_eq!(lire_code("-1"), None);
        assert_eq!(format_code(101), "101");
        assert_eq!(format_code(0xC000_0005), "0xC0000005");
    }
}
