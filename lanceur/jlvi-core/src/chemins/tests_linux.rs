//! Tests des gardes de chemins sous Linux : liens symboliques suivis, casse respectée, montages réseau, dossiers des
//! autres lanceurs. Tout se passe dans un dossier temporaire neuf, jamais dans de vraies données.

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::*;

/// Dossier temporaire neuf, retiré à la fin du test.
struct Bac(PathBuf);

impl Bac {
    fn nouveau(nom: &str) -> Self {
        let base = std::env::temp_dir().join(format!("jlvi-chemins-linux-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        // Le dossier temporaire peut lui-même passer par un lien (/tmp sur certains systèmes) : on garde son chemin final.
        Self(fs::canonicalize(&base).unwrap())
    }

    fn chemin(&self, relatif: &str) -> PathBuf {
        self.0.join(relatif)
    }
}

impl Drop for Bac {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn chemin_final_suit_les_liens_symboliques() {
    let bac = Bac::nouveau("liens");
    fs::create_dir_all(bac.chemin("vrai/sous")).unwrap();
    symlink(bac.chemin("vrai"), bac.chemin("lien")).unwrap();
    let final_ = chemin_final(&bac.chemin("lien/sous")).unwrap();
    assert_eq!(final_.texte(), bac.chemin("vrai/sous").to_str().unwrap());
    assert!(final_.est_dans(&chemin_final(&bac.chemin("vrai")).unwrap()));
}

#[test]
fn rapport_respecte_la_casse_et_les_composants() {
    let a = CheminFinal::depuis_texte("/home/joueur/donnees");
    let b = CheminFinal::depuis_texte("/home/joueur/Donnees");
    let c = CheminFinal::depuis_texte("/home/joueur/donnees2");
    let d = CheminFinal::depuis_texte("/home/joueur/donnees/copie/");
    assert_eq!(a.rapport(&b), None, "la casse compte sous Linux");
    assert_eq!(c.rapport(&a), None, "donnees2 n'est pas dans donnees");
    assert_eq!(d.rapport(&a), Some(Rapport::Dedans));
    assert_eq!(a.rapport(&d), Some(Rapport::Contient));
    assert_eq!(d.texte(), "/home/joueur/donnees/copie", "barre finale retirée");
    assert_eq!(CheminFinal::depuis_texte("/").texte(), "/", "la racine garde sa barre");
    assert_eq!(a.rapport(&CheminFinal::depuis_texte("/")), Some(Rapport::Dedans));
}

#[test]
fn chemin_relatif_refuse() {
    let liste = ListeProtegee::nouvelle();
    let refus = liste.verifier_destination("essai", Path::new("donnees/relatives")).unwrap_err();
    assert_eq!(refus.cle, "refus.chemin_interdit");
    assert!(!est_chemin_local(Path::new("relatif")));
}

#[test]
fn dossier_protege_egal_dedans_et_contenant_refuses() {
    let bac = Bac::nouveau("proteges");
    fs::create_dir_all(bac.chemin("sauvegardes/titre")).unwrap();
    fs::create_dir_all(bac.chemin("copie")).unwrap();
    symlink(bac.chemin("sauvegardes"), bac.chemin("raccourci")).unwrap();
    let mut liste = ListeProtegee::nouvelle();
    liste.ajouter(GenreProtege::Sauvegardes, bac.chemin("sauvegardes"));
    for (chemin, cle) in [
        ("sauvegardes", "refus.vraies_sauvegardes"),
        ("sauvegardes/titre", "refus.dans_dossier_protege"),
        // Un lien symbolique vers les vraies sauvegardes est suivi : même refus que le vrai dossier.
        ("raccourci", "refus.vraies_sauvegardes"),
        ("raccourci/titre", "refus.dans_dossier_protege"),
    ] {
        let refus = liste.verifier_dossier("essai", &bac.chemin(chemin)).unwrap_err();
        assert_eq!(refus.cle, cle, "{chemin}");
    }
    let refus = liste.verifier_destination("essai", &bac.0).unwrap_err();
    assert_eq!(refus.cle, "refus.contient_dossier_protege");
    let final_ = liste.verifier_dossier("essai", &bac.chemin("copie")).unwrap();
    assert_eq!(final_.texte(), bac.chemin("copie").to_str().unwrap());
}

#[test]
fn dossier_absent_et_lien_casse() {
    let bac = Bac::nouveau("absent");
    let liste = ListeProtegee::nouvelle();
    let refus = liste.verifier_dossier("essai", &bac.chemin("rien")).unwrap_err();
    assert_eq!(refus.cle, "refus.dossier_absent");
    let final_ = liste.verifier_destination("essai", &bac.chemin("rien/encore")).unwrap();
    assert_eq!(final_.texte(), bac.chemin("rien/encore").to_str().unwrap());
    symlink(bac.chemin("cible-absente"), bac.chemin("casse")).unwrap();
    let refus = liste.verifier_destination("essai", &bac.chemin("casse/dedans")).unwrap_err();
    assert_eq!(refus.cle, "refus.chemin_final_illisible", "un lien sans cible n'est pas un dossier absent");
}

#[test]
fn racine_refuse_un_sous_dossier_lien() {
    let bac = Bac::nouveau("racine");
    fs::create_dir_all(bac.chemin("racine")).unwrap();
    fs::create_dir_all(bac.chemin("ailleurs")).unwrap();
    symlink(bac.chemin("ailleurs"), bac.chemin("racine/journaux")).unwrap();
    let refus = ListeProtegee::nouvelle()
        .verifier_racine("essai", &bac.chemin("racine"), &["journaux"])
        .unwrap_err();
    assert_eq!(refus.cle, "refus.lien_sous_racine");
}

#[test]
fn chemin_final_du_fichier_ouvert() {
    let bac = Bac::nouveau("fichier");
    fs::write(bac.chemin("a.txt"), b"x").unwrap();
    let fichier = fs::File::open(bac.chemin("a.txt")).unwrap();
    assert_eq!(chemin_final_du_fichier(&fichier).unwrap().texte(), bac.chemin("a.txt").to_str().unwrap());
}

#[test]
fn montages_reseau_lus_dans_mountinfo() {
    let mountinfo = "\
22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
40 22 0:40 / /mnt/partage rw - cifs //serveur/partage rw
41 22 0:41 / /mnt/nfs\\040avec\\040espace rw - nfs4 serveur:/export rw
42 40 8:2 / /mnt/partage/local rw - ext4 /dev/sdb1 rw
43 22 0:43 / /home/joueur/distant rw - fuse.sshfs joueur@serveur: rw
";
    let type_de = |chemin: &str| natif::type_du_montage(mountinfo, chemin).unwrap();
    assert_eq!(type_de("/home/joueur/jeu"), "ext4");
    assert_eq!(type_de("/mnt/partage/jeu"), "cifs");
    assert_eq!(type_de("/mnt/partage"), "cifs");
    assert_eq!(type_de("/mnt/partagex"), "ext4", "composant entier seulement");
    assert_eq!(type_de("/mnt/partage/local/jeu"), "ext4", "le montage le plus profond l'emporte");
    assert_eq!(type_de("/mnt/nfs avec espace/a"), "nfs4", "espaces décodées");
    assert_eq!(type_de("/home/joueur/distant/x"), "fuse.sshfs");
    for type_ in ["cifs", "nfs4", "fuse.sshfs", "smb3"] {
        assert!(natif::type_reseau(type_), "{type_}");
    }
    for type_ in ["ext4", "btrfs", "xfs", "tmpfs", "overlay", "9p", "fuseblk", "ntfs3"] {
        assert!(!natif::type_reseau(type_), "{type_}");
    }
}

#[test]
fn autres_lanceurs_sous_xdg() {
    let os = |texte: &str| Some(OsString::from(texte));
    let dossiers = autres_lanceurs_linux(os("/home/joueur"), None, None);
    assert_eq!(
        dossiers,
        [
            "/home/joueur/.local/share/vodka",
            "/home/joueur/.local/share/larp",
            "/home/joueur/.local/share/victory",
            "/home/joueur/.config/vodka",
        ]
        .map(PathBuf::from)
    );
    let dossiers = autres_lanceurs_linux(os("/home/joueur"), os("/donnees"), os("relatif"));
    assert_eq!(dossiers[0], PathBuf::from("/donnees/vodka"));
    assert_eq!(dossiers[3], PathBuf::from("/home/joueur/.config/vodka"), "XDG relatif ignoré");
    assert!(autres_lanceurs_linux(None, None, None).is_empty());
}

/// Sous Linux, la « jonction » des tests des autres modules est un lien symbolique vers un dossier.
pub(crate) mod jonction {
    use std::io;
    use std::path::Path;

    /// Crée `lien`, lien symbolique vers le dossier `cible` (qui doit exister).
    pub fn creer(lien: &Path, cible: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(std::fs::canonicalize(cible)?, lien)
    }
}
