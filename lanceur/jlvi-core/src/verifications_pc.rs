//! Vérifications du PC pour le cache des shaders (lanceur 0.4.0), en lecture seule : type du disque du cache (NVMe,
//! SSD SATA, disque dur) et présence d'une exclusion de l'antivirus Windows Defender pour le dossier du cache.
//!
//! Idée reprise de la page « PC Setup » du lanceur de vodka-rdna v1.4.1-pre.2 (GPL-3.0,
//! `launcher\src-tauri\src\pcsetup.rs` : `check_cache_drive_with`, `check_defender`, `path_is_excluded`). Différences :
//! - **rien n'est jamais appliqué** : vodka-rdna propose d'ajouter l'exclusion en administrateur ; JLVI ne demande
//!   jamais l'élévation (S2) et ne change rien au système (S3). La page explique comment l'utilisateur peut le faire
//!   lui-même dans Sécurité Windows, s'il le veut ;
//! - aucun interpréteur n'est lancé (S12) : le type du disque est lu par `DeviceIoControl`
//!   (`IOCTL_STORAGE_QUERY_PROPERTY`, sans droit d'accès au volume) et les exclusions par `RegOpenKeyExW` en lecture.
//!   Windows réserve d'ordinaire la liste des exclusions aux administrateurs : sans elle, le verdict est « inconnu »,
//!   jamais deviné.

use std::path::Path;

use crate::textes::{texte, texte_avec};

// ---------------------------------------------------------------------------------------------------------------
// Disque du cache
// ---------------------------------------------------------------------------------------------------------------

/// Type d'un disque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeDisque {
    Nvme,
    /// SSD branché en SATA.
    SsdSata,
    /// SSD sur un autre bus (USB, RAID…).
    Ssd,
    /// Disque dur à plateaux (temps d'accès).
    DisqueDur,
    Inconnu,
}

/// Code `STORAGE_BUS_TYPE` de NVMe.
const BUS_NVME: i32 = 17;
/// Code `STORAGE_BUS_TYPE` de SATA.
const BUS_SATA: i32 = 11;

/// Type d'un disque d'après son bus et son temps d'accès (`IncursSeekPenalty`). Fonction pure.
pub fn type_de_disque(bus: Option<i32>, temps_d_acces: Option<bool>) -> TypeDisque {
    match (bus, temps_d_acces) {
        (Some(BUS_NVME), _) => TypeDisque::Nvme,
        (_, Some(true)) => TypeDisque::DisqueDur,
        (Some(BUS_SATA), Some(false)) => TypeDisque::SsdSata,
        (_, Some(false)) => TypeDisque::Ssd,
        _ => TypeDisque::Inconnu,
    }
}

