//! **Titulky** (`sub-add`, `sid`, `sub-text`, kreslenie do snímky) podľa verejného opisu rozhrania mpv
//! (DOCS/man/input.rst – príkazy `sub-add`, `sub-remove`, `sub-reload`, vlastnosti `sub-text`, `sub-start`,
//! `sub-end`, `track-list`; options.rst – `sid`, `secondary-sid`, `sub-visibility`, `sub-delay`, `sub-scale`,
//! `sub-pos`). Kód mpv sa nepoužil.
//!
//! - **Rozbor** textových titulkov robí balík médií (`orchidea_media::titulky` – WebVTT podľa W3C, SRT, ASS/SSA
//!   text a časy); obrazové titulky Blu-ray (PGS) dekóduje `orchidea_formaty::pgs`. Titulky DVB a VobSub zatiaľ
//!   dekodér nemajú – stopa sa ukáže v `track-list`, no nič sa nezobrazí (záznam).
//! - **Externé titulky** (`sub-add`): súbor, `file://`, `http(s)://` (vlastná sieť), `memory://<text>`.
//! - **Stav v čase** ([`StavTitulkov`]) počíta vlákno prehrávača pri každom kroku (binárne hľadanie, chladné); pri
//!   zmene pošle `sub-text`, `sub-start`, `sub-end` a obsah do schránky [`VystupTitulkov`].
//! - **Kreslenie** ([`rastruj`]): text vlastným písmom STONKA (`orchidea_pismo`) – biela výplň s čiernym obrysom,
//!   dole v strede obrazu videa (okraj ako mpv: 22/720 výšky), veľkosť podľa výšky obrazu × `sub-scale`, zalamovanie
//!   na 90 % šírky; PGS podľa súradníc skupiny zobrazenia, zmenšené do obdĺžnika videa. Výsledok je bitmapa RGBA
//!   s predvynásobenou priehľadnosťou, ktorá sa **rastruje len pri zmene** titulku alebo rámca – každá snímka ju
//!   len prikryje (softvérovo [`zloz_sw`], v OpenGL ES textúrou nahratou raz).
//! - `sub-text` platí aj pri `sub-visibility=no` – media_kit kreslí titulky sám z tejto vlastnosti.
//!
//! **Zatiaľ nie** (čistá chyba alebo bez účinku, so záznamom): `sub-seek`, `sub-step` (chyba príkazu); druhé
//! titulky (`secondary-sid`) len z externého súboru; titulky DVB a VobSub (bez dekodéra); pri kreslení textu
//! formát (kurzíva, farby) a poloha ASS/WebVTT – vždy dole v strede; znaky mimo písma STONKA sa kreslia ako „?“
//! (v `sub-text` ostávajú); po posune do stredu udalosti stopy kontajnera, ktorej blok leží pred bodom posunu, sa
//! titulok ukáže až s ďalšou udalosťou (mpv titulky pred bodom posunu „predčíta“).

use crate::hodnota::Hodnota;
use crate::klient::zamkni;
use orchidea_formaty::pgs::{DekoderPgs, ObrazokPgs, segmenty_bloku};
use orchidea_media::prehravanie::PaketTitulkov;
use orchidea_media::stopa::{Kodek, Stopa};
use orchidea_media::titulky::{self, Poloha, Titulky, Titulok, Usek, ass::HlavickaAss};
use orchidea_pismo::{DOLE, HORE, Pismo, Platno};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------------------------- načítanie

/// Najväčší externý súbor titulkov (B) – ako rozbor balíka médií.
pub const NAJVIAC_BAJTOV: usize = titulky::NAJVIAC_BAJTOV;

/// Meno kodeku pre `track-list/N/codec` podľa formátu súboru (mená ako v mpv).
pub fn meno_formatu(f: titulky::FormatTitulkov) -> &'static str {
    match f {
        titulky::FormatTitulkov::WebVtt => "webvtt",
        titulky::FormatTitulkov::Srt => "subrip",
        titulky::FormatTitulkov::Ass => "ass",
        titulky::FormatTitulkov::Ssa => "ssa",
    }
}

/// Bajty externých titulkov z adresy: cesta, `file://`, `http(s)://`, `memory://`.
pub fn nacitaj_bajty(url: &str, siet: &crate::zdroj::VolbySiete) -> Result<Vec<u8>, String> {
    let a = url.trim();
    // memory://<údaje> – zvyšok adresy sú doslova údaje (mpv, DOCS/man/mpv.rst „Protocols“)
    if let Some(d) = url.strip_prefix("memory://") {
        return Ok(d.as_bytes().to_vec());
    }
    let male = a.to_ascii_lowercase();
    if male.starts_with("http://") || male.starts_with("https://") {
        return crate::zdroj::stiahni_cele(a, siet, NAJVIAC_BAJTOV).map_err(|e| e.to_string());
    }
    let cesta = crate::zdroj::cesta_z_file_uri(a).unwrap_or_else(|| a.to_string());
    let m = std::fs::metadata(&cesta).map_err(|e| format!("{cesta}: {e}"))?;
    if m.len() > NAJVIAC_BAJTOV as u64 {
        return Err(format!("{cesta}: titulky majú {} B, najviac {NAJVIAC_BAJTOV} B", m.len()));
    }
    std::fs::read(&cesta).map_err(|e| format!("{cesta}: {e}"))
}

