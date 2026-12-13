//! Recherche du dossier du jeu et des paquets de couche dans les emplacements usuels, en lecture seule.
//!
//! - Un **dossier du jeu** contient, côte à côte, [`FICHIER_CONFIG_JEU`] et [`EXE_DU_TITRE`] : c'est la forme d'un
//!   dump Xbox Series, et celle d'une installation de l'application Xbox (`<disque>\XboxGames\<jeu>\Content`).
//! - Un **paquet** contient l'exe d'une couche : `jlvi.exe`, `vodka.exe`, ou `bin\jlvi.exe`, `bin\vodka.exe`,
//!   `bin\larp.exe` (forme des paquets larp, `Larp\bin\larp.exe`). Sa famille se devine sur la première ligne de son
//!   `BUILD.txt`, sinon sur le nom de l'exe ; la première ligne de son `game-dir.txt` dit le jeu qu'il vise.
//!
//! Les emplacements usuels ([`bases_usuelles`]) sont le dossier personnel (`%USERPROFILE%` : Bureau, Téléchargements,
//! Documents…) et la racine de chaque disque fixe, jusqu'à [`PROFONDEUR_USUELLE`] niveaux. Chaque emplacement est
//! parcouru à son tour, en largeur, borné en dossiers lus ([`DOSSIERS_MAX`]) et en durée ([`DUREE_MAX`]) : un disque
//! dur lent à froid ne prive pas les autres emplacements de leur recherche. Les dossiers aux noms probables
//! ([`MOTS_PROBABLES`] : `Jeux`, `XboxGames`, `GTA6`, `Couches`, `jlvi-0.2`…) et tout ce qu'ils contiennent passent en
//! premier. La recherche ne suit ni jonction ni lien, ne descend ni dans un jeu ni dans un paquet trouvés, et passe les
//! dossiers cachés ou système et ceux de [`DOSSIERS_PASSES`].
//!
//! Lecture seule : `read_dir`, `metadata` et la première ligne de deux petits fichiers texte ; rien n'est jamais
//! créé, modifié ni supprimé.

use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{Disque, DossierJeu, PaquetTrouve};

/// Fichier de description d'un jeu Xbox, à la racine du jeu.
pub const FICHIER_CONFIG_JEU: &str = "MicrosoftGame.config";

/// Exe du titre (le même que dans `exemples\profils\FORMAT.md`).
pub const EXE_DU_TITRE: &str = "game_scarlett_master.exe";

/// Niveaux de dossiers lus sous chaque emplacement usuel : `<disque>\Jeux\GTA6` est au niveau 2,
/// `<disque>\XboxGames\<jeu>\Content` et `<disque>\Couches\jlvi-0.2\Larp` au niveau 3.
pub const PROFONDEUR_USUELLE: u32 = 3;

/// Au plus tant de dossiers lus par emplacement.
pub const DOSSIERS_MAX: usize = 6000;

/// Au plus tant de temps par emplacement : un disque dur lit environ 125 dossiers par seconde à froid, des milliers
/// une fois en mémoire.
pub const DUREE_MAX: Duration = Duration::from_secs(3);

/// Morceaux de noms de dossiers (casse ignorée) parcourus en premier, avec tout ce qu'ils contiennent.
pub const MOTS_PROBABLES: [&str; 11] = [
    "gta", "jeu", "game", "xbox", "rockstar", "larp", "jlvi", "vodka", "minixs", "couche", "paquet",
];

/// Au plus tant de dossiers du jeu, et de paquets, retenus.
const JEUX_MAX: usize = 20;
const PAQUETS_MAX: usize = 100;

/// Exe d'une couche, relatif au dossier du paquet, et la famille qu'il suggère, dans l'ordre de recherche.
const EXES_DE_COUCHE: [(&str, &str); 5] = [
    ("jlvi.exe", "jlvi"),
    (r"bin\jlvi.exe", "jlvi"),
    ("vodka.exe", "vodka"),
    (r"bin\vodka.exe", "vodka"),
    (r"bin\larp.exe", "larp"),
];

