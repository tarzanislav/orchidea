// SPDX-License-Identifier: Apache-2.0
//! Výpočty merania prehrávania: stratené snímky, oneskorenie, záťaž procesora. Bez volaní systému.

/// Čo systém hlási o skutočnom zobrazení (`DXGI_FRAME_STATISTICS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Vzorka {
    /// poradie poslednej zobrazenej snímky
    pub snimka: u32,
    /// obnova obrazovky, pri ktorej sa táto snímka ukázala
    pub obnova: u32,
}

/// Jedna strata: kedy a o koľko obnov obrazovky ostala predošlá snímka dlhšie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strata {
    pub sekunda: f64,
    pub obnov: u32,
}

/// Najviac zapamätaných strát (súhrnné počty sú úplné).
const NAJVIAC_STRAT: usize = 40;

/// **Stratené snímky** podľa toho, čo obrazovka naozaj ukázala.
///
/// Pri plynulom obraze pribudne na každú snímku presne `interval` obnov obrazovky. Čo pribudne navyše, to je čas, keď
/// ostala stáť stará snímka. Systém občas ohlási obnovu o jednu skôr alebo neskôr a hneď to vyrovná, preto sa počíta
/// len nové maximum meškania, nie každé zakolísanie.
#[derive(Debug, Clone)]
pub struct Straty {
    interval: u32,
    zaciatok: Option<Vzorka>,
    posledna: Vzorka,
    /// najväčšie doterajšie meškanie od začiatku úseku, v obnovách
    meskanie: i64,
    zobrazenych: u64,
    stratenych_obnov: u64,
    prerusenia: u32,
    zoznam: Vec<Strata>,
}

impl Straty {
    /// `interval` = koľko obnov obrazovky má trvať jedna snímka.
    pub fn nove(interval: u32) -> Self {
        Self {
            interval: interval.max(1),
            zaciatok: None,
            posledna: Vzorka::default(),
            meskanie: 0,
            zobrazenych: 0,
            stratenych_obnov: 0,
            prerusenia: 0,
            zoznam: Vec::new(),
        }
    }

    pub fn vzorka(&mut self, v: Vzorka, sekunda: f64) {
        let Some(z) = self.zaciatok else {
            self.zaciatok = Some(v);
            self.posledna = v;
            return;
        };
        let nove = v.snimka.wrapping_sub(self.posledna.snimka);
        // rovnaká vzorka, alebo počítadlo skočilo dozadu
        if nove == 0 || nove > u32::MAX / 2 {
            return;
        }
        self.zobrazenych += u64::from(nove);
        self.posledna = v;
        let obnov = i64::from(v.obnova.wrapping_sub(z.obnova));
        let snimok = i64::from(v.snimka.wrapping_sub(z.snimka));
        let meska = obnov - snimok * i64::from(self.interval);
        if meska > self.meskanie {
            let o = u32::try_from(meska - self.meskanie).unwrap_or(u32::MAX);
            self.meskanie = meska;
            self.stratenych_obnov += u64::from(o);
            if self.zoznam.len() < NAJVIAC_STRAT {
                self.zoznam.push(Strata { sekunda, obnov: o });
            }
        }
    }

    /// Systém stratil počítanie (zmena režimu obrazovky, uspatie): úsek začne odznova, súčty ostanú.
    pub fn prerusenie(&mut self) {
        if self.zaciatok.take().is_some() {
            self.prerusenia += 1;
            self.meskanie = 0;
        }
    }

    /// Pozastavený obraz nie je strata.
    pub fn pauza(&mut self) {
        self.zaciatok = None;
        self.meskanie = 0;
    }

    pub fn zobrazenych(&self) -> u64 {
        self.zobrazenych
    }

    /// Koľko snímok sa malo ukázať a neukázalo.
    pub fn stratenych(&self) -> u64 {
        self.stratenych_obnov.div_ceil(u64::from(self.interval))
    }

    pub fn percent(&self) -> f64 {
        let spolu = self.zobrazenych + self.stratenych();
        if spolu == 0 { 0.0 } else { self.stratenych() as f64 * 100.0 / spolu as f64 }
    }

    pub fn prerusenia(&self) -> u32 {
        self.prerusenia
    }

    pub fn zoznam(&self) -> &[Strata] {
        &self.zoznam
    }
}

