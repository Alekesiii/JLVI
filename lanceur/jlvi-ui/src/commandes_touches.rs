//! Commandes de la page Touches : les touches du clavier et de la souris d'un profil, lues et changées par
//! [`jlvi_core::touches`], comme `jlvi-launcher.exe touches`.
//!
//! | Commande | Permission | Ce qu'elle fait |
//! |---|---|---|
//! | [`textes_touches`] | `allow-textes-touches` | textes de `fr.json` de la page ([`CLES_TOUCHES`]) |
//! | [`lire_touches`] | `allow-lire-touches` | profils, touches et réglages en vigueur groupe par groupe, valeurs du paquet, conflits, problèmes, noms des touches ; rien n'est écrit |
//! | [`modifier_touche`] | `allow-modifier-touche` | pose une action (noms de touches séparés par des virgules, ou `none`) ou un réglage (`KeyboardLayout` compris : un mode par position remet d'abord les lettres que « Adapter » avait échangées) ; ajoute ou retire une touche d'une action, sur le fichier tel qu'il est sur le disque |
//! | [`remettre_touches`] | `allow-remettre-touches` | une action ou un réglage, ou tout le fichier (après confirmation), comme le paquet |
//! | [`adapter_touches`] | `allow-adapter-touches` | échange les lettres pour un clavier AZERTY ou QWERTZ (une seule fois), ou les remet comme sur un clavier QWERTY, après confirmation |
//! | [`exporter_touches`] | `allow-exporter-touches` | écrit les touches en vigueur dans `<racine>\touches\exports`, et rend leur texte |
//! | [`importer_touches`] | `allow-importer-touches` | remplace les touches du profil par le contenu d'un fichier choisi par la page, vérifié en entier, après confirmation |
//!
//! La page ne donne jamais de chemin : un nom de profil, un nom d'action ou de réglage, une valeur, ou le contenu
//! d'un fichier qu'elle a lu elle-même (au plus [`touches::TAILLE_MAX`] octets). Chaque commande relit le fichier sur
//! le disque avant d'écrire : le menu F10 de la couche a pu le réécrire pendant que la page était ouverte. Chaque écriture va dans
//! `<racine>\touches\<PROFIL>.ini` seulement, contrôlée contre les dossiers protégés du profil
//! ([`gardes::proteges_des_donnees`] : jeu, paquet, sauvegardes, autres lanceurs).

use std::collections::BTreeMap;

use jlvi_core::config::Config;
use jlvi_core::gardes;
use jlvi_core::profils::{self, Profil};
use jlvi_core::textes::{texte, texte_avec};
use jlvi_core::touches::{self, Changement, Disposition, Ecriture, Etat, Genre, Groupe};
use serde::Serialize;

use crate::commandes_jouer::{Contexte, EtatJouer};
use crate::commandes_partie::trouver_profil;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_TOUCHES: &[&str] = &[
    "textes_touches",
    "lire_touches",
    "modifier_touche",
    "remettre_touches",
    "adapter_touches",
    "exporter_touches",
    "importer_touches",
];

/// Clés de `fr.json` que la page Touches (`ui\src\pages\touches.ts`) demande par [`textes_touches`]. Le test
/// `cles_de_la_page_declarees` relit la page : chaque clé citée est ici, et chaque clé d'ici y est citée.
pub const CLES_TOUCHES: &[&str] = &[
    "onglet.touches",
    "commun.annuler",
    "commun.copier",
    "commun.copie_faite",
    "commun.patienter",
    "jouer.profil",
    "touches.titre",
    "touches.intro",
    "touches.en_direct",
    "touches.en_direct_ecrase",
    "touches.details",
    "touches.partie_en_cours",
    "touches.aucune_touche",
    "touches.modifiee",
    "touches.une_seule",
    "touches.active",
    "touches.desactive",
    "touches.groupes",
    "touches.bouton.changer",
    "touches.bouton.ajouter",
    "touches.bouton.retirer",
    "touches.bouton.paquet",
    "touches.bouton.retirer_touche",
    "touches.bouton.exporter",
    "touches.bouton.importer",
    "touches.bouton.tout_remettre",
    "touches.bouton.adapter",
    "touches.bouton.remettre_qwerty",
    "touches.capture",
    "touches.capture_annulee",
    "touches.capture_inconnue",
    "touches.imprimee",
    "touches.disposition.titre",
    "touches.disposition.azerty",
    "touches.disposition.qwertz",
    "touches.disposition.inconnue",
    "touches.disposition.detectee",
    "touches.disposition.lecture",
    "touches.disposition.lecture_aide",
    "touches.disposition.clavier",
    "touches.disposition.variable",
    "touches.disposition.adaptee",
    "touches.disposition.adapter_inutile",
    "touches.disposition.double_echange",
    "touches.conflits.titre",
    "touches.conflits.aucun",
    "touches.problemes.titre",
    "touches.problemes.bloquant",
    "touches.import.choisir",
    "touches.import.aide",
    "touches.export.aide",
    "touches.echanges.azerty",
    "touches.echanges.qwertz",
    "touches.refus.import_trop_grand",
    "confirmation.touches_tout.titre",
    "confirmation.touches_tout.texte",
    "confirmation.touches_tout.bouton",
    "confirmation.touches_adapter.titre",
    "confirmation.touches_adapter.texte",
    "confirmation.touches_adapter.bouton",
    "confirmation.touches_qwerty.titre",
    "confirmation.touches_qwerty.texte",
    "confirmation.touches_qwerty.bouton",
    "confirmation.touches_import.titre",
    "confirmation.touches_import.texte",
    "confirmation.touches_import.bouton",
];

