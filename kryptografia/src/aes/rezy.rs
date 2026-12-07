//! Softvérové AES v konštantnom čase – **bitslicing (bitové rezy)** štyroch blokov v ôsmich slovách `u64` (H56).
//!
//! **Zdroje (vlastný kód podľa publikácií, nič neprevzaté z knižníc):**
//! - FIPS 197 (AES): SubBytes 5.1.1, ShiftRows 5.1.2, MixColumns 5.1.3, InvCipher 5.3, rozvrh kľúčov 5.2.
//! - E. Käsper, P. Schwabe: *Faster and Timing-Attack Resistant AES-GCM*, CHES 2009 (ePrint 2009/129), časť
//!   o bitslicingu AES-CTR – stav ako 8 bitových rovín (rez = jeden bit všetkých bajtov), S-box logickým obvodom,
//!   MixColumns presunmi bajtov a XOR, kľúče kôl vopred v rezoch; žiadna tabuľka.
//! - A. Adomnicai, T. Peyrin: *Fixslicing AES-like Ciphers: New bitsliced AES speed records on ARM-Cortex M and
//!   RISC-V*, TCHES 2021, č. 1 – ShiftRows sa vynecháva a stav sa nesie posunutý; MixColumns má preto štyri
//!   podoby podľa počtu vynechaných posunov (mod 4) a na konci sa stav raz zarovná.
//! - J. Boyar, R. Peralta: *A depth-16 circuit for the AES S-box*, IFIP SEC 2012 (ePrint 2011/332) – obvod S-boxu
//!   zo 128 hradiel (34 AND, 94 XOR/XNOR): horná lineárna vrstva T1–T27, stredná nelineárna M1–M63, dolná
//!   lineárna L0–L29 a výstupy S0–S7; vstup U0 = najvyšší bit.
//!
//! **Rozloženie (vlastné odvodenie):** rez `s[b]` nesie bit `b` všetkých 64 bajtov; bajt `n = 4c + r` (stĺpec c,
//! riadok r) bloku `k` je na bite `16r + 4c + k`. Riadok je teda 16-bitový pruh slova a posun riadkov o jeden
//! (r + 1 → r) je otočenie celého slova o 16 bitov; posun stĺpcov (c + m → c) je otočenie každého pruhu o 4m bitov.
//!
//! **Vynechaný ShiftRows (fixslicing, odvodenie):** nech po `m` kolách platí T = SR^m(Q) (T – skutočný stav podľa
//! FIPS 197, Q – uložený, SR^m(Q)[r][c] = Q[r][c + m·r]). SubBytes je po bajtoch, s permutáciou sa zamení:
//! SR(SB(T)) = SR^(m+1)(SB(Q)). Pre m' = m + 1 a X = SB(Q) potom
//! Q'[r][c] = (SR^(−m') ∘ MC ∘ SR^m')(X)[r][c] = 2·X[r][c] ⊕ 3·X[r+1][c+m'] ⊕ X[r+2][c+2m'] ⊕ X[r+3][c+3m'],
//! čiže MixColumns s otočením ρ(x)[r][c] = x[r+1][c+m'] (riadok o 16 bitov a pruh o 4m' bitov) a kľúč kola uložený
//! ako SR^(−m')(K). Po poslednom kole (Nr = 10 aj 14, Nr mod 4 = 2) sa stav raz zarovná SR² – výmena bajtov
//! v riadkoch 1 a 3. Dešifrovanie rovnako s ISR = SR^(−1) (posun −m').
//!
//! Žiadna vetva ani adresa pamäte nezávisí od kľúča či údajov – len od čísla kola.

/// Stav štyroch blokov v bitových rezoch.
pub(super) type Stav = [u64; 8];

/// Kľúče kôl v bitových rezoch (už posunuté pre vynechaný ShiftRows), pre šifrovanie aj dešifrovanie.
#[derive(Clone)]
pub(super) struct Kluce {
    pub nr: usize,
    pub sif: [Stav; 15],
    pub desif: [Stav; 15],
}

// ---------------------------------------------------------------------------------------------------------------
// Zbalenie do rezov a späť
// ---------------------------------------------------------------------------------------------------------------

