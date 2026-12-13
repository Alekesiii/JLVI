//! Tests de la chauffe des shaders (jalon 201) : fixtures de `tests\donnees\chauffe` (lignes écrites à la main au
//! format exact de la couche, sans aucun chemin), seuils et cas limites, textes, et accord avec `cold-start-check.py`
//! sur les vrais journaux du banc, lus sur place seulement si `JLVI_JOURNAUX_REELS` est posée (jamais copiés).

use super::*;
use std::process::Command;

// ----- outils ---------------------------------------------------------------------------------------------------

fn dossier_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("donnees")
        .join("chauffe")
}

fn lire_fixture(nom: &str) -> String {
    let chemin = dossier_fixtures().join(nom);
    fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("{nom} illisible : {e}"))
}

/// L'état d'une fixture lue comme pendant la partie : lignes complètes seulement.
fn etat_fixture(nom: &str) -> EtatChauffe {
    etat_chauffe(lignes_completes(&lire_fixture(nom)))
}

/// Toutes les lignes, la dernière aussi si elle n'a pas de fin de ligne : la lecture du script (`readlines()`).
fn lignes_comme_python(texte: &str) -> Vec<&str> {
    let mut lignes = lignes_completes(texte);
    let debut_du_reste = texte.rfind(['\n', '\r']).map_or(0, |position| position + 1);
    if debut_du_reste < texte.len() {
        lignes.push(&texte[debut_du_reste..]);
    }
    lignes
}

fn proche(lu: Option<f64>, attendu: f64) -> bool {
    lu.is_some_and(|x| (x - attendu).abs() < 1e-6)
}

fn compte(apres_annonce_s: f64, en_creation: u32) -> ComptePipelines {
    ComptePipelines {
        apres_annonce_s,
        en_creation,
    }
}

/// `~` remplacé par l'espace insécable, pour écrire lisiblement les textes attendus.
fn nb(texte: &str) -> String {
    texte.replace('~', "\u{a0}")
}

/// Ligne d'images/s de la couche, sans couleur.
fn ligne_fps(horodatage: &str, en_creation: &str) -> String {
    format!(
        "{horodatage}Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (0.3 ms preparing: copies 0.0 ms 0.0 MB; 0.0 ms \
         on the GPU; 0.0 ms copying back 0.0 MB), 1 draws/frame; dropped per frame: 0 without a host pipeline \
         ({en_creation} being made), 0 indirect executions"
    )
}

/// Ligne d'annonce de la file, sans couleur.
fn ligne_annonce(horodatage: &str, listes: &str) -> String {
    format!(
        "{horodatage}Z  INFO larp_gpu::pipeline::make: pipelines: those of the title's creations in earlier runs \
         are queued listed={listes} queued={listes} quad_mask_variants=272 without_a_stored_shader=0 ms=1160"
    )
}

/// Le message que `cold-start-check.py` écrit pour un démarrage (port de `_start`, test seulement) : sert à
/// comparer, chiffre pour chiffre et arrondi compris, l'état calculé ici à la sortie du script.
fn message_du_script(etat: &EtatChauffe) -> String {
    let listes = etat.file_annoncee.unwrap_or(0);
    let apres = CHAUFFE_DECISION_S;
    let lente = CHAUFFE_RECONSTRUCTION_LENTE_S;
    let dernier = etat.restants.zip(etat.duree_depuis_annonce_s);
    let suite = match (etat.tous_faits_apres_s, dernier) {
        (Some(t), _) => format!("; all made after {t:.0} s"),
        (None, Some((n, s))) => format!("; not all made within the log (last count {n} at +{s:.0} s)"),
        (None, None) => String::new(),
    };
    let decisif = etat.compte_decisif;
    let (s, n) = decisif.map_or((0.0, 0), |c| (c.apres_annonce_s, c.en_creation));
    let part = f64::from(n) / f64::from(listes.max(1));
    let part = format!("{:.0}%", part * 100.0);
    match etat.motif {
        MotifChauffe::SansAnnonce => "no 'earlier runs are queued' line: not a larp start this tool knows".into(),
        MotifChauffe::RienARefaire => "no pipeline from earlier runs to make again".into(),
        MotifChauffe::TropTot => {
            let fin = dernier.map_or_else(String::new, |(n, s)| format!("; the last count, {n}, at +{s:.0} s"));
            format!("{listes} pipelines queued, but the log has no count {apres:.0} s later{fin}")
        }
        MotifChauffe::ReconstructionLongue => {
            let pris = match (etat.tous_faits_apres_s, dernier) {
                (Some(t), _) => format!("took {t:.0} s"),
                (None, Some((n, s))) => format!("had not ended at +{s:.0} s ({n} left)"),
                (None, None) => String::new(),
            };
            format!(
                "cold: the whole rebuild {pris} (warm starts make them in 10 to 20 s; over {lente:.0} s), though {n} \
                 of {listes} ({part}) were left {s:.0} s after the queue: the NVIDIA driver's shader cache is cold; \
                 warm the package first (warm-once.sh)"
            )
        }
        MotifChauffe::PartRestante => format!(
            "cold: {n} of {listes} pipelines still being made {s:.0} s after the queue ({part}){suite}: the NVIDIA \
             driver's shader cache is cold; warm the package first (warm-once.sh), a measure now would time the \
             rebuild"
        ),
        MotifChauffe::FaiteATemps => {
            format!("warm: {n} of {listes} pipelines still being made {s:.0} s after the queue ({part}){suite}")
        }
    }
}

// ----- fixtures -------------------------------------------------------------------------------------------------

