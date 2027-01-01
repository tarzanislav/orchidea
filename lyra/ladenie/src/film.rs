//! **Vyrovnanie hlasitosti filmov a televízie:** tichý dialóg zosilní, výbuch stíši, takže sa film dá pozerať večer
//! potichu bez ovládača v ruke. Tá istá reťaz robí aj zosilnenie nad 100 %.
//!
//! Hudba v LÝRE ([`crate::vyrovnanie`]) mení zisk najviac o 1 dB za sekundu, aby skladba nestratila dynamiku. Film
//! potrebuje opak: výbuch po šepote treba stíšiť hneď a po ňom zase počuť reč.
//!
//! - **Čo sa meria** (ITU-R BS.1770, desaťkrát za sekundu): rozhoduje hlasitosť za 3 s, aby zisk neposkakoval
//!   s každou slabikou. Náhly výbuch prezradí skôr hlasitosť za 0,4 s a za 0,1 s ([`NAHLE`]).
//! - **Cieľ** je [`CIEL_LUFS`], nahor najviac [`NAJVIAC_NAHOR_DB`], nadol [`NAJVIAC_NADOL_DB`].
//! - **Tiché pozadie** (vietor, izba) sa zosilní tým menej, čím je tichšie ([`REC_LUFS`]); ticho zisk nemení.
//! - Špičky nad −1 dBTP stlmí obmedzovač ([`crate::obmedzovac`]), ktorý zvuk oneskorí asi o 5 ms.
//!
//! Vypnutá úprava nič nepočíta: zisk sa vráti na nulu a zvuk ide ďalej bez zmeny.

use crate::hlasitost::MeracHlasitosti;
use crate::kanaly::{po_kanaloch, striedavo};
use crate::obmedzovac::Obmedzovac;
use orchidea_jadro::matematika;
use orchidea_media::zvuk::{BlokZvuku, RozlozenieKanalov, UpravaZvuku, VzorkyZvuku};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub const CIEL_LUFS: f64 = -18.0;
pub const NAJVIAC_NAHOR_DB: f64 = 12.0;
pub const NAJVIAC_NADOL_DB: f64 = 15.0;
/// O koľko smie byť hlasitosť za 0,4 s a za 0,1 s nad trojsekundovou, kým sa zisk zmení podľa nej.
pub const NAHLE: [f64; 2] = [4.0, 8.0];
/// Tichšie už býva len pozadie; pri [`TICHO_LUFS`] sa nezosilňuje vôbec.
pub const REC_LUFS: f64 = -36.0;
pub const TICHO_LUFS: f64 = -50.0;
/// Zosilňuje a z pozadia sa vracia pomaly, príliš hlasný zvuk stíši hneď.
const POMALY_DB_S: f64 = 4.0;
const RYCHLO_DB_S: f64 = 80.0;
const PO_VYBUCHU_DB_S: f64 = 12.0;
/// Po výbuchu trojsekundová hlasitosť ešte dlho klame; platí najviac o toľko viac než za 0,4 s.
const STICHLO_LU: f64 = 6.0;
/// Zapnutie uprostred filmu: kým zisk prvý raz nedobehne cieľ, ani nadol nejde rýchlejšie ako takto.
const NABEH_DB_S: f64 = 12.0;
/// Vypnutie: na pokyn človeka a potichu samo (poistka tepla).
const VYPNUTIE_DB_S: f64 = 20.0;
const TICHE_VYPNUTIE_DB_S: f64 = 3.0;
const STROP_DBTP: f64 = -1.0;
/// Zosilnenie nad 100 % najviac o toľko.
pub const NAJVIAC_ZOSILNIT_DB: f32 = 12.0;

/// Ovládanie bežiacej úpravy z iného miesta; zmena platí od ďalšieho dekódovaného zvuku.
#[derive(Debug, Default)]
pub struct Ovladanie {
    vyrovnat: AtomicBool,
    zosilnit: AtomicU32,
    /// vyrovnanie v poslednom bloku; pokračuje od neho aj nová úprava po zmene stopy
    vyrovnanie: AtomicU32,
}

