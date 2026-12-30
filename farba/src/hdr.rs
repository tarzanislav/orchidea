//! **HDR10 → SDR** (S3-4): video PQ (SMPTE ST 2084) v základných farbách BT.2020 na obrazovku SDR BT.709.
//!
//! Postup pre jeden bod (R′G′B′ PQ, BT.2020):
//! 1. PQ → lineárne svetlo v cd/m²;
//! 2. **mapovanie tónov** podľa ITU-R BT.2390 (EETF – Hermitov spline v doméne PQ nad kolenom `KS = 1,5 · maxLum −
//!    0,5`, zdvihnutie čiernej `E + b · (1 − E)⁴`) na **najväčšiu zložku** (max RGB) – pomer zložiek a teda odtieň
//!    a sýtosť ostanú; zdroj = najväčší jas masteringu zo SEI (inak 1000 cd/m²), cieľ = biela SDR;
//! 3. biela SDR = **203 cd/m²** (referenčná biela HDR podľa ITU-R BT.2408) → relatívne svetlo 0–1;
//! 4. BT.2020 → BT.709 maticou zo chromatickostí (`primarne`), farby mimo gamutu sa **odsýtia k jasu** (jas ostane,
//!    nič záporné ani nad 1);
//! 5. BT.1886 (mocnina 1/2,4) a Y′CbCr BT.709 v obmedzenom rozsahu.
//!
//! Na snímku sa použije [`PrevodHdr`]: jednorozmerné tabuľky (PQ → svetlo, faktor mapovania tónov, gama) a matice
//! v `f32` – bez mocnín na bod (chladný systém). 3D tabuľka nad PQ sa neosvedčila (pri 33³ chyba 12 kódov pri 99 %
//! bodov – PQ je silne nelineárne).
//!
//! Vzorce BT.2390 sú napísané podľa verejného textu správy, ktorý v repozitári nemáme – zhodu s textom treba overiť
//! (hypotéza); vlastnosti, ktoré správa sľubuje (identita pod kolenom, hladké koleno, koniec na maxime cieľa), sa
//! skúšajú.
//!
//! **HLG → SDR** (HDR z vysielania, ITU-R BT.2100): signál → svetlo scény → svetlo obrazovky s menovitým jasom
//! 1000 cd/m² (OOTF, gama 1,2) a odtiaľ rovnako ako HDR10, od kroku 2. Prechod cez takú obrazovku je spôsob, ktorým
//! správa ITU-R BT.2408 prevádza HLG na PQ, ten istý program preto vyzerá v oboch rovnako.

use crate::matica::{self, M3, V3};
use crate::prenos::Prenos;
use crate::primarne::{self, Adaptacia, BT2020, SRGB};
use orchidea_jadro::matematika::mocnina;

/// Referenčná biela HDR (ITU-R BT.2408) – zobrazí sa ako biela SDR.
pub const BIELA_SDR_CD_M2: f64 = 203.0;
/// Jas masteringu, keď video metadáta nemá (bežná hodnota HDR10).
pub const PREDVOLENY_JAS_ZDROJA: f64 = 1000.0;

/// Menovitý najväčší jas obrazovky HLG v cd/m² a gama jej OOTF (ITU-R BT.2100).
pub const JAS_HLG_CD_M2: f64 = 1000.0;
const GAMA_HLG: f64 = 1.2;

/// Parametre prevodu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parametre {
    /// najväčší jas zdroja v cd/m² (SEI `mastering_display_colour_volume` alebo MaxCLL)
    pub max_zdroja: f64,
    /// najmenší jas zdroja v cd/m² (SEI; inak 0)
    pub min_zdroja: f64,
    /// biela SDR v cd/m² HDR (najväčší jas cieľa)
    pub biela_sdr: f64,
}

impl Default for Parametre {
    fn default() -> Self {
        Parametre { max_zdroja: PREDVOLENY_JAS_ZDROJA, min_zdroja: 0.0, biela_sdr: BIELA_SDR_CD_M2 }
    }
}

fn pq(cd_m2: f64) -> f64 {
    Prenos::Pq.z_linearneho(cd_m2 / 10_000.0)
}

fn z_pq(e: f64) -> f64 {
    Prenos::Pq.do_linearneho(e) * 10_000.0
}

