//! **Titulky zo stopy kontajnera (H193)** – pakety textovej stopy (Matroska, WebM, MP4) → udalosti [`Titulok`]
//! spoločného modelu. Spoločné pre prehrávač filmov KLÍČa (S3 priamo zo súboru) a LÝRU (`sid` stopy kontajnera).
//!
//! | kontajner | kodek | obsah paketu | podklad |
//! |---|---|---|---|
//! | Matroska / WebM | `S_TEXT/UTF8` | text SubRip so značkami `<i>`, `<b>`, `<font>` | Matroska Codec Specifications – Subtitle Codec Mappings |
//! | Matroska / WebM | `S_TEXT/ASS`, `S_TEXT/SSA` | `ReadOrder, Layer, Style, Name, MarginL, MarginR, MarginV, Effect, Text`, hlavička v `CodecPrivate` | tamže, SSA/ASS |
//! | Matroska / WebM | `S_TEXT/WEBVTT`, `D_WEBVTT/SUBTITLES` | text značky WebVTT | tamže, WebVTT; W3C WebVTT §4 |
//! | MP4 | `tx3g` (mov_text) | 16-b dĺžka + text UTF-8 (UTF-16 s BOM), za ním rámčeky štýlu | ISO/IEC 14496-17 / 3GPP TS 26.245 §5.17 |
//! | MP4 | `wvtt` | rámčeky `vttc` → `payl` (text), `vtte` = prázdne | ISO/IEC 14496-30 §7 |
//!
//! Čas udalosti = čas paketu, koniec = čas + trvanie z kontajnera (Matroska `BlockDuration`, MP4 trvanie vzorky);
//! bez trvania [`PREDVOLENE_TRVANIE_NS`]. Obrazové titulky (PGS) sem nepatria (`orchidea_formaty::pgs`).

use super::Titulok;
use super::ass::HlavickaAss;

/// Trvanie textovej udalosti, keď ho kontajner neudáva.
pub const PREDVOLENE_TRVANIE_NS: i64 = 4_000_000_000;

/// Text paketu textovej stopy: MP4 `tx3g` (2 B dĺžka + text, ISO/IEC 14496-17), `wvtt` (rámčeky `vttc` → `payl`,
/// ISO/IEC 14496-30), inak UTF-8 priamo (Matroska `S_TEXT/UTF8`, `S_TEXT/WEBVTT`).
pub fn text_paketu(d: &[u8]) -> String {
    // wvtt: rámčeky ISO BMFF (veľkosť, typ)
    if d.len() >= 8 && (&d[4..8] == b"vttc" || &d[4..8] == b"vtte") {
        let mut text = String::new();
        let mut i = 0;
        while i + 8 <= d.len() {
            let n = u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as usize;
            if n < 8 || i + n > d.len() {
                break;
            }
            if &d[i + 4..i + 8] == b"vttc" {
                // vnorené rámčeky vttc
                let mut j = i + 8;
                while j + 8 <= i + n {
                    let m = u32::from_be_bytes([d[j], d[j + 1], d[j + 2], d[j + 3]]) as usize;
                    if m < 8 || j + m > i + n {
                        break;
                    }
                    if &d[j + 4..j + 8] == b"payl" {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(&String::from_utf8_lossy(&d[j + 8..j + m]));
                    }
                    j += m;
                }
            }
            i += n;
        }
        return text;
    }
    // tx3g: dĺžka textu (16 b) – prvý bajt čistého textu je tlačiteľný znak, nie riadiaci
    if d.len() >= 2 && d[0] < 0x20 {
        let n = u16::from_be_bytes([d[0], d[1]]) as usize;
        if 2 + n <= d.len() {
            return text_tx3g(&d[2..2 + n]);
        }
    }
    String::from_utf8_lossy(d).into_owned()
}