#[test]
fn fixture_chaude() {
    let e = etat_fixture("chaud.log");
    assert_eq!(e.verdict, VerdictChauffe::Chaud);
    assert_eq!(e.motif, MotifChauffe::FaiteATemps);
    assert_eq!(e.file_annoncee, Some(83_521));
    assert_eq!(e.compte_decisif, Some(compte(33.659, 0)));
    assert!(proche(e.tous_faits_apres_s, 18.194));
    assert!(proche(e.fin_annoncee_apres_s, 16.378));
    assert_eq!(e.restants, Some(0));
    assert!(proche(e.duree_depuis_annonce_s, 43.859));
    assert_eq!(e.attentes_en_jeu, 0);
    assert_eq!(
        message_du_script(&e),
        "warm: 0 of 83521 pipelines still being made 34 s after the queue (0%); all made after 18 s"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Shaders chauds · en création~: 0 sur 83~521 (0~%), 34~s après l'annonce des pipelines à refaire. \
            Tous les pipelines à refaire étaient faits 18~s après leur annonce."
        )
    );
    // Les codes de couleur ne changent rien : la même fixture sans eux donne le même état.
    let sans = lire_fixture("chaud.log")
        .lines()
        .map(|l| sans_couleurs(l).into_owned())
        .collect::<Vec<_>>();
    assert!(sans.iter().all(|l| !l.contains('\u{1b}')));
    assert_eq!(etat_chauffe(&sans), e);
    assert_eq!(
        pipelines_en_cours(lignes_completes(&lire_fixture("chaud.log"))),
        Some(0)
    );
}

#[test]
fn fixture_froide_part_restante() {
    let e = etat_fixture("froid.log");
    assert_eq!(e.verdict, VerdictChauffe::Froid);
    assert_eq!(e.motif, MotifChauffe::PartRestante);
    assert_eq!(e.file_annoncee, Some(83_521));
    assert_eq!(e.compte_decisif, Some(compte(30.1, 81_467)));
    assert!(proche(e.tous_faits_apres_s, 106.2));
    assert!(proche(e.fin_annoncee_apres_s, 108.8));
    assert_eq!(
        message_du_script(&e),
        "cold: 81467 of 83521 pipelines still being made 30 s after the queue (98%); all made after 106 s: the \
         NVIDIA driver's shader cache is cold; warm the package first (warm-once.sh), a measure now would time the \
         rebuild"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Shaders froids · en création~: 81~467 sur 83~521 (98~%), 30~s après l'annonce des pipelines à \
            refaire. Le cache de shaders du pilote est froid~: une mesure maintenant compterait leur reconstruction. \
            Tous les pipelines à refaire étaient faits 1~min~46~s après leur annonce."
        )
    );
}

#[test]
fn fixture_froide_reconstruction_longue() {
    let e = etat_fixture("froid-reconstruction-longue.log");
    assert_eq!(e.verdict, VerdictChauffe::Froid);
    assert_eq!(e.motif, MotifChauffe::ReconstructionLongue);
    assert_eq!(e.file_annoncee, Some(83_021));
    // 12 % seulement restaient à 31 s : c'est la durée totale (566 s) qui rend le démarrage froid.
    assert_eq!(e.compte_decisif.map(|c| c.en_creation), Some(10_341));
    assert!(proche(e.compte_decisif.map(|c| c.apres_annonce_s), 30.646_002));
    assert!(proche(e.tous_faits_apres_s, 566.2));
    // « the title's render phases are built, it was held until every queued pipeline was made » n'est pas la fin.
    assert!(proche(e.fin_annoncee_apres_s, 567.803_172));
    assert_eq!(
        message_du_script(&e),
        "cold: the whole rebuild took 566 s (warm starts make them in 10 to 20 s; over 120 s), though 10341 of \
         83021 (12%) were left 31 s after the queue: the NVIDIA driver's shader cache is cold; warm the package \
         first (warm-once.sh)"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Shaders froids · la reconstruction des pipelines à refaire a pris 9~min~26~s, plus de 120~s (un \
            paquet chaud la fait en 10 à 20~s). Le cache de shaders du pilote est froid."
        )
    );
    // Le compte d'avant l'annonce (139) ne compte pas pour la chauffe, mais c'est bien un compte.
    let lignes = lire_fixture("froid-reconstruction-longue.log");
    assert_eq!(
        pipelines_en_cours(lignes_completes(&lignes).into_iter().take(1)),
        Some(139)
    );
}

#[test]
fn fixture_inconnue_journal_trop_court() {
    let e = etat_fixture("inconnu-trop-court.log");
    assert_eq!(e.verdict, VerdictChauffe::Inconnu);
    assert_eq!(e.motif, MotifChauffe::TropTot);
    assert_eq!(e.file_annoncee, Some(83_042));
    assert_eq!(e.compte_decisif, None);
    assert_eq!(e.restants, Some(0));
    assert!(proche(e.duree_depuis_annonce_s, 7.913_309));
    assert!(proche(e.tous_faits_apres_s, 2.745_693));
    assert!(proche(e.fin_annoncee_apres_s, 3.195_666));
    assert_eq!(
        message_du_script(&e),
        "83042 pipelines queued, but the log has no count 30 s later; the last count, 0, at +8 s"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Chauffe des shaders pas encore jugée, verdict 30~s après l'annonce des pipelines à refaire · en \
            création~: 0 sur 83~042, 8~s après l'annonce. Tous les pipelines à refaire étaient faits 3~s après leur \
            annonce."
        )
    );
}

