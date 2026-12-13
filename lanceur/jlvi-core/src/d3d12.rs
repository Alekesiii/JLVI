//! Runtime D3D12 propre au paquet (Agility SDK de Microsoft) : l'exe du paquet le demande-t-il, et le trouve-t-il ?
//!
//! Un exe qui exporte les deux données `D3D12SDKVersion` et `D3D12SDKPath` demande au chargeur de D3D12 de prendre le
//! `D3D12Core.dll` de cette version dans ce dossier, relatif à l'exe, à la place de celui de Windows : `.\D3D12\` pour
//! larp et ses dérivés, d'où `bin\D3D12\D3D12Core.dll` dans un paquet. Sans ce fichier, quand le runtime de Windows est
//! plus ancien que la version demandée, aucune carte ne se crée et D3D12 rend `D3D12_ERROR_INVALID_REDIST`
//! (0x887E0003, « The D3D12 SDK version configuration of the host exe is invalid », `winerror.h`) ; le pack Frame
//! Pacing Lab note ensuite un arrêt sur 0xE06D7363.
//!
//! [`etat_runtime`] lit seulement l'en-tête de l'exe et sa table des exports (format PE), par petits morceaux : rien
//! n'est chargé ni exécuté, et rien n'est écrit. Les textes lus dans l'exe sont des données (S12) : le dossier exporté
//! sert seulement à savoir si un fichier existe. Un exe qui ne se lit pas comme un exe Windows rend
//! [`EtatRuntime::Inconnu`] : sa conformité est l'affaire de la garde de l'empreinte (S10).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Export qui donne la version du runtime demandée (un entier sur 32 bits).
pub const EXPORT_VERSION: &str = "D3D12SDKVersion";
/// Export qui donne le dossier du runtime, relatif à l'exe (un pointeur vers un texte terminé par un zéro).
pub const EXPORT_DOSSIER: &str = "D3D12SDKPath";
/// Dossier pris quand l'exe exporte la version mais que son dossier ne se lit pas : celui de larp et de Microsoft.
pub const DOSSIER_PAR_DEFAUT: &str = r".\D3D12\";
/// Fichier du runtime, dans ce dossier.
pub const FICHIER_RUNTIME: &str = "D3D12Core.dll";

/// Sections au plus dans un exe que Windows accepte de charger.
const SECTIONS_MAX: usize = 96;
/// Noms exportés au plus : au-delà, l'exe est tenu pour illisible.
const NOMS_MAX: usize = 1 << 16;
/// Longueur lue d'un nom exporté : les deux noms cherchés sont plus courts.
const LONGUEUR_NOM: usize = 32;
/// Longueur lue du dossier exporté (`MAX_PATH`).
const LONGUEUR_DOSSIER: usize = 260;
/// En-tête PE32+ (exe 64 bits) et PE32 (exe 32 bits).
const MAGIQUE_PE32_PLUS: u16 = 0x20B;
const MAGIQUE_PE32: u16 = 0x10B;

/// Ce que l'exe demande, d'après sa table des exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Demande {
    /// L'exe n'exporte pas `D3D12SDKVersion` : il prend le runtime de Windows.
    Aucune,
    /// L'exe demande le runtime de son paquet : la version (si elle se lit) et le dossier, relatif à l'exe, tel
    /// qu'exporté ([`DOSSIER_PAR_DEFAUT`] s'il ne se lit pas).
    Paquet { version: Option<u32>, dossier: String },
    /// L'exe ne se lit pas comme un exe Windows (absent, tronqué, autre format).
    Illisible,
}

/// Runtime D3D12 du paquet, vu avant la partie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EtatRuntime {
    /// L'exe prend le runtime de Windows.
    NonDemande,
    /// L'exe demande le runtime de son paquet, et `D3D12Core.dll` est à ce chemin.
    Present(PathBuf),
    /// L'exe demande le runtime de son paquet, et `D3D12Core.dll` manque à ce chemin.
    Absent(PathBuf),
    /// L'exe ne se lit pas : rien n'est dit.
    Inconnu,
}

