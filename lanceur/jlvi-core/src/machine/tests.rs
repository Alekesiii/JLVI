//! Tests du relevé de la machine : analyses pures sur des cartes, des processeurs et des réponses de Windows
//! inventés, affichage, et forme du relevé réel (il tourne sur tout PC, celui de la CI compris).

use super::*;
use crate::textes;

fn carte(nom: &str, pci: u32, mo: u64) -> Carte {
    Carte::nouvelle(nom, pci, mo, Some("1.2.3.4"), false)
}

#[test]
fn gamme_et_carte_integree_d_apres_le_nom_et_la_memoire() {
    let cas: [(&str, u32, u64, Gamme, bool); 22] = [
        (
            "NVIDIA GeForce RTX 4070 Laptop GPU",
            PCI_NVIDIA,
            8188,
            Gamme::Rtx40,
            false,
        ),
        (
            "NVIDIA GeForce RTX 3050 Laptop GPU",
            PCI_NVIDIA,
            4096,
            Gamme::Rtx30,
            false,
        ),
        ("NVIDIA GeForce RTX 2070 SUPER", PCI_NVIDIA, 8192, Gamme::Rtx20, false),
        ("NVIDIA GeForce RTX 5090", PCI_NVIDIA, 32607, Gamme::Rtx50, false),
        ("NVIDIA GeForce RTX4090", PCI_NVIDIA, 24564, Gamme::Rtx40, false),
        (
            "NVIDIA RTX 2000 Ada Generation Laptop GPU",
            PCI_NVIDIA,
            8188,
            Gamme::Rtx40,
            false,
        ),
        ("NVIDIA RTX A4000", PCI_NVIDIA, 16376, Gamme::Rtx30, false),
        ("NVIDIA TITAN RTX", PCI_NVIDIA, 24576, Gamme::Rtx20, false),
        ("NVIDIA GeForce GTX 1660 SUPER", PCI_NVIDIA, 6144, Gamme::Gtx, false),
        ("NVIDIA GeForce MX450", PCI_NVIDIA, 2048, Gamme::NvidiaAutre, false),
        ("AMD Radeon RX 7900 GRE", PCI_AMD, 16368, Gamme::Rx7000, false),
        ("AMD Radeon RX 9070 XT", PCI_AMD, 16304, Gamme::Rx9000, false),
        ("AMD Radeon RX 6600", PCI_AMD, 8176, Gamme::Rx6000, false),
        ("AMD Radeon RX 5700 XT", PCI_AMD, 8176, Gamme::Rx5000, false),
        ("Radeon RX 580 Series", PCI_AMD, 8192, Gamme::RadeonAncienne, false),
        ("AMD Radeon Pro W7800", PCI_AMD, 32752, Gamme::Rx7000, false),
        ("AMD Radeon(TM) Graphics", PCI_AMD, 512, Gamme::RadeonIntegree, true),
        ("AMD Radeon 780M Graphics", PCI_AMD, 4096, Gamme::RadeonIntegree, true),
        ("Intel(R) Arc(TM) B580 Graphics", PCI_INTEL, 12096, Gamme::ArcB, false),
        ("Intel(R) Arc(TM) A770 Graphics", PCI_INTEL, 16032, Gamme::ArcA, false),
        ("Intel(R) Arc(TM) Graphics", PCI_INTEL, 128, Gamme::IntelIntegree, true),
        (
            "Intel(R) Iris(R) Xe Graphics",
            PCI_INTEL,
            128,
            Gamme::IntelIntegree,
            true,
        ),
    ];
    for (nom, pci, mo, gamme_attendue, integree) in cas {
        let c = carte(nom, pci, mo);
        assert_eq!((c.gamme, c.integree), (gamme_attendue, integree), "{nom}");
    }
    let autre = carte("Parsec Virtual Display Adapter", 0x1414, 64);
    assert_eq!(
        (autre.fabricant, autre.gamme, autre.integree),
        (FabricantCarte::Autre, Gamme::Autre, false)
    );
    // Chaque gamme a un identifiant distinct, celui de sa forme JSON.
    for g in Gamme::TOUTES {
        assert_eq!(serde_json::to_string(&g).unwrap(), format!("\"{}\"", g.identifiant()));
    }
}

