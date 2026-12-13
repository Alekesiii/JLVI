//! Tests de `chemins.rs` (tâche T11, test d'acceptation de la règle S1).
//!
//! Tout se passe dans des dossiers temporaires de `%TEMP%` : aucun test ne touche aux vraies sauvegardes, à un vrai
//! paquet, au jeu ni au réseau. Les jonctions sont créées par `DeviceIoControl`, sans administrateur ni commande.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

/// Clés de `fr.json` utilisées par le module.
const CLES: &[&str] = &[
    "refus.vraies_sauvegardes",
    "refus.dans_dossier_protege",
    "refus.contient_dossier_protege",
    "refus.dans_dossier_jeu",
    "refus.contient_dossier_jeu",
    "refus.dans_dossier_paquet",
    "refus.contient_dossier_paquet",
    "refus.dossier_partage",
    "refus.contient_dossier_partage",
    "refus.dossier_vide",
    "refus.dossier_absent",
    "refus.chemin_reseau",
    "refus.chemin_interdit",
    "refus.chemin_final_illisible",
    "raison.chemin_incomplet",
    "aide.vraies_sauvegardes",
    "aide.dossier_protege",
];

/// Dossier temporaire supprimé à la fin du test ; ses jonctions sont retirées d'abord, sans suivre leur cible.
struct Temporaire {
    racine: PathBuf,
    jonctions: Vec<PathBuf>,
}

