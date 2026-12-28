// SPDX-License-Identifier: Apache-2.0
//! Kam v okne patrí obraz: celý, bez skreslenia, v strede; zvyšok ostáva čierny.

/// Obdĺžnik v obrazových bodoch okna.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Obdlznik {
    pub x: i32,
    pub y: i32,
    pub sirka: u32,
    pub vyska: u32,
}

impl Obdlznik {
    /// Najväčší obdĺžnik s pomerom strán obrazu, ktorý sa zmestí do okna. Pri nulovom rozmere (okno na lište) nič.
    pub fn vpisany(obraz: (u32, u32), okno: (u32, u32)) -> Option<Self> {
        let (os, ov) = (u64::from(obraz.0), u64::from(obraz.1));
        let (s, v) = (u64::from(okno.0), u64::from(okno.1));
        if os == 0 || ov == 0 || s == 0 || v == 0 {
            return None;
        }
        // porovnanie pomerov bez delenia: širší obraz než okno = pásy hore a dole
        let (sirka, vyska) =
            if os * v >= ov * s { (s, (ov * s + os / 2) / os) } else { ((os * v + ov / 2) / ov, v) };
        let (sirka, vyska) = (sirka.max(1), vyska.max(1));
        Some(Self {
            x: i32::try_from((s - sirka.min(s)) / 2).ok()?,
            y: i32::try_from((v - vyska.min(v)) / 2).ok()?,
            sirka: u32::try_from(sirka).ok()?,
            vyska: u32::try_from(vyska).ok()?,
        })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn o(x: i32, y: i32, sirka: u32, vyska: u32) -> Option<Obdlznik> {
        Some(Obdlznik { x, y, sirka, vyska })
    }

    #[test]
    fn obraz_sa_zmesti_bez_skreslenia() {
        let hd = (1920, 1080);
        assert_eq!(Obdlznik::vpisany(hd, (1920, 1080)), o(0, 0, 1920, 1080));
        assert_eq!(Obdlznik::vpisany(hd, (3840, 2160)), o(0, 0, 3840, 2160));
        assert_eq!(Obdlznik::vpisany(hd, (1920, 1200)), o(0, 60, 1920, 1080), "pásy hore a dole");
        assert_eq!(Obdlznik::vpisany(hd, (2560, 1080)), o(320, 0, 1920, 1080), "pásy po stranách");
        assert_eq!(Obdlznik::vpisany((720, 576), (1000, 1000)), o(0, 100, 1000, 800));
    }

    #[test]
    fn krajne_rozmery() {
        assert_eq!(Obdlznik::vpisany((1920, 1080), (0, 500)), None);
        assert_eq!(Obdlznik::vpisany((0, 0), (500, 500)), None);
        assert_eq!(Obdlznik::vpisany((10_000, 1), (100, 100)).map(|r| r.vyska), Some(1));
        for s in 1..200 {
            for v in 1..200 {
                let r = Obdlznik::vpisany((1920, 1080), (s, v)).unwrap_or_default();
                assert!(r.sirka <= s && r.vyska <= v, "{s}×{v}: {r:?}");
            }
        }
    }
}
