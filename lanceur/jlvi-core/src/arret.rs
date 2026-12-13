//! Arrêt du jeu par le bouton « Arrêter le jeu… » de la fenêtre (règle S11 : jamais sans le demander).
//!
//! Déroulé, toujours le même ([`arreter`]) :
//! 1. si le jeu est déjà fermé, rien n'est fait ;
//! 2. **demande de fermeture** : le message de fermeture est envoyé aux fenêtres du jeu, comme le bouton de fermeture
//!    de sa fenêtre ;
//! 3. attente, au plus le délai donné ;
//! 4. **arrêt forcé** si le jeu est encore ouvert, puis attente de sa fin.
//!
//! L'issue ([`Issue`]) dit ce qui s'est passé, en français ([`Issue::texte`]) : la fenêtre l'affiche telle quelle.
//!
//! Ce module ne connaît pas Windows : le processus est vu à travers [`ProcessusArretable`], que l'interface met en
//! œuvre sur la poignée qu'elle a prise **au lancement** du jeu. Ainsi, seul le processus lancé par JLVI peut être
//! arrêté, jamais un autre qui aurait repris son numéro.

use std::io;
use std::time::Duration;

use crate::textes::{texte, texte_avec};

/// Attente de la fin du processus après l'arrêt forcé.
pub const ATTENTE_APRES_ARRET_FORCE: Duration = Duration::from_secs(10);

/// Ce qu'il faut savoir faire d'un processus pour l'arrêter.
pub trait ProcessusArretable {
    /// Vrai si le processus est fini.
    fn termine(&self) -> bool;
    /// Envoie la demande de fermeture à ses fenêtres ; rend le nombre de fenêtres qui l'ont reçue.
    fn demander_fermeture(&self) -> usize;
    /// Attend sa fin au plus `delai` ; vrai s'il est fini.
    fn attendre(&self, delai: Duration) -> bool;
    /// Arrêt forcé.
    fn terminer(&self) -> io::Result<()>;
}

/// Ce qui s'est passé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    /// Le jeu était déjà fermé : rien n'a été fait.
    DejaTermine,
    /// Le jeu s'est fermé après la demande de fermeture (reçue par `fenetres` fenêtres).
    FermeProprement { fenetres: usize },
    /// Le jeu était encore ouvert après `delai_s` secondes : il a été arrêté de force.
    Force { fenetres: usize, delai_s: u64 },
}

impl Issue {
    /// Vrai si le jeu a été arrêté de force.
    pub fn forcee(self) -> bool {
        matches!(self, Issue::Force { .. })
    }

    /// Ce qui s'est passé, en français : la demande de fermeture, puis la fin.
    pub fn texte(self) -> String {
        let demande = |fenetres: usize| {
            if fenetres == 0 {
                texte("partie.arret.sans_fenetre")
            } else {
                texte_avec("partie.arret.demande", &[("nombre", &fenetres.to_string())])
            }
        };
        match self {
            Issue::DejaTermine => texte("partie.arret.deja_termine"),
            Issue::FermeProprement { fenetres } => format!("{} {}", demande(fenetres), texte("partie.arret.ferme")),
            Issue::Force { fenetres, delai_s } => format!(
                "{} {}",
                demande(fenetres),
                texte_avec("partie.arret.force", &[("secondes", &delai_s.to_string())])
            ),
        }
    }
}

/// Arrête le processus : demande de fermeture, attente de `delai` au plus, puis arrêt forcé s'il le faut. Une erreur
/// n'est rendue que si l'arrêt forcé échoue, ou si le processus vit encore [`ATTENTE_APRES_ARRET_FORCE`] après lui.
pub fn arreter(processus: &dyn ProcessusArretable, delai: Duration) -> io::Result<Issue> {
    arreter_avec(processus, delai, ATTENTE_APRES_ARRET_FORCE)
}

/// [`arreter`], avec l'attente d'après l'arrêt forcé choisie (tests).
pub fn arreter_avec(processus: &dyn ProcessusArretable, delai: Duration, apres_force: Duration) -> io::Result<Issue> {
    if processus.termine() {
        return Ok(Issue::DejaTermine);
    }
    let fenetres = processus.demander_fermeture();
    if processus.attendre(delai) {
        return Ok(Issue::FermeProprement { fenetres });
    }
    if let Err(erreur) = processus.terminer() {
        // Fini entre-temps : la fermeture a donc marché, un peu après le délai.
        if processus.termine() {
            return Ok(Issue::FermeProprement { fenetres });
        }
        return Err(erreur);
    }
    if !processus.attendre(apres_force) {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            texte("partie.arret.toujours_ouvert"),
        ));
    }
    Ok(Issue::Force {
        fenetres,
        delai_s: delai.as_secs_f64().round() as u64,
    })
}