impl Temporaire {
    fn nouveau(nom: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let racine = std::env::temp_dir().join(format!("jlvi-core-chemins-{nom}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&racine).unwrap();
        Self {
            racine,
            jonctions: Vec::new(),
        }
    }

    /// Crée le dossier `relatif` (et ses parents) sous la racine.
    fn dossier(&self, relatif: &str) -> PathBuf {
        let chemin = self.racine.join(relatif);
        fs::create_dir_all(&chemin).unwrap();
        chemin
    }

    /// Crée la jonction `relatif` sous la racine, vers `cible`.
    fn jonction(&mut self, relatif: &str, cible: &Path) -> PathBuf {
        let lien = self.racine.join(relatif);
        jonction::creer(&lien, cible).expect("création de la jonction (sans administrateur)");
        self.jonctions.push(lien.clone());
        lien
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        for lien in self.jonctions.iter().rev() {
            let _ = fs::remove_dir(lien);
        }
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn final_de(chemin: &Path) -> CheminFinal {
    chemin_final(chemin).unwrap_or_else(|e| panic!("chemin final de {} : {e}", chemin.display()))
}

fn texte_de(chemin: &Path) -> &str {
    chemin.to_str().expect("chemin de test en Unicode")
}

fn refus_de(resultat: Result<CheminFinal, Refus>) -> Refus {
    match resultat {
        Ok(final_) => panic!("un refus est attendu, chemin accepté : {final_}"),
        Err(refus) => refus,
    }
}

fn sauvegardes(chemin: &Path) -> ListeProtegee {
    let mut liste = ListeProtegee::nouvelle();
    liste.ajouter(GenreProtege::Sauvegardes, chemin);
    liste
}

/// Le refus a la clé attendue et un message français complet, qui cite chacun des morceaux : une fois les morceaux
/// retirés (un chemin peut contenir une accolade), il ne reste aucun paramètre non remplacé.
fn verifier_refus(refus: &Refus, cle: &str, morceaux: &[&str]) {
    assert_eq!(refus.cle, cle, "{}", refus.message);
    assert!(refus.message.starts_with("Refus"), "{}", refus.message);
    assert!(!refus.message.contains("texte manquant"), "{}", refus.message);
    let mut reste = refus.message.clone();
    for morceau in morceaux {
        assert!(
            refus.message.contains(morceau),
            "« {morceau} » absent de : {}",
            refus.message
        );
        reste = reste.replace(morceau, "");
    }
    assert!(!reste.contains('{'), "paramètre non remplacé : {}", refus.message);
}

#[test]
fn cles_de_textes_presentes() {
    for cle in CLES {
        assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
    }
}

#[test]
fn prefixes_retires() {
    assert_eq!(
        CheminFinal::depuis_texte(r"\\?\C:\Jeux\Données\").texte(),
        r"C:\Jeux\Données"
    );
    assert_eq!(
        CheminFinal::depuis_texte(r"\\?\UNC\serveur\partage\x").texte(),
        r"\\serveur\partage\x"
    );
    assert_eq!(CheminFinal::depuis_texte(r"\\?\C:\").texte(), r"C:\");
    assert_eq!(CheminFinal::depuis_texte(r"D:\JLVI\\").texte(), r"D:\JLVI");
    assert_eq!(CheminFinal::depuis_texte(r"D:\JLVI").chemin(), Path::new(r"D:\JLVI"));
    assert!(CheminFinal::depuis_texte(r"\\?\UNC\serveur\partage").est_reseau());
    assert!(!CheminFinal::depuis_texte(r"\\?\D:\JLVI").est_reseau());
}

#[test]
fn comparaisons_sans_casse_composant_par_composant() {
    let f = CheminFinal::depuis_texte;
    let donnees = f(r"D:\JLVI\paquets\v1.2.3\Larp\Données");
    assert_eq!(
        donnees.rapport(&f(r"d:\jlvi\PAQUETS\V1.2.3\larp\DONNÉES")),
        Some(Rapport::Egal)
    );
    assert_eq!(
        f(r"D:\JLVI\paquets\v1.2.3\Larp\Données\7952987A").rapport(&donnees),
        Some(Rapport::Dedans)
    );
    assert_eq!(f(r"d:\jlvi\paquets").rapport(&donnees), Some(Rapport::Contient));
    assert_eq!(f(r"\\?\D:\").rapport(&donnees), Some(Rapport::Contient));
    assert_eq!(f(r"D:\JLVI\paquets\v1.2.3\Larp\Données2").rapport(&donnees), None);
    assert_eq!(f(r"D:\JLVI\paquets\v1.2.3\Larp\Donnée").rapport(&donnees), None);
    assert_eq!(f(r"E:\JLVI\paquets\v1.2.3\Larp\Données").rapport(&donnees), None);
    assert_eq!(
        f(r"\\serveur\partage\x").rapport(&f(r"\\SERVEUR\Partage")),
        Some(Rapport::Dedans)
    );
    assert!(donnees.egal(&f(r"\\?\D:\JLVI\PAQUETS\v1.2.3\Larp\données\")));
    assert_eq!(donnees, f(r"d:\jlvi\paquets\V1.2.3\LARP\DONNÉES"));
    assert!(f(r"D:\a\b").est_dans(&f(r"D:\A")));
    assert!(f(r"D:\A").contient(&f(r"d:\a\b")));
    assert!(!f(r"D:\A").est_dans(&f(r"d:\a")));
    assert_eq!(majuscule('é'), 'É');
    assert_eq!(majuscule('ß'), 'ß');
}

#[test]
fn chemin_final_sans_prefixe_comme_canonicalize() {
    let temp = Temporaire::nouveau("final");
    let dossier = temp.dossier("Données");
    let final_ = final_de(&dossier);
    assert!(!final_.texte().starts_with(r"\\?\"), "{final_}");
    assert!(!final_.texte().ends_with('\\'), "{final_}");
    let canonique = fs::canonicalize(&dossier).unwrap();
    let canonique = texte_de(&canonique);
    assert_eq!(final_.texte(), canonique.strip_prefix(r"\\?\").unwrap_or(canonique));
    // Donné en majuscules, avec des / et un détour par .., il a le même chemin final, avec la casse du disque.
    let detour = PathBuf::from(texte_de(&dossier).to_uppercase().replace('\\', "/")).join("../DONNÉES");
    assert_eq!(final_de(&detour).texte(), final_.texte());
    // Absent : erreur « introuvable » ; au mieux : chemin final du parent, suivi du reste.
    let absent = dossier.join(r"jamais\cree");
    assert_eq!(chemin_final(&absent).unwrap_err().kind(), io::ErrorKind::NotFound);
    assert_eq!(
        chemin_final_au_mieux(&absent).unwrap().texte(),
        format!(r"{final_}\jamais\cree")
    );
}

#[test]
fn chemin_final_suit_les_jonctions() {
    let mut temp = Temporaire::nouveau("suit");
    let cible = temp.dossier(r"cible\Sous-Dossier");
    let lien = temp.jonction("lien", &temp.racine.join("cible"));
    let lien_de_lien = temp.jonction("lien-de-lien", &lien);
    assert_eq!(final_de(&lien.join("Sous-Dossier")).texte(), final_de(&cible).texte());
    assert_eq!(
        final_de(&lien_de_lien.join("sous-dossier")).texte(),
        final_de(&cible).texte()
    );
    assert_eq!(
        chemin_final_au_mieux(&lien.join(r"Sous-Dossier\nouveau"))
            .unwrap()
            .texte(),
        format!(r"{}\nouveau", final_de(&cible))
    );
}

#[test]
fn jonction_vers_les_vraies_sauvegardes_refusee() {
    let mut temp = Temporaire::nouveau("jonction");
    let parent = temp.dossier("jeu-de-sauvegardes");
    let vraies = temp.dossier(r"jeu-de-sauvegardes\vraies");
    let sous = temp.dossier(r"jeu-de-sauvegardes\vraies\7952987A");
    let ailleurs = temp.dossier("ailleurs");
    let liste = sauvegardes(&vraies);

    let lien = temp.jonction("donnees-g7", &vraies);
    let refus = refus_de(liste.verifier_dossier("G7", &lien));
    verifier_refus(
        &refus,
        "refus.vraies_sauvegardes",
        &[texte_de(&lien), final_de(&vraies).texte()],
    );
    assert_eq!(refus.aide, Some("aide.vraies_sauvegardes"));
    assert!(refus.texte_aide().unwrap().contains("jonction"));
    assert_eq!(refus.to_string(), refus.message);

    // Jonction de jonction, jonction vers un enfant, jonction vers le parent.
    let lien_de_lien = temp.jonction("lien-de-lien", &lien);
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &lien_de_lien)),
        "refus.vraies_sauvegardes",
        &[],
    );
    let vers_enfant = temp.jonction("vers-enfant", &sous);
    let refus = refus_de(liste.verifier_dossier("G7", &vers_enfant));
    verifier_refus(
        &refus,
        "refus.dans_dossier_protege",
        &[final_de(&sous).texte(), texte_de(&vraies)],
    );
    assert_eq!(refus.aide, Some("aide.dossier_protege"));
    let vers_parent = temp.jonction("vers-parent", &parent);
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &vers_parent)),
        "refus.contient_dossier_protege",
        &[final_de(&parent).texte(), texte_de(&vraies)],
    );

    // Une destination qui n'existe pas encore, derrière la jonction : refusée aussi.
    verifier_refus(
        &refus_de(liste.verifier_destination("G7", &lien.join("nouveau"))),
        "refus.dans_dossier_protege",
        &[],
    );

    // Une jonction vers un autre dossier passe, et la vérification rend le chemin final de sa cible.
    let vers_ailleurs = temp.jonction("vers-ailleurs", &ailleurs);
    assert_eq!(
        liste.verifier_dossier("G7", &vers_ailleurs).unwrap(),
        final_de(&ailleurs)
    );
}

#[test]
fn jonction_sans_cible_refusee() {
    let mut temp = Temporaire::nouveau("sans-cible");
    let cible = temp.dossier("cible");
    let lien = temp.jonction("lien", &cible);
    fs::remove_dir(&cible).unwrap();
    let liste = ListeProtegee::nouvelle();
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &lien)),
        "refus.chemin_final_illisible",
        &[texte_de(&lien)],
    );
    verifier_refus(
        &refus_de(liste.verifier_destination("G7", &lien.join(r"nouveau\G7"))),
        "refus.chemin_final_illisible",
        &[],
    );
}

#[test]
fn casse_differente_refusee() {
    let temp = Temporaire::nouveau("casse");
    let vraies = temp.dossier("Vraies-Sauvegardes");
    let final_vraies = final_de(&vraies);

    let majuscules = PathBuf::from(texte_de(&vraies).to_uppercase());
    verifier_refus(
        &refus_de(sauvegardes(&vraies).verifier_dossier("G7", &majuscules)),
        "refus.vraies_sauvegardes",
        &[final_vraies.texte()],
    );
    let liste_minuscules = sauvegardes(&PathBuf::from(texte_de(&vraies).to_lowercase()));
    verifier_refus(
        &refus_de(liste_minuscules.verifier_dossier("G7", &vraies)),
        "refus.vraies_sauvegardes",
        &[],
    );

    // Dossier protégé qui n'existe pas encore : la partie absente se compare aussi sans casse.
    let liste_absente = sauvegardes(&temp.racine.join(r"Absent\Sauvegardes"));
    verifier_refus(
        &refus_de(liste_absente.verifier_destination("G7", &temp.racine.join(r"ABSENT\sauvegardes\7952987A"))),
        "refus.dans_dossier_protege",
        &[],
    );
    verifier_refus(
        &refus_de(liste_absente.verifier_destination("G7", &temp.racine.join("absent"))),
        "refus.contient_dossier_protege",
        &[],
    );
}

#[test]
fn parent_et_enfant_refuses_voisins_acceptes() {
    let temp = Temporaire::nouveau("parent-enfant");
    let vraies = temp.dossier(r"Larp\data");
    let enfant = temp.dossier(r"Larp\data\7952987A\saves");
    let parent = temp.racine.join("Larp");
    let liste = sauvegardes(&vraies);

    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &enfant)),
        "refus.dans_dossier_protege",
        &[final_de(&enfant).texte(), texte_de(&vraies)],
    );
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &parent)),
        "refus.contient_dossier_protege",
        &[final_de(&parent).texte(), texte_de(&vraies)],
    );
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &temp.racine)),
        "refus.contient_dossier_protege",
        &[],
    );
    verifier_refus(
        &refus_de(liste.verifier_destination("G7", &enfant.join("nouveau"))),
        "refus.dans_dossier_protege",
        &[],
    );

    // Voisins : ni dedans ni contenant, même avec un nom qui commence pareil.
    let voisin = temp.dossier(r"Larp\data2");
    assert_eq!(
        liste.verifier_dossier("G7", &voisin).unwrap().texte(),
        final_de(&voisin).texte()
    );
    assert!(
        liste
            .verifier_destination("G7", &temp.racine.join(r"Larp\data-copie\G7"))
            .is_ok()
    );
}

