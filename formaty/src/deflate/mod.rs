//! DEFLATE (RFC 1951), obal zlib (RFC 1950) a gzip (RFC 1952) – vlastný dekodér aj kodér.
//!
//! Na DEFLATE stojí PNG, TIFF (kompresia Deflate) aj OpenEXR (ZIP, ZIPS) a profily ICC v PNG; gzip rozbaľuje
//! programy XMLTV (`.xml.gz`) pre prehrávač LÝRA (`lyra-iptv`, úloha I1) – **po kúskoch** s oknom 32 KiB
//! ([`rozbal_prudom`], [`gzip_rozbal_prudom`]), aby súbor so stovkami MB nebol v pamäti celý.
//!
//! - **Dekodér** ([`rozbal`]) číta dvojúrovňovou tabuľkou Huffmanových kódov (prvých 10 bitov priamo, dlhšie
//!   kódy cez malé podtabuľky) a stráži limit výstupu – „kompresná bomba“ skončí chybou, nie vyčerpaním pamäte.
//! - **Kodér** ([`zbal`]) hľadá opakovania (LZ77) reťazou rozptylovej tabuľky s odloženým výberom („lazy
//!   matching“); každý blok dostane vlastné Huffmanove kódy a z troch spôsobov (uložený, pevný, dynamický)
//!   sa vyberie najmenší. Úroveň 0–9 mení len hĺbku hľadania, nikdy výsledok rozbalenia.

pub(crate) mod rozbal;
mod zbal;

pub use rozbal::{rozbal, rozbal_do, rozbal_prudom};
pub use zbal::zbal;

use crate::kontrola::{Adler32, Crc32, adler32, crc32};
use orchidea_jadro::{Chyba, Vysledok};

