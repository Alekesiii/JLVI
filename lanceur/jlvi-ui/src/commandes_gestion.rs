//! Compléments des pages Bilans, Journal, Profils et À propos : comparaison de deux profils, journal de partie en
//! direct et copie assainie, nouveau profil et import d'un profil, version, licence et crédits.
//!
//! | Commande | Permission | Ce qu'elle fait |
//! |---|---|---|
//! | [`comparer_profils`] | `allow-comparer-profils` | profils et préréglages de `parties.csv`, et la comparaison de deux profils ([`jlvi_core::comparaison`]) |
//! | [`suivre_journal`] | `allow-suivre-journal` | suite du journal de la partie (celle de la session, sinon la plus récente) depuis la position mémorisée ([`jlvi_core::suite_journal`]) |
//! | [`copie_assainie`] | `allow-copie-assainie` | copie d'un journal de partie, chemins du profil Windows, nom d'utilisateur et nom du PC remplacés, écrite dans `<racine>\journaux\partage` ([`jlvi_core::assainir`]) |
//! | [`modeles_de_profil`] | `allow-modeles-de-profil` | profils de la racine et exemples du dépôt qui peuvent servir de modèle |
//! | [`creer_profil`] | `allow-creer-profil` | nouveau profil d'après un modèle, nom vérifié, sa propre copie des sauvegardes ([`jlvi_core::nouveaux_profils`]) |
//! | [`examiner_import_profil`] | `allow-examiner-import-profil` | examen d'un fichier de profil : l'exe qu'il fera lancer et son empreinte, avec l'avertissement ; rien n'est écrit |
//! | [`importer_profil`] | `allow-importer-profil` | enregistre ce profil après confirmation, jamais par-dessus un profil existant |
//! | [`enregistrer_paquet`] | `allow-enregistrer-paquet` | `enregistrer-paquet --profil X` de `jlvi-launcher.exe` : empreintes de tous les exe et DLL du paquet, après confirmation |
//! | [`sources_de_sauvegardes`] | `allow-sources-de-sauvegardes` | dossiers de sauvegardes d'autres lanceurs sur ce PC, classés de la sauvegarde d'histoire la plus récente ([`jlvi_core::sources_sauvegardes`]) ; rien n'est écrit |
//! | [`choisir_source_de_sauvegardes`] | `allow-choisir-source-de-sauvegardes` | `source_des_sauvegardes` du profil = la source n° `rang` de la recherche refaite (le dossier reçu doit être le même), avec les contrôles de la page Paramètres |
//! | [`importer_sauvegardes`] | `allow-importer-sauvegardes` | `importer-sauvegardes --profil X` de `jlvi-launcher.exe` : copie vérifiée de la source dans la copie du profil, après confirmation |
//! | [`a_propos`] | `allow-a-propos` | version, identifiant de construction, licence et crédits ([`jlvi_core::a_propos`]) |
//! | [`textes_complements`] | `allow-textes-complements` | textes de `fr.json` des compléments ([`CLES_COMPLEMENTS`]) |
//!
//! Hors assistant de dossiers, la page ne donne jamais de chemin : un nom de profil ou de modèle, un nom nu de journal de partie, ou le contenu
//! d'un fichier de profil qu'elle a lu elle-même (au plus [`nouveaux_profils::TAILLE_IMPORT_MAX`] octets). Pour la
//! source des sauvegardes, elle rend le rang et le dossier qu'on lui a montrés : le dossier ne sert qu'à vérifier que la
//! liste n'a pas changé, et c'est celui de la recherche refaite qui est écrit.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use jlvi_cli::{DOSSIER_JOURNAUX, FICHIER_HISTORIQUE, Systeme};
use jlvi_core::a_propos as apropos;
use jlvi_core::assainir::{self, Identite};
use jlvi_core::binaires;
use jlvi_core::comparaison::{self, decimales_fr};
use jlvi_core::config;
use jlvi_core::historique;
use jlvi_core::journal::{self, nom_de_journal_permis};
use jlvi_core::nouveaux_profils;
use jlvi_core::profils;
use jlvi_core::reglages::Prereglage;
use jlvi_core::sources_sauvegardes;
use jlvi_core::suite_journal::{self, Bornes};
use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::version_affichee;
use serde::Serialize;

use crate::commandes_jouer::{Contexte, EtatJouer};
use crate::commandes_partie::trouver_profil;

/// Commandes de ce module, dans l'ordre de `build.rs`.
#[cfg(test)]
pub const COMMANDES_GESTION: &[&str] = &[
    "comparer_profils",
    "suivre_journal",
    "copie_assainie",
    "assistant_dossiers",
    "progression_import",
    "preparer_donnees",
    "installer_module",
    "modeles_de_profil",
    "creer_profil",
    "examiner_import_profil",
    "importer_profil",
    "enregistrer_paquet",
    "sources_de_sauvegardes",
    "choisir_source_de_sauvegardes",
    "importer_sauvegardes",
    "a_propos",
    "textes_complements",
];

