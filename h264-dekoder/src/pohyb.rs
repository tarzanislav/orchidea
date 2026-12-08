//! Medzisnímkové makrobloky rezov P a B (CAVLC): delenia a podoblasti (tab. 7-13, 7-14, 7-17, 7-18),
//! predikcia vektorov (8.4.1.3), P_Skip (8.4.1.1), priama predikcia priestorová a časová (8.4.1.2),
//! predikcia vzoriek s bipredikciou a váženou predikciou explicitnou aj implicitnou (8.4.2.3). Kroky H2b a H2d.

// indexy zoznamov L0/L1 a blokov sú v slučkách čitateľnejšie ako iterátory cez viac polí naraz
#![allow(clippy::needless_range_loop)]

use crate::entropia::Entropia;
use crate::inter;
use crate::makroblok::{DekoderRezu, DruhMb, InfoMb, Referencia, Zvysky, blok8, median};
use crate::obraz::{PoleRoviny, ZdielanyObraz};
use crate::transformacia::{skaluj_4x4, skaluj_8x8, transformuj_4x4, transformuj_8x8};
use orchidea_h264::rez::TypRezu;
use orchidea_jadro::{Chyba, Vysledok};

/// Pracovná pamäť makrobloku, ktorá sa v reze používa opakovane (bez nulovania ≈ 7 kB na makroblok): zvyšky sú mimo
/// práve zapísaných blokov vždy 0 ([`Zvysky::vynuluj`]); predikcia `pj`, `pf` a predikcie zoznamov `tj`, `tf` sa pred
/// čítaním vždy celé prepíšu. Pri chybe sa pamäť nevracia (ďalší makroblok dostane novú vynulovanú).
pub(crate) struct Pracovne {
    pub(crate) z: Zvysky,
    pub(crate) pj: [i32; 256],
    pub(crate) pf: [[i32; 64]; 2],
    tj: [[i32; 256]; 2],
    tf: [[[i32; 64]; 2]; 2],
}

impl std::fmt::Debug for Pracovne {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pracovne")
    }
}

impl Pracovne {
    pub(crate) fn nove() -> Box<Pracovne> {
        Box::new(Pracovne {
            z: Zvysky::nove(),
            pj: [0; 256],
            pf: [[0; 64]; 2],
            tj: [[0; 256]; 2],
            tf: [[[0; 64]; 2]; 2],
        })
    }
}

fn chyba(t: impl Into<String>) -> Chyba {
    Chyba::PoskodeneData(format!("H.264: {}", t.into()))
}

/// Režim predikcie oblasti: bity zoznamov L0 (1) a L1 (2), alebo priama predikcia.
const L0: u8 = 1;
const L1: u8 = 2;
const BI: u8 = 3;
const PRIAMY: u8 = 4;

type Geo = &'static [(i32, i32, i32, i32)];
const G16X16: Geo = &[(0, 0, 16, 16)];
const G16X8: Geo = &[(0, 0, 16, 8), (0, 8, 16, 8)];
const G8X16: Geo = &[(0, 0, 8, 16), (8, 0, 8, 16)];
const G8X8: Geo = &[(0, 0, 8, 8)];
const G8X4: Geo = &[(0, 0, 8, 4), (0, 4, 8, 4)];
const G4X8: Geo = &[(0, 0, 4, 8), (4, 0, 4, 8)];
const G4X4: Geo = &[(0, 0, 4, 4), (4, 0, 4, 4), (0, 4, 4, 4), (4, 4, 4, 4)];

/// Dvojice režimov oblastí B_X_Y_16x8 / B_X_Y_8x16 (tab. 7-14, mb_type 4–21 po dvojiciach).
const B_DVOJICE: [[u8; 2]; 9] =
    [[L0, L0], [L1, L1], [L0, L1], [L1, L0], [L0, BI], [L1, BI], [BI, L0], [BI, L1], [BI, BI]];

/// sub_mb_type rezu B (tab. 7-18).
const B_PODOBLASTI: [(Geo, u8); 13] = [
    (G8X8, PRIAMY),
    (G8X8, L0),
    (G8X8, L1),
    (G8X8, BI),
    (G8X4, L0),
    (G4X8, L0),
    (G8X4, L1),
    (G4X8, L1),
    (G8X4, BI),
    (G4X8, BI),
    (G4X4, L0),
    (G4X4, L1),
    (G4X4, BI),
];

/// Oblasť makrobloku s režimom, refIdx a rozdielmi vektorov pre L0 a L1.
#[derive(Debug, Clone, Copy)]
struct Oblast {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    rezim: u8,
    r: [i8; 2],
    mvd: [[i32; 2]; 2],
}

/// Sused bloku pre kontexty CABAC: blok tohto makrobloku, blok susedného makrobloku, alebo nedostupný.
enum Sused<'s> {
    Vnutri(usize),
    Vonku(&'s InfoMb, usize),
    Ziadny,
}

/// Stav rozboru medzisnímkového makrobloku pre kontexty CABAC: prečítané refIdx a |mvd| po blokoch 4 × 4,
/// bloky 8 × 8 s priamou predikciou.
#[derive(Debug, Clone, Copy)]
struct ParsMb {
    r: [[i8; 16]; 2],
    mvd: [[[u8; 2]; 16]; 2],
    priame: u8,
}

/// Bloky 4 × 4 (raster) oblasti (x, y, w, h).
fn bloky((x, y, w, h): (i32, i32, i32, i32)) -> impl Iterator<Item = usize> + Clone {
    (y / 4..(y + h) / 4).flat_map(move |by| (x / 4..(x + w) / 4).map(move |bx| (by * 4 + bx) as usize))
}

/// Váhy predikcie bloku (8.4.2.3): logWD, w0, w1, o0, o1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Vaha {
    log_wd: i32,
    w: [i32; 2],
    o: [i32; 2],
}

/// Priestorová priama predikcia pre celý makroblok (8.4.1.2.2): refIdx, predikcie vektorov, nulová predikcia.
#[derive(Debug, Clone, Copy)]
struct Priestorova {
    r: [i8; 2],
    mvp: [[i16; 2]; 2],
    nulova: bool,
}

/// Referencia makrobloku (8.4.2.1): snímka, alebo pri makrobloku poľa v MBAFF pole snímky RefPicList[refIdx >> 1]
/// s paritou aktuálneho makrobloku pri párnom refIdx a opačnou pri nepárnom.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RefMb<'a> {
    /// id snímky; pole: bit 31 + 2 · id + parita (rozlíšenie polí pri odblokovaní)
    pub(crate) id: u32,
    /// PicOrderCnt snímky alebo poľa
    pub(crate) poc: i32,
    pub(crate) dlhodoby: bool,
    pub(crate) obraz: &'a ZdielanyObraz,
    /// parita poľa (None = snímka)
    pub(crate) parita: Option<usize>,
}

/// vertMvScale (tab. 8-8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MierkaY {
    Rovnaka,
    SnimkaNaPole,
    PoleNaSnimku,
}

/// Kolokovaný blok (8.4.1.2.1).
#[derive(Debug, Clone, Copy)]
struct Kolokovany {
    r: i8,
    mv: [i16; 2],
    /// id obrazu (snímky alebo poľa), na ktorý ukazoval
    id: u32,
    mierka: MierkaY,
    #[allow(dead_code)]
    pole: bool,
}

