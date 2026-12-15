//! « Préparer un rapport » (lanceur 0.4.0) : un zip des journaux **assainis**, du bilan des parties et d'un relevé
//! non personnel de la machine, enregistré dans le dossier que l'utilisateur choisit. **Rien n'est envoyé** : JLVI
//! écrit un fichier local, que l'utilisateur joint lui-même à son message s'il le veut.
//!
//! Idée reprise du bouton « Zip Logs for a Report » du lanceur de vodka-rdna (v1.2.1, GPL-3.0,
//! `launcher\src-tauri\src\report.rs`). Différences :
//! - chaque texte passe par l'assainisseur des journaux de JLVI ([`crate::journal::Assainisseur`]) : dossiers de
//!   profil Windows, nom d'utilisateur, nom du PC, adresses e-mail et identifiants `nom#chiffres` remplacés ;
//! - aucun minidump (`.dmp`) : il contient la mémoire du jeu, donc possiblement des données personnelles. Le fichier
//!   `LISEZMOI.txt` du zip dit où il se trouve, pour qui voudrait le joindre en connaissance de cause ;
//! - le relevé de la machine ne donne ni nom du PC ni chemin : processeur, cartes, mémoires, Windows, écran ;
//! - le zip est écrit sans compression (méthode « stored », CRC-32 calculé ici) : aucune bibliothèque de plus ;
//! - il n'écrase jamais un fichier (`create_new`), et le dossier choisi est vérifié comme toute destination
//!   (ni dans le jeu, ni dans un paquet, ni de vraies sauvegardes, ni réseau).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::chemins::ListeProtegee;
use crate::journal::{Assainisseur, Horodatage, NOM_JOURNAL_LANCEUR};
use crate::textes::{texte, texte_avec};

/// Dossier des journaux sous la racine.
pub const DOSSIER_JOURNAUX: &str = "journaux";
/// Dossier des journaux de plantage du mode diagnostic, sous les journaux (`journaux\diagnostic\<PROFIL>`).
pub const DOSSIER_DIAGNOSTIC: &str = "diagnostic";
/// Journal des plantages écrit par la couche en mode diagnostic (`LARP_CRASH_LOG`).
pub const NOM_JOURNAL_PLANTAGES: &str = "crashes.log";
/// Historique des parties.
const NOM_HISTORIQUE: &str = "parties.csv";
/// Journaux de partie joints au plus : les plus récents.
pub const JOURNAUX_DE_PARTIE: usize = 3;
/// Octets gardés au plus de chaque fichier : la fin, la plus utile.
pub const OCTETS_PAR_FICHIER: u64 = 8 * 1024 * 1024;
/// Début du nom du zip.
pub const PREFIXE: &str = "jlvi-rapport-";

/// Dossier du mode diagnostic d'un profil : `<racine>\journaux\diagnostic\<PROFIL>` (plantages et minidumps).
pub fn dossier_diagnostic(racine: &Path, profil: &str) -> PathBuf {
    racine.join(DOSSIER_JOURNAUX).join(DOSSIER_DIAGNOSTIC).join(profil)
}

/// Crée le dossier du mode diagnostic d'un profil avant une partie. `journaux` doit déjà avoir été vérifié par
/// l'appelant (ni lien ni jonction) ; `diagnostic` et le dossier du profil sont refusés s'ils sont des liens.
pub fn preparer_dossier_diagnostic(racine: &Path, profil: &str) -> Result<PathBuf, String> {
    if !crate::config::est_nom_de_profil(profil) {
        return Err(texte_avec("mods.refus.profil", &[("profil", profil)]));
    }
    let dossier = dossier_diagnostic(racine, profil);
    for niveau in [racine.join(DOSSIER_JOURNAUX).join(DOSSIER_DIAGNOSTIC), dossier.clone()] {
        if let Ok(infos) = fs::symlink_metadata(&niveau)
            && (infos.file_type().is_symlink() || !infos.is_dir())
        {
            return Err(texte_avec("mods.refus.lien", &[("dossier", &niveau.display().to_string())]));
        }
    }
    fs::create_dir_all(&dossier).map_err(|erreur| {
        texte_avec(
            "erreur.ecriture",
            &[("chemin", &dossier.display().to_string()), ("detail", &erreur.to_string())],
        )
    })?;
    Ok(dossier)
}