/// Výmena bitov `b` s bitmi `a` o `n` vyššie pod maskou (SWAPMOVE) – transpozícia bitovej matice.
#[inline(always)]
fn vymen(a: &mut u64, b: &mut u64, maska: u64, n: u32) {
    let t = ((*a >> n) ^ *b) & maska;
    *b ^= t;
    *a ^= t << n;
}

/// Transpozícia 8 × 8 bitov v každom bajte ôsmich slov: bit `i` bajtu `q` slova `w` ↔ bit `w` bajtu `q` slova `i`
/// (tri kroky – vymení sa jeden bit indexu slova s jedným bitom polohy v bajte). Je sama sebe inverzná.
#[inline(always)]
fn transponuj(w: &mut [u64; 8]) {
    for (j, maska) in
        [(0u32, 0x5555_5555_5555_5555u64), (1, 0x3333_3333_3333_3333), (2, 0x0f0f_0f0f_0f0f_0f0f)]
    {
        let s = 1usize << j;
        for i in 0..8 {
            if i & s == 0 {
                let (dolne, horne) = w.split_at_mut(i + s);
                vymen(&mut dolne[i], &mut horne[0], maska, s as u32);
            }
        }
    }
}

/// Dokonalé premiešanie bajtov `[a0 a1 a2 a3 b0 b1 b2 b3] → [a0 b0 a1 b1 a2 b2 a3 b3]` (dve výmeny s deltou).
#[inline(always)]
fn premiesaj(mut x: u64) -> u64 {
    let t = ((x >> 16) ^ x) & 0x0000_0000_ffff_0000;
    x ^= t ^ (t << 16);
    let t = ((x >> 8) ^ x) & 0x0000_ff00_0000_ff00;
    x ^ t ^ (t << 8)
}

/// Inverzia k [`premiesaj`] (tie isté výmeny v opačnom poradí).
#[inline(always)]
fn odmiesaj(mut x: u64) -> u64 {
    let t = ((x >> 8) ^ x) & 0x0000_ff00_0000_ff00;
    x ^= t ^ (t << 8);
    let t = ((x >> 16) ^ x) & 0x0000_0000_ffff_0000;
    x ^ t ^ (t << 16)
}

/// Štyri bloky do rezov. Slovo `i = 4·(c mod 2) + k` dostane v bajte `q = 2r + c/2` bajt `n = 4c + r` bloku `k`
/// (stĺpce c a c + 2 premiešané), transpozícia ho potom dá na bit `8q + i = 16r + 4c + k` rezu.
#[inline(always)]
pub(super) fn zabal(bloky: &[[u8; 16]; 4]) -> Stav {
    let mut w = [0u64; 8];
    for (k, b) in bloky.iter().enumerate() {
        let lo = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        let hi = u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]);
        w[k] = premiesaj((lo & 0xffff_ffff) | (hi << 32));
        w[4 + k] = premiesaj((lo >> 32) | (hi & 0xffff_ffff_0000_0000));
    }
    transponuj(&mut w);
    w
}

/// Rezy späť na štyri bloky (inverzia k [`zabal`]).
#[inline(always)]
pub(super) fn rozbal(s: &Stav) -> [[u8; 16]; 4] {
    let mut w = *s;
    transponuj(&mut w);
    let mut bloky = [[0u8; 16]; 4];
    for (k, b) in bloky.iter_mut().enumerate() {
        let (x0, x1) = (odmiesaj(w[k]), odmiesaj(w[4 + k]));
        let lo = (x0 & 0xffff_ffff) | (x1 << 32);
        let hi = (x0 >> 32) | (x1 & 0xffff_ffff_0000_0000);
        b[..8].copy_from_slice(&lo.to_le_bytes());
        b[8..].copy_from_slice(&hi.to_le_bytes());
    }
    bloky
}

// ---------------------------------------------------------------------------------------------------------------
// SubBytes a InvSubBytes
// ---------------------------------------------------------------------------------------------------------------

