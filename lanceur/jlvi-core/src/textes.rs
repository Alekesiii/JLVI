//! Textes visibles, en français ou en anglais (tâche T10, fonction 12 du par. 4.1 ; anglais : jalon 213).
//!
//! Tous les textes visibles du lanceur viennent de `jlvi-core\textes\fr.json`, un objet plat « clé → texte »
//! décrit dans `jlvi-core\textes\README.md`, ou de sa traduction `en.json`, qui a exactement les mêmes clés et les
//! mêmes paramètres (test `parite_stricte_fr_en`, outil `outils\synchroniser-textes.ps1`). Les deux fichiers sont
//! embarqués dans le binaire à la compilation : rien n'est lu sur le disque à l'exécution.
//!
//! - [`texte`] rend le texte d'une clé dans la langue choisie ([`langue`]) ;
//! - [`texte_avec`] remplace en plus les paramètres `{nom}` par leurs valeurs, déjà mises en forme par l'appelant
//!   (virgule décimale, espace insécable des milliers…) ;
//! - [`texte_dans`] et [`texte_avec_dans`] font de même dans une langue donnée, sans toucher au choix du processus ;
//! - une clé absente de `en.json` retombe sur le texte français : jamais de clé brute à l'écran ;
//! - une clé absente partout donne `app.texte_manquant` avec la clé, et le test du module appelant doit échouer :
//!   chaque module vérifie avec [`existe`] les clés qu'il utilise.
//!
//! La langue vaut pour tout le processus. Les `main` de `jlvi-launcher.exe` et de `jlvi-lanceur.exe` la choisissent
//! au démarrage : option `--langue`, sinon champ `langue` de `jlvi.json`, sinon l'anglais
//! ([`ChoixLangue::PAR_DEFAUT`]) ; `auto` prend [`langue_du_systeme`]. Tant que [`choisir_langue`] n'a pas été
//! appelée, c'est le français, la langue de référence : les tests de la bibliothèque gardent ainsi le français,
//! quelle que soit la langue de Windows du PC qui les lance.
//!
//! Un texte que le code relit (en-tête d'un journal de partie, ligne de `jlvi.log`) a pu être écrit dans l'autre
//! langue : le lecteur le compare à chacun de ses [`modeles`] (ou [`modeles_avec`]), jamais au seul [`texte`].
//!
//! [`dans_la_langue`] impose une langue au seul fil courant, le temps d'une action : un test vérifie ainsi un texte
//! dans les deux langues sans gêner les tests qui tournent en même temps.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Contenu de `fr.json`, embarqué à la compilation. C'est la référence : toute clé y est d'abord ajoutée.
const FR_JSON: &str = include_str!("../textes/fr.json");

/// Contenu de `en.json`, embarqué à la compilation : la traduction anglaise de chaque clé de `fr.json`.
const EN_JSON: &str = include_str!("../textes/en.json");

/// Clé du texte affiché à la place d'une clé absente.
const CLE_TEXTE_MANQUANT: &str = "app.texte_manquant";

/// Langue des textes visibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Langue {
    /// Français, la langue de référence (`fr.json`).
    #[default]
    Francais,
    /// Anglais (`en.json`).
    Anglais,
}

impl Langue {
    /// Toutes les langues, la référence en premier.
    pub const TOUTES: [Langue; 2] = [Langue::Francais, Langue::Anglais];

    /// Code de la langue : `fr` ou `en`.
    pub fn code(self) -> &'static str {
        match self {
            Langue::Francais => "fr",
            Langue::Anglais => "en",
        }
    }

    /// Langue d'un code `fr` ou `en` (casse ignorée).
    pub fn depuis_code(code: &str) -> Option<Self> {
        Self::TOUTES
            .into_iter()
            .find(|langue| langue.code().eq_ignore_ascii_case(code))
    }

    fn table(self) -> &'static HashMap<String, String> {
        static FR: OnceLock<HashMap<String, String>> = OnceLock::new();
        static EN: OnceLock<HashMap<String, String>> = OnceLock::new();
        // Les tests `fr_json_se_lit` et `en_json_se_lit` garantissent que les fichiers embarqués se lisent : une
        // erreur ici est une faute de build.
        match self {
            Langue::Francais => FR.get_or_init(|| {
                serde_json::from_str(FR_JSON).expect("jlvi-core : textes\\fr.json illisible (voir textes\\README.md)")
            }),
            Langue::Anglais => EN.get_or_init(|| {
                serde_json::from_str(EN_JSON).expect("jlvi-core : textes\\en.json illisible (voir textes\\README.md)")
            }),
        }
    }
}

/// Choix de la langue : champ `langue` de `jlvi.json` ou option `--langue` de `jlvi-launcher.exe`. Par défaut,
/// l'anglais ([`ChoixLangue::PAR_DEFAUT`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoixLangue {
    /// `auto` : la langue de l'interface de Windows ([`langue_du_systeme`]), le français si elle est inconnue.
    Auto,
    /// `fr` ou `en`.
    Fixe(Langue),
}