// ---------------------------------------------------------------------------------------------------------------
// Zip sans compression
// ---------------------------------------------------------------------------------------------------------------

/// Un fichier du zip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contenu {
    /// Nom dans le zip (ASCII, `/` comme séparateur).
    pub nom: String,
    pub octets: Vec<u8>,
}

const fn table_crc() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

static TABLE_CRC: [u32; 256] = table_crc();

/// CRC-32 (IEEE 802.3), celui du format zip.
pub fn crc32(octets: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &octet in octets {
        crc = TABLE_CRC[((crc ^ u32::from(octet)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Date et heure au format MS-DOS du zip.
fn date_dos(horodatage: &Horodatage) -> (u16, u16) {
    // « AAAAMMJJ-HHMMSS »
    let texte = horodatage.pour_nom_de_fichier();
    let nombre = |debut: usize, fin: usize| texte.get(debut..fin).and_then(|t| t.parse::<u16>().ok()).unwrap_or(0);
    let (annee, mois, jour) = (nombre(0, 4), nombre(4, 6), nombre(6, 8));
    let (heure, minute, seconde) = (nombre(9, 11), nombre(11, 13), nombre(13, 15));
    let date = (annee.saturating_sub(1980).min(127) << 9) | (mois << 5) | jour;
    let temps = (heure << 11) | (minute << 5) | (seconde / 2);
    (date, temps)
}

/// Zip complet en mémoire (méthode 0, sans compression). Fonction pure.
pub fn zip(contenus: &[Contenu], horodatage: &Horodatage) -> Vec<u8> {
    let (date, temps) = date_dos(horodatage);
    let mut sortie = Vec::new();
    let mut central = Vec::new();
    for contenu in contenus {
        let nom = contenu.nom.as_bytes();
        let crc = crc32(&contenu.octets);
        let taille = u32::try_from(contenu.octets.len()).unwrap_or(u32::MAX);
        let decalage = u32::try_from(sortie.len()).unwrap_or(u32::MAX);
        let longueur_nom = u16::try_from(nom.len()).unwrap_or(u16::MAX);
        // En-tête local.
        sortie.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        sortie.extend_from_slice(&20u16.to_le_bytes()); // version nécessaire
        sortie.extend_from_slice(&0x0800u16.to_le_bytes()); // noms en UTF-8
        sortie.extend_from_slice(&0u16.to_le_bytes()); // stocké
        sortie.extend_from_slice(&temps.to_le_bytes());
        sortie.extend_from_slice(&date.to_le_bytes());
        sortie.extend_from_slice(&crc.to_le_bytes());
        sortie.extend_from_slice(&taille.to_le_bytes());
        sortie.extend_from_slice(&taille.to_le_bytes());
        sortie.extend_from_slice(&longueur_nom.to_le_bytes());
        sortie.extend_from_slice(&0u16.to_le_bytes());
        sortie.extend_from_slice(nom);
        sortie.extend_from_slice(&contenu.octets);
        // Entrée du répertoire central.
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version qui a fait le zip
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&temps.to_le_bytes());
        central.extend_from_slice(&date.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&taille.to_le_bytes());
        central.extend_from_slice(&taille.to_le_bytes());
        central.extend_from_slice(&longueur_nom.to_le_bytes());
        central.extend_from_slice(&[0u8; 12]); // extra, commentaire, disque, attributs internes et externes
        central.extend_from_slice(&decalage.to_le_bytes());
        central.extend_from_slice(nom);
    }
    let debut_central = u32::try_from(sortie.len()).unwrap_or(u32::MAX);
    let taille_central = u32::try_from(central.len()).unwrap_or(u32::MAX);
    let nombre = u16::try_from(contenus.len()).unwrap_or(u16::MAX);
    sortie.extend_from_slice(&central);
    sortie.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    sortie.extend_from_slice(&[0u8; 4]); // disques
    sortie.extend_from_slice(&nombre.to_le_bytes());
    sortie.extend_from_slice(&nombre.to_le_bytes());
    sortie.extend_from_slice(&taille_central.to_le_bytes());
    sortie.extend_from_slice(&debut_central.to_le_bytes());
    sortie.extend_from_slice(&0u16.to_le_bytes());
    sortie
}

// ---------------------------------------------------------------------------------------------------------------
// Contenu du rapport
// ---------------------------------------------------------------------------------------------------------------

/// La fin d'un fichier (au plus [`OCTETS_PAR_FICHIER`]), en texte ; `None` s'il ne se lit pas.
fn fin_du_fichier(chemin: &Path) -> Option<String> {
    let infos = fs::symlink_metadata(chemin).ok()?;
    if !infos.is_file() || infos.file_type().is_symlink() {
        return None;
    }
    let mut fichier = File::open(chemin).ok()?;
    let debut = infos.len().saturating_sub(OCTETS_PAR_FICHIER);
    fichier.seek(SeekFrom::Start(debut)).ok()?;
    let mut octets = Vec::new();
    fichier.take(OCTETS_PAR_FICHIER).read_to_end(&mut octets).ok()?;
    Some(String::from_utf8_lossy(&octets).into_owned())
}

/// Journaux de partie de `journaux` (`*.log` sauf `jlvi.log`), les plus récents d'abord.
fn journaux_de_partie(journaux: &Path) -> Vec<PathBuf> {
    let Ok(entrees) = fs::read_dir(journaux) else {
        return Vec::new();
    };
    let mut trouves: Vec<(std::time::SystemTime, PathBuf)> = entrees
        .flatten()
        .filter_map(|entree| {
            let chemin = entree.path();
            let nom = entree.file_name().to_string_lossy().to_lowercase();
            let infos = fs::symlink_metadata(&chemin).ok()?;
            (infos.is_file() && nom.ends_with(".log") && nom != NOM_JOURNAL_LANCEUR)
                .then(|| (infos.modified().unwrap_or(std::time::UNIX_EPOCH), chemin))
        })
        .collect();
    trouves.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    trouves.into_iter().map(|(_, chemin)| chemin).take(JOURNAUX_DE_PARTIE).collect()
}

/// Nom sûr dans le zip : lettres, chiffres, `-`, `_` et `.` seulement.
fn nom_sur(nom: &str) -> String {
    nom.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .collect()
}

/// Les fichiers du rapport, assainis : `LISEZMOI.txt`, `machine.txt`, `jlvi.log`, les derniers journaux de partie,
/// `parties.csv` et les `crashes.log` du mode diagnostic. `machine` est le relevé non personnel de la machine.
pub fn contenus(racine: &Path, assainisseur: &Assainisseur, machine: &str) -> Vec<Contenu> {
    let journaux = racine.join(DOSSIER_JOURNAUX);
    let texte_assaini = |nom: String, texte: &str| Contenu {
        nom,
        octets: assainisseur.assainir(texte).into_bytes(),
    };
    let mut liste = vec![
        texte_assaini(
            "LISEZMOI.txt".to_owned(),
            &texte_avec(
                "rapport.lisezmoi",
                &[(
                    "dossier",
                    &journaux.join(DOSSIER_DIAGNOSTIC).display().to_string(),
                )],
            ),
        ),
        texte_assaini("machine.txt".to_owned(), machine),
    ];
    if let Some(texte) = fin_du_fichier(&journaux.join(NOM_JOURNAL_LANCEUR)) {
        liste.push(texte_assaini(NOM_JOURNAL_LANCEUR.to_owned(), &texte));
    }
    for journal in journaux_de_partie(&journaux) {
        if let Some(texte) = fin_du_fichier(&journal) {
            let nom = journal.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            liste.push(texte_assaini(format!("parties/{}", nom_sur(&nom)), &texte));
        }
    }
    if let Some(texte) = fin_du_fichier(&journaux.join(NOM_HISTORIQUE)) {
        liste.push(texte_assaini(NOM_HISTORIQUE.to_owned(), &texte));
    }
    if let Ok(profils) = fs::read_dir(journaux.join(DOSSIER_DIAGNOSTIC)) {
        let mut profils: Vec<_> = profils.flatten().collect();
        profils.sort_by_key(fs::DirEntry::file_name);
        for profil in profils {
            if let Some(texte) = fin_du_fichier(&profil.path().join(NOM_JOURNAL_PLANTAGES)) {
                let nom = nom_sur(&profil.file_name().to_string_lossy());
                liste.push(texte_assaini(format!("plantages/{nom}-{NOM_JOURNAL_PLANTAGES}"), &texte));
            }
        }
    }
    liste
}

/// Relevé de la machine sans rien de personnel : version de JLVI, processeur, cartes, mémoires, Windows, écran.
pub fn releve_machine() -> String {
    use crate::diagnostic;
    let inconnu = texte("rapport.machine.inconnu");
    let mut lignes = vec![texte_avec(
        "rapport.machine.version",
        &[("version", &crate::version_affichee())],
    )];
    let processeur = crate::machine::processeur();
    lignes.push(texte_avec(
        "rapport.machine.processeur",
        &[("modele", processeur.modele.as_deref().unwrap_or(&inconnu))],
    ));
    for carte in diagnostic::adaptateurs().unwrap_or_default() {
        lignes.push(texte_avec(
            "rapport.machine.carte",
            &[
                ("carte", &carte.nom),
                ("vram_mo", &(carte.memoire_dediee / (1024 * 1024)).to_string()),
                ("pilote", carte.pilote.as_deref().unwrap_or(&inconnu)),
            ],
        ));
    }
    if let Some(memoire) = diagnostic::memoire() {
        lignes.push(texte_avec(
            "rapport.machine.memoire",
            &[("total_go", &(memoire.totale / (1 << 30)).to_string())],
        ));
    }
    lignes.push(texte_avec(
        "rapport.machine.windows",
        &[("version", &diagnostic::version_windows().unwrap_or_else(|| inconnu.clone()))],
    ));
    if let Some(ecran) = diagnostic::ecran() {
        lignes.push(texte_avec(
            "rapport.machine.ecran",
            &[("taille_sortie", &format!("{}x{}", ecran.largeur, ecran.hauteur))],
        ));
    }
    lignes.join("\r\n") + "\r\n"
}

/// Écrit le rapport dans `dossier` (choisi par l'utilisateur) : `jlvi-rapport-AAAAMMJJ-HHMMSS.zip`, jamais par-dessus
/// un fichier. Le dossier doit exister, être local et n'être protégé par aucune règle (`proteges`). Rend le chemin
/// du zip.
pub fn ecrire(
    racine: &Path,
    dossier: &Path,
    proteges: &ListeProtegee,
    assainisseur: &Assainisseur,
    machine: &str,
) -> Result<PathBuf, String> {
    let texte_dossier = dossier.display().to_string();
    if !dossier.is_absolute() || !crate::chemins::est_chemin_local(dossier) {
        return Err(texte_avec("rapport.refus.dossier", &[("dossier", &texte_dossier)]));
    }
    match fs::symlink_metadata(dossier) {
        Ok(infos) if infos.is_dir() => {}
        _ => return Err(texte_avec("rapport.refus.dossier", &[("dossier", &texte_dossier)])),
    }
    let horodatage = Horodatage::maintenant();
    let mut fichier = dossier.join(format!("{PREFIXE}{}.zip", horodatage.pour_nom_de_fichier()));
    let mut rang = 2;
    while fichier.exists() && rang < 100 {
        fichier = dossier.join(format!("{PREFIXE}{}-{rang}.zip", horodatage.pour_nom_de_fichier()));
        rang += 1;
    }
    proteges
        .verifier_destination("", &fichier)
        .map_err(|refus| refus.message)?;
    let octets = zip(&contenus(racine, assainisseur, machine), &horodatage);
    let ecrire = || -> io::Result<()> {
        let mut sortie = OpenOptions::new().write(true).create_new(true).open(&fichier)?;
        sortie.write_all(&octets)?;
        sortie.sync_all()
    };
    if let Err(erreur) = ecrire() {
        if erreur.kind() != io::ErrorKind::AlreadyExists {
            let _ = fs::remove_file(&fichier);
        }
        return Err(texte_avec(
            "erreur.ecriture",
            &[("chemin", &fichier.display().to_string()), ("detail", &erreur.to_string())],
        ));
    }
    Ok(fichier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chemins::GenreProtege;
    use crate::config::essais::DossierTemporaire;

    fn horodatage() -> Horodatage {
        Horodatage::nouveau(2026, 12, 15, 9, 30, 41).unwrap()
    }

    /// Relit un zip « stored » : (nom, octets) de chaque entrée, d'après le répertoire central.
    fn relire(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
        let lire16 = |i: usize| u16::from_le_bytes([zip[i], zip[i + 1]]) as usize;
        let lire32 = |i: usize| u32::from_le_bytes([zip[i], zip[i + 1], zip[i + 2], zip[i + 3]]) as usize;
        let fin = zip.len() - 22;
        assert_eq!(lire32(fin), 0x0605_4b50);
        let nombre = lire16(fin + 10);
        let mut position = lire32(fin + 16);
        let mut entrees = Vec::new();
        for _ in 0..nombre {
            assert_eq!(lire32(position), 0x0201_4b50);
            let crc = lire32(position + 16) as u32;
            let taille = lire32(position + 20);
            let longueur_nom = lire16(position + 28);
            let decalage = lire32(position + 42);
            let nom = String::from_utf8(zip[position + 46..position + 46 + longueur_nom].to_vec()).unwrap();
            assert_eq!(lire32(decalage), 0x0403_4b50);
            let debut = decalage + 30 + lire16(decalage + 26) + lire16(decalage + 28);
            let octets = zip[debut..debut + taille].to_vec();
            assert_eq!(crc32(&octets), crc, "CRC de {nom}");
            entrees.push((nom, octets));
            position += 46 + longueur_nom;
        }
        entrees
    }

    #[test]
    fn crc32_de_reference() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"The quick brown fox jumps over the lazy dog"), 0x414F_A339);
    }

    #[test]
    fn zip_relu_entree_par_entree() {
        let contenus = vec![
            Contenu {
                nom: "a.txt".into(),
                octets: b"bonjour".to_vec(),
            },
            Contenu {
                nom: "parties/b.log".into(),
                octets: Vec::new(),
            },
        ];
        let octets = zip(&contenus, &horodatage());
        let relus = relire(&octets);
        assert_eq!(relus.len(), 2);
        assert_eq!(relus[0], ("a.txt".to_owned(), b"bonjour".to_vec()));
        assert_eq!(relus[1].0, "parties/b.log");
        assert_eq!(date_dos(&horodatage()), ((46 << 9) | (12 << 5) | 15, (9 << 11) | (30 << 5) | 20));
        assert_eq!(zip(&[], &horodatage()).len(), 22);
    }

    #[test]
    fn rapport_assaini_sans_donnee_personnelle() {
        let dossier = DossierTemporaire::nouveau("rapport-probleme");
        let racine = dossier.chemin().join("JLVI");
        let journaux = racine.join(DOSSIER_JOURNAUX);
        fs::create_dir_all(journaux.join(DOSSIER_DIAGNOSTIC).join("G7")).unwrap();
        // Données personnelles inventées, assemblées ici pour ne jamais figurer telles quelles dans le dépôt.
        let profil_windows = ["C:", "Users", "Camille"].join("\\");
        let adresse = format!("{}@{}", "camille.fictive", "domaine-fictif.invalid");
        let pc = format!("{}-{}", "DESKTOP", "AB12CD3");
        fs::write(
            journaux.join(NOM_JOURNAL_LANCEUR),
            format!("lancement {profil_windows}\\AppData\\Local\\JLVI par {adresse} sur {pc}\r\n"),
        )
        .unwrap();
        for i in 1..=4 {
            fs::write(journaux.join(format!("G7-2026121{i}-120000.log")), format!("partie {i} Camille\n")).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        fs::write(journaux.join(NOM_HISTORIQUE), "log,real_fps\r\nG7.log,30\r\n").unwrap();
        fs::write(
            journaux.join(DOSSIER_DIAGNOSTIC).join("G7").join(NOM_JOURNAL_PLANTAGES),
            format!("crash in {profil_windows}\\x.dll\n"),
        )
        .unwrap();
        fs::write(journaux.join(DOSSIER_DIAGNOSTIC).join("G7").join("crash-1.dmp"), b"MDMP").unwrap();
        let assainisseur = Assainisseur::nouveau()
            .avec_dossier_profil(&profil_windows)
            .avec_utilisateur("Camille");

        let destination = dossier.chemin().join("Bureau");
        fs::create_dir_all(&destination).unwrap();
        let zip_ecrit = ecrire(&racine, &destination, &ListeProtegee::nouvelle(), &assainisseur, "machine X").unwrap();
        assert!(zip_ecrit.file_name().unwrap().to_string_lossy().starts_with(PREFIXE));
        let entrees = relire(&fs::read(&zip_ecrit).unwrap());
        let noms: Vec<&str> = entrees.iter().map(|(n, _)| n.as_str()).collect();
        assert!(noms.contains(&"LISEZMOI.txt") && noms.contains(&"machine.txt") && noms.contains(&"jlvi.log"));
        assert!(noms.contains(&"parties.csv") && noms.contains(&"plantages/G7-crashes.log"));
        // Les trois journaux de partie les plus récents seulement, et aucun minidump.
        assert_eq!(noms.iter().filter(|n| n.starts_with("parties/")).count(), JOURNAUX_DE_PARTIE);
        assert!(!noms.iter().any(|n| n.contains("G7-20261211")));
        assert!(!noms.iter().any(|n| n.ends_with(".dmp")));
        for (nom, octets) in &entrees {
            let texte = String::from_utf8_lossy(octets);
            for personnel in ["Camille", adresse.as_str(), pc.as_str()] {
                assert!(!texte.contains(personnel), "{personnel} dans {nom} : {texte}");
            }
        }
        // Un second rapport dans la même seconde ne remplace pas le premier.
        let second = ecrire(&racine, &destination, &ListeProtegee::nouvelle(), &assainisseur, "machine X").unwrap();
        assert_ne!(second, zip_ecrit);
        assert!(zip_ecrit.exists() && second.exists());
    }

    #[test]
    fn dossier_refuse() {
        let dossier = DossierTemporaire::nouveau("rapport-refus");
        let racine = dossier.chemin();
        let assainisseur = Assainisseur::nouveau();
        let refuse = |cible: &Path, proteges: &ListeProtegee| ecrire(racine, cible, proteges, &assainisseur, "").is_err();
        assert!(refuse(Path::new("relatif"), &ListeProtegee::nouvelle()));
        assert!(refuse(&racine.join("absent"), &ListeProtegee::nouvelle()));
        assert!(refuse(Path::new(r"\\serveur\partage"), &ListeProtegee::nouvelle()));
        let mut proteges = ListeProtegee::nouvelle();
        proteges.ajouter(GenreProtege::Jeu, racine);
        assert!(refuse(racine, &proteges));
        assert_eq!(fs::read_dir(racine).unwrap().count(), 0, "rien n'est écrit après un refus");
    }

    #[test]
    fn dossier_du_mode_diagnostic() {
        let dossier = DossierTemporaire::nouveau("rapport-diagnostic");
        let racine = dossier.chemin();
        let cree = preparer_dossier_diagnostic(racine, "G7").unwrap();
        assert_eq!(cree, racine.join(r"journaux\diagnostic\G7"));
        assert!(cree.is_dir());
        assert!(preparer_dossier_diagnostic(racine, "..").is_err());
        // Un fichier à la place du dossier est refusé.
        fs::write(racine.join(r"journaux\diagnostic\H6"), b"x").unwrap();
        assert!(preparer_dossier_diagnostic(racine, "H6").is_err());
    }

    #[test]
    fn releve_machine_sans_nom_du_pc() {
        let releve = releve_machine();
        if let Ok(pc) = std::env::var("COMPUTERNAME")
            && pc.len() > 2
        {
            assert!(!releve.contains(&pc), "{releve}");
        }
        assert!(releve.lines().count() >= 3);
    }
}
