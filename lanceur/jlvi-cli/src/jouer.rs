//! Commandes `essai` et `jouer` : vérifier, préparer, lancer et suivre une partie.
//!
//! Déroulement de `jouer` :
//! 0. **Rattrapage** des parties restées sans bilan (console fermée pendant une partie précédente) : leur bilan est
//!    fait et ajouté une seule fois à `parties.csv` (module `rattrapage`). Un échec est signalé sans arrêter `jouer`.
//! 1. **Gardes** ([`gardes::decider`] sur le relevé du [`Systeme`]) : chaque verdict est affiché avec son statut. Un
//!    refus arrête tout (code 3), sauf celui des shaders avec `--jouer-quand-meme` et celui de la mémoire vidéo avec
//!    `--memoire-video-quand-meme` ([`gardes::Confirmation`]). Pour jouer, l'exe et tous les exe et DLL du paquet sont
//!    d'abord ouverts **une fois**, verrouillés en écriture et hachés en entier sans cache ([`binaires::verrouiller`]) :
//!    l'empreinte de l'exe et la comparaison à l'enregistrement du paquet portent sur ces fichiers
//!    ([`gardes::retenir_le_paquet_verrouille`]), gardés ouverts jusqu'à la création du processus.
//! 2. **Lancement préparé** par [`environnement::construire`] : variables, arguments, dossier de travail, avec les
//!    chemins finals vérifiés par les gardes (copie, cache, dossier de travail, dossier du paquet) ; un refus (code
//!    tiers, chemin DLSS hors du paquet, option inconnue…) arrête tout. Jouer exige l'empreinte complète de l'exe
//!    (`sha256`), et le verrou de partie ([`VerrouPartie`]), tenu jusqu'au bilan : une seule partie à la fois, par la
//!    fenêtre comme par la ligne de commande.
//! 3. **Copie des sauvegardes** : pas de dossier `.partiel` à côté (copie inachevée), marque de famille compatible
//!    ([`profils::verifier_famille_copie`]), puis un instantané dans `copies-de-securite` si la copie est sous la
//!    racine de JLVI ; les [`INSTANTANES_GARDES`] derniers sont gardés. Une copie **sans marque** (faite avant JLVI)
//!    suit cette règle :
//!    - d'abord, en lecture seule, elle doit avoir la forme d'une copie des sauvegardes de ce jeu
//!      ([`profils::verifier_forme_copie`] : un vrai dossier, ni lien ni jonction, avec le dossier du titre
//!      `7952987A`). Sinon c'est un refus (code 3) : rien n'est écrit, ni dans la copie ni dans `copies-de-securite`,
//!      et rien n'est lancé. Un dossier de données mal choisi n'est ainsi jamais marqué ;
//!    - puis l'instantané est pris comme pour toute copie : il garde l'état d'avant JLVI ;
//!    - enfin la marque de la famille du paquet du profil est posée ([`profils::marquer_famille_copie`]) : un seul
//!      fichier, `.jlvi-famille`, écrit de façon atomique (fichier temporaire puis renommage). Aucun fichier de
//!      sauvegarde n'est ouvert en écriture, déplacé ni supprimé. Une marque impossible à écrire arrête tout (code 1)
//!      avant le lancement. Les parties suivantes trouvent la copie marquée : un paquet d'une autre famille est alors
//!      refusé, comme pour une copie importée par `importer-sauvegardes`.
//! 4. **Surveillance** du jeu, du paquet et du dossier de travail ([`Surveillance::avant_partie`]), avec les relevés de
//!    référence de la partie précédente ; le cache, la copie et le dossier de travail rangés dans le paquet en sont
//!    exclus (ils changent à chaque partie).
//! 5. **Lancement** ([`lancement::lancer`]) de l'exe verrouillé, par son chemin final, juste après une nouvelle
//!    vérification des dossiers ([`gardes::reverifier_dossiers`] : une jonction redirigée depuis les gardes est
//!    refusée), avec l'en-tête du journal, puis attente de la fin : code de sortie et diagnostic en français. Fermer
//!    la console ne ferme pas le jeu (S11) : la partie sera alors rattrapée à l'étape 0 d'un prochain `jouer`, ou par
//!    `bilan --rattraper`. Pendant la partie, le journal est suivi en lecture seule ([`LectureAuFil`], le jeu n'est ni
//!    gêné ni bloqué, et le rattrapage d'une autre console voit toujours la partie en cours) et l'avancement de la
//!    préparation des shaders est dit au fil de l'eau (« Préparation des shaders : N restants sur M… », puis
//!    « Shaders prêts »), une ligne au plus toutes les 5 s de journal ([`SuiviEnDirect`], jalon 201).
//! 6. **Chauffe** : verdict du démarrage ([`journal::texte_chauffe`]) ; si la partie laisse le paquet chaud (verdict
//!    chaud, ou toute la file refaite), il est noté dans `<racine>\shaders-chauds.json` pour l'empreinte de son exe et
//!    le pilote NVIDIA relevé avant la partie ([`chauffe::MemoireChauffe`], écriture atomique). La garde des shaders
//!    laisse ensuite jouer ce paquet, tant que l'exe et le pilote ne changent pas.
//! 7. **Constat** de la surveillance : une alerte sur le jeu ou le paquet donne le code 5, comme une copie, un cache ou
//!    un dossier de travail dont le chemin final a changé pendant la partie ([`gardes::dossiers_changes`]).
//! 8. **Bilan** du journal ([`bilan::bilan_du_journal`]) et ligne de `parties.csv`, sous le verrou de `parties.csv`
//!    et seulement si ce journal n'y est pas déjà ([`VerrouHistorique::ajouter_une_fois`]).
//! 9. **Synchro F10** ([`synchro_f10::synchroniser`]) : pour une couche qui la connaît (relevé de son exe,
//!    [`fonctions_couche::relever`]), JLVI a posé `LARP_LAUNCHER_SYNC=1` et `LARP_F10_SYNC_PATH` vers
//!    `<racine>\f10-sync\<PROFIL>.json` ; les variables des réglages changés en jeu y sont lues, reportées dans le
//!    profil (instantané, refus de la page Paramètres) et dites, puis le fichier est mis de côté. Un fichier resté
//!    d'une partie dont JLVI n'a pas vu la fin est traité à l'étape 0, avant les gardes, comme les lettres que la
//!    couche lirait échangées deux fois ([`touches::corriger_double_echange`]).
//!
//! L'en-tête du journal donne le profil, le paquet, l'empreinte de l'exe, le préréglage et « shaders prêts » (d'après
//! la garde des shaders : un paquet mémorisé chaud compte comme prêt) : de quoi refaire la ligne de `parties.csv` si
//! la console est fermée avant la fin. `jlvi.log` reçoit les refus, le lancement, la fin, la mémoire de la chauffe,
//! les alertes, les copies marquées et les rattrapages. `essai` fait les étapes 1 et 2 et montre ce qui serait lancé,
//! sans rien lancer ni écrire (pas de rattrapage).

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use jlvi_core::bilan::{self, InfosPartie, VerrouHistorique};
use jlvi_core::binaires::{self, PaquetDuProfil, PaquetVerrouille};
use jlvi_core::chauffe::{self, MemoireChauffe, PaquetChaud, SuiviEnDirect};
use jlvi_core::chemins::{self, CheminFinal, Rapport};
use jlvi_core::config::{self, Config};
use jlvi_core::edition::Edition;
use jlvi_core::empreintes::{self, CacheEmpreintes};
use jlvi_core::environnement::{self, CheminsFinals, Contexte, Lancement, Origine, PaquetLancement, ProfilLancement};
use jlvi_core::fonctions_couche;
use jlvi_core::gardes::{self, Confirmation, EtatPc, Garde, Statut, Verifications};
use jlvi_core::journal::{self, EtatChauffe, Horodatage, LectureAuFil};
use jlvi_core::lancement::{self, Demande, Fin};
use jlvi_core::mods;
use jlvi_core::profils::{self, EtatCopie, Famille, Profil};
use jlvi_core::rapport_probleme;
use jlvi_core::sans_echec;
use jlvi_core::sauvegardes;
use jlvi_core::surveillance::{self, Cible, Releve, Surveillance, Zone};
use jlvi_core::synchro_f10;
use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::touches;
use jlvi_core::verrou::VerrouPartie;

