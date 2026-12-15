//! Journaux du lanceur (tâche T1C, fonction 8 du par. 4.1).
//!
//! - [`JournalLanceur`] : `journaux\jlvi.log`, une ligne horodatée par action du lanceur (copies, refus et leur
//!   raison, lancements, codes de sortie). Le fichier est ouvert en ajout seulement : il n'est jamais tronqué ni
//!   réécrit.
//! - [`creer_journal_partie`] : le journal d'une partie, `journaux\<profil>-AAAAMMJJ-HHMMSS.log`, puis `-2`, `-3`…
//!   en cas de collision. La création est exclusive (`create_new`) : un journal existant n'est jamais écrasé.
//!   [`prochain_journal_partie`] donne le nom qui serait pris, sans rien créer (essai à blanc), et
//!   [`lire_nom_journal_partie`] relit un nom (parties sans bilan).
//! - [`Assainisseur`] : la version d'un journal à partager (par. 4.2). Les chemins de profil Windows
//!   (`C:\Users\<nom>\…`) deviennent `%UTILISATEUR%\…`, le dossier du jeu `%DOSSIER_DU_JEU%`, le nom d'utilisateur
//!   `<UTILISATEUR>`, le nom du PC `<PC>`, les adresses e-mail `<COURRIEL>` et les identifiants de la forme
//!   `nom#chiffres` `<IDENTIFIANT>`. Les noms propres à ce PC sont lus dans l'environnement
//!   ([`Assainisseur::depuis_environnement`]), jamais écrits dans le code.
//! - [`etat_chauffe`] et [`SuiviChauffe`] (jalon 201) : où en est la chauffe des shaders d'après le journal du jeu
//!   lu pendant la partie, avec le verdict chaud, froid ou inconnu de `cold-start-check.py` (banc,
//!   `opti\bench`) ; [`pipelines_en_cours`] rend le dernier compte de pipelines en création, et [`texte_chauffe`]
//!   la phrase française à afficher. [`LectureAuFil`] lit le journal de la partie en cours en lecture seule, sans
//!   gêner le jeu qui l'écrit, et [`etat_chauffe_du_fichier`] juge un journal d'après ses
//!   [`TAILLE_MAX_CHAUFFE`] premiers octets. [`SuiteDuJournal`] relit un journal par sa suite seulement, à partir
//!   de la position mémorisée, mémoire bornée (page Shaders, relue toutes les 5 s pendant la partie).
//!
//! Les horodatages sont en heure locale ([`Horodatage::maintenant`]). Ce module n'affiche aucun texte : les messages
//! du journal du lanceur viennent des clés `journal.action.*` de [`crate::textes`], ceux de la chauffe des clés
//! `shaders.chauffe.*`. Un journal lu n'est jamais interprété (règle S12) : l'assainissement ne fait que remplacer
//! du texte, et la chauffe ne fait que relever des nombres.

use std::borrow::Cow;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::textes;

/// Nom du journal du lanceur, dans le dossier des journaux.
pub const NOM_JOURNAL_LANCEUR: &str = "jlvi.log";

/// Rang le plus élevé essayé pour un journal de partie (`-9999`).
pub const RANG_MAX: u32 = 9999;

/// Longueur maximale du profil relu dans un nom de journal : celle de `prefixe_journal` d'un profil.
const LONGUEUR_PREFIXE_MAX: usize = 64;

/// Octets lus au plus au début d'un journal de partie pour juger sa chauffe ([`etat_chauffe_du_fichier`], page
/// Shaders) : la chauffe se décide dans les premières minutes, et une partie de plusieurs heures en écrit quelques Mo.
pub const TAILLE_MAX_CHAUFFE: u64 = 128 * 1024 * 1024;

/// Remplace un dossier de profil Windows (`C:\Users\<nom>`) dans un journal assaini.
pub const JETON_DOSSIER_PROFIL: &str = "%UTILISATEUR%";
/// Remplace le dossier du jeu dans un journal assaini.
pub const JETON_DOSSIER_DU_JEU: &str = "%DOSSIER_DU_JEU%";
/// Remplace le nom d'utilisateur seul dans un journal assaini.
pub const JETON_UTILISATEUR: &str = "<UTILISATEUR>";
/// Remplace le nom du PC dans un journal assaini.
pub const JETON_PC: &str = "<PC>";
/// Remplace une adresse e-mail dans un journal assaini.
pub const JETON_COURRIEL: &str = "<COURRIEL>";
/// Remplace un identifiant de la forme `nom#chiffres` dans un journal assaini.
pub const JETON_IDENTIFIANT: &str = "<IDENTIFIANT>";

// ---------------------------------------------------------------------------------------------------------------
// Horodatage
// ---------------------------------------------------------------------------------------------------------------

/// Date et heure à la seconde, sans fuseau (heure locale pour [`Horodatage::maintenant`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Horodatage {
    annee: u16,
    mois: u8,
    jour: u8,
    heure: u8,
    minute: u8,
    seconde: u8,
}

impl Horodatage {
    /// Horodatage vérifié : année 1 à 9999, date du calendrier grégorien, heure de 00:00:00 à 23:59:59.
    pub fn nouveau(annee: u16, mois: u8, jour: u8, heure: u8, minute: u8, seconde: u8) -> Option<Self> {
        let valide = (1..=9999).contains(&annee)
            && (1..=12).contains(&mois)
            && (1..=jours_du_mois(annee, mois)).contains(&jour)
            && heure < 24
            && minute < 60
            && seconde < 60;
        valide.then_some(Self {
            annee,
            mois,
            jour,
            heure,
            minute,
            seconde,
        })
    }

    /// L'heure locale du PC (`GetLocalTime` sous Windows, temps universel ailleurs).
    pub fn maintenant() -> Self {
        heure_locale().unwrap_or_else(heure_universelle)
    }

    /// Horodatage en temps universel d'un nombre de secondes depuis le 1er janvier 1970 (borné à l'an 9999).
    pub fn depuis_unix_utc(secondes: u64) -> Self {
        const MAX: u64 = 253_402_300_799; // 9999-12-31 23:59:59
        let secondes = secondes.min(MAX);
        let jours = secondes / 86_400;
        let reste = secondes % 86_400;
        let (annee, mois, jour) = civil_depuis_jours(jours);
        Self {
            annee,
            mois,
            jour,
            heure: (reste / 3600) as u8,
            minute: (reste % 3600 / 60) as u8,
            seconde: (reste % 60) as u8,
        }
    }

    /// `AAAAMMJJ-HHMMSS`, pour un nom de fichier.
    pub fn pour_nom_de_fichier(&self) -> String {
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            self.annee, self.mois, self.jour, self.heure, self.minute, self.seconde
        )
    }

    /// `AAAA-MM-JJ HH:MM:SS`, pour une ligne de journal.
    pub fn pour_journal(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.annee, self.mois, self.jour, self.heure, self.minute, self.seconde
        )
    }
}

fn est_bissextile(annee: u16) -> bool {
    (annee.is_multiple_of(4) && !annee.is_multiple_of(100)) || annee.is_multiple_of(400)
}

fn jours_du_mois(annee: u16, mois: u8) -> u8 {
    match mois {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if est_bissextile(annee) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Date grégorienne d'un nombre de jours depuis le 1er janvier 1970 (algorithme « civil from days » de Howard
/// Hinnant, domaine public), pour des jours positifs.
fn civil_depuis_jours(jours: u64) -> (u16, u8, u8) {
    let z = jours + 719_468;
    let ere = z / 146_097;
    let jour_de_l_ere = z - ere * 146_097;
    let annee_de_l_ere =
        (jour_de_l_ere - jour_de_l_ere / 1460 + jour_de_l_ere / 36_524 - jour_de_l_ere / 146_096) / 365;
    let jour_de_l_annee = jour_de_l_ere - (365 * annee_de_l_ere + annee_de_l_ere / 4 - annee_de_l_ere / 100);
    let mois_decale = (5 * jour_de_l_annee + 2) / 153;
    let jour = jour_de_l_annee - (153 * mois_decale + 2) / 5 + 1;
    let mois = if mois_decale < 10 {
        mois_decale + 3
    } else {
        mois_decale - 9
    };
    let annee = annee_de_l_ere + ere * 400 + u64::from(mois <= 2);
    (annee as u16, mois as u8, jour as u8)
}

fn heure_universelle() -> Horodatage {
    let secondes = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Horodatage::depuis_unix_utc(secondes)
}

#[cfg(windows)]
fn heure_locale() -> Option<Horodatage> {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    let mut t = SYSTEMTIME::default();
    // SAFETY: GetLocalTime remplit la structure pointée, qui vit sur la pile pendant tout l'appel. La fonction ne
    // peut pas échouer et ne garde pas le pointeur.
    unsafe { GetLocalTime(&mut t) };
    Horodatage::nouveau(
        t.wYear,
        u8::try_from(t.wMonth).ok()?,
        u8::try_from(t.wDay).ok()?,
        u8::try_from(t.wHour).ok()?,
        u8::try_from(t.wMinute).ok()?,
        u8::try_from(t.wSecond).ok()?,
    )
}

/// Sous Linux : `localtime_r`, avec le fuseau du système (`TZ`, `/etc/localtime`).
#[cfg(not(windows))]
fn heure_locale() -> Option<Horodatage> {
    // SAFETY: time(2) avec un pointeur nul rend seulement l'heure.
    let maintenant = unsafe { libc::time(std::ptr::null_mut()) };
    // SAFETY: structure de données simple, remplie par localtime_r.
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: les deux pointeurs visent des variables locales vivantes pendant l'appel ; localtime_r ne les garde pas.
    if unsafe { libc::localtime_r(&maintenant, &mut t) }.is_null() {
        return None;
    }
    Horodatage::nouveau(
        u16::try_from(t.tm_year + 1900).ok()?,
        u8::try_from(t.tm_mon + 1).ok()?,
        u8::try_from(t.tm_mday).ok()?,
        u8::try_from(t.tm_hour).ok()?,
        u8::try_from(t.tm_min).ok()?,
        // Seconde intercalaire (60) ramenée à 59.
        u8::try_from(t.tm_sec.min(59)).ok()?,
    )
}

// ---------------------------------------------------------------------------------------------------------------
// Journal du lanceur : jlvi.log, en ajout seulement
// ---------------------------------------------------------------------------------------------------------------

/// Le journal du lanceur, `jlvi.log`, en ajout seulement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalLanceur {
    chemin: PathBuf,
}

impl JournalLanceur {
    /// Le journal `jlvi.log` du dossier des journaux (`<racine>\journaux`). Rien n'est créé avant la première ligne.
    pub fn dans(dossier_journaux: impl AsRef<Path>) -> Self {
        Self {
            chemin: dossier_journaux.as_ref().join(NOM_JOURNAL_LANCEUR),
        }
    }

    /// Chemin du fichier `jlvi.log`.
    pub fn chemin(&self) -> &Path {
        &self.chemin
    }

    /// Ajoute une entrée horodatée à l'heure locale.
    pub fn ajouter(&self, message: &str) -> io::Result<()> {
        self.ajouter_a(Horodatage::maintenant(), message)
    }

    /// Ajoute une entrée avec l'horodatage donné, sous la forme `AAAA-MM-JJ HH:MM:SS  message`.
    ///
    /// Le dossier est créé s'il manque. Le fichier est ouvert en ajout (jamais tronqué) et l'entrée est écrite en
    /// une seule fois. Un message sur plusieurs lignes donne des lignes de suite décalées, pour qu'aucune ne passe
    /// pour une entrée ; les autres caractères de contrôle (sauf la tabulation) deviennent `�`.
    pub fn ajouter_a(&self, quand: Horodatage, message: &str) -> io::Result<()> {
        if let Some(dossier) = self.chemin.parent() {
            fs::create_dir_all(dossier)?;
        }
        let entree = entree_horodatee(quand, message);
        let mut fichier = OpenOptions::new().append(true).create(true).open(&self.chemin)?;
        fichier.write_all(entree.as_bytes())
    }
}

fn entree_horodatee(quand: Horodatage, message: &str) -> String {
    let horodatage = quand.pour_journal();
    let marge = " ".repeat(horodatage.len() + 2);
    let message = message.replace("\r\n", "\n").replace('\r', "\n");
    let message = message.trim_end_matches('\n');
    let mut entree = String::with_capacity(message.len() + horodatage.len() + 4);
    for (rang, ligne) in message.split('\n').enumerate() {
        if rang == 0 {
            entree.push_str(&horodatage);
            entree.push_str("  ");
        } else {
            entree.push_str(&marge);
        }
        entree.extend(
            ligne
                .chars()
                .map(|c| if c.is_control() && c != '\t' { '\u{FFFD}' } else { c }),
        );
        entree.push('\n');
    }
    entree
}

// ---------------------------------------------------------------------------------------------------------------
// Journaux de partie : <profil>-AAAAMMJJ-HHMMSS.log, puis -2, -3…
// ---------------------------------------------------------------------------------------------------------------

/// Nom d'un journal de partie, relu par [`lire_nom_journal_partie`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NomJournalPartie {
    /// Profil tel qu'il est écrit dans le nom du fichier (caractères interdits déjà remplacés par `_`).
    pub profil: String,
    /// Heure de début de la partie.
    pub horodatage: Horodatage,
    /// 1 pour le premier journal de cette seconde, puis 2, 3…
    pub rang: u32,
}