/// SubBytes na 64 bajtoch naraz – obvod Boyara a Peraltu (SEC 2012): horná lineárna vrstva T1–T27, nelineárna
/// stredná časť M1–M63 (inverzia v GF(2⁸)), dolná lineárna vrstva L0–L29 a výstupy S0–S7 (XNOR = afinná konštanta
/// 0x63). Vstup U0 je najvyšší bit bajtu, teda rez 7.
#[inline(always)]
pub(super) fn sub_bytes(s: &mut Stav) {
    let (u0, u1, u2, u3, u4, u5, u6, u7) = (s[7], s[6], s[5], s[4], s[3], s[2], s[1], s[0]);
    let t1 = u0 ^ u3;
    let t2 = u0 ^ u5;
    let t3 = u0 ^ u6;
    let t4 = u3 ^ u5;
    let t5 = u4 ^ u6;
    let t6 = t1 ^ t5;
    let t7 = u1 ^ u2;
    let t8 = u7 ^ t6;
    let t9 = u7 ^ t7;
    let t10 = t6 ^ t7;
    let t11 = u1 ^ u5;
    let t12 = u2 ^ u5;
    let t13 = t3 ^ t4;
    let t14 = t6 ^ t11;
    let t15 = t5 ^ t11;
    let t16 = t5 ^ t12;
    let t17 = t9 ^ t16;
    let t18 = u3 ^ u7;
    let t19 = t7 ^ t18;
    let t20 = t1 ^ t19;
    let t21 = u6 ^ u7;
    let t22 = t7 ^ t21;
    let t23 = t2 ^ t22;
    let t24 = t2 ^ t10;
    let t25 = t20 ^ t17;
    let t26 = t3 ^ t16;
    let t27 = t1 ^ t12;

    let m1 = t13 & t6;
    let m2 = t23 & t8;
    let m3 = t14 ^ m1;
    let m4 = t19 & u7;
    let m5 = m4 ^ m1;
    let m6 = t3 & t16;
    let m7 = t22 & t9;
    let m8 = t26 ^ m6;
    let m9 = t20 & t17;
    let m10 = m9 ^ m6;
    let m11 = t1 & t15;
    let m12 = t4 & t27;
    let m13 = m12 ^ m11;
    let m14 = t2 & t10;
    let m15 = m14 ^ m11;
    let m16 = m3 ^ m2;
    let m17 = m5 ^ t24;
    let m18 = m8 ^ m7;
    let m19 = m10 ^ m15;
    let m20 = m16 ^ m13;
    let m21 = m17 ^ m15;
    let m22 = m18 ^ m13;
    let m23 = m19 ^ t25;
    let m24 = m22 ^ m23;
    let m25 = m22 & m20;
    let m26 = m21 ^ m25;
    let m27 = m20 ^ m21;
    let m28 = m23 ^ m25;
    let m29 = m28 & m27;
    let m30 = m26 & m24;
    let m31 = m20 & m23;
    let m32 = m27 & m31;
    let m33 = m27 ^ m25;
    let m34 = m21 & m22;
    let m35 = m24 & m34;
    let m36 = m24 ^ m25;
    let m37 = m21 ^ m29;
    let m38 = m32 ^ m33;
    let m39 = m23 ^ m30;
    let m40 = m35 ^ m36;
    let m41 = m38 ^ m40;
    let m42 = m37 ^ m39;
    let m43 = m37 ^ m38;
    let m44 = m39 ^ m40;
    let m45 = m42 ^ m41;
    let m46 = m44 & t6;
    let m47 = m40 & t8;
    let m48 = m39 & u7;
    let m49 = m43 & t16;
    let m50 = m38 & t9;
    let m51 = m37 & t17;
    let m52 = m42 & t15;
    let m53 = m45 & t27;
    let m54 = m41 & t10;
    let m55 = m44 & t13;
    let m56 = m40 & t23;
    let m57 = m39 & t19;
    let m58 = m43 & t3;
    let m59 = m38 & t22;
    let m60 = m37 & t20;
    let m61 = m42 & t1;
    let m62 = m45 & t4;
    let m63 = m41 & t2;

    let l0 = m61 ^ m62;
    let l1 = m50 ^ m56;
    let l2 = m46 ^ m48;
    let l3 = m47 ^ m55;
    let l4 = m54 ^ m58;
    let l5 = m49 ^ m61;
    let l6 = m62 ^ l5;
    let l7 = m46 ^ l3;
    let l8 = m51 ^ m59;
    let l9 = m52 ^ m53;
    let l10 = m53 ^ l4;
    let l11 = m60 ^ l2;
    let l12 = m48 ^ m51;
    let l13 = m50 ^ l0;
    let l14 = m52 ^ m61;
    let l15 = m55 ^ l1;
    let l16 = m56 ^ l0;
    let l17 = m57 ^ l1;
    let l18 = m58 ^ l8;
    let l19 = m63 ^ l4;
    let l20 = l0 ^ l1;
    let l21 = l1 ^ l7;
    let l22 = l3 ^ l12;
    let l23 = l18 ^ l2;
    let l24 = l15 ^ l9;
    let l25 = l6 ^ l10;
    let l26 = l7 ^ l9;
    let l27 = l8 ^ l10;
    let l28 = l11 ^ l14;
    let l29 = l11 ^ l17;

    s[7] = l6 ^ l24;
    s[6] = !(l16 ^ l26);
    s[5] = !(l19 ^ l28);
    s[4] = l6 ^ l21;
    s[3] = l20 ^ l22;
    s[2] = l25 ^ l29;
    s[1] = !(l13 ^ l27);
    s[0] = !(l6 ^ l23);
}

