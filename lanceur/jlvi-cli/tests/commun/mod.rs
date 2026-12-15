//! Outils communs aux tests de bout en bout de `jlvi-launcher.exe`.
//!
//! Une [`Installation`] est complète et vit dans un dossier temporaire de `%TEMP%`, retiré à la fin du test : racine
//! de JLVI avec son `jlvi.json` (drapeau du banc pointé vers un fichier absent du dossier temporaire), faux jeu
//! marqué `.jlvi-faux-jeu`, faux paquet dont l'exe est `jlvi-faux-larp` copié sous un nom neutre
//! (`bin\couche-factice.exe`, qui ne ressemble ni à `larp.exe` ni à un autre processus que surveillent les gardes ou
//! le banc), et source des sauvegardes. Aucun test ne lance le vrai jeu, `jlvi.exe` ni une vraie couche.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use jlvi_cli::{Systeme, executer};
use jlvi_core::empreintes;
use jlvi_core::gardes;

/// Nom du profil de test.
pub const PROFIL: &str = "TEST";
/// Exe du faux paquet, relatif au paquet.
#[cfg(windows)]
pub const EXE_DU_PAQUET: &str = r"bin\couche-factice.exe";
/// Sous Linux, le même chemin avec une barre oblique.
#[cfg(not(windows))]
pub const EXE_DU_PAQUET: &str = "bin/couche-factice.exe";
/// Marqueur sans lequel `jlvi-faux-larp` n'écrit rien dans le faux jeu.
const MARQUEUR_FAUX_JEU: &str = ".jlvi-faux-jeu";

/// `target\debug\jlvi-faux-larp.exe`, construit par `cargo test --workspace` (tests de `jlvi-faux-larp`).
pub fn faux_larp() -> PathBuf {
    let test = std::env::current_exe().expect("exe du test");
    let debug = test
        .parent()
        .and_then(Path::parent)
        .expect("le test tourne dans target\\debug\\deps");
    let exe = debug.join(format!("jlvi-faux-larp{}", std::env::consts::EXE_SUFFIX));
    assert!(
        exe.is_file(),
        "{} absent : lance cargo test --workspace (ou cargo build -p jlvi-faux-larp)",
        exe.display()
    );
    exe
}

/// Scénario du dépôt (`tests\donnees\scenarios`).
pub fn scenario(nom: &str) -> PathBuf {
    let chemin = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("donnees")
        .join("scenarios")
        .join(nom);
    assert!(chemin.is_file(), "scénario absent : {}", chemin.display());
    chemin
}

/// Journal de bilan du dépôt (`tests\donnees\bilan`).
pub fn journal_de_bilan(nom: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("donnees")
        .join("bilan")
        .join(nom)
}

/// Nom de verrou de partie propre à l'appel, pour un test sans [`Installation`] (les tests jouent en parallèle ; le
/// vrai est `Local\JLVI.Partie`).
pub fn verrou_unique() -> String {
    static COMPTEUR: AtomicU64 = AtomicU64::new(0);
    format!(
        r"Local\JLVI.Partie.test-{}-{}",
        std::process::id(),
        COMPTEUR.fetch_add(1, Ordering::Relaxed)
    )
}

/// Texte JSON d'une chaîne (barres obliques inverses et guillemets échappés).
pub fn json(texte: &str) -> String {
    format!("\"{}\"", texte.replace('\\', "\\\\").replace('"', "\\\""))
}

fn json_chemin(chemin: &Path) -> String {
    json(&chemin.display().to_string())
}

/// Réglages du profil de test.
#[derive(Debug, Clone)]
pub struct ReglagesProfil {
    /// Scénario rejoué par le faux paquet (nom dans `tests\donnees\scenarios`).
    pub scenario: String,
    /// Empreinte SHA-256 attendue de l'exe ; `None` : celle de la copie du faux paquet.
    pub sha256: Option<String>,
    /// Seuil du contrôle « shaders prêts » ; 0 le désactive.
    pub pipelines_minimum: u64,
    /// Profil sans le champ `sha256` : seulement les 16 premiers caractères (`sha256_debut`).
    pub sans_sha256_complet: bool,
    /// Dossier du paquet ; `None` : celui de l'installation.
    pub paquet: Option<PathBuf>,
    /// Champ `donnees` ; `None` : `{racine}\donnees\{nom}`.
    pub donnees: Option<PathBuf>,
    /// Champ `cache` ; `None` : `{racine}\cache\{nom}`.
    pub cache: Option<PathBuf>,
    /// Champ `dossier_de_travail` ; `None` : absent (`{travail}`).
    pub dossier_de_travail: Option<PathBuf>,
    /// Variables ajoutées après celles du profil de test, valeurs telles quelles (jetons permis).
    pub variables: Vec<(String, String)>,
    /// Champ `code_tiers` à `true` : le profil autorise les variables de code tiers (S5).
    pub code_tiers: bool,
}

