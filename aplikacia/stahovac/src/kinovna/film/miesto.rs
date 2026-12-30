//! **Kde sa vo filme je**, pre server: začiatok, pauza, posun, koniec a počas hrania raz za čas. Skok do záveru filmu
//! ešte neznamená, že ho človek videl, preto sa miesto za [`POZRETE_OD`] ohlási, až keď sa tam chvíľu naozaj hralo.

use super::{Prehratelne, Spojka, Zadanie, zamok};
use crate::kinovna::karta::POZRETE_OD;
use crate::prehravanie::{Chvila, KdeSom};
use lyra_s3::{Priebeh, UdalostPriebehu};
use std::sync::{Mutex, PoisonError};

/// Počas hrania súboru bez zmeny sa miesto hlási najviac tak často; prehrávač sa ozve asi raz za minútu, takže to vyjde
/// na každé druhé ozvanie.
const KAZDYCH_S: i64 = 110;
/// Keď server prúd pripravuje, podľa hlásení vie, že ho ešte niekto pozerá: pri každom ozvaní, teda do minúty.
const KAZDYCH_HLS_S: i64 = 45;
/// Pauza alebo posun hneď po inom hlásení (človek hľadá miesto) sa nehlási; povie to až najbližšie.
const HLADA_MIESTO_S: i64 = 10;
/// Posun dopredu o viac než toto je skok, menší je preskočená nudná scéna.
const SKOK_MS: u64 = 60_000;
/// Koľko sa po skoku musí v závere hrať, kým sa film ráta za pozretý; pri krátkom diele dvadsatina jeho dĺžky.
const DOHRAT_MS: u64 = 120_000;

/// Posledné, čo sa o mieste vo filme hlásilo.
#[derive(Default)]
struct Stav {
    zacate: bool,
    poloha_ms: u64,
    dlzka_ms: Option<u64>,
    /// kedy poloha prišla (UTC s) a koľko sa od posledného skoku dopredu naozaj hralo
    videne: i64,
    hrane_ms: u64,
    /// posledné miesto, ktoré server smie vedieť
    iste_ms: u64,
    /// posledné hlásenie: kedy a či film stál
    hlasene: i64,
    stoji: bool,
    /// posledná pauza alebo posun sa nehlásili
    dlh: bool,
    jazyk: Option<String>,
    /// relácia HLS, ktorá práve hrá
    prud: Option<String>,
}

impl Stav {
    fn prejdi_na(&mut self, poloha_ms: u64, teraz: i64) {
        let ubehlo = u64::try_from(teraz - self.videne).unwrap_or(0).saturating_mul(1000);
        let pribudlo = poloha_ms.saturating_sub(self.poloha_ms);
        if pribudlo > ubehlo.saturating_add(SKOK_MS) {
            self.hrane_ms = 0;
        } else {
            self.hrane_ms += pribudlo.min(ubehlo);
        }
        (self.poloha_ms, self.videne) = (poloha_ms, teraz);
        let v_zavere = self.dlzka_ms.is_some_and(|d| poloha_ms as f64 >= d as f64 * POZRETE_OD);
        if !v_zavere || self.hrane_ms >= DOHRAT_MS.min(self.dlzka_ms.unwrap_or(0) / 20) {
            self.iste_ms = poloha_ms;
        }
    }
}

/// Jedno pozeranie. Keď zanikne posledný, kto ho drží, server sa dozvie, že divák skončil.
pub(super) struct Relacia {
    spojka: Spojka,
    id: String,
    subor: Option<String>,
    hodiny: fn() -> i64,
    stav: Mutex<Stav>,
}

impl Relacia {
    pub fn nova(spojka: Spojka, z: &Zadanie, hodiny: fn() -> i64) -> Relacia {
        Relacia { spojka, id: z.id.clone(), subor: z.verzia.clone(), hodiny, stav: Mutex::default() }
    }

    fn hlasenie(&self, s: &Stav, udalost: UdalostPriebehu) -> Priebeh {
        Priebeh {
            subor: self.subor.clone(),
            dlzka_ms: s.dlzka_ms,
            jazyk_zvuku: s.jazyk.clone(),
            relacia: s.prud.clone(),
            ..Priebeh::nove(&self.id, s.iste_ms, udalost)
        }
    }