/// Lettre du lecteur d'un chemin (`C:`), ou `None` (chemin réseau, relatif, dossier de montage).
pub fn lecteur(chemin: &Path) -> Option<String> {
    let texte = chemin.to_string_lossy();
    let texte = texte.strip_prefix(r"\\?\").unwrap_or(&texte);
    let octets = texte.as_bytes();
    (octets.len() >= 2 && octets[0].is_ascii_alphabetic() && octets[1] == b':')
        .then(|| format!("{}:", (octets[0] as char).to_ascii_uppercase()))
}

/// Type du disque qui porte `chemin`. Lecture seule ; `Inconnu` si rien ne se lit.
pub fn disque_du_chemin(chemin: &Path) -> TypeDisque {
    match lecteur(chemin) {
        Some(lecteur) => {
            let (bus, temps) = natif::proprietes_du_lecteur(&lecteur);
            type_de_disque(bus, temps)
        }
        None => TypeDisque::Inconnu,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Exclusion de Windows Defender
// ---------------------------------------------------------------------------------------------------------------

/// Ce que JLVI a pu lire des exclusions de dossiers de Windows Defender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LectureExclusions {
    /// La liste a été lue (elle peut être vide).
    Lue(Vec<String>),
    /// Windows refuse la lecture sans droits d'administrateur.
    Reservee,
    /// Clé absente : Defender n'est pas là, ou un autre antivirus le remplace.
    Absente,
}

/// Verdict de l'exclusion pour le dossier du cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusionCache {
    Exclu,
    NonExclu,
    /// Liste illisible sans administrateur : ni oui ni non.
    Inconnue,
    /// Defender absent : rien à exclure.
    SansDefender,
}

fn normaliser(chemin: &str) -> String {
    let mut texte = chemin.trim().replace('/', "\\");
    if let Some(reste) = texte.strip_prefix(r"\\?\") {
        texte = reste.to_owned();
    }
    while texte.len() > 3 && texte.ends_with('\\') {
        texte.pop();
    }
    texte.to_lowercase()
}

/// `cible` est exclue par l'une des `exclusions` : égale, ou dans un dossier exclu. Casse et `/` ignorés.
pub fn chemin_exclu(cible: &str, exclusions: &[String]) -> bool {
    let cible = normaliser(cible);
    if cible.is_empty() {
        return false;
    }
    exclusions.iter().any(|brute| {
        let exclusion = normaliser(brute);
        !exclusion.is_empty()
            && (cible == exclusion
                || (cible.starts_with(&exclusion)
                    && (exclusion.ends_with('\\') || cible.as_bytes().get(exclusion.len()) == Some(&b'\\'))))
    })
}

/// Verdict pour `cache`. Fonction pure.
pub fn exclusion_du_cache(cache: &str, lecture: &LectureExclusions) -> ExclusionCache {
    match lecture {
        LectureExclusions::Lue(exclusions) if chemin_exclu(cache, exclusions) => ExclusionCache::Exclu,
        LectureExclusions::Lue(_) => ExclusionCache::NonExclu,
        LectureExclusions::Reservee => ExclusionCache::Inconnue,
        LectureExclusions::Absente => ExclusionCache::SansDefender,
    }
}

/// Exclusions lues dans le registre (réglage de l'utilisateur et stratégie de groupe), en lecture seule.
pub fn lire_exclusions() -> LectureExclusions {
    natif::exclusions()
}

// ---------------------------------------------------------------------------------------------------------------
// Vue
// ---------------------------------------------------------------------------------------------------------------

/// Une vérification affichée : titre, statut (`ok`, `avert` ou `info`), constat et conseil.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Verification {
    pub titre: String,
    pub statut: &'static str,
    pub texte: String,
    pub conseil: Option<String>,
}

/// Vérification du disque du cache.
pub fn verification_disque(cache: &Path, disque: TypeDisque) -> Verification {
    let lecteur = lecteur(cache).unwrap_or_else(|| cache.display().to_string());
    let (statut, cle, conseil) = match disque {
        TypeDisque::Nvme => ("ok", "verifications_pc.disque.nvme", None),
        TypeDisque::SsdSata => ("ok", "verifications_pc.disque.ssd_sata", None),
        TypeDisque::Ssd => ("ok", "verifications_pc.disque.ssd", None),
        TypeDisque::DisqueDur => (
            "avert",
            "verifications_pc.disque.disque_dur",
            Some(texte("verifications_pc.disque.conseil_disque_dur")),
        ),
        TypeDisque::Inconnu => ("info", "verifications_pc.disque.inconnu", None),
    };
    Verification {
        titre: texte("verifications_pc.disque.titre"),
        statut,
        texte: texte_avec(cle, &[("disque", &lecteur), ("dossier", &cache.display().to_string())]),
        conseil,
    }
}

/// Vérification de l'exclusion du cache. Le conseil explique comment l'ajouter soi-même : JLVI ne le fait jamais.
pub fn verification_defender(cache: &Path, exclusion: ExclusionCache) -> Verification {
    let dossier = cache.display().to_string();
    let comment = texte_avec("verifications_pc.defender.comment", &[("dossier", &dossier)]);
    let (statut, cle, conseil) = match exclusion {
        ExclusionCache::Exclu => ("ok", "verifications_pc.defender.exclu", None),
        ExclusionCache::NonExclu => ("avert", "verifications_pc.defender.non_exclu", Some(comment)),
        ExclusionCache::Inconnue => ("info", "verifications_pc.defender.inconnue", Some(comment)),
        ExclusionCache::SansDefender => ("info", "verifications_pc.defender.absent", None),
    };
    Verification {
        titre: texte("verifications_pc.defender.titre"),
        statut,
        texte: texte_avec(cle, &[("dossier", &dossier)]),
        conseil,
    }
}

