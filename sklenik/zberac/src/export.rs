//! Export zostáv zberača meraní (fáza 3 okna zberača) – **CSV, XLSX (Excel), DOCX (Word), HTML a PDF** vlastným
//! kódom, bez cudzích knižníc. Modul je nezávislý od Windows (vyskúšaný na Linuxe); okno zberača len zavolá
//! [`zostava_merani`] a [`Format::zapis`] (alebo naraz [`uloz_zostavu`]).
//!
//! Zostava ([`Zostava`]) má nadpis, podnadpis a časti: tabuľky (bunky s farbou pozadia a textu, tučné, kurzíva,
//! číslo pre tabuľkové programy), grafy (čiary alebo stĺpce, rady s farbou, vodorovné čiary – cieľ, strop) a odseky.
//!
//! Formáty a normy:
//! - **CSV** – RFC 4180 (úvodzovky, CRLF); pre slovenský Excel UTF-8 s BOM, oddeľovač `;` a desatinná čiarka.
//!   Každá tabuľka zvlášť (nadpis, hlavička, riadky, prázdny riadok); graf ako tabuľka svojich údajov.
//! - **XLSX** – Office Open XML (ECMA-376): SpreadsheetML v balíku ZIP (PKWARE APPNOTE, metóda 0 „uložené“,
//!   CRC-32). Každá tabuľka vlastný hárok, štýly buniek, čísla ako čísla, šírky stĺpcov podľa obsahu.
//! - **DOCX** – Office Open XML: WordprocessingML (nadpisy, odseky, tabuľky so štýlom buniek, číslo strany v päte);
//!   graf ako tabuľka údajov (najjednoduchšie spoľahlivé riešenie – v každom Worde rovnaké).
//! - **HTML** – jeden súbor, svetlý alebo tmavý vzhľad podľa `prefers-color-scheme`, grafy ako vložené SVG.
//! - **PDF** – PDF 1.7 (ISO 32000-1), strana A4: text je **kreslený ťahmi písma STONKA ako vektorové cesty**
//!   (úsečky a Bézierove krivky, zaoblené konce) – žiadne cudzie písmo, diakritika funguje všade.
//!
//! Príkaz: `orchidea-zberac --export <csv|xlsx|docx|html|pdf> <výstupný súbor> [--priecinok <MERANIA>]` – zostava
//! „Výsledky meraní“ z priečinka MERANIA ([`prikaz`]). Z priečinka MERANIA sa len číta.

// API pre okno zberača (tlačidlo „Exportovať…“) – mimo skúšok sa časť zatiaľ nepoužíva
#![cfg_attr(not(test), allow(dead_code))]

mod graf;
mod html;
mod kancelaria;
mod pdf;

use crate::prehlad;
use crate::zoznam::{self, Zariadenie};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- model zostavy

/// Farba (červená, zelená, modrá).
pub type Rgb = [u8; 3];

/// Bunka tabuľky.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bunka {
    /// Text bunky (HTML, PDF, DOCX; v CSV a XLSX, ak bunka nemá číslo). Nový riadok `\n` je zalomenie.
    pub text: String,
    pub farba_pozadia: Option<Rgb>,
    pub farba_textu: Option<Rgb>,
    pub tucne: bool,
    pub kurziva: bool,
    /// Číselná hodnota pre tabuľkové programy (XLSX, CSV) – v nich sa zapíše namiesto textu.
    pub cislo: Option<f64>,
}

impl Bunka {
    /// Bunka s textom.
    pub fn nova(text: impl Into<String>) -> Bunka {
        Bunka { text: text.into(), ..Bunka::default() }
    }

    /// Bunka s číslom: text je slovenský zápis čísla („40,8“).
    pub fn cislo(x: f64) -> Bunka {
        Bunka::s_cislom(x, cislo_sk(x))
    }

    /// Bunka s číslom a vlastným textom (napr. „40,8 °C“). Nekonečno ani NaN sa ako číslo nezapíše.
    pub fn s_cislom(x: f64, text: impl Into<String>) -> Bunka {
        Bunka { text: text.into(), cislo: x.is_finite().then_some(x), ..Bunka::default() }
    }

    pub fn pozadie(mut self, f: Rgb) -> Bunka {
        self.farba_pozadia = Some(f);
        self
    }

    pub fn farba(mut self, f: Rgb) -> Bunka {
        self.farba_textu = Some(f);
        self
    }

    pub fn tucna(mut self) -> Bunka {
        self.tucne = true;
        self
    }

    pub fn kurzivou(mut self) -> Bunka {
        self.kurziva = true;
        self
    }

    /// Je bunka číslom (zarovnanie doprava)?
    fn je_cislo(&self) -> bool {
        self.cislo.is_some()
    }
}

impl From<&str> for Bunka {
    fn from(t: &str) -> Bunka {
        Bunka::nova(t)
    }
}

impl From<String> for Bunka {
    fn from(t: String) -> Bunka {
        Bunka::nova(t)
    }
}

/// Druh grafu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhGrafu {
    /// Čiarový graf (vývoj v čase); chýbajúca hodnota čiaru preruší.
    Ciary,
    /// Stĺpcový graf (porovnanie); rady vedľa seba v skupine.
    Stlpce,
}

/// Rad údajov grafu – jedna hodnota na každý bod osi x (`None` = chýba).
#[derive(Debug, Clone, PartialEq)]
pub struct Rad {
    pub nazov: String,
    pub farba: Rgb,
    pub hodnoty: Vec<Option<f64>>,
}

/// Časť zostavy.
#[derive(Debug, Clone, PartialEq)]
pub enum Cast {
    Tabulka {
        nazov: String,
        hlavicka: Vec<String>,
        riadky: Vec<Vec<Bunka>>,
    },
    Graf {
        nazov: String,
        druh: DruhGrafu,
        os_x: Vec<String>,
        rady: Vec<Rad>,
        /// Jednotka osi y („°C“, „obr./s“).
        jednotka: String,
        /// Vodorovné čiary (hodnota, popis) – napr. cieľ a strop teploty.
        vodorovne_ciary: Vec<(f64, String)>,
    },
    Odsek(String),
}

/// Zostava: nadpis, podnadpis a časti v poradí.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Zostava {
    pub nazov: String,
    pub podnadpis: String,
    pub casti: Vec<Cast>,
}

/// Pohľad na graf (spoločný pre SVG a PDF).
#[derive(Debug, Clone, Copy)]
struct Graf<'a> {
    druh: DruhGrafu,
    os_x: &'a [String],
    rady: &'a [Rad],
    jednotka: &'a str,
    ciary: &'a [(f64, String)],
}

impl Cast {
    fn graf(&self) -> Option<Graf<'_>> {
        match self {
            Cast::Graf { druh, os_x, rady, jednotka, vodorovne_ciary, .. } => {
                Some(Graf { druh: *druh, os_x, rady, jednotka, ciary: vodorovne_ciary })
            }
            _ => None,
        }
    }
}

