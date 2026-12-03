//! **ASS a SSA** (*Sub Station Alpha v4.00+ Script Format* – verejný opis formátu): oddiely `[Script Info]`
//! (`PlayResX`, `PlayResY`, `WrapStyle`, `ScaledBorderAndShadow`), `[V4+ Styles]` / `[V4 Styles]` (štýly podľa
//! riadku `Format:`) a `[Events]` (riadky `Dialogue:` podľa `Format:`; `Comment:` sa vynechá). Časy `H:MM:SS.cc`,
//! farby `&HAABBGGRR` (alfa 00 = nepriehľadná) a v SSA aj desiatkové.
//!
//! Značky v texte (`{\…}`) – podmnožina, ktorú vykresľovač C (S3-4) potrebuje: `\b`, `\i`, `\u`, `\s`, `\c`/`\1c`,
//! `\3c`, `\4c`, `\alpha`, `\1a`, `\3a`, `\4a`, `\fs`, `\fn`, `\r`, `\an`, `\a` (SSA), `\pos`, `\move`, `\fad`,
//! `\fade`, `\p` (kreslenie sa vynechá); `\N` nový riadok, `\n` (pri `WrapStyle: 2`), `\h` pevná medzera. Ostatné
//! značky (animácie `\t`, rotácie, orezanie …) sa ignorujú – text ostáva.
//!
//! Matroska (`S_TEXT/ASS`, `S_TEXT/SSA`): hlavička je v `CodecPrivate`, paket má polia `ReadOrder, Layer, Style,
//! Name, MarginL, MarginR, MarginV, Effect, Text` – [`HlavickaAss::udalost_matroska`].

use super::vtt::pridaj_text;
use super::{Format, FormatTitulkov, Poloha, Titulky, Titulok, Usek, text_suboru};
use orchidea_jadro::{Chyba, Vysledok};

/// Štýl (`Style:`).
#[derive(Debug, Clone, PartialEq)]
pub struct StylAss {
    pub meno: String,
    pub pismo: String,
    pub velkost: f32,
    /// farby `0xRRGGBBAA`: písmo, druhá (karaoke), obrys, pozadie/tieň
    pub farba: u32,
    pub farba_druha: u32,
    pub farba_obrysu: u32,
    pub farba_pozadia: u32,
    pub tucne: bool,
    pub kurziva: bool,
    pub podciarknute: bool,
    pub preciarknute: bool,
    /// mierka v percentách
    pub mierka_x: f32,
    pub mierka_y: f32,
    pub rozostup: f32,
    /// otočenie v stupňoch
    pub uhol: f32,
    /// 1 = obrys a tieň, 3 = nepriehľadný obdĺžnik
    pub typ_okraja: u8,
    pub obrys: f32,
    pub tien: f32,
    /// zarovnanie podľa číselnice (1–9; 2 = dole v strede)
    pub zarovnanie: u8,
    pub okraj_vlavo: i32,
    pub okraj_vpravo: i32,
    pub okraj_zvisly: i32,
}

impl Default for StylAss {
    fn default() -> Self {
        StylAss {
            meno: "Default".into(),
            pismo: "Arial".into(),
            velkost: 20.0,
            farba: 0xFFFF_FFFF,
            farba_druha: 0xFF00_00FF,
            farba_obrysu: 0x0000_00FF,
            farba_pozadia: 0x0000_00FF,
            tucne: false,
            kurziva: false,
            podciarknute: false,
            preciarknute: false,
            mierka_x: 100.0,
            mierka_y: 100.0,
            rozostup: 0.0,
            uhol: 0.0,
            typ_okraja: 1,
            obrys: 2.0,
            tien: 2.0,
            zarovnanie: 2,
            okraj_vlavo: 10,
            okraj_vpravo: 10,
            okraj_zvisly: 10,
        }
    }
}

impl StylAss {
    /// Formát textu podľa štýlu (východisko pre značky).
    pub fn format(&self) -> Format {
        Format {
            tucne: self.tucne,
            kurziva: self.kurziva,
            podciarknute: self.podciarknute,
            preciarknute: self.preciarknute,
            farba: Some(self.farba),
            farba_obrysu: Some(self.farba_obrysu),
            farba_tiena: Some(self.farba_pozadia),
            velkost: Some(self.velkost),
            pismo: Some(self.pismo.clone()),
            ..Format::default()
        }
    }
}

