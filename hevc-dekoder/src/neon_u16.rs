//! **Ručné NEON pre vzorky u16** (`b16`: Main 10, aj 9 … 12 bitov) na aarch64 – jadrá interpolácie (8.5.3.3.3),
//! predvoleného váženia (8.5.3.3.4.2) a SAO (8.7.3, hranový a pásmový posun). Každé jadro počíta **bitovo to isté** ako skalárny vzor
//! v `interpolacia` (súčet v i32, `>>` na i32, skrátenie `as i16`); skúška nižšie ho porovnáva so skalárnou
//! kópiou na náhodných dátach, v CI ešte skúšobné toky Main 10 (MD5 každého obrazu).
//!
//! Prvý stupeň filtra pri 10 bitoch: súčet Σ c · x (x ≤ 1023) leží v −16 368 … 81 840, do i16 sa nezmestí
//! (preto nejde 8-bitová cesta modulo 2^16). Vzorka ≤ 2^15 − 1 je platné i16, takže SMLAL i16 · i16 → i32 bez
//! rozširovania vzoriek (automatická vektorizácia robila UXTL + MLA na 32 bitoch – dvakrát toľko inštrukcií),
//! potom SSHL zápornou hodnotou (aritmetický posun vpravo ako `>>` na i32) a XTN (skrátenie ako `as i16`).
//!
//! `unsafe` ako v module `neon`: načítanie a zápis cez ukazovatele, každý prístup v rozsahu rezu (SAFETY).

#![allow(unsafe_code, unused_unsafe, clippy::needless_range_loop)]

use core::arch::aarch64::*;

/// 8 vzoriek od `zdroj[i]` ako i16; ak ich v reze nie je 8, chýbajúce sú 0 (ovplyvnia len dráhy za koncom
/// výstupu, ktoré sa nezapíšu).
#[inline(always)]
fn nacitaj8(zdroj: &[u16], i: usize) -> int16x8_t {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        if i + 8 <= zdroj.len() {
            // SAFETY: i + 8 ≤ zdroj.len().
            unsafe { vreinterpretq_s16_u16(vld1q_u16(zdroj.as_ptr().add(i))) }
        } else {
            let mut t = [0u16; 8];
            let zvysok = zdroj.get(i..).unwrap_or(&[]);
            let n = zvysok.len().min(8);
            t[..n].copy_from_slice(&zvysok[..n]);
            // SAFETY: t má 8 prvkov.
            unsafe { vreinterpretq_s16_u16(vld1q_u16(t.as_ptr())) }
        }
    }
}

/// Súčty vodorovného filtra N bodov pre 8 dráh (dráha j = Σ_k koef[k] · v[j + k], v = `a` ‖ `b`) v i32 –
/// dolné a horné 4 dráhy.
#[inline(always)]
fn vodorovne_drahy<const N: usize>(a: int16x8_t, b: int16x8_t, koef: &[i16; N]) -> (int32x4_t, int32x4_t) {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let mut lo = vmull_n_s16(vget_low_s16(a), koef[0]);
        let mut hi = vmull_high_n_s16(a, koef[0]);
        macro_rules! bod {
            ($k:literal) => {
                if $k < N {
                    let x = vextq_s16::<$k>(a, b);
                    lo = vmlal_n_s16(lo, vget_low_s16(x), koef[$k % N]);
                    hi = vmlal_high_n_s16(hi, x, koef[$k % N]);
                }
            };
        }
        bod!(1);
        bod!(2);
        bod!(3);
        bod!(4);
        bod!(5);
        bod!(6);
        bod!(7);
        (lo, hi)
    }
}

/// (s >> shift) − odcitaj, skrátené na i16 (`sh` = −shift).
#[inline(always)]
fn posun_odcitaj(s: int32x4_t, sh: int32x4_t, od: int32x4_t) -> int16x4_t {
    // SAFETY: len aritmetika v registroch.
    unsafe { vmovn_s32(vsubq_s32(vshlq_s32(s, sh), od)) }
}