/// Fichiers lus dans un paquet : la première ligne seulement, sur au plus 4 Kio.
const FICHIER_BUILD: &str = "BUILD.txt";
const FICHIER_DOSSIER_JEU: &str = "game-dir.txt";
const LECTURE_MAX: u64 = 4096;

/// Dossiers jamais parcourus (casse ignorée) : système, programmes, et dossiers de construction ou de cache, longs à
/// parcourir et où ni jeu ni paquet ne se rangent.
pub const DOSSIERS_PASSES: [&str; 14] = [
    "windows",
    "windows.old",
    "program files",
    "program files (x86)",
    "programdata",
    "appdata",
    "recovery",
    "perflogs",
    "system volume information",
    "node_modules",
    "target",
    "targets",
    "cache",
    "caches",
];

/// Attributs Windows d'un dossier caché, système ou point d'analyse (jonction, lien).
const ATTRIBUTS_PASSES: u32 = 0x2 | 0x4 | 0x400;

/// Un emplacement où chercher, et le nombre de niveaux de dossiers à lire dessous.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub dossier: PathBuf,
    pub profondeur: u32,
}

/// Ce que la recherche a trouvé.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trouvailles {
    pub jeux: Vec<DossierJeu>,
    pub paquets: Vec<PaquetTrouve>,
    /// `false` si la recherche s'est arrêtée sur une de ses bornes.
    pub complete: bool,
    /// Dossiers lus.
    pub dossiers_lus: usize,
}

/// Emplacements usuels : le dossier personnel, puis la racine de chaque disque fixe, à [`PROFONDEUR_USUELLE`].
pub fn bases_usuelles(disques: &[Disque]) -> Vec<Base> {
    let mut bases = Vec::new();
    if let Some(profil) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        bases.push(Base {
            dossier: PathBuf::from(profil),
            profondeur: PROFONDEUR_USUELLE,
        });
    }
    for disque in disques {
        bases.push(Base {
            dossier: PathBuf::from(format!("{}\\", disque.racine.trim_end_matches('\\'))),
            profondeur: PROFONDEUR_USUELLE,
        });
    }
    bases
}

/// Cherche le jeu et les paquets sous `bases`, avec les bornes par défaut.
pub fn rechercher(bases: &[Base]) -> Trouvailles {
    rechercher_avec(bases, DOSSIERS_MAX, DUREE_MAX)
}

/// Cherche le jeu et les paquets sous chaque base à son tour, avec ces bornes pour chacune. Dans une base, les
/// dossiers aux noms probables et leur contenu passent en premier, puis les autres en largeur (les plus proches
/// d'abord). Un dossier déjà lu sous une base précédente ne l'est pas deux fois.
pub fn rechercher_avec(bases: &[Base], dossiers_max: usize, duree_max: Duration) -> Trouvailles {
    let mut trouvailles = Trouvailles {
        complete: true,
        ..Trouvailles::default()
    };
    let mut vus: HashSet<String> = HashSet::new();
    for base in bases {
        let debut = Instant::now();
        let mut lus = 0;
        // (dossier, niveaux restants) : les probables, puis les autres.
        let mut probables: VecDeque<(PathBuf, u32)> = VecDeque::new();
        let mut autres: VecDeque<(PathBuf, u32)> = VecDeque::from([(base.dossier.clone(), base.profondeur)]);
        while let Some((dossier, reste, probable)) = probables
            .pop_front()
            .map(|(d, r)| (d, r, true))
            .or_else(|| autres.pop_front().map(|(d, r)| (d, r, false)))
        {
            if !vus.insert(dossier.to_string_lossy().trim_end_matches('\\').to_lowercase()) {
                continue;
            }
            if lus >= dossiers_max || debut.elapsed() > duree_max {
                trouvailles.complete = false;
                break;
            }
            lus += 1;
            trouvailles.dossiers_lus += 1;
            let Some(contenu) = lire_dossier(&dossier) else {
                continue;
            };
            if contenu.a_le_fichier(FICHIER_CONFIG_JEU) && contenu.a_le_fichier(EXE_DU_TITRE) {
                if trouvailles.jeux.len() < JEUX_MAX {
                    trouvailles.jeux.push(DossierJeu {
                        dossier: dossier.to_string_lossy().into_owned(),
                    });
                }
                continue;
            }
            if let Some(paquet) = paquet_dans(&dossier, &contenu) {
                if trouvailles.paquets.len() < PAQUETS_MAX {
                    trouvailles.paquets.push(paquet);
                }
                continue;
            }
            if reste == 0 {
                continue;
            }
            for nom in contenu.dossiers {
                let file = if probable || est_probable(&nom) {
                    &mut probables
                } else {
                    &mut autres
                };
                file.push_back((dossier.join(nom), reste - 1));
            }
        }
    }
    trouvailles
}

