//! Odblokovací filter (deblocking filter, 8.7) pre snímky aj snímky MBAFF, 8 bitov, 4:2:0, transformácia 4 × 4
//! aj 8 × 8.
//! Makrobloky v poradí adries: najprv zvislé hrany zľava doprava, potom vodorovné zhora nadol; jas a farba
//! zvlášť. Sila hrany bS (8.7.2.1), prahy α a β (tab. 8-16), tC0 (tab. 8-17).
//!
//! Hodnoty tabuliek 8-16 a 8-17 sú prepísané z normy a overené bitovou zhodou s nezávislým rozhodcom v CI.

use crate::makroblok::{InfoMb, Snimka};
use crate::transformacia::qp_farby;

/// α′ podľa indexA (tab. 8-16).
const ALFA: [u8; 52] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 5, 6, 7, 8, 9, 10, 12, 13, 15, 17, 20, 22, 25, 28,
    32, 36, 40, 45, 50, 56, 63, 71, 80, 90, 101, 113, 127, 144, 162, 182, 203, 226, 255, 255,
];

/// β′ podľa indexB (tab. 8-16).
const BETA: [u8; 52] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 6, 6, 7, 7, 8, 8, 9, 9, 10,
    10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 16, 16, 17, 17, 18, 18,
];

/// tC0′ podľa indexA pre bS = 1, 2, 3 (tab. 8-17).
const TC0: [[u8; 3]; 52] = [
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
    [0, 1, 1],
    [0, 1, 1],
    [1, 1, 1],
    [1, 1, 1],
    [1, 1, 1],
    [1, 1, 1],
    [1, 1, 2],
    [1, 1, 2],
    [1, 1, 2],
    [1, 1, 2],
    [1, 2, 3],
    [1, 2, 3],
    [2, 2, 3],
    [2, 2, 4],
    [2, 3, 4],
    [2, 3, 4],
    [3, 3, 5],
    [3, 4, 6],
    [3, 4, 6],
    [4, 5, 7],
    [4, 5, 8],
    [4, 6, 9],
    [5, 7, 10],
    [6, 8, 11],
    [6, 8, 13],
    [7, 10, 14],
    [8, 11, 16],
    [9, 12, 18],
    [10, 13, 20],
    [11, 15, 23],
    [13, 17, 25],
];

/// Parametre odblokovania rezu (z hlavičky rezu a PPS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParametreRezu {
    /// disable_deblocking_filter_idc
    pub idc: u32,
    /// FilterOffsetA, FilterOffsetB
    pub posun_a: i32,
    pub posun_b: i32,
    /// chroma_qp_index_offset, second_chroma_qp_index_offset
    pub posun_qp_farby: [i32; 2],
    /// MbaffFrameFlag obrazu
    pub mbaff: bool,
}

/// Blok 4 × 4 v rastri → index bloku 8 × 8.
fn blok8(b: usize) -> usize {
    (b / 8) * 2 + (b % 4) / 2
}

/// Pohybové údaje bloku: (počet vektorov, obrazy, vektory) – nepoužitý zoznam sa vynechá.
fn pohyb(m: &InfoMb, b: usize) -> (usize, [u32; 2], [[i16; 2]; 2]) {
    let (mut n, mut obr, mut mv) = (0, [u32::MAX; 2], [[0i16; 2]; 2]);
    for l in 0..2 {
        if m.ref_idx[l][blok8(b)] >= 0 {
            obr[n] = m.ref_id[l][blok8(b)];
            mv[n] = m.mv[l][b];
            n += 1;
        }
    }
    (n, obr, mv)
}

/// Rozdiel vektorov aspoň 4 v štvrtinách vzoriek snímky (8.7.2.1): zvislá zložka v makroblokoch poľa je
/// v štvrtinách vzoriek poľa, teda prah 2 (pozn. 3).
fn rozne(a: [i16; 2], b: [i16; 2], prah_y: i32) -> bool {
    (i32::from(a[0]) - i32::from(b[0])).abs() >= 4 || (i32::from(a[1]) - i32::from(b[1])).abs() >= prah_y
}

/// Blok s nenulovými koeficientmi: 4 × 4, pri transform_size_8x8_flag celý blok 8 × 8 (8.7.2.1).
fn nenulovy(m: &InfoMb, b: usize) -> bool {
    if m.t8x8 {
        let (x, y) = ((b % 4) & !1, (b / 4) & !1);
        [y * 4 + x, y * 4 + x + 1, (y + 1) * 4 + x, (y + 1) * 4 + x + 1].iter().any(|&i| m.pocty[i] != 0)
    } else {
        m.pocty[b] != 0
    }
}

