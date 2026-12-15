//! Exe et DLL d'un paquet : leur enregistrement, et leur ouverture verrouillée avant une partie (revue de sécurité,
//! points I2 et I3 ; règles S5 et S10).
//!
//! **Enregistrer un paquet** ([`Enregistrement`], commande `jlvi-launcher.exe enregistrer-paquet --profil X`) relève
//! l'empreinte SHA-256 de tous les `*.exe` et `*.dll` du dossier du paquet, sous-dossiers compris, et la garde dans
//! `<racine>\paquets-enregistres\<NOM>.json` (écriture atomique, [`config::ecrire_atomique`]). On le refait après
//! chaque mise à jour voulue du paquet. Le cache des shaders et la copie des sauvegardes, quand le profil les range
//! dans le paquet (`{paquet}\cache`), ne sont pas parcourus : ce sont des données que le jeu écrit.
//!
//! **Avant chaque partie**, ces fichiers sont comparés à l'enregistrement : un fichier modifié, ajouté ou retiré
//! bloque « Jouer » (garde [`crate::gardes::Garde::Binaires`]).
//!
//! - Pour l'affichage (essai, état des shaders), [`verifier_avec_cache`] passe par le cache d'empreintes.
//! - Pour la décision de jouer, [`verrouiller`] ouvre chaque fichier **une fois**, en lecture, partagé en lecture
//!   seulement : tant qu'il est ouvert, aucun autre programme ne peut l'écrire, le supprimer ni le renommer. Le
//!   fichier est haché en entier depuis cette poignée, sans cache, et son chemin final est lu sur la même poignée.
//!   [`PaquetVerrouille`] garde ces poignées jusqu'à la création du processus : l'exe lancé est le fichier vérifié,
//!   par son chemin final.
//!
//! Un lien symbolique ou une jonction dans le paquet (hors cache et copie) est refusé : JLVI ne peut pas garantir ce
//! qu'il désignera quand le jeu le suivra.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::chemins::{self, CheminFinal};
use crate::config;
use crate::empreintes::{self, CacheEmpreintes, Empreinte, EmpreinteAttendue, ErreurEmpreinte};
use crate::profils::Profil;
use crate::textes::texte_avec;

/// Dossier des enregistrements, sous la racine de JLVI.
pub const DOSSIER_ENREGISTREMENTS: &str = "paquets-enregistres";

/// Version du format d'un enregistrement.
pub const FORMAT_ENREGISTREMENT: u64 = 1;

/// Extensions relevées, casse ignorée.
pub const EXTENSIONS: [&str; 2] = ["exe", "dll"];

/// Nombre de fichiers nommés dans un refus ; les suivants sont seulement comptés.
pub const ECARTS_NOMMES_MAX: usize = 10;

/// Enregistrement du paquet d'un profil : `<racine>\paquets-enregistres\<NOM>.json`.
pub fn fichier_enregistrement(racine: &Path, profil: &str) -> PathBuf {
    racine.join(DOSSIER_ENREGISTREMENTS).join(format!("{profil}.json"))
}

// ---------------------------------------------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------------------------------------------

/// Ce qu'un fichier est devenu depuis l'enregistrement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changement {
    Modifie,
    Ajoute,
    Supprime,
}

/// Un exe ou une DLL qui diffère de l'enregistrement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ecart {
    /// Chemin relatif au paquet (`bin\streamline\sl.interposer.dll`).
    pub chemin: String,
    pub changement: Changement,
}

impl Ecart {
    /// « chemin (modifié) », comme les alertes de la surveillance.
    pub fn libelle(&self) -> String {
        let cle = match self.changement {
            Changement::Modifie => "avertissement.changement_modifie",
            Changement::Ajoute => "avertissement.changement_ajoute",
            Changement::Supprime => "avertissement.changement_supprime",
        };
        texte_avec(cle, &[("fichier", &self.chemin)])
    }
}

