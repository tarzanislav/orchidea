//! Šetrič obrazovky – **rodinný album** (nápad vlastníka 7. 12., A 7506492370): namiesto čiernej obrazovky fotky
//! rodiny z karty. Dáta (fotky z `ORCHIDEA/ALBUM/` na 2. oddiele, zmenšenie na rozmer obrazovky, poradie,
//! nastavenia na karte, `/api/nastavenia`, Setup) robí hostiteľ (A); obrazovka fotku len nakreslí.
//!
//! - **Fotka na celú plochu:** pri inom pomere strán ako obrazovka sú okraje vyplnené **rozmazaným a stmaveným
//!   pozadím z tej istej fotky** (zmenšenina 48 bodov na šírku, roztiahnutá – rozmazanie bez ďalšieho výpočtu).
//! - **Hodiny a dátum fotky** (voliteľné) vľavo dole na clone, ktorej krytie sa dopočíta z fotky
//!   (`Kreslic::potrebna_clona` – text nad obrázkom vždy čitateľný).
//! - **Posun proti vypáleniu OLED:** každá fotka o pár bodov inde (9 polôh ako „Nočná orchidea“).
//! - **Prelínanie** (voliteľné, predvolene vypnuté – chladný systém): 10 snímok po 80 ms; hostiteľ pýta snímky len
//!   počas prelínania ([`SetricAlbum::potrebny_snimok`]), inak sa kreslí len pri novej fotke a raz za minútu (hodiny).
//!
//! Fotky sú súkromné – obrazovka nič nezapisuje ani nikam neposiela.

use crate::kreslenie::Vzhlad;
use crate::nastavenia::NastaveniaSetrica;
use crate::s3::Plagat;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};
use orchidea_vzhlad::prvky_tv::rez_hodin;

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Snímok prelínania (ms) a ich počet.
pub const SNIMOK_PRELINANIA_MS: u32 = 80;
const KROKOV_PRELINANIA: u8 = 10;

/// Šírka zmenšeniny pre rozmazané pozadie (body obrázka) a šírka pozadia po hladkom zväčšení (bilineárne – pri
/// kreslení sa už zväčší len štvornásobne, schodíky pod stmavením nevidno).
const SIRKA_POZADIA: usize = 48;
const SIRKA_HLADKEHO: usize = 480;

/// Fotka albumu pripravená hostiteľom.
#[derive(Debug, Clone, PartialEq)]
pub struct FotkaAlbumu {
    /// fotka zmenšená tak, aby sa zmestila do obrazovky (v obrazových bodoch obrazovky, pomer strán zachovaný)
    pub obraz: Plagat,
    /// dátum snímania z Exif (rok, mesiac, deň); `None` = neznámy (dátum sa nekreslí)
    pub datum: Option<(u16, u8, u8)>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostAlbumu {
    /// ďalšia fotka (podľa intervalu z nastavení)
    Fotka(Box<FotkaAlbumu>),
    /// raz za minútu – hodiny
    Cas { hodina: u8, minuta: u8 },
    /// ďalší snímok prelínania ([`SetricAlbum::potrebny_snimok`])
    Snimok,
}

/// Fotka s pripraveným rozmazaným pozadím.
#[derive(Debug, Clone)]
struct Pripravena {
    fotka: FotkaAlbumu,
    pozadie: Plagat,
    /// poradie fotky – posun proti vypáleniu
    poradie: u32,
}

/// Šetrič – rodinný album.
#[derive(Debug, Clone)]
pub struct SetricAlbum {
    stupnica: StupnicaTv,
    nastavenia: NastaveniaSetrica,
    fotka: Option<Pripravena>,
    predosla: Option<Pripravena>,
    /// krok prelínania (0 … `KROKOV_PRELINANIA`; na konci len nová fotka)
    krok: u8,
    cas: Option<(u8, u8)>,
    poradie: u32,
}

impl SetricAlbum {
    pub fn novy(st: StupnicaTv, nastavenia: NastaveniaSetrica) -> SetricAlbum {
        SetricAlbum {
            stupnica: st,
            nastavenia,
            fotka: None,
            predosla: None,
            krok: KROKOV_PRELINANIA,
            cas: None,
            poradie: 0,
        }
    }

    /// Je nejaká fotka (bez fotky hostiteľ ukáže šetrič „Nočná orchidea“).
    pub fn ma_fotku(&self) -> bool {
        self.fotka.is_some()
    }