/// Rozloží externé titulky (formát podľa obsahu – WebVTT, SRT, ASS/SSA).
pub fn rozober(bajty: &[u8]) -> Result<Titulky, String> {
    titulky::rozober(bajty).map_err(|e| e.to_string())
}

/// Meno stopy zo súboru (posledná časť cesty bez otázky).
pub fn meno_suboru(url: &str) -> String {
    if url.starts_with("memory://") {
        return "memory".into();
    }
    let bez = url.split(['?', '#']).next().unwrap_or(url);
    bez.rsplit(['/', '\\']).find(|c| !c.is_empty()).unwrap_or(bez).to_string()
}

// ---------------------------------------------------------------------------------------------- výber

/// Výber stopy titulkov, ktorý klient posiela prehrávaču.
#[derive(Debug, Clone)]
pub enum VyberTitulkov {
    Ziadne,
    /// stopa kontajnera (index ako `ff-index`)
    Vnutorna(usize),
    /// externé titulky (`kluc` = jedinečné číslo načítania – `sub-reload` dá nové)
    Externa {
        kluc: u64,
        titulky: Arc<Titulky>,
    },
}

impl VyberTitulkov {
    /// Kľúč na porovnanie (posiela sa len zmena).
    pub fn kluc(&self) -> (u8, u64) {
        match self {
            VyberTitulkov::Ziadne => (0, 0),
            VyberTitulkov::Vnutorna(i) => (1, *i as u64),
            VyberTitulkov::Externa { kluc, .. } => (2, *kluc),
        }
    }
}

/// Externá stopa titulkov (patrí k jednému súboru – generácii klienta).
#[derive(Debug, Clone)]
pub struct ExternaStopa {
    pub generacia: u64,
    /// id v `track-list` (za stopami titulkov kontajnera)
    pub id: i64,
    pub kluc: u64,
    pub url: String,
    pub titul: Option<String>,
    pub jazyk: Option<String>,
    pub kodek: &'static str,
    pub titulky: Arc<Titulky>,
}

// ---------------------------------------------------------------------------------------------- obsah a schránka

/// Čo je práve na obrazovke.
#[derive(Debug, Clone, PartialEq)]
pub enum ObsahTitulkov {
    /// riadky textu (bez formátu)
    Text(Vec<String>),
    /// obrázky PGS v súradniciach videa `video`
    Obraz { video: (u16, u16), obrazky: Arc<Vec<ObrazokPgs>> },
}

/// Schránka titulkov pre vykresľovanie: obsah, poradie zmeny a voľby kreslenia (`sub-visibility`, `sub-scale`,
/// `sub-pos`). Vykresľovacie vlákno ju číta bez zámku jadra klienta.
#[derive(Debug)]
pub struct VystupTitulkov {
    obsah: Mutex<(Option<Arc<ObsahTitulkov>>, Volby)>,
    poradie: AtomicU64,
}

/// Voľby kreslenia titulkov.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volby {
    pub viditelne: bool,
    pub mierka: f64,
    /// `sub-pos`: 100 = dole, 0 = hore (percentá výšky obrazu)
    pub poloha: f64,
}

impl Default for Volby {
    fn default() -> Self {
        Volby { viditelne: true, mierka: 1.0, poloha: 100.0 }
    }
}

impl Default for VystupTitulkov {
    fn default() -> Self {
        VystupTitulkov::novy()
    }
}

impl VystupTitulkov {
    pub fn novy() -> VystupTitulkov {
        VystupTitulkov { obsah: Mutex::new((None, Volby::default())), poradie: AtomicU64::new(0) }
    }

    /// Nový obsah; `true` = zmenil sa (treba prekresliť).
    pub fn zobraz(&self, o: Option<ObsahTitulkov>) -> bool {
        let mut g = zamkni(&self.obsah);
        if g.0.as_deref() == o.as_ref() {
            return false;
        }
        g.0 = o.map(Arc::new);
        self.poradie.fetch_add(1, Ordering::AcqRel);
        true
    }

    /// Nové voľby; `true` = zmenili sa a niečo je na obrazovke (treba prekresliť).
    pub fn nastav_volby(&self, v: Volby) -> bool {
        let mut g = zamkni(&self.obsah);
        if g.1 == v {
            return false;
        }
        g.1 = v;
        self.poradie.fetch_add(1, Ordering::AcqRel);
        g.0.is_some()
    }

    pub fn aktualne(&self) -> (Option<Arc<ObsahTitulkov>>, Volby) {
        let g = zamkni(&self.obsah);
        (g.0.clone(), g.1)
    }

    /// Číslo poslednej zmeny (obsah alebo voľby).
    pub fn poradie(&self) -> u64 {
        self.poradie.load(Ordering::Acquire)
    }
}

// ---------------------------------------------------------------------------------------------- stav v čase

/// Zmena titulkov pre vlastnosti klienta.
#[derive(Debug, Clone, PartialEq)]
pub struct ZmenaTitulkov {
    pub text: String,
    /// `sub-start`, `sub-end` (s, os `time-pos`); `None` = nič nie je zobrazené
    pub od_do: Option<(f64, f64)>,
    pub obsah: Option<ObsahTitulkov>,
}