/// Les deux vérifications pour le cache d'un profil, lues sur ce PC.
pub fn verifier(cache: &Path) -> Vec<Verification> {
    let lecture = lire_exclusions();
    vec![
        verification_disque(cache, disque_du_chemin(cache)),
        verification_defender(cache, exclusion_du_cache(&cache.to_string_lossy(), &lecture)),
    ]
}

// ---------------------------------------------------------------------------------------------------------------
// Lectures de Windows
// ---------------------------------------------------------------------------------------------------------------

#[cfg(windows)]
mod natif {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
        INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
        STORAGE_PROPERTY_QUERY, StorageDeviceProperty, StorageDeviceSeekPenaltyProperty,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_READ, KEY_WOW64_64KEY, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    };

    use super::LectureExclusions;

    /// Ruche de la machine, ouverte en lecture seulement (`KEY_READ`).
    const RUCHE: HKEY = windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE; // jlvi-securite: lecture seule
    /// Exclusions de dossiers réglées dans Sécurité Windows, puis par stratégie de groupe.
    const CLES: [&str; 2] = [
        r"SOFTWARE\Microsoft\Windows Defender\Exclusions\Paths",
        r"SOFTWARE\Policies\Microsoft\Windows Defender\Exclusions\Paths",
    ];
    /// Noms lus au plus par clé.
    const VALEURS_MAX: u32 = 4096;

    fn large(texte: &str) -> Vec<u16> {
        texte.encode_utf16().chain(Some(0)).collect()
    }

    /// Bus et temps d'accès du disque du lecteur (`C:`), lus sans aucun droit d'accès au volume.
    pub(super) fn proprietes_du_lecteur(lecteur: &str) -> (Option<i32>, Option<bool>) {
        let nom = large(&format!(r"\\.\{lecteur}"));
        // SAFETY: nom terminé par un nul ; accès 0 : seules les requêtes de propriétés sont permises.
        let poignee = unsafe {
            CreateFileW(
                nom.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if poignee == INVALID_HANDLE_VALUE || poignee.is_null() {
            return (None, None);
        }
        let requete = |propriete| STORAGE_PROPERTY_QUERY {
            PropertyId: propriete,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        let mut descripteur = [0u8; 1024];
        let mut rendus = 0u32;
        let demande = requete(StorageDeviceProperty);
        // SAFETY: la requête et le tampon vivent pendant l'appel, leurs tailles sont données.
        let bus = unsafe {
            DeviceIoControl(
                poignee,
                IOCTL_STORAGE_QUERY_PROPERTY,
                (&raw const demande).cast(),
                size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                descripteur.as_mut_ptr().cast(),
                descripteur.len() as u32,
                &mut rendus,
                null_mut(),
            )
        } != 0
            && rendus as usize >= size_of::<STORAGE_DEVICE_DESCRIPTOR>();
        let bus = bus.then(|| {
            // SAFETY: le tampon contient au moins un descripteur entier ; lecture sans alignement.
            let lu: STORAGE_DEVICE_DESCRIPTOR = unsafe { descripteur.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>().read_unaligned() };
            lu.BusType
        });
        let mut penalite = DEVICE_SEEK_PENALTY_DESCRIPTOR {
            Version: 0,
            Size: 0,
            IncursSeekPenalty: false,
        };
        let demande = requete(StorageDeviceSeekPenaltyProperty);
        // SAFETY: la requête et la réponse vivent pendant l'appel, leurs tailles sont données.
        let lu = unsafe {
            DeviceIoControl(
                poignee,
                IOCTL_STORAGE_QUERY_PROPERTY,
                (&raw const demande).cast(),
                size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                (&raw mut penalite).cast(),
                size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
                &mut rendus,
                null_mut(),
            )
        } != 0
            && rendus as usize >= size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>();
        // SAFETY: poignée ouverte ci-dessus, fermée une fois.
        unsafe { CloseHandle(poignee) };
        (bus, lu.then_some(penalite.IncursSeekPenalty))
    }

    /// Noms des valeurs d'une clé (chaque nom est un dossier exclu). `Err(code)` si la clé ne s'ouvre pas.
    fn noms_des_valeurs(cle: &str) -> Result<Vec<String>, u32> {
        let cle = large(cle);
        let mut ouverte: HKEY = null_mut();
        // SAFETY: nom de clé terminé par un nul ; ouverture en lecture seule.
        let code = unsafe { RegOpenKeyExW(RUCHE, cle.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut ouverte) };
        if code != ERROR_SUCCESS {
            return Err(code);
        }
        let mut noms = Vec::new();
        for rang in 0..VALEURS_MAX {
            let mut nom = [0u16; 1024];
            let mut longueur = nom.len() as u32;
            // SAFETY: `nom` a `longueur` caractères ; données et type non demandés.
            let code = unsafe {
                RegEnumValueW(
                    ouverte,
                    rang,
                    nom.as_mut_ptr(),
                    &mut longueur,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if code == ERROR_NO_MORE_ITEMS {
                break;
            }
            if code == ERROR_SUCCESS {
                noms.push(String::from_utf16_lossy(&nom[..(longueur as usize).min(nom.len())]));
            }
        }
        // SAFETY: clé ouverte ci-dessus, fermée une fois.
        unsafe { RegCloseKey(ouverte) };
        Ok(noms)
    }

    pub(super) fn exclusions() -> LectureExclusions {
        let mut toutes = Vec::new();
        let mut reservee = false;
        let mut lue = false;
        for cle in CLES {
            match noms_des_valeurs(cle) {
                Ok(noms) => {
                    lue = true;
                    toutes.extend(noms);
                }
                Err(ERROR_ACCESS_DENIED) => reservee = true,
                Err(ERROR_FILE_NOT_FOUND) | Err(_) => {}
            }
        }
        // Une exclusion trouvée suffit ; sinon, une liste réservée laisse la réponse inconnue.
        if !toutes.is_empty() {
            LectureExclusions::Lue(toutes)
        } else if reservee {
            LectureExclusions::Reservee
        } else if lue {
            LectureExclusions::Lue(Vec::new())
        } else {
            LectureExclusions::Absente
        }
    }
}

#[cfg(not(windows))]
mod natif {
    use super::LectureExclusions;

    pub(super) fn proprietes_du_lecteur(_lecteur: &str) -> (Option<i32>, Option<bool>) {
        (None, None)
    }

    pub(super) fn exclusions() -> LectureExclusions {
        LectureExclusions::Absente
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textes::{Langue, dans_la_langue};

    #[test]
    fn type_du_disque_selon_bus_et_temps_d_acces() {
        assert_eq!(type_de_disque(Some(17), Some(false)), TypeDisque::Nvme);
        assert_eq!(type_de_disque(Some(17), None), TypeDisque::Nvme);
        assert_eq!(type_de_disque(Some(11), Some(false)), TypeDisque::SsdSata);
        assert_eq!(type_de_disque(Some(11), Some(true)), TypeDisque::DisqueDur);
        assert_eq!(type_de_disque(Some(7), Some(false)), TypeDisque::Ssd);
        assert_eq!(type_de_disque(None, Some(true)), TypeDisque::DisqueDur);
        assert_eq!(type_de_disque(Some(11), None), TypeDisque::Inconnu);
        assert_eq!(type_de_disque(None, None), TypeDisque::Inconnu);
    }

    #[test]
    fn lecteur_d_un_chemin() {
        assert_eq!(lecteur(Path::new(r"d:\JLVI\cache")).as_deref(), Some("D:"));
        assert_eq!(lecteur(Path::new(r"\\?\C:\x")).as_deref(), Some("C:"));
        assert_eq!(lecteur(Path::new(r"\\serveur\partage")), None);
        assert_eq!(lecteur(Path::new("relatif")), None);
        assert_eq!(disque_du_chemin(Path::new(r"\\serveur\partage")), TypeDisque::Inconnu);
    }

    #[test]
    fn exclusion_d_un_dossier_ou_de_son_parent() {
        let exclusions = vec![r"D:\JLVI\".to_owned(), "c:/jeux/cache".to_owned()];
        assert!(chemin_exclu(r"D:\JLVI\caches\G7", &exclusions));
        assert!(chemin_exclu(r"d:\jlvi", &exclusions));
        assert!(chemin_exclu(r"C:\Jeux\Cache", &exclusions));
        assert!(chemin_exclu(r"C:\Jeux\Cache\sous", &exclusions));
        assert!(!chemin_exclu(r"C:\Jeux\Cache2", &exclusions));
        assert!(!chemin_exclu(r"D:\JLV", &exclusions));
        assert!(!chemin_exclu("", &exclusions));
        assert!(!chemin_exclu(r"D:\x", &[String::new()]));
        // Un lecteur entier exclu couvre tout le lecteur.
        assert!(chemin_exclu(r"E:\a\b", &[r"E:\".to_owned()]));
    }

    #[test]
    fn verdicts_sans_jamais_deviner() {
        let cache = r"D:\JLVI\caches\G7";
        assert_eq!(
            exclusion_du_cache(cache, &LectureExclusions::Lue(vec![r"D:\JLVI".into()])),
            ExclusionCache::Exclu
        );
        assert_eq!(exclusion_du_cache(cache, &LectureExclusions::Lue(Vec::new())), ExclusionCache::NonExclu);
        assert_eq!(exclusion_du_cache(cache, &LectureExclusions::Reservee), ExclusionCache::Inconnue);
        assert_eq!(exclusion_du_cache(cache, &LectureExclusions::Absente), ExclusionCache::SansDefender);
    }

    #[test]
    fn vues_et_conseils() {
        dans_la_langue(Langue::Francais, || {
            let cache = Path::new(r"D:\JLVI\caches\G7");
            let hdd = verification_disque(cache, TypeDisque::DisqueDur);
            assert_eq!(hdd.statut, "avert");
            assert!(hdd.texte.contains("D:"), "{}", hdd.texte);
            assert!(hdd.conseil.is_some());
            assert_eq!(verification_disque(cache, TypeDisque::Nvme).statut, "ok");
            assert!(verification_disque(cache, TypeDisque::Nvme).conseil.is_none());
            assert_eq!(verification_disque(cache, TypeDisque::Inconnu).statut, "info");
            let non = verification_defender(cache, ExclusionCache::NonExclu);
            assert_eq!(non.statut, "avert");
            // Le conseil explique la démarche manuelle, avec le dossier ; il ne propose rien d'automatique.
            let conseil = non.conseil.unwrap();
            assert!(conseil.contains(r"D:\JLVI\caches\G7"), "{conseil}");
            assert_eq!(verification_defender(cache, ExclusionCache::Inconnue).statut, "info");
            assert_eq!(verification_defender(cache, ExclusionCache::Exclu).statut, "ok");
        });
    }

    /// Lecture réelle de ce PC : ne doit ni planter ni écrire ; le résultat dépend de la machine.
    #[test]
    fn lectures_reelles_sans_ecriture() {
        // Affiché avec --nocapture, pour relire ce que voit ce PC.
        eprintln!("exclusions : {:?}", lire_exclusions());
        for lecteur in [r"C:\", r"D:\"] {
            eprintln!("{lecteur} : {:?}", disque_du_chemin(Path::new(lecteur)));
        }
    }

    #[test]
    fn aucune_api_d_ecriture_dans_ce_fichier() {
        // Les noms sont assemblés ici pour que ce test ne se cite pas lui-même.
        let source = include_str!("verifications_pc.rs");
        let interdits: Vec<String> = [("Reg", "SetValue"), ("Reg", "CreateKey"), ("Reg", "DeleteKey"), ("Add-Mp", "Preference")]
            .iter()
            .map(|(debut, fin)| format!("{debut}{fin}"))
            .collect();
        for interdit in &interdits {
            assert!(!source.contains(interdit.as_str()), "{interdit} dans verifications_pc.rs");
        }
        assert!(source.contains("KEY_READ"), "ouverture en lecture seule attendue");
    }
}