    /// Za koľko ms pýta ďalší snímok prelínania; `None` = nič (kreslí sa až pri udalosti).
    pub fn potrebny_snimok(&self) -> Option<u32> {
        (self.predosla.is_some() && self.krok < KROKOV_PRELINANIA).then_some(SNIMOK_PRELINANIA_MS)
    }

    /// Udalosť; `true` = prekresliť obrazovku.
    pub fn udalost(&mut self, u: UdalostAlbumu) -> bool {
        match u {
            UdalostAlbumu::Fotka(f) => {
                self.poradie = self.poradie.wrapping_add(1);
                let nova =
                    Pripravena { pozadie: hladke(&zmensenina(&f.obraz)), fotka: *f, poradie: self.poradie };
                self.predosla = if self.nastavenia.prelinanie { self.fotka.take() } else { None };
                self.fotka = Some(nova);
                self.krok = if self.predosla.is_some() { 1 } else { KROKOV_PRELINANIA };
                true
            }
            UdalostAlbumu::Cas { hodina, minuta } => {
                let novy = Some((hodina, minuta));
                let zmena = self.cas != novy && self.nastavenia.hodiny;
                self.cas = novy;
                zmena
            }
            UdalostAlbumu::Snimok => {
                if self.potrebny_snimok().is_none() {
                    return false;
                }
                self.krok += 1;
                if self.krok >= KROKOV_PRELINANIA {
                    self.predosla = None;
                }
                true
            }
        }
    }

    /// Nakreslí šetrič v mierke `mierka` (1 = 1920 × 1080).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let mut k = Kreslic::novy(W, H, mierka, 0x000000);
        let Some(f) = &self.fotka else { return k };
        kresli_fotku(&mut k, f);
        if let Some(p) = &self.predosla {
            // prelínanie: stará fotka zhora s klesajúcim krytím
            let mut stara = Kreslic::novy(W, H, mierka, 0x000000);
            kresli_fotku(&mut stara, p);
            let a = (255 - u32::from(self.krok) * 255 / u32::from(KROKOV_PRELINANIA)) as u8;
            for (b, s) in k.p.body.iter_mut().zip(&stara.p.body) {
                *b = zmiesaj(*b, *s, a);
            }
        }
        if self.nastavenia.hodiny {
            self.kresli_hodiny(&mut k, v, f);
        }
        k
    }

    /// Hodiny a dátum fotky vľavo dole na clone dopočítanej z fotky (biely text ≥ 4,5 : 1).
    fn kresli_hodiny(&self, k: &mut Kreslic, v: &Vzhlad, f: &Pripravena) {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let rez = rez_hodin(st, 1.4);
        let (dx, dy) = posun(f.poradie);
        // tvar času ako Domov a Nočná orchidea – „09:05“ (orchidea_lokalizacia::datum::cas, kontrola šetriča H164)
        let hodiny = self.cas.map(|(h, m)| orchidea_lokalizacia::datum::cas(h, m));
        let datum = f.fotka.datum.map(|(rok, mesiac, den)| {
            orchidea_lokalizacia::datum_cislami(i32::from(rok), mesiac, den, v.jazyk)
        });
        if hodiny.is_none() && datum.is_none() {
            return;
        }
        let mut w: f32 = 0.0;
        let mut h = 0.0;
        if let Some(t) = &hodiny {
            w = w.max(k.sirka_cisel(t, rez));
            h += (HORE - DOLE) * rez.velkost;
        }
        if let Some(d) = &datum {
            w = w.max(k.sirka(d, st.text));
            h += r(12.0) + (HORE - DOLE) * st.text.velkost;
        }
        let p = r(24.0);
        let (x, y) = (TV_OKRAJ_X + dx, H - TV_OKRAJ_Y - h - 2.0 * p + dy);
        let biela = orchidea_vzhlad::tema::TEXT_NA_OBRAZE;
        let a = k.potrebna_clona(x, y, w + 2.0 * p, h + 2.0 * p, biela, 0x000000, 4.5);
        k.obdlznik_a(x, y, w + 2.0 * p, h + 2.0 * p, r(16.0), 0x000000, f32::from(a));
        let mut z = y + p;
        if let Some(t) = &hodiny {
            z += HORE * rez.velkost;
            k.cisla(t, x + p, z, rez, biela);
            z -= DOLE * rez.velkost;
        }
        if let Some(d) = &datum {
            z += r(12.0) + HORE * st.text.velkost;
            k.text(d, x + p, z, st.text, biela);
        }
    }
}

