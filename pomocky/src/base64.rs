//! Kódovanie Base64 podľa **RFC 4648**: §4 (abeceda A–Z, a–z, 0–9, „+“, „/“, doplnenie „=“) a §5 Base64url
//! (namiesto „+“ a „/“ znaky „-“ a „_“, bez doplnenia – telá tokenov JWT).
//!
//! Dve čítania:
//! - [`dekoduj`] – **presné**: dĺžka násobkom 4, najviac dve „=“ len na konci, žiadne iné znaky (certifikáty,
//!   šifrované hlásenia, polia JSON);
//! - [`dekoduj_volne`] – **zhovievavé**: biele znaky preskočí a pri prvom „=“ skončí (vložené obaly v značkách
//!   zvuku, text zo služieb, ktoré zalamujú riadky).
//!
//! Zdroj: zjednotené kópie z `orchidea-siet` (`korene.rs`), `sklenik-korene` (`hlasenia.rs`) a `orchidea-media`
//! (`znacky.rs`) v H423 – správanie každej je zachované bit po bite (`tests/zhoda_so_starymi.rs`).

/// Abeceda Base64 (RFC 4648 §4, tabuľka 1).
pub const ABECEDA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// Abeceda Base64url (RFC 4648 §5, tabuľka 2).
pub const ABECEDA_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Hodnota znaku abecedy §4 (0–63); iný znak → `None`.
pub const fn hodnota(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn zakoduj_abecedou(d: &[u8], abeceda: &[u8; 64], doplnenie: bool) -> String {
    let mut v = String::with_capacity(d.len().div_ceil(3) * 4);
    for k in d.chunks(3) {
        let b = [k[0], *k.get(1).unwrap_or(&0), *k.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= k.len() {
                v.push(abeceda[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else if doplnenie {
                v.push('=');
            }
        }
    }
    v
}

/// Base64 (RFC 4648 §4) s doplnením „=“.
pub fn zakoduj(d: &[u8]) -> String {
    zakoduj_abecedou(d, ABECEDA, true)
}

/// Base64url (RFC 4648 §5) bez doplnenia.
pub fn zakoduj_url(d: &[u8]) -> String {
    zakoduj_abecedou(d, ABECEDA_URL, false)
}

/// Presné čítanie Base64 (RFC 4648 §4): dĺžka násobkom 4, najviac dve „=“ len na konci, bez medzier; inak `None`.
/// Nevyužité bity posledného znaku sa nekontrolujú (RFC 4648 §3.5 to dovoľuje).
pub fn dekoduj(t: &str) -> Option<Vec<u8>> {
    let b = t.as_bytes();
    if !b.len().is_multiple_of(4) {
        return None;
    }
    let mut v = Vec::with_capacity(b.len() / 4 * 3);
    let posledny = b.len() / 4;
    for (i, k) in b.chunks_exact(4).enumerate() {
        let doplnenie = k.iter().rev().take_while(|&&c| c == b'=').count();
        if doplnenie > 2 || (doplnenie > 0 && i + 1 != posledny) {
            return None;
        }
        let mut n = 0u32;
        for &c in &k[..4 - doplnenie] {
            n = (n << 6) | u32::from(hodnota(c)?);
        }
        n <<= 6 * doplnenie as u32;
        v.extend_from_slice(&n.to_be_bytes()[1..4 - doplnenie]);
    }
    Some(v)
}

/// Zhovievavé čítanie Base64 (abeceda §4): medzera, tabulátor, CR a LF sa preskočia, prvé „=“ ukončí čítanie,
/// neúplná posledná skupina sa dočíta (bez kontroly dĺžky); iný znak → `None`.
pub fn dekoduj_volne(d: &[u8]) -> Option<Vec<u8>> {
    let mut vysl = Vec::with_capacity(d.len() / 4 * 3);
    let (mut zasobnik, mut bitov) = (0u32, 0u32);
    for &b in d {
        let v = match b {
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => hodnota(b)?,
        };
        zasobnik = (zasobnik << 6) | u32::from(v);
        bitov += 6;
        if bitov >= 8 {
            bitov -= 8;
            vysl.push((zasobnik >> bitov) as u8);
            zasobnik &= (1 << bitov) - 1;
        }
    }
    Some(vysl)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// RFC 4648 §10 – skúšobné vektory.
    const VEKTORY: [(&str, &str); 7] = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];

    #[test]
    fn vektory_rfc4648() {
        for (a, b) in VEKTORY {
            assert_eq!(zakoduj(a.as_bytes()), b);
            assert_eq!(zakoduj_url(a.as_bytes()), b.trim_end_matches('='));
            assert_eq!(dekoduj(b).unwrap(), a.as_bytes());
            assert_eq!(dekoduj_volne(b.as_bytes()).unwrap(), a.as_bytes());
        }
        let d: Vec<u8> = (0..=255).collect();
        assert_eq!(dekoduj(&zakoduj(&d)).unwrap(), d);
        assert_eq!(zakoduj_url(&[0xFB, 0xFF]), "-_8");
    }

    #[test]
    fn presne_a_zhovievave_citanie() {
        for zly in ["Zm9", "Zm=v", "Z!9v", "Z===", "Zg==Zg==", "Zm9v Zg==", "-_8="] {
            assert_eq!(dekoduj(zly), None, "{zly}");
        }
        assert_eq!(dekoduj_volne(b"U3By\nw6F2eQ").unwrap(), "Správy".as_bytes());
        assert_eq!(dekoduj_volne(b"Zm9v=ignorovane!").unwrap(), b"foo");
        assert_eq!(dekoduj_volne(b"Zm9v!"), None);
    }
}