use crate::analyse::OptionsJouer;
use crate::commandes::{afficher_bilan, entier, nom_du_prereglage};
use crate::{
    Arret, CODE_DOSSIERS_MODIFIES, CODE_ERREUR, CODE_PARTIE_EN_ERREUR, CODE_REFUS, CODE_SUCCES, DOSSIER_JOURNAUX,
    DOSSIER_SURVEILLANCE, FICHIER_EMPREINTES, FICHIER_HISTORIQUE, INSTANTANES_GARDES, RETRAIT, Sorties, Systeme,
    charger_config, chemin_config, choisir_profil, erreur_ecriture, noter, rattrapage, verifier_ecritures,
};

/// Intervalle entre deux regards sur le jeu et sur son journal pendant la partie.
const INTERVALLE_SUIVI: Duration = Duration::from_millis(500);

/// `essai` et `jouer`.
pub(crate) fn essai_ou_jouer(
    options: &OptionsJouer,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let jlvi_json = chemin_config(config, systeme);
    let config = charger_config(config, systeme)?;
    let profil = choisir_profil(&config, options.profil.as_deref())?;
    // Mode sans échec : une copie prudente du profil, en mémoire seulement ; le fichier du profil n'est jamais écrit.
    let (mut profil, sans_echec) = if options.sans_echec {
        let (copie, changements) = sans_echec::profil_sans_echec(&profil);
        (copie, Some(changements))
    } else {
        (profil, None)
    };
    // Racine et sous-dossiers où le lanceur écrit, vérifiés avant toute écriture (revue M1). Sans dossier du jeu lu,
    // la racine n'a pas pu lui être comparée : un refus n'est alors pas noté dans jlvi.log (la garde des sauvegardes
    // refuse de toute façon de jouer).
    let jeu = profil.dossier_jeu();
    verifier_ecritures(&config, &profil, jeu.as_ref().ok().map(PathBuf::as_path))?;
    let journaux = config.racine.join(DOSSIER_JOURNAUX);
    let journaux_surs = jeu.is_ok().then_some(journaux.as_path());
    let fichier_empreintes = config.racine.join(FICHIER_EMPREINTES);
    let mut empreintes = CacheEmpreintes::charger(&fichier_empreintes);

    if options.essai {
        sorties.ligne(&texte("essai.titre"));
    }
    sorties.ligne(&texte_avec(
        "cli.profil_titre",
        &[("profil", &profil.nom), ("libelle", &profil.libelle)],
    ));
    if let Some(changements) = &sans_echec {
        for ligne in changements.lignes() {
            sorties.ligne(&ligne);
        }
    }

    // 0. Parties restées sans bilan : jamais pendant un essai, qui n'écrit rien, ni sans dossier du jeu lu (racine
    // pas comparée au jeu : le rattrapage attend la partie suivante ou bilan --rattraper).
    if !options.essai
        && let Some(journaux) = journaux_surs
    {
        rattrapage::rattraper(journaux, sorties);
        // 0 bis. Réglages changés en jeu (F10) d'une partie dont JLVI n'a pas vu la fin : reportés avant les gardes, le
        // profil est relu. Puis des lettres que la couche lirait échangées deux fois sont remises.
        if let Some(jlvi_json) = &jlvi_json
            && synchroniser_f10(sorties, jlvi_json, &profil.nom, journaux)
        {
            profil = choisir_profil(&config, Some(&profil.nom))?;
            // Relu après la synchro, le profil reprend sa copie prudente en mode sans échec.
            if options.sans_echec {
                profil = sans_echec::profil_sans_echec(&profil).0;
            }
        }
        corriger_les_lettres(sorties, &config, &profil);
    }

    // 1 et 2 : gardes, puis lancement préparé. Pour jouer, l'exe et les DLL du paquet sont ouverts et hachés une
    // fois, sans cache, et la décision porte sur ces fichiers, gardés ouverts jusqu'au lancement (I2, I3).
    let paquet = PaquetDuProfil::du_profil(&profil, &config.racine);
    let verrouille = (!options.essai).then(|| binaires::verrouiller(&paquet));
    if let Some(verrouille) = &verrouille {
        verrouille.noter_dans(&mut empreintes, &paquet);
    }
    let mut etat = (systeme.relever)(&profil, &config, &mut empreintes);
    if let Some(verrouille) = &verrouille {
        gardes::retenir_le_paquet_verrouille(&profil, &config, &mut etat, verrouille);
    }
    let verifications = gardes::decider(&profil, &config, &etat);
    afficher_verifications(sorties, &verifications);
    let confirmation = verifications
        .jouer_quand_meme_possible()
        .then(|| texte_confirmation(&profil, &etat));
    sorties
        .suivi
        .verifications(&profil, &verifications, confirmation.as_deref());
    let paquet_final = match &verrouille {
        Some(verrouille) => verrouille.racine().cloned(),
        None => chemins::chemin_final(&paquet.dossier).ok(),
    };
    let lancement = match construire_lancement(&profil, &config, &etat, paquet_final.as_ref(), options.sans_echec) {
        Ok(lancement) => lancement,
        Err(raison) => {
            if !options.essai {
                sorties.erreur(&raison);
            }
            return Ok(refuser(
                sorties,
                options,
                &profil,
                &verifications,
                journaux_surs,
                &raison,
            ));
        }
    };
    sorties
        .suivi
        .lancement_prepare(&lancement, &commande_affichee(&lancement.exe, &lancement));
    if !lancement.code_tiers.is_empty() {
        sorties.ligne(&texte_avec(
            "avertissement.code_tiers",
            &[("variable", &lancement.code_tiers.join(", "))],
        ));
    }
    // Variable à risque allumée (`LARP_WEATHER_FIX=1` : perte de la carte graphique), pour `essai` comme pour `jouer`.
    for avertissement in lancement.avertissements_risque() {
        sorties.ligne(&avertissement);
    }
    if options.essai {
        afficher_essai(sorties, &profil, &config, &lancement);
    }
    let confirmations = options.confirmations();
    if !verifications.jouer_permis_avec(&confirmations) {
        let raison = verifications
            .refus_restants(&confirmations)
            .next()
            .map(|verdict| verdict.texte.clone())
            .unwrap_or_default();
        return Ok(refuser(
            sorties,
            options,
            &profil,
            &verifications,
            journaux_surs,
            &raison,
        ));
    }
    // Chaque refus passé par sa confirmation explicite : l'option en tient lieu, et son texte est dit. Pour les
    // shaders, c'est le texte déjà donné à l'interface quand ils sont le seul refus.
    for verdict in verifications.refus() {
        match verdict.garde.confirmation() {
            Some(Confirmation::ShadersPasPrets) => match &confirmation {
                Some(confirmation) => sorties.ligne(confirmation),
                None => sorties.ligne(&texte_confirmation(&profil, &etat)),
            },
            Some(Confirmation::MemoireVideo) => sorties.ligne(&texte("confirmation.memoire_video.texte")),
            None => {}
        }
    }
    let Some(verrouille) = verrouille.filter(|_| !options.essai) else {
        sorties.ligne(&texte("essai.fin"));
        return Ok(CODE_SUCCES);
    };
    // Seize caractères ne suffisent pas à reconnaître l'exe : jouer exige l'empreinte complète (M3).
    if profil.paquet.sha256.is_none() {
        let raison = texte_avec("refus.empreinte_incomplete", &[("profil", &profil.nom)]);
        sorties.erreur(&raison);
        return Ok(refuser(
            sorties,
            options,
            &profil,
            &verifications,
            journaux_surs,
            &raison,
        ));
    }
    // Une seule partie à la fois, quelle que soit la porte de JLVI (M5) : le verrou est tenu jusqu'au bilan.
    let verrou = match VerrouPartie::prendre(systeme.verrou_partie) {
        Ok(verrou) => verrou,
        Err(erreur) => {
            let raison = erreur.message();
            sorties.erreur(&raison);
            return Ok(refuser(
                sorties,
                options,
                &profil,
                &verifications,
                journaux_surs,
                &raison,
            ));
        }
    };
    let Some(exe) = verrouille.exe().map(|exe| exe.chemin_final.chemin().to_path_buf()) else {
        // Impossible après les gardes (exe absent refusé) : on ne lance rien.
        let raison = texte_avec("refus.exe_absent", &[("exe", &lancement.exe.display().to_string())]);
        return Ok(refuser(
            sorties,
            options,
            &profil,
            &verifications,
            journaux_surs,
            &raison,
        ));
    };

    // Mode diagnostic (lanceur 0.4.0) : le dossier des plantages du profil est créé, et dit ; mods actifs, comptés.
    if environnement::en_mode_diagnostic(&lancement) {
        match rapport_probleme::preparer_dossier_diagnostic(&config.racine, &profil.nom) {
            Ok(dossier) => sorties.ligne(&texte_avec(
                "diagnostic.mode.partie",
                &[("dossier", &dossier.display().to_string())],
            )),
            Err(raison) => {
                sorties.erreur(&raison);
                return Ok(refuser(
                    sorties,
                    options,
                    &profil,
                    &verifications,
                    journaux_surs,
                    &raison,
                ));
            }
        }
    }
    let hooks = environnement::script_hooks_poses(&lancement);
    if hooks > 0 {
        sorties.ligne(&texte_avec("mods.partie.actifs", &[("nombre", &hooks.to_string())]));
    }

    let partie = Partie {
        profil: &profil,
        config: &config,
        jlvi_json: jlvi_json.as_deref(),
        etat: &etat,
        lancement: &lancement,
        exe,
        journaux: &journaux,
        sha: etat
            .empreinte_exe
            .as_ref()
            .map(empreintes::Empreinte::complete)
            .unwrap_or_default(),
        // Un refus des shaders passé par `--jouer-quand-meme` donne `Some(false)` : le bilan est marqué.
        shaders_prets: shaders_prets(&verifications),
        pilote_nvidia: etat.pilote_nvidia.clone(),
        sans_echec: options.sans_echec,
    };
    partie.jouer(sorties, &empreintes, &fichier_empreintes, verrouille, &verrou)
}