/// Fotka v strede obrazovky (s posunom) na rozmazanom stmavenom pozadí z tej istej fotky.
fn kresli_fotku(k: &mut Kreslic, f: &Pripravena) {
    let m = k.mierka;
    let o = &f.fotka.obraz;
    let (pw, ph) = (f.pozadie.w as f32, f.pozadie.h as f32);
    // pozadie: zmenšenina roztiahnutá tak, aby pokryla celú obrazovku (orez), stmavená
    let pokryt = (W / pw).max(H / ph);
    let (bw, bh) = (pw * pokryt, ph * pokryt);
    k.obraz(&f.pozadie.body, f.pozadie.w, f.pozadie.h, (W - bw) / 2.0, (H - bh) / 2.0, bw, bh, 0.0);
    k.clona(0.0, 0.0, W, H, 0x000000, 160);
    // fotka: v bodoch obrazovky (obrazové body / mierka), najviac celá obrazovka
    let zmestit = ((W * m) / o.w as f32).min((H * m) / o.h as f32).min(1.0);
    let (fw, fh) = (o.w as f32 * zmestit / m, o.h as f32 * zmestit / m);
    let (dx, dy) = posun(f.poradie);
    let x = ((W - fw) / 2.0 + dx).clamp(0.0, (W - fw).max(0.0));
    let y = ((H - fh) / 2.0 + dy).clamp(0.0, (H - fh).max(0.0));
    k.obraz(&o.body, o.w, o.h, x, y, fw, fh, 0.0);
}

/// Posun fotky a hodín proti vypáleniu OLED: 9 polôh po 8 bodoch podľa poradia fotky.
fn posun(poradie: u32) -> (f32, f32) {
    let i = poradie % 9;
    ((i % 3) as f32 * 8.0 - 8.0, (i / 3) as f32 * 8.0 - 8.0)
}

/// Zmenšenina zväčšená bilineárne na [`SIRKA_HLADKEHO`] bodov (hladké rozmazané pozadie, raz na fotku).
fn hladke(o: &Plagat) -> Plagat {
    let w = SIRKA_HLADKEHO;
    let h = ((o.h * w) / o.w.max(1)).max(1);
    let kanal = |b: u32, s: u32| ((b >> s) & 0xFF) as f32;
    let mut body = Vec::with_capacity(w * h);
    for r in 0..h {
        let fy = ((r as f32 + 0.5) * o.h as f32 / h as f32 - 0.5).clamp(0.0, (o.h - 1) as f32);
        let (y0, ty) = (fy.floor() as usize, fy.fract());
        let y1 = (y0 + 1).min(o.h - 1);
        for c in 0..w {
            let fx = ((c as f32 + 0.5) * o.w as f32 / w as f32 - 0.5).clamp(0.0, (o.w - 1) as f32);
            let (x0, tx) = (fx.floor() as usize, fx.fract());
            let x1 = (x0 + 1).min(o.w - 1);
            let [a, b, cc, d] =
                [o.body[y0 * o.w + x0], o.body[y0 * o.w + x1], o.body[y1 * o.w + x0], o.body[y1 * o.w + x1]];
            let mut v = 0u32;
            for sft in [16, 8, 0] {
                let horne = kanal(a, sft) * (1.0 - tx) + kanal(b, sft) * tx;
                let dolne = kanal(cc, sft) * (1.0 - tx) + kanal(d, sft) * tx;
                v |= ((horne * (1.0 - ty) + dolne * ty).round() as u32).min(255) << sft;
            }
            body.push(v);
        }
    }
    Plagat { body, w, h }
}

/// Zmenšenina fotky na [`SIRKA_POZADIA`] bodov na šírku priemerom blokov (rozmazané pozadie).
fn zmensenina(o: &Plagat) -> Plagat {
    let w = SIRKA_POZADIA.min(o.w.max(1));
    let h = ((o.h * w) / o.w.max(1)).max(1);
    let mut body = Vec::with_capacity(w * h);
    for r in 0..h {
        let (y0, y1) = (r * o.h / h, ((r + 1) * o.h / h).max(r * o.h / h + 1).min(o.h));
        for c in 0..w {
            let (x0, x1) = (c * o.w / w, ((c + 1) * o.w / w).max(c * o.w / w + 1).min(o.w));
            let (mut sr, mut sg, mut sb, mut n) = (0u64, 0u64, 0u64, 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let b = o.body[y * o.w + x];
                    sr += u64::from((b >> 16) & 0xFF);
                    sg += u64::from((b >> 8) & 0xFF);
                    sb += u64::from(b & 0xFF);
                    n += 1;
                }
            }
            let n = n.max(1);
            body.push((((sr / n) as u32) << 16) | (((sg / n) as u32) << 8) | (sb / n) as u32);
        }
    }
    Plagat { body, w, h }
}