impl Ovladanie {
    pub fn nastav(&self, vyrovnat: bool, zosilnit_db: f32) {
        let z = if zosilnit_db.is_finite() { zosilnit_db.clamp(0.0, NAJVIAC_ZOSILNIT_DB) } else { 0.0 };
        self.vyrovnat.store(vyrovnat, Ordering::Relaxed);
        self.zosilnit.store(z.to_bits(), Ordering::Relaxed);
    }

    /// (vyrovnať, o koľko dB zosilniť)
    pub fn stav(&self) -> (bool, f32) {
        (self.vyrovnat.load(Ordering::Relaxed), f32::from_bits(self.zosilnit.load(Ordering::Relaxed)))
    }

    /// O koľko dB sa práve zosilňuje (kladné) alebo stišuje, bez zosilnenia nad 100 %.
    pub fn vyrovnanie_db(&self) -> f32 {
        f32::from_bits(self.vyrovnanie.load(Ordering::Relaxed))
    }

    pub fn treba(&self) -> bool {
        let (vyrovnat, zosilnit) = self.stav();
        vyrovnat || zosilnit > 0.0
    }
}

#[derive(Debug)]
struct Retaz {
    rozlozenie: RozlozenieKanalov,
    fs: u32,
    kanaly: usize,
    merac: MeracHlasitosti,
    obmedzovac: Obmedzovac,
    /// rámcov do najbližšieho merania
    do_merania: usize,
    /// kam zisk práve smeruje a o koľko dB za sekundu; `None` = ostáva, aký je
    smer: Option<(f64, f64)>,
    /// oneskorený zvuk obmedzovača sa ešte len pridáva
    nabeh: bool,
}

#[derive(Debug)]
pub struct UpravaFilmu {
    ovladanie: Arc<Ovladanie>,
    retaz: Option<Retaz>,
    /// vyrovnanie bez zosilnenia; prežije posun aj zmenu stopy
    vyrovnanie_db: f64,
    zisk_db: f64,
    /// zapnuté uprostred filmu, zisk ešte nedobehol cieľ
    nabieha: bool,
    vypnutie_db_s: f64,
    zosilnene: Vec<f32>,
    vystup: Vec<f32>,
}

/// Váhy kanálov podľa BS.1770: basový sa nepočíta, obvodové po bokoch majú 1,41.
pub(crate) fn vahy(r: RozlozenieKanalov) -> Vec<f64> {
    type K = RozlozenieKanalov;
    let bocne = K::BOCNY_LAVY | K::BOCNY_PRAVY;
    // jediný pár obvodových stojí po bokoch, aj keď sa volá zadný; pri 7.1 sú zadné naozaj vzadu
    let obvodove = if r.0 & bocne != 0 { bocne } else { K::ZADNY_LAVY | K::ZADNY_PRAVY };
    let vaha = |b: u32| match b {
        K::BASY => 0.0,
        b if b & obvodove != 0 => 1.41,
        _ => 1.0,
    };
    (0..32).map(|b| 1u32 << b).filter(|b| r.0 & b != 0).map(vaha).collect()
}

pub(crate) fn nasobok(db: f64) -> f32 {
    matematika::mocnina(10.0, db / 20.0) as f32
}

impl Retaz {
    fn nova(rozlozenie: RozlozenieKanalov, fs: u32) -> Self {
        let vahy = vahy(rozlozenie);
        let kanaly = vahy.len();
        Self {
            rozlozenie,
            fs,
            kanaly,
            merac: MeracHlasitosti::s_vahami(vahy, f64::from(fs)),
            obmedzovac: Obmedzovac::novy(kanaly, f64::from(fs), STROP_DBTP),
            do_merania: fs as usize / 10,
            smer: None,
            nabeh: true,
        }
    }

    /// Kam má zisk smerovať podľa toho, čo sa práve ozýva.
    fn zmeraj(&mut self, teraz_db: f64) {
        let m = &self.merac;
        let (Some(najnovsia), okamzita) = (m.najnovsia(), m.okamzita()) else { return };
        let nahle = (najnovsia - NAHLE[1]).max(okamzita.map_or(f64::MIN, |o| o - NAHLE[0]));
        let l = m.kratkodoba().or(okamzita).unwrap_or(najnovsia);
        let l = l.min(okamzita.unwrap_or(l) + STICHLO_LU).max(nahle);
        self.smer = if l < TICHO_LUFS {
            None
        } else if l < REC_LUFS {
            Some((NAJVIAC_NAHOR_DB * (l - TICHO_LUFS) / (REC_LUFS - TICHO_LUFS), POMALY_DB_S))
        } else {
            let ciel = (CIEL_LUFS - l).clamp(-NAJVIAC_NADOL_DB, NAJVIAC_NAHOR_DB);
            let rychlost = match teraz_db {
                z if ciel < z => RYCHLO_DB_S,
                // reč hneď po výbuchu: najprv rýchlo späť na pôvodnú hlasitosť
                z if z < 0.0 => PO_VYBUCHU_DB_S,
                _ => POMALY_DB_S,
            };
            Some((ciel, rychlost))
        };
    }
}