/// Nom de dossier où un jeu ou un paquet se range souvent.
fn est_probable(nom: &str) -> bool {
    let nom = nom.to_lowercase();
    MOTS_PROBABLES.iter().any(|mot| nom.contains(mot))
}

/// Noms des fichiers (en minuscules) et des sous-dossiers à parcourir d'un dossier.
struct Contenu {
    fichiers: Vec<String>,
    dossiers: Vec<String>,
}

impl Contenu {
    fn a_le_fichier(&self, nom: &str) -> bool {
        let nom = nom.to_lowercase();
        self.fichiers.contains(&nom)
    }

    fn a_le_dossier(&self, nom: &str) -> bool {
        self.dossiers.iter().any(|d| d.eq_ignore_ascii_case(nom))
    }
}

fn lire_dossier(dossier: &Path) -> Option<Contenu> {
    let mut contenu = Contenu {
        fichiers: Vec::new(),
        dossiers: Vec::new(),
    };
    for entree in fs::read_dir(dossier).ok()?.flatten() {
        let nom = entree.file_name().to_string_lossy().into_owned();
        let Ok(genre) = entree.file_type() else {
            continue;
        };
        // Ni jonction ni lien : jamais suivis.
        if genre.is_symlink() {
            continue;
        }
        if genre.is_file() {
            contenu.fichiers.push(nom.to_lowercase());
        } else if genre.is_dir() && !est_passe(&nom) && !attributs_passes(&entree) {
            contenu.dossiers.push(nom);
        }
    }
    contenu.dossiers.sort_by_key(|nom| nom.to_lowercase());
    Some(contenu)
}

fn est_passe(nom: &str) -> bool {
    nom.starts_with(['$', '.']) || DOSSIERS_PASSES.iter().any(|passe| nom.eq_ignore_ascii_case(passe))
}

#[cfg(windows)]
fn attributs_passes(entree: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    entree
        .metadata()
        .is_ok_and(|m| m.file_attributes() & ATTRIBUTS_PASSES != 0)
}

#[cfg(not(windows))]
fn attributs_passes(_entree: &fs::DirEntry) -> bool {
    let _ = ATTRIBUTS_PASSES;
    false
}

/// Au plus tant de caractères gardés de la version d'un paquet ([`version_du_paquet`]).
pub const VERSION_MAX: usize = 120;

/// Version d'un paquet, telle que la dit la première ligne non vide de son `BUILD.txt` (`JLVI 0.5 (…)`,
/// `vodka v0.6.3 …`, `MiniXS v2.2.0-rc.1 …`), sans caractère de contrôle ni de mise en forme invisible (sens
/// d'écriture, espaces sans chasse), coupée à [`VERSION_MAX`] caractères. `None` sans `BUILD.txt` lisible ou sans
/// texte. C'est ce que la page Profils montre de la couche d'un profil, à la place des interrupteurs par version de
/// MiniXS-Launcher : JLVI ne devine pas les fonctions d'une couche à son numéro. Lecture seule, 4 Kio au plus.
pub fn version_du_paquet(dossier: &Path) -> Option<String> {
    let ligne = premiere_ligne(&dossier.join(FICHIER_BUILD))?;
    let propre: String = ligne
        .chars()
        .filter(|c| !c.is_control() && !est_invisible(*c))
        .take(VERSION_MAX)
        .collect();
    let propre = propre.trim();
    (!propre.is_empty()).then(|| propre.to_owned())
}