/// EETF podľa BT.2390 (v doméne PQ, absolútne hodnoty 0–1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eetf {
    zdroj_min: f64,
    zdroj_max: f64,
    min_lum: f64,
    max_lum: f64,
    ks: f64,
    identita: bool,
}

impl Eetf {
    /// Krivka zo zdroja `p.min_zdroja..p.max_zdroja` do cieľa `0..p.biela_sdr` (cd/m²).
    pub fn nova(p: &Parametre) -> Eetf {
        let (zmin, zmax) = (pq(p.min_zdroja), pq(p.max_zdroja.max(p.min_zdroja + 1e-3)));
        let rozsah = zmax - zmin;
        let max_lum = ((pq(p.biela_sdr) - zmin) / rozsah).clamp(0.0, 1.0);
        // čierna cieľa 0 cd/m² = PQ 0 (nie c1^m2 ≈ 7·10⁻⁷ – inak by sa celý obraz nepatrne zdvihol)
        let min_lum = if p.min_zdroja > 0.0 { ((0.0 - zmin) / rozsah).clamp(0.0, 1.0) } else { 0.0 };
        Eetf {
            zdroj_min: zmin,
            zdroj_max: zmax,
            min_lum,
            max_lum,
            ks: 1.5 * max_lum - 0.5,
            identita: p.biela_sdr >= p.max_zdroja,
        }
    }

    /// Koleno (hodnota PQ, pod ktorou sa nič nemení).
    pub fn koleno(&self) -> f64 {
        self.ks * (self.zdroj_max - self.zdroj_min) + self.zdroj_min
    }

    /// Hodnota PQ `e` → mapovaná hodnota PQ.
    pub fn aplikuj(&self, e: f64) -> f64 {
        if self.identita {
            return e;
        }
        let rozsah = self.zdroj_max - self.zdroj_min;
        let ks = self.ks;
        let e1 = (e - self.zdroj_min) / rozsah;
        if (e1 < ks || ks >= 1.0) && self.min_lum == 0.0 {
            return e; // pod kolenom presne bez zmeny
        }
        let e1 = e1.clamp(0.0, 1.0);
        let e2 = if e1 < ks || ks >= 1.0 {
            e1
        } else {
            // Hermitov spline od kolena (smernica 1) po (1, maxLum) so smernicou 0
            let t = (e1 - ks) / (1.0 - ks);
            let (t2, t3) = (t * t, t * t * t);
            (2.0 * t3 - 3.0 * t2 + 1.0) * ks
                + (t3 - 2.0 * t2 + t) * (1.0 - ks)
                + (-2.0 * t3 + 3.0 * t2) * self.max_lum
        };
        // zdvihnutie čiernej k najmenšiemu jasu cieľa
        let jedna_menej = 1.0 - e2;
        let e3 = e2 + self.min_lum * jedna_menej * jedna_menej * jedna_menej * jedna_menej;
        e3 * rozsah + self.zdroj_min
    }
}

/// Prevod BT.2020 → BT.709 (rovnaká biela D65 – bez adaptácie).
fn matica_2020_709() -> M3 {
    primarne::rgb_na_rgb(&BT2020, &SRGB, Adaptacia::Bradford)
}

