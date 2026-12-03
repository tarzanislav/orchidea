//! Stratový WebP (VP8) – kľúčová snímka podľa RFC 6386.
//!
//! Postup: hlavička snímky a booleovský (aritmetický) dekodér (časť 7, 9), režimy makroblokov (11), koeficienty
//! (13), spätná kvantizácia (14.1), inverzná Walshova–Hadamardova a diskrétna kosínusová transformácia (14.3,
//! 14.4), predikcia vnútri snímky (12) a slučkový filter (15). Predikcia používa body pred filtrovaním – filter
//! sa preto použije na celú snímku až po rekonštrukcii, v poradí makroblokov ako v norme.
//!
//! Výstup sú roviny Y, U, V (4 : 2 : 0) v rozmere zaokrúhlenom nahor na makrobloky 16 × 16.

use super::vp8_tabulky as tab;
use crate::obraz::Limity;
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(s: &str) -> Chyba {
    Chyba::PoskodeneData(format!("WebP (VP8): {s}"))
}

/// Dekódovaná snímka: roviny po riadkoch s krokom `y_krok` a `uv_krok` (zarovnané na makrobloky).
#[derive(Debug, Clone)]
pub struct Snimka {
    pub sirka: usize,
    pub vyska: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub y_krok: usize,
    pub uv_krok: usize,
}

/// Rozmery z hlavičky kľúčovej snímky (bez dekódovania).
pub fn rozmery(data: &[u8]) -> Vysledok<(usize, usize)> {
    if data.len() < 10 || data[3..6] != [0x9D, 0x01, 0x2A] {
        return Err(chyba("chýba podpis kľúčovej snímky"));
    }
    if data[0] & 1 != 0 {
        return Err(chyba("nie je kľúčová snímka"));
    }
    let w = (u16::from_le_bytes([data[6], data[7]]) & 0x3FFF) as usize;
    let h = (u16::from_le_bytes([data[8], data[9]]) & 0x3FFF) as usize;
    if w == 0 || h == 0 {
        return Err(chyba("nulový rozmer"));
    }
    Ok((w, h))
}

// ----------------------------------------------------------------------------------- booleovský dekodér

/// Booleovský dekodér (RFC 6386, časť 7): okno 2 bajtov, rozsah 128–255. Za koncom údajov číta nuly.
struct Bool<'a> {
    data: &'a [u8],
    poz: usize,
    hodnota: u32,
    rozsah: u32,
    bitov: u32,
}

impl<'a> Bool<'a> {
    fn novy(data: &'a [u8]) -> Bool<'a> {
        let b = |i: usize| data.get(i).copied().unwrap_or(0) as u32;
        Bool { data, poz: 2, hodnota: b(0) << 8 | b(1), rozsah: 255, bitov: 0 }
    }

    #[inline]
    fn bit(&mut self, p: u8) -> bool {
        let delenie = 1 + (((self.rozsah - 1) * p as u32) >> 8);
        let velke = delenie << 8;
        let vysledok = if self.hodnota >= velke {
            self.rozsah -= delenie;
            self.hodnota -= velke;
            true
        } else {
            self.rozsah = delenie;
            false
        };
        // normalizácia: rozsah späť na 128–255, po každých 8 bitoch ďalší bajt
        let posun = self.rozsah.leading_zeros().saturating_sub(24);
        if posun > 0 {
            self.rozsah <<= posun;
            self.hodnota <<= posun;
            self.bitov += posun;
            if self.bitov >= 8 {
                self.bitov -= 8;
                let bajt = self.data.get(self.poz).copied().unwrap_or(0) as u32;
                self.poz += 1;
                self.hodnota |= bajt << self.bitov;
            }
        }
        vysledok
    }

    /// Číslo bez znamienka z `n` bitov (najvyšší prvý, pravdepodobnosť 1/2).
    fn cislo(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| v << 1 | self.bit(128) as u32)
    }

    /// Číslo so znamienkom: `n` bitov veľkosti a bit znamienka.
    fn so_znamienkom(&mut self, n: u32) -> i32 {
        let v = self.cislo(n) as i32;
        if self.bit(128) { -v } else { v }
    }

    /// Nepovinné číslo so znamienkom (príznak, potom hodnota); inak 0.
    fn volitelne(&mut self, n: u32) -> i32 {
        if self.bit(128) { self.so_znamienkom(n) } else { 0 }
    }

    /// Hodnota zo stromu (listy sú záporné; pravdepodobnosť uzla `i` je `p[i / 2]`).
    fn strom(&mut self, strom: &[i8], p: &[u8]) -> u8 {
        let mut i = 0usize;
        loop {
            let n = strom[i + self.bit(p[i >> 1]) as usize];
            if n <= 0 {
                return (-n) as u8;
            }
            i = n as usize;
        }
    }
}

// ----------------------------------------------------------------------------------- hlavička

/// Kvantizačné kroky jedného segmentu: [jednosmerná, striedavé].
#[derive(Debug, Clone, Copy, Default)]
struct Kvant {
    y1: [i32; 2],
    y2: [i32; 2],
    uv: [i32; 2],
}

/// Sila slučkového filtra (0 = bez filtra).
#[derive(Debug, Clone, Copy, Default)]
struct SilaFiltra {
    uroven: i32,
    vnutorna: i32,
    hev: i32,
}

/// Údaje makrobloku pre slučkový filter.
#[derive(Debug, Clone, Copy, Default)]
struct InfoMb {
    segment: u8,
    b_pred: bool,
    /// filtrovať aj vnútorné hrany (makroblok má koeficienty alebo režim 4 × 4)
    vnutri: bool,
}

