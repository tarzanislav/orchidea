//! **H497 (S1 kontroly H496) – stlačenia z prijímača IR** (rc-core, protokol NEC – ovládač X96, ktorým vlastník
//! krabičku ovláda): jedno držané OK nikdy nie sú dve a krátke druhé OK sa nestratí.
//!
//! **Čo robí jadro** (6.18, čítaním zdroja `rc-main.c`, `rc-ir-raw.c`, `ir-nec-decoder.c`, `meson-ir.c`):
//! - ovládač NEC pošle po stlačení celý rám (67,5 ms) a pri držaní každých 108 ms krátky kód opakovania (11,8 ms);
//!   niektoré ovládače namiesto neho opakujú celý rám;
//! - kód je hotový ~16 ms po poslednom impulze (najkratší čas protokolu 5,6 ms + 10 ms): od stlačenia po udalosť
//!   v KLÍČI teda najmenej ~85 ms, prvý kód opakovania ~52 ms po ráme, ďalšie po 108 ms;
//! - celý rám pri **pustenom** klávese = `EV_KEY` 1 (nové stlačenie); celý rám toho istého tlačidla pri ešte držanom
//!   klávese **aj** kód opakovania = len `EV_MSC`/`MSC_SCAN` (bez `EV_KEY`). Rovnako ich označí aj `/dev/lircN`
//!   (príznak `REPEAT` dostane aj zlúčený celý rám) – čítanie kódov odtiaľ by nerozlíšilo nič navyše;
//! - kláves pustí 110 ms + čas prijímača po poslednom kóde: s prijímačom Amlogic (16 ms) ~130 ms, pri predvolených
//!   125 ms ~235 ms (hodnota z H70).
//!
//! **Z toho pravidlá:**
//! 1. `EV_KEY` 1 je nové stlačenie. Výnimka: ovládač, ktorý pri držaní opakuje celé rámy (zistí sa z rozostupov),
//!    a rám presne v rytme držania po stratenom ráme – pri OK, Späť, Domov a ▶ je to stále držanie.
//! 2. Kód bez `EV_KEY` pri držanom klávese po medzere nad 160 ms: mimo rytmu držania = nové stlačenie, ktoré jadro
//!    zlúčilo (H70); v rytme držania (stratený kód opakovania) = držanie pri OK, Späť, Domov a ▶, pri šípkach krok.
//! 3. Kód bez `EV_KEY` pri pustenom klávese = opakovanie po stratenom kóde: podržaná šípka pokračuje (predtým sa
//!    zastavila, kým ju človek nepustil a nestlačil znova); samotný kód po dlhej prestávke = stratil sa celý rám,
//!    teda stlačenie, ktoré krabička nevidela (slabé batérie, zlý uhol) – len sa spočíta.

use super::alebo_pomlcka;
use crate::ovladac::{Tlacidlo, opakuje_sa_klaves, z_klavesu};

/// Kódy opakovania NEC idú každých 108 ms.
const PERIODA_US: u64 = 108_000;
/// Prvý kód opakovania po celom ráme: 108 + 11,8 − 67,5 ms (čas konca kódu, nie začiatku).
const PRVE_OPAKOVANIE_US: u64 = 52_300;
/// Najväčšia odchýlka od rytmu držania: časovač jadra (4 ms), prebudenie vlákna prijímača pri plnom procesore.
const ODCHYLKA_US: u64 = 20_000;
/// Medzera medzi kódmi, nad ktorou kód nie je bežné opakovanie (108 ms) – H70.
pub const MEDZERA_NOVEHO_STLACENIA_US: u64 = 160_000;
/// Držanie s najviac tromi stratenými kódmi za sebou je ešte to isté držanie.
const STRATENYCH_NAJVIAC: u64 = 3;
/// Pri ovládači, ktorý opakuje celé rámy, sa ako držanie berie len jeden stratený rám (medzera ~216 ms): dve
/// ťuknutia človeka bývajú ďalej od seba a pri kratších ešte nevidel novú obrazovku (`ovladanie::brana`).
const STRATENYCH_RAMOV: u64 = 1;
/// Podržaná šípka sa opakuje až po tomto čase od stlačenia (ako `REP_DELAY` jadra pre rc-core).
const DRZANIE_OD_US: u64 = 500_000;

/// Hranice histogramu medzier medzi dvoma stlačeniami toho istého tlačidla (ms).
const HRANICE_MEDZIER: [u32; 4] = [150, 250, 400, 800];

