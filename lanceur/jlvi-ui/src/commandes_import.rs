//! Assistant « Importer mes sauvegardes d'un autre lanceur » (page `ui\src\pages\import-sauvegardes.ts`) : pour un
//! joueur qui arrive d'un autre lanceur (vodka, LarpCity, larp, MiniXS, larp-amd, VIctory…), en trois étapes.
//!
//! 1. **Source** : les dossiers de sauvegardes trouvés sur ce PC, en lecture seule ([`jlvi_core::sources_sauvegardes`],
//!    plus le `data` des jeux et des paquets de couche que la recherche de la page Machine trouve), avec le lanceur,
//!    le dossier, la date de la dernière sauvegarde et le nombre de fichiers ; ou un dossier choisi à la main, qui
//!    passe les mêmes vérifications ([`sources_sauvegardes::examiner_dossier_choisi`] : dossier `7952987A`, ni lien ni
//!    jonction, hors de la racine de JLVI, conteneurs lisibles, au moins une sauvegarde d'histoire).
//! 2. **Profil** : un profil sans copie des sauvegardes, ou un nouveau profil (d'après un modèle, comme « Nouveau
//!    profil… »). Un profil qui a déjà une copie ne la reçoit jamais : l'assistant propose un nouveau profil ou
//!    l'annulation.
//! 3. **Copie** : la source devient `source_des_sauvegardes` du profil (avec les contrôles de la page Paramètres),
//!    puis `importer-sauvegardes --profil X` fait la copie vérifiée (taille et SHA-256), source lue seulement, jamais
//!    par-dessus une copie. Si la copie est refusée, la source d'avant est remise dans un profil existant.
//!
//! | Commande | Permission | Ce qu'elle fait |
//! |---|---|---|
//! | [`textes_import`] | `allow-textes-import` | textes de l'assistant ([`CLES_IMPORT`]) |
//! | [`assistant_import`] | `allow-assistant-import` | sources trouvées, profils et leur copie, modèles, et s'il faut proposer l'assistant ; rien n'est écrit |
//! | [`assistant_import_dossier`] | `allow-assistant-import-dossier` | vérifie un dossier choisi à la main ; rien n'est écrit |
//! | [`assistant_import_faire`] | `allow-assistant-import-faire` | source du profil (ou nouveau profil), puis copie vérifiée |
//!
//! La page rend, pour une source trouvée, son rang et le dossier qu'on lui a montré (vérifiés contre la dernière
//! recherche) ; pour un dossier choisi à la main, le texte saisi (vérifié de nouveau ici). Les sources sont toujours
//! revérifiées juste avant la copie.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use jlvi_core::config;
use jlvi_core::examen_sauvegardes;
use jlvi_core::machine;
use jlvi_core::nouveaux_profils;
use jlvi_core::profils;
use jlvi_core::sources_sauvegardes::{self, Emplacements, SourceTrouvee};
use jlvi_core::textes::{texte, texte_avec};
use serde::{Deserialize, Serialize};

use crate::commandes_gestion::{
    ModelesVue, en_tache_de_fond, importer_sauvegardes_de, modele_par_identifiant, modeles, profils_de_la_racine,
    texte_recu,
};
use crate::commandes_jouer::{Contexte, EtatJouer};
use crate::commandes_partie::trouver_profil;

/// Commandes de ce module, dans l'ordre de `build.rs`.
#[cfg(test)]
pub const COMMANDES_IMPORT: &[&str] = &[
    "textes_import",
    "assistant_import",
    "assistant_import_dossier",
    "assistant_import_faire",
];