/// Dekóduje kľúčovú snímku VP8 (obsah kusu „VP8 “).
pub fn dekoduj(data: &[u8], limity: &Limity) -> Vysledok<Snimka> {
    let (sirka, vyska) = rozmery(data)?;
    limity.over(sirka as u64, vyska as u64, 4)?;
    let tag = data[0] as usize | (data[1] as usize) << 8 | (data[2] as usize) << 16;
    if (tag >> 1) & 7 > 3 {
        return Err(chyba("neznáma verzia"));
    }
    let dlzka_prveho = tag >> 5;
    let prvy = data.get(10..10 + dlzka_prveho).ok_or_else(|| chyba("prvý oddiel presahuje údaje"))?;
    let mut b = Bool::novy(prvy);
    let _farebny_priestor = b.cislo(1);
    let _orezavanie = b.cislo(1);
    // segmentácia (9.3)
    let segmentacia = b.cislo(1) == 1;
    let (mut mapa, mut absolutne) = (false, false);
    let (mut seg_q, mut seg_f, mut seg_p) = ([0i32; 4], [0i32; 4], [255u8; 3]);
    if segmentacia {
        mapa = b.cislo(1) == 1;
        if b.cislo(1) == 1 {
            absolutne = b.cislo(1) == 1;
            for q in &mut seg_q {
                *q = b.volitelne(7);
            }
            for f in &mut seg_f {
                *f = b.volitelne(6);
            }
        }
        if mapa {
            for p in &mut seg_p {
                *p = if b.bit(128) { b.cislo(8) as u8 } else { 255 };
            }
        }
    }
    // slučkový filter (9.6)
    let jednoduchy = b.cislo(1) == 1;
    let uroven = b.cislo(6) as i32;
    let ostrost = b.cislo(3) as i32;
    let (mut delta_ref, mut delta_rezim) = ([0i32; 4], [0i32; 4]);
    let delty = b.cislo(1) == 1;
    if delty && b.cislo(1) == 1 {
        for d in &mut delta_ref {
            *d = b.volitelne(6);
        }
        for d in &mut delta_rezim {
            *d = b.volitelne(6);
        }
    }
    let pocet_oddielov = 1usize << b.cislo(2);
    // kvantizácia (9.6)
    let q_zaklad = b.cislo(7) as i32;
    let dq: [i32; 5] = std::array::from_fn(|_| b.volitelne(4));
    let _obnov_pravdepodobnosti = b.cislo(1);
    let mut prav: tab::Pravdepodobnosti = tab::KOEF;
    for (i, druh) in prav.iter_mut().enumerate() {
        for (j, pasmo) in druh.iter_mut().enumerate() {
            for (k, kontext) in pasmo.iter_mut().enumerate() {
                for (l, p) in kontext.iter_mut().enumerate() {
                    if b.bit(tab::AKTUALIZACIA[i][j][k][l]) {
                        *p = b.cislo(8) as u8;
                    }
                }
            }
        }
    }
    let preskakovanie = b.cislo(1) == 1;
    let p_preskok = if preskakovanie { b.cislo(8) as u8 } else { 0 };
    // oddiely koeficientov (9.5)
    let mut poz = 10 + dlzka_prveho;
    let tabulka = 3 * (pocet_oddielov - 1);
    let velkosti = data.get(poz..poz + tabulka).ok_or_else(|| chyba("chýba tabuľka oddielov"))?;
    poz += tabulka;
    let mut oddiely: Vec<Bool> = Vec::with_capacity(pocet_oddielov);
    for i in 0..pocet_oddielov {
        let n = if i + 1 < pocet_oddielov {
            velkosti[3 * i] as usize
                | (velkosti[3 * i + 1] as usize) << 8
                | (velkosti[3 * i + 2] as usize) << 16
        } else {
            data.len().saturating_sub(poz)
        };
        let kus = data.get(poz..poz + n).ok_or_else(|| chyba("oddiel presahuje údaje"))?;
        oddiely.push(Bool::novy(kus));
        poz += n;
    }
    // kvantizácia a filter po segmentoch
    let kvant: [Kvant; 4] = std::array::from_fn(|s| {
        let q = if segmentacia { if absolutne { seg_q[s] } else { q_zaklad + seg_q[s] } } else { q_zaklad };
        let i = |d: i32| (q + d).clamp(0, 127) as usize;
        Kvant {
            y1: [tab::DC_Q[i(dq[0])], tab::AC_Q[i(0)]],
            y2: [tab::DC_Q[i(dq[1])] * 2, (tab::AC_Q[i(dq[2])] * 155 / 100).max(8)],
            uv: [tab::DC_Q[i(dq[3])].min(132), tab::AC_Q[i(dq[4])]],
        }
    });
    let sily: [[SilaFiltra; 2]; 4] = std::array::from_fn(|s| {
        let zaklad = if segmentacia { if absolutne { seg_f[s] } else { uroven + seg_f[s] } } else { uroven };
        std::array::from_fn(|b4| {
            let mut u = zaklad;
            if delty {
                // kľúčová snímka: referenčná snímka je vnútorná (delta 0), režim 4 × 4 má deltu režimu 0
                u += delta_ref[0];
                if b4 == 1 {
                    u += delta_rezim[0];
                }
            }
            let u = u.clamp(0, 63);
            let mut vnutorna = u;
            if ostrost > 0 {
                vnutorna >>= if ostrost > 4 { 2 } else { 1 };
                vnutorna = vnutorna.min(9 - ostrost);
            }
            SilaFiltra {
                uroven: u,
                vnutorna: vnutorna.max(1),
                hev: if u >= 40 {
                    2
                } else if u >= 15 {
                    1
                } else {
                    0
                },
            }
        })
    });
    // makrobloky
    let (mbw, mbh) = (sirka.div_ceil(16), vyska.div_ceil(16));
    let (y_krok, uv_krok) = (mbw * 16, mbw * 8);
    let mut s = Snimka {
        sirka,
        vyska,
        y: vec![0; y_krok * mbh * 16],
        u: vec![0; uv_krok * mbh * 8],
        v: vec![0; uv_krok * mbh * 8],
        y_krok,
        uv_krok,
    };
    let mut info = vec![InfoMb::default(); mbw * mbh];
    // kontexty: režimy blokov 4 × 4 nad (dolný rad makrobloku nad) a vľavo; nenulové bloky nad a vľavo
    let mut rezimy_nad = vec![[tab::B_DC; 4]; mbw];
    let mut nz_nad = vec![Nenulove::default(); mbw];
    for mby in 0..mbh {
        let mut rezimy_vlavo = [tab::B_DC; 4];
        let mut nz_vlavo = Nenulove::default();
        let oddiel = mby & (pocet_oddielov - 1);
        for mbx in 0..mbw {
            let segment = if mapa {
                if !b.bit(seg_p[0]) { b.bit(seg_p[1]) as u8 } else { 2 + b.bit(seg_p[2]) as u8 }
            } else {
                0
            };
            let preskoc = preskakovanie && b.bit(p_preskok);
            let ymod = b.strom(&tab::STROM_Y, &tab::PRAV_Y);
            let mut bmody = [0u8; 16];
            if ymod == tab::B {
                for i in 0..16 {
                    let nad = if i < 4 { rezimy_nad[mbx][i] } else { bmody[i - 4] };
                    let vlavo = if i & 3 == 0 { rezimy_vlavo[i >> 2] } else { bmody[i - 1] };
                    bmody[i] = b.strom(&tab::STROM_B, &tab::PRAV_B[nad as usize][vlavo as usize]);
                }
            } else {
                let implicitny = match ymod {
                    tab::V => tab::B_VE,
                    tab::H => tab::B_HE,
                    tab::TM => tab::B_TM,
                    _ => tab::B_DC,
                };
                bmody = [implicitny; 16];
            }
            rezimy_nad[mbx] = [bmody[12], bmody[13], bmody[14], bmody[15]];
            rezimy_vlavo = [bmody[3], bmody[7], bmody[11], bmody[15]];
            let uvmod = b.strom(&tab::STROM_UV, &tab::PRAV_UV);
            let i16 = ymod != tab::B;
            let mut koef = [0i32; 25 * 16];
            let nenulove = if preskoc {
                nz_nad[mbx].vynuluj(i16);
                nz_vlavo.vynuluj(i16);
                false
            } else {
                koeficienty(
                    &mut oddiely[oddiel],
                    &prav,
                    &kvant[segment as usize],
                    i16,
                    &mut nz_nad[mbx],
                    &mut nz_vlavo,
                    &mut koef,
                )
            };
            rekonstruuj(&mut s, mbx, mby, mbw, ymod, &bmody, uvmod, &koef);
            info[mby * mbw + mbx] = InfoMb { segment, b_pred: !i16, vnutri: !i16 || nenulove };
        }
    }
    // úroveň 0 v hlavičke vypne filter celej snímky (aj keď by segmenty alebo delty dali viac)
    if uroven > 0 {
        filtruj_snimku(&mut s, mbw, mbh, &info, &sily, jednoduchy);
    }
    Ok(s)
}

