//! **H423:** zhoda spoločných pomôcok so staršími kópiami bit po bite.
//!
//! Každá funkcia `stara_*` je doslovná kópia implementácie, ktorú H423 nahradila volaním `orchidea-pomocky`
//! (miesto pôvodu je v komentári). Skúšky porovnajú starú a novú na známych vektoroch (CRC-32 „123456789“,
//! RFC 4648 §10, dátumy okolo prestupných rokov, 1970, 2038 a 2100) aj na veľkom množstve vygenerovaných vstupov.
//! Staré kópie tu ostávajú ako rozhodca – keby sa spoločná pomôcka niekedy zmenila, skúška to hneď ukáže.

use orchidea_pomocky::{base64, crc32, datum};

// ---------------------------------------------------------------------------------------------------------------
// CRC-32
// ---------------------------------------------------------------------------------------------------------------

/// `pismo/src/png.rs` (a cez neho `sklenik/klic/src/s3.rs`) a `sklenik/korene/src/zip.rs` – tabuľka po bajtoch.
fn stara_crc_tabulka(data: &[u8]) -> u32 {
    const CRC: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut n = 0;
        while n < 256 {
            let mut c = n as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            t[n] = c;
            n += 1;
        }
        t
    };
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = CRC[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// `sklenik/sadic/src/zip.rs` – tabuľka počítaná za behu, priebežný výpočet.
struct StaraCrcSadic {
    t: [u32; 256],
    c: u32,
}

impl StaraCrcSadic {
    fn novy() -> StaraCrcSadic {
        let t = std::array::from_fn(|i| {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            c
        });
        StaraCrcSadic { t, c: 0xFFFF_FFFF }
    }
    fn pridaj(&mut self, data: &[u8]) {
        for &b in data {
            self.c = self.t[((self.c ^ b as u32) & 0xFF) as usize] ^ (self.c >> 8);
        }
    }
    fn hodnota(&self) -> u32 {
        !self.c
    }
}

/// `sklenik/sadic/src/f2fs.rs` – po bitoch, bez negácie (ako `f2fs_cal_crc32`).
fn stara_crc_f2fs(mut c: u32, d: &[u8]) -> u32 {
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    c
}

/// `lyra/pozrete/src/fronta.rs` – po bitoch.
fn stara_crc_pozrete(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// Pseudonáhodné bajty (xorshift64*) – opakovateľné na každom stroji.
fn bajty(n: usize, mut s: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            s ^= s >> 12;
            s ^= s << 25;
            s ^= s >> 27;
            (s.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8
        })
        .collect()
}

#[test]
fn crc32_ako_stare_kopie() {
    let mut vstupy: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"123456789".to_vec(),
        b"IEND".to_vec(),
        vec![0; 32],
        vec![0xFF; 32],
        b"The quick brown fox jumps over the lazy dog".to_vec(),
    ];
    for n in 0..300 {
        vstupy.push(bajty(n, n as u64 + 1));
    }
    vstupy.push(bajty(1 << 20, 7));
    for v in &vstupy {
        let nova = crc32::crc32(v);
        assert_eq!(nova, stara_crc_tabulka(v), "dĺžka {}", v.len());
        assert_eq!(nova, stara_crc_pozrete(v), "dĺžka {}", v.len());
        let mut s = StaraCrcSadic::novy();
        let mut n = crc32::Crc32::novy();
        for k in v.chunks(13) {
            s.pridaj(k);
            n.pridaj(k);
        }
        assert_eq!(n.hodnota(), s.hodnota());
        for zaciatok in [0, 0xF2F5_2010, 0xFFFF_FFFF, 0x1234_5678] {
            assert_eq!(crc32::pokracuj(zaciatok, v), stara_crc_f2fs(zaciatok, v));
        }
    }
    assert_eq!(crc32::crc32(b"123456789"), 0xCBF4_3926);
}

// ---------------------------------------------------------------------------------------------------------------
// Base64
// ---------------------------------------------------------------------------------------------------------------

/// `siet/src/korene.rs` – presné čítanie.
fn stara_b64_siet(t: &str) -> Option<Vec<u8>> {
    let hodnota = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let b = t.trim_end_matches('=').as_bytes();
    if !t.len().is_multiple_of(4) || t.len() - b.len() > 2 {
        return None;
    }
    let mut v = Vec::with_capacity(b.len() * 3 / 4);
    for kus in b.chunks(4) {
        let mut x = 0u32;
        for (i, &c) in kus.iter().enumerate() {
            x |= (hodnota(c)? as u32) << (18 - 6 * i);
        }
        let n = kus.len() * 6 / 8;
        v.extend_from_slice(&x.to_be_bytes()[1..1 + n]);
    }
    Some(v)
}

