//! Rozmer obrázka z hlavičky, bez dekódovania: malý súbor môže po rozbalení zabrať gigabajty.
//! PNG (W3C, 11.2.1), JPEG (ITU-T T.81, B.2.2), GIF89a, WebP (RFC 9649).

/// `None` = hlavička chýba alebo je pokazená, prípadne taký formát stránka neukáže.
pub fn rozmer(b: &[u8]) -> Option<(u32, u32)> {
    let be = |i: usize, n: usize| Some(b.get(i..i + n)?.iter().fold(0, |c, x| c << 8 | u32::from(*x)));
    let le = |i: usize, n: usize| Some(b.get(i..i + n)?.iter().rev().fold(0, |c, x| c << 8 | u32::from(*x)));
    match b {
        [0x89, b'P', b'N', b'G', ..] if b.get(12..16)? == b"IHDR" => Some((be(16, 4)?, be(20, 4)?)),
        [b'G', b'I', b'F', b'8', ..] => Some((le(6, 2)?, le(8, 2)?)),
        [b'R', b'I', b'F', b'F', ..] if b.get(8..12)? == b"WEBP" => match b.get(12..16)? {
            b"VP8 " => Some((le(26, 2)? & 0x3FFF, le(28, 2)? & 0x3FFF)),
            b"VP8L" => {
                let x = le(21, 4)?;
                Some(((x & 0x3FFF) + 1, (x >> 14 & 0x3FFF) + 1))
            }
            b"VP8X" => Some((le(24, 3)? + 1, le(27, 3)? + 1)),
            _ => None,
        },
        [0xFF, 0xD8, ..] => {
            let mut i = 2;
            loop {
                match (be(i, 1)?, be(i + 1, 1)?) {
                    // výplň pred značkou
                    (0xFF, 0xFF) => i += 1,
                    (0xFF, 0x01 | 0xD0..=0xD7) => i += 2,
                    // rozmer nesie začiatok snímky; C4, C8 a CC sú iné tabuľky
                    (0xFF, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) => {
                        return Some((be(i + 7, 2)?, be(i + 5, 2)?));
                    }
                    (0xFF, 0xD9 | 0xDA) => return None,
                    (0xFF, _) => i += 2 + be(i + 2, 2)?.max(2) as usize,
                    _ => return None,
                }
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozmery_z_hlaviciek() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0DIHDR".to_vec();
        png.extend([0, 0, 1, 64, 0, 0, 1, 224, 8, 2, 0, 0, 0]);
        assert_eq!(rozmer(&png), Some((320, 480)));
        assert_eq!(rozmer(&png[..20]), None, "useknutá hlavička");
        assert_eq!(rozmer(b"GIF89a\x40\x01\xE0\x01"), Some((320, 480)));
        let jpeg = b"\xFF\xD8\xFF\xE0\0\x04ab\xFF\xFF\xC4\0\x03x\xFF\xC2\0\x11\x08\x01\xE0\x01\x40\x03";
        assert_eq!(rozmer(jpeg), Some((320, 480)));
        assert_eq!(rozmer(b"\xFF\xD8\xFF\xDA\0\x04ab"), None);
        let webp = |druh: &[u8; 4], telo: &[u8]| [b"RIFF\0\0\0\0WEBP", &druh[..], &[0; 4], telo].concat();
        let vp8 = webp(b"VP8 ", b"\0\0\0\x9D\x01\x2A\x40\x01\xE0\x01");
        assert_eq!(rozmer(&vp8), Some((320, 480)));
        let x = (320u32 - 1) | (480 - 1) << 14;
        assert_eq!(rozmer(&webp(b"VP8L", &[&[0x2F][..], &x.to_le_bytes()].concat())), Some((320, 480)));
        assert_eq!(rozmer(&webp(b"VP8X", b"\0\0\0\0\x3F\x01\0\xDF\x01\0")), Some((320, 480)));
        assert_eq!((rozmer(b"<html>"), rozmer(b"")), (None, None));
    }
}