impl Default for ChoixLangue {
    fn default() -> Self {
        ChoixLangue::PAR_DEFAUT
    }
}

impl ChoixLangue {
    /// Choix quand ni l'option `--langue` ni le champ `langue` ne disent rien : l'anglais.
    pub const PAR_DEFAUT: ChoixLangue = ChoixLangue::Fixe(Langue::Anglais);

    /// Valeurs permises, dans l'ordre des sélecteurs : `en`, `fr`, `auto`.
    pub const TOUS: [ChoixLangue; 3] = [
        ChoixLangue::Fixe(Langue::Anglais),
        ChoixLangue::Fixe(Langue::Francais),
        ChoixLangue::Auto,
    ];

    /// Choix d'après sa valeur écrite : `fr`, `en` ou `auto` (casse ignorée).
    pub fn depuis_code(code: &str) -> Option<Self> {
        if code.eq_ignore_ascii_case("auto") {
            Some(ChoixLangue::Auto)
        } else {
            Langue::depuis_code(code).map(ChoixLangue::Fixe)
        }
    }

    /// Valeur écrite du choix : `fr`, `en` ou `auto`.
    pub fn code(self) -> &'static str {
        match self {
            ChoixLangue::Auto => "auto",
            ChoixLangue::Fixe(langue) => langue.code(),
        }
    }

    /// Langue retenue : la langue fixée ; pour `auto`, `systeme` (la langue de Windows), sinon le français.
    pub fn resoudre(self, systeme: Option<Langue>) -> Langue {
        match self {
            ChoixLangue::Fixe(langue) => langue,
            ChoixLangue::Auto => systeme.unwrap_or(Langue::Francais),
        }
    }
}

/// Langue d'un identifiant de langue Windows (`LANGID`). Seule compte la langue principale, ses 10 bits de poids
/// faible : `LANG_FRENCH` (0x0C) pour fr-FR, fr-CA, fr-BE…, `LANG_ENGLISH` (0x09) pour en-US, en-GB…
pub fn langue_depuis_identifiant_windows(identifiant: u16) -> Option<Langue> {
    match identifiant & 0x3ff {
        0x0c => Some(Langue::Francais),
        0x09 => Some(Langue::Anglais),
        _ => None,
    }
}

/// Langue d'un nom de culture (`fr-FR`, `en-GB`) ou d'une valeur de `LANG` (`fr_CA.UTF-8`, `en_US@euro`).
pub fn langue_depuis_nom(nom: &str) -> Option<Langue> {
    let principale = nom.trim().split(['-', '_', '.', '@']).next().unwrap_or_default();
    Langue::depuis_code(principale)
}

/// Langue de l'interface de Windows pour cet utilisateur (`GetUserDefaultUILanguage`), si c'est le français ou
/// l'anglais. Hors de Windows, la variable d'environnement `LANG`.
pub fn langue_du_systeme() -> Option<Langue> {
    #[cfg(windows)]
    {
        // SAFETY: fonction sans argument ni pointeur, qui lit seulement un réglage de l'utilisateur.
        let identifiant = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        langue_depuis_identifiant_windows(identifiant)
    }
    #[cfg(not(windows))]
    {
        std::env::var("LANG").ok().and_then(|valeur| langue_depuis_nom(&valeur))
    }
}

/// Langue choisie pour ce processus : 0 français, 1 anglais.
static LANGUE: AtomicU8 = AtomicU8::new(0);

/// Choisit la langue des textes de tout le processus. Seuls les `main` l'appellent, au démarrage.
pub fn choisir_langue(langue: Langue) {
    let code = match langue {
        Langue::Francais => 0,
        Langue::Anglais => 1,
    };
    LANGUE.store(code, Ordering::Relaxed);
}

thread_local! {
    /// Langue imposée au fil courant par [`dans_la_langue`], qui l'emporte sur celle du processus.
    static LANGUE_DU_FIL: Cell<Option<Langue>> = const { Cell::new(None) };
}

/// Langue des textes : celle du fil courant pendant [`dans_la_langue`], sinon celle du processus, le français tant
/// que [`choisir_langue`] n'a pas été appelée.
pub fn langue() -> Langue {
    LANGUE_DU_FIL
        .with(Cell::get)
        .unwrap_or_else(|| match LANGUE.load(Ordering::Relaxed) {
            1 => Langue::Anglais,
            _ => Langue::Francais,
        })
}

/// Exécute `action` avec `langue` pour le seul fil courant, puis rend au fil la langue d'avant, même si `action`
/// panique. Les autres fils, et donc les autres tests qui tournent en même temps, gardent la langue du processus :
/// c'est ainsi qu'un test vérifie un texte dans les deux langues.
pub fn dans_la_langue<R>(langue: Langue, action: impl FnOnce() -> R) -> R {
    struct Retour(Option<Langue>);
    impl Drop for Retour {
        fn drop(&mut self) {
            LANGUE_DU_FIL.with(|fil| fil.set(self.0));
        }
    }
    let _retour = Retour(LANGUE_DU_FIL.with(|fil| fil.replace(Some(langue))));
    action()
}

