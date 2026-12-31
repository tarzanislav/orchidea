//! **H497 – ovládanie na strane správcu systému:** výkon pri stlačení (V3 kontroly H496), stlačenia, ktoré jadro
//! zlúčilo s držaním (H70), čakanie stlačenia v jadre (H27) a súhrn `OVLADANIE cast=vstup`.
//!
//! **V3:** po 20 s bez práce ostane krabičke jedno jadro na najnižšom takte (R161). Prvé stlačenie sa preto
//! kreslilo najpomalšie a návrat prišiel až s ďalším krokom strážcu (do 1 až 4 s) – pri pomalom listovaní vôbec.
//! [`Spravca::clovek`] teraz pred odoslaním klávesu vráti takt spred zaparkovania a po odoslaní zapne jadrá
//! (zapnutie jadra trvá dlhšie, kláves naň nečaká). O teplote rozhoduje ďalej strážca
//! ([`crate::strazca::Regulator::clovek`]); po 20 s pokoja sa krabička zaparkuje ako doteraz. Žiadny časovač navyše.

use super::ir::Pocty;
use super::{PREDPONA, SUHRN_PO, alebo_pomlcka};
use crate::ovladac::{MeranieVstupu, OpakovanieKlavesov};
use crate::strazca::{Hardver, Regulator, Uroven};
use crate::sys::DavkaVstupu;
use std::time::{Duration, Instant};

/// Súhrn príde po minúte bez stlačenia (alebo po 10 min stláčania), najviac raz za [`SUHRN_PO`].
const SUHRN_PO_POKOJI: Duration = Duration::from_secs(60);

/// Kedy vypísať súhrn – spoločné pre správcu systému aj Domov. Bez vlastného časovača: pýta sa pri prebudení, ktoré
/// aj tak je.
#[derive(Debug, Default, Clone, Copy)]
pub struct KedySuhrn {
    prve: Option<Instant>,
    posledne: Option<Instant>,
    suhrn: Option<Instant>,
}

impl KedySuhrn {
    pub fn stlacenie(&mut self, teraz: Instant) {
        self.prve.get_or_insert(teraz);
        self.posledne = Some(teraz);
    }

    /// Čas na súhrn? (potom sa počíta odznova)
    pub fn cas(&mut self, teraz: Instant) -> bool {
        let od = |t: Instant| teraz.saturating_duration_since(t);
        let (Some(prve), Some(posledne)) = (self.prve, self.posledne) else { return false };
        let ano = self.suhrn.is_none_or(|t| od(t) >= SUHRN_PO)
            && (od(posledne) >= SUHRN_PO_POKOJI || od(prve) >= SUHRN_PO);
        if ano {
            *self = KedySuhrn { suhrn: Some(teraz), ..KedySuhrn::default() };
        }
        ano
    }
}

/// Počty od posledného súhrnu.
#[derive(Debug, Default)]
struct Suhrn {
    ir: Pocty,
    usb: u32,
    cec: super::cec::Pocty,
    /// najdlhšie čakanie stlačenia v jadre (ms)
    cakanie_ms: Option<u64>,
    takt_mhz: Option<u32>,
    jadier: Option<u32>,
    zaparkovane: u32,
    zdvihnute: u32,
    nezdvihnute: u32,
    zapnutie_jadier_ms: Option<u64>,
    odpoved_ms: Option<u64>,
    bez_domova: u32,
}

/// Ovládanie v hlavnej slučke správcu systému.
#[derive(Debug, Default)]
pub struct Spravca {
    pub opakovanie: OpakovanieKlavesov,
    meranie: MeranieVstupu,
    zlucenych: u64,
    hlasene: Option<Instant>,
    /// úroveň, ktorej jadrá sa zapnú po odoslaní klávesov
    jadra_cakaju: Option<Uroven>,
    kedy: KedySuhrn,
    s: Suhrn,
}

fn mensie<T: Ord>(a: &mut Option<T>, b: T) {
    if a.as_ref().is_none_or(|x| b < *x) {
        *a = Some(b);
    }
}

