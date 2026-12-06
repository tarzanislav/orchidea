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

/// Booleovský dekodér (RFC 6386, časť 7), rozsah 128–255. Za koncom údajov číta nuly.
///
/// Namiesto okna 2 bajtov z normy drží `hodnota` až 8 načítaných bajtov a porovnáva sa s deliacim bodom
/// posunutým o `bitov` (počet bitov pod porovnávanými 8). Porovnanie s číslom, ktoré má dolných `bitov` bitov
/// nulových, dá rovnaký výsledok ako porovnanie len horných bitov – dekódované bity sú presne rovnaké ako
/// s oknom 2 bajtov, ale bajty sa dopĺňajú zriedka (raz za 6 a viac bajtov).
struct Bool<'a> {
    data: &'a [u8],
    poz: usize,
    hodnota: u64,
    rozsah: u32,
    bitov: i32,
}

impl<'a> Bool<'a> {
    fn novy(data: &'a [u8]) -> Bool<'a> {
        let mut b = Bool { data, poz: 0, hodnota: 0, rozsah: 255, bitov: -8 };
        b.dopln();
        b
    }

    /// Doplní bajty, kým je pod porovnávanými bitmi aspoň 49 bitov (spolu najviac 64).
    #[inline(never)]
    fn dopln(&mut self) {
        while self.bitov <= 48 {
            let bajt = self.data.get(self.poz).copied().unwrap_or(0) as u64;
            self.poz += 1;
            self.hodnota = self.hodnota << 8 | bajt;
            self.bitov += 8;
        }
    }

    #[inline]
    fn bit(&mut self, p: u8) -> bool {
        if self.bitov < 0 {
            self.dopln();
        }
        let delenie = 1 + (((self.rozsah - 1) * p as u32) >> 8);
        let velke = (delenie as u64) << self.bitov;
        let vysledok = if self.hodnota >= velke {
            self.rozsah -= delenie;
            self.hodnota -= velke;
            true
        } else {
            self.rozsah = delenie;
            false
        };
        // normalizácia: rozsah späť na 128–255 (deliaci bod sa posunie o rovnaký počet bitov)
        let posun = self.rozsah.leading_zeros() - 24;
        self.rozsah <<= posun;
        self.bitov -= posun as i32;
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
            let mut stav = [Zvysok::Ziadny; 25];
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
                    &mut stav,
                )
            };
            rekonstruuj(&mut s, mbx, mby, mbw, ymod, &bmody, uvmod, &koef, &stav);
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

/// Čo treba pripočítať k predikcii bloku 4 × 4 (zisťuje sa už pri čítaní koeficientov).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Zvysok {
    /// všetky koeficienty nulové
    Ziadny,
    /// len jednosmerná zložka – rovnaká hodnota v celom bloku
    Jednosmerny,
    /// celá inverzná DCT
    Cely,
}

/// Druh zvyšku podľa polohy konca bloku: za jednosmernou zložkou už nič nie je.
#[inline]
fn zvysok(koniec: usize, dc: i32) -> Zvysok {
    if koniec > 1 {
        Zvysok::Cely
    } else if dc != 0 {
        Zvysok::Jednosmerny
    } else {
        Zvysok::Ziadny
    }
}

