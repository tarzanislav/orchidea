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

/// Tvar obrazu v jeho ploche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tvar {
    /// celý obraz bez skreslenia, zvyšok plochy ostane voľný
    #[default]
    Povodny,
    /// bez skreslenia cez celú plochu; čo presahuje, zakryje okraj okna alebo stránka
    Vyplnit,
    /// vynútený pomer strán, keď ho vysielanie uvádza zle
    Pomer(u32, u32),
}

impl Tvar {
    /// Vynútený pomer strán platí pre celý obraz; keď sa z neho odrezali pruhy (`cast` z `cely`), zvyšok má iný.
    pub fn orezany(self, cast: (u32, u32), cely: (u32, u32)) -> Self {
        let Self::Pomer(a, b) = self else { return self };
        let zlomok = |x: u32, c: u32, z: u32| {
            let v = f64::from(x) * 4096.0 * f64::from(c) / f64::from(z.max(1));
            (v.round() as u32).max(1)
        };
        if cast == cely { self } else { Self::Pomer(zlomok(a, cast.0, cely.0), zlomok(b, cast.1, cely.1)) }
    }
}

/// Rozmer `cely`, z ktorého sa ukazuje len časť `video` z `povodne` bodov.
pub fn zmenseny(cely: (u32, u32), video: (u32, u32), povodne: (u32, u32)) -> (u32, u32) {
    let z = |c: u32, v: u32, p: u32| {
        let p = u64::from(p.max(1));
        u32::try_from((u64::from(c) * u64::from(v) + p / 2) / p).unwrap_or(c).max(1)
    };
    (z(cely.0, video.0, povodne.0), z(cely.1, video.1, povodne.1))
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

    /// Kam v tomto obdĺžniku patrí obraz s daným tvarom.
    pub fn uloz(self, obraz: (u32, u32), tvar: Tvar) -> Option<Self> {
        match tvar {
            Tvar::Povodny => self.vpis(obraz),
            Tvar::Pomer(a, b) => self.vpis((a, b)),
            Tvar::Vyplnit => {
                let v = self.vpis(obraz)?;
                // zväčší vpísaný obraz tak, aby aj druhý rozmer dosiahol po okraj
                let k = (f64::from(self.sirka) / f64::from(v.sirka))
                    .max(f64::from(self.vyska) / f64::from(v.vyska));
                let (s, o) = ((f64::from(v.sirka) * k).round(), (f64::from(v.vyska) * k).round());
                let stred =
                    |od: i32, cele: u32, nove: f64| od + ((f64::from(cele) - nove) / 2.0).round() as i32;
                let (x, y) = (stred(self.x, self.sirka, s), stred(self.y, self.vyska, o));
                Some(Self { x, y, sirka: s as u32, vyska: o as u32 })
            }
        }
    }
}

/// Kam v obraze patrí obrázok titulkov (vľavo, hore, šírka, výška), ktorého súradnice platia v plátne `platno`.
///
/// Film býva orezaný o čierne pásy, plátno titulkov nie: plátno je preto v strede obrazu. Čo by padlo do pásu, posunie
/// sa dovnútra, lebo mimo obrazu sa nekreslí.
pub fn miesto_titulkov(platno: (u32, u32), obraz: (u32, u32), [x, y, s, v]: [u32; 4]) -> [f32; 4] {
    let (os, ov) = (obraz.0 as f32, obraz.1 as f32);
    let m = os / platno.0.max(1) as f32;
    let (s, v) = (s as f32 * m, v as f32 * m);
    // obrázok väčší než obraz sa zmenší celý
    let z = (os / s.max(1.0)).min(ov / v.max(1.0)).min(1.0);
    let (s, v) = (s * z, v * z);
    let x = (x as f32 * m).min(os - s).max(0.0);
    let y = (y as f32 * m + (ov - platno.1 as f32 * m) / 2.0).min(ov - v).max(0.0);
    [x.round(), y.round(), s, v]
}

/// Ako [`miesto_titulkov`] pre vysielanie: plátno titulkov sa natiahne na celý obraz.
pub fn miesto_vysielania(platno: (u32, u32), obraz: (u32, u32), [x, y, s, v]: [u32; 4]) -> [f32; 4] {
    let vodorovne = |a: u32| (a as f32 * obraz.0 as f32 / platno.0.max(1) as f32).round();
    let zvislo = |a: u32| (a as f32 * obraz.1 as f32 / platno.1.max(1) as f32).round();
    [vodorovne(x), zvislo(y), vodorovne(s).max(1.0), zvislo(v).max(1.0)]
}