// ----------------------------------------------------------------------------------- koeficienty

/// Príznaky „blok mal nenulový koeficient“ pozdĺž jednej hrany makrobloku.
#[derive(Debug, Clone, Copy, Default)]
struct Nenulove {
    y: [bool; 4],
    u: [bool; 2],
    v: [bool; 2],
    y2: bool,
}

impl Nenulove {
    fn vynuluj(&mut self, i16: bool) {
        let y2 = self.y2;
        *self = Nenulove::default();
        // makroblok bez bloku Y2 (režim 4 × 4) kontext Y2 nemení
        if !i16 {
            self.y2 = y2;
        }
    }
}

/// Koeficienty makrobloku: 16 blokov Y, 4 U, 4 V, prípadne Y2 (index 24). Vráti, či bol niektorý nenulový.
fn koeficienty(
    b: &mut Bool,
    prav: &tab::Pravdepodobnosti,
    q: &Kvant,
    i16: bool,
    nad: &mut Nenulove,
    vlavo: &mut Nenulove,
    koef: &mut [i32; 400],
) -> bool {
    let mut nenulove = false;
    let prvy = if i16 {
        let mut y2 = [0i32; 16];
        let ctx = nad.y2 as usize + vlavo.y2 as usize;
        let n = blok(b, &prav[1], ctx, 0, q.y2, &mut y2);
        nad.y2 = n > 0;
        vlavo.y2 = n > 0;
        nenulove |= n > 0;
        // inverzná WHT: jednosmerné zložky 16 blokov Y
        let dc = iwht(&y2);
        for (i, d) in dc.iter().enumerate() {
            koef[i * 16] = *d as i16 as i32;
        }
        1
    } else {
        0
    };
    let druh = if i16 { 0 } else { 3 };
    for y in 0..4 {
        for x in 0..4 {
            let ctx = nad.y[x] as usize + vlavo.y[y] as usize;
            let i = y * 4 + x;
            let n = blok(b, &prav[druh], ctx, prvy, q.y1, &mut koef[i * 16..i * 16 + 16]);
            let nz = n > prvy;
            nad.y[x] = nz;
            vlavo.y[y] = nz;
            nenulove |= nz;
        }
    }
    for (c, zaciatok) in [(0usize, 16usize), (1, 20)] {
        for y in 0..2 {
            for x in 0..2 {
                let (n_nad, n_vlavo) =
                    if c == 0 { (&mut nad.u[x], &mut vlavo.u[y]) } else { (&mut nad.v[x], &mut vlavo.v[y]) };
                let ctx = *n_nad as usize + *n_vlavo as usize;
                let i = zaciatok + y * 2 + x;
                let n = blok(b, &prav[2], ctx, 0, q.uv, &mut koef[i * 16..i * 16 + 16]);
                *n_nad = n > 0;
                *n_vlavo = n > 0;
                nenulove |= n > 0;
            }
        }
    }
    nenulove
}