/// Longueur maximale d'un nom d'action ou d'une valeur reçus de la page.
const LONGUEUR_TEXTE_MAX: usize = 256;

// ---------------------------------------------------------------------------------------------------------------
// Vues
// ---------------------------------------------------------------------------------------------------------------

/// Une touche d'une action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToucheVue {
    /// Nom pour la couche (`Space`, `Mouse1`…).
    pub nom: String,
    /// Précision d'un bouton de la souris (« clic gauche »).
    pub precision: Option<String>,
    /// La touche est dans un conflit.
    pub conflit: bool,
}

/// Une action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionVue {
    pub cle: String,
    pub libelle: String,
    pub description: String,
    /// L'action ne prend qu'une seule touche.
    pub une_seule: bool,
    pub touches: Vec<ToucheVue>,
    /// Valeur à écrire telle quelle (`Shift, Enter`, `none`).
    pub valeur: String,
    /// « Paquet : … ».
    pub paquet: String,
    /// La valeur diffère de celle du paquet.
    pub modifiee: bool,
}

/// Une valeur permise d'un réglage à choix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChoixVue {
    pub valeur: String,
    pub libelle: String,
}

/// Un réglage.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReglageVue {
    pub cle: String,
    pub libelle: String,
    pub description: String,
    /// `nombre`, `interrupteur` ou `choix`.
    pub genre: &'static str,
    /// Valeur telle qu'écrite dans le fichier (point décimal, `1`/`0`, valeur de choix).
    pub valeur: String,
    /// Valeur à afficher (virgule décimale, libellé du choix).
    pub valeur_affichee: String,
    /// « Paquet : … ».
    pub paquet: String,
    pub modifie: bool,
    /// Curseur d'un nombre : bornes et pas.
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub pas: Option<f64>,
    pub choix: Vec<ChoixVue>,
}

/// Un groupe de la page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroupeVue {
    pub id: &'static str,
    pub libelle: String,
    pub actions: Vec<ActionVue>,
    pub reglages: Vec<ReglageVue>,
}

/// Un problème du fichier en vigueur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProblemeVue {
    pub message: String,
    /// La couche refuserait le fichier entier.
    pub bloquant: bool,
}

/// Une touche qui a un nom pour la couche : la page nomme la touche appuyée par sa touche virtuelle de Windows
/// (`KeyboardEvent.keyCode` sous WebView2), comme la couche la lit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NomVue {
    pub touche: u8,
    pub nom: String,
}

/// Comment la couche lira les lettres du fichier, et ce que « Adapter les lettres » y a fait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DispositionVue {
    /// `KeyboardLayout` du fichier : `auto`, `physical`, `azerty` ou `qwertz`.
    pub fichier: String,
    /// `LARP_KEYBOARD_LAYOUT` du profil, si elle est posée : elle l'emporte sur le fichier.
    pub variable: Option<String>,
    /// Le mode qui vaut.
    pub effective: String,
    /// Les modes, dans l'ordre, avec leur libellé.
    pub choix: Vec<ChoixVue>,
    /// Disposition dont « Adapter les lettres » a échangé les lettres (`azerty`, `qwertz`).
    pub adaptee: Option<&'static str>,
    /// « Adapter les lettres » a un sens : la couche lit la lettre imprimée sur la touche (`auto`).
    pub adapter_possible: bool,
    /// Lettres échangées par le bouton alors que la couche lit par position (le menu F10 a pu changer le mode) : JLVI
    /// les remettra avant la prochaine partie.
    pub double_echange: bool,
}