/// Caractère de mise en forme invisible : espaces sans chasse, marques et forçages du sens d'écriture, BOM.
fn est_invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// `dossier` est un paquet de couche : il contient l'exe d'une couche ([`EXES_DE_COUCHE`]), un fichier et non un
/// lien vers un dossier. Lecture seule (métadonnées).
pub(crate) fn est_un_paquet(dossier: &Path) -> bool {
    EXES_DE_COUCHE.iter().any(|(exe, _)| dossier.join(exe).is_file())
}

/// Le paquet que forme `dossier`, s'il contient l'exe d'une couche.
fn paquet_dans(dossier: &Path, contenu: &Contenu) -> Option<PaquetTrouve> {
    let (exe, famille_exe) = EXES_DE_COUCHE
        .into_iter()
        .find(|(exe, _)| match exe.strip_prefix(r"bin\") {
            Some(dans_bin) => contenu.a_le_dossier("bin") && dossier.join("bin").join(dans_bin).is_file(),
            None => contenu.a_le_fichier(exe),
        })?;
    let famille = premiere_ligne(&dossier.join(FICHIER_BUILD))
        .and_then(|ligne| famille_du_build(&ligne))
        .unwrap_or(famille_exe);
    Some(PaquetTrouve {
        dossier: dossier.to_string_lossy().into_owned(),
        exe: exe.to_owned(),
        famille: famille.to_owned(),
        jeu: premiere_ligne(&dossier.join(FICHIER_DOSSIER_JEU)),
    })
}

/// Famille d'après la première ligne de `BUILD.txt` : `JLVI 0.2 (…)`, `vodka v0.5.5 …`, `MiniXS …`.
fn famille_du_build(ligne: &str) -> Option<&'static str> {
    let ligne = ligne.to_lowercase();
    if ligne.starts_with("jlvi") {
        Some("jlvi")
    } else if ligne.contains("vodka") {
        Some("vodka")
    } else if ligne.contains("minixs") {
        Some("minixs")
    } else if ligne.contains("larp") {
        Some("larp")
    } else {
        None
    }
}