/// Koeficienty jedného bloku 4 × 4 (spätne kvantované, v poradí bloku). Vráti polohu konca bloku (EOB).
fn blok(
    b: &mut Bool,
    p: &[[[u8; 11]; 3]; 8],
    ctx: usize,
    prvy: usize,
    dq: [i32; 2],
    von: &mut [i32],
) -> usize {
    let mut i = prvy;
    let mut pr = &p[tab::PASMA[i]][ctx];
    if !b.bit(pr[0]) {
        return i;
    }
    loop {
        // nuly (po nule nemôže nasledovať koniec bloku)
        while !b.bit(pr[1]) {
            i += 1;
            if i == 16 {
                return 16;
            }
            pr = &p[tab::PASMA[i]][0];
        }
        let (v, kontext) = if !b.bit(pr[2]) { (1, 1) } else { (hodnota(b, pr), 2) };
        let v = if b.bit(128) { -v } else { v };
        // koeficient sa uchováva v 16 bitoch ako v norme (pri poškodených údajoch pretečie, nespadne)
        von[tab::CIKCAK[i]] = (v * if i > 0 { dq[1] } else { dq[0] }) as i16 as i32;
        i += 1;
        if i == 16 {
            return 16;
        }
        pr = &p[tab::PASMA[i]][kontext];
        if !b.bit(pr[0]) {
            return i;
        }
    }
}

/// Hodnota koeficientu 2 a viac (strom tokenov od uzla 6, kategórie s doplnkovými bitmi).
fn hodnota(b: &mut Bool, pr: &[u8; 11]) -> i32 {
    if !b.bit(pr[3]) {
        if !b.bit(pr[4]) { 2 } else { 3 + b.bit(pr[5]) as i32 }
    } else if !b.bit(pr[6]) {
        if !b.bit(pr[7]) { 5 + b.bit(159) as i32 } else { 7 + 2 * b.bit(165) as i32 + b.bit(145) as i32 }
    } else {
        let (zaklad, bity): (i32, &[u8]) = if !b.bit(pr[8]) {
            if !b.bit(pr[9]) { (11, &tab::KAT3) } else { (19, &tab::KAT4) }
        } else if !b.bit(pr[10]) {
            (35, &tab::KAT5)
        } else {
            (67, &tab::KAT6)
        };
        zaklad + bity.iter().fold(0, |v, &p| 2 * v + b.bit(p) as i32)
    }
}

// ----------------------------------------------------------------------------------- transformácie

/// Inverzná Walshova–Hadamardova transformácia bloku Y2 (14.3).
fn iwht(x: &[i32; 16]) -> [i32; 16] {
    let mut t = [0i32; 16];
    for i in 0..4 {
        let (a, b, c, d) = (x[i], x[4 + i], x[8 + i], x[12 + i]);
        let (a1, b1, c1, d1) = (a + d, b + c, b - c, a - d);
        t[i] = a1 + b1;
        t[4 + i] = c1 + d1;
        t[8 + i] = a1 - b1;
        t[12 + i] = d1 - c1;
    }
    let mut v = [0i32; 16];
    for r in 0..4 {
        let (a, b, c, d) = (t[4 * r], t[4 * r + 1], t[4 * r + 2], t[4 * r + 3]);
        let (a1, b1, c1, d1) = (a + d, b + c, b - c, a - d);
        v[4 * r] = (a1 + b1 + 3) >> 3;
        v[4 * r + 1] = (c1 + d1 + 3) >> 3;
        v[4 * r + 2] = (a1 - b1 + 3) >> 3;
        v[4 * r + 3] = (d1 - c1 + 3) >> 3;
    }
    v
}

/// Násobenie konštantami √2·cos(π/8) − 1 a √2·sin(π/8) v pevnej čiarke 16 bitov (14.4).
#[inline]
fn c1(x: i32) -> i32 {
    x.wrapping_add(((x as i64 * 20091) >> 16) as i32)
}

#[inline]
fn s1(x: i32) -> i32 {
    ((x as i64 * 35468) >> 16) as i32
}

/// Inverzná DCT bloku 4 × 4 pripočítaná k predikcii (14.4).
fn idct_pripocitaj(k: &[i32], ciel: &mut [u8], krok: usize, poz: usize) {
    if k.iter().all(|&v| v == 0) {
        return;
    }
    let mut t = [0i32; 16];
    if k[1..].iter().all(|&v| v == 0) {
        t = [k[0]; 16];
        // len jednosmerná zložka: rovnaký výsledok ako celá transformácia
        for v in &mut t {
            *v = (*v + 4) >> 3;
        }
    } else {
        let mut m = [0i32; 16];
        for i in 0..4 {
            let a = k[i] + k[8 + i];
            let b = k[i] - k[8 + i];
            let c = s1(k[4 + i]) - c1(k[12 + i]);
            let d = c1(k[4 + i]) + s1(k[12 + i]);
            m[i] = a + d;
            m[12 + i] = a - d;
            m[4 + i] = b + c;
            m[8 + i] = b - c;
        }
        for r in 0..4 {
            let i = 4 * r;
            let a = m[i] + m[i + 2];
            let b = m[i] - m[i + 2];
            let c = s1(m[i + 1]) - c1(m[i + 3]);
            let d = c1(m[i + 1]) + s1(m[i + 3]);
            t[i] = (a + d + 4) >> 3;
            t[i + 3] = (a - d + 4) >> 3;
            t[i + 1] = (b + c + 4) >> 3;
            t[i + 2] = (b - c + 4) >> 3;
        }
    }
    for r in 0..4 {
        for c in 0..4 {
            let p = &mut ciel[poz + r * krok + c];
            *p = (*p as i32 + t[4 * r + c]).clamp(0, 255) as u8;
        }
    }
}

