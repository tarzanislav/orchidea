//! **NEON (AArch64)** – odblokovanie jasu H.264 po úsekoch 4 vzoriek s rovnakým bS (8.7.2.3, 8.7.2.4), po vzorkách
//! totožné s `odblokovanie::filtruj` (skúška `neon_ako_skalarne` beží na ARM64 v CI).
//!
//! Dráha = jedna línia vzoriek kolmo na hranu (p3 … q3). Rozhodnutie filterSamplesFlag, aₚ, a_q a silný filter sú
//! masky po dráhach, takže sa nevetví po vzorkách. Hodnoty sú v i16 (súčty ≤ 8 · 255 + 4), orezanie Clip1Y = 0 … 255
//! urobí zúženie s nasýtením pri zápise.
//!
//! `unsafe` je potrebné pre načítanie a zápis cez ukazovatele (`vld1_u8`, `vst1_u8`); každý prístup je v rozsahu
//! overenom `assert!` pred ním. Aritmetické funkcie NEON sú v `unsafe`, aby kód prešiel prekladom bez ohľadu na to,
//! či sú v danej verzii Rustu bezpečné.

#![allow(unsafe_code, unused_unsafe, clippy::needless_range_loop)]

use core::arch::aarch64::*;

/// Filter úseku jasu: `v` = p3, p2, p1, p0, q0, q1, q2, q3 (4 dráhy). Vráti nové hodnoty (pred orezaním na 0 … 255)
/// alebo `None`, ak sa nefiltruje žiadna dráha.
#[inline(always)]
fn filter_jasu(v: [int16x4_t; 8], bs: u8, alfa: i16, beta: i16, tc0: i16) -> Option<[int16x4_t; 8]> {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let [p3, p2, p1, p0, q0, q1, q2, q3] = v;
        let (a, b) = (vdup_n_s16(alfa), vdup_n_s16(beta));
        // filterSamplesFlag (8-460): |p0 − q0| < α, |p1 − p0| < β, |q1 − q0| < β
        let m = vand_u16(
            vclt_s16(vabd_s16(p0, q0), a),
            vand_u16(vclt_s16(vabd_s16(p1, p0), b), vclt_s16(vabd_s16(q1, q0), b)),
        );
        if vmaxv_u16(m) == 0 {
            return None;
        }
        let ap = vclt_s16(vabd_s16(p2, p0), b);
        let aq = vclt_s16(vabd_s16(q2, q0), b);
        let mut n = v;
        if bs < 4 {
            // tC = tC0 + (aₚ < β) + (a_q < β); masky sú −1 pri pravde
            let t0 = vdup_n_s16(tc0);
            let tc = vsub_s16(vsub_s16(t0, vreinterpret_s16_u16(ap)), vreinterpret_s16_u16(aq));
            // Δ = Clip3(−tC, tC, ((((q0 − p0) << 2) + (p1 − q1) + 4) >> 3))
            let d = vrshr_n_s16::<3>(vadd_s16(vshl_n_s16::<2>(vsub_s16(q0, p0)), vsub_s16(p1, q1)));
            let d = vmax_s16(vmin_s16(d, tc), vneg_s16(tc));
            n[3] = vbsl_s16(m, vadd_s16(p0, d), p0);
            n[4] = vbsl_s16(m, vsub_s16(q0, d), q0);
            // p1′ = p1 + Clip3(−tC0, tC0, (p2 + ((p0 + q0 + 1) >> 1) − (p1 << 1)) >> 1), ak aₚ < β (q1′ podobne)
            let pq = vrhadd_s16(p0, q0);
            let dp = vshr_n_s16::<1>(vsub_s16(vadd_s16(p2, pq), vshl_n_s16::<1>(p1)));
            let dq = vshr_n_s16::<1>(vsub_s16(vadd_s16(q2, pq), vshl_n_s16::<1>(q1)));
            let orez = |x: int16x4_t| vmax_s16(vmin_s16(x, t0), vneg_s16(t0));
            n[2] = vbsl_s16(vand_u16(m, ap), vadd_s16(p1, orez(dp)), p1);
            n[5] = vbsl_s16(vand_u16(m, aq), vadd_s16(q1, orez(dq)), q1);
        } else {
            // bS 4: silný filter strany, ak a < β a |p0 − q0| < (α >> 2) + 2, inak len p0 (q0)
            let silne = vclt_s16(vabd_s16(p0, q0), vdup_n_s16((alfa >> 2) + 2));
            let (sp, sq) = (vand_u16(m, vand_u16(ap, silne)), vand_u16(m, vand_u16(aq, silne)));
            let (p1p0q0, p0q0q1) = (vadd_s16(vadd_s16(p1, p0), q0), vadd_s16(vadd_s16(p0, q0), q1));
            // p0′ = (p2 + 2p1 + 2p0 + 2q0 + q1 + 4) >> 3, p1′ = (p2 + p1 + p0 + q0 + 2) >> 2,
            // p2′ = (2p3 + 3p2 + p1 + p0 + q0 + 4) >> 3; slabá vetva p0′ = (2p1 + p0 + q1 + 2) >> 2
            let p0s = vrshr_n_s16::<3>(vadd_s16(vadd_s16(p2, q1), vshl_n_s16::<1>(p1p0q0)));
            let p1s = vrshr_n_s16::<2>(vadd_s16(p2, p1p0q0));
            let p2s = vrshr_n_s16::<3>(vadd_s16(vadd_s16(vshl_n_s16::<1>(vadd_s16(p3, p2)), p2), p1p0q0));
            let p0w = vrshr_n_s16::<2>(vadd_s16(vadd_s16(vshl_n_s16::<1>(p1), p0), q1));
            let q0s = vrshr_n_s16::<3>(vadd_s16(vadd_s16(p1, q2), vshl_n_s16::<1>(p0q0q1)));
            let q1s = vrshr_n_s16::<2>(vadd_s16(q2, p0q0q1));
            let q2s = vrshr_n_s16::<3>(vadd_s16(vadd_s16(vshl_n_s16::<1>(vadd_s16(q3, q2)), q2), p0q0q1));
            let q0w = vrshr_n_s16::<2>(vadd_s16(vadd_s16(vshl_n_s16::<1>(q1), q0), p1));
            n[3] = vbsl_s16(sp, p0s, vbsl_s16(m, p0w, p0));
            n[2] = vbsl_s16(sp, p1s, p1);
            n[1] = vbsl_s16(sp, p2s, p2);
            n[4] = vbsl_s16(sq, q0s, vbsl_s16(m, q0w, q0));
            n[5] = vbsl_s16(sq, q1s, q1);
            n[6] = vbsl_s16(sq, q2s, q2);
        }
        Some(n)
    }
}