/// Zdroj udalostí titulkov.
#[derive(Debug)]
enum Zdroj {
    Externe(Arc<Titulky>),
    /// textová stopa kontajnera – udalosti z paketov (zoradené podľa začiatku)
    VnutornyText {
        ass: Option<HlavickaAss>,
        udalosti: Vec<Titulok>,
    },
    /// PGS – skupiny zobrazenia v poradí času a práve zobrazená
    Pgs {
        dekoder: Box<DekoderPgs>,
        fronta: VecDeque<(i64, ObsahTitulkov)>,
        aktualne: Option<ObsahTitulkov>,
    },
    /// kodek bez dekodéra (DVB, VobSub) – nič sa nezobrazí
    Bez,
}

/// Trvanie textovej udalosti bez trvania z kontajnera.
const PREDVOLENE_TRVANIE_NS: i64 = 4_000_000_000;
/// Najviac udalostí textovej stopy kontajnera v pamäti (staršie sa zahodia).
const NAJVIAC_UDALOSTI: usize = 4096;
/// Najviac čakajúcich skupín PGS.
const NAJVIAC_PGS: usize = 64;

/// Stav jednej stopy titulkov vo vlákne prehrávača.
#[derive(Debug)]
pub struct StavTitulkov {
    zdroj: Zdroj,
    posledna: Option<ZmenaTitulkov>,
}

/// Text riadku z úsekov (bez formátu).
fn text_riadku(r: &[Usek]) -> String {
    r.iter().map(|u| u.text.as_str()).collect()
}

/// Text úsekov udalosti – kurzíva a farby sa v `sub-text` strácajú (ako mpv).
fn riadky_udalosti(t: &Titulok) -> Vec<String> {
    t.riadky.iter().map(|r| text_riadku(r)).collect()
}

/// Text paketu textovej stopy: MP4 `tx3g` (2 B dĺžka + UTF-8, ISO/IEC 14496-17), `wvtt` (rámčeky `vttc` → `payl`,
/// ISO/IEC 14496-30), inak UTF-8 priamo (Matroska `S_TEXT/UTF8`).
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
            let typ = &d[i + 4..i + 8];
            if typ == b"vttc" {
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
            return String::from_utf8_lossy(&d[2..2 + n]).into_owned();
        }
    }
    String::from_utf8_lossy(d).into_owned()
}

impl StavTitulkov {
    /// Externé titulky.
    pub fn externe(t: Arc<Titulky>) -> StavTitulkov {
        StavTitulkov { zdroj: Zdroj::Externe(t), posledna: None }
    }

    /// Stopa kontajnera; `None` pre stopu, ktorá nie je titulky.
    pub fn zo_stopy(s: &Stopa) -> StavTitulkov {
        let zdroj = match s.kodek {
            Kodek::TextUtf8 => Zdroj::VnutornyText { ass: None, udalosti: Vec::new() },
            Kodek::Ass => {
                let h = String::from_utf8_lossy(&s.konfiguracia);
                Zdroj::VnutornyText { ass: Some(titulky::ass::rozober_hlavicku(&h)), udalosti: Vec::new() }
            }
            Kodek::Pgs => {
                Zdroj::Pgs { dekoder: Box::new(DekoderPgs::novy()), fronta: VecDeque::new(), aktualne: None }
            }
            _ => Zdroj::Bez,
        };
        StavTitulkov { zdroj, posledna: None }
    }

    /// Má stopa dekodér (DVB, VobSub zatiaľ nie)?
    pub fn ma_dekoder(&self) -> bool {
        !matches!(self.zdroj, Zdroj::Bez)
    }

    /// Pakety stopy kontajnera (časy v ns osi kontajnera; `zaciatok_ns` = začiatok osi `time-pos`).
    pub fn pakety(&mut self, pakety: Vec<PaketTitulkov>, zaciatok_ns: i64) {
        for p in pakety {
            let Some(pts) = p.pts_ns.map(|t| t - zaciatok_ns) else { continue };
            match &mut self.zdroj {
                Zdroj::VnutornyText { ass, udalosti } => {
                    let do_ns = pts + p.trvanie_ns.filter(|&t| t > 0).unwrap_or(PREDVOLENE_TRVANIE_NS);
                    let t = match ass {
                        Some(h) => h.udalost_matroska(&String::from_utf8_lossy(&p.data), pts, do_ns),
                        None => {
                            let (riadky, _) = titulky::srt::text_na_riadky(&text_paketu(&p.data));
                            Titulok { od_ns: pts, do_ns, riadky, poloha: Poloha::Predvolena, id: None }
                        }
                    };
                    if t.riadky.iter().all(|r| text_riadku(r).trim().is_empty()) {
                        continue;
                    }
                    let i = udalosti.partition_point(|u| u.od_ns <= t.od_ns);
                    // ten istý paket po posune znova – nepridať dvakrát
                    if udalosti[..i].iter().rev().take_while(|u| u.od_ns == t.od_ns).any(|u| *u == t) {
                        continue;
                    }
                    udalosti.insert(i, t);
                    if udalosti.len() > NAJVIAC_UDALOSTI {
                        udalosti.remove(0);
                    }
                }
                Zdroj::Pgs { dekoder, fronta, .. } => {
                    let Ok(segmenty) = segmenty_bloku(&p.data) else { continue };
                    let ms = (pts.max(0) / 1_000_000) as u64;
                    for (druh, d) in segmenty {
                        if let Ok(Some(z)) = dekoder.segment(druh, d, ms) {
                            let obsah = ObsahTitulkov::Obraz { video: z.video, obrazky: Arc::new(z.obrazky) };
                            let i = fronta.partition_point(|(t, _)| *t <= pts);
                            fronta.insert(i, (pts, obsah));
                            if fronta.len() > NAJVIAC_PGS {
                                fronta.pop_front();
                            }
                        }
                    }
                }
                Zdroj::Externe(_) | Zdroj::Bez => {}
            }
        }
    }

