//! Commande `enregistrer-paquet --profil X` : relève l'empreinte SHA-256 de tous les exe et DLL du paquet du profil,
//! sous-dossiers compris, et la garde sous la racine de JLVI (revue de sécurité, point I3 ; [`jlvi_core::binaires`]).
//!
//! `jouer` exige cet enregistrement, et refuse ensuite tout exe ou DLL modifié, ajouté ou retiré. On le refait après
//! chaque mise à jour voulue du paquet. L'exe doit être celui du profil (`sha256`, ou `sha256_debut` faute de mieux) :
//! sinon rien n'est enregistré, et le refus donne l'empreinte trouvée, à vérifier avant de la mettre dans le profil.
//! Rien n'est écrit dans le paquet.

use std::path::Path;

use jlvi_core::binaires::{self, Enregistrement};
use jlvi_core::empreintes::ErreurEmpreinte;
use jlvi_core::journal::Horodatage;
use jlvi_core::textes::texte_avec;

use crate::commandes::entier;
use crate::{
    Arret, CODE_SUCCES, DOSSIER_JOURNAUX, Sorties, Systeme, charger_config, choisir_profil, noter, verifier_ecritures,
};

/// `enregistrer-paquet --profil X`.
pub(crate) fn enregistrer_paquet(
    profil: Option<&str>,
    config: Option<&Path>,
    systeme: &Systeme<'_>,
    sorties: &mut Sorties<'_>,
) -> Result<u8, Arret> {
    let config = charger_config(config, systeme)?;
    let profil = choisir_profil(&config, profil)?;
    // Racine et sous-dossiers où le lanceur écrit (dont paquets-enregistres et journaux), vérifiés avant toute
    // écriture (revue M1).
    let jeu = profil.dossier_jeu();
    verifier_ecritures(&config, &profil, jeu.as_ref().ok().map(std::path::PathBuf::as_path))?;
    let paquet = binaires::verrouiller(&binaires::PaquetDuProfil::du_profil(&profil, &config.racine));
    let sha = match paquet.empreinte_exe(&profil) {
        Ok(empreinte) => empreinte,
        Err(ErreurEmpreinte::Differente {
            exe,
            calculee,
            attendue,
            ..
        }) => {
            return Err(Arret::refus(texte_avec(
                "refus.enregistrement_exe_different",
                &[
                    ("exe", &exe.display().to_string()),
                    ("sha_complet", &calculee.complete()),
                    ("profil", &profil.nom),
                    ("sha_attendu", &attendue.abregee()),
                ],
            )));
        }
        Err(autre) => return Err(Arret::refus(autre.message())),
    };
    if let Some(erreur) = paquet.erreur() {
        return Err(Arret::refus(erreur.message()));
    }
    let date = Horodatage::maintenant().pour_journal();
    let enregistrement = Enregistrement::du_paquet(&profil.nom, &paquet, date)
        .ok_or_else(|| Arret::erreur(texte_avec("erreur.interne", &[("detail", "enregistrer-paquet")])))?;
    let fichier = binaires::fichier_enregistrement(&config.racine, &profil.nom);
    enregistrement
        .enregistrer(&fichier)
        .map_err(|erreur| Arret::erreur(erreur.texte()))?;
    drop(paquet);

    let fichiers = entier(u64::try_from(enregistrement.binaires.len()).unwrap_or(u64::MAX));
    sorties.ligne(&texte_avec(
        "cli.paquet_enregistre",
        &[
            ("profil", &profil.nom),
            ("fichiers", &fichiers),
            ("fichier", &fichier.display().to_string()),
        ],
    ));
    let action = texte_avec(
        "journal.action.paquet_enregistre",
        &[
            ("profil", &profil.nom),
            ("fichiers", &fichiers),
            ("sha", &sha.abregee()),
        ],
    );
    noter(sorties, &config.racine.join(DOSSIER_JOURNAUX), &action);
    Ok(CODE_SUCCES)
}

#[cfg(test)]
mod tests {
    use jlvi_core::textes::existe;

    #[test]
    fn cles_utilisees_presentes() {
        for cle in [
            "refus.enregistrement_exe_different",
            "erreur.interne",
            "cli.paquet_enregistre",
            "journal.action.paquet_enregistre",
        ] {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
        for cle in jlvi_core::binaires::CLES_TEXTE {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }
}
