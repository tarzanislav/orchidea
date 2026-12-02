//! **Spätná transformácia a rekonštrukcia v NEON** (8.6.2, 8.6.4.2, 8.6.7) pre aarch64 – spoločné jadro pre
//! 8 bitov (`b8`, vzorka u8) a 10 bitov (`b16`, Main 10, vzorka u16). Koeficienty sú už spätne kvantované. Obe
//! 1D transformácie počítajú všetky polohy naraz v dráhach (SMLAL s bázou ako vektorom), stĺpce prvého stupňa sa
//! ukladajú transponovane, takže druhý stupeň číta koeficienty riadka priamo – bez transpozície. Výsledok je
//! bitovo rovnaký ako skalárny `transformacia::transformuj` (skúška nižšie na náhodných blokoch, 8 aj 10 bitov).
//!
//! Hĺbka vzorky mení len posledný krok: bdShift = 20 − BitDepth (SQRSHRN #bdShift) a Clip1 – pri 8 bitoch
//! UXTL + SQADD + SQXTUN, pri 9 … 15 bitoch SQADD a orezanie na 0 … (1 << BitDepth) − 1 (SMAX, SMIN).
//!
//! `unsafe` ako v module `neon`: načítanie a zápis cez ukazovatele, každý prístup v rozsahu rezu (SAFETY).

#![allow(unsafe_code, unused_unsafe, clippy::needless_range_loop)]

use crate::b8::transformacia::{BAZY_DCT4, BAZY_DST4, NEPARNE_8, NEPARNE_16, NEPARNE_32};
use core::arch::aarch64::*;

/// 4 bázy po 4 polohách od `b[0]`.
#[inline(always)]
fn baza4(b: &[i16]) -> int16x4_t {
    assert!(b.len() >= 4);
    // SAFETY: b má aspoň 4 prvky.
    unsafe { vld1_s16(b.as_ptr()) }
}

/// Obráti poradie 4 dráh (motýlik: poloha N − 1 − i).
#[inline(always)]
fn obrat(v: int32x4_t) -> int32x4_t {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let r = vrev64q_s32(v);
        vextq_s32::<2>(r, r)
    }
}

/// `acc[l] += b · c[l]` pre dráhy l < L (SMLAL s prvkom vektora – koeficienty L stĺpcov alebo riadkov naraz
/// v jednom vektore, bez presunu každého koeficientu z celočíselného registra).
#[inline(always)]
fn mac_l<const L: usize>(acc: &mut [int32x4_t; L], b: int16x4_t, c: int16x4_t) {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        for (l, a) in acc.iter_mut().enumerate() {
            *a = match l {
                0 => vmlal_lane_s16::<0>(*a, b, c),
                1 => vmlal_lane_s16::<1>(*a, b, c),
                2 => vmlal_lane_s16::<2>(*a, b, c),
                _ => vmlal_lane_s16::<3>(*a, b, c),
            };
        }
    }
}

/// Sú koeficienty všetkých L dráh nulové?
#[inline(always)]
fn nulove<const L: usize>(c: int16x4_t) -> bool {
    // SAFETY: len aritmetika v registroch.
    let v = unsafe { vget_lane_u64::<0>(vreinterpret_u64_s16(c)) };
    v & (u64::MAX >> (64 - 16 * L)) == 0
}

/// 1D transformácia 4 bodov s bázami `b` pre L dráh: Σ_k c(k)[l] · b[k][0 … 3] pre k < `pocet` (≥ 1).
#[inline(always)]
fn tr4<const L: usize>(b: &[[i16; 4]; 4], c: &impl Fn(usize) -> int16x4_t, pocet: usize) -> [int32x4_t; L] {
    // SAFETY: len aritmetika v registroch.
    let mut s = [unsafe { vdupq_n_s32(0) }; L];
    for k in 0..pocet.min(4) {
        mac_l(&mut s, baza4(&b[k]), c(k));
    }
    s
}