#[test]
fn coeurs_p_et_e_d_apres_la_classe_d_efficacite() {
    // Portable hybride inventé : 6 cœurs P à deux processeurs logiques, 8 cœurs E à un seul.
    let mut hybride = vec![(1u8, 2u32); 6];
    hybride.extend([(0, 1); 8]);
    assert_eq!(compter_coeurs(&hybride), (14, 20, 6, 8, 8));
    // Les numéros ne comptent pas : seuls les classes. Cœurs E en tête, classes 3 et 5.
    let melange = [(3, 1), (5, 2), (3, 1), (5, 2)];
    assert_eq!(compter_coeurs(&melange), (4, 6, 2, 2, 2));
    // Processeur aux cœurs tous pareils : aucun cœur E.
    assert_eq!(compter_coeurs(&[(0, 2); 8]), (8, 16, 8, 0, 0));
    assert_eq!(compter_coeurs(&[]), (0, 0, 0, 0, 0));
}

/// Un enregistrement `RelationProcessorCore` de Windows 64 bits, avec un groupe et ce masque.
fn enregistrement(relation: u32, classe: u8, masque: u64) -> Vec<u8> {
    let mut octets = vec![0u8; 48];
    octets[0..4].copy_from_slice(&relation.to_le_bytes());
    octets[4..8].copy_from_slice(&48u32.to_le_bytes());
    octets[DECALAGE_CLASSE] = classe;
    octets[DECALAGE_NOMBRE_GROUPES..DECALAGE_NOMBRE_GROUPES + 2].copy_from_slice(&1u16.to_le_bytes());
    octets[DECALAGE_GROUPES..DECALAGE_GROUPES + 8].copy_from_slice(&masque.to_le_bytes());
    octets
}

#[test]
fn lecture_de_la_reponse_de_windows() {
    let mut reponse = Vec::new();
    reponse.extend(enregistrement(RELATION_COEUR, 1, 0b11));
    reponse.extend(enregistrement(RELATION_COEUR, 1, 0b1100));
    reponse.extend(enregistrement(7, 9, u64::MAX)); // une autre relation : ignorée
    reponse.extend(enregistrement(RELATION_COEUR, 0, 0b1_0000));
    assert_eq!(analyser_coeurs(&reponse), Some(vec![(1, 2), (1, 2), (0, 1)]));
    assert_eq!(analyser_coeurs(&[]), Some(Vec::new()));
    // Réponse tronquée, ou taille incohérente : rien plutôt qu'une lecture hors du tampon.
    assert_eq!(analyser_coeurs(&reponse[..reponse.len() - 1]), None);
    let mut petite = enregistrement(RELATION_COEUR, 1, 1);
    petite[4..8].copy_from_slice(&8u32.to_le_bytes());
    assert_eq!(analyser_coeurs(&petite), None);
    let mut groupes = enregistrement(RELATION_COEUR, 1, 1);
    groupes[DECALAGE_NOMBRE_GROUPES] = 3;
    assert_eq!(analyser_coeurs(&groupes), None);
}