/// Nom du journal de partie : `<profil>-AAAAMMJJ-HHMMSS.log` au rang 1 (ou 0), `<profil>-AAAAMMJJ-HHMMSS-<rang>.log`
/// ensuite.
///
/// Dans le profil, les caractères interdits dans un nom de fichier Windows (`<>:"/\|?*` et les caractères de
/// contrôle) deviennent `_`, et les espaces et points de fin sont retirés. Un profil vide après cela est refusé
/// (`InvalidInput`).
pub fn nom_journal_partie(profil: &str, quand: Horodatage, rang: u32) -> io::Result<String> {
    let profil = segment_de_profil(profil)?;
    let horodatage = quand.pour_nom_de_fichier();
    Ok(if rang <= 1 {
        format!("{profil}-{horodatage}.log")
    } else {
        format!("{profil}-{horodatage}-{rang}.log")
    })
}

/// Crée le journal d'une partie dans le dossier des journaux (créé s'il manque) et rend son chemin et le fichier,
/// ouvert en ajout, prêt à recevoir la sortie standard et la sortie d'erreur du processus.
///
/// Le premier nom libre parmi `<profil>-AAAAMMJJ-HHMMSS.log`, `…-2.log`, `…-3.log`… jusqu'à [`RANG_MAX`] est pris
/// par une création exclusive : un fichier existant n'est jamais ouvert ni écrasé, même si un autre processus crée
/// le même nom au même instant.
pub fn creer_journal_partie(
    dossier_journaux: impl AsRef<Path>,
    profil: &str,
    quand: Horodatage,
) -> io::Result<(PathBuf, File)> {
    let dossier = dossier_journaux.as_ref();
    fs::create_dir_all(dossier)?;
    for rang in 1..=RANG_MAX {
        let chemin = dossier.join(nom_journal_partie(profil, quand, rang)?);
        match OpenOptions::new().append(true).create_new(true).open(&chemin) {
            Ok(fichier) => return Ok((chemin, fichier)),
            Err(erreur) if erreur.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(erreur) => return Err(erreur),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// Chemin que prendrait [`creer_journal_partie`] maintenant, sans rien créer (essai à blanc).
pub fn prochain_journal_partie(
    dossier_journaux: impl AsRef<Path>,
    profil: &str,
    quand: Horodatage,
) -> io::Result<PathBuf> {
    let dossier = dossier_journaux.as_ref();
    for rang in 1..=RANG_MAX {
        let chemin = dossier.join(nom_journal_partie(profil, quand, rang)?);
        if !fs::exists(&chemin)? {
            return Ok(chemin);
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// Relit un nom de journal de partie (`<profil>-AAAAMMJJ-HHMMSS[-<rang>].log`). Tout autre nom (`jlvi.log`,
/// `parties.csv`…) donne `None`, comme un profil qui n'est pas un préfixe de journal permis (lettres sans accent,
/// chiffres, `-` et `_`, 64 caractères au plus) ou qui est un nom réservé de Windows (`NUL`, `CON`, `COM1`…) : un tel
/// nom ne vient pas du lanceur, et il ne doit jamais devenir un chemin.
pub fn lire_nom_journal_partie(nom: &str) -> Option<NomJournalPartie> {
    let base = nom.strip_suffix(".log")?;
    if crate::config::est_nom_reserve_windows(nom) {
        return None;
    }
    if let Some((avant, suffixe)) = base.rsplit_once('-')
        && let Some(rang) = lire_rang(suffixe)
        && let Some((profil, horodatage)) = lire_profil_et_horodatage(avant)
    {
        return Some(NomJournalPartie {
            profil: profil.to_string(),
            horodatage,
            rang,
        });
    }
    let (profil, horodatage) = lire_profil_et_horodatage(base)?;
    Some(NomJournalPartie {
        profil: profil.to_string(),
        horodatage,
        rang: 1,
    })
}

/// Nom nu d'un journal de partie : sans dossier, lecteur, flux nommé ni caractère de contrôle, ni nom réservé de Windows
/// (`NUL`, `CON`, `COM1`…, avec ou sans extension), et de la forme `<profil>-AAAAMMJJ-HHMMSS[-rang].log`, le profil
/// suivant la règle des préfixes de journal ([`lire_nom_journal_partie`] : ni point ni espace final).
pub fn nom_de_journal_permis(nom: &str) -> bool {
    !nom.is_empty()
        && nom.len() <= 255
        && !nom.starts_with('.')
        && !crate::config::est_nom_reserve_windows(nom)
        && !nom
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        && Path::new(nom).file_name().and_then(|f| f.to_str()) == Some(nom)
        && lire_nom_journal_partie(nom).is_some()
}

fn segment_de_profil(profil: &str) -> io::Result<String> {
    let segment: String = profil
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let segment = segment.trim_end_matches(['.', ' ']);
    if segment.is_empty() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    Ok(segment.to_string())
}

fn lire_rang(texte: &str) -> Option<u32> {
    if texte.is_empty() || texte.len() > 4 || texte.starts_with('0') || !texte.bytes().all(|o| o.is_ascii_digit()) {
        return None;
    }
    texte.parse::<u32>().ok().filter(|rang| (2..=RANG_MAX).contains(rang))
}

/// `<profil>-AAAAMMJJ-HHMMSS` → (profil, horodatage).
fn lire_profil_et_horodatage(texte: &str) -> Option<(&str, Horodatage)> {
    let coupe = texte.len().checked_sub(15)?;
    if !texte.is_char_boundary(coupe) {
        return None;
    }
    let (avant, date) = texte.split_at(coupe);
    let profil = avant.strip_suffix('-').filter(|p| {
        crate::config::est_nom_court(p, LONGUEUR_PREFIXE_MAX) && !crate::config::est_nom_reserve_windows(p)
    })?;
    let octets = date.as_bytes();
    if octets[8] != b'-' || !octets[..8].iter().chain(&octets[9..]).all(u8::is_ascii_digit) {
        return None;
    }
    let horodatage = Horodatage::nouveau(
        date[0..4].parse().ok()?,
        date[4..6].parse().ok()?,
        date[6..8].parse().ok()?,
        date[9..11].parse().ok()?,
        date[11..13].parse().ok()?,
        date[13..15].parse().ok()?,
    )?;
    Some((profil, horodatage))
}

// ---------------------------------------------------------------------------------------------------------------
// Assainissement pour le partage
// ---------------------------------------------------------------------------------------------------------------

/// Noms qui ne désignent personne : un dossier `C:\Users\Public` reste tel quel, et un nom d'utilisateur ou de PC
/// pareil n'est pas remplacé partout dans le texte.
const NOMS_GABARITS: &[&str] = &[
    "public",
    "default",
    "default user",
    "defaultuser0",
    "all users",
    "user",
    "users",
    "utilisateur",
    "admin",
    "administrateur",
    "administrator",
    "invité",
    "invite",
    "guest",
    "owner",
    "workgroup",
];

/// Rend une version d'un journal à partager, sans donnée personnelle.
///
/// Remplacements, dans cet ordre, sur chaque ligne :
/// 1. les chemins connus, le plus long d'abord : dossier du jeu → `%DOSSIER_DU_JEU%`, dossier de profil →
///    `%UTILISATEUR%` ; la casse et les séparateurs (`\`, `/`, `\\` du JSON) sont libres ;
/// 2. tout autre dossier de profil Windows, `C:\Users\<nom>` (sur tout lecteur), `/c/Users/<nom>` ou
///    `/mnt/c/Users/<nom>` → `%UTILISATEUR%` (sauf `Public`, `Default`…) ;
/// 3. les adresses e-mail → `<COURRIEL>` ;
/// 4. les identifiants `nom#chiffres` (nom de 2 caractères au moins, 4 chiffres au moins) → `<IDENTIFIANT>` ;
/// 5. les noms du PC connus, en mot entier sans casse, puis les noms Windows par défaut `DESKTOP-xxxxxxx` et
///    `LAPTOP-xxxxxxx` → `<PC>` ;
/// 6. les noms d'utilisateur connus, en mot entier sans casse → `<UTILISATEUR>`.
///
/// Un nom de moins de 3 caractères ou un nom gabarit (`user`, `admin`…) n'est pas remplacé seul dans le texte ; les
/// chemins qui le contiennent le sont toujours.
#[derive(Clone, Debug, Default)]
pub struct Assainisseur {
    /// Chemins connus (composants, jeton), le plus long d'abord ; le premier composant est un lecteur `X:`.
    chemins: Vec<(Vec<Vec<char>>, &'static str)>,
    /// Noms du PC, le plus long d'abord.
    machines: Vec<Vec<char>>,
    /// Noms d'utilisateur, le plus long d'abord.
    utilisateurs: Vec<Vec<char>>,
}

impl Assainisseur {
    /// Assainisseur sans nom propre à un PC : seulement les règles générales (dossiers de profil, adresses,
    /// identifiants, noms Windows par défaut).
    pub fn nouveau() -> Self {
        Self::default()
    }

    /// Assainisseur avec les noms de ce PC, lus dans l'environnement : `USERPROFILE`, `USERNAME`, `COMPUTERNAME` et
    /// `USERDOMAIN`.
    pub fn depuis_environnement() -> Self {
        Self::depuis_variables(|nom| std::env::var_os(nom))
    }

    /// Comme [`Assainisseur::depuis_environnement`], avec les variables lues par `lire` (variable absente : `None`).
    pub fn depuis_variables(lire: impl Fn(&str) -> Option<OsString>) -> Self {
        let valeur = |nom: &str| {
            lire(nom)
                .map(|v| v.to_string_lossy().trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let mut assainisseur = Self::nouveau();
        if let Some(profil) = valeur("USERPROFILE") {
            assainisseur = assainisseur.avec_dossier_profil(profil);
        }
        if let Some(nom) = valeur("USERNAME") {
            assainisseur = assainisseur.avec_utilisateur(&nom);
        }
        for variable in ["COMPUTERNAME", "USERDOMAIN"] {
            if let Some(nom) = valeur(variable) {
                assainisseur = assainisseur.avec_machine(&nom);
            }
        }
        assainisseur
    }

    /// Ajoute un dossier de profil (par exemple la valeur de `USERPROFILE`), remplacé par `%UTILISATEUR%`. Un chemin
    /// qui ne commence pas par un lecteur `X:` suivi d'au moins un dossier est ignoré.
    pub fn avec_dossier_profil(mut self, chemin: impl AsRef<Path>) -> Self {
        self.ajouter_chemin(chemin.as_ref(), JETON_DOSSIER_PROFIL);
        self
    }

    /// Ajoute le dossier du jeu, remplacé par `%DOSSIER_DU_JEU%` (avant le dossier de profil qui le contient).
    pub fn avec_dossier_du_jeu(mut self, chemin: impl AsRef<Path>) -> Self {
        self.ajouter_chemin(chemin.as_ref(), JETON_DOSSIER_DU_JEU);
        self
    }

    /// Ajoute un nom d'utilisateur, remplacé par `<UTILISATEUR>` en mot entier.
    pub fn avec_utilisateur(mut self, nom: &str) -> Self {
        ajouter_nom(&mut self.utilisateurs, nom);
        self
    }

    /// Ajoute un nom de PC (ou de domaine), remplacé par `<PC>` en mot entier.
    pub fn avec_machine(mut self, nom: &str) -> Self {
        ajouter_nom(&mut self.machines, nom);
        self
    }

    /// Rend le texte assaini. Les fins de ligne (`\n` ou `\r\n`) sont gardées telles quelles.
    pub fn assainir(&self, texte: &str) -> String {
        texte
            .split_inclusive('\n')
            .map(|ligne| self.assainir_ligne(ligne))
            .collect()
    }

    /// Écrit dans `destination` (créé, jamais écrasé : `AlreadyExists` s'il existe) la version assainie du journal
    /// `source`, qui n'est pas modifié. Un octet qui n'est pas de l'UTF-8 devient `�`. En cas d'erreur pendant
    /// l'écriture, le fichier `destination` à moitié écrit est retiré.
    pub fn assainir_fichier(&self, source: impl AsRef<Path>, destination: impl AsRef<Path>) -> io::Result<()> {
        let mut entree = BufReader::new(File::open(source.as_ref())?);
        let destination = destination.as_ref();
        let fichier = OpenOptions::new().write(true).create_new(true).open(destination)?;
        let mut sortie = BufWriter::new(fichier);
        let resultat = self.copier_assaini(&mut entree, &mut sortie);
        drop(sortie);
        if resultat.is_err() {
            let _ = fs::remove_file(destination);
        }
        resultat
    }

    fn copier_assaini(&self, entree: &mut impl BufRead, sortie: &mut impl Write) -> io::Result<()> {
        let mut tampon = Vec::new();
        loop {
            tampon.clear();
            if entree.read_until(b'\n', &mut tampon)? == 0 {
                break;
            }
            sortie.write_all(self.assainir_ligne(&String::from_utf8_lossy(&tampon)).as_bytes())?;
        }
        sortie.flush()
    }

    fn ajouter_chemin(&mut self, chemin: &Path, jeton: &'static str) {
        let texte = chemin.to_string_lossy();
        let mut composants: Vec<&str> = texte.split(['\\', '/']).filter(|c| !c.is_empty()).collect();
        if composants.first() == Some(&"?") {
            composants.remove(0); // préfixe \\?\ d'un chemin final
        }
        let commence_par_un_lecteur = composants.first().is_some_and(|c| {
            let o = c.as_bytes();
            o.len() == 2 && o[0].is_ascii_alphabetic() && o[1] == b':'
        });
        if !commence_par_un_lecteur || composants.len() < 2 {
            return;
        }
        let composants: Vec<Vec<char>> = composants.iter().map(|c| c.chars().collect()).collect();
        if !self.chemins.iter().any(|(connus, _)| *connus == composants) {
            self.chemins.push((composants, jeton));
            self.chemins
                .sort_by_key(|(composants, _)| std::cmp::Reverse(composants.len()));
        }
    }

    fn assainir_ligne(&self, ligne: &str) -> String {
        let mut c: Vec<char> = ligne.chars().collect();
        for (composants, jeton) in &self.chemins {
            c = remplacer(&c, jeton, |c, i| trouver_chemin_connu(c, i, composants));
        }
        c = remplacer(&c, JETON_DOSSIER_PROFIL, trouver_dossier_profil);
        c = remplacer(&c, JETON_COURRIEL, trouver_courriel);
        c = remplacer(&c, JETON_IDENTIFIANT, trouver_identifiant);
        for nom in &self.machines {
            c = remplacer(&c, JETON_PC, |c, i| trouver_mot(c, i, nom));
        }
        c = remplacer(&c, JETON_PC, trouver_nom_de_pc_par_defaut);
        for nom in &self.utilisateurs {
            c = remplacer(&c, JETON_UTILISATEUR, |c, i| trouver_mot(c, i, nom));
        }
        c.into_iter().collect()
    }
}

fn est_nom_gabarit(nom: &str) -> bool {
    let minuscules = nom.to_lowercase();
    NOMS_GABARITS.contains(&minuscules.as_str())
        || minuscules
            .chars()
            .all(|c| matches!(c, '.' | '…' | 'x' | '_' | '*' | '-'))
}

fn ajouter_nom(liste: &mut Vec<Vec<char>>, nom: &str) {
    let nom = nom.trim();
    if nom.chars().count() < 3 || est_nom_gabarit(nom) {
        return;
    }
    let caracteres: Vec<char> = nom.chars().collect();
    let deja_la = liste.iter().any(|connu| {
        connu.len() == caracteres.len() && connu.iter().zip(&caracteres).all(|(a, b)| egal_sans_casse(*a, *b))
    });
    if !deja_la {
        liste.push(caracteres);
        liste.sort_by_key(|nom| std::cmp::Reverse(nom.len()));
    }
}

/// Remplace par `jeton` chaque passage `debut..fin` trouvé par `trouver(c, i)`, essayé à chaque position `i` encore
/// libre. Un passage qui déborderait sur un remplacement précédent est laissé.
fn remplacer(c: &[char], jeton: &str, mut trouver: impl FnMut(&[char], usize) -> Option<(usize, usize)>) -> Vec<char> {
    let mut sortie = Vec::with_capacity(c.len());
    let mut copie = 0;
    let mut i = 0;
    while i < c.len() {
        match trouver(c, i) {
            Some((debut, fin)) if debut >= copie && fin > debut && fin <= c.len() => {
                sortie.extend_from_slice(&c[copie..debut]);
                sortie.extend(jeton.chars());
                copie = fin;
                i = fin;
            }
            _ => i += 1,
        }
    }
    sortie.extend_from_slice(&c[copie..]);
    sortie
}

fn egal_sans_casse(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

fn commence_par(c: &[char], i: usize, motif: &str) -> bool {
    (i..).zip(motif.chars()).all(|(j, attendu)| c.get(j) == Some(&attendu))
}

fn commence_par_sans_casse(c: &[char], i: usize, motif: &str) -> bool {
    (i..)
        .zip(motif.chars())
        .all(|(j, attendu)| c.get(j).is_some_and(|&lu| egal_sans_casse(lu, attendu)))
}

fn est_separateur(c: char) -> bool {
    c == '\\' || c == '/'
}

/// Position après une suite non vide de séparateurs commençant en `i`.
fn apres_separateurs(c: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    while j < c.len() && est_separateur(c[j]) {
        j += 1;
    }
    (j > i).then_some(j)
}

/// Le caractère en `j` prolonge-t-il un nom de dossier (lettre, chiffre, `_`, `-`, ou point suivi d'une lettre) ?
fn prolonge_un_nom(c: &[char], j: usize) -> bool {
    match c.get(j) {
        Some(&l) if l.is_alphanumeric() || l == '_' || l == '-' => true,
        Some('.') => c.get(j + 1).is_some_and(|l| l.is_alphanumeric()),
        _ => false,
    }
}

fn trouver_chemin_connu(c: &[char], i: usize, composants: &[Vec<char>]) -> Option<(usize, usize)> {
    if i > 0 && c[i - 1].is_alphanumeric() {
        return None;
    }
    let mut j = i;
    for (rang, composant) in composants.iter().enumerate() {
        if rang > 0 {
            j = apres_separateurs(c, j)?;
        }
        for &attendu in composant {
            match c.get(j) {
                Some(&lu) if egal_sans_casse(lu, attendu) => j += 1,
                _ => return None,
            }
        }
    }
    (!prolonge_un_nom(c, j)).then_some((i, j))
}

/// Caractère possible d'un nom de profil dans un chemin (comme le contrôle de confidentialité du dépôt).
fn est_car_de_nom(c: char) -> bool {
    !c.is_whitespace()
        && !c.is_control()
        && !matches!(
            c,
            '\\' | '/'
                | '"'
                | '\''
                | '<'
                | '>'
                | '`'
                | '*'
                | '|'
                | '?'
                | ':'
                | ';'
                | ','
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '%'
                | '$'
                | '&'
                | '='
                | '+'
        )
}

/// `C:\Users\<nom>` (sur tout lecteur), `/c/Users/<nom>` ou `/mnt/c/Users/<nom>`, avec un nom qui n'est pas un
/// gabarit.
fn trouver_dossier_profil(c: &[char], i: usize) -> Option<(usize, usize)> {
    let mut j = if c[i].is_ascii_alphabetic() && c.get(i + 1) == Some(&':') {
        if i > 0 && c[i - 1].is_alphanumeric() {
            return None;
        }
        i + 2
    } else if c[i] == '/' {
        if i > 0 && (c[i - 1].is_alphanumeric() || matches!(c[i - 1], '_' | '.' | ':')) {
            return None;
        }
        let mut k = i + 1;
        if commence_par_sans_casse(c, k, "mnt/") {
            k += 4;
        }
        if !(c.get(k).is_some_and(|l| l.is_ascii_alphabetic()) && c.get(k + 1) == Some(&'/')) {
            return None;
        }
        k + 1
    } else {
        return None;
    };
    j = apres_separateurs(c, j)?;
    if !commence_par_sans_casse(c, j, "users") {
        return None;
    }
    j = apres_separateurs(c, j + 5)?;
    let debut_nom = j;
    while j < c.len() && est_car_de_nom(c[j]) {
        j += 1;
    }
    if j == debut_nom {
        return None;
    }
    // Un nom avec des espaces (« Prénom Nom ») est pris jusqu'au séparateur suivant, s'il arrive avant tout autre
    // caractère exclu et dans les 64 caractères.
    let mut k = j;
    while k < c.len() && k - debut_nom < 64 && (est_car_de_nom(c[k]) || c[k] == ' ') {
        k += 1;
    }
    if k > j && c.get(k).is_some_and(|&l| est_separateur(l)) {
        j = k;
    }
    // Un dossier Windows ne finit pas par un point : celui de fin est la ponctuation de la phrase.
    while j > debut_nom + 1 && c[j - 1] == '.' {
        j -= 1;
    }
    let nom: String = c[debut_nom..j].iter().collect();
    (!est_nom_gabarit(nom.trim())).then_some((i, j))
}

fn est_car_local_de_courriel(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '%' | '+' | '-')
}

/// `local@domaine.tld` : partie locale non vide qui commence par une lettre ou un chiffre, au moins deux étiquettes
/// de domaine, la dernière de 2 à 24 lettres.
fn trouver_courriel(c: &[char], i: usize) -> Option<(usize, usize)> {
    if c[i] != '@' {
        return None;
    }
    let mut debut = i;
    while debut > 0 && est_car_local_de_courriel(c[debut - 1]) {
        debut -= 1;
    }
    while debut < i && !c[debut].is_ascii_alphanumeric() {
        debut += 1;
    }
    if debut == i {
        return None;
    }
    let mut fin = i + 1;
    while fin < c.len() && (c[fin].is_ascii_alphanumeric() || c[fin] == '.' || c[fin] == '-') {
        fin += 1;
    }
    while fin > i + 1 && matches!(c[fin - 1], '.' | '-') {
        fin -= 1;
    }
    let domaine: String = c[i + 1..fin].iter().collect();
    let etiquettes: Vec<&str> = domaine.split('.').collect();
    let tld = etiquettes.last()?;
    let valide = etiquettes.len() >= 2
        && etiquettes
            .iter()
            .all(|e| !e.is_empty() && !e.starts_with('-') && !e.ends_with('-'))
        && (2..=24).contains(&tld.len())
        && tld.bytes().all(|o| o.is_ascii_alphabetic());
    valide.then_some((debut, fin))
}

fn est_car_d_identifiant(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '-')
}

/// `nom#chiffres` : nom de 2 caractères au moins qui commence par une lettre, 4 chiffres au moins.
fn trouver_identifiant(c: &[char], i: usize) -> Option<(usize, usize)> {
    if c[i] != '#' {
        return None;
    }
    let mut debut = i;
    while debut > 0 && est_car_d_identifiant(c[debut - 1]) {
        debut -= 1;
    }
    while debut < i && !c[debut].is_alphabetic() {
        debut += 1;
    }
    if i - debut < 2 {
        return None;
    }
    let mut fin = i + 1;
    while fin < c.len() && c[fin].is_ascii_digit() {
        fin += 1;
    }
    (fin - (i + 1) >= 4).then_some((debut, fin))
}

/// Nom en mot entier, sans casse : ni lettre ni chiffre juste avant ou juste après.
fn trouver_mot(c: &[char], i: usize, nom: &[char]) -> Option<(usize, usize)> {
    if i > 0 && c[i - 1].is_alphanumeric() {
        return None;
    }
    let fin = i + nom.len();
    if fin > c.len() || !c[i..fin].iter().zip(nom).all(|(a, b)| egal_sans_casse(*a, *b)) {
        return None;
    }
    (!c.get(fin).is_some_and(|l| l.is_alphanumeric())).then_some((i, fin))
}

/// Noms Windows par défaut, en majuscules : `DESKTOP-` ou `LAPTOP-` suivi de 7 lettres ou chiffres.
fn trouver_nom_de_pc_par_defaut(c: &[char], i: usize) -> Option<(usize, usize)> {
    if i > 0 && c[i - 1].is_ascii_alphanumeric() {
        return None;
    }
    let prefixe = ["DESKTOP-", "LAPTOP-"].into_iter().find(|p| commence_par(c, i, p))?;
    let debut = i + prefixe.len();
    let fin = debut + 7;
    let valide = fin <= c.len()
        && c[debut..fin]
            .iter()
            .all(|l| l.is_ascii_uppercase() || l.is_ascii_digit())
        && !c.get(fin).is_some_and(|l| l.is_ascii_alphanumeric());
    valide.then_some((i, fin))
}

// ---------------------------------------------------------------------------------------------------------------
// Chauffe des shaders : le journal du jeu lu pendant la partie (jalon 201)
// ---------------------------------------------------------------------------------------------------------------
//
// Sur ce dump, la préparation hors jeu (`prepare-shaders`) ne trouve rien : la chauffe ne se fait qu'en jouant. Au
// démarrage, la couche met en file les pipelines des parties précédentes et les refait :
//
//   <h>Z  INFO larp_gpu::pipeline::make: pipelines: those of the title's creations in earlier runs are queued
//         listed=83521 queued=83521 …                                     (l'annonce, « la file »)
//   <h>Z  INFO larp_gpu::host: 30.2 fps, 33.1 ms/frame (…), 1 draws/frame; dropped per frame: 0 without a host
//         pipeline (1272 being made), 0 indirect executions …              (toutes les 5 s, le compte)
//   <h>Z  INFO larp_gpu::pipeline::make: pipelines: every queued one is made, the title gets its input made=… (la fin)
//
// (`<h>` : `AAAA-MM-JJTHH:MM:SS.ffffff`, temps universel ; chaque ligne tient sur une seule ligne du journal.) Les
// règles sont celles de `cold-start-check.py` (banc, `opti\bench`, relances 553 à 558 et 253 du 09/12 au 10/12),
// portées à l'identique pour que le lanceur et le banc disent la même chose d'un même journal :
//
// - Une ligne est lue sans ses codes de couleur `ESC [ chiffres-et-; m`, puis sans les blancs de ses deux bouts.
// - L'annonce est la première ligne qui commence par un horodatage suivi de `Z` et contient
//   `earlier runs are queued listed=N` (la dernière occurrence de la ligne). Les suivantes sont ignorées.
// - Un compte est une ligne horodatée, lue après l'annonce, qui contient ` fps, ` puis plus loin `(N being made)` (la
//   dernière occurrence). Ceux d'avant l'annonce ne comptent pas.
// - Verdict ([`MotifChauffe`]) : pas d'annonce → inconnu ; `listed=0` → chaud ; pas encore de compte 30 s ou plus
//   après l'annonce → inconnu ; sinon le premier compte de 30 s ou plus décide : plus de la moitié de la file encore
//   en création → froid ; sinon, si toute la file a été faite (premier compte à 0) plus de 120 s après l'annonce, ou
//   si le dernier compte, plus de 120 s après, n'est pas à 0 → froid (reconstruction longue : un paquet chaud refait
//   sa file en 10 à 20 s, s35-a1, s40-a1, s40-b2 ; h4-w3 avait 25 % restants à +34 s et a fini à 949 s) ; sinon chaud.
//
// Écarts voulus avec le script, sans effet sur les journaux de la couche : seuls les chiffres ASCII comptent (le
// `\d` de Python accepte tous les chiffres Unicode) ; un nombre qui dépasse `u32` ou un horodatage impossible
// (13e mois…) font ignorer la ligne (le script garde le grand nombre, ou s'arrête sur l'horodatage).
// L'état « unsettled » du script (une image a attendu en jeu un pipeline en création, ligne `waited for its
// pipeline in play ms=N`) n'est pas un quatrième verdict : il est compté dans [`EtatChauffe::attentes_en_jeu`] ; le
// script dirait « unsettled » quand ce compte n'est pas nul et que le verdict n'est pas froid.

/// Secondes après l'annonce de la file où le premier compte décide du verdict (`--after` de `cold-start-check.py`).
pub const CHAUFFE_DECISION_S: f64 = 30.0;
/// Part de la file encore en création au-delà de laquelle le démarrage est froid (`--cold`).
pub const CHAUFFE_PART_FROIDE: f64 = 0.5;
/// Durée de reconstruction de la file au-delà de laquelle le démarrage est froid (`--slow`), en secondes.
pub const CHAUFFE_RECONSTRUCTION_LENTE_S: f64 = 120.0;

/// Clés de `fr.json` utilisées par [`texte_chauffe`] (vérifiées par les tests).
pub const CLES_TEXTE_CHAUFFE: &[&str] = &[
    "shaders.chauffe.sans_annonce",
    "shaders.chauffe.rien_a_refaire",
    "shaders.chauffe.attente",
    "shaders.chauffe.attente_sans_compte",
    "shaders.chauffe.chaud",
    "shaders.chauffe.froid_part",
    "shaders.chauffe.froid_long",
    "shaders.chauffe.froid_inacheve",
    "shaders.chauffe.tous_faits",
    "shaders.chauffe.encore_en_creation",
    "shaders.chauffe.attentes_en_jeu",
    "unite.secondes",
    "unite.minutes_secondes",
];

const MOTIF_ANNONCE: &str = "earlier runs are queued listed=";
const MOTIF_IMAGES_PAR_SECONDE: &str = " fps, ";
const MOTIF_EN_CREATION: &str = " being made)";
const MOTIF_FIN_DE_FILE: &str = "every queued one is made";
const MOTIF_ATTENTE_EN_JEU: &str = "waited for its pipeline in play ms=";

/// Verdict de la chauffe d'un démarrage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerdictChauffe {
    /// Le paquet est chaud : sa file est refaite à temps (`warm` du script).
    Chaud,
    /// Le cache de shaders du pilote est froid : la partie mesure la reconstruction (`cold`).
    Froid,
    /// Pas encore jugé, ou pas un démarrage connu (`unknown`).
    Inconnu,
}

/// Pourquoi ce verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotifChauffe {
    /// Aucune annonce de la file : la partie n'en est pas encore là, ou ce n'est pas un démarrage de la couche.
    /// Inconnu.
    SansAnnonce,
    /// `listed=0` : rien des parties précédentes à refaire. Chaud.
    RienARefaire,
    /// Pas encore de compte [`CHAUFFE_DECISION_S`] secondes ou plus après l'annonce : partie qui commence, ou journal
    /// coupé avant. Inconnu.
    TropTot,
    /// Au premier compte de 30 s ou plus, plus de la moitié de la file est encore en création. Froid.
    PartRestante,
    /// La moitié ou moins restait à 30 s, mais la reconstruction a duré plus de 120 s, ou n'était pas finie au
    /// dernier compte, plus de 120 s après l'annonce. Froid.
    ReconstructionLongue,
    /// La moitié ou moins restait à 30 s et la reconstruction n'a pas dépassé 120 s. Chaud.
    FaiteATemps,
}

impl MotifChauffe {
    /// Le verdict qui découle de ce motif.
    pub fn verdict(self) -> VerdictChauffe {
        match self {
            Self::SansAnnonce | Self::TropTot => VerdictChauffe::Inconnu,
            Self::RienARefaire | Self::FaiteATemps => VerdictChauffe::Chaud,
            Self::PartRestante | Self::ReconstructionLongue => VerdictChauffe::Froid,
        }
    }
}

/// Un compte `(N being made)` lu après l'annonce de la file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComptePipelines {
    /// Secondes depuis l'annonce (négatif si l'horloge du journal recule).
    pub apres_annonce_s: f64,
    /// Pipelines encore en création.
    pub en_creation: u32,
}

/// Où en est la chauffe des shaders d'un démarrage, d'après les lignes lues jusqu'ici.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EtatChauffe {
    /// Pipelines des parties précédentes mis en file au démarrage (`listed=`), dès que l'annonce est lue.
    pub file_annoncee: Option<u32>,
    /// Pipelines encore en création au dernier compte lu après l'annonce.
    pub restants: Option<u32>,
    /// Secondes entre l'annonce et ce dernier compte.
    pub duree_depuis_annonce_s: Option<f64>,
    /// Le premier compte de [`CHAUFFE_DECISION_S`] secondes ou plus après l'annonce : celui qui décide.
    pub compte_decisif: Option<ComptePipelines>,
    /// Secondes entre l'annonce et le premier compte à 0 : toute la file est faite.
    pub tous_faits_apres_s: Option<f64>,
    /// Secondes entre l'annonce et la ligne `every queued one is made` de la couche. Donnée affichable seulement :
    /// le verdict ne s'en sert pas, comme le script.
    pub fin_annoncee_apres_s: Option<f64>,
    /// Lignes `waited for its pipeline in play` : une image a attendu en jeu un pipeline en création, la liste du
    /// paquet n'était pas complète (`unsettled` du script).
    pub attentes_en_jeu: u32,
    /// Verdict chaud, froid ou inconnu.
    pub verdict: VerdictChauffe,
    /// Pourquoi ce verdict.
    pub motif: MotifChauffe,
}

/// Suivi de la chauffe, ligne à ligne, pour lire le journal au fur et à mesure de la partie : [`SuiviChauffe::lire`]
/// chaque nouvelle ligne complète, puis [`SuiviChauffe::etat`]. Pur : ni fichier, ni horloge du PC (les durées
/// viennent des horodatages du journal).
#[derive(Clone, Debug, Default)]
pub struct SuiviChauffe {
    /// Annonce : (microsecondes depuis 1970, `listed=`).
    annonce: Option<(i64, u32)>,
    decisif: Option<ComptePipelines>,
    tous_faits: Option<f64>,
    dernier: Option<ComptePipelines>,
    fin_annoncee: Option<f64>,
    attentes_en_jeu: u32,
}

impl SuiviChauffe {
    /// Suivi vide : rien de lu.
    pub fn nouveau() -> Self {
        Self::default()
    }

    /// Lit une ligne du journal du jeu (sans sa fin de ligne, ou avec : les blancs des deux bouts sont ignorés).
    pub fn lire(&mut self, ligne: &str) {
        let sans_couleurs = sans_couleurs(ligne);
        let ligne = sans_couleurs.trim_matches(est_blanc_python);
        if suivi_d_un_chiffre(ligne, MOTIF_ATTENTE_EN_JEU) {
            self.attentes_en_jeu = self.attentes_en_jeu.saturating_add(1);
        }
        let Some((instant, reste)) = horodatage_en_tete(ligne) else {
            return;
        };
        let Some((debut, _)) = self.annonce else {
            if let Some(listes) = nombre_apres_le_dernier(reste, MOTIF_ANNONCE) {
                self.annonce = Some((instant, listes));
            }
            return;
        };
        // Différence en microsecondes, puis en secondes : la même valeur que `timedelta.total_seconds()`.
        let apres_annonce_s = instant.saturating_sub(debut) as f64 / 1e6;
        if let Some(en_creation) = compte_en_creation(reste) {
            let compte = ComptePipelines {
                apres_annonce_s,
                en_creation,
            };
            if self.decisif.is_none() && apres_annonce_s >= CHAUFFE_DECISION_S {
                self.decisif = Some(compte);
            }
            if self.tous_faits.is_none() && en_creation == 0 {
                self.tous_faits = Some(apres_annonce_s);
            }
            self.dernier = Some(compte);
        } else if self.fin_annoncee.is_none() && reste.contains(MOTIF_FIN_DE_FILE) {
            self.fin_annoncee = Some(apres_annonce_s);
        }
    }

    /// L'état d'après les lignes lues jusqu'ici.
    pub fn etat(&self) -> EtatChauffe {
        let motif = self.motif();
        EtatChauffe {
            file_annoncee: self.annonce.map(|(_, listes)| listes),
            restants: self.dernier.map(|c| c.en_creation),
            duree_depuis_annonce_s: self.dernier.map(|c| c.apres_annonce_s),
            compte_decisif: self.decisif,
            tous_faits_apres_s: self.tous_faits,
            fin_annoncee_apres_s: self.fin_annoncee,
            attentes_en_jeu: self.attentes_en_jeu,
            verdict: motif.verdict(),
            motif,
        }
    }

    /// Le `_start` de `cold-start-check.py`.
    fn motif(&self) -> MotifChauffe {
        let Some((_, listes)) = self.annonce else {
            return MotifChauffe::SansAnnonce;
        };
        if listes == 0 {
            return MotifChauffe::RienARefaire;
        }
        let Some(decisif) = self.decisif else {
            return MotifChauffe::TropTot;
        };
        let part = f64::from(decisif.en_creation) / f64::from(listes);
        let longue = match (self.tous_faits, self.dernier) {
            (Some(tous_faits), _) => tous_faits > CHAUFFE_RECONSTRUCTION_LENTE_S,
            (None, Some(dernier)) => {
                dernier.apres_annonce_s > CHAUFFE_RECONSTRUCTION_LENTE_S && dernier.en_creation > 0
            }
            (None, None) => false,
        };
        if longue && part <= CHAUFFE_PART_FROIDE {
            MotifChauffe::ReconstructionLongue
        } else if part > CHAUFFE_PART_FROIDE {
            MotifChauffe::PartRestante
        } else {
            MotifChauffe::FaiteATemps
        }
    }
}

/// L'état de la chauffe d'après des lignes du journal du jeu, dans l'ordre du journal.
///
/// Toutes les lignes données sont lues comme complètes : pour un journal en cours d'écriture, passer
/// [`lignes_completes`], qui laisse de côté une dernière ligne à moitié écrite (une annonce coupée en
/// `listed=830` serait lue 830 au lieu de 83 042).
pub fn etat_chauffe<I>(lignes: I) -> EtatChauffe
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    let mut suivi = SuiviChauffe::nouveau();
    for ligne in lignes {
        suivi.lire(ligne.as_ref());
    }
    suivi.etat()
}

/// Le dernier compte de pipelines en création (`(N being made)` d'une ligne d'images/s horodatée) parmi ces lignes,
/// avant comme après l'annonce de la file ; `None` s'il n'y en a aucun.
pub fn pipelines_en_cours<I>(lignes: I) -> Option<u32>
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    lignes
        .into_iter()
        .filter_map(|ligne| {
            let sans_couleurs = sans_couleurs(ligne.as_ref());
            let (_, reste) = horodatage_en_tete(sans_couleurs.trim_matches(est_blanc_python))?;
            compte_en_creation(reste)
        })
        .last()
}

/// Les lignes complètes d'un texte de journal, sans leur fin de ligne (`\n`, `\r\n` ou `\r`, comme la lecture en
/// texte de Python). Le dernier morceau, s'il ne finit pas par une fin de ligne, est laissé de côté : il peut être
/// en cours d'écriture par le jeu.
pub fn lignes_completes(texte: &str) -> Vec<&str> {
    let octets = texte.as_bytes();
    let mut lignes = Vec::new();
    let mut debut = 0;
    let mut i = 0;
    while i < octets.len() {
        match octets[i] {
            b'\n' => {
                lignes.push(&texte[debut..i]);
                i += 1;
                debut = i;
            }
            b'\r' => {
                lignes.push(&texte[debut..i]);
                i += if octets.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
                debut = i;
            }
            _ => i += 1,
        }
    }
    lignes
}

/// La phrase française qui dit où en est la chauffe, avec les nombres mis en forme (espace insécable des milliers,
/// durées en secondes puis en minutes et secondes). Chaud et froid citent le compte qui a décidé, puis la fin de la
/// file ou le dernier compte ; une attente en jeu ajoute une phrase.
pub fn texte_chauffe(etat: &EtatChauffe) -> String {
    let total = etat.file_annoncee.map_or_else(String::new, milliers_u32);
    let dernier = etat
        .restants
        .zip(etat.duree_depuis_annonce_s)
        .map(|(en_creation, apres_annonce_s)| ComptePipelines {
            apres_annonce_s,
            en_creation,
        });
    // Une phrase sur un compte : {en_cours}, {total}, {ecoule}, et {pourcent} de la file annoncée.
    let sur_un_compte = |cle: &str, c: ComptePipelines| {
        let part = etat
            .file_annoncee
            .filter(|&listes| listes > 0)
            .map_or(0.0, |listes| f64::from(c.en_creation) / f64::from(listes));
        textes::texte_avec(
            cle,
            &[
                ("en_cours", &milliers_u32(c.en_creation)),
                ("total", &total),
                ("ecoule", &duree_lisible(c.apres_annonce_s)),
                ("pourcent", &format!("{:.0}", part * 100.0)),
            ],
        )
    };
    let tous_faits =
        |apres_s: f64| textes::texte_avec("shaders.chauffe.tous_faits", &[("duree", &duree_lisible(apres_s))]);
    let sans_compte = || textes::texte_avec("shaders.chauffe.attente_sans_compte", &[("total", &total)]);

    let mut phrases = Vec::new();
    match etat.motif {
        MotifChauffe::SansAnnonce => phrases.push(textes::texte("shaders.chauffe.sans_annonce")),
        MotifChauffe::RienARefaire => phrases.push(textes::texte("shaders.chauffe.rien_a_refaire")),
        MotifChauffe::TropTot => match dernier {
            Some(d) => {
                phrases.push(sur_un_compte("shaders.chauffe.attente", d));
                phrases.extend(etat.tous_faits_apres_s.map(tous_faits));
            }
            None => phrases.push(sans_compte()),
        },
        MotifChauffe::ReconstructionLongue => match (etat.tous_faits_apres_s, dernier) {
            (Some(apres_s), _) => phrases.push(textes::texte_avec(
                "shaders.chauffe.froid_long",
                &[("duree", &duree_lisible(apres_s))],
            )),
            (None, Some(d)) => phrases.push(sur_un_compte("shaders.chauffe.froid_inacheve", d)),
            (None, None) => phrases.push(sans_compte()),
        },
        MotifChauffe::FaiteATemps | MotifChauffe::PartRestante => match etat.compte_decisif {
            Some(c) => {
                let cle = if etat.motif == MotifChauffe::FaiteATemps {
                    "shaders.chauffe.chaud"
                } else {
                    "shaders.chauffe.froid_part"
                };
                phrases.push(sur_un_compte(cle, c));
                // La fin de la file, ou le dernier compte si elle n'est pas encore faite (la « tail » du script).
                match (etat.tous_faits_apres_s, dernier) {
                    (Some(apres_s), _) => phrases.push(tous_faits(apres_s)),
                    (None, Some(d)) => phrases.push(sur_un_compte("shaders.chauffe.encore_en_creation", d)),
                    (None, None) => {}
                }
            }
            None => phrases.push(sans_compte()),
        },
    }
    if etat.attentes_en_jeu > 0 {
        phrases.push(textes::texte_avec(
            "shaders.chauffe.attentes_en_jeu",
            &[("nombre", &milliers_u32(etat.attentes_en_jeu))],
        ));
    }
    phrases.join(" ")
}

/// L'état de la chauffe d'un journal, lu en lecture seule sur ses [`TAILLE_MAX_CHAUFFE`] premiers octets, par morceaux
/// ([`SuiteDuJournal`] : mémoire bornée, octets non UTF-8 remplacés). Une dernière ligne sans fin de ligne est laissée
/// de côté, comme par [`lignes_completes`].
pub fn etat_chauffe_du_fichier(chemin: &Path) -> io::Result<EtatChauffe> {
    let mut suivi = SuiviChauffe::nouveau();
    SuiteDuJournal::nouvelle().lire(chemin, TAILLE_MAX_CHAUFFE, |ligne| suivi.lire(ligne))?;
    Ok(suivi.etat())
}

/// Lecture d'un journal par sa suite : chaque appel à [`SuiteDuJournal::lire`] reprend à la position mémorisée, lit par
/// morceaux de 64 Kio jusqu'à la fin du fichier (jamais au-delà de `limite` octets depuis son début), et donne chaque
/// ligne complète une seule fois. Le début du fichier n'est jamais relu. La mémoire reste bornée : un morceau de plus
/// de [`LIGNE_MAX_OCTETS`] sans fin de ligne est abandonné, comme par [`LectureAuFil`]. Le fichier est ouvert en
/// lecture seule et partagé ([`ouvrir_en_partage`]), le temps de l'appel seulement.
#[derive(Clone, Debug, Default)]
pub struct SuiteDuJournal {
    /// Octets déjà lus depuis le début du fichier.
    position: u64,
    /// Octets lus après la dernière fin de ligne.
    reste: Vec<u8>,
}

impl SuiteDuJournal {
    /// Rien de lu : la première lecture part du début du fichier.
    pub fn nouvelle() -> Self {
        Self::default()
    }

    /// Octets déjà lus depuis le début du fichier.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Le dernier morceau lu n'a pas encore de fin de ligne : une ligne en cours d'écriture.
    pub fn ligne_en_cours(&self) -> bool {
        !self.reste.is_empty()
    }

    /// Lit ce qui a été ajouté depuis l'appel précédent, au plus jusqu'à `limite` octets depuis le début du fichier,
    /// et passe chaque nouvelle ligne complète à `ligne`, sans sa fin de ligne. Rend le nombre d'octets lus par cet
    /// appel. Un fichier devenu plus court que la position mémorisée (remplacé ou tronqué) donne l'erreur
    /// `InvalidData` : l'appelant repart alors d'une lecture neuve.
    pub fn lire(&mut self, chemin: &Path, limite: u64, mut ligne: impl FnMut(&str)) -> io::Result<u64> {
        let mut fichier = ouvrir_en_partage(chemin)?;
        let taille = fichier.metadata()?.len();
        if taille < self.position {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "journal plus court que la partie déjà lue",
            ));
        }
        let fin = taille.min(limite);
        if fin <= self.position {
            return Ok(0);
        }
        fichier.seek(SeekFrom::Start(self.position))?;
        let mut morceau = vec![0u8; 64 * 1024];
        let mut lus_en_tout = 0u64;
        while self.position < fin {
            let a_lire = usize::try_from(fin - self.position).map_or(morceau.len(), |reste| reste.min(morceau.len()));
            let lus = fichier.read(&mut morceau[..a_lire])?;
            if lus == 0 {
                break;
            }
            self.position += lus as u64;
            lus_en_tout += lus as u64;
            self.reste.extend_from_slice(&morceau[..lus]);
            match self.reste.iter().rposition(|&octet| octet == b'\n') {
                Some(derniere) => {
                    // Une fin de ligne est un octet ASCII : la coupe tombe toujours entre deux caractères UTF-8.
                    let complet: Vec<u8> = self.reste.drain(..=derniere).collect();
                    for une in lignes_completes(&String::from_utf8_lossy(&complet)) {
                        ligne(une);
                    }
                }
                None if self.reste.len() > LIGNE_MAX_OCTETS => self.reste.clear(),
                None => {}
            }
        }
        Ok(lus_en_tout)
    }
}

