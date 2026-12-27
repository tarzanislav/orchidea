//! **WebVTT** (H479) – vlastný rozbor titulkov W3C WebVTT („WebVTT: The Web Video Text Tracks Format“) zo segmentov
//! HLS a prevod textu na titulky Matroska `S_TEXT/UTF8`.
//!
//! - Bloky: hlavička `WEBVTT`, `NOTE`, `STYLE`, `REGION` sa preskočia; tága (cue) = nepovinný identifikátor, riadok
//!   `začiatok --> koniec [nastavenia]` a text po prázdny riadok. Čas `hh:mm:ss.ttt` alebo `mm:ss.ttt`.
//! - **`X-TIMESTAMP-MAP=MPEGTS:<90 kHz>,LOCAL:<čas>`** (RFC 8216 §3.5): čas tágy v časovej osi médií =
//!   `MPEGTS` + (čas tágy − `LOCAL`). Bez mapy platí `MPEGTS:0,LOCAL:0`.
//! - Text: ostanú značky `<i>`, `<b>`, `<u>` (tvar SRT, ktorý Matroska `S_TEXT/UTF8` dovoľuje), ostatné značky
//!   WebVTT (`<c.trieda>`, `<v Meno>`, `<ruby>`, `<rt>`, `<lang>`, časové značky) sa vynechajú; entity `&amp;`,
//!   `&lt;`, `&gt;`, `&nbsp;`, `&lrm;`, `&rlm;` sa rozbalia.

/// Tága WebVTT (časy v ms podľa súboru, pred mapou).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taga {
    pub od_ms: i64,
    pub do_ms: i64,
    /// text pre `S_TEXT/UTF8` (riadky oddelené `\n`)
    pub text: String,
}

/// Rozobraný súbor (segment) WebVTT.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuborVtt {
    /// `X-TIMESTAMP-MAP`: (MPEGTS v 90 kHz, LOCAL v ms)
    pub mapa: Option<(i64, i64)>,
    pub tagy: Vec<Taga>,
}

/// Čas WebVTT na ms (`hh:mm:ss.ttt` alebo `mm:ss.ttt`).
pub fn cas_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let (hlava, zlomok) = s.split_once('.')?;
    if zlomok.len() != 3 || !zlomok.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let casti: Vec<&str> = hlava.split(':').collect();
    let cislo = |x: &str| -> Option<i64> {
        (!x.is_empty() && x.bytes().all(|b| b.is_ascii_digit())).then(|| x.parse().ok()).flatten()
    };
    let (h, m, sek) = match casti.as_slice() {
        [m, s] => (0, cislo(m)?, cislo(s)?),
        [h, m, s] => (cislo(h)?, cislo(m)?, cislo(s)?),
        _ => return None,
    };
    if m > 59 || sek > 59 {
        return None;
    }
    Some(((h * 60 + m) * 60 + sek) * 1000 + zlomok.parse::<i64>().ok()?)
}

/// `X-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000` (poradie častí ľubovoľné).
fn mapa(r: &str) -> Option<(i64, i64)> {
    let h = r.strip_prefix("X-TIMESTAMP-MAP=")?;
    let (mut mpegts, mut local) = (None, None);
    for c in h.split(',') {
        if let Some(v) = c.trim().strip_prefix("MPEGTS:") {
            mpegts = v.trim().parse::<i64>().ok();
        } else if let Some(v) = c.trim().strip_prefix("LOCAL:") {
            local = cas_ms(v);
        }
    }
    Some((mpegts?, local?))
}

