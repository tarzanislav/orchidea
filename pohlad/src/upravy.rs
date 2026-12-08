//! Základné úpravy obrázka s históriou (späť / znova): otočenie a zrkadlenie, orezanie, jas, kontrast, gama,
//! kvalitné zmenšenie; uloženie – JPEG s čisto geometrickými úpravami bezstratovo (v oblasti DCT).
//!
//! Úpravy sa robia v súradniciach obrazu postaveného podľa Exif (tak, ako ho vidno). Pri uložení sa obraz
//! vždy uloží postavený a natočenie v Exif sa nastaví na 1. Pôvodný súbor sa neprepisuje.
//!
//! Bodová úprava pracuje s kódovanými hodnotami 0–1 (ako ich vidí oko): v' = (v^(1/γ) − ½) · kontrast + ½ + jas.
//! Sýtosť (V2) tiež s kódovanými hodnotami: luma Y′ = 0,2126 R′ + 0,7152 G′ + 0,0722 B′ (koeficienty ITU-R BT.709)
//! ostane, farebný rozdiel sa násobí: C′ = Y′ + s · (C′ − Y′); mimo 0–1 sa rozdiel zmenší, aby farba ostala v rozsahu
//! (odtieň a luma sa nezmenia).
//! Teplota (V2) – vyváženie bielej v lineárnom svetle **farebného priestoru súboru** (`formaty::priestor`: základné
//! farby a prenosová krivka – sRGB, Display P3, BT.2020, ProPhoto, lineárne …): posun po Planckovej krivke (bod pri
//! teplote zdroja 2500–20 000 K → bod pri 6504 K, Bradford, `farba::teplota::planckova_krivka`), definovaný okolo D65
//! a do priestoru s inou bielou prenesený adaptáciou Bradford tam aj späť. Teplota je **stav**, nie prírastok: platí posledný krok Teplota (po poslednom
//! Obnoviť). Súbor s profilom ICC RGB: s maticou a krivkami v lineárnom priestore profilu, s tabuľkami cez spojovací
//! priestor XYZ D50 (relatívny kolorimetrický zámer); bez opisu farby (alebo profil bez spätného smeru) ako sRGB.

use crate::{nahlady, zmensenie};
use orchidea_farba::matica::M3;
use orchidea_formaty::jpeg::bezstratovo::{self, Transformacia, Vyrez};
use orchidea_formaty::obraz::{Limity, Obraz, Vzorky};
use orchidea_formaty::{Format, jpeg};
use orchidea_jadro::matematika::mocnina;
use orchidea_jadro::{Chyba, Vysledok, paralel};
use std::path::{Path, PathBuf};

/// Jedna úprava.
#[derive(Debug, Clone, PartialEq)]
pub enum Uprava {
    Transformacia(Transformacia),
    /// Orezanie (súradnice obrazu pred touto úpravou).
    Orez {
        x: usize,
        y: usize,
        sirka: usize,
        vyska: usize,
    },
    /// Jas (posun), kontrast (násobok okolo stredu), gama.
    Bodova {
        jas: f32,
        kontrast: f32,
        gama: f32,
    },
    /// Sýtosť – násobok farebného rozdielu od lumy (0 = sivá, 1 = bez zmeny, 2 = dvojnásobná).
    Sytost {
        nasobok: f32,
    },
    /// Teplota – poloha −1…1 (0 = bez zmeny, kladná = teplejší obraz); stav, platí posledná ([`teplota_zdroja`]).
    Teplota {
        poloha: f32,
    },
    /// Kvalitné zmenšenie (Lanczos v lineárnom svetle) na najdlhšiu stranu.
    Zmensi {
        max: usize,
    },
    /// Obnoviť svetlo (tlačidlo Obnoviť v paneli): bodové úpravy pred týmto krokom sa nepoužijú – presne
    /// a so späť / znova ako každý iný krok.
    ObnovSvetlo,
}

/// História úprav so späť / znova.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Historia {
    kroky: Vec<Uprava>,
    pozicia: usize,
}

impl Historia {
    /// Pridá úpravu (zahodí kroky „znova“).
    pub fn pridaj(&mut self, u: Uprava) {
        self.kroky.truncate(self.pozicia);
        self.kroky.push(u);
        self.pozicia += 1;
    }

    /// Späť; vráti, či sa niečo zmenilo.
    pub fn spat(&mut self) -> bool {
        let z = self.pozicia > 0;
        self.pozicia = self.pozicia.saturating_sub(1);
        z
    }

    /// Znova; vráti, či sa niečo zmenilo.
    pub fn znova(&mut self) -> bool {
        let z = self.pozicia < self.kroky.len();
        self.pozicia = (self.pozicia + 1).min(self.kroky.len());
        z
    }

    /// Dá sa ísť späť?
    pub fn moze_spat(&self) -> bool {
        self.pozicia > 0
    }

    /// Dá sa ísť znova?
    pub fn moze_znova(&self) -> bool {
        self.pozicia < self.kroky.len()
    }

    /// Platné úpravy (po späť / znova).
    pub fn aktivne(&self) -> &[Uprava] {
        &self.kroky[..self.pozicia]
    }

    /// Nahradí poslednú platnú úpravu (ťahanie posuvníka je jeden krok histórie); bez úprav ju pridá.
    pub fn nahrad_posledny(&mut self, u: Uprava) {
        if self.pozicia == 0 {
            return self.pridaj(u);
        }
        self.kroky.truncate(self.pozicia);
        self.kroky[self.pozicia - 1] = u;
    }

    /// Účinné úpravy na použitie: bez bodových úprav pred posledným „Obnoviť svetlo“ a bez neho samého.
    pub fn ucinne(&self) -> Vec<Uprava> {
        let a = self.aktivne();
        let od = a.iter().rposition(|u| *u == Uprava::ObnovSvetlo).map_or(0, |i| i + 1);
        // teplota je stav: platí len posledná (po Obnoviť)
        let teplota = a.iter().rposition(|u| matches!(u, Uprava::Teplota { .. }));
        a.iter()
            .enumerate()
            .filter(|&(i, u)| match u {
                Uprava::ObnovSvetlo => false,
                Uprava::Bodova { .. } | Uprava::Sytost { .. } => i >= od,
                Uprava::Teplota { .. } => i >= od && Some(i) == teplota,
                _ => true,
            })
            .map(|(_, u)| u.clone())
            .collect()
    }

    /// Súhrn svetla pre posuvníky: súčet jasu a súčin kontrastu a gamy účinných bodových úprav.
    pub fn svetlo(&self) -> (f32, f32, f32) {
        self.ucinne().iter().fold((0.0, 1.0, 1.0), |(j, k, g), u| match u {
            Uprava::Bodova { jas, kontrast, gama } => (j + jas, k * kontrast, g * gama),
            _ => (j, k, g),
        })
    }

    /// Teplota pre posuvník: poloha poslednej účinnej úpravy Teplota (inak 0).
    pub fn teplota(&self) -> f32 {
        self.ucinne()
            .iter()
            .rev()
            .find_map(|u| match u {
                Uprava::Teplota { poloha } => Some(*poloha),
                _ => None,
            })
            .unwrap_or(0.0)
    }