/// Vodorovný filter N bodov (N = 4 alebo 8): `ciel[i] = ((Σ_k koef[k] · zdroj[i + k]) >> shift1) − odcitaj`
/// (ako `interpolacia::riadok_vodorovne` pri shift1 > 0). Po 8 vzorkách, zvyšok 4 vektorom, menej skalárne.
/// `zdroj` môže byť dlhší ako w + N − 1 (zvyšok roviny) – číta sa priamo.
pub(crate) fn vodorovne<const N: usize>(
    zdroj: &[u16],
    koef: &[i16; N],
    ciel: &mut [i16],
    shift1: u32,
    odcitaj: i32,
) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(N <= 8 && zdroj.len() >= w + N - 1 && shift1 < 32, "HEVC: krátky riadok zdroja");
        let (sh, od) = (vdupq_n_s32(-(shift1 as i32)), vdupq_n_s32(odcitaj));
        let mut i = 0;
        while i + 4 <= w {
            let (lo, hi) = vodorovne_drahy(nacitaj8(zdroj, i), nacitaj8(zdroj, i + 8), koef);
            let lo = posun_odcitaj(lo, sh, od);
            if i + 8 <= w {
                // SAFETY: i + 8 ≤ w = ciel.len().
                unsafe { vst1q_s16(ciel.as_mut_ptr().add(i), vcombine_s16(lo, posun_odcitaj(hi, sh, od))) };
                i += 8;
            } else {
                // SAFETY: i + 4 ≤ w = ciel.len() – zapíšu sa 4 hodnoty.
                unsafe { vst1_s16(ciel.as_mut_ptr().add(i), lo) };
                i += 4;
            }
        }
        if i < w {
            vodorovne_skalarne(&zdroj[i..], koef, &mut ciel[i..], shift1, odcitaj);
        }
    }
}

/// Zvislý filter N bodov zo vzoriek: `ciel[i] = ((Σ_k koef[k] · riadky[k][i]) >> shift1) − odcitaj` (ako
/// `interpolacia::riadok_zvislo` pri shift1 > 0); zvyšok 4 vzoriek vektorom, menej skalárne.
pub(crate) fn zvislo<const N: usize>(
    riadky: &[&[u16]; N],
    koef: &[i16; N],
    ciel: &mut [i16],
    shift1: u32,
    odcitaj: i32,
) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(riadky.iter().all(|r| r.len() >= w) && shift1 < 32, "HEVC: krátky riadok zdroja");
        let (sh, od) = (vdupq_n_s32(-(shift1 as i32)), vdupq_n_s32(odcitaj));
        let mut i = 0;
        while i + 8 <= w {
            let (mut lo, mut hi) = (vdupq_n_s32(0), vdupq_n_s32(0));
            for k in 0..N {
                // SAFETY: i + 8 ≤ w ≤ riadky[k].len().
                let v = unsafe { vreinterpretq_s16_u16(vld1q_u16(riadky[k].as_ptr().add(i))) };
                lo = vmlal_n_s16(lo, vget_low_s16(v), koef[k]);
                hi = vmlal_high_n_s16(hi, v, koef[k]);
            }
            let v = vcombine_s16(posun_odcitaj(lo, sh, od), posun_odcitaj(hi, sh, od));
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1q_s16(ciel.as_mut_ptr().add(i), v) };
            i += 8;
        }
        if i + 4 <= w {
            let mut lo = vdupq_n_s32(0);
            for k in 0..N {
                // SAFETY: i + 4 ≤ w ≤ riadky[k].len() – načítajú sa 4 vzorky.
                let v = unsafe { vreinterpret_s16_u16(vld1_u16(riadky[k].as_ptr().add(i))) };
                lo = vmlal_n_s16(lo, v, koef[k]);
            }
            // SAFETY: i + 4 ≤ w = ciel.len() – zapíšu sa 4 hodnoty.
            unsafe { vst1_s16(ciel.as_mut_ptr().add(i), posun_odcitaj(lo, sh, od)) };
            i += 4;
        }
        if i < w {
            let zvysok: [&[u16]; N] = std::array::from_fn(|k| &riadky[k][i..]);
            zvislo_skalarne(&zvysok, koef, &mut ciel[i..], shift1, odcitaj);
        }
    }
}