// ----------------------------------------------------------------------------------- predikcia

/// Okolie bloku pre predikciu: horný rad (s pokračovaním vpravo), ľavý stĺpec a roh. Mimo snímky platia
/// hodnoty normy: nad snímkou 127, vľavo od nej 129, roh v hornom rade 127.
#[allow(clippy::too_many_arguments)]
fn okolie(
    rovina: &[u8],
    krok: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    nad: &mut [u8],
    vlavo: &mut [u8],
) -> u8 {
    if y > 0 {
        nad[..w].copy_from_slice(&rovina[(y - 1) * krok + x..(y - 1) * krok + x + w]);
    } else {
        nad[..w].fill(127);
    }
    for (r, l) in vlavo[..h].iter_mut().enumerate() {
        *l = if x > 0 { rovina[(y + r) * krok + x - 1] } else { 129 };
    }
    if y == 0 {
        127
    } else if x == 0 {
        129
    } else {
        rovina[(y - 1) * krok + x - 1]
    }
}

/// Predikcia bloku `n × n` (16 jas, 8 farebné zložky) režimom DC, V, H alebo TM.
#[allow(clippy::too_many_arguments)]
fn predikcia_bloku(
    rovina: &mut [u8],
    krok: usize,
    x: usize,
    y: usize,
    n: usize,
    rezim: u8,
    ma_nad: bool,
    ma_vlavo: bool,
) {
    let mut nad = [0u8; 16];
    let mut vlavo = [0u8; 16];
    let roh = okolie(rovina, krok, x, y, n, n, &mut nad, &mut vlavo) as i32;
    let posun = if n == 16 { 4 } else { 3 };
    let sn: u32 = nad[..n].iter().map(|&v| v as u32).sum();
    let sl: u32 = vlavo[..n].iter().map(|&v| v as u32).sum();
    let dc = match (ma_nad, ma_vlavo) {
        (true, true) => ((sn + sl + n as u32) >> (posun + 1)) as u8,
        (true, false) => ((sn + (n as u32 >> 1)) >> posun) as u8,
        (false, true) => ((sl + (n as u32 >> 1)) >> posun) as u8,
        (false, false) => 128,
    };
    for r in 0..n {
        for c in 0..n {
            rovina[(y + r) * krok + x + c] = match rezim {
                tab::V => nad[c],
                tab::H => vlavo[r],
                tab::TM => (vlavo[r] as i32 + nad[c] as i32 - roh).clamp(0, 255) as u8,
                _ => dc,
            };
        }
    }
}

#[inline]
fn avg2(a: u8, b: u8) -> u8 {
    ((a as u16 + b as u16 + 1) >> 1) as u8
}

#[inline]
fn avg3(a: u8, b: u8, c: u8) -> u8 {
    ((a as u16 + 2 * b as u16 + c as u16 + 2) >> 2) as u8
}

/// Predikcia bloku 4 × 4 (12.3): `a` = 8 bodov nad blokom (4 nad a 4 vpravo hore), `l` = 4 vľavo, `p` = roh.
fn predikcia_4x4(rezim: u8, a: &[u8; 8], l: &[u8; 4], p: u8) -> [[u8; 4]; 4] {
    let mut b = [[0u8; 4]; 4];
    // hrana od dolného ľavého bodu cez roh po horný pravý: E[0..9]
    let e = [l[3], l[2], l[1], l[0], p, a[0], a[1], a[2], a[3]];
    match rezim {
        tab::B_TM => {
            for (r, riadok) in b.iter_mut().enumerate() {
                for (c, v) in riadok.iter_mut().enumerate() {
                    *v = (l[r] as i32 + a[c] as i32 - p as i32).clamp(0, 255) as u8;
                }
            }
        }
        tab::B_VE => {
            let horny =
                [avg3(p, a[0], a[1]), avg3(a[0], a[1], a[2]), avg3(a[1], a[2], a[3]), avg3(a[2], a[3], a[4])];
            b = [horny; 4];
        }
        tab::B_HE => {
            let v =
                [avg3(p, l[0], l[1]), avg3(l[0], l[1], l[2]), avg3(l[1], l[2], l[3]), avg3(l[2], l[3], l[3])];
            for (r, riadok) in b.iter_mut().enumerate() {
                *riadok = [v[r]; 4];
            }
        }
        tab::B_LD => {
            for (r, riadok) in b.iter_mut().enumerate() {
                for (c, v) in riadok.iter_mut().enumerate() {
                    let i = r + c;
                    *v = avg3(a[i], a[i + 1], a[(i + 2).min(7)]);
                }
            }
        }
        tab::B_RD => {
            for (r, riadok) in b.iter_mut().enumerate() {
                for (c, v) in riadok.iter_mut().enumerate() {
                    let i = 4 + c - r;
                    *v = avg3(e[i - 1], e[i], e[i + 1]);
                }
            }
        }
        tab::B_VR => {
            b[3][0] = avg3(e[1], e[2], e[3]);
            b[2][0] = avg3(e[2], e[3], e[4]);
            b[3][1] = avg3(e[3], e[4], e[5]);
            b[1][0] = b[3][1];
            b[2][1] = avg2(e[4], e[5]);
            b[0][0] = b[2][1];
            b[3][2] = avg3(e[4], e[5], e[6]);
            b[1][1] = b[3][2];
            b[2][2] = avg2(e[5], e[6]);
            b[0][1] = b[2][2];
            b[3][3] = avg3(e[5], e[6], e[7]);
            b[1][2] = b[3][3];
            b[2][3] = avg2(e[6], e[7]);
            b[0][2] = b[2][3];
            b[1][3] = avg3(e[6], e[7], e[8]);
            b[0][3] = avg2(e[7], e[8]);
        }
        tab::B_VL => {
            b[0][0] = avg2(a[0], a[1]);
            b[1][0] = avg3(a[0], a[1], a[2]);
            b[2][0] = avg2(a[1], a[2]);
            b[0][1] = b[2][0];
            b[1][1] = avg3(a[1], a[2], a[3]);
            b[3][0] = b[1][1];
            b[2][1] = avg2(a[2], a[3]);
            b[0][2] = b[2][1];
            b[3][1] = avg3(a[2], a[3], a[4]);
            b[1][2] = b[3][1];
            b[2][2] = avg2(a[3], a[4]);
            b[0][3] = b[2][2];
            b[3][2] = avg3(a[3], a[4], a[5]);
            b[1][3] = b[3][2];
            b[2][3] = avg3(a[4], a[5], a[6]);
            b[3][3] = avg3(a[5], a[6], a[7]);
        }
        tab::B_HD => {
            b[3][0] = avg2(e[0], e[1]);
            b[3][1] = avg3(e[0], e[1], e[2]);
            b[2][0] = avg2(e[1], e[2]);
            b[3][2] = b[2][0];
            b[2][1] = avg3(e[1], e[2], e[3]);
            b[3][3] = b[2][1];
            b[2][2] = avg2(e[2], e[3]);
            b[1][0] = b[2][2];
            b[2][3] = avg3(e[2], e[3], e[4]);
            b[1][1] = b[2][3];
            b[1][2] = avg2(e[3], e[4]);
            b[0][0] = b[1][2];
            b[1][3] = avg3(e[3], e[4], e[5]);
            b[0][1] = b[1][3];
            b[0][2] = avg3(e[4], e[5], e[6]);
            b[0][3] = avg3(e[5], e[6], e[7]);
        }
        tab::B_HU => {
            b[0][0] = avg2(l[0], l[1]);
            b[0][1] = avg3(l[0], l[1], l[2]);
            b[0][2] = avg2(l[1], l[2]);
            b[1][0] = b[0][2];
            b[0][3] = avg3(l[1], l[2], l[3]);
            b[1][1] = b[0][3];
            b[1][2] = avg2(l[2], l[3]);
            b[2][0] = b[1][2];
            b[1][3] = avg3(l[2], l[3], l[3]);
            b[2][1] = b[1][3];
            b[2][2] = l[3];
            b[2][3] = l[3];
            b[3] = [l[3]; 4];
        }
        _ => {
            let s: u32 = a[..4].iter().chain(l.iter()).map(|&v| v as u32).sum();
            b = [[((s + 4) >> 3) as u8; 4]; 4];
        }
    }
    b
}