/// Affiche la fin d'un refus et le note dans `jlvi.log` (sauf pour un essai, qui n'écrit rien, et sans `journaux` :
/// racine pas comparée au dossier du jeu). Rend le code 3.
fn refuser(
    sorties: &mut Sorties<'_>,
    options: &OptionsJouer,
    profil: &Profil,
    verifications: &Verifications,
    journaux: Option<&Path>,
    raison: &str,
) -> u8 {
    sorties.suivi.refus(raison);
    // Ce qu'une option donnée ne peut pas passer, et l'option qui suffirait.
    let confirmations = options.confirmations();
    let suffirait = |garde| verifications.seule_garde_restante(garde, &confirmations);
    if options.quand_meme && !suffirait(Garde::Shaders) {
        sorties.ligne(&texte("cli.quand_meme_impossible"));
    } else if !options.quand_meme && suffirait(Garde::Shaders) {
        sorties.ligne(&texte("cli.quand_meme_possible"));
    }
    let refus_memoire_video = verifications
        .refus()
        .any(|verdict| verdict.garde == Garde::MemoireVideo);
    if options.memoire_video_quand_meme && !suffirait(Garde::MemoireVideo) {
        sorties.ligne(&texte("cli.memoire_video_quand_meme_impossible"));
    } else if !options.memoire_video_quand_meme && refus_memoire_video {
        sorties.ligne(&texte("cli.memoire_video_quand_meme_possible"));
    }
    let copie_absente = verifications
        .refus()
        .any(|verdict| verdict.garde == Garde::Sauvegardes && verdict.cle == "refus.dossier_absent");
    if copie_absente {
        sorties.ligne(&texte_avec("cli.conseil_importer", &[("profil", &profil.nom)]));
    }
    if options.essai {
        sorties.ligne(&texte_avec("essai.arret_ici", &[("raison", raison)]));
        sorties.ligne(&texte("essai.fin"));
    } else {
        if let Some(journaux) = journaux {
            let action = texte_avec("journal.action.refus", &[("profil", &profil.nom), ("raison", raison)]);
            noter(sorties, journaux, &action);
        }
        sorties.erreur(&texte("cli.jouer_refuse"));
    }
    CODE_REFUS
}

/// Liste des vérifications : `[statut] texte`, et l'explication en retrait sous un refus ou un avertissement.
fn afficher_verifications(sorties: &mut Sorties<'_>, verifications: &Verifications) {
    sorties.ligne(&texte("verif.titre"));
    for verdict in &verifications.verdicts {
        sorties.detail(&format!("[{}] {}", verdict.statut.libelle(), verdict.texte));
        if verdict.statut != Statut::Permis
            && let Some(aide) = &verdict.aide
        {
            sorties.detail(&format!("{RETRAIT}{RETRAIT}{aide}"));
        }
    }
}

/// Ce que montre l'essai à blanc : variables (les ajouts de JLVI marqués), variables héritées effacées, ligne de
/// commande, dossier de travail et journal prévu.
fn afficher_essai(sorties: &mut Sorties<'_>, profil: &Profil, config: &Config, lancement: &Lancement) {
    sorties.ligne(&texte("essai.variables"));
    for variable in &lancement.variables {
        let ligne = match variable.origine {
            Origine::Jlvi => texte_avec(
                "cli.variable_ajoutee",
                &[("variable", &variable.nom), ("valeur", &variable.valeur)],
            ),
            Origine::Profil | Origine::Reglage => format!("{}={}", variable.nom, variable.valeur),
        };
        sorties.detail(&ligne);
    }
    if !lancement.effacees.is_empty() {
        let effacees: Vec<String> = lancement
            .effacees
            .iter()
            .map(|nom| nom.to_string_lossy().into_owned())
            .collect();
        sorties.ligne(&texte_avec(
            "cli.variables_effacees",
            &[("liste", &effacees.join(", "))],
        ));
    }
    sorties.ligne(&texte_avec(
        "essai.commande",
        &[("commande", &commande_affichee(&lancement.exe, lancement))],
    ));
    sorties.ligne(&texte_avec(
        "essai.dossier_travail",
        &[("dossier", &lancement.dossier_de_travail.display().to_string())],
    ));
    let journaux = config.racine.join(DOSSIER_JOURNAUX);
    if let Ok(prevu) = journal::prochain_journal_partie(&journaux, profil.prefixe(), Horodatage::maintenant()) {
        sorties.ligne(&texte_avec(
            "essai.journal",
            &[("journal", &prevu.display().to_string())],
        ));
    }
}

/// Exe et arguments sur une ligne, pour l'affichage et l'en-tête du journal : le lancement passe les arguments tels
/// quels (S12).
fn commande_affichee(exe: &Path, lancement: &Lancement) -> String {
    let exe = exe.display().to_string();
    let exe = if exe.contains([' ', '\t']) {
        format!("\"{exe}\"")
    } else {
        exe
    };
    let arguments = lancement.ligne_de_commande();
    if arguments.is_empty() {
        exe
    } else {
        format!("{exe} {arguments}")
    }
}

