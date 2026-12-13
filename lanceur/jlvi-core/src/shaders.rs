//! État et préparation des shaders (tâche T16, fonctions 4 et 5 du par. 4.1 du cahier des charges).
//!
//! Tout est en lecture seule : ce module ne crée, ne modifie et ne supprime rien sur le disque.
//!
//! 1. **Pipelines prêts.** [`etat_des_shaders`] prend, dans `<cache>\pipelines`, le dossier de pipelines modifié le
//!    plus récemment (comme le contrôle `MinPipelines` de `jouer-g7-keep.ps1`) et compte ses fichiers jusqu'au seuil du
//!    profil, sans aller au-delà ([`compter_pipelines`]). Il existe deux dispositions ([`Disposition`]) :
//!    - larp amont : `blobs-windows-v1-<carte>-<pilote>-plain`, un dossier par carte et par pilote ;
//!    - vodka et JLVI (`larp-gpu\src\pipeline\blobs.rs`) : un seul dossier `blobs` (et `blobs-<hôte>` sous Wine).
//!
//!    Dans les deux cas, chaque pipeline est un fichier rangé dans l'un des 256 sous-dossiers `00` à `ff`. Ne sont pas
//!    comptés : les fichiers `*.tmp` (écriture en cours), `warm-manifest-v1.bin` en tête du dossier, et les listes
//!    rangées à côté (`created-pipelines.bin`…). Les dossiers de capture PIX (`blobs-pix`, `…-pix`) sont ignorés,
//!    parce qu'une partie normale n'y lit rien.
//! 2. **Changement de pilote.** Quand le dossier le plus récent est sous le seuil et qu'il existe un dossier plus
//!    ancien, c'est que la couche a commencé un nouveau dossier. Selon l'identifiant de carte du nom, il s'agit d'un
//!    nouveau pilote ou d'une nouvelle carte ([`ChangementDeDossier`], [`raison_du_changement`]).
//! 3. **Lignes de la couche.** [`analyser_ligne`] reconnaît `PROGRESS a/b`, `prepared a/b shaders (…)`,
//!    `programs N translated of M`, `(N being made)` et `listed=… queued=…`, même entourés des codes de couleur ANSI
//!    que la couche écrit dans ses journaux (relevé sur les journaux du banc du 11/12). [`SuiviPreparation`] en tire
//!    l'avancement du bandeau : étape, fait sur total, pourcentage monotone et temps restant estimé.
//!    [`dernier_releve_du_journal`] rend le dernier `listed=` d'un journal.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::textes;

/// Seuil de pipelines par défaut (par. 4.1, fonction 4). Au-dessous, Jouer est refusé.
pub const SEUIL_PAR_DEFAUT: u64 = 50_000;

/// Sous-dossier du cache (`LARP_CACHE_DIR`) où la couche range ses pipelines.
pub const DOSSIER_PIPELINES: &str = "pipelines";

/// Fenêtre de mesure du rythme pour le temps restant : au moins les 30 dernières secondes. L'estimation se corrige
/// ainsi quand la préparation ralentit (scénario 02, après 384/1000), sans sauter à chaque ligne.
const FENETRE_ESTIMATION: Duration = Duration::from_secs(30);

// ---------------------------------------------------------------------------------------------------------------
// 1. Dossiers de pipelines et comptage
// ---------------------------------------------------------------------------------------------------------------

/// Disposition d'un dossier de pipelines, lue dans son nom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Disposition {
    /// larp amont sous Windows : `blobs-windows-v1-<carte>-<pilote>-plain`. Un nouveau pilote ou une autre carte
    /// démarre un nouveau dossier.
    CarteEtPilote { carte: String, pilote: String },
    /// vodka et JLVI sous Windows, ou larp sous Wine sans clé d'hôte : `blobs`, un seul dossier pour tous les pilotes.
    Unique,
    /// Sous Wine (vkd3d-proton) : `blobs-<16 chiffres hexadécimaux>`, un dossier par hôte (pilote, build, options).
    Hote { hote: String },
    /// Autre nom `blobs-*`, par exemple d'une version future de la couche. Il compte comme les autres.
    Autre,
}

/// Disposition d'après le nom du dossier, ou `None` si ce n'est pas un dossier de pipelines d'une partie normale :
/// un autre nom, ou une capture PIX (`blobs-pix`, `blobs-windows-v1-…-pix`).
pub fn disposition_du_nom(nom: &str) -> Option<Disposition> {
    let nom = nom.to_ascii_lowercase();
    if nom == "blobs" {
        return Some(Disposition::Unique);
    }
    let reste = nom.strip_prefix("blobs-")?;
    if reste.is_empty() || reste == "pix" || reste.ends_with("-pix") {
        return None;
    }
    let morceaux: Vec<&str> = reste.split('-').collect();
    if let ["windows", _version, carte, pilote, "plain"] = morceaux.as_slice()
        && !carte.is_empty()
        && !pilote.is_empty()
    {
        return Some(Disposition::CarteEtPilote {
            carte: (*carte).to_owned(),
            pilote: (*pilote).to_owned(),
        });
    }
    if reste.len() == 16 && reste.bytes().all(|octet| octet.is_ascii_hexdigit()) {
        return Some(Disposition::Hote { hote: reste.to_owned() });
    }
    Some(Disposition::Autre)
}

/// Un dossier de pipelines trouvé dans `<cache>\pipelines`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossierBlobs {
    /// Nom du dossier, tel qu'il est sur le disque.
    pub nom: String,
    /// Chemin complet.
    pub chemin: PathBuf,
    pub disposition: Disposition,
    /// Date de dernière modification. La couche réécrit `warm-manifest-v1.bin` en tête du dossier en service, ce qui
    /// rafraîchit cette date.
    pub modifie: Option<SystemTime>,
}

/// Dossiers de pipelines de `<cache>\pipelines`, du plus récent au plus ancien (à date égale, par nom).
///
/// Un dossier `pipelines` absent donne une liste vide. Une jonction ou un lien vers un dossier est suivi, si bien
/// qu'un cache déplacé sur un autre disque reste lu.
pub fn dossiers_blobs(cache: &Path) -> io::Result<Vec<DossierBlobs>> {
    let pipelines = cache.join(DOSSIER_PIPELINES);
    let entrees = match fs::read_dir(&pipelines) {
        Ok(entrees) => entrees,
        Err(erreur) if erreur.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(erreur) => return Err(erreur),
    };
    let mut dossiers = Vec::new();
    for entree in entrees {
        let entree = entree?;
        let nom = entree.file_name();
        let Some(nom) = nom.to_str() else { continue };
        let Some(disposition) = disposition_du_nom(nom) else {
            continue;
        };
        let chemin = entree.path();
        // fs::metadata suit les jonctions ; un lien cassé n'est pas un dossier de pipelines.
        let Ok(infos) = fs::metadata(&chemin) else { continue };
        if !infos.is_dir() {
            continue;
        }
        dossiers.push(DossierBlobs {
            nom: nom.to_owned(),
            chemin,
            disposition,
            modifie: infos.modified().ok(),
        });
    }
    dossiers.sort_by(|a, b| b.modifie.cmp(&a.modifie).then_with(|| a.nom.cmp(&b.nom)));
    Ok(dossiers)
}

/// Compte les pipelines d'un dossier `blobs*` (fichiers de ses sous-dossiers `00` à `ff`) et s'arrête dès que
/// `limite` est atteinte : le résultat vaut au plus `limite`. Pour tout compter, passer `u64::MAX`.
pub fn compter_pipelines(dossier: &Path, limite: u64) -> io::Result<u64> {
    compter(dossier, limite).map(|(compte, _)| compte)
}

/// Comptage, avec en plus le nombre de sous-dossiers lus (pour vérifier dans les tests que l'arrêt est immédiat).
fn compter(dossier: &Path, limite: u64) -> io::Result<(u64, usize)> {
    if limite == 0 {
        return Ok((0, 0));
    }
    let mut sous_dossiers = Vec::new();
    for entree in fs::read_dir(dossier)? {
        let entree = entree?;
        let nom = entree.file_name();
        let Some(nom) = nom.to_str() else { continue };
        if est_nom_de_sous_dossier(nom) && est_un_dossier(&entree) {
            sous_dossiers.push((nom.to_ascii_lowercase(), entree.path()));
        }
    }
    sous_dossiers.sort();
    let mut compte = 0;
    let mut lus = 0;
    for (_, chemin) in &sous_dossiers {
        if compte >= limite {
            break;
        }
        lus += 1;
        for entree in fs::read_dir(chemin)? {
            let entree = entree?;
            if entree.file_type()?.is_file() && !est_temporaire(&entree.file_name()) {
                compte += 1;
                if compte >= limite {
                    break;
                }
            }
        }
    }
    Ok((compte, lus))
}