    /// Súhrn sýtosti pre posuvník: súčin násobkov účinných úprav sýtosti.
    pub fn sytost(&self) -> f32 {
        self.ucinne().iter().fold(1.0, |s, u| match u {
            Uprava::Sytost { nasobok } => s * nasobok,
            _ => s,
        })
    }

    /// Ak sú platné úpravy len geometrické s nanajvýš jedným orezaním na konci – výsledná transformácia
    /// a výrez (bezstratová cesta pre JPEG).
    pub fn bezstratova(&self) -> Option<(Transformacia, Option<Vyrez>)> {
        let mut t = Transformacia::Ziadna;
        let mut vyrez = None;
        for u in &self.ucinne() {
            match u {
                Uprava::Transformacia(x) if vyrez.is_none() => t = t.potom(*x),
                Uprava::Orez { x, y, sirka, vyska } if vyrez.is_none() => {
                    vyrez = Some(Vyrez { x: *x, y: *y, sirka: *sirka, vyska: *vyska })
                }
                _ => return None,
            }
        }
        Some((t, vyrez))
    }
}

/// Geometrická transformácia v bodoch.
pub fn transformuj(o: &Obraz, t: Transformacia) -> Vysledok<Obraz> {
    let n = match t {
        Transformacia::Ziadna => return Ok(o.clone()),
        Transformacia::ZrkadloVodorovne => 2,
        Transformacia::Otoc180 => 3,
        Transformacia::ZrkadloZvisle => 4,
        Transformacia::Transpozicia => 5,
        Transformacia::Otoc90 => 6,
        Transformacia::Transverzia => 7,
        Transformacia::Otoc270 => 8,
    };
    // natočenie Exif n je presne transformácia, ktorá obraz postaví – použije sa tá istá funkcia
    let mut x = o.clone();
    x.metadata.natocenie = n;
    let mut r = nahlady::natoc(&x)?;
    r.metadata.natocenie = o.metadata.natocenie;
    Ok(r)
}

/// Orezanie na obdĺžnik (orezaný na obraz).
pub fn orez(o: &Obraz, x: usize, y: usize, sirka: usize, vyska: usize) -> Vysledok<Obraz> {
    if x >= o.sirka || y >= o.vyska || sirka == 0 || vyska == 0 {
        return Err(Chyba::MimoRozsahu("orezanie mimo obrazu".into()));
    }
    let (w, h) = (sirka.min(o.sirka - x), vyska.min(o.vyska - y));
    let k = o.kanaly();
    fn vyber<T: Copy>(d: &[T], sw: usize, k: usize, x: usize, y: usize, w: usize, h: usize) -> Vec<T> {
        (y..y + h).flat_map(|r| d[(r * sw + x) * k..(r * sw + x + w) * k].iter().copied()).collect()
    }
    let vz = match &o.vzorky {
        Vzorky::U8(d) => Vzorky::U8(vyber(d, o.sirka, k, x, y, w, h)),
        Vzorky::U16(d) => Vzorky::U16(vyber(d, o.sirka, k, x, y, w, h)),
        Vzorky::F32(d) => Vzorky::F32(vyber(d, o.sirka, k, x, y, w, h)),
    };
    let mut r = Obraz::novy(w, h, o.model, o.alfa, vz)?;
    r.mena_kanalov = o.mena_kanalov.clone();
    r.bitov = o.bitov;
    r.farba = o.farba.clone();
    r.metadata = o.metadata.clone();
    Ok(r)
}

/// Bodová úprava jasu, kontrastu a gamy (alfa sa nemení).
/// Bodová úprava hodnoty 0–1 (pred orezaním na 0–1): gama, potom kontrast okolo stredu a jas.
fn bodova_hodnota(v: f32, jas: f32, kontrast: f32, gama: f32) -> f32 {
    let g = if gama > 0.0 { mocnina(v.max(0.0) as f64, 1.0 / gama as f64) as f32 } else { v };
    (g - 0.5) * kontrast + 0.5 + jas
}

/// Tabuľka bodovej úpravy pre 8-bitové hodnoty – tá istá ako v [`bodova`] (živý náhľad posuvníka v Pohľade).
pub fn tabulka_bodovej(jas: f32, kontrast: f32, gama: f32) -> [u8; 256] {
    let mut t = [0u8; 256];
    for (i, x) in t.iter_mut().enumerate() {
        *x = (bodova_hodnota(i as f32 / 255.0, jas, kontrast, gama).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    t
}

/// `v.round()` pre v ≥ 0 bez volania `roundf` z knižnice (bit po bite rovnaké: v − trunc(v) je presné, polovica
/// nahor ako `round`; aj −0 dá 0).
#[inline]
pub(crate) fn zaokruhli_nezaporne(v: f32) -> u32 {
    let i = v as u32;
    if v - i as f32 >= 0.5 { i + 1 } else { i }
}

/// i / 255 pre i = 0–255 (tie isté hodnoty f32 ako delenie pri každom bode).
pub(crate) fn jedna_255() -> &'static [f32; 256] {
    static T: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    T.get_or_init(|| std::array::from_fn(|i| i as f32 / 255.0))
}

/// Body obrazu (po `k` vzorkách) po kúskoch na jadrách – bod nezávisí od susedov, výsledok je ten istý ako
/// v jednom vlákne (chladne: vlákna podľa `paralel`).
fn po_bodoch<T: Send>(d: &mut [T], k: usize, f: impl Fn(&mut [T]) + Sync) {
    const BODOV: usize = 1 << 14;
    paralel::pre_kusy(d, k * BODOV, |_, kus| {
        for p in kus.chunks_exact_mut(k) {
            f(p);
        }
    });
}

pub fn bodova(o: &Obraz, jas: f32, kontrast: f32, gama: f32) -> Obraz {
    let f = |v: f32| -> f32 { bodova_hodnota(v, jas, kontrast, gama) };
    let k = o.kanaly();
    let alfa = o.alfa.then_some(k - 1);
    let mut r = o.clone();
    match &mut r.vzorky {
        Vzorky::U8(d) => {
            let t = tabulka_bodovej(jas, kontrast, gama);
            // bez alfy každá vzorka tabuľkou (kúsky ľubovoľnej dĺžky), s alfou po bodoch
            let k = if alfa.is_some() { k } else { 1 };
            po_bodoch(d, k, |p| {
                for (i, x) in p.iter_mut().enumerate() {
                    if Some(i) != alfa {
                        *x = t[*x as usize];
                    }
                }
            });
        }
        Vzorky::U16(d) => {
            let t: Vec<u16> = (0..65536)
                .map(|i| (f(i as f32 / 65535.0).clamp(0.0, 1.0) * 65535.0).round() as u16)
                .collect();
            po_bodoch(d, k, |p| {
                for (i, x) in p.iter_mut().enumerate() {
                    if Some(i) != alfa {
                        *x = t[*x as usize];
                    }
                }
            });
        }
        Vzorky::F32(d) => {
            po_bodoch(d, k, |p| {
                for (i, x) in p.iter_mut().enumerate() {
                    if Some(i) != alfa {
                        *x = f(*x);
                    }
                }
            });
        }
    }
    r
}

/// Úprava je bez účinku (neutrálny krok ťahania posuvníka).
pub fn neutralna(u: &Uprava) -> bool {
    match u {
        Uprava::Bodova { jas, kontrast, gama } => {
            jas.abs() < 1e-6 && (kontrast - 1.0).abs() < 1e-6 && (gama - 1.0).abs() < 1e-6
        }
        Uprava::Sytost { nasobok } => (nasobok - 1.0).abs() < 1e-6,
        Uprava::Teplota { poloha } => poloha.abs() < 1e-6,
        _ => false,
    }
}

/// Tabuľky živého náhľadu matice v lineárnom sRGB (teplota): 8-bitová hodnota → lineárne svetlo (256) a lineárne
/// svetlo v 4096 krokoch → 8-bitová hodnota (procesor aj kernel GPU používajú tie isté).
pub fn tabulky_nahladu_matice() -> &'static (Vec<f32>, Vec<u8>) {
    static T: std::sync::OnceLock<(Vec<f32>, Vec<u8>)> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let srgb = orchidea_farba::Prenos::Srgb;
        let lin = (0..256).map(|i| srgb.do_linearneho(i as f64 / 255.0) as f32).collect();
        let kod = (0..4096).map(|i| (srgb.z_linearneho(i as f64 / 4095.0) * 255.0).round() as u8).collect();
        (lin, kod)
    })
}

