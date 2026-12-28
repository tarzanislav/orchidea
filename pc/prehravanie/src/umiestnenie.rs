// SPDX-License-Identifier: Apache-2.0
//! Kam v okne patrí obraz: celý, bez skreslenia, v strede; zvyšok ostáva čierny.

/// Rozmer, v akom sa má obraz ukázať, keď jeho body nie sú štvorcové (DVD, staršia televízia).
pub fn zobrazeny_rozmer((sirka, vyska): (u32, u32), pomer_bodu: Option<(u16, u16)>) -> (u32, u32) {
    match pomer_bodu {
        Some((a, b)) if a != b && a > 0 && b > 0 => {
            let s = (u64::from(sirka) * u64::from(a) + u64::from(b) / 2) / u64::from(b);
            (u32::try_from(s).unwrap_or(sirka).max(1), vyska)
        }
        _ => (sirka, vyska),
    }
}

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

    /// Obraz vpísaný do tohto obdĺžnika.
    pub fn vpis(self, obraz: (u32, u32)) -> Option<Self> {
        let v = Self::vpisany(obraz, (self.sirka, self.vyska))?;
        Some(Self { x: v.x + self.x, y: v.y + self.y, ..v })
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

    /// Obraz vpísaný do časti okna.
    #[test]
    fn nestvorcove_body_a_cast_okna() {
        assert_eq!(zobrazeny_rozmer((1920, 1080), Some((1, 1))), (1920, 1080));
        assert_eq!(zobrazeny_rozmer((720, 576), Some((16, 11))), (1047, 576), "DVD 16 : 9");
        assert_eq!(zobrazeny_rozmer((720, 576), None), (720, 576));
        let cast = Obdlznik { x: 100, y: 50, sirka: 1000, vyska: 1000 };
        assert_eq!(cast.vpis((1920, 1080)), o(100, 268, 1000, 563));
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