/// Kláves, ktorého omylom zdvojené stlačenie niečo vykoná (film sa pustí, zavrú sa dve obrazovky).
pub fn vykonava(kod: u16) -> bool {
    use Tlacidlo as T;
    matches!(
        z_klavesu(kod),
        Some(T::Ok | T::Spat | T::Domov | T::Prehraj | T::PrehrajPauza | T::Pauza | T::Stop | T::Ponuka)
    )
}

/// Čím ovládač pri držaní opakuje.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Opakuje {
    #[default]
    Nevieme,
    Kodmi,
    Ramami,
}

/// Čo znamená koniec správy jadra (`EV_SYN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Koniec {
    Nic,
    /// nové stlačenie, ktoré jadro zlúčilo s držaním
    Stlacenie(u16),
    /// ďalšie opakovanie podržanej šípky (jadro kláves po stratenom kóde pustilo)
    Opakovanie(u16),
}

/// Stav prijímača IR medzi dávkami udalostí.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StavIr {
    /// kláves stlačený a ešte nepustený
    drzany: Option<u16>,
    /// posledný stlačený kláves (aj pustený) a čas jeho stlačenia
    posledny: Option<(u16, u64)>,
    posledny_kod_us: Option<u64>,
    /// posledný kód bol celý rám
    po_rame: bool,
    /// kód v rozpracovanej správe: čas a medzera od predošlého kódu
    v_sprave: Option<(u64, Option<u64>)>,
    opakuje: Opakuje,
    /// kódy bez `EV_KEY` pokračujú v držaní posledného klávesu
    pokracuje: bool,
    pocty: Pocty,
}

/// Počty z prijímača IR od posledného súhrnu – len čísla, žiadne klávesy.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Pocty {
    pub stlaceni: u32,
    /// kódy opakovania pri držanom klávese
    pub opakovani: u32,
    /// nové stlačenia, ktoré jadro zlúčilo s držaním a KLÍČ ich poslal
    pub zlucene_nove: u32,
    /// kódy po stratenom opakovaní, ktoré KLÍČ nechal ako držanie (OK, Späť, Domov, ▶)
    pub zlucene_drzanie: u32,
    /// kódy opakovania bez držaného klávesu (stratil sa kód alebo celý rám)
    pub bez_klavesu: u32,
    /// kroky podržanej šípky po stratenom kóde
    pub obnovene: u32,
    /// samotný kód opakovania po prestávke – stlačenie, ktoré krabička nevidela
    pub nevidene: u32,
    pub najkratsia_ms: Option<u32>,
    pub medzery: [u32; 5],
    /// najdlhší čas od posledného kódu po pustenie klávesu jadrom
    pub pustenie_ms: Option<u32>,
}

impl Pocty {
    pub fn pridaj(&mut self, p: Pocty) {
        self.stlaceni += p.stlaceni;
        self.opakovani += p.opakovani;
        self.zlucene_nove += p.zlucene_nove;
        self.zlucene_drzanie += p.zlucene_drzanie;
        self.bez_klavesu += p.bez_klavesu;
        self.obnovene += p.obnovene;
        self.nevidene += p.nevidene;
        self.najkratsia_ms = [self.najkratsia_ms, p.najkratsia_ms].into_iter().flatten().min();
        self.pustenie_ms = self.pustenie_ms.max(p.pustenie_ms);
        for (a, b) in self.medzery.iter_mut().zip(p.medzery) {
            *a += b;
        }
    }

    fn medzera(&mut self, us: u64) {
        let ms = u32::try_from(us / 1000).unwrap_or(u32::MAX);
        self.najkratsia_ms = Some(self.najkratsia_ms.map_or(ms, |m| m.min(ms)));
        let i = HRANICE_MEDZIER.iter().position(|h| ms < *h).unwrap_or(HRANICE_MEDZIER.len());
        self.medzery[i] += 1;
    }

    /// Časť riadku `OVLADANIE cast=vstup`.
    pub fn text(&self) -> String {
        let [a, b, c, d, e] = self.medzery;
        format!(
            "ir={} ir_opakovani={} ir_zlucene_nove={} ir_zlucene_drzanie={} ir_bez_klavesu={} ir_obnovene={} \
             ir_nevidene={} ir_medzera_min_ms={} ir_medzery={a}/{b}/{c}/{d}/{e} ir_pustenie_ms={}",
            self.stlaceni,
            self.opakovani,
            self.zlucene_nove,
            self.zlucene_drzanie,
            self.bez_klavesu,
            self.obnovene,
            self.nevidene,
            alebo_pomlcka(self.najkratsia_ms),
            alebo_pomlcka(self.pustenie_ms),
        )
    }
}

