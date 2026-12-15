//! Transport HTTPS des mises à jour : WinHTTP de Windows (`winhttp.dll`, System32), par la crate `windows-sys` déjà
//! présente. Aucune crate réseau, et la compilation reste hors ligne.
//!
//! Une requête = une session : HTTPS seulement (port 443, `WINHTTP_FLAG_SECURE`), TLS 1.2 ou 1.3, certificat vérifié
//! par Windows (aucune option ne relâche cette vérification), mandataire du système, redirections automatiques,
//! témoins et authentification coupés. Une redirection est rendue à l'appelant ([`super::obtenir`]), qui contrôle la
//! nouvelle adresse avant de la demander. Seul le verbe GET est employé, sans corps ; les en-têtes envoyés sont
//! l'agent `JLVI-lanceur/<version>` et ceux que l'API de GitHub demande. Rien d'autre n'est envoyé.
//!
//! Sous Linux, la même requête passe par `curl` (module `natif` de Linux, plus bas) : aucune crate réseau non plus,
//! mêmes adresses contrôlées par [`super::adresse_autorisee`] avant chaque requête, mêmes limites.

use std::io::Write;

use jlvi_core::textes::{texte, texte_avec};

use super::{Adresse, Reponse, Transport};

/// Transport réel par WinHTTP.
pub struct WinHttp;

#[cfg(windows)]
mod natif {
    use std::ffi::c_void;
    use std::io::Write;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Networking::WinHttp::{
        INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_AUTHENTICATION,
        WINHTTP_DISABLE_COOKIES, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
        WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_CONTENT_LENGTH,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle,
        WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };

    use super::super::{Adresse, Reponse};
    use super::Echec;

    /// Délais : résolution 15 s, connexion 15 s, envoi 30 s, réception 60 s (par bloc).
    const DELAIS_MS: [i32; 4] = [15_000, 15_000, 30_000, 60_000];
    /// `ERROR_WINHTTP_SECURE_FAILURE` : certificat refusé.
    const ECHEC_SECURITE: u32 = 12175;

    /// Poignée WinHTTP fermée à sa destruction.
    struct Poignee(*mut c_void);

    impl Drop for Poignee {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: poignée rendue par WinHttpOpen, WinHttpConnect ou WinHttpOpenRequest, fermée une seule fois.
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }

    fn large(texte: &str) -> Vec<u16> {
        texte.encode_utf16().chain(Some(0)).collect()
    }

    /// Erreur Windows de la dernière fonction WinHTTP, avec le nom de l'étape.
    fn echec(etape: &str) -> Echec {
        // SAFETY: fonction sans argument, lue juste après l'échec.
        let code = unsafe { GetLastError() };
        Echec::Windows {
            etape: etape.to_owned(),
            code,
            certificat: code == ECHEC_SECURITE,
        }
    }

    fn option_u32(poignee: &Poignee, option: u32, valeur: u32) -> Result<(), Echec> {
        // SAFETY: poignée valide ; le tampon est un u32 local dont la taille exacte est donnée.
        let ok = unsafe {
            WinHttpSetOption(
                poignee.0,
                option,
                (&raw const valeur).cast::<c_void>(),
                size_of::<u32>() as u32,
            )
        };
        if ok == 0 {
            Err(echec("WinHttpSetOption"))
        } else {
            Ok(())
        }
    }

