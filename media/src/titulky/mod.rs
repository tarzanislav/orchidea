//! **Textové titulky** – rozbor formátov do spoločného modelu udalostí s časom (S3-2d, prúd D); vykresľuje
//! prúd C (S3-4). Obrazové titulky (PGS, DVB, VobSub) sú bitmapy – sem nepatria.
//!
//! | formát | podklad | modul |
//! |---|---|---|
//! | WebVTT | W3C *WebVTT: The Web Video Text Tracks Format* (Candidate Recommendation, 4. 4. 2019) | [`vtt`] |
//! | SubRip (SRT) | zaužívaný formát programu SubRip (bez normy; správanie bežných prehrávačov) | [`srt`] |
//! | ASS / SSA | *Sub Station Alpha v4.00+ Script Format* (verejný opis formátu) | [`ass`] |
//!
//! Model: [`Titulky`] = udalosti [`Titulok`] (čas od–do, riadky z úsekov [`Usek`] s formátom [`Format`],
//! poloha [`Poloha`] podľa formátu – nič sa nestratí prevodom na „spoločného menovateľa“) a pri ASS hlavička so
//! štýlmi ([`ass::HlavickaAss`]). Udalosti viditeľné v čase vráti [`Titulky::v_case`] (binárne hľadanie – chladné aj
//! pri desaťtisícoch udalostí).
//!
//! Zásady ako v celom balíku: **nikdy pád** (poškodený blok sa preskočí a zapíše do [`Titulky::odchylky`]),
//! limity veľkosti a počtu, text v UTF-8 (BOM sa odstráni; neplatné bajty → U+FFFD a odchýlka).

pub mod ass;
pub mod pakety;
pub mod srt;
pub mod vtt;

use orchidea_jadro::{Chyba, Vysledok};

/// Najväčší súbor titulkov (B).
pub const NAJVIAC_BAJTOV: usize = 32 << 20;
/// Najviac udalostí v jednom súbore.
pub const NAJVIAC_UDALOSTI: usize = 500_000;

/// Formát súboru titulkov.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatTitulkov {
    WebVtt,
    Srt,
    /// Advanced SubStation Alpha (v4.00+)
    Ass,
    /// SubStation Alpha (v4.00)
    Ssa,
}

/// Formát úseku textu. Farby sú `0xRRGGBBAA` (AA = nepriehľadnosť, 0xFF = plná).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Format {
    pub tucne: bool,
    pub kurziva: bool,
    pub podciarknute: bool,
    pub preciarknute: bool,
    /// farba písma
    pub farba: Option<u32>,
    /// farba obrysu (ASS `\3c`)
    pub farba_obrysu: Option<u32>,
    /// farba tieňa (ASS `\4c`)
    pub farba_tiena: Option<u32>,
    /// veľkosť písma (ASS: v bodoch rozlíšenia skriptu `PlayResY`)
    pub velkost: Option<f32>,
    /// meno písma (ASS `\fn`) – vykresľovač použije vlastné, ak ho nemá
    pub pismo: Option<String>,
    /// triedy WebVTT (`<c.zlta.velke>`) – vzhľad si zvolí vykresľovač
    pub triedy: Vec<String>,
    /// hovoriaci (WebVTT `<v Meno>`)
    pub hovoriaci: Option<String>,
    /// jazyk úseku (WebVTT `<lang sk>`)
    pub jazyk: Option<String>,
    /// text nad základným (WebVTT `<rt>` v `<ruby>`)
    pub ruby: bool,
}

/// Súvislý kus textu s jedným formátom.
#[derive(Debug, Clone, PartialEq)]
pub struct Usek {
    pub text: String,
    pub format: Format,
}

/// Poloha a zarovnanie udalosti – podľa formátu, z ktorého prišla.
#[derive(Debug, Clone, PartialEq)]
pub enum Poloha {
    /// dole v strede obrazu (SRT, WebVTT bez nastavení)
    Predvolena,
    /// nastavenia značky WebVTT (`line`, `position`, `size`, `align` …)
    Vtt(vtt::NastavenieVtt),
    /// ASS: zarovnanie podľa číselnice, okraje, `\pos`, `\move`, `\fad`, vrstva
    Ass(ass::PolohaAss),
}