/// Inverzná afinná transformácia FIPS 197 5.3.2 v rezoch: bᵢ' = b₍ᵢ₊₂₎ ⊕ b₍ᵢ₊₅₎ ⊕ b₍ᵢ₊₇₎ ⊕ (0x05)ᵢ.
#[inline(always)]
fn afinna_inv(s: &mut Stav) {
    let v = *s;
    for (i, x) in s.iter_mut().enumerate() {
        *x = v[(i + 2) % 8] ^ v[(i + 5) % 8] ^ v[(i + 7) % 8];
    }
    s[0] = !s[0];
    s[2] = !s[2];
}

/// InvSubBytes (vlastné odvodenie): S(x) = A(x⁻¹) ⊕ 0x63, teda x⁻¹ = A⁻¹(S(x)) ⊕ 0x05 a
/// S⁻¹(y) = (A⁻¹(y) ⊕ 0x05)⁻¹ = A⁻¹(S(A⁻¹(y) ⊕ 0x05)) ⊕ 0x05 – ten istý obvod medzi dvoma lineárnymi vrstvami.
#[inline(always)]
pub(super) fn inv_sub_bytes(s: &mut Stav) {
    afinna_inv(s);
    sub_bytes(s);
    afinna_inv(s);
}

// ---------------------------------------------------------------------------------------------------------------
// MixColumns s vynechaným ShiftRows
// ---------------------------------------------------------------------------------------------------------------

/// Stĺpec c + m → c v každom 16-bitovom pruhu (otočenie pruhu o 4m bitov doprava).
#[inline(always)]
fn stlpce(x: u64, m: u32) -> u64 {
    match m & 3 {
        0 => x,
        1 => ((x >> 4) & 0x0fff_0fff_0fff_0fff) | ((x & 0x000f_000f_000f_000f) << 12),
        2 => ((x >> 8) & 0x00ff_00ff_00ff_00ff) | ((x & 0x00ff_00ff_00ff_00ff) << 8),
        _ => ((x >> 12) & 0x000f_000f_000f_000f) | ((x & 0x0fff_0fff_0fff_0fff) << 4),
    }
}

/// ρ(x)[r][c] = x[r+1][c+M]
#[inline(always)]
fn rho<const M: u32>(x: u64) -> u64 {
    stlpce(x.rotate_right(16), M)
}

/// ρ²(x)[r][c] = x[r+2][c+2M]
#[inline(always)]
fn rho2<const M: u32>(x: u64) -> u64 {
    stlpce(x.rotate_right(32), 2 * M)
}

/// Násobenie {02} v GF(2⁸) v rezoch (xtime, FIPS 197 4.2.1): polynóm x⁸ + x⁴ + x³ + x + 1.
#[inline(always)]
fn xtime(t: &Stav) -> Stav {
    [t[7], t[0] ^ t[7], t[1], t[2] ^ t[7], t[3] ^ t[7], t[4], t[5], t[6]]
}

