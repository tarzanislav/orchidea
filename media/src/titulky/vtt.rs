//! **WebVTT** (W3C *WebVTT: The Web Video Text Tracks Format*, Candidate Recommendation 4. 4. 2019): podpis
//! `WEBVTT` (§4.1), bloky oddelené prázdnym riadkom, značky (cue) s identifikátorom, časmi a nastaveniami
//! (§4.4, §6.3), text značky so značkami `c`, `i`, `b`, `u`, `ruby`/`rt`, `v`, `lang` a časovými značkami (§4.2.2,
//! §6.4), znakové odkazy, bloky `NOTE` (komentár) a `STYLE` (CSS – odovzdá sa vykresľovaču). Bloky `REGION` sa
//! zatiaľ len preskočia (meno oblasti ostane v nastaveniach značky).
//!
//! Server S3 vracia vložené aj externé titulky ako WebVTT alebo ASS (`GET /subtitles/{name}`).

use super::{Format, FormatTitulkov, Poloha, Titulky, Titulok, Usek, odkazy, text_suboru};
use orchidea_jadro::{Chyba, Vysledok};

/// Smer zvislého textu (`vertical`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZvisleVtt {
    /// sprava doľava
    Rl,
    /// zľava doprava
    Lr,
}

/// Poloha riadku (`line`): číslo riadku (záporné od konca) alebo percentá výšky obrazu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RiadokVtt {
    Cislo(i32),
    Percenta(f32),
}

/// Zarovnanie polohy (`start`, `center`, `end`; pri `position` `line-left`, `center`, `line-right`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZarovnanieVtt {
    Zaciatok,
    Stred,
    Koniec,
}

/// Zarovnanie textu (`align`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZarovnanieTextu {
    Zaciatok,
    #[default]
    Stred,
    Koniec,
    Vlavo,
    Vpravo,
}

/// Nastavenia značky (§4.4, §6.3).
#[derive(Debug, Clone, PartialEq)]
pub struct NastavenieVtt {
    pub zvisle: Option<ZvisleVtt>,
    pub riadok: Option<RiadokVtt>,
    pub zarovnanie_riadku: Option<ZarovnanieVtt>,
    /// `position` v percentách šírky
    pub pozicia: Option<f32>,
    pub zarovnanie_pozicie: Option<ZarovnanieVtt>,
    /// `size` v percentách (predvolene 100)
    pub sirka: f32,
    pub zarovnanie: ZarovnanieTextu,
    pub oblast: Option<String>,
}

impl Default for NastavenieVtt {
    fn default() -> Self {
        NastavenieVtt {
            zvisle: None,
            riadok: None,
            zarovnanie_riadku: None,
            pozicia: None,
            zarovnanie_pozicie: None,
            sirka: 100.0,
            zarovnanie: ZarovnanieTextu::Stred,
            oblast: None,
        }
    }
}

/// Podpis súboru: `WEBVTT` a za ním koniec, medzera, tabulátor alebo nový riadok (§4.1).
pub fn podpis(t: &str) -> bool {
    t.strip_prefix("WEBVTT").is_some_and(|z| z.is_empty() || z.starts_with([' ', '\t', '\n', '\r']))
}

/// Čas `[hh:]mm:ss.ttt` (§4.2.1, §6.3 „collect a WebVTT timestamp“) v ns.
pub fn cas(t: &str) -> Option<i64> {
    let (hms, ms) = t.split_once('.')?;
    if ms.len() != 3 || !ms.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let casti: Vec<&str> = hms.split(':').collect();
    let cislo = |s: &str, dvojmiestne: bool| -> Option<i64> {
        if s.is_empty()
            || s.len() > 10
            || !s.bytes().all(|b| b.is_ascii_digit())
            || (dvojmiestne && s.len() != 2)
        {
            return None;
        }
        s.parse().ok()
    };
    let (h, m, s) = match casti.as_slice() {
        [m, s] => (0, cislo(m, true)?, cislo(s, true)?),
        [h, m, s] if h.len() >= 2 => (cislo(h, false)?, cislo(m, true)?, cislo(s, true)?),
        _ => return None,
    };
    if m > 59 || s > 59 {
        return None;
    }
    super::ns_z(h, m, s, ms.parse().ok()?)
}

fn percenta(t: &str) -> Option<f32> {
    let n: f32 = t.strip_suffix('%')?.parse().ok()?;
    (n.is_finite() && (0.0..=100.0).contains(&n)).then_some(n)
}