    /// Po posune: udalosti stopy kontajnera sa prečítajú znova (dekodér PGS začne novú epochu).
    pub fn posun(&mut self) {
        match &mut self.zdroj {
            Zdroj::VnutornyText { udalosti, .. } => udalosti.clear(),
            Zdroj::Pgs { dekoder, fronta, aktualne } => {
                **dekoder = DekoderPgs::novy();
                fronta.clear();
                *aktualne = None;
            }
            _ => {}
        }
        self.posledna = None;
    }

    /// Stav v čase `t_ns` (os `time-pos`, už s `sub-delay`); `Some` len pri zmene.
    pub fn v_case(&mut self, t_ns: i64) -> Option<ZmenaTitulkov> {
        let z = self.vypocitaj(t_ns);
        if self.posledna.as_ref() == Some(&z) {
            return None;
        }
        self.posledna = Some(z.clone());
        Some(z)
    }

    fn vypocitaj(&mut self, t_ns: i64) -> ZmenaTitulkov {
        let textove = |udalosti: &mut dyn Iterator<Item = &Titulok>| {
            let mut riadky = Vec::new();
            let mut od_do: Option<(f64, f64)> = None;
            for u in udalosti {
                riadky.extend(riadky_udalosti(u));
                let (a, b) = (u.od_ns as f64 / 1e9, u.do_ns as f64 / 1e9);
                od_do = Some(od_do.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
            }
            riadky.retain(|r| !r.trim().is_empty());
            let text = riadky.join("\n");
            let obsah = (!riadky.is_empty()).then_some(ObsahTitulkov::Text(riadky));
            ZmenaTitulkov { text, od_do: obsah.as_ref().and(od_do), obsah }
        };
        match &mut self.zdroj {
            Zdroj::Externe(t) => textove(&mut t.v_case(t_ns)),
            Zdroj::VnutornyText { udalosti, .. } => {
                // staré udalosti (viac ako 60 s pred časom) sa zahodia
                let stare = udalosti.partition_point(|u| u.do_ns < t_ns - 60_000_000_000);
                if stare > 0 {
                    udalosti.drain(..stare);
                }
                textove(&mut udalosti.iter().filter(|u| u.od_ns <= t_ns && t_ns < u.do_ns))
            }
            Zdroj::Pgs { fronta, aktualne, .. } => {
                while fronta.front().is_some_and(|(t, _)| *t <= t_ns) {
                    if let Some((_, o)) = fronta.pop_front() {
                        let prazdne =
                            matches!(&o, ObsahTitulkov::Obraz { obrazky, .. } if obrazky.is_empty());
                        *aktualne = (!prazdne).then_some(o);
                    }
                }
                ZmenaTitulkov { text: String::new(), od_do: None, obsah: aktualne.clone() }
            }
            Zdroj::Bez => ZmenaTitulkov { text: String::new(), od_do: None, obsah: None },
        }
    }
}

/// Vlastnosti klienta zo zmeny (`sub-text`, `sub-start`, `sub-end`).
pub fn vlastnosti_zmeny(z: &ZmenaTitulkov, druha: bool) -> Vec<(&'static str, Hodnota)> {
    if druha {
        return vec![("secondary-sub-text", Hodnota::text(z.text.clone()))];
    }
    let (a, b) = match z.od_do {
        Some((a, b)) => (Hodnota::Desatinne(a), Hodnota::Desatinne(b)),
        None => (Hodnota::Nic, Hodnota::Nic),
    };
    vec![("sub-text", Hodnota::text(z.text.clone())), ("sub-start", a), ("sub-end", b)]
}

// ---------------------------------------------------------------------------------------------- kreslenie

/// Bitmapa titulkov v súradniciach rámca: RGBA s predvynásobenou priehľadnosťou (R·A, G·A, B·A, A).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmapa {
    pub x: i32,
    pub y: i32,
    pub sirka: usize,
    pub vyska: usize,
    pub rgba: Vec<u8>,
}

/// Obdĺžnik videa v rámci `w`×`h` so zachovaným pomerom strán (ako kreslenie snímky); bez videa celý rámec.
pub fn obdlznik_videa(video: Option<(u32, u32)>, w: usize, h: usize) -> (f64, f64, f64, f64) {
    match video {
        Some((sw, sh)) if sw > 0 && sh > 0 && w > 0 && h > 0 => {
            let (sw, sh) = (sw as usize, sh as usize);
            let (ow, oh) =
                if w * sh <= h * sw { (w, (w * sh / sw).max(1)) } else { ((h * sw / sh).max(1), h) };
            (((w - ow) / 2) as f64, ((h - oh) / 2) as f64, ow as f64, oh as f64)
        }
        _ => (0.0, 0.0, w as f64, h as f64),
    }
}