/// Taille au-delà de laquelle un morceau sans fin de ligne est abandonné par [`LectureAuFil`] : ce n'est pas une
/// ligne du journal, et la garder ferait grossir la mémoire sans limite.
const LIGNE_MAX_OCTETS: usize = 1 << 20;

/// Lecture au fil de l'eau d'un journal qu'un autre processus écrit encore, le journal de la partie en cours.
///
/// Le fichier est ouvert **en lecture seule**, en partageant la lecture, l'écriture et la suppression : le jeu qui y
/// écrit n'est jamais gêné ni bloqué, et rien n'y est écrit. Chaque appel à [`LectureAuFil::nouvelles_lignes`] lit ce
/// qui a été ajouté depuis l'appel précédent et rend les lignes complètes ; une ligne à moitié écrite attend l'appel
/// suivant (une annonce coupée en `listed=830` serait lue 830 au lieu de 83 042).
#[derive(Debug)]
pub struct LectureAuFil {
    fichier: File,
    /// Octets lus après la dernière fin de ligne.
    reste: Vec<u8>,
}

impl LectureAuFil {
    /// Ouvre le journal en lecture seule, au début.
    pub fn ouvrir(chemin: &Path) -> io::Result<Self> {
        Ok(Self {
            fichier: ouvrir_en_partage(chemin)?,
            reste: Vec::new(),
        })
    }

