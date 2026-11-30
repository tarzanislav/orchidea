//! **Ručné NEON pre aarch64** (RPi 3, Zero 2 W, RPi 4 a 5 so 64-bitovým systémom) – jadrá interpolácie pre
//! 8 bitov, krok H5. Každá funkcia počíta **bitovo to isté** ako jej skalárny vzor v [`crate::interpolacia`]
//! (rozhodca, ktorý počíta aj zvyšok riadka kratší ako 8 vzoriek) – overuje to skúška nižšie na náhodných dátach
//! a v CI všetky skúšobné toky normy (MD5 každého obrazu).
//!
//! Prečo ručne: automatická vektorizácia filtra s 8 bodmi číta pre každý bod zvlášť nezarovnaný vektor; tu sa
//! načíta 16 vzoriek raz a posunuté vektory vzniknú v registroch (`EXT`), súčty sú `MLA` s konštantou, výstup
//! s nasýtením (`SQXTUN`, `UQXTN`) – menej inštrukcií aj prístupov do pamäte, teda menej tepla na snímku.
//!
//! `unsafe` je potrebné pre načítanie a zápis cez ukazovatele (`vld1*`, `vst1*`); každý prístup je v rozsahu
//! rezu, čo kontroluje `assert!` na začiatku funkcie a podmienka cyklu (komentáre SAFETY). Telá funkcií sú celé
//! v `unsafe`, aby kód prešiel prekladom bez ohľadu na to, či sú aritmetické funkcie NEON v danej verzii Rustu
//! bezpečné na volanie (od Rustu 1.87 áno) – nadbytočné vnútorné bloky preto nie sú chyba.

#![allow(unsafe_code, unused_unsafe, clippy::needless_range_loop)]

use super::interpolacia::{
    cely_dve_skalarne, predvolene_dve_skalarne, predvolene_jedna_skalarne, vodorovne8_dve_skalarne,
    vodorovne8_jedna_skalarne, vodorovne8_skalarne, zvislo_medzi_dve_skalarne, zvislo_medzi_jedna_skalarne,
    zvislo_medzi_skalarne, zvislo8_dve_skalarne, zvislo8_jedna_skalarne, zvislo8_skalarne,
};
use super::obraz::Vzorka;
use super::transformacia::{BAZY_DCT4, BAZY_DST4, NEPARNE_8, NEPARNE_16, NEPARNE_32};
use core::arch::aarch64::*;

/// Načíta 16 bajtov od `zdroj[i]`; ak za `i` nie je 16 bajtov, cez dočasné pole doplnené nulami (koniec oblasti).
#[inline(always)]
fn nacitaj_u8x16(zdroj: &[u8], i: usize) -> uint8x16_t {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        if i + 16 <= zdroj.len() {
            // SAFETY: i + 16 ≤ zdroj.len() – načíta sa 16 bajtov vnútri rezu.
            unsafe { vld1q_u8(zdroj.as_ptr().add(i)) }
        } else {
            let mut t = [0u8; 16];
            let n = zdroj.len() - i;
            t[..n].copy_from_slice(&zdroj[i..]);
            // SAFETY: t má 16 bajtov.
            unsafe { vld1q_u8(t.as_ptr()) }
        }
    }
}

/// Načíta 8 bajtov od `zdroj[i]` (ak ich v reze nie je 8, cez dočasné pole doplnené nulami).
#[inline(always)]
fn nacitaj_u8x8(zdroj: &[u8], i: usize) -> uint8x8_t {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        if i + 8 <= zdroj.len() {
            // SAFETY: i + 8 ≤ zdroj.len().
            unsafe { vld1_u8(zdroj.as_ptr().add(i)) }
        } else {
            let mut t = [0u8; 8];
            let n = zdroj.len() - i;
            t[..n].copy_from_slice(&zdroj[i..]);
            // SAFETY: t má 8 bajtov.
            unsafe { vld1_u8(t.as_ptr()) }
        }
    }
}

/// Dolné 4 vzorky (z 8) do `ciel[i … i + 3]` – kópia pevnej dĺžky, prekladač ju zapíše jednou inštrukciou.
#[inline(always)]
fn uloz4_u8(ciel: &mut [u8], i: usize, v: uint8x8_t) {
    let mut t = [0u8; 8];
    // SAFETY: t má 8 bajtov.
    unsafe { vst1_u8(t.as_mut_ptr(), v) };
    ciel[i..i + 4].copy_from_slice(&t[..4]);
}

/// Koeficienty majú znamienka ako všetky filtre interpolácie HEVC (8.5.3.3.3.1, tabuľky 8-11 a 8-12): jas
/// [−, +, −, +, +, −, +, −], farba [−, +, +, −] (nula sa smie na ktoromkoľvek mieste) a |c| ≤ 255.
#[inline(always)]
fn znamienka_hevc<const N: usize>(koef: &[i16; N]) -> bool {
    let zaporne: &[bool] = if N == 8 {
        &[true, false, true, false, false, true, false, true]
    } else {
        &[true, false, false, true]
    };
    N == zaporne.len()
        && koef.iter().zip(zaporne).all(|(&c, &z)| c.unsigned_abs() <= 255 && if z { c <= 0 } else { c >= 0 })
}

/// Koeficienty filtra interpolácie pripravené raz na blok (pred slučkou riadkov). Pri vzore znamienok HEVC
/// ([`znamienka_hevc`]) aj |c| ako 8-bitové vektory: UMLAL/UMLSL nemajú pre 8 bitov tvar s prvkom vektora, bez
/// prípravy by prekladač skladal 8 vektorov v každom riadku znova (načítanie, zmena znamienka, DUP).
#[derive(Clone, Copy)]
pub struct Filter<'a, const N: usize> {
    pub koef: &'a [i16; N],
    u8_cesta: bool,
    abs: [uint8x8_t; N],
}

/// Pripraví koeficienty filtra pre jadrá interpolácie (pozri [`Filter`]).
#[inline(always)]
pub fn filter<const N: usize>(koef: &[i16; N]) -> Filter<'_, N> {
    // SAFETY: len aritmetika v registroch.
    let abs = std::array::from_fn(|k| unsafe { vdup_n_u8(koef[k].unsigned_abs() as u8) });
    Filter { koef, u8_cesta: znamienka_hevc(koef), abs }
}

/// Súčet vodorovného filtra N bodov pre 8 dráh zo 16 vzoriek `v` (dráha j = Σ_k koef[k] · v[j + k], i16).
/// Pri vzore znamienok HEVC ([`Filter`]): násobenie priamo 8-bitových vzoriek s |c| (UMULL, UMLAL,
/// UMLSL na 64-bitových vektoroch, posuny EXT tiež 64-bitové) – na Cortex-A53 bez rozširovania na 16 bitov
/// a bez 128-bitových posunov; súčet sa počíta modulo 2^16, skutočná hodnota (−6 120 … 22 440) je v i16, teda
/// výsledok je bitovo rovnaký. Inak rozšírenie na i16 a násobenie so znamienkom.
#[inline(always)]
fn vodorovne_drahy<const N: usize>(v: uint8x16_t, f: &Filter<'_, N>) -> int16x8_t {
    let koef = f.koef;
    // SAFETY: len aritmetika v registroch.
    unsafe {
        if f.u8_cesta {
            let (lo, hi) = (vget_low_u8(v), vget_high_u8(v));
            let k = |i: usize| f.abs[i % N];
            let s = if N == 8 {
                let mut s = vmull_u8(vext_u8::<3>(lo, hi), k(3));
                s = vmlal_u8(s, vext_u8::<4>(lo, hi), k(4));
                s = vmlal_u8(s, vext_u8::<1>(lo, hi), k(1));
                s = vmlal_u8(s, vext_u8::<6>(lo, hi), k(6));
                s = vmlsl_u8(s, lo, k(0));
                s = vmlsl_u8(s, vext_u8::<2>(lo, hi), k(2));
                s = vmlsl_u8(s, vext_u8::<5>(lo, hi), k(5));
                vmlsl_u8(s, vext_u8::<7>(lo, hi), k(7))
            } else {
                let mut s = vmull_u8(vext_u8::<1>(lo, hi), k(1));
                s = vmlal_u8(s, vext_u8::<2>(lo, hi), k(2));
                s = vmlsl_u8(s, lo, k(0));
                vmlsl_u8(s, vext_u8::<3>(lo, hi), k(3))
            };
            return vreinterpretq_s16_u16(s);
        }
        let (a, b) =
            (vreinterpretq_s16_u16(vmovl_u8(vget_low_u8(v))), vreinterpretq_s16_u16(vmovl_high_u8(v)));
        let mut s = vmulq_n_s16(a, koef[0]);
        s = vmlaq_n_s16(s, vextq_s16::<1>(a, b), koef[1]);
        s = vmlaq_n_s16(s, vextq_s16::<2>(a, b), koef[2]);
        s = vmlaq_n_s16(s, vextq_s16::<3>(a, b), koef[3]);
        if N == 8 {
            s = vmlaq_n_s16(s, vextq_s16::<4>(a, b), koef[4 % N]);
            s = vmlaq_n_s16(s, vextq_s16::<5>(a, b), koef[5 % N]);
            s = vmlaq_n_s16(s, vextq_s16::<6>(a, b), koef[6 % N]);
            s = vmlaq_n_s16(s, vextq_s16::<7>(a, b), koef[7 % N]);
        }
        s
    }
}