/// Rekonštrukcia makrobloku: predikcia a pripočítanie zvyškov.
#[allow(clippy::too_many_arguments)]
fn rekonstruuj(
    s: &mut Snimka,
    mbx: usize,
    mby: usize,
    mbw: usize,
    ymod: u8,
    bmody: &[u8; 16],
    uvmod: u8,
    koef: &[i32; 400],
) {
    let (x0, y0) = (mbx * 16, mby * 16);
    let yk = s.y_krok;
    if ymod == tab::B {
        for i in 0..16 {
            let (r, c) = (i >> 2, i & 3);
            let (x, y) = (x0 + 4 * c, y0 + 4 * r);
            let mut a = [127u8; 8];
            let mut l = [0u8; 4];
            let p = okolie(&s.y, yk, x, y, 4, 4, &mut a, &mut l);
            // vpravo hore: v pravom stĺpci makrobloku z radu nad makroblokom (aj pre nižšie bloky)
            if y0 > 0 {
                let rad = if c == 3 { y0 - 1 } else { y - 1 };
                if c < 3 || mbx + 1 < mbw {
                    let od = rad * yk + x + 4;
                    a[4..8].copy_from_slice(&s.y[od..od + 4]);
                } else {
                    // posledný makroblok v rade: opakuje sa posledný bod radu nad
                    a[4..8].fill(s.y[rad * yk + x0 + 15]);
                }
            } else if c < 3 && r > 0 {
                let od = (y - 1) * yk + x + 4;
                a[4..8].copy_from_slice(&s.y[od..od + 4]);
            }
            let pred = predikcia_4x4(bmody[i], &a, &l, p);
            for (rr, riadok) in pred.iter().enumerate() {
                s.y[(y + rr) * yk + x..(y + rr) * yk + x + 4].copy_from_slice(riadok);
            }
            idct_pripocitaj(&koef[i * 16..i * 16 + 16], &mut s.y, yk, y * yk + x);
        }
    } else {
        predikcia_bloku(&mut s.y, yk, x0, y0, 16, ymod, mby > 0, mbx > 0);
        for i in 0..16 {
            let (r, c) = (i >> 2, i & 3);
            idct_pripocitaj(&koef[i * 16..i * 16 + 16], &mut s.y, yk, (y0 + 4 * r) * yk + x0 + 4 * c);
        }
    }
    let uk = s.uv_krok;
    let (cx, cy) = (mbx * 8, mby * 8);
    for (rovina, zaciatok) in [(&mut s.u, 16usize), (&mut s.v, 20)] {
        predikcia_bloku(rovina, uk, cx, cy, 8, uvmod, mby > 0, mbx > 0);
        for j in 0..4 {
            let (r, c) = (j >> 1, j & 1);
            let i = zaciatok + j;
            idct_pripocitaj(&koef[i * 16..i * 16 + 16], rovina, uk, (cy + 4 * r) * uk + cx + 4 * c);
        }
    }
}

// ----------------------------------------------------------------------------------- slučkový filter

#[inline]
fn c8(v: i32) -> i32 {
    v.clamp(-128, 127)
}