/// Textes de `fr.json` demandés par `ui\src\pages\complements.ts` et `a-propos.ts` ([`textes_complements`]). Un test
/// relit ces deux fichiers : chaque clé citée est ici, et chaque clé d'ici est citée.
pub const CLES_COMPLEMENTS: &[&str] = &[
    // Jouer : partie en cours.
    "partie.dernier_bloc_attente",
    "partie.bouton_arreter",
    "partie.arret.en_cours",
    "partie.arret.confirmation",
    "commun.annuler",
    "confirmation.arreter_jeu.titre",
    "confirmation.arreter_jeu.bouton",
    // Shaders : préparation et suppression du cache.
    "shaders.outils.titre",
    "shaders.cache.aide",
    "shaders.cache.bouton",
    "shaders.bouton_preparer",
    "shaders.preparation.titre",
    "jouer.profil",
    "confirmation.supprimer_cache.titre",
    "confirmation.supprimer_cache.bouton",
    // Bilans : comparaison de deux profils.
    "bilans.comparaison.vue",
    "bilans.comparer_profils",
    "bilans.comparaison.trop_peu_profils",
    "bilans.comparaison.comparer",
    "bilans.comparaison.avec",
    "bilans.comparaison.prereglage",
    "bilans.comparaison.tous",
    "bilans.comparaison.colonne_profil",
    "bilans.comparaison.colonne_parties",
    "bilans.comparaison.colonne_ecartees",
    "bilans.comparaison.colonne_vraies_ips",
    "bilans.comparaison.colonne_tenue",
    "bilans.comparaison.regle",
    // Journal : en direct et copie assainie.
    "journal.direct.titre",
    "journal.direct.aide",
    "journal.direct.suivre",
    "journal.direct.aucun",
    "journal.direct.journal",
    "journal.direct.debut_coupe",
    "journal.direct.reprise",
    "journal.direct.lignes_sautees",
    "journal.copie_assainie",
    "journal.assainie.aide",
    "journal.assainie.trop_longue",
    "commun.copier",
    "commun.copie_faite",
    // Profils : nouveau profil et import.
    "onglet.profils",
    "assistant.link",
    "assistant.change",
    "assistant.confirm",
    "assistant.changed",
    "assistant.fresh",
    "assistant.prepare",
    "assistant.display",
    "assistant.scale",
    "assistant.apply",
    "assistant.module",
    "assistant.saved",
    "assistant.installed",
    "assistant.retry",
    "assistant.browse",
    "assistant.start",
    "assistant.repair",
    "assistant.hint",
    "assistant.paquet",
    "assistant.jeu",
    "assistant.sauvegardes",
    "assistant.paquet_hint",
    "assistant.jeu_hint",
    "assistant.sauvegardes_hint",
    "assistant.paquet_error",
    "assistant.jeu_error",
    "assistant.sauvegardes_error",
    "assistant.found",
    "assistant.ok",
    "assistant.next",
    "assistant.advanced",
    "assistant.warning",
    "assistant.name",
    "assistant.fix",
    "profils.creation.titre",
    "profils.creation.modele",
    "profils.creation.nom",
    "profils.creation.libelle",
    "profils.creation.bouton",
    "profils.import.bouton",
    "profils.import.titre",
    "profils.import.avertissement",
    "profils.import.choisir",
    "profils.import.confirmer",
    "refus.import_profil.trop_grand",
    "profils.enregistrer_paquet",
    "profils.paquet.aide",
    "profils.paquet.confirmation_titre",
    "profils.paquet.confirmation",
    "profils.paquet.confirmer",
    // Profils : sauvegardes (import, recherche des sources).
    "profils.sauvegardes.importer",
    "profils.sauvegardes.aide",
    "profils.sauvegardes.recherche_aide",
    "profils.sauvegardes.chercher",
    "profils.sauvegardes.confirmation_titre",
    "profils.sauvegardes.confirmation",
    "profils.sauvegardes.confirmer",
    "profils.sauvegardes.est_la_source",
    "profils.sauvegardes.utiliser",
    // À propos.
    "onglet.a_propos",
    "a_propos.titre",
    "a_propos.licence_titre",
    "a_propos.texte_licence",
    "a_propos.credits_titre",
    // À propos : vérifier un téléchargement (commandes_versions.rs).
    "sommes.titre",
    "sommes.aide",
    "sommes.chemin",
    "sommes.empreinte",
    "sommes.verifier",
];

/// Copie assainie : début et fin gardés d'un long journal.
const DEBUT_GARDE: u64 = 256 * 1024;
const FIN_GARDEE: u64 = 8 * 1024 * 1024;
/// Au-delà, la copie n'est pas rendue à la page pour le presse-papiers (le fichier reste).
const PRESSE_PAPIERS_MAX: usize = 2 * 1024 * 1024;
/// Dossier des copies assainies, dans le dossier des journaux.
const DOSSIER_PARTAGE: &str = "partage";
/// Longueur maximale d'un texte reçu de la page (nom, libellé, modèle).
const LONGUEUR_TEXTE_MAX: usize = 256;

// ---------------------------------------------------------------------------------------------------------------
// Vues
// ---------------------------------------------------------------------------------------------------------------

/// Un préréglage proposé au filtre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChoixVue {
    pub identifiant: String,
    pub nom: String,
}

/// Un profil d'une comparaison, mis en forme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResumeVue {
    pub profil: String,
    pub parties: usize,
    pub ecartees: usize,
    /// Moyenne des vraies images/s, deux décimales, ou « — ».
    pub vraies_ips: String,
    /// Moyenne de la tenue des 30 i/s, en % entier, ou « — ».
    pub tenue: String,
}

/// Résultat d'une comparaison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResultatComparaisonVue {
    pub a: ResumeVue,
    pub b: ResumeVue,
    pub verdict: String,
    pub suffisant: bool,
}

/// Réponse de [`comparer_profils`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComparaisonVue {
    pub fichier: String,
    pub present: bool,
    pub profils: Vec<String>,
    pub prereglages: Vec<ChoixVue>,
    pub resultat: Option<ResultatComparaisonVue>,
}

/// Réponse de [`suivre_journal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SuiteJournalVue {
    /// Dossier des journaux, pour le message « aucun journal ».
    pub dossier: String,
    /// Nom du journal suivi, `None` s'il n'y en a aucun.
    pub journal: Option<String>,
    /// C'est le journal de la partie en cours de cette session.
    pub en_cours: bool,
    pub lignes: Vec<String>,
    pub debut_coupe: bool,
    pub reprise: bool,
    pub lignes_sautees: usize,
    pub reste: u64,
}

/// Réponse de [`copie_assainie`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CopieAssainieVue {
    pub fichier: String,
    /// `journal.assainie.ecrite`.
    pub message: String,
    /// `journal.assainie.remplacements` : chaque jeton et son nombre.
    pub remplacements: String,
    /// `journal.assainie.coupee` pour un long journal.
    pub coupee: Option<String>,
    /// La copie, pour le presse-papiers, si elle n'est pas trop longue.
    pub texte: Option<String>,
}

/// Un modèle de nouveau profil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModeleVue {
    /// `profil:<nom>`.
    pub identifiant: String,
    pub libelle: String,
}

/// Réponse de [`modeles_de_profil`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelesVue {
    pub modeles: Vec<ModeleVue>,
    /// `profils.creation.aide`.
    pub aide: String,
}

/// Profil créé ou importé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfilCreeVue {
    pub profil: String,
    pub fichier: String,
    pub message: String,
}

/// Réponse de [`examiner_import_profil`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExamenImportVue {
    pub profil: String,
    pub libelle: String,
    /// Un profil revient à lancer l'exe qu'il désigne.
    pub avertissement: String,
    /// `profils.import.exe`.
    pub exe: String,
    /// `profils.import.empreinte` ou `profils.import.empreinte_debut`.
    pub empreinte: String,
    pub empreinte_relevee: Option<String>,
    /// Conforme ou non à l'empreinte déclarée.
    pub verdict_empreinte: Option<String>,
    pub conforme: Option<bool>,
    pub releve_impossible: Option<String>,
    /// Un profil de ce nom existe déjà : l'import sera refusé.
    pub refus: Option<String>,
    /// Texte de la confirmation.
    pub confirmation: String,
}