/// Confirmation de « Jouer quand même » : l'option `--jouer-quand-meme` en tient lieu.
fn texte_confirmation(profil: &Profil, etat: &EtatPc) -> String {
    let (pipelines, seuil) = match &etat.shaders {
        Ok(shaders) => (shaders.pipelines, shaders.seuil),
        Err(_) => (0, profil.seuil_pipelines()),
    };
    texte_avec(
        "confirmation.jouer_quand_meme.texte",
        &[("pipelines", &entier(pipelines)), ("seuil", &entier(seuil))],
    )
}

/// Colonne `shaders_prets` de `parties.csv`, d'après la garde des shaders (assez de pipelines, ou paquet mémorisé
/// chaud pour ce pilote) : inconnue quand le profil désactive le contrôle.
fn shaders_prets(verifications: &Verifications) -> Option<bool> {
    match verifications.verdict(Garde::Shaders) {
        Some(verdict) if verdict.cle == "verif.shaders_sans_controle" => None,
        Some(verdict) => Some(verdict.statut == Statut::Permis),
        None => Some(false),
    }
}

/// Variables, arguments et dossier de travail du profil ([`environnement::construire`]), avec l'environnement de
/// `jlvi-launcher.exe` comme environnement hérité.
///
/// La couche reçoit les chemins finals que les gardes ont vérifiés (I1) : copie, cache et dossier de travail de
/// l'état relevé, et dossier du paquet `paquet_final` ; si l'un d'eux manque (refusé par une garde), les chemins du
/// profil sont montrés tels quels, et les gardes refusent de jouer. Un chemin DLSS, FSR ou Streamline est du code
/// tiers si son chemin final ne mène pas dans le dossier du paquet (I3).
///
/// Si le profil a ses touches propres (`<racine>\touches\<PROFIL>.ini`, [`touches::fichier_pour_lancement`]),
/// `LARP_MNK_BINDINGS` pointe vers leur chemin final ; un fichier de touches qui serait un lien est un refus.
///
/// En mode sans échec (`sans_echec`), les réglages de la machine ne sont pas ajoutés : ils pourraient remettre ce que
/// le mode coupe (génération d'images…).
fn construire_lancement(
    profil: &Profil,
    config: &Config,
    etat: &EtatPc,
    paquet_final: Option<&CheminFinal>,
    sans_echec: bool,
) -> Result<Lancement, String> {
    let vue = ProfilLancement {
        nom: profil.nom.clone(),
        paquet: PaquetLancement {
            dossier: profil.paquet.dossier.clone(),
            exe: profil.paquet.exe.clone(),
            famille: profil.paquet.famille.nom().to_owned(),
            options_connues: profil.paquet.options_connues.clone().unwrap_or_default(),
        },
        jeu: profil.jeu.clone(),
        donnees: profil.donnees.clone(),
        cache: profil.cache.clone(),
        dossier_de_travail: profil.dossier_de_travail.clone(),
        variables: profil.variables.clone(),
        arguments: profil.arguments.clone(),
        code_tiers: profil.avec_code_tiers(),
    };
    let racine = config.racine.display().to_string();
    let jeu_lu = etat.jeu.as_ref().ok().map(|jeu| jeu.display().to_string());
    // Réglages de la machine (`jlvi.json`, écrits par `configurer`) : seulement les variables connues du paquet que le
    // profil ne pose pas lui-même, jamais une variable tenue par JLVI ni de code tiers.
    let reglages = if sans_echec {
        Vec::new()
    } else {
        environnement::reglages_de_la_machine(&vue, &config.reglages)
    };
    let herite: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    let touches = touches::fichier_pour_lancement(&config.racine, &profil.nom).map_err(|echec| echec.message)?;
    // Ce que l'exe de la couche sait lire (champ de vision, synchro F10), relevé en lecture seule : JLVI ne pose ses
    // variables qu'à une couche qui les lit.
    let exe = match paquet_final {
        Some(paquet) => paquet.chemin().join(&profil.paquet.exe),
        None => gardes::exe_du_paquet(profil),
    };
    let fonctions = fonctions_couche::relever(&exe);
    // Mode diagnostic de jlvi.json (éteint par défaut) : plantages et minidumps dans le dossier du profil.
    let diagnostic = config
        .mode_diagnostic
        .then(|| rapport_probleme::dossier_diagnostic(&config.racine, &profil.nom).display().to_string());
    // Mods activés dans la page Mods ; aucun en mode sans échec, qui coupe tout ce qui n'est pas indispensable.
    let hooks = if sans_echec {
        mods::HooksPartie::default()
    } else {
        mods::pour_lancement(&config.racine, &profil.nom)?
    };
    let finals = match (paquet_final, &etat.donnees, &etat.cache, &etat.travail) {
        (Some(paquet), Ok(donnees), Ok(cache), Ok(travail)) => Some(CheminsFinals {
            paquet: paquet.texte(),
            donnees: donnees.texte(),
            cache: cache.texte(),
            travail: travail.texte(),
        }),
        _ => None,
    };
    let dans_le_paquet = |valeur: &str| -> bool {
        let (Some(paquet), Ok(chemin)) = (paquet_final, chemins::chemin_final_au_mieux(Path::new(valeur))) else {
            return false;
        };
        matches!(chemin.rapport(paquet), Some(Rapport::Egal | Rapport::Dedans))
    };
    environnement::construire(
        &vue,
        &Contexte {
            racine: &racine,
            jeu_lu: jeu_lu.as_deref(),
            reglages: &reglages,
            herite: &herite,
            finals,
            dans_le_paquet: Some(&dans_le_paquet),
            touches: touches.as_ref().map(CheminFinal::texte),
            fonctions,
            diagnostic: diagnostic.as_deref(),
            script_hooks: &hooks.chemins,
        },
    )
    .map_err(|refus| refus.message())
}

/// Réglages changés en jeu (menu F10) du profil : lus, reportés dans le profil, dits, et notés dans `jlvi.log` quand le
/// profil a changé ([`synchro_f10::synchroniser`]). Rend vrai si le profil a changé. Rien sans fichier de la synchro.
fn synchroniser_f10(sorties: &mut Sorties<'_>, jlvi_json: &Path, profil: &str, journaux: &Path) -> bool {
    let Ok(mut edition) = Edition::ouvrir(jlvi_json) else {
        return false;
    };
    let Some(rapport) = synchro_f10::synchroniser(&mut edition, profil) else {
        return false;
    };
    for ligne in rapport.lignes() {
        sorties.ligne(&ligne);
    }
    sorties.suivi.synchro_f10(&rapport);
    if rapport.profil_modifie() {
        let nombre = rapport.posees.len() + rapport.retirees.len();
        let action = texte_avec(
            "journal.action.synchro_f10",
            &[("profil", &rapport.profil), ("nombre", &nombre.to_string())],
        );
        noter(sorties, journaux, &action);
    }
    rapport.profil_modifie()
}