/// Deux chiffres hexadécimaux : le début du nom des pipelines rangés dans ce sous-dossier.
fn est_nom_de_sous_dossier(nom: &str) -> bool {
    nom.len() == 2 && nom.bytes().all(|octet| octet.is_ascii_hexdigit())
}

fn est_un_dossier(entree: &fs::DirEntry) -> bool {
    match entree.file_type() {
        Ok(genre) if genre.is_dir() => true,
        Ok(genre) if genre.is_symlink() => fs::metadata(entree.path()).is_ok_and(|infos| infos.is_dir()),
        _ => false,
    }
}

/// Fichier en cours d'écriture : la couche écrit `<nom>.<pid>[.<n>].tmp`, puis le renomme quand il est complet.
fn est_temporaire(nom: &OsStr) -> bool {
    let octets = nom.as_encoded_bytes();
    octets.len() >= 4 && octets[octets.len() - 4..].eq_ignore_ascii_case(b".tmp")
}

// ---------------------------------------------------------------------------------------------------------------
// 2. État des shaders et changement de pilote
// ---------------------------------------------------------------------------------------------------------------

/// Verdict du contrôle « shaders prêts ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Au moins le seuil de pipelines dans le dossier le plus récent.
    Prets,
    /// Sous le seuil : Jouer est refusé (« Préparer les shaders » ou « Jouer quand même »).
    PasPrets,
    /// Aucun dossier de pipelines dans le cache : Jouer est refusé comme pour `PasPrets`.
    AucunCache,
    /// Seuil à 0 dans le profil : pas de contrôle, rien n'est lu.
    ControleDesactive,
}

/// Pourquoi la couche a commencé un nouveau dossier de pipelines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaisonDuChangement {
    /// Même carte, autre pilote.
    Pilote,
    /// Autre carte, par exemple la carte intégrée choisie par Windows à la place de la carte NVIDIA.
    Carte,
    /// Le nom ne dit pas lequel. Le cahier traite ce cas comme un changement de pilote (par. 4.1, fonction 4).
    Inconnue,
}

/// Un nouveau dossier de pipelines, sous le seuil, à côté d'un dossier plus ancien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangementDeDossier {
    pub ancien: DossierBlobs,
    pub nouveau: DossierBlobs,
    pub raison: RaisonDuChangement,
}

/// Résultat du contrôle « shaders prêts ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtatShaders {
    pub seuil: u64,
    /// Pipelines comptés dans le dossier le plus récent. Le comptage s'arrête au seuil, si bien que cette valeur ne
    /// le dépasse jamais.
    pub pipelines: u64,
    /// Dossier compté : le plus récent.
    pub dossier: Option<DossierBlobs>,
    /// Nouveau dossier commencé par la couche (nouveau pilote ou nouvelle carte), quand il est sous le seuil.
    pub changement: Option<ChangementDeDossier>,
    pub verdict: Verdict,
}

impl EtatShaders {
    /// Le contrôle laisse jouer : shaders prêts, ou contrôle désactivé par le profil.
    pub fn jouer_permis(&self) -> bool {
        matches!(self.verdict, Verdict::Prets | Verdict::ControleDesactive)
    }
}

/// Contrôle « shaders prêts » du cache d'un profil (`cache` est le dossier passé dans `LARP_CACHE_DIR`).
///
/// Avec `seuil` à 0, le contrôle est désactivé et rien n'est lu. Sinon, le dossier de pipelines le plus récent est
/// compté jusqu'au seuil (environ 100 ms pour 50 000 fichiers). Une erreur de lecture est rendue telle quelle :
/// l'appelant la traite comme un refus.
pub fn etat_des_shaders(cache: &Path, seuil: u64) -> io::Result<EtatShaders> {
    let mut etat = EtatShaders {
        seuil,
        pipelines: 0,
        dossier: None,
        changement: None,
        verdict: Verdict::ControleDesactive,
    };
    if seuil == 0 {
        return Ok(etat);
    }
    let mut dossiers = dossiers_blobs(cache)?.into_iter();
    let Some(plus_recent) = dossiers.next() else {
        etat.verdict = Verdict::AucunCache;
        return Ok(etat);
    };
    etat.pipelines = compter_pipelines(&plus_recent.chemin, seuil)?;
    etat.verdict = if etat.pipelines >= seuil {
        Verdict::Prets
    } else {
        Verdict::PasPrets
    };
    if etat.verdict == Verdict::PasPrets
        && let Some(ancien) = dossiers.next()
        && let Some(raison) = raison_du_changement(&ancien.nom, &plus_recent.nom)
    {
        etat.changement = Some(ChangementDeDossier {
            ancien,
            nouveau: plus_recent.clone(),
            raison,
        });
    }
    etat.dossier = Some(plus_recent);
    Ok(etat)
}

/// Raison du passage du dossier `ancien` au dossier `nouveau` (deux noms de dossiers de pipelines), ou `None` si
/// c'est le même dossier ou si `nouveau` n'est pas un dossier de pipelines.
///
/// Sert aussi à comparer le dossier compté avec celui d'un relevé précédent, si l'appelant l'a gardé.
pub fn raison_du_changement(ancien: &str, nouveau: &str) -> Option<RaisonDuChangement> {
    if ancien.eq_ignore_ascii_case(nouveau) {
        return None;
    }
    let nouveau = disposition_du_nom(nouveau)?;
    let raison = match (disposition_du_nom(ancien), nouveau) {
        (Some(Disposition::CarteEtPilote { carte: avant, .. }), Disposition::CarteEtPilote { carte: apres, .. }) => {
            if avant == apres {
                RaisonDuChangement::Pilote
            } else {
                RaisonDuChangement::Carte
            }
        }
        _ => RaisonDuChangement::Inconnue,
    };
    Some(raison)
}

/// Texte de l'état pour l'écran Shaders et la liste des vérifications. Quand les shaders sont prêts et qu'un
/// relevé du jeu est connu, cela donne « N pipelines prêts (dernier relevé du jeu : M) ».
pub fn texte_etat(etat: &EtatShaders, releve: Option<u64>) -> String {
    let pipelines = milliers(etat.pipelines);
    let seuil = milliers(etat.seuil);
    match etat.verdict {
        Verdict::ControleDesactive => textes::texte("shaders.etat.controle_desactive"),
        Verdict::AucunCache => textes::texte("shaders.etat.aucun_cache"),
        Verdict::Prets => match releve {
            Some(releve) => textes::texte_avec(
                "shaders.dernier_releve",
                &[("pipelines", pipelines.as_str()), ("releve", milliers(releve).as_str())],
            ),
            None => textes::texte_avec(
                "shaders.etat.prets",
                &[("pipelines", pipelines.as_str()), ("seuil", seuil.as_str())],
            ),
        },
        Verdict::PasPrets => textes::texte_avec(
            "shaders.etat.pas_prets",
            &[("pipelines", pipelines.as_str()), ("seuil", seuil.as_str())],
        ),
    }
}

/// Explication en français d'un nouveau dossier de pipelines.
pub fn texte_changement(changement: &ChangementDeDossier) -> String {
    let cle = match changement.raison {
        RaisonDuChangement::Carte => "shaders.nouvelle_carte",
        RaisonDuChangement::Pilote | RaisonDuChangement::Inconnue => "shaders.nouveau_pilote",
    };
    textes::texte_avec(
        cle,
        &[("dossier", changement.nouveau.chemin.display().to_string().as_str())],
    )
}

// ---------------------------------------------------------------------------------------------------------------
// 3. Lignes de la couche
// ---------------------------------------------------------------------------------------------------------------

/// Ligne de la couche utile aux shaders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LigneShaders {
    /// `PROGRESS a/b` de `prepare-shaders` (tous les 64 conteneurs, puis au dernier).
    Progression { fait: u64, total: u64 },
    /// `prepared     a/b shaders (… n pipelines …)`, la dernière ligne de `prepare-shaders`.
    Preparation {
        prepares: u64,
        total: u64,
        pipelines: Option<u64>,
    },
    /// `programs     N translated of M (…)`, dans le résumé de `translate` imprimé à la fin.
    Traduction { traduits: u64, total: u64 },
    /// `(N being made)` d'une ligne d'images/s : pipelines en cours de création.
    EnCreation { en_cours: u64 },
    /// `listed=… queued=…` : pipelines connus des parties précédentes, mis en file au démarrage.
    Releve { listes: u64, en_file: u64 },
}

