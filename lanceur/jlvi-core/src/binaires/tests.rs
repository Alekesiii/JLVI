//! Tests de `binaires.rs` sur de faux paquets en dossier temporaire (revue de sécurité, points I2 et I3).

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::chemins::tests::jonction;
use crate::profils::{Famille, Paquet};
use crate::textes::existe;

/// Contenu du faux exe.
const FAUX_EXE: &[u8] = b"MZ faux larp.exe des tests de binaires.rs";

/// Dossier temporaire retiré à la fin du test ; ses jonctions sont retirées d'abord, sans suivre leur cible.
struct Banc {
    base: PathBuf,
    jonctions: Vec<PathBuf>,
}

impl Banc {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("jlvi-binaires-{nom}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let bin = base.join("paquet").join("bin");
        fs::create_dir_all(bin.join("streamline")).unwrap();
        fs::write(bin.join("larp.exe"), FAUX_EXE).unwrap();
        fs::write(bin.join("msvcp140.dll"), b"MZ msvcp").unwrap();
        fs::write(bin.join("streamline").join("sl.interposer.dll"), b"MZ interposer v1").unwrap();
        fs::write(base.join("paquet").join("README.txt"), b"pas un binaire").unwrap();
        Self {
            base,
            jonctions: Vec::new(),
        }
    }

    fn paquet(&self) -> PathBuf {
        self.base.join("paquet")
    }

    fn racine(&self) -> PathBuf {
        self.base.join("jlvi")
    }

    fn jonction(&mut self, lien: &Path, cible: &Path) {
        jonction::creer(lien, cible).expect("jonction (sans administrateur)");
        self.jonctions.push(lien.to_path_buf());
    }

    fn profil(&self) -> Profil {
        let empreinte = Empreinte::des_octets(FAUX_EXE);
        Profil {
            nom: "G7".to_owned(),
            libelle: "G7 (essai)".to_owned(),
            origine: None,
            paquet: Paquet {
                dossier: self.paquet().to_string_lossy().into_owned(),
                exe: r"bin\larp.exe".to_owned(),
                famille: Famille::Larp,
                sha256_debut: empreinte.abregee(),
                sha256: Some(empreinte.complete()),
                options_connues: None,
                dll_attendues: None,
            },
            jeu: Some(self.base.join("jeu").to_string_lossy().into_owned()),
            donnees: r"{racine}\donnees\{nom}".to_owned(),
            source_des_sauvegardes: self.base.join("vraies").to_string_lossy().into_owned(),
            dossiers_proteges: None,
            // Comme G7 : le cache est rangé dans le paquet.
            cache: r"{paquet}\cache".to_owned(),
            dossier_de_travail: None,
            prereglage: None,
            pipelines_minimum: Some(0),
            prefixe_journal: None,
            variables: Vec::new(),
            arguments: Vec::new(),
            code_tiers: None,
            notes: None,
        }
    }

    /// Enregistre le paquet, comme `jlvi-launcher.exe enregistrer-paquet`.
    fn enregistrer(&self, profil: &Profil) -> Enregistrement {
        let paquet = verrouiller(&PaquetDuProfil::du_profil(profil, &self.racine()));
        assert!(paquet.erreur().is_none(), "{:?}", paquet.erreur());
        let enregistrement =
            Enregistrement::du_paquet(&profil.nom, &paquet, "2026-12-11 21:04:05".to_owned()).expect("paquet lisible");
        enregistrement
            .enregistrer(&fichier_enregistrement(&self.racine(), &profil.nom))
            .expect("enregistrement");
        enregistrement
    }

