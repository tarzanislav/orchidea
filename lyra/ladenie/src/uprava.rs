//! **Úprava zvuku LÝRY v prehrávaní** (H433, zapojenie): preladenie na 432 Hz **so zachovaním tempa**, vyrovnanie
//! hlasitosti na −18 LUFS a obmedzovač skutočnej špičky −1 dBTP ako [`UpravaZvuku`] prehrávania
//! (`Prehravanie::nastav_upravu_zvuku` v `orchidea-media`).
//!
//! Prehrávanie chce **rovnako dlhý blok** (hodiny, posun a čas prvej vzorky sa nemenia). Vokodér, prevzorkovač
//! a obmedzovač však vracajú vzorky po svojich dávkach, preto výstup ide cez frontu s **pevným predstihom**
//! [`PREDSTIH_MS`]: na začiatku (a po posune) je vo fronte ticho dĺžky predstihu, každý blok do nej pridá
//! spracované vzorky a vyberie presne toľko, koľko prišlo. Zvuk je teda o predstih neskôr (pri hudbe a rádiu bez
//! obrazu nepostrehnuteľné); keby fronta pretiekla alebo vyschla (nemá – tempo ostáva), počíta sa to v
//! [`UpravaLyry::podtecenie`] a [`UpravaLyry::pretecenie`].
//!
//! Blok má vzorky **po kanáloch** (celý ľavý, potom celý pravý), reťaz aj fronta ich chcú **striedavo**
//! ([`crate::kanaly`]).
//!
//! **Verné preladenie súborov** (len prevzorkovanie, skladba o 1,8 % dlhšia) mení dĺžku – potrebuje upravené
//! hodiny prehrávania, preto tu zatiaľ nie je (rádiá aj súbory idú so zachovaním tempa).

use crate::kanaly::striedavo;
use crate::obmedzovac::Obmedzovac;
use crate::retaz::Preladenie;
use crate::vyrovnanie::Vyrovnanie;
use orchidea_media::zvuk::{BlokZvuku, UpravaZvuku, VzorkyZvuku};
use std::collections::VecDeque;

/// Pevný predstih fronty (ms) – rezerva nad oneskorenie vokodéra (≈ 115 ms) a obmedzovača (5 ms).
pub const PREDSTIH_MS: u32 = 250;
/// Strop skutočnej špičky (dBTP).
pub const STROP_DBTP: f64 = -1.0;
/// Najviac zisku nahor pri vyrovnaní (dB) – tiché nahrávky sa zosilnia len po rezervu špičky.
pub const NAJVIAC_NAHOR_DB: f64 = 12.0;

/// Premenná prostredia pre prehrávač LÝRY (`klic --prehraj --s3` / `--prud`): `432` = preladiť a vyrovnať,
/// `vyrovnat` = len vyrovnať hlasitosť; inak (alebo chýba) bez úpravy. Nastavuje ju LÝRA podľa prepínača 432 Hz.
pub const PREMENNA_UPRAVY: &str = "ORCHIDEA_LYRA_UPRAVA";

/// Voľby z hodnoty [`PREMENNA_UPRAVY`]; `None` = bez úpravy.
pub fn volby_z_textu(t: Option<&str>) -> Option<VolbyUpravy> {
    match t.map(str::trim) {
        Some("432") => Some(VolbyUpravy { preladit_432: true, vyrovnat: true }),
        Some("vyrovnat") => Some(VolbyUpravy { preladit_432: false, vyrovnat: true }),
        _ => None,
    }
}

/// Úprava podľa prostredia prehrávača (pre `Prehravanie::nastav_upravu_zvuku`); `None` = bez úpravy.
pub fn z_prostredia() -> Option<Box<dyn UpravaZvuku>> {
    let t = std::env::var(PREMENNA_UPRAVY).ok();
    volby_z_textu(t.as_deref()).map(|v| Box::new(UpravaLyry::nova(v)) as Box<dyn UpravaZvuku>)
}

/// Čo úprava robí.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VolbyUpravy {
    /// preladiť 440 → 432 Hz (so zachovaním tempa)
    pub preladit_432: bool,
    /// vyrovnať hlasitosť na −18 LUFS
    pub vyrovnat: bool,
}

