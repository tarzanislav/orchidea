//! Plagáty a obrázky položiek servera S3: dekódovanie bajtov (JPEG originál, PNG, WebP stratový aj bezstratový –
//! zmenšené obrázky servera),
//! zmenšenie Lanczosom v lineárnom svetle (`formaty::zmensenie`) a rozmazanie pri rodičovskom zámku.
//!
//! Sťahovanie robí hostiteľ (`lyra_s3::Klient::adresa_obrazka` + `otvor`); tu je len čistá funkcia nad bajtmi.
//! Výsledok je 0xRRGGBB po riadkoch – priamo pre `prvky_tv::Obrazok` a kreslič.

use orchidea_formaty::nahlad::nahlad_z_dat;
use orchidea_formaty::obraz::{Limity, Model, Obraz, Vzorky};
use orchidea_formaty::zmensenie::zmensi;
use orchidea_pismo::zmiesaj;

/// Obrázok pripravený na kreslenie (0xRRGGBB po riadkoch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plagat {
    pub body: Vec<u32>,
    pub w: usize,
    pub h: usize,
}

impl Plagat {
    /// Pohľad na obrázok pre kreslič.
    pub fn obrazok(&self) -> orchidea_vzhlad::prvky_tv::Obrazok<'_> {
        orchidea_vzhlad::prvky_tv::Obrazok { body: &self.body, w: self.w, h: self.h }
    }
}

/// Limity dekódovania na krabičke (RPi 3 B+ má 1 GB): plagát zo servera má najviac desiatky megapixelov.
fn limity() -> Limity {
    Limity { pixelov: 50_000_000, bajtov: 256 << 20, metadat: 8 << 20 }
}

/// Dekóduje obrázok z bajtov a zmenší ho na šírku najviac `sirka` bodov (pomer strán ostane; nikdy sa
/// nezväčšuje). `None`, ak formát nepoznáme (napr. animovaný WebP) alebo je súbor poškodený.
pub fn plagat_z_bajtov(data: &[u8], sirka: usize) -> Option<Plagat> {
    let sirka = sirka.max(1);
    // náhľad do štvorca dosť veľkého pre plagát 2 : 3 aj pozadie 16 : 9 (JPEG sa zmenší už v DCT)
    let o = nahlad_z_dat(data, sirka * 2, &limity()).ok()?;
    let o = if o.sirka > sirka {
        let h = ((o.vyska as f64 * sirka as f64 / o.sirka as f64).round() as usize).max(1);
        zmensi(&o, sirka, h).ok()?
    } else {
        o
    };
    na_body(&o)
}

/// 8-bitové sRGB (sivá, RGB, s alfou alebo bez) → 0xRRGGBB; alfa sa zloží na čiernu.
fn na_body(o: &Obraz) -> Option<Plagat> {
    let Vzorky::U8(v) = &o.vzorky else { return None };
    let k = o.kanaly();
    let farebnych = if o.alfa { k - 1 } else { k };
    let body = v
        .chunks_exact(k)
        .map(|p| {
            let a = if o.alfa { p[k - 1] as u32 } else { 255 };
            let (r, g, b) = match (o.model, farebnych) {
                (Model::Siva, _) | (_, 1) => (p[0], p[0], p[0]),
                _ => (p[0], p[1], p[2]),
            };
            let s = |c: u8| (c as u32 * a + 127) / 255;
            (s(r) << 16) | (s(g) << 8) | s(b)
        })
        .collect();
    Some(Plagat { body, w: o.sirka, h: o.vyska })
}

/// **H253 (vlastník 12. 12.: diely seriálu stále bez obrázka):** obrázok je prázdny – jednofarebný (sivý či čierny
/// zástupný obrázok servera namiesto záberu dielu) alebo celý priehľadný. Vzorky na mriežke najviac 64 × 64 bodov
/// (chladne – nie celý obrázok); rozdiel najsvetlejšej a najtmavšej vzorky v každej zložke ≤ 10 z 255 = prázdny.
pub fn je_prazdny(p: &Plagat) -> bool {
    if p.w == 0 || p.h == 0 || p.body.len() < p.w * p.h {
        return true;
    }
    let (kx, ky) = ((p.w / 64).max(1), (p.h / 64).max(1));
    let (mut min, mut max) = ([255u32; 3], [0u32; 3]);
    let mut nepriehladnych = 0usize;
    for y in (0..p.h).step_by(ky) {
        for x in (0..p.w).step_by(kx) {
            let b = p.body[y * p.w + x];
            // horný bajt = priehľadnosť (0 = nepriehľadný bod – `ma_priehladnost`)
            if b >> 24 == 0xFF {
                continue;
            }
            nepriehladnych += 1;
            for (i, s) in [16u32, 8, 0].into_iter().enumerate() {
                let c = (b >> s) & 0xFF;
                min[i] = min[i].min(c);
                max[i] = max[i].max(c);
            }
        }
    }
    nepriehladnych == 0 || (0..3).all(|i| max[i] - min[i] <= 10)
}