/// Textes de `fr.json` demandés par `ui\src\pages\import-sauvegardes.ts` ([`textes_import`]). Un test relit ce fichier :
/// chaque clé citée est ici, et chaque clé d'ici est citée.
pub const CLES_IMPORT: &[&str] = &[
    "import.assistant.bouton",
    "import.assistant.titre",
    "import.assistant.intro",
    "import.assistant.garantie",
    "import.assistant.recherche",
    "import.assistant.etape_source",
    "import.assistant.etape_profil",
    "import.assistant.etape_confirmation",
    "import.assistant.histoires",
    "import.assistant.choisir",
    "import.assistant.choisir_dossier",
    "import.assistant.dossier_libelle",
    "import.assistant.dossier_verifier",
    "import.assistant.relancer",
    "import.assistant.profil_aide",
    "import.assistant.sans_copie",
    "import.assistant.a_une_copie",
    "import.assistant.copie_existe",
    "import.assistant.nouveau",
    "import.assistant.aucun_profil",
    "import.assistant.suivant",
    "import.assistant.retour",
    "import.assistant.de",
    "import.assistant.vers_profil",
    "import.assistant.vers_nouveau",
    "import.assistant.verifications",
    "import.assistant.copier",
    "import.assistant.copie_en_cours",
    "import.assistant.fait_titre",
    "import.assistant.voir_profil",
    "import.assistant.proposition_titre",
    "import.assistant.proposition",
    "import.assistant.plus_tard",
    "import.assistant.choix_profil",
    "assistant.browse",
    "assistant.paquet",
    "assistant.jeu",
    "assistant.paquet_error",
    "assistant.jeu_error",
    "profils.creation.nom",
    "profils.creation.libelle",
    "commun.annuler",
    "commun.fermer",
    "commun.patienter",
];

/// Clés de `fr.json` employées par le Rust de ce module.
#[cfg_attr(not(windows), allow(dead_code))]
pub const CLES_RUST: &[&str] = &[
    "import.assistant.derniere",
    "import.assistant.derniere_inconnue",
    "import.assistant.fichiers",
    "import.assistant.fichiers_plus",
    "import.assistant.trouvees",
    "import.assistant.aucune",
    "import.assistant.copie_existe",
    "import.assistant.fait",
    "import.assistant.cree_import_refuse",
    "import.assistant.copie_nouveau_existe",
    "import.assistant.choix_profil",
    "profils.sauvegardes.source_changee",
    "erreur.interne",
];

/// Dernière recherche des sources, pour vérifier le rang et le dossier que la page rend.
static DERNIERE_RECHERCHE: Mutex<Option<Vec<SourceTrouvee>>> = Mutex::new(None);

// ---------------------------------------------------------------------------------------------------------------
// Vues
// ---------------------------------------------------------------------------------------------------------------

/// Une source proposée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceVue {
    /// Rang dans la dernière recherche ; `None` pour un dossier choisi à la main.
    pub rang: Option<usize>,
    /// Identifiant du lanceur (`vodka`, `larp`…) et son nom affiché.
    pub lanceur_id: String,
    pub lanceur: String,
    pub dossier: String,
    /// « Dernière sauvegarde : le … à … ».
    pub derniere: String,
    /// « Fichiers : 1 204 ».
    pub fichiers: String,
    /// Sauvegardes d'histoire lisibles.
    pub histoires: u64,
}

/// Un profil, et s'il a déjà sa copie des sauvegardes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfilImportVue {
    pub nom: String,
    pub libelle: String,
    pub copie: String,
    pub copie_existe: bool,
}

/// Réponse de [`assistant_import`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AssistantVue {
    /// Au moins une source, et aucun profil n'a encore de copie : l'assistant est proposé de lui-même.
    pub proposer: bool,
    pub sources: Vec<SourceVue>,
    /// « Sauvegardes trouvées sur ce PC : N… », ou « Aucune sauvegarde… ».
    pub message: String,
    pub profils: Vec<ProfilImportVue>,
    pub modeles: ModelesVue,
    /// Dossier des copies des nouveaux profils (`<racine>\donnees`), pour montrer la copie d'un nouveau profil.
    pub dossier_des_copies: String,
}