/// Clés de `fr.json` employées par ce module.
pub const CLES_TEXTE: &[&str] = &[
    "partie.arret.sans_fenetre",
    "partie.arret.demande",
    "partie.arret.deja_termine",
    "partie.arret.ferme",
    "partie.arret.force",
    "partie.arret.toujours_ouvert",
];

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::textes::existe;

    /// Faux processus : il se ferme (ou non) à la demande, et note ce qu'on lui fait.
    #[derive(Default)]
    struct Faux {
        fini: Cell<bool>,
        /// Se ferme quand il reçoit la demande de fermeture.
        obeit: bool,
        /// N'accepte pas l'arrêt forcé.
        refuse_arret: bool,
        /// Reste en vie même après l'arrêt forcé.
        immortel: bool,
        fenetres: usize,
        appels: RefCell<Vec<&'static str>>,
    }

    impl ProcessusArretable for Faux {
        fn termine(&self) -> bool {
            self.fini.get()
        }

        fn demander_fermeture(&self) -> usize {
            self.appels.borrow_mut().push("demande");
            if self.obeit {
                self.fini.set(true);
            }
            self.fenetres
        }

        fn attendre(&self, _delai: Duration) -> bool {
            self.appels.borrow_mut().push("attente");
            self.fini.get()
        }

        fn terminer(&self) -> io::Result<()> {
            self.appels.borrow_mut().push("arret");
            if self.refuse_arret {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            if !self.immortel {
                self.fini.set(true);
            }
            Ok(())
        }
    }

    const DELAI: Duration = Duration::from_secs(15);

    #[test]
    fn deja_termine_rien_n_est_fait() {
        let faux = Faux::default();
        faux.fini.set(true);
        assert_eq!(arreter(&faux, DELAI).unwrap(), Issue::DejaTermine);
        assert!(faux.appels.borrow().is_empty());
        assert_eq!(Issue::DejaTermine.texte(), texte("partie.arret.deja_termine"));
    }

    #[test]
    fn la_demande_de_fermeture_suffit() {
        let faux = Faux {
            obeit: true,
            fenetres: 2,
            ..Faux::default()
        };
        let issue = arreter(&faux, DELAI).unwrap();
        assert_eq!(issue, Issue::FermeProprement { fenetres: 2 });
        assert!(!issue.forcee());
        assert_eq!(*faux.appels.borrow(), ["demande", "attente"]);
        let texte = issue.texte();
        assert!(texte.contains('2'), "{texte}");
        assert!(texte.ends_with(&crate::textes::texte("partie.arret.ferme")), "{texte}");
    }

    #[test]
    fn arret_force_apres_le_delai_et_le_dit() {
        let faux = Faux {
            fenetres: 1,
            ..Faux::default()
        };
        let issue = arreter(&faux, DELAI).unwrap();
        assert_eq!(
            issue,
            Issue::Force {
                fenetres: 1,
                delai_s: 15
            }
        );
        assert!(issue.forcee());
        assert_eq!(*faux.appels.borrow(), ["demande", "attente", "arret", "attente"]);
        let texte = issue.texte();
        assert!(texte.contains("15\u{a0}s"), "{texte}");
        assert!(texte.contains("de force"), "{texte}");
    }

    #[test]
    fn sans_fenetre_la_demande_est_dite_impossible() {
        let faux = Faux::default();
        let issue = arreter(&faux, DELAI).unwrap();
        assert_eq!(
            issue,
            Issue::Force {
                fenetres: 0,
                delai_s: 15
            }
        );
        assert!(issue.texte().starts_with(&texte("partie.arret.sans_fenetre")));
    }

    #[test]
    fn echec_de_l_arret_force() {
        let faux = Faux {
            refuse_arret: true,
            ..Faux::default()
        };
        assert_eq!(
            arreter(&faux, DELAI).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        let immortel = Faux {
            immortel: true,
            ..Faux::default()
        };
        let erreur = arreter_avec(&immortel, DELAI, Duration::ZERO).unwrap_err();
        assert_eq!(erreur.kind(), io::ErrorKind::TimedOut);
        assert_eq!(erreur.to_string(), texte("partie.arret.toujours_ouvert"));
    }

    #[test]
    fn cles_presentes() {
        for cle in CLES_TEXTE {
            assert!(existe(cle), "clé absente de fr.json : {cle}");
        }
    }
}
