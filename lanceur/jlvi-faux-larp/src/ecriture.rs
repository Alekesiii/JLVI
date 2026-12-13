//! Directive `ecrire` : écriture de test dans le dossier du faux jeu (FORMAT.md, par. 4 ; règles S7 et 6.1-2).
//!
//! Garde-fous :
//! - rien n'est écrit si le dossier du faux jeu ne contient pas le marqueur [`MARQUEUR`] ;
//! - le chemin relatif est contrôlé comme à la lecture du scénario (pas de `..`, de lecteur, de barre en tête…) ;
//! - le chemin final du dossier qui recevra le fichier (jonctions et liens résolus) doit rester dans le chemin
//!   final du faux jeu ;
//! - le fichier visé ne peut être ni un lien, ni un point d'analyse (jonction), ni un dossier ;
//! - aucun dossier n'est créé.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use crate::scenario::refus_chemin_relatif;

/// Fichier marqueur qui désigne un faux jeu : sans lui, `ecrire` ne fait rien.
pub const MARQUEUR: &str = ".jlvi-faux-jeu";

/// Ouvre le point d'analyse lui-même au lieu de le suivre (`FILE_FLAG_OPEN_REPARSE_POINT`).
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

/// Attribut d'un point d'analyse : jonction, lien symbolique… (`FILE_ATTRIBUTE_REPARSE_POINT`).
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

/// Ligne ajoutée au fichier visé (FORMAT.md, par. 4).
pub fn ligne_de_test(delai_ms: u64) -> String {
    format!("jlvi-faux-larp : écriture de test (délai {delai_ms} ms)")
}

/// Ajoute la ligne de test à `chemin`, relatif au dossier du faux jeu. Rend le chemin final du fichier écrit, ou
/// la raison du refus en français.
pub fn ecrire(dossier_jeu: Option<&Path>, chemin: &str, delai_ms: u64) -> Result<PathBuf, String> {
    let dossier_jeu = dossier_jeu.ok_or_else(|| {
        "dossier du faux jeu inconnu (ni argument de jeu après run, prepare-shaders ou translate, ni game-dir.txt)"
            .to_owned()
    })?;
    if let Some(raison) = refus_chemin_relatif(chemin) {
        return Err(format!("{raison} ({chemin})"));
    }
    let jeu_final = fs::canonicalize(dossier_jeu)
        .map_err(|erreur| format!("dossier du faux jeu introuvable : {} ({erreur})", dossier_jeu.display()))?;
    if !jeu_final.join(MARQUEUR).is_file() {
        return Err(format!(
            "marqueur {MARQUEUR} absent de {} : ce n'est pas un faux jeu, rien n'est écrit",
            dossier_jeu.display()
        ));
    }

    let mut cible = jeu_final.clone();
    cible.extend(chemin.split(['\\', '/']));
    let nom = cible
        .file_name()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("nom de fichier absent ({chemin})"))?;
    let parent = cible.parent().unwrap_or(&jeu_final);
    let parent_final = fs::canonicalize(parent).map_err(|erreur| {
        format!(
            "dossier absent : {} (le faux exe ne crée jamais de dossier ; {erreur})",
            parent.display()
        )
    })?;
    if !est_dedans(&parent_final, &jeu_final) {
        return Err(format!(
            "le chemin final sort du faux jeu : {} n'est pas dans {}",
            parent_final.display(),
            jeu_final.display()
        ));
    }

    let cible_finale = parent_final.join(nom);
    match fs::symlink_metadata(&cible_finale) {
        Ok(infos) if infos.file_type().is_symlink() || est_point_d_analyse(&infos) => {
            return Err(format!("lien ou jonction refusé : {}", cible_finale.display()));
        }
        Ok(infos) if infos.is_dir() => {
            return Err(format!("c'est un dossier : {}", cible_finale.display()));
        }
        Ok(_) => {}
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => {}
        Err(erreur) => return Err(format!("{} illisible ({erreur})", cible_finale.display())),
    }

    ajouter_ligne(&cible_finale, &ligne_de_test(delai_ms))
        .map_err(|erreur| format!("{} ({erreur})", cible_finale.display()))?;
    Ok(cible_finale)
}