#[test]
fn fixture_inconnue_sans_annonce() {
    let lignes = lire_fixture("inconnu-sans-annonce.log");
    let e = etat_chauffe(lignes_completes(&lignes));
    assert_eq!(e.verdict, VerdictChauffe::Inconnu);
    assert_eq!(e.motif, MotifChauffe::SansAnnonce);
    assert_eq!((e.file_annoncee, e.restants, e.compte_decisif), (None, None, None));
    assert_eq!(pipelines_en_cours(lignes_completes(&lignes)), Some(139));
    assert_eq!(
        message_du_script(&e),
        "no 'earlier runs are queued' line: not a larp start this tool knows"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Chauffe des shaders pas encore jugée~: le journal du jeu n'annonce pas encore les pipelines des \
            parties précédentes à refaire."
        )
    );
}

#[test]
fn fixture_journal_coupe_en_pleine_ligne() {
    let texte = lire_fixture("coupe.log");
    assert!(!texte.ends_with('\n'), "la fixture doit finir sans fin de ligne");
    let e = etat_chauffe(lignes_completes(&texte));
    assert_eq!(e.verdict, VerdictChauffe::Inconnu);
    assert_eq!(e.motif, MotifChauffe::TropTot);
    assert_eq!(e.restants, Some(12_006));
    assert!(proche(e.duree_depuis_annonce_s, 10.2));
    // La ligne coupée n'apporte rien, qu'elle soit lue ou non.
    assert_eq!(etat_chauffe(lignes_comme_python(&texte)), e);
    assert_eq!(pipelines_en_cours(lignes_completes(&texte)), Some(12_006));
    assert_eq!(
        message_du_script(&e),
        "83521 pipelines queued, but the log has no count 30 s later; the last count, 12006, at +10 s"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Chauffe des shaders pas encore jugée, verdict 30~s après l'annonce des pipelines à refaire · en \
            création~: 12~006 sur 83~521, 10~s après l'annonce."
        )
    );
}

#[test]
fn fixture_journal_coupe_dans_l_annonce() {
    let texte = lire_fixture("coupe-dans-l-annonce.log");
    // Pendant la partie, la ligne à moitié écrite est laissée de côté : pas d'annonce lue à 830.
    let e = etat_chauffe(lignes_completes(&texte));
    assert_eq!(e.motif, MotifChauffe::SansAnnonce);
    assert_eq!(e.file_annoncee, None);
    // Lue quand même (comme le script le ferait), elle donnerait 830 au lieu de 83 042.
    let tout = etat_chauffe(lignes_comme_python(&texte));
    assert_eq!(tout.file_annoncee, Some(830));
    assert_eq!(tout.motif, MotifChauffe::TropTot);
    assert_eq!(
        message_du_script(&tout),
        "830 pipelines queued, but the log has no count 30 s later"
    );
    assert_eq!(
        texte_chauffe(&tout),
        nb(
            "Chauffe des shaders pas encore jugée, verdict 30~s après l'annonce des pipelines à refaire · à \
            refaire~: 830, pas encore de compte de ceux en création."
        )
    );
}

#[test]
fn fixture_chaude_avec_attente_en_jeu() {
    let e = etat_fixture("chaud-attente-en-jeu.log");
    assert_eq!(e.verdict, VerdictChauffe::Chaud);
    assert_eq!(e.attentes_en_jeu, 1);
    assert_eq!(e.compte_decisif, Some(compte(31.0, 0)));
    assert!(proche(e.tous_faits_apres_s, 10.0));
    assert_eq!(
        message_du_script(&e),
        "warm: 0 of 87581 pipelines still being made 31 s after the queue (0%); all made after 10 s"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Shaders chauds · en création~: 0 sur 87~581 (0~%), 31~s après l'annonce des pipelines à refaire. \
            Tous les pipelines à refaire étaient faits 10~s après leur annonce. Le jeu a attendu en pleine partie \
            un pipeline en création (lignes~: 1)~: la liste du paquet n'était pas complète, rejoue jusqu'à ce que \
            deux démarrages annoncent le même nombre de pipelines."
        )
    );
}

/// Toutes les fixtures du dossier sont vérifiées par un test (une fixture oubliée ne garderait rien).
#[test]
fn chaque_fixture_a_son_test() {
    let mut trouvees: Vec<String> = fs::read_dir(dossier_fixtures())
        .expect("dossier des fixtures")
        .filter_map(|entree| entree.ok()?.file_name().into_string().ok())
        .filter(|nom| nom.ends_with(".log"))
        .collect();
    trouvees.sort();
    assert_eq!(
        trouvees,
        [
            "chaud-attente-en-jeu.log",
            "chaud.log",
            "coupe-dans-l-annonce.log",
            "coupe.log",
            "froid-reconstruction-longue.log",
            "froid.log",
            "inconnu-sans-annonce.log",
            "inconnu-trop-court.log",
        ]
    );
}

// ----- suivi au fil de la partie --------------------------------------------------------------------------------

#[test]
fn suivi_ligne_a_ligne() {
    let texte = lire_fixture("chaud.log");
    let lignes = lignes_completes(&texte);
    let mut suivi = SuiviChauffe::nouveau();
    assert_eq!(suivi.etat().motif, MotifChauffe::SansAnnonce);
    let mut motifs = Vec::new();
    for ligne in &lignes {
        suivi.lire(ligne);
        let motif = suivi.etat().motif;
        if motifs.last() != Some(&motif) {
            motifs.push(motif);
        }
    }
    // Sans annonce, puis en attente du compte de 30 s, puis chaud : jamais de retour en arrière ici.
    assert_eq!(
        motifs,
        [
            MotifChauffe::SansAnnonce,
            MotifChauffe::TropTot,
            MotifChauffe::FaiteATemps
        ]
    );
    assert_eq!(suivi.etat(), etat_chauffe(&lignes));
    // Lire une ligne avec sa fin de ligne revient au même.
    let mut avec_fins = SuiviChauffe::nouveau();
    for ligne in texte.split_inclusive('\n') {
        avec_fins.lire(ligne);
    }
    assert_eq!(avec_fins.etat(), suivi.etat());
}