/// Réponse de [`a_propos`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AProposVue {
    pub nom: String,
    pub version: String,
    /// « Version 0.3.0 », avec l'identifiant d'une version publiée.
    pub libelle_version: String,
    /// Identifiant de construction, ou construction de développement.
    pub construction: String,
    pub identifiant: Option<String>,
    /// `a_propos.licence`.
    pub licence: String,
    /// `a_propos.licence_spdx`.
    pub licence_spdx: String,
    /// Texte complet de `LICENSE`.
    pub texte_licence: String,
    /// `a_propos.credits`.
    pub remerciements: String,
    /// Section « Crédits et licence » de `README.fr.md`, sans mise en forme.
    pub credits: Vec<String>,
    pub reseau: String,
    /// `a_propos.donnees` : racine par défaut, celle de `jlvi.json` (`%LOCALAPPDATA%\JLVI`, ou `donnees` à côté de
    /// l'exe en mode portable).
    pub donnees: String,
    /// `app.detail_portable` en mode portable ; `None` avec la racine habituelle.
    pub portable: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes Tauri
// ---------------------------------------------------------------------------------------------------------------

/// Profils et préréglages de `parties.csv` ; avec `a` et `b`, leur comparaison (au préréglage donné, sinon tous).
#[tauri::command]
pub async fn comparer_profils(
    jouer: tauri::State<'_, EtatJouer>,
    a: Option<String>,
    b: Option<String>,
    prereglage: Option<String>,
) -> Result<ComparaisonVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || comparer(&contexte, a.as_deref(), b.as_deref(), prereglage.as_deref())).await
}

/// Suite du journal de partie suivi ; `debut` repart de sa fin (première lecture).
#[tauri::command]
pub async fn suivre_journal(
    jouer: tauri::State<'_, EtatJouer>,
    direct: tauri::State<'_, EtatJournalDirect>,
    debut: bool,
) -> Result<SuiteJournalVue, String> {
    let choix = choisir_journal(&jouer)?;
    let position = direct.position(&choix.chemin, debut);
    let (vue, position) = en_tache_de_fond(move || lire_suite(&choix, position)).await?;
    if let Some(position) = position {
        direct.retenir(position);
    }
    Ok(vue)
}

/// Copie assainie d'un journal de partie (nom nu du dossier des journaux).
#[tauri::command]
pub async fn copie_assainie(jouer: tauri::State<'_, EtatJouer>, journal: String) -> Result<CopieAssainieVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || copier_assaini(&contexte, &journal, &Identite::de_la_session())).await
}

/// Modèles d'un nouveau profil : profils de la racine uniquement.
#[tauri::command]
pub async fn modeles_de_profil(jouer: tauri::State<'_, EtatJouer>) -> Result<ModelesVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || modeles(&contexte)).await
}

/// Crée le profil `nom` d'après `modele`.
#[tauri::command]
pub async fn creer_profil(
    jouer: tauri::State<'_, EtatJouer>,
    modele: String,
    nom: String,
    libelle: String,
) -> Result<ProfilCreeVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || creer(&contexte, &modele, &nom, &libelle)).await
}

/// Examen d'un profil à importer : rien n'est écrit.
#[tauri::command]
pub async fn examiner_import_profil(
    jouer: tauri::State<'_, EtatJouer>,
    contenu: String,
) -> Result<ExamenImportVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || examiner_import(&contexte, &contenu)).await
}

/// Import confirmé d'un profil.
#[tauri::command]
pub async fn importer_profil(
    jouer: tauri::State<'_, EtatJouer>,
    contenu: String,
    confirme: bool,
) -> Result<ProfilCreeVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || importer(&contexte, &contenu, confirme)).await
}

/// Enregistre le paquet du profil (`enregistrer-paquet --profil X`), après la confirmation de la page.
#[tauri::command]
pub async fn enregistrer_paquet(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
) -> Result<PaquetEnregistreVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || enregistrer_paquet_de(&contexte, &profil)).await
}

/// Dossiers de sauvegardes d'autres lanceurs trouvés sur ce PC, en lecture seule, pour la source du profil.
#[tauri::command]
pub async fn sources_de_sauvegardes(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
) -> Result<SourcesSauvegardesVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || {
        sources_de(
            &contexte,
            &profil,
            &sources_sauvegardes::Emplacements::de_la_session(Vec::new()),
        )
    })
    .await
}

/// Prend comme source du profil la source n° `rang` de la dernière recherche, refaite ici : `dossier` (montré par la
/// page) doit être encore le sien, sinon rien n'est écrit.
#[tauri::command]
pub async fn choisir_source_de_sauvegardes(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
    rang: usize,
    dossier: String,
) -> Result<SourceChoisieVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || {
        choisir_source(
            &contexte,
            &profil,
            rang,
            &dossier,
            &sources_sauvegardes::Emplacements::de_la_session(Vec::new()),
        )
    })
    .await
}

/// Importe les sauvegardes du profil (`importer-sauvegardes --profil X`), après la confirmation de la page.
#[tauri::command]
pub async fn importer_sauvegardes(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
) -> Result<ImportSauvegardesVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || importer_sauvegardes_de(&contexte, &profil)).await
}

/// Version, construction, licence et crédits.
#[tauri::command]
pub fn a_propos() -> AProposVue {
    let identifiant = apropos::identifiant_construction().map(str::to_owned);
    let emplacement = jlvi_core::portable::emplacement().ok();
    AProposVue {
        nom: texte("app.nom"),
        version: apropos::version().to_owned(),
        libelle_version: texte_avec("a_propos.version", &[("version", &version_affichee())]),
        construction: identifiant.as_deref().map_or_else(
            || texte("a_propos.construction_dev"),
            |identifiant| texte_avec("a_propos.construction", &[("valeur", identifiant)]),
        ),
        identifiant,
        licence: texte("a_propos.licence"),
        licence_spdx: texte_avec("a_propos.licence_spdx", &[("valeur", apropos::LICENCE_SPDX)]),
        texte_licence: apropos::TEXTE_LICENCE.replace("\r\n", "\n"),
        remerciements: texte("a_propos.credits"),
        credits: apropos::credits()
            .into_iter()
            .map(|credit| credit.strip_prefix("- ").map(str::to_owned).unwrap_or(credit))
            .collect(),
        reseau: texte("a_propos.reseau"),
        donnees: texte_avec(
            "a_propos.donnees",
            &[(
                "dossier",
                &emplacement.as_ref().map_or_else(
                    || texte("commun.inconnu"),
                    |emplacement| emplacement.racine().display().to_string(),
                ),
            )],
        ),
        portable: emplacement
            .as_ref()
            .and_then(crate::commandes::vue_portable)
            .map(|vue| vue.detail),
    }
}