/// Indique si la clé existe dans `fr.json`, la référence (la parité garantit qu'elle existe aussi dans `en.json`).
pub fn existe(cle: &str) -> bool {
    Langue::Francais.table().contains_key(cle)
}

/// Rend le texte de la clé dans la langue choisie, sans remplacer ses paramètres.
///
/// Une clé absente donne `app.texte_manquant` avec la clé : « [texte manquant : cle] ».
pub fn texte(cle: &str) -> String {
    texte_avec_dans(langue(), cle, &[])
}

/// Rend le texte de la clé dans la langue choisie, avec chaque paramètre `{nom}` remplacé par sa valeur.
///
/// Un paramètre sans valeur fournie reste tel quel. Une valeur n'est jamais relue : une accolade qu'elle contient
/// reste telle quelle (règle S12, les textes lus sont des données).
pub fn texte_avec(cle: &str, parametres: &[(&str, &str)]) -> String {
    texte_avec_dans(langue(), cle, parametres)
}

/// Comme [`texte`], dans la langue donnée.
pub fn texte_dans(langue: Langue, cle: &str) -> String {
    texte_avec_dans(langue, cle, &[])
}

/// Comme [`texte_avec`], dans la langue donnée. Une clé absente de cette langue prend le texte français.
pub fn texte_avec_dans(langue: Langue, cle: &str, parametres: &[(&str, &str)]) -> String {
    match modele(langue, cle) {
        Some(modele) => remplacer(modele, parametres),
        None => match modele(langue, CLE_TEXTE_MANQUANT) {
            Some(modele) => remplacer(modele, &[("cle", cle)]),
            None => format!("[{cle}]"),
        },
    }
}

/// Modèles d'une clé dans chaque langue, paramètres non remplacés, le français en premier et sans doublon. Sert au
/// code qui relit un texte écrit par JLVI (en-tête d'un journal de partie, ligne de `jlvi.log`) : ce texte a pu être
/// écrit dans l'autre langue. Vide si la clé n'existe pas.
pub fn modeles(cle: &str) -> Vec<String> {
    let mut modeles: Vec<String> = Vec::new();
    for langue in Langue::TOUTES {
        if let Some(modele) = modele(langue, cle)
            && !modeles.iter().any(|deja| deja == modele)
        {
            modeles.push(modele.to_owned());
        }
    }
    modeles
}

/// Comme [`modeles`], avec les paramètres donnés déjà remplacés (les autres restent `{nom}`), par exemple pour
/// reconnaître « Lancement de {profil}, journal X.log » dans chaque langue.
pub fn modeles_avec(cle: &str, parametres: &[(&str, &str)]) -> Vec<String> {
    let mut remplis: Vec<String> = Vec::new();
    for modele in modeles(cle) {
        let rempli = remplacer(&modele, parametres);
        if !remplis.contains(&rempli) {
            remplis.push(rempli);
        }
    }
    remplis
}

/// Modèle de la clé dans la langue, sinon en français.
fn modele(langue: Langue, cle: &str) -> Option<&'static str> {
    chercher(langue.table(), Langue::Francais.table(), cle)
}

/// Texte de `cle` dans `table`, sinon dans `reference`.
fn chercher<'a>(
    table: &'a HashMap<String, String>,
    reference: &'a HashMap<String, String>,
    cle: &str,
) -> Option<&'a str> {
    table.get(cle).or_else(|| reference.get(cle)).map(String::as_str)
}

/// Remplace les paramètres `{nom}` (`nom` en `[a-z][a-z0-9_]*`) du modèle.
fn remplacer(modele: &str, parametres: &[(&str, &str)]) -> String {
    let mut sortie = String::with_capacity(modele.len());
    let mut reste = modele;
    while let Some(debut) = reste.find('{') {
        sortie.push_str(&reste[..debut]);
        let apres = &reste[debut + 1..];
        let nom_valide = apres
            .find('}')
            .map(|fin| &apres[..fin])
            .filter(|nom| est_nom_de_parametre(nom));
        match nom_valide {
            Some(nom) => {
                match parametres.iter().find(|(cle, _)| *cle == nom) {
                    Some((_, valeur)) => sortie.push_str(valeur),
                    None => {
                        sortie.push('{');
                        sortie.push_str(nom);
                        sortie.push('}');
                    }
                }
                reste = &apres[nom.len() + 1..];
            }
            None => {
                sortie.push('{');
                reste = apres;
            }
        }
    }
    sortie.push_str(reste);
    sortie
}

fn est_nom_de_parametre(nom: &str) -> bool {
    let mut caracteres = nom.chars();
    matches!(caracteres.next(), Some('a'..='z')) && caracteres.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'))
}

#[cfg(test)]
mod tests;