    fn entete_nombre(requete: &Poignee, info: u32) -> Option<u32> {
        let mut valeur: u32 = 0;
        let mut taille = size_of::<u32>() as u32;
        // SAFETY: poignée de requête valide après WinHttpReceiveResponse ; tampon u32 local et sa taille.
        let ok = unsafe {
            WinHttpQueryHeaders(
                requete.0,
                info | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut valeur).cast::<c_void>(),
                &mut taille,
                null_mut(),
            )
        };
        (ok != 0).then_some(valeur)
    }

    fn entete_texte(requete: &Poignee, info: u32) -> Option<String> {
        let mut tampon = vec![0u16; 4096];
        let mut taille = (tampon.len() * 2) as u32;
        // SAFETY: poignée de requête valide ; tampon UTF-16 local de `taille` octets ; WinHTTP écrit au plus `taille`
        // octets et rend dans `taille` la longueur écrite, sans le zéro final.
        let ok = unsafe {
            WinHttpQueryHeaders(
                requete.0,
                info,
                null(),
                tampon.as_mut_ptr().cast::<c_void>(),
                &mut taille,
                null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        tampon.truncate((taille / 2) as usize);
        String::from_utf16(&tampon).ok()
    }

    /// Une requête GET : corps écrit dans `sortie` (au plus `limite` octets), ou redirection.
    pub fn obtenir(
        adresse: &Adresse,
        limite: u64,
        sortie: &mut dyn Write,
        suivi: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Reponse, Echec> {
        let agent = large(&format!("JLVI-lanceur/{}", jlvi_core::VERSION));
        // SAFETY: agent UTF-16 terminé par un zéro ; mandataire automatique du système (pas de nom ni de liste).
        let session =
            Poignee(unsafe { WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0) });
        if session.0.is_null() {
            return Err(echec("WinHttpOpen"));
        }
        // SAFETY: poignée de session valide ; délais en millisecondes.
        if unsafe { WinHttpSetTimeouts(session.0, DELAIS_MS[0], DELAIS_MS[1], DELAIS_MS[2], DELAIS_MS[3]) } == 0 {
            return Err(echec("WinHttpSetTimeouts"));
        }
        option_u32(
            &session,
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
        )
        .or_else(|_| {
            option_u32(
                &session,
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
            )
        })?;
        option_u32(
            &session,
            WINHTTP_OPTION_REDIRECT_POLICY,
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
        )?;
        let hote = large(adresse.hote());
        // SAFETY: session valide, hôte UTF-16 terminé par un zéro, port HTTPS, champ réservé à zéro.
        let connexion = Poignee(unsafe { WinHttpConnect(session.0, hote.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0) });
        if connexion.0.is_null() {
            return Err(echec("WinHttpConnect"));
        }
        let verbe = large("GET");
        let chemin = large(adresse.chemin());
        // SAFETY: connexion valide ; verbe et chemin UTF-16 terminés par un zéro ; version, référent et types acceptés
        // par défaut (pointeurs nuls) ; HTTPS exigé.
        let requete = Poignee(unsafe {
            WinHttpOpenRequest(
                connexion.0,
                verbe.as_ptr(),
                chemin.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            )
        });
        if requete.0.is_null() {
            return Err(echec("WinHttpOpenRequest"));
        }
        option_u32(
            &requete,
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION,
        )?;
        let entetes = large(
            "Accept: application/vnd.github+json, application/octet-stream\r\nX-GitHub-Api-Version: 2022-11-28\r\n",
        );
        // SAFETY: requête valide ; en-têtes UTF-16 terminés par un zéro (longueur u32::MAX : WinHTTP la calcule) ;
        // aucun corps.
        if unsafe { WinHttpSendRequest(requete.0, entetes.as_ptr(), u32::MAX, null(), 0, 0, 0) } == 0 {
            return Err(echec("WinHttpSendRequest"));
        }
        // SAFETY: requête valide, envoyée ; champ réservé nul.
        if unsafe { WinHttpReceiveResponse(requete.0, null_mut()) } == 0 {
            return Err(echec("WinHttpReceiveResponse"));
        }
        let statut = entete_nombre(&requete, WINHTTP_QUERY_STATUS_CODE).ok_or_else(|| echec("WinHttpQueryHeaders"))?;
        if matches!(statut, 301 | 302 | 303 | 307 | 308) {
            let suivante = entete_texte(&requete, WINHTTP_QUERY_LOCATION).ok_or_else(|| echec("Location"))?;
            return Ok(Reponse::Redirection(suivante));
        }
        if statut != 200 {
            return Err(Echec::Statut(statut));
        }
        let annonce = entete_nombre(&requete, WINHTTP_QUERY_CONTENT_LENGTH).map(u64::from);
        if annonce.is_some_and(|taille| taille > limite) {
            return Err(Echec::TropGrand);
        }
        let mut recu: u64 = 0;
        let mut tampon = vec![0u8; 64 * 1024];
        loop {
            let mut disponible: u32 = 0;
            // SAFETY: requête valide ; `disponible` est une variable locale.
            if unsafe { WinHttpQueryDataAvailable(requete.0, &mut disponible) } == 0 {
                return Err(echec("WinHttpQueryDataAvailable"));
            }
            if disponible == 0 {
                break;
            }
            let a_lire = (disponible as usize).min(tampon.len());
            let mut lu: u32 = 0;
            // SAFETY: requête valide ; tampon local d'au moins `a_lire` octets ; `lu` est une variable locale.
            if unsafe { WinHttpReadData(requete.0, tampon.as_mut_ptr().cast::<c_void>(), a_lire as u32, &mut lu) } == 0
            {
                return Err(echec("WinHttpReadData"));
            }
            if lu == 0 {
                break;
            }
            recu += u64::from(lu);
            if recu > limite {
                return Err(Echec::TropGrand);
            }
            sortie
                .write_all(&tampon[..lu as usize])
                .map_err(|erreur| Echec::Ecriture(erreur.to_string()))?;
            if !suivi(recu, annonce) {
                return Err(Echec::Annule);
            }
        }
        Ok(Reponse::Corps { taille: recu })
    }
}

/// Sous Linux : la même requête par `curl` (la pile HTTPS du système, comme WinHTTP sous Windows), lancé par son nom
/// avec des arguments fixes. `-q` en premier : aucun fichier `.curlrc` n'est lu. HTTPS seulement (`--proto =https`),
/// TLS 1.2 au moins, certificats vérifiés par curl (aucune option ne relâche la vérification), aucune redirection
/// suivie (la redirection est rendue à l'appelant, qui contrôle la nouvelle adresse), aucun témoin enregistré, aucune
/// authentification, mandataire du système (`https_proxy`). Mêmes en-têtes que sous Windows. Les en-têtes de la
/// réponse (`--dump-header -`) précèdent le corps sur la sortie standard ; le corps n'est écrit dans `sortie` que pour
/// un statut 200.
#[cfg(not(windows))]
mod natif {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::{Child, Command, Stdio};

    use super::super::{Adresse, Reponse};
    use super::Echec;

    /// Codes de sortie de curl d'un échec TLS ou de certificat (35, 51, 53, 54, 58, 59, 60, 64, 66, 77, 80, 82, 83,
    /// 90, 91).
    const ECHECS_CERTIFICAT: [i32; 15] = [35, 51, 53, 54, 58, 59, 60, 64, 66, 77, 80, 82, 83, 90, 91];

    /// Arguments de curl pour `adresse` (adresse déjà contrôlée par l'appelant).
    pub fn arguments(adresse: &Adresse) -> Vec<String> {
        [
            "-q",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--max-redirs",
            "0",
            "--connect-timeout",
            "15",
            "--speed-time",
            "60",
            "--speed-limit",
            "1",
            "--suppress-connect-headers",
            "--header",
            "Accept: application/vnd.github+json, application/octet-stream",
            "--header",
            "X-GitHub-Api-Version: 2022-11-28",
            "--dump-header",
            "-",
            "--output",
            "-",
        ]
        .iter()
        .map(|a| (*a).to_owned())
        .chain([
            "--user-agent".to_owned(),
            format!("JLVI-lanceur/{}", jlvi_core::VERSION),
            "--url".to_owned(),
            adresse.texte(),
        ])
        .collect()
    }

    fn arreter(enfant: &mut Child) {
        let _ = enfant.kill();
        let _ = enfant.wait();
    }

    /// Erreur de curl d'après son code de sortie.
    fn echec_de_curl(enfant: &mut Child, etape: &str) -> Echec {
        let code = enfant.wait().ok().and_then(|statut| statut.code()).unwrap_or(-1);
        Echec::Windows {
            etape: format!("curl, {etape}"),
            code: code as u32,
            certificat: ECHECS_CERTIFICAT.contains(&code),
        }
    }

    /// Lit un bloc d'en-têtes : (statut, longueur annoncée, `Location`).
    pub fn lire_entetes(lecteur: &mut impl BufRead) -> Option<(u32, Option<u64>, Option<String>)> {
        let mut ligne = String::new();
        lecteur.read_line(&mut ligne).ok()?;
        let statut: u32 = ligne.split_whitespace().nth(1)?.parse().ok()?;
        if !ligne.starts_with("HTTP/") {
            return None;
        }
        let (mut longueur, mut lieu) = (None, None);
        loop {
            ligne.clear();
            if lecteur.read_line(&mut ligne).ok()? == 0 {
                return None;
            }
            let entete = ligne.trim_end_matches(['\r', '\n']);
            if entete.is_empty() {
                break;
            }
            if let Some((nom, valeur)) = entete.split_once(':') {
                let valeur = valeur.trim();
                if nom.eq_ignore_ascii_case("content-length") {
                    longueur = valeur.parse().ok();
                } else if nom.eq_ignore_ascii_case("location") {
                    lieu = Some(valeur.to_owned());
                }
            }
        }
        Some((statut, longueur, lieu))
    }

    /// Une requête GET : corps écrit dans `sortie` (au plus `limite` octets), ou redirection.
    pub fn obtenir(
        adresse: &Adresse,
        limite: u64,
        sortie: &mut dyn Write,
        suivi: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Reponse, Echec> {
        let mut enfant = Command::new("curl")
            .args(arguments(adresse))
            .env_remove("CURL_HOME")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|erreur| Echec::Ecriture(format!("curl : {erreur}")))?;
        let Some(flux) = enfant.stdout.take() else {
            arreter(&mut enfant);
            return Err(Echec::Ecriture("curl".to_owned()));
        };
        let mut lecteur = BufReader::with_capacity(64 * 1024, flux);
        let Some((statut, annonce, lieu)) = lire_entetes(&mut lecteur) else {
            return Err(echec_de_curl(&mut enfant, "en-têtes"));
        };
        if matches!(statut, 301 | 302 | 303 | 307 | 308) {
            arreter(&mut enfant);
            return lieu.map(Reponse::Redirection).ok_or(Echec::Windows {
                etape: "Location".to_owned(),
                code: statut,
                certificat: false,
            });
        }
        if statut != 200 {
            arreter(&mut enfant);
            return Err(Echec::Statut(statut));
        }
        if annonce.is_some_and(|taille| taille > limite) {
            arreter(&mut enfant);
            return Err(Echec::TropGrand);
        }
        let mut recu: u64 = 0;
        let mut tampon = vec![0u8; 64 * 1024];
        loop {
            let lu = match lecteur.read(&mut tampon) {
                Ok(0) => break,
                Ok(lu) => lu,
                Err(erreur) => {
                    arreter(&mut enfant);
                    return Err(Echec::Ecriture(erreur.to_string()));
                }
            };
            recu += lu as u64;
            if recu > limite {
                arreter(&mut enfant);
                return Err(Echec::TropGrand);
            }
            if let Err(erreur) = sortie.write_all(&tampon[..lu]) {
                arreter(&mut enfant);
                return Err(Echec::Ecriture(erreur.to_string()));
            }
            if !suivi(recu, annonce) {
                arreter(&mut enfant);
                return Err(Echec::Annule);
            }
        }
        match enfant.wait() {
            Ok(fin) if fin.success() => Ok(Reponse::Corps { taille: recu }),
            _ => Err(echec_de_curl(&mut enfant, "corps")),
        }
    }
}

/// Ce qui arrête une requête.
#[derive(Debug)]
enum Echec {
    /// Une fonction WinHTTP a échoué : étape, code Windows, et vrai pour un certificat refusé.
    Windows { etape: String, code: u32, certificat: bool },
    /// Statut HTTP autre que 200 ou une redirection.
    Statut(u32),
    /// Réponse plus grande que la limite.
    TropGrand,
    /// Annulé par l'utilisateur.
    Annule,
    /// Écriture du corps impossible.
    Ecriture(String),
}

impl Echec {
    fn message(self, adresse: &Adresse, limite: u64) -> String {
        match self {
            Self::Windows {
                etape,
                code,
                certificat,
            } => {
                let cle = if certificat {
                    "maj.erreur.certificat"
                } else {
                    "maj.erreur.reseau"
                };
                texte_avec(
                    cle,
                    &[("detail", &format!("{etape}, {code}")), ("code", &code.to_string())],
                )
            }
            Self::Statut(code) => texte_avec(
                "maj.erreur.statut",
                &[("code", &code.to_string()), ("adresse", &adresse.texte())],
            ),
            Self::TropGrand => texte_avec(
                "maj.erreur.trop_grand",
                &[("limite_mo", &(limite / (1024 * 1024)).max(1).to_string())],
            ),
            Self::Annule => texte("maj.telechargement.annule"),
            Self::Ecriture(detail) => texte_avec("maj.erreur.reseau", &[("detail", &detail)]),
        }
    }
}

impl Transport for WinHttp {
    fn obtenir(
        &mut self,
        adresse: &Adresse,
        limite: u64,
        sortie: &mut dyn Write,
        suivi: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Reponse, String> {
        natif::obtenir(adresse, limite, sortie, suivi).map_err(|echec| echec.message(adresse, limite))
    }
}

#[cfg(all(test, not(windows)))]
mod tests_linux {
    use std::io::Cursor;

    use super::super::Adresse;
    use super::natif;

    #[test]
    fn arguments_fixes_et_adresse_en_dernier() {
        let adresse = Adresse::lire(super::super::ADRESSE_API).unwrap();
        let arguments = natif::arguments(&adresse);
        assert_eq!(arguments[0], "-q", "aucun .curlrc lu");
        for attendu in ["=https", "--tlsv1.2", "--suppress-connect-headers"] {
            assert!(arguments.iter().any(|a| a == attendu), "{attendu}");
        }
        for interdit in ["-k", "--insecure", "-L", "--location", "--cookie-jar", "-u", "--user", "--data"] {
            assert!(!arguments.iter().any(|a| a == interdit), "{interdit}");
        }
        assert_eq!(arguments[arguments.len() - 2..], ["--url".to_owned(), super::super::ADRESSE_API.to_owned()]);
    }

    #[test]
    fn entetes_lus() {
        let mut texte = Cursor::new(b"HTTP/2 302 \r\nlocation: https://exemple/a\r\ncontent-length: 0\r\n\r\ncorps".to_vec());
        assert_eq!(
            natif::lire_entetes(&mut texte),
            Some((302, Some(0), Some("https://exemple/a".to_owned())))
        );
        let mut texte = Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n".to_vec());
        assert_eq!(natif::lire_entetes(&mut texte), Some((200, Some(12), None)));
        assert_eq!(natif::lire_entetes(&mut Cursor::new(b"".to_vec())), None);
        assert_eq!(natif::lire_entetes(&mut Cursor::new(b"HTTP/1.1 200 OK\r\n".to_vec())), None, "bloc sans fin");
    }
}