/// Textes de [`CLES_COMPLEMENTS`], clé par clé.
#[tauri::command]
pub fn textes_complements() -> BTreeMap<&'static str, String> {
    CLES_COMPLEMENTS.iter().map(|&cle| (cle, texte(cle))).collect()
}

/// Travail hors du fil de la fenêtre.
pub(crate) async fn en_tache_de_fond<T: Send + 'static>(
    travail: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

// ---------------------------------------------------------------------------------------------------------------
// Bilans : comparaison
// ---------------------------------------------------------------------------------------------------------------

/// Lit `parties.csv`, borné comme la page Bilans ([`historique::lire_borne`] : son en-tête et sa fin), et compare
/// `a` et `b` s'ils sont donnés.
pub fn comparer(
    contexte: &Contexte,
    a: Option<&str>,
    b: Option<&str>,
    prereglage: Option<&str>,
) -> Result<ComparaisonVue, String> {
    let config = contexte.charger_config()?;
    let chemin = config.racine.join(DOSSIER_JOURNAUX).join(FICHIER_HISTORIQUE);
    let fichier = chemin.display().to_string();
    let (texte, present) = match historique::lire_borne(&chemin) {
        Ok((texte, _)) => (texte, true),
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => (String::new(), false),
        Err(erreur) => return Err(erreur_lecture(&chemin, &erreur)),
    };
    let parties = comparaison::lire_historique(&texte);
    let prereglages = comparaison::prereglages(&parties)
        .into_iter()
        .map(|identifiant| ChoixVue {
            nom: Prereglage::depuis_identifiant(&identifiant).map_or_else(|| affichable(&identifiant), Prereglage::nom),
            identifiant: affichable(&identifiant),
        })
        .collect();
    let prereglage = prereglage.filter(|choisi| !choisi.is_empty());
    let resultat = match (a, b) {
        (Some(a), Some(b)) => {
            let comparaison = comparaison::comparer(&parties, texte_recu(a)?, texte_recu(b)?, prereglage);
            Some(ResultatComparaisonVue {
                verdict: comparaison.verdict(),
                suffisant: comparaison.suffisant,
                a: resume(&comparaison.a),
                b: resume(&comparaison.b),
            })
        }
        _ => None,
    };
    Ok(ComparaisonVue {
        fichier,
        present,
        profils: comparaison::profils(&parties)
            .iter()
            .map(|profil| affichable(profil))
            .collect(),
        prereglages,
        resultat,
    })
}