/// MixColumns pre stav posunutý o M (mod 4) vynechaných ShiftRows:
/// 2a ⊕ 3ρa ⊕ ρ²a ⊕ ρ³a = xtime(a ⊕ ρa) ⊕ ρa ⊕ ρ²(a ⊕ ρa).
#[inline(always)]
fn mix<const M: u32>(s: &mut Stav) {
    let mut r = [0u64; 8];
    let mut t = [0u64; 8];
    for i in 0..8 {
        r[i] = rho::<M>(s[i]);
        t[i] = s[i] ^ r[i];
    }
    let x = xtime(&t);
    for i in 0..8 {
        s[i] = x[i] ^ r[i] ^ rho2::<M>(t[i]);
    }
}

/// InvMixColumns = MixColumns ∘ D, kde D je násobenie polynómom {04}x² + {05} (vlastný výpočet:
/// ({03}x³ + x² + x + {02})·({04}x² + {05}) = {0b}x³ + {0d}x² + {09}x + {0e} mod x⁴ + 1, FIPS 197 5.3.3).
/// D(a) = 5a ⊕ 4ρ²a = a ⊕ 4·(a ⊕ ρ²a).
#[inline(always)]
fn inv_mix<const M: u32>(s: &mut Stav) {
    let mut u = [0u64; 8];
    for i in 0..8 {
        u[i] = s[i] ^ rho2::<M>(s[i]);
    }
    let v = xtime(&xtime(&u));
    for i in 0..8 {
        s[i] ^= v[i];
    }
    mix::<M>(s);
}

#[inline(always)]
fn pridaj(s: &mut Stav, k: &Stav) {
    for (x, y) in s.iter_mut().zip(k) {
        *x ^= y;
    }
}