/// Résultat de [`assistant_import_faire`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResultatImportVue {
    /// `fait`, ou `copie_existe` (rien n'est fait : proposer un nouveau profil ou annuler).
    pub etat: String,
    pub profil: String,
    pub message: String,
    /// Lignes de `importer-sauvegardes`.
    pub lignes: Vec<String>,
}

/// La source choisie par la page.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemandeSource {
    /// Rang d'une source trouvée ; absent pour un dossier choisi à la main.
    pub rang: Option<usize>,
    /// Le dossier montré (source trouvée) ou saisi (dossier choisi à la main).
    pub dossier: String,
}

/// Un nouveau profil demandé par la page.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemandeNouveauProfil {
    pub paquet: Option<String>,
    pub jeu: Option<String>,
    pub modele: String,
    pub nom: String,
    pub libelle: String,
}

/// Ce que la page demande à la dernière étape : un profil existant, ou un nouveau.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemandeImport {
    pub source: DemandeSource,
    pub profil: Option<String>,
    pub nouveau: Option<DemandeNouveauProfil>,
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes
// ---------------------------------------------------------------------------------------------------------------

/// Textes de l'assistant.
#[tauri::command]
pub fn textes_import() -> BTreeMap<&'static str, String> {
    CLES_IMPORT.iter().map(|&cle| (cle, texte(cle))).collect()
}

/// Sources, profils et modèles. La recherche (jeux et paquets de ce PC compris) est gardée pour la session : `relire`
/// la refait.
#[tauri::command]
pub async fn assistant_import(jouer: tauri::State<'_, EtatJouer>, relire: bool) -> Result<AssistantVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || {
        let config = contexte.charger_config()?;
        let gardee = (!relire)
            .then(|| {
                DERNIERE_RECHERCHE
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
            })
            .flatten();
        let sources = match gardee {
            Some(sources) => sources,
            None => {
                let trouvailles = machine::rechercher_jeux_et_paquets();
                let mut emplacements = Emplacements::de_la_session(Vec::new());
                emplacements
                    .jeux
                    .extend(trouvailles.jeux.iter().map(|jeu| PathBuf::from(&jeu.dossier)));
                emplacements.jeux.extend(
                    trouvailles
                        .paquets
                        .iter()
                        .filter_map(|paquet| paquet.jeu.as_ref().map(PathBuf::from)),
                );
                emplacements.paquets = trouvailles
                    .paquets
                    .iter()
                    .map(|paquet| PathBuf::from(&paquet.dossier))
                    .collect();
                chercher(&config, emplacements)?
            }
        };
        *DERNIERE_RECHERCHE.lock().unwrap_or_else(PoisonError::into_inner) = Some(sources.clone());
        assistant(&contexte, &sources)
    })
    .await
}

/// Vérifie un dossier choisi à la main.
#[tauri::command]
pub async fn assistant_import_dossier(
    jouer: tauri::State<'_, EtatJouer>,
    dossier: String,
) -> Result<SourceVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || dossier_choisi(&contexte, &dossier).map(|source| vue_source(None, &source))).await
}

/// Fait l'import demandé.
#[tauri::command]
pub async fn assistant_import_faire(
    jouer: tauri::State<'_, EtatJouer>,
    demande: DemandeImport,
) -> Result<ResultatImportVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || {
        let connues = DERNIERE_RECHERCHE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_default();
        faire(&contexte, &demande, &connues)
    })
    .await
}

// ---------------------------------------------------------------------------------------------------------------
// Logique (testée sans fenêtre)
// ---------------------------------------------------------------------------------------------------------------

