//! **H497 (V2 kontroly H496) – druhé stlačenie OK, Späť, Domov … z ovládača televízora bez `<User Control Released>`.**
//!
//! Televízor pri držaní opakuje `<User Control Pressed>` pravidelne po 200 až 500 ms (HDMI 1.4b CEC) a po pustení
//! pošle Released. Televízor, ktorý Released neposiela, má dve ťuknutia rovnaké ako začiatok držania; druhé sa
//! doteraz ticho zahodilo. Rozhodne až to, čo príde po ňom: tretie Pressed alebo Released do 600 ms = držanie (nič),
//! ticho alebo iné tlačidlo = nové stlačenie (pošle sa s časom, keď vzniklo). Medzera nad 550 ms je nové stlačenie
//! hneď – tak zriedka televízor pri držaní neopakuje. Šípky, CH±, číslice a hlasitosť sa toho netýkajú (idú hneď).

use super::alebo_pomlcka;

const MS: u64 = 1_000_000;
/// Tak dlho sa čaká, či po druhom Pressed príde tretie.
const CAKANIE_NS: u64 = 600 * MS;
/// Dlhšia medzera už nie je opakovanie pri držaní.
const NAJDLHSIE_OPAKOVANIE_NS: u64 = 550 * MS;
/// Kratšia medzera je tá istá správa druhýkrát, nie človek ani opakovanie (najmenej 200 ms).
const NAJKRATSIE_NS: u64 = 120 * MS;

/// Počty z ovládača televízora od posledného súhrnu.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Pocty {
    pub stlaceni: u32,
    /// Pressed toho istého tlačidla do 0,8 s bez Released
    pub bez_released: u32,
    /// z nich nové stlačenia, ktoré by sa predtým zahodili
    pub druhe_nove: u32,
    /// Released
    pub pusteni: u32,
    /// najkratšia medzera dvoch Pressed toho istého tlačidla bez Released (ms)
    pub najkratsia_ms: Option<u32>,
}

impl Pocty {
    pub fn pridaj(&mut self, p: Pocty) {
        self.stlaceni += p.stlaceni;
        self.bez_released += p.bez_released;
        self.druhe_nove += p.druhe_nove;
        self.pusteni += p.pusteni;
        self.najkratsia_ms = [self.najkratsia_ms, p.najkratsia_ms].into_iter().flatten().min();
    }

    /// Časť riadku `OVLADANIE cast=vstup`.
    pub fn text(&self) -> String {
        format!(
            "cec={} cec_bez_released={} cec_druhe_nove={} cec_released={} cec_medzera_min_ms={}",
            self.stlaceni,
            self.bez_released,
            self.druhe_nove,
            self.pusteni,
            alebo_pomlcka(self.najkratsia_ms)
        )
    }
}

/// Rozhodovanie o druhom Pressed bez Released.
#[derive(Debug, Default)]
pub struct DruheStlacenie {
    /// druhé Pressed, o ktorom sa ešte nerozhodlo
    caka: Option<(u8, u64)>,
    /// tlačidlo, o ktorom sa už vie, že je podržané
    drzi: Option<u8>,
    predosle: Option<(u8, u64)>,
    pocty: Pocty,
}

/// Tlačidlo, ktorého opakovanie Domov ani film nedostane (`ovladac::opakovanie_cec`), a teda aj druhé stlačenie.
fn neopakuje_sa(kod: u8) -> bool {
    crate::ovladac::opakovanie_cec(kod, false).is_none() && !matches!(kod, 0x41..=0x43 | 0x65 | 0x66)
}

impl DruheStlacenie {
    /// Pressed tlačidla `kod` v čase `ns`; `opakovanie` = do 0,8 s od predošlého bez Released (`DrzanieCec`). Vráti
    /// stlačenia (kód, čas), ktoré treba poslať teraz.
    pub fn stlacene(&mut self, kod: u8, ns: u64, opakovanie: bool) -> Option<(u8, u64)> {
        let medzera = self.predosle.replace((kod, ns)).map(|(_, t)| ns.saturating_sub(t));
        if !opakovanie {
            self.pocty.stlaceni += 1;
            self.drzi = None;
            return self.nove(); // iné tlačidlo – čakajúce bolo skutočné stlačenie
        }
        let medzera = medzera.unwrap_or(0);
        self.pocty.bez_released += 1;
        let ms = u32::try_from(medzera / MS).unwrap_or(u32::MAX);
        self.pocty.najkratsia_ms = Some(self.pocty.najkratsia_ms.map_or(ms, |m| m.min(ms)));
        if !neopakuje_sa(kod) || self.drzi == Some(kod) || medzera < NAJKRATSIE_NS {
            return None;
        }
        if self.caka.take().is_some() && medzera <= NAJDLHSIE_OPAKOVANIE_NS {
            self.drzi = Some(kod);
            return None;
        }
        self.caka = Some((kod, ns));
        if medzera > NAJDLHSIE_OPAKOVANIE_NS { self.nove() } else { None }
    }