/// H45 (A): obrázok má priehľadné body. Logá staníc zo služby plagátov KLÍČA nesú priehľadnosť v **hornom bajte**
/// bodu (`(255 − α) << 24`, farba zložená na čiernu v lineárnom svetle); plagát bez alfy má horný bajt 0.
pub fn ma_priehladnost(p: &Plagat) -> bool {
    p.body.iter().any(|b| b >> 24 != 0)
}

/// H45 (A): obrázok s priehľadnosťou ([`ma_priehladnost`]) zložený na jednofarebný podklad `podklad` (0xRRGGBB)
/// v lineárnom svetle – výsledok je nepriehľadný, pre `Kreslic::obraz`. Nepriehľadné body sa len skopírujú, úplne
/// priehľadné dostanú podklad (logo má väčšinou len tieto dva druhy – výpočet len na hranách). Bez priehľadnosti
/// vráti pôvodný obrázok bez kópie.
pub fn na_podklad(p: &Plagat, podklad: u32) -> std::borrow::Cow<'_, Plagat> {
    if !ma_priehladnost(p) {
        return std::borrow::Cow::Borrowed(p);
    }
    let (lin, srgb) = tabulky_svetla();
    let podklad = podklad & 0xFF_FF_FF;
    let lp = [16, 8, 0].map(|s| lin[((podklad >> s) & 0xFF) as usize] as u32);
    let body = p
        .body
        .iter()
        .map(|&b| match b >> 24 {
            0 => b,
            255 => podklad,
            t => {
                let k = |i: usize, s: u32| {
                    let l = lp[i] * t / 255 + lin[((b >> s) & 0xFF) as usize] as u32;
                    srgb[(l >> 4).min(4095) as usize] as u32
                };
                (k(0, 16) << 16) | (k(1, 8) << 8) | k(2, 0)
            }
        })
        .collect();
    std::borrow::Cow::Owned(Plagat { body, w: p.w, h: p.h })
}

/// sRGB 8 b → lineárne 0–65535 a lineárne 12 b → sRGB 8 b (IEC 61966-2-1).
fn tabulky_svetla() -> &'static ([u16; 256], [u8; 4096]) {
    static T: std::sync::OnceLock<([u16; 256], [u8; 4096])> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut lin = [0u16; 256];
        for (i, x) in lin.iter_mut().enumerate() {
            let c = i as f64 / 255.0;
            let l = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
            *x = (l * 65535.0).round() as u16;
        }
        let mut srgb = [0u8; 4096];
        for (i, x) in srgb.iter_mut().enumerate() {
            let l = (i as f64 + 0.5) / 4096.0;
            let c = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
            *x = (c * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        (lin, srgb)
    })
}

/// Plagát pripravený na presný rozmer karty v obrazových bodoch `w × h`: vzorky 2 × 2 ako `Kreslic::obraz`, takže
/// nakreslenie pripraveného obrazu 1 : 1 na celé body dá **bod po bode to isté** ako nakreslenie pôvodného –
/// ale vnútro karty sa len kopíruje (knižnica S3 na 02: 270–300 ms na kláves, väčšinu brali plagáty).
pub fn na_rozmer(p: &Plagat, w: usize, h: usize) -> Plagat {
    if p.w == 0 || p.h == 0 || w == 0 || h == 0 {
        return p.clone();
    }
    let (ow, oh) = (p.w, p.h);
    // H411: rovnaká mierka na osi X aj Y – iný pomer strán sa oreže od stredu ako v `Kreslic::obraz`
    let (kx0, ky0, kw, kh) = orchidea_vzhlad::kreslic::vyrez_bez_skreslenia(ow, oh, w as f32, h as f32);
    let sx =
        |px: usize, dx: f32| (kx0 + (px as f32 + dx) / w as f32 * kw).clamp(0.0, ow as f32 - 1.0) as usize;
    let sy =
        |py: usize, dy: f32| (ky0 + (py as f32 + dy) / h as f32 * kh).clamp(0.0, oh as f32 - 1.0) as usize;
    let stlpce: Vec<(usize, usize)> = (0..w).map(|px| (sx(px, 0.25), sx(px, 0.75))).collect();
    let mut body = Vec::with_capacity(w * h);
    for py in 0..h {
        let (r1, r2) = (sy(py, 0.25) * ow, sy(py, 0.75) * ow);
        for &(s1, s2) in &stlpce {
            let a = zmiesaj(p.body[r1 + s1], p.body[r1 + s2], 128);
            let b = zmiesaj(p.body[r2 + s1], p.body[r2 + s2], 128);
            body.push(zmiesaj(a, b, 128));
        }
    }
    Plagat { body, w, h }
}