/// **Druhé, nezávislé počítanie strát podľa hodín:** systém pýta ďalšiu snímku v rytme obrazovky, takže čas medzi
/// dvoma žiadosťami je násobok trvania snímky. Overuje údaje systému, ktoré napríklad vo virtuálnom počítači
/// nezodpovedajú skutočnosti.
#[derive(Debug, Clone)]
pub struct Rytmus {
    /// trvanie jednej snímky v sekundách
    perioda: f64,
    predosly: Option<f64>,
    /// zlomok periódy, o ktorý sa budenie líši od rytmu; pomaly sa zabúda, aby perióda nepresná do 0,5 %
    /// nenarástla do straty
    zvysok: f64,
    poradie: u32,
    periody: u32,
    straty: Straty,
}

impl Rytmus {
    pub fn novy(perioda: f64) -> Self {
        Self {
            perioda: if perioda.is_finite() && perioda > 0.001 { perioda } else { 1.0 / 60.0 },
            predosly: None,
            zvysok: 0.0,
            poradie: 0,
            periody: 0,
            straty: Straty::nove(1),
        }
    }

    /// Systém si vypýtal ďalšiu snímku v čase `cas` (sekundy); `sekunda` = čas od začiatku merania.
    pub fn ziadost(&mut self, cas: f64, sekunda: f64) {
        if let Some(p) = self.predosly {
            let e = (cas - p) / self.perioda + self.zvysok;
            let n = e.round().clamp(0.0, 1e6);
            self.zvysok = (e - n).clamp(-0.5, 0.5) * 0.99;
            self.periody = self.periody.wrapping_add(n as u32);
        }
        self.predosly = Some(cas);
        self.straty.vzorka(Vzorka { snimka: self.poradie, obnova: self.periody }, sekunda);
        self.poradie = self.poradie.wrapping_add(1);
    }

    pub fn pauza(&mut self) {
        self.predosly = None;
        self.zvysok = 0.0;
        self.straty.pauza();
    }

    pub fn straty(&self) -> &Straty {
        &self.straty
    }
}

/// Medián, 90. percentil a najväčšia hodnota.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rozdelenie {
    pub pocet: usize,
    pub median: f64,
    pub p90: f64,
    pub najviac: f64,
}

impl Rozdelenie {
    pub fn z(hodnoty: &[f64]) -> Option<Self> {
        let mut h: Vec<f64> = hodnoty.iter().copied().filter(|x| x.is_finite()).collect();
        h.sort_by(f64::total_cmp);
        let najviac = *h.last()?;
        // najbližšie poradie: aspoň daný podiel hodnôt je menší alebo rovný
        let poradie = |p: f64| h[((h.len() as f64 * p).ceil() as usize).clamp(1, h.len()) - 1];
        Some(Self { pocet: h.len(), median: poradie(0.5), p90: poradie(0.9), najviac })
    }
}

/// Ako idú hodiny zvukovej karty oproti hodinám počítača.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChodHodin {
    /// o koľko milióntin sú rýchlejšie (kladné) alebo pomalšie; bežná karta do ±100
    pub ppm: f64,
    /// najväčšia odchýlka jedného merania od rovnomerného chodu
    pub odchylka_ms: f64,
}

impl ChodHodin {
    /// Preloží meraniami (čas počítača, čas zvuku; v sekundách) priamku. Potrebuje aspoň tri merania v rôznom čase.
    pub fn z(merania: &[(f64, f64)]) -> Option<Self> {
        let n = merania.len() as f64;
        if merania.len() < 3 {
            return None;
        }
        let (sx, sy) = merania.iter().fold((0.0, 0.0), |a, m| (a.0 + m.0, a.1 + m.1));
        let (sx, sy) = (sx / n, sy / n);
        let (xy, xx) = merania
            .iter()
            .fold((0.0, 0.0), |a, m| (a.0 + (m.0 - sx) * (m.1 - sy), a.1 + (m.0 - sx) * (m.0 - sx)));
        if xx <= 0.0 {
            return None;
        }
        let sklon = xy / xx;
        let odchylka = merania.iter().map(|m| (m.1 - sy - sklon * (m.0 - sx)).abs()).fold(0.0, f64::max);
        Some(Self { ppm: (sklon - 1.0) * 1e6, odchylka_ms: odchylka * 1000.0 })
    }
}