/// Celočíselná poloha: `ciel[i] = (zdroj[i] << shift3) − 8192` skrátené na i16 (ako
/// `interpolacia::riadok_cely`; v i16 modulo 2^16 je to to isté, vzorka je platné i16).
pub(crate) fn cely(zdroj: &[u16], ciel: &mut [i16], shift3: u32) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(zdroj.len() >= w && shift3 < 16, "HEVC: krátky riadok zdroja");
        let (sh, posun) = (vdupq_n_s16(shift3 as i16), vdupq_n_s16(8192));
        let mut i = 0;
        while i + 8 <= w {
            // SAFETY: i + 8 ≤ w ≤ zdroj.len().
            let v = unsafe { vreinterpretq_s16_u16(vld1q_u16(zdroj.as_ptr().add(i))) };
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1q_s16(ciel.as_mut_ptr().add(i), vsubq_s16(vshlq_s16(v, sh), posun)) };
            i += 8;
        }
        for (c, &v) in ciel[i..].iter_mut().zip(&zdroj[i..w]) {
            *c = ((i32::from(v) << shift3) - 8192) as i16;
        }
    }
}

/// Clip3(0, max, x) pre 8 dráh i32 → u16 (SMAX, SMIN, XTN).
#[inline(always)]
fn na_vzorky(lo: int32x4_t, hi: int32x4_t, max: int32x4_t) -> uint16x8_t {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let nula = vdupq_n_s32(0);
        let lo = vreinterpretq_u32_s32(vminq_s32(vmaxq_s32(lo, nula), max));
        let hi = vreinterpretq_u32_s32(vminq_s32(vmaxq_s32(hi, nula), max));
        vcombine_u16(vmovn_u32(lo), vmovn_u32(hi))
    }
}

/// Predvolené váženie jednej referencie: `ciel[i] = Clip3(0, max, (pred[i] + pridaj) >> shift)`.
pub(crate) fn predvolene_jedna(pred: &[i16], ciel: &mut [u16], pridaj: i32, shift: u32, max: i32) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(pred.len() >= w && shift < 32 && (0..=i32::from(u16::MAX)).contains(&max));
        let (pr, sh, m) = (vdupq_n_s32(pridaj), vdupq_n_s32(-(shift as i32)), vdupq_n_s32(max));
        let mut i = 0;
        while i + 8 <= w {
            // SAFETY: i + 8 ≤ w ≤ pred.len().
            let a = unsafe { vld1q_s16(pred.as_ptr().add(i)) };
            let lo = vshlq_s32(vaddq_s32(vmovl_s16(vget_low_s16(a)), pr), sh);
            let hi = vshlq_s32(vaddq_s32(vmovl_high_s16(a), pr), sh);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1q_u16(ciel.as_mut_ptr().add(i), na_vzorky(lo, hi, m)) };
            i += 8;
        }
        if i + 4 <= w {
            // SAFETY: i + 4 ≤ w ≤ pred.len() – načítajú sa 4 hodnoty.
            let a = unsafe { vld1_s16(pred.as_ptr().add(i)) };
            let lo = vshlq_s32(vaddq_s32(vmovl_s16(a), pr), sh);
            // SAFETY: i + 4 ≤ w = ciel.len() – zapíšu sa 4 vzorky.
            unsafe { vst1_u16(ciel.as_mut_ptr().add(i), vget_low_u16(na_vzorky(lo, lo, m))) };
            i += 4;
        }
        for (c, &p) in ciel[i..].iter_mut().zip(&pred[i..w]) {
            *c = ((i32::from(p) + pridaj) >> shift).clamp(0, max) as u16;
        }
    }
}