/// Sýtosť jedného bodu (kódované hodnoty 0–1): luma podľa BT.709 ostane, farebný rozdiel × `s`; ak by zložka
/// vyšla mimo 0–1, rozdiel sa zmenší tak, aby najkrajnejšia zložka bola práve na okraji (odtieň aj luma ostanú).
pub fn sytost_bodu(r: f32, g: f32, b: f32, s: f32) -> [f32; 3] {
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let d = [r - y, g - y, b - y];
    let mut k = s.max(0.0);
    for x in d {
        let v = y + k * x;
        if v > 1.0 && x > 0.0 {
            k = k.min((1.0 - y) / x);
        } else if v < 0.0 && x < 0.0 {
            k = k.min(-y / x);
        }
    }
    [y + k * d[0], y + k * d[1], y + k * d[2]]
}

/// Mired (10⁶ / K) bieleho bodu D65 (6504 K) – stred posuvníka Teplota.
const MIRED_D65: f64 = 1e6 / 6504.0;

/// Teplota svetla pri snímaní (K) pre polohu posuvníka −1…1: lineárne v mired (rovnomernejšie pre oko ako
/// v kelvinoch) od 2500 K (−1, žiarovka – obraz sa ochladí) cez 6504 K (0, bez zmeny) po 20 000 K (+1, obraz
/// teplejší).
pub fn teplota_zdroja(poloha: f32) -> f64 {
    let v = poloha.clamp(-1.0, 1.0) as f64;
    let mired =
        if v >= 0.0 { MIRED_D65 - v * (MIRED_D65 - 50.0) } else { MIRED_D65 - v * (400.0 - MIRED_D65) };
    1e6 / mired
}

/// Matica teploty v lineárnom sRGB (Bradford); pri polohe 0 `None` (bez zmeny).
pub fn matica_teploty(poloha: f32) -> Option<[[f64; 3]; 3]> {
    matica_teploty_v(&orchidea_farba::primarne::SRGB, poloha)
}

/// Matica teploty v CIE XYZ pri bielej `biely`: posun po Planckovej krivke – adaptácia Bradford z bodu krivky pri
/// teplote zdroja na bod krivky pri 6504 K (v strede bez zmeny, bez skoku odtieňa), definovaný okolo D65; pri inej
/// bielej cez adaptáciu Bradford biela → D65 a späť.
fn matica_teploty_xyz(biely: orchidea_farba::primarne::Xy, poloha: f32) -> Option<M3> {
    use orchidea_farba::matica::nasob;
    use orchidea_farba::primarne::{Adaptacia, D65, adaptacia, xy_na_xyz};
    use orchidea_farba::teplota::planckova_krivka;
    if poloha.abs() < 1e-6 {
        return None;
    }
    let (zdroj, stred) = (planckova_krivka(teplota_zdroja(poloha))?, planckova_krivka(6504.0)?);
    let posun = adaptacia(xy_na_xyz(zdroj), xy_na_xyz(stred), Adaptacia::Bradford);
    let do_d65 = adaptacia(xy_na_xyz(biely), xy_na_xyz(D65), Adaptacia::Bradford);
    let z_d65 = adaptacia(xy_na_xyz(D65), xy_na_xyz(biely), Adaptacia::Bradford);
    Some(nasob(&z_d65, &nasob(&posun, &do_d65)))
}

/// Matica teploty v lineárnom RGB priestoru `p` (posun v XYZ pri bielej priestoru, `matica_teploty_xyz`).
pub fn matica_teploty_v(p: &orchidea_farba::Primarne, poloha: f32) -> Option<M3> {
    use orchidea_farba::matica::nasob;
    let xyz = matica_teploty_xyz(p.biely, poloha)?;
    Some(nasob(&p.z_xyz(), &nasob(&xyz, &p.na_xyz())))
}

/// Ako sa teplota počíta pre daný obraz.
enum CestaTeploty {
    /// Matica v lineárnom priestore zariadenia a prenosové krivky kanálov (zabudované priestory, profil ICC
    /// s maticou a krivkami).
    Matica { m: M3, krivky: [orchidea_farba::Prenos; 3] },
    /// Profil ICC s tabuľkami: zariadenie → XYZ D50 (spojovací priestor profilu) → matica → späť do zariadenia.
    Pcs { profil: std::sync::Arc<orchidea_farba::Profil>, m: M3 },
}

