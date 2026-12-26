//! **Hlavičky HTTP pre sťahovanie** (H467) podľa RFC 9110: `Content-Range` (§14.4) a `Retry-After` (§10.2.3)
//! s dátumom IMF-fixdate (§5.6.7). Vlastný rozbor, bez siete.

use orchidea_pomocky::datum::dni_z_datumu;

/// Hodnota `Content-Range`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RozsahObsahu {
    /// `bytes od-po/celkom` (celkom `*` = neznáme), `po` vrátane
    Usek { od: u64, po: u64, celkom: Option<u64> },
    /// `bytes */celkom` – odpoveď 416 (rozsah sa nedá splniť)
    Nesplnitelny { celkom: u64 },
}

/// Rozbor `Content-Range` (RFC 9110 §14.4); iná jednotka ako `bytes` alebo zlý tvar → `None`.
pub fn rozsah_obsahu(h: &str) -> Option<RozsahObsahu> {
    let h = h.trim();
    let (jednotka, zvysok) = h.split_once(' ')?;
    if !jednotka.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (usek, celkom) = zvysok.trim().split_once('/')?;
    let cislo = |s: &str| -> Option<u64> {
        let s = s.trim();
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
    };
    if usek.trim() == "*" {
        return Some(RozsahObsahu::Nesplnitelny { celkom: cislo(celkom)? });
    }
    let (od, po) = usek.split_once('-')?;
    let (od, po) = (cislo(od)?, cislo(po)?);
    let celkom = if celkom.trim() == "*" { None } else { Some(cislo(celkom)?) };
    if po < od || celkom.is_some_and(|c| po >= c) {
        return None;
    }
    Some(RozsahObsahu::Usek { od, po, celkom })
}

/// `Retry-After` (RFC 9110 §10.2.3): počet sekúnd alebo dátum HTTP; vráti čakanie v ms (dátum v minulosti → 0).
/// Dátum sa číta v odporúčanom tvare IMF-fixdate; zastarané tvary (§5.6.7, RFC 850 a asctime) → `None`
/// a volajúci použije vlastné čakanie.
pub fn opakovat_po_ms(h: &str, teraz_unix_s: i64) -> Option<u64> {
    let h = h.trim();
    if !h.is_empty() && h.bytes().all(|b| b.is_ascii_digit()) {
        // veľmi veľké číslo sa nasýti (volajúci čakanie aj tak ohraničí)
        return Some(h.parse::<u64>().unwrap_or(u64::MAX / 1000).saturating_mul(1000));
    }
    let t = imf_fixdate(h)?;
    Some(u64::try_from(t - teraz_unix_s).unwrap_or(0).saturating_mul(1000))
}

/// IMF-fixdate `Sun, 06 Nov 1994 08:49:37 GMT` → sekundy od 1970.
pub fn imf_fixdate(h: &str) -> Option<i64> {
    const DNI: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MESIACE: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (den_tyzdna, zvysok) = h.split_once(", ")?;
    if !DNI.contains(&den_tyzdna) {
        return None;
    }
    let casti: Vec<&str> = zvysok.split(' ').collect();
    let [den, mesiac, rok, cas, "GMT"] = casti.as_slice() else { return None };
    let cislo = |s: &str, n: usize| -> Option<i64> {
        (s.len() == n && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
    };
    let den = cislo(den, 2)?;
    let mesiac = MESIACE.iter().position(|m| m == mesiac)? as u32 + 1;
    let rok = cislo(rok, 4)?;
    let hms: Vec<&str> = cas.split(':').collect();
    let [h, m, s] = hms.as_slice() else { return None };
    let (h, m, s) = (cislo(h, 2)?, cislo(m, 2)?, cislo(s, 2)?);
    if !(1..=31).contains(&den) || h > 23 || m > 59 || s > 60 {
        return None;
    }
    Some(dni_z_datumu(rok, mesiac, den as u32) * 86_400 + h * 3600 + m * 60 + s)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn content_range() {
        assert_eq!(
            rozsah_obsahu("bytes 42-1233/1234"),
            Some(RozsahObsahu::Usek { od: 42, po: 1233, celkom: Some(1234) })
        );
        assert_eq!(rozsah_obsahu("bytes 0-9/*"), Some(RozsahObsahu::Usek { od: 0, po: 9, celkom: None }));
        assert_eq!(rozsah_obsahu("bytes */1234"), Some(RozsahObsahu::Nesplnitelny { celkom: 1234 }));
        assert_eq!(rozsah_obsahu("bytes 9-1/20"), None);
        assert_eq!(rozsah_obsahu("bytes 0-20/20"), None);
        assert_eq!(rozsah_obsahu("items 0-1/2"), None);
        assert_eq!(rozsah_obsahu("bytes -5/20"), None);
    }

    #[test]
    fn retry_after() {
        assert_eq!(opakovat_po_ms("120", 0), Some(120_000));
        // príklad RFC 9110: Fri, 31 Dec 1999 23:59:59 GMT
        let t = imf_fixdate("Fri, 31 Dec 1999 23:59:59 GMT").unwrap();
        assert_eq!(t, 946_684_799);
        assert_eq!(opakovat_po_ms("Fri, 31 Dec 1999 23:59:59 GMT", t - 5), Some(5000));
        assert_eq!(opakovat_po_ms("Fri, 31 Dec 1999 23:59:59 GMT", t + 5), Some(0));
        assert_eq!(opakovat_po_ms("Friday, 31-Dec-99 23:59:59 GMT", 0), None);
        assert_eq!(opakovat_po_ms("-1", 0), None);
        assert_eq!(opakovat_po_ms("", 0), None);
    }
}