/// Pohyb `\move(x1,y1,x2,y2[,t1,t2])` – súradnice skriptu, časy v ms od začiatku udalosti (0, 0 = celá doba).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pohyb {
    pub od: (f32, f32),
    pub do_: (f32, f32),
    pub cas_ms: (i32, i32),
}

/// Poloha udalosti ASS (aj `{\anN}` zo SRT).
#[derive(Debug, Clone, PartialEq)]
pub struct PolohaAss {
    /// číselnica 1–9 (7 8 9 hore, 4 5 6 stred, 1 2 3 dole)
    pub zarovnanie: u8,
    /// meno štýlu udalosti
    pub styl: Option<String>,
    /// vrstva – vyššia sa kreslí navrch
    pub vrstva: i32,
    /// okraje vľavo, vpravo, zvislý (udalosť alebo štýl) v súradniciach skriptu
    pub okraje: (i32, i32, i32),
    /// `\pos(x,y)` – bod podľa zarovnania v súradniciach skriptu
    pub bod: Option<(f32, f32)>,
    pub pohyb: Option<Pohyb>,
    /// `\fad(dnu, von)` v ms
    pub prechod: Option<(u32, u32)>,
    /// pole `Effect` (Banner, Scroll …) – surové
    pub efekt: Option<String>,
}

impl Default for PolohaAss {
    fn default() -> Self {
        PolohaAss {
            zarovnanie: 2,
            styl: None,
            vrstva: 0,
            okraje: (0, 0, 0),
            bod: None,
            pohyb: None,
            prechod: None,
            efekt: None,
        }
    }
}

/// Hlavička skriptu: rozlíšenie, štýly, zalamovanie, poradie polí udalostí.
#[derive(Debug, Clone, PartialEq)]
pub struct HlavickaAss {
    /// `PlayResX`, `PlayResY` – súradnice skriptu (bez nich 384 × 288)
    pub rozlisenie: (u32, u32),
    pub styly: Vec<StylAss>,
    /// `WrapStyle` 0–3 (2 = bez zalamovania, `\n` je nový riadok)
    pub zalamovanie: u8,
    /// `ScaledBorderAndShadow: yes` – obrys a tieň sa škálujú s rozlíšením
    pub mierka_okraja: bool,
    pub ssa: bool,
    format_udalosti: Vec<String>,
}

impl Default for HlavickaAss {
    fn default() -> Self {
        HlavickaAss {
            rozlisenie: (384, 288),
            styly: Vec::new(),
            zalamovanie: 0,
            mierka_okraja: false,
            ssa: false,
            format_udalosti: Vec::new(),
        }
    }
}

/// Čas `H:MM:SS.cc` v ns.
pub fn cas(t: &str) -> Option<i64> {
    let t = t.trim();
    let (hms, cc) = t.split_once('.')?;
    let mut c = hms.split(':');
    let (h, m, s) = (c.next()?, c.next()?, c.next()?);
    if c.next().is_some() || cc.is_empty() || cc.len() > 3 {
        return None;
    }
    let n = |x: &str| -> Option<i64> {
        (!x.is_empty() && x.len() <= 9 && x.bytes().all(|b| b.is_ascii_digit())).then(|| x.parse().ok())?
    };
    let (h, m, s) = (n(h)?, n(m)?, n(s)?);
    // stotiny (2 číslice), tolerancia 1 a 3 číslic
    let ms = match cc.len() {
        1 => n(cc)? * 100,
        2 => n(cc)? * 10,
        _ => n(cc)?,
    };
    if m > 59 || s > 59 {
        return None;
    }
    super::ns_z(h, m, s, ms)
}

/// Farba ASS (`&HAABBGGRR&`, `&HBBGGRR`, desiatkovo v SSA) → (`0xRRGGBB`, alfa ASS ak bola).
fn farba_ass(t: &str) -> Option<(u32, Option<u8>)> {
    let t = t.trim().trim_end_matches('&');
    let (v, hex) = match t.strip_prefix("&H").or_else(|| t.strip_prefix("&h")).or_else(|| t.strip_prefix('H'))
    {
        Some(h) => (h, true),
        None => (t, false),
    };
    if v.is_empty() || v.len() > 10 {
        return None;
    }
    let x = if hex { u64::from_str_radix(v, 16).ok()? } else { v.parse::<i64>().ok()? as u64 } as u32;
    let rgb = ((x & 0xFF) << 16) | (x & 0xFF00) | ((x >> 16) & 0xFF);
    let alfa = (hex && v.len() > 6 || !hex && x > 0xFF_FFFF).then_some((x >> 24) as u8);
    Some((rgb, alfa))
}