/// Tabuľka v časti zostavy (aj údaje grafu ako tabuľka) – (nadpis, hlavička, riadky).
type TabulkaCasti = (String, Vec<String>, Vec<Vec<Bunka>>);

/// Údaje grafu ako tabuľka: prvý stĺpec os x, ďalej rady (čísla); vodorovné čiary ako riadky kurzívou na konci.
fn graf_ako_tabulka(g: &Graf) -> (Vec<String>, Vec<Vec<Bunka>>) {
    let jednotka =
        |n: &str| if g.jednotka.is_empty() { n.to_string() } else { format!("{n} ({})", g.jednotka) };
    let mut hlavicka = vec![String::new()];
    hlavicka.extend(g.rady.iter().map(|r| jednotka(&r.nazov)));
    let mut riadky: Vec<Vec<Bunka>> = g
        .os_x
        .iter()
        .enumerate()
        .map(|(i, x)| {
            std::iter::once(Bunka::nova(x.as_str()))
                .chain(g.rady.iter().map(|r| match r.hodnoty.get(i).copied().flatten() {
                    Some(v) => Bunka::cislo(v),
                    None => Bunka::nova("–").farba(SIVA),
                }))
                .collect()
        })
        .collect();
    for (v, popis) in g.ciary {
        let mut r = vec![Bunka::nova(popis.as_str()).kurzivou()];
        r.extend(g.rady.iter().map(|_| Bunka::cislo(*v).kurzivou()));
        riadky.push(r);
    }
    (hlavicka, riadky)
}

/// Prípona nadpisu tabuľky s údajmi grafu.
const PRIPONA_GRAFU: &str = " – údaje grafu";

/// Tabuľky zostavy (aj grafy ako tabuľky údajov) v poradí – pre CSV a XLSX.
fn tabulky(z: &Zostava) -> Vec<TabulkaCasti> {
    z.casti
        .iter()
        .filter_map(|c| match c {
            Cast::Tabulka { nazov, hlavicka, riadky } => {
                Some((nazov.clone(), hlavicka.clone(), riadky.clone()))
            }
            Cast::Graf { nazov, .. } => {
                let (h, r) = graf_ako_tabulka(&c.graf()?);
                Some((format!("{nazov}{PRIPONA_GRAFU}"), h, r))
            }
            Cast::Odsek(_) => None,
        })
        .collect()
}

// ---------------------------------------------------------------- spoločné pomôcky

/// Sivý text (chýbajúca hodnota, poznámka).
pub const SIVA: Rgb = [0x66, 0x66, 0x66];
/// Pozadie: v poriadku (zelené), varovanie (žlté), chyba (červené), prebieha (modré).
pub const DOBRE: Rgb = [0xDC, 0xF3, 0xE0];
pub const VAROVANIE: Rgb = [0xFF, 0xF1, 0xC7];
pub const CHYBA: Rgb = [0xFB, 0xDC, 0xDC];
pub const PREBIEHA: Rgb = [0xDC, 0xEA, 0xFC];
/// Farby radov grafov v pevnom poradí (overená farebná paleta – odlíšiteľné aj pri poruchách farbocitu).
pub const FARBY_RADOV: [Rgb; 8] = [
    [0x25, 0x7D, 0xE0],
    [0xF4, 0x72, 0x30],
    [0x00, 0xB8, 0x94],
    [0xF2, 0xA6, 0x00],
    [0xEE, 0x7F, 0xAC],
    [0x00, 0x8A, 0x17],
    [0x6A, 0x4C, 0xE2],
    [0xEC, 0x46, 0x47],
];
/// Tmavé odtiene tých istých farieb (tmavý vzhľad HTML).
const FARBY_RADOV_TMAVE: [Rgb; 8] = [
    [0x33, 0x8C, 0xED],
    [0xE7, 0x66, 0x24],
    [0x00, 0xA8, 0x88],
    [0xD2, 0x8E, 0x05],
    [0xE2, 0x4D, 0x8B],
    [0x0A, 0xAC, 0x23],
    [0x98, 0x87, 0xEF],
    [0xEB, 0x62, 0x63],
];

/// Text (primárny), akcent nadpisov, pozadie hlavičky tabuľky, okraj buniek.
const TEXT: Rgb = [0x19, 0x19, 0x19];
const AKCENT: Rgb = [0x1D, 0x5E, 0x3A];
const HLAVICKA: Rgb = [0xE4, 0xEC, 0xE7];
const OKRAJ: Rgb = [0xC2, 0xC2, 0xC2];

/// Slovenský zápis čísla: najviac 2 desatinné miesta, desatinná čiarka („40,8“, „12“, „-0,25“).
pub fn cislo_sk(x: f64) -> String {
    if !x.is_finite() {
        return "–".into();
    }
    let t = format!("{x:.2}");
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.') } else { &t };
    let t = if t == "-0" { "0" } else { t };
    t.replace('.', ",")
}

/// Šestnástkový zápis farby `RRGGBB`.
fn hex(f: Rgb) -> String {
    format!("{:02X}{:02X}{:02X}", f[0], f[1], f[2])
}

/// Pomerný jas farby (WCAG, 0 – čierna, 1 – biela).
fn jas(f: Rgb) -> f64 {
    let k = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * k(f[0]) + 0.7152 * k(f[1]) + 0.0722 * k(f[2])
}

/// Čitateľný text na pozadí `f`: tmavý alebo biely.
fn kontrastna(f: Rgb) -> Rgb {
    if jas(f) > 0.4 { TEXT } else { [0xFF; 3] }
}

/// Zmes farieb: `a` = podiel farby `b` (0–1).
fn zmes(f: Rgb, b: Rgb, a: f64) -> Rgb {
    let k = |x: u8, y: u8| (f64::from(x) * (1.0 - a) + f64::from(y) * a).round().clamp(0.0, 255.0) as u8;
    [k(f[0], b[0]), k(f[1], b[1]), k(f[2], b[2])]
}

/// Text pre XML (a HTML): `& < > " '` ako entity, znaky zakázané v XML 1.0 (riadiace okrem tabulátora a nového
/// riadka) sa vynechajú.
fn xml(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '&' => v.push_str("&amp;"),
            '<' => v.push_str("&lt;"),
            '>' => v.push_str("&gt;"),
            '"' => v.push_str("&quot;"),
            '\'' => v.push_str("&apos;"),
            '\t' | '\n' => v.push(c),
            '\r' => {}
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => v.push(c),
        }
    }
    v
}

