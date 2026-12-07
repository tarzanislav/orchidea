//! Operácie, ktoré závisia od typu vzorky (`u8` pre 8 bitov, `u16` pre 9–10 bitov): odtlačky obrazu (D.3.19)
//! a zápis do bajtov. Hĺbka roviny môže byť pri `u16` aj 8 (rôzna hĺbka jasu a farby) – vtedy 1 bajt na vzorku.

use orchidea_hevc::odtlacok::{Md5, crc_roviny, kontrolny_sucet_roviny, md5_roviny};

/// Typ vzorky dekodéra.
pub trait TypVzorky: Copy + Send + Sync + 'static {
    /// MD5 roviny (riadky po `krok`), vzorky po 1 bajte pri hĺbke ≤ 8, inak 2 bajty v poradí malého konca.
    fn md5(d: &[Self], w: usize, h: usize, krok: usize, hlbka: u32) -> [u8; 16];
    /// CRC roviny podľa D.3.19 (pri hĺbke > 8 najprv nižší, potom vyšší bajt vzorky).
    fn crc(d: &[Self], w: usize, h: usize, krok: usize, hlbka: u32) -> u16;
    /// Kontrolný súčet roviny podľa D.3.19.
    fn sucet(d: &[Self], w: usize, h: usize, krok: usize, hlbka: u32) -> u32;
    /// Pridá vzorky ako bajty (1 bajt pre `u8`, 2 bajty – malý koniec – pre `u16`, ako yuv420p10le).
    fn pridaj_bajty(ciel: &mut Vec<u8>, d: &[Self]);
    /// Vzorky hĺbky `hlbka` na 8 bitov do `ciel` (rovnaká dĺžka): pri hĺbke > 8 so zaokrúhlením
    /// `(v + 2^(hlbka − 9)) >> (hlbka − 8)`, nasýtené na 255 (pri obmedzenom rozsahu 10 b → 8 b presne ×¼).
    fn do_8_bitov(d: &[Self], hlbka: u32, ciel: &mut [u8]);
    /// Ako [`TypVzorky::do_8_bitov`], ale Cb a Cr striedavo (NV12): `ciel[2i] = Cb[i]`, `ciel[2i + 1] = Cr[i]`.
    fn do_8_bitov_striedavo(cb: &[Self], cr: &[Self], hlbka: u32, ciel: &mut [u8]);
    /// Na zobrazenie: ako [`TypVzorky::do_8_bitov`], ale pri 10 bitoch s **usporiadaným rozptylom 2 × 2** (dither):
    /// `(v + t) >> 2`, prah `t = ROZPTYL[y & 1][x & 1]` ∈ {0, 1, 2, 3} podľa polohy vzorky (x = `x0` + i, riadok
    /// `y`) – priemer každého štvorca 2 × 2 je presne v / 4, plochy prechodov bez pásov. Iné hĺbky ako
    /// [`TypVzorky::do_8_bitov`].
    fn do_8_bitov_rozptyl(d: &[Self], hlbka: u32, ciel: &mut [u8], x0: usize, y: usize);
    /// Ako [`TypVzorky::do_8_bitov_rozptyl`], ale Cb a Cr striedavo (NV12), poloha vo vzorkách farby.
    fn do_8_bitov_striedavo_rozptyl(
        cb: &[Self],
        cr: &[Self],
        hlbka: u32,
        ciel: &mut [u8],
        x0: usize,
        y: usize,
    );
}

/// Prahy usporiadaného rozptylu 2 × 2 (Bayerova matica) pre zníženie o 2 bity: [riadok & 1][stĺpec & 1].
const ROZPTYL: [[u16; 2]; 2] = [[0, 2], [3, 1]];

/// Prahy pre párne a nepárne i od polohy `x0` v riadku `y`.
#[inline]
fn prahy_rozptylu(x0: usize, y: usize) -> [u16; 2] {
    let r = ROZPTYL[y & 1];
    [r[x0 & 1], r[(x0 + 1) & 1]]
}

/// Jedna vzorka hĺbky `hlbka` (8 … 16) na 8 bitov so zaokrúhlením a nasýtením.
#[inline]
fn na_8_bitov(v: u16, hlbka: u32) -> u8 {
    if hlbka <= 8 {
        return v.min(255) as u8;
    }
    let posun = hlbka - 8;
    ((u32::from(v) + (1 << (posun - 1))) >> posun).min(255) as u8
}

