//! Copie assainie d'un journal, pour le joindre à un rapport de problème sans rien dire de soi.
//!
//! [`assainir`] remplace, sans tenir compte de la casse :
//! 1. le dossier du profil Windows de l'utilisateur (`%USERPROFILE%`, avec `\` ou `/`) par [`JETON_PROFIL`], s'il est
//!    suivi d'un séparateur ou d'un caractère qui ne peut pas continuer un nom de dossier ;
//! 2. le nom d'utilisateur (`%USERNAME%`) par [`JETON_UTILISATEUR`], en mot entier ;
//! 3. le nom du PC (`%COMPUTERNAME%`) par [`JETON_PC`], en mot entier.
//!
//! Un nom de moins de [`LONGUEUR_MIN`] caractères n'est pas remplacé (il effacerait des mots ordinaires). Le texte
//! remplacé n'est jamais relu : un jeton inséré ne peut pas être remplacé à son tour. Rien n'est envoyé nulle part :
//! la copie est un fichier local, que l'utilisateur joint lui-même.

/// Jeton du dossier du profil Windows.
pub const JETON_PROFIL: &str = "<PROFIL_WINDOWS>";
/// Jeton du nom d'utilisateur.
pub const JETON_UTILISATEUR: &str = "<UTILISATEUR>";
/// Jeton du nom du PC.
pub const JETON_PC: &str = "<PC>";
/// Longueur minimale (en caractères) d'un nom remplacé.
pub const LONGUEUR_MIN: usize = 2;

/// Ce qui est remplacé.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identite {
    /// Dossier du profil Windows (`C:\Users\<nom>`).
    pub profil_windows: Option<String>,
    /// Nom d'utilisateur Windows.
    pub utilisateur: Option<String>,
    /// Nom du PC.
    pub pc: Option<String>,
}

impl Identite {
    /// Celle de la session : `USERPROFILE`, `USERNAME` et `COMPUTERNAME`, lus dans l'environnement.
    pub fn de_la_session() -> Self {
        let lire = |nom: &str| {
            std::env::var(nom)
                .ok()
                .map(|valeur| valeur.trim().to_owned())
                .filter(|valeur| !valeur.is_empty())
        };
        Self {
            profil_windows: lire("USERPROFILE"),
            utilisateur: lire("USERNAME"),
            pc: lire("COMPUTERNAME"),
        }
    }
}

/// Texte assaini, avec le nombre de remplacements par jeton.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assaini {
    pub texte: String,
    /// `(jeton, nombre)`, dans l'ordre profil, utilisateur, PC ; un jeton jamais posé a 0.
    pub remplacements: Vec<(&'static str, usize)>,
}

/// Assainit `texte` (voir le module).
pub fn assainir(texte: &str, identite: &Identite) -> Assaini {
    let mut morceaux = vec![Morceau::Texte(texte.to_owned())];
    let mut remplacements = Vec::new();
    let profil = identite
        .profil_windows
        .as_deref()
        .map(|chemin| chemin.trim_end_matches(['\\', '/']));
    let mut total_profil = 0;
    if let Some(profil) = profil.filter(|profil| profil.chars().count() >= LONGUEUR_MIN) {
        let avec_barres = profil.replace('\\', "/");
        for forme in [profil.to_owned(), avec_barres] {
            total_profil += remplacer(&mut morceaux, &forme, JETON_PROFIL, Genre::Chemin);
        }
    }
    remplacements.push((JETON_PROFIL, total_profil));
    for (nom, jeton) in [
        (identite.utilisateur.as_deref(), JETON_UTILISATEUR),
        (identite.pc.as_deref(), JETON_PC),
    ] {
        let nombre = match nom.filter(|nom| nom.chars().count() >= LONGUEUR_MIN) {
            Some(nom) => remplacer(&mut morceaux, nom, jeton, Genre::Mot),
            None => 0,
        };
        remplacements.push((jeton, nombre));
    }
    let texte = morceaux
        .into_iter()
        .map(|morceau| match morceau {
            Morceau::Texte(texte) => texte,
            Morceau::Jeton(jeton) => jeton.to_owned(),
        })
        .collect();
    Assaini { texte, remplacements }
}