fn orez16(v: i32) -> i16 {
    v.clamp(i16::MIN.into(), i16::MAX.into()) as i16
}

/// Rohový blok 4 × 4 bloku 8 × 8 (direct_8x8_inference_flag, 8.4.1.2.1).
fn roh(b: usize) -> usize {
    [0, 3, 12, 15][blok8(b)]
}

/// DistScaleFactor (8-195 až 8-198); `None`, keď sa nedá škálovať (td = 0).
fn mierka(poc: i32, poc0: i32, poc1: i32) -> Option<i32> {
    let tb = (poc - poc0).clamp(-128, 127);
    let td = (poc1 - poc0).clamp(-128, 127);
    if td == 0 {
        return None;
    }
    let tx = (16384 + (td / 2).abs()) / td;
    Some(((tb * tx + 32) >> 6).clamp(-1024, 1023))
}

/// Spojenie predikcií jednej vzorky (8.4.2.3.1, 8.4.2.3.2) – vzorový výpočet pre skúšky [`spoj_oblast`].
#[cfg(test)]
fn spoj(p0: Option<i32>, p1: Option<i32>, v: Option<Vaha>) -> i32 {
    match (p0, p1, v) {
        (Some(a), Some(b), None) => (a + b + 1) >> 1,
        (Some(a), None, None) | (None, Some(a), None) => a,
        (Some(a), Some(b), Some(v)) => (((a * v.w[0] + b * v.w[1] + (1 << v.log_wd)) >> (v.log_wd + 1))
            + ((v.o[0] + v.o[1] + 1) >> 1))
            .clamp(0, 255),
        (Some(a), None, Some(v)) | (None, Some(a), Some(v)) => {
            let l = usize::from(p0.is_none());
            if v.log_wd >= 1 {
                (((a * v.w[l] + (1 << (v.log_wd - 1))) >> v.log_wd) + v.o[l]).clamp(0, 255)
            } else {
                (a * v.w[l] + v.o[l]).clamp(0, 255)
            }
        }
        (None, None, _) => 0,
    }
}

/// Spojenie predikcií oblasti `w × w` od indexu `o` s krokom `krok` – rýchle cesty pre jeden zoznam a priemer.
#[allow(clippy::too_many_arguments)]
fn spoj_oblast(
    ciel: &mut [i32],
    p0: &[i32],
    p1: &[i32],
    je: [bool; 2],
    v: Option<Vaha>,
    o: usize,
    w: usize,
    krok: usize,
) {
    match w {
        16 => spoj_w::<16>(ciel, p0, p1, je, v, o, krok),
        8 => spoj_w::<8>(ciel, p0, p1, je, v, o, krok),
        4 => spoj_w::<4>(ciel, p0, p1, je, v, o, krok),
        2 => spoj_w::<2>(ciel, p0, p1, je, v, o, krok),
        _ => spoj_obecne(ciel, p0, p1, je, v, o, w, krok),
    }
}

/// Spojenie oblasti `W × W` s pevnou šírkou – druh spojenia sa vyberie raz, riadky majú známu dĺžku (bez kontrol
/// hraníc vo vnútornom cykle, vektorizácia).
#[allow(clippy::needless_range_loop)]
#[inline]
fn spoj_w<const W: usize>(
    ciel: &mut [i32],
    p0: &[i32],
    p1: &[i32],
    je: [bool; 2],
    v: Option<Vaha>,
    o: usize,
    krok: usize,
) {
    let riadok = |y: usize| o + y * krok..o + y * krok + W;
    match (je, v) {
        ([true, false], None) => {
            for y in 0..W {
                ciel[riadok(y)].copy_from_slice(&p0[riadok(y)]);
            }
        }
        ([false, true], None) => {
            for y in 0..W {
                ciel[riadok(y)].copy_from_slice(&p1[riadok(y)]);
            }
        }
        ([true, true], None) => {
            for y in 0..W {
                let (c, a, b) = (&mut ciel[riadok(y)], &p0[riadok(y)], &p1[riadok(y)]);
                for i in 0..W {
                    c[i] = (a[i] + b[i] + 1) >> 1;
                }
            }
        }
        ([true, true], Some(v)) => {
            let (w0, w1, z, sh) = (v.w[0], v.w[1], 1 << v.log_wd, v.log_wd + 1);
            let ob = (v.o[0] + v.o[1] + 1) >> 1;
            for y in 0..W {
                let (c, a, b) = (&mut ciel[riadok(y)], &p0[riadok(y)], &p1[riadok(y)]);
                for i in 0..W {
                    c[i] = (((a[i] * w0 + b[i] * w1 + z) >> sh) + ob).clamp(0, 255);
                }
            }
        }
        ([l0, _], Some(v)) => {
            let (p, l) = if l0 { (p0, 0) } else { (p1, 1) };
            let (wl, ol, lw) = (v.w[l], v.o[l], v.log_wd);
            // log_wd = 0: bez zaokrúhlenia (8-270)
            let (z, sh) = if lw >= 1 { (1 << (lw - 1), lw) } else { (0, 0) };
            for y in 0..W {
                let (c, a) = (&mut ciel[riadok(y)], &p[riadok(y)]);
                for i in 0..W {
                    c[i] = (((a[i] * wl + z) >> sh) + ol).clamp(0, 255);
                }
            }
        }
        _ => {}
    }
}

/// Spojenie oblasti ľubovoľnej šírky – vzor pre [`spoj_w`].
#[allow(clippy::too_many_arguments)]
fn spoj_obecne(
    ciel: &mut [i32],
    p0: &[i32],
    p1: &[i32],
    je: [bool; 2],
    v: Option<Vaha>,
    o: usize,
    w: usize,
    krok: usize,
) {
    for y in 0..w {
        let r = o + y * krok..o + y * krok + w;
        let (c, a, b) = (&mut ciel[r.clone()], &p0[r.clone()], &p1[r]);
        match (je, v) {
            ([true, false], None) => c.copy_from_slice(a),
            ([false, true], None) => c.copy_from_slice(b),
            ([true, true], None) => {
                for i in 0..w {
                    c[i] = (a[i] + b[i] + 1) >> 1;
                }
            }
            ([true, true], Some(v)) => {
                let (w0, w1, z, sh) = (v.w[0], v.w[1], 1 << v.log_wd, v.log_wd + 1);
                let o = (v.o[0] + v.o[1] + 1) >> 1;
                for i in 0..w {
                    c[i] = (((a[i] * w0 + b[i] * w1 + z) >> sh) + o).clamp(0, 255);
                }
            }
            ([l0, _], Some(v)) => {
                let (p, l) = if l0 { (a, 0) } else { (b, 1) };
                let (wl, ol, lw) = (v.w[l], v.o[l], v.log_wd);
                if lw >= 1 {
                    let z = 1 << (lw - 1);
                    for i in 0..w {
                        c[i] = (((p[i] * wl + z) >> lw) + ol).clamp(0, 255);
                    }
                } else {
                    for i in 0..w {
                        c[i] = (p[i] * wl + ol).clamp(0, 255);
                    }
                }
            }
            _ => {}
        }
    }
}