/// Cesta teploty podľa farebného priestoru súboru (`formaty::priestor`): základné farby a krivka; profil ICC RGB
/// s oboma smermi pri relatívnom kolorimetrickom zámere – posun v spojovacom priestore (biela D50, prenesená
/// Bradfordom ako pri priestoroch s bielou D50); bez opisu farby (alebo profil bez spätného smeru) sRGB, plávajúce
/// vzorky lineárne.
fn cesta_teploty(o: &Obraz, poloha: f32) -> Option<CestaTeploty> {
    use orchidea_farba::matica::{inverzna, nasob};
    use orchidea_farba::primarne::{D50, SRGB};
    use orchidea_farba::{Prenos, Priestor, Zamer};
    let rel = Zamer::RelativnyKolorimetricky;
    let rovnake = |p: Prenos| [p.clone(), p.clone(), p];
    match orchidea_formaty::priestor::priestor(o) {
        Some(Priestor::Rgb { primarne, prenos }) => {
            Some(CestaTeploty::Matica { m: matica_teploty_v(&primarne, poloha)?, krivky: rovnake(prenos) })
        }
        Some(Priestor::Icc(p)) if p.kanalov() == 3 && p.ma_do_pcs(rel) && p.ma_z_pcs(rel) => {
            let t = matica_teploty_xyz(D50, poloha)?;
            let bez_tabuliek = !p.ma_tabulku_do_pcs(rel) && !p.ma_tabulku_z_pcs(rel);
            if bez_tabuliek
                && let (Some(mm), Some(k)) = (p.matica(), p.krivky())
                && let (Some(inv), Ok([r, g, b])) = (inverzna(&mm), <[_; 3]>::try_from(k))
            {
                let krivky = [Prenos::Krivka(r), Prenos::Krivka(g), Prenos::Krivka(b)];
                return Some(CestaTeploty::Matica { m: nasob(&inv, &nasob(&t, &mm)), krivky });
            }
            Some(CestaTeploty::Pcs { profil: p, m: t })
        }
        _ if matches!(o.vzorky, Vzorky::F32(_)) => Some(CestaTeploty::Matica {
            m: matica_teploty_v(&SRGB, poloha)?,
            krivky: rovnake(Prenos::Linearny),
        }),
        _ => {
            Some(CestaTeploty::Matica { m: matica_teploty_v(&SRGB, poloha)?, krivky: rovnake(Prenos::Srgb) })
        }
    }
}

/// Teplota celého obrazu (vyváženie bielej v lineárnom svetle; sivé obrazy a alfa bez zmeny).
pub fn teplota(o: &Obraz, poloha: f32) -> Obraz {
    let k = o.kanaly();
    let mut r = o.clone();
    if k < 3 {
        return r;
    }
    match cesta_teploty(o, poloha) {
        None => {}
        Some(CestaTeploty::Matica { m, krivky }) => teplota_maticou(&mut r, k, &m, &krivky),
        Some(CestaTeploty::Pcs { profil, m }) => {
            if !teplota_cez_pcs(&mut r, k, profil, &m)
                && let Some(m) = matica_teploty(poloha)
            {
                // prevod sa nedal zostaviť – ako sRGB
                let s = orchidea_farba::Prenos::Srgb;
                teplota_maticou(&mut r, k, &m, &[s.clone(), s.clone(), s]);
            }
        }
    }
    r
}

/// Teplota maticou v lineárnom priestore zariadenia s prenosovou krivkou každého kanála.
fn teplota_maticou(r: &mut Obraz, k: usize, m: &M3, krivky: &[orchidea_farba::Prenos; 3]) {
    use orchidea_farba::Prenos;
    let nasob = |c: [f64; 3]| -> [f64; 3] {
        [
            m[0][0] * c[0] + m[0][1] * c[1] + m[0][2] * c[2],
            m[1][0] * c[0] + m[1][1] * c[1] + m[1][2] * c[2],
            m[2][0] * c[0] + m[2][1] * c[1] + m[2][2] * c[2],
        ]
    };
    match &mut r.vzorky {
        Vzorky::U8(d) => {
            let kk = krivky.each_ref().map(|p| KrivkaKanala::nova(p, 255));
            po_bodoch(d, k, |p| {
                let c = nasob([0, 1, 2].map(|i| kk[i].lin[p[i] as usize]));
                for i in 0..3 {
                    p[i] = kk[i].kod(c[i]) as u8;
                }
            });
        }
        Vzorky::U16(d) => {
            let kk = krivky.each_ref().map(|p| KrivkaKanala::nova(p, 65535));
            po_bodoch(d, k, |p| {
                let c = nasob([0, 1, 2].map(|i| kk[i].lin[p[i] as usize]));
                for i in 0..3 {
                    p[i] = kk[i].kod(c[i]) as u16;
                }
            });
        }
        Vzorky::F32(d) => {
            // plávajúce hodnoty (HDR, OpenEXR) zvyčajne lineárne – bez orezania; s krivkou dekódovať a zakódovať
            let lin = [0, 1, 2].map(|i| krivky[i] == Prenos::Linearny);
            po_bodoch(d, k, |p| {
                let c = nasob([0, 1, 2].map(|i| {
                    if lin[i] { p[i] as f64 } else { krivky[i].do_linearneho(p[i].max(0.0) as f64) }
                }));
                for i in 0..3 {
                    p[i] = if lin[i] { c[i] as f32 } else { krivky[i].z_linearneho(c[i].max(0.0)) as f32 };
                }
            });
        }
    }
}

/// Krivka kanála pre celočíselné vzorky 0–`max`: dekódovanie tabuľkou; pri 8 bitoch kódovanie prahmi – výsledok v je
/// počet prahov lineárneho svetla krivka((v − ½) / max) pod hodnotou, to isté ako round(krivka⁻¹(c) · max) pri rastúcej
/// krivke, bez mocniny po každom bode (chladný systém). Pri 16 bitoch a pri krivke, ktorá nerastie (poškodená tabuľka
/// ICC), sa kóduje priamo – prahy 16 bitov by na zlome krivky ICC (sRGB pri 0,04045) dali v ojedinelých bodoch o 1 viac.
struct KrivkaKanala<'a> {
    krivka: &'a orchidea_farba::Prenos,
    max: f64,
    lin: Vec<f64>,
    prahy: Vec<f64>,
    rastie: bool,
    /// pre priečinok b = ⌊c · PRIECINKY⌋ počet prahov ≤ b / PRIECINKY (začiatok hľadania v [`Self::kod`])
    zaciatky: Vec<u16>,
}

/// Priečinky lineárneho svetla pre rýchle hľadanie prahu (mocnina dvoch – c · N je v f64 presné).
const PRIECINKY: usize = 4096;

impl<'a> KrivkaKanala<'a> {
    fn nova(krivka: &'a orchidea_farba::Prenos, max: u32) -> Self {
        let m = max as f64;
        let lin = (0..=max).map(|i| krivka.do_linearneho(i as f64 / m)).collect();
        let prahy: Vec<f64> = if max <= 255 {
            (0..max).map(|j| krivka.do_linearneho((j as f64 + 0.5) / m)).collect()
        } else {
            Vec::new()
        };
        let rastie = !prahy.is_empty() && prahy.windows(2).all(|w| w[0] <= w[1]);
        let zaciatky = if rastie {
            (0..=PRIECINKY)
                .map(|b| prahy.partition_point(|&t| t <= b as f64 / PRIECINKY as f64) as u16)
                .collect()
        } else {
            Vec::new()
        };
        KrivkaKanala { krivka, max: m, lin, prahy, rastie, zaciatky }
    }