fn zarovnanie_polohy(t: &str, pozicia: bool) -> Option<ZarovnanieVtt> {
    Some(match (t, pozicia) {
        ("start", false) | ("line-left", true) => ZarovnanieVtt::Zaciatok,
        ("center", _) => ZarovnanieVtt::Stred,
        ("end", false) | ("line-right", true) => ZarovnanieVtt::Koniec,
        _ => return None,
    })
}

/// Nastavenia za časmi (§6.3 „parse the WebVTT cue settings“); neplatné nastavenie sa ignoruje.
pub fn nastavenia(t: &str) -> NastavenieVtt {
    let mut n = NastavenieVtt::default();
    for s in t.split_ascii_whitespace() {
        let Some((meno, hodnota)) = s.split_once(':') else { continue };
        if hodnota.is_empty() {
            continue;
        }
        match meno {
            "vertical" => {
                n.zvisle = match hodnota {
                    "rl" => Some(ZvisleVtt::Rl),
                    "lr" => Some(ZvisleVtt::Lr),
                    _ => n.zvisle,
                }
            }
            "line" => {
                let (poloha, zarovnanie) =
                    hodnota.split_once(',').map_or((hodnota, None), |(a, b)| (a, Some(b)));
                let r = if poloha.ends_with('%') {
                    percenta(poloha).map(RiadokVtt::Percenta)
                } else if poloha.bytes().all(|b| b.is_ascii_digit() || b == b'-') && !poloha.ends_with('-') {
                    poloha.parse().ok().map(RiadokVtt::Cislo)
                } else {
                    None
                };
                if let Some(r) = r {
                    n.riadok = Some(r);
                    n.zarovnanie_riadku = zarovnanie.and_then(|z| zarovnanie_polohy(z, false));
                }
            }
            "position" => {
                let (poloha, zarovnanie) =
                    hodnota.split_once(',').map_or((hodnota, None), |(a, b)| (a, Some(b)));
                if let Some(p) = percenta(poloha) {
                    n.pozicia = Some(p);
                    n.zarovnanie_pozicie = zarovnanie.and_then(|z| zarovnanie_polohy(z, true));
                }
            }
            "size" => {
                if let Some(p) = percenta(hodnota) {
                    n.sirka = p;
                }
            }
            "align" => {
                n.zarovnanie = match hodnota {
                    "start" => ZarovnanieTextu::Zaciatok,
                    "center" | "middle" => ZarovnanieTextu::Stred,
                    "end" => ZarovnanieTextu::Koniec,
                    "left" => ZarovnanieTextu::Vlavo,
                    "right" => ZarovnanieTextu::Vpravo,
                    _ => n.zarovnanie,
                }
            }
            "region" => n.oblast = Some(hodnota.chars().take(64).collect()),
            _ => {}
        }
    }
    n
}

/// Pridá text do riadkov s formátom (súvislý úsek s rovnakým formátom sa predĺži).
pub(crate) fn pridaj_text(riadky: &mut Vec<Vec<Usek>>, text: &str, f: &Format) {
    for (i, kus) in text.split('\n').enumerate() {
        if i > 0 || riadky.is_empty() {
            riadky.push(Vec::new());
        }
        if kus.is_empty() {
            continue;
        }
        let Some(r) = riadky.last_mut() else { continue };
        match r.last_mut() {
            Some(u) if u.format == *f => u.text.push_str(kus),
            _ => r.push(Usek { text: kus.to_string(), format: f.clone() }),
        }
    }
}