#[test]
fn chemin_inexistant_refuse() {
    let temp = Temporaire::nouveau("inexistant");
    let vraies = temp.dossier("vraies");
    let liste = sauvegardes(&vraies);
    let absent = temp.racine.join(r"jamais-cree\G7");

    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &absent)),
        "refus.dossier_absent",
        &[texte_de(&absent)],
    );
    // Absent, mais dans les vraies sauvegardes : le refus dit pourquoi.
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &vraies.join("nouveau"))),
        "refus.dans_dossier_protege",
        &[],
    );
    // Une destination peut ne pas exister encore : son chemin final passe par le plus proche parent qui existe.
    assert_eq!(
        liste.verifier_destination("G7", &absent).unwrap().texte(),
        format!(r"{}\jamais-cree\G7", final_de(&temp.racine))
    );
    // Un fichier n'est pas un dossier de données.
    let fichier = temp.racine.join("fichier.txt");
    fs::write(&fichier, "x").unwrap();
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &fichier)),
        "refus.dossier_absent",
        &[],
    );
}

#[test]
fn chemin_unc_refuse_sans_rien_ouvrir() {
    // Un dossier protégé sur le réseau n'est comparé que par son texte : il n'est jamais ouvert.
    let liste = sauvegardes(Path::new(r"\\nas-inexistant\sauvegardes\data"));
    for chemin in [
        r"\\serveur-inexistant\partage\donnees",
        "//serveur-inexistant/partage/donnees",
        r"\\?\UNC\serveur-inexistant\partage\donnees",
        r"\\serveur-inexistant\partage",
    ] {
        let donne = Path::new(chemin);
        verifier_refus(
            &refus_de(liste.verifier_dossier("G7", donne)),
            "refus.chemin_reseau",
            &[chemin],
        );
        verifier_refus(
            &refus_de(liste.verifier_destination("G7", donne)),
            "refus.chemin_reseau",
            &[chemin],
        );
        assert_eq!(
            chemin_final(donne).unwrap_err().raw_os_error(),
            Some(ERREUR_NON_PRISE_EN_CHARGE)
        );
        assert!(chemin_final_au_mieux(donne).unwrap().est_reseau());
    }
    assert_eq!(
        chemin_final_au_mieux(Path::new("//serveur-inexistant/partage/donnees/"))
            .unwrap()
            .texte(),
        r"\\serveur-inexistant\partage\donnees"
    );
    let temp = Temporaire::nouveau("unc");
    let donnees = temp.dossier("donnees");
    assert_eq!(liste.verifier_dossier("G7", &donnees).unwrap(), final_de(&donnees));
}