/// Vodorovný filter N bodov (N = 4 alebo 8) pre 8 bitov: `ciel[i] = Σ_k koef[k] · zdroj[i + k] − odcitaj`
/// v i16 modulo 2^16 (ako [`vodorovne8_skalarne`]). Po 8 vzorkách, zvyšok 4 vzoriek (farba blokov 8 × 8) tiež
/// vektorom, menej ako 4 skalárne. `zdroj` môže byť dlhší ako w + N − 1 (zvyšok roviny) – číta sa priamo.
pub fn vodorovne8<const N: usize>(zdroj: &[Vzorka], f: &Filter<'_, N>, ciel: &mut [i16], odcitaj: i16) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(N <= 8 && zdroj.len() >= w + N - 1, "HEVC: krátky riadok zdroja");
        let odc = vdupq_n_s16(odcitaj);
        let mut i = 0;
        while i + 8 <= w {
            let s = vodorovne_drahy(nacitaj_u8x16(zdroj, i), f);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1q_s16(ciel.as_mut_ptr().add(i), vsubq_s16(s, odc)) };
            i += 8;
        }
        if i + 4 <= w {
            let s = vodorovne_drahy(nacitaj_u8x16(zdroj, i), f);
            // SAFETY: i + 4 ≤ w = ciel.len() – zapíšu sa 4 hodnoty.
            unsafe { vst1_s16(ciel.as_mut_ptr().add(i), vget_low_s16(vsubq_s16(s, odc))) };
            i += 4;
        }
        if i < w {
            vodorovne8_skalarne(&zdroj[i..], f.koef, &mut ciel[i..], odcitaj);
        }
    }
}

/// Zvislý filter N bodov zo vzoriek pre 8 bitov: `ciel[i] = Σ_k koef[k] · riadky[k][i] − odcitaj` v i16
/// modulo 2^16 (ako [`zvislo8_skalarne`]); zvyšok 4 vzoriek vektorom, menej ako 4 skalárne.
pub fn zvislo8<const N: usize>(riadky: &[&[Vzorka]; N], f: &Filter<'_, N>, ciel: &mut [i16], odcitaj: i16) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(riadky.iter().all(|r| r.len() >= w), "HEVC: krátky riadok zdroja");
        let odc = vdupq_n_s16(odcitaj);
        let mut i = 0;
        while i + 8 <= w {
            let s = zvislo_drahy(riadky, f, i, false);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1q_s16(ciel.as_mut_ptr().add(i), vsubq_s16(s, odc)) };
            i += 8;
        }
        if i + 4 <= w {
            let s = zvislo_drahy(riadky, f, i, true);
            // SAFETY: i + 4 ≤ w = ciel.len() – zapíšu sa 4 hodnoty.
            unsafe { vst1_s16(ciel.as_mut_ptr().add(i), vget_low_s16(vsubq_s16(s, odc))) };
            i += 4;
        }
        if i < w {
            let zvysok: [&[Vzorka]; N] = std::array::from_fn(|k| &riadky[k][i..]);
            zvislo8_skalarne(&zvysok, f.koef, &mut ciel[i..], odcitaj);
        }
    }
}

/// Druhý stupeň 2D interpolácie: `ciel[i] = ((Σ_k koef[k] · riadky[k][i]) >> 6) − 8192`, súčet v i32,
/// výsledok skrátený na i16 (ako [`zvislo_medzi_skalarne`]); zvyšok 4 hodnôt vektorom, menej ako 4 skalárne.
pub fn zvislo_medzi<const N: usize>(riadky: &[&[i16]; N], koef: &[i16; N], ciel: &mut [i16]) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(riadky.iter().all(|r| r.len() >= w), "HEVC: krátky riadok medzivýsledku");
        let posun = vdupq_n_s32(8192);
        let mut i = 0;
        while i + 8 <= w {
            let (mut lo, mut hi) = (vdupq_n_s32(0), vdupq_n_s32(0));
            for k in 0..N {
                // SAFETY: i + 8 ≤ w ≤ riadky[k].len().
                let v = unsafe { vld1q_s16(riadky[k].as_ptr().add(i)) };
                lo = vmlal_n_s16(lo, vget_low_s16(v), koef[k]);
                hi = vmlal_high_n_s16(hi, v, koef[k]);
            }
            let lo = vsubq_s32(vshrq_n_s32::<6>(lo), posun);
            let hi = vsubq_s32(vshrq_n_s32::<6>(hi), posun);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1q_s16(ciel.as_mut_ptr().add(i), vcombine_s16(vmovn_s32(lo), vmovn_s32(hi))) };
            i += 8;
        }
        if i + 4 <= w {
            let mut lo = vdupq_n_s32(0);
            for k in 0..N {
                // SAFETY: i + 4 ≤ w ≤ riadky[k].len() – načítajú sa 4 hodnoty.
                let v = unsafe { vld1_s16(riadky[k].as_ptr().add(i)) };
                lo = vmlal_n_s16(lo, v, koef[k]);
            }
            let lo = vsubq_s32(vshrq_n_s32::<6>(lo), posun);
            // SAFETY: i + 4 ≤ w = ciel.len() – zapíšu sa 4 hodnoty.
            unsafe { vst1_s16(ciel.as_mut_ptr().add(i), vmovn_s32(lo)) };
            i += 4;
        }
        if i < w {
            let zvysok: [&[i16]; N] = std::array::from_fn(|k| &riadky[k][i..]);
            zvislo_medzi_skalarne(&zvysok, koef, &mut ciel[i..]);
        }
    }
}

/// i32 × 8 → 8 vzoriek s orezaním na 0 … 255 (SQXTUN na 16 bitov bez znamienka, UQXTN na 8 bitov).
#[inline(always)]
fn na_vzorky(lo: int32x4_t, hi: int32x4_t) -> uint8x8_t {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe { vqmovn_u16(vcombine_u16(vqmovun_s32(lo), vqmovun_s32(hi))) }
}

/// Predvolené váženie dvoch referencií: `ciel[i] = Clip3(0, max, (p0 + p1 + pridaj) >> shift)` (NEON pre max 255).
pub fn predvolene_dve(pred0: &[i16], pred1: &[i16], ciel: &mut [Vzorka], pridaj: i32, shift: u32, max: i32) {
    if max != 255 {
        predvolene_dve_skalarne(pred0, pred1, ciel, pridaj, shift, max);
        return;
    }
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(pred0.len() >= w && pred1.len() >= w && shift < 32, "HEVC: krátky riadok predikcie");
        let (pr, sh) = (vdupq_n_s32(pridaj), vdupq_n_s32(-(shift as i32)));
        let mut i = 0;
        while i + 8 <= w {
            // SAFETY: i + 8 ≤ w ≤ pred0.len(), pred1.len().
            let (a, b) = unsafe { (vld1q_s16(pred0.as_ptr().add(i)), vld1q_s16(pred1.as_ptr().add(i))) };
            let lo = vshlq_s32(vaddq_s32(vaddl_s16(vget_low_s16(a), vget_low_s16(b)), pr), sh);
            let hi = vshlq_s32(vaddq_s32(vaddl_high_s16(a, b), pr), sh);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), na_vzorky(lo, hi)) };
            i += 8;
        }
        if i + 4 <= w {
            // SAFETY: i + 4 ≤ w ≤ pred0.len(), pred1.len() – načítajú sa 4 hodnoty.
            let (a, b) = unsafe { (vld1_s16(pred0.as_ptr().add(i)), vld1_s16(pred1.as_ptr().add(i))) };
            let lo = vshlq_s32(vaddq_s32(vaddl_s16(a, b), pr), sh);
            uloz4_u8(ciel, i, na_vzorky(lo, lo));
            i += 4;
        }
        if i < w {
            predvolene_dve_skalarne(&pred0[i..w], &pred1[i..w], &mut ciel[i..], pridaj, shift, 255);
        }
    }
}