/// Text tágy WebVTT → text `S_TEXT/UTF8`.
pub fn text_srt(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    let mut i = 0;
    let b = t.as_bytes();
    while i < b.len() {
        match b[i] {
            b'<' => {
                let Some(k) = t[i..].find('>') else {
                    v.push_str(&t[i..]);
                    break;
                };
                let znacka = &t[i + 1..i + k];
                let meno = znacka.trim_start_matches('/').split(['.', ' ', '\t']).next().unwrap_or("");
                if matches!(meno, "i" | "b" | "u") {
                    let zatvorena = znacka.starts_with('/');
                    v.push('<');
                    if zatvorena {
                        v.push('/');
                    }
                    v.push_str(meno);
                    v.push('>');
                }
                i += k + 1;
            }
            b'&' => {
                let entity = [
                    ("&amp;", "&"),
                    ("&lt;", "<"),
                    ("&gt;", ">"),
                    ("&nbsp;", "\u{a0}"),
                    ("&lrm;", "\u{200e}"),
                    ("&rlm;", "\u{200f}"),
                ];
                match entity.iter().find(|(e, _)| t[i..].starts_with(e)) {
                    Some((e, z)) => {
                        v.push_str(z);
                        i += e.len();
                    }
                    None => {
                        v.push('&');
                        i += 1;
                    }
                }
            }
            _ => {
                let c = t[i..].chars().next().unwrap_or(' ');
                v.push(c);
                i += c.len_utf8();
            }
        }
    }
    v.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// Rozbor súboru WebVTT; súbor bez hlavičky `WEBVTT` = `None`.
pub fn rozober(text: &str) -> Option<SuborVtt> {
    let text = text.trim_start_matches('\u{feff}');
    let riadky: Vec<&str> = text.lines().map(|r| r.trim_end_matches('\r')).collect();
    let prvy = riadky.first()?;
    if !(prvy.starts_with("WEBVTT") && prvy[6..].chars().next().is_none_or(|c| c == ' ' || c == '\t')) {
        return None;
    }
    let mut s = SuborVtt::default();
    let mut i = 1;
    // hlavička po prvý prázdny riadok (tam je X-TIMESTAMP-MAP)
    while i < riadky.len() && !riadky[i].trim().is_empty() {
        if let Some(m) = mapa(riadky[i].trim()) {
            s.mapa = Some(m);
        }
        i += 1;
    }
    while i < riadky.len() {
        // začiatok bloku
        while i < riadky.len() && riadky[i].trim().is_empty() {
            i += 1;
        }
        if i >= riadky.len() {
            break;
        }
        let blok_od = i;
        while i < riadky.len() && !riadky[i].trim().is_empty() {
            i += 1;
        }
        let blok = &riadky[blok_od..i];
        let Some(k) = blok.iter().position(|r| r.contains("-->")) else { continue };
        if k > 1 {
            continue; // NOTE, STYLE, REGION alebo poškodený blok
        }
        let (od, zvysok) = blok[k].split_once("-->").unwrap_or(("", ""));
        let do_ = zvysok.split_whitespace().next().unwrap_or("");
        let (Some(od), Some(do_)) = (cas_ms(od), cas_ms(do_)) else { continue };
        if do_ <= od {
            continue;
        }
        let text = text_srt(&blok[k + 1..].join("\n"));
        if !text.is_empty() {
            s.tagy.push(Taga { od_ms: od, do_ms: do_, text });
        }
    }
    Some(s)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn casy() {
        assert_eq!(cas_ms("00:01:02.345"), Some(62_345));
        assert_eq!(cas_ms("01:02.005"), Some(62_005));
        assert_eq!(cas_ms("1:00:00.000"), Some(3_600_000));
        assert_eq!(cas_ms("00:61:00.000"), None);
        assert_eq!(cas_ms("00:00:01,000"), None);
    }

    #[test]
    fn subor_s_mapou() {
        let t = "WEBVTT\nX-TIMESTAMP-MAP=LOCAL:00:00:00.000,MPEGTS:900000\n\nNOTE poznámka\n\n1\n00:00:01.000 --> \
                 00:00:02.500 align:start\n<v Ján><i>Ahoj</i> &amp; <c.zlta>zbohom</c>\n\n00:00:03.000 --> 00:00:04.000\n\
                 druhý\nriadok\n";
        let s = rozober(t).unwrap();
        assert_eq!(s.mapa, Some((900_000, 0)));
        assert_eq!(s.tagy.len(), 2);
        assert_eq!(s.tagy[0], Taga { od_ms: 1000, do_ms: 2500, text: "<i>Ahoj</i> & zbohom".into() });
        assert_eq!(s.tagy[1].text, "druhý\nriadok");
        assert!(rozober("1\n00:00:01.000 --> 00:00:02.000\nx").is_none());
        assert!(rozober("WEBVTTX\n").is_none());
    }
}