/// Les sources de `emplacements` et du dossier du jeu de chaque profil, hors de la racine de JLVI.
pub fn chercher(config: &config::Config, mut emplacements: Emplacements) -> Result<Vec<SourceTrouvee>, String> {
    for profil in profils_de_la_racine(config)? {
        if let Ok(jeu) = profil.dossier_jeu()
            && !emplacements.jeux.contains(&jeu)
        {
            emplacements.jeux.push(jeu);
        }
    }
    if let Some(jeu) = &config.dossier_du_jeu
        && !emplacements.jeux.contains(jeu)
    {
        emplacements.jeux.push(jeu.clone());
    }
    Ok(sources_sauvegardes::chercher(
        &emplacements,
        std::slice::from_ref(&config.racine),
    ))
}

/// La vue de l'assistant pour ces sources.
pub fn assistant(contexte: &Contexte, sources: &[SourceTrouvee]) -> Result<AssistantVue, String> {
    let config = contexte.charger_config()?;
    let profils: Vec<ProfilImportVue> = profils_de_la_racine(&config)?
        .into_iter()
        .map(|profil| {
            let copie = profil.chemin_donnees(&config.racine);
            ProfilImportVue {
                copie_existe: existe(&copie),
                copie: copie.display().to_string(),
                nom: profil.nom,
                libelle: profil.libelle,
            }
        })
        .collect();
    let message = if sources.is_empty() {
        texte("import.assistant.aucune")
    } else {
        texte_avec("import.assistant.trouvees", &[("nombre", &sources.len().to_string())])
    };
    Ok(AssistantVue {
        proposer: !sources.is_empty() && profils.iter().all(|profil| !profil.copie_existe),
        sources: sources
            .iter()
            .enumerate()
            .map(|(rang, source)| vue_source(Some(rang), source))
            .collect(),
        message,
        profils,
        modeles: modeles(contexte)?,
        dossier_des_copies: config.racine.join("donnees").display().to_string(),
    })
}

/// Un dossier choisi à la main, vérifié.
pub fn dossier_choisi(contexte: &Contexte, dossier: &str) -> Result<SourceTrouvee, String> {
    let config = contexte.charger_config()?;
    let dossier = texte_recu_chemin(dossier)?;
    sources_sauvegardes::examiner_dossier_choisi(Path::new(dossier), std::slice::from_ref(&config.racine))
}

/// L'import demandé, avec les sources de la dernière recherche (`connues`).
pub fn faire(
    contexte: &Contexte,
    demande: &DemandeImport,
    connues: &[SourceTrouvee],
) -> Result<ResultatImportVue, String> {
    let config = contexte.charger_config()?;
    let exclus = std::slice::from_ref(&config.racine);
    let dossier = texte_recu_chemin(&demande.source.dossier)?;
    let source = match demande.source.rang {
        Some(rang) => {
            let connue = connues
                .get(rang)
                .filter(|connue| {
                    sources_sauvegardes::cle(&connue.dossier) == sources_sauvegardes::cle(Path::new(dossier))
                })
                .ok_or_else(|| texte("profils.sauvegardes.source_changee"))?;
            sources_sauvegardes::verifier_source(&connue.dossier, connue.lanceur, exclus)?
        }
        None => sources_sauvegardes::examiner_dossier_choisi(Path::new(dossier), exclus)?,
    };
    match (&demande.profil, &demande.nouveau) {
        (Some(profil), None) => vers_profil_existant(contexte, &config, profil, &source),
        (None, Some(nouveau)) => vers_nouveau_profil(contexte, &config, nouveau, &source),
        _ => Err(texte("import.assistant.choix_profil")),
    }
}