/// Prvé číslo v texte („57,0 °C (v 2:00)“ → 57,0; „32,9 obr./s · zhoda ✓“ → 32,9; „–“ → nič).
pub fn prve_cislo(t: &str) -> Option<f64> {
    let b: Vec<char> = t.chars().collect();
    let i = b.iter().position(char::is_ascii_digit)?;
    let zaporne = i > 0 && b[i - 1] == '-';
    let mut s: String = if zaporne { "-".into() } else { String::new() };
    let mut j = i;
    let mut desatinne = false;
    while j < b.len() {
        let c = b[j];
        if c.is_ascii_digit() {
            s.push(c);
        } else if (c == ',' || c == '.') && !desatinne && b.get(j + 1).is_some_and(char::is_ascii_digit) {
            desatinne = true;
            s.push('.');
        } else {
            break;
        }
        j += 1;
    }
    s.parse().ok()
}

// ---------------------------------------------------------------- formáty

/// Formát exportu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Csv,
    Xlsx,
    Docx,
    Html,
    Pdf,
}

impl Format {
    pub const VSETKY: [Format; 5] = [Format::Pdf, Format::Xlsx, Format::Docx, Format::Html, Format::Csv];

    /// Formát z textu príkazu alebo prípony („pdf“, „.XLSX“, „excel“, „word“).
    pub fn z_textu(t: &str) -> Option<Format> {
        match t.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "csv" => Some(Format::Csv),
            "xlsx" | "excel" => Some(Format::Xlsx),
            "docx" | "word" => Some(Format::Docx),
            "html" | "htm" => Some(Format::Html),
            "pdf" => Some(Format::Pdf),
            _ => None,
        }
    }

    /// Formát podľa prípony súboru.
    pub fn z_cesty(p: &Path) -> Option<Format> {
        Format::z_textu(&p.extension()?.to_string_lossy())
    }

    pub fn pripona(self) -> &'static str {
        match self {
            Format::Csv => "csv",
            Format::Xlsx => "xlsx",
            Format::Docx => "docx",
            Format::Html => "html",
            Format::Pdf => "pdf",
        }
    }

    /// Popis pre okno „Uložiť ako“.
    pub fn popis(self) -> &'static str {
        match self {
            Format::Csv => "CSV – tabuľky pre Excel (*.csv)",
            Format::Xlsx => "Excel (*.xlsx)",
            Format::Docx => "Word (*.docx)",
            Format::Html => "Webová stránka (*.html)",
            Format::Pdf => "PDF (*.pdf)",
        }
    }

    /// Zostava v tomto formáte.
    pub fn zapis(self, z: &Zostava) -> Vec<u8> {
        match self {
            Format::Csv => do_csv(z),
            Format::Xlsx => do_xlsx(z),
            Format::Docx => do_docx(z),
            Format::Html => do_html(z),
            Format::Pdf => do_pdf(z),
        }
    }
}

/// XLSX (Excel): každá tabuľka a údaje každého grafu vlastný hárok, prvý hárok „Zostava“ s nadpisom a odsekmi.
pub fn do_xlsx(z: &Zostava) -> Vec<u8> {
    kancelaria::xlsx(z)
}

/// DOCX (Word): nadpis, odseky, tabuľky so štýlom buniek; graf ako tabuľka údajov.
pub fn do_docx(z: &Zostava) -> Vec<u8> {
    kancelaria::docx(z)
}

/// HTML: jeden súbor, svetlý alebo tmavý vzhľad, grafy ako vložené SVG.
pub fn do_html(z: &Zostava) -> Vec<u8> {
    html::html(z).into_bytes()
}

/// PDF: A4, text ťahmi písma STONKA (vektorové cesty), tabuľky, grafy, číslovanie strán.
pub fn do_pdf(z: &Zostava) -> Vec<u8> {
    pdf::pdf(z)
}

// ---------------------------------------------------------------- CSV

/// Pole CSV (RFC 4180): v úvodzovkách, ak obsahuje oddeľovač, úvodzovku, nový riadok alebo okrajovú medzeru.
fn pole_csv(t: &str) -> String {
    let t = t.replace("\r\n", "\n");
    if t.contains([';', '"', '\n', '\r']) || t.starts_with(' ') || t.ends_with(' ') {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t
    }
}

fn riadok_csv(v: &mut String, polia: impl IntoIterator<Item = String>) {
    let p: Vec<String> = polia.into_iter().map(|p| pole_csv(&p)).collect();
    v.push_str(&p.join(";"));
    v.push_str("\r\n");
}

/// CSV pre slovenský Excel: UTF-8 s BOM, oddeľovač `;`, desatinná čiarka, riadky CRLF. Nadpis zostavy, potom každá
/// tabuľka (aj údaje grafov) zvlášť – prázdny riadok, nadpis, hlavička, riadky.
pub fn do_csv(z: &Zostava) -> Vec<u8> {
    let mut v = String::from("\u{FEFF}");
    riadok_csv(&mut v, [z.nazov.clone()]);
    if !z.podnadpis.is_empty() {
        riadok_csv(&mut v, [z.podnadpis.clone()]);
    }
    for (nazov, hlavicka, riadky) in tabulky(z) {
        v.push_str("\r\n");
        riadok_csv(&mut v, [nazov]);
        if !hlavicka.is_empty() {
            riadok_csv(&mut v, hlavicka);
        }
        for r in riadky {
            riadok_csv(
                &mut v,
                r.iter().map(|b| match b.cislo {
                    Some(x) => format!("{x}").replace('.', ","),
                    None => b.text.clone(),
                }),
            );
        }
    }
    v.into_bytes()
}

// ---------------------------------------------------------------- zostava „Výsledky meraní“ z priečinka MERANIA

/// Meranie s ukazovateľmi zo záznamu.
#[derive(Debug)]
struct Dokoncene {
    meranie: prehlad::Meranie,
    ukazovatele: Vec<String>,
}

/// Ukazovatele zo záznamu merania (súbor sa len číta).
fn ukazovatele_merania(m: &prehlad::Meranie) -> Vec<String> {
    match &m.zaznam {
        Some(p) => {
            let t = fs::read(p).map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default();
            prehlad::ukazovatele(&t)
        }
        None => prehlad::UKAZOVATELE.iter().map(|_| "–".to_string()).collect(),
    }
}

/// Farba bunky výsledku podľa textu (✓ v poriadku, ✗ chyba, „–“ sivý text).
fn bunka_vysledku(riadok: &str, t: &str) -> Bunka {
    let b = Bunka::nova(t);
    if t == "–" || t.starts_with("bez dokončeného") {
        return b.farba(SIVA);
    }
    if riadok == "Chyby jadra" {
        return if t == "žiadne" { b.pozadie(DOBRE) } else { b.pozadie(VAROVANIE) };
    }
    if t.contains('✗') || t.contains("nenájdený") {
        b.pozadie(CHYBA)
    } else if t.contains('✓') {
        b.pozadie(DOBRE)
    } else {
        b
    }
}