/// Réponse de [`lire_touches`] et des écritures.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TouchesVue {
    pub profils: Vec<String>,
    /// Profil montré ; `None` s'il n'y en a aucun.
    pub profil: Option<String>,
    /// Message quand aucun profil n'est enregistré.
    pub aucun_profil: Option<String>,
    /// Le profil a ses touches propres dans JLVI.
    pub personnalise: bool,
    /// `touches.fichier.personnalise` ou `touches.fichier.paquet`.
    pub fichier: String,
    /// D'où viennent les valeurs du paquet.
    pub base: String,
    /// Dossier des instantanés, cité par la confirmation.
    pub instantanes: String,
    pub remarques: Vec<String>,
    /// Lecture des lettres et adaptation ; `None` sans profil.
    pub disposition: Option<DispositionVue>,
    /// Une partie de ce profil, lancée par cette fenêtre, est en cours.
    pub partie_en_cours: bool,
    pub groupes: Vec<GroupeVue>,
    pub conflits: Vec<String>,
    pub problemes: Vec<ProblemeVue>,
    pub noms: Vec<NomVue>,
    /// Compte rendu de l'écriture qui vient d'être faite.
    pub message: Option<String>,
}

/// Réponse de [`exporter_touches`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportVue {
    pub fichier: String,
    pub message: String,
    /// Le texte exporté, pour le presse-papiers.
    pub texte: String,
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes Tauri
// ---------------------------------------------------------------------------------------------------------------

/// Textes de [`CLES_TOUCHES`], clé par clé.
#[tauri::command]
pub fn textes_touches() -> BTreeMap<&'static str, String> {
    CLES_TOUCHES.iter().map(|&cle| (cle, texte(cle))).collect()
}

/// Touches du profil demandé, sinon du profil par défaut, sinon du premier profil.
#[tauri::command]
pub async fn lire_touches(jouer: tauri::State<'_, EtatJouer>, profil: Option<String>) -> Result<TouchesVue, String> {
    let contexte = jouer.contexte().clone();
    let partie = partie_en_cours(&jouer);
    en_tache_de_fond(move || lire(&contexte, profil.as_deref(), partie.as_deref())).await
}

/// Pose une action ou un réglage ; avec `operation` à `ajouter` ou `retirer`, ajoute ou retire la touche `valeur` d'une
/// action, sur ses touches telles qu'elles sont sur le disque.
#[tauri::command]
pub async fn modifier_touche(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
    cle: String,
    valeur: String,
    operation: Option<String>,
) -> Result<TouchesVue, String> {
    let contexte = jouer.contexte().clone();
    let partie = partie_en_cours(&jouer);
    en_tache_de_fond(move || {
        let changement = changement_demande(&cle, &valeur, operation.as_deref())?;
        ecrire(&contexte, &profil, &changement, partie.as_deref())
    })
    .await
}

/// Le changement que demande [`modifier_touche`].
fn changement_demande(cle: &str, valeur: &str, operation: Option<&str>) -> Result<Changement, String> {
    let cle = texte_recu(cle)?.to_owned();
    let valeur = texte_recu(valeur)?.to_owned();
    Ok(match operation {
        None => Changement::Poser { cle, valeur },
        Some("ajouter") => Changement::AjouterTouche { cle, touche: valeur },
        Some("retirer") => Changement::RetirerTouche { cle, touche: valeur },
        Some(autre) => return Err(texte_avec("touches.refus.cle_inconnue", &[("cle", texte_recu(autre)?)])),
    })
}

/// Remet une action ou un réglage (`cle`), ou tout le fichier (`cle` absente, `confirme` exigé), comme le paquet.
#[tauri::command]
pub async fn remettre_touches(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
    cle: Option<String>,
    confirme: bool,
) -> Result<TouchesVue, String> {
    let contexte = jouer.contexte().clone();
    let partie = partie_en_cours(&jouer);
    en_tache_de_fond(move || {
        let changement = match &cle {
            Some(cle) => Changement::Defaut {
                cle: texte_recu(cle)?.to_owned(),
            },
            None if confirme => Changement::ToutDefaut,
            None => return Err(texte("touches.refus.non_confirme")),
        };
        ecrire(&contexte, &profil, &changement, partie.as_deref())
    })
    .await
}