impl ReglagesProfil {
    pub fn scenario(nom: &str) -> Self {
        Self {
            scenario: nom.to_owned(),
            sha256: None,
            pipelines_minimum: 0,
            sans_sha256_complet: false,
            paquet: None,
            donnees: None,
            cache: None,
            dossier_de_travail: None,
            variables: Vec::new(),
            code_tiers: false,
        }
    }
}

/// Installation complète dans un dossier temporaire, retirée à la fin du test.
pub struct Installation {
    pub dossier: PathBuf,
    pub racine: PathBuf,
    pub config: PathBuf,
    pub jeu: PathBuf,
    pub paquet: PathBuf,
    pub source: PathBuf,
    /// SHA-256 complet de l'exe du faux paquet.
    pub sha: String,
    /// Nom du verrou de partie de cette installation : les tests jouent en parallèle, chacun avec le sien (le vrai
    /// est `Local\JLVI.Partie`).
    pub verrou: String,
}

impl Installation {
    pub fn nouvelle(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let dossier = std::env::temp_dir().join(format!("jlvi-t20-{nom}-{}-{rang}-{nanos}", std::process::id()));
        let racine = dossier.join("racine");
        let jeu = dossier.join("jeu");
        let paquet = dossier.join("paquet");
        let source = dossier.join("vraies-sauvegardes");
        for sous_dossier in [
            racine.join("profils"),
            jeu.clone(),
            paquet.join("bin"),
            source.join("7952987A"),
        ] {
            fs::create_dir_all(&sous_dossier).unwrap();
        }
        fs::write(jeu.join(MARQUEUR_FAUX_JEU), "").unwrap();
        fs::write(jeu.join("game_scarlett_master.exe"), "faux jeu").unwrap();
        fs::write(jeu.join("MicrosoftGame.config"), "<Game/>\n").unwrap();
        // Archives indispensables du jeu, vérifiées par la garde des archives (larp-amd #1029).
        fs::write(jeu.join("appdata0.rpf"), "RPF7 fausse archive").unwrap();
        let ttdb = jeu.join("data").join("ttdb").join("graphics");
        fs::create_dir_all(&ttdb).unwrap();
        fs::write(ttdb.join("ttdb_graphics.ttpf"), "fausse archive").unwrap();
        fs::write(source.join("7952987A").join("settings.ini"), "upscaler=dlss\n").unwrap();
        fs::write(source.join("7952987A").join("sauvegarde.bin"), [1u8, 2, 3, 4]).unwrap();
        let exe = paquet.join(EXE_DU_PAQUET);
        fs::copy(faux_larp(), &exe).unwrap();
        let sha = empreintes::empreinte_fichier(&exe).unwrap().complete();
        let config = racine.join("jlvi.json");
        let drapeau = dossier.join("aucune-serie-du-banc.flag");
        fs::write(
            &config,
            format!(
                "{{\n  \"format\": 1,\n  \"racine\": {},\n  \"drapeau_banc\": {}\n}}\n",
                json_chemin(&racine),
                json_chemin(&drapeau)
            ),
        )
        .unwrap();
        Self {
            dossier,
            racine,
            config,
            jeu,
            paquet,
            source,
            sha,
            verrou: format!(r"Local\JLVI.Partie.test-{nom}-{}-{rang}-{nanos}", std::process::id()),
        }
    }

    /// Copie des sauvegardes du profil de test : `<racine>\donnees\TEST`.
    pub fn copie(&self) -> PathBuf {
        self.racine.join("donnees").join(PROFIL)
    }

    /// Dossier des journaux : `<racine>\journaux`.
    pub fn journaux(&self) -> PathBuf {
        self.racine.join("journaux")
    }