/// Koeficienty makrobloku: 16 blokov Y, 4 U, 4 V, prípadne Y2 (index 24). Vráti, či bol niektorý nenulový;
/// do `stav` zapíše druh zvyšku každého bloku 0–23.
#[allow(clippy::too_many_arguments)]
fn koeficienty(
    b: &mut Bool,
    prav: &tab::Pravdepodobnosti,
    q: &Kvant,
    i16: bool,
    nad: &mut Nenulove,
    vlavo: &mut Nenulove,
    koef: &mut [i32; 400],
    stav: &mut [Zvysok; 25],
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
            stav[i] = zvysok(n, koef[i * 16]);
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
                stav[i] = zvysok(n, koef[i * 16]);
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

/// Inverzná DCT bloku 4 × 4 pripočítaná k predikcii (14.4); `ciel` začína ľavým horným bodom bloku.
fn idct_pripocitaj(k: &[i32; 16], ciel: &mut [u8], krok: usize) {
    // Pri |koeficientoch| < 2^13 sú všetky medzivýsledky (aj súčiny s 35468) menšie ako 2^31 – stačí 32 bitov
    // a výpočet ide po 4 pruhoch vektorovo; inak (poškodené alebo extrémne údaje) 64-bitové súčiny ako v norme.
    let mala = k.iter().fold(0u32, |m, &v| m | (v + 8192) as u32) < 16384;
    let t = if mala { idct_32(k) } else { idct_64(k) };
    for (riadok, t) in ciel.chunks_mut(krok).zip(&t) {
        for (p, &v) in riadok[..4].iter_mut().zip(t) {
            *p = (*p as i32 + v).clamp(0, 255) as u8;
        }
    }
}

/// Štyri pruhy: operácia po pruhoch (prekladač ju vykoná jednou vektorovou inštrukciou).
#[inline(always)]
fn po4(a: [i32; 4], b: [i32; 4], f: impl Fn(i32, i32) -> i32) -> [i32; 4] {
    let mut r = [0i32; 4];
    for ((r, a), b) in r.iter_mut().zip(a).zip(b) {
        *r = f(a, b);
    }
    r
}

/// Transpozícia 4 × 4.
#[inline(always)]
fn transponuj4(m: [[i32; 4]; 4]) -> [[i32; 4]; 4] {
    std::array::from_fn(|c| [m[0][c], m[1][c], m[2][c], m[3][c]])
}

/// Jeden prechod inverznej DCT po 4 pruhoch: vstup 4 vektory (x0 … x3), výstup 4 vektory.
#[inline(always)]
fn idct_prechod(x: [[i32; 4]; 4]) -> [[i32; 4]; 4] {
    let c1 = |x: i32| x + ((x * 20091) >> 16);
    let s1 = |x: i32| (x * 35468) >> 16;
    let a = po4(x[0], x[2], |p, q| p + q);
    let b = po4(x[0], x[2], |p, q| p - q);
    let c = po4(x[1], x[3], |p, q| s1(p) - c1(q));
    let d = po4(x[1], x[3], |p, q| c1(p) + s1(q));
    [po4(a, d, |p, q| p + q), po4(b, c, |p, q| p + q), po4(b, c, |p, q| p - q), po4(a, d, |p, q| p - q)]
}

/// Inverzná DCT v 32 bitoch: najprv stĺpce (pruh = stĺpec), potom riadky (pruh = riadok) – rovnaké vzorce
/// ako `idct_64`.
#[inline]
fn idct_32(k: &[i32; 16]) -> [[i32; 4]; 4] {
    let r = |i: usize| -> [i32; 4] { [k[4 * i], k[4 * i + 1], k[4 * i + 2], k[4 * i + 3]] };
    // prvý prechod: riadky výsledku m (pruh = stĺpec), druhý na transponovanom m (pruh = riadok)
    let m = idct_prechod([r(0), r(1), r(2), r(3)]);
    let v = idct_prechod(transponuj4(m)).map(|v| v.map(|x| (x + 4) >> 3));
    transponuj4(v)
}

/// Inverzná DCT so 64-bitovými súčinmi (pre ľubovoľné 16-bitové koeficienty).
fn idct_64(k: &[i32; 16]) -> [[i32; 4]; 4] {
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
    std::array::from_fn(|r| {
        let m = &m[4 * r..4 * r + 4];
        let a = m[0] + m[2];
        let b = m[0] - m[2];
        let c = s1(m[1]) - c1(m[3]);
        let d = c1(m[1]) + s1(m[3]);
        [(a + d + 4) >> 3, (b + c + 4) >> 3, (b - c + 4) >> 3, (a - d + 4) >> 3]
    })
}

/// Zvyšok bloku 4 × 4 pripočítaný k predikcii. Blok len s jednosmernou zložkou dá v celej transformácii všade
/// (dc + 4) >> 3 – rovnaký výsledok bez výpočtu.
#[inline]
fn pripocitaj_zvysok(z: Zvysok, k: &[i32], ciel: &mut [u8], krok: usize) {
    match z {
        Zvysok::Ziadny => {}
        Zvysok::Jednosmerny => {
            let v = (k[0] + 4) >> 3;
            for riadok in ciel.chunks_mut(krok).take(4) {
                for p in &mut riadok[..4] {
                    *p = (*p as i32 + v).clamp(0, 255) as u8;
                }
            }
        }
        Zvysok::Cely => idct_pripocitaj(k.try_into().expect("16 koeficientov"), ciel, krok),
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
    let nad = &nad[..n];
    let riadky = rovina[y * krok + x..].chunks_mut(krok).take(n).map(|r| &mut r[..n]);
    match rezim {
        tab::V => riadky.for_each(|r| r.copy_from_slice(nad)),
        tab::H => riadky.zip(vlavo).for_each(|(r, l)| r.fill(l)),
        tab::TM => {
            for (r, &l) in riadky.zip(&vlavo) {
                for (p, &a) in r.iter_mut().zip(nad) {
                    *p = (l as i32 + a as i32 - roh).clamp(0, 255) as u8;
                }
            }
        }
        _ => riadky.for_each(|r| r.fill(dc)),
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
    stav: &[Zvysok; 25],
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
            let ciel = &mut s.y[y * yk + x..];
            for (riadok, pred) in ciel.chunks_mut(yk).zip(&pred) {
                riadok[..4].copy_from_slice(pred);
            }
            pripocitaj_zvysok(stav[i], &koef[i * 16..i * 16 + 16], ciel, yk);
        }
    } else {
        predikcia_bloku(&mut s.y, yk, x0, y0, 16, ymod, mby > 0, mbx > 0);
        for i in 0..16 {
            let (r, c) = (i >> 2, i & 3);
            let ciel = &mut s.y[(y0 + 4 * r) * yk + x0 + 4 * c..];
            pripocitaj_zvysok(stav[i], &koef[i * 16..i * 16 + 16], ciel, yk);
        }
    }
    let uk = s.uv_krok;
    let (cx, cy) = (mbx * 8, mby * 8);
    for (rovina, zaciatok) in [(&mut s.u, 16usize), (&mut s.v, 20)] {
        predikcia_bloku(rovina, uk, cx, cy, 8, uvmod, mby > 0, mbx > 0);
        for j in 0..4 {
            let (r, c) = (j >> 1, j & 1);
            let i = zaciatok + j;
            let ciel = &mut rovina[(cy + 4 * r) * uk + cx + 4 * c..];
            pripocitaj_zvysok(stav[i], &koef[i * 16..i * 16 + 16], ciel, uk);
        }
    }
}

// ----------------------------------------------------------------------------------- slučkový filter

/// Pás 16 bodov rovnobežný s hranou. Hrana sa filtruje naraz v 16 pruhoch kolmých na hranu (16 bodov jasu
/// makrobloku, alebo 8 bodov U a 8 bodov V) – rovnaké výpočty bez vetiev, aby ich prekladač mohol vykonať
/// vektorovými inštrukciami (NEON, SSE2). Výsledok je bod po bode rovnaký ako postupný filter z normy.
type Pas = [u8; 16];

/// 16 pruhov so znamienkom (16 bitov stačí: najväčší medzivýsledok je 27 · 127 + 63). Každá operácia je
/// jednoduchá slučka cez pruhy, ktorú prekladač zmení na vektorové inštrukcie; podmienky sú masky 0 / −1.
#[derive(Clone, Copy)]
struct Pruhy([i16; 16]);

impl Pruhy {
    #[inline(always)]
    fn zo_pasu(p: &Pas) -> Pruhy {
        let mut r = [0i16; 16];
        for (r, &b) in r.iter_mut().zip(p) {
            *r = b as i16;
        }
        Pruhy(r)
    }

    #[inline(always)]
    fn vsade(v: i16) -> Pruhy {
        Pruhy([v; 16])
    }

    #[inline(always)]
    fn po_pruhoch(self, o: Pruhy, f: impl Fn(i16, i16) -> i16) -> Pruhy {
        let mut r = [0i16; 16];
        for ((r, &a), &b) in r.iter_mut().zip(&self.0).zip(&o.0) {
            *r = f(a, b);
        }
        Pruhy(r)
    }

    #[inline(always)]
    fn kazdy(self, f: impl Fn(i16) -> i16) -> Pruhy {
        self.po_pruhoch(self, |a, _| f(a))
    }

    #[inline(always)]
    fn plus(self, o: Pruhy) -> Pruhy {
        self.po_pruhoch(o, |a, b| a + b)
    }

    #[inline(always)]
    fn minus(self, o: Pruhy) -> Pruhy {
        self.po_pruhoch(o, |a, b| a - b)
    }

    /// |a − b|
    #[inline(always)]
    fn rozdiel(self, o: Pruhy) -> Pruhy {
        self.po_pruhoch(o, |a, b| (a - b).abs())
    }

    /// Orezanie na −128 … 127.
    #[inline(always)]
    fn c8(self) -> Pruhy {
        self.kazdy(|a| a.clamp(-128, 127))
    }

    /// Maska a ≤ b.
    #[inline(always)]
    fn najviac(self, o: Pruhy) -> Pruhy {
        self.po_pruhoch(o, |a, b| -((a <= b) as i16))
    }

    #[inline(always)]
    fn a(self, o: Pruhy) -> Pruhy {
        self.po_pruhoch(o, |a, b| a & b)
    }

    /// Podľa masky: kde je −1 `ano`, inde `nie`.
    #[inline(always)]
    fn vyber(self, ano: Pruhy, nie: Pruhy) -> Pruhy {
        let mut r = [0i16; 16];
        for (((r, &m), &a), &b) in r.iter_mut().zip(&self.0).zip(&ano.0).zip(&nie.0) {
            *r = (m & a) | (!m & b);
        }
        Pruhy(r)
    }

    /// Hodnoty so znamienkom (bod − 128) späť do pásu bodov 0 … 255.
    #[inline(always)]
    fn do_pasu(self, p: &mut Pas) {
        for (b, &v) in p.iter_mut().zip(&self.0) {
            *b = (v.clamp(-128, 127) + 128) as u8;
        }
    }
}

/// Osem pásov okolo hrany pred pásom `c`: p3, p2, p1, p0 | q0, q1, q2, q3.
#[inline(always)]
fn okolie_hrany(o: &mut [Pas], c: usize) -> &mut [Pas; 8] {
    (&mut o[c - 4..c + 4]).try_into().expect("8 pásov")
}

/// Úprava p0 a q0 (15.2) z hodnoty `w` (už orezanej): q0 − (w + 4) >> 3, p0 + (w + 3) >> 3. Vráti aj prvý
/// posun (pre úpravu p1 a q1 vnútorného filtra).
#[inline(always)]
fn uprava_p0_q0(w: Pruhy, s0: Pruhy, r0: Pruhy) -> (Pruhy, Pruhy, Pruhy) {
    let f1 = w.plus(Pruhy::vsade(4)).c8().kazdy(|a| a >> 3);
    let f2 = w.plus(Pruhy::vsade(3)).c8().kazdy(|a| a >> 3);
    (s0.plus(f2), r0.minus(f1), f1)
}

/// Normálny filter jednej hrany (15.3): `MAKRO` = hrana makrobloku (mení p2 … q2), inak hrana vnútri
/// makrobloku (mení p1 … q1). Bod sa mení, len ak rozdiely spĺňajú limity; pri vysokom rozdiele na hrane
/// (HEV) sa upraví len p0 a q0.
#[inline(always)]
fn hrana_normalna<const MAKRO: bool>(t: &mut [Pas; 8], limit: i16, vnutorna: i16, prah: i16) {
    let [p3, p2, p1, p0, q0, q1, q2, q3] = t;
    let (a3, a2, a1, a0) = (Pruhy::zo_pasu(p3), Pruhy::zo_pasu(p2), Pruhy::zo_pasu(p1), Pruhy::zo_pasu(p0));
    let (b0, b1, b2, b3) = (Pruhy::zo_pasu(q0), Pruhy::zo_pasu(q1), Pruhy::zo_pasu(q2), Pruhy::zo_pasu(q3));
    let i = Pruhy::vsade(vnutorna);
    let hrana = a0.rozdiel(b0).kazdy(|d| d * 2).plus(a1.rozdiel(b1).kazdy(|d| d >> 1));
    let (d_p, d_q) = (a1.rozdiel(a0), b1.rozdiel(b0));
    let ok = hrana
        .najviac(Pruhy::vsade(limit))
        .a(a3.rozdiel(a2).najviac(i))
        .a(a2.rozdiel(a1).najviac(i))
        .a(d_p.najviac(i))
        .a(b3.rozdiel(b2).najviac(i))
        .a(b2.rozdiel(b1).najviac(i))
        .a(d_q.najviac(i));
    // HEV: |p1 − p0| > prah alebo |q1 − q0| > prah
    let prah = Pruhy::vsade(prah);
    let hev = d_p.najviac(prah).a(d_q.najviac(prah)).kazdy(|m| !m);
    // hodnoty so znamienkom (−128 … 127)
    let posun = Pruhy::vsade(128);
    let (s2, s1, s0) = (a2.minus(posun), a1.minus(posun), a0.minus(posun));
    let (r0, r1, r2) = (b0.minus(posun), b1.minus(posun), b2.minus(posun));
    let vonkajsie = s1.minus(r1).c8();
    let tri = r0.minus(s0).kazdy(|d| 3 * d);
    if MAKRO {
        let w = vonkajsie.plus(tri).c8();
        let (hp0, hq0, _) = uprava_p0_q0(w, s0, r0);
        let vaha = |k: i16| w.kazdy(|w| (k * w + 63) >> 7).c8();
        let (w27, w18, w9) = (vaha(27), vaha(18), vaha(9));
        let m0 = hev.vyber(hp0, s0.plus(w27));
        let n0 = hev.vyber(hq0, r0.minus(w27));
        let m1 = hev.vyber(s1, s1.plus(w18));
        let n1 = hev.vyber(r1, r1.minus(w18));
        let m2 = hev.vyber(s2, s2.plus(w9));
        let n2 = hev.vyber(r2, r2.minus(w9));
        // pri nesplnených limitoch ostane pôvodná hodnota
        ok.vyber(m2, s2).do_pasu(p2);
        ok.vyber(m1, s1).do_pasu(p1);
        ok.vyber(m0, s0).do_pasu(p0);
        ok.vyber(n0, r0).do_pasu(q0);
        ok.vyber(n1, r1).do_pasu(q1);
        ok.vyber(n2, r2).do_pasu(q2);
    } else {
        let w = hev.a(vonkajsie).plus(tri).c8();
        let (m0, n0, f1) = uprava_p0_q0(w, s0, r0);
        let a = f1.kazdy(|f| (f + 1) >> 1);
        let m1 = hev.vyber(s1, s1.plus(a));
        let n1 = hev.vyber(r1, r1.minus(a));
        ok.vyber(m1, s1).do_pasu(p1);
        ok.vyber(m0, s0).do_pasu(p0);
        ok.vyber(n0, r0).do_pasu(q0);
        ok.vyber(n1, r1).do_pasu(q1);
    }
}

/// Jednoduchý filter jednej hrany (15.2): mení len p0 a q0.
#[inline(always)]
fn hrana_jednoducha(t: &mut [Pas; 8], limit: i16) {
    let [_, _, p1, p0, q0, q1, _, _] = t;
    let (a1, a0, b0, b1) = (Pruhy::zo_pasu(p1), Pruhy::zo_pasu(p0), Pruhy::zo_pasu(q0), Pruhy::zo_pasu(q1));
    let hrana = a0.rozdiel(b0).kazdy(|d| d * 2).plus(a1.rozdiel(b1).kazdy(|d| d >> 1));
    let ok = hrana.najviac(Pruhy::vsade(limit));
    let posun = Pruhy::vsade(128);
    let (s1, s0, r0, r1) = (a1.minus(posun), a0.minus(posun), b0.minus(posun), b1.minus(posun));
    let w = s1.minus(r1).c8().plus(r0.minus(s0).kazdy(|d| 3 * d)).c8();
    let (m0, n0, _) = uprava_p0_q0(w, s0, r0);
    ok.vyber(m0, s0).do_pasu(p0);
    ok.vyber(n0, r0).do_pasu(q0);
}

/// Hrany v okne pásov: hrana makrobloku pred pásom 4 (ak `okraj`), potom vnútorné hrany pred pásmi `vnutorne`
/// – v poradí normy.
#[inline(always)]
fn filtruj_okno(o: &mut [Pas], okraj: bool, vnutorne: &[usize], f: &SilaFiltra, jednoduchy: bool) {
    let mb_limit = ((f.uroven + 2) * 2 + f.vnutorna) as i16;
    let limit = (f.uroven * 2 + f.vnutorna) as i16;
    let (vnutorna, prah) = (f.vnutorna as i16, f.hev as i16);
    if okraj {
        let t = okolie_hrany(o, 4);
        if jednoduchy {
            hrana_jednoducha(t, mb_limit)
        } else {
            hrana_normalna::<true>(t, mb_limit, vnutorna, prah)
        }
    }
    for &c in vnutorne {
        let t = okolie_hrany(o, c);
        if jednoduchy {
            hrana_jednoducha(t, limit)
        } else {
            hrana_normalna::<false>(t, limit, vnutorna, prah)
        }
    }
}

/// Slučkový filter celej snímky v poradí makroblokov (15.1): ľavá hrana, vnútorné zvislé, horná hrana,
/// vnútorné vodorovné. Každý makroblok sa skopíruje do okna pásov (pre zvislé hrany transponovane) so 4 bodmi
/// susedného makrobloku pred hranou, filtruje sa v okne a zapíše späť.
fn filtruj_snimku(
    s: &mut Snimka,
    mbw: usize,
    mbh: usize,
    info: &[InfoMb],
    sily: &[[SilaFiltra; 2]; 4],
    jednoduchy: bool,
) {
    let (yk, uk) = (s.y_krok, s.uv_krok);
    const Y_VNUTRI: [usize; 3] = [8, 12, 16];
    const UV_VNUTRI: [usize; 1] = [8];
    for mby in 0..mbh {
        for mbx in 0..mbw {
            let m = info[mby * mbw + mbx];
            let f = sily[m.segment as usize][m.b_pred as usize];
            if f.uroven == 0 {
                continue;
            }
            let (x, y, cx, cy) = (mbx * 16, mby * 16, mbx * 8, mby * 8);
            let y_vnutri: &[usize] = if m.vnutri { &Y_VNUTRI } else { &[] };
            let uv_vnutri: &[usize] = if m.vnutri { &UV_VNUTRI } else { &[] };
            // pásy 0–3 patria susedovi (pri okraji snímky chýbajú – prvý platný pás je `od`)
            // zvislé hrany jasu: pás = stĺpec x − 4 + j, pruh = riadok
            let mut o = [[0u8; 16]; 20];
            let od = if mbx > 0 { 0 } else { 4 };
            for r in 0..16 {
                let z = (y + r) * yk + x;
                for (pas, &b) in o[od..].iter_mut().zip(&s.y[z + od - 4..z + 16]) {
                    pas[r] = b;
                }
            }
            filtruj_okno(&mut o, mbx > 0, y_vnutri, &f, jednoduchy);
            for r in 0..16 {
                let z = (y + r) * yk + x;
                for (b, pas) in s.y[z + od - 4..z + 16].iter_mut().zip(&o[od..]) {
                    *b = pas[r];
                }
            }
            // vodorovné hrany jasu: pás = riadok y − 4 + j
            let od = if mby > 0 { 0 } else { 4 };
            for (j, pas) in o.iter_mut().enumerate().skip(od) {
                let z = (y + j - 4) * yk + x;
                pas.copy_from_slice(&s.y[z..z + 16]);
            }
            filtruj_okno(&mut o, mby > 0, y_vnutri, &f, jednoduchy);
            for (j, pas) in o.iter().enumerate().skip(od) {
                let z = (y + j - 4) * yk + x;
                s.y[z..z + 16].copy_from_slice(pas);
            }
            if jednoduchy {
                continue;
            }
            // farebné zložky: pruhy 0–7 = U, 8–15 = V
            let mut o = [[0u8; 16]; 12];
            let od = if mbx > 0 { 0 } else { 4 };
            for r in 0..8 {
                let z = (cy + r) * uk + cx;
                for ((pas, &bu), &bv) in
                    o[od..].iter_mut().zip(&s.u[z + od - 4..z + 8]).zip(&s.v[z + od - 4..z + 8])
                {
                    pas[r] = bu;
                    pas[8 + r] = bv;
                }
            }
            filtruj_okno(&mut o, mbx > 0, uv_vnutri, &f, false);
            for r in 0..8 {
                let z = (cy + r) * uk + cx;
                for ((bu, bv), pas) in
                    s.u[z + od - 4..z + 8].iter_mut().zip(s.v[z + od - 4..z + 8].iter_mut()).zip(&o[od..])
                {
                    *bu = pas[r];
                    *bv = pas[8 + r];
                }
            }
            let od = if mby > 0 { 0 } else { 4 };
            for (j, pas) in o.iter_mut().enumerate().skip(od) {
                let z = (cy + j - 4) * uk + cx;
                pas[..8].copy_from_slice(&s.u[z..z + 8]);
                pas[8..].copy_from_slice(&s.v[z..z + 8]);
            }
            filtruj_okno(&mut o, mby > 0, uv_vnutri, &f, false);
            for (j, pas) in o.iter().enumerate().skip(od) {
                let z = (cy + j - 4) * uk + cx;
                s.u[z..z + 8].copy_from_slice(&pas[..8]);
                s.v[z..z + 8].copy_from_slice(&pas[8..]);
            }
        }
    }
}

// ----------------------------------------------------------------------------------- YUV → RGB

/// Bod YUV do RGB (ITU-R BT.601, obmedzený rozsah – ako ho používa VP8); koeficienty × 2^14: 1,164 jas,
/// 1,596 V→R, 0,391 U→G, 0,813 V→G, 2,018 U→B.
#[inline(always)]
fn yuv_rgb(y: i32, u: i32, v: i32) -> [u8; 3] {
    let (u, v) = (u - 128, v - 128);
    let l = 19077 * (y - 16) + 8192;
    let r = (l + 26149 * v) >> 14;
    let g = (l - 6419 * u - 13320 * v) >> 14;
    let b = (l + 33050 * u) >> 14;
    [r.clamp(0, 255) as u8, g.clamp(0, 255) as u8, b.clamp(0, 255) as u8]
}

/// Farebná zložka pre riadok jasu `y` do `von` (šírka jasu): bilineárna interpolácia 9 : 3 : 3 : 1 zo štyroch
/// najbližších vzoriek (vzorky farby ležia v strede štvorice bodov jasu), na okrajoch sa opakuje krajná vzorka.
/// Najprv zvisle 3 : 1 do `zvisle` (s opakovaným krajom na oboch koncoch), potom vodorovne 3 : 1 pre body 2i a
/// 2i + 1 – rovnaké celé čísla ako výpočet bod po bode.
fn chroma_riadok(c: &[u8], krok: usize, ch: usize, y: usize, zvisle: &mut [i16], von: &mut [u8]) {
    let cw = zvisle.len() - 2;
    let ny = y >> 1;
    let hy = if y & 1 == 0 { ny.saturating_sub(1) } else { (ny + 1).min(ch - 1) };
    let (a, b) = (&c[ny * krok..ny * krok + cw], &c[hy * krok..hy * krok + cw]);
    for ((z, &a), &b) in zvisle[1..=cw].iter_mut().zip(a).zip(b) {
        *z = 3 * a as i16 + b as i16;
    }
    zvisle[0] = zvisle[1];
    zvisle[cw + 1] = zvisle[cw];
    let mut pary = von.chunks_exact_mut(2);
    for (((par, &z0), &z1), &z2) in (&mut pary).zip(&zvisle[..]).zip(&zvisle[1..]).zip(&zvisle[2..]) {
        par[0] = ((3 * z1 + z0 + 8) >> 4) as u8;
        par[1] = ((3 * z1 + z2 + 8) >> 4) as u8;
    }
    if let [posledny] = pary.into_remainder() {
        // nepárna šírka: posledný bod 2(cw − 1)
        *posledny = ((3 * zvisle[cw] + zvisle[cw - 1] + 8) >> 4) as u8;
    }
}

/// Snímka do RGB s `K` bajtmi na bod (3 = RGB, 4 = RGBA – štvrtý bajt ostane na zapísanie priehľadnosti).
fn do_rgb<const K: usize>(s: &Snimka, von: &mut [u8]) {
    let (w, h) = (s.sirka, s.vyska);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut zvisle = vec![0i16; cw + 2];
    let (mut ur, mut vr) = (vec![0u8; w], vec![0u8; w]);
    for (y, riadok) in von.chunks_exact_mut(w * K).take(h).enumerate() {
        chroma_riadok(&s.u, s.uv_krok, ch, y, &mut zvisle, &mut ur);
        chroma_riadok(&s.v, s.uv_krok, ch, y, &mut zvisle, &mut vr);
        let jas = &s.y[y * s.y_krok..y * s.y_krok + w];
        for (((p, &l), &u), &v) in riadok.chunks_exact_mut(K).zip(jas).zip(&ur).zip(&vr) {
            let [r, g, b] = yuv_rgb(l as i32, u as i32, v as i32);
            p[0] = r;
            p[1] = g;
            p[2] = b;
        }
    }
}

/// Snímka do 8-bitového RGB.
pub fn na_rgb(s: &Snimka) -> Vec<u8> {
    let mut von = vec![0u8; s.sirka * s.vyska * 3];
    do_rgb::<3>(s, &mut von);
    von
}

/// Snímka do 8-bitového RGBA s priehľadnosťou `alfa` (bod po bode, `šírka × výška`).
pub fn na_rgba(s: &Snimka, alfa: &[u8]) -> Vec<u8> {
    let mut von = vec![0u8; s.sirka * s.vyska * 4];
    do_rgb::<4>(s, &mut von);
    for (p, &a) in von.chunks_exact_mut(4).zip(alfa) {
        p[3] = a;
    }
    von
}

/// Priemer plochy `m × m` bodov (zaokrúhlený; `m` je mocnina 2) – zmenšenie roviny alebo prekladaných vzoriek
/// s `kanalov` zložkami v pomere 1 : `m`. Rozmer výsledku je zaokrúhlený nahor; neúplné bloky na okraji sa priemerujú
/// len z bodov vnútri obrazu. `krok` = bajtov na riadok vstupu.
pub(crate) fn priemer_plochy(
    vstup: &[u8],
    krok: usize,
    w: usize,
    h: usize,
    kanalov: usize,
    m: usize,
) -> Vec<u8> {
    let (zw, zh) = (w.div_ceil(m), h.div_ceil(m));
    let mut von = vec![0u8; zw * zh * kanalov];
    let mut sucty = vec![0u32; w * kanalov];
    let (plny, posun) = ((m * m) as u32, (m * m).trailing_zeros());
    for (zy, riadok_von) in von.chunks_exact_mut(zw * kanalov).enumerate() {
        let (y0, y1) = (zy * m, ((zy + 1) * m).min(h));
        sucty.fill(0);
        for y in y0..y1 {
            for (s, &b) in sucty.iter_mut().zip(&vstup[y * krok..y * krok + w * kanalov]) {
                *s += b as u32;
            }
        }
        for (zx, bod) in riadok_von.chunks_exact_mut(kanalov).enumerate() {
            let (x0, x1) = (zx * m, ((zx + 1) * m).min(w));
            let n = ((x1 - x0) * (y1 - y0)) as u32;
            for (c, b) in bod.iter_mut().enumerate() {
                let s: u32 = (x0..x1).map(|x| sucty[x * kanalov + c]).sum();
                // celý blok má m² bodov (mocnina 2) – posun namiesto delenia
                *b = if n == plny { (s + n / 2) >> posun } else { (s + n / 2) / n } as u8;
            }
        }
    }
    von
}

/// Snímka zmenšená v pomere 1 : `mierka` (2, 4 alebo 8) priamo z rovín: jas sa priemeruje po blokoch
/// `mierka × mierka`, farebné zložky po blokoch `mierka / 2` (vzorky 4 : 2 : 0 pokrývajú rovnakú plochu), potom
/// prevod do RGB. Výsledok: šírka, výška (zaokrúhlené nahor) a body RGB.
pub fn na_rgb_zmensene(s: &Snimka, mierka: usize) -> Vysledok<(usize, usize, Vec<u8>)> {
    if !matches!(mierka, 2 | 4 | 8) {
        return Err(Chyba::MimoRozsahu(format!("mierka WebP {mierka} (2, 4, 8)")));
    }
    let (w, h) = (s.sirka, s.vyska);
    let (zw, zh) = (w.div_ceil(mierka), h.div_ceil(mierka));
    let y = priemer_plochy(&s.y, s.y_krok, w, h, 1, mierka);
    let (cw, ch, mc) = (w.div_ceil(2), h.div_ceil(2), mierka / 2);
    let u = priemer_plochy(&s.u, s.uv_krok, cw, ch, 1, mc);
    let v = priemer_plochy(&s.v, s.uv_krok, cw, ch, 1, mc);
    let mut von = vec![0u8; zw * zh * 3];
    for (((p, &l), &u), &v) in von.chunks_exact_mut(3).zip(&y).zip(&u).zip(&v) {
        p.copy_from_slice(&yuv_rgb(l as i32, u as i32, v as i32));
    }
    Ok((zw, zh, von))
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
        idct_pripocitaj(&k, &mut a, 4);
        assert!(a.iter().all(|&v| v == 50 + 13));
        let mut b = vec![50u8; 16];
        pripocitaj_zvysok(zvysok(1, k[0]), &k, &mut b, 4);
        assert_eq!(a, b);
    }

    /// Jednoduchý generátor pseudonáhodných čísel pre skúšky.
    fn nahodne(stav: &mut u32) -> u32 {
        *stav = stav.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        *stav >> 8
    }

    /// Filter jednej hrany bod po bode priamo podľa vzorcov normy (15.2, 15.3) – referencia pre filter po
    /// 16 pruhoch. `r` = 8 bodov p3 … q3 cez hranu.
    fn hrana_bod_po_bode(
        r: &mut [i32; 8],
        limit: i32,
        vnutorna: i32,
        prah: i32,
        makro: bool,
        jednoduchy: bool,
    ) {
        let c = |v: i32| v.clamp(-128, 127);
        let d = |a: i32, b: i32| (a - b).abs();
        let [p3, p2, p1, p0, q0, q1, q2, q3] = *r;
        if d(p0, q0) * 2 + (d(p1, q1) >> 1) > limit {
            return;
        }
        let (s2, s1, s0, t0, t1, t2) = (p2 - 128, p1 - 128, p0 - 128, q0 - 128, q1 - 128, q2 - 128);
        let spolocna = |r: &mut [i32; 8], vonkajsie: bool| {
            let a = c(if vonkajsie { c(s1 - t1) } else { 0 } + 3 * (t0 - s0));
            let f2 = c(a + 3) >> 3;
            let f1 = c(a + 4) >> 3;
            r[4] = c(t0 - f1) + 128;
            r[3] = c(s0 + f2) + 128;
            f1
        };
        if jednoduchy {
            spolocna(r, true);
            return;
        }
        if [d(p3, p2), d(p2, p1), d(p1, p0), d(q3, q2), d(q2, q1), d(q1, q0)].iter().any(|&x| x > vnutorna) {
            return;
        }
        let hev = d(p1, p0) > prah || d(q1, q0) > prah;
        if makro {
            if hev {
                spolocna(r, true);
            } else {
                let w = c(c(s1 - t1) + 3 * (t0 - s0));
                let a = c((27 * w + 63) >> 7);
                (r[4], r[3]) = (c(t0 - a) + 128, c(s0 + a) + 128);
                let a = c((18 * w + 63) >> 7);
                (r[5], r[2]) = (c(t1 - a) + 128, c(s1 + a) + 128);
                let a = c((9 * w + 63) >> 7);
                (r[6], r[1]) = (c(t2 - a) + 128, c(s2 + a) + 128);
            }
        } else {
            let a = (spolocna(r, hev) + 1) >> 1;
            if !hev {
                (r[5], r[2]) = (c(t1 - a) + 128, c(s1 + a) + 128);
            }
        }
    }

    #[test]
    fn filter_po_pruhoch_ako_bod_po_bode() {
        let mut stav = 7u32;
        for kolo in 0..4000 {
            // striedavo plynulé okolie (filter sa uplatní) a náhodné body (limity nesplnené, HEV)
            let rozptyl = [3, 12, 40, 256][kolo % 4];
            let mut t = [[0u8; 16]; 8];
            for j in 0..16 {
                let zaklad = nahodne(&mut stav) % 256;
                for p in &mut t {
                    p[j] = (zaklad + nahodne(&mut stav) % rozptyl).min(255) as u8;
                }
            }
            let uroven = (nahodne(&mut stav) % 64) as i32;
            let vnutorna = (nahodne(&mut stav) % 10 + 1) as i32;
            let prah = (nahodne(&mut stav) % 3) as i32;
            let limit = uroven * 2 + vnutorna + [0, 4][kolo % 2];
            for (druh, (makro, jednoduchy)) in
                [(true, false), (false, false), (true, true)].into_iter().enumerate()
            {
                let mut v = t;
                if jednoduchy {
                    hrana_jednoducha(&mut v, limit as i16);
                } else if makro {
                    hrana_normalna::<true>(&mut v, limit as i16, vnutorna as i16, prah as i16);
                } else {
                    hrana_normalna::<false>(&mut v, limit as i16, vnutorna as i16, prah as i16);
                }
                for j in 0..16 {
                    let mut r: [i32; 8] = std::array::from_fn(|i| t[i][j] as i32);
                    hrana_bod_po_bode(&mut r, limit, vnutorna, prah, makro, jednoduchy);
                    let ocakavane: [u8; 8] = r.map(|x| x as u8);
                    let vysledok: [u8; 8] = std::array::from_fn(|i| v[i][j]);
                    assert_eq!(vysledok, ocakavane, "kolo {kolo}, druh {druh}, pruh {j}");
                }
            }
        }
    }

    #[test]
    fn farba_po_riadkoch_ako_bod_po_bode() {
        let mut stav = 3u32;
        for (w, h) in [(1usize, 1usize), (2, 3), (5, 4), (17, 9), (33, 2)] {
            let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
            let krok = cw + 3;
            let c: Vec<u8> = (0..krok * ch).map(|_| nahodne(&mut stav) as u8).collect();
            let mut zvisle = vec![0i16; cw + 2];
            let mut riadok = vec![0u8; w];
            for y in 0..h {
                chroma_riadok(&c, krok, ch, y, &mut zvisle, &mut riadok);
                for (x, &u) in riadok.iter().enumerate() {
                    // 9 : 3 : 3 : 1 zo štyroch najbližších vzoriek, kraj sa opakuje
                    let (nx, ny) = (x >> 1, y >> 1);
                    let hx = if x & 1 == 0 { nx.saturating_sub(1) } else { (nx + 1).min(cw - 1) };
                    let hy = if y & 1 == 0 { ny.saturating_sub(1) } else { (ny + 1).min(ch - 1) };
                    let v = |xx: usize, yy: usize| c[yy * krok + xx] as i32;
                    let ocakavane = (9 * v(nx, ny) + 3 * v(hx, ny) + 3 * v(nx, hy) + v(hx, hy) + 8) >> 4;
                    assert_eq!(u as i32, ocakavane, "{w}×{h} bod ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn idct_32_ako_64() {
        let mut stav = 11u32;
        for kolo in 0..20_000 {
            let rozsah = [16, 300, 4000, 8191][kolo % 4];
            let k: [i32; 16] =
                std::array::from_fn(|_| (nahodne(&mut stav) % (2 * rozsah + 1)) as i32 - rozsah as i32);
            assert_eq!(idct_32(&k), idct_64(&k), "kolo {kolo}");
        }
    }

    #[test]
    fn priemer_plochy_okraje() {
        // 5 × 3, mierka 2: bloky 2 × 2, posledný stĺpec a riadok neúplné
        let v: Vec<u8> = (0..15).map(|i| i * 10).collect();
        let z = priemer_plochy(&v, 5, 5, 3, 1, 2);
        // (0+10+50+60)/4 = 30, (20+30+70+80)/4 = 50, (40+90)/2 = 65, (100+110)/2 = 105, …, 140
        assert_eq!(z, vec![30, 50, 65, 105, 125, 140]);
        // prekladané RGB: každá zložka zvlášť
        let rgb = [10u8, 20, 30, 30, 40, 50];
        assert_eq!(priemer_plochy(&rgb, 6, 2, 1, 3, 2), vec![20, 30, 40]);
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
