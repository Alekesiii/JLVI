//! Jeton `{h}` : horodatage UTC au format de la couche, `AAAA-MM-JJTHH:MM:SS.ffffffZ` (FORMAT.md, par. 3).

use std::time::{SystemTime, UNIX_EPOCH};

/// Horodatage de l'instant `depart + delai_ms`, à la microseconde.
///
/// Il repose sur les délais du scénario et non sur le temps réellement écoulé : un rejeu accéléré donne les mêmes
/// écarts entre les lignes, et donc le même bilan.
pub fn horodatage(depart: SystemTime, delai_ms: u64) -> String {
    let depart_us = depart.duration_since(UNIX_EPOCH).map_or(0, |duree| duree.as_micros());
    let instant_us = depart_us + u128::from(delai_ms) * 1000;
    let secondes = i64::try_from(instant_us / 1_000_000).unwrap_or(i64::MAX / 2);
    let microsecondes = instant_us % 1_000_000;
    let (annee, mois, jour) = date_depuis_jours(secondes.div_euclid(86_400));
    let dans_le_jour = secondes.rem_euclid(86_400);
    format!(
        "{annee:04}-{mois:02}-{jour:02}T{:02}:{:02}:{:02}.{microsecondes:06}Z",
        dans_le_jour / 3600,
        dans_le_jour % 3600 / 60,
        dans_le_jour % 60
    )
}

/// Date du calendrier grégorien à partir du nombre de jours depuis le 1er janvier 1970 (algorithme de Howard
/// Hinnant, `civil_from_days`).
fn date_depuis_jours(jours: i64) -> (i64, u32, u32) {
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let jour_de_l_ere = z.rem_euclid(146_097);
    let annee_de_l_ere =
        (jour_de_l_ere - jour_de_l_ere / 1460 + jour_de_l_ere / 36_524 - jour_de_l_ere / 146_096) / 365;
    let jour_de_l_annee = jour_de_l_ere - (365 * annee_de_l_ere + annee_de_l_ere / 4 - annee_de_l_ere / 100);
    let mois_decale = (5 * jour_de_l_annee + 2) / 153;
    let jour = jour_de_l_annee - (153 * mois_decale + 2) / 5 + 1;
    let mois = if mois_decale < 10 {
        mois_decale + 3
    } else {
        mois_decale - 9
    };
    let annee = annee_de_l_ere + ere * 400 + i64::from(mois <= 2);
    (annee, mois as u32, jour as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn depuis_unix(secondes: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secondes)
    }

    #[test]
    fn dates_connues() {
        assert_eq!(horodatage(UNIX_EPOCH, 0), "1970-01-01T00:00:00.000000Z");
        assert_eq!(horodatage(depuis_unix(951_782_400), 0), "2000-02-29T00:00:00.000000Z");
        assert_eq!(horodatage(depuis_unix(1_700_000_000), 0), "2023-11-14T22:13:20.000000Z");
        // Départ des scénarios vérifiés avec play-summary.py (FORMAT.md, par. 6).
        assert_eq!(
            horodatage(depuis_unix(1_796_983_200), 55_330),
            "2026-12-11T10:00:55.330000Z"
        );
    }

    #[test]
    fn microsecondes_et_passage_de_jour() {
        let depart = depuis_unix(1_797_033_599) + Duration::from_micros(999_999);
        assert_eq!(horodatage(depart, 0), "2026-12-11T23:59:59.999999Z");
        assert_eq!(horodatage(depart, 1), "2026-12-12T00:00:00.000999Z");
        assert_eq!(
            horodatage(depuis_unix(1_798_761_599), 1000),
            "2027-01-01T00:00:00.000000Z"
        );
    }
}