/// Úprava zvuku LÝRY (pozri hlavičku modulu).
#[derive(Debug)]
pub struct UpravaLyry {
    volby: VolbyUpravy,
    kanaly: usize,
    fs: u32,
    preladenie: Option<Preladenie>,
    vyrovnanie: Option<Vyrovnanie>,
    obmedzovac: Option<Obmedzovac>,
    fronta: VecDeque<f32>,
    medzi: Vec<f32>,
    medzi2: Vec<f32>,
    podtecenie: u64,
    pretecenie: u64,
    /// zisk zo značky ReplayGain súboru (dB) – vyrovnanie od neho začne (ReplayGain 2.0 má cieľ −18 LUFS ako LÝRA)
    zisk_znacky: Option<f64>,
}

impl UpravaLyry {
    /// Úprava s voľbami; reťaz sa pripraví pri prvom bloku (podľa jeho kanálov a frekvencie).
    pub fn nova(volby: VolbyUpravy) -> UpravaLyry {
        UpravaLyry {
            volby,
            kanaly: 0,
            fs: 0,
            preladenie: None,
            vyrovnanie: None,
            obmedzovac: None,
            fronta: VecDeque::new(),
            medzi: Vec::new(),
            medzi2: Vec::new(),
            podtecenie: 0,
            pretecenie: 0,
            zisk_znacky: None,
        }
    }

    pub fn volby(&self) -> VolbyUpravy {
        self.volby
    }

    /// Vzoriek doplnených tichom (fronta vyschla) – má ostať 0.
    pub fn podtecenie(&self) -> u64 {
        self.podtecenie
    }

    /// Vzoriek zahodených pre preplnenú frontu – má ostať 0.
    pub fn pretecenie(&self) -> u64 {
        self.pretecenie
    }

    /// Zisk vyrovnania (dB) pre okno merača; `None` bez vyrovnania alebo pred prvým blokom.
    pub fn zisk_db(&self) -> Option<f64> {
        self.vyrovnanie.as_ref().map(Vyrovnanie::zisk_db)
    }

    /// O koľko rámcov je výstup za vstupom (preladenie tempo nemení): predstih fronty a obmedzovač.
    pub fn oneskorenie(fs: u32) -> usize {
        (u64::from(fs) * u64::from(PREDSTIH_MS) / 1000) as usize + Obmedzovac::oneskorenie_pri(f64::from(fs))
    }

    /// Vzoriek (všetky kanály) v pevnom predstihu.
    fn predstih(&self) -> usize {
        (u64::from(self.fs) * u64::from(PREDSTIH_MS) / 1000) as usize * self.kanaly
    }

    /// Reťaz pre `kanaly` a `fs`; vyrovnanie si pamätá zisk (pri posune v tej istej skladbe nezačína od nuly).
    fn priprav(&mut self, kanaly: usize, fs: u32) {
        let zisk = self.zisk_db().filter(|_| kanaly == self.kanaly && fs == self.fs).or(self.zisk_znacky);
        self.kanaly = kanaly;
        self.fs = fs;
        let f = f64::from(fs);
        self.preladenie = self.volby.preladit_432.then(|| Preladenie::nove(kanaly, crate::POMER_432, true));
        self.vyrovnanie = self.volby.vyrovnat.then(|| {
            let mut v = Vyrovnanie::nove(kanaly, f, NAJVIAC_NAHOR_DB);
            if let Some(z) = zisk {
                v.nastav_zisk_db(z);
            }
            v
        });
        self.obmedzovac = Some(Obmedzovac::novy(kanaly, f, STROP_DBTP));
        self.fronta.clear();
        let p = self.predstih();
        self.fronta.resize(p, 0.0);
    }
}