/// Première ligne non vide d'un petit fichier texte (BOM retiré, espaces retirés), lue sur au plus 4 Kio.
fn premiere_ligne(fichier: &Path) -> Option<String> {
    let mut octets = Vec::new();
    File::open(fichier)
        .ok()?
        .take(LECTURE_MAX)
        .read_to_end(&mut octets)
        .ok()?;
    let texte = String::from_utf8_lossy(&octets);
    let texte = texte.trim_start_matches('\u{feff}');
    texte
        .lines()
        .map(str::trim)
        .find(|ligne| !ligne.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::essais::DossierTemporaire;

    fn toucher(chemin: &Path, contenu: &str) {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, contenu).unwrap();
    }

    fn base(dossier: &Path, profondeur: u32) -> Base {
        Base {
            dossier: dossier.to_path_buf(),
            profondeur,
        }
    }

    #[test]
    fn version_du_paquet_lue_dans_build_txt() {
        let racine = DossierTemporaire::nouveau("machine-version");
        let r = racine.chemin();
        assert_eq!(version_du_paquet(r), None);
        // BOM, lignes vides, caractères de contrôle et forçage du sens d'écriture retirés.
        toucher(&r.join("BUILD.txt"), "\u{feff}\r\n\n  JLVI 0.5 (vodka 0.6.3)\u{7}\u{202e} 2026-12-12\r\nligne 2\r\n");
        assert_eq!(version_du_paquet(r).as_deref(), Some("JLVI 0.5 (vodka 0.6.3) 2026-12-12"));
        // Une ligne trop longue est coupée.
        toucher(&r.join("BUILD.txt"), &"x".repeat(VERSION_MAX + 50));
        assert_eq!(version_du_paquet(r).map(|v| v.chars().count()), Some(VERSION_MAX));
        // Rien de lisible : aucune version.
        toucher(&r.join("BUILD.txt"), "\u{200b}\t\r\n");
        assert_eq!(version_du_paquet(r), None);
    }

    #[test]
    fn trouve_le_jeu_et_les_paquets_sans_rien_ecrire() {
        let racine = DossierTemporaire::nouveau("machine-recherche");
        let r = racine.chemin();
        // Un dump au niveau 2, une installation Xbox au niveau 3, et un faux jeu sans l'exe du titre.
        toucher(&r.join(r"Jeux\GTA6\MicrosoftGame.config"), "<Game/>");
        toucher(&r.join(r"Jeux\GTA6\game_scarlett_master.exe"), "");
        toucher(&r.join(r"XboxGames\Jeu\Content\microsoftgame.config"), "<Game/>");
        toucher(&r.join(r"XboxGames\Jeu\Content\GAME_SCARLETT_MASTER.EXE"), "");
        toucher(&r.join(r"Autre\MicrosoftGame.config"), "<Game/>");
        // Trois paquets : larp (BUILD.txt avec BOM, game-dir.txt), JLVI renommé larp.exe, et vodka à plat.
        toucher(&r.join(r"Couches\larp-1.3\Larp\bin\larp.exe"), "");
        toucher(
            &r.join(r"Couches\larp-1.3\Larp\BUILD.txt"),
            "\u{feff}larp v1.3.1-rc.4\r\nreste",
        );
        toucher(
            &r.join(r"Couches\larp-1.3\Larp\game-dir.txt"),
            "\u{feff}  Q:\\Jeux\\GTA6  \r\n",
        );
        toucher(&r.join(r"Couches\jlvi-0.2\Larp\bin\larp.exe"), "");
        toucher(
            &r.join(r"Couches\jlvi-0.2\Larp\BUILD.txt"),
            "JLVI 0.2 (branche jlvi-v0.1)\n",
        );
        toucher(&r.join(r"Couches\vodka\vodka.exe"), "");
        // Passés : dossier de construction, et paquet trop profond.
        toucher(&r.join(r"projet\target\debug\jlvi.exe"), "");
        toucher(&r.join(r"a\b\c\d\jlvi.exe"), "");
        let avant = instantane(r);

        let trouvailles = rechercher(&[base(r, 3)]);
        assert!(trouvailles.complete);
        let jeux: Vec<&str> = trouvailles.jeux.iter().map(|j| j.dossier.as_str()).collect();
        assert_eq!(
            jeux,
            [
                r.join(r"Jeux\GTA6").to_string_lossy(),
                r.join(r"XboxGames\Jeu\Content").to_string_lossy()
            ]
        );
        let paquets: Vec<(String, &str, &str, Option<&str>)> = trouvailles
            .paquets
            .iter()
            .map(|p| {
                (
                    p.dossier
                        .strip_prefix(&*r.to_string_lossy())
                        .unwrap_or(&p.dossier)
                        .to_owned(),
                    p.exe.as_str(),
                    p.famille.as_str(),
                    p.jeu.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            paquets,
            [
                (r"\Couches\vodka".to_owned(), "vodka.exe", "vodka", None),
                (r"\Couches\jlvi-0.2\Larp".to_owned(), r"bin\larp.exe", "jlvi", None),
                (
                    r"\Couches\larp-1.3\Larp".to_owned(),
                    r"bin\larp.exe",
                    "larp",
                    Some(r"Q:\Jeux\GTA6")
                ),
            ]
        );
        // Rien n'a changé sous la racine : aucun fichier créé, modifié ni retiré.
        assert_eq!(instantane(r), avant);
    }

    #[test]
    fn bornes_de_la_recherche() {
        let racine = DossierTemporaire::nouveau("machine-bornes");
        let r = racine.chemin();
        for i in 0..20 {
            fs::create_dir_all(r.join(format!("d{i:02}"))).unwrap();
        }
        toucher(&r.join(r"d19\MicrosoftGame.config"), "");
        toucher(&r.join(r"d19\game_scarlett_master.exe"), "");
        let bornee = rechercher_avec(&[base(r, 1)], 5, DUREE_MAX);
        assert!(!bornee.complete);
        assert!(bornee.jeux.is_empty());
        let entiere = rechercher_avec(&[base(r, 1)], 100, DUREE_MAX);
        assert!(entiere.complete);
        assert_eq!(entiere.jeux.len(), 1);
        // Profondeur 0 : seule la base est lue.
        assert!(rechercher_avec(&[base(r, 0)], 100, DUREE_MAX).jeux.is_empty());
        // Deux bases qui se recouvrent : chaque dossier n'est lu qu'une fois.
        let double = rechercher_avec(&[base(r, 1), base(&r.join("d19"), 0)], 100, DUREE_MAX);
        assert_eq!(double.jeux.len(), 1);
        // Base absente : rien, sans erreur.
        let absente = rechercher(&[base(&r.join("absent"), 3)]);
        assert!(absente.complete && absente.jeux.is_empty() && absente.paquets.is_empty());
        // Un nom probable passe avant les autres, et son contenu aussi : trouvé en 3 lectures malgré 20 voisins.
        toucher(&r.join(r"zz-Jeux\Mon dump\MicrosoftGame.config"), "");
        toucher(&r.join(r"zz-Jeux\Mon dump\game_scarlett_master.exe"), "");
        let rapide = rechercher_avec(&[base(r, 2)], 3, DUREE_MAX);
        assert_eq!(rapide.dossiers_lus, 3);
        assert_eq!(rapide.jeux.len(), 1, "{rapide:?}");
        assert!(rapide.jeux[0].dossier.ends_with(r"zz-Jeux\Mon dump"));
        // Chaque base a ses propres bornes : la première, bornée, ne prive pas la seconde.
        let deux = rechercher_avec(&[base(r, 1), base(&r.join(r"zz-Jeux\Mon dump"), 0)], 3, DUREE_MAX);
        assert!(!deux.complete);
        assert_eq!(deux.jeux.len(), 1, "{deux:?}");
        assert!(
            est_probable("XboxGames") && est_probable("GTA VI") && est_probable("Couches") && !est_probable("Photos")
        );
    }

    #[test]
    fn emplacements_usuels_et_familles() {
        let disques = [
            Disque {
                racine: "C:".to_owned(),
                libre_mo: 1,
                total_mo: 2,
            },
            Disque {
                racine: "Q:".to_owned(),
                libre_mo: 1,
                total_mo: 2,
            },
        ];
        let bases = bases_usuelles(&disques);
        let racines: Vec<String> = bases
            .iter()
            .rev()
            .take(2)
            .map(|b| b.dossier.to_string_lossy().into_owned())
            .collect();
        assert_eq!(racines, [r"Q:\", r"C:\"]);
        assert!(bases.iter().all(|b| b.profondeur == PROFONDEUR_USUELLE));
        assert_eq!(famille_du_build("JLVI 0.2 (branche jlvi-v0.1, …)"), Some("jlvi"));
        assert_eq!(famille_du_build("vodka v0.5.5 8c65543"), Some("vodka"));
        assert_eq!(famille_du_build("larp v1.2.6-rc.2 + correctif"), Some("larp"));
        assert_eq!(famille_du_build("MiniXS x vodka"), Some("vodka"));
        assert_eq!(famille_du_build("paquet maison"), None);
        assert!(est_passe("$Recycle.Bin") && est_passe(".git") && est_passe("Program Files") && est_passe("TARGET"));
        assert!(!est_passe("Jeux") && !est_passe("XboxGames"));
    }

    /// Chemins de tout ce qui est sous `dossier`, avec la taille et la date de chaque fichier, lues sur le fichier
    /// lui-même. La date d'un dossier n'est pas comparée : NTFS la recopie en retard dans l'index de son parent.
    fn instantane(dossier: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
        let mut tout = Vec::new();
        let mut file = vec![dossier.to_path_buf()];
        while let Some(d) = file.pop() {
            for entree in fs::read_dir(&d).unwrap().flatten() {
                let meta = fs::symlink_metadata(entree.path()).unwrap();
                if meta.is_dir() {
                    tout.push((entree.path(), 0, None));
                    file.push(entree.path());
                } else {
                    tout.push((entree.path(), meta.len(), meta.modified().ok()));
                }
            }
        }
        tout.sort();
        tout
    }
}