/// 1D DCT 8 bodov pre L dráh (polohy 0 … 7 vo `v[l][0]`, `v[l][1]`): párne koeficienty → DCT 4, nepárne
/// s bázami 4 · (2m + 1), motýlik ako v `transformacia` (súčty v i32 ako tam – výsledok je bitovo rovnaký).
#[inline(always)]
fn dct8<const L: usize>(c: &impl Fn(usize) -> int16x4_t, pocet: usize, v: &mut [[int32x4_t; 8]; L]) {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let e = tr4::<L>(&BAZY_DCT4, &|k| c(2 * k), pocet.div_ceil(2));
        let mut o = [vdupq_n_s32(0); L];
        for m in 0..pocet / 2 {
            mac_l(&mut o, baza4(&NEPARNE_8[m]), c(2 * m + 1));
        }
        for l in 0..L {
            v[l][0] = vaddq_s32(e[l], o[l]);
            v[l][1] = obrat(vsubq_s32(e[l], o[l]));
        }
    }
}

/// 1D DCT 16 bodov pre L dráh (`v[l][0 … 3]`); nulové nepárne koeficienty (všetkých dráh) sa preskočia.
#[inline(always)]
fn dct16<const L: usize>(c: &impl Fn(usize) -> int16x4_t, pocet: usize, v: &mut [[int32x4_t; 8]; L]) {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let mut e = [[vdupq_n_s32(0); 8]; L];
        dct8::<L>(&|k| c(2 * k), pocet.div_ceil(2), &mut e);
        let (mut o0, mut o1) = ([vdupq_n_s32(0); L], [vdupq_n_s32(0); L]);
        for m in 0..pocet / 2 {
            let k = c(2 * m + 1);
            if !nulove::<L>(k) {
                mac_l(&mut o0, baza4(&NEPARNE_16[m][0..]), k);
                mac_l(&mut o1, baza4(&NEPARNE_16[m][4..]), k);
            }
        }
        for l in 0..L {
            v[l][0] = vaddq_s32(e[l][0], o0[l]);
            v[l][1] = vaddq_s32(e[l][1], o1[l]);
            v[l][2] = obrat(vsubq_s32(e[l][1], o1[l]));
            v[l][3] = obrat(vsubq_s32(e[l][0], o0[l]));
        }
    }
}

/// 1D DCT 32 bodov pre L dráh (`v[l][0 … 7]`); nulové nepárne koeficienty (všetkých dráh) sa preskočia.
#[inline(always)]
fn dct32<const L: usize>(c: &impl Fn(usize) -> int16x4_t, pocet: usize, v: &mut [[int32x4_t; 8]; L]) {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let mut e = [[vdupq_n_s32(0); 8]; L];
        dct16::<L>(&|k| c(2 * k), pocet.div_ceil(2), &mut e);
        let mut o = [[vdupq_n_s32(0); L]; 4];
        for m in 0..pocet / 2 {
            let k = c(2 * m + 1);
            if !nulove::<L>(k) {
                for (j, oj) in o.iter_mut().enumerate() {
                    mac_l(oj, baza4(&NEPARNE_32[m][4 * j..]), k);
                }
            }
        }
        for l in 0..L {
            for j in 0..4 {
                v[l][j] = vaddq_s32(e[l][j], o[j][l]);
                v[l][7 - j] = obrat(vsubq_s32(e[l][j], o[j][l]));
            }
        }
    }
}

/// 1D transformácia N bodov (DST len pre N = 4) pre L dráh do `v[l][0 … N/4 − 1]`.
#[inline(always)]
fn tr_1d<const N: usize, const L: usize>(
    dst: bool,
    c: &impl Fn(usize) -> int16x4_t,
    pocet: usize,
    v: &mut [[int32x4_t; 8]; L],
) {
    match N {
        4 => {
            let s = tr4::<L>(if dst { &BAZY_DST4 } else { &BAZY_DCT4 }, c, pocet);
            for l in 0..L {
                v[l][0] = s[l];
            }
        }
        8 => dct8::<L>(c, pocet, v),
        16 => dct16::<L>(c, pocet, v),
        _ => dct32::<L>(c, pocet, v),
    }
}