#[test]
fn chaud_a_30_s_puis_froid_apres_120_s() {
    // Comme h4-w3 : 25 % restants à +34 s (chaud à ce moment), toute la file seulement après 949 s.
    let mut suivi = SuiviChauffe::nouveau();
    suivi.lire(&ligne_annonce("2026-02-01T10:00:00.000000", "80000"));
    suivi.lire(&ligne_fps("2026-02-01T10:00:34.000000", "20000"));
    assert_eq!(suivi.etat().motif, MotifChauffe::FaiteATemps);
    suivi.lire(&ligne_fps("2026-02-01T10:02:01.000000", "15000"));
    let e = suivi.etat();
    assert_eq!(e.motif, MotifChauffe::ReconstructionLongue);
    assert_eq!(e.tous_faits_apres_s, None);
    assert_eq!(
        message_du_script(&e),
        "cold: the whole rebuild had not ended at +121 s (15000 left) (warm starts make them in 10 to 20 s; over \
         120 s), though 20000 of 80000 (25%) were left 34 s after the queue: the NVIDIA driver's shader cache is \
         cold; warm the package first (warm-once.sh)"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Shaders froids · la reconstruction des pipelines à refaire n'était pas finie 2~min~01~s après leur \
            annonce, plus de 120~s (un paquet chaud la fait en 10 à 20~s) · en création~: 15~000 sur 80~000. Le \
            cache de shaders du pilote est froid."
        )
    );
    suivi.lire(&ligne_fps("2026-02-01T10:15:49.000000", "0"));
    let e = suivi.etat();
    assert_eq!(e.motif, MotifChauffe::ReconstructionLongue);
    assert!(proche(e.tous_faits_apres_s, 949.0));
}

// ----- seuils -------------------------------------------------------------------------------------------------

fn etat_de(lignes: &[String]) -> EtatChauffe {
    etat_chauffe(lignes)
}

#[test]
fn seuils_exacts() {
    let annonce = ligne_annonce("2026-02-02T10:00:00.000000", "1000");
    // Un compte à 29,999999 s ne décide pas ; à 30 s tout juste, si.
    let e = etat_de(&[annonce.clone(), ligne_fps("2026-02-02T10:00:29.999999", "0")]);
    assert_eq!(e.motif, MotifChauffe::TropTot);
    let e = etat_de(&[annonce.clone(), ligne_fps("2026-02-02T10:00:30.000000", "0")]);
    assert_eq!(e.motif, MotifChauffe::FaiteATemps);
    // La moitié tout juste reste chaude ; un de plus, c'est froid.
    let e = etat_de(&[annonce.clone(), ligne_fps("2026-02-02T10:00:30.000000", "500")]);
    assert_eq!(e.motif, MotifChauffe::FaiteATemps);
    let e = etat_de(&[annonce.clone(), ligne_fps("2026-02-02T10:00:30.000000", "501")]);
    assert_eq!(e.motif, MotifChauffe::PartRestante);
    // Tout fait à 120 s tout juste : chaud ; une microseconde de plus : reconstruction longue.
    let a_30 = ligne_fps("2026-02-02T10:00:30.000000", "400");
    let e = etat_de(&[
        annonce.clone(),
        a_30.clone(),
        ligne_fps("2026-02-02T10:02:00.000000", "0"),
    ]);
    assert_eq!(e.motif, MotifChauffe::FaiteATemps);
    let e = etat_de(&[
        annonce.clone(),
        a_30.clone(),
        ligne_fps("2026-02-02T10:02:00.000001", "0"),
    ]);
    assert_eq!(e.motif, MotifChauffe::ReconstructionLongue);
    // Pas fini, dernier compte à 120 s tout juste : pas encore long ; au-delà : long.
    let e = etat_de(&[
        annonce.clone(),
        a_30.clone(),
        ligne_fps("2026-02-02T10:02:00.000000", "3"),
    ]);
    assert_eq!(e.motif, MotifChauffe::FaiteATemps);
    assert_eq!(
        message_du_script(&e),
        "warm: 400 of 1000 pipelines still being made 30 s after the queue (40%); not all made within the log \
         (last count 3 at +120 s)"
    );
    assert_eq!(
        texte_chauffe(&e),
        nb(
            "Shaders chauds · en création~: 400 sur 1~000 (40~%), 30~s après l'annonce des pipelines à refaire. \
            Dernier compte, 2~min~00~s après l'annonce · en création~: 3 sur 1~000."
        )
    );
    let e = etat_de(&[annonce.clone(), a_30, ligne_fps("2026-02-02T10:02:00.500000", "3")]);
    assert_eq!(e.motif, MotifChauffe::ReconstructionLongue);
    // Froid par la part même si la reconstruction est longue : la part passe d'abord dans le texte du script.
    let e = etat_de(&[
        annonce,
        ligne_fps("2026-02-02T10:00:31.000000", "900"),
        ligne_fps("2026-02-02T10:03:00.000000", "0"),
    ]);
    assert_eq!(e.motif, MotifChauffe::PartRestante);
}