    /// Crée la copie des sauvegardes à la main (comme une copie faite avant JLVI, sans marque de famille).
    pub fn creer_copie(&self) {
        let copie = self.copie().join("7952987A");
        fs::create_dir_all(&copie).unwrap();
        for fichier in ["settings.ini", "sauvegarde.bin"] {
            fs::copy(self.source.join("7952987A").join(fichier), copie.join(fichier)).unwrap();
        }
    }

    /// Écrit `<racine>\profils\test.json`, puis enregistre le paquet (`enregistrer-paquet`), comme le ferait
    /// l'utilisateur après avoir installé ou mis à jour son paquet. L'enregistrement est refusé si l'exe ne correspond
    /// pas au profil (empreinte fausse voulue par le test) : le paquet reste alors non enregistré. La ligne qu'il note
    /// dans `jlvi.log` est retirée si le dossier des journaux n'existait pas : les tests regardent ce qu'écrit la
    /// commande suivante (un essai n'écrit rien).
    pub fn ecrire_profil(&self, reglages: &ReglagesProfil) {
        self.ecrire_profil_sans_enregistrer(reglages);
        let journaux_avant = self.journaux().exists();
        let _ = self.enregistrer_paquet();
        if !journaux_avant {
            let _ = fs::remove_dir_all(self.journaux());
        }
    }

    /// Écrit `<racine>\profils\test.json` sans enregistrer le paquet.
    pub fn ecrire_profil_sans_enregistrer(&self, reglages: &ReglagesProfil) {
        let sha = reglages.sha256.clone().unwrap_or_else(|| self.sha.clone());
        let ligne_sha256 = if reglages.sans_sha256_complet {
            String::new()
        } else {
            format!(",\n    \"sha256\": \"{sha}\"")
        };
        let facultatif = |champ: &str, valeur: &Option<PathBuf>, defaut: Option<&str>| match (valeur, defaut) {
            (Some(chemin), _) => format!("  \"{champ}\": {},\n", json_chemin(chemin)),
            (None, Some(modele)) => format!("  \"{champ}\": {},\n", json(modele)),
            (None, None) => String::new(),
        };
        let mut variables = vec![
            ("LARP_CACHE_DIR".to_owned(), "{cache}".to_owned()),
            ("LARP_DATA_DIR".to_owned(), "{donnees}".to_owned()),
            ("LARP_FRAME_RATE".to_owned(), "30".to_owned()),
        ];
        variables.extend(reglages.variables.iter().cloned());
        let variables: Vec<String> = variables
            .iter()
            .map(|(nom, valeur)| format!("    {}: {}", json(nom), json(valeur)))
            .collect();
        let texte = format!(
            r#"{{
  "format": 1,
  "nom": "{PROFIL}",
  "libelle": "Profil de test",
  "paquet": {{
    "dossier": {paquet},
    "exe": {exe},
    "famille": "larp",
    "sha256_debut": "{debut}"{ligne_sha256}
  }},
  "jeu": {jeu},
{donnees}  "source_des_sauvegardes": {source},
{cache}{travail}  "prereglage": "leger",
  "pipelines_minimum": {seuil},
{code_tiers}  "variables": {{
{variables}
  }},
  "arguments": ["run", "{{jeu}}\\game_scarlett_master.exe", "--execute", "--console", "series-s", "--faux-scenario", {scenario}, "--faux-vitesse", "1000"]
}}
"#,
            paquet = json_chemin(reglages.paquet.as_deref().unwrap_or(&self.paquet)),
            exe = json(EXE_DU_PAQUET),
            debut = &sha[..16],
            jeu = json_chemin(&self.jeu),
            donnees = facultatif("donnees", &reglages.donnees, Some(r"{racine}\donnees\{nom}")),
            source = json_chemin(&self.source),
            cache = facultatif("cache", &reglages.cache, Some(r"{racine}\cache\{nom}")),
            travail = facultatif("dossier_de_travail", &reglages.dossier_de_travail, None),
            seuil = reglages.pipelines_minimum,
            code_tiers = if reglages.code_tiers {
                "  \"code_tiers\": true,\n"
            } else {
                ""
            },
            variables = variables.join(",\n"),
            scenario = json_chemin(&scenario(&reglages.scenario)),
        );
        fs::write(self.racine.join("profils").join("test.json"), texte).unwrap();
    }

    /// `jlvi-launcher.exe enregistrer-paquet --profil TEST` sur cette installation : code, sortie et erreur.
    pub fn enregistrer_paquet(&self) -> (u8, String, String) {
        self.executer(&["enregistrer-paquet", "--profil", PROFIL])
    }

    /// Exécute une commande sur cette installation avec le vrai relevé des gardes, sans les processus qui tournent
    /// (une partie ou une série du banc peut tourner sur le PC pendant les tests).
    pub fn executer(&self, liste: &[&str]) -> (u8, String, String) {
        let relever = |profil: &jlvi_core::profils::Profil,
                       config: &jlvi_core::config::Config,
                       empreintes: &mut empreintes::CacheEmpreintes| {
            let mut etat = gardes::relever(profil, config, empreintes);
            etat.processus = Some(Vec::new());
            etat.memoire_video_mo = Some(8 * 1024);
            etat
        };
        let systeme = Systeme {
            config_par_defaut: None,
            relever: &relever,
            verrou_partie: &self.verrou,
            est_eleve: jlvi_core::diagnostic::est_eleve,
        };
        let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
        let code = executer(&self.arguments(liste), &systeme, &mut sortie, &mut erreur);
        (
            code,
            String::from_utf8(sortie).unwrap(),
            String::from_utf8(erreur).unwrap(),
        )
    }

    /// Arguments de `jlvi-launcher.exe`, toujours suivis de `--config` vers cette installation : un test ne lit
    /// jamais les réglages de l'utilisateur.
    pub fn arguments(&self, liste: &[&str]) -> Vec<String> {
        let mut arguments: Vec<String> = liste.iter().map(|argument| (*argument).to_owned()).collect();
        arguments.push("--config".to_owned());
        arguments.push(self.config.display().to_string());
        arguments
    }

    /// Journaux de partie (`*.log` sauf `jlvi.log`) du dossier des journaux.
    pub fn journaux_de_partie(&self) -> Vec<PathBuf> {
        let Ok(entrees) = fs::read_dir(self.journaux()) else {
            return Vec::new();
        };
        let mut journaux: Vec<PathBuf> = entrees
            .map(|entree| entree.unwrap().path())
            .filter(|chemin| {
                chemin.extension().is_some_and(|extension| extension == "log")
                    && chemin.file_name().is_some_and(|nom| nom != "jlvi.log")
            })
            .collect();
        journaux.sort();
        journaux
    }

    /// Contenu d'un fichier de la racine, ou vide s'il n'existe pas.
    pub fn lire(&self, relatif: &str) -> String {
        fs::read_to_string(self.racine.join(relatif)).unwrap_or_default()
    }
}