thread_local! {
    /// Písmo STONKA vykresľovacieho vlákna (pamäť znakov pre jednu veľkosť – pri inej sa vytvorí znova).
    static PISMO: std::cell::RefCell<(u32, Pismo)> = std::cell::RefCell::new((0, Pismo::stonka()));
}

/// Zalomí riadok na slová, aby sa zmestil do šírky `max`.
fn zalom(p: &Pismo, riadok: &str, max: f32, velkost: f32, hrubka: f32) -> Vec<String> {
    let mut v = Vec::new();
    let mut akt = String::new();
    for slovo in riadok.split(' ').filter(|s| !s.is_empty()) {
        let skuska = if akt.is_empty() { slovo.to_string() } else { format!("{akt} {slovo}") };
        if !akt.is_empty() && p.sirka(&skuska, velkost, hrubka) > max {
            v.push(std::mem::take(&mut akt));
            akt = slovo.to_string();
        } else {
            akt = skuska;
        }
    }
    if !akt.is_empty() {
        v.push(akt);
    }
    v
}

/// Nakreslí riadok po znakoch (pero podľa hrúbky výplne, kresba hrúbkou `hrubka_kresby` – obrys aj výplň sedia).
#[allow(clippy::too_many_arguments)]
fn kresli_riadok(
    pl: &mut Platno,
    p: &Pismo,
    t: &str,
    x: f32,
    zakladna: f32,
    velkost: f32,
    hrubka: f32,
    hrubka_kresby: f32,
) {
    let mut pero = x;
    let mut b = [0u8; 4];
    for c in t.chars() {
        if c != ' ' && c != '\u{a0}' {
            pl.text(p, c.encode_utf8(&mut b), pero, zakladna, velkost, hrubka_kresby, 0xFFFFFF);
        }
        pero += p.posun(c, velkost, hrubka);
    }
}

/// Textové titulky do bitmapy: rámec `w`×`h`, obdĺžnik videa `v` (x, y, šírka, výška).
fn rastruj_text(riadky: &[String], v: (f64, f64, f64, f64), w: usize, h: usize, o: Volby) -> Option<Bitmapa> {
    let (vx, vy, vw, vh) = v;
    let mierka = o.mierka.clamp(0.1, 10.0) as f32;
    // výška veľkého písmena ≈ 5 % výšky obrazu (mpv: sub-font-size 55 v 720 riadkoch), obrys 3/720, okraj 22/720
    let velkost = (vh as f32 * 0.05 * mierka).max(6.0);
    let hrubka = (velkost * 0.11).max(1.2);
    let obrys = (vh as f32 * 3.0 / 720.0 * mierka).max(1.0);
    let okraj = vh as f32 * 22.0 / 720.0;
    let kluc = velkost.to_bits();
    PISMO.with(|bunka| {
        let mut g = bunka.borrow_mut();
        if g.0 != kluc {
            *g = (kluc, Pismo::stonka());
        }
        let p = &g.1;
        let max = (vw as f32 * 0.9).max(velkost * 4.0);
        let mut zalomene = Vec::new();
        for r in riadky {
            zalomene.extend(zalom(p, r, max, velkost, hrubka));
        }
        if zalomene.is_empty() {
            return None;
        }
        let pad = (obrys + hrubka).ceil() + 2.0;
        let lh = (HORE - DOLE) * velkost * 0.92 + 2.0 * obrys;
        let sirky: Vec<f32> = zalomene.iter().map(|r| p.sirka(r, velkost, hrubka)).collect();
        let bw = (sirky.iter().cloned().fold(0.0, f32::max) + 2.0 * pad).ceil() as usize;
        let bh = (zalomene.len() as f32 * lh + 2.0 * pad).ceil() as usize;
        if bw == 0 || bh == 0 || bw > 16384 || bh > 16384 {
            return None;
        }
        let mut obrysova = Platno::nove(bw, bh, 0);
        let mut vypln = Platno::nove(bw, bh, 0);
        for (i, (r, sw)) in zalomene.iter().zip(&sirky).enumerate() {
            let x = (bw as f32 - sw) / 2.0;
            let zakladna = pad + i as f32 * lh + HORE * velkost * 0.92;
            kresli_riadok(&mut obrysova, p, r, x, zakladna, velkost, hrubka, hrubka + 2.0 * obrys);
            kresli_riadok(&mut vypln, p, r, x, zakladna, velkost, hrubka, hrubka);
        }
        let mut rgba = vec![0u8; bw * bh * 4];
        for (i, (o, f)) in obrysova.body.iter().zip(&vypln.body).enumerate() {
            let (o, f) = (o & 0xFF, f & 0xFF);
            // biela výplň nad čiernym obrysom: farba = f (predvynásobená), krytie = f + o·(1 − f)
            let a = f + o * (255 - f) / 255;
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[f as u8, f as u8, f as u8, a as u8]);
        }
        let poloha = o.poloha.clamp(0.0, 150.0) as f32 / 100.0;
        let spodok = vy as f32 + vh as f32 * poloha - okraj + pad;
        let x = vx as f32 + (vw as f32 - bw as f32) / 2.0;
        let y = (spodok - bh as f32).min(h as f32 - bh as f32).max(0.0);
        let x = x.clamp(0.0, (w as f32 - bw as f32).max(0.0));
        Some(Bitmapa { x: x.round() as i32, y: y.round() as i32, sirka: bw, vyska: bh, rgba })
    })
}