impl UpravaFilmu {
    pub fn nova(ovladanie: Arc<Ovladanie>) -> Self {
        let vyrovnanie_db = f64::from(ovladanie.vyrovnanie_db());
        Self {
            ovladanie,
            retaz: None,
            vyrovnanie_db,
            zisk_db: vyrovnanie_db,
            nabieha: false,
            vypnutie_db_s: VYPNUTIE_DB_S,
            zosilnene: Vec::new(),
            vystup: Vec::new(),
        }
    }

    /// Zisk na konci posledného bloku (dB).
    pub fn zisk_db(&self) -> f64 {
        self.zisk_db
    }

    /// Ide zvuk cez reťaz (aj keď sa po vypnutí zisk ešte len vracia na nulu)?
    pub fn bezi(&self) -> bool {
        self.retaz.is_some()
    }

    /// Najbližšie zapnutie je uprostred filmu: zisk nabehne plynule, aj keď práve hrá výbuch.
    pub fn nabehni_plynule(&mut self) {
        self.nabieha = true;
    }

    /// Ako rýchlo sa zisk po vypnutí vráti na nulu: `potichu`, keď vypnutie nikto nežiadal.
    pub fn vypinaj_potichu(&mut self, potichu: bool) {
        self.vypnutie_db_s = if potichu { TICHE_VYPNUTIE_DB_S } else { VYPNUTIE_DB_S };
    }

    /// Pokračuje od merania, ktoré doteraz len posudzovalo film ([`crate::vyrovnanie_filmu`]) – cieľ je známy hneď.
    pub(crate) fn prevezmi(&mut self, rozlozenie: RozlozenieKanalov, fs: u32, merac: MeracHlasitosti) {
        if self.retaz.is_none() {
            let mut r = Retaz { merac, ..Retaz::nova(rozlozenie, fs) };
            r.zmeraj(self.vyrovnanie_db);
            self.retaz = Some(r);
        }
    }

    /// O koľko je zvuk za reťazou neskôr (ns).
    fn oneskorenie(&self) -> i64 {
        self.retaz
            .as_ref()
            .map_or(0, |r| r.obmedzovac.oneskorenie() as i64 * 1_000_000_000 / i64::from(r.fs.max(1)))
    }
}