/// Runtime D3D12 de l'exe du paquet : sa demande, puis la présence de `D3D12Core.dll` à l'endroit demandé. Lecture
/// seule.
pub fn etat_runtime(exe: &Path) -> EtatRuntime {
    let demande = match File::open(exe) {
        Ok(mut fichier) => demande_de(&mut fichier),
        Err(_) => Demande::Illisible,
    };
    match demande {
        Demande::Aucune => EtatRuntime::NonDemande,
        Demande::Illisible => EtatRuntime::Inconnu,
        Demande::Paquet { dossier, .. } => {
            let chemin = chemin_du_runtime(exe, &dossier);
            if chemin.is_file() {
                EtatRuntime::Present(chemin)
            } else {
                EtatRuntime::Absent(chemin)
            }
        }
    }
}

/// `D3D12Core.dll` dans `dossier` (tel qu'exporté, par exemple `.\D3D12\`), relatif au dossier de l'exe.
pub fn chemin_du_runtime(exe: &Path, dossier: &str) -> PathBuf {
    let mut chemin = if Path::new(dossier).is_absolute() {
        PathBuf::from(dossier)
    } else {
        let mut chemin = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        for morceau in dossier.split(['\\', '/']).filter(|m| !m.is_empty() && *m != ".") {
            chemin.push(morceau);
        }
        chemin
    };
    chemin.push(FICHIER_RUNTIME);
    chemin
}

/// Demande de l'exe lu par `lecteur`, d'après sa table des exports.
pub fn demande_de<R: Read + Seek>(lecteur: &mut R) -> Demande {
    lire_demande(lecteur).unwrap_or(Demande::Illisible)
}

/// Une section de l'exe : où elle est dans l'image chargée, et dans le fichier.
struct Section {
    adresse: u32,
    taille_virtuelle: u32,
    taille_brute: u32,
    debut_brut: u32,
}

/// Ce qu'il faut de l'en-tête pour suivre une adresse relative (RVA) jusque dans le fichier.
struct Image {
    sections: Vec<Section>,
    base: u64,
    pointeur_64_bits: bool,
}

impl Image {
    /// Position dans le fichier d'une adresse relative, si elle tombe dans les octets d'une section.
    fn position(&self, rva: u32) -> Option<u64> {
        self.sections.iter().find_map(|section| {
            let ecart = rva.checked_sub(section.adresse)?;
            let etendue = section.taille_virtuelle.max(section.taille_brute);
            (ecart < etendue && ecart < section.taille_brute).then(|| u64::from(section.debut_brut) + u64::from(ecart))
        })
    }

    fn lire<R: Read + Seek>(&self, lecteur: &mut R, rva: u32, longueur: usize) -> Option<Vec<u8>> {
        lire(lecteur, self.position(rva)?, longueur)
    }

    /// Texte terminé par un zéro à l'adresse relative `rva`, de moins de `longueur` octets.
    fn lire_texte<R: Read + Seek>(&self, lecteur: &mut R, rva: u32, longueur: usize) -> Option<Vec<u8>> {
        lecteur.seek(SeekFrom::Start(self.position(rva)?)).ok()?;
        let mut octets = Vec::with_capacity(longueur);
        lecteur.by_ref().take(longueur as u64).read_to_end(&mut octets).ok()?;
        let fin = octets.iter().position(|&octet| octet == 0)?;
        octets.truncate(fin);
        Some(octets)
    }

    /// Dossier exporté par `D3D12SDKPath` : la donnée exportée est un pointeur (adresse de l'image chargée à sa
    /// base préférée) vers le texte.
    fn lire_dossier<R: Read + Seek>(&self, lecteur: &mut R, rva_variable: u32) -> Option<String> {
        let adresse = if self.pointeur_64_bits {
            u64_le(&self.lire(lecteur, rva_variable, 8)?, 0)?
        } else {
            u64::from(u32_le(&self.lire(lecteur, rva_variable, 4)?, 0)?)
        };
        let rva = u32::try_from(adresse.checked_sub(self.base)?).ok()?;
        let texte = String::from_utf8(self.lire_texte(lecteur, rva, LONGUEUR_DOSSIER)?).ok()?;
        (!texte.trim().is_empty()).then_some(texte)
    }
}

