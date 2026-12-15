//! Tests de la suppression du cache, dans des dossiers temporaires de `%TEMP%` seulement : jamais un vrai cache, ni
//! le jeu, ni un paquet. Les jonctions sont créées par `DeviceIoControl`, sans administrateur ni commande.

use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::profils::{Famille, Paquet};
use crate::textes::{existe, texte};

/// Installation inventée dans `%TEMP%` : racine de JLVI, jeu, paquet, vraies sauvegardes. Retirée à la fin.
struct Installation {
    dossier: PathBuf,
    racine: PathBuf,
    jeu: PathBuf,
    paquet: PathBuf,
    source: PathBuf,
}

impl Installation {
    fn nouvelle(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let dossier = std::env::temp_dir().join(format!("jlvi-cache-{}-{rang}-{nom}", std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        let installation = Self {
            racine: dossier.join("racine"),
            jeu: dossier.join("jeu"),
            paquet: dossier.join("paquet"),
            source: dossier.join("vraies-sauvegardes"),
            dossier,
        };
        for sous_dossier in [
            &installation.racine,
            &installation.jeu,
            &installation.paquet,
            &installation.source,
        ] {
            fs::create_dir_all(sous_dossier).unwrap();
            fs::write(sous_dossier.join("garde.txt"), "à garder").unwrap();
        }
        installation
    }

    fn config(&self) -> Config {
        Config::nouvelle(&self.racine)
    }

    /// Profil `TEST` dont le cache est `cache` (modèle avec jetons, ou chemin complet).
    fn profil(&self, cache: &str) -> Profil {
        Profil {
            nom: "TEST".to_owned(),
            libelle: "Profil de test".to_owned(),
            origine: None,
            paquet: Paquet {
                dossier: self.paquet.display().to_string(),
                exe: r"bin\couche.exe".to_owned(),
                famille: Famille::Larp,
                sha256_debut: "0".repeat(16),
                sha256: None,
                options_connues: None,
                dll_attendues: None,
            },
            jeu: Some(self.jeu.display().to_string()),
            donnees: r"{racine}\donnees\{nom}".to_owned(),
            source_des_sauvegardes: self.source.display().to_string(),
            dossiers_proteges: None,
            cache: cache.to_owned(),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: None,
            prefixe_journal: None,
            variables: Vec::new(),
            arguments: Vec::new(),
            code_tiers: None,
            notes: None,
        }
    }

    /// Cache rempli comme celui de la couche : `pipelines\blobs\00\…`, dont un fichier en lecture seule.
    fn remplir_cache(&self, cache: &Path) {
        let blobs = cache.join("pipelines").join("blobs").join("00");
        fs::create_dir_all(&blobs).unwrap();
        fs::write(blobs.join("a.bin"), [7u8; 10]).unwrap();
        let protege = blobs.join("b.bin");
        fs::write(&protege, [7u8; 5]).unwrap();
        let mut permissions = fs::metadata(&protege).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&protege, permissions).unwrap();
    }

    fn intacts(&self) -> bool {
        [&self.racine, &self.jeu, &self.paquet, &self.source]
            .iter()
            .all(|dossier| dossier.join("garde.txt").is_file())
    }
}

impl Drop for Installation {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dossier);
    }
}

#[test]
fn examen_puis_suppression_du_seul_cache_declare() {
    let installation = Installation::nouvelle("normal");
    let profil = installation.profil(r"{racine}\cache\{nom}");
    let cache = installation.racine.join("cache").join("TEST");
    installation.remplir_cache(&cache);

    let examen = examiner(&profil, &installation.config()).unwrap();
    assert_eq!(examen.declare, cache);
    let dossier = examen.dossier.clone().expect("cache présent");
    assert!(meme_texte(dossier.texte(), &cache.display().to_string()));
    assert_eq!((examen.fichiers, examen.dossiers, examen.octets), (2, 3, 15));
    assert!(examen.a_supprimer());
    // L'examen ne supprime rien.
    assert!(cache.join("pipelines").join("blobs").join("00").join("a.bin").is_file());

    let fait = supprimer(&profil, &installation.config(), dossier.texte()).unwrap();
    assert_eq!((fait.fichiers, fait.octets), (2, 15));
    assert!(meme_texte(&fait.dossier, dossier.texte()));
    // Le dossier du cache est gardé, vide ; rien d'autre n'est touché.
    assert!(cache.is_dir());
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
    assert!(installation.intacts());
    // Un cache vide n'a plus rien à supprimer.
    assert!(!examiner(&profil, &installation.config()).unwrap().a_supprimer());
}

#[test]
fn cache_absent_rien_a_supprimer() {
    let installation = Installation::nouvelle("absent");
    let profil = installation.profil(r"{racine}\cache\{nom}");
    let examen = examiner(&profil, &installation.config()).unwrap();
    assert_eq!(examen.dossier, None);
    assert!(!examen.a_supprimer());
    let refus = supprimer(&profil, &installation.config(), "").unwrap_err();
    assert!(refus.contains("n'existe pas"), "{refus}");
}

#[test]
fn refus_si_le_dossier_confirme_n_est_plus_le_meme() {
    let installation = Installation::nouvelle("change");
    let profil = installation.profil(r"{racine}\cache\{nom}");
    let cache = installation.racine.join("cache").join("TEST");
    installation.remplir_cache(&cache);
    let autre = installation.racine.join("cache").join("AUTRE");
    let refus = supprimer(&profil, &installation.config(), &autre.display().to_string()).unwrap_err();
    assert!(refus.starts_with("Refus"), "{refus}");
    assert!(refus.contains("confirm"), "{refus}");
    assert_eq!(examiner(&profil, &installation.config()).unwrap().fichiers, 2);
}

