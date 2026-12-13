//! Tests de `jlvi-faux-larp.exe` lancé comme un vrai processus, avec les scénarios du dépôt.
//!
//! Tout se passe dans des dossiers temporaires de `%TEMP%` : aucun test ne touche au vrai jeu ni à une vraie couche.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MARQUEUR: &str = ".jlvi-faux-jeu";

fn scenario_du_depot(nom: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/donnees/scenarios")
        .join(nom)
}

fn faux_larp(scenario: &Path, vitesse: &str, arguments: &[PathBuf]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jlvi-faux-larp"))
        .arg("--faux-scenario")
        .arg(scenario)
        .args(["--faux-vitesse", vitesse])
        .args(arguments)
        .env_remove("JLVI_FAUX_SCENARIO")
        .env_remove("JLVI_FAUX_VITESSE")
        .output()
        .expect("jlvi-faux-larp doit se lancer")
}

/// Arguments de la vraie couche pour un jeu : `run <jeu>\game_scarlett_master.exe --execute`.
fn arguments_run(jeu: &Path) -> Vec<PathBuf> {
    vec![
        PathBuf::from("run"),
        jeu.join("game_scarlett_master.exe"),
        PathBuf::from("--execute"),
    ]
}

fn code_u32(sortie: &Output) -> u32 {
    sortie.status.code().expect("code de sortie") as u32
}

fn texte(octets: &[u8]) -> String {
    String::from_utf8(octets.to_vec()).expect("sortie en UTF-8")
}

/// Dossier temporaire supprimé à la fin du test (les jonctions sont retirées sans suivre leur cible).
struct Temporaire(PathBuf);