    /// Počet prahov ≤ c (rastúca krivka) – to isté ako `partition_point`, len hľadanie začne v priečinku c: všetky
    /// prahy pred začiatkom sú ≤ b / N ≤ c, ďalej sa ide po jednom (v priečinku je ich len niekoľko).
    fn kod(&self, c: f64) -> u32 {
        if self.rastie {
            // záporné a NaN binárnym hľadaním (NaN: žiadny prah ≤ NaN)
            if c < 0.0 || c.is_nan() {
                return self.prahy.partition_point(|&t| t <= c) as u32;
            }
            let b = ((c * PRIECINKY as f64) as usize).min(PRIECINKY);
            let mut i = self.zaciatky[b] as usize;
            while i < self.prahy.len() && self.prahy[i] <= c {
                i += 1;
            }
            i as u32
        } else {
            (self.krivka.z_linearneho(c.clamp(0.0, 1.0)) * self.max).round() as u32
        }
    }
}

/// Teplota cez spojovací priestor profilu ICC (relatívny kolorimetrický zámer): zariadenie → XYZ D50 → matica →
/// späť; `false`, keď sa prevod nedá zostaviť (obraz sa nezmení).
fn teplota_cez_pcs(r: &mut Obraz, k: usize, profil: std::sync::Arc<orchidea_farba::Profil>, m: &M3) -> bool {
    use orchidea_farba::{Prevod, Priestor, Zamer};
    let rel = Zamer::RelativnyKolorimetricky;
    let icc = Priestor::Icc(profil);
    let (Ok(tam), Ok(spat)) =
        (Prevod::novy(&icc, &Priestor::XyzD50, rel), Prevod::novy(&Priestor::XyzD50, &icc, rel))
    else {
        return false;
    };
    let vstup: Vec<f32> = match &r.vzorky {
        Vzorky::U8(d) => d.iter().map(|&v| v as f32 / 255.0).collect(),
        Vzorky::U16(d) => d.iter().map(|&v| v as f32 / 65535.0).collect(),
        Vzorky::F32(d) => d.clone(),
    };
    let Ok(mut xyz) = tam.preved_f32(&vstup, k, k) else { return false };
    for p in xyz.chunks_exact_mut(k) {
        let c = [p[0] as f64, p[1] as f64, p[2] as f64];
        for i in 0..3 {
            p[i] = (m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2]) as f32;
        }
    }
    let Ok(von) = spat.preved_f32(&xyz, k, k) else { return false };
    match &mut r.vzorky {
        Vzorky::U8(d) => {
            for (v, n) in d.iter_mut().zip(&von) {
                *v = (n.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        Vzorky::U16(d) => {
            for (v, n) in d.iter_mut().zip(&von) {
                *v = (n.clamp(0.0, 1.0) * 65535.0).round() as u16;
            }
        }
        Vzorky::F32(d) => d.copy_from_slice(&von),
    }
    true
}

/// Sýtosť celého obrazu (sivé obrazy ostanú; alfa sa nemení).
pub fn sytost(o: &Obraz, s: f32) -> Obraz {
    let k = o.kanaly();
    let mut r = o.clone();
    if k < 3 {
        return r;
    }
    match &mut r.vzorky {
        Vzorky::U8(d) => {
            let t = jedna_255();
            po_bodoch(d, k, |p| {
                let c = sytost_bodu(t[p[0] as usize], t[p[1] as usize], t[p[2] as usize], s);
                for i in 0..3 {
                    p[i] = zaokruhli_nezaporne(c[i].clamp(0.0, 1.0) * 255.0) as u8;
                }
            })
        }
        Vzorky::U16(d) => po_bodoch(d, k, |p| {
            let c = sytost_bodu(p[0] as f32 / 65535.0, p[1] as f32 / 65535.0, p[2] as f32 / 65535.0, s);
            for i in 0..3 {
                p[i] = zaokruhli_nezaporne(c[i].clamp(0.0, 1.0) * 65535.0) as u16;
            }
        }),
        Vzorky::F32(d) => {
            // plávajúce hodnoty (HDR) bez orezania na 0–1: len násobok rozdielu od lumy
            po_bodoch(d, k, |p| {
                let y = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                for x in p.iter_mut().take(3) {
                    *x = y + s * (*x - y);
                }
            });
        }
    }
    r
}

/// Použije jednu úpravu.
pub fn aplikuj(o: &Obraz, u: &Uprava) -> Vysledok<Obraz> {
    match u {
        Uprava::Transformacia(t) => transformuj(o, *t),
        Uprava::Orez { x, y, sirka, vyska } => orez(o, *x, *y, *sirka, *vyska),
        Uprava::Bodova { jas, kontrast, gama } => Ok(bodova(o, *jas, *kontrast, *gama)),
        Uprava::Sytost { nasobok } => Ok(sytost(o, *nasobok)),
        Uprava::Teplota { poloha } => Ok(teplota(o, *poloha)),
        Uprava::Zmensi { max } => {
            let (w, h) = zmensenie::rozmer_do(o.sirka, o.vyska, *max);
            zmensenie::zmensi(o, w, h)
        }
        // samotný krok nič nemení – účinok má v `Historia::ucinne`
        Uprava::ObnovSvetlo => Ok(o.clone()),
    }
}

/// Použije všetky úpravy po rade.
pub fn aplikuj_vsetky(o: &Obraz, kroky: &[Uprava]) -> Vysledok<Obraz> {
    // prvý krok priamo z pôvodného obrazu (bez kópie navyše – pri 12 Mpx 36 MB)
    let Some((prvy, dalsie)) = kroky.split_first() else { return Ok(o.clone()) };
    let mut x = aplikuj(o, prvy)?;
    for u in dalsie {
        x = aplikuj(&x, u)?;
    }
    Ok(x)
}

/// Voľná cesta „meno_upravene.prípona“ (nič sa neprepíše).
pub fn cesta_ulozenia(zdroj: &Path, pripona: &str) -> PathBuf {
    let kmen =
        zdroj.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "obrazok".into());
    let priecinok = zdroj.parent().unwrap_or(Path::new("."));
    let mut c = priecinok.join(format!("{kmen}_upravene.{pripona}"));
    let mut n = 2;
    while c.exists() {
        c = priecinok.join(format!("{kmen}_upravene ({n}).{pripona}"));
        n += 1;
    }
    c
}

/// Výsledok uloženia.
#[derive(Debug, Clone, PartialEq)]
pub struct Ulozene {
    pub cesta: PathBuf,
    /// Uložené bezstratovo (JPEG v oblasti DCT, alebo bezstratový formát).
    pub bezstratovo: bool,
}

/// Uloží upravený obraz vedľa pôvodného súboru (`meno_upravene`). JPEG s geometrickými úpravami bezstratovo,
/// inak sa obraz upraví v plnej presnosti a uloží v pôvodnom formáte (JPEG v kvalite `kvalita_jpeg` z nastavení,
/// predvolene 92; JPEG XL ako PNG).
pub fn uloz(zdroj: &Path, kroky: &[Uprava], limity: &Limity, kvalita_jpeg: u8) -> Vysledok<Ulozene> {
    let data = std::fs::read(zdroj).map_err(|e| Chyba::VstupVystup(format!("{}: {e}", zdroj.display())))?;
    let format =
        orchidea_formaty::rozpoznaj(&data).ok_or_else(|| Chyba::PoskodeneData("neznámy formát".into()))?;
    let mut h = Historia::default();
    for u in kroky {
        h.pridaj(u.clone());
    }
    if format == Format::Jpeg
        && let Some((t, vyrez)) = h.bezstratova()
    {
        let n = orchidea_formaty::citaj(&data, limity)?.metadata.natocenie;
        let t = Transformacia::z_natocenia(n).potom(t);
        // výrez je v súradniciach prehliadača; bezstratový výsledok nemá neúplný okraj vľavo a hore
        let posun = bezstratovo::mriezka(&data, t).map_or((0, 0), |m| m.posun);
        let vyrez = vyrez.and_then(|v| {
            let (x, y) = (v.x.saturating_sub(posun.0), v.y.saturating_sub(posun.1));
            let sirka = v.sirka.saturating_sub(posun.0.saturating_sub(v.x));
            let vyska = v.vyska.saturating_sub(posun.1.saturating_sub(v.y));
            (sirka > 0 && vyska > 0).then_some(Vyrez { x, y, sirka, vyska })
        });
        let d = bezstratovo::uprav(&data, t, vyrez, true, limity)?;
        let cesta = cesta_ulozenia(zdroj, "jpg");
        std::fs::write(&cesta, d).map_err(|e| Chyba::VstupVystup(e.to_string()))?;
        return Ok(Ulozene { cesta, bezstratovo: true });
    }
    let o = orchidea_formaty::citaj(&data, limity)?;
    drop(data);
    let mut o = aplikuj_vsetky(&nahlady::natoc(&o)?, kroky)?;
    o.metadata.natocenie = 1;
    if let Some(e) = o.metadata.exif.as_mut() {
        orchidea_formaty::exif::nastav_natocenie(e, 1);
    }
    let (ciel, pripona) = match format {
        // JPEG XL a WebP zatiaľ len čítame – úpravy sa uložia bezstratovo do PNG
        Format::Jxl | Format::Webp => (Format::Png, "png"),
        Format::Png => (Format::Png, "png"),
        Format::Tiff => (Format::Tiff, "tif"),
        Format::Exr => (Format::Exr, "exr"),
        Format::Jpeg => (Format::Jpeg, "jpg"),
    };
    let d = match ciel {
        Format::Jpeg => jpeg::zapis(
            &o,
            &jpeg::NastavenieJpeg { kvalita: kvalita_jpeg.clamp(1, 100), ..Default::default() },
        )?,
        f => orchidea_formaty::zapis(&o, f)?,
    };
    let cesta = cesta_ulozenia(zdroj, pripona);
    std::fs::write(&cesta, d).map_err(|e| Chyba::VstupVystup(e.to_string()))?;
    Ok(Ulozene { cesta, bezstratovo: ciel != Format::Jpeg })
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_formaty::obraz::Model;

    /// Hľadanie prahu po priečinkoch dáva to isté ako `partition_point` – na prahoch, na hraniciach priečinkov,
    /// tesne vedľa nich, mimo 0–1 aj NaN, pre krivky s rôznym tvarom pri nule.
    #[test]
    fn kod_krivky_ako_binarne_hladanie() {
        use orchidea_farba::Prenos;
        for krivka in [
            Prenos::Srgb,
            Prenos::Bt709,
            Prenos::Gama(2.2),
            Prenos::Gama(2.6),
            Prenos::Linearny,
            Prenos::ProPhoto,
        ] {
            let kk = KrivkaKanala::nova(&krivka, 255);
            assert!(kk.rastie, "{krivka:?}");
            let mut hodnoty: Vec<f64> =
                vec![-1.0, -0.0, 0.0, 1.0, 1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
            for &t in &kk.prahy {
                hodnoty.extend([t, t.next_down(), t.next_up()]);
            }
            for b in 0..=PRIECINKY {
                let v = b as f64 / PRIECINKY as f64;
                hodnoty.extend([v, v.next_down(), v.next_up()]);
            }
            let mut x: u64 = 99;
            for _ in 0..100_000 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                hodnoty.push((x >> 11) as f64 / (1u64 << 53) as f64 * 1.2 - 0.1);
            }
            for c in hodnoty {
                assert_eq!(kk.kod(c), kk.prahy.partition_point(|&t| t <= c) as u32, "{krivka:?}: {c}");
            }
        }
    }

    #[test]
    fn historia_spat_znova() {
        let mut h = Historia::default();
        h.pridaj(Uprava::Transformacia(Transformacia::Otoc90));
        h.pridaj(Uprava::Transformacia(Transformacia::Otoc90));
        assert_eq!(h.bezstratova(), Some((Transformacia::Otoc180, None)));
        assert!(h.spat());
        assert_eq!(h.aktivne().len(), 1);
        h.pridaj(Uprava::Bodova { jas: 0.1, kontrast: 1.0, gama: 1.0 });
        assert!(!h.znova());
        assert_eq!(h.bezstratova(), None);
        assert!(h.spat() && h.spat() && !h.spat());
    }

    /// V2 – sýtosť: luma BT.709 ostane, farebný rozdiel × s; 0 = sivá; mimo rozsahu sa rozdiel zmenší (odtieň
    /// ostane); sivé obrazy a alfa bez zmeny; Obnoviť ju zruší ako bodové úpravy.
    #[test]
    fn sytost_luma_a_rozsah() {
        use orchidea_formaty::obraz::Model;
        let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        for (c, s) in
            [([0.8, 0.3, 0.2], 1.5), ([0.1, 0.6, 0.9], 0.5), ([0.9, 0.9, 0.1], 2.0), ([0.5, 0.5, 0.5], 2.0)]
        {
            let o = sytost_bodu(c[0], c[1], c[2], s);
            assert!((luma(o) - luma(c)).abs() < 1e-5, "luma ostane: {c:?} × {s} → {o:?}");
            assert!(o.iter().all(|v| (-1e-6..=1.0 + 1e-6).contains(v)), "v rozsahu: {o:?}");
            // ten istý odtieň: rozdiely od lumy sú rovnobežné s pôvodnými
            let (y, yo) = (luma(c), luma(o));
            let k = (0..3).map(|i| (o[i] - yo) * (c[i] - y)).sum::<f32>()
                / (0..3).map(|i| (c[i] - y).powi(2)).sum::<f32>().max(1e-9);
            for i in 0..3 {
                assert!(((o[i] - yo) - k * (c[i] - y)).abs() < 1e-5, "odtieň ostane: {c:?} → {o:?}");
            }
            if s <= 1.0 {
                assert!((k - s).abs() < 1e-5, "pri znížení presne × s");
            }
        }
        assert_eq!(sytost_bodu(0.8, 0.3, 0.2, 0.0), [luma([0.8, 0.3, 0.2]); 3]);
        // obraz: RGBA 8 b – alfa ostane; sivý obraz bez zmeny
        let o =
            Obraz::novy(2, 1, Model::Rgb, true, Vzorky::U8(vec![200, 80, 40, 128, 10, 20, 30, 255])).unwrap();
        let r = sytost(&o, 0.0);
        let Vzorky::U8(d) = &r.vzorky else { panic!() };
        let y0 = luma([200.0, 80.0, 40.0]).round() as u8;
        assert_eq!((d[0], d[1], d[2], d[3]), (y0, y0, y0, 128));
        assert_eq!(d[7], 255);
        let siva = Obraz::novy(2, 1, Model::Siva, false, Vzorky::U8(vec![10, 200])).unwrap();
        assert_eq!(sytost(&siva, 2.0).vzorky, siva.vzorky);
        let mut h = Historia::default();
        h.pridaj(Uprava::Sytost { nasobok: 0.5 });
        h.pridaj(Uprava::Sytost { nasobok: 1.5 });
        assert!((h.sytost() - 0.75).abs() < 1e-6);
        h.pridaj(Uprava::ObnovSvetlo);
        assert_eq!(h.sytost(), 1.0);
        assert!(h.ucinne().is_empty());
    }

    /// V2 – teplota: poloha 0 = 6504 K (bez zmeny), +1 = 20 000 K (teplejší obraz), −1 = 2500 K; stav – platí
    /// posledná; Obnoviť ju zruší; sivá ostane sivou (biela sa nemení len pri polohe 0), alfa a sivé obrazy bez zmeny.
    #[test]
    fn teplota_stav_a_smer() {
        use orchidea_formaty::obraz::Model;
        assert!((teplota_zdroja(0.0) - 6504.0).abs() < 1e-6);
        assert!(
            (teplota_zdroja(1.0) - 20_000.0).abs() < 1e-6 && (teplota_zdroja(-1.0) - 2500.0).abs() < 1e-6
        );
        assert!(teplota_zdroja(0.5) > 6504.0 && teplota_zdroja(-0.5) < 6504.0);
        assert!(matica_teploty(0.0).is_none() && matica_teploty(0.3).is_some());
        let o = Obraz::novy(2, 1, Model::Rgb, true, Vzorky::U8(vec![128, 128, 128, 77, 200, 100, 50, 255]))
            .unwrap();
        let tepla = teplota(&o, 0.5);
        let Vzorky::U8(d) = &tepla.vzorky else { panic!() };
        assert!(d[0] > d[2], "teplejšie: R > B pri sivej ({}, {}, {})", d[0], d[1], d[2]);
        assert_eq!((d[3], d[7]), (77, 255), "alfa ostane");
        let chladna = teplota(&o, -0.5);
        let Vzorky::U8(c) = &chladna.vzorky else { panic!() };
        assert!(c[2] > c[0], "chladnejšie: B > R");
        assert_eq!(teplota(&o, 0.0).vzorky, o.vzorky);
        let siva = Obraz::novy(2, 1, Model::Siva, false, Vzorky::U8(vec![10, 200])).unwrap();
        assert_eq!(teplota(&siva, 0.7).vzorky, siva.vzorky);
        // priestor súboru: v priestoroch s bielou D65 rovnaký posun v XYZ ako v sRGB; ProPhoto (D50): sivá ostane
        // pri polohe 0, pri kladnej teplejšia
        use orchidea_farba::matica::{aplikuj, nasob};
        use orchidea_farba::primarne::{BT2020, PROPHOTO, SRGB};
        let c = [0.3, 0.5, 0.2];
        let x_srgb = aplikuj(
            &nasob(&SRGB.na_xyz(), &matica_teploty_v(&SRGB, 0.6).unwrap()),
            aplikuj(&SRGB.z_xyz(), c),
        );
        let x_2020 = aplikuj(
            &nasob(&BT2020.na_xyz(), &matica_teploty_v(&BT2020, 0.6).unwrap()),
            aplikuj(&BT2020.z_xyz(), c),
        );
        assert!((0..3).all(|i| (x_srgb[i] - x_2020[i]).abs() < 1e-9), "{x_srgb:?} {x_2020:?}");
        let pp = aplikuj(&matica_teploty_v(&PROPHOTO, 0.5).unwrap(), [0.5, 0.5, 0.5]);
        assert!(pp[0] > pp[2], "ProPhoto teplejšie: {pp:?}");
        // obraz s cICP BT.2020 + lineárny prenos: použije sa priestor súboru
        let mut o2020 = Obraz::novy(1, 1, Model::Rgb, false, Vzorky::F32(vec![0.3, 0.5, 0.2])).unwrap();
        o2020.farba.cicp =
            Some(orchidea_formaty::obraz::Cicp { zakladne: 9, prenos: 8, matica: 0, plny_rozsah: true });
        let Vzorky::F32(v) = teplota(&o2020, 0.6).vzorky else { panic!() };
        let ocak = aplikuj(&matica_teploty_v(&BT2020, 0.6).unwrap(), [0.3, 0.5, 0.2]);
        assert!((0..3).all(|i| (v[i] as f64 - ocak[i]).abs() < 1e-6), "{v:?} {ocak:?}");
        // stav: platí posledná; Obnoviť zruší
        let mut h = Historia::default();
        h.pridaj(Uprava::Teplota { poloha: 0.3 });
        h.pridaj(Uprava::Bodova { jas: 0.05, kontrast: 1.0, gama: 1.0 });
        h.pridaj(Uprava::Teplota { poloha: -0.2 });
        assert_eq!(h.teplota(), -0.2);
        let t: Vec<_> = h.ucinne().into_iter().filter(|u| matches!(u, Uprava::Teplota { .. })).collect();
        assert_eq!(t, vec![Uprava::Teplota { poloha: -0.2 }]);
        h.pridaj(Uprava::ObnovSvetlo);
        assert_eq!(h.teplota(), 0.0);
        assert!(h.ucinne().is_empty());
    }

    /// Teplota pri fotke s profilom ICC: profil sRGB (matica a krivky) ako fotka označená sRGB, profil Display P3 ako
    /// cICP Display P3 (v oboch do 1/255); cesta cez spojovací priestor (profily s tabuľkami) dá to isté ako maticou.
    #[test]
    fn teplota_pri_profile_icc() {
        use orchidea_farba::icc::zapis_rgb;
        use orchidea_farba::primarne::{D50, DISPLAY_P3, SRGB};
        use orchidea_farba::{Prenos, Profil};
        use orchidea_formaty::obraz::{Cicp, Model};
        let body: Vec<u8> =
            (0..343u32).flat_map(|i| [i % 7, i / 7 % 7, i / 49].map(|v| (v * 42) as u8)).collect();
        let zaklad = Obraz::novy(343, 1, Model::Rgb, false, Vzorky::U8(body)).unwrap();
        let rozdiel = |a: &Obraz, b: &Obraz| -> i32 {
            let (Vzorky::U8(x), Vzorky::U8(y)) = (&a.vzorky, &b.vzorky) else { panic!() };
            x.iter().zip(y).map(|(&p, &q)| (p as i32 - q as i32).abs()).max().unwrap()
        };
        let mut srgb = zaklad.clone();
        srgb.farba.srgb = Some(0);
        let mut icc = zaklad.clone();
        icc.farba.icc = Some(zapis_rgb(&SRGB, &Prenos::Srgb, "sRGB"));
        let mut p3_cicp = zaklad.clone();
        p3_cicp.farba.cicp = Some(Cicp { zakladne: 12, prenos: 13, matica: 0, plny_rozsah: true });
        let mut p3_icc = zaklad.clone();
        p3_icc.farba.icc = Some(zapis_rgb(&DISPLAY_P3, &Prenos::Srgb, "Display P3"));
        for poloha in [-1.0, -0.4, 0.6, 1.0] {
            let a = teplota(&srgb, poloha);
            assert!(rozdiel(&a, &zaklad) > 10, "poloha {poloha}: niečo sa zmení");
            assert!(rozdiel(&a, &teplota(&icc, poloha)) <= 1, "poloha {poloha}: profil sRGB");
            let p3 = teplota(&p3_icc, poloha);
            assert!(rozdiel(&teplota(&p3_cicp, poloha), &p3) <= 1, "poloha {poloha}: profil Display P3");
            assert!(rozdiel(&a, &p3) > 1, "poloha {poloha}: priestor súboru sa použije");
        }
        assert!(matches!(cesta_teploty(&icc, 0.6), Some(CestaTeploty::Matica { .. })), "profil s maticou");
        // 8-bitové kódovanie prahmi = priame round(krivka⁻¹(c) · 255) bod po bode
        let m = matica_teploty(0.45).unwrap();
        let Vzorky::U8(zdroj) = &srgb.vzorky else { panic!() };
        let Vzorky::U8(prahmi) = teplota(&srgb, 0.45).vzorky else { panic!() };
        let s = Prenos::Srgb;
        for (p, q) in zdroj.chunks_exact(3).zip(prahmi.chunks_exact(3)) {
            let l = p.iter().map(|&v| s.do_linearneho(v as f64 / 255.0)).collect::<Vec<_>>();
            for i in 0..3 {
                let c = m[i][0] * l[0] + m[i][1] * l[1] + m[i][2] * l[2];
                assert_eq!(q[i], (s.z_linearneho(c.clamp(0.0, 1.0)) * 255.0).round() as u8, "{p:?}");
            }
        }
        let profil = std::sync::Arc::new(Profil::citaj(p3_icc.farba.icc.as_ref().unwrap()).unwrap());
        let mut cez_pcs = p3_icc.clone();
        assert!(teplota_cez_pcs(&mut cez_pcs, 3, profil, &matica_teploty_xyz(D50, -0.7).unwrap()));
        assert!(rozdiel(&cez_pcs, &teplota(&p3_icc, -0.7)) <= 1, "cez spojovací priestor ako maticou");
    }

    /// Posuvníky Svetla: súhrn, ťahanie ako jeden krok, Obnoviť presne (bodové úpravy pred ním sa nepoužijú).
    #[test]
    fn svetlo_obnovit_a_tahanie() {
        let b = |jas, kontrast, gama| Uprava::Bodova { jas, kontrast, gama };
        let mut h = Historia::default();
        h.pridaj(b(0.05, 1.0, 1.0));
        h.pridaj(Uprava::Transformacia(Transformacia::Otoc90));
        h.pridaj(b(0.05, 1.1, 1.0));
        h.nahrad_posledny(b(0.1, 1.2, 0.9));
        let (j, k, g) = h.svetlo();
        assert!((j - 0.15).abs() < 1e-6 && (k - 1.2).abs() < 1e-6 && (g - 0.9).abs() < 1e-6);
        assert_eq!(h.aktivne().len(), 3);
        h.pridaj(Uprava::ObnovSvetlo);
        assert_eq!(h.svetlo(), (0.0, 1.0, 1.0));
        assert_eq!(h.ucinne(), vec![Uprava::Transformacia(Transformacia::Otoc90)]);
        assert_eq!(h.bezstratova(), Some((Transformacia::Otoc90, None)));
        h.pridaj(b(-0.05, 1.0, 1.0));
        assert_eq!(h.svetlo(), (-0.05, 1.0, 1.0));
        assert!(h.spat() && h.spat());
        assert!((h.svetlo().0 - 0.15).abs() < 1e-6);
    }

    /// Otočený a orezaný JPEG s neúplným MCU: bezstratový výsledok ukazuje to isté miesto ako náhľad v prehliadači.
    #[test]
    fn bezstratove_orezanie_po_otoceni_sedi_s_nahladom() {
        use orchidea_formaty::obraz::Model;
        let (w, h) = (100usize, 75usize);
        let mut b = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                b.extend_from_slice(&[
                    (x * 255 / w) as u8,
                    (y * 255 / h) as u8,
                    ((x * 7 + y * 13) % 256) as u8,
                ]);
            }
        }
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(b)).unwrap();
        let j = jpeg::zapis(&o, &jpeg::NastavenieJpeg { kvalita: 98, ..Default::default() }).unwrap();
        let cas =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let koren = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let p = koren.join(format!("upravy_orez_{cas}"));
        std::fs::create_dir_all(&p).unwrap();
        let zdroj = p.join("f.jpg");
        std::fs::write(&zdroj, &j).unwrap();
        let l = Limity::default();
        // otočiť vpravo (75 × 100), orezať od bodu na mriežke (posun 11 + 16, 32)
        let kroky = [
            Uprava::Transformacia(Transformacia::Otoc90),
            Uprava::Orez { x: 27, y: 32, sirka: 40, vyska: 50 },
        ];
        let u = uloz(&zdroj, &kroky, &l, 92).unwrap();
        assert!(u.bezstratovo);
        let bez = orchidea_formaty::citaj(&std::fs::read(&u.cesta).unwrap(), &l).unwrap();
        let nahlad = aplikuj_vsetky(&orchidea_formaty::citaj(&j, &l).unwrap(), &kroky).unwrap();
        assert_eq!((bez.sirka, bez.vyska), (40, 50));
        let (Vzorky::U8(a), Vzorky::U8(c)) = (&bez.vzorky, &nahlad.vzorky) else { panic!() };
        let najviac = a.iter().zip(c).map(|(x, y)| (*x as i32 - *y as i32).abs()).max().unwrap();
        assert!(najviac <= 4, "bezstratový výrez sa líši od náhľadu o {najviac}");
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn otocenie_a_orezanie() {
        let o = Obraz::novy(3, 2, Model::Siva, false, Vzorky::U8((0..6).collect())).unwrap();
        let r = transformuj(&o, Transformacia::Otoc90).unwrap();
        let Vzorky::U8(v) = &r.vzorky else { panic!() };
        assert_eq!((r.sirka, r.vyska, v.as_slice()), (2, 3, [3u8, 0, 4, 1, 5, 2].as_slice()));
        let c = orez(&o, 1, 0, 2, 2).unwrap();
        let Vzorky::U8(v) = &c.vzorky else { panic!() };
        assert_eq!(v, &[1, 2, 4, 5]);
        let b = bodova(&o, 0.0, 1.0, 1.0);
        assert_eq!(b.vzorky, o.vzorky);
    }
}