impl StavIr {
    #[cfg(test)]
    pub fn drzany(&self) -> Option<u16> {
        self.drzany
    }

    pub fn vezmi_pocty(&mut self) -> Pocty {
        std::mem::take(&mut self.pocty)
    }

    /// `EV_MSC`/`MSC_SCAN` – prijímač rozpoznal kód.
    pub fn kod(&mut self, t_us: u64) {
        let medzera = self.posledny_kod_us.map(|p| t_us.saturating_sub(p));
        self.v_sprave = Some((t_us, medzera));
        self.posledny_kod_us = Some(t_us);
    }

    /// Je medzera `us` od predošlého kódu násobkom rytmu držania (aj so stratenými kódmi)?
    fn v_rytme(&self, us: u64, stratenych: u64) -> bool {
        let v_rade = |prvy: u64| (0..=stratenych).any(|n| us.abs_diff(prvy + n * PERIODA_US) <= ODCHYLKA_US);
        ((!self.po_rame || self.opakuje != Opakuje::Kodmi) && v_rade(PERIODA_US))
            || (self.po_rame && self.opakuje != Opakuje::Ramami && v_rade(PRVE_OPAKOVANIE_US))
    }

    fn stlac(&mut self, kod: u16, t_us: u64) {
        if let Some((k, t)) = self.posledny
            && k == kod
        {
            self.pocty.medzera(t_us.saturating_sub(t));
        }
        self.pocty.stlaceni += 1;
        self.drzany = Some(kod);
        self.posledny = Some((kod, t_us));
        self.po_rame = true;
        self.pokracuje = false;
    }

    /// `EV_KEY` 1. `false` = v skutočnosti stále to isté držanie (pravidlo 1) – stlačenie sa neposiela.
    pub fn stlacenie(&mut self, kod: u16, t_us: u64) -> bool {
        let medzera = self.v_sprave.take().and_then(|(_, m)| m);
        let drzanie = self.opakuje == Opakuje::Ramami
            && vykonava(kod)
            && self.posledny.is_some_and(|(k, _)| k == kod)
            && medzera.is_some_and(|m| self.v_rytme(m, STRATENYCH_RAMOV));
        if drzanie {
            self.pocty.zlucene_drzanie += 1;
            self.drzany = Some(kod);
            self.po_rame = true;
            return false;
        }
        self.stlac(kod, t_us);
        true
    }

    /// `EV_KEY` 0 – jadro kláves pustilo.
    pub fn pustenie(&mut self, kod: u16, t_us: u64) {
        if self.drzany == Some(kod) {
            self.drzany = None;
            let ms = self.posledny_kod_us.map(|p| (t_us.saturating_sub(p) / 1000).min(60_000) as u32);
            self.pocty.pustenie_ms = self.pocty.pustenie_ms.max(ms);
        }
    }