/// Échange les lettres pour un clavier `azerty` ou `qwertz`, ou les remet comme sur un clavier QWERTY (`qwerty`), après
/// confirmation.
#[tauri::command]
pub async fn adapter_touches(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
    disposition: String,
    confirme: bool,
) -> Result<TouchesVue, String> {
    let contexte = jouer.contexte().clone();
    let partie = partie_en_cours(&jouer);
    en_tache_de_fond(move || {
        if !confirme {
            return Err(texte("touches.refus.non_confirme"));
        }
        let disposition = Disposition::depuis(&disposition)
            .ok_or_else(|| texte_avec("touches.refus.disposition", &[("valeur", &disposition)]))?;
        ecrire(&contexte, &profil, &Changement::Adapter(disposition), partie.as_deref())
    })
    .await
}

/// Exporte les touches en vigueur dans `<racine>\touches\exports`.
#[tauri::command]
pub async fn exporter_touches(jouer: tauri::State<'_, EtatJouer>, profil: String) -> Result<ExportVue, String> {
    let contexte = jouer.contexte().clone();
    en_tache_de_fond(move || exporter(&contexte, &profil)).await
}

/// Remplace les touches du profil par un fichier importé, après confirmation.
#[tauri::command]
pub async fn importer_touches(
    jouer: tauri::State<'_, EtatJouer>,
    profil: String,
    contenu: String,
    confirme: bool,
) -> Result<TouchesVue, String> {
    let contexte = jouer.contexte().clone();
    let partie = partie_en_cours(&jouer);
    en_tache_de_fond(move || {
        if !confirme {
            return Err(texte("touches.refus.non_confirme"));
        }
        ecrire(&contexte, &profil, &Changement::Importer { contenu }, partie.as_deref())
    })
    .await
}

/// Profil de la partie en cours lancée par cette fenêtre, s'il y en a une.
fn partie_en_cours(jouer: &EtatJouer) -> Option<String> {
    jouer
        .partie_courante()
        .filter(|partie| partie.en_cours)
        .map(|partie| partie.profil)
}

/// Travail hors du fil de la fenêtre.
async fn en_tache_de_fond<T: Send + 'static>(
    travail: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(travail)
        .await
        .map_err(|erreur| texte_avec("erreur.interne", &[("detail", &erreur.to_string())]))?
}

// ---------------------------------------------------------------------------------------------------------------
// Logique, testable sans Tauri
// ---------------------------------------------------------------------------------------------------------------

/// Texte reçu de la page : borné, sans caractère de contrôle.
fn texte_recu(valeur: &str) -> Result<&str, String> {
    if valeur.chars().count() > LONGUEUR_TEXTE_MAX || valeur.chars().any(char::is_control) {
        let affiche: String = valeur.chars().take(64).filter(|c| !c.is_control()).collect();
        return Err(texte_avec("touches.refus.cle_inconnue", &[("cle", &affiche)]));
    }
    Ok(valeur)
}

/// Profils valides de la racine, triés comme sur le disque.
fn profils_de(config: &Config) -> Result<Vec<Profil>, String> {
    let dossier = config.dossier_profils();
    if !dossier.is_dir() {
        return Ok(Vec::new());
    }
    Ok(profils::lire_dossier(&dossier, Some(&config.racine))
        .map_err(|erreur| erreur.texte())?
        .profils)
}

/// Vue des touches du profil demandé (sinon celui par défaut, sinon le premier).
pub fn lire(contexte: &Contexte, profil: Option<&str>, partie: Option<&str>) -> Result<TouchesVue, String> {
    let config = contexte.charger_config()?;
    let profils = profils_de(&config)?;
    let noms: Vec<String> = profils.iter().map(|p| p.nom.clone()).collect();
    let demande = profil
        .map(str::to_owned)
        .or_else(|| config.profil_par_defaut.clone())
        .filter(|nom| noms.iter().any(|n| n.eq_ignore_ascii_case(nom)))
        .or_else(|| noms.first().cloned());
    let Some(nom) = demande else {
        return Ok(TouchesVue {
            profils: noms,
            profil: None,
            aucun_profil: Some(texte_avec(
                "profils.aucun",
                &[("dossier", &config.dossier_profils().display().to_string())],
            )),
            personnalise: false,
            fichier: String::new(),
            base: String::new(),
            instantanes: String::new(),
            remarques: Vec::new(),
            disposition: None,
            partie_en_cours: false,
            groupes: Vec::new(),
            conflits: Vec::new(),
            problemes: Vec::new(),
            noms: noms_des_touches(),
            message: None,
        });
    };
    let (profil, config) = trouver_profil(contexte, &nom)?;
    let etat = touches::lire(&profil, &config.racine).map_err(|echec| echec.message)?;
    Ok(vue(&profil, &config, &etat, noms, partie))
}