/// `0xRRGGBBAA` z farby ASS (alfa ASS 0 = nepriehľadná → AA 0xFF).
fn rgba(rgb: u32, alfa_ass: u8) -> u32 {
    (rgb << 8) | u32::from(255 - alfa_ass)
}

fn s_farbou(povodna: Option<u32>, t: &str) -> Option<u32> {
    let (rgb, a) = farba_ass(t)?;
    let alfa = a.unwrap_or_else(|| 255 - povodna.map_or(0xFF, |p| (p & 0xFF) as u8));
    Some(rgba(rgb, alfa))
}

fn s_alfou(povodna: Option<u32>, t: &str) -> Option<u32> {
    let t = t
        .trim()
        .trim_start_matches("&H")
        .trim_start_matches("&h")
        .trim_start_matches('H')
        .trim_end_matches('&');
    let a = u8::from_str_radix(t.get(t.len().saturating_sub(2)..)?, 16).ok()?;
    Some((povodna.unwrap_or(0xFFFF_FFFF) & 0xFFFF_FF00) | u32::from(255 - a))
}

/// Zarovnanie SSA (`\a`, štýly v4.00): 1–3 dole, +4 hore, +8 stred → číselnica.
fn zarovnanie_ssa(a: i32) -> Option<u8> {
    Some(match a {
        1..=3 => a as u8,
        5..=7 => (a + 2) as u8,
        9..=11 => (a - 5) as u8,
        _ => return None,
    })
}

fn bool_ass(t: &str) -> bool {
    t.trim().parse::<i32>().is_ok_and(|v| v != 0)
}