/// Záťaž procesora medzi dvoma meraniami v percentách **celého** procesora (všetkých vlákien), ako v Správcovi úloh.
pub fn zatazenie(procesor_s: f64, uplynulo_s: f64, vlakien: u32) -> f64 {
    if uplynulo_s <= 0.0 || vlakien == 0 {
        return 0.0;
    }
    (procesor_s * 100.0 / (uplynulo_s * f64::from(vlakien))).max(0.0)
}

/// Vyťaženie častí grafickej karty v percentách.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MotorKarty {
    pub kreslenie: f64,
    pub dekodovanie: f64,
}

/// Sčíta počítadlá `GPU Engine` cez všetky programy. Meno má tvar
/// `pid_1234_luid_0x00000000_0x0000C2F1_phys_0_eng_3_engtype_VideoDecode`; karta máva viac motorov jedného druhu
/// a platí najvyťaženejší, ako v Správcovi úloh.
pub fn vytazenie_karty(polozky: impl IntoIterator<Item = (String, f64)>) -> MotorKarty {
    let mut motory = std::collections::HashMap::<String, f64>::new();
    for (meno, percent) in polozky {
        if let Some((_, motor)) = meno.split_once("_luid_") {
            *motory.entry(motor.to_owned()).or_default() += percent;
        }
    }
    let najviac = |druh: &str| {
        let v = motory.iter().filter(|(m, _)| m.ends_with(druh)).map(|m| *m.1).fold(0.0, f64::max);
        v.min(100.0)
    };
    MotorKarty { kreslenie: najviac("engtype_3D"), dekodovanie: najviac("engtype_VideoDecode") }
}