/// Applique un changement, puis rend la vue relue, avec le compte rendu.
pub fn ecrire(
    contexte: &Contexte,
    profil: &str,
    changement: &Changement,
    partie: Option<&str>,
) -> Result<TouchesVue, String> {
    let (profil, config) = trouver_profil(contexte, profil)?;
    let jeu = profil.dossier_jeu().ok();
    let proteges = gardes::proteges_des_donnees(&profil, &config, jeu.as_deref());
    let compte = touches::appliquer(
        &Ecriture {
            racine: &config.racine,
            profil: &profil,
            proteges: &proteges,
        },
        changement,
    )
    .map_err(|echec| echec.message)?;
    let mut vue = lire(contexte, Some(&profil.nom), partie)?;
    let mut message = compte.message;
    if !compte.inchange {
        message.push(' ');
        message.push_str(&texte("touches.ecrit.prochaine_partie"));
    }
    vue.message = Some(message);
    Ok(vue)
}

/// Export dans `<racine>\touches\exports`.
pub fn exporter(contexte: &Contexte, profil: &str) -> Result<ExportVue, String> {
    let (profil, config) = trouver_profil(contexte, profil)?;
    let jeu = profil.dossier_jeu().ok();
    let proteges = gardes::proteges_des_donnees(&profil, &config, jeu.as_deref());
    let ecriture = Ecriture {
        racine: &config.racine,
        profil: &profil,
        proteges: &proteges,
    };
    let fichier = touches::exporter_dans_la_racine(&ecriture).map_err(|echec| echec.message)?;
    let texte_exporte = touches::lire_fichier(&fichier).map_err(|echec| echec.message)?.texte();
    let fichier = fichier.display().to_string();
    Ok(ExportVue {
        message: texte_avec(
            "touches.ecrit.exporte",
            &[("profil", &profil.nom), ("fichier", &fichier)],
        ),
        fichier,
        texte: texte_exporte,
    })
}

fn noms_des_touches() -> Vec<NomVue> {
    touches::catalogue::touches_nommees()
        .into_iter()
        .map(|(touche, nom)| NomVue { touche, nom })
        .collect()
}

/// Valeur affichée d'un nombre, dans la langue choisie (virgule décimale en français, point en anglais).
fn nombre_affiche(valeur: &str) -> String {
    jlvi_core::nombres::nombre(valeur)
}

fn vue(profil: &Profil, config: &Config, etat: &Etat, profils: Vec<String>, partie: Option<&str>) -> TouchesVue {
    let base = &etat.base.fichier;
    let conflits = etat.conflits();
    let en_conflit = |cle: &str, nom: &str| {
        conflits
            .iter()
            .any(|c| c.actions.contains(&cle) && c.touche.eq_ignore_ascii_case(nom))
    };
    let groupes = Groupe::TOUS
        .iter()
        .map(|&groupe| GroupeVue {
            id: groupe.identifiant(),
            libelle: touches::libelle_groupe(groupe),
            actions: touches::ACTIONS
                .iter()
                .filter(|a| a.groupe == groupe)
                .map(|action| {
                    let courant = etat.courant.touches_de(action);
                    let paquet = base.touches_de(action);
                    let touches_vues = courant
                        .noms
                        .iter()
                        .map(|nom| ToucheVue {
                            nom: nom.clone(),
                            precision: touches::touche_virtuelle(nom).and_then(touches::precision_souris),
                            conflit: en_conflit(action.cle, nom),
                        })
                        .collect();
                    ActionVue {
                        cle: action.cle.to_owned(),
                        libelle: touches::libelle_action(action.cle),
                        description: touches::description_action(action.cle),
                        une_seule: action.nature == touches::Nature::Une,
                        touches: touches_vues,
                        valeur: courant.texte(),
                        paquet: texte_avec(
                            "touches.valeur_paquet",
                            &[(
                                "defaut",
                                &if paquet.noms.is_empty() {
                                    texte("touches.aucune_touche")
                                } else {
                                    paquet.noms.join(", ")
                                },
                            )],
                        ),
                        modifiee: courant.virtuelles != paquet.virtuelles || courant.noms != paquet.noms,
                    }
                })
                .collect(),
            // La lecture des lettres est montrée en tête de la page, avec la disposition du clavier.
            reglages: touches::REGLAGES
                .iter()
                .filter(|r| r.groupe == groupe && r.cle != touches::REGLAGE_DISPOSITION)
                .map(|reglage| vue_reglage(reglage, &etat.courant, base))
                .collect(),
        })
        .collect();
    let fichier = etat.fichier.display().to_string();
    TouchesVue {
        profils,
        profil: Some(profil.nom.clone()),
        aucun_profil: None,
        personnalise: etat.personnalise,
        fichier: texte_avec(
            if etat.personnalise {
                "touches.fichier.personnalise"
            } else {
                "touches.fichier.paquet"
            },
            &[("profil", &profil.nom), ("fichier", &fichier)],
        ),
        base: etat.base.description(),
        instantanes: config.racine.join(touches::DOSSIER_INSTANTANES).display().to_string(),
        remarques: touches::remarques_du_profil(profil),
        disposition: Some(vue_disposition(profil, etat)),
        partie_en_cours: partie.is_some_and(|nom| nom.eq_ignore_ascii_case(&profil.nom)),
        groupes,
        conflits: conflits.iter().map(touches::Conflit::message).collect(),
        problemes: etat
            .problemes()
            .iter()
            .map(|p| ProblemeVue {
                message: p.message(),
                bloquant: p.bloquant(),
            })
            .collect(),
        noms: noms_des_touches(),
        message: None,
    }
}