fn cislo_f(t: &str) -> Option<f32> {
    t.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

/// Čísla v zátvorkách `(a,b,…)`.
fn argumenty(t: &str) -> Vec<f32> {
    let Some(z) = t.strip_prefix('(') else { return Vec::new() };
    z.trim_end_matches(')').split(',').filter_map(cislo_f).take(8).collect()
}

/// Značky jedného bloku `{…}` – bez úvodnej `\`, zátvorky (aj vnorené `\t(…\fs40)`) ostávajú pri značke.
fn znacky_bloku(b: &str) -> Vec<&str> {
    let bajty = b.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while i < bajty.len() {
        if bajty[i] != b'\\' {
            i += 1;
            continue;
        }
        let zaciatok = i + 1;
        let mut j = zaciatok;
        let mut hlbka = 0usize;
        while j < bajty.len() {
            match bajty[j] {
                b'(' => hlbka += 1,
                b')' => hlbka = hlbka.saturating_sub(1),
                b'\\' if hlbka == 0 => break,
                _ => {}
            }
            j += 1;
        }
        if v.len() < 256 {
            v.push(&b[zaciatok..j]);
        }
        i = j;
    }
    v
}

impl HlavickaAss {
    /// Štýl podľa mena (presne, bez ohľadu na veľkosť písmen, bez úvodnej `*`), inak prvý `Default`, inak
    /// predvolený.
    pub fn styl(&self, meno: &str) -> StylAss {
        let m = meno.trim().trim_start_matches('*');
        self.styly
            .iter()
            .find(|s| s.meno == m)
            .or_else(|| self.styly.iter().find(|s| s.meno.eq_ignore_ascii_case(m)))
            .or_else(|| self.styly.iter().find(|s| s.meno.eq_ignore_ascii_case("Default")))
            .cloned()
            .unwrap_or_default()
    }

    /// Štýl z riadku `Style:` podľa poradia polí `format`.
    fn rozober_styl(&self, format: &[String], hodnoty: &str) -> StylAss {
        let mut s = StylAss::default();
        let casti: Vec<&str> = hodnoty.splitn(format.len().max(1), ',').collect();
        for (meno, h) in format.iter().zip(casti) {
            let h = h.trim();
            match meno.as_str() {
                "name" => s.meno = h.chars().take(128).collect(),
                "fontname" => s.pismo = h.chars().take(128).collect(),
                "fontsize" => s.velkost = cislo_f(h).unwrap_or(s.velkost),
                "primarycolour" | "primarycolor" => s.farba = s_farbou(Some(s.farba), h).unwrap_or(s.farba),
                "secondarycolour" | "secondarycolor" => {
                    s.farba_druha = s_farbou(Some(s.farba_druha), h).unwrap_or(s.farba_druha)
                }
                "outlinecolour" | "outlinecolor" | "tertiarycolour" => {
                    s.farba_obrysu = s_farbou(Some(s.farba_obrysu), h).unwrap_or(s.farba_obrysu)
                }
                "backcolour" | "backcolor" => {
                    s.farba_pozadia = s_farbou(Some(s.farba_pozadia), h).unwrap_or(s.farba_pozadia)
                }
                "bold" => s.tucne = bool_ass(h),
                "italic" => s.kurziva = bool_ass(h),
                "underline" => s.podciarknute = bool_ass(h),
                "strikeout" => s.preciarknute = bool_ass(h),
                "scalex" => s.mierka_x = cislo_f(h).unwrap_or(100.0),
                "scaley" => s.mierka_y = cislo_f(h).unwrap_or(100.0),
                "spacing" => s.rozostup = cislo_f(h).unwrap_or(0.0),
                "angle" => s.uhol = cislo_f(h).unwrap_or(0.0),
                "borderstyle" => s.typ_okraja = h.parse().unwrap_or(1),
                "outline" => s.obrys = cislo_f(h).unwrap_or(s.obrys),
                "shadow" => s.tien = cislo_f(h).unwrap_or(s.tien),
                "alignment" => {
                    let a: i32 = h.parse().unwrap_or(2);
                    s.zarovnanie = if self.ssa { zarovnanie_ssa(a) } else { u8::try_from(a).ok() }
                        .filter(|a| (1..=9).contains(a))
                        .unwrap_or(2);
                }
                "marginl" => s.okraj_vlavo = h.parse().unwrap_or(s.okraj_vlavo),
                "marginr" => s.okraj_vpravo = h.parse().unwrap_or(s.okraj_vpravo),
                "marginv" => s.okraj_zvisly = h.parse().unwrap_or(s.okraj_zvisly),
                _ => {}
            }
        }
        s
    }

    /// Udalosť z polí (podľa mien) – spoločné pre súbor aj Matrosku.
    fn udalost(&self, polia: &[(&str, &str)], od_ns: i64, do_ns: i64) -> Titulok {
        let pole = |m: &str| polia.iter().find(|(k, _)| *k == m).map(|(_, v)| *v);
        let styl = self.styl(pole("style").unwrap_or("Default"));
        let okraj = |m: &str, z: i32| {
            pole(m).and_then(|v| v.trim().parse::<i32>().ok()).filter(|&v| v != 0).unwrap_or(z)
        };
        let mut p = PolohaAss {
            zarovnanie: styl.zarovnanie,
            styl: Some(styl.meno.clone()),
            vrstva: pole("layer").and_then(|v| v.trim().parse().ok()).unwrap_or(0),
            okraje: (
                okraj("marginl", styl.okraj_vlavo),
                okraj("marginr", styl.okraj_vpravo),
                okraj("marginv", styl.okraj_zvisly),
            ),
            efekt: pole("effect")
                .map(str::trim)
                .filter(|e| !e.is_empty())
                .map(|e| e.chars().take(128).collect()),
            ..PolohaAss::default()
        };
        let riadky = self.text(pole("text").unwrap_or_default(), &styl, &mut p);
        Titulok {
            od_ns,
            do_ns,
            riadky,
            poloha: Poloha::Ass(p),
            id: pole("name").map(str::trim).filter(|n| !n.is_empty()).map(|n| n.chars().take(64).collect()),
        }
    }

    /// Text udalosti so značkami → riadky; značky polohy idú do `p`.
    fn text(&self, t: &str, styl: &StylAss, p: &mut PolohaAss) -> Vec<Vec<Usek>> {
        let mut riadky: Vec<Vec<Usek>> = vec![Vec::new()];
        let mut f = styl.format();
        let mut kreslenie = false;
        let mut an = false;
        let mut zvysok = t;
        while !zvysok.is_empty() {
            let (text, blok) = match zvysok.find('{') {
                Some(i) => match zvysok[i..].find('}') {
                    Some(j) => (&zvysok[..i], Some(&zvysok[i + 1..i + j])),
                    None => (zvysok, None),
                },
                None => (zvysok, None),
            };
            if !kreslenie && !text.is_empty() {
                let novy = if self.zalamovanie == 2 { "\n" } else { " " };
                let text = text.replace("\\N", "\n").replace("\\n", novy).replace("\\h", "\u{A0}");
                pridaj_text(&mut riadky, &text, &f);
            }
            let Some(b) = blok else { break };
            zvysok = &zvysok[text.len() + b.len() + 2..];
            for z in znacky_bloku(b) {
                self.znacka(z, styl, &mut f, p, &mut kreslenie, &mut an);
            }
        }
        while riadky.len() > 1 && riadky.last().is_some_and(Vec::is_empty) {
            riadky.pop();
        }
        riadky
    }

    fn znacka(
        &self,
        z: &str,
        styl: &StylAss,
        f: &mut Format,
        p: &mut PolohaAss,
        kreslenie: &mut bool,
        an: &mut bool,
    ) {
        // dlhšie mená skôr ako ich predpony (fscx pred fs, alpha pred a, an pred a, bord pred b …)
        const MENA: [&str; 38] = [
            "alpha", "iclip", "xbord", "ybord", "xshad", "yshad", "blur", "bord", "clip", "fade", "fscx",
            "fscy", "move", "shad", "pbo", "fad", "fax", "fay", "fsp", "frx", "fry", "frz", "org", "pos",
            "1c", "2c", "3c", "4c", "1a", "2a", "3a", "4a", "an", "be", "fn", "fs", "fr", "fe",
        ];
        let (meno, h) = match MENA.iter().find(|m| z.starts_with(**m)) {
            Some(m) => (*m, &z[m.len()..]),
            None => {
                let n = z.chars().next().map_or(0, char::len_utf8);
                (&z[..n], &z[n..])
            }
        };
        match meno {
            "b" => {
                f.tucne =
                    h.trim().parse::<i32>().is_ok_and(|v| v == 1 || v >= 600) || (h.is_empty() && styl.tucne)
            }
            "i" => f.kurziva = if h.is_empty() { styl.kurziva } else { bool_ass(h) },
            "u" => f.podciarknute = if h.is_empty() { styl.podciarknute } else { bool_ass(h) },
            "s" => f.preciarknute = if h.is_empty() { styl.preciarknute } else { bool_ass(h) },
            "c" | "1c" => f.farba = s_farbou(f.farba, h).or(Some(styl.farba)),
            "3c" => f.farba_obrysu = s_farbou(f.farba_obrysu, h).or(Some(styl.farba_obrysu)),
            "4c" => f.farba_tiena = s_farbou(f.farba_tiena, h).or(Some(styl.farba_pozadia)),
            "alpha" => {
                f.farba = s_alfou(f.farba, h);
                f.farba_obrysu = s_alfou(f.farba_obrysu, h);
                f.farba_tiena = s_alfou(f.farba_tiena, h);
            }
            "1a" => f.farba = s_alfou(f.farba, h),
            "3a" => f.farba_obrysu = s_alfou(f.farba_obrysu, h),
            "4a" => f.farba_tiena = s_alfou(f.farba_tiena, h),
            "fs" => f.velkost = cislo_f(h).filter(|v| *v > 0.0).or(Some(styl.velkost)),
            "fn" => {
                f.pismo = Some(if h.trim().is_empty() {
                    styl.pismo.clone()
                } else {
                    h.trim().chars().take(128).collect()
                })
            }
            "r" => {
                let s = if h.trim().is_empty() { styl.clone() } else { self.styl(h) };
                *f = s.format();
            }
            // zarovnanie platí prvé v udalosti
            "an" if !*an => {
                if let Some(a) = h.trim().parse::<u8>().ok().filter(|a| (1..=9).contains(a)) {
                    p.zarovnanie = a;
                    *an = true;
                }
            }
            "a" if !*an => {
                if let Some(a) = h.trim().parse::<i32>().ok().and_then(zarovnanie_ssa) {
                    p.zarovnanie = a;
                    *an = true;
                }
            }
            "pos" if p.bod.is_none() && p.pohyb.is_none() => {
                if let [x, y] = argumenty(h)[..] {
                    p.bod = Some((x, y));
                }
            }
            "move" if p.bod.is_none() && p.pohyb.is_none() => {
                let a = argumenty(h);
                if a.len() == 4 || a.len() == 6 {
                    let t = if a.len() == 6 { (a[4] as i32, a[5] as i32) } else { (0, 0) };
                    p.pohyb = Some(Pohyb { od: (a[0], a[1]), do_: (a[2], a[3]), cas_ms: t });
                }
            }
            "fad" => {
                if let [a, b] = argumenty(h)[..] {
                    p.prechod = Some((a.max(0.0) as u32, b.max(0.0) as u32));
                }
            }
            "fade" => {
                // \fade(a1,a2,a3,t1,t2,t3,t4) – priblíženie: dnu t2−t1, von t4−t3
                if let [_, _, _, t1, t2, t3, t4] = argumenty(h)[..] {
                    p.prechod = Some(((t2 - t1).max(0.0) as u32, (t4 - t3).max(0.0) as u32));
                }
            }
            "p" => *kreslenie = h.trim().parse::<i32>().is_ok_and(|v| v > 0),
            _ => {}
        }
    }

    /// Udalosť z paketu Matrosky (`ReadOrder, Layer, Style, Name, MarginL, MarginR, MarginV, Effect, Text`).
    pub fn udalost_matroska(&self, data: &str, od_ns: i64, do_ns: i64) -> Titulok {
        const POLIA: [&str; 9] =
            ["readorder", "layer", "style", "name", "marginl", "marginr", "marginv", "effect", "text"];
        let casti: Vec<&str> = data.splitn(POLIA.len(), ',').collect();
        let polia: Vec<(&str, &str)> = POLIA.iter().copied().zip(casti).collect();
        self.udalost(&polia, od_ns, do_ns)
    }
}

/// Predvolené poradie polí udalosti (ASS v4.00+; SSA má `Marked` namiesto `Layer`).
const FORMAT_UDALOSTI: [&str; 10] =
    ["layer", "start", "end", "style", "name", "marginl", "marginr", "marginv", "effect", "text"];

fn format_riadok(t: &str) -> Vec<String> {
    t.split(',').map(|m| m.trim().to_ascii_lowercase()).filter(|m| !m.is_empty()).take(32).collect()
}

/// Hlavička zo začiatku súboru alebo z `CodecPrivate` Matrosky.
pub fn rozober_hlavicku(t: &str) -> HlavickaAss {
    let mut h = HlavickaAss::default();
    let mut oddiel = String::new();
    let mut format_stylu: Vec<String> = Vec::new();
    let mut rx = None;
    let mut ry = None;
    for r in t.lines() {
        let r = r.trim();
        if r.starts_with('[') && r.ends_with(']') {
            oddiel = r.to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = r.split_once(':') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match oddiel.as_str() {
            "[script info]" => match k.to_ascii_lowercase().as_str() {
                "playresx" => rx = v.parse::<u32>().ok().filter(|&x| x > 0 && x <= 16384),
                "playresy" => ry = v.parse::<u32>().ok().filter(|&x| x > 0 && x <= 16384),
                "wrapstyle" => h.zalamovanie = v.parse().unwrap_or(0).min(3),
                "scaledborderandshadow" => h.mierka_okraja = v.eq_ignore_ascii_case("yes"),
                "scripttype" => h.ssa = v.eq_ignore_ascii_case("v4.00"),
                _ => {}
            },
            "[v4+ styles]" | "[v4 styles]" | "[v4 styles+]" => {
                h.ssa |= oddiel == "[v4 styles]";
                match k {
                    "Format" => format_stylu = format_riadok(v),
                    "Style" if h.styly.len() < 1024 => {
                        if format_stylu.is_empty() {
                            format_stylu = format_riadok(if h.ssa {
                                "Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding"
                            } else {
                                "Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding"
                            });
                        }
                        let s = h.rozober_styl(&format_stylu, v);
                        h.styly.push(s);
                    }
                    _ => {}
                }
            }
            "[events]" if k == "Format" => h.format_udalosti = format_riadok(v),
            _ => {}
        }
    }
    // chýba jedno z rozlíšení: dopočíta sa pomerom 4 : 3 (ako bežné vykresľovače), inak 384 × 288
    h.rozlisenie = match (rx, ry) {
        (Some(x), Some(y)) => (x, y),
        (Some(x), None) => (x, if x == 1280 { 1024 } else { x * 3 / 4 }),
        (None, Some(y)) => (if y == 1024 { 1280 } else { y * 4 / 3 }, y),
        (None, None) => (384, 288),
    };
    h
}

/// Rozloží súbor ASS alebo SSA.
pub fn rozober(bajty: &[u8]) -> Vysledok<Titulky> {
    let mut odchylky = Vec::new();
    let text = text_suboru(bajty, &mut odchylky)?;
    if !text.contains("[Events]") && !text.contains("[events]") {
        return Err(Chyba::PoskodeneData("ASS: súbor nemá oddiel [Events]".into()));
    }
    let h = rozober_hlavicku(&text);
    let mut s = Titulky::nove(if h.ssa { FormatTitulkov::Ssa } else { FormatTitulkov::Ass });
    s.odchylky = odchylky;
    let format: Vec<String> = if h.format_udalosti.is_empty() {
        FORMAT_UDALOSTI
            .iter()
            .map(|m| if h.ssa && *m == "layer" { "marked".into() } else { m.to_string() })
            .collect()
    } else {
        h.format_udalosti.clone()
    };
    let mut v_udalostiach = false;
    for r in text.lines() {
        let r = r.trim_start();
        if r.starts_with('[') {
            v_udalostiach = r.trim_end().eq_ignore_ascii_case("[events]");
            continue;
        }
        let Some(hodnoty) = r.strip_prefix("Dialogue:").filter(|_| v_udalostiach) else { continue };
        let casti: Vec<&str> = hodnoty.splitn(format.len().max(1), ',').collect();
        let polia: Vec<(&str, &str)> = format.iter().map(String::as_str).zip(casti).collect();
        let pole = |m: &str| polia.iter().find(|(k, _)| *k == m).map(|(_, v)| *v);
        let (Some(od), Some(po)) = (pole("start").and_then(cas), pole("end").and_then(cas)) else {
            s.odchylky.push(format!("ASS: udalosť s neplatným časom preskočená ({:.40})", hodnoty.trim()));
            continue;
        };
        s.pridaj(h.udalost(&polia, od, po))?;
    }
    s.ass = Some(h);
    Ok(s.dokonci())
}

#[cfg(test)]
mod skusky {
    use super::*;

    const SUBOR: &str = "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\nWrapStyle: 0\n\
        ScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, \
        OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, \
        Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
        Style: Default,Arial,48,&H00FFFFFF,&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,3,1,2,20,20,40,1\n\
        Style: Hore,Verdana,40,&H0000FFFF,&H000000FF,&H00101010,&H00000000,-1,-1,0,0,100,100,0,0,1,2,0,8,10,10,10,1\n\n\
        [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
        Dialogue: 0,0:00:01.00,0:00:03.50,Default,Ján,0,0,0,,Prvý\\Nriadok, s čiarkou\n\
        Comment: 0,0:00:02.00,0:00:03.00,Default,,0,0,0,,komentár\n\
        Dialogue: 1,0:00:04.00,0:00:06.00,Hore,,0,0,55,,{\\an7\\pos(100,200)\\fad(200,300)}Hore {\\b1\\c&H0000FF&}červené{\\r} späť\n\
        Dialogue: 0,0:00:07.00,0:00:08.00,neznámy,,0,0,0,,{\\p1}m 0 0 l 10 10{\\p0}text\\hza{\\1a&H80&}polo\n\
        Dialogue: 0,zlý čas,0:00:09.00,Default,,0,0,0,,x\n";

    #[test]
    fn casy_a_farby() {
        assert_eq!(cas("0:00:01.50"), Some(1_500_000_000));
        assert_eq!(cas("1:02:03.04"), Some(3_723_040_000_000));
        assert_eq!(cas("0:61:00.00"), None);
        assert_eq!(cas("999999999:00:00.00"), None, "pretečenie");
        assert_eq!(farba_ass("&H00FF8000&"), Some((0x0080FF, Some(0))));
        assert_eq!(farba_ass("&H0000FF&"), Some((0xFF0000, None)));
        assert_eq!(farba_ass("16777215"), Some((0xFFFFFF, None)));
        assert_eq!(rgba(0xFF0000, 0x80), 0xFF00_007F);
        assert_eq!(zarovnanie_ssa(6), Some(8));
        assert_eq!(zarovnanie_ssa(10), Some(5));
        assert_eq!(
            znacky_bloku("\\an8\\t(0,500,\\fs40\\c&HFF&)\\pos(1,2)"),
            ["an8", "t(0,500,\\fs40\\c&HFF&)", "pos(1,2)"]
        );
    }

    #[test]
    fn subor_ass() {
        let s = rozober(SUBOR.as_bytes()).unwrap();
        assert_eq!(s.format, FormatTitulkov::Ass);
        let h = s.ass.as_ref().unwrap();
        assert_eq!(h.rozlisenie, (1920, 1080));
        assert!(h.mierka_okraja);
        assert_eq!(h.styly.len(), 2);
        assert_eq!(h.styly[0].farba_pozadia, 0x0000_007F);
        assert!(h.styly[1].tucne && h.styly[1].kurziva);
        assert_eq!(h.styly[1].farba, 0xFFFF_00FF, "&H0000FFFF = žltá");
        assert_eq!(s.udalosti.len(), 3, "{:?}", s.odchylky);
        assert_eq!(s.odchylky.len(), 1);

        let a = &s.udalosti[0];
        assert_eq!(a.text(), "Prvý\nriadok, s čiarkou");
        assert_eq!(a.id.as_deref(), Some("Ján"));
        assert_eq!(a.riadky[0][0].format.velkost, Some(48.0));
        let Poloha::Ass(p) = &a.poloha else { panic!() };
        assert_eq!((p.zarovnanie, p.okraje), (2, (20, 20, 40)));

        let b = &s.udalosti[1];
        let Poloha::Ass(p) = &b.poloha else { panic!() };
        assert_eq!((p.zarovnanie, p.vrstva, p.okraje.2), (7, 1, 55));
        assert_eq!(p.bod, Some((100.0, 200.0)));
        assert_eq!(p.prechod, Some((200, 300)));
        assert_eq!(b.riadky[0].len(), 3);
        assert!(b.riadky[0][1].format.tucne);
        assert_eq!(b.riadky[0][1].format.farba, Some(0xFF00_00FF), "\\c&H0000FF& = červená, alfa štýlu");
        assert_eq!(b.riadky[0][2].format, h.styly[1].format(), "\\r vráti štýl udalosti");

        let c = &s.udalosti[2];
        assert_eq!(c.text(), "text\u{A0}zapolo", "kreslenie sa vynechá");
        assert_eq!(c.riadky[0][1].format.farba, Some(0xFFFF_FF7F));
        assert_eq!(c.riadky[0][0].format.pismo.as_deref(), Some("Arial"), "neznámy štýl → Default");
    }

    #[test]
    fn matroska_a_ssa() {
        let h = rozober_hlavicku(SUBOR);
        let t = h.udalost_matroska("12,2,Hore,Eva,0,0,0,,Ahoj{\\i1}svet", 5, 9);
        assert_eq!((t.od_ns, t.do_ns), (5, 9));
        assert_eq!(t.text(), "Ahojsvet");
        assert_eq!(t.id.as_deref(), Some("Eva"));
        assert!(matches!(&t.poloha, Poloha::Ass(p) if p.vrstva == 2 && p.zarovnanie == 8));
        let ssa = "[Script Info]\nScriptType: v4.00\n[V4 Styles]\nStyle: Default,Arial,20,16777215,65535,0,0,0,0,1,2,0,6,10,10,10,0,0\n\
                   [Events]\nDialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0000,0000,0000,,ssa\\ntext\n";
        let s = rozober(ssa.as_bytes()).unwrap();
        assert_eq!(s.format, FormatTitulkov::Ssa);
        assert_eq!(s.ass.as_ref().unwrap().styly[0].zarovnanie, 8, "SSA 6 = hore v strede");
        assert_eq!(s.ass.as_ref().unwrap().rozlisenie, (384, 288));
        assert_eq!(s.udalosti[0].text(), "ssa text", "\\n bez WrapStyle 2 = medzera");
        assert!(rozober(b"[Script Info]\n").is_err());
    }
}
