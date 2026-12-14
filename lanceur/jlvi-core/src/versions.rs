//! Page des versions publiées de JLVI, ouverte dans le navigateur de l'utilisateur.
//!
//! Ce module ne fait aucune requête. Depuis le lanceur 0.3.0, la recherche des mises à jour existe aussi dans la
//! fenêtre (`jlvi-ui\src\mises_a_jour.rs`, seule exception à la règle S4, vers le seul dépôt GitHub public du
//! projet) ; ce bouton reste, pour qui préfère passer par la page des versions.
//!
//! Une version publiée connaît l'adresse de son dépôt public, donnée à la compilation par
//! `outils\construire-version.ps1 -DepotPublic` dans la variable `JLVI_DEPOT_PUBLIC` ; le bouton de la page À propos ouvre alors la page des versions de ce dépôt dans le
//! navigateur de l'utilisateur, et c'est tout : aucune requête n'est faite par JLVI. Une construction de
//! développement, sans cette variable, n'a pas de bouton.
//!
//! L'adresse est contrôlée ici, au plus strict : `https://github.com/<compte>/<dépôt>`, sans rien d'autre. Une
//! adresse qui ne convient pas est ignorée, comme si elle manquait.

/// Adresse du dépôt public, donnée à la compilation d'une version publiée.
pub const DEPOT_PUBLIC: Option<&str> = option_env!("JLVI_DEPOT_PUBLIC");

/// Début obligatoire de l'adresse du dépôt.
const DEBUT: &str = "https://github.com/";

/// Page des versions du dépôt public de cette construction, si elle en a un.
pub fn page_des_versions() -> Option<String> {
    page_des_versions_de(DEPOT_PUBLIC)
}

/// Page des versions (`<dépôt>/releases`) d'une adresse de dépôt, si elle convient ([`depot_valide`]).
pub fn page_des_versions_de(depot: Option<&str>) -> Option<String> {
    let depot = depot?.trim().trim_end_matches('/');
    depot_valide(depot).then(|| format!("{depot}/releases"))
}

/// `https://github.com/<compte>/<dépôt>` : compte de 1 à 39 caractères (lettres, chiffres, tirets, sans tiret au
/// début ni à la fin), dépôt de 1 à 100 caractères (lettres, chiffres, `.`, `-`, `_`, ni `.` ni `..` seuls).
pub fn depot_valide(depot: &str) -> bool {
    let Some(reste) = depot.strip_prefix(DEBUT) else {
        return false;
    };
    let mut morceaux = reste.split('/');
    let (Some(compte), Some(nom), None) = (morceaux.next(), morceaux.next(), morceaux.next()) else {
        return false;
    };
    let compte_valide = (1..=39).contains(&compte.len())
        && compte.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !compte.starts_with('-')
        && !compte.ends_with('-');
    let nom_valide = (1..=100).contains(&nom.len())
        && nom
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        && nom != "."
        && nom != "..";
    compte_valide && nom_valide
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_du_depot_controlee() {
        assert_eq!(
            page_des_versions_de(Some("https://github.com/exemple/JLVI")),
            Some("https://github.com/exemple/JLVI/releases".to_owned())
        );
        assert_eq!(
            page_des_versions_de(Some(" https://github.com/un-compte/jlvi.launcher_2/ ")),
            Some("https://github.com/un-compte/jlvi.launcher_2/releases".to_owned())
        );
        for refusee in [
            "",
            "http://github.com/exemple/JLVI",
            "https://github.com.example.org/exemple/JLVI",
            "https://example.org/exemple/JLVI",
            "https://github.com/exemple",
            "https://github.com/exemple/JLVI/releases",
            "https://github.com/exemple/JLVI?x=1",
            "https://github.com/exemple/JLVI#a",
            "https://github.com/-exemple/JLVI",
            "https://github.com/exemple/..",
            "https://github.com/ex emple/JLVI",
            "https://github.com/exemple/JLVI\"&calc",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
        ] {
            assert_eq!(page_des_versions_de(Some(refusee)), None, "{refusee}");
        }
        assert_eq!(page_des_versions_de(None), None);
        let long = format!("https://github.com/{}/JLVI", "a".repeat(40));
        assert_eq!(page_des_versions_de(Some(&long)), None);
    }

    #[test]
    fn construction_de_developpement_sans_adresse_ou_adresse_valide() {
        // Sans JLVI_DEPOT_PUBLIC à la compilation, aucune page ; avec, une adresse qui passe le contrôle.
        match DEPOT_PUBLIC {
            None => assert_eq!(page_des_versions(), None),
            Some(depot) => assert_eq!(page_des_versions(), page_des_versions_de(Some(depot))),
        }
    }
}