#[test]
fn rien_a_refaire() {
    let e = etat_de(&[ligne_annonce("2026-02-03T10:00:00.000000", "0")]);
    assert_eq!(
        (e.verdict, e.motif),
        (VerdictChauffe::Chaud, MotifChauffe::RienARefaire)
    );
    assert_eq!(message_du_script(&e), "no pipeline from earlier runs to make again");
    assert_eq!(
        texte_chauffe(&e),
        nb("Shaders chauds~: aucun pipeline des parties précédentes à refaire.")
    );
}

#[test]
fn constantes_et_textes_d_accord() {
    for cle in CLES_TEXTE_CHAUFFE {
        assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
    }
    let decision = format!("{CHAUFFE_DECISION_S:.0}\u{a0}s");
    let lente = format!("{CHAUFFE_RECONSTRUCTION_LENTE_S:.0}\u{a0}s");
    for cle in ["shaders.chauffe.attente", "shaders.chauffe.attente_sans_compte"] {
        assert!(textes::texte(cle).contains(&decision), "{cle} ne cite pas {decision}");
    }
    for cle in ["shaders.chauffe.froid_long", "shaders.chauffe.froid_inacheve"] {
        assert!(textes::texte(cle).contains(&lente), "{cle} ne cite pas {lente}");
    }
}

// ----- lecture des lignes ---------------------------------------------------------------------------------------

#[test]
fn lignes_qui_ne_sont_pas_des_comptes() {
    let h = "2026-02-04T10:00:05.000000Z  INFO larp_gpu::pipeline::make:";
    for ligne in [
        format!("{h} pipelines: draws and dispatches wait for every pipeline being made, however long on=true"),
        format!("{h} title's watchdog: fed while pipelines are being made"),
        // Pas de « fps, » avant le compte, ou le compte avant.
        format!("{h} dropped per frame: 0 without a host pipeline (12 being made)"),
        format!("{h} (12 being made) 30.0 fps, 33.3 ms/frame"),
        // Pas d'horodatage en tête, ou un horodatage sans Z, sans décimales après le point, ou impossible.
        "30.0 fps, 33.3 ms/frame (12 being made)".to_string(),
        "[larp] 30.0 fps, 33.3 ms/frame (12 being made)".to_string(),
        "2026-02-04T10:00:05.000000  INFO x: 30.0 fps, a (12 being made)".to_string(),
        "2026-02-04T10:00:05.Z  INFO x: 30.0 fps, a (12 being made)".to_string(),
        "2026-02-30T10:00:05.000000Z  INFO x: 30.0 fps, a (12 being made)".to_string(),
        "2026-02-04 10:00:05.000000Z  INFO x: 30.0 fps, a (12 being made)".to_string(),
        // Nombre absent, précédé d'autre chose qu'une parenthèse, ou trop grand.
        format!("{h} 30.0 fps, a ( being made)"),
        format!("{h} 30.0 fps, a (x12 being made)"),
        format!("{h} 30.0 fps, a (4294967296 being made)"),
    ] {
        assert_eq!(pipelines_en_cours([&ligne]), None, "{ligne}");
    }
    let annonce = ligne_annonce("2026-02-04T10:00:00.000000", "1000");
    for ligne in [
        format!("{h} pipelines: earlier runs are queued listed="),
        format!("{h} pipelines: earlier runs are queued  listed=5"),
        format!("{h} pipelines: earlier runs are queued listed=4294967296"),
        "earlier runs are queued listed=5".to_string(),
    ] {
        assert_eq!(
            etat_de(std::slice::from_ref(&ligne)).motif,
            MotifChauffe::SansAnnonce,
            "{ligne}"
        );
    }
    assert_eq!(etat_de(&[annonce]).file_annoncee, Some(1000));
}

#[test]
fn lignes_lues_comme_le_script() {
    let h = "2026-02-05T10:00:05.000000Z  INFO x:";
    // La dernière occurrence compte, et les nombres prennent tous leurs chiffres (zéros de tête compris).
    assert_eq!(
        pipelines_en_cours([format!("{h} 1 fps, (3 being made) 2 fps, (007 being made) tail")]),
        Some(7)
    );
    assert_eq!(
        pipelines_en_cours([format!("{h} 1 fps,(5 being made) 2 fps, (12(34 being made)")]),
        Some(34)
    );
    // Un compte collé à « fps, » est accepté (la partie `.*` du script peut être vide).
    assert_eq!(pipelines_en_cours([format!("{h} 9 fps, (8 being made)")]), Some(8));
    // Le dernier compte parmi plusieurs lignes, avant l'annonce comme après.
    let lignes = [
        ligne_fps("2026-02-05T10:00:01.000000", "139"),
        ligne_fps("2026-02-05T10:00:06.000000", "12"),
        "ligne sans rien".to_string(),
    ];
    assert_eq!(pipelines_en_cours(&lignes), Some(12));
    assert_eq!(pipelines_en_cours(Vec::<String>::new()), None);
    // Annonce : la dernière occurrence de la ligne suivie d'un chiffre.
    let annonce = format!("{h} earlier runs are queued listed=7 earlier runs are queued listed=9 x");
    assert_eq!(etat_de(&[annonce]).file_annoncee, Some(9));
    let annonce = format!("{h} earlier runs are queued listed=7 earlier runs are queued listed=x");
    assert_eq!(etat_de(&[annonce]).file_annoncee, Some(7));
    // Seule la première annonce compte, et les comptes d'avant elle sont ignorés.
    let e = etat_de(&[
        ligne_fps("2026-02-05T10:00:00.000000", "500"),
        ligne_annonce("2026-02-05T10:00:01.000000", "1000"),
        ligne_annonce("2026-02-05T10:00:02.000000", "5"),
        ligne_fps("2026-02-05T10:00:40.000000", "100"),
    ]);
    assert_eq!(e.file_annoncee, Some(1000));
    assert_eq!(e.compte_decisif, Some(compte(39.0, 100)));
    // Blancs et couleurs autour de la ligne, codes de couleur au milieu des champs.
    let colore = "\u{1b}[2m2026-02-05T10:00:01.000000Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m earlier runs are queued \
                  \u{1b}[3mlisted\u{1b}[0m\u{1b}[2m=\u{1b}[0m42 \r\n";
    assert_eq!(etat_de(&[format!("  \t{colore}")]).file_annoncee, Some(42));
    assert_eq!(etat_de(&[format!("\u{1c}{colore}")]).file_annoncee, Some(42));
    // Une attente en jeu sans durée n'en est pas une ; avec, n'importe où dans la ligne, oui.
    assert_eq!(
        etat_de(&["waited for its pipeline in play ms=x".into()]).attentes_en_jeu,
        0
    );
    assert_eq!(
        etat_de(&["… waited for its pipeline in play ms=1 …".into()]).attentes_en_jeu,
        1
    );
}