fn vers_profil_existant(
    contexte: &Contexte,
    config: &config::Config,
    profil: &str,
    source: &SourceTrouvee,
) -> Result<ResultatImportVue, String> {
    let (profil, _) = trouver_profil(contexte, profil)?;
    let copie = profil.chemin_donnees(&config.racine);
    if existe(&copie) {
        // Jamais d'écrasement : rien n'est écrit, la page propose un nouveau profil ou l'annulation.
        return Ok(ResultatImportVue {
            etat: "copie_existe".to_owned(),
            message: texte_avec(
                "import.assistant.copie_existe",
                &[("profil", &profil.nom), ("dossier", &copie.display().to_string())],
            ),
            profil: profil.nom,
            lignes: Vec::new(),
        });
    }
    let ancienne = profil.source_des_sauvegardes.clone();
    let change = sources_sauvegardes::cle(Path::new(&ancienne)) != sources_sauvegardes::cle(&source.dossier);
    if change {
        ecrire_source(contexte, &profil.nom, &source.dossier.display().to_string())?;
    }
    match importer_sauvegardes_de(contexte, &profil.nom) {
        Ok(import) => Ok(fait(profil.nom, import.lignes)),
        Err(refus) => {
            if change {
                // Le profil reprend la source d'avant : un import refusé ne change rien.
                let _ = ecrire_source(contexte, &profil.nom, &ancienne);
            }
            Err(refus)
        }
    }
}

fn vers_nouveau_profil(
    contexte: &Contexte,
    config: &config::Config,
    demande: &DemandeNouveauProfil,
    source: &SourceTrouvee,
) -> Result<ResultatImportVue, String> {
    if demande.modele == "jlvi" {
        use crate::commandes_gestion::assistant_dossiers;
        use crate::commandes_parametres::{Demande, faire};
        let paquet = assistant_dossiers("paquet".into(), demande.paquet.clone())
            .ok_or_else(|| texte("assistant.paquet_error"))?;
        let jeu = assistant_dossiers("jeu".into(), demande.jeu.clone()).ok_or_else(|| texte("assistant.jeu_error"))?;
        let nom = demande.nom.trim();
        nouveaux_profils::verifier_nom(nom, &config.dossier_profils())?;
        let copie = config.racine.join("donnees").join(nom);
        if existe(&copie) {
            return Err(texte_avec(
                "import.assistant.copie_nouveau_existe",
                &[("profil", nom), ("dossier", &copie.display().to_string())],
            ));
        }
        let fichier = contexte
            .config
            .as_ref()
            .ok_or_else(|| texte_avec("erreur.interne", &[("detail", "jlvi.json")]))?;
        let nouveau = jlvi_core::edition::NouveauProfil {
            nom: nom.to_owned(),
            libelle: texte_recu(&demande.libelle)
                .ok()
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            paquet,
            exe: Some("jlvi.exe".into()),
            famille: Some("jlvi".into()),
            sha256: None,
            jeu: Some(jeu),
            source_des_sauvegardes: source.dossier.display().to_string(),
        };
        faire(fichier, Demande::CreerProfil(nouveau)).map_err(|e| e.message)?;
        return importer_sauvegardes_de(contexte, nom)
            .map(|import| fait(nom.to_owned(), import.lignes))
            .map_err(|refus| {
                texte_avec(
                    "import.assistant.cree_import_refuse",
                    &[("profil", nom), ("raison", &refus)],
                )
            });
    }
    let modele = modele_par_identifiant(config, &demande.modele)?;
    let nom = demande.nom.trim();
    let dossier_profils = config.dossier_profils();
    nouveaux_profils::verifier_nom(nom, &dossier_profils)?;
    let mut nouveau = nouveaux_profils::deriver(&modele, nom, texte_recu(&demande.libelle).unwrap_or_default());
    nouveau.source_des_sauvegardes = source.dossier.display().to_string();
    // Un modèle sans dossier du jeu lisible (exemple du dépôt) prend celui que la page Machine a trouvé.
    if !nouveau.dossier_jeu().is_ok_and(|jeu| jeu.is_dir())
        && let Some(jeu) = config.dossier_du_jeu.as_ref().filter(|jeu| jeu.is_dir())
    {
        nouveau.jeu = Some(jeu.display().to_string());
    }
    let copie = nouveau.chemin_donnees(&config.racine);
    if existe(&copie) {
        return Err(texte_avec(
            "import.assistant.copie_nouveau_existe",
            &[("profil", nom), ("dossier", &copie.display().to_string())],
        ));
    }
    profils::ecrire_profil(&dossier_profils, &nouveau, Some(&config.racine)).map_err(|erreur| erreur.texte())?;
    match importer_sauvegardes_de(contexte, &nouveau.nom) {
        Ok(import) => Ok(fait(nouveau.nom, import.lignes)),
        Err(refus) => Err(texte_avec(
            "import.assistant.cree_import_refuse",
            &[("profil", &nouveau.nom), ("raison", &refus)],
        )),
    }
}