/// Predvolené váženie dvoch referencií: `ciel[i] = Clip3(0, max, (pred0[i] + pred1[i] + pridaj) >> shift)`.
pub(crate) fn predvolene_dve(
    pred0: &[i16],
    pred1: &[i16],
    ciel: &mut [u16],
    pridaj: i32,
    shift: u32,
    max: i32,
) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(
            pred0.len() >= w && pred1.len() >= w && shift < 32 && (0..=i32::from(u16::MAX)).contains(&max)
        );
        let (pr, sh, m) = (vdupq_n_s32(pridaj), vdupq_n_s32(-(shift as i32)), vdupq_n_s32(max));
        let mut i = 0;
        while i + 8 <= w {
            // SAFETY: i + 8 ≤ w ≤ pred0.len(), pred1.len().
            let (a, b) = unsafe { (vld1q_s16(pred0.as_ptr().add(i)), vld1q_s16(pred1.as_ptr().add(i))) };
            let lo = vshlq_s32(vaddq_s32(vaddl_s16(vget_low_s16(a), vget_low_s16(b)), pr), sh);
            let hi = vshlq_s32(vaddq_s32(vaddl_high_s16(a, b), pr), sh);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1q_u16(ciel.as_mut_ptr().add(i), na_vzorky(lo, hi, m)) };
            i += 8;
        }
        if i + 4 <= w {
            // SAFETY: i + 4 ≤ w ≤ pred0.len(), pred1.len() – načítajú sa 4 hodnoty.
            let (a, b) = unsafe { (vld1_s16(pred0.as_ptr().add(i)), vld1_s16(pred1.as_ptr().add(i))) };
            let lo = vshlq_s32(vaddq_s32(vaddl_s16(a, b), pr), sh);
            // SAFETY: i + 4 ≤ w = ciel.len() – zapíšu sa 4 vzorky.
            unsafe { vst1_u16(ciel.as_mut_ptr().add(i), vget_low_u16(na_vzorky(lo, lo, m))) };
            i += 4;
        }
        for ((c, &a), &b) in ciel[i..].iter_mut().zip(&pred0[i..w]).zip(&pred1[i..w]) {
            *c = ((i32::from(a) + i32::from(b) + pridaj) >> shift).clamp(0, max) as u16;
        }
    }
}

/// Clip3(0, max, c + posun) pre 8 vzoriek u16 (`c` ≤ max ≤ 2^15 − 1, posun i8 rozšírený na i16 – súčet bez
/// pretečenia, teda ako `saturating_add` v skalárnej ceste).
#[inline(always)]
fn pripocitaj_posun(c: uint16x8_t, posun: int8x8_t, max: int16x8_t) -> uint16x8_t {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let s = vaddq_s16(vreinterpretq_s16_u16(c), vmovl_s8(posun));
        vreinterpretq_u16_s16(vminq_s16(vmaxq_s16(s, vdupq_n_s16(0)), max))
    }
}

/// SAO hranový posun úseku riadka (ako `sao::hrana_riadok`): edgeIdx − 2 = Sign(c − a) + Sign(c − b), posun
/// `t[edgeIdx]` tabuľkou v registri (TBL), Clip3(0, max). Spracuje začiatok po 8 vzorkách a vráti ich počet
/// (zvyšok dopočíta volajúci); pri posune mimo i8 alebo `max` mimo 1 … 2^15 − 1 vráti 0.
pub(crate) fn sao_hrana(
    ciel: &mut [u16],
    stred: &[u16],
    a: &[u16],
    b: &[u16],
    t: [i16; 5],
    max: i16,
) -> usize {
    if max <= 0 || t.iter().any(|&p| i8::try_from(p).is_err()) {
        return 0;
    }
    let n = ciel.len();
    assert!(stred.len() >= n && a.len() >= n && b.len() >= n, "HEVC: krátky riadok SAO");
    let mut tab = [0i8; 16];
    for (d, &p) in tab.iter_mut().zip(&t) {
        *d = p as i8;
    }
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        // SAFETY: tab má 16 bajtov.
        let tab = unsafe { vld1q_s8(tab.as_ptr()) };
        let (m, dva) = (vdupq_n_s16(max), vdupq_n_u16(2));
        let (zs, za, zb, zc) = (stred.as_ptr(), a.as_ptr(), b.as_ptr(), ciel.as_mut_ptr());
        let mut i = 0;
        while i + 8 <= n {
            // SAFETY: i + 8 ≤ n ≤ dĺžka každého rezu (assert vyššie).
            let (c, va, vb) = unsafe { (vld1q_u16(zs.add(i)), vld1q_u16(za.add(i)), vld1q_u16(zb.add(i))) };
            // Sign(c − x) = [c > x] − [c < x]; maska porovnania je −1 (0xFFFF), preto (x > c) − (c > x)
            let sa = vsubq_u16(vcgtq_u16(va, c), vcgtq_u16(c, va));
            let sb = vsubq_u16(vcgtq_u16(vb, c), vcgtq_u16(c, vb));
            let posun = vqtbl1_s8(tab, vmovn_u16(vaddq_u16(vaddq_u16(sa, sb), dva)));
            // SAFETY: i + 8 ≤ n = ciel.len().
            unsafe { vst1q_u16(zc.add(i), pripocitaj_posun(c, posun, m)) };
            i += 8;
        }
        i
    }
}