/// Ajoute la ligne à la fin du fichier (créé s'il n'existe pas), sur une ligne à elle.
fn ajouter_ligne(fichier: &Path, ligne: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.read(true).append(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut ouvert = options.open(fichier)?;
    let taille = ouvert.metadata()?.len();
    let mut texte = String::new();
    if taille > 0 {
        let mut dernier = [0u8; 1];
        ouvert.seek(SeekFrom::Start(taille - 1))?;
        ouvert.read_exact(&mut dernier)?;
        if dernier[0] != b'\n' {
            texte.push('\n');
        }
    }
    texte.push_str(ligne);
    texte.push('\n');
    ouvert.write_all(texte.as_bytes())?;
    ouvert.flush()
}

#[cfg(windows)]
fn est_point_d_analyse(infos: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    infos.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn est_point_d_analyse(_infos: &fs::Metadata) -> bool {
    false
}

/// Vrai si `chemin` est `base` ou se trouve dessous, composant par composant et sans tenir compte de la casse.
/// Les deux chemins doivent être des chemins finals (`fs::canonicalize`).
pub fn est_dedans(chemin: &Path, base: &Path) -> bool {
    let mut composants = chemin.components();
    base.components()
        .all(|attendu| composants.next().is_some_and(|vu| meme_composant(vu, attendu)))
}

fn meme_composant(a: Component<'_>, b: Component<'_>) -> bool {
    a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Dossier temporaire supprimé à la fin du test.
    struct Temporaire(PathBuf);

    impl Temporaire {
        fn nouveau(nom: &str) -> Self {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let chemin = std::env::temp_dir().join(format!("jlvi-faux-larp-u-{nom}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&chemin).unwrap();
            Self(chemin)
        }
    }

    impl Drop for Temporaire {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn faux_jeu(nom: &str) -> Temporaire {
        let dossier = Temporaire::nouveau(nom);
        fs::write(dossier.0.join(MARQUEUR), "").unwrap();
        dossier
    }

    #[test]
    fn ecrit_et_ajoute_dans_le_faux_jeu() {
        let jeu = faux_jeu("ajout");
        fs::write(jeu.0.join("MicrosoftGame.config"), "<Game/>").unwrap();
        let ecrit = ecrire(Some(&jeu.0), "MicrosoftGame.config", 30_500).unwrap();
        assert!(est_dedans(&ecrit, &fs::canonicalize(&jeu.0).unwrap()));
        assert_eq!(
            fs::read_to_string(jeu.0.join("MicrosoftGame.config")).unwrap(),
            "<Game/>\njlvi-faux-larp : écriture de test (délai 30500 ms)\n"
        );
        ecrire(Some(&jeu.0), "intrus.dll", 1).unwrap();
        ecrire(Some(&jeu.0), "intrus.dll", 2).unwrap();
        assert_eq!(
            fs::read_to_string(jeu.0.join("intrus.dll")).unwrap(),
            "jlvi-faux-larp : écriture de test (délai 1 ms)\njlvi-faux-larp : écriture de test (délai 2 ms)\n"
        );
        fs::create_dir(jeu.0.join("sous")).unwrap();
        ecrire(Some(&jeu.0), "sous/fichier.txt", 3).unwrap();
        assert!(jeu.0.join("sous").join("fichier.txt").is_file());
    }

    #[test]
    fn refus_sans_marqueur() {
        let dossier = Temporaire::nouveau("sans-marqueur");
        let refus = ecrire(Some(&dossier.0), "intrus.dll", 0).unwrap_err();
        assert!(refus.contains("marqueur .jlvi-faux-jeu absent"), "{refus}");
        assert!(!dossier.0.join("intrus.dll").exists());
    }

    #[test]
    fn refus_hors_du_faux_jeu_et_cas_limites() {
        let jeu = faux_jeu("refus");
        assert!(
            ecrire(None, "x.txt", 0)
                .unwrap_err()
                .contains("dossier du faux jeu inconnu")
        );
        assert!(
            ecrire(Some(&jeu.0), "..\\dehors.txt", 0)
                .unwrap_err()
                .contains("« .. » interdit")
        );
        assert!(
            ecrire(Some(&jeu.0), "C:\\dehors.txt", 0)
                .unwrap_err()
                .contains("deux-points")
        );
        assert!(
            ecrire(Some(&jeu.0), "absent\\x.txt", 0)
                .unwrap_err()
                .contains("dossier absent")
        );
        assert!(!jeu.0.join("absent").exists());
        fs::create_dir(jeu.0.join("dossier")).unwrap();
        assert!(
            ecrire(Some(&jeu.0), "dossier", 0)
                .unwrap_err()
                .contains("c'est un dossier")
        );
        let introuvable = jeu.0.join("introuvable");
        assert!(
            ecrire(Some(&introuvable), "x.txt", 0)
                .unwrap_err()
                .contains("introuvable")
        );
    }

    #[test]
    #[cfg(windows)]
    fn comparaison_des_chemins() {
        assert!(est_dedans(Path::new(r"C:\Jeu\sous"), Path::new(r"c:\jeu")));
        assert!(est_dedans(Path::new(r"C:\Jeu"), Path::new(r"C:\Jeu")));
        assert!(!est_dedans(Path::new(r"C:\Jeu2"), Path::new(r"C:\Jeu")));
        assert!(!est_dedans(Path::new(r"C:\"), Path::new(r"C:\Jeu")));
        assert!(!est_dedans(Path::new(r"D:\Jeu"), Path::new(r"C:\Jeu")));
    }
}