/// Vnútorné hrany medzisnímkového makrobloku bez koeficientov jasu s jedným pohybom pre celý makroblok majú
/// všade bS 0 (8.7.2.1) – netreba ich počítať po blokoch (preskočené a priame makrobloky, oblasti 16 × 16).
fn vnutro_bez_hran(q: &InfoMb) -> bool {
    if q.je_intra() || q.pocty.iter().any(|&p| p != 0) {
        return false;
    }
    (0..2).all(|l| {
        let (r, id) = (q.ref_idx[l][0], q.ref_id[l][0]);
        (1..4).all(|b| q.ref_idx[l][b] == r && q.ref_id[l][b] == id)
            && (r < 0 || q.mv[l].iter().all(|&m| m == q.mv[l][0]))
    })
}

/// Sila hrany bS medzi blokom `bp` makrobloku `p` a blokom `bq` makrobloku `q` (8.7.2.1, snímky).
fn sila(p: &InfoMb, bp: usize, q: &InfoMb, bq: usize, hrana_mb: bool) -> u8 {
    sila_mbaff(p, bp, q, bq, hrana_mb, true, false)
}

/// Sila hrany bS (8.7.2.1) aj pre MBAFF: `zvisla` = verticalEdgeFlag, `zmiesana` = mixedModeEdgeFlag (páry
/// rôzneho druhu). bS 4 na hrane makroblokov len pri dvoch snímkových makroblokoch alebo na zvislej hrane.
fn sila_mbaff(
    p: &InfoMb,
    bp: usize,
    q: &InfoMb,
    bq: usize,
    hrana_mb: bool,
    zvisla: bool,
    zmiesana: bool,
) -> u8 {
    if p.je_intra() || q.je_intra() {
        return if hrana_mb && (zvisla || (!p.pole && !q.pole)) { 4 } else { 3 };
    }
    if nenulovy(p, bp) || nenulovy(q, bq) {
        return 2;
    }
    if zmiesana {
        return 1;
    }
    // rýchla cesta: rovnaké použité zoznamy, obrazy a vektory (väčšina blokov vo vnútri oblastí) → bS 0
    let (b8p, b8q) = (blok8(bp), blok8(bq));
    let rovnaky_pohyb = (0..2).all(|l| {
        let (up, uq) = (p.ref_idx[l][b8p] >= 0, q.ref_idx[l][b8q] >= 0);
        up == uq && (!up || (p.ref_id[l][b8p] == q.ref_id[l][b8q] && p.mv[l][bp] == q.mv[l][bq]))
    });
    if rovnaky_pohyb {
        return 0;
    }
    let prah_y = if q.pole { 2 } else { 4 };
    let rozne = |a, b| rozne(a, b, prah_y);
    let (np, op, vp) = pohyb(p, bp);
    let (nq, oq, vq) = pohyb(q, bq);
    if np != nq {
        return 1;
    }
    let jeden = match np {
        0 => false,
        1 => op[0] != oq[0] || rozne(vp[0], vq[0]),
        _ => {
            // rovnaká množina obrazov?
            let rovnake = (op[0] == oq[0] && op[1] == oq[1]) || (op[0] == oq[1] && op[1] == oq[0]);
            if !rovnake {
                true
            } else if op[0] != op[1] {
                // dva rôzne obrazy: porovnať vektory k rovnakému obrazu
                if op[0] == oq[0] {
                    rozne(vp[0], vq[0]) || rozne(vp[1], vq[1])
                } else {
                    rozne(vp[0], vq[1]) || rozne(vp[1], vq[0])
                }
            } else {
                // oba vektory k tomu istému obrazu
                (rozne(vp[0], vq[0]) || rozne(vp[1], vq[1])) && (rozne(vp[0], vq[1]) || rozne(vp[1], vq[0]))
            }
        }
    };
    u8::from(jeden)
}