impl Spravca {
    /// Dávka vstupov (IR, klávesnica): stlačenia zlúčené jadrom ([`super::ir`]) a ich hlasitosť, čakanie v jadre,
    /// počty. Vráti riadky denníka.
    pub fn davka(
        &mut self,
        d: &DavkaVstupu,
        hlasitost: &mut crate::hlasitost::RiadenieHlasitosti,
        domov: bool,
        teraz: Instant,
    ) -> Vec<String> {
        let mut riadky = Vec::new();
        // H70: opakovanie zlúčeného klávesu pri držaní chvíľu nie (krok by bol dvakrát); H73: ani krok hlasitosti
        for k in &d.zlucene {
            self.opakovanie.zlucene(*k, teraz);
            if let Some(krok) = crate::hlasitost::Krok::z_klavesu(*k) {
                hlasitost.zlucene(krok, teraz);
            }
            self.zlucenych += 1;
            if self.hlasene.is_none_or(|t| teraz.saturating_duration_since(t) >= Duration::from_secs(10)) {
                self.hlasene = Some(teraz);
                riadky.push(format!(
                    "TV vstup (IR): rýchle opakované stlačenie – jadro (rc-core, NEC) ho zlúčilo s predošlým, KLÍČ \
                     ho posiela ako nové (H70; od štartu {}×)",
                    self.zlucenych
                ));
            }
        }
        // H27: čakanie stlačenia v jadre (časť odozvy pred Domovom) – do záznamu po 10 a pri pomalom
        if let Some(ms) = d.cakanie {
            self.s.cakanie_ms = self.s.cakanie_ms.max(Some(ms));
            if domov {
                riadky.extend(self.meranie.stlacenie("klávesnica/IR", ms, teraz));
            }
        }
        let nove = d.klavesy.iter().filter(|k| !k.1).count() as u32;
        self.s.ir.pridaj(d.ir);
        self.s.usb += nove.saturating_sub(d.ir.stlaceni);
        if nove > 0 || d.ir != Pocty::default() {
            self.kedy.stlacenie(teraz);
        }
        riadky
    }

    /// Čakanie tlačidla ovládača televízora v jadre (H27).
    pub fn cakanie_cec(&mut self, ms: u64, domov: bool, teraz: Instant) -> Option<String> {
        self.s.cakanie_ms = self.s.cakanie_ms.max(Some(ms));
        if domov { self.meranie.stlacenie("CEC", ms, teraz) } else { None }
    }

    /// Počty z ovládača televízora.
    pub fn cec(&mut self, p: super::cec::Pocty, teraz: Instant) {
        if p != super::cec::Pocty::default() {
            self.kedy.stlacenie(teraz);
            self.s.cec.pridaj(p);
        }
    }

    /// **V3:** človek práve stlačil kláves – krabička hneď na úroveň, ktorú dovoľuje strážca tepla (zaparkovaná na
    /// úroveň spred zaparkovania). Platí aj počas filmu a v jeho pauze: chladné prehrávanie drží takt nižšie než
    /// strážca a najbližší krok strážcu (do 1 s) ho vráti. Nikdy neznižuje. `smie` = nebeží hybrid ani tepelný pokus.
    /// Volať pred odoslaním klávesu Domovu; jadrá zapne [`Self::po_klavesoch`].
    pub fn clovek(&mut self, r: &mut Regulator, hw: &mut impl Hardver, smie: bool) {
        let u = r.uroven();
        let (jadra, takt) = hw.uplatnena().unwrap_or((u.jadra, u.takt_khz));
        mensie(&mut self.s.takt_mhz, takt / 1000);
        mensie(&mut self.s.jadier, jadra);
        if !smie {
            return;
        }
        let zaparkovane = r.zaparkovane();
        self.s.zaparkovane += u32::from(zaparkovane);
        let _ = r.clovek();
        let u = r.uroven();
        let vyssia = Uroven { jadra: u.jadra.max(jadra), takt_khz: u.takt_khz.max(takt), ..u };
        if !r.nudza() && (vyssia.jadra, vyssia.takt_khz) != (jadra, takt) {
            hw.uplatni(&Uroven { jadra, ..vyssia });
            self.jadra_cakaju = Some(vyssia);
            self.s.zdvihnute += 1;
        } else {
            self.s.nezdvihnute += u32::from(zaparkovane);
        }
    }

    /// Klávesy sú odoslané – jadrá podľa úrovne, na ktorú sa krabička vrátila.
    pub fn po_klavesoch(&mut self, hw: &mut impl Hardver) {
        if let Some(u) = self.jadra_cakaju.take() {
            let t = Instant::now();
            hw.uplatni(&u);
            self.s.zapnutie_jadier_ms = self.s.zapnutie_jadier_ms.max(Some(t.elapsed().as_millis() as u64));
        }
    }