fn lire_demande<R: Read + Seek>(lecteur: &mut R) -> Option<Demande> {
    let dos = lire(lecteur, 0, 0x40)?;
    if dos.get(..2)? != b"MZ" {
        return None;
    }
    let pe = u64::from(u32_le(&dos, 0x3C)?);
    let entete = lire(lecteur, pe, 24)?;
    if entete.get(..4)? != b"PE\0\0" {
        return None;
    }
    let nombre_sections = usize::from(u16_le(&entete, 6)?);
    let taille_facultative = usize::from(u16_le(&entete, 20)?);
    let facultatif = lire(lecteur, pe + 24, taille_facultative)?;
    let (base, nombre_repertoires, debut_repertoires, pointeur_64_bits) = match u16_le(&facultatif, 0)? {
        MAGIQUE_PE32_PLUS => (u64_le(&facultatif, 24)?, u32_le(&facultatif, 108)?, 112, true),
        MAGIQUE_PE32 => (u64::from(u32_le(&facultatif, 28)?), u32_le(&facultatif, 92)?, 96, false),
        _ => return None,
    };
    // Le premier répertoire de données est celui des exports.
    let (rva_exports, taille_exports) = if nombre_repertoires == 0 {
        (0, 0)
    } else {
        (
            u32_le(&facultatif, debut_repertoires)?,
            u32_le(&facultatif, debut_repertoires + 4)?,
        )
    };
    if rva_exports == 0 || taille_exports == 0 {
        return Some(Demande::Aucune);
    }
    if nombre_sections == 0 || nombre_sections > SECTIONS_MAX {
        return None;
    }
    let table = lire(lecteur, pe + 24 + taille_facultative as u64, nombre_sections * 40)?;
    let sections = table
        .as_chunks::<40>()
        .0
        .iter()
        .map(|s| {
            Some(Section {
                taille_virtuelle: u32_le(s, 8)?,
                adresse: u32_le(s, 12)?,
                taille_brute: u32_le(s, 16)?,
                debut_brut: u32_le(s, 20)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let image = Image {
        sections,
        base,
        pointeur_64_bits,
    };

    let repertoire = image.lire(lecteur, rva_exports, 40)?;
    let nombre_fonctions = u32_le(&repertoire, 20)?;
    let nombre_noms = usize::try_from(u32_le(&repertoire, 24)?).ok()?;
    let rva_fonctions = u32_le(&repertoire, 28)?;
    if nombre_noms > NOMS_MAX {
        return None;
    }
    let noms = image.lire(lecteur, u32_le(&repertoire, 32)?, nombre_noms * 4)?;
    let ordinaux = image.lire(lecteur, u32_le(&repertoire, 36)?, nombre_noms * 2)?;
    let mut rva_version = None;
    let mut rva_dossier = None;
    for rang in 0..nombre_noms {
        let Some(nom) = image.lire_texte(lecteur, u32_le(&noms, rang * 4)?, LONGUEUR_NOM) else {
            continue;
        };
        let cible = if nom == EXPORT_VERSION.as_bytes() {
            &mut rva_version
        } else if nom == EXPORT_DOSSIER.as_bytes() {
            &mut rva_dossier
        } else {
            continue;
        };
        let ordinal = u32::from(u16_le(&ordinaux, rang * 2)?);
        if ordinal >= nombre_fonctions {
            continue;
        }
        let rva = rva_fonctions.checked_add(ordinal * 4)?;
        *cible = u32_le(&image.lire(lecteur, rva, 4)?, 0);
    }
    let Some(rva_version) = rva_version else {
        return Some(Demande::Aucune);
    };
    let version = image
        .lire(lecteur, rva_version, 4)
        .and_then(|octets| u32_le(&octets, 0));
    let dossier = rva_dossier
        .and_then(|rva| image.lire_dossier(lecteur, rva))
        .unwrap_or_else(|| DOSSIER_PAR_DEFAUT.to_owned());
    Some(Demande::Paquet { version, dossier })
}

fn lire<R: Read + Seek>(lecteur: &mut R, position: u64, longueur: usize) -> Option<Vec<u8>> {
    lecteur.seek(SeekFrom::Start(position)).ok()?;
    let mut octets = vec![0; longueur];
    lecteur.read_exact(&mut octets).ok()?;
    Some(octets)
}

fn u16_le(octets: &[u8], position: usize) -> Option<u16> {
    Some(u16::from_le_bytes(octets.get(position..position + 2)?.try_into().ok()?))
}

fn u32_le(octets: &[u8], position: usize) -> Option<u32> {
    Some(u32::from_le_bytes(octets.get(position..position + 4)?.try_into().ok()?))
}

fn u64_le(octets: &[u8], position: usize) -> Option<u64> {
    Some(u64::from_le_bytes(octets.get(position..position + 8)?.try_into().ok()?))
}

#[cfg(test)]
pub(crate) mod essais {
    //! Faux exe Windows pour les tests : en-têtes PE et une section `.rdata` qui porte la table des exports.

    /// Base préférée de l'image des faux exe.
    const BASE: u64 = 0x1_4000_0000;
    /// La section commence à l'adresse relative 0x1000 et à l'octet 0x200 du fichier.
    const RVA_SECTION: u32 = 0x1000;
    const DEBUT_SECTION: usize = 0x200;
    const TAILLE_SECTION: usize = 0x400;

    /// Ce que vaut l'export `D3D12SDKPath` d'un faux exe.
    #[derive(Debug, Clone, Copy)]
    pub(crate) enum Dossier<'a> {
        /// Un pointeur vers ce texte.
        Texte(&'a str),
        /// Un pointeur hors de l'image : le dossier ne se lit pas.
        PointeurFaux,
    }

    fn poser(octets: &mut [u8], position: usize, valeur: &[u8]) {
        octets[position..position + valeur.len()].copy_from_slice(valeur);
    }

    /// Faux exe (64 bits si `pe32_plus`, sinon 32 bits) qui exporte `noms`, triés comme l'exige le format.
    /// `D3D12SDKVersion` vaut 620 ; `D3D12SDKPath` pointe selon `dossier` ; les autres exports valent 0.
    pub(crate) fn faux_exe(pe32_plus: bool, noms: &[&str], dossier: Dossier<'_>) -> Vec<u8> {
        let mut noms = noms.to_vec();
        noms.sort_unstable();
        assert!(noms.len() <= 4, "faux exe : 4 exports au plus");
        assert!(
            noms.iter().all(|nom| nom.len() < 0x20),
            "faux exe : noms de moins de 32 octets"
        );
        let mut o = vec![0u8; DEBUT_SECTION + TAILLE_SECTION];
        poser(&mut o, 0, b"MZ");
        poser(&mut o, 0x3C, &0x80u32.to_le_bytes());
        poser(&mut o, 0x80, b"PE\0\0");
        let taille_facultative: u16 = if pe32_plus { 240 } else { 224 };
        let machine: u16 = if pe32_plus { 0x8664 } else { 0x14C };
        poser(&mut o, 0x84, &machine.to_le_bytes());
        poser(&mut o, 0x86, &1u16.to_le_bytes());
        poser(&mut o, 0x94, &taille_facultative.to_le_bytes());
        poser(&mut o, 0x96, &0x22u16.to_le_bytes());
        let facultatif = 0x98;
        let repertoires = if pe32_plus {
            poser(&mut o, facultatif, &0x20Bu16.to_le_bytes());
            poser(&mut o, facultatif + 24, &BASE.to_le_bytes());
            poser(&mut o, facultatif + 108, &16u32.to_le_bytes());
            facultatif + 112
        } else {
            poser(&mut o, facultatif, &0x10Bu16.to_le_bytes());
            poser(&mut o, facultatif + 28, &(BASE as u32).to_le_bytes());
            poser(&mut o, facultatif + 92, &16u32.to_le_bytes());
            facultatif + 96
        };
        if !noms.is_empty() {
            poser(&mut o, repertoires, &RVA_SECTION.to_le_bytes());
            poser(&mut o, repertoires + 4, &0x200u32.to_le_bytes());
        }
        let section = facultatif + usize::from(taille_facultative);
        poser(&mut o, section, b".rdata\0\0");
        poser(&mut o, section + 8, &(TAILLE_SECTION as u32).to_le_bytes());
        poser(&mut o, section + 12, &RVA_SECTION.to_le_bytes());
        poser(&mut o, section + 16, &(TAILLE_SECTION as u32).to_le_bytes());
        poser(&mut o, section + 20, &(DEBUT_SECTION as u32).to_le_bytes());

        // Dans la section : répertoire (0x000), adresses (0x040), noms (0x080), ordinaux (0x0C0), textes des noms
        // (0x100), données exportées (0x200), texte du dossier (0x300).
        let s = DEBUT_SECTION;
        let rva = |decalage: u32| RVA_SECTION + decalage;
        let nombre = noms.len() as u32;
        poser(&mut o, s + 20, &nombre.to_le_bytes());
        poser(&mut o, s + 24, &nombre.to_le_bytes());
        poser(&mut o, s + 28, &rva(0x40).to_le_bytes());
        poser(&mut o, s + 32, &rva(0x80).to_le_bytes());
        poser(&mut o, s + 36, &rva(0xC0).to_le_bytes());
        for (rang, nom) in noms.iter().enumerate() {
            let r = rang as u32;
            poser(&mut o, s + 0x40 + rang * 4, &rva(0x200 + 0x10 * r).to_le_bytes());
            poser(&mut o, s + 0x80 + rang * 4, &rva(0x100 + 0x20 * r).to_le_bytes());
            poser(&mut o, s + 0xC0 + rang * 2, &(rang as u16).to_le_bytes());
            poser(&mut o, s + 0x100 + 0x20 * rang, nom.as_bytes());
            let donnee = s + 0x200 + 0x10 * rang;
            match *nom {
                super::EXPORT_VERSION => poser(&mut o, donnee, &620u32.to_le_bytes()),
                super::EXPORT_DOSSIER => {
                    let adresse = match dossier {
                        Dossier::Texte(texte) => {
                            poser(&mut o, s + 0x300, texte.as_bytes());
                            BASE + u64::from(rva(0x300))
                        }
                        Dossier::PointeurFaux => 0xDEAD,
                    };
                    if pe32_plus {
                        poser(&mut o, donnee, &adresse.to_le_bytes());
                    } else {
                        poser(&mut o, donnee, &(adresse as u32).to_le_bytes());
                    }
                }
                _ => {}
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::essais::{Dossier, faux_exe};
    use super::*;
    use std::io::Cursor;

    fn demande(octets: Vec<u8>) -> Demande {
        demande_de(&mut Cursor::new(octets))
    }

    const AGILITY: [&str; 3] = ["D3D12SDKVersion", "D3D12SDKPath", "NvOptimusEnablement"];

    #[test]
    fn exe_qui_exporte_le_runtime_du_paquet() {
        for pe32_plus in [true, false] {
            let octets = faux_exe(pe32_plus, &AGILITY, Dossier::Texte(r".\D3D12\"));
            assert_eq!(
                demande(octets),
                Demande::Paquet {
                    version: Some(620),
                    dossier: r".\D3D12\".to_owned()
                },
                "exe 64 bits : {pe32_plus}"
            );
        }
        let autre = faux_exe(true, &AGILITY[..2], Dossier::Texte("runtime/d3d12"));
        assert_eq!(
            demande(autre),
            Demande::Paquet {
                version: Some(620),
                dossier: "runtime/d3d12".to_owned()
            }
        );
    }

    #[test]
    fn exe_sans_le_runtime_du_paquet() {
        // Aucun export, ou d'autres exports seulement : le runtime de Windows.
        assert_eq!(demande(faux_exe(true, &[], Dossier::PointeurFaux)), Demande::Aucune);
        assert_eq!(
            demande(faux_exe(
                true,
                &["NvOptimusEnablement", "AutreExport"],
                Dossier::PointeurFaux
            )),
            Demande::Aucune
        );
        // Le dossier seul ne suffit pas : c'est la version qui fait la demande.
        assert_eq!(
            demande(faux_exe(true, &["D3D12SDKPath"], Dossier::Texte(r".\D3D12\"))),
            Demande::Aucune
        );
    }

    #[test]
    fn dossier_illisible_donne_le_dossier_par_defaut() {
        for dossier in [Dossier::PointeurFaux, Dossier::Texte("")] {
            assert_eq!(
                demande(faux_exe(true, &AGILITY, dossier)),
                Demande::Paquet {
                    version: Some(620),
                    dossier: DOSSIER_PAR_DEFAUT.to_owned()
                }
            );
        }
    }

    #[test]
    fn ce_qui_n_est_pas_un_exe_est_illisible() {
        let entier = faux_exe(true, &AGILITY, Dossier::Texte(r".\D3D12\"));
        let mut sans_signature = entier.clone();
        sans_signature[0x80] = b'X';
        let mut autre_format = entier.clone();
        autre_format[0x98] = 0x07;
        for octets in [
            Vec::new(),
            b"MZ faux larp.exe pour les tests".to_vec(),
            entier[..0x150].to_vec(),
            entier[..0x210].to_vec(),
            sans_signature,
            autre_format,
        ] {
            assert_eq!(demande(octets), Demande::Illisible);
        }
    }

    #[test]
    fn chemin_du_runtime_relatif_a_l_exe() {
        let exe = Path::new(r"X:\Paquets\Larp\bin\larp.exe");
        let attendu = PathBuf::from(r"X:\Paquets\Larp\bin\D3D12\D3D12Core.dll");
        for dossier in [r".\D3D12\", "./D3D12/", "D3D12", r"D3D12\"] {
            assert_eq!(chemin_du_runtime(exe, dossier), attendu, "{dossier}");
        }
        assert_eq!(
            chemin_du_runtime(exe, r".\"),
            PathBuf::from(r"X:\Paquets\Larp\bin\D3D12Core.dll")
        );
        assert_eq!(
            chemin_du_runtime(exe, r"..\runtime\"),
            PathBuf::from(r"X:\Paquets\Larp\bin\..\runtime\D3D12Core.dll")
        );
    }

    #[cfg(windows)]
    #[test]
    fn etat_lu_sur_le_disque() {
        use crate::config::essais::DossierTemporaire;
        use std::fs;

        let dossier = DossierTemporaire::nouveau("d3d12");
        let bin = dossier.chemin().join("bin");
        fs::create_dir_all(&bin).expect("bin");
        let exe = bin.join("larp.exe");
        assert_eq!(etat_runtime(&exe), EtatRuntime::Inconnu, "exe absent");

        fs::write(&exe, faux_exe(true, &AGILITY, Dossier::Texte(r".\D3D12\"))).expect("faux exe");
        let runtime = bin.join("D3D12").join(FICHIER_RUNTIME);
        assert_eq!(etat_runtime(&exe), EtatRuntime::Absent(runtime.clone()));
        // Un dossier D3D12 vide ne suffit pas.
        fs::create_dir_all(bin.join("D3D12")).expect("D3D12");
        assert_eq!(etat_runtime(&exe), EtatRuntime::Absent(runtime.clone()));
        fs::write(&runtime, b"MZ runtime").expect("faux runtime");
        assert_eq!(etat_runtime(&exe), EtatRuntime::Present(runtime));

        fs::write(&exe, faux_exe(true, &[], Dossier::PointeurFaux)).expect("faux exe sans exports");
        assert_eq!(etat_runtime(&exe), EtatRuntime::NonDemande);
        fs::write(&exe, b"MZ faux larp.exe").expect("faux exe illisible");
        assert_eq!(etat_runtime(&exe), EtatRuntime::Inconnu);
    }
}