/// Jedna udalosť – čo a kedy zobraziť.
#[derive(Debug, Clone, PartialEq)]
pub struct Titulok {
    pub od_ns: i64,
    pub do_ns: i64,
    /// riadky (zalomenia zo súboru), každý z úsekov s formátom
    pub riadky: Vec<Vec<Usek>>,
    pub poloha: Poloha,
    /// identifikátor značky (WebVTT), meno herca (ASS `Name`)
    pub id: Option<String>,
}

impl Titulok {
    /// Text bez formátu (riadky oddelené `\n`) – na hľadanie, čítačku obrazovky a skúšky.
    pub fn text(&self) -> String {
        self.riadky
            .iter()
            .map(|r| r.iter().map(|u| u.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Rozložené titulky.
#[derive(Debug, Clone, PartialEq)]
pub struct Titulky {
    pub format: FormatTitulkov,
    /// udalosti podľa času začiatku (pri rovnakom v poradí súboru)
    pub udalosti: Vec<Titulok>,
    /// hlavička ASS/SSA (štýly, rozlíšenie skriptu)
    pub ass: Option<ass::HlavickaAss>,
    /// bloky `STYLE` WebVTT (CSS) – vykresľovač ich môže použiť pre triedy
    pub styly_css: Vec<String>,
    /// odchýlky od formátu (preskočené bloky, kódovanie) – na zobrazenie, nikdy pád
    pub odchylky: Vec<String>,
    /// najdlhšia udalosť (ns) – hranica pre [`Titulky::v_case`]
    najdlhsia_ns: i64,
}

impl Titulky {
    pub(crate) fn nove(format: FormatTitulkov) -> Titulky {
        Titulky {
            format,
            udalosti: Vec::new(),
            ass: None,
            styly_css: Vec::new(),
            odchylky: Vec::new(),
            najdlhsia_ns: 0,
        }
    }

    /// Zoradí udalosti a pripraví hľadanie v čase (volá každý rozbor na konci).
    pub(crate) fn dokonci(mut self) -> Titulky {
        self.udalosti.retain(|t| t.do_ns > t.od_ns);
        self.udalosti.sort_by_key(|t| t.od_ns);
        self.najdlhsia_ns = self.udalosti.iter().map(|t| t.do_ns - t.od_ns).max().unwrap_or(0);
        self
    }

    /// Udalosti viditeľné v čase `t_ns` (od ≤ t < do), v poradí súboru (ASS: kreslí sa podľa vrstvy).
    pub fn v_case(&self, t_ns: i64) -> impl Iterator<Item = &Titulok> {
        let od = self.udalosti.partition_point(|u| u.od_ns <= t_ns.saturating_sub(self.najdlhsia_ns));
        let po = self.udalosti.partition_point(|u| u.od_ns <= t_ns);
        self.udalosti[od.min(po)..po].iter().filter(move |u| u.do_ns > t_ns)
    }

    /// Najbližšia zmena po `t_ns` (začiatok alebo koniec udalosti) – kedy prekresliť; `None` = už nič.
    pub fn dalsia_zmena(&self, t_ns: i64) -> Option<i64> {
        let i = self.udalosti.partition_point(|u| u.od_ns <= t_ns);
        let zaciatok = self.udalosti.get(i).map(|u| u.od_ns);
        let koniec = self.v_case(t_ns).map(|u| u.do_ns).min();
        match (zaciatok, koniec) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// **H193:** prázdne titulky pre udalosti zo stopy kontajnera (pribúdajú pri čítaní – [`Titulky::vloz`]).
    pub fn prazdne(format: FormatTitulkov, ass: Option<ass::HlavickaAss>) -> Titulky {
        Titulky { ass, ..Titulky::nove(format) }
    }

    /// **H193:** vloží udalosť zo stopy kontajnera na miesto podľa začiatku (hľadanie v čase ostáva platné); tá istá
    /// udalosť druhýkrát (ten istý paket po posune) sa nepridá. `false` = nepridaná (prázdna, rovnaká, nad limit).
    pub fn vloz(&mut self, t: Titulok) -> bool {
        if t.do_ns <= t.od_ns || self.udalosti.len() >= NAJVIAC_UDALOSTI {
            return false;
        }
        let i = self.udalosti.partition_point(|u| u.od_ns <= t.od_ns);
        if self.udalosti[..i].iter().rev().take_while(|u| u.od_ns == t.od_ns).any(|u| *u == t) {
            return false;
        }
        self.najdlhsia_ns = self.najdlhsia_ns.max(t.do_ns - t.od_ns);
        self.udalosti.insert(i, t);
        true
    }

    /// **H193:** zahodí udalosti, ktoré skončili pred `pred_ns` (pamäť stopy kontajnera ostáva malá); počet zahodených.
    pub fn zahod_skoncene(&mut self, pred_ns: i64) -> usize {
        let n = self.udalosti.len();
        self.udalosti.retain(|u| u.do_ns >= pred_ns);
        n - self.udalosti.len()
    }

    pub(crate) fn pridaj(&mut self, t: Titulok) -> Vysledok<()> {
        if self.udalosti.len() >= NAJVIAC_UDALOSTI {
            return Err(Chyba::Limit(format!("titulky: viac ako {NAJVIAC_UDALOSTI} udalostí")));
        }
        self.udalosti.push(t);
        Ok(())
    }
}

/// Čas z hodín, minút, sekúnd a milisekúnd v ns (pretečenie → `None`).
pub(crate) fn ns_z(h: i64, m: i64, s: i64, ms: i64) -> Option<i64> {
    h.checked_mul(60)?
        .checked_add(m)?
        .checked_mul(60)?
        .checked_add(s)?
        .checked_mul(1000)?
        .checked_add(ms)?
        .checked_mul(1_000_000)
}

/// Text súboru v UTF-8: BOM sa odstráni, neplatné bajty → U+FFFD (odchýlka), konce riadkov CR LF a CR → LF.
pub(crate) fn text_suboru(bajty: &[u8], odchylky: &mut Vec<String>) -> Vysledok<String> {
    if bajty.len() > NAJVIAC_BAJTOV {
        return Err(Chyba::Limit(format!("titulky majú {} B, najviac {NAJVIAC_BAJTOV} B", bajty.len())));
    }
    let b = bajty.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bajty);
    let t = match std::str::from_utf8(b) {
        Ok(t) => t.to_string(),
        Err(_) => {
            odchylky.push("titulky nie sú v UTF-8 – neplatné bajty nahradené znakom U+FFFD".into());
            String::from_utf8_lossy(b).into_owned()
        }
    };
    Ok(t.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Rozpozná formát podľa obsahu.
pub fn rozpoznaj(bajty: &[u8]) -> Option<FormatTitulkov> {
    let b = bajty.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bajty);
    let zaciatok = String::from_utf8_lossy(&b[..b.len().min(4096)]);
    let z = zaciatok.trim_start();
    if vtt::podpis(z) {
        return Some(FormatTitulkov::WebVtt);
    }
    if z.starts_with("[Script Info]") || z.contains("\n[Events]") || z.contains("\n[V4+ Styles]") {
        return Some(if z.contains("[V4 Styles]") { FormatTitulkov::Ssa } else { FormatTitulkov::Ass });
    }
    z.contains("-->").then_some(FormatTitulkov::Srt)
}

/// Rozloží titulky podľa rozpoznaného formátu.
pub fn rozober(bajty: &[u8]) -> Vysledok<Titulky> {
    match rozpoznaj(bajty) {
        Some(FormatTitulkov::WebVtt) => vtt::rozober(bajty),
        Some(FormatTitulkov::Ass | FormatTitulkov::Ssa) => ass::rozober(bajty),
        Some(FormatTitulkov::Srt) => srt::rozober(bajty),
        None => Err(Chyba::Chybajuce("titulky: neznámy formát (WebVTT, SRT, ASS/SSA)".into())),
    }
}

/// Znakové odkazy HTML, ktoré sa v titulkoch naozaj vyskytujú (WebVTT §6.4 odkazuje na HTML; SRT ich niekedy
/// má tiež), a číselné `&#NN;` / `&#xNN;`. Neznámy odkaz ostane, ako je.
pub(crate) fn znakovy_odkaz(meno: &str) -> Option<char> {
    if let Some(c) = meno.strip_prefix('#') {
        let n = match c.strip_prefix(['x', 'X']) {
            Some(h) => u32::from_str_radix(h, 16).ok()?,
            None => c.parse().ok()?,
        };
        return char::from_u32(n).filter(|&c| c != '\0');
    }
    Some(match meno {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{A0}',
        "lrm" => '\u{200E}',
        "rlm" => '\u{200F}',
        "shy" => '\u{AD}',
        "hellip" => '…',
        "ndash" => '–',
        "mdash" => '—',
        _ => return None,
    })
}

/// Nahradí znakové odkazy `&…;` v texte.
pub(crate) fn odkazy(t: &str) -> String {
    if !t.contains('&') {
        return t.to_string();
    }
    let mut v = String::with_capacity(t.len());
    let mut zvysok = t;
    while let Some(i) = zvysok.find('&') {
        v.push_str(&zvysok[..i]);
        let za = &zvysok[i + 1..];
        match za.find(';').filter(|&j| j <= 10).and_then(|j| Some((j, znakovy_odkaz(&za[..j])?))) {
            Some((j, c)) => {
                v.push(c);
                zvysok = &za[j + 1..];
            }
            None => {
                v.push('&');
                zvysok = za;
            }
        }
    }
    v.push_str(zvysok);
    v
}

/// Farba z mena alebo `#RRGGBB` / `#RGB` (HTML; SRT `<font color>`), `0xRRGGBBFF`.
pub(crate) fn farba_html(t: &str) -> Option<u32> {
    let t = t.trim().trim_matches(['"', '\'']);
    if let Some(h) = t.strip_prefix('#') {
        let h = match h.len() {
            3 => h.chars().flat_map(|c| [c, c]).collect::<String>(),
            6 => h.to_string(),
            _ => return None,
        };
        return u32::from_str_radix(&h, 16).ok().map(|x| (x << 8) | 0xFF);
    }
    let rgb = match t.to_ascii_lowercase().as_str() {
        "white" => 0xFFFFFF,
        "black" => 0x000000,
        "red" => 0xFF0000,
        "lime" => 0x00FF00,
        "green" => 0x008000,
        "blue" => 0x0000FF,
        "yellow" => 0xFFFF00,
        "cyan" | "aqua" => 0x00FFFF,
        "magenta" | "fuchsia" => 0xFF00FF,
        "gray" | "grey" => 0x808080,
        "silver" => 0xC0C0C0,
        "orange" => 0xFFA500,
        _ => return None,
    };
    Some((rgb << 8) | 0xFF)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozpoznanie() {
        assert_eq!(
            rozpoznaj(b"\xEF\xBB\xBFWEBVTT\n\n00:01.000 --> 00:02.000\nA"),
            Some(FormatTitulkov::WebVtt)
        );
        assert_eq!(rozpoznaj(b"1\n00:00:01,000 --> 00:00:02,000\nA\n"), Some(FormatTitulkov::Srt));
        assert_eq!(rozpoznaj(b"[Script Info]\nScriptType: v4.00+\n"), Some(FormatTitulkov::Ass));
        assert_eq!(rozpoznaj(b"[Script Info]\n[V4 Styles]\n"), Some(FormatTitulkov::Ssa));
        assert_eq!(rozpoznaj(b"WEBVTTX\n"), None);
        assert!(rozober(b"nic").is_err());
    }

    #[test]
    fn odkazy_a_farby() {
        assert_eq!(odkazy("a &amp; b &lt;i&gt; &#x41;&#66; &nbsp;&nic; & ;"), "a & b <i> AB \u{A0}&nic; & ;");
        assert_eq!(farba_html("#ff8000"), Some(0xFF8000FF));
        assert_eq!(farba_html("\"#0f0\""), Some(0x00FF00FF));
        assert_eq!(farba_html("Yellow"), Some(0xFFFF00FF));
        assert_eq!(farba_html("#12345"), None);
    }

    fn t(od: i64, po: i64, text: &str) -> Titulok {
        Titulok {
            od_ns: od,
            do_ns: po,
            riadky: vec![vec![Usek { text: text.into(), format: Format::default() }]],
            poloha: Poloha::Predvolena,
            id: None,
        }
    }

    /// Poškodené a orezané súbory všetkých formátov: nikdy pád, hľadanie v čase funguje.
    #[test]
    fn poskodene_subory_nikdy_pad() {
        let vzory: [&[u8]; 3] = [
            b"WEBVTT\n\n1\n00:00:01.000 --> 00:00:02.000 line:-1 position:50%,center\n<v A><b>x</b> &amp; <c.a>y</c>\n\n\
              00:03.000 --> 00:04.000\n<ruby>z<rt>w</rt></ruby>\n",
            b"1\n00:00:01,000 --> 00:00:02,000\n{\\an8}<i>a</i> <font color=\"#ff0000\">b</font>\n\n2\n00:00:03,000 --> \
              00:00:04,000\nc\n",
            b"[Script Info]\nPlayResX: 640\n[V4+ Styles]\nFormat: Name, Fontsize, PrimaryColour, Alignment\n\
              Style: Default,20,&H00FFFFFF,2\n[Events]\nFormat: Layer, Start, End, Style, Text\n\
              Dialogue: 0,0:00:01.00,0:00:02.00,Default,{\\pos(1,2)\\fad(1,2)\\c&HFF&\\t(\\fs9)}a\\Nb\n",
        ];
        let mut x = 0x1234_5678_9ABC_DEF0u64;
        let mut nahoda = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as usize
        };
        for vzor in vzory {
            assert!(!rozober(vzor).unwrap().udalosti.is_empty());
            for _ in 0..3000 {
                let mut d = vzor.to_vec();
                for _ in 0..1 + nahoda(6) {
                    let i = nahoda(d.len());
                    match nahoda(4) {
                        0 => d[i] = nahoda(256) as u8,
                        1 => d.truncate(i),
                        2 => d.insert(i, b"<{\\}>:,.-\n&;%"[nahoda(13)]),
                        _ => {
                            if i < d.len() {
                                d.remove(i);
                            }
                        }
                    }
                    if d.is_empty() {
                        break;
                    }
                }
                for f in [vtt::rozober, srt::rozober, ass::rozober] {
                    if let Ok(t) = f(&d) {
                        for u in &t.udalosti {
                            let _ = t.v_case(u.od_ns).count() + u.text().len();
                        }
                        let _ = t.dalsia_zmena(0);
                    }
                }
            }
        }
    }

    #[test]
    fn hladanie_v_case() {
        let mut s = Titulky::nove(FormatTitulkov::Srt);
        for u in [t(10, 20, "b"), t(0, 100, "dlhá"), t(15, 16, "c"), t(30, 40, "d"), t(5, 5, "prázdna")] {
            s.pridaj(u).unwrap();
        }
        let s = s.dokonci();
        let v = |x| s.v_case(x).map(|u| u.text()).collect::<Vec<_>>();
        assert_eq!(v(0), ["dlhá"]);
        assert_eq!(v(15), ["dlhá", "b", "c"]);
        assert_eq!(v(16), ["dlhá", "b"]);
        assert_eq!(v(35), ["dlhá", "d"]);
        assert_eq!(v(100), Vec::<String>::new());
        assert_eq!(s.dalsia_zmena(0), Some(10));
        assert_eq!(s.dalsia_zmena(15), Some(16));
        assert_eq!(s.dalsia_zmena(40), Some(100));
        assert_eq!(s.dalsia_zmena(100), None);
        assert_eq!(s.udalosti.len(), 4, "prázdna udalosť sa zahodí");
    }
}