/// Refus de la garde des binaires, et erreurs de l'enregistrement.
#[derive(Debug)]
pub enum ErreurBinaires {
    /// Aucun enregistrement pour ce profil.
    NonEnregistre { profil: String },
    /// L'enregistrement ne se lit pas (JSON invalide, autre format).
    Illisible {
        profil: String,
        fichier: PathBuf,
        detail: String,
    },
    /// Des exe ou des DLL diffèrent de l'enregistrement.
    Ecarts { profil: String, ecarts: Vec<Ecart> },
    /// Un lien symbolique ou une jonction dans le paquet.
    Lien { chemin: PathBuf },
    /// Un dossier ou un fichier du paquet ne se lit pas (absent, verrouillé en écriture par un autre programme…).
    Lecture { chemin: PathBuf, erreur: io::Error },
}

impl ErreurBinaires {
    /// Clé du texte dans `fr.json`.
    pub fn cle(&self) -> &'static str {
        match self {
            Self::NonEnregistre { .. } => "refus.paquet_non_enregistre",
            Self::Illisible { .. } => "refus.enregistrement_illisible",
            Self::Ecarts { .. } => "refus.binaires_changes",
            Self::Lien { .. } => "refus.lien_dans_paquet",
            Self::Lecture { .. } => "erreur.lecture",
        }
    }

    /// Message en français.
    pub fn message(&self) -> String {
        let cle = self.cle();
        match self {
            Self::NonEnregistre { profil } => texte_avec(cle, &[("profil", profil)]),
            Self::Illisible {
                profil,
                fichier,
                detail,
            } => texte_avec(
                cle,
                &[
                    ("profil", profil),
                    ("fichier", &fichier.display().to_string()),
                    ("detail", detail),
                ],
            ),
            Self::Ecarts { profil, ecarts } => {
                texte_avec(cle, &[("profil", profil), ("liste", &liste_des_ecarts(ecarts))])
            }
            Self::Lien { chemin } => texte_avec(cle, &[("chemin", &chemin.display().to_string())]),
            Self::Lecture { chemin, erreur } => texte_avec(
                cle,
                &[
                    ("chemin", &chemin.display().to_string()),
                    ("detail", &erreur.to_string()),
                ],
            ),
        }
    }

    /// Explication à afficher sous le refus.
    pub fn aide(&self) -> Option<String> {
        match self {
            Self::Ecarts { profil, .. } => Some(texte_avec("aide.binaires_changes", &[("profil", profil)])),
            _ => None,
        }
    }
}

impl std::fmt::Display for ErreurBinaires {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ErreurBinaires {}

/// Les [`ECARTS_NOMMES_MAX`] premiers écarts, puis le nombre des autres.
fn liste_des_ecarts(ecarts: &[Ecart]) -> String {
    let mut morceaux: Vec<String> = ecarts.iter().take(ECARTS_NOMMES_MAX).map(Ecart::libelle).collect();
    if ecarts.len() > ECARTS_NOMMES_MAX {
        let autres = (ecarts.len() - ECARTS_NOMMES_MAX).to_string();
        morceaux.push(texte_avec("avertissement.changements_autres", &[("nombre", &autres)]));
    }
    morceaux.join(", ")
}

// ---------------------------------------------------------------------------------------------------------------
// Enregistrement
// ---------------------------------------------------------------------------------------------------------------

/// Un exe ou une DLL relevé à l'enregistrement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BinaireEnregistre {
    /// Chemin relatif au paquet, noms séparés par `\`.
    pub chemin: String,
    pub taille: u64,
    pub sha256: Empreinte,
}

/// Empreintes de tous les exe et DLL du paquet d'un profil, relevées quand l'utilisateur l'a enregistré.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enregistrement {
    pub format: u64,
    pub profil: String,
    /// Dossier du paquet (chemin final) au moment de l'enregistrement, pour information.
    pub paquet: String,
    /// Date locale de l'enregistrement (`2026-12-11 21:04:05`).
    pub date: String,
    /// Tous les exe et DLL, triés par chemin.
    pub binaires: Vec<BinaireEnregistre>,
}