impl UpravaZvuku for UpravaFilmu {
    fn uprav(&mut self, blok: &mut BlokZvuku) {
        let (rozlozenie, fs) = (blok.rozlozenie, blok.frekvencia);
        let VzorkyZvuku::F32(v) = &mut blok.vzorky else { return };
        if rozlozenie.0 == 0 || fs < 1000 || v.is_empty() {
            return;
        }
        let (vyrovnat, zosilnit) = self.ovladanie.stav();
        if self.retaz.as_ref().is_none_or(|r| r.rozlozenie != rozlozenie || r.fs != fs) {
            if !self.ovladanie.treba() {
                (self.retaz, self.vyrovnanie_db, self.zisk_db) = (None, 0.0, 0.0);
                return;
            }
            self.retaz = Some(Retaz::nova(rozlozenie, fs));
        }
        let Some(r) = &mut self.retaz else { return };
        let k = r.kanaly;
        striedavo(v, k, &mut self.zosilnene);
        let mut zvysok = &mut self.zosilnene[..];
        while !zvysok.is_empty() {
            let n = r.do_merania.min(zvysok.len() / k);
            let (kus, dalej) = zvysok.split_at_mut(n * k);
            zvysok = dalej;
            if vyrovnat {
                r.merac.pridaj(kus);
            }
            r.do_merania -= n;
            if r.do_merania == 0 {
                r.do_merania = fs as usize / 10;
                if vyrovnat {
                    r.zmeraj(self.vyrovnanie_db);
                }
            }
            let (ciel, rychlost) = match r.smer {
                _ if !vyrovnat => (0.0, self.vypnutie_db_s),
                Some((ciel, rychlost)) if self.nabieha => (ciel, rychlost.min(NABEH_DB_S)),
                smer => smer.unwrap_or((self.vyrovnanie_db, POMALY_DB_S)),
            };
            let krok = rychlost * n as f64 / f64::from(fs);
            self.vyrovnanie_db += (ciel - self.vyrovnanie_db).clamp(-krok, krok);
            if self.nabieha && vyrovnat && r.smer.is_some() && self.vyrovnanie_db == ciel {
                self.nabieha = false;
            }
            let novy = self.vyrovnanie_db + f64::from(zosilnit);
            let (g0, g1) = (nasobok(self.zisk_db), nasobok(novy));
            self.zisk_db = novy;
            for (i, ramec) in kus.chunks_exact_mut(k).enumerate() {
                let g = g0 + (g1 - g0) * (i + 1) as f32 / n as f32;
                ramec.iter_mut().for_each(|x| *x *= g);
            }
        }
        self.ovladanie.vyrovnanie.store((self.vyrovnanie_db as f32).to_bits(), Ordering::Relaxed);
        self.vystup.clear();
        r.obmedzovac.spracuj(&self.zosilnene, &mut self.vystup);

        // obmedzovač zvuk oneskorí; aby sa pri zapnutí a vypnutí nič neozvalo, oba zvuky sa počas bloku prelínajú
        let koniec = !self.ovladanie.treba() && self.zisk_db == 0.0;
        if r.nabeh || koniec {
            let ramcov = (self.vystup.len() / k) as f32;
            let ramce = self.vystup.chunks_exact_mut(k).zip(self.zosilnene.chunks_exact(k));
            for (i, (oneskorene, priame)) in ramce.enumerate() {
                let a = (i + 1) as f32 / ramcov;
                let a = if koniec { 1.0 - a } else { a };
                oneskorene.iter_mut().zip(priame).for_each(|(o, p)| *o = *o * a + p * (1.0 - a));
            }
            r.nabeh = false;
        }
        po_kanaloch(&self.vystup, k, v);
        if koniec {
            self.retaz = None;
        }
    }

    fn oneskorenie_ns(&self) -> i64 {
        self.oneskorenie()
    }

    /// Po posune sa meria odznova, zisk ostáva.
    fn prerusenie(&mut self) {
        if let Some(r) = &mut self.retaz {
            r.merac.zabudni_okno();
            r.obmedzovac = Obmedzovac::novy(r.kanaly, f64::from(r.fs), STROP_DBTP);
            (r.nabeh, r.smer, r.do_merania) = (true, None, r.fs as usize / 10);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::hlasitost::MeracSpicky;

    const FS: u32 = 48_000;

    /// Šum s danou hlasitosťou (LUFS) v stereu; rovnaký v oboch kanáloch.
    fn sum(lufs: f64, sekund: f64) -> Vec<f32> {
        let mut x = 0x1234_5678_u32;
        let mut v: Vec<f32> = (0..(sekund * f64::from(FS)) as usize)
            .flat_map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let s = (x >> 8) as f32 / (1 << 23) as f32 - 1.0;
                [s, s]
            })
            .collect();
        let g = nasobok(lufs - hlasitost(&v));
        v.iter_mut().for_each(|s| *s *= g);
        v
    }

    fn hlasitost(striedave: &[f32]) -> f64 {
        let mut m = MeracHlasitosti::novy(2, f64::from(FS));
        m.pridaj(striedave);
        m.integrovana().unwrap_or(-99.0)
    }

    fn prehraj(u: &mut UpravaFilmu, striedave: &[f32]) -> Vec<f32> {
        let mut von = Vec::new();
        for kus in striedave.chunks(1536 * 2) {
            let mut data = vec![0.0; kus.len()];
            po_kanaloch(kus, 2, &mut data);
            let mut b = BlokZvuku::f32(FS, RozlozenieKanalov::STEREO);
            (b.ramcov, b.vzorky) = (kus.len() / 2, VzorkyZvuku::F32(data));
            u.uprav(&mut b);
            let VzorkyZvuku::F32(d) = &b.vzorky else { unreachable!() };
            assert_eq!(d.len(), kus.len(), "blok ostane rovnako dlhý");
            let mut s = Vec::new();
            striedavo(d, 2, &mut s);
            von.extend(s);
        }
        von
    }