fn resume(resume: &comparaison::ResumeProfil) -> ResumeVue {
    let tiret = || "—".to_owned();
    ResumeVue {
        profil: affichable(&resume.profil),
        parties: resume.parties,
        ecartees: resume.ecartees,
        vraies_ips: resume.moyenne_ips.map_or_else(tiret, |ips| decimales_fr(ips, 2)),
        tenue: resume.moyenne_tenue_pct.map_or_else(tiret, |pct| {
            texte_avec("unite.pourcent", &[("valeur", &decimales_fr(pct, 0))])
        }),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Journal : en direct
// ---------------------------------------------------------------------------------------------------------------

/// Position mémorisée du journal suivi en direct.
#[derive(Debug, Default)]
pub struct EtatJournalDirect {
    lecture: Mutex<Option<(PathBuf, u64)>>,
}

impl EtatJournalDirect {
    /// Position à reprendre pour ce journal : aucune s'il change, ou si la page repart de la fin.
    fn position(&self, chemin: &Path, debut: bool) -> Option<u64> {
        let lecture = self.lecture.lock().unwrap_or_else(PoisonError::into_inner);
        match lecture.as_ref() {
            Some((suivi, position)) if !debut && suivi == chemin => Some(*position),
            _ => None,
        }
    }

    fn retenir(&self, position: (PathBuf, u64)) {
        *self.lecture.lock().unwrap_or_else(PoisonError::into_inner) = Some(position);
    }
}

/// Le journal à suivre : celui de la partie de cette session, sinon le journal de partie le plus récent.
pub struct JournalChoisi {
    dossier: PathBuf,
    chemin: PathBuf,
    en_cours: bool,
}

/// Le journal de la partie de cette session s'il existe, sinon le plus récent du dossier des journaux (d'après son
/// nom, jamais la date du fichier) ; `chemin` vide s'il n'y en a aucun.
pub fn choisir_journal(jouer: &EtatJouer) -> Result<JournalChoisi, String> {
    let config = jouer.contexte().charger_config()?;
    let dossier = config.racine.join(DOSSIER_JOURNAUX);
    if let Some(partie) = jouer.partie_courante()
        && let Some(journal) = partie.journal
    {
        return Ok(JournalChoisi {
            dossier,
            chemin: PathBuf::from(journal),
            en_cours: partie.en_cours,
        });
    }
    let chemin = journal_le_plus_recent(&dossier).unwrap_or_default();
    Ok(JournalChoisi {
        dossier,
        chemin,
        en_cours: false,
    })
}

/// Lit la suite ; rend la vue et la position à retenir.
pub fn lire_suite(
    choix: &JournalChoisi,
    position: Option<u64>,
) -> Result<(SuiteJournalVue, Option<(PathBuf, u64)>), String> {
    let mut vue = SuiteJournalVue {
        dossier: choix.dossier.display().to_string(),
        journal: None,
        en_cours: choix.en_cours,
        lignes: Vec::new(),
        debut_coupe: false,
        reprise: false,
        lignes_sautees: 0,
        reste: 0,
    };
    if choix.chemin.as_os_str().is_empty() {
        return Ok((vue, None));
    }
    vue.journal = Some(nom_de_fichier(&choix.chemin));
    let suite = match suite_journal::lire_suite(&choix.chemin, position, Bornes::default()) {
        Ok(suite) => suite,
        // Le journal de la partie n'est pas encore créé : rien à lire pour l'instant.
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => return Ok((vue, None)),
        Err(erreur) => return Err(erreur_lecture(&choix.chemin, &erreur)),
    };
    vue.lignes = suite.lignes;
    vue.debut_coupe = suite.debut_coupe;
    vue.reprise = suite.reprise;
    vue.lignes_sautees = suite.lignes_sautees;
    vue.reste = suite.reste;
    Ok((vue, Some((choix.chemin.clone(), suite.position))))
}

fn journal_le_plus_recent(dossier: &Path) -> Option<PathBuf> {
    fs::read_dir(dossier)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entree| entree.file_type().is_ok_and(|genre| genre.is_file()))
        .filter_map(|entree| {
            let nom = entree.file_name().into_string().ok()?;
            nom_de_journal_permis(&nom)
                .then(|| journal::lire_nom_journal_partie(&nom))
                .flatten()
                .map(|lu| ((lu.horodatage, lu.rang), entree.path()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, chemin)| chemin)
}

// ---------------------------------------------------------------------------------------------------------------
// Journal : copie assainie
// ---------------------------------------------------------------------------------------------------------------

/// Copie assainie du journal de partie `journal` : lu (début et fin d'un long journal), assaini, écrit dans
/// `<racine>\journaux\partage\<nom>-assaini.log`.
pub fn copier_assaini(contexte: &Contexte, journal: &str, identite: &Identite) -> Result<CopieAssainieVue, String> {
    let config = contexte.charger_config()?;
    let journaux = config.racine.join(DOSSIER_JOURNAUX);
    let refus = || texte_avec("bilans.journal_refuse", &[("journal", &affichable(journal))]);
    if !nom_de_journal_permis(journal) {
        return Err(refus());
    }
    let chemin = journaux.join(journal);
    match fs::symlink_metadata(&chemin) {
        Ok(infos) if infos.file_type().is_file() => {}
        Ok(_) => return Err(refus()),
        Err(erreur) => return Err(erreur_lecture(&chemin, &erreur)),
    }
    let (contenu, retires) = lire_debut_et_fin(&chemin).map_err(|erreur| erreur_lecture(&chemin, &erreur))?;
    let assaini = assainir::assainir(&contenu, identite);
    let partage = journaux.join(DOSSIER_PARTAGE);
    fs::create_dir_all(&partage).map_err(|erreur| erreur_ecriture(&partage, &erreur))?;
    let base = journal.strip_suffix(".log").unwrap_or(journal);
    let fichier = partage.join(format!("{base}-assaini.log"));
    config::ecrire_atomique(&fichier, assaini.texte.as_bytes()).map_err(|erreur| erreur.texte())?;
    let remplacements = assaini
        .remplacements
        .iter()
        .map(|(jeton, nombre)| format!("{jeton}\u{a0}: {nombre}"))
        .collect::<Vec<_>>()
        .join(" · ");
    let fichier_texte = fichier.display().to_string();
    Ok(CopieAssainieVue {
        message: texte_avec("journal.assainie.ecrite", &[("fichier", &fichier_texte)]),
        fichier: fichier_texte,
        remplacements: texte_avec("journal.assainie.remplacements", &[("liste", &remplacements)]),
        coupee: retires.map(|octets| texte_avec("journal.assainie.coupee", &[("taille_mo", &taille_mo(octets))])),
        texte: (assaini.texte.len() <= PRESSE_PAPIERS_MAX).then_some(assaini.texte),
    })
}

/// Le journal entier s'il tient dans [`DEBUT_GARDE`] + [`FIN_GARDEE`] octets ; sinon son début et sa fin, coupés à
/// des fins de ligne, avec la marque `journal.assainie.marque` entre les deux. Rend aussi les octets retirés.
fn lire_debut_et_fin(chemin: &Path) -> io::Result<(String, Option<u64>)> {
    let mut fichier = File::open(chemin)?;
    let taille = fichier.metadata()?.len();
    if taille <= DEBUT_GARDE + FIN_GARDEE {
        let mut octets = Vec::new();
        fichier.take(DEBUT_GARDE + FIN_GARDEE).read_to_end(&mut octets)?;
        return Ok((String::from_utf8_lossy(&octets).into_owned(), None));
    }
    let mut debut = Vec::new();
    (&mut fichier).take(DEBUT_GARDE).read_to_end(&mut debut)?;
    if let Some(fin_de_ligne) = debut.iter().rposition(|&octet| octet == b'\n') {
        debut.truncate(fin_de_ligne + 1);
    }
    fichier.seek(SeekFrom::Start(taille - FIN_GARDEE))?;
    let mut fin = Vec::new();
    fichier.take(FIN_GARDEE).read_to_end(&mut fin)?;
    let saut = fin.iter().position(|&octet| octet == b'\n').map_or(0, |k| k + 1);
    let gardes = debut.len() as u64 + (fin.len() - saut) as u64;
    let retires = taille.saturating_sub(gardes);
    let marque = texte_avec("journal.assainie.marque", &[("taille_mo", &taille_mo(retires))]);
    let mut texte = String::from_utf8_lossy(&debut).into_owned();
    texte.push_str(&marque);
    texte.push('\n');
    texte.push_str(&String::from_utf8_lossy(&fin[saut..]));
    Ok((texte, Some(retires)))
}

// ---------------------------------------------------------------------------------------------------------------
// Profils : nouveau profil et import
// ---------------------------------------------------------------------------------------------------------------

/// Préfixes des identifiants de modèle.
const MODELE_PROFIL: &str = "profil:";

/// Profils locaux uniquement.
pub fn modeles(contexte: &Contexte) -> Result<ModelesVue, String> {
    let config = contexte.charger_config()?;
    let modeles: Vec<ModeleVue> = profils_de_la_racine(&config)?
        .into_iter()
        .map(|profil| ModeleVue {
            identifiant: format!("{MODELE_PROFIL}{}", profil.nom),
            libelle: texte_avec(
                "profils.creation.existant",
                &[("libelle", &format!("{} — {}", profil.nom, profil.libelle))],
            ),
        })
        .collect();
    Ok(ModelesVue {
        modeles,
        aide: texte_avec(
            "profils.creation.aide",
            &[(
                "chemin",
                &config.racine.join("donnees").join("<nom>").display().to_string(),
            )],
        ),
    })
}

/// Le profil modèle `profil:<nom>` (de la racine), reçu de la page.
pub fn modele_par_identifiant(config: &config::Config, modele: &str) -> Result<profils::Profil, String> {
    let modele = texte_recu(modele)?;
    let inconnu = || texte_avec("refus.modele_inconnu", &[("profil", &affichable(modele))]);
    if let Some(nom_modele) = modele.strip_prefix(MODELE_PROFIL) {
        profils_de_la_racine(config)?
            .into_iter()
            .find(|profil| profil.nom.eq_ignore_ascii_case(nom_modele))
            .ok_or_else(inconnu)
    } else {
        Err(inconnu())
    }
}

/// Crée le profil `nom` d'après le modèle `modele` (`profil:<nom>`).
pub fn creer(contexte: &Contexte, modele: &str, nom: &str, libelle: &str) -> Result<ProfilCreeVue, String> {
    let config = contexte.charger_config()?;
    let (nom, libelle) = (nom.trim(), texte_recu(libelle).unwrap_or_default());
    let modele = modele_par_identifiant(&config, modele)?;
    let (cree, fichier) = nouveaux_profils::creer(&config.dossier_profils(), &config.racine, &modele, nom, libelle)?;
    let fichier = fichier.display().to_string();
    Ok(ProfilCreeVue {
        message: texte_avec("profils.creation.cree", &[("profil", &cree.nom), ("fichier", &fichier)]),
        profil: cree.nom,
        fichier,
    })
}

/// Examen d'un profil à importer (voir [`nouveaux_profils::examiner_import`]) : rien n'est écrit.
pub fn examiner_import(contexte: &Contexte, contenu: &str) -> Result<ExamenImportVue, String> {
    let config = contexte.charger_config()?;
    let examen = nouveaux_profils::examiner_import(contenu, &config.dossier_profils())?;
    let exe = examen.exe.display().to_string();
    let empreinte = if examen.empreinte_declaree.len() == 64 {
        texte_avec(
            "profils.import.empreinte",
            &[("sha_complet", &examen.empreinte_declaree)],
        )
    } else {
        texte_avec("profils.import.empreinte_debut", &[("sha", &examen.empreinte_declaree)])
    };
    let conforme = examen.conforme();
    Ok(ExamenImportVue {
        profil: examen.profil.nom.clone(),
        libelle: examen.profil.libelle.clone(),
        avertissement: nouveaux_profils::avertissement_import(),
        empreinte,
        empreinte_relevee: examen
            .empreinte_relevee
            .as_ref()
            .map(|sha| texte_avec("profils.import.empreinte_relevee", &[("sha_complet", sha)])),
        verdict_empreinte: conforme.map(|conforme| {
            texte(if conforme {
                "profils.import.conforme"
            } else {
                "profils.import.different"
            })
        }),
        conforme,
        releve_impossible: examen.releve_impossible,
        refus: examen.existe_deja,
        confirmation: texte_avec(
            "profils.import.confirmation",
            &[("profil", &examen.profil.nom), ("exe", &exe)],
        ),
        exe: texte_avec("profils.import.exe", &[("exe", &exe)]),
    })
}

/// Import confirmé : refusé sans la confirmation, ou si un profil de ce nom existe déjà.
pub fn importer(contexte: &Contexte, contenu: &str, confirme: bool) -> Result<ProfilCreeVue, String> {
    if !confirme {
        return Err(texte("profils.import.non_confirme"));
    }
    let config = contexte.charger_config()?;
    let (profil, fichier) = nouveaux_profils::importer(contenu, &config.dossier_profils(), &config.racine)?;
    let fichier = fichier.display().to_string();
    Ok(ProfilCreeVue {
        message: texte_avec(
            "profils.import.enregistre",
            &[("profil", &profil.nom), ("fichier", &fichier)],
        ),
        profil: profil.nom,
        fichier,
    })
}

/// Paquet enregistré depuis la page Profils.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaquetEnregistreVue {
    pub profil: String,
    /// Exe et DLL relevés.
    pub fichiers: usize,
    pub message: String,
}

/// `enregistrer-paquet --profil <profil>` de `jlvi-launcher.exe`, même logique et mêmes refus (exe qui ne correspond pas
/// au `sha256` du profil, lien ou jonction dans le paquet…) ; rend le nombre d'exe et de DLL relevés, relu dans
/// l'enregistrement écrit.
pub fn enregistrer_paquet_de(contexte: &Contexte, profil: &str) -> Result<PaquetEnregistreVue, String> {
    let (profil, config) = trouver_profil(contexte, profil)?;
    let relever = contexte.relever;
    let systeme = Systeme {
        config_par_defaut: contexte.config.clone(),
        relever: &relever,
        verrou_partie: &contexte.verrou_partie,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let arguments = [
        "enregistrer-paquet".to_owned(),
        "--profil".to_owned(),
        profil.nom.clone(),
    ];
    let mut sortie = Vec::new();
    let mut erreur = Vec::new();
    let code = jlvi_cli::executer(&arguments, &systeme, &mut sortie, &mut erreur);
    if code != jlvi_cli::CODE_SUCCES {
        let message = String::from_utf8_lossy(&erreur)
            .lines()
            .map(str::trim_end)
            .filter(|ligne| !ligne.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        return Err(if message.is_empty() {
            texte_avec("erreur.interne", &[("detail", "enregistrer-paquet")])
        } else {
            message
        });
    }
    let fichier = binaires::fichier_enregistrement(&config.racine, &profil.nom);
    let enregistrement = binaires::Enregistrement::charger(&fichier, &profil.nom).map_err(|erreur| erreur.message())?;
    let fichiers = enregistrement.binaires.len();
    Ok(PaquetEnregistreVue {
        message: texte_avec(
            "profils.paquet.enregistre",
            &[
                ("profil", &profil.nom),
                ("fichiers", &fichiers.to_string()),
                ("fichier", &fichier.display().to_string()),
            ],
        ),
        profil: profil.nom,
        fichiers,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Profils : sauvegardes (recherche des sources, choix de la source, import)
// ---------------------------------------------------------------------------------------------------------------

/// Une source de sauvegardes trouvée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceSauvegardesVue {
    /// Rang dans la liste, rendu par la page avec le dossier pour la choisir.
    pub rang: usize,
    pub dossier: String,
    /// « Sauvegardes d'histoire lisibles : N ; la plus récente date du … ».
    pub resume: String,
    /// C'est déjà la source du profil.
    pub est_la_source: bool,
}

/// Résultat de la recherche des sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourcesSauvegardesVue {
    pub profil: String,
    pub sources: Vec<SourceSauvegardesVue>,
    /// `profils.sauvegardes.aucune_source` sans source, sinon `profils.sauvegardes.trouvees`.
    pub message: String,
}

/// Source choisie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceChoisieVue {
    pub profil: String,
    pub dossier: String,
    pub message: String,
}

/// Import fait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportSauvegardesVue {
    pub profil: String,
    /// Lignes de `importer-sauvegardes` (copie vérifiée, sauvegardes d'histoire lisibles, famille marquée).
    pub lignes: Vec<String>,
}

/// Recherche dans `emplacements`, plus le dossier du jeu de chaque profil ; la racine de JLVI est exclue.
fn chercher_sources(
    config: &config::Config,
    emplacements: &sources_sauvegardes::Emplacements,
) -> Result<Vec<sources_sauvegardes::SourceTrouvee>, String> {
    let mut emplacements = emplacements.clone();
    for profil in profils_de_la_racine(config)? {
        if let Ok(jeu) = profil.dossier_jeu()
            && !emplacements.jeux.contains(&jeu)
        {
            emplacements.jeux.push(jeu);
        }
    }
    Ok(sources_sauvegardes::chercher(
        &emplacements,
        std::slice::from_ref(&config.racine),
    ))
}

/// Sources de sauvegardes pour le profil `profil` (lecture seule).
pub fn sources_de(
    contexte: &Contexte,
    profil: &str,
    emplacements: &sources_sauvegardes::Emplacements,
) -> Result<SourcesSauvegardesVue, String> {
    let (profil, config) = trouver_profil(contexte, profil)?;
    let source_actuelle = sources_sauvegardes::cle(Path::new(&profil.source_des_sauvegardes));
    let sources: Vec<SourceSauvegardesVue> = chercher_sources(&config, emplacements)?
        .into_iter()
        .enumerate()
        .map(|(rang, source)| SourceSauvegardesVue {
            rang,
            est_la_source: sources_sauvegardes::cle(&source.dossier) == source_actuelle,
            dossier: source.dossier.display().to_string(),
            resume: sources_sauvegardes::resume(&source.examen),
        })
        .collect();
    let message = if sources.is_empty() {
        texte("profils.sauvegardes.aucune_source")
    } else {
        texte_avec(
            "profils.sauvegardes.trouvees",
            &[("nombre", &sources.len().to_string())],
        )
    };
    Ok(SourcesSauvegardesVue {
        profil: profil.nom,
        sources,
        message,
    })
}

/// Écrit `source_des_sauvegardes` du profil avec les mêmes contrôles que la page Paramètres (hors mode avancé) : la
/// valeur écrite est le dossier trouvé par la recherche refaite ici, jamais le texte reçu de la page.
pub fn choisir_source(
    contexte: &Contexte,
    profil: &str,
    rang: usize,
    dossier: &str,
    emplacements: &sources_sauvegardes::Emplacements,
) -> Result<SourceChoisieVue, String> {
    let (profil, config) = trouver_profil(contexte, profil)?;
    let fichier = contexte
        .config
        .clone()
        .ok_or_else(|| texte_avec("erreur.interne", &[("detail", "jlvi.json")]))?;
    let sources = chercher_sources(&config, emplacements)?;
    let source = sources
        .get(rang)
        .filter(|source| sources_sauvegardes::cle(&source.dossier) == sources_sauvegardes::cle(Path::new(dossier)))
        .ok_or_else(|| texte("profils.sauvegardes.source_changee"))?;
    let valeur = source.dossier.display().to_string();
    crate::commandes_parametres::faire(
        &fichier,
        crate::commandes_parametres::Demande::ModifierProfil {
            profil: profil.nom.clone(),
            cle: "source_des_sauvegardes".to_owned(),
            saisie: valeur.clone(),
            avance: false,
        },
    )
    .map_err(|echec| echec.message)?;
    Ok(SourceChoisieVue {
        message: texte_avec(
            "profils.sauvegardes.source_choisie",
            &[("profil", &profil.nom), ("dossier", &valeur)],
        ),
        profil: profil.nom,
        dossier: valeur,
    })
}

/// `importer-sauvegardes --profil <profil>` de `jlvi-launcher.exe`, même logique et mêmes refus (copie déjà là,
/// conteneurs illisibles, source dans la racine…) ; rend ses lignes.
pub fn importer_sauvegardes_de(contexte: &Contexte, profil: &str) -> Result<ImportSauvegardesVue, String> {
    let (profil, _) = trouver_profil(contexte, profil)?;
    let relever = contexte.relever;
    let systeme = Systeme {
        config_par_defaut: contexte.config.clone(),
        relever: &relever,
        verrou_partie: &contexte.verrou_partie,
        est_eleve: jlvi_core::diagnostic::est_eleve,
    };
    let arguments = [
        "importer-sauvegardes".to_owned(),
        "--profil".to_owned(),
        profil.nom.clone(),
    ];
    let mut sortie = Vec::new();
    let mut erreur = Vec::new();
    let code = jlvi_cli::executer(&arguments, &systeme, &mut sortie, &mut erreur);
    let lignes = |octets: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(octets)
            .lines()
            .map(str::trim)
            .filter(|ligne| !ligne.is_empty())
            .map(str::to_owned)
            .collect()
    };
    if code != jlvi_cli::CODE_SUCCES {
        let message = lignes(&erreur).join(" ");
        return Err(if message.is_empty() {
            texte_avec("erreur.interne", &[("detail", "importer-sauvegardes")])
        } else {
            message
        });
    }
    Ok(ImportSauvegardesVue {
        profil: profil.nom,
        lignes: lignes(&sortie),
    })
}

pub(crate) fn profils_de_la_racine(config: &config::Config) -> Result<Vec<profils::Profil>, String> {
    let dossier = config.dossier_profils();
    if !dossier.is_dir() {
        return Ok(Vec::new());
    }
    Ok(profils::lire_dossier(&dossier, Some(&config.racine))
        .map_err(|erreur| erreur.texte())?
        .profils)
}

// ---------------------------------------------------------------------------------------------------------------
// Outils
// ---------------------------------------------------------------------------------------------------------------

/// Texte reçu de la page : borné, sans caractère de contrôle.
pub(crate) fn texte_recu(texte_page: &str) -> Result<&str, String> {
    let texte_page = texte_page.trim();
    if texte_page.chars().count() > LONGUEUR_TEXTE_MAX || texte_page.chars().any(char::is_control) {
        return Err(texte_avec("erreur.interne", &[("detail", &affichable(texte_page))]));
    }
    Ok(texte_page)
}

/// Texte lu prêt à afficher : caractères de contrôle remplacés, au plus 120 caractères (S12).
fn affichable(valeur: &str) -> String {
    valeur
        .chars()
        .take(120)
        .map(|c| if c.is_control() { '\u{FFFD}' } else { c })
        .collect()
}

fn nom_de_fichier(chemin: &Path) -> String {
    chemin
        .file_name()
        .map(|nom| nom.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Taille en Mo, une décimale.
fn taille_mo(octets: u64) -> String {
    decimales_fr(octets as f64 / (1024.0 * 1024.0), 1)
}

fn erreur_lecture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.lecture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

fn erreur_ecriture(chemin: &Path, erreur: &io::Error) -> String {
    texte_avec(
        "erreur.ecriture",
        &[
            ("chemin", &chemin.display().to_string()),
            ("detail", &erreur.to_string()),
        ],
    )
}

#[cfg(test)]
mod tests;

#[cfg(windows)]
fn demander_dossier() -> Option<String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
        SIGDN_FILESYSPATH,
    };
    // Tauri runs synchronous commands on its COM-initialized UI thread.
    // Copy the shell-owned UTF-16 string before freeing it with the matching allocator.
    unsafe {
        let picker: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        picker
            .SetOptions(
                picker.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR,
            )
            .ok()?;
        picker.Show(None).ok()?;
        let path = picker.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let value = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        value
    }
}

#[cfg(target_os = "linux")]
fn demander_dossier() -> Option<String> {
    use gtk::prelude::*;
    let picker = gtk::FileChooserNative::new(
        None,
        None::<&gtk::Window>,
        gtk::FileChooserAction::SelectFolder,
        None,
        None,
    );
    if picker.run() == gtk::ResponseType::Accept {
        picker.filename()?.to_str().map(str::to_owned)
    } else {
        None
    }
}

fn paquet_voisin(exe: &Path) -> Option<String> {
    let parent = exe.parent()?;
    [Some(parent), parent.parent()]
        .into_iter()
        .flatten()
        .find(|dir| dir.join("jlvi.exe").is_file())
        .and_then(Path::to_str)
        .map(str::to_owned)
}

#[tauri::command]
pub fn progression_import(jouer: tauri::State<'_, EtatJouer>, profil: String) -> Option<u64> {
    let (p, config) = trouver_profil(jouer.contexte(), &profil).ok()?;
    jlvi_core::sauvegardes::octets_traites(&p.chemin_donnees(&config.racine))
}

/// Prepare the profile copy through the normal guarded importer.
#[tauri::command]
pub async fn preparer_donnees(jouer: tauri::State<'_, EtatJouer>, profil: String) -> Result<(), String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || {
        let (p, config) = trouver_profil(&contexte, &profil)?;
        if p.chemin_donnees(&config.racine).is_dir() {
            return Ok(());
        }
        importer_sauvegardes_de(&contexte, &profil).map(|_| ())
    })
    .await
}