const STARA_ABECEDA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `sklenik/korene/src/hlasenia.rs` – zápis.
fn stara_b64_korene(d: &[u8]) -> String {
    let mut v = String::with_capacity(d.len().div_ceil(3) * 4);
    for k in d.chunks(3) {
        let b = [k[0], *k.get(1).unwrap_or(&0), *k.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= k.len() {
                v.push(STARA_ABECEDA[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                v.push('=');
            }
        }
    }
    v
}

/// `sklenik/korene/src/hlasenia.rs` – presné čítanie.
fn stara_z_b64_korene(t: &str) -> Option<Vec<u8>> {
    let b = t.as_bytes();
    if !b.len().is_multiple_of(4) {
        return None;
    }
    let hodnota = |c: u8| STARA_ABECEDA.iter().position(|&x| x == c).map(|p| p as u32);
    let mut v = Vec::with_capacity(b.len() / 4 * 3);
    for (i, k) in b.chunks(4).enumerate() {
        let posledny = i == b.len() / 4 - 1;
        let doplnenie = k.iter().rev().take_while(|&&c| c == b'=').count();
        if doplnenie > 2 || (doplnenie > 0 && !posledny) {
            return None;
        }
        let mut n = 0u32;
        for &c in &k[..4 - doplnenie] {
            n = (n << 6) | hodnota(c)?;
        }
        n <<= 6 * doplnenie as u32;
        let bajty = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        v.extend_from_slice(&bajty[..3 - doplnenie]);
    }
    Some(v)
}

/// `media/src/znacky.rs` – zhovievavé čítanie (bez limitu veľkosti, ten ostal v `media`).
fn stara_b64_media(d: &[u8]) -> Option<Vec<u8>> {
    let mut vysl = Vec::with_capacity(d.len() / 4 * 3);
    let (mut zasobnik, mut bitov) = (0u32, 0u32);
    for &b in d {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        zasobnik = (zasobnik << 6) | v as u32;
        bitov += 6;
        if bitov >= 8 {
            bitov -= 8;
            vysl.push((zasobnik >> bitov) as u8);
            zasobnik &= (1 << bitov) - 1;
        }
    }
    Some(vysl)
}

/// `sklenik/klic/src/s3.rs` a skúšky balíka `lyra-s3` – Base64url bez doplnenia.
fn stara_b64url(d: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for k in d.chunks(3) {
        let x = k.iter().enumerate().fold(0u32, |x, (i, &b)| x | (b as u32) << (16 - 8 * i));
        for i in 0..=k.len() {
            s.push(A[(x >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

#[test]
fn base64_vektory_rfc4648_ako_stare_kopie() {
    for (a, b) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(base64::zakoduj(a.as_bytes()), b);
        assert_eq!(stara_b64_korene(a.as_bytes()), b);
        assert_eq!(base64::dekoduj(b), stara_b64_siet(b));
        assert_eq!(base64::dekoduj(b), stara_z_b64_korene(b));
        assert_eq!(base64::dekoduj_volne(b.as_bytes()), stara_b64_media(b.as_bytes()));
        assert_eq!(base64::dekoduj(b).unwrap(), a.as_bytes());
    }
}

#[test]
fn base64_zapis_ako_stare_kopie() {
    for n in 0..300 {
        let d = bajty(n, 1000 + n as u64);
        assert_eq!(base64::zakoduj(&d), stara_b64_korene(&d));
        assert_eq!(base64::zakoduj_url(&d), stara_b64url(&d));
    }
}

/// Všetky reťazce do dĺžky 6 nad abecedou, ktorá obsahuje platné znaky, „=“, medzery aj zlé znaky – presné
/// čítanie sa musí zhodovať s oboma starými (siet, korene), zhovievavé so starým z `media`.
#[test]
fn base64_citanie_ako_stare_kopie_na_vsetkych_kratkych_retazcoch() {
    let znaky = b"AZgh09+/=\n !-_";
    let mut retazec = Vec::new();
    fn kazdy(retazec: &mut Vec<u8>, znaky: &[u8], zostava: usize, f: &mut dyn FnMut(&[u8])) {
        f(retazec);
        if zostava == 0 {
            return;
        }
        for &z in znaky {
            retazec.push(z);
            kazdy(retazec, znaky, zostava - 1, f);
            retazec.pop();
        }
    }
    let mut pocet = 0u64;
    kazdy(&mut retazec, znaky, 6, &mut |r| {
        let t = std::str::from_utf8(r).unwrap();
        let nova = base64::dekoduj(t);
        assert_eq!(nova, stara_b64_siet(t), "{t:?}");
        assert_eq!(nova, stara_z_b64_korene(t), "{t:?}");
        assert_eq!(base64::dekoduj_volne(r), stara_b64_media(r), "{t:?}");
        pocet += 1;
    });
    assert!(pocet > 8_000_000, "{pocet}");
    // dlhé údaje tam a späť
    let d = bajty(100_000, 3);
    let t = base64::zakoduj(&d);
    assert_eq!(base64::dekoduj(&t), stara_b64_siet(&t));
    assert_eq!(base64::dekoduj(&t).unwrap(), d);
}

// ---------------------------------------------------------------------------------------------------------------
// Dátum
// ---------------------------------------------------------------------------------------------------------------

/// „civil from days“ s `rem_euclid` – `sklenik/korene/src/cas.rs` (rok `i32`), `lokalizacia/src/kalendar.rs`,
/// `lyra/mpv/build.rs`, `sklenik/klic/src/hybrid.rs`.
fn stary_datum_rem(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// „civil from days“ s `z - era * 146 097` – `pohlad/src/kos.rs`, `sklenik/zberac/src/main.rs`,
/// `sklenik/korene/src/krajiny.rs`, `sklenik/klic/src/hyfa_zdravie.rs`, `sklenik/sadic/src/oddiely.rs`.
fn stary_datum_odcitanie(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `sklenik/klic/src/cierna_skrinka.rs` – rok sa zvýši až na konci.
fn stary_datum_cierna(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// „days from civil“ s `(m + 9) % 12` – `sklenik/korene/src/cas.rs`, `siet/src/x509.rs`,
/// `sklenik/zberac/src/main.rs`, `lokalizacia/src/kalendar.rs` (tam `rem_euclid(400)`).
fn stare_dni_modulo(r: i64, m: i64, d: i64) -> i64 {
    let r = r - i64::from(m <= 2);
    let era = r.div_euclid(400);
    let yoe = r - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// „days from civil“ s vetvou – `lyra-pozrete` (pole Retry-After), `lyra/iptv/src/xtream.rs`, `lyra/mpv/build.rs`.
fn stare_dni_vetva(rok: i64, mesiac: i64, den: i64) -> i64 {
    let r = if mesiac <= 2 { rok - 1 } else { rok };
    let era = r.div_euclid(400);
    let roku_ery = r - era * 400;
    let den_roka = (153 * (mesiac + if mesiac > 2 { -3 } else { 9 }) + 2) / 5 + den - 1;
    let den_ery = roku_ery * 365 + roku_ery / 4 - roku_ery / 100 + den_roka;
    era * 146_097 + den_ery - 719_468
}

/// `sklenik/korene/src/krajiny.rs` – posun roka aj mesiaca naraz.
fn stare_dni_krajiny(r: i64, m: i64, d: i64) -> i64 {
    let (r2, m2) = if m <= 2 { (r - 1, m + 9) } else { (r, m - 3) };
    let era = r2.div_euclid(400);
    let roe = r2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = roe * 365 + roe / 4 - roe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `lokalizacia/src/datum.rs` a `lyra/iptv/src/xmltv.rs` – prestupný rok.
fn stary_prestupny(rok: i64) -> bool {
    rok.rem_euclid(4) == 0 && (rok.rem_euclid(100) != 0 || rok.rem_euclid(400) == 0)
}

#[test]
fn datum_z_dni_ako_stare_kopie() {
    // každý deň od roku −800 do 4300 (1970, 2000, 2038, 2100, 2400 a všetky prestupné roky medzi nimi) …
    let mut dni: Vec<i64> = (datum::dni_z_datumu(-800, 1, 1)..datum::dni_z_datumu(4300, 1, 1)).collect();
    // … a vzdialené dni v oboch smeroch
    dni.extend((0..20_000i64).map(|i| i * 4_999_999_999 % 1_000_000_000_000 - 500_000_000_000));
    for &z in &dni {
        let (r, m, d) = datum::datum_z_dni(z);
        let nova = (r, i64::from(m), i64::from(d));
        assert_eq!(nova, stary_datum_rem(z), "{z}");
        assert_eq!(nova, stary_datum_odcitanie(z), "{z}");
        assert_eq!((r, m, d), stary_datum_cierna(z), "{z}");
    }
    assert_eq!(datum::datum_z_dni(0), (1970, 1, 1));
    assert_eq!(datum::datum_z_dni(24_855), (2038, 1, 19));
    assert_eq!(datum::datum_z_dni(47_540), (2100, 2, 28));
    assert_eq!(datum::datum_z_dni(47_541), (2100, 3, 1));
}

#[test]
fn dni_z_datumu_ako_stare_kopie() {
    // mesiace 0–14 (aj mimo rozsahu, kde sa staré kópie zhodujú) a dni 0–40 (aj „31. 2.“ a pod.)
    for rok in (-1200..=-1100).chain(1500..=2500).chain(9900..=10_100) {
        for m in 0..=14u32 {
            for d in 0..=40u32 {
                let nova = datum::dni_z_datumu(rok, m, d);
                let (mi, di) = (i64::from(m), i64::from(d));
                assert_eq!(nova, stare_dni_modulo(rok, mi, di), "{rok}-{m}-{d}");
                assert_eq!(nova, stare_dni_vetva(rok, mi, di), "{rok}-{m}-{d}");
                assert_eq!(nova, stare_dni_krajiny(rok, mi, di), "{rok}-{m}-{d}");
            }
        }
        assert_eq!(datum::je_prestupny(rok), stary_prestupny(rok), "{rok}");
    }
    assert_eq!(datum::dni_z_datumu(1970, 1, 1), 0);
    assert_eq!(datum::dni_z_datumu(2038, 1, 19), 24_855);
    assert_eq!(datum::dni_z_datumu(2100, 3, 1) - datum::dni_z_datumu(2100, 2, 28), 1);
    assert_eq!(datum::dni_z_datumu(2400, 3, 1) - datum::dni_z_datumu(2400, 2, 28), 2);
}