    /// Les lignes complètes ajoutées depuis l'appel précédent, sans leur fin de ligne (`\n`, `\r\n` ou `\r`), dans
    /// l'ordre du journal. Un octet qui n'est pas de l'UTF-8 est remplacé.
    pub fn nouvelles_lignes(&mut self) -> io::Result<Vec<String>> {
        let mut morceau = [0u8; 64 * 1024];
        loop {
            let lus = self.fichier.read(&mut morceau)?;
            if lus == 0 {
                break;
            }
            self.reste.extend_from_slice(&morceau[..lus]);
        }
        let Some(fin) = self.reste.iter().rposition(|&octet| octet == b'\n') else {
            if self.reste.len() > LIGNE_MAX_OCTETS {
                self.reste.clear();
            }
            return Ok(Vec::new());
        };
        // Une fin de ligne est un octet ASCII : la coupe tombe toujours entre deux caractères UTF-8.
        let complet: Vec<u8> = self.reste.drain(..=fin).collect();
        let texte = String::from_utf8_lossy(&complet);
        Ok(lignes_completes(&texte).into_iter().map(str::to_owned).collect())
    }
}

/// Ouvre un fichier en lecture seule en partageant lecture, écriture et suppression (`FILE_SHARE_READ |
/// FILE_SHARE_WRITE | FILE_SHARE_DELETE`) : celui qui l'écrit n'est pas bloqué.
fn ouvrir_en_partage(chemin: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const PARTAGE_COMPLET: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004;
        options.share_mode(PARTAGE_COMPLET);
    }
    options.open(chemin)
}