/// La couche lirait par position des lettres que « Adapter les lettres » a échangées (le menu F10 a pu changer le
/// mode) : elles sont remises comme sur un clavier QWERTY avant la partie ([`touches::corriger_double_echange`]).
fn corriger_les_lettres(sorties: &mut Sorties<'_>, config: &Config, profil: &Profil) {
    let jeu = profil.dossier_jeu().ok();
    let proteges = gardes::proteges_des_donnees(profil, config, jeu.as_deref());
    let ecriture = touches::Ecriture {
        racine: &config.racine,
        profil,
        proteges: &proteges,
    };
    match touches::corriger_double_echange(&ecriture) {
        Ok(Some(compte)) => sorties.ligne(&compte.message),
        Ok(None) => {}
        Err(echec) => sorties.erreur(&echec.message),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// La partie
// ---------------------------------------------------------------------------------------------------------------

/// Une partie dont toutes les gardes sont passées.
struct Partie<'a> {
    profil: &'a Profil,
    config: &'a Config,
    /// `jlvi.json`, pour reporter dans le profil les réglages changés en jeu (synchro F10).
    jlvi_json: Option<&'a Path>,
    /// État relevé par les gardes : les chemins finals donnés à la couche, vérifiés de nouveau avant et après.
    etat: &'a EtatPc,
    lancement: &'a Lancement,
    /// Chemin final de l'exe verrouillé, celui qui est lancé.
    exe: PathBuf,
    journaux: &'a Path,
    /// Empreinte SHA-256 complète de l'exe, vérifiée par la garde S10.
    sha: String,
    /// Colonne `shaders_prets` de `parties.csv`.
    shaders_prets: Option<bool>,
    /// Version du pilote NVIDIA relevée avant la partie : la chauffe est mémorisée pour elle.
    pilote_nvidia: Option<String>,
    /// Partie en mode sans échec : notée dans l'en-tête du journal, et son bilan n'entre pas dans `parties.csv`.
    sans_echec: bool,
}

impl Partie<'_> {
    /// Joue la partie. `paquet` (exe et DLL verrouillés) est rendu juste après la création du processus ; `verrou`
    /// (une seule partie à la fois) reste tenu par l'appelant jusqu'à la fin.
    fn jouer(
        &self,
        sorties: &mut Sorties<'_>,
        empreintes: &CacheEmpreintes,
        fichier_empreintes: &Path,
        paquet: PaquetVerrouille,
        verrou: &VerrouPartie,
    ) -> Result<u8, Arret> {
        let profil = self.profil;
        let lancement = self.lancement;

        // 3. Copie des sauvegardes.
        if let Err(arret) = self.preparer_copie(sorties) {
            let action = texte_avec(
                "journal.action.refus",
                &[("profil", &profil.nom), ("raison", &arret.message)],
            );
            noter(sorties, self.journaux, &action);
            return Err(arret);
        }
        // Dossier de travail du processus, et dossier des journaux avant d'y garder le cache des empreintes.
        for dossier in [lancement.dossier_de_travail.as_path(), self.journaux] {
            fs::create_dir_all(dossier).map_err(|erreur| Arret::erreur(erreur_ecriture(dossier, &erreur)))?;
        }
        // Dossier où la couche écrira les changements du menu F10 : sous la racine, ni lien ni jonction.
        if lancement.variables.iter().any(|v| v.nom == "LARP_F10_SYNC_PATH") {
            let jeu = profil.dossier_jeu().ok();
            gardes::proteges_des_donnees(profil, self.config, jeu.as_deref())
                .verifier_racine(&profil.nom, &self.config.racine, &[synchro_f10::DOSSIER])
                .map_err(|refus| Arret::refus(refus.message))?;
            let dossier = self.config.racine.join(synchro_f10::DOSSIER);
            fs::create_dir_all(&dossier).map_err(|erreur| Arret::erreur(erreur_ecriture(&dossier, &erreur)))?;
        }
        if let Err(erreur) = empreintes.enregistrer(fichier_empreintes) {
            sorties.erreur(&erreur.message());
        }

        // 4. Surveillance.
        let surveillance = self.surveiller_avant(sorties);

        // 5. Lancement, puis attente de la fin. Les dossiers sont vérifiés de nouveau juste avant : la couche reçoit
        // les chemins finals relevés par les gardes, et une jonction qui mène ailleurs depuis est refusée (I1).
        let demande = self.demande()?;
        if let Err(refus) = gardes::reverifier_dossiers(profil, self.config, self.etat) {
            let action = texte_avec(
                "journal.action.refus",
                &[("profil", &profil.nom), ("raison", &refus.message)],
            );
            noter(sorties, self.journaux, &action);
            return Err(Arret::refus(refus.message));
        }
        sorties.ligne(&texte_avec("partie.lancement", &[("profil", &profil.nom)]));
        let lancee = lancement::lancer(&demande);
        // Le processus existe (ou n'a pas pu être créé) : l'exe et les DLL vérifiés sont rendus.
        drop(paquet);
        let partie = lancee.map_err(|erreur| {
            let message = erreur.to_string();
            let action = texte_avec("journal.action.refus", &[("profil", &profil.nom), ("raison", &message)]);
            noter(sorties, self.journaux, &action);
            Arret::erreur(message)
        })?;
        let journal = partie.journal().to_path_buf();
        let journal_texte = journal.display().to_string();
        sorties.suivi.partie_lancee(partie.pid(), &journal);
        sorties.ligne(&texte_avec(
            "cli.partie_lancee",
            &[("pid", &partie.pid().to_string()), ("journal", &journal_texte)],
        ));
        if self.shaders_prets == Some(false) {
            sorties.ligne(&texte("avertissement.shaders_quand_meme"));
        }
        let nom_journal = journal
            .file_name()
            .map(|nom| nom.to_string_lossy().into_owned())
            .unwrap_or_default();
        let action = texte_avec(
            "journal.action.lancement",
            &[("profil", &profil.nom), ("journal", &nom_journal)],
        );
        noter(sorties, self.journaux, &action);
        let (fin, chauffe) = suivre_la_partie(sorties, partie, &journal).map_err(|erreur| {
            Arret::erreur(texte_avec(
                "cli.fin_illisible",
                &[("detail", &erreur.to_string()), ("journal", &journal_texte)],
            ))
        })?;
        sorties.suivi.partie_terminee(&fin);
        let code = lancement::code_affiche(fin.code);
        sorties.ligne(&texte_avec("partie.terminee", &[("code", &code)]));
        for ligne in &fin.diagnostic.lignes {
            sorties.detail(ligne);
        }
        let action = texte_avec("journal.action.fin", &[("profil", &profil.nom), ("code", &code)]);
        noter(sorties, self.journaux, &action);

        // 6. Chauffe des shaders : verdict, et mémoire du paquet chaud.
        if let Some(chauffe) = &chauffe {
            self.retenir_la_chauffe(sorties, chauffe, &nom_journal, verrou);
        }

        // 7. Constat de la surveillance et des chemins finals, 8. bilan.
        let dossiers_modifies = surveillance.is_some_and(|surveillance| self.constater(sorties, &surveillance));
        let chemins_changes = self.constater_les_chemins(sorties);
        let dossiers_modifies = dossiers_modifies || chemins_changes;
        let bilan_fait = self.faire_bilan(sorties, &fin);

        // 9. Réglages changés en jeu (menu F10) : reportés dans le profil, le fichier mis de côté.
        if let Some(jlvi_json) = self.jlvi_json {
            synchroniser_f10(sorties, jlvi_json, &profil.nom, self.journaux);
        }
        Ok(if dossiers_modifies {
            CODE_DOSSIERS_MODIFIES
        } else if fin.code != 0 {
            CODE_PARTIE_EN_ERREUR
        } else if !bilan_fait {
            CODE_ERREUR
        } else {
            CODE_SUCCES
        })
    }

    /// Dit le verdict de la chauffe, puis note le paquet chaud dans la mémoire de la chauffe si la partie l'a laissé
    /// chaud ([`chauffe::chauffe_acquise`] : verdict chaud, ou toute la file des pipelines à refaire faite), pour
    /// l'empreinte de son exe et le pilote NVIDIA relevé avant la partie. Rien n'est dit d'un journal qui n'annonce
    /// aucune file : ce n'est pas un démarrage de la couche.
    ///
    /// `shaders-chauds.json` est relu puis réécrit (écriture atomique) sous le verrou de partie : deux parties ne le
    /// réécrivent jamais en même temps (M6).
    fn retenir_la_chauffe(
        &self,
        sorties: &mut Sorties<'_>,
        etat: &EtatChauffe,
        nom_journal: &str,
        _verrou: &VerrouPartie,
    ) {
        if etat.file_annoncee.is_none() || self.sha.is_empty() {
            return;
        }
        sorties.ligne(&journal::texte_chauffe(etat));
        if !chauffe::chauffe_acquise(etat) {
            sorties.ligne(&texte("cli.chauffe.non_memorisee"));
            return;
        }
        let Some(pilote) = self.pilote_nvidia.as_deref() else {
            sorties.ligne(&texte("cli.chauffe.pilote_inconnu"));
            return;
        };
        let fichier = self.config.racine.join(chauffe::FICHIER_MEMOIRE);
        let mut memoire = match MemoireChauffe::charger(&fichier) {
            Ok(memoire) => memoire,
            // Un fichier qui ne s'ouvre pas (verrou passager…) est gardé tel quel : les autres paquets y restent.
            Err(erreur) if erreur.cle() == "erreur.lecture" => {
                sorties.erreur(&erreur.texte());
                return;
            }
            // Un contenu invalide est remplacé : la garde des shaders l'ignore déjà.
            Err(_) => MemoireChauffe::default(),
        };
        memoire.noter(PaquetChaud::de_la_partie(
            &self.sha,
            &gardes::exe_du_paquet(self.profil),
            pilote,
            &self.profil.nom,
            nom_journal,
            etat,
        ));
        if let Err(erreur) = memoire.enregistrer(&fichier) {
            sorties.erreur(&erreur.texte());
            return;
        }
        sorties.ligne(&texte_avec(
            "cli.chauffe.memorisee",
            &[("pilote", pilote), ("fichier", &fichier.display().to_string())],
        ));
        let sha = self.sha.get(..empreintes::LONGUEUR_ABREGEE).unwrap_or(&self.sha);
        let action = texte_avec(
            "journal.action.chauffe",
            &[("profil", &self.profil.nom), ("pilote", pilote), ("sha", sha)],
        );
        noter(sorties, self.journaux, &action);
    }

    /// Copie achevée et de la bonne famille, puis instantané. Une copie sans marque de famille (faite avant JLVI)
    /// doit d'abord avoir la forme d'une copie de ce jeu (sinon refus, rien n'est écrit) ; elle est marquée pour la
    /// famille du paquet après l'instantané, qui garde ainsi son état d'avant JLVI (règle en tête du module).
    fn preparer_copie(&self, sorties: &mut Sorties<'_>) -> Result<(), Arret> {
        let donnees = &self.lancement.donnees;
        if sauvegardes::chemin_partiel(donnees).exists() {
            return Err(Arret::refus(texte_avec(
                "refus.copie_inachevee",
                &[("chemin", &donnees.display().to_string())],
            )));
        }
        let etat =
            profils::verifier_famille_copie(self.profil, donnees).map_err(|erreur| Arret::refus(erreur.texte()))?;
        if etat == EtatCopie::NonMarquee {
            profils::verifier_forme_copie(donnees).map_err(|erreur| Arret::refus(erreur.texte()))?;
        }
        self.prendre_instantane(sorties)?;
        if etat == EtatCopie::NonMarquee {
            let famille = self.profil.paquet.famille;
            profils::marquer_famille_copie(donnees, famille).map_err(|erreur| Arret::erreur(erreur.texte()))?;
            let dossier = donnees.display().to_string();
            sorties.ligne(&texte_avec(
                "cli.copie_ancienne_marquee",
                &[("dossier", &dossier), ("famille", famille.nom())],
            ));
            let action = texte_avec(
                "journal.action.marque_famille",
                &[("chemin", &dossier), ("famille", famille.nom())],
            );
            noter(sorties, self.journaux, &action);
        }
        Ok(())
    }

    /// Instantané de la copie dans `<racine>\copies-de-securite`, si elle est sous la racine ; puis les instantanés
    /// les plus anciens au-delà de [`INSTANTANES_GARDES`] sont retirés (seule suppression de `jlvi-launcher.exe`, par
    /// [`sauvegardes::supprimer_instantane`] et ses garde-fous, règle S8).
    fn prendre_instantane(&self, sorties: &mut Sorties<'_>) -> Result<(), Arret> {
        let racine = &self.config.racine;
        let donnees = &self.lancement.donnees;
        let sous_la_racine = match (chemins::chemin_final(donnees), chemins::chemin_final(racine)) {
            (Ok(copie), Ok(racine)) => copie.est_dans(&racine),
            _ => false,
        };
        if !sous_la_racine {
            sorties.ligne(&texte_avec(
                "cli.instantane_hors_racine",
                &[("dossier", &donnees.display().to_string())],
            ));
            return Ok(());
        }
        let maintenant = Horodatage::maintenant().pour_nom_de_fichier();
        let horodatage = sauvegardes::Horodatage::depuis_texte(&maintenant)
            .ok_or_else(|| Arret::erreur(texte_avec("erreur.interne", &[("detail", &maintenant)])))?;
        let nom = &self.profil.nom;
        let instantane = sauvegardes::prendre_instantane(racine, nom, donnees, horodatage)
            .map_err(|erreur| Arret::erreur(erreur.message()))?;
        sorties.ligne(&texte_avec(
            "instantanes.pris",
            &[("dossier", &instantane.dossier.display().to_string())],
        ));
        let instantanes = match sauvegardes::lister_instantanes(racine, nom) {
            Ok(instantanes) => instantanes,
            Err(erreur) => {
                sorties.erreur(&erreur.message());
                return Ok(());
            }
        };
        let en_trop = instantanes.len().saturating_sub(INSTANTANES_GARDES);
        let mut retires = 0u64;
        for ancien in &instantanes[..en_trop] {
            match sauvegardes::supprimer_instantane(racine, &ancien.dossier) {
                Ok(()) => retires += 1,
                Err(erreur) => sorties.erreur(&erreur.message()),
            }
        }
        if retires > 0 {
            sorties.ligne(&texte_avec("cli.instantanes_retires", &[("nombre", &entier(retires))]));
        }
        Ok(())
    }

    /// Dossiers surveillés : le jeu, le paquet (sans le cache, la copie ni le dossier de travail qui y seraient
    /// rangés d'après le profil ; avec les exclusions du jeu s'il est aussi le dossier du jeu) et le dossier de travail.
    fn cibles(&self) -> Vec<Cible> {
        let lancement = self.lancement;
        let paquet = PathBuf::from(&self.profil.paquet.dossier);
        let du_profil = &lancement.du_profil;
        let mut ignores: Vec<String> = [&du_profil.cache, &du_profil.donnees, &du_profil.travail]
            .into_iter()
            .filter_map(|dossier| relatif_sous(&paquet, dossier))
            .collect();
        if meme_dossier(&paquet, &lancement.jeu) {
            ignores.extend(surveillance::EXCLUSIONS_JEU.iter().map(|motif| (*motif).to_owned()));
        }
        vec![
            Cible::jeu(lancement.jeu.clone()),
            Cible::paquet(paquet).en_ignorant(ignores),
            Cible::travail(lancement.dossier_de_travail.clone()),
        ]
    }

    /// Relevés d'avant la partie, avec les références gardées de la partie précédente. Un relevé impossible est
    /// signalé : la partie se joue alors sans surveillance.
    fn surveiller_avant(&self, sorties: &mut Sorties<'_>) -> Option<Surveillance> {
        let cibles = self.cibles();
        let references: Vec<Releve> = cibles
            .iter()
            .filter_map(|cible| fs::read_to_string(self.fichier_reference(cible.zone)).ok())
            .filter_map(|json| Releve::depuis_json(&json).ok())
            .collect();
        match Surveillance::avant_partie(cibles, &references, Some(&empreinte_du_contenu)) {
            Ok(surveillance) => Some(surveillance),
            Err(erreur) => {
                sorties.erreur(&texte_avec(
                    "cli.surveillance_impossible",
                    &[("detail", &erreur.to_string())],
                ));
                None
            }
        }
    }

    /// Compare avec l'avant, affiche les alertes, garde les relevés comme références. Vrai si le jeu ou le paquet a
    /// changé (S7).
    fn constater(&self, sorties: &mut Sorties<'_>, surveillance: &Surveillance) -> bool {
        let constat = match surveillance.apres_partie(Some(&empreinte_du_contenu)) {
            Ok(constat) => constat,
            Err(erreur) => {
                sorties.erreur(&texte_avec(
                    "cli.surveillance_impossible",
                    &[("detail", &erreur.to_string())],
                ));
                return false;
            }
        };
        self.garder_references(sorties, &constat.releves);
        let mut rouge = false;
        for alerte in constat.alertes() {
            let statut = if alerte.rouge {
                rouge = true;
                noter(sorties, self.journaux, &alerte.texte);
                texte("cli.statut_alerte")
            } else {
                Statut::Avertissement.libelle()
            };
            sorties.suivi.alerte(&alerte.texte, alerte.rouge);
            sorties.ligne(&format!("[{statut}] {}", alerte.texte));
        }
        if !rouge {
            sorties.ligne(&texte("cli.dossiers_intacts"));
        }
        rouge
    }

    /// Après la partie : la copie, le cache et le dossier de travail mènent-ils encore aux chemins finals donnés à la
    /// couche ? Chaque changement est une alerte (I1). Vrai s'il y en a une.
    fn constater_les_chemins(&self, sorties: &mut Sorties<'_>) -> bool {
        let alertes = gardes::dossiers_changes(self.profil, self.config, self.etat);
        for alerte in &alertes {
            noter(sorties, self.journaux, alerte);
            sorties.ligne(&format!("[{}] {alerte}", texte("cli.statut_alerte")));
        }
        !alertes.is_empty()
    }

    fn fichier_reference(&self, zone: Zone) -> PathBuf {
        let zone = match zone {
            Zone::Jeu => "jeu",
            Zone::Paquet => "paquet",
            Zone::Travail => "travail",
        };
        self.config
            .racine
            .join(DOSSIER_SURVEILLANCE)
            .join(format!("{}-{zone}.json", self.profil.nom))
    }

    fn garder_references(&self, sorties: &mut Sorties<'_>, releves: &[Releve]) {
        for releve in releves {
            let fichier = self.fichier_reference(releve.zone);
            let ecrit = match (releve.en_json(), fichier.parent()) {
                (Ok(json), Some(dossier)) => fs::create_dir_all(dossier)
                    .map_err(|erreur| erreur_ecriture(dossier, &erreur))
                    .and_then(|()| config::ecrire_atomique(&fichier, json.as_bytes()).map_err(|e| e.texte())),
                (Err(erreur), _) => Err(erreur_ecriture(&fichier, &erreur)),
                (Ok(_), None) => Ok(()),
            };
            if let Err(message) = ecrit {
                sorties.erreur(&message);
            }
        }
    }

    /// Demande de lancement : l'en-tête du journal reprend [`entete_de_la_partie`], puis les variables posées, la
    /// ligne de commande et le dossier de travail.
    fn demande(&self) -> Result<Demande, Arret> {
        let profil = self.profil;
        let lancement = self.lancement;
        let nom_journal = journal::nom_journal_partie(profil.prefixe(), Horodatage::maintenant(), 1)
            .map_err(|erreur| Arret::erreur(texte_avec("erreur.interne", &[("detail", &erreur.to_string())])))?;
        let mut entete = entete_de_la_partie(profil, &self.sha, self.shaders_prets);
        if self.sans_echec {
            entete.push(texte("journal.entete.sans_echec"));
        }
        entete.push(texte("journal.entete.variables"));
        entete.extend(
            lancement
                .variables
                .iter()
                .map(|variable| format!("{RETRAIT}{}={}", variable.nom, variable.valeur)),
        );
        entete.push(texte_avec(
            "journal.entete.commande",
            &[("commande", &commande_affichee(&self.exe, lancement))],
        ));
        entete.push(texte_avec(
            "journal.entete.dossier_travail",
            &[("dossier", &lancement.dossier_de_travail.display().to_string())],
        ));
        Ok(Demande {
            exe: self.exe.clone(),
            arguments: lancement.arguments.iter().map(OsString::from).collect(),
            dossier_travail: lancement.dossier_de_travail.clone(),
            environnement: Some(lancement.environnement.clone()),
            dossier_journaux: self.journaux.to_path_buf(),
            nom_journal,
            entete,
            dossier_donnees: Some(lancement.donnees.clone()),
            commande_tas_shaders: (profil.paquet.famille == Famille::Larp)
                .then(|| lancement::commande_tas_shaders_larp(&self.exe)),
        })
    }

    /// Bilan du journal, puis sa ligne dans `parties.csv`, sous le verrou de `parties.csv` et seulement si ce journal
    /// n'y est pas déjà (un rattrapage lancé d'une autre console a pu la faire). Faux si le bilan ou la ligne n'a pas
    /// pu être fait. Une partie sans échec a son bilan, mais pas de ligne : ses images par seconde ne se comparent pas.
    fn faire_bilan(&self, sorties: &mut Sorties<'_>, fin: &Fin) -> bool {
        let journal = fin.journal.display().to_string();
        let resultat = match bilan::bilan_du_journal(&fin.journal) {
            Ok(resultat) => resultat,
            Err(erreur) => {
                sorties.erreur(&erreur.texte(&journal));
                return false;
            }
        };
        sorties.suivi.bilan(&fin.journal, &resultat);
        afficher_bilan(sorties, &journal, &resultat);
        if self.shaders_prets == Some(false) {
            sorties.ligne(&texte("bilan.shaders_non_prets"));
        }
        let historique = self.journaux.join(FICHIER_HISTORIQUE);
        if self.sans_echec {
            sorties.ligne(&texte_avec(
                "bilan.sans_echec_hors_historique",
                &[("fichier", &historique.display().to_string())],
            ));
            return true;
        }
        let infos = InfosPartie {
            profil: self.profil.nom.clone(),
            paquet_sha: self.sha.clone(),
            prereglage: self.profil.prereglage_choisi().nom().to_owned(),
            shaders_prets: self.shaders_prets,
        };
        let ajout = VerrouHistorique::prendre(&historique)
            .and_then(|verrou| verrou.ajouter_une_fois(&journal, &resultat, &infos));
        match ajout {
            Ok(ajout) => {
                let nom = bilan::nom_de_base(&journal).to_owned();
                rattrapage::afficher_ajout(sorties, &historique, &nom, &ajout);
                true
            }
            Err(erreur) => {
                sorties.erreur(&erreur_ecriture(&historique, &erreur));
                false
            }
        }
    }
}