/// Ako [`miesto_titulkov`] pre DVD. Body DVD nie sú štvorcové: kým má film pôvodnú šírku, platia pre obe plátna rovnako.
/// Prekódovaný film má body štvorcové, plátno je preto celá obrazovka 16 : 9 alebo 4 : 3 v strede jeho obrazu.
pub fn miesto_dvd(platno: (u32, u32), obraz: (u32, u32), m: [u32; 4]) -> [f32; 4] {
    /// orezané okraje a rozdiel medzi 720 a 704 bodmi
    const ROVNAKA_SIRKA: u32 = 24;
    if obraz.0.abs_diff(platno.0) <= ROVNAKA_SIRKA {
        return miesto_titulkov(platno, obraz, m);
    }
    // užší než 1,45 : 1 je film pre starú obrazovku
    let siroky = obraz.0 * 100 >= obraz.1 * 145;
    let vyska = if siroky { obraz.0 * 9 / 16 } else { obraz.0 * 3 / 4 };
    // v zvislom smere najprv na rovnaké body, aké má obraz
    let zvislo = |a: u32| (f64::from(a) * f64::from(vyska) / f64::from(platno.1.max(1))).round() as u32;
    let vodorovne = |a: u32| (f64::from(a) * f64::from(obraz.0) / f64::from(platno.0.max(1))).round() as u32;
    let m = [vodorovne(m[0]), zvislo(m[1]), vodorovne(m[2]).max(1), zvislo(m[3]).max(1)];
    miesto_titulkov((obraz.0, vyska), obraz, m)
}

/// Plynulý presun obrazu na nové miesto: na začiatku rýchlo, ku koncu spomalí.
///
/// Stránka hýbe svojím ovládaním rovnako, keď použije `cubic-bezier(.333, 1, .667, 1)` – to je presne táto krivka.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Presun {
    pub od: [f64; 4],
    pub kam: [f64; 4],
    pub zaciatok_ns: i64,
    pub trvanie_ns: i64,
}

impl Obdlznik {
    /// x, y, šírka, výška
    pub fn cisla(self) -> [f64; 4] {
        [f64::from(self.x), f64::from(self.y), f64::from(self.sirka), f64::from(self.vyska)]
    }
}

impl Presun {
    /// Kde je obraz v čase `t`.
    pub fn poloha(&self, t: i64) -> [f64; 4] {
        if t >= self.zaciatok_ns.saturating_add(self.trvanie_ns) || self.trvanie_ns <= 0 {
            return self.kam;
        }
        let u = (t - self.zaciatok_ns).max(0) as f64 / self.trvanie_ns as f64;
        let k = 1.0 - (1.0 - u).powi(3);
        std::array::from_fn(|i| self.od[i] + (self.kam[i] - self.od[i]) * k)
    }

