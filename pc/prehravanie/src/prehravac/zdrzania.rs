// SPDX-License-Identifier: Apache-2.0
//! **Prečo sa snímka nestihla ukázať alebo zvuk stíchol.** Vlákno prehrávača si meria, čím sa zdržalo, a ku každej
//! vynechanej snímke a prerušeniu zvuku zapíše miesto vo filme a príčinu. Bez toho sa z jednej vynechanej snímky za
//! hodinu nedá nič zistiť.

use super::MS;
use std::time::Instant;

/// Koľko posledných vynechaní sa pamätá.
const PAMATA: usize = 8;
/// Vynechania tesne po sebe s rovnakou príčinou sú jedna udalosť.
const SPOLU_NS: i64 = 1_000 * MS;
/// Kratšie zdržanie snímku neohrozí.
const ZDRZALO_NS: i64 = 10 * MS;
/// Príčinou je len to, čo zabralo aspoň štvrtinu medzery; inak by sa dlhé zaváhanie počítača pripísalo krátkemu čítaniu.
const PODIEL: i64 = 4;
/// Rozbeh po začiatku, posune alebo pauze.
const ROZBEH_NS: i64 = 1_500 * MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dovod {
    /// rozbeh po začiatku, posune alebo pauze
    Rozbeh,
    /// dekodér snímku nestihol alebo ju pre rýchlosť preskočil
    Dekoder,
    /// čakalo sa na súbor
    Subor,
    /// server neposlal údaje načas
    Siet,
    /// čakalo sa na zvukový systém
    Zvuk,
    /// kreslenie trvalo pridlho
    Kreslenie,
    /// obrazovka neprevzala predošlú snímku alebo má menej obnov, než film snímok
    Obrazovka,
    /// používateľ zmenil posun zvuku a obraz preskočil
    PosunZvuku,
    /// zvuková karta skočila v čase
    Hodiny,
    /// systém zobudil prehrávač neskoro (počítač bol zaneprázdnený)
    Pocitac,
}

impl Dovod {
    pub fn text(self) -> &'static str {
        match self {
            Self::Rozbeh => "rozbeh po začiatku alebo posune",
            Self::Dekoder => "dekodér nestihol",
            Self::Subor => "čakanie na súbor",
            Self::Siet => "údaje zo siete neprišli načas",
            Self::Zvuk => "čakanie na zvuk Windows",
            Self::Kreslenie => "pomalé kreslenie",
            Self::Obrazovka => "obrazovka neprevzala snímku",
            Self::PosunZvuku => "zmena posunu zvuku",
            Self::Hodiny => "skok v čase zvukovej karty",
            Self::Pocitac => "počítač bol zaneprázdnený",
        }
    }
}

/// Jedno miesto, kde obraz niečo vynechal alebo kde sa prerušil zvuk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vynechanie {
    /// od začiatku diela
    pub poloha_ns: i64,
    pub dovod: Dovod,
    /// vynechaných snímok, pri zvuku prerušení
    pub snimok: u32,
    /// ako dlho pred tým nebolo novej snímky
    pub medzera_ms: u32,
}

/// Čo vlákno prehrávača práve robí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Usek {
    /// čítanie súboru, rozbor kontajnera a dekódovanie zvuku
    Subor,
    /// volania zvukového systému
    Zvuk,
    Kreslenie,
}

/// Koľko práce mal prehrávač od začiatku, v nanosekundách.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Praca {
    pub subor_ns: u64,
    pub zvuk_ns: u64,
    pub kreslenie_ns: u64,
    /// koľkokrát sa vlákno zobudilo
    pub krokov: u64,
    /// čas procesora celého vlákna prehrávača, keď ho systém povie
    pub vlakno_ns: u64,
}

#[derive(Debug, Default)]
pub(super) struct Zdrzania {
    spolu: [u64; 3],
    pub krokov: u64,
    /// čas úsekov každého druhu od poslednej ukázanej snímky
    odvtedy: [u64; 3],
    /// koľkokrát od nej obrazovka snímku odmietla
    odmietnutych: u32,
    skokov_hodin: u64,
    ukazana_ns: Option<i64>,
    rozbeh_ns: i64,
    zoznam: Vec<Vynechanie>,
    zvuk: Vec<Vynechanie>,
}

impl Zdrzania {
    pub fn meraj<T>(&mut self, u: Usek, f: impl FnOnce() -> T) -> T {
        let od = Instant::now();
        let v = f();
        self.pridaj(u, od.elapsed().as_nanos() as u64);
        v
    }

    fn pridaj(&mut self, u: Usek, ns: u64) {
        let i = u as usize;
        self.spolu[i] += ns;
        self.odvtedy[i] += ns;
    }

    /// Začiatok, posun alebo pokračovanie po pauze.
    pub fn rozbeh(&mut self, t: i64) {
        self.rozbeh_ns = t;
        self.ukazana_ns = None;
        (self.odvtedy, self.odmietnutych) = ([0; 3], 0);
    }

    pub fn odmietnuta(&mut self) {
        self.odmietnutych += 1;
    }

    /// Všetko ide načas: ukázala sa snímka, alebo sa pri samotnom zvuku naplnil zásobník. `skokov` = počet skokov hodín
    /// od začiatku.
    pub fn ukazana(&mut self, t: i64, skokov: u64) {
        (self.ukazana_ns, self.skokov_hodin) = (Some(t), skokov);
        (self.odvtedy, self.odmietnutych) = ([0; 3], 0);
    }

    /// Ako dlho už nebolo všetko načas.
    fn medzera(&self, t: i64) -> i64 {
        t - self.ukazana_ns.unwrap_or(self.rozbeh_ns)
    }