/// Predvolené váženie jednej referencie: `ciel[i] = Clip3(0, max, (p + pridaj) >> shift)` (NEON pre max 255).
pub fn predvolene_jedna(pred: &[i16], ciel: &mut [Vzorka], pridaj: i32, shift: u32, max: i32) {
    if max != 255 {
        predvolene_jedna_skalarne(pred, ciel, pridaj, shift, max);
        return;
    }
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(pred.len() >= w && shift < 32, "HEVC: krátky riadok predikcie");
        let (pr, sh) = (vdupq_n_s32(pridaj), vdupq_n_s32(-(shift as i32)));
        let mut i = 0;
        while i + 8 <= w {
            // SAFETY: i + 8 ≤ w ≤ pred.len().
            let a = unsafe { vld1q_s16(pred.as_ptr().add(i)) };
            let lo = vshlq_s32(vaddq_s32(vmovl_s16(vget_low_s16(a)), pr), sh);
            let hi = vshlq_s32(vaddq_s32(vmovl_high_s16(a), pr), sh);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), na_vzorky(lo, hi)) };
            i += 8;
        }
        if i + 4 <= w {
            // SAFETY: i + 4 ≤ w ≤ pred.len() – načítajú sa 4 hodnoty.
            let a = unsafe { vld1_s16(pred.as_ptr().add(i)) };
            let lo = vshlq_s32(vaddq_s32(vmovl_s16(a), pr), sh);
            uloz4_u8(ciel, i, na_vzorky(lo, lo));
            i += 4;
        }
        if i < w {
            predvolene_jedna_skalarne(&pred[i..w], &mut ciel[i..], pridaj, shift, 255);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Posledný stupeň interpolácie spojený s predvoleným vážením (8.5.3.3.4.2), 8 bitov – bitovo ako skalárne vzory
// `*_jedna_skalarne`, `*_dve_skalarne` v `interpolacia` (zloženie filtra a váženia):
// - jedna referencia: z i16 súčtu filtra s vzorka (Clip3(0, 255, (s + 32) >> 6)) jednou inštrukciou SQRSHRUN,
// - dve referencie: (pred0 + s + 8192 + 64) >> 7 v i32 – s + 8192 sa pri 1D filtroch zmestí do i16
//   (−6 120 + 8 192 … 22 440 + 8 192), pri 2D sa 8192 · 64 pripočíta už k súčtu druhého stupňa,
//   SQRSHRUN #7 (zaokrúhlenie a orezanie zdola) a UQXTN (orezanie na 255).
// ---------------------------------------------------------------------------------------------------------------

/// i32 × 4 + i32 × 4 → 8 vzoriek: (x + 64) >> 7 s orezaním na 0 … 255.
#[inline(always)]
fn dve_na_vzorky(lo: int32x4_t, hi: int32x4_t) -> uint8x8_t {
    // SAFETY: len aritmetika v registroch.
    unsafe { vqmovn_u16(vcombine_u16(vqrshrun_n_s32::<7>(lo), vqrshrun_n_s32::<7>(hi))) }
}

/// (pred0 + q + 64) >> 7 pre 8 dráh i16 (q = súčet filtra + 8192) → 8 vzoriek.
#[inline(always)]
fn dve_i16(p0: int16x8_t, q: int16x8_t) -> uint8x8_t {
    // SAFETY: len aritmetika v registroch.
    unsafe { dve_na_vzorky(vaddl_s16(vget_low_s16(p0), vget_low_s16(q)), vaddl_high_s16(p0, q)) }
}

/// Načíta 8 (alebo len 4 – dolná polovica) medzivýsledkov `pred0[i …]`.
#[inline(always)]
fn nacitaj_pred(pred0: &[i16], i: usize, styri: bool) -> int16x8_t {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        if styri {
            assert!(i + 4 <= pred0.len());
            // SAFETY: i + 4 ≤ pred0.len().
            let v = unsafe { vld1_s16(pred0.as_ptr().add(i)) };
            vcombine_s16(v, v)
        } else {
            assert!(i + 8 <= pred0.len());
            // SAFETY: i + 8 ≤ pred0.len().
            unsafe { vld1q_s16(pred0.as_ptr().add(i)) }
        }
    }
}

/// Jedna referencia, vodorovný filter (ako [`vodorovne8_jedna_skalarne`]).
pub fn vodorovne8_jedna<const N: usize>(zdroj: &[Vzorka], f: &Filter<'_, N>, ciel: &mut [Vzorka]) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(N <= 8 && zdroj.len() >= w + N - 1, "HEVC: krátky riadok zdroja");
        let mut i = 0;
        while i + 8 <= w {
            let s = vodorovne_drahy(nacitaj_u8x16(zdroj, i), f);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), vqrshrun_n_s16::<6>(s)) };
            i += 8;
        }
        if i + 4 <= w {
            uloz4_u8(ciel, i, vqrshrun_n_s16::<6>(vodorovne_drahy(nacitaj_u8x16(zdroj, i), f)));
            i += 4;
        }
        if i < w {
            vodorovne8_jedna_skalarne(&zdroj[i..], f.koef, &mut ciel[i..]);
        }
    }
}

/// Dve referencie, vodorovný filter druhej (ako [`vodorovne8_dve_skalarne`]).
pub fn vodorovne8_dve<const N: usize>(
    zdroj: &[Vzorka],
    f: &Filter<'_, N>,
    pred0: &[i16],
    ciel: &mut [Vzorka],
) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(N <= 8 && zdroj.len() >= w + N - 1 && pred0.len() >= w, "HEVC: krátky riadok zdroja");
        let posun = vdupq_n_s16(8192);
        let mut i = 0;
        while i + 8 <= w {
            let q = vaddq_s16(vodorovne_drahy(nacitaj_u8x16(zdroj, i), f), posun);
            let v = dve_i16(nacitaj_pred(pred0, i, false), q);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), v) };
            i += 8;
        }
        if i + 4 <= w {
            let q = vaddq_s16(vodorovne_drahy(nacitaj_u8x16(zdroj, i), f), posun);
            uloz4_u8(ciel, i, dve_i16(nacitaj_pred(pred0, i, true), q));
            i += 4;
        }
        if i < w {
            vodorovne8_dve_skalarne(&zdroj[i..], f.koef, &pred0[i..w], &mut ciel[i..]);
        }
    }
}

/// Súčet zvislého filtra N bodov zo vzoriek pre 8 dráh od `i` (riadky majú ≥ i + 8 vzoriek, alebo `styri`:
/// číta sa cez [`nacitaj_u8x8`], platné sú dolné 4 dráhy).
#[inline(always)]
fn zvislo_drahy<const N: usize>(
    riadky: &[&[Vzorka]; N],
    f: &Filter<'_, N>,
    i: usize,
    styri: bool,
) -> int16x8_t {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let nacitaj = |k: usize| {
            if styri {
                nacitaj_u8x8(riadky[k], i)
            } else {
                assert!(i + 8 <= riadky[k].len());
                // SAFETY: i + 8 ≤ riadky[k].len().
                unsafe { vld1_u8(riadky[k].as_ptr().add(i)) }
            }
        };
        if f.u8_cesta {
            // ako vodorovne_drahy: 8-bitové vzorky × |c| (UMLAL / UMLSL podľa vzoru znamienok), súčet modulo 2^16
            let mut s = vdupq_n_u16(0);
            for k in 0..N {
                let c = f.abs[k];
                let zaporny = if N == 8 { matches!(k, 0 | 2 | 5 | 7) } else { matches!(k, 0 | 3) };
                s = if zaporny { vmlsl_u8(s, nacitaj(k), c) } else { vmlal_u8(s, nacitaj(k), c) };
            }
            return vreinterpretq_s16_u16(s);
        }
        let mut s = vdupq_n_s16(0);
        for k in 0..N {
            s = vmlaq_n_s16(s, vreinterpretq_s16_u16(vmovl_u8(nacitaj(k))), f.koef[k]);
        }
        s
    }
}