/// L susedných i16 od `z[0]` ako dráhy vektora (ostatné dráhy 0); `z` má aspoň L prvkov.
#[inline(always)]
fn nacitaj_l<const L: usize>(z: &[i16]) -> int16x4_t {
    assert!(z.len() >= L);
    // SAFETY: z má aspoň L prvkov; pri L < 4 sa číta len L prvkov.
    unsafe {
        match L {
            4 => vld1_s16(z.as_ptr()),
            2 => vld1_lane_s16::<1>(z.as_ptr().add(1), vld1_lane_s16::<0>(z.as_ptr(), vdup_n_s16(0))),
            _ => vld1_lane_s16::<0>(z.as_ptr(), vdup_n_s16(0)),
        }
    }
}

/// Rezíduá riadka z výsledku 2. stupňa: (r + 2^(P − 1)) >> P, P = bdShift = 20 − BitDepth – SQRSHRN #P. Pri
/// 8 bitoch je skutočná hodnota v i16 (|r| ≤ 32 · 90 · 32 767 >> 12); pri väčšej hĺbke môže presiahnuť i16, ale
/// nasýtenie na ±32 767 výsledok Clip1 nezmení – predikcia je 0 … 2^15 − 1 a Clip1 oreže na 0 … max ≤ 32 767.
#[inline(always)]
fn rezidua_riadka<const N: usize, const P: i32>(v: &[int32x4_t; 8]) -> [int16x4_t; 8] {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let mut r = [vdup_n_s16(0); 8];
        for j in 0..N / 4 {
            r[j] = vqrshrn_n_s32::<P>(v[j]);
        }
        r
    }
}

/// Typ vzorky, ku ktorej jadro pripočíta rezíduá: u8 (8 bitov) alebo u16 (9 … 15 bitov).
pub(crate) trait VzorkaTb: Copy {
    /// Clip1(predikcia + rezíduum) pre N vzoriek riadka (8.6.7); `max` = (1 << BitDepth) − 1.
    fn pripocitaj<const N: usize>(riadok: &mut [Self], r: &[int16x4_t; 8], max: i16);
}

impl VzorkaTb for u8 {
    /// UXTL, SQADD, SQXTUN (orezanie na 0 … 255 je nasýtenie zúženia, `max` sa nepoužije).
    #[inline(always)]
    fn pripocitaj<const N: usize>(riadok: &mut [u8], r: &[int16x4_t; 8], _max: i16) {
        // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
        unsafe {
            assert!(riadok.len() >= N);
            if N == 4 {
                // 4 vzorky cez dočasné pole (riadok môže mať len 4 bajty)
                let mut t = [0u8; 8];
                t[..4].copy_from_slice(&riadok[..4]);
                // SAFETY: t má 8 bajtov.
                let p = unsafe { vld1_u8(t.as_ptr()) };
                let s = vqaddq_s16(vreinterpretq_s16_u16(vmovl_u8(p)), vcombine_s16(r[0], r[0]));
                // SAFETY: t má 8 bajtov.
                unsafe { vst1_u8(t.as_mut_ptr(), vqmovun_s16(s)) };
                riadok[..4].copy_from_slice(&t[..4]);
                return;
            }
            for j in (0..N / 4).step_by(2) {
                // SAFETY: 4j + 8 ≤ N ≤ riadok.len().
                let p = unsafe { vld1_u8(riadok.as_ptr().add(4 * j)) };
                let s = vqaddq_s16(vreinterpretq_s16_u16(vmovl_u8(p)), vcombine_s16(r[j], r[j + 1]));
                // SAFETY: ako vyššie.
                unsafe { vst1_u8(riadok.as_mut_ptr().add(4 * j), vqmovun_s16(s)) };
            }
        }
    }
}

