//! Commandes du serveur Discord du projet : le panneau « Communauté » de la page À propos et le bouton du bas de la
//! barre latérale, visible depuis toutes les pages. Le bouton OUVRE l'invitation [`communaute::DISCORD`] dans le
//! navigateur de l'utilisateur, par le même chemin que la page des versions ([`crate::navigateur`]) : JLVI ne fait
//! aucune requête. Les deux commandes n'ont aucun paramètre : la page ne donne jamais d'adresse.
//!
//! Chaque commande a sa permission `allow-…`, générée par `build.rs` (liste `COMMANDES`) et accordée dans
//! `capabilities\principale.json` ; [`COMMANDES_COMMUNAUTE`] les énumère pour les tests.

use jlvi_core::communaute;
use jlvi_core::textes::{texte, texte_avec};
use serde::Serialize;

use crate::navigateur;

/// Commandes de ce module, dans l'ordre de `build.rs` : chacune a la permission `allow-<nom avec des tirets>`.
#[cfg(test)]
pub const COMMANDES_COMMUNAUTE: &[&str] = &["lien_discord", "ouvrir_discord"];

/// Ce que la page affiche du serveur Discord, textes compris.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VueDiscord {
    /// Titre du panneau de la page À propos.
    pub titre: String,
    /// Ce qu'on trouve sur le serveur, et ce que fait le bouton.
    pub texte: String,
    /// Libellé du bouton.
    pub bouton: String,
    /// Infobulle du bouton de la barre latérale : l'adresse ouverte.
    pub aide: String,
    /// Adresse ouverte par le bouton, affichée telle quelle.
    pub adresse: String,
}

/// Vue du serveur Discord du projet.
#[tauri::command]
pub fn lien_discord() -> VueDiscord {
    VueDiscord {
        titre: texte("communaute.titre"),
        texte: texte("communaute.texte"),
        bouton: texte("communaute.discord"),
        aide: texte_avec("communaute.aide", &[("adresse", communaute::DISCORD)]),
        adresse: communaute::DISCORD.to_owned(),
    }
}

/// Ouvre l'invitation au serveur Discord dans le navigateur par défaut. Rend le message affiché ensuite.
#[tauri::command]
pub fn ouvrir_discord() -> Result<String, String> {
    navigateur::ouvrir(communaute::DISCORD)?;
    Ok(texte_avec("communaute.ouverte", &[("adresse", communaute::DISCORD)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jlvi_core::textes::{Langue, dans_la_langue, existe};

    /// Pages qui affichent le bouton.
    const COQUILLE_TS: &str = include_str!("../../ui/src/coquille.ts");
    const A_PROPOS_TS: &str = include_str!("../../ui/src/pages/a-propos.ts");

    #[test]
    fn textes_presents() {
        for cle in [
            "communaute.titre",
            "communaute.texte",
            "communaute.discord",
            "communaute.aide",
            "communaute.ouverte",
        ] {
            assert!(existe(cle), "{cle}");
        }
    }

    /// Le libellé du bouton dans chaque langue (l'anglais est la langue par défaut du lanceur), et aucun texte
    /// manquant dans la vue.
    #[test]
    fn vue_dans_chaque_langue() {
        let anglais = dans_la_langue(Langue::Anglais, lien_discord);
        assert_eq!(anglais.bouton, "Join our Discord");
        assert_eq!(anglais.titre, "Community");
        let francais = dans_la_langue(Langue::Francais, lien_discord);
        assert_eq!(francais.bouton, "Rejoindre notre Discord");
        assert_eq!(francais.titre, "Communauté");
        for vue in [&anglais, &francais] {
            assert_eq!(vue.adresse, "https://discord.gg/W9fQn59dgT");
            assert!(vue.aide.contains("https://discord.gg/W9fQn59dgT"), "{}", vue.aide);
            for champ in [&vue.titre, &vue.texte, &vue.bouton, &vue.aide] {
                assert!(
                    !champ.contains("[texte manquant") && !champ.contains("[missing text"),
                    "{champ}"
                );
            }
        }
        assert_ne!(anglais.texte, francais.texte);
    }

    /// Ce que la commande ouvre est l'invitation exacte, acceptée par la garde de l'ouverture.
    #[test]
    fn la_commande_n_ouvre_que_l_invitation() {
        assert!(navigateur::adresse_autorisee(communaute::DISCORD));
        assert_eq!(lien_discord().adresse, communaute::DISCORD);
    }

    /// Le bouton est dans la barre latérale et dans la page À propos ; les pages appellent les deux commandes sans
    /// leur donner d'argument (ni adresse ni autre chose), et ne contiennent pas l'adresse en dur.
    #[test]
    fn bouton_dans_la_barre_laterale_et_la_page_a_propos() {
        for (fichier, source) in [("coquille.ts", COQUILLE_TS), ("pages/a-propos.ts", A_PROPOS_TS)] {
            assert!(
                source.contains("\"lien_discord\")"),
                "{fichier} ne lit pas lien_discord"
            );
            assert!(
                source.contains("\"ouvrir_discord\")"),
                "{fichier} n'appelle pas ouvrir_discord sans argument"
            );
            assert!(
                !source.contains("\"ouvrir_discord\","),
                "{fichier} donne un argument à ouvrir_discord"
            );
            assert!(!source.contains("discord.gg"), "{fichier} contient l'adresse en dur");
        }
    }
}