#[inline]
fn u2s(v: u8) -> i32 {
    v as i32 - 128
}

#[inline]
fn s2u(v: i32) -> u8 {
    (c8(v) + 128) as u8
}

/// Úprava dvoch bodov pri hrane (15.2); vráti použitú hodnotu `a`.
#[inline]
fn spolocna_uprava(r: &mut [u8], i: usize, k: usize, vonkajsie: bool) -> i32 {
    let (p1, p0, q0, q1) = (u2s(r[i - 2 * k]), u2s(r[i - k]), u2s(r[i]), u2s(r[i + k]));
    let a = c8(if vonkajsie { c8(p1 - q1) } else { 0 } + 3 * (q0 - p0));
    let b = c8(a + 3) >> 3;
    let a = c8(a + 4) >> 3;
    r[i] = s2u(q0 - a);
    r[i - k] = s2u(p0 + b);
    a
}

#[inline]
fn hrana_ok(r: &[u8], i: usize, k: usize, limit: i32) -> bool {
    let d = |a: usize, b: usize| (r[a] as i32 - r[b] as i32).abs();
    d(i - k, i) * 2 + (d(i - 2 * k, i + k) >> 1) <= limit
}

#[inline]
fn normalny_ok(r: &[u8], i: usize, k: usize, vnutorna: i32, limit: i32) -> bool {
    let d = |a: usize, b: usize| (r[a] as i32 - r[b] as i32).abs();
    hrana_ok(r, i, k, limit)
        && d(i - 4 * k, i - 3 * k) <= vnutorna
        && d(i - 3 * k, i - 2 * k) <= vnutorna
        && d(i - 2 * k, i - k) <= vnutorna
        && d(i + 3 * k, i + 2 * k) <= vnutorna
        && d(i + 2 * k, i + k) <= vnutorna
        && d(i + k, i) <= vnutorna
}

#[inline]
fn hev(r: &[u8], i: usize, k: usize, prah: i32) -> bool {
    let d = |a: usize, b: usize| (r[a] as i32 - r[b] as i32).abs();
    d(i - 2 * k, i - k) > prah || d(i + k, i) > prah
}

/// Filtruje hranu: `i` = prvý bod za hranou, `k` = krok cez hranu, `pozdlz` = krok pozdĺž hrany.
#[allow(clippy::too_many_arguments)]
fn hrana(
    r: &mut [u8],
    i: usize,
    k: usize,
    pozdlz: usize,
    n: usize,
    limit: i32,
    f: &SilaFiltra,
    makro: bool,
    jednoduchy: bool,
) {
    for j in 0..n {
        let i = i + j * pozdlz;
        if jednoduchy {
            if hrana_ok(r, i, k, limit) {
                spolocna_uprava(r, i, k, true);
            }
            continue;
        }
        if !normalny_ok(r, i, k, f.vnutorna, limit) {
            continue;
        }
        let vysoka = hev(r, i, k, f.hev);
        if makro {
            if vysoka {
                spolocna_uprava(r, i, k, true);
            } else {
                let (p2, p1, p0) = (u2s(r[i - 3 * k]), u2s(r[i - 2 * k]), u2s(r[i - k]));
                let (q0, q1, q2) = (u2s(r[i]), u2s(r[i + k]), u2s(r[i + 2 * k]));
                let w = c8(c8(p1 - q1) + 3 * (q0 - p0));
                let a = c8((27 * w + 63) >> 7);
                r[i] = s2u(q0 - a);
                r[i - k] = s2u(p0 + a);
                let a = c8((18 * w + 63) >> 7);
                r[i + k] = s2u(q1 - a);
                r[i - 2 * k] = s2u(p1 + a);
                let a = c8((9 * w + 63) >> 7);
                r[i + 2 * k] = s2u(q2 - a);
                r[i - 3 * k] = s2u(p2 + a);
            }
        } else {
            let (p1, q1) = (u2s(r[i - 2 * k]), u2s(r[i + k]));
            let a = (spolocna_uprava(r, i, k, vysoka) + 1) >> 1;
            if !vysoka {
                r[i + k] = s2u(q1 - a);
                r[i - 2 * k] = s2u(p1 + a);
            }
        }
    }
}

/// Slučkový filter celej snímky v poradí makroblokov (15.1): ľavá hrana, vnútorné zvislé, horná hrana,
/// vnútorné vodorovné.
fn filtruj_snimku(
    s: &mut Snimka,
    mbw: usize,
    mbh: usize,
    info: &[InfoMb],
    sily: &[[SilaFiltra; 2]; 4],
    jednoduchy: bool,
) {
    let (yk, uk) = (s.y_krok, s.uv_krok);
    for mby in 0..mbh {
        for mbx in 0..mbw {
            let m = info[mby * mbw + mbx];
            let f = sily[m.segment as usize][m.b_pred as usize];
            if f.uroven == 0 {
                continue;
            }
            let mb_limit = (f.uroven + 2) * 2 + f.vnutorna;
            let limit = f.uroven * 2 + f.vnutorna;
            let (x, y, cx, cy) = (mbx * 16, mby * 16, mbx * 8, mby * 8);
            if mbx > 0 {
                hrana(&mut s.y, y * yk + x, 1, yk, 16, mb_limit, &f, true, jednoduchy);
                if !jednoduchy {
                    hrana(&mut s.u, cy * uk + cx, 1, uk, 8, mb_limit, &f, true, false);
                    hrana(&mut s.v, cy * uk + cx, 1, uk, 8, mb_limit, &f, true, false);
                }
            }
            if m.vnutri {
                for d in [4, 8, 12] {
                    hrana(&mut s.y, y * yk + x + d, 1, yk, 16, limit, &f, false, jednoduchy);
                }
                if !jednoduchy {
                    hrana(&mut s.u, cy * uk + cx + 4, 1, uk, 8, limit, &f, false, false);
                    hrana(&mut s.v, cy * uk + cx + 4, 1, uk, 8, limit, &f, false, false);
                }
            }
            if mby > 0 {
                hrana(&mut s.y, y * yk + x, yk, 1, 16, mb_limit, &f, true, jednoduchy);
                if !jednoduchy {
                    hrana(&mut s.u, cy * uk + cx, uk, 1, 8, mb_limit, &f, true, false);
                    hrana(&mut s.v, cy * uk + cx, uk, 1, 8, mb_limit, &f, true, false);
                }
            }
            if m.vnutri {
                for d in [4, 8, 12] {
                    hrana(&mut s.y, (y + d) * yk + x, yk, 1, 16, limit, &f, false, jednoduchy);
                }
                if !jednoduchy {
                    hrana(&mut s.u, (cy + 4) * uk + cx, uk, 1, 8, limit, &f, false, false);
                    hrana(&mut s.v, (cy + 4) * uk + cx, uk, 1, 8, limit, &f, false, false);
                }
            }
        }
    }
}

