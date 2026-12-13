//! Serveur Discord du projet : la page À propos et le bas de la barre latérale ont un bouton « Rejoindre notre
//! Discord » qui ouvre l'invitation dans le navigateur de l'utilisateur, comme la page des versions
//! ([`crate::versions`]).
//!
//! JLVI ne fait aucune requête : il demande seulement à Windows d'ouvrir cette adresse avec le navigateur par défaut
//! (règle S4). L'adresse est une constante de ce module : la page ne la donne jamais, aucun réglage ne la change, et
//! la garde de l'ouverture (`jlvi-ui`, module `navigateur`) n'accepte que cette adresse exacte ([`adresse_discord`]).

/// Invitation permanente au serveur Discord du projet.
pub const DISCORD: &str = "https://discord.gg/W9fQn59dgT";

/// `adresse` est exactement l'invitation [`DISCORD`], octet pour octet : ni espace, ni barre finale, ni paramètre,
/// ni autre casse (le code d'invitation distingue majuscules et minuscules).
pub fn adresse_discord(adresse: &str) -> bool {
    adresse == DISCORD
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La constante est l'invitation créée pour le projet, écrite en toutes lettres ici une seconde fois : une
    /// modification de l'une sans l'autre fait échouer ce test.
    #[test]
    fn invitation_du_projet() {
        assert_eq!(DISCORD, "https://discord.gg/W9fQn59dgT");
        assert!(adresse_discord("https://discord.gg/W9fQn59dgT"));
    }

    /// Toute autre adresse est refusée, même proche.
    #[test]
    fn toute_autre_adresse_refusee() {
        for refusee in [
            "",
            " https://discord.gg/W9fQn59dgT",
            "https://discord.gg/W9fQn59dgT ",
            "https://discord.gg/W9fQn59dgT/",
            "https://discord.gg/W9fQn59dgT?x=1",
            "https://discord.gg/W9fQn59dgT#a",
            "https://discord.gg/w9fqn59dgt",
            "https://discord.gg/W9fQn59dgU",
            "https://discord.gg/",
            "http://discord.gg/W9fQn59dgT",
            "https://discord.com/invite/W9fQn59dgT",
            "https://discord.gg.example.org/W9fQn59dgT",
            "https://example.org/W9fQn59dgT",
            "discord.gg/W9fQn59dgT",
            "file:///C:/Windows/System32/calc.exe",
            r"C:\Windows\System32\calc.exe",
            "javascript:alert(1)",
        ] {
            assert!(!adresse_discord(refusee), "{refusee}");
        }
    }
}
