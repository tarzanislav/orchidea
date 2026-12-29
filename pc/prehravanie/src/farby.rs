// SPDX-License-Identifier: Apache-2.0
//! Prevod farieb videa (jas a dve farebné zložky) na RGB: ktorá matica platí a aké má čísla.
//!
//! Čísla K_R a K_B sú z noriem ITU-R BT.601, BT.709 a BT.2020, rozsahy a kódy matíc z prílohy E noriem H.264 a HEVC.

use orchidea_hevc::PopisObrazu;
use orchidea_media::stopa::FarbaVidea;

/// Koľko bitov má vzorka videa a ako je uložená v textúre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hlbka {
    /// bajt na vzorku (NV12)
    Osem,
    /// horných 10 zo 16 bitov (P010)
    Desat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhHdr {
    /// filmy: prenosová charakteristika PQ (SMPTE ST 2084)
    Hdr10,
    /// vysielanie (ITU-R BT.2100)
    Hlg,
}

const PQ: u8 = 16;
const HLG: u8 = 18;

/// Je obraz v HDR? `None` = bežný obraz.
pub fn hdr(p: &PopisObrazu) -> Option<DruhHdr> {
    match p.farby?.1 {
        PQ => Some(DruhHdr::Hdr10),
        HLG => Some(DruhHdr::Hlg),
        _ => None,
    }
}

/// Popis obrazu doplnený o to, čo o farbách hovorí súbor. Rovnako ako na krabičkách má súbor prednosť: jeho údaje sa
/// dajú opraviť bez nového kódovania filmu. Plný rozsah z neho platí, len keď o farbách mlčí samotný obraz.
pub fn s_udajmi_suboru(p: PopisObrazu, f: &FarbaVidea) -> PopisObrazu {
    // 0 a 3 sú vyhradené, 2 = neurčené
    let znama = |k: &u8| !matches!(k, 0 | 2 | 3);
    let ma = [f.zakladne, f.prenos, f.matica];
    let plny_rozsah = f.plny_rozsah.filter(|_| p.farby.is_none()).unwrap_or(p.plny_rozsah);
    if !ma.iter().any(znama) {
        return PopisObrazu { plny_rozsah, ..p };
    }
    let (z, r, m) = p.farby.unwrap_or((2, 2, 2));
    let hlg = r == HLG;
    let [z, r, m] = std::array::from_fn(|i| if znama(&ma[i]) { ma[i] } else { [z, r, m][i] });
    // vysielanie HLG sa starým prijímačom tvári ako bežný obraz a súbor tento údaj len opíše
    let r = if hlg && matches!(r, 1 | 6 | 14 | 15) { HLG } else { r };
    PopisObrazu { farby: Some((z, r, m)), plny_rozsah, ..p }
}

/// Váhy červenej a modrej v jase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Matica {
    Bt601,
    Bt709,
    Bt2020,
}

impl Matica {
    /// Podľa toku; keď ju tok neuvádza, vysielacia prax: HDR má BT.2020, SD BT.601, HD a viac BT.709.
    pub fn vyber(p: &PopisObrazu, vyska: u32) -> Self {
        match p.farby.map(|f| f.2) {
            Some(1) => Self::Bt709,
            Some(4..=6) => Self::Bt601,
            Some(9 | 10) => Self::Bt2020,
            _ if hdr(p).is_some() => Self::Bt2020,
            _ if vyska >= 720 => Self::Bt709,
            _ => Self::Bt601,
        }
    }

    fn vahy(self) -> (f64, f64) {
        match self {
            Self::Bt601 => (0.299, 0.114),
            Self::Bt709 => (0.2126, 0.0722),
            Self::Bt2020 => (0.2627, 0.0593),
        }
    }

    /// Riadky R, G, B: násobky (Y, Cb, Cr) a posun. Vstup sú hodnoty textúry 0–1, výstup R′G′B′ 0–1.
    pub fn cisla(self, plny_rozsah: bool, hlbka: Hlbka) -> [[f32; 4]; 3] {
        let (kr, kb) = self.vahy();
        let kg = 1.0 - kr - kb;
        let bitov = match hlbka {
            Hlbka::Osem => 8,
            Hlbka::Desat => 10,
        };
        let (najviac, dielik) = (f64::from((1u32 << bitov) - 1), f64::from(1u32 << (bitov - 8)));
        // jas 16–235 a farba 16–240 (pri 10 bitoch štvornásobky), alebo celý rozsah
        let (my, ys, mc) = if plny_rozsah {
            (1.0, 0.0, 1.0)
        } else {
            (najviac / (219.0 * dielik), 16.0 * dielik / najviac, najviac / (224.0 * dielik))
        };
        let stred = 128.0 * dielik / najviac;
        // desať bitov leží v hornej časti šestnástich
        let z_textury = match hlbka {
            Hlbka::Osem => 1.0,
            Hlbka::Desat => 65_535.0 / 64.0 / najviac,
        };
        let riadok = |cb: f64, cr: f64| {
            [my * z_textury, cb * mc * z_textury, cr * mc * z_textury, -my * ys - (cb + cr) * mc * stred]
                .map(|x| x as f32)
        };
        [
            riadok(0.0, 2.0 * (1.0 - kr)),
            riadok(-2.0 * (1.0 - kb) * kb / kg, -2.0 * (1.0 - kr) * kr / kg),
            riadok(2.0 * (1.0 - kb), 0.0),
        ]
    }