impl Drop for Installation {
    fn drop(&mut self) {
        // `remove_dir_all` retire une jonction sans suivre sa cible.
        let _ = fs::remove_dir_all(&self.dossier);
    }
}

/// Fichiers et dossiers d'une arborescence (chemin relatif, taille, date de modification), triés : deux relevés
/// égaux disent que rien n'y a été écrit, ajouté ni retiré. Une jonction n'est pas suivie.
pub fn etat_arborescence(dossier: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    fn parcourir(racine: &Path, chemin: &Path, sortie: &mut Vec<(PathBuf, u64, SystemTime)>) {
        let meta = fs::symlink_metadata(chemin).unwrap();
        let relatif = chemin.strip_prefix(racine).unwrap().to_path_buf();
        sortie.push((relatif, meta.len(), meta.modified().unwrap()));
        if meta.is_dir() && !meta.file_type().is_symlink() {
            for entree in fs::read_dir(chemin).unwrap() {
                parcourir(racine, &entree.unwrap().path(), sortie);
            }
        }
    }
    let mut sortie = Vec::new();
    parcourir(dossier, dossier, &mut sortie);
    sortie.sort();
    sortie
}

/// Sous Linux, la « jonction » des tests est un lien symbolique vers le dossier absolu `cible` : les gardes la
/// suivent de la même façon.
#[cfg(not(windows))]
pub mod jonction {
    use std::io;
    use std::path::Path;

    /// Crée `lien`, lien symbolique vers le dossier absolu `cible`.
    pub fn creer(lien: &Path, cible: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(cible, lien)
    }