// ----------------------------------------------------------------------------------- YUV → RGB

/// Farebná zložka v bode (x, y) jasu: bilineárna interpolácia 9 : 3 : 3 : 1 zo štyroch najbližších vzoriek
/// (vzorky farby ležia v strede štvorice bodov jasu), na okrajoch sa opakuje krajná vzorka.
#[inline]
fn chroma(c: &[u8], krok: usize, cw: usize, ch: usize, x: usize, y: usize) -> i32 {
    let (nx, ny) = (x >> 1, y >> 1);
    let hx = if x & 1 == 0 { nx.saturating_sub(1) } else { (nx + 1).min(cw - 1) };
    let hy = if y & 1 == 0 { ny.saturating_sub(1) } else { (ny + 1).min(ch - 1) };
    let v = |xx: usize, yy: usize| c[yy * krok + xx] as i32;
    (9 * v(nx, ny) + 3 * v(hx, ny) + 3 * v(nx, hy) + v(hx, hy) + 8) >> 4
}

/// Snímka do 8-bitového RGB (prevod podľa ITU-R BT.601, obmedzený rozsah – ako ho používa VP8).
pub fn na_rgb(s: &Snimka) -> Vec<u8> {
    let (w, h) = (s.sirka, s.vyska);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut von = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let yy = s.y[y * s.y_krok + x] as i32 - 16;
            let u = chroma(&s.u, s.uv_krok, cw, ch, x, y) - 128;
            let v = chroma(&s.v, s.uv_krok, cw, ch, x, y) - 128;
            // koeficienty × 2^14: 1,164 jas, 1,596 V→R, 0,391 U→G, 0,813 V→G, 2,018 U→B
            let l = 19077 * yy + 8192;
            let r = (l + 26149 * v) >> 14;
            let g = (l - 6419 * u - 13320 * v) >> 14;
            let b = (l + 33050 * u) >> 14;
            von.extend_from_slice(&[r.clamp(0, 255) as u8, g.clamp(0, 255) as u8, b.clamp(0, 255) as u8]);
        }
    }
    von
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn walsh_hadamard_jednosmerna() {
        let mut x = [0i32; 16];
        x[0] = 80;
        assert_eq!(iwht(&x), [10; 16]);
    }

    #[test]
    fn idct_len_jednosmerna_ako_cela() {
        let mut k = [0i32; 16];
        k[0] = 100;
        let mut a = vec![50u8; 16];
        idct_pripocitaj(&k, &mut a, 4, 0);
        assert!(a.iter().all(|&v| v == 50 + 13));
    }

    /// Booleovský kodér (RFC 6386, 7.3) – len pre skúšku tam a späť.
    struct Koder {
        von: Vec<u8>,
        rozsah: u32,
        spodok: u32,
        bitov: i32,
    }

    impl Koder {
        fn novy() -> Koder {
            Koder { von: Vec::new(), rozsah: 255, spodok: 0, bitov: 24 }
        }

        fn bit(&mut self, p: u8, b: bool) {
            let delenie = 1 + (((self.rozsah - 1) * p as u32) >> 8);
            if b {
                self.spodok = self.spodok.wrapping_add(delenie);
                self.rozsah -= delenie;
            } else {
                self.rozsah = delenie;
            }
            while self.rozsah < 128 {
                self.rozsah <<= 1;
                if self.spodok & (1 << 31) != 0 {
                    // prenos do už zapísaných bajtov
                    let mut i = self.von.len();
                    while i > 0 && self.von[i - 1] == 255 {
                        self.von[i - 1] = 0;
                        i -= 1;
                    }
                    self.von[i - 1] += 1;
                }
                self.spodok <<= 1;
                self.bitov -= 1;
                if self.bitov == 0 {
                    self.von.push((self.spodok >> 24) as u8);
                    self.spodok &= (1 << 24) - 1;
                    self.bitov = 8;
                }
            }
        }

        fn koniec(mut self) -> Vec<u8> {
            for _ in 0..32 {
                self.bit(128, false);
            }
            self.von
        }
    }

    #[test]
    fn booleovsky_dekodor_tam_a_spat() {
        let mut stav = 12345u32;
        let mut nahodne = || {
            stav = stav.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            stav >> 8
        };
        let bity: Vec<(u8, bool)> =
            (0..5000).map(|_| ((nahodne() % 255 + 1) as u8, nahodne() % 3 == 0)).collect();
        let mut k = Koder::novy();
        for &(p, b) in &bity {
            k.bit(p, b);
        }
        let d = k.koniec();
        let mut b = Bool::novy(&d);
        for (i, &(p, ocakavany)) in bity.iter().enumerate() {
            assert_eq!(b.bit(p), ocakavany, "bit {i}");
        }
    }
}