impl VzorkaTb for u16 {
    /// SQADD so vzorkou ako i16 (vzorka ≤ max ≤ 32 767) a orezanie SMAX 0, SMIN max. Nasýtenie súčtu na 32 767
    /// výsledok nemení – presný súčet nad 32 767 by Clip1 aj tak orezal na max; pod −32 768 súčet nejde.
    #[inline(always)]
    fn pripocitaj<const N: usize>(riadok: &mut [u16], r: &[int16x4_t; 8], max: i16) {
        // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
        unsafe {
            assert!(riadok.len() >= N && max > 0);
            if N == 4 {
                // SAFETY: riadok má aspoň 4 vzorky.
                let p = unsafe { vreinterpret_s16_u16(vld1_u16(riadok.as_ptr())) };
                let s = vmin_s16(vmax_s16(vqadd_s16(p, r[0]), vdup_n_s16(0)), vdup_n_s16(max));
                // SAFETY: ako vyššie.
                unsafe { vst1_u16(riadok.as_mut_ptr(), vreinterpret_u16_s16(s)) };
                return;
            }
            let (nula, m) = (vdupq_n_s16(0), vdupq_n_s16(max));
            for j in (0..N / 4).step_by(2) {
                // SAFETY: 4j + 8 ≤ N ≤ riadok.len().
                let p = unsafe { vreinterpretq_s16_u16(vld1q_u16(riadok.as_ptr().add(4 * j))) };
                let s = vminq_s16(vmaxq_s16(vqaddq_s16(p, vcombine_s16(r[j], r[j + 1])), nula), m);
                // SAFETY: ako vyššie.
                unsafe { vst1q_u16(riadok.as_mut_ptr().add(4 * j), vreinterpretq_u16_s16(s)) };
            }
        }
    }
}

/// Blok N × N; L stĺpcov (1. stupeň) a L riadkov (2. stupeň) naraz – pri N = 32 dva (registre: 2 × 8 výsledkov
/// + 4 × 2 nepárnych súčtov). P = bdShift.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn rekonstruuj_n<const N: usize, const L: usize, const P: i32, V: VzorkaTb>(
    d: &[i16],
    dst: bool,
    max_x: usize,
    max_y: usize,
    ciel: &mut [V],
    krok: usize,
    max: i16,
) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        assert!(d.len() >= N * N && max_x < N && max_y < N && ciel.len() >= (N - 1) * krok + N);
        assert!(N.is_multiple_of(L));
        if !dst && max_y == 0 {
            // len prvý riadok koeficientov: všetky riadky g sú rovnaké, g[x] = Clip3((64 · d[x] + 64) >> 7),
            // teda aj rezíduá všetkých riadkov
            let g = |k: usize| vdup_n_s16(((64 * i32::from(d[k]) + 64) >> 7).clamp(-32768, 32767) as i16);
            let mut v = [[vdupq_n_s32(0); 8]; 1];
            tr_1d::<N, 1>(false, &g, max_x + 1, &mut v);
            let r = rezidua_riadka::<N, P>(&v[0]);
            for y in 0..N {
                V::pripocitaj::<N>(&mut ciel[y * krok..], &r, max);
            }
            return;
        }
        let mut v = [[vdupq_n_s32(0); 8]; L];
        // 1. stupeň: stĺpce x0 … x0 + L − 1 (koeficient k = d[k · N + x0 …] – L dráh jedným načítaním),
        // (e + 64) >> 7 s orezaním (SQRSHRN #7), uložené transponovane: gt[x][y]; stĺpce za max_x v poslednej
        // skupine majú nulové koeficienty (g = 0), druhý stupeň ich nečíta
        let mut gt = [[0i16; N]; N];
        for x0 in (0..=max_x).step_by(L) {
            tr_1d::<N, L>(dst, &|k| nacitaj_l::<L>(&d[k * N + x0..]), max_y + 1, &mut v);
            for l in 0..L {
                for j in 0..N / 4 {
                    let ciel_g = &mut gt[x0 + l][4 * j..4 * j + 4];
                    // SAFETY: ciel_g má 4 prvky.
                    unsafe { vst1_s16(ciel_g.as_mut_ptr(), vqrshrn_n_s32::<7>(v[l][j])) };
                }
            }
        }
        // 2. stupeň: riadky y0 … y0 + L − 1 (koeficient k = gt[k][y0 …], k ≤ max_x) a pripočítanie k predikcii
        for y0 in (0..N).step_by(L) {
            tr_1d::<N, L>(dst, &|k| nacitaj_l::<L>(&gt[k][y0..]), max_x + 1, &mut v);
            for l in 0..L {
                V::pripocitaj::<N>(&mut ciel[(y0 + l) * krok..], &rezidua_riadka::<N, P>(&v[l]), max);
            }
        }
    }
}