impl UpravaZvuku for UpravaLyry {
    fn uprav(&mut self, blok: &mut BlokZvuku) {
        let kanaly = blok.rozlozenie.kanalov() as usize;
        let VzorkyZvuku::F32(v) = &mut blok.vzorky else { return };
        if kanaly == 0 || blok.frekvencia == 0 || v.is_empty() {
            return;
        }
        if kanaly != self.kanaly || blok.frekvencia != self.fs {
            self.priprav(kanaly, blok.frekvencia);
        }
        striedavo(v, kanaly, &mut self.medzi2);
        self.medzi.clear();
        match self.preladenie.as_mut() {
            Some(p) => p.spracuj(&self.medzi2, &mut self.medzi),
            None => self.medzi.extend_from_slice(&self.medzi2),
        }
        if let Some(vy) = self.vyrovnanie.as_mut() {
            vy.spracuj(&mut self.medzi);
        }
        self.medzi2.clear();
        match self.obmedzovac.as_mut() {
            Some(o) => o.spracuj(&self.medzi, &mut self.medzi2),
            None => self.medzi2.extend_from_slice(&self.medzi),
        }
        self.fronta.extend(self.medzi2.iter().copied());
        let ramcov = v.len() / kanaly;
        for i in 0..ramcov * kanaly {
            // striedavá fronta späť po kanáloch
            v[i % kanaly * ramcov + i / kanaly] = match self.fronta.pop_front() {
                Some(y) => y,
                None => {
                    self.podtecenie += 1;
                    0.0
                }
            };
        }
        // fronta nesmie rásť (pri zachovaní tempa nerastie): prebytok nad dvojnásobok predstihu sa zahodí po
        // celých rámcoch, aby sa kanály nepomiešali
        let strop = 2 * self.predstih();
        if self.fronta.len() > strop {
            let navyse = (self.fronta.len() - strop) / self.kanaly * self.kanaly;
            self.fronta.drain(..navyse);
            self.pretecenie += navyse as u64;
        }
    }

    fn prerusenie(&mut self) {
        if self.kanaly > 0 {
            let (k, f) = (self.kanaly, self.fs);
            self.priprav(k, f);
        }
    }