/// Obdĺžnik (body obrazovky) zarovnaný na celé obrazové body v mierke `m` – poloha aj rozmer.
pub(crate) fn na_cele_body(o: crate::navigacia::Obdlznik, m: f32) -> crate::navigacia::Obdlznik {
    let (x, y, w, h) = ((o.x * m).round(), (o.y * m).round(), (o.w * m).round(), (o.h * m).round());
    crate::navigacia::Obdlznik::novy(x / m, y / m, w / m, h / m)
}

/// Karta na celé obrazové body v mierke `m` a jej plagát `id` pripravený na presný rozmer ([`na_rozmer`]; pôvodný
/// sa nahradí – pamäť sa nezdvojí). Vráti zarovnanú kartu (body obrazovky).
pub(crate) fn karta_na_body(
    obrazky: &mut std::collections::BTreeMap<String, Plagat>,
    id: &str,
    o: crate::navigacia::Obdlznik,
    m: f32,
) -> crate::navigacia::Obdlznik {
    let o = na_cele_body(o, m);
    let (pw, ph) = ((o.w * m).round() as usize, (o.h * m).round() as usize);
    if let Some(p) = obrazky.get_mut(id)
        && (p.w, p.h) != (pw, ph)
    {
        *p = na_rozmer(p, pw, ph);
    }
    o
}

/// Silné rozmazanie (rodičovský zámok – plagát nemá byť rozpoznateľný): trikrát rámčekový filter s polomerom
/// 1/10 šírky po riadkoch a stĺpcoch (blízko Gaussovmu filtru).
pub fn rozmaz(p: &Plagat) -> Plagat {
    let r = (p.w.max(p.h) / 10).max(2);
    let mut kanaly: [Vec<f32>; 3] =
        [0, 8, 16].map(|posun| p.body.iter().map(|b| ((b >> posun) & 0xFF) as f32).collect::<Vec<f32>>());
    for k in kanaly.iter_mut() {
        for _ in 0..3 {
            *k = ramcek(k, p.w, p.h, r, true);
            *k = ramcek(k, p.w, p.h, r, false);
        }
    }
    let body = (0..p.body.len())
        .map(|i| {
            let c = |k: &Vec<f32>| k[i].round().clamp(0.0, 255.0) as u32;
            (c(&kanaly[2]) << 16) | (c(&kanaly[1]) << 8) | c(&kanaly[0])
        })
        .collect();
    Plagat { body, w: p.w, h: p.h }
}

/// Rámčekový filter s polomerom `r` po riadkoch (`vodorovne`) alebo stĺpcoch; okraje sa opakujú.
fn ramcek(v: &[f32], w: usize, h: usize, r: usize, vodorovne: bool) -> Vec<f32> {
    let mut out = vec![0.0; v.len()];
    let (dlzka, pocet) = if vodorovne { (w, h) } else { (h, w) };
    let index = |rad: usize, i: usize| if vodorovne { rad * w + i } else { i * w + rad };
    let n = (2 * r + 1) as f32;
    for rad in 0..pocet {
        let bod = |i: isize| v[index(rad, i.clamp(0, dlzka as isize - 1) as usize)];
        let mut sucet: f32 = (-(r as isize)..=r as isize).map(bod).sum();
        for i in 0..dlzka {
            out[index(rad, i)] = sucet / n;
            sucet += bod(i as isize + r as isize + 1) - bod(i as isize - r as isize);
        }
    }
    out
}