#[test]
fn chemin_vide_ou_incomplet_refuse() {
    let liste = ListeProtegee::nouvelle();
    for vide in ["", "   "] {
        verifier_refus(
            &refus_de(liste.verifier_dossier("G7 keep", Path::new(vide))),
            "refus.dossier_vide",
            &["G7 keep"],
        );
    }
    for incomplet in [
        r"donnees\G7",
        "C:donnees",
        r"\donnees",
        r".\donnees",
        r"\\.\C:\donnees",
        r"\\?\Volume{00000000-0000-0000-0000-000000000000}\donnees",
        r"\\?\C:\a\..\b",
    ] {
        verifier_refus(
            &refus_de(liste.verifier_destination("G7", Path::new(incomplet))),
            "refus.chemin_interdit",
            &[incomplet, r"D:\JLVI\donnees"],
        );
    }
    assert_eq!(
        chemin_final(Path::new(r"\\.\C:\donnees")).unwrap_err().raw_os_error(),
        Some(ERREUR_NOM_INVALIDE)
    );
}

#[test]
fn dossiers_du_jeu_du_paquet_et_des_autres_lanceurs_refuses() {
    let temp = Temporaire::nouveau("jeu-paquet");
    let jeu = temp.dossier(r"jeux\faux-jeu");
    let paquet = temp.dossier(r"paquets\Larp");
    let local = temp.dossier(r"profil\local");
    let itinerant = temp.dossier(r"profil\itinerant");
    let mut liste = ListeProtegee::nouvelle();
    liste
        .ajouter(GenreProtege::Jeu, &jeu)
        .ajouter(GenreProtege::Paquet, &paquet);
    // Les dossiers des autres lanceurs, lus dans un faux environnement ; celui du disque F n'est pas ouvert ici.
    for dossier in autres_lanceurs_depuis(Some(local.clone().into()), Some(itinerant.clone().into())) {
        if dossier.starts_with(&temp.racine) {
            liste.ajouter(GenreProtege::AutreLanceur, dossier);
        }
    }
    assert_eq!(liste.dossiers().len(), 5);

    let (jeu_texte, paquet_texte) = (texte_de(&jeu), texte_de(&paquet));
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &jeu)),
        "refus.dans_dossier_jeu",
        &[jeu_texte],
    );
    verifier_refus(
        &refus_de(liste.verifier_destination("G7", &jeu.join("donnees"))),
        "refus.dans_dossier_jeu",
        &[jeu_texte],
    );
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &temp.racine.join("jeux"))),
        "refus.contient_dossier_jeu",
        &[jeu_texte],
    );
    verifier_refus(
        &refus_de(liste.verifier_destination("G7", &paquet.join("cache"))),
        "refus.dans_dossier_paquet",
        &[paquet_texte],
    );
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &temp.racine.join("paquets"))),
        "refus.contient_dossier_paquet",
        &[paquet_texte],
    );
    verifier_refus(
        &refus_de(liste.verifier_destination("G7", &local.join(r"larp\data"))),
        "refus.dossier_partage",
        &[],
    );
    verifier_refus(
        &refus_de(liste.verifier_destination("G7", &itinerant.join(DOSSIER_VODKA))),
        "refus.dossier_partage",
        &[],
    );
    verifier_refus(
        &refus_de(liste.verifier_dossier("G7", &local)),
        "refus.contient_dossier_partage",
        &[],
    );
    // La racine de JLVI à côté des dossiers des autres lanceurs : acceptée.
    assert!(
        liste
            .verifier_destination("G7", &local.join(r"JLVI\donnees\G7"))
            .is_ok()
    );
}