    /// `EV_SYN` – koniec správy: kód bez `EV_KEY` 1 je opakovanie, zlúčené stlačenie alebo zvyšok držania.
    pub fn koniec(&mut self) -> Koniec {
        let Some((t, medzera)) = self.v_sprave.take() else { return Koniec::Nic };
        let v_rytme = medzera.is_some_and(|m| self.v_rytme(m, STRATENYCH_NAJVIAC));
        let bezna = medzera.is_some_and(|m| m <= MEDZERA_NOVEHO_STLACENIA_US);
        let Some(kod) = self.drzany else {
            self.pocty.bez_klavesu += 1;
            let predtym = self.pokracuje;
            // prvý kód po strate je v rytme držania s medzerou nad jednu periódu, ďalšie idú po 108 ms
            self.pokracuje = v_rytme && (predtym || !bezna) && self.posledny.is_some();
            self.po_rame = false;
            if !self.pokracuje && !bezna {
                self.pocty.nevidene += 1;
            }
            return match self.posledny {
                Some((k, od))
                    if self.pokracuje && opakuje_sa_klaves(k) && t.saturating_sub(od) >= DRZANIE_OD_US =>
                {
                    self.pocty.obnovene += 1;
                    Koniec::Opakovanie(k)
                }
                _ => Koniec::Nic,
            };
        };
        if bezna {
            self.pocty.opakovani += 1;
            if self.po_rame
                && let Some(m) = medzera
            {
                if m.abs_diff(PRVE_OPAKOVANIE_US) <= ODCHYLKA_US {
                    self.opakuje = Opakuje::Kodmi;
                } else if m.abs_diff(PERIODA_US) <= ODCHYLKA_US && self.opakuje == Opakuje::Nevieme {
                    self.opakuje = Opakuje::Ramami;
                }
            }
            self.po_rame = self.opakuje == Opakuje::Ramami;
            return Koniec::Nic;
        }
        if v_rytme && vykonava(kod) {
            self.pocty.zlucene_drzanie += 1;
            self.po_rame = self.opakuje == Opakuje::Ramami;
            return Koniec::Nic;
        }
        self.pocty.zlucene_nove += 1;
        self.stlac(kod, t);
        Koniec::Stlacenie(kod)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const OK: u16 = 0x160;
    const DOLE: u16 = 108;
    const SPAT: u16 = 158;

    /// Jadro podľa opisu modulu: kódy v čase dekódovania (ms), `drzi` = ako dlho po poslednom kóde kláves drží.
    /// Vráti časy stlačení a počet opakovaní, ktoré KLÍČ poslal.
    struct Jadro {
        ir: StavIr,
        drzi: u64,
        drzany: Option<(u16, u64)>,
        stlacenia: Vec<u64>,
        opakovania: u32,
    }

    impl Jadro {
        fn nove(drzi: u64) -> Jadro {
            Jadro { ir: StavIr::default(), drzi, drzany: None, stlacenia: Vec::new(), opakovania: 0 }
        }
        fn cas(&mut self, ms: u64) {
            if let Some((k, posledny)) = self.drzany
                && ms > posledny + self.drzi
            {
                self.ir.pustenie(k, (posledny + self.drzi) * 1000);
                assert_eq!(self.ir.koniec(), Koniec::Nic, "správa bez kódu");
                self.drzany = None;
            }
        }
        fn vysledok(&mut self, ms: u64) {
            match self.ir.koniec() {
                Koniec::Nic => {}
                Koniec::Stlacenie(_) => self.stlacenia.push(ms),
                Koniec::Opakovanie(_) => self.opakovania += 1,
            }
        }
        /// celý rám tlačidla
        fn ram(&mut self, ms: u64, k: u16) {
            self.cas(ms);
            self.ir.kod(ms * 1000);
            if self.drzany.is_none_or(|(d, _)| d != k) {
                if let Some((d, _)) = self.drzany {
                    self.ir.pustenie(d, ms * 1000);
                }
                if self.ir.stlacenie(k, ms * 1000) {
                    self.stlacenia.push(ms);
                }
            }
            self.drzany = Some((k, ms));
            self.vysledok(ms);
        }
        /// krátky kód opakovania
        fn opak(&mut self, ms: u64) {
            self.cas(ms);
            self.ir.kod(ms * 1000);
            if let Some(d) = self.drzany.as_mut() {
                d.1 = ms;
            }
            self.vysledok(ms);
        }
    }

    /// Držané OK s ľubovoľným jedným alebo dvoma stratenými kódmi za sebou je vždy jedno stlačenie – s krátkym
    /// (Amlogic, 130 ms) aj dlhým držaním klávesu v jadre, aj pri ovládači, ktorý opakuje celé rámy, a s odchýlkou
    /// časov ±12 ms.
    #[test]
    fn h497_drzane_ok_nikdy_dve() {
        for drzi in [130u64, 235] {
            for strata in 1..=8u64 {
                for dlzka in 1..=2u64 {
                    for odchylka in [0i64, 12, -12] {
                        // kódy opakovania
                        let mut j = Jadro::nove(drzi);
                        j.ram(1000, OK);
                        for i in 0..12u64 {
                            if (strata..strata + dlzka).contains(&i) {
                                continue;
                            }
                            let posun = if i % 2 == 0 { odchylka } else { 0 };
                            j.opak((1052 + i * 108).saturating_add_signed(posun));
                        }
                        assert_eq!(j.stlacenia, [1000], "drzi {drzi} strata {strata}+{dlzka} {odchylka}");
                        // celé rámy – že ovládač opakuje rámy, sa zistí z prvého opakovania
                        if dlzka > STRATENYCH_RAMOV {
                            continue;
                        }
                        let mut j = Jadro::nove(drzi);
                        for i in 0..12u64 {
                            if (strata + 1..strata + 1 + dlzka).contains(&i) {
                                continue;
                            }
                            j.ram((1000 + i * 108).saturating_add_signed(odchylka * (i as i64 % 2)), SPAT);
                        }
                        assert_eq!(
                            j.stlacenia.len(),
                            1,
                            "rámy: drzi {drzi} strata {strata}+{dlzka} {odchylka}"
                        );
                    }
                }
            }
        }
    }

    /// Krátke druhé OK sa nestratí: dve ťuknutia (aj s jedným kódom opakovania pri prvom) od 200 ms od seba
    /// s prijímačom Amlogic vždy dve stlačenia; s dlhým držaním klávesu v jadre (235 ms) od 330 ms vždy, skôr len
    /// vtedy, keď sa druhé ťuknutie nedá odlíšiť od straty kódu.
    #[test]
    fn h497_kratke_druhe_ok_sa_nestrati() {
        for k in [OK, SPAT] {
            for medzera in (200..900u64).step_by(5) {
                let mut j = Jadro::nove(130);
                j.ram(1000, k);
                j.opak(1052);
                j.ram(1000 + medzera, k);
                assert_eq!(j.stlacenia.len(), 2, "medzera {medzera}");
            }
            let mut stratenych = 0;
            for medzera in (200..900u64).step_by(5) {
                let mut j = Jadro::nove(235);
                j.ram(1000, k);
                j.opak(1052);
                j.ram(1000 + medzera, k);
                stratenych += u32::from(j.stlacenia.len() < 2);
                assert!(medzera < 330 || j.stlacenia.len() == 2, "medzera {medzera}");
            }
            assert!(stratenych <= 11, "nerozlíšiteľné len okolo násobku rytmu: {stratenych}");
        }
    }

    /// Podržaná šípka: stratený kód ju nezastaví – kroky idú ďalej, kým ovládač vysiela; po pustení nič. OK sa pri
    /// tom neopakuje.
    #[test]
    fn h497_podrzana_sipka_po_strate_pokracuje() {
        let mut j = Jadro::nove(130);
        j.ram(1000, DOLE);
        for i in 0..20u64 {
            if i != 6 {
                j.opak(1052 + i * 108);
            }
        }
        // stratil sa kód v 1700 ms: jadro kláves pustilo, zvyšných 13 kódov by bolo bez klávesu
        assert_eq!((j.stlacenia.len(), j.opakovania), (1, 13));
        let p = j.ir.vezmi_pocty();
        assert_eq!((p.stlaceni, p.bez_klavesu, p.obnovene, p.nevidene), (1, 13, 13, 0));
        assert_eq!(p.pustenie_ms, Some(130));
        let mut j = Jadro::nove(130);
        j.ram(1000, OK);
        for i in (0..20u64).filter(|i| *i != 6) {
            j.opak(1052 + i * 108);
        }
        assert_eq!((j.stlacenia.len(), j.opakovania), (1, 0));
    }

    /// Kód opakovania po prestávke = celý rám sa stratil: nevykoná sa nič (nevie sa, ktoré tlačidlo to bolo), ale
    /// počíta sa.
    #[test]
    fn h497_nevidene_stlacenie_sa_pocita() {
        let mut j = Jadro::nove(130);
        j.ram(1000, DOLE);
        j.opak(5000);
        j.opak(5108);
        assert_eq!((j.stlacenia.len(), j.opakovania), (1, 0));
        let p = j.ir.vezmi_pocty();
        assert_eq!((p.bez_klavesu, p.nevidene), (2, 1));
        assert_eq!(
            p.text(),
            "ir=1 ir_opakovani=0 ir_zlucene_nove=0 ir_zlucene_drzanie=0 ir_bez_klavesu=2 ir_obnovene=0 \
             ir_nevidene=1 ir_medzera_min_ms=- ir_medzery=0/0/0/0/0 ir_pustenie_ms=130"
        );
    }

    #[test]
    fn h497_medzery_medzi_stlaceniami() {
        let mut j = Jadro::nove(130);
        for t in [1000, 1210, 1600, 2300, 9000] {
            j.ram(t, OK);
        }
        j.ram(9100, DOLE);
        let p = j.ir.vezmi_pocty();
        assert_eq!((p.stlaceni, p.najkratsia_ms, p.medzery), (6, Some(210), [0, 1, 1, 1, 1]));
        assert_eq!(j.ir.vezmi_pocty(), Pocty::default());
    }
}