/// Reconnaît une ligne de la couche (sortie standard ou journal horodaté). Les codes de couleur ANSI et la fin de
/// ligne sont ignorés. Une ligne lue reste une donnée : rien n'en est exécuté (règle S12).
pub fn analyser_ligne(ligne: &str) -> Option<LigneShaders> {
    let propre = sans_ansi(ligne);
    let texte = propre.trim();
    if let Some(reste) = texte.strip_prefix("PROGRESS ") {
        let (fait, total) = fraction(reste.trim())?;
        return Some(LigneShaders::Progression { fait, total });
    }
    if let Some(reste) = apres_le_mot(texte, "prepared") {
        let (compte, suite) = reste.split_once(char::is_whitespace)?;
        if !suite.trim_start().starts_with("shaders") {
            return None;
        }
        let (prepares, total) = fraction(compte)?;
        return Some(LigneShaders::Preparation {
            prepares,
            total,
            pipelines: nombre_avant(suite, " pipelines"),
        });
    }
    if let Some(reste) = apres_le_mot(texte, "programs") {
        let mut mots = reste.split_whitespace();
        let traduits = entier(mots.next()?)?;
        if mots.next()? != "translated" || mots.next()? != "of" {
            return None;
        }
        let total = entier(mots.next()?)?;
        return Some(LigneShaders::Traduction { traduits, total });
    }
    if let Some(en_cours) = nombre_entre_parentheses(texte, " being made)") {
        return Some(LigneShaders::EnCreation { en_cours });
    }
    if let (Some(listes), Some(en_file)) = (valeur_du_champ(texte, "listed"), valeur_du_champ(texte, "queued")) {
        return Some(LigneShaders::Releve { listes, en_file });
    }
    None
}

/// Dernier `listed=` parmi des lignes : le « dernier relevé du jeu ».
pub fn dernier_releve<'a>(lignes: impl IntoIterator<Item = &'a str>) -> Option<u64> {
    lignes
        .into_iter()
        .filter_map(|ligne| match analyser_ligne(ligne) {
            Some(LigneShaders::Releve { listes, .. }) => Some(listes),
            _ => None,
        })
        .last()
}

/// Dernier `listed=` d'un journal de partie, lu en lecture seule, ligne par ligne. Un octet qui n'est pas de l'UTF-8
/// est remplacé, et ne fait pas échouer la lecture.
pub fn dernier_releve_du_journal(chemin: &Path) -> io::Result<Option<u64>> {
    let mut lecteur = BufReader::new(fs::File::open(chemin)?);
    let mut tampon = Vec::new();
    let mut releve = None;
    loop {
        tampon.clear();
        if lecteur.read_until(b'\n', &mut tampon)? == 0 {
            return Ok(releve);
        }
        // Tri rapide : seule la ligne des pipelines mis en file contient « queued ».
        if !tampon.windows(6).any(|morceau| morceau == b"queued") {
            continue;
        }
        if let Some(LigneShaders::Releve { listes, .. }) = analyser_ligne(&String::from_utf8_lossy(&tampon)) {
            releve = Some(listes);
        }
    }
}

/// Retire les séquences ANSI : `ESC [ … final` (couleurs de `tracing`) et `ESC x`.
fn sans_ansi(ligne: &str) -> Cow<'_, str> {
    if !ligne.contains('\u{1b}') {
        return Cow::Borrowed(ligne);
    }
    let mut sortie = String::with_capacity(ligne.len());
    let mut caracteres = ligne.chars();
    while let Some(caractere) = caracteres.next() {
        if caractere != '\u{1b}' {
            sortie.push(caractere);
        } else if caracteres.next() == Some('[') {
            // Paramètres et intermédiaires (0x20 à 0x3F), puis un octet final de « @ » à « ~ ».
            for suivant in caracteres.by_ref() {
                if ('@'..='~').contains(&suivant) {
                    break;
                }
            }
        }
    }
    Cow::Owned(sortie)
}

/// Le reste de `texte` après `mot` en tête, suivi d'au moins un blanc.
fn apres_le_mot<'a>(texte: &'a str, mot: &str) -> Option<&'a str> {
    let reste = texte.strip_prefix(mot)?;
    reste.starts_with(char::is_whitespace).then(|| reste.trim_start())
}

/// Entier positif écrit en chiffres ASCII seulement.
fn entier(texte: &str) -> Option<u64> {
    if texte.is_empty() || !texte.bytes().all(|octet| octet.is_ascii_digit()) {
        return None;
    }
    texte.parse().ok()
}

/// `a/b`, sans rien d'autre.
fn fraction(texte: &str) -> Option<(u64, u64)> {
    let (fait, total) = texte.split_once('/')?;
    Some((entier(fait)?, entier(total)?))
}

/// Chiffres placés juste avant la première occurrence de `motif`.
fn nombre_avant(texte: &str, motif: &str) -> Option<u64> {
    let fin = texte.find(motif)?;
    let avant = &texte[..fin];
    let debut = avant.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    entier(&avant[debut..])
}

/// `(N<motif>` : comme [`nombre_avant`], avec une parenthèse ouvrante juste avant les chiffres.
fn nombre_entre_parentheses(texte: &str, motif: &str) -> Option<u64> {
    let fin = texte.find(motif)?;
    let avant = &texte[..fin];
    let debut = avant.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if !avant[..debut].ends_with('(') {
        return None;
    }
    entier(&avant[debut..])
}

/// Valeur entière d'un champ `nom=valeur` de `tracing` : le nom est en début de ligne ou après un blanc.
fn valeur_du_champ(texte: &str, nom: &str) -> Option<u64> {
    texte.match_indices(nom).find_map(|(position, _)| {
        let precede = texte[..position].chars().next_back();
        if precede.is_some_and(|c| !c.is_whitespace()) {
            return None;
        }
        let valeur = texte[position + nom.len()..].strip_prefix('=')?;
        let fin = valeur.find(|c: char| !c.is_ascii_digit()).unwrap_or(valeur.len());
        entier(&valeur[..fin])
    })
}

// ---------------------------------------------------------------------------------------------------------------
// 4. Suivi de la préparation (bandeau)
// ---------------------------------------------------------------------------------------------------------------

/// Façon de préparer les shaders, selon ce que le paquet sait faire (par. 4.1, fonction 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModePreparation {
    /// `prepare-shaders <jeu> --pipelines` : lignes `PROGRESS a/b`, puis `prepared …`.
    PreparerShaders,
    /// `translate <jeu> --pipelines` : rien pendant le travail, puis le résumé avec `programs N translated of M`.
    Traduire,
    /// Partie de mise en chauffe : compteur `(N being made)` et nombre de pipelines comparé au dernier `listed=`.
    MiseEnChauffe,
}

/// Étape affichée dans le bandeau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etape {
    /// `prepare-shaders` compte les conteneurs du jeu avant sa première ligne `PROGRESS`.
    Lecture,
    Traduction,
    Pipelines,
    MiseEnChauffe,
}

impl Etape {
    /// Clé de `fr.json` du nom de l'étape.
    pub fn cle_texte(self) -> &'static str {
        match self {
            Etape::Lecture => "shaders.etape.lecture",
            Etape::Traduction => "shaders.etape.traduction",
            Etape::Pipelines => "shaders.etape.pipelines",
            Etape::MiseEnChauffe => "shaders.etape.mise_en_chauffe",
        }
    }
}

/// Avancement à afficher dans le bandeau de préparation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Avancement {
    pub etape: Etape,
    /// Numéro de l'étape, à partir de 1.
    pub numero_etape: u32,
    pub etapes: u32,
    /// Quantité faite. En mise en chauffe, c'est le recul du compteur `(N being made)` depuis son plus haut.
    pub fait: u64,
    /// Total, ou `None` tant qu'il est inconnu (barre indéterminée).
    pub total: Option<u64>,
    /// Pourcentage entier, qui ne recule jamais. Il ne vaut 100 que lorsque tout est fait.
    pub pourcent: Option<u32>,
    /// Dernier compteur `(N being made)` lu.
    pub en_cours: Option<u64>,
    /// Dernier `listed=` lu.
    pub releve: Option<u64>,
    /// Pipelines prêts : nombre de la ligne `prepared`, ou dernier comptage noté pendant une mise en chauffe.
    pub pipelines_prets: Option<u64>,
    /// La commande a écrit sa dernière ligne (`prepared …` ou le résumé de `translate`).
    pub termine: bool,
    pub ecoule: Duration,
    /// Temps restant estimé, ou `None` s'il n'est pas encore estimable.
    pub reste: Option<Duration>,
}

/// Suit les lignes d'une préparation des shaders pour en tirer l'avancement.
///
/// Les instants passés à [`lire_ligne`](Self::lire_ligne) et à [`avancement`](Self::avancement) se comptent depuis
/// le lancement de la commande. Le pourcentage ne recule jamais : en mise en chauffe, il est rapporté au plus haut
/// compteur `(N being made)` vu, et un petit regain (entrée dans le monde) ne le fait pas baisser.
#[derive(Debug, Clone)]
pub struct SuiviPreparation {
    mode: ModePreparation,
    etape: Etape,
    fait: u64,
    total: Option<u64>,
    fraction: Option<f64>,
    en_cours: Option<u64>,
    plus_haut_en_cours: u64,
    /// La mise en chauffe suit le compteur `(N being made)` dès qu'il a été positif, et ne revient plus aux relevés.
    par_compteur: bool,
    releve: Option<u64>,
    pipelines_prets: Option<u64>,
    termine: bool,
    dernier_instant: Duration,
    /// (instant, fraction faite) des dernières lignes d'avancement, sur au moins [`FENETRE_ESTIMATION`].
    echantillons: VecDeque<(Duration, f64)>,
}