/// Un morceau du texte : encore à examiner, ou jeton déjà posé (jamais relu).
enum Morceau {
    Texte(String),
    Jeton(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Genre {
    /// Un chemin : il ne doit pas continuer par un caractère de nom de dossier.
    Chemin,
    /// Un mot entier : ni précédé ni suivi d'une lettre, d'un chiffre ou de `_`.
    Mot,
}

/// Remplace `motif` par `jeton` dans les morceaux de texte ; rend le nombre de remplacements.
fn remplacer(morceaux: &mut Vec<Morceau>, motif: &str, jeton: &'static str, genre: Genre) -> usize {
    let motif: Vec<char> = motif.chars().collect();
    let mut total = 0;
    let mut sortie = Vec::with_capacity(morceaux.len());
    for morceau in morceaux.drain(..) {
        let Morceau::Texte(texte) = morceau else {
            sortie.push(morceau);
            continue;
        };
        let caracteres: Vec<char> = texte.chars().collect();
        let mut debut_reste = 0;
        let mut i = 0;
        while i + motif.len() <= caracteres.len() {
            if egal_sans_casse(&caracteres[i..i + motif.len()], &motif)
                && bord_avant(&caracteres, i, genre)
                && bord_apres(&caracteres, i + motif.len(), genre)
            {
                if debut_reste < i {
                    sortie.push(Morceau::Texte(caracteres[debut_reste..i].iter().collect()));
                }
                sortie.push(Morceau::Jeton(jeton));
                total += 1;
                i += motif.len();
                debut_reste = i;
            } else {
                i += 1;
            }
        }
        if debut_reste < caracteres.len() {
            sortie.push(Morceau::Texte(caracteres[debut_reste..].iter().collect()));
        }
    }
    *morceaux = sortie;
    total
}

fn egal_sans_casse(a: &[char], b: &[char]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| x == y || x.to_lowercase().eq(y.to_lowercase()))
}

/// Caractère qui continue un mot.
fn de_mot(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn bord_avant(caracteres: &[char], i: usize, genre: Genre) -> bool {
    match genre {
        // Un chemin peut suivre n'importe quoi (« \\?\ », un guillemet, « = »…), sauf une lettre collée.
        Genre::Chemin => i == 0 || !caracteres[i - 1].is_alphanumeric(),
        Genre::Mot => i == 0 || !de_mot(caracteres[i - 1]),
    }
}

fn bord_apres(caracteres: &[char], fin: usize, genre: Genre) -> bool {
    let Some(&suivant) = caracteres.get(fin) else {
        return true;
    };
    match genre {
        // Le profil `…\user` ne doit toucher ni `…\user2` ni `…\user-ancien`.
        Genre::Chemin => !(de_mot(suivant) || suivant == '-'),
        Genre::Mot => !de_mot(suivant),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Profil Windows inventé, au nom de gabarit (jamais celui du PC qui lance les tests).
    const PROFIL: &str = r"C:\Users\user";

    fn identite() -> Identite {
        Identite {
            profil_windows: Some(PROFIL.to_owned()),
            utilisateur: Some("user".to_owned()),
            pc: Some("POSTE-ESSAI".to_owned()),
        }
    }

    fn nombre(assaini: &Assaini, jeton: &str) -> usize {
        assaini
            .remplacements
            .iter()
            .find(|(nom, _)| *nom == jeton)
            .map_or(0, |(_, nombre)| *nombre)
    }

    #[test]
    fn chemins_du_profil_nom_et_pc_remplaces() {
        let journal = "\
[jlvi] Dossier temporaire : C:\\Users\\user\\AppData\\Local\\Temp\n\
NGX: c:/users/USER/AppData/Local/Temp/ngx.log\n\
session de user sur POSTE-ESSAI (poste-essai.local)\n\
\"C:\\Users\\user\"\n";
        let assaini = assainir(journal, &identite());
        assert_eq!(
            assaini.texte,
            "\
[jlvi] Dossier temporaire : <PROFIL_WINDOWS>\\AppData\\Local\\Temp\n\
NGX: <PROFIL_WINDOWS>/AppData/Local/Temp/ngx.log\n\
session de <UTILISATEUR> sur <PC> (<PC>.local)\n\
\"<PROFIL_WINDOWS>\"\n"
        );
        assert_eq!(nombre(&assaini, JETON_PROFIL), 3);
        assert_eq!(nombre(&assaini, JETON_UTILISATEUR), 1);
        assert_eq!(nombre(&assaini, JETON_PC), 2);
    }

    #[test]
    fn seulement_des_mots_et_des_chemins_entiers() {
        let assaini = assainir(
            "C:\\Users\\username\\x C:\\Users\\users users user_x POSTE-ESSAI2 contre-user",
            &identite(),
        );
        // « username », « users » et « user_x » ne sont pas le nom ; « contre-user » le contient en mot entier.
        assert_eq!(
            assaini.texte,
            "C:\\Users\\username\\x C:\\Users\\users users user_x POSTE-ESSAI2 contre-<UTILISATEUR>"
        );
        assert_eq!(nombre(&assaini, JETON_PROFIL), 0);
        assert_eq!(nombre(&assaini, JETON_UTILISATEUR), 1);
        assert_eq!(nombre(&assaini, JETON_PC), 0);

        // Un dossier voisin dont le nom continue celui du profil par un tiret n'est pas le profil (mais le nom,
        // lui, est un mot entier).
        let voisin = format!("{PROFIL}-ancien\\x");
        let assaini = assainir(&voisin, &identite());
        assert_eq!(nombre(&assaini, JETON_PROFIL), 0);
        assert_eq!(assaini.texte, "C:\\Users\\<UTILISATEUR>-ancien\\x");
    }

    #[test]
    fn un_jeton_pose_n_est_jamais_relu() {
        // Le nom du PC est le mot du jeton de l'utilisateur : le jeton déjà posé reste intact.
        let identite = Identite {
            profil_windows: Some(r"C:\Users\utilisateur".to_owned()),
            utilisateur: Some("utilisateur".to_owned()),
            pc: Some("UTILISATEUR".to_owned()),
        };
        let assaini = assainir("C:\\Users\\utilisateur\\a utilisateur", &identite);
        assert_eq!(assaini.texte, "<PROFIL_WINDOWS>\\a <UTILISATEUR>");
        assert_eq!(nombre(&assaini, JETON_PC), 0);
    }

    #[test]
    fn noms_trop_courts_ou_absents_ignores() {
        let identite = Identite {
            profil_windows: None,
            utilisateur: Some("a".to_owned()),
            pc: None,
        };
        let assaini = assainir("a b c", &identite);
        assert_eq!(assaini.texte, "a b c");
        assert!(assaini.remplacements.iter().all(|(_, nombre)| *nombre == 0));
        assert_eq!(
            assaini
                .remplacements
                .iter()
                .map(|(jeton, _)| *jeton)
                .collect::<Vec<_>>(),
            [JETON_PROFIL, JETON_UTILISATEUR, JETON_PC]
        );
    }

    #[test]
    fn identite_de_la_session_lue_dans_l_environnement() {
        // Rien n'est affiché : seulement la forme de ce qui est lu.
        let identite = Identite::de_la_session();
        for valeur in [&identite.profil_windows, &identite.utilisateur, &identite.pc]
            .into_iter()
            .flatten()
        {
            assert!(!valeur.is_empty() && valeur.trim() == valeur);
        }
    }
}