/// Základ dĺžky pre kódy 257–285 a počet doplnkových bitov (RFC 1951, 3.2.5).
pub(crate) const ZAKLAD_DLZKY: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195,
    227, 258,
];
pub(crate) const BITY_DLZKY: [u8; 29] =
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
/// Základ vzdialenosti pre kódy 0–29 a počet doplnkových bitov.
pub(crate) const ZAKLAD_VZDIALENOSTI: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
    4097, 6145, 8193, 12289, 16385, 24577,
];
pub(crate) const BITY_VZDIALENOSTI: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// Poradie dĺžok kódov pre kódovanie dĺžok v dynamickom bloku.
pub(crate) const PORADIE_DLZOK: [usize; 19] =
    [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// Pevné dĺžky kódov (RFC 1951, 3.2.6).
pub(crate) fn pevne_dlzky() -> ([u8; 288], [u8; 32]) {
    let mut l = [0u8; 288];
    for (i, x) in l.iter_mut().enumerate() {
        *x = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    (l, [5u8; 32])
}

/// Rozbalí údaje zlib (RFC 1950): hlavička, DEFLATE, kontrolný súčet Adler-32. `limit` je najväčšia dovolená
/// dĺžka výsledku.
pub fn zlib_rozbal(data: &[u8], limit: usize) -> Vysledok<Vec<u8>> {
    let mut von = Vec::new();
    zlib_rozbal_do(data, limit, &mut von)?;
    Ok(von)
}

/// Ako [`zlib_rozbal`], výsledok sa pridá na koniec `von`.
pub fn zlib_rozbal_do(data: &[u8], limit: usize, von: &mut Vec<u8>) -> Vysledok<usize> {
    if data.len() < 6 {
        return Err(Chyba::PoskodeneData("zlib: príliš krátke údaje".into()));
    }
    let (cmf, flg) = (data[0], data[1]);
    if cmf & 0x0F != 8 || cmf >> 4 > 7 {
        return Err(Chyba::PoskodeneData(format!("zlib: neznáma metóda {cmf:#04x}")));
    }
    if !((cmf as u16) << 8 | flg as u16).is_multiple_of(31) {
        return Err(Chyba::PoskodeneData("zlib: chybná kontrola hlavičky".into()));
    }
    if flg & 0x20 != 0 {
        return Err(Chyba::PoskodeneData("zlib: preddefinovaný slovník nie je dovolený".into()));
    }
    let zaciatok = von.len();
    let precitane = rozbal_do(&data[2..], limit, von)?;
    let koniec = 2 + precitane;
    if data.len() < koniec + 4 {
        return Err(Chyba::PoskodeneData("zlib: chýba kontrolný súčet".into()));
    }
    let ocakavany = u32::from_be_bytes([data[koniec], data[koniec + 1], data[koniec + 2], data[koniec + 3]]);
    let mut a = Adler32::novy();
    a.pridaj(&von[zaciatok..]);
    if a.hodnota() != ocakavany {
        return Err(Chyba::PoskodeneData("zlib: kontrolný súčet Adler-32 nesedí".into()));
    }
    Ok(koniec + 4)
}

/// Značka začiatku člena gzip (RFC 1952, 2.3.1: ID1, ID2).
const ZNACKA_GZIP: [u8; 2] = [0x1F, 0x8B];

/// Rozbalí údaje **gzip** (RFC 1952) po kúskoch: každý člen (hlavička s príznakmi FTEXT, FHCRC, FEXTRA, FNAME,
/// FCOMMENT; DEFLATE; pätička CRC-32 a ISIZE = dĺžka mod 2³²) sa overí; viac členov za sebou (2.2) dá jeden výsledok.
/// Hotové údaje dostane `kam` ([`rozbal_prudom`] – v pamäti ostáva okno 32 KiB); najviac `limit` bajtov výsledku
/// spolu. Za posledným členom smú byť len nulové bajty (výplň). Vráti počet bajtov výsledku.
pub fn gzip_rozbal_prudom(
    data: &[u8],
    limit: usize,
    kam: &mut dyn FnMut(&[u8]) -> Vysledok<()>,
) -> Vysledok<usize> {
    let mut i = 0;
    let mut spolu = 0usize;
    loop {
        let (precitane, vyrobene) = gzip_clen(&data[i..], limit - spolu, kam)?;
        i += precitane;
        spolu += vyrobene;
        let zvysok = &data[i..];
        if zvysok.iter().all(|&b| b == 0) {
            return Ok(spolu);
        }
        if !zvysok.starts_with(&ZNACKA_GZIP) {
            return Err(Chyba::PoskodeneData("gzip: za posledným členom sú cudzie údaje".into()));
        }
    }
}

/// Rozbalí celé údaje gzip do pamäte (najviac `limit` bajtov) – pozri [`gzip_rozbal_prudom`].
pub fn gzip_rozbal(data: &[u8], limit: usize) -> Vysledok<Vec<u8>> {
    let mut von = Vec::new();
    gzip_rozbal_prudom(data, limit, &mut |kus| {
        von.extend_from_slice(kus);
        Ok(())
    })?;
    Ok(von)
}

/// Jeden člen gzip → (prečítané bajty vstupu, bajty výsledku).
fn gzip_clen(d: &[u8], limit: usize, kam: &mut dyn FnMut(&[u8]) -> Vysledok<()>) -> Vysledok<(usize, usize)> {
    let kratke = || Chyba::PoskodeneData("gzip: údaje sú neúplné".into());
    if d.len() < 18 {
        return Err(kratke());
    }
    if d[..2] != ZNACKA_GZIP {
        return Err(Chyba::PoskodeneData("gzip: chýba značka 1F 8B".into()));
    }
    if d[2] != 8 {
        return Err(Chyba::PoskodeneData(format!("gzip: neznáma metóda kompresie {}", d[2])));
    }
    let priznaky = d[3];
    if priznaky & 0xE0 != 0 {
        // 2.3.1.2: rezervované bity musia byť nulové, inak chyba
        return Err(Chyba::PoskodeneData("gzip: rezervované príznaky hlavičky".into()));
    }
    let mut i = 10;
    if priznaky & 0x04 != 0 {
        // FEXTRA: XLEN a toľko bajtov
        let x = d.get(i..i + 2).ok_or_else(kratke)?;
        i += 2 + u16::from_le_bytes([x[0], x[1]]) as usize;
    }
    for bit in [0x08u8, 0x10] {
        // FNAME, FCOMMENT: text ukončený nulou
        if priznaky & bit != 0 {
            let nula = d.get(i..).and_then(|z| z.iter().position(|&b| b == 0)).ok_or_else(kratke)?;
            i += nula + 1;
        }
    }
    if priznaky & 0x02 != 0 {
        // FHCRC: dolných 16 bitov CRC-32 celej hlavičky pred ním
        let h = d.get(i..i + 2).ok_or_else(kratke)?;
        if u16::from_le_bytes([h[0], h[1]]) as u32 != crc32(&d[..i]) & 0xFFFF {
            return Err(Chyba::PoskodeneData("gzip: kontrolný súčet hlavičky nesedí".into()));
        }
        i += 2;
    }
    let telo = d.get(i..).ok_or_else(kratke)?;
    let mut crc = Crc32::novy();
    let (precitane, vyrobene) = rozbal_prudom(telo, limit, &mut |kus| {
        crc.pridaj(kus);
        kam(kus)
    })?;
    let p = telo.get(precitane..precitane + 8).ok_or_else(kratke)?;
    let ocakavany = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
    let dlzka = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
    if crc.hodnota() != ocakavany {
        return Err(Chyba::PoskodeneData("gzip: kontrolný súčet CRC-32 nesedí".into()));
    }
    if vyrobene as u32 != dlzka {
        return Err(Chyba::PoskodeneData("gzip: dĺžka v pätičke nesedí".into()));
    }
    Ok((i + precitane + 8, vyrobene))
}

/// Zbalí údaje do formátu zlib s úrovňou 0–9 (6 je bežná rovnováha rýchlosti a veľkosti).
pub fn zlib_zbal(data: &[u8], uroven: u8) -> Vec<u8> {
    let uroven = uroven.min(9);
    let flevel = match uroven {
        0 | 1 => 0,
        2..=5 => 1,
        6 => 2,
        _ => 3,
    };
    let cmf = 0x78u8; // metóda 8, okno 32 kB
    let mut flg = flevel << 6;
    flg += (31 - ((cmf as u16) << 8 | flg as u16) % 31) as u8 % 31;
    let mut von = vec![cmf, flg];
    von.extend_from_slice(&zbal(data, uroven));
    von.extend_from_slice(&adler32(data).to_be_bytes());
    von
}

#[cfg(test)]
mod testy {
    use super::*;
    use orchidea_jadro::nahoda::Nahoda;

    fn vzorky() -> Vec<Vec<u8>> {
        let mut n = Nahoda::zo_semienka(1951);
        let mut v =
            vec![Vec::new(), vec![0], b"a".to_vec(), b"abcabcabcabcabcabcabc".to_vec(), vec![7u8; 100_000]];
        v.push((0..70_000).map(|_| n.dalsie() as u8).collect());
        // text s opakovaniami a dlhými vzdialenosťami
        let slova = ["orchidea ", "skleník ", "lýra ", "dlaždica ", "pyramída ", "\n"];
        let mut t = Vec::new();
        for _ in 0..40_000 {
            t.extend_from_slice(slova[n.mensie_ako(6) as usize].as_bytes());
        }
        v.push(t);
        // obrazové riadky s malými zmenami
        let mut o = Vec::new();
        for y in 0..300u32 {
            for x in 0..900u32 {
                o.push(((x / 7 + y / 5) % 256) as u8 ^ (n.mensie_ako(16) == 0) as u8);
            }
        }
        v.push(o);
        v
    }

    #[test]
    fn tam_a_spat_kazda_uroven() {
        for data in vzorky() {
            for uroven in 0..=9 {
                let z = zlib_zbal(&data, uroven);
                assert_eq!(zlib_rozbal(&z, data.len()).unwrap(), data, "úroveň {uroven}, {} B", data.len());
            }
        }
    }

    #[test]
    fn vyssia_uroven_nie_je_vacsia() {
        let data = &vzorky()[6];
        let z1 = zlib_zbal(data, 1).len();
        let z9 = zlib_zbal(data, 9).len();
        assert!(z9 <= z1, "{z9} > {z1}");
        assert!(z9 * 4 < data.len(), "text sa má stlačiť aspoň 4×: {z9} z {}", data.len());
    }

    #[test]
    fn limit_vystupu_zastavi_bombu() {
        let data = vec![0u8; 10_000_000];
        let z = zlib_zbal(&data, 6);
        assert!(z.len() < 20_000);
        assert!(matches!(zlib_rozbal(&z, 1_000_000), Err(Chyba::Limit(_))));
        assert_eq!(zlib_rozbal(&z, 10_000_000).unwrap().len(), 10_000_000);
    }

    #[test]
    fn poskodene_udaje_su_chyba() {
        let z = zlib_zbal(b"orchidea orchidea orchidea", 6);
        let mut zle = z.clone();
        let k = zle.len() - 1;
        zle[k] ^= 1;
        assert!(zlib_rozbal(&zle, 1000).is_err());
        assert!(zlib_rozbal(&z[..z.len() - 5], 1000).is_err());
        assert!(zlib_rozbal(&[0x78, 0x9C], 1000).is_err());
    }

    /// Člen gzip s hlavičkou podľa príznakov (meno, poznámka, FEXTRA, FHCRC) okolo toku DEFLATE.
    fn gzip_clen_s(data: &[u8], uroven: u8, priznaky: u8) -> Vec<u8> {
        let mut v = vec![0x1F, 0x8B, 8, priznaky, 0, 0, 0, 0, 2, 3];
        if priznaky & 0x04 != 0 {
            v.extend_from_slice(&[4, 0, b'L', b'Y', 0, 0]);
        }
        if priznaky & 0x08 != 0 {
            v.extend_from_slice(b"program.xml\0");
        }
        if priznaky & 0x10 != 0 {
            v.extend_from_slice(b"EPG\0");
        }
        if priznaky & 0x02 != 0 {
            let c = crc32(&v) as u16;
            v.extend_from_slice(&c.to_le_bytes());
        }
        v.extend_from_slice(&zbal(data, uroven));
        v.extend_from_slice(&crc32(data).to_le_bytes());
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v
    }

    /// I1 (LÝRA, program XMLTV): rozbalenie po kúskoch dá to isté ako celé, kúsky sú ohraničené a okno 32 KiB
    /// stačí aj pre najdlhšie spätné odkazy.
    #[test]
    fn po_kuskoch_rovnako_ako_cele() {
        for data in vzorky() {
            for uroven in [0, 1, 6, 9] {
                let z = zbal(&data, uroven);
                let mut von = Vec::new();
                let mut najvacsi = 0;
                let (precitane, vyrobene) = rozbal_prudom(&z, data.len(), &mut |kus| {
                    najvacsi = najvacsi.max(kus.len());
                    von.extend_from_slice(kus);
                    Ok(())
                })
                .unwrap();
                assert_eq!((precitane, vyrobene), (z.len(), data.len()));
                assert_eq!(von, data, "úroveň {uroven}, {} B", data.len());
                assert!(najvacsi <= 256 * 1024 + 70_000, "kúsok {najvacsi} B");
            }
        }
        // bomba: 20 MB núl sa zastaví limitom; po kúskoch nikdy nie je v pamäti celá
        let z = zbal(&vec![0u8; 20_000_000], 6);
        let mut spolu = 0;
        let r = rozbal_prudom(&z, 5_000_000, &mut |kus| {
            spolu += kus.len();
            Ok(())
        });
        assert!(matches!(r, Err(Chyba::Limit(_))));
        assert!(spolu <= 5_000_000);
        // chyba príjemcu zastaví rozbaľovanie
        let mut volani = 0;
        let r = rozbal_prudom(&z, usize::MAX, &mut |_| {
            volani += 1;
            Err(Chyba::Limit("stačí".into()))
        });
        assert!(matches!(r, Err(Chyba::Limit(t)) if t == "stačí"));
        assert_eq!(volani, 1);
    }

    #[test]
    fn gzip_hlavicky_clenovia_a_patka() {
        let data = &vzorky()[6];
        for priznaky in [0u8, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1E] {
            let g = gzip_clen_s(data, 6, priznaky);
            assert_eq!(&gzip_rozbal(&g, data.len()).unwrap(), data, "príznaky {priznaky:#04x}");
        }
        // dva členy za sebou a nulová výplň na konci (RFC 1952, 2.2)
        let mut g = gzip_clen_s(b"prvy ", 9, 0x08);
        g.extend(gzip_clen_s(b"druhy", 1, 0));
        g.extend_from_slice(&[0, 0, 0]);
        assert_eq!(gzip_rozbal(&g, 100).unwrap(), b"prvy druhy");
        assert!(matches!(gzip_rozbal(&g, 7), Err(Chyba::Limit(_))), "limit platí pre všetky členy spolu");
        // poškodenia
        let g = gzip_clen_s(b"orchidea", 6, 0x02);
        let n = g.len();
        for (poloha, co) in [(n - 5, "dĺžka"), (n - 8, "CRC-32"), (11, "CRC hlavičky"), (2, "metóda")] {
            let mut zly = g.clone();
            zly[poloha] ^= 1;
            assert!(gzip_rozbal(&zly, 100).is_err(), "{co}");
        }
        let mut zly = g.clone();
        zly[3] |= 0x20;
        assert!(gzip_rozbal(&zly, 100).is_err(), "rezervovaný príznak");
        let mut zly = g.clone();
        zly.extend_from_slice(b"cudzie");
        assert!(gzip_rozbal(&zly, 100).is_err(), "údaje za koncom");
        for k in 0..g.len() {
            assert!(gzip_rozbal(&g[..k], 100).is_err(), "skrátené na {k} B");
        }
        // nezávislý kodér: Python 3 gzip.compress(…, compresslevel=9, mtime=0)
        let z = [
            0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0xFF, 0xB3, 0x29, 0x29, 0xB3, 0xCB, 0x2F,
            0x4A, 0xCE, 0xC8, 0x4C, 0x49, 0x4D, 0x54, 0xC8, 0xA9, 0x2C, 0x4A, 0x54, 0x40, 0xE1, 0xD9, 0xE8,
            0x03, 0xE5, 0xB9, 0x00, 0xA8, 0x18, 0xAF, 0x0C, 0x25, 0x00, 0x00, 0x00,
        ];
        assert_eq!(gzip_rozbal(&z, 100).unwrap(), b"<tv>orchidea lyra orchidea lyra</tv>\n");
    }

    #[test]
    fn znamy_tok_zo_zlib() {
        // „hello hello hello“ zbalené nástrojom zlib (úroveň 9) – nezávislý kodér
        let z =
            [0x78, 0xDA, 0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57, 0xC8, 0x40, 0x90, 0x00, 0x3A, 0x2E, 0x06, 0x7D];
        assert_eq!(zlib_rozbal(&z, 100).unwrap(), b"hello hello hello");
    }
}