/// SR² na rezoch (záverečné zarovnanie): v riadkoch 1 a 3 sa vymenia stĺpce c ↔ c + 2 (bajty pruhov 1 a 3).
#[inline(always)]
fn zarovnaj(s: &mut Stav) {
    for x in s.iter_mut() {
        let t = ((*x >> 8) ^ *x) & 0x00ff_0000_00ff_0000;
        *x ^= t ^ (t << 8);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Šifra
// ---------------------------------------------------------------------------------------------------------------

/// SR^s na bajtoch bloku: výsledok[r][c] = k[r][(c + s·r) mod 4] (bajt n = 4c + r, FIPS 197 5.1.2).
fn posun_riadkov(k: &[u8; 16], s: usize) -> [u8; 16] {
    let mut o = [0u8; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[4 * c + r] = k[4 * ((c + s * r) % 4) + r];
        }
    }
    o
}

fn rezy_kluca(k: &[u8; 16]) -> Stav {
    zabal(&[*k; 4])
}

impl Kluce {
    /// Z kľúčov kôl FIPS 197 (`kola[0..=nr]`): šifrovanie kolo j → SR^(−j)(Kⱼ), dešifrovanie krok j (kolo nr − j)
    /// → SR^j(K₍nr−j₎).
    pub(super) fn nove(kola: &[[u8; 16]], nr: usize) -> Kluce {
        let mut sif = [[0u64; 8]; 15];
        let mut desif = [[0u64; 8]; 15];
        for j in 0..=nr {
            sif[j] = rezy_kluca(&posun_riadkov(&kola[j], (4 - j % 4) % 4));
            desif[j] = rezy_kluca(&posun_riadkov(&kola[nr - j], j % 4));
        }
        Kluce { nr, sif, desif }
    }
}

/// Zašifruje 4 bloky (FIPS 197 5.1, kolá bez ShiftRows – pozri hlavičku modulu).
pub(super) fn zasifruj4(k: &Kluce, bloky: &mut [[u8; 16]; 4]) {
    let mut s = zabal(bloky);
    pridaj(&mut s, &k.sif[0]);
    for j in 1..k.nr {
        sub_bytes(&mut s);
        match j % 4 {
            1 => mix::<1>(&mut s),
            2 => mix::<2>(&mut s),
            3 => mix::<3>(&mut s),
            _ => mix::<0>(&mut s),
        }
        pridaj(&mut s, &k.sif[j]);
    }
    sub_bytes(&mut s);
    pridaj(&mut s, &k.sif[k.nr]);
    zarovnaj(&mut s);
    *bloky = rozbal(&s);
}

/// Dešifruje 4 bloky (FIPS 197 5.3, InvCipher bez InvShiftRows; krok j má posun −j).
pub(super) fn desifruj4(k: &Kluce, bloky: &mut [[u8; 16]; 4]) {
    let mut s = zabal(bloky);
    pridaj(&mut s, &k.desif[0]);
    for j in 1..k.nr {
        inv_sub_bytes(&mut s);
        pridaj(&mut s, &k.desif[j]);
        match j % 4 {
            1 => inv_mix::<3>(&mut s),
            2 => inv_mix::<2>(&mut s),
            3 => inv_mix::<1>(&mut s),
            _ => inv_mix::<0>(&mut s),
        }
    }
    inv_sub_bytes(&mut s);
    pridaj(&mut s, &k.desif[k.nr]);
    zarovnaj(&mut s);
    *bloky = rozbal(&s);
}

/// SubWord rozvrhu kľúčov (FIPS 197 5.2) – S-box na 4 bajtoch slova cez ten istý obvod (konštantný čas).
pub(super) fn sub_word(w: [u8; 4]) -> [u8; 4] {
    let mut s = [0u64; 8];
    for (i, &x) in w.iter().enumerate() {
        for (b, rez) in s.iter_mut().enumerate() {
            *rez |= (((x >> b) & 1) as u64) << i;
        }
    }
    sub_bytes(&mut s);
    let mut o = [0u8; 4];
    for (i, y) in o.iter_mut().enumerate() {
        for (b, rez) in s.iter().enumerate() {
            *y |= (((rez >> i) & 1) as u8) << b;
        }
    }
    o
}

#[cfg(test)]
mod testy {
    use super::super::referencia;
    use super::*;

    #[test]
    fn zbalenie_tam_a_spat() {
        let mut bloky = [[0u8; 16]; 4];
        for (k, b) in bloky.iter_mut().enumerate() {
            for (n, x) in b.iter_mut().enumerate() {
                *x = ((k * 16 + n) as u8).wrapping_mul(37).wrapping_add(5);
            }
        }
        assert_eq!(rozbal(&zabal(&bloky)), bloky);
        // jeden bit: bajt n = 4c + r bloku k, bit b → rez b, bit 16r + 4c + k
        for k in 0..4 {
            for n in 0..16 {
                for b in 0..8 {
                    let mut x = [[0u8; 16]; 4];
                    x[k][n] = 1 << b;
                    let s = zabal(&x);
                    let (c, r) = (n / 4, n % 4);
                    for (i, rez) in s.iter().enumerate() {
                        let cakane = if i == b { 1u64 << (16 * r + 4 * c + k) } else { 0 };
                        assert_eq!(*rez, cakane, "blok {k} bajt {n} bit {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn s_box_a_inverzia_vsetkych_256() {
        // 4 bloky × 16 bajtov = 64 hodnôt naraz, štyri dávky = všetkých 256
        for davka in 0..4 {
            let mut bloky = [[0u8; 16]; 4];
            for (k, b) in bloky.iter_mut().enumerate() {
                for (n, x) in b.iter_mut().enumerate() {
                    *x = (davka * 64 + k * 16 + n) as u8;
                }
            }
            let mut s = zabal(&bloky);
            sub_bytes(&mut s);
            let von = rozbal(&s);
            let mut s2 = s;
            inv_sub_bytes(&mut s2);
            assert_eq!(rozbal(&s2), bloky, "S⁻¹(S(x)) = x");
            for k in 0..4 {
                for n in 0..16 {
                    let x = bloky[k][n];
                    assert_eq!(von[k][n], referencia::sbox(x), "S({x:#04x})");
                }
            }
            let mut s3 = zabal(&bloky);
            inv_sub_bytes(&mut s3);
            let inv = rozbal(&s3);
            for k in 0..4 {
                for n in 0..16 {
                    let x = bloky[k][n];
                    assert_eq!(inv[k][n], referencia::inv_sbox(x), "S⁻¹({x:#04x})");
                }
            }
        }
        for w in [[0u8, 0x53, 0xff, 0x01], [0x10, 0x20, 0x30, 0x40]] {
            assert_eq!(sub_word(w), w.map(referencia::sbox));
        }
    }
}