/// Text vzorky `tx3g`: UTF-8, alebo UTF-16 s BOM (3GPP TS 26.245 §5.16).
fn text_tx3g(t: &[u8]) -> String {
    let utf16 = |be: bool| {
        let jednotky: Vec<u16> = t[2..]
            .chunks_exact(2)
            .map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) })
            .collect();
        String::from_utf16_lossy(&jednotky)
    };
    match t {
        [0xFE, 0xFF, ..] => utf16(true),
        [0xFF, 0xFE, ..] => utf16(false),
        _ => String::from_utf8_lossy(t.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(t)).into_owned(),
    }
}

/// Udalosť z paketu textovej stopy (`ass` = hlavička z `CodecPrivate` pri `S_TEXT/ASS`); `None` = prázdny text
/// (MP4 `tx3g` dĺžky 0 a `vtte` ukončujú predošlú udalosť – nič sa nezobrazí).
pub fn udalost_paketu(ass: Option<&HlavickaAss>, data: &[u8], od_ns: i64, do_ns: i64) -> Option<Titulok> {
    let t = match ass {
        Some(h) => h.udalost_matroska(&String::from_utf8_lossy(data), od_ns, do_ns),
        None => {
            let (riadky, zarovnanie) = super::srt::text_na_riadky(&text_paketu(data));
            Titulok { od_ns, do_ns, riadky, poloha: super::srt::poloha(zarovnanie), id: None }
        }
    };
    let prazdny = t.riadky.iter().all(|r| r.iter().all(|u| u.text.trim().is_empty()));
    (!prazdny && do_ns > od_ns).then_some(t)
}

/// Koniec udalosti z času a trvania z kontajnera (bez trvania alebo nulové → [`PREDVOLENE_TRVANIE_NS`]).
pub fn koniec_udalosti(od_ns: i64, trvanie_ns: Option<i64>) -> i64 {
    od_ns.saturating_add(trvanie_ns.filter(|&t| t > 0).unwrap_or(PREDVOLENE_TRVANIE_NS))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tx3g_wvtt_utf8_a_ass() {
        // tx3g: dĺžka + text + rámček štýlu za textom
        let mut d = vec![0, 5];
        d.extend_from_slice(b"Ahoj!");
        d.extend_from_slice(&[0, 0, 0, 8, b's', b't', b'y', b'l']);
        assert_eq!(text_paketu(&d), "Ahoj!");
        // tx3g UTF-16 BE s BOM
        assert_eq!(text_paketu(&[0, 6, 0xFE, 0xFF, 0, b'O', 0, b'K']), "OK");
        // wvtt: vttc { payl }
        let mut w = vec![0, 0, 0, 20, b'v', b't', b't', b'c', 0, 0, 0, 12, b'p', b'a', b'y', b'l'];
        w.extend_from_slice(b"Text");
        assert_eq!(text_paketu(&w), "Text");
        assert_eq!(text_paketu(&[0, 0, 0, 8, b'v', b't', b't', b'e']), "");
        // Matroska S_TEXT/UTF8 so značkou
        let t = udalost_paketu(None, "<i>Kurzíva</i>\nriadok".as_bytes(), 1_000, 2_000).unwrap();
        assert_eq!(t.text(), "Kurzíva\nriadok");
        assert!(t.riadky[0][0].format.kurziva);
        // prázdne nie
        assert!(udalost_paketu(None, &[0, 0], 1, 2).is_none());
        // ASS z Matrosky s hlavičkou
        let h = super::super::ass::rozober_hlavicku(
            "[Script Info]\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, Bold\nStyle: Default,Arial,40,-1\n",
        );
        let t = udalost_paketu(Some(&h), b"1,0,Default,,0,0,0,,{\\i1}Ahoj{\\i0} svet", 0, 5).unwrap();
        assert_eq!(t.text(), "Ahoj svet");
        assert_eq!(koniec_udalosti(10, None), 10 + PREDVOLENE_TRVANIE_NS);
        assert_eq!(koniec_udalosti(10, Some(5)), 15);
    }
}