/// Les décalages de [`analyser_coeurs`] sont ceux des structures de Windows.
#[cfg(all(windows, target_pointer_width = "64"))]
#[test]
fn disposition_de_la_reponse_de_windows() {
    use std::mem::offset_of;
    use windows_sys::Win32::System::SystemInformation::{
        GROUP_AFFINITY, PROCESSOR_RELATIONSHIP, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    let union = offset_of!(SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX, Anonymous);
    assert_eq!(
        offset_of!(SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX, Size),
        DECALAGE_TAILLE
    );
    assert_eq!(
        union + offset_of!(PROCESSOR_RELATIONSHIP, EfficiencyClass),
        DECALAGE_CLASSE
    );
    assert_eq!(
        union + offset_of!(PROCESSOR_RELATIONSHIP, GroupCount),
        DECALAGE_NOMBRE_GROUPES
    );
    assert_eq!(union + offset_of!(PROCESSOR_RELATIONSHIP, GroupMask), DECALAGE_GROUPES);
    assert_eq!(size_of::<GROUP_AFFINITY>(), TAILLE_GROUPE);
    assert_eq!(offset_of!(GROUP_AFFINITY, Mask), 0);
    assert_eq!(RelationProcessorCore as u32, RELATION_COEUR);
}

#[test]
fn modele_et_fabricant_d_apres_cpuid() {
    let mot = |t: &[u8; 4]| u32::from_le_bytes(*t);
    let fabricant = [mot(b"Genu"), mot(b"ineI"), mot(b"ntel")];
    assert_eq!(texte_des_registres(&fabricant).as_deref(), Some("GenuineIntel"));
    assert_eq!(fabricant_processeur("GenuineIntel"), FabricantProcesseur::Intel);
    assert_eq!(fabricant_processeur("AuthenticAMD"), FabricantProcesseur::Amd);
    assert_eq!(fabricant_processeur("CentaurHauls"), FabricantProcesseur::Autre);
    // Le modèle arrive en 48 octets, complété de nuls ou d'espaces.
    let mut octets = *b"      Processeur Exemple 9000  \0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";
    octets[47] = 0;
    let registres: Vec<u32> = octets
        .chunks(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    assert_eq!(
        texte_des_registres(&registres).as_deref(),
        Some("Processeur Exemple 9000")
    );
    assert_eq!(texte_des_registres(&[0, 0, 0]), None);
}

/// Machine inventée : portable à deux cartes, deux écrans, le jeu et un paquet trouvés.
fn machine_inventee() -> Machine {
    Machine {
        processeur: Processeur {
            modele: Some("Processeur Exemple 9000".to_owned()),
            fabricant: Some(FabricantProcesseur::Intel),
            coeurs: Some(14),
            processeurs_logiques: Some(20),
            coeurs_p: Some(6),
            coeurs_e: Some(8),
            processeurs_e: Some(8),
            avx2: Some(true),
            sse4a: Some(false),
        },
        cartes: Some(vec![
            Carte::nouvelle(
                "Intel(R) Iris(R) Xe Graphics",
                PCI_INTEL,
                128,
                Some("31.0.101.5186"),
                false,
            ),
            Carte::nouvelle(
                "NVIDIA GeForce RTX 4070 Laptop GPU",
                PCI_NVIDIA,
                8188,
                Some("581.57"),
                true,
            ),
        ]),
        memoire_vive_mo: Some(32_500),
        ecrans: Some(vec![
            Ecran {
                largeur: 1920,
                hauteur: 1080,
                frequence_hz: Some(60),
                principal: false,
            },
            Ecran {
                largeur: 2560,
                hauteur: 1600,
                frequence_hz: Some(165),
                principal: true,
            },
        ]),
        windows: Some("11 24H2 (26100.1)".to_owned()),
        disques: Some(vec![Disque {
            racine: "Q:".to_owned(),
            libre_mo: 204_800,
            total_mo: 1_000_000,
        }]),
        jeux: vec![DossierJeu {
            dossier: r"Q:\Jeux\GTA6".to_owned(),
        }],
        paquets: vec![PaquetTrouve {
            dossier: r"Q:\Couches\jlvi\Larp".to_owned(),
            exe: r"bin\larp.exe".to_owned(),
            famille: "jlvi".to_owned(),
            jeu: Some(r"Q:\Jeux\GTA6".to_owned()),
        }],
        recherche_complete: true,
    }
}

#[test]
fn affichage_en_francais_de_la_machine() {
    let machine = machine_inventee();
    let lignes = machine.lignes();
    let texte_complet: Vec<String> = lignes.iter().map(|l| format!("{} : {}", l.libelle, l.valeur)).collect();
    let texte_complet = texte_complet.join("\n");
    for attendu in [
        "Processeur : Processeur Exemple 9000 · 14 cœurs (6\u{a0}P et 8\u{a0}E) · 20 processeurs logiques · AVX2\u{a0}: oui · SSE4a\u{a0}: non",
        "Carte graphique : Intel(R) Iris(R) Xe Graphics · 0,1\u{a0}Go · pilote 31.0.101.5186 · carte du processeur",
        "Carte graphique : NVIDIA GeForce RTX 4070 Laptop GPU · 8\u{a0}Go · pilote 581.57 · dédiée, donnée aux jeux par Windows",
        "Mémoire vive : 31,7\u{a0}Go",
        "Écran principal : 2560x1600 à 165\u{a0}Hz",
        "Autre écran : 1920x1080 à 60\u{a0}Hz",
        "Dossier du jeu : Q:\\Jeux\\GTA6",
        "Paquet de couche : Q:\\Couches\\jlvi\\Larp · bin\\larp.exe · famille jlvi · jeu Q:\\Jeux\\GTA6",
    ] {
        assert!(
            texte_complet.contains(attendu),
            "« {attendu} » absent de :\n{texte_complet}"
        );
    }
    assert!(!texte_complet.contains("[texte manquant"), "{texte_complet}");
    assert!(lignes.iter().all(|l| l.connue));
    assert_eq!(machine.ecran_principal().map(|e| e.largeur), Some(2560));
    assert_eq!(
        machine.disque_de(Path::new(r"q:\JLVI")).map(|d| d.libre_mo),
        Some(204_800)
    );
    assert_eq!(machine.disque_de(Path::new(r"R:\JLVI")), None);
    assert_eq!(machine.disque_de(Path::new("relatif")), None);

    // Machine vide : « inconnu » partout, sans panique.
    let vide = Machine::default().lignes();
    assert!(vide.iter().any(|l| !l.connue && l.valeur == "inconnu"));
    let vide: Vec<String> = vide.iter().map(|l| l.valeur.clone()).collect();
    assert!(vide.iter().any(|v| v.starts_with("introuvable")), "{vide:?}");
    assert!(vide.iter().any(|v| v.starts_with("arrêtée avant la fin")), "{vide:?}");
}

#[test]
fn la_machine_se_relit_en_json() {
    let machine = machine_inventee();
    let json = machine.vers_json();
    assert!(json.contains("\"gamme\": \"rtx40\""), "{json}");
    assert!(json.contains("\"fabricant\": \"nvidia\""), "{json}");
    assert_eq!(Machine::depuis_json(&json).unwrap(), machine);
    assert_eq!(
        Machine::depuis_json(&Machine::default().vers_json()).unwrap(),
        Machine::default()
    );
}

#[test]
fn chaque_cle_citee_existe_dans_fr_json() {
    for source in [include_str!("../machine.rs"), include_str!("recherche.rs")] {
        let mut reste = source;
        while let Some(debut) = reste.find("\"machine.") {
            let apres = &reste[debut + 1..];
            let fin = apres.find('"').unwrap_or(apres.len());
            let cle = &apres[..fin];
            assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
            reste = &apres[fin..];
        }
    }
    for cle in [
        "commun.inconnu",
        "commun.aucune",
        "diagnostic.windows.libelle",
        "diagnostic.windows.valeur",
        "diagnostic.disques.libelle",
        "diagnostic.disques.libre",
        "diagnostic.disques.separateur",
        "diagnostic.ecran.valeur",
    ] {
        assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
    }
}

/// Le relevé ne fait que lire : aucune API d'écriture dans le code (hors tests) de ce module. Les noms interdits
/// sont recomposés ici pour ne pas apparaître eux-mêmes dans ce fichier.
#[test]
fn aucune_api_d_ecriture_dans_ce_fichier() {
    let sans_tests = |source: &'static str| source.split("#[cfg(test)]").next().unwrap_or(source);
    let sources = [
        ("machine.rs", sans_tests(include_str!("../machine.rs"))),
        ("recherche.rs", sans_tests(include_str!("recherche.rs"))),
    ];
    let interdits = [
        ("RegSet", "Value"),
        ("RegCreate", "Key"),
        ("RegDel", "eteKey"),
        ("Change", "DisplaySettings"),
        ("SetDisplay", "Config"),
        ("Write", "File"),
        ("Delete", "File"),
        ("Command", "::new"),
        ("set_", "var"),
        ("fs::", "write"),
        ("fs::", "remove"),
        ("fs::", "rename"),
        ("fs::", "copy"),
        ("fs::", "create"),
        ("File::", "create"),
        ("Open", "Options"),
        ("hard_", "link"),
        ("set_", "permissions"),
    ];
    for (fichier, source) in sources {
        for (debut, fin) in interdits {
            let nom = format!("{debut}{fin}");
            assert!(!source.contains(&nom), "API d'écriture trouvée dans {fichier} : {nom}");
        }
    }
}

/// Relevé réel de ce PC : seule sa forme est vérifiée, pour tourner sur tout PC (celui de la CI compris). Le détail
/// s'affiche avec `cargo test -p jlvi-core releve_reel -- --nocapture`.
#[test]
fn releve_reel_de_ce_pc_bien_forme() {
    let machine = relever();
    let p = &machine.processeur;
    if let (Some(coeurs), Some(cp), Some(ce)) = (p.coeurs, p.coeurs_p, p.coeurs_e) {
        assert_eq!(cp + ce, coeurs, "{p:?}");
        assert!(
            coeurs >= 1 && p.processeurs_logiques.is_some_and(|l| l >= coeurs),
            "{p:?}"
        );
        assert!(
            p.processeurs_e
                .is_some_and(|e| e >= ce && e <= p.processeurs_logiques.unwrap_or(0)),
            "{p:?}"
        );
    }
    if cfg!(all(windows, target_arch = "x86_64")) {
        assert!(p.avx2.is_some() && p.sse4a.is_some() && p.fabricant.is_some(), "{p:?}");
        assert!(machine.memoire_vive_mo.is_some_and(|mo| mo > 0));
        assert!(p.coeurs.is_some(), "{p:?}");
    }
    if let Some(cartes) = &machine.cartes {
        assert!(cartes.iter().filter(|c| c.donnee_aux_jeux).count() <= 1, "{cartes:?}");
        for c in cartes {
            assert!(!c.nom.is_empty());
            assert_eq!(c.fabricant, FabricantCarte::depuis_pci(c.identifiant_pci));
        }
    }
    if let Some(ecrans) = &machine.ecrans {
        assert!(ecrans.iter().filter(|e| e.principal).count() <= 1, "{ecrans:?}");
        assert!(ecrans.iter().all(|e| e.largeur > 0 && e.hauteur > 0));
    }
    for disque in machine.disques.iter().flatten() {
        assert!(disque.racine.len() == 2 && disque.racine.ends_with(':'), "{disque:?}");
        assert!(disque.libre_mo <= disque.total_mo, "{disque:?}");
    }
    for jeu in &machine.jeux {
        let dossier = Path::new(&jeu.dossier);
        assert!(
            dossier.join(recherche::FICHIER_CONFIG_JEU).is_file() && dossier.join(recherche::EXE_DU_TITRE).is_file()
        );
    }
    for paquet in &machine.paquets {
        assert!(Path::new(&paquet.dossier).join(&paquet.exe).is_file(), "{paquet:?}");
        assert!(
            ["jlvi", "vodka", "larp", "minixs"].contains(&paquet.famille.as_str()),
            "{paquet:?}"
        );
    }
    assert_eq!(Machine::depuis_json(&machine.vers_json()).unwrap(), machine);
    for l in machine.lignes() {
        assert!(!l.libelle.is_empty() && !l.valeur.is_empty() && !l.valeur.contains("[texte manquant"));
        println!("{} : {}", l.libelle, l.valeur);
    }
}