/// 8 vzoriek bez znamienka → dolná a horná štvorica ako i16.
#[inline(always)]
fn rozsir(v: uint8x8_t) -> (int16x4_t, int16x4_t) {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let w = vreinterpretq_s16_u16(vmovl_u8(v));
        (vget_low_s16(w), vget_high_s16(w))
    }
}

/// Štyri vzorky od `i` ako i16.
#[inline(always)]
fn nacitaj4(d: &[u8], i: usize) -> int16x4_t {
    let x = u32::from_ne_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
    // SAFETY: len aritmetika v registroch.
    unsafe { rozsir(vreinterpret_u8_u32(vdup_n_u32(x))).0 }
}

/// Štyri vzorky (orezané na 0 … 255) na `i`.
#[inline(always)]
fn zapis4(d: &mut [u8], i: usize, v: int16x4_t) {
    // SAFETY: len aritmetika v registroch.
    let x = unsafe { vget_lane_u32::<0>(vreinterpret_u32_u8(vqmovun_s16(vcombine_s16(v, v)))) };
    d[i..i + 4].copy_from_slice(&x.to_ne_bytes());
}

/// Úsek 4 vzoriek hrany jasu s rovnakým bS (1 … 4), bitovo ako štyri volania `odblokovanie::filtruj`. `i` = q0 prvej
/// línie. Zvislá hrana: línia k je riadok `i + k · riadok` (p3 … q3 za sebou okolo `i`); vodorovná: línia k je
/// stĺpec `i + k`, vzorky cez hranu po `riadok`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn odblokuj_jas_4(
    data: &mut [u8],
    i: usize,
    riadok: usize,
    zvisla: bool,
    bs: u8,
    alfa: i32,
    beta: i32,
    tc0: i32,
) {
    let (alfa, beta, tc0) = (alfa as i16, beta as i16, tc0 as i16);
    if zvisla {
        assert!(i >= 4 && i + 3 * riadok + 4 <= data.len(), "H.264: úsek hrany jasu mimo roviny");
        let z = data.as_ptr();
        // SAFETY: riadok k = 0 … 3 číta 8 vzoriek od i − 4 + k · riadok ≤ data.len() − 8 (assert vyššie).
        let r: [uint8x8_t; 4] = std::array::from_fn(|k| unsafe { vld1_u8(z.add(i - 4 + k * riadok)) });
        // SAFETY: len aritmetika v registroch.
        unsafe {
            // transpozícia 4 × 8: dvojice stĺpcov (p3 | q0), (p1 | q2), (p2 | q1), (p0 | q3), v každom 4 línie
            let (t0, t1) =
                (vreinterpret_u16_u8(vtrn1_u8(r[0], r[1])), vreinterpret_u16_u8(vtrn2_u8(r[0], r[1])));
            let (t2, t3) =
                (vreinterpret_u16_u8(vtrn1_u8(r[2], r[3])), vreinterpret_u16_u8(vtrn2_u8(r[2], r[3])));
            let (p3, q0) = rozsir(vreinterpret_u8_u16(vtrn1_u16(t0, t2)));
            let (p1, q2) = rozsir(vreinterpret_u8_u16(vtrn2_u16(t0, t2)));
            let (p2, q1) = rozsir(vreinterpret_u8_u16(vtrn1_u16(t1, t3)));
            let (p0, q3) = rozsir(vreinterpret_u8_u16(vtrn2_u16(t1, t3)));
            let Some([p3, p2, p1, p0, q0, q1, q2, q3]) =
                filter_jasu([p3, p2, p1, p0, q0, q1, q2, q3], bs, alfa, beta, tc0)
            else {
                return;
            };
            // späť: zúženie s nasýtením (Clip1Y) a opačná transpozícia
            let u0 = vreinterpret_u16_u8(vqmovun_s16(vcombine_s16(p3, q0)));
            let u1 = vreinterpret_u16_u8(vqmovun_s16(vcombine_s16(p1, q2)));
            let u2 = vreinterpret_u16_u8(vqmovun_s16(vcombine_s16(p2, q1)));
            let u3 = vreinterpret_u16_u8(vqmovun_s16(vcombine_s16(p0, q3)));
            let (t0, t2) = (vreinterpret_u8_u16(vtrn1_u16(u0, u1)), vreinterpret_u8_u16(vtrn2_u16(u0, u1)));
            let (t1, t3) = (vreinterpret_u8_u16(vtrn1_u16(u2, u3)), vreinterpret_u8_u16(vtrn2_u16(u2, u3)));
            let w = [vtrn1_u8(t0, t1), vtrn2_u8(t0, t1), vtrn1_u8(t2, t3), vtrn2_u8(t2, t3)];
            let c = data.as_mut_ptr();
            for (k, &w) in w.iter().enumerate() {
                // SAFETY: rovnaké miesto ako čítanie vyššie; p3 a q3 sa nemenia.
                unsafe { vst1_u8(c.add(i - 4 + k * riadok), w) };
            }
        }
    } else {
        assert!(i >= 4 * riadok && i + 3 * riadok + 4 <= data.len(), "H.264: úsek hrany jasu mimo roviny");
        // riadok j = p3 … q3 (j = 0 … 7), dráha k = stĺpec i + k
        let v: [int16x4_t; 8] = std::array::from_fn(|j| nacitaj4(data, i + j * riadok - 4 * riadok));
        let Some(n) = filter_jasu(v, bs, alfa, beta, tc0) else {
            return;
        };
        // p3 a q3 sa nemenia – zapíšu sa riadky p2 … q2
        for (j, &n) in n.iter().enumerate().take(7).skip(1) {
            zapis4(data, i + j * riadok - 4 * riadok, n);
        }
    }
}