    /// Tá istá krivka z hodnoty `a` do `b` ako mnohočlen času v sekundách (konštanta, t, t², t³).
    pub fn mnohoclen(a: f64, b: f64, trvanie_s: f64) -> [f32; 4] {
        let (d, t) = (b - a, trvanie_s);
        [a, 3.0 * d / t, -3.0 * d / (t * t), d / (t * t * t)].map(|v| v as f32)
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
    fn tvar_obrazu() {
        let okno = Obdlznik { x: 0, y: 0, sirka: 1920, vyska: 1080 };
        let stary = (1440, 1080);
        assert_eq!(okno.uloz(stary, Tvar::Povodny), o(240, 0, 1440, 1080));
        assert_eq!(okno.uloz(stary, Tvar::Vyplnit), o(0, -180, 1920, 1440), "hore a dole presahuje");
        assert_eq!(okno.uloz(stary, Tvar::Pomer(16, 9)), o(0, 0, 1920, 1080));
        assert_eq!(okno.uloz((1920, 800), Tvar::Vyplnit), o(-336, 0, 2592, 1080), "po stranách presahuje");
        assert_eq!(okno.uloz((1920, 1080), Tvar::Vyplnit), o(0, 0, 1920, 1080));
        let roh = Obdlznik { x: 100, y: 50, sirka: 320, vyska: 180 };
        assert_eq!(roh.uloz(stary, Tvar::Vyplnit), o(100, 20, 320, 240));
        assert_eq!(okno.uloz((0, 0), Tvar::Vyplnit), None);
    }

    #[test]
    fn tvar_bez_pruhov() {
        // film 2,40 : 1 v obraze 16 : 9
        let (cely, cast) = ((1920, 1080), (1920, 800));
        assert_eq!(zmenseny(cely, cast, cely), cast);
        // DVD: body nie sú štvorcové
        assert_eq!(zmenseny((1024, 576), (720, 432), (720, 576)), (1024, 432));
        assert_eq!(zmenseny((0, 0), (1, 1), (0, 0)), (1, 1));
        let okno = Obdlznik { x: 0, y: 0, sirka: 1920, vyska: 1080 };
        assert_eq!(Tvar::Vyplnit.orezany(cast, cely), Tvar::Vyplnit);
        assert_eq!(Tvar::Pomer(4, 3).orezany(cely, cely), Tvar::Pomer(4, 3));
        // starý film 4 : 3 s pruhmi po stranách, vysielaný ako široký: vynútený tvar 16 : 9 platí pre celý obraz
        let t = Tvar::Pomer(16, 9).orezany((1440, 1080), cely);
        assert_eq!(okno.uloz((1440, 1080), t), o(240, 0, 1440, 1080));
    }

    #[test]
    fn titulky_v_orezanom_filme() {
        let hd = (1920, 1080);
        assert_eq!(miesto_titulkov(hd, hd, [600, 950, 720, 90]), [600.0, 950.0, 720.0, 90.0]);
        // film 2,40 : 1 bez pásov: titulok z dolného pásu ide na spodok obrazu
        assert_eq!(miesto_titulkov(hd, (1920, 800), [600, 950, 720, 90]), [600.0, 710.0, 720.0, 90.0]);
        assert_eq!(miesto_titulkov(hd, (1920, 800), [600, 500, 720, 90]), [600.0, 360.0, 720.0, 90.0]);
        // zmenšený film
        assert_eq!(miesto_titulkov(hd, (1280, 720), [600, 900, 720, 90]), [400.0, 600.0, 480.0, 60.0]);
        // nezmyselné rozmery nespôsobia pád
        assert!((miesto_titulkov((0, 0), (100, 50), [9, 9, 4000, 10])[2] - 100.0).abs() < 0.01);
        // DVD s pôvodnou šírkou: orezaný film, plátno v strede; okraje orezané po bokoch
        let (pal, m) = ((720, 576), [200, 480, 320, 60]);
        assert_eq!(miesto_dvd(pal, (720, 576), m), [200.0, 480.0, 320.0, 60.0]);
        assert_eq!(miesto_dvd(pal, (720, 432), m), [200.0, 372.0, 320.0, 60.0], "z pásu do obrazu");
        assert_eq!(miesto_dvd(pal, (704, 576), m)[0], 196.0);
        // prekódovaný film 16 : 9: body sa roztiahnu do strán viac než do výšky
        assert_eq!(miesto_dvd(pal, (1920, 1080), m), [533.0, 900.0, 853.0, 113.0]);
        assert_eq!(miesto_dvd(pal, (1920, 800), m), [533.0, 687.0, 853.0, 113.0]);
        // starý film 4 : 3
        assert_eq!(miesto_dvd(pal, (1440, 1080), m), [400.0, 900.0, 640.0, 113.0]);
    }

    #[test]
    fn titulky_vysielania() {
        // titulky v pôvodnom rozlíšení nad obrazom 1080i a 1440 × 1080
        let t = [180, 450, 360, 60];
        assert_eq!(miesto_vysielania((720, 576), (1920, 1080), t), [480.0, 844.0, 960.0, 113.0]);
        assert_eq!(miesto_vysielania((1920, 1080), (1440, 1080), t), [135.0, 450.0, 270.0, 60.0]);
        assert_eq!(miesto_vysielania((0, 0), (100, 100), [0, 0, 0, 0])[2..], [1.0, 1.0]);
    }

    #[test]
    fn presun_obrazu() {
        let (a, b) = ([0.0, 0.0, 1920.0, 1080.0], [1400.0, 780.0, 480.0, 270.0]);
        let p = Presun { od: a, kam: b, zaciatok_ns: 1_000, trvanie_ns: 220_000_000 };
        assert_eq!((p.poloha(0), p.poloha(1_000)), (a, a));
        assert_eq!((p.poloha(220_001_000), p.poloha(i64::MAX)), (b, b));
        let mut pred = a;
        for i in 1..=220 {
            let u = p.poloha(1_000 + i * 1_000_000);
            assert!(u[0] >= pred[0] && u[2] <= pred[2], "bez návratu");
            assert!((u[2] / u[3] - 16.0 / 9.0).abs() < 1e-9, "tvar sa počas pohybu nemení");
            // skladanie obrazovky počíta to isté mnohočlenom
            let m = Presun::mnohoclen(a[0], b[0], 0.22).map(f64::from);
            let s = i as f64 / 1000.0;
            let x = m[0] + s * (m[1] + s * (m[2] + s * m[3]));
            assert!((x - u[0]).abs() < 0.1, "{i} ms: {x} a {}", u[0]);
            pred = u;
        }
        // za polovicu času prejde sedem osmín cesty
        assert!((p.poloha(110_001_000)[0] - 1400.0 * 0.875).abs() < 1e-6);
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