impl Enregistrement {
    /// Enregistrement du paquet verrouillé : tous ses exe et DLL. `None` si l'un d'eux n'a pas pu être lu.
    pub fn du_paquet(profil: &str, paquet: &PaquetVerrouille, date: String) -> Option<Self> {
        Some(Self {
            format: FORMAT_ENREGISTREMENT,
            profil: profil.to_owned(),
            paquet: paquet.racine.as_ref()?.texte().to_owned(),
            date,
            binaires: paquet
                .releve()?
                .into_iter()
                .map(|releve| BinaireEnregistre {
                    chemin: releve.relatif,
                    taille: releve.taille,
                    sha256: releve.empreinte,
                })
                .collect(),
        })
    }

    /// Relit l'enregistrement du profil. Absent : [`ErreurBinaires::NonEnregistre`].
    pub fn charger(fichier: &Path, profil: &str) -> Result<Self, ErreurBinaires> {
        let octets = match fs::read(fichier) {
            Ok(octets) => octets,
            Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => {
                return Err(ErreurBinaires::NonEnregistre {
                    profil: profil.to_owned(),
                });
            }
            Err(erreur) => {
                return Err(ErreurBinaires::Lecture {
                    chemin: fichier.to_path_buf(),
                    erreur,
                });
            }
        };
        let illisible = |detail: String| ErreurBinaires::Illisible {
            profil: profil.to_owned(),
            fichier: fichier.to_path_buf(),
            detail,
        };
        let enregistrement: Self = serde_json::from_slice(&octets).map_err(|erreur| illisible(erreur.to_string()))?;
        if enregistrement.format != FORMAT_ENREGISTREMENT {
            return Err(illisible(format!("format {}", enregistrement.format)));
        }
        Ok(enregistrement)
    }

    /// Écrit l'enregistrement de façon atomique ; le dossier est créé s'il manque.
    pub fn enregistrer(&self, fichier: &Path) -> Result<(), config::Erreur> {
        if let Some(dossier) = fichier.parent().filter(|dossier| !dossier.as_os_str().is_empty()) {
            fs::create_dir_all(dossier).map_err(|erreur| config::erreur_ecriture(dossier, &erreur))?;
        }
        let mut contenu =
            serde_json::to_vec_pretty(self).map_err(|erreur| config::erreur_ecriture(fichier, &erreur))?;
        contenu.push(b'\n');
        config::ecrire_atomique(fichier, &contenu)
    }

    /// Fichiers qui diffèrent de l'enregistrement, triés par chemin (casse ignorée, comme Windows).
    pub fn comparer(&self, actuels: &[Releve]) -> Vec<Ecart> {
        let cle = |chemin: &str| chemin.to_lowercase();
        let mut ecarts = Vec::new();
        for actuel in actuels {
            match self
                .binaires
                .iter()
                .find(|enregistre| cle(&enregistre.chemin) == cle(&actuel.relatif))
            {
                None => ecarts.push((actuel.relatif.clone(), Changement::Ajoute)),
                Some(enregistre) if enregistre.sha256 != actuel.empreinte || enregistre.taille != actuel.taille => {
                    ecarts.push((actuel.relatif.clone(), Changement::Modifie));
                }
                Some(_) => {}
            }
        }
        for enregistre in &self.binaires {
            if !actuels
                .iter()
                .any(|actuel| cle(&actuel.relatif) == cle(&enregistre.chemin))
            {
                ecarts.push((enregistre.chemin.clone(), Changement::Supprime));
            }
        }
        ecarts.sort_by_key(|(chemin, _)| cle(chemin));
        ecarts
            .into_iter()
            .map(|(chemin, changement)| Ecart { chemin, changement })
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Le paquet d'un profil, parcouru
// ---------------------------------------------------------------------------------------------------------------

/// Un exe ou une DLL du paquet, tel qu'il est maintenant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Releve {
    /// Chemin relatif au paquet, noms séparés par `\`.
    pub relatif: String,
    pub taille: u64,
    pub empreinte: Empreinte,
}

/// Le paquet d'un profil : son dossier, son exe, et les sous-dossiers qui ne sont pas parcourus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaquetDuProfil {
    /// Dossier du paquet, tel qu'écrit dans le profil.
    pub dossier: PathBuf,
    /// Exe de la couche, relatif au paquet, noms séparés par `\`.
    pub exe: String,
    /// Sous-dossiers ignorés, relatifs au paquet, en minuscules : le cache et la copie du profil s'ils sont rangés
    /// dans le paquet (comparés sur le texte du profil, comme la surveillance).
    pub exclus: Vec<String>,
}