    fn zapnuta(vyrovnat: bool, zosilnit: f32) -> (Arc<Ovladanie>, UpravaFilmu) {
        let o = Arc::new(Ovladanie::default());
        o.nastav(vyrovnat, zosilnit);
        (o.clone(), UpravaFilmu::nova(o))
    }

    fn cast(v: &[f32], od_s: f64, po_s: f64) -> &[f32] {
        &v[(od_s * f64::from(FS)) as usize * 2..(po_s * f64::from(FS)) as usize * 2]
    }

    #[test]
    fn tichy_dialog_a_vybuch() {
        let film = [sum(-30.0, 15.0), sum(-8.0, 5.0), sum(-30.0, 15.0)].concat();
        let von = prehraj(&mut zapnuta(true, 0.0).1, &film);
        let l = |od, po| hlasitost(cast(&von, od, po));
        println!(
            "dialóg {:.1}, výbuch do sekundy {:.1}, ďalej {:.1}",
            l(8.0, 15.0),
            l(15.0, 16.0),
            l(17.0, 20.0)
        );
        println!(
            "dialóg po výbuchu: po 1 s {:.1}, 2 s {:.1}, 4 s {:.1}",
            l(21.0, 21.5),
            l(22.0, 23.0),
            l(24.0, 25.0)
        );
        assert!((l(8.0, 15.0) - CIEL_LUFS).abs() < 1.0, "tichý dialóg sa zosilní");
        assert!(l(15.0, 16.0) < -10.0, "výbuch neprehluší dialóg ani v prvej sekunde");
        assert!((l(17.0, 20.0) - CIEL_LUFS).abs() < 1.5);
        assert!(l(22.0, 23.0) > -28.0, "reč po výbuchu nie je tichšia ako vo filme");
        assert!((l(26.0, 35.0) - CIEL_LUFS).abs() < 1.5);
        let spicka = MeracSpicky::novy(2).pridaj(&von);
        assert!(spicka <= nasobok(STROP_DBTP) * 1.005, "{spicka}");
    }

    #[test]
    fn tiche_pozadie_sa_nezosilni() {
        let film = [sum(-28.0, 10.0), sum(-47.0, 10.0), sum(-60.0, 10.0)].concat();
        let von = prehraj(&mut zapnuta(true, 0.0).1, &film);
        let l = |od, po| hlasitost(cast(&von, od, po));
        assert!((l(16.0, 20.0) + 47.0 - 2.6).abs() < 0.5, "vietor sa zosilní len málo: {}", l(16.0, 20.0));
        assert!((l(24.0, 30.0) + 60.0 - 2.6).abs() < 0.5, "ticho zisk nemení: {}", l(24.0, 30.0));
    }

    /// Pauza medzi vetami ani krátke stíchnutie zisk nerozhojdá.
    #[test]
    fn pauzy_v_reci() {
        let veta = [sum(-28.0, 2.0), sum(-65.0, 1.0)].concat();
        let (_, mut u) = zapnuta(true, 0.0);
        prehraj(&mut u, &veta.repeat(4));
        let zisky: Vec<f64> = (0..12)
            .map(|i| {
                prehraj(&mut u, cast(&veta.repeat(2), 0.5 * f64::from(i % 6), 0.5 * f64::from(i % 6 + 1)));
                u.zisk_db()
            })
            .collect();
        let (naj, najm) = zisky.iter().fold((f64::MIN, f64::MAX), |a, z| (a.0.max(*z), a.1.min(*z)));
        assert!(naj - najm < 2.5, "{zisky:?}");
    }