#[test]
fn horodatages() {
    let t = |texte: &str| horodatage_en_tete(texte).map(|(micros, reste)| (micros, reste.to_string()));
    assert_eq!(t("1970-01-01T00:00:00Z"), Some((0, String::new())));
    assert_eq!(t("1970-01-01T00:00:01.5Z x"), Some((1_500_000, " x".into())));
    assert_eq!(t("1970-01-01T00:00:00.000001Z"), Some((1, String::new())));
    // Au-delà de six décimales, le reste est ignoré (comme `s[:26]`).
    assert_eq!(t("1970-01-01T00:00:00.1234569Z"), Some((123_456, String::new())));
    assert_eq!(
        t("2026-12-11T17:55:40.263339Z").map(|(m, _)| m),
        Some(1_797_011_740_263_339)
    );
    for faux in [
        "",
        "2026-12-11T17:55:40",
        "2026-12-11T17:55:40.Z",
        "2026-12-11T17:55:40.263339",
        "2026-12-11 17:55:40Z",
        "2026-13-11T17:55:40Z",
        "2026-02-29T17:55:40Z",
        "2026-12-11T24:00:00Z",
        "0000-01-01T00:00:00Z",
        "2026-1a-11T17:55:40Z",
        "+026-12-11T17:55:40Z",
    ] {
        assert_eq!(t(faux), None, "{faux}");
    }
    // Minuit, fin d'année et 29 février : 30 s d'écart à chaque fois.
    for (avant, apres) in [
        ("2026-12-11T23:59:45", "2026-12-12T00:00:15"),
        ("2026-12-31T23:59:45", "2027-01-01T00:00:15"),
        ("2028-02-28T23:59:45", "2028-02-29T00:00:15"),
        ("2028-02-29T23:59:45", "2028-03-01T00:00:15"),
    ] {
        let e = etat_de(&[ligne_annonce(avant, "10"), ligne_fps(apres, "0")]);
        assert_eq!(e.compte_decisif, Some(compte(30.0, 0)), "{avant} → {apres}");
    }
    // L'inverse de civil_depuis_jours, jour après jour sur quatre siècles.
    let mut jours = 0u64;
    while jours < 146_097 {
        let (annee, mois, jour) = civil_depuis_jours(jours);
        assert_eq!(jours_depuis_civil(annee, mois, jour), jours as i64);
        jours += 1;
    }
}

#[test]
fn horloge_qui_recule() {
    // Un compte daté d'avant l'annonce (horloge du journal qui recule) est lu, avec une durée négative affichée 0 s.
    let e = etat_de(&[
        ligne_annonce("2026-02-06T10:00:10.000000", "100"),
        ligne_fps("2026-02-06T10:00:05.000000", "60"),
    ]);
    assert_eq!(e.motif, MotifChauffe::TropTot);
    assert!(proche(e.duree_depuis_annonce_s, -5.0));
    assert!(texte_chauffe(&e).contains(&nb("60 sur 100, 0~s après l'annonce")));
}

#[test]
fn codes_de_couleur() {
    assert_eq!(sans_couleurs("sans"), "sans");
    assert_eq!(sans_couleurs("\u{1b}[2mA\u{1b}[0m"), "A");
    assert_eq!(sans_couleurs("\u{1b}[31;1mB\u{1b}[m"), "B");
    // Seuls les codes `ESC [ chiffres-et-; m` sont retirés, et un retrait ne se relit pas.
    assert_eq!(sans_couleurs("\u{1b}[?25hC"), "\u{1b}[?25hC");
    assert_eq!(sans_couleurs("\u{1b}[2"), "\u{1b}[2");
    assert_eq!(sans_couleurs("\u{1b}\u{1b}[0m[0m"), "\u{1b}[0m");
    assert_eq!(sans_couleurs("é\u{1b}[0mè\u{1b}"), "éè\u{1b}");
}

#[test]
fn decoupage_en_lignes_completes() {
    assert_eq!(lignes_completes("a\nb\r\nc\rd"), ["a", "b", "c"]);
    assert_eq!(lignes_completes("a\n"), ["a"]);
    assert_eq!(lignes_completes("\n\n"), ["", ""]);
    assert!(lignes_completes("").is_empty());
    assert!(lignes_completes("sans fin").is_empty());
    assert_eq!(lignes_comme_python("a\nsans fin"), ["a", "sans fin"]);
}

