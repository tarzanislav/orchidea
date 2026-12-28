//! **Posun času archívu servera** – začiatok archívu (`start` v adrese) je v čase servera, ktorý služba nemusí uviesť
//! alebo ho uvedie zle. Skutočný čas nesie zoznam segmentov (`EXT-X-PROGRAM-DATE-TIME`, RFC 8216 §4.3.2.6): keď sa
//! od žiadaného začiatku líši o viac ako štvrťhodinu, sťahovanie sa zastaví **pred prvým segmentom**, posun sa
//! opraví a zapamätá pre účet ([`uloz`]) – ďalšie relácie sa už pýtajú správne.
//!
//! Zistené 28. 12. 2026 na skutočnom účte: posun 60 min nebol známy, stiahol sa obsah o hodinu skôr.
//!
//! Súbor `cas-servera.txt`: riadok `<odtlačok účtu> <minúty>` – bez adresy, mena a hesla.

use std::path::Path;

pub const SUBOR: &str = "cas-servera.txt";
/// Najväčší posun, ktorý môže byť časovým pásmom (minúty).
const NAJVIAC_MIN: i32 = 14 * 60;

fn riadky(priecinok: &Path) -> Vec<(u64, i32)> {
    std::fs::read_to_string(priecinok.join(SUBOR))
        .unwrap_or_default()
        .lines()
        .filter_map(|r| {
            let (u, m) = r.split_once(' ')?;
            Some((u64::from_str_radix(u, 16).ok()?, m.trim().parse().ok()?))
        })
        .filter(|(_, m): &(u64, i32)| m.abs() <= NAJVIAC_MIN)
        .collect()
}

/// Zistený posun archívu účtu (minúty voči UTC).
pub fn nacitaj(priecinok: &Path, ucet: u64) -> Option<i32> {
    riadky(priecinok).into_iter().find(|r| r.0 == ucet).map(|r| r.1)
}

/// Zapamätá zistený posun účtu.
pub fn uloz(priecinok: &Path, ucet: u64, minut: i32) -> std::io::Result<()> {
    let mut v = riadky(priecinok);
    v.retain(|r| r.0 != ucet);
    v.push((ucet, minut));
    let t: String = v.iter().map(|(u, m)| format!("{u:016x} {m}\n")).collect();
    std::fs::create_dir_all(priecinok)?;
    std::fs::write(priecinok.join(SUBOR), t)
}

/// Opravený posun: doterajší a rozdiel „žiadaný začiatok − čas prvého segmentu“ v sekundách. Pásma sú po štvrť
/// hodine; `None` = rozdiel nie je pásmo.
pub fn opraveny(doterajsi_min: i32, rozdiel_s: i64) -> Option<i32> {
    let stvrtin = (rozdiel_s as f64 / 900.0).round() as i64;
    // zvyšok (zaokrúhlenie na segmenty) smie byť najviac 5 minút
    if stvrtin == 0 || (rozdiel_s - stvrtin * 900).abs() > 300 {
        return None;
    }
    let m = i64::from(doterajsi_min) + stvrtin * 15;
    i32::try_from(m).ok().filter(|m| m.abs() <= NAJVIAC_MIN)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn oprava_a_pamat() {
        assert_eq!(opraveny(0, 3593), Some(60), "obsah o hodinu skôr → pýtať sa o hodinu neskôr");
        assert_eq!(opraveny(60, -3607), Some(0));
        assert_eq!(opraveny(60, 19_800), Some(390), "pásmo +5:30");
        assert_eq!([opraveny(0, 200), opraveny(0, 1350), opraveny(0, 86_400)], [None, None, None]);
        let d = std::env::temp_dir().join(format!("orchidea-cas-servera-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(nacitaj(&d, 7), None);
        uloz(&d, 7, 60).unwrap();
        uloz(&d, 8, -120).unwrap();
        uloz(&d, 7, 120).unwrap();
        assert_eq!((nacitaj(&d, 7), nacitaj(&d, 8), nacitaj(&d, 9)), (Some(120), Some(-120), None));
        let _ = std::fs::remove_dir_all(&d);
    }
}