/// Spätná transformácia už spätne kvantovaných koeficientov `d` (raster 2^`log2_n` × 2^`log2_n`, nenulové len
/// v 0 … `max_x` × 0 … `max_y`; DST len pre 4 × 4) a pripočítanie rezíduí k predikcii v `ciel` (riadok y od
/// `ciel[y · krok]`) s Clip1 na 0 … `max`. `P` = bdShift = 20 − BitDepth (8 bitov 12, 10 bitov 10).
#[allow(clippy::too_many_arguments)]
pub(crate) fn rekonstruuj_tb<V: VzorkaTb, const P: i32>(
    d: &[i16],
    log2_n: u32,
    dst: bool,
    max_x: usize,
    max_y: usize,
    ciel: &mut [V],
    krok: usize,
    max: i16,
) {
    match log2_n {
        2 => rekonstruuj_n::<4, 4, P, V>(d, dst, max_x, max_y, ciel, krok, max),
        3 => rekonstruuj_n::<8, 4, P, V>(d, false, max_x, max_y, ciel, krok, max),
        4 => rekonstruuj_n::<16, 4, P, V>(d, false, max_x, max_y, ciel, krok, max),
        _ => rekonstruuj_n::<32, 2, P, V>(d, false, max_x, max_y, ciel, krok, max),
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use orchidea_jadro::nahoda::Nahoda;

    /// Náhodný blok koeficientov (často riedky, niekedy plný a s krajnými hodnotami) ako v skúške `neon`.
    fn blok(n: &mut Nahoda, log2_n: u32) -> (Vec<i16>, usize, usize, bool) {
        let velkost = 1usize << log2_n;
        let dst = log2_n == 2 && n.dalsie() & 1 == 0;
        let max_x = (n.dalsie() as usize % velkost) >> (n.dalsie() % 3);
        let max_y = if n.dalsie().is_multiple_of(4) {
            0
        } else {
            (n.dalsie() as usize % velkost) >> (n.dalsie() % 3)
        };
        let mut d = vec![0i16; velkost * velkost];
        let druh = n.dalsie() % 4;
        for y in 0..=max_y {
            for x in 0..=max_x {
                let h = n.dalsie();
                d[y * velkost + x] = match druh {
                    0 => [i16::MIN, i16::MAX, 0, -1][(h % 4) as usize],
                    1 if !h.is_multiple_of(3) => 0,
                    _ => ((h % 2001) as i32 - 1000) as i16,
                };
            }
        }
        (d, max_x, max_y, dst)
    }

    /// 10 bitov (u16, bdShift 10, Clip1 0 … 1023) proti skalárnemu `transformacia::transformuj`.
    #[test]
    fn desat_bitov_rovnako_ako_skalarne() {
        use crate::b8::transformacia::transformuj_skalarne;
        let mut n = Nahoda::zo_semienka(0x51d0_2c47);
        for pokus in 0..60_000 {
            let log2_n = 2 + (pokus % 4) as u32;
            let velkost = 1usize << log2_n;
            let (d, max_x, max_y, dst) = blok(&mut n, log2_n);
            let krok = velkost + (n.dalsie() % 5) as usize;
            let pred: Vec<u16> =
                (0..(velkost - 1) * krok + velkost).map(|_| (n.dalsie() % 1024) as u16).collect();
            let (mut a, mut b) = (pred.clone(), pred);
            rekonstruuj_tb::<u16, 10>(&d, log2_n, dst, max_x, max_y, &mut a, krok, 1023);
            transformuj_skalarne(&d, log2_n, dst, max_x, max_y, 10, |y, rez| {
                for (v, &r) in b[y * krok..y * krok + rez.len()].iter_mut().zip(rez) {
                    *v = (i32::from(*v) + r).clamp(0, 1023) as u16;
                }
            });
            assert_eq!(a, b, "N={velkost} dst={dst} max=({max_x}, {max_y}) pokus {pokus}");
        }
    }
}