/// `source_des_sauvegardes` du profil, avec les contrôles de la page Paramètres (hors mode avancé).
fn ecrire_source(contexte: &Contexte, profil: &str, valeur: &str) -> Result<(), String> {
    let fichier = contexte
        .config
        .clone()
        .ok_or_else(|| texte_avec("erreur.interne", &[("detail", "jlvi.json")]))?;
    crate::commandes_parametres::faire(
        &fichier,
        crate::commandes_parametres::Demande::ModifierProfil {
            profil: profil.to_owned(),
            cle: "source_des_sauvegardes".to_owned(),
            saisie: valeur.to_owned(),
            avance: false,
        },
    )
    .map(|_| ())
    .map_err(|echec| echec.message)
}

fn fait(profil: String, lignes: Vec<String>) -> ResultatImportVue {
    ResultatImportVue {
        etat: "fait".to_owned(),
        message: texte_avec("import.assistant.fait", &[("profil", &profil)]),
        profil,
        lignes,
    }
}

/// Une source pour la page.
fn vue_source(rang: Option<usize>, source: &SourceTrouvee) -> SourceVue {
    let derniere = match source
        .examen
        .plus_recente
        .and_then(examen_sauvegardes::date_et_heure_locales)
    {
        Some((date, heure)) => texte_avec("import.assistant.derniere", &[("date", &date), ("heure", &heure)]),
        None => texte("import.assistant.derniere_inconnue"),
    };
    let nombre = entier(source.fichiers);
    let fichiers = if source.fichiers_complet {
        texte_avec("import.assistant.fichiers", &[("fichiers", &nombre)])
    } else {
        texte_avec("import.assistant.fichiers_plus", &[("fichiers", &nombre)])
    };
    SourceVue {
        rang,
        lanceur_id: source.lanceur.identifiant().to_owned(),
        lanceur: source.lanceur.nom(),
        dossier: source.dossier.display().to_string(),
        derniere,
        fichiers,
        histoires: source.examen.histoires,
    }
}

/// Entier avec espace insécable des milliers (« 1 204 »).
fn entier(nombre: u64) -> String {
    let chiffres = nombre.to_string();
    let mut sortie = String::new();
    for (rang, chiffre) in chiffres.chars().enumerate() {
        if rang > 0 && (chiffres.len() - rang).is_multiple_of(3) {
            sortie.push('\u{a0}');
        }
        sortie.push(chiffre);
    }
    sortie
}

/// Le chemin existe (dossier, fichier, lien ou jonction) : une copie est déjà là.
fn existe(chemin: &Path) -> bool {
    fs::symlink_metadata(chemin).is_ok()
}

/// Un chemin reçu de la page : au plus 1 024 caractères, sans caractère de contrôle.
fn texte_recu_chemin(texte_page: &str) -> Result<&str, String> {
    let texte_page = texte_page.trim().trim_matches('"').trim();
    if texte_page.is_empty() || texte_page.chars().count() > 1024 || texte_page.chars().any(char::is_control) {
        return Err(texte_avec(
            "import.manuel.relatif",
            &[(
                "dossier",
                &texte_page
                    .chars()
                    .take(120)
                    .filter(|c| !c.is_control())
                    .collect::<String>(),
            )],
        ));
    }
    Ok(texte_page)
}

#[cfg(test)]
mod tests;