    /// Zisk stopy (inak albumu) zo značky; ohraničený ako vyrovnanie (nahor najviac [`NAJVIAC_NAHOR_DB`]).
    fn replaygain(&mut self, rg: Option<&orchidea_media::znacky::ReplayGain>) {
        self.zisk_znacky = rg
            .and_then(|r| r.stopa_db.or(r.album_db))
            .filter(|z| z.is_finite())
            .map(|z| f64::from(z).clamp(-30.0, NAJVIAC_NAHOR_DB));
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::merac_ladenia::MeracLadenia;
    use orchidea_media::zvuk::RozlozenieKanalov;

    const FS: u32 = 48_000;

    /// Stereo sínus `hz` s amplitúdou `a`, `ramcov` rámcov od rámca `od`.
    fn sinus(hz: f64, a: f32, od: usize, ramcov: usize) -> Vec<f32> {
        let mut v = Vec::with_capacity(ramcov * 2);
        for i in od..od + ramcov {
            let x = a * (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(FS)).sin() as f32;
            v.push(x);
            v.push(x);
        }
        v
    }

    /// Blok, aký dáva dekodér: vzorky po kanáloch.
    fn blok(striedave: Vec<f32>, pts: i64) -> BlokZvuku {
        let kanal = |k: usize| striedave.iter().skip(k).step_by(2).copied();
        BlokZvuku {
            frekvencia: FS,
            rozlozenie: RozlozenieKanalov::STEREO,
            ramcov: striedave.len() / 2,
            vzorky: VzorkyZvuku::F32(kanal(0).chain(kanal(1)).collect()),
            pts_ns: Some(pts),
        }
    }

    /// Vzorky bloku striedavo.
    fn vzorky(b: &BlokZvuku) -> Vec<f32> {
        match &b.vzorky {
            VzorkyZvuku::F32(v) => {
                let mut von = Vec::new();
                striedavo(v, 2, &mut von);
                von
            }
            VzorkyZvuku::Cele { .. } => panic!("plávajúce"),
        }
    }

    /// Prehrá `sekund` sínusu po blokoch premenlivej dĺžky; vráti všetok výstup (stereo).
    fn prehraj(u: &mut UpravaLyry, hz: f64, a: f32, sekund: usize) -> Vec<f32> {
        let mut von = Vec::new();
        let mut od = 0;
        let dlzky = [1024usize, 1152, 576, 2048, 480];
        let mut i = 0;
        while od < FS as usize * sekund {
            let n = dlzky[i % dlzky.len()];
            let mut b = blok(sinus(hz, a, od, n), od as i64);
            u.uprav(&mut b);
            assert_eq!(
                (b.ramcov, vzorky(&b).len(), b.pts_ns),
                (n, 2 * n, Some(od as i64)),
                "rovnako dlhý blok"
            );
            von.extend(vzorky(&b));
            od += n;
            i += 1;
        }
        von
    }

    #[test]
    fn blok_ostane_rovnako_dlhy_a_fronta_nerastie() {
        let mut u = UpravaLyry::nova(VolbyUpravy { preladit_432: true, vyrovnat: true });
        let von = prehraj(&mut u, 440.0, 0.25, 30);
        assert!(von.len() >= FS as usize * 30 * 2);
        assert_eq!((u.podtecenie(), u.pretecenie()), (0, 0), "30 s bez vyschnutia aj pretečenia fronty");
        // na začiatku je ticho predstihu, potom zvuk
        let predstih = (FS * PREDSTIH_MS / 1000) as usize * 2;
        assert!(von[..predstih].iter().all(|&x| x == 0.0));
        assert!(von[predstih * 2..].iter().any(|&x| x.abs() > 0.01));
    }

    #[test]
    fn sinus_440_znie_432_a_spicka_pod_stropom() {
        let mut u = UpravaLyry::nova(VolbyUpravy { preladit_432: true, vyrovnat: true });
        let von = prehraj(&mut u, 440.0, 0.9, 12);
        // merač ladenia na výstupe (bez predstihu a nábehu): 432 ± 0,5 Hz
        let mut m = MeracLadenia::novy(2, f64::from(FS));
        m.pridaj(&von[FS as usize * 2 * 2..]);
        let hz = m.ladenie().map(|o| o.a_hz).expect("odhad ladenia");
        assert!((hz - 432.0).abs() < 0.5, "{hz} Hz");
        // obmedzovač: žiadna vzorka nad −1 dBFS (+ rezerva na skutočnú špičku)
        let strop = 10f32.powf(STROP_DBTP as f32 / 20.0);
        let najvacsia = von.iter().fold(0f32, |a, &x| a.max(x.abs()));
        assert!(najvacsia <= strop * 1.001, "{najvacsia}");
    }

    /// Každý kanál má svoj tón. Kým sa vzorky po kanáloch čítali striedavo, kanály sa pomiešali a tón sa stratil.
    #[test]
    fn kanaly_sa_nepomiesaju() {
        for (preladit_432, tony) in [(false, [440.0, 660.0]), (true, [432.0, 648.0])] {
            let mut u = UpravaLyry::nova(VolbyUpravy { preladit_432, vyrovnat: true });
            let (mut von, mut od) = (Vec::new(), 0);
            while od < FS as usize * 10 {
                let ton = |hz: f64, i: usize| {
                    0.25 * (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(FS)).sin() as f32
                };
                let mut b = blok((od..od + 1152).flat_map(|i| [ton(440.0, i), ton(660.0, i)]).collect(), 0);
                u.uprav(&mut b);
                von.extend(vzorky(&b));
                od += 1152;
            }
            for (k, hz) in tony.into_iter().enumerate() {
                let kanal: Vec<f64> =
                    von[FS as usize * 8..].iter().skip(k).step_by(2).map(|x| f64::from(*x)).collect();
                let vykon = kanal.iter().map(|x| x * x).sum::<f64>() / kanal.len() as f64;
                let (mut a, mut b) = (0.0, 0.0);
                for (i, x) in kanal.iter().enumerate() {
                    let f = 2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(FS);
                    (a, b) = (a + x * f.cos(), b + x * f.sin());
                }
                let podiel = 2.0 * (a * a + b * b) / (kanal.len() as f64).powi(2) / vykon;
                assert!(podiel > 0.95, "kanál {k}: {hz} Hz má podiel {podiel:.3}");
            }
        }
    }

    #[test]
    fn bez_preladenia_len_vyrovnanie_ton_ostane() {
        let mut u = UpravaLyry::nova(VolbyUpravy { preladit_432: false, vyrovnat: true });
        let von = prehraj(&mut u, 440.0, 0.25, 8);
        let mut m = MeracLadenia::novy(2, f64::from(FS));
        m.pridaj(&von[FS as usize * 2 * 2..]);
        let hz = m.ladenie().map(|o| o.a_hz).expect("odhad ladenia");
        assert!((hz - 440.0).abs() < 0.5, "{hz} Hz");
        assert!(u.zisk_db().is_some());
    }

    #[test]
    fn replaygain_suboru_je_zaciatok_vyrovnania() {
        let mut u = UpravaLyry::nova(VolbyUpravy { preladit_432: false, vyrovnat: true });
        let rg = orchidea_media::znacky::ReplayGain {
            stopa_db: Some(-6.5),
            stopa_vrchol: None,
            album_db: Some(-3.0),
            album_vrchol: None,
        };
        u.replaygain(Some(&rg));
        let mut b = blok(sinus(440.0, 0.25, 0, 480), 0);
        u.uprav(&mut b);
        let z = u.zisk_db().expect("zisk");
        assert!((z - -6.5).abs() < 0.5, "vyrovnanie začne od značky stopy: {z} dB");
        // bez stopy album, nahor ohraničené, bez značky od nuly
        let mut u = UpravaLyry::nova(VolbyUpravy { preladit_432: false, vyrovnat: true });
        u.replaygain(Some(&orchidea_media::znacky::ReplayGain {
            stopa_db: None,
            album_db: Some(40.0),
            ..rg
        }));
        let mut b = blok(sinus(440.0, 0.25, 0, 480), 0);
        u.uprav(&mut b);
        assert!(u.zisk_db().unwrap() <= NAJVIAC_NAHOR_DB + 0.01);
        let mut u = UpravaLyry::nova(VolbyUpravy { preladit_432: false, vyrovnat: true });
        u.replaygain(None);
        let mut b = blok(sinus(440.0, 0.25, 0, 480), 0);
        u.uprav(&mut b);
        assert!(u.zisk_db().unwrap().abs() < 0.5);
    }

    #[test]
    fn volby_z_prostredia() {
        assert_eq!(volby_z_textu(Some("432")), Some(VolbyUpravy { preladit_432: true, vyrovnat: true }));
        assert_eq!(
            volby_z_textu(Some(" vyrovnat\n")),
            Some(VolbyUpravy { preladit_432: false, vyrovnat: true })
        );
        assert_eq!(volby_z_textu(Some("440")), None);
        assert_eq!(volby_z_textu(None), None);
    }

    #[test]
    fn prerusenie_a_zmena_formatu_zacnu_s_predstihom() {
        let mut u = UpravaLyry::nova(VolbyUpravy { preladit_432: true, vyrovnat: false });
        prehraj(&mut u, 440.0, 0.25, 2);
        u.prerusenie();
        let mut b = blok(sinus(440.0, 0.25, 0, 1024), 0);
        u.uprav(&mut b);
        assert!(
            vzorky(&b).iter().all(|&x| x == 0.0),
            "po posune najprv predstih (ticho), nie dozvuk starého miesta"
        );
        // iná frekvencia: reťaz sa pripraví znova
        let mut b = BlokZvuku { frekvencia: 44_100, ..blok(sinus(440.0, 0.25, 0, 1024), 0) };
        u.uprav(&mut b);
        assert_eq!(b.ramcov, 1024);
        // celé čísla sa neupravujú (prehrávanie ich najprv prevedie – orchidea_media::zvuk::na_plavajuce)
        let mut c = BlokZvuku {
            frekvencia: FS,
            rozlozenie: RozlozenieKanalov::STEREO,
            ramcov: 2,
            vzorky: VzorkyZvuku::Cele { bitov: 16, data: vec![100, -100, 200, -200] },
            pts_ns: None,
        };
        u.uprav(&mut c);
        assert!(matches!(c.vzorky, VzorkyZvuku::Cele { .. }));
        orchidea_media::zvuk::na_plavajuce(&mut c);
        assert_eq!(vzorky(&c)[0], 100.0 / 32768.0);
    }
}