/// Jedna referencia, zvislý filter zo vzoriek (ako [`zvislo8_jedna_skalarne`]).
pub fn zvislo8_jedna<const N: usize>(riadky: &[&[Vzorka]; N], f: &Filter<'_, N>, ciel: &mut [Vzorka]) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(riadky.iter().all(|r| r.len() >= w), "HEVC: krátky riadok zdroja");
        let mut i = 0;
        while i + 8 <= w {
            let s = zvislo_drahy(riadky, f, i, false);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), vqrshrun_n_s16::<6>(s)) };
            i += 8;
        }
        if i + 4 <= w {
            uloz4_u8(ciel, i, vqrshrun_n_s16::<6>(zvislo_drahy(riadky, f, i, true)));
            i += 4;
        }
        if i < w {
            let zvysok: [&[Vzorka]; N] = std::array::from_fn(|k| &riadky[k][i..]);
            zvislo8_jedna_skalarne(&zvysok, f.koef, &mut ciel[i..]);
        }
    }
}

/// Dve referencie, zvislý filter zo vzoriek pre druhú (ako [`zvislo8_dve_skalarne`]).
pub fn zvislo8_dve<const N: usize>(
    riadky: &[&[Vzorka]; N],
    f: &Filter<'_, N>,
    pred0: &[i16],
    ciel: &mut [Vzorka],
) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(riadky.iter().all(|r| r.len() >= w) && pred0.len() >= w, "HEVC: krátky riadok zdroja");
        let posun = vdupq_n_s16(8192);
        let mut i = 0;
        while i + 8 <= w {
            let q = vaddq_s16(zvislo_drahy(riadky, f, i, false), posun);
            let v = dve_i16(nacitaj_pred(pred0, i, false), q);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), v) };
            i += 8;
        }
        if i + 4 <= w {
            let q = vaddq_s16(zvislo_drahy(riadky, f, i, true), posun);
            uloz4_u8(ciel, i, dve_i16(nacitaj_pred(pred0, i, true), q));
            i += 4;
        }
        if i < w {
            let zvysok: [&[Vzorka]; N] = std::array::from_fn(|k| &riadky[k][i..]);
            zvislo8_dve_skalarne(&zvysok, f.koef, &pred0[i..w], &mut ciel[i..]);
        }
    }
}

/// Súčet druhého stupňa 2D interpolácie (i32) pre 8 dráh od `i`, začína hodnotou `zaciatok` (alebo 4 dráhy,
/// horná polovica nulová).
#[inline(always)]
fn medzi_drahy<const N: usize>(
    riadky: &[&[i16]; N],
    koef: &[i16; N],
    i: usize,
    styri: bool,
    zaciatok: i32,
) -> (int32x4_t, int32x4_t) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let (mut lo, mut hi) = (vdupq_n_s32(zaciatok), vdupq_n_s32(zaciatok));
        for k in 0..N {
            if styri {
                assert!(i + 4 <= riadky[k].len());
                // SAFETY: i + 4 ≤ riadky[k].len().
                let v = unsafe { vld1_s16(riadky[k].as_ptr().add(i)) };
                lo = vmlal_n_s16(lo, v, koef[k]);
            } else {
                assert!(i + 8 <= riadky[k].len());
                // SAFETY: i + 8 ≤ riadky[k].len().
                let v = unsafe { vld1q_s16(riadky[k].as_ptr().add(i)) };
                lo = vmlal_n_s16(lo, vget_low_s16(v), koef[k]);
                hi = vmlal_high_n_s16(hi, v, koef[k]);
            }
        }
        (lo, hi)
    }
}

/// Jedna referencia, druhý stupeň 2D (ako [`zvislo_medzi_jedna_skalarne`]): ((Σ >> 6) + 32) >> 6 s orezaním.
pub fn zvislo_medzi_jedna<const N: usize>(riadky: &[&[i16]; N], koef: &[i16; N], ciel: &mut [Vzorka]) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        let na_vzorky = |lo: int32x4_t, hi: int32x4_t| {
            let lo = vqrshrun_n_s32::<6>(vshrq_n_s32::<6>(lo));
            let hi = vqrshrun_n_s32::<6>(vshrq_n_s32::<6>(hi));
            vqmovn_u16(vcombine_u16(lo, hi))
        };
        let mut i = 0;
        while i + 8 <= w {
            let (lo, hi) = medzi_drahy(riadky, koef, i, false, 0);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), na_vzorky(lo, hi)) };
            i += 8;
        }
        if i + 4 <= w {
            let (lo, _) = medzi_drahy(riadky, koef, i, true, 0);
            uloz4_u8(ciel, i, na_vzorky(lo, lo));
            i += 4;
        }
        if i < w {
            let zvysok: [&[i16]; N] = std::array::from_fn(|k| &riadky[k][i..]);
            zvislo_medzi_jedna_skalarne(&zvysok, koef, &mut ciel[i..]);
        }
    }
}

/// Dve referencie, druhý stupeň 2D druhej (ako [`zvislo_medzi_dve_skalarne`]): súčet začína 8192 · 64, teda
/// (súčet >> 6) = predSamplesL1 + 8192 − 8192 + 8192 a stačí (pred0 + (súčet >> 6) + 64) >> 7.
pub fn zvislo_medzi_dve<const N: usize>(
    riadky: &[&[i16]; N],
    koef: &[i16; N],
    pred0: &[i16],
    ciel: &mut [Vzorka],
) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(pred0.len() >= w, "HEVC: krátky riadok predikcie");
        let mut i = 0;
        while i + 8 <= w {
            let (lo, hi) = medzi_drahy(riadky, koef, i, false, 8192 << 6);
            let p0 = nacitaj_pred(pred0, i, false);
            let lo = vaddw_s16(vshrq_n_s32::<6>(lo), vget_low_s16(p0));
            let hi = vaddw_high_s16(vshrq_n_s32::<6>(hi), p0);
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), dve_na_vzorky(lo, hi)) };
            i += 8;
        }
        if i + 4 <= w {
            let (lo, _) = medzi_drahy(riadky, koef, i, true, 8192 << 6);
            let lo = vaddw_s16(vshrq_n_s32::<6>(lo), vget_low_s16(nacitaj_pred(pred0, i, true)));
            uloz4_u8(ciel, i, dve_na_vzorky(lo, lo));
            i += 4;
        }
        if i < w {
            let zvysok: [&[i16]; N] = std::array::from_fn(|k| &riadky[k][i..]);
            zvislo_medzi_dve_skalarne(&zvysok, koef, &pred0[i..w], &mut ciel[i..]);
        }
    }
}