/// SAO pásmový posun úseku riadka (ako `sao::pasmo_riadok`): pásmo p = c >> `posun_pasma` má posun
/// `posuny[k]` pre k = (p − `pasmo`) & 31 < 4, inak 0 (tabuľka 32 pásiem v registroch, TBL); Clip3(0, max).
/// Spracuje začiatok po 8 vzorkách a vráti ich počet; pri posune mimo i8 alebo `max` mimo 1 … 2^15 − 1 vráti 0.
pub(crate) fn sao_pasmo(
    ciel: &mut [u16],
    stred: &[u16],
    posuny: [i16; 4],
    pasmo: u16,
    posun_pasma: u32,
    max: i16,
) -> usize {
    if max <= 0 || posun_pasma >= 16 || posuny.iter().any(|&p| i8::try_from(p).is_err()) {
        return 0;
    }
    let n = ciel.len();
    assert!(stred.len() >= n, "HEVC: krátky riadok SAO");
    // bandTable: posun pre každé z 32 pásiem; index (p − pasmo) & 31 = k ⇔ tab[p & 31]
    let mut tab = [0i8; 32];
    for (k, &p) in posuny.iter().enumerate() {
        tab[(k + usize::from(pasmo)) & 31] = p as i8;
    }
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        // SAFETY: tab má 32 bajtov.
        let tab = unsafe { int8x16x2_t(vld1q_s8(tab.as_ptr()), vld1q_s8(tab.as_ptr().add(16))) };
        let (m, sh, maska) = (vdupq_n_s16(max), vdupq_n_s16(-(posun_pasma as i16)), vdupq_n_u16(31));
        let (zs, zc) = (stred.as_ptr(), ciel.as_mut_ptr());
        let mut i = 0;
        while i + 8 <= n {
            // SAFETY: i + 8 ≤ n ≤ stred.len().
            let c = unsafe { vld1q_u16(zs.add(i)) };
            let p = vandq_u16(vshlq_u16(c, sh), maska);
            let posun = vqtbl2_s8(tab, vmovn_u16(p));
            // SAFETY: i + 8 ≤ n = ciel.len().
            unsafe { vst1q_u16(zc.add(i), pripocitaj_posun(c, posun, m)) };
            i += 8;
        }
        i
    }
}

/// Skalárny vzor [`vodorovne`] (zvyšok riadka, skúška) – vzorec `interpolacia::riadok_vodorovne`.
fn vodorovne_skalarne<const N: usize>(
    zdroj: &[u16],
    koef: &[i16; N],
    ciel: &mut [i16],
    shift1: u32,
    odcitaj: i32,
) {
    for i in 0..ciel.len() {
        let s: i32 = (0..N).map(|k| i32::from(koef[k]) * i32::from(zdroj[i + k])).sum();
        ciel[i] = ((s >> shift1) - odcitaj) as i16;
    }
}