#[test]
fn refus_d_un_cache_qui_est_une_jonction_ou_passe_par_une_jonction() {
    let installation = Installation::nouvelle("jonction");
    let cible = installation.dossier.join("cible-partagee");
    installation.remplir_cache(&cible);
    let cache = installation.racine.join("cache").join("TEST");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    jonction::creer(&cache, &cible).unwrap();

    let profil = installation.profil(r"{racine}\cache\{nom}");
    for refus in [
        examiner(&profil, &installation.config()).unwrap_err(),
        supprimer(&profil, &installation.config(), &cache.display().to_string()).unwrap_err(),
    ] {
        assert!(refus.starts_with("Refus"), "{refus}");
        assert!(refus.contains("jonction"), "{refus}");
    }
    // Un cache déclaré sous un dossier qui est une jonction : son chemin final n'est pas celui du profil.
    let lien = installation.racine.join("lien");
    jonction::creer(&lien, &installation.dossier.join("cible-partagee")).unwrap();
    let par_le_lien = installation.profil(&format!("{}\\pipelines", lien.display()));
    let refus = examiner(&par_le_lien, &installation.config()).unwrap_err();
    assert!(refus.contains("jonction"), "{refus}");
    // La cible n'a pas été touchée.
    let blobs = cible.join("pipelines").join("blobs").join("00");
    assert!(blobs.join("a.bin").is_file() && blobs.join("b.bin").is_file());
    assert!(installation.intacts());
}

#[test]
fn refus_d_un_cache_qui_contient_une_jonction() {
    let installation = Installation::nouvelle("lien-interieur");
    let cache = installation.racine.join("cache").join("TEST");
    installation.remplir_cache(&cache);
    let ailleurs = installation.dossier.join("ailleurs");
    fs::create_dir_all(&ailleurs).unwrap();
    fs::write(ailleurs.join("precieux.bin"), "à garder").unwrap();
    jonction::creer(&cache.join("pipelines").join("deporte"), &ailleurs).unwrap();

    let profil = installation.profil(r"{racine}\cache\{nom}");
    let refus = examiner(&profil, &installation.config()).unwrap_err();
    assert!(refus.contains("deporte"), "{refus}");
    let refus = supprimer(&profil, &installation.config(), &cache.display().to_string()).unwrap_err();
    assert!(refus.starts_with("Refus"), "{refus}");
    assert!(ailleurs.join("precieux.bin").is_file());
    assert!(cache.join("pipelines").join("blobs").join("00").join("a.bin").is_file());
}

#[test]
fn refus_du_jeu_du_paquet_des_sauvegardes_et_de_la_racine() {
    let installation = Installation::nouvelle("proteges");
    fs::create_dir_all(installation.racine.join("donnees").join("TEST")).unwrap();
    fs::create_dir_all(installation.paquet.join("cache")).unwrap();
    let parent = installation.dossier.display().to_string();
    let jeu = installation.jeu.display().to_string();
    let source = installation.source.display().to_string();
    for cache in [
        jeu.as_str(),
        "{paquet}",
        r"{paquet}\cache",
        source.as_str(),
        r"{racine}\donnees\{nom}",
        "{racine}",
        parent.as_str(),
    ] {
        let profil = installation.profil(cache);
        let refus = examiner(&profil, &installation.config()).unwrap_err();
        assert!(refus.starts_with("Refus"), "{cache} : {refus}");
        assert!(!refus.contains("[texte manquant"), "{cache} : {refus}");
        let refus = supprimer(
            &profil,
            &installation.config(),
            &profil.chemin_cache(&installation.racine).display().to_string(),
        );
        assert!(refus.is_err(), "{cache}");
    }
    assert!(installation.intacts());
    assert!(installation.racine.join("donnees").join("TEST").is_dir());
}

#[test]
fn refus_du_reseau_d_une_racine_de_disque_et_des_dossiers_de_l_utilisateur() {
    let installation = Installation::nouvelle("systeme");
    let reseau = installation.profil(r"\\serveur\partage\cache");
    let refus = examiner(&reseau, &installation.config()).unwrap_err();
    assert!(refus.contains("réseau"), "{refus}");

    let racine_du_disque = chemins::chemin_final(Path::new(r"C:\")).unwrap();
    assert!(verifier_dossiers_du_systeme(&racine_du_disque).is_err());
    for variable in ["USERPROFILE", "LOCALAPPDATA", "SystemRoot"] {
        if let Some(dossier) = dossier_d_environnement(variable) {
            let refus = verifier_dossiers_du_systeme(&dossier).unwrap_err();
            assert!(refus.starts_with("Refus"), "{refus}");
        }
    }
    // Un dossier sous %TEMP% (comme ces tests) reste permis.
    let sous_temp = chemins::chemin_final(&installation.racine).unwrap();
    assert!(verifier_dossiers_du_systeme(&sous_temp).is_ok());
}

#[test]
fn cles_presentes() {
    for cle in CLES_TEXTE {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
        assert!(!texte(cle).is_empty());
    }
}

/// Sous Linux, un lien symbolique vers le dossier `cible` (qui doit exister) tient lieu de jonction.
#[cfg(not(windows))]
mod jonction {
    use std::io;
    use std::path::Path;

    pub fn creer(lien: &Path, cible: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(std::fs::canonicalize(cible)?, lien)
    }
}

/// Création d'une jonction (point de montage) sans administrateur, par `FSCTL_SET_REPARSE_POINT`.
/// Reprise de `chemins\tests.rs`.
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