    /// Riadok `OVLADANIE cast=vstup`, keď je naň čas. `domov` = najdlhšia odpoveď správcu Domovu (ms) a klávesy bez
    /// bežiaceho Domova (`RiadenieTv::vezmi_ovladanie`) – pýta sa len vtedy.
    pub fn suhrn(&mut self, teraz: Instant, domov: impl FnOnce() -> (Option<u64>, u32)) -> Option<String> {
        if !self.kedy.cas(teraz) {
            return None;
        }
        (self.s.odpoved_ms, self.s.bez_domova) = domov();
        let s = std::mem::take(&mut self.s);
        Some(format!(
            "{PREDPONA} cast=vstup {} usb={} {} cakanie_v_jadre_ms={} takt_min_mhz={} jadier_min={} zaparkovane={} \
             zdvihnute={} nezdvihnute_teplo={} zapnutie_jadier_ms={} odpoved_spravcu_ms={} bez_domova={}",
            s.ir.text(),
            s.usb,
            s.cec.text(),
            alebo_pomlcka(s.cakanie_ms),
            alebo_pomlcka(s.takt_mhz),
            alebo_pomlcka(s.jadier),
            s.zaparkovane,
            s.zdvihnute,
            s.nezdvihnute,
            alebo_pomlcka(s.zapnutie_jadier_ms),
            alebo_pomlcka(s.odpoved_ms),
            s.bez_domova,
        ))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::strazca::{Profil, urovne};

    /// Zapisuje, čo sa uplatnilo.
    #[derive(Default)]
    struct Doska(Vec<(u32, u32)>);

    impl Hardver for Doska {
        fn teplota(&mut self) -> Option<f64> {
            None
        }
        fn takty(&self) -> Vec<u32> {
            Vec::new()
        }
        fn jadier(&self) -> u32 {
            4
        }
        fn uplatni(&mut self, u: &Uroven) {
            self.0.push((u.jadra, u.takt_khz));
        }
        fn uplatnena(&self) -> Option<(u32, u32)> {
            self.0.last().copied()
        }
    }

    fn zaparkovany(teplota: f64) -> (Regulator, Uroven) {
        let mut r = Regulator::novy(
            urovne(&[1_000_000, 1_608_000, 1_908_000], 4),
            Profil { ciel: 60.0, strop: 72.0 },
        );
        r.nastav_parkovanie(true);
        for _ in 0..60 {
            r.krok_s_vytazenim(teplota, 1.0, Some(0.5));
        }
        let pred = r.uroven();
        for _ in 0..8 {
            r.krok_s_vytazenim(teplota, 4.0, Some(0.01));
        }
        assert!(r.zaparkovane());
        assert_eq!((r.uroven().jadra, r.uroven().takt_khz), (1, 1_000_000), "na dne");
        (r, pred)
    }

    /// Stlačenie po pokoji: takt hneď (kláves naň nečaká na jadrá), jadrá po odoslaní; ďalšie stlačenie nič; po 20 s
    /// pokoja znova na dne.
    #[test]
    fn h497_stlacenie_zdvihne_vykon() {
        let (mut r, pred) = zaparkovany(50.0);
        let (mut s, mut hw) = (Spravca::default(), Doska(vec![(1, 1_000_000)]));
        s.clovek(&mut r, &mut hw, true);
        assert_eq!(hw.0[1..], [(1, pred.takt_khz)], "pred klávesom len takt");
        s.po_klavesoch(&mut hw);
        assert_eq!(hw.0.last(), Some(&(pred.jadra, pred.takt_khz)));
        assert!(pred.jadra > 1 && pred.takt_khz > 1_000_000);
        s.clovek(&mut r, &mut hw, true);
        s.po_klavesoch(&mut hw);
        assert_eq!(hw.0.len(), 3, "druhé stlačenie nič nezapisuje");
        // pomalé listovanie (stlačenie za 2 s, vyťaženie pod 15 %) – výkon ostáva
        for _ in 0..20 {
            r.krok_s_vytazenim(50.0, 2.0, Some(0.05));
            s.clovek(&mut r, &mut hw, true);
            assert!(!r.zaparkovane());
        }
        for _ in 0..5 {
            r.krok_s_vytazenim(50.0, 4.0, Some(0.01));
        }
        assert!(r.zaparkovane(), "po 20 s pokoja znova na dne");
    }

    /// Strážca tepla má prednosť: pri teplote nad cieľom, pri strope aj pri rýchlom raste ostáva na dne; počas filmu
    /// sa nič nemení.
    #[test]
    fn h497_teplo_ma_prednost() {
        for t in [61.0, 70.0, 80.0] {
            let (mut r, _) = zaparkovany(50.0);
            for _ in 0..30 {
                r.krok_s_vytazenim(t, 4.0, Some(0.01));
            }
            let (mut s, mut hw) = (Spravca::default(), Doska(vec![(1, 1_000_000)]));
            s.clovek(&mut r, &mut hw, true);
            s.po_klavesoch(&mut hw);
            assert!(hw.0.len() == 1 && r.uroven().jadra == 1, "{t} °C");
        }
        let (mut r, _) = zaparkovany(50.0);
        r.krok_s_vytazenim(58.0, 4.0, Some(0.01)); // +8 °C za 4 s – predpoveď nad cieľom
        assert!(!r.clovek() && r.zaparkovane());
        let (mut r, _) = zaparkovany(50.0);
        let (mut s, mut hw) = (Spravca::default(), Doska::default());
        s.clovek(&mut r, &mut hw, false);
        assert!(hw.0.is_empty() && r.zaparkovane(), "hybrid, pokus");
    }

    /// Film v pauze: chladné prehrávanie drží 1 jadro a nízky takt, strážca dovoľuje viac – OK zdvihne výkon hneď;
    /// film na plnom výkone stlačenie nikdy nezníži; pri núdzi pod stropom nič.
    #[test]
    fn h497_ok_v_pauze_filmu_zdvihne_vykon() {
        let r0 = zaparkovany(50.0).0;
        let mut r = r0.clone();
        r.clovek();
        let u = r.uroven();
        let (mut s, mut hw) = (Spravca::default(), Doska(vec![(1, 1_000_000)]));
        s.clovek(&mut r, &mut hw, true);
        s.po_klavesoch(&mut hw);
        assert_eq!(hw.0.last(), Some(&(u.jadra, u.takt_khz)));
        let mut hw = Doska(vec![(4, 1_908_000)]);
        s.clovek(&mut r0.clone(), &mut hw, true);
        s.po_klavesoch(&mut hw);
        assert_eq!(hw.0, [(4, 1_908_000)], "plný výkon filmu ostáva");
        let mut hw = Doska(vec![(1, 1_000_000)]);
        r.krok_s_vytazenim(69.5, 4.0, Some(0.5));
        s.clovek(&mut r, &mut hw, true);
        s.po_klavesoch(&mut hw);
        assert_eq!(hw.0, [(1, 1_000_000)], "núdza");
    }

    /// Súhrn len po stláčaní, najviac raz za 10 min; bez stlačenia nikdy.
    #[test]
    fn h497_kedy_suhrn() {
        let t0 = Instant::now();
        let t = |s: u64| t0 + Duration::from_secs(s);
        let mut k = KedySuhrn::default();
        assert!(!k.cas(t(10_000)));
        k.stlacenie(t(0));
        assert!(!k.cas(t(59)));
        assert!(k.cas(t(60)), "minúta po poslednom stlačení");
        assert!(!k.cas(t(5_000)), "nič nové");
        k.stlacenie(t(100));
        assert!(!k.cas(t(400)), "najviac raz za 10 min");
        assert!(k.cas(t(660)));
        // stále sa stláča – po 10 min
        for i in 0..70 {
            k.stlacenie(t(2_000 + i * 10));
            assert_eq!(k.cas(t(2_000 + i * 10)), i == 60, "{i}");
        }
    }

    /// Riadok: len čísla a známe slová – žiadny kláves ani názov.
    #[test]
    fn h497_riadok_vstupu() {
        let mut s = Spravca::default();
        let t0 = Instant::now();
        let mut h = crate::hlasitost::RiadenieHlasitosti::default();
        let mut d = DavkaVstupu { klavesy: vec![(28, false, 0), (28, true, 0)], ..DavkaVstupu::default() };
        d.cakanie = Some(7);
        s.davka(&d, &mut h, true, t0);
        assert_eq!(s.suhrn(t0, || panic!("nie je čas")), None);
        let r = s.suhrn(t0 + Duration::from_secs(61), || (Some(3), 2)).unwrap();
        assert!(r.starts_with("OVLADANIE cast=vstup ir=0 ") && r.contains(" usb=1 cec=0 "), "{r}");
        assert!(r.contains(" cakanie_v_jadre_ms=7 "), "{r}");
        assert!(r.ends_with(" odpoved_spravcu_ms=3 bez_domova=2"), "{r}");
        assert!(crate::cierna_skrinka::je_dolezity(&r), "do čiernej skrinky");
        for pole in r.split_whitespace().skip(1) {
            let (_, hodnota) = pole.split_once('=').expect(pole);
            assert!(hodnota == "vstup" || hodnota.chars().all(|c| "0123456789/-".contains(c)), "{pole}");
        }
    }
}