    /// Najpravdepodobnejšia príčina, keď ju nepozná volajúci.
    fn pricina(&self, t: i64, skokov: u64) -> Dovod {
        if t - self.rozbeh_ns < ROZBEH_NS {
            return Dovod::Rozbeh;
        }
        if skokov != self.skokov_hodin {
            return Dovod::Hodiny;
        }
        let useky = [Dovod::Subor, Dovod::Zvuk, Dovod::Kreslenie];
        let najviac = self.odvtedy.into_iter().zip(useky).max_by_key(|u| u.0);
        let staci = ZDRZALO_NS.max(self.medzera(t) / PODIEL);
        match najviac {
            Some((ns, d)) if i64::try_from(ns).is_ok_and(|ns| ns >= staci) => d,
            _ if self.odmietnutych > 0 => Dovod::Obrazovka,
            _ => Dovod::Pocitac,
        }
    }

    pub fn vynechane(&mut self, snimok: u32, dovod: Option<Dovod>, (t, skokov): (i64, u64), poloha_ns: i64) {
        let v = self.miesto(snimok, dovod, (t, skokov), poloha_ns);
        zapis(&mut self.zoznam, v);
    }

    /// Zvuk na chvíľu stíchol, lebo ďalší neprišiel načas.
    pub fn prerusenie(&mut self, kolko: u32, dovod: Option<Dovod>, kedy: (i64, u64), poloha_ns: i64) {
        let v = self.miesto(kolko, dovod, kedy, poloha_ns);
        zapis(&mut self.zvuk, v);
    }

    fn miesto(
        &self,
        snimok: u32,
        dovod: Option<Dovod>,
        (t, skokov): (i64, u64),
        poloha_ns: i64,
    ) -> Vynechanie {
        let dovod = dovod.unwrap_or_else(|| self.pricina(t, skokov));
        let medzera_ms = u32::try_from(self.medzera(t) / MS).unwrap_or(0);
        Vynechanie { poloha_ns, dovod, snimok, medzera_ms }
    }

    pub fn zoznam(&self) -> &[Vynechanie] {
        &self.zoznam
    }

    pub fn zvuk(&self) -> &[Vynechanie] {
        &self.zvuk
    }

    pub fn praca(&self) -> Praca {
        let [subor_ns, zvuk_ns, kreslenie_ns] = self.spolu;
        Praca { subor_ns, zvuk_ns, kreslenie_ns, krokov: self.krokov, vlakno_ns: 0 }
    }
}

/// Pridá miesto do zoznamu; čo patrí k poslednému, sa s ním spojí.
fn zapis(kam: &mut Vec<Vynechanie>, v: Vynechanie) {
    if let Some(p) = kam.last_mut()
        && p.dovod == v.dovod
        && (0..SPOLU_NS).contains(&(v.poloha_ns - p.poloha_ns))
    {
        p.snimok += v.snimok;
        p.medzera_ms = p.medzera_ms.max(v.medzera_ms);
        return;
    }
    if kam.len() >= PAMATA {
        kam.remove(0);
    }
    kam.push(v);
}

#[cfg(test)]
mod skusky {
    use super::*;

    const S: i64 = 1_000 * MS;

    #[test]
    fn pricina_podla_zdrzania() {
        let mut z = Zdrzania::default();
        z.rozbeh(0);
        z.ukazana(S, 0);
        z.vynechane(1, None, (S + 90 * MS, 0), S);
        z.ukazana(10 * S, 0);
        z.pridaj(Usek::Kreslenie, 2 * MS as u64);
        z.vynechane(1, None, (10 * S + 90 * MS, 0), 10 * S);
        z.pridaj(Usek::Subor, 70 * MS as u64);
        z.pridaj(Usek::Zvuk, 12 * MS as u64);
        z.vynechane(2, None, (10 * S + 95 * MS, 0), 10 * S);
        // tá istá príhoda
        z.vynechane(1, None, (10 * S + 120 * MS, 0), 10 * S + 40 * MS);
        z.ukazana(20 * S, 0);
        z.odmietnuta();
        z.vynechane(1, None, (20 * S, 0), 20 * S);
        z.vynechane(1, None, (20 * S, 1), 20 * S);
        z.vynechane(1, Some(Dovod::Dekoder), (20 * S, 1), 20 * S);
        let v: Vec<_> = z.zoznam().iter().map(|v| (v.dovod, v.snimok, v.medzera_ms)).collect();
        let cakane = [
            (Dovod::Rozbeh, 1, 90),
            (Dovod::Pocitac, 1, 90),
            (Dovod::Subor, 3, 120),
            (Dovod::Obrazovka, 1, 0),
            (Dovod::Hodiny, 1, 0),
            (Dovod::Dekoder, 1, 0),
        ];
        assert_eq!(v, cakane);
        // čítanie trvalo 30 ms, ale obraz stál 700 ms: súbor za to nemôže
        z.ukazana(25 * S, 1);
        z.pridaj(Usek::Subor, 30 * MS as u64);
        z.prerusenie(1, None, (25 * S + 700 * MS, 1), 25 * S);
        // veľa krátkych čítaní za sebou je pomalý súbor
        (0..10).for_each(|_| z.pridaj(Usek::Subor, 30 * MS as u64));
        z.prerusenie(1, None, (25 * S + 700 * MS, 1), 25 * S);
        assert_eq!(z.zvuk().iter().map(|v| v.dovod).collect::<Vec<_>>(), [Dovod::Pocitac, Dovod::Subor]);
        for i in 0..20 {
            z.vynechane(1, None, (30 * S, 1), (30 + 2 * i) * S);
        }
        assert_eq!(z.zoznam().len(), PAMATA, "pamätajú sa len posledné");
    }
}