    pub fn zacni(&self, p: &Prehratelne) {
        let mut s = zamok(&self.stav);
        s.jazyk = p.plan.zvuk.as_ref().and_then(|z| z.jazyk.clone());
        s.dlzka_ms = p.plan.dlzka_ms;
        s.prud = p.plan.relacia.clone();
        if !std::mem::replace(&mut s.zacate, true) {
            s.poloha_ms = p.plan.pokracovat_ms.unwrap_or(0);
            s.iste_ms = s.poloha_ms;
            s.hlasene = (self.hodiny)();
            s.videne = s.hlasene;
            self.spojka.priebeh(self.hlasenie(&s, UdalostPriebehu::Start));
        }
    }

    /// Kde sa práve je; `None` = ešte sa nezačalo.
    pub fn kde(&self) -> Option<u64> {
        let s = zamok(&self.stav);
        s.zacate.then_some(s.poloha_ms)
    }

    /// Server pripravuje prúd od iného miesta.
    pub fn iny_prud(&self, relacia: Option<String>) {
        zamok(&self.stav).prud = relacia;
    }

    /// Človek sa posunul; prehrávač to ohlási, až keď film odtiaľ zasa hrá.
    pub fn posun(&self, na_ms: u64) {
        zamok(&self.stav).prejdi_na(na_ms, (self.hodiny)());
    }

    pub fn miesto(&self, k: &KdeSom) {
        let mut s = zamok(&self.stav);
        if !s.zacate {
            return;
        }
        let teraz = (self.hodiny)();
        let stoji = k.chvila == Chvila::Stoji;
        let to_iste = s.stoji && k.poloha_ms.abs_diff(s.poloha_ms) < 1000;
        s.dlzka_ms = k.trvanie_ms.or(s.dlzka_ms);
        s.prejdi_na(k.poloha_ms, teraz);
        if stoji && to_iste {
            return;
        }
        let zmena = k.chvila != Chvila::Hra;
        let odstup = match s.prud {
            _ if zmena || s.dlh => HLADA_MIESTO_S,
            Some(_) => KAZDYCH_HLS_S,
            None => KAZDYCH_S,
        };
        if (0..odstup).contains(&(teraz - s.hlasene)) {
            s.dlh |= zmena;
            return;
        }
        (s.hlasene, s.stoji, s.dlh) = (teraz, stoji, false);
        let udalost = if stoji { UdalostPriebehu::Pauza } else { UdalostPriebehu::Priebeh };
        self.spojka.priebeh(self.hlasenie(&s, udalost));
    }
}

impl Drop for Relacia {
    fn drop(&mut self) {
        let s = self.stav.get_mut().unwrap_or_else(PoisonError::into_inner);
        if s.zacate {
            let s = std::mem::take(s);
            self.spojka.priebeh(self.hlasenie(&s, UdalostPriebehu::Stop));
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const MIN: u64 = 60_000;

    /// Dvojhodinový film; každá dvojica = o koľko sekúnd neskôr a na ktorej minúte.
    fn iste(dlzka_min: u64, kroky: &[(i64, u64)]) -> u64 {
        let mut s = Stav { dlzka_ms: Some(dlzka_min * MIN), ..Stav::default() };
        let mut teraz = 0;
        for (o, min) in kroky {
            teraz += o;
            s.prejdi_na(min * MIN, teraz);
        }
        s.iste_ms / MIN
    }

    #[test]
    fn skok_na_koniec_nie_je_pozretie() {
        // od desiatej minúty rovno na koniec: server vie o desiatej
        assert_eq!(iste(120, &[(600, 10), (5, 119), (30, 120)]), 10);
        // po skoku do záveru sa ešte tri minúty pozeralo
        assert_eq!(iste(120, &[(600, 10), (5, 112), (60, 113)]), 10);
        assert_eq!(iste(120, &[(600, 10), (5, 112), (60, 113), (60, 114)]), 114);
        // bežné pozeranie aj s preskočením pol minúty
        let bezne: Vec<(i64, u64)> = (1..=120).map(|m| (60, m)).collect();
        assert_eq!(iste(120, &bezne), 120);
        // dvadsaťminútový diel: v závere stačí minúta
        assert_eq!(iste(20, &[(60, 1), (5, 18), (60, 19)]), 19);
        assert_eq!(iste(20, &[(60, 1), (5, 20)]), 1);
        // návrat dozadu nič nepokazí
        assert_eq!(iste(120, &[(600, 10), (5, 119), (5, 30)]), 30);
    }
}
