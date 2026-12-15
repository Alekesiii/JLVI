//! Ouverture d'une page web dans le navigateur par défaut de l'utilisateur, pour les deux seuls boutons qui en ont
//! besoin : la page des versions ([`jlvi_core::versions`]) et l'invitation au serveur Discord du projet
//! ([`jlvi_core::communaute`]). JLVI ne fait aucune requête (règle S4) : il demande seulement à Windows d'ouvrir
//! l'adresse avec le verbe « open », sans élévation, sans paramètres ni dossier.
//!
//! Sous Linux, l'adresse est donnée à `xdg-open`, après la même liste blanche.
//!
//! Le lanceur n'ouvre pas d'adresse quelconque. Les commandes qui appellent [`ouvrir`] n'ont aucun paramètre : la page
//! ne donne jamais d'adresse. Et [`ouvrir`] refuse tout ce que [`adresse_autorisee`] ne connaît pas : une liste
//! blanche fermée, contrôlée juste avant l'appel à Windows.

use jlvi_core::textes::texte;
#[cfg(windows)]
use jlvi_core::textes::texte_avec;
use jlvi_core::{communaute, versions};

/// Les seules adresses que JLVI ouvre : l'invitation Discord du projet, exactement ([`communaute::adresse_discord`]),
/// et la page des versions (`<dépôt>/releases`) d'une adresse de dépôt qui passe le contrôle de
/// [`versions::page_des_versions_de`].
pub fn adresse_autorisee(adresse: &str) -> bool {
    communaute::adresse_discord(adresse)
        || versions::page_des_versions_de(adresse.strip_suffix("/releases")).as_deref() == Some(adresse)
}

/// Demande à Windows d'ouvrir `adresse` avec le navigateur par défaut, si [`adresse_autorisee`] l'accepte ; sinon,
/// rien n'est fait et le refus est rendu.
#[cfg(windows)]
pub fn ouvrir(adresse: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if !adresse_autorisee(adresse) {
        return Err(texte("navigateur.refus"));
    }
    let large = |texte: &str| -> Vec<u16> { texte.encode_utf16().chain(Some(0)).collect() };
    let verbe = large("open");
    let cible = large(adresse);
    // SAFETY: deux textes UTF-16 terminés par un zéro, vivants pendant l'appel ; aucun paramètre ni dossier.
    let resultat = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verbe.as_ptr(),
            cible.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW rend une valeur plus grande que 32 en cas de réussite.
    if resultat as usize > 32 {
        Ok(())
    } else {
        Err(texte_avec(
            "navigateur.echec",
            &[("detail", &(resultat as usize).to_string())],
        ))
    }
}

/// Sous Linux : `xdg-open <adresse>` (le navigateur par défaut du bureau), après la même liste blanche. L'adresse est un
/// seul argument, sans interpréteur ; le processus est attendu dans un fil à part pour ne pas laisser de zombie.
#[cfg(not(windows))]
pub fn ouvrir(adresse: &str) -> Result<(), String> {
    use jlvi_core::textes::texte_avec;

    if !adresse_autorisee(adresse) {
        return Err(texte("navigateur.refus"));
    }
    let mut enfant = std::process::Command::new("xdg-open")
        .arg(adresse)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|erreur| texte_avec("navigateur.echec", &[("detail", &erreur.to_string())]))?;
    std::thread::spawn(move || {
        let _ = enfant.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jlvi_core::textes::existe;

    #[test]
    fn textes_presents() {
        for cle in ["navigateur.refus", "navigateur.echec"] {
            assert!(existe(cle), "{cle}");
        }
    }

    /// La liste blanche : l'invitation Discord exacte et la page des versions d'un dépôt valide, rien d'autre.
    #[test]
    fn liste_blanche_fermee() {
        assert!(adresse_autorisee("https://discord.gg/W9fQn59dgT"));
        assert!(adresse_autorisee(communaute::DISCORD));
        assert!(adresse_autorisee("https://github.com/exemple/JLVI/releases"));
        for refusee in [
            "",
            "https://discord.gg/W9fQn59dgT/",
            "https://discord.gg/W9fQn59dgT?x=1",
            "https://discord.gg/w9fqn59dgt",
            "https://discord.gg/AutreCode",
            "http://discord.gg/W9fQn59dgT",
            "https://discord.com/invite/W9fQn59dgT",
            "https://github.com/exemple/JLVI",
            "https://github.com/exemple/JLVI/releases/tag/v1",
            "https://example.org/exemple/JLVI/releases",
            "https://example.org/",
            "file:///C:/Windows/System32/calc.exe",
            r"C:\Windows\System32\calc.exe",
            "javascript:alert(1)",
        ] {
            assert!(!adresse_autorisee(refusee), "{refusee}");
        }
    }

    /// La garde de l'ouverture refuse toute adresse hors de la liste blanche, avant tout appel à Windows : rien n'est
    /// ouvert pendant ce test.
    #[test]
    fn ouverture_refusee_hors_liste_blanche() {
        for adresse in [
            "https://github.com/exemple/JLVI",
            "https://discord.gg/W9fQn59dgT/",
            "https://discord.gg/AutreCode",
            "https://discord.com/invite/W9fQn59dgT",
            "file:///C:/Windows/System32/calc.exe",
            "https://example.org/exemple/JLVI/releases",
            r"C:\Windows\System32\calc.exe",
        ] {
            assert_eq!(ouvrir(adresse), Err(texte("navigateur.refus")), "{adresse}");
        }
    }
}