/// Entier mis en forme dans la langue des textes : « 83 521 » ou « 83,521 ».
fn milliers_u32(n: u32) -> String {
    crate::nombres::entier(n)
}

/// Durée arrondie à la seconde (au pair le plus proche, comme `:.0f` en Python) : « 8 s », « 9 min 26 s ». Une durée
/// négative (horloge du journal qui recule) compte pour 0.
pub(crate) fn duree_lisible(secondes: f64) -> String {
    let s = if secondes.is_finite() && secondes > 0.0 {
        secondes.round_ties_even() as i64
    } else {
        0
    };
    if s < 60 {
        textes::texte_avec("unite.secondes", &[("valeur", &s.to_string())])
    } else {
        textes::texte_avec(
            "unite.minutes_secondes",
            &[
                ("minutes", &crate::bilan::entier_fr(s / 60)),
                ("secondes", &format!("{:02}", s % 60)),
            ],
        )
    }
}

/// Blanc au sens de `str.strip()` de Python : les blancs Unicode, plus les séparateurs U+001C à U+001F.
fn est_blanc_python(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Retire les codes de couleur `ESC [ chiffres-et-; m` (le motif `ANSI` du script), et eux seuls.
fn sans_couleurs(ligne: &str) -> Cow<'_, str> {
    if !ligne.contains('\u{1b}') {
        return Cow::Borrowed(ligne);
    }
    let mut sortie = String::with_capacity(ligne.len());
    let mut reste = ligne;
    while let Some(position) = reste.find('\u{1b}') {
        sortie.push_str(&reste[..position]);
        let apres = &reste[position + 1..];
        if let Some(parametres) = apres.strip_prefix('[') {
            let fin = parametres
                .find(|c: char| !(c.is_ascii_digit() || c == ';'))
                .unwrap_or(parametres.len());
            if let Some(suite) = parametres[fin..].strip_prefix('m') {
                reste = suite;
                continue;
            }
        }
        sortie.push('\u{1b}');
        reste = apres;
    }
    sortie.push_str(reste);
    Cow::Owned(sortie)
}