impl SuiviPreparation {
    pub fn nouveau(mode: ModePreparation) -> Self {
        let etape = match mode {
            ModePreparation::PreparerShaders => Etape::Lecture,
            ModePreparation::Traduire => Etape::Traduction,
            ModePreparation::MiseEnChauffe => Etape::MiseEnChauffe,
        };
        Self {
            mode,
            etape,
            fait: 0,
            total: None,
            fraction: None,
            en_cours: None,
            plus_haut_en_cours: 0,
            par_compteur: false,
            releve: None,
            pipelines_prets: None,
            termine: false,
            dernier_instant: Duration::ZERO,
            echantillons: VecDeque::new(),
        }
    }

    /// Lit une ligne écrite à l'instant `instant`. Rend la ligne si elle a été prise en compte, et `None` si elle ne
    /// sert pas dans ce mode.
    pub fn lire_ligne(&mut self, ligne: &str, instant: Duration) -> Option<LigneShaders> {
        let lue = analyser_ligne(ligne)?;
        let instant = instant.max(self.dernier_instant);
        match (self.mode, lue) {
            (_, LigneShaders::Releve { listes, .. }) => self.releve = Some(listes),
            (ModePreparation::PreparerShaders, LigneShaders::Progression { fait, total }) => {
                self.etape = Etape::Pipelines;
                self.fait = self.fait.max(fait);
                self.total = Some(total);
                self.avancer(ratio(self.fait, total), instant);
            }
            (ModePreparation::PreparerShaders, LigneShaders::Preparation { pipelines, .. }) => {
                if pipelines.is_some() {
                    self.pipelines_prets = pipelines;
                }
                self.termine = true;
            }
            (ModePreparation::Traduire, LigneShaders::Traduction { traduits, total }) => {
                self.fait = self.fait.max(traduits);
                self.total = Some(total);
                self.avancer(ratio(self.fait, total), instant);
                self.termine = true;
            }
            (ModePreparation::MiseEnChauffe, LigneShaders::EnCreation { en_cours }) => {
                self.en_cours = Some(en_cours);
                self.plus_haut_en_cours = self.plus_haut_en_cours.max(en_cours);
                if self.plus_haut_en_cours > 0 {
                    if !self.par_compteur {
                        self.par_compteur = true;
                        self.fait = 0;
                    }
                    self.fait = self.fait.max(self.plus_haut_en_cours - en_cours);
                    self.total = Some(self.plus_haut_en_cours);
                    self.avancer(ratio(self.fait, self.plus_haut_en_cours), instant);
                }
            }
            _ => return None,
        }
        self.dernier_instant = instant;
        Some(lue)
    }

    /// Note un comptage des pipelines prêts ([`compter_pipelines`]) pendant une mise en chauffe. Tant que le compteur
    /// `(N being made)` n'a pas été positif, l'avancement est ce nombre rapporté au dernier `listed=` non nul.
    pub fn noter_pipelines_prets(&mut self, pipelines: u64, instant: Duration) {
        self.pipelines_prets = Some(pipelines);
        let instant = instant.max(self.dernier_instant);
        self.dernier_instant = instant;
        if self.mode == ModePreparation::MiseEnChauffe
            && !self.par_compteur
            && let Some(releve) = self.releve.filter(|&releve| releve > 0)
        {
            self.fait = self.fait.max(pipelines.min(releve));
            self.total = Some(releve);
            self.avancer(ratio(self.fait, releve), instant);
        }
    }

    /// Avancement à l'instant `maintenant`. Le temps restant suit le rythme d'au moins les 30 dernières secondes ;
    /// sans nouvelle ligne, ce rythme baisse et l'estimation s'allonge.
    pub fn avancement(&self, maintenant: Duration) -> Avancement {
        let (numero_etape, etapes) = match (self.mode, self.etape) {
            (ModePreparation::PreparerShaders, Etape::Lecture) => (1, 2),
            (ModePreparation::PreparerShaders, _) => (2, 2),
            _ => (1, 1),
        };
        Avancement {
            etape: self.etape,
            numero_etape,
            etapes,
            fait: self.fait,
            total: self.total,
            pourcent: self.fraction.map(pourcent_entier),
            en_cours: self.en_cours,
            releve: self.releve,
            pipelines_prets: self.pipelines_prets,
            termine: self.termine,
            ecoule: maintenant.max(self.dernier_instant),
            reste: self.reste(maintenant),
        }
    }

    fn avancer(&mut self, fraction: f64, instant: Duration) {
        let fraction = self
            .fraction
            .map_or(fraction, |avant| avant.max(fraction))
            .clamp(0.0, 1.0);
        self.fraction = Some(fraction);
        self.echantillons.push_back((instant, fraction));
        // On garde le dernier échantillon d'avant la fenêtre : le rythme est mesuré sur 30 s au moins.
        while self.echantillons.len() > 2 && self.echantillons[1].0 + FENETRE_ESTIMATION <= instant {
            self.echantillons.pop_front();
        }
    }

    fn reste(&self, maintenant: Duration) -> Option<Duration> {
        if self.termine {
            return None;
        }
        let fraction = self.fraction?;
        if fraction >= 1.0 {
            return Some(Duration::ZERO);
        }
        let &(debut, fraction_debut) = self.echantillons.front()?;
        let &(dernier, _) = self.echantillons.back()?;
        let duree = maintenant.max(dernier).checked_sub(debut)?.as_secs_f64();
        let vitesse = (fraction - fraction_debut) / duree;
        if !vitesse.is_finite() || vitesse <= 0.0 {
            return None;
        }
        Duration::try_from_secs_f64((1.0 - fraction) / vitesse).ok()
    }
}

fn ratio(fait: u64, total: u64) -> f64 {
    if total == 0 { 1.0 } else { fait as f64 / total as f64 }
}

/// Pourcentage entier arrondi, mais 100 seulement quand tout est fait (99,6 % s'affiche 99).
fn pourcent_entier(fraction: f64) -> u32 {
    if fraction >= 1.0 {
        100
    } else {
        ((fraction * 100.0).round() as u32).min(99)
    }
}

/// « Étape 2 sur 2 : création des pipelines ».
pub fn texte_etape(avancement: &Avancement) -> String {
    textes::texte_avec(
        "shaders.preparation.etape",
        &[
            ("etape", avancement.numero_etape.to_string().as_str()),
            ("etapes", avancement.etapes.to_string().as_str()),
            ("nom_etape", textes::texte(avancement.etape.cle_texte()).as_str()),
        ],
    )
}

/// « 46 % · 38 412 sur 83 044 », ou `None` tant que le total est inconnu (barre indéterminée).
pub fn texte_avancement(avancement: &Avancement) -> Option<String> {
    let total = avancement.total?;
    let pourcent = avancement.pourcent?;
    Some(textes::texte_avec(
        "shaders.preparation.avancement",
        &[
            ("pourcent", pourcent.to_string().as_str()),
            ("fait", milliers(avancement.fait).as_str()),
            ("total", milliers(total).as_str()),
        ],
    ))
}