impl TypVzorky for u8 {
    fn md5(d: &[u8], w: usize, h: usize, krok: usize, _hlbka: u32) -> [u8; 16] {
        md5_roviny(d, w, h, krok)
    }
    fn crc(d: &[u8], w: usize, h: usize, krok: usize, _hlbka: u32) -> u16 {
        crc_roviny(d, w, h, krok)
    }
    fn sucet(d: &[u8], w: usize, h: usize, krok: usize, _hlbka: u32) -> u32 {
        kontrolny_sucet_roviny(d, w, h, krok)
    }
    fn pridaj_bajty(ciel: &mut Vec<u8>, d: &[u8]) {
        ciel.extend_from_slice(d);
    }
    fn do_8_bitov(d: &[u8], _hlbka: u32, ciel: &mut [u8]) {
        ciel.copy_from_slice(d);
    }
    fn do_8_bitov_striedavo(cb: &[u8], cr: &[u8], _hlbka: u32, ciel: &mut [u8]) {
        for ((c, &b), &r) in ciel.chunks_exact_mut(2).zip(cb).zip(cr) {
            c[0] = b;
            c[1] = r;
        }
    }
    fn do_8_bitov_rozptyl(d: &[u8], hlbka: u32, ciel: &mut [u8], _x0: usize, _y: usize) {
        Self::do_8_bitov(d, hlbka, ciel);
    }
    fn do_8_bitov_striedavo_rozptyl(
        cb: &[u8],
        cr: &[u8],
        hlbka: u32,
        ciel: &mut [u8],
        _x0: usize,
        _y: usize,
    ) {
        Self::do_8_bitov_striedavo(cb, cr, hlbka, ciel);
    }
}