/// `AAAA-MM-JJTHH:MM:SS[.f…]Z` en tête de ligne : l'instant en microsecondes depuis 1970 (les décimales au-delà de la
/// sixième sont ignorées, comme le `s[:26]` du script) et le reste de la ligne après le `Z`. Un horodatage impossible
/// donne `None`.
fn horodatage_en_tete(ligne: &str) -> Option<(i64, &str)> {
    let o = ligne.as_bytes();
    if o.len() < 20 || o[4] != b'-' || o[7] != b'-' || o[10] != b'T' || o[13] != b':' || o[16] != b':' {
        return None;
    }
    let nombre = |de: usize, a: usize| -> Option<u32> {
        o[de..a]
            .iter()
            .try_fold(0u32, |n, &c| c.is_ascii_digit().then(|| n * 10 + u32::from(c - b'0')))
    };
    let annee = u16::try_from(nombre(0, 4)?).ok()?;
    let [mois, jour, heure, minute, seconde] =
        [(5, 7), (8, 10), (11, 13), (14, 16), (17, 19)].map(|(de, a)| nombre(de, a).and_then(|n| u8::try_from(n).ok()));
    let quand = Horodatage::nouveau(annee, mois?, jour?, heure?, minute?, seconde?)?;
    let mut i = 19;
    let mut micros = 0i64;
    if o[i] == b'.' {
        let debut = i + 1;
        i = debut;
        while i < o.len() && o[i].is_ascii_digit() {
            i += 1;
        }
        if i == debut {
            return None;
        }
        for rang in 0..6 {
            let chiffre = o.get(debut + rang).filter(|_| debut + rang < i).map_or(0, |c| c - b'0');
            micros = micros * 10 + i64::from(chiffre);
        }
    }
    if o.get(i) != Some(&b'Z') {
        return None;
    }
    let jours = jours_depuis_civil(quand.annee, quand.mois, quand.jour);
    let secondes =
        jours * 86_400 + i64::from(quand.heure) * 3600 + i64::from(quand.minute) * 60 + i64::from(quand.seconde);
    Some((secondes * 1_000_000 + micros, &ligne[i + 1..]))
}

/// Nombre de jours depuis le 1er janvier 1970 d'une date grégorienne (algorithme « days from civil » de Howard
/// Hinnant, domaine public), l'inverse de [`civil_depuis_jours`].
fn jours_depuis_civil(annee: u16, mois: u8, jour: u8) -> i64 {
    let mois = i64::from(mois);
    let annee = i64::from(annee) - i64::from(mois <= 2);
    let ere = annee.div_euclid(400);
    let annee_de_l_ere = annee - ere * 400;
    let mois_decale = if mois > 2 { mois - 3 } else { mois + 9 };
    let jour_de_l_annee = (153 * mois_decale + 2) / 5 + i64::from(jour) - 1;
    let jour_de_l_ere = annee_de_l_ere * 365 + annee_de_l_ere / 4 - annee_de_l_ere / 100 + jour_de_l_annee;
    ere * 146_097 + jour_de_l_ere - 719_468
}

/// Le nombre qui suit la dernière occurrence de `motif` suivie d'au moins un chiffre (comme `.*motif(\d+)` du
/// script) ; `None` s'il n'y en a pas ou s'il dépasse `u32`.
fn nombre_apres_le_dernier(texte: &str, motif: &str) -> Option<u32> {
    let (position, _) = texte
        .rmatch_indices(motif)
        .find(|(position, _)| texte[position + motif.len()..].starts_with(|c: char| c.is_ascii_digit()))?;
    let chiffres = &texte[position + motif.len()..];
    let fin = chiffres.find(|c: char| !c.is_ascii_digit()).unwrap_or(chiffres.len());
    chiffres[..fin].parse().ok()
}