/// Bunka stavu merania (hotové zelené, meria modré, bez správy žlté).
fn bunka_stavu(t: &str) -> Bunka {
    let b = Bunka::nova(t);
    if t.starts_with("hotové") {
        b.pozadie(DOBRE)
    } else if t.starts_with("meria") {
        b.pozadie(PREBIEHA)
    } else if t.starts_with("bez správy") {
        b.pozadie(VAROVANIE)
    } else {
        b.farba(SIVA).kurzivou()
    }
}

/// Najviac koľko posledných dní ukáže graf teploty v čase.
const DNI_GRAFU: usize = 14;
/// Najviac koľko posledných dokončených meraní krabičky sa číta pre graf v čase.
const MERANI_GRAFU: usize = 40;

/// Zostava „Výsledky meraní“ z priečinka MERANIA (`koren`) v čase `teraz` (s od 1970): krabičky a ich posledné
/// meranie, výsledky posledného dokončeného merania, grafy teploty a dekódovania HEVC, štatistika a hlásenia
/// krabičiek. Priečinok sa len číta (zoznam zariadení, priečinky meraní, záznamy, `_prehlad*.txt`).
pub fn zostava_merani(koren: &Path, teraz: u64) -> Zostava {
    let polozky: Vec<Zariadenie> =
        zoznam::citaj(&fs::read_to_string(koren.join(zoznam::SUBOR)).unwrap_or_default());
    let dnes = prehlad::den(prehlad::miestny(teraz));
    let meno = |z: &Zariadenie| format!("{:02} {}", z.cislo, z.nazov);
    let mut casti = vec![Cast::Odsek(
        "Výsledky sú z posledného dokončeného merania každej krabičky (meranie s HOTOVÉ); ukazovatele sa čítajú zo \
         záznamu merania. Farby: zelená – v poriadku (✓), žltá – pozor, červená – chyba (✗), modrá – meranie \
         prebieha."
            .into(),
    )];
    // údaje krabičiek
    let mut prehlad_riadky = Vec::new();
    let mut stat_riadky = Vec::new();
    let mut posledne_dokoncene: Vec<Option<Dokoncene>> = Vec::new();
    // (krabička, deň) → najvyššia teplota posledného dokončeného merania dňa
    let mut v_case: Vec<BTreeMap<prehlad::Den, f64>> = Vec::new();
    let mut merani_spolu = 0;
    for z in &polozky {
        let priecinky = prehlad::merania_zariadenia(koren, z);
        let st = prehlad::statistika(&priecinky, dnes);
        merani_spolu += st.spolu;
        stat_riadky.push(vec![
            Bunka::nova(meno(z)),
            Bunka::cislo(st.spolu as f64),
            Bunka::cislo(st.dnes as f64),
            Bunka::cislo(st.hotovych as f64),
            Bunka::nova(prehlad::velkost(st.objem)),
        ]);
        match priecinky.last().and_then(|p| prehlad::nacitaj_meranie(p)) {
            Some(m) => prehlad_riadky.push(vec![
                Bunka::cislo(f64::from(z.cislo)),
                Bunka::nova(z.nazov.as_str()),
                Bunka::nova(m.verzia.as_str()),
                Bunka::nova(prehlad::kedy(m.zaciatok, dnes)),
                bunka_stavu(&prehlad::stav_merania(&m, teraz)),
                Bunka::nova(prehlad::velkost(m.velkost)),
            ]),
            None => prehlad_riadky.push(vec![
                Bunka::cislo(f64::from(z.cislo)),
                Bunka::nova(z.nazov.as_str()),
                Bunka::nova("–").farba(SIVA),
                Bunka::nova("–").farba(SIVA),
                bunka_stavu("zatiaľ bez merania"),
                Bunka::nova("–").farba(SIVA),
            ]),
        }
        // dokončené merania (najnovšie prvé), najviac MERANI_GRAFU
        let dokoncene: Vec<prehlad::Meranie> = priecinky
            .iter()
            .rev()
            .filter_map(|p| prehlad::nacitaj_meranie(p))
            .filter(|m| m.hotove.is_some())
            .take(MERANI_GRAFU)
            .collect();
        let mut dni = BTreeMap::new();
        let mut prve = None;
        for m in dokoncene {
            let u = ukazovatele_merania(&m);
            if let Some(t) = u.get(2).and_then(|t| prve_cislo(t)) {
                // najnovšie meranie dňa platí (merania idú od najnovšieho)
                dni.entry(prehlad::den(m.zaciatok)).or_insert(t);
            }
            if prve.is_none() {
                prve = Some(Dokoncene { meranie: m, ukazovatele: u });
            }
        }
        posledne_dokoncene.push(prve);
        v_case.push(dni);
    }
    let prazdny = |n: usize| {
        let mut r = vec![Bunka::nova("zoznam zariadení je zatiaľ prázdny").farba(SIVA).kurzivou()];
        r.extend((1..n).map(|_| Bunka::nova("")));
        vec![r]
    };
    // 1 krabičky a posledné meranie
    casti.push(Cast::Tabulka {
        nazov: "Krabičky a posledné meranie".into(),
        hlavicka: ["Číslo", "Krabička", "Verzia", "Začiatok", "Stav", "Veľkosť"].map(String::from).to_vec(),
        riadky: if polozky.is_empty() { prazdny(6) } else { prehlad_riadky },
    });
    // 2 výsledky posledného dokončeného merania (ukazovateľ × krabička)
    let mut hlavicka = vec!["Ukazovateľ".to_string()];
    hlavicka.extend(polozky.iter().map(meno));
    let mut riadky: Vec<Vec<Bunka>> = vec![
        std::iter::once(Bunka::nova("Meranie (začiatok · verzia)").tucna())
            .chain(posledne_dokoncene.iter().map(|d| match d {
                Some(d) => {
                    Bunka::nova(format!("{} · {}", prehlad::kedy(d.meranie.zaciatok, dnes), d.meranie.verzia))
                }
                None => bunka_vysledku("", "bez dokončeného merania"),
            }))
            .collect(),
    ];
    for (i, nazov) in prehlad::UKAZOVATELE.iter().enumerate() {
        riadky.push(
            std::iter::once(Bunka::nova(*nazov).tucna())
                .chain(posledne_dokoncene.iter().map(|d| {
                    let t = d.as_ref().and_then(|d| d.ukazovatele.get(i)).map_or("–", String::as_str);
                    bunka_vysledku(nazov, t)
                }))
                .collect(),
        );
    }
    casti.push(Cast::Tabulka {
        nazov: "Výsledky posledného dokončeného merania".into(),
        hlavicka,
        riadky: if polozky.is_empty() { prazdny(1) } else { riadky },
    });
    // 3 grafy: teplota a HEVC posledného dokončeného merania (stĺpce), najvyššia teplota v čase (čiary)
    let os_x: Vec<String> = polozky.iter().map(meno).collect();
    let hodnota = |i: usize| -> Vec<Option<f64>> {
        posledne_dokoncene
            .iter()
            .map(|d| d.as_ref().and_then(|d| d.ukazovatele.get(i)).and_then(|t| prve_cislo(t)))
            .collect()
    };
    let rad = |nazov: &str, farba: usize, hodnoty: Vec<Option<f64>>| Rad {
        nazov: nazov.into(),
        farba: FARBY_RADOV[farba],
        hodnoty,
    };
    let (najvyssia, ustalena) = (hodnota(2), hodnota(3));
    if najvyssia.iter().chain(&ustalena).any(Option::is_some) {
        casti.push(Cast::Graf {
            nazov: "Teplota posledného dokončeného merania".into(),
            druh: DruhGrafu::Stlpce,
            os_x: os_x.clone(),
            rady: vec![rad("najvyššia", 1, najvyssia), rad("ustálená", 0, ustalena)],
            jednotka: "°C".into(),
            // tepelný regulátor (strážca) KLÍČA: cieľ 60 °C, strop 70 °C (RPi 3)
            vodorovne_ciary: vec![(60.0, "cieľ strážcu 60 °C".into()), (70.0, "strop 70 °C".into())],
        });
    }
    let (hevc1080, hevc720) = (hodnota(6), hodnota(7));
    if hevc1080.iter().chain(&hevc720).any(Option::is_some) {
        casti.push(Cast::Graf {
            nazov: "Dekódovanie HEVC (4 vlákna) posledného dokončeného merania".into(),
            druh: DruhGrafu::Stlpce,
            os_x: os_x.clone(),
            rady: vec![rad("1080p", 0, hevc1080), rad("720p", 2, hevc720)],
            jednotka: "obr./s".into(),
            vodorovne_ciary: vec![(24.0, "film 24 obr./s".into())],
        });
    }
    let mut dni: Vec<prehlad::Den> = v_case.iter().flat_map(|d| d.keys().copied()).collect();
    dni.sort();
    dni.dedup();
    let dni: Vec<prehlad::Den> = dni.split_off(dni.len().saturating_sub(DNI_GRAFU));
    if !dni.is_empty() {
        casti.push(Cast::Graf {
            nazov: format!("Najvyššia teplota v meraniach (posledných {} dní s meraním)", dni.len()),
            druh: DruhGrafu::Ciary,
            os_x: dni.iter().map(|d| format!("{}. {}.", d.2, d.1)).collect(),
            rady: polozky
                .iter()
                .zip(&v_case)
                .enumerate()
                .filter(|(_, (_, d))| !d.is_empty())
                .map(|(i, (z, d))| Rad {
                    nazov: meno(z),
                    // farba patrí krabičke (poradie v zozname), nie poradiu v grafe
                    farba: FARBY_RADOV[i % FARBY_RADOV.len()],
                    hodnoty: dni.iter().map(|den| d.get(den).copied()).collect(),
                })
                .collect(),
            jednotka: "°C".into(),
            vodorovne_ciary: vec![(60.0, "cieľ strážcu 60 °C".into())],
        });
    }
    if !polozky.is_empty() && dni.is_empty() {
        casti.push(Cast::Odsek("Grafy: zatiaľ nie je žiadne dokončené meranie s teplotou.".into()));
    }
    // 4 štatistika
    casti.push(Cast::Tabulka {
        nazov: "Štatistika meraní".into(),
        hlavicka: ["Krabička", "Meraní spolu", "Dnes", "Dokončených", "Objem"].map(String::from).to_vec(),
        riadky: if polozky.is_empty() { prazdny(5) } else { stat_riadky },
    });
    // 5 hlásenia krabičiek (film A6, Domov A8)
    let citaj = |meno: &str| prehlad::citaj_koniec(&koren.join(meno), 1 << 20).unwrap_or_default();
    let (pc, server) = (citaj(crate::sklad::PREHLAD), citaj(prehlad::PREHLAD_SERVERA));
    let hlasenia = prehlad::hlasenia_krabiciek(&[pc.as_str(), server.as_str()], &polozky);
    casti.push(Cast::Tabulka {
        nazov: "Hlásenia krabičiek (skúška filmu A6, Domov A8)".into(),
        hlavicka: ["Krabička", "Čas", "Hlásenie"].map(String::from).to_vec(),
        riadky: if hlasenia.is_empty() {
            vec![vec![
                Bunka::nova("zatiaľ žiadne hlásenia").farba(SIVA).kurzivou(),
                Bunka::nova(""),
                Bunka::nova(""),
            ]]
        } else {
            hlasenia
                .iter()
                .map(|h| {
                    let t = prehlad::popis_filmu(&h.text);
                    let b = Bunka::nova(t.as_str());
                    let b = if t.contains("stav ok") {
                        b.pozadie(DOBRE)
                    } else if t.contains("stav chyba") {
                        b.pozadie(CHYBA)
                    } else {
                        b
                    };
                    vec![Bunka::nova(h.krabicka.as_str()), Bunka::nova(prehlad::kedy(h.cas, dnes)), b]
                })
                .collect()
        },
    });
    Zostava {
        nazov: "Výsledky meraní".into(),
        podnadpis: format!(
            "ORCHIDEA – zberač meraní · zostavené {} · krabičiek v zozname {} · meraní spolu {}",
            prehlad::datum_a_cas(prehlad::miestny(teraz)),
            polozky.len(),
            merani_spolu
        ),
        casti,
    }
}