    /// Retire le lien `lien` sans toucher à sa cible.
    pub fn retirer(lien: &Path) {
        std::fs::remove_file(lien).unwrap_or_else(|e| panic!("retrait du lien {} : {e}", lien.display()));
    }

    /// Fait pointer le lien `lien` vers une autre cible.
    pub fn rediriger(lien: &Path, cible: &Path) {
        retirer(lien);
        creer(lien, cible).unwrap_or_else(|e| panic!("lien {} -> {} : {e}", lien.display(), cible.display()));
    }
}

/// Création d'une jonction (`mklink /J`) pour les tests, par `DeviceIoControl` : sans administrateur ni commande, et
/// seulement dans un dossier temporaire.
#[cfg(windows)]
pub mod jonction {
    use std::ffi::{OsStr, c_void};
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null_mut;

    type Poignee = *mut c_void;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            nom: *const u16,
            acces: u32,
            partage: u32,
            securite: *mut c_void,
            disposition: u32,
            attributs: u32,
            modele: Poignee,
        ) -> Poignee;
        fn DeviceIoControl(
            poignee: Poignee,
            code: u32,
            entree: *const c_void,
            taille_entree: u32,
            sortie: *mut c_void,
            taille_sortie: u32,
            rendus: *mut u32,
            recouvrement: *mut c_void,
        ) -> i32;
        fn CloseHandle(poignee: Poignee) -> i32;
    }

    fn large(texte: &OsStr) -> Vec<u16> {
        texte.encode_wide().collect()
    }

    /// Crée `lien`, jonction vers le dossier absolu `cible`.
    pub fn creer(lien: &Path, cible: &Path) -> io::Result<()> {
        std::fs::create_dir(lien)?;
        let substitut = large(format!(r"\??\{}", cible.display()).as_ref());
        let affiche = large(cible.as_os_str());
        let taille_donnees = 8 + (substitut.len() + affiche.len() + 2) * 2;
        let mut tampon = Vec::with_capacity(8 + taille_donnees);
        tampon.extend(IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
        for valeur in [
            taille_donnees,
            0,
            0,
            substitut.len() * 2,
            (substitut.len() + 1) * 2,
            affiche.len() * 2,
        ] {
            tampon.extend((valeur as u16).to_le_bytes());
        }
        for unite in substitut.iter().chain(&[0]).chain(&affiche).chain(&[0]) {
            tampon.extend(unite.to_le_bytes());
        }
        let mut nom = large(lien.as_os_str());
        nom.push(0);
        let drapeaux = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
        // SAFETY: `nom` est une chaîne large terminée par un zéro, vivante pendant l'appel ; les autres pointeurs
        // sont nuls, ce que CreateFileW accepte.
        let poignee = unsafe {
            CreateFileW(
                nom.as_ptr(),
                GENERIC_WRITE,
                0,
                null_mut(),
                OPEN_EXISTING,
                drapeaux,
                null_mut(),
            )
        };
        if poignee.is_null() || poignee as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        let mut rendus = 0u32;
        // SAFETY: la poignée est valide ; `tampon` est un REPARSE_DATA_BUFFER complet de `tampon.len()` octets,
        // vivant pendant l'appel ; aucune sortie n'est demandée et l'appel est synchrone.
        let reussi = unsafe {
            DeviceIoControl(
                poignee,
                FSCTL_SET_REPARSE_POINT,
                tampon.as_ptr().cast(),
                tampon.len() as u32,
                null_mut(),
                0,
                &mut rendus,
                null_mut(),
            )
        };
        let erreur = io::Error::last_os_error();
        // SAFETY: la poignée vient de CreateFileW et n'est fermée qu'ici.
        unsafe { CloseHandle(poignee) };
        if reussi == 0 { Err(erreur) } else { Ok(()) }
    }

    /// Retire la jonction `lien` sans toucher à sa cible.
    pub fn retirer(lien: &Path) {
        std::fs::remove_dir(lien).unwrap_or_else(|e| panic!("retrait de la jonction {} : {e}", lien.display()));
    }

    /// Fait pointer la jonction `lien` vers une autre cible.
    pub fn rediriger(lien: &Path, cible: &Path) {
        retirer(lien);
        creer(lien, cible).unwrap_or_else(|e| panic!("jonction {} -> {} : {e}", lien.display(), cible.display()));
    }
}