/// **H190 D2:** malá ★ v pravom hornom rohu karty, ktorá je v Obľúbených (aj pri zväčšenej zameranej karte) – hviezda
/// vo farbe textu na kruhu vo farbe okolia témy (kontrast ako text, aj vo vianočnom vzhľade).
pub(crate) fn hviezda_oblubenych(
    k: &mut orchidea_vzhlad::kreslic::Kreslic,
    t: &orchidea_vzhlad::tema::Tema,
    st: &orchidea_vzhlad::miery::StupnicaTv,
    o: (f32, f32, f32, f32),
    zamerana: bool,
) {
    let (x, y, w, _) = orchidea_vzhlad::prvky_tv::zvacseny_na_body(o.0, o.1, o.2, o.3, zamerana, k.mierka);
    let d = st.rozmer(30.0).min(w * 0.3).round();
    let okraj = st.rozmer(6.0);
    let (x0, y0) = (x + w - d - okraj, y + okraj);
    k.obdlznik(x0, y0, d, d, d / 2.0, t.okolie);
    let ik = (d * 0.64).round();
    k.ikona(orchidea_vzhlad::ikony::Ikona::Hviezda, x0 + (d - ik) / 2.0, y0 + (d - ik) / 2.0, ik, t.text);
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_formaty::png;

    /// Skúšobný obrázok PNG (vlastný – prechod a pruhy).
    fn png_obrazok(w: usize, h: usize) -> Vec<u8> {
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                [
                    ((i % w) * 255 / w) as u8,
                    ((i / w) * 255 / h) as u8,
                    if (i % w / 8).is_multiple_of(2) { 40 } else { 220 },
                ]
            })
            .collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        png::zapis(&o, &png::NastaveniePng::default()).unwrap()
    }

    #[test]
    fn logo_s_priehladnostou_na_podklad() {
        // H45: nepriehľadný, úplne priehľadný a polopriehľadný biely bod (farba zložená na čiernu v lineárnom svetle:
        // 50 % bielej = sRGB 188)
        let p = Plagat { body: vec![0x00_12_34_56, 0xFF_00_00_00, 0x80_BC_BC_BC], w: 3, h: 1 };
        assert!(ma_priehladnost(&p));
        let q = na_podklad(&p, 0x20_40_60);
        assert_eq!(q.body[0], 0x12_34_56);
        assert_eq!(q.body[1], 0x20_40_60);
        // na čiernej ostane 188, na bielej biela (lineárne: 0,5 · 1 + 0,5 = 1)
        assert_eq!(na_podklad(&p, 0).body[2], 0xBC_BC_BC);
        let b = na_podklad(&p, 0xFF_FF_FF).body[2];
        assert!((b & 0xFF) >= 254, "{b:06x}");
        // obrázok bez priehľadnosti sa nekopíruje
        let o = Plagat { body: vec![0x11_22_33; 4], w: 2, h: 2 };
        assert!(!ma_priehladnost(&o));
        assert!(matches!(na_podklad(&o, 0xFF), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn zmensi_plagat_a_zachova_pomer() {
        let p = plagat_z_bajtov(&png_obrazok(400, 600), 200).unwrap();
        assert_eq!((p.w, p.h), (200, 300));
        assert_eq!(p.body.len(), 200 * 300);
        // malý obrázok sa nezväčšuje
        let q = plagat_z_bajtov(&png_obrazok(120, 180), 200).unwrap();
        assert_eq!((q.w, q.h), (120, 180));
        // pozadie 16 : 9
        let z = plagat_z_bajtov(&png_obrazok(640, 360), 320).unwrap();
        assert_eq!((z.w, z.h), (320, 180));
        assert!(plagat_z_bajtov(b"RIFF....WEBPVP8 ", 200).is_none());
        // bezstratový WebP (libwebp) – 160 × 120 → 80 × 60
        let w = plagat_z_bajtov(include_bytes!("../../../formaty/tests/data/bezstratovy_velky.webp"), 80)
            .unwrap();
        assert_eq!((w.w, w.h), (80, 60));
        // stratový WebP s priehľadnosťou (zmenšený obrázok servera) – 61 × 37 → 30 × 18
        let s = plagat_z_bajtov(include_bytes!("../../../formaty/tests/data/stratovy_alfa_prechod.webp"), 30)
            .unwrap();
        assert_eq!((s.w, s.h), (30, 18));
        assert!(plagat_z_bajtov(&[0xFF, 0xD8, 0xFF], 200).is_none());
    }

    #[test]
    fn rozmazanie_skryje_podrobnosti() {
        let p = plagat_z_bajtov(&png_obrazok(160, 240), 160).unwrap();
        let r = rozmaz(&p);
        assert_eq!((r.w, r.h), (p.w, p.h));
        // pruhy po 8 bodov (modrá 40 / 220) po rozmazaní takmer zmiznú
        let modra = |q: &Plagat, x: usize| (q.body[120 * q.w + x] & 0xFF) as i32;
        let rozdiel = |q: &Plagat| (0..q.w - 8).map(|x| (modra(q, x) - modra(q, x + 8)).abs()).max().unwrap();
        assert!(rozdiel(&p) > 120, "{}", rozdiel(&p));
        assert!(rozdiel(&r) < 20, "{}", rozdiel(&r));
    }

    /// **H411 (vlastník 24. 12.: plagáty stlačené len vodorovne):** obrázok 2 : 3, 16 : 9 aj 1 : 1 do karty 2 : 3 –
    /// mierka je rovnaká na osi X aj Y (žiadny bod natiahnutý): v pripravenom plagáte sa súradnica X obrázka mení
    /// po stĺpcoch rovnako rýchlo ako Y po riadkoch; iný pomer sa oreže od stredu. Bod obrázka nesie svoje súradnice
    /// (červená = x, zelená = y).
    #[test]
    fn plagat_bez_skreslenia_v_kazdom_pomere() {
        let (kw, kh) = (40usize, 60usize);
        for (ow, oh) in [(160usize, 240usize), (240, 135), (200, 200), (120, 250)] {
            let p = Plagat {
                body: (0..ow * oh)
                    .map(|i| (((i % ow) as u32 & 0xFF) << 16) | (((i / ow) as u32 & 0xFF) << 8))
                    .collect(),
                w: ow,
                h: oh,
            };
            let q = na_rozmer(&p, kw, kh);
            let x = |px: usize, py: usize| ((q.body[py * kw + px] >> 16) & 0xFF) as f32;
            let y = |px: usize, py: usize| ((q.body[py * kw + px] >> 8) & 0xFF) as f32;
            let mx = (x(kw - 2, kh / 2) - x(1, kh / 2)) / (kw - 3) as f32;
            let my = (y(kw / 2, kh - 2) - y(kw / 2, 1)) / (kh - 3) as f32;
            assert!((mx / my - 1.0).abs() < 0.04, "{ow}×{oh}: mierka X {mx} ≠ Y {my}");
            // orezanie od stredu: stred karty = stred obrázka
            let (sx, sy) = (x(kw / 2, kh / 2), y(kw / 2, kh / 2));
            assert!((sx - ow as f32 / 2.0).abs() <= mx * 1.5 + 1.0, "{ow}×{oh}: stred x {sx}");
            assert!((sy - oh as f32 / 2.0).abs() <= my * 1.5 + 1.0, "{ow}×{oh}: stred y {sy}");
            // kreslič (bez prípravy) – rovnaká mierka na oboch osiach
            let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(100.0, 100.0, 1.0, 0);
            k.obraz(&p.body, ow, oh, 10.0, 10.0, kw as f32, kh as f32, 0.0);
            let b = |px: usize, py: usize| k.p.body[(10 + py) * k.p.sirka + 10 + px];
            let bx = |px, py| ((b(px, py) >> 16) & 0xFF) as f32;
            let by = |px, py| ((b(px, py) >> 8) & 0xFF) as f32;
            let kx = (bx(kw - 2, kh / 2) - bx(1, kh / 2)) / (kw - 3) as f32;
            let ky = (by(kw / 2, kh - 2) - by(kw / 2, 1)) / (kh - 3) as f32;
            assert!((kx / ky - 1.0).abs() < 0.04, "kreslič {ow}×{oh}: X {kx} ≠ Y {ky}");
        }
    }

    /// Plagát pripravený na rozmer karty a nakreslený 1 : 1 = pôvodný plagát nakreslený so vzorkovaním (bod po
    /// bode), pri mierke 1 aj 2.
    #[test]
    fn pripraveny_plagat_kresli_rovnako() {
        use orchidea_vzhlad::kreslic::Kreslic;
        let (ow, oh) = (173usize, 251usize);
        let p = Plagat {
            body: (0..ow * oh).map(|i| ((i as u64 * 2_654_435_761) & 0xFF_FFFF) as u32).collect(),
            w: ow,
            h: oh,
        };
        for m in [1.0f32, 2.0] {
            let (w, h) = (120.0f32, 180.0f32);
            let (pw, ph) = ((w * m).round() as usize, (h * m).round() as usize);
            let q = na_rozmer(&p, pw, ph);
            let mut a = Kreslic::novy(200.0, 220.0, m, 0x223344);
            a.obraz(&p.body, p.w, p.h, 20.0, 15.0, w, h, 12.0);
            let mut b = Kreslic::novy(200.0, 220.0, m, 0x223344);
            b.obraz(&q.body, q.w, q.h, 20.0, 15.0, w, h, 12.0);
            assert!(a.p.body == b.p.body, "mierka {m}");
        }
    }
}