impl Temporaire {
    fn nouveau(nom: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let chemin = std::env::temp_dir().join(format!("jlvi-faux-larp-t-{nom}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Lignes attendues d'un scénario (flux, délai, texte), relues ici indépendamment de la bibliothèque.
fn lignes_attendues(scenario: &Path) -> (Vec<(String, u64, String)>, String) {
    let contenu = fs::read_to_string(scenario).unwrap();
    let mut lignes = Vec::new();
    let mut code = String::new();
    for ligne in contenu.lines() {
        if ligne.trim().is_empty() || ligne.starts_with('#') {
            continue;
        }
        if let Some(valeur) = ligne.strip_prefix("exit\t") {
            code = valeur.to_owned();
            continue;
        }
        let mut morceaux = ligne.splitn(3, '\t');
        let delai: u64 = morceaux.next().unwrap().parse().unwrap();
        let flux = morceaux.next().unwrap().to_owned();
        let texte = morceaux.next().unwrap().to_owned();
        lignes.push((flux, delai, texte));
    }
    (lignes, code)
}

/// Microsecondes depuis 1970 d'un horodatage `AAAA-MM-JJTHH:MM:SS.ffffffZ`.
fn lire_horodatage(texte: &str) -> i64 {
    let octets = texte.as_bytes();
    assert_eq!(octets.len(), 27, "horodatage mal formé : {texte}");
    for (position, attendu) in [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'.'),
        (26, b'Z'),
    ] {
        assert_eq!(octets[position], attendu, "horodatage mal formé : {texte}");
    }
    let nombre = |debut: usize, fin: usize| -> i64 { texte[debut..fin].parse().expect(texte) };
    let (annee, mois, jour) = (nombre(0, 4), nombre(5, 7), nombre(8, 10));
    // Jours depuis 1970 (algorithme de Howard Hinnant, days_from_civil).
    let a = if mois <= 2 { annee - 1 } else { annee };
    let ere = a.div_euclid(400);
    let annee_de_l_ere = a - ere * 400;
    let jour_de_l_annee = (153 * (if mois > 2 { mois - 3 } else { mois + 9 }) + 2) / 5 + jour - 1;
    let jour_de_l_ere = annee_de_l_ere * 365 + annee_de_l_ere / 4 - annee_de_l_ere / 100 + jour_de_l_annee;
    let jours = ere * 146_097 + jour_de_l_ere - 719_468;
    let secondes = jours * 86_400 + nombre(11, 13) * 3600 + nombre(14, 16) * 60 + nombre(17, 19);
    secondes * 1_000_000 + nombre(20, 26)
}

#[test]
fn rejoue_01_demarrage_normal_en_accelere() {
    let chemin = scenario_du_depot("01-demarrage-normal.txt");
    let (attendues, code) = lignes_attendues(&chemin);
    assert_eq!(code, "0");
    assert!(attendues.iter().all(|(flux, _, _)| flux == "erreur"));

    let debut = Instant::now();
    let sortie = faux_larp(&chemin, "1000", &[]);
    let duree = debut.elapsed();

    assert_eq!(sortie.status.code(), Some(0), "erreur : {}", texte(&sortie.stderr));
    assert!(sortie.stdout.is_empty(), "rien n'est attendu sur la sortie standard");
    // 75 946 ms de scénario divisés par 1000 : au moins 75 ms, et bien moins que le temps réel.
    assert!(duree >= Duration::from_millis(75), "rejeu trop rapide : {duree:?}");
    assert!(duree < Duration::from_secs(30), "rejeu trop lent : {duree:?}");

    let erreur = texte(&sortie.stderr);
    let lues: Vec<&str> = erreur.split_terminator('\n').collect();
    assert_eq!(lues.len(), attendues.len());
    let mut origine: Option<i64> = None;
    for ((_, delai, modele), lue) in attendues.iter().zip(&lues) {
        let (avant, apres) = modele.split_once("{h}").expect("chaque ligne de 01 commence par {h}");
        assert!(avant.is_empty());
        assert!(lue.ends_with(apres), "ligne inattendue : {lue}");
        let instant = lire_horodatage(&lue[..lue.len() - apres.len()]);
        let origine = *origine.get_or_insert(instant - *delai as i64 * 1000);
        assert_eq!(instant - origine, *delai as i64 * 1000, "horodatage décalé : {lue}");
    }
    assert!(lues[20].ends_with("listed=87581 queued=87581 quad_mask_variants=174 without_a_stored_shader=0 ms=1928"));
}

#[test]
fn code_de_sortie_d_un_plantage() {
    let sortie = faux_larp(&scenario_du_depot("04-plantage-acces-memoire.txt"), "1000", &[]);
    assert_eq!(code_u32(&sortie), 0xC000_0005);
    assert!(texte(&sortie.stderr).contains("larp: unhandled exception 0xc0000005"));
}

#[test]
fn rejoue_06_dans_un_faux_jeu_marque() {
    let racine = Temporaire::nouveau("06");
    let jeu = racine.0.join("faux-jeu");
    fs::create_dir(&jeu).unwrap();
    fs::write(jeu.join(MARQUEUR), "").unwrap();
    fs::write(jeu.join("MicrosoftGame.config"), "<Game/>\r\n").unwrap();

    let sortie = faux_larp(
        &scenario_du_depot("06-ecriture-dossier-jeu.txt"),
        "1000",
        &arguments_run(&jeu),
    );

    assert_eq!(sortie.status.code(), Some(0));
    assert!(
        !texte(&sortie.stderr).contains("écriture refusée"),
        "{}",
        texte(&sortie.stderr)
    );
    assert_eq!(
        fs::read_to_string(jeu.join("MicrosoftGame.config")).unwrap(),
        "<Game/>\r\njlvi-faux-larp : écriture de test (délai 30500 ms)\n"
    );
    assert_eq!(
        fs::read_to_string(jeu.join("jlvi-faux-intrus.dll")).unwrap(),
        "jlvi-faux-larp : écriture de test (délai 30501 ms)\n"
    );
}

#[test]
fn ecrire_ne_fait_rien_sans_marqueur() {
    let racine = Temporaire::nouveau("sans-marqueur");
    let jeu = racine.0.join("faux-jeu");
    fs::create_dir(&jeu).unwrap();

    let sortie = faux_larp(
        &scenario_du_depot("06-ecriture-dossier-jeu.txt"),
        "1000",
        &arguments_run(&jeu),
    );

    assert_eq!(sortie.status.code(), Some(0));
    let refus: Vec<String> = texte(&sortie.stderr)
        .lines()
        .filter(|ligne| ligne.starts_with("jlvi-faux-larp: écriture refusée : marqueur .jlvi-faux-jeu absent"))
        .map(str::to_owned)
        .collect();
    assert_eq!(refus.len(), 2);
    assert_eq!(fs::read_dir(&jeu).unwrap().count(), 0, "rien ne doit être écrit");
}

#[test]
fn scenario_refuse_avec_le_code_1() {
    let racine = Temporaire::nouveau("refuse");
    let jeu = racine.0.join("faux-jeu");
    fs::create_dir(&jeu).unwrap();
    fs::write(jeu.join(MARQUEUR), "").unwrap();
    let scenario = racine.0.join("mauvais.txt");
    fs::write(
        &scenario,
        "# titre : mauvais\n# code attendu : 0\n# durée : 0,0 s\n0\terreur\ta\n10\tecrire\t..\\dehors.txt\nexit\t0\n",
    )
    .unwrap();

    let sortie = faux_larp(&scenario, "1", &arguments_run(&jeu));

    assert_eq!(sortie.status.code(), Some(1));
    assert!(sortie.stdout.is_empty());
    let erreur = texte(&sortie.stderr);
    assert!(erreur.starts_with("jlvi-faux-larp: scénario refusé ("), "{erreur}");
    assert!(
        erreur.contains("ligne 5 : directive ecrire refusée : composant « .. » interdit"),
        "{erreur}"
    );
    assert!(!racine.0.join("dehors.txt").exists());

    let sans_scenario = Command::new(env!("CARGO_BIN_EXE_jlvi-faux-larp"))
        .env_remove("JLVI_FAUX_SCENARIO")
        .output()
        .unwrap();
    assert_eq!(sans_scenario.status.code(), Some(1));
    assert!(texte(&sans_scenario.stderr).contains("aucun scénario"));
}

/// Le chemin passe la relecture du scénario (il est relatif et sans `..`), mais une jonction placée dans le faux
/// jeu le mène dehors : le chemin final doit être refusé, et rien ne doit être écrit hors du faux jeu.
#[cfg(windows)]
#[test]
fn ecrire_refuse_un_chemin_final_qui_sort_du_faux_jeu() {
    let racine = Temporaire::nouveau("jonction");
    let jeu = racine.0.join("faux-jeu");
    let dehors = racine.0.join("dehors");
    fs::create_dir(&jeu).unwrap();
    fs::create_dir(&dehors).unwrap();
    fs::write(jeu.join(MARQUEUR), "").unwrap();
    let jonction = jeu.join("sortie");
    jonction::creer(&jonction, &dehors).expect("création de la jonction (sans administrateur)");
    assert_eq!(fs::canonicalize(&jonction).unwrap(), fs::canonicalize(&dehors).unwrap());

    let scenario = racine.0.join("jonction.txt");
    fs::write(
        &scenario,
        "# titre : jonction qui sort du faux jeu\n# code attendu : 0\n# durée : 0,0 s\n\
         0\terreur\tdébut\n\
         10\tecrire\tsortie\\intrus.txt\n\
         11\tecrire\tsortie/intrus.dll\n\
         12\tecrire\tsortie\n\
         15\tecrire\tautorise.txt\n\
         20\terreur\tfin\n\
         exit\t0\n",
    )
    .unwrap();

    let sortie = faux_larp(&scenario, "10", &arguments_run(&jeu));

    let erreur = texte(&sortie.stderr);
    assert_eq!(sortie.status.code(), Some(0), "{erreur}");
    let lignes: Vec<&str> = erreur.lines().collect();
    assert_eq!(lignes.len(), 5, "{erreur}");
    assert_eq!(lignes[0], "début");
    assert!(
        lignes[1].starts_with("jlvi-faux-larp: écriture refusée : le chemin final sort du faux jeu"),
        "{erreur}"
    );
    assert!(
        lignes[2].starts_with("jlvi-faux-larp: écriture refusée : le chemin final sort du faux jeu"),
        "{erreur}"
    );
    assert!(
        lignes[3].starts_with("jlvi-faux-larp: écriture refusée : lien ou jonction refusé"),
        "{erreur}"
    );
    assert_eq!(lignes[4], "fin");
    assert_eq!(
        fs::read_dir(&dehors).unwrap().count(),
        0,
        "rien ne doit être écrit hors du faux jeu"
    );
    assert_eq!(
        fs::read_to_string(jeu.join("autorise.txt")).unwrap(),
        "jlvi-faux-larp : écriture de test (délai 15 ms)\n"
    );

    fs::remove_dir(&jonction).unwrap();
    assert!(dehors.is_dir(), "retirer la jonction ne touche pas sa cible");
}

/// Création d'une jonction (point de montage) sans administrateur, par `FSCTL_SET_REPARSE_POINT`.
#[cfg(windows)]
mod jonction {
    use std::fs;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    /// Crée le dossier `lien`, puis en fait une jonction vers `cible` (qui doit exister).
    pub fn creer(lien: &Path, cible: &Path) -> io::Result<()> {
        let cible = fs::canonicalize(cible)?;
        let cible = cible.to_string_lossy();
        let cible = cible.strip_prefix(r"\\?\").unwrap_or(&cible);
        let substitut: Vec<u16> = format!(r"\??\{cible}").encode_utf16().collect();
        let affiche: Vec<u16> = cible.encode_utf16().collect();

        // REPARSE_DATA_BUFFER, variante MountPointReparseBuffer.
        let noms: Vec<u16> = substitut
            .iter()
            .chain(&[0])
            .chain(&affiche)
            .chain(&[0])
            .copied()
            .collect();
        let taille = |n: usize| u16::try_from(n).expect("chemin trop long pour une jonction");
        let mut tampon: Vec<u8> = Vec::new();
        tampon.extend(IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
        tampon.extend(taille(8 + noms.len() * 2).to_le_bytes());
        tampon.extend(0u16.to_le_bytes());
        tampon.extend(0u16.to_le_bytes());
        tampon.extend(taille(substitut.len() * 2).to_le_bytes());
        tampon.extend(taille((substitut.len() + 1) * 2).to_le_bytes());
        tampon.extend(taille(affiche.len() * 2).to_le_bytes());
        for unite in noms {
            tampon.extend(unite.to_le_bytes());
        }

        fs::create_dir(lien)?;
        let nom: Vec<u16> = lien.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `nom` est une chaîne large terminée par zéro, vivante pendant l'appel ; pas d'attributs de
        // sécurité ni de modèle.
        let poignee = unsafe {
            CreateFileW(
                nom.as_ptr(),
                GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if poignee == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut rendus = 0u32;
        // SAFETY: `poignee` est valide ; `tampon` vit pendant l'appel et sa taille est exacte ; appel synchrone.
        let reussi = unsafe {
            DeviceIoControl(
                poignee,
                FSCTL_SET_REPARSE_POINT,
                tampon.as_ptr().cast(),
                u32::try_from(tampon.len()).expect("tampon de jonction"),
                ptr::null_mut(),
                0,
                &mut rendus,
                ptr::null_mut(),
            )
        };
        let erreur = io::Error::last_os_error();
        // SAFETY: `poignee` vient de CreateFileW et n'est fermée qu'ici.
        unsafe { CloseHandle(poignee) };
        if reussi == 0 { Err(erreur) } else { Ok(()) }
    }
}