/// Zostava „Výsledky meraní“ z priečinka MERANIA uložená do súboru `ciel`; formát podľa prípony. Vráti formát
/// a počet bajtov. (Volá ho okno zberača – tlačidlo „Exportovať…“ – aj príkaz `--export`.)
pub fn uloz_zostavu(koren: &Path, ciel: &Path) -> io::Result<(Format, usize)> {
    let f = Format::z_cesty(ciel).ok_or_else(|| {
        io::Error::other(format!("neznámy formát súboru {} (csv, xlsx, docx, html, pdf)", ciel.display()))
    })?;
    let d = f.zapis(&zostava_merani(koren, prehlad::teraz_s()));
    fs::write(ciel, &d)?;
    Ok((f, d.len()))
}

const POUZITIE: &str =
    "použitie: orchidea-zberac --export <csv|xlsx|docx|html|pdf> <výstupný súbor> [--priecinok <MERANIA>]";

/// Príkaz `--export <formát> <súbor> [--priecinok <MERANIA>]` (argumenty za `--export`); vráti návratový kód.
/// Bez `--priecinok` platí priečinok MERANIA z nastavenia zberača (inak predvolený).
pub fn prikaz(arg: &[String]) -> i32 {
    let (mut format, mut ciel, mut priecinok) = (None, None, None);
    let mut i = 0;
    while i < arg.len() {
        match arg[i].as_str() {
            "--priecinok" if i + 1 < arg.len() => {
                priecinok = Some(PathBuf::from(&arg[i + 1]));
                i += 1;
            }
            t if format.is_none() => match Format::z_textu(t) {
                Some(f) => format = Some(f),
                None => {
                    eprintln!("neznámy formát „{t}“\n{POUZITIE}");
                    return 1;
                }
            },
            t if ciel.is_none() => ciel = Some(PathBuf::from(t)),
            t => {
                eprintln!("nadbytočný argument „{t}“\n{POUZITIE}");
                return 1;
            }
        }
        i += 1;
    }
    let (Some(format), Some(mut ciel)) = (format, ciel) else {
        eprintln!("{POUZITIE}");
        return 1;
    };
    if ciel.extension().is_none() {
        ciel.set_extension(format.pripona());
    }
    let koren = priecinok.or_else(crate::nacitaj_priecinok).unwrap_or_else(crate::predvoleny_priecinok);
    if !koren.is_dir() {
        eprintln!("priečinok MERANIA {} neexistuje", koren.display());
        return 1;
    }
    let d = format.zapis(&zostava_merani(&koren, prehlad::teraz_s()));
    match fs::write(&ciel, &d) {
        Ok(()) => {
            println!(
                "Zostava „Výsledky meraní“ ({}) uložená: {} ({})",
                format.pripona().to_uppercase(),
                ciel.display(),
                prehlad::velkost(d.len() as u64)
            );
            0
        }
        Err(e) => {
            eprintln!("zostavu sa nepodarilo uložiť do {}: {e}", ciel.display());
            1
        }
    }
}