#[test]
fn durees_lisibles() {
    assert_eq!(duree_lisible(0.4), nb("0~s"));
    assert_eq!(duree_lisible(2.5), nb("2~s"));
    assert_eq!(duree_lisible(3.5), nb("4~s"));
    assert_eq!(duree_lisible(59.4), nb("59~s"));
    assert_eq!(duree_lisible(59.5), nb("1~min~00~s"));
    assert_eq!(duree_lisible(566.2), nb("9~min~26~s"));
    assert_eq!(duree_lisible(-3.0), nb("0~s"));
    assert_eq!(duree_lisible(f64::NAN), nb("0~s"));
}

// ----- accord avec cold-start-check.py --------------------------------------------------------------------------

/// Vrais journaux du banc et verdict attendu (celui que `cold-start-check.py` donnait le 11/12).
const JOURNAUX_REELS: &[(&str, VerdictChauffe, MotifChauffe)] = &[
    // Reconstruction de 566 s, 12 % restants à 31 s.
    (
        "jlvi-w2.err.log",
        VerdictChauffe::Froid,
        MotifChauffe::ReconstructionLongue,
    ),
    // Tout fait en 3 s, mais le journal finit à +8 s : le script dit « unknown » (« the last count, 0, at +8 s »).
    ("jlvi-w5.err.log", VerdictChauffe::Inconnu, MotifChauffe::TropTot),
    // 98 % restants à 30 s.
    ("g7-s45w1.err.log", VerdictChauffe::Froid, MotifChauffe::PartRestante),
    // 0 restant à 34 s, tout fait en 18 s.
    ("g7-s45w2.err.log", VerdictChauffe::Chaud, MotifChauffe::FaiteATemps),
];

/// Le dossier du banc (où est `cold-start-check.py`) et celui des journaux, d'après `JLVI_JOURNAUX_REELS`, qui donne
/// l'un ou l'autre (`…\opti\bench` ou `…\opti\bench\results`).
fn dossiers_du_banc(dossier: &Path) -> (PathBuf, PathBuf) {
    let resultats = dossier.join("results");
    if resultats.join(JOURNAUX_REELS[0].0).is_file() {
        (dossier.to_path_buf(), resultats)
    } else {
        let banc = dossier
            .parent()
            .map_or_else(|| dossier.to_path_buf(), Path::to_path_buf);
        (banc, dossier.to_path_buf())
    }
}

/// Lance `cold-start-check.py` sur un journal, en lecture seule (`-I` isolé, `-B` sans écrire de `.pyc`), depuis le
/// dossier du banc : (code de sortie, message). Seul le nom du journal est cité en cas d'échec.
fn verdict_du_script(python: &Path, banc: &Path, journal: &Path) -> (i32, String) {
    let nom = journal
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let sortie = Command::new(python)
        .args(["-I", "-B", "cold-start-check.py"])
        .arg(journal)
        .current_dir(banc)
        .output()
        .unwrap_or_else(|e| panic!("{nom} : le script n'a pas pu être lancé : {e}"));
    let code = sortie.status.code().unwrap_or(-1);
    assert!(
        [0, 2, 3, 4].contains(&code),
        "{nom} : code inattendu {code} ({})",
        String::from_utf8_lossy(&sortie.stderr).lines().last().unwrap_or("")
    );
    (code, String::from_utf8_lossy(&sortie.stdout).trim_end().to_string())
}

/// Compare un état au verdict du script : le code de sortie, puis le message mot pour mot (ou, si le script dit
/// « unsettled », le démarrage qu'il cite).
fn comparer_au_script(nom: &str, e: &EtatChauffe, code: i32, message: &str) {
    let attendu = message_du_script(e);
    if e.attentes_en_jeu > 0 && e.verdict != VerdictChauffe::Froid {
        assert_eq!(code, 4, "{nom} : le script devait dire « unsettled » ({message})");
        let depart = attendu.strip_prefix("warm: ").unwrap_or(&attendu);
        assert!(message.contains(&format!("(start: {depart})")), "{nom} : {message}");
        return;
    }
    let code_attendu = match e.verdict {
        VerdictChauffe::Chaud => 0,
        VerdictChauffe::Froid => 3,
        VerdictChauffe::Inconnu => 2,
    };
    assert_eq!(
        code, code_attendu,
        "{nom} : verdict {:?}, le script dit {message}",
        e.verdict
    );
    if e.attentes_en_jeu > 0 {
        assert!(message.starts_with(&attendu), "{nom} : {message}");
    } else {
        assert_eq!(message, attendu, "{nom}");
    }
}