/// Dve referencie, celočíselný vektor druhej (ako [`cely_dve_skalarne`]): (pred0 + (v << 6) + 8192 + 64) >> 7.
pub fn cely_dve(zdroj: &[Vzorka], pred0: &[i16], ciel: &mut [Vzorka]) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        let w = ciel.len();
        assert!(zdroj.len() >= w && pred0.len() >= w, "HEVC: krátky riadok zdroja");
        let posun = vdupq_n_s16(8192);
        let q = |v: uint8x8_t| vaddq_s16(vreinterpretq_s16_u16(vshll_n_u8::<6>(v)), posun);
        let mut i = 0;
        while i + 8 <= w {
            let v = dve_i16(nacitaj_pred(pred0, i, false), q(nacitaj_u8x8(zdroj, i)));
            // SAFETY: i + 8 ≤ w = ciel.len().
            unsafe { vst1_u8(ciel.as_mut_ptr().add(i), v) };
            i += 8;
        }
        if i + 4 <= w {
            uloz4_u8(ciel, i, dve_i16(nacitaj_pred(pred0, i, true), q(nacitaj_u8x8(zdroj, i))));
            i += 4;
        }
        if i < w {
            cely_dve_skalarne(&zdroj[i..w], &pred0[i..w], &mut ciel[i..]);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Odblokovanie jasu (8.7.2.5.3, 8.7.2.5.6, 8.7.2.5.7): jeden úsek hrany = 4 línie v dráhach int16x4. Na Cortex-A53
// má 64-bitový vektor plnú priepustnosť a 128-bitový polovičnú – 4 dráhy na úsek preto nič nestrácajú. Rozhodnutia
// (dE, dEp, dEq) sa berú z línií 0 a 3 ako v norme a ich hodnoty sa vyberú z dráh; filtre idú pre všetky 4 línie
// naraz, rozhodnutie slabého filtra po líniách (|Δ| < 10 · tC) je maska.
// ---------------------------------------------------------------------------------------------------------------

/// Rozhodnutia a filter úseku jasu (ako `filtruj_usek_jasu` v module `odblokovanie`): `v` = p3, p2, p1, p0, q0,
/// q1, q2, q3 (dráha = línia, hodnoty 0 … 255). Vráti nové hodnoty (pred orezaním Clip1, ktoré urobí zúženie
/// s nasýtením pri zápise) alebo `None`, ak sa úsek nefiltruje (d ≥ β). `bez` = [strana P, strana Q] sa nemení.
#[inline(always)]
fn filter_jasu(v: [int16x4_t; 8], beta: i32, tc: i32, bez: [bool; 2]) -> Option<[int16x4_t; 8]> {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let [p3, p2, p1, p0, q0, q1, q2, q3] = v;
        // 8.7.2.5.3: druhé diferencie, rozhodnutie dE z línií 0 a 3
        let dp = vabs_s16(vadd_s16(vsub_s16(p2, vadd_s16(p1, p1)), p0));
        let dq = vabs_s16(vadd_s16(vsub_s16(q2, vadd_s16(q1, q1)), q0));
        let (dp0, dp3) = (i32::from(vget_lane_s16::<0>(dp)), i32::from(vget_lane_s16::<3>(dp)));
        let (dq0, dq3) = (i32::from(vget_lane_s16::<0>(dq)), i32::from(vget_lane_s16::<3>(dq)));
        let (dpq0, dpq3) = (dp0 + dq0, dp3 + dq3);
        if dpq0 + dpq3 >= beta {
            return None;
        }
        // 8.7.2.5.6: dSam pre línie 0 a 3
        let okraj = vadd_s16(vabd_s16(p3, p0), vabd_s16(q0, q3));
        let skok = vabd_s16(p0, q0);
        let silna = |okraj: i16, skok: i16, dpq: i32| {
            2 * dpq < (beta >> 2) && i32::from(okraj) < (beta >> 3) && i32::from(skok) < ((5 * tc + 1) >> 1)
        };
        let mut n = v;
        if silna(vget_lane_s16::<0>(okraj), vget_lane_s16::<0>(skok), dpq0)
            && silna(vget_lane_s16::<3>(okraj), vget_lane_s16::<3>(skok), dpq3)
        {
            // dE = 2: silný filter (8.7.2.5.7), každá nová hodnota v p ± 2 · tC; súčty ≤ 8 · 255 sú v i16
            let t2 = vdup_n_s16((2 * tc) as i16);
            let orez = |x: int16x4_t, s: int16x4_t| vmax_s16(vmin_s16(x, vadd_s16(s, t2)), vsub_s16(s, t2));
            let sp = vadd_s16(vadd_s16(p1, p0), q0);
            let sq = vadd_s16(vadd_s16(p0, q0), q1);
            n[3] = orez(vrshr_n_s16::<3>(vadd_s16(vadd_s16(p2, q1), vadd_s16(sp, sp))), p0);
            n[2] = orez(vrshr_n_s16::<2>(vadd_s16(p2, sp)), p1);
            n[1] = orez(vrshr_n_s16::<3>(vadd_s16(vadd_s16(sp, p2), vshl_n_s16::<1>(vadd_s16(p3, p2)))), p2);
            n[4] = orez(vrshr_n_s16::<3>(vadd_s16(vadd_s16(p1, q2), vadd_s16(sq, sq))), q0);
            n[5] = orez(vrshr_n_s16::<2>(vadd_s16(sq, q2)), q1);
            n[6] = orez(vrshr_n_s16::<3>(vadd_s16(vadd_s16(sq, q2), vshl_n_s16::<1>(vadd_s16(q2, q3)))), q2);
        } else {
            // dE = 1: slabý filter, Δ = (9 · (q0 − p0) − 3 · (q1 − p1) + 8) >> 4; línia s |Δ| ≥ 10 · tC sa nemení
            let prah = (beta + (beta >> 1)) >> 3;
            let (dep, deq) = (dp0 + dp3 < prah, dq0 + dq3 < prah);
            let t1 = vdup_n_s16(tc as i16);
            let delta = vrshr_n_s16::<4>(vmls_n_s16(vmul_n_s16(vsub_s16(q0, p0), 9), vsub_s16(q1, p1), 3));
            let maska = vclt_s16(vabs_s16(delta), vdup_n_s16((10 * tc) as i16));
            let d = vmax_s16(vmin_s16(delta, t1), vneg_s16(t1));
            n[3] = vbsl_s16(maska, vadd_s16(p0, d), p0);
            n[4] = vbsl_s16(maska, vsub_s16(q0, d), q0);
            let t2 = vdup_n_s16((tc >> 1) as i16);
            let orez = |x: int16x4_t| vmax_s16(vmin_s16(x, t2), vneg_s16(t2));
            if dep {
                // Δp = Clip3(−(tC >> 1), tC >> 1, ((((p2 + p0 + 1) >> 1) − p1 + Δ) >> 1)
                let dp = orez(vshr_n_s16::<1>(vadd_s16(vsub_s16(vrhadd_s16(p2, p0), p1), d)));
                n[2] = vbsl_s16(maska, vadd_s16(p1, dp), p1);
            }
            if deq {
                let dq = orez(vshr_n_s16::<1>(vsub_s16(vsub_s16(vrhadd_s16(q2, q0), q1), d)));
                n[5] = vbsl_s16(maska, vadd_s16(q1, dq), q1);
            }
        }
        if bez[0] {
            (n[1], n[2], n[3]) = (p2, p1, p0);
        }
        if bez[1] {
            (n[4], n[5], n[6]) = (q0, q1, q2);
        }
        Some(n)
    }
}

/// 8 vzoriek bez znamienka → dolná a horná štvorica ako i16.
#[inline(always)]
fn rozsir_u8x8(v: uint8x8_t) -> (int16x4_t, int16x4_t) {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let w = vreinterpretq_s16_u16(vmovl_u8(v));
        (vget_low_s16(w), vget_high_s16(w))
    }
}