    /// Released – čakajúce Pressed bolo držanie.
    pub fn pustene(&mut self) {
        self.pocty.pusteni += 1;
        (self.caka, self.drzi, self.predosle) = (None, None, None);
    }

    /// Po druhom Pressed bolo ticho – je to nové stlačenie.
    pub fn vyprsane(&mut self, ns: u64) -> Option<(u8, u64)> {
        if ns < self.termin_ns()? { None } else { self.nove() }
    }

    /// Kedy sa rozhodne (monotónne ns); `None` = nič nečaká – žiadne prebudenie navyše.
    pub fn termin_ns(&self) -> Option<u64> {
        self.caka.map(|(_, t)| t + CAKANIE_NS)
    }

    fn nove(&mut self) -> Option<(u8, u64)> {
        let x = self.caka.take()?;
        self.pocty.druhe_nove += 1;
        Some(x)
    }

    pub fn vezmi_pocty(&mut self) -> Pocty {
        std::mem::take(&mut self.pocty)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const OK: u8 = 0;
    const SPAT: u8 = 0x0D;

    /// Pošle Pressed v časoch (ms) a na konci počká; vráti časy stlačení, ktoré dostane Domov.
    fn beh(kod: u8, casy: &[u64]) -> Vec<u64> {
        let mut d = DruheStlacenie::default();
        let (mut v, mut predosly) = (Vec::new(), None);
        for &t in casy {
            v.extend(d.vyprsane(t * MS).map(|(_, t)| t / MS));
            let opakovanie = predosly.is_some_and(|p| t - p <= 800);
            predosly = Some(t);
            v.extend(d.stlacene(kod, t * MS, opakovanie).map(|(_, t)| t / MS));
            if !opakovanie {
                v.push(t);
            }
        }
        v.extend(d.vyprsane(1_000_000 * MS).map(|(_, t)| t / MS));
        v
    }

    #[test]
    fn h497_dve_ok_bez_released_su_dve_drzanie_jedno() {
        for k in [OK, SPAT, 0x09] {
            assert_eq!(beh(k, &[1000]), [1000]);
            for m in [130, 250, 400, 500, 600, 700, 900] {
                assert_eq!(beh(k, &[1000, 1000 + m]), [1000, 1000 + m], "dve ťuknutia po {m} ms");
            }
            for m in [200, 300, 450, 500] {
                let casy: Vec<u64> = (0..8).map(|i| 1000 + i * m).collect();
                assert_eq!(beh(k, &casy), [1000], "držanie po {m} ms");
            }
            assert_eq!(beh(k, &[1000, 1030]), [1000], "tá istá správa dvakrát");
        }
    }

    #[test]
    fn h497_released_a_ine_tlacidlo_rozhodnu() {
        let mut d = DruheStlacenie::default();
        assert_eq!(d.stlacene(OK, 1000 * MS, false), None);
        assert_eq!(d.stlacene(OK, 1400 * MS, true), None);
        assert!(d.termin_ns().is_some());
        d.pustene();
        assert_eq!((d.termin_ns(), d.vyprsane(9000 * MS)), (None, None), "držanie s Released");
        d.stlacene(OK, 10_000 * MS, false);
        d.stlacene(OK, 10_300 * MS, true);
        assert_eq!(d.stlacene(1, 10_500 * MS, false), Some((OK, 10_300 * MS)), "pred šípkou druhé OK");
        // šípky a číslice idú hneď inou cestou
        assert_eq!(d.stlacene(1, 10_700 * MS, true), None);
        assert_eq!(d.termin_ns(), None);
        let p = d.vezmi_pocty();
        assert_eq!((p.stlaceni, p.bez_released, p.druhe_nove, p.pusteni), (3, 3, 1, 1));
        assert_eq!(p.najkratsia_ms, Some(200));
    }
}