/// Obrazové titulky (PGS) do bitmapy: súradnice skupiny zobrazenia zmenšené do obdĺžnika videa (najbližší bod).
fn rastruj_obraz(video: (u16, u16), obrazky: &[ObrazokPgs], v: (f64, f64, f64, f64)) -> Option<Bitmapa> {
    let (vx, vy, vw, vh) = v;
    let (pw, ph) = (video.0.max(1) as f64, video.1.max(1) as f64);
    let (sx, sy) = (vw / pw, vh / ph);
    let obl = |o: &ObrazokPgs| {
        (
            (vx + o.x as f64 * sx).floor() as i32,
            (vy + o.y as f64 * sy).floor() as i32,
            (vx + (o.x as f64 + o.sirka as f64) * sx).ceil() as i32,
            (vy + (o.y as f64 + o.vyska as f64) * sy).ceil() as i32,
        )
    };
    let mut x0 = i32::MAX;
    let mut y0 = i32::MAX;
    let mut x1 = i32::MIN;
    let mut y1 = i32::MIN;
    for o in obrazky.iter().filter(|o| o.sirka > 0 && o.vyska > 0) {
        let (a, b, c, d) = obl(o);
        x0 = x0.min(a);
        y0 = y0.min(b);
        x1 = x1.max(c);
        y1 = y1.max(d);
    }
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let (bw, bh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if bw > 16384 || bh > 16384 {
        return None;
    }
    let mut rgba = vec![0u8; bw * bh * 4];
    for o in obrazky.iter().filter(|o| o.sirka > 0 && o.vyska > 0) {
        let (a, b, c, d) = obl(o);
        for py in b..d {
            let zy = (((py as f64 + 0.5 - vy) / sy) - o.y as f64).floor();
            if zy < 0.0 || zy >= o.vyska as f64 {
                continue;
            }
            for px in a..c {
                let zx = (((px as f64 + 0.5 - vx) / sx) - o.x as f64).floor();
                if zx < 0.0 || zx >= o.sirka as f64 {
                    continue;
                }
                let argb = o.argb[zy as usize * o.sirka as usize + zx as usize];
                let al = argb >> 24;
                if al == 0 {
                    continue;
                }
                let k = |s: u32| (((argb >> s) & 0xFF) * al / 255) as u8;
                let i = ((py - y0) as usize * bw + (px - x0) as usize) * 4;
                rgba[i..i + 4].copy_from_slice(&[k(16), k(8), k(0), al as u8]);
            }
        }
    }
    Some(Bitmapa { x: x0, y: y0, sirka: bw, vyska: bh, rgba })
}

/// Bitmapa titulkov pre rámec `w`×`h` s videom rozmeru `video` (bez videa celý rámec); `None` = nič.
pub fn rastruj(
    o: &ObsahTitulkov,
    volby: Volby,
    video: Option<(u32, u32)>,
    w: usize,
    h: usize,
) -> Option<Bitmapa> {
    if !volby.viditelne || w == 0 || h == 0 {
        return None;
    }
    let v = obdlznik_videa(video, w, h);
    match o {
        ObsahTitulkov::Text(r) => rastruj_text(r, v, w, h, volby),
        ObsahTitulkov::Obraz { video, obrazky } => rastruj_obraz(*video, obrazky, v),
    }
}

/// Prikryje rámec bitmapou (predvynásobená priehľadnosť: cieľ = zdroj + cieľ·(1 − A)); `poradie` = indexy R, G, B
/// a výplne v 4 bajtoch bodu cieľa.
pub fn zloz_sw(b: &Bitmapa, w: usize, h: usize, krok: usize, poradie: [usize; 4], ciel: &mut [u8]) {
    for by in 0..b.vyska {
        let y = b.y + by as i32;
        if y < 0 || y as usize >= h {
            continue;
        }
        let riadok = y as usize * krok;
        for bx in 0..b.sirka {
            let x = b.x + bx as i32;
            if x < 0 || x as usize >= w {
                continue;
            }
            let s = &b.rgba[(by * b.sirka + bx) * 4..(by * b.sirka + bx) * 4 + 4];
            let a = s[3] as u32;
            if a == 0 {
                continue;
            }
            let i = riadok + x as usize * 4;
            for k in 0..3 {
                let d = ciel[i + poradie[k]] as u32;
                ciel[i + poradie[k]] = (s[k] as u32 + d * (255 - a) / 255).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn webvtt_srt_ass_rozbor_a_cas() {
        let vtt = b"WEBVTT\n\n00:01.000 --> 00:02.500 line:-1\n<v Ana>Ahoj <b>svet</b> &amp; dom\n\n\
                    00:03.000 --> 00:04.000\nDruh\xC3\xBD\nriadok\n";
        let t = Arc::new(rozober(vtt).unwrap());
        assert_eq!(t.format, titulky::FormatTitulkov::WebVtt);
        let mut s = StavTitulkov::externe(t);
        let z = s.v_case(1_500_000_000).unwrap();
        assert_eq!(z.text, "Ahoj svet & dom");
        assert_eq!(z.od_do, Some((1.0, 2.5)));
        assert!(s.v_case(1_600_000_000).is_none(), "bez zmeny nič");
        assert_eq!(s.v_case(3_000_000_000).unwrap().text, "Druhý\nriadok");
        let z = s.v_case(2_700_000_000).unwrap();
        assert_eq!((z.text.as_str(), z.od_do, z.obsah), ("", None, None));

        let ass = b"[Script Info]\nScriptType: v4.00+\nPlayResY: 720\n\n[V4+ Styles]\n\
            Format: Name, Fontname, Fontsize, PrimaryColour, Alignment\nStyle: Default,Arial,40,&H00FFFFFF,2\n\n\
            [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
            Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\an8\\i1}Prv\xC3\xBD\\Nriadok {\\b1}tu\xC4\x8Dne\n";
        let t = Arc::new(rozober(ass).unwrap());
        assert_eq!(meno_formatu(t.format), "ass");
        let mut s = StavTitulkov::externe(t);
        assert_eq!(s.v_case(1_000_000_000).unwrap().text, "Prvý\nriadok tučne");
        assert_eq!(s.v_case(2_000_000_000).unwrap().text, "");

        let srt = b"1\r\n00:00:00,500 --> 00:00:01,000\r\n<i>A</i> <font color=\"red\">b</font>\r\n";
        let mut s = StavTitulkov::externe(Arc::new(rozober(srt).unwrap()));
        assert_eq!(s.v_case(600_000_000).unwrap().text, "A b");
    }

    #[test]
    fn pakety_textovej_stopy_a_mp4() {
        assert_eq!(text_paketu(b"\x00\x03abc"), "abc");
        assert_eq!(text_paketu(b"Ahoj"), "Ahoj");
        let mut wvtt = Vec::new();
        let payl = [&12u32.to_be_bytes()[..], b"payl", b"Text"].concat();
        wvtt.extend((8 + payl.len() as u32).to_be_bytes());
        wvtt.extend(b"vttc");
        wvtt.extend(payl);
        assert_eq!(text_paketu(&wvtt), "Text");
        let st = Stopa::nova(3, Kodek::TextUtf8, orchidea_media::cas::zakladna_z_frekvencie(1000).unwrap());
        let mut s = StavTitulkov::zo_stopy(&st);
        let p = |t: i64, d: Option<i64>, x: &str| PaketTitulkov {
            pts_ns: Some(t),
            trvanie_ns: d,
            data: x.as_bytes().to_vec(),
        };
        // začiatok osi 1 s: paket v čase 2 s je na time-pos 1 s
        s.pakety(
            vec![p(2_000_000_000, Some(500_000_000), "<i>Raz</i>"), p(3_000_000_000, None, "Dva")],
            1_000_000_000,
        );
        assert_eq!(s.v_case(1_200_000_000).unwrap().text, "Raz");
        assert_eq!(s.v_case(1_600_000_000).unwrap().text, "");
        assert_eq!(s.v_case(2_100_000_000).unwrap().text, "Dva");
        // ten istý paket po posune sa nepridá dvakrát
        s.pakety(vec![p(3_000_000_000, None, "Dva")], 1_000_000_000);
        assert!(s.v_case(2_200_000_000).is_none());
        s.posun();
        assert_eq!(s.v_case(2_200_000_000).unwrap().text, "");
    }

    /// Text sa nakreslí do dolnej časti obrazu: biele body s čiernym obrysom, horná polovica nedotknutá.
    #[test]
    fn rastrovanie_textu_dole_s_obrysom() {
        let o = ObsahTitulkov::Text(vec!["Ahoj, svet – žltý kôň".into()]);
        let b = rastruj(&o, Volby::default(), Some((1280, 720)), 640, 360).unwrap();
        assert!(b.y > 180 && (b.y as usize + b.vyska) <= 360, "{} {}", b.y, b.vyska);
        assert!(b.sirka < 640 && b.x > 0);
        let biele = b.rgba.chunks(4).filter(|p| p[0] > 240 && p[3] > 240).count();
        let cierne = b.rgba.chunks(4).filter(|p| p[0] < 20 && p[3] > 200).count();
        assert!(biele > 100 && cierne > biele / 2, "biele {biele}, čierne {cierne}");
        // sub-scale 2 → väčší text; sub-visibility no → nič
        let v = rastruj(&o, Volby { mierka: 2.0, ..Volby::default() }, Some((1280, 720)), 640, 360).unwrap();
        assert!(v.vyska > b.vyska * 3 / 2);
        assert!(rastruj(&o, Volby { viditelne: false, ..Volby::default() }, None, 640, 360).is_none());
        // sub-pos 50 → spodok titulku v strede obrazu
        let s = rastruj(&o, Volby { poloha: 50.0, ..Volby::default() }, None, 640, 360).unwrap();
        assert!((s.y as usize + s.vyska) <= 190);
        // dlhý riadok sa zalomí
        let dlhy = ObsahTitulkov::Text(vec!["slovo ".repeat(40)]);
        let z = rastruj(&dlhy, Volby::default(), None, 640, 360).unwrap();
        assert!(z.sirka <= 640 && z.vyska > b.vyska * 2);
        let mut ciel = vec![0u8; 640 * 360 * 4];
        zloz_sw(&b, 640, 360, 640 * 4, [0, 1, 2, 3], &mut ciel);
        let svetle_dole = ciel[180 * 640 * 4..].chunks(4).filter(|p| p[0] > 200).count();
        let svetle_hore = ciel[..180 * 640 * 4].chunks(4).filter(|p| p[0] > 200).count();
        assert!(svetle_dole > 100 && svetle_hore == 0);
    }

    /// Blok PGS (segmenty: druh, dĺžka 16 b, údaje – ako v bloku Matrosky) so skupinou zobrazenia: obdĺžnik
    /// `w`×`h` bielej farby 1 na (x, y) videa 1920×1080; `w == 0` = skupina, ktorá titulky zmaže.
    fn blok_pgs(x: u16, y: u16, w: u16, h: u16) -> Vec<u8> {
        use orchidea_formaty::pgs::{END, ODS, PCS, PDS, WDS};
        let mut pcs = [1920u16.to_be_bytes(), 1080u16.to_be_bytes()].concat();
        let mut seg = Vec::new();
        if w == 0 {
            pcs.extend([0x10, 0, 2, 0x00, 0, 0, 0]);
            seg.push((PCS, pcs));
        } else {
            pcs.extend([0x10, 0, 1, 0x80, 0, 0, 1, 0, 0, 0, 0]);
            pcs.extend(x.to_be_bytes());
            pcs.extend(y.to_be_bytes());
            let mut wds = vec![1, 0];
            for c in [x, y, w, h] {
                wds.extend(c.to_be_bytes());
            }
            let mut rle = Vec::new();
            for _ in 0..h {
                rle.extend([0, 0xC0 | (w >> 8) as u8, w as u8, 1, 0, 0]);
            }
            let mut ods = vec![0, 0, 0, 0xC0];
            ods.extend(&((rle.len() + 4) as u32).to_be_bytes()[1..]);
            ods.extend(w.to_be_bytes());
            ods.extend(h.to_be_bytes());
            ods.extend(rle);
            seg.extend([(PCS, pcs), (WDS, wds), (PDS, vec![0, 0, 1, 235, 128, 128, 255]), (ODS, ods)]);
        }
        seg.push((END, Vec::new()));
        let mut d = Vec::new();
        for (druh, data) in seg {
            d.push(druh);
            d.extend((data.len() as u16).to_be_bytes());
            d.extend(data);
        }
        d
    }

    /// PGS zo stopy kontajnera: skupiny zobrazenia podľa času (zobraziť, zmazať), posun vymaže rad.
    #[test]
    fn pgs_zo_stopy_podla_casu() {
        let st = Stopa::nova(4, Kodek::Pgs, orchidea_media::cas::zakladna_z_frekvencie(1000).unwrap());
        let mut s = StavTitulkov::zo_stopy(&st);
        assert!(s.ma_dekoder());
        let p = |t: i64, d: Vec<u8>| PaketTitulkov { pts_ns: Some(t), trvanie_ns: None, data: d };
        s.pakety(
            vec![p(1_000_000_000, blok_pgs(800, 900, 320, 60)), p(3_000_000_000, blok_pgs(0, 0, 0, 0))],
            0,
        );
        assert_eq!(s.v_case(500_000_000).unwrap().obsah, None);
        let z = s.v_case(1_000_000_000).unwrap();
        let Some(ObsahTitulkov::Obraz { video, obrazky }) = &z.obsah else { panic!("{z:?}") };
        assert_eq!(*video, (1920, 1080));
        assert_eq!((obrazky[0].x, obrazky[0].y, obrazky[0].sirka, obrazky[0].vyska), (800, 900, 320, 60));
        assert!(obrazky[0].argb.iter().all(|&a| a >> 24 == 255 && a & 0xFF > 240), "biela, nepriehľadná");
        assert!(s.v_case(2_000_000_000).is_none(), "bez zmeny");
        // kreslenie do rámca 960×540: obdĺžnik na polovičných súradniciach
        let b = rastruj(z.obsah.as_ref().unwrap(), Volby::default(), Some((1920, 1080)), 960, 540).unwrap();
        assert_eq!((b.x, b.y, b.sirka, b.vyska), (400, 450, 160, 30));
        assert_eq!(s.v_case(3_000_000_000).unwrap().obsah, None, "zmazanie");
        s.pakety(vec![p(5_000_000_000, blok_pgs(10, 10, 4, 4))], 0);
        s.posun();
        assert!(s.v_case(5_000_000_000).unwrap().obsah.is_none(), "posun zahodí rad");
    }

    #[test]
    fn rastrovanie_pgs_do_obdlznika_videa() {
        // obrázok 4×2 v rohu videa 100×50; rámec 200×200 – video 200×100 v strede (okraje 50 hore a dole)
        let obr = ObrazokPgs { x: 50, y: 40, sirka: 4, vyska: 2, argb: vec![0xFFFF_0000; 8] };
        let o = ObsahTitulkov::Obraz { video: (100, 50), obrazky: Arc::new(vec![obr]) };
        let b = rastruj(&o, Volby::default(), Some((100, 50)), 200, 200).unwrap();
        assert_eq!((b.x, b.y, b.sirka, b.vyska), (100, 130, 8, 4));
        assert!(b.rgba.chunks(4).all(|p| p == [255, 0, 0, 255]));
    }
}