/// Jas BT.709 (Y z lineárneho RGB).
fn jas_709(c: V3) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Zmapovanie do gamutu BT.709: zložky nad 1 – celá farba sa zmenší (odtieň a sýtosť ostanú, svetlé žlté
/// nevybelejú); záporné zložky – farba sa odsýti k jasu (jas ostane). Obe kroky sú spojité.
pub fn do_gamutu(c: V3) -> V3 {
    let najv = c[0].max(c[1]).max(c[2]);
    let c = if najv > 1.0 { c.map(|x| x / najv) } else { c };
    let y = jas_709(c).max(0.0);
    let najm = c[0].min(c[1]).min(c[2]);
    let t = if najm < 0.0 && y - najm > 0.0 { y / (y - najm) } else { 1.0 };
    [0, 1, 2].map(|i| (y + t * (c[i] - y)).clamp(0.0, 1.0))
}

/// Presný prevod jedného bodu: R′G′B′ PQ (BT.2020, 0–1) → R′G′B′ BT.1886 (BT.709, 0–1).
pub fn bod(rgb_pq: V3, e: &Eetf, p: &Parametre, m: &M3) -> V3 {
    svetlo_na_sdr(rgb_pq.map(z_pq), e, p, m)
}

/// Presný prevod jedného bodu HLG; `e` a `p` sú pre zdroj s jasom [`JAS_HLG_CD_M2`].
pub fn bod_hlg(rgb_hlg: V3, e: &Eetf, p: &Parametre, m: &M3) -> V3 {
    svetlo_na_sdr(hlg_na_svetlo(rgb_hlg), e, p, m)
}

/// R′G′B′ HLG (BT.2020, 0–1) → svetlo obrazovky v cd/m².
pub fn hlg_na_svetlo(rgb: V3) -> V3 {
    let scena = rgb.map(|v| Prenos::Hlg.do_linearneho(v.clamp(0.0, 1.0)));
    let y = KR_2020 * scena[0] + (1.0 - KR_2020 - KB_2020) * scena[1] + KB_2020 * scena[2];
    if y <= 0.0 {
        return [0.0; 3];
    }
    let k = JAS_HLG_CD_M2 * mocnina(y, GAMA_HLG - 1.0);
    scena.map(|x| x * k)
}

/// Na obrazovku so zapnutým HDR: R′G′B′ PQ (BT.2020) → PQ, v ktorom krivka `e` stíšila, čo je nad jas obrazovky
/// (`Parametre::biela_sdr`).
pub fn bod_na_hdr(rgb_pq: V3, e: &Eetf) -> V3 {
    svetlo_na_hdr(rgb_pq.map(z_pq), e)
}

/// To isté pre HLG.
pub fn bod_hlg_na_hdr(rgb_hlg: V3, e: &Eetf) -> V3 {
    svetlo_na_hdr(hlg_na_svetlo(rgb_hlg), e)
}

fn svetlo_na_hdr(lin: V3, e: &Eetf) -> V3 {
    let najv = lin[0].max(lin[1]).max(lin[2]);
    if najv <= 0.0 {
        return [0.0; 3];
    }
    let k = z_pq(e.aplikuj(pq(najv))) / najv;
    lin.map(|c| pq(c.max(0.0) * k))
}

/// Bežná farba (titulky; R′G′B′ BT.1886, BT.709) → PQ v BT.2020; biela má [`BIELA_SDR_CD_M2`].
pub fn sdr_na_hdr(rgb: V3) -> V3 {
    let lin = rgb.map(|c| mocnina(c.clamp(0.0, 1.0), 2.4) * BIELA_SDR_CD_M2);
    matica::aplikuj(&matica_709_2020(), lin).map(|c| pq(c.max(0.0)))
}

/// BT.709 → BT.2020 v lineárnom svetle.
pub fn matica_709_2020() -> M3 {
    primarne::rgb_na_rgb(&SRGB, &BT2020, Adaptacia::Bradford)
}

/// Svetlo v cd/m² (BT.2020) → R′G′B′ BT.1886 (BT.709, 0–1).
fn svetlo_na_sdr(lin: V3, e: &Eetf, p: &Parametre, m: &M3) -> V3 {
    let najv = lin[0].max(lin[1]).max(lin[2]);
    if najv <= 0.0 {
        return [0.0; 3];
    }
    let mapovany = z_pq(e.aplikuj(pq(najv)));
    let k = mapovany / najv / p.biela_sdr;
    let sdr_2020 = lin.map(|c| c.max(0.0) * k);
    let sdr = do_gamutu(matica::aplikuj(m, sdr_2020));
    sdr.map(|c| mocnina(c, 1.0 / 2.4))
}

/// Y′CbCr (normované: Y 0–1, Cb a Cr −0,5–0,5) → R′G′B′ pre koeficienty `kr`, `kb`.
fn ycbcr_na_rgb([y, cb, cr]: V3, kr: f64, kb: f64) -> V3 {
    let kg = 1.0 - kr - kb;
    let r = y + 2.0 * (1.0 - kr) * cr;
    let b = y + 2.0 * (1.0 - kb) * cb;
    let g = (y - kr * r - kb * b) / kg;
    [r, g, b]
}

fn rgb_na_ycbcr([r, g, b]: V3, kr: f64, kb: f64) -> V3 {
    let y = kr * r + (1.0 - kr - kb) * g + kb * b;
    [y, (b - y) / (2.0 * (1.0 - kb)), (r - y) / (2.0 * (1.0 - kr))]
}

/// Koeficienty BT.2020 (nekonštantný jas) a BT.709.
const KR_2020: f64 = 0.2627;
const KB_2020: f64 = 0.0593;
const KR_709: f64 = 0.2126;
const KB_709: f64 = 0.0722;

/// Presný prevod kódov Y′CbCr 10 b BT.2020 PQ (obmedzený rozsah 64–940 / 64–960) → Y′CbCr 8 b BT.709 SDR
/// (16–235 / 16–240), výsledok ešte bez zaokrúhlenia (v jednotkách 8-bitového kódu).
pub fn ycbcr10_na_ycbcr8(kod: [u16; 3], e: &Eetf, p: &Parametre, m: &M3) -> V3 {
    let y = (kod[0] as f64 - 64.0) / 876.0;
    let cb = (kod[1] as f64 - 512.0) / 896.0;
    let cr = (kod[2] as f64 - 512.0) / 896.0;
    let rgb = ycbcr_na_rgb([y, cb, cr], KR_2020, KB_2020).map(|c| c.clamp(0.0, 1.0));
    let sdr = bod(rgb, e, p, m);
    let [y, cb, cr] = rgb_na_ycbcr(sdr, KR_709, KB_709);
    [16.0 + 219.0 * y, 128.0 + 224.0 * cb, 128.0 + 224.0 * cr]
}

/// Rýchly prevod na snímku: jednorozmerné tabuľky (PQ → svetlo, faktor mapovania tónov podľa najväčšej zložky,
/// gama BT.1886) a matice v `f32`. Trojrozmerná tabuľka nad PQ by pri sýtych farbách mýlila (PQ je silne nelineárne
/// a spline sa medzi uzlami neprekladá – skúška namerala 12 kódov pri 99 % bodov pri 33³); tu je chyba len
/// z kvantovania tabuliek.
#[derive(Debug, Clone, PartialEq)]
pub struct PrevodHdr {
    /// PQ E′ (0–1, `KROKOV` krokov) → lineárne svetlo v cd/m²
    svetlo: Vec<f32>,
    /// PQ E′ najväčšej zložky → násobok (mapovaný jas / jas / biela SDR)
    faktor: Vec<f32>,
    /// BT.2020 → BT.709
    m: [[f32; 3]; 3],
    /// lineárne 0–1 (`GAMA` krokov) → R′ BT.1886 × 65535
    gama: Vec<u16>,
}

const KROKOV: usize = 4096;
const GAMA: usize = 65536;

/// Jednorozmerné tabuľky pre shader GPU, obe `KROKOV + 1` hodnôt rovnomerne 0–1.
#[derive(Debug, Clone, PartialEq)]
pub struct TabulkyHlg {
    /// signál HLG → svetlo scény 0–1
    pub scena: Vec<f32>,
    /// štvrtá odmocnina najväčšej zložky svetla obrazovky (0–1, 1 = [`JAS_HLG_CD_M2`]) → násobok na svetlo SDR 0–1.
    /// Odmocnina dá viac krokov tmavým miestam, kde ich oko rozozná.
    pub faktor: Vec<f32>,
}

impl TabulkyHlg {
    pub fn nove(p: &Parametre) -> Self {
        let e = Eetf::nova(p);
        let krok = |i: usize| i as f64 / KROKOV as f64;
        let faktor = |i: usize| {
            // v nule platí to isté čo tesne nad ňou, inak by sa medzi krokmi stratili najtmavšie miesta
            let l = JAS_HLG_CD_M2 * mocnina(krok(i.max(1)), 4.0);
            (z_pq(e.aplikuj(pq(l))) / l / p.biela_sdr * JAS_HLG_CD_M2) as f32
        };
        Self {
            scena: (0..=KROKOV).map(|i| Prenos::Hlg.do_linearneho(krok(i)) as f32).collect(),
            faktor: (0..=KROKOV).map(faktor).collect(),
        }
    }
}

impl PrevodHdr {
    pub fn novy(p: &Parametre) -> PrevodHdr {
        let e = Eetf::nova(p);
        let svetlo: Vec<f32> = (0..=KROKOV).map(|i| z_pq(i as f64 / KROKOV as f64) as f32).collect();
        let faktor: Vec<f32> = (0..=KROKOV)
            .map(|i| {
                let ep = i as f64 / KROKOV as f64;
                let l = z_pq(ep);
                if l <= 0.0 { 0.0 } else { (z_pq(e.aplikuj(ep)) / l / p.biela_sdr) as f32 }
            })
            .collect();
        let m64 = matica_2020_709();
        let m = m64.map(|r| r.map(|x| x as f32));
        let gama: Vec<u16> = (0..GAMA)
            .map(|i| (mocnina(i as f64 / (GAMA - 1) as f64, 1.0 / 2.4) * 65535.0).round() as u16)
            .collect();
        PrevodHdr { svetlo, faktor, m, gama }
    }

    /// Tabuľka pre shader GPU: PQ E′ (`KROKOV + 1` hodnôt rovnomerne 0–1) → cd/m².
    pub fn tabulka_svetla(&self) -> &[f32] {
        &self.svetlo
    }

    /// Tabuľka pre shader GPU: PQ E′ najväčšej zložky → násobok (mapovaný jas / jas / biela SDR).
    pub fn tabulka_faktora(&self) -> &[f32] {
        &self.faktor
    }

    /// Tabuľka pre shader GPU: lineárne 0–1 (65 536 hodnôt) → R′ BT.1886 × 65535.
    pub fn tabulka_gamy(&self) -> &[u16] {
        &self.gama
    }

    /// Matica BT.2020 → BT.709 (lineárne svetlo).
    pub fn matica(&self) -> [[f32; 3]; 3] {
        self.m
    }

    /// Kódy Y′CbCr 10 b BT.2020 PQ (obmedzený rozsah) → kódy 8 b BT.709 SDR.
    #[inline]
    pub fn bod(&self, kod: [u16; 3]) -> [u8; 3] {
        let y = (kod[0] as f32 - 64.0) / 876.0;
        let cb = (kod[1] as f32 - 512.0) / 896.0;
        let cr = (kod[2] as f32 - 512.0) / 896.0;
        // Y′CbCr BT.2020 → R′G′B′
        let r = (y + 2.0 * (1.0 - KR_2020 as f32) * cr).clamp(0.0, 1.0);
        let b = (y + 2.0 * (1.0 - KB_2020 as f32) * cb).clamp(0.0, 1.0);
        let g = ((y - KR_2020 as f32 * r - KB_2020 as f32 * b) / (1.0 - KR_2020 as f32 - KB_2020 as f32))
            .clamp(0.0, 1.0);
        let index = |v: f32| (v * KROKOV as f32 + 0.5) as usize;
        let (ir, ig, ib) = (index(r), index(g), index(b));
        let lin = [self.svetlo[ir], self.svetlo[ig], self.svetlo[ib]];
        let najv = ir.max(ig).max(ib);
        let k = self.faktor[najv];
        let c = [lin[0] * k, lin[1] * k, lin[2] * k];
        let m = &self.m;
        let v = [
            m[0][0] * c[0] + m[0][1] * c[1] + m[0][2] * c[2],
            m[1][0] * c[0] + m[1][1] * c[1] + m[1][2] * c[2],
            m[2][0] * c[0] + m[2][1] * c[1] + m[2][2] * c[2],
        ];
        // do gamutu (ako `do_gamutu`, v f32)
        let najv = v[0].max(v[1]).max(v[2]);
        let v = if najv > 1.0 { [v[0] / najv, v[1] / najv, v[2] / najv] } else { v };
        let yl = (0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]).max(0.0);
        let najm = v[0].min(v[1]).min(v[2]);
        let t = if najm < 0.0 && yl - najm > 0.0 { yl / (yl - najm) } else { 1.0 };
        let g = |x: f32| {
            let x = (yl + t * (x - yl)).clamp(0.0, 1.0);
            self.gama[(x * (GAMA - 1) as f32 + 0.5) as usize] as f32 / 65535.0
        };
        let (r, g_, b) = (g(v[0]), g(v[1]), g(v[2]));
        let y = KR_709 as f32 * r + (1.0 - KR_709 as f32 - KB_709 as f32) * g_ + KB_709 as f32 * b;
        let cb = (b - y) / (2.0 * (1.0 - KB_709 as f32));
        let cr = (r - y) / (2.0 * (1.0 - KR_709 as f32));
        let k8 = |x: f32| (x + 0.5).clamp(0.0, 255.0) as u8;
        [k8(16.0 + 219.0 * y), k8(128.0 + 224.0 * cb), k8(128.0 + 224.0 * cr)]
    }

    /// Prevod roviny 4:2:0: jas `y` (šírka `w`, výška `h`, 10 b), chroma `cb`, `cr` (⌈w/2⌉ × ⌈h/2⌉) → 8 b.
    /// Chroma sa prepočíta s jasom ľavého horného bodu každého štvorca 2 × 2.
    #[allow(clippy::too_many_arguments)]
    pub fn rovina_420(
        &self,
        w: usize,
        h: usize,
        y: &[u16],
        cb: &[u16],
        cr: &[u16],
        y8: &mut [u8],
        cb8: &mut [u8],
        cr8: &mut [u8],
    ) {
        let cw = w.div_ceil(2);
        for r in 0..h {
            for x in 0..w {
                let ci = (r / 2) * cw + x / 2;
                let o = self.bod([y[r * w + x], cb[ci], cr[ci]]);
                y8[r * w + x] = o[0];
                if r % 2 == 0 && x % 2 == 0 {
                    cb8[ci] = o[1];
                    cr8[ci] = o[2];
                }
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn zname_hodnoty_pq() {
        // ST 2084: 100 cd/m² ≈ 0,5081; 203 ≈ 0,5807; 1000 ≈ 0,7518; 10 000 = 1
        assert!((pq(100.0) - 0.5081).abs() < 1e-3, "{}", pq(100.0));
        assert!((pq(203.0) - 0.5807).abs() < 1e-3, "{}", pq(203.0));
        assert!((pq(1000.0) - 0.7518).abs() < 1e-3, "{}", pq(1000.0));
        assert!((pq(10_000.0) - 1.0).abs() < 1e-9);
    }

    /// Menovité úrovne z ITU-R BT.2408 (tabuľka 1): signál HLG a jas na obrazovke s 1000 cd/m². Správa ich uvádza
    /// v celých percentách, jas preto sedí len na pol percenta signálu.
    #[test]
    fn urovne_hlg() {
        for (signal, jas) in [(0.38, 26.0), (0.71, 162.0), (0.73, 179.0), (0.75, 203.0), (1.0, 1000.0)] {
            let l = |s: f64| hlg_na_svetlo([s; 3])[0];
            assert!(
                l(signal - 0.005) <= jas && jas <= l(signal + 0.005) + 0.5,
                "{signal}: {} nie {jas}",
                l(signal)
            );
        }
        assert_eq!(hlg_na_svetlo([0.0; 3]), [0.0; 3]);
        // sýta modrá je tmavšia než biela s rovnakým signálom
        let modra = hlg_na_svetlo([0.0, 0.0, 1.0]);
        assert!(modra[0] == 0.0 && (500.0..700.0).contains(&modra[2]), "{modra:?}");
    }

    /// Obrazovka so zapnutým HDR: čo zvládne, dostane bez zmeny, zvyšok sa zmestí do jej jasu. Biele titulky majú
    /// jas bielej z bežného obrazu.
    #[test]
    fn na_hdr_obrazovku() {
        let e =
            |max_zdroja, jas| Eetf::nova(&Parametre { max_zdroja, biela_sdr: jas, ..Parametre::default() });
        let (staci, malo) = (e(1000.0, 1000.0), e(4000.0, 600.0));
        for rgb in [[0.0; 3], [0.3, 0.5, 0.2], [0.7, 0.1, 0.6]] {
            let v = bod_na_hdr(rgb, &staci);
            assert!((0..3).all(|i| (v[i] - rgb[i]).abs() < 1e-6), "{rgb:?}: {v:?}");
        }
        let tmave = bod_na_hdr([0.3; 3], &malo);
        assert!((tmave[0] - 0.3).abs() < 1e-6, "pod kolenom bez zmeny");
        let svetle = bod_na_hdr([pq(4000.0), pq(500.0), 0.0], &malo);
        assert!(
            (z_pq(svetle[0]) - 600.0).abs() < 1.0 && svetle[1] < pq(500.0) && svetle[2] < 1e-6,
            "{svetle:?}"
        );
        let hlg = bod_hlg_na_hdr([0.75; 3], &staci);
        assert!((z_pq(hlg[0]) - 203.0).abs() < 3.0, "{}", z_pq(hlg[0]));
        let biela = sdr_na_hdr([1.0; 3]);
        assert!(biela.iter().all(|c| (z_pq(*c) - 203.0).abs() < 0.5), "{biela:?}");
        // čistá červená BT.709 má v BT.2020 aj zelenú a modrú (ITU-R BT.2087)
        let m = matica_709_2020();
        for (r, treba) in
            m.iter().zip([[0.6274, 0.3293, 0.0433], [0.0691, 0.9195, 0.0114], [0.0164, 0.088, 0.8956]])
        {
            assert!(r.iter().zip(treba).all(|(a, b)| (a - b).abs() < 1e-3), "{m:?}");
        }
    }

    /// Ten istý obraz v HLG a v PQ (cez obrazovku s 1000 cd/m²) dá rovnaký výsledok.
    #[test]
    fn hlg_ako_hdr10() {
        let p = Parametre::default();
        let (e, m, t) = (Eetf::nova(&p), matica_2020_709(), TabulkyHlg::nove(&p));
        let z_tabulky = |t: &[f32], x: f64| {
            let x = x * KROKOV as f64;
            let i = (x as usize).min(KROKOV - 1);
            let (a, b) = (f64::from(t[i]), f64::from(t[i + 1]));
            a + (b - a) * (x - i as f64)
        };
        for i in 0..1000u32 {
            let rgb = [i * 7 % 101, i * 37 % 101, i * 59 % 101].map(|v| f64::from(v) / 100.0);
            let treba = bod_hlg(rgb, &e, &p, &m);
            let l = hlg_na_svetlo(rgb);
            let ako_pq = bod(l.map(pq), &e, &p, &m);
            // výpočet, aký robí shader
            let s = rgb.map(|v| z_tabulky(&t.scena, v));
            let y = KR_2020 * s[0] + (1.0 - KR_2020 - KB_2020) * s[1] + KB_2020 * s[2];
            let s = s.map(|x| x * mocnina(y, 0.2));
            let f = z_tabulky(&t.faktor, mocnina(s[0].max(s[1]).max(s[2]), 0.25));
            let z_tabuliek = do_gamutu(matica::aplikuj(&m, s.map(|x| x * f))).map(|c| mocnina(c, 1.0 / 2.4));
            for c in 0..3 {
                assert!((treba[c] - ako_pq[c]).abs() < 1e-6, "{rgb:?}: {treba:?} {ako_pq:?}");
                assert!((treba[c] - z_tabuliek[c]).abs() < 0.3 / 255.0, "{rgb:?}: {treba:?} {z_tabuliek:?}");
            }
        }
    }

    #[test]
    fn eetf_vlastnosti() {
        let p = Parametre::default();
        let e = Eetf::nova(&p);
        // koniec: najväčší jas zdroja → biela SDR
        assert!((z_pq(e.aplikuj(pq(1000.0))) - 203.0).abs() < 0.5);
        // pod kolenom identita
        let k = e.koleno();
        for i in 0..50 {
            let x = k * i as f64 / 50.0;
            assert!((e.aplikuj(x) - x).abs() < 1e-12, "pod kolenom");
        }
        // rastúca a hladká (smernica pri kolene 1, bez skoku)
        let mut pred = e.aplikuj(0.0);
        for i in 1..=2000 {
            let x = pq(1000.0) * i as f64 / 2000.0;
            let y = e.aplikuj(x);
            assert!(y >= pred - 1e-12, "rastie");
            pred = y;
        }
        let d = 1e-6;
        let smernica = (e.aplikuj(k + d) - e.aplikuj(k)) / d;
        assert!((smernica - 1.0).abs() < 1e-3, "smernica v kolene {smernica}");
        // cieľ jasnejší ako zdroj – nič sa nemení
        let p2 = Parametre { max_zdroja: 150.0, ..p };
        assert_eq!(Eetf::nova(&p2).aplikuj(0.4), 0.4);
    }

    #[test]
    fn seda_ostane_seda_a_biela_sdr() {
        let p = Parametre::default();
        let (e, m) = (Eetf::nova(&p), matica_2020_709());
        for kod in [64u16, 200, 400, 520, 600, 700, 800, 940] {
            let v = ycbcr10_na_ycbcr8([kod, 512, 512], &e, &p, &m);
            assert!((v[1] - 128.0).abs() < 0.01 && (v[2] - 128.0).abs() < 0.01, "šedá {kod}: {v:?}");
        }
        // čierna → 16, najjasnejšia biela zdroja (1000 cd/m²) → 235
        assert!((ycbcr10_na_ycbcr8([64, 512, 512], &e, &p, &m)[0] - 16.0).abs() < 0.01);
        let kod_1000 = (64.0 + 876.0 * pq(1000.0)).round() as u16;
        let v = ycbcr10_na_ycbcr8([kod_1000, 512, 512], &e, &p, &m);
        assert!((v[0] - 235.0).abs() < 0.6, "1000 cd/m² → {v:?}");
    }

    #[test]
    fn farby_mimo_gamutu_bez_zapornych() {
        let p = Parametre::default();
        let (e, m) = (Eetf::nova(&p), matica_2020_709());
        // čisté základné farby BT.2020 pri 100 cd/m² – výsledok v 0–1, odtieň ostane (najväčšia zložka tá istá)
        for i in 0..3 {
            let mut c = [0.0; 3];
            c[i] = pq(100.0);
            let o = bod(c, &e, &p, &m);
            assert!(o.iter().all(|x| (0.0..=1.0).contains(x)), "{o:?}");
            let najv = (0..3).max_by(|&a, &b| o[a].total_cmp(&o[b])).unwrap();
            assert_eq!(najv, i, "odtieň {i}: {o:?}");
        }
    }

    #[test]
    fn rychly_prevod_ako_presny_vypocet() {
        let p = Parametre::default();
        let lut = PrevodHdr::novy(&p);
        let (e, m) = (Eetf::nova(&p), matica_2020_709());
        // pseudonáhodné platné farby: R′G′B′ PQ BT.2020 v 0–1 → kódy Y′CbCr 10 b (také, aké dekodér vydá)
        let mut s = 12345u32;
        let mut najviac = [0.0f64; 3];
        let mut sucet = 0.0;
        let mut chyby: Vec<f64> = Vec::new();
        let pocet = 20_000;
        for _ in 0..pocet {
            let mut d = || {
                s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (s >> 8) as f64 / (1u32 << 24) as f64
            };
            // obsah v rozsahu masteringu (do 1000 cd/m², PQ ≈ 0,75) – jasnejší by v správnom HDR10 nemal byť
            let hore = pq(p.max_zdroja);
            let rgb = [d() * hore, d() * hore, d() * hore];
            let [y, cb, cr] = rgb_na_ycbcr(rgb, KR_2020, KB_2020);
            let kod = [
                (64.0 + 876.0 * y).round() as u16,
                (512.0 + 896.0 * cb).round() as u16,
                (512.0 + 896.0 * cr).round() as u16,
            ];
            let presne = ycbcr10_na_ycbcr8(kod, &e, &p, &m);
            let t = lut.bod(kod);
            for c in 0..3 {
                let r = (t[c] as f64 - presne[c].clamp(0.0, 255.0)).abs();
                najviac[c] = najviac[c].max(r);
                sucet += r;
                chyby.push(r);
            }
        }
        let priemer = sucet / (3 * pocet) as f64;
        chyby.sort_by(f64::total_cmp);
        let p99 = chyby[chyby.len() * 99 / 100];
        let p999 = chyby[chyby.len() * 999 / 1000];
        eprintln!("priemer {priemer:.3} p99 {p99} p99,9 {p999} najviac {najviac:?}");
        assert!(priemer < 0.3, "priemerná odchýlka {priemer}");
        assert!(p999 <= 1.0, "99,9 % bodov do 1 kódu: {p999}");
        // ojedinelé sýte zelené pri hranici gamutu (3 z 60 000 hodnôt) do 6 kódov Cr – odsýtenie k jasu je tam strmé
        assert!(najviac.iter().all(|&x| x <= 6.0), "najviac 6 kódov: {najviac:?}");
    }
}