#[test]
fn autres_lanceurs_lus_dans_l_environnement() {
    let dossiers = autres_lanceurs_depuis(Some(r"C:\faux\local".into()), Some(r"C:\faux\itinerant".into()));
    assert_eq!(
        dossiers,
        vec![
            PathBuf::from(r"C:\faux\local").join("larp"),
            PathBuf::from(r"C:\faux\local").join("victory"),
            PathBuf::from(r"C:\faux\itinerant").join(DOSSIER_VODKA),
            PathBuf::from(DOSSIER_USERDATA),
        ]
    );
    assert_eq!(
        autres_lanceurs_depuis(None, Some("".into())),
        vec![PathBuf::from(DOSSIER_USERDATA)]
    );
    // Avec le vrai environnement : seulement lu, rien n'est ouvert.
    let liste = ListeProtegee::avec_autres_lanceurs();
    assert!(liste.dossiers().iter().all(|d| d.genre == GenreProtege::AutreLanceur));
    assert!(liste.dossiers().iter().any(|d| d.chemin == Path::new(DOSSIER_USERDATA)));
    // Un chemin vide ne protège rien.
    let mut vide = ListeProtegee::nouvelle();
    vide.ajouter(GenreProtege::Sauvegardes, "");
    assert!(vide.dossiers().is_empty());
}