    /// Farba jedného bodu na procesore – vzor pre skúšku karty.
    pub fn rgb(self, plny_rozsah: bool, yuv: [u8; 3]) -> [u8; 3] {
        let v = yuv.map(|x| f32::from(x) / 255.0);
        self.cisla(plny_rozsah, Hlbka::Osem).map(|r| {
            let x = r[0] * v[0] + r[1] * v[1] + r[2] * v[2] + r[3];
            (x.clamp(0.0, 1.0) * 255.0).round() as u8
        })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn popis(m: Option<u8>) -> PopisObrazu {
        PopisObrazu::nove(m.map(|m| (1, 1, m)), false, None)
    }

    #[test]
    fn vyber_matice() {
        assert_eq!(Matica::vyber(&popis(Some(1)), 576), Matica::Bt709);
        assert_eq!(Matica::vyber(&popis(Some(6)), 1080), Matica::Bt601);
        assert_eq!(Matica::vyber(&popis(Some(9)), 2160), Matica::Bt2020);
        assert_eq!(Matica::vyber(&popis(None), 1080), Matica::Bt709);
        assert_eq!(Matica::vyber(&popis(None), 576), Matica::Bt601);
        assert_eq!(Matica::vyber(&popis(Some(2)), 576), Matica::Bt601, "2 = neurčené");
        assert_eq!(Matica::vyber(&PopisObrazu::nove(Some((2, 18, 2)), false, None), 2160), Matica::Bt2020);
    }

    #[test]
    fn farby_zo_suboru() {
        let obraz = |farby, plny| PopisObrazu::nove(farby, plny, Some((4, 3)));
        let subor =
            |zakladne, prenos, matica, plny_rozsah| FarbaVidea { zakladne, prenos, matica, plny_rozsah };
        let hdr = subor(9, 16, 9, Some(false));
        // obraz o farbách mlčí
        assert_eq!(s_udajmi_suboru(obraz(None, false), &hdr), obraz(Some((9, 16, 9)), false));
        assert_eq!(super::hdr(&s_udajmi_suboru(obraz(Some((2, 2, 2)), false), &hdr)), Some(DruhHdr::Hdr10));
        // vysielanie HLG, ktoré súbor uvádza ako bežné
        let hlg = obraz(Some((9, 18, 9)), false);
        assert_eq!(s_udajmi_suboru(hlg, &subor(9, 14, 9, None)), hlg);
        // súbor mlčí
        let p = obraz(Some((9, 16, 9)), false);
        assert_eq!(s_udajmi_suboru(p, &FarbaVidea::default()), p);
        // súbor vie len časť
        assert_eq!(s_udajmi_suboru(p, &subor(2, 18, 0, Some(true))), obraz(Some((9, 18, 9)), false));
        // rozsah zo súboru len vtedy, keď ho nemôže povedať obraz
        let plny = subor(2, 2, 2, Some(true));
        assert_eq!(s_udajmi_suboru(obraz(None, false), &plny), obraz(None, true));
        assert_eq!(s_udajmi_suboru(p, &plny), p);
    }

    #[test]
    fn zname_farby() {
        for m in [Matica::Bt601, Matica::Bt709, Matica::Bt2020] {
            assert_eq!(m.rgb(false, [16, 128, 128]), [0, 0, 0]);
            assert_eq!(m.rgb(false, [235, 128, 128]), [255, 255, 255]);
            assert_eq!(m.rgb(true, [255, 128, 128]), [255, 255, 255]);
            assert_eq!(m.rgb(true, [90, 128, 128]), [90, 90, 90], "sivá ostane sivá");
        }
        // čisté farby farebných pruhov (100 %) v obmedzenom rozsahu, zaokrúhlenie do 1
        let blizko = |a: [u8; 3], b: [u8; 3]| a.iter().zip(&b).all(|(x, y)| x.abs_diff(*y) <= 1);
        assert!(blizko(Matica::Bt601.rgb(false, [81, 90, 240]), [255, 0, 0]));
        assert!(blizko(Matica::Bt601.rgb(false, [41, 240, 110]), [0, 0, 255]));
        assert!(blizko(Matica::Bt709.rgb(false, [63, 102, 240]), [255, 0, 0]));
        assert!(blizko(Matica::Bt709.rgb(false, [173, 42, 26]), [0, 255, 0]));
    }

    #[test]
    fn desat_bitov_ako_osem() {
        for plny in [false, true] {
            for m in [Matica::Bt601, Matica::Bt709, Matica::Bt2020] {
                for yuv in [[16u16, 128, 128], [235, 128, 128], [120, 90, 200], [60, 240, 16]] {
                    let spocitaj = |hlbka, v: [f64; 3]| {
                        m.cisla(plny, hlbka)
                            .map(|r| (0..3).map(|i| f64::from(r[i]) * v[i]).sum::<f64>() + f64::from(r[3]))
                    };
                    let osem = spocitaj(Hlbka::Osem, yuv.map(|v| f64::from(v) / 255.0));
                    let desat = spocitaj(Hlbka::Desat, yuv.map(|v| f64::from(v * 4 * 64) / 65_535.0));
                    for (a, b) in osem.iter().zip(desat) {
                        // plný rozsah má iný pomer 255 : 1023, obmedzený sedí presne
                        assert!((a - b).abs() < if plny { 0.008 } else { 1e-5 }, "{m:?} {yuv:?}: {a} {b}");
                    }
                }
            }
        }
    }
}