// ---------------------------------------------------------------- skúšky

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;

    /// Vymyslená zostava so všetkým, čo formáty musia zvládnuť: diakritika, úvodzovky, `;`, nový riadok, `<&>`,
    /// farby, čísla, prázdne bunky, graf čiar s chýbajúcou hodnotou, stĺpce, vodorovné čiary, dlhá tabuľka.
    pub(crate) fn vymyslena() -> Zostava {
        let mut dlha = Vec::new();
        for i in 0..70 {
            dlha.push(vec![
                Bunka::cislo(f64::from(i)),
                Bunka::nova(format!("riadok {i} – ľščťžýáíéúäôň ĽŠČŤŽÝÁÍÉÚÄÔŇ")),
                Bunka::s_cislom(
                    40.0 + f64::from(i) / 4.0,
                    format!("{} °C", cislo_sk(40.0 + f64::from(i) / 4.0)),
                ),
            ]);
        }
        Zostava {
            nazov: "Výsledky meraní – skúška".into(),
            podnadpis: "ORCHIDEA – zberač meraní · vymyslené údaje · 29. 11. 2026 13:05".into(),
            casti: vec![
                Cast::Odsek("Úvodný odsek: „úvodzovky“, <značky> & ampersand; bodkočiarka. Žltý kôň úpel ďábelské ódy.".into()),
                Cast::Tabulka {
                    nazov: "Krabičky a posledné meranie".into(),
                    hlavicka: ["Číslo", "Krabička", "Stav", "Teplota"].map(String::from).to_vec(),
                    riadky: vec![
                        vec![
                            Bunka::cislo(1.0),
                            Bunka::nova("ODROID C4"),
                            Bunka::nova("hotové 13:05").pozadie(DOBRE),
                            Bunka::s_cislom(57.0, "57,0 °C"),
                        ],
                        vec![
                            Bunka::cislo(2.0),
                            Bunka::nova("X96 \"Max\"; Plus").tucna(),
                            Bunka::nova("bez správy\nod 12:40").pozadie(VAROVANIE).kurzivou(),
                            Bunka::s_cislom(48.25, "48,25 °C").farba([0xB0, 0x20, 0x20]),
                        ],
                        vec![
                            Bunka::cislo(3.0),
                            Bunka::nova("RPi 3 B+ <plast> & chladič"),
                            Bunka::nova("zhoda ✗").pozadie(CHYBA),
                            Bunka::nova("–").farba(SIVA),
                        ],
                    ],
                },
                Cast::Graf {
                    nazov: "Teplota posledného merania".into(),
                    druh: DruhGrafu::Stlpce,
                    os_x: vec!["01 ODROID C4".into(), "02 X96 Max Plus".into(), "03 RPi 3 B+".into()],
                    rady: vec![
                        Rad { nazov: "najvyššia".into(), farba: FARBY_RADOV[1], hodnoty: vec![Some(57.0), Some(48.25), None] },
                        Rad { nazov: "ustálená".into(), farba: FARBY_RADOV[0], hodnoty: vec![Some(54.6), Some(46.0), Some(61.5)] },
                    ],
                    jednotka: "°C".into(),
                    vodorovne_ciary: vec![(60.0, "cieľ strážcu 60 °C".into()), (70.0, "strop 70 °C".into())],
                },
                Cast::Graf {
                    nazov: "Najvyššia teplota v čase".into(),
                    druh: DruhGrafu::Ciary,
                    os_x: (20..=29).map(|d| format!("{d}. 11.")).collect(),
                    rady: vec![
                        Rad {
                            nazov: "01 ODROID C4".into(),
                            farba: FARBY_RADOV[0],
                            hodnoty: vec![Some(55.0), Some(56.5), None, Some(58.0), Some(57.2), Some(56.0), Some(59.1), None, Some(57.0), Some(56.4)],
                        },
                        Rad {
                            nazov: "02 X96 Max Plus".into(),
                            farba: FARBY_RADOV[1],
                            hodnoty: vec![None, Some(47.0), Some(48.5), None, Some(49.0), Some(48.0), Some(47.5), Some(48.25), None, Some(46.9)],
                        },
                        Rad {
                            nazov: "03 RPi 3 B+".into(),
                            farba: FARBY_RADOV[2],
                            hodnoty: vec![None, None, None, None, Some(61.0), None, None, None, None, None],
                        },
                    ],
                    jednotka: "°C".into(),
                    vodorovne_ciary: vec![(60.0, "cieľ strážcu 60 °C".into())],
                },
                Cast::Tabulka {
                    nazov: "Dlhá tabuľka (viac strán)".into(),
                    hlavicka: ["Č.", "Text", "Hodnota"].map(String::from).to_vec(),
                    riadky: dlha,
                },
                Cast::Graf {
                    nazov: "Prázdny graf".into(),
                    druh: DruhGrafu::Ciary,
                    os_x: vec![],
                    rady: vec![],
                    jednotka: String::new(),
                    vodorovne_ciary: vec![],
                },
                Cast::Tabulka { nazov: "Prázdna tabuľka".into(), hlavicka: vec![], riadky: vec![] },
                Cast::Odsek("Koniec zostavy.".into()),
            ],
        }
    }

    #[test]
    fn cisla_a_farby() {
        assert_eq!(cislo_sk(40.8), "40,8");
        assert_eq!(cislo_sk(12.0), "12");
        assert_eq!(cislo_sk(-0.25), "-0,25");
        assert_eq!(cislo_sk(-0.001), "0");
        assert_eq!(cislo_sk(29.666), "29,67");
        assert_eq!(cislo_sk(f64::NAN), "–");
        assert_eq!(prve_cislo("57,0 °C (v 2:00)"), Some(57.0));
        assert_eq!(prve_cislo("32,9 obr./s · zhoda ✓"), Some(32.9));
        assert_eq!(prve_cislo("teplota -3.5 °C"), Some(-3.5));
        assert_eq!(prve_cislo("2 (posledný 3. minúty)"), Some(2.0));
        assert_eq!(prve_cislo("zhoda ✓"), None);
        assert_eq!(prve_cislo("–"), None);
        assert_eq!(hex([0x1D, 0x5E, 0x3A]), "1D5E3A");
        assert_eq!(kontrastna(DOBRE), TEXT);
        assert_eq!(kontrastna(FARBY_RADOV[5]), [0xFF; 3]);
        assert_eq!(xml("a<b>&\"c'\u{1}\r\n"), "a&lt;b&gt;&amp;&quot;c&apos;\n");
        assert_eq!(Format::z_textu(".PDF"), Some(Format::Pdf));
        assert_eq!(Format::z_cesty(Path::new("vysledky.xlsx")), Some(Format::Xlsx));
        assert_eq!(Format::z_textu("odt"), None);
        assert!(Format::VSETKY.iter().all(|f| f.popis().contains(&format!("*.{}", f.pripona()))));
        assert!(Bunka::s_cislom(f64::INFINITY, "∞").cislo.is_none());
    }

    #[test]
    fn csv_s_bom_uvodzovkami_a_ciarkou() {
        let d = do_csv(&vymyslena());
        assert_eq!(&d[..3], [0xEF, 0xBB, 0xBF], "BOM pre Excel");
        let t = std::str::from_utf8(&d[3..]).unwrap();
        let r: Vec<&str> = t.split("\r\n").collect();
        assert_eq!(r[0], "Výsledky meraní – skúška");
        assert_eq!(r[2], "", "tabuľky oddelené prázdnym riadkom");
        assert_eq!(r[3], "Krabičky a posledné meranie");
        assert_eq!(r[4], "Číslo;Krabička;Stav;Teplota");
        assert_eq!(r[5], "1;ODROID C4;hotové 13:05;57");
        assert_eq!(r[6], "2;\"X96 \"\"Max\"\"; Plus\";\"bez správy\nod 12:40\";48,25");
        assert!(
            t.contains("\r\nTeplota posledného merania – údaje grafu\r\n;najvyššia (°C);ustálená (°C)\r\n")
        );
        assert!(t.contains("03 RPi 3 B+;–;61,5\r\n") && t.contains("cieľ strážcu 60 °C;60;60\r\n"));
        // každý riadok má správne párované úvodzovky (RFC 4180)
        assert_eq!(t.matches('"').count() % 2, 0);
        assert!(!t.replace("\r\n", "").contains('\r'));
    }

    /// Dočasný priečinok skúšky – vo WebAssembly (WASI) v pracovnom priečinku (temp_dir tam nie je).
    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = zaklad.join(format!("orchidea-export-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Vymyslený záznam merania (tvar ako záznamy krabičiek).
    fn zaznam(najvyssia: &str, hevc: &str) -> String {
        format!(
            "ORCHIDEA OS – samomeranie č. 5 · záznam 0. minúty\n  teplota 51.7 °C · strop taktu 1908 MHz · výkon 63 %\n\
             ORCHIDEA OS – samomeranie č. 5 · záznam 3. minúty\n  \
             film1080 1920×1080: bitová zhoda ✓ (MD5 v SEI 96/96) · 1 vlákno 11,6 obr./s · 4 vlákna {hevc} obr./s\n  \
             film720 1280×720: bitová zhoda ✗ (MD5 v SEI 90/96) · 1 vlákno 18,1 obr./s · 2 vlákna 17,7 obr./s\n\
             ── SÚHRN MERANIA ──\n  teplota: 0. min 51.7 · 3. min 54.6 °C\n  najvyššia {najvyssia} °C (v 2:00) · najnižšia 50.4 °C\n  \
             ustálená od 2:30 (±0,5 °C okolo 54.6 °C)\n"
        )
    }

    /// Vymyslený priečinok MERANIA: 3 krabičky (vymyslené adresy), dokončené aj prebiehajúce merania, prehľad.
    pub(crate) fn vymysleny_priecinok(d: &Path) {
        fs::write(
            d.join(zoznam::SUBOR),
            "# zoznam\r\n1 | 02:00:00:00:00:01 | ODROID C4\r\n2 | 02:00:00:00:00:02 | X96 Max Plus\r\n\
             3 | 02:00:00:00:00:03 | RPi 3 B+\r\n",
        )
        .unwrap();
        let z = zoznam::citaj(&fs::read_to_string(d.join(zoznam::SUBOR)).unwrap());
        let meranie = |z: &Zariadenie, meno: &str, zaznam: Option<String>, hotove: Option<&str>| {
            let p = d.join(z.priecinok()).join(meno);
            fs::create_dir_all(&p).unwrap();
            if let Some(t) = zaznam {
                fs::write(p.join("05-zaznam.txt"), t).unwrap();
            }
            if let Some(h) = hotove {
                fs::write(p.join("HOTOVE.txt"), format!("meranie dobehlo (HOTOVÉ) {h}\r\n")).unwrap();
            }
        };
        meranie(&z[0], "2026-11-27 10-00 a77f37f", Some(zaznam("55.5", "30,1")), Some("2026-11-27 10:20"));
        meranie(&z[0], "2026-11-28 10-00 a77f37f", Some(zaznam("56.0", "31,0")), Some("2026-11-28 10:20"));
        meranie(&z[0], "2026-11-29 12-00 1c0d2d9", Some(zaznam("57.0", "32,9")), Some("2026-11-29 12:20"));
        meranie(
            &z[1],
            "2026-11-28 09-00 1c0d2d9 – ventilátor",
            Some(zaznam("48.5", "21,5")),
            Some("2026-11-28 09:30"),
        );
        meranie(&z[1], "2026-11-29 13-00 1c0d2d9", Some(zaznam("49.0", "22,0")), None);
        fs::write(
            d.join(crate::sklad::PREHLAD),
            "2026-11-29 13:41 · 02 X96 Max Plus (02-00-00-00-00-02) · film (A6): FILM_VYSLEDOK cas_s=20.0 paketov=480 \
             zobrazenych=479 vynechanych=1 chybnych=0 teplota=45.1-48.0 stav=ok\n",
        )
        .unwrap();
    }

    #[test]
    fn zostava_z_priecinka_merani() {
        let d = docasny("merania");
        vymysleny_priecinok(&d);
        // 29. 11. 2026 14:00 SEČ
        let z = zostava_merani(&d, 1_795_957_200);
        assert_eq!(z.nazov, "Výsledky meraní");
        assert!(z.podnadpis.contains("krabičiek v zozname 3 · meraní spolu 5"), "{}", z.podnadpis);
        let tabulka = |n: &str| {
            z.casti
                .iter()
                .find_map(|c| match c {
                    Cast::Tabulka { nazov, hlavicka, riadky } if nazov.starts_with(n) => {
                        Some((hlavicka, riadky))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let (_, r) = tabulka("Krabičky");
        assert_eq!(r.len(), 3);
        assert_eq!((r[0][2].text.as_str(), r[0][4].farba_pozadia), ("1c0d2d9", Some(DOBRE)));
        assert_eq!(r[2][4].text, "zatiaľ bez merania");
        let (h, r) = tabulka("Výsledky");
        assert_eq!(h, &["Ukazovateľ", "01 ODROID C4", "02 X96 Max Plus", "03 RPi 3 B+"]);
        assert_eq!(r.len(), prehlad::UKAZOVATELE.len() + 1);
        assert_eq!(r[3][1].text, "57,0 °C (v 2:00)");
        assert_eq!(r[3][2].text, "48,5 °C (v 2:00)", "X96: posledné dokončené, nie prebiehajúce");
        assert_eq!(r[7][1].farba_pozadia, Some(DOBRE), "HEVC 1080p ✓");
        assert_eq!(r[8][1].farba_pozadia, Some(CHYBA), "HEVC 720p ✗");
        assert_eq!(r[3][3].farba_textu, Some(SIVA), "RPi bez merania");
        let grafy: Vec<&Cast> = z.casti.iter().filter(|c| matches!(c, Cast::Graf { .. })).collect();
        assert_eq!(grafy.len(), 3);
        let Cast::Graf { rady, os_x, .. } = grafy[0] else { unreachable!() };
        assert_eq!(rady[0].hodnoty, vec![Some(57.0), Some(48.5), None]);
        assert_eq!(os_x.len(), 3);
        let Cast::Graf { rady, .. } = grafy[1] else { unreachable!() };
        assert_eq!(rady[0].hodnoty, vec![Some(32.9), Some(21.5), None]);
        let Cast::Graf { rady, os_x, druh, .. } = grafy[2] else { unreachable!() };
        assert_eq!(
            (*druh, os_x.clone()),
            (DruhGrafu::Ciary, vec!["27. 11.".into(), "28. 11.".into(), "29. 11.".into()])
        );
        assert_eq!(rady.len(), 2, "RPi bez dokončeného merania nemá čiaru");
        assert_eq!(rady[0].hodnoty, vec![Some(55.5), Some(56.0), Some(57.0)]);
        assert_eq!(rady[1].hodnoty, vec![None, Some(48.5), None]);
        assert_eq!(rady[1].farba, FARBY_RADOV[1], "farba podľa krabičky");
        let (_, r) = tabulka("Štatistika");
        assert_eq!((r[0][1].cislo, r[1][3].cislo), (Some(3.0), Some(1.0)));
        let (_, r) = tabulka("Hlásenia");
        assert_eq!(r.len(), 1);
        assert!(r[0][2].text.contains("zobrazených 479 z 480") && r[0][2].farba_pozadia == Some(DOBRE));
        // všetky formáty sa dajú zapísať (aj prázdny priečinok bez zoznamu)
        for f in Format::VSETKY {
            assert!(f.zapis(&z).len() > 100, "{f:?}");
        }
        let prazdny = docasny("prazdne");
        let p = zostava_merani(&prazdny, 1_795_957_200);
        for f in Format::VSETKY {
            assert!(f.zapis(&p).len() > 100, "{f:?} prázdny");
        }
        // uloženie podľa prípony
        let ciel = d.join("vysledky.pdf");
        let (f, n) = uloz_zostavu(&d, &ciel).unwrap();
        assert_eq!((f, fs::metadata(&ciel).unwrap().len() as usize), (Format::Pdf, n));
        assert!(uloz_zostavu(&d, &d.join("vysledky.odt")).is_err());
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&prazdny);
    }

    #[test]
    fn prikaz_export() {
        let d = docasny("prikaz");
        vymysleny_priecinok(&d);
        let a = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let ciel = d.join("zostava");
        let k = d.to_string_lossy().into_owned();
        assert_eq!(prikaz(&a(&["xlsx", &ciel.to_string_lossy(), "--priecinok", &k])), 0);
        assert!(d.join("zostava.xlsx").exists(), "prípona doplnená podľa formátu");
        assert_eq!(prikaz(&a(&["odt", "x.odt"])), 1);
        assert_eq!(prikaz(&a(&["pdf"])), 1);
        assert_eq!(prikaz(&a(&["pdf", "x.pdf", "y", "--priecinok", &k])), 1);
        let neexistuje = d.join("nie-je").to_string_lossy().into_owned();
        assert_eq!(prikaz(&a(&["pdf", "x.pdf", "--priecinok", &neexistuje])), 1);
        let _ = fs::remove_dir_all(&d);
    }

    /// CI (nezávislí rozhodcovia): zapíše všetkých 5 formátov vymyslenej zostavy a zostavy z vymysleného priečinka
    /// MERANIA do priečinka `ORCHIDEA_EXPORT` (inak dočasného) a nechá tam aj vymyslený priečinok `MERANIA` pre príkaz
    /// `--export`; súbory overia Python (zipfile, xml.dom.minidom, openpyxl, python-docx, html.parser), qpdf a poppler.
    #[test]
    #[ignore = "zapisuje súbory pre rozhodcov v CI"]
    fn export_subory() {
        let ciel =
            std::env::var_os("ORCHIDEA_EXPORT").map(PathBuf::from).unwrap_or_else(|| docasny("subory"));
        let m = ciel.join("MERANIA");
        let _ = fs::remove_dir_all(&m);
        fs::create_dir_all(&m).unwrap();
        vymysleny_priecinok(&m);
        let zostavy = [("skuska", vymyslena()), ("merania", zostava_merani(&m, 1_795_957_200))];
        for (meno, z) in &zostavy {
            for f in Format::VSETKY {
                let p = ciel.join(format!("{meno}.{}", f.pripona()));
                fs::write(&p, f.zapis(z)).unwrap();
                println!("{} ({} B)", p.display(), fs::metadata(&p).unwrap().len());
            }
        }
    }
}