/// Koľko obnov obrazovky má trvať jedna snímka, aby ich bolo okolo 60 za sekundu (aj na 120 Hz a 144 Hz).
pub fn interval_pre(obnov_za_sekundu: f64) -> u32 {
    if obnov_za_sekundu.is_finite() { (obnov_za_sekundu / 60.0).round().clamp(1.0, 4.0) as u32 } else { 1 }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn prejdi(s: &mut Straty, vzorky: &[(u32, u32)]) {
        for (i, &(snimka, obnova)) in vzorky.iter().enumerate() {
            s.vzorka(Vzorka { snimka, obnova }, i as f64);
        }
    }

    #[test]
    fn plynuly_obraz_nema_straty() {
        let mut s = Straty::nove(1);
        for i in 0..36_000u32 {
            s.vzorka(Vzorka { snimka: 10 + i, obnova: 500 + i }, f64::from(i) / 60.0);
        }
        assert_eq!((s.zobrazenych(), s.stratenych()), (35_999, 0));
        assert_eq!(s.percent(), 0.0);
    }

    #[test]
    fn zaseknutie_sa_pocita_v_snimkach() {
        let mut s = Straty::nove(1);
        prejdi(&mut s, &[(1, 100), (2, 101), (3, 105), (4, 106)]);
        assert_eq!(s.stratenych(), 3, "snímka 2 ostala o tri obnovy dlhšie");
        assert_eq!(s.zoznam(), &[Strata { sekunda: 2.0, obnov: 3 }]);
        // 120 Hz: snímka trvá dve obnovy, strata troch obnov sú dve snímky
        let mut s = Straty::nove(2);
        prejdi(&mut s, &[(1, 100), (2, 102), (3, 107), (4, 109)]);
        assert_eq!(s.stratenych(), 2);
    }

    #[test]
    fn zakolisanie_pocitadla_nie_je_opakovana_strata() {
        let mut s = Straty::nove(1);
        prejdi(&mut s, &[(1, 100), (2, 102), (3, 102), (4, 104), (5, 104), (6, 106)]);
        assert_eq!(s.stratenych(), 1, "meškanie nikdy nebolo viac ako jedna obnova");
    }

    #[test]
    fn vynechane_vzorky_a_pretecenie() {
        let mut s = Straty::nove(1);
        prejdi(&mut s, &[(u32::MAX - 1, u32::MAX), (3, 4), (3, 4), (2, 3)]);
        assert_eq!((s.zobrazenych(), s.stratenych()), (5, 0));
    }

    #[test]
    fn prerusenie_a_pauza_neprida_straty() {
        let mut s = Straty::nove(1);
        prejdi(&mut s, &[(1, 1), (2, 2)]);
        s.prerusenie();
        s.prerusenie();
        prejdi(&mut s, &[(500, 9000), (501, 9001)]);
        s.pauza();
        prejdi(&mut s, &[(502, 20_000), (503, 20_001)]);
        assert_eq!((s.zobrazenych(), s.stratenych(), s.prerusenia()), (3, 0, 1));
    }

    #[test]
    fn rytmus_podla_hodin() {
        let t = 1.0 / 59.94;
        // budenie kolíše o tretinu snímky a zadaná perióda je o 0,1 % vedľa: nič sa nestratilo
        let mut r = Rytmus::novy(1.0 / 60.0);
        for i in 0..36_000 {
            let cas = f64::from(i) * t + f64::from(i * 7919 % 100) / 300.0 * t;
            r.ziadost(cas, cas);
        }
        assert!(r.straty().stratenych() <= 1, "{}", r.straty().stratenych());
        assert_eq!(r.straty().zobrazenych(), 35_999);
        // každá stá snímka ostane o dve obnovy dlhšie
        let mut r = Rytmus::novy(t);
        let mut cas = 0.0;
        for i in 1..=1000 {
            r.ziadost(cas, cas);
            cas += if i % 100 == 0 { 3.0 * t } else { t };
        }
        assert_eq!(r.straty().stratenych(), 18, "deväť zaseknutí po dve snímky, desiate je za koncom");
        r.pauza();
        r.ziadost(cas + 100.0, 0.0);
        assert_eq!(r.straty().stratenych(), 18);
    }

    #[test]
    fn rozdelenie_hodnot() {
        assert_eq!(Rozdelenie::z(&[]), None);
        let r = Rozdelenie::z(&[5.0, 1.0, 2.0, 3.0, 4.0, 6.0, 7.0, 8.0, 9.0, 100.0]).unwrap_or_default();
        assert_eq!((r.pocet, r.median, r.p90, r.najviac), (10, 5.0, 9.0, 100.0));
        assert_eq!(Rozdelenie::z(&[f64::NAN, 2.0]).map(|r| r.median), Some(2.0));
    }

    #[test]
    fn chod_hodin_zvuku() {
        // karta ide o 50 milióntin rýchlejšie, jedno meranie je o 3 ms vedľa
        let mut m: Vec<(f64, f64)> =
            (0..400).map(|i| (1000.0 + f64::from(i) * 0.25, f64::from(i) * 0.25 * 1.000_05)).collect();
        let c = ChodHodin::z(&m).unwrap_or(ChodHodin { ppm: 0.0, odchylka_ms: 9.0 });
        assert!((c.ppm - 50.0).abs() < 0.01 && c.odchylka_ms < 1e-3, "{c:?}");
        m[200].1 += 0.003;
        let c = ChodHodin::z(&m).unwrap_or(ChodHodin { ppm: 0.0, odchylka_ms: 9.0 });
        assert!((c.ppm - 50.0).abs() < 1.0 && (c.odchylka_ms - 3.0).abs() < 0.05, "{c:?}");
        assert_eq!(ChodHodin::z(&m[..2]), None);
        assert_eq!(ChodHodin::z(&[(1.0, 1.0); 5]), None);
    }

    #[test]
    fn zataz_a_interval() {
        assert_eq!(zatazenie(6.0, 60.0, 10), 1.0);
        assert_eq!(zatazenie(1.0, 0.0, 8), 0.0);
        assert_eq!(
            [59.94, 50.0, 75.0, 120.0, 144.0, 240.0, f64::NAN].map(interval_pre),
            [1, 1, 1, 2, 2, 4, 1]
        );
    }

    #[test]
    fn vytazenie_grafickej_karty() {
        let p = |pid: u32, eng: u32, druh: &str, x: f64| {
            (format!("pid_{pid}_luid_0x00000000_0x0000C2F1_phys_0_eng_{eng}_engtype_{druh}"), x)
        };
        let v = vytazenie_karty([
            p(10, 0, "3D", 4.0),
            p(22, 0, "3D", 3.5),
            p(10, 1, "3D", 6.0),
            p(10, 5, "VideoDecode", 12.0),
            p(10, 6, "VideoProcessing", 50.0),
            ("nezmysel".into(), 99.0),
        ]);
        assert_eq!(v, MotorKarty { kreslenie: 7.5, dekodovanie: 12.0 });
        assert_eq!(vytazenie_karty([p(1, 0, "3D", 80.0), p(2, 0, "3D", 70.0)]).kreslenie, 100.0);
    }
}