/// Début de l'en-tête du journal d'une partie : profil, paquet, empreinte SHA-256 complète de l'exe, préréglage (nom
/// affiché) et « shaders prêts » (oui, non, inconnu). Le rattrapage relit le profil, l'empreinte, le préréglage et
/// les shaders prêts pour refaire la ligne de `parties.csv` d'une partie restée sans bilan
/// ([`rattrapage::lire_entete`]).
pub(crate) fn entete_de_la_partie(profil: &Profil, sha: &str, shaders_prets: Option<bool>) -> Vec<String> {
    let shaders = match shaders_prets {
        Some(true) => texte("commun.oui"),
        Some(false) => texte("commun.non"),
        None => texte("commun.inconnu"),
    };
    vec![
        texte_avec("journal.entete.profil", &[("profil", &profil.nom)]),
        texte_avec("journal.entete.paquet", &[("paquet", &profil.paquet.dossier)]),
        texte_avec("journal.entete.empreinte", &[("sha_complet", sha)]),
        texte_avec(
            "journal.entete.prereglage",
            &[("prereglage", &nom_du_prereglage(profil))],
        ),
        texte_avec("journal.entete.shaders_prets", &[("valeur", &shaders)]),
    ]
}

/// Attend la fin du jeu en suivant son journal en lecture seule ([`LectureAuFil`] : le jeu n'est ni gêné ni bloqué),
/// et dit au fil de la partie l'avancement de la préparation des shaders ([`SuiviEnDirect`] : une ligne au plus toutes
/// les 5 s de journal), sur la sortie et au [`crate::Suivi`] de l'interface. Rend la fin et l'état de la chauffe ; si
/// le suivi échoue, la partie continue et l'état est lu dans le journal entier à la fin (`None` s'il ne se lit pas non
/// plus).
fn suivre_la_partie(
    sorties: &mut Sorties<'_>,
    mut partie: lancement::Partie,
    chemin_journal: &Path,
) -> io::Result<(Fin, Option<EtatChauffe>)> {
    let suivi_impossible = |erreur: &io::Error| texte_avec("cli.suivi_impossible", &[("detail", &erreur.to_string())]);
    let mut en_direct = SuiviEnDirect::nouveau();
    let mut lecture = match LectureAuFil::ouvrir(chemin_journal) {
        Ok(lecture) => Some(lecture),
        Err(erreur) => {
            sorties.erreur(&suivi_impossible(&erreur));
            None
        }
    };
    loop {
        // La fin d'abord : la lecture qui suit voit alors toutes les lignes que le jeu a écrites. L'arrêt forcé demandé
        // par l'interface passe par la confirmation de la partie : jamais d'arrêt silencieux, et le journal le note.
        let fin = match partie.fin_si_terminee()? {
            None if sorties.suivi.arret_force_demande() => Some(partie.demander_arret().confirmer()?),
            fin => fin,
        };
        let echec = match lecture.as_mut().map(LectureAuFil::nouvelles_lignes) {
            Some(Ok(lignes)) => {
                for ligne in &lignes {
                    if let Some(avancement) = en_direct.lire(ligne) {
                        sorties.ligne(&avancement);
                        sorties.suivi.chauffe(&avancement, &en_direct.etat());
                    }
                }
                None
            }
            Some(Err(erreur)) => Some(erreur),
            None => None,
        };
        if let Some(erreur) = echec {
            sorties.erreur(&suivi_impossible(&erreur));
            lecture = None;
        }
        if let Some(fin) = fin {
            let chauffe = match lecture {
                Some(_) => Some(en_direct.etat()),
                None => journal::etat_chauffe_du_fichier(chemin_journal).ok(),
            };
            return Ok((fin, chauffe));
        }
        thread::sleep(INTERVALLE_SUIVI);
    }
}