/// Les quatre vrais journaux du banc, lus SUR PLACE (jamais copiés), et nos fixtures, chacun comparé au verdict de
/// `cold-start-check.py` lancé en lecture seule. Ne tourne que si `JLVI_JOURNAUX_REELS` donne le dossier du banc ;
/// le Python est `JLVI_PYTHON`, ou `python` trouvé dans le PATH. Sans la variable, le test le dit et passe.
#[test]
fn accord_avec_cold_start_check() {
    let Some(dossier) = std::env::var_os("JLVI_JOURNAUX_REELS") else {
        eprintln!("JLVI_JOURNAUX_REELS absente : accord avec cold-start-check.py non vérifié");
        return;
    };
    let (banc, resultats) = dossiers_du_banc(Path::new(&dossier));
    assert!(
        banc.join("cold-start-check.py").is_file(),
        "cold-start-check.py introuvable"
    );
    let python = std::env::var_os("JLVI_PYTHON").map_or_else(|| PathBuf::from("python"), PathBuf::from);

    for (nom, verdict, motif) in JOURNAUX_REELS {
        let chemin = resultats.join(nom);
        let octets = fs::read(&chemin).unwrap_or_else(|e| panic!("{nom} illisible : {e}"));
        let texte = String::from_utf8_lossy(&octets);
        let e = etat_chauffe(lignes_comme_python(&texte));
        let (code, message) = verdict_du_script(&python, &banc, &chemin);
        eprintln!("{nom} : {:?} ({:?}) · script : {message}", e.verdict, e.motif);
        comparer_au_script(nom, &e, code, &message);
        assert_eq!((e.verdict, e.motif), (*verdict, *motif), "{nom}");
        // Lu comme pendant la partie (lignes complètes), le verdict est le même.
        assert_eq!(etat_chauffe(lignes_completes(&texte)).verdict, *verdict, "{nom}");
    }

    let mut fixtures: Vec<PathBuf> = fs::read_dir(dossier_fixtures())
        .expect("dossier des fixtures")
        .filter_map(|entree| Some(entree.ok()?.path()))
        .filter(|chemin| chemin.extension().is_some_and(|x| x == "log"))
        .collect();
    fixtures.sort();
    for chemin in &fixtures {
        let nom = chemin
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let texte = fs::read_to_string(chemin).expect("fixture");
        let e = etat_chauffe(lignes_comme_python(&texte));
        let (code, message) = verdict_du_script(&python, &banc, chemin);
        comparer_au_script(&nom, &e, code, &message);
    }
}

// ----- lecture au fil de l'eau ------------------------------------------------------------------------------------

#[test]
fn lecture_au_fil_d_un_journal_que_le_jeu_ecrit_encore() {
    let dossier = crate::config::essais::DossierTemporaire::nouveau("lecture-au-fil");
    let chemin = dossier.chemin().join("TEST-20261211-210405.log");
    fs::write(&chemin, b"").unwrap();
    // Le lecteur s'ouvre d'abord : le jeu ouvre ensuite son journal en ajout sans être bloqué.
    let mut lecture = LectureAuFil::ouvrir(&chemin).expect("ouverture en lecture seule");
    let mut jeu = OpenOptions::new()
        .append(true)
        .open(&chemin)
        .expect("le jeu écrit malgré le lecteur");
    assert!(lecture.nouvelles_lignes().unwrap().is_empty());
    jeu.write_all(b"[jlvi:debut] 2026-12-11T20:04:05Z\nannonce listed=830")
        .unwrap();
    // La ligne coupée attend : elle n'est pas lue 830.
    assert_eq!(
        lecture.nouvelles_lignes().unwrap(),
        ["[jlvi:debut] 2026-12-11T20:04:05Z"]
    );
    jeu.write_all(b"42 queued=83042\r\nvide\n\nfin \xff\n").unwrap();
    assert_eq!(
        lecture.nouvelles_lignes().unwrap(),
        ["annonce listed=83042 queued=83042", "vide", "", "fin \u{fffd}"]
    );
    assert!(lecture.nouvelles_lignes().unwrap().is_empty());
    drop(jeu);
    // Le lecteur ne verrouille rien : le fichier se renomme pendant qu'il est ouvert.
    let renomme = dossier.chemin().join("renomme.log");
    fs::rename(&chemin, &renomme).expect("renommage malgré le lecteur");
    drop(lecture);
    assert!(renomme.is_file());
}

#[test]
fn etat_chauffe_d_un_fichier_entier() {
    let chemin = dossier_fixtures().join("chaud.log");
    assert_eq!(etat_chauffe_du_fichier(&chemin).unwrap(), etat_fixture("chaud.log"));
    assert_eq!(
        etat_chauffe_du_fichier(&dossier_fixtures().join("coupe-dans-l-annonce.log")).unwrap(),
        etat_fixture("coupe-dans-l-annonce.log")
    );
    assert!(etat_chauffe_du_fichier(&dossier_fixtures().join("absent.log")).is_err());
}

/// Revue M8 : un journal démesuré (fichier creux de 300 Mo : rien n'est écrit sur le disque) n'est lu que sur ses
/// premiers octets, par morceaux, mémoire bornée : la chauffe se décide au début de la partie. Une ligne écrite à
/// 200 Mo n'est pas lue.
#[cfg(windows)]
#[test]
fn etat_chauffe_d_un_journal_demesure_lu_au_debut_seulement() {
    const MO: u64 = 1024 * 1024;
    let dossier = crate::config::essais::DossierTemporaire::nouveau("chauffe-demesuree");
    let chemin = dossier.chemin().join("G7-20261211-120000.log");
    let debut = format!(
        "{}\n{}\n",
        ligne_annonce("2026-12-11T12:00:00.000000", "1000"),
        ligne_fps("2026-12-11T12:00:10.000000", "600")
    );
    let loin = format!("\n{}\n", ligne_fps("2026-12-11T12:00:20.000000", "0"));
    crate::config::essais::fichier_creux(&chemin, 300 * MO, &[(0, debut.as_bytes()), (200 * MO, loin.as_bytes())]);
    let etat = etat_chauffe_du_fichier(&chemin).unwrap();
    assert_eq!(etat.file_annoncee, Some(1000));
    assert_eq!(etat.restants, Some(600));
    assert_eq!(etat.tous_faits_apres_s, None, "ligne lue au-delà de la limite");
}