#[tauri::command]
pub async fn installer_module(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
    module: String,
) -> Result<(), String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || {
        if !cfg!(windows) || jlvi_core::diagnostic::est_eleve() != Some(false) {
            return Err(texte("assistant.windows"));
        }
        let components = match module.as_str() {
            "DLSS" => "DLSS,Streamline",
            "FSR" => "FSR",
            "XeSS" => "XeSS",
            "SDL3" => "SDL3",
            _ => return Err(texte("assistant.module")),
        };
        let (p, _) = trouver_profil(&contexte, &profil)?;
        let local = std::env::current_exe()
            .ok()
            .and_then(|exe| paquet_voisin(&exe))
            .ok_or_else(|| texte("assistant.paquet_error"))?;
        let root = std::fs::canonicalize(&local).map_err(|e| e.to_string())?;
        if std::fs::canonicalize(&p.paquet.dossier).map_err(|e| e.to_string())? != root {
            return Err(texte("assistant.paquet_error"));
        }
        let shell = Path::new(&std::env::var_os("SystemRoot").ok_or_else(|| texte("assistant.windows"))?)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let body = include_str!("../../../scripts/get-runtimes.ps1");
        let command = "& ([ScriptBlock]::Create($env:JLVI_MODULE_SCRIPT)) -Destination $env:JLVI_MODULE_ROOT -Components $env:JLVI_MODULE_LIST";
        let mut process = std::process::Command::new(shell);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            process.creation_flags(0x08000000);
        }
        let res = process
            .args(["-NoProfile", "-NonInteractive", "-Command", command])
            .env("JLVI_MODULE_SCRIPT", body)
            .env("JLVI_MODULE_ROOT", local)
            .env("JLVI_MODULE_LIST", components)
            .output()
            .map_err(|e| e.to_string())?;
        if !res.status.success() {
            return Err(String::from_utf8_lossy(&res.stderr).into_owned());
        }
        Ok(())
    })
    .await
}