/// SHA-256 complet d'un fichier clé de la surveillance.
fn empreinte_du_contenu(chemin: &Path) -> io::Result<String> {
    empreintes::empreinte_fichier(chemin)
        .map(|empreinte| empreinte.complete())
        .map_err(|erreur| io::Error::other(erreur.message()))
}

/// Chemin en minuscules, `\` pour séparateur, sans séparateur final : comparaison de texte comme Windows.
fn normaliser(chemin: &Path) -> String {
    chemin
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn meme_dossier(a: &Path, b: &Path) -> bool {
    normaliser(a) == normaliser(b)
}

/// Chemin de `enfant` relatif à `parent` s'il est dedans (casse ignorée), en motif de surveillance.
fn relatif_sous(parent: &Path, enfant: &Path) -> Option<String> {
    let parent = normaliser(parent);
    let enfant = normaliser(enfant);
    let reste = enfant.strip_prefix(&parent)?.strip_prefix('\\')?;
    (!reste.is_empty()).then(|| reste.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jlvi_core::textes::existe;

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "essai.titre",
            "essai.variables",
            "essai.commande",
            "essai.dossier_travail",
            "essai.journal",
            "essai.arret_ici",
            "essai.fin",
            "verif.titre",
            "cli.profil_titre",
            "cli.variable_ajoutee",
            "cli.variables_effacees",
            "cli.quand_meme_possible",
            "cli.quand_meme_impossible",
            "cli.memoire_video_quand_meme_possible",
            "cli.memoire_video_quand_meme_impossible",
            "confirmation.memoire_video.texte",
            "cli.conseil_importer",
            "cli.jouer_refuse",
            "cli.instantane_hors_racine",
            "cli.instantanes_retires",
            "cli.surveillance_impossible",
            "cli.dossiers_intacts",
            "cli.partie_lancee",
            "cli.fin_illisible",
            "cli.statut_alerte",
            "avertissement.code_tiers",
            "avertissement.meteo_perte_carte",
            "avertissement.shaders_quand_meme",
            "confirmation.jouer_quand_meme.texte",
            "refus.copie_inachevee",
            "instantanes.pris",
            "partie.lancement",
            "partie.terminee",
            "journal.action.refus",
            "journal.action.lancement",
            "journal.action.fin",
            "journal.entete.profil",
            "journal.entete.paquet",
            "journal.entete.empreinte",
            "journal.entete.variables",
            "journal.entete.commande",
            "journal.entete.dossier_travail",
            "journal.entete.prereglage",
            "journal.entete.shaders_prets",
            "journal.entete.sans_echec",
            "bilan.sans_echec_hors_historique",
            "journal.action.marque_famille",
            "cli.copie_ancienne_marquee",
            "commun.oui",
            "commun.non",
            "commun.inconnu",
            "bilan.shaders_non_prets",
            "erreur.interne",
            "cli.suivi_impossible",
            "cli.chauffe.memorisee",
            "cli.chauffe.non_memorisee",
            "cli.chauffe.pilote_inconnu",
            "journal.action.chauffe",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
        for cle in chauffe::CLES_TEXTE.iter().chain(journal::CLES_TEXTE_CHAUFFE) {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }

    /// Ce que `jouer` écrit en tête du journal, le rattrapage le relit tel quel.
    #[test]
    fn entete_relu_par_le_rattrapage() {
        let fichier = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("exemples")
            .join("profils")
            .join("g7.json");
        let profil = profils::lire_profil(&fichier).expect("profil d'exemple G7");
        let sha = "ab".repeat(32);
        for shaders_prets in [Some(true), Some(false), None] {
            let mut debut = vec!["[jlvi:debut] 2026-12-11T10:00:00Z".to_owned()];
            debut.extend(
                entete_de_la_partie(&profil, &sha, shaders_prets)
                    .iter()
                    .map(|ligne| format!("[jlvi] {ligne}")),
            );
            debut.push(format!("[jlvi] {}", texte("journal.entete.variables")));
            debut.push("[jlvi]   LARP_NO_MODS=1".to_owned());
            debut.push("ligne du jeu".to_owned());
            let lu = rattrapage::entete_du_texte(&debut.join("\n"));
            assert_eq!(lu.profil.as_deref(), Some(profil.nom.as_str()));
            assert_eq!(lu.empreinte.as_deref(), Some(sha.as_str()));
            assert_eq!(lu.prereglage.as_deref(), Some(profil.prereglage_choisi().nom()));
            assert_eq!(lu.shaders_prets, shaders_prets);
        }
    }

    #[test]
    fn chemins_relatifs_au_paquet() {
        let paquet = Path::new(r"D:\Paquets\Larp\");
        assert_eq!(
            relatif_sous(paquet, Path::new(r"d:\paquets\larp\Cache")),
            Some("cache".into())
        );
        assert_eq!(
            relatif_sous(paquet, Path::new(r"D:/Paquets/Larp/bin/x")),
            Some(r"bin\x".into())
        );
        assert_eq!(relatif_sous(paquet, Path::new(r"D:\Paquets\Larp")), None);
        assert_eq!(relatif_sous(paquet, Path::new(r"D:\Paquets\Larp2\cache")), None);
        assert!(meme_dossier(Path::new(r"C:\Jeu\"), Path::new(r"c:\jeu")));
    }
}