/// Text značky (§6.4 „WebVTT cue text parsing rules“) → riadky úsekov.
pub fn text_znacky(t: &str) -> Vec<Vec<Usek>> {
    let mut riadky: Vec<Vec<Usek>> = vec![Vec::new()];
    // zásobník (meno značky, formát vo vnútri)
    let mut zasobnik: Vec<(String, Format)> = Vec::new();
    let mut zvysok = t;
    while !zvysok.is_empty() {
        let f = zasobnik.last().map(|z| z.1.clone()).unwrap_or_default();
        let Some(i) = zvysok.find('<') else {
            pridaj_text(&mut riadky, &odkazy(zvysok), &f);
            break;
        };
        pridaj_text(&mut riadky, &odkazy(&zvysok[..i]), &f);
        let za = &zvysok[i + 1..];
        let Some(j) = za.find('>') else {
            // neukončená značka – zvyšok sa zahodí (§6.4: koniec vstupu v značke)
            break;
        };
        let znacka = &za[..j];
        zvysok = &za[j + 1..];
        if let Some(meno) = znacka.strip_prefix('/') {
            let meno = meno.trim();
            // koncová značka zavrie najbližšiu rovnakú (aj s vnorenými)
            if let Some(k) = zasobnik.iter().rposition(|(m, _)| m == meno) {
                zasobnik.truncate(k);
            }
            continue;
        }
        if znacka.starts_with(|c: char| c.is_ascii_digit()) {
            // časová značka uprostred textu (karaoke) – text ostáva, čas sa zatiaľ nepoužije
            continue;
        }
        let (hlava, anotacia) =
            znacka.split_once([' ', '\t', '\n']).map_or((znacka, None), |(a, b)| (a, Some(b)));
        let mut casti = hlava.split('.');
        let meno = casti.next().unwrap_or_default().to_string();
        let mut nf = f;
        match meno.as_str() {
            "b" => nf.tucne = true,
            "i" => nf.kurziva = true,
            "u" => nf.podciarknute = true,
            "c" | "ruby" => {}
            "rt" => nf.ruby = true,
            "v" => nf.hovoriaci = anotacia.map(|a| a.trim().chars().take(64).collect()),
            "lang" => nf.jazyk = anotacia.map(|a| a.trim().chars().take(35).collect()),
            // neznáma značka sa ignoruje (jej text ostáva)
            _ => continue,
        }
        nf.triedy
            .extend(casti.filter(|c| !c.is_empty()).map(|c| c.chars().take(32).collect::<String>()).take(8));
        if zasobnik.len() < 32 {
            zasobnik.push((meno, nf));
        }
    }
    while riadky.len() > 1 && riadky.last().is_some_and(Vec::is_empty) {
        riadky.pop();
    }
    riadky
}

/// **H450 – mapa času segmentu WebVTT v HLS** (`X-TIMESTAMP-MAP`, RFC 8216 §3.5): čas značky `lokalny_ns`
/// zodpovedá času MPEG-2 PES `mpegts` (90 kHz, 33 bitov) ostatných vydaní variantu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapaCasuVtt {
    /// čas MPEG-2 (90 kHz; vyššie bity nad 33 sa zahodia)
    pub mpegts: u64,
    /// čas značky WebVTT (ns), ktorý mu zodpovedá
    pub lokalny_ns: i64,
}

/// **H450:** `X-TIMESTAMP-MAP=MPEGTS:<90 kHz>,LOCAL:<čas WebVTT>` z hlavičky súboru (pred prvým prázdnym riadkom;
/// poradie atribútov ľubovoľné, oba povinné). Bez neho (alebo neplatný) `None` – podľa RFC 8216 §3.5 potom čas
/// značky 0 zodpovedá času MPEG-2 0.
pub fn mapa_casu(bajty: &[u8]) -> Option<MapaCasuVtt> {
    let b = bajty.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bajty);
    let hlavicka = String::from_utf8_lossy(&b[..b.len().min(4096)]);
    if !podpis(&hlavicka) {
        return None;
    }
    for riadok in hlavicka.split('\n').map(|r| r.trim_end_matches('\r')).take_while(|r| !r.is_empty()) {
        let Some(h) = riadok.strip_prefix("X-TIMESTAMP-MAP=") else { continue };
        let (mut mpegts, mut lokalny) = (None, None);
        for cast in h.split(',').map(str::trim) {
            if let Some(v) = cast.strip_prefix("MPEGTS:") {
                mpegts = (!v.is_empty() && v.len() <= 19 && v.bytes().all(|c| c.is_ascii_digit()))
                    .then(|| v.parse::<u64>().ok())
                    .flatten()
                    .map(|t| t & ((1 << 33) - 1));
            } else if let Some(v) = cast.strip_prefix("LOCAL:") {
                lokalny = cas(v);
            }
        }
        return Some(MapaCasuVtt { mpegts: mpegts?, lokalny_ns: lokalny? });
    }
    None
}