/// Úsek hrany jasu pre 8 bitov (Clip1Y = 255), bitovo ako `odblokovanie::odblokuj_usek_jasu_skalarne`: p3 prvej
/// línie je `data[i]`; zvislá hrana – línia k je riadok `i + k · krok` (p3 … q3 za sebou), vodorovná – línia k je
/// stĺpec `i + k` (vzorky po `krok`). Vráti `true` – úsek je vždy spracovaný.
pub fn odblokuj_jas(
    data: &mut [Vzorka],
    i: usize,
    krok: usize,
    zvisla: bool,
    beta: i32,
    tc: i32,
    bez: [bool; 2],
) -> bool {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        if zvisla {
            assert!(i + 3 * krok + 8 <= data.len(), "HEVC: úsek hrany jasu mimo roviny");
            let z = data.as_ptr();
            // SAFETY: riadok k = 0 … 3 číta 8 vzoriek od i + k · krok ≤ data.len() − 8 (assert vyššie).
            let r: [uint8x8_t; 4] = std::array::from_fn(|k| unsafe { vld1_u8(z.add(i + k * krok)) });
            // transpozícia 4 × 8: stĺpce (p3 | q0), (p1 | q2), (p2 | q1), (p0 | q3), v každom 4 línie
            let (t0, t1) =
                (vreinterpret_u16_u8(vtrn1_u8(r[0], r[1])), vreinterpret_u16_u8(vtrn2_u8(r[0], r[1])));
            let (t2, t3) =
                (vreinterpret_u16_u8(vtrn1_u8(r[2], r[3])), vreinterpret_u16_u8(vtrn2_u8(r[2], r[3])));
            let (p3, q0) = rozsir_u8x8(vreinterpret_u8_u16(vtrn1_u16(t0, t2)));
            let (p1, q2) = rozsir_u8x8(vreinterpret_u8_u16(vtrn2_u16(t0, t2)));
            let (p2, q1) = rozsir_u8x8(vreinterpret_u8_u16(vtrn1_u16(t1, t3)));
            let (p0, q3) = rozsir_u8x8(vreinterpret_u8_u16(vtrn2_u16(t1, t3)));
            let Some([p3, p2, p1, p0, q0, q1, q2, q3]) =
                filter_jasu([p3, p2, p1, p0, q0, q1, q2, q3], beta, tc, bez)
            else {
                return true;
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
                // SAFETY: rovnaké miesto ako čítanie vyššie (8 vzoriek od i + k · krok); p3 a q3 sa nemenia.
                unsafe { vst1_u8(c.add(i + k * krok), w) };
            }
        } else {
            assert!(i + 7 * krok + 4 <= data.len(), "HEVC: úsek hrany jasu mimo roviny");
            // riadok j = p3 … q3, dráha k = stĺpec i + k (číta sa 8 vzoriek, použijú sa 4)
            let v: [int16x4_t; 8] = std::array::from_fn(|j| rozsir_u8x8(nacitaj_u8x8(data, i + j * krok)).0);
            let Some(n) = filter_jasu(v, beta, tc, bez) else {
                return true;
            };
            // p3 a q3 sa nemenia – zapíšu sa riadky p2 … q2
            for (j, &n) in n.iter().enumerate().take(7).skip(1) {
                uloz4_u8(data, i + j * krok, vqmovun_s16(vcombine_s16(n, n)));
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------------------------
// SAO (8.7.3.2) pre 8 bitov: posun sa vyberie tabuľkou v registri (TBL) a pripočíta so sčítaním s nasýtením
// (USQADD: vzorka bez znamienka + posun so znamienkom, výsledok 0 … 255 = Clip3(0, 255, …)). Posuny SaoOffsetVal
// sú pri 8 bitoch v −7 … 7, teda v i8 (inak sa vráti 0 a počíta skalárna cesta).
// ---------------------------------------------------------------------------------------------------------------

/// Hranový posun úseku riadka (ako `sao::hrana_riadok`): `ciel[i] = Clip3(0, 255, c + t[2 + Sign(c − a) +
/// Sign(c − b)])` pre c = `stred[i]`, a = `a[i]`, b = `b[i]`. Spracuje začiatok úseku po 16 a 8 vzorkách a vráti
/// ich počet – zvyšok (menej ako 8) dopočíta volajúci. Pri `max` ≠ 255 alebo posune mimo i8 vráti 0.
pub fn sao_hrana(
    ciel: &mut [Vzorka],
    stred: &[Vzorka],
    a: &[Vzorka],
    b: &[Vzorka],
    t: [i16; 5],
    max: i16,
) -> usize {
    if max != 255 || t.iter().any(|&p| i8::try_from(p).is_err()) {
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
        let (zs, za, zb, zc) = (stred.as_ptr(), a.as_ptr(), b.as_ptr(), ciel.as_mut_ptr());
        let mut i = 0;
        while i + 16 <= n {
            // SAFETY: i + 16 ≤ n ≤ dĺžka každého rezu (assert vyššie).
            let (c, va, vb) = unsafe { (vld1q_u8(zs.add(i)), vld1q_u8(za.add(i)), vld1q_u8(zb.add(i))) };
            // Sign(c − x) = [c > x] − [c < x]; maska porovnania je −1 (0xFF), preto (x > c) − (c > x)
            let sa = vsubq_u8(vcgtq_u8(va, c), vcgtq_u8(c, va));
            let sb = vsubq_u8(vcgtq_u8(vb, c), vcgtq_u8(c, vb));
            let posun = vqtbl1q_s8(tab, vaddq_u8(vaddq_u8(sa, sb), vdupq_n_u8(2)));
            // SAFETY: i + 16 ≤ n = ciel.len().
            unsafe { vst1q_u8(zc.add(i), vsqaddq_u8(c, posun)) };
            i += 16;
        }
        if i + 8 <= n {
            // SAFETY: i + 8 ≤ n ≤ dĺžka každého rezu.
            let (c, va, vb) = unsafe { (vld1_u8(zs.add(i)), vld1_u8(za.add(i)), vld1_u8(zb.add(i))) };
            let sa = vsub_u8(vcgt_u8(va, c), vcgt_u8(c, va));
            let sb = vsub_u8(vcgt_u8(vb, c), vcgt_u8(c, vb));
            let posun = vqtbl1_s8(tab, vadd_u8(vadd_u8(sa, sb), vdup_n_u8(2)));
            // SAFETY: i + 8 ≤ n = ciel.len().
            unsafe { vst1_u8(zc.add(i), vsqadd_u8(c, posun)) };
            i += 8;
        }
        i
    }
}

/// Pásmový posun úseku riadka (ako `sao::pasmo_riadok`): pásmo p = c >> 3 má posun `posuny[k]` pre
/// k = (p − `pasmo`) & 31 < 4, inak 0; `ciel[i] = Clip3(0, 255, c + posun)`. Spracuje začiatok po 16 a 8 vzorkách
/// a vráti ich počet (zvyšok dopočíta volajúci). Pri inej hĺbke (`posun_pasma` ≠ 3, `max` ≠ 255) alebo posune
/// mimo i8 vráti 0.
pub fn sao_pasmo(
    ciel: &mut [Vzorka],
    stred: &[Vzorka],
    posuny: [i16; 4],
    pasmo: u16,
    posun_pasma: u32,
    max: i16,
) -> usize {
    if max != 255 || posun_pasma != 3 || posuny.iter().any(|&p| i8::try_from(p).is_err()) {
        return 0;
    }
    let n = ciel.len();
    assert!(stred.len() >= n, "HEVC: krátky riadok SAO");
    // bandTable: posun pre každé z 32 pásiem
    let mut tab = [0i8; 32];
    for (k, &p) in posuny.iter().enumerate() {
        tab[(k + usize::from(pasmo)) & 31] = p as i8;
    }
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        // SAFETY: tab má 32 bajtov.
        let tab = unsafe { int8x16x2_t(vld1q_s8(tab.as_ptr()), vld1q_s8(tab.as_ptr().add(16))) };
        let (zs, zc) = (stred.as_ptr(), ciel.as_mut_ptr());
        let mut i = 0;
        while i + 16 <= n {
            // SAFETY: i + 16 ≤ n ≤ stred.len().
            let c = unsafe { vld1q_u8(zs.add(i)) };
            let posun = vqtbl2q_s8(tab, vshrq_n_u8::<3>(c));
            // SAFETY: i + 16 ≤ n = ciel.len().
            unsafe { vst1q_u8(zc.add(i), vsqaddq_u8(c, posun)) };
            i += 16;
        }
        if i + 8 <= n {
            // SAFETY: i + 8 ≤ n ≤ stred.len().
            let c = unsafe { vld1_u8(zs.add(i)) };
            let posun = vqtbl2_s8(tab, vshr_n_u8::<3>(c));
            // SAFETY: i + 8 ≤ n = ciel.len().
            unsafe { vst1_u8(zc.add(i), vsqadd_u8(c, posun)) };
            i += 8;
        }
        i
    }
}

// ---------------------------------------------------------------------------------------------------------
// Spätná transformácia a rekonštrukcia (8.6.2, 8.6.4.2, 8.6.7) pre 8 bitov
// ---------------------------------------------------------------------------------------------------------

/// Toto jadro existuje (pozri [`rekonstruuj_tb`]).
pub const MA_TRANSFORMACIU: bool = true;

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

/// Rezíduá riadka z výsledku 2. stupňa: (r + 2048) >> 12 (bdShift = 20 − 8) – SQRSHRN #12; skutočná hodnota
/// je v i16 (|r| ≤ 32 · 90 · 32 767), nasýtenie teda nič nemení.
#[inline(always)]
fn rezidua_riadka<const N: usize>(v: &[int32x4_t; 8]) -> [int16x4_t; 8] {
    // SAFETY: len aritmetika v registroch.
    unsafe {
        let mut r = [vdup_n_s16(0); 8];
        for j in 0..N / 4 {
            r[j] = vqrshrn_n_s32::<12>(v[j]);
        }
        r
    }
}

/// Clip1(predikcia + rezíduum) pre N vzoriek riadka (8.6.7): UXTL, SQADD, SQXTUN.
#[inline(always)]
fn pripocitaj<const N: usize>(riadok: &mut [Vzorka], r: &[int16x4_t; 8]) {
    // SAFETY: pozri komentáre pri jednotlivých prístupoch do pamäte nižšie.
    unsafe {
        assert!(riadok.len() >= N);
        if N == 4 {
            let p = nacitaj_u8x8(&riadok[..4], 0);
            let s = vqaddq_s16(vreinterpretq_s16_u16(vmovl_u8(p)), vcombine_s16(r[0], r[0]));
            uloz4_u8(riadok, 0, vqmovun_s16(s));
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

/// Blok N × N (ako `transformacia::rekonstruuj_tb_skalarne`); L stĺpcov (1. stupeň) a L riadkov (2. stupeň)
/// naraz – pri N = 32 dva (registre: 2 × 8 výsledkov + 4 × 2 nepárnych súčtov).
#[inline(always)]
fn rekonstruuj_n<const N: usize, const L: usize>(
    d: &[i16],
    dst: bool,
    max_x: usize,
    max_y: usize,
    ciel: &mut [Vzorka],
    krok: usize,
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
            let r = rezidua_riadka::<N>(&v[0]);
            for y in 0..N {
                pripocitaj::<N>(&mut ciel[y * krok..], &r);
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
                pripocitaj::<N>(&mut ciel[(y0 + l) * krok..], &rezidua_riadka::<N>(&v[l]));
            }
        }
    }
}

/// Spätná transformácia už spätne kvantovaných koeficientov `d` (raster 2^`log2_n` × 2^`log2_n`, nenulové len
/// v 0 … `max_x` × 0 … `max_y`) a pripočítanie rezíduí k predikcii v `ciel` (riadok y od `ciel[y · krok]`) pre
/// 8 bitov – bitovo ako `transformacia::rekonstruuj_tb_skalarne`. Obe 1D transformácie počítajú všetky polohy
/// naraz v dráhach (SMLAL s bázou ako vektorom), stĺpce prvého stupňa sa ukladajú transponovane, takže druhý
/// stupeň číta koeficienty riadka priamo – bez transpozície.
pub fn rekonstruuj_tb(
    d: &[i16],
    log2_n: u32,
    dst: bool,
    max_x: usize,
    max_y: usize,
    ciel: &mut [Vzorka],
    krok: usize,
) {
    match log2_n {
        2 => rekonstruuj_n::<4, 4>(d, dst, max_x, max_y, ciel, krok),
        3 => rekonstruuj_n::<8, 4>(d, false, max_x, max_y, ciel, krok),
        4 => rekonstruuj_n::<16, 4>(d, false, max_x, max_y, ciel, krok),
        _ => rekonstruuj_n::<32, 2>(d, false, max_x, max_y, ciel, krok),
    }
}

// Prednačítanie riadkov referencie: spoločné pre 8 aj 10 bitov (`crate::prednacitanie`).
pub const MA_PREDNACITANIE: bool = crate::prednacitanie::MA;

#[inline]
pub fn prednacitaj_pas(data: &[Vzorka], krok: usize, od: usize, dlzka: usize, riadkov: usize) {
    crate::prednacitanie::pas(data, krok, od, dlzka, riadkov);
}

#[inline]
pub fn prednacitaj_riadky(riadky: &[&[Vzorka]], dlzka: usize) {
    crate::prednacitanie::riadky(riadky, dlzka);
}

#[cfg(test)]
mod testy {
    use super::*;
    use orchidea_jadro::nahoda::Nahoda;

    const JAS: [[i16; 8]; 3] =
        [[-1, 4, -10, 58, 17, -5, 1, 0], [-1, 4, -11, 40, 40, -11, 4, -1], [0, 1, -5, 17, 58, -10, 4, -1]];
    const FARBA: [[i16; 4]; 3] = [[-2, 58, 10, -2], [-4, 36, 36, -4], [-2, 10, 58, -2]];

    #[test]
    fn rekonstrukcia_rovnako_ako_skalarne() {
        use super::super::transformacia::rekonstruuj_tb_skalarne;
        let mut n = Nahoda::zo_semienka(0x7f4a_11c3);
        for pokus in 0..60_000 {
            let log2_n = 2 + (pokus % 4) as u32;
            let velkost = 1usize << log2_n;
            let dst = log2_n == 2 && n.dalsie() & 1 == 0;
            // často riedke bloky (malé max_x, max_y), niekedy plné a krajné hodnoty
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
            let krok = velkost + (n.dalsie() % 5) as usize;
            let pred = bajty(&mut n, (velkost - 1) * krok + velkost);
            let (mut a, mut b) = (pred.clone(), pred);
            rekonstruuj_tb(&d, log2_n, dst, max_x, max_y, &mut a, krok);
            rekonstruuj_tb_skalarne(&d, log2_n, dst, max_x, max_y, &mut b, krok);
            assert_eq!(a, b, "N={velkost} dst={dst} max=({max_x}, {max_y}) pokus {pokus}");
        }
    }

    fn bajty(n: &mut Nahoda, dlzka: usize) -> Vec<u8> {
        (0..dlzka).map(|_| (n.dalsie() & 0xff) as u8).collect()
    }

    fn i16ky(n: &mut Nahoda, dlzka: usize) -> Vec<i16> {
        // medzivýsledky prvého stupňa pre 8 bitov ležia v −14 312 … 22 440 (aj odchýlky mimo pre istotu)
        (0..dlzka).map(|_| ((n.dalsie() % 40_000) as i32 - 16_000) as i16).collect()
    }

    fn skus_filter<const N: usize>(n: &mut Nahoda, koef: &[i16; N]) {
        for w in [1, 2, 4, 6, 8, 12, 16, 24, 32, 48, 64] {
            for _ in 0..20 {
                let navyse = (n.dalsie() % 9) as usize;
                let z = bajty(n, w + N - 1 + navyse);
                let odcitaj = if n.dalsie() & 1 == 0 { 0 } else { 8192 };
                let (mut a, mut b) = (vec![0i16; w], vec![0i16; w]);
                vodorovne8(&z, &filter(koef), &mut a, odcitaj);
                vodorovne8_skalarne(&z, koef, &mut b, odcitaj);
                assert_eq!(a, b, "vodorovne N={N} w={w}");

                // riadky môžu byť dlhšie ako w (zvyšok roviny) – výsledok sa nesmie zmeniť
                let riadky: Vec<Vec<u8>> = (0..N)
                    .map(|_| {
                        let navyse = (n.dalsie() % 20) as usize;
                        bajty(n, w + navyse)
                    })
                    .collect();
                let r: [&[u8]; N] = std::array::from_fn(|k| riadky[k].as_slice());
                zvislo8(&r, &filter(koef), &mut a, odcitaj);
                zvislo8_skalarne(&r, koef, &mut b, odcitaj);
                assert_eq!(a, b, "zvislo N={N} w={w}");

                let medzi: Vec<Vec<i16>> = (0..N)
                    .map(|_| {
                        let navyse = (n.dalsie() % 20) as usize;
                        i16ky(n, w + navyse)
                    })
                    .collect();
                let m: [&[i16]; N] = std::array::from_fn(|k| medzi[k].as_slice());
                zvislo_medzi(&m, koef, &mut a);
                zvislo_medzi_skalarne(&m, koef, &mut b);
                assert_eq!(a, b, "medzi N={N} w={w}");

                // spojené s predvoleným vážením (jedna aj dve referencie, aj celočíselný vektor)
                let p0 = i16ky(n, w);
                let (mut c, mut d) = (vec![0u8; w], vec![0u8; w]);
                vodorovne8_jedna(&z, &filter(koef), &mut c);
                vodorovne8_jedna_skalarne(&z, koef, &mut d);
                assert_eq!(c, d, "vodorovne jedna N={N} w={w}");
                vodorovne8_dve(&z, &filter(koef), &p0, &mut c);
                vodorovne8_dve_skalarne(&z, koef, &p0, &mut d);
                assert_eq!(c, d, "vodorovne dve N={N} w={w}");
                zvislo8_jedna(&r, &filter(koef), &mut c);
                zvislo8_jedna_skalarne(&r, koef, &mut d);
                assert_eq!(c, d, "zvislo jedna N={N} w={w}");
                zvislo8_dve(&r, &filter(koef), &p0, &mut c);
                zvislo8_dve_skalarne(&r, koef, &p0, &mut d);
                assert_eq!(c, d, "zvislo dve N={N} w={w}");
                // medzivýsledky prvého stupňa pri 8 bitoch ležia v −6 120 … 22 440 – v tomto rozsahu sa predSamples
                // − 8192 zmestí do i16 a skalárny vzor (skrátenie na i16) je presný
                let medzi8: Vec<Vec<i16>> = (0..N)
                    .map(|_| (0..w + 5).map(|_| (n.dalsie() % 28_561) as i16 - 6120).collect())
                    .collect();
                let m: [&[i16]; N] = std::array::from_fn(|k| medzi8[k].as_slice());
                zvislo_medzi_jedna(&m, koef, &mut c);
                zvislo_medzi_jedna_skalarne(&m, koef, &mut d);
                assert_eq!(c, d, "medzi jedna N={N} w={w}");
                zvislo_medzi_dve(&m, koef, &p0, &mut c);
                zvislo_medzi_dve_skalarne(&m, koef, &p0, &mut d);
                assert_eq!(c, d, "medzi dve N={N} w={w}");
                cely_dve(&z, &p0, &mut c);
                cely_dve_skalarne(&z, &p0, &mut d);
                assert_eq!(c, d, "celé dve w={w}");
            }
        }
    }

    /// Odblokovanie úseku jasu: NEON a skalárna cesta dávajú bitovo to isté – zvislé aj vodorovné hrany, silný aj
    /// slabý filter (hladké oblasti so skokom na hrane a šumom), okraje rozsahu 0 a 255, strany bez filtra.
    #[test]
    fn odblokovanie_jasu_rovnako_ako_skalarne() {
        use super::super::odblokovanie::odblokuj_usek_jasu_skalarne;
        let mut n = Nahoda::zo_semienka(0x0d_b10c);
        let mut filtrovanych = 0;
        for pokus in 0..200_000 {
            let krok = 8 + (n.dalsie() % 3) as usize * 8;
            let (vyska, zvisla) = (8 + (n.dalsie() % 3) as usize, pokus % 2 == 0);
            let zaklad = (n.dalsie() % 256) as i32;
            let skok = (n.dalsie() % 41) as i32 - 20;
            let sum = [0, 1, 2, 4, 8, 40, 255][(n.dalsie() % 7) as usize];
            let mut data = vec![0u8; krok * vyska];
            for (p, v) in data.iter_mut().enumerate() {
                let (x, y) = (p % krok, p / krok);
                let strana_q = if zvisla { x >= 4 } else { y >= 4 };
                let s = if sum > 0 { (n.dalsie() % (2 * sum + 1)) as i32 - sum as i32 } else { 0 };
                *v = (zaklad + if strana_q { skok } else { 0 } + s).clamp(0, 255) as u8;
            }
            let beta = [0, 6, 8, 12, 16, 24, 32, 48, 64][(n.dalsie() % 9) as usize];
            let tc = 1 + (n.dalsie() % 24) as i32;
            let bez = [n.dalsie().is_multiple_of(8), n.dalsie().is_multiple_of(8)];
            let i = if zvisla {
                (n.dalsie() % (vyska as u64 - 3)) as usize * krok
            } else {
                (n.dalsie() % 4) as usize
            };
            let (mut a, mut b) = (data.clone(), data.clone());
            assert!(odblokuj_jas(&mut a, i, krok, zvisla, beta, tc, bez));
            odblokuj_usek_jasu_skalarne(&mut b, i, krok, zvisla, beta, tc, bez, 255);
            assert_eq!(a, b, "pokus {pokus}: zvisla={zvisla} beta={beta} tc={tc} bez={bez:?}");
            filtrovanych += usize::from(b != data);
        }
        assert!(filtrovanych > 50_000, "skúška má filtrovať veľa úsekov: {filtrovanych}");
    }

    /// SAO: NEON časť úseku je bitovo rovnaká ako vzorec normy (8.7.3.2) – hranový aj pásmový posun, všetky dĺžky
    /// úseku, posuny −7 … 7 (aj krajné vzorky 0 a 255), všetky polohy pásma; zvyšok úseku sa nezmení.
    #[test]
    fn sao_rovnako_ako_norma() {
        let mut n = Nahoda::zo_semienka(0x5a0);
        let sign = |x: i32| x.signum();
        for pokus in 0..20_000 {
            let dlzka = (n.dalsie() % 70) as usize;
            let nahodne = |n: &mut Nahoda| -> Vec<u8> {
                let zaklad = (n.dalsie() % 256) as i32;
                let roz = [1, 3, 16, 256][(n.dalsie() % 4) as usize];
                (0..dlzka + 3)
                    .map(|_| (zaklad + (n.dalsie() % roz) as i32 - roz as i32 / 2).clamp(0, 255) as u8)
                    .collect()
            };
            let (c, a, b) = (nahodne(&mut n), nahodne(&mut n), nahodne(&mut n));
            let p: [i16; 4] = std::array::from_fn(|_| (n.dalsie() % 15) as i16 - 7);
            let t = [p[0], p[1], 0, p[2], p[3]];
            let mut ciel = vec![0xa5u8; dlzka];
            let hotovo = sao_hrana(&mut ciel, &c, &a, &b, t, 255);
            assert!(hotovo <= dlzka && dlzka - hotovo < 8, "pokus {pokus}: spracované {hotovo} z {dlzka}");
            for i in 0..dlzka {
                let ocakavane = if i < hotovo {
                    let e =
                        2 + sign(i32::from(c[i]) - i32::from(a[i])) + sign(i32::from(c[i]) - i32::from(b[i]));
                    (i32::from(c[i]) + i32::from(t[e as usize])).clamp(0, 255) as u8
                } else {
                    0xa5
                };
                assert_eq!(ciel[i], ocakavane, "hrana pokus {pokus} i={i}");
            }
            let pasmo = (n.dalsie() % 32) as u16;
            let hotovo = sao_pasmo(&mut ciel, &c, p, pasmo, 3, 255);
            assert!(hotovo <= dlzka && dlzka - hotovo < 8);
            for i in 0..hotovo {
                let k = ((u16::from(c[i]) >> 3).wrapping_sub(pasmo) & 31) as usize;
                let posun = if k < 4 { i32::from(p[k]) } else { 0 };
                assert_eq!(
                    ciel[i],
                    (i32::from(c[i]) + posun).clamp(0, 255) as u8,
                    "pásmo pokus {pokus} i={i}"
                );
            }
        }
        // posun mimo i8 alebo iná hĺbka: NEON nič nespracuje
        let mut ciel = [0u8; 16];
        assert_eq!(sao_hrana(&mut ciel, &[0; 16], &[0; 16], &[0; 16], [200, 0, 0, 0, 0], 255), 0);
        assert_eq!(sao_pasmo(&mut ciel, &[0; 16], [0; 4], 0, 3, 1023), 0);
    }

    /// NEON a skalárny rozhodca dávajú bitovo to isté (všetky šírky blokov aj zvyšky, náhodné vzorky).
    #[test]
    fn neon_rovnako_ako_skalarne() {
        let mut n = Nahoda::zo_semienka(0x4e45_4f4e);
        for k in &JAS {
            skus_filter(&mut n, k);
        }
        for k in &FARBA {
            skus_filter(&mut n, k);
        }
        // koeficienty mimo vzoru znamienok HEVC – cesta s rozšírením na 16 bitov
        skus_filter(&mut n, &[1, 4, -11, 40, 40, -11, 4, -1]);
        skus_filter(&mut n, &[2, 58, 10, -2]);
        assert!(!znamienka_hevc(&[1i16, 4, -11, 40, 40, -11, 4, -1]) && znamienka_hevc(&JAS[2]));
        for w in [1, 2, 3, 4, 5, 7, 8, 12, 16, 32, 64] {
            for _ in 0..50 {
                let (p0, p1) = (i16ky(&mut n, w), i16ky(&mut n, w));
                let (mut a, mut b) = (vec![0u8; w], vec![0u8; w]);
                predvolene_dve(&p0, &p1, &mut a, 2 * 8192 + 64, 7, 255);
                predvolene_dve_skalarne(&p0, &p1, &mut b, 2 * 8192 + 64, 7, 255);
                assert_eq!(a, b, "dve w={w}");
                predvolene_jedna(&p0, &mut a, 8192 + 32, 6, 255);
                predvolene_jedna_skalarne(&p0, &mut b, 8192 + 32, 6, 255);
                assert_eq!(a, b, "jedna w={w}");
            }
        }
    }
}
