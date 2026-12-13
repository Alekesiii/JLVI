//! Tests de la création et de l'import de profils, dans des dossiers temporaires de `%TEMP%` seulement.

use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::textes::existe;

/// Racine inventée dans `%TEMP%`, avec son dossier `profils` et un faux exe de paquet. Retirée à la fin.
struct Essai {
    dossier: PathBuf,
    racine: PathBuf,
    profils: PathBuf,
    paquet: PathBuf,
}

impl Essai {
    fn nouveau(nom: &str) -> Self {
        static COMPTEUR: AtomicU64 = AtomicU64::new(0);
        let rang = COMPTEUR.fetch_add(1, Ordering::Relaxed);
        let dossier = std::env::temp_dir().join(format!("jlvi-profils-{}-{rang}-{nom}", std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        let racine = dossier.join("racine");
        let profils = racine.join("profils");
        let paquet = dossier.join("paquet");
        fs::create_dir_all(&profils).unwrap();
        fs::create_dir_all(paquet.join("bin")).unwrap();
        fs::write(paquet.join("bin").join("couche.exe"), "faux exe de test").unwrap();
        Self {
            dossier,
            racine,
            profils,
            paquet,
        }
    }

    fn exe(&self) -> PathBuf {
        self.paquet.join("bin").join("couche.exe")
    }

    /// Texte JSON d'un profil `nom`, dont l'empreinte déclarée est `sha` (64 ou 16 caractères).
    fn json(&self, nom: &str, sha: &str) -> String {
        let echapper = |chemin: &Path| chemin.display().to_string().replace('\\', "\\\\");
        let (debut, complet) = if sha.len() == 64 {
            (&sha[..16], format!(",\n    \"sha256\": \"{sha}\""))
        } else {
            (sha, String::new())
        };
        format!(
            r#"{{
  "format": 1,
  "nom": "{nom}",
  "libelle": "Profil importé",
  "paquet": {{
    "dossier": "{paquet}",
    "exe": "bin\\couche.exe",
    "famille": "larp",
    "sha256_debut": "{debut}"{complet}
  }},
  "jeu": "{jeu}",
  "donnees": "{{racine}}\\donnees\\{{nom}}",
  "source_des_sauvegardes": "{source}",
  "cache": "{{racine}}\\cache\\{{nom}}",
  "variables": {{ "LARP_CACHE_DIR": "{{cache}}", "LARP_DATA_DIR": "{{donnees}}" }},
  "arguments": ["run", "{{jeu}}\\game_scarlett_master.exe", "--execute", "--console", "series-s"]
}}
"#,
            paquet = echapper(&self.paquet),
            jeu = echapper(&self.dossier.join("jeu")),
            source = echapper(&self.dossier.join("vraies-sauvegardes")),
        )
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dossier);
    }
}

#[test]
fn les_exemples_du_depot_sont_tous_valides() {
    let exemples = exemples();
    assert_eq!(exemples.len(), EXEMPLES.len(), "un exemple du dépôt est invalide");
    assert!(
        exemples
            .iter()
            .any(|(identifiant, profil)| *identifiant == "g7" && profil.nom == "G7")
    );
}

#[test]
fn noms_refuses_et_noms_permis() {
    let essai = Essai::nouveau("noms");
    assert!(verifier_nom("G8-essai_2", &essai.profils).is_ok());
    for mauvais in [
        "",
        " G8",
        "G8 ",
        "-G8",
        "G 8",
        "G8é",
        "..\\G8",
        "G8.json",
        &"x".repeat(33),
    ] {
        let refus = verifier_nom(mauvais, &essai.profils).unwrap_err();
        assert!(refus.starts_with("Refus"), "{mauvais:?} : {refus}");
    }
    for reserve in ["con", "NUL", "Com1", "lpt9"] {
        let refus = verifier_nom(reserve, &essai.profils).unwrap_err();
        assert!(refus.contains("réservé"), "{reserve} : {refus}");
    }
    // Un fichier de ce nom existe déjà, même invalide, même avec une autre casse : jamais remplacé.
    fs::write(essai.profils.join("g8.json"), "{ pas un profil").unwrap();
    for nom in ["G8", "g8"] {
        let refus = verifier_nom(nom, &essai.profils).unwrap_err();
        assert!(refus.contains("existe déjà"), "{refus}");
    }
    assert_eq!(
        fs::read_to_string(essai.profils.join("g8.json")).unwrap(),
        "{ pas un profil"
    );
}