    /// Bez úpravy ide zvuk ďalej do poslednej vzorky rovnaký; pri zapnutí ani vypnutí nič necvakne.
    #[test]
    fn zapnutie_a_vypnutie() {
        let ton: Vec<f32> = (0..FS as usize * 12)
            .flat_map(|i| {
                let s = 0.1 * (2.0 * std::f64::consts::PI * 300.0 * i as f64 / f64::from(FS)).sin() as f32;
                [s, -s]
            })
            .collect();
        let (o, mut u) = zapnuta(false, 0.0);
        assert_eq!(prehraj(&mut u, cast(&ton, 0.0, 2.0)), cast(&ton, 0.0, 2.0));
        assert!(u.retaz.is_none());
        let mut von = Vec::new();
        for (od, po, vyrovnat, zosilnit) in [
            (0.0, 3.072, true, 0.0),
            (3.072, 5.12, true, 6.0),
            (5.12, 9.216, false, 0.0),
            (9.216, 12.0, false, 0.0),
        ] {
            o.nastav(vyrovnat, zosilnit);
            von.extend(prehraj(&mut u, cast(&ton, od, po)));
        }
        assert!(u.retaz.is_none() && u.zisk_db() == 0.0);
        assert_eq!(cast(&von, 9.216, 12.0), cast(&ton, 9.216, 12.0));
        let skok = |v: &[f32]| v.iter().zip(&v[2..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        // najviac o 12 + 6 dB hlasnejší tón, teda najviac osemkrát strmší
        assert!(skok(&von) < 8.2 * skok(&ton), "{} {}", skok(&von), skok(&ton));
        assert!(skok(cast(&von, 5.0, 12.0)) < 8.2 * skok(&ton));
    }

    #[test]
    fn zosilnenie_nad_100_percent() {
        let von = prehraj(&mut zapnuta(false, 6.0).1, &sum(-30.0, 6.0));
        assert!((hlasitost(cast(&von, 1.0, 6.0)) + 24.0).abs() < 0.2);
        let von = prehraj(&mut zapnuta(false, 12.0).1, &sum(-10.0, 6.0));
        assert!(von.iter().all(|x| x.abs() <= nasobok(STROP_DBTP) * 1.005), "bez skreslenia nad plný rozsah");
    }

    /// Posun: zisk ostane, zvuk sa začne bez cvaknutia a bez starého miesta.
    #[test]
    fn posun_zachova_zisk() {
        let (_, mut u) = zapnuta(true, 0.0);
        prehraj(&mut u, &sum(-28.0, 8.0));
        let pred = u.zisk_db();
        assert!((pred - 10.0).abs() < 0.7, "{pred}");
        u.prerusenie();
        let von = prehraj(&mut u, &sum(-28.0, 1.0));
        assert!((hlasitost(cast(&von, 0.0, 1.0)) + 18.0).abs() < 1.0);
    }

    #[test]
    fn vahy_kanalov() {
        assert_eq!(vahy(RozlozenieKanalov::STEREO), [1.0; 2]);
        assert_eq!(vahy(RozlozenieKanalov::S5_1), [1.0, 1.0, 1.0, 0.0, 1.41, 1.41]);
        assert_eq!(vahy(RozlozenieKanalov::S5_1_ZADNE), [1.0, 1.0, 1.0, 0.0, 1.41, 1.41]);
        assert_eq!(vahy(RozlozenieKanalov::S7_1), [1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.41, 1.41]);
    }

    #[test]
    fn iny_format_uprostred() {
        let (_, mut u) = zapnuta(true, 3.0);
        for (fs, r) in [
            (48_000, RozlozenieKanalov::S5_1),
            (44_100, RozlozenieKanalov::MONO),
            (48_000, RozlozenieKanalov::S7_1),
        ] {
            let mut b = BlokZvuku::f32(fs, r);
            b.ramcov = 4096;
            // každý kanál má svoju hodnotu, po úprave musí ostať svoja
            b.vzorky =
                VzorkyZvuku::F32((0..b.kanalov()).flat_map(|k| vec![0.01 * (k + 1) as f32; 4096]).collect());
            u.uprav(&mut b);
            let VzorkyZvuku::F32(v) = &b.vzorky else { unreachable!() };
            for k in 0..b.kanalov() {
                let podiel = v[k * 4096 + 4000] / v[4000];
                assert!((podiel - (k + 1) as f32).abs() < 0.01 * (k + 1) as f32, "{r:?} kanál {k}: {podiel}");
            }
        }
        u.uprav(&mut BlokZvuku::cele(48_000, RozlozenieKanalov::STEREO, 16));
        assert_eq!(MeracSpicky::novy(1).pridaj(&[]), 0.0);
    }
}