/// Rozloží súbor WebVTT.
pub fn rozober(bajty: &[u8]) -> Vysledok<Titulky> {
    let mut s = Titulky::nove(FormatTitulkov::WebVtt);
    let text = text_suboru(bajty, &mut s.odchylky)?;
    if !podpis(&text) {
        return Err(Chyba::PoskodeneData("WebVTT: súbor nezačína podpisom WEBVTT".into()));
    }
    // bloky oddelené prázdnymi riadkami; prvý je hlavička
    let mut bloky = text.split("\n\n").map(|b| b.trim_matches('\n')).skip(1);
    let mut bola_znacka = false;
    for b in bloky.by_ref() {
        if b.is_empty() {
            continue;
        }
        let mut riadky = b.split('\n');
        let prvy = riadky.next().unwrap_or_default();
        let blok_typu = |slovo: &str| {
            prvy.strip_prefix(slovo).is_some_and(|z| z.is_empty() || z.starts_with([' ', '\t']))
        };
        if blok_typu("NOTE") {
            continue;
        }
        if !prvy.contains("-->") && blok_typu("STYLE") {
            if bola_znacka {
                s.odchylky.push("WebVTT: blok STYLE za značkami (§4.1) – ignorovaný".into());
            } else if s.styly_css.len() < 64 {
                s.styly_css.push(riadky.collect::<Vec<_>>().join("\n"));
            }
            continue;
        }
        if !prvy.contains("-->") && blok_typu("REGION") {
            continue;
        }
        let (id, casy) = if prvy.contains("-->") {
            (None, prvy)
        } else {
            match riadky.next() {
                Some(c) if c.contains("-->") => (Some(prvy.chars().take(256).collect::<String>()), c),
                _ => {
                    s.odchylky.push(format!("WebVTT: blok bez časov preskočený ({:.40})", prvy));
                    continue;
                }
            }
        };
        let (od, zvysok) = casy.split_once("-->").unwrap_or_default();
        let zvysok = zvysok.trim_start();
        let (po, nast) = zvysok.split_once([' ', '\t']).unwrap_or((zvysok, ""));
        let (Some(od), Some(po)) = (cas(od.trim()), cas(po.trim())) else {
            s.odchylky.push(format!("WebVTT: neplatné časy „{:.60}“", casy));
            continue;
        };
        bola_znacka = true;
        let n = nastavenia(nast);
        let telo = riadky.collect::<Vec<_>>().join("\n");
        s.pridaj(Titulok {
            od_ns: od,
            do_ns: po,
            riadky: text_znacky(&telo),
            poloha: if n == NastavenieVtt::default() { Poloha::Predvolena } else { Poloha::Vtt(n) },
            id,
        })?;
    }
    Ok(s.dokonci())
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn casy() {
        assert_eq!(cas("00:01.000"), Some(1_000_000_000));
        assert_eq!(cas("01:02:03.004"), Some(3_723_004_000_000));
        assert_eq!(cas("100:00:00.000"), Some(360_000_000_000_000));
        assert_eq!(cas("9999999999:00:00.000"), None, "pretečenie");
        for zle in ["1:02.000", "00:60.000", "00:01.00", "00:01,000", "0:00:01.000", "aa:bb.ccc", ""] {
            assert_eq!(cas(zle), None, "{zle}");
        }
    }

    #[test]
    fn nastavenia_znacky() {
        let n =
            nastavenia("line:-2 position:10%,line-left size:50% align:start region:r1 vertical:lr nic:1 x");
        assert_eq!(n.riadok, Some(RiadokVtt::Cislo(-2)));
        assert_eq!(n.pozicia, Some(10.0));
        assert_eq!(n.zarovnanie_pozicie, Some(ZarovnanieVtt::Zaciatok));
        assert_eq!(n.sirka, 50.0);
        assert_eq!(n.zarovnanie, ZarovnanieTextu::Zaciatok);
        assert_eq!(n.oblast.as_deref(), Some("r1"));
        assert_eq!(n.zvisle, Some(ZvisleVtt::Lr));
        let n = nastavenia("line:85%,end size:120% position:abc");
        assert_eq!(n.riadok, Some(RiadokVtt::Percenta(85.0)));
        assert_eq!(n.zarovnanie_riadku, Some(ZarovnanieVtt::Koniec));
        assert_eq!(n.sirka, 100.0, "neplatná veľkosť sa ignoruje");
        assert_eq!(n.pozicia, None);
    }

    #[test]
    fn text_so_znackami() {
        let r = text_znacky(
            "<v.hlas Ján>Ahoj <b>svet</b></v>\n<i>druhý <c.zlta>riadok</c></i> &amp; <00:01.000>ďalej<neznáma>x",
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0][0].text, "Ahoj ");
        assert_eq!(r[0][0].format.hovoriaci.as_deref(), Some("Ján"));
        assert_eq!(r[0][0].format.triedy, ["hlas"]);
        assert!(r[0][1].format.tucne && r[0][1].text == "svet");
        assert_eq!(r[1][0].text, "druhý ");
        assert!(r[1][0].format.kurziva);
        assert_eq!(r[1][1].format.triedy, ["zlta"]);
        assert!(r[1][1].format.kurziva);
        assert_eq!(r[1][2].text, " & ďalejx");
        assert!(!r[1][2].format.kurziva, "za </i>");
        let r = text_znacky("<b>neukončené\npokračuje");
        assert!(r[1][0].format.tucne, "neukončené <b> platí do konca značky");
        let r = text_znacky("<ruby>漢<rt>kan</rt></ruby> <lang sk>slovo</lang>");
        assert!(r[0][1].format.ruby);
        assert_eq!(r[0][3].format.jazyk.as_deref(), Some("sk"));
    }

    /// H450: `X-TIMESTAMP-MAP` (RFC 8216 §3.5) – poradie atribútov, CR LF, BOM, chýbajúca časť, mimo hlavičky.
    #[test]
    fn h450_mapa_casu() {
        let m = mapa_casu(
            b"WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n00:01.000 --> 00:02.000\nA\n",
        );
        assert_eq!(m, Some(MapaCasuVtt { mpegts: 900_000, lokalny_ns: 0 }));
        let m =
            mapa_casu(b"\xEF\xBB\xBFWEBVTT\r\nX-TIMESTAMP-MAP=LOCAL:00:00:10.500, MPEGTS:8589934593\r\n\r\n");
        assert_eq!(m, Some(MapaCasuVtt { mpegts: 1, lokalny_ns: 10_500_000_000 }), "33 bitov");
        assert_eq!(mapa_casu(b"WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000\n"), None, "bez LOCAL");
        assert_eq!(mapa_casu(b"WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:x,LOCAL:00:00.000\n"), None);
        assert_eq!(
            mapa_casu(b"WEBVTT\n\nX-TIMESTAMP-MAP=MPEGTS:1,LOCAL:00:00.000\n"),
            None,
            "nie v hlavičke"
        );
        assert_eq!(mapa_casu(b"X-TIMESTAMP-MAP=MPEGTS:1,LOCAL:00:00.000\n"), None, "bez podpisu");
        // súbor s mapou sa rozoberie ako doteraz (hlavička sa preskočí)
        let s = rozober(
            b"WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n00:01.000 --> 00:02.000\nA\n",
        )
        .unwrap();
        assert_eq!(s.udalosti.len(), 1);
    }

    #[test]
    fn subor() {
        let t = "WEBVTT - film\nKind: captions\n\nSTYLE\n::cue(.zlta) { color: yellow }\n\nNOTE komentár\n\
                 --> nie je značka\n\n1\n00:00:01.000 --> 00:00:04.000 line:0 align:start\nPrvá\nriadok 2\n\n\
                 00:05.500 --> 00:07.000\n<i>Druhá</i>\n\nzlý blok\nbez časov\n\n00:09.000 --> 00:08.000\nobrátená\n\n\
                 REGION\nid:r\n\nSTYLE\nneskoro\n";
        let s = rozober(t.as_bytes()).unwrap();
        assert_eq!(s.format, FormatTitulkov::WebVtt);
        assert_eq!(s.styly_css, ["::cue(.zlta) { color: yellow }"]);
        assert_eq!(s.udalosti.len(), 2, "obrátený čas sa zahodí");
        let a = &s.udalosti[0];
        assert_eq!((a.od_ns, a.do_ns), (1_000_000_000, 4_000_000_000));
        assert_eq!(a.id.as_deref(), Some("1"));
        assert_eq!(a.text(), "Prvá\nriadok 2");
        assert!(matches!(&a.poloha, Poloha::Vtt(n) if n.riadok == Some(RiadokVtt::Cislo(0))));
        assert_eq!(s.udalosti[1].od_ns, 5_500_000_000);
        assert_eq!(s.udalosti[1].poloha, Poloha::Predvolena);
        assert_eq!(s.odchylky.len(), 2, "{:?}", s.odchylky);
        assert!(rozober(b"WEBVTTX\n").is_err());
        assert!(rozober(b"\xEF\xBB\xBFWEBVTT").unwrap().udalosti.is_empty());
    }
}