/// `motif` suivi d'un chiffre, n'importe où dans le texte.
fn suivi_d_un_chiffre(texte: &str, motif: &str) -> bool {
    texte
        .match_indices(motif)
        .any(|(position, _)| texte[position + motif.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// Le compte d'une ligne d'images/s, lu dans le reste de la ligne après l'horodatage : la dernière occurrence de
/// `(N being made)` placée après le premier ` fps, ` (comme ` fps, .*\((\d+) being made\)` du script) ; `None` s'il
/// n'y en a pas ou si N dépasse `u32`.
fn compte_en_creation(reste: &str) -> Option<u32> {
    let apres_fps = reste.find(MOTIF_IMAGES_PAR_SECONDE)? + MOTIF_IMAGES_PAR_SECONDE.len();
    let texte = &reste[apres_fps..];
    let chiffres = texte.rmatch_indices(MOTIF_EN_CREATION).find_map(|(position, _)| {
        let avant = &texte[..position];
        let debut = avant.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        (debut < position && avant[..debut].ends_with('(')).then_some(&avant[debut..])
    })?;
    chiffres.parse().ok()
}

#[cfg(test)]
mod tests_chauffe;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textes;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Dossier temporaire propre au test, retiré à la fin.
    struct DossierTemporaire(PathBuf);

    impl DossierTemporaire {
        fn nouveau(nom: &str) -> Self {
            static COMPTEUR: AtomicU32 = AtomicU32::new(0);
            let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0);
            let chemin = std::env::temp_dir().join(format!("jlvi-t1c-{nom}-{}-{rang}-{nanos}", std::process::id()));
            fs::create_dir_all(&chemin).expect("création du dossier temporaire");
            Self(chemin)
        }
    }

    impl Drop for DossierTemporaire {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn h(annee: u16, mois: u8, jour: u8, heure: u8, minute: u8, seconde: u8) -> Horodatage {
        Horodatage::nouveau(annee, mois, jour, heure, minute, seconde).expect("horodatage valide")
    }

    /// Faux dossier de profil, construit à l'exécution : aucun chemin d'utilisateur n'est écrit tel quel ici.
    fn faux_profil(nom: &str) -> String {
        ["C:", "Users", nom].join("\\")
    }

    // --- Horodatage ---

    #[test]
    fn horodatage_formats_et_validation() {
        let t = h(2026, 12, 11, 21, 4, 5);
        assert_eq!(t.pour_nom_de_fichier(), "20261211-210405");
        assert_eq!(t.pour_journal(), "2026-12-11 21:04:05");
        assert!(Horodatage::nouveau(2024, 2, 29, 0, 0, 0).is_some());
        assert!(Horodatage::nouveau(2026, 2, 29, 0, 0, 0).is_none());
        assert!(Horodatage::nouveau(2100, 2, 29, 0, 0, 0).is_none());
        assert!(Horodatage::nouveau(2000, 2, 29, 0, 0, 0).is_some());
        assert!(Horodatage::nouveau(2026, 13, 1, 0, 0, 0).is_none());
        assert!(Horodatage::nouveau(2026, 4, 31, 0, 0, 0).is_none());
        assert!(Horodatage::nouveau(2026, 1, 1, 24, 0, 0).is_none());
        assert!(Horodatage::nouveau(2026, 1, 1, 0, 60, 0).is_none());
        assert!(Horodatage::nouveau(0, 1, 1, 0, 0, 0).is_none());
        assert!(h(2026, 12, 11, 21, 4, 5) < h(2026, 12, 11, 21, 4, 6));
    }

    #[test]
    fn horodatage_depuis_unix() {
        assert_eq!(Horodatage::depuis_unix_utc(0), h(1970, 1, 1, 0, 0, 0));
        assert_eq!(Horodatage::depuis_unix_utc(951_782_400), h(2000, 2, 29, 0, 0, 0));
        assert_eq!(Horodatage::depuis_unix_utc(1_000_000_000), h(2001, 9, 9, 1, 46, 40));
        assert_eq!(Horodatage::depuis_unix_utc(1_700_000_000), h(2023, 11, 14, 22, 13, 20));
        assert_eq!(Horodatage::depuis_unix_utc(u64::MAX), h(9999, 12, 31, 23, 59, 59));
    }

    #[test]
    fn horodatage_maintenant_plausible() {
        let local = Horodatage::maintenant();
        let universel = heure_universelle();
        assert!(local.annee >= 2025);
        // Le fuseau décale d'au plus 14 h : même jour, veille ou lendemain.
        let ecart = (i64::from(local.annee) * 400 + i64::from(local.mois) * 32 + i64::from(local.jour))
            - (i64::from(universel.annee) * 400 + i64::from(universel.mois) * 32 + i64::from(universel.jour));
        assert!(ecart.abs() <= 400, "écart de date inattendu : {ecart}");
    }

    // --- Journaux de partie ---

    #[test]
    fn noms_de_journal_de_partie() {
        let t = h(2026, 12, 11, 21, 4, 5);
        assert_eq!(nom_journal_partie("G7", t, 1).unwrap(), "G7-20261211-210405.log");
        assert_eq!(nom_journal_partie("G7", t, 0).unwrap(), "G7-20261211-210405.log");
        assert_eq!(nom_journal_partie("G7", t, 2).unwrap(), "G7-20261211-210405-2.log");
        assert_eq!(nom_journal_partie("G7", t, 3).unwrap(), "G7-20261211-210405-3.log");
        assert_eq!(
            nom_journal_partie(" FPL-leger ", t, 1).unwrap(),
            "FPL-leger-20261211-210405.log"
        );
        assert_eq!(
            nom_journal_partie("H4:rc/4*", t, 1).unwrap(),
            "H4_rc_4_-20261211-210405.log"
        );
        assert_eq!(
            nom_journal_partie("G7 keep.", t, 1).unwrap(),
            "G7 keep-20261211-210405.log"
        );
        for invalide in ["", "   ", "..", ". ."] {
            let erreur = nom_journal_partie(invalide, t, 1).unwrap_err();
            assert_eq!(erreur.kind(), io::ErrorKind::InvalidInput, "profil {invalide:?}");
        }
    }

    #[test]
    fn collisions_de_noms_sans_ecrasement() {
        let dossier = DossierTemporaire::nouveau("collisions");
        let journaux = dossier.0.join("journaux");
        let t = h(2026, 12, 11, 21, 4, 5);

        // Le dossier des journaux est créé au premier journal.
        let (premier, mut fichier) = creer_journal_partie(&journaux, "G7", t).unwrap();
        assert_eq!(premier, journaux.join("G7-20261211-210405.log"));
        fichier.write_all(b"premiere partie\n").unwrap();
        drop(fichier);

        let (deuxieme, _) = creer_journal_partie(&journaux, "G7", t).unwrap();
        let (troisieme, _) = creer_journal_partie(&journaux, "G7", t).unwrap();
        assert_eq!(deuxieme, journaux.join("G7-20261211-210405-2.log"));
        assert_eq!(troisieme, journaux.join("G7-20261211-210405-3.log"));
        assert_eq!(fs::read_to_string(&premier).unwrap(), "premiere partie\n");

        // L'essai à blanc annonce le suivant sans le créer.
        let prevu = prochain_journal_partie(&journaux, "G7", t).unwrap();
        assert_eq!(prevu, journaux.join("G7-20261211-210405-4.log"));
        assert!(!prevu.exists());

        // Un autre profil ou une autre seconde repart au rang 1.
        let (autre, _) = creer_journal_partie(&journaux, "H6", t).unwrap();
        assert_eq!(autre, journaux.join("H6-20261211-210405.log"));
        let (plus_tard, _) = creer_journal_partie(&journaux, "G7", h(2026, 12, 11, 21, 4, 6)).unwrap();
        assert_eq!(plus_tard, journaux.join("G7-20261211-210406.log"));

        // Un fichier déjà là, posé par un autre, n'est ni ouvert ni écrasé.
        let t2 = h(2026, 12, 12, 9, 0, 0);
        let existant = journaux.join("G7-20261212-090000.log");
        fs::write(&existant, "deja la").unwrap();
        let (libre, mut fichier) = creer_journal_partie(&journaux, "G7", t2).unwrap();
        assert_eq!(libre, journaux.join("G7-20261212-090000-2.log"));
        fichier.write_all(b"nouvelle partie").unwrap();
        drop(fichier);
        assert_eq!(fs::read_to_string(&existant).unwrap(), "deja la");
        assert_eq!(fs::read_to_string(&libre).unwrap(), "nouvelle partie");

        // Le fichier rendu est en ajout : sortie standard et sortie d'erreur dans le même journal.
        let (commun, sortie) = creer_journal_partie(&journaux, "G7", h(2026, 12, 13, 9, 0, 0)).unwrap();
        let mut erreurs = sortie.try_clone().unwrap();
        let mut sortie = sortie;
        sortie.write_all(b"sortie\n").unwrap();
        erreurs.write_all(b"erreur\n").unwrap();
        drop((sortie, erreurs));
        assert_eq!(fs::read_to_string(&commun).unwrap(), "sortie\nerreur\n");

        let nombre = fs::read_dir(&journaux).unwrap().count();
        assert_eq!(nombre, 8);
    }

    #[test]
    fn lecture_des_noms_de_journal() {
        let t = h(2026, 12, 11, 21, 4, 5);
        for (profil, rang) in [
            ("G7", 1),
            ("G7", 2),
            ("FPL-leger", 1),
            ("FPL-leger", 17),
            ("H4_rc_4", 9999),
        ] {
            let nom = nom_journal_partie(profil, t, rang).unwrap();
            let lu = lire_nom_journal_partie(&nom).unwrap_or_else(|| panic!("{nom} non relu"));
            assert_eq!(
                lu,
                NomJournalPartie {
                    profil: profil.to_string(),
                    horodatage: t,
                    rang
                }
            );
        }
        for autre in [
            NOM_JOURNAL_LANCEUR,
            "parties.csv",
            "G7-20261211-210405.txt",
            "G7-2026121-210405.log",
            "-20261211-210405.log",
            "G7-20261311-210405.log",
            "G7_20261211-210405.log",
            "20261211-210405.log",
        ] {
            assert_eq!(lire_nom_journal_partie(autre), None, "{autre}");
        }
        // Un rang mal écrit (zéro en tête) ne fait pas un nom de journal.
        let lu = lire_nom_journal_partie("G7-20261211-210405-01.log");
        assert_eq!(lu, None);
        // Revue M10 : le profil d'un nom relu suit la règle des préfixes de journal. Point ou espace final, nom
        // réservé de Windows (NUL, CON, COM1… dans toutes les casses), espace, accent : ce n'est pas un journal de
        // partie, et le nom ne devient jamais un chemin.
        for reserve in [
            "NUL.-20261211-210405.log",
            "G7.-20261211-210405.log",
            "G7 -20261211-210405.log",
            "CON-20261211-210405.log",
            "com1-20261211-210405.log",
            "Lpt9-20261211-210405-2.log",
            "AUX.x-20261211-210405.log",
            "G7 keep-20261211-210405.log",
            "léger-20261211-210405.log",
        ] {
            assert_eq!(lire_nom_journal_partie(reserve), None, "{reserve}");
        }
        assert!(lire_nom_journal_partie("jouer-g7-keep-20261210-125100.log").is_some());
    }

    // --- Journal du lanceur ---

    #[test]
    fn journal_du_lanceur_en_ajout_seulement() {
        let dossier = DossierTemporaire::nouveau("ajout");
        let journaux = dossier.0.join("journaux");
        let journal = JournalLanceur::dans(&journaux);
        assert_eq!(journal.chemin(), journaux.join("jlvi.log"));
        assert!(!journal.chemin().exists(), "rien n'est créé avant la première ligne");

        for cle in ["journal.action.lancement", "journal.action.fin", "journal.action.refus"] {
            assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
        }
        let lancement = textes::texte_avec(
            "journal.action.lancement",
            &[("profil", "G7"), ("journal", "G7-20261211-210405.log")],
        );
        let fin = textes::texte_avec("journal.action.fin", &[("profil", "G7"), ("code", "0")]);
        journal.ajouter_a(h(2026, 12, 11, 21, 4, 5), &lancement).unwrap();
        journal.ajouter_a(h(2026, 12, 11, 21, 40, 0), &fin).unwrap();
        let attendu = format!("2026-12-11 21:04:05  {lancement}\n2026-12-11 21:40:00  {fin}\n");
        assert_eq!(fs::read_to_string(journal.chemin()).unwrap(), attendu);

        // Un second objet sur le même fichier ajoute à la suite, sans rien réécrire.
        let autre = JournalLanceur::dans(&journaux);
        autre.ajouter_a(h(2026, 12, 11, 22, 0, 0), "suite").unwrap();
        let contenu = fs::read_to_string(journal.chemin()).unwrap();
        assert!(contenu.starts_with(&attendu));
        assert!(contenu.ends_with("2026-12-11 22:00:00  suite\n"));

        // Un journal plus ancien, écrit par une version précédente, est gardé tel quel.
        let ancien = DossierTemporaire::nouveau("ancien");
        fs::write(ancien.0.join(NOM_JOURNAL_LANCEUR), "ligne ancienne sans fin de ligne").unwrap();
        let journal = JournalLanceur::dans(&ancien.0);
        journal.ajouter("maintenant").unwrap();
        let contenu = fs::read_to_string(journal.chemin()).unwrap();
        let (avant, apres) = contenu.split_at("ligne ancienne sans fin de ligne".len());
        assert_eq!(avant, "ligne ancienne sans fin de ligne");
        assert!(apres.ends_with("  maintenant\n"));
        let horodatage = &apres[..19];
        assert_eq!(horodatage.as_bytes()[4], b'-');
        assert_eq!(horodatage.as_bytes()[10], b' ');
        assert_eq!(horodatage.as_bytes()[13], b':');
    }

    #[test]
    fn journal_du_lanceur_sans_fausse_entree() {
        let t = h(2026, 12, 11, 21, 4, 5);
        let entree = entree_horodatee(t, "refus\r\n2026-01-01 00:00:00  fausse entrée\rfin\u{1b}[31m\tok\n");
        let marge = " ".repeat(21);
        assert_eq!(
            entree,
            format!(
                "2026-12-11 21:04:05  refus\n{marge}2026-01-01 00:00:00  fausse entrée\n{marge}fin\u{FFFD}[31m\tok\n"
            )
        );
        assert_eq!(entree_horodatee(t, ""), "2026-12-11 21:04:05  \n");
    }

    // --- Assainissement ---

    #[test]
    fn assainissement_des_chemins_d_utilisateur() {
        let nom = "Joueur Fictif";
        let profil = faux_profil(nom);
        let a = Assainisseur::nouveau()
            .avec_dossier_profil(&profil)
            .avec_utilisateur(nom)
            .avec_dossier_du_jeu(format!("{profil}\\Desktop\\Jeu Fictif"));

        let cas = [
            (
                format!("Données : {profil}\\AppData\\Local\\JLVI\\donnees"),
                "Données : %UTILISATEUR%\\AppData\\Local\\JLVI\\donnees".to_string(),
            ),
            (
                format!("{profil}\\Desktop\\Jeu Fictif\\jeu.exe a démarré"),
                "%DOSSIER_DU_JEU%\\jeu.exe a démarré".to_string(),
            ),
            (
                format!("{}/desktop/jeu fictif/x.dll", profil.to_lowercase().replace('\\', "/")),
                "%DOSSIER_DU_JEU%/x.dll".to_string(),
            ),
            (
                format!("{{\"cache\": \"{}\\\\cache\"}}", profil.replace('\\', "\\\\")),
                "{\"cache\": \"%UTILISATEUR%\\\\cache\"}".to_string(),
            ),
            (format!("\\\\?\\{profil}\\x"), "\\\\?\\%UTILISATEUR%\\x".to_string()),
            (
                format!("compte {nom} connecté"),
                "compte <UTILISATEUR> connecté".to_string(),
            ),
            (
                format!("fin de phrase {profil}."),
                "fin de phrase %UTILISATEUR%.".to_string(),
            ),
        ];
        for (entree, attendu) in &cas {
            assert_eq!(&a.assainir(entree), attendu);
        }

        // Les dossiers de profil d'autres noms sont remplacés aussi, sans configuration.
        let g = Assainisseur::nouveau();
        let autre = faux_profil("AutreFaux");
        assert_eq!(
            g.assainir(&format!("{autre}\\Documents\\a.txt")),
            "%UTILISATEUR%\\Documents\\a.txt"
        );
        assert_eq!(
            g.assainir(&format!("{}\\x", faux_profil("Prénom Nomfictif"))),
            "%UTILISATEUR%\\x"
        );
        assert_eq!(
            g.assainir(&format!("d:/{}/{}/x", "Users", "AutreFaux")),
            "%UTILISATEUR%/x"
        );
        assert_eq!(
            g.assainir(&format!("/c/{}/{}/x", "Users", "AutreFaux")),
            "%UTILISATEUR%/x"
        );
        assert_eq!(
            g.assainir(&format!("/mnt/c/{}/{}/x", "Users", "AutreFaux")),
            "%UTILISATEUR%/x"
        );
        assert_eq!(
            g.assainir(&format!("dossier {} vide", faux_profil("AutreFaux"))),
            "dossier %UTILISATEUR% vide"
        );

        // Ce qui ne désigne personne reste tel quel.
        for neutre in [
            faux_profil("Public") + "\\Documents",
            faux_profil("Default") + "\\NTUSER.DAT",
            faux_profil("%USERNAME%") + "\\x",
            faux_profil("<UTILISATEUR>") + "\\x",
            "C:\\Program Files\\JLVI\\jlvi.exe".to_string(),
            "Fichier abc:\\Users\\".to_string(),
        ] {
            assert_eq!(g.assainir(&neutre), neutre);
        }
    }

    #[test]
    fn assainissement_des_adresses() {
        let a = Assainisseur::nouveau();
        let adresse = format!("{}@{}", "joueur.fictif", "domaine-fictif.invalid");
        let adresse_fr = format!("{}+{}@{}.{}", "faux", "jlvi", "exemple-faux", "fr");
        assert_eq!(a.assainir(&format!("contact : {adresse}.")), "contact : <COURRIEL>.");
        assert_eq!(
            a.assainir(&format!("<{adresse_fr}>, {adresse}")),
            "<<COURRIEL>>, <COURRIEL>"
        );
        for neutre in ["vkd3d@1.2", "a@b", "@sous", "x@y.z1", "objet@ ici", "fin@."] {
            assert_eq!(a.assainir(neutre), neutre);
        }
    }

    #[test]
    fn assainissement_des_identifiants() {
        let a = Assainisseur::nouveau();
        let identifiant = format!("{}#{}", "FauxJoueur", 48_213);
        assert_eq!(
            a.assainir(&format!("connecté à {identifiant} via Parsec")),
            "connecté à <IDENTIFIANT> via Parsec"
        );
        assert_eq!(
            a.assainir(&format!("({}#{})", "faux.joueur-2", 1234)),
            "(<IDENTIFIANT>)"
        );
        for neutre in [
            format!("{}#{}", "joueur", 123),
            format!("#{}", 12_345),
            format!("pipeline #{}", 1234),
            format!("{}#{}", "a", 12_345),
        ] {
            assert_eq!(a.assainir(&neutre), neutre);
        }
    }

    #[test]
    fn assainissement_des_noms_de_machine() {
        let a = Assainisseur::nouveau().avec_machine("PC-FICTIF-42");
        assert_eq!(a.assainir("hôte PC-FICTIF-42 prêt"), "hôte <PC> prêt");
        assert_eq!(a.assainir("hôte pc-fictif-42."), "hôte <PC>.");
        assert_eq!(a.assainir("hôte PC-FICTIF-420"), "hôte PC-FICTIF-420");
        let par_defaut = format!("{}-{}", "DESKTOP", "F4UX0RD");
        assert_eq!(a.assainir(&format!("machine {par_defaut}")), "machine <PC>");
        assert_eq!(a.assainir(&format!("{}-{}\n", "LAPTOP", "0FAUX00")), "<PC>\n");
        assert_eq!(
            a.assainir("desktop-f4ux0rd DESKTOP-F4UX0RDX"),
            "desktop-f4ux0rd DESKTOP-F4UX0RDX"
        );
        // Noms trop courts ou gabarits : pas de remplacement dans le texte.
        let b = Assainisseur::nouveau()
            .avec_machine("PC")
            .avec_utilisateur("admin")
            .avec_utilisateur("Al");
        assert_eq!(b.assainir("PC admin Al"), "PC admin Al");
    }

    #[test]
    fn assainissement_depuis_des_variables() {
        let variables: HashMap<&str, String> = HashMap::from([
            ("USERPROFILE", faux_profil("JoueurFictif.DOMAINE")),
            ("USERNAME", "JoueurFictif".to_string()),
            ("COMPUTERNAME", "PC-FICTIF-7".to_string()),
            ("USERDOMAIN", "pc-fictif-7".to_string()),
        ]);
        let a = Assainisseur::depuis_variables(|nom| variables.get(nom).map(OsString::from));
        assert_eq!(
            a.machines.len(),
            1,
            "le domaine égal au nom du PC n'est compté qu'une fois"
        );
        let ligne = format!(
            "{}\\Saved Games\\x.sav ouvert par JoueurFictif sur PC-FICTIF-7 ({})\r\n",
            faux_profil("JoueurFictif.DOMAINE"),
            format_args!("{}@{}", "joueurfictif", "faux.invalid")
        );
        assert_eq!(
            a.assainir(&ligne),
            "%UTILISATEUR%\\Saved Games\\x.sav ouvert par <UTILISATEUR> sur <PC> (<COURRIEL>)\r\n"
        );

        // Sans variable : seulement les règles générales, sans erreur.
        let vide = Assainisseur::depuis_variables(|_| None);
        assert_eq!(
            vide.assainir("JoueurFictif sur PC-FICTIF-7"),
            "JoueurFictif sur PC-FICTIF-7"
        );
    }

    #[test]
    fn assainissement_avec_l_environnement_reel() {
        // Les valeurs réelles restent en mémoire : les messages d'échec ne les affichent pas.
        let a = Assainisseur::depuis_environnement();
        if let Some(profil) = std::env::var_os("USERPROFILE").map(|v| v.to_string_lossy().into_owned()) {
            let sortie = a.assainir(&format!("{profil}\\AppData\\x.log"));
            assert!(
                sortie == "%UTILISATEUR%\\AppData\\x.log",
                "dossier de profil réel non remplacé"
            );
        }
        if let Some(machine) = std::env::var_os("COMPUTERNAME").map(|v| v.to_string_lossy().into_owned())
            && machine.chars().count() >= 3
        {
            let sortie = a.assainir(&format!("hôte {machine} prêt"));
            assert!(sortie == "hôte <PC> prêt", "nom du PC réel non remplacé");
        }
    }

    #[test]
    fn assainissement_garde_le_reste_intact() {
        let a = Assainisseur::nouveau()
            .avec_utilisateur("JoueurFictif")
            .avec_machine("PC-FICTIF-7");
        let journal = "[larp] times between presents over 150 frames: avg 33,4 ms (12 being made)\r\n\
                       [larp] listed=83521 queued=0\r\n\
                       Fenêtre 1792x971, rendu 960x544\n\
                       sans fin de ligne";
        assert_eq!(a.assainir(journal), journal);
        assert_eq!(a.assainir(""), "");
    }

    #[test]
    fn assainir_un_fichier_sans_rien_ecraser() {
        let dossier = DossierTemporaire::nouveau("assainir");
        let source = dossier.0.join("G7-20261211-210405.log");
        let destination = dossier.0.join("G7-20261211-210405.assaini.log");
        let profil = faux_profil("JoueurFictif");
        let mut contenu = format!(
            "jeu : {profil}\\Desktop\\Jeu Fictif\\jeu.exe\r\nami : {}#{}\n",
            "FauxJoueur", 4821
        )
        .into_bytes();
        contenu.extend_from_slice(b"octet invalide : \xff\n");
        fs::write(&source, &contenu).unwrap();

        let a = Assainisseur::nouveau().avec_dossier_du_jeu(format!("{profil}\\Desktop\\Jeu Fictif"));
        a.assainir_fichier(&source, &destination).unwrap();
        assert_eq!(fs::read(&source).unwrap(), contenu, "la source n'est pas modifiée");
        assert_eq!(
            fs::read_to_string(&destination).unwrap(),
            "jeu : %DOSSIER_DU_JEU%\\jeu.exe\r\nami : <IDENTIFIANT>\noctet invalide : \u{FFFD}\n"
        );

        // Jamais d'écrasement : ni d'une copie assainie existante, ni de la source elle-même.
        let avant = fs::read(&destination).unwrap();
        let erreur = a.assainir_fichier(&source, &destination).unwrap_err();
        assert_eq!(erreur.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&destination).unwrap(), avant);
        let erreur = a.assainir_fichier(&source, &source).unwrap_err();
        assert_eq!(erreur.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&source).unwrap(), contenu);
    }
}