/// Revue M11 : le dossier `UserData` d'un autre lanceur est protégé à la racine de chaque disque, sans lettre de
/// disque propre à un PC ; le refus cite le vrai dossier, jamais un jeton. Rien n'est créé.
#[test]
fn userdata_protege_a_la_racine_de_chaque_disque() {
    let liste = ListeProtegee::avec_autres_lanceurs();
    // Seul UserData, pour que le refus de la racine du disque le cite (et non larp ou victory sous %LOCALAPPDATA%).
    let mut seul_userdata = ListeProtegee::nouvelle();
    for dossier in autres_lanceurs_depuis(None, None) {
        seul_userdata.ajouter(GenreProtege::AutreLanceur, dossier);
    }
    let temp = std::env::temp_dir();
    let disque = &texte_de(&temp)[..2];
    let protege = format!(r"{disque}\UserData");
    for (chemin, cle) in [
        (protege.clone(), "refus.dossier_partage"),
        (format!(r"{disque}\UserData\JLVI\donnees\G7"), "refus.dossier_partage"),
        (format!(r"{disque}\userdata\x"), "refus.dossier_partage"),
        (format!(r"{disque}\"), "refus.contient_dossier_partage"),
    ] {
        let refus = refus_de(seul_userdata.verifier_destination("G7", Path::new(&chemin)));
        assert_eq!(refus.cle, cle, "{chemin} : {}", refus.message);
        assert!(
            liste.verifier_destination("G7", Path::new(&chemin)).is_err(),
            "{chemin}"
        );
        assert!(refus.message.contains(&protege), "{}", refus.message);
        assert!(!refus.message.contains('{'), "{}", refus.message);
    }
    // Un dossier qui n'est pas à la racine du disque reste permis.
    assert!(
        liste
            .verifier_destination("G7", &temp.join(r"jlvi-essai-userdata\UserData"))
            .is_ok()
    );
    assert!(
        liste
            .dossiers()
            .iter()
            .all(|d| !texte_de(&d.chemin).starts_with(r"F:\")),
        "aucune lettre de disque figée"
    );
}

#[test]
fn chemin_long_au_dela_de_max_path() {
    let temp = Temporaire::nouveau("long");
    let mut long = temp.racine.clone();
    for i in 0..8 {
        long.push(format!("dossier-assez-long-pour-depasser-max-path-{i:02}"));
    }
    fs::create_dir_all(&long).unwrap();
    assert!(long.as_os_str().len() > 300);
    let final_ = final_de(&long);
    assert!(
        final_
            .texte()
            .ends_with(r"\dossier-assez-long-pour-depasser-max-path-07"),
        "{final_}"
    );
    verifier_refus(
        &refus_de(sauvegardes(&long).verifier_dossier("G7", &long)),
        "refus.vraies_sauvegardes",
        &[],
    );
}

/// Création d'une jonction (point de montage) sans administrateur, par `FSCTL_SET_REPARSE_POINT`.
/// Reprise de `jlvi-faux-larp\tests\rejeu.rs` (tâche T10).
pub(crate) mod jonction {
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

/// Revue M1 : la racine de JLVI et les sous-dossiers où le lanceur écrit, vérifiés avant toute écriture. La racine
/// peut contenir un paquet, pas être dedans ; un sous-dossier n'est jamais un lien ni une jonction. Rien n'est créé.
#[test]
fn racine_et_sous_dossiers_ecrits_verifies() {
    let mut temp = Temporaire::nouveau("racine");
    let jeu = temp.dossier("jeu");
    let paquet = temp.dossier(r"JLVI\paquets\larp");
    let sources = temp.dossier("vraies-sauvegardes");
    let mut liste = ListeProtegee::nouvelle();
    liste
        .ajouter(GenreProtege::Jeu, &jeu)
        .ajouter(GenreProtege::Paquet, &paquet)
        .ajouter(GenreProtege::Sauvegardes, &sources);
    let sous = ["journaux", "copies-de-securite", "surveillance"];

    // Racine qui contient le paquet : permise, le lanceur n'écrit que dans ses sous-dossiers.
    let racine = temp.racine.join("JLVI");
    assert_eq!(
        liste
            .verifier_racine("G7", &racine, &sous)
            .map(|f| f.texte().to_owned()),
        Ok(final_de(&racine).texte().to_owned())
    );
    // Racine dans le jeu, égale au paquet, dans les vraies sauvegardes : refusée, avec l'aide.
    for (racine, raison) in [
        (jeu.join("JLVI"), "il est dans le dossier du jeu"),
        (paquet.clone(), "il est dans le dossier d'un paquet"),
        (sources.join("JLVI"), "c'est un dossier protégé"),
    ] {
        let refus = refus_de(liste.verifier_racine("G7", &racine, &sous));
        verifier_refus(&refus, "refus.racine", &[texte_de(&racine), raison]);
        assert_eq!(refus.aide, Some("aide.racine"));
        assert!(!racine.join("journaux").exists(), "rien n'est créé");
    }
    // Racine qui est une jonction vers le jeu : refusée d'après son chemin final.
    let lien = temp.jonction("racine-jonction", &jeu);
    assert_eq!(refus_de(liste.verifier_racine("G7", &lien, &sous)).cle, "refus.racine");

    // Chaque sous-dossier remplacé par une jonction est refusé, même vers un dossier quelconque.
    let racine = temp.dossier("racine-correcte");
    let ailleurs = temp.dossier("ailleurs");
    for nom in sous {
        let lien = temp.jonction(&format!(r"racine-correcte\{nom}"), &ailleurs);
        let refus = refus_de(liste.verifier_racine("G7", &racine, &sous));
        verifier_refus(&refus, "refus.lien_sous_racine", &[texte_de(&lien)]);
        fs::remove_dir(&lien).expect("retrait de la jonction seule");
        temp.jonctions.retain(|connu| connu != &lien);
    }
    // De vrais sous-dossiers sont permis ; un sous-dossier qui contient le paquet ne l'est pas.
    for nom in sous {
        fs::create_dir_all(racine.join(nom)).unwrap();
    }
    assert!(liste.verifier_racine("G7", &racine, &sous).is_ok());
    let mut avec_paquet_dedans = ListeProtegee::nouvelle();
    avec_paquet_dedans.ajouter(GenreProtege::Paquet, racine.join(r"surveillance\paquet"));
    let refus = refus_de(avec_paquet_dedans.verifier_racine("G7", &racine, &sous));
    assert_eq!(refus.cle, "refus.contient_dossier_paquet");
    assert!(fs::read_dir(&ailleurs).unwrap().next().is_none(), "rien n'a été écrit");
}