impl DekoderRezu<'_> {
    /// Referenčný obraz `r` zo zoznamu `l` (rovnaký rozmer ako dekódovaný obraz).
    fn referencia(&self, l: usize, r: i8) -> Vysledok<Referencia<'_>> {
        usize::try_from(r)
            .ok()
            .and_then(|r| self.zoznamy[l].get(r).copied().flatten())
            .filter(|r| {
                r.obraz.sirka == self.snimka.sirka
                    && r.obraz.vyska == self.snimka.vyska
                    && r.obraz.pocet_mb() == self.mapa.len()
            })
            .ok_or_else(|| chyba(format!("chýba referenčný obraz {r} v zozname {l}")))
    }

    /// Makroblok `a` je makroblok poľa snímky MBAFF.
    pub(crate) fn mb_pola(&self, a: usize) -> bool {
        self.mbaff && self.mapa[a].pole
    }

    /// Parita poľa makrobloku poľa `a` v MBAFF (0 horný makroblok páru, 1 dolný).
    fn parita_mb(&self, a: usize) -> usize {
        (a / self.sirka_mb()) % 2
    }

    /// Referencia `r` zoznamu `l` pre makroblok `a` – pri makrobloku poľa pole snímky (8.4.2.1).
    pub(crate) fn ref_mb(&self, a: usize, l: usize, r: i8) -> Vysledok<RefMb<'_>> {
        if !self.mb_pola(a) {
            let f = self.referencia(l, r)?;
            // obraz poľa: položka zoznamu je pole snímky
            let id = match f.parita {
                Some(p) => (1 << 31) | (f.id << 1) | p as u32,
                None => f.id,
            };
            return Ok(RefMb { id, poc: f.poc, dlhodoby: f.dlhodoby, obraz: f.obraz, parita: f.parita });
        }
        if r < 0 {
            return Err(chyba("záporný refIdx"));
        }
        let f = self.referencia(l, r >> 1)?;
        let p = self.parita_mb(a) ^ (r as usize & 1);
        Ok(RefMb {
            id: (1 << 31) | (f.id << 1) | p as u32,
            poc: f.poc_poli[p],
            dlhodoby: f.dlhodoby,
            obraz: f.obraz,
            parita: Some(p),
        })
    }

    /// Pohybové údaje suseda na polohe (xn, yn) vzhľadom na makroblok `a` pre zoznam `l` (6.4.11.7,
    /// 8.4.1.3.2): `None` = nedostupný; vnútrosnímkový sused alebo nepoužitý zoznam = (−1, 0). Pri MBAFF
    /// sused podľa tab. 6-4 a prepočet medzi makroblokom poľa a snímky (refIdx · 2 a mv_y / 2, alebo naopak).
    fn pohyb_suseda(
        &self,
        a: usize,
        info: &InfoMb,
        hotove: &[bool; 16],
        xn: i32,
        yn: i32,
        l: usize,
    ) -> Option<(i8, [i16; 2])> {
        let dvojica = |n: &InfoMb, b: usize| {
            let r = n.ref_idx[l][blok8(b)];
            if r < 0 { (-1, [0, 0]) } else { (r, n.mv[l][b]) }
        };
        if xn >= 0 && yn >= 0 {
            if xn > 15 {
                return None;
            }
            let b = (yn / 4 * 4 + xn / 4) as usize;
            return hotove[b].then(|| dvojica(info, b));
        }
        if self.mbaff {
            let (m, xw, yw) = self.sused(a, xn, yn, 16)?;
            let n = &self.mapa[m];
            if n.je_intra() {
                return Some((-1, [0, 0]));
            }
            let (mut r, mut mv) = dvojica(n, yw / 4 * 4 + xw / 4);
            if r >= 0 {
                match (info.pole, n.pole) {
                    (true, false) => {
                        r *= 2;
                        mv[1] /= 2;
                    }
                    (false, true) => {
                        r >>= 1;
                        mv[1] = mv[1].saturating_mul(2);
                    }
                    _ => {}
                }
            }
            return Some((r, mv));
        }
        let [ma, mb, mc, md] = self.susedia_mb(a);
        let m = match (xn < 0, yn < 0) {
            (true, true) => md,
            (true, false) => ma,
            _ => {
                if xn > 15 {
                    mc
                } else {
                    mb
                }
            }
        }?;
        let n = &self.mapa[m];
        if n.je_intra() {
            return Some((-1, [0, 0]));
        }
        let (xw, yw) = ((xn + 16) % 16, (yn + 16) % 16);
        Some(dvojica(n, (yw / 4 * 4 + xw / 4) as usize))
    }

    /// Susedia A, B, C (C nahradený D) oblasti (x, y, w) pre zoznam `l`.
    #[allow(clippy::type_complexity)]
    fn susedia_oblasti(
        &self,
        a: usize,
        info: &InfoMb,
        hotove: &[bool; 16],
        (x, y, w): (i32, i32, i32),
        l: usize,
    ) -> [Option<(i8, [i16; 2])>; 3] {
        let na = self.pohyb_suseda(a, info, hotove, x - 1, y, l);
        let nb = self.pohyb_suseda(a, info, hotove, x, y - 1, l);
        let nc = self
            .pohyb_suseda(a, info, hotove, x + w, y - 1, l)
            .or_else(|| self.pohyb_suseda(a, info, hotove, x - 1, y - 1, l));
        [na, nb, nc]
    }

    /// Predikcia vektora oblasti (x, y, w, h) zoznamu `l` s refIdx `r` (8.4.1.3).
    #[allow(clippy::too_many_arguments)]
    fn mvp(
        &self,
        a: usize,
        info: &InfoMb,
        hotove: &[bool; 16],
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i8,
        l: usize,
    ) -> [i16; 2] {
        let [na, nb, nc] = self.susedia_oblasti(a, info, hotove, (x, y, w), l);
        let z = |n: Option<(i8, [i16; 2])>| n.unwrap_or((-1, [0, 0]));
        let ((ra, va), (rb, vb), (rc, vc)) = (z(na), z(nb), z(nc));
        if w == 16 && h == 8 {
            if y == 0 && rb == r {
                return vb;
            }
            if y == 8 && ra == r {
                return va;
            }
        }
        if w == 8 && h == 16 {
            if x == 0 && ra == r {
                return va;
            }
            if x == 8 && rc == r {
                return vc;
            }
        }
        // 8.4.1.3.1: B aj C nedostupné a A dostupné → B = C = A
        let (rb, vb, rc, vc) =
            if nb.is_none() && nc.is_none() && na.is_some() { (ra, va, ra, va) } else { (rb, vb, rc, vc) };
        match (ra == r, rb == r, rc == r) {
            (true, false, false) => va,
            (false, true, false) => vb,
            (false, false, true) => vc,
            _ => median(va, vb, vc),
        }
    }

    /// Kolokovaný blok k bloku `b` makrobloku `a` (8.4.1.2.1): refIdxCol, mvCol (bez prepočtu), id obrazu, na ktorý
    /// ukazuje, a vertMvScale. Pri MBAFF podľa tab. 8-8 (AFRM/AFRM): pár kolokovaného obrazu je pár poľa alebo snímky;
    /// colPic je vždy snímka RefPicList1[0] (obrazy polí zatiaľ nie sú podporované).
    fn kolokovany(&self, a: usize, info: &InfoMb, b: usize) -> Vysledok<Kolokovany> {
        let col = self.referencia(1, 0)?;
        let bc = if self.sps.priama_8x8 { roh(b) } else { b };
        let (mut m, mut blok, mut mierka) = (a, bc, MierkaY::Rovnaka);
        let w = self.sirka_mb();
        let (x, r) = (a % w, a / w);
        let horny_col = (r / 2) * 2 * w + x;
        let (xcol, ycol) = ((bc % 4) * 4, (bc / 4) * 4);
        if let Some(cp) = self.pole_obrazu {
            // aktuálny obraz je pole (tab. 8-6, 8-8, riadky FLD)
            if col.obraz.kodovany_polami {
                // FLD/FLD: tá istá adresa v poli RefPicList1[0]
                m = (r / 2 * 2 + col.parita.unwrap_or(cp)) * w + x;
            } else if col.obraz.mb(horny_col).pole {
                // FLD/AFRM, pár poľa: mbAddrCol3 = 2 · CurrMbAddr + bottom_field_flag
                m = (r / 2 * 2 + cp) * w + x;
            } else {
                // FLD/FRM alebo pár snímky: mbAddrCol1/2 (+ yCol / 8), yM = (2 · yCol) % 16
                m = horny_col + (ycol / 8) * w;
                let ym = (2 * ycol) % 16;
                blok = (ym / 4) * 4 + xcol / 4;
                mierka = MierkaY::SnimkaNaPole;
            }
        } else if self.mbaff || col.obraz.mb(horny_col).pole {
            // snímka MBAFF, alebo snímka s kolokovanou snímkou kódovanou ako polia (FRM/FLD ako snímkový makroblok)
            match (info.pole, col.obraz.mb(horny_col).pole) {
                (false, true) => {
                    // mbAddrCol6: pole kolokovaného páru bližšie v POC, yM = 8 · (CurrMbAddr % 2) + 4 · (yCol / 8)
                    let horne = (col.poc_poli[0] - self.poc).abs() < (col.poc_poli[1] - self.poc).abs();
                    m = horny_col + if horne { 0 } else { w };
                    let ym = 8 * (r % 2) + 4 * (ycol / 8);
                    blok = (ym / 4) * 4 + xcol / 4;
                    mierka = MierkaY::PoleNaSnimku;
                }
                (true, false) => {
                    // mbAddrCol7 = 2 · (CurrMbAddr / 2) + yCol / 8, yM = (2 · yCol) % 16
                    m = horny_col + (ycol / 8) * w;
                    let ym = (2 * ycol) % 16;
                    blok = (ym / 4) * 4 + xcol / 4;
                    mierka = MierkaY::SnimkaNaPole;
                }
                _ => {}
            }
        }
        let n = col.obraz.mb(m);
        if n.je_intra() {
            return Ok(Kolokovany { r: -1, mv: [0, 0], id: u32::MAX, mierka, pole: n.pole });
        }
        let l = usize::from(n.ref_idx[0][blok8(blok)] < 0);
        Ok(Kolokovany {
            r: n.ref_idx[l][blok8(blok)],
            mv: n.mv[l][blok],
            id: n.ref_id[l][blok8(blok)],
            mierka,
            pole: n.pole,
        })
    }

    /// MapColToList0 (8.4.1.2.3): refIdxL0 obrazu, na ktorý ukazoval kolokovaný blok (id snímky alebo poľa).
    fn map_col_list0(&self, a: usize, k: &Kolokovany) -> i8 {
        // id snímky z id poľa (bit 31 + 2 · id + parita)
        let snimka = |id: u32| if id & (1 << 31) != 0 { (id & 0x7fff_ffff) >> 1 } else { id };
        let hladaj = |id: u32| {
            self.zoznamy[0].iter().position(|o| o.is_some_and(|o| o.id == id)).map_or(0, |i| i as i8)
        };
        if let Some(cp) = self.pole_obrazu {
            // obraz poľa: zoznam polí – pole, na ktoré ukazoval kolokovaný blok, pri snímke jej pole s paritou
            // aktuálneho obrazu (8.4.1.2.3)
            let (id, par) = if k.id & (1 << 31) != 0 {
                ((k.id & 0x7fff_ffff) >> 1, (k.id & 1) as usize)
            } else {
                (k.id, cp)
            };
            return self.zoznamy[0]
                .iter()
                .position(|o| o.is_some_and(|o| o.id == id && o.parita == Some(par)))
                .map_or(0, |i| i as i8);
        }
        match k.mierka {
            MierkaY::Rovnaka if self.mb_pola(a) => {
                // pole → pole: index snímky · 2, + 1 pri opačnej parite
                let r = hladaj(snimka(k.id));
                let opacna = k.id & (1 << 31) != 0 && (k.id & 1) as usize != self.parita_mb(a);
                (r << 1) + i8::from(opacna)
            }
            MierkaY::Rovnaka => hladaj(k.id),
            MierkaY::SnimkaNaPole => hladaj(k.id) << 1,
            MierkaY::PoleNaSnimku => hladaj(snimka(k.id)),
        }
    }

    /// Priestorová priama predikcia – časť spoločná pre celý makroblok (8.4.1.2.2).
    fn priestorova(&self, a: usize, info: &InfoMb) -> Priestorova {
        let hotove = [false; 16];
        let mut r = [-1i8; 2];
        let mut mvp = [[0i16; 2]; 2];
        let min_kladne = |x: i8, y: i8| if x >= 0 && y >= 0 { x.min(y) } else { x.max(y) };
        for (l, rl) in r.iter_mut().enumerate() {
            let s = self.susedia_oblasti(a, info, &hotove, (0, 0, 16), l);
            let [ra, rb, rc] = s.map(|n| n.map_or(-1, |n| n.0));
            *rl = min_kladne(ra, min_kladne(rb, rc));
        }
        let nulova = r[0] < 0 && r[1] < 0;
        if nulova {
            r = [0, 0];
        } else {
            for l in 0..2 {
                if r[l] >= 0 {
                    mvp[l] = self.mvp(a, info, &hotove, 0, 0, 16, 16, r[l], l);
                }
            }
        }
        Priestorova { r, mvp, nulova }
    }

    /// Priama predikcia bloku 8 × 8 `i8x8` (B_Skip, B_Direct_16x16, B_Direct_8x8).
    fn priamy_8x8(
        &self,
        a: usize,
        info: &mut InfoMb,
        i8x8: usize,
        pr: &mut Option<Priestorova>,
    ) -> Vysledok<()> {
        let bloky = {
            let (x, y) = ((i8x8 % 2) * 2, (i8x8 / 2) * 2);
            [y * 4 + x, y * 4 + x + 1, (y + 1) * 4 + x, (y + 1) * 4 + x + 1]
        };
        if self.rez.priama_priestorova {
            let p = match pr {
                Some(p) => *p,
                None => {
                    let p = self.priestorova(a, info);
                    *pr = Some(p);
                    p
                }
            };
            let kratkodoby = !self.referencia(1, 0)?.dlhodoby;
            for l in 0..2 {
                info.ref_idx[l][i8x8] = p.r[l];
                info.ref_id[l][i8x8] = if p.r[l] >= 0 { self.ref_mb(a, l, p.r[l])?.id } else { u32::MAX };
            }
            // colZeroFlag treba len pri refIdx 0 niektorého zoznamu; pri direct_8x8_inference_flag je kolokovaný
            // blok pre celý blok 8 × 8 ten istý (roh)
            let treba_col = !p.nulova && (p.r[0] == 0 || p.r[1] == 0);
            let mut posledny: Option<bool> = None;
            for b in bloky {
                // colZeroFlag: mvCol v jednotkách kolokovaného makrobloku (bez prepočtu – pozn. 2)
                let nula_col = match (treba_col, posledny) {
                    (false, _) => false,
                    (true, Some(n)) if self.sps.priama_8x8 => n,
                    _ => {
                        let k = self.kolokovany(a, info, b)?;
                        let n = kratkodoby
                            && k.r == 0
                            && (-1..=1).contains(&k.mv[0])
                            && (-1..=1).contains(&k.mv[1]);
                        posledny = Some(n);
                        n
                    }
                };
                for l in 0..2 {
                    info.mv[l][b] =
                        if p.nulova || p.r[l] < 0 || (p.r[l] == 0 && nula_col) { [0, 0] } else { p.mvp[l] };
                }
            }
        } else {
            // časová priama predikcia (8.4.1.2.3)
            let k0 = self.kolokovany(a, info, bloky[0])?;
            let r0 = if k0.r < 0 { 0 } else { self.map_col_list0(a, &k0) };
            let (p0, p1) = (self.ref_mb(a, 0, r0)?, self.ref_mb(a, 1, 0)?);
            info.ref_idx[0][i8x8] = r0;
            info.ref_idx[1][i8x8] = 0;
            info.ref_id[0][i8x8] = p0.id;
            info.ref_id[1][i8x8] = p1.id;
            // currPicOrField: pri makrobloku poľa pole aktuálneho obrazu s paritou makrobloku
            let poc = if self.mb_pola(a) { self.poc_poli[self.parita_mb(a)] } else { self.poc };
            let dsf = if p0.dlhodoby { None } else { mierka(poc, p0.poc, p1.poc) };
            for b in bloky {
                // pri direct_8x8_inference_flag je kolokovaný blok celého bloku 8 × 8 ten istý (roh)
                let k = if self.sps.priama_8x8 { k0 } else { self.kolokovany(a, info, b)? };
                let mut mc = k.mv;
                match k.mierka {
                    MierkaY::SnimkaNaPole => mc[1] /= 2,
                    MierkaY::PoleNaSnimku => mc[1] = mc[1].saturating_mul(2),
                    MierkaY::Rovnaka => {}
                }
                let (m0, m1) = match dsf {
                    None => (mc, [0, 0]),
                    Some(d) => {
                        let m0 = mc.map(|v| orez16((d * i32::from(v) + 128) >> 8));
                        (
                            m0,
                            [
                                orez16(i32::from(m0[0]) - i32::from(mc[0])),
                                orez16(i32::from(m0[1]) - i32::from(mc[1])),
                            ],
                        )
                    }
                };
                info.mv[0][b] = m0;
                info.mv[1][b] = m1;
            }
        }
        Ok(())
    }

    /// Váhy bloku s refIdx `rr` pre jas a farby (`None` = predvolené spojenie).
    fn vahy(&self, a: usize, rr: [i8; 2]) -> Vysledok<Option<[Vaha; 3]>> {
        let explicitne = match self.rez.typ {
            TypRezu::P | TypRezu::Sp => self.pps.vazena_predikcia,
            _ => self.pps.vazena_bipredikcia == 1,
        };
        if explicitne {
            let Some(v) = &self.rez.vahy else { return Ok(None) };
            let mut out = [Vaha { log_wd: v.log2_jas as i32, w: [0; 2], o: [0; 2] }; 3];
            out[1].log_wd = v.log2_farba as i32;
            out[2].log_wd = v.log2_farba as i32;
            // refIdxLXWP: pri makrobloku poľa v MBAFF refIdx >> 1 (8.4.2.3)
            let posun = usize::from(self.mb_pola(a));
            for l in 0..2 {
                let Ok(r) = usize::try_from(rr[l]) else { continue };
                let vr = v.zoznam[l].get(r >> posun);
                let (wj, oj) = vr.and_then(|v| v.jas).unwrap_or((1 << v.log2_jas, 0));
                out[0].w[l] = wj;
                out[0].o[l] = oj;
                for k in 0..2 {
                    let (wf, of) = vr.and_then(|v| v.farba).map_or((1 << v.log2_farba, 0), |f| f[k]);
                    out[1 + k].w[l] = wf;
                    out[1 + k].o[l] = of;
                }
            }
            return Ok(Some(out));
        }
        if self.rez.typ == TypRezu::B && self.pps.vazena_bipredikcia == 2 && rr[0] >= 0 && rr[1] >= 0 {
            // implicitné váhy (8.4.2.3.1): podľa vzdialeností POC
            // pri makrobloku poľa POC polí (currPicOrField, pic0, pic1 – 8.4.2.3.1)
            let (p0, p1) = (self.ref_mb(a, 0, rr[0])?, self.ref_mb(a, 1, rr[1])?);
            let poc = if self.mb_pola(a) { self.poc_poli[self.parita_mb(a)] } else { self.poc };
            let w1 =
                if p0.dlhodoby || p1.dlhodoby { None } else { mierka(poc, p0.poc, p1.poc).map(|d| d >> 2) };
            let w1 = w1.filter(|w| (-64..=128).contains(w)).unwrap_or(32);
            return Ok(Some([Vaha { log_wd: 5, w: [64 - w1, w1], o: [0; 2] }; 3]));
        }
        Ok(None)
    }

    /// Predikcia vzoriek medzisnímkového makrobloku po oblastiach s rovnakým pohybom (celý makroblok, bloky
    /// 8 × 8 alebo 4 × 4): interpolácia z L0 a L1, potom spojenie s váhami (8.4.2.3).
    fn predikcia_inter(&self, a: usize, info: &InfoMb, p: &mut Pracovne) -> Vysledok<()> {
        let Pracovne { pj, pf, tj, tf, .. } = p;
        // makroblok poľa (MBAFF aj obraz poľa): súradnice v poli (riadok poľa = 16 · riadok párov)
        let pole = self.mapa[a].pole;
        let w_mb = self.sirka_mb();
        let px = ((a % w_mb) * 16) as i32;
        let py = if pole { ((a / w_mb / 2) * 16) as i32 } else { ((a / w_mb) * 16) as i32 };
        // rovnaký pohyb blokov 4 × 4 (refIdx a vektory použitých zoznamov)
        let pohyb = |b: usize| {
            let r = [info.ref_idx[0][blok8(b)], info.ref_idx[1][blok8(b)]];
            (r, [0, 1].map(|l| if r[l] >= 0 { info.mv[l][b] } else { [0, 0] }))
        };
        let mut kusy: [(usize, usize, usize); 16] = [(0, 0, 0); 16];
        let mut n = 0;
        if (1..16).all(|b| pohyb(b) == pohyb(0)) {
            kusy[0] = (0, 0, 4);
            n = 1;
        } else {
            for q in 0..4 {
                let (qx, qy) = ((q % 2) * 2, (q / 2) * 2);
                let b0 = qy * 4 + qx;
                if [b0 + 1, b0 + 4, b0 + 5].iter().all(|&b| pohyb(b) == pohyb(b0)) {
                    kusy[n] = (qx, qy, 2);
                    n += 1;
                } else {
                    for b in [b0, b0 + 1, b0 + 4, b0 + 5] {
                        kusy[n] = (b % 4, b / 4, 1);
                        n += 1;
                    }
                }
            }
        }
        for &(bx, by, d) in &kusy[..n] {
            let b = by * 4 + bx;
            let (rr, mv) = pohyb(b);
            let (w, wc) = (d * 4, d * 2);
            let (oj, of) = (by * 4 * 16 + bx * 4, by * 2 * 8 + bx * 2);
            let mut je = [false; 2];
            for l in 0..2 {
                if rr[l] < 0 {
                    continue;
                }
                je[l] = true;
                let r = self.ref_mb(a, l, rr[l])?;
                let (x, y) = (px + bx as i32 * 4, py + by as i32 * 4);
                if let Some(p) = r.parita {
                    let rov = PoleRoviny { r: r.obraz.rovina(0), parita: p };
                    inter::predikcia_jasu(&rov, x, y, mv[l], w, w, &mut tj[l][oj..], 16);
                    // zvislá zložka vektora farby medzi poľami rôznej parity (tab. 8-10)
                    let posun = match (p, self.parita_mb(a)) {
                        (0, 1) => 2,
                        (1, 0) => -2,
                        _ => 0,
                    };
                    let mvc = [mv[l][0], mv[l][1].saturating_add(posun)];
                    for k in 0..2 {
                        let rov = PoleRoviny { r: r.obraz.rovina(1 + k), parita: p };
                        inter::predikcia_farby(&rov, x / 2, y / 2, mvc, wc, wc, &mut tf[l][k][of..], 8);
                    }
                } else {
                    inter::predikcia_jasu(&r.obraz.rovina(0), x, y, mv[l], w, w, &mut tj[l][oj..], 16);
                    for k in 0..2 {
                        let rov = r.obraz.rovina(1 + k);
                        inter::predikcia_farby(&rov, x / 2, y / 2, mv[l], wc, wc, &mut tf[l][k][of..], 8);
                    }
                }
            }
            if !je[0] && !je[1] {
                return Err(chyba("medzisnímkový blok bez referencie"));
            }
            let v = self.vahy(a, rr)?;
            spoj_oblast(pj, &tj[0], &tj[1], je, v.map(|v| v[0]), oj, w, 16);
            for k in 0..2 {
                spoj_oblast(&mut pf[k], &tf[0][k], &tf[1][k], je, v.map(|v| v[1 + k]), of, wc, 8);
            }
        }
        Ok(())
    }

    /// Zápis predikcie (bez zvyškov) do snímky.
    fn zapis_predikciu(&mut self, a: usize, pj: &[i32; 256], pf: &[[i32; 64]; 2]) {
        let (px, py, kr) = self.poloha(a);
        let w = self.snimka.sirka;
        for y in 0..16 {
            for (d, &v) in
                self.snimka.y[(py + y * kr) * w + px..][..16].iter_mut().zip(&pj[y * 16..y * 16 + 16])
            {
                *d = v as u8;
            }
        }
        self.zapis_farby(a, pf);
    }

    /// P_Skip (8.4.1.1) alebo B_Skip (priama predikcia) – bez zvyškov.
    pub(crate) fn preskoceny(&mut self, a: usize, qp: i32) -> Vysledok<()> {
        let mut info = InfoMb {
            rez: self.index_rezu,
            qp,
            druh: DruhMb::Inter,
            preskoceny: true,
            pole: self.pole_mb,
            ..InfoMb::default()
        };
        if self.rez.typ == TypRezu::B {
            info.priamy16 = true;
            info.priame = 0xf;
            let mut pr = None;
            for i in 0..4 {
                self.priamy_8x8(a, &mut info, i, &mut pr)?;
            }
        } else {
            let hotove = [false; 16];
            let na = self.pohyb_suseda(a, &info, &hotove, -1, 0, 0);
            let nb = self.pohyb_suseda(a, &info, &hotove, 0, -1, 0);
            let nula = Some((0i8, [0i16, 0]));
            let mv = if na.is_none() || nb.is_none() || na == nula || nb == nula {
                [0, 0]
            } else {
                self.mvp(a, &info, &hotove, 0, 0, 16, 16, 0, 0)
            };
            info.ref_idx[0] = [0; 4];
            info.mv[0] = [mv; 16];
            info.ref_id[0] = [self.ref_mb(a, 0, 0)?.id; 4];
        }
        let mut p = self.pracovne.take().unwrap_or_else(Pracovne::nove);
        self.predikcia_inter(a, &info, &mut p)?;
        self.zapis_predikciu(a, &p.pj, &p.pf);
        self.pracovne = Some(p);
        self.mapa[a] = info;
        Ok(())
    }

    /// Sused bloku na polohe (xn, yn) vzhľadom na makroblok `a` pre kontexty CABAC (A = (x − 1, y),
    /// B = (x, y − 1)).
    fn sused_bloku(&self, a: usize, xn: i32, yn: i32) -> Sused<'_> {
        if xn >= 0 && yn >= 0 {
            return Sused::Vnutri((yn / 4 * 4 + xn / 4) as usize);
        }
        if self.mbaff {
            return match self.sused(a, xn, yn, 16) {
                Some((m, xw, yw)) => Sused::Vonku(&self.mapa[m], yw / 4 * 4 + xw / 4),
                None => Sused::Ziadny,
            };
        }
        let [ma, mb, _, _] = self.susedia_mb(a);
        match (xn < 0, ma, mb) {
            (true, Some(m), _) => Sused::Vonku(&self.mapa[m], (yn / 4 * 4 + 3) as usize),
            (false, _, Some(m)) => Sused::Vonku(&self.mapa[m], (12 + xn / 4) as usize),
            _ => Sused::Ziadny,
        }
    }

    /// Prírastok kontextu ref_idx_lX oblasti na (x, y) (9.3.3.1.1.6): refIdx > 0 suseda, ktorý nie je
    /// preskočený, vnútrosnímkový ani s priamou predikciou.
    fn prir_ref(&self, a: usize, par: &ParsMb, x: i32, y: i32, l: usize) -> usize {
        let cond = |s: Sused| -> usize {
            usize::from(match s {
                Sused::Vnutri(b) => par.priame & (1 << blok8(b)) == 0 && par.r[l][b] > 0,
                Sused::Vonku(n, b) => {
                    // snímkový makroblok so susedom poľa: refIdx > 1 (9-12)
                    let prah = if self.mbaff && !self.pole_mb && n.pole { 1 } else { 0 };
                    !n.preskoceny
                        && !n.je_intra()
                        && n.priame & (1 << blok8(b)) == 0
                        && n.ref_idx[l][blok8(b)] > prah
                }
                Sused::Ziadny => false,
            })
        };
        cond(self.sused_bloku(a, x - 1, y)) + 2 * cond(self.sused_bloku(a, x, y - 1))
    }

    /// Prírastok kontextu mvd_lX zložky `z` oblasti na (x, y) zo súčtu |mvd| susedov A a B (9.3.3.1.1.7).
    fn prir_mvd(&self, a: usize, par: &ParsMb, x: i32, y: i32, l: usize, z: usize) -> usize {
        let abs = |s: Sused| -> u32 {
            match s {
                Sused::Vnutri(b) => u32::from(par.mvd[l][b][z]),
                Sused::Vonku(n, b) => {
                    // zvislá zložka medzi makroblokom poľa a snímky (9-15, 9-16)
                    let v = u32::from(n.mvd[l][b][z]);
                    match (z == 1 && self.mbaff, self.pole_mb, n.pole) {
                        (true, false, true) => v * 2,
                        (true, true, false) => v / 2,
                        _ => v,
                    }
                }
                Sused::Ziadny => 0,
            }
        };
        let sucet = abs(self.sused_bloku(a, x - 1, y)) + abs(self.sused_bloku(a, x, y - 1));
        if sucet < 3 {
            0
        } else if sucet <= 32 {
            1
        } else {
            2
        }
    }

    /// ref_idx_lX a mvd_lX jednej oblasti so zápisom do stavu rozboru makrobloku.
    fn citaj_ref(
        &self,
        e: &mut Entropia,
        a: usize,
        par: &mut ParsMb,
        o: (i32, i32, i32, i32),
        l: usize,
    ) -> Vysledok<i8> {
        // makroblok poľa v MBAFF: dvojnásobný počet referencií (polia)
        let n = self.rez.referencii[l] << u32::from(self.mb_pola(a));
        let inc = if e.je_cabac() && n > 1 { self.prir_ref(a, par, o.0, o.1, l) } else { 0 };
        let r = e.ref_idx(n, inc)?;
        for b in bloky(o) {
            par.r[l][b] = r;
        }
        Ok(r)
    }

    fn citaj_mvd(
        &self,
        e: &mut Entropia,
        a: usize,
        par: &mut ParsMb,
        o: (i32, i32, i32, i32),
        l: usize,
    ) -> Vysledok<[i32; 2]> {
        let mut v = [0i32; 2];
        for (z, vz) in v.iter_mut().enumerate() {
            let inc = if e.je_cabac() { self.prir_mvd(a, par, o.0, o.1, l, z) } else { 0 };
            *vz = e.mvd(z, inc)?;
        }
        for b in bloky(o) {
            par.mvd[l][b] = v.map(|x| x.unsigned_abs().min(255) as u8);
        }
        Ok(v)
    }

    /// Oblasti makrobloku zo syntaxe mb_pred / sub_mb_pred (7.3.5.1, 7.3.5.2).
    fn citaj_oblasti(
        &self,
        e: &mut Entropia,
        a: usize,
        mb_type: u32,
        par: &mut ParsMb,
    ) -> Vysledok<Vec<Oblast>> {
        let b = self.rez.typ == TypRezu::B;
        let mut oblasti = Vec::with_capacity(16);
        let osem = if b { mb_type == 22 } else { mb_type >= 3 };
        if !osem {
            let (geo, rezimy): (Geo, [u8; 2]) = if !b {
                ([G16X16, G16X8, G8X16][mb_type as usize], [L0, L0])
            } else {
                match mb_type {
                    1..=3 => (G16X16, [[L0, L1, BI][mb_type as usize - 1]; 2]),
                    _ => {
                        let k = (mb_type - 4) as usize;
                        (if k.is_multiple_of(2) { G16X8 } else { G8X16 }, B_DVOJICE[k / 2])
                    }
                }
            };
            let mut r = [[-1i8; 2]; 2];
            for l in 0..2 {
                for (i, &g) in geo.iter().enumerate() {
                    if rezimy[i] & (1 << l) != 0 {
                        r[i][l] = self.citaj_ref(e, a, par, g, l)?;
                    }
                }
            }
            let mut mvd = [[[0i32; 2]; 2]; 2];
            for l in 0..2 {
                for (i, &g) in geo.iter().enumerate() {
                    if rezimy[i] & (1 << l) != 0 {
                        mvd[i][l] = self.citaj_mvd(e, a, par, g, l)?;
                    }
                }
            }
            for (i, &(x, y, w, h)) in geo.iter().enumerate() {
                oblasti.push(Oblast { x, y, w, h, rezim: rezimy[i], r: r[i], mvd: mvd[i] });
            }
        } else {
            let mut sub = [(G8X8, L0); 4];
            for (i, s) in sub.iter_mut().enumerate() {
                *s = if b {
                    B_PODOBLASTI[e.sub_mb_type_b()? as usize]
                } else {
                    ([G8X8, G8X4, G4X8, G4X4][e.sub_mb_type_p()? as usize], L0)
                };
                if s.1 == PRIAMY {
                    par.priame |= 1 << i;
                }
            }
            let ref0 = !b && mb_type == 4; // P_8x8ref0
            let blok8x8 = |i: usize| ((i as i32 % 2) * 8, (i as i32 / 2) * 8, 8, 8);
            let mut r = [[-1i8; 2]; 4];
            for l in 0..2 {
                for i in 0..4 {
                    if sub[i].1 & (1 << l) != 0 {
                        r[i][l] = if ref0 {
                            for bb in bloky(blok8x8(i)) {
                                par.r[l][bb] = 0;
                            }
                            0
                        } else {
                            self.citaj_ref(e, a, par, blok8x8(i), l)?
                        };
                    }
                }
            }
            let mut mvd = [[[[0i32; 2]; 2]; 4]; 4];
            for l in 0..2 {
                for i in 0..4 {
                    if sub[i].1 & (1 << l) != 0 {
                        let (x8, y8, _, _) = blok8x8(i);
                        for (j, &(x, y, w, h)) in sub[i].0.iter().enumerate() {
                            mvd[i][j][l] = self.citaj_mvd(e, a, par, (x8 + x, y8 + y, w, h), l)?;
                        }
                    }
                }
            }
            for (i, &(geo, rezim)) in sub.iter().enumerate() {
                let (x8, y8, _, _) = blok8x8(i);
                for (j, &(x, y, w, h)) in geo.iter().enumerate() {
                    oblasti.push(Oblast { x: x8 + x, y: y8 + y, w, h, rezim, r: r[i], mvd: mvd[i][j] });
                }
            }
        }
        Ok(oblasti)
    }

    /// Medzisnímkový makroblok rezu P (mb_type 0–4) alebo B (mb_type 0–22).
    pub(crate) fn inter(&mut self, e: &mut Entropia, a: usize, qp: &mut i32, mb_type: u32) -> Vysledok<()> {
        let mut info = InfoMb {
            rez: self.index_rezu,
            qp: *qp,
            druh: DruhMb::Inter,
            pole: self.pole_mb,
            ..InfoMb::default()
        };
        let mut pr = None;
        let priamy16 = self.rez.typ == TypRezu::B && mb_type == 0;
        // noSubMbPartSizeLessThan8x8Flag (7.3.5)
        let mut aspon_8x8 = true;
        if priamy16 {
            // B_Direct_16x16
            info.priamy16 = true;
            info.priame = 0xf;
            for i in 0..4 {
                self.priamy_8x8(a, &mut info, i, &mut pr)?;
            }
        } else {
            let mut par = ParsMb { r: [[-1; 16]; 2], mvd: [[[0; 2]; 16]; 2], priame: 0 };
            let oblasti = self.citaj_oblasti(e, a, mb_type, &mut par)?;
            info.mvd = par.mvd;
            info.priame = par.priame;
            aspon_8x8 = oblasti
                .iter()
                .all(|o| if o.rezim == PRIAMY { self.sps.priama_8x8 } else { o.w >= 8 && o.h >= 8 });
            // vektory v poradí oblastí (8.4.1)
            let mut hotove = [false; 16];
            for o in &oblasti {
                let bloky = (o.y / 4..(o.y + o.h) / 4)
                    .flat_map(|by| (o.x / 4..(o.x + o.w) / 4).map(move |bx| (by * 4 + bx) as usize));
                if o.rezim == PRIAMY {
                    self.priamy_8x8(a, &mut info, ((o.y / 8) * 2 + o.x / 8) as usize, &mut pr)?;
                } else {
                    for l in 0..2 {
                        if o.r[l] < 0 {
                            continue;
                        }
                        let p = self.mvp(a, &info, &hotove, o.x, o.y, o.w, o.h, o.r[l], l);
                        let mv =
                            [orez16(i32::from(p[0]) + o.mvd[l][0]), orez16(i32::from(p[1]) + o.mvd[l][1])];
                        let id = self.ref_mb(a, l, o.r[l])?.id;
                        for b in bloky.clone() {
                            info.mv[l][b] = mv;
                            info.ref_idx[l][blok8(b)] = o.r[l];
                            info.ref_id[l][blok8(b)] = id;
                        }
                    }
                }
                for b in bloky {
                    hotove[b] = true;
                }
            }
        }
        let cbp = {
            let (jas, farba) = self.prir_cbp(a);
            e.cbp(false, jas, farba)?
        };
        let (cbp_luma, cbp_farby) = (cbp & 15, cbp >> 4);
        info.cbp = cbp;
        if cbp_luma > 0 && self.pps.transformacia_8x8 && aspon_8x8 && (!priamy16 || self.sps.priama_8x8) {
            let inc = if e.je_cabac() { self.prir_susedia(a, 1, false, |n| n.t8x8) } else { 0 };
            info.t8x8 = e.t8x8(inc)?;
        }
        if cbp != 0 {
            self.qp_delta(e, qp)?;
        } else {
            self.prir_qp = 0;
        }
        info.qp = *qp;
        let mut p = self.pracovne.take().unwrap_or_else(Pracovne::nove);
        debug_assert!(p.z.je_nulove());
        self.citaj_zvysky(e, &mut info, a, false, cbp_luma, cbp_farby, *qp, &mut p.z)?;
        self.predikcia_inter(a, &info, &mut p)?;
        if cbp == 0 {
            // bez zvyškov: predikcia (už v 0 … 255) priamo do snímky
            self.zapis_predikciu(a, &p.pj, &p.pf);
            self.pracovne = Some(p);
            self.mapa[a] = info;
            return Ok(());
        }
        let Pracovne { z, pj, pf, .. } = &mut *p;
        let (px, py, kr) = self.poloha(a);
        let w = self.snimka.sirka;
        if info.t8x8 {
            for b8 in 0..4 {
                let (x8, y8) = ((b8 % 2) * 8, (b8 / 2) * 8);
                let mut r = z.jas8[b8];
                if cbp_luma & (1 << b8) != 0 {
                    skaluj_8x8(&mut r, *qp, &self.kvant.ls8[1]);
                    transformuj_8x8(&mut r);
                }
                for y in 0..8 {
                    for x in 0..8 {
                        let v = pj[(y8 + y) * 16 + x8 + x] + r[y * 8 + x];
                        self.snimka.y[(py + (y8 + y) * kr) * w + px + x8 + x] = v.clamp(0, 255) as u8;
                    }
                }
            }
        } else {
            for b in 0..16 {
                let (bx, by) = (b % 4, b / 4);
                let mut r = z.jas[b];
                if info.pocty[b] != 0 {
                    skaluj_4x4(&mut r, *qp, None, &self.kvant.ls4[3]);
                    transformuj_4x4(&mut r);
                }
                for y in 0..4 {
                    for x in 0..4 {
                        let v = pj[(by * 4 + y) * 16 + bx * 4 + x] + r[y * 4 + x];
                        self.snimka.y[(py + (by * 4 + y) * kr) * w + px + bx * 4 + x] = v.clamp(0, 255) as u8;
                    }
                }
            }
        }
        self.rekonstrukcia_farby(z, pf, *qp, false);
        self.zapis_farby(a, pf);
        z.vynuluj(false, cbp_luma, cbp_farby);
        self.pracovne = Some(p);
        self.mapa[a] = info;
        Ok(())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn mierka_poc() {
        // obraz v strede medzi referenciami: DistScaleFactor = 128 (polovica z 256)
        assert_eq!(mierka(2, 0, 4), Some(128));
        assert_eq!(mierka(2, 4, 4), None);
    }

    #[test]
    fn spojenie_vah() {
        assert_eq!(spoj(Some(10), Some(21), None), 16);
        let v = Vaha { log_wd: 5, w: [32, 32], o: [0, 0] };
        assert_eq!(spoj(Some(10), Some(21), Some(v)), 16);
        let v = Vaha { log_wd: 6, w: [64, 0], o: [-3, 0] };
        assert_eq!(spoj(Some(100), None, Some(v)), 97);
    }

    /// Rýchle cesty spoj_oblast sa zhodujú so vzorovým spojením pre všetky kombinácie zoznamov a váh.
    #[test]
    fn spoj_oblast_ako_vzor() {
        let a: Vec<i32> = (0..64).map(|i| i * 37 % 256).collect();
        let b: Vec<i32> = (0..64).map(|i| i * 91 % 256).collect();
        let vahy = [
            None,
            Some(Vaha { log_wd: 5, w: [20, 44], o: [0, 0] }),
            Some(Vaha { log_wd: 6, w: [70, -3], o: [-9, 14] }),
            Some(Vaha { log_wd: 0, w: [1, 2], o: [5, -5] }),
        ];
        for je in [[true, false], [false, true], [true, true]] {
            for v in vahy {
                let mut c = vec![0i32; 64];
                spoj_oblast(&mut c, &a, &b, je, v, 0, 8, 8);
                for i in 0..64 {
                    assert_eq!(c[i], spoj(je[0].then_some(a[i]), je[1].then_some(b[i]), v), "{je:?} {v:?}");
                }
                // pevné šírky 16, 4, 2 a všeobecná 3 v okne s krokom 16 sa zhodujú so všeobecnou verziou
                let a16: Vec<i32> = (0..256).map(|i| i * 37 % 256).collect();
                let b16: Vec<i32> = (0..256).map(|i| i * 91 % 256).collect();
                for w in [16usize, 4, 2, 3] {
                    let (mut c1, mut c2) = (vec![7i32; 256], vec![7i32; 256]);
                    spoj_oblast(&mut c1, &a16, &b16, je, v, 0, w, 16);
                    spoj_obecne(&mut c2, &a16, &b16, je, v, 0, w, 16);
                    assert_eq!(c1, c2, "{je:?} {v:?} šírka {w}");
                }
            }
        }
    }
}