impl PaquetDuProfil {
    /// Paquet du profil, avec `racine` pour développer `{racine}`.
    pub fn du_profil(profil: &Profil, racine: &Path) -> Self {
        let dossier = PathBuf::from(&profil.paquet.dossier);
        let exclus = [profil.chemin_cache(racine), profil.chemin_donnees(racine)]
            .iter()
            .filter_map(|sous| relatif_sous(&dossier, sous))
            .collect();
        Self {
            exe: profil.paquet.exe.replace('/', "\\"),
            dossier,
            exclus,
        }
    }
}

/// `*.exe` ou `*.dll`, casse ignorée.
fn est_binaire(nom: &str) -> bool {
    Path::new(nom)
        .extension()
        .is_some_and(|extension| EXTENSIONS.iter().any(|connue| extension.eq_ignore_ascii_case(connue)))
}

/// Texte d'un chemin en minuscules, `\` pour séparateur, sans séparateur final.
fn normaliser(chemin: &Path) -> String {
    chemin
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Chemin de `enfant` relatif à `parent` (en minuscules) s'il est dedans, sur le texte.
fn relatif_sous(parent: &Path, enfant: &Path) -> Option<String> {
    let parent = normaliser(parent);
    let enfant = normaliser(enfant);
    let reste = enfant.strip_prefix(&parent)?.strip_prefix('\\')?;
    (!reste.is_empty()).then(|| reste.to_owned())
}

/// Exe et DLL sous `racine` (chemin relatif, chemin complet), triés par chemin relatif. Les sous-dossiers exclus ne
/// sont pas parcourus ; un lien ou une jonction est refusé.
fn lister(paquet: &PaquetDuProfil, racine: &Path) -> Result<Vec<(String, PathBuf)>, ErreurBinaires> {
    let lecture = |chemin: &Path, erreur| ErreurBinaires::Lecture {
        chemin: chemin.to_path_buf(),
        erreur,
    };
    let mut trouves = Vec::new();
    let mut a_lire = vec![(racine.to_path_buf(), String::new())];
    while let Some((dossier, prefixe)) = a_lire.pop() {
        for entree in fs::read_dir(&dossier).map_err(|e| lecture(&dossier, e))? {
            let entree = entree.map_err(|e| lecture(&dossier, e))?;
            let nom = entree.file_name().to_string_lossy().into_owned();
            let relatif = if prefixe.is_empty() {
                nom.clone()
            } else {
                format!("{prefixe}\\{nom}")
            };
            if paquet.exclus.contains(&relatif.to_lowercase()) {
                continue;
            }
            // Sous Windows, le type vient de la liste du dossier, sans suivre les liens.
            let genre = entree.file_type().map_err(|e| lecture(&entree.path(), e))?;
            if genre.is_symlink() {
                return Err(ErreurBinaires::Lien { chemin: entree.path() });
            }
            if genre.is_dir() {
                a_lire.push((entree.path(), relatif));
            } else if est_binaire(&nom) {
                trouves.push((relatif, entree.path()));
            }
        }
    }
    trouves.sort_by_key(|(relatif, _)| relatif.to_lowercase());
    Ok(trouves)
}

/// Dossier à parcourir : le chemin final du paquet s'il se lit, sinon son chemin (la lecture dira l'erreur).
fn racine_a_parcourir(paquet: &PaquetDuProfil) -> PathBuf {
    chemins::chemin_final(&paquet.dossier).map_or_else(|_| paquet.dossier.clone(), |f| f.chemin().to_path_buf())
}

/// Compare le paquet du profil à son enregistrement, empreintes prises dans le cache quand il les connaît (affichage
/// des vérifications). Rend le nombre d'exe et de DLL conformes.
pub fn verifier_avec_cache(
    profil: &Profil,
    racine: &Path,
    cache: &mut CacheEmpreintes,
) -> Result<usize, ErreurBinaires> {
    let enregistrement = Enregistrement::charger(&fichier_enregistrement(racine, &profil.nom), &profil.nom)?;
    let paquet = PaquetDuProfil::du_profil(profil, racine);
    let mut actuels = Vec::new();
    for (relatif, chemin) in lister(&paquet, &racine_a_parcourir(&paquet))? {
        let lecture = |erreur| ErreurBinaires::Lecture {
            chemin: chemin.clone(),
            erreur,
        };
        let taille = fs::metadata(&chemin).map_err(lecture)?.len();
        let empreinte = cache.empreinte(&chemin).map_err(|erreur| match erreur {
            ErreurEmpreinte::Lecture { erreur, .. } => lecture(erreur),
            autre => lecture(io::Error::other(autre.message())),
        })?;
        actuels.push(Releve {
            relatif,
            taille,
            empreinte,
        });
    }
    conformes(enregistrement.comparer(&actuels), actuels.len(), &profil.nom)
}

fn conformes(ecarts: Vec<Ecart>, nombre: usize, profil: &str) -> Result<usize, ErreurBinaires> {
    if ecarts.is_empty() {
        Ok(nombre)
    } else {
        Err(ErreurBinaires::Ecarts {
            profil: profil.to_owned(),
            ecarts,
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Ouverture verrouillée, pour la décision de jouer
// ---------------------------------------------------------------------------------------------------------------

/// Un exe ou une DLL ouvert en lecture, partagé en lecture seulement, haché en entier depuis cette poignée.
#[derive(Debug)]
pub struct BinaireVerrouille {
    /// Poignée gardée ouverte : ni écriture, ni suppression, ni renommage par un autre programme.
    fichier: File,
    /// Chemin relatif au paquet.
    pub relatif: String,
    /// Chemin final lu sur la poignée.
    pub chemin_final: CheminFinal,
    pub taille: u64,
    pub empreinte: Empreinte,
}

impl BinaireVerrouille {
    /// Ouvre `chemin` en lecture, partagé en lecture seulement, puis le hache en entier et lit son chemin final,
    /// tous deux sur cette poignée.
    pub fn ouvrir(chemin: &Path, relatif: String) -> io::Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
            options.share_mode(FILE_SHARE_READ);
        }
        let fichier = options.open(chemin)?;
        let taille = fichier.metadata()?.len();
        let empreinte = empreintes::empreinte_lecteur(&fichier)?;
        let chemin_final = chemins::chemin_final_du_fichier(&fichier)?;
        Ok(Self {
            fichier,
            relatif,
            chemin_final,
            taille,
            empreinte,
        })
    }

    /// La poignée ouverte.
    pub fn fichier(&self) -> &File {
        &self.fichier
    }
}

/// Le paquet d'un profil ouvert pour une partie : l'exe et chaque autre exe ou DLL, verrouillés jusqu'à ce que la
/// valeur soit abandonnée (après la création du processus).
#[derive(Debug)]
pub struct PaquetVerrouille {
    /// Chemin final du dossier du paquet, s'il se lit.
    racine: Option<CheminFinal>,
    /// Chemin de l'exe sous ce dossier, pour les messages.
    exe_chemin: PathBuf,
    exe: io::Result<BinaireVerrouille>,
    autres: Result<Vec<BinaireVerrouille>, ErreurBinaires>,
}

/// Ouvre l'exe du paquet puis tous ses autres exe et DLL ([`BinaireVerrouille::ouvrir`]), depuis le chemin final du
/// dossier du paquet. Rien n'est gardé en cache.
pub fn verrouiller(paquet: &PaquetDuProfil) -> PaquetVerrouille {
    let racine = chemins::chemin_final(&paquet.dossier);
    let base = racine
        .as_ref()
        .map_or_else(|_| paquet.dossier.clone(), |f| f.chemin().to_path_buf());
    // Le nom relatif garde `\` (format de l'enregistrement) ; le chemin ouvert prend les barres du système.
    let exe_chemin = base.join(paquet.exe.replace('\\', std::path::MAIN_SEPARATOR_STR));
    let exe = BinaireVerrouille::ouvrir(&exe_chemin, paquet.exe.clone());
    let autres = match &racine {
        Ok(_) => lister(paquet, &base).and_then(|liste| {
            liste
                .into_iter()
                .filter(|(relatif, _)| !relatif.eq_ignore_ascii_case(&paquet.exe))
                .map(|(relatif, chemin)| {
                    BinaireVerrouille::ouvrir(&chemin, relatif)
                        .map_err(|erreur| ErreurBinaires::Lecture { chemin, erreur })
                })
                .collect()
        }),
        Err(erreur) => Err(ErreurBinaires::Lecture {
            chemin: paquet.dossier.clone(),
            erreur: io::Error::new(erreur.kind(), erreur.to_string()),
        }),
    };
    PaquetVerrouille {
        racine: racine.ok(),
        exe_chemin,
        exe,
        autres,
    }
}

impl PaquetVerrouille {
    /// Chemin final du dossier du paquet.
    pub fn racine(&self) -> Option<&CheminFinal> {
        self.racine.as_ref()
    }

    /// L'exe verrouillé, s'il a pu être ouvert.
    pub fn exe(&self) -> Option<&BinaireVerrouille> {
        self.exe.as_ref().ok()
    }

    /// Empreinte de l'exe verrouillé, comparée à celle du profil (S10) : `sha256` complet s'il est relevé, sinon
    /// `sha256_debut`. Mêmes refus que [`CacheEmpreintes::verifier_exe`].
    pub fn empreinte_exe(&self, profil: &Profil) -> Result<Empreinte, ErreurEmpreinte> {
        let paquet = &profil.paquet;
        let attendue = EmpreinteAttendue::lire(paquet.sha256.as_deref().unwrap_or(&paquet.sha256_debut))?;
        let exe = match &self.exe {
            Ok(exe) => exe,
            Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => {
                return Err(ErreurEmpreinte::ExeAbsent {
                    exe: self.exe_chemin.clone(),
                });
            }
            Err(erreur) => {
                return Err(ErreurEmpreinte::Lecture {
                    chemin: self.exe_chemin.clone(),
                    erreur: io::Error::new(erreur.kind(), erreur.to_string()),
                });
            }
        };
        if attendue.correspond(&exe.empreinte) {
            Ok(exe.empreinte)
        } else {
            Err(ErreurEmpreinte::Differente {
                exe: self.exe_chemin.clone(),
                profil: profil.nom.clone(),
                calculee: exe.empreinte,
                attendue,
            })
        }
    }

    /// Tous les exe et DLL verrouillés, l'exe compris ; `None` si l'un d'eux n'a pas pu être ouvert ou lu.
    pub fn releve(&self) -> Option<Vec<Releve>> {
        let exe = self.exe.as_ref().ok()?;
        let autres = self.autres.as_ref().ok()?;
        let mut releve: Vec<Releve> = std::iter::once(exe)
            .chain(autres)
            .map(|binaire| Releve {
                relatif: binaire.relatif.clone(),
                taille: binaire.taille,
                empreinte: binaire.empreinte,
            })
            .collect();
        releve.sort_by_key(|binaire| binaire.relatif.to_lowercase());
        Some(releve)
    }

    /// Compare les fichiers verrouillés à l'enregistrement du profil. Rend le nombre d'exe et de DLL conformes.
    pub fn comparer(&self, profil: &Profil, racine: &Path) -> Result<usize, ErreurBinaires> {
        let enregistrement = Enregistrement::charger(&fichier_enregistrement(racine, &profil.nom), &profil.nom)?;
        if let Err(erreur) = &self.autres {
            return Err(copie_de(erreur));
        }
        let actuels = match &self.exe {
            Ok(_) => self.releve().unwrap_or_default(),
            // Exe absent ou illisible : les autres fichiers sont comparés, et l'exe compte comme retiré.
            Err(_) => self
                .autres
                .iter()
                .flatten()
                .map(|binaire| Releve {
                    relatif: binaire.relatif.clone(),
                    taille: binaire.taille,
                    empreinte: binaire.empreinte,
                })
                .collect(),
        };
        conformes(enregistrement.comparer(&actuels), actuels.len(), &profil.nom)
    }

    /// Met en cache les empreintes calculées ici, sous le chemin final de chaque fichier et sous son chemin dans le
    /// dossier du paquet écrit dans le profil : l'affichage qui suit ne relit aucun fichier.
    pub fn noter_dans(&self, cache: &mut CacheEmpreintes, paquet: &PaquetDuProfil) {
        for binaire in self.exe.iter().chain(self.autres.iter().flatten()) {
            cache.noter(binaire.chemin_final.chemin(), &binaire.fichier, binaire.empreinte);
            cache.noter(
                &paquet.dossier.join(&binaire.relatif),
                &binaire.fichier,
                binaire.empreinte,
            );
        }
    }

    /// Erreur rencontrée en ouvrant les autres exe et DLL, s'il y en a une.
    pub fn erreur(&self) -> Option<&ErreurBinaires> {
        self.autres.as_ref().err()
    }
}

/// Copie d'une erreur (les erreurs d'entrée-sortie ne se clonent pas).
fn copie_de(erreur: &ErreurBinaires) -> ErreurBinaires {
    match erreur {
        ErreurBinaires::NonEnregistre { profil } => ErreurBinaires::NonEnregistre { profil: profil.clone() },
        ErreurBinaires::Illisible {
            profil,
            fichier,
            detail,
        } => ErreurBinaires::Illisible {
            profil: profil.clone(),
            fichier: fichier.clone(),
            detail: detail.clone(),
        },
        ErreurBinaires::Ecarts { profil, ecarts } => ErreurBinaires::Ecarts {
            profil: profil.clone(),
            ecarts: ecarts.clone(),
        },
        ErreurBinaires::Lien { chemin } => ErreurBinaires::Lien { chemin: chemin.clone() },
        ErreurBinaires::Lecture { chemin, erreur } => ErreurBinaires::Lecture {
            chemin: chemin.clone(),
            erreur: io::Error::new(erreur.kind(), erreur.to_string()),
        },
    }
}

/// Clés de `fr.json` utilisées par ce module (vérifiées par les tests).
pub const CLES_TEXTE: &[&str] = &[
    "refus.paquet_non_enregistre",
    "refus.enregistrement_illisible",
    "refus.binaires_changes",
    "refus.lien_dans_paquet",
    "erreur.lecture",
    "aide.binaires_changes",
    "avertissement.changement_modifie",
    "avertissement.changement_ajoute",
    "avertissement.changement_supprime",
    "avertissement.changements_autres",
];

#[cfg(all(test, windows))]
mod tests;