/// Nombre mis en forme dans la langue des textes : « 83 521 » ou « 83,521 » (règle 5 de `textes\README.md`).
fn milliers(nombre: u64) -> String {
    crate::nombres::entier(nombre)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // ----- Outils de test : dossiers temporaires et scénarios -----

    /// Dossier temporaire propre au test, supprimé à la fin. Les tests n'écrivent que là (par. 6.1, règle 3).
    struct DossierTemporaire(PathBuf);

    impl DossierTemporaire {
        fn nouveau(nom: &str) -> Self {
            static COMPTEUR: AtomicUsize = AtomicUsize::new(0);
            let numero = COMPTEUR.fetch_add(1, Ordering::Relaxed);
            let chemin = std::env::temp_dir().join(format!("jlvi-t16-{}-{nom}-{numero}", std::process::id()));
            fs::create_dir_all(&chemin).expect("création du dossier temporaire");
            Self(chemin)
        }

        fn pipelines(&self) -> PathBuf {
            self.0.join(DOSSIER_PIPELINES)
        }
    }

    impl Drop for DossierTemporaire {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const CARTE: &str = "1fb3e936d28878551a8ad573e15cd0409e11d70e139704fdc94b8f7d7ac42f75";
    const AUTRE_CARTE: &str = "8c3a5e0f2b1d4c6e8a0b2c4d6e8f0a1b3c5d7e9f1a2b4c6d8e0f2a4b6c8d0e2f";

    fn nom_larp(carte: &str, pilote: &str) -> String {
        format!("blobs-windows-v1-{carte}-{pilote}-plain")
    }

    /// Faux dossier de pipelines : 256 sous-dossiers `00` à `ff`, avec `par_sous_dossier(i)` fichiers dans le i-ème.
    fn faux_dossier(pipelines: &Path, nom: &str, par_sous_dossier: impl Fn(usize) -> usize) -> PathBuf {
        let dossier = pipelines.join(nom);
        for i in 0..256 {
            let sous_dossier = dossier.join(format!("{i:02x}"));
            fs::create_dir_all(&sous_dossier).expect("sous-dossier");
            for j in 0..par_sous_dossier(i) {
                fs::write(sous_dossier.join(format!("{:030x}", i * 1000 + j)), b"VICBLOB1").expect("faux pipeline");
            }
        }
        dossier
    }

    /// Recule la date de modification d'un dossier créé par le test, dans le dossier temporaire.
    fn dater(dossier: &Path, il_y_a: Duration) {
        #[cfg(windows)]
        let fichier = {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            fs::OpenOptions::new()
                .access_mode(FILE_WRITE_ATTRIBUTES)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(dossier)
        };
        #[cfg(not(windows))]
        let fichier = fs::File::open(dossier);
        let fichier = fichier.expect("ouverture du dossier pour le dater");
        fichier
            .set_modified(SystemTime::now() - il_y_a)
            .expect("date du dossier");
    }

    fn ms(millisecondes: u64) -> Duration {
        Duration::from_millis(millisecondes)
    }

    fn dossier_des_scenarios() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/donnees/scenarios")
    }

    /// Lignes d'un scénario de `tests\donnees\scenarios` avec leur délai, `{h}` remplacé par un horodatage.
    fn scenario(nom: &str) -> Vec<(Duration, String)> {
        let chemin = dossier_des_scenarios().join(nom);
        let texte =
            fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("scénario {} illisible : {e}", chemin.display()));
        texte
            .trim_start_matches('\u{feff}')
            .lines()
            .filter_map(|ligne| {
                if ligne.trim().is_empty() || ligne.starts_with('#') || ligne.starts_with("exit\t") {
                    return None;
                }
                let mut morceaux = ligne.splitn(3, '\t');
                let delai: u64 = morceaux.next()?.parse().ok()?;
                if morceaux.next()? == "ecrire" {
                    return None;
                }
                let texte = morceaux
                    .next()
                    .unwrap_or("")
                    .replace("{h}", "2026-12-11T10:00:00.000000Z");
                Some((ms(delai), texte))
            })
            .collect()
    }

    fn noms_des_scenarios() -> Vec<String> {
        let mut noms: Vec<String> = fs::read_dir(dossier_des_scenarios())
            .expect("dossier des scénarios")
            .filter_map(|entree| entree.ok()?.file_name().into_string().ok())
            .filter(|nom| nom.ends_with(".txt"))
            .collect();
        noms.sort();
        noms
    }

    /// Rejoue un scénario dans un suivi ; rend l'avancement après chaque ligne prise en compte.
    fn rejouer(mode: ModePreparation, nom: &str) -> (SuiviPreparation, Vec<(Duration, LigneShaders, Avancement)>) {
        let mut suivi = SuiviPreparation::nouveau(mode);
        let mut releves = Vec::new();
        for (instant, ligne) in scenario(nom) {
            if let Some(lue) = suivi.lire_ligne(&ligne, instant) {
                releves.push((instant, lue, suivi.avancement(instant)));
            }
        }
        (suivi, releves)
    }

    // ----- Noms des dossiers -----

    #[test]
    fn disposition_des_noms() {
        assert_eq!(disposition_du_nom("blobs"), Some(Disposition::Unique));
        assert_eq!(disposition_du_nom("BLOBS"), Some(Disposition::Unique));
        assert_eq!(
            disposition_du_nom(&nom_larp(CARTE, "0020000000100863")),
            Some(Disposition::CarteEtPilote {
                carte: CARTE.into(),
                pilote: "0020000000100863".into()
            })
        );
        assert_eq!(
            disposition_du_nom("blobs-0123456789abcdef"),
            Some(Disposition::Hote {
                hote: "0123456789abcdef".into()
            })
        );
        assert_eq!(disposition_du_nom("blobs-autre-chose"), Some(Disposition::Autre));
        assert_eq!(disposition_du_nom("blobs-pix"), None);
        assert_eq!(
            disposition_du_nom(&format!("blobs-windows-v1-{CARTE}-0020000000100863-pix")),
            None
        );
        assert_eq!(disposition_du_nom("blobs-"), None);
        assert_eq!(disposition_du_nom("created-pipelines.bin"), None);
        assert_eq!(disposition_du_nom("shaders"), None);
    }

    #[test]
    fn raisons_du_changement() {
        let ancien = nom_larp(CARTE, "0020000000100863");
        assert_eq!(raison_du_changement(&ancien, &ancien), None);
        assert_eq!(
            raison_du_changement(&ancien, &nom_larp(CARTE, "0020000000100900")),
            Some(RaisonDuChangement::Pilote)
        );
        assert_eq!(
            raison_du_changement(&ancien, &nom_larp(AUTRE_CARTE, "0020000000100863")),
            Some(RaisonDuChangement::Carte)
        );
        assert_eq!(
            raison_du_changement("blobs-0123456789abcdef", "blobs-fedcba9876543210"),
            Some(RaisonDuChangement::Inconnue)
        );
        assert_eq!(
            raison_du_changement("blobs", &ancien),
            Some(RaisonDuChangement::Inconnue)
        );
        assert_eq!(raison_du_changement(&ancien, "blobs-pix"), None);
    }

    // ----- Comptage sur de fausses arborescences de 256 sous-dossiers -----

    #[test]
    fn ancienne_disposition_larp_comptee_jusqu_au_seuil() {
        let temp = DossierTemporaire::nouveau("larp");
        let dossier = faux_dossier(&temp.pipelines(), &nom_larp(CARTE, "0020000000100863"), |_| 2);
        // Ne comptent pas : le manifeste en tête, les fichiers temporaires, les listes à côté, un autre sous-dossier.
        fs::write(dossier.join("warm-manifest-v1.bin"), b"m").unwrap();
        fs::write(dossier.join("00").join("0123456789abcdef0123456789abcd.4242.tmp"), b"t").unwrap();
        fs::write(
            dossier.join("ff").join("fedcba9876543210fedcba98765432.4242.7.TMP"),
            b"t",
        )
        .unwrap();
        fs::create_dir_all(dossier.join("divers")).unwrap();
        fs::write(dossier.join("divers").join("x"), b"x").unwrap();
        fs::write(temp.pipelines().join("created-pipelines.bin"), b"l").unwrap();

        assert_eq!(compter_pipelines(&dossier, u64::MAX).unwrap(), 512);

        let etat = etat_des_shaders(&temp.0, 500).unwrap();
        assert_eq!(etat.verdict, Verdict::Prets);
        assert_eq!(etat.pipelines, 500, "le comptage s'arrête au seuil");
        assert!(etat.jouer_permis());
        assert_eq!(etat.changement, None);
        let compte = etat.dossier.as_ref().expect("dossier compté");
        assert_eq!(compte.chemin, dossier);
        assert!(matches!(compte.disposition, Disposition::CarteEtPilote { .. }));

        let etat = etat_des_shaders(&temp.0, 600).unwrap();
        assert_eq!((etat.verdict, etat.pipelines), (Verdict::PasPrets, 512));
        assert!(!etat.jouer_permis());
        assert_eq!(etat.changement, None, "un seul dossier : pas de changement de pilote");
    }

    #[test]
    fn nouvelle_disposition_vodka_comptee() {
        let temp = DossierTemporaire::nouveau("vodka");
        let dossier = faux_dossier(&temp.pipelines(), "blobs", |i| usize::from(i.is_multiple_of(2)) * 3);
        fs::write(dossier.join("10").join("0123456789abcdef0123456789abcd.99.3.tmp"), b"t").unwrap();
        assert_eq!(compter_pipelines(&dossier, u64::MAX).unwrap(), 384);

        let etat = etat_des_shaders(&temp.0, 300).unwrap();
        assert_eq!((etat.verdict, etat.pipelines), (Verdict::Prets, 300));
        assert_eq!(etat.dossier.unwrap().disposition, Disposition::Unique);

        let etat = etat_des_shaders(&temp.0, SEUIL_PAR_DEFAUT).unwrap();
        assert_eq!((etat.verdict, etat.pipelines), (Verdict::PasPrets, 384));
        assert_eq!(etat.changement, None);
    }

    #[test]
    fn le_comptage_s_arrete_des_le_seuil() {
        let temp = DossierTemporaire::nouveau("arret");
        let dossier = faux_dossier(&temp.pipelines(), "blobs", |_| 3);
        assert_eq!(compter(&dossier, 3).unwrap(), (3, 1), "un seul sous-dossier lu");
        assert_eq!(compter(&dossier, 4).unwrap(), (4, 2));
        assert_eq!(compter(&dossier, 0).unwrap(), (0, 0));
        assert_eq!(compter(&dossier, u64::MAX).unwrap(), (768, 256));
    }

    #[test]
    fn changement_de_pilote_detecte() {
        let temp = DossierTemporaire::nouveau("pilote");
        let ancien = faux_dossier(&temp.pipelines(), &nom_larp(CARTE, "0020000000100863"), |_| 2);
        let nouveau = faux_dossier(&temp.pipelines(), &nom_larp(CARTE, "0020000000100900"), |i| {
            usize::from(i < 10)
        });
        dater(&ancien, Duration::from_secs(3 * 24 * 3600));
        dater(&nouveau, Duration::from_secs(60));

        let etat = etat_des_shaders(&temp.0, 500).unwrap();
        assert_eq!(
            (etat.verdict, etat.pipelines),
            (Verdict::PasPrets, 10),
            "le dossier le plus récent est compté"
        );
        assert_eq!(etat.dossier.as_ref().unwrap().chemin, nouveau);
        let changement = etat.changement.as_ref().expect("nouveau pilote détecté");
        assert_eq!(changement.raison, RaisonDuChangement::Pilote);
        assert_eq!(changement.ancien.chemin, ancien);
        assert_eq!(changement.nouveau.chemin, nouveau);
        let texte = texte_changement(changement);
        assert!(texte.starts_with("Nouveau pilote détecté"), "{texte}");
        assert!(texte.contains(&nouveau.display().to_string()), "{texte}");

        // Le même nouveau dossier, une fois plein : plus rien à expliquer.
        let etat = etat_des_shaders(&temp.0, 10).unwrap();
        assert_eq!((etat.verdict, etat.changement), (Verdict::Prets, None));

        // Dates inversées : l'ancien dossier redevient le plus récent, et il est prêt.
        dater(&ancien, Duration::from_secs(1));
        let etat = etat_des_shaders(&temp.0, 500).unwrap();
        assert_eq!((etat.verdict, etat.pipelines), (Verdict::Prets, 500));
        assert_eq!(etat.dossier.unwrap().chemin, ancien);
    }

    #[test]
    fn changement_de_carte_detecte() {
        let temp = DossierTemporaire::nouveau("carte");
        let ancien = faux_dossier(&temp.pipelines(), &nom_larp(CARTE, "0020000000100863"), |_| 1);
        let nouveau = faux_dossier(&temp.pipelines(), &nom_larp(AUTRE_CARTE, "0020000000100863"), |_| 0);
        dater(&ancien, Duration::from_secs(7200));
        dater(&nouveau, Duration::from_secs(10));
        let etat = etat_des_shaders(&temp.0, 200).unwrap();
        assert_eq!((etat.verdict, etat.pipelines), (Verdict::PasPrets, 0));
        let changement = etat.changement.expect("nouvelle carte détectée");
        assert_eq!(changement.raison, RaisonDuChangement::Carte);
        assert!(texte_changement(&changement).starts_with("Nouvelle carte graphique détectée"));
    }

    #[test]
    fn changement_entre_dispositions_vodka_et_larp() {
        let temp = DossierTemporaire::nouveau("mixte");
        let ancien = faux_dossier(&temp.pipelines(), "blobs", |_| 1);
        let nouveau = faux_dossier(&temp.pipelines(), &nom_larp(CARTE, "0020000000100863"), |_| 0);
        dater(&ancien, Duration::from_secs(7200));
        dater(&nouveau, Duration::from_secs(10));
        let etat = etat_des_shaders(&temp.0, 100).unwrap();
        let changement = etat.changement.expect("nouveau dossier détecté");
        assert_eq!(changement.raison, RaisonDuChangement::Inconnue);
        assert!(texte_changement(&changement).starts_with("Nouveau pilote détecté"));
    }

    #[test]
    fn dossiers_pix_ignores() {
        let temp = DossierTemporaire::nouveau("pix");
        let normal = faux_dossier(&temp.pipelines(), &nom_larp(CARTE, "0020000000100863"), |_| 1);
        let pix = faux_dossier(
            &temp.pipelines(),
            &format!("blobs-windows-v1-{CARTE}-0020000000100863-pix"),
            |_| 0,
        );
        let pix_wine = faux_dossier(&temp.pipelines(), "blobs-pix", |_| 0);
        dater(&normal, Duration::from_secs(7200));
        dater(&pix, Duration::from_secs(10));
        dater(&pix_wine, Duration::from_secs(5));
        assert_eq!(dossiers_blobs(&temp.0).unwrap().len(), 1);
        let etat = etat_des_shaders(&temp.0, 256).unwrap();
        assert_eq!(
            (etat.verdict, etat.pipelines, etat.changement),
            (Verdict::Prets, 256, None)
        );
    }

    #[test]
    fn cache_absent_vide_ou_controle_desactive() {
        let temp = DossierTemporaire::nouveau("vide");
        let absent = temp.0.join("pas-de-cache");
        let etat = etat_des_shaders(&absent, 500).unwrap();
        assert_eq!(etat.verdict, Verdict::AucunCache);
        assert!(!etat.jouer_permis());

        // Un dossier pipelines avec ses listes mais sans dossier de pipelines (la première version du contrôle du
        // script comptait ces listes).
        fs::create_dir_all(temp.pipelines()).unwrap();
        fs::write(temp.pipelines().join("created-pipelines.bin"), b"l").unwrap();
        fs::write(temp.pipelines().join("blobs-faux-fichier"), b"pas un dossier").unwrap();
        assert_eq!(etat_des_shaders(&temp.0, 500).unwrap().verdict, Verdict::AucunCache);

        let etat = etat_des_shaders(&absent, 0).unwrap();
        assert_eq!(etat.verdict, Verdict::ControleDesactive);
        assert!(etat.jouer_permis());
        assert_eq!(texte_etat(&etat, None), "contrôle désactivé pour ce profil (seuil à 0)");
    }

    #[test]
    fn textes_de_l_etat() {
        let mut etat = EtatShaders {
            seuil: 50_000,
            pipelines: 50_000,
            dossier: None,
            changement: None,
            verdict: Verdict::Prets,
        };
        assert_eq!(
            texte_etat(&etat, Some(87_581)),
            "50\u{a0}000 pipelines prêts (dernier relevé du jeu\u{a0}: 87\u{a0}581)"
        );
        assert_eq!(
            texte_etat(&etat, None),
            "prêts\u{a0}: 50\u{a0}000 pipelines (seuil 50\u{a0}000)"
        );
        etat.verdict = Verdict::PasPrets;
        etat.pipelines = 1234;
        assert_eq!(
            texte_etat(&etat, Some(0)),
            "non prêts\u{a0}: 1\u{a0}234 pipelines sur 50\u{a0}000"
        );
        etat.verdict = Verdict::AucunCache;
        assert_eq!(texte_etat(&etat, None), "aucun cache de pipelines pour ce profil");
    }

    // ----- Lignes de la couche -----

    #[test]
    fn lignes_reconnues() {
        assert_eq!(
            analyser_ligne("PROGRESS 64/1000"),
            Some(LigneShaders::Progression { fait: 64, total: 1000 })
        );
        assert_eq!(
            analyser_ligne("PROGRESS 1000/1000\r"),
            Some(LigneShaders::Progression {
                fait: 1000,
                total: 1000
            })
        );
        assert_eq!(
            analyser_ligne(
                "prepared     998/1000 shaders (412 cached, 586 newly translated, 998 pipelines, 2 skipped)"
            ),
            Some(LigneShaders::Preparation {
                prepares: 998,
                total: 1000,
                pipelines: Some(998)
            })
        );
        assert_eq!(
            analyser_ligne("prepared     0/0 shaders (no shader containers found)"),
            Some(LigneShaders::Preparation {
                prepares: 0,
                total: 0,
                pipelines: None
            })
        );
        assert_eq!(
            analyser_ligne("programs     40210 translated of 40623 (91234567 IR instructions)"),
            Some(LigneShaders::Traduction {
                traduits: 40210,
                total: 40623
            })
        );
        let images = "2026-12-11T14:04:21.751884Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (0.3 ms preparing: \
                      copies 0.0 ms 0.0 MB; 0.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 1 draws/frame; dropped per \
                      frame: 0 without a host pipeline (52641 being made), 0 indirect executions";
        assert_eq!(
            analyser_ligne(images),
            Some(LigneShaders::EnCreation { en_cours: 52641 })
        );
        let releve = "2026-12-11T10:00:10.840000Z  INFO larp_gpu::pipeline::make: pipelines: those of the title's \
                      creations in earlier runs are queued listed=87581 queued=87581 quad_mask_variants=174 \
                      without_a_stored_shader=0 ms=1928";
        assert_eq!(
            analyser_ligne(releve),
            Some(LigneShaders::Releve {
                listes: 87581,
                en_file: 87581
            })
        );

        // Forme réelle des journaux du banc : couleurs ANSI de tracing autour des champs (vodka-w1, 11/12).
        let couleurs = "\u{1b}[2m2026-12-11T14:04:16.224594Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \
                        \u{1b}[2mlarp_gpu::pipeline::make\u{1b}[0m\u{1b}[2m:\u{1b}[0m pipelines: those of the title's \
                        creations in earlier runs are queued \u{1b}[3mlisted\u{1b}[0m\u{1b}[2m=\u{1b}[0m0 \
                        \u{1b}[3mqueued\u{1b}[0m\u{1b}[2m=\u{1b}[0m0 \u{1b}[3mms\u{1b}[0m\u{1b}[2m=\u{1b}[0m23";
        assert_eq!(
            analyser_ligne(couleurs),
            Some(LigneShaders::Releve { listes: 0, en_file: 0 })
        );
        let (_, corps) = images.split_once("INFO ").unwrap();
        let couleurs = format!(
            "\u{1b}[2m2026-12-11T14:04:21.751884Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \
             \u{1b}[2mlarp_gpu::host\u{1b}[0m\u{1b}[2m:\u{1b}[0m {}",
            corps.trim_start_matches("larp_gpu::host: ")
        );
        assert_eq!(
            analyser_ligne(&couleurs),
            Some(LigneShaders::EnCreation { en_cours: 52641 })
        );

        // Lignes voisines qui ne doivent rien donner.
        for ligne in [
            "",
            "PROGRESS",
            "PROGRESS 64/",
            "PROGRESS 64/1000 extra",
            "PROGRESS -1/1000",
            "PROGRESSION 1/2",
            "x PROGRESS 1/2",
            "prepared shaders",
            "programs     40210 compiled of 40623",
            "2026-12-11T14:04:16Z  INFO larp_gpu::pipeline::make: title's watchdog: fed while pipelines are being made",
            "dropped per frame: 0 without a host pipeline (some being made)",
            "pipelines: listed=5",
            "pipelines: unlisted=5 queued=5",
            "pipeline creations: listed for the next start new=3 listed=12",
            "containers   41873 (1250 duplicates skipped)",
            "DXIL         27310 emitted of 27355 vertex and pixel programs; 0 validated, 27310 pipelines",
        ] {
            assert_eq!(analyser_ligne(ligne), None, "ligne : {ligne:?}");
        }
    }

    #[test]
    fn chaque_ligne_ne_vient_que_de_son_scenario() {
        let noms = noms_des_scenarios();
        assert!(noms.len() >= 8, "scénarios attendus : {noms:?}");
        for nom in &noms {
            let lues: Vec<LigneShaders> = scenario(nom)
                .iter()
                .filter_map(|(_, ligne)| analyser_ligne(ligne))
                .collect();
            let progressions = lues
                .iter()
                .filter(|l| matches!(l, LigneShaders::Progression { .. }))
                .count();
            let preparations = lues
                .iter()
                .filter(|l| matches!(l, LigneShaders::Preparation { .. }))
                .count();
            let traductions = lues
                .iter()
                .filter(|l| matches!(l, LigneShaders::Traduction { .. }))
                .count();
            let preparation = nom.starts_with("02-");
            assert_eq!(progressions, if preparation { 17 } else { 0 }, "{nom}");
            assert_eq!(preparations, usize::from(preparation), "{nom}");
            assert_eq!(traductions, usize::from(nom.starts_with("08-")), "{nom}");
        }
    }

    #[test]
    fn scenario_01_releve_et_compteur() {
        let lignes = scenario("01-demarrage-normal.txt");
        assert_eq!(dernier_releve(lignes.iter().map(|(_, l)| l.as_str())), Some(87581));
        let compteurs: Vec<u64> = lignes
            .iter()
            .filter_map(|(_, l)| match analyser_ligne(l) {
                Some(LigneShaders::EnCreation { en_cours }) => Some(en_cours),
                _ => None,
            })
            .collect();
        assert_eq!(compteurs.first(), Some(&37322));
        assert!(compteurs[1..].iter().all(|&n| n == 0), "{compteurs:?}");

        let (suivi, releves) = rejouer(ModePreparation::MiseEnChauffe, "01-demarrage-normal.txt");
        let (instant, _, avancement) = &releves[0];
        assert_eq!(*instant, ms(10_840), "listed=87581 à 10,8 s");
        assert_eq!((avancement.releve, avancement.pourcent), (Some(87581), None));
        let fin = suivi.avancement(ms(75_900));
        assert_eq!(
            (fin.pourcent, fin.fait, fin.total, fin.en_cours),
            (Some(100), 37322, Some(37322), Some(0))
        );
        assert_eq!(fin.reste, Some(Duration::ZERO));
        assert!(
            !fin.termine,
            "une partie de mise en chauffe ne se termine pas par une ligne"
        );
    }

    #[test]
    fn scenario_02_preparation() {
        let mut suivi = SuiviPreparation::nouveau(ModePreparation::PreparerShaders);
        let avant = suivi.avancement(Duration::ZERO);
        assert_eq!((avant.etape, avant.numero_etape, avant.etapes), (Etape::Lecture, 1, 2));
        assert_eq!((avant.total, avant.pourcent, avant.reste), (None, None, None));
        assert_eq!(
            texte_etape(&avant),
            "Étape 1 sur 2\u{a0}: lecture des programmes du jeu"
        );
        assert_eq!(
            texte_avancement(&avant),
            None,
            "barre indéterminée avant PROGRESS 0/1000"
        );

        let mut pourcents = Vec::new();
        let mut restes = Vec::new();
        for (instant, ligne) in scenario("02-preparation-shaders.txt") {
            if let Some(LigneShaders::Progression { .. }) = suivi.lire_ligne(&ligne, instant) {
                let avancement = suivi.avancement(instant);
                assert_eq!((avancement.etape, avancement.numero_etape), (Etape::Pipelines, 2));
                pourcents.push(avancement.pourcent.expect("pourcentage"));
                restes.push((instant, avancement.reste));
            }
        }
        assert_eq!(pourcents.len(), 17);
        assert_eq!(pourcents[0], 0, "PROGRESS 0/1000 à 2,4 s");
        assert_eq!(pourcents[6], 38, "384/1000");
        assert!(pourcents.windows(2).all(|paire| paire[0] <= paire[1]), "{pourcents:?}");
        assert_eq!(*pourcents.last().unwrap(), 100);

        // Le temps restant se corrige quand le rythme ralentit après 384/1000.
        let reste_a = |millisecondes: u64| {
            restes
                .iter()
                .find(|(instant, _)| *instant == ms(millisecondes))
                .and_then(|(_, reste)| *reste)
                .unwrap_or_else(|| panic!("pas de temps restant à {millisecondes} ms"))
        };
        assert!(
            reste_a(12_800) < reste_a(41_000),
            "{:?} puis {:?}",
            reste_a(12_800),
            reste_a(41_000)
        );
        let ecart = (reste_a(48_700).as_secs_f64() - 26.6).abs() / 26.6;
        assert!(
            ecart < 0.15,
            "à 48,7 s, reste estimé {:?} au lieu de 26,6 s",
            reste_a(48_700)
        );

        let fin = suivi.avancement(ms(75_302));
        assert!(fin.termine);
        assert_eq!((fin.fait, fin.total, fin.pourcent), (1000, Some(1000), Some(100)));
        assert_eq!((fin.pipelines_prets, fin.reste), (Some(998), None));
        assert_eq!(texte_etape(&fin), "Étape 2 sur 2\u{a0}: création des pipelines");
        assert_eq!(
            texte_avancement(&fin).unwrap(),
            "100\u{a0}% · 1\u{a0}000 sur 1\u{a0}000"
        );
    }

    #[test]
    fn scenario_07_mise_en_chauffe_monotone() {
        let (suivi, releves) = rejouer(ModePreparation::MiseEnChauffe, "07-demarrage-tres-lent.txt");
        assert_eq!(releves[0].1, LigneShaders::Releve { listes: 0, en_file: 0 });
        let pourcents: Vec<u32> = releves.iter().filter_map(|(_, _, a)| a.pourcent).collect();
        assert!(pourcents.windows(2).all(|paire| paire[0] <= paire[1]), "{pourcents:?}");
        assert_eq!(pourcents.first(), Some(&0), "52641 au départ");

        let a = |millisecondes: u64| {
            releves
                .iter()
                .rev()
                .find(|(instant, ..)| *instant <= ms(millisecondes))
                .map(|(_, _, avancement)| avancement.clone())
                .unwrap()
        };
        assert_eq!(
            (a(71_940).total, a(71_940).pourcent),
            (Some(59556), Some(0)),
            "le compteur monte jusqu'à 59556"
        );
        assert_eq!((a(256_940).en_cours, a(256_940).pourcent), (Some(55000), Some(8)));
        // Temps restant : plus de 10 min quand le compteur décroît lentement, puis corrigé quand il décroît vite.
        assert!(
            a(256_940).reste.unwrap() > Duration::from_secs(600),
            "{:?}",
            a(256_940).reste
        );
        assert!(
            a(301_940).reste.unwrap() < Duration::from_secs(180),
            "{:?}",
            a(301_940).reste
        );
        assert_eq!(
            (a(406_940).pourcent, a(406_940).reste),
            (Some(100), Some(Duration::ZERO))
        );
        // Entrée dans le monde : petit regain du compteur, sans recul de la barre.
        let regain = a(451_940);
        assert_eq!(
            (regain.en_cours, regain.pourcent, regain.fait),
            (Some(3717), Some(100), 59556)
        );

        let fin = suivi.avancement(ms(481_900));
        assert_eq!((fin.en_cours, fin.pourcent, fin.releve), (Some(0), Some(100), Some(0)));
        assert_eq!((fin.etape, fin.numero_etape, fin.etapes), (Etape::MiseEnChauffe, 1, 1));
        assert_eq!(texte_etape(&fin), "Étape 1 sur 1\u{a0}: partie de mise en chauffe");
    }

    #[test]
    fn scenario_08_traduction() {
        let mut suivi = SuiviPreparation::nouveau(ModePreparation::Traduire);
        let mut lue = None;
        for (instant, ligne) in scenario("08-traduction-pipelines.txt") {
            let avant = suivi.avancement(instant);
            if lue.is_none() {
                assert_eq!(
                    (avant.total, avant.pourcent, avant.reste),
                    (None, None, None),
                    "barre indéterminée"
                );
                assert_eq!(texte_etape(&avant), "Étape 1 sur 1\u{a0}: traduction des programmes");
            }
            if let Some(ligne) = suivi.lire_ligne(&ligne, instant) {
                lue = Some((instant, ligne));
            }
        }
        assert_eq!(
            lue,
            Some((
                ms(48_500),
                LigneShaders::Traduction {
                    traduits: 40210,
                    total: 40623
                }
            ))
        );
        let fin = suivi.avancement(ms(48_503));
        assert_eq!(
            (fin.fait, fin.total, fin.pourcent, fin.termine),
            (40210, Some(40623), Some(99), true)
        );
        assert_eq!(
            texte_avancement(&fin).unwrap(),
            "99\u{a0}% · 40\u{a0}210 sur 40\u{a0}623"
        );
    }

    #[test]
    fn mise_en_chauffe_par_releve_puis_par_compteur() {
        let mut suivi = SuiviPreparation::nouveau(ModePreparation::MiseEnChauffe);
        // Sans relevé, le comptage seul ne donne pas d'avancement.
        suivi.noter_pipelines_prets(1000, ms(1000));
        assert_eq!(suivi.avancement(ms(1000)).pourcent, None);
        let releve = "pipelines: those of the title's creations in earlier runs are queued listed=4000 queued=4000";
        assert!(suivi.lire_ligne(releve, ms(5000)).is_some());
        suivi.noter_pipelines_prets(2000, ms(10_000));
        let a = suivi.avancement(ms(10_000));
        assert_eq!(
            (a.fait, a.total, a.pourcent, a.pipelines_prets),
            (2000, Some(4000), Some(50), Some(2000))
        );
        suivi.noter_pipelines_prets(3000, ms(20_000));
        assert_eq!(suivi.avancement(ms(20_000)).pourcent, Some(75));
        assert!(suivi.avancement(ms(20_000)).reste.is_some());
        // Le compteur positif prend le relais, sans faire reculer la barre.
        suivi.lire_ligne(
            "dropped per frame: 0 without a host pipeline (800 being made), 0 indirect",
            ms(25_000),
        );
        let a = suivi.avancement(ms(25_000));
        assert_eq!(
            (a.fait, a.total, a.pourcent, a.en_cours),
            (0, Some(800), Some(75), Some(800))
        );
        suivi.lire_ligne(
            "dropped per frame: 0 without a host pipeline (0 being made), 0 indirect",
            ms(30_000),
        );
        assert_eq!(suivi.avancement(ms(30_000)).pourcent, Some(100));
        suivi.noter_pipelines_prets(3500, ms(35_000));
        let a = suivi.avancement(ms(35_000));
        assert_eq!((a.fait, a.total, a.pipelines_prets), (800, Some(800), Some(3500)));
    }

    #[test]
    fn le_temps_restant_s_allonge_sans_nouvelle_ligne() {
        let mut suivi = SuiviPreparation::nouveau(ModePreparation::PreparerShaders);
        suivi.lire_ligne("PROGRESS 0/1000", ms(0));
        suivi.lire_ligne("PROGRESS 100/1000", ms(10_000));
        let tout_de_suite = suivi.avancement(ms(10_000)).reste.unwrap();
        let plus_tard = suivi.avancement(ms(60_000)).reste.unwrap();
        assert!((tout_de_suite.as_secs_f64() - 90.0).abs() < 0.01, "{tout_de_suite:?}");
        assert!(plus_tard > tout_de_suite, "{plus_tard:?}");
        assert_eq!(suivi.avancement(ms(60_000)).ecoule, ms(60_000));
        // Une ligne d'un autre mode n'est pas prise en compte.
        assert_eq!(
            suivi.lire_ligne("programs     1 translated of 2 (3 IR instructions)", ms(61_000)),
            None
        );
    }

    #[test]
    fn releve_lu_dans_un_journal() {
        let temp = DossierTemporaire::nouveau("journal");
        let journal = temp.0.join("partie.log");
        let mut debut = Vec::new();
        debut.extend_from_slice(b"\xef\xbb\xbfjournal de test\r\n");
        debut.extend_from_slice(
            "\u{1b}[2m2026-12-11T14:04:16Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m pipelines: those of the title's creations \
             in earlier runs are queued \u{1b}[3mlisted\u{1b}[0m\u{1b}[2m=\u{1b}[0m83044 \u{1b}[3mqueued\u{1b}[0m\
             \u{1b}[2m=\u{1b}[0m83044\r\n"
                .as_bytes(),
        );
        debut.extend_from_slice(b"octets invalides : \xff\xfe queued\r\n");
        let fin = b"2026-12-11T15:00:00Z  INFO x: pipelines queued listed=87581 queued=87581";

        fs::write(&journal, [debut.as_slice(), fin].concat()).unwrap();
        assert_eq!(dernier_releve_du_journal(&journal).unwrap(), Some(87581));
        fs::write(&journal, &debut).unwrap();
        assert_eq!(dernier_releve_du_journal(&journal).unwrap(), Some(83044));
        fs::write(&journal, b"rien ici\n").unwrap();
        assert_eq!(dernier_releve_du_journal(&journal).unwrap(), None);
        assert!(dernier_releve_du_journal(&temp.0.join("absent.log")).is_err());
    }

    // ----- Textes -----

    #[test]
    fn textes_utilises_existent() {
        for cle in [
            "shaders.etat.prets",
            "shaders.etat.pas_prets",
            "shaders.etat.aucun_cache",
            "shaders.etat.controle_desactive",
            "shaders.dernier_releve",
            "shaders.nouveau_pilote",
            "shaders.nouvelle_carte",
            "shaders.preparation.etape",
            "shaders.preparation.avancement",
        ] {
            assert!(textes::existe(cle), "clé absente de fr.json : {cle}");
        }
        for etape in [
            Etape::Lecture,
            Etape::Traduction,
            Etape::Pipelines,
            Etape::MiseEnChauffe,
        ] {
            assert!(
                textes::existe(etape.cle_texte()),
                "clé absente de fr.json : {}",
                etape.cle_texte()
            );
        }
    }

    #[test]
    fn milliers_et_pourcentages() {
        assert_eq!(milliers(0), "0");
        assert_eq!(milliers(500), "500");
        assert_eq!(milliers(1000), "1\u{a0}000");
        assert_eq!(milliers(83_521), "83\u{a0}521");
        assert_eq!(milliers(1_234_567), "1\u{a0}234\u{a0}567");
        assert_eq!(pourcent_entier(0.98983), 99);
        assert_eq!(pourcent_entier(0.996), 99);
        assert_eq!(pourcent_entier(1.0), 100);
        assert_eq!(pourcent_entier(0.0), 0);
    }
}