/// Skalárny vzor [`zvislo`] – vzorec `interpolacia::riadok_zvislo`.
fn zvislo_skalarne<const N: usize>(
    riadky: &[&[u16]; N],
    koef: &[i16; N],
    ciel: &mut [i16],
    shift1: u32,
    odcitaj: i32,
) {
    for i in 0..ciel.len() {
        let s: i32 = (0..N).map(|k| i32::from(koef[k]) * i32::from(riadky[k][i])).sum();
        ciel[i] = ((s >> shift1) - odcitaj) as i16;
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use orchidea_jadro::nahoda::Nahoda;

    const JAS: [[i16; 8]; 3] =
        [[-1, 4, -10, 58, 17, -5, 1, 0], [-1, 4, -11, 40, 40, -11, 4, -1], [0, 1, -5, 17, 58, -10, 4, -1]];
    const FARBA: [[i16; 4]; 7] = [
        [-2, 58, 10, -2],
        [-4, 54, 16, -2],
        [-6, 46, 28, -4],
        [-4, 36, 36, -4],
        [-4, 28, 46, -6],
        [-2, 16, 54, -4],
        [-2, 10, 58, -2],
    ];
    const SIRKY: [usize; 12] = [1, 2, 4, 6, 8, 12, 16, 24, 32, 48, 64, 7];

    fn vzorky(n: &mut Nahoda, dlzka: usize, bity: u32) -> Vec<u16> {
        (0..dlzka).map(|_| (n.dalsie() % (1 << bity)) as u16).collect()
    }

    fn skus_filter<const N: usize>(n: &mut Nahoda, koef: &[i16; N]) {
        for bity in 9..=12u32 {
            let shift1 = (bity - 8).min(4);
            for w in SIRKY {
                for odcitaj in [0, 8192] {
                    // vodorovne: zdroj presne w + N − 1 aj dlhší (zvyšok roviny)
                    let dlzka = w + N - 1 + (n.dalsie() % 9) as usize;
                    let z = vzorky(n, dlzka, bity);
                    let (mut a, mut b) = (vec![0i16; w], vec![0i16; w]);
                    vodorovne(&z, koef, &mut a, shift1, odcitaj);
                    vodorovne_skalarne(&z, koef, &mut b, shift1, odcitaj);
                    assert_eq!(a, b, "vodorovne N={N} w={w} bity={bity}");
                    // zvislo: riadky presne w aj dlhšie
                    let riadky: Vec<Vec<u16>> = (0..N)
                        .map(|_| {
                            let dlzka = w + (n.dalsie() % 9) as usize;
                            vzorky(n, dlzka, bity)
                        })
                        .collect();
                    let r: [&[u16]; N] = std::array::from_fn(|k| &riadky[k][..]);
                    let (mut a, mut b) = (vec![0i16; w], vec![0i16; w]);
                    zvislo(&r, koef, &mut a, shift1, odcitaj);
                    zvislo_skalarne(&r, koef, &mut b, shift1, odcitaj);
                    assert_eq!(a, b, "zvislo N={N} w={w} bity={bity}");
                }
            }
        }
    }

    #[test]
    fn filtre_rovnako_ako_skalarne() {
        let mut n = Nahoda::zo_semienka(0x10b1_7a55);
        for _ in 0..20 {
            for k in &JAS {
                skus_filter(&mut n, k);
            }
            for k in &FARBA {
                skus_filter(&mut n, k);
            }
            // krajné vzorky (všetky max): najväčší súčet
            let z = vec![1023u16; 80];
            let (mut a, mut b) = (vec![0i16; 64], vec![0i16; 64]);
            vodorovne(&z, &JAS[1], &mut a, 2, 0);
            vodorovne_skalarne(&z, &JAS[1], &mut b, 2, 0);
            assert_eq!(a, b);
        }
    }

    #[test]
    fn cely_a_vazenie_rovnako_ako_skalarne() {
        let mut n = Nahoda::zo_semienka(0x6e1c_93d0);
        for pokus in 0..2000 {
            let bity = 9 + (pokus % 4) as u32;
            let max = (1i32 << bity) - 1;
            for w in SIRKY {
                let dlzka = w + (n.dalsie() % 5) as usize;
                let z = vzorky(&mut n, dlzka, bity);
                let shift3 = 14 - bity;
                let mut a = vec![0i16; w];
                cely(&z, &mut a, shift3);
                let b: Vec<i16> = z[..w].iter().map(|&v| ((i32::from(v) << shift3) - 8192) as i16).collect();
                assert_eq!(a, b, "cely w={w} bity={bity}");
                // medzivýsledky predSamples − 8192 (aj krajné hodnoty i16)
                let p0: Vec<i16> = (0..w).map(|_| n.dalsie() as i16).collect();
                let p1: Vec<i16> = (0..w).map(|_| n.dalsie() as i16).collect();
                let (shift1, shift2) = (14 - bity, 15 - bity);
                let pridaj1 = 8192 + (1 << (shift1 - 1));
                let pridaj2 = 2 * 8192 + (1 << (shift2 - 1));
                let mut c = vec![0u16; w];
                predvolene_jedna(&p0, &mut c, pridaj1, shift1, max);
                let d: Vec<u16> =
                    p0.iter().map(|&p| ((i32::from(p) + pridaj1) >> shift1).clamp(0, max) as u16).collect();
                assert_eq!(c, d, "jedna w={w} bity={bity}");
                predvolene_dve(&p0, &p1, &mut c, pridaj2, shift2, max);
                let d: Vec<u16> = p0
                    .iter()
                    .zip(&p1)
                    .map(|(&a, &b)| ((i32::from(a) + i32::from(b) + pridaj2) >> shift2).clamp(0, max) as u16)
                    .collect();
                assert_eq!(c, d, "dve w={w} bity={bity}");
            }
        }
    }

    /// SAO hranový aj pásmový posun proti skalárnemu vzorcu `sao::hrana` a `sao::pasmo_riadok` (9 … 12 bitov).
    #[test]
    fn sao_rovnako_ako_skalarne() {
        let mut n = Nahoda::zo_semienka(0x5a0_1610);
        for pokus in 0..3000 {
            let bity = 9 + (pokus % 4) as u32;
            let max = ((1i32 << bity) - 1) as i16;
            let w = (n.dalsie() % 70) as usize;
            // vzorky často rovnaké so susedmi (rovné plochy), inak náhodné
            let mut z = || {
                if n.dalsie().is_multiple_of(3) { 1 << (bity - 1) } else { (n.dalsie() % (1 << bity)) as u16 }
            };
            let (c, a, b): (Vec<u16>, Vec<u16>, Vec<u16>) = (0..w).map(|_| (z(), z(), z())).fold(
                (vec![], vec![], vec![]),
                |(mut c, mut a, mut b), (x, y, v)| {
                    c.push(x);
                    a.push(y);
                    b.push(v);
                    (c, a, b)
                },
            );
            let hranica = 1i16 << (bity.min(10) - 5);
            let mut posun =
                || ((n.dalsie() % (2 * hranica as u64 - 1)) as i16 - (hranica - 1)) << (bity - bity.min(10));
            let t = [posun().abs(), posun().abs(), 0, -posun().abs(), -posun().abs()];
            let mut o = vec![0u16; w];
            let h = sao_hrana(&mut o, &c, &a, &b, t, max);
            assert_eq!(h, w / 8 * 8);
            for i in 0..h {
                let zn = |x: u16| i16::from(c[i] > x) - i16::from(c[i] < x);
                let p = t[(zn(a[i]) + zn(b[i]) + 2) as usize];
                assert_eq!(o[i], (c[i] as i16 + p).clamp(0, max) as u16, "hrana i={i} bity={bity}");
            }
            let posuny = [posun(), posun(), posun(), posun()];
            let pasmo = (n.dalsie() % 32) as u16;
            let posun_pasma = bity - 5;
            let h = sao_pasmo(&mut o, &c, posuny, pasmo, posun_pasma, max);
            assert_eq!(h, w / 8 * 8);
            for i in 0..h {
                let k = (c[i] >> posun_pasma).wrapping_sub(pasmo) & 31;
                let p = if k < 4 { posuny[k as usize] } else { 0 };
                assert_eq!(
                    o[i],
                    (c[i] as i16).saturating_add(p).clamp(0, max) as u16,
                    "pasmo i={i} bity={bity}"
                );
            }
        }
    }
}