#[test]
fn creation_depuis_un_exemple_avec_sa_propre_copie() {
    let essai = Essai::nouveau("creation");
    let (_, g7) = exemples()
        .into_iter()
        .find(|(identifiant, _)| *identifiant == "g7")
        .unwrap();
    let (cree, fichier) = creer(&essai.profils, &essai.racine, &g7, "G8", "G8 pour essayer").unwrap();
    assert_eq!(fichier, essai.profils.join("g8.json"));
    let relu = profils::lire_profil(&fichier).unwrap();
    assert_eq!(relu, cree);
    assert_eq!(relu.nom, "G8");
    assert_eq!(relu.libelle, "G8 pour essayer");
    assert_eq!(relu.donnees, DONNEES_NOUVEAU_PROFIL);
    assert_eq!(relu.prefixe_journal, None);
    assert!(relu.origine.as_deref().unwrap().contains("G7"));
    // Le reste vient du modèle : paquet, empreinte, variables, arguments, cache.
    assert_eq!(relu.paquet, g7.paquet);
    assert_eq!(relu.variables, g7.variables);
    assert_eq!(relu.arguments, g7.arguments);
    assert_eq!(relu.cache, g7.cache);
    assert_eq!(
        relu.chemin_donnees(&essai.racine),
        essai.racine.join("donnees").join("G8")
    );

    // Même nom une deuxième fois : refusé, le premier fichier reste.
    let refus = creer(&essai.profils, &essai.racine, &g7, "g8", "").unwrap_err();
    assert!(refus.contains("existe déjà"), "{refus}");
    // Depuis le profil créé, libellé vide : celui du modèle.
    let (copie, _) = creer(&essai.profils, &essai.racine, &relu, "G9", "  ").unwrap();
    assert_eq!(copie.libelle, "G8 pour essayer");
    assert_eq!(
        profils::lire_dossier(&essai.profils, Some(&essai.racine))
            .unwrap()
            .profils
            .len(),
        2
    );
}

#[test]
fn examen_d_un_import_montre_l_exe_et_son_empreinte() {
    let essai = Essai::nouveau("examen");
    let sha = empreintes::empreinte_fichier(&essai.exe()).unwrap().complete();

    let examen = examiner_import(&essai.json("IMPORTE", &sha), &essai.profils).unwrap();
    assert_eq!(examen.profil.nom, "IMPORTE");
    assert_eq!(examen.exe, essai.exe());
    assert_eq!(examen.empreinte_declaree, sha);
    assert_eq!(examen.empreinte_relevee.as_deref(), Some(sha.as_str()));
    assert_eq!(examen.conforme(), Some(true));
    assert_eq!(examen.existe_deja, None);
    // L'examen n'écrit rien.
    assert_eq!(fs::read_dir(&essai.profils).unwrap().count(), 0);

    // Début d'empreinte seulement, et différent : relevée, mais pas conforme.
    let autre = examiner_import(&essai.json("IMPORTE", "0123456789abcdef"), &essai.profils).unwrap();
    assert_eq!(autre.empreinte_declaree, "0123456789abcdef");
    assert_eq!(autre.conforme(), Some(false));

    // Exe absent : rien n'est relevé, et l'examen le dit.
    fs::remove_file(essai.exe()).unwrap();
    let absent = examiner_import(&essai.json("IMPORTE", &sha), &essai.profils).unwrap();
    assert_eq!(absent.conforme(), None);
    assert!(absent.releve_impossible.unwrap().contains("couche.exe"));
}

#[test]
fn import_refuse_un_fichier_invalide_ou_un_nom_pris() {
    let essai = Essai::nouveau("refus");
    let sha = empreintes::empreinte_fichier(&essai.exe()).unwrap().complete();
    for contenu in [
        "pas du JSON".to_owned(),
        "{}".to_owned(),
        essai.json("..\\..\\ailleurs", &sha),
        essai.json("x/y", &sha),
        essai.json("IMPORTE", "zz"),
        format!("{}{}", essai.json("IMPORTE", &sha), " ".repeat(TAILLE_IMPORT_MAX)),
    ] {
        let refus = examiner_import(&contenu, &essai.profils).unwrap_err();
        assert!(!refus.is_empty() && !refus.contains("[texte manquant"), "{refus}");
        assert!(importer(&contenu, &essai.profils, &essai.racine).is_err());
    }
    assert_eq!(fs::read_dir(&essai.profils).unwrap().count(), 0);

    // Import accepté, puis refusé une deuxième fois : jamais remplacé.
    let contenu = essai.json("IMPORTE", &sha);
    let (profil, fichier) = importer(&contenu, &essai.profils, &essai.racine).unwrap();
    assert_eq!(profil.nom, "IMPORTE");
    assert_eq!(fichier, essai.profils.join("importe.json"));
    let examen = examiner_import(&contenu, &essai.profils).unwrap();
    assert!(examen.existe_deja.as_deref().unwrap().contains("existe déjà"));
    let refus = importer(&contenu, &essai.profils, &essai.racine).unwrap_err();
    assert!(refus.contains("existe déjà"), "{refus}");
    // L'exe n'a jamais été touché.
    assert_eq!(fs::read_to_string(essai.exe()).unwrap(), "faux exe de test");
}

#[test]
fn cles_presentes() {
    for cle in CLES_TEXTE {
        assert!(existe(cle), "clé absente de fr.json : {cle}");
    }
    assert!(avertissement_import().contains("exe"));
}