fn vue_disposition(profil: &Profil, etat: &Etat) -> DispositionVue {
    let lecture = touches::lecture_des_lettres(profil, &etat.courant);
    let adaptee = touches::disposition_adaptee(etat);
    let choix = match touches::reglage_nomme(touches::REGLAGE_DISPOSITION).map(|r| r.genre) {
        Some(Genre::Choix { valeurs, .. }) => valeurs
            .iter()
            .map(|v| ChoixVue {
                valeur: (*v).to_owned(),
                libelle: touches::libelle_choix(touches::REGLAGE_DISPOSITION, v),
            })
            .collect(),
        _ => Vec::new(),
    };
    DispositionVue {
        adapter_possible: lecture.par_lettres_imprimees(),
        double_echange: adaptee.is_some() && !lecture.par_lettres_imprimees(),
        adaptee: adaptee.map(Disposition::identifiant),
        fichier: lecture.fichier,
        variable: lecture.variable,
        effective: lecture.effective,
        choix,
    }
}

fn vue_reglage(reglage: &touches::Reglage, courant: &touches::Fichier, base: &touches::Fichier) -> ReglageVue {
    let (valeur, _) = courant.valeur_de(reglage);
    let (paquet, _) = base.valeur_de(reglage);
    let affichee = |valeur: &str| -> String {
        match reglage.genre {
            Genre::Nombre { .. } => nombre_affiche(valeur),
            Genre::Interrupteur => texte(if valeur == "1" {
                "touches.active"
            } else {
                "touches.desactive"
            }),
            Genre::Choix { valeurs, .. } if valeurs.contains(&valeur) => touches::libelle_choix(reglage.cle, valeur),
            Genre::Choix { .. } => valeur.to_owned(),
        }
    };
    let (genre, min, max, pas, choix) = match reglage.genre {
        Genre::Nombre { pas, curseur, .. } => ("nombre", Some(curseur.0), Some(curseur.1), Some(pas), Vec::new()),
        Genre::Interrupteur => ("interrupteur", None, None, None, Vec::new()),
        Genre::Choix { valeurs, .. } => (
            "choix",
            None,
            None,
            None,
            valeurs
                .iter()
                .map(|v| ChoixVue {
                    valeur: (*v).to_owned(),
                    libelle: touches::libelle_choix(reglage.cle, v),
                })
                .collect(),
        ),
    };
    ReglageVue {
        cle: reglage.cle.to_owned(),
        libelle: touches::libelle_reglage(reglage.cle),
        description: touches::description_reglage(reglage.cle),
        genre,
        valeur_affichee: affichee(&valeur),
        paquet: texte_avec("touches.valeur_paquet", &[("defaut", &affichee(&paquet))]),
        modifie: valeur != paquet,
        valeur,
        min,
        max,
        pas,
        choix,
    }
}

#[cfg(test)]
mod tests;
