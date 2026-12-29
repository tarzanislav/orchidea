// SPDX-License-Identifier: Apache-2.0
//! Poradie zvukových kanálov: jadro prehrávania dáva poradie HDMI (CTA-861: basy pred stredom), Windows chce poradie
//! podľa masky reproduktorov (stred pred basmi).

/// Reproduktory podľa masky Windows (`SPEAKER_*`).
const PL: u32 = 0x1;
const PP: u32 = 0x2;
const STRED: u32 = 0x4;
const BASY: u32 = 0x8;
const ZL: u32 = 0x10;
const ZP: u32 = 0x20;
const PLS: u32 = 0x40;
const PPS: u32 = 0x80;
const ZS: u32 = 0x100;
const BL: u32 = 0x200;
const BP: u32 = 0x400;

/// Ako sa z rámca HDMI poskladá rámec pre Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rozlozenie {
    pub maska: u32,
    /// pre každý výstupný kanál poradie kanála vo vstupnom rámci
    pub poradie: Vec<usize>,
}

impl Rozlozenie {
    /// `pridelenie` = kód rozloženia CTA-861 (CA, 0–31), `kanalov` = kanálov vo vstupnom rámci. `bocne`: zariadenie má
    /// pri 5.1 obvodové reproduktory po bokoch, nie vzadu. `None` pri neznámom kóde.
    pub fn z_hdmi(pridelenie: u8, kanalov: u8, bocne: bool) -> Option<Self> {
        let kanalov = usize::from(kanalov);
        if !(2..=8).contains(&kanalov) || pridelenie > 0x1f {
            return None;
        }
        let obvod = if bocne { (BL, BP) } else { (ZL, ZP) };
        // sloty 4 až 7 podľa skupiny kódov; pri 7.1 je prvý pár po bokoch a druhý vzadu
        let zvysok: [u32; 4] = match pridelenie >> 2 {
            0 => [0; 4],
            1 => [ZS, 0, 0, 0],
            2 => [obvod.0, obvod.1, 0, 0],
            3 => [obvod.0, obvod.1, ZS, 0],
            4 => [BL, BP, ZL, ZP],
            5 => [0, 0, PLS, PPS],
            6 => [ZS, 0, PLS, PPS],
            _ => [obvod.0, obvod.1, PLS, PPS],
        };
        let sloty = [PL, PP, BASY, STRED, zvysok[0], zvysok[1], zvysok[2], zvysok[3]];
        // basy a stred ostávajú aj tiché – zariadenia berú 5.1 a 7.1 len celé
        let mut v: Vec<(u32, usize)> =
            sloty.iter().take(kanalov).enumerate().filter(|(_, b)| **b != 0).map(|(i, b)| (*b, i)).collect();
        v.sort_unstable();
        Some(Self { maska: v.iter().map(|x| x.0).sum(), poradie: v.into_iter().map(|x| x.1).collect() })
    }

    pub fn kanalov(&self) -> usize {
        self.poradie.len()
    }

    /// Rámce sú už v poradí Windows a stačí ich skopírovať.
    pub fn bez_zmeny(&self, kanalov_vstupu: usize) -> bool {
        self.poradie.len() == kanalov_vstupu && self.poradie.iter().enumerate().all(|(i, &s)| i == s)
    }

    /// Prerovná celé rámce zo `z` do `kam`; `vzorka` = bajtov na vzorku. Vráti počet rámcov.
    pub fn prerovnaj(&self, z: &[u8], kanalov_vstupu: usize, vzorka: usize, kam: &mut [u8]) -> usize {
        let (vstup, vystup) = (kanalov_vstupu * vzorka, self.kanalov() * vzorka);
        if vstup == 0 || vystup == 0 {
            return 0;
        }
        let mut n = 0;
        for (r, c) in z.chunks_exact(vstup).zip(kam.chunks_exact_mut(vystup)) {
            for (ciel, &s) in c.chunks_exact_mut(vzorka).zip(&self.poradie) {
                ciel.copy_from_slice(&r[s * vzorka..][..vzorka]);
            }
            n += 1;
        }
        n
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn r(ca: u8, k: u8, bocne: bool) -> (u32, Vec<usize>) {
        Rozlozenie::z_hdmi(ca, k, bocne).map(|r| (r.maska, r.poradie)).unwrap_or_default()
    }

    #[test]
    fn bezne_rozlozenia() {
        assert_eq!(r(0, 2, false), (0x3, vec![0, 1]));
        assert_eq!(r(0x0b, 6, false), (0x3f, vec![0, 1, 3, 2, 4, 5]), "5.1 vzadu");
        assert_eq!(r(0x0b, 6, true), (0x60f, vec![0, 1, 3, 2, 4, 5]), "5.1 po bokoch");
        assert_eq!(r(0x13, 8, false), (0x63f, vec![0, 1, 3, 2, 6, 7, 4, 5]), "7.1: bočné až po zadných");
        assert_eq!(r(0x01, 3, false), (0xb, vec![0, 1, 2]), "2.1");
        assert_eq!(r(0x07, 5, false), (0x10f, vec![0, 1, 3, 2, 4]), "zadný stred");
        assert_eq!(Rozlozenie::z_hdmi(0x20, 2, false), None);
        assert_eq!(Rozlozenie::z_hdmi(0, 1, false), None);
    }

    #[test]
    fn prerovnanie_ramcov() {
        let x = Rozlozenie::z_hdmi(0x0b, 6, false).unwrap_or(Rozlozenie { maska: 0, poradie: vec![] });
        let vstup: Vec<u8> = (0..24).collect(); // dva rámce po 6 kanálov, 2 bajty na vzorku
        let mut vystup = [0u8; 24];
        assert_eq!(x.prerovnaj(&vstup, 6, 2, &mut vystup), 2);
        assert_eq!(vystup[..12], [0, 1, 2, 3, 6, 7, 4, 5, 8, 9, 10, 11]);
        assert_eq!(vystup[12..16], [12, 13, 14, 15]);
        assert!(!x.bez_zmeny(6));
        assert!(Rozlozenie::z_hdmi(0, 2, false).is_some_and(|r| r.bez_zmeny(2)));
    }

    #[test]
    fn kazdy_kod_ma_kazdy_reproduktor_raz() {
        for ca in 0..=0x1f {
            for k in 2..=8 {
                let x = Rozlozenie::z_hdmi(ca, k, true).unwrap_or(Rozlozenie { maska: 0, poradie: vec![] });
                assert_eq!(x.maska.count_ones() as usize, x.kanalov(), "{ca:#x} {k}");
                assert!(x.poradie.iter().all(|&s| s < usize::from(k)));
            }
        }
    }
}