    /// Comparaison pour jouer : paquet verrouillé, sans cache.
    fn pour_jouer(&self, profil: &Profil) -> Result<usize, ErreurBinaires> {
        verrouiller(&PaquetDuProfil::du_profil(profil, &self.racine())).comparer(profil, &self.racine())
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        for lien in self.jonctions.iter().rev() {
            let _ = fs::remove_dir(lien);
        }
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn ecarts(resultat: Result<usize, ErreurBinaires>) -> Vec<String> {
    match resultat {
        Err(ErreurBinaires::Ecarts { ecarts, .. }) => ecarts.iter().map(Ecart::libelle).collect(),
        autre => panic!("écarts attendus, obtenu : {autre:?}"),
    }
}

#[test]
fn cles_de_texte_presentes() {
    for cle in CLES_TEXTE {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
}

#[test]
fn enregistre_tous_les_exe_et_dll_sous_dossiers_compris_sauf_le_cache() {
    let banc = Banc::nouveau("enregistre");
    // Le cache du profil est rangé dans le paquet : ses fichiers ne sont pas parcourus.
    fs::create_dir_all(banc.paquet().join("cache").join("pipelines")).unwrap();
    fs::write(banc.paquet().join("cache").join("pipelines").join("outil.dll"), b"MZ").unwrap();
    let profil = banc.profil();
    let enregistrement = banc.enregistrer(&profil);
    let chemins: Vec<&str> = enregistrement.binaires.iter().map(|b| b.chemin.as_str()).collect();
    assert_eq!(
        chemins,
        [
            r"bin\larp.exe",
            r"bin\msvcp140.dll",
            r"bin\streamline\sl.interposer.dll"
        ]
    );
    assert_eq!(enregistrement.binaires[0].sha256, Empreinte::des_octets(FAUX_EXE));
    assert_eq!(enregistrement.binaires[0].taille, FAUX_EXE.len() as u64);
    assert_eq!(enregistrement.profil, "G7");
    let relu = Enregistrement::charger(&fichier_enregistrement(&banc.racine(), "G7"), "G7").expect("relu");
    assert_eq!(relu, enregistrement);
    // Écriture atomique : aucun fichier temporaire ne reste.
    let restes: Vec<_> = fs::read_dir(banc.racine().join(DOSSIER_ENREGISTREMENTS))
        .unwrap()
        .map(|entree| entree.unwrap().file_name())
        .collect();
    assert_eq!(restes, ["G7.json"]);

    assert_eq!(banc.pour_jouer(&profil).expect("conforme"), 3);
    let mut cache = CacheEmpreintes::new();
    assert_eq!(
        verifier_avec_cache(&profil, &banc.racine(), &mut cache).expect("conforme"),
        3
    );
}

#[test]
fn modifie_ajoute_ou_retire_refuse_avec_les_fichiers_nommes() {
    let banc = Banc::nouveau("ecarts");
    let profil = banc.profil();
    banc.enregistrer(&profil);
    let interposer = banc.paquet().join("bin").join("streamline").join("sl.interposer.dll");

    // Une DLL d'un sous-dossier remplacée, même taille, date remise : vue sans cache.
    let date = fs::metadata(&interposer).unwrap().modified().unwrap();
    fs::write(&interposer, b"MZ interposer v2").unwrap();
    OpenOptions::new()
        .write(true)
        .open(&interposer)
        .unwrap()
        .set_modified(date)
        .unwrap();
    assert_eq!(
        ecarts(banc.pour_jouer(&profil)),
        [r"bin\streamline\sl.interposer.dll (modifié)"]
    );

    // Une DLL ajoutée, une retirée.
    fs::write(&interposer, b"MZ interposer v1").unwrap();
    fs::create_dir_all(banc.paquet().join("plugins")).unwrap();
    fs::write(banc.paquet().join("plugins").join("extra.dll"), b"MZ extra").unwrap();
    fs::remove_file(banc.paquet().join("bin").join("msvcp140.dll")).unwrap();
    let refus = banc.pour_jouer(&profil);
    let message = refus.as_ref().map_err(ErreurBinaires::message).unwrap_err();
    assert!(
        message.starts_with("Refus\u{a0}: des exe ou des DLL du paquet de G7 ont changé"),
        "{message}"
    );
    let aide = refus.as_ref().map_err(ErreurBinaires::aide).unwrap_err().expect("aide");
    assert!(
        aide.contains("jlvi-launcher.exe enregistrer-paquet --profil G7"),
        "{aide}"
    );
    assert_eq!(
        ecarts(refus),
        [r"bin\msvcp140.dll (supprimé)", r"plugins\extra.dll (ajouté)"]
    );

    // Au-delà de dix fichiers, les autres sont comptés.
    for n in 0..12 {
        fs::write(banc.paquet().join("plugins").join(format!("p{n:02}.dll")), b"MZ").unwrap();
    }
    let message = banc.pour_jouer(&profil).unwrap_err().message();
    assert!(message.contains("autres changements\u{a0}: 4"), "{message}");
}

#[test]
fn non_enregistre_ou_illisible_refuse() {
    let banc = Banc::nouveau("absent");
    let profil = banc.profil();
    let refus = banc.pour_jouer(&profil).unwrap_err();
    assert!(matches!(refus, ErreurBinaires::NonEnregistre { .. }));
    assert_eq!(refus.cle(), "refus.paquet_non_enregistre");
    assert!(
        refus
            .message()
            .contains("jlvi-launcher.exe enregistrer-paquet --profil G7"),
        "{}",
        refus.message()
    );
    let fichier = fichier_enregistrement(&banc.racine(), "G7");
    fs::create_dir_all(fichier.parent().unwrap()).unwrap();
    for contenu in [
        "{ pas du json",
        r#"{"format": 2, "profil": "G7", "paquet": "", "date": "", "binaires": []}"#,
        r#"{"format": 1, "profil": "G7", "paquet": "", "date": "", "binaires": [], "inconnu": 1}"#,
    ] {
        fs::write(&fichier, contenu).unwrap();
        let refus = banc.pour_jouer(&profil).unwrap_err();
        assert!(
            matches!(refus, ErreurBinaires::Illisible { .. }),
            "{contenu} : {refus:?}"
        );
        assert!(
            refus.message().contains("enregistrer-paquet --profil G7"),
            "{}",
            refus.message()
        );
    }
}

#[test]
fn lien_ou_jonction_dans_le_paquet_refuse_sauf_le_cache() {
    let mut banc = Banc::nouveau("lien");
    let ailleurs = banc.base.join("ailleurs");
    fs::create_dir_all(&ailleurs).unwrap();
    fs::write(ailleurs.join("nvngx_dlss.dll"), b"MZ dlss").unwrap();
    // Le cache du profil, rangé dans le paquet par une jonction (comme le paquet G7 réel) : permis.
    let cache = banc.paquet().join("cache");
    banc.jonction(&cache, &ailleurs);
    let profil = banc.profil();
    banc.enregistrer(&profil);
    assert_eq!(banc.pour_jouer(&profil).expect("conforme"), 3);
    // Ailleurs dans le paquet : refus, à l'enregistrement comme pour jouer.
    let dlss = banc.paquet().join("bin").join("dlss");
    banc.jonction(&dlss, &ailleurs);
    let paquet = verrouiller(&PaquetDuProfil::du_profil(&profil, &banc.racine()));
    let erreur = paquet.erreur().expect("lien refusé");
    assert_eq!(erreur.cle(), "refus.lien_dans_paquet");
    assert!(erreur.message().contains("dlss"), "{}", erreur.message());
    assert!(Enregistrement::du_paquet("G7", &paquet, String::new()).is_none());
    assert!(matches!(banc.pour_jouer(&profil), Err(ErreurBinaires::Lien { .. })));
}

#[test]
fn fichier_verrouille_ni_ecrit_ni_renomme_ni_supprime() {
    let banc = Banc::nouveau("verrou");
    let exe = banc.paquet().join("bin").join("larp.exe");
    let verrouille = BinaireVerrouille::ouvrir(&exe, r"bin\larp.exe".to_owned()).expect("ouverture");
    assert_eq!(verrouille.empreinte, Empreinte::des_octets(FAUX_EXE));
    assert_eq!(verrouille.taille, FAUX_EXE.len() as u64);
    assert!(fs::write(&exe, b"MZ autre").is_err(), "écriture permise");
    assert!(OpenOptions::new().append(true).open(&exe).is_err(), "ajout permis");
    assert!(
        fs::rename(&exe, banc.paquet().join("bin").join("autre.exe")).is_err(),
        "renommage permis"
    );
    assert!(fs::remove_file(&exe).is_err(), "suppression permise");
    // La lecture, elle, reste permise (surveillance, CreateProcess).
    assert_eq!(fs::read(&exe).unwrap(), FAUX_EXE);
    drop(verrouille);
    fs::write(&exe, b"MZ autre").expect("écriture après fermeture");
}

#[test]
fn l_exe_verrouille_garde_son_chemin_final_meme_si_la_jonction_change() {
    let mut banc = Banc::nouveau("final");
    let lien = banc.base.join("lien-paquet");
    banc.jonction(&lien, &banc.paquet());
    let mut profil = banc.profil();
    profil.paquet.dossier = lien.to_string_lossy().into_owned();
    let paquet = verrouiller(&PaquetDuProfil::du_profil(&profil, &banc.racine()));
    let exe_final = chemins::chemin_final(&banc.paquet().join("bin").join("larp.exe")).unwrap();
    let exe = paquet.exe().expect("exe verrouillé");
    assert_eq!(exe.chemin_final, exe_final);
    assert_eq!(
        paquet.racine().expect("racine"),
        &chemins::chemin_final(&banc.paquet()).unwrap()
    );
    // La jonction mène maintenant ailleurs : la poignée tient toujours le fichier vérifié.
    let autre = banc.base.join("autre-paquet");
    fs::create_dir_all(autre.join("bin")).unwrap();
    fs::write(autre.join("bin").join("larp.exe"), b"MZ autre exe").unwrap();
    fs::remove_dir(&lien).unwrap();
    jonction::creer(&lien, &autre).unwrap();
    assert_eq!(chemins::chemin_final_du_fichier(exe.fichier()).unwrap(), exe_final);
    assert_eq!(paquet.empreinte_exe(&profil).unwrap(), Empreinte::des_octets(FAUX_EXE));
}

#[test]
fn empreinte_de_l_exe_verrouille_comparee_au_profil() {
    let banc = Banc::nouveau("exe");
    let mut profil = banc.profil();
    let decrit = PaquetDuProfil::du_profil(&profil, &banc.racine());
    let paquet = || verrouiller(&decrit);
    assert_eq!(
        paquet().empreinte_exe(&profil).unwrap(),
        Empreinte::des_octets(FAUX_EXE)
    );
    // Début seul : accepté ici (la commande jouer exige l'empreinte complète, revue de sécurité M3).
    profil.paquet.sha256 = None;
    assert!(paquet().empreinte_exe(&profil).is_ok());
    // Autre empreinte : refus.
    profil.paquet.sha256 = Some("ab".repeat(32));
    profil.paquet.sha256_debut = "ab".repeat(8);
    assert!(matches!(
        paquet().empreinte_exe(&profil),
        Err(ErreurEmpreinte::Differente { .. })
    ));
    // Exe absent : refus, et il compte comme retiré pour l'enregistrement.
    let profil = banc.profil();
    banc.enregistrer(&profil);
    fs::remove_file(banc.paquet().join("bin").join("larp.exe")).unwrap();
    let verrouille = verrouiller(&PaquetDuProfil::du_profil(&profil, &banc.racine()));
    assert!(matches!(
        verrouille.empreinte_exe(&profil),
        Err(ErreurEmpreinte::ExeAbsent { .. })
    ));
    assert_eq!(
        ecarts(verrouille.comparer(&profil, &banc.racine())),
        [r"bin\larp.exe (supprimé)"]
    );
}

#[test]
fn le_cache_d_affichage_est_rempli_par_le_paquet_verrouille() {
    let banc = Banc::nouveau("cache");
    let profil = banc.profil();
    banc.enregistrer(&profil);
    let decrit = PaquetDuProfil::du_profil(&profil, &banc.racine());
    let paquet = verrouiller(&decrit);
    let mut cache = CacheEmpreintes::new();
    paquet.noter_dans(&mut cache, &decrit);
    assert!(!cache.is_empty());
    let exe = banc.paquet().join("bin").join("larp.exe");
    assert_eq!(cache.empreinte(&exe).unwrap(), Empreinte::des_octets(FAUX_EXE));
    assert_eq!(
        verifier_avec_cache(&profil, &banc.racine(), &mut cache).expect("conforme"),
        3
    );
}