impl TypVzorky for u16 {
    fn md5(d: &[u16], w: usize, h: usize, krok: usize, hlbka: u32) -> [u8; 16] {
        let mut m = Md5::novy();
        let mut riadok = Vec::with_capacity(2 * w);
        for y in 0..h {
            riadok.clear();
            let r = &d[y * krok..y * krok + w];
            if hlbka > 8 {
                r.iter().for_each(|&v| riadok.extend_from_slice(&v.to_le_bytes()));
            } else {
                r.iter().for_each(|&v| riadok.push(v as u8));
            }
            m.pridaj(&riadok);
        }
        m.vysledok()
    }
    fn crc(d: &[u16], w: usize, h: usize, krok: usize, hlbka: u32) -> u16 {
        let mut crc: u32 = 0xffff;
        let bajt = |crc: &mut u32, b: u32| {
            for i in 0..8 {
                let msb = (*crc >> 15) & 1;
                let bit = (b >> (7 - i)) & 1;
                *crc = (((*crc << 1) + bit) & 0xffff) ^ (msb * 0x1021);
            }
        };
        for y in 0..h {
            for &v in &d[y * krok..y * krok + w] {
                bajt(&mut crc, u32::from(v) & 0xff);
                if hlbka > 8 {
                    bajt(&mut crc, u32::from(v) >> 8);
                }
            }
        }
        for _ in 0..16 {
            let msb = (crc >> 15) & 1;
            crc = ((crc << 1) & 0xffff) ^ (msb * 0x1021);
        }
        crc as u16
    }
    fn sucet(d: &[u16], w: usize, h: usize, krok: usize, hlbka: u32) -> u32 {
        let mut s: u32 = 0;
        for y in 0..h {
            for (x, &v) in d[y * krok..y * krok + w].iter().enumerate() {
                let maska = ((x & 0xff) ^ (y & 0xff) ^ (x >> 8) ^ (y >> 8)) as u32;
                s = s.wrapping_add((u32::from(v) & 0xff) ^ maska);
                if hlbka > 8 {
                    s = s.wrapping_add((u32::from(v) >> 8) ^ maska);
                }
            }
        }
        s
    }
    fn pridaj_bajty(ciel: &mut Vec<u8>, d: &[u16]) {
        d.iter().for_each(|&v| ciel.extend_from_slice(&v.to_le_bytes()));
    }
    fn do_8_bitov(d: &[u16], hlbka: u32, ciel: &mut [u8]) {
        if hlbka == 10 {
            // najčastejší prípad (Main 10) s pevným posunom – prekladač ho vektorizuje (16-bitové dráhy)
            for (c, &v) in ciel.iter_mut().zip(d) {
                *c = (v.saturating_add(2) >> 2).min(255) as u8;
            }
            return;
        }
        for (c, &v) in ciel.iter_mut().zip(d) {
            *c = na_8_bitov(v, hlbka);
        }
    }
    fn do_8_bitov_striedavo(cb: &[u16], cr: &[u16], hlbka: u32, ciel: &mut [u8]) {
        if hlbka == 10 {
            for ((c, &b), &r) in ciel.chunks_exact_mut(2).zip(cb).zip(cr) {
                c[0] = (b.saturating_add(2) >> 2).min(255) as u8;
                c[1] = (r.saturating_add(2) >> 2).min(255) as u8;
            }
            return;
        }
        for ((c, &b), &r) in ciel.chunks_exact_mut(2).zip(cb).zip(cr) {
            c[0] = na_8_bitov(b, hlbka);
            c[1] = na_8_bitov(r, hlbka);
        }
    }
    fn do_8_bitov_rozptyl(d: &[u16], hlbka: u32, ciel: &mut [u8], x0: usize, y: usize) {
        if hlbka != 10 {
            return Self::do_8_bitov(d, hlbka, ciel);
        }
        // dvojice vzoriek s prahmi [t0, t1] (10 b: v ≤ 1023, v + 3 ≤ 1026 → nasýtenie na 255)
        let t = prahy_rozptylu(x0, y);
        let mut c2 = ciel.chunks_exact_mut(2);
        let mut d2 = d.chunks_exact(2);
        for (c, v) in (&mut c2).zip(&mut d2) {
            c[0] = ((v[0] + t[0]) >> 2).min(255) as u8;
            c[1] = ((v[1] + t[1]) >> 2).min(255) as u8;
        }
        if let ([c], [v]) = (c2.into_remainder(), d2.remainder()) {
            *c = ((*v + t[0]) >> 2).min(255) as u8;
        }
    }
    fn do_8_bitov_striedavo_rozptyl(
        cb: &[u16],
        cr: &[u16],
        hlbka: u32,
        ciel: &mut [u8],
        x0: usize,
        y: usize,
    ) {
        if hlbka != 10 {
            return Self::do_8_bitov_striedavo(cb, cr, hlbka, ciel);
        }
        let t = prahy_rozptylu(x0, y);
        for (i, ((c, &b), &r)) in ciel.chunks_exact_mut(2).zip(cb).zip(cr).enumerate() {
            let p = t[i & 1];
            c[0] = ((b + p) >> 2).min(255) as u8;
            c[1] = ((r + p) >> 2).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    /// 10 bitov na 8: zaokrúhlenie, nasýtenie, obmedzený rozsah (64 → 16, 940 → 235) a striedanie Cb/Cr.
    #[test]
    fn do_8_bitov_desat() {
        let v: [u16; 8] = [0, 1, 2, 64, 513, 940, 1021, 1023];
        let mut c = [0u8; 8];
        u16::do_8_bitov(&v, 10, &mut c);
        assert_eq!(c, [0, 0, 1, 16, 128, 235, 255, 255]);
        let mut s = [0u8; 4];
        u16::do_8_bitov_striedavo(&[64, 960], &[512, 3], 10, &mut s);
        assert_eq!(s, [16, 128, 240, 1]);
        u16::do_8_bitov(&[17, 255, 300], 8, &mut c[..3]);
        assert_eq!(c[..3], [17, 255, 255]);
        let mut b = [0u8; 4];
        u8::do_8_bitov_striedavo(&[1, 2], &[3, 4], 8, &mut b);
        assert_eq!(b, [1, 3, 2, 4]);
    }

    /// Rozptyl 2 × 2 pri 10 bitoch: priemer štvorca 2 × 2 je presne v / 4, poloha (x0, y) posúva vzor, nasýtenie
    /// na 255, nepárna dĺžka, 8-bitové vzorky bez zmeny.
    #[test]
    fn rozptyl_desat_bitov() {
        for v in [0u16, 1, 2, 3, 513, 514, 515, 940, 1021, 1022, 1023] {
            let mut suma = 0u32;
            for y in 0..2 {
                let mut c = [0u8; 2];
                u16::do_8_bitov_rozptyl(&[v, v], 10, &mut c, 0, y);
                suma += c.iter().map(|&x| u32::from(x)).sum::<u32>();
            }
            if v < 1021 {
                assert_eq!(suma, u32::from(v), "v = {v}: súčet štvorca 2 × 2 = 4 · v / 4");
            } else {
                assert!(suma <= 4 * 255);
            }
        }
        // poloha: prahy [0, 2] / [3, 1]; nepárny začiatok x0 vymení poradie
        let mut c = [0u8; 3];
        u16::do_8_bitov_rozptyl(&[2, 2, 2], 10, &mut c, 0, 0);
        assert_eq!(c, [0, 1, 0]);
        u16::do_8_bitov_rozptyl(&[2, 2, 2], 10, &mut c, 1, 0);
        assert_eq!(c, [1, 0, 1]);
        u16::do_8_bitov_rozptyl(&[1, 1, 1], 10, &mut c, 0, 1);
        assert_eq!(c, [1, 0, 1]);
        let mut s = [0u8; 4];
        u16::do_8_bitov_striedavo_rozptyl(&[2, 2], &[1023, 1], 10, &mut s, 0, 1);
        assert_eq!(s, [1, 255, 0, 0]);
        let mut b = [0u8; 3];
        u8::do_8_bitov_rozptyl(&[7, 8, 9], 8, &mut b, 1, 1);
        assert_eq!(b, [7, 8, 9]);
    }

    /// 16-bitové odtlačky pri hĺbke 8 sa rovnajú 8-bitovým (rovnaké bajty).
    #[test]
    fn odtlacky_16_pri_hlbke_8_ako_8_bitove() {
        let d8: Vec<u8> = (0..12 * 7).map(|i| (i * 37 % 251) as u8).collect();
        let d16: Vec<u16> = d8.iter().map(|&v| u16::from(v)).collect();
        assert_eq!(u16::md5(&d16, 10, 7, 12, 8), u8::md5(&d8, 10, 7, 12, 8));
        assert_eq!(u16::crc(&d16, 10, 7, 12, 8), u8::crc(&d8, 10, 7, 12, 8));
        assert_eq!(u16::sucet(&d16, 10, 7, 12, 8), u8::sucet(&d8, 10, 7, 12, 8));
    }
}