/// Hrana farby 8 vzoriek (makroblok 4:2:0) s bS po dvojiciach vzoriek (8.7.2.3, 8.7.2.4 pre chromaEdgeFlag = 1),
/// bitovo ako osem volaní `odblokovanie::filtruj` s `farba`. `i` = q0 prvej línie; zvislá hrana – línia k je riadok
/// `i + k · riadok` (p1, p0, q0, q1 okolo `i`), vodorovná – línia k je stĺpec `i + k`, vzorky cez hranu po `riadok`.
/// `tc0` = tC0 pre bS 1 … 3 (tC = tC0 + 1).
#[allow(clippy::too_many_arguments)]
pub(crate) fn odblokuj_farbu_8(
    data: &mut [u8],
    i: usize,
    riadok: usize,
    zvisla: bool,
    bs: [u8; 4],
    alfa: i32,
    beta: i32,
    tc0: [i32; 3],
) {
    // bS a tC po dráhach (dvojice vzoriek)
    let bsl: [i16; 8] = std::array::from_fn(|k| i16::from(bs[k / 2]));
    let tcl: [i16; 8] = std::array::from_fn(|k| match bs[k / 2] {
        b @ 1..=3 => tc0[b as usize - 1] as i16 + 1,
        _ => 0,
    });
    // p1, p0, q0, q1 po dráhach
    let mut v = [[0u8; 8]; 4];
    if zvisla {
        assert!(i >= 2 && i + 7 * riadok + 2 <= data.len(), "H.264: hrana farby mimo roviny");
        for k in 0..8 {
            let r = i + k * riadok;
            (v[0][k], v[1][k], v[2][k], v[3][k]) = (data[r - 2], data[r - 1], data[r], data[r + 1]);
        }
    } else {
        assert!(i >= 2 * riadok && i + riadok + 8 <= data.len(), "H.264: hrana farby mimo roviny");
        for (j, vj) in v.iter_mut().enumerate() {
            let r = i + j * riadok - 2 * riadok;
            vj.copy_from_slice(&data[r..r + 8]);
        }
    }
    // SAFETY: načítanie z polí s 8 prvkami (v, bsl, tcl), inak len aritmetika v registroch.
    let (p0n, q0n) = unsafe {
        let w = |x: &[u8; 8]| vreinterpretq_s16_u16(vmovl_u8(vld1_u8(x.as_ptr())));
        let (p1, p0, q0, q1) = (w(&v[0]), w(&v[1]), w(&v[2]), w(&v[3]));
        let b = vld1q_s16(bsl.as_ptr());
        let tc = vld1q_s16(tcl.as_ptr());
        let (a, be) = (vdupq_n_s16(alfa as i16), vdupq_n_s16(beta as i16));
        let m = vandq_u16(
            vandq_u16(vcgtq_s16(b, vdupq_n_s16(0)), vcltq_s16(vabdq_s16(p0, q0), a)),
            vandq_u16(vcltq_s16(vabdq_s16(p1, p0), be), vcltq_s16(vabdq_s16(q1, q0), be)),
        );
        if vmaxvq_u16(m) == 0 {
            return;
        }
        let silny = vceqq_s16(b, vdupq_n_s16(4));
        // bS < 4: Δ = Clip3(−tC, tC, ((((q0 − p0) << 2) + (p1 − q1) + 4) >> 3)), tC = tC0 + 1
        let d = vrshrq_n_s16::<3>(vaddq_s16(vshlq_n_s16::<2>(vsubq_s16(q0, p0)), vsubq_s16(p1, q1)));
        let d = vmaxq_s16(vminq_s16(d, tc), vnegq_s16(tc));
        // bS 4: p0′ = (2p1 + p0 + q1 + 2) >> 2, q0′ = (2q1 + q0 + p1 + 2) >> 2
        let p0s = vrshrq_n_s16::<2>(vaddq_s16(vaddq_s16(vshlq_n_s16::<1>(p1), p0), q1));
        let q0s = vrshrq_n_s16::<2>(vaddq_s16(vaddq_s16(vshlq_n_s16::<1>(q1), q0), p1));
        let p0n = vbslq_s16(m, vbslq_s16(silny, p0s, vaddq_s16(p0, d)), p0);
        let q0n = vbslq_s16(m, vbslq_s16(silny, q0s, vsubq_s16(q0, d)), q0);
        let mut pn = [0u8; 8];
        let mut qn = [0u8; 8];
        vst1_u8(pn.as_mut_ptr(), vqmovun_s16(p0n));
        vst1_u8(qn.as_mut_ptr(), vqmovun_s16(q0n));
        (pn, qn)
    };
    if zvisla {
        for k in 0..8 {
            let r = i + k * riadok;
            (data[r - 1], data[r]) = (p0n[k], q0n[k]);
        }
    } else {
        data[i - riadok..i - riadok + 8].copy_from_slice(&p0n);
        data[i..i + 8].copy_from_slice(&q0n);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::odblokovanie::filtruj_pre_skusky as filtruj;

    /// NEON úsek sa zhoduje so štyrmi skalárnymi volaniami pre všetky bS, prahy a náhodné okolie (obe orientácie).
    #[test]
    fn neon_ako_skalarne() {
        let mut x: u32 = 777;
        let mut nahodne = |m: u32| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (x >> 16) % m
        };
        let w = 16usize;
        for kolo in 0..6000 {
            let (alfa, beta) = (nahodne(256) as i32, nahodne(19) as i32);
            let bs = 1 + nahodne(4) as u8;
            let tc0 = if bs < 4 { nahodne(26) as i32 } else { 0 };
            let zaklad = nahodne(256) as i32;
            let rozptyl = [2u32, 6, 20, 256][kolo % 4];
            let povodne: Vec<u8> = (0..w * w)
                .map(|_| (zaklad + nahodne(rozptyl) as i32 - rozptyl as i32 / 2).clamp(0, 255) as u8)
                .collect();
            for zvisla in [true, false] {
                let (mut a, mut b) = (povodne.clone(), povodne.clone());
                // q0 prvej línie: zvislá hrana v stĺpci 8 od riadka 4, vodorovná v riadku 8 od stĺpca 4
                let i = if zvisla { 4 * w + 8 } else { 8 * w + 4 };
                odblokuj_jas_4(&mut a, i, w, zvisla, bs, alfa, beta, tc0);
                for k in 0..4 {
                    let (idx, krok) = if zvisla { (i + k * w, 1) } else { (i + k, w) };
                    filtruj(&mut b, idx, krok, bs, alfa, beta, tc0);
                }
                assert_eq!(a, b, "kolo {kolo}, zvislá {zvisla}, bS {bs}, α {alfa}, β {beta}, tC0 {tc0}");
            }
        }
    }

    /// NEON hrana farby (8 vzoriek, bS po dvojiciach vrátane 0) sa zhoduje so skalárnym filtrom farby.
    #[test]
    fn neon_farba_ako_skalarne() {
        use crate::odblokovanie::filtruj_farbu_pre_skusky;
        let mut x: u32 = 4242;
        let mut nahodne = |m: u32| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (x >> 16) % m
        };
        let w = 16usize;
        for kolo in 0..6000 {
            let (alfa, beta) = (nahodne(256) as i32, nahodne(19) as i32);
            let bs: [u8; 4] = std::array::from_fn(|_| nahodne(5) as u8);
            let tc0: [i32; 3] = std::array::from_fn(|_| nahodne(26) as i32);
            let zaklad = nahodne(256) as i32;
            let rozptyl = [2u32, 6, 20, 256][kolo % 4];
            let povodne: Vec<u8> = (0..w * w)
                .map(|_| (zaklad + nahodne(rozptyl) as i32 - rozptyl as i32 / 2).clamp(0, 255) as u8)
                .collect();
            for zvisla in [true, false] {
                let (mut a, mut b) = (povodne.clone(), povodne.clone());
                let i = if zvisla { 4 * w + 8 } else { 8 * w + 4 };
                odblokuj_farbu_8(&mut a, i, w, zvisla, bs, alfa, beta, tc0);
                for k in 0..8 {
                    let bk = bs[k / 2];
                    if bk == 0 {
                        continue;
                    }
                    let t = if bk < 4 { tc0[bk as usize - 1] } else { 0 };
                    let (idx, krok) = if zvisla { (i + k * w, 1) } else { (i + k, w) };
                    filtruj_farbu_pre_skusky(&mut b, idx, krok, bk, alfa, beta, t);
                }
                assert_eq!(a, b, "kolo {kolo}, zvislá {zvisla}, bS {bs:?}, α {alfa}, β {beta}, tC0 {tc0:?}");
            }
        }
    }
}