/// Filtrovanie jednej vzorky hrany (8.7.2.3, 8.7.2.4): p_k = s[i − (k + 1)·krok], q_k = s[i + k·krok].
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn filtruj(s: &mut [u8], i: usize, krok: usize, bs: u8, alfa: i32, beta: i32, tc0: i32, farba: bool) {
    let (ip0, ip1, iq1) = (i - krok, i - 2 * krok, i + krok);
    let (p0, p1, q0, q1) = (i32::from(s[ip0]), i32::from(s[ip1]), i32::from(s[i]), i32::from(s[iq1]));
    if (p0 - q0).abs() >= alfa || (p1 - p0).abs() >= beta || (q1 - q0).abs() >= beta {
        return;
    }
    let z = |v: i32| v.clamp(0, 255) as u8;
    if farba {
        if bs < 4 {
            let tc = tc0 + 1;
            let d = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
            s[ip0] = z(p0 + d);
            s[i] = z(q0 - d);
        } else {
            s[ip0] = ((2 * p1 + p0 + q1 + 2) >> 2) as u8;
            s[i] = ((2 * q1 + q0 + p1 + 2) >> 2) as u8;
        }
        return;
    }
    // jas: p0 … p3, q0 … q3 (hrany jasu sú aspoň 4 vzorky od okraja obrazu)
    let (ip2, iq2) = (i - 3 * krok, i + 2 * krok);
    let (p2, q2) = (i32::from(s[ip2]), i32::from(s[iq2]));
    let (ap, aq) = ((p2 - p0).abs(), (q2 - q0).abs());
    if bs < 4 {
        let tc = tc0 + i32::from(ap < beta) + i32::from(aq < beta);
        let d = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
        s[ip0] = z(p0 + d);
        s[i] = z(q0 - d);
        if ap < beta {
            s[ip1] = z(p1 + ((p2 + ((p0 + q0 + 1) >> 1) - (p1 << 1)) >> 1).clamp(-tc0, tc0));
        }
        if aq < beta {
            s[iq1] = z(q1 + ((q2 + ((p0 + q0 + 1) >> 1) - (q1 << 1)) >> 1).clamp(-tc0, tc0));
        }
    } else {
        let silne = (p0 - q0).abs() < ((alfa >> 2) + 2);
        if ap < beta && silne {
            let p3 = i32::from(s[i - 4 * krok]);
            s[ip0] = ((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3) as u8;
            s[ip1] = ((p2 + p1 + p0 + q0 + 2) >> 2) as u8;
            s[ip2] = ((2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3) as u8;
        } else {
            s[ip0] = ((2 * p1 + p0 + q1 + 2) >> 2) as u8;
        }
        if aq < beta && silne {
            let q3 = i32::from(s[i + 3 * krok]);
            s[i] = ((p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3) as u8;
            s[iq1] = ((p0 + q0 + q1 + q2 + 2) >> 2) as u8;
            s[iq2] = ((2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3) as u8;
        } else {
            s[i] = ((2 * q1 + q0 + p1 + 2) >> 2) as u8;
        }
    }
}

/// Filtrovanie 16 vzoriek hrany jasu naraz (8.7.2.3, 8.7.2.4) bez vetvenia po vzorkách – prekladač to
/// vektorizuje (16 dráh po 16 bitoch). `v` = riadky p3, p2, p1, p0, q0, q1, q2, q3 kolmo na hranu, `bs` a `tc0`
/// po vzorkách (tC0 = 0 pri bS 0 a 4). Výsledok je po vzorkách totožný s [`filtruj`].
#[allow(clippy::needless_range_loop)]
fn filtruj_jas_16(v: &mut [[i16; 16]; 8], bs: &[i16; 16], tc0: &[i16; 16], alfa: i16, beta: i16) {
    let silny_prah = (alfa >> 2) + 2;
    for x in 0..16 {
        let (p3, p2, p1, p0) = (v[0][x], v[1][x], v[2][x], v[3][x]);
        let (q0, q1, q2, q3) = (v[4][x], v[5][x], v[6][x], v[7][x]);
        let filtrovat = bs[x] > 0 && (p0 - q0).abs() < alfa && (p1 - p0).abs() < beta && (q1 - q0).abs() < beta;
        let (ap, aq) = ((p2 - p0).abs() < beta, (q2 - q0).abs() < beta);
        // bS < 4
        let t0 = tc0[x];
        let tc = t0 + i16::from(ap) + i16::from(aq);
        let d = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
        let (p0n, q0n) = ((p0 + d).clamp(0, 255), (q0 - d).clamp(0, 255));
        let pq = (p0 + q0 + 1) >> 1;
        let p1n = if ap { (p1 + ((p2 + pq - (p1 << 1)) >> 1).clamp(-t0, t0)).clamp(0, 255) } else { p1 };
        let q1n = if aq { (q1 + ((q2 + pq - (q1 << 1)) >> 1).clamp(-t0, t0)).clamp(0, 255) } else { q1 };
        // bS 4
        let silne = (p0 - q0).abs() < silny_prah;
        let (sp, sq) = (ap && silne, aq && silne);
        let p0s = if sp { (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3 } else { (2 * p1 + p0 + q1 + 2) >> 2 };
        let p1s = if sp { (p2 + p1 + p0 + q0 + 2) >> 2 } else { p1 };
        let p2s = if sp { (2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3 } else { p2 };
        let q0s = if sq { (p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3 } else { (2 * q1 + q0 + p1 + 2) >> 2 };
        let q1s = if sq { (p0 + q0 + q1 + q2 + 2) >> 2 } else { q1 };
        let q2s = if sq { (2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3 } else { q2 };
        let stvorka = bs[x] >= 4;
        let vyber = |n: i16, silny: i16, povodny: i16| {
            if !filtrovat {
                povodny
            } else if stvorka {
                silny
            } else {
                n
            }
        };
        v[1][x] = vyber(p2, p2s, p2);
        v[2][x] = vyber(p1n, p1s, p1);
        v[3][x] = vyber(p0n, p0s, p0);
        v[4][x] = vyber(q0n, q0s, q0);
        v[5][x] = vyber(q1n, q1s, q1);
        v[6][x] = vyber(q2, q2s, q2);
    }
}

/// Prahy α, β a tC0 pre bS 1–3.
type Prahy = (i32, i32, [i32; 3]);

/// Prahy (α, β, tC0 pre bS 1–3) pre priemerný QP a posuny rezu.
fn prahy(qp_p: i32, qp_q: i32, par: &ParametreRezu) -> Prahy {
    let qav = (qp_p + qp_q + 1) >> 1;
    let ia = (qav + par.posun_a).clamp(0, 51) as usize;
    let ib = (qav + par.posun_b).clamp(0, 51) as usize;
    (i32::from(ALFA[ia]), i32::from(BETA[ib]), TC0[ia].map(i32::from))
}

/// Odblokovanie celej snímky po dekódovaní všetkých rezov.
pub fn odblokuj(s: &mut Snimka, mapa: &[InfoMb], rezy: &[ParametreRezu], sirka_mb: usize) {
    for r in 0..mapa.len() / sirka_mb.max(1) {
        odblokuj_riadok(s, mapa, rezy, sirka_mb, r);
    }
}

/// Odblokovanie riadku makroblokov `r` (mení riadok `r` a najviac 3 spodné riadky vzoriek riadku `r − 1`).
/// Snímka MBAFF sa odblokuje po pároch v poradí adries: párny riadok `r` odblokuje celý riadok párov `r / 2`
/// (mení aj najviac 6 spodných riadkov vzoriek riadku párov nad ním), nepárny nerobí nič.
pub fn odblokuj_riadok(s: &mut Snimka, mapa: &[InfoMb], rezy: &[ParametreRezu], sirka_mb: usize, r: usize) {
    if rezy.iter().any(|p| p.mbaff) {
        if r.is_multiple_of(2) {
            for x in 0..sirka_mb {
                for a in [r * sirka_mb + x, (r + 1) * sirka_mb + x] {
                    if a < mapa.len() {
                        odblokuj_mb_mbaff(s, mapa, rezy, sirka_mb, a, false);
                    }
                }
            }
        }
        return;
    }
    let (w, wc) = (s.sirka, s.sirka / 2);
    for a in r * sirka_mb..((r + 1) * sirka_mb).min(mapa.len()) {
        let q = &mapa[a];
        let Some(par) = rezy.get(q.rez as usize) else { continue };
        if par.idc == 1 {
            continue;
        }
        let (mx, my) = (a % sirka_mb, a / sirka_mb);
        let sused = |b: Option<usize>| {
            b.map(|b| &mapa[b]).filter(|n| n.rez != u32::MAX && (par.idc == 0 || n.rez == q.rez))
        };
        let vlavo = sused((mx > 0).then(|| a - 1));
        let hore = sused((my > 0).then(|| a - sirka_mb));
        let bez_vnutra = vnutro_bez_hran(q);
        for zvisla in [true, false] {
            let n = if zvisla { vlavo } else { hore };
            for e in 0..4 {
                // pri transformácii 8 × 8 sa vnútorné hrany jasu 4 a 12 nefiltrujú (8.7); farba 4:2:0 nie je dotknutá
                if (q.t8x8 && e % 2 == 1) || (e > 0 && bez_vnutra) {
                    continue;
                }
                let (p, hrana_mb) = if e == 0 {
                    match n {
                        Some(p) => (p, true),
                        None => continue,
                    }
                } else {
                    (q, false)
                };
                // bS po štyroch vzorkách pozdĺž hrany
                let mut bs = [0u8; 4];
                for (k, b) in bs.iter_mut().enumerate() {
                    let (bq, bp) = if zvisla {
                        (k * 4 + e, if e == 0 { k * 4 + 3 } else { k * 4 + e - 1 })
                    } else {
                        (e * 4 + k, if e == 0 { 12 + k } else { (e - 1) * 4 + k })
                    };
                    *b = sila(p, bp, q, bq, hrana_mb);
                }
                if bs == [0; 4] {
                    continue;
                }
                // jas: 16 vzoriek hrany naraz – riadky p3 … q3 kolmo na hranu (pri zvislej hrane transponované)
                let (alfa, beta, tc0) = prahy(p.qp, q.qp, par);
                let bsl: [i16; 16] = std::array::from_fn(|i| i16::from(bs[i / 4]));
                let tcl: [i16; 16] = std::array::from_fn(|i| match bs[i / 4] {
                    b @ 1..=3 => tc0[b as usize - 1] as i16,
                    _ => 0,
                });
                let mut v = [[0i16; 16]; 8];
                if zvisla {
                    let x0 = mx * 16 + e * 4 - 4;
                    for (i, riadok) in s.y[(my * 16) * w..].chunks_exact(w).take(16).enumerate() {
                        for (r, vr) in v.iter_mut().enumerate() {
                            vr[i] = i16::from(riadok[x0 + r]);
                        }
                    }
                    filtruj_jas_16(&mut v, &bsl, &tcl, alfa as i16, beta as i16);
                    for (i, riadok) in s.y[(my * 16) * w..].chunks_exact_mut(w).take(16).enumerate() {
                        for (r, vr) in v.iter().enumerate().take(7).skip(1) {
                            riadok[x0 + r] = vr[i] as u8;
                        }
                    }
                } else {
                    let i0 = (my * 16 + e * 4 - 4) * w + mx * 16;
                    for (r, vr) in v.iter_mut().enumerate() {
                        for (d, &z) in vr.iter_mut().zip(&s.y[i0 + r * w..i0 + r * w + 16]) {
                            *d = i16::from(z);
                        }
                    }
                    filtruj_jas_16(&mut v, &bsl, &tcl, alfa as i16, beta as i16);
                    for (r, vr) in v.iter().enumerate().take(7).skip(1) {
                        for (d, &z) in s.y[i0 + r * w..i0 + r * w + 16].iter_mut().zip(vr) {
                            *d = z as u8;
                        }
                    }
                }
                // farba 4:2:0: hrany jasu 0 a 8 zodpovedajú hranám farby 0 a 4
                if e % 2 == 1 {
                    continue;
                }
                for k in 0..2 {
                    let qc = |qp: i32| qp_farby((qp + par.posun_qp_farby[k]).clamp(0, 51));
                    let (alfa, beta, tc0) = prahy(qc(p.qp), qc(q.qp), par);
                    let rov = if k == 0 { &mut s.cb } else { &mut s.cr };
                    for i in 0..8 {
                        let b = bs[i / 2];
                        if b == 0 {
                            continue;
                        }
                        let (idx, krok) = if zvisla {
                            ((my * 8 + i) * wc + mx * 8 + e * 2, 1)
                        } else {
                            ((my * 8 + e * 2) * wc + mx * 8 + i, wc)
                        };
                        let t = if b < 4 { tc0[b as usize - 1] } else { 0 };
                        filtruj(rov, idx, krok, b, alfa, beta, t, true);
                    }
                }
            }
        }
    }
}

/// Odblokovanie obrazu poľa s paritou `parita` (makrobloky v riadkoch mapy 2 · r + parita): susedia v tom istom
/// poli, bS ako pri makroblokoch poľa (8.7.2.1).
pub fn odblokuj_pole(
    s: &mut Snimka,
    mapa: &[InfoMb],
    rezy: &[ParametreRezu],
    sirka_mb: usize,
    parita: usize,
) {
    let riadkov = mapa.len() / sirka_mb.max(1) / 2;
    for r in 0..riadkov {
        for x in 0..sirka_mb {
            odblokuj_mb_mbaff(s, mapa, rezy, sirka_mb, (2 * r + parita) * sirka_mb + x, true);
        }
    }
}

/// Filtrovanie úseku hrany: `n` vzoriek od indexu `i0` po `posun`, krok cez hranu `krok`, bS a prahy po vzorkách.
#[allow(clippy::too_many_arguments)]
fn filtruj_usek(
    rov: &mut [u8],
    i0: usize,
    posun: usize,
    krok: usize,
    bs: &[u8],
    qp_p: &[i32],
    qp_q: i32,
    par: &ParametreRezu,
    farba: bool,
) {
    // prahy sa prepočítajú len pri zmene QP makrobloku p
    let mut posledne: Option<(i32, Prahy)> = None;
    for (k, (&b, &qpp)) in bs.iter().zip(qp_p).enumerate() {
        if b == 0 {
            continue;
        }
        let (alfa, beta, tc0) = match posledne {
            Some((q, t)) if q == qpp => t,
            _ => {
                let t = prahy(qpp, qp_q, par);
                posledne = Some((qpp, t));
                t
            }
        };
        let t = if b < 4 { tc0[b as usize - 1] } else { 0 };
        filtruj(rov, i0 + k * posun, krok, b, alfa, beta, t, farba);
    }
}

/// Odblokovanie makrobloku `a` snímky MBAFF (8.7, 8.7.1): poloha a krok riadkov podľa druhu makrobloku (6.4.1),
/// ľavá hrana po riadkoch (makroblok vzorky p0 podľa riadku obrazu), horná hrana snímkového makrobloku pod párom polí
/// dvakrát v režime poľa (yE = 0 a 1).
fn odblokuj_mb_mbaff(
    s: &mut Snimka,
    mapa: &[InfoMb],
    rezy: &[ParametreRezu],
    sirka_mb: usize,
    a: usize,
    obraz_pola: bool,
) {
    let q = &mapa[a];
    let Some(par) = rezy.get(q.rez as usize) else { return };
    if par.idc == 1 {
        return;
    }
    let (w, wc, sm) = (s.sirka, s.sirka / 2, sirka_mb);
    let (mx, r) = (a % sm, a / sm);
    let (py, horny, pole) = (r / 2, r % 2 == 0, q.pole);
    // (xI, yI) a (xP, yP) farby = ((yI + 1) / 2), dy = 1 + fieldModeInFrameFilteringFlag
    let (xi, yi, dy) = (mx * 16, if pole { py * 32 + r % 2 } else { r * 16 }, if pole { 2 } else { 1 });
    let (xc, yc) = (mx * 8, yi.div_ceil(2));
    let dostupny = |m: usize| mapa[m].rez != u32::MAX && (par.idc == 0 || mapa[m].rez == q.rez);
    let qc = |qp: i32, k: usize| qp_farby((qp + par.posun_qp_farby[k]).clamp(0, 51));
    let bez_vnutra = vnutro_bez_hran(q);
    // --- zvislé hrany: ľavá (po riadkoch) a vnútorné ---
    // obraz poľa: ľavý sused je makroblok toho istého poľa (v mape a − 1), ostatné ako pár polí
    let lavy = if obraz_pola {
        (mx > 0).then(|| a - 1).filter(|&m| dostupny(m)).map(|m| m - (r % 2) * sm)
    } else {
        (mx > 0).then(|| 2 * py * sm + mx - 1).filter(|&m| dostupny(m))
    };
    if let Some(la) = lavy {
        let lpole = obraz_pola || mapa[la].pole;
        let zmiesana = lpole != pole;
        let (mut bs, mut pm) = ([0u8; 16], [0usize; 16]);
        for k in 0..16 {
            // riadok páru vzorky p0 → makroblok ľavého páru a riadok v ňom
            let rr = yi + dy * k - py * 32;
            let (m, pr) = match (lpole, rr) {
                (false, 0..16) => (la, rr),
                (false, _) => (la + sm, rr - 16),
                (true, _) if rr % 2 == 0 => (la, rr / 2),
                (true, _) => (la + sm, rr / 2),
            };
            pm[k] = m;
            // páry rovnakého druhu: bS po blokoch 4 × 4 (riadky k a p0 v tom istom bloku)
            bs[k] = if !zmiesana && k % 4 != 0 {
                bs[k - 1]
            } else {
                sila_mbaff(&mapa[m], (pr / 4) * 4 + 3, q, (k / 4) * 4, true, true, zmiesana)
            };
        }
        let qpp: [i32; 16] = std::array::from_fn(|k| mapa[pm[k]].qp);
        filtruj_usek(&mut s.y, yi * w + xi, dy * w, 1, &bs, &qpp, q.qp, par, false);
        for k in 0..2 {
            // bS farby z jasu toho istého poľa: riadok jasu 2k (pole) alebo 4(k/2) + k%2 (snímka); makroblok p0
            // podľa riadku farby
            let (mut bc, mut qcp) = ([0u8; 8], [0i32; 8]);
            for j in 0..8 {
                let lj = if pole { 2 * j } else { 4 * (j >> 1) + (j & 1) };
                bc[j] = bs[lj];
                let rc = yc + dy * j - py * 16;
                let m = match (lpole, rc) {
                    (false, 0..8) => la,
                    (false, _) => la + sm,
                    (true, _) if rc % 2 == 0 => la,
                    (true, _) => la + sm,
                };
                qcp[j] = qc(mapa[m].qp, k);
            }
            let rov = if k == 0 { &mut s.cb } else { &mut s.cr };
            filtruj_usek(rov, yc * wc + xc, dy * wc, 1, &bc, &qcp, qc(q.qp, k), par, true);
        }
    }
    for e in 1..4 {
        if (q.t8x8 && e % 2 == 1) || bez_vnutra {
            continue;
        }
        let bs4: [u8; 4] =
            std::array::from_fn(|k| sila_mbaff(q, k * 4 + e - 1, q, k * 4 + e, false, true, false));
        if bs4 == [0; 4] {
            continue;
        }
        let bs: [u8; 16] = std::array::from_fn(|k| bs4[k / 4]);
        filtruj_usek(&mut s.y, yi * w + xi + e * 4, dy * w, 1, &bs, &[q.qp; 16], q.qp, par, false);
        if e == 2 {
            for k in 0..2 {
                let bc: [u8; 8] = std::array::from_fn(|j| bs4[j / 2]);
                let rov = if k == 0 { &mut s.cb } else { &mut s.cr };
                let qq = qc(q.qp, k);
                filtruj_usek(rov, yc * wc + xc + 4, dy * wc, 1, &bc, &[qq; 8], qq, par, true);
            }
        }
    }
    // --- vodorovné hrany: horná a vnútorné ---
    let bez_hornej = py == 0 && (pole || horny);
    if !bez_hornej {
        // prechody hornej hrany: (makroblok p, yE, krok riadkov cez hranu, zmiesaná, oba snímkové)
        let mut prechody: [(usize, usize, usize, bool); 2] = [(0, 0, 0, false); 2];
        let mut n = 0;
        let b = py.checked_sub(1).map(|p| 2 * p * sm + mx);
        if obraz_pola {
            // obraz poľa: makroblok toho istého poľa o riadok poľa vyššie
            if let Some(h) = py.checked_sub(1).map(|p| (2 * p + r % 2) * sm + mx).filter(|&h| dostupny(h)) {
                prechody[0] = (h, 0, 2, false);
                n = 1;
            }
        } else if !pole && !horny {
            // dolný snímkový makroblok: hrana s horným makroblokom páru
            prechody[0] = (a - sm, 0, 1, false);
            n = 1;
        } else if let Some(b) = b.filter(|&b| dostupny(b)) {
            let bpole = mapa[b].pole;
            if !pole {
                if bpole {
                    // snímkový makroblok pod párom polí: dva prechody v režime poľa
                    prechody = [(b, 0, 2, true), (b + sm, 1, 2, true)];
                    n = 2;
                } else {
                    prechody[0] = (b + sm, 0, 1, false);
                    n = 1;
                }
            } else {
                // makroblok poľa: riadky tej istej parity nad ním
                prechody[0] = (if horny && bpole { b } else { b + sm }, 0, 2, !bpole);
                n = 1;
            }
        }
        for &(pmb, ye, kr, zmiesana) in &prechody[..n] {
            let p = &mapa[pmb];
            let bs4: [u8; 4] = std::array::from_fn(|k| sila_mbaff(p, 12 + k, q, k, true, false, zmiesana));
            if bs4 == [0; 4] {
                continue;
            }
            let bs: [u8; 16] = std::array::from_fn(|k| bs4[k / 4]);
            filtruj_usek(&mut s.y, (yi + ye) * w + xi, 1, kr * w, &bs, &[p.qp; 16], q.qp, par, false);
            for k in 0..2 {
                let bc: [u8; 8] = std::array::from_fn(|j| bs4[j / 2]);
                let rov = if k == 0 { &mut s.cb } else { &mut s.cr };
                filtruj_usek(
                    rov,
                    (yc + ye) * wc + xc,
                    1,
                    kr * wc,
                    &bc,
                    &[qc(p.qp, k); 8],
                    qc(q.qp, k),
                    par,
                    true,
                );
            }
        }
    }
    for e in 1..4 {
        if (q.t8x8 && e % 2 == 1) || bez_vnutra {
            continue;
        }
        let bs4: [u8; 4] =
            std::array::from_fn(|k| sila_mbaff(q, (e - 1) * 4 + k, q, e * 4 + k, false, false, false));
        if bs4 == [0; 4] {
            continue;
        }
        let bs: [u8; 16] = std::array::from_fn(|k| bs4[k / 4]);
        filtruj_usek(&mut s.y, (yi + dy * e * 4) * w + xi, 1, dy * w, &bs, &[q.qp; 16], q.qp, par, false);
        if e == 2 {
            for k in 0..2 {
                let bc: [u8; 8] = std::array::from_fn(|j| bs4[j / 2]);
                let rov = if k == 0 { &mut s.cb } else { &mut s.cr };
                let qq = qc(q.qp, k);
                filtruj_usek(rov, (yc + dy * 4) * wc + xc, 1, dy * wc, &bc, &[qq; 8], qq, par, true);
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tabulky_rastu() {
        assert!(ALFA.windows(2).all(|w| w[0] <= w[1]) && BETA.windows(2).all(|w| w[0] <= w[1]));
        assert!(TC0.windows(2).all(|w| (0..3).all(|i| w[0][i] <= w[1][i])));
        assert!(TC0.iter().all(|t| t[0] <= t[1] && t[1] <= t[2]));
    }

    /// Filter 16 vzoriek naraz sa zhoduje s filtrom po vzorkách pre všetky bS, prahy a náhodné okolie.
    #[test]
    fn jas_16_ako_po_vzorkach() {
        let mut x: u32 = 12345;
        let mut nahodne = |m: u32| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (x >> 16) % m
        };
        for kolo in 0..4000 {
            let ia = nahodne(52) as usize;
            let ib = nahodne(52) as usize;
            let (alfa, beta) = (i32::from(ALFA[ia]), i32::from(BETA[ib]));
            // vzorky blízko seba (aby sa filtrovalo) aj náhodné
            let zaklad = nahodne(256) as i32;
            let rozptyl = [2, 6, 20, 256][kolo % 4];
            let mut stlpce = [[0u8; 8]; 16];
            for c in stlpce.iter_mut() {
                for v in c.iter_mut() {
                    *v = (zaklad + nahodne(rozptyl) as i32 - rozptyl as i32 / 2).clamp(0, 255) as u8;
                }
            }
            let bs: [u8; 16] = std::array::from_fn(|_| nahodne(5) as u8);
            let mut tc = [0i16; 16];
            let mut bsl = [0i16; 16];
            let mut v = [[0i16; 16]; 8];
            let mut ocak = stlpce;
            for k in 0..16 {
                let t = if bs[k] > 0 && bs[k] < 4 { i32::from(TC0[ia][bs[k] as usize - 1]) } else { 0 };
                tc[k] = t as i16;
                bsl[k] = i16::from(bs[k]);
                for r in 0..8 {
                    v[r][k] = i16::from(stlpce[k][r]);
                }
                if bs[k] > 0 {
                    filtruj(&mut ocak[k], 4, 1, bs[k], alfa, beta, t, false);
                }
            }
            filtruj_jas_16(&mut v, &bsl, &tc, alfa as i16, beta as i16);
            for k in 0..16 {
                for r in 0..8 {
                    assert_eq!(v[r][k], i16::from(ocak[k][r]), "kolo {kolo}, stĺpec {k}, riadok {r}, bS {}", bs[k]);
                }
            }
        }
    }

    /// Silný filter (bS 4) vyhladí schod pod prahom α.
    #[test]
    fn silny_filter_schod() {
        let mut s = [10u8, 10, 10, 10, 14, 14, 14, 14];
        filtruj(&mut s, 4, 1, 4, 40, 10, 0, false);
        assert!(s.windows(2).all(|w| w[0] <= w[1]));
        assert!(s[3] > 10 && s[4] < 14);
        // nad prahom α (skutočná hrana obrazu) sa nemení
        let mut t = [10u8, 10, 10, 10, 200, 200, 200, 200];
        filtruj(&mut t, 4, 1, 4, 40, 10, 0, false);
        assert_eq!(t, [10, 10, 10, 10, 200, 200, 200, 200]);
    }
}