/// Only inspect the fixed markers for the selected folder. Never start or register a program here.
#[tauri::command]
pub fn assistant_dossiers(action: String, chemin: Option<String>) -> Option<String> {
    match action.as_str() {
        "parcourir" => demander_dossier(),
        "vide" => {
            let root = jlvi_core::config::racine_par_defaut()?;
            let dir = root.join("source-vide");
            std::fs::create_dir_all(&dir).ok()?;
            if dir.canonicalize().ok()? != root.canonicalize().ok()?.join("source-vide")
                || std::fs::read_dir(&dir).ok()?.next().is_some()
            {
                return None;
            }
            dir.to_str().map(str::to_owned)
        }
        "detecter" => paquet_voisin(&std::env::current_exe().ok()?),
        "jeu" | "paquet" | "sauvegardes" => {
            let path = Path::new(chemin.as_deref()?);
            if !path.is_absolute() || !path.is_dir() {
                return None;
            }
            let dir = match action.as_str() {
                "paquet" => {
                    if path.join("jlvi.exe").is_file() {
                        path
                    } else if path.file_name()? == "launcher" && path.parent()?.join("jlvi.exe").is_file() {
                        path.parent()?
                    } else {
                        return None;
                    }
                }
                "jeu" if !path.join("game_scarlett_master.exe").is_file() => return None,
                _ => path,
            };
            dir.to_str().map(str::to_owned)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests_assistant {
    use super::*;
    #[test]
    fn detection_et_validation() {
        let base = std::env::temp_dir().join(format!(
            "jlvi-assistant-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&base).unwrap();
        let launcher = base.join("launcher");
        std::fs::create_dir(&launcher).unwrap();
        let exe = launcher.join("jlvi-lanceur");
        let value = base.to_str().map(str::to_owned);
        assert!(paquet_voisin(&exe).is_none());
        assert!(assistant_dossiers("jeu".into(), value.clone()).is_none());
        std::fs::write(base.join("jlvi.exe"), b"").unwrap();
        assert_eq!(paquet_voisin(&exe), value);
        assert_eq!(
            assistant_dossiers("paquet".into(), launcher.to_str().map(str::to_owned)),
            value
        );
        std::fs::write(base.join("game_scarlett_master.exe"), b"").unwrap();
        assert_eq!(assistant_dossiers("jeu".into(), value.clone()), value);
        assert!(assistant_dossiers("sauvegardes".into(), Some(".".into())).is_none());
        std::fs::remove_file(base.join("game_scarlett_master.exe")).unwrap();
        std::fs::remove_file(base.join("jlvi.exe")).unwrap();
        std::fs::remove_dir(launcher).unwrap();
        std::fs::remove_dir(base).unwrap();
    }
}
